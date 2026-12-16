//! DL-200 logical Sandbox owner.
//!
//! A Sandbox owns durable Project-scoped mutable execution identity, layout
//! and named SourceBindings. It does not own Process lifetime, Vault
//! credentials, mount/network/device policy, or Agent ACLs.

use crate::{
    db, durability, id, now,
    resources::project::{
        authorize_project, authorize_project_user, parse_project_ref, ProjectRef as ProjectKey,
    },
    session_in, user_for_principal, Error, PrincipalId, Result, SessionBinding, SessionStore,
};
use aw_agent_core::{SourceBinding, SourceDriverRegistry, SourceSetLimit};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

const MAX_SANDBOX_LIST: usize = 256;

mod effects;
pub(crate) use effects::journal::EFFECT_PREFIX as JOURNALED_SOURCE_EFFECT_PREFIX;
pub(crate) use effects::journal::{
    history_disclosure_manifests, independent_effect_mutation_in, require_released_in,
};
pub(crate) use effects::SandboxEffectUse;
pub use effects::{
    NativeTurnReconciliation, PreparedSandboxEffect, SandboxEffectAuthority, SandboxEffectLaunch,
    SandboxEffectLease, SandboxEffectOrigin, SandboxEffectOutcome, SandboxEffectPlan,
    SandboxEffectRequest, SandboxGraphNodeRecovery, SandboxToolRecovery,
    SandboxToolRecoverySelection, SandboxToolTerminalRef, SourceTurnReconciliation,
};
pub(crate) mod construction;
pub use construction::{
    InspectedSandboxCreate, PreparedSandboxCreate, SandboxCreateFrom, SandboxCreateSources,
    SandboxRecoverySelection,
};
pub(crate) mod execution;
pub use execution::SandboxExecution;
mod grants;
pub(crate) use grants::open_binding_in;
pub use grants::{
    EffectiveSourceBinding, SandboxGrantObservation, SandboxGrantPolicy, SandboxGrantStatus,
    SandboxPolicyEvidence, SandboxSourceGrant,
};
pub(crate) mod source_bindings;
pub use source_bindings::{
    InspectedSandboxAttachment, PreparedSandboxAttachment, SandboxAttachment,
    SandboxMaterializationRequest, SandboxReleaseIntent, SandboxSourceRelease,
};
pub use source_bindings::{SourceBindingCompatibility, SourceBindingSummary};
pub(crate) use source_bindings::{RETENTION_CLEANUP_PREFIX, SOURCE_RELEASE_PREFIX};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SandboxLifecycle {
    Open,
    Closed,
}

impl SandboxLifecycle {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "open" => Ok(Self::Open),
            "closed" => Ok(Self::Closed),
            _ => Err(Error::Storage("invalid authoritative Sandbox lifecycle")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SandboxSnapshot {
    pub canonical_ref: String,
    pub project_ref: String,
    pub rev: u64,
    pub lifecycle: SandboxLifecycle,
    pub parent_sandbox_ref: Option<String>,
    pub working_directory: PathBuf,
    pub tool_root: PathBuf,
    pub layout_digest: String,
    #[serde(default)]
    pub sources: Vec<SourceBindingSummary>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SandboxKey {
    project: ProjectKey,
    sandbox: String,
}

impl SandboxKey {
    fn canonical(&self) -> String {
        format!("{}/s:{}", self.project.canonical(), self.sandbox)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Layout {
    working_directory: String,
    tool_root: String,
    digest: String,
}

fn parse_sandbox_ref(value: &str) -> Result<SandboxKey> {
    let Some((project, sandbox)) = value.rsplit_once("/s:") else {
        return Err(Error::Denied("Sandbox ref must be canonical"));
    };
    let project = parse_project_ref(project)?;
    crate::validate_agent_handle_component(sandbox)?;
    Ok(SandboxKey {
        project,
        sandbox: sandbox.to_owned(),
    })
}

/// Exact metadata visibility first. Resolve the Domain and Workspace
/// placement only for a visible Sandbox, without reading its layout or sources.
pub(crate) fn event_location(
    c: &Connection,
    actor: &PrincipalId,
    reference: &aw_control::SandboxRef,
) -> Result<Option<(String, String)>> {
    let project = parse_project_ref(reference.project_ref())?;
    match authorize_project(c, actor, &project, false) {
        Err(Error::Denied(_)) => return Ok(None),
        result => result?,
    }
    db(c.query_row(
        "SELECT d.authority_store_id,s.project_handle FROM sandboxes_current s
         JOIN domains d ON d.domain_id=s.domain_handle WHERE s.sandbox_id=?1",
        [reference.as_str()],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional())
}

pub(crate) fn require_metadata_project_ref(project: &str, sandbox: Option<&str>) -> Result<()> {
    let key = parse_project_ref(project)?;
    if key.canonical() != project {
        return Err(Error::Denied("source metadata requires canonical Project"));
    }
    if let Some(reference) = sandbox {
        let sandbox = parse_sandbox_ref(reference)?;
        if sandbox.project != key || sandbox.canonical() != reference {
            return Err(Error::Denied(
                "source metadata requires exact Project Sandbox",
            ));
        }
    }
    Ok(())
}

fn layout(binding: &SessionBinding) -> Result<Layout> {
    crate::validate_binding(binding)?;
    let working_directory = binding
        .working_directory
        .to_str()
        .ok_or(Error::Config(
            "Sandbox working directory must be UTF-8".into(),
        ))?
        .to_owned();
    let tool_root = binding
        .tool_root
        .to_str()
        .ok_or(Error::Config("Sandbox tool root must be UTF-8".into()))?
        .to_owned();
    Ok(Layout {
        digest: layout_digest(&working_directory, &tool_root),
        working_directory,
        tool_root,
    })
}

fn layout_digest(working_directory: &str, tool_root: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"aw-sandbox-layout-v1\0");
    for value in [working_directory.as_bytes(), tool_root.as_bytes()] {
        hash.update((value.len() as u64).to_be_bytes());
        hash.update(value);
    }
    format!("{:x}", hash.finalize())
}

fn table_exists(connection: &Connection) -> Result<bool> {
    db(connection.query_row(
        "SELECT EXISTS(
             SELECT 1 FROM sqlite_master
             WHERE type='table' AND name='sandboxes_current'
         )",
        [],
        |row| row.get(0),
    ))
}

fn snapshot_row(connection: &Connection, canonical_ref: &str) -> Result<SandboxSnapshot> {
    let row: Option<(
        String,
        String,
        String,
        String,
        u64,
        String,
        Option<String>,
        String,
        String,
        String,
        i64,
        i64,
    )> = db(connection
        .query_row(
            "SELECT sandbox_id,domain_handle,identity_handle,project_handle,rev,lifecycle,
                    parent_sandbox_id,working_directory,tool_root,layout_digest,created_at,updated_at
             FROM sandboxes_current WHERE sandbox_id=?1",
            [canonical_ref],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                    row.get(10)?,
                    row.get(11)?,
                ))
            },
        )
        .optional())?;
    let row = row.ok_or(Error::Denied("Sandbox ref is unavailable or not permitted"))?;
    Ok(SandboxSnapshot {
        canonical_ref: row.0,
        project_ref: format!("/d:{}/i:{}/p:{}", row.1, row.2, row.3),
        rev: row.4,
        lifecycle: SandboxLifecycle::parse(&row.5)?,
        parent_sandbox_ref: row.6,
        working_directory: PathBuf::from(row.7),
        tool_root: PathBuf::from(row.8),
        layout_digest: row.9,
        sources: Vec::new(),
        created_at: row.10,
        updated_at: row.11,
    })
}

fn snapshot_with_sources(connection: &Connection, canonical_ref: &str) -> Result<SandboxSnapshot> {
    let mut snapshot = snapshot_row(connection, canonical_ref)?;
    if source_bindings::available(connection)? {
        snapshot.sources = source_bindings::summaries(connection, canonical_ref)?;
    }
    Ok(snapshot)
}

/// The public invalidation is independent of private binding and effect receipts.
fn emit_sources_changed<'a>(
    tx: &Transaction<'_>,
    sandbox: &str,
    origin: impl Into<crate::event_source::SystemOrigin<'a>>,
    rev: u64,
) -> Result<()> {
    crate::event_source::emit_changed(
        tx,
        sandbox,
        origin,
        &serde_json::json!({"aspect":"sources","rev":rev}),
    )
}

fn insert_sandbox(
    connection: &Connection,
    project: &ProjectKey,
    handle: &str,
    parent: Option<&str>,
    layout: &Layout,
    event_actor: Option<&PrincipalId>,
) -> Result<String> {
    crate::validate_agent_handle_component(handle)?;
    let key = SandboxKey {
        project: project.clone(),
        sandbox: handle.to_owned(),
    };
    let canonical = key.canonical();
    let created = now();
    db(connection.execute(
        "INSERT INTO sandboxes_current(
             sandbox_id,domain_handle,identity_handle,project_handle,sandbox_handle,
             parent_sandbox_id,working_directory,tool_root,layout_digest,
             rev,lifecycle,created_at,updated_at
         ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,1,'open',?10,?10)",
        params![
            canonical,
            project.domain,
            project.identity,
            project.project,
            handle,
            parent,
            layout.working_directory,
            layout.tool_root,
            layout.digest,
            created
        ],
    ))?;
    if let Some(actor) = event_actor {
        let tx = durability::tx_id()?;
        durability::commit_event(
            connection,
            &tx,
            "sandbox.created",
            "sandbox",
            &canonical,
            Some(actor),
            serde_json::json!({
                "sandbox_ref":canonical,
                "project_ref":project.canonical(),
                "parent_sandbox_ref":parent,
                "rev":1,
            }),
        )?;
    }
    Ok(canonical)
}

/// Closed source-bearing layouts retain their physical root reservation
/// until a separate, proven materialization retirement releases custody.
/// Match exact known paths across this Store; aliases and ancestor access
/// still belong to the independently authorized physical host policy.
fn require_no_retained_layout_in(
    connection: &Connection,
    tool_root: &str,
    working_directory: &str,
) -> Result<()> {
    if !source_bindings::available(connection)? {
        return Ok(());
    }
    crate::source_barrier::require_unleased_layout_in(connection, tool_root, working_directory)?;
    require_no_closed_retained_layout_in(connection, tool_root, working_directory)
}

fn require_no_closed_retained_layout_in(
    connection: &Connection,
    tool_root: &str,
    working_directory: &str,
) -> Result<()> {
    let blocked: bool = db(connection.query_row(
        "SELECT EXISTS(
             SELECT 1 FROM sandboxes_current s
             WHERE s.lifecycle='closed'
               AND (s.tool_root IN (?1,?2) OR s.working_directory IN (?1,?2))
               AND EXISTS(SELECT 1 FROM sandbox_source_bindings_current b
                          WHERE b.sandbox_id=s.sandbox_id)
         )",
        params![tool_root, working_directory],
        |row| row.get(0),
    ))?;
    if blocked {
        return Err(Error::Conflict(
            "Sandbox layout retains closed source custody",
        ));
    }
    Ok(())
}

/// Ambient Agent selection must not reinterpret a reserved layout, a
/// source-bearing layout or a held source-only empty layout, even across
/// Project identities. The last case survives removal of every binding.
fn require_ambient_layout_in(connection: &Connection, root: &str, cwd: &str) -> Result<()> {
    if !source_bindings::available(connection)? {
        return Ok(());
    }
    require_no_retained_layout_in(connection, root, cwd)?;
    let source_layout: bool = db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sandboxes_current s
         WHERE s.lifecycle='open' AND (s.tool_root IN (?1,?2) OR s.working_directory IN (?1,?2))
         AND (EXISTS(SELECT 1 FROM sandbox_source_bindings_current b WHERE b.sandbox_id=s.sandbox_id)
           OR EXISTS(SELECT 1 FROM commit_log l
              WHERE l.entity_type='sandbox' AND l.entity_id=s.sandbox_id
                AND l.kind='sandbox.sources.changed'
                AND json_type(l.payload_json,'$.held_source_boundary')='true')))",
        params![root, cwd], |row| row.get(0),
    ))?;
    if source_layout {
        return Err(Error::Denied(
            "source-bearing Agent Sandbox realization is unavailable",
        ));
    }
    Ok(())
}

/// Reject a known existing layout for an isolated construction. The
/// trusted driver/host still owns physical isolation (including aliases).
pub(crate) fn require_fresh_layout_in(
    connection: &Connection,
    project_ref: &str,
    binding: &SessionBinding,
) -> Result<()> {
    parse_project_ref(project_ref)?;
    let layout = layout(binding)?;
    require_no_retained_layout_in(connection, &layout.tool_root, &layout.working_directory)?;
    // An isolated restore may not silently share a known open root,
    // even through a different cwd or Project.
    let exists: bool = db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sandboxes_current
         WHERE lifecycle='open'
           AND (tool_root IN (?1,?2) OR working_directory IN (?1,?2)))",
        params![layout.tool_root, layout.working_directory],
        |row| row.get(0),
    ))?;
    if exists {
        return Err(Error::Conflict(
            "isolated construction requires a fresh Sandbox layout",
        ));
    }
    Ok(())
}

/// Constructor-owned fresh Sandbox identity. Only its publication owner can
/// mint this token; ordinary layout selection cannot attach source-bearing
/// state or reinterpret a fresh candidate as a shared Sandbox.
pub(crate) struct FreshSandbox {
    reference: String,
}

pub(crate) use source_bindings::validate_set as validate_source_bindings;

pub(crate) fn publish_fresh_in(
    tx: &Transaction<'_>,
    actor: &PrincipalId,
    canonical_ref: &str,
    binding: &SessionBinding,
    sources: &[SourceBinding],
    registry: &SourceDriverRegistry,
    limit: SourceSetLimit,
) -> Result<FreshSandbox> {
    publish_constructed_in(
        tx,
        actor,
        (canonical_ref, None),
        binding,
        sources,
        registry,
        limit,
    )
}

fn publish_constructed_in(
    tx: &Transaction<'_>,
    actor: &PrincipalId,
    candidate: (&str, Option<&str>),
    binding: &SessionBinding,
    sources: &[SourceBinding],
    registry: &SourceDriverRegistry,
    limit: SourceSetLimit,
) -> Result<FreshSandbox> {
    let (canonical_ref, parent) = candidate;
    source_bindings::validate_set(limit, registry, sources)?;
    let key = parse_sandbox_ref(canonical_ref)?;
    authorize_project(tx, actor, &key.project, true)?;
    let layout = layout(binding)?;
    require_no_retained_layout_in(tx, &layout.tool_root, &layout.working_directory)?;
    let reference = insert_sandbox(tx, &key.project, &key.sandbox, parent, &layout, Some(actor))?;
    source_bindings::insert(tx, &reference, sources)?;
    Ok(FreshSandbox { reference })
}

/// Attach only as part of the original Agent creation. Source-bearing
/// execution remains held until the grant/realization owner can admit it.
pub(crate) fn bind_fresh_initial_in(
    connection: &Connection,
    session: &str,
    branch: &str,
    fresh: &FreshSandbox,
) -> Result<()> {
    if connection.is_autocommit() {
        return Err(Error::Storage(
            "fresh Sandbox binding requires the construction transaction",
        ));
    }
    let (project, expected, current, rev, lifecycle) =
        agent_project_and_layout(connection, session, branch)?;
    let sandbox = snapshot_row(connection, &fresh.reference)?;
    let used: bool = db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM agent_state_current WHERE sandbox_id=?1)",
        [&fresh.reference],
        |row| row.get(0),
    ))?;
    if current.is_some()
        || rev != 1
        || lifecycle != "open"
        || used
        || sandbox.rev != 1
        || sandbox.lifecycle != SandboxLifecycle::Open
        || sandbox.project_ref != project.canonical()
        || sandbox.layout_digest != expected.digest
        || sandbox.working_directory.to_str() != Some(expected.working_directory.as_str())
        || sandbox.tool_root.to_str() != Some(expected.tool_root.as_str())
    {
        return Err(Error::Conflict(
            "fresh Sandbox differs from initial Agent layout",
        ));
    }
    let has_sources = source_bindings::has_sources(connection, &fresh.reference)?;
    let changed = db(connection.execute(
        "UPDATE agent_state_current SET sandbox_id=?1,admission=?2
         WHERE session_id=?3 AND branch_id=?4 AND sandbox_id IS NULL AND rev=1",
        params![
            fresh.reference,
            if has_sources { "held" } else { "open" },
            session,
            branch
        ],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict("fresh Sandbox initial binding changed"));
    }
    Ok(())
}

/// The backing Session must not bypass source-aware execution admission via
/// a legacy activation/branch/tool path. Until realization and grants are
/// installed, any source-bearing Agent in that Session is effect-inert.
pub(crate) fn require_execution_in(connection: &Connection, session: &str) -> Result<()> {
    let (root, cwd, blocked): (String, String, bool) = db(connection.query_row(
        "SELECT json_extract(r.binding_json,'$.tool_root'),json_extract(r.binding_json,'$.working_directory'),
         EXISTS(
             SELECT 1 FROM agent_state_current a
             JOIN sandboxes_current s ON s.sandbox_id=a.sandbox_id
             WHERE a.session_id=?1 AND (
                 EXISTS(SELECT 1 FROM sandbox_source_bindings_current b
                        WHERE b.sandbox_id=s.sandbox_id)
                 OR EXISTS(SELECT 1 FROM commit_log l
                     WHERE l.entity_type='sandbox' AND l.entity_id=s.sandbox_id
                       AND l.kind='sandbox.sources.changed'
                       AND json_type(l.payload_json,'$.held_source_boundary')='true')
                 OR (s.lifecycle='closed' AND EXISTS(
                     SELECT 1 FROM commit_log l
                     WHERE l.entity_type='sandbox' AND l.entity_id=s.sandbox_id
                       AND l.kind='sandbox.retention.released'
                 ))
             )
         ) OR EXISTS(
             SELECT 1 FROM sandboxes_current s
             WHERE (s.tool_root IN (json_extract(r.binding_json,'$.tool_root'),
                                    json_extract(r.binding_json,'$.working_directory'))
               OR s.working_directory IN (json_extract(r.binding_json,'$.tool_root'),
                                          json_extract(r.binding_json,'$.working_directory')))
               AND (EXISTS(SELECT 1 FROM sandbox_source_bindings_current b
                          WHERE b.sandbox_id=s.sandbox_id)
                    OR (s.lifecycle='open' AND EXISTS(SELECT 1 FROM commit_log l
                         WHERE l.entity_type='sandbox' AND l.entity_id=s.sandbox_id
                           AND l.kind='sandbox.sources.changed'
                           AND json_type(l.payload_json,'$.held_source_boundary')='true')))
         ) FROM sessions r WHERE r.id=?1",
        [session],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ))?;
    if blocked {
        return Err(Error::Denied(
            "source-bearing Agent Sandbox realization is unavailable",
        ));
    }
    crate::source_barrier::require_unleased_layout_in(connection, &root, &cwd)
}

/// Legacy runs/hazards still fence a source layout until every writer
/// participates in source custody. Include the whole backing Session of
/// every sharing Agent, as well as the exact legacy tool-root key.
pub(crate) fn require_layout_quiescent_in(
    connection: &Connection,
    sandbox: &str,
    root_key: &str,
) -> Result<()> {
    let blocked: bool = db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM runs WHERE root_key=?1 AND status='running')
         OR EXISTS(SELECT 1 FROM hazards WHERE root_key=?1 AND state<>'settled')
         OR EXISTS(
            SELECT 1 FROM agent_state_current a JOIN branches b ON b.session_id=a.session_id
            WHERE a.sandbox_id=?2 AND b.active_run IS NOT NULL
         )
         OR EXISTS(
            SELECT 1 FROM agent_state_current a JOIN runs r ON r.session_id=a.session_id
            WHERE a.sandbox_id=?2 AND r.status='running'
         )
         OR EXISTS(
            SELECT 1 FROM agent_state_current a JOIN hazards h ON h.session_id=a.session_id
            WHERE a.sandbox_id=?2 AND h.state<>'settled'
         )",
        params![root_key, sandbox],
        |row| row.get(0),
    ))?;
    if blocked {
        return Err(Error::Conflict(
            "Sandbox layout has active work or unresolved execution hazards",
        ));
    }
    Ok(())
}

/// Both logical closure and physical reconciliation use the original
/// Agent/run/hazard owners. Source claims are checked by the caller.
fn require_close_quiescent_in(
    connection: &Connection,
    current: &SandboxSnapshot,
    source_bearing: bool,
) -> Result<()> {
    let live: bool = db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM agent_state_current
         WHERE sandbox_id=?1 AND lifecycle IN ('open','closing'))",
        [&current.canonical_ref],
        |row| row.get(0),
    ))?;
    if live {
        return Err(Error::Conflict(
            "Sandbox close requires every bound Agent to be closed",
        ));
    }
    require_layout_quiescent_in(
        connection,
        &current.canonical_ref,
        &crate::tool_root_key(&current.tool_root)?,
    )?;
    if source_bearing {
        let cwd = current
            .working_directory
            .to_str()
            .ok_or(Error::Storage("invalid Sandbox working directory"))?;
        let root = current
            .tool_root
            .to_str()
            .ok_or(Error::Storage("invalid Sandbox tool root"))?;
        let aliases: bool = db(connection.query_row(
            "SELECT EXISTS(
                 SELECT 1 FROM agent_state_current a JOIN sessions r ON r.id=a.session_id
                 WHERE a.lifecycle IN ('open','closing')
                   AND (json_extract(r.binding_json,'$.tool_root') IN (?1,?2)
                        OR json_extract(r.binding_json,'$.working_directory') IN (?1,?2))
             )",
            params![root, cwd],
            |row| row.get(0),
        ))?;
        if aliases {
            return Err(Error::Conflict(
                "source Sandbox layout is still used by a live Agent",
            ));
        }
        if current.working_directory != current.tool_root {
            require_layout_quiescent_in(
                connection,
                &current.canonical_ref,
                &crate::tool_root_key(&current.working_directory)?,
            )?;
        }
    }
    Ok(())
}

fn ensure_layout(
    connection: &Connection,
    project: &ProjectKey,
    layout: &Layout,
    event_actor: Option<&PrincipalId>,
) -> Result<String> {
    require_ambient_layout_in(connection, &layout.tool_root, &layout.working_directory)?;
    let existing: Option<String> = db(connection
        .query_row(
            "SELECT sandbox_id FROM sandboxes_current
             WHERE domain_handle=?1 AND identity_handle=?2 AND project_handle=?3
               AND lifecycle='open' AND layout_digest=?4
               AND working_directory=?5 AND tool_root=?6
             ORDER BY CASE WHEN sandbox_handle='0' THEN 0 ELSE 1 END,created_at,sandbox_handle
             LIMIT 1",
            params![
                project.domain,
                project.identity,
                project.project,
                layout.digest,
                layout.working_directory,
                layout.tool_root
            ],
            |row| row.get(0),
        )
        .optional())?;
    if let Some(existing) = existing {
        // Do not fall back to an empty Sandbox for a source-bearing layout.
        if source_bindings::has_sources(connection, &existing)? {
            return Err(Error::Denied(
                "source-bearing Agent Sandbox realization is unavailable",
            ));
        }
        return Ok(existing);
    }
    let any: bool = db(connection.query_row(
        "SELECT EXISTS(
             SELECT 1 FROM sandboxes_current
             WHERE domain_handle=?1 AND identity_handle=?2 AND project_handle=?3
         )",
        params![project.domain, project.identity, project.project],
        |row| row.get(0),
    ))?;
    let handle = if any { id("sbx")? } else { "0".to_owned() };
    insert_sandbox(connection, project, &handle, None, layout, event_actor)
}

fn agent_project_and_layout(
    connection: &Connection,
    session: &str,
    branch: &str,
) -> Result<(ProjectKey, Layout, Option<String>, u64, String)> {
    let row: (String, String, String, Option<String>, u64, String) = db(connection.query_row(
        "SELECT domain_handle,identity_handle,project_handle,sandbox_id,rev,lifecycle
         FROM agent_state_current WHERE session_id=?1 AND branch_id=?2",
        params![session, branch],
        |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        },
    ))?;
    let binding = session_in(connection, session)?.binding;
    Ok((
        ProjectKey {
            domain: row.0,
            identity: row.1,
            project: row.2,
        },
        layout(&binding)?,
        row.3,
        row.4,
        row.5,
    ))
}

fn bind_auto(
    connection: &Connection,
    session: &str,
    branch: &str,
    event_actor: Option<&PrincipalId>,
) -> Result<Option<String>> {
    if !table_exists(connection)? {
        return Ok(None);
    }
    let (project, layout, current, _, lifecycle) =
        agent_project_and_layout(connection, session, branch)?;
    if let Some(current) = current {
        let sandbox = snapshot_row(connection, &current)?;
        if source_bindings::has_sources(connection, &current)?
            || source_bindings::has_held_source_boundary_in(connection, &current)?
        {
            return Err(Error::Denied(
                "source-bearing Agent Sandbox realization is unavailable",
            ));
        }
        if lifecycle != "closed" {
            require_ambient_layout_in(connection, &layout.tool_root, &layout.working_directory)?;
        }
        if sandbox.project_ref != project.canonical()
            || sandbox.layout_digest != layout.digest
            || sandbox.working_directory.to_str() != Some(layout.working_directory.as_str())
            || sandbox.tool_root.to_str() != Some(layout.tool_root.as_str())
            || (lifecycle == "open" && sandbox.lifecycle != SandboxLifecycle::Open)
        {
            return Err(Error::Conflict(
                "Agent Sandbox binding differs from its immutable execution layout",
            ));
        }
        return Ok(Some(current));
    }
    if source_bindings::available(connection)? {
        require_execution_in(connection, session)?;
    }
    let sandbox = ensure_layout(connection, &project, &layout, event_actor)?;
    let changed = db(connection.execute(
        "UPDATE agent_state_current SET sandbox_id=?1
         WHERE session_id=?2 AND branch_id=?3 AND sandbox_id IS NULL",
        params![sandbox, session, branch],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict(
            "Agent initial Sandbox binding changed concurrently",
        ));
    }
    Ok(Some(sandbox))
}

pub(crate) fn bind_auto_if_available(
    connection: &Connection,
    session: &str,
    branch: &str,
) -> Result<Option<String>> {
    if !table_exists(connection)? {
        return Ok(None);
    }
    let (project, _, _, _, _) = agent_project_and_layout(connection, session, branch)?;
    let actor = crate::stable_user_principal(&project.identity)?;
    bind_auto(connection, session, branch, Some(&actor))
}

pub(crate) fn seed_existing_agents(connection: &Connection) -> Result<usize> {
    let agents = {
        let mut query = db(connection.prepare(
            "SELECT session_id,branch_id
             FROM agent_state_current
             ORDER BY domain_handle,identity_handle,project_handle,created_at,agent_handle",
        ))?;
        let rows = db(query.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }))?;
        db(rows.collect::<rusqlite::Result<Vec<_>>>())?
    };
    for (session, branch) in &agents {
        bind_auto(connection, session, branch, None)?;
    }
    Ok(agents.len())
}

pub(crate) fn preflight_initial_selection(
    connection: &Connection,
    actor: &PrincipalId,
    domain: &str,
    identity: &str,
    project: &str,
    binding: &SessionBinding,
    requested: Option<&str>,
) -> Result<()> {
    let expected = layout(binding)?;
    require_ambient_layout_in(connection, &expected.tool_root, &expected.working_directory)?;
    let Some(requested) = requested else {
        return Ok(());
    };
    let project = ProjectKey {
        domain: domain.to_owned(),
        identity: identity.to_owned(),
        project: project.to_owned(),
    };
    authorize_project(connection, actor, &project, false)?;
    let key = parse_sandbox_ref(requested)?;
    if key.project != project {
        return Err(Error::Denied(
            "Agent Sandbox must belong to the exact destination Project",
        ));
    }
    let sandbox = snapshot_row(connection, &key.canonical())?;
    if source_bindings::has_sources(connection, &sandbox.canonical_ref)? {
        return Err(Error::Denied(
            "source-bearing Agent Sandbox realization is unavailable",
        ));
    }
    if sandbox.lifecycle != SandboxLifecycle::Open
        || sandbox.layout_digest != expected.digest
        || sandbox.working_directory.to_str() != Some(expected.working_directory.as_str())
        || sandbox.tool_root.to_str() != Some(expected.tool_root.as_str())
    {
        return Err(Error::Conflict(
            "selected Sandbox is closed or has a different execution layout",
        ));
    }
    Ok(())
}

/// Constructor-only initial selection. This may replace the automatic layout
/// choice while the Agent row is still rev=1 inside its uncommitted create
/// transaction. There is deliberately no public rebind operation.
pub(crate) fn select_initial_agent_sandbox(
    connection: &Connection,
    actor: &PrincipalId,
    session: &str,
    branch: &str,
    requested: Option<&str>,
) -> Result<String> {
    let (project, expected, current, rev, lifecycle) =
        agent_project_and_layout(connection, session, branch)?;
    if rev != 1 || lifecycle != "open" {
        return Err(Error::Conflict(
            "initial Sandbox selection requires a newly created open Agent",
        ));
    }
    require_ambient_layout_in(connection, &expected.tool_root, &expected.working_directory)?;
    let target = if let Some(requested) = requested {
        preflight_initial_selection(
            connection,
            actor,
            &project.domain,
            &project.identity,
            &project.project,
            &session_in(connection, session)?.binding,
            Some(requested),
        )?;
        parse_sandbox_ref(requested)?.canonical()
    } else if let Some(current) = current {
        current
    } else {
        ensure_layout(connection, &project, &expected, Some(actor))?
    };
    let changed = db(connection.execute(
        "UPDATE agent_state_current SET sandbox_id=?1
         WHERE session_id=?2 AND branch_id=?3 AND rev=1 AND lifecycle='open'",
        params![target, session, branch],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict(
            "Agent initial Sandbox binding changed during creation",
        ));
    }
    Ok(target)
}

impl SessionStore {
    pub fn sandbox_get<'a>(
        &self,
        caller: impl Into<crate::MetadataCaller<'a>>,
        canonical_ref: &str,
    ) -> Result<SandboxSnapshot> {
        Ok(self
            .sandbox_read(caller.into(), canonical_ref, None)?
            .snapshot)
    }

    /// Current Project view and independent exact metadata approval in a
    /// single read snapshot. Host retains its live disclosure guard.
    pub fn sandbox_get_with_source_metadata<'a>(
        &self,
        caller: impl Into<crate::MetadataCaller<'a>>,
        canonical_ref: &str,
        approval: &crate::SourceMetadataApproval,
    ) -> Result<crate::SourceMetadataView<SandboxSnapshot>> {
        self.sandbox_read(caller.into(), canonical_ref, Some(approval))
    }

    fn sandbox_read(
        &self,
        caller: crate::MetadataCaller<'_>,
        canonical_ref: &str,
        approval: Option<&crate::SourceMetadataApproval>,
    ) -> Result<crate::SourceMetadataView<SandboxSnapshot>> {
        let key = parse_sandbox_ref(canonical_ref)?;
        caller.read_in_project(self, |tx, actor, project| {
            if project.is_some_and(|p| p != key.project.canonical()) {
                return Err(Error::Denied("Sandbox outside the bound Project"));
            }
            authorize_project(tx, actor, &key.project, false)?;
            let reference = key.canonical();
            let (snapshot, disclosed) = if let Some(approval) = approval {
                approval.require_scope_in(tx, actor)?;
                let mut snapshot = snapshot_row(tx, &reference)?;
                let disclosed = if source_bindings::available(tx)? {
                    source_bindings::project_summaries(tx, &mut snapshot, approval)?
                } else {
                    Vec::new()
                };
                (snapshot, disclosed)
            } else {
                (snapshot_with_sources(tx, &reference)?, Vec::new())
            };
            if project.is_some_and(|p| p != snapshot.project_ref) {
                return Err(Error::Denied("Sandbox outside the bound Project"));
            }
            Ok(crate::SourceMetadataView {
                snapshot,
                disclosed,
            })
        })
    }

    pub fn sandbox_list<'a>(
        &self,
        caller: impl Into<crate::MetadataCaller<'a>>,
        project_ref: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SandboxSnapshot>> {
        caller.into().read_in_project(self, |tx, actor, project| {
            if project.is_some_and(|p| p != project_ref) {
                return Err(Error::Denied("Sandbox list outside the bound Project"));
            }
            Self::sandbox_list_in(tx, actor, project_ref, after, limit, |row| {
                snapshot_with_sources(tx, &db(row.get::<_, String>(0))?)
            })
        })
    }

    /// Control inspection: origin View and independent Project authority in one read
    /// transaction. Count retained bindings without opening their private locators.
    pub fn host_sandbox_list(
        &self,
        actor: &PrincipalId,
        origin: &aw_control::AgentRef,
        request: &aw_control::ListSandboxesRequest,
    ) -> Result<aw_control::SandboxPage> {
        use aw_control::{ProjectRef, SandboxPage, SandboxRef, SandboxSummary};
        let project = ProjectRef::new(origin.project_ref())
            .map_err(|_| Error::Protocol("invalid origin Project"))?;
        request
            .validate_for(&project)
            .map_err(|_| Error::Denied("invalid Sandbox list scope or range"))?;
        let sandbox_ref = |s: String| {
            SandboxRef::new(s).map_err(|_| Error::Storage("invalid stored Sandbox ref"))
        };
        self.host_agent_read(actor, origin.as_str(), |connection| {
            let limit = usize::from(request.limit);
            let mut counts = if source_bindings::available(connection)? {
                Some(db(connection.prepare(
                    "SELECT count(*) FROM (SELECT 1 FROM sandbox_source_bindings_current
                     WHERE sandbox_id=?1 LIMIT ?2)",
                ))?)
            } else {
                None // No SourceBindings in the pre-v55 layout.
            };
            let cursor = request.cursor.as_ref().map(SandboxRef::as_str);
            let items =
                Self::sandbox_list_in(connection, actor, project.as_str(), cursor, limit, |row| {
                    let reference = sandbox_ref(db(row.get(0))?)?;
                    let source_count = match &mut counts {
                        Some(statement) => db(statement.query_row(
                            params![
                                reference.as_str(),
                                aw_agent_core::HARD_MAX_SOURCES_PER_SANDBOX + 1
                            ],
                            |row| row.get(0),
                        ))?,
                        None => 0,
                    };
                    Ok(SandboxSummary {
                        sandbox_ref: reference,
                        project: project.clone(),
                        rev: db(row.get::<_, u64>(1))?.into(),
                        lifecycle: match SandboxLifecycle::parse(&db(row.get::<_, String>(2))?)? {
                            SandboxLifecycle::Open => aw_control::SandboxLifecycle::Open,
                            SandboxLifecycle::Closed => aw_control::SandboxLifecycle::Closed,
                        },
                        parent: db(row.get::<_, Option<String>>(3))?
                            .map(sandbox_ref)
                            .transpose()?,
                        source_count,
                    })
                })?;
            let next_cursor = (items.len() == limit).then(|| items[limit - 1].sandbox_ref.clone());
            let page = SandboxPage {
                project: project.clone(),
                items,
                next_cursor,
            };
            page.validate_for(request, &project)
                .map_err(|_| Error::Storage("invalid stored Sandbox page"))?;
            Ok(page)
        })
    }

    fn sandbox_list_in<T>(
        connection: &Connection,
        actor: &PrincipalId,
        project_ref: &str,
        after: Option<&str>,
        limit: usize,
        mut project_row: impl FnMut(&rusqlite::Row<'_>) -> Result<T>,
    ) -> Result<Vec<T>> {
        if limit == 0 || limit > MAX_SANDBOX_LIST {
            return Err(Error::Limit("invalid Sandbox list limit"));
        }
        let project = parse_project_ref(project_ref)?;
        authorize_project(connection, actor, &project, false)?;
        let after_handle = if let Some(after) = after {
            let key = parse_sandbox_ref(after)?;
            if key.project != project {
                return Err(Error::Denied(
                    "Sandbox list cursor belongs to another Project",
                ));
            }
            Some(key.sandbox)
        } else {
            None
        };
        let mut query = db(connection.prepare(
            "SELECT sandbox_id,rev,lifecycle,parent_sandbox_id FROM sandboxes_current
             WHERE domain_handle=?1 AND identity_handle=?2 AND project_handle=?3
               AND (?4 IS NULL OR sandbox_handle>?4)
             ORDER BY sandbox_handle LIMIT ?5",
        ))?;
        let mut rows = db(query.query(params![
            project.domain,
            project.identity,
            project.project,
            after_handle,
            limit as u64
        ]))?;
        let mut items = Vec::new();
        while let Some(row) = db(rows.next())? {
            items.push(project_row(row)?);
        }
        Ok(items)
    }

    /// Create one fresh logical Sandbox for a trusted host-selected execution
    /// layout. Derivation/source copying is intentionally left to the later
    /// SourceDriver/checkpoint owner.
    pub fn sandbox_create_fresh(
        &self,
        actor: &PrincipalId,
        project_ref: &str,
        binding: &SessionBinding,
    ) -> Result<SandboxSnapshot> {
        self.sandbox_create_fresh_with_sources(actor, project_ref, binding, &[])
    }

    pub fn source_set_limit(&self) -> SourceSetLimit {
        self.inner.source_limit
    }

    /// Resolve the installed definition in this Store's actual registry.
    /// Neither the stable key nor the resulting handle grants source access.
    pub fn source_driver_handle<T: Send + Sync + 'static>(
        &self,
        driver: &aw_agent_core::DriverKey,
    ) -> Result<aw_agent_core::SourceDriverHandle<T>> {
        self.inner.source_drivers.reader()?.handle(driver)
    }

    /// Trusted host lookup in this Store's actual registered driver leaf.
    /// Resolving an implementation is not source/disclosure authority.
    pub fn source_driver<T: Send + Sync + 'static>(
        &self,
        handle: &aw_agent_core::SourceDriverHandle<T>,
    ) -> Result<std::sync::Arc<T>> {
        self.inner.source_drivers.reader()?.get(handle)
    }

    /// Trusted host publication of a fresh logical Sandbox with an already
    /// materialized SourceSet. The trusted caller supplies authorized,
    /// non-secret references. No driver effect, grant, capture or restore:
    /// effectful versioned-baseline construction uses sandbox_prepare_create.
    pub fn sandbox_create_fresh_with_sources(
        &self,
        actor: &PrincipalId,
        project_ref: &str,
        binding: &SessionBinding,
        sources: &[SourceBinding],
    ) -> Result<SandboxSnapshot> {
        let mutation_set = crate::SourceMutationSet::from_bindings(sources)?;
        let project = parse_project_ref(project_ref)?;
        let canonical = format!("{}/s:{}", project.canonical(), id("sbx")?);
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        mutation_set.require_unleased_in(&tx)?;
        let fresh = publish_fresh_in(
            &tx,
            actor,
            &canonical,
            binding,
            sources,
            &self.inner.source_drivers,
            self.source_set_limit(),
        )?;
        let snapshot = snapshot_with_sources(&tx, &fresh.reference)?;
        db(tx.commit())?;
        Ok(snapshot)
    }

    pub fn sandbox_close(
        &self,
        actor: &PrincipalId,
        canonical_ref: &str,
        expected_rev: Option<u64>,
    ) -> Result<SandboxSnapshot> {
        let key = parse_sandbox_ref(canonical_ref)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize_project(&tx, actor, &key.project, true)?;
        let (result, changed) = self.close_sandbox_in(&tx, actor, &key, expected_rev, None)?;
        self.commit_sandbox(tx, changed)?;
        Ok(result)
    }

    /// Close under a stable caller's request ID. Replay returns the currently
    /// visible tombstone, or None when its disclosure is no longer authorized.
    /// Neither outcome authorizes physical cleanup.
    pub fn sandbox_close_host<'p, 'a>(
        &self,
        caller: impl Into<crate::SourceCaller<'p>>,
        project: impl Into<crate::ProjectScope<'a>>,
        canonical_ref: &str,
        expected_rev: Option<u64>,
        request_id: &str,
    ) -> Result<Option<SandboxSnapshot>> {
        let caller = caller.into();
        let scope = project.into();
        let actor = caller.actor();
        crate::label(request_id, 256)?;
        let key = parse_sandbox_ref(canonical_ref)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user =
            user_for_principal(&tx, actor)?.ok_or(Error::Denied("Sandbox caller unavailable"))?;
        let event =
            durability::request_event_id("sbx-close", b"aw-sandbox-close-v1\0", &user, request_id)?;
        let prior: Option<(String, Option<u64>, u64)> = db(tx
            .query_row(
                "SELECT CASE WHEN entity_type='sandbox' AND kind IN
                ('sandbox.closed','sandbox.close.acknowledged')
                 AND json_type(payload_json,'$.expected_rev') IN ('integer','null')
                THEN entity_id END, json_extract(payload_json,'$.expected_rev'),
                json_extract(payload_json,'$.rev')
             FROM commit_log WHERE event_id=?1",
                [&event],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional())?;
        let authorize = || {
            if key.project.canonical() != scope.project {
                return Err(Error::Denied("Sandbox belongs to another Project"));
            }
            scope.authorize_origin_in(&tx, actor)?;
            authorize_project_user(&tx, &user, &key.project, false)
        };
        if let Some((target, expected, rev)) = prior {
            if target != canonical_ref || expected != expected_rev {
                return Err(Error::Conflict(
                    "Sandbox close ID reused with different semantics",
                ));
            }
            match authorize() {
                Ok(()) => {}
                Err(Error::Denied(_)) => return Ok(None),
                Err(error) => return Err(error),
            }
            let current = snapshot_with_sources(&tx, canonical_ref)?;
            // Retention cleanup may advance the closed Sandbox revision.
            if current.lifecycle != SandboxLifecycle::Closed
                || current.project_ref != scope.project
                || rev == 0
                || rev > current.rev
            {
                return Err(Error::Storage("Sandbox close receipt lacks its tombstone"));
            }
            return Ok(Some(current));
        }
        authorize()?;
        let writer = crate::workspace_writer::require_workspace_writer(&tx, &key.project.project)?;
        caller.check_writer(scope.project, writer.writer_epoch)?;
        let (result, changed) =
            self.close_sandbox_in(&tx, actor, &key, expected_rev, Some(event))?;
        self.commit_sandbox(tx, changed)?;
        Ok(Some(result))
    }

    fn close_sandbox_in(
        &self,
        tx: &Transaction<'_>,
        actor: &PrincipalId,
        key: &SandboxKey,
        expected_rev: Option<u64>,
        request_event: Option<String>,
    ) -> Result<(SandboxSnapshot, bool)> {
        let canonical = key.canonical();
        let canonical_ref = canonical.as_str();
        let current = snapshot_row(tx, canonical_ref)?;
        if current.project_ref != key.project.canonical() {
            return Err(Error::Storage("Sandbox Project identity changed"));
        }
        if expected_rev.is_some_and(|rev| rev != current.rev) {
            return Err(Error::Conflict("Sandbox revision changed"));
        }
        let changed = current.lifecycle == SandboxLifecycle::Open;
        if changed {
            self.close_open_sandbox_in(tx, &current)?;
        }
        let result = snapshot_with_sources(tx, canonical_ref)?;
        if changed || request_event.is_some() {
            let mut payload = serde_json::json!({"sandbox_ref":canonical_ref, "rev":result.rev});
            let event = match request_event {
                Some(id) => {
                    payload["expected_rev"] = serde_json::json!(expected_rev);
                    id
                }
                None => id("ev")?,
            };
            durability::commit_event_position_with_id(
                tx,
                &event,
                &durability::tx_id()?,
                if changed {
                    "sandbox.closed"
                } else {
                    "sandbox.close.acknowledged"
                },
                "sandbox",
                canonical_ref,
                Some(actor),
                payload,
            )?;
        }
        if changed {
            crate::event_source::emit_changed(
                tx,
                canonical_ref,
                actor,
                &serde_json::json!({"aspect":"lifecycle","rev":result.rev}),
            )?;
        }
        Ok((result, changed))
    }

    // Receipts and effect settlement can commit without a Sandbox revision.
    fn commit_sandbox(&self, tx: Transaction<'_>, changed: bool) -> Result<()> {
        if changed {
            self.commit_and_wake(tx)
        } else {
            db(tx.commit())
        }
    }

    fn close_open_sandbox_in(&self, tx: &Transaction<'_>, current: &SandboxSnapshot) -> Result<()> {
        let root = current
            .tool_root
            .to_str()
            .ok_or(Error::Storage("invalid Sandbox tool root"))?;
        let cwd = current
            .working_directory
            .to_str()
            .ok_or(Error::Storage("invalid Sandbox working directory"))?;
        crate::source_barrier::require_unleased_layout_in(tx, root, cwd)?;
        let source_protected = source_bindings::has_sources(tx, &current.canonical_ref)?
            || source_bindings::has_held_source_boundary_in(tx, &current.canonical_ref)?;
        require_close_quiescent_in(tx, current, source_protected)?;
        if source_protected {
            if self.inner.mode != crate::StoreMode::OwnerLock {
                return Err(Error::Denied(
                    "source Sandbox close requires the exclusive Store owner",
                ));
            }
            source_bindings::require_unleased_layout_in(tx, &current.canonical_ref)?;
        }
        let changed = db(tx.execute(
            "UPDATE sandboxes_current
             SET lifecycle='closed',rev=rev+1,updated_at=?1
             WHERE sandbox_id=?2 AND lifecycle='open' AND rev<9223372036854775807",
            params![now(), &current.canonical_ref],
        ))?;
        if changed != 1 {
            return Err(Error::Limit("Sandbox revision unavailable or exhausted"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_store_api::SessionBackend;
    use std::path::PathBuf;

    fn binding(path: &str) -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from(path),
            tool_root: PathBuf::from(path),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    #[test]
    fn v60_migration_preserves_ordinary_source_free_admission() {
        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let temp = Temp(std::env::temp_dir().join(id("aw-held-source-migration").unwrap()));
        let actor = PrincipalId::new("internal:fixture:held-source-migration").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch) = store.create(&actor, "ambient", binding("/tmp")).unwrap();
        let agent = store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap();
        let project = format!(
            "/d:{}/i:{}/p:{}",
            agent.domain_handle, agent.identity_handle, agent.project_handle
        );
        let reference = format!("{project}/a:{}", agent.agent_handle);
        let before = store.agent_get(&actor, &reference).unwrap();
        let sandbox = before.sandbox_ref.as_deref().unwrap();
        let snapshot = store.sandbox_get(&actor, sandbox).unwrap();
        assert!(snapshot.sources.is_empty());
        assert!(store.activate(&actor, &session.id, &branch.id).is_ok());
        drop(store);

        // Reconstruct the actual pre-boundary schema; v61 adds only the
        // partial index, with no new facts for ordinary ambient layouts.
        {
            let connection = Connection::open(temp.0.join("sessions.sqlite3")).unwrap();
            crate::remove_post_v62_fixture_objects(&connection);
            connection
                .execute_batch(
                    "DROP TABLE node_context_disclosure;
                 DROP TABLE context_plan_disclosure;
                 DROP INDEX sandbox_held_source_boundary;
                 UPDATE store_meta SET value='60' WHERE key='schema_epoch';
                 UPDATE schema_meta SET schema_epoch=60,activation_epoch=60 WHERE singleton=1;
                 UPDATE migration_lease SET current_epoch=60 WHERE singleton=1;
                 PRAGMA user_version=60;",
                )
                .unwrap();
        }
        let store = SessionStore::open(&temp.0).unwrap();
        {
            let connection = store.connection().unwrap();
            assert_eq!(
                connection
                    .pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                    .unwrap(),
                crate::LATEST_SCHEMA_VERSION
            );
            assert!(connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='index' AND name='sandbox_held_source_boundary')",
                [], |r| r.get::<_, bool>(0),
            ).unwrap());
            assert!(!source_bindings::has_held_source_boundary_in(&connection, sandbox).unwrap());
        }
        assert_eq!(store.agent_get(&actor, &reference).unwrap(), before);
        assert_eq!(store.sandbox_get(&actor, sandbox).unwrap(), snapshot);
        assert!(store.activate(&actor, &session.id, &branch.id).is_ok());
        assert!(store
            .create(&actor, "same ambient layout", binding("/tmp"))
            .is_ok());
    }

    #[test]
    fn source_bindings_survive_migration_and_incompatible_restart() {
        use aw_agent_core::{
            CheckpointPolicy, DriverKey, SchemaSupport, SourceAccess, SourceDriverRegistry,
            SourceDriverSchemas, SourceName,
        };
        use SourceBindingCompatibility::{Compatible, RecoveryRequired};

        struct PrivateTemp(PathBuf);
        impl Drop for PrivateTemp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let temp = PrivateTemp(std::env::temp_dir().join(id("aw-source-test").unwrap()));
        let actor = PrincipalId::new("internal:fixture:source-binding").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let (root, branch) = store.create(&actor, "root", binding("/tmp")).unwrap();
        let root = store.agent_binding(&actor, &root.id, &branch.id).unwrap();
        let project = format!(
            "/d:{}/i:{}/p:{}",
            root.domain_handle, root.identity_handle, root.project_handle
        );
        let root_ref = format!("{project}/a:{}", root.agent_handle);
        let root_sandbox = store
            .agent_get(&actor, &root_ref)
            .unwrap()
            .sandbox_ref
            .unwrap();
        drop(store);

        // Exercise a real v54 disk restart, not merely the migration SQL in isolation.
        {
            let connection = Connection::open(temp.0.join("sessions.sqlite3")).unwrap();
            crate::remove_post_v54_fixture_objects(&connection);
            connection
                .execute_batch(
                    "UPDATE store_meta SET value='54' WHERE key='schema_epoch';
                 UPDATE schema_meta SET schema_epoch=54,activation_epoch=54 WHERE singleton=1;
                 UPDATE migration_lease SET current_epoch=54 WHERE singleton=1;
                 PRAGMA user_version=54;",
                )
                .unwrap();
        }
        let git = DriverKey::builtin("fixture-git").unwrap();
        let data = DriverKey::extension("fixture", "data").unwrap();
        let schemas = |from, current| SourceDriverSchemas {
            binding: SchemaSupport::new(from, current).unwrap(),
            anchor: SchemaSupport::new(1, 1).unwrap(),
            recovery: SchemaSupport::new(1, 1).unwrap(),
        };
        let registry = SourceDriverRegistry::new();
        registry
            .register(
                git.clone(),
                schemas(1, 1),
                crate::source_compatibility::Fixture(()),
            )
            .unwrap();
        registry
            .register(
                data.clone(),
                schemas(1, 1),
                crate::source_compatibility::Fixture(()),
            )
            .unwrap();
        let limit = SourceSetLimit::new(2).unwrap();
        let store = SessionStore::open_with_sources(&temp.0, registry, limit).unwrap();
        assert!(store
            .sandbox_get(&actor, &root_sandbox)
            .unwrap()
            .sources
            .is_empty());
        assert_eq!(
            store
                .connection()
                .unwrap()
                .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap(),
            crate::LATEST_SCHEMA_VERSION
        );

        let sources = [
            SourceBinding {
                name: SourceName::new("code").unwrap(),
                driver: git.clone(),
                binding_schema: 1,
                source_ref: "repo-1".into(),
                materialization: "/private/materialization-1".into(),
                access: SourceAccess::ReadWrite,
                checkpoint_policy: CheckpointPolicy::Required,
            },
            SourceBinding {
                name: SourceName::new("cache").unwrap(),
                driver: data.clone(),
                binding_schema: 1,
                source_ref: "dataset-1".into(),
                materialization: "object-1".into(),
                access: SourceAccess::ReadOnly,
                checkpoint_policy: CheckpointPolicy::Ephemeral,
            },
        ];
        let path = binding("/var/tmp");
        let create = |sources: &[SourceBinding]| {
            store.sandbox_create_fresh_with_sources(&actor, &project, &path, sources)
        };
        assert!(matches!(
            create(&[sources[0].clone(), sources[1].clone(), sources[0].clone()]),
            Err(Error::Limit(_))
        ));
        assert!(matches!(
            create(&[sources[0].clone(), sources[0].clone()]),
            Err(Error::Conflict(_))
        ));
        let mut invalid = sources[0].clone();
        invalid.name = serde_json::from_str("\"Invalid\"").unwrap();
        assert!(create(&[invalid]).is_err());
        let mut invalid = sources[0].clone();
        invalid.binding_schema = 2;
        assert!(matches!(create(&[invalid]), Err(Error::Denied(_))));
        assert_eq!(
            store
                .sandbox_list(&actor, &project, None, 16)
                .unwrap()
                .len(),
            1
        );

        let created = create(&sources).unwrap();
        assert_eq!(created.sources.len(), 2);
        assert!(created
            .sources
            .iter()
            .all(|source| source.compatibility == Compatible && source.binding_rev == 1));
        assert_eq!(created.sources[0].name.as_str(), "cache");
        assert_eq!(created.sources[0].access, SourceAccess::ReadOnly);
        assert_eq!(
            created.sources[0].checkpoint_policy,
            CheckpointPolicy::Ephemeral
        );
        assert!(!serde_json::to_string(&created)
            .unwrap()
            .contains("private/materialization"));
        assert!(matches!(
            preflight_initial_selection(
                &store.connection().unwrap(),
                &actor,
                &root.domain_handle,
                &root.identity_handle,
                &root.project_handle,
                &path,
                Some(&created.canonical_ref)
            ),
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            store.create(&actor, "same layout", path.clone()),
            Err(Error::Denied(_))
        ));
        assert_eq!(
            store
                .sandbox_list(&actor, &project, None, 16)
                .unwrap()
                .len(),
            2
        );
        drop(store);

        // A present but incompatible driver and a missing driver are both
        // recovery-required. Their pins, source identities, revisions and layout stay intact.
        let registry = SourceDriverRegistry::new();
        registry
            .register(
                git.clone(),
                schemas(2, 2),
                crate::source_compatibility::Fixture(()),
            )
            .unwrap();
        let store = SessionStore::open_with_sources(&temp.0, registry, limit).unwrap();
        let degraded = store.sandbox_get(&actor, &created.canonical_ref).unwrap();
        let mut expected = created.clone();
        for source in &mut expected.sources {
            source.compatibility = RecoveryRequired;
        }
        assert_eq!(degraded, expected);
        {
            let connection = store.connection().unwrap();
            let persisted: (String, String, u32, String) = connection
                .query_row(
                    "SELECT source_ref,materialization,binding_schema,compatibility
                 FROM sandbox_source_bindings_current WHERE sandbox_id=?1 AND source_name='code'",
                    [&created.canonical_ref],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
                )
                .unwrap();
            assert_eq!(
                persisted,
                (
                    sources[0].source_ref.clone(),
                    sources[0].materialization.clone(),
                    1,
                    "recovery_required".into()
                )
            );
        }
        assert!(matches!(
            preflight_initial_selection(
                &store.connection().unwrap(),
                &actor,
                &root.domain_handle,
                &root.identity_handle,
                &root.project_handle,
                &path,
                Some(&created.canonical_ref)
            ),
            Err(Error::Denied(_))
        ));
        assert_eq!(
            store.agent_get(&actor, &root_ref).unwrap().sandbox_ref,
            Some(root_sandbox)
        );
        let backup = temp.0.join("degraded.sqlite3");
        store.backup(&backup).unwrap();
        drop(store);

        // Different registration order/revisions, explicitly compatible binding schema.
        let registry = SourceDriverRegistry::new();
        registry
            .register(
                data,
                schemas(1, 1),
                crate::source_compatibility::Fixture(()),
            )
            .unwrap();
        registry
            .register(git, schemas(1, 2), crate::source_compatibility::Fixture(()))
            .unwrap();
        let store = SessionStore::open_with_sources(
            &temp.0,
            registry.clone(),
            SourceSetLimit::new(1).unwrap(),
        )
        .unwrap();
        assert_eq!(
            store.sandbox_get(&actor, &created.canonical_ref).unwrap(),
            created
        );
        assert!(matches!(
            store.sandbox_create_fresh_with_sources(&actor, &project, &path, &sources),
            Err(Error::Limit(_))
        ));

        // Restoring a disk backup must also revalidate against this host's
        // registry before the restored database is published.
        store.restore_backup(&backup).unwrap();
        assert_eq!(
            store.sandbox_get(&actor, &created.canonical_ref).unwrap(),
            created
        );

        #[cfg(target_os = "linux")]
        let store = {
            drop(store);
            let direct =
                SessionStore::open_trusted_local_direct(&temp.0, Default::default()).unwrap();
            assert_eq!(
                direct.sandbox_get(&actor, &created.canonical_ref).unwrap(),
                expected
            );
            drop(direct);
            let owner = SessionStore::open_with_sources(&temp.0, registry.clone(), limit).unwrap();
            assert_eq!(
                owner.sandbox_get(&actor, &created.canonical_ref).unwrap(),
                created
            );
            owner
        };

        // The hard bound is checked before decoding more than 1024 rows,
        // even for externally damaged/overfilled durable state.
        {
            let connection = store.connection().unwrap();
            connection
                .execute(
                    "WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM n WHERE x<1023)
                 INSERT INTO sandbox_source_bindings_current
                 SELECT sandbox_id,'extra-'||x,driver_key,binding_schema,source_ref,materialization,
                        access,checkpoint_policy,binding_rev,compatibility
                 FROM sandbox_source_bindings_current,n WHERE sandbox_id=?1 AND source_name='code'",
                    [&created.canonical_ref],
                )
                .unwrap();
            assert!(matches!(
                snapshot_with_sources(&connection, &created.canonical_ref),
                Err(Error::Limit(_))
            ));
        }
        drop(store);
        assert!(matches!(
            SessionStore::open_with_sources(&temp.0, registry, limit),
            Err(Error::Limit(_))
        ));
    }

    #[test]
    fn v40_migration_preserves_layout_identity_and_sandbox_close_is_quiescent() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("internal:fixture:sandbox-v41").unwrap();
        let (first, first_branch) = store.create(&actor, "first", binding("/tmp")).unwrap();
        let (second, second_branch) = store.create(&actor, "second", binding("/tmp")).unwrap();
        let (third, third_branch) = store.create(&actor, "third", binding("/var/tmp")).unwrap();

        {
            let mut connection = store.connection().unwrap();
            connection
                .execute_batch(
                    "DROP TABLE sandboxes_current;
                     UPDATE agent_state_current SET sandbox_id=NULL;
                     UPDATE store_meta SET value='40' WHERE key='schema_epoch';
                     UPDATE schema_meta
                        SET schema_epoch=40,activation_epoch=40,migration_phase='ready'
                        WHERE singleton=1;
                     UPDATE migration_lease
                        SET holder_client_id=NULL,current_epoch=40,target_epoch=NULL,
                            lease_expires_at=NULL
                        WHERE singleton=1;
                     PRAGMA user_version=40;",
                )
                .unwrap();
            crate::migrate_sandbox_owner(&mut connection).unwrap();
            assert_eq!(
                connection
                    .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                    .unwrap(),
                41
            );
        }

        let refs = [
            (&first, &first_branch),
            (&second, &second_branch),
            (&third, &third_branch),
        ]
        .into_iter()
        .map(|(session, branch)| {
            let binding = store
                .agent_binding(&actor, &session.id, &branch.id)
                .unwrap();
            let canonical = format!(
                "/d:{}/i:{}/p:{}/a:{}",
                binding.domain_handle,
                binding.identity_handle,
                binding.project_handle,
                binding.agent_handle
            );
            store
                .agent_get(&actor, &canonical)
                .unwrap()
                .sandbox_ref
                .unwrap()
        })
        .collect::<Vec<_>>();
        assert_eq!(refs[0], refs[1], "same Project+layout shares one Sandbox");
        assert_ne!(
            refs[0], refs[2],
            "different mutable execution layouts must not collapse"
        );
        assert!(refs.iter().any(|reference| reference.ends_with("/s:0")));

        assert!(matches!(
            store.sandbox_close(&actor, &refs[0], None),
            Err(Error::Conflict(_))
        ));

        let first_binding = store
            .agent_binding(&actor, &first.id, &first_branch.id)
            .unwrap();
        let project_ref = format!(
            "/d:{}/i:{}/p:{}",
            first_binding.domain_handle,
            first_binding.identity_handle,
            first_binding.project_handle
        );
        let fresh = store
            .sandbox_create_fresh(&actor, &project_ref, &binding("/tmp"))
            .unwrap();
        let close = |target: &str, rev, id: &str| {
            store.sandbox_close_host(&actor, &project_ref, target, rev, id)
        };
        let closed = close(&fresh.canonical_ref, Some(fresh.rev), "close")
            .unwrap()
            .unwrap();
        assert_eq!(closed.lifecycle, SandboxLifecycle::Closed);
        assert_eq!(
            close(&fresh.canonical_ref, Some(fresh.rev), "close")
                .unwrap()
                .as_ref(),
            Some(&closed)
        );
        assert!(close(&fresh.canonical_ref, Some(fresh.rev), "new").is_err());
        assert!(close(&fresh.canonical_ref, None, "close").is_err());
        assert!(store
            .sandbox_close_host(
                &actor,
                "/d:d/i:i/p:other",
                &fresh.canonical_ref,
                Some(fresh.rev),
                "close"
            )
            .unwrap()
            .is_none());

        // A fresh acknowledgement of an already closed Sandbox consumes
        // its own ID too; neither ID can close a different open Sandbox.
        close(&fresh.canonical_ref, None, "ack").unwrap().unwrap();
        let other = store
            .sandbox_create_fresh(&actor, &project_ref, &binding("/tmp/other"))
            .unwrap();
        for id in ["close", "ack"] {
            assert!(matches!(
                close(&other.canonical_ref, None, id),
                Err(Error::Conflict(_))
            ));
        }
        assert_eq!(
            store.sandbox_get(&actor, &other.canonical_ref).unwrap(),
            other
        );
        assert!(closed.rev > fresh.rev);
        let replay = store
            .sandbox_close(&actor, &fresh.canonical_ref, Some(closed.rev))
            .unwrap();
        assert_eq!(replay.rev, closed.rev);
    }
}
