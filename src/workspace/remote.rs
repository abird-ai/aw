//! Exact owner-admitted native read binding, shared by Files, Git and Agents.
use aw_surfaces::{
    Command, RemoteWorkspaceTargetDescriptor, RemoteWorkspaceTargetErrorCode as Code,
    RemoteWorkspaceTargetRouter, ViewRequest,
};
use aw_workspace::RemoteAgentSource;
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

type Router = Arc<dyn RemoteWorkspaceTargetRouter>;

// Readers may outlive a Workspace presentation. Share only bounded, typed
// outcomes with the next catalog; never cache peer text or view content here.
pub(crate) struct Routes {
    router: Router,
    recent: Mutex<BTreeMap<(String, Family), Observation>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Checking,
    Reading,
    Checked,
    Read,
    Failed(Code),
    Expired,
    Stale,
}

#[derive(Clone, Copy)]
pub(super) struct Observation {
    sequence: u64,
    pub at: Instant,
    pub outcome: Outcome,
}

impl Routes {
    pub(crate) fn new(router: Router) -> Self {
        Self {
            router,
            recent: Mutex::default(),
        }
    }

    fn observe<T>(
        &self,
        id: &str,
        family: Family,
        opening: bool,
        request: impl FnOnce() -> Result<T, ReadFailure>,
    ) -> Result<T, ReadFailure> {
        let key = (id.to_owned(), family);
        let sequence = {
            let mut recent = self.recent.lock().unwrap_or_else(|e| e.into_inner());
            let sequence = recent
                .get(&key)
                .map_or(1, |last| last.sequence.wrapping_add(1));
            recent.insert(
                key.clone(),
                Observation {
                    sequence,
                    at: Instant::now(),
                    outcome: if opening {
                        Outcome::Checking
                    } else {
                        Outcome::Reading
                    },
                },
            );
            sequence
        };
        let result = request();
        let mut recent = self.recent.lock().unwrap_or_else(|e| e.into_inner());
        // Concurrent reads of one family can finish in reverse order.
        if let Some(last) = recent
            .get_mut(&key)
            .filter(|last| last.sequence == sequence)
        {
            last.outcome = match &result {
                Err(error) => error.outcome(),
                Ok(_) if last.at.elapsed() >= super::REMOTE_VIEW_FRESHNESS => Outcome::Stale,
                Ok(_) if opening => Outcome::Checked,
                Ok(_) => Outcome::Read,
            };
            last.at = Instant::now();
        }
        result
    }
}

pub(super) struct Catalog {
    routes: Arc<Routes>,
    targets: Vec<RemoteWorkspaceTargetDescriptor>,
}
impl Catalog {
    pub(super) fn new(routes: Arc<Routes>) -> Self {
        let targets = routes.router.descriptors();
        Self { routes, targets }
    }

    pub(super) fn latest(
        &self,
        target: &RemoteWorkspaceTargetDescriptor,
        family: Family,
    ) -> Option<Observation> {
        if !family.allowed(target) || !target_active(target) || !self.targets.contains(target) {
            return None;
        }
        self.routes
            .recent
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(target.id.clone(), family))
            .copied()
    }
    pub(super) fn targets(&self) -> &[RemoteWorkspaceTargetDescriptor] {
        &self.targets
    }
    // Only a presentation ordinal, never a routing key.
    pub(super) fn title(&self, index: usize) -> String {
        let label = &self.targets[index].label;
        if self.targets.len() > 1 {
            format!("#{} · {label}", index + 1)
        } else {
            label.clone()
        }
    }
    /// A retained descriptor is resolved only through this live, privately
    /// admitted catalog. No capability refresh or source replacement here.
    pub(super) fn agent_admission(&self, id: &str) -> Result<(), ReadFailure> {
        let Some(target) = self.targets.iter().find(|t| t.id == id && t.agents) else {
            return Err(ReadFailure::Read(
                Code::Denied,
                "exact remote Agent grant is not admitted",
            ));
        };
        if target_active(target) {
            Ok(())
        } else {
            Err(ReadFailure::GrantExpired)
        }
    }
    pub(super) fn retained_agent(&self, source: &RemoteAgentSource) -> Option<Reader> {
        if !identifier(&source.source_id) || !identifier(&source.scope_id) {
            return None;
        }
        let selection = self.select(&source.target_id, Family::Agents)?;
        Some(selection.bind(&source.source_id, &source.scope_id, "Agents"))
    }
    pub(super) fn select(&self, id: &str, family: Family) -> Option<Selection> {
        let (index, target) = self.targets.iter().enumerate().find(|(_, target)| {
            target.id == id && family.allowed(target) && target_active(target)
        })?;
        Some(Selection {
            routes: self.routes.clone(),
            title: self.title(index),
            target: target.clone(),
            family,
        })
    }
}

pub(in crate::workspace) struct Selection {
    routes: Arc<Routes>,
    title: String,
    target: RemoteWorkspaceTargetDescriptor,
    family: Family,
}
#[derive(Clone)]
pub struct Reader {
    routes: Arc<Routes>,
    target_id: String,
    family: Family,
    source_id: String,
    scope_id: String,
    machine: String,
    scope_label: String,
    expires_at: i64,
}

pub(super) fn target_active(target: &RemoteWorkspaceTargetDescriptor) -> bool {
    !remaining(target.expires_at).is_zero()
}
pub(super) fn remaining(expires_at: i64) -> Duration {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|now| Duration::from_micros(expires_at.max(0) as u64).saturating_sub(now))
        .unwrap_or_default()
}

pub(super) fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

impl Selection {
    pub(super) fn open(self) -> Result<Reader, String> {
        self.routes
            .observe(&self.target.id, self.family, true, || self.open_checked())
            .map_err(|error| {
                let (reason, action) = error.outcome().description();
                format!(
                    "{} · {}: {reason}. {action}",
                    self.title,
                    self.family.label()
                )
            })
    }

    fn open_checked(&self) -> Result<Reader, ReadFailure> {
        if !target_active(&self.target) {
            return Err(ReadFailure::GrantExpired);
        }
        let cap = self
            .routes
            .router
            .capabilities(&self.target.id)
            .map_err(|e| ReadFailure::Read(e.code, e.message))?;
        let source = cap["source_id"].as_str().filter(|s| identifier(s));
        let scope = cap["view_root"]["id"].as_str().filter(|s| identifier(s));
        let label = cap["view_root"]["label"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 1024 && !s.chars().any(char::is_control));
        let (Some(source), Some(scope), Some(label)) = (source, scope, label) else {
            return Err("invalid remote Workspace capabilities".into());
        };
        if cap[self.family.capability()] != true
            || cap["git_write"] != false
            || cap["terminals"] != false
        {
            return Err(ReadFailure::Read(
                Code::Denied,
                "remote Workspace capability is not read-only",
            ));
        }
        if !target_active(&self.target) {
            return Err(ReadFailure::GrantExpired);
        }
        Ok(self.bind(source, scope, label))
    }
    fn bind(&self, source: &str, scope: &str, label: &str) -> Reader {
        Reader {
            routes: self.routes.clone(),
            target_id: self.target.id.clone(),
            family: self.family,
            source_id: source.into(),
            scope_id: scope.into(),
            machine: self.target.label.clone(),
            scope_label: label.into(),
            expires_at: self.target.expires_at,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Family {
    Files,
    Git,
    Agents,
}
impl Family {
    pub(super) const ALL: [Self; 3] = [Self::Files, Self::Git, Self::Agents];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Files => "Files",
            Self::Git => "Git",
            Self::Agents => "Agents",
        }
    }
    pub(super) fn allowed(self, target: &RemoteWorkspaceTargetDescriptor) -> bool {
        match self {
            Self::Files => target.files,
            Self::Git => target.git,
            Self::Agents => target.agents,
        }
    }
    fn capability(self) -> &'static str {
        match self {
            Self::Files => "files",
            Self::Git => "git_read",
            Self::Agents => "agents",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ReadFailure {
    Stale,
    GrantExpired,
    Read(Code, &'static str),
}
impl Outcome {
    pub(super) fn description(self) -> (&'static str, &'static str) {
        match self {
            Self::Checking => ("Checking access…", "Waiting for the permission check"),
            Self::Reading => ("Reading…", "Waiting for the requested view"),
            Self::Checked => (
                "Access checked",
                "Permission check only · not a connection test",
            ),
            Self::Read => (
                "Read succeeded",
                "A past read does not guarantee availability",
            ),
            Self::Expired => ("Grant expired", "Reopen with a new grant"),
            Self::Stale => ("No timely reply", "Refresh the original view to retry"),
            Self::Failed(Code::Denied) => (
                "Access denied",
                "Check access, then reopen with a valid grant",
            ),
            Self::Failed(Code::SourceChanged) => {
                ("Source changed", "Open a new view; old pins stay separate")
            }
            Self::Failed(Code::ScopeChanged) => {
                ("Scope changed", "Reopen the intended view from Machines")
            }
            Self::Failed(Code::Unavailable) => {
                ("Unavailable", "Check the peer, then retry explicitly")
            }
            Self::Failed(Code::Conflict) => {
                ("Conflict", "Refresh the original view before retrying")
            }
            Self::Failed(Code::Limit) => ("Read limit reached", "Try a smaller request"),
            Self::Failed(Code::Invalid) => {
                ("Invalid response", "Check compatibility before retrying")
            }
        }
    }
}

impl ReadFailure {
    fn outcome(self) -> Outcome {
        match self {
            Self::Read(code, _) => Outcome::Failed(code),
            Self::Stale => Outcome::Stale,
            Self::GrantExpired => Outcome::Expired,
        }
    }
    pub(super) fn retryable(self) -> bool {
        matches!(
            self,
            Self::Stale
                | Self::Read(
                    Code::Unavailable | Code::Limit | Code::Conflict | Code::Invalid,
                    _
                )
        )
    }
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::Stale => "remote snapshot stale; refresh to revalidate",
            Self::GrantExpired => "remote Workspace grant expired",
            Self::Read(_, message) => message,
        }
    }
}
impl From<&'static str> for ReadFailure {
    fn from(message: &'static str) -> Self {
        Self::Read(Code::Invalid, message)
    }
}
impl From<ReadFailure> for String {
    fn from(error: ReadFailure) -> Self {
        error.message().into()
    }
}

impl Reader {
    pub(super) fn expired(&self) -> bool {
        remaining(self.expires_at).is_zero()
    }
    pub(in crate::workspace) fn observe<T>(
        &self,
        request: impl FnOnce() -> Result<T, ReadFailure>,
    ) -> Result<T, ReadFailure> {
        self.routes
            .observe(&self.target_id, self.family, false, request)
    }
    pub(super) fn target_id(&self) -> &str {
        &self.target_id
    }
    pub(super) fn scope_label(&self) -> &str {
        &self.scope_label
    }
    pub(super) fn label(&self) -> String {
        format!("Remote · {} · {}", self.machine, self.scope_label)
    }
    pub(super) fn same_source(&self, other: &Self) -> bool {
        self.target_id == other.target_id && self.source_id == other.source_id
    }
    pub(super) fn scope_id(&self) -> &str {
        &self.scope_id
    }
    pub(super) fn execute(&self, request: ViewRequest) -> Result<Value, ReadFailure> {
        let allowed = matches!(
            (&request, self.family),
            (
                ViewRequest::Files { .. }
                    | ViewRequest::File { .. }
                    | ViewRequest::FileSearch { .. },
                Family::Files
            ) | (
                ViewRequest::GitList { .. }
                    | ViewRequest::GitOpen { .. }
                    | ViewRequest::Review { .. },
                Family::Git
            ) | (
                ViewRequest::Agents | ViewRequest::Agent { .. },
                Family::Agents
            )
        );
        if !allowed {
            return Err(ReadFailure::Read(
                Code::Denied,
                "remote Workspace permission family changed",
            ));
        }
        if self.expired() {
            return Err(ReadFailure::GrantExpired);
        }
        let result = self
            .routes
            .router
            .execute(
                &self.target_id,
                Command::View {
                    source_id: self.source_id.clone(),
                    scope_id: self.scope_id.clone(),
                    request,
                },
            )
            .map_err(|e| ReadFailure::Read(e.code, e.message));
        if self.expired() {
            return Err(ReadFailure::GrantExpired);
        }
        let mut envelope = result?;
        if envelope["source_id"] != self.source_id {
            return Err(ReadFailure::Read(
                Code::SourceChanged,
                "remote Workspace response changed source",
            ));
        }
        if envelope["scope_id"] != self.scope_id {
            return Err(ReadFailure::Read(
                Code::ScopeChanged,
                "remote Workspace response changed scope",
            ));
        }
        Ok(envelope["result"].take())
    }
    /// Only a verified GitOpen worktree result can supply another scope.
    pub(super) fn selected_worktree(&self, result: &Value) -> Result<Self, ReadFailure> {
        let context = &result["context"];
        let scope = context["id"].as_str().filter(|s| identifier(s));
        let label = context["label"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 1024 && !s.chars().any(char::is_control));
        match (scope, label) {
            (Some(scope), Some(label))
                if result["kind"] == "context" && result["agent_unchanged"] == true =>
            {
                let mut next = self.clone();
                next.scope_id = scope.into();
                next.scope_label = label.into();
                Ok(next)
            }
            _ => Err("invalid remote Git worktree reply".into()),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AgentList {
    kind: String,
    store_id: String,
    targets: Vec<aw_store::WorkspaceAgentTarget>,
    bounded_recent: bool,
    read_only: bool,
}

pub(super) struct AgentCatalog {
    pub machine: String,
    pub source: RemoteAgentSource,
    pub store_id: String,
    pub targets: Vec<aw_store::WorkspaceAgentTarget>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AgentTurn {
    id: u64,
    prompt: String,
    answer: String,
    outcome: aw::conversation::Outcome,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AgentSnapshot {
    kind: String,
    store_id: String,
    session_id: String,
    branch_id: String,
    title: String,
    branch_name: String,
    head: String,
    revision: u64,
    turns: Vec<AgentTurn>,
    omitted_turns: usize,
    needs_inspection: bool,
    read_only: bool,
}

impl Reader {
    pub(super) fn agent_targets(&self) -> Result<AgentCatalog, String> {
        self.observe(|| self.agent_inventory())
            .map_err(String::from)
    }
    fn agent_inventory(&self) -> Result<AgentCatalog, ReadFailure> {
        let list: AgentList = serde_json::from_value(self.execute(ViewRequest::Agents)?)
            .map_err(|_| "invalid remote Agent inventory")?;
        let mut ids = std::collections::BTreeSet::new();
        if list.kind != "agents"
            || !list.read_only
            || !list.bounded_recent
            || !identifier(&list.store_id)
            || list.targets.len() > 128
            || list.targets.iter().any(|target| {
                !identifier(&target.session_id)
                    || !identifier(&target.branch_id)
                    || target.title.len() > 4096
                    || target.branch_name.len() > 4096
                    || !ids.insert((&target.session_id, &target.branch_id))
            })
        {
            return Err("invalid remote Agent inventory binding".into());
        }
        Ok(AgentCatalog {
            machine: self.machine.clone(),
            source: RemoteAgentSource {
                target_id: self.target_id.clone(),
                source_id: self.source_id.clone(),
                scope_id: self.scope_id.clone(),
            },
            store_id: list.store_id,
            targets: list.targets,
        })
    }

    /// Adapt only authorized visible Turns to the existing transcript renderer.
    /// No runtime handle, context, provider metadata or tools cross this boundary.
    pub(super) fn read_agent(
        &self,
        target: &super::branch_view::Target,
    ) -> Result<(super::branch_view::Snapshot, usize), ReadFailure> {
        self.observe(|| self.agent_snapshot(target))
    }

    fn agent_snapshot(
        &self,
        target: &super::branch_view::Target,
    ) -> Result<(super::branch_view::Snapshot, usize), ReadFailure> {
        let value = self.execute(ViewRequest::Agent {
            store_id: target.store_id.clone(),
            session_id: target.session_id.clone(),
            branch_id: target.branch_id.clone(),
        })?;
        let bytes = serde_json::to_vec(&value)
            .map_err(|_| "invalid remote Agent transcript")?
            .len();
        if bytes > 2 * 1024 * 1024 {
            return Err("remote Agent transcript exceeds display limit".into());
        }
        let snapshot: AgentSnapshot =
            serde_json::from_value(value).map_err(|_| "invalid remote Agent transcript")?;
        if snapshot.store_id != target.store_id
            || snapshot.session_id != target.session_id
            || snapshot.branch_id != target.branch_id
        {
            return Err(ReadFailure::Read(
                Code::Denied,
                "remote Agent branch identity changed",
            ));
        }
        if snapshot.kind != "agent"
            || !snapshot.read_only
            || !identifier(&snapshot.head)
            || snapshot.title.len() > 4096
            || snapshot.branch_name.len() > 4096
            || snapshot.turns.len() > 128
        {
            return Err("invalid remote Agent projection".into());
        }
        let turns = snapshot
            .turns
            .into_iter()
            .map(|turn| aw::conversation::Turn {
                id: turn.id,
                prompt: aw::presentation::safe_text(&turn.prompt),
                answer: aw::presentation::safe_text(&turn.answer),
                model: String::new(),
                profile: String::new(),
                outcome: turn.outcome,
                meta: None,
                error: None,
                actor: None,
                tool_records: vec![],
                invocations: vec![],
                context_messages: vec![],
                needs_reconciliation: false,
            })
            .collect();
        Ok((
            super::branch_view::Snapshot {
                target: target.clone(),
                title: aw_workspace::editor::display(&snapshot.title),
                branch_name: aw_workspace::editor::display(&snapshot.branch_name),
                head: snapshot.head,
                revision: snapshot.revision,
                turns: Arc::new(turns),
                context_blocks: vec![],
                needs_inspection: snapshot.needs_inspection,
                retained_bytes: bytes,
            },
            snapshot.omitted_turns,
        ))
    }
}
