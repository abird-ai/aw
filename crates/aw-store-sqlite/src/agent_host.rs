//! Thin DL-200 host Agent state shell.
//!
//! This module owns no Agent/Session/Project/Sandbox state. It composes the
//! authoritative Agent/history/resource owners and keeps trusted host selection
//! separate from model-visible constructor arguments.

use crate::{
    actor_queue, agent_owner, audit, db, history_owner,
    principal_groups::{self, PrincipalLookup},
    resources,
    resources::project::{authorize_project_create, parse_project_ref, ProjectRef},
    stable_user_principal, user_for_principal, workspace_writer, AgentAccessSnapshot,
    AgentHistoryForkAccess, AgentPermission, AgentPermissions, Error, PrincipalId, Result,
    SessionBinding, SessionStore,
};
use aw_tools::execution_ref::{AgentRef, ExecutionRef, ExecutionSegment};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::collections::BTreeSet;

const MAX_AGENT_LIST: usize = 256;
const MAX_INITIAL_ACCESS: usize = 512;
use crate::construction_receipt::{
    self, ConstructionCandidate, ConstructionOperation,
    ConstructionPreparation as AgentCreatePreparation, InitialTask,
    PreparationState as AgentCreatePreparationState,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentLifecycle {
    Open,
    Closing,
    Closed,
}

impl AgentLifecycle {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "open" => Ok(Self::Open),
            "closing" => Ok(Self::Closing),
            "closed" => Ok(Self::Closed),
            _ => Err(Error::Storage("invalid authoritative Agent lifecycle")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentAdmission {
    Open,
    Held,
}

impl AgentAdmission {
    pub(crate) fn parse(value: &str) -> Result<Self> {
        match value {
            "open" => Ok(Self::Open),
            "held" => Ok(Self::Held),
            _ => Err(Error::Storage(
                "invalid authoritative Agent admission state",
            )),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Held => "held",
        }
    }

    /// Exact, source-less admission change inside the caller's fenced transaction.
    pub(crate) fn set_in(
        self,
        tx: &Connection,
        actor: &PrincipalId,
        agent: agent_owner::AgentKey<'_>,
        expected_rev: u64,
    ) -> Result<u64> {
        let target = agent_owner::canonical_ref(tx, agent)?;
        AgentStateChange::Admission {
            state: self,
            rev: Some(expected_rev),
        }
        .apply_in(tx, actor, &target, None, PrincipalLookup::Existing)
    }
}

/// Distinct owner and View principals, with an optional, fully authorized
/// count of active users. A group is one principal, regardless of its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct AgentAudienceSummary {
    pub principals: usize,
    pub active_viewers: Option<usize>,
}

/// Exact Manage-only read. Not a disclosure grant or a wire receipt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentAccessInspection {
    pub canonical_ref: String,
    pub access: AgentAccessSnapshot,
    pub audience: AgentAudienceSummary,
}

/// Caller-relative detail on exact reads only. Never a list row or mutation receipt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentInspection {
    pub agent: AgentSnapshot,
    pub inputs: crate::AgentInputPlanSummary,
    /// Absent when the caller cannot see the original work, not an empty Queue.
    pub work: Option<aw_control::AgentJobActivity>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentSnapshot {
    pub canonical_ref: String,
    pub project_ref: String,
    pub owner_ref: String,
    pub title: String,
    pub rev: u64,
    pub caller_permissions: AgentPermissions,
    pub access_generation: [u8; 32],
    pub lifecycle: AgentLifecycle,
    pub admission: AgentAdmission,
    /// Only visible with current source access. Absence does not prove idle.
    pub active_turn: Option<u64>,
    pub parent_agent_ref: Option<String>,
    pub sandbox_ref: Option<String>,
    pub history_head: String,
    pub history_content_digest: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentCreateAccessGrant {
    pub principal: String,
    pub permissions: AgentPermissions,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "mode", content = "grants")]
pub enum AgentCreateAccess {
    #[default]
    Private,
    Inherit,
    Custom(Vec<AgentCreateAccessGrant>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "mode", content = "reference")]
pub enum AgentSandboxSelection {
    #[default]
    Auto,
    Existing(String),
}

/// Caller-visible agent.create arguments. Trusted current Project / execution
/// binding live in AgentCreateContext, never in this model-visible shape.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentCreateRequest {
    /// Desired selection only. Never evidence of installation or execution authority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness_revision: Option<aw_control::HarnessRevisionRef>,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub task: Option<String>,
    #[serde(default)]
    pub access: AgentCreateAccess,
    #[serde(default)]
    pub sandbox: AgentSandboxSelection,
}

/// Trusted host-only construction context. binding is the already-resolved
/// sandbox=auto execution binding in this Phase-1 cut; it is not derived from
/// history ancestry and is never accepted from model arguments.
#[derive(Clone, Debug)]
pub struct AgentCreateContext {
    pub current_project_ref: String,
    pub current_agent_ref: Option<String>,
    pub binding: SessionBinding,
    /// Trusted current-host Sandbox policy for sandbox=auto. This is an
    /// immutable current Agent binding, never history-derived or model-chosen.
    pub auto_sandbox_ref: Option<String>,
    /// Stable authenticated host/RPC identity scoped to the bound origin.
    /// Required for task custody; also binds taskless publication when supplied.
    pub request_id: Option<String>,
    /// Trusted logical execution site selected by the host. Never accepted
    /// from model-visible Agent constructor arguments.
    pub execution_site: String,
}

fn canonical_agent_ref(domain: &str, identity: &str, project: &str, agent: &str) -> String {
    format!("/d:{domain}/i:{identity}/p:{project}/a:{agent}")
}

fn canonical_current_agent(context: &AgentCreateContext) -> Result<Option<AgentRef>> {
    let Some(reference) = context.current_agent_ref.as_deref() else {
        return Ok(None);
    };
    let parsed = ExecutionRef::parse(reference)
        .map_err(|_| Error::Denied("trusted current Agent ref is invalid"))?;
    if !parsed.is_canonical() {
        return Err(Error::Denied("trusted current Agent ref must be canonical"));
    }
    let resolved = parsed
        .resolve(None, None)
        .map_err(|_| Error::Denied("trusted current Agent ref is invalid"))?;
    if !resolved.suffix().is_empty() {
        return Err(Error::Denied(
            "trusted current Agent ref must be an Agent root",
        ));
    }
    Ok(Some(resolved.agent_ref().clone()))
}

fn canonical_history_source(
    context: &AgentCreateContext,
    reference: &str,
) -> Result<(String, bool, ProjectRef)> {
    let parsed =
        ExecutionRef::parse(reference).map_err(|_| Error::Denied("invalid Agent history ref"))?;
    let current = canonical_current_agent(context)?;
    let resolved = if parsed.is_canonical() {
        parsed.resolve(None, None)
    } else {
        parsed.resolve(current.as_ref(), None)
    }
    .map_err(|_| Error::Denied("Agent history ref cannot be resolved in this host context"))?;
    let is_agent = match resolved.suffix() {
        [] => true,
        [ExecutionSegment::Turn(_)] => false,
        _ => {
            return Err(Error::Denied(
                "Agent history source must be an Agent or settled Turn ref",
            ))
        }
    };
    let agent = resolved.agent_ref();
    Ok((
        resolved.canonical(),
        is_agent,
        ProjectRef {
            domain: agent.domain.as_str().to_owned(),
            identity: agent.identity.as_str().to_owned(),
            project: agent.project.as_str().to_owned(),
        },
    ))
}

fn validate_host_request_id(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 128
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-:".contains(&byte))
    {
        return Err(Error::Denied("invalid host Agent create request identity"));
    }
    Ok(())
}

pub(crate) fn validate_execution_site(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 128
        || !value.is_ascii()
        || value.chars().any(char::is_control)
    {
        return Err(Error::Denied("invalid trusted Agent execution site"));
    }
    Ok(())
}

fn agent_create_fingerprint(
    context: &AgentCreateContext,
    request: &AgentCreateRequest,
    source: Option<&str>,
    project: &ProjectRef,
    title: &str,
) -> Result<String> {
    let task_sha256 = request
        .task
        .as_deref()
        .map(|task| format!("{:x}", Sha256::digest(task.as_bytes())));
    let mut semantic = serde_json::json!({
        "version":1,
        "current_agent":context.current_agent_ref,
        "from":source,
        "project":project.canonical(),
        "title":title,
        "task_sha256":task_sha256,
        "access":request.access,
        "sandbox":request.sandbox,
        "auto_sandbox":context.auto_sandbox_ref,
        "binding":context.binding,
        "execution_site":context.execution_site,
    });
    // Keep the original fingerprint for unselected creation, including old receipts.
    if let Some(revision) = &request.harness_revision {
        semantic["harness_revision"] = revision.as_str().into();
    }
    let encoded = serde_json::to_vec(&semantic)
        .map_err(|_| Error::Storage("cannot encode Agent create fingerprint"))?;
    let mut hash = Sha256::new();
    hash.update(b"aw-host-agent-create-v1\0");
    hash.update(encoded);
    Ok(format!("{:x}", hash.finalize()))
}

fn agent_create_preparation_in(
    connection: &Connection,
    parent_session: &str,
    parent_branch: &str,
    request_id: &str,
) -> Result<Option<AgentCreatePreparation>> {
    let operation = ConstructionOperation::AgentCreate;
    let scope = operation.scope(
        "",
        agent_owner::AgentKey::new(parent_session, parent_branch),
    );
    construction_receipt::lookup_in(connection, operation, &scope, request_id)
}

fn transition_agent_create_preparation(
    tx: &rusqlite::Transaction<'_>,
    actor: &PrincipalId,
    parent_session: &str,
    parent_branch: &str,
    expected: &AgentCreatePreparation,
    state: AgentCreatePreparationState,
    result_ref: Option<String>,
    note: Option<String>,
) -> Result<AgentCreatePreparation> {
    if expected.parent_session_id != parent_session || expected.parent_branch_id != parent_branch {
        return Err(Error::Conflict("Agent create receipt origin changed"));
    }
    construction_receipt::transition_in(tx, actor, expected, state, result_ref, note)
}

fn persist_agent_create_preparation_transition(
    store: &SessionStore,
    actor: &PrincipalId,
    parent_session: &str,
    parent_branch: &str,
    expected: &AgentCreatePreparation,
    state: AgentCreatePreparationState,
    note: Option<String>,
) -> Result<AgentCreatePreparation> {
    let mut connection = store.connection()?;
    let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
    let next = transition_agent_create_preparation(
        &tx,
        actor,
        parent_session,
        parent_branch,
        expected,
        state,
        None,
        note,
    )?;
    db(tx.commit())?;
    Ok(next)
}

fn reject_prepared_agent_create(
    store: &SessionStore,
    actor: &PrincipalId,
    parent_session: &str,
    parent_branch: &str,
    preparation: &AgentCreatePreparation,
    custody: &actor_queue::PreparedQueueCustody,
    error: Error,
) -> Error {
    let note = error.to_string().chars().take(2048).collect::<String>();
    if store.discard_prepared_queue_custody(custody).is_ok()
        && persist_agent_create_preparation_transition(
            store,
            actor,
            parent_session,
            parent_branch,
            preparation,
            AgentCreatePreparationState::Rejected,
            Some(note.clone()),
        )
        .is_ok()
    {
        return error;
    }
    let _ = persist_agent_create_preparation_transition(
        store,
        actor,
        parent_session,
        parent_branch,
        preparation,
        AgentCreatePreparationState::Unknown,
        Some(note),
    );
    Error::Conflict("Agent create preparation outcome requires inspection")
}

fn mark_agent_create_preparation_unknown(
    store: &SessionStore,
    actor: &PrincipalId,
    parent_session: &str,
    parent_branch: &str,
    preparation: &AgentCreatePreparation,
    error: &Error,
) -> Error {
    let note = error.to_string().chars().take(2048).collect::<String>();
    let _ = persist_agent_create_preparation_transition(
        store,
        actor,
        parent_session,
        parent_branch,
        preparation,
        AgentCreatePreparationState::Unknown,
        Some(note),
    );
    Error::Conflict("Agent create publication outcome requires inspection")
}

fn parent_if_visible(
    connection: &Connection,
    actor: &PrincipalId,
    parent: Option<String>,
) -> Result<Option<String>> {
    let Some(parent) = parent else {
        return Ok(None);
    };
    let (session, branch) = agent_owner::key_for_ref(connection, &parent)?;
    match agent_owner::authorize_permission(
        connection,
        actor,
        agent_owner::AgentKey::new(&session, &branch),
        AgentPermission::View,
    ) {
        Ok(_) => Ok(Some(parent)),
        Err(Error::Denied(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Compact Jobs status. The exposure key seeks the exact Agent; no parent,
/// history, title, or active Turn projection is needed for this observation.
pub(crate) fn list_status_in(
    connection: &Connection,
    actor: &PrincipalId,
    canonical_ref: &str,
) -> Result<(AgentLifecycle, u64, [u8; 32])> {
    let (session, branch, access) = agent_owner::view_for_ref(connection, actor, canonical_ref)?;
    let (state, revision): (String, u64) = db(connection.query_row(
        "SELECT lifecycle,rev FROM agent_state_current WHERE session_id=?1 AND branch_id=?2",
        params![session, branch],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ))?;
    Ok((
        AgentLifecycle::parse(&state)?,
        revision,
        access.access_generation,
    ))
}

pub(crate) fn snapshot_in(
    connection: &Connection,
    actor: &PrincipalId,
    canonical_ref: &str,
) -> Result<AgentSnapshot> {
    let (session, branch, access) = agent_owner::view_for_ref(connection, actor, canonical_ref)?;
    snapshot_for_view_in(
        connection,
        actor,
        canonical_ref,
        agent_owner::AgentKey::new(&session, &branch),
        access,
    )
    .map(|(agent, _)| agent)
}

pub(crate) enum ActiveTurn {
    Idle,
    Hidden,
    Visible { node: String },
}

/// Reuse both Views from the exact Agent or Job read.
pub(crate) fn exact_snapshot_in(
    connection: &Connection,
    actor: &PrincipalId,
    canonical_ref: &str,
    authority: &crate::turn_observation::ReadAuthority,
) -> Result<(AgentSnapshot, ActiveTurn)> {
    snapshot_for_view_in(
        connection,
        actor,
        canonical_ref,
        agent_owner::AgentKey::new(&authority.session, &authority.branch),
        authority.target,
    )
}

/// All snapshots share the active Turn's source gate. Hidden is not idle:
/// Queue activity can identify that Turn and standalone Events require idle.
fn snapshot_for_view_in(
    connection: &Connection,
    actor: &PrincipalId,
    canonical_ref: &str,
    key: agent_owner::AgentKey<'_>,
    access: crate::AgentAccessEvidence,
) -> Result<(AgentSnapshot, ActiveTurn)> {
    let mut query = db(connection.prepare_cached(
        "SELECT '/d:'||a.domain_handle||'/i:'||a.identity_handle||'/p:'||a.project_handle,
                '/d:'||a.domain_handle||'/i:'||a.owner_handle,
                a.title,a.rev,a.lifecycle,a.admission,a.parent_agent_ref,a.sandbox_id,
                b.head,h.history_content_digest,a.created_at,a.updated_at,r.turn_id
         FROM agent_state_current a
         JOIN branches b ON b.session_id=a.session_id AND b.id=a.branch_id
         LEFT JOIN history_bases h ON h.base_id=a.history_base_id
         LEFT JOIN runs r ON r.id=b.active_run AND r.session_id=a.session_id
                          AND r.branch_id=a.branch_id AND r.status='running'
         WHERE a.session_id=?1 AND a.branch_id=?2",
    ))?;
    let mut rows = db(query.query(params![key.session, key.branch]))?;
    let row = db(rows.next())?.ok_or(Error::Storage("Agent snapshot unavailable"))?;
    let text = |column: usize| {
        db(row.get_ref(column))?
            .as_str()
            .map_err(|_| Error::Storage("invalid Agent snapshot field"))
    };
    let sandbox_ref: Option<String> = db(row.get(7))?;
    if sandbox_ref
        .as_deref()
        .is_some_and(|reference| !reference.starts_with("/d:"))
    {
        return Err(Error::Storage(
            "Agent Sandbox binding is not a canonical Sandbox ref",
        ));
    }
    let mut agent = AgentSnapshot {
        canonical_ref: canonical_ref.to_owned(),
        project_ref: db(row.get(0))?,
        owner_ref: db(row.get(1))?,
        title: db(row.get(2))?,
        rev: db(row.get(3))?,
        caller_permissions: access.effective_permissions,
        access_generation: access.access_generation,
        lifecycle: AgentLifecycle::parse(text(4)?)?,
        admission: AgentAdmission::parse(text(5)?)?,
        parent_agent_ref: parent_if_visible(connection, actor, db(row.get(6))?)?,
        sandbox_ref,
        history_head: db(row.get(8))?,
        history_content_digest: db(row.get(9))?,
        created_at: db(row.get(10))?,
        updated_at: db(row.get(11))?,
        active_turn: db(row.get(12))?,
    };
    let Some(turn) = agent.active_turn else {
        return Ok((agent, ActiveTurn::Idle));
    };
    let active = match crate::turn_observation::metadata_for_view_in(connection, actor, key, turn) {
        Ok(Some(metadata)) => ActiveTurn::Visible {
            node: metadata.disclosure_node,
        },
        Ok(None) => return Err(Error::Storage("active Turn metadata unavailable")),
        Err(Error::Denied(_)) => {
            agent.active_turn = None;
            ActiveTurn::Hidden
        }
        Err(error) => return Err(error),
    };
    Ok((agent, active))
}

pub(crate) fn validate_initial_custom_access(grants: &[AgentCreateAccessGrant]) -> Result<()> {
    if grants.len() > MAX_INITIAL_ACCESS {
        return Err(Error::Limit("initial Agent access list exceeds bound"));
    }
    let mut principals = BTreeSet::new();
    for grant in grants {
        if grant.permissions.validate()?.is_empty() {
            return Err(Error::Denied(
                "initial Agent access grants cannot be empty; omit the principal instead",
            ));
        }
        if !principals.insert(grant.principal.as_str()) {
            return Err(Error::Denied("duplicate principal in initial Agent access"));
        }
    }
    Ok(())
}

pub(crate) type InitialAcl = Vec<(String, String, AgentPermissions)>;

/// Resolve the exact initial ACL against the destination Domain. Both
/// ordinary construction and history construction use this owner.
pub(crate) fn resolve_initial_custom_access(
    connection: &Connection,
    domain: &str,
    owner_kind: &str,
    owner_handle: &str,
    grants: &[AgentCreateAccessGrant],
) -> Result<InitialAcl> {
    validate_initial_custom_access(grants)?;
    let mut seen = BTreeSet::new();
    let mut resolved = Vec::with_capacity(grants.len());
    for grant in grants {
        let (kind, handle) = principal_groups::resolve_principal_ref(
            connection,
            domain,
            &grant.principal,
            PrincipalLookup::RegisterKnownUser,
        )?;
        if kind == owner_kind && handle == owner_handle {
            return Err(Error::Denied("Agent owner access is implicit"));
        }
        if !seen.insert((kind.clone(), handle.clone())) {
            return Err(Error::Denied("duplicate principal in initial Agent access"));
        }
        resolved.push((kind, handle, grant.permissions));
    }
    Ok(resolved)
}

fn install_initial_custom_access(
    connection: &Connection,
    actor: &PrincipalId,
    session: &str,
    branch: &str,
    grants: &[AgentCreateAccessGrant],
) -> Result<()> {
    let agent = agent_owner::AgentKey::new(session, branch);
    agent_owner::authorize_permission(connection, actor, agent, AgentPermission::Manage)?;
    let (domain, owner_kind, owner_handle): (String, String, String) = db(connection.query_row(
        "SELECT domain_handle,owner_kind,owner_handle
         FROM agent_state_current WHERE session_id=?1 AND branch_id=?2",
        params![session, branch],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ))?;
    let manager = user_for_principal(connection, actor)?
        .ok_or(Error::Denied("Agent manager identity is inactive"))?;
    for (kind, handle, permissions) in
        resolve_initial_custom_access(connection, &domain, &owner_kind, &owner_handle, grants)?
    {
        if permissions.view {
            history_owner::prepare_disclosure_expansion(connection, actor, agent, &kind, &handle)?;
        }
        agent_owner::initialize_acl(connection, agent, &kind, &handle, permissions, &manager)?;
    }
    Ok(())
}

/// One borrowed change to an Agent's own state. No grant, admission
/// to execution or authority to change another Agent is implied.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStateChange<'a> {
    Edit {
        title: &'a str,
        rev: u64,
    },
    Admission {
        state: AgentAdmission,
        rev: Option<u64>,
    },
    AccessSet {
        principal: &'a str,
        permissions: Option<AgentPermissions>,
        rev: u64,
    },
}

impl AgentStateChange<'_> {
    fn apply_in(
        self,
        tx: &Connection,
        actor: &PrincipalId,
        target: &str,
        source: Option<&crate::sandbox_owner::execution::SandboxExecutionGuard<'_>>,
        lookup: PrincipalLookup,
    ) -> Result<u64> {
        let (session, branch) = agent_owner::key_for_ref(tx, target)?;
        let agent = agent_owner::AgentKey::new(&session, &branch);
        match self {
            Self::Edit { title, rev } => {
                SessionStore::set_agent_title_in(tx, actor, agent, rev, title)
            }
            Self::AccessSet {
                principal,
                permissions,
                rev,
            } => SessionStore::agent_access_set_in(
                tx,
                actor,
                agent,
                principal,
                permissions,
                rev,
                lookup,
            ),
            Self::Admission { state, rev } => {
                agent_owner::authorize_permission(tx, actor, agent, AgentPermission::Manage)?;
                workspace_writer::require_workspace_writer_for_session(tx, &session)?;
                let (next, changed) =
                    agent_owner::set_admission(tx, agent, rev, state.as_str(), source)?;
                if changed {
                    audit(
                        tx,
                        &session,
                        actor,
                        "agent.admission.changed",
                        serde_json::json!({"branch_id":branch,"state":state,"rev":next}),
                    )?;
                    agent.emit_change(tx, actor, agent_owner::Change::Admission)?;
                }
                Ok(next)
            }
        }
    }
}

/// Trusted Agent state mutation origin. A bound Actor must retain its
/// original Workspace writer epoch. Bare refs are unbound native callers;
/// the target's writer and permissions are always checked independently.
#[derive(Clone, Copy)]
pub struct AgentStateOrigin<'a> {
    pub(crate) reference: &'a str,
    pub(crate) writer_epoch: Option<u64>,
}

impl<'a> AgentStateOrigin<'a> {
    pub fn new(reference: &'a str, writer_epoch: Option<u64>) -> Self {
        Self {
            reference,
            writer_epoch,
        }
    }

    pub(crate) fn authorize_in(self, tx: &Connection, actor: &PrincipalId) -> Result<()> {
        let session = authorize_host_origin_in(tx, actor, self.reference)?;
        if let Some(epoch) = self.writer_epoch {
            workspace_writer::verify_writer_epoch_for_session(tx, &session, epoch)?;
        }
        Ok(())
    }
}

impl<'a, T: AsRef<str> + ?Sized> From<&'a T> for AgentStateOrigin<'a> {
    fn from(reference: &'a T) -> Self {
        Self::new(reference.as_ref(), None)
    }
}

/// Owner-only startup pin, not a runtime, disclosure or execution grant.
#[derive(PartialEq, Eq)]
pub struct LocalAgentStartup {
    binding: aw_agent_core::AgentExecutionBinding,
    writer_epoch: u64,
    scope: crate::store_scope::StoreScope,
}

impl LocalAgentStartup {
    pub fn binding(&self) -> &aw_agent_core::AgentExecutionBinding {
        &self.binding
    }

    pub fn writer_epoch(&self) -> u64 {
        self.writer_epoch
    }

    fn resolve_in(
        c: &Connection,
        actor: &PrincipalId,
        reference: &str,
        native_open_rev: Option<u64>,
    ) -> Result<Self> {
        let (session, branch, access) = agent_owner::view_for_ref(c, actor, reference)?;
        let key = agent_owner::AgentKey::new(&session, &branch);
        if !access.owner || !crate::principal_is_session_owner(c, &session, actor)? {
            return Err(Error::Denied(
                "local startup requires the original Agent and Session owner",
            ));
        }
        crate::context::authorize_tree(c, &session, actor)?;
        resources::project::require_active_agent_project(c, key)?;
        if !matches!(
            resources::session_target_in(c, &session)?,
            crate::SessionExecutionTarget::Local { .. }
        ) {
            return Err(Error::Denied(
                "Agent startup requires a local execution target",
            ));
        }
        let writer = workspace_writer::require_workspace_writer_for_session(c, &session)?;
        let viewer = crate::session_owner_user(c, &session)?;
        if crate::session_archived_in(c, &session, &viewer)? {
            return Err(Error::Denied(
                "restore the archived history before Agent startup",
            ));
        }
        if let Some(rev) = native_open_rev {
            if !access.effective_permissions.manage
                || agent_owner::lifecycle(c, key)?.0 != "open"
                || agent_owner::revision(c, key)? != rev
            {
                return Err(Error::Denied(
                    "native startup requires the current openable Agent revision",
                ));
            }
        } else {
            agent_owner::require_open_admission(c, key)?;
        }
        // Stock startup has no prepared native harness. Never substitute defaults.
        crate::harness_binding::current_constraint_in(c, actor, &session, &branch)?
            .require_prepared(None)?;
        Ok(Self {
            binding: aw_agent_core::AgentExecutionBinding::from_trusted_host(
                reference, session, branch,
            )?,
            writer_epoch: writer.writer_epoch,
            scope: crate::store_scope::StoreScope::load(c)?,
        })
    }

    pub(crate) fn require_current_in(&self, c: &Connection, actor: &PrincipalId) -> Result<()> {
        if *self != Self::resolve_in(c, actor, self.binding.canonical_ref(), None)? {
            return Err(Error::Conflict(
                "local Agent startup owner or writer changed",
            ));
        }
        Ok(())
    }
}

/// Only freshly accepted close may enter the live owner. A replay observes
/// the current lifecycle, never proof of cancellation or settlement.
pub enum AgentCloseAdmission {
    Accepted(AgentSnapshot),
    Replay(Option<AgentSnapshot>),
}

struct ChangeKey<'a> {
    actor: &'a PrincipalId,
    origin: AgentStateOrigin<'a>,
    target: &'a str,
    operation: &'static str,
    request_id: &'a str,
    fingerprint: String,
}

impl<'a> ChangeKey<'a> {
    fn new(
        actor: &'a PrincipalId,
        origin: AgentStateOrigin<'a>,
        reference: &'a str,
        operation: &'static str,
        request_id: &'a str,
        change: impl Serialize,
    ) -> Result<Self> {
        crate::label(request_id, 256)?;
        crate::label(origin.reference, 2048)?;
        crate::label(reference, 2048)?;
        let mut hash = Sha256::new();
        hash.update(b"aw-agent-change-semantics-v1\0");
        // The epoch fences fresh admission, not the original request identity.
        serde_json::to_writer(&mut hash, &(origin.reference, reference, change))
            .map_err(|_| Error::Storage("cannot encode Agent state change"))?;
        let fingerprint = format!("{:x}", hash.finalize());
        Ok(Self {
            actor,
            origin,
            target: if reference == "." {
                origin.reference
            } else {
                reference
            },
            operation,
            request_id,
            fingerprint,
        })
    }

    fn lookup_in(&self, tx: &Connection) -> Result<(String, Option<u64>)> {
        let user = user_for_principal(tx, self.actor)?
            .ok_or(Error::Denied("Agent manager unavailable"))?;
        let event = crate::durability::request_event_id(
            self.operation,
            b"aw-agent-change-request-v1\0",
            &user,
            self.request_id,
        )?;
        let prior: Option<(String, String, u64)> = db(tx
            .query_row(
                "SELECT CASE WHEN entity_type='agent' AND kind='agent.state.applied'
                    THEN entity_id END, json_extract(payload_json,'$.fingerprint'),
                    json_extract(payload_json,'$.rev')
             FROM commit_log WHERE event_id=?1",
                [&event],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional())?;
        let Some((recorded, original, rev)) = prior else {
            return Ok((event, None));
        };
        if original != self.fingerprint {
            return Err(Error::Conflict(
                "Agent request ID reused with different semantics",
            ));
        }
        if recorded != self.target || rev == 0 {
            return Err(Error::Storage(
                "Agent change receipt target or revision changed",
            ));
        }
        Ok((event, Some(rev)))
    }

    fn observe_in(&self, tx: &Connection, rev: u64) -> Result<Option<AgentSnapshot>> {
        match authorize_host_origin_in(tx, self.actor, self.origin.reference)
            .and_then(|_| snapshot_in(tx, self.actor, self.target))
        {
            Ok(snapshot) if snapshot.rev >= rev => Ok(Some(snapshot)),
            Ok(_) => Err(Error::Storage("Agent mutation revision regressed")),
            Err(Error::Denied(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn commit(
        &self,
        store: &SessionStore,
        apply: impl FnOnce(&Connection, &str) -> Result<u64>,
    ) -> Result<(bool, Option<AgentSnapshot>)> {
        let mut connection = store.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (event, prior) = self.lookup_in(&tx)?;
        let rev = if let Some(rev) = prior {
            rev
        } else {
            self.origin.authorize_in(&tx, self.actor)?;
            let rev = apply(&tx, self.target)?;
            crate::durability::commit_event_position_with_id(
                &tx,
                &event,
                &crate::durability::tx_id()?,
                "agent.state.applied",
                "agent",
                self.target,
                Some(self.actor),
                serde_json::json!({"sync_scope":"local","fingerprint":self.fingerprint,"rev":rev}),
            )?;
            rev
        };
        // Same cut, but commit even if an ACL change revoked the caller's View.
        let visible = self.observe_in(&tx, rev);
        db(tx.commit())?;
        if prior.is_none() {
            store.signal_event_wake();
        }
        Ok((prior.is_none(), visible?))
    }
}

fn authorize_host_origin_in(
    connection: &Connection,
    actor: &PrincipalId,
    origin_ref: &str,
) -> Result<String> {
    let (session, _, _) = agent_owner::view_for_ref(connection, actor, origin_ref)?;
    Ok(session)
}

impl SessionStore {
    pub(crate) fn host_agent_read<T>(
        &self,
        actor: &PrincipalId,
        origin_ref: &str,
        read: impl FnOnce(&Connection) -> Result<T>,
    ) -> Result<T> {
        self.read_agent_snapshot(|tx| {
            authorize_host_origin_in(tx, actor, origin_ref)?;
            read(tx)
        })
    }

    pub(crate) fn read_agent_snapshot<T>(
        &self,
        read: impl FnOnce(&Connection) -> Result<T>,
    ) -> Result<T> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let value = read(&tx)?;
        db(tx.commit())?;
        Ok(value)
    }

    /// Current origin and target access are checked in one read snapshot.
    pub fn host_agent_get(
        &self,
        actor: &PrincipalId,
        origin_ref: &str,
        canonical_ref: &str,
    ) -> Result<AgentSnapshot> {
        self.read_agent_snapshot(|tx| {
            let authority =
                crate::turn_observation::authorize_read_in(tx, actor, origin_ref, canonical_ref)?;
            exact_snapshot_in(tx, actor, canonical_ref, &authority).map(|(agent, _)| agent)
        })
    }

    /// Recheck disclosure of an already-read Agent without projecting a new
    /// snapshot. If the initial snapshot included a Turn, check its current
    /// retained disclosure too; no Turn result or answer is read.
    pub fn require_host_agent_view(
        &self,
        actor: &PrincipalId,
        origin_ref: &str,
        canonical_ref: &str,
        visible_turn: Option<u64>,
    ) -> Result<()> {
        self.require_host_agent_projection(actor, origin_ref, canonical_ref, visible_turn, false)
    }

    /// Recheck the original summary's visibility without reading the Queue,
    /// draft plan or a new Agent snapshot.
    pub fn require_host_agent_inspection(
        &self,
        actor: &PrincipalId,
        origin_ref: &str,
        inspection: &AgentInspection,
    ) -> Result<()> {
        self.require_host_agent_projection(
            actor,
            origin_ref,
            &inspection.agent.canonical_ref,
            inspection.agent.active_turn,
            inspection.work.is_some(),
        )
    }

    fn require_host_agent_projection(
        &self,
        actor: &PrincipalId,
        origin_ref: &str,
        canonical_ref: &str,
        visible_turn: Option<u64>,
        includes_work: bool,
    ) -> Result<()> {
        self.read_agent_snapshot(|tx| {
            let authority =
                crate::turn_observation::authorize_read_in(tx, actor, origin_ref, canonical_ref)?;
            crate::observation::require_job_fields_in(
                tx,
                actor,
                &authority,
                visible_turn,
                includes_work,
            )?;
            Ok(())
        })
    }

    pub fn host_agent_list(
        &self,
        actor: &PrincipalId,
        origin_ref: &str,
        project_ref: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<AgentSnapshot>> {
        self.host_agent_read(actor, origin_ref, |connection| {
            Self::agent_list_in(connection, actor, project_ref, after, limit)
        })
    }

    pub fn host_agent_edit<'a>(
        &self,
        actor: &PrincipalId,
        origin_ref: impl Into<AgentStateOrigin<'a>>,
        canonical_ref: &str,
        expected_rev: u64,
        title: &str,
    ) -> Result<AgentSnapshot> {
        self.change_agent(
            actor,
            Some(origin_ref.into()),
            canonical_ref,
            AgentStateChange::Edit {
                title,
                rev: expected_rev,
            },
            None,
        )
    }

    pub fn host_agent_admission<'a>(
        &self,
        actor: &PrincipalId,
        origin_ref: impl Into<AgentStateOrigin<'a>>,
        canonical_ref: &str,
        state: AgentAdmission,
        expected_rev: Option<u64>,
    ) -> Result<AgentSnapshot> {
        self.change_agent(
            actor,
            Some(origin_ref.into()),
            canonical_ref,
            AgentStateChange::Admission {
                state,
                rev: expected_rev,
            },
            None,
        )
    }

    pub fn host_agent_close_preflight<'a>(
        &self,
        actor: &PrincipalId,
        origin_ref: impl Into<AgentStateOrigin<'a>>,
        canonical_ref: &str,
        expected_rev: Option<u64>,
    ) -> Result<AgentSnapshot> {
        let origin = origin_ref.into();
        self.read_agent_snapshot(|connection| {
            origin.authorize_in(connection, actor)?;
            Self::agent_close_preflight_in(connection, actor, canonical_ref, expected_rev)
                .map(|(snapshot, ..)| snapshot)
        })
    }

    /// Origin access and target Control/CAS are checked at close admission.
    /// Returns that transaction's admission snapshot so the host can signal the
    /// accepted close before freshly authorizing final result disclosure.
    pub fn host_agent_request_close<'a>(
        &self,
        actor: &PrincipalId,
        origin_ref: impl Into<AgentStateOrigin<'a>>,
        canonical_ref: &str,
        expected_rev: Option<u64>,
    ) -> Result<AgentSnapshot> {
        self.agent_request_close_in(actor, Some(origin_ref.into()), canonical_ref, expected_rev)
    }

    pub fn host_agent_access_list(
        &self,
        actor: &PrincipalId,
        origin_ref: &str,
        canonical_ref: &str,
    ) -> Result<AgentAccessSnapshot> {
        self.host_agent_read(actor, origin_ref, |connection| {
            Self::agent_access_list_ref_in(connection, actor, canonical_ref)
        })
    }

    /// Same Manage check as access_list. A hidden or over-budget roster
    /// withholds the entire viewer count, never the authorized ACL itself.
    pub fn agent_access_with_audience<'a>(
        &self,
        caller: impl Into<resources::MetadataCaller<'a>>,
        canonical_ref: &str,
    ) -> Result<AgentAccessInspection> {
        caller.into().read(self, |tx, actor| {
            let (session, branch) = agent_owner::key_for_ref(tx, canonical_ref)?;
            let agent = agent_owner::AgentKey::new(&session, &branch);
            let access = agent_owner::access_snapshot(tx, actor, agent)?;
            let (domain, _) = principal_groups::principal_coordinates(&access.owner_ref)?;
            let audience = history_owner::current_agent_audience(tx, agent)?;
            let principals = audience.len();
            let ceiling = history_owner::source::session_ceiling(tx, &session)?;
            let active_viewers = match principal_groups::active_viewer_count(
                tx,
                actor,
                domain,
                audience,
                ceiling.as_deref(),
            ) {
                Ok(count) => Some(count),
                Err(Error::Denied(_) | Error::Limit(_)) => None,
                Err(error) => return Err(error),
            };
            Ok(AgentAccessInspection {
                canonical_ref: canonical_ref.to_owned(),
                access,
                audience: AgentAudienceSummary {
                    principals,
                    active_viewers,
                },
            })
        })
    }

    /// The original ACL update commits before returning the current snapshot.
    /// Revoking the caller's own access may therefore return a read denial after
    /// a successful mutation; that error must not imply the grant is unchanged.
    pub fn host_agent_access_set<'a>(
        &self,
        actor: &PrincipalId,
        origin_ref: impl Into<AgentStateOrigin<'a>>,
        canonical_ref: &str,
        principal_ref: &str,
        permissions: Option<AgentPermissions>,
        expected_rev: u64,
    ) -> Result<AgentSnapshot> {
        self.change_agent(
            actor,
            Some(origin_ref.into()),
            canonical_ref,
            AgentStateChange::AccessSet {
                principal: principal_ref,
                permissions,
                rev: expected_rev,
            },
            None,
        )
    }

    /// Pure authoritative Agent read by canonical ref.
    pub fn agent_get(&self, actor: &PrincipalId, canonical_ref: &str) -> Result<AgentSnapshot> {
        self.host_agent_get(actor, canonical_ref, canonical_ref)
    }

    /// Exact offline read with staged Input and Job summaries. No execution or
    /// payload reads. The selected Agent is also the read origin.
    pub fn agent_get_with_summaries(
        &self,
        actor: &PrincipalId,
        canonical_ref: &str,
    ) -> Result<AgentInspection> {
        self.host_agent_get_with_summaries(actor, canonical_ref, canonical_ref)
    }

    /// Resolve both Views and all summary disclosure gates in one snapshot.
    pub fn host_agent_get_with_summaries(
        &self,
        actor: &PrincipalId,
        origin_ref: &str,
        canonical_ref: &str,
    ) -> Result<AgentInspection> {
        self.read_agent_snapshot(|tx| {
            let authority =
                crate::turn_observation::authorize_read_in(tx, actor, origin_ref, canonical_ref)?;
            let (agent, work, _) =
                crate::observation::agent_with_activity_in(tx, actor, canonical_ref, &authority)?;
            let inputs = crate::agent_input_plan::summary_in(tx, &authority)?;
            Ok(AgentInspection {
                agent,
                inputs,
                work,
            })
        })
    }

    /// Project a trusted journal selection through the same Agent read.
    /// The branch is an exact ID, never a display name or a default.
    pub fn branch_agent_snapshot(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<AgentSnapshot> {
        self.read_agent_snapshot(|tx| {
            let key = agent_owner::AgentKey::new(session, branch);
            snapshot_in(tx, actor, &agent_owner::canonical_ref(tx, key)?)
        })
    }

    /// Resolve one existing local owner before loading configuration. An
    /// explicit native open revision permits preflight only, never activation.
    pub fn select_local_agent(
        &self,
        actor: &PrincipalId,
        reference: &str,
        native_open_rev: Option<u64>,
    ) -> Result<(crate::SessionInfo, LocalAgentStartup)> {
        self.read_agent_snapshot(|c| {
            let startup = LocalAgentStartup::resolve_in(c, actor, reference, native_open_rev)?;
            let session = crate::session_in(c, startup.binding.session_id())?;
            Ok((session, startup))
        })
    }

    /// Exact structural binding for trusted host composition, not an
    /// execution grant. Resolve through the original Agent owner.
    pub fn agent_execution_binding(
        &self,
        actor: &PrincipalId,
        canonical_ref: &str,
    ) -> Result<aw_agent_core::AgentExecutionBinding> {
        self.read_agent_snapshot(|connection| {
            let (session, branch, _) = agent_owner::view_for_ref(connection, actor, canonical_ref)?;
            aw_agent_core::AgentExecutionBinding::from_trusted_host(canonical_ref, session, branch)
        })
    }

    /// Bounded project-scoped Agent enumeration. after is the canonical ref
    /// returned by the previous page; rows are ordered by immutable creation key.
    pub fn agent_list(
        &self,
        actor: &PrincipalId,
        project_ref: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<AgentSnapshot>> {
        self.read_agent_snapshot(|tx| Self::agent_list_in(tx, actor, project_ref, after, limit))
    }

    fn agent_list_in(
        connection: &Connection,
        actor: &PrincipalId,
        project_ref: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<AgentSnapshot>> {
        if limit == 0 || limit > MAX_AGENT_LIST {
            return Err(Error::Limit("invalid Agent list limit"));
        }
        let project = parse_project_ref(project_ref)?;
        let (created, handle) = if let Some(reference) = after {
            let (session, branch) = agent_owner::key_for_ref_optional(connection, reference)?
                .ok_or(Error::Denied("Agent list cursor is unavailable"))?;
            agent_owner::authorize_permission(
                connection,
                actor,
                agent_owner::AgentKey::new(&session, &branch),
                AgentPermission::View,
            )
            .map_err(|error| match error {
                Error::Denied(_) => Error::Denied("Agent list cursor is unavailable"),
                other => other,
            })?;
            let cursor: Option<(i64, String, bool)> = db(connection
                .query_row(
                    "SELECT created_at,agent_handle,
                        domain_handle=?3 AND identity_handle=?4 AND project_handle=?5
                 FROM agent_state_current WHERE session_id=?1 AND branch_id=?2",
                    params![
                        session,
                        branch,
                        project.domain,
                        project.identity,
                        project.project
                    ],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional())?;
            let (created, handle, same_project) =
                cursor.ok_or(Error::Denied("Agent list cursor is unavailable"))?;
            if !same_project {
                return Err(Error::Denied(
                    "Agent list cursor belongs to another Project",
                ));
            }
            (created, handle)
        } else {
            (i64::MIN, String::new())
        };

        // Stop the index walk after enough visible rows, not after enough candidates.
        let mut query = db(connection.prepare_cached(
            "SELECT agent_handle FROM agent_state_current
             WHERE domain_handle=?1 AND identity_handle=?2 AND project_handle=?3
               AND (created_at,agent_handle)>(?4,?5)
             ORDER BY created_at,agent_handle",
        ))?;
        let mut rows = db(query.query(params![
            project.domain,
            project.identity,
            project.project,
            created,
            handle
        ]))?;
        let mut reference =
            canonical_agent_ref(&project.domain, &project.identity, &project.project, "");
        let prefix = reference.len();
        let mut out = Vec::with_capacity(limit);
        while out.len() < limit {
            let Some(row) = db(rows.next())? else { break };
            let handle = db(row.get_ref(0))?
                .as_str()
                .map_err(|_| Error::Storage("invalid Agent handle"))?;
            reference.truncate(prefix);
            reference.push_str(handle);
            match snapshot_in(connection, actor, &reference) {
                Ok(snapshot) => out.push(snapshot),
                Err(Error::Denied(_)) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(out)
    }

    /// Phase-1 host constructor cut. It supports fresh or exact-history Agent
    /// creation with source/current Project defaulting, reviewed same-user
    /// cross-Project redirect, private/inherited/custom access, and immutable
    /// Sandbox selection. Optional initial task custody is prepared before
    /// publication and the ordinary Pending queue fact commits atomically with
    /// the Agent. Cross-Project redirect requires an explicit destination
    /// Sandbox until Phase-3 materialization can implement truthful auto.
    pub fn agent_create(
        &self,
        actor: &PrincipalId,
        context: &AgentCreateContext,
        request: AgentCreateRequest,
    ) -> Result<AgentSnapshot> {
        self.agent_create_in(actor, context, request, None, None)
    }

    /// Original Queue ID from this Agent's immutable publication, not a live wake grant.
    pub fn agent_created_initial_task(
        &self,
        actor: &PrincipalId,
        reference: &str,
    ) -> Result<Option<String>> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let (session, branch) = agent_owner::key_for_ref(&tx, reference)?;
        agent_owner::authorize_permission(
            &tx,
            actor,
            agent_owner::AgentKey::new(&session, &branch),
            AgentPermission::Manage,
        )?;
        let mut query = db(tx.prepare(
            "SELECT json_extract(data_json,'$.initial_task') FROM audit
             WHERE session_id=?1 AND action='agent.created' AND json_extract(data_json,'$.branch_id')=?2
             AND json_extract(data_json,'$.ref')=?3 LIMIT 2",
        ))?;
        let mut rows = db(query.query(params![session, branch, reference]))?;
        let first = db(rows.next())?.ok_or(Error::Storage("missing original Agent publication"))?;
        let task = db(first.get(0))?;
        if db(rows.next())?.is_some() {
            return Err(Error::Storage("duplicate original Agent publication"));
        }
        Ok(task)
    }

    /// Authenticated host creation. A Control key shares send/cancel's namespace;
    /// otherwise use the request ID supplied by the trusted host. The writer
    /// epoch fences fresh work, not the identity or disclosure of prior facts.
    pub fn host_agent_create<'a, 'k>(
        &self,
        actor: &PrincipalId,
        origin: impl Into<AgentStateOrigin<'a>>,
        operation_key: impl Into<Option<&'k str>>,
        context: &AgentCreateContext,
        request: AgentCreateRequest,
    ) -> Result<AgentSnapshot> {
        let origin = origin.into();
        if context.current_agent_ref.as_deref() != Some(origin.reference) {
            return Err(Error::Denied(
                "host creation origin differs from its trusted context",
            ));
        }
        let key = operation_key.into();
        if key.is_none() && context.request_id.is_none() {
            return Err(Error::Denied(
                "host Agent creation requires a request identity",
            ));
        }
        self.agent_create_in(actor, context, request, key, Some(origin))
    }

    /// Separate live activation admission, including after publication replay.
    /// Recheck the exact destination writer after building the child Actor.
    pub fn host_agent_activation_writer(
        &self,
        actor: &PrincipalId,
        origin: AgentStateOrigin<'_>,
        target: &str,
    ) -> Result<u64> {
        self.read_agent_snapshot(|tx| {
            origin.authorize_in(tx, actor)?;
            let (session, branch, _) = agent_owner::view_for_ref(tx, actor, target)?;
            let child = agent_owner::AgentKey::new(&session, &branch);
            resources::project::require_active_agent_project(tx, child)?;
            if agent_owner::lifecycle(tx, child)?.0 != "open" {
                return Err(Error::Conflict("created Agent is no longer open"));
            }
            Ok(workspace_writer::require_workspace_writer_for_session(tx, &session)?.writer_epoch)
        })
    }

    fn agent_create_in(
        &self,
        actor: &PrincipalId,
        context: &AgentCreateContext,
        request: AgentCreateRequest,
        operation_key: Option<&str>,
        origin: Option<AgentStateOrigin<'_>>,
    ) -> Result<AgentSnapshot> {
        crate::validate_binding(&context.binding)?;
        validate_execution_site(&context.execution_site)?;
        let current_project = parse_project_ref(&context.current_project_ref)?;
        if request.task.as_deref().is_some_and(|task| {
            task.trim().is_empty() || task.len() > 64 * 1024 || task.contains('\0')
        }) {
            return Err(Error::Denied("invalid initial Agent task"));
        }
        let title = request.title.as_deref().unwrap_or("Agent");
        crate::label(title, 160)?;

        let source = request
            .from
            .as_deref()
            .map(|reference| canonical_history_source(context, reference))
            .transpose()?;
        let source_project = source.as_ref().map(|(_, _, project)| project.clone());
        let selected_project = if let Some(requested) = request.project.as_deref() {
            parse_project_ref(requested)?
        } else {
            source_project
                .clone()
                .unwrap_or_else(|| current_project.clone())
        };

        let redirected_from_source = source_project
            .as_ref()
            .is_some_and(|source_project| source_project != &selected_project);
        let redirected_from_current = selected_project != current_project;
        if redirected_from_current && matches!(request.sandbox, AgentSandboxSelection::Auto) {
            return Err(Error::Conflict(
                "cross-Project Agent creation requires an explicit destination Sandbox until Sandbox materialization is available",
            ));
        }
        let requested_sandbox = match &request.sandbox {
            AgentSandboxSelection::Auto => context.auto_sandbox_ref.as_deref(),
            AgentSandboxSelection::Existing(reference) => Some(reference.as_str()),
        };
        if matches!(request.access, AgentCreateAccess::Inherit)
            && !source
                .as_ref()
                .is_some_and(|(_, source_is_agent, _)| *source_is_agent)
        {
            return Err(Error::Denied(
                "access=inherit requires an Agent history source",
            ));
        }
        if let AgentCreateAccess::Custom(grants) = &request.access {
            validate_initial_custom_access(grants)?;
        }

        let host_operation = if let Some(key) = operation_key {
            let origin_ref = context.current_agent_ref.as_deref().ok_or(Error::Denied(
                "keyed Agent creation requires a bound current Agent",
            ))?;
            let fingerprint = agent_create_fingerprint(
                context,
                &request,
                source.as_ref().map(|(canonical, _, _)| canonical.as_str()),
                &selected_project,
                title,
            )?;
            let mut connection = self.connection()?;
            let tx = db(connection.transaction())?;
            let operation = crate::host_operation::HostCreateOperation::prepare(
                &tx,
                actor,
                origin_ref,
                key,
                fingerprint,
                request.task.is_some(),
            )?;
            let replay = operation.replay_in(&tx)?;
            db(tx.commit())?;
            if let Some(snapshot) = replay {
                return Ok(snapshot);
            }
            Some(operation)
        } else {
            None
        };
        let request_id = host_operation
            .as_ref()
            .map(crate::host_operation::HostCreateOperation::request_id)
            .or(context.request_id.as_deref());

        let prepared_task = if let Some(task) = request.task.as_deref() {
            if self.directory().is_none() {
                return Err(Error::Denied(
                    "task-bearing Agent creation requires persistent SecretStore custody",
                ));
            }
            let request_id = request_id.ok_or(Error::Denied(
                "task-bearing Agent creation requires a stable host request identity",
            ))?;
            validate_host_request_id(request_id)?;
            let current_agent = canonical_current_agent(context)?.ok_or(Error::Denied(
                "task-bearing Agent creation requires a bound current Agent",
            ))?;
            let parent_ref = current_agent.canonical();
            let fingerprint = agent_create_fingerprint(
                context,
                &request,
                source.as_ref().map(|(canonical, _, _)| canonical.as_str()),
                &selected_project,
                title,
            )?;

            let (parent_session, parent_branch, creator, destination_epoch) = {
                let mut connection = self.connection()?;
                let tx = db(connection.transaction())?;
                let (session, branch, _) = agent_owner::view_for_ref(&tx, actor, &parent_ref)?;
                if let Some(existing) =
                    agent_create_preparation_in(&tx, &session, &branch, request_id)?
                {
                    existing.require_actor(&tx, actor)?;
                    if existing.fingerprint != fingerprint {
                        return Err(Error::Denied(
                            "Agent create request identity was reused with changed semantics",
                        ));
                    }
                    if let Some(operation) = &host_operation {
                        let replay = operation.replay_in(&tx)?.ok_or(Error::Storage(
                            "keyed Agent creation lost its original origin locator",
                        ))?;
                        db(tx.commit())?;
                        return Ok(replay);
                    }
                    let replay = match existing.state {
                        AgentCreatePreparationState::Applied => {
                            let canonical = existing.result_ref.ok_or(Error::Storage(
                                "applied Agent create receipt lost its result ref",
                            ))?;
                            snapshot_in(&tx, actor, &canonical)?
                        }
                        AgentCreatePreparationState::Prepared
                        | AgentCreatePreparationState::Unknown
                        | AgentCreatePreparationState::Rejected => return Err(Error::Conflict(
                            "Agent create request is non-retryable; inspect its prepared receipt",
                        )),
                    };
                    db(tx.commit())?;
                    return Ok(replay);
                }
                if let Some(epoch) = origin.and_then(|o| o.writer_epoch) {
                    workspace_writer::verify_writer_epoch_for_session(&tx, &session, epoch)?;
                }
                let destination = authorize_project_create(&tx, actor, &selected_project)?;
                if let Some((canonical_source, _, _)) = source.as_ref() {
                    history_owner::preflight_canonical_history_source_in(
                        &tx,
                        actor,
                        canonical_source,
                    )?;
                    if redirected_from_source {
                        history_owner::authorize_canonical_history_share_in(
                            &tx,
                            actor,
                            canonical_source,
                        )?;
                    }
                }
                crate::sandbox_owner::preflight_initial_selection(
                    &tx,
                    actor,
                    &selected_project.domain,
                    &selected_project.identity,
                    &selected_project.project,
                    &context.binding,
                    requested_sandbox,
                )?;
                let creator = user_for_principal(&tx, actor)?
                    .ok_or(Error::Denied("Agent create caller unavailable"))?;
                db(tx.commit())?;
                (session, branch, creator, destination.writer_epoch)
            };

            let ids = resources::mint_session_candidate_ids()?;
            let initial_task =
                InitialTask::mint(request_id, &ids.session, task, &context.execution_site)?;
            let custody = initial_task.custody();
            let operation = ConstructionOperation::AgentCreate;
            let preparation = AgentCreatePreparation {
                operation,
                scope: operation.scope(
                    &creator,
                    agent_owner::AgentKey::new(&parent_session, &parent_branch),
                ),
                creator,
                parent_session_id: parent_session.clone(),
                parent_branch_id: parent_branch.clone(),
                request_id: request_id.to_owned(),
                fingerprint,
                state: AgentCreatePreparationState::Prepared,
                candidate: ConstructionCandidate::Agent {
                    session: ids.session,
                    root: ids.root,
                    branch: ids.branch,
                    sandbox: None,
                },
                task: Some(initial_task),
                sources: None,
                capture_boundary: None,
                restore_boundary: None,
                sandbox_boundary: None,
                result_ref: None,
                note: None,
            };

            {
                let mut connection = self.connection()?;
                let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
                authorize_project_create(&tx, actor, &selected_project)?
                    .require_epoch(destination_epoch)?;
                if let Some((canonical_source, _, _)) = source.as_ref() {
                    history_owner::preflight_canonical_history_source_in(
                        &tx,
                        actor,
                        canonical_source,
                    )?;
                    if redirected_from_source {
                        history_owner::authorize_canonical_history_share_in(
                            &tx,
                            actor,
                            canonical_source,
                        )?;
                    }
                }
                crate::sandbox_owner::preflight_initial_selection(
                    &tx,
                    actor,
                    &selected_project.domain,
                    &selected_project.identity,
                    &selected_project.project,
                    &context.binding,
                    requested_sandbox,
                )?;
                let (session, branch, _) = agent_owner::view_for_ref(&tx, actor, &parent_ref)?;
                if session != parent_session || branch != parent_branch {
                    return Err(Error::Conflict(
                        "current Agent identity changed before create preparation",
                    ));
                }
                if let Some(epoch) = origin.and_then(|o| o.writer_epoch) {
                    workspace_writer::verify_writer_epoch_for_session(&tx, &session, epoch)?;
                }
                construction_receipt::claim_in(
                    &tx,
                    actor,
                    &self.inner.source_drivers,
                    self.inner.source_limit,
                    &preparation,
                )?;
                if let Some(operation) = &host_operation {
                    let ids = preparation.candidate.agent_ids()?;
                    operation.record_in(&tx, &ids.session, &ids.branch)?;
                }
                db(tx.commit())?;
            }

            if let Err(error) = self.write_prepared_queue_custody(&custody, task) {
                let note = error.to_string().chars().take(2048).collect::<String>();
                if self.discard_prepared_queue_custody(&custody).is_ok() {
                    let _ = persist_agent_create_preparation_transition(
                        self,
                        actor,
                        &parent_session,
                        &parent_branch,
                        &preparation,
                        AgentCreatePreparationState::Rejected,
                        Some(note),
                    );
                    return Err(error);
                }
                let _ = persist_agent_create_preparation_transition(
                    self,
                    actor,
                    &parent_session,
                    &parent_branch,
                    &preparation,
                    AgentCreatePreparationState::Unknown,
                    Some(note),
                );
                return Err(Error::Conflict(
                    "Agent create task custody outcome requires inspection",
                ));
            }
            if let Err(error) = self.verify_prepared_queue_custody(&custody) {
                let note = error.to_string().chars().take(2048).collect::<String>();
                let state = if self.discard_prepared_queue_custody(&custody).is_ok() {
                    AgentCreatePreparationState::Rejected
                } else {
                    AgentCreatePreparationState::Unknown
                };
                let _ = persist_agent_create_preparation_transition(
                    self,
                    actor,
                    &parent_session,
                    &parent_branch,
                    &preparation,
                    state,
                    Some(note),
                );
                return Err(error);
            }
            Some((preparation, custody, destination_epoch))
        } else {
            None
        };

        let reject_precommit = |error: Error| -> Error {
            if let Some((preparation, custody, _)) = &prepared_task {
                reject_prepared_agent_create(
                    self,
                    actor,
                    &preparation.parent_session_id,
                    &preparation.parent_branch_id,
                    preparation,
                    custody,
                    error,
                )
            } else {
                error
            }
        };

        let mut connection = self.connection().map_err(&reject_precommit)?;
        let begin = db(connection.transaction_with_behavior(TransactionBehavior::Immediate));
        // Task rejection/uncertainty re-enters the Store. Release the original
        // connection before settling its preparation, including on begin failure.
        if begin.is_err() {
            let error = begin.expect_err("failed transaction");
            drop(connection);
            return Err(reject_precommit(error));
        }
        let tx = begin?;
        let publication = (|| -> Result<String> {
            if let Some(operation) = &host_operation {
                operation.authorize_in(&tx)?;
            }
            if prepared_task.is_none() {
                if let Some(operation) = &host_operation {
                    if let Some(snapshot) = operation.replay_in(&tx)? {
                        return Ok(snapshot.canonical_ref);
                    }
                }
            }
            // Control owns keyed publication via its locator. A bound
            // host request without a task shares its ID with task custody.
            let mut atomic = None;
            if let (None, Some(id), Some(origin)) = (
                &request.task,
                request_id,
                context.current_agent_ref.as_deref(),
            ) {
                validate_host_request_id(id)?;
                let (session, branch) = agent_owner::key_for_ref(&tx, origin)?;
                let prior = agent_create_preparation_in(&tx, &session, &branch, id)?;
                if host_operation.is_none() {
                    let parent = agent_owner::AgentKey::new(&session, &branch);
                    agent_owner::authorize_permission(&tx, actor, parent, AgentPermission::View)?;
                    let fingerprint = agent_create_fingerprint(
                        context,
                        &request,
                        request.from.as_deref(),
                        &selected_project,
                        title,
                    )?;
                    if let Some(prior) = prior {
                        prior.require_actor(&tx, actor)?;
                        if prior.task.is_some()
                            || prior.fingerprint != fingerprint
                            || prior.state != AgentCreatePreparationState::Applied
                        {
                            return Err(Error::Conflict(
                                "Agent create request is non-retryable; inspect its prepared receipt",
                            ));
                        }
                        let reference = prior.result_ref.as_deref().ok_or(Error::Storage(
                            "applied Agent create receipt lost its result ref",
                        ))?;
                        construction_receipt::require_published_candidate_in(
                            &tx, &prior, reference,
                        )?;
                        return Ok(reference.to_owned());
                    }
                    let creator = user_for_principal(&tx, actor)?
                        .ok_or(Error::Denied("Agent create caller unavailable"))?;
                    atomic = Some((session, branch, creator, id, fingerprint));
                } else if prior.is_some() {
                    return Err(Error::Conflict(
                        "Agent creation already has construction custody",
                    ));
                }
            }

            // A prepared task may have spent time outside the Store. Recheck
            // origin disclosure and both independent writers before publication.
            if let Some(origin) = origin {
                origin.authorize_in(&tx, actor)?;
            } else if let Some((preparation, ..)) = &prepared_task {
                agent_owner::authorize_permission(
                    &tx,
                    actor,
                    preparation.origin(),
                    AgentPermission::View,
                )?;
            }
            let destination = authorize_project_create(&tx, actor, &selected_project)?;
            if let Some((.., epoch)) = &prepared_task {
                destination.require_epoch(*epoch)?;
            }
            let allocation = resources::AgentAllocation {
                worktree: None,
                ids: match &prepared_task {
                    Some((preparation, ..)) => preparation.candidate.agent_ids()?,
                    None => resources::mint_session_candidate_ids()?,
                },
                harness: request
                    .harness_revision
                    .as_ref()
                    .map(|revision| {
                        crate::harness::creation_candidate_in(
                            &tx,
                            actor,
                            &selected_project,
                            revision,
                        )
                    })
                    .transpose()?,
            };
            let owner = stable_user_principal(&selected_project.identity)?;
            let (session, branch) =
                if let Some((canonical_source, source_is_agent, _)) = source.as_ref() {
                    let fork_access = match &request.access {
                        AgentCreateAccess::Private => AgentHistoryForkAccess::Private,
                        AgentCreateAccess::Custom(grants) => {
                            AgentHistoryForkAccess::Custom(grants.clone())
                        }
                        AgentCreateAccess::Inherit if *source_is_agent => {
                            AgentHistoryForkAccess::Inherit
                        }
                        AgentCreateAccess::Inherit => {
                            return Err(Error::Denied(
                                "access=inherit requires an Agent history source, not a Turn",
                            ))
                        }
                    };
                    history_owner::create_agent_from_history_ref_in_project(
                        &tx,
                        actor,
                        canonical_source,
                        title,
                        &context.binding,
                        fork_access,
                        &owner,
                        &selected_project.project,
                        allocation,
                    )?
                } else {
                    resources::create_in_workspace_with_ids_and_sandbox_tx(
                        &tx,
                        &owner,
                        title,
                        &context.binding,
                        &selected_project.project,
                        None,
                        allocation,
                        None,
                    )?
                };

            let selected_sandbox = crate::sandbox_owner::select_initial_agent_sandbox(
                &tx,
                actor,
                &session.id,
                &branch.id,
                requested_sandbox,
            )?;

            // Exact-history construction already installed the complete
            // custom ACL and its initial HistoryGrant together.
            if source.is_none() {
                if let AgentCreateAccess::Custom(grants) = &request.access {
                    install_initial_custom_access(&tx, actor, &session.id, &branch.id, grants)?;
                }
            }

            if let Some((preparation, ..)) = &prepared_task {
                let ids = preparation.candidate.agent_ids()?;
                if session.id != ids.session || branch.id != ids.branch {
                    return Err(Error::Conflict(
                        "published Agent identity differs from prepared candidate",
                    ));
                }
                preparation
                    .initial_task()?
                    .publish_in(&tx, &owner, &session.id, &branch.id)?;
            }

            let canonical = db(tx.query_row(
                "SELECT '/d:' || domain_handle || '/i:' || identity_handle ||
                        '/p:' || project_handle || '/a:' || agent_handle
                 FROM agent_state_current WHERE session_id=?1 AND branch_id=?2",
                params![session.id, branch.id],
                |row| row.get::<_, String>(0),
            ))?;
            if request.harness_revision.is_some() {
                // Authorize the constructed destination with its final ACL, before
                // publication. No existing-Agent binding or readiness transition.
                crate::harness::authorize_origin(&tx, actor, &canonical, true)?;
                let target = agent_owner::AgentKey::new(&session.id, &branch.id);
                agent_owner::authorize_permission(&tx, actor, target, AgentPermission::Manage)?;
            }
            let public_creation = serde_json::json!({
                "branch_id":branch.id,
                "ref":canonical,
                "from":request.from,
                "project":selected_project.canonical(),
                "access":request.access,
                "sandbox":selected_sandbox,
                "initial_task":prepared_task.as_ref().and_then(|(preparation,..)| preparation.task.as_ref().map(|task| task.queue_request_id.as_str())),
            });
            if let Some(operation) = &host_operation {
                let mut private_creation = public_creation.clone();
                private_creation["host_operation"] = operation.publication_identity();
                crate::audit_with_security_metadata(
                    &tx,
                    &session.id,
                    actor,
                    "agent.created",
                    private_creation,
                    Some(public_creation),
                )?;
                if prepared_task.is_none() {
                    operation.record_in(&tx, &session.id, &branch.id)?;
                }
            } else {
                audit(&tx, &session.id, actor, "agent.created", public_creation)?;
            }
            if let Some((preparation, ..)) = &prepared_task {
                transition_agent_create_preparation(
                    &tx,
                    actor,
                    &preparation.parent_session_id,
                    &preparation.parent_branch_id,
                    preparation,
                    AgentCreatePreparationState::Applied,
                    Some(canonical.clone()),
                    None,
                )?;
            }
            if let Some((parent_session, parent_branch, creator, request_id, fingerprint)) = atomic
            {
                let operation = ConstructionOperation::AgentCreate;
                let receipt = AgentCreatePreparation {
                    operation,
                    scope: operation.scope(
                        &creator,
                        agent_owner::AgentKey::new(&parent_session, &parent_branch),
                    ),
                    creator,
                    parent_session_id: parent_session,
                    parent_branch_id: parent_branch,
                    request_id: request_id.to_owned(),
                    fingerprint,
                    state: AgentCreatePreparationState::Applied,
                    candidate: ConstructionCandidate::Agent {
                        session: session.id,
                        root: session.root_node,
                        branch: branch.id,
                        sandbox: Some(selected_sandbox),
                    },
                    task: None,
                    sources: None,
                    capture_boundary: None,
                    restore_boundary: None,
                    sandbox_boundary: None,
                    result_ref: Some(canonical.clone()),
                    note: None,
                };
                construction_receipt::record_atomic_agent_in(&tx, actor, &receipt)?;
            }
            Ok(canonical)
        })();

        let canonical = match publication {
            Ok(canonical) => canonical,
            Err(error) => {
                drop(tx);
                drop(connection);
                return Err(reject_precommit(error));
            }
        };
        // A failed projection must not undo an applied publication or its receipt.
        let snapshot = snapshot_in(&tx, actor, &canonical);
        if let Err(error) = db(tx.commit()) {
            drop(connection);
            if let Some((preparation, ..)) = &prepared_task {
                return Err(mark_agent_create_preparation_unknown(
                    self,
                    actor,
                    &preparation.parent_session_id,
                    &preparation.parent_branch_id,
                    preparation,
                    &error,
                ));
            }
            return Err(error);
        }
        snapshot
    }

    pub fn agent_edit(
        &self,
        actor: &PrincipalId,
        canonical_ref: &str,
        expected_rev: u64,
        title: &str,
    ) -> Result<AgentSnapshot> {
        self.change_agent(
            actor,
            None,
            canonical_ref,
            AgentStateChange::Edit {
                title,
                rev: expected_rev,
            },
            None,
        )
    }

    fn change_agent(
        &self,
        actor: &PrincipalId,
        origin: Option<AgentStateOrigin<'_>>,
        target: &str,
        change: AgentStateChange<'_>,
        source: Option<&crate::SandboxExecution>,
    ) -> Result<AgentSnapshot> {
        let guard = crate::sandbox_owner::execution::read(source, self)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if let Some(origin) = origin {
            origin.authorize_in(&tx, actor)?;
        }
        change.apply_in(
            &tx,
            actor,
            target,
            guard.as_ref(),
            PrincipalLookup::RegisterKnownUser,
        )?;
        // Observe the written revision, but commit even if the caller removed its own View.
        let snapshot = snapshot_in(&tx, actor, target);
        self.commit_and_wake(tx)?;
        snapshot
    }

    /// Replay-safe offline change. The exact Agent is both origin and target.
    /// Fresh grants require an existing Domain principal; no user registration.
    /// As for bound changes, a withheld snapshot acknowledges the original effect.
    pub fn agent_change_keyed(
        &self,
        actor: &PrincipalId,
        reference: &aw_control::AgentRef,
        change: AgentStateChange<'_>,
        request_id: &str,
    ) -> Result<Option<AgentSnapshot>> {
        match change {
            AgentStateChange::Admission { rev: None, .. } => {
                return Err(Error::Denied(
                    "offline admission requires the Agent revision",
                ));
            }
            AgentStateChange::AccessSet {
                permissions: Some(grant),
                ..
            } if grant.is_empty() => {
                return Err(Error::Denied("empty Agent grant; remove access explicitly"));
            }
            _ => {}
        }
        self.apply_agent_change_keyed(
            actor,
            reference.into(),
            reference.as_str(),
            change,
            request_id,
            PrincipalLookup::Existing,
        )
    }

    /// Bind a host change to its existing authenticated envelope. A successful
    /// no-op consumes the same identity as a change. None is an opaque
    /// acknowledgement, never permission to repeat a hidden mutation.
    pub fn host_agent_change_keyed<'a>(
        &self,
        actor: &PrincipalId,
        origin: impl Into<AgentStateOrigin<'a>>,
        reference: &str,
        change: AgentStateChange<'_>,
        request_id: &str,
    ) -> Result<Option<AgentSnapshot>> {
        self.apply_agent_change_keyed(
            actor,
            origin.into(),
            reference,
            change,
            request_id,
            PrincipalLookup::RegisterKnownUser,
        )
    }

    fn apply_agent_change_keyed(
        &self,
        actor: &PrincipalId,
        origin: AgentStateOrigin<'_>,
        reference: &str,
        change: AgentStateChange<'_>,
        request_id: &str,
        lookup: PrincipalLookup,
    ) -> Result<Option<AgentSnapshot>> {
        let operation = match change {
            AgentStateChange::Edit { title, .. } => {
                crate::label(title, 160)?;
                "agent-edit"
            }
            AgentStateChange::Admission { .. } => "agent-admission",
            AgentStateChange::AccessSet { principal, .. } => {
                crate::label(principal, 2048)?;
                "agent-access-set"
            }
        };
        let key = ChangeKey::new(actor, origin, reference, operation, request_id, change)?;
        let (_, snapshot) = key.commit(self, |tx, target| {
            change.apply_in(tx, actor, target, None, lookup)
        })?;
        Ok(snapshot)
    }

    /// Admit close once, separately from cancellation and terminal settlement.
    /// Check the host route only after Control and CAS, outside the Store lock.
    pub fn host_agent_request_close_keyed<'a>(
        &self,
        actor: &PrincipalId,
        origin: impl Into<AgentStateOrigin<'a>>,
        reference: &str,
        expected_rev: Option<u64>,
        request_id: &str,
        check_route: impl FnOnce(&AgentSnapshot) -> Result<()>,
    ) -> Result<AgentCloseAdmission> {
        self.host_agent_admit_close(
            actor,
            origin.into(),
            reference,
            expected_rev,
            Some(request_id),
            check_route,
        )
    }

    /// Pin the target writer and Control generation across unlocked route
    /// selection. A failed handoff after commit leaves the admission intact.
    pub fn host_agent_admit_close(
        &self,
        actor: &PrincipalId,
        origin: AgentStateOrigin<'_>,
        reference: &str,
        expected_rev: Option<u64>,
        request_id: Option<&str>,
        check_route: impl FnOnce(&AgentSnapshot) -> Result<()>,
    ) -> Result<AgentCloseAdmission> {
        let key = request_id
            .map(|id| ChangeKey::new(actor, origin, reference, "agent-close", id, expected_rev))
            .transpose()?;
        let target = if reference == "." {
            origin.reference
        } else {
            reference
        };
        let (current, session, branch, epoch, scope) = {
            let mut connection = self.connection()?;
            let tx = db(connection.transaction())?;
            if let Some(key) = &key {
                if let (_, Some(rev)) = key.lookup_in(&tx)? {
                    return key.observe_in(&tx, rev).map(AgentCloseAdmission::Replay);
                }
            }
            origin.authorize_in(&tx, actor)?;
            let (current, session, branch) =
                Self::agent_close_preflight_in(&tx, actor, target, expected_rev)?;
            let writer = workspace_writer::require_workspace_writer_for_session(&tx, &session)?;
            (
                current,
                session,
                branch,
                writer.writer_epoch,
                crate::store_scope::StoreScope::load(&tx)?,
            )
        };
        let check_target = |tx: &Connection| {
            let agent = agent_owner::AgentKey::new(&session, &branch);
            workspace_writer::verify_writer_epoch_for_session(tx, &session, epoch)?;
            if crate::store_scope::StoreScope::load(tx)? != scope
                || agent_owner::authorize_permission(tx, actor, agent, AgentPermission::Control)?
                    .access_generation
                    != current.access_generation
            {
                return Err(Error::Conflict(
                    "Agent close authority changed during handoff",
                ));
            }
            Ok(())
        };
        let ready = check_route(&current);
        let admit = |tx: &Connection, target: &str| {
            ready?;
            check_target(tx)?;
            Self::request_close_in(tx, actor, target, expected_rev)
        };
        // A racing admission wins even if its live route has just disappeared.
        let admitted = if let Some(key) = key {
            match key.commit(self, |tx, target| admit(tx, target).map(|(rev, _)| rev))? {
                (false, prior) => return Ok(AgentCloseAdmission::Replay(prior)),
                (true, Some(snapshot)) => snapshot,
                (true, None) => return Err(Error::Storage("Agent close admission lost View")),
            }
        } else {
            let mut connection = self.connection()?;
            let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
            origin.authorize_in(&tx, actor)?;
            let (_, changed) = admit(&tx, target)?;
            let snapshot = snapshot_in(&tx, actor, target)?;
            db(tx.commit())?;
            if changed {
                self.signal_event_wake();
            }
            snapshot
        };
        if admitted.lifecycle != AgentLifecycle::Closed {
            self.read_agent_snapshot(|tx| {
                origin.authorize_in(tx, actor)?;
                check_target(tx)
            })?;
        }
        Ok(AgentCloseAdmission::Accepted(admitted))
    }

    pub fn agent_admission(
        &self,
        actor: &PrincipalId,
        canonical_ref: &str,
        state: AgentAdmission,
        expected_rev: Option<u64>,
    ) -> Result<AgentSnapshot> {
        self.change_agent(
            actor,
            None,
            canonical_ref,
            AgentStateChange::Admission {
                state,
                rev: expected_rev,
            },
            None,
        )
    }

    /// Explicit Manage operation under the actual live source execution
    /// decision. A configured route or persisted grant alone cannot reopen.
    pub fn agent_open_with_source(
        &self,
        manager: &PrincipalId,
        expected_rev: u64,
        source: &crate::SandboxExecution,
    ) -> Result<AgentSnapshot> {
        self.change_agent(
            manager,
            None,
            source.agent().canonical_ref(),
            AgentStateChange::Admission {
                state: AgentAdmission::Open,
                rev: Some(expected_rev),
            },
            Some(source),
        )
    }

    /// Read-only host close preflight. This prevents live-runtime topology from
    /// becoming observable to a caller that lacks Agent control, while the
    /// later request transaction still revalidates the same authority/revision
    /// at the actual lifecycle linearization point.
    pub fn agent_close_preflight(
        &self,
        actor: &PrincipalId,
        canonical_ref: &str,
        expected_rev: Option<u64>,
    ) -> Result<AgentSnapshot> {
        self.read_agent_snapshot(|tx| {
            Self::agent_close_preflight_in(tx, actor, canonical_ref, expected_rev)
                .map(|(snapshot, ..)| snapshot)
        })
    }

    fn agent_close_preflight_in(
        connection: &Connection,
        actor: &PrincipalId,
        canonical_ref: &str,
        expected_rev: Option<u64>,
    ) -> Result<(AgentSnapshot, String, String)> {
        let (session, branch, access) =
            agent_owner::view_for_ref(connection, actor, canonical_ref)?;
        access
            .effective_permissions
            .require(AgentPermission::Control)?;
        let agent = agent_owner::AgentKey::new(&session, &branch);
        let (snapshot, _) = snapshot_for_view_in(connection, actor, canonical_ref, agent, access)?;
        if expected_rev.is_some_and(|expected| snapshot.rev != expected) {
            return Err(Error::Conflict("stale Agent revision"));
        }
        Ok((snapshot, session, branch))
    }

    /// Lower close lifecycle seam for the live host. This atomically fences
    /// future admission and records the close request, but deliberately does not
    /// fabricate runtime cancellation/settlement; the outer live host must pair
    /// it with the existing factual control owners before advertising full
    /// agent.close completion.
    pub fn agent_request_close(
        &self,
        actor: &PrincipalId,
        canonical_ref: &str,
        expected_rev: Option<u64>,
    ) -> Result<AgentSnapshot> {
        self.agent_request_close_in(actor, None, canonical_ref, expected_rev)
    }

    fn agent_request_close_in(
        &self,
        actor: &PrincipalId,
        origin: Option<AgentStateOrigin<'_>>,
        canonical_ref: &str,
        expected_rev: Option<u64>,
    ) -> Result<AgentSnapshot> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if let Some(origin) = origin {
            origin.authorize_in(&tx, actor)?;
        }
        let (_, changed) = Self::request_close_in(&tx, actor, canonical_ref, expected_rev)?;
        let admitted = snapshot_in(&tx, actor, canonical_ref)?;
        db(tx.commit())?;
        if changed {
            self.signal_event_wake();
        }
        Ok(admitted)
    }

    fn request_close_in(
        tx: &Connection,
        actor: &PrincipalId,
        canonical_ref: &str,
        expected_rev: Option<u64>,
    ) -> Result<(u64, bool)> {
        let (session, branch) = agent_owner::key_for_ref(tx, canonical_ref)?;
        let agent = agent_owner::AgentKey::new(&session, &branch);
        agent_owner::authorize_permission(tx, actor, agent, AgentPermission::Control)?;
        workspace_writer::require_workspace_writer_for_session(tx, &session)?;
        let before = agent_owner::revision(tx, agent)?;
        if expected_rev.is_some_and(|expected| expected != before) {
            return Err(Error::Conflict("stale Agent revision"));
        }
        if !agent_owner::request_close(tx, agent, Some(actor))? {
            return Ok((before, false));
        }
        let rev = before + 1;
        audit(
            tx,
            &session,
            actor,
            "agent.close_requested",
            serde_json::json!({"branch_id":branch, "rev":rev}),
        )?;
        agent.emit_change(tx, actor, agent_owner::Change::Lifecycle)?;
        Ok((rev, true))
    }

    /// Lower terminal-close seam for the live host.
    ///
    /// The caller must already have driven every non-Store factual owner
    /// (finite Jobs, Processes, etc.) to terminal/quiescent state. This
    /// transaction independently checks durable Turn, Input, Control,
    /// finite exposure and source custody before publishing `closed`.
    pub fn agent_finish_close<'a>(
        &self,
        actor: &PrincipalId,
        owner: impl Into<AgentStateOrigin<'a>>,
    ) -> Result<AgentSnapshot> {
        let owner = owner.into();
        let canonical_ref = owner.reference;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (session, branch, access) = agent_owner::view_for_ref(&tx, actor, canonical_ref)?;
        access
            .effective_permissions
            .require(AgentPermission::Control)?;
        let agent = agent_owner::AgentKey::new(&session, &branch);
        // Closing changes lifecycle, not the caller's ACL.
        let snapshot = || {
            snapshot_for_view_in(&tx, actor, canonical_ref, agent, access)
                .map(|(snapshot, _)| snapshot)
        };
        let (lifecycle, _) = agent_owner::lifecycle(&tx, agent)?;
        if lifecycle == "closed" {
            let closed = snapshot();
            db(tx.commit())?;
            return closed;
        }
        if lifecycle != "closing" {
            return Err(Error::Conflict(
                "Agent terminal close requires an existing close request",
            ));
        }
        let writer = workspace_writer::require_workspace_writer_for_session(&tx, &session)?;
        if let Some(epoch) = owner.writer_epoch {
            writer.require_epoch(epoch)?;
        }
        crate::subagents::require_detached_in(&tx, agent)?;
        let before = agent_owner::revision(&tx, agent)?;
        if !agent_owner::close(&tx, agent, actor)? {
            return Err(Error::Conflict("Agent terminal close did not apply"));
        }
        audit(
            &tx,
            &session,
            actor,
            "agent.closed",
            serde_json::json!({
                "branch_id":branch,
                "rev":before.saturating_add(1),
            }),
        )?;
        crate::subagents::emit_lifecycle_in(&tx, canonical_ref, agent, Some(actor))?;
        let closed = snapshot();
        self.commit_and_wake(tx)?;
        closed
    }

    pub fn agent_access_list_ref(
        &self,
        actor: &PrincipalId,
        canonical_ref: &str,
    ) -> Result<AgentAccessSnapshot> {
        self.read_agent_snapshot(|tx| Self::agent_access_list_ref_in(tx, actor, canonical_ref))
    }

    fn agent_access_list_ref_in(
        connection: &Connection,
        actor: &PrincipalId,
        canonical_ref: &str,
    ) -> Result<AgentAccessSnapshot> {
        let (session, branch) = agent_owner::key_for_ref(connection, canonical_ref)?;
        agent_owner::access_snapshot(
            connection,
            actor,
            agent_owner::AgentKey::new(&session, &branch),
        )
    }

    pub fn agent_access_set_ref(
        &self,
        actor: &PrincipalId,
        canonical_ref: &str,
        principal_ref: &str,
        permissions: Option<AgentPermissions>,
        expected_rev: u64,
    ) -> Result<AgentSnapshot> {
        self.change_agent(
            actor,
            None,
            canonical_ref,
            AgentStateChange::AccessSet {
                principal: principal_ref,
                permissions,
                rev: expected_rev,
            },
            None,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SecretStore;
    use aw_store_api::SessionBackend;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    struct PrivateTemp(PathBuf);

    impl PrivateTemp {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "aw-agent-create-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            aw_platform::ensure_private_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for PrivateTemp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn binding() -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from("/tmp"),
            tool_root: PathBuf::from("/tmp"),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    #[test]
    fn close_handoff_lost_after_admission_never_repeats_the_controller_call() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let (session, branch) = store.create(&actor, "handoff", binding()).unwrap();
        let target = store
            .branch_agent_snapshot(&actor, &session.id, &branch.id)
            .unwrap();
        let epoch = store
            .workspace_writer(&actor, None, &session.workspace_id)
            .unwrap()
            .writer_epoch;
        store
            .connection()
            .unwrap()
            .execute_batch(
                "CREATE TEMP TRIGGER handoff AFTER INSERT ON audit
             WHEN NEW.action='agent.close_requested' BEGIN
               UPDATE workspace_writer_state SET writer_epoch=writer_epoch+1;
             END;",
            )
            .unwrap();
        let origin = AgentStateOrigin::new(&target.canonical_ref, Some(epoch));
        let admit = |check: fn(&AgentSnapshot) -> Result<()>| {
            store.host_agent_request_close_keyed(
                &actor,
                origin,
                ".",
                Some(target.rev),
                "handoff",
                check,
            )
        };
        assert!(matches!(admit(|_| Ok(())), Err(Error::Conflict(_))));
        let AgentCloseAdmission::Replay(Some(closing)) =
            admit(|_| panic!("must not select again")).unwrap()
        else {
            panic!("admission must survive handoff");
        };
        assert_eq!(closing.lifecycle, AgentLifecycle::Closing);
        assert!(matches!(
            store.agent_finish_close(&actor, origin),
            Err(Error::Conflict(_))
        ));
    }

    #[test]
    fn host_agent_state_shell_creates_reads_edits_and_fences_future_admission() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("internal:fixture:host-agent").unwrap();
        let (root, branch) = store.create(&actor, "root", binding()).unwrap();
        let root_binding = store.agent_binding(&actor, &root.id, &branch.id).unwrap();
        let root_ref = canonical_agent_ref(
            &root_binding.domain_handle,
            &root_binding.identity_handle,
            &root_binding.project_handle,
            &root_binding.agent_handle,
        );
        let project_ref = format!(
            "/d:{}/i:{}/p:{}",
            root_binding.domain_handle, root_binding.identity_handle, root_binding.project_handle
        );
        let root_sandbox = store
            .agent_get(&actor, &root_ref)
            .unwrap()
            .sandbox_ref
            .expect("root Agent must have a Sandbox");
        let context = AgentCreateContext {
            current_project_ref: project_ref.clone(),
            current_agent_ref: Some(root_ref.clone()),
            binding: binding(),
            auto_sandbox_ref: Some(root_sandbox.clone()),
            request_id: None,
            execution_site: "local".into(),
        };

        let created = store
            .agent_create(
                &actor,
                &context,
                AgentCreateRequest {
                    title: Some("host child".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(created.title, "host child");
        assert_eq!(created.lifecycle, AgentLifecycle::Open);
        assert_eq!(created.admission, AgentAdmission::Open);
        assert_ne!(created.canonical_ref, root_ref);
        assert_eq!(created.sandbox_ref.as_deref(), Some(root_sandbox.as_str()));

        let explicit = store
            .sandbox_create_fresh(&actor, &project_ref, &binding())
            .unwrap();
        let explicit_child = store
            .agent_create(
                &actor,
                &context,
                AgentCreateRequest {
                    title: Some("explicit sandbox child".into()),
                    sandbox: AgentSandboxSelection::Existing(explicit.canonical_ref.clone()),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(
            explicit_child.sandbox_ref.as_deref(),
            Some(explicit.canonical_ref.as_str())
        );

        let mut other_layout = binding();
        other_layout.working_directory = PathBuf::from("/var/tmp");
        other_layout.tool_root = PathBuf::from("/var/tmp");
        let incompatible = store
            .sandbox_create_fresh(&actor, &project_ref, &other_layout)
            .unwrap();
        assert!(matches!(
            store.agent_create(
                &actor,
                &context,
                AgentCreateRequest {
                    title: Some("wrong sandbox layout".into()),
                    sandbox: AgentSandboxSelection::Existing(incompatible.canonical_ref),
                    ..Default::default()
                },
            ),
            Err(Error::Conflict(_))
        ));

        let redirected_workspace = store
            .create_workspace(&actor, Some(&root_binding.domain_handle), "redirected")
            .unwrap();
        let redirected_project = format!(
            "/d:{}/i:{}/p:{}",
            root_binding.domain_handle, root_binding.identity_handle, redirected_workspace.id
        );
        let mut projects = store.project_list(&actor, None, 1).unwrap();
        let cursor = &projects[0].canonical_ref;
        let rest = store.project_list(&actor, Some(cursor), 2).unwrap();
        projects.extend(rest);
        assert_eq!(projects.len(), 2);
        assert!(projects.iter().any(|p| p.canonical_ref == project_ref));
        assert!(projects
            .iter()
            .any(|p| p.canonical_ref == redirected_project && p.name == "redirected"));
        let unknown = PrincipalId::new("internal:fixture:unknown-reader").unwrap();
        assert!(store.project_list(&unknown, None, 1).is_err());
        assert!(store.known_user(&unknown).is_err());
        assert!(matches!(
            store.agent_create(
                &actor,
                &context,
                AgentCreateRequest {
                    project: Some(redirected_project.clone()),
                    title: Some("redirect auto unavailable".into()),
                    ..Default::default()
                },
            ),
            Err(Error::Conflict(_))
        ));
        let redirected_sandbox = store
            .sandbox_create_fresh(&actor, &redirected_project, &binding())
            .unwrap();
        let redirected = store
            .agent_create(
                &actor,
                &context,
                AgentCreateRequest {
                    project: Some(redirected_project.clone()),
                    title: Some("redirected fresh".into()),
                    sandbox: AgentSandboxSelection::Existing(
                        redirected_sandbox.canonical_ref.clone(),
                    ),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(redirected.project_ref, redirected_project);
        assert_eq!(
            redirected.sandbox_ref.as_deref(),
            Some(redirected_sandbox.canonical_ref.as_str())
        );
        let redirected_history = store
            .agent_create(
                &actor,
                &context,
                AgentCreateRequest {
                    from: Some(root_ref.clone()),
                    project: Some(redirected_project.clone()),
                    title: Some("redirected history".into()),
                    sandbox: AgentSandboxSelection::Existing(
                        redirected_sandbox.canonical_ref.clone(),
                    ),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(redirected_history.project_ref, redirected_project);
        assert_eq!(
            redirected_history.sandbox_ref.as_deref(),
            Some(redirected_sandbox.canonical_ref.as_str())
        );

        let result_subject =
            aw_tools::event_subject::EventSubject::from_resource_ref(&root_ref, "result")
                .unwrap()
                .into_string();
        let subscription = store
            .events_subscribe(&actor, &result_subject, &created.canonical_ref, true)
            .unwrap();
        assert!(subscription.enabled);
        let source_rev_before_close = store
            .agent_public_revision(&actor, &root.id, &branch.id)
            .unwrap();

        let listed = store.agent_list(&actor, &project_ref, None, 16).unwrap();
        assert!(listed
            .iter()
            .any(|candidate| candidate.canonical_ref == created.canonical_ref));
        let cursor = &listed[0].canonical_ref;
        assert_eq!(
            store
                .agent_list(&actor, &project_ref, Some(cursor), 16)
                .unwrap(),
            listed[1..],
        );
        assert!(matches!(
            store.agent_list(&actor, &redirected_project, Some(cursor), 16),
            Err(Error::Denied(
                "Agent list cursor belongs to another Project"
            ))
        ));

        use crate::{event_read::tests::agent_changes, EventReadAfter};
        let changes = |target: &str, after| agent_changes(&store, &actor, target, after);
        let cursor = changes(&created.canonical_ref, EventReadAfter::Now).next;
        let edited = store
            .agent_edit(
                &actor,
                &created.canonical_ref,
                created.rev,
                "host child edited",
            )
            .unwrap();
        assert_eq!(edited.title, "host child edited");
        assert_eq!(edited.rev, created.rev + 1);
        assert!(store
            .agent_edit(&actor, &created.canonical_ref, created.rev, "stale")
            .is_err());
        let page = changes(&created.canonical_ref, EventReadAfter::Checkpoint(cursor));
        assert_eq!(page.events.len(), 1);
        assert_eq!(
            page.events[0].data,
            Some(serde_json::json!({"aspect":"title"}))
        );

        let (_, selected) = store
            .select_local_agent(&actor, &created.canonical_ref, None)
            .unwrap();
        let held = store
            .agent_admission(
                &actor,
                &created.canonical_ref,
                AgentAdmission::Held,
                Some(edited.rev),
            )
            .unwrap();
        assert_eq!(held.admission, AgentAdmission::Held);
        assert_eq!(held.rev, edited.rev + 1);
        assert!(store.activate_local_agent(&actor, &selected).is_err());
        assert!(store
            .local_agent_startup_binding(&actor, &selected)
            .is_err());
        assert!(store
            .select_local_agent(&actor, &created.canonical_ref, None)
            .is_err());
        let (_, pending) = store
            .select_local_agent(&actor, &created.canonical_ref, Some(held.rev))
            .unwrap();
        assert!(store.activate_local_agent(&actor, &pending).is_err());
        let set = |id: &str, state, rev| {
            store.host_agent_change_keyed(
                &actor,
                &created.canonical_ref,
                ".",
                AgentStateChange::Admission {
                    state,
                    rev: Some(rev),
                },
                id,
            )
        };
        assert!(matches!(
            set("stale", AgentAdmission::Open, edited.rev),
            Err(Error::Conflict(_))
        ));
        assert_eq!(
            set("noop", AgentAdmission::Held, held.rev)
                .unwrap()
                .unwrap(),
            held
        );
        let open = || set("open", AgentAdmission::Open, held.rev);
        let reopened = open().unwrap().unwrap();
        assert_eq!(reopened.rev, held.rev + 1);
        let held = set("hold", AgentAdmission::Held, reopened.rev)
            .unwrap()
            .unwrap();
        assert_eq!(open().unwrap().unwrap(), held);
        let admission = changes(
            &created.canonical_ref,
            EventReadAfter::Checkpoint(page.next),
        );
        assert_eq!(admission.events.len(), 3);
        for (event, rev) in admission.events.iter().zip(2..=4) {
            assert_eq!(event.data, Some(serde_json::json!({"aspect":"admission"})));
            assert_eq!(event.actor.as_deref(), Some(actor.as_str()));
            assert_eq!(event.event_rev, rev);
        }

        let collaborator = PrincipalId::new("internal:fixture:host-agent-collaborator").unwrap();
        let group = store
            .create_principal_group(
                &actor,
                Some(&root_binding.domain_handle),
                "Host reviewers",
                std::slice::from_ref(&collaborator),
            )
            .unwrap();
        let before_grant = changes(&created.canonical_ref, EventReadAfter::Now).next;
        let grant = |manager: &PrincipalId, rev| {
            store.agent_access_set_ref(
                manager,
                &created.canonical_ref,
                &group.reference,
                Some(AgentPermissions::VIEW_ONLY),
                rev,
            )
        };
        let granted = grant(&actor, held.rev).unwrap();
        assert_eq!(granted.rev, held.rev + 1);
        assert_eq!(grant(&actor, granted.rev).unwrap(), granted);
        assert!(matches!(grant(&actor, held.rev), Err(Error::Conflict(_))));
        assert!(matches!(
            grant(&collaborator, granted.rev),
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            store.agent_edit(
                &collaborator,
                &created.canonical_ref,
                granted.rev,
                "View is not Manage"
            ),
            Err(Error::Denied(_))
        ));
        let access = store
            .agent_access_list_ref(&actor, &created.canonical_ref)
            .unwrap();
        assert_eq!(access.rev, granted.rev);
        assert!(access.caller_permissions.manage);
        let page = changes(
            &created.canonical_ref,
            EventReadAfter::Checkpoint(before_grant),
        );
        assert_eq!(page.events.len(), 1);
        assert_eq!(
            page.events[0].data,
            Some(serde_json::json!({"aspect":"access"}))
        );
        assert!(access.entries.iter().any(|entry| {
            entry.principal_ref == group.reference
                && entry.principal_kind == "group"
                && entry.permissions == AgentPermissions::VIEW_ONLY
        }));
        assert!(matches!(
            store.agent_finish_close(&actor, &created.canonical_ref),
            Err(Error::Conflict(_))
        ));

        // Target Control does not substitute for the bound origin's View
        // authority. Revoke it between preflight and actual close admission.
        let close_origin = &redirected.canonical_ref;
        let origin_revision = store.agent_get(&actor, close_origin).unwrap().rev;
        let origin_grant = store
            .agent_access_set_ref(
                &actor,
                close_origin,
                &group.reference,
                Some(AgentPermissions::VIEW_ONLY),
                origin_revision,
            )
            .unwrap();
        let granted = store
            .agent_access_set_ref(
                &actor,
                &created.canonical_ref,
                &group.reference,
                Some(AgentPermissions {
                    view: true,
                    control: true,
                    ..Default::default()
                }),
                granted.rev,
            )
            .unwrap();
        let before_close = changes(&created.canonical_ref, EventReadAfter::Now).next;
        store
            .host_agent_close_preflight(
                &collaborator,
                close_origin,
                &created.canonical_ref,
                Some(granted.rev),
            )
            .unwrap();
        assert!(store
            .agent_execution_binding(&collaborator, close_origin)
            .is_ok());
        assert!(store
            .select_local_agent(&collaborator, close_origin, None)
            .is_err());
        let (_, owner_pin) = store
            .select_local_agent(&actor, close_origin, None)
            .unwrap();
        assert!(store
            .local_agent_startup_binding(&collaborator, &owner_pin)
            .is_err());
        // Origin View alone is not Project authority; Project access cannot
        // substitute for an absent origin or redirect a bound list either.
        let list: aw_control::ListSandboxesRequest = serde_json::from_str("{}").unwrap();
        let origin = aw_control::AgentRef::new(close_origin).unwrap();
        assert!(matches!(
            store.host_sandbox_list(&collaborator, &origin, &list),
            Err(Error::Denied(_))
        ));
        assert!(!store
            .host_sandbox_list(&actor, &origin, &list)
            .unwrap()
            .items
            .is_empty());
        let missing = aw_control::AgentRef::new(format!("{redirected_project}/a:missing")).unwrap();
        assert!(matches!(
            store.host_sandbox_list(&actor, &missing, &list),
            Err(Error::Denied(_))
        ));
        let redirect = aw_control::ListSandboxesRequest {
            project: Some(aw_control::ProjectRef::new(&project_ref).unwrap()),
            ..list
        };
        assert!(matches!(
            store.host_sandbox_list(&actor, &origin, &redirect),
            Err(Error::Denied(_))
        ));

        let drafts = || {
            store.agent_inputs_list(
                &collaborator,
                crate::AgentInputTarget::bound(close_origin, &created.canonical_ref),
            )
        };
        assert!(drafts().is_ok());
        let origin_revoked = store
            .agent_access_set_ref(
                &actor,
                close_origin,
                &group.reference,
                None,
                origin_grant.rev,
            )
            .unwrap();
        assert!(matches!(
            store.host_agent_request_close(
                &collaborator,
                close_origin,
                &created.canonical_ref,
                Some(granted.rev),
            ),
            Err(Error::Denied(_))
        ));
        assert!(matches!(drafts(), Err(Error::Denied(_))));
        assert!(store
            .agent_inputs_list(&collaborator, &created.canonical_ref)
            .is_ok());
        let unchanged = store.agent_get(&actor, &created.canonical_ref).unwrap();
        assert_eq!(unchanged.lifecycle, AgentLifecycle::Open);
        assert_eq!(unchanged.rev, granted.rev);
        assert!(matches!(
            store.host_agent_close_preflight(
                &collaborator,
                close_origin,
                &created.canonical_ref,
                Some(granted.rev),
            ),
            Err(Error::Denied(_))
        ));
        let origin_restored = store
            .agent_access_set_ref(
                &actor,
                close_origin,
                &group.reference,
                Some(AgentPermissions::VIEW_ONLY),
                origin_revoked.rev,
            )
            .unwrap();
        let epoch = store
            .workspace_writer(&actor, None, &redirected_workspace.id)
            .unwrap()
            .writer_epoch;
        let admit = |epoch, check: &dyn Fn(&AgentSnapshot) -> Result<()>| {
            store.host_agent_request_close_keyed(
                &collaborator,
                AgentStateOrigin::new(close_origin, Some(epoch)),
                &created.canonical_ref,
                Some(granted.rev),
                "close-child",
                check,
            )
        };
        // Target failback during route selection cannot borrow the replacement writer.
        assert!(matches!(
            admit(epoch, &|_| {
                db(store.connection()?.execute(
                    "UPDATE workspace_writer_state SET writer_epoch=writer_epoch+1 WHERE workspace_id=?1",
                    [&root.workspace_id],
                ))?;
                Ok(())
            }),
            Err(Error::Conflict(message)) if message.starts_with("Workspace writer epoch changed")
        ));
        assert_eq!(
            store
                .agent_get(&actor, &created.canonical_ref)
                .unwrap()
                .lifecycle,
            AgentLifecycle::Open
        );
        // Only the origin changes writer while resolving the remote route.
        // The stale admission must not consume the close ID or touch the target.
        assert!(matches!(
            admit(epoch, &|_| {
                db(store.connection()?.execute(
                    "UPDATE workspace_writer_state SET writer_epoch=writer_epoch+1 WHERE workspace_id=?1",
                    [&redirected_workspace.id],
                ))?;
                Ok(())
            }),
            Err(Error::Conflict(message)) if message.starts_with("Workspace writer epoch changed")
        ));
        let mut wake = store.event_wake_receiver();
        // A competing connection wins between preflight and admission,
        // and its controller disappears before the first lookup returns.
        let AgentCloseAdmission::Replay(Some(closing)) = admit(epoch + 1, &|_| {
            assert!(matches!(
                admit(epoch + 1, &|_| Ok(()))?,
                AgentCloseAdmission::Accepted(_)
            ));
            Err(Error::Conflict("controller already gone"))
        })
        .unwrap() else {
            panic!("only the winner may signal the controller");
        };
        assert!(wake.has_changed().unwrap());
        let _ = wake.borrow_and_update();
        assert_eq!(closing.lifecycle, AgentLifecycle::Closing);
        assert_eq!(closing.admission, AgentAdmission::Held);
        assert_eq!(closing.rev, granted.rev + 1);
        assert!(store
            .events_subscriptions_list(&actor, &created.canonical_ref, None, 16)
            .unwrap()
            .is_empty());
        let retired = store
            .events_subscribe(&actor, &result_subject, &created.canonical_ref, false)
            .unwrap();
        assert!(!retired.enabled);
        assert!(!retired.changed);
        assert_eq!(retired.generation, subscription.generation);
        assert!(matches!(
            store.events_subscribe(&actor, &result_subject, &created.canonical_ref, true),
            Err(Error::Conflict(_))
        ));
        assert_eq!(
            store
                .agent_public_revision(&actor, &root.id, &branch.id)
                .unwrap(),
            source_rev_before_close,
            "recipient close fences its subscription without changing the source Agent"
        );
        assert!(matches!(
            store.agent_admission(
                &actor,
                &created.canonical_ref,
                AgentAdmission::Open,
                Some(closing.rev),
            ),
            Err(Error::Conflict(_))
        ));
        let closed = store
            .agent_finish_close(&actor, &created.canonical_ref)
            .unwrap();
        assert!(wake.has_changed().unwrap());
        assert_eq!(closed.lifecycle, AgentLifecycle::Closed);
        assert_eq!(closed.admission, AgentAdmission::Held);
        assert_eq!(closed.rev, closing.rev + 1);
        let closed_ref = aw_control::AgentRef::new(&closed.canonical_ref).unwrap();
        assert!(matches!(
            store.agent_change_keyed(
                &actor,
                &closed_ref,
                AgentStateChange::Admission {
                    state: AgentAdmission::Open,
                    rev: Some(closed.rev),
                },
                "cannot-reopen"
            ),
            Err(Error::Conflict(_))
        ));
        let replay = store
            .agent_finish_close(&actor, &created.canonical_ref)
            .unwrap();
        assert_eq!(replay.rev, closed.rev);
        assert_eq!(replay.lifecycle, AgentLifecycle::Closed);
        let lifecycle = changes(
            &created.canonical_ref,
            EventReadAfter::Checkpoint(before_close),
        );
        assert_eq!(lifecycle.events.len(), 2);
        for (event, caller) in lifecycle.events.iter().zip([&collaborator, &actor]) {
            assert_eq!(event.data, Some(serde_json::json!({"aspect":"lifecycle"})));
            assert_eq!(event.actor.as_deref(), Some(caller.as_str()));
            assert_eq!(event.turn, None);
            assert_eq!(event.causal_root, None);
        }
        let grant_manager = |rev| {
            store
                .agent_access_set_ref(
                    &actor,
                    close_origin,
                    &group.reference,
                    Some(AgentPermissions {
                        view: true,
                        manage: true,
                        ..Default::default()
                    }),
                    rev,
                )
                .unwrap()
        };
        let manager = grant_manager(origin_restored.rev);
        assert!(matches!(
            store.host_agent_access_set(
                &collaborator,
                close_origin,
                close_origin,
                &group.reference,
                None,
                manager.rev,
            ),
            Err(Error::Denied(_))
        ));
        // The denied read did not roll back the removal.
        let manager = grant_manager(manager.rev + 1);
        let before_removal = changes(close_origin, EventReadAfter::Now).next;
        let viewer = agent_changes(&store, &collaborator, close_origin, EventReadAfter::Now).next;
        let relinquish = || {
            store.host_agent_change_keyed(
                &collaborator,
                close_origin,
                ".",
                AgentStateChange::AccessSet {
                    principal: &group.reference,
                    permissions: None,
                    rev: manager.rev,
                },
                "remove-own-access",
            )
        };
        assert!(relinquish().unwrap().is_none());
        assert!(relinquish().unwrap().is_none());
        let removal = changes(close_origin, EventReadAfter::Checkpoint(before_removal));
        assert_eq!(removal.events.len(), 1);
        assert_eq!(
            removal.events[0].actor.as_deref(),
            Some(collaborator.as_str())
        );
        assert_eq!(
            removal.events[0].data,
            Some(serde_json::json!({"aspect":"access"}))
        );
        assert!(agent_changes(
            &store,
            &collaborator,
            close_origin,
            EventReadAfter::Checkpoint(viewer)
        )
        .events
        .is_empty());
        assert!(matches!(
            admit(epoch, &|_| panic!("replay must not look up a controller")).unwrap(),
            AgentCloseAdmission::Replay(None)
        ));
        assert_eq!(
            store.agent_get(&actor, close_origin).unwrap().rev,
            manager.rev + 1
        );
        assert!(matches!(
            store.host_agent_get(&collaborator, close_origin, &created.canonical_ref),
            Err(Error::Denied(_))
        ));

        let failed = store.agent_create(
            &actor,
            &context,
            AgentCreateRequest {
                title: Some("must not publish".into()),
                task: Some("run now".into()),
                ..Default::default()
            },
        );
        assert!(matches!(failed, Err(Error::Denied(_))));
        let after = store.agent_list(&actor, &project_ref, None, 16).unwrap();
        assert!(!after
            .iter()
            .any(|candidate| candidate.title == "must not publish"));
    }

    #[test]
    fn initial_selection_is_part_of_the_fresh_or_forked_row() {
        let temp = PrivateTemp::new();
        let store = SessionStore::open(&temp.0).unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let (session, _, origin) = crate::harness_binding::tests::create(&store, &actor, &temp.0);
        let context = AgentCreateContext {
            current_project_ref: store.agent_get(&actor, &origin).unwrap().project_ref,
            current_agent_ref: Some(origin.clone()),
            binding: session.binding,
            auto_sandbox_ref: None,
            request_id: None,
            execution_site: "local".into(),
        };
        let candidate = store
            .host_harness_prepare(
                &actor,
                &origin,
                "prepare",
                crate::harness_binding::tests::definition(),
            )
            .unwrap();
        // Witness the INSERT itself, not merely the final projection. Creation
        // is neither an existing-row adoption nor an extra binding event.
        store.connection().unwrap().execute_batch(
            "CREATE TRIGGER selected_at_birth BEFORE INSERT ON agent_state_current
             WHEN NEW.desired_harness_revision IS NULL OR NEW.harness_binding_rev<>1
             BEGIN SELECT RAISE(ABORT,'missing initial selection'); END;
             CREATE TRIGGER no_bind_update BEFORE UPDATE OF desired_harness_revision,harness_binding_rev ON agent_state_current
             BEGIN SELECT RAISE(ABORT,'unexpected binding write'); END;
             CREATE TRIGGER no_adoption BEFORE INSERT ON audit WHEN NEW.action='harness.bound'
             BEGIN SELECT RAISE(ABORT,'unexpected harness adoption'); END;",
        ).unwrap();
        for (key, from, access) in [
            ("fresh", None, AgentCreateAccess::Private),
            ("fork", Some(origin.clone()), AgentCreateAccess::Private),
            ("custom", None, AgentCreateAccess::Custom(Vec::new())),
        ] {
            let request = AgentCreateRequest {
                harness_revision: Some(candidate.revision.clone()),
                from,
                access,
                task: Some("pending".into()),
                ..Default::default()
            };
            let create =
                || store.host_agent_create(&actor, &origin, key, &context, request.clone());
            let child = create().unwrap();
            let selection = store.created_child(&actor, &origin, &key.parse().unwrap());
            if key == "fresh" {
                assert_eq!(selection.unwrap().as_str(), child.canonical_ref);
            } else {
                assert!(matches!(selection, Err(Error::Denied(_))));
            }
            let pin = store
                .host_harness_binding(&actor, &origin, &child.canonical_ref)
                .unwrap()
                .unwrap();
            assert_eq!(pin.revision, candidate.revision.as_str());
            assert_eq!(pin.binding_revision, 1);
            let receipt = || {
                store
                    .host_operation_get(&actor, &origin, key)
                    .unwrap()
                    .unwrap()
            };
            let original = receipt();
            assert_eq!(create().unwrap(), child);
            assert_eq!(receipt(), original);
        }
    }

    #[test]
    fn prepared_creation_rechecks_origin_and_destination_before_queue_publication() -> Result<()> {
        let temp = PrivateTemp::new();
        let store = SessionStore::open(&temp.0)?;
        let actor = PrincipalId::new("internal:fixture:creation-writers")?;
        let (root, branch) = store.create(&actor, "root", binding())?;
        let parent = store.branch_agent_snapshot(&actor, &root.id, &branch.id)?;
        let workspace = store.create_workspace(&actor, None, "destination")?;
        let (owner, _) = parent.project_ref.rsplit_once("/p:").unwrap();
        let project = format!("{owner}/p:{}", workspace.id);
        let sandbox = store.sandbox_create_fresh(&actor, &project, &binding())?;
        let request = AgentCreateRequest {
            project: Some(project.clone()),
            sandbox: AgentSandboxSelection::Existing(sandbox.canonical_ref),
            task: Some("must stay unpublished".into()),
            ..Default::default()
        };
        let context = AgentCreateContext {
            current_project_ref: parent.project_ref,
            current_agent_ref: Some(parent.canonical_ref.clone()),
            auto_sandbox_ref: parent.sandbox_ref,
            binding: binding(),
            request_id: Some("legacy-request".into()),
            execution_site: "local".into(),
        };
        // Advance just one writer as the Prepared claim lands. No production
        // hook, changed receipt or race with the external payload write.
        for (changed, key) in [(&root.workspace_id, None), (&workspace.id, Some("child"))] {
            let epoch = store
                .workspace_writer(&actor, None, &root.workspace_id)?
                .writer_epoch;
            let origin = AgentStateOrigin::new(&parent.canonical_ref, Some(epoch));
            store.connection()?.execute_batch(&format!(
                "CREATE TEMP TRIGGER handoff AFTER INSERT ON audit
                 WHEN NEW.action='construction.preparation' AND json_extract(NEW.data_json,'$.state')='prepared'
                 BEGIN UPDATE workspace_writer_state SET writer_epoch=writer_epoch+1 WHERE workspace_id='{changed}'; END;"
            )).unwrap();
            let attempt =
                || store.host_agent_create(&actor, origin, key, &context, request.clone());
            let refused = attempt();
            store
                .connection()?
                .execute_batch("DROP TRIGGER temp.handoff")
                .unwrap();
            assert!(
                matches!(refused, Err(Error::Conflict(message)) if message.starts_with("Workspace writer epoch changed"))
            );
            let id = if let Some(key) = key {
                let Some(crate::HostOperationReceipt::Create(receipt)) =
                    store.host_operation_get(&actor, &parent.canonical_ref, key)?
                else {
                    panic!("missing rejected preparation")
                };
                assert_eq!(receipt.state, crate::AgentCreateState::Rejected);
                assert!(receipt.initial_input.is_none() && receipt.agent_ref.is_none());
                receipt.request_id
            } else {
                context.request_id.clone().unwrap()
            };
            let c = store.connection()?;
            let rejected = agent_create_preparation_in(&c, &root.id, &branch.id, &id)?.unwrap();
            assert_eq!(rejected.state, AgentCreatePreparationState::Rejected);
            assert!(actor_queue::events(&c, &rejected.candidate.agent_ids()?.session)?.is_empty());
            drop(c);
            assert!(!store
                .local_secret_store()?
                .exists(&rejected.initial_task()?.payload_ref)?);
            assert!(matches!(attempt(), Err(Error::Conflict(_))));
            assert!(store.agent_list(&actor, &project, None, 8)?.is_empty());
        }
        Ok(())
    }

    #[test]
    fn task_bearing_create_publishes_pending_input_atomically_and_replays_exactly() {
        let temp = PrivateTemp::new();
        let store = SessionStore::open(&temp.0).unwrap();
        let actor = PrincipalId::new("internal:fixture:host-task-create").unwrap();
        let (root, branch) = store.create(&actor, "root", binding()).unwrap();
        let root_binding = store.agent_binding(&actor, &root.id, &branch.id).unwrap();
        let root_ref = canonical_agent_ref(
            &root_binding.domain_handle,
            &root_binding.identity_handle,
            &root_binding.project_handle,
            &root_binding.agent_handle,
        );
        let project_ref = format!(
            "/d:{}/i:{}/p:{}",
            root_binding.domain_handle, root_binding.identity_handle, root_binding.project_handle
        );
        let context = AgentCreateContext {
            current_project_ref: project_ref.clone(),
            current_agent_ref: Some(root_ref.clone()),
            binding: binding(),
            auto_sandbox_ref: None,
            request_id: Some("host-task-create-1".into()),
            execution_site: "local".into(),
        };
        let request = AgentCreateRequest {
            title: Some("task child".into()),
            task: Some("perform the initial task".into()),
            ..Default::default()
        };

        let created = store
            .agent_create(&actor, &context, request.clone())
            .unwrap();
        let connection = store.connection().unwrap();
        let (child_session, child_branch) =
            agent_owner::key_for_ref(&connection, &created.canonical_ref).unwrap();
        let queue = actor_queue::events(&connection, &child_session).unwrap();
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].state, crate::QueueState::Pending);
        assert_eq!(queue[0].request.branch_id, child_branch);
        assert_eq!(queue[0].request.recipient_site, "local");
        assert!(queue[0].request.request_id.starts_with("hq_"));
        let encoded = serde_json::to_string(&queue[0]).unwrap();
        assert!(!encoded.contains("perform the initial task"));
        let secret = store
            .local_secret_store()
            .unwrap()
            .get(&queue[0].payload_ref)
            .unwrap();
        assert_eq!(secret.as_slice(), b"perform the initial task");

        let preparation =
            agent_create_preparation_in(&connection, &root.id, &branch.id, "host-task-create-1")
                .unwrap()
                .unwrap();
        assert_eq!(preparation.state, AgentCreatePreparationState::Applied);
        assert_eq!(
            preparation.result_ref.as_deref(),
            Some(created.canonical_ref.as_str())
        );
        drop(connection);

        let replay = store
            .agent_create(&actor, &context, request.clone())
            .unwrap();
        assert_eq!(replay.canonical_ref, created.canonical_ref);
        assert_eq!(replay.rev, created.rev);
        let listed = store.agent_list(&actor, &project_ref, None, 16).unwrap();
        assert_eq!(
            listed
                .iter()
                .filter(|candidate| candidate.title == "task child")
                .count(),
            1
        );

        let mut changed = request;
        changed.task = Some("changed task".into());
        assert!(matches!(
            store.agent_create(&actor, &context, changed),
            Err(Error::Denied(_))
        ));

        // Taskless host publication has no external preparation, but it
        // still consumes the request ID, including across owner restart.
        let idle_context = AgentCreateContext {
            request_id: Some("host-idle-create".into()),
            ..context.clone()
        };
        let idle = AgentCreateRequest {
            from: Some(".".into()),
            title: Some("idle child".into()),
            ..Default::default()
        };
        assert!(store.agent_create(&actor, &context, idle.clone()).is_err());
        let published = store
            .agent_create(&actor, &idle_context, idle.clone())
            .unwrap();
        let edit = |store: &SessionStore| {
            store.host_agent_change_keyed(
                &actor,
                &root_ref,
                &published.canonical_ref,
                AgentStateChange::Edit {
                    title: "edited idle child",
                    rev: published.rev,
                },
                "host-idle-edit",
            )
        };
        let latest = edit(&store).unwrap().unwrap();
        drop(store);
        let store = SessionStore::open(&temp.0).unwrap();
        // Replay only discloses the current snapshot; a fresh CAS needs
        // the local writer even when its public revision is current.
        let writer = |state: &str| {
            store
                .connection()
                .unwrap()
                .execute(
                    "UPDATE workspace_writer_state SET state=?1 WHERE workspace_id=?2",
                    params![state, root_binding.project_handle],
                )
                .unwrap()
        };
        assert_eq!(writer("read_only"), 1);
        assert_eq!(edit(&store).unwrap().as_ref(), Some(&latest));
        let target = aw_control::AgentRef::new(&latest.canonical_ref).unwrap();
        for change in [
            AgentStateChange::Admission {
                state: AgentAdmission::Held,
                rev: Some(latest.rev),
            },
            AgentStateChange::AccessSet {
                principal: &latest.owner_ref,
                permissions: None,
                rev: latest.rev,
            },
        ] {
            assert!(matches!(
                store.agent_change_keyed(&actor, &target, change, "read-only"),
                Err(Error::Denied("Workspace mutable refs are read-only"))
            ));
        }

        assert!(matches!(
            store.agent_edit(&actor, &latest.canonical_ref, latest.rev, "not accepted"),
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            store.agent_request_close(&actor, &published.canonical_ref, Some(latest.rev)),
            Err(Error::Denied(_))
        ));
        assert_eq!(writer("active"), 1);
        assert_eq!(
            store
                .agent_create(&actor, &idle_context, idle.clone())
                .unwrap(),
            latest
        );
        let mut changed = idle.clone();
        changed.from = Some(root_ref.clone());
        assert!(store.agent_create(&actor, &idle_context, changed).is_err());
        let mut added = idle;
        added.task = Some("never dispatch".into());
        assert!(store.agent_create(&actor, &idle_context, added).is_err());
        assert_eq!(
            store
                .agent_created_initial_task(&actor, &latest.canonical_ref)
                .unwrap(),
            None
        );

        // Canonical keys retain metadata-only publication and survive a changed
        // current title. The legacy request ID in context is not the keyed identity.
        let metadata_request = AgentCreateRequest {
            title: Some("keyed metadata child".into()),
            ..Default::default()
        };
        let metadata = store
            .host_agent_create(
                &actor,
                &root_ref,
                "metadata-key",
                &context,
                metadata_request.clone(),
            )
            .unwrap();
        let edited = store
            .agent_edit(
                &actor,
                &metadata.canonical_ref,
                metadata.rev,
                "edited after creation",
            )
            .unwrap();
        let metadata_replay = store
            .host_agent_create(
                &actor,
                &root_ref,
                "metadata-key",
                &context,
                metadata_request.clone(),
            )
            .unwrap();
        assert_eq!(metadata_replay, edited);
        let crate::HostOperationReceipt::Create(metadata_receipt) = store
            .host_operation_get(&actor, &root_ref, "metadata-key")
            .unwrap()
            .unwrap()
        else {
            panic!("creation lookup returned another method")
        };
        assert_eq!(metadata_receipt.state, crate::AgentCreateState::Applied);
        assert!(metadata_receipt.initial_input.is_none());
        assert_eq!(
            metadata_receipt.agent_ref.as_deref(),
            Some(metadata.canonical_ref.as_str())
        );
        assert!(metadata_receipt.request_id.starts_with("ho_"));
        assert!(matches!(
            store.agent_send_prepare(
                &actor,
                &root_ref,
                &metadata.canonical_ref,
                "metadata-key",
                "never queued",
                None,
            ),
            Err(Error::Conflict(_))
        ));
        let mut changed_metadata = metadata_request;
        changed_metadata.title = Some("different request".into());
        assert!(matches!(
            store.host_agent_create(
                &actor,
                &root_ref,
                "metadata-key",
                &context,
                changed_metadata
            ),
            Err(Error::Conflict(_))
        ));

        let keyed_task_request = AgentCreateRequest {
            title: Some("keyed task child".into()),
            task: Some("perform keyed initial task".into()),
            ..Default::default()
        };
        let keyed_task = store
            .host_agent_create(
                &actor,
                &root_ref,
                "task-key",
                &context,
                keyed_task_request.clone(),
            )
            .unwrap();
        let keyed_replay = store
            .host_agent_create(
                &actor,
                &root_ref,
                "task-key",
                &context,
                keyed_task_request.clone(),
            )
            .unwrap();
        assert_eq!(keyed_replay, keyed_task);
        let crate::HostOperationReceipt::Create(task_receipt) = store
            .host_operation_get(&actor, &root_ref, "task-key")
            .unwrap()
            .unwrap()
        else {
            panic!("task creation lookup returned another method")
        };
        assert_eq!(task_receipt.state, crate::AgentCreateState::Applied);
        assert_eq!(
            task_receipt.agent_ref.as_deref(),
            Some(keyed_task.canonical_ref.as_str())
        );
        {
            let connection = store.connection().unwrap();
            let (session, _) =
                agent_owner::key_for_ref(&connection, &keyed_task.canonical_ref).unwrap();
            let facts = actor_queue::events(&connection, &session).unwrap();
            assert_eq!(facts.len(), 1);
            assert_eq!(
                task_receipt.initial_input,
                Some(crate::ActorQueueView::from(&facts[0]).into())
            );
            drop(connection);
            // Even identical text replaces the pending Input's original payload custody.
            let fact = &facts[0];
            let edited = store
                .actor_queue_update(
                    &actor,
                    &session,
                    &fact.request.request_id,
                    fact.request.writer_epoch,
                    fact.revision,
                    keyed_task_request.task.as_deref().unwrap(),
                    fact.request.priority,
                )
                .unwrap();
            assert_ne!(edited.payload_ref, fact.payload_ref);
            let Some(crate::HostOperationReceipt::Create(replay)) = store
                .host_operation_get(&actor, &root_ref, "task-key")
                .unwrap()
            else {
                panic!("edited Input lost its original child publication");
            };
            assert_eq!(replay.agent_ref, task_receipt.agent_ref);
            assert_eq!(replay.state, crate::AgentCreateState::Applied);
            assert!(replay.initial_input.is_none());
        }

        // Viewing both Agents does not disclose another principal's original task.
        let viewer = PrincipalId::new("internal:fixture:creation-viewer").unwrap();
        let group = store
            .create_principal_group(
                &actor,
                Some(&root_binding.domain_handle),
                "Creation viewers",
                std::slice::from_ref(&viewer),
            )
            .unwrap();
        for reference in [&root_ref, &keyed_task.canonical_ref] {
            let rev = store.agent_get(&actor, reference).unwrap().rev;
            store
                .agent_access_set_ref(
                    &actor,
                    reference,
                    &group.reference,
                    Some(AgentPermissions::VIEW_ONLY),
                    rev,
                )
                .unwrap();
            assert!(store.agent_get(&viewer, reference).is_ok());
        }
        assert!(store.project_list(&viewer, Some(&project_ref), 1).is_err());
        assert!(store.project_get(&viewer, &project_ref).is_err());
        let visible = store.agent_list(&viewer, &project_ref, None, 16).unwrap();
        assert_eq!(visible.len(), 2);
        assert!(visible
            .iter()
            .all(|row| row.caller_permissions == AgentPermissions::VIEW_ONLY));
        assert!(matches!(
            store.agent_list(&viewer, &project_ref, Some(&created.canonical_ref), 1),
            Err(Error::Denied("Agent list cursor is unavailable"))
        ));
        assert!(store
            .host_operation_get(&viewer, &root_ref, "task-key")
            .unwrap()
            .is_none());
        assert!(matches!(
            store.agent_created_initial_task(&viewer, &keyed_task.canonical_ref),
            Err(Error::Denied(_))
        ));

        // Exercise the real pre-effect claim boundary. An unpublished candidate
        // is observable through its original receipt, never as an addressable Agent.
        let pending_request = AgentCreateRequest {
            title: Some("unpublished keyed child".into()),
            task: Some("pending keyed task".into()),
            ..Default::default()
        };
        let preparation = {
            let mut connection = store.connection().unwrap();
            let tx = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            let fingerprint = agent_create_fingerprint(
                &context,
                &pending_request,
                None,
                &parse_project_ref(&project_ref).unwrap(),
                "unpublished keyed child",
            )
            .unwrap();
            let intent = crate::host_operation::HostCreateOperation::prepare(
                &tx,
                &actor,
                &root_ref,
                "pending-key",
                fingerprint.clone(),
                true,
            )
            .unwrap();
            let ids = resources::mint_session_candidate_ids().unwrap();
            let creator = user_for_principal(&tx, &actor).unwrap().unwrap();
            let operation = ConstructionOperation::AgentCreate;
            let initial_task = InitialTask::mint(
                intent.request_id(),
                &ids.session,
                "pending keyed task",
                "local",
            )
            .unwrap();
            let preparation = AgentCreatePreparation {
                operation,
                scope: operation.scope(&creator, agent_owner::AgentKey::new(&root.id, &branch.id)),
                creator,
                parent_session_id: root.id.clone(),
                parent_branch_id: branch.id.clone(),
                request_id: intent.request_id().to_owned(),
                fingerprint,
                state: AgentCreatePreparationState::Prepared,
                candidate: ConstructionCandidate::Agent {
                    session: ids.session.clone(),
                    root: ids.root,
                    branch: ids.branch.clone(),
                    sandbox: None,
                },
                task: Some(initial_task),
                sources: None,
                capture_boundary: None,
                restore_boundary: None,
                sandbox_boundary: None,
                result_ref: None,
                note: None,
            };
            construction_receipt::claim_in(
                &tx,
                &actor,
                &store.inner.source_drivers,
                store.inner.source_limit,
                &preparation,
            )
            .unwrap();
            intent.record_in(&tx, &ids.session, &ids.branch).unwrap();
            tx.commit().unwrap();
            preparation
        };
        let crate::HostOperationReceipt::Create(pending) = store
            .host_operation_get(&actor, &root_ref, "pending-key")
            .unwrap()
            .unwrap()
        else {
            panic!("prepared creation lookup returned another method")
        };
        assert_eq!(pending.state, crate::AgentCreateState::Prepared);
        assert!(pending.initial_input.is_none());
        assert!(pending.agent_ref.is_none());
        assert!(matches!(
            store.host_agent_create(
                &actor,
                &root_ref,
                "pending-key",
                &context,
                pending_request.clone(),
            ),
            Err(Error::Conflict(_))
        ));
        persist_agent_create_preparation_transition(
            &store,
            &actor,
            &root.id,
            &branch.id,
            &preparation,
            AgentCreatePreparationState::Unknown,
            Some("fixture interrupted preparation".into()),
        )
        .unwrap();
        let crate::HostOperationReceipt::Create(unknown) = store
            .host_operation_get(&actor, &root_ref, "pending-key")
            .unwrap()
            .unwrap()
        else {
            panic!("unknown creation lookup returned another method")
        };
        assert_eq!(unknown.state, crate::AgentCreateState::Unknown);
        assert!(unknown.initial_input.is_none());
        assert!(unknown.agent_ref.is_none());
        assert!(matches!(
            store.host_agent_create(&actor, &root_ref, "pending-key", &context, pending_request),
            Err(Error::Conflict(_))
        ));
        assert!(!store
            .agent_list(&actor, &project_ref, None, 16)
            .unwrap()
            .iter()
            .any(|view| view.title == "unpublished keyed child"));

        // A Task locator without its matching preparation must not infer
        // success from an already published Agent. Keep immutable audit intact.
        {
            let mut connection = store.connection().unwrap();
            let tx = connection
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .unwrap();
            let fingerprint = agent_create_fingerprint(
                &context,
                &keyed_task_request,
                None,
                &parse_project_ref(&project_ref).unwrap(),
                "keyed task child",
            )
            .unwrap();
            let intent = crate::host_operation::HostCreateOperation::prepare(
                &tx,
                &actor,
                &root_ref,
                "missing-task-key",
                fingerprint,
                true,
            )
            .unwrap();
            let (session, branch) =
                agent_owner::key_for_ref(&tx, &keyed_task.canonical_ref).unwrap();
            intent.record_in(&tx, &session, &branch).unwrap();
            tx.commit().unwrap();
        }
        assert!(matches!(
            store.host_operation_get(&actor, &root_ref, "missing-task-key"),
            Err(Error::Storage(
                "host creation lost its original task preparation"
            ))
        ));
        assert!(matches!(
            store.host_agent_create(
                &actor,
                &root_ref,
                "missing-task-key",
                &context,
                keyed_task_request,
            ),
            Err(Error::Storage(
                "host creation lost its original task preparation"
            ))
        ));
    }
}
