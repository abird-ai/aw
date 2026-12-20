//! Durable named bindings within the logical Sandbox owner.
use crate::{
    db, durability, now, store_scope::StoreScope, Error, PrincipalId, Result, SessionStore,
    SourceMutationSet, StoreMode,
};
use aw_agent_core::{
    validate_source_set_hard_limit, CheckpointPolicy, DriverKey, NamedPreparedSource,
    RetainedSourceArtifact, SourceAccess, SourceBinding, SourceDriverRegistry,
    SourceDriverRegistryReader, SourceDriverValidation, SourceName, SourceSetLimit,
    HARD_MAX_SOURCES_PER_SANDBOX,
};
use rusqlite::{params, Connection, Row, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub(crate) const RETENTION_CLEANUP_PREFIX: &str = "sandbox-retention:";
mod attachment;
pub(crate) use attachment::AttachmentBoundary;
pub use attachment::{
    InspectedSandboxAttachment, PreparedSandboxAttachment, SandboxAttachment,
    SandboxAttachmentIntent, SandboxMaterializationRequest,
};
mod release;
pub(crate) use release::SOURCE_RELEASE_PREFIX;
pub use release::{SandboxReleaseIntent, SandboxSourceRelease};

use crate::source_compatibility::compatibility;
pub use crate::source_compatibility::SourceCompatibility as SourceBindingCompatibility;

/// Project-authorized metadata only; opaque source identities and materialization
/// locators require their own source disclosure authority.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceBindingSummary {
    pub name: SourceName,
    pub driver: DriverKey,
    pub binding_schema: u32,
    pub access: SourceAccess,
    pub checkpoint_policy: CheckpointPolicy,
    pub binding_rev: u64,
    pub compatibility: SourceBindingCompatibility,
}

/// Exact durable binding revision, for trusted source planning. Neither the
/// binding nor its revision grants source access.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VersionedSourceBinding {
    pub binding: SourceBinding,
    pub binding_rev: u64,
}

impl VersionedSourceBinding {
    pub(crate) fn validate(&self) -> Result<()> {
        self.binding.validate()?;
        if self.binding_rev == 0 {
            return Err(Error::Storage("invalid durable SourceBinding revision"));
        }
        Ok(())
    }
}

struct StoredBinding {
    binding: SourceBinding,
    binding_rev: u64,
    compatibility: SourceBindingCompatibility,
}

impl StoredBinding {
    fn decode(row: &Row<'_>) -> Result<Self> {
        let name = SourceName::new(db(row.get::<_, String>(0))?)?;
        let driver: DriverKey = serde_json::from_str(&db(row.get::<_, String>(1))?)
            .map_err(|_| Error::Storage("invalid durable SourceDriver key"))?;
        let access = match db(row.get::<_, String>(5))?.as_str() {
            "ro" => SourceAccess::ReadOnly,
            "rw" => SourceAccess::ReadWrite,
            _ => return Err(Error::Storage("invalid durable SourceBinding access")),
        };
        let checkpoint_policy = match db(row.get::<_, String>(6))?.as_str() {
            "required" => CheckpointPolicy::Required,
            "ephemeral" => CheckpointPolicy::Ephemeral,
            _ => return Err(Error::Storage("invalid durable checkpoint policy")),
        };
        let binding = SourceBinding {
            name,
            driver,
            binding_schema: db(row.get(2))?,
            source_ref: db(row.get(3))?,
            materialization: db(row.get(4))?,
            access,
            checkpoint_policy,
        };
        binding.validate()?;
        let binding_rev = db(row.get::<_, u64>(7))?;
        if binding_rev == 0 {
            return Err(Error::Storage("invalid durable SourceBinding revision"));
        }
        Ok(Self {
            binding,
            binding_rev,
            compatibility: SourceBindingCompatibility::parse(&db(row.get::<_, String>(8))?)?,
        })
    }

    fn summary(self) -> SourceBindingSummary {
        SourceBindingSummary {
            name: self.binding.name,
            driver: self.binding.driver,
            binding_schema: self.binding.binding_schema,
            access: self.binding.access,
            checkpoint_policy: self.binding.checkpoint_policy,
            binding_rev: self.binding_rev,
            compatibility: self.compatibility,
        }
    }

    fn into_versioned(self) -> VersionedSourceBinding {
        VersionedSourceBinding {
            binding: self.binding,
            binding_rev: self.binding_rev,
        }
    }

    fn into_versioned_with_status(self) -> (VersionedSourceBinding, SourceBindingCompatibility) {
        let status = self.compatibility;
        (self.into_versioned(), status)
    }

    fn into_retained(self) -> (SourceBindingSummary, VersionedSourceBinding) {
        let summary = SourceBindingSummary {
            name: self.binding.name.clone(),
            driver: self.binding.driver.clone(),
            binding_schema: self.binding.binding_schema,
            access: self.binding.access,
            checkpoint_policy: self.binding.checkpoint_policy,
            binding_rev: self.binding_rev,
            compatibility: self.compatibility,
        };
        (summary, self.into_versioned())
    }
}

pub(super) fn available(connection: &Connection) -> Result<bool> {
    let version: i64 = db(connection.pragma_query_value(None, "user_version", |row| row.get(0)))?;
    Ok(version >= 55)
}

pub(super) fn has_sources(connection: &Connection, sandbox: &str) -> Result<bool> {
    if !available(connection)? {
        return Ok(false);
    }
    db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sandbox_source_bindings_current WHERE sandbox_id=?1)",
        [sandbox],
        |row| row.get(0),
    ))
}

/// A factual final release from a held bound Agent does not grant ambient
/// execution, even when no binding remains. The original release fact is
/// immutable; this lookup uses the partial v61 index.
pub(super) fn has_held_source_boundary_in(c: &Connection, sandbox: &str) -> Result<bool> {
    db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM commit_log WHERE entity_type='sandbox'
         AND entity_id=?1 AND kind='sandbox.sources.changed'
         AND json_type(payload_json,'$.held_source_boundary')='true')",
        [sandbox],
        |row| row.get(0),
    ))
}

fn scan_bindings(
    connection: &Connection,
    sandbox: &str,
    mut visit: impl FnMut(StoredBinding) -> Result<()>,
) -> Result<()> {
    let mut query = db(connection.prepare_cached(
        "SELECT source_name,driver_key,binding_schema,source_ref,materialization,
                access,checkpoint_policy,binding_rev,compatibility
         FROM sandbox_source_bindings_current WHERE sandbox_id=?1
         ORDER BY source_name LIMIT ?2",
    ))?;
    let mut rows = db(query.query(params![sandbox, HARD_MAX_SOURCES_PER_SANDBOX + 1]))?;
    let mut count = 0;
    while let Some(row) = db(rows.next())? {
        count += 1;
        validate_source_set_hard_limit(count)?;
        visit(StoredBinding::decode(row)?)?;
    }
    Ok(())
}

fn bindings_in(connection: &Connection, sandbox: &str) -> Result<Vec<StoredBinding>> {
    let mut bindings = Vec::new();
    scan_bindings(connection, sandbox, |stored| {
        bindings.push(stored);
        Ok(())
    })?;
    Ok(bindings)
}

/// Shared durable binding decoder; only independently approved typed
/// identities are projected. Never serialize materialization locators.
/// Durable identity for factual recovery, never a driver admission.
pub(super) fn versioned_bindings_in(
    connection: &Connection,
    sandbox: &str,
) -> Result<Vec<VersionedSourceBinding>> {
    let mut bindings = Vec::new();
    scan_bindings(connection, sandbox, |stored| {
        bindings.push(stored.into_versioned());
        Ok(())
    })?;
    Ok(bindings)
}

pub(super) fn project_summaries(
    connection: &Connection,
    snapshot: &super::SandboxSnapshot,
    approval: &crate::SourceMetadataApproval,
) -> Result<(Vec<SourceBindingSummary>, Vec<crate::SourceMetadataRef>)> {
    let mut summaries = Vec::new();
    let mut disclosed = Vec::new();
    scan_bindings(connection, &snapshot.canonical_ref, |stored| {
        if let Some(source) = approval.binding(snapshot, &stored.binding, stored.binding_rev) {
            disclosed.push(source);
        }
        summaries.push(stored.summary());
        Ok(())
    })?;
    Ok((summaries, disclosed))
}

/// All retained binding identities, including missing/incompatible drivers.
/// Logical retirement is not a new source effect or source-set admission.
pub(super) fn require_unleased_layout_in(
    tx: &rusqlite::Transaction<'_>,
    sandbox: &str,
) -> Result<()> {
    let mut scopes = Vec::new();
    scan_bindings(tx, sandbox, |stored| {
        let binding = stored.binding;
        scopes.push(crate::source_barrier::scope_for_source(
            &binding.driver,
            &binding.source_ref,
        )?);
        Ok(())
    })?;
    SourceMutationSet::from_scope_keys(scopes.len(), scopes).require_unleased_in(tx)
}

pub(super) fn summaries(
    connection: &Connection,
    sandbox: &str,
) -> Result<Vec<SourceBindingSummary>> {
    let mut summaries = Vec::new();
    scan_bindings(connection, sandbox, |stored| {
        summaries.push(stored.summary());
        Ok(())
    })?;
    Ok(summaries)
}

fn require_binding(
    registry: &SourceDriverValidation<'_>,
    binding: &SourceBinding,
    preparation: Option<&NamedPreparedSource>,
) -> Result<()> {
    registry.validate_retained(RetainedSourceArtifact::Binding(binding))?;
    if let Some(source) = preparation {
        registry.validate_retained(RetainedSourceArtifact::Materialization { binding, source })?;
    }
    Ok(())
}

pub(crate) fn validate_retained_bindings(
    registry: &SourceDriverRegistryReader,
    bindings: &[VersionedSourceBinding],
    recipes: Option<&[NamedPreparedSource]>,
) -> Result<()> {
    registry.with_validation(|validation| {
        for (i, binding) in bindings.iter().enumerate() {
            require_binding(validation, &binding.binding, recipes.map(|set| &set[i]))?;
        }
        Ok(())
    })
}

/// Select exactly the required bindings (None) or the named subset (Some).
/// Startup can veto a binding for an incompatible retained cleanup recipe.
/// A positive diagnostic never replaces live registration and validation.
pub(crate) fn select_in(
    connection: &Connection,
    sandbox: &str,
    names: Option<&[SourceName]>,
    limit: SourceSetLimit,
    registry: &SourceDriverRegistryReader,
) -> Result<Vec<VersionedSourceBinding>> {
    let selected = select_inputs_in(connection, sandbox, names, limit)?;
    validate_retained_bindings(registry, &selected, None)?;
    Ok(selected)
}

pub(crate) fn select_inputs_in(
    connection: &Connection,
    sandbox: &str,
    names: Option<&[SourceName]>,
    limit: SourceSetLimit,
) -> Result<Vec<VersionedSourceBinding>> {
    let requested = if let Some(names) = names {
        limit.admit(names.len())?;
        let mut set = BTreeSet::new();
        for name in names {
            name.validate()?;
            if !set.insert(name.as_str()) {
                return Err(Error::Conflict("duplicate selected SourceBinding name"));
            }
        }
        if set.is_empty() {
            return Err(Error::Config(
                "named source selection must be nonempty".into(),
            ));
        }
        Some(set)
    } else {
        None
    };
    // Decode the complete durable layout before admitting the selection.
    // An unselected row can still invalidate the layout.
    let mut selected = Vec::new();
    scan_bindings(connection, sandbox, |stored| {
        let include = match &requested {
            Some(names) => names.contains(stored.binding.name.as_str()),
            None => stored.binding.checkpoint_policy == CheckpointPolicy::Required,
        };
        if include {
            limit.admit(selected.len() + 1)?;
            if stored.compatibility == SourceBindingCompatibility::RecoveryRequired {
                return Err(Error::Denied("SourceBinding requires owner recovery"));
            }
            selected.push(stored.into_versioned());
        }
        Ok(())
    })?;
    if requested
        .as_ref()
        .is_some_and(|names| names.len() != selected.len())
    {
        return Err(Error::Denied("selected SourceBinding is unavailable"));
    }
    Ok(selected)
}

/// Complete-set admission before any driver work or publication.
pub(crate) fn validate_set(
    limit: SourceSetLimit,
    registry: &SourceDriverRegistry,
    bindings: &[SourceBinding],
) -> Result<()> {
    limit.admit(bindings.len())?;
    if bindings.is_empty() {
        return Ok(());
    }
    validate_binding_definitions(&registry.reader()?, bindings)
}

fn validate_binding_definitions(
    registry: &SourceDriverRegistryReader,
    bindings: &[SourceBinding],
) -> Result<()> {
    let mut names = BTreeSet::new();
    registry.with_validation(|validation| {
        for binding in bindings {
            binding.validate()?;
            if !names.insert(binding.name.as_str()) {
                return Err(Error::Conflict("duplicate SourceBinding name"));
            }
            validation.validate_retained(RetainedSourceArtifact::Binding(binding))?;
        }
        Ok(())
    })
}

/// Borrows the exact admitted set and its live driver reader. No authority.
pub(crate) struct CheckedSourceBindings<'a> {
    bindings: &'a [SourceBinding],
    _registry: &'a SourceDriverRegistryReader,
}

impl<'a> CheckedSourceBindings<'a> {
    pub(crate) fn validate(
        limit: SourceSetLimit,
        registry: &'a SourceDriverRegistryReader,
        bindings: &'a [SourceBinding],
    ) -> Result<Self> {
        limit.admit(bindings.len())?;
        validate_binding_definitions(registry, bindings)?;
        Ok(Self {
            bindings,
            _registry: registry,
        })
    }

    pub(super) fn bindings(&self) -> &'a [SourceBinding] {
        self.bindings
    }
}

/// Called only inside the initial Sandbox publication transaction, after
/// complete-set admission. No external effect or source grant is implied.
pub(super) fn insert(
    connection: &Connection,
    sandbox: &str,
    bindings: &[SourceBinding],
) -> Result<()> {
    insert_at_revision(connection, sandbox, bindings, 1)
}

fn insert_at_revision(
    connection: &Connection,
    sandbox: &str,
    bindings: &[SourceBinding],
    revision: u64,
) -> Result<()> {
    if bindings.is_empty() {
        return Ok(());
    }
    let mut insert = db(connection.prepare(
        "INSERT INTO sandbox_source_bindings_current(
             sandbox_id,source_name,driver_key,binding_schema,source_ref,materialization,
             access,checkpoint_policy,binding_rev,compatibility
         ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'compatible')",
    ))?;
    for binding in bindings {
        let driver = serde_json::to_string(&binding.driver)
            .map_err(|_| Error::Storage("cannot encode SourceDriver key"))?;
        let access = match binding.access {
            SourceAccess::ReadOnly => "ro",
            SourceAccess::ReadWrite => "rw",
        };
        let policy = match binding.checkpoint_policy {
            CheckpointPolicy::Required => "required",
            CheckpointPolicy::Ephemeral => "ephemeral",
        };
        db(insert.execute(params![
            sandbox,
            binding.name.as_str(),
            driver,
            binding.binding_schema,
            binding.source_ref,
            binding.materialization,
            access,
            policy,
            revision,
        ]))?;
    }
    Ok(())
}

fn next_source_rev(rev: u64) -> Result<u64> {
    rev.checked_add(1)
        .filter(|rev| *rev <= i64::MAX as u64)
        .ok_or(Error::Limit("Sandbox revision exhausted"))
}

fn remove_binding_in(
    tx: &rusqlite::Transaction<'_>,
    sandbox: &str,
    name: &SourceName,
    binding_rev: u64,
) -> Result<()> {
    if db(tx.execute(
        "DELETE FROM sandbox_source_bindings_current WHERE sandbox_id=?1 AND source_name=?2 AND binding_rev=?3",
        params![sandbox, name.as_str(), binding_rev],
    ))? != 1 {
        return Err(Error::Conflict("source binding changed during mutation"));
    }
    Ok(())
}

// One caller/request namespace for all three forms of sources.set. The
// construction receipt owns incoming materializations; a removal intent
// points to the original release event, never to a new cleanup recipe.
struct Setter {
    creator: String,
    attachment: Option<crate::construction_receipt::ConstructionPreparation>,
    removal_id: String,
    removal: Option<Removal>,
}

struct Removal {
    sandbox: String,
    name: String,
    rev: u64,
    release: String,
}

impl Removal {
    fn matches(&self, sandbox: &str, name: &SourceName, rev: u64) -> bool {
        self.sandbox == sandbox && self.name == name.as_str() && self.rev == rev
    }
}

fn setter_in(c: &Connection, actor: &PrincipalId, request_id: &str) -> Result<Setter> {
    use crate::construction_receipt::{lookup_in, ConstructionOperation};
    use rusqlite::OptionalExtension;

    crate::label(request_id, 256)?;
    let creator = crate::user_for_principal(c, actor)?
        .ok_or(Error::Denied("source setter caller unavailable"))?;
    let attachment = lookup_in(
        c,
        ConstructionOperation::SandboxSourceAttach,
        &creator,
        request_id,
    )?;
    let removal_id = durability::request_event_id(
        "sbx-remove",
        b"aw-sandbox-source-removal-v1\0",
        &creator,
        request_id,
    )?;
    let removal = db(c
        .query_row(
            "SELECT CASE WHEN entity_type='sandbox' AND kind='sandbox.source.release.prepared'
                      THEN entity_id END, json_extract(payload_json,'$.source_name'),
                json_extract(payload_json,'$.rev'), json_extract(payload_json,'$.release_event')
         FROM commit_log WHERE event_id=?1",
            [&removal_id],
            |row| {
                Ok(Removal {
                    sandbox: row.get(0)?,
                    name: row.get(1)?,
                    rev: row.get(2)?,
                    release: row.get(3)?,
                })
            },
        )
        .optional())?;
    Ok(Setter {
        creator,
        attachment,
        removal_id,
        removal,
    })
}

// One binding mutation linearization point and changed fact. A proven
// physical release additionally names its original descriptor's fact ID.
enum SourceChange<'a> {
    Metadata,
    Released {
        event_id: &'a str,
        held_source_boundary: bool,
    },
    Attached {
        event_id: &'a str,
        prepare_id: &'a str,
        replaced_materialization: Option<&'a str>,
    },
}

fn publish_source_change_in(
    tx: &rusqlite::Transaction<'_>,
    actor: &PrincipalId,
    sandbox: &str,
    name: &SourceName,
    expected_rev: u64,
    change: SourceChange<'_>,
) -> Result<()> {
    let next_rev = next_source_rev(expected_rev)?;
    if db(tx.execute(
        "UPDATE sandboxes_current SET rev=?1,updated_at=?2
         WHERE sandbox_id=?3 AND lifecycle='open' AND rev=?4",
        params![next_rev, now(), sandbox, expected_rev],
    ))? != 1
    {
        return Err(Error::Conflict(
            "Sandbox revision changed during source mutation",
        ));
    }
    let mut payload = serde_json::json!({
        "sync_scope":"local","aspect":"sources","source_name":name.as_str(),"rev":next_rev,
    });
    let transaction = durability::tx_id()?;
    let event_id = match change {
        SourceChange::Metadata => None,
        SourceChange::Released {
            event_id,
            held_source_boundary,
        } => {
            payload["released"] = true.into();
            if held_source_boundary {
                payload["held_source_boundary"] = true.into();
            }
            Some(event_id)
        }
        SourceChange::Attached {
            event_id,
            prepare_id,
            replaced_materialization,
        } => {
            payload["materialization_prepare_id"] = prepare_id.into();
            if let Some(released) = replaced_materialization {
                payload["replaced_materialization"] = released.into();
            }
            Some(event_id)
        }
    };
    if let Some(event_id) = event_id {
        durability::commit_event_position_with_id(
            tx,
            event_id,
            &transaction,
            "sandbox.sources.changed",
            "sandbox",
            sandbox,
            Some(actor),
            payload,
        )?;
    } else {
        durability::commit_event(
            tx,
            &transaction,
            "sandbox.sources.changed",
            "sandbox",
            sandbox,
            Some(actor),
            payload,
        )?;
    }
    super::emit_sources_changed(tx, sandbox, actor, next_rev)
}

impl SessionStore {
    /// Trusted host publication of an already-materialized binding change.
    /// The caller independently authorizes old/new source metadata and
    /// layout, verifies the actual driver materialization, and holds that
    /// authority through this commit. This method does not detach, delete,
    /// materialize, remount or perform any other external effect.
    ///
    /// The complete old layout and incoming source are fenced in the one
    /// immediate transaction. No durable lease/receipt is needed for a
    /// metadata-only mutation. Effects requiring external work must use
    /// their original Prepared custody before publishing.
    pub fn sandbox_sources_set(
        &self,
        actor: &PrincipalId,
        sandbox_ref: &str,
        name: &SourceName,
        binding: Option<&SourceBinding>,
        expected_rev: u64,
    ) -> Result<super::SandboxSnapshot> {
        self.set_sources(
            actor,
            sandbox_ref,
            name,
            binding,
            expected_rev,
            None::<fn(&super::SandboxSnapshot, &VersionedSourceBinding) -> Result<()>>,
        )
    }

    /// Trusted metadata-only realization of sources.set(name, null) for
    /// the last binding. The existing layout must already be independently
    /// approved as isolated and source-free, with no retained Agent binding.
    /// The verifier returns live physical/provider authority held through
    /// commit. It may observe but must not mutate or reenter the Store.
    /// Effectful removal still requires the original Prepared custody.
    pub fn sandbox_sources_detach_final<F>(
        &self,
        actor: &PrincipalId,
        sandbox_ref: &str,
        name: &SourceName,
        expected_rev: u64,
        verify: impl FnOnce(&super::SandboxSnapshot, &VersionedSourceBinding) -> Result<F>,
    ) -> Result<super::SandboxSnapshot> {
        self.set_sources(actor, sandbox_ref, name, None, expected_rev, Some(verify))
    }

    fn set_sources<F>(
        &self,
        actor: &PrincipalId,
        sandbox_ref: &str,
        name: &SourceName,
        binding: Option<&SourceBinding>,
        expected_rev: u64,
        verify_final: Option<
            impl FnOnce(&super::SandboxSnapshot, &VersionedSourceBinding) -> Result<F>,
        >,
    ) -> Result<super::SandboxSnapshot> {
        if self.inner.mode != StoreMode::OwnerLock {
            return Err(Error::Denied(
                "source binding mutation requires the exclusive Store owner",
            ));
        }
        name.validate()?;
        if let Some(binding) = binding {
            binding.validate()?;
            if &binding.name != name {
                return Err(Error::Conflict(
                    "source binding name differs from selection",
                ));
            }
        }
        let key = super::parse_sandbox_ref(sandbox_ref)?;
        let sandbox = key.canonical();
        let final_fence;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        super::authorize_project(&tx, actor, &key.project, true)?;
        let current = super::snapshot_row(&tx, &sandbox)?;
        if current.rev != expected_rev || current.lifecycle != super::SandboxLifecycle::Open {
            return Err(Error::Conflict("Sandbox revision or lifecycle changed"));
        }
        let bindings = bindings_in(&tx, &sandbox)?;
        let old = bindings.iter().find(|stored| &stored.binding.name == name);
        if verify_final.is_some() && (bindings.len() > 1 || (!bindings.is_empty() && old.is_none()))
        {
            return Err(Error::Conflict(
                "final detach requires the exact sole source",
            ));
        }
        if old.map(|stored| &stored.binding) == binding {
            return super::snapshot_with_sources(&tx, &sandbox);
        }
        require_no_retained_children_in(&tx, &sandbox)?;
        if current.parent_sandbox_ref.is_some()
            || crate::construction_receipt::original_materializations_in(&tx, &sandbox)?.is_some()
            || attachment::has_attachment_in(&tx, &sandbox)?
        {
            return Err(Error::Conflict(
                "managed Sandbox source changes require effectful structural custody",
            ));
        }
        let first = bindings.is_empty();
        let count = bindings.len() - usize::from(old.is_some()) + usize::from(binding.is_some());
        if count == 0 && verify_final.is_none() {
            // Never turn a protected source layout into an ambient root
            // merely by deleting the last binding row.
            return Err(Error::Conflict(
                "final source removal requires a verified source-free layout",
            ));
        }
        if binding.is_some() {
            self.source_set_limit().admit(count)?;
        }
        // All existing revisions are minted from the Sandbox revision.
        // Refuse inconsistent state instead of reusing an old grant pin.
        if bindings
            .iter()
            .any(|stored| stored.binding_rev > current.rev)
        {
            return Err(Error::Storage(
                "source binding revision exceeds Sandbox revision",
            ));
        }
        let next_rev = next_source_rev(current.rev)?;

        // First/last source transitions cannot reinterpret an existing
        // Agent's ambient layout or another known open layout. Physical
        // aliases and cross-Store isolation remain the host's responsibility.
        let not_isolated = || {
            Error::Conflict("source-bearing layout transition requires an unused isolated Sandbox")
        };
        if first {
            let (root, cwd) = current.layout_paths()?;
            super::require_no_retained_layout_in(&tx, root, cwd, None)?;
            super::require_unused_source_destination_in(&tx, root, cwd)?;
            if super::has_open_layout_in(&tx, root, cwd, Some(&sandbox))? {
                return Err(not_isolated());
            }
        } else {
            current.require_source_input_in(&tx)?;
        }
        let needs_unused = first || count == 0;
        let blocked: bool = db(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM agent_state_current
             WHERE sandbox_id=?1 AND (?2 OR admission<>'held'))",
            params![sandbox, needs_unused],
            |row| row.get(0),
        ))?;
        if blocked {
            return Err(if needs_unused {
                not_isolated()
            } else {
                Error::Conflict("source mutation requires held Agent admission")
            });
        }
        super::require_layout_quiescent_in(&tx, &current)?;
        SourceMutationSet::from_binding_refs(bindings.iter().map(|stored| &stored.binding))?
            .require_unleased_in(&tx)?;
        let registry = self.inner.source_drivers.reader()?;
        if let Some(old) = old {
            registry.validate_retained(RetainedSourceArtifact::Binding(&old.binding))?;
        }
        if let Some(binding) = binding {
            registry.validate_retained(RetainedSourceArtifact::Binding(binding))?;
            // Check the incoming source even at the exact hard set bound.
            // Both checks share the same write transaction, so no claim
            // can interleave between them or with the publication.
            SourceMutationSet::from_bindings(std::slice::from_ref(binding))?
                .require_unleased_in(&tx)?;
        }
        final_fence = if count == 0 {
            let old = old.ok_or(Error::Conflict("final source binding disappeared"))?;
            let verify = verify_final.ok_or(Error::Conflict(
                "source-free layout verification unavailable",
            ))?;
            Some(verify(
                &super::snapshot_with_sources(&tx, &sandbox)?,
                &VersionedSourceBinding {
                    binding: old.binding.clone(),
                    binding_rev: old.binding_rev,
                },
            )?)
        } else {
            None
        };
        if let Some(old) = old {
            remove_binding_in(&tx, &sandbox, name, old.binding_rev)?;
        }
        if let Some(binding) = binding {
            insert_at_revision(&tx, &sandbox, std::slice::from_ref(binding), next_rev)?;
        }
        publish_source_change_in(
            &tx,
            actor,
            &sandbox,
            name,
            expected_rev,
            SourceChange::Metadata,
        )?;
        let result = super::snapshot_with_sources(&tx, &sandbox)?;
        self.commit_and_wake(tx)?;
        drop(final_fence);
        Ok(result)
    }
}

/// Resolve all original retained bindings, not a checkpoint selection or a
/// current host limit. The closed row cannot be structurally mutated.
fn closed_retained_in(
    connection: &Connection,
    sandbox: &str,
) -> Result<(super::SandboxSnapshot, Vec<VersionedSourceBinding>)> {
    let (snapshot, bindings) = retained_in(connection, sandbox)?;
    if snapshot.lifecycle != super::SandboxLifecycle::Closed {
        return Err(Error::Conflict(
            "source retirement requires a closed Sandbox",
        ));
    }
    Ok((snapshot, bindings))
}

fn retained_in(
    connection: &Connection,
    sandbox: &str,
) -> Result<(super::SandboxSnapshot, Vec<VersionedSourceBinding>)> {
    let mut snapshot = super::snapshot_row(connection, sandbox)?;
    let mut bindings = Vec::new();
    scan_bindings(connection, sandbox, |stored| {
        let (summary, version) = stored.into_retained();
        snapshot.sources.push(summary);
        bindings.push(version);
        Ok(())
    })?;
    Ok((snapshot, bindings))
}

// A derived child can retain the parent's physical origin even after
// logical close. Its original cleanup must settle before that backing
// may be replaced or retired. Lineage remains independent of Agent ACL.
fn require_no_retained_children_in(c: &Connection, sandbox: &str) -> Result<()> {
    let retained: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sandboxes_current s
         JOIN sandbox_source_bindings_current b ON b.sandbox_id=s.sandbox_id
         WHERE s.parent_sandbox_id=?1)",
        [sandbox],
        |row| row.get(0),
    ))?;
    if retained {
        return Err(Error::Conflict(
            "Sandbox materialization is still required by a retained child",
        ));
    }
    Ok(())
}

fn require_unshared_materializations_in(
    c: &Connection,
    snapshot: &super::SandboxSnapshot,
) -> Result<()> {
    require_no_retained_children_in(c, &snapshot.canonical_ref)?;
    let (root, cwd) = snapshot.layout_paths()?;
    super::require_layout_session_releases_in(c, root, cwd, Some(&snapshot.canonical_ref))?;
    let sandbox = &snapshot.canonical_ref;
    let shared = || Error::Conflict("Sandbox materialization is still required by another Sandbox");
    if super::has_open_layout_in(c, root, cwd, Some(sandbox))? {
        return Err(shared());
    }
    // Lineage and exact materialization identity can overlap independent
    // of layout. Closed passive bindings are not second release owners.
    let has_managed_custody = |other: &str| -> Result<bool> {
        Ok(
            crate::construction_receipt::original_materializations_in(c, other)?.is_some()
                || attachment::has_attachment_in(c, other)?,
        )
    };
    let mut exact = db(c.prepare_cached(
        "SELECT s.sandbox_id,s.lifecycle
         FROM sandbox_source_bindings_current owned
         JOIN sandbox_source_bindings_current other
           ON other.driver_key=owned.driver_key AND other.source_ref=owned.source_ref
          AND other.materialization=owned.materialization
         JOIN sandboxes_current s ON s.sandbox_id=other.sandbox_id
         WHERE owned.sandbox_id=?1 AND other.sandbox_id<>?1
         UNION
         SELECT sandbox_id,lifecycle FROM sandboxes_current
         WHERE parent_sandbox_id=?1 AND lifecycle='open'",
    ))?;
    let mut rows = db(exact.query([sandbox]))?;
    while let Some(row) = db(rows.next())? {
        if db(row.get::<_, String>(1))? != "closed"
            || has_managed_custody(&db(row.get::<_, String>(0))?)?
        {
            return Err(shared());
        }
    }
    let mut closed = db(c.prepare_cached(
        "SELECT s.sandbox_id,s.tool_root,s.working_directory FROM sandboxes_current s
         WHERE s.sandbox_id<>?1 AND s.lifecycle='closed'
           AND EXISTS(SELECT 1 FROM sandbox_source_bindings_current b WHERE b.sandbox_id=s.sandbox_id)",
    ))?;
    let rows = db(closed.query([sandbox]))?;
    if super::any_layout_row(rows, root, cwd, |other, _, _| has_managed_custody(other))? {
        return Err(shared());
    }
    Ok(())
}

fn cleanup_id(sandbox: &str) -> String {
    format!(
        "{RETENTION_CLEANUP_PREFIX}{:x}",
        Sha256::digest(sandbox.as_bytes())
    )
}

pub(crate) fn check_retained_hazards_in(
    c: &Connection,
    driver: &DriverKey,
    hazards: &mut crate::source_barrier::RetainedHazards,
) -> Result<()> {
    let mut query = db(c.prepare(
        "SELECT sandbox_id,lifecycle FROM sandboxes_current s
         WHERE ((lifecycle='closed' AND ?1) OR (lifecycle='open' AND ?2))
           AND EXISTS(SELECT 1 FROM sandbox_source_bindings_current b WHERE b.sandbox_id=s.sandbox_id)",
    ))?;
    let mut rows = db(query.query(params![
        hazards.has(RETENTION_CLEANUP_PREFIX),
        hazards.has(SOURCE_RELEASE_PREFIX)
    ]))?;
    let independent = |bindings: &[VersionedSourceBinding]| {
        if bindings.iter().any(|b| &b.binding.driver == driver) {
            return Ok(None);
        }
        SourceMutationSet::from_binding_refs(bindings.iter().map(|b| &b.binding)).map(Some)
    };
    while let Some(row) = db(rows.next())? {
        let sandbox: String = db(row.get(0))?;
        if db(row.get::<_, String>(1))? == "closed" {
            hazards.check(c, &cleanup_id(&sandbox), || {
                let (_, bindings) = closed_retained_in(c, &sandbox)?;
                // Closed retention also covers metadata-only layouts.
                release::managed_preparations_in(c, &sandbox, &bindings)?;
                independent(&bindings)
            })?;
        } else {
            let (snapshot, bindings) = retained_in(c, &sandbox)?;
            if let Some(sources) = release::managed_preparations_in(c, &sandbox, &bindings)? {
                for source in sources {
                    let id = release::prepare_id(&sandbox, &source, snapshot.rev)?;
                    hazards.check(c, &id, || independent(&bindings))?;
                }
            }
        }
    }
    Ok(())
}

struct ClosedCleanupInputs {
    snapshot: super::SandboxSnapshot,
    bindings: Vec<VersionedSourceBinding>,
    custody: Option<ClosedCleanupCustody>,
}

#[derive(PartialEq, Eq)]
struct ClosedCleanupCustody {
    writer: crate::workspace_writer::WorkspaceWriterInfo,
    recipes: Option<Vec<NamedPreparedSource>>,
}

#[derive(PartialEq, Eq)]
struct ClosedMaterializationRead {
    writer: crate::workspace_writer::WorkspaceWriterInfo,
    snapshot: super::SandboxSnapshot,
    bindings: Vec<VersionedSourceBinding>,
    recipes: Vec<NamedPreparedSource>,
}

fn closed_cleanup_inputs_in(
    c: &Connection,
    caller: crate::SourceCaller<'_>,
    key: &super::SandboxKey,
    expected_rev: Option<u64>,
) -> Result<ClosedCleanupInputs> {
    let actor = caller.actor();
    super::authorize_project(c, actor, &key.project, false)?;
    let (snapshot, bindings) = closed_retained_in(c, &key.canonical())?;
    if let Some(expected) = expected_rev {
        if bindings.is_empty() {
            // An exact terminal replay is the original closed revision's
            // factual release, not an arbitrary source-free closed Sandbox.
            let released = expected.checked_add(1) == Some(snapshot.rev)
                && db(c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM commit_log
                     WHERE entity_type='sandbox' AND entity_id=?1
                       AND kind='sandbox.retention.released'
                       AND json_extract(payload_json,'$.rev')=?2)",
                    params![snapshot.canonical_ref, snapshot.rev],
                    |row| row.get::<_, bool>(0),
                ))?;
            if !released {
                return Err(Error::Conflict(
                    "no matching closed Sandbox retention release",
                ));
            }
        } else if snapshot.rev != expected {
            return Err(Error::Conflict("closed Sandbox revision changed"));
        }
    }
    let custody = if bindings.is_empty() {
        None
    } else {
        let writer = crate::workspace_writer::require_workspace_writer(c, &key.project.project)?;
        caller.check_writer(&snapshot.project_ref, writer.writer_epoch)?;
        super::require_close_quiescent_in(c, &snapshot, true)?;
        require_unshared_materializations_in(c, &snapshot)?;
        let recipes = release::managed_preparations_in(c, &snapshot.canonical_ref, &bindings)?;
        Some(ClosedCleanupCustody { writer, recipes })
    };
    Ok(ClosedCleanupInputs {
        snapshot,
        bindings,
        custody,
    })
}

impl SessionStore {
    /// Owner-private restore provenance for physical reconciliation. The
    /// trusted host independently authorizes source/provider metadata.
    /// This does not confer source access or authorize disposal; it works
    /// even after the source checkpoint has released its anchor rows.
    pub fn sandbox_restore_preparation(
        &self,
        actor: &PrincipalId,
        sandbox_ref: &str,
    ) -> Result<aw_agent_core::PreparedSourceSet> {
        let sources = self.sandbox_materialization_preparations(actor, sandbox_ref)?;
        let first = sources
            .first()
            .ok_or(Error::Conflict("no retained materializations"))?;
        let prepared = aw_agent_core::PreparedSourceSet {
            prepare_id: first.prepared.descriptor.prepare_id.clone(),
            operation: first.prepared.operation,
            sources,
        };
        // A heterogeneous retained layout has no single PreparedSourceSet.
        // Existing callers can use the per-binding descriptor view below.
        prepared.validate()?;
        Ok(prepared)
    }

    /// Exact owner-private descriptor per retained binding, in name order.
    /// Recheck the original authority and custody after driver validation.
    pub fn sandbox_materialization_preparations(
        &self,
        actor: &PrincipalId,
        sandbox_ref: &str,
    ) -> Result<Vec<NamedPreparedSource>> {
        let key = super::parse_sandbox_ref(sandbox_ref)?;
        let sandbox = key.canonical();
        let observe = |c: &Connection| {
            let writer =
                crate::resources::project::authorize_project_create(c, actor, &key.project)?;
            let snapshot = super::snapshot_row(c, &sandbox)?;
            if snapshot.lifecycle != super::SandboxLifecycle::Closed || !has_sources(c, &sandbox)? {
                return Err(Error::Denied(
                    "restore cleanup requires retained closed Sandbox",
                ));
            }
            let bindings = versioned_bindings_in(c, &sandbox)?;
            let recipes = release::retained_preparations_in(c, &sandbox, &bindings)?;
            Ok(ClosedMaterializationRead {
                writer,
                snapshot,
                bindings,
                recipes,
            })
        };
        let (scope, original) =
            self.read_agent_snapshot(|c| Ok((StoreScope::load(c)?, observe(c)?)))?;
        let registry = self.inner.source_drivers.reader()?;
        let validation =
            validate_retained_bindings(&registry, &original.bindings, Some(&original.recipes));
        self.read_agent_snapshot(|c| {
            if StoreScope::load(c)? != scope || observe(c)? != original {
                return Err(Error::Conflict(
                    "closed Sandbox provenance changed during validation",
                ));
            }
            Ok(())
        })?;
        validation?;
        Ok(original.recipes)
    }

    /// Trusted closed-Sandbox physical reconciliation. Independently
    /// authorize and inspect the exact original materializations and whole
    /// layout, preserving all other live backing dependencies. Success
    /// means proven release (including a prior release) AND a safe layout
    /// for reuse, not just missing driver metadata. The returned guard
    /// retains any external physical/provider fences through final commit.
    /// Never infer authority from the closed row or remove shared backing.
    pub fn sandbox_reconcile_closed_sources<F>(
        &self,
        actor: &PrincipalId,
        sandbox_ref: &str,
        reconcile: impl FnOnce(&super::SandboxSnapshot, &[VersionedSourceBinding]) -> Result<F>,
    ) -> Result<super::SandboxSnapshot> {
        self.reconcile_closed_sources_with(
            actor.into(),
            sandbox_ref,
            None,
            |_, _| Ok(()),
            |snapshot, bindings, _| reconcile(snapshot, bindings),
        )
    }

    /// Read-only whole-layout authorization before the original cleanup
    /// claim. Revalidate exact bindings and current writer authority before
    /// claiming any effect; hold the independent guard through settlement.
    /// The optional revision pins fresh cleanup and exact terminal replay.
    pub fn sandbox_reconcile_closed_sources_fenced<'p, F>(
        &self,
        actor: impl Into<crate::SourceCaller<'p>>,
        sandbox_ref: &str,
        expected_rev: Option<u64>,
        authorize: impl FnOnce(&super::SandboxSnapshot, &[VersionedSourceBinding]) -> Result<F>,
        reconcile: impl FnOnce(&super::SandboxSnapshot, &[VersionedSourceBinding], &F) -> Result<()>,
    ) -> Result<super::SandboxSnapshot> {
        self.reconcile_closed_sources_with(
            actor.into(),
            sandbox_ref,
            expected_rev,
            authorize,
            reconcile,
        )
    }

    fn reconcile_closed_sources_with<F, G>(
        &self,
        caller: crate::SourceCaller<'_>,
        sandbox_ref: &str,
        expected_rev: Option<u64>,
        authorize: impl FnOnce(&super::SandboxSnapshot, &[VersionedSourceBinding]) -> Result<F>,
        reconcile: impl FnOnce(&super::SandboxSnapshot, &[VersionedSourceBinding], &F) -> Result<G>,
    ) -> Result<super::SandboxSnapshot> {
        let actor = caller.actor();
        if self.inner.mode != StoreMode::OwnerLock {
            return Err(Error::Denied(
                "Sandbox retention cleanup requires the exclusive Store owner",
            ));
        }
        let key = super::parse_sandbox_ref(sandbox_ref)?;
        let sandbox = key.canonical();
        if sandbox != sandbox_ref {
            return Err(Error::Denied(
                "retention cleanup requires exact canonical Sandbox",
            ));
        }
        let prepare_id = cleanup_id(&sandbox);
        let (
            ClosedCleanupInputs {
                snapshot: original,
                bindings,
                custody,
            },
            store_scope,
        ) = self.read_agent_snapshot(|c| {
            Ok((
                closed_cleanup_inputs_in(c, caller, &key, expected_rev)?,
                StoreScope::load(c)?,
            ))
        })?;
        let Some(custody) = custody else {
            return Ok(original);
        };
        validate_retained_bindings(
            &self.inner.source_drivers.reader()?,
            &bindings,
            custody.recipes.as_deref(),
        )?;
        let next_rev = original
            .rev
            .checked_add(1)
            .filter(|r| *r <= i64::MAX as u64)
            .ok_or(Error::Limit("Sandbox revision exhausted"))?;
        let authority = authorize(&original, &bindings)?;
        // Pin the validated definitions through the claim, not physical work.
        let registry = self.inner.source_drivers.reader()?;
        validate_retained_bindings(&registry, &bindings, custody.recipes.as_deref())?;
        let set = SourceMutationSet::from_binding_refs(bindings.iter().map(|b| &b.binding))?;
        let barrier = {
            let mut connection = self.connection()?;
            let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
            if StoreScope::load(&tx)? != store_scope {
                return Err(Error::Conflict(
                    "Store generation changed before closed Sandbox cleanup",
                ));
            }
            let current = closed_cleanup_inputs_in(&tx, caller, &key, expected_rev)?;
            let Some(current_custody) = current.custody else {
                return Ok(current.snapshot);
            };
            if current.snapshot != original
                || current.bindings != bindings
                || current_custody != custody
            {
                return Err(Error::Conflict("closed Sandbox changed before cleanup"));
            }
            let barrier = self.reconcile_retained_sources_in(&tx, &set, &prepare_id)?;
            db(tx.commit())?;
            barrier
        };
        drop(registry);
        let fence = match reconcile(&original, &bindings, &authority) {
            Ok(fence) => fence,
            Err(error) => {
                barrier.settle(crate::SourceMutationOutcome::Unknown)?;
                return Err(error);
            }
        };
        let finish = (|| {
            let mut connection = self.connection()?;
            let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
            barrier.require_preparation_in(&tx, &prepare_id)?;
            let (current, retained) = closed_retained_in(&tx, &sandbox)?;
            if current != original || retained != bindings {
                return Err(Error::Conflict("closed Sandbox retention changed"));
            }
            super::require_close_quiescent_in(&tx, &current, true)?;
            require_unshared_materializations_in(&tx, &current)?;
            // Factual release, not a new grant or effect. Retain the
            // historical closed Sandbox/Agent identities and replay facts.
            if db(tx.execute(
                "DELETE FROM sandbox_source_bindings_current WHERE sandbox_id=?1",
                [&sandbox],
            ))? != bindings.len()
            {
                return Err(Error::Conflict("closed Sandbox source set changed"));
            }
            if db(tx.execute(
                "UPDATE sandboxes_current SET rev=?1,updated_at=?2
                 WHERE sandbox_id=?3 AND lifecycle='closed' AND rev=?4",
                params![next_rev, now(), sandbox, original.rev],
            ))? != 1
            {
                return Err(Error::Conflict("closed Sandbox revision changed"));
            }
            durability::commit_event(
                &tx,
                &durability::tx_id()?,
                "sandbox.retention.released",
                "sandbox",
                &sandbox,
                Some(actor),
                serde_json::json!({"sync_scope":"local","aspect":"sources","rev":next_rev}),
            )?;
            super::emit_sources_changed(&tx, &sandbox, actor, next_rev)?;
            barrier.settle_in(&tx, crate::SourceMutationOutcome::Settled)?;
            let result = super::snapshot_with_sources(&tx, &sandbox)?;
            self.commit_and_wake(tx)?;
            Ok(result)
        })();
        if finish.is_err() {
            barrier.settle(crate::SourceMutationOutcome::Unknown)?;
        }
        // Keep the independent provider/physical fence through publication.
        drop(fence);
        drop(authority);
        finish
    }
}

/// Visit exact retained bindings and managed recovery recipes.
/// Closed retained rows count too. Do not require a current implementation.
pub(crate) fn visit_driver_artifacts(
    connection: &Connection,
    driver: &DriverKey,
    mut visit: impl FnMut(aw_agent_core::RetainedSourceArtifact<'_>) -> Result<()>,
) -> Result<()> {
    let driver_key = crate::json(driver)?;
    let mut query = db(connection.prepare(
        "SELECT DISTINCT sandbox_id FROM sandbox_source_bindings_current WHERE driver_key=?1 ORDER BY sandbox_id",
    ))?;
    let mut rows = db(query.query([&driver_key]))?;
    while let Some(row) = db(rows.next())? {
        let sandbox: String = db(row.get(0))?;
        let bindings = versioned_bindings_in(connection, &sandbox)?;
        for binding in &bindings {
            if &binding.binding.driver == driver {
                visit(RetainedSourceArtifact::Binding(&binding.binding))?;
            }
        }
        // Only genuinely managed layouts have release recipes. Ambiguous
        // or inconsistent managed custody is an error, never no dependency.
        if let Some(preparations) =
            release::managed_preparations_in(connection, &sandbox, &bindings)?
        {
            for (binding, source) in bindings.iter().zip(&preparations) {
                if &source.prepared.descriptor.driver == driver {
                    visit(RetainedSourceArtifact::Materialization {
                        binding: &binding.binding,
                        source,
                    })?;
                }
            }
        }
    }
    Ok(())
}

/// Reconcile compatibility, not source state. No driver effect is executed.
/// A compatible registration is not authority to materialize or execute.
pub(crate) fn revalidate_in(
    tx: &Connection,
    registry: &SourceDriverValidation<'_>,
    exclusive_owner_recovery: bool,
) -> Result<()> {
    let any: bool = db(tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sandbox_source_bindings_current)",
        [],
        |row| row.get(0),
    ))?;
    if !any {
        return Ok(());
    }
    // Persisted open admission is intent, never live source authority.
    // Only an explicit current source execution owner can use it. Keep
    // exact layout and original unresolved-effect recovery requirements;
    // direct/staged paths remain quiescent-only.
    let mut query = db(tx.prepare(
        "SELECT a.session_id,a.branch_id,a.admission,b.active_run
         FROM agent_state_current a
         JOIN branches b ON b.session_id=a.session_id AND b.id=a.branch_id
         WHERE EXISTS(SELECT 1 FROM sandbox_source_bindings_current s
                      WHERE s.sandbox_id=a.sandbox_id)",
    ))?;
    let mut rows = db(query.query([]))?;
    while let Some(row) = db(rows.next())? {
        let session: String = db(row.get(0))?;
        let branch: String = db(row.get(1))?;
        let admission: String = db(row.get(2))?;
        let active_run: Option<String> = db(row.get(3))?;
        if !matches!(admission.as_str(), "held" | "open") {
            return Err(Error::Denied("invalid source-bearing Agent admission"));
        }
        let (project, layout, sandbox, _, lifecycle) =
            super::agent_project_and_layout(tx, &session, &branch)?;
        let sandbox = super::snapshot_row(
            tx,
            &sandbox.ok_or(Error::Storage("source-bearing Agent lost its Sandbox"))?,
        )?;
        if sandbox.project_ref != project.canonical()
            || sandbox.layout_digest != layout.digest
            || sandbox.working_directory.to_str() != Some(layout.working_directory.as_str())
            || sandbox.tool_root.to_str() != Some(layout.tool_root.as_str())
            || (lifecycle != "closed" && sandbox.lifecycle != super::SandboxLifecycle::Open)
        {
            return Err(Error::Conflict(
                "persisted source-bearing Agent Sandbox layout changed",
            ));
        }
        let unresolved: bool = db(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM hazards WHERE session_id=?1 AND state<>'settled')
                 OR EXISTS(SELECT 1 FROM runs WHERE session_id=?1 AND status='running')",
            [&session],
            |row| row.get(0),
        ))?;
        if unresolved || active_run.is_some() {
            if !exclusive_owner_recovery {
                return Err(Error::Denied(
                    "source-bearing Agent has unresolved execution",
                ));
            }
            super::effects::journal::require_owner_recovery_in(
                tx,
                &session,
                &branch,
                active_run.as_deref(),
            )?;
        }
    }
    drop(rows);
    drop(query);
    {
        // One bounded Sandbox at a time; no global materialization/descriptor allocation.
        let mut query = db(tx.prepare(
            "SELECT s.sandbox_id FROM sandboxes_current s
             WHERE EXISTS(
                 SELECT 1 FROM sandbox_source_bindings_current b WHERE b.sandbox_id=s.sandbox_id
             ) ORDER BY s.sandbox_id",
        ))?;
        let mut rows = db(query.query([]))?;
        while let Some(row) = db(rows.next())? {
            let sandbox: String = db(row.get(0))?;
            let mut bindings = Vec::new();
            let mut statuses = Vec::new();
            scan_bindings(tx, &sandbox, |stored| {
                let (binding, status) = stored.into_versioned_with_status();
                bindings.push(binding);
                statuses.push(status);
                Ok(())
            })?;
            let recipes = release::managed_preparations_in(tx, &sandbox, &bindings)?;
            for (i, (stored, previous)) in bindings.iter().zip(statuses).enumerate() {
                let next = compatibility(require_binding(
                    registry,
                    &stored.binding,
                    recipes.as_ref().map(|set| &set[i]),
                ))?;
                if next != previous {
                    db(tx.execute(
                        "UPDATE sandbox_source_bindings_current SET compatibility=?1
                         WHERE sandbox_id=?2 AND source_name=?3",
                        params![next.as_str(), sandbox, stored.binding.name.as_str()],
                    ))?;
                }
            }
        }
    }
    Ok(())
}
