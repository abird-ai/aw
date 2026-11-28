//! Native adoption and constraints retained by the original operation owners.
use crate::{
    actor_queue, agent_owner, audit, db, harness, host_operation, turn_observation,
    workspace_writer, AgentPermission, SessionStore,
};
use aw_agent_core::{Error, HarnessExecutionPin, PrincipalId, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HarnessBinding {
    pub agent_ref: String,
    pub revision: String,
    pub digest: String,
    pub binding_revision: u64,
}

fn binding_in(
    connection: &Connection,
    caller: &PrincipalId,
    scope: &harness::Scope,
) -> Result<Option<HarnessBinding>> {
    let (revision, binding_revision): (Option<String>, u64) = db(connection.query_row(
        "SELECT desired_harness_revision,harness_binding_rev FROM agent_state_current
         WHERE session_id=?1 AND branch_id=?2",
        params![scope.session, scope.branch],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ))?;
    match revision {
        None if binding_revision == 0 => Ok(None),
        Some(revision) if binding_revision > 0 => {
            let digest = harness::candidate_digest_in(connection, caller, scope, &revision)?;
            let binding = HarnessBinding {
                agent_ref: agent_owner::canonical_ref(
                    connection,
                    agent_owner::AgentKey::new(&scope.session, &scope.branch),
                )?,
                revision,
                digest,
                binding_revision,
            };
            pin(&binding).validate()?;
            Ok(Some(binding))
        }
        _ => Err(Error::Storage("invalid stored harness binding")),
    }
}

fn pin(binding: &HarnessBinding) -> HarnessExecutionPin {
    HarnessExecutionPin {
        revision: binding.revision.clone(),
        digest: binding.digest.clone(),
        binding_revision: binding.binding_revision,
    }
}

/// The original operation owner, rather than a caller-provided pin, selects this
/// constraint. Historical absence must never become a reconstructed selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HarnessConstraint {
    Legacy,
    Unbound,
    Exact(HarnessExecutionPin),
}

pub(crate) fn current_constraint_in(
    connection: &Connection,
    caller: &PrincipalId,
    session: &str,
    branch: &str,
) -> Result<HarnessConstraint> {
    let selected: Option<String> = db(connection.query_row(
        "SELECT desired_harness_revision FROM agent_state_current
         WHERE session_id=?1 AND branch_id=?2",
        params![session, branch],
        |row| row.get(0),
    ))?;
    if selected.is_none() {
        return Ok(HarnessConstraint::Unbound);
    }
    let reference =
        agent_owner::canonical_ref(connection, agent_owner::AgentKey::new(session, branch))?;
    let scope = harness::authorize_origin(connection, caller, &reference, false)?;
    let binding = binding_in(connection, caller, &scope)?
        .ok_or(Error::Storage("selected harness binding disappeared"))?;
    Ok(HarnessConstraint::Exact(pin(&binding)))
}

pub(crate) fn constraint_from_run_in(
    connection: &Connection,
    run: &str,
) -> Result<HarnessConstraint> {
    let row: Option<(Option<String>, Option<String>, Option<String>, Option<u64>)> =
        db(connection
            .query_row(
                "SELECT h.run_id,h.revision,c.digest,h.binding_revision
             FROM runs r LEFT JOIN run_harness h ON h.run_id=r.id
             LEFT JOIN harness_candidates c ON c.revision=h.revision
             WHERE r.id=?1",
                [run],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional())?;
    match row {
        Some((None, None, None, None)) => Ok(HarnessConstraint::Legacy),
        Some((Some(_), None, None, Some(0))) => Ok(HarnessConstraint::Unbound),
        Some((Some(_), Some(revision), Some(digest), Some(binding_revision))) => {
            let pin = HarnessExecutionPin {
                revision,
                digest,
                binding_revision,
            };
            pin.validate()?;
            Ok(HarnessConstraint::Exact(pin))
        }
        None => Err(Error::Denied("original admitted run is unavailable")),
        _ => Err(Error::Storage("invalid admitted harness constraint")),
    }
}

/// Access to a retained source candidate, without claiming native execution of
/// its instructions or limits. Operation owners establish the source identity.
pub(crate) fn authorize_constraint_in(
    connection: &Connection,
    caller: &PrincipalId,
    session: &str,
    branch: &str,
    constraint: &HarnessConstraint,
) -> Result<Option<HarnessBinding>> {
    let HarnessConstraint::Exact(expected) = constraint else {
        return Ok(None);
    };
    expected.validate()?;
    let reference =
        agent_owner::canonical_ref(connection, agent_owner::AgentKey::new(session, branch))?;
    let scope = harness::authorize_origin(connection, caller, &reference, false)?;
    let digest = harness::candidate_digest_in(connection, caller, &scope, &expected.revision)?;
    if digest != expected.digest {
        return Err(Error::Storage(
            "admitted harness digest differs from candidate",
        ));
    }
    Ok(Some(HarnessBinding {
        agent_ref: reference,
        revision: expected.revision.clone(),
        digest,
        binding_revision: expected.binding_revision,
    }))
}

/// A paid decision keeps an active source Turn's provenance. A new ordinary
/// decision uses the current default; workflow-bound decisions resolve their
/// original receipt separately before calling the common admission owner.
#[cfg(feature = "routing")]
pub(crate) fn source_constraint_in(
    connection: &Connection,
    caller: &PrincipalId,
    session: &str,
    branch: &str,
) -> Result<HarnessConstraint> {
    crate::authorize(connection, session, caller, true)?;
    let source = crate::branch_in(connection, session, branch)?;
    crate::context::authorize_node(connection, session, &source.head, caller)?;
    let constraint = if let Some(run) = source.active_run.as_deref() {
        let owned: bool = db(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM runs
             WHERE id=?1 AND session_id=?2 AND branch_id=?3 AND status='running')",
            params![run, session, source.id],
            |row| row.get(0),
        ))?;
        if !owned {
            return Err(Error::Storage("source Turn does not belong to its Agent"));
        }
        constraint_from_run_in(connection, run)?
    } else {
        current_constraint_in(connection, caller, session, &source.id)?
    };
    authorize_constraint_in(connection, caller, session, &source.id, &constraint)?;
    Ok(constraint)
}

/// Exact working execution additionally requires the real native preparation.
pub(crate) fn validate_constraint_in(
    connection: &Connection,
    caller: &PrincipalId,
    session: &str,
    branch: &str,
    constraint: &HarnessConstraint,
    prepared: Option<&HarnessExecutionPin>,
) -> Result<Option<HarnessBinding>> {
    let binding = authorize_constraint_in(connection, caller, session, branch, constraint)?;
    match constraint {
        HarnessConstraint::Legacy | HarnessConstraint::Unbound if prepared.is_none() => Ok(binding),
        HarnessConstraint::Legacy | HarnessConstraint::Unbound => {
            Err(Error::Conflict("operation has no exact harness selection"))
        }
        HarnessConstraint::Exact(expected) => {
            let prepared = prepared.ok_or(Error::Denied(
                "selected harness requires its exact native preparation",
            ))?;
            prepared.validate()?;
            if prepared != expected {
                return Err(Error::Conflict(
                    "prepared harness differs from operation constraint",
                ));
            }
            Ok(binding)
        }
    }
}

pub(crate) fn require_open_admission_in(
    connection: &Connection,
    session: &str,
    branch: &str,
) -> Result<()> {
    let (lifecycle, admission) =
        agent_owner::lifecycle(connection, agent_owner::AgentKey::new(session, branch))?;
    if lifecycle != "open" || admission != "open" {
        return Err(Error::Denied("harness Agent is not open for admission"));
    }
    Ok(())
}

pub(crate) fn retry_constraint_in(
    connection: &Connection,
    caller: &PrincipalId,
    operation: &str,
) -> Result<HarnessConstraint> {
    let row: Option<(String, String, String, String, String)> = db(connection
        .query_row(
            "SELECT session_id,origin_head,actor,state,retry_policy_json
         FROM llm_operations WHERE id=?1",
            [operation],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .optional())?;
    let (session, head, actor, state, policy) = row.ok_or(Error::Denied(
        "retry operation is unavailable or not permitted",
    ))?;
    crate::authorize(connection, &session, caller, true)?;
    if actor != caller.as_str() {
        return Err(Error::Denied("retry must retain its original actor"));
    }
    crate::context::authorize_node(connection, &session, &head, caller)?;
    if !matches!(
        state.as_str(),
        "interrupted" | "failed" | "needs_attention" | "retry_scheduled"
    ) {
        return Err(Error::Conflict("operation is not awaiting retry"));
    }
    let policy: crate::RetryPolicy = crate::decode(&policy)?;
    policy.validate()?;
    let schedule: Option<String> = db(connection
        .query_row(
            "SELECT state FROM retry_schedules WHERE operation_id=?1",
            [operation],
            |row| row.get(0),
        )
        .optional())?;
    match policy.mode {
        crate::RetryMode::Interactive if schedule.as_deref() != Some("waiting_user") => {
            return Err(Error::Denied(
                "interactive retry requires its original authorization",
            ));
        }
        crate::RetryMode::Autonomous if schedule.as_deref() != Some("claimed") => {
            return Err(Error::Denied(
                "autonomous retry requires its original due claim",
            ));
        }
        _ => {}
    }
    let attempts: u32 = db(connection.query_row(
        "SELECT count(*) FROM llm_attempts WHERE operation_id=?1",
        [operation],
        |row| row.get(0),
    ))?;
    if attempts >= policy.max_attempts.max(1) {
        return Err(Error::Conflict("retry policy exhausted before dispatch"));
    }
    let run: String = db(connection
        .query_row(
            "SELECT id FROM runs WHERE operation_id=?1 ORDER BY attempt_no LIMIT 1",
            [operation],
            |row| row.get(0),
        )
        .optional())?
    .ok_or(Error::Storage(
        "retry operation has no original admitted run",
    ))?;
    constraint_from_run_in(connection, &run)
}

pub(crate) fn record_constraint_in(
    connection: &Connection,
    run: &str,
    constraint: &HarnessConstraint,
) -> Result<()> {
    let (revision, binding_revision) = match constraint {
        HarnessConstraint::Legacy => return Ok(()),
        HarnessConstraint::Unbound => (None, 0),
        HarnessConstraint::Exact(pin) => {
            pin.validate()?;
            (Some(pin.revision.as_str()), pin.binding_revision)
        }
    };
    db(connection.execute(
        "INSERT INTO run_harness(run_id,revision,binding_revision) VALUES(?1,?2,?3)",
        params![run, revision, binding_revision],
    ))?;
    Ok(())
}

fn require_workflow_quiescence_in(
    connection: &Connection,
    session: &str,
    branch: &str,
) -> Result<()> {
    // These original owner tables exist independently of compiled adapters.
    // Pending work without an exact target does not own every Agent.
    let outstanding: bool = db(connection.query_row(
        "SELECT
         EXISTS(SELECT 1 FROM pipeline_runs
           WHERE session_id=?1 AND branch_id=?2
             AND state IN ('admitted','running_external','waiting_approval'))
         OR EXISTS(SELECT 1 FROM pipeline_step_attempts
           WHERE kind='agent' AND state='started'
             AND json_extract(receipt_json,'$.session_id')=?1
             AND json_extract(receipt_json,'$.branch_id')=?2)
         OR EXISTS(SELECT 1 FROM routing_operations o
           WHERE session_id=?1 AND branch_id=?2
             AND (state IN ('admitted','classifier_started','unknown_external_effect')
               OR (state='selected' AND consumed_at IS NULL)
               OR EXISTS(SELECT 1 FROM routing_attempts a
                 WHERE a.operation_id=o.id AND a.state IN ('started','unknown_external_effect'))))
         OR EXISTS(SELECT 1 FROM planner_operations
           WHERE parent_session_id=?1 AND parent_branch_id=?2
             AND state IN ('admitted','started','planned','running','unknown'))
         OR EXISTS(SELECT 1 FROM planner_task_runs
           WHERE child_session_id=?1 AND state='running')
         OR EXISTS(SELECT 1 FROM delegation_roots
           WHERE root_session_id=?1 AND root_branch_id=?2 AND state='active')
         OR EXISTS(SELECT 1 FROM delegation_child_allocations
           WHERE ((parent_session_id=?1 AND parent_branch_id=?2) OR child_session_id=?1)
             AND state IN ('reserved','bound','running'))
         OR EXISTS(SELECT 1 FROM delegation_model_attempts
           WHERE child_session_id=?1 AND state IN ('started','unknown'))
         OR EXISTS(SELECT 1 FROM subagent_sessions
           WHERE ((parent_session_id=?1 AND parent_branch_id=?2) OR child_session_id=?1)
             AND state IN ('admitted','running'))
         OR EXISTS(SELECT 1 FROM subagent_execution_bindings
           WHERE ((parent_session_id=?1 AND parent_branch_id=?2) OR child_session_id=?1)
             AND state<>'removed')",
        params![session, branch],
        |row| row.get(0),
    ))?;
    if outstanding {
        return Err(Error::Conflict(
            "initial harness adoption requires original workflow and delegation custody to settle",
        ));
    }
    Ok(())
}

impl SessionStore {
    /// Trusted native adoption after exact handle preparation. This records only
    /// the initial selection; it cannot replace a previously selected harness.
    pub fn host_harness_bind_native(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        target_ref: &str,
        revision: &str,
        digest: &str,
    ) -> Result<HarnessBinding> {
        HarnessExecutionPin {
            revision: revision.to_owned(),
            digest: digest.to_owned(),
            binding_revision: 1,
        }
        .validate()?;
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        harness::authorize_origin(&transaction, caller, origin_ref, false)?;
        let scope = harness::authorize_origin(&transaction, caller, target_ref, false)?;
        let agent = agent_owner::AgentKey::new(&scope.session, &scope.branch);
        agent_owner::authorize_permission(&transaction, caller, agent, AgentPermission::Manage)?;
        workspace_writer::require_workspace_writer_for_session(&transaction, &scope.session)?;
        let stored_digest = harness::candidate_digest_in(&transaction, caller, &scope, revision)?;
        if digest != stored_digest {
            return Err(Error::Conflict(
                "native preparation differs from candidate digest",
            ));
        }
        if let Some(existing) = binding_in(&transaction, caller, &scope)? {
            if existing.revision != revision
                || existing.digest != digest
                || existing.binding_revision != 1
            {
                return Err(Error::Conflict(
                    "Agent already adopted a different harness; live activation is unavailable",
                ));
            }
            db(transaction.commit())?;
            return Ok(existing);
        }
        let (lifecycle, _) = agent_owner::lifecycle(&transaction, agent)?;
        if lifecycle != "open" {
            return Err(Error::Denied(
                "initial harness adoption requires an open Agent",
            ));
        }
        actor_queue::require_structural_quiescence_in(&transaction, &scope.session, &scope.branch)?;
        require_workflow_quiescence_in(&transaction, &scope.session, &scope.branch)?;
        let ran: bool = db(transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM runs WHERE session_id=?1 AND branch_id=?2)",
            params![scope.session, scope.branch],
            |row| row.get(0),
        ))?;
        if ran {
            return Err(Error::Conflict(
                "initial harness adoption requires an Agent without admitted Turns",
            ));
        }
        let changed = db(transaction.execute(
            "UPDATE agent_state_current
             SET desired_harness_revision=?1,harness_binding_rev=1
             WHERE session_id=?2 AND branch_id=?3
               AND desired_harness_revision IS NULL AND harness_binding_rev=0",
            params![revision, scope.session, scope.branch],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict(
                "initial harness binding changed concurrently",
            ));
        }
        agent_owner::changed(&transaction, agent)?;
        audit(
            &transaction,
            &scope.session,
            caller,
            "harness.bound",
            serde_json::json!({
                "branch_id": scope.branch,
                "revision": revision,
                "digest": digest,
                "binding_revision": 1,
            }),
        )?;
        let result = HarnessBinding {
            agent_ref: target_ref.to_owned(),
            revision: revision.to_owned(),
            digest: digest.to_owned(),
            binding_revision: 1,
        };
        db(transaction.commit())?;
        self.signal_event_wake();
        Ok(result)
    }

    /// Current private selection, with no executable-readiness assertion.
    pub fn host_harness_binding(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        target_ref: &str,
    ) -> Result<Option<HarnessBinding>> {
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        harness::authorize_origin(&transaction, caller, origin_ref, false)?;
        let scope = harness::authorize_origin(&transaction, caller, target_ref, false)?;
        let result = binding_in(&transaction, caller, &scope)?;
        db(transaction.commit())?;
        Ok(result)
    }

    /// Exact identity captured with original admission. None is honest absence,
    /// never a reconstructed or current-default historical association.
    pub fn host_harness_for_turn(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        turn_ref: &str,
    ) -> Result<Option<HarnessBinding>> {
        let (target_ref, turn_id) = host_operation::canonical_target(turn_ref, true)?;
        let turn_id = turn_id.ok_or(Error::Protocol("Turn reference is required"))?;
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let authority =
            turn_observation::authorize_read_in(&transaction, caller, origin_ref, &target_ref)?;
        harness::authorize_origin(&transaction, caller, origin_ref, false)?;
        let scope = harness::authorize_origin(&transaction, caller, &target_ref, false)?;
        let (turn, _) =
            turn_observation::turn_in(&transaction, caller, &authority, turn_ref, turn_id)?;
        if turn.is_none() {
            db(transaction.commit())?;
            return Ok(None);
        }
        let stored: Option<(String, u64)> = db(transaction
            .query_row(
                "SELECT h.revision,h.binding_revision FROM runs r
                 JOIN run_harness h ON h.run_id=r.id
                 WHERE r.session_id=?1 AND r.branch_id=?2 AND r.turn_id=?3 AND h.revision IS NOT NULL",
                params![authority.session, authority.branch, turn_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional())?;
        let result = stored
            .map(|(revision, binding_revision)| -> Result<HarnessBinding> {
                let digest = harness::candidate_digest_in(&transaction, caller, &scope, &revision)?;
                let result = HarnessBinding {
                    agent_ref: target_ref,
                    revision,
                    digest,
                    binding_revision,
                };
                pin(&result).validate()?;
                Ok(result)
            })
            .transpose()?;
        db(transaction.commit())?;
        Ok(result)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use aw_agent_core::{
        AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity, Outcome, Turn,
        TurnJournal, TurnStart,
    };
    use aw_control::{
        ComponentBinding, ComponentRef, ComponentRole, HarnessDefinition, HarnessLimits,
    };
    use std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
    };

    pub(crate) struct PrivateTemp(pub(crate) PathBuf);
    impl PrivateTemp {
        pub(crate) fn new() -> Self {
            let path = std::env::temp_dir().join(crate::id("aw-harness-binding").unwrap());
            aw_platform::ensure_private_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for PrivateTemp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn create(
        store: &SessionStore,
        actor: &PrincipalId,
        root: &Path,
    ) -> (crate::SessionInfo, crate::BranchInfo, String) {
        let (session, branch) = store
            .create(
                actor,
                "harness admission",
                crate::SessionBinding {
                    working_directory: root.to_owned(),
                    tool_root: root.to_owned(),
                    system_prompt: "legacy instructions".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let reference = agent_owner::canonical_ref(
            &store.connection().unwrap(),
            agent_owner::AgentKey::new(&session.id, &branch.id),
        )
        .unwrap();
        (session, branch, reference)
    }

    pub(crate) fn definition() -> HarnessDefinition {
        let components = [
            ComponentRole::Context,
            ComponentRole::Strategy,
            ComponentRole::Route,
            ComponentRole::Toolset,
        ]
        .map(|role| ComponentBinding {
            component: ComponentRef {
                role,
                owner: "fixture.native".into(),
                id: "default".into(),
                revision: "exact-v1".into(),
                contract_version: 1,
            },
            dependencies: vec![],
        });
        HarnessDefinition {
            definition_schema: 1,
            name: "native adoption".into(),
            instructions: vec!["private native instructions".into()],
            context: components[0].component.clone(),
            strategy: components[1].component.clone(),
            route: components[2].component.clone(),
            toolset: components[3].component.clone(),
            limits: HarnessLimits {
                max_model_rounds: 2,
                max_tool_calls: 1,
                max_children: 0,
                max_depth: 0,
                max_output_bytes: 1024,
            },
            settings: BTreeMap::new(),
            components: components.into_iter().collect(),
        }
    }

    pub(crate) fn turn_start(actor: &PrincipalId) -> TurnStart {
        TurnStart {
            turn_id: 1,
            prompt: "original admission".into(),
            identity: InvocationIdentity {
                actor: actor.clone(),
                account_id: "fixture-account".into(),
                account_owner: AccountOwner::User(actor.clone()),
                payer: BillingOwner::User(actor.clone()),
                credential_custody: CredentialCustody::UserDevice("fixture-local".into()),
                credential_version: None,
                inference_executor: "fixture-local".into(),
                model: "model".into(),
                grant_revision: 1,
            },
        }
    }

    pub(crate) fn completed(start: &TurnStart) -> Turn {
        Turn {
            id: start.turn_id,
            prompt: start.prompt.clone(),
            answer: "settled fixture".into(),
            model: start.identity.model.clone(),
            profile: start.identity.account_id.clone(),
            outcome: Outcome::Completed,
            meta: None,
            error: None,
            actor: Some(start.identity.actor.clone()),
            tool_records: vec![],
            invocations: vec![],
            context_messages: vec![],
            needs_reconciliation: false,
        }
    }

    #[tokio::test]
    async fn initial_native_binding_pins_original_admission_and_survives_reopen() {
        let temp = PrivateTemp::new();
        let owner = PrincipalId::new("internal:fixture:harness-binding-owner").unwrap();
        let collaborator =
            PrincipalId::new("internal:fixture:harness-binding-collaborator").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch, reference) = create(&store, &owner, &temp.0);
        let candidate = store
            .host_harness_prepare(&owner, &reference, "candidate", definition())
            .unwrap();

        // Upgrade a populated candidate owner, without fabricating old Turn identity.
        {
            let connection = store.connection().unwrap();
            connection.execute_batch(
                "DROP TABLE routing_harness_constraints;
                 DROP TABLE pipeline_harness_constraints;
                 DROP TRIGGER pipeline_step_agent_target_immutable;
                 DROP TRIGGER pipeline_step_native_run_immutable;
                 DROP INDEX pipeline_step_native_run;
                 ALTER TABLE pipeline_step_attempts DROP COLUMN native_run_id;
                 ALTER TABLE pipeline_step_attempts DROP COLUMN agent_prompt_sha256;
                 ALTER TABLE pipeline_step_attempts DROP COLUMN agent_branch_id;
                 ALTER TABLE pipeline_step_attempts DROP COLUMN agent_session_id;
                 ALTER TABLE pipeline_runs DROP COLUMN harness_constraint_version;
                 DROP TABLE run_harness;
                 ALTER TABLE agent_state_current DROP COLUMN harness_binding_rev;
                 ALTER TABLE agent_state_current DROP COLUMN desired_harness_revision;
                 UPDATE store_meta SET value='63' WHERE key='schema_epoch';
                 UPDATE schema_meta SET schema_epoch=63,activation_epoch=63,migration_phase='ready' WHERE singleton=1;
                 UPDATE migration_lease SET holder_client_id=NULL,current_epoch=63,target_epoch=NULL,lease_expires_at=NULL WHERE singleton=1;
                 PRAGMA user_version=63;"
            ).unwrap();
        }
        drop(store);
        let store = SessionStore::open(&temp.0).unwrap();
        assert!(store
            .host_harness_binding(&owner, &reference, &reference)
            .unwrap()
            .is_none());
        assert!(store
            .host_harness_for_turn(&owner, &reference, &format!("{reference}/t:1"),)
            .unwrap()
            .is_none());
        let (_, handle) = store.activate(&owner, &session.id, &branch.id).unwrap();
        let start = turn_start(&owner);
        let pin = HarnessExecutionPin {
            revision: candidate.revision.as_str().to_owned(),
            digest: candidate.digest.clone(),
            binding_revision: 1,
        };
        assert!(handle
            .validate_harness(&start.identity, &start.prompt, Some(&pin))
            .await
            .is_err());
        assert!(handle
            .begin_with_harness(start.clone(), pin.clone())
            .await
            .is_err());

        // Existing workflow intent fences adoption even without a Turn or
        // a compiled pipeline adapter. Both exact target forms use their owner.
        {
            let connection = store.connection().unwrap();
            let user = crate::user_for_principal(&connection, &owner)
                .unwrap()
                .unwrap();
            connection
                .execute(
                    "INSERT INTO pipelines(id,owner_user_id,name,status,created_at)
                 VALUES('fixture-pipeline',?1,'fixture-pipeline','active',0)",
                    [&user],
                )
                .unwrap();
            connection.execute(
                "INSERT INTO pipeline_revisions(
                    revision_id,pipeline_id,revision_no,definition_sha256,definition_json,created_by_user_id,created_at
                 ) VALUES('fixture-pipeline-revision','fixture-pipeline',1,?1,'{}',?2,0)",
                params!["0".repeat(64),user],
            ).unwrap();
            connection.execute(
                "INSERT INTO pipeline_runs(
                    id,pipeline_id,revision_id,actor_user_id,session_id,branch_id,request_id,
                    request_fingerprint,state,run_revision,next_step_index,input_utf8,current_utf8,
                    deadline_at,created_at,updated_at
                 ) VALUES('fixture-pipeline-run','fixture-pipeline','fixture-pipeline-revision',
                    ?1,?2,?3,'fixture-request',?4,'admitted',1,0,X'61',X'61',9223372036854775807,0,0)",
                params![user,session.id,branch.id,"0".repeat(64)],
            ).unwrap();
        }
        assert!(store
            .host_harness_bind_native(&owner, &reference, &reference, &pin.revision, &pin.digest,)
            .is_err());
        {
            let connection = store.connection().unwrap();
            connection.execute(
                "UPDATE pipeline_runs SET session_id=NULL,branch_id=NULL WHERE id='fixture-pipeline-run'", [],
            ).unwrap();
            connection.execute(
                "INSERT INTO pipeline_step_attempts(
                    id,run_id,step_index,step_id,kind,state,input_sha256,receipt_json,started_at
                 ) VALUES('fixture-pipeline-attempt','fixture-pipeline-run',0,'agent','agent','started',?1,?2,0)",
                params!["0".repeat(64),serde_json::json!({
                    "intent":"agent","session_id":session.id,"branch_id":branch.id,
                }).to_string()],
            ).unwrap();
        }
        assert!(store
            .host_harness_bind_native(&owner, &reference, &reference, &pin.revision, &pin.digest,)
            .is_err());
        {
            let connection = store.connection().unwrap();
            connection.execute_batch(
                "UPDATE pipeline_step_attempts SET state='failed',settled_at=0 WHERE id='fixture-pipeline-attempt';
                 UPDATE pipeline_runs SET state='failed' WHERE id='fixture-pipeline-run';"
            ).unwrap();
        }

        let binding = store
            .host_harness_bind_native(&owner, &reference, &reference, &pin.revision, &pin.digest)
            .unwrap();
        assert_eq!(binding.binding_revision, 1);
        let agent_revision = store.agent_get(&owner, &reference).unwrap().rev;
        assert_eq!(
            store
                .host_harness_bind_native(
                    &owner,
                    &reference,
                    &reference,
                    &pin.revision,
                    &pin.digest,
                )
                .unwrap(),
            binding
        );
        assert_eq!(
            store.agent_get(&owner, &reference).unwrap().rev,
            agent_revision
        );
        let mut changed = definition();
        changed.name = "other candidate".into();
        let other = store
            .host_harness_prepare(&owner, &reference, "other", changed)
            .unwrap();
        assert!(store
            .host_harness_bind_native(
                &owner,
                &reference,
                &reference,
                other.revision.as_str(),
                &other.digest,
            )
            .is_err());
        assert!(handle
            .validate_harness(&start.identity, &start.prompt, None)
            .await
            .is_err());
        assert!(handle.begin(start.clone()).await.is_err());
        let mut wrong = pin.clone();
        wrong.digest = "0".repeat(64);
        assert!(handle
            .validate_harness(&start.identity, &start.prompt, Some(&wrong))
            .await
            .is_err());
        assert!(handle
            .begin_with_harness(start.clone(), wrong)
            .await
            .is_err());
        {
            let connection = store.connection().unwrap();
            assert_eq!(
                connection
                    .query_row("SELECT count(*) FROM runs", [], |row| row.get::<_, u64>(0),)
                    .unwrap(),
                0
            );
            assert_eq!(
                crate::branch_in(&connection, &session.id, &branch.id)
                    .unwrap()
                    .head,
                branch.head
            );
        }

        store
            .agent_admission(
                &owner,
                &reference,
                crate::AgentAdmission::Held,
                Some(agent_revision),
            )
            .unwrap();
        assert!(handle
            .validate_harness(&start.identity, &start.prompt, Some(&pin))
            .await
            .is_err());
        assert!(handle
            .begin_with_harness(start.clone(), pin.clone())
            .await
            .is_err());
        let held = store.agent_get(&owner, &reference).unwrap().rev;
        store
            .agent_admission(&owner, &reference, crate::AgentAdmission::Open, Some(held))
            .unwrap();

        // A different admitted actor cannot consume the owner's private binding.
        let group = store
            .create_principal_group(
                &owner,
                None,
                "harness binding collaborators",
                std::slice::from_ref(&collaborator),
            )
            .unwrap();
        let current = store.agent_get(&owner, &reference).unwrap().rev;
        store
            .agent_access_set_ref(
                &owner,
                &reference,
                &group.reference,
                Some(crate::AgentPermissions::ALL),
                current,
            )
            .unwrap();
        {
            let connection = store.connection().unwrap();
            let user = crate::user_for_principal(&connection, &collaborator)
                .unwrap()
                .unwrap();
            let domain: String = connection.query_row(
                "SELECT domain_handle FROM agent_state_current WHERE session_id=?1 AND branch_id=?2",
                params![session.id, branch.id], |row| row.get(0),
            ).unwrap();
            connection.execute(
                "INSERT OR IGNORE INTO domain_memberships(domain_id,user_id,role,status,policy_revision,joined_at)
                 VALUES(?1,?2,'member','active',1,?3)",
                params![domain,user,crate::now()],
            ).unwrap();
        }
        store.agent_get(&collaborator, &reference).unwrap();
        assert!(store
            .host_harness_binding(&collaborator, &reference, &reference)
            .is_err());
        let collaborator_start = turn_start(&collaborator);
        assert!(handle
            .validate_harness(
                &collaborator_start.identity,
                &collaborator_start.prompt,
                Some(&pin)
            )
            .await
            .is_err());
        assert!(handle
            .begin_with_harness(collaborator_start, pin.clone())
            .await
            .is_err());

        handle
            .validate_harness(&start.identity, &start.prompt, Some(&pin))
            .await
            .unwrap();
        // Current authority is checked again after successful preflight.
        {
            let connection = store.connection().unwrap();
            let user = crate::user_for_principal(&connection, &owner)
                .unwrap()
                .unwrap();
            connection
                .execute(
                    "UPDATE domain_memberships SET status='revoked' WHERE user_id=?1",
                    [user],
                )
                .unwrap();
        }
        assert!(store
            .host_harness_for_turn(&owner, &reference, &format!("{reference}/t:1"))
            .is_err());
        assert!(handle
            .begin_with_harness(start.clone(), pin.clone())
            .await
            .is_err());
        {
            let connection = store.connection().unwrap();
            let user = crate::user_for_principal(&connection, &owner)
                .unwrap()
                .unwrap();
            connection
                .execute(
                    "UPDATE domain_memberships SET status='active' WHERE user_id=?1",
                    [user],
                )
                .unwrap();
        }
        handle
            .begin_with_harness(start.clone(), pin.clone())
            .await
            .unwrap();
        let turn_ref = format!("{reference}/t:1");
        assert_eq!(
            store
                .host_harness_for_turn(&owner, &reference, &turn_ref)
                .unwrap(),
            Some(binding.clone())
        );
        assert!(handle
            .begin_with_harness(start.clone(), pin.clone())
            .await
            .is_err());
        handle.finish(completed(&start)).await.unwrap();
        {
            let connection = store.connection().unwrap();
            assert_eq!(
                connection
                    .query_row("SELECT count(*) FROM run_harness", [], |row| row
                        .get::<_, u64>(0),)
                    .unwrap(),
                1
            );
            assert!(connection
                .execute("UPDATE run_harness SET binding_revision=2", [],)
                .is_err());
            let operation: String = connection
                .query_row(
                    "SELECT operation_id FROM runs WHERE session_id=?1 AND branch_id=?2",
                    params![session.id, branch.id],
                    |row| row.get(0),
                )
                .unwrap();
            let run: String = connection
                .query_row(
                    "SELECT id FROM runs WHERE operation_id=?1 ORDER BY attempt_no LIMIT 1",
                    [&operation],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(
                constraint_from_run_in(&connection, &run).unwrap(),
                HarnessConstraint::Exact(pin.clone()),
            );
        }

        let (legacy_session, legacy_branch, legacy_ref) = create(&store, &owner, &temp.0);
        let (_, legacy) = store
            .activate(&owner, &legacy_session.id, &legacy_branch.id)
            .unwrap();
        let legacy_start = turn_start(&owner);
        legacy
            .validate_harness(&legacy_start.identity, &legacy_start.prompt, None)
            .await
            .unwrap();
        legacy.begin(legacy_start.clone()).await.unwrap();
        legacy.finish(completed(&legacy_start)).await.unwrap();
        assert!(store
            .host_harness_for_turn(&owner, &reference, &format!("{legacy_ref}/t:1"),)
            .unwrap()
            .is_none());
        assert!(store
            .host_harness_bind_native(&owner, &reference, &legacy_ref, &pin.revision, &pin.digest,)
            .is_err());

        drop(legacy);
        drop(handle);
        drop(store);
        let reopened = SessionStore::open(&temp.0).unwrap();
        assert_eq!(
            reopened
                .host_harness_binding(&owner, &reference, &reference)
                .unwrap(),
            Some(binding.clone())
        );
        assert_eq!(
            reopened
                .host_harness_for_turn(&owner, &reference, &turn_ref)
                .unwrap(),
            Some(binding.clone())
        );
        assert_eq!(
            reopened
                .host_harness_bind_native(
                    &owner,
                    &reference,
                    &reference,
                    &pin.revision,
                    &pin.digest,
                )
                .unwrap(),
            binding
        );
        let (_, restored) = reopened.activate(&owner, &session.id, &branch.id).unwrap();
        assert!(restored
            .validate_harness(&start.identity, &start.prompt, None)
            .await
            .is_err());
        restored
            .validate_harness(&start.identity, &start.prompt, Some(&pin))
            .await
            .unwrap();
    }
    #[tokio::test]
    async fn retry_retains_original_harness_across_defaults_forks_and_current_revocation() {
        let temp = PrivateTemp::new();
        let owner = PrincipalId::new("internal:fixture:harness-retry-owner").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch, reference) = create(&store, &owner, &temp.0);
        let candidate = store
            .host_harness_prepare(&owner, &reference, "original", definition())
            .unwrap();
        let binding = store
            .host_harness_bind_native(
                &owner,
                &reference,
                &reference,
                candidate.revision.as_str(),
                &candidate.digest,
            )
            .unwrap();
        let pin = pin(&binding);
        let mut revised = definition();
        revised.name = "future default".into();
        let future = store
            .host_harness_prepare(&owner, &reference, "future", revised)
            .unwrap();
        let future_pin = HarnessExecutionPin {
            revision: future.revision.as_str().to_owned(),
            digest: future.digest,
            binding_revision: 2,
        };
        let (_, handle) = store.activate(&owner, &session.id, &branch.id).unwrap();
        let start = turn_start(&owner);
        handle
            .begin_with_harness(start.clone(), pin.clone())
            .await
            .unwrap();
        // Fixture-only mutation models a future activation. No public activation
        // capability is introduced by the constraint implementation.
        {
            let connection = store.connection().unwrap();
            connection.execute(
                "UPDATE agent_state_current SET desired_harness_revision=?1,harness_binding_rev=2
                 WHERE session_id=?2 AND branch_id=?3",
                params![future_pin.revision,session.id,branch.id],
            ).unwrap();
            assert_eq!(
                current_constraint_in(&connection, &owner, &session.id, &branch.id).unwrap(),
                HarnessConstraint::Exact(future_pin.clone()),
            );
        }
        handle
            .validate_harness(&start.identity, &start.prompt, Some(&pin))
            .await
            .unwrap();
        assert!(handle
            .validate_harness(&start.identity, &start.prompt, Some(&future_pin),)
            .await
            .is_err());
        let mut failed = completed(&start);
        failed.outcome = Outcome::Failed;
        failed.answer.clear();
        failed.error = Some("fixture stopped before provider dispatch".into());
        handle.finish(failed).await.unwrap();
        let operation: String = store
            .connection()
            .unwrap()
            .query_row(
                "SELECT operation_id FROM runs WHERE session_id=?1 AND turn_id=1",
                [&session.id],
                |row| row.get(0),
            )
            .unwrap();
        let original = store.authorize_retry(&owner, &operation).unwrap();
        let fork = store
            .fork(
                &owner,
                &session.id,
                "same-context-retry",
                &original.origin_head,
            )
            .unwrap();
        let (view, retry) = store.activate(&owner, &session.id, &fork.id).unwrap();
        let mut retry_start = start.clone();
        retry_start.turn_id = view.session.next_turn;
        let guard = retry
            .bind_retry_operation_scoped(operation.clone())
            .unwrap();
        assert!(retry
            .validate_harness(&retry_start.identity, &retry_start.prompt, None)
            .await
            .is_err());
        assert!(retry
            .validate_harness(
                &retry_start.identity,
                &retry_start.prompt,
                Some(&future_pin),
            )
            .await
            .is_err());
        assert!(retry
            .validate_harness(&retry_start.identity, "different input", Some(&pin),)
            .await
            .is_err());
        let mut wrong_destination = retry_start.identity.clone();
        wrong_destination.model = "different-model".into();
        assert!(retry
            .validate_harness(&wrong_destination, &retry_start.prompt, Some(&pin),)
            .await
            .is_err());
        retry
            .validate_harness(&retry_start.identity, &retry_start.prompt, Some(&pin))
            .await
            .unwrap();
        // Passing preflight does not cache permission for final admission.
        let user = crate::user_for_principal(&store.connection().unwrap(), &owner)
            .unwrap()
            .unwrap();
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE domain_memberships SET status='revoked' WHERE user_id=?1",
                [&user],
            )
            .unwrap();
        assert!(retry
            .begin_with_harness(retry_start.clone(), pin.clone())
            .await
            .is_err());
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE domain_memberships SET status='active' WHERE user_id=?1",
                [&user],
            )
            .unwrap();
        drop(guard);
        let guard = retry
            .bind_retry_operation_scoped(operation.clone())
            .unwrap();
        retry
            .begin_with_harness(retry_start.clone(), pin.clone())
            .await
            .unwrap();
        retry.finish(completed(&retry_start)).await.unwrap();
        drop(guard);
        {
            let connection = store.connection().unwrap();
            let mut statement = connection
                .prepare("SELECT id FROM runs WHERE operation_id=?1 ORDER BY attempt_no")
                .unwrap();
            let runs = statement
                .query_map([&operation], |row| row.get::<_, String>(0))
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap();
            assert_eq!(runs.len(), 2);
            for run in runs {
                assert_eq!(
                    constraint_from_run_in(&connection, &run).unwrap(),
                    HarnessConstraint::Exact(pin.clone()),
                );
            }
            assert_eq!(
                current_constraint_in(&connection, &owner, &session.id, &fork.id).unwrap(),
                HarnessConstraint::Unbound,
            );
        }
        // An ordinary new operation remains governed by its Agent default.
        assert!(retry
            .validate_harness(&retry_start.identity, &retry_start.prompt, Some(&pin),)
            .await
            .is_err());
        let (unbound_session, unbound_branch, _) = create(&store, &owner, &temp.0);
        let (_, unbound) = store
            .activate(&owner, &unbound_session.id, &unbound_branch.id)
            .unwrap();
        let unbound_start = turn_start(&owner);
        unbound.begin(unbound_start.clone()).await.unwrap();
        unbound.finish(completed(&unbound_start)).await.unwrap();
        let connection = store.connection().unwrap();
        let run: String = connection
            .query_row(
                "SELECT id FROM runs WHERE session_id=?1",
                [&unbound_session.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            constraint_from_run_in(&connection, &run).unwrap(),
            HarnessConstraint::Unbound
        );
        assert!(connection
            .execute("DELETE FROM run_harness WHERE run_id=?1", [&run])
            .is_err());
    }
}
