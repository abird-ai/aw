//! Exact native comparison input: join existing owners in one read transaction.

use super::{locator_in, operation_request_id, HostOperationKind, Locator};
use crate::{
    context, db, harness, turn_observation, ActorQueueView, AgentTurnView, HarnessBinding,
    QueueState, SessionStore, TurnStatus,
};
use aw_agent_core::{
    CompletionMeta, Error, InvocationIdentity, PrincipalId, Result, UsageSummary,
    MAX_PROVIDER_ATTEMPTS_PER_TURN,
};
use aw_control::{inference::InferenceTargetRef, OperationKey, TurnRef};
use rusqlite::{params, Connection, OptionalExtension};

/// Facts for one settled direct send. No case membership, score or promotion grant.
#[derive(Debug)]
pub struct SettledTrialFacts {
    pub submission: ActorQueueView,
    pub turn: AgentTurnView,
    pub binding: HarnessBinding,
    pub usage: Option<UsageSummary>,
}

const UNAVAILABLE: Error = Error::Unavailable("no matching settled native trial");

impl SessionStore {
    /// Require the original submitter and exact Turn. Recheck current origin, target,
    /// candidate, result-source and usage disclosure. No live Agent or admission.
    pub fn host_settled_trial(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        key: &OperationKey,
        execution: &TurnRef,
        model: &InferenceTargetRef,
        expected_input: &str,
    ) -> Result<SettledTrialFacts> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let facts = settled_in(
            &tx,
            caller,
            origin_ref,
            key,
            execution,
            model,
            expected_input,
        )?;
        db(tx.commit())?;
        Ok(facts)
    }

    /// Membership and settled evidence must describe the same Store snapshot;
    /// restoring between two reads can reuse a textual operation or Turn ID.
    pub fn host_settled_member(
        &self,
        caller: &PrincipalId,
        origin: &str,
        run: &aw_control::experiments::ExperimentRef,
        spec: &aw_control::experiments::ExperimentSpec,
        expected: &super::PairedMember,
        expected_input: &str,
    ) -> Result<(OperationKey, TurnRef, SettledTrialFacts)> {
        let (case_index, arm, repetition) =
            (expected.case_index, expected.arm, expected.repetition);
        let key = aw_control::experiments::paired_send_key(run, spec, case_index, arm, repetition)
            .map_err(|_| Error::Protocol("invalid paired trial scope"))?;
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        if crate::store_scope::StoreScope::load(&tx)? != expected.scope {
            return Err(Error::Conflict(
                "trial roster belongs to another Store generation",
            ));
        }
        let member = self
            .paired_member_in(&tx, caller, origin, run, case_index, arm, repetition)?
            .ok_or(UNAVAILABLE)?;
        if member.send_key != key
            || expected.send_key != key
            || member.spec_digest != expected.spec_digest
            || member.agent_ref != expected.agent_ref
            || member.submission.request_id != expected.submission.request_id
            || member.submission.state != QueueState::Settled
        {
            return Err(UNAVAILABLE);
        }
        let id = member.submission.turn_id.ok_or(UNAVAILABLE)?;
        let execution = TurnRef::new(format!("{}/t:{id}", member.agent_ref))
            .map_err(|_| Error::Storage("invalid retained trial Turn reference"))?;
        let facts = settled_in(
            &tx,
            caller,
            origin,
            &key,
            &execution,
            &spec.model,
            expected_input,
        )?;
        db(tx.commit())?;
        Ok((key, execution, facts))
    }
}

fn settled_in(
    tx: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    key: &OperationKey,
    execution: &TurnRef,
    model: &InferenceTargetRef,
    expected_input: &str,
) -> Result<SettledTrialFacts> {
    if expected_input.is_empty() || expected_input.len() > 64 * 1024 {
        return Err(Error::Limit("invalid trial input size"));
    }
    model
        .validate()
        .map_err(|_| Error::Protocol("invalid trial model constraint"))?;
    let origin = harness::authorize_origin(tx, caller, origin_ref, false)?;
    bound_audit_span(tx, &origin.session)?;
    let id = operation_request_id(&origin.user, &origin.session, &origin.branch, key.as_str())?;
    let loc = locator_in(tx, &origin.session, &id)?.ok_or(UNAVAILABLE)?;
    if loc.kind != HostOperationKind::Send
        || loc.caller_user != origin.user
        || loc.origin_branch != origin.branch
    {
        return Err(UNAVAILABLE);
    }
    let target = execution.agent_ref();
    let scope = harness::authorize_origin(tx, caller, target, false)?;
    if (loc.target_session.as_str(), loc.target_branch.as_str()) != (&scope.session, &scope.branch)
    {
        return Err(UNAVAILABLE);
    }
    if scope.session != origin.session {
        bound_audit_span(tx, &scope.session)?;
    }
    let submission = trial_input_in(tx, &loc, expected_input)?;
    let turn_id = execution.turn_id();
    if submission.state != QueueState::Settled || submission.turn_id != Some(turn_id) {
        return Err(UNAVAILABLE);
    }
    let authority = turn_observation::authorize_read_in(tx, caller, origin_ref, target)?;
    let turn = turn_observation::turn_in(
        tx,
        caller,
        &authority,
        execution.as_str(),
        turn_id,
        crate::SnapshotContent::Full,
    )?
    .0
    .ok_or(UNAVAILABLE)?;
    if turn.status == TurnStatus::Running {
        return Err(UNAVAILABLE);
    }
    // Read the admitted revision, never the Agent's current selection. The
    // candidate lookup also checks the original candidate owner's View scope.
    let (run, revision, binding_revision, identity): (String,String,u64,String) = db(tx.query_row(
            "SELECT r.id,h.revision,h.binding_revision,r.identity_json FROM runs r JOIN run_harness h ON h.run_id=r.id
             WHERE r.session_id=?1 AND r.branch_id=?2 AND r.turn_id=?3 AND h.revision IS NOT NULL",
            params![scope.session,scope.branch,turn_id], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)),
        ).optional())?.ok_or(UNAVAILABLE)?;
    let digest = harness::candidate_digest_in(tx, caller, &scope, &revision)?;
    let binding = HarnessBinding {
        agent_ref: target.to_owned(),
        revision,
        digest,
        binding_revision,
    };
    context::authorize_tree(tx, &scope.session, caller)?;
    check_identity(&identity, caller, model)?;
    let usage = usage_in(tx, &run, caller, model)?;
    Ok(SettledTrialFacts {
        submission,
        turn,
        binding,
        usage,
    })
}

// audit_by_session indexes (session_id,seq), not request ID. Bound the
// existing locator and Queue scans before decoding their matching endpoints.
fn bound_audit_span(c: &Connection, session: &str) -> Result<()> {
    require_audit_room(c, session, 0)
}

/// Also reserve room for a new member's rows, so admission alone cannot put
/// the member outside the bounded recovery span. Later unrelated growth may.
pub(super) fn require_audit_room(c: &Connection, session: &str, additional: u16) -> Result<()> {
    let max_existing = 8192u16
        .checked_sub(additional)
        .ok_or(Error::Limit("invalid native trial audit reservation"))?;
    let excess = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM audit WHERE session_id=?1 LIMIT 1 OFFSET ?2)",
        params![session, max_existing],
        |r| r.get::<_, bool>(0),
    ))?;
    if excess {
        return Err(Error::Limit("native trial audit span exceeds 8192 rows"));
    }
    Ok(())
}

// Pending Inputs may be edited before claim. Check both the sender's original
// and the consumed payload, without exposing either hash or SecretStore ref.
fn trial_input_in(c: &Connection, loc: &Locator, expected: &str) -> Result<ActorQueueView> {
    use sha2::{Digest as _, Sha256};
    let digest = format!("{:x}", Sha256::digest(expected.as_bytes()));
    let (first, last, _, _) = super::send_receipt::queue_endpoints_in(c, loc)?;
    if first.payload_sha256 != digest || last.payload_sha256 != digest {
        return Err(UNAVAILABLE);
    }
    Ok((&last).into())
}

fn check_identity(raw: &str, caller: &PrincipalId, model: &InferenceTargetRef) -> Result<()> {
    let who: InvocationIdentity = crate::decode(raw)?;
    if who.actor != *caller
        || who.account_id != model.account_id
        || who.inference_executor != model.inference_executor
        || who.model != model.model
    {
        return Err(Error::Denied(
            "trial requires the original caller and configured model target",
        ));
    }
    Ok(())
}

fn usage_in(
    c: &Connection,
    run: &str,
    caller: &PrincipalId,
    model: &InferenceTargetRef,
) -> Result<Option<UsageSummary>> {
    let mut stmt = db(c.prepare("SELECT ordinal,identity_json,metadata_json FROM invocation_receipts WHERE run_id=?1 ORDER BY ordinal LIMIT ?2"))?;
    let mut rows = db(stmt.query(params![run, MAX_PROVIDER_ATTEMPTS_PER_TURN + 1]))?;
    let mut usage = UsageSummary::default();
    while let Some(row) = db(rows.next())? {
        let ordinal: u64 = db(row.get(0))?;
        if ordinal != usage.model_calls + 1 || ordinal > u64::from(MAX_PROVIDER_ATTEMPTS_PER_TURN) {
            return Err(Error::Storage("invalid trial invocation coverage"));
        }
        check_identity(&db(row.get::<_, String>(1))?, caller, model)?;
        let meta: Option<CompletionMeta> = db(row.get::<_, Option<String>>(2))?
            .as_deref()
            .map(crate::decode)
            .transpose()?;
        let input = meta.as_ref().and_then(|v| v.usage.input_tokens);
        let output = meta.as_ref().and_then(|v| v.usage.output_tokens);
        usage.model_calls += 1;
        usage.calls_without_complete_usage += u64::from(input.is_none() || output.is_none());
        usage.input_tokens = usage
            .input_tokens
            .zip(input)
            .and_then(|(a, b)| a.checked_add(b));
        usage.output_tokens = usage
            .output_tokens
            .zip(output)
            .and_then(|(a, b)| a.checked_add(b));
    }
    // No retained invocation is not evidence of zero cost on a recovered run.
    Ok((usage.model_calls != 0).then_some(usage))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bound_session_rows_not_just_matching_operations() -> Result<()> {
        let c = db(Connection::open_in_memory())?;
        db(c.execute_batch(
            "CREATE TABLE audit(seq INTEGER PRIMARY KEY,session_id TEXT);
            CREATE INDEX audit_by_session ON audit(session_id,seq);
            WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<8192)
            INSERT INTO audit(session_id) SELECT 'a' FROM n;",
        ))?;
        bound_audit_span(&c, "a")?;
        db(c.execute("INSERT INTO audit(session_id) VALUES ('a')", []))?;
        assert!(matches!(bound_audit_span(&c, "a"), Err(Error::Limit(_))));
        for reserved in 1..=3 {
            db(c.execute(
                "DELETE FROM audit WHERE seq=(SELECT MAX(seq) FROM audit)",
                [],
            ))?;
            assert!(matches!(
                require_audit_room(&c, "a", reserved),
                Err(Error::Limit(_))
            ));
            require_audit_room(&c, "a", reserved - 1)?;
        }
        db(c.execute(
            "DELETE FROM audit WHERE seq=(SELECT MAX(seq) FROM audit)",
            [],
        ))?;
        require_audit_room(&c, "a", 3)?;
        bound_audit_span(&c, "b")
    }
}
