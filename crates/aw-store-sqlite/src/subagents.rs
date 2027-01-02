use crate::{
    audit, authorize, branch_in, db, decode, durability, ensure_user_for_principal, id, json,
    label, now, principal_is_session_owner, resources, session_in, session_participation,
    SessionBinding, SessionInfo, SessionParticipationAction, SessionStore,
};
#[cfg(feature = "routing")]
use aw_agent_core::RoutingResult;
use aw_agent_core::{Error, InvocationIdentity, InvocationRecord, PrincipalId, Result};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub(crate) enum ModelReservation {
    Fresh,
    Existing,
    Expired,
}

impl ModelReservation {
    pub(crate) fn check_deadline(self) -> Result<()> {
        if matches!(self, Self::Expired) {
            return Err(Error::Limit("delegation root deadline is exhausted"));
        }
        Ok(())
    }
}

const CONTINUATION_ACTION: &str = "delegation.continuation";
const AGENT_CLOSE_ACTION: &str = "agent.close_requested";
const AGENT_CONSTRUCTOR_ACTION: &str = "agent.constructor";

// The first close request owns causality, even if a later request or
// restart finishes the work. Without a request, the delegated execution
// descends from its constructor. Never borrow the child's active Turn.
fn lifecycle_scope(
    c: &rusqlite::Connection,
    child: crate::agent_owner::AgentKey<'_>,
    actor: Option<&PrincipalId>,
) -> Result<crate::event_causal::DescendantEventScope> {
    let origin: Option<(String, String, Option<u64>)> = db(c
        .query_row(
            "SELECT s.parent_session_id,s.parent_branch_id,
                CASE WHEN a.seq IS NULL THEN s.parent_turn_id
                     ELSE json_extract(a.data_json,'$.closing_parent_turn') END
         FROM subagent_sessions s
         LEFT JOIN audit a ON a.session_id=s.child_session_id AND a.action=?3
           AND (json_extract(a.data_json,'$.subagent_id')=s.id
                OR json_extract(a.data_json,'$.branch_id')=?2)
         WHERE s.child_session_id=?1
         ORDER BY a.seq LIMIT 1",
            params![child.session, child.branch, AGENT_CLOSE_ACTION],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional())?;
    if let Some((session, branch, Some(turn))) = origin {
        let parent = crate::agent_owner::AgentKey::new(&session, &branch);
        if crate::agent_owner::delegated_child_branch(c, child.session, parent)? == child.branch {
            return crate::event_causal::descendant_from_turn(c, &session, &branch, turn, actor);
        }
    }
    Ok(crate::event_causal::DescendantEventScope::Fresh)
}

/// A live delegation must settle its relation, allocation and Agent together.
pub(crate) fn require_detached_in(
    c: &rusqlite::Connection,
    agent: crate::agent_owner::AgentKey<'_>,
) -> Result<()> {
    let parent: Option<(String, String)> = db(c
        .query_row(
            "SELECT parent_session_id,parent_branch_id FROM subagent_sessions
         WHERE child_session_id=?1 AND state IN ('admitted','running')",
            [agent.session],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional())?;
    if let Some((session, branch)) = parent {
        let parent = crate::agent_owner::AgentKey::new(&session, &branch);
        if crate::agent_owner::delegated_child_branch(c, agent.session, parent)? == agent.branch {
            return Err(Error::Conflict(
                "delegated Agent requires its original settlement owner",
            ));
        }
    }
    Ok(())
}

enum ChildClose<'a> {
    Owner(&'a PrincipalId),
    Job(&'a PrincipalId),
}

fn close_child_in(
    c: &rusqlite::Connection,
    child: crate::agent_owner::AgentKey<'_>,
    close: ChildClose<'_>,
) -> Result<()> {
    let child_ref = crate::agent_owner::canonical_ref(c, child)?;
    let (ChildClose::Owner(actor) | ChildClose::Job(actor)) = close;
    let changed = crate::agent_owner::close(c, child, actor)?;
    let actor = Some(actor);
    if let ChildClose::Job(owner) = close {
        let scope = lifecycle_scope(c, child, actor)?;
        crate::agent_job_events::commit_agent_settled_in(
            c, child, &child_ref, owner, scope, changed,
        )?;
    } else if changed {
        emit_lifecycle_in(c, &child_ref, child, actor)?;
    }
    Ok(())
}

pub(crate) fn emit_lifecycle_in(
    c: &rusqlite::Connection,
    reference: &str,
    child: crate::agent_owner::AgentKey<'_>,
    actor: Option<&PrincipalId>,
) -> Result<()> {
    let scope = lifecycle_scope(c, child, actor)?;
    crate::event_source::emit_changed(
        c,
        reference,
        crate::event_source::SystemOrigin::Scoped(actor, scope),
        &crate::agent_owner::Change::Lifecycle.data(),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubagentMode {
    Foreground,
    Background,
}

/// Independent selections for an Agent built inside a delegation allocation.
#[derive(Clone, Copy, Debug, Default)]
pub struct DelegatedAgentSelection<'a> {
    pub history_from: Option<&'a str>,
    pub harness_revision: Option<&'a aw_control::HarnessRevisionRef>,
}

impl<'a> From<Option<&'a str>> for DelegatedAgentSelection<'a> {
    fn from(history_from: Option<&'a str>) -> Self {
        Self {
            history_from,
            harness_revision: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChildIdentityAuthority {
    Owner,
    ParticipantSubmit,
}
impl SubagentMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Foreground => "foreground",
            Self::Background => "background",
        }
    }
}
impl std::str::FromStr for SubagentMode {
    type Err = Error;
    fn from_str(value: &str) -> Result<Self> {
        match value {
            "foreground" => Ok(Self::Foreground),
            "background" => Ok(Self::Background),
            _ => Err(Error::Storage("invalid stored subagent mode")),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SubagentInfo {
    pub id: String,
    pub parent_session_id: String,
    pub parent_branch_id: String,
    pub parent_head: String,
    pub parent_branch_revision: u64,
    pub parent_turn_id: u64,
    pub child_session_id: String,
    pub title: String,
    pub mode: SubagentMode,
    pub state: String,
    pub task_sha256: String,
    pub identity: InvocationIdentity,
    pub tool_mode: String,
    pub delegation_root_id: Option<String>,
    pub delegation_allocation_id: Option<String>,
    pub depth: Option<u8>,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub settled_at: Option<i64>,
    pub error: Option<String>,
}

impl SubagentInfo {
    fn delegation_ids(&self) -> Result<(&str, &str)> {
        self.delegation_root_id
            .as_deref()
            .zip(self.delegation_allocation_id.as_deref())
            .ok_or(Error::Storage("child relation lacks delegation linkage"))
    }

    fn allocation_in(&self, c: &rusqlite::Connection) -> Result<DelegationChildAllocationInfo> {
        let (root_id, allocation_id) = self.delegation_ids()?;
        let allocation = delegation_allocation_row(c, allocation_id)?;
        if allocation.root_id != root_id
            || allocation.parent_session_id != self.parent_session_id
            || allocation.parent_branch_id != self.parent_branch_id
            || allocation.parent_turn_id != self.parent_turn_id
            || Some(allocation.depth) != self.depth
            || allocation.child_session_id.as_ref() != Some(&self.child_session_id)
            || allocation.selected_identity.as_ref() != Some(&self.identity)
            || allocation.state != self.state
        {
            return Err(Error::Denied(
                "delegation allocation no longer matches the original child",
            ));
        }
        Ok(allocation)
    }

    fn lifecycle_branch(&self, c: &rusqlite::Connection, expected: Option<&str>) -> Result<String> {
        let branch = crate::agent_owner::delegated_child_branch(
            c,
            &self.child_session_id,
            crate::agent_owner::AgentKey::new(&self.parent_session_id, &self.parent_branch_id),
        )?;
        if expected.is_some_and(|selected| selected != branch) {
            return Err(Error::Denied(
                "branch does not own the delegated Agent lifecycle",
            ));
        }
        Ok(branch)
    }
}

/// Owner-only evidence, never a wake or a replacement execution grant.
#[derive(Debug)]
pub struct InterruptedSubagent {
    pub agent_ref: String,
    pub root_id: String,
    pub allocation_id: String,
    /// Last budgeted Turn, not necessarily the constructor's answer. A recovered
    /// interrupted Turn can contain partial text; check status and attachment.
    pub last_turn: Option<crate::AgentTurnView>,
    /// (Turn, ordinal) without both delegation and journal settlement.
    pub unsettled_attempts: Vec<(u64, u32)>,
    /// Actor request, reserved Turn and custody state, even before model intent.
    pub unsettled_input: Option<(String, u64, crate::InputAdmissionState)>,
    /// Original mailbox receipts by ID, not a proposed execution order.
    pub outstanding: Vec<crate::ActorQueueView>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SubagentExecutionBindingInfo {
    pub id: String,
    pub parent_session_id: String,
    pub parent_branch_id: String,
    pub parent_turn_id: u64,
    pub kind: String,
    pub tool_mode: String,
    pub parent_repo_root: PathBuf,
    pub execution_root: PathBuf,
    pub base_revision: String,
    pub state: String,
    pub child_session_id: Option<String>,
    pub created_at: i64,
    pub ready_at: Option<i64>,
    pub bound_at: Option<i64>,
    pub cleanup_started_at: Option<i64>,
    pub removed_at: Option<i64>,
    pub error: Option<String>,
    pub delegation_root_id: Option<String>,
    pub delegation_allocation_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelegationLimits {
    pub max_children_created: u32,
    pub max_active_children: u32,
    pub max_model_attempts: u32,
    pub max_depth: u8,
    pub deadline_seconds: u32,
}
impl DelegationLimits {
    pub(crate) const MAX_DEPTH: u8 = 4;

    pub fn validate(self) -> Result<Self> {
        if !(1..=32).contains(&self.max_children_created)
            || !(1..=4).contains(&self.max_active_children)
            || self.max_active_children > self.max_children_created
            || !(1..=256).contains(&self.max_model_attempts)
            || !(1..=Self::MAX_DEPTH).contains(&self.max_depth)
            || !(1..=86_400).contains(&self.deadline_seconds)
        {
            return Err(Error::Config(
                "invalid bounded subagent delegation limits".into(),
            ));
        }
        Ok(self)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DelegationRootInfo {
    pub id: String,
    pub root_session_id: String,
    pub root_branch_id: String,
    pub root_turn_id: u64,
    pub state: String,
    pub limits: DelegationLimits,
    pub deadline_at: i64,
    pub children_created: u32,
    pub active_children: u32,
    pub model_attempts_started: u32,
    pub model_attempts_finished: u32,
    pub input_tokens_known: u64,
    pub output_tokens_known: u64,
    pub calls_without_complete_usage: u32,
    pub child_routing_revision_id: Option<String>,
    pub planner_routing_revision_id: Option<String>,
    pub guardian_routing_revision_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DelegationChildAllocationInfo {
    pub id: String,
    pub root_id: String,
    pub parent_session_id: String,
    pub parent_branch_id: String,
    pub parent_turn_id: u64,
    pub depth: u8,
    pub state: String,
    pub child_session_id: Option<String>,
    pub execution_binding_id: Option<String>,
    pub parent_allocation_id: Option<String>,
    pub routing_operation_id: Option<String>,
    pub routing_target_id: Option<String>,
    pub routing_selection_source: Option<String>,
    pub selected_identity: Option<InvocationIdentity>,
    pub routing_bound_at: Option<i64>,
    pub created_at: i64,
    pub settled_at: Option<i64>,
    pub error: Option<String>,
}

pub fn new_subagent_execution_binding_id() -> Result<String> {
    id("sxb")
}

fn path_bytes(path: &Path) -> Result<Vec<u8>> {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    {
        return Err(Error::Config(
            "subagent execution paths must be absolute without '..'".into(),
        ));
    }
    let bytes = aw_platform::os_str_bytes(path.as_os_str())
        .map_err(Error::Io)?
        .into_owned();
    if bytes.is_empty() || bytes.len() > 16 * 1024 || bytes.contains(&0) {
        return Err(Error::Config(
            "invalid bounded subagent execution path".into(),
        ));
    }
    Ok(bytes)
}

fn path_from_bytes(bytes: Vec<u8>) -> Result<PathBuf> {
    if bytes.is_empty() || bytes.len() > 16 * 1024 || bytes.contains(&0) {
        return Err(Error::Storage("invalid stored subagent execution path"));
    }
    Ok(PathBuf::from(
        aw_platform::os_string_from_bytes(bytes).map_err(Error::Io)?,
    ))
}

fn require_clear_worktrees(
    mut rows: rusqlite::Rows<'_>,
    conflicts: impl Fn(&Path) -> bool,
) -> Result<()> {
    while let Some(row) = db(rows.next())? {
        let checkout = path_from_bytes(db(row.get(0))?)?;
        if conflicts(&checkout) {
            return Err(Error::Conflict("managed worktree is reserved"));
        }
    }
    Ok(())
}

/// Only publication hands a ready checkout to ordinary Sandbox admission.
/// An unknown outcome keeps the original creation or cleanup reservation.
pub(crate) fn require_unreserved_worktree_in(
    c: &rusqlite::Connection,
    root: &Path,
    cwd: &Path,
) -> Result<()> {
    let mut query = db(c.prepare_cached(
        "SELECT execution_root FROM subagent_execution_bindings
         WHERE state IN ('planned','ready','cleanup_planned','unknown')",
    ))?;
    let rows = db(query.query([]))?;
    require_clear_worktrees(rows, |path| root.starts_with(path) || cwd.starts_with(path))
}

/// Binding admits ambient use, but Git still owns the entire checkout
/// until removal. A new source must not materialize under that owner.
pub(crate) fn require_outside_bound_worktrees_in(
    c: &rusqlite::Connection,
    root: &str,
    cwd: &str,
) -> Result<()> {
    let mut query = db(c.prepare_cached(
        "SELECT execution_root FROM subagent_execution_bindings WHERE state='bound'",
    ))?;
    let rows = db(query.query([]))?;
    let (root, cwd) = (Path::new(root), Path::new(cwd));
    require_clear_worktrees(rows, |path| root.starts_with(path) || cwd.starts_with(path))
}

/// Git changes the entire checkout. Even a bound checkout with both
/// Session paths in subdirectories must not overlap another checkout.
fn require_worktree_change_in(
    c: &rusqlite::Connection,
    root: &Path,
    current: Option<&SubagentExecutionBindingInfo>,
) -> Result<()> {
    let mut query = db(c.prepare_cached(
        "SELECT execution_root FROM subagent_execution_bindings
         WHERE state<>'removed' AND id IS NOT ?1",
    ))?;
    let rows = db(query.query([current.map(|binding| binding.id.as_str())]))?;
    require_clear_worktrees(rows, |other| {
        root.starts_with(other) || other.starts_with(root)
    })?;
    crate::sandbox_owner::require_worktree_layout_in(
        c,
        root,
        current.and_then(|binding| binding.child_session_id.as_deref()),
    )
}

fn managed_relative<'a>(path: &'a Path, repo: &Path) -> Result<&'a Path> {
    path.strip_prefix(repo)
        .ok()
        .filter(|suffix| {
            !suffix
                .components()
                .any(|c| c == std::path::Component::ParentDir)
        })
        .ok_or(Error::Denied(
            "parent paths must stay inside the managed Git repository",
        ))
}

/// Constructed only after checking the exact parent Turn and allocation.
pub(crate) struct ReadyWorktree(String);

impl ReadyWorktree {
    pub(crate) fn bind_in(self, c: &rusqlite::Connection, child: &str) -> Result<()> {
        let changed = db(c.execute(
            "UPDATE subagent_execution_bindings
             SET state='bound',child_session_id=?1,bound_at=?2,error=NULL
             WHERE id=?3 AND state='ready' AND child_session_id IS NULL",
            params![child, now(), self.0],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict(
                "managed child execution binding was consumed concurrently",
            ));
        }
        Ok(())
    }
}

fn validate_revision(value: &str) -> Result<()> {
    if !matches!(value.len(), 40 | 64) || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(Error::Config(
            "invalid exact Git object ID for subagent execution".into(),
        ));
    }
    Ok(())
}

fn bounded_execution_error(value: Option<&str>) -> Result<Option<String>> {
    let Some(value) = value else {
        return Ok(None);
    };
    if value.len() > 4096 || value.chars().any(char::is_control) {
        return Err(Error::Config(
            "invalid bounded subagent execution error".into(),
        ));
    }
    Ok(Some(value.to_owned()))
}

fn validate_sha256(value: &str) -> Result<()> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(Error::Config(
            "subagent task digest must be 32-byte lowercase/uppercase hex".into(),
        ));
    }
    Ok(())
}

fn validate_tool_mode(value: &str) -> Result<()> {
    if matches!(
        value,
        "off" | "read-only" | "rw" | "full" | "workspace" | "trusted"
    ) {
        Ok(())
    } else {
        Err(Error::Config("invalid subagent tool mode".into()))
    }
}

fn constructor_receipt_in(
    c: &rusqlite::Connection,
    session: &str,
    branch: &str,
    turn: u64,
    call: &str,
) -> Result<Option<(String, String)>> {
    let mut statement = db(c.prepare_cached(
        "SELECT json_extract(data_json,'$.subagent_id'),
                json_extract(data_json,'$.fingerprint')
         FROM audit
         WHERE session_id=?1 AND action=?2
           AND json_extract(data_json,'$.parent_branch_id')=?3
           AND json_extract(data_json,'$.parent_turn_id')=?4
           AND json_extract(data_json,'$.call_id')=?5
         ORDER BY seq DESC LIMIT 1",
    ))?;
    db(statement
        .query_row(
            params![session, AGENT_CONSTRUCTOR_ACTION, branch, turn, call],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional())
}

fn row(c: &rusqlite::Connection, id: &str) -> Result<SubagentInfo> {
    let value = db(c
        .query_row(
            "SELECT a.id,a.parent_session_id,a.parent_branch_id,a.parent_head,
                    a.parent_branch_revision,a.parent_turn_id,a.child_session_id,s.title,
                    a.mode,a.state,a.task_sha256,a.invocation_identity_json,a.tool_mode,
                    a.delegation_root_id,a.delegation_allocation_id,a.recursive_depth,
                    a.created_at,a.started_at,a.settled_at,a.error
             FROM subagent_sessions a
             JOIN sessions s ON s.id=a.child_session_id
             WHERE a.id=?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, u64>(4)?,
                    r.get::<_, u64>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, String>(11)?,
                    r.get::<_, String>(12)?,
                    r.get::<_, String>(13)?,
                    r.get::<_, String>(14)?,
                    r.get::<_, u8>(15)?,
                    r.get::<_, i64>(16)?,
                    r.get::<_, Option<i64>>(17)?,
                    r.get::<_, Option<i64>>(18)?,
                    r.get::<_, Option<String>>(19)?,
                ))
            },
        )
        .optional())?
    .ok_or(Error::Denied("subagent unavailable or not permitted"))?;
    Ok(SubagentInfo {
        id: value.0,
        parent_session_id: value.1,
        parent_branch_id: value.2,
        parent_head: value.3,
        parent_branch_revision: value.4,
        parent_turn_id: value.5,
        child_session_id: value.6,
        title: value.7,
        mode: value.8.parse()?,
        state: value.9,
        task_sha256: value.10,
        identity: decode(&value.11)?,
        tool_mode: value.12,
        delegation_root_id: Some(value.13),
        delegation_allocation_id: Some(value.14),
        depth: Some(value.15),
        created_at: value.16,
        started_at: value.17,
        settled_at: value.18,
        error: value.19,
    })
}

fn model_only_parent_run(
    c: &rusqlite::Connection,
    child_session: &str,
    root_key: &str,
    identity: Option<&InvocationIdentity>,
) -> Result<Option<String>> {
    let relation: Option<(String, String, u64, String, String, String, String)> = db(c
        .query_row(
            "SELECT parent_session_id,parent_branch_id,parent_turn_id,invocation_identity_json,
                    tool_mode,state,delegation_root_id
             FROM subagent_sessions WHERE child_session_id=?1",
            [child_session],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .optional())?;
    let Some((
        parent_session,
        parent_branch,
        parent_turn_id,
        stored_identity,
        tool_mode,
        state,
        root_id,
    )) = relation
    else {
        return Ok(None);
    };
    if tool_mode != "off" || state != "running" {
        return Ok(None);
    }
    let stored_identity: InvocationIdentity = decode(&stored_identity)?;
    if identity.is_some_and(|identity| identity != &stored_identity) {
        return Ok(None);
    }
    let root = delegation_root_row(c, &root_id)?;
    if root.state != "active" {
        return Ok(None);
    }

    // The direct parent must be either the root Agent itself or another running
    // model-only child in the same delegation root with the exact same identity.
    if parent_session == root.root_session_id {
        if parent_branch != root.root_branch_id || parent_turn_id != root.root_turn_id {
            return Ok(None);
        }
    } else {
        let parent_ok: bool = db(c.query_row(
            "SELECT EXISTS(
                SELECT 1
                FROM subagent_sessions p
                JOIN delegation_child_allocations a
                  ON a.id=p.delegation_allocation_id
                 AND a.root_id=p.delegation_root_id
                 AND a.child_session_id=p.child_session_id
                WHERE p.child_session_id=?1 AND p.delegation_root_id=?2
                  AND p.state='running' AND p.tool_mode='off'
                  AND a.state='running'
             )",
            params![parent_session, root_id],
            |r| r.get(0),
        ))?;
        if !parent_ok {
            return Ok(None);
        }
    }

    let direct_parent_run: Option<String> = db(c
        .query_row(
            "SELECT active_run FROM branches WHERE id=?1 AND session_id=?2",
            params![parent_branch, parent_session],
            |r| r.get(0),
        )
        .optional())?
    .flatten();
    let Some(direct_parent_run) = direct_parent_run else {
        return Ok(None);
    };
    let direct_parent_running: bool = db(c.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM runs
            WHERE id=?1 AND session_id=?2 AND branch_id=?3
              AND turn_id=?4 AND status='running'
         )",
        params![
            direct_parent_run,
            parent_session,
            parent_branch,
            parent_turn_id
        ],
        |r| r.get(0),
    ))?;
    if !direct_parent_running {
        return Ok(None);
    }

    // The original root Agent remains the only legitimate owner of the physical
    // root. Deeper model-only descendants have synthetic run keys. Any other
    // physical run or hazard still blocks recursive admission.
    let root_run: Option<String> = db(c
        .query_row(
            "SELECT active_run FROM branches WHERE id=?1 AND session_id=?2",
            params![root.root_branch_id, root.root_session_id],
            |r| r.get(0),
        )
        .optional())?
    .flatten();
    let Some(root_run) = root_run else {
        return Ok(None);
    };
    let root_running: bool = db(c.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM runs
            WHERE id=?1 AND session_id=?2 AND branch_id=?3 AND turn_id=?4
              AND root_key=?5 AND status='running'
         )",
        params![
            root_run,
            root.root_session_id,
            root.root_branch_id,
            root.root_turn_id,
            root_key
        ],
        |r| r.get(0),
    ))?;
    if !root_running {
        return Ok(None);
    }
    let foreign_hazards: i64 = db(c.query_row(
        "SELECT count(*) FROM hazards
         WHERE root_key=?1 AND state<>'settled' AND run_id<>?2",
        params![root_key, root_run],
        |r| r.get(0),
    ))?;
    let foreign_runs: i64 = db(c.query_row(
        "SELECT count(*) FROM runs
         WHERE root_key=?1 AND status='running' AND id<>?2",
        params![root_key, root_run],
        |r| r.get(0),
    ))?;
    if foreign_hazards != 0 || foreign_runs != 0 {
        return Ok(None);
    }
    Ok(Some(direct_parent_run))
}

pub(crate) fn model_only_child_can_ignore_parent_hazard(
    c: &rusqlite::Connection,
    child_session: &str,
    root_key: &str,
) -> Result<bool> {
    Ok(model_only_parent_run(c, child_session, root_key, None)?.is_some())
}

fn execution_row(c: &rusqlite::Connection, id: &str) -> Result<SubagentExecutionBindingInfo> {
    let value = db(c
        .query_row(
            "SELECT id,parent_session_id,parent_branch_id,parent_turn_id,kind,tool_mode,
                    parent_repo_root,execution_root,base_revision,state,child_session_id,
                    created_at,ready_at,bound_at,cleanup_started_at,removed_at,error,
                    delegation_root_id,delegation_allocation_id
             FROM subagent_execution_bindings WHERE id=?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, u64>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, Vec<u8>>(6)?,
                    r.get::<_, Vec<u8>>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, Option<String>>(10)?,
                    r.get::<_, i64>(11)?,
                    r.get::<_, Option<i64>>(12)?,
                    r.get::<_, Option<i64>>(13)?,
                    r.get::<_, Option<i64>>(14)?,
                    r.get::<_, Option<i64>>(15)?,
                    r.get::<_, Option<String>>(16)?,
                    r.get::<_, String>(17)?,
                    r.get::<_, String>(18)?,
                ))
            },
        )
        .optional())?
    .ok_or(Error::Denied(
        "subagent execution binding unavailable or not permitted",
    ))?;
    Ok(SubagentExecutionBindingInfo {
        id: value.0,
        parent_session_id: value.1,
        parent_branch_id: value.2,
        parent_turn_id: value.3,
        kind: value.4,
        tool_mode: value.5,
        parent_repo_root: path_from_bytes(value.6)?,
        execution_root: path_from_bytes(value.7)?,
        base_revision: value.8,
        state: value.9,
        child_session_id: value.10,
        created_at: value.11,
        ready_at: value.12,
        bound_at: value.13,
        cleanup_started_at: value.14,
        removed_at: value.15,
        error: value.16,
        delegation_root_id: Some(value.17),
        delegation_allocation_id: Some(value.18),
    })
}

pub(crate) fn delegation_root_row(
    c: &rusqlite::Connection,
    id: &str,
) -> Result<DelegationRootInfo> {
    let value = db(c
        .query_row(
            "SELECT id,root_session_id,root_branch_id,root_turn_id,state,
                    max_children_created,max_active_children,max_model_attempts,recursive_max_depth,
                    deadline_seconds,deadline_at,children_created,active_children,
                    model_attempts_started,model_attempts_finished,input_tokens_known,
                    output_tokens_known,calls_without_complete_usage,child_routing_revision_id,planner_routing_revision_id,
                    guardian_routing_revision_id,created_at,updated_at
             FROM delegation_roots WHERE id=?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, u64>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, u32>(5)?,
                    r.get::<_, u32>(6)?,
                    r.get::<_, u32>(7)?,
                    r.get::<_, u8>(8)?,
                    r.get::<_, u32>(9)?,
                    r.get::<_, i64>(10)?,
                    r.get::<_, u32>(11)?,
                    r.get::<_, u32>(12)?,
                    r.get::<_, u32>(13)?,
                    r.get::<_, u32>(14)?,
                    r.get::<_, u64>(15)?,
                    r.get::<_, u64>(16)?,
                    r.get::<_, u32>(17)?,
                    r.get::<_, Option<String>>(18)?,
                    r.get::<_, Option<String>>(19)?,
                    r.get::<_, Option<String>>(20)?,
                    r.get::<_, i64>(21)?,
                    r.get::<_, i64>(22)?,
                ))
            },
        )
        .optional())?
    .ok_or(Error::Denied(
        "delegation root unavailable or not permitted",
    ))?;
    Ok(DelegationRootInfo {
        id: value.0,
        root_session_id: value.1,
        root_branch_id: value.2,
        root_turn_id: value.3,
        state: value.4,
        limits: DelegationLimits {
            max_children_created: value.5,
            max_active_children: value.6,
            max_model_attempts: value.7,
            max_depth: value.8,
            deadline_seconds: value.9,
        },
        deadline_at: value.10,
        children_created: value.11,
        active_children: value.12,
        model_attempts_started: value.13,
        model_attempts_finished: value.14,
        input_tokens_known: value.15,
        output_tokens_known: value.16,
        calls_without_complete_usage: value.17,
        child_routing_revision_id: value.18,
        planner_routing_revision_id: value.19,
        guardian_routing_revision_id: value.20,
        created_at: value.21,
        updated_at: value.22,
    })
}

pub(crate) fn delegation_allocation_row(
    c: &rusqlite::Connection,
    id: &str,
) -> Result<DelegationChildAllocationInfo> {
    let value = db(c
        .query_row(
            "SELECT id,root_id,parent_session_id,parent_branch_id,parent_turn_id,recursive_depth,state,
                    child_session_id,execution_binding_id,parent_allocation_id,routing_operation_id,
                    routing_target_id,routing_selection_source,selected_identity_json,routing_bound_at,
                    created_at,settled_at,error
             FROM delegation_child_allocations WHERE id=?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, u64>(4)?,
                    r.get::<_, u8>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, Option<String>>(7)?,
                    r.get::<_, Option<String>>(8)?,
                    r.get::<_, Option<String>>(9)?,
                    r.get::<_, Option<String>>(10)?,
                    r.get::<_, Option<String>>(11)?,
                    r.get::<_, Option<String>>(12)?,
                    r.get::<_, Option<String>>(13)?,
                    r.get::<_, Option<i64>>(14)?,
                    r.get::<_, i64>(15)?,
                    r.get::<_, Option<i64>>(16)?,
                    r.get::<_, Option<String>>(17)?,
                ))
            },
        )
        .optional())?
    .ok_or(Error::Denied(
        "delegation child allocation unavailable or not permitted",
    ))?;
    Ok(DelegationChildAllocationInfo {
        id: value.0,
        root_id: value.1,
        parent_session_id: value.2,
        parent_branch_id: value.3,
        parent_turn_id: value.4,
        depth: value.5,
        state: value.6,
        child_session_id: value.7,
        execution_binding_id: value.8,
        parent_allocation_id: value.9,
        routing_operation_id: value.10,
        routing_target_id: value.11,
        routing_selection_source: value.12,
        selected_identity: value.13.as_deref().map(decode).transpose()?,
        routing_bound_at: value.14,
        created_at: value.15,
        settled_at: value.16,
        error: value.17,
    })
}

// Planning requires an unused reservation. Publication must consume
// exactly the checkout linked by that plan, never a model-only fallback.
fn reserved_child_in(
    c: &rusqlite::Connection,
    parent: crate::agent_owner::AgentKey<'_>,
    turn: u64,
    root_id: &str,
    allocation_id: &str,
    execution_binding_id: Option<&str>,
) -> Result<(DelegationRootInfo, DelegationChildAllocationInfo)> {
    let root = delegation_root_row(c, root_id)?;
    let allocation = delegation_allocation_row(c, allocation_id)?;
    if root.state != "active"
        || now() >= root.deadline_at
        || allocation.root_id != root_id
        || allocation.parent_session_id != parent.session
        || allocation.parent_branch_id != parent.branch
        || allocation.parent_turn_id != turn
        || allocation.depth == 0
        || allocation.depth > root.limits.max_depth
        || allocation.state != "reserved"
        || allocation.child_session_id.is_some()
        || allocation.execution_binding_id.as_deref() != execution_binding_id
    {
        return Err(Error::Conflict(
            "child does not match its live delegation reservation",
        ));
    }
    Ok((root, allocation))
}

pub(crate) fn require_active_parent_turn(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    parent_session: &str,
    parent_branch: &str,
    parent_turn_id: u64,
) -> Result<(crate::SessionInfo, crate::BranchInfo)> {
    if parent_turn_id == 0 || !principal_is_session_owner(c, parent_session, actor)? {
        return Err(Error::Denied(
            "subagent execution requires the native parent Session owner",
        ));
    }
    let parent = session_in(c, parent_session)?;
    let branch = branch_in(c, parent_session, parent_branch)?;
    let active_run = branch.active_run.as_deref().ok_or(Error::Conflict(
        "subagent execution admission requires the active parent Agent turn",
    ))?;
    let (_, epoch) = crate::turn_observation::running_turn_with_epoch_in(
        c,
        parent_session,
        &branch.id,
        Some(active_run),
    )?
    .filter(|(turn, _)| *turn == parent_turn_id)
    .ok_or(Error::Conflict(
        "subagent execution admission does not match the active parent turn",
    ))?;
    crate::workspace_writer::require_workspace_writer(c, &parent.workspace_id)?
        .require_epoch(epoch)?;
    // Delegated work retains the original parent Turn's source authority. A
    // later desired harness never rewrites that admission, and this does not
    // select or install a harness for the separate child execution.
    let constraint = crate::harness_binding::constraint_from_run_in(c, active_run)?;
    crate::harness_binding::authorize_constraint_in(
        c,
        actor,
        parent_session,
        &branch.id,
        &constraint,
    )?;
    Ok((parent, branch))
}

pub(crate) fn model_only_child_root(child_session: &str, root_key: &str) -> String {
    format!("subagent:{root_key}:{child_session}")
}

pub(crate) fn model_only_child_run_key(
    c: &rusqlite::Connection,
    child_session: &str,
    root_key: &str,
    identity: &InvocationIdentity,
) -> Result<Option<String>> {
    Ok(
        model_only_parent_run(c, child_session, root_key, Some(identity))?
            .map(|_| model_only_child_root(child_session, root_key)),
    )
}

/// A child classifier is still provisioning work of its exact original parent
/// Turn. Running child Agents have their own lifetime and do not use this gate.
#[cfg(feature = "routing")]
pub(crate) fn delegation_route_in(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    expected_root: Option<&str>,
    allocation_id: &str,
    op: &crate::routing::RoutingOperationInfo,
) -> Result<DelegationRootInfo> {
    use crate::routing::RoutingSelectionSource;

    let allocation = delegation_allocation_row(c, allocation_id)?;
    if expected_root.is_some_and(|id| id != allocation.root_id)
        || allocation.state != "reserved"
        || allocation.child_session_id.is_some()
        || allocation.routing_operation_id.is_some()
        || allocation.selected_identity.is_some()
    {
        return Err(Error::Denied(
            "delegation routing allocation is not reserved",
        ));
    }
    let root = delegation_root_row(c, &allocation.root_id)?;
    if !principal_is_session_owner(c, &root.root_session_id, actor)? {
        return Err(Error::Denied("delegation routing belongs to another owner"));
    }
    if root.state != "active" || now() >= root.deadline_at {
        return Err(Error::Limit("delegation root deadline is exhausted"));
    }
    let (_, branch) = require_active_parent_turn(
        c,
        actor,
        &allocation.parent_session_id,
        &allocation.parent_branch_id,
        allocation.parent_turn_id,
    )?;
    if op.actor_user_id != ensure_user_for_principal(c, actor)?
        || op.session_id != allocation.parent_session_id
        || op.branch_id != branch.id
        || op.branch_head != branch.head
        || op.branch_revision != branch.revision
        || op.role != "worker"
        || op.consumed_at.is_some()
        || root.child_routing_revision_id.as_deref() != Some(op.revision_id.as_str())
    {
        return Err(Error::Denied(
            "routing operation differs from its original child source",
        ));
    }

    // Either unique ID can reveal a conflicting reservation.
    let budget: Option<bool> = db(c
        .query_row(
            "SELECT root_id=?1 AND allocation_id=?2 AND routing_operation_id=?3
                AND CASE WHEN ?4='selected' THEN state='finished' AND outcome IS 'completed'
                         ELSE state='started' END
             FROM delegation_routing_attempts WHERE allocation_id=?2 OR routing_operation_id=?3",
            params![root.id, allocation_id, op.id, op.state],
            |row| row.get(0),
        )
        .optional())?;
    let valid = match (op.selection_source, op.state.as_str()) {
        (RoutingSelectionSource::Classifier, "admitted") => budget != Some(false),
        (RoutingSelectionSource::Classifier, "classifier_started" | "selected") => {
            budget == Some(true)
        }
        (RoutingSelectionSource::Fixed | RoutingSelectionSource::Affinity, "selected") => {
            budget.is_none()
        }
        _ => false,
    };
    if !valid {
        return Err(Error::Denied(
            "child routing operation differs from its budget reservation",
        ));
    }
    let run = branch.active_run.as_deref().ok_or(Error::Storage(
        "verified delegation parent lost its active Turn",
    ))?;
    let parent = crate::harness_binding::constraint_from_run_in(c, run)?;
    let route = crate::routing::constraint_from_route_in(c, &op.id)?;
    if route != parent {
        return Err(Error::Conflict(
            "child route and original parent harness constraints disagree",
        ));
    }
    Ok(root)
}

pub(crate) fn validate_child_routing_revision(
    c: &rusqlite::Connection,
    owner_user_id: &str,
    revision_id: Option<&str>,
) -> Result<()> {
    let Some(revision_id) = revision_id else {
        return Ok(());
    };
    let valid: bool = db(c.query_row(
        "SELECT EXISTS(
            SELECT 1
            FROM routing_strategy_revisions r
            JOIN routing_strategies s ON s.id=r.strategy_id
            WHERE r.revision_id=?1
              AND r.created_by_user_id=?2
              AND s.owner_user_id=?2
              AND s.status='active'
              AND json_extract(r.definition_json,'$.role')='worker'
         )",
        params![revision_id, owner_user_id],
        |r| r.get(0),
    ))?;
    if !valid {
        return Err(Error::Denied(
            "child routing revision must be an active actor-owned worker strategy",
        ));
    }
    Ok(())
}

impl SessionStore {
    pub fn reserve_delegation_child(
        &self,
        actor: &PrincipalId,
        parent_session: &str,
        parent_branch: &str,
        parent_turn_id: u64,
        limits: DelegationLimits,
        child_routing_revision_id: Option<&str>,
        depth: u8,
    ) -> Result<(DelegationRootInfo, DelegationChildAllocationInfo)> {
        let limits = limits.validate()?;
        if depth != 1 {
            return Err(Error::Denied(
                "top-level subagent allocation depth must be one",
            ));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (_parent, branch) =
            require_active_parent_turn(&tx, actor, parent_session, parent_branch, parent_turn_id)?;
        let user = ensure_user_for_principal(&tx, actor)?;
        validate_child_routing_revision(&tx, &user, child_routing_revision_id)?;
        let existing: Option<String> = db(tx
            .query_row(
                "SELECT id FROM delegation_roots
                 WHERE root_session_id=?1 AND root_branch_id=?2 AND root_turn_id=?3",
                params![parent_session, branch.id, parent_turn_id],
                |r| r.get(0),
            )
            .optional())?;
        let root_id = if let Some(root_id) = existing {
            let root = delegation_root_row(&tx, &root_id)?;
            if root.limits != limits
                || root.child_routing_revision_id.as_deref() != child_routing_revision_id
            {
                return Err(Error::Conflict(
                    "delegation limits or child routing revision changed during the active parent turn",
                ));
            }
            root_id
        } else {
            let root_id = id("dgr")?;
            let at = now();
            let deadline_at = at.saturating_add(i64::from(limits.deadline_seconds) * 1_000_000);
            db(tx.execute(
                "INSERT INTO delegation_roots(
                    id,root_session_id,root_branch_id,root_turn_id,created_by_user_id,state,
                    max_children_created,max_active_children,max_model_attempts,recursive_max_depth,
                    deadline_seconds,deadline_at,created_at,updated_at,child_routing_revision_id
                 ) VALUES(?1,?2,?3,?4,?5,'active',?6,?7,?8,?9,?10,?11,?12,?12,?13)",
                params![
                    root_id,
                    parent_session,
                    branch.id,
                    parent_turn_id,
                    user,
                    limits.max_children_created,
                    limits.max_active_children,
                    limits.max_model_attempts,
                    limits.max_depth,
                    limits.deadline_seconds,
                    deadline_at,
                    at,
                    child_routing_revision_id,
                ],
            ))?;
            root_id
        };
        let root = delegation_root_row(&tx, &root_id)?;
        if root.state != "active" || now() >= root.deadline_at {
            db(tx.execute(
                "UPDATE delegation_roots SET state='exhausted',updated_at=?1
                 WHERE id=?2 AND state='active'",
                params![now(), root_id],
            ))?;
            db(tx.commit())?;
            return Err(Error::Limit("delegation root deadline is exhausted"));
        }
        if root.children_created >= root.limits.max_children_created {
            return Err(Error::Limit("delegation child-created limit reached"));
        }
        let allocation_id = id("dga")?;
        let at = now();
        db(tx.execute(
            "INSERT INTO delegation_child_allocations(
                id,root_id,parent_session_id,parent_branch_id,parent_turn_id,state,created_at,
                recursive_depth,parent_allocation_id
             ) VALUES(?1,?2,?3,?4,?5,'reserved',?6,?7,NULL)",
            params![
                allocation_id,
                root_id,
                parent_session,
                branch.id,
                parent_turn_id,
                at,
                depth,
            ],
        ))?;
        let changed = db(tx.execute(
            "UPDATE delegation_roots
             SET children_created=children_created+1,updated_at=?1
             WHERE id=?2 AND children_created<max_children_created",
            params![at, root_id],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict(
                "delegation child allocation raced its root limit",
            ));
        }
        let txid = durability::tx_id()?;
        durability::commit_event(
            &tx,
            &txid,
            "delegation.child_reserved",
            "delegation_child_allocation",
            &allocation_id,
            Some(actor),
            serde_json::json!({"root_id":root_id,"depth":depth}),
        )?;
        db(tx.commit())?;
        Ok((
            delegation_root_row(&c, &root_id)?,
            delegation_allocation_row(&c, &allocation_id)?,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn reserve_delegation_descendant(
        &self,
        actor: &PrincipalId,
        root_id: &str,
        parent_allocation_id: &str,
        parent_session: &str,
        parent_branch: &str,
        parent_turn_id: u64,
        limits: DelegationLimits,
        child_routing_revision_id: Option<&str>,
        identity: &InvocationIdentity,
    ) -> Result<(DelegationRootInfo, DelegationChildAllocationInfo)> {
        let limits = limits.validate()?;
        if identity.actor != *actor {
            return Err(Error::Denied("descendant delegation actor changed"));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (_parent, branch) =
            require_active_parent_turn(&tx, actor, parent_session, parent_branch, parent_turn_id)?;
        let root = delegation_root_row(&tx, root_id)?;
        if root.limits != limits
            || root.child_routing_revision_id.as_deref() != child_routing_revision_id
        {
            return Err(Error::Conflict(
                "delegation limits or child routing revision changed inside the recursive root",
            ));
        }
        if root.state != "active" || now() >= root.deadline_at {
            db(tx.execute(
                "UPDATE delegation_roots SET state='exhausted',updated_at=?1
                 WHERE id=?2 AND state='active'",
                params![now(), root_id],
            ))?;
            db(tx.commit())?;
            return Err(Error::Limit("delegation root deadline is exhausted"));
        }
        if root.children_created >= root.limits.max_children_created {
            return Err(Error::Limit("delegation child-created limit reached"));
        }
        let parent_allocation = delegation_allocation_row(&tx, parent_allocation_id)?;
        if parent_allocation.root_id != root_id
            || parent_allocation.child_session_id.as_deref() != Some(parent_session)
            || parent_allocation.state != "running"
        {
            return Err(Error::Denied(
                "recursive delegation requires the running direct-parent allocation",
            ));
        }
        let parent_relation: Option<(String, String, u8)> = db(tx
            .query_row(
                "SELECT invocation_identity_json,state,recursive_depth
                 FROM subagent_sessions
                 WHERE child_session_id=?1 AND delegation_root_id=?2
                   AND delegation_allocation_id=?3",
                params![parent_session, root_id, parent_allocation_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional())?;
        let Some((stored_identity_json, relation_state, relation_depth)) = parent_relation else {
            return Err(Error::Denied(
                "recursive delegation parent relation is unavailable",
            ));
        };
        let stored_identity: InvocationIdentity = decode(&stored_identity_json)?;
        if stored_identity != *identity
            || relation_state != "running"
            || relation_depth != parent_allocation.depth
        {
            return Err(Error::Denied(
                "recursive delegation cannot widen or change direct-parent authority",
            ));
        }
        let next_depth = parent_allocation
            .depth
            .checked_add(1)
            .ok_or(Error::Limit("recursive delegation depth overflow"))?;
        if next_depth > root.limits.max_depth {
            return Err(Error::Limit("delegation recursive depth limit reached"));
        }
        let allocation_id = id("dga")?;
        let at = now();
        db(tx.execute(
            "INSERT INTO delegation_child_allocations(
                id,root_id,parent_session_id,parent_branch_id,parent_turn_id,state,created_at,
                recursive_depth,parent_allocation_id
             ) VALUES(?1,?2,?3,?4,?5,'reserved',?6,?7,?8)",
            params![
                allocation_id,
                root_id,
                parent_session,
                branch.id,
                parent_turn_id,
                at,
                next_depth,
                parent_allocation_id,
            ],
        ))?;
        let changed = db(tx.execute(
            "UPDATE delegation_roots
             SET children_created=children_created+1,updated_at=?1
             WHERE id=?2 AND state='active' AND children_created<max_children_created",
            params![at, root_id],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict(
                "recursive delegation allocation raced its root limit",
            ));
        }
        let txid = durability::tx_id()?;
        durability::commit_event(
            &tx,
            &txid,
            "delegation.descendant_reserved",
            "delegation_child_allocation",
            &allocation_id,
            Some(actor),
            serde_json::json!({
                "root_id":root_id,
                "parent_allocation_id":parent_allocation_id,
                "depth":next_depth,
            }),
        )?;
        db(tx.commit())?;
        Ok((
            delegation_root_row(&c, root_id)?,
            delegation_allocation_row(&c, &allocation_id)?,
        ))
    }

    pub fn fail_delegation_child_allocation(
        &self,
        actor: &PrincipalId,
        allocation_id: &str,
        error: &str,
    ) -> Result<DelegationChildAllocationInfo> {
        let error = bounded_execution_error(Some(error))?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let allocation = delegation_allocation_row(&tx, allocation_id)?;
        if !principal_is_session_owner(&tx, &allocation.parent_session_id, actor)? {
            return Err(Error::Denied(
                "delegation allocation belongs to another owner",
            ));
        }
        let changed = db(tx.execute(
            "UPDATE delegation_child_allocations
             SET state='failed',settled_at=?1,error=?2
             WHERE id=?3 AND state='reserved'",
            params![now(), error, allocation_id],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict("delegation allocation is not reserved"));
        }
        db(tx.commit())?;
        delegation_allocation_row(&c, allocation_id)
    }

    pub fn delegation_child_allocation(
        &self,
        actor: &PrincipalId,
        allocation_id: &str,
    ) -> Result<DelegationChildAllocationInfo> {
        let c = self.connection()?;
        let allocation = delegation_allocation_row(&c, allocation_id)?;
        authorize(&c, &allocation.parent_session_id, actor, false)?;
        Ok(allocation)
    }

    pub fn delegation_root(
        &self,
        actor: &PrincipalId,
        root_id: &str,
    ) -> Result<DelegationRootInfo> {
        let c = self.connection()?;
        let root = delegation_root_row(&c, root_id)?;
        authorize(&c, &root.root_session_id, actor, false)?;
        Ok(root)
    }

    pub fn delegation_root_for_session(
        &self,
        actor: &PrincipalId,
        session_id: &str,
    ) -> Result<Option<DelegationRootInfo>> {
        let c = self.connection()?;
        authorize(&c, session_id, actor, false)?;
        let child_root: Option<String> = db(c
            .query_row(
                "SELECT delegation_root_id FROM subagent_sessions WHERE child_session_id=?1",
                [session_id],
                |r| r.get(0),
            )
            .optional())?;
        let root_id = if child_root.is_some() {
            child_root
        } else {
            db(c.query_row(
                "SELECT id FROM delegation_roots
                     WHERE root_session_id=?1 ORDER BY created_at DESC,id DESC LIMIT 1",
                [session_id],
                |r| r.get(0),
            )
            .optional())?
        };
        root_id.map(|id| delegation_root_row(&c, &id)).transpose()
    }

    pub fn visible_delegation_roots(&self, actor: &PrincipalId) -> Result<Vec<DelegationRootInfo>> {
        let c = self.connection()?;
        let actor_user = crate::user_for_principal(&c, actor)?;
        let mut query = db(c.prepare(
            "SELECT DISTINCT d.id
             FROM delegation_roots d
             JOIN sessions s ON s.id=d.root_session_id
             LEFT JOIN members m ON m.session_id=s.id
             WHERE (m.principal_user_id IS NULL AND m.principal=?1)
                OR (?2 IS NOT NULL AND (s.owner_user_id=?2 OR m.principal_user_id=?2))
             ORDER BY d.created_at DESC,d.id DESC LIMIT 512",
        ))?;
        let ids = db(query.query_map(params![actor.as_str(), actor_user], |r| {
            r.get::<_, String>(0)
        }))?;
        let ids = db(ids.collect::<rusqlite::Result<Vec<_>>>())?;
        ids.iter().map(|id| delegation_root_row(&c, id)).collect()
    }

    /// Recheck original child-provisioning authority before classifier hooks or
    /// provider dispatch. This grants no child execution or model-attempt budget.
    #[cfg(feature = "routing")]
    pub fn authorize_delegation_routing(
        &self,
        actor: &PrincipalId,
        root_id: &str,
        allocation_id: &str,
        routing_operation_id: &str,
    ) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let op = crate::routing::operation_row(&tx, routing_operation_id)?;
        delegation_route_in(&tx, actor, Some(root_id), allocation_id, &op)?;
        db(tx.commit())
    }

    #[cfg(feature = "routing")]
    pub fn reserve_delegation_routing_attempt(
        &self,
        actor: &PrincipalId,
        root_id: &str,
        allocation_id: &str,
        routing_operation_id: &str,
        identity: &InvocationIdentity,
    ) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let op = crate::routing::operation_row(&tx, routing_operation_id)?;
        let root = delegation_route_in(&tx, actor, Some(root_id), allocation_id, &op)?;
        if identity.actor != *actor || op.state != "admitted" {
            return Err(Error::Denied(
                "delegation routing attempt requires the original admitted classifier",
            ));
        }
        let existing: Option<String> = db(tx
            .query_row(
                "SELECT classifier_identity_json FROM delegation_routing_attempts
                 WHERE allocation_id=?1",
                [allocation_id],
                |r| r.get(0),
            )
            .optional())?;
        if let Some(stored) = existing {
            let stored: InvocationIdentity = decode(&stored)?;
            if stored != *identity {
                return Err(Error::Conflict(
                    "delegation routing classifier identity changed",
                ));
            }
            return Ok(());
        }
        if root.state != "active" || now() >= root.deadline_at {
            db(tx.execute(
                "UPDATE delegation_roots SET state='exhausted',updated_at=?1
                 WHERE id=?2 AND state='active'",
                params![now(), root_id],
            ))?;
            db(tx.commit())?;
            return Err(Error::Limit("delegation root deadline is exhausted"));
        }
        if root.model_attempts_started >= root.limits.max_model_attempts {
            return Err(Error::Limit("delegation model-attempt limit reached"));
        }
        let at = now();
        if self.inner.chat_budgets.get().is_some() {
            self.require_unmetered_model_allowed()?;
            let parent = delegation_allocation_row(&tx, allocation_id)?;
            let step = crate::chat_budget::ChatStep {
                session: &parent.parent_session_id,
                branch: &parent.parent_branch_id,
                turn: parent.parent_turn_id,
                actor,
                retry: None,
            };
            if let Some(block) = self.chat_budget_block(&tx, step, at)? {
                return Err(block.reason);
            }
        }
        db(tx.execute(
            "INSERT INTO delegation_routing_attempts(
                root_id,allocation_id,routing_operation_id,classifier_identity_json,state,started_at
             ) VALUES(?1,?2,?3,?4,'started',?5)",
            params![
                root_id,
                allocation_id,
                routing_operation_id,
                json(identity)?,
                at
            ],
        ))?;
        let changed = db(tx.execute(
            "UPDATE delegation_roots
             SET model_attempts_started=model_attempts_started+1,updated_at=?1
             WHERE id=?2 AND model_attempts_started<max_model_attempts",
            params![at, root_id],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict(
                "delegation routing attempt raced its root limit",
            ));
        }
        db(tx.commit())?;
        Ok(())
    }

    #[cfg(feature = "routing")]
    pub fn mark_delegation_routing_attempt_unknown(
        &self,
        actor: &PrincipalId,
        allocation_id: &str,
        reason: &str,
    ) -> Result<()> {
        let reason = bounded_execution_error(Some(reason))?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let allocation = delegation_allocation_row(&tx, allocation_id)?;
        let root = delegation_root_row(&tx, &allocation.root_id)?;
        if !principal_is_session_owner(&tx, &root.root_session_id, actor)? {
            return Err(Error::Denied(
                "delegation routing attempt belongs to another owner",
            ));
        }
        let changed = db(tx.execute(
            "UPDATE delegation_routing_attempts
             SET state='unknown',outcome=?1,finished_at=?2
             WHERE allocation_id=?3 AND state='started'",
            params![reason, now(), allocation_id],
        ))?;
        if changed != 1 {
            let state: Option<String> = db(tx
                .query_row(
                    "SELECT state FROM delegation_routing_attempts WHERE allocation_id=?1",
                    [allocation_id],
                    |r| r.get(0),
                )
                .optional())?;
            if state.as_deref() != Some("unknown") {
                return Err(Error::Conflict(
                    "delegation routing attempt is not markable unknown",
                ));
            }
        }
        db(tx.commit())?;
        Ok(())
    }

    #[cfg(feature = "routing")]
    pub fn finish_delegation_routing_attempt(
        &self,
        actor: &PrincipalId,
        allocation_id: &str,
        identity: &InvocationIdentity,
        result: &RoutingResult,
    ) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let allocation = delegation_allocation_row(&tx, allocation_id)?;
        let root = delegation_root_row(&tx, &allocation.root_id)?;
        if !principal_is_session_owner(&tx, &root.root_session_id, actor)? {
            return Err(Error::Denied(
                "delegation routing attempt belongs to another owner",
            ));
        }
        let row: Option<(String, String, String, Option<String>)> = db(tx
            .query_row(
                "SELECT state,classifier_identity_json,routing_operation_id,outcome
                 FROM delegation_routing_attempts WHERE allocation_id=?1 AND root_id=?2",
                params![allocation_id, root.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional())?;
        let Some((state, identity_json, operation_id, recorded)) = row else {
            return Err(Error::Conflict(
                "delegation routing attempt was not reserved",
            ));
        };
        // The ordinary journal commits first. Settlement accounts for that
        // paid attempt even if the parent has since lost authority to run.
        let stored: InvocationIdentity = decode(&identity_json)?;
        let attempt = crate::routing::attempt_row(&tx, &operation_id)?
            .ok_or(Error::Conflict("original routing attempt missing"))?;
        let terminal = match result.outcome {
            aw_agent_core::Outcome::Completed => "completed",
            aw_agent_core::Outcome::Cancelled => "cancelled",
            aw_agent_core::Outcome::Failed | aw_agent_core::Outcome::Incomplete => "failed",
        };
        if stored != *identity
            || attempt.classifier_identity != *identity
            || attempt.state != terminal
            || attempt.metadata != result.meta
            || attempt.selected_target_id.as_deref()
                != result
                    .proposal
                    .as_ref()
                    .map(|proposal| proposal.candidate_id.as_str())
            || attempt.error != result.error
        {
            return Err(Error::Conflict(
                "delegation usage differs from original routing result",
            ));
        }
        let outcome = if result.outcome == aw_agent_core::Outcome::Incomplete {
            "incomplete"
        } else {
            terminal
        };
        if state == "finished" && recorded.as_deref() == Some(outcome) {
            return Ok(());
        }
        if state != "started" {
            return Err(Error::Conflict(
                "delegation routing attempt is not settleable",
            ));
        }
        let usage = result.meta.as_ref().map(|meta| &meta.usage);
        let input = usage.and_then(|usage| usage.input_tokens);
        let output = usage.and_then(|usage| usage.output_tokens);
        let complete = input.is_some() && output.is_some();
        let at = now();
        db(tx.execute(
            "UPDATE delegation_routing_attempts
             SET state='finished',outcome=?1,metadata_json=?2,finished_at=?3
             WHERE allocation_id=?4 AND state='started'",
            params![
                outcome,
                result.meta.as_ref().map(json).transpose()?,
                at,
                allocation_id
            ],
        ))?;
        db(tx.execute(
            "UPDATE delegation_roots
             SET model_attempts_finished=model_attempts_finished+1,
                 input_tokens_known=input_tokens_known+?1,
                 output_tokens_known=output_tokens_known+?2,
                 calls_without_complete_usage=calls_without_complete_usage+?3,
                 updated_at=?4
             WHERE id=?5",
            params![
                input.unwrap_or(0),
                output.unwrap_or(0),
                i64::from(!complete),
                at,
                root.id
            ],
        ))?;
        db(tx.commit())?;
        Ok(())
    }

    pub fn reserve_delegation_model_attempt(
        &self,
        actor: &PrincipalId,
        root_id: &str,
        child_session_id: &str,
        turn_id: u64,
        ordinal: u32,
        identity: &InvocationIdentity,
    ) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let root = delegation_root_row(&tx, root_id)?;
        let reservation = Self::reserve_delegation_model_attempt_in(
            &tx,
            actor,
            &root,
            child_session_id,
            turn_id,
            ordinal,
            identity,
        )?;
        db(tx.commit())?;
        reservation.check_deadline()
    }

    fn reserve_delegation_model_attempt_in(
        tx: &rusqlite::Connection,
        actor: &PrincipalId,
        root: &DelegationRootInfo,
        child_session_id: &str,
        turn_id: u64,
        ordinal: u32,
        identity: &InvocationIdentity,
    ) -> Result<ModelReservation> {
        let root_id = &root.id;
        if !principal_is_session_owner(tx, &root.root_session_id, actor)? {
            return Err(Error::Denied(
                "delegation model attempt belongs to another owner",
            ));
        }
        let linked_identity: Option<String> = db(tx
            .query_row(
                "SELECT s.invocation_identity_json
                 FROM subagent_sessions s
                 JOIN delegation_child_allocations a ON a.id=s.delegation_allocation_id
                 WHERE s.child_session_id=?1 AND s.delegation_root_id=?2
                   AND a.root_id=s.delegation_root_id AND a.child_session_id=s.child_session_id
                   AND s.state='running' AND a.state='running'",
                params![child_session_id, root_id],
                |r| r.get(0),
            )
            .optional())?;
        let Some(linked_identity) = linked_identity else {
            return Err(Error::Denied(
                "child is not a running member of this delegation root",
            ));
        };
        let linked_identity: InvocationIdentity = decode(&linked_identity)?;
        if linked_identity != *identity {
            return Err(Error::Denied(
                "delegation model attempt identity differs from the bound child",
            ));
        }
        let existing: Option<String> = db(tx
            .query_row(
                "SELECT invocation_identity_json FROM delegation_model_attempts
                 WHERE root_id=?1 AND child_session_id=?2 AND turn_id=?3 AND ordinal=?4",
                params![root_id, child_session_id, turn_id, ordinal],
                |r| r.get(0),
            )
            .optional())?;
        if let Some(stored) = existing {
            let stored: InvocationIdentity = decode(&stored)?;
            if stored != *identity {
                return Err(Error::Conflict("delegation attempt identity changed"));
            }
            if &identity.actor != actor {
                return Err(Error::Conflict(
                    "participant child attempt already reserved; do not replay",
                ));
            }
            return Ok(ModelReservation::Existing);
        }
        if root.state != "active" || now() >= root.deadline_at {
            db(tx.execute(
                "UPDATE delegation_roots SET state='exhausted',updated_at=?1
                 WHERE id=?2 AND state='active'",
                params![now(), root_id],
            ))?;
            return Ok(ModelReservation::Expired);
        }
        if root.model_attempts_started >= root.limits.max_model_attempts {
            return Err(Error::Limit("delegation model-attempt limit reached"));
        }
        if &identity.actor != actor {
            crate::journal::require_participant_child_attempt_in(
                tx,
                crate::agent_owner::AgentKey::new(&root.root_session_id, &root.root_branch_id),
                child_session_id,
                turn_id,
                ordinal,
                identity,
            )?;
        }
        let at = now();
        db(tx.execute(
            "INSERT INTO delegation_model_attempts(
                root_id,child_session_id,turn_id,ordinal,invocation_identity_json,state,started_at
             ) VALUES(?1,?2,?3,?4,?5,'started',?6)",
            params![
                root_id,
                child_session_id,
                turn_id,
                ordinal,
                json(identity)?,
                at
            ],
        ))?;
        let changed = db(tx.execute(
            "UPDATE delegation_roots
             SET model_attempts_started=model_attempts_started+1,updated_at=?1
             WHERE id=?2 AND model_attempts_started<max_model_attempts",
            params![at, root_id],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict(
                "delegation model-attempt reservation raced its limit",
            ));
        }
        Ok(ModelReservation::Fresh)
    }

    pub(crate) fn start_delegation_model_in(
        tx: &rusqlite::Connection,
        owner: &PrincipalId,
        root_id: &str,
        child: crate::agent_owner::AgentKey<'_>,
        turn_id: u64,
        ordinal: u32,
        identity: &InvocationIdentity,
    ) -> Result<ModelReservation> {
        let (_, root, allocation) = Self::running_delegation_in(tx, owner, child.session)?;
        let parent = crate::agent_owner::AgentKey::new(
            &allocation.parent_session_id,
            &allocation.parent_branch_id,
        );
        if root.id != root_id
            || crate::agent_owner::delegated_child_branch(tx, child.session, parent)?
                != child.branch
        {
            return Err(Error::Denied(
                "model dispatch is outside its delegated child allocation",
            ));
        }
        let reservation = Self::reserve_delegation_model_attempt_in(
            tx,
            owner,
            &root,
            child.session,
            turn_id,
            ordinal,
            identity,
        )?;
        match reservation {
            ModelReservation::Existing => {
                return Err(Error::Conflict(
                    "delegation model attempt already reserved; do not replay",
                ))
            }
            ModelReservation::Expired => return Ok(reservation),
            ModelReservation::Fresh => {
                Self::consume_delegation_continuation_in(tx, owner, &allocation, turn_id)?;
            }
        }
        Ok(reservation)
    }

    pub fn mark_delegation_model_attempt_unknown(
        &self,
        actor: &PrincipalId,
        root_id: &str,
        child_session_id: &str,
        turn_id: u64,
        ordinal: u32,
        reason: &str,
    ) -> Result<()> {
        let reason = bounded_execution_error(Some(reason))?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let root = delegation_root_row(&tx, root_id)?;
        if !principal_is_session_owner(&tx, &root.root_session_id, actor)? {
            return Err(Error::Denied(
                "delegation model attempt belongs to another owner",
            ));
        }
        let changed = db(tx.execute(
            "UPDATE delegation_model_attempts
             SET state='unknown',outcome=?1,finished_at=?2
             WHERE root_id=?3 AND child_session_id=?4 AND turn_id=?5 AND ordinal=?6
               AND state='started'",
            params![reason, now(), root_id, child_session_id, turn_id, ordinal],
        ))?;
        if changed != 1 {
            let state: Option<String> = db(tx
                .query_row(
                    "SELECT state FROM delegation_model_attempts
                     WHERE root_id=?1 AND child_session_id=?2 AND turn_id=?3 AND ordinal=?4",
                    params![root_id, child_session_id, turn_id, ordinal],
                    |r| r.get(0),
                )
                .optional())?;
            if state.as_deref() != Some("unknown") {
                return Err(Error::Conflict(
                    "delegation model attempt is not markable unknown",
                ));
            }
        }
        db(tx.commit())?;
        Ok(())
    }

    pub fn finish_delegation_model_attempt(
        &self,
        actor: &PrincipalId,
        root_id: &str,
        child_session_id: &str,
        turn_id: u64,
        record: &InvocationRecord,
    ) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let root = delegation_root_row(&tx, root_id)?;
        if !principal_is_session_owner(&tx, &root.root_session_id, actor)? {
            return Err(Error::Denied(
                "delegation model attempt belongs to another owner",
            ));
        }
        let row: Option<(String, String)> = db(tx
            .query_row(
                "SELECT state,invocation_identity_json FROM delegation_model_attempts
                 WHERE root_id=?1 AND child_session_id=?2 AND turn_id=?3 AND ordinal=?4",
                params![root_id, child_session_id, turn_id, record.ordinal],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional())?;
        let Some((state, identity_json)) = row else {
            return Err(Error::Conflict("delegation model attempt was not reserved"));
        };
        let stored: InvocationIdentity = decode(&identity_json)?;
        if stored != record.identity {
            return Err(Error::Conflict("delegation model attempt identity changed"));
        }
        if state == "finished" {
            return Ok(());
        }
        if state != "started" {
            return Err(Error::Conflict(
                "delegation model attempt is not settleable",
            ));
        }
        let usage = record.meta.as_ref().map(|meta| &meta.usage);
        let input = usage.and_then(|usage| usage.input_tokens);
        let output = usage.and_then(|usage| usage.output_tokens);
        let complete = input.is_some() && output.is_some();
        let at = now();
        db(tx.execute(
            "UPDATE delegation_model_attempts
             SET state='finished',outcome=?1,input_tokens=?2,output_tokens=?3,
                 usage_complete=?4,finished_at=?5
             WHERE root_id=?6 AND child_session_id=?7 AND turn_id=?8 AND ordinal=?9 AND state='started'",
            params![
                record.outcome,
                input,
                output,
                i64::from(complete),
                at,
                root_id,
                child_session_id,
                turn_id,
                record.ordinal,
            ],
        ))?;
        db(tx.execute(
            "UPDATE delegation_roots
             SET model_attempts_finished=model_attempts_finished+1,
                 input_tokens_known=input_tokens_known+?1,
                 output_tokens_known=output_tokens_known+?2,
                 calls_without_complete_usage=calls_without_complete_usage+?3,
                 updated_at=?4
             WHERE id=?5",
            params![
                input.unwrap_or(0),
                output.unwrap_or(0),
                i64::from(!complete),
                at,
                root_id
            ],
        ))?;
        db(tx.commit())?;
        Ok(())
    }

    /// Pin the original ambient parent before Git discovery through creation.
    /// Planning and child publication recheck admission; this is not a writer lease.
    pub fn hold_subagent_parent_layout(
        &self,
        actor: &PrincipalId,
        parent: &aw_agent_core::AgentExecutionBinding,
        turn: u64,
        tool_root: &Path,
    ) -> Result<crate::SandboxLayoutUse> {
        let key = crate::agent_owner::AgentKey::new(parent.session_id(), parent.branch_id());
        self.hold_ambient_sandbox_layout(key, tool_root, |tx| {
            if crate::agent_owner::canonical_ref(tx, key)? != parent.canonical_ref() {
                return Err(Error::Denied("managed worktree parent Agent changed"));
            }
            require_active_parent_turn(tx, actor, key.session, key.branch, turn).map(drop)
        })
        .map(|(pin, ())| pin)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn plan_subagent_execution_binding(
        &self,
        actor: &PrincipalId,
        binding_id: &str,
        parent_session: &str,
        parent_branch: &str,
        parent_turn_id: u64,
        delegation_root_id: &str,
        delegation_allocation_id: &str,
        tool_mode: &str,
        parent_repo_root: &Path,
        execution_root: &Path,
        base_revision: &str,
    ) -> Result<SubagentExecutionBindingInfo> {
        label(binding_id, 160)?;
        if !matches!(tool_mode, "read-only" | "rw" | "workspace") {
            return Err(Error::Denied(
                "Phase 42 managed children allow only read-only or workspace file tools",
            ));
        }
        validate_revision(base_revision)?;
        let parent_repo_bytes = path_bytes(parent_repo_root)?;
        let execution_bytes = path_bytes(execution_root)?;
        if parent_repo_root.starts_with(execution_root)
            || execution_root.starts_with(parent_repo_root)
        {
            return Err(Error::Denied(
                "managed child worktree must be outside the parent repository root",
            ));
        }

        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (parent, branch) =
            require_active_parent_turn(&tx, actor, parent_session, parent_branch, parent_turn_id)?;
        let parent_agent = crate::agent_owner::AgentKey::new(parent_session, &branch.id);
        crate::sandbox_owner::layout_use::require_ambient_admission_in(&tx, parent_agent)?;
        reserved_child_in(
            &tx,
            parent_agent,
            parent_turn_id,
            delegation_root_id,
            delegation_allocation_id,
            None,
        )?;
        managed_relative(&parent.binding.working_directory, parent_repo_root)?;
        managed_relative(&parent.binding.tool_root, parent_repo_root)?;
        require_worktree_change_in(&tx, execution_root, None)?;
        let user = ensure_user_for_principal(&tx, actor)?;
        let created = now();
        db(tx.execute(
            "INSERT INTO subagent_execution_bindings(
                id,parent_session_id,parent_branch_id,parent_turn_id,created_by_user_id,
                kind,tool_mode,parent_repo_root,execution_root,base_revision,state,created_at,
                delegation_root_id,delegation_allocation_id
             ) VALUES(?1,?2,?3,?4,?5,'managed_worktree',?6,?7,?8,?9,'planned',?10,?11,?12)",
            params![
                binding_id,
                parent_session,
                branch.id,
                parent_turn_id,
                user,
                tool_mode,
                parent_repo_bytes,
                execution_bytes,
                base_revision,
                created,
                delegation_root_id,
                delegation_allocation_id,
            ],
        ))?;
        let linked = db(tx.execute(
            "UPDATE delegation_child_allocations SET execution_binding_id=?1
             WHERE id=?2 AND root_id=?3 AND state='reserved' AND execution_binding_id IS NULL",
            params![binding_id, delegation_allocation_id, delegation_root_id],
        ))?;
        if linked != 1 {
            return Err(Error::Conflict(
                "delegation allocation could not be linked to managed worktree intent",
            ));
        }
        let txid = durability::tx_id()?;
        durability::commit_event(
            &tx,
            &txid,
            "subagent.execution_planned",
            "subagent_execution_binding",
            binding_id,
            Some(actor),
            serde_json::json!({
                "parent_session_id": parent_session,
                "parent_branch_id": branch.id,
                "parent_turn_id": parent_turn_id,
                "kind": "managed_worktree",
                "tool_mode": tool_mode,
                "base_revision": base_revision,
                "delegation_root_id": delegation_root_id,
                "delegation_allocation_id": delegation_allocation_id,
            }),
        )?;
        db(tx.commit())?;
        execution_row(&c, binding_id)
    }

    pub fn mark_subagent_execution_ready(
        &self,
        actor: &PrincipalId,
        binding_id: &str,
    ) -> Result<SubagentExecutionBindingInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let info = execution_row(&tx, binding_id)?;
        if !principal_is_session_owner(&tx, &info.parent_session_id, actor)? {
            return Err(Error::Denied(
                "subagent execution binding belongs to another owner",
            ));
        }
        let changed = db(tx.execute(
            "UPDATE subagent_execution_bindings SET state='ready',ready_at=?1,error=NULL
             WHERE id=?2 AND state='planned'",
            params![now(), binding_id],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict("subagent execution binding is not planned"));
        }
        db(tx.commit())?;
        execution_row(&c, binding_id)
    }

    pub fn mark_subagent_execution_unknown(
        &self,
        actor: &PrincipalId,
        binding_id: &str,
        error: &str,
    ) -> Result<SubagentExecutionBindingInfo> {
        let error = bounded_execution_error(Some(error))?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let info = execution_row(&tx, binding_id)?;
        if !principal_is_session_owner(&tx, &info.parent_session_id, actor)? {
            return Err(Error::Denied(
                "subagent execution binding belongs to another owner",
            ));
        }
        let changed = db(tx.execute(
            "UPDATE subagent_execution_bindings SET state='unknown',error=?1
             WHERE id=?2 AND state IN ('planned','ready','cleanup_planned')",
            params![error, binding_id],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict(
                "subagent execution binding cannot become unknown from its current state",
            ));
        }
        db(tx.commit())?;
        execution_row(&c, binding_id)
    }

    pub fn subagent_execution_binding(
        &self,
        actor: &PrincipalId,
        binding_id: &str,
    ) -> Result<SubagentExecutionBindingInfo> {
        let c = self.connection()?;
        let info = execution_row(&c, binding_id)?;
        authorize(&c, &info.parent_session_id, actor, false)?;
        Ok(info)
    }

    pub fn subagent_execution_binding_for_subagent(
        &self,
        actor: &PrincipalId,
        subagent_id: &str,
    ) -> Result<Option<SubagentExecutionBindingInfo>> {
        let c = self.connection()?;
        let relation = row(&c, subagent_id)?;
        authorize(&c, &relation.parent_session_id, actor, false)?;
        let binding_id: Option<String> = db(c
            .query_row(
                "SELECT id FROM subagent_execution_bindings WHERE child_session_id=?1",
                [&relation.child_session_id],
                |r| r.get(0),
            )
            .optional())?;
        binding_id.map(|id| execution_row(&c, &id)).transpose()
    }

    pub fn subagent_execution_binding_for_child_session(
        &self,
        actor: &PrincipalId,
        child_session_id: &str,
    ) -> Result<Option<SubagentExecutionBindingInfo>> {
        let c = self.connection()?;
        authorize(&c, child_session_id, actor, false)?;
        let binding_id: Option<String> = db(c
            .query_row(
                "SELECT id FROM subagent_execution_bindings WHERE child_session_id=?1",
                [child_session_id],
                |r| r.get(0),
            )
            .optional())?;
        binding_id.map(|id| execution_row(&c, &id)).transpose()
    }

    pub fn visible_subagent_execution_bindings(
        &self,
        actor: &PrincipalId,
    ) -> Result<Vec<SubagentExecutionBindingInfo>> {
        let c = self.connection()?;
        let actor_user = crate::user_for_principal(&c, actor)?;
        let mut query = db(c.prepare(
            "SELECT DISTINCT e.id
             FROM subagent_execution_bindings e
             JOIN sessions s ON s.id=e.parent_session_id
             LEFT JOIN members m ON m.session_id=s.id
             WHERE (m.principal_user_id IS NULL AND m.principal=?1)
                OR (?2 IS NOT NULL AND (s.owner_user_id=?2 OR m.principal_user_id=?2))
             ORDER BY e.created_at,e.id LIMIT 512",
        ))?;
        let ids = db(query.query_map(params![actor.as_str(), actor_user], |r| {
            r.get::<_, String>(0)
        }))?;
        let ids = db(ids.collect::<rusqlite::Result<Vec<_>>>())?;
        ids.iter().map(|id| execution_row(&c, id)).collect()
    }

    pub fn begin_subagent_execution_cleanup(
        &self,
        actor: &PrincipalId,
        target_id: &str,
    ) -> Result<SubagentExecutionBindingInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let direct_binding: Option<String> = db(tx
            .query_row(
                "SELECT id FROM subagent_execution_bindings WHERE id=?1",
                [target_id],
                |r| r.get(0),
            )
            .optional())?;
        let binding_id = if let Some(binding_id) = direct_binding {
            binding_id
        } else {
            let relation = row(&tx, target_id)?;
            if matches!(relation.state.as_str(), "admitted" | "running") {
                return Err(Error::Conflict("cannot clean a running subagent worktree"));
            }
            db(tx
                .query_row(
                    "SELECT id FROM subagent_execution_bindings WHERE child_session_id=?1",
                    [&relation.child_session_id],
                    |r| r.get(0),
                )
                .optional())?
            .ok_or(Error::Denied("subagent has no managed execution binding"))?
        };
        let info = execution_row(&tx, &binding_id)?;
        if !principal_is_session_owner(&tx, &info.parent_session_id, actor)? {
            return Err(Error::Denied(
                "only the parent Session owner can clean subagent worktrees",
            ));
        }
        if let Some(child_session) = info.child_session_id.as_deref() {
            // Recursive checkouts are siblings on disk, but their cleanup
            // still discovers Git through this direct parent's checkout.
            let needed: bool = db(tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM subagent_sessions
                  WHERE child_session_id=?1 AND state IN ('admitted','running'))
                 OR EXISTS(SELECT 1 FROM agent_state_current
                  WHERE session_id=?1 AND lifecycle<>'closed')
                 OR EXISTS(SELECT 1 FROM subagent_execution_bindings
                  WHERE parent_session_id=?1 AND state<>'removed')",
                [child_session],
                |r| r.get(0),
            ))?;
            if needed {
                return Err(Error::Conflict(
                    "managed worktree still needed by a live Agent or descendant checkout",
                ));
            }
        }
        require_worktree_change_in(&tx, &info.execution_root, Some(&info))?;
        let changed = db(tx.execute(
            "UPDATE subagent_execution_bindings
             SET state='cleanup_planned',cleanup_started_at=?1,error=NULL
             WHERE id=?2 AND state IN ('ready','bound')",
            params![now(), binding_id],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict(
                "subagent execution binding is not cleanable",
            ));
        }
        let txid = durability::tx_id()?;
        durability::commit_event(
            &tx,
            &txid,
            "subagent.execution_cleanup_planned",
            "subagent_execution_binding",
            &binding_id,
            Some(actor),
            serde_json::json!({"target_id":target_id}),
        )?;
        db(tx.commit())?;
        execution_row(&c, &binding_id)
    }

    pub fn cancel_subagent_execution_cleanup(
        &self,
        actor: &PrincipalId,
        binding_id: &str,
    ) -> Result<SubagentExecutionBindingInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let info = execution_row(&tx, binding_id)?;
        if !principal_is_session_owner(&tx, &info.parent_session_id, actor)? {
            return Err(Error::Denied(
                "subagent execution binding belongs to another owner",
            ));
        }
        let next_state = if info.child_session_id.is_some() {
            "bound"
        } else {
            "ready"
        };
        let changed = db(tx.execute(
            "UPDATE subagent_execution_bindings
             SET state=?1,cleanup_started_at=NULL,error=NULL
             WHERE id=?2 AND state='cleanup_planned'",
            params![next_state, binding_id],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict("subagent cleanup intent is not active"));
        }
        db(tx.commit())?;
        execution_row(&c, binding_id)
    }

    pub fn finish_subagent_execution_cleanup(
        &self,
        actor: &PrincipalId,
        binding_id: &str,
    ) -> Result<SubagentExecutionBindingInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let info = execution_row(&tx, binding_id)?;
        if !principal_is_session_owner(&tx, &info.parent_session_id, actor)? {
            return Err(Error::Denied(
                "subagent execution binding belongs to another owner",
            ));
        }
        let changed = db(tx.execute(
            "UPDATE subagent_execution_bindings
             SET state='removed',removed_at=?1,error=NULL
             WHERE id=?2 AND state='cleanup_planned'",
            params![now(), binding_id],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict("subagent cleanup intent is not active"));
        }
        let txid = durability::tx_id()?;
        durability::commit_event(
            &tx,
            &txid,
            "subagent.execution_removed",
            "subagent_execution_binding",
            binding_id,
            Some(actor),
            serde_json::json!({}),
        )?;
        db(tx.commit())?;
        execution_row(&c, binding_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_subagent_session(
        &self,
        actor: &PrincipalId,
        parent_session: &str,
        parent_branch: &str,
        parent_turn_id: u64,
        title: &str,
        task_sha256: &str,
        identity: &InvocationIdentity,
        delegation_root_id: &str,
        delegation_allocation_id: &str,
        depth: u8,
        tool_mode: &str,
        execution_binding_id: Option<&str>,
        mode: SubagentMode,
    ) -> Result<(SubagentInfo, SessionInfo, crate::BranchInfo)> {
        self.create_subagent_session_inner(
            actor,
            parent_session,
            parent_branch,
            parent_turn_id,
            title,
            task_sha256,
            identity,
            delegation_root_id,
            delegation_allocation_id,
            depth,
            tool_mode,
            execution_binding_id,
            mode,
            ChildIdentityAuthority::Owner,
            None,
            DelegatedAgentSelection::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_participant_policy_delegate_session(
        &self,
        owner: &PrincipalId,
        parent_session: &str,
        parent_branch: &str,
        parent_turn_id: u64,
        title: &str,
        task_sha256: &str,
        identity: &InvocationIdentity,
        delegation_root_id: &str,
        delegation_allocation_id: &str,
        depth: u8,
        tool_mode: &str,
        execution_binding_id: Option<&str>,
        mode: SubagentMode,
    ) -> Result<(SubagentInfo, SessionInfo, crate::BranchInfo)> {
        self.create_subagent_session_inner(
            owner,
            parent_session,
            parent_branch,
            parent_turn_id,
            title,
            task_sha256,
            identity,
            delegation_root_id,
            delegation_allocation_id,
            depth,
            tool_mode,
            execution_binding_id,
            mode,
            ChildIdentityAuthority::ParticipantSubmit,
            None,
            DelegatedAgentSelection::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_agent_job_session<'a>(
        &self,
        actor: &PrincipalId,
        parent_session: &str,
        parent_branch: &str,
        parent_turn_id: u64,
        title: &str,
        task_sha256: &str,
        identity: &InvocationIdentity,
        delegation_root_id: &str,
        delegation_allocation_id: &str,
        depth: u8,
        tool_mode: &str,
        execution_binding_id: Option<&str>,
        mode: SubagentMode,
        constructor_call_id: &str,
        constructor_fingerprint: &str,
        selection: impl Into<DelegatedAgentSelection<'a>>,
    ) -> Result<(SubagentInfo, SessionInfo, crate::BranchInfo)> {
        if constructor_call_id.is_empty()
            || constructor_call_id.len() > 256
            || constructor_call_id.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid Agent constructor call identity"));
        }
        validate_sha256(constructor_fingerprint)?;
        self.create_subagent_session_inner(
            actor,
            parent_session,
            parent_branch,
            parent_turn_id,
            title,
            task_sha256,
            identity,
            delegation_root_id,
            delegation_allocation_id,
            depth,
            tool_mode,
            execution_binding_id,
            mode,
            ChildIdentityAuthority::Owner,
            Some((constructor_call_id, constructor_fingerprint)),
            selection.into(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn create_subagent_session_inner(
        &self,
        actor: &PrincipalId,
        parent_session: &str,
        parent_branch: &str,
        parent_turn_id: u64,
        title: &str,
        task_sha256: &str,
        identity: &InvocationIdentity,
        delegation_root_id: &str,
        delegation_allocation_id: &str,
        depth: u8,
        tool_mode: &str,
        execution_binding_id: Option<&str>,
        mode: SubagentMode,
        identity_authority: ChildIdentityAuthority,
        constructor_replay: Option<(&str, &str)>,
        selection: DelegatedAgentSelection<'_>,
    ) -> Result<(SubagentInfo, SessionInfo, crate::BranchInfo)> {
        label(title, 160)?;
        validate_sha256(task_sha256)?;
        validate_tool_mode(tool_mode)?;
        if (selection.history_from.is_some() || selection.harness_revision.is_some())
            && (identity_authority != ChildIdentityAuthority::Owner || constructor_replay.is_none())
        {
            return Err(Error::Denied(
                "history and harness selection require the durable Agent constructor",
            ));
        }
        if matches!(tool_mode, "trusted" | "full") {
            return Err(Error::Denied(
                "Phase 42 does not grant trusted shell tools to child Agents",
            ));
        }
        if parent_turn_id == 0 {
            return Err(Error::Denied(
                "subagent admission requires a current parent turn",
            ));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (parent, branch) =
            require_active_parent_turn(&tx, actor, parent_session, parent_branch, parent_turn_id)?;
        match identity_authority {
            ChildIdentityAuthority::Owner => {
                if identity.actor != *actor {
                    return Err(Error::Denied(
                        "subagent admission must use the exact current owner identity",
                    ));
                }
            }
            ChildIdentityAuthority::ParticipantSubmit => {
                if identity.actor == *actor || depth != 1 || constructor_replay.is_some() {
                    return Err(Error::Denied(
                        "participant policy delegation must be a top-level non-owner transient child",
                    ));
                }
                let participation = session_participation::authorize_in(
                    &tx,
                    &identity.actor,
                    parent_session,
                    SessionParticipationAction::Submit,
                )?;
                if participation.owner {
                    return Err(Error::Denied(
                        "participant policy delegation unexpectedly resolved as owner",
                    ));
                }
            }
        }
        if let Some((call_id, fingerprint)) = constructor_replay {
            if let Some((_, existing)) =
                constructor_receipt_in(&tx, parent_session, &branch.id, parent_turn_id, call_id)?
            {
                if existing != fingerprint {
                    return Err(Error::Denied(
                        "Agent constructor call identity was reused with changed semantics",
                    ));
                }
                return Err(Error::Conflict(
                    "Agent constructor replay was already committed",
                ));
            }
        }
        let parent_agent = crate::agent_owner::AgentKey::new(parent_session, &branch.id);
        let (root, allocation) = reserved_child_in(
            &tx,
            parent_agent,
            parent_turn_id,
            delegation_root_id,
            delegation_allocation_id,
            execution_binding_id,
        )?;
        if identity_authority == ChildIdentityAuthority::ParticipantSubmit
            && root.child_routing_revision_id.is_some()
        {
            return Err(Error::Denied(
                "participant policy delegation cannot change provider identity through child routing",
            ));
        }
        if allocation.depth != depth {
            return Err(Error::Conflict("child depth differs from its reservation"));
        }
        if depth == 1 {
            if allocation.parent_allocation_id.is_some()
                || root.root_session_id != parent_session
                || root.root_branch_id != branch.id
                || root.root_turn_id != parent_turn_id
            {
                return Err(Error::Conflict(
                    "root child allocation does not match the root parent turn",
                ));
            }
        } else {
            let parent_allocation_id =
                allocation
                    .parent_allocation_id
                    .as_deref()
                    .ok_or(Error::Conflict(
                        "recursive child allocation is missing parent lineage",
                    ))?;
            let parent_allocation = delegation_allocation_row(&tx, parent_allocation_id)?;
            if parent_allocation.root_id != delegation_root_id
                || parent_allocation.child_session_id.as_deref() != Some(parent_session)
                || parent_allocation.state != "running"
                || parent_allocation.depth.saturating_add(1) != depth
            {
                return Err(Error::Denied(
                    "recursive child direct-parent allocation is not running in the same root",
                ));
            }
            let parent_relation: Option<(String, String, u8)> = db(tx
                .query_row(
                    "SELECT invocation_identity_json,state,recursive_depth
                     FROM subagent_sessions
                     WHERE child_session_id=?1 AND delegation_root_id=?2
                       AND delegation_allocation_id=?3",
                    params![parent_session, delegation_root_id, parent_allocation_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional())?;
            let Some((stored_identity_json, parent_state, parent_depth)) = parent_relation else {
                return Err(Error::Denied(
                    "recursive child direct-parent relation is unavailable",
                ));
            };
            let stored_identity: InvocationIdentity = decode(&stored_identity_json)?;
            if parent_state != "running" || parent_depth + 1 != depth {
                return Err(Error::Denied(
                    "recursive child direct-parent relation is not running at the expected depth",
                ));
            }
            if root.child_routing_revision_id.is_none() && stored_identity != *identity {
                return Err(Error::Denied(
                    "inherit-mode recursive child cannot change direct-parent account/model authority",
                ));
            }
        }
        if root.child_routing_revision_id.is_some() {
            let selected = allocation
                .selected_identity
                .as_ref()
                .ok_or(Error::Conflict(
                    "routed child allocation has no selected working identity",
                ))?;
            if selected != identity
                || allocation.routing_operation_id.is_none()
                || allocation.routing_target_id.is_none()
                || !matches!(
                    allocation.routing_selection_source.as_deref(),
                    Some("fixed" | "affinity" | "classifier")
                )
            {
                return Err(Error::Denied(
                    "child Session identity differs from its consumed routing selection",
                ));
            }
        } else {
            if allocation.routing_operation_id.is_some()
                || allocation.routing_target_id.is_some()
                || allocation.selected_identity.is_some()
                || allocation.routing_selection_source.is_some()
            {
                return Err(Error::Conflict(
                    "inherit-mode child allocation unexpectedly contains routing selection",
                ));
            }
            if depth == 1 {
                let active_run = branch.active_run.as_deref().ok_or(Error::Conflict(
                    "inherit-mode child requires the active root parent run",
                ))?;
                let parent_identity_json: String = db(tx.query_row(
                    "SELECT identity_json FROM runs WHERE id=?1 AND status='running'",
                    [active_run],
                    |r| r.get(0),
                ))?;
                let parent_identity: InvocationIdentity = decode(&parent_identity_json)?;
                if identity_authority == ChildIdentityAuthority::Owner
                    && parent_identity != *identity
                {
                    return Err(Error::Denied(
                        "inherit-mode child must keep the exact root parent account/model identity",
                    ));
                }
            }
            let changed = db(tx.execute(
                "UPDATE delegation_child_allocations
                 SET routing_selection_source='inherit',selected_identity_json=?1,routing_bound_at=?2
                 WHERE id=?3 AND state='reserved' AND selected_identity_json IS NULL",
                params![json(identity)?, now(), delegation_allocation_id],
            ))?;
            if changed != 1 {
                return Err(Error::Conflict(
                    "inherit-mode child identity was bound concurrently",
                ));
            }
        }
        let child_destination_fingerprint = if let Some(revision_id) =
            root.child_routing_revision_id.as_deref()
        {
            #[cfg(feature = "routing")]
            {
                let target_id = allocation
                    .routing_target_id
                    .as_deref()
                    .ok_or(Error::Conflict(
                        "routed child allocation has no selected target",
                    ))?;
                crate::routing::routing_target_destination_fingerprint(&tx, revision_id, target_id)?
            }
            #[cfg(not(feature = "routing"))]
            {
                let _ = revision_id;
                return Err(Error::Denied(
                    "this build cannot materialize a routed child Session",
                ));
            }
        } else {
            parent.binding.destination_fingerprint.clone()
        };
        let user = ensure_user_for_principal(&tx, actor)?;
        let target = resources::session_target_in(&tx, parent_session)?;
        let (binding, worktree) = if tool_mode == "off" {
            if execution_binding_id.is_some() {
                return Err(Error::Denied(
                    "model-only child cannot consume a managed execution binding",
                ));
            }
            (
                SessionBinding {
                    profile_hint: identity.account_id.clone(),
                    model_hint: identity.model.clone(),
                    destination_fingerprint: child_destination_fingerprint.clone(),
                    ..parent.binding.clone()
                },
                None,
            )
        } else {
            crate::sandbox_owner::layout_use::require_ambient_admission_in(&tx, parent_agent)?;
            let binding_id = execution_binding_id.ok_or(Error::Denied(
                "tool-enabled child requires a ready managed execution binding",
            ))?;
            let execution = execution_row(&tx, binding_id)?;
            if execution.state != "ready"
                || execution.parent_session_id != parent_session
                || execution.parent_branch_id != branch.id
                || execution.parent_turn_id != parent_turn_id
                || execution.tool_mode != tool_mode
                || execution.child_session_id.is_some()
                || execution.delegation_root_id.as_deref() != Some(delegation_root_id)
                || execution.delegation_allocation_id.as_deref() != Some(delegation_allocation_id)
            {
                return Err(Error::Conflict(
                    "managed child execution binding does not match this exact parent turn",
                ));
            }
            // A ready intent can predate layout exclusion.
            require_worktree_change_in(&tx, &execution.execution_root, Some(&execution))?;
            let cwd_relative = managed_relative(
                &parent.binding.working_directory,
                &execution.parent_repo_root,
            )?;
            let tool_relative =
                managed_relative(&parent.binding.tool_root, &execution.parent_repo_root)?;
            (
                SessionBinding {
                    working_directory: execution.execution_root.join(cwd_relative),
                    tool_root: execution.execution_root.join(tool_relative),
                    profile_hint: identity.account_id.clone(),
                    model_hint: identity.model.clone(),
                    system_prompt: parent.binding.system_prompt.clone(),
                    destination_fingerprint: child_destination_fingerprint.clone(),
                },
                Some(ReadyWorktree(execution.id)),
            )
        };
        let harness = selection
            .harness_revision
            .map(|revision| {
                let scope = crate::harness::authorize_agent(&tx, actor, parent_agent)?;
                crate::harness::candidate_in(&tx, actor, &scope, revision.as_str())
            })
            .transpose()?;
        let (child, child_branch) = resources::create_in_workspace_with_ids_and_sandbox_tx(
            &tx,
            actor,
            title,
            &binding,
            &parent.workspace_id,
            Some(target),
            resources::AgentAllocation {
                ids: resources::mint_session_candidate_ids()?,
                harness,
                worktree,
            },
            None,
        )?;
        if let Some(history_source) = selection.history_from {
            crate::history_owner::attach_canonical_history_to_existing_agent_in(
                &tx,
                actor,
                history_source,
                &child.id,
                &child_branch.id,
                crate::AgentHistoryForkAccess::Inherit,
            )?;
        }
        let allocation_bound = db(tx.execute(
            "UPDATE delegation_child_allocations
             SET state='bound',child_session_id=?1,bound_at=?2
             WHERE id=?3 AND root_id=?4 AND state='reserved' AND child_session_id IS NULL",
            params![
                child.id,
                now(),
                delegation_allocation_id,
                delegation_root_id
            ],
        ))?;
        if allocation_bound != 1 {
            return Err(Error::Conflict(
                "delegation child allocation was consumed concurrently",
            ));
        }
        let subagent_id = id("sag")?;
        let created = now();
        db(tx.execute(
            "INSERT INTO subagent_sessions(
                id,parent_session_id,parent_branch_id,parent_head,parent_branch_revision,
                parent_turn_id,child_session_id,created_by_user_id,mode,state,task_sha256,
                invocation_identity_json,tool_mode,created_at,
                delegation_root_id,delegation_allocation_id,recursive_depth
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'admitted',?10,?11,?12,?13,?14,?15,?16)",
            params![
                subagent_id,
                parent_session,
                branch.id,
                branch.head,
                branch.revision,
                parent_turn_id,
                child.id,
                user,
                mode.as_str(),
                task_sha256,
                json(identity)?,
                tool_mode,
                created,
                delegation_root_id,
                delegation_allocation_id,
                depth,
            ],
        ))?;
        if let Some((call_id, fingerprint)) = constructor_replay {
            audit(
                &tx,
                parent_session,
                actor,
                AGENT_CONSTRUCTOR_ACTION,
                serde_json::json!({
                    "parent_branch_id": branch.id,
                    "parent_turn_id": parent_turn_id,
                    "call_id": call_id,
                    "fingerprint": fingerprint,
                    "subagent_id": subagent_id,
                    "child_session_id": child.id,
                }),
            )?;
        }
        let txid = durability::tx_id()?;
        durability::commit_event(
            &tx,
            &txid,
            "subagent.admitted",
            "subagent",
            &subagent_id,
            Some(actor),
            serde_json::json!({
                "parent_session_id": parent_session,
                "parent_branch_id": branch.id,
                "parent_turn_id": parent_turn_id,
                "child_session_id": child.id,
                "mode": mode.as_str(),
                "account_id": identity.account_id,
                "model": identity.model,
                "tool_mode": tool_mode,
                "execution_binding_id": execution_binding_id,
                "delegation_root_id": delegation_root_id,
                "delegation_allocation_id": delegation_allocation_id,
                "depth": depth,
            }),
        )?;
        let child_agent = crate::agent_owner::AgentKey::new(&child.id, &child_branch.id);
        if selection.harness_revision.is_some() {
            let canonical = crate::agent_owner::canonical_ref(&tx, child_agent)?;
            crate::harness::authorize_origin(&tx, actor, &canonical, true)?;
            crate::agent_owner::authorize_permission(
                &tx,
                actor,
                child_agent,
                crate::AgentPermission::Manage,
            )?;
        }
        crate::agent_owner::changed(&tx, parent_agent)?;
        crate::agent_owner::created(&tx, child_agent, Some(parent_agent))?;
        db(tx.commit())?;
        let info = row(&c, &subagent_id)?;
        Ok((info, child, child_branch))
    }

    pub fn agent_constructor_replay(
        &self,
        actor: &PrincipalId,
        parent_session: &str,
        parent_branch: &str,
        parent_turn_id: u64,
        call_id: &str,
    ) -> Result<Option<(SubagentInfo, String)>> {
        if parent_turn_id == 0
            || call_id.is_empty()
            || call_id.len() > 256
            || call_id.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid Agent constructor replay identity"));
        }
        let c = self.connection()?;
        authorize(&c, parent_session, actor, false)?;
        let branch = branch_in(&c, parent_session, parent_branch)?;
        crate::agent_owner::authorize_permission(
            &c,
            actor,
            crate::agent_owner::AgentKey::new(parent_session, &branch.id),
            crate::AgentPermission::View,
        )?;
        let found =
            constructor_receipt_in(&c, parent_session, &branch.id, parent_turn_id, call_id)?;
        let Some((subagent_id, fingerprint)) = found else {
            return Ok(None);
        };
        validate_sha256(&fingerprint)?;
        let info = row(&c, &subagent_id)?;
        if info.parent_session_id != parent_session
            || info.parent_branch_id != branch.id
            || info.parent_turn_id != parent_turn_id
            || info.identity.actor != *actor
        {
            return Err(Error::Storage(
                "Agent constructor replay mapping disagrees with child relation",
            ));
        }
        Ok(Some((info, fingerprint)))
    }

    /// Exact child binding and original budgeted Input of a durable model constructor.
    /// A moved branch head or a later Input leaves its first admission unchanged.
    pub fn agent_constructor_child(
        &self,
        actor: &PrincipalId,
        id: &str,
    ) -> Result<(
        aw_store_api::AgentBindingInfo,
        Option<crate::ActorInputFact>,
    )> {
        use crate::agent_owner;
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let relation = row(&tx, id)?;
        let parent =
            agent_owner::AgentKey::new(&relation.parent_session_id, &relation.parent_branch_id);
        agent_owner::authorize_permission(&tx, actor, parent, crate::AgentPermission::View)?;
        let session = &relation.child_session_id;
        let branch = agent_owner::delegated_child_branch(&tx, session, parent)?;
        let binding = crate::agent_binding_in(&tx, actor, session, &branch)?;
        if !principal_is_session_owner(&tx, session, actor)? {
            return Ok((binding, None));
        }
        let encoded = db(tx
            .query_row(
                "WITH initial AS (
                 SELECT json_extract(data_json,'$.admission.request_id') AS request_id,
                        json_extract(data_json,'$.admission.turn_id') AS turn
                 FROM audit WHERE session_id=?1 AND action=?3
                   AND json_extract(data_json,'$.admission.branch_id')=?2
                 ORDER BY seq LIMIT 1
             )
             SELECT a.data_json FROM initial i JOIN audit a ON a.session_id=?1 AND a.action=?3
               AND json_extract(a.data_json,'$.admission.request_id')=i.request_id
             WHERE EXISTS(
                 SELECT 1 FROM delegation_model_attempts d
                 JOIN runs r ON r.session_id=d.child_session_id AND r.turn_id=d.turn_id
                   AND r.branch_id=?2 AND r.identity_json=d.invocation_identity_json
                 JOIN invocation_receipts v ON v.run_id=r.id AND v.ordinal=d.ordinal
                   AND v.identity_json=d.invocation_identity_json
                 WHERE d.root_id=?4 AND d.child_session_id=?1 AND d.turn_id=i.turn
                   AND r.produced_from_head=json_extract(a.data_json,'$.admission.branch_head')
                   AND r.produced_from_revision=json_extract(a.data_json,'$.admission.branch_revision')
                   AND r.produced_from_writer_epoch=json_extract(a.data_json,'$.admission.writer_epoch')
             ) ORDER BY a.seq DESC LIMIT 1",
                params![
                    session,
                    branch,
                    crate::actor_admission::ACTION,
                    relation.delegation_root_id
                ],
                |row| row.get::<_, String>(0),
            )
            .optional())?;
        Ok((binding, encoded.as_deref().map(crate::decode).transpose()?))
    }

    /// Inspect a lost worker without opening the Agent, decrypting Inputs or
    /// acknowledging effects. Use `agent_turn_get` for any earlier exact Turn.
    pub fn inspect_interrupted_subagent(
        &self,
        actor: &PrincipalId,
        id: &str,
    ) -> Result<InterruptedSubagent> {
        use crate::{agent_owner, turn_observation};
        self.read_agent_snapshot(|tx| {
            let relation = row(tx, id)?;
            let session = &relation.child_session_id;
            if !principal_is_session_owner(tx, &relation.parent_session_id, actor)?
                || !principal_is_session_owner(tx, session, actor)?
            {
                return Err(Error::Denied("interrupted child requires its owner"));
            }
            if relation.state != "interrupted" {
                return Err(Error::Conflict("expected an interrupted delegation"));
            }
            let allocation = relation.allocation_in(tx)?;
            let branch = relation.lifecycle_branch(tx, None)?;
            let parent =
                agent_owner::AgentKey::new(&relation.parent_session_id, &relation.parent_branch_id);
            let origin = agent_owner::canonical_ref(tx, parent)?;
            let child = agent_owner::AgentKey::new(session, &branch);
            let agent_ref = agent_owner::canonical_ref(tx, child)?;
            let authority = turn_observation::authorize_read_in(tx, actor, &origin, &agent_ref)?;

            // InvocationFinished and the delegation charge settle separately.
            // Neither a final node nor an idle branch clears an uncertain charge.
            let mut query = db(tx.prepare(
                "SELECT a.turn_id,a.ordinal,i.state='received',a.state='finished'
                 FROM delegation_model_attempts a
                 LEFT JOIN runs r ON r.session_id=a.child_session_id AND r.branch_id=?3
                   AND r.turn_id=a.turn_id AND r.identity_json=a.invocation_identity_json
                 LEFT JOIN invocation_receipts i ON i.run_id=r.id AND i.ordinal=a.ordinal
                   AND i.identity_json=a.invocation_identity_json
                 WHERE a.root_id=?1 AND a.child_session_id=?2 ORDER BY a.turn_id,a.ordinal",
            ))?;
            let mut rows = db(query.query(params![allocation.root_id, session, branch]))?;
            let mut last = None;
            let mut unsettled_attempts = Vec::new();
            while let Some(row) = db(rows.next())? {
                let turn: u64 = db(row.get(0))?;
                let received: Option<bool> = db(row.get(2))?;
                // A standalone reservation cannot identify a Run by Turn number.
                last = received.map(|_| turn);
                if received != Some(true) || !db(row.get::<_, bool>(3))? {
                    unsettled_attempts.push((turn, db(row.get(1))?));
                }
            }
            let last_turn = match last {
                Some(turn) => {
                    turn_observation::turn_in(
                        tx,
                        actor,
                        &authority,
                        &format!("{agent_ref}/t:{turn}"),
                        turn,
                        crate::SnapshotContent::Full,
                    )?
                    .0
                }
                None => None,
            };
            let unsettled_input =
                crate::actor_admission::one_unsettled_in(tx, session, Some(&branch))?
                    .map(|f| (f.admission.request_id, f.admission.turn_id, f.state));
            let outstanding =
                crate::actor_queue::owner_queue_matching_in(tx, actor, session, |f| {
                    f.outstanding_on(session, &branch)
                })?
                .map(|f| crate::ActorQueueView::from(&f))
                .collect();
            Ok(InterruptedSubagent {
                agent_ref,
                root_id: allocation.root_id,
                allocation_id: allocation.id,
                last_turn,
                unsettled_attempts,
                unsettled_input,
                outstanding,
            })
        })
    }

    pub fn subagent(&self, actor: &PrincipalId, id: &str) -> Result<SubagentInfo> {
        let c = self.connection()?;
        let info = row(&c, id)?;
        authorize(&c, &info.parent_session_id, actor, false)?;
        Ok(info)
    }

    pub fn subagent_for_child_session(
        &self,
        actor: &PrincipalId,
        child_session: &str,
    ) -> Result<Option<SubagentInfo>> {
        let c = self.connection()?;
        Self::subagent_for_child_session_in(&c, actor, child_session)
    }

    /// Read the relation for an exact Agent. A history-only fork does not share it.
    pub fn subagent_for_child_branch(
        &self,
        actor: &PrincipalId,
        child_session: &str,
        child_branch: &str,
    ) -> Result<Option<SubagentInfo>> {
        use crate::agent_owner::{authorize_permission, AgentKey};
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        authorize_permission(
            &tx,
            actor,
            AgentKey::new(child_session, child_branch),
            crate::AgentPermission::View,
        )?;
        let relation = Self::subagent_for_child_session_in(&tx, actor, child_session)?;
        if let Some(info) = &relation {
            authorize_permission(
                &tx,
                actor,
                AgentKey::new(&info.parent_session_id, &info.parent_branch_id),
                crate::AgentPermission::View,
            )?;
            info.lifecycle_branch(&tx, Some(child_branch))?;
        }
        Ok(relation)
    }

    fn subagent_for_child_session_in(
        c: &rusqlite::Connection,
        actor: &PrincipalId,
        child_session: &str,
    ) -> Result<Option<SubagentInfo>> {
        let id: Option<String> = db(c
            .query_row(
                "SELECT id FROM subagent_sessions WHERE child_session_id=?1 LIMIT 1",
                [child_session],
                |row| row.get(0),
            )
            .optional())?;
        let Some(id) = id else {
            return Ok(None);
        };
        let info = row(c, &id)?;
        authorize(c, &info.parent_session_id, actor, false)?;
        Ok(Some(info))
    }

    /// Preflight only. Queue claim and model intent still check the original
    /// allocation under the writer; this read never installs a driver.
    pub fn live_delegation(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<SubagentInfo> {
        use crate::agent_owner::{authorize_permission, AgentKey};
        self.read_agent_snapshot(|tx| {
            let child = AgentKey::new(session, branch);
            authorize_permission(tx, actor, child, crate::AgentPermission::View)?;
            crate::agent_owner::require_open_admission(tx, child)?;
            let (relation, _, _) = Self::delegation_continuation_relation_in(tx, actor, child)?;
            let parent = AgentKey::new(&relation.parent_session_id, &relation.parent_branch_id);
            authorize_permission(tx, actor, parent, crate::AgentPermission::View)?;
            Ok(relation)
        })
    }

    fn delegation_continuation_relation_in(
        c: &rusqlite::Connection,
        actor: &PrincipalId,
        child: crate::agent_owner::AgentKey<'_>,
    ) -> Result<(
        SubagentInfo,
        DelegationRootInfo,
        DelegationChildAllocationInfo,
    )> {
        let (relation, root, allocation) = Self::running_delegation_in(c, actor, child.session)?;
        if root.state != "active"
            || root.model_attempts_started >= root.limits.max_model_attempts
            || now() >= root.deadline_at
        {
            return Err(Error::Limit("delegation continuation root is exhausted"));
        }
        relation.lifecycle_branch(c, Some(child.branch))?;
        Ok((relation, root, allocation))
    }

    fn running_delegation_in(
        c: &rusqlite::Connection,
        actor: &PrincipalId,
        child_session: &str,
    ) -> Result<(
        SubagentInfo,
        DelegationRootInfo,
        DelegationChildAllocationInfo,
    )> {
        let relation = Self::subagent_for_child_session_in(c, actor, child_session)?
            .ok_or(Error::Denied("missing live delegation"))?;
        if relation.state != "running" {
            return Err(Error::Conflict(
                "Agent continuation requires a running child relation",
            ));
        }
        let allocation = relation.allocation_in(c)?;
        let root = delegation_root_row(c, &allocation.root_id)?;
        if root.active_children == 0 {
            return Err(Error::Conflict("delegation has no active child slot"));
        }
        Ok((relation, root, allocation))
    }

    // Request IDs are parent-scoped; siblings still have distinct grants.
    fn continuation_state_in(
        tx: &rusqlite::Connection,
        allocation: &DelegationChildAllocationInfo,
        request_id: &str,
    ) -> Result<Option<String>> {
        let row = db(tx
            .query_row(
                "SELECT json_extract(data_json,'$.state'),
                    json_extract(data_json,'$.child_session_id')=?4 AND
                    json_extract(data_json,'$.allocation_id')=?5 AND
                    json_extract(data_json,'$.root_id')=?6
             FROM audit WHERE session_id=?1 AND action=?2
               AND json_extract(data_json,'$.request_id')=?3 ORDER BY seq DESC LIMIT 1",
                params![
                    allocation.parent_session_id,
                    CONTINUATION_ACTION,
                    request_id,
                    allocation.child_session_id,
                    allocation.id,
                    allocation.root_id
                ],
                |r| Ok((r.get(0)?, r.get::<_, bool>(1)?)),
            )
            .optional())?;
        match row {
            None => Ok(None),
            Some((state, true)) => Ok(Some(state)),
            Some((_, false)) => Err(Error::Conflict(
                "continuation belongs to another child allocation",
            )),
        }
    }

    pub(super) fn reserve_delegation_continuation_in(
        tx: &rusqlite::Transaction<'_>,
        actor: &PrincipalId,
        child: crate::agent_owner::AgentKey<'_>,
        request_id: &str,
    ) -> Result<()> {
        let (_, root, allocation) = Self::delegation_continuation_relation_in(tx, actor, child)?;

        let latest = Self::continuation_state_in(tx, &allocation, request_id)?;
        match latest.as_deref() {
            Some("reserved") => return Ok(()),
            Some(_) => {
                return Err(Error::Conflict(
                    "delegation continuation identity was already dispositioned",
                ))
            }
            None => {}
        }

        let outstanding: u32 = db(tx.query_row(
            "SELECT count(*)
             FROM audit a
             WHERE a.session_id=?1 AND a.action=?2
               AND json_extract(a.data_json,'$.state') IN ('reserved','claimed')
               AND a.seq=(
                 SELECT max(b.seq) FROM audit b
                 WHERE b.session_id=a.session_id AND b.action=a.action
                   AND json_extract(b.data_json,'$.request_id')=
                       json_extract(a.data_json,'$.request_id')
               )",
            params![allocation.parent_session_id, CONTINUATION_ACTION],
            |row| row.get(0),
        ))?;
        if root.model_attempts_started.saturating_add(outstanding) >= root.limits.max_model_attempts
        {
            return Err(Error::Limit(
                "delegation continuation budget has no reserved model-work capacity",
            ));
        }
        audit(
            tx,
            &allocation.parent_session_id,
            actor,
            CONTINUATION_ACTION,
            serde_json::json!({
                "request_id": request_id,
                "state": "reserved",
                "root_id": root.id,
                "allocation_id": allocation.id,
                "child_session_id": child.session,
            }),
        )
    }

    pub(super) fn claim_delegation_continuation_in(
        tx: &rusqlite::Transaction<'_>,
        actor: &PrincipalId,
        child: crate::agent_owner::AgentKey<'_>,
        request_id: &str,
        turn_id: u64,
    ) -> Result<()> {
        let (_, root, allocation) = Self::delegation_continuation_relation_in(tx, actor, child)?;
        if Self::continuation_state_in(tx, &allocation, request_id)?.as_deref() != Some("reserved")
        {
            return Err(Error::Conflict(
                "delegation continuation has no live reservation",
            ));
        }
        audit(
            tx,
            &allocation.parent_session_id,
            actor,
            CONTINUATION_ACTION,
            serde_json::json!({
                "request_id": request_id,
                "state": "claimed",
                "turn_id": turn_id,
                "root_id": root.id,
                "allocation_id": allocation.id,
                "child_session_id": child.session,
            }),
        )
    }

    fn consume_delegation_continuation_in(
        tx: &rusqlite::Connection,
        actor: &PrincipalId,
        allocation: &DelegationChildAllocationInfo,
        turn_id: u64,
    ) -> Result<bool> {
        let mut query = db(tx.prepare(
            "SELECT json_extract(a.data_json,'$.request_id'),
                    json_extract(a.data_json,'$.state')
             FROM audit a
             WHERE a.session_id=?1 AND a.action=?2
               AND json_extract(a.data_json,'$.turn_id')=?3
               AND json_extract(a.data_json,'$.child_session_id')=?4
               AND json_extract(a.data_json,'$.allocation_id')=?5
               AND json_extract(a.data_json,'$.root_id')=?6
               AND a.seq=(
                 SELECT max(b.seq) FROM audit b
                 WHERE b.session_id=a.session_id AND b.action=a.action
                   AND json_extract(b.data_json,'$.request_id')=
                       json_extract(a.data_json,'$.request_id')
               )
               AND json_extract(a.data_json,'$.state') IN ('claimed','consumed')
             ORDER BY a.seq LIMIT 2",
        ))?;
        let rows = db(query.query_map(
            params![
                allocation.parent_session_id,
                CONTINUATION_ACTION,
                turn_id,
                allocation.child_session_id,
                allocation.id,
                allocation.root_id
            ],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        ))?;
        let rows = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
        drop(query);
        if rows.is_empty() {
            return Ok(false);
        }
        if rows.len() != 1 {
            return Err(Error::Conflict(
                "multiple delegation continuations claim the same Agent Turn",
            ));
        }
        let (request_id, state) = &rows[0];
        if state == "consumed" {
            return Ok(true);
        }
        if state != "claimed" {
            return Err(Error::Conflict(
                "delegation continuation Turn is not claimable",
            ));
        }
        audit(
            tx,
            &allocation.parent_session_id,
            actor,
            CONTINUATION_ACTION,
            serde_json::json!({
                "request_id": request_id,
                "state": "consumed",
                "turn_id": turn_id,
                "root_id": allocation.root_id,
                "allocation_id": allocation.id,
                "child_session_id": allocation.child_session_id,
            }),
        )?;
        Ok(true)
    }

    // Called only while committing an owner-authorized Pending Queue discard.
    // Cleanup needs exact custody, not a still-running child or live budget.
    pub(super) fn release_discarded_continuation_in(
        tx: &rusqlite::Transaction<'_>,
        owner: &PrincipalId,
        child_session: &str,
        request_id: &str,
    ) -> Result<()> {
        let id: Option<String> = db(tx
            .query_row(
                "SELECT id FROM delegation_child_allocations WHERE child_session_id=?1",
                [child_session],
                |row| row.get(0),
            )
            .optional())?;
        let Some(id) = id else { return Ok(()) };
        let allocation = delegation_allocation_row(tx, &id)?;
        if Self::continuation_state_in(tx, &allocation, request_id)?.as_deref() != Some("reserved")
        {
            return Ok(());
        }
        audit(
            tx,
            &allocation.parent_session_id,
            owner,
            CONTINUATION_ACTION,
            serde_json::json!({
                "request_id": request_id,
                "state": "cancelled",
                "root_id": allocation.root_id,
                "allocation_id": allocation.id,
                "child_session_id": child_session,
            }),
        )
    }

    pub fn request_subagent_close(
        &self,
        actor: &PrincipalId,
        child_session: &str,
        child_branch: &str,
        request_id: &str,
    ) -> Result<()> {
        self.request_subagent_close_in(actor, child_session, child_branch, request_id, None, None)
            .map(|_| ())
    }

    /// Close from the direct parent's exact active Tool Turn. The Turn is
    /// provenance, not authority or a replacement for the request identity.
    pub fn request_subagent_close_for_turn(
        &self,
        actor: &PrincipalId,
        child_session: &str,
        child_branch: &str,
        request_id: &str,
        parent_turn: u64,
    ) -> Result<()> {
        self.admit_subagent_close_for_turn(
            actor,
            child_session,
            child_branch,
            request_id,
            parent_turn,
            None,
        )
        .map(|_| ())
    }

    /// True only for a new request. A recovered ToolCall cannot signal again.
    pub fn admit_subagent_close_for_turn(
        &self,
        actor: &PrincipalId,
        child_session: &str,
        child_branch: &str,
        request_id: &str,
        parent_turn: u64,
        expected_rev: Option<u64>,
    ) -> Result<bool> {
        self.request_subagent_close_in(
            actor,
            child_session,
            child_branch,
            request_id,
            Some(parent_turn),
            expected_rev,
        )
    }

    fn request_subagent_close_in(
        &self,
        actor: &PrincipalId,
        child_session: &str,
        child_branch: &str,
        request_id: &str,
        parent_turn: Option<u64>,
        expected_rev: Option<u64>,
    ) -> Result<bool> {
        if request_id.len() != 67
            || !request_id.starts_with("ac_")
            || !request_id[3..].bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(Error::Denied("invalid Agent close request identity"));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let id: String = db(tx.query_row(
            "SELECT id FROM subagent_sessions WHERE child_session_id=?1 LIMIT 1",
            [child_session],
            |row| row.get(0),
        ))?;
        let relation = row(&tx, &id)?;
        authorize(&tx, &relation.parent_session_id, actor, false)?;
        authorize(&tx, child_session, actor, false)?;
        if relation.identity.actor != *actor {
            return Err(Error::Denied("Agent close belongs to another actor"));
        }
        let selected = branch_in(&tx, child_session, child_branch)?;
        let branch = relation.lifecycle_branch(&tx, Some(&selected.id))?;
        let child = crate::agent_owner::AgentKey::new(child_session, &branch);
        let child_ref = crate::agent_owner::canonical_ref(&tx, child)?;
        let prior: Option<Option<u64>> = db(tx
            .query_row(
                "SELECT json_extract(data_json,'$.closing_parent_turn') FROM audit
             WHERE session_id=?1 AND action=?2 AND json_extract(data_json,'$.request_id')=?3",
                params![child_session, AGENT_CLOSE_ACTION, request_id],
                |row| row.get(0),
            )
            .optional())?;
        if let Some(turn) = prior {
            if turn != parent_turn {
                return Err(Error::Conflict(
                    "Agent close request changed its parent Turn",
                ));
            }
            return Ok(false);
        }
        if relation.state != "running" {
            return Err(Error::Conflict("Agent delegation is no longer running"));
        }
        let control = |c: &rusqlite::Connection| {
            crate::agent_owner::authorize_permission(
                c,
                actor,
                child,
                crate::AgentPermission::Control,
            )
        };
        let generation = control(&tx)?.access_generation;
        let writer =
            crate::workspace_writer::require_workspace_writer_for_session(&tx, child_session)?;
        if let Some(rev) = expected_rev {
            if rev != crate::agent_owner::revision(&tx, child)? {
                return Err(Error::Conflict("stale Agent revision"));
            }
        }
        let mut data = serde_json::json!({
            "request_id": request_id,
            "subagent_id": relation.id,
            "parent_session_id": relation.parent_session_id,
            "parent_branch_id": relation.parent_branch_id,
        });
        let mut security_metadata = None;
        let check_parent = |c: &rusqlite::Connection| -> Result<()> {
            if let Some(turn) = parent_turn {
                let session = &relation.parent_session_id;
                let branch = &relation.parent_branch_id;
                let active = branch_in(c, session, branch)?.active_run;
                let (_, epoch) = crate::turn_observation::running_turn_with_epoch_in(
                    c,
                    session,
                    branch,
                    active.as_deref(),
                )?
                .filter(|(current, _)| *current == turn)
                .ok_or(Error::Conflict(
                    "Agent close requires the active parent Turn",
                ))?;
                crate::workspace_writer::verify_writer_epoch_for_session(c, session, epoch)?;
            }
            Ok(())
        };
        check_parent(&tx)?;
        if let Some(turn) = parent_turn {
            security_metadata = Some(data.clone());
            data["closing_parent_turn"] = turn.into();
        }
        crate::audit_with_security_metadata(
            &tx,
            child_session,
            actor,
            AGENT_CLOSE_ACTION,
            data,
            security_metadata,
        )?;
        if crate::agent_owner::request_close(&tx, child, Some(actor))? {
            emit_lifecycle_in(&tx, &child_ref, child, Some(actor))?;
        }
        self.commit_and_wake(tx)?;
        // The durable request survives even if the live handoff now fails.
        let tx = db(c.transaction())?;
        check_parent(&tx)?;
        crate::workspace_writer::verify_writer_epoch_for_session(
            &tx,
            child_session,
            writer.writer_epoch,
        )?;
        if control(&tx)?.access_generation != generation {
            return Err(Error::Conflict(
                "Agent close Control changed during handoff",
            ));
        }
        Ok(true)
    }

    pub fn subagent_close_requested(
        &self,
        actor: &PrincipalId,
        child_session: &str,
    ) -> Result<bool> {
        let c = self.connection()?;
        authorize(&c, child_session, actor, false)?;
        db(c.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM audit WHERE session_id=?1 AND action=?2
            )",
            params![child_session, AGENT_CLOSE_ACTION],
            |row| row.get(0),
        ))
    }

    pub fn subagents_for_parent(
        &self,
        actor: &PrincipalId,
        parent_session: &str,
    ) -> Result<Vec<SubagentInfo>> {
        let c = self.connection()?;
        authorize(&c, parent_session, actor, false)?;
        let mut query = db(c.prepare(
            "SELECT id FROM subagent_sessions
             WHERE parent_session_id=?1 ORDER BY created_at,id LIMIT 64",
        ))?;
        let ids = db(query.query_map([parent_session], |r| r.get::<_, String>(0)))?;
        let ids = db(ids.collect::<rusqlite::Result<Vec<_>>>())?;
        ids.iter().map(|id| row(&c, id)).collect()
    }

    pub fn visible_subagents(&self, actor: &PrincipalId) -> Result<Vec<SubagentInfo>> {
        let c = self.connection()?;
        let actor_user = crate::user_for_principal(&c, actor)?;
        let mut query = db(c.prepare(
            "SELECT DISTINCT a.id
             FROM subagent_sessions a
             JOIN sessions s ON s.id=a.parent_session_id
             LEFT JOIN members m ON m.session_id=s.id
             WHERE (m.principal_user_id IS NULL AND m.principal=?1)
                OR (?2 IS NOT NULL AND (s.owner_user_id=?2 OR m.principal_user_id=?2))
             ORDER BY a.created_at,a.id LIMIT 512",
        ))?;
        let ids = db(query.query_map(params![actor.as_str(), actor_user], |r| {
            r.get::<_, String>(0)
        }))?;
        let ids = db(ids.collect::<rusqlite::Result<Vec<_>>>())?;
        ids.iter().map(|id| row(&c, id)).collect()
    }

    pub fn mark_subagent_running(&self, actor: &PrincipalId, id: &str) -> Result<SubagentInfo> {
        self.start_subagent(actor, id, None)
    }

    /// Owner opt-in for a first-level, one-shot self-paid policy child in one
    /// owning Domain. Grants child View + Submit only, in the start transaction.
    pub fn start_self_paid_policy_child(
        &self,
        owner: &PrincipalId,
        id: &str,
        domain: &str,
    ) -> Result<SubagentInfo> {
        self.start_subagent(owner, id, Some(domain))
    }

    fn start_subagent(
        &self,
        actor: &PrincipalId,
        id: &str,
        self_pay_domain: Option<&str>,
    ) -> Result<SubagentInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let info = row(&tx, id)?;
        if !principal_is_session_owner(&tx, &info.parent_session_id, actor)? {
            return Err(Error::Denied("subagent lifecycle belongs to another owner"));
        }
        let at = now();
        let (root_id, allocation_id) = info.delegation_ids()?;
        let root = delegation_root_row(&tx, root_id)?;
        if root.state != "active" || at >= root.deadline_at {
            db(tx.execute(
                "UPDATE delegation_roots SET state='exhausted',updated_at=?1
                 WHERE id=?2 AND state='active'",
                params![at, root_id],
            ))?;
            db(tx.commit())?;
            return Err(Error::Limit("delegation root deadline is exhausted"));
        }
        if root.active_children >= root.limits.max_active_children {
            return Err(Error::Limit("delegation active-child limit reached"));
        }
        let allocation_changed = db(tx.execute(
            "UPDATE delegation_child_allocations
             SET state='running',running_at=?1
             WHERE id=?2 AND root_id=?3 AND child_session_id=?4 AND state='bound'",
            params![at, allocation_id, root_id, info.child_session_id],
        ))?;
        if allocation_changed != 1 {
            return Err(Error::Conflict("delegation allocation is not bound"));
        }
        let root_changed = db(tx.execute(
            "UPDATE delegation_roots
             SET active_children=active_children+1,updated_at=?1
             WHERE id=?2 AND state='active' AND active_children<max_active_children",
            params![at, root_id],
        ))?;
        if root_changed != 1 {
            return Err(Error::Conflict(
                "delegation active-child reservation raced its limit",
            ));
        }
        let changed = db(tx.execute(
            "UPDATE subagent_sessions SET state='running',started_at=?1
             WHERE id=?2 AND state='admitted'",
            params![at, id],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict("subagent is not in admitted state"));
        }
        if let Some(domain) = self_pay_domain {
            use crate::agent_owner::{self, AgentKey};
            let participant = &info.identity.actor;
            if participant == actor
                || info.depth != Some(1)
                || info.mode != SubagentMode::Foreground
                || info.tool_mode != "off"
                || !matches!(&info.identity.payer, aw_agent_core::BillingOwner::User(p) if p == participant)
            {
                return Err(Error::Denied(
                    "standing rule requires a self-paid transient policy child",
                ));
            }
            let (parent, _) = require_active_parent_turn(
                &tx,
                actor,
                &info.parent_session_id,
                &info.parent_branch_id,
                info.parent_turn_id,
            )?;
            let source = AgentKey::new(&parent.id, &info.parent_branch_id);
            session_participation::execution_access_in(
                &tx,
                participant,
                source,
                SessionParticipationAction::Submit,
            )?;
            let child = session_in(&tx, &info.child_session_id)?;
            let in_domain: bool = db(tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM workspaces p JOIN workspaces c ON c.domain_id=p.domain_id
                 WHERE p.workspace_id=?1 AND c.workspace_id=?2 AND p.domain_id=?3
                 AND p.archived_at IS NULL AND c.archived_at IS NULL)",
                params![parent.workspace_id, child.workspace_id, domain], |r| r.get(0),
            ))?;
            if !in_domain || child.owner != *actor || child.next_turn != 1 {
                return Err(Error::Denied(
                    "child outside standing rule's fresh Session or Domain scope",
                ));
            }
            let branch = agent_owner::delegated_child_branch(&tx, &child.id, source)?;
            let target = AgentKey::new(&child.id, &branch);
            let permissions = crate::SessionParticipationPermissions {
                view: true,
                submit: true,
                ..Default::default()
            };
            Self::set_session_participation_in(&tx, actor, &child.id, participant, permissions)?;
            Self::set_agent_collaboration_access_in(
                &tx,
                actor,
                target,
                participant,
                permissions,
                agent_owner::revision(&tx, target)?,
            )?;
            audit(
                &tx,
                &child.id,
                actor,
                "subagent.self_pay.approved",
                serde_json::json!({
                    "subagent_id": id, "branch": branch, "domain": domain, "participant": participant,
                }),
            )?;
        }
        if self_pay_domain.is_some() {
            self.commit_and_wake(tx)?;
        } else {
            db(tx.commit())?;
        }
        row(&c, id)
    }

    pub fn fail_admitted_subagent(
        &self,
        actor: &PrincipalId,
        id: &str,
        error: &str,
    ) -> Result<SubagentInfo> {
        let error = bounded_execution_error(Some(error))?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let info = row(&tx, id)?;
        if !principal_is_session_owner(&tx, &info.parent_session_id, actor)? {
            return Err(Error::Denied("subagent lifecycle belongs to another owner"));
        }
        let at = now();
        let changed = db(tx.execute(
            "UPDATE subagent_sessions
             SET state='failed',started_at=COALESCE(started_at,?1),settled_at=?1,error=?2
             WHERE id=?3 AND state='admitted'",
            params![at, error, id],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict("subagent is not in admitted state"));
        }
        let (root_id, allocation_id) = info.delegation_ids()?;
        let allocation_changed = db(tx.execute(
            "UPDATE delegation_child_allocations
             SET state='failed',settled_at=?1,error=?2
             WHERE id=?3 AND root_id=?4 AND state='bound'",
            params![at, error, allocation_id, root_id],
        ))?;
        if allocation_changed != 1 {
            return Err(Error::Conflict("delegation allocation is not bound"));
        }
        let child_branch = info.lifecycle_branch(&tx, None)?;
        let child_key = crate::agent_owner::AgentKey::new(&info.child_session_id, &child_branch);
        close_child_in(&tx, child_key, ChildClose::Owner(actor))?;
        self.commit_and_wake(tx)?;
        row(&c, id)
    }

    pub fn settle_subagent(
        &self,
        actor: &PrincipalId,
        id: &str,
        state: &str,
        error: Option<&str>,
    ) -> Result<SubagentInfo> {
        self.settle_subagent_inner(actor, id, state, error, None)
    }

    /// Stable Agent settlement variant. The exact child branch is supplied by
    /// the already-bound live Agent owner so root settlement event commitment
    /// is atomic with the authoritative lifecycle transition.
    pub fn settle_agent_job(
        &self,
        actor: &PrincipalId,
        id: &str,
        child_branch: &str,
        state: &str,
        error: Option<&str>,
    ) -> Result<SubagentInfo> {
        self.settle_subagent_inner(actor, id, state, error, Some((child_branch, None)))
    }

    /// A live stable worker cannot publish through its replacement's writer.
    pub fn settle_agent_job_at_epoch(
        &self,
        actor: &PrincipalId,
        id: &str,
        child_branch: &str,
        epoch: u64,
        state: &str,
        error: Option<&str>,
    ) -> Result<SubagentInfo> {
        self.settle_subagent_inner(actor, id, state, error, Some((child_branch, Some(epoch))))
    }

    fn settle_subagent_inner(
        &self,
        actor: &PrincipalId,
        id: &str,
        state: &str,
        error: Option<&str>,
        child_branch: Option<(&str, Option<u64>)>,
    ) -> Result<SubagentInfo> {
        if !matches!(state, "completed" | "failed" | "cancelled" | "interrupted") {
            return Err(Error::Config("invalid terminal subagent state".into()));
        }
        if error.is_some_and(|value| value.len() > 4096 || value.chars().any(char::is_control)) {
            return Err(Error::Config("invalid bounded subagent error".into()));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let info = row(&tx, id)?;
        if !principal_is_session_owner(&tx, &info.parent_session_id, actor)? {
            return Err(Error::Denied("subagent lifecycle belongs to another owner"));
        }
        let owned_branch = info.lifecycle_branch(&tx, child_branch.map(|(branch, _)| branch))?;
        if let Some((_, Some(epoch))) = child_branch {
            crate::workspace_writer::verify_writer_epoch_for_session(
                &tx,
                &info.child_session_id,
                epoch,
            )?;
        }
        let at = now();
        let changed = db(tx.execute(
            "UPDATE subagent_sessions
             SET state=?1,settled_at=?2,error=?3
             WHERE id=?4 AND state='running'",
            params![state, at, error, id],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict("subagent is not running"));
        }
        let (root_id, allocation_id) = info.delegation_ids()?;
        let allocation_changed = db(tx.execute(
            "UPDATE delegation_child_allocations
             SET state=?1,settled_at=?2,error=?3
             WHERE id=?4 AND root_id=?5 AND state='running'",
            params![state, at, error, allocation_id, root_id],
        ))?;
        if allocation_changed != 1 {
            return Err(Error::Conflict("delegation allocation is not running"));
        }
        let root_changed = db(tx.execute(
            "UPDATE delegation_roots
             SET active_children=active_children-1,updated_at=?1
             WHERE id=?2 AND active_children>0",
            params![at, root_id],
        ))?;
        if root_changed != 1 {
            return Err(Error::Conflict(
                "delegation active-child counter is inconsistent",
            ));
        }
        audit(
            &tx,
            &info.child_session_id,
            actor,
            "agent.closed",
            serde_json::json!({"subagent_id":id,"state":state}),
        )?;
        let child_key = crate::agent_owner::AgentKey::new(&info.child_session_id, &owned_branch);
        close_child_in(
            &tx,
            child_key,
            if child_branch.is_some() {
                ChildClose::Job(actor)
            } else {
                ChildClose::Owner(actor)
            },
        )?;
        let txid = durability::tx_id()?;
        durability::commit_event(
            &tx,
            &txid,
            "subagent.settled",
            "subagent",
            id,
            Some(actor),
            serde_json::json!({"state":state}),
        )?;
        self.commit_and_wake(tx)?;
        row(&c, id)
    }

    pub(crate) fn recover_subagent_execution_bindings_after_owner_restart(
        &self,
        c: &rusqlite::Connection,
    ) -> Result<()> {
        if self.trusted_local_direct() {
            return Ok(());
        }
        db(c.execute(
            "UPDATE subagent_execution_bindings
             SET state='unknown',error=CASE
                 WHEN state='planned' THEN 'owner restarted during managed worktree creation; inspect Git worktrees before any retry'
                 ELSE 'owner restarted during managed worktree cleanup; inspect Git worktrees before any retry'
             END
             WHERE state IN ('planned','cleanup_planned')",
            [],
        ))?;
        Ok(())
    }

    pub(crate) fn recover_subagents_after_owner_restart(
        &self,
        c: &rusqlite::Connection,
    ) -> Result<()> {
        if self.trusted_local_direct() {
            return Ok(());
        }
        let at = now();
        let interrupted_agents = {
            let mut query = db(c.prepare(
                "SELECT child_session_id,parent_session_id,parent_branch_id
                 FROM subagent_sessions WHERE state IN ('admitted','running')",
            ))?;
            let rows = db(query.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            }))?;
            db(rows.collect::<rusqlite::Result<Vec<_>>>())?
        };
        db(c.execute(
            "UPDATE delegation_roots
             SET active_children=MAX(
                    0,
                    active_children-(
                        SELECT count(*) FROM delegation_child_allocations a
                        WHERE a.root_id=delegation_roots.id AND a.state='running'
                    )
                 ),
                 updated_at=?1
             WHERE EXISTS(
                SELECT 1 FROM delegation_child_allocations a
                WHERE a.root_id=delegation_roots.id AND a.state='running'
             )",
            [at],
        ))?;
        db(c.execute(
            "UPDATE delegation_child_allocations
             SET state='failed',settled_at=?1,
                 error='owner restarted before child Session admission; allocation remains consumed'
             WHERE state='reserved'",
            [at],
        ))?;
        db(c.execute(
            "UPDATE delegation_child_allocations
             SET state='interrupted',settled_at=?1,
                 error='owner restarted before child completion; allocation remains consumed'
             WHERE state IN ('bound','running')",
            [at],
        ))?;
        db(c.execute(
            "UPDATE delegation_model_attempts
             SET state='unknown',finished_at=?1,
                 outcome='owner_restart_unknown'
             WHERE state='started'",
            [at],
        ))?;
        db(c.execute(
            "UPDATE delegation_routing_attempts
             SET state='unknown',finished_at=?1,
                 outcome='owner_restart_unknown'
             WHERE state='started'",
            [at],
        ))?;
        db(c.execute(
            "UPDATE subagent_sessions
             SET state='interrupted',started_at=COALESCE(started_at,?1),settled_at=?1,
                 error='owner restarted; allocation consumed, worker lost; inspect child Session before retry; no automatic replay'
             WHERE state IN ('admitted','running')",
            [at],
        ))?;
        for (child_session, parent_session, parent_branch) in interrupted_agents {
            let child_branch = crate::agent_owner::delegated_child_branch(
                c,
                &child_session,
                crate::agent_owner::AgentKey::new(&parent_session, &parent_branch),
            )?;
            let child_key = crate::agent_owner::AgentKey::new(&child_session, &child_branch);
            // Interruption ends the delegation attempt, not its execution
            // custody. Never publish terminal settlement on controller loss.
            let child_ref = crate::agent_owner::canonical_ref(c, child_key)?;
            if crate::agent_owner::request_close(c, child_key, None)? {
                emit_lifecycle_in(c, &child_ref, child_key, None)?;
            }
        }
        Ok(())
    }
}
