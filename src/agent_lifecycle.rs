//! Host composition for root/default Agent lifecycle.
//!
//! This owns no new lifecycle state. Durable Agent state remains in
//! `SessionStore`, current-Turn cancellation remains in `actor_owner`, finite
//! work remains in `JobRuntime`, and live routing remains in `agent_jobs`.

mod creation_harness;
mod driver;
pub use creation_harness::{
    fixed_creation_components, install_creation_harness, prepare_fixed_creation_harness,
    validate_creation_harness,
};
pub use driver::{BoundAgentDriver, ChildAgentWorkers, LiveAgentSignals};
#[cfg(all(test, feature = "mcp-server"))]
mod driver_tests;

use crate::{actor_owner, agent_jobs, Error, PrincipalId, Result};
use aw_agent_core::{
    Agent, AgentExecutionBinding, AgentOptions, CancellationToken, InvocationScope,
    ProviderSelection,
};
#[cfg(test)]
use aw_store::QueueState;
use aw_store::{AgentCreateRequest, AgentLifecycle, AgentSnapshot, SessionBinding, SessionStore};
use aw_store_api::SessionBackend;
use aw_tools::execution_ref::ExecutionRef;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};

/// Build the executor for a host that waits synchronously for its next Turn.
/// Finite Jobs and child process brokers can need progress between calls to `block_on`.
#[doc(hidden)]
pub fn build_agent_runtime(needs_progress: bool) -> std::io::Result<tokio::runtime::Runtime> {
    let mut builder = if needs_progress {
        let mut builder = tokio::runtime::Builder::new_multi_thread();
        builder.worker_threads(1);
        builder
    } else {
        tokio::runtime::Builder::new_current_thread()
    };
    builder.enable_all().max_blocking_threads(4).build()
}

#[derive(Clone)]
pub struct RootAgentClose {
    store: SessionStore,
    actor: PrincipalId,
    canonical_ref: String,
    owner: actor_owner::Service,
    jobs: Option<Arc<aw_tools_adapter::job_runtime::JobRuntime>>,
    router: Arc<agent_jobs::Router>,
}

impl RootAgentClose {
    pub fn new(
        store: SessionStore,
        actor: PrincipalId,
        canonical_ref: impl Into<String>,
        owner: actor_owner::Service,
        jobs: Option<Arc<aw_tools_adapter::job_runtime::JobRuntime>>,
        router: Arc<agent_jobs::Router>,
    ) -> Result<Self> {
        let canonical_ref = canonical_ref.into();
        let (bound_actor, session, branch, _, _) = owner.bound_peer_scope();
        if !owner.shares_store(&store) || !store.shares_owner(router.event_store()) {
            return Err(Error::Denied("Agent close owner belongs to another Store"));
        }
        if bound_actor != &actor {
            return Err(Error::Denied(
                "Agent close owner principal differs from durable Agent owner",
            ));
        }
        let binding = store.agent_binding(&actor, session, branch)?;
        if canonical_ref != binding.canonical_ref() {
            return Err(Error::Denied(
                "Agent close canonical ref differs from live owner binding",
            ));
        }
        Ok(Self {
            store,
            actor,
            canonical_ref,
            owner,
            jobs,
            router,
        })
    }

    pub fn canonical_ref(&self) -> &str {
        &self.canonical_ref
    }

    pub async fn close(&self, expected_rev: Option<u64>) -> Result<AgentSnapshot> {
        let origin = aw_store::AgentStateOrigin::new(
            &self.canonical_ref,
            Some(self.owner.bound_peer_scope().4),
        );
        let closing = self.store.host_agent_request_close(
            &self.actor,
            origin,
            &self.canonical_ref,
            expected_rev,
        )?;
        if closing.lifecycle == AgentLifecycle::Closed {
            return Ok(closing);
        }
        let pending = self.owner.retire_pending_inputs_for_close();

        let turn_cancel = self
            .owner
            .cancel_active_turn_for_agent_close(closing.rev)
            .map(|_| ());
        let (_, session, branch, _, _) = self.owner.bound_peer_scope();
        let finite_close = match &self.jobs {
            Some(runtime) => {
                runtime
                    .close_owner(Some(&InvocationScope {
                        session_id: session.to_owned(),
                        branch_id: branch.to_owned(),
                    }))
                    .await
            }
            None => Ok(()),
        };

        // Request both independent cancellations before surfacing either
        // failure. A partial close stays durably `closing` and is retryable.
        turn_cancel?;
        finite_close?;
        pending?;
        self.owner.wait_turn_quiescent().await?;

        let closed = self.store.agent_finish_close(&self.actor, origin)?;
        if closed.lifecycle != AgentLifecycle::Closed {
            return Err(Error::Conflict(
                "Agent terminal close returned a non-closed lifecycle",
            ));
        }
        self.router
            .clear_live_owner_if(&self.canonical_ref, &self.owner)?;
        Ok(closed)
    }
}

#[derive(Clone)]
pub struct HostAgentClose {
    service: aw_host::Service,
    actor: PrincipalId,
    root: Arc<RootAgentClose>,
    router: Arc<agent_jobs::Router>,
}

impl HostAgentClose {
    pub fn new(
        store: SessionStore,
        actor: PrincipalId,
        root: Arc<RootAgentClose>,
        router: Arc<agent_jobs::Router>,
    ) -> Result<Self> {
        if !root.store.shares_owner(&store) || !Arc::ptr_eq(&root.router, &router) {
            return Err(Error::Denied(
                "host Agent close route differs from root owner",
            ));
        }
        if root.actor != actor {
            return Err(Error::Denied(
                "host Agent close principal differs from root lifecycle owner",
            ));
        }
        Ok(Self {
            service: aw_host::Service::from_store(store),
            actor,
            root,
            router,
        })
    }

    pub fn root_ref(&self) -> &str {
        self.root.canonical_ref()
    }

    /// Move the already-built root Agent into its original owner's Queue driver.
    pub fn start_driver(
        &self,
        agent: Agent,
        selection: ProviderSelection,
    ) -> Result<BoundAgentDriver> {
        BoundAgentDriver::start(agent, selection, self.root.clone())
    }

    /// Drive an adopted Agent with trusted effect-free native preparation.
    /// The resolver supplies exact installed components; it grants no authority.
    pub fn start_driver_with_harness_resolver(
        &self,
        agent: Agent,
        selection: ProviderSelection,
        resolver: Arc<dyn aw_host::HarnessResolver>,
    ) -> Result<BoundAgentDriver> {
        BoundAgentDriver::start_with_harness_resolver(agent, selection, self.root.clone(), resolver)
    }

    fn context(&self) -> Result<aw_host::CallContext<'_>> {
        let project = self
            .root_ref()
            .rsplit_once("/a:")
            .ok_or(Error::Denied(
                "host Agent close requires a canonical current Agent",
            ))?
            .0;
        aw_host::CallContext::from_trusted_host(&self.actor, self.root_ref(), project)
    }

    pub async fn close(&self, reference: &str, expected_rev: Option<u64>) -> Result<AgentSnapshot> {
        self.service
            .agents()
            .close(&self.context()?, reference, expected_rev, self)
            .await
    }

    pub async fn close_keyed(
        &self,
        request_id: &str,
        reference: &str,
        expected_rev: Option<u64>,
    ) -> Result<Option<AgentSnapshot>> {
        self.service
            .agents()
            .close_keyed(&self.context()?, request_id, reference, expected_rev, self)
            .await
    }
}

impl aw_host::service::AgentCloseRuntime for HostAgentClose {
    fn caller(&self) -> &PrincipalId {
        &self.actor
    }

    fn current_agent_ref(&self) -> &str {
        self.root_ref()
    }

    fn origin_writer_epoch(&self) -> Option<u64> {
        Some(self.root.owner.bound_peer_scope().4)
    }

    fn supports_keyed_close(&self, store: &SessionStore) -> bool {
        self.root.store.shares_owner(store)
    }

    async fn close_current(&self, expected_rev: Option<u64>) -> Result<AgentSnapshot> {
        self.root.close(expected_rev).await
    }

    fn has_close_controller(&self, canonical_ref: &str) -> Result<bool> {
        self.router.has_live_close_controller(canonical_ref)
    }

    fn request_close(&self, canonical_ref: &str) -> Result<()> {
        self.router.request_live_close(canonical_ref)
    }

    fn select_close_controller<'a>(
        &self,
        canonical_ref: &'a str,
    ) -> Result<impl FnOnce(&Self) -> Result<()> + Send + 'a> {
        let signal = self.router.select_live_close(canonical_ref)?;
        Ok(move |_: &Self| signal())
    }
}

impl aw_host::service::AgentExecutionOwner for actor_owner::Service {
    fn send(&self, request: aw_store::PreparedAgentSend) -> Result<aw_store::ActorQueueView> {
        self.host_send(request)
    }

    fn admit_send(
        &self,
        request: aw_store::PreparedAgentSend,
    ) -> Result<aw_store::AgentSendAdmission> {
        self.accept_host_send_for_turn(&request, None)
    }

    fn cancel(
        &self,
        request: aw_store::PreparedAgentCancel,
    ) -> Result<aw_store::AgentCancelReceipt> {
        self.host_cancel(request)
    }
}

impl aw_host::service::events::EventRuntime for agent_jobs::Router {
    fn select_subscription_wake(
        &self,
        store: &SessionStore,
        caller: &PrincipalId,
        recipient: &str,
    ) -> Result<Option<aw_store::EventWakeSelection>> {
        if !self.event_store().shares_owner(store) {
            return Err(Error::Denied("Event runtime belongs to another Store"));
        }
        self.select_event_wake(caller, recipient)
    }

    fn published(&self) {
        self.notify_event_subscribers();
    }

    fn with_file_event_binding(
        &self,
        caller: &PrincipalId,
        origin: &str,
        read: &mut dyn FnMut(&[u8; 32]) -> Result<()>,
    ) -> Result<bool> {
        agent_jobs::Router::with_file_event_binding(self, caller, origin, read)
    }
}

impl aw_host::service::sources::SourceRuntime for agent_jobs::Router {
    fn available(&self, caller: &PrincipalId, origin: &str, method: aw_control::Method) -> bool {
        match method {
            aw_control::Method::Alarm => self.clock_available(caller, origin),
            aw_control::Method::FsWatch => self.file_watch_available(caller, origin),
            _ => false,
        }
    }

    fn cancel_alarm(
        &self,
        store: &SessionStore,
        context: aw_host::CallContext<'_>,
        key: &aw_control::OperationKey,
        job: &aw_control::SourceJobRef,
        revision: Option<u64>,
    ) -> Result<aw_control::CancelReceipt> {
        self.cancel_clock(store, context, key, job, revision)
    }

    #[cfg(target_os = "linux")]
    fn cancel_file_change(
        &self,
        store: &SessionStore,
        context: aw_host::CallContext<'_>,
        key: &aw_control::OperationKey,
        job: &aw_control::SourceJobRef,
        revision: Option<u64>,
    ) -> Result<aw_control::CancelReceipt> {
        self.cancel_directory_watch(store, context, key, job, revision)
    }

    fn register(
        &self,
        store: &SessionStore,
        context: aw_host::CallContext<'_>,
        key: &aw_control::OperationKey,
        parent: &aw_control::TurnRef,
        condition: &aw_control::sources::SourceCondition,
        wake: bool,
    ) -> Result<aw_control::sources::SourceJobRegistration> {
        self.register_source(
            store,
            context,
            key.as_str(),
            parent.as_str(),
            condition,
            wake,
        )
    }
}

impl aw_host::service::InputRuntime for agent_jobs::Router {
    type Owner = actor_owner::Service;

    fn bind_finite_jobs(
        self: Arc<Self>,
        store: &SessionStore,
        caller: &PrincipalId,
    ) -> Option<Arc<dyn aw_host::service::execution::FiniteJobsRuntime>> {
        self.matches_owner(store, caller).then_some(self)
    }

    fn source_runtime(&self) -> Option<&dyn aw_host::service::sources::SourceRuntime> {
        Some(self)
    }

    fn event_runtime(&self) -> Option<&dyn aw_host::service::events::EventRuntime> {
        Some(self)
    }

    fn owner(&self, canonical_ref: &str) -> Result<Self::Owner> {
        self.host_live_owner(canonical_ref)
    }

    fn wake(&self, canonical_ref: &str) -> Result<()> {
        self.wake_live_if_supported(canonical_ref)
    }
}

/// Legacy host binding over the reusable native Inputs service.
#[derive(Clone)]
pub struct HostAgentInputs {
    service: aw_host::Service,
    actor: PrincipalId,
    current_agent_ref: String,
    current_project_ref: String,
    writer_epoch: Option<u64>,
    router: Arc<agent_jobs::Router>,
}

impl HostAgentInputs {
    pub fn new(
        store: SessionStore,
        actor: PrincipalId,
        current_agent_ref: impl Into<String>,
        router: Arc<agent_jobs::Router>,
    ) -> Result<Self> {
        if !store.shares_owner(router.event_store()) {
            return Err(Error::Denied("Agent input route belongs to another Store"));
        }
        let current_agent_ref = current_agent_ref.into();
        let current = store.agent_get(&actor, &current_agent_ref)?;
        if current.canonical_ref != current_agent_ref {
            return Err(Error::Denied(
                "host Agent input owner requires the exact current Agent ref",
            ));
        }
        Ok(Self {
            service: aw_host::Service::from_store(store),
            actor,
            writer_epoch: router.live_writer_epoch(&current_agent_ref)?,
            current_agent_ref,
            current_project_ref: current.project_ref,
            router,
        })
    }

    /// Pin fresh draft changes and Send to the original trusted Actor.
    pub fn with_writer_epoch(mut self, epoch: u64) -> Self {
        self.writer_epoch = Some(epoch);
        self
    }

    fn context(&self) -> Result<aw_host::CallContext<'_>> {
        let context = aw_host::CallContext::from_trusted_host(
            &self.actor,
            &self.current_agent_ref,
            &self.current_project_ref,
        )?;
        Ok(match self.writer_epoch {
            Some(epoch) => context.with_agent_state_writer_epoch(epoch),
            None => context,
        })
    }

    pub fn list(&self, reference: &str) -> Result<aw_store::AgentInputPlanSnapshot> {
        self.service.drafts().list(&self.context()?, reference)
    }

    pub fn add(
        &self,
        request_id: &str,
        reference: &str,
        items: &[aw_store::AgentInputAdd],
        expected_rev: Option<u64>,
    ) -> Result<aw_store::AgentInputPlanSnapshot> {
        self.service
            .drafts()
            .add(&self.context()?, request_id, reference, items, expected_rev)
    }

    pub fn edit(
        &self,
        request_id: &str,
        reference: &str,
        id: &str,
        edit: aw_store::AgentInputEdit,
        expected_rev: u64,
    ) -> Result<aw_store::AgentInputPlanSnapshot> {
        self.service.drafts().edit(
            &self.context()?,
            request_id,
            reference,
            id,
            edit,
            expected_rev,
        )
    }

    pub fn delete(
        &self,
        request_id: &str,
        reference: &str,
        ids: &[String],
        expected_rev: u64,
    ) -> Result<aw_store::AgentInputPlanSnapshot> {
        self.service
            .drafts()
            .delete(&self.context()?, request_id, reference, ids, expected_rev)
    }

    pub fn send(
        &self,
        request_id: &str,
        reference: &str,
        ids: Option<&[String]>,
        expected_rev: u64,
    ) -> Result<aw_store::AgentInputPlanSnapshot> {
        self.service.inputs(self.router.as_ref()).send(
            &self.context()?,
            request_id,
            reference,
            ids,
            expected_rev,
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub enum LiveAgentCommand {
    Wake,
    Close,
}

pub struct LiveAgentControl {
    closing: AtomicBool,
    close_queued: AtomicBool,
    active_cancel: Mutex<Option<CancellationToken>>,
}

impl LiveAgentControl {
    pub fn new() -> Self {
        Self {
            closing: AtomicBool::new(false),
            close_queued: AtomicBool::new(false),
            active_cancel: Mutex::new(None),
        }
    }

    pub fn is_closing(&self) -> bool {
        self.closing.load(Ordering::Acquire)
    }

    pub fn begin_turn(self: &Arc<Self>, token: CancellationToken) -> Result<LiveAgentTurnGuard> {
        let mut active = self
            .active_cancel
            .lock()
            .map_err(|_| Error::Storage("live Agent cancellation state poisoned"))?;
        if active.is_some() {
            return Err(Error::Conflict(
                "live Agent cannot run more than one Turn at once",
            ));
        }
        *active = Some(token.clone());
        if self.is_closing() {
            token.cancel();
        }
        Ok(LiveAgentTurnGuard {
            control: self.clone(),
        })
    }

    pub fn request_close(&self) -> Result<bool> {
        self.closing.store(true, Ordering::Release);
        if let Some(token) = self
            .active_cancel
            .lock()
            .map_err(|_| Error::Storage("live Agent cancellation state poisoned"))?
            .as_ref()
        {
            token.cancel();
        }
        Ok(!self.close_queued.swap(true, Ordering::AcqRel))
    }

    pub fn finish_close_attempt(&self) {
        self.close_queued.store(false, Ordering::Release);
    }
}

impl Default for LiveAgentControl {
    fn default() -> Self {
        Self::new()
    }
}

pub struct LiveAgentTurnGuard {
    control: Arc<LiveAgentControl>,
}

impl Drop for LiveAgentTurnGuard {
    fn drop(&mut self) {
        if let Ok(mut active) = self.control.active_cancel.lock() {
            *active = None;
        }
    }
}

#[derive(Clone)]
pub struct LiveAgentWakeHandle {
    sender: mpsc::Sender<LiveAgentCommand>,
    control: Arc<LiveAgentControl>,
}

impl agent_jobs::LiveAgentWake for LiveAgentWakeHandle {
    fn wake(&self) -> Result<()> {
        if self.control.is_closing() {
            return Err(Error::Conflict(
                "Agent is closing and accepts no future input",
            ));
        }
        self.sender
            .send(LiveAgentCommand::Wake)
            .map_err(|_| Error::Conflict("live Agent worker is unavailable"))
    }

    fn close(&self) -> Result<()> {
        if self.control.request_close()? && self.sender.send(LiveAgentCommand::Close).is_err() {
            self.control.finish_close_attempt();
            return Err(Error::Conflict("live Agent worker is unavailable"));
        }
        Ok(())
    }

    fn is_closing(&self) -> bool {
        self.control.is_closing()
    }
}

pub fn live_agent_channel() -> (
    LiveAgentWakeHandle,
    mpsc::Receiver<LiveAgentCommand>,
    Arc<LiveAgentControl>,
) {
    let (sender, receiver) = mpsc::channel();
    let control = Arc::new(LiveAgentControl::new());
    (
        LiveAgentWakeHandle {
            sender,
            control: control.clone(),
        },
        receiver,
        control,
    )
}

#[derive(Clone)]
pub struct ActivatedHostAgent {
    canonical_ref: String,
    wake: Arc<dyn agent_jobs::LiveAgentWake>,
}

impl ActivatedHostAgent {
    pub fn canonical_ref(&self) -> &str {
        &self.canonical_ref
    }

    pub fn close(&self) -> Result<()> {
        self.wake.close()
    }
}

/// Reconstructible post-publication runtime activation for a host-created Agent.
///
/// This deliberately accepts only an already-published canonical Agent root.
/// It does not construct or publish Agents and therefore cannot bypass the
/// prepared-publication requirements for task-bearing agent.create.
#[derive(Clone)]
pub struct HostAgentActivation {
    store: SessionStore,
    actor: PrincipalId,
    selection: ProviderSelection,
    options: AgentOptions,
    scheduled_retry: aw_store::RetryPolicy,
    #[cfg(feature = "web")]
    session_executor: Option<Arc<dyn aw_agent_core::resident::SessionExecutor>>,
    tools: aw_tools_adapter::LocalToolOptions,
    mcp_tools: Option<aw_mcp::PreparedTools>,
    router: Arc<agent_jobs::Router>,
    child_workers: Option<Arc<ChildAgentWorkers>>,
    creation_origin: Option<Arc<CreationOrigin>>,
    #[cfg(feature = "workspace")]
    source_host: Option<aw_host::source_git::GitNativeSourceHost>,
}

// The activation callback is borrowed. Retain only the creator's original
// authority coordinates for later admission, never its configuration or tools.
struct CreationOrigin {
    caller: PrincipalId,
    reference: String,
    writer_epoch: Option<u64>,
}

#[derive(Clone, Copy)]
enum StartupWake<'a> {
    Explicit,
    Created(Option<&'a dyn Fn(u64) -> Result<()>>),
}

impl HostAgentActivation {
    pub fn new(
        store: SessionStore,
        actor: PrincipalId,
        selection: ProviderSelection,
        options: AgentOptions,
        tools: aw_tools_adapter::LocalToolOptions,
        router: Arc<agent_jobs::Router>,
    ) -> Result<Self> {
        if !store.shares_owner(router.event_store()) {
            return Err(Error::Denied(
                "creation Router belongs to another Store owner",
            ));
        }
        if actor != selection.identity().actor
            || options.profile != selection.identity().account_id
            || options.model != selection.identity().model
        {
            return Err(Error::Denied(
                "host Agent options must match the trusted provider selection",
            ));
        }
        let router = Arc::new(router.for_actor(actor.clone()));
        Ok(Self {
            store,
            actor,
            selection,
            options,
            scheduled_retry: Default::default(),
            #[cfg(feature = "web")]
            session_executor: None,
            tools,
            mcp_tools: None,
            router,
            child_workers: None,
            creation_origin: None,
            #[cfg(feature = "workspace")]
            source_host: None,
        })
    }

    /// Host-resolved policy for new durable operations, not a retry wake.
    pub fn with_scheduled_retry(mut self, policy: aw_store::RetryPolicy) -> Self {
        self.scheduled_retry = policy;
        self
    }

    /// The host selects the executor; each activation gets its own residence.
    #[cfg(feature = "web")]
    pub fn with_session_executor(
        mut self,
        executor: Arc<dyn aw_agent_core::resident::SessionExecutor>,
    ) -> Self {
        self.session_executor = Some(executor);
        self
    }

    /// Install the host's live MCP grants on this source-free receiver at startup.
    pub fn with_mcp_tools(mut self, tools: aw_mcp::PreparedTools) -> Self {
        self.mcp_tools = Some(tools);
        self
    }

    /// Retain the original child drivers until this creation binding retires.
    pub fn with_child_workers(mut self, workers: Arc<ChildAgentWorkers>) -> Self {
        self.child_workers = Some(workers);
        self
    }

    /// Explicit host-approved native source route for this Agent only.
    /// No persisted grant is promoted into live physical authority.
    #[cfg(feature = "workspace")]
    pub fn with_git_native_source_host(
        mut self,
        host: aw_host::source_git::GitNativeSourceHost,
    ) -> Self {
        self.source_host = Some(host);
        self
    }

    fn binding_for(&self, canonical_ref: &str) -> Result<aw_store_api::AgentBindingInfo> {
        let parsed = ExecutionRef::parse(canonical_ref)
            .map_err(|_| Error::Denied("invalid canonical Agent ref"))?;
        let resolved = parsed
            .resolve(None, None)
            .map_err(|_| Error::Denied("invalid canonical Agent ref"))?;
        if !resolved.suffix().is_empty() {
            return Err(Error::Denied(
                "host Agent activation requires an Agent root ref",
            ));
        }
        let agent = resolved.agent_ref();
        self.store.agent_binding_by_handles(
            &self.actor,
            agent.domain.as_str(),
            agent.identity.as_str(),
            agent.project.as_str(),
            agent.agent.as_str(),
        )
    }

    fn configure_ambient(
        &self,
        builder: aw_agent_core::AgentBuilder,
        mut tools: aw_tools_adapter::LocalToolOptions,
    ) -> Result<aw_tools_adapter::ConfiguredLocalTools> {
        // The child's exact-actor facade must never retarget its parent's runtime.
        let jobs_enabled = tools.agent_jobs.is_installed()?;
        let events_enabled = tools.events.is_installed()?;
        tools.events = Default::default();
        if jobs_enabled {
            tools.agent_jobs = Default::default();
            tools.agent_jobs.replace(self.router.clone())?;
        } else {
            tools.agent_jobs = Arc::new(
                aw_tools_adapter::agent_jobs::AgentJobRouterSlot::finite_only(self.router.clone()),
            );
        }
        if events_enabled {
            tools.events.replace(self.router.clone())?;
        }

        aw_tools_adapter::configure_with_runtime(builder, self.actor.clone(), &tools)
    }

    /// Returns Some only when this call installed the live runtime. Exact
    /// create replay returns None when the canonical Agent is already live.
    pub fn activate(&self, canonical_ref: &str) -> Result<Option<ActivatedHostAgent>> {
        self.activate_in(canonical_ref, None, StartupWake::Explicit)
    }

    /// Explicit Manage-authorized opening of an existing source-bearing
    /// Agent, only after building its original native execution route.
    #[cfg(feature = "workspace")]
    pub fn open_and_activate_source(
        &self,
        canonical_ref: &str,
        manager: &PrincipalId,
        expected_rev: u64,
    ) -> Result<Option<ActivatedHostAgent>> {
        self.activate_in(
            canonical_ref,
            Some((manager, expected_rev)),
            StartupWake::Explicit,
        )
    }

    fn uses_native_source(&self) -> bool {
        #[cfg(feature = "workspace")]
        {
            self.source_host.is_some()
        }
        #[cfg(not(feature = "workspace"))]
        {
            false
        }
    }

    fn activate_in(
        &self,
        canonical_ref: &str,
        source_open: Option<(&PrincipalId, u64)>,
        wake: StartupWake<'_>,
    ) -> Result<Option<ActivatedHostAgent>> {
        let start = || self.start_driver(canonical_ref, source_open, wake);
        match &self.child_workers {
            Some(workers) => workers.activate(start),
            None => Ok(start()?.map(BoundAgentDriver::detach)),
        }
    }

    fn start_driver(
        &self,
        canonical_ref: &str,
        source_open: Option<(&PrincipalId, u64)>,
        wake: StartupWake<'_>,
    ) -> Result<Option<BoundAgentDriver>> {
        let binding = self.binding_for(canonical_ref)?;
        if self.uses_native_source() && self.mcp_tools.is_some() {
            return Err(Error::Denied(
                "native source execution cannot install external MCP tools",
            ));
        }
        if self.router.has_live_owner(canonical_ref)? {
            if source_open.is_some() {
                return Err(Error::Conflict("source Agent already has a live owner"));
            }
            return Ok(None);
        }
        // Check before constructing a new runtime or opening a source Agent.
        actor_owner::require_ordinary_driver(
            &self.store,
            &self.actor,
            &binding.session_id,
            &binding.branch_id,
        )?;
        let execution = AgentExecutionBinding::from_trusted_host(
            canonical_ref.to_owned(),
            binding.session_id.clone(),
            binding.branch_id.clone(),
        )?;
        let prepare = |session: SessionBinding| {
            let mut options = self.options.clone();
            options.system_prompt = session.system_prompt;
            let mut tools = self.tools.clone();
            tools.root = session.tool_root;
            (
                Agent::builder_from_selection(self.selection.clone(), options),
                tools,
            )
        };
        let start = |agent, owner, jobs, creation_ceiling| {
            let close = Arc::new(RootAgentClose::new(
                self.store.clone(),
                self.actor.clone(),
                canonical_ref.to_owned(),
                owner,
                jobs,
                self.router.clone(),
            )?);
            driver::activate(
                agent,
                self.selection.clone(),
                close,
                wake,
                creation_ceiling,
                self.creation_origin.as_ref(),
            )
        };

        // Build the exact native route before opening admission. A failure
        // here must never fall through to ambient tool configuration.
        #[cfg(feature = "workspace")]
        if let Some(host) = &self.source_host {
            self.store.check_current_harness(
                &self.actor,
                &binding.session_id,
                &binding.branch_id,
                None,
            )?;
            let session = self.store.session(&self.actor, &binding.session_id)?;
            let (builder, tools) = prepare(session.binding);
            let (mut agent, source) = host.build_execution(
                &self.store,
                self.actor.clone(),
                execution.clone(),
                builder,
                &tools,
            )?;
            #[cfg(feature = "web")]
            agent.set_session_executor(self.session_executor.clone());
            if let Some((manager, rev)) = source_open {
                self.store.agent_open_with_source(manager, rev, &source)?;
            }
            let (view, handle) = self.store.activate_with_source(&source)?;
            let journal = Arc::new(handle.with_retry_policy(self.scheduled_retry.clone())?);
            agent.load_history(view.history, Some(journal.clone()))?;
            agent.bind_execution_owner(execution)?;
            let owner = actor_owner::Service::attach_for_agent_with_source(
                self.store.clone(),
                &agent,
                source,
            )?
            .with_worker_journal(journal)?;
            return start(agent, owner, None, None);
        }
        if source_open.is_some() {
            return Err(Error::Denied(
                "explicit source opening requires a native host",
            ));
        }

        // Store verifies the branch is source-free before we open a local root.
        let (view, handle) =
            self.store
                .activate(&self.actor, &binding.session_id, &binding.branch_id)?;
        let journal = Arc::new(handle.with_retry_policy(self.scheduled_retry.clone())?);
        let (builder, tools) = prepare(view.session.binding);
        let ceiling = builder.tool_policy_snapshot();
        let configured = self.configure_ambient(builder, tools)?;
        let mut agent = configured.builder.build()?;
        #[cfg(feature = "web")]
        agent.set_session_executor(self.session_executor.clone());
        agent.load_history(view.history, Some(journal.clone()))?;
        agent.bind_execution_owner(execution)?;
        let creation_ceiling =
            creation_harness::CreationCeiling::new(&ceiling, agent.options().max_output_bytes);
        if let Some(tools) = &self.mcp_tools {
            tools.install(&mut agent)?;
        }
        install_creation_harness(
            &self.store,
            &self.actor,
            &self.selection,
            None,
            &ceiling,
            &mut agent,
        )?;
        let owner = actor_owner::Service::attach_for_agent(
            self.store.clone(),
            &binding.session_id,
            &binding.branch_id,
            &agent,
        )?
        .with_worker_journal(journal)?;
        start(agent, owner, configured.job_runtime, Some(creation_ceiling))
    }
}

impl aw_host::service::AgentActivator for HostAgentActivation {
    fn supports_initial_harness(&self) -> bool {
        self.store.directory().is_some() && !self.uses_native_source()
    }

    fn actor(&self) -> &PrincipalId {
        &self.actor
    }

    fn activate(&self, canonical_ref: &str) -> Result<()> {
        self.activate_in(canonical_ref, None, StartupWake::Created(None))
            .map(|_| ())
    }

    fn activate_created(
        &self,
        canonical_ref: &str,
        recheck: &dyn Fn(u64) -> Result<()>,
    ) -> Result<()> {
        self.activate_in(canonical_ref, None, StartupWake::Created(Some(recheck)))
            .map(|_| ())
    }
}

#[derive(Clone)]
pub struct HostAgentCreator {
    service: aw_host::Service,
    caller: PrincipalId,
    current_agent_ref: String,
    current_project_ref: String,
    writer_epoch: Option<u64>,
    binding: SessionBinding,
    execution_site: String,
    activation: HostAgentActivation,
    default_harness: Option<aw_control::HarnessRevisionRef>,
}

impl HostAgentCreator {
    pub fn new(
        store: SessionStore,
        caller: PrincipalId,
        current_agent_ref: impl Into<String>,
        binding: SessionBinding,
        execution_site: impl Into<String>,
        mut activation: HostAgentActivation,
    ) -> Result<Self> {
        if !store.shares_owner(&activation.store) {
            return Err(Error::Denied(
                "creation and activation require the same Store owner",
            ));
        }
        let current_agent_ref = current_agent_ref.into();
        let current = store.agent_get(&caller, &current_agent_ref)?;
        current.sandbox_ref.as_ref().ok_or(Error::Storage(
            "current Agent is missing its authoritative Sandbox binding",
        ))?;
        let stable_user = store.current_user(&caller)?;
        let canonical_owner = aw_store::stable_user_principal(&stable_user.user_id)?;
        if activation.actor != canonical_owner {
            return Err(Error::Denied(
                "host Agent activation principal is not the caller's canonical stable user",
            ));
        }
        let execution_site = execution_site.into();
        if execution_site.is_empty()
            || execution_site.len() > 128
            || !execution_site.is_ascii()
            || execution_site.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid trusted Agent execution site"));
        }
        let writer_epoch = activation.router.live_writer_epoch(&current_agent_ref)?;
        activation.creation_origin = Some(Arc::new(CreationOrigin {
            caller: caller.clone(),
            reference: current_agent_ref.clone(),
            writer_epoch,
        }));
        Ok(Self {
            service: aw_host::Service::from_store(store),
            writer_epoch,
            caller,
            current_agent_ref,
            current_project_ref: current.project_ref,
            binding,
            execution_site,
            activation,
            default_harness: None,
        })
    }

    /// Trusted creation default, not inheritance from the current Agent. Its exact
    /// revision participates in the original create fingerprint just like an explicit pin.
    pub fn with_default_harness(mut self, revision: aw_control::HarnessRevisionRef) -> Self {
        self.default_harness = Some(revision);
        self
    }

    fn initial_request(&self, mut request: AgentCreateRequest) -> AgentCreateRequest {
        if request.harness_revision.is_none() {
            request.harness_revision.clone_from(&self.default_harness);
        }
        request
    }

    fn context(&self) -> Result<aw_host::CallContext<'_>> {
        let context = aw_host::CallContext::from_trusted_host(
            &self.caller,
            &self.current_agent_ref,
            &self.current_project_ref,
        )?;
        Ok(match self.writer_epoch {
            Some(epoch) => context.with_agent_state_writer_epoch(epoch),
            None => context,
        })
    }

    pub fn create(&self, request_id: &str, request: AgentCreateRequest) -> Result<AgentSnapshot> {
        self.service.agents().create(
            &self.context()?,
            request_id,
            self.initial_request(request),
            aw_host::service::AgentCreateConfig {
                binding: &self.binding,
                execution_site: &self.execution_site,
            },
            &self.activation,
        )
    }

    pub fn create_keyed(
        &self,
        operation_key: &str,
        request: AgentCreateRequest,
    ) -> Result<AgentSnapshot> {
        self.service.agents().create_keyed(
            &self.context()?,
            operation_key,
            self.initial_request(request),
            aw_host::service::AgentCreateConfig {
                binding: &self.binding,
                execution_site: &self.execution_site,
            },
            &self.activation,
        )
    }
}

impl aw_host::AgentCreator for HostAgentCreator {
    fn origin_writer_epoch(&self) -> Option<u64> {
        self.writer_epoch
    }

    fn child_worker_owner(&self) -> Option<&dyn aw_host::service::ChildWorkerOwner> {
        self.activation
            .child_workers
            .as_deref()
            .map(|workers| workers as _)
    }

    fn supports_initial_harness(&self) -> bool {
        aw_host::service::AgentActivator::supports_initial_harness(&self.activation)
    }

    fn caller(&self) -> &PrincipalId {
        &self.caller
    }

    fn current_agent_ref(&self) -> &str {
        &self.current_agent_ref
    }

    fn create(&self, operation_key: &str, request: AgentCreateRequest) -> Result<AgentSnapshot> {
        self.create_keyed(operation_key, request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AccountDescriptor, Agent, AgentExecutionBinding, AgentOptions};
    use aw_agent_core::{
        ModelCall, ModelFuture, ModelIntent, ModelOutput, ModelReply, Provider, RequestSupport,
        Usage,
    };
    use aw_store::{
        AgentCreateRequest, AgentInputAdd, AgentInputIntent, SessionBinding as StoredSessionBinding,
    };
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    struct BlockingProvider {
        entered: Arc<tokio::sync::Notify>,
    }

    struct CompletingProvider {
        calls: Arc<AtomicUsize>,
    }

    impl Provider for CompletingProvider {
        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            Box::pin(async move {
                assert!(messages
                    .iter()
                    .any(|message| message.content == "perform the initial task"));
                self.calls.fetch_add(1, Ordering::SeqCst);
                out.text("initial task complete")?;
                Ok(ModelReply::answer(Usage {
                    input_tokens: Some(3),
                    output_tokens: Some(2),
                }))
            })
        }
    }

    impl Provider for BlockingProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(&'a self, _: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async move {
                self.entered.notify_one();
                std::future::pending::<()>().await;
                unreachable!()
            })
        }
    }

    #[cfg(all(feature = "workspace", unix))]
    #[tokio::test]
    async fn native_source_actor_admission_revalidates_original_live_owner() {
        use aw_agent_core::{
            journal::{TurnJournal, TurnStart},
            CheckpointPolicy, DriverKey, Role, SandboxDriverRegistry, SourceAccess,
            SourceDriverRegistry, SourceName, ToolCall,
        };
        use aw_git::source_driver::{GitSourceDriver, GitSourceLocation};
        use aw_host::{
            source_filesystem::NativeFilesystemDriver,
            source_git::{GitNativeSourceHost, GitNativeSourceResolver},
        };
        use aw_store::{AgentAdmission, AgentHistoryForkAccess, CheckpointRestoreRequest};
        use aw_tools::filesystem::private_artifact::{Kind, ObjectIdentity};
        use serde_json::json;
        use std::sync::atomic::AtomicBool;
        use std::{
            fs,
            io::Write,
            os::unix::fs::{MetadataExt, OpenOptionsExt},
            path::Path,
            process::Command,
            time::Duration,
        };

        // Independent fixture approval of the exact original checkout and
        // artifact namespace. All fixture writers/old Store are gone.
        struct RecoveryFence {
            locations: Vec<GitSourceLocation>,
            _pins: Vec<aw_platform::DirectoryIdentity>,
        }
        impl aw_host::source_checkpoint::GitSourceFence for RecoveryFence {
            fn locations(&self) -> &[GitSourceLocation] {
                &self.locations
            }
        }

        const PROCESS_COMMAND: &str = r#"IFS= read -r first < "$1" && [[ $first == "fixture data" ]] || exit 41; printf process-owned > process-created; printf process-stdout; printf process-stderr >&2"#;
        const RECOVERY_COMMAND: &str = "printf recovered-process > process-recovery; printf process-stdout; printf process-stderr >&2";
        const MIXED_COMMAND: &str =
            "printf mixed-process > mixed-process-created; printf mixed-stdout";

        const GRAPH_COMMAND: &str = "printf graph-process > graph-process-created; printf graph-stdout; printf graph-stderr >&2";
        const GRAPH_RECOVERY_COMMAND: &str = r#"IFS= read -r first < "$1" && [[ $first == "fixture data" ]] || exit 41; printf graph-recovered > graph-process-recovery; printf graph-stdout; printf graph-stderr >&2"#;
        const GRAPH_DIRECT_COMMAND: &str =
            "printf graph-direct > graph-direct-created; printf graph-direct-stdout";
        const GRAPH_STRICT_COMMAND: &str = "printf must-not-start > graph-process-strict";
        // Fixed proof consumers never emit or persist the derived proof,
        // its challenge or key. No external process or network handoff.
        const VAULT_GRAPH_COMMAND: &str = "[[ ${#AW_VAULT_SIGNING_PROOF} == 64 && $AW_VAULT_SIGNING_PROOF != *[!0-9a-f]* ]] || exit 41; printf graph-vault > graph-vault-created; printf graph-stdout; printf graph-stderr >&2";
        const VAULT_DIRECT_COMMAND: &str = "[[ ${#AW_VAULT_SIGNING_PROOF} == 64 && $AW_VAULT_SIGNING_PROOF != *[!0-9a-f]* ]] || exit 41; printf vault-direct > graph-vault-direct; printf graph-direct-stdout";

        // Read the actual sealed file or connected socket. Only approved
        // constant results cross the output/source disclosure boundary.
        const VAULT_FILE_GRAPH_COMMAND: &str = concat!(
            r#"IFS= read -r proof < "$AW_VAULT_SIGNING_PROOF_FILE" && [[ ${#proof} == 64 && $proof != *[!0-9a-f]* && -z ${AW_VAULT_SIGNING_PROOF+x}${AW_VAULT_SIGNING_PROOF_SOCKET_FD+x} ]] || exit 41; "#,
            "printf graph-vault > graph-vault-file-created; printf graph-stdout; printf graph-stderr >&2"
        );
        const VAULT_FILE_DIRECT_COMMAND: &str = concat!(
            r#"IFS= read -r proof < "$AW_VAULT_SIGNING_PROOF_FILE" && [[ ${#proof} == 64 && $proof != *[!0-9a-f]* ]] || exit 41; "#,
            "printf vault-direct > graph-vault-file-direct; printf graph-direct-stdout"
        );
        const VAULT_SOCKET_GRAPH_COMMAND: &str = concat!(
            r#"IFS= read -r -u "$AW_VAULT_SIGNING_PROOF_SOCKET_FD" proof && [[ ${#proof} == 64 && $proof != *[!0-9a-f]* && -z ${AW_VAULT_SIGNING_PROOF+x}${AW_VAULT_SIGNING_PROOF_FILE+x} ]] || exit 41; if IFS= read -r -u "$AW_VAULT_SIGNING_PROOF_SOCKET_FD" extra; then exit 42; fi; "#,
            "printf graph-vault > graph-vault-socket-created; printf graph-stdout; printf graph-stderr >&2"
        );
        const VAULT_SOCKET_DIRECT_COMMAND: &str = concat!(
            r#"IFS= read -r -u "$AW_VAULT_SIGNING_PROOF_SOCKET_FD" proof && [[ ${#proof} == 64 && $proof != *[!0-9a-f]* ]] || exit 41; if IFS= read -r -u "$AW_VAULT_SIGNING_PROOF_SOCKET_FD" extra; then exit 42; fi; "#,
            "printf vault-direct > graph-vault-socket-direct; printf graph-direct-stdout"
        );

        const VAULT_BROKER_GRAPH_COMMAND: &str = concat!(
            r#"fd=$AW_VAULT_SIGNING_BROKER_FD; printf S >&"$fd" && IFS= read -r -u "$fd" first && [[ ${#first} == 64 && $first != *[!0-9a-f]* ]] || exit 41; printf S >&"$fd" && IFS= read -r -u "$fd" second && [[ $second == "$first" ]] || exit 42; "#,
            "printf graph-vault > graph-vault-broker-created; printf graph-stdout; printf graph-stderr >&2"
        );
        const VAULT_BROKER_DIRECT_COMMAND: &str = concat!(
            r#"fd=$AW_VAULT_SIGNING_BROKER_FD; printf S >&"$fd" && IFS= read -r -u "$fd" first && [[ ${#first} == 64 && $first != *[!0-9a-f]* ]] || exit 41; printf S >&"$fd" && IFS= read -r -u "$fd" second && [[ $second == "$first" ]] || exit 42; "#,
            "printf vault-direct > graph-vault-broker-direct; printf graph-direct-stdout"
        );

        // A reviewed fixed builtin-only fixture, NOT a general shell
        // containment driver. It never interprets arbitrary model text.
        struct FixedProcessDriver {
            approval: Option<aw_host::source_approval::NativeSourceApproval>,
            bash: PathBuf,
            // Deliberately withhold proof AFTER actual reaping. The later
            // offline fixture can inspect this exact known builtin-only run.
            withheld_proof: Option<Arc<AtomicBool>>,
            signing_collision: bool,
        }
        impl FixedProcessDriver {
            fn prepare_fixed(
                &self,
                plan: &aw_store::SandboxEffectPlan,
                command_text: &str,
                collision: bool,
            ) -> Result<(
                aw_tools_adapter::process::PreparedPipeLaunch<aw_platform::DirectoryIdentity>,
                aw_host::source_approval::NativeSourceApprovalGuard,
            )> {
                let guard = self
                    .approval
                    .as_ref()
                    .ok_or(Error::Denied("inspection-only fixture driver"))?
                    .read()?;
                let [code, docs] = guard.roots() else {
                    return Err(Error::Denied("fixture requires both named roots"));
                };
                assert_eq!(plan.sandbox.tool_root, guard.base());
                assert!(plan
                    .grant
                    .sources
                    .iter()
                    .eq(guard.roots().iter().map(|root| &root.source)));
                assert_eq!(code.source.binding.binding.name.as_str(), "code");
                assert_eq!(code.source.access, SourceAccess::ReadWrite);
                assert_eq!(docs.source.binding.binding.name.as_str(), "docs");
                assert_eq!(docs.source.access, SourceAccess::ReadOnly);
                // The parent is a coordinate, not a Process working directory.
                // Fixed commands read only the approved sibling's tracked file.
                let pin = aw_platform::DirectoryIdentity::open(&code.physical.path)?;
                assert_eq!(
                    pin.identity()?,
                    (code.physical.volume, code.physical.object)
                );
                let mut command = Command::new(&self.bash);
                command
                    .env_clear()
                    .current_dir(&code.physical.path)
                    .args(["--noprofile", "--norc", "-c", command_text, "fixture"])
                    .arg(docs.physical.path.join("tracked"));
                if collision {
                    command.env(aw_store::SIGNING_PROOF_ENV, "untrusted-reserved-value");
                }
                Ok((
                    aw_tools_adapter::process::PreparedPipeLaunch::from_trusted_command(
                        command, false, pin,
                    ),
                    guard,
                ))
            }
        }
        impl aw_host::source_process::SourceProcessDriver for FixedProcessDriver {
            type Pins = aw_platform::DirectoryIdentity;
            type Witness = aw_host::source_approval::NativeSourceApprovalGuard;
            type Fence = Self::Witness;
            fn operation(&self) -> aw_tools::OperationId {
                aw_tools::OperationId::Bash
            }
            fn prepare(
                &self,
                plan: &aw_store::SandboxEffectPlan,
                arguments: &serde_json::Value,
            ) -> Result<(
                aw_tools_adapter::process::PreparedPipeLaunch<Self::Pins>,
                Self::Witness,
            )> {
                let command_text = if arguments == &json!({"command":PROCESS_COMMAND}) {
                    PROCESS_COMMAND
                } else if arguments == &json!({"command":RECOVERY_COMMAND}) {
                    RECOVERY_COMMAND
                } else if arguments == &json!({"command":MIXED_COMMAND}) {
                    MIXED_COMMAND
                } else if arguments == &json!({"command":GRAPH_COMMAND}) {
                    GRAPH_COMMAND
                } else if arguments == &json!({"command":GRAPH_RECOVERY_COMMAND}) {
                    GRAPH_RECOVERY_COMMAND
                } else if arguments == &json!({"command":GRAPH_DIRECT_COMMAND}) {
                    GRAPH_DIRECT_COMMAND
                } else if arguments == &json!({"command":GRAPH_STRICT_COMMAND}) {
                    GRAPH_STRICT_COMMAND
                } else {
                    return Err(Error::Denied(
                        "fixture driver admits only reviewed fixed commands",
                    ));
                };
                self.prepare_fixed(plan, command_text, false)
            }
            fn prepare_with_signing_capability(
                &self,
                plan: &aw_store::SandboxEffectPlan,
                arguments: &serde_json::Value,
                selection: &aw_store::SigningProcessProof,
                projection: aw_agent_core::VaultProjection,
            ) -> Result<(
                aw_tools_adapter::process::PreparedPipeLaunch<Self::Pins>,
                Self::Witness,
            )> {
                if selection.name.as_str() != "signing"
                    || selection.entry != "fixture"
                    || selection.scope != "fixture-graph-signing"
                    || selection.challenge != b"reviewed fixture challenge"
                {
                    return Err(Error::Denied(
                        "fixture signing consumer requires its fixed profile",
                    ));
                }
                use aw_agent_core::VaultProjection;
                let (graph, direct) = match projection {
                    VaultProjection::Env => (VAULT_GRAPH_COMMAND, VAULT_DIRECT_COMMAND),
                    VaultProjection::File => (VAULT_FILE_GRAPH_COMMAND, VAULT_FILE_DIRECT_COMMAND),
                    VaultProjection::Socket => {
                        (VAULT_SOCKET_GRAPH_COMMAND, VAULT_SOCKET_DIRECT_COMMAND)
                    }
                    VaultProjection::Broker => {
                        (VAULT_BROKER_GRAPH_COMMAND, VAULT_BROKER_DIRECT_COMMAND)
                    }
                };
                let command = if arguments == &json!({"command":graph}) {
                    graph
                } else if arguments == &json!({"command":direct}) {
                    direct
                } else {
                    return Err(Error::Denied(
                        "fixture admits only reviewed proof consumers",
                    ));
                };
                self.prepare_fixed(plan, command, self.signing_collision)
            }
            fn prove_quiescent(
                &self,
                witness: Self::Witness,
                terminal: &aw_tools::filesystem::runner::ProcessTerminal,
            ) -> Result<Self::Fence> {
                // This fixed builtin-only command has no external or
                // descendant execution. The original Process has been reaped.
                assert_eq!(
                    terminal.exit,
                    aw_tools::filesystem::runner::ProcessExit::Code(0)
                );
                if let Some(observed) = &self.withheld_proof {
                    observed.store(true, Ordering::SeqCst);
                    return Err(Error::Denied(
                        "fixture Process quiescence proof unavailable",
                    ));
                }
                Ok(witness)
            }
        }

        // Fault only the actual original node terminal persist callback,
        // after the real native worker and physical proof completed.
        // No manufactured ToolStarted/ToolFinished or source proof.
        struct LostNodeSettlement<R>(Arc<R>);
        impl<R: aw_tools_adapter::operation_router::OperationRouter>
            aw_tools_adapter::operation_router::OperationRouter for LostNodeSettlement<R>
        {
            fn claim_route(
                &self,
                operation: aw_tools::OperationId,
            ) -> Option<aw_agent_core::tool::ToolClaimRoute> {
                self.0.claim_route(operation)
            }
            fn execute<'a>(
                &'a self,
                operation: aw_tools::OperationId,
                ctx: aw_agent_core::ToolContext,
                arguments: &'a serde_json::Value,
                original: Arc<dyn aw_agent_core::Tool>,
            ) -> aw_agent_core::tool::ToolFuture<'a> {
                self.0.execute(operation, ctx, arguments, original)
            }
        }
        impl<R: aw_tools_adapter::native_filesystem::SourceGraphExecutor>
            aw_tools_adapter::native_filesystem::SourceGraphExecutor for LostNodeSettlement<R>
        {
            fn execute_node<'a>(
                &'a self,
                request: aw_tools_adapter::native_filesystem::SourceGraphNodeRequest<'a>,
            ) -> aw_tools_adapter::native_filesystem::SourceGraphNodeFuture<'a> {
                self.0.execute_node(request)
            }
            fn settle_node(
                &self,
                ctx: &aw_agent_core::ToolContext,
                node: &aw_tools::filesystem::job_manager::RunningNode,
                transition: aw_tools::filesystem::job::Transition,
            ) -> Result<()> {
                if node.binding().coordinate == 2 {
                    let mut foreign = transition;
                    foreign.node = Some(1);
                    assert!(self.0.settle_node(ctx, node, foreign).is_err());
                    return Err(Error::Protocol("fixture lost original node settlement"));
                }
                self.0.settle_node(ctx, node, transition)
            }
        }

        struct NativeProvider {
            calls: Arc<AtomicUsize>,
        }
        impl Provider for NativeProvider {
            fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
                intent.text(true)
            }

            fn invoke<'a>(
                &'a self,
                call: ModelCall<'a>,
                out: &'a mut ModelOutput<'_>,
            ) -> ModelFuture<'a> {
                let messages = call.request().messages();
                let tools = call.request().tools();
                Box::pin(async move {
                    self.calls.fetch_add(1, Ordering::SeqCst);
                    let user = messages.iter().rposition(|m| m.role == Role::User).unwrap();
                    let results: Vec<_> = messages[user + 1..]
                        .iter()
                        .filter(|m| m.role == Role::Tool)
                        .collect();
                    let prompt = messages[user].content.as_str();
                    if matches!(
                        prompt,
                        "perform source Process"
                            | "reject uncontained Process"
                            | "interrupt-process-before-claim"
                            | "interrupt-process-before-release"
                    ) {
                        assert_eq!(tools.len(), 1);
                        assert_eq!(tools[0].name, "bash");
                        assert!(tools[0].parameters["properties"]
                            .get("background")
                            .is_none());
                    } else if prompt.starts_with("interrupt-process-graph-") {
                        assert_eq!(
                            tools
                                .iter()
                                .map(|tool| tool.name.as_str())
                                .collect::<std::collections::BTreeSet<_>>(),
                            std::collections::BTreeSet::from(["batch", "bash", "read", "write"])
                        );
                        let batch = tools.iter().find(|tool| tool.name == "batch").unwrap();
                        assert!(batch.parameters["properties"].get("background").is_none());
                    } else if prompt.starts_with("interrupt-graph-") {
                        assert_eq!(
                            tools
                                .iter()
                                .map(|tool| tool.name.as_str())
                                .collect::<std::collections::BTreeSet<_>>(),
                            std::collections::BTreeSet::from(["batch", "read", "write"])
                        );
                        let batch = tools.iter().find(|tool| tool.name == "batch").unwrap();
                        assert!(batch.parameters["properties"].get("background").is_none());
                    } else if prompt == "interrupt-mixed-before-claim" {
                        assert_eq!(
                            tools
                                .iter()
                                .map(|tool| tool.name.as_str())
                                .collect::<std::collections::BTreeSet<_>>(),
                            std::collections::BTreeSet::from(["bash", "read", "write"])
                        );
                    } else {
                        assert_eq!(tools.len(), 2);
                    }
                    let call = match (prompt, results.len()) {
                        (
                            "interrupt-process-graph-success"
                            | "interrupt-process-graph-vault-success"
                            | "interrupt-process-graph-vault-file-success"
                            | "interrupt-process-graph-vault-socket-success"
                            | "interrupt-process-graph-vault-broker-success",
                            0,
                        ) => Some(ToolCall {
                            id: "graph-direct-process".into(),
                            name: "bash".into(),
                            arguments: json!({"command": match prompt {
                                "interrupt-process-graph-vault-success" => VAULT_DIRECT_COMMAND,
                                "interrupt-process-graph-vault-file-success" => VAULT_FILE_DIRECT_COMMAND,
                                "interrupt-process-graph-vault-socket-success" => VAULT_SOCKET_DIRECT_COMMAND,
                                "interrupt-process-graph-vault-broker-success" => VAULT_BROKER_DIRECT_COMMAND,
                                _ => GRAPH_DIRECT_COMMAND,
                            }}),
                        }),
                        (
                            "interrupt-process-graph-success"
                            | "interrupt-process-graph-vault-success"
                            | "interrupt-process-graph-vault-file-success"
                            | "interrupt-process-graph-vault-socket-success"
                            | "interrupt-process-graph-vault-broker-success",
                            1,
                        )
                        | (
                            "interrupt-process-graph-recovery"
                            | "interrupt-process-graph-strict"
                            | "interrupt-process-graph-vault-stale"
                            | "interrupt-process-graph-vault-collision"
                            | "interrupt-process-graph-vault-file-mismatch"
                            | "interrupt-process-graph-vault-socket-collision",
                            0,
                        ) => {
                            if prompt.ends_with("success") {
                                assert!(
                                    results[0].content.contains("graph-direct-stdout"),
                                    "{:?}",
                                    results[0]
                                );
                            }
                            let (command, path) = match prompt {
                                "interrupt-process-graph-success" => {
                                    (GRAPH_COMMAND, "graph-process-created")
                                }
                                "interrupt-process-graph-recovery" => {
                                    (GRAPH_RECOVERY_COMMAND, "graph-process-recovery")
                                }
                                "interrupt-process-graph-strict" => {
                                    (GRAPH_STRICT_COMMAND, "graph-process-strict")
                                }
                                "interrupt-process-graph-vault-file-success"
                                | "interrupt-process-graph-vault-file-mismatch" => {
                                    (VAULT_FILE_GRAPH_COMMAND, "graph-vault-file-created")
                                }
                                "interrupt-process-graph-vault-socket-success"
                                | "interrupt-process-graph-vault-socket-collision" => {
                                    (VAULT_SOCKET_GRAPH_COMMAND, "graph-vault-socket-created")
                                }
                                "interrupt-process-graph-vault-broker-success" => {
                                    (VAULT_BROKER_GRAPH_COMMAND, "graph-vault-broker-created")
                                }
                                _ => (VAULT_GRAPH_COMMAND, "graph-vault-created"),
                            };
                            Some(ToolCall {
                                id: "source-process-graph".into(),
                                name: "batch".into(),
                                arguments: json!({"ops":[
                                    ["read", {"path":"docs/tracked"}],
                                    ["bash", {"command":command}],
                                    ["read", {"path":format!("code/{path}")}],
                                    ["write", {"path":"code/process-graph-skipped","content":"must not exist"}, "1.fail"]
                                ]}),
                            })
                        }
                        (
                            "interrupt-graph-before-claim"
                            | "interrupt-graph-after-settlement"
                            | "interrupt-graph-lost-node"
                            | "interrupt-graph-needs-inspection",
                            0,
                        ) => {
                            let path = match prompt {
                                "interrupt-graph-before-claim" => "graph-not-started",
                                "interrupt-graph-after-settlement" => "graph-created",
                                "interrupt-graph-lost-node" => "graph-unreleased",
                                _ => "graph-inspected",
                            };
                            Some(ToolCall {
                                id: "source-graph-fixture".into(),
                                name: "batch".into(),
                                arguments: json!({"ops":[
                                    ["read", {"path":"docs/tracked"}],
                                    ["write", {"path":format!("code/{path}"),"content":"graph node"}],
                                    ["read", {"path":format!("code/{path}")}],
                                    ["write", {"path":"code/graph-skipped","content":"must not exist"}, "1.fail"]
                                ]}),
                            })
                        }
                        ("interrupt-mixed-before-claim", 0) => Some(ToolCall {
                            id: "mixed-read".into(),
                            name: "read".into(),
                            arguments: json!({"path":"docs/tracked"}),
                        }),
                        ("interrupt-mixed-before-claim", 1) => {
                            assert!(results[0].content.contains("fixture data"));
                            Some(ToolCall {
                                id: "mixed-process".into(),
                                name: "bash".into(),
                                arguments: json!({"command":MIXED_COMMAND}),
                            })
                        }
                        ("interrupt-mixed-before-claim", 2) => {
                            assert!(
                                results[1].content.contains("mixed-stdout"),
                                "{:?}",
                                results[1]
                            );
                            Some(ToolCall {
                                id: "mixed-unclaimed".into(),
                                name: "write".into(),
                                arguments: json!({"path":"code/mixed-not-started","content":"must not exist"}),
                            })
                        }
                        ("perform source Process" | "reject uncontained Process", 0) => {
                            Some(ToolCall {
                                id: "source-process-fixture".into(),
                                name: "bash".into(),
                                arguments: json!({"command":PROCESS_COMMAND}),
                            })
                        }
                        (
                            "interrupt-process-before-claim" | "interrupt-process-before-release",
                            0,
                        ) => Some(ToolCall {
                            id: "source-process-recovery".into(),
                            name: "bash".into(),
                            arguments: json!({"command":RECOVERY_COMMAND}),
                        }),
                        ("reject uncontained Process", 1) => {
                            assert!(
                                results[0].content.contains(
                                    "required closed descendant containment is unavailable"
                                ),
                                "{:?}",
                                results[0]
                            );
                            out.text("containment refused")?;
                            None
                        }
                        ("perform source Process", 1) => {
                            assert!(
                                results[0].content.contains("process-stdout"),
                                "{:?}",
                                results[0]
                            );
                            assert!(
                                results[0].content.contains("process-stderr"),
                                "{:?}",
                                results[0]
                            );
                            out.text("process done")?;
                            None
                        }
                        ("interrupt-read-before-claim", 0) => Some(ToolCall {
                            id: "no-start-read".into(),
                            name: "read".into(),
                            arguments: json!({"path":"docs/tracked"}),
                        }),
                        ("interrupt-write-before-claim", 0) => Some(ToolCall {
                            id: "no-start-write".into(),
                            name: "write".into(),
                            arguments: json!({"path":"code/not-started","content":"must not exist"}),
                        }),
                        (_, 0) => Some(ToolCall {
                            id: "read-fixture".into(),
                            name: "read".into(),
                            arguments: json!({"path":"docs/tracked"}),
                        }),
                        (_, 1) => {
                            assert!(
                                results[0].content.contains("fixture data"),
                                "{:?}",
                                results[0]
                            );
                            Some(ToolCall {
                                id: "write-fixture".into(),
                                name: "write".into(),
                                arguments: json!({"path":"code/created","content":"native actor"}),
                            })
                        }
                        (_, 2) => {
                            out.text("done")?;
                            None
                        }
                        _ => panic!("unexpected native tool round"),
                    };
                    let usage = Usage {
                        input_tokens: Some(3),
                        output_tokens: Some(2),
                    };
                    match call {
                        Some(call) => ModelReply::calls(vec![call], usage),
                        None => Ok(ModelReply::answer(usage)),
                    }
                })
            }
        }

        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let temp = Temp(crate::test_support::temp_dir("native-source-actor"));
        aw_platform::ensure_private_dir(&temp.0).unwrap();
        let state = temp.0.join("state");
        let base = temp.0.join("sources");
        let repo = base.join("code");
        let docs = base.join("docs");
        let initial = temp.0.join("initial");
        let approvals = temp.0.join("approvals");
        for path in [&state, &base, &repo, &docs, &initial, &approvals] {
            aw_platform::ensure_private_dir(path).unwrap();
        }
        let executable = std::env::var_os("AW_GIT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/usr/bin/git"));
        fs::write(base.join("tracked"), b"parent sentinel").unwrap();
        for (checkout, contents) in [(&repo, "private code"), (&docs, "fixture data\n")] {
            let git = |args: &[&str]| {
                let out = Command::new(&executable)
                    .current_dir(checkout)
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .env("GIT_CONFIG_GLOBAL", "/dev/null")
                    .args(args)
                    .output()
                    .unwrap();
                assert!(
                    out.status.success(),
                    "{:?}: {}",
                    args,
                    String::from_utf8_lossy(&out.stderr)
                );
            };
            git(&["init", "-q"]);
            git(&["config", "user.name", "Fixture"]);
            git(&["config", "user.email", "fixture@example.invalid"]);
            fs::write(checkout.join("tracked"), contents).unwrap();
            git(&["add", "tracked"]);
            git(&["commit", "--no-gpg-sign", "-qm", "fixture"]);
        }
        let docs_index = fs::read(docs.join(".git/index")).unwrap();
        let index = fs::read(repo.join(".git/index")).unwrap();
        // The exclusive cold owner may withdraw an unrelated definition.
        // Even a compatible Git update must wait for original settlement.
        let reopen_with_hazard = || {
            let root = SourceDriverRegistry::new();
            let implementation = || GitSourceDriver::new(&executable).unwrap();
            let git = implementation().register(&root).unwrap();
            let unused = root
                .register(
                    aw_agent_core::DriverKey::builtin("unused").unwrap(),
                    git.schemas(),
                    implementation(),
                )
                .unwrap();
            let rev = root.revision().unwrap();
            let mut store =
                SessionStore::open_with_sources(&state, root, Default::default()).unwrap();
            assert!(matches!(
                store.replace_compatible_source_driver(
                    &git,
                    git.schemas(),
                    implementation(),
                    Some(rev)
                ),
                Err(Error::Conflict(
                    "unresolved source mutation custody prevents registry maintenance"
                ))
            ));
            assert_eq!(
                store.remove_source_driver(&unused, Some(rev)).unwrap(),
                rev + 1
            );
            store
        };
        let registry = SourceDriverRegistry::new();
        let handle = GitSourceDriver::new(&executable)
            .unwrap()
            .register(&registry)
            .unwrap();
        let manager = PrincipalId::new(aw_platform::local_principal().unwrap()).unwrap();
        let store =
            SessionStore::open_with_sources(&state, registry.clone(), Default::default()).unwrap();
        let layout = |path: &Path| StoredSessionBinding {
            working_directory: path.to_owned(),
            tool_root: path.to_owned(),
            system_prompt: "fixture".into(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        };
        let (parent, branch) = store.create(&manager, "fixture", layout(&initial)).unwrap();
        let info = store
            .agent_binding(&manager, &parent.id, &branch.id)
            .unwrap();
        let parent_ref = format!(
            "/d:{}/i:{}/p:{}/a:{}",
            info.domain_handle, info.identity_handle, info.project_handle, info.agent_handle
        );
        let history = store
            .checkpoint_create_history_only(&manager, &parent_ref, None, "fixture:history")
            .unwrap();
        let locations = [("code", &repo), ("docs", &docs)].map(|(name, path)| GitSourceLocation {
            name: SourceName::new(name).unwrap(),
            repository: path.clone(),
            repository_identity: aw_platform::DirectoryIdentity::open(path)
                .unwrap()
                .identity()
                .unwrap(),
        });
        let bindings = locations.each_ref().map(|location| {
            store
                .source_driver(&handle)
                .unwrap()
                .binding(
                    &location.repository,
                    location.name.clone(),
                    SourceAccess::ReadWrite,
                    CheckpointPolicy::Required,
                )
                .unwrap()
        });
        let artifact_identity = aw_platform::DirectoryIdentity::open(&approvals)
            .unwrap()
            .identity()
            .unwrap();
        let recovery_fence = || -> Result<RecoveryFence> {
            let artifacts = aw_platform::DirectoryIdentity::open(&approvals)?;
            assert_eq!(artifacts.identity()?, artifact_identity);
            Ok(RecoveryFence {
                locations: locations.to_vec(),
                _pins: vec![
                    aw_platform::DirectoryIdentity::open(&base)?,
                    aw_platform::DirectoryIdentity::open(&repo)?,
                    aw_platform::DirectoryIdentity::open(&docs)?,
                    artifacts,
                ],
            })
        };
        let restored = store
            .checkpoint_restore_baseline(
                &manager,
                &CheckpointRestoreRequest {
                    checkpoint: history.id,
                    project: None,
                    title: None,
                    access: AgentHistoryForkAccess::Private,
                    task: None,
                },
                &layout(&base),
                &bindings,
                "fixture:baseline",
                "local",
            )
            .unwrap();
        let reference = restored.agent.canonical_ref;
        let execution = store.agent_execution_binding(&manager, &reference).unwrap();
        let session = execution.session_id().to_owned();
        let branch = execution.branch_id().to_owned();
        let owner = store.session(&manager, &session).unwrap().owner;
        let sandbox = store
            .sandbox_get(&manager, restored.agent.sandbox_ref.as_deref().unwrap())
            .unwrap();
        let mut config = json!({
            "version":1, "store_directory":state,
            "store_generation":store.local_process_info().unwrap().store_generation,
            "manager":manager, "actor":owner, "agent_ref":reference,
            "sandbox_ref":sandbox.canonical_ref, "sandbox_rev":sandbox.rev,
            "policy_ref":"host:fixture-native-actor", "base":base,
            "directories":[
                {"name":"code", "repository":repo, "repository_identity":locations[0].repository_identity,
                    "binding_rev":sandbox.sources[0].binding_rev,"access":"read_write"},
                {"name":"docs", "repository":docs, "repository_identity":locations[1].repository_identity,
                    "binding_rev":sandbox.sources[1].binding_rev,"access":"read_only"}
            ]
        });
        aw_platform::open_private_new(&approvals.join("git-native.json"))
            .unwrap()
            .write_all(&serde_json::to_vec(&config).unwrap())
            .unwrap();
        let provision = |store: &SessionStore| {
            let resolver = GitNativeSourceResolver::new(store.clone(), handle.clone()).unwrap();
            let approval = resolver
                .provision_configured_approval(&manager, &approvals)
                .unwrap();
            let drivers = SandboxDriverRegistry::new();
            let native = drivers
                .register(
                    DriverKey::builtin("native-filesystem").unwrap(),
                    NativeFilesystemDriver,
                )
                .unwrap();
            GitNativeSourceHost::new(approval, handle.clone(), drivers, native).unwrap()
        };
        let calls = Arc::new(AtomicUsize::new(0));
        let seed = Agent::builder()
            .model(
                Arc::new(NativeProvider {
                    calls: calls.clone(),
                }),
                AgentOptions::new("fixture", "model"),
            )
            .account(
                AccountDescriptor::personal("fixture", owner.clone(), "local", ["model".into()]),
                owner.clone(),
                "local",
            )
            .build()
            .unwrap();
        let selection = seed
            .provider_accounts()
            .select(&owner, "fixture", "model")
            .unwrap();
        let mut tools = aw_tools_adapter::LocalToolOptions::new(
            base.clone(),
            aw_tools_adapter::ToolMode::Workspace,
        );
        tools.selected_tools = vec!["read".into(), "write".into()];
        let host = provision(&store);
        let build = |store: &SessionStore, host: &GitNativeSourceHost| {
            host.build_execution(
                store,
                owner.clone(),
                execution.clone(),
                Agent::builder_from_selection(
                    selection.clone(),
                    AgentOptions::new("fixture", "model"),
                ),
                &tools,
            )
        };
        assert!(build(&store, &host).is_err());
        let grant = host.publish_grant(&manager, 0).unwrap();
        let outsider = PrincipalId::new("internal:fixture:protected-source-viewer").unwrap();
        // An independent source grant does not confer disclosure to a
        // legacy Session viewer. Reject the source-aware host before
        // activation; retiring the viewer permits the original private route.
        store
            .grant(&manager, &session, &outsider, Some(false))
            .unwrap();
        assert!(store.read_branch_view(&outsider, &session, &branch).is_ok());
        assert!(matches!(
            build(&store, &host),
            Err(Error::Denied(
                "source disclosure requires a private Session audience"
            ))
        ));
        store.grant(&manager, &session, &outsider, None).unwrap();
        let (mut agent, source) = build(&store, &host).unwrap();
        let held = store.agent_get(&manager, &reference).unwrap();
        assert_eq!(held.admission, AgentAdmission::Held);
        assert!(store.activate_with_source(&source).is_err());
        assert!(store
            .agent_admission(&manager, &reference, AgentAdmission::Open, Some(held.rev))
            .is_err());
        store
            .agent_open_with_source(&manager, held.rev, &source)
            .unwrap();
        assert!(store.activate(&owner, &session, &branch).is_err());
        let (view, journal) = store.activate_with_source(&source).unwrap();
        assert!(journal
            .acknowledge("blanket inspection is not source proof".into())
            .await
            .is_err());
        assert!(journal
            .begin(
                TurnStart {
                    turn_id: view.history.next_turn_id,
                    prompt: "unowned".into(),
                    identity: selection.identity().clone()
                }
                .into()
            )
            .await
            .is_err());
        agent
            .load_history(view.history, Some(Arc::new(journal)))
            .unwrap();
        let actor = actor_owner::Service::attach_for_agent_with_source(
            store.clone(),
            &agent,
            source.clone(),
        )
        .unwrap();
        actor
            .submit_bound_text(&agent, "perform source task")
            .unwrap();
        let turn = actor
            .run_once(&mut agent, |_| Ok(()))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            turn.outcome,
            aw_agent_core::Outcome::Completed,
            "{:?}",
            turn
        );
        assert_eq!(turn.tool_records.len(), 2);
        // Actual source custody has now committed the independent maximum
        // disclosure ceiling. Same-user exact history inherits it even
        // without a source layout, and cannot launder it via legacy export.
        assert!(store
            .grant(&manager, &session, &outsider, Some(false))
            .is_err());
        assert!(store
            .read_branch_view(&outsider, &session, &branch)
            .is_err());
        assert!(store.export_jsonl(&manager, &session).is_err());
        let fork_root = temp.0.join("protected-history-fork");
        fs::create_dir(&fork_root).unwrap();
        let (fork, fork_branch) = store
            .create_agent_from_history_ref(
                &manager,
                &reference,
                "protected exact history",
                layout(&fork_root),
                AgentHistoryForkAccess::Private,
            )
            .unwrap();
        let inherited = store
            .read_agent_branch_view(&manager, &fork.id, &fork_branch.id)
            .unwrap();
        assert_eq!(inherited.history.turns.len(), 1);
        assert_eq!(json!(inherited.history.turns[0]), json!(turn));
        assert!(store
            .grant(&manager, &fork.id, &outsider, Some(false))
            .is_err());
        assert!(store.export_jsonl(&manager, &fork.id).is_err());
        assert!(store
            .reconcile_native_turn(&manager, &reference, turn.id)
            .is_err());
        assert_eq!(fs::read(repo.join("created")).unwrap(), b"native actor");
        assert_eq!(fs::read(repo.join(".git/index")).unwrap(), index);
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        actor
            .enqueue_bound_text(
                &agent,
                "fixture:next",
                2,
                aw_store::QueueTarget::Auto,
                1,
                "second source task",
            )
            .unwrap();
        let held = store
            .agent_admission(&manager, &reference, AgentAdmission::Held, None)
            .unwrap();
        assert!(actor.admit_next_queued(&agent).is_err());
        store
            .agent_open_with_source(&manager, held.rev, &source)
            .unwrap();
        assert!(host.revoke().await);
        assert!(actor.admit_next_queued(&agent).is_err());
        assert!(store.activate_with_source(&source).is_err());
        assert_eq!(
            store.sandbox_grant_status(&manager, &reference).unwrap(),
            grant
        );
        assert!(store
            .actor_queue_list(&owner, &session)
            .unwrap()
            .iter()
            .all(|fact| fact.state == aw_store::QueueState::Pending));
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        drop(actor);
        drop(agent);
        drop(source);
        drop(host);
        drop(store);

        // The fixture is the independent approving host. Every restart
        // uses a fresh decision over the exact committed Sandbox.
        let mut refresh = |store: &SessionStore| {
            let current = store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap();
            assert!(current.rev > sandbox.rev);
            assert_eq!(current.sources, sandbox.sources);
            config["sandbox_rev"] = json!(current.rev);
            fs::write(
                approvals.join("git-native.json"),
                serde_json::to_vec(&config).unwrap(),
            )
            .unwrap();
            provision(store)
        };
        let mut grant_rev = grant.revision;
        for (tool, sequence) in [("read", 3), ("write", 4)] {
            // Same durable open intent and pending ciphertext, no live grant.
            let store =
                SessionStore::open_with_sources(&state, registry.clone(), Default::default())
                    .unwrap();
            assert!(store.activate(&owner, &session, &branch).is_err());
            let host = refresh(&store);
            assert!(build(&store, &host).is_err());
            grant_rev = host.publish_grant(&manager, grant_rev).unwrap().revision;
            let (mut agent, source) = build(&store, &host).unwrap();
            let (view, journal) = store.activate_with_source(&source).unwrap();
            let turn_id = view.history.next_turn_id;
            agent
                .load_history(view.history, Some(Arc::new(journal)))
                .unwrap();
            let actor = actor_owner::Service::attach_for_agent_with_source(
                store.clone(),
                &agent,
                source.clone(),
            )
            .unwrap();
            let request_id = format!("fixture:no-start-{tool}");
            actor
                .enqueue_bound_text(
                    &agent,
                    &request_id,
                    sequence,
                    aw_store::QueueTarget::Auto,
                    -1,
                    &format!("interrupt-{tool}-before-claim"),
                )
                .unwrap();
            assert_eq!(
                actor
                    .admit_next_queued(&agent)
                    .unwrap()
                    .unwrap()
                    .request
                    .request_id,
                request_id,
            );
            let before = store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap();
            // Lose the actual Actor immediately after the real journal
            // acknowledgement, before the fixed native route is polled.
            // No fake journal row, driver receipt, or production fault hook.
            let task = tokio::spawn(async move {
                actor
                    .run_once(&mut agent, |event| {
                        if let aw_agent_core::AgentEvent::ToolStarted { record, .. } = event {
                            assert_eq!(record.call.name, tool);
                            panic!("fixture lost original Actor after intent");
                        }
                        Ok(())
                    })
                    .await
            });
            let panic = task
                .await
                .expect_err("fixture must lose Actor")
                .into_panic();
            assert_eq!(
                panic.downcast_ref::<&str>(),
                Some(&"fixture lost original Actor after intent")
            );
            assert_eq!(
                store
                    .actor_queue_fact(&owner, &session, &request_id)
                    .unwrap()
                    .state,
                aw_store::QueueState::Accepted,
            );
            assert_eq!(
                store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap(),
                before,
            );
            drop(source);
            drop(host);
            drop(store);

            // Actual exclusive Store restart reconstructs the original
            // interrupted intent without requiring a live source approval.
            let store =
                SessionStore::open_with_sources(&state, registry.clone(), Default::default())
                    .unwrap();
            let interrupted = store
                .read_agent_branch_view(&owner, &session, &branch)
                .unwrap();
            let original = interrupted.history.turns.last().unwrap();
            assert_eq!(original.id, turn_id);
            assert_eq!(original.outcome, aw_agent_core::Outcome::Failed);
            assert_eq!(original.tool_records.len(), 1);
            assert_eq!(
                original.tool_records[0].status,
                aw_agent_core::ToolStatus::Interrupted
            );
            assert_eq!(original.invocations.len(), 1);
            assert_eq!(interrupted.history.needs_reconciliation, tool == "write");
            assert!(store
                .sandbox_recover_tool_source_effect(
                    &manager,
                    &reference,
                    turn_id,
                    &original.tool_records[0].call.id,
                    |_| panic!("unclaimed intent has no physical recovery custody"),
                )
                .is_err());
            let reconcile = || store.reconcile_native_turn(&manager, &reference, turn_id);
            let queue = || {
                store
                    .actor_queue_fact(&owner, &session, &request_id)
                    .unwrap()
            };
            let item = state
                .join("secrets/items")
                .join(format!("{}.bin", queue().payload_ref));
            if tool == "read" {
                use aw_store::{ObservationOutcome, ObservationValue, SnapshotContent::Status};
                let ObservationOutcome::Snapshot {
                    cursor,
                    value: ObservationValue::Agent { agent: before, .. },
                } = store
                    .observation_read(Status, &owner, &reference, &reference, None)
                    .unwrap()
                else {
                    panic!("expected original Agent snapshot")
                };
                let key = state.join("secrets/master.key");
                let saved = temp.0.join("offline-master.key");
                fs::rename(&key, &saved).unwrap();
                let (wake, cleanup) = tokio::join!(biased;
                    tokio::time::timeout(Duration::from_secs(3), store.observation_watch(Status, &owner,
                        &reference, &reference, &cursor, aw_store::MAX_OBSERVATION_WAIT_MS)),
                    async { reconcile() },
                );
                assert!(matches!(cleanup, Err(Error::Io(_))));
                assert!(
                    matches!(wake.expect("committed source recovery must wake the reader").unwrap(),
                    ObservationOutcome::Snapshot { value: ObservationValue::Agent { agent, .. }, .. } if agent.rev == before.rev + 1)
                );
                assert_eq!(queue().state, aw_store::QueueState::Inspected);
                assert!(!key.exists() && item.exists());
                fs::rename(saved, key).unwrap();
            } else {
                let result = reconcile().unwrap();
                assert!(result.changed && result.hazard_cleared);
            }
            // Exact replay can finish the missed unlink; never repeat the Run or its effects.
            let replay = reconcile().unwrap();
            assert!(!item.exists());
            assert_eq!(replay.source_effects, 0);
            assert_eq!(replay.input, aw_store::InputAdmissionState::Inspected);
            assert_eq!(replay.queue, Some(aw_store::QueueState::Inspected));
            assert_eq!(replay.unclaimed_no_start, 1);
            assert!(!replay.changed);
            assert!(!replay.hazard_cleared);
            let settled = store
                .read_agent_branch_view(&owner, &session, &branch)
                .unwrap();
            assert_eq!(
                serde_json::to_value(settled.history.turns.last().unwrap()).unwrap(),
                serde_json::to_value(original).unwrap()
            );
            assert!(!settled.history.needs_reconciliation);
            assert_eq!(
                store
                    .actor_queue_fact(&owner, &session, "fixture:next")
                    .unwrap()
                    .state,
                aw_store::QueueState::Pending,
            );
            assert_eq!(
                store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap(),
                before
            );
            assert!(!repo.join("not-started").exists());
            assert_eq!(fs::read(repo.join(".git/index")).unwrap(), index);
        }
        assert_eq!(calls.load(Ordering::SeqCst), 5);
        // Even after all releases, the cold product owner must refuse
        // both a former viewer and the narrower native-only route.
        let offline_owner = |prior: SessionStore, turn| {
            drop(prior);
            let store = crate::sessions::open_sqlite_owner(&state).unwrap();
            assert!(store
                .reconcile_source_turn(&outsider, &reference, turn)
                .is_err());
            assert!(store
                .reconcile_native_turn(&manager, &reference, turn)
                .is_err());
            store
        };
        for (strict, message_id, prompt) in [
            (true, 5, "reject uncontained Process"),
            (false, 6, "perform source Process"),
            (false, 7, "interrupt-process-before-claim"),
            (false, 8, "interrupt-process-before-release"),
            (false, 9, "interrupt-mixed-before-claim"),
        ] {
            let mixed = prompt == "interrupt-mixed-before-claim";
            let store =
                SessionStore::open_with_sources(&state, registry.clone(), Default::default())
                    .unwrap();
            let current = store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap();
            // Fresh independent approval, not the prior durable grant.
            // Use the already configured original source layout.
            // The refresh closure updates the private config using current rev.
            drop(refresh(&store));
            let resolver = GitNativeSourceResolver::new(store.clone(), handle.clone()).unwrap();
            let approval = resolver
                .provision_configured_approval(&manager, &approvals)
                .unwrap();
            drop(resolver);
            let drivers = SandboxDriverRegistry::new();
            let bash = std::env::var_os("AW_BASH")
                .map(PathBuf::from)
                .or_else(|| option_env!("AW_DEFAULT_BASH").map(PathBuf::from))
                .expect("trusted fixture Bash");
            let driver = drivers
                .register(
                    DriverKey::builtin("fixture-source-process").unwrap(),
                    FixedProcessDriver {
                        approval: Some(approval.clone()),
                        bash,
                        withheld_proof: None,
                        signing_collision: false,
                    },
                )
                .unwrap();
            let native = drivers
                .register(
                    DriverKey::builtin("native-filesystem").unwrap(),
                    NativeFilesystemDriver,
                )
                .unwrap();
            let host = GitNativeSourceHost::new(approval.clone(), handle.clone(), drivers, native)
                .unwrap();
            let mut options = aw_tools_adapter::LocalToolOptions::new(
                base.clone(),
                aw_tools_adapter::ToolMode::Trusted,
            );
            options.selected_tools = if mixed {
                vec!["read".into(), "bash".into(), "write".into()]
            } else {
                vec!["bash".into()]
            };
            options.bash = None;
            let build_process = |options: &aw_tools_adapter::LocalToolOptions| {
                let builder = Agent::builder_from_selection(
                    selection.clone(),
                    AgentOptions::new("fixture", "model"),
                );
                host.build_execution_with_process(
                    &store,
                    owner.clone(),
                    execution.clone(),
                    builder,
                    options,
                    driver.clone(),
                )
            };
            assert!(build_process(&options).is_err());
            grant_rev = approval
                .publish_grant(&manager, grant_rev)
                .unwrap()
                .revision;
            options.local_process_containment = if strict {
                aw_tools_adapter::process::ContainmentRequirement::ClosedDescendants
            } else {
                aw_tools_adapter::process::ContainmentRequirement::BestAvailable
            };
            if mixed {
                let mut unsupported = options.clone();
                unsupported.selected_tools.push("batch".into());
                assert!(build_process(&unsupported).is_err());
                unsupported.selected_tools.pop();
                unsupported.selected_tools.push("pwsh".into());
                assert!(build_process(&unsupported).is_err());
            }
            let (mut agent, source, jobs) = build_process(&options).unwrap();
            if message_id == 6 {
                // Process-only activation must revalidate even a read-only
                // sibling; the approved parent and code checkout are unchanged.
                let moved = temp.0.join("original-docs");
                fs::rename(&docs, &moved).unwrap();
                let refused = store.activate_with_source(&source);
                fs::rename(&moved, &docs).unwrap();
                assert!(refused.is_err());
                assert!(!repo.join("process-created").exists());
            }
            let jobs_weak = Arc::downgrade(&jobs);
            assert_eq!(
                agent.registered_tool_names(),
                if mixed {
                    vec!["bash", "read", "write"]
                } else {
                    vec!["bash"]
                }
            );
            let request_id = match prompt {
                "reject uncontained Process" => "fixture:process-strict",
                "perform source Process" => "fixture:process",
                "interrupt-process-before-claim" => "fixture:process-no-start",
                "interrupt-process-before-release" => "fixture:process-unreleased",
                "interrupt-mixed-before-claim" => "fixture:mixed-no-start",
                _ => unreachable!(),
            };
            let (view, journal) = store.activate_with_source(&source).unwrap();
            let turn_id = view.history.next_turn_id;
            agent
                .load_history(view.history, Some(Arc::new(journal)))
                .unwrap();
            let actor = actor_owner::Service::attach_for_agent_with_source(
                store.clone(),
                &agent,
                source.clone(),
            )
            .unwrap();
            actor
                .enqueue_bound_text(
                    &agent,
                    request_id,
                    message_id,
                    aw_store::QueueTarget::Auto,
                    0,
                    prompt,
                )
                .unwrap();
            assert_eq!(
                actor
                    .admit_next_queued(&agent)
                    .unwrap()
                    .unwrap()
                    .request
                    .request_id,
                request_id
            );
            if prompt.starts_with("interrupt-process-") || mixed {
                let no_start = prompt == "interrupt-process-before-claim" || mixed;
                // The actual journal ACK precedes each event. In the
                // second case Process wait/reap and physical proof have
                // committed, but the post-journal release hook has not run.
                let task = tokio::spawn(async move {
                    actor
                        .run_once(&mut agent, |event| {
                            let record = match event {
                                aw_agent_core::AgentEvent::ToolStarted { record, .. }
                                    if no_start && (!mixed || record.call.name == "write") =>
                                {
                                    record
                                }
                                aw_agent_core::AgentEvent::ToolFinished { record, .. }
                                    if !no_start =>
                                {
                                    assert_eq!(record.status, aw_agent_core::ToolStatus::Succeeded);
                                    record
                                }
                                _ => return Ok(()),
                            };
                            assert_eq!(record.call.name, if mixed { "write" } else { "bash" });
                            panic!("fixture lost original Process Actor");
                        })
                        .await
                });
                let panic = task
                    .await
                    .expect_err("fixture must lose Process Actor")
                    .into_panic();
                assert_eq!(
                    panic.downcast_ref::<&str>(),
                    Some(&"fixture lost original Process Actor")
                );
                let mut expected = current.clone();
                expected.rev += u64::from(mixed);
                let before_restart = store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap();
                assert_eq!(before_restart.rev, expected.rev);
                assert_eq!(before_restart.sources, expected.sources);
                assert_eq!(
                    store
                        .actor_queue_fact(&owner, &session, request_id)
                        .unwrap()
                        .state,
                    aw_store::QueueState::Accepted
                );
                drop(source);
                drop(jobs);
                assert!(jobs_weak.upgrade().is_none());
                drop(host);
                drop(approval);
                drop(store);

                let target = || aw_host::source_process::SourceToolRecoveryTarget {
                    agent_ref: &reference,
                    turn_id,
                    call_id: "source-process-recovery",
                };
                let recorded =
                    |store: &SessionStore, actor: &PrincipalId, sandbox: &str, key: &DriverKey| {
                        store.sandbox_recover_recorded_process(
                            actor,
                            &reference,
                            turn_id,
                            target().call_id,
                            None,
                            sandbox,
                            key,
                        )
                    };
                let key = &driver.descriptor().driver;
                let selected = &sandbox.canonical_ref;
                // Recorded quiescence is not a substitute for a compatible
                // Git definition. Logical no-start needs no driver.
                let store = SessionStore::open(&state).unwrap();
                let store = if no_start {
                    store
                } else {
                    assert!(recorded(&store, &manager, selected, key).is_err());
                    drop(store);
                    reopen_with_hazard()
                };
                let interrupted = store
                    .read_agent_branch_view(&owner, &session, &branch)
                    .unwrap();
                assert!(interrupted.history.needs_reconciliation);
                let original = interrupted.history.turns.last().unwrap();
                assert_eq!(original.id, turn_id);
                assert_eq!(original.outcome, aw_agent_core::Outcome::Failed);
                assert_eq!(original.tool_records.len(), if mixed { 3 } else { 1 });
                assert_eq!(
                    original.tool_records.last().unwrap().status,
                    if no_start {
                        aw_agent_core::ToolStatus::Interrupted
                    } else {
                        aw_agent_core::ToolStatus::Succeeded
                    }
                );
                if mixed {
                    assert!(original.tool_records[..2]
                        .iter()
                        .all(|record| record.status == aw_agent_core::ToolStatus::Succeeded));
                }
                assert!(store
                    .reconcile_native_turn(&manager, &reference, turn_id)
                    .is_err());
                let unavailable = SandboxDriverRegistry::new();
                if mixed {
                    assert_eq!(
                        fs::read(repo.join("mixed-process-created")).unwrap(),
                        b"mixed-process"
                    );
                    assert!(!repo.join("mixed-not-started").exists());
                    assert_eq!(
                        store
                            .sandbox_recover_tool_source_effect(
                                &manager,
                                &reference,
                                turn_id,
                                "mixed-read",
                                |_| panic!("released read must not inspect")
                            )
                            .unwrap(),
                        aw_store::SandboxEffectOutcome::Settled
                    );
                    assert_eq!(
                        aw_host::source_process::recover_source_process(
                            &store,
                            &manager,
                            aw_host::source_process::SourceToolRecoveryTarget {
                                agent_ref: &reference,
                                turn_id,
                                call_id: "mixed-process",
                            },
                            &sandbox.canonical_ref,
                            &unavailable,
                            &driver,
                            |_, _| -> Result<()> { panic!("released Process must not inspect") }
                        )
                        .unwrap(),
                        aw_store::SandboxEffectOutcome::Settled
                    );
                    assert!(store
                        .sandbox_recover_tool_source_effect(
                            &manager,
                            &reference,
                            turn_id,
                            "mixed-unclaimed",
                            |_| panic!("no-start write must not inspect")
                        )
                        .is_err());
                } else if no_start {
                    assert!(!repo.join("process-recovery").exists());
                    assert!(aw_host::source_process::recover_source_process(
                        &store,
                        &manager,
                        target(),
                        &sandbox.canonical_ref,
                        &unavailable,
                        &driver,
                        |_, _| -> Result<()> {
                            panic!("unclaimed Process has no physical custody")
                        },
                    )
                    .is_err());
                } else {
                    assert_eq!(
                        fs::read(repo.join("process-recovery")).unwrap(),
                        b"recovered-process"
                    );
                    // Selection and authority precede both release and replay.
                    let other = DriverKey::builtin("other").unwrap();
                    assert!(recorded(&store, &manager, selected, &other).is_err());
                    assert!(recorded(&store, &manager, &parent_ref, key).is_err());
                    assert!(recorded(&store, &outsider, selected, key).is_err());
                    // The Run stays held until per-effect release.
                    assert!(store
                        .reconcile_source_turn(&manager, &reference, turn_id)
                        .is_err());
                    assert_eq!(
                        store
                            .actor_queue_fact(&owner, &session, request_id)
                            .unwrap()
                            .state,
                        aw_store::QueueState::Accepted
                    );
                    assert_eq!(
                        store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap(),
                        current
                    );
                    assert_eq!(
                        recorded(&store, &manager, selected, key).unwrap(),
                        aw_store::SandboxEffectOutcome::Settled
                    );
                    assert!(recorded(&store, &outsider, selected, key).is_err());
                    assert_eq!(
                        store
                            .actor_queue_fact(&owner, &session, request_id)
                            .unwrap()
                            .state,
                        aw_store::QueueState::Accepted
                    );
                }
                let result = store
                    .reconcile_source_turn(&manager, &reference, turn_id)
                    .unwrap();
                assert_eq!(
                    result.source_effects,
                    if mixed { 2 } else { usize::from(!no_start) }
                );
                assert_eq!(result.unclaimed_no_start, usize::from(no_start));
                assert!(result.hazard_cleared && result.changed);
                assert_eq!(result.input, aw_store::InputAdmissionState::Inspected);
                assert_eq!(result.queue, Some(aw_store::QueueState::Inspected));
                let store = offline_owner(store, turn_id);
                let replay = store
                    .reconcile_source_turn(&manager, &reference, turn_id)
                    .unwrap();
                assert_eq!(replay.source_effects, result.source_effects);
                assert_eq!(replay.unclaimed_no_start, result.unclaimed_no_start);
                assert!(!replay.hazard_cleared && !replay.changed);
                let after = store
                    .read_agent_branch_view(&owner, &session, &branch)
                    .unwrap();
                assert_eq!(json!(after.history.turns.last().unwrap()), json!(original));
                assert!(!after.history.needs_reconciliation);
                assert_eq!(
                    store
                        .actor_queue_fact(&owner, &session, "fixture:next")
                        .unwrap()
                        .state,
                    aw_store::QueueState::Pending
                );
                assert_eq!(
                    store
                        .sandbox_get(&manager, &sandbox.canonical_ref)
                        .unwrap()
                        .rev,
                    current.rev + u64::from(!no_start || mixed)
                );
                assert_eq!(fs::read(repo.join(".git/index")).unwrap(), index);
                continue;
            }
            let turn = actor
                .run_once(&mut agent, |_| Ok(()))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(turn.id, turn_id);
            assert_eq!(turn.outcome, aw_agent_core::Outcome::Completed, "{turn:?}");
            assert_eq!(turn.tool_records.len(), 1);
            assert_eq!(
                turn.tool_records[0].status,
                if strict {
                    aw_agent_core::ToolStatus::Failed
                } else {
                    aw_agent_core::ToolStatus::Succeeded
                }
            );
            if strict {
                assert!(!repo.join("process-created").exists());
            } else {
                assert_eq!(
                    fs::read(repo.join("process-created")).unwrap(),
                    b"process-owned"
                );
            }
            assert_eq!(fs::read(repo.join(".git/index")).unwrap(), index);
            assert_eq!(
                store
                    .sandbox_get(&manager, &sandbox.canonical_ref)
                    .unwrap()
                    .rev,
                current.rev + u64::from(!strict)
            );
            assert_eq!(
                store
                    .actor_queue_fact(&owner, &session, request_id)
                    .unwrap()
                    .state,
                aw_store::QueueState::Settled,
            );
            assert_eq!(
                store
                    .actor_queue_fact(&owner, &session, "fixture:next")
                    .unwrap()
                    .state,
                aw_store::QueueState::Pending
            );
            // The original journal, not the Job result alone, authorizes
            // the physical release; exact terminal replay needs no proof.
            assert_eq!(
                store
                    .sandbox_recover_tool_source_effect(
                        &manager,
                        &reference,
                        turn_id,
                        "source-process-fixture",
                        |_| panic!("released original Process must not inspect")
                    )
                    .unwrap(),
                if strict {
                    aw_store::SandboxEffectOutcome::NotStarted
                } else {
                    aw_store::SandboxEffectOutcome::Settled
                },
            );
            drop(actor);
            drop(agent);
            drop(source);
            drop(jobs);
            assert!(
                jobs_weak.upgrade().is_none(),
                "source Job runtime retained its owner"
            );
            drop(host);
            drop(approval);
            drop(store);
        }
        assert_eq!(calls.load(Ordering::SeqCst), 14);
        for (message_id, prompt, path) in [
            (10, "interrupt-graph-before-claim", "graph-not-started"),
            (11, "interrupt-graph-after-settlement", "graph-created"),
            (12, "interrupt-graph-lost-node", "graph-unreleased"),
            (13, "interrupt-graph-needs-inspection", "graph-inspected"),
        ] {
            let no_start = message_id == 10;
            let lost_node = message_id == 12;
            let needs_inspection = message_id == 13;
            let unresolved = lost_node || needs_inspection;
            let stage_name = ".aw-stage-graph-recovery-fixture.tmp";
            let stage = repo.join(stage_name);
            let lookalike = repo.join(".aw-stage-graph-unowned-fixture.tmp");
            let checkout_identity = locations[0].repository_identity;
            if needs_inspection {
                // Fault fixture at the real durable Stage boundary, exactly
                // as in the executable native recovery test. The later
                // original Graph write cannot assert quiescence while this
                // original artifact namespace has unresolved custody.
                let object_identity = |path: &Path| {
                    let meta = fs::symlink_metadata(path).unwrap();
                    ObjectIdentity {
                        volume: meta.dev(),
                        object: meta.ino(),
                    }
                };
                let artifacts =
                    aw_tools_adapter::native_filesystem::reopen_source_artifacts(&repo, &approvals)
                        .unwrap();
                let mut reservation = artifacts
                    .reserve_name(
                        Kind::Stage,
                        String::new(),
                        object_identity(&repo),
                        stage_name.into(),
                    )
                    .unwrap();
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&stage)
                    .unwrap();
                let lease = reservation.finalize(object_identity(&stage)).unwrap();
                file.write_all(b"original Graph artifact").unwrap();
                file.sync_all().unwrap();
                drop(lease);
                fs::write(&lookalike, b"unowned").unwrap();
            }
            let store =
                SessionStore::open_with_sources(&state, registry.clone(), Default::default())
                    .unwrap();
            let before = store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap();
            drop(refresh(&store));
            let resolver = GitNativeSourceResolver::new(store.clone(), handle.clone()).unwrap();
            let approval = resolver
                .provision_configured_approval(&manager, &approvals)
                .unwrap();
            drop(resolver);
            let drivers = SandboxDriverRegistry::new();
            let native = drivers
                .register(
                    DriverKey::builtin("native-filesystem").unwrap(),
                    NativeFilesystemDriver,
                )
                .unwrap();
            let host = GitNativeSourceHost::new(
                approval.clone(),
                handle.clone(),
                drivers.clone(),
                native.clone(),
            )
            .unwrap();
            let mut options = tools.clone();
            options.selected_tools.push("batch".into());
            let builder = || {
                Agent::builder_from_selection(
                    selection.clone(),
                    AgentOptions::new("fixture", "model"),
                )
            };
            assert!(host
                .build_execution_with_graph(
                    &store,
                    owner.clone(),
                    execution.clone(),
                    builder(),
                    &options
                )
                .is_err());
            grant_rev = approval
                .publish_grant(&manager, grant_rev)
                .unwrap()
                .revision;
            let (mut agent, source, jobs) = if lost_node {
                let builder = builder();
                let route_host = host.clone();
                let route = Arc::new(
                    aw_host::source_filesystem::SourceFilesystemRoute::new(
                        store.clone(),
                        execution.clone(),
                        drivers.clone(),
                        native,
                        builder.tool_binding_authority(),
                        options.limits,
                        move |ctx, tool| route_host.resolve(ctx, tool),
                    )
                    .unwrap(),
                );
                let configured = aw_tools_adapter::configure_source_graph(
                    builder,
                    owner.clone(),
                    &options,
                    Arc::new(LostNodeSettlement(route.clone())),
                )
                .unwrap();
                let jobs = configured.job_runtime.unwrap();
                let mut agent = configured.builder.shared_hook(route).build().unwrap();
                agent.bind_execution_owner(execution.clone()).unwrap();
                let independent = approval.clone();
                let source = aw_store::SandboxExecution::from_trusted_host(
                    &store,
                    owner.clone(),
                    execution.clone(),
                    base.clone(),
                    &agent.tool_binding_authority(),
                    move || independent.read(),
                )
                .unwrap();
                (agent, source, jobs)
            } else {
                host.build_execution_with_graph(
                    &store,
                    owner.clone(),
                    execution.clone(),
                    builder(),
                    &options,
                )
                .unwrap()
            };
            let jobs_weak = Arc::downgrade(&jobs);
            assert_eq!(agent.registered_tool_names(), ["batch", "read", "write"]);
            let (view, journal) = store.activate_with_source(&source).unwrap();
            let turn_id = view.history.next_turn_id;
            agent
                .load_history(view.history, Some(Arc::new(journal)))
                .unwrap();
            let actor = actor_owner::Service::attach_for_agent_with_source(
                store.clone(),
                &agent,
                source.clone(),
            )
            .unwrap();
            let request_id = format!("fixture:graph-{message_id}");
            actor
                .enqueue_bound_text(
                    &agent,
                    &request_id,
                    message_id,
                    aw_store::QueueTarget::Auto,
                    0,
                    prompt,
                )
                .unwrap();
            assert_eq!(
                actor
                    .admit_next_queued(&agent)
                    .unwrap()
                    .unwrap()
                    .request
                    .request_id,
                request_id
            );
            let task = tokio::spawn(async move {
                actor
                    .run_once(&mut agent, |event| {
                        let record = match event {
                            aw_agent_core::AgentEvent::ToolStarted { record, .. } if no_start => {
                                record
                            }
                            aw_agent_core::AgentEvent::ToolFinished { record, .. } if !no_start => {
                                assert_eq!(
                                    record.status,
                                    if unresolved {
                                        aw_agent_core::ToolStatus::Interrupted
                                    } else {
                                        aw_agent_core::ToolStatus::Succeeded
                                    }
                                );
                                if !unresolved {
                                    let output = record.output.as_ref().unwrap();
                                    assert!(output.content.contains("fixture data"), "{output:?}");
                                    assert!(output.content.contains("graph node"), "{output:?}");
                                }
                                record
                            }
                            _ => return Ok(()),
                        };
                        assert_eq!(record.call.name, "batch");
                        panic!("fixture lost original Graph Actor");
                    })
                    .await
            });
            let panic = task
                .await
                .expect_err("fixture must lose original Graph Actor")
                .into_panic();
            assert_eq!(
                panic.downcast_ref::<&str>(),
                Some(&"fixture lost original Graph Actor")
            );
            let after = store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap();
            assert_eq!(after.rev, before.rev + u64::from(!no_start && !unresolved));
            assert_eq!(after.sources, before.sources);
            if no_start {
                assert!(!repo.join(path).exists());
            } else {
                assert_eq!(fs::read(repo.join(path)).unwrap(), b"graph node");
            }
            assert!(!repo.join("graph-skipped").exists());
            assert_eq!(
                store
                    .actor_queue_fact(&owner, &session, &request_id)
                    .unwrap()
                    .state,
                aw_store::QueueState::Accepted
            );
            drop(source);
            drop(jobs);
            assert!(jobs_weak.upgrade().is_none());
            drop(host);
            drop(drivers);
            drop(approval);
            drop(store);
            let store = if unresolved {
                reopen_with_hazard()
            } else {
                SessionStore::open(&state).unwrap()
            };
            let view = store
                .read_agent_branch_view(&owner, &session, &branch)
                .unwrap();
            assert!(view.history.needs_reconciliation);
            let original = view.history.turns.last().unwrap();
            assert_eq!(original.id, turn_id);
            assert_eq!(original.outcome, aw_agent_core::Outcome::Failed);
            assert_eq!(original.tool_records.len(), 1);
            if unresolved {
                assert!(store
                    .reconcile_native_turn(&manager, &reference, turn_id)
                    .is_err());
            }
            assert!(store
                .sandbox_recover_tool_source_effect(
                    &manager,
                    &reference,
                    turn_id,
                    "source-graph-fixture",
                    |_| panic!("Graph constructor is not node custody")
                )
                .is_err());
            let recover = |coordinate| {
                store.sandbox_recover_recorded_graph_node(
                    &manager,
                    &reference,
                    turn_id,
                    "source-graph-fixture",
                    coordinate,
                )
            };
            assert!(recover(4).is_err());
            assert!(recover(5).is_err());
            if no_start {
                assert!(recover(1).is_err());
            } else {
                assert_eq!(recover(1).unwrap(), aw_store::SandboxEffectOutcome::Settled);
                if unresolved {
                    assert!(store
                        .reconcile_source_turn(&manager, &reference, turn_id)
                        .is_err());
                    assert_eq!(
                        store
                            .actor_queue_fact(&owner, &session, &request_id)
                            .unwrap()
                            .state,
                        aw_store::QueueState::Accepted
                    );
                    assert!(recover(3).is_err());
                } else {
                    assert_eq!(recover(3).unwrap(), aw_store::SandboxEffectOutcome::Settled);
                }
                if needs_inspection {
                    use aw_host::source_git::NativeSourceRecoveryTarget;
                    let target = || NativeSourceRecoveryTarget {
                        agent_ref: &reference,
                        turn_id,
                        call_id: "source-graph-fixture",
                    };
                    let native_key = DriverKey::builtin("native-filesystem").unwrap();
                    let source = aw_agent_core::ToolSource::trusted_host();
                    let selector = |effects| aw_store::SandboxToolRecoverySelection {
                        driver: &native_key,
                        sandbox_ref: Some(&sandbox.canonical_ref),
                        effects,
                        source: &source,
                        execution_site: Some("local"),
                    };
                    // Reject a mismatched effect even on an already released
                    // sibling. An exact coordinate is not a capability.
                    assert!(store
                        .sandbox_recover_graph_node_exact(
                            &manager,
                            &reference,
                            turn_id,
                            "source-graph-fixture",
                            1,
                            selector(&[aw_agent_core::ToolEffect::Write]),
                            |_| panic!("wrong effect must refuse before release replay"),
                        )
                        .is_err());
                    assert!(stage.is_file());
                    assert!(recover(2).is_err(), "absence of proof cannot settle node");
                    // A claimed effect's fresh physical recovery cannot
                    // invent a pre-launch outcome.
                    assert!(store
                        .sandbox_recover_graph_node_exact(
                            &manager,
                            &reference,
                            turn_id,
                            "source-graph-fixture",
                            2,
                            selector(&[aw_agent_core::ToolEffect::Write]),
                            |_| Ok(aw_store::SandboxEffectOutcome::NotStarted),
                        )
                        .is_err());
                    let inspect = |identity| {
                        GitNativeSourceResolver::recover_configured_graph_node(
                            &store,
                            &manager,
                            target(),
                            2,
                            &sandbox.canonical_ref,
                            |recovery| {
                                let node = recovery.node.as_ref().expect("original Graph node");
                                assert_eq!(node.binding.coordinate, 2);
                                assert_eq!(node.tool.name(), "write");
                                assert_eq!(
                                    node.arguments,
                                    json!({"path":format!("code/{path}"),"content":"graph node"})
                                );
                                assert_eq!(recovery.original.call.name, "batch");
                                assert_eq!(
                                    recovery.original.effect,
                                    aw_agent_core::ToolEffect::Control
                                );
                                assert_eq!(
                                    recovery.terminal.status,
                                    aw_agent_core::ToolStatus::Interrupted
                                );
                                assert_eq!(recovery.effect(), aw_agent_core::ToolEffect::Write);
                                assert_eq!(recovery.sources.len(), 2);
                                for (source, original) in
                                    recovery.sources.iter().zip(&before.sources)
                                {
                                    assert_eq!(source.binding.binding_rev, original.binding_rev);
                                    assert_eq!(source.binding.binding.name, original.name);
                                    assert_eq!(source.binding.binding.driver, original.driver);
                                }
                                assert_eq!(recovery.sources[0].access, SourceAccess::ReadWrite);
                                assert_eq!(recovery.sources[1].access, SourceAccess::ReadOnly);
                                let mut fence = recovery_fence()?;
                                fence.locations[0].repository_identity = identity;
                                Ok((fence, approvals.clone()))
                            },
                        )
                    };
                    // Wrong independently approved checkout identity must
                    // leave the exact artifact and original source hazard.
                    assert!(inspect((0, 0)).is_err());
                    assert!(stage.is_file());
                    assert_eq!(
                        store
                            .sandbox_get(&manager, &sandbox.canonical_ref)
                            .unwrap()
                            .rev,
                        before.rev
                    );
                    assert!(store
                        .reconcile_source_turn(&manager, &reference, turn_id)
                        .is_err());
                    assert_eq!(
                        inspect(checkout_identity).unwrap(),
                        aw_store::SandboxEffectOutcome::Settled
                    );
                    assert!(!stage.exists());
                    assert_eq!(fs::read(&lookalike).unwrap(), b"unowned");
                    assert_eq!(fs::read(repo.join(path)).unwrap(), b"graph node");
                    // Existing release replay must not re-probe the driver
                    // or repeat physical cleanup.
                    assert_eq!(
                        GitNativeSourceResolver::recover_configured_graph_node::<RecoveryFence>(
                            &store,
                            &manager,
                            target(),
                            2,
                            &sandbox.canonical_ref,
                            |_| panic!("released Graph node must not inspect"),
                        )
                        .unwrap(),
                        aw_store::SandboxEffectOutcome::Settled
                    );
                } else {
                    assert_eq!(recover(2).unwrap(), aw_store::SandboxEffectOutcome::Settled);
                }
                assert_eq!(recover(2).unwrap(), aw_store::SandboxEffectOutcome::Settled);
            }
            let result = store
                .reconcile_native_turn(&manager, &reference, turn_id)
                .unwrap();
            let effects = if no_start {
                0
            } else if unresolved {
                2
            } else {
                3
            };
            assert_eq!(result.source_effects, effects);
            assert_eq!(result.unclaimed_no_start, 4 - effects);
            assert!(result.hazard_cleared && result.changed);
            assert_eq!(result.input, aw_store::InputAdmissionState::Inspected);
            assert_eq!(result.queue, Some(aw_store::QueueState::Inspected));
            let replay = store
                .reconcile_source_turn(&manager, &reference, turn_id)
                .unwrap();
            assert_eq!(replay.source_effects, effects);
            assert!(!replay.changed && !replay.hazard_cleared);
            let after = store
                .read_agent_branch_view(&owner, &session, &branch)
                .unwrap();
            assert_eq!(json!(after.history.turns.last().unwrap()), json!(original));
            assert!(!after.history.needs_reconciliation);
            assert_eq!(
                store
                    .actor_queue_fact(&owner, &session, "fixture:next")
                    .unwrap()
                    .state,
                aw_store::QueueState::Pending
            );
            assert_eq!(
                store
                    .sandbox_get(&manager, &sandbox.canonical_ref)
                    .unwrap()
                    .rev,
                before.rev + u64::from(!no_start)
            );
            assert_eq!(fs::read(repo.join(".git/index")).unwrap(), index);
        }
        assert_eq!(calls.load(Ordering::SeqCst), 18);
        for (message_id, prompt, path) in [
            (
                14,
                "interrupt-process-graph-success",
                "graph-process-created",
            ),
            (15, "interrupt-process-graph-strict", "graph-process-strict"),
            (
                16,
                "interrupt-process-graph-recovery",
                "graph-process-recovery",
            ),
            (
                17,
                "interrupt-process-graph-vault-stale",
                "graph-vault-created",
            ),
            (
                18,
                "interrupt-process-graph-vault-collision",
                "graph-vault-created",
            ),
            (
                19,
                "interrupt-process-graph-vault-success",
                "graph-vault-created",
            ),
            #[cfg(target_os = "linux")]
            (
                20,
                "interrupt-process-graph-vault-file-mismatch",
                "graph-vault-file-created",
            ),
            #[cfg(target_os = "linux")]
            (
                21,
                "interrupt-process-graph-vault-file-success",
                "graph-vault-file-created",
            ),
            #[cfg(target_os = "linux")]
            (
                22,
                "interrupt-process-graph-vault-socket-collision",
                "graph-vault-socket-created",
            ),
            #[cfg(target_os = "linux")]
            (
                23,
                "interrupt-process-graph-vault-socket-success",
                "graph-vault-socket-created",
            ),
            #[cfg(target_os = "linux")]
            (
                24,
                "interrupt-process-graph-vault-broker-success",
                "graph-vault-broker-created",
            ),
        ] {
            let strict = message_id == 15;
            let inspect = message_id == 16;
            let vault_case = message_id >= 17;
            let refused = strict || matches!(message_id, 17 | 18 | 20 | 22);
            let mixed = matches!(message_id, 14 | 19 | 21 | 23 | 24);
            use aw_agent_core::VaultProjection;
            let delivery = match message_id {
                20 | 21 => VaultProjection::File,
                22 | 23 => VaultProjection::Socket,
                24 => VaultProjection::Broker,
                _ => VaultProjection::Env,
            };
            let observed_terminal = Arc::new(AtomicBool::new(false));
            let bash = std::env::var_os("AW_BASH")
                .map(PathBuf::from)
                .or_else(|| option_env!("AW_DEFAULT_BASH").map(PathBuf::from))
                .expect("trusted fixture Bash");
            let store =
                SessionStore::open_with_sources(&state, registry.clone(), Default::default())
                    .unwrap();
            let before = store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap();
            let vault = if vault_case {
                let root = temp.0.join(format!("vault-provider-{message_id}"));
                aw_platform::ensure_private_dir(&root).unwrap();
                let provider_key = DriverKey::builtin("fixture-graph-signing").unwrap();
                let vault_registry = aw_agent_core::VaultProviderRegistry::new();
                let vault_handle = aw_store::SigningVaultProvider::new(
                    provider_key.clone(),
                    aw_store::LocalSecretStore::open(&root).unwrap(),
                )
                .unwrap()
                .register(&vault_registry)
                .unwrap();
                let provider = vault_registry.reader().unwrap().get(&vault_handle).unwrap();
                let target = aw_store::VaultGrantTarget {
                    agent_ref: reference.clone(),
                    actor: owner.clone(),
                    name: SourceName::new("signing").unwrap(),
                    entry: aw_agent_core::VaultEntryRef {
                        provider: provider_key,
                        entry: "fixture".into(),
                    },
                    projection: if message_id == 20 {
                        VaultProjection::Socket
                    } else {
                        delivery
                    },
                    scope: "fixture-graph-signing".into(),
                };
                provider
                    .provision(&store, &manager, target.clone(), &[71; 32])
                    .unwrap();
                let revision = store
                    .agent_vault_attach_signing(
                        &manager,
                        &reference,
                        &target.name,
                        store.agent_get(&manager, &reference).unwrap().rev,
                        &vault_registry.reader().unwrap(),
                        &vault_handle,
                        &target.entry.entry,
                    )
                    .unwrap();
                let proof = aw_store::SigningProcessProof {
                    name: target.name.clone(),
                    entry: target.entry.entry.clone(),
                    scope: target.scope.clone(),
                    grant_rev: revision,
                    challenge: b"reviewed fixture challenge".to_vec(),
                };
                assert!(aw_host::source_process::SigningProcessProjection::new(
                    aw_agent_core::VaultProviderRegistry::new(),
                    vault_handle.clone(),
                    proof.clone(),
                )
                .is_err());
                Some((vault_registry, vault_handle, provider, target, proof))
            } else {
                None
            };
            drop(refresh(&store));
            let resolver = GitNativeSourceResolver::new(store.clone(), handle.clone()).unwrap();
            let approval = resolver
                .provision_configured_approval(&manager, &approvals)
                .unwrap();
            drop(resolver);
            let drivers = SandboxDriverRegistry::new();
            let native = drivers
                .register(
                    DriverKey::builtin("native-filesystem").unwrap(),
                    NativeFilesystemDriver,
                )
                .unwrap();
            let driver_key = DriverKey::builtin("fixture-source-process").unwrap();
            let driver = drivers
                .register(
                    driver_key.clone(),
                    FixedProcessDriver {
                        approval: Some(approval.clone()),
                        bash: bash.clone(),
                        withheld_proof: inspect.then(|| observed_terminal.clone()),
                        signing_collision: matches!(message_id, 18 | 22),
                    },
                )
                .unwrap();
            let host =
                GitNativeSourceHost::new(approval.clone(), handle.clone(), drivers.clone(), native)
                    .unwrap();
            let mut options = tools.clone();
            options
                .selected_tools
                .extend(["batch".into(), "bash".into()]);
            options.mode = aw_tools_adapter::ToolMode::Trusted;
            options.bash = None;
            options.local_process_containment = if strict {
                aw_tools_adapter::process::ContainmentRequirement::ClosedDescendants
            } else {
                aw_tools_adapter::process::ContainmentRequirement::BestAvailable
            };
            let builder = || {
                Agent::builder_from_selection(
                    selection.clone(),
                    AgentOptions::new("fixture", "model"),
                )
            };
            let build_graph = |options: &aw_tools_adapter::LocalToolOptions| {
                if let Some((registry, handle, _, _, proof)) = &vault {
                    let projection =
                        aw_host::source_process::SigningProcessProjection::for_projection(
                            registry.clone(),
                            handle.clone(),
                            proof.clone(),
                            delivery,
                        )?;
                    return host.build_execution_with_signing_process(
                        &store,
                        owner.clone(),
                        execution.clone(),
                        builder(),
                        options,
                        aw_host::source_process::SigningSourceProcess {
                            driver: driver.clone(),
                            projection,
                        },
                    );
                }
                host.build_execution_with_process_graph(
                    &store,
                    owner.clone(),
                    execution.clone(),
                    builder(),
                    options,
                    driver.clone(),
                )
            };
            assert!(build_graph(&options).is_err());
            grant_rev = approval
                .publish_grant(&manager, grant_rev)
                .unwrap()
                .revision;
            let mut unsupported = options.clone();
            unsupported.selected_tools.push("pwsh".into());
            assert!(build_graph(&unsupported).is_err());
            unsupported.selected_tools.pop();
            unsupported.allow_wake = true;
            assert!(build_graph(&unsupported).is_err());
            let (mut agent, source, jobs) = build_graph(&options).unwrap();
            let jobs_weak = Arc::downgrade(&jobs);
            assert_eq!(
                agent.registered_tool_names(),
                ["bash", "batch", "read", "write"]
            );
            let (view, journal) = store.activate_with_source(&source).unwrap();
            if message_id == 17 {
                let (_, _, provider, target, _) = vault.as_ref().unwrap();
                // Rotate after the original route was installed and
                // activated, without reattaching the old Agent grant.
                provider
                    .provision(&store, &manager, target.clone(), &[72; 32])
                    .unwrap();
            }
            let turn_id = view.history.next_turn_id;
            agent
                .load_history(view.history, Some(Arc::new(journal)))
                .unwrap();
            let actor = actor_owner::Service::attach_for_agent_with_source(
                store.clone(),
                &agent,
                source.clone(),
            )
            .unwrap();
            let request_id = format!("fixture:process-graph-{message_id}");
            actor
                .enqueue_bound_text(
                    &agent,
                    &request_id,
                    message_id,
                    aw_store::QueueTarget::Auto,
                    0,
                    prompt,
                )
                .unwrap();
            assert_eq!(
                actor
                    .admit_next_queued(&agent)
                    .unwrap()
                    .unwrap()
                    .request
                    .request_id,
                request_id
            );
            let task = tokio::spawn(async move {
                actor
                    .run_once(&mut agent, |event| {
                        if let aw_agent_core::AgentEvent::ToolFinished { record, .. } = event {
                            if record.call.name == "batch" {
                                assert_eq!(
                                    record.status,
                                    if inspect {
                                        aw_agent_core::ToolStatus::Interrupted
                                    } else if refused {
                                        aw_agent_core::ToolStatus::Failed
                                    } else {
                                        aw_agent_core::ToolStatus::Succeeded
                                    }
                                );
                                if mixed {
                                    let output = record.output.as_ref().unwrap();
                                    assert!(
                                        output.content.contains(if vault_case {
                                            "graph-vault"
                                        } else {
                                            "graph-process"
                                        }),
                                        "{output:?}"
                                    );
                                    assert!(output.content.contains("exit=0"), "{output:?}");
                                    assert!(output.content.contains("stdout=12"), "{output:?}");
                                    assert!(output.content.contains("stderr=12"), "{output:?}");
                                    if vault_case {
                                        assert!(!output
                                            .content
                                            .contains("reviewed fixture challenge"));
                                        assert!(!output.content.contains("AW_VAULT_SIGNING_PROOF"));
                                        assert!(!output.content.contains("G".repeat(32).as_str()));
                                    }
                                }
                                panic!("fixture lost original Process Graph Actor");
                            }
                        }
                        Ok(())
                    })
                    .await
            });
            let panic = task
                .await
                .expect_err("fixture must lose original Process Graph Actor")
                .into_panic();
            assert_eq!(
                panic.downcast_ref::<&str>(),
                Some(&"fixture lost original Process Graph Actor")
            );
            assert_eq!(observed_terminal.load(Ordering::SeqCst), inspect);
            assert_eq!(
                store
                    .sandbox_get(&manager, &sandbox.canonical_ref)
                    .unwrap()
                    .rev,
                before.rev + if mixed { 2 } else { 0 }
            );
            if refused {
                assert!(!repo.join(path).exists());
            } else {
                assert_eq!(
                    fs::read(repo.join(path)).unwrap(),
                    if vault_case {
                        &b"graph-vault"[..]
                    } else if mixed {
                        &b"graph-process"[..]
                    } else {
                        &b"graph-recovered"[..]
                    }
                );
            }
            assert!(!repo.join("process-graph-skipped").exists());
            if vault_case {
                let direct = repo.join(match delivery {
                    VaultProjection::File => "graph-vault-file-direct",
                    VaultProjection::Socket => "graph-vault-socket-direct",
                    VaultProjection::Broker => "graph-vault-broker-direct",
                    _ => "graph-vault-direct",
                });
                if mixed {
                    assert_eq!(fs::read(direct).unwrap(), b"vault-direct");
                } else {
                    assert!(!direct.exists());
                }
            }
            drop(source);
            drop(jobs);
            assert!(jobs_weak.upgrade().is_none());
            drop(host);
            drop(drivers);
            drop(approval);
            drop(store);
            let store = if inspect {
                SessionStore::open_with_sources(&state, registry.clone(), Default::default())
                    .unwrap()
            } else {
                SessionStore::open(&state).unwrap()
            };
            let original = store
                .read_agent_branch_view(&owner, &session, &branch)
                .unwrap()
                .history
                .turns
                .last()
                .unwrap()
                .clone();
            assert_eq!(original.id, turn_id);
            assert_eq!(original.outcome, aw_agent_core::Outcome::Failed);
            assert_eq!(original.tool_records.len(), if mixed { 2 } else { 1 });
            let target = || aw_host::source_process::SourceToolRecoveryTarget {
                agent_ref: &reference,
                turn_id,
                call_id: "source-process-graph",
            };
            let recover = |coordinate| {
                store.sandbox_recover_recorded_graph_node(
                    &manager,
                    &reference,
                    turn_id,
                    "source-process-graph",
                    coordinate,
                )
            };
            assert!(store
                .reconcile_native_turn(&manager, &reference, turn_id)
                .is_err());
            assert_eq!(recover(1).unwrap(), aw_store::SandboxEffectOutcome::Settled);
            assert!(recover(4).is_err());
            let unavailable = SandboxDriverRegistry::new();
            assert!(aw_host::source_process::recover_source_process_graph_node(
                &store,
                &manager,
                aw_host::source_process::SourceGraphNodeRecoveryTarget {
                    constructor: target(),
                    coordinate: 1
                },
                &sandbox.canonical_ref,
                &unavailable,
                &driver,
                |_, _| -> Result<()> { panic!("Process recovery cannot inspect native sibling") },
            )
            .is_err());
            let recorded_process = |coordinate| {
                store.sandbox_recover_recorded_process(
                    &manager,
                    &reference,
                    turn_id,
                    target().call_id,
                    Some(coordinate),
                    &sandbox.canonical_ref,
                    &driver.descriptor().driver,
                )
            };
            if inspect {
                assert!(recorded_process(1).is_err());
                assert!(matches!(
                    recorded_process(2),
                    Err(Error::Conflict(
                        "original source effect requires independent physical recovery"
                    ))
                ));
                assert!(recover(2).is_err());
                assert!(store
                    .reconcile_source_turn(&manager, &reference, turn_id)
                    .is_err());
                assert!(aw_host::source_process::recover_source_process_graph_node(
                    &store,
                    &manager,
                    aw_host::source_process::SourceGraphNodeRecoveryTarget {
                        constructor: target(),
                        coordinate: 2
                    },
                    &sandbox.canonical_ref,
                    &unavailable,
                    &driver,
                    |_, _| -> Result<()> { panic!("missing registered driver") },
                )
                .is_err());
                // No new execution approval. Only this fixed, already reaped
                // builtin has independent proof of no other writers or descendants.
                let drivers = SandboxDriverRegistry::new();
                let recovery_driver = drivers
                    .register(
                        driver_key,
                        FixedProcessDriver {
                            approval: None,
                            bash,
                            withheld_proof: None,
                            signing_collision: false,
                        },
                    )
                    .unwrap();
                let inspect_process = |fence| {
                    aw_host::source_process::recover_source_process_graph_node(
                        &store,
                        &manager,
                        aw_host::source_process::SourceGraphNodeRecoveryTarget {
                            constructor: target(),
                            coordinate: 2,
                        },
                        &sandbox.canonical_ref,
                        &drivers,
                        &recovery_driver,
                        |implementation, recovery| {
                            assert!(observed_terminal.load(Ordering::SeqCst));
                            let node = recovery.node.as_ref().unwrap();
                            assert_eq!(node.binding.coordinate, 2);
                            assert_eq!(node.tool.operation(), aw_tools::OperationId::Bash);
                            assert_eq!(node.arguments, json!({"command":GRAPH_RECOVERY_COMMAND}));
                            assert_eq!(recovery.original.call.name, "batch");
                            assert_eq!(
                                recovery.terminal.status,
                                aw_agent_core::ToolStatus::Interrupted
                            );
                            assert_eq!(recovery.sources.len(), 2);
                            assert_eq!(recovery.sources[0].access, SourceAccess::ReadWrite);
                            assert_eq!(recovery.sources[1].access, SourceAccess::ReadOnly);
                            GitNativeSourceResolver::new(store.clone(), handle.clone())?
                                .pin_process_recovery(&manager, recovery, implementation, fence)
                        },
                    )
                };
                let mut partial = recovery_fence().unwrap();
                partial.locations.pop();
                assert!(inspect_process(partial).is_err());
                let mut changed = recovery_fence().unwrap();
                changed.locations[1].repository_identity = locations[0].repository_identity;
                assert!(inspect_process(changed).is_err());
                let docs_only = aw_store::SourceMutationSet::from_bindings(&bindings[1..]).unwrap();
                assert!(store
                    .acquire_source_mutation_barrier(&docs_only, "fixture:docs-held")
                    .is_err());
                assert!(store
                    .reconcile_source_turn(&manager, &reference, turn_id)
                    .is_err());
                assert_eq!(
                    inspect_process(recovery_fence().unwrap()).unwrap(),
                    aw_store::SandboxEffectOutcome::Settled
                );
                store
                    .acquire_source_mutation_barrier(&docs_only, "fixture:docs-free")
                    .unwrap()
                    .settle(aw_store::SourceMutationOutcome::Settled)
                    .unwrap();
            }
            let expected = if refused {
                aw_store::SandboxEffectOutcome::NotStarted
            } else {
                aw_store::SandboxEffectOutcome::Settled
            };
            assert_eq!(
                aw_host::source_process::recover_source_process_graph_node(
                    &store,
                    &manager,
                    aw_host::source_process::SourceGraphNodeRecoveryTarget {
                        constructor: target(),
                        coordinate: 2
                    },
                    &sandbox.canonical_ref,
                    &unavailable,
                    &driver,
                    |_, _| -> Result<()> { panic!("released Process node must not inspect") },
                )
                .unwrap(),
                expected
            );
            assert_eq!(recorded_process(2).unwrap(), expected);
            if mixed {
                assert_eq!(recover(3).unwrap(), aw_store::SandboxEffectOutcome::Settled);
                assert_eq!(
                    store
                        .sandbox_recover_tool_source_effect(
                            &manager,
                            &reference,
                            turn_id,
                            "graph-direct-process",
                            |_| panic!("released direct Process must not inspect")
                        )
                        .unwrap(),
                    aw_store::SandboxEffectOutcome::Settled
                );
            } else {
                assert!(recover(3).is_err());
            }
            // Reopen after physical recovery or a claimed no-spawn.
            let store = if inspect || strict {
                offline_owner(store, turn_id)
            } else {
                store
            };
            let result = store
                .reconcile_source_turn(&manager, &reference, turn_id)
                .unwrap();
            assert_eq!(result.source_effects, if mixed { 4 } else { 2 });
            assert_eq!(result.unclaimed_no_start, if mixed { 1 } else { 2 });
            assert!(result.hazard_cleared && result.changed);
            assert_eq!(result.queue, Some(aw_store::QueueState::Inspected));
            let replay = store
                .reconcile_source_turn(&manager, &reference, turn_id)
                .unwrap();
            assert!(!replay.changed && !replay.hazard_cleared);
            let after = store
                .read_agent_branch_view(&owner, &session, &branch)
                .unwrap();
            assert_eq!(json!(after.history.turns.last().unwrap()), json!(original));
            assert!(!after.history.needs_reconciliation);
            assert_eq!(
                store
                    .actor_queue_fact(&owner, &session, "fixture:next")
                    .unwrap()
                    .state,
                aw_store::QueueState::Pending
            );
            assert_eq!(
                store
                    .sandbox_get(&manager, &sandbox.canonical_ref)
                    .unwrap()
                    .rev,
                before.rev
                    + if mixed {
                        2
                    } else if inspect {
                        1
                    } else {
                        0
                    }
            );
            assert_eq!(fs::read(repo.join(".git/index")).unwrap(), index);
        }
        let descriptor_calls = if cfg!(target_os = "linux") { 8 } else { 0 };
        let descriptor_turns = if cfg!(target_os = "linux") { 5 } else { 0 };
        assert_eq!(calls.load(Ordering::SeqCst), 26 + descriptor_calls);
        let store = SessionStore::open_with_sources(&state, registry, Default::default()).unwrap();
        let host = refresh(&store);
        assert!(build(&store, &host).is_err());
        host.publish_grant(&manager, grant_rev).unwrap();
        let router = Arc::new(agent_jobs::Router::new(store.clone(), owner.clone(), 8).unwrap());
        let activation = HostAgentActivation::new(
            store.clone(),
            owner.clone(),
            selection.clone(),
            AgentOptions::new("fixture", "model"),
            tools.clone(),
            router,
        )
        .unwrap()
        .with_git_native_source_host(host);
        let activated = activation.activate(&reference).unwrap().unwrap();
        tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                if store
                    .read_agent_branch_view(&owner, &session, &branch)
                    .is_ok_and(|v| {
                        v.history.turns.len() == 19 + descriptor_turns
                            && v.history.turns[18 + descriptor_turns].outcome
                                == aw_agent_core::Outcome::Completed
                    })
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("original queued source input did not settle");
        assert_eq!(calls.load(Ordering::SeqCst), 29 + descriptor_calls);
        assert_eq!(fs::read(repo.join(".git/index")).unwrap(), index);
        assert_eq!(fs::read(docs.join(".git/index")).unwrap(), docs_index);
        assert_eq!(fs::read(docs.join("tracked")).unwrap(), b"fixture data\n");
        assert_eq!(fs::read(base.join("tracked")).unwrap(), b"parent sentinel");
        activated.close().unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if store.agent_get(&manager, &reference).unwrap().lifecycle
                    == AgentLifecycle::Closed
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn root_close_composes_turn_finite_work_and_terminal_store_once() {
        use aw_agent_core::{
            hooks::{Context as RuntimeHookContext, Registration, RuntimeHook},
            runtime::{
                Delivery, HookCustody, HostRuntime, SessionBinding as RuntimeSessionBinding,
            },
        };
        use aw_agent_kernel::{
            actor::{ActorState, RuntimeKey},
            capability::Effect,
            envelope::{Access, Budget, EnvelopeSpec, Network},
            hook_contract::{Capability, HookFlow, HookOutcome},
            message::{ActorMessage, Class, ContentType, Kind, TurnTarget},
        };
        use std::{num::NonZeroU64, time::Duration};

        struct DeferredInput;
        impl RuntimeHook for DeferredInput {
            fn handle(
                &self,
                context: RuntimeHookContext,
                _: &ActorMessage,
            ) -> HookOutcome<ActorMessage> {
                Ok(HookFlow::Defer(context.continuation))
            }
        }

        let actor = PrincipalId::new("local").unwrap();
        let store = SessionStore::in_memory().unwrap();
        let root = std::env::temp_dir();
        let (session, branch) = store
            .create(
                &actor,
                "root close",
                StoredSessionBinding {
                    working_directory: root.clone(),
                    tool_root: root.clone(),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();

        let entered = Arc::new(tokio::sync::Notify::new());
        let builder = Agent::builder().model(
            Arc::new(BlockingProvider {
                entered: entered.clone(),
            }),
            AgentOptions::new("fixture", "model"),
        );
        let mut tools = aw_tools_adapter::LocalToolOptions::new(
            PathBuf::from(&root),
            aw_tools_adapter::ToolMode::ReadOnly,
        );
        tools.selected_tools = vec!["read".into(), "batch".into()];
        let configured =
            aw_tools_adapter::configure_with_runtime(builder, actor.clone(), &tools).unwrap();
        let jobs = configured.job_runtime.clone().unwrap();
        let mut agent = configured.builder.build().unwrap();
        let (view, journal) = store.activate(&actor, &session.id, &branch.id).unwrap();
        agent
            .load_history(view.history, Some(Arc::new(journal)))
            .unwrap();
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
        agent
            .bind_execution_owner(
                AgentExecutionBinding::from_trusted_host(
                    canonical.clone(),
                    binding.session_id,
                    binding.branch_id,
                )
                .unwrap(),
            )
            .unwrap();

        // Retain the real Runtime handle so only its authenticated original
        // owner can later dispose of the parked shared-message continuation.
        let epoch = NonZeroU64::new(
            store
                .workspace_writer(&actor, None, &session.workspace_id)
                .unwrap()
                .writer_epoch,
        )
        .unwrap();
        let grants = agent.requested_tool_envelope_grants().unwrap();
        let access = if grants
            .iter()
            .any(|grant| matches!(grant.effect, Effect::Write | Effect::Unknown))
        {
            Access::ReadWrite
        } else {
            Access::ReadOnly
        };
        let process = grants
            .iter()
            .any(|grant| matches!(grant.effect, Effect::Process | Effect::Unknown));
        let site = agent.tool_execution_site().to_owned();
        let mut runtime = HostRuntime::new(
            actor.clone(),
            site.clone(),
            RuntimeKey {
                id: NonZeroU64::new(9).unwrap(),
                generation: NonZeroU64::new(1).unwrap(),
            },
            64,
            32,
        )
        .unwrap();
        let actor_key = runtime
            .bind_agent(
                &actor,
                RuntimeSessionBinding::from_trusted_host(&session.id, Some(epoch)).unwrap(),
                None,
                EnvelopeSpec {
                    actor: actor.as_str().to_owned(),
                    site,
                    revision: 1,
                    access,
                    network: Network::Deny,
                    process,
                    tty: false,
                    microphone: false,
                    speaker: false,
                    budget: Budget {
                        max_model_rounds: 32,
                        max_tool_calls: 128,
                        max_children: 64,
                        max_depth: 8,
                        max_output_bytes: agent.options().max_output_bytes.min(1024 * 1024),
                    },
                    grants,
                },
                "agent-session",
            )
            .unwrap();
        runtime
            .record_state(&actor, actor_key, Some(epoch), ActorState::Running)
            .unwrap();
        let runtime = Arc::new(Mutex::new(runtime));
        let owner = actor_owner::Service::new(
            store.clone(),
            runtime.clone(),
            actor.clone(),
            actor_key,
            epoch,
            session.id.clone(),
            branch.id.clone(),
        )
        .unwrap();
        owner.verify_rpc_agent(&agent).unwrap();
        let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
        router
            .register_live_owner(&canonical, owner.clone(), agent.tool_binding_authority())
            .unwrap();
        let root_close = Arc::new(
            RootAgentClose::new(
                store.clone(),
                actor.clone(),
                canonical.clone(),
                owner.clone(),
                Some(jobs),
                router.clone(),
            )
            .unwrap(),
        );
        let close =
            HostAgentClose::new(store.clone(), actor.clone(), root_close, router.clone()).unwrap();
        let service = aw_host::Service::from_store(store.clone());
        let project = canonical.rsplit_once("/a:").unwrap().0;
        let context = aw_host::CallContext::from_trusted_host(&actor, &canonical, project).unwrap();
        let agents = service.agents();

        owner.submit_bound_text(&agent, "close me").unwrap();
        let run_owner = owner.clone();
        let task = tokio::spawn(async move {
            run_owner
                .run_once(&mut agent, |_| Ok(()))
                .await
                .unwrap()
                .unwrap()
        });
        tokio::time::timeout(Duration::from_secs(3), entered.notified())
            .await
            .expect("provider must enter before root close");
        assert_eq!(owner.hook_custody().unwrap(), HookCustody::default());
        assert!(
            tokio::time::timeout(Duration::from_millis(20), owner.wait_turn_quiescent())
                .await
                .is_err(),
            "zero Hook custody cannot bypass the original active Turn"
        );

        let token = {
            let mut runtime = runtime.lock().unwrap();
            runtime
                .add_hook(
                    &actor,
                    Registration {
                        owner: "fixture.root-close".into(),
                        class: Class::Input,
                        capability: Capability::Gate,
                        priority: 0,
                        handler: Arc::new(DeferredInput),
                    },
                )
                .unwrap();
            let Delivery::Deferred(token) = runtime
                .send(
                    &actor,
                    Some(epoch),
                    ActorMessage {
                        id: 100_000,
                        source_sequence: 100_000,
                        from: actor_key,
                        to: actor_key,
                        kind: Kind::Input,
                        turn: TurnTarget::Exact(2),
                        priority: 0,
                        payload: "parked original input".into(),
                        content_type: ContentType::Text,
                    },
                    2,
                )
                .unwrap()
            else {
                panic!("the original shared Runtime must retain a deferred message");
            };
            assert_eq!(runtime.pending(&actor, actor_key, Some(epoch)).unwrap(), 0);
            token
        };
        let parked = HookCustody {
            deferred_messages: 1,
            ..HookCustody::default()
        };
        assert_eq!(owner.hook_custody().unwrap(), parked);

        let other = PrincipalId::new("internal:fixture:other-close-caller").unwrap();
        let other_context =
            aw_host::CallContext::from_trusted_host(&other, &canonical, project).unwrap();
        assert!(matches!(
            agents.close(&other_context, ".", None, &close).await,
            Err(Error::Denied(_))
        ));
        assert_eq!(
            store.agent_get(&actor, &canonical).unwrap().lifecycle,
            AgentLifecycle::Open,
        );

        let active = store
            .active_turn_for_branch(&actor, &session.id, &branch.id)
            .unwrap()
            .unwrap();
        let alarm = store
            .source_job_register(
                &actor,
                &canonical,
                "deferred",
                &format!("{canonical}/t:{active}"),
                &aw_store::SourceCondition::Alarm { at: 0 },
                None,
                None,
            )
            .unwrap();
        let before_close = store.agent_get(&actor, &canonical).unwrap();
        let refused = tokio::time::timeout(
            Duration::from_secs(3),
            agents.close_keyed(&context, "parked", ".", Some(before_close.rev), &close),
        )
        .await
        .expect("residual Hook custody must refuse rather than wait for an unowned wake");
        assert!(matches!(refused, Err(Error::Conflict(_))));
        let turn = task.await.unwrap();
        assert_eq!(turn.outcome, aw_agent_core::Outcome::Cancelled);
        assert!(store
            .active_turn_for_branch(&actor, &session.id, &branch.id)
            .unwrap()
            .is_none());
        let closing = store.agent_get(&actor, &canonical).unwrap();
        assert_eq!(closing.lifecycle, AgentLifecycle::Closing);
        assert_eq!(
            store
                .source_job_get(&actor, &canonical, &alarm.job_ref)
                .unwrap()
                .unwrap()
                .state,
            aw_store::SourceJobState::Cancelled
        );
        assert_eq!(closing.admission, aw_store::AgentAdmission::Held);
        assert!(router
            .host_live_owner(&canonical)
            .unwrap()
            .same_instance(&owner));
        assert_eq!(owner.hook_custody().unwrap(), parked);
        assert_eq!(
            owner.hook_custody().unwrap(),
            parked,
            "inspection is read-only"
        );
        assert_eq!(runtime.lock().unwrap().deferred_count(), 1);
        assert!(matches!(
            tokio::time::timeout(
                Duration::from_secs(1),
                agents.close(&context, ".", Some(closing.rev), &close),
            )
            .await
            .expect("an otherwise idle owner still retains its original Hook custody"),
            Err(Error::Conflict(_))
        ));
        assert_eq!(
            store.agent_get(&actor, &canonical).unwrap().rev,
            closing.rev
        );
        assert!(router
            .host_live_owner(&canonical)
            .unwrap()
            .same_instance(&owner));

        assert!(matches!(
            runtime
                .lock()
                .unwrap()
                .resume(&actor, Some(epoch), token, None)
                .unwrap(),
            Delivery::Consumed
        ));
        assert_eq!(owner.hook_custody().unwrap(), HookCustody::default());
        // The original close was admitted but could not settle. Even now
        // that the gate is clear, replay must not drive the owner again.
        assert_eq!(
            close
                .close_keyed("parked", ".", Some(before_close.rev))
                .await
                .unwrap()
                .unwrap()
                .lifecycle,
            AgentLifecycle::Closing
        );
        assert!(matches!(
            close.close_keyed("parked", ".", Some(closing.rev)).await,
            Err(Error::Conflict(_))
        ));
        assert!(runtime
            .lock()
            .unwrap()
            .resume(&actor, Some(epoch), token, None)
            .is_err());
        assert!(matches!(
            agents
                .close(&context, ".", Some(before_close.rev), &close)
                .await,
            Err(Error::Conflict(_))
        ));
        assert_eq!(
            store.agent_get(&actor, &canonical).unwrap().lifecycle,
            AgentLifecycle::Closing
        );
        assert!(router
            .host_live_owner(&canonical)
            .unwrap()
            .same_instance(&owner));
        let closed = tokio::time::timeout(
            Duration::from_secs(3),
            agents.close(&context, ".", Some(closing.rev), &close),
        )
        .await
        .expect("original close retry must settle after original continuation disposal")
        .unwrap();
        assert_eq!(closed.lifecycle, AgentLifecycle::Closed);
        assert_eq!(closed.admission, aw_store::AgentAdmission::Held);
        assert!(!router.has_live_owner(&canonical).unwrap());

        let replay = close
            .close_keyed("parked", ".", Some(before_close.rev))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(replay.lifecycle, AgentLifecycle::Closed);
        assert_eq!(replay.rev, closed.rev);
    }

    async fn submit_specialist(
        actor: &PrincipalId,
        collaborator: aw_host::service::Collaborator<agent_jobs::Router>,
        key: &aw_control::OperationKey,
    ) {
        use aw_agent_core::{ToolCall, ToolEffect, ToolPolicy};
        struct Submit;
        impl Provider for Submit {
            fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
                intent.text(true)
            }
            fn invoke<'a>(
                &'a self,
                call: ModelCall<'a>,
                out: &'a mut ModelOutput<'_>,
            ) -> ModelFuture<'a> {
                Box::pin(async move {
                    call.revalidate()?;
                    let last = call.request().messages().last().unwrap();
                    if last.role == aw_agent_core::Role::Tool {
                        assert!(last.content.contains("execution not confirmed"));
                        assert!(!last.content.contains("initial task complete"));
                        out.text("submitted")?;
                        return Ok(ModelReply::answer(Usage::default()));
                    }
                    ModelReply::calls(
                        vec![ToolCall {
                            id: "ask".into(),
                            name: "review".into(),
                            arguments: serde_json::json!({"task":"perform the initial task"}),
                        }],
                        Usage::default(),
                    )
                })
            }
        }
        let accounts = aw_agent_core::ProviderAccounts::new("local").unwrap();
        accounts
            .register(
                AccountDescriptor::personal("submit", actor.clone(), "local", ["model".into()]),
                Arc::new(Submit),
            )
            .unwrap();
        let parent = accounts.select(actor, "submit", "model").unwrap();
        let tool = collaborator
            .as_tool("review", "Submit one review", &parent, key.clone())
            .unwrap();
        let mut policy = ToolPolicy::default();
        policy
            .permit_host(actor.clone(), "review", &ToolEffect::Process)
            .unwrap();
        let mut agent = Agent::builder()
            .provider(parent)
            .tool_policy(policy)
            .tool(tool)
            .build()
            .unwrap();
        let turn = agent.prompt("ask for review").await.unwrap();
        assert_eq!(
            turn.answer().and_then(|a| a.text()),
            Some("submitted"),
            "{:?}",
            turn.record().error
        );
        let receipt = turn.delegations()[0].submission.as_ref().unwrap();
        assert!(receipt.confirmed);
        assert_eq!(receipt.operation, key.as_str());
        assert!(agent.prompt("submit twice").await.is_err());
    }

    #[tokio::test]
    async fn task_bearing_host_create_activates_and_dispatches_committed_initial_input_once() {
        use aw_agent_core::budget::{ChatBudget, ChatLimit, ChatScope, Period};
        use aw_host::service::ChildWorkerOwner;

        let actor = PrincipalId::new("internal:fixture:host-activation").unwrap();
        let state_dir = crate::test_support::temp_dir("host-task-activation");
        aw_platform::ensure_private_dir(&state_dir).unwrap();
        let store = SessionStore::open(&state_dir).unwrap();
        let binding = StoredSessionBinding {
            working_directory: state_dir.clone(),
            tool_root: state_dir.clone(),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        };
        let limits = [ChatBudget {
            scope: ChatScope::Store,
            id: None,
            workspace: None,
            default: false,
            limit: ChatLimit::Attempts(16),
            period: Period::Total,
        }];
        let budget = store
            .install_bounded_chat_budgets(&limits, Default::default())
            .unwrap();
        let (root, root_branch) = store.create(&actor, "root", binding.clone()).unwrap();
        let root_binding = store
            .agent_binding(&actor, &root.id, &root_branch.id)
            .unwrap();
        let root_ref = format!(
            "/d:{}/i:{}/p:{}/a:{}",
            root_binding.domain_handle,
            root_binding.identity_handle,
            root_binding.project_handle,
            root_binding.agent_handle
        );
        let redirected_workspace = store
            .create_workspace(
                &actor,
                Some(&root_binding.domain_handle),
                "activation-redirected",
            )
            .unwrap();
        let redirected_project = format!(
            "/d:{}/i:{}/p:{}",
            root_binding.domain_handle, root_binding.identity_handle, redirected_workspace.id
        );
        let redirected_sandbox = store
            .sandbox_create_fresh(&actor, &redirected_project, &binding)
            .unwrap();
        let child_owner =
            aw_store::stable_user_principal(&store.current_user(&actor).unwrap().user_id).unwrap();

        let calls = Arc::new(AtomicUsize::new(0));
        let seed = Agent::builder()
            .model(
                Arc::new(CompletingProvider {
                    calls: calls.clone(),
                }),
                AgentOptions::new("fixture", "model"),
            )
            .account(
                AccountDescriptor::personal(
                    "fixture",
                    child_owner.clone(),
                    "local",
                    ["model".into()],
                ),
                child_owner.clone(),
                "local",
            )
            .build()
            .unwrap();
        let selection = seed
            .provider_accounts()
            .select(&child_owner, "fixture", "model")
            .unwrap();
        let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
        let scheduled_retry = aw_store::RetryPolicy {
            max_attempts: 2,
            max_elapsed_ms: Some(30_000),
            ..Default::default()
        };
        let activation = HostAgentActivation::new(
            store.clone(),
            child_owner.clone(),
            selection,
            AgentOptions::new("fixture", "model"),
            aw_tools_adapter::LocalToolOptions::new(
                state_dir.clone(),
                aw_tools_adapter::ToolMode::Off,
            ),
            router.clone(),
        )
        .unwrap()
        .with_scheduled_retry(scheduled_retry.clone());
        let service = aw_host::Service::from_store(store.clone());
        let root_project = format!(
            "/d:{}/i:{}/p:{}",
            root_binding.domain_handle, root_binding.identity_handle, root_binding.project_handle,
        );
        let context =
            aw_host::CallContext::from_trusted_host(&actor, &root_ref, &root_project).unwrap();
        let creator = HostAgentCreator::new(
            store.clone(),
            actor.clone(),
            root_ref.clone(),
            binding.clone(),
            "local",
            activation.clone(),
        )
        .unwrap();
        let request = AgentCreateRequest {
            project: Some(redirected_project.clone()),
            title: Some("activated child".into()),
            task: Some("perform the initial task".into()),
            sandbox: aw_store::AgentSandboxSelection::Existing(
                redirected_sandbox.canonical_ref.clone(),
            ),
            ..Default::default()
        };
        struct UnavailableActivation<'a>(&'a HostAgentActivation);

        impl aw_host::service::AgentActivator for UnavailableActivation<'_> {
            fn actor(&self) -> &PrincipalId {
                aw_host::service::AgentActivator::actor(self.0)
            }

            fn activate(&self, _: &str) -> Result<()> {
                Err(Error::Conflict("fixture activation unavailable"))
            }
        }

        let config = aw_host::service::AgentCreateConfig {
            binding: &binding,
            execution_site: "local",
        };
        // Both combined entry points must refuse an old activation contract
        // before task preparation. The Store must never see the selected request.
        let legacy = UnavailableActivation(&activation);
        let selected = AgentCreateRequest {
            harness_revision: Some(aw_control::HarnessRevisionRef::new("selected").unwrap()),
            ..request.clone()
        };
        for refused in [
            service.agents().create(
                &context,
                "legacy-selected-id",
                selected.clone(),
                config,
                &legacy,
            ),
            service.agents().create_keyed(
                &context,
                "legacy-selected-key",
                selected,
                config,
                &legacy,
            ),
        ] {
            assert!(matches!(refused, Err(Error::Unavailable(_))));
        }
        assert!(service
            .operations()
            .get(&context, "legacy-selected-key")
            .unwrap()
            .is_none());
        assert!(service
            .agents()
            .list(&context, Some(&redirected_project), None, 8)
            .unwrap()
            .is_empty());
        assert!(matches!(
            service.agents().create(
                &context,
                "host-activation-task-1",
                request.clone(),
                config,
                &UnavailableActivation(&activation),
            ),
            Err(Error::Conflict("fixture activation unavailable"))
        ));
        let published = service
            .agents()
            .list(&context, Some(&redirected_project), None, 8)
            .unwrap();
        assert_eq!(published.len(), 1);
        assert!(!router.has_live_owner(&published[0].canonical_ref).unwrap());
        assert_eq!(calls.load(Ordering::SeqCst), 0);

        // A lost taskless activation response must not duplicate the
        // publication on a later RPC with the same frame ID.
        for _ in 0..2 {
            assert!(matches!(
                service.agents().create(
                    &context,
                    "host-activation-idle",
                    AgentCreateRequest {
                        title: Some("idle activation".into()),
                        ..Default::default()
                    },
                    config,
                    &legacy,
                ),
                Err(Error::Conflict("fixture activation unavailable"))
            ));
        }
        assert_eq!(
            service
                .agents()
                .list(&context, Some(&root_project), None, 8)
                .unwrap()
                .iter()
                .filter(|agent| agent.title == "idle activation")
                .count(),
            1
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);

        // Activate another published child while its original Input is displaced.
        // Neither that head nor a later edit of the original may run on create replay.
        let delayed_spec = AgentCreateRequest {
            task: Some("initial delayed task".into()),
            ..Default::default()
        };
        let delayed = service
            .agents()
            .publish_keyed(
                &context,
                "delayed-initial",
                delayed_spec.clone(),
                config,
                &child_owner,
            )
            .unwrap();
        let target = store
            .agent_execution_binding(&child_owner, &delayed.canonical_ref)
            .unwrap();
        let session = target.session_id();
        let initial = store
            .actor_queue_list(&child_owner, session)
            .unwrap()
            .pop()
            .unwrap();
        let other = store
            .actor_queue_enqueue(
                &child_owner,
                aw_store::ActorQueueRequest {
                    request_id: "earlier".into(),
                    sender: "independent".into(),
                    priority: -1,
                    ..initial.request.clone()
                },
                "other task",
            )
            .unwrap();
        let start_delayed = || {
            let workers = Arc::new(ChildAgentWorkers::default());
            let managed = activation.clone().with_child_workers(workers.clone());
            let replay = service
                .agents()
                .create_keyed(
                    &context,
                    "delayed-initial",
                    delayed_spec.clone(),
                    config,
                    &managed,
                )
                .unwrap();
            assert_eq!(replay.canonical_ref, delayed.canonical_ref);
            workers
        };
        let waiting = start_delayed();

        let created = service
            .agents()
            .create(
                &context,
                "host-activation-task-1",
                request.clone(),
                config,
                &activation,
            )
            .unwrap();

        assert_eq!(created.canonical_ref, published[0].canonical_ref);
        assert_eq!(created.project_ref, redirected_project);
        assert_eq!(
            created.sandbox_ref.as_deref(),
            Some(redirected_sandbox.canonical_ref.as_str())
        );
        assert!(router.has_live_owner(&created.canonical_ref).unwrap());

        let settled = tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let snapshot = store.agent_get(&actor, &created.canonical_ref).unwrap();
                if snapshot.history_head != created.history_head && snapshot.active_turn.is_none() {
                    break snapshot;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("activated host Agent must dispatch its committed initial task");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(settled.lifecycle, AgentLifecycle::Open);
        let admission = store
            .commit_events_after(&child_owner, 0, 512)
            .unwrap()
            .into_iter()
            .find(|event| event.kind == "llm.attempt_admitted")
            .unwrap();
        let operation = store
            .durable_operation(&child_owner, &admission.entity_id)
            .unwrap();
        assert_eq!(operation.retry_policy, scheduled_retry);

        aw_host::service::ChildWorkerOwner::retire(&*waiting).unwrap();
        let fact = |id: &str| store.actor_queue_fact(&child_owner, session, id).unwrap();
        assert_eq!(fact(&other.request.request_id), other);
        assert_eq!(fact(&initial.request.request_id), initial);
        let edited_initial = store
            .actor_queue_update(
                &child_owner,
                session,
                &initial.request.request_id,
                initial.request.writer_epoch,
                initial.revision,
                "replacement task",
                -2,
            )
            .unwrap();
        let waiting = start_delayed();

        let replay = creator.create("host-activation-task-1", request).unwrap();
        assert_eq!(replay.canonical_ref, created.canonical_ref);
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let inputs = service.inputs(router.as_ref());
        let empty = inputs.list(&context, &created.canonical_ref).unwrap();
        assert!(empty.items.is_empty());
        let staged = inputs
            .add(
                &context,
                "host-input-add-1",
                &created.canonical_ref,
                &[
                    AgentInputAdd {
                        text: "draft follow-up".into(),
                        intent: AgentInputIntent::Followup { after: Some(1) },
                        before: None,
                        after: None,
                    },
                    AgentInputAdd {
                        text: "discard this draft".into(),
                        intent: AgentInputIntent::Followup { after: None },
                        before: None,
                        after: None,
                    },
                ],
                Some(empty.inputs_rev),
            )
            .unwrap();
        let edited = inputs
            .edit(
                &context,
                "host-input-edit-1",
                &created.canonical_ref,
                &staged.items[0].id,
                aw_store::AgentInputEdit {
                    text: Some("perform the follow-up".into()),
                    intent: None,
                    before: None,
                    after: None,
                },
                staged.inputs_rev,
            )
            .unwrap();
        let staged = inputs
            .delete(
                &context,
                "host-input-delete-1",
                &created.canonical_ref,
                &[staged.items[1].id.clone()],
                edited.inputs_rev,
            )
            .unwrap();
        assert_eq!(staged.items.len(), 1);
        assert_eq!(staged.items[0].text, "perform the follow-up");
        let agent_rev_before_send = store.agent_get(&actor, &created.canonical_ref).unwrap().rev;
        let original_owner = router.host_live_owner(&created.canonical_ref).unwrap();
        let host_inputs = HostAgentInputs::new(
            store.clone(),
            actor.clone(),
            root_ref.clone(),
            router.clone(),
        )
        .unwrap();
        let host_inputs = host_inputs.with_writer_epoch(u64::MAX);
        assert_eq!(host_inputs.list(&created.canonical_ref).unwrap(), staged);
        assert!(matches!(
            host_inputs.delete(
                "stale-draft",
                &created.canonical_ref,
                std::slice::from_ref(&staged.items[0].id),
                staged.inputs_rev
            ),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            host_inputs.list("a:relative"),
            Err(Error::Denied(_))
        ));
        let sent = inputs
            .send(
                &context,
                "host-input-send-1",
                &created.canonical_ref,
                None,
                staged.inputs_rev,
            )
            .unwrap();
        assert!(sent.items.is_empty());
        assert_eq!(sent.inputs_rev, staged.inputs_rev + 1);

        let (followup_settled, followup) =
            tokio::time::timeout(std::time::Duration::from_secs(3), async {
                loop {
                    let snapshot = store.agent_get(&actor, &created.canonical_ref).unwrap();
                    let settled = original_owner
                        .queue_list()
                        .unwrap()
                        .into_iter()
                        .find(|fact| {
                            fact.state == QueueState::Settled
                                && fact.claim.as_ref().is_some_and(|claim| claim.turn_id == 2)
                        });
                    if calls.load(Ordering::SeqCst) == 2 && snapshot.active_turn.is_none() {
                        if let Some(fact) = settled {
                            break (snapshot, fact);
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            })
            .await
            .expect("sent staged follow-up must execute once and retain its settled queue receipt");
        assert!(followup_settled.rev > agent_rev_before_send);
        let (_, session, branch, site, epoch) = original_owner.bound_peer_scope();
        assert_eq!(followup.state, QueueState::Settled);
        assert!(followup.request.request_id.starts_with("hi_"));
        assert_eq!(followup.request.session_id, session);
        assert_eq!(followup.request.branch_id, branch);
        assert_eq!(followup.request.recipient_site, site);
        assert_eq!(followup.request.writer_epoch, epoch);
        let send_replay = host_inputs
            .send(
                "host-input-send-1",
                &created.canonical_ref,
                None,
                staged.inputs_rev,
            )
            .unwrap();
        assert_eq!(send_replay.inputs_rev, sent.inputs_rev);
        let child_context = aw_host::CallContext::from_trusted_host(
            &actor,
            &created.canonical_ref,
            &created.project_ref,
        )
        .unwrap();
        assert!(matches!(
            inputs.send(
                &child_context,
                "host-input-send-1",
                &created.canonical_ref,
                None,
                staged.inputs_rev
            ),
            Err(Error::Conflict(
                "staged Agent input request identity was reused with changed semantics"
            ))
        ));
        aw_host::service::ChildWorkerOwner::retire(&*waiting).unwrap();
        assert_eq!(fact(&initial.request.request_id), edited_initial);
        assert_eq!(fact(&other.request.request_id), other);
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        let root_provider = Arc::new(CompletingProvider {
            calls: Arc::new(AtomicUsize::new(0)),
        });
        let mut root_agent = Agent::builder()
            .model(root_provider, AgentOptions::new("root-fixture", "model"))
            .account(
                AccountDescriptor::personal(
                    "root-fixture",
                    actor.clone(),
                    "local",
                    ["model".into()],
                ),
                actor.clone(),
                "local",
            )
            .build()
            .unwrap();
        let (root_view, root_journal) = store.activate(&actor, &root.id, &root_branch.id).unwrap();
        root_agent
            .load_history(root_view.history, Some(Arc::new(root_journal)))
            .unwrap();
        root_agent
            .bind_execution_owner(
                AgentExecutionBinding::from_trusted_host(
                    root_ref.clone(),
                    root.id.clone(),
                    root_branch.id.clone(),
                )
                .unwrap(),
            )
            .unwrap();
        let root_owner = actor_owner::Service::attach_for_agent(
            store.clone(),
            &root.id,
            &root_branch.id,
            &root_agent,
        )
        .unwrap();
        router
            .register_live_owner(
                &root_ref,
                root_owner.clone(),
                root_agent.tool_binding_authority(),
            )
            .unwrap();
        let root_close = Arc::new(
            RootAgentClose::new(
                store.clone(),
                actor.clone(),
                root_ref.clone(),
                root_owner,
                None,
                router.clone(),
            )
            .unwrap(),
        );
        let host_close =
            HostAgentClose::new(store.clone(), actor.clone(), root_close, router.clone()).unwrap();
        let closing = service
            .agents()
            .close_keyed(
                &context,
                "child-close",
                &created.canonical_ref,
                Some(followup_settled.rev),
                &host_close,
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(closing.lifecycle, AgentLifecycle::Closing);
        assert_eq!(closing.admission, aw_store::AgentAdmission::Held);

        let closed = tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let snapshot = store.agent_get(&actor, &created.canonical_ref).unwrap();
                if snapshot.lifecycle == AgentLifecycle::Closed {
                    break snapshot;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("activated host Agent close must reach authoritative terminal state");
        assert_eq!(closed.admission, aw_store::AgentAdmission::Held);
        let close_replay = host_close
            .close_keyed(
                "child-close",
                &created.canonical_ref,
                Some(followup_settled.rev),
            )
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(
            host_close
                .close_keyed("child-close", ".", Some(followup_settled.rev))
                .await,
            Err(Error::Conflict(
                "Agent request ID reused with different semantics"
            ))
        ));
        assert_eq!(close_replay.lifecycle, AgentLifecycle::Closed);
        assert_eq!(close_replay.rev, closed.rev);
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        // A retained creator cannot use a revoked current Agent as its
        // implicit context for a fresh task-less creation elsewhere.
        let parent_owner = PrincipalId::new("internal:fixture:shared-parent-owner").unwrap();
        let (parent, parent_branch) = store
            .create(&parent_owner, "shared parent", binding.clone())
            .unwrap();
        let parent_binding = store
            .agent_binding(&parent_owner, &parent.id, &parent_branch.id)
            .unwrap();
        let parent_ref = format!(
            "/d:{}/i:{}/p:{}/a:{}",
            parent_binding.domain_handle,
            parent_binding.identity_handle,
            parent_binding.project_handle,
            parent_binding.agent_handle,
        );
        let group = store
            .create_principal_group(
                &parent_owner,
                None,
                "creation callers",
                std::slice::from_ref(&actor),
            )
            .unwrap();
        let parent_snapshot = store.agent_get(&parent_owner, &parent_ref).unwrap();
        let granted = store
            .agent_access_set_ref(
                &parent_owner,
                &parent_ref,
                &group.reference,
                Some(aw_store::AgentPermissions {
                    view: true,
                    ..Default::default()
                }),
                parent_snapshot.rev,
            )
            .unwrap();
        let retained = HostAgentCreator::new(
            store.clone(),
            actor.clone(),
            parent_ref.clone(),
            binding.clone(),
            "local",
            activation.clone(),
        )
        .unwrap();
        // The caller can still inspect this new child independently after
        // losing the origin. The publication alone cannot install its worker.
        let shared = retained.context().unwrap();
        let shared_spec = AgentCreateRequest {
            project: Some(root_project.clone()),
            sandbox: aw_store::AgentSandboxSelection::Existing(
                store
                    .agent_get(&actor, &root_ref)
                    .unwrap()
                    .sandbox_ref
                    .unwrap(),
            ),
            ..Default::default()
        };
        let shared_child = service
            .agents()
            .publish_keyed(
                &shared,
                "shared-child",
                shared_spec.clone(),
                config,
                &child_owner,
            )
            .unwrap();
        let activated = aw_host::service::AgentActivator::activate_created(
            &activation,
            &shared_child.canonical_ref,
            &|_| {
                store.agent_access_set_ref(
                    &parent_owner,
                    &parent_ref,
                    &group.reference,
                    None,
                    granted.rev,
                )?;
                store
                    .host_agent_activation_writer(
                        &actor,
                        aw_store::AgentStateOrigin::new(&parent_ref, None),
                        &shared_child.canonical_ref,
                    )
                    .map(|_| ())
            },
        );
        assert!(matches!(activated, Err(Error::Denied(_))));
        assert!(store.agent_get(&actor, &shared_child.canonical_ref).is_ok());
        assert!(!router.has_live_owner(&shared_child.canonical_ref).unwrap());
        assert!(service.operations().get(&shared, "shared-child").is_err());
        assert!(matches!(
            retained.create_keyed("shared-child", shared_spec.clone()),
            Err(Error::Denied(_))
        ));
        let before = service.agents().list(&context, None, None, 64).unwrap();
        assert!(matches!(
            retained.create("revoked-parent-create", shared_spec),
            Err(Error::Denied(_))
        ));
        assert_eq!(
            service.agents().list(&context, None, None, 64).unwrap(),
            before
        );
        assert_eq!(calls.load(Ordering::SeqCst), 2);

        // Keyed task-less publication has durable original custody even when
        // activation fails. Lookup does not start a worker or retry creation.
        let idle_key = "keyed-idle";
        let idle_request = AgentCreateRequest {
            title: Some("keyed idle child".into()),
            ..Default::default()
        };
        assert!(service
            .operations()
            .get(&context, idle_key)
            .unwrap()
            .is_none());
        let keyed_config = aw_host::service::AgentCreateConfig {
            binding: &binding,
            execution_site: "local",
        };
        assert!(matches!(
            service.agents().create_keyed(
                &context,
                idle_key,
                idle_request.clone(),
                keyed_config,
                &UnavailableActivation(&activation),
            ),
            Err(Error::Conflict("fixture activation unavailable"))
        ));
        let aw_store::HostOperationReceipt::Create(publication) = service
            .operations()
            .get(&context, idle_key)
            .unwrap()
            .unwrap()
        else {
            panic!("creation must retain its original publication receipt")
        };
        assert_eq!(publication.state, aw_store::AgentCreateState::Applied);
        let published_ref = publication.agent_ref.as_ref().unwrap();
        assert!(!router.has_live_owner(published_ref).unwrap());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        let idle = service
            .agents()
            .create_keyed(
                &context,
                idle_key,
                idle_request.clone(),
                keyed_config,
                &activation,
            )
            .unwrap();
        assert_eq!(&idle.canonical_ref, published_ref);
        let idle_replay = service
            .agents()
            .create_keyed(
                &context,
                idle_key,
                idle_request.clone(),
                keyed_config,
                &activation,
            )
            .unwrap();
        assert_eq!(idle_replay.canonical_ref, idle.canonical_ref);
        let idle_owner = router.host_live_owner(&idle.canonical_ref).unwrap();
        assert!(idle_owner.queue_list().unwrap().is_empty());
        let mut changed_idle = idle_request;
        changed_idle.title = Some("must not create a second child".into());
        assert!(service
            .agents()
            .create_keyed(&context, idle_key, changed_idle, keyed_config, &activation)
            .is_err());

        // The shared dispatcher uses the same configured native creator. The
        // original initial-task worker runs once across a fresh transport ID.
        let control = aw_host::Control::new(
            service.clone(),
            actor.clone(),
            root_ref.clone(),
            root_project.clone(),
            router.clone(),
        )
        .unwrap()
        .with_creator(Arc::new(creator.clone()))
        .unwrap();
        assert!(matches!(
            control.clone().with_creator(Arc::new(retained)),
            Err(Error::Denied(_))
        ));
        let describe = aw_control::Request::new(
            aw_control::RequestId::new("keyed-create-describe").unwrap(),
            aw_control::Call::SystemDescribe(aw_control::DescribeRequest {}),
            None,
        )
        .unwrap();
        let described = control.dispatch(describe.clone());
        described.validate_for(&describe).unwrap();
        let aw_control::Outcome::Result(aw_control::ResultValue::SystemDescribe(description)) =
            described.outcome
        else {
            panic!("bound creation must be discoverable")
        };
        assert!(description
            .capabilities
            .supports(aw_control::Method::AgentsCreate));
        let wire_create = aw_control::Request::new(
            aw_control::RequestId::new("keyed-create").unwrap(),
            aw_control::Call::AgentsCreate(aw_control::CreateAgentRequest {
                harness_revision: None,
                from: None,
                project_ref: None,
                title: Some("keyed task child".into()),
                task: Some("perform the initial task".into()),
                access: aw_control::AgentCreateAccess::Private,
                sandbox: aw_control::AgentSandboxSelection::Auto,
            }),
            Some(aw_control::OperationKey::new("keyed-task").unwrap()),
        )
        .unwrap();
        let response = control.dispatch(wire_create.clone());
        response.validate_for(&wire_create).unwrap();
        let aw_control::Outcome::Result(aw_control::ResultValue::AgentsCreate(task_child)) =
            response.outcome
        else {
            panic!("configured creation must return its original Agent")
        };
        let task_owner = router
            .host_live_owner(task_child.agent_ref.as_str())
            .unwrap();
        let mut replay_request = wire_create;
        replay_request.id = aw_control::RequestId::new("keyed-create-reconnect").unwrap();
        let replay_response = control.dispatch(replay_request.clone());
        replay_response.validate_for(&replay_request).unwrap();
        let aw_control::Outcome::Result(aw_control::ResultValue::AgentsCreate(task_replay)) =
            replay_response.outcome
        else {
            panic!("exact creation replay must recover the published Agent")
        };
        assert_eq!(task_replay.agent_ref, task_child.agent_ref);
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let facts = task_owner.queue_list().unwrap();
                if facts.len() == 1 && facts[0].state == QueueState::Settled {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("keyed initial task must settle through the original worker");
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        let aw_store::HostOperationReceipt::Create(task_publication) = service
            .operations()
            .get(&context, "keyed-task")
            .unwrap()
            .unwrap()
        else {
            panic!("task creation must share the original operation namespace")
        };
        assert_eq!(task_publication.state, aw_store::AgentCreateState::Applied);
        assert_eq!(
            task_publication.agent_ref.as_deref(),
            Some(task_child.agent_ref.as_str())
        );
        let lookup = aw_control::Request::new(
            aw_control::RequestId::new("keyed-create-observe").unwrap(),
            aw_control::Call::OperationsGet(aw_control::GetOperationRequest {
                operation_key: aw_control::OperationKey::new("keyed-task").unwrap(),
            }),
            None,
        )
        .unwrap();
        let observed = control.dispatch(lookup.clone());
        observed.validate_for(&lookup).unwrap();
        let aw_control::Outcome::Result(aw_control::ResultValue::OperationsGet(lookup)) =
            observed.outcome
        else {
            panic!("creation lookup must use the shared original receipt projection")
        };
        let Some(aw_control::OperationView::AgentsCreate(observed)) = lookup.operation else {
            panic!("creation lookup must preserve its method")
        };
        assert_eq!(observed.request_id, task_publication.request_id);
        assert_eq!(observed.state, aw_control::AgentCreateState::Applied);
        assert_eq!(observed.agent_ref.as_ref(), Some(&task_child.agent_ref));

        // A create key cannot become a send key, even with another target.
        assert!(matches!(
            service.agents().send(
                &context,
                idle_key,
                task_child.agent_ref.as_str(),
                "must not become another queue entry",
                None,
                router.as_ref(),
            ),
            Err(Error::Conflict(_))
        ));
        assert_eq!(task_owner.queue_list().unwrap().len(), 1);
        assert!(idle_owner.queue_list().unwrap().is_empty());
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        #[allow(unused_mut)]
        let mut children_to_close = vec![
            idle.canonical_ref.clone(),
            task_child.agent_ref.as_str().to_owned(),
        ];
        #[cfg(feature = "mcp-server")]
        {
            use rmcp::model::{
                CallToolRequestParams, CallToolResponse, ClientConfig, Implementation,
                ProtocolVersion,
            };
            use rmcp::{ClientLifecycleMode, ClientServiceExt};

            async fn mcp_call(
                client: &rmcp::service::RunningService<rmcp::RoleClient, ClientConfig>,
                name: &str,
                arguments: serde_json::Value,
            ) -> rmcp::model::CallToolResult {
                let response = client
                    .call_tool_once(
                        CallToolRequestParams::new(name.to_owned())
                            .with_arguments(arguments.as_object().unwrap().clone()),
                    )
                    .await
                    .unwrap();
                let CallToolResponse::Complete(result) = response else {
                    panic!("AW submissions must return complete original receipts, not MCP tasks")
                };
                result
            }

            let mut mcp_agent = None;
            for (version, lifecycle) in [
                (
                    ProtocolVersion::V_2026_07_28,
                    ClientLifecycleMode::Discover {
                        preferred_versions: vec![ProtocolVersion::V_2026_07_28],
                    },
                ),
                (
                    ProtocolVersion::V_2025_11_25,
                    ClientLifecycleMode::Initialize,
                ),
            ] {
                let (client_io, server_io) = tokio::io::duplex(256 * 1024);
                let (reader, writer) = tokio::io::split(server_io);
                let server = aw_mcp::server::ControlServer::with_profile(
                    Arc::new(control.clone()),
                    aw_mcp::server::ExportProfile::Authoring,
                )
                .unwrap();
                let serving = tokio::spawn(server.serve(reader, writer));
                let client = ClientConfig::new(
                    Default::default(),
                    Implementation::new("aw-host-fixture", "1"),
                )
                .with_protocol_version(version.clone())
                .serve_with_lifecycle(client_io, lifecycle)
                .await
                .unwrap();
                assert_eq!(client.peer_info().unwrap().protocol_version, version);
                let tools = client.list_all_tools().await.unwrap();
                let discovery = control.dispatch(
                    aw_control::Request::new(
                        aw_control::RequestId::new("catalog").unwrap(),
                        aw_control::Call::SystemDescribe(aw_control::DescribeRequest {}),
                        None,
                    )
                    .unwrap(),
                );
                let aw_control::Outcome::Result(aw_control::ResultValue::SystemDescribe(
                    description,
                )) = discovery.outcome
                else {
                    panic!("the bound host must advertise its actual capabilities");
                };
                assert_eq!(tools.len(), description.capabilities.methods.len());
                assert!(!tools.iter().any(|tool| tool.name == "aw_agents_close"));
                let create_tool = tools
                    .iter()
                    .find(|tool| tool.name == "aw_agents_create")
                    .unwrap();
                assert!(create_tool.input_schema["properties"]
                    .get("operation_key")
                    .is_some());

                let created = mcp_call(
                    &client,
                    "aw_agents_create",
                    serde_json::json!({
                        "operation_key": "mcp-child",
                        "title": "MCP child",
                        "task": "perform the initial task"
                    }),
                )
                .await;
                assert_ne!(created.is_error, Some(true));
                let created: aw_control::AgentView =
                    serde_json::from_value(created.structured_content.unwrap()).unwrap();
                if let Some(previous) = &mcp_agent {
                    assert_eq!(&created.agent_ref, previous);
                } else {
                    mcp_agent = Some(created.agent_ref.clone());
                }
                let lookup = mcp_call(
                    &client,
                    "aw_operations_get",
                    serde_json::json!({
                        "operation_key": "mcp-child"
                    }),
                )
                .await;
                assert_ne!(lookup.is_error, Some(true));
                let lookup: aw_control::OperationLookup =
                    serde_json::from_value(lookup.structured_content.unwrap()).unwrap();
                let Some(aw_control::OperationView::AgentsCreate(receipt)) = lookup.operation
                else {
                    panic!()
                };
                assert_eq!(receipt.state, aw_control::AgentCreateState::Applied);
                assert_eq!(receipt.agent_ref.as_ref(), Some(&created.agent_ref));

                // Invalid mutation shape preserves explicit not-started semantics.
                let invalid = mcp_call(
                    &client,
                    "aw_agents_create",
                    serde_json::json!({"title":"missing key"}),
                )
                .await;
                assert_eq!(invalid.is_error, Some(true));
                let invalid: aw_control::ControlError =
                    serde_json::from_value(invalid.structured_content.unwrap()).unwrap();
                assert_eq!(invalid.effect_state, aw_control::EffectState::NotStarted);
                client.cancel().await.unwrap();
                tokio::time::timeout(std::time::Duration::from_secs(3), serving)
                    .await
                    .unwrap()
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    store
                        .agent_get(&actor, created.agent_ref.as_str())
                        .unwrap()
                        .lifecycle,
                    AgentLifecycle::Open
                );
            }
            let mcp_agent = mcp_agent.unwrap();
            let mcp_owner = router.host_live_owner(mcp_agent.as_str()).unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(3), async {
                loop {
                    let queue = mcp_owner.queue_list().unwrap();
                    if queue.len() == 1 && queue[0].state == QueueState::Settled {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            })
            .await
            .expect("MCP creation must execute its original initial task once");
            assert_eq!(calls.load(Ordering::SeqCst), 4);
            children_to_close.push(mcp_agent.as_str().to_owned());
        }
        for child in &children_to_close {
            service
                .agents()
                .close(&context, child, None, &host_close)
                .await
                .unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(3), async {
                loop {
                    if store.agent_get(&actor, child).unwrap().lifecycle == AgentLifecycle::Closed {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            })
            .await
            .expect("created original worker must close before fixture cleanup");
        }

        // Park both exact wakes. A coalesced drain must not substitute even
        // a same-text edit for the task. A fresh proof can resume the Send.
        let before = calls.load(Ordering::SeqCst);
        let mut blocked = limits.clone();
        blocked[0].limit = ChatLimit::Attempts(0);
        let revision = budget
            .update_limits(&budget.rules().unwrap(), &blocked)
            .unwrap();
        let bind = |workers| {
            HostAgentCreator::new(
                store.clone(),
                actor.clone(),
                root_ref.clone(),
                binding.clone(),
                "local",
                activation.clone().with_child_workers(workers),
            )
            .unwrap()
        };
        let workers = Arc::new(ChildAgentWorkers::default());
        let managed = bind(workers.clone());
        let text = "perform the initial task";
        let task = managed
            .create_keyed(
                "parked-task",
                AgentCreateRequest {
                    task: Some(text.into()),
                    ..Default::default()
                },
            )
            .unwrap();
        let task_owner = router.host_live_owner(&task.canonical_ref).unwrap();
        let initial = task_owner.queue_list().unwrap().pop().unwrap();
        router.wake_live_if_supported(&task.canonical_ref).unwrap();
        let edited = store
            .actor_queue_update(
                &child_owner,
                &initial.request.session_id,
                &initial.request.request_id,
                initial.request.writer_epoch,
                initial.revision,
                text,
                0,
            )
            .unwrap();
        let first = Arc::new(ChildAgentWorkers::default());
        let child = bind(first.clone())
            .create_keyed("parked-child", Default::default())
            .unwrap();
        let original = router.host_live_owner(&child.canonical_ref).unwrap();
        let creation = "parked-child".parse().unwrap();
        let key = "parked-send".parse().unwrap();
        let request = aw_control::SendTextRequest {
            agent_ref: child.canonical_ref.parse().unwrap(),
            text: text.into(),
            expected_revision: None,
        };
        let origin = aw_store::AgentStateOrigin::new(&root_ref, managed.writer_epoch);
        let aw_store::AgentSendStart::Prepared(prepared) = store
            .child_send_prepare(&actor, origin, &creation, &key, &request)
            .unwrap()
        else {
            panic!("expected a fresh private child send")
        };
        // Lose the original worker after custody but before notification.
        let accepted = original.accept_host_send(&prepared).unwrap();
        first.retire().unwrap();
        let replay = managed
            .create_keyed("parked-child", Default::default())
            .unwrap();
        assert_eq!(replay.canonical_ref, child.canonical_ref);
        let receiver = router.host_live_owner(&child.canonical_ref).unwrap();
        assert!(!receiver.same_instance(&original));
        let recover = || {
            store
                .pending_child_send(&actor, origin, &creation, &key, &request)
                .unwrap()
        };
        workers.resume_pending_send(recover().1.unwrap()).unwrap();
        router.wake_live_if_supported(&child.canonical_ref).unwrap();
        workers.resume_pending_send(recover().1.unwrap()).unwrap();
        assert_eq!(recover().0, accepted);
        assert_eq!(calls.load(Ordering::SeqCst), before);
        budget.update_limits(&revision, &limits).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while receiver.queue_fact(&accepted.request_id).unwrap().state != QueueState::Settled {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the original Send must wake on renewal without another submission");
        let ctx = context.with_agent_state_writer_epoch(managed.writer_epoch.unwrap());
        let first_result = service
            .agents()
            .child_delivery(&ctx, &creation, &key)
            .unwrap()
            .unwrap()
            .turn
            .expect("original resumed child Turn");
        assert_eq!(first_result.status, aw_store::TurnStatus::Completed);
        assert_eq!(first_result.attachment, aw_store::TurnAttachment::Attached);
        assert!(service
            .agents()
            .collaborator(&context, &creation, router.clone())
            .is_err());
        let second = "review-again".parse().unwrap();
        let stale = service
            .agents()
            .collaborator(&ctx, &creation, router.clone())
            .unwrap();
        let collaborator = service
            .agents()
            .collaborator(&ctx, &creation, router.clone())
            .unwrap();
        assert_eq!(collaborator.agent().as_str(), child.canonical_ref);
        Box::pin(submit_specialist(&actor, collaborator, &second)).await;
        assert!(stale
            .submit(
                aw_agent_core::Input::follow_up(text),
                "stale-send".parse().unwrap()
            )
            .await
            .is_err());
        assert!(service
            .agents()
            .child_delivery(&ctx, &creation, &"stale-send".parse().unwrap())
            .unwrap()
            .is_none());
        let stop = aw_agent_core::CancellationToken::new();
        let charged = AtomicUsize::new(0);
        let charge = || {
            charged.fetch_add(1, Ordering::SeqCst);
            Ok(())
        };
        let window = ctx.for_request(
            &stop,
            tokio::time::Instant::now() + std::time::Duration::from_secs(5),
            &charge,
        );
        let delivery = service
            .agents()
            .wait_child_delivery(window, &creation, &second)
            .await
            .expect("background submission must reach its original worker");
        assert_eq!(charged.load(Ordering::SeqCst), 1);
        assert_eq!(delivery.receipt.state, QueueState::Settled);
        let turn = delivery.turn.unwrap();
        assert_ne!(turn.execution_ref, first_result.execution_ref);
        assert_eq!(turn.status, aw_store::TurnStatus::Completed);
        assert_eq!(turn.result.unwrap().answer, "initial task complete");
        workers.retire().unwrap();
        assert_eq!(
            service
                .agents()
                .child_delivery(&ctx, &creation, &key)
                .unwrap()
                .unwrap()
                .turn,
            Some(first_result)
        );
        assert_eq!(
            task_owner.queue_fact(&initial.request.request_id).unwrap(),
            edited
        );
        assert_eq!(calls.load(Ordering::SeqCst), before + 2);
        assert!(recover().1.is_none());
        let _ = std::fs::remove_dir_all(state_dir);
    }
}
