//! Logical retirement and exact retained-anchor reconciliation.
//! The retired row + immutable anchors own cleanup intent, not a new ledger.
use super::{
    read_source_set_in, row_in, snapshot_projected_in, validate_retained_anchors,
    CheckpointLifecycle, CheckpointRow, CheckpointSnapshot,
};
use crate::{
    agent_owner::{self, AgentKey, AgentPermission},
    construction_receipt, db, durability, label,
    store_scope::StoreScope,
    user_for_principal, workspace_writer, Error, Result, SessionStore, SourceMutationOutcome,
    SourceMutationSet, StoreMode,
};
use aw_agent_core::{PrincipalId, SourceSet};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use sha2::{Digest, Sha256};

pub(crate) const RETENTION_CLEANUP_PREFIX: &str = "checkpoint-retention:";

fn require_manager(c: &Connection, actor: &PrincipalId, checkpoint: &str) -> Result<CheckpointRow> {
    let row = row_in(c, checkpoint)?;
    let key = AgentKey::new(&row.session, &row.branch);
    agent_owner::authorize_permission(c, actor, key, AgentPermission::Manage)?;
    if agent_owner::canonical_ref(c, key)? != row.snapshot.source_agent_ref {
        return Err(Error::Storage("checkpoint source Agent identity changed"));
    }
    crate::resources::project::require_active_agent_project(c, key)?;
    Ok(row)
}

fn require_writer(
    c: &Connection,
    row: &CheckpointRow,
    epoch: Option<u64>,
) -> Result<workspace_writer::WorkspaceWriterInfo> {
    // Manage can be delegated. Fence the source Workspace, not Session ownership.
    match epoch {
        Some(epoch) => workspace_writer::verify_writer_epoch_for_session(c, &row.session, epoch),
        None => workspace_writer::require_workspace_writer_for_session(c, &row.session),
    }
}

fn retained_in(c: &Connection, row: &CheckpointRow) -> Result<Option<SourceSet>> {
    if row.snapshot.lifecycle != CheckpointLifecycle::Retired {
        return Err(Error::Conflict(
            "checkpoint retention cleanup requires retirement",
        ));
    }
    let set = read_source_set_in(c, &row.snapshot.id, row.snapshot.source_coverage)?;
    if set.anchors.is_empty() {
        // History-only or already settled. Coverage stays as captured.
        return Ok(None);
    }
    set.validate()?;
    Ok(Some(set))
}

fn require_unshared_in(c: &Connection, checkpoint: &str) -> Result<()> {
    // Retention identity belongs to a driver and stable source. A live
    // anchor can share it even if its captured name or schema differs.
    let shared: bool = db(c.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM checkpoint_sources owned
            JOIN checkpoint_sources other
              ON other.driver_key=owned.driver_key AND other.source_ref=owned.source_ref
             AND other.retention=owned.retention
            JOIN checkpoints c ON c.checkpoint_id=other.checkpoint_id
            WHERE owned.checkpoint_id=?1 AND c.lifecycle='live'
        )",
        [checkpoint],
        |row| row.get(0),
    ))?;
    if shared {
        return Err(Error::Conflict(
            "checkpoint retention is still required by a live anchor",
        ));
    }
    Ok(())
}

fn cleanup_inputs_in(
    c: &Connection,
    actor: &PrincipalId,
    checkpoint: &str,
    scope: Option<(&str, u64)>,
) -> Result<Option<(SourceSet, workspace_writer::WorkspaceWriterInfo)>> {
    let row = require_manager(c, actor, checkpoint)?;
    if let Some((project, _)) = scope {
        require_project(&row, project)?;
    }
    let Some(set) = retained_in(c, &row)? else {
        return Ok(None);
    };
    let writer = require_writer(c, &row, scope.map(|(_, epoch)| epoch))?;
    construction_receipt::require_no_unresolved_restore_in(c, checkpoint)?;
    require_unshared_in(c, checkpoint)?;
    Ok(Some((set, writer)))
}

pub(crate) fn check_retired_hazards_in(
    c: &Connection,
    driver: &aw_agent_core::DriverKey,
    hazards: &mut crate::source_barrier::RetainedHazards,
) -> Result<()> {
    let mut query = db(c.prepare_cached(
        "SELECT checkpoint_id FROM checkpoints WHERE lifecycle='retired'
         AND EXISTS(SELECT 1 FROM checkpoint_sources s WHERE s.checkpoint_id=checkpoints.checkpoint_id)",
    ))?;
    let mut rows = db(query.query([]))?;
    while let Some(row) = db(rows.next())? {
        let checkpoint = db(row.get_ref(0))?
            .as_str()
            .map_err(|_| Error::Storage("invalid retired checkpoint ID"))?;
        hazards.check(c, &cleanup_id(checkpoint), || {
            let Some(set) = retained_in(c, &row_in(c, checkpoint)?)? else {
                return Ok(None);
            };
            if set.anchors.iter().any(|a| &a.driver == driver) {
                return Ok(None);
            }
            SourceMutationSet::from_anchors(&set.anchors).map(Some)
        })?;
    }
    Ok(())
}

fn cleanup_id(checkpoint: &str) -> String {
    format!(
        "{RETENTION_CLEANUP_PREFIX}{:x}",
        Sha256::digest(checkpoint.as_bytes())
    )
}

/// A host deletion returns no protected checkpoint metadata. If the original
/// caller no longer has current authority, expose only an opaque receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckpointDeleteOutcome {
    Retired,
    PriorInvocation,
}

fn require_project(row: &CheckpointRow, project: &str) -> Result<()> {
    super::require_checkpoint_project(project, &row.snapshot.source_agent_ref)
}

fn retire_in(c: &Connection, row: &CheckpointRow, epoch: Option<u64>) -> Result<bool> {
    require_writer(c, row, epoch)?;
    if row.snapshot.lifecycle == CheckpointLifecycle::Retired {
        return Ok(false);
    }
    let checkpoint = &row.snapshot.id;
    construction_receipt::require_no_unresolved_restore_in(c, checkpoint)?;
    if db(c.execute(
        "UPDATE checkpoints SET lifecycle='retired' WHERE checkpoint_id=?1 AND lifecycle='live'",
        [checkpoint],
    ))? != 1
    {
        return Err(Error::Conflict("checkpoint retirement changed"));
    }
    Ok(true)
}

impl SessionStore {
    /// Bounded live checkpoint metadata in creation order. Cursor is the
    /// exact immutable checkpoint ID (including a since-retired cursor).
    /// This is the lower host read, not a public cursor/token protocol.
    pub fn checkpoint_list_metadata<'a>(
        &self,
        caller: impl Into<crate::MetadataCaller<'a>>,
        reference: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<CheckpointSnapshot>> {
        self.checkpoint_list_projected(caller.into(), reference, after, limit, None, |view| {
            view.snapshot
        })
    }

    /// Same bounded original page, with independently approved immutable
    /// source identities from the very same read snapshot.
    pub fn checkpoint_list_with_source_metadata<'a>(
        &self,
        caller: impl Into<crate::MetadataCaller<'a>>,
        reference: &str,
        after: Option<&str>,
        limit: usize,
        approval: &crate::SourceMetadataApproval,
    ) -> Result<Vec<crate::SourceMetadataView<CheckpointSnapshot>>> {
        self.checkpoint_list_projected(
            caller.into(),
            reference,
            after,
            limit,
            Some(approval),
            |view| view,
        )
    }

    fn checkpoint_list_projected<T>(
        &self,
        caller: crate::MetadataCaller<'_>,
        reference: &str,
        after: Option<&str>,
        limit: usize,
        approval: Option<&crate::SourceMetadataApproval>,
        project: impl Fn(crate::SourceMetadataView<CheckpointSnapshot>) -> T,
    ) -> Result<Vec<T>> {
        if !(1..=256).contains(&limit) {
            return Err(Error::Limit("invalid checkpoint list limit"));
        }
        label(reference, 2048)?;
        caller.read_in_project(self, |tx, actor, scope| {
            if let Some(project) = scope {
                super::require_checkpoint_project(project, reference)?;
            }
            if let Some(approval) = approval {
                approval.require_scope_in(tx, actor)?;
            }
            let (session, branch, _) = agent_owner::view_for_ref(tx, actor, reference)?;
            let cursor: Option<(i64, String)> = if let Some(after) = after {
                label(after, 128)?;
                Some(
                    db(tx
                        .query_row(
                            "SELECT created_at,checkpoint_id FROM checkpoints
                 WHERE checkpoint_id=?1 AND source_session_id=?2 AND source_branch_id=?3",
                            params![after, session, branch],
                            |row| Ok((row.get(0)?, row.get(1)?)),
                        )
                        .optional())?
                    .ok_or(Error::Denied("checkpoint cursor unavailable"))?,
                )
            } else {
                None
            };
            let mut query = db(tx.prepare_cached(
                "SELECT checkpoint_id FROM checkpoints
                 WHERE source_session_id=?1 AND source_branch_id=?2 AND lifecycle='live'
                   AND (?3 IS NULL OR (created_at,checkpoint_id)>(?3,?4))
                 ORDER BY created_at,checkpoint_id LIMIT ?5",
            ))?;
            let mut rows = db(query.query(params![
                session,
                branch,
                cursor.as_ref().map(|c| c.0),
                cursor.as_ref().map(|c| c.1.as_str()),
                limit
            ]))?;
            let mut result = Vec::new();
            while let Some(row) = db(rows.next())? {
                result.push(project(snapshot_projected_in(
                    tx,
                    actor,
                    &db(row.get::<_, String>(0))?,
                    scope,
                    approval,
                )?));
            }
            Ok(result)
        })
    }

    /// Retire first; physical retention remains in the immutable anchors
    /// until independently authorized, fenced reconciliation proves release.
    /// No source disclosure or driver call is needed for logical retirement.
    pub fn checkpoint_delete(&self, actor: &PrincipalId, checkpoint: &str) -> Result<()> {
        label(checkpoint, 128)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let row = require_manager(&tx, actor, checkpoint)?;
        if !retire_in(&tx, &row, None)? {
            return Ok(());
        }
        durability::commit_event(
            &tx,
            &durability::tx_id()?,
            "checkpoint.retired",
            "checkpoint",
            checkpoint,
            Some(actor),
            serde_json::json!({"sync_scope":"local","checkpoint_id":checkpoint}),
        )?;
        db(tx.commit())
    }

    /// Authenticated host deletion. Scope and current Manage are checked in
    /// the retirement transaction; replay uses the original immutable fact.
    /// No retention release, source probe or external effect is authorized.
    pub fn checkpoint_delete_host(
        &self,
        actor: &PrincipalId,
        project: &str,
        checkpoint: &str,
        request_id: &str,
    ) -> Result<CheckpointDeleteOutcome> {
        self.checkpoint_delete_host_with_epoch(actor, project, checkpoint, request_id, None)
    }

    /// A bound Actor supplies its original Workspace writer epoch. Exact
    /// replay needs current disclosure, not a fresh writer.
    pub fn checkpoint_delete_host_with_epoch<'a>(
        &self,
        actor: &PrincipalId,
        project: impl Into<crate::ProjectScope<'a>>,
        checkpoint: &str,
        request_id: &str,
        writer_epoch: Option<u64>,
    ) -> Result<CheckpointDeleteOutcome> {
        let scope = project.into();
        label(checkpoint, 128)?;
        label(request_id, 256)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = user_for_principal(&tx, actor)?
            .ok_or(Error::Denied("checkpoint caller is inactive or unknown"))?;
        let event_id = durability::request_event_id(
            "cp-delete",
            b"aw-checkpoint-delete-v1\0",
            &user,
            request_id,
        )?;
        let prior: Option<(String, String, String)> = db(tx
            .query_row(
                "SELECT kind,entity_type,entity_id FROM commit_log WHERE event_id=?1",
                [&event_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional())?;
        let authorize = || {
            scope.authorize_origin_in(&tx, actor)?;
            let row = require_manager(&tx, actor, checkpoint)?;
            require_project(&row, scope.project)?;
            Ok(row)
        };
        if let Some((kind, entity, target)) = prior {
            if entity != "checkpoint"
                || !matches!(
                    kind.as_str(),
                    "checkpoint.retired" | "checkpoint.retirement.acknowledged"
                )
            {
                return Err(Error::Storage(
                    "checkpoint retirement receipt identity changed",
                ));
            }
            if target != checkpoint {
                return Err(Error::Denied(
                    "checkpoint request identity reused with different semantics",
                ));
            }
            // Current authority controls disclosure, not whether the original
            // factual mutation may be replayed. Never perform another effect.
            let row = match authorize() {
                Ok(row) => row,
                Err(Error::Denied(_)) => return Ok(CheckpointDeleteOutcome::PriorInvocation),
                Err(error) => return Err(error),
            };
            if row.snapshot.lifecycle != CheckpointLifecycle::Retired {
                return Err(Error::Storage(
                    "checkpoint retirement receipt has no tombstone",
                ));
            }
            return Ok(CheckpointDeleteOutcome::Retired);
        }
        let row = authorize()?;
        let changed = retire_in(&tx, &row, writer_epoch)?;
        // A new request against an existing tombstone records its own
        // acknowledgement, not a second retirement transition.
        durability::commit_event_position_with_id(
            &tx,
            &event_id,
            &durability::tx_id()?,
            if changed {
                "checkpoint.retired"
            } else {
                "checkpoint.retirement.acknowledged"
            },
            "checkpoint",
            checkpoint,
            Some(actor),
            serde_json::json!({"sync_scope":"local","checkpoint_id":checkpoint}),
        )?;
        db(tx.commit())?;
        Ok(CheckpointDeleteOutcome::Retired)
    }

    /// Trusted retained-source reconciliation. The caller independently
    /// authorizes source retention cleanup and keeps any provider/external
    /// fence through this call. The driver inspects the exact anchor first;
    /// only a proven absent retention or exact conditional release may
    /// succeed. Never recapture, restore, delete materializations, or GC
    /// shared backing storage. Errors preserve the complete original set
    /// and Unknown custody. Already-cleaned retirement does not call driver.
    pub fn checkpoint_reconcile_retired_sources(
        &self,
        actor: &PrincipalId,
        checkpoint: &str,
        reconcile: impl FnOnce(&SourceSet) -> Result<()>,
    ) -> Result<()> {
        self.checkpoint_reconcile_retired_sources_fenced(
            actor,
            checkpoint,
            |_| Ok(()),
            |set, _| reconcile(set),
        )
    }

    /// Acquire independent read-only authority before claiming physical
    /// cleanup. A refused authorization must not create an Unknown effect.
    /// Recheck the complete original set and current Store authority before
    /// claiming it, then hold the returned fence through factual settlement.
    /// No provider calls while a Store transaction is held.
    pub fn checkpoint_reconcile_retired_sources_fenced<F>(
        &self,
        actor: &PrincipalId,
        checkpoint: &str,
        authorize: impl FnOnce(&SourceSet) -> Result<F>,
        reconcile: impl FnOnce(&SourceSet, &F) -> Result<()>,
    ) -> Result<()> {
        self.checkpoint_retention(actor, checkpoint, None)?
            .reconcile(|_, set| authorize(set), reconcile)
    }

    /// Observe the exact cleanup target before opening independent physical
    /// policy. Bound hosts supply the current Project and original writer epoch.
    pub fn checkpoint_retention<'a>(
        &'a self,
        actor: &'a PrincipalId,
        checkpoint: &'a str,
        scope: Option<(&'a str, u64)>,
    ) -> Result<CheckpointRetention<'a>> {
        label(checkpoint, 128)?;
        if self.inner.mode != StoreMode::OwnerLock {
            return Err(Error::Denied(
                "retention cleanup requires the exclusive Store owner",
            ));
        }
        let inputs = self.read_agent_snapshot(|c| {
            let Some((set, writer)) = cleanup_inputs_in(c, actor, checkpoint, scope)? else {
                return Ok(None);
            };
            Ok(Some(RetentionInputs {
                store_scope: StoreScope::load(c)?,
                set,
                writer,
            }))
        })?;
        if let Some(inputs) = &inputs {
            validate_retained_anchors(
                &self.inner.source_drivers.reader()?,
                checkpoint,
                &inputs.set.anchors,
            )?;
        }
        Ok(CheckpointRetention {
            store: self,
            actor,
            checkpoint,
            scope,
            inputs,
        })
    }
}

/// Read-only observation, not a lease or permission to release a ref.
pub struct CheckpointRetention<'a> {
    store: &'a SessionStore,
    actor: &'a PrincipalId,
    checkpoint: &'a str,
    scope: Option<(&'a str, u64)>,
    inputs: Option<RetentionInputs>,
}

struct RetentionInputs {
    store_scope: StoreScope,
    set: SourceSet,
    writer: workspace_writer::WorkspaceWriterInfo,
}

impl CheckpointRetention<'_> {
    /// The original Store and retained set select the driver. Recheck
    /// the complete observation before granting physical custody.
    pub fn reconcile<F>(
        self,
        authorize: impl FnOnce(&SessionStore, &SourceSet) -> Result<F>,
        reconcile: impl FnOnce(&SourceSet, &F) -> Result<()>,
    ) -> Result<()> {
        let Self {
            store,
            actor,
            checkpoint,
            scope,
            inputs,
        } = self;
        let Some(RetentionInputs {
            store_scope,
            set,
            writer,
        }) = inputs
        else {
            return Ok(());
        };
        let fence = authorize(store, &set)?;
        // The reader excludes replacement through the claim; application
        // compatibility code runs before taking the Store lock.
        let registry = store.inner.source_drivers.reader()?;
        validate_retained_anchors(&registry, checkpoint, &set.anchors)?;
        let prepare_id = cleanup_id(checkpoint);
        let barrier = {
            let mut connection = store.connection()?;
            let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
            if StoreScope::load(&tx)? != store_scope {
                return Err(Error::Conflict(
                    "Store generation changed before checkpoint retention cleanup",
                ));
            }
            let Some((current, current_writer)) = cleanup_inputs_in(&tx, actor, checkpoint, scope)?
            else {
                return Ok(());
            };
            if current != set || current_writer != writer {
                return Err(Error::Conflict(
                    "retained checkpoint anchors or Workspace writer changed before cleanup",
                ));
            }
            let mutations = SourceMutationSet::from_anchors(&set.anchors)?;
            let barrier = store.reconcile_retained_sources_in(&tx, &mutations, &prepare_id)?;
            db(tx.commit())?;
            barrier
        };
        drop(registry);
        if let Err(error) = reconcile(&set, &fence) {
            barrier.settle(SourceMutationOutcome::Unknown)?;
            return Err(error);
        }

        let finish = (|| {
            let mut connection = store.connection()?;
            let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
            barrier.require_preparation_in(&tx, &prepare_id)?;
            let row = row_in(&tx, checkpoint)?;
            if retained_in(&tx, &row)?.as_ref() != Some(&set) {
                return Err(Error::Conflict("retained checkpoint anchors changed"));
            }
            construction_receipt::require_no_unresolved_restore_in(&tx, checkpoint)?;
            require_unshared_in(&tx, checkpoint)?;
            // Factual settlement after an admitted cleanup, not a new source
            // effect. Later actor revocation cannot erase the original fact.
            if db(tx.execute(
                "DELETE FROM checkpoint_sources WHERE checkpoint_id=?1",
                [checkpoint],
            ))? != set.anchors.len()
            {
                return Err(Error::Conflict("retained checkpoint source set changed"));
            }
            durability::commit_event(
                &tx,
                &durability::tx_id()?,
                "checkpoint.retention.released",
                "checkpoint",
                checkpoint,
                Some(actor),
                serde_json::json!({"sync_scope":"local","checkpoint_id":checkpoint}),
            )?;
            barrier.settle_in(&tx, SourceMutationOutcome::Settled)?;
            db(tx.commit())
        })();
        if let Err(error) = finish {
            barrier.settle(SourceMutationOutcome::Unknown)?;
            return Err(error);
        }
        Ok(())
    }
}
