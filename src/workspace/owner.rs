//! The workspace's single native agent owner. It runs on a dedicated thread;
//! views observe a bounded coalesced projection, not another agent implementation.
use super::files::{Access, Scopes};
use crate::{runtime, Host};
use aw::{AgentEvent, CancellationToken, Error, Result};
use aw_agent_core::Turn;
use std::{
    collections::{BTreeSet, VecDeque},
    path::PathBuf,
    sync::{mpsc, Arc, Mutex},
    thread,
};
use tokio::sync::watch;

#[cfg(target_os = "linux")]
mod observations;
pub(super) mod turn_jobs;

#[derive(Clone, Debug)]
pub struct SavedBranch {
    pub id: String,
    pub name: String,
    pub parent: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SavedSubagent {
    pub parent_session: String,
    pub child_session: String,
    pub state: String,
    pub mode: String,
    pub tool_mode: String,
    pub depth: u8,
}

#[derive(Clone, Debug)]
pub struct SavedDelegationBudget {
    pub state: String,
    pub children_created: u32,
    pub max_children_created: u32,
    pub active_children: u32,
    pub max_active_children: u32,
    pub model_attempts_started: u32,
    pub max_model_attempts: u32,
}

#[derive(Clone, Debug)]
pub struct SavedSession {
    pub id: String,
    pub title: String,
    pub directory: String,
    pub autonomous: bool,
    pub archived: bool,
    pub updated_at: i64,
    pub turn_count: u64,
    pub branches: Vec<SavedBranch>,
}
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub generation: u64,
    pub busy: bool,
    pub state_pending: bool,
    pub fatal: bool,
    pub store_id: Option<String>,
    pub session: Option<String>,
    pub branch_id: Option<String>,
    pub session_title: Option<String>,
    pub title_target: Option<Arc<aw_store::AgentSnapshot>>,
    pub branch: String,
    pub model: Option<String>,
    pub model_choices: Arc<[crate::tui::completion::Value]>,
    pub profile: String,
    pub provider: String,
    pub effort: String,
    pub actor: String,
    pub root: String,
    /// Lossless current Agent binding for same-root disclosure admission.
    /// `root` above is display text; Files retain their own launch capability.
    pub agent_root: Option<PathBuf>,
    pub(super) agent_root_id: Option<(u64, u64)>,
    /// Configured tool site, not the provider or a human browsing target.
    pub execution_site: String,
    pub working_directory: PathBuf,
    pub tools: String,
    pub needs_inspection: bool,
    pub turns: Arc<Vec<Turn>>,
    pub inputs: aw::input_history::InputHistory,
    pub pending_prompt: String,
    pub live: String,
    pub thinking: bool,
    pub turn_started: Option<std::time::Instant>,
    // The owner holds the only persistent strong reference, for this Turn.
    pub(super) live_input: Option<std::sync::Weak<crate::tui::live_input::Publish>>,
    // Shared across streamed text deltas. Copy only on a new tool event.
    pub live_tools: Arc<Vec<aw_agent_core::ToolRecord>>,
    pub live_tools_limited: bool,
    pub live_wait: Option<aw_tools_adapter::wait::Wait>,
    pub rejected_prompt: String,
    pub rejected_error: Option<String>,
    pub rejected_revision: u64,
    pub activity: VecDeque<String>,
    #[cfg(target_os = "linux")]
    pub(super) file_activity: Option<Arc<observations::History>>,
    /// P6-8C opt-in factual, ephemeral v2 UI-only EventRail, never Agent
    /// messages, paid receipts, or a second durable Session event log.
    pub event_rail: Option<aw_ui_extension::status_events::EventRail>,
    #[cfg(feature = "pipelines")]
    pub schedules: Option<Arc<[aw_store::ScheduleSummary]>>,
    pub sessions: Vec<SavedSession>,
    pub subagents: Vec<SavedSubagent>,
    pub delegation_budget: Option<SavedDelegationBudget>,
    pub tree: String,
    pub context_output: String,
    pub context_blocks: Vec<aw_agent_core::ContextBlock>,
    pub loaded_resources: crate::tui::agent_resources::LoadedResourceSummary,
    pub status: String,
    pub auxiliary_output: Option<(&'static str, String)>,
    pub performance: Option<crate::tui::performance::PerformanceStats>,
    pub session_tps: Option<f64>,
}
impl Snapshot {
    pub(super) fn check_owner_idle(&self) -> Result<()> {
        if self.fatal {
            return Err(Error::Storage("workspace owner failed; exit and recover"));
        }
        if self.busy || self.state_pending {
            return Err(Error::Conflict(
                "workspace owner busy; your draft is preserved",
            ));
        }
        Ok(())
    }

    /// Only the original live grant may disclose this history. Borrow the
    /// reader from the bounded registry, never from a path or layout label.
    pub(super) fn observations<'a>(
        &'a self,
        scopes: &'a Scopes,
    ) -> Option<(&'a Access, &'a aw::file_activity::Activity)> {
        #[cfg(target_os = "linux")]
        {
            let history = self.file_activity.as_ref()?;
            scopes.local_readers().find_map(|(reader, _)| {
                history
                    .visible(self, reader)
                    .map(|activity| (reader, activity))
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = scopes;
            None
        }
    }

    /// Candidate for a future drive only. The owner rechecks after admission.
    pub(super) fn observation_reader(&self, scopes: &Scopes) -> Option<Access> {
        if !cfg!(target_os = "linux") || self.execution_site != "local" {
            return None;
        }
        if let Some((reader, _)) = self.observations(scopes) {
            return Some(reader.clone());
        }
        let root = self.agent_root.as_deref()?;
        let id = self.agent_root_id?;
        // Preserve launch when it matches. Never guess between added grants
        // or translate a relative path across overlapping roots.
        if scopes.launch().id == id && scopes.launch_root() == root {
            return scopes.access(&aw_workspace::ScopeId::launch());
        }
        let mut exact = scopes
            .local_readers()
            .filter(|(_, location)| location.id == id && location.path == root);
        let (reader, _) = exact.next()?;
        exact.next().is_none().then(|| reader.clone())
    }

    pub fn before_first_turn(&self) -> bool {
        self.session.is_none()
            && self.turns.is_empty()
            && self.pending_prompt.is_empty()
            && self.live_tools.is_empty()
            && !self.busy
            && !self.needs_inspection
    }

    pub fn model_label(&self) -> &str {
        self.model.as_deref().unwrap_or("not configured")
    }

    fn new(host: &Host) -> Self {
        let agent_root = host.tools.root.canonicalize().ok();
        Self {
            generation: 0,
            busy: false,
            state_pending: false,
            fatal: false,
            store_id: None,
            session: None,
            branch_id: None,
            session_title: None,
            title_target: None,
            branch: "main".into(),
            model_choices: workspace_models(host),
            model: host.settings.profile.model.clone(),
            profile: host.settings.profile_name.clone(),
            provider: host.settings.profile.kind.label().into(),
            effort: host
                .settings
                .profile
                .selected_reasoning_effort()
                .map_or_else(String::new, |effort| effort.label().into()),
            actor: format!(
                "unix:{}",
                host.context
                    .effective_uid
                    .map_or("unknown".into(), |n| n.to_string())
            ),
            root: host.tools.root.display().to_string(),
            agent_root_id: agent_root.as_deref().and_then(super::files::root_id),
            agent_root,
            execution_site: host.tools.execution_site.clone(),
            working_directory: host.context.working_directory.clone(),
            tools: host.tools.mode.to_string(),
            needs_inspection: false,
            turns: Arc::new(vec![]),
            inputs: Default::default(),
            pending_prompt: String::new(),
            live: String::new(),
            thinking: false,
            live_input: None,
            turn_started: None,
            live_tools: Arc::default(),
            live_tools_limited: false,
            live_wait: None,
            rejected_prompt: String::new(),
            rejected_error: None,
            rejected_revision: 0,
            activity: VecDeque::new(),
            #[cfg(target_os = "linux")]
            file_activity: None,
            event_rail: None,
            #[cfg(feature = "pipelines")]
            schedules: None,
            sessions: vec![],
            subagents: vec![],
            delegation_budget: None,
            tree: String::new(),
            context_output: String::new(),
            context_blocks: Vec::new(),
            loaded_resources: host.loaded_resources.clone(),
            status: "Workspace opened without a new model request.".into(),
            auxiliary_output: None,
            performance: None,
            session_tps: None,
        }
    }
    // Volatile observations belong to the selected branch, not the window.
    fn clear_branch_views(&mut self) {
        self.activity.clear();
        #[cfg(target_os = "linux")]
        {
            self.file_activity = None;
        }
        self.rejected_error = None;
        self.event_rail = None;
        self.auxiliary_output = None;
        self.tree.clear();
        self.context_output.clear();
        self.clear_live_tools();
    }

    fn clear_live_tools(&mut self) {
        self.live_tools = Arc::default();
        self.live_tools_limited = false;
        self.live_wait = None;
    }

    pub(super) fn observe_tool(&mut self, record: &aw_agent_core::ToolRecord) {
        const LIMIT: usize = 32;
        self.live_wait = None;
        let tools = Arc::make_mut(&mut self.live_tools);
        if let Some(existing) = tools.iter_mut().find(|item| item.call.id == record.call.id) {
            existing.clone_from(record);
            return;
        }
        if tools.len() == LIMIT {
            self.live_tools_limited = true;
            // A long turn must not freeze its foreground display on the
            // first 32 calls. Retain running calls ahead of finished ones.
            let Some(done) = tools
                .iter()
                .position(|t| t.status != aw_agent_core::ToolStatus::Running)
            else {
                return;
            };
            tools.remove(done);
        }
        tools.push(record.clone());
    }

    fn reject_input(&mut self, text: String, error: &Error) {
        self.rejected_prompt = text;
        self.rejected_error = Some(crate::terminal::safe_text(&error.to_string()));
        self.rejected_revision = self.rejected_revision.wrapping_add(1);
    }

    fn activity(&mut self, line: String) {
        while self.activity.len() >= 256 {
            self.activity.pop_front();
        }
        self.activity.push_back(line);
    }
}
#[derive(Clone)]
pub struct Projection {
    pub data: Arc<Mutex<Snapshot>>,
    tick: watch::Sender<u64>,
    cancel: Arc<Mutex<Option<CancellationToken>>>,
    branch_reader: Arc<Mutex<Option<super::branch_view::Reader>>>,
}
impl Projection {
    pub fn snapshot(&self) -> Snapshot {
        self.data.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn change(&self, f: impl FnOnce(&mut Snapshot)) {
        let mut s = self.data.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut s);
        s.generation = s.generation.wrapping_add(1);
        self.tick.send_replace(s.generation);
    }
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.tick.subscribe()
    }
    pub fn cancel(&self) {
        if let Some(c) = self
            .cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            c.cancel();
        }
    }
    fn set_cancel(&self, c: Option<CancellationToken>) {
        *self.cancel.lock().unwrap_or_else(|e| e.into_inner()) = c;
    }
}
#[derive(Debug)]
pub enum Command {
    Prompt(String, Option<Access>, aw::input_history::Origin),
    // Only a pull has a private return path. Its text must not be copied
    // into the shared projection, activity log or command receipt.
    Inputs(String, Option<tokio::sync::oneshot::Sender<String>>),
    RunQueued(String, Option<Access>),
    Context(aw::context_flow::Command),
    Refresh,
    Tree,
    Resume {
        session: String,
        branch: String,
    },
    Switch(String),
    New,
    Title(Arc<aw_store::AgentSnapshot>, crate::TitleEdit),
    #[cfg(feature = "pipelines")]
    SetSchedulePaused {
        expected: Box<aw_store::ScheduleSummary>,
        paused: bool,
    },
    SetSessionsArchived {
        sessions: Vec<String>,
        archived: bool,
    },
    Fork {
        name: String,
        at: Option<String>,
    },
    Checkpoint(String),
    Model(String),
    Think(aw::config::ReasoningEffort),
    Side(String),
    PersistUiWake,
    TurnJobs(std::sync::Weak<turn_jobs::Check>),
    Acknowledge(String),
    GitIndex(super::git::IndexRequest),
    Stop,
}
#[derive(Default)]
struct PendingUi {
    settings: Option<aw::config::UiConfig>,
    watch: Option<BTreeSet<aw::config::WorkspaceBranch>>,
}

pub struct Worker {
    pub projection: Projection,
    tx: mpsc::SyncSender<Command>,
    pending_ui: Arc<Mutex<PendingUi>>,
    thread: Option<thread::JoinHandle<Host>>,
}
fn apply_pending_ui(host: &mut Host, view: &Projection, pending_ui: &Mutex<PendingUi>) {
    let PendingUi { settings, watch } = std::mem::take(
        &mut *pending_ui
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()),
    );
    if settings.is_none() && watch.is_none() {
        return;
    }
    if let Some(watch) = watch {
        host.file_config.workspace_watch = watch;
    }
    if let Err(error) = host.apply_ui(settings.unwrap_or_else(|| host.ui.clone())) {
        view.change(|snapshot| {
            snapshot.status = crate::terminal::safe_text(&error.to_string());
            snapshot.activity(format!("error: {}", snapshot.status));
        });
    }
}

impl Worker {
    pub fn start(host: Host) -> Result<Self> {
        let branch_reader = host
            .persistent
            .as_ref()
            .map(|p| super::branch_view::Reader::new(p.store.clone(), p.actor.clone()))
            .transpose()?;
        // Move the settled Host including its existing runtime. Dropping the
        // runtime here would invalidate pooled provider I/O; mode changes must
        // not replace the agent, store or its idle runtime resources.
        let (tx, rx) = mpsc::sync_channel::<Command>(8);
        let (tick, _) = watch::channel(0);
        let projection = Projection {
            data: Arc::new(Mutex::new(Snapshot::new(&host))),
            tick,
            cancel: Arc::new(Mutex::new(None)),
            branch_reader: Arc::new(Mutex::new(branch_reader)),
        };
        let view = projection.clone();
        let pending_ui = Arc::new(Mutex::new(PendingUi::default()));
        let owner_pending_ui = pending_ui.clone();
        let worker=thread::Builder::new().name("aw-workspace-owner".into()).spawn(move||{
            let mut host=host;
            refresh(&mut host,&view,false);
            while let Ok(command)=rx.recv(){
                if matches!(command,Command::Stop){
                    apply_pending_ui(&mut host, &view, &owner_pending_ui);
                    break;
                }
                if matches!(command, Command::PersistUiWake) {
                    apply_pending_ui(&mut host, &view, &owner_pending_ui);
                    continue;
                }
                let inspection = matches!(command, Command::TurnJobs(_));
                let inputs = matches!(command, Command::Inputs(..));
                let outcome=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||execute(&mut host,&view,command)));
                let confirmed = inputs && matches!(outcome, Ok(Ok(())));
                match outcome {
                    Ok(Ok(()))=>{},
                    Ok(Err(e))=>view.change(|s|{s.status=crate::terminal::safe_text(&e.to_string());s.activity(format!("error: {}",s.status));}),
                    Err(_)=>{view.change(|s|{s.status="Native owner panicked; restart/recover and inspect effects before continuing.".into();s.needs_inspection=true;s.fatal=true;});
                        // Do not continue using a partially unwound Agent.
                        view.change(|s|{s.busy=false;s.state_pending=false;});break;}
                }
                if inspection {
                    // Repaint the check without replacing the transcript or
                    // clearing a later command's cancellation or pending flag.
                    view.change(|_| {});
                    continue;
                }
                apply_pending_ui(&mut host, &view, &owner_pending_ui);
                view.set_cancel(None);
                refresh(&mut host, &view, false);
                view.change(|s| {
                    s.busy = false;
                    s.state_pending = false;
                    s.turn_started = None;
                    if confirmed && s.auxiliary_output.is_some() {
                        s.status = "Inputs · see Conversation".into();
                    }
                });
            }
            view.set_cancel(None);host
        })?;
        Ok(Self {
            projection,
            tx,
            pending_ui,
            thread: Some(worker),
        })
    }
    pub fn persist_ui(&self, ui: aw::config::UiConfig) -> Result<()> {
        self.queue_ui(|pending| pending.settings = Some(ui))
    }

    pub fn persist_watch(&self, watch: BTreeSet<aw::config::WorkspaceBranch>) -> Result<()> {
        self.queue_ui(|pending| pending.watch = Some(watch))
    }

    fn queue_ui(&self, update: impl FnOnce(&mut PendingUi)) -> Result<()> {
        if self.projection.snapshot().fatal {
            return Err(Error::Storage("workspace owner failed; exit and recover"));
        }
        update(
            &mut self
                .pending_ui
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        match self.tx.try_send(Command::PersistUiWake) {
            Ok(()) | Err(mpsc::TrySendError::Full(Command::PersistUiWake)) => Ok(()),
            Err(mpsc::TrySendError::Full(_)) => Ok(()),
            Err(mpsc::TrySendError::Disconnected(_)) => Err(Error::Conflict(
                "workspace owner unavailable for UI persistence",
            )),
        }
    }

    pub(super) fn branch_reader(&self) -> Option<super::branch_view::Reader> {
        self.projection
            .branch_reader
            .lock()
            .ok()
            .and_then(|reader| reader.clone())
    }

    pub fn send(&self, command: Command) -> Result<()> {
        self.projection.snapshot().check_owner_idle()?;
        if matches!(command, Command::TurnJobs(_)) {
            return self
                .tx
                .try_send(command)
                .map_err(|_| Error::Conflict("workspace command queue unavailable"));
        }
        if matches!(
            &command,
            Command::Prompt(..) | Command::RunQueued(..) | Command::Context(_)
        ) {
            self.projection.set_cancel(Some(CancellationToken::new()));
        }
        self.projection.change(|s| {
            s.state_pending = true;
        });
        match self.tx.try_send(command) {
            Ok(()) => Ok(()),
            Err(_) => {
                self.projection.set_cancel(None);
                self.projection.change(|s| s.state_pending = false);
                Err(Error::Conflict("workspace command queue unavailable"))
            }
        }
    }
    /// Called outside any async runtime after the terminal has been restored.
    /// Cancellation is cooperative; trusted native code can still block.
    pub fn finish(mut self) -> Result<Host> {
        self.projection.cancel();
        let _ = self.tx.send(Command::Stop);
        self.thread
            .take()
            .ok_or(Error::Storage("workspace owner missing"))?
            .join()
            .map_err(|_| Error::Storage("workspace owner thread panicked"))
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.projection.cancel();
        let _ = self.tx.try_send(Command::Stop);
    }
}
fn saved_workspace_sessions(
    store: &aw_store::SessionStore,
    actor: &aw_agent_core::PrincipalId,
) -> Result<(
    Vec<SavedSession>,
    Vec<SavedSubagent>,
    super::branch_view::Reader,
)> {
    let visible = store
        .list(actor)?
        .into_iter()
        .map(|session| (session, false));
    let archived = store
        .list_archived(actor)?
        .into_iter()
        .map(|session| (session, true));
    let sessions = visible
        .chain(archived)
        .take(512)
        .map(|(session, archived)| {
            let branches = store
                .branch_navigation(actor, &session.id)?
                .into_iter()
                .take(128)
                .map(|branch| SavedBranch {
                    id: branch.id,
                    name: branch.name,
                    parent: branch.parent_name,
                })
                .collect();
            let autonomous = store.session_is_autonomous(actor, &session.id)?;
            Ok(SavedSession {
                id: session.id,
                title: session.title,
                directory: session.binding.working_directory.display().to_string(),
                autonomous,
                archived,
                updated_at: session.updated_at,
                turn_count: session.next_turn.saturating_sub(1),
                branches,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let subagents = store
        .visible_subagents(actor)?
        .into_iter()
        .map(|item| SavedSubagent {
            parent_session: item.parent_session_id,
            child_session: item.child_session_id,
            state: item.state,
            mode: match item.mode {
                aw_store::SubagentMode::Foreground => "foreground".into(),
                aw_store::SubagentMode::Background => "background".into(),
            },
            tool_mode: item.tool_mode,
            depth: item.depth.unwrap_or(1),
        })
        .collect();
    let reader = super::branch_view::Reader::new(store.clone(), actor.clone())?;
    Ok((sessions, subagents, reader))
}

fn workspace_models(host: &Host) -> Arc<[crate::tui::completion::Value]> {
    // Even offline catalog reads may consult a personal credential.
    let connection = (host.persistent.is_some() || host.agent.is_some())
        .then_some(host.settings.profile_name.as_str());
    crate::completions::models(connection, &host.settings.profile).into()
}

fn workspace_source(
    host: &mut Host,
) -> Result<Option<(aw_store::SessionStore, aw_agent_core::PrincipalId)>> {
    if host.store_backend != crate::resources_cli::SessionStoreBackendArg::Sqlite {
        return Ok(None);
    }
    let Some(store) = host.existing_sqlite_store()? else {
        return Ok(None);
    };
    let actor = match &host.persistent {
        Some(saved) => saved.actor.clone(),
        None => aw::sessions::actor(&host.context, false)?,
    };
    Ok(Some((store, actor)))
}

fn refresh(host: &mut Host, view: &Projection, with_sessions: bool) {
    let current = host.persistent.as_ref().map(|p| p.view());
    let source = workspace_source(host);
    let current_budget = match (&host.persistent, &current) {
        (Some(persistent), Some(Ok(current))) => persistent
            .store
            .delegation_root_for_session(&persistent.actor, &current.session.id)
            .ok()
            .flatten()
            .map(|root| SavedDelegationBudget {
                state: root.state,
                children_created: root.children_created,
                max_children_created: root.limits.max_children_created,
                active_children: root.active_children,
                max_active_children: root.limits.max_active_children,
                model_attempts_started: root.model_attempts_started,
                max_model_attempts: root.limits.max_model_attempts,
            }),
        _ => None,
    };
    let mut session_projection = None;
    #[cfg(feature = "pipelines")]
    let mut schedules = None;
    let mut store_actor = None;
    let reader = match source {
        Ok(Some((store, actor))) => {
            store_actor = Some(actor.as_str().to_owned());
            if with_sessions {
                #[cfg(feature = "pipelines")]
                {
                    schedules = store.schedule_summaries(&actor).ok().map(Arc::from);
                }
                match saved_workspace_sessions(&store, &actor) {
                    Ok((sessions, subagents, reader)) => {
                        session_projection = Some((sessions, subagents));
                        Some(reader)
                    }
                    Err(error) => {
                        session_projection = Some((vec![], vec![]));
                        view.change(|snapshot| snapshot.status = error.to_string());
                        None
                    }
                }
            } else {
                super::branch_view::Reader::new(store, actor).ok()
            }
        }
        Ok(None) => {
            if with_sessions {
                session_projection = Some((vec![], vec![]));
            }
            None
        }
        Err(error) => {
            if with_sessions {
                session_projection = Some((vec![], vec![]));
            }
            view.change(|snapshot| snapshot.status = error.to_string());
            None
        }
    };
    let store_id = reader.as_ref().map(|reader| reader.store_id().to_owned());
    if let Ok(mut published) = view.branch_reader.lock() {
        *published = reader;
    }
    let title_target = match (&host.persistent, &current) {
        (Some(p), Some(Ok(_))) => p.agent_snapshot().ok().map(Arc::new),
        _ => None,
    };
    let agent_root = host.tools.root.canonicalize().ok();
    let agent_root_id = agent_root.as_deref().and_then(super::files::root_id);
    let reload_models = with_sessions || {
        let previous = view.data.lock().unwrap_or_else(|e| e.into_inner());
        previous.profile != host.settings.profile_name
            || previous.model != host.settings.profile.model
            || previous.session.is_some() != current.is_some()
    };
    let model_choices = reload_models.then(|| workspace_models(host));
    view.change(|s| {
        if let Some(models) = model_choices {
            s.model_choices = models;
        }
        s.session_title = title_target.as_ref().map(|target| target.title.clone());
        s.title_target = title_target;
        // Never carry an inventory across a change of State or principal.
        if s.store_id != store_id || store_actor.as_ref().is_some_and(|actor| &s.actor != actor) {
            session_projection.get_or_insert_with(Default::default);
        }
        if let Some(actor) = store_actor {
            s.actor = actor;
        }
        s.store_id = store_id;
        s.model = host.settings.profile.model.clone();
        s.profile = host.settings.profile_name.clone();
        s.provider = host.settings.profile.kind.label().into();
        s.effort = host
            .settings
            .profile
            .selected_reasoning_effort()
            .map_or_else(String::new, |effort| effort.label().into());
        s.root = host.tools.root.display().to_string();
        s.agent_root = agent_root;
        s.agent_root_id = agent_root_id;
        s.execution_site.clone_from(&host.tools.execution_site);
        s.working_directory = host.context.working_directory.clone();
        s.tools = host.tools.mode.to_string();
        s.session_tps = host.session_performance.average_output_tps();
        if let Some(a) = &host.agent {
            s.turns = Arc::new(a.turns().to_vec());
            s.inputs = a.input_history().clone();
            s.context_blocks = a.context_blocks().to_vec();
            s.needs_inspection = a.needs_reconciliation();
        }
        if let Some(Ok(v)) = &current {
            s.session = Some(v.session.id.clone());
            s.branch_id = Some(v.branch.id.clone());
            s.branch = v.branch.name.clone();
            if host.agent.is_none() {
                s.turns = Arc::new(v.history.turns.clone());
                s.inputs = Default::default();
                s.context_blocks = v.history.context_blocks.clone();
                s.needs_inspection = v.history.needs_reconciliation;
            }
        }
        if let Some(Err(e)) = &current {
            s.branch_id = None;
            s.status = e.to_string();
            s.turns = Arc::new(vec![]);
            s.inputs = Default::default();
            s.context_blocks.clear();
            s.clear_branch_views();
            s.live.clear();
        }
        if host.persistent.is_none() {
            s.branch_id = None;
            s.session = None;
            s.branch = "memory / main".into();
        }
        if s.event_rail
            .as_ref()
            .is_some_and(|rail| rail.session() != s.session.as_deref().unwrap_or("memory"))
        {
            s.event_rail = None;
        }
        s.delegation_budget = current_budget.clone();
        s.loaded_resources = host.loaded_resources.with_context_blocks(&s.context_blocks);
        if let Some((sessions, subagents)) = session_projection {
            #[cfg(feature = "pipelines")]
            {
                s.schedules = schedules;
            }
            s.sessions = sessions;
            s.subagents = subagents;
        }
    });
}

fn execute(host: &mut Host, view: &Projection, command: Command) -> Result<()> {
    match command {
        Command::Inputs(line, draft) => {
            let mut feedback = crate::tui::feedback::Feedback::default();
            feedback.set_fullscreen(true);
            let (verb, args) = line.split_once(char::is_whitespace).unwrap_or((&line, ""));
            let status = match (verb, draft) {
                ("queue", None) => host.queue_prompt(
                    args,
                    crate::PromptSource::Interactive.attribution(),
                    &mut feedback,
                ),
                ("pending", Some(draft)) if draft.is_closed() => {
                    Err(Error::Conflict("composer unavailable; Queue unchanged"))
                }
                ("pending", Some(draft)) => {
                    host.pull_pending_prompt(args, &mut feedback)
                        .and_then(|text| {
                            draft
                                .send(text)
                                .map_err(|_| Error::Storage("pulled draft receiver closed"))
                        })
                }
                ("pending", None) => host.pending_command(args, &mut feedback),
                _ => Err(Error::Config("expected queue or pending".into())),
            };
            if let Err(error) = &status {
                view.change(|s| {
                    s.auxiliary_output = None;
                    s.reject_input(format!("/{line}"), error);
                });
            }
            status?;
            view.change(|s| {
                s.rejected_error = None;
                s.auxiliary_output = feedback.take_text().map(|text| ("Inputs", text));
            });
        }
        work @ (Command::Prompt(..) | Command::RunQueued(..)) => {
            let (prompt, _reader, source, recovery) = match work {
                Command::Prompt(text, reader, origin) => {
                    let source =
                        crate::PromptSource::Repeat(aw::input_history::Source::new(origin));
                    (text.clone(), reader, source, text)
                }
                Command::RunQueued(args, reader) => {
                    if !matches!(args.split_whitespace().next(), Some("run" | "run-id")) {
                        return Err(Error::Denied("expected an exact queued Input"));
                    }
                    let mut prepare = || {
                        host.verify_project()?;
                        #[cfg(feature = "routing")]
                        if host.uses_routed_prompt()? {
                            return Err(Error::Denied(
                                "queued delivery requires an exact model, not a routing strategy",
                            ));
                        }
                        host.prepare_pending_prompt(&args)
                    };
                    let (text, source) = prepare().inspect_err(|error| {
                        view.change(|s| {
                            s.auxiliary_output = None;
                            s.reject_input(format!("/pending {args}"), error);
                        });
                    })?;
                    (text, reader, source, format!("/pending {args}"))
                }
                _ => unreachable!(),
            };
            let started = std::time::Instant::now();
            view.change(|s| {
                s.busy = true;
                s.live.clear();
                s.thinking = false;
                s.turn_started = Some(started);
                s.clear_live_tools();
                s.pending_prompt = prompt.clone();
                s.rejected_error = None;
                s.auxiliary_output = None;
                s.status = "Preparing request with current account/tool grants".into();
                s.performance = None;
            });
            let selection = host
                .ensure(false, &prompt)
                .and_then(|()| host.configure_compaction(crate::compaction_cli::Command::Ensure))
                .and_then(|()| host.direct_prompt_selection());
            let selected = match selection {
                Ok(selected) => selected,
                Err(error) => {
                    host.shell_return.not_sent();
                    view.change(|s| {
                        s.pending_prompt.clear();
                        s.live.clear();
                        s.reject_input(recovery, &error);
                        s.activity(
                            "Prompt was not admitted; rejected input preserved for recovery".into(),
                        );
                    });
                    return Err(error);
                }
            };
            if host.runtime.is_none() {
                host.runtime = Some(runtime()?);
            }
            let cancel = view
                .cancel
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
                .ok_or(Error::Storage("prompt cancellation token missing"))?;
            let events = view.clone();
            let event_enabled = host.file_config.ui.show_event_notices;
            let event_registry = crate::tui::extensions::event_registry(&host.file_config.ui);
            // Host::ensure has already selected/created the real Session.
            // A first-turn Snapshot can still have session=None until refresh;
            // use the ORIGINAL bound handle to avoid mislabeling/dropping the
            // first factual rail as a transient "memory" Session.
            let event_session = host
                .persistent
                .as_ref()
                .map(|p| p.handle.session_id().to_owned())
                .unwrap_or_else(|| "memory".into());
            let turns_before = host.agent.as_ref().map_or(0, |a| a.turns().len());
            let first_delta = Arc::new(Mutex::new(None::<std::time::Duration>));
            let first_delta_events = first_delta.clone();
            #[cfg(target_os = "linux")]
            let capture = _reader.and_then(|access| observations::Capture::new(host, view, access));
            let actor = selected.identity().actor.clone();
            let binding = host
                .agent
                .as_ref()
                .and_then(|agent| agent.execution_binding())
                .cloned();
            let on_event = move |event: &AgentEvent| {
                events.change(|s| {
                    if event_enabled {
                        let session = event_session.clone();
                        if s.event_rail
                            .as_ref()
                            .is_some_and(|r| r.session() != session)
                        {
                            s.event_rail = None;
                        }
                        if s.event_rail.is_none() {
                            s.event_rail =
                                aw_ui_extension::status_events::EventRail::new(&session).ok();
                        }
                        let ctx = aw_ui_extension::Context {
                            model: s.model_label().into(),
                            profile: s.profile.clone(),
                            provider: s.provider.clone(),
                            effort: s.effort.clone(),
                            directory: s.root.clone(),
                            agent: s.session_title.clone().unwrap_or_default(),
                            branch: s.branch.clone(),
                            tools: s.tools.clone(),
                            session,
                            state: s.status.clone(),
                            session_tps: s.session_tps,
                            performance: None,
                        };
                        if let Some(rail) = &mut s.event_rail {
                            if let Some(seq) = rail.last_sequence().checked_add(1) {
                                let facts =
                                    aw::extension_status::factual_event_contexts(event, &ctx, seq);
                                for fact in facts {
                                    // Presentation errors MUST NOT change the original
                                    // paid/effect/Turn outcome or replay the event.
                                    let _ = rail.publish(&event_registry, &fact);
                                }
                            }
                        }
                    }
                    match event {
                        AgentEvent::Started { turn_id, model, .. } => {
                            s.thinking = true;
                            s.status = format!("Running turn {turn_id}");
                            s.activity(format!("turn {turn_id} started / {model}"));
                        }
                        AgentEvent::Delta { text, .. } => {
                            s.thinking = false;
                            let mut first =
                                first_delta_events.lock().unwrap_or_else(|e| e.into_inner());
                            if first.is_none() {
                                *first = Some(started.elapsed());
                            }
                            if s.live.len().saturating_add(text.len())
                                <= aw::config::MAX_OUTPUT_BYTES
                            {
                                s.live.push_str(text);
                            }
                        }
                        AgentEvent::ToolStarted { turn_id, record } => {
                            s.thinking = false;
                            s.status =
                                format!("Tool {} running", aw::presentation::tool_label(record));
                            s.observe_tool(record);
                            if let Some(owner) = &binding {
                                let view = events.clone();
                                aw_tools_adapter::wait::follow(
                                    &actor,
                                    owner,
                                    *turn_id,
                                    record,
                                    move |wait| {
                                        view.change(|s| s.live_wait = wait);
                                    },
                                );
                            }
                            s.activity(format!(
                                "tool {} started on {}",
                                aw::presentation::tool_label(record),
                                record.execution_site
                            ));
                        }
                        AgentEvent::ToolFinished { record, .. } => {
                            s.thinking = false;
                            s.observe_tool(record);
                            s.status = "Continuing turn".into();
                            s.activity(format!(
                                "tool {}: {}",
                                aw::presentation::tool_label(record),
                                crate::tui::agent_chrome::factual_tool_status(record)
                            ));
                        }
                        AgentEvent::InvocationFinished { record, .. } => {
                            s.thinking = false;
                            s.activity(format!(
                                "model invocation completed / {} / {}",
                                record.identity.actor.as_str(),
                                record.identity.account_id
                            ))
                        }
                        AgentEvent::Finished { turn } => {
                            s.thinking = false;
                            s.status = format!("Turn {}: {:?}", turn.id, turn.outcome)
                        }
                        AgentEvent::Rejected { message } => s.status = message.clone(),
                    }
                });
                Ok(())
            };
            let publisher = host.live_publisher();
            view.change(|s| s.live_input = publisher.as_ref().map(Arc::downgrade));
            let agent = host.agent.as_mut().ok_or(Error::Storage("agent missing"))?;
            let drive = async {
                if let Some(owner) = &host.agent_jobs_owner {
                    crate::queued_prompt::drive_bound(
                        owner, agent, &selected, &prompt, &source, cancel, on_event,
                    )
                    .await
                } else if matches!(source, crate::PromptSource::Queued(_)) {
                    Err(Error::Denied(
                        "queued delivery requires a saved local Agent",
                    ))
                } else {
                    agent
                        .prompt_from(
                            &selected,
                            prompt,
                            source.attribution(),
                            &aw_agent_core::TurnOptions::default(),
                            async move {
                                tokio::select! {_=cancel.cancelled()=>{},_=crate::interrupt()=>{}}
                            },
                            on_event,
                        )
                        .await
                }
            };
            #[cfg(target_os = "linux")]
            let drive = observations::Capture::drive(capture.as_ref(), drive);
            let result = host
                .runtime
                .as_ref()
                .ok_or(Error::Storage("runtime missing"))?
                .block_on(aw_tools_adapter::wait::observe(drive));
            drop(publisher);
            view.change(|s| s.live_input = None);
            host.remember_turn(&result, aw::config::TuiMode::Fullscreen);
            if let Ok(turn) = &result {
                let first = *first_delta.lock().unwrap_or_else(|e| e.into_inner());
                let stats = crate::tui::performance::PerformanceStats::from_turn(
                    turn,
                    started.elapsed(),
                    first,
                );
                host.session_performance.record(&stats);
                let session_tps = host.session_performance.average_output_tps();
                view.change(|s| {
                    s.performance = Some(stats);
                    s.session_tps = session_tps;
                });
            }
            if let Err(error) = &result {
                if host
                    .agent
                    .as_ref()
                    .is_some_and(|a| a.turns().len() == turns_before)
                {
                    view.change(|s| s.reject_input(recovery, error));
                }
            }
            #[cfg(target_os = "linux")]
            let file_activity = capture.and_then(observations::Capture::finish);
            refresh(host, view, true);
            // The completed/rejected attempt is now represented by the real
            // SDK/store history. Do not duplicate it as an additional live item.
            view.change(|s| {
                #[cfg(target_os = "linux")]
                {
                    s.file_activity = file_activity;
                }
                s.pending_prompt.clear();
                s.live.clear();
                s.thinking = false;
                s.turn_started = None;
                s.clear_live_tools();
            });
            result?;
        }
        Command::Context(command) => {
            view.change(|s| {
                s.busy = true;
                s.context_output.clear();
                s.status = "Explicit context operation; only generate invokes a model".into();
            });
            let cancel = view
                .cancel
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
                .ok_or(Error::Storage("context cancellation missing"))?;
            let result = host.context_action(command, async move {
                tokio::select! {_=cancel.cancelled()=>{},_=crate::interrupt()=>{}}
            })?;
            let text = serde_json::to_string_pretty(&result)
                .map_err(|_| Error::Storage("context output encoding failed"))?;
            if text.len() > 1024 * 1024 {
                return Err(Error::Limit(
                    "context display exceeds 1 MiB; inspect bounded ranges via CLI",
                ));
            }
            view.change(|s| {
                s.context_output = text;
                s.tree.clear();
                s.status =
                    "Context operation complete; inspect snapshot and apply explicitly".into();
            });
        }
        Command::Refresh => refresh(host, view, true),
        Command::TurnJobs(request) => {
            if let Some(check) = request.upgrade() {
                check.run(host, view);
            }
        }
        #[cfg(feature = "pipelines")]
        Command::SetSchedulePaused { expected, paused } => {
            let result = workspace_source(host).and_then(|source| {
                let (store, actor) = source.ok_or(Error::Denied("schedule State unavailable"))?;
                store.schedule_set_paused_reviewed(&actor, &expected, paused)
            });
            // Republish even on conflicts. Never retry against the new generation.
            refresh(host, view, true);
            result?;
            view.change(|s| {
                let action = if paused { "Paused" } else { "Resumed" };
                s.status = format!("{action} · {}", expected.name);
            });
        }
        Command::Tree => {
            let p = host.stored()?;
            let branches = p.branches()?;
            let nodes = p.store.tree(&p.actor, p.handle.session_id())?;
            let mut text = format!(
                "Session {}\nBranches (conversation refs, not Git):\n",
                p.handle.session_id()
            );
            for b in branches {
                text.push_str(&format!("  {} -> {} (r{})\n", b.name, b.head, b.revision));
            }
            text.push_str("\nImmutable nodes (parent -> id / kind):\n");
            for n in nodes.iter().take(2000) {
                text.push_str(&format!(
                    "{} -> {} / {} / {}\n",
                    n.parent_id.as_deref().unwrap_or("root"),
                    n.id,
                    n.kind,
                    n.actor.as_str()
                ));
                if text.len() > 256 * 1024 {
                    break;
                }
            }
            if nodes.len() > 2000 {
                text.push_str("[display limited; use --tree/export for bounded complete source]\n");
            }
            view.change(|s| s.tree = text);
        }
        Command::New => {
            if let Some(p) = &host.persistent {
                host.replace(p.new_session("New agent")?)?;
            } else if host.has_persistence() {
                return Err(Error::Denied(
                    "use the JSONL Session controller to create a new conversation",
                ));
            } else {
                host.reset_memory_session()?;
            }
            host.session_performance.clear();
            host.last_performance = None;
            view.change(|s| {
                s.pending_prompt.clear();
                s.live.clear();
                s.clear_branch_views();
                s.status = "New agent; current account/tool grants unchanged".into();
            });
            refresh(host, view, true);
        }
        Command::Title(target, edit) => {
            if matches!(edit, crate::TitleEdit::Generate) {
                view.change(|s| {
                    s.busy = true;
                    s.turn_started = Some(std::time::Instant::now());
                    s.status = "Generating Agent title · tool-free".into();
                });
            }
            let title = host.edit_title(&target, edit)?;
            view.change(|s| {
                s.status = format!("Agent title set: {}", crate::terminal::safe_text(&title))
            });
        }
        Command::SetSessionsArchived { sessions, archived } => {
            if sessions.is_empty() {
                return Ok(());
            }
            if sessions.len() > 128 {
                return Err(Error::Limit("at most 128 Sessions may be updated at once"));
            }
            if let Some(persistent) = &host.persistent {
                persistent
                    .store
                    .set_sessions_archived(&persistent.actor, &sessions, archived)?;
            } else {
                let store = host.saved_session_store()?;
                let actor = aw::sessions::actor(&host.context, false)?;
                store.set_sessions_archived(&actor, &sessions, archived)?;
            }
            let count = sessions.len();
            view.change(|s| {
                s.status = match (archived, count) {
                    (true, 1) => {
                        "Session archived for this user; durable history was retained".into()
                    }
                    (true, _) => format!(
                        "{count} Sessions archived for this user; durable history was retained"
                    ),
                    (false, 1) => "Session restored to the Sessions list".into(),
                    (false, _) => format!("{count} Sessions restored to the Sessions list"),
                };
            });
            refresh(host, view, true);
        }
        Command::Resume { session, branch } => {
            let p = if let Some(current) = &host.persistent {
                current.open_saved_session(&session, &branch)?
            } else {
                let store = host.saved_session_store()?;
                aw::sessions::PersistentSession::open_saved(
                    store,
                    aw::sessions::actor(&host.context, false)?,
                    &session,
                    &branch,
                )?
            };
            host.activate_saved_session(p)?;
            view.change(|s| {
                s.clear_branch_views();
                s.status =
                    "Loaded selected Agent using its saved directory, tool root, profile and model"
                        .into();
            });
        }
        Command::Switch(branch) => {
            let next = host.stored()?.switch_branch(&branch)?;
            host.replace(next)?;
            view.change(|s| {
                s.clear_branch_views();
                s.status = "Switched conversation branch".into();
            });
        }
        Command::Fork { name, at } => {
            let next = host.stored()?.fork(&name, at.as_deref())?;
            host.replace(next)?;
            view.change(|s| {
                s.clear_branch_views();
                s.status = "Fork created at current safe boundary; no files copied".into();
            });
        }
        Command::Checkpoint(text) => {
            let next = host.stored()?.checkpoint(&text)?;
            host.replace(next)?;
            view.change(|s| {
                s.tree.clear();
                s.status = "Explicit context checkpoint saved; no model call".into();
            });
        }
        Command::Model(model) => host.select_runtime_model(&model)?,
        Command::Think(effort) => {
            host.set_reasoning_effort(effort)?;
            view.change(|s| {
                s.effort = effort.label().into();
                s.status = format!("Thinking effort: {}", effort.label());
            });
        }
        Command::Side(question) => {
            view.change(|s| {
                s.busy = true;
                s.turn_started = Some(std::time::Instant::now());
                s.auxiliary_output = None;
                s.status = "Running BTW · tool-free and out-of-band".into();
            });
            let prompt = aw::presentation::side_prompt(&question);
            let answer = host.side_inference(&prompt)?;
            view.change(|s| {
                s.auxiliary_output = Some(("BTW", aw::presentation::safe_text(&answer)));
                s.status = "BTW answer completed · not added to Agent history".into();
            });
        }
        Command::PersistUiWake => {}
        Command::Acknowledge(note) => {
            host.ensure(false, "Inspection acknowledgement")?;
            if host.runtime.is_none() {
                host.runtime = Some(runtime()?);
            }
            host.runtime
                .as_ref()
                .ok_or(Error::Storage("runtime missing"))?
                .block_on(
                    host.agent
                        .as_mut()
                        .ok_or(Error::Storage("agent missing"))?
                        .acknowledge_reconciliation(note),
                )?;
            view.change(|s| {
                s.status = "Explicit inspection acknowledged; no rollback or expanded grants".into()
            });
        }
        Command::GitIndex(request) => {
            if view.snapshot().needs_inspection {
                return Err(Error::Denied(
                    "inspect/acknowledge earlier uncertain tool effects before index mutation",
                ));
            }
            let (review, action) = request.apply().map_err(|e| {
                Error::Config(format!(
                    "Git index action: {e}. Refresh and inspect; no automatic retry."
                ))
            })?;
            view.change(|s| {
                s.status = "Reviewed snapshot applied to index only; refresh Git to inspect".into();
                s.activity(format!(
                    "manual Git {action:?} {} / {}",
                    review.root.display(),
                    review.path_label
                ));
            });
        }
        Command::Stop => {}
    }
    Ok(())
}

#[cfg(test)]
mod publication_benchmarks;

#[cfg(test)]
mod branch_reader_tests {
    use super::*;
    use crate::{config, resources_cli::SessionStoreBackendArg, PromptSource};
    use aw::context::ExecutionContext;
    use std::{path::Path, time::Duration};

    fn host(root: &Path, backend: SessionStoreBackendArg) -> Host {
        let mut profile = config::builtins().remove("llama").unwrap();
        profile.model = Some("fixture".into());
        profile.models = vec!["fixture".into()];
        Host::new(
            config::Settings {
                profile_name: "llama".into(),
                profile,
                system_prompt: String::new(),
                request_timeout: Duration::from_secs(2),
                idle_timeout: Duration::from_secs(2),
                max_output_bytes: 1024,
            },
            Default::default(),
            Default::default(),
            Default::default(),
            None,
            ExecutionContext::capture(root).unwrap(),
            aw::LocalToolOptions::new(root, aw::ToolMode::Off),
            false,
            aw::ToolMode::Off,
            32,
            4,
            64,
            1,
            3600,
            None,
            None,
            Some(root.join("state")),
            backend,
            None,
            #[cfg(feature = "jsonl")]
            None,
            #[cfg(feature = "jsonl")]
            None,
            None,
            None,
            None,
            None,
        )
    }

    fn seed(root: &Path) -> (String, String, String) {
        let mut host = host(root, SessionStoreBackendArg::Sqlite);
        let store = host.sqlite_store().unwrap();
        let actor = aw::sessions::actor(&host.context, false).unwrap();
        let binding = aw::sessions::binding(&host.settings, &host.context, &host.tools).unwrap();
        let (session, branch) = store.create(&actor, "Saved fixture", binding).unwrap();
        (store.store_id().unwrap(), session.id, branch.id)
    }

    fn projection(host: &Host) -> Projection {
        let (tick, _) = watch::channel(0);
        Projection {
            data: Arc::new(Mutex::new(Snapshot::new(host))),
            tick,
            cancel: Arc::new(Mutex::new(None)),
            branch_reader: Arc::new(Mutex::new(None)),
        }
    }

    fn prompt_host(root: &Path, bound: bool) -> Result<(Host, Projection)> {
        use aw_agent_core::{CompletionFuture, CompletionMeta, DeltaSink, Message, Provider};

        struct Reply(&'static str);
        impl Provider for Reply {
            fn stream<'a>(
                &'a self,
                _: &'a [Message],
                _: &'a str,
                sink: &'a mut DeltaSink<'_>,
            ) -> CompletionFuture<'a> {
                Box::pin(async move {
                    sink(self.0)?;
                    Ok(CompletionMeta {
                        finish_reason: "stop".into(),
                        ..Default::default()
                    })
                })
            }
        }

        let mut host = host(root, SessionStoreBackendArg::Sqlite);
        host.state_dir = None;
        host.settings.profile.base_url = "http://127.0.0.1:1/v1".into();
        if bound {
            host.persistent = Some(aw::sessions::PersistentSession::create(
                aw_store::SessionStore::in_memory()?,
                aw::sessions::actor(&host.context, false)?,
                aw::sessions::binding(&host.settings, &host.context, &host.tools)?,
                "fixture",
            )?);
        }
        host.ensure(false, "fixture")?;
        let agent = host.agent.as_ref().unwrap();
        let default = host.settings.profile_name.as_str();
        for (id, answer) in [(default, "fallback"), ("alternate", "selected")] {
            agent.register_provider_account(
                aw::AccountDescriptor::personal(
                    id,
                    agent.actor().clone(),
                    "local",
                    ["fixture".into()],
                ),
                Arc::new(Reply(answer)),
            )?;
        }
        let view = projection(&host);
        view.set_cancel(Some(CancellationToken::new()));
        Ok((host, view))
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn prompt_observes_resolved_batch_nodes_only_for_the_bound_reader() -> Result<()> {
        use crate::workspace::files::{Browser, Content, Grant};
        use aw_agent_core::{
            CompletionFuture, CompletionMeta, DeltaSink, Message, ModelFuture, ModelReply,
            Provider, Role, ToolCall, ToolSpec,
        };
        use aw_workspace::ScopeId;

        struct Read;
        impl Provider for Read {
            fn supports_tools(&self) -> bool {
                true
            }
            fn stream<'a>(
                &'a self,
                _: &'a [Message],
                _: &'a str,
                _: &'a mut DeltaSink<'_>,
            ) -> CompletionFuture<'a> {
                Box::pin(async { Err(Error::Protocol("expected tool request")) })
            }
            fn stream_tools<'a>(
                &'a self,
                messages: &'a [Message],
                _: &'a str,
                _: &'a [ToolSpec],
                sink: &'a mut DeltaSink<'_>,
            ) -> ModelFuture<'a> {
                Box::pin(async move {
                    let done = messages.last().is_some_and(|m| m.role == Role::Tool);
                    let mut reply = ModelReply {
                        meta: CompletionMeta {
                            finish_reason: if done { "stop" } else { "tool_calls" }.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    if done {
                        sink("done")?;
                    } else {
                        reply.tool_calls.push(ToolCall {
                            id: "parent".into(),
                            name: "batch".into(),
                            arguments: serde_json::json!({"ops":[["read",{"path":"alias"}]]}),
                        });
                    }
                    Ok(reply)
                })
            }
        }

        let base = crate::test_support::temp_dir("workspace-observed-batch");
        let root = base.join("files");
        std::fs::create_dir(&root)?;
        std::fs::write(root.join("actual"), "not retained in Activity")?;
        std::os::unix::fs::symlink("actual", root.join("alias"))?;
        let mut host = host(&base, SessionStoreBackendArg::Sqlite);
        host.tools = aw::LocalToolOptions::new(&root, aw::ToolMode::ReadOnly);
        host.tools.selected_tools = vec!["read".into(), "batch".into()];
        host.settings.profile.base_url = "http://127.0.0.1:1/v1".into();
        host.ensure(false, "observed files")?;
        let agent = host.agent.as_ref().unwrap();
        agent.register_provider_account(
            aw::AccountDescriptor::personal(
                &host.settings.profile_name,
                agent.actor().clone(),
                "local",
                ["fixture".into()],
            ),
            Arc::new(Read),
        )?;
        // Model a saved tool root below launch. The parent alone cannot
        // supply the reader; explicitly open the folder via the Files worker.
        let mut scopes = Scopes::new(base.clone())?;
        let view = projection(&host);
        let initial = view.snapshot();
        assert!(initial.observation_reader(&scopes).is_none());
        let mut browser = Browser::new(crate::workspace::background::Executor::new()?);
        let mut open = || -> Result<Grant> {
            browser.authorize(1, root.clone())?;
            let response = browser.replies.blocking_recv().unwrap();
            let Content::Authorized(grant) = response.result.unwrap() else {
                panic!("expected Files grant")
            };
            Ok(grant)
        };
        let added = scopes.install(open()?)?;
        let reader = &initial.observation_reader(&scopes).unwrap();
        assert_eq!(reader.scope_id(), &added);
        view.set_cancel(Some(CancellationToken::new()));
        execute(
            &mut host,
            &view,
            Command::Prompt(
                "inspect".into(),
                Some(reader.clone()),
                aw::input_history::Origin::Human,
            ),
        )?;
        // Direct execute omits the worker's return to idle.
        view.change(|s| s.busy = false);
        let s = view.snapshot();
        assert_eq!(
            s.inputs
                .recall(&s.turns, aw::input_history::View::UserMessages, 1),
            ["inspect"]
        );
        let history = s.file_activity.clone().expect("local drive");
        let launch = scopes.access(&ScopeId::launch()).unwrap();
        assert!(history.visible(&s, &launch).is_none());
        let duplicate = scopes.install(open()?)?;
        assert!(initial.observation_reader(&scopes).is_none());
        assert!(s.observation_reader(&scopes).unwrap().same_binding(reader));
        assert!(history
            .visible(&s, &scopes.access(&duplicate).unwrap())
            .is_none());
        let (bound, activity) = s.observations(&scopes).expect("same selection");
        assert!(reader.same_binding(bound));
        let (path, timeline) = activity.paths().next().expect("resolved read");
        let touch = &timeline.events[0].touch;
        assert_eq!(
            (path, touch.turn, touch.call.as_str()),
            ("actual", s.turns[0].id, "parent")
        );
        assert_eq!(touch.node.as_ref().unwrap().coordinate, 1);
        let check = Arc::new(turn_jobs::Check::new(&s, 0));
        execute(&mut host, &view, Command::TurnJobs(Arc::downgrade(&check)))?;
        let page = check
            .page
            .get()
            .unwrap()
            .as_ref()
            .expect("bound finite owner");
        assert!(page.jobs.is_empty(), "synchronous success stays hidden");
        assert!(!check.has_next());
        let stale = Arc::new(turn_jobs::Check::new(&s, 0));
        refresh(&mut host, &view, false);
        execute(&mut host, &view, Command::TurnJobs(Arc::downgrade(&stale)))?;
        assert!(
            matches!(stale.page.get(), Some(None)),
            "same Turn number, replaced history"
        );
        assert!(!format!("{history:?}").contains("not retained"));
        let other = Scopes::new(root.clone())?
            .access(&ScopeId::launch())
            .unwrap();
        assert!(history.visible(&s, &other).is_none());
        assert!(history.inspect_edits(&other, Some(0), || true).is_none());
        assert!(history.inspect_edits(reader, Some(0), || false).is_none());
        // A successful Batch read is Touched, not a candidate for a version read.
        assert!(history
            .inspect_edits(reader, Some(0), || true)
            .unwrap()
            .paths
            .is_empty());
        let mut wrong = s.clone();
        wrong.actor = "other".into();
        assert!(history.visible(&wrong, reader).is_none());
        wrong = s.clone();
        wrong.agent_root = None;
        assert!(history.visible(&wrong, reader).is_none());
        wrong = s.clone();
        wrong.branch_id = Some("other".into());
        assert!(history.visible(&wrong, reader).is_none());
        wrong.clear_branch_views();
        assert!(wrong.file_activity.is_none());

        std::fs::rename(&root, base.join("original"))?;
        std::fs::create_dir(&root)?;
        refresh(&mut host, &view, false);
        assert!(history.visible(&view.snapshot(), reader).is_none());
        assert!(history.inspect_edits(reader, Some(0), || true).is_none());
        assert!(observations::Capture::new(&host, &view, reader.clone()).is_none());

        std::fs::rename(&root, base.join("replacement"))?;
        std::fs::rename(base.join("original"), &root)?;
        assert!(s.observations(&scopes).is_some());
        scopes.rebind(&added, open()?)?;
        assert!(!reader.is_valid());
        assert!(s.observations(&scopes).is_none());
        assert!(history.inspect_edits(reader, None, || true).is_none());
        Ok(())
    }

    #[test]
    fn prompt_checks_pending_compaction_before_dispatch() -> Result<()> {
        let root = crate::test_support::temp_dir("workspace-prompt-method");
        let (mut host, view) = prompt_host(&root, false)?;
        let next = host.agent.as_ref().unwrap().next_turn_id();
        host.initial_compaction = Some("summary".into());
        let result = execute(
            &mut host,
            &view,
            Command::Prompt("draft".into(), None, Default::default()),
        );
        assert!(
            matches!(
                result,
                Err(Error::Unavailable("compaction method not installed"))
            ),
            "{result:?}"
        );
        assert_eq!(view.snapshot().rejected_prompt, "draft");
        assert_eq!(host.initial_compaction.as_deref(), Some("summary"));
        assert_eq!(host.agent.as_ref().unwrap().next_turn_id(), next);

        host.initial_compaction = Some("recent".into());
        execute(
            &mut host,
            &view,
            Command::Prompt("draft".into(), None, Default::default()),
        )?;
        assert!(host.initial_compaction.is_none());
        let agent = host.agent.as_ref().unwrap();
        let choice = agent
            .compaction_choice(&agent.default_selection()?)?
            .unwrap();
        assert_eq!(choice.active, "recent");
        assert!(!choice.inherited);
        std::fs::remove_dir(root)?;
        Ok(())
    }

    #[test]
    fn prompt_preserves_draft_on_missing_account_then_uses_explicit_selection() -> Result<()> {
        let root = crate::test_support::temp_dir("workspace-prompt-account");
        let (mut host, view) = prompt_host(&root, false)?;
        let draft = "keep this\ninput";
        host.account_selector = Some("missing".into());
        let missing = execute(
            &mut host,
            &view,
            Command::Prompt(draft.into(), None, Default::default()),
        );
        let rejected = view.snapshot();

        host.account_selector = Some("alternate".into());
        execute(
            &mut host,
            &view,
            Command::Prompt(draft.into(), None, Default::default()),
        )?;
        let sent = view.snapshot();
        let turn = sent.turns.last().unwrap();
        assert_eq!(turn.answer, "selected", "missing selector: {missing:?}");
        assert!(matches!(missing, Err(Error::Denied(_))));
        assert_eq!(rejected.rejected_revision, 1);
        assert_eq!(rejected.rejected_prompt, draft);
        assert!(rejected.rejected_error.is_some());
        assert!(rejected.pending_prompt.is_empty() && rejected.turns.is_empty());
        assert_eq!(sent.turns.len(), 1);
        assert_eq!(turn.prompt, draft);
        assert_eq!(turn.outcome, aw_agent_core::Outcome::Completed);
        assert_eq!(turn.invocations.len(), 1);
        assert_eq!(turn.invocations[0].identity.account_id, "alternate");
        std::fs::remove_dir(root)?;
        Ok(())
    }

    #[test]
    fn prompt_rejects_an_alternate_account_before_bound_actor_submission() -> Result<()> {
        let root = crate::test_support::temp_dir("workspace-bound-prompt");
        let (mut host, view) = prompt_host(&root, true)?;
        let agent = host.agent.as_ref().unwrap();
        let binding = agent.execution_binding().unwrap();
        let id = aw::actor_owner::Service::bound_text_request_id(
            binding.session_id(),
            binding.branch_id(),
            agent.next_turn_id(),
            "draft",
        );
        host.account_selector = Some("alternate".into());
        let result = execute(
            &mut host,
            &view,
            Command::Prompt("draft".into(), None, Default::default()),
        );
        assert!(matches!(result, Err(Error::Denied(_))));
        assert_eq!(view.snapshot().rejected_prompt, "draft");

        let send = |host: &mut Host| {
            host.prompt_prepared_with(
                "draft".into(),
                PromptSource::Rendered,
                CancellationToken::new(),
                |_| Ok(()),
            )
        };
        assert!(matches!(send(&mut host), Err(Error::Denied(_))));
        assert!(host.agent.as_ref().unwrap().turns().is_empty());
        assert!(matches!(
            host.agent_jobs_owner.as_ref().unwrap().fact(&id),
            Err(Error::Denied("Actor Input admission not found"))
        ));

        // The same draft and Turn ID are usable under the bound registration.
        host.account_selector = Some(host.settings.profile_name.clone());
        assert_eq!(send(&mut host)?.answer, "fallback");
        std::fs::remove_dir(root)?;
        Ok(())
    }

    #[cfg(feature = "routing")]
    #[test]
    fn main_routes_preserve_the_bound_registration_before_actor_input() -> Result<()> {
        use aw_routing::{RoutingMode, RoutingStrategyDefinition, RoutingTargetRef};

        let root = crate::test_support::temp_dir("workspace-bound-route");
        let (mut host, _) = prompt_host(&root, true)?;
        let mut profile = host.settings.profile.clone();
        profile.models.push("sibling".into());
        let destination = aw::sessions::destination_fingerprint(&profile)?;
        let target = |id: &str, account: &str, model: &str| RoutingTargetRef {
            id: id.into(),
            account_id: account.into(),
            model: model.into(),
            destination_fingerprint: destination.clone(),
            description: String::new(),
        };
        let working = target("working", "llama", "fixture");
        let alternate = target("alternate", "alternate", "fixture");
        let sibling = target("sibling", "llama", "sibling");
        host.file_config
            .profiles
            .insert("llama".into(), profile.clone());
        host.file_config
            .profiles
            .insert("alternate".into(), profile.clone());
        host.routing_enabled = true;
        let saved = host.persistent.clone().unwrap();
        let owner = host.agent_jobs_owner.clone().unwrap();
        let (actor, session, branch, _, epoch) = owner.bound_peer_scope();
        let agent = host.agent.as_ref().unwrap();
        let reference = agent
            .execution_binding()
            .unwrap()
            .canonical_ref()
            .to_owned();
        let next = agent.next_turn_id();
        let original = agent.default_selection()?;
        let other = agent
            .provider_accounts()
            .select(agent.actor(), "alternate", "fixture")?;
        let id = aw::actor_owner::Service::bound_text_request_id(session, branch, next, "draft");
        let mut strategy = RoutingStrategyDefinition {
            name: "main-route".into(),
            role: "main".into(),
            mode: RoutingMode::Fixed,
            fixed_target: None,
            classifier: None,
            candidates: vec![working, alternate, sibling],
        };
        let send = |host: &mut Host, strategy: &RoutingStrategyDefinition| {
            let route = saved
                .store
                .routing_strategy_define(&saved.actor, strategy.clone())?;
            host.routing.selector = Some(route.strategy_id);
            host.prompt_prepared_with(
                "draft".into(),
                PromptSource::Rendered,
                CancellationToken::new(),
                |_| Ok(()),
            )
        };
        for target_id in [Some("alternate"), Some("sibling"), None] {
            strategy.fixed_target = target_id.map(str::to_owned);
            if target_id.is_none() {
                strategy.mode = RoutingMode::RouteOnce;
                strategy.classifier = Some(target("judge", "llama", "fixture"));
            }
            let result = send(&mut host, &strategy);
            assert!(
                matches!(
                    result,
                    Err(Error::Denied(
                        "selected provider differs from legacy bound Agent identity"
                    ))
                ),
                "{:?}",
                result.as_ref().err()
            );
            assert!(matches!(
                owner.fact(&id),
                Err(Error::Denied("Actor Input admission not found"))
            ));
            assert!(host.last_route_operation.is_none());
            original.revalidate()?;
            other.revalidate()?;
            let agent = host.agent.as_ref().unwrap();
            assert!(agent.turns().is_empty());
            assert_eq!(agent.next_turn_id(), next);
        }
        // Only the fixed target matters; the other candidates need not match.
        strategy.mode = RoutingMode::Fixed;
        strategy.fixed_target = Some("working".into());
        strategy.classifier = None;
        let store = &saved.store;
        let rev = store.agent_get(actor, &reference)?.rev;
        let held =
            store.agent_admission(actor, &reference, aw_store::AgentAdmission::Held, Some(rev))?;
        assert!(matches!(
            send(&mut host, &strategy),
            Err(Error::Denied("Agent admission is held"))
        ));
        assert!(host.last_route_operation.is_none());
        store.agent_admission(
            actor,
            &reference,
            aw_store::AgentAdmission::Open,
            Some(held.rev),
        )?;
        let turn = send(&mut host, &strategy)?;
        assert_eq!(turn.id, next);
        assert_eq!(turn.answer, "fallback");
        original.revalidate()?;
        let op = saved
            .store
            .routing_operation(&saved.actor, host.last_route_operation.as_deref().unwrap())?;
        assert_eq!(op.working_identity.as_ref(), Some(original.identity()));
        assert!(op.consumed_at.is_some());

        // Inspect the consumed target without arming another attempt.
        let retry = host.retry_selection(&saved, original.identity(), Some(&op.id))?;
        assert!(
            retry.same_selection(&original),
            "retry changed the installed provider"
        );
        original.revalidate()?;

        // A newly pinned saved destination is not the running Agent's.
        let moved = host.file_config.profiles.get_mut("llama").unwrap();
        moved.base_url = "http://127.0.0.1:2/v1".into();
        strategy.candidates.truncate(1);
        strategy.candidates[0].destination_fingerprint =
            aw::sessions::destination_fingerprint(moved)?;
        assert!(matches!(
            send(&mut host, &strategy),
            Err(Error::Conflict(
                "routing target differs from the active provider destination"
            ))
        ));
        assert!(host.last_route_operation.is_none());
        original.revalidate()?;

        // Even a valid fixed route cannot be consumed with an outstanding Input.
        host.file_config.profiles.insert("llama".into(), profile);
        strategy.candidates[0].destination_fingerprint = destination;
        let agent = host.agent.as_ref().unwrap();
        let pending =
            aw::actor_owner::Service::attach_for_agent(store.clone(), session, branch, agent)?
                .submit_bound_text(agent, "waiting")?;
        assert!(matches!(
            send(&mut host, &strategy),
            Err(Error::Conflict(
                "an unsettled Actor Input blocks automatic replay"
            ))
        ));
        assert!(host.last_route_operation.is_none());

        // The undriven owner is gone. Inspection settles custody, not ID reuse.
        let id = &pending.admission.request_id;
        let inspected = store.actor_input_inspect(
            actor,
            session,
            id,
            epoch,
            "owner dropped before dispatch",
        )?;
        assert!(matches!(
            host.prompt_prepared_with(
                "waiting".into(),
                PromptSource::Rendered,
                CancellationToken::new(),
                |_| Ok(())
            ),
            Err(Error::Conflict(
                "Agent Input already exists or is uncertain; inspect before retry"
            ))
        ));
        assert!(host.last_route_operation.is_none());
        assert_eq!(send(&mut host, &strategy)?.id, pending.admission.turn_id);
        assert_eq!(owner.fact(id)?, inspected);
        std::fs::remove_dir(root)?;
        Ok(())
    }

    fn lose_response(host: &mut Host, prompt: String, source: PromptSource) -> Result<()> {
        fail_opening(host, prompt, source, false)
    }

    fn fail_opening(
        host: &mut Host,
        prompt: String,
        source: PromptSource,
        refused: bool,
    ) -> Result<()> {
        use aw_agent_core::{CompletionFuture, DeltaSink, Message, Provider};

        struct Lost(bool);
        impl Provider for Lost {
            fn stream<'a>(
                &'a self,
                _: &'a [Message],
                _: &'a str,
                _: &'a mut DeltaSink<'_>,
            ) -> CompletionFuture<'a> {
                Box::pin(async move {
                    Err(if self.0 {
                        Error::BeforeDispatch("refused")
                    } else {
                        Error::Transport("lost response")
                    })
                })
            }
        }

        let agent = host.agent.as_ref().unwrap();
        agent.register_provider_account(
            aw::AccountDescriptor::personal(
                "llama",
                agent.actor().clone(),
                "local",
                ["fixture".into(), "small".into()],
            ),
            Arc::new(Lost(refused)),
        )?;
        let turn = host.prompt_with(prompt, source, CancellationToken::new(), |_| Ok(()))?;
        assert_eq!(turn.outcome, aw::conversation::Outcome::Failed);
        Ok(())
    }

    #[test]
    fn scheduled_retry_binds_new_operations_without_retrying_uncertain_calls() -> Result<()> {
        let root = crate::test_support::temp_dir("scheduled-opening");
        let (mut host, _) = prompt_host(&root, true)?;
        let retry = &mut host.file_config.model_policy.organization.scheduled_retry;
        retry.autonomous = Some(true);
        retry.max_attempts = Some(3);
        retry.max_elapsed_ms = Some(60_000);
        retry.initial_ms = Some(1200);
        retry.maximum_ms = Some(2400);
        retry.periodic_ms = Some(4000);
        let saved = host.stored()?.clone();
        saved.apply_with_retry(host.agent.as_mut().unwrap(), &host.file_config)?;
        fail_opening(&mut host, "refused".into(), PromptSource::Interactive, true)?;
        let due = saved.handle.pending_retries(1)?.remove(0);
        assert_eq!((due.next_attempt, due.unknown_attempts), (2, 0));
        assert!(saved
            .handle
            .claim_pending_retry(1, "early", due.due_at - 1)?
            .is_none());
        let claim = saved
            .handle
            .claim_pending_retry(1, "ready", due.due_at)?
            .unwrap();
        let op = claim.operation();
        assert_eq!(op.retry_policy.periodic_ms, Some(4000));
        assert_eq!(op.retry_policy.max_attempts, 3);
        assert_eq!(op.retry_policy.max_elapsed_ms, Some(60_000));
        assert!(!op.retry_policy.retry_unknown);
        saved.store.abandon_retry_claim(&saved.actor, &claim)?;
        saved.handle.stop_pending_retry(1)?;
        lose_response(&mut host, "uncertain".into(), PromptSource::Interactive)?;
        assert!(saved.handle.pending_retries(1)?.is_empty());
        Ok(())
    }

    #[test]
    fn due_retry_claim_runs_only_the_latest_failed_opening_in_its_original_lineage() -> Result<()> {
        let root = crate::test_support::temp_dir("bound-due-retry");
        let (mut host, _) = prompt_host(&root, true)?;
        let saved = host.stored()?.clone();
        saved.handle.configure_next_retry(aw_store::RetryPolicy {
            mode: aw_store::RetryMode::Autonomous,
            restart: Default::default(),
            max_attempts: 2,
            max_elapsed_ms: None,
            retry_unknown: true,
            initial_backoff_ms: 0,
            max_backoff_ms: 0,
            periodic_ms: None,
        })?;
        lose_response(&mut host, "keep input".into(), PromptSource::Interactive)?;
        let due = saved.handle.pending_retries(1)?.remove(0);
        assert_eq!(due.next_attempt, 2);
        for (max_attempts, autonomous) in [(Some(1), None), (None, Some(false))] {
            let limits = &mut host
                .file_config
                .model_policy
                .organization
                .scheduled_retry_limits;
            limits.max_attempts = max_attempts;
            limits.autonomous = autonomous;
            assert!(host.prepare_pending_prompt("retry 1").is_err());
            assert_eq!(saved.handle.pending_retries(1)?, std::slice::from_ref(&due));
            assert_eq!(saved.branches()?.len(), 1);
        }
        // A released claim would restore the wait but leave a claim event.
        assert!(!saved
            .store
            .commit_events_after(&saved.actor, 0, 128)?
            .iter()
            .any(|event| event.kind == "llm.retry_claimed"));
        host.file_config
            .model_policy
            .organization
            .scheduled_retry_limits = Default::default();
        // The default preference alone must not veto the SDK's autonomous policy.
        assert!(!host.file_config.scheduled_retry_settings()?.autonomous);
        assert!(host.prepare_pending_prompt("retry 2").is_err());
        host.select_runtime_model("small")?;
        assert!(matches!(
            host.prepare_pending_prompt("retry 1"),
            Err(Error::Denied(_))
        ));
        assert_eq!(saved.handle.pending_retries(1)?, [due]);
        assert_eq!(saved.branches()?.len(), 1);
        host.select_runtime_model("fixture")?;
        // A resumed terminal can have the saved handle but no loaded Agent.
        host.agent = None;
        let (text, source) = host.prepare_pending_prompt("retry 1")?;
        assert_eq!(text, "keep input");
        assert!(saved.handle.pending_retries(1)?[0].claimed);
        assert_eq!(
            source.attribution().origin(),
            aw::input_history::Origin::Human
        );
        let PromptSource::DueRetry(due) = &source else {
            panic!("expected a claimed retry")
        };
        let id = due.claim.operation().id.clone();
        lose_response(&mut host, text, source)?;
        let op = saved.store.durable_operation(&saved.actor, &id)?;
        assert_eq!((op.attempts, op.unknown_attempts), (2, 2));
        assert!(saved.handle.pending_retries(1)?.is_empty());
        assert!(host.prepare_pending_prompt("retry 2").is_err());
        assert_eq!(saved.branches()?.len(), 2);
        drop(host);
        std::fs::remove_dir(root)?;
        Ok(())
    }

    #[test]
    fn refused_retry_does_not_capture_the_next_identical_prompt() -> Result<()> {
        let root = crate::test_support::temp_dir("bound-retry-preflight");
        let (mut host, _) = prompt_host(&root, true)?;
        let prompts = root.join(".agents/prompts");
        std::fs::create_dir_all(&prompts)?;
        let template = prompts.join("review.md");
        let approved = "Review {{input}}";
        std::fs::write(&template, approved)?;
        let project = aw::project_resources::Catalog::scan(&root, &root)?;
        host.resource_config_path = Some(root.join("fixture.toml"));
        project.trust(host.resource_config_path.as_deref())?;
        host.project = Some(project);
        host.resources.template = Some("review".into());
        lose_response(&mut host, "draft".into(), PromptSource::Input)?;

        // A known refusal must not switch away from the failed Turn.
        std::fs::write(&template, "changed")?;
        assert!(matches!(
            host.prepare_durable_retry(),
            Err(Error::Denied(_))
        ));
        assert_eq!(host.stored()?.branches()?.len(), 1);
        std::fs::write(&template, approved)?;
        let retry = host.prepare_durable_retry()?.unwrap();
        assert_eq!(retry.prompt, "Review draft");

        // The approved snapshot can also change after the fork.
        std::fs::write(&template, "changed again")?;
        assert!(matches!(
            lose_response(
                &mut host,
                retry.prompt,
                PromptSource::DurableRetry(retry.id.clone(), Default::default())
            ),
            Err(Error::Denied(_))
        ));
        std::fs::write(&template, approved)?;
        let turn = host.prompt_with(
            "draft".into(),
            PromptSource::Input,
            CancellationToken::new(),
            |_| Ok(()),
        )?;
        assert_eq!(turn.prompt, "Review draft");
        let saved = host.stored()?;
        let prior = saved.store.durable_operation(&saved.actor, &retry.id)?;
        assert_eq!((prior.attempts, prior.unknown_attempts), (1, 1));
        let fresh = saved
            .store
            .interactive_retry_for_turn(&saved.actor, saved.handle.session_id(), turn.id)?
            .unwrap();
        assert_ne!(fresh.id, retry.id);
        assert_eq!(fresh.attempts, 1);
        drop(host);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn durable_retry_refuses_an_exhausted_turn_despite_an_older_matching_hint() -> Result<()> {
        let root = crate::test_support::temp_dir("bound-retry-exhausted");
        let (mut host, _) = prompt_host(&root, true)?;
        let saved = host.stored()?.clone();
        lose_response(&mut host, "draft".into(), PromptSource::Input)?;

        saved.handle.configure_next_retry(aw_store::RetryPolicy {
            max_attempts: 1,
            ..Default::default()
        })?;
        lose_response(&mut host, "draft".into(), PromptSource::Input)?;
        let earlier = saved
            .store
            .interactive_retry_for_turn(&saved.actor, saved.handle.session_id(), 1)?
            .unwrap();
        // Ok(None) would let /retry submit the failed prompt as a fresh request.
        assert!(matches!(host.prepare_durable_retry(), Err(Error::Limit(_))));
        assert_eq!(saved.branches()?.len(), 1);

        lose_response(&mut host, "draft".into(), PromptSource::Input)?;
        let retry = host.prepare_durable_retry()?.unwrap();
        assert_eq!((retry.prompt.as_str(), retry.attempts), ("draft", 1));
        assert_ne!(retry.id, earlier.id);
        assert_eq!(saved.branches()?.len(), 2);
        std::fs::remove_dir(root)?;
        Ok(())
    }

    #[test]
    fn unsettled_input_blocks_retry_before_the_fork() -> Result<()> {
        let root = crate::test_support::temp_dir("bound-retry-input");
        let (mut host, _) = prompt_host(&root, true)?;
        lose_response(&mut host, "draft".into(), PromptSource::Input)?;
        let owner = host.agent_jobs_owner.clone().unwrap();
        let pending = owner.submit_bound_text(host.agent.as_ref().unwrap(), "waiting")?;

        assert!(matches!(
            host.prepare_durable_retry(),
            Err(Error::Conflict(
                "an unsettled Actor Input blocks automatic replay"
            ))
        ));
        assert_eq!(host.stored()?.branches()?.len(), 1);
        assert_eq!(owner.fact(&pending.admission.request_id)?, pending);
        std::fs::remove_dir(root)?;
        Ok(())
    }

    #[test]
    fn durable_retry_checks_the_live_model_before_each_fork() -> Result<()> {
        let root = crate::test_support::temp_dir("bound-retry");
        let (mut host, _) = prompt_host(&root, true)?;
        let saved = host.stored()?.clone();
        lose_response(&mut host, "draft".into(), PromptSource::Input)?;
        let op = saved
            .store
            .interactive_retry_for_turn(&saved.actor, saved.handle.session_id(), 1)?
            .unwrap();
        host.select_runtime_model("small")?;
        assert!(matches!(
            host.prepare_durable_retry(),
            Err(Error::Denied(_))
        ));
        assert_eq!(saved.branches()?.len(), 1);

        host.select_runtime_model("fixture")?;
        // Fail Agent construction after the durable fork, before admission.
        host.pre_dispatch_retries = Some(3);
        assert!(matches!(
            host.prepare_durable_retry(),
            Err(Error::Config(_))
        ));
        assert_eq!(saved.branches()?.len(), 2);
        host.pre_dispatch_retries = None;
        let retry = host.prepare_durable_retry()?.unwrap();
        assert_eq!(retry.attempts, 1);
        lose_response(
            &mut host,
            retry.prompt,
            PromptSource::DurableRetry(retry.id, Default::default()),
        )?;
        // The original Turn cannot offer the new attempt's retry.
        assert!(saved
            .store
            .interactive_retry_for_turn(&saved.actor, saved.handle.session_id(), 1,)
            .is_err());
        // Another lost response must not collide with the first retry branch.
        assert_eq!(host.prepare_durable_retry()?.unwrap().id, op.id);
        assert_eq!(saved.branches()?.len(), 4);
        let op = saved.store.durable_operation(&saved.actor, &op.id)?;
        assert_eq!((op.attempts, op.unknown_attempts), (2, 2));
        assert_eq!(host.stored()?.handle.branch()?.head, op.origin_head);
        std::fs::remove_dir(root)?;
        Ok(())
    }

    #[test]
    fn new_clears_pending_memory_session_policy_and_compaction() {
        let root = crate::test_support::temp_dir("workspace-memory-new");
        let mut host = host(&root, SessionStoreBackendArg::Sqlite);
        host.state_dir = None;
        host.model_policy_command(Some(r#"{"max_tokens":128}"#), &mut Default::default())
            .unwrap();
        host.initial_compaction = Some("recent".into());
        assert!(host.settings.profile.session_policy().is_some());
        assert!(host.agent.is_none());
        let view = projection(&host);

        execute(&mut host, &view, Command::New).unwrap();

        assert!(host.settings.profile.session_policy().is_none());
        assert!(host.initial_compaction.is_none());
        assert!(host.agent.is_none());
        assert!(host.persistent.is_none());
        std::fs::remove_dir(root).unwrap();
    }

    #[cfg(feature = "jsonl")]
    #[test]
    fn new_rejects_a_dormant_jsonl_session_without_resetting_it() -> Result<()> {
        use aw::sessions;

        // The inline Agent can hand off a saved Session before its first prompt.
        let root = crate::test_support::temp_dir("workspace-jsonl-new");
        let mut host = host(&root, SessionStoreBackendArg::Jsonl);
        let saved = sessions::JsonlPersistentSession::create(
            sessions::jsonl_store(host.state_dir.as_deref().unwrap())?,
            sessions::actor(&host.context, false)?,
            sessions::binding(&host.settings, &host.context, &host.tools)?,
            "original",
        )?;
        let id = saved.session_id().to_owned();
        host.replace_jsonl(saved)?;
        host.model_policy_command(Some(r#"{"max_tokens":128}"#), &mut Default::default())?;
        let policy = host.settings.profile.session_policy().cloned().unwrap();
        host.initial_compaction = Some("recent".into());
        let view = projection(&host);
        assert!(host.agent.is_none() && host.runtime.is_none());

        assert!(matches!(
            execute(&mut host, &view, Command::New),
            Err(Error::Denied(_))
        ));
        assert_eq!(host.jsonl_stored()?.session_id(), id);
        assert_eq!(host.jsonl_stored()?.list()?.len(), 1);
        assert_eq!(host.settings.profile.session_policy(), Some(&policy));
        assert_eq!(host.initial_compaction.as_deref(), Some("recent"));
        assert!(host.agent.is_none() && host.runtime.is_none());
        assert!(host.persistent.is_none() && host.sqlite_store.is_none());
        drop(host);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn model_setters_check_the_candidate_before_changing_the_selection() {
        let root = crate::test_support::temp_dir("memory-model-setters");
        let mut host = host(&root, SessionStoreBackendArg::Sqlite);
        host.state_dir = None;
        let flash = "gemini-2.5-flash";
        let lite = "gemini-2.5-flash-lite";
        let pro = "gemini-2.5-pro";
        let mut profile = config::Profile::for_endpoint(
            config::ProviderKind::Gemini,
            "http://127.0.0.1:1/v1beta",
        );
        profile.model = Some(flash.into());
        profile.models = vec![lite.into(), pro.into()];
        profile.policy.exclude.push(pro.into());
        profile.options = Some(config::GenerationOptions::Gemini {
            thinking_budget: 128,
        });
        host.settings.profile_name = "fixture".into();
        host.settings.profile = profile;
        host.initial_compaction = Some("recent".into());
        let view = projection(&host);

        assert!(matches!(
            aw::headless::Driver::set_model(&mut host, lite),
            Err(Error::Config(_))
        ));
        assert!(matches!(
            execute(&mut host, &view, Command::Model(pro.into())),
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            execute(&mut host, &view, Command::Model(lite.into())),
            Err(Error::Config(_))
        ));
        assert_eq!(host.settings.profile.model.as_deref(), Some(flash));
        assert_eq!(host.initial_compaction.as_deref(), Some("recent"));
        assert!(host.agent.is_none());

        host.settings.profile.policy.exclude.clear();
        execute(&mut host, &view, Command::Model(pro.into())).unwrap();
        assert_eq!(host.settings.profile.model.as_deref(), Some(pro));
        assert!(host.initial_compaction.is_none());
        assert!(host.agent.is_none());
        std::fs::remove_dir(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn agent_root_projection_preserves_lossless_binding_across_refresh() {
        use std::{ffi::OsString, os::unix::ffi::OsStringExt};
        let root = crate::test_support::temp_dir("view-agent-root-projection");
        let original = root.join(OsString::from_vec(b"original-\x80".to_vec()));
        let resumed = root.join(OsString::from_vec(b"resumed-\x81".to_vec()));
        std::fs::create_dir(&original).unwrap();
        std::fs::create_dir(&resumed).unwrap();
        {
            let mut host = host(&original, SessionStoreBackendArg::Sqlite);
            let view = projection(&host);
            let initial = view.snapshot();
            assert_eq!(initial.agent_root, Some(original.canonicalize().unwrap()));
            assert_ne!(initial.agent_root, Some(PathBuf::from(&initial.root)));
            assert_eq!(initial.execution_site, "local");
            host.tools.root = resumed.clone();
            host.tools.execution_site = "builder".into();
            refresh(&mut host, &view, false);
            let refreshed = view.snapshot();
            assert_eq!(refreshed.execution_site, "builder");
            assert_eq!(refreshed.agent_root, Some(resumed.canonicalize().unwrap()));
            assert_ne!(refreshed.agent_root, Some(PathBuf::from(&refreshed.root)));
            assert!(!original.join("state").exists());
            assert!(!resumed.join("state").exists());
            assert!(host.agent.is_none() && host.persistent.is_none());
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn agent_root_projection_resolves_aliases_and_denies_missing_roots() {
        let root = crate::test_support::temp_dir("view-agent-root-alias");
        let alias = root.join("alias");
        std::os::unix::fs::symlink(&root, &alias).unwrap();
        {
            let mut host = host(&root, SessionStoreBackendArg::Sqlite);
            let view = projection(&host);
            host.tools.root = PathBuf::from(".");
            refresh(&mut host, &view, false);
            assert_eq!(
                view.snapshot().agent_root,
                Some(std::env::current_dir().unwrap().canonicalize().unwrap())
            );
            host.tools.root = alias;
            refresh(&mut host, &view, false);
            assert_eq!(
                view.snapshot().agent_root,
                Some(root.canonicalize().unwrap())
            );
            host.tools.root = root.join("missing");
            refresh(&mut host, &view, false);
            assert!(view.snapshot().agent_root.is_none());
            assert!(!root.join("state").exists());
            assert!(host.agent.is_none() && host.persistent.is_none());
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn first_send_does_not_follow_a_replaced_launch_directory() -> Result<()> {
        let root = crate::test_support::temp_dir("workspace-replaced-launch");
        let launch = root.join("launch");
        std::fs::create_dir(&launch)?;
        {
            let mut host = host(&launch, SessionStoreBackendArg::Sqlite);
            let files = super::super::files::Scopes::new(launch.clone())?;
            host.workspace_launch = Some(files.launch().clone());
            let view = projection(&host);
            std::fs::rename(&launch, root.join("original"))?;
            std::fs::create_dir(&launch)?;
            let result = execute(
                &mut host,
                &view,
                Command::Prompt("unsent".into(), None, Default::default()),
            );
            assert!(matches!(
                result,
                Err(Error::Denied("launch folder changed; reopen the Workspace"))
            ));
            assert_eq!(view.snapshot().rejected_prompt, "unsent");
            assert!(host.agent.is_none() && host.persistent.is_none());
            assert!(!launch.join("state").exists());
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn first_send_checks_workspace_policy_if_state_appeared_while_browsing() -> Result<()> {
        let root = crate::test_support::temp_dir("workspace-deferred-policy");
        {
            let mut host = host(&root, SessionStoreBackendArg::Sqlite);
            let view = projection(&host);
            let resume = Command::Resume {
                session: "missing".into(),
                branch: "main".into(),
            };
            assert!(execute(&mut host, &view, resume).is_err());
            assert!(!root.join("state").exists());

            let store = host.sqlite_store()?;
            let actor = aw::sessions::actor(&host.context, false)?;
            let ws = store.local_workspace(&actor, None)?;
            host.file_config
                .model_policy
                .workspaces
                .entry(ws.id)
                .or_default()
                .all
                .exclude
                .push("fixture".into());
            host.model_policy_command(Some(r#"{"max_tokens":128}"#), &mut Default::default())?;
            let policy = host.settings.profile.session_policy().cloned().unwrap();
            let result = execute(
                &mut host,
                &view,
                Command::Prompt("unsent".into(), None, Default::default()),
            );
            assert!(
                matches!(
                    result,
                    Err(Error::Denied("model excluded by active policy"))
                ),
                "{result:?}"
            );
            assert_eq!(view.snapshot().rejected_prompt, "unsent");
            assert_eq!(host.settings.profile.session_policy(), Some(&policy));
            assert!(host.agent.is_none() && host.persistent.is_none());
            assert!(store.list(&actor)?.is_empty());

            // A fresh connection after Resume creates in the selected Workspace,
            // never under the policy of the Session just inspected.
            let other = store.create_workspace(&actor, None, "Other")?;
            host.file_config.model_scope.workspace = Some(other.id);
            let mut profile = host.settings.profile.clone();
            host.file_config.bind_model_policy("llama", &mut profile);
            host.activate_profile("llama".into(), profile)?;
            assert!(matches!(
                host.ensure(false, "fresh"),
                Err(Error::Denied("model excluded by active policy"))
            ));
            assert!(store.list(&actor)?.is_empty());
        }
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn unsaved_browse_then_resume_and_new_reuse_one_owner_store() {
        let root = crate::test_support::temp_dir("view-browse-resume");
        let (store_id, session_id, branch_id) = seed(&root);
        {
            let mut host = host(&root, SessionStoreBackendArg::Sqlite);
            let view = projection(&host);
            refresh(&mut host, &view, true);
            assert!(host.persistent.is_none() && host.agent.is_none());
            let snapshot = view.snapshot();
            assert_eq!(snapshot.store_id.as_deref(), Some(store_id.as_str()));
            assert!(snapshot.session.is_none() && snapshot.branch_id.is_none());
            assert_eq!(snapshot.sessions[0].branches[0].id, branch_id);
            let reader = view.branch_reader.lock().unwrap().clone().unwrap();
            let target = super::super::branch_view::Target {
                store_id,
                session_id: session_id.clone(),
                branch_id: branch_id.clone(),
            };
            reader.read(&target).unwrap();
            refresh(&mut host, &view, false);
            assert!(view.branch_reader.lock().unwrap().is_some());
            assert!(host.persistent.is_none() && host.agent.is_none());
            host.resume_session(&session_id, &branch_id).unwrap();
            host.ensure(false, "Existing Agent").unwrap();
            refresh(&mut host, &view, false);
            let original = view.snapshot().title_target.unwrap();
            execute(
                &mut host,
                &view,
                Command::Title(original.clone(), crate::TitleEdit::Set("Agent only".into())),
            )
            .unwrap();
            refresh(&mut host, &view, false);
            assert_eq!(view.snapshot().session_title.as_deref(), Some("Agent only"));
            assert_eq!(reader.read(&target).unwrap().title, "Agent only");
            assert!(execute(
                &mut host,
                &view,
                Command::Title(original, crate::TitleEdit::Generate)
            )
            .is_err());
            let selected = view.snapshot().title_target.unwrap();
            view.change(|s| s.activity("previous conversation".into()));
            execute(&mut host, &view, Command::New).unwrap();
            assert!(view.snapshot().activity.is_empty());
            assert!(execute(
                &mut host,
                &view,
                Command::Title(selected, crate::TitleEdit::Set("misdirected".into()))
            )
            .is_err());
            assert_ne!(
                host.persistent.as_ref().unwrap().handle.session_id(),
                session_id
            );
            reader.read(&target).unwrap();
            host.resume_session(&session_id, &branch_id).unwrap();
            assert_eq!(
                host.persistent.as_ref().unwrap().handle.session_id(),
                session_id
            );
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unsaved_browse_then_first_ensure_creates_only_the_explicit_session() {
        let root = crate::test_support::temp_dir("view-browse-first-prompt");
        let (_, old_session, _) = seed(&root);
        {
            let mut host = host(&root, SessionStoreBackendArg::Sqlite);
            let view = projection(&host);
            refresh(&mut host, &view, true);
            let actor = aw::sessions::actor(&host.context, false).unwrap();
            assert_eq!(host.sqlite_store().unwrap().list(&actor).unwrap().len(), 1);
            host.ensure(false, "Explicit first Agent").unwrap();
            refresh(&mut host, &view, false);
            assert_eq!(
                view.snapshot().session_title.as_deref(),
                Some("Explicit first Agent")
            );
            assert_ne!(
                host.persistent.as_ref().unwrap().handle.session_id(),
                old_session
            );
            assert_eq!(host.sqlite_store().unwrap().list(&actor).unwrap().len(), 2);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn browsing_absent_state_or_jsonl_never_initializes_or_falls_back_to_sqlite() {
        let root = crate::test_support::temp_dir("view-no-sqlite-fallback");
        {
            let mut host = host(&root, SessionStoreBackendArg::Sqlite);
            let view = projection(&host);
            refresh(&mut host, &view, true);
            assert!(!root.join("state").exists());
            assert!(view.snapshot().store_id.is_none());
            assert!(view.branch_reader.lock().unwrap().is_none());
        }
        seed(&root);
        {
            let mut host = host(&root, SessionStoreBackendArg::Jsonl);
            let view = projection(&host);
            refresh(&mut host, &view, true);
            assert!(host.sqlite_store.is_none());
            assert!(view.snapshot().sessions.is_empty());
            assert!(view.snapshot().store_id.is_none());
            assert!(view.branch_reader.lock().unwrap().is_none());
            // An unused SQLite authority remains independently openable.
            aw_store::SessionStore::open(&root.join("state")).unwrap();
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn changed_configured_state_clears_publication_without_source_fallback() {
        let root = crate::test_support::temp_dir("view-authority-change");
        seed(&root);
        {
            let mut host = host(&root, SessionStoreBackendArg::Sqlite);
            let view = projection(&host);
            refresh(&mut host, &view, true);
            assert!(view.branch_reader.lock().unwrap().is_some());
            let other = root.join("other-state");
            std::fs::create_dir(&other).unwrap();
            host.state_dir = Some(other.clone());
            refresh(&mut host, &view, true);
            assert!(view.snapshot().store_id.is_none());
            assert!(view.branch_reader.lock().unwrap().is_none());
            assert!(!other.join("sessions.sqlite3").exists());
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
