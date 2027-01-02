//! Structural removal of one originally constructed materialization.
//! The original Applied descriptor is the release recipe; the existing
//! source-coordination claim fences its exact CAS until publication.
use super::{
    next_source_rev, publish_source_change_in, remove_binding_in,
    require_unshared_materializations_in, retained_in, validate_retained_bindings, SourceChange,
    VersionedSourceBinding,
};
use crate::{
    db, sandbox_owner, store_scope::StoreScope, Error, PrincipalId, Result, SandboxLifecycle,
    SandboxSnapshot, SessionStore, SourceMutationOutcome, SourceMutationSet, StoreMode,
};
use aw_agent_core::{NamedPreparedSource, SourceDriverRegistryReader, SourceName};
use rusqlite::{params, Connection, TransactionBehavior};
use sha2::{Digest, Sha256};

pub(crate) const SOURCE_RELEASE_PREFIX: &str = "sandbox-source-release:";

// The existing sources.changed fact proves release of this exact original
// descriptor. No additional provenance table or operation ledger.
pub(super) fn release_event_id(sandbox: &str, source: &NamedPreparedSource) -> Result<String> {
    let descriptor = &source.prepared.descriptor;
    let identity = crate::json(&(
        sandbox,
        &source.name,
        &descriptor.driver,
        &descriptor.prepare_id,
        &descriptor.prepared_identity,
    ))?;
    let mut hash = Sha256::new();
    hash.update(b"aw-sandbox-original-source-release-v1\0");
    hash.update(identity.as_bytes());
    Ok(format!("sbx-release:{:x}", hash.finalize()))
}

/// Only exact retained original descriptors. Missing names need a factual
/// release event; an old metadata-only edit is not proof of deletion.
pub(super) fn retained_preparations_in(
    c: &Connection,
    sandbox: &str,
    bindings: &[VersionedSourceBinding],
) -> Result<Vec<NamedPreparedSource>> {
    managed_preparations_in(c, sandbox, bindings)?
        .ok_or(Error::Conflict("original materialization unavailable"))
}

/// None only for a metadata-only layout, never for ambiguous custody.
pub(super) fn managed_preparations_in(
    c: &Connection,
    sandbox: &str,
    bindings: &[VersionedSourceBinding],
) -> Result<Option<Vec<NamedPreparedSource>>> {
    let original = crate::construction_receipt::original_materializations_in(c, sandbox)?;
    if original.is_none()
        && !bindings.is_empty()
        && !super::attachment::has_attachment_in(c, sandbox)?
    {
        return Ok(None);
    }
    let mut release = db(c.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM commit_log WHERE event_id=?1
         AND entity_type='sandbox' AND entity_id=?2 AND kind='sandbox.sources.changed'
         AND json_extract(payload_json,'$.source_name')=?3
         AND json_extract(payload_json,'$.released')=1)
         OR EXISTS(SELECT 1 FROM commit_log
         WHERE entity_type='sandbox' AND entity_id=?2 AND kind='sandbox.sources.changed'
         AND json_extract(payload_json,'$.source_name')=?3
         AND json_extract(payload_json,'$.replaced_materialization')=?1)",
    ))?;
    let mut released = |source: &NamedPreparedSource| -> Result<bool> {
        db(release.query_row(
            params![
                release_event_id(sandbox, source)?,
                sandbox,
                source.name.as_str()
            ],
            |row| row.get(0),
        ))
    };
    let inconsistent_release =
        || Error::Conflict("original materialization release evidence differs from retention");
    // Bindings arrive in source_name order from scan_bindings.
    let mut original = original.map_or_else(Vec::new, |set| set.sources);
    original.sort_unstable_by(|a, b| a.name.as_str().cmp(b.name.as_str()));
    let mut original = original.into_iter().peekable();
    let mut retained = Vec::with_capacity(bindings.len());
    for binding in bindings {
        let name = &binding.binding.name;
        while let Some(skipped) = original.next_if(|s| s.name.as_str() < name.as_str()) {
            if !released(&skipped)? {
                return Err(inconsistent_release());
            }
        }
        let original_at_name = original.next_if(|s| &s.name == name);
        let original_binding = binding.binding_rev == 1;
        if let Some(source) = &original_at_name {
            if released(source)? == original_binding {
                return Err(inconsistent_release());
            }
        }
        let source = if original_binding {
            original_at_name.ok_or(Error::Conflict("original materialization unavailable"))?
        } else {
            super::attachment::attached_preparation_in(c, sandbox, binding)?
        };
        if binding.binding.name != source.name
            || binding.binding.driver != source.prepared.descriptor.driver
            || (!original_binding && released(&source)?)
        {
            return Err(Error::Conflict(
                "retained source differs from original materialization",
            ));
        }
        retained.push(source);
    }
    for source in original {
        if !released(&source)? {
            return Err(inconsistent_release());
        }
    }
    Ok(Some(retained))
}

/// Trusted observation, not authority. Includes the whole retained layout
/// and the exact original descriptor at the selected index.
#[derive(PartialEq, Eq)]
pub(super) struct ManagedMutation {
    pub(super) snapshot: SandboxSnapshot,
    pub(super) bindings: Vec<VersionedSourceBinding>,
    pub(super) preparations: Vec<NamedPreparedSource>,
    pub(super) writer_epoch: u64,
    bound_agent: Option<(String, String)>,
}

impl ManagedMutation {
    pub(super) fn source_set(&self) -> Result<SourceMutationSet> {
        SourceMutationSet::from_binding_refs(self.bindings.iter().map(|b| &b.binding))
    }

    pub(super) fn validate(&self, registry: &SourceDriverRegistryReader) -> Result<()> {
        validate_retained_bindings(registry, &self.bindings, Some(&self.preparations))
    }
}

#[derive(PartialEq, Eq)]
pub struct SandboxSourceRelease {
    layout: ManagedMutation,
    selected: usize,
}

impl SandboxSourceRelease {
    pub fn snapshot(&self) -> &SandboxSnapshot {
        &self.layout.snapshot
    }
    pub fn bindings(&self) -> &[VersionedSourceBinding] {
        &self.layout.bindings
    }
    pub fn preparations(&self) -> &[NamedPreparedSource] {
        &self.layout.preparations
    }
    pub fn selected(&self) -> usize {
        self.selected
    }

    fn event_id(&self) -> Result<String> {
        release_event_id(
            &self.layout.snapshot.canonical_ref,
            &self.layout.preparations[self.selected],
        )
    }

    fn prepare_id(&self) -> Result<String> {
        prepare_id(
            &self.layout.snapshot.canonical_ref,
            &self.layout.preparations[self.selected],
            self.layout.snapshot.rev,
        )
    }
}

// All old bindings and their revision remain until settlement.
pub(super) fn prepare_id(sandbox: &str, source: &NamedPreparedSource, rev: u64) -> Result<String> {
    Ok(format!(
        "{SOURCE_RELEASE_PREFIX}{}:{rev}",
        release_event_id(sandbox, source)?
    ))
}

pub(super) fn managed_inputs_in(
    tx: &Connection,
    actor: &PrincipalId,
    sandbox: &str,
    expected_rev: Option<u64>,
) -> Result<ManagedMutation> {
    let key = sandbox_owner::parse_sandbox_ref(sandbox)?;
    let writer = crate::resources::project::authorize_project_create(tx, actor, &key.project)?;
    let (snapshot, bindings) = retained_in(tx, sandbox)?;
    if expected_rev.is_some_and(|rev| snapshot.rev != rev)
        || snapshot.lifecycle != SandboxLifecycle::Open
    {
        return Err(Error::Conflict("Sandbox revision or lifecycle changed"));
    }
    next_source_rev(snapshot.rev)?;
    require_unshared_materializations_in(tx, &snapshot)?;
    let root = snapshot
        .tool_root
        .to_str()
        .ok_or(Error::Storage("invalid Sandbox tool root"))?;
    let cwd = snapshot
        .working_directory
        .to_str()
        .ok_or(Error::Storage("invalid Sandbox working directory"))?;
    // Recovery must observe its own reserved first-source layout.
    // The caller separately claims or revalidates that exact barrier.
    sandbox_owner::require_no_closed_retained_layout_in(tx, root, cwd)?;
    // A held bound Agent may empty and later restore sources in its exact
    // protected layout. Never retrofit an ambient Agent or share a Session.
    let bound_agent = {
        let mut query = db(tx.prepare(
            "SELECT session_id,branch_id FROM agent_state_current
             WHERE sandbox_id=?1 LIMIT 2",
        ))?;
        let rows = db(query.query_map([sandbox], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }))?;
        let agents = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
        match agents.as_slice() {
            [] => {
                if bindings.is_empty() {
                    sandbox_owner::require_no_layout_sessions_in(tx, root, cwd)?;
                }
                None
            }
            [(session, branch)]
                if !bindings.is_empty() || super::has_held_source_boundary_in(tx, sandbox)? =>
            {
                let key = crate::agent_owner::AgentKey::new(session, branch);
                let (lifecycle, admission) = crate::agent_owner::lifecycle(tx, key)?;
                let (project, layout, current, _, _) =
                    sandbox_owner::agent_project_and_layout(tx, session, branch)?;
                // A close request never reopens admission. Do not strand an
                // original managed mutation if that Agent closes while
                // physical reconciliation is in flight.
                if !matches!(lifecycle.as_str(), "open" | "closing" | "closed")
                    || admission != "held"
                    || current.as_deref() != Some(sandbox)
                    || project.canonical() != snapshot.project_ref
                    || layout.digest != snapshot.layout_digest
                    || layout.tool_root != root
                    || layout.working_directory != cwd
                {
                    return Err(Error::Conflict(
                        "bound source mutation requires an exact Agent with held admission",
                    ));
                }
                let shared: bool = db(tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM branches
                         WHERE session_id=?1 AND id<>?2)
                     OR EXISTS(SELECT 1 FROM sessions r WHERE r.id<>?1
                         AND (json_extract(r.binding_json,'$.tool_root') IN (?3,?4)
                           OR json_extract(r.binding_json,'$.working_directory') IN (?3,?4)))",
                    params![session, branch, root, cwd],
                    |row| row.get(0),
                ))?;
                if shared {
                    return Err(Error::Conflict(
                        "bound source mutation requires an isolated Agent Session",
                    ));
                }
                Some((session.clone(), branch.clone()))
            }
            _ => {
                return Err(Error::Conflict(
                    "managed mutation requires an unused isolated Sandbox",
                ));
            }
        }
    };
    sandbox_owner::require_layout_quiescent_in(tx, &snapshot)?;
    let preparations = retained_preparations_in(tx, sandbox, &bindings)?;
    Ok(ManagedMutation {
        snapshot,
        bindings,
        preparations,
        writer_epoch: writer.writer_epoch,
        bound_agent,
    })
}

fn release_inputs_in(
    c: &Connection,
    caller: crate::SourceCaller<'_>,
    sandbox: &str,
    name: &SourceName,
    rev: u64,
) -> Result<SandboxSourceRelease> {
    let layout = managed_inputs_in(c, caller.actor(), sandbox, Some(rev))?;
    caller.check_writer(&layout.snapshot.project_ref, layout.writer_epoch)?;
    let selected = layout
        .bindings
        .iter()
        .position(|binding| &binding.binding.name == name)
        .ok_or(Error::Conflict("original source is not retained"))?;
    Ok(SandboxSourceRelease { layout, selected })
}

/// A keyed setter never resumes a possibly interrupted release. Only
/// explicit trusted maintenance may inspect and reconcile its original CAS.
#[derive(Clone, Copy)]
pub enum SandboxReleaseIntent<'a> {
    Request { rev: u64, request_id: &'a str },
    Maintenance(u64),
}

// A bare revision preserves the trusted host's existing maintenance API.
impl From<u64> for SandboxReleaseIntent<'_> {
    fn from(rev: u64) -> Self {
        Self::Maintenance(rev)
    }
}

impl SandboxReleaseIntent<'_> {
    fn rev(self) -> u64 {
        match self {
            Self::Request { rev, .. } | Self::Maintenance(rev) => rev,
        }
    }

    fn request_in(self, c: &Connection, actor: &PrincipalId) -> Result<Option<super::Setter>> {
        let Self::Request { request_id, .. } = self else {
            return Ok(None);
        };
        let setter = super::setter_in(c, actor, request_id)?;
        if setter.attachment.is_some() {
            return Err(Error::Conflict("source setter ID used for materialization"));
        }
        Ok(Some(setter))
    }

    fn fresh_in(self, c: &Connection, actor: &PrincipalId) -> Result<Option<String>> {
        let Some(setter) = self.request_in(c, actor)? else {
            return Ok(None);
        };
        if setter.removal.is_some() {
            return Err(Error::Conflict(
                "source removal already claimed; replay or inspect",
            ));
        }
        Ok(Some(setter.removal_id))
    }
}

struct FreshRelease {
    scope: StoreScope,
    target: SandboxSourceRelease,
    request: Option<String>,
}

impl FreshRelease {
    fn observe_in(
        c: &Connection,
        caller: crate::SourceCaller<'_>,
        sandbox: &str,
        name: &SourceName,
        rev: u64,
        request: Option<String>,
    ) -> Result<Self> {
        Ok(Self {
            scope: StoreScope::load(c)?,
            target: release_inputs_in(c, caller, sandbox, name, rev)?,
            request,
        })
    }

    fn require_current_in(
        &self,
        c: &Connection,
        caller: crate::SourceCaller<'_>,
        intent: SandboxReleaseIntent<'_>,
    ) -> Result<()> {
        let target = &self.target;
        if StoreScope::load(c)? != self.scope
            || intent.fresh_in(c, caller.actor())? != self.request
            || release_inputs_in(
                c,
                caller,
                &target.snapshot().canonical_ref,
                &target.bindings()[target.selected].binding.name,
                intent.rev(),
            )? != *target
        {
            return Err(Error::Conflict(
                "Sandbox source release changed during authorization",
            ));
        }
        Ok(())
    }

    fn validate_current(
        &self,
        store: &SessionStore,
        caller: crate::SourceCaller<'_>,
        intent: SandboxReleaseIntent<'_>,
        unleased: Option<&SourceMutationSet>,
    ) -> Result<()> {
        let registry = store.inner.source_drivers.reader()?;
        let validation = self.target.layout.validate(&registry);
        store.read_agent_snapshot(|c| {
            self.require_current_in(c, caller, intent)?;
            if let Some(set) = unleased {
                set.require_unleased_in(c)?;
            }
            Ok(())
        })?;
        validation
    }
}

impl SessionStore {
    /// Replay the exact prior physical removal (Sandbox, name, original
    /// CAS revision) using the existing immutable source-change fact.
    /// A metadata-only change, replacement, another name or later
    /// revision cannot serve as its receipt. A later attachment is never
    /// touched. Only the current authorized redacted snapshot is returned.
    pub fn sandbox_replay_source_release<'p, 'r>(
        &self,
        caller: impl Into<crate::SourceCaller<'p>>,
        sandbox: &str,
        name: &SourceName,
        intent: impl Into<SandboxReleaseIntent<'r>>,
    ) -> Result<Option<SandboxSnapshot>> {
        let caller = caller.into();
        let actor = caller.actor();
        let intent = intent.into();
        let expected_rev = intent.rev();
        if self.inner.mode != StoreMode::OwnerLock {
            return Err(Error::Denied(
                "source release replay requires the exclusive Store owner",
            ));
        }
        name.validate()?;
        if expected_rev == 0 {
            return Err(Error::Denied("source release requires an exact revision"));
        }
        let settled_rev = next_source_rev(expected_rev)?;
        let key = sandbox_owner::parse_sandbox_ref(sandbox)?;
        if key.canonical() != sandbox {
            return Err(Error::Denied("source release requires canonical Sandbox"));
        }
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        // A stale CAS alone cannot prove which transport request ran.
        // The keyed intent points to the exact original immutable release.
        let release = if let Some(setter) = intent.request_in(&tx, actor)? {
            match setter.removal {
                Some(prior) if prior.matches(sandbox, name, expected_rev) => Some(prior.release),
                Some(_) => {
                    return Err(Error::Conflict(
                        "source removal request differs from original",
                    ))
                }
                None => {
                    // Fresh setters require the writer and exact live layout.
                    // They cannot borrow a maintenance hazard.
                    let fresh = FreshRelease::observe_in(
                        &tx,
                        caller,
                        sandbox,
                        name,
                        expected_rev,
                        Some(setter.removal_id),
                    )?;
                    let set = fresh.target.layout.source_set()?;
                    set.require_unleased_in(&tx)?;
                    db(tx.commit())?;
                    drop(connection);
                    fresh.validate_current(self, caller, intent, Some(&set))?;
                    return Ok(None);
                }
            }
        } else {
            None
        };
        sandbox_owner::authorize_project(&tx, actor, &key.project, false)?;
        let current = sandbox_owner::snapshot_with_sources(&tx, sandbox)?;
        let result = if current.rev == expected_rev && release.is_none() {
            None
        } else {
            // Use the existing entity-indexed history only for stale CAS
            // replay. The Sandbox revision uniquely identifies a mutation;
            // require its original release fact, not just a missing name.
            let settled: bool = db(tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM commit_log
                 WHERE entity_type='sandbox' AND entity_id=?1
                   AND kind='sandbox.sources.changed' AND event_id GLOB 'sbx-release:*'
                   AND json_extract(payload_json,'$.source_name')=?2
                   AND json_extract(payload_json,'$.rev')=?3
                   AND json_type(payload_json,'$.released')='true'
                   AND (?4 IS NULL OR event_id=?4))",
                params![sandbox, name.as_str(), settled_rev, release],
                |row| row.get(0),
            ))?;
            if !settled || current.rev < settled_rev {
                return Err(Error::Conflict(
                    "no exact settled source release at the original revision",
                ));
            }
            Some(current)
        };
        db(tx.commit())?;
        Ok(result)
    }

    /// Trusted effectful realization of sources.set(name, null) for an
    /// original managed materialization. Bound layouts require one isolated
    /// held, quiescent Agent; final removal preserves its source-only boundary.
    /// Independent authorization and read-only preflight precede the durable exact-revision release
    /// claim. The caller reconciles only the original descriptor, with
    /// its physical/provider fence held through commit. Failed effects
    /// or publication retain the whole old binding set and hazard.
    pub fn sandbox_release_source<'p, 'r, F>(
        &self,
        caller: impl Into<crate::SourceCaller<'p>>,
        sandbox_ref: &str,
        name: &SourceName,
        intent: impl Into<SandboxReleaseIntent<'r>>,
        authorize: impl FnOnce(&SandboxSourceRelease) -> Result<F>,
        reconcile: impl FnOnce(&SandboxSourceRelease, &F) -> Result<()>,
    ) -> Result<SandboxSnapshot> {
        let caller = caller.into();
        let actor = caller.actor();
        if self.inner.mode != StoreMode::OwnerLock {
            return Err(Error::Denied(
                "source release requires the exclusive Store owner",
            ));
        }
        name.validate()?;
        let sandbox = sandbox_owner::parse_sandbox_ref(sandbox_ref)?.canonical();
        if sandbox != sandbox_ref {
            return Err(Error::Denied("source release requires canonical Sandbox"));
        }
        let intent = intent.into();
        let expected_rev = intent.rev();
        let fresh = self.read_agent_snapshot(|c| {
            let request = intent.fresh_in(c, actor)?;
            FreshRelease::observe_in(c, caller, &sandbox, name, expected_rev, request)
        })?;
        fresh.validate_current(self, caller, intent, None)?;
        let original = &fresh.target;
        let fence = authorize(original)?;
        let prepare_id = original.prepare_id()?;
        let set = original.layout.source_set()?;
        let barrier = {
            // Keep the validated registry pinned across the claim, not the callback.
            let registry = self.inner.source_drivers.reader()?;
            let validation = original.layout.validate(&registry);
            let mut connection = self.connection()?;
            let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
            fresh.require_current_in(&tx, caller, intent)?;
            validation?;
            let barrier = if let Some(id) = &fresh.request {
                // A fresh setter cannot recover an existing hazard.
                // Claim the request and all scopes in one transaction.
                crate::durability::commit_event_position_with_id(
                    &tx,
                    id,
                    &crate::durability::tx_id()?,
                    "sandbox.source.release.prepared",
                    "sandbox",
                    &sandbox,
                    Some(actor),
                    serde_json::json!({"sync_scope":"local", "source_name":name.as_str(),
                        "rev":expected_rev, "release_event":original.event_id()?}),
                )?;
                self.acquire_source_mutation_barrier_in(&tx, &set, &prepare_id)?
            } else {
                self.reconcile_retained_sources_in(&tx, &set, &prepare_id)?
            };
            db(tx.commit())?;
            barrier
        };
        let finish = (|| {
            reconcile(original, &fence)?;
            let registry = self.inner.source_drivers.reader()?;
            let validation = original.layout.validate(&registry);
            let mut connection = self.connection()?;
            let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
            barrier.require_preparation_in(&tx, &prepare_id)?;
            if let Some(id) = &fresh.request {
                let setter = intent
                    .request_in(&tx, actor)?
                    .ok_or(Error::Storage("source removal intent missing"))?;
                let event = original.event_id()?;
                if &setter.removal_id != id
                    || !setter.removal.is_some_and(|prior| {
                        prior.matches(&sandbox, name, expected_rev) && prior.release == event
                    })
                {
                    return Err(Error::Conflict("source removal intent changed"));
                }
            }
            if release_inputs_in(&tx, caller, &sandbox, name, expected_rev)? != *original {
                return Err(Error::Conflict(
                    "Sandbox source release changed before publication",
                ));
            }
            validation?;
            let binding = &original.layout.bindings[original.selected];
            remove_binding_in(&tx, &sandbox, name, binding.binding_rev)?;
            publish_source_change_in(
                &tx,
                actor,
                &sandbox,
                name,
                expected_rev,
                SourceChange::Released {
                    event_id: &original.event_id()?,
                    held_source_boundary: original.layout.bindings.len() == 1
                        && original.layout.bound_agent.is_some(),
                },
            )?;
            barrier.settle_in(&tx, SourceMutationOutcome::Settled)?;
            let result = sandbox_owner::snapshot_with_sources(&tx, &sandbox)?;
            self.commit_and_wake(tx)?;
            Ok(result)
        })();
        if finish.is_err() {
            barrier.settle(SourceMutationOutcome::Unknown)?;
        }
        drop(fence);
        finish
    }
}
