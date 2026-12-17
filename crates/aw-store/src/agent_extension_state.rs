//! Native-only per-Agent State, independent of history and Agent revisions.

use crate::{
    agent_owner::{self, AgentKey, AgentPermission},
    db, now, resources,
    store_scope::StoreScope,
    workspace_writer, Error, PrincipalId, Result, SessionStore, WeakSessionStore,
};
use aw_agent_core::{limits::bounded_json, StateKey, StateRegistry, StateRegistryReader};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{de::DeserializeOwned, Serialize};

const MAX_VALUE_BYTES: usize = 64 * 1024;

/// Latest committed value and its sequence within this Agent, Extension and key.
#[derive(Debug, PartialEq, Eq)]
pub struct StateSnapshot<T> {
    pub seq: u64,
    pub value: T,
}

/// Trusted native Host binding to one registered State key and original Store.
/// Does not keep the Store or registry alive, or confer Tool/Process access.
pub struct AgentExtensionState<T: Send + Sync + 'static> {
    store: WeakSessionStore,
    scope: StoreScope,
    actor: PrincipalId,
    access_generation: [u8; 32],
    session: String,
    branch: String,
    writer_epoch: u64,
    registry: StateRegistryReader,
    key: StateKey<T>,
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
        let registry = states.reader()?;
        self.read_agent_snapshot(|c| {
            let (session, branch) = agent_owner::key_for_ref(c, agent_ref)?;
            let agent = AgentKey::new(&session, &branch);
            if agent_owner::canonical_ref(c, agent)? != agent_ref {
                return Err(Error::Denied("State requires an exact canonical Agent"));
            }
            let access_generation = authorize(c, actor, agent)?;
            let writer = workspace_writer::require_workspace_writer_for_session(c, &session)?;
            require_local_state_in(c, &writer.workspace_id)?;
            registry.try_while_registered(key, || Ok(()))?;
            Ok(AgentExtensionState {
                store: self.downgrade(),
                scope: StoreScope::load(c)?,
                actor: actor.clone(),
                access_generation,
                session,
                branch,
                writer_epoch: writer.writer_epoch,
                registry,
                key: key.clone(),
            })
        })
    }
}

impl<T: Serialize + DeserializeOwned + Send + Sync + 'static> AgentExtensionState<T> {
    /// Read the latest value, or `None` if no value has been written.
    pub fn get(&self) -> Result<Option<StateSnapshot<T>>> {
        let state = self.current(TransactionBehavior::Deferred, |c| {
            let key = self.key.descriptor();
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
            self.require_schema(
                db(row.get(1))?,
                db(row.get_ref(2))?
                    .as_str()
                    .map_err(|_| Error::Storage("invalid Agent extension State contract"))?,
            )?;
            Ok(Some((
                db(row.get::<_, u64>(0))?,
                db(row.get::<_, Vec<u8>>(3))?,
            )))
        })?;
        // Native serde implementations run outside both Store and registry locks.
        state
            .map(|(seq, value)| {
                let value = serde_json::from_slice(&value).map_err(|_| {
                    Error::Storage("stored Agent extension State cannot be decoded")
                })?;
                Ok(StateSnapshot { seq, value })
            })
            .transpose()
    }

    /// Append a bounded replacement snapshot. Sequence zero means absent;
    /// passing a stale sequence never changes State. Do not store secrets here.
    pub fn append(&self, expected_seq: u64, value: &T) -> Result<u64> {
        let value = bounded_json(value, MAX_VALUE_BYTES).map_err(|error| {
            if error.io_error_kind() == Some(std::io::ErrorKind::FileTooLarge) {
                Error::Limit("Agent extension State exceeds 64 KiB")
            } else {
                Error::Denied("Agent extension State cannot be encoded")
            }
        })?;
        self.current(TransactionBehavior::Immediate, |c| {
            let key = self.key.descriptor();
            let current = db(db(c.prepare_cached(
                "SELECT seq,schema_version,semantic_contract FROM agent_extension_state_log
                 WHERE session_id=?1 AND branch_id=?2 AND extension_id=?3 AND state_key=?4
                 ORDER BY seq DESC LIMIT 1",
            ))?
            .query_row(
                params![self.session, self.branch, key.extension, key.id],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, u32>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .optional())?;
            let seq = match current {
                Some((seq, schema, contract)) => {
                    self.require_schema(schema, &contract)?;
                    seq
                }
                None => 0,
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

    fn require_schema(&self, version: u32, contract: &str) -> Result<()> {
        let selected = &self.key.descriptor().contract;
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
        operation: impl FnOnce(&Connection) -> Result<R>,
    ) -> Result<R> {
        let store = self
            .store
            .upgrade()
            .ok_or(Error::Unavailable("original State Store closed"))?;
        let mut connection = store.connection()?;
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
        let mut tx = Some(tx);
        self.registry.try_while_registered(&self.key, || {
            db(tx.take().expect("single State commit").commit())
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
                    "DROP TABLE agent_extension_state_log;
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
            78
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

    #[test]
    fn agent_extension_state_requires_current_registry_agent_access_and_writer() {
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
        let root = ExtensionRegistry::new();
        let key = declare(&root, "native:1", 1);
        let bind = |actor: &PrincipalId| {
            store.bind_agent_extension_state(actor, &agent, &root.states(), &key)
        };
        let managing = bind(&manager).unwrap();
        assert_eq!(managing.append(0, &1).unwrap(), 1);
        store
            .agent_access_set(
                &owner,
                &session.id,
                &branch.id,
                &manager_ref,
                Some(crate::AgentPermissions::VIEW_ONLY),
                rev,
            )
            .unwrap();
        assert!(matches!(managing.append(1, &2), Err(Error::Denied(_))));
        assert!(matches!(bind(&manager), Err(Error::Denied(_))));

        let original = bind(&owner).unwrap();
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE workspace_writer_state SET writer_epoch=writer_epoch+1
             WHERE workspace_id=(SELECT workspace_id FROM sessions WHERE id=?1)",
                [&session.id],
            )
            .unwrap();
        assert!(matches!(original.append(1, &3), Err(Error::Conflict(_))));
        let fresh = bind(&owner).unwrap();
        assert_eq!(
            fresh.get().unwrap(),
            Some(StateSnapshot { seq: 1, value: 1 })
        );
        drop(root);
        assert!(matches!(
            fresh.append(1, &4),
            Err(Error::Unavailable("State registry unavailable"))
        ));
        let root = ExtensionRegistry::new();
        let key = declare(&root, "native:1", 1);
        let fresh = store
            .bind_agent_extension_state(&owner, &agent, &root.states(), &key)
            .unwrap();
        assert_eq!(
            fresh.get().unwrap(),
            Some(StateSnapshot { seq: 1, value: 1 })
        );
    }
}
