//! One live Job session for AW's canonical Graph runtime.
//!
//! This is host coordination only: Job lifecycle/output stay in `JobManager`.
//! The runtime retains only runner cancellation tokens and replaces the whole
//! live Job namespace when the authenticated Agent Session scope changes.
use crate::{
    exposure::ExposureIndex,
    job_host::{input_capability, GraphParallelism, JobHost, JobHostConfig},
    shell, Error, Result,
};
use aw_agent_core::tool::{ToolBindingAuthority, ToolBindingSnapshot, ToolCapabilitySnapshot};
use aw_agent_core::{
    AgentExecutionBinding, CancellationToken, InvocationScope, InvocationScopeLifecycle,
    ToolContext, ToolOutput,
};
use aw_tools::{
    filesystem::job_manager::{FiniteJobKind, Limits, Snapshot},
    job_event::EventRuleSet,
};
mod finite_control;
pub use finite_control::{FiniteAckGrant, FiniteCancelGrant, FiniteSendGrant};
#[cfg(target_os = "linux")]
mod file_watch;
#[cfg(target_os = "linux")]
pub use file_watch::FileWatchGrant;
use futures_util::FutureExt as _;
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    panic::AssertUnwindSafe,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, Weak,
    },
};

#[derive(Clone, Debug, PartialEq, Eq)]
enum LiveScope {
    Memory { session: String, branch: String },
    Journal(InvocationScope),
}
impl LiveScope {
    fn memory() -> Result<Self> {
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes)
            .map_err(|_| Error::Config("OS randomness unavailable for Job runtime".into()))?;
        let suffix = bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        Ok(Self::Memory {
            session: format!("memory-{suffix}"),
            branch: "main".into(),
        })
    }
    fn session(&self) -> &str {
        match self {
            Self::Memory { session, .. } => session,
            Self::Journal(scope) => &scope.session_id,
        }
    }
    fn branch(&self) -> &str {
        match self {
            Self::Memory { branch, .. } => branch,
            Self::Journal(scope) => &scope.branch_id,
        }
    }
    fn matches_context(&self, scope: Option<&InvocationScope>) -> bool {
        match (self, scope) {
            (Self::Memory { .. }, None) => true,
            (Self::Journal(bound), Some(scope)) => bound == scope,
            _ => false,
        }
    }
}

struct State {
    generation: u64,
    #[cfg(target_os = "linux")]
    file_scope: Arc<HostRegistration>,
    scope: LiveScope,
    host: Arc<JobHost>,
    closing: bool,
    runners: HashMap<String, CancellationToken>,
    control_replays: HashMap<[u8; 32], ControlReplayEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ReplayDisposition {
    RecheckTarget,
    // Only a static completion fact may outlive its original Job row.
    EvidenceUnavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ControlReplayReceipt {
    pub canonical_ref: Option<String>,
    pub output: ToolOutput,
    disposition: ReplayDisposition,
}

impl ControlReplayReceipt {
    pub(crate) fn new(canonical_ref: Option<String>, output: ToolOutput) -> Self {
        Self {
            canonical_ref,
            output,
            disposition: ReplayDisposition::RecheckTarget,
        }
    }

    pub(crate) fn recheck_target(&self, host: &JobHost) -> Result<()> {
        if self.disposition == ReplayDisposition::RecheckTarget {
            if let Some(canonical) = self.canonical_ref.as_deref() {
                let _ = host.resolve_job_ref(canonical)?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ControlReplayState {
    Pending,
    Ready(ControlReplayReceipt),
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ControlReplayEntry {
    wire_fingerprint: [u8; 32],
    canonical_ref: Option<String>,
    state: ControlReplayState,
}

pub(crate) enum ControlReplayDecision {
    New([u8; 32]),
    Existing(ControlReplayReceipt),
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InitialWake {
    recipient: crate::agent_jobs::AgentWakeRecipient,
    rules: EventRuleSet,
}

pub struct StartedJob {
    pub id: String,
    pub host: Arc<JobHost>,
    pub task: tokio::task::JoinHandle<Result<Snapshot>>,
}
pub enum StartDecision {
    New(StartedJob),
    Existing { id: String, host: Arc<JobHost> },
    Unknown,
}

pub(crate) struct JobRuntimeOptions {
    pub(crate) root_path: Option<std::path::PathBuf>,
    pub(crate) agent_jobs: Arc<crate::agent_jobs::AgentJobRouterSlot>,
    pub(crate) graph_policy: Arc<crate::operation_router::GraphPolicyRouterSlot>,
    pub(crate) graph_host_tools: Arc<crate::operation_router::GraphHostToolSlot>,
    pub(crate) allow_agent_graph: bool,
    pub(crate) allow_wake: bool,
    pub(crate) max_graph_nodes: usize,
}

impl Default for JobRuntimeOptions {
    fn default() -> Self {
        Self {
            root_path: None,
            agent_jobs: Arc::new(crate::agent_jobs::AgentJobRouterSlot::default()),
            graph_policy: Arc::new(crate::operation_router::GraphPolicyRouterSlot::default()),
            graph_host_tools: Arc::new(crate::operation_router::GraphHostToolSlot::default()),
            allow_agent_graph: false,
            allow_wake: false,
            max_graph_nodes: aw_tools::filesystem::batch::MAX_OPS,
        }
    }
}

/// Borrowed namespace and exact operation grant; no guards cross host callbacks.
pub(crate) struct JobScope<'a> {
    runtime: &'a JobRuntime,
    ctx: &'a ToolContext,
    generation: u64,
    host: Arc<JobHost>,
    binding: ToolBindingSnapshot,
}

impl JobScope<'_> {
    pub(crate) fn check_cancellation(&self) -> Result<()> {
        self.ctx.check_cancellation()
    }

    fn check_scope(&self, denied: &'static str) -> Result<()> {
        self.check_cancellation()?;
        let state = self
            .runtime
            .state
            .lock()
            .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
        self.check_locked(&state, denied)
    }

    fn check_locked(&self, state: &State, denied: &'static str) -> Result<()> {
        if state.generation != self.generation
            || !Arc::ptr_eq(&state.host, &self.host)
            || !state.scope.matches_context(self.ctx.scope.as_ref())
        {
            return Err(Error::Denied(denied));
        }
        state.host.bind_execution_owner(self.ctx)?;
        Ok(())
    }

    fn check_input(&self) -> Result<()> {
        self.check_scope("Job input scope is no longer live")?;
        self.check_peer("Job input Control authority is not live")?;
        self.check_current(
            "Job input scope is no longer live",
            "Job input Control authority is not live",
        )
    }

    fn check_binding(&self, denied: &'static str) -> Result<()> {
        self.runtime
            .authority
            .revalidate(&self.ctx.actor, &self.binding)
            .map_err(|_| Error::Denied(denied))
    }

    fn check_peer(&self, denied: &'static str) -> Result<()> {
        self.check_binding(denied)?;
        match self.ctx.authorize_peer_tool(&self.binding) {
            Err(Error::Denied(_)) => Err(Error::Denied(denied)),
            result => result,
        }
    }

    fn check_current(
        &self,
        scope_denied: &'static str,
        authority_denied: &'static str,
    ) -> Result<()> {
        self.check_binding(authority_denied)?;
        self.check_scope(scope_denied)
    }
}

/// One unified metadata read retains its original jobs_list grant and namespace.
pub(crate) struct JobListRead<'a> {
    scope: JobScope<'a>,
    registration: aw_agent_core::tool::ToolSelection,
}

impl JobListRead<'_> {
    pub(crate) fn check(&self) -> Result<()> {
        self.scope.check_scope("Job list scope is no longer live")?;
        self.scope.check_peer("Job list authority is not live")?;
        self.scope.check_current(
            "Job list scope is no longer live",
            "Job list authority is not live",
        )
    }

    pub(crate) fn binding(&self) -> &ToolBindingSnapshot {
        &self.scope.binding
    }

    /// Full revalidation calls Tool::is_available. After the Store proof use
    /// only cached registration identity and the original exact grant generation.
    pub(crate) fn check_current(&self) -> Result<()> {
        self.registration.revalidate()?;
        let binding = &self.scope.binding;
        let grant = self.scope.runtime.authority.permitted_capability_binding(
            &self.scope.ctx.actor,
            &binding.name,
            &binding.source,
            &binding.effect,
        )?;
        if grant.authority_revision != binding.authority_revision
            || grant.execution_site != binding.execution_site
        {
            return Err(Error::Denied("Job list authority is not live"));
        }
        self.scope.check_cancellation()?;
        let state = self.scope.runtime.try_state()?;
        self.scope
            .check_locked(&state, "Job list scope is no longer live")
    }

    pub(crate) async fn observe<T>(
        &self,
        observation: impl std::future::Future<Output = Result<T>>,
    ) -> Result<T> {
        self.check()?;
        let result = self.wait(observation).await;
        self.check()?;
        result
    }

    /// Cancel either kind of wait without introducing a callback after a disclosure proof.
    pub(crate) async fn wait<T>(
        &self,
        observation: impl std::future::Future<Output = Result<T>>,
    ) -> Result<T> {
        let ctx = self.scope.ctx;
        tokio::select! {
            biased;
            _ = ctx.cancelled() => Err(Error::Cancelled),
            result = observation => result,
        }
    }
}

/// Status observation retains jobs_get independently of payload/producer grants.
pub(crate) struct JobStatusRead<'a>(JobScope<'a>);

impl JobStatusRead<'_> {
    pub(crate) fn check(&self) -> Result<()> {
        self.0.check_scope("Job status scope is no longer live")?;
        self.0.check_peer("Job status authority is not live")?;
        self.check_current()
    }

    /// Recheck after payload callbacks without introducing another callback.
    pub(crate) fn check_current(&self) -> Result<()> {
        self.0.check_current(
            "Job status scope is no longer live",
            "Job status authority is not live",
        )
    }

    /// Check both Actor permissions together before disclosing a tail. Custom
    /// gates must support conjunction; status alone retains its ordinary read
    /// check. Producer proof remains preflight, outside the Actor gate.
    pub(crate) fn check_delivery(&self, payload: Option<&JobPayloadRead<'_>>) -> Result<()> {
        let Some(payload) = payload else {
            return self.check();
        };
        self.0
            .ctx
            .with_peer_tool_commits(&[&self.0.binding, &payload.grant.0.binding], || Ok(()))?;
        // The Actor guard has returned. No runtime lock is held under it, and
        // these final checks cannot invoke another authority-changing callback.
        self.check_current()?;
        payload.grant.check_current()
    }
}

/// Capture jobs_read before routing. A later grant cannot reopen this read.
pub(crate) struct JobReadGrant<'a>(JobScope<'a>);

impl<'a> JobReadGrant<'a> {
    fn check_peer(&self) -> Result<()> {
        self.0.check_scope("Job payload scope is no longer live")?;
        self.0.check_peer("Job payload authority is not live")
    }

    fn check_current(&self) -> Result<()> {
        self.0.check_current(
            "Job payload scope is no longer live",
            "Job payload authority is not live",
        )
    }

    pub(crate) fn check_route(&self) -> Result<()> {
        self.check_peer()?;
        self.check_current()
    }

    pub(crate) fn into_finite(self, id: &'a str) -> Result<JobPayloadRead<'a>> {
        let read = JobPayloadRead { grant: self, id };
        read.check()?;
        Ok(read)
    }
}

/// Finite output also requires the original producer grants.
pub(crate) struct JobPayloadRead<'a> {
    grant: JobReadGrant<'a>,
    id: &'a str,
}

impl JobPayloadRead<'_> {
    pub(crate) fn check(&self) -> Result<()> {
        self.grant.check_peer()?;
        let scope = &self.grant.0;
        if !scope.host.payload_authorized(&scope.ctx.actor, self.id) {
            return Err(Error::Denied("Job payload authority is not live"));
        }
        // Recheck after Actor and producer availability callbacks.
        self.grant.check_current()
    }
}

/// Exact Control grant and original namespace retained across async preflight.
pub(crate) struct JobCancelControl<'a>(JobScope<'a>);

impl JobCancelControl<'_> {
    pub(crate) fn check(&self) -> Result<()> {
        self.0
            .check_scope("Job cancellation scope is no longer live")?;
        self.0
            .check_peer("Job cancellation authority is not live")?;
        self.0.check_current(
            "Job cancellation scope is no longer live",
            "Job cancellation authority is not live",
        )
    }

    pub(crate) async fn cancel(
        &self,
        id: &str,
        expected_revision: Option<u64>,
    ) -> Result<crate::job_host::CancelOutcome> {
        self.check()?;
        let ctx = self.0.ctx;
        let prepared = tokio::select! {
            biased;
            _ = ctx.cancelled() => return Err(Error::Cancelled),
            prepared = self.0.host.prepare_cancel_control() => prepared,
        };
        self.check()?;
        let mut outcome = None;
        let mut attempted = false;
        let guarded =
            self.0
                .runtime
                .authority
                .with_revalidated_binding(&ctx.actor, &self.0.binding, || {
                    ctx.with_peer_tool_commit(&self.0.binding, || {
                        outcome =
                            Some((|| {
                                // Admission may hold state while checking authority. Do not
                                // wait in the reverse direction under the commit fences.
                                let state =
                                    self.0.runtime.state.try_lock().map_err(
                                        |error| match error {
                                            std::sync::TryLockError::WouldBlock => Error::Conflict(
                                                "Job namespace is busy; retry cancellation",
                                            ),
                                            std::sync::TryLockError::Poisoned(_) => {
                                                Error::Protocol("Job runtime state poisoned")
                                            }
                                        },
                                    )?;
                                if state.generation != self.0.generation
                                    || !Arc::ptr_eq(&state.host, &self.0.host)
                                    || !state.scope.matches_context(ctx.scope.as_ref())
                                {
                                    return Err(Error::Denied(
                                        "Job cancellation scope is no longer live",
                                    ));
                                }
                                state.host.bind_execution_owner(ctx)?;
                                ctx.check_cancellation()?;
                                let token = state.runners.get(id).cloned();
                                attempted = true;
                                prepared.commit(id, expected_revision, || {
                                    if let Some(token) = token {
                                        token.cancel();
                                    }
                                })
                            })());
                        Ok(())
                    })
                });
        if guarded.is_err() && attempted {
            return Err(Error::Transport(
                "Job cancellation outcome uncertain; inspect before retry",
            ));
        }
        match outcome {
            Some(outcome) => outcome,
            None if matches!(guarded, Err(Error::Cancelled)) => Err(Error::Cancelled),
            None if guarded.is_err() => Err(Error::Denied(
                "Job cancellation Control or Actor Envelope revoked before commit",
            )),
            None => Err(Error::Protocol(
                "Job cancellation gate returned without executing its commit",
            )),
        }
    }
}

/// Capture both grants before routing. Missing process.input must not
/// authorize a Process write or prevent an ordinary Agent submission.
pub(crate) struct JobInputGrant<'a> {
    scope: JobScope<'a>,
    process: Result<ToolCapabilitySnapshot>,
}

impl<'a> JobInputGrant<'a> {
    pub(crate) fn check_agent(&self) -> Result<()> {
        self.scope.check_input()
    }

    pub(crate) fn into_process(self) -> Result<JobSendControl<'a>> {
        let control = JobSendControl {
            scope: self.scope,
            capability: self.process?,
        };
        control.check()?;
        Ok(control)
    }
}

/// The original Process owner still performs asynchronous OS writes.
pub(crate) struct JobSendControl<'a> {
    scope: JobScope<'a>,
    capability: ToolCapabilitySnapshot,
}

impl JobSendControl<'_> {
    pub(crate) fn check(&self) -> Result<()> {
        self.scope.check_input()?;
        self.scope
            .runtime
            .authority
            .revalidate_capability(&self.scope.ctx.actor, &self.capability)
            .map_err(|_| Error::Denied("process.input authority is no longer live"))
    }

    pub(crate) async fn send(
        &self,
        id: &str,
        coordinate: usize,
        revision: Option<u64>,
        bytes: Option<Vec<u8>>,
    ) -> Result<u64> {
        self.check()?;
        let ctx = self.scope.ctx;
        let prepared = tokio::select! {
            biased;
            _ = ctx.cancelled() => return Err(Error::Cancelled),
            prepared = self.scope.host.prepare_send_control_with(
                &ctx.actor, id, coordinate, bytes, |producer| ctx.authorize_peer_tool(producer)
            ) => prepared?,
        };
        prepared.check(&ctx.actor)?;
        self.check()?;
        let node_binding = prepared.binding.clone();
        let bindings = [&self.scope.binding, &node_binding];
        let mut outcome = None;
        let guarded = self.scope.runtime.authority.with_revalidated_authority(
            &ctx.actor,
            &bindings,
            &[&self.capability],
            || {
                ctx.with_peer_tool_commits(&bindings, || {
                    outcome =
                        Some((|| {
                            // Admission checks authority under state. Avoid waiting
                            // in the reverse order under this publication fence.
                            let state =
                                self.scope.runtime.state.try_lock().map_err(
                                    |error| match error {
                                        std::sync::TryLockError::WouldBlock => {
                                            Error::Conflict("Job namespace is busy; retry input")
                                        }
                                        std::sync::TryLockError::Poisoned(_) => {
                                            Error::Protocol("Job runtime state poisoned")
                                        }
                                    },
                                )?;
                            if state.generation != self.scope.generation
                                || !Arc::ptr_eq(&state.host, &self.scope.host)
                                || !state.scope.matches_context(ctx.scope.as_ref())
                            {
                                return Err(Error::Denied("Job input scope is no longer live"));
                            }
                            state.host.bind_execution_owner(ctx)?;
                            ctx.check_cancellation()?;
                            prepared.commit(revision)
                        })());
                    Ok(())
                })
            },
        );
        // Once the gate entered, the original handoff result remains factual
        // even if a custom gate fails on return. Observe the sole Process reply
        // before classifying a successfully submitted operation.
        let committed = match outcome {
            Some(outcome) => outcome?,
            None if matches!(guarded, Err(Error::Cancelled)) => return Err(Error::Cancelled),
            None if guarded.is_err() => {
                return Err(Error::Denied(
                    "Job input Control or Actor Envelope revoked before handoff",
                ))
            }
            None => {
                return Err(Error::Protocol(
                    "Job input gate returned without executing its commit",
                ))
            }
        };
        // No authority/runtime guard crosses this await. A completed owner reply
        // is factual; interruption while it is pending cannot prove no effect.
        tokio::select! {
            biased;
            result = committed.wait() => result,
            _ = ctx.cancelled() => Err(Error::Transport("Process input outcome uncertain; inspect before retry")),
        }
    }
}

/// Weak identity of the finite host installed at trusted Agent registration.
/// Neither this handle nor its cursor identity grants access to a target.
#[derive(Clone)]
pub struct AgentListHost {
    runtime: Weak<JobRuntime>,
    generation: u64,
    host: Weak<JobHost>,
    router: Weak<dyn crate::agent_jobs::AgentJobRouter>,
    epoch: u64,
    binding: AgentExecutionBinding,
    registration: Arc<HostRegistration>,
    #[cfg(target_os = "linux")]
    file_scope: Arc<HostRegistration>,
    id: [u8; 32],
}

#[derive(Default)]
struct HostRegistration {
    retired: AtomicBool,
    // Serialize short native commits with replacing this exact host.
    commits: std::sync::RwLock<()>,
}

impl HostRegistration {
    fn retire(&self) {
        let _retiring = self.commits.write().unwrap_or_else(|p| p.into_inner());
        self.retired.store(true, Ordering::Release);
    }

    #[cfg(target_os = "linux")]
    fn while_current<T>(&self, apply: impl FnOnce() -> Result<T>) -> Result<T> {
        let _current = self
            .commits
            .read()
            .map_err(|_| Error::Storage("Job host registration fence poisoned"))?;
        if self.retired.load(Ordering::Acquire) {
            return Err(AgentListHost::STALE);
        }
        apply()
    }

    fn try_current(&self) -> Result<impl Drop + '_> {
        // The only writer retires this exact registration.
        let guard = self.commits.try_read().map_err(|_| AgentListHost::STALE)?;
        if self.retired.load(Ordering::Acquire) {
            return Err(AgentListHost::STALE);
        }
        Ok(guard)
    }
}

impl AgentListHost {
    const STALE: Error = Error::Denied("target Agent list host is no longer registered");

    pub fn binding(&self) -> &AgentExecutionBinding {
        &self.binding
    }

    pub fn id(&self) -> [u8; 32] {
        self.id
    }

    /// Fence captured commits before removing or replacing this registration.
    pub fn retire_registration(&self) {
        self.registration.retire();
    }

    /// Registration identity only; equivalent Session labels do not suffice.
    pub fn matches_runtime(&self, runtime: &Arc<JobRuntime>) -> bool {
        std::ptr::eq(self.runtime.as_ptr(), Arc::as_ptr(runtime))
    }

    /// Local fence; the namespace label is immutable for this router registration.
    pub fn check(&self) -> Result<()> {
        let runtime = self.runtime()?;
        let router = self.router.upgrade().ok_or(Self::STALE)?;
        let state = runtime.try_state()?;
        self.check_locked(&runtime, &state, &router)
    }

    fn check_locked(
        &self,
        runtime: &JobRuntime,
        state: &State,
        router: &Arc<dyn crate::agent_jobs::AgentJobRouter>,
    ) -> Result<()> {
        if !runtime.agent_jobs.matches(self.epoch, router)? {
            return Err(Self::STALE);
        }
        self.check_namespace(state)
    }

    fn check_namespace(&self, state: &State) -> Result<()> {
        if state.generation != self.generation
            || !self.host.ptr_eq(&Arc::downgrade(&state.host))
            || !matches!(&state.scope, LiveScope::Journal(scope)
                if scope.session_id == self.binding.session_id()
                && scope.branch_id == self.binding.branch_id())
            || self.registration.retired.load(Ordering::Acquire)
        {
            return Err(Self::STALE);
        }
        Ok(())
    }

    pub(crate) fn runtime(&self) -> Result<Arc<JobRuntime>> {
        self.runtime.upgrade().ok_or(Self::STALE)
    }

    pub(crate) fn require_original_tools(&self, authority: &ToolBindingAuthority) -> Result<()> {
        if self
            .runtime
            .upgrade()
            .is_some_and(|runtime| runtime.belongs_to_tools(authority))
        {
            Ok(())
        } else {
            Err(Self::STALE)
        }
    }

    pub(crate) fn host(&self) -> Result<Arc<JobHost>> {
        let runtime = self.runtime()?;
        let router = self.router.upgrade().ok_or(Self::STALE)?;
        let state = runtime
            .state
            .lock()
            .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
        self.check_locked(&runtime, &state, &router)?;
        Ok(state.host.clone())
    }

    /// A missing manager row is retired only with the original routed publication.
    pub(crate) fn check_publication(&self, reference: &str) -> Result<()> {
        if !self.is_published(reference)? {
            return Err(Error::Conflict(
                "finite Job publication pending; retry page",
            ));
        }
        Ok(())
    }

    /// Even an unrendered continuation must not announce a Job that is still
    /// between publication and manager exposure. A proven retired position is OK.
    pub(crate) fn check_lookahead(&self, reference: &str) -> Result<()> {
        self.host()?
            .check_list_lookahead(reference, Some(self.epoch))
    }

    pub(crate) fn is_published(&self, reference: &str) -> Result<bool> {
        let published = self
            .host()?
            .is_list_publication(&self.binding, self.epoch, reference)?;
        self.check()?;
        Ok(published)
    }
}

pub struct JobRuntime {
    root: Option<crate::native_filesystem::ambient::AmbientRoot>,
    source_graph: Option<std::sync::Weak<dyn crate::native_filesystem::SourceGraphExecutor>>,
    authority: ToolBindingAuthority,
    tool_limits: crate::LocalToolLimits,
    shells: shell::ShellRegistry,
    native_tools: Arc<Vec<aw_tools::filesystem::schema::Tool>>,
    parallelism: Arc<GraphParallelism>,
    exposure: Arc<ExposureIndex>,
    agent_jobs: Arc<crate::agent_jobs::AgentJobRouterSlot>,
    graph_policy: Arc<crate::operation_router::GraphPolicyRouterSlot>,
    graph_host_tools: Arc<crate::operation_router::GraphHostToolSlot>,
    allow_agent_graph: bool,
    allow_wake: bool,
    max_graph_nodes: usize,
    state: Mutex<State>,
    runner_change: tokio::sync::Notify,
}
impl JobRuntime {
    // Admission can hold the namespace across a Store write. Never queue
    // behind it at a disclosure or while holding another owner's authority.
    fn try_state(&self) -> Result<std::sync::MutexGuard<'_, State>> {
        self.state.try_lock().map_err(|e| match e {
            std::sync::TryLockError::WouldBlock => Error::Conflict("Job namespace is busy"),
            std::sync::TryLockError::Poisoned(_) => Error::Protocol("Job runtime state poisoned"),
        })
    }

    pub fn new(
        root: Arc<aw_platform::scoped_fs::Root>,
        authority: ToolBindingAuthority,
        limits: Limits,
    ) -> Result<Arc<Self>> {
        Self::new_with_native_tools(
            root,
            authority,
            crate::LocalToolLimits {
                jobs: limits,
                ..Default::default()
            },
            crate::LocalToolConcurrency::default(),
            aw_tools::filesystem::schema::Tool::GRAPH_NATIVE.to_vec(),
        )
    }

    pub(crate) fn new_with_native_tools(
        root: Arc<aw_platform::scoped_fs::Root>,
        authority: ToolBindingAuthority,
        tool_limits: crate::LocalToolLimits,
        concurrency: crate::LocalToolConcurrency,
        native_tools: Vec<aw_tools::filesystem::schema::Tool>,
    ) -> Result<Arc<Self>> {
        Self::new_with_native_tools_bounded(
            root,
            authority,
            tool_limits,
            concurrency,
            JobRuntimeOptions::default(),
            native_tools,
        )
    }

    pub(crate) fn new_with_native_tools_bounded(
        root: impl Into<Option<Arc<aw_platform::scoped_fs::Root>>>,
        authority: ToolBindingAuthority,
        tool_limits: crate::LocalToolLimits,
        concurrency: crate::LocalToolConcurrency,
        options: JobRuntimeOptions,
        native_tools: Vec<aw_tools::filesystem::schema::Tool>,
    ) -> Result<Arc<Self>> {
        Self::new_inner(
            root.into(),
            None,
            authority,
            tool_limits,
            concurrency,
            options,
            native_tools,
        )
    }

    pub(crate) fn new_source_process(
        authority: ToolBindingAuthority,
        tool_limits: crate::LocalToolLimits,
        concurrency: crate::LocalToolConcurrency,
    ) -> Result<Arc<Self>> {
        Self::new_inner(
            None,
            None,
            authority,
            tool_limits,
            concurrency,
            JobRuntimeOptions {
                max_graph_nodes: 1,
                ..Default::default()
            },
            Vec::new(),
        )
    }

    pub(crate) fn new_source_graph(
        authority: ToolBindingAuthority,
        tool_limits: crate::LocalToolLimits,
        concurrency: crate::LocalToolConcurrency,
        native_tools: Vec<aw_tools::filesystem::schema::Tool>,
        route: Arc<dyn crate::native_filesystem::SourceGraphExecutor>,
    ) -> Result<Arc<Self>> {
        Self::new_inner(
            None,
            Some(Arc::downgrade(&route)),
            authority,
            tool_limits,
            concurrency,
            JobRuntimeOptions::default(),
            native_tools,
        )
    }

    fn new_inner(
        root: Option<Arc<aw_platform::scoped_fs::Root>>,
        source_graph: Option<std::sync::Weak<dyn crate::native_filesystem::SourceGraphExecutor>>,
        authority: ToolBindingAuthority,
        tool_limits: crate::LocalToolLimits,
        concurrency: crate::LocalToolConcurrency,
        options: JobRuntimeOptions,
        native_tools: Vec<aw_tools::filesystem::schema::Tool>,
    ) -> Result<Arc<Self>> {
        use crate::native_filesystem::ambient::AmbientRoot;

        let JobRuntimeOptions {
            root_path,
            agent_jobs,
            graph_policy,
            graph_host_tools,
            allow_agent_graph,
            allow_wake,
            max_graph_nodes,
        } = options;
        let scope = LiveScope::memory()?;
        let shells = shell::ShellRegistry::default();
        let native_tools = Arc::new(native_tools);
        let tool_limits = tool_limits.validate_for_core_tools(&native_tools, false, true)?;
        let mut concurrency = concurrency.validate()?;
        concurrency.graph_width = concurrency.graph_width.min(max_graph_nodes);
        tool_limits.validate_job_runtime_capacity(
            concurrency.graph_width,
            max_graph_nodes,
            &native_tools,
            allow_agent_graph,
            None,
        )?;
        let parallelism = Arc::new(GraphParallelism::new(concurrency)?);
        let exposure = Arc::new(ExposureIndex::new(tool_limits.jobs.max_retained_jobs)?);
        let root = root.map(|root| AmbientRoot::new(root, root_path, agent_jobs.clone()));
        let host = Arc::new(JobHost::new_with_optional_root(
            root.clone(),
            source_graph.clone(),
            authority.clone(),
            JobHostConfig {
                session: scope.session().to_owned(),
                branch: scope.branch().to_owned(),
                tool_limits,
                shells: shells.clone(),
                native_tools: native_tools.clone(),
                parallelism: parallelism.clone(),
                exposure: exposure.clone(),
                agent_jobs: agent_jobs.clone(),
                graph_policy: graph_policy.clone(),
                graph_host_tools: graph_host_tools.clone(),
                max_graph_nodes,
            },
        )?);
        Ok(Arc::new(Self {
            root,
            source_graph,
            authority,
            tool_limits,
            shells,
            native_tools,
            parallelism,
            exposure,
            agent_jobs,
            graph_policy,
            graph_host_tools,
            allow_agent_graph,
            allow_wake,
            max_graph_nodes,
            state: Mutex::new(State {
                generation: 1,
                #[cfg(target_os = "linux")]
                file_scope: Arc::new(HostRegistration::default()),
                scope,
                host,
                closing: false,
                runners: HashMap::new(),
                control_replays: HashMap::new(),
            }),
            runner_change: tokio::sync::Notify::new(),
        }))
    }

    /// Check the live owner's original registry, not a structurally similar grant.
    pub fn belongs_to_tools(&self, authority: &ToolBindingAuthority) -> bool {
        self.authority.downgrade().belongs_to(authority)
    }

    /// Bind the original unjournaled Agent to this runtime's private live Session.
    /// The random Session handle distinguishes separate memory-only executions.
    pub fn bind_memory_owner(&self, agent: &mut aw_agent_core::Agent) -> Result<()> {
        use aw_control::execution_ref::{AgentRef, Handle};
        if agent.is_journaled() || !self.belongs_to_tools(&agent.tool_binding_authority()) {
            return Err(Error::Denied(
                "memory Jobs require their original unjournaled Agent",
            ));
        }
        let state = self
            .state
            .lock()
            .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
        let LiveScope::Memory { session, branch } = &state.scope else {
            return Err(Error::Conflict(
                "Job runtime already has a journaled Session",
            ));
        };
        if state.closing {
            return Err(Error::Denied("Agent finite-work admission is closing"));
        }
        let reference = AgentRef {
            agent: Handle::new(session.clone())
                .map_err(|_| Error::Protocol("invalid memory Session handle"))?,
            ..AgentRef::defaults()
        };
        let owner =
            AgentExecutionBinding::from_trusted_host(reference.canonical(), session, branch)?;
        if agent
            .execution_binding()
            .is_some_and(|current| current != &owner)
        {
            return Err(Error::Conflict(
                "Agent is already bound to another execution",
            ));
        }
        state.host.bind_agent_ref(&owner)?;
        agent.bind_execution_owner(owner)
    }

    pub(crate) fn list_router_slot(&self) -> &crate::agent_jobs::AgentJobRouterSlot {
        &self.agent_jobs
    }

    /// Call only at original host registration with the target's Store-derived
    /// binding, never in response to a list observer. No target tool call needed.
    pub fn capture_list_host(
        self: &Arc<Self>,
        owner: &AgentExecutionBinding,
        expected_namespace: &str,
    ) -> Result<AgentListHost> {
        if self.source_graph.is_some() {
            return Err(Error::Denied(
                "source-native Graph list disclosure is unavailable",
            ));
        }
        #[cfg(target_os = "linux")]
        let file_scope;
        let (generation, host) = {
            let state = self
                .state
                .lock()
                .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
            #[cfg(target_os = "linux")]
            {
                file_scope = state.file_scope.clone();
            }
            (state.generation, Arc::downgrade(&state.host))
        };
        let (epoch, router) = self.agent_jobs.capture()?;
        let router = router.ok_or(AgentListHost::STALE)?;
        if expected_namespace.is_empty() || router.list_namespace() != Some(expected_namespace) {
            return Err(AgentListHost::STALE);
        }
        let mut id = [0; 32];
        getrandom::fill(&mut id).map_err(|_| Error::Config("OS randomness unavailable".into()))?;
        if id == [0; 32] {
            return Err(Error::Conflict("invalid Agent list registration identity"));
        }
        let handle = AgentListHost {
            runtime: Arc::downgrade(self),
            generation,
            host,
            router: Arc::downgrade(&router),
            epoch,
            binding: owner.clone(),
            registration: Arc::new(HostRegistration::default()),
            #[cfg(target_os = "linux")]
            file_scope,
            id,
        };
        // The label callback ran without guards. Recheck the original identities
        // before installing the immutable owner on a possibly untouched host.
        let state = self
            .state
            .lock()
            .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
        handle.check_locked(self, &state, &router)?;
        state.host.bind_agent_ref(owner)?;
        Ok(handle)
    }

    pub(crate) fn list_read<'a>(
        &'a self,
        ctx: &'a ToolContext,
        host: &Arc<JobHost>,
    ) -> Result<JobListRead<'a>> {
        let registration = self.authority.select_tools(&["jobs_list"])?;
        let scope = self.operation_scope(
            ctx,
            host,
            "jobs_list",
            aw_agent_core::ToolEffect::Read,
            "Job list scope is no longer live",
            "Job list authority is not live",
        )?;
        registration.revalidate()?;
        let read = JobListRead {
            scope,
            registration,
        };
        read.check()?;
        Ok(read)
    }

    /// Bind status observation to its original namespace and exact jobs_get
    /// grant. Output authority remains an independent optional read lifetime.
    pub(crate) fn status_read<'a>(
        &'a self,
        ctx: &'a ToolContext,
        host: &Arc<JobHost>,
    ) -> Result<JobStatusRead<'a>> {
        let read = JobStatusRead(self.operation_scope(
            ctx,
            host,
            "jobs_get",
            aw_agent_core::ToolEffect::Read,
            "Job status scope is no longer live",
            "Job status authority is not live",
        )?);
        read.check()?;
        Ok(read)
    }

    /// Bind cancellation before callbacks or an async wait can change its
    /// original exact grant, namespace, owner, or cancellation context.
    pub(crate) fn cancel_control_scope<'a>(
        &'a self,
        ctx: &'a ToolContext,
        host: &Arc<JobHost>,
    ) -> Result<JobCancelControl<'a>> {
        if ctx.effect != aw_agent_core::ToolEffect::Control {
            return Err(Error::Denied(
                "Job cancellation requires an admitted Control operation",
            ));
        }
        let control = JobCancelControl(self.operation_scope(
            ctx,
            host,
            "jobs_cancel",
            aw_agent_core::ToolEffect::Control,
            "Job cancellation scope is no longer live",
            "Job cancellation authority is not live",
        )?);
        control.check()?;
        Ok(control)
    }

    /// Retain both independent input grants before routing or an async wait.
    pub(crate) fn input_grant<'a>(
        &'a self,
        ctx: &'a ToolContext,
        host: &Arc<JobHost>,
    ) -> Result<JobInputGrant<'a>> {
        if ctx.effect != aw_agent_core::ToolEffect::Control {
            return Err(Error::Denied(
                "Job input requires an admitted Control operation",
            ));
        }
        let scope = self.operation_scope(
            ctx,
            host,
            "jobs_send",
            aw_agent_core::ToolEffect::Control,
            "Job input scope is no longer live",
            "Job input Control authority is not live",
        )?;
        Ok(JobInputGrant {
            scope,
            process: input_capability(&self.authority, &ctx.actor),
        })
    }

    pub(crate) fn read_grant<'a>(
        &'a self,
        ctx: &'a ToolContext,
        host: &Arc<JobHost>,
    ) -> Result<JobReadGrant<'a>> {
        self.operation_scope(
            ctx,
            host,
            "jobs_read",
            aw_agent_core::ToolEffect::Read,
            "Job payload scope is no longer live",
            "Job payload authority is not live",
        )
        .map(JobReadGrant)
    }

    fn operation_scope<'a>(
        &'a self,
        ctx: &'a ToolContext,
        host: &Arc<JobHost>,
        name: &str,
        effect: aw_agent_core::ToolEffect,
        scope_denied: &'static str,
        authority_denied: &'static str,
    ) -> Result<JobScope<'a>> {
        let (generation, current) = self.current_host(ctx)?;
        if !Arc::ptr_eq(&current, host) {
            return Err(Error::Denied(scope_denied));
        }
        let binding = self
            .authority
            .permitted_binding(&ctx.actor, name)
            .map_err(|_| Error::Denied(authority_denied))?;
        if binding.effect != effect {
            return Err(Error::Denied(authority_denied));
        }
        Ok(JobScope {
            runtime: self,
            ctx,
            generation,
            host: current,
            binding,
        })
    }

    #[cfg(test)]
    pub(crate) fn payload_read_authorized(&self, ctx: &ToolContext) -> bool {
        self.live_auxiliary_tool(ctx, "jobs_read", aw_agent_core::ToolEffect::Read)
    }

    /// Control effects need their own current exact ToolPolicy and live Actor
    /// Envelope grant, even if the caller already knows the Job's reference.
    #[cfg(test)]
    pub(crate) fn control_authorized(&self, ctx: &ToolContext, name: &str) -> bool {
        self.live_auxiliary_tool(ctx, name, aw_agent_core::ToolEffect::Control)
    }

    /// Fence Through-ACK and Finish to the captured namespace and exact Control grant.
    /// Actor callbacks run before the runtime guard. Never wait for that guard
    /// under authority: Graph admission can hold it while checking authority.
    pub(crate) fn with_finite_ack_commit<T>(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        id: &str,
        commit: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        if ctx.effect != aw_agent_core::ToolEffect::Control {
            return Err(Error::Denied(
                "Job ACK requires an admitted Control operation",
            ));
        }
        let (generation, current) = self.current_host(ctx)?;
        if !Arc::ptr_eq(&current, host) {
            return Err(Error::Denied("Job ACK scope is no longer live"));
        }
        let binding = self
            .authority
            .permitted_binding(&ctx.actor, "jobs_ack")
            .map_err(|_| Error::Denied("Job ACK Control authority is not live"))?;
        if binding.effect != aw_agent_core::ToolEffect::Control
            || binding.execution_site != ctx.execution_site
        {
            return Err(Error::Denied("Job ACK Control authority is not live"));
        }
        ctx.authorize_peer_tool(&binding)?;
        if !host.payload_authorized(&ctx.actor, id) {
            return Err(Error::Denied("Job ACK Control authority is not live"));
        }
        let mut outcome = None;
        let mut attempted = false;
        let guarded = self
            .authority
            .with_revalidated_binding(&ctx.actor, &binding, || {
                ctx.with_peer_tool_commit(&binding, || {
                    outcome = Some((|| {
                        let state = self.state.try_lock().map_err(|error| match error {
                            std::sync::TryLockError::WouldBlock => {
                                Error::Conflict("Job namespace is busy; retry ACK")
                            }
                            std::sync::TryLockError::Poisoned(_) => {
                                Error::Protocol("Job runtime state poisoned")
                            }
                        })?;
                        if state.generation != generation
                            || !Arc::ptr_eq(&state.host, host)
                            || !state.scope.matches_context(ctx.scope.as_ref())
                        {
                            return Err(Error::Denied("Job ACK scope is no longer live"));
                        }
                        state.host.bind_execution_owner(ctx)?;
                        ctx.check_cancellation()?;
                        attempted = true;
                        commit()
                    })());
                    Ok(())
                })
            });
        if guarded.is_err() && attempted {
            return Err(Error::Transport(
                "Job ACK outcome uncertain; inspect before retry",
            ));
        }
        match outcome {
            Some(outcome) => outcome,
            None if matches!(guarded, Err(Error::Cancelled)) => Err(Error::Cancelled),
            None if guarded.is_err() => Err(Error::Denied(
                "Job ACK Control or Actor Envelope revoked before commit",
            )),
            None => Err(Error::Protocol(
                "Job ACK gate returned without executing its commit",
            )),
        }
    }

    #[cfg(test)]
    fn live_auxiliary_tool(
        &self,
        ctx: &ToolContext,
        name: &str,
        effect: aw_agent_core::ToolEffect,
    ) -> bool {
        self.authority
            .permitted_binding(&ctx.actor, name)
            .is_ok_and(|binding| {
                binding.effect == effect && ctx.authorize_peer_tool(&binding).is_ok()
            })
    }

    fn control_replay_key(generation: u64, ctx: &ToolContext, operation: &str) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"aw-job-control-invocation-v1\0");
        hash.update(generation.to_le_bytes());
        for part in [
            ctx.actor.as_str(),
            ctx.source.kind_label(),
            ctx.source.id.as_str(),
            ctx.execution_site.as_str(),
            ctx.call_id.as_str(),
            operation,
        ] {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part.as_bytes());
        }
        hash.update(ctx.source.epoch.to_le_bytes());
        hash.update(ctx.turn_id.to_le_bytes());
        if let Some(scope) = &ctx.scope {
            for part in [scope.session_id.as_str(), scope.branch_id.as_str()] {
                hash.update((part.len() as u64).to_le_bytes());
                hash.update(part.as_bytes());
            }
        }
        hash.finalize().into()
    }

    pub(crate) fn claim_control_replay(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        operation: &str,
        fingerprint: [u8; 32],
    ) -> Result<ControlReplayDecision> {
        if fingerprint == [0; 32] {
            return Err(Error::Denied("invalid control replay fingerprint"));
        }
        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
        if !Arc::ptr_eq(host, &state.host) || !state.scope.matches_context(ctx.scope.as_ref()) {
            return Err(Error::Denied(
                "Job runtime is bound to another live Session",
            ));
        }
        let key = Self::control_replay_key(state.generation, ctx, operation);
        if let Some(entry) = state.control_replays.get(&key) {
            if entry.wire_fingerprint != fingerprint {
                return Err(Error::Denied(
                    "control invocation identity reused with changed request",
                ));
            }
            return Ok(match &entry.state {
                ControlReplayState::Ready(receipt) => {
                    ControlReplayDecision::Existing(receipt.clone())
                }
                ControlReplayState::Pending | ControlReplayState::Unknown => {
                    ControlReplayDecision::Unknown
                }
            });
        }
        if state.control_replays.len() >= self.tool_limits.jobs.max_hidden_replays {
            return Err(Error::Limit("control replay capacity exhausted"));
        }
        state.control_replays.insert(
            key,
            ControlReplayEntry {
                wire_fingerprint: fingerprint,
                canonical_ref: None,
                state: ControlReplayState::Pending,
            },
        );
        Ok(ControlReplayDecision::New(key))
    }

    pub(crate) fn bind_control_replay_target(
        &self,
        key: [u8; 32],
        canonical_ref: &str,
    ) -> Result<()> {
        if canonical_ref.is_empty()
            || canonical_ref.len() > 2048
            || !canonical_ref.is_ascii()
            || canonical_ref.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid canonical control replay target"));
        }
        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
        let entry = state
            .control_replays
            .get_mut(&key)
            .ok_or(Error::Protocol("control replay claim disappeared"))?;
        match entry.canonical_ref.as_deref() {
            None => {
                entry.canonical_ref = Some(canonical_ref.to_owned());
                Ok(())
            }
            Some(existing) if existing == canonical_ref => Ok(()),
            Some(_) => Err(Error::Protocol(
                "control replay target changed after original resolution",
            )),
        }
    }

    /// The operation settled. A missing projection is a replayable static fact,
    /// not permission to repeat an effect or disclose the retired Job.
    pub(crate) fn finish_finite_control(
        &self,
        key: [u8; 32],
        canonical: String,
        projection: std::result::Result<ToolOutput, &'static str>,
        lost_receipt: &'static str,
    ) -> Result<ToolOutput> {
        let receipt = match &projection {
            Ok(output) => ControlReplayReceipt::new(Some(canonical), output.clone()),
            Err(message) => ControlReplayReceipt {
                canonical_ref: Some(canonical),
                output: ToolOutput::error(*message),
                disposition: ReplayDisposition::EvidenceUnavailable,
            },
        };
        if self.finish_control_replay(key, receipt).is_err() {
            self.mark_control_replay_unknown(key);
            return Err(Error::Transport(lost_receipt));
        }
        projection.map_err(Error::Transport)
    }

    pub(crate) fn finish_control_replay(
        &self,
        key: [u8; 32],
        mut receipt: ControlReplayReceipt,
    ) -> Result<()> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
        let entry = state
            .control_replays
            .get_mut(&key)
            .ok_or(Error::Protocol("control replay claim disappeared"))?;
        if receipt.canonical_ref.is_none() {
            receipt.canonical_ref = entry.canonical_ref.clone();
        }
        if entry.canonical_ref.is_none() {
            entry.canonical_ref = receipt.canonical_ref.clone();
        }
        if entry.canonical_ref != receipt.canonical_ref {
            return Err(Error::Protocol(
                "control replay receipt target differs from claimed target",
            ));
        }
        match &entry.state {
            ControlReplayState::Pending => {
                entry.state = ControlReplayState::Ready(receipt);
                Ok(())
            }
            ControlReplayState::Ready(existing) if existing == &receipt => Ok(()),
            _ => Err(Error::Protocol("control replay state changed unexpectedly")),
        }
    }

    pub(crate) fn mark_control_replay_unknown(&self, key: [u8; 32]) {
        if let Ok(mut state) = self.state.lock() {
            if let Some(entry) = state.control_replays.get_mut(&key) {
                if entry.state == ControlReplayState::Pending {
                    entry.state = ControlReplayState::Unknown;
                }
            }
        }
    }

    fn build_host(&self, scope: &LiveScope) -> Result<Arc<JobHost>> {
        Ok(Arc::new(JobHost::new_with_optional_root(
            self.root.clone(),
            self.source_graph.clone(),
            self.authority.clone(),
            JobHostConfig {
                session: scope.session().to_owned(),
                branch: scope.branch().to_owned(),
                tool_limits: self.tool_limits,
                shells: self.shells.clone(),
                native_tools: self.native_tools.clone(),
                parallelism: self.parallelism.clone(),
                exposure: self.exposure.clone(),
                agent_jobs: self.agent_jobs.clone(),
                graph_policy: self.graph_policy.clone(),
                graph_host_tools: self.graph_host_tools.clone(),
                max_graph_nodes: self.max_graph_nodes,
            },
        )?))
    }

    pub(crate) fn register_shell(&self, shell: Arc<shell::NativeShell>) -> Result<()> {
        self.tool_limits
            .validate_for_core_tools(self.native_tools.as_ref(), true, true)?;
        self.tool_limits.validate_job_runtime_capacity(
            self.parallelism.max_width().min(self.max_graph_nodes),
            self.max_graph_nodes,
            &self.native_tools,
            self.allow_agent_graph,
            Some(&shell),
        )?;
        self.shells.register(shell)
    }

    pub(crate) fn agent_jobs_router(
        &self,
    ) -> Result<Option<Arc<dyn crate::agent_jobs::AgentJobRouter>>> {
        self.agent_jobs.current()
    }

    pub(crate) fn wake_capable(&self) -> bool {
        self.allow_wake
    }

    pub(crate) fn prepare_initial_wake(
        &self,
        ctx: &ToolContext,
        rules: EventRuleSet,
    ) -> Result<Option<InitialWake>> {
        if !self.allow_wake {
            return Err(Error::Denied(
                "constructor wake is unavailable for this Agent/host",
            ));
        }
        for rule in rules.as_slice() {
            match (rule.event, rule.mode) {
                (
                    aw_tools::job_event::JobEventKind::Result
                    | aw_tools::job_event::JobEventKind::Settled,
                    aw_tools::job_event::JobWakeMode::Auto
                    | aw_tools::job_event::JobWakeMode::Queue,
                ) => {}
                (aw_tools::job_event::JobEventKind::Attention, _) => {
                    return Err(Error::Denied(
                        "finite constructor wake does not expose attention",
                    ))
                }
                (_, _) => {
                    return Err(Error::Denied(
                        "finite constructor result/settled wake supports only auto or queue",
                    ))
                }
            }
        }
        if rules.is_empty() {
            return Ok(None);
        }
        let router = self
            .agent_jobs
            .current()?
            .ok_or(Error::Denied("constructor wake needs an Agent jobs router"))?;
        let recipient = router.wake_recipient(ctx)?.ok_or(Error::Denied(
            "current Agent has no bounded automatic-work wake authority",
        ))?;
        Ok(Some(InitialWake { recipient, rules }))
    }

    fn revalidate_initial_wake(&self, ctx: &ToolContext, wake: &InitialWake) -> Result<()> {
        if !self.allow_wake {
            return Err(Error::Denied("constructor wake capability was revoked"));
        }
        let router = self
            .agent_jobs
            .current()?
            .ok_or(Error::Denied("constructor wake router was removed"))?;
        router.revalidate_wake_recipient(ctx, &wake.recipient)
    }

    pub(crate) fn job_profile(&self) -> aw_tools::toolset::JobProfile {
        self.tool_limits.effective_job_profile()
    }

    pub(crate) fn job_list_limit(&self) -> usize {
        self.job_profile().list_page_max
    }
    pub(crate) fn result_limit(&self) -> usize {
        self.tool_limits.result_bytes
    }

    pub(crate) fn node_tools(&self) -> Vec<aw_tools::filesystem::batch::NodeTool> {
        let mut tools = self
            .native_tools
            .iter()
            .copied()
            .map(aw_tools::filesystem::batch::NodeTool::Native)
            .collect::<Vec<_>>();
        tools.extend(self.shells.node_tools());
        if self.allow_agent_graph {
            tools.push(aw_tools::filesystem::batch::NodeTool::Agent);
        }
        tools
    }

    pub(crate) fn validate_graph(&self, input: &Value) -> Result<()> {
        let host = self
            .state
            .lock()
            .map_err(|_| Error::Protocol("Job runtime state poisoned"))?
            .host
            .clone();
        host.validate_graph(input)
    }

    fn current_host(&self, ctx: &ToolContext) -> Result<(u64, Arc<JobHost>)> {
        let state = self
            .state
            .lock()
            .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
        if !state.scope.matches_context(ctx.scope.as_ref()) {
            return Err(Error::Denied(
                "Job runtime is bound to another live Session; finish scope replacement first",
            ));
        }
        state.host.bind_execution_owner(ctx)?;
        Ok((state.generation, state.host.clone()))
    }

    fn current_host_for_admission(&self, ctx: &ToolContext) -> Result<(u64, Arc<JobHost>)> {
        let state = self
            .state
            .lock()
            .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
        if !state.scope.matches_context(ctx.scope.as_ref()) {
            return Err(Error::Denied(
                "Job runtime is bound to another live Session; finish scope replacement first",
            ));
        }
        if state.closing {
            return Err(Error::Denied("Agent finite-work admission is closing"));
        }
        state.host.bind_execution_owner(ctx)?;
        Ok((state.generation, state.host.clone()))
    }

    fn runner_finished(&self, generation: u64, id: &str) {
        if let Ok(mut state) = self.state.lock() {
            if state.generation == generation {
                state.runners.remove(id);
                self.runner_change.notify_waiters();
            }
        }
    }

    /// Host lifecycle close for the exact Agent-owned finite-work namespace.
    /// JobManager remains the factual lifecycle owner; this only fences future
    /// admission, requests ordinary cancellation for every live runner, signals
    /// those exact runner tokens, and waits until the manager proves quiescence.
    pub async fn close_owner(&self, scope: Option<&InvocationScope>) -> Result<()> {
        let (generation, host, runners) = {
            let mut state = self
                .state
                .lock()
                .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
            if !state.scope.matches_context(scope) {
                return Err(Error::Denied(
                    "finite-work close targets another Agent Session",
                ));
            }
            state.closing = true;
            (
                state.generation,
                state.host.clone(),
                state
                    .runners
                    .iter()
                    .map(|(id, token)| (id.clone(), token.clone()))
                    .collect::<Vec<_>>(),
            )
        };

        let mut first_error = None;
        for (id, token) in runners {
            if let Err(error) = host.cancel(&id) {
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
            token.cancel();
        }
        if let Some(error) = first_error {
            return Err(error);
        }

        loop {
            let notified = self.runner_change.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            let runners_empty = {
                let state = self
                    .state
                    .lock()
                    .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
                if state.generation != generation
                    || !Arc::ptr_eq(&state.host, &host)
                    || !state.scope.matches_context(scope)
                {
                    return Err(Error::Denied(
                        "finite-work owner changed during Agent close",
                    ));
                }
                state.runners.is_empty()
            };
            if runners_empty {
                if host
                    .manager()
                    .has_nonterminal_jobs()
                    .map_err(|_| Error::Protocol("cannot inspect Agent finite-work settlement"))?
                {
                    return Err(Error::Conflict(
                        "Agent finite-work state remains unresolved after cancellation",
                    ));
                }
                return Ok(());
            }
            notified.await;
        }
    }

    fn spawn_runner(
        self: &Arc<Self>,
        generation: u64,
        host: Arc<JobHost>,
        ctx: &ToolContext,
        id: String,
        token: CancellationToken,
    ) -> Result<tokio::task::JoinHandle<Result<Snapshot>>> {
        let ownership_scope = ctx.execution_scope.clone();
        let ownership_lease = ownership_scope
            .as_ref()
            .map(|scope| scope.acquire())
            .transpose()?;
        let mut runner_ctx = ctx.clone();
        runner_ctx.cancellation = token.clone();
        let host_for_task = host.clone();
        let runtime: Weak<Self> = Arc::downgrade(self);
        let runner_id = id.clone();
        // Tokio tasks don't inherit the drive's task-local observer.
        let files = crate::native_filesystem::FileObserver::current();
        Ok(tokio::spawn(async move {
            let _ownership_lease = ownership_lease;
            let run = AssertUnwindSafe(async {
                host_for_task
                    .before_graph_run(&runner_ctx, &runner_id)
                    .await?;
                host_for_task
                    .run_graph_observed(&runner_ctx, &runner_id, token, &files)
                    .await
            })
            .catch_unwind()
            .await;
            let result = match run {
                Ok(Ok(snapshot)) => Ok(snapshot),
                Ok(Err(error)) => {
                    let _ = host_for_task.settle_runner_abort(&runner_id);
                    Err(error)
                }
                Err(_) => {
                    let _ = host_for_task.settle_runner_abort(&runner_id);
                    Err(Error::Protocol(
                        "native Job runner panicked; effect state fenced",
                    ))
                }
            };
            let publication = host_for_task
                .deliver_finite_terminal_events(&runner_id)
                .await;
            if let Some(scope) = ownership_scope.as_ref() {
                match host_for_task.manager().runtime_snapshot(&runner_id) {
                    Ok(snapshot)
                        if snapshot.journal_unknown
                            || snapshot.summary.is_some_and(|(primary, _, incomplete)| {
                                primary == aw_tools::filesystem::status::Primary::Unknown
                                    || incomplete
                            }) =>
                    {
                        scope.mark_unresolved();
                    }
                    Err(_) if result.is_err() => scope.mark_unresolved(),
                    _ => {}
                }
            }
            if let Some(runtime) = runtime.upgrade() {
                runtime.runner_finished(generation, &runner_id);
            }
            result.and_then(|snapshot| publication.map(|()| snapshot))
        }))
    }

    /// Admit and start one prepared Graph under the exact outer ToolContext.
    /// `expose=true` implements immediate durable/live handoff; optimistic batch
    /// starts hidden and may expose the same Job later.
    pub fn start_graph(
        self: &Arc<Self>,
        ctx: &ToolContext,
        ops: &Value,
        expose: bool,
    ) -> Result<StartedJob> {
        self.start_finite(ctx, ops, expose, FiniteJobKind::Graph)
    }

    fn start_finite(
        self: &Arc<Self>,
        ctx: &ToolContext,
        ops: &Value,
        expose: bool,
        kind: FiniteJobKind,
    ) -> Result<StartedJob> {
        let (generation, host) = self.current_host_for_admission(ctx)?;
        let prepared = host.prepare_finite(ctx, ops, kind)?;
        let token = CancellationToken::new();
        let id = {
            let mut state = self
                .state
                .lock()
                .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
            if state.generation != generation
                || !Arc::ptr_eq(&state.host, &host)
                || !state.scope.matches_context(ctx.scope.as_ref())
                || state.closing
            {
                return Err(Error::Denied("Job Session changed during Graph preflight"));
            }
            let id = if expose {
                host.admit_exposed(prepared)?
            } else {
                host.admit(prepared)?
            };
            if state.runners.insert(id.clone(), token.clone()).is_some() {
                return Err(Error::Protocol("duplicate Job runner identity"));
            }
            id
        };

        let task = self.spawn_runner(generation, host.clone(), ctx, id.clone(), token)?;
        Ok(StartedJob { id, host, task })
    }

    fn start_finite_with_initial_wake(
        self: &Arc<Self>,
        ctx: &ToolContext,
        ops: &Value,
        expose: bool,
        wake: InitialWake,
        kind: FiniteJobKind,
    ) -> Result<StartedJob> {
        self.revalidate_initial_wake(ctx, &wake)?;
        let (generation, host) = self.current_host_for_admission(ctx)?;
        let prepared = host.prepare_finite(ctx, ops, kind)?;
        let reservation = host.reserve_graph_admission(ctx, expose)?;
        let token = CancellationToken::new();
        let id = {
            let mut state = self
                .state
                .lock()
                .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
            if state.generation != generation
                || !Arc::ptr_eq(&state.host, &host)
                || !state.scope.matches_context(ctx.scope.as_ref())
                || state.closing
            {
                drop(state);
                let _ = host.release_graph_admission(&reservation);
                return Err(Error::Denied(
                    "Job Session changed during wake-enabled Graph admission",
                ));
            }
            self.revalidate_initial_wake(ctx, &wake)?;
            let id = host.admit_graph_reservation_with_wake(
                reservation,
                prepared,
                Some(&ctx.actor),
                Some((
                    &wake.recipient.canonical_ref,
                    &wake.recipient.authority_ref,
                    wake.rules.clone(),
                )),
            )?;
            if state.runners.insert(id.clone(), token.clone()).is_some() {
                let _ = host.revoke(&id);
                return Err(Error::Protocol("duplicate Job runner identity"));
            }
            id
        };
        let task = self.spawn_runner(generation, host.clone(), ctx, id.clone(), token)?;
        Ok(StartedJob { id, host, task })
    }

    /// Replay-safe Graph constructor. Memory-only callers commit replay
    /// identity before exposure or root execution.
    pub fn start_replay(
        self: &Arc<Self>,
        ctx: &ToolContext,
        ops: &Value,
        expose: bool,
    ) -> Result<StartDecision> {
        self.start_finite_replay(ctx, ops, expose, FiniteJobKind::Graph, None)
    }

    pub(crate) fn start_finite_replay(
        self: &Arc<Self>,
        ctx: &ToolContext,
        ops: &Value,
        expose: bool,
        kind: FiniteJobKind,
        wake: Option<InitialWake>,
    ) -> Result<StartDecision> {
        if let Some(wake) = wake {
            return self.start_replay_with_initial_wake(ctx, ops, expose, wake, kind);
        }
        // A journaled AW invocation already has a durable outer ToolStarted
        // replay/fencing identity. Do not create a redundant per-Job replay
        // ledger entry for it; the same outer journal prevents redispatch after
        // process replacement or response loss. Memory-only callers have no
        // such authority and use the bounded live JobManager replay ledger.
        if ctx.scope.is_some() {
            return self
                .start_finite(ctx, ops, expose, kind)
                .map(StartDecision::New);
        }
        let (generation, host) = self.current_host_for_admission(ctx)?;
        let prepared = host.prepare_finite(ctx, ops, kind)?;
        let namespace = format!(
            "job-create:{}:{}",
            ctx.scope
                .as_ref()
                .map_or_else(|| "memory".to_owned(), |scope| scope.session_id.clone()),
            ctx.scope
                .as_ref()
                .map_or_else(|| "main".to_owned(), |scope| scope.branch_id.clone())
        );
        let decision = {
            let state = self
                .state
                .lock()
                .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
            if state.generation != generation
                || !Arc::ptr_eq(&state.host, &host)
                || !state.scope.matches_context(ctx.scope.as_ref())
                || state.closing
            {
                return Err(Error::Denied("Job Session changed during Graph preflight"));
            }
            if expose {
                host.admit_replay_exposed(prepared, &namespace, &ctx.call_id)?
            } else {
                host.admit_replay(prepared, &namespace, &ctx.call_id)?
            }
        };
        match decision {
            crate::job_host::AdmissionDecision::Unknown => Ok(StartDecision::Unknown),
            crate::job_host::AdmissionDecision::Existing(id) => {
                Ok(StartDecision::Existing { id, host })
            }
            crate::job_host::AdmissionDecision::New(id) => {
                let token = CancellationToken::new();
                {
                    let mut state = self
                        .state
                        .lock()
                        .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
                    if state.generation != generation
                        || !Arc::ptr_eq(&state.host, &host)
                        || state.closing
                    {
                        let _ = host.revoke(&id);
                        return Err(Error::Denied("Job Session changed during replay admission"));
                    }
                    if state.runners.insert(id.clone(), token.clone()).is_some() {
                        return Err(Error::Protocol("duplicate Job runner identity"));
                    }
                }
                let task = self.spawn_runner(generation, host.clone(), ctx, id.clone(), token)?;
                Ok(StartDecision::New(StartedJob { id, host, task }))
            }
        }
    }

    fn start_replay_with_initial_wake(
        self: &Arc<Self>,
        ctx: &ToolContext,
        ops: &Value,
        expose: bool,
        wake: InitialWake,
        kind: FiniteJobKind,
    ) -> Result<StartDecision> {
        self.revalidate_initial_wake(ctx, &wake)?;
        if ctx.scope.is_some() {
            return self
                .start_finite_with_initial_wake(ctx, ops, expose, wake, kind)
                .map(StartDecision::New);
        }

        let (generation, host) = self.current_host_for_admission(ctx)?;
        let prepared = host.prepare_finite(ctx, ops, kind)?;
        let namespace = format!(
            "job-create:{}:{}",
            ctx.scope
                .as_ref()
                .map_or_else(|| "memory".to_owned(), |scope| scope.session_id.clone()),
            ctx.scope
                .as_ref()
                .map_or_else(|| "main".to_owned(), |scope| scope.branch_id.clone())
        );
        self.revalidate_initial_wake(ctx, &wake)?;
        let decision =
            host.admit_replay_with_initial_wake(crate::job_host::InitialWakeAdmissionRequest {
                prepared,
                namespace: &namespace,
                request_id: &ctx.call_id,
                reserve_exposed: expose,
                actor: &ctx.actor,
                recipient_ref: &wake.recipient.canonical_ref,
                recipient_authority_ref: &wake.recipient.authority_ref,
                rules: wake.rules.clone(),
            })?;
        match decision {
            crate::job_host::AdmissionDecision::Unknown => Ok(StartDecision::Unknown),
            crate::job_host::AdmissionDecision::Existing(id) => {
                Ok(StartDecision::Existing { id, host })
            }
            crate::job_host::AdmissionDecision::New(id) => {
                let token = CancellationToken::new();
                {
                    let mut state = self
                        .state
                        .lock()
                        .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
                    if state.generation != generation
                        || !Arc::ptr_eq(&state.host, &host)
                        || !state.scope.matches_context(ctx.scope.as_ref())
                        || state.closing
                    {
                        let _ = host.revoke(&id);
                        return Err(Error::Denied(
                            "Job Session changed during wake replay admission",
                        ));
                    }
                    if state.runners.insert(id.clone(), token.clone()).is_some() {
                        return Err(Error::Protocol("duplicate Job runner identity"));
                    }
                }
                let task = self.spawn_runner(generation, host.clone(), ctx, id.clone(), token)?;
                Ok(StartDecision::New(StartedJob { id, host, task }))
            }
        }
    }

    /// Batch-only advanced admission. Durable AW policy may revise arguments
    /// before Graph sealing while the final Job ID/capacity/exposure position is
    /// already reserved. Local/no-router and memory-only callers preserve the
    /// existing start_replay path exactly.
    pub async fn start_replay_presealed(
        self: &Arc<Self>,
        ctx: &ToolContext,
        ops: &Value,
        expose: bool,
    ) -> Result<StartDecision> {
        self.start_replay_presealed_with_initial_wake(ctx, ops, expose, None)
            .await
    }

    pub(crate) async fn start_replay_presealed_with_initial_wake(
        self: &Arc<Self>,
        ctx: &ToolContext,
        ops: &Value,
        expose: bool,
        initial_wake: Option<InitialWake>,
    ) -> Result<StartDecision> {
        if let Some(wake) = initial_wake.as_ref() {
            self.revalidate_initial_wake(ctx, wake)?;
        }
        let Some(router) = self.graph_policy.current()? else {
            return self.start_finite_replay(ctx, ops, expose, FiniteJobKind::Graph, initial_wake);
        };
        if ctx.scope.is_none() {
            return self.start_finite_replay(ctx, ops, expose, FiniteJobKind::Graph, initial_wake);
        }

        let (generation, host) = self.current_host_for_admission(ctx)?;
        let draft = host.prepare(ctx, ops)?;
        let reservation = host.reserve_graph_admission(ctx, expose)?;
        let request = match host.graph_preseal_request(reservation.id(), ops, &draft) {
            Ok(request) => request,
            Err(error) => {
                let _ = host.release_graph_admission(&reservation);
                return Err(error);
            }
        };
        let decision = match router.before_seal(ctx, request).await {
            Ok(decision) => decision,
            Err(error) => {
                let _ = host.release_graph_admission(&reservation);
                return Err(error);
            }
        };
        if let Err(error) =
            crate::operation_router::validate_preseal_graph_revision(ops, &decision.graph)
        {
            let _ = router.abandon_preseal(reservation.id());
            let _ = host.release_graph_admission(&reservation);
            return Err(error);
        }

        let mut overrides = BTreeMap::new();
        let node_count = draft.node_count();
        for override_footprint in decision.footprint_overrides {
            if override_footprint.coordinate == 0
                || override_footprint.coordinate as usize > node_count
                || overrides
                    .insert(override_footprint.coordinate, override_footprint.footprint)
                    .is_some()
            {
                let _ = router.abandon_preseal(reservation.id());
                let _ = host.release_graph_admission(&reservation);
                return Err(Error::Denied(
                    "pre-seal Graph footprint overrides must be unique valid coordinates",
                ));
            }
        }

        let prepared = match host.prepare_with_footprints(
            ctx,
            &decision.graph,
            &overrides,
            FiniteJobKind::Graph,
        ) {
            Ok(prepared) => prepared,
            Err(error) => {
                let _ = router.abandon_preseal(reservation.id());
                let _ = host.release_graph_admission(&reservation);
                return Err(error);
            }
        };
        let token = CancellationToken::new();
        let id = {
            let mut state = self
                .state
                .lock()
                .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
            if state.generation != generation
                || !Arc::ptr_eq(&state.host, &host)
                || !state.scope.matches_context(ctx.scope.as_ref())
                || state.closing
            {
                drop(state);
                let _ = router.abandon_preseal(reservation.id());
                let _ = host.release_graph_admission(&reservation);
                return Err(Error::Denied(
                    "Job Session changed during pre-seal Graph admission",
                ));
            }
            let reservation_id = reservation.id().to_owned();
            if let Some(wake) = initial_wake.as_ref() {
                if let Err(error) = self.revalidate_initial_wake(ctx, wake) {
                    drop(state);
                    let _ = router.abandon_preseal(&reservation_id);
                    let _ = host.release_graph_admission(&reservation);
                    return Err(error);
                }
            }
            let admitted = match initial_wake.as_ref() {
                Some(wake) => host.admit_graph_reservation_with_wake(
                    reservation,
                    prepared,
                    Some(&ctx.actor),
                    Some((
                        &wake.recipient.canonical_ref,
                        &wake.recipient.authority_ref,
                        wake.rules.clone(),
                    )),
                ),
                None => host.admit_graph_reservation(reservation, prepared),
            };
            let id = match admitted {
                Ok(id) => id,
                Err(error) => {
                    let _ = router.abandon_preseal(&reservation_id);
                    return Err(error);
                }
            };
            if state.runners.insert(id.clone(), token.clone()).is_some() {
                let _ = router.abandon_preseal(&id);
                let _ = host.revoke(&id);
                return Err(Error::Protocol("duplicate Job runner identity"));
            }
            id
        };
        let task = self.spawn_runner(generation, host.clone(), ctx, id.clone(), token)?;
        Ok(StartDecision::New(StartedJob { id, host, task }))
    }

    // Local runner cleanup only. Public cancellation goes through cancel_finite.
    pub(crate) fn cancel_runner(&self, ctx: &ToolContext, id: &str) -> Result<()> {
        let (_, host) = self.current_host(ctx)?;
        host.manager()
            .get(id)
            .map_err(|_| Error::Denied("Job is not exposed or missing"))?;
        host.cancel(id)?;
        let token = self
            .state
            .lock()
            .map_err(|_| Error::Protocol("Job runtime state poisoned"))?
            .runners
            .get(id)
            .cloned();
        if let Some(token) = token {
            token.cancel();
        }
        Ok(())
    }

    pub fn restart_graph(
        self: &Arc<Self>,
        ctx: &ToolContext,
        source_id: &str,
    ) -> Result<(crate::job_host::AdmissionDecision, Option<StartedJob>)> {
        let (generation, host) = self.current_host_for_admission(ctx)?;
        let decision = host.restart(ctx, source_id)?;
        let id = match &decision {
            crate::job_host::AdmissionDecision::New(id) => id.clone(),
            _ => return Ok((decision, None)),
        };
        let token = CancellationToken::new();
        {
            let mut state = self
                .state
                .lock()
                .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
            if state.generation != generation || !Arc::ptr_eq(&state.host, &host) || state.closing {
                let _ = host.revoke(&id);
                return Err(Error::Denied(
                    "Job Session changed during restart admission",
                ));
            }
            if state.runners.insert(id.clone(), token.clone()).is_some() {
                return Err(Error::Protocol("duplicate restarted Job runner identity"));
            }
        }
        let task = self.spawn_runner(generation, host.clone(), ctx, id.clone(), token)?;
        Ok((
            decision,
            Some(StartedJob {
                id: id.clone(),
                host,
                task,
            }),
        ))
    }

    pub fn host_for(&self, ctx: &ToolContext) -> Result<Arc<JobHost>> {
        self.current_host(ctx).map(|(_, host)| host)
    }

    #[cfg(test)]
    pub(crate) fn test_scope_identity(&self) -> (String, String) {
        let state = self.state.lock().expect("Job runtime state poisoned");
        (
            state.scope.session().to_owned(),
            state.scope.branch().to_owned(),
        )
    }
}

impl aw_agent_core::ToolPolicyLifecycle for JobRuntime {
    fn validate_parallelism(
        &self,
        next: aw_agent_core::ToolParallelism,
    ) -> aw_agent_core::Result<()> {
        next.validate()?;
        let state = self
            .state
            .lock()
            .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
        if !state.runners.is_empty()
            || state
                .host
                .manager()
                .has_nonterminal_jobs()
                .map_err(|_| Error::Protocol("cannot inspect live Job session"))?
        {
            return Err(Error::Conflict(
                "tool parallel policy cannot change while Jobs are live",
            ));
        }
        Ok(())
    }

    fn apply_parallelism(&self, next: aw_agent_core::ToolParallelism) {
        self.parallelism.apply(next);
    }
}

impl InvocationScopeLifecycle for JobRuntime {
    fn replace_scope(
        &self,
        previous: Option<&InvocationScope>,
        next: Option<&InvocationScope>,
    ) -> aw_agent_core::Result<()> {
        if previous == next {
            return Ok(());
        }
        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::Protocol("Job runtime state poisoned"))?;
        for (id, token) in &state.runners {
            let _ = state.host.revoke(id);
            token.cancel();
        }
        if !state.runners.is_empty()
            || state
                .host
                .manager()
                .has_nonterminal_jobs()
                .map_err(|_| Error::Protocol("cannot inspect live Job session"))?
        {
            return Err(Error::Conflict(
                "live Jobs are cancelling for Session replacement; retry after they settle",
            ));
        }
        let scope = match next {
            Some(scope) => LiveScope::Journal(scope.clone()),
            None => LiveScope::memory()?,
        };
        let host = self.build_host(&scope)?;
        state.generation = state
            .generation
            .checked_add(1)
            .ok_or(Error::Limit("Job runtime scope generations exhausted"))?;
        #[cfg(target_os = "linux")]
        {
            state.file_scope.retire();
            state.file_scope = Arc::new(HostRegistration::default());
        }
        state.scope = scope;
        state.host = host;
        state.closing = false;
        state.runners.clear();
        state.control_replays.clear();
        Ok(())
    }
}

impl Drop for JobRuntime {
    fn drop(&mut self) {
        if let Ok(state) = self.state.get_mut() {
            for (id, token) in &state.runners {
                let _ = state.host.revoke(id);
                token.cancel();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{configure, LocalToolOptions, ToolMode};
    use aw_agent_core::{
        Agent, AgentOptions, ModelCall, ModelFuture, ModelOutput, PrincipalId, Provider,
        ToolEffect, ToolSource,
    };
    use std::fs;
    #[cfg(unix)]
    use std::path::PathBuf;

    struct UnusedProvider;
    impl Provider for UnusedProvider {
        fn invoke<'a>(&'a self, _: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }

    #[derive(Default)]
    struct ReplayRouter {
        on_read: Mutex<Option<Box<dyn FnOnce() + Send>>>,
        kind_probe: Option<Arc<aw_tools::filesystem::job_manager::JobManager>>,
        published_kinds: Mutex<HashMap<String, FiniteJobKind>>,
        settled_refs: Mutex<Vec<String>>,
        parent: std::sync::Mutex<String>,
        seen_refs: std::sync::Mutex<Vec<String>>,
        deliveries: std::sync::Mutex<Vec<aw_tools::job_event::JobEventDelivery>>,
        recipient: String,
        mints: std::sync::atomic::AtomicUsize,
    }

    impl crate::agent_jobs::AgentJobRouter for ReplayRouter {
        fn hold_native_tool_layout(
            &self,
            _: &ToolContext,
            _: &std::path::Path,
        ) -> Result<Box<dyn Send>> {
            Ok(Box::new(()))
        }

        fn hold_native_finite_layout(
            &self,
            _: &crate::agent_jobs::FiniteExposureOwner,
            _: &str,
            _: &std::path::Path,
        ) -> Result<Box<dyn Send>> {
            Ok(Box::new(()))
        }

        fn prepare_finite_process_launch(
            &self,
            _: &crate::agent_jobs::FiniteExposureOwner,
            _: &str,
        ) -> Result<crate::agent_jobs::FiniteProcessLaunch> {
            Ok(Box::new(|launch| {
                launch();
                Ok(())
            }))
        }

        fn settle_finite(
            &self,
            _: &crate::agent_jobs::FiniteExposureOwner,
            reference: &str,
        ) -> Result<()> {
            self.settled_refs.lock().unwrap().push(reference.to_owned());
            Ok(())
        }

        fn publish_finite(
            &self,
            _: &crate::agent_jobs::FiniteExposureOwner,
            reference: &str,
        ) -> Result<()> {
            if let Some(manager) = &self.kind_probe {
                let id = reference.rsplit_once("/j:").unwrap().1;
                self.published_kinds
                    .lock()
                    .unwrap()
                    .entry(id.into())
                    .or_insert_with(|| {
                        assert!(matches!(
                            manager.get(id),
                            Err(aw_tools::filesystem::job_manager::Error::NotExposed)
                        ));
                        manager
                            .finite_kind(id)
                            .expect("kind must precede first publication")
                    });
            }
            Ok(())
        }

        fn resolve_control_ref(
            &self,
            _ctx: &ToolContext,
            reference: &str,
        ) -> Result<Option<String>> {
            self.seen_refs.lock().unwrap().push(reference.to_owned());
            if reference == "^" {
                return Ok(Some(self.parent.lock().unwrap().clone()));
            }
            if reference.starts_with("/d:") {
                return Ok(Some(reference.to_owned()));
            }
            Ok(None)
        }

        fn wake_recipient(
            &self,
            _ctx: &ToolContext,
        ) -> Result<Option<crate::agent_jobs::AgentWakeRecipient>> {
            self.mints.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(Some(crate::agent_jobs::AgentWakeRecipient {
                canonical_ref: self.recipient.clone(),
                authority_ref: "jwa_fixture".into(),
            }))
        }

        fn revalidate_wake_recipient(
            &self,
            _ctx: &ToolContext,
            recipient: &crate::agent_jobs::AgentWakeRecipient,
        ) -> Result<()> {
            if recipient.canonical_ref != self.recipient || recipient.authority_ref != "jwa_fixture"
            {
                return Err(Error::Denied("fixture wake admission changed"));
            }
            Ok(())
        }

        fn get<'a>(
            &'a self,
            _ctx: &'a ToolContext,
            _request: crate::agent_jobs::AgentJobGet,
        ) -> crate::agent_jobs::AgentJobFuture<'a> {
            Box::pin(async { Ok(None) })
        }
        fn read<'a>(
            &'a self,
            _ctx: &'a ToolContext,
            request: crate::agent_jobs::AgentJobRead,
        ) -> crate::agent_jobs::AgentJobFuture<'a> {
            Box::pin(async move {
                let change = self.on_read.lock().unwrap().take();
                if let Some(change) = change {
                    change();
                }
                Ok((request.reference == ".").then(|| ToolOutput::text("history")))
            })
        }
        fn send<'a>(
            &'a self,
            _ctx: &'a ToolContext,
            _request: crate::agent_jobs::AgentJobSend,
        ) -> crate::agent_jobs::AgentJobFuture<'a> {
            Box::pin(async { Ok(None) })
        }
        fn cancel<'a>(
            &'a self,
            _ctx: &'a ToolContext,
            _request: crate::agent_jobs::AgentJobCancel,
        ) -> crate::agent_jobs::AgentJobFuture<'a> {
            Box::pin(async { Ok(None) })
        }
        fn admit_event<'a>(
            &'a self,
            delivery: aw_tools::job_event::JobEventDelivery,
        ) -> crate::agent_jobs::AgentEventFuture<'a> {
            self.deliveries.lock().unwrap().push(delivery);
            Box::pin(async { Ok(()) })
        }
    }

    #[tokio::test]
    async fn finite_terminal_checkpoint_commits_result_and_settled_before_delivery() {
        let root =
            std::env::temp_dir().join(format!("aw-job-event-terminal-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "terminal\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = configure(
            Agent::builder().model(
                Arc::new(UnusedProvider),
                AgentOptions::new("fixture", "model"),
            ),
            actor.clone(),
            &LocalToolOptions::new(&root, ToolMode::ReadOnly),
        )
        .unwrap()
        .build()
        .unwrap();
        let router = Arc::new(ReplayRouter {
            parent: std::sync::Mutex::new("/d:0/i:0/p:0/a:parent".into()),
            recipient: "/d:0/i:0/p:0/a:child".into(),
            ..Default::default()
        });
        let router_slot = Arc::new(crate::agent_jobs::AgentJobRouterSlot::default());
        router_slot.replace(router.clone()).unwrap();
        let root_handle = Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap());
        let runtime = JobRuntime::new_with_native_tools_bounded(
            root_handle.clone(),
            agent.tool_binding_authority(),
            crate::LocalToolLimits::default(),
            crate::LocalToolConcurrency::default(),
            JobRuntimeOptions {
                root_path: Some(root.clone()),
                agent_jobs: router_slot,
                ..Default::default()
            },
            vec![aw_tools::filesystem::schema::Tool::Read],
        )
        .unwrap();
        let scope = InvocationScope {
            session_id: "fixture-source".into(),
            branch_id: "main".into(),
        };
        runtime.replace_scope(None, Some(&scope)).unwrap();
        let ctx = ToolContext {
            actor: actor.clone(),
            turn_id: 1,
            call_id: "event-source".into(),
            source: ToolSource::trusted_host(),
            effect: ToolEffect::Read,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: agent.default_identity().unwrap(),
            scope: Some(scope),
            execution_owner: Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    "/d:0/i:0/p:0/a:0",
                    "fixture-source",
                    "main",
                )
                .unwrap(),
            ),
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        let direct = crate::native_filesystem::ambient::AmbientRoot::new(
            root_handle.clone(),
            Some(root.clone()),
            runtime.agent_jobs.clone(),
        )
        .for_tool(
            &agent.tool_binding_authority(),
            aw_tools::filesystem::schema::Tool::Read,
        );
        let refused = |worker: crate::native_filesystem::ambient::DirectWorker| {
            worker.run_blocking(ctx.clone(), |_, _| -> Result<()> {
                panic!("a replacement cannot admit an earlier worker")
            })
        };
        let queued = direct.worker(&ctx).unwrap();
        runtime.agent_jobs.replace(router.clone()).unwrap();
        assert!(matches!(
            refused(queued).await.unwrap(),
            Err(Error::Denied("Agent Job router registration changed"))
        ));
        let queued = direct.worker(&ctx).unwrap();
        let mut sibling = agent.fresh_execution_identity().unwrap();
        sibling
            .revoke_registered_source_tool(&actor, "read", &ToolSource::trusted_host())
            .unwrap();
        sibling
            .permit_registered_host_tool(actor.clone(), "read")
            .unwrap();
        assert!(matches!(
            refused(queued).await.unwrap(),
            Err(Error::Denied(_))
        ));

        let pathless = crate::native_filesystem::ambient::AmbientRoot::new(
            root_handle,
            None,
            runtime.agent_jobs.clone(),
        );
        assert!(matches!(
            pathless.worker(&ctx),
            Err(Error::Denied(
                "routed native Tool requires a configured root"
            ))
        ));
        let host = runtime.host_for(&ctx).unwrap();
        let graph = serde_json::json!({
            "ops":[["read",{"path":"a.txt","numbered":false}]]
        });
        let prepared = host.prepare(&ctx, &graph).unwrap();
        let rules = aw_tools::job_event::EventRuleSet::new([
            aw_tools::job_event::EventRule::new(
                aw_tools::job_event::JobEventKind::Result,
                aw_tools::job_event::JobWakeMode::Auto,
            ),
            aw_tools::job_event::EventRule::new(
                aw_tools::job_event::JobEventKind::Settled,
                aw_tools::job_event::JobWakeMode::Queue,
            ),
        ])
        .unwrap();
        let decision = host
            .admit_replay_with_initial_wake(crate::job_host::InitialWakeAdmissionRequest {
                prepared,
                namespace: "fixture",
                request_id: "constructor",
                reserve_exposed: true,
                actor: &actor,
                recipient_ref: &router.recipient,
                recipient_authority_ref: "jwa_constructor",
                rules,
            })
            .unwrap();
        let crate::job_host::AdmissionDecision::New(id) = decision else {
            panic!("new constructor expected");
        };
        let snapshot = host
            .run_graph(&ctx, &id, CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(
            snapshot.lifecycle,
            aw_tools::filesystem::job::Lifecycle::Terminal
        );
        host.deliver_finite_terminal_events(&id).await.unwrap();
        let deliveries = router.deliveries.lock().unwrap().clone();
        assert_eq!(deliveries.len(), 2);
        assert_eq!(deliveries[0].event_rev, deliveries[1].event_rev);
        assert_eq!(deliveries[0].subscription_generation, 1);
        assert_eq!(deliveries[1].subscription_generation, 1);
        assert!(
            host.commit_finite_terminal_events(&id).unwrap().is_empty(),
            "terminal source checkpoint must commit only once"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn constructor_wake_precedes_fast_roots_and_is_replay_semantics() {
        let root = std::env::temp_dir().join(format!("aw-constructor-wake-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("fast.txt"), "fast\n").unwrap();

        let actor = PrincipalId::new("local").unwrap();
        let agent = configure(
            Agent::builder().model(
                Arc::new(UnusedProvider),
                AgentOptions::new("fixture", "model"),
            ),
            actor.clone(),
            &LocalToolOptions::new(&root, ToolMode::ReadOnly),
        )
        .unwrap()
        .build()
        .unwrap();
        let router = Arc::new(ReplayRouter {
            parent: std::sync::Mutex::new("/d:0/i:0/p:0/a:parent".into()),
            recipient: "/d:0/i:0/p:0/a:recipient".into(),
            ..Default::default()
        });
        let slot = Arc::new(crate::agent_jobs::AgentJobRouterSlot::default());
        slot.replace(router.clone()).unwrap();
        let runtime = JobRuntime::new_with_native_tools_bounded(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            crate::LocalToolLimits::default(),
            crate::LocalToolConcurrency::default(),
            JobRuntimeOptions {
                root_path: Some(root.clone()),
                agent_jobs: slot,
                allow_wake: true,
                ..Default::default()
            },
            vec![aw_tools::filesystem::schema::Tool::Read],
        )
        .unwrap();
        let (runtime_session, runtime_branch) = {
            let state = runtime.state.lock().unwrap();
            (
                state.scope.session().to_owned(),
                state.scope.branch().to_owned(),
            )
        };
        let ctx = ToolContext {
            actor,
            turn_id: 1,
            call_id: "constructor-wake".into(),
            source: ToolSource::trusted_host(),
            effect: ToolEffect::Control,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: agent.default_identity().unwrap(),
            scope: None,
            execution_owner: Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    "/d:0/i:0/p:0/a:0",
                    runtime_session,
                    runtime_branch,
                )
                .unwrap(),
            ),
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        let graph = serde_json::json!({
            "ops":[["read",{"path":"fast.txt","numbered":false}]]
        });
        let rules = aw_tools::job_event::EventRuleSet::new([
            aw_tools::job_event::EventRule::new(
                aw_tools::job_event::JobEventKind::Result,
                aw_tools::job_event::JobWakeMode::Queue,
            ),
            aw_tools::job_event::EventRule::new(
                aw_tools::job_event::JobEventKind::Settled,
                aw_tools::job_event::JobWakeMode::Auto,
            ),
        ])
        .unwrap();
        let wake = runtime
            .prepare_initial_wake(&ctx, rules.clone())
            .unwrap()
            .unwrap();
        let first = runtime
            .start_replay_with_initial_wake(&ctx, &graph, false, wake, FiniteJobKind::Graph)
            .unwrap();
        let StartDecision::New(started) = first else {
            panic!("first constructor wake must create one Job")
        };
        let first_id = started.id.clone();
        let host = started.host.clone();
        let snapshot = started.task.await.unwrap().unwrap();
        assert_eq!(
            snapshot.lifecycle,
            aw_tools::filesystem::job::Lifecycle::Terminal
        );
        let deliveries = router.deliveries.lock().unwrap().clone();
        assert_eq!(deliveries.len(), 2);
        assert_eq!(deliveries[0].event_rev, deliveries[1].event_rev);
        assert!(deliveries
            .iter()
            .all(|delivery| delivery.recipient_ref == router.recipient));

        // A hidden foreground completion produces no public Event. Promoting
        // its already-terminal handle must publish the same original root.
        assert!(router.settled_refs.lock().unwrap().is_empty());
        host.expose(&first_id).unwrap();
        let first_ref = router.settled_refs.lock().unwrap().clone();
        assert_eq!(first_ref.len(), 1);
        assert!(first_ref[0].ends_with(&format!("/j:{first_id}")));

        // Conversely, when the handle is already public at admission, the
        // later runner completion performs publication without a second expose.
        let mut visible_ctx = ctx.clone();
        visible_ctx.call_id = "expose-before-settle".to_owned();
        let StartDecision::New(visible) = runtime.start_replay(&visible_ctx, &graph, true).unwrap()
        else {
            panic!("independent public graph must start")
        };
        let visible_id = visible.id.clone();
        visible.task.await.unwrap().unwrap();
        let settled = router.settled_refs.lock().unwrap().clone();
        assert_eq!(settled.len(), 2);
        assert!(settled[1].ends_with(&format!("/j:{visible_id}")));

        let same = runtime.prepare_initial_wake(&ctx, rules).unwrap().unwrap();
        match runtime
            .start_replay_with_initial_wake(&ctx, &graph, false, same, FiniteJobKind::Graph)
            .unwrap()
        {
            StartDecision::Existing { id, .. } => assert_eq!(id, first_id),
            _ => panic!("matching constructor replay must return the same Job"),
        }
        assert_eq!(
            router.deliveries.lock().unwrap().len(),
            2,
            "matching replay must not fire terminal events again"
        );

        let changed_rules =
            aw_tools::job_event::EventRuleSet::new([aw_tools::job_event::EventRule::new(
                aw_tools::job_event::JobEventKind::Result,
                aw_tools::job_event::JobWakeMode::Queue,
            )])
            .unwrap();
        let changed = runtime
            .prepare_initial_wake(&ctx, changed_rules)
            .unwrap()
            .unwrap();
        assert!(
            runtime
                .start_replay_with_initial_wake(&ctx, &graph, false, changed, FiniteJobKind::Graph)
                .is_err(),
            "wake rules are constructor replay semantics"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn failed_immediate_exposure_does_not_leave_hidden_nonterminal_job() {
        let root = std::env::temp_dir().join(format!(
            "aw-job-runtime-exposure-capacity-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "a\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let builder = Agent::builder().model(
            Arc::new(UnusedProvider),
            AgentOptions::new("fixture", "model"),
        );
        let tools = LocalToolOptions::new(&root, ToolMode::ReadOnly);
        let agent = configure(builder, actor.clone(), &tools)
            .unwrap()
            .build()
            .unwrap();
        let runtime = JobRuntime::new(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            Limits {
                max_retained_jobs: 3,
                max_exposed_jobs: 1,
                max_hidden_jobs: 2,
                ..Limits::default()
            },
        )
        .unwrap();
        let (runtime_session, runtime_branch) = runtime.test_scope_identity();
        let ctx = ToolContext {
            actor,
            turn_id: 1,
            call_id: "exposure-capacity".into(),
            source: ToolSource::trusted_host(),
            effect: ToolEffect::Read,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            identity: agent.default_identity().unwrap(),
            scope: None,
            execution_owner: Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    "/d:0/i:0/p:0/a:0",
                    runtime_session,
                    runtime_branch,
                )
                .unwrap(),
            ),
            result_budget_bytes: crate::LocalToolLimits::default().result_bytes,
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        let graph = serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]});
        let host = runtime.host_for(&ctx).unwrap();
        let first = host.prepare(&ctx, &graph).unwrap();
        let first_id = host.admit(first).unwrap();
        host.expose(&first_id).unwrap();

        assert!(runtime.start_graph(&ctx, &graph, true).is_err());
        host.run_graph(&ctx, &first_id, CancellationToken::new())
            .await
            .unwrap();
        assert!(
            !host.manager().has_nonterminal_jobs().unwrap(),
            "failed exposed admission must not leave an unreachable hidden Job"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn memory_runtime_runs_hidden_job_and_scope_replacement_discards_terminal_namespace() {
        let root = std::env::temp_dir().join(format!("aw-job-runtime-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "a\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let builder = Agent::builder().model(
            Arc::new(UnusedProvider),
            AgentOptions::new("fixture", "model"),
        );
        let tools = LocalToolOptions::new(&root, ToolMode::ReadOnly);
        let configured = crate::configure_with_runtime(builder, actor.clone(), &tools).unwrap();
        let runtime = configured.job_runtime.unwrap();
        let mut agent = configured.builder.build().unwrap();
        let mut other = Agent::builder()
            .model(
                Arc::new(UnusedProvider),
                AgentOptions::new("fixture", "model"),
            )
            .build()
            .unwrap();
        assert!(runtime.bind_memory_owner(&mut other).is_err());
        assert!(other.execution_binding().is_none());
        runtime.bind_memory_owner(&mut agent).unwrap();
        let ctx = ToolContext {
            actor: actor.clone(),
            turn_id: 1,
            call_id: "batch".into(),
            source: ToolSource::trusted_host(),
            effect: ToolEffect::Unknown,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: agent.default_identity().unwrap(),
            scope: None,
            execution_owner: agent.execution_binding().cloned(),
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        let started = runtime
            .start_graph(
                &ctx,
                &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
                false,
            )
            .unwrap();
        assert_eq!(
            started.host.manager().finite_kind(&started.id),
            Ok(FiniteJobKind::Graph)
        );
        let snapshot = started.task.await.unwrap().unwrap();
        assert_eq!(snapshot.finished, 1);
        assert!(started.host.manager().get(&started.id).is_err());
        runtime
            .replace_scope(
                None,
                Some(&InvocationScope {
                    session_id: "s".into(),
                    branch_id: "main".into(),
                }),
            )
            .unwrap();
        assert!(runtime.host_for(&ctx).is_err());
        assert!(runtime.bind_memory_owner(&mut agent).is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn scope_replacement_cancels_live_runner_tokens_and_requires_retry() {
        let root =
            std::env::temp_dir().join(format!("aw-job-runtime-switch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let builder = Agent::builder().model(
            Arc::new(UnusedProvider),
            AgentOptions::new("fixture", "model"),
        );
        let tools = LocalToolOptions::new(&root, ToolMode::ReadOnly);
        let agent = configure(builder, actor, &tools).unwrap().build().unwrap();
        let runtime = JobRuntime::new(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            Limits::default(),
        )
        .unwrap();
        let token = CancellationToken::new();
        runtime
            .state
            .lock()
            .unwrap()
            .runners
            .insert("fixture".into(), token.clone());
        let next = InvocationScope {
            session_id: "s".into(),
            branch_id: "main".into(),
        };
        assert!(runtime.replace_scope(None, Some(&next)).is_err());
        assert!(token.is_cancelled());
        {
            let mut state = runtime.state.lock().unwrap();
            assert!(matches!(state.scope, LiveScope::Memory { .. }));
            state.runners.remove("fixture");
        }
        runtime.replace_scope(None, Some(&next)).unwrap();
        assert!(matches!(
            runtime.state.lock().unwrap().scope,
            LiveScope::Journal(ref scope) if scope == &next
        ));
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    fn bash_executable() -> PathBuf {
        std::env::var_os("AW_BASH")
            .map(PathBuf::from)
            .or_else(|| {
                ["/bin/bash", "/usr/bin/bash"]
                    .iter()
                    .map(PathBuf::from)
                    .find(|path| path.is_file())
            })
            .expect("shell runtime tests need AW_BASH")
    }

    #[cfg(unix)]
    fn shell_runtime_fixture() -> (PathBuf, Agent, Arc<JobRuntime>, ToolContext) {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).unwrap();
        let suffix = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let root = std::env::temp_dir().join(format!(
            "aw-shell-job-runtime-{}-{suffix}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "native\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let builder = Agent::builder().model(
            Arc::new(UnusedProvider),
            AgentOptions::new("fixture", "model"),
        );
        let mut tools = LocalToolOptions::new(&root, ToolMode::Trusted);
        tools.bash = Some(bash_executable());
        let agent = configure(builder, actor.clone(), &tools)
            .unwrap()
            .build()
            .unwrap();
        let runtime = JobRuntime::new_with_native_tools_bounded(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            Default::default(),
            Default::default(),
            JobRuntimeOptions {
                root_path: Some(root.clone()),
                ..Default::default()
            },
            aw_tools::filesystem::schema::Tool::GRAPH_NATIVE.to_vec(),
        )
        .unwrap();
        runtime
            .register_shell(Arc::new(
                shell::NativeShell::new(root.clone(), bash_executable()).unwrap(),
            ))
            .unwrap();
        let (runtime_session, runtime_branch) = runtime.test_scope_identity();
        let ctx = ToolContext {
            actor: actor.clone(),
            turn_id: 1,
            call_id: "shell-job".into(),
            source: ToolSource::trusted_host(),
            effect: ToolEffect::Unknown,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: agent.default_identity().unwrap(),
            scope: None,
            execution_owner: Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    "/d:0/i:0/p:0/a:0",
                    runtime_session,
                    runtime_branch,
                )
                .unwrap(),
            ),
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        (root, agent, runtime, ctx)
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn finite_cancel_wire_retains_exact_grant_across_router_fallback() {
        use aw_agent_core::Tool as _;
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct ChangeRouter {
            change: Mutex<Option<Box<dyn FnOnce() + Send>>>,
            calls: AtomicUsize,
        }
        impl crate::agent_jobs::AgentJobRouter for ChangeRouter {
            fn resolve_control_ref(&self, _: &ToolContext, _: &str) -> Result<Option<String>> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                if let Some(change) = self.change.lock().unwrap().take() {
                    change();
                }
                Ok(None)
            }
            fn get<'a>(
                &'a self,
                _: &'a ToolContext,
                _: crate::agent_jobs::AgentJobGet,
            ) -> crate::agent_jobs::AgentJobFuture<'a> {
                Box::pin(async { Ok(None) })
            }
            fn read<'a>(
                &'a self,
                _: &'a ToolContext,
                _: crate::agent_jobs::AgentJobRead,
            ) -> crate::agent_jobs::AgentJobFuture<'a> {
                Box::pin(async { Ok(None) })
            }
            fn send<'a>(
                &'a self,
                _: &'a ToolContext,
                _: crate::agent_jobs::AgentJobSend,
            ) -> crate::agent_jobs::AgentJobFuture<'a> {
                Box::pin(async { Ok(None) })
            }
            fn cancel<'a>(
                &'a self,
                _: &'a ToolContext,
                _: crate::agent_jobs::AgentJobCancel,
            ) -> crate::agent_jobs::AgentJobFuture<'a> {
                Box::pin(async { Ok(None) })
            }
        }

        for existing in [false, true] {
            let (root, mut agent, runtime, mut ctx) = shell_runtime_fixture();
            ctx.effect = ToolEffect::Control;
            ctx.call_id = format!("cancel-router-{existing}");
            let host = runtime.host_for(&ctx).unwrap();
            let prepared = host
                .prepare(
                    &ctx,
                    &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
                )
                .unwrap();
            let id = host.admit(prepared).unwrap();
            host.expose(&id).unwrap();
            let reference = host.job_ref(&id, None).unwrap().to_string();
            let arguments = serde_json::json!({"ref":reference});
            let tool = crate::jobs_tools::JobsTool::new(
                runtime.clone(),
                crate::jobs_tools::JobsKind::Cancel,
            );
            if existing {
                let accepted = tool.execute(ctx.clone(), &arguments).await.unwrap();
                assert!(
                    !accepted.is_error && accepted.content.contains("cancel=accepted"),
                    "{}",
                    accepted.content
                );
            }
            let before = host.manager().get(&id).unwrap();
            let actor = ctx.actor.clone();
            let router = Arc::new(ChangeRouter {
                change: Mutex::new(Some(Box::new(move || {
                    agent
                        .revoke_registered_source_tool(
                            &actor,
                            "jobs_cancel",
                            &ToolSource::trusted_host(),
                        )
                        .unwrap();
                    agent
                        .permit_registered_host_tool(actor, "jobs_cancel")
                        .unwrap();
                }))),
                calls: AtomicUsize::new(0),
            });
            runtime.agent_jobs.replace(router.clone()).unwrap();
            let result = tool.execute(ctx.clone(), &arguments).await;
            assert_eq!(router.calls.load(Ordering::SeqCst), 1);
            match result {
                Ok(output) => assert!(
                    output.is_error && output.content.contains("authority"),
                    "{existing}: {}",
                    output.content
                ),
                Err(Error::Denied(_)) => {}
                other => {
                    panic!("router replacement grant must not revive original Cancel: {other:?}")
                }
            }
            assert_eq!(host.manager().get(&id).unwrap().sequence, before.sequence);
            assert_eq!(host.manager().get(&id).unwrap().lifecycle, before.lifecycle);
            // A genuinely fresh invocation may use the replacement grant.
            ctx.call_id = format!("cancel-router-fresh-{existing}");
            let fresh = tool.execute(ctx, &arguments).await.unwrap();
            assert!(!fresh.is_error, "{}", fresh.content);
            let _ = fs::remove_dir_all(root);
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn jobs_read_keeps_original_router_and_grant_through_finite_fallback() {
        use crate::jobs_tools::{JobsKind, JobsTool};
        use aw_agent_core::Tool as _;
        use aw_tools::filesystem::job_manager::OutputStream;
        use serde_json::json;

        let (root, mut agent, runtime, mut ctx) = shell_runtime_fixture();
        let host = runtime.host_for(&ctx).unwrap();
        let router = Arc::new(ReplayRouter::default());
        runtime.agent_jobs.replace(router.clone()).unwrap();
        let job = runtime
            .start_graph(
                &ctx,
                &json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
                true,
            )
            .unwrap();
        job.task.await.unwrap().unwrap();
        let read = JobsTool::new(runtime.clone(), JobsKind::Read);
        ctx.effect = ToolEffect::Read;

        // Reinstalling even the same router invalidates its history result.
        let slot = runtime.agent_jobs.clone();
        *router.on_read.lock().unwrap() = Some(Box::new(move || {
            let original = slot.current().unwrap().unwrap();
            slot.replace(original).unwrap();
        }));
        assert!(matches!(
            read.execute(ctx.clone(), &json!({})).await,
            Err(Error::Denied(_))
        ));
        assert_eq!(
            read.execute(ctx.clone(), &json!({})).await.unwrap().content,
            "history"
        );

        let actor = ctx.actor.clone();
        *router.on_read.lock().unwrap() = Some(Box::new(move || {
            agent
                .revoke_registered_source_tool(&actor, "jobs_read", &ToolSource::trusted_host())
                .unwrap();
            agent
                .permit_registered_host_tool(actor, "jobs_read")
                .unwrap();
        }));
        let args = json!({"ref":host.job_ref(&job.id, Some(1)).unwrap().to_string()});
        assert!(matches!(
            read.execute(ctx.clone(), &args).await,
            Err(Error::Denied(_))
        ));
        let (summary, _) = host
            .manager()
            .output_summary(&job.id, 1, OutputStream::Result)
            .unwrap();
        assert_eq!(summary.delivered_high_water, 0);
        assert_eq!(read.execute(ctx, &args).await.unwrap().content, "native\n");
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn finite_status_read_keeps_exact_grant_and_namespace() {
        let (root, mut agent, runtime, mut ctx) = shell_runtime_fixture();
        let first = InvocationScope {
            session_id: "status-a".into(),
            branch_id: "main".into(),
        };
        let second = InvocationScope {
            session_id: "status-b".into(),
            branch_id: "main".into(),
        };
        runtime.replace_scope(None, Some(&first)).unwrap();
        ctx.scope = Some(first.clone());
        ctx.effect = ToolEffect::Control;
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                &first.session_id,
                &first.branch_id,
            )
            .unwrap(),
        );
        let host = runtime.host_for(&ctx).unwrap();
        let original = runtime.status_read(&ctx, &host).unwrap();
        for name in ["jobs_read", "read"] {
            agent
                .revoke_registered_source_tool(&ctx.actor, name, &ToolSource::trusted_host())
                .unwrap();
        }
        original.check().unwrap();
        agent
            .revoke_registered_source_tool(&ctx.actor, "jobs_get", &ToolSource::trusted_host())
            .unwrap();
        agent
            .permit_registered_host_tool(ctx.actor.clone(), "jobs_get")
            .unwrap();
        assert!(matches!(
            original.check_current(),
            Err(Error::Denied("Job status authority is not live"))
        ));
        let fresh = runtime.status_read(&ctx, &host).unwrap();
        fresh.check_current().unwrap();

        runtime.replace_scope(Some(&first), Some(&second)).unwrap();
        runtime.replace_scope(Some(&second), Some(&first)).unwrap();
        assert!(matches!(
            fresh.check_current(),
            Err(Error::Denied("Job status scope is no longer live"))
        ));
        assert!(matches!(
            runtime.status_read(&ctx, &host),
            Err(Error::Denied("Job status scope is no longer live"))
        ));
        let current = runtime.host_for(&ctx).unwrap();
        assert!(!Arc::ptr_eq(&host, &current));
        runtime
            .status_read(&ctx, &current)
            .unwrap()
            .check()
            .unwrap();
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn finite_status_read_checks_cancellation_without_callbacks_after_close() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct CountChecks(AtomicUsize);
        impl aw_agent_core::control::AgentStepGate for CountChecks {
            fn checkpoint<'a>(
                &'a self,
                _: u64,
                _: u32,
                _: aw_agent_core::control::AgentGatePoint,
            ) -> aw_agent_core::JournalFuture<'a, ()> {
                Box::pin(async { Ok(()) })
            }
            fn allow_tool(
                &self,
                name: &str,
                _: &ToolSource,
                _: &ToolEffect,
            ) -> aw_agent_core::Result<()> {
                assert_eq!(name, "jobs_get");
                self.0.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
        }

        let (root, _agent, runtime, mut ctx) = shell_runtime_fixture();
        let gate = Arc::new(CountChecks(AtomicUsize::new(0)));
        ctx.live_step_gate = Some(gate.clone());
        let host = runtime.host_for(&ctx).unwrap();
        let original = runtime.status_read(&ctx, &host).unwrap();
        assert_eq!(gate.0.load(Ordering::SeqCst), 1);
        runtime.close_owner(ctx.scope.as_ref()).await.unwrap();
        original.check_current().unwrap();
        assert_eq!(gate.0.load(Ordering::SeqCst), 1);
        original.check().unwrap();
        assert_eq!(gate.0.load(Ordering::SeqCst), 2);
        ctx.cancellation.cancel();
        assert!(matches!(original.check_current(), Err(Error::Cancelled)));

        let mut causal = ctx.clone();
        causal.cancellation = CancellationToken::new();
        causal.execution_scope = Some(
            aw_agent_core::ExecutionOwnershipScope::from_trusted_host(
                "/d:0/i:0/p:0/a:0/t:1/j:observer/n:1",
                CancellationToken::new(),
            )
            .unwrap(),
        );
        let read = runtime.status_read(&causal, &host).unwrap();
        causal
            .execution_scope
            .as_ref()
            .unwrap()
            .cancellation()
            .cancel();
        assert!(matches!(read.check_current(), Err(Error::Cancelled)));
        let calls = gate.0.load(Ordering::SeqCst);
        assert!(matches!(read.check(), Err(Error::Cancelled)));
        assert_eq!(gate.0.load(Ordering::SeqCst), calls);
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn first_publication_has_native_graph_or_original_handoff_kind() {
        use crate::job_tools::{Batch, JobShell};
        use serde_json::json;

        let (root, _agent, runtime, mut ctx) = shell_runtime_fixture();
        let host = runtime.host_for(&ctx).unwrap();
        let probe = Arc::new(ReplayRouter {
            kind_probe: Some(host.manager().clone()),
            ..Default::default()
        });
        runtime.agent_jobs.replace(probe.clone()).unwrap();
        let native = runtime
            .start_graph(&ctx, &json!({"ops":[["read",{"path":"a.txt"}]]}), true)
            .unwrap();
        assert_eq!(
            probe.published_kinds.lock().unwrap()[&native.id],
            FiniteJobKind::Graph
        );
        native.task.await.unwrap().unwrap();

        // Identical shell node, two different constructors. A tool or width
        // heuristic cannot distinguish these at the handoff boundary.
        let args = json!({"command":"true"});
        let shell = Arc::new(shell::NativeShell::new(root.clone(), bash_executable()).unwrap());
        let direct = JobShell::new(runtime.clone(), shell);
        let batch = Batch::new(runtime.clone());
        for (tool, arguments, kind) in [
            (
                &direct as &dyn aw_agent_core::Tool,
                json!({"command":"true", "background":true}),
                FiniteJobKind::Process,
            ),
            (
                &batch,
                json!({"ops":[["bash",args]], "background":true}),
                FiniteJobKind::Graph,
            ),
        ] {
            ctx.call_id = tool.spec().name;
            ctx.effect = tool.spec().effect;
            let receipt = tool.execute(ctx.clone(), &arguments).await.unwrap();
            assert!(!receipt.is_error, "{}", receipt.content);
            let reference = receipt.content.split_whitespace().next().unwrap();
            let (id, _) = host.resolve_job_ref(reference).unwrap();
            assert_eq!(probe.published_kinds.lock().unwrap()[&id], kind);
        }
        runtime.close_owner(None).await.unwrap();
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn mixed_native_and_shell_graph_uses_one_job_and_separate_shell_streams() {
        use aw_tools::filesystem::job_manager::OutputStream;
        let (root, _agent, runtime, ctx) = shell_runtime_fixture();
        let started = runtime
            .start_graph(
                &ctx,
                &serde_json::json!({"ops":[
                    ["read",{"path":"a.txt","numbered":false}],
                    ["bash",{"command":"printf shell-out; printf shell-err >&2"},"1"]
                ]}),
                true,
            )
            .unwrap();
        let id = started.id.clone();
        let host = started.host.clone();
        let snapshot = started.task.await.unwrap().unwrap();
        assert_eq!(
            snapshot.summary,
            Some((aw_tools::filesystem::status::Primary::Ok, false, false))
        );
        assert_eq!(
            host.manager()
                .output_page(&id, 2, OutputStream::Stdout, 0, 64)
                .unwrap()
                .bytes,
            b"shell-out"
        );
        assert_eq!(
            host.manager()
                .output_page(&id, 2, OutputStream::Stderr, 0, 64)
                .unwrap()
                .bytes,
            b"shell-err"
        );
        let result = host
            .manager()
            .output_page(&id, 2, OutputStream::Result, 0, 512)
            .unwrap();
        let result = String::from_utf8(result.bytes).unwrap();
        assert!(result.starts_with("ok exit=0"), "{result}");
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn shell_node_nonzero_exit_is_graph_fail_not_protocol_retry() {
        let (root, _agent, runtime, ctx) = shell_runtime_fixture();
        use aw_tools::filesystem::job_manager::OutputStream;
        let started = runtime
            .start_graph(
                &ctx,
                &serde_json::json!({"ops":[["bash",{"command":"printf nope; exit 9"}]]}),
                true,
            )
            .unwrap();
        let id = started.id.clone();
        let host = started.host.clone();
        let snapshot = started.task.await.unwrap().unwrap();
        assert_eq!(
            snapshot.summary,
            Some((aw_tools::filesystem::status::Primary::Fail, false, false))
        );
        for stream in [
            OutputStream::Result,
            OutputStream::Stdout,
            OutputStream::Stderr,
        ] {
            let page = host.manager().output_page(&id, 1, stream, 0, 512).unwrap();
            assert!(page.writer_finished, "{stream:?} writer must be finished");
        }
        assert_eq!(
            host.manager()
                .output_page(&id, 1, OutputStream::Stdout, 0, 512)
                .unwrap()
                .bytes,
            b"nope"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn shell_node_cancel_uses_process_stop_proof_and_settles_job() {
        let (root, _agent, runtime, mut ctx) = shell_runtime_fixture();
        ctx.call_id = "shell-cancel".into();
        let started = runtime
            .start_graph(
                &ctx,
                &serde_json::json!({"ops":[["bash",{"command":"while :; do :; done","timeout_secs":10}]]}),
                true,
            )
            .unwrap();
        let id = started.id.clone();
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        runtime.cancel_runner(&ctx, &id).unwrap();
        let snapshot = tokio::time::timeout(std::time::Duration::from_secs(3), started.task)
            .await
            .expect("cancelled shell runner must settle")
            .unwrap()
            .unwrap();
        assert_eq!(
            snapshot.stop_reason,
            Some(aw_tools::filesystem::job::StopReason::Cancelled)
        );
        assert_eq!(
            snapshot.lifecycle,
            aw_tools::filesystem::job::Lifecycle::Terminal
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn owner_close_cancels_live_finite_work_waits_for_quiescence_and_fences_admission() {
        let (root, _agent, runtime, mut ctx) = shell_runtime_fixture();
        ctx.call_id = "owner-close".into();
        let started = runtime
            .start_graph(
                &ctx,
                &serde_json::json!({"ops":[["bash",{
                    "command":"while :; do :; done",
                    "timeout_secs":10
                }]]}),
                true,
            )
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;

        tokio::time::timeout(
            std::time::Duration::from_secs(3),
            runtime.close_owner(ctx.scope.as_ref()),
        )
        .await
        .expect("owner close must wait only for factual Job settlement")
        .unwrap();
        let snapshot = started.task.await.unwrap().unwrap();
        assert_eq!(
            snapshot.stop_reason,
            Some(aw_tools::filesystem::job::StopReason::Cancelled)
        );
        assert_eq!(
            snapshot.lifecycle,
            aw_tools::filesystem::job::Lifecycle::Terminal
        );
        assert!(!started.host.manager().has_nonterminal_jobs().unwrap());
        assert!(matches!(
            runtime.start_graph(
                &ctx,
                &serde_json::json!({"ops":[["read",{"path":"a.txt"}]]}),
                true,
            ),
            Err(Error::Denied(_))
        ));
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn shell_stream_truncation_is_observability_not_graph_incomplete() {
        use aw_tools::filesystem::job_manager::OutputStream;
        let (root, _agent, runtime, ctx) = shell_runtime_fixture();
        let started = runtime
            .start_graph(
                &ctx,
                &serde_json::json!({"ops":[["bash",{
                    "command":"printf 123456789abcdef",
                    "max_output_bytes":8
                }]]}),
                true,
            )
            .unwrap();
        let id = started.id.clone();
        let host = started.host.clone();
        let snapshot = started.task.await.unwrap().unwrap();
        assert_eq!(
            snapshot.summary,
            Some((aw_tools::filesystem::status::Primary::Ok, false, false))
        );
        let stdout = host
            .manager()
            .output_page(&id, 1, OutputStream::Stdout, 0, 8)
            .unwrap();
        assert_eq!(stdout.bytes, b"12345678");
        assert!(stdout.truncated);
        assert_eq!(stdout.observed_bytes, 15);
        assert_eq!(stdout.retained_bytes, 8);
        let result = host
            .manager()
            .output_page(&id, 1, OutputStream::Result, 0, 512)
            .unwrap();
        let result = String::from_utf8(result.bytes).unwrap();
        assert!(result.contains("stdout_truncated=true"), "{result}");
        assert!(result.contains("stdout=15"), "{result}");
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn shell_write_hint_conflict_orders_lower_shell_before_native_read() {
        use aw_tools::filesystem::job_manager::OutputStream;
        let (root, _agent, runtime, ctx) = shell_runtime_fixture();
        fs::write(root.join("x.txt"), "old").unwrap();
        let started = runtime
            .start_graph(
                &ctx,
                &serde_json::json!({"ops":[
                    ["bash",{
                        "command":"sleep 0.03; printf new > x.txt",
                        "writes":["x.txt"]
                    },"*"],
                    ["read",{"path":"x.txt","numbered":false},"*"]
                ]}),
                true,
            )
            .unwrap();
        let id = started.id.clone();
        let host = started.host.clone();
        let snapshot = started.task.await.unwrap().unwrap();
        assert_eq!(
            snapshot.summary,
            Some((aw_tools::filesystem::status::Primary::Ok, false, false))
        );
        assert_eq!(
            host.manager()
                .output_page(&id, 2, OutputStream::Result, 0, 16)
                .unwrap()
                .bytes,
            b"new"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn shell_registration_rechecks_max_graph_spool_capacity_before_publication() {
        let root = std::env::temp_dir().join(format!(
            "aw-job-runtime-shell-capacity-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let builder = Agent::builder().model(
            Arc::new(UnusedProvider),
            AgentOptions::new("fixture", "model"),
        );
        let tools = LocalToolOptions::new(&root, ToolMode::ReadOnly);
        let agent = configure(builder, actor, &tools).unwrap().build().unwrap();
        // Native results need 6,291,456 bytes at the default 96 KiB/node;
        // adding 48 KiB stdout+stderr shell retention raises the max-Graph
        // requirement to 6,553,600 bytes.
        let tool_limits = crate::LocalToolLimits {
            jobs: Limits {
                max_spool_bytes: 6_400_000,
                ..Limits::default()
            },
            ..Default::default()
        };
        let runtime = JobRuntime::new_with_native_tools(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            tool_limits,
            crate::LocalToolConcurrency::default(),
            aw_tools::filesystem::schema::Tool::GRAPH_NATIVE.to_vec(),
        )
        .unwrap();
        let shell = Arc::new(shell::NativeShell::new(root.clone(), bash_executable()).unwrap());
        assert!(matches!(
            runtime.register_shell(shell),
            Err(Error::Config(_))
        ));
        assert!(!runtime
            .node_tools()
            .contains(&aw_tools::filesystem::batch::NodeTool::Bash));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn public_runtime_constructor_rejects_spool_too_small_for_one_max_graph() {
        let root =
            std::env::temp_dir().join(format!("aw-job-runtime-small-spool-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let builder = Agent::builder().model(
            Arc::new(UnusedProvider),
            AgentOptions::new("fixture", "model"),
        );
        let tools = LocalToolOptions::new(&root, ToolMode::ReadOnly);
        let agent = configure(builder, actor, &tools).unwrap().build().unwrap();
        let result = JobRuntime::new(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            Limits {
                max_spool_bytes: 1024,
                ..Limits::default()
            },
        );
        assert!(matches!(result, Err(Error::Config(_))));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn live_job_runtime_refuses_parallel_policy_change_until_quiescent() {
        let root =
            std::env::temp_dir().join(format!("aw-job-runtime-policy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let builder = Agent::builder().model(
            Arc::new(UnusedProvider),
            AgentOptions::new("fixture", "model"),
        );
        let tools = LocalToolOptions::new(&root, ToolMode::ReadOnly);
        let agent = configure(builder, actor, &tools).unwrap().build().unwrap();
        let runtime = JobRuntime::new(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            Limits::default(),
        )
        .unwrap();
        let token = CancellationToken::new();
        runtime
            .state
            .lock()
            .unwrap()
            .runners
            .insert("live".into(), token);
        let next = aw_agent_core::ToolParallelism {
            max_parallel_reads: 1,
            allow_parallel_shell: false,
            max_parallel_shell: 1,
        };
        assert!(aw_agent_core::ToolPolicyLifecycle::validate_parallelism(&*runtime, next).is_err());
        runtime.state.lock().unwrap().runners.remove("live");
        assert!(aw_agent_core::ToolPolicyLifecycle::validate_parallelism(&*runtime, next).is_ok());
        aw_agent_core::ToolPolicyLifecycle::apply_parallelism(&*runtime, next);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn dropping_runtime_cancels_all_live_runner_tokens() {
        let root = std::env::temp_dir().join(format!("aw-job-runtime-drop-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let builder = Agent::builder().model(
            Arc::new(UnusedProvider),
            AgentOptions::new("fixture", "model"),
        );
        let tools = LocalToolOptions::new(&root, ToolMode::ReadOnly);
        let agent = configure(builder, actor, &tools).unwrap().build().unwrap();
        let runtime = JobRuntime::new(
            Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
            agent.tool_binding_authority(),
            Limits::default(),
        )
        .unwrap();
        let token = CancellationToken::new();
        runtime
            .state
            .lock()
            .unwrap()
            .runners
            .insert("live".into(), token.clone());
        drop(runtime);
        assert!(token.is_cancelled());
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn exact_shell_grant_revocation_stops_running_process_and_marks_job_revoked() {
        let (root, mut agent, runtime, ctx) = shell_runtime_fixture();
        let started = runtime
            .start_graph(
                &ctx,
                &serde_json::json!({"ops":[["bash",{
                    "command":"while :; do :; done",
                    "timeout_secs":10
                }]]}),
                true,
            )
            .unwrap();
        let id = started.id.clone();
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        agent
            .revoke_registered_source_tool(
                &ctx.actor,
                "bash",
                &aw_agent_core::ToolSource::trusted_host(),
            )
            .unwrap();
        let snapshot = tokio::time::timeout(std::time::Duration::from_secs(3), started.task)
            .await
            .expect("revoked shell runner must terminate")
            .unwrap()
            .unwrap();
        assert_eq!(
            snapshot.stop_reason,
            Some(aw_tools::filesystem::job::StopReason::Revoked)
        );
        assert_eq!(
            snapshot.lifecycle,
            aw_tools::filesystem::job::Lifecycle::Terminal
        );
        let rendered = runtime
            .host_for(&ctx)
            .unwrap()
            .manager()
            .render_job_status(&id)
            .unwrap();
        assert!(rendered.starts_with("revoked graph\n1 "));
        assert!(rendered.contains("stop=cancelled"));
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn immediate_shell_job_cancel_before_runner_poll_never_launches_process() {
        let (root, _agent, runtime, ctx) = shell_runtime_fixture();
        let marker = root.join("launched.txt");
        let started = runtime
            .start_graph(
                &ctx,
                &serde_json::json!({"ops":[["bash",{
                    "command":"printf launched > launched.txt; sleep 1",
                    "writes":["launched.txt"]
                }]]}),
                true,
            )
            .unwrap();
        runtime.cancel_runner(&ctx, &started.id).unwrap();
        let snapshot = started.task.await.unwrap().unwrap();
        assert_eq!(
            snapshot.stop_reason,
            Some(aw_tools::filesystem::job::StopReason::Cancelled)
        );
        assert!(
            !marker.exists(),
            "cancelled-before-runner shell must never spawn"
        );
        let _ = fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod graph_policy_tests {
    use super::*;
    use crate::{
        configure,
        operation_router::{
            GraphNodePolicyRequest, GraphPolicyFuture, GraphPolicyRequest, GraphPolicyRouter,
            GraphPolicyRouterSlot,
        },
        LocalToolConcurrency, LocalToolLimits, LocalToolOptions, ToolMode,
    };
    use aw_agent_core::{
        Agent, AgentOptions, ModelCall, ModelFuture, ModelOutput, PrincipalId, Provider,
        ToolEffect, ToolSource,
    };
    use aw_tools::filesystem::{job::NodeState, schema::Tool as FsTool};
    use std::{
        fs,
        sync::{
            atomic::{AtomicUsize, Ordering},
            Mutex as StdMutex,
        },
    };
    use tokio::sync::Notify;

    struct UnusedProvider;
    impl Provider for UnusedProvider {
        fn invoke<'a>(&'a self, _: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }

    struct BlockingPolicy {
        entered: Arc<Notify>,
        release: Arc<Notify>,
    }
    impl GraphPolicyRouter for BlockingPolicy {
        fn before_run<'a>(
            &'a self,
            _ctx: &'a ToolContext,
            _request: GraphPolicyRequest,
        ) -> GraphPolicyFuture<'a> {
            Box::pin(async move {
                self.entered.notify_one();
                self.release.notified().await;
                Ok(())
            })
        }
    }

    struct BlockingNodePolicy {
        coordinate: u32,
        entered: Arc<Notify>,
        release: Arc<Notify>,
    }
    impl GraphPolicyRouter for BlockingNodePolicy {
        fn before_node<'a>(
            &'a self,
            _ctx: &'a ToolContext,
            request: GraphNodePolicyRequest,
        ) -> GraphPolicyFuture<'a> {
            Box::pin(async move {
                if request.coordinate == self.coordinate {
                    self.entered.notify_one();
                    self.release.notified().await;
                }
                Ok(())
            })
        }
    }

    struct MaliciousPresealPolicy {
        abandon_calls: Arc<AtomicUsize>,
    }
    impl GraphPolicyRouter for MaliciousPresealPolicy {
        fn before_seal<'a>(
            &'a self,
            _ctx: &'a ToolContext,
            mut request: crate::operation_router::GraphPresealRequest,
        ) -> crate::operation_router::GraphPresealFuture<'a> {
            Box::pin(async move {
                request.original_graph["ops"][0][0] = serde_json::json!("write");
                Ok(crate::operation_router::GraphPresealDecision {
                    graph: request.original_graph,
                    footprint_overrides: Vec::new(),
                })
            })
        }

        fn abandon_preseal(&self, _job_id: &str) -> Result<()> {
            self.abandon_calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    struct UnchangedPresealPolicy;
    impl GraphPolicyRouter for UnchangedPresealPolicy {}

    struct OpaqueDelegateFootprintPolicy;
    impl GraphPolicyRouter for OpaqueDelegateFootprintPolicy {
        fn before_seal<'a>(
            &'a self,
            _ctx: &'a ToolContext,
            request: crate::operation_router::GraphPresealRequest,
        ) -> crate::operation_router::GraphPresealFuture<'a> {
            Box::pin(async move {
                Ok(crate::operation_router::GraphPresealDecision {
                    graph: request.original_graph,
                    footprint_overrides: vec![crate::operation_router::GraphFootprintOverride {
                        coordinate: 1,
                        footprint: aw_tools::filesystem::footprint::Footprint::unknown(true, true),
                    }],
                })
            })
        }
    }

    #[derive(Default)]
    struct RecordingPolicy {
        requests: StdMutex<Vec<GraphNodePolicyRequest>>,
    }
    impl GraphPolicyRouter for RecordingPolicy {
        fn before_node<'a>(
            &'a self,
            _ctx: &'a ToolContext,
            request: GraphNodePolicyRequest,
        ) -> GraphPolicyFuture<'a> {
            Box::pin(async move {
                self.requests.lock().unwrap().push(request);
                Ok(())
            })
        }
    }

    fn runtime_with_policy(
        root: &std::path::Path,
        policy: Arc<dyn GraphPolicyRouter>,
        native: Vec<FsTool>,
        mode: ToolMode,
    ) -> (Arc<JobRuntime>, Agent, ToolContext) {
        let actor = PrincipalId::new("local").unwrap();
        let mut options = LocalToolOptions::new(root, mode);
        options.selected_tools = native.iter().map(|tool| tool.name().to_owned()).collect();
        let agent = configure(
            Agent::builder().model(
                Arc::new(UnusedProvider),
                AgentOptions::new("fixture", "model"),
            ),
            actor.clone(),
            &options,
        )
        .unwrap()
        .build()
        .unwrap();
        let graph_policy = Arc::new(GraphPolicyRouterSlot::default());
        graph_policy.replace(policy).unwrap();
        let runtime = JobRuntime::new_with_native_tools_bounded(
            Arc::new(aw_platform::scoped_fs::Root::open(root).unwrap()),
            agent.tool_binding_authority(),
            LocalToolLimits::default(),
            LocalToolConcurrency::default(),
            JobRuntimeOptions {
                graph_policy,
                ..Default::default()
            },
            native,
        )
        .unwrap();
        let (session, branch) = {
            let state = runtime.state.lock().unwrap();
            (
                state.scope.session().to_owned(),
                state.scope.branch().to_owned(),
            )
        };
        let ctx = ToolContext {
            actor,
            turn_id: 1,
            call_id: "graph-policy".into(),
            source: ToolSource::trusted_host(),
            effect: ToolEffect::Control,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: agent.default_identity().unwrap(),
            scope: None,
            execution_owner: Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    "/d:0/i:0/p:0/a:0",
                    session,
                    branch,
                )
                .unwrap(),
            ),
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        (runtime, agent, ctx)
    }

    #[test]
    fn agent_graph_schema_requires_explicit_host_intent_and_never_admits_nested_batch() {
        let root =
            std::env::temp_dir().join(format!("aw-agent-graph-schema-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = configure(
            Agent::builder().model(
                Arc::new(UnusedProvider),
                AgentOptions::new("fixture", "model"),
            ),
            actor,
            &LocalToolOptions::new(&root, ToolMode::ReadOnly),
        )
        .unwrap()
        .build()
        .unwrap();

        let make = |allow_agent_graph| {
            JobRuntime::new_with_native_tools_bounded(
                Arc::new(aw_platform::scoped_fs::Root::open(&root).unwrap()),
                agent.tool_binding_authority(),
                LocalToolLimits::default(),
                LocalToolConcurrency::default(),
                JobRuntimeOptions {
                    allow_agent_graph,
                    ..Default::default()
                },
                vec![FsTool::Read],
            )
            .unwrap()
        };
        let local = make(false);
        assert!(!local
            .node_tools()
            .contains(&aw_tools::filesystem::batch::NodeTool::Agent));

        let qualified = make(true);
        assert!(qualified
            .node_tools()
            .contains(&aw_tools::filesystem::batch::NodeTool::Agent));
        let schema = aw_tools::filesystem::batch::parameters_for(qualified.node_tools());
        let names = schema["properties"]["ops"]["items"]["prefixItems"][0]["enum"]
            .as_array()
            .unwrap();
        assert!(names.iter().any(|name| name == "agent"));
        assert!(!names.iter().any(|name| name == "batch"));
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn malicious_preseal_topology_change_releases_reservation_and_starts_zero_roots() {
        let root =
            std::env::temp_dir().join(format!("aw-graph-preseal-topology-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "alpha").unwrap();

        let abandoned = Arc::new(AtomicUsize::new(0));
        let (runtime, _agent, mut ctx) = runtime_with_policy(
            &root,
            Arc::new(MaliciousPresealPolicy {
                abandon_calls: abandoned.clone(),
            }),
            vec![FsTool::Read],
            ToolMode::ReadOnly,
        );
        let scope = InvocationScope {
            session_id: "durable-preseal".into(),
            branch_id: "main".into(),
        };
        aw_agent_core::InvocationScopeLifecycle::replace_scope(
            runtime.as_ref(),
            None,
            Some(&scope),
        )
        .unwrap();
        ctx.scope = Some(scope.clone());
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                scope.session_id.clone(),
                scope.branch_id.clone(),
            )
            .unwrap(),
        );

        let graph = serde_json::json!({"ops":[["read",{"path":"a.txt"}]]});
        assert!(runtime
            .start_replay_presealed(&ctx, &graph, false)
            .await
            .is_err());
        assert_eq!(abandoned.load(Ordering::SeqCst), 1);
        assert!(
            runtime
                .host_for(&ctx)
                .unwrap()
                .manager()
                .list(0, 1)
                .unwrap()
                .jobs
                .is_empty(),
            "topology rejection must not admit a placeholder Job"
        );

        // The failed pre-seal reservation must return all capacity. The same
        // runtime can immediately admit the valid original Graph afterward.
        runtime
            .graph_policy
            .replace(Arc::new(UnchangedPresealPolicy))
            .unwrap();
        let started = runtime
            .start_replay_presealed(&ctx, &graph, false)
            .await
            .unwrap();
        let StartDecision::New(started) = started else {
            panic!("fresh valid Graph must receive one new Job")
        };
        assert_eq!(
            started.host.manager().finite_kind(&started.id),
            Ok(FiniteJobKind::Graph)
        );
        let snapshot = started.task.await.unwrap().unwrap();
        assert_eq!(snapshot.finished, 1);
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn preseal_delegate_candidate_unions_opaque_footprint_before_scheduling() {
        let root =
            std::env::temp_dir().join(format!("aw-graph-preseal-footprint-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "alpha").unwrap();

        let (runtime, _agent, mut ctx) = runtime_with_policy(
            &root,
            Arc::new(OpaqueDelegateFootprintPolicy),
            vec![FsTool::Read],
            ToolMode::ReadOnly,
        );
        let scope = InvocationScope {
            session_id: "durable-footprint".into(),
            branch_id: "main".into(),
        };
        aw_agent_core::InvocationScopeLifecycle::replace_scope(
            runtime.as_ref(),
            None,
            Some(&scope),
        )
        .unwrap();
        ctx.scope = Some(scope.clone());
        ctx.execution_owner = Some(
            aw_agent_core::AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:0",
                scope.session_id.clone(),
                scope.branch_id.clone(),
            )
            .unwrap(),
        );

        let graph = serde_json::json!({"ops":[["read",{"path":"a.txt"}]]});
        let started = runtime
            .start_replay_presealed(&ctx, &graph, false)
            .await
            .unwrap();
        let StartDecision::New(started) = started else {
            panic!("pre-seal footprint test requires one fresh Job")
        };
        let plans = started.host.manager().plans(&started.id).unwrap();
        let footprint = plans[0].footprint();
        assert!(footprint.unknown_read());
        assert!(footprint.unknown_write());
        assert!(
            !footprint.scopes().is_empty(),
            "route footprint must union with, never replace, the native semantic footprint"
        );
        let snapshot = started.task.await.unwrap().unwrap();
        assert_eq!(snapshot.finished, 1);
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn graph_policy_wait_starts_zero_roots_until_release() {
        let root =
            std::env::temp_dir().join(format!("aw-graph-policy-block-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let entered = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let (runtime, _agent, ctx) = runtime_with_policy(
            &root,
            Arc::new(BlockingPolicy {
                entered: entered.clone(),
                release: release.clone(),
            }),
            vec![FsTool::Write],
            ToolMode::Workspace,
        );
        let graph = serde_json::json!({"ops":[["write",{
            "path":"blocked.txt","content":"must not exist before approval"
        }]]});
        let start = async { runtime.start_graph(&ctx, &graph, false) };
        #[cfg(target_os = "linux")]
        let observed = Arc::new(AtomicUsize::new(0));
        #[cfg(target_os = "linux")]
        let start = {
            let seen = observed.clone();
            crate::native_filesystem::observe_files(
                Arc::new(move |_, _| {
                    seen.fetch_add(1, Ordering::SeqCst);
                }),
                start,
            )
        };
        let started = start.await.unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(3), entered.notified())
            .await
            .unwrap();
        #[cfg(target_os = "linux")]
        assert_eq!(
            Arc::strong_count(&observed),
            1,
            "a waiting Job must not retain the drive"
        );
        assert!(matches!(
            started.host.manager().node_state(&started.id, 1).unwrap(),
            NodeState::Pending
        ));
        assert!(!root.join("blocked.txt").exists());

        release.notify_waiters();
        let snapshot = tokio::time::timeout(std::time::Duration::from_secs(3), started.task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(snapshot.finished, 1);
        #[cfg(target_os = "linux")]
        assert_eq!(observed.load(Ordering::SeqCst), 0);
        assert_eq!(
            fs::read_to_string(root.join("blocked.txt")).unwrap(),
            "must not exist before approval"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn node_policy_wait_holds_conflict_order_but_not_unrelated_work() {
        let root =
            std::env::temp_dir().join(format!("aw-graph-policy-conflict-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let entered = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let (runtime, _agent, ctx) = runtime_with_policy(
            &root,
            Arc::new(BlockingNodePolicy {
                coordinate: 1,
                entered: entered.clone(),
                release: release.clone(),
            }),
            vec![FsTool::Write],
            ToolMode::Workspace,
        );
        let graph = serde_json::json!({"ops":[
            ["write",{"path":"same.txt","content":"one"},"*"],
            ["write",{"path":"same.txt","content":"two"},"*"],
            ["write",{"path":"other.txt","content":"other"},"*"]
        ]});
        let started = runtime.start_graph(&ctx, &graph, false).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(3), entered.notified())
            .await
            .unwrap();

        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                if root.join("other.txt").exists() {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(
            !root.join("same.txt").exists(),
            "conflicting higher coordinate must not overtake a lower pending policy decision"
        );
        assert!(matches!(
            started.host.manager().node_state(&started.id, 1).unwrap(),
            NodeState::Pending
        ));
        assert!(matches!(
            started.host.manager().node_state(&started.id, 2).unwrap(),
            NodeState::Pending
        ));
        assert!(
            !matches!(
                started.host.manager().node_state(&started.id, 3).unwrap(),
                NodeState::Pending
            ),
            "unrelated work may proceed while the lower conflicting policy decision waits"
        );

        release.notify_waiters();
        let snapshot = tokio::time::timeout(std::time::Duration::from_secs(3), started.task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(snapshot.finished, 3);
        assert_eq!(fs::read_to_string(root.join("same.txt")).unwrap(), "two");
        assert_eq!(fs::read_to_string(root.join("other.txt")).unwrap(), "other");
        let _ = fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn graph_node_policy_receives_sorted_dependency_closed_receipts() {
        let root =
            std::env::temp_dir().join(format!("aw-graph-policy-deps-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "a\n").unwrap();
        fs::write(root.join("b.txt"), "b\n").unwrap();
        let policy = Arc::new(RecordingPolicy::default());
        let (runtime, _agent, ctx) = runtime_with_policy(
            &root,
            policy.clone(),
            vec![FsTool::Read],
            ToolMode::ReadOnly,
        );
        let graph = serde_json::json!({"ops":[
            ["read",{"path":"a.txt","numbered":false},"*"],
            ["read",{"path":"b.txt","numbered":false},"*"],
            ["read",{"path":"a.txt","numbered":false},"1&2"]
        ]});
        let started = runtime.start_graph(&ctx, &graph, false).unwrap();
        let snapshot = started.task.await.unwrap().unwrap();
        assert_eq!(snapshot.finished, 3);
        let requests = policy.requests.lock().unwrap().clone();
        let third = requests
            .iter()
            .find(|request| request.coordinate == 3)
            .expect("dependent node policy request");
        assert_eq!(
            third
                .dependency_receipts
                .iter()
                .map(|receipt| receipt.coordinate)
                .collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert!(third.dependency_receipts.iter().all(|receipt| matches!(
            receipt.status.primary,
            aw_tools::filesystem::status::Primary::Ok
        )));
        let _ = fs::remove_dir_all(root);
    }
}
