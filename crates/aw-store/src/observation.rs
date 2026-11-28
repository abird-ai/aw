//! Conditional snapshots over original Agent/Turn owners; no consuming cursor.
//! A cursor is an equality validator, never authority or a gap-free event position.

use crate::{
    agent_host, context, db, host_operation, store_scope::StoreScope, turn_observation,
    AgentSnapshot, AgentTurnView, Error, PrincipalId, Result, SessionStore,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

pub const MAX_OBSERVATION_WAIT_MS: u64 = 30_000;
pub const OBSERVATION_CURSOR_BYTES: usize = 134;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObservationValue {
    Agent(AgentSnapshot),
    Turn {
        execution_ref: String,
        observation: Option<AgentTurnView>,
    },
}

// One bounded native snapshot per call; keep it inline without an extra heap allocation.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObservationOutcome {
    Snapshot {
        cursor: String,
        value: ObservationValue,
    },
    Unchanged {
        cursor: String,
    },
    Stale,
}

fn digest(domain: &[u8], value: &impl Serialize) -> Result<String> {
    let encoded = serde_json::to_vec(value)
        .map_err(|_| Error::Protocol("cannot encode observation equality projection"))?;
    let mut hash = Sha256::new();
    hash.update(domain);
    hash.update(encoded);
    Ok(format!("{:x}", hash.finalize()))
}

fn cursor_parts(cursor: &str) -> Result<(&str, &str)> {
    let parts = cursor
        .strip_prefix("obs1.")
        .and_then(|rest| rest.split_once('.'))
        .filter(|(scope, snapshot)| {
            cursor.len() == OBSERVATION_CURSOR_BYTES
                && [*scope, *snapshot].iter().all(|part| {
                    part.len() == 64
                        && part
                            .bytes()
                            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                })
        });
    parts.ok_or(Error::Protocol("invalid observation cursor"))
}

fn value_digest(value: &ObservationValue) -> Result<String> {
    match value {
        // Hash the established public AgentView projection, not native-only
        // history, provenance, Sandbox or timestamp fields.
        ObservationValue::Agent(agent) => digest(
            b"aw-observation-agent-v1\0",
            &(
                &agent.canonical_ref,
                &agent.title,
                agent.rev,
                agent.caller_permissions,
                agent.lifecycle,
                agent.admission,
                agent.active_turn,
            ),
        ),
        ObservationValue::Turn {
            execution_ref,
            observation,
        } => digest(b"aw-observation-turn-v1\0", &(execution_ref, observation)),
    }
}

impl SessionStore {
    /// Read an exact canonical Agent or Turn from one authorized snapshot.
    ///
    /// Reusing a cursor never advances retained state. Current origin, target and
    /// original source gates run before comparison. Scope/authority changes make
    /// an earlier cursor stale; a changed public projection returns a snapshot.
    /// Missing Turns remain explicit values, not an unchanged/empty response.
    pub fn observation_read(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        canonical_ref: &str,
        after: Option<&str>,
    ) -> Result<ObservationOutcome> {
        // The original parser rejects relative references and all other suffixes.
        let (agent_ref, turn_id) =
            host_operation::canonical_target(canonical_ref, canonical_ref.contains("/t:"))?;
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let authority =
            turn_observation::authorize_read_in(&transaction, caller, origin_ref, &agent_ref)?;
        let (value, disclosure_node) = if let Some(turn) = turn_id {
            let (observation, node) =
                turn_observation::turn_in(&transaction, caller, &authority, canonical_ref, turn)?;
            (
                ObservationValue::Turn {
                    execution_ref: canonical_ref.to_owned(),
                    observation,
                },
                node,
            )
        } else {
            (
                ObservationValue::Agent(agent_host::snapshot_in(&transaction, caller, &agent_ref)?),
                None,
            )
        };
        let scope = StoreScope::load(&transaction)?;
        let source_generation = match &value {
            ObservationValue::Agent(_) => [0; 32],
            ObservationValue::Turn { .. } => context::observation_generation(
                &transaction,
                caller,
                &authority.session,
                disclosure_node.as_deref(),
            )?,
        };
        let origin_ceiling =
            crate::history_owner::source::session_ceiling(&transaction, &authority.origin_session)?;
        let target_ceiling =
            crate::history_owner::source::session_ceiling(&transaction, &authority.session)?;
        let scope_digest = digest(
            b"aw-observation-scope-v1\0",
            &(
                scope.id().as_str(),
                scope.restore_generation(),
                caller.as_str(),
                origin_ref,
                canonical_ref,
                authority.origin.access_generation,
                authority.target.access_generation,
                source_generation,
                origin_ceiling,
                target_ceiling,
            ),
        )?;
        let snapshot_digest = value_digest(&value)?;
        let cursor = format!("obs1.{scope_digest}.{snapshot_digest}");
        let outcome = match after.map(cursor_parts).transpose()? {
            Some((previous_scope, _)) if previous_scope != scope_digest => {
                ObservationOutcome::Stale
            }
            Some((_, previous_snapshot)) if previous_snapshot == snapshot_digest => {
                ObservationOutcome::Unchanged { cursor }
            }
            _ => ObservationOutcome::Snapshot { cursor, value },
        };
        db(transaction.commit())?;
        Ok(outcome)
    }

    /// Wait at most 30 seconds for a different authorized snapshot.
    ///
    /// The existing process-local Store wake is only a hint. Registration comes
    /// before the first read; every hint and timeout rechecks durable state.
    /// External-process and unsignalled changes can wait until the deadline.
    /// Dropping this future neither consumes a cursor nor changes execution.
    pub async fn observation_watch(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        canonical_ref: &str,
        after: &str,
        wait_ms: u64,
    ) -> Result<ObservationOutcome> {
        if wait_ms > MAX_OBSERVATION_WAIT_MS {
            return Err(Error::Limit("observation wait_ms must be 0..30000"));
        }
        if wait_ms == 0 {
            return self.observation_read(caller, origin_ref, canonical_ref, Some(after));
        }
        let mut wake = self.event_wake_receiver();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_millis(wait_ms);
        loop {
            let outcome = self.observation_read(caller, origin_ref, canonical_ref, Some(after))?;
            if !matches!(outcome, ObservationOutcome::Unchanged { .. })
                || tokio::time::Instant::now() >= deadline
            {
                return Ok(outcome);
            }
            match tokio::time::timeout_at(deadline, wake.changed()).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) | Err(_) => {
                    return self.observation_read(caller, origin_ref, canonical_ref, Some(after));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_agent_core::{
        AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity, Outcome, Turn,
        TurnJournal, TurnStart,
    };
    use aw_store_api::{SessionBackend, SessionBinding};
    use rusqlite::params;
    use std::path::PathBuf;

    fn snapshot(outcome: ObservationOutcome) -> (String, ObservationValue) {
        match outcome {
            ObservationOutcome::Snapshot { cursor, value } => (cursor, value),
            other => panic!("expected an authorized snapshot, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn conditional_snapshots_follow_original_state_and_disclosure_authority() {
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("internal:fixture:observations").unwrap();
        let viewer = PrincipalId::new("internal:fixture:observation-viewer").unwrap();
        let source_owner = PrincipalId::new("internal:fixture:observation-source").unwrap();
        let binding = SessionBinding {
            working_directory: PathBuf::from("/tmp"),
            tool_root: PathBuf::from("/tmp"),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "fixture".into(),
            destination_fingerprint: "0".repeat(64),
        };
        let (session, branch) = store.create(&owner, "Observed", binding.clone()).unwrap();
        let bound = store
            .agent_binding(&owner, &session.id, &branch.id)
            .unwrap();
        let agent = format!(
            "/d:{}/i:{}/p:{}/a:{}",
            bound.domain_handle, bound.identity_handle, bound.project_handle, bound.agent_handle
        );
        let read = |actor: &PrincipalId, target: &str, after: Option<&str>| {
            store.observation_read(actor, &agent, target, after)
        };
        let (initial, _) = snapshot(read(&owner, &agent, None).unwrap());
        assert_eq!(initial.len(), OBSERVATION_CURSOR_BYTES);
        assert_eq!(
            read(&owner, &agent, Some(&initial)).unwrap(),
            ObservationOutcome::Unchanged {
                cursor: initial.clone()
            }
        );
        assert!(matches!(
            store
                .observation_watch(&owner, &agent, &agent, &initial, 1)
                .await
                .unwrap(),
            ObservationOutcome::Unchanged { .. }
        ));

        // Subscribe before the original edit; its commit hint wakes the same
        // durable read path without creating an observation registration.
        let revision = store.agent_get(&owner, &agent).unwrap().rev;
        let (changed, _) = tokio::join!(
            store.observation_watch(&owner, &agent, &agent, &initial, 1_000),
            async {
                tokio::task::yield_now().await;
                store
                    .agent_edit(&owner, &agent, revision, "Edited")
                    .unwrap()
            }
        );
        let changed = changed.unwrap();
        assert!(matches!(&changed,
            ObservationOutcome::Snapshot { value: ObservationValue::Agent(value), .. }
                if value.title == "Edited"));
        assert_eq!(read(&owner, &agent, Some(&initial)).unwrap(), changed);
        assert_eq!(read(&owner, &agent, Some(&initial)).unwrap(), changed);

        // Missing, running and completed are real original Turn projections.
        // A final-node attachment changes the snapshot, not its authority scope.
        let turn_ref = format!("{agent}/t:1");
        let (absent, value) = snapshot(read(&owner, &turn_ref, None).unwrap());
        assert!(matches!(
            value,
            ObservationValue::Turn {
                observation: None,
                ..
            }
        ));
        let (_, journal) = store.activate(&owner, &session.id, &branch.id).unwrap();
        let identity = InvocationIdentity {
            actor: owner.clone(),
            account_id: "fixture".into(),
            account_owner: AccountOwner::User(owner.clone()),
            payer: BillingOwner::User(owner.clone()),
            credential_custody: CredentialCustody::UserDevice("fixture".into()),
            credential_version: None,
            inference_executor: "local".into(),
            model: "fixture".into(),
            grant_revision: 1,
        };
        journal
            .begin(TurnStart {
                turn_id: 1,
                prompt: "observe".into(),
                identity: identity.clone(),
            })
            .await
            .unwrap();
        let (running, value) = snapshot(read(&owner, &turn_ref, Some(&absent)).unwrap());
        assert!(matches!(value,
            ObservationValue::Turn { observation: Some(value), .. }
                if value.status == crate::TurnStatus::Running));
        journal
            .finish(Turn {
                id: 1,
                prompt: "observe".into(),
                answer: "retained answer".into(),
                model: identity.model,
                profile: identity.account_id,
                outcome: Outcome::Completed,
                meta: None,
                error: None,
                actor: Some(owner.clone()),
                tool_records: Vec::new(),
                invocations: Vec::new(),
                context_messages: Vec::new(),
                needs_reconciliation: false,
            })
            .await
            .unwrap();
        let (_, value) = snapshot(
            store
                .observation_watch(&owner, &agent, &turn_ref, &running, 0)
                .await
                .unwrap(),
        );
        assert!(matches!(value,
            ObservationValue::Turn { observation: Some(value), .. }
                if value.status == crate::TurnStatus::Completed
                    && value.result.as_ref().unwrap().answer == "retained answer"));

        // Revocation is an authorization error even with a malformed cursor.
        // Regrant cannot revive the old authority scope.
        let viewer_ref = {
            let connection = store.connection().unwrap();
            let user = crate::ensure_user_for_principal(&connection, &viewer).unwrap();
            format!("/d:{}/i:{user}", bound.domain_handle)
        };
        let permissions = crate::AgentPermissions {
            view: true,
            ..Default::default()
        };
        let revision = store.agent_get(&owner, &agent).unwrap().rev;
        let granted = store
            .agent_access_set_ref(&owner, &agent, &viewer_ref, Some(permissions), revision)
            .unwrap();
        let (viewer_cursor, _) = snapshot(read(&viewer, &agent, None).unwrap());
        let revoked = store
            .agent_access_set_ref(&owner, &agent, &viewer_ref, None, granted.rev)
            .unwrap();
        assert!(matches!(
            read(&viewer, &agent, Some("invalid")),
            Err(Error::Denied(_))
        ));
        store
            .agent_access_set_ref(&owner, &agent, &viewer_ref, Some(permissions), revoked.rev)
            .unwrap();
        assert_eq!(
            read(&viewer, &agent, Some(&viewer_cursor)).unwrap(),
            ObservationOutcome::Stale
        );

        // Retained immutable provenance points to an original source Session.
        // These rows are a fixture for the original disclosure gate, not a
        // synthetic observation owner or projection.
        let (source, _) = store.create(&source_owner, "Source", binding).unwrap();
        store
            .grant(&source_owner, &source.id, &owner, Some(false))
            .unwrap();
        let source_user = {
            let connection = store.connection().unwrap();
            let node: String = connection
                .query_row(
                    "SELECT final_node FROM runs WHERE session_id=?1 AND turn_id=1",
                    [&session.id],
                    |row| row.get(0),
                )
                .unwrap();
            connection.execute(
                "INSERT INTO node_dependencies(node_id,source_session,source_node) VALUES(?1,?2,?3)",
                params![node, source.id, source.root_node]
            ).unwrap();
            let user = crate::user_for_principal(&connection, &source_owner)
                .unwrap()
                .unwrap();
            connection.execute(
                "INSERT INTO context_derivations(node_id,source_session,requester,grant_id,requester_user_id)
                 VALUES(?1,?2,?3,'owner',?4)",
                params![node, source.id, source_owner.as_str(), user]
            ).unwrap();
            user
        };
        let (source_cursor, _) = snapshot(read(&owner, &turn_ref, None).unwrap());
        store
            .grant(&source_owner, &source.id, &owner, None)
            .unwrap();
        assert!(matches!(
            read(&owner, &turn_ref, Some(&source_cursor)),
            Err(Error::Denied(_))
        ));
        store
            .grant(&source_owner, &source.id, &owner, Some(false))
            .unwrap();
        assert_eq!(
            read(&owner, &turn_ref, Some(&source_cursor)).unwrap(),
            ObservationOutcome::Stale
        );

        // The derivation requester is a different stable user. Their original
        // security epoch must invalidate replay after suspend/reactivate.
        let (requester_cursor, _) = snapshot(read(&owner, &turn_ref, None).unwrap());
        store.connection().unwrap().execute(
            "UPDATE users SET status='suspended',security_epoch=security_epoch+1 WHERE user_id=?1",
            [&source_user]
        ).unwrap();
        assert!(matches!(
            read(&owner, &turn_ref, Some(&requester_cursor)),
            Err(Error::Denied(_))
        ));
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE users SET status='active',security_epoch=security_epoch+1 WHERE user_id=?1",
                [&source_user],
            )
            .unwrap();
        assert_eq!(
            read(&owner, &turn_ref, Some(&requester_cursor)).unwrap(),
            ObservationOutcome::Stale
        );

        #[cfg(feature = "multiplayer")]
        {
            // A draft-only source reader has the same revoke/regrant fence.
            store
                .grant(&source_owner, &source.id, &owner, None)
                .unwrap();
            store
                .set_draft_mode(&source_owner, &source.id, crate::DraftMode::On)
                .unwrap();
            let grant = crate::DraftGrant {
                can_read: true,
                can_edit: false,
                can_submit: false,
                can_manage: false,
                presence_read: false,
            };
            store
                .set_draft_grant(&source_owner, &source.id, &owner, Some(grant.clone()))
                .unwrap();
            let (draft_cursor, _) = snapshot(read(&owner, &turn_ref, None).unwrap());
            store
                .set_draft_grant(&source_owner, &source.id, &owner, None)
                .unwrap();
            assert!(matches!(
                read(&owner, &turn_ref, Some(&draft_cursor)),
                Err(Error::Denied(_))
            ));
            store
                .set_draft_grant(&source_owner, &source.id, &owner, Some(grant))
                .unwrap();
            assert_eq!(
                read(&owner, &turn_ref, Some(&draft_cursor)).unwrap(),
                ObservationOutcome::Stale
            );
        }

        let (before_restore, _) = snapshot(read(&owner, &turn_ref, None).unwrap());
        {
            let connection = store.connection().unwrap();
            let next = StoreScope::load(&connection).unwrap().restore_generation() + 1;
            connection
                .execute(
                    "UPDATE store_meta SET value=?1 WHERE key='restore_generation'",
                    [next.to_string()],
                )
                .unwrap();
        }
        assert_eq!(
            read(&owner, &turn_ref, Some(&before_restore)).unwrap(),
            ObservationOutcome::Stale
        );
    }
}
