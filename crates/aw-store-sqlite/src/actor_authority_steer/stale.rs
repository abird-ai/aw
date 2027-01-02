//! Read-only draft recovery. No receipt transition, acknowledgement or new Input.

use super::{scan_events, writer, AuthoritySteerFact, AuthoritySteerState};
use crate::{
    agent_owner::{self, AgentKey},
    context, coordination, db,
    host_operation::HostInputOperation,
    AgentInputIntent, AgentPermission, BranchInfo, SessionHandle,
};
use aw_agent_core::{
    runtime::{HostRuntime, SessionBinding},
    Error, InvocationIdentity, JournalEntry, Outcome, PrincipalId, Result, Role, TurnJournal,
    TurnRecord as Turn,
};
use aw_agent_kernel::message::{ActorMessage, ContentType, Kind, TurnTarget};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use std::num::NonZeroU64;

impl SessionHandle {
    /// Copy one stale self-sent control to an unsent editor. Recheck the
    /// original keys, authority, head and positive journal proof on every read.
    pub fn stale_control_draft(
        &self,
        add_key: &str,
        send_key: &str,
        intent: &AgentInputIntent,
        writer_epoch: u64,
    ) -> Result<String> {
        let branch = self.branch()?;
        let agent = AgentKey::new(self.session_id(), &branch.id);
        let actor = self.actor();
        let store = self.store();
        let mut conn = store.connection()?;
        let process = conn.process.as_ref().ok_or(Error::Denied(
            "control recovery requires a persistent local owner",
        ))?;
        coordination::require_journal_owner(Some(process), self.owner_incarnation())?;
        let tx = db(conn
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate))?;
        coordination::validate_process(&tx, process)?;
        if process.store_generation != 1
            || coordination::process_info(&tx, process)?.process_kind != "owner_lock"
        {
            return Err(Error::Denied("expected the original Store and owner lock"));
        }
        writer(&tx, actor, agent.session, writer_epoch)?;
        let live = crate::idle_agent_branch_in(&tx, actor, agent.session, agent.branch)?;
        let session = crate::session_in(&tx, agent.session)?;
        if session.owner != *actor
            || session.imported
            || branch.session_id != agent.session
            || branch.head != live.head
            || branch.revision != live.revision
            || branch.active_run.is_some()
            || agent_owner::lifecycle(&tx, agent)?.0 != "open"
            || context::needs_reconciliation_in(&tx, &session)?
        {
            return Err(Error::Conflict("expected the original idle private Agent"));
        }
        for permission in [AgentPermission::Control, AgentPermission::Manage] {
            agent_owner::authorize_permission(&tx, actor, agent, permission)?;
        }
        crate::resources::project::require_active_agent_project(&tx, agent)?;
        context::authorize_node(&tx, agent.session, &live.head, actor)?;
        crate::history_owner::source::require_private_audience(
            &tx,
            agent.session,
            &crate::session_owner_user(&tx, agent.session)?,
        )?;
        crate::subagents::require_detached_in(&tx, agent)?;
        crate::sandbox_owner::require_execution_in(&tx, agent.session)?;
        crate::sandbox_owner::require_released_in(&tx, agent)?;
        let (turn, request) =
            HostInputOperation::self_control_in(&tx, actor, agent, add_key, send_key, intent)?;
        if turn.checked_add(1) != Some(session.next_turn)
            || crate::actor_control::has_current_matching_in(&tx, agent.session, |f| {
                f.state.needs_inspection() || f.admission.turn_id == turn
            })?
        {
            return Err(Error::Conflict("Turn changed or has competing controls"));
        }
        let fact = accepted_in(&tx, agent, turn, &request, writer_epoch)?;
        require_unobserved_in(&tx, actor, &live, &fact)?;
        let mut text = store.read_steer_text(&fact)?;
        crate::agent_input_plan::validate_text(&text)?;
        db(tx.commit())?;
        Ok(std::mem::take(&mut *text))
    }
}

// One exact Prepared → Accepted pair, never a missing or conflicting boundary,
// another control at that ordinal, or a later Unknown/Applied disposition.
fn accepted_in(
    c: &Connection,
    agent: AgentKey<'_>,
    turn: u64,
    id: &str,
    epoch: u64,
) -> Result<AuthoritySteerFact> {
    let mut history = Vec::new();
    scan_events(c, agent.session, |_, fact| {
        if history.len() < 3 && (fact.request.turn_id == turn || fact.request.request_id == id) {
            history.push(fact);
        }
    })?;
    let conflict = || Error::Conflict("expected one Accepted control; inspect, do not resend");
    let [prepared, accepted] = history.as_slice() else {
        return Err(conflict());
    };
    let request = &accepted.request;
    request.validate()?;
    if request.session_id != agent.session
        || request.branch_id != agent.branch
        || request.canonical_target != format!("{}/t:{turn}", agent_owner::canonical_ref(c, agent)?)
        || request.turn_id != turn
        || request.request_id != id
        || request.participant.is_some()
        || request.writer_epoch != epoch
        || prepared.request != *request
        || prepared.state != AuthoritySteerState::Prepared
        || prepared.revision != 1
        || prepared.segment_ordinal.is_some()
        || prepared.segment_fingerprint.is_some()
        || prepared.payload_ref != accepted.payload_ref
        || prepared.payload_sha256 != accepted.payload_sha256
        || accepted.state != AuthoritySteerState::Accepted
        || accepted.revision != 2
        || accepted.segment_ordinal != Some(2)
        || accepted.segment_fingerprint.is_none_or(|fp| fp == [0; 32])
    {
        return Err(conflict());
    }
    Ok(history.pop().expect("checked pair"))
}

struct Opening {
    run: String,
    head: String,
    revision: u64,
    identity: String,
    metadata: Option<String>,
    result: String,
}

// Only the original native opening, positively closed on segment one. A
// terminal status, absent segment or zero model counts alone prove nothing.
fn require_unobserved_in(
    c: &Connection,
    actor: &PrincipalId,
    branch: &BranchInfo,
    fact: &AuthoritySteerFact,
) -> Result<()> {
    let r = &fact.request;
    let conflict = || Error::Conflict("no proof the control went unused; inspect, do not resend");
    let opening = db(c.query_row(
        "SELECT r.id,r.produced_from_head,r.produced_from_revision,r.identity_json,i.metadata_json,t.payload
         FROM runs r JOIN nodes p ON p.session_id=r.session_id AND p.id=r.prompt_node AND p.kind='prompt'
         JOIN nodes t ON t.session_id=r.session_id AND t.id=r.final_node AND t.kind='turn'
         JOIN llm_operations o ON o.id=r.operation_id
         JOIN llm_attempts a ON a.run_id=r.id AND a.operation_id=o.id AND a.attempt_no=r.attempt_no
         JOIN invocation_receipts i ON i.run_id=r.id AND i.ordinal=1
         WHERE r.session_id=?1 AND r.branch_id=?2 AND r.turn_id=?3 AND r.produced_from_writer_epoch=?4
           AND r.attach_status='attached' AND r.final_node=?5 AND r.produced_from_revision+2=?6
           AND r.status IN ('completed','failed') AND r.status=json_extract(t.payload,'$.outcome')
           AND r.ended_at IS NOT NULL AND r.possible_effect=0 AND r.owner_store_generation=1
           AND r.event_input_delivery_id IS NULL AND r.attempt_no=1
           AND t.parent_id=p.id AND p.parent_id=r.produced_from_head AND t.actor=?7 AND p.actor=?7
           AND json_extract(p.payload,'$.turn_id')=?3 AND json_type(p.payload,'$.has_input_media') IS NULL
           AND json_extract(p.payload,'$.prompt')=json_extract(t.payload,'$.prompt')
           AND o.session_id=?1 AND o.origin_branch_id=?2 AND o.origin_writer_epoch=?4
           AND o.origin_head=r.produced_from_head AND o.origin_revision=r.produced_from_revision
           AND o.prompt_node=p.id AND o.actor=?7 AND o.identity_json=r.identity_json
           AND o.routing_operation_id IS NULL AND o.state=r.status AND o.settled_at IS NOT NULL
           AND a.dispatch_state='provider_settled' AND a.outcome=r.status AND a.settled_at IS NOT NULL
           AND i.state='received' AND i.identity_json=r.identity_json
           AND NOT EXISTS(SELECT 1 FROM invocation_receipts WHERE run_id=r.id AND ordinal<>1)
           AND NOT EXISTS(SELECT 1 FROM run_input_attribution WHERE run_id=r.id AND message_index<>0)
           AND NOT EXISTS(SELECT 1 FROM llm_attempts WHERE operation_id=o.id AND attempt_no<>1)
           AND NOT EXISTS(SELECT 1 FROM retry_schedules WHERE operation_id=o.id)
           AND NOT EXISTS(SELECT 1 FROM hazards WHERE run_id=r.id)
           AND NOT EXISTS(SELECT 1 FROM web_requests WHERE native_run_id=r.id)
           AND NOT EXISTS(SELECT 1 FROM pipeline_step_attempts WHERE native_run_id=r.id)",
        params![r.session_id, r.branch_id, r.turn_id, r.writer_epoch, branch.head, branch.revision, actor.as_str()],
        |row| Ok(Opening {
            run: row.get(0)?, head: row.get(1)?, revision: row.get(2)?, identity: row.get(3)?,
            metadata: row.get(4)?, result: row.get(5)?,
        }),
    ).optional())?.ok_or_else(conflict)?;
    let turn: Turn = crate::decode(&opening.result)?;
    let identity: InvocationIdentity = crate::decode(&opening.identity)?;
    // Match the immutable dispatch, not the opening Input's later disposition.
    // Failed steer finalization can leave that independent Input held for review.
    let input = crate::actor_admission::source_dispatch_in(
        c,
        &r.session_id,
        &r.branch_id,
        &opening.head,
        opening.revision,
        r.turn_id,
        r.writer_epoch,
        &turn.prompt,
        false,
    )?;
    if input.session_id != r.session_id
        || !crate::is_sha256_id(&input.request_id, "ui_")
        || input.sender != input.target
        || input.priority != 0
        || identity.actor != *actor
        || identity.inference_executor != "local"
        || turn.actor.as_ref() != Some(actor)
        || turn.id != r.turn_id
        || turn.model != identity.model
        || turn.profile != identity.account_id
        || turn.needs_reconciliation
        || !turn.tool_records.is_empty()
    {
        return Err(conflict());
    }
    let receiver = input.target.parse().map_err(|_| conflict())?;
    let binding =
        SessionBinding::from_trusted_host(&r.session_id, NonZeroU64::new(r.writer_epoch))?;
    let message = ActorMessage {
        id: input.message_id,
        source_sequence: input.message_id,
        from: receiver,
        to: receiver,
        kind: Kind::Input,
        turn: TurnTarget::Exact(r.turn_id),
        priority: input.priority,
        payload: turn.prompt,
        content_type: ContentType::Text,
    };
    let expected = HostRuntime::initial_authority_segment(
        actor, receiver, &binding, &message, r.turn_id, None,
    )?;
    let mut query = db(c.prepare_cached(
        "SELECT payload,seq,kind FROM run_events WHERE run_id=?1 ORDER BY seq LIMIT 6",
    ))?;
    let mut rows = db(query.query([&opening.run]))?;
    let mut next = || {
        db(rows.next())?
            .map(crate::journal::sequenced_journal_row)
            .transpose()
            .map(|event| event.map(|(_, entry)| entry))
    };
    let (
        Some(JournalEntry::AuthoritySegmentStarted { segment }),
        Some(JournalEntry::ModelInvocationAdmitted { admission }),
        Some(JournalEntry::InvocationStarted {
            ordinal: 1,
            identity: started,
            tool_declarations,
        }),
        Some(JournalEntry::InvocationFinished { record }),
    ) = (next()?, next()?, next()?, next()?)
    else {
        return Err(conflict());
    };
    admission.validate()?;
    let Some((user, rest)) = turn.context_messages.split_first() else {
        return Err(conflict());
    };
    if segment != expected
        || fact.segment_fingerprint == Some(segment.fingerprint)
        || admission.ordinal != 1
        || admission.authority_segment != segment.ordinal
        || admission.authority_fingerprint != segment.fingerprint
        || admission.identity != identity
        || started != identity
        || record.identity != identity
        || record.ordinal != 1
        || tool_declarations != admission.tool_declarations
        || record.tool_declarations != tool_declarations
        || record.meta.as_ref().map(crate::json).transpose()? != opening.metadata
        || turn.meta != record.meta
        || crate::json(&turn.invocations)? != crate::json(&[&record])?
        || user.role != Role::User
        || user.content != message.payload
    {
        return Err(conflict());
    }
    match (turn.outcome, record.outcome.as_str(), next()?, rest) {
        (
            Outcome::Completed,
            "response_received",
            Some(JournalEntry::Assistant { message }),
            [reply],
        ) if record.meta.as_ref().is_some_and(|m| m.complete())
            && message.role == Role::Assistant
            && message.tool_calls.is_empty()
            && message.content == turn.answer
            && !turn.answer.trim().is_empty()
            && turn.error.is_none()
            && crate::json(&message)? == crate::json(reply)?
            && next()?.is_none() =>
        {
            Ok(())
        }
        (Outcome::Failed, "not_dispatched", None, [])
            if record.meta.is_none() && turn.answer.is_empty() =>
        {
            Ok(())
        }
        _ => Err(conflict()),
    }
}
