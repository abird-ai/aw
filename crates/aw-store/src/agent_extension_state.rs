//! Per-Agent State, independent of history and Agent revisions.

use crate::{
    agent_owner::{self, AgentKey, AgentPermission},
    db, now, resources,
    store_scope::StoreScope,
    workspace_writer, Error, PrincipalId, Result, SessionStore, WeakSessionStore,
};
use aw_agent_core::{
    cancellation::blocking::{self, Window},
    limits::bounded_json,
    CancellationToken, RegisteredState, StateDescriptor, StateKey, StateRegistry,
};
use rusqlite::{params, Connection, TransactionBehavior};
use serde::{de::DeserializeOwned, Serialize};
use std::sync::Arc;
use tokio::time::Instant;

const MAX_VALUE_BYTES: usize = 64 * 1024;
const LOST_WORKER: Error =
    Error::Storage("Agent extension State worker lost; inspect the original key");

/// Latest committed value and its sequence within this Agent, Extension and key.
#[derive(Debug, PartialEq, Eq)]
pub struct StateSnapshot<T> {
    pub seq: u64,
    pub value: T,
}

/// Trusted native Host binding to one registered State key and original Store.
/// Does not keep the Store or registry alive. A host may separately lend
/// this exact binding to an invocation; registration alone grants nothing.
pub struct AgentExtensionState<T: Send + Sync + 'static> {
    store: WeakSessionStore,
    scope: StoreScope,
    actor: PrincipalId,
    access_generation: [u8; 32],
    session: String,
    branch: String,
    writer_epoch: u64,
    registration: RegisteredState<T>,
}

impl SessionStore {
    /// Attach a State key to an exact open Agent under current Manage authority.
    /// A reopened or restored Store needs a fresh binding and snapshot.
    pub fn bind_agent_extension_state<T: Serialize + DeserializeOwned + Send + Sync + 'static>(
        &self,
        actor: &PrincipalId,
        agent_ref: &str,
        states: &StateRegistry,
        key: &StateKey<T>,
    ) -> Result<AgentExtensionState<T>> {
        self.read_agent_snapshot(|c| {
            let (session, branch) = agent_owner::key_for_ref(c, agent_ref)?;
            let agent = AgentKey::new(&session, &branch);
            if agent_owner::canonical_ref(c, agent)? != agent_ref {
                return Err(Error::Denied("State requires an exact canonical Agent"));
            }
            let access_generation = authorize(c, actor, agent)?;
            let writer = workspace_writer::require_workspace_writer_for_session(c, &session)?;
            require_local_state_in(c, &writer.workspace_id)?;
            let registration = states.bind_durable(key)?;
            Ok(AgentExtensionState {
                store: self.downgrade(),
                scope: StoreScope::load(c)?,
                actor: actor.clone(),
                access_generation,
                session,
                branch,
                writer_epoch: writer.writer_epoch,
                registration,
            })
        })
    }
}

impl<T: Serialize + DeserializeOwned + Send + Sync + 'static> AgentExtensionState<T> {
    pub fn descriptor(&self) -> &StateDescriptor {
        self.registration.descriptor()
    }

    /// Read the latest value, or `None` if no value has been written.
    pub fn get(&self) -> Result<Option<StateSnapshot<T>>> {
        self.get_in(None, Ok)
    }

    /// Read for a live invocation without blocking its async executor.
    pub async fn get_scoped(
        self: &Arc<Self>,
        deadline: Instant,
        cancel: &CancellationToken,
    ) -> Result<Option<StateSnapshot<T>>> {
        self.project_snapshot_scoped(deadline, cancel, Ok).await
    }

    /// Decode and project a retained value off the async executor and outside
    /// Store and registry locks. The projector must not itself disclose it.
    pub async fn get_projected_scoped<R: Send + 'static>(
        self: &Arc<Self>,
        deadline: Instant,
        cancel: &CancellationToken,
        project: impl FnOnce(StateSnapshot<T>) -> Result<R> + Send + 'static,
    ) -> Result<Option<R>> {
        self.project_snapshot_scoped(deadline, cancel, |snapshot| {
            snapshot.map(project).transpose()
        })
        .await
    }

    /// Project a value or its absence on the same worker. The original binding
    /// is checked again after projection, before the result can be disclosed.
    /// The projector runs outside Store and registry locks and must not disclose.
    pub async fn project_snapshot_scoped<R: Send + 'static>(
        self: &Arc<Self>,
        deadline: Instant,
        cancel: &CancellationToken,
        project: impl FnOnce(Option<StateSnapshot<T>>) -> Result<R> + Send + 'static,
    ) -> Result<R> {
        let state = self.clone();
        blocking::run(deadline, cancel, LOST_WORKER, move |window| {
            state.get_in(Some(window), project)
        })
        .await
    }

    fn get_in<R>(
        &self,
        window: Option<Window<'_>>,
        project: impl FnOnce(Option<StateSnapshot<T>>) -> Result<R>,
    ) -> Result<R> {
        let state = self.current(TransactionBehavior::Deferred, window, |c| {
            let key = self.descriptor();
            let mut query = db(c.prepare_cached(
                "SELECT seq,schema_version,semantic_contract,value FROM agent_extension_state_log
                 WHERE session_id=?1 AND branch_id=?2 AND extension_id=?3 AND state_key=?4
                 ORDER BY seq DESC LIMIT 1",
            ))?;
            let mut rows =
                db(query.query(params![self.session, self.branch, key.extension, key.id]))?;
            let Some(row) = db(rows.next())? else {
                return Ok(None);
            };
            self.require_row_schema(row)?;
            Ok(Some((
                db(row.get::<_, u64>(0))?,
                db(row.get::<_, Vec<u8>>(3))?,
            )))
        })?;
        // A native codec or projector can withdraw the definition or change
        // access. Neither its result nor its refusal belongs to a later scope.
        let snapshot = state
            .map(|(seq, value)| {
                let value = serde_json::from_slice(&value).map_err(|_| {
                    Error::Storage("stored Agent extension State cannot be decoded")
                })?;
                Ok(StateSnapshot { seq, value })
            })
            .transpose();
        if let Some(window) = window {
            window.check()?;
        }
        let result = snapshot.and_then(project);
        self.current(TransactionBehavior::Deferred, window, |_| Ok(()))?;
        result
    }

    /// Append a bounded replacement snapshot. Sequence zero means absent;
    /// passing a stale sequence never changes State. Do not store secrets here.
    pub fn append(&self, expected_seq: u64, value: &T) -> Result<u64> {
        self.append_in(expected_seq, value, None)
    }

    /// Append for a live invocation. Losing the reply can race commit; reread
    /// the same key rather than replaying the invocation or rebasing the write.
    pub async fn append_scoped(
        self: &Arc<Self>,
        expected_seq: u64,
        value: T,
        deadline: Instant,
        cancel: &CancellationToken,
    ) -> Result<u64> {
        self.append_from_scoped(expected_seq, deadline, cancel, move || {
            Ok::<_, std::convert::Infallible>(value)
        })
        .await?
        .map_err(|never| match never {})
    }

    /// Decode a value on the same worker as its scoped append, before taking
    /// Store or registry locks. An inner error is a decode rejection, never a
    /// Store error or an uncertain commit. The decoder must not perform effects.
    pub async fn append_from_scoped<E: Send + 'static>(
        self: &Arc<Self>,
        expected_seq: u64,
        deadline: Instant,
        cancel: &CancellationToken,
        decode: impl FnOnce() -> std::result::Result<T, E> + Send + 'static,
    ) -> Result<std::result::Result<u64, E>> {
        let state = self.clone();
        blocking::run(deadline, cancel, LOST_WORKER, move |window| {
            let value = decode();
            window.check()?;
            match value {
                Ok(value) => state.append_in(expected_seq, &value, Some(window)).map(Ok),
                Err(error) => Ok(Err(error)),
            }
        })
        .await
    }

    fn append_in(&self, expected_seq: u64, value: &T, window: Option<Window<'_>>) -> Result<u64> {
        let value = bounded_json(value, MAX_VALUE_BYTES).map_err(|error| {
            if error.io_error_kind() == Some(std::io::ErrorKind::FileTooLarge) {
                Error::Limit("Agent extension State exceeds 64 KiB")
            } else {
                Error::Denied("Agent extension State cannot be encoded")
            }
        })?;
        self.current(TransactionBehavior::Immediate, window, |c| {
            let key = self.descriptor();
            let seq = {
                let mut query = db(c.prepare_cached(
                    "SELECT seq,schema_version,semantic_contract FROM agent_extension_state_log
                     WHERE session_id=?1 AND branch_id=?2 AND extension_id=?3 AND state_key=?4
                     ORDER BY seq DESC LIMIT 1",
                ))?;
                let mut rows =
                    db(query.query(params![self.session, self.branch, key.extension, key.id]))?;
                if let Some(row) = db(rows.next())? {
                    self.require_row_schema(row)?;
                    db(row.get::<_, i64>(0))?
                } else {
                    0
                }
            };
            if seq as u64 != expected_seq {
                return Err(Error::Conflict("stale Agent extension State sequence"));
            }
            let next = seq
                .checked_add(1)
                .ok_or(Error::Limit("Agent extension State sequence exhausted"))?;
            db(db(c.prepare_cached(
                "INSERT INTO agent_extension_state_log
                     (session_id,branch_id,extension_id,state_key,seq,schema_version,
                      semantic_contract,value,created_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            ))?
            .execute(params![
                self.session,
                self.branch,
                key.extension,
                key.id,
                next,
                key.contract.schema_version,
                key.contract.semantic_contract,
                value,
                now()
            ]))?;
            Ok(next as u64)
        })
    }

    fn require_row_schema(&self, row: &rusqlite::Row<'_>) -> Result<()> {
        let version: u32 = db(row.get(1))?;
        let contract = db(row.get_ref(2))?
            .as_str()
            .map_err(|_| Error::Storage("invalid Agent extension State contract"))?;
        let selected = &self.descriptor().contract;
        if selected.schema_version != version || selected.semantic_contract != contract {
            return Err(Error::Conflict(
                "Agent extension State schema or contract changed",
            ));
        }
        Ok(())
    }

    fn current<R>(
        &self,
        mode: TransactionBehavior,
        window: Option<Window<'_>>,
        operation: impl FnOnce(&Connection) -> Result<R>,
    ) -> Result<R> {
        let store = self
            .store
            .upgrade()
            .ok_or(Error::Unavailable("original State Store closed"))?;
        let mut connection = store.connection()?;
        if let Some(window) = window {
            window.check()?;
        }
        let tx = db(connection.transaction_with_behavior(mode))?;
        if StoreScope::load(&tx)? != self.scope {
            return Err(Error::Conflict("Agent extension State Store scope changed"));
        }
        let agent = AgentKey::new(&self.session, &self.branch);
        if authorize(&tx, &self.actor, agent)? != self.access_generation {
            return Err(Error::Denied("original Agent State authority changed"));
        }
        let writer = workspace_writer::verify_writer_epoch_for_session(
            &tx,
            &self.session,
            self.writer_epoch,
        )?;
        require_local_state_in(&tx, &writer.workspace_id)?;
        let result = operation(&tx)?;
        self.registration.try_while_registered(|| {
            if let Some(window) = window {
                window.check()?;
            }
            db(tx.commit())
        })?;
        Ok(result)
    }
}

fn authorize(c: &Connection, actor: &PrincipalId, agent: AgentKey<'_>) -> Result<[u8; 32]> {
    let access = agent_owner::authorize_permission(c, actor, agent, AgentPermission::Manage)?;
    resources::project::require_active_agent_project(c, agent)?;
    if agent_owner::lifecycle(c, agent)?.0 != "open" {
        return Err(Error::Conflict("State requires an open Agent"));
    }
    Ok(access.access_generation)
}

fn require_local_state_in(c: &Connection, workspace: &str) -> Result<()> {
    let imported: bool = db(db(c.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM workspace_replica_snapshots WHERE workspace_id=?1)",
    ))?
    .query_row([workspace], |row| row.get(0)))?;
    if imported {
        return Err(Error::Denied("Agent extension State is not replicated"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_binding::tests::{create, PrivateTemp};
    use aw_agent_core::ExtensionRegistry;

    fn declare(root: &ExtensionRegistry, implementation: &str, schema: u32) -> StateKey<u64> {
        root.register("fixture", None, |extension| {
            extension.durable_state("counter", implementation, schema, "counter:1")
        })
        .unwrap()
    }

    #[test]
    fn agent_extension_state_migrates_empty_and_reopens_after_exact_cas() {
        let temp = PrivateTemp::new();
        let actor = PrincipalId::new("internal:fixture:state-owner").unwrap();
        let (session, branch, agent) = {
            let v77 = SessionStore::open(&temp.0).unwrap();
            let fixture = create(&v77, &actor, &temp.0);
            // Represent v77 with the original Agent and no v78 objects.
            v77.connection()
                .unwrap()
                .execute_batch(
                    "ALTER TABLE agent_event_inputs RENAME COLUMN source_scope_ref TO source_agent_ref;
                     DROP TABLE agent_extension_state_log;
                     UPDATE store_meta SET value='77' WHERE key='schema_epoch';
                     UPDATE schema_meta SET schema_epoch=77,activation_epoch=77;
                     UPDATE migration_lease SET current_epoch=77;
                     PRAGMA user_version=77;",
                )
                .unwrap();
            fixture
        };
        let root = ExtensionRegistry::new();
        let key = declare(&root, "native:1", 1);
        let store = SessionStore::open(&temp.0).unwrap();
        let bind = |store: &SessionStore, key: &StateKey<u64>| {
            store
                .bind_agent_extension_state(&actor, &agent, &root.states(), key)
                .unwrap()
        };
        let original = store
            .agent_public_revision(&actor, &session.id, &branch.id)
            .unwrap();
        let state = bind(&store, &key);
        let peer = bind(&store, &key);
        assert_eq!(state.get().unwrap(), None);
        assert_eq!(state.append(0, &2).unwrap(), 1);
        let base = peer.get().unwrap().unwrap();
        assert_eq!(base, StateSnapshot { seq: 1, value: 2 });
        assert_eq!(state.append(base.seq, &4).unwrap(), 2);
        assert!(matches!(
            peer.append(base.seq, &5),
            Err(Error::Conflict("stale Agent extension State sequence"))
        ));
        assert!(matches!(peer.append(0, &6), Err(Error::Conflict(_))));
        assert_eq!(
            store
                .agent_public_revision(&actor, &session.id, &branch.id)
                .unwrap(),
            original
        );
        assert_eq!(
            store
                .activate(&actor, &session.id, &branch.id)
                .unwrap()
                .0
                .branch
                .head,
            branch.head
        );

        let fork = store
            .fork(&actor, &session.id, "without-state", &branch.head)
            .unwrap();
        let fork_ref = agent_owner::canonical_ref(
            &store.connection().unwrap(),
            AgentKey::new(&session.id, &fork.id),
        )
        .unwrap();
        assert_eq!(
            store
                .bind_agent_extension_state(&actor, &fork_ref, &root.states(), &key)
                .unwrap()
                .get()
                .unwrap(),
            None
        );
        drop(store);
        assert!(matches!(
            state.get(),
            Err(Error::Unavailable("original State Store closed"))
        ));
        let store = SessionStore::open(&temp.0).unwrap();
        assert_eq!(
            store
                .connection()
                .unwrap()
                .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            crate::LATEST_SCHEMA_VERSION
        );
        let compatible = declare(&root, "native:2", 1);
        assert_eq!(
            bind(&store, &compatible).get().unwrap(),
            Some(StateSnapshot { seq: 2, value: 4 })
        );
        let incompatible = declare(&root, "native:3", 2);
        let refused = bind(&store, &incompatible);
        assert!(matches!(
            refused.get(),
            Err(Error::Conflict(
                "Agent extension State schema or contract changed"
            ))
        ));
        assert!(matches!(
            refused.append(2, &7),
            Err(Error::Conflict(
                "Agent extension State schema or contract changed"
            ))
        ));
        assert_eq!(bind(&store, &compatible).append(2, &8).unwrap(), 3);
    }

    #[tokio::test]
    async fn agent_extension_state_requires_current_registry_agent_access_and_writer() {
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("internal:fixture:state-owner").unwrap();
        let manager = PrincipalId::new("internal:fixture:state-manager").unwrap();
        let (session, branch, agent) = create(&store, &owner, std::path::Path::new("/tmp"));
        let domain = store.default_domain(&owner).unwrap();
        let manager_user =
            crate::ensure_user_for_principal(&store.connection().unwrap(), &manager).unwrap();
        let manager_ref = format!("/d:{}/i:{manager_user}", domain.id);
        let rev = store
            .agent_public_revision(&owner, &session.id, &branch.id)
            .unwrap();
        let rev = store
            .agent_access_set(
                &owner,
                &session.id,
                &branch.id,
                &manager_ref,
                Some(crate::AgentPermissions {
                    view: true,
                    manage: true,
                    ..Default::default()
                }),
                rev,
            )
            .unwrap();
        let mut root = ExtensionRegistry::new();
        let key = declare(&root, "native:1", 1);
        let bind = |actor: &PrincipalId| {
            store.bind_agent_extension_state(actor, &agent, &root.states(), &key)
        };
        let managing = Arc::new(bind(&manager).unwrap());
        let deadline = || Instant::now() + std::time::Duration::from_secs(3);
        let cancelled = CancellationToken::new();
        cancelled.cancel();
        assert!(matches!(
            managing.append_scoped(0, 8, deadline(), &cancelled).await,
            Err(Error::Cancelled)
        ));
        let cancel = CancellationToken::new();
        fn refused() -> Result<()> {
            Err(Error::Limit("fixture State projection refused"))
        }
        assert!(matches!(
            managing
                .project_snapshot_scoped(deadline(), &cancel, |_| refused())
                .await,
            Err(Error::Limit("fixture State projection refused"))
        ));
        let revoke = {
            let (store, owner) = (store.clone(), owner.clone());
            let (session, branch) = (session.id.clone(), branch.id.clone());
            move |snapshot: Option<StateSnapshot<u64>>| {
                assert!(snapshot.is_none());
                store.agent_access_set(
                    &owner,
                    &session,
                    &branch,
                    &manager_ref,
                    Some(crate::AgentPermissions::VIEW_ONLY),
                    rev,
                )?;
                refused()
            }
        };
        assert!(matches!(
            managing
                .project_snapshot_scoped(deadline(), &cancel, revoke)
                .await,
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            managing.append_scoped(0, 2, deadline(), &cancel).await,
            Err(Error::Denied(_))
        ));
        assert!(matches!(bind(&manager), Err(Error::Denied(_))));

        let original = Arc::new(bind(&owner).unwrap());
        assert_eq!(original.append(0, &1).unwrap(), 1);
        let transfer_during_decode = {
            let (store, session) = (store.clone(), session.id.clone());
            let executor = std::thread::current().id();
            move || -> Result<u64> {
                assert_ne!(std::thread::current().id(), executor);
                db(store.connection()?.execute(
                    "UPDATE workspace_writer_state SET writer_epoch=writer_epoch+1
                     WHERE workspace_id=(SELECT workspace_id FROM sessions WHERE id=?1)",
                    [session],
                ))?;
                Ok(2)
            }
        };
        assert!(matches!(
            original
                .append_from_scoped(1, deadline(), &cancel, transfer_during_decode)
                .await,
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            original.get_scoped(deadline(), &cancel).await,
            Err(Error::Conflict(_))
        ));
        let fresh = Arc::new(bind(&owner).unwrap());
        assert_eq!(
            fresh.get().unwrap(),
            Some(StateSnapshot { seq: 1, value: 1 })
        );
        // Neither a port nor a live projector pins the former registration.
        assert!(matches!(
            fresh.get_in(None, |snapshot| {
                root.update("fixture", root.revision()?, |extension| {
                    extension.remove_durable_state(&key)
                })?;
                Ok(snapshot)
            }),
            Err(Error::Denied("State registration unavailable"))
        ));
        let key = declare(&root, "native:1", 1);
        assert!(matches!(
            fresh.append_scoped(1, 4, deadline(), &cancel).await,
            Err(Error::Denied("State registration unavailable"))
        ));
        let fresh = store
            .bind_agent_extension_state(&owner, &agent, &root.states(), &key)
            .unwrap();
        assert_eq!(
            fresh.get().unwrap(),
            Some(StateSnapshot { seq: 1, value: 1 })
        );
    }
}
