//! Initial native adoption; exact execution identity stays with the original run.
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

pub(crate) fn validate_admission_in(
    connection: &Connection,
    caller: &PrincipalId,
    session: &str,
    branch: &str,
    prepared: Option<&HarnessExecutionPin>,
) -> Result<Option<HarnessBinding>> {
    // Preserve the legacy path without granting it a synthetic exact identity.
    let selected: Option<String> = db(connection.query_row(
        "SELECT desired_harness_revision FROM agent_state_current
         WHERE session_id=?1 AND branch_id=?2",
        params![session, branch],
        |row| row.get(0),
    ))?;
    if selected.is_none() && prepared.is_none() {
        return Ok(None);
    }
    let agent = agent_owner::AgentKey::new(session, branch);
    let reference = agent_owner::canonical_ref(connection, agent)?;
    let scope = harness::authorize_origin(connection, caller, &reference, false)?;
    let binding = binding_in(connection, caller, &scope)?.ok_or(Error::Denied(
        "prepared harness has no selected Agent binding",
    ))?;
    let prepared = prepared.ok_or(Error::Denied(
        "selected harness requires its exact native preparation",
    ))?;
    prepared.validate()?;
    if prepared.revision != binding.revision
        || prepared.digest != binding.digest
        || prepared.binding_revision != binding.binding_revision
    {
        return Err(Error::Conflict(
            "prepared harness differs from selected binding",
        ));
    }
    let (lifecycle, admission) = agent_owner::lifecycle(connection, agent)?;
    if lifecycle != "open" || admission != "open" {
        return Err(Error::Denied("harness Agent is not open for admission"));
    }
    Ok(Some(binding))
}

pub(crate) fn require_retry_in(
    connection: &Connection,
    operation: &str,
    current: Option<&HarnessBinding>,
) -> Result<()> {
    let previous: Option<(Option<String>, Option<String>, Option<u64>)> = db(connection
        .query_row(
            "SELECT h.revision,c.digest,h.binding_revision
             FROM runs r LEFT JOIN run_harness h ON h.run_id=r.id
             LEFT JOIN harness_candidates c ON c.revision=h.revision
             WHERE r.operation_id=?1 ORDER BY r.attempt_no LIMIT 1",
            [operation],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional())?;
    match (previous, current) {
        (Some((None, None, None)), None) => Ok(()),
        (Some((Some(revision), Some(digest), Some(binding_revision))), Some(current))
            if revision == current.revision
                && digest == current.digest
                && binding_revision == current.binding_revision =>
        {
            Ok(())
        }
        (None, _) => Err(Error::Storage(
            "retry operation has no original admitted run",
        )),
        _ => Err(Error::Conflict(
            "retry must retain its original admitted harness",
        )),
    }
}

pub(crate) fn record_in(
    connection: &Connection,
    run: &str,
    binding: &HarnessBinding,
) -> Result<()> {
    db(connection.execute(
        "INSERT INTO run_harness(run_id,revision,binding_revision) VALUES(?1,?2,?3)",
        params![run, binding.revision, binding.binding_revision],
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
                 WHERE r.session_id=?1 AND r.branch_id=?2 AND r.turn_id=?3",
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
mod tests {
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

    struct PrivateTemp(PathBuf);
    impl PrivateTemp {
        fn new() -> Self {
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

    fn create(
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

    fn definition() -> HarnessDefinition {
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

    fn turn_start(actor: &PrincipalId) -> TurnStart {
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

    fn completed(start: &TurnStart) -> Turn {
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
                "DROP TABLE run_harness;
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
            .validate_harness(&start.identity, Some(&pin))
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
            .validate_harness(&start.identity, None)
            .await
            .is_err());
        assert!(handle.begin(start.clone()).await.is_err());
        let mut wrong = pin.clone();
        wrong.digest = "0".repeat(64);
        assert!(handle
            .validate_harness(&start.identity, Some(&wrong))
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
            .validate_harness(&start.identity, Some(&pin))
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
            .validate_harness(&collaborator_start.identity, Some(&pin))
            .await
            .is_err());
        assert!(handle
            .begin_with_harness(collaborator_start, pin.clone())
            .await
            .is_err());

        handle
            .validate_harness(&start.identity, Some(&pin))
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
            require_retry_in(&connection, &operation, Some(&binding)).unwrap();
            assert!(require_retry_in(&connection, &operation, None).is_err());
        }

        let (legacy_session, legacy_branch, legacy_ref) = create(&store, &owner, &temp.0);
        let (_, legacy) = store
            .activate(&owner, &legacy_session.id, &legacy_branch.id)
            .unwrap();
        let legacy_start = turn_start(&owner);
        legacy
            .validate_harness(&legacy_start.identity, None)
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
            .validate_harness(&start.identity, None)
            .await
            .is_err());
        restored
            .validate_harness(&start.identity, Some(&pin))
            .await
            .unwrap();
    }
}
