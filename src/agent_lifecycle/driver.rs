//! Queue driving for an already-built Agent and its original attached owner.
use super::*;
use std::{
    sync::mpsc::TrySendError,
    thread::JoinHandle,
    time::{Duration, Instant},
};

const DRIVER_COMMAND_CAPACITY: usize = 16;

enum QueueWork {
    Drain,
    Initial(String, Option<Arc<CreationOrigin>>),
    ChildSend(Box<aw_store::PendingChildSend>),
}

impl QueueWork {
    fn input(&self, close: &RootAgentClose) -> Result<aw_store::QueueDriverInput<'_>> {
        match self {
            Self::Drain => Ok(aw_store::QueueDriverInput::Next),
            Self::ChildSend(send) => Ok(aw_store::QueueDriverInput::ChildSend(send)),
            Self::Initial(id, origin) => {
                if let Some(origin) = origin {
                    let epoch = close.store.host_agent_activation_writer(
                        &origin.caller,
                        aw_store::AgentStateOrigin::new(&origin.reference, origin.writer_epoch),
                        &close.canonical_ref,
                    )?;
                    if epoch != close.owner.bound_peer_scope().4 {
                        return Err(Error::Conflict("child Agent activation writer changed"));
                    }
                }
                // Recheck Manage and the original publication after a wait. The
                // claim transaction still checks sender, revision and ordering.
                if close
                    .store
                    .agent_created_initial_task(&close.actor, &close.canonical_ref)?
                    .as_ref()
                    != Some(id)
                {
                    return Err(Error::Conflict("original child task changed"));
                }
                Ok(aw_store::QueueDriverInput::Created(id))
            }
        }
    }
}

fn require_registered(
    router: &agent_jobs::Router,
    owner: &actor_owner::Service,
    canonical: &str,
) -> Result<()> {
    if !router.host_live_owner(canonical)?.same_instance(owner) {
        return Err(Error::Conflict("Agent queue driver was replaced"));
    }
    Ok(())
}

enum DriverCommand {
    Wake,
    Initial(String, Option<Arc<CreationOrigin>>),
    ResumeChild(
        Box<aw_store::PendingChildSend>,
        mpsc::SyncSender<Result<()>>,
    ),
    Sources,
    Harness(Box<HarnessCommand>),
}

struct HarnessCommand {
    operation: HarnessOperation,
    preparation: Option<aw_host::NativeHarnessPreparation>,
}

enum HarnessOperation {
    Activate {
        activation: aw_store::PreparedHarnessActivation,
        reply: mpsc::SyncSender<Result<aw_control::HarnessActivationReceipt>>,
    },
    Install(aw_store::HarnessBinding, mpsc::SyncSender<Result<()>>),
}

enum DriverResolution {
    Installed,
    Created(
        creation_harness::CreationCeiling,
        aw_agent_core::tool::WeakToolBindingAuthority,
    ),
    Native(Arc<dyn aw_host::HarnessResolver>),
}

struct DriverHarnessActivator {
    close: Arc<RootAgentClose>,
    wake: Arc<DriverWake>,
    resolution: DriverResolution,
}

impl DriverHarnessActivator {
    fn resolve(
        &self,
        activation: &aw_store::PreparedHarnessActivation,
    ) -> Result<Option<aw_host::NativeHarnessPreparation>> {
        let read = |revision: &str| {
            self.close.store.host_harness_get(
                &self.close.actor,
                &self.close.canonical_ref,
                revision,
            )
        };
        let resolver = match &self.resolution {
            DriverResolution::Installed => return Ok(None),
            DriverResolution::Created(ceiling, authority) => {
                let candidate = read(&activation.next_pin().revision)?;
                let previous = read(&activation.expected_pin().revision)?;
                if previous.definition.toolset == candidate.definition.toolset {
                    ceiling.check(&candidate.definition)?;
                    return Ok(None);
                }
                return Ok(Some(
                    ceiling
                        .prepare(candidate.definition, &authority.upgrade()?, ())?
                        .into(),
                ));
            }
            DriverResolution::Native(resolver) => resolver,
        };
        let candidate = read(&activation.next_pin().revision)?;
        let previous = read(&activation.expected_pin().revision)?;
        let before = &previous.definition;
        let after = &candidate.definition;
        // Unchanged composition keeps the exact installed handles even if a
        // resolver is temporarily unavailable. Final compatibility stays with
        // the original activation service; this only avoids unnecessary work.
        if before.definition_schema == after.definition_schema
            && before.context == after.context
            && before.strategy == after.strategy
            && before.toolset == after.toolset
            && before.route == after.route
            && before.hooks == after.hooks
            && before.components == after.components
        {
            return Ok(None);
        }
        resolver.resolve(&candidate).map(Some)
    }
}

impl aw_host::HarnessActivator for DriverHarnessActivator {
    fn caller(&self) -> &PrincipalId {
        &self.close.actor
    }

    fn current_agent_ref(&self) -> &str {
        &self.close.canonical_ref
    }

    fn activate(
        &self,
        operation_key: &str,
        request: &aw_control::ActivateHarnessRequest,
    ) -> Result<aw_control::HarnessActivationReceipt> {
        if request.agent_ref.as_str() != self.close.canonical_ref {
            return Err(Error::Denied(
                "native activation requires this original driver Agent",
            ));
        }
        // Recover original publication even after this driver has withdrawn.
        let activation = match self.close.store.host_harness_activate_prepare(
            &self.close.actor,
            &self.close.canonical_ref,
            operation_key,
            request,
        )? {
            aw_store::HarnessActivationStart::Replay(receipt) => return Ok(receipt),
            aw_store::HarnessActivationStart::Prepared(activation) => activation,
        };
        self.activate_prepared(activation)
    }
}

impl DriverHarnessActivator {
    fn activate_prepared(
        &self,
        activation: aw_store::PreparedHarnessActivation,
    ) -> Result<aw_control::HarnessActivationReceipt> {
        activation.require_driver(
            &self.close.store,
            &self.close.actor,
            &self.close.canonical_ref,
        )?;
        self.wake.require_idle()?;
        // Resolve only authorized immutable metadata, outside the Queue claim
        // fence. The callback receives no Agent, Store or invocation authority.
        let preparation = self.resolve(&activation)?;
        let (receiver, sent) = {
            let _admission = self.wake.lock_admission()?;
            // Replay precedes availability, including a full or stopped driver.
            let activation = match activation.resume_on_driver(
                &self.close.store,
                &self.close.actor,
                &self.close.canonical_ref,
            )? {
                aw_store::HarnessActivationStart::Replay(receipt) => return Ok(receipt),
                aw_store::HarnessActivationStart::Prepared(activation) => activation,
            };
            self.wake.require_idle()?;
            // A self-MCP call during a Turn fails before enqueue instead of
            // waiting for its own caller to finish.
            let (reply, receiver) = mpsc::sync_channel(1);
            let sent =
                self.wake
                    .sender
                    .try_send(DriverCommand::Harness(Box::new(HarnessCommand {
                        operation: HarnessOperation::Activate { activation, reply },
                        preparation,
                    })));
            (receiver, sent)
        };
        // Rejected native custody is released only after the admission fence.
        command_reply(
            receiver,
            sent,
            Error::Conflict("native activation reply was lost; recover the original operation key"),
        )
    }
}

fn command_reply<T>(
    receiver: mpsc::Receiver<Result<T>>,
    sent: std::result::Result<(), TrySendError<DriverCommand>>,
    lost: Error,
) -> Result<T> {
    match sent {
        Ok(()) => receiver.recv().map_err(|_| lost)?,
        Err(TrySendError::Full(_)) => Err(Error::Conflict("bound Agent command queue is full")),
        Err(TrySendError::Disconnected(_)) => {
            Err(Error::Conflict("bound Agent driver is unavailable"))
        }
    }
}

struct DriverWake {
    queue_woken: AtomicBool,
    source_changed: tokio::sync::Notify,
    source_clock_dirty: AtomicBool,
    source_command_queued: AtomicBool,
    sender: mpsc::SyncSender<DriverCommand>,
    admission: Mutex<()>,
    stopping: AtomicBool,
    control: Arc<LiveAgentControl>,
}

impl DriverWake {
    fn lock_admission(&self) -> Result<std::sync::MutexGuard<'_, ()>> {
        self.admission
            .lock()
            .map_err(|_| Error::Storage("bound Agent admission lock poisoned"))
    }

    fn require_idle(&self) -> Result<()> {
        if self.stopping.load(Ordering::Acquire) || self.control.is_closing() {
            return Err(Error::Conflict("bound Agent driver is stopping or closing"));
        }
        if self
            .control
            .active_cancel
            .lock()
            .map_err(|_| Error::Storage("live Agent cancellation state poisoned"))?
            .is_some()
        {
            return Err(Error::Conflict("bound Agent driver is busy"));
        }
        Ok(())
    }

    fn signal(&self) -> Result<()> {
        match self.sender.try_send(DriverCommand::Wake) {
            Ok(()) | Err(TrySendError::Full(_)) => Ok(()),
            Err(TrySendError::Disconnected(_)) => {
                Err(Error::Conflict("bound Agent driver is unavailable"))
            }
        }
    }

    fn request_stop(&self) {
        self.stopping.store(true, Ordering::Release);
        let _ = self.signal();
    }

    fn stop(&self) -> Result<()> {
        // A successful return excludes any later Queue claim. A claim already
        // inside this guard completes before stop is acknowledged.
        let admission = self.lock_admission();
        self.request_stop();
        admission.map(|_| ())
    }
}

impl agent_jobs::LiveAgentWake for DriverWake {
    fn drives_source_jobs(&self) -> bool {
        true
    }
    fn source_job_changed(&self) {
        // Even a full command channel must invalidate the cached deadline.
        self.source_clock_dirty.store(true, Ordering::Release);
        self.source_changed.notify_one();
        // Keep at most one timer-only hint in the shared channel. A channel
        // full of these hints would otherwise swallow an ordinary queue wake.
        if !self.source_command_queued.swap(true, Ordering::AcqRel)
            && self.sender.try_send(DriverCommand::Sources).is_err()
        {
            self.source_command_queued.store(false, Ordering::Release);
        }
    }

    fn wake(&self) -> Result<()> {
        if self.stopping.load(Ordering::Acquire) || self.control.is_closing() {
            return Err(Error::Conflict("bound Agent driver is stopping or closing"));
        }
        // An ordinary wake can coalesce into a full channel during creation.
        self.queue_woken.store(true, Ordering::Release);
        self.signal()
    }

    fn close(&self) -> Result<()> {
        let _admission = self.lock_admission()?;
        if self.stopping.load(Ordering::Acquire) {
            return Err(Error::Conflict("bound Agent driver is stopping"));
        }
        if self.control.request_close()? {
            if let Err(error) = self.signal() {
                self.control.finish_close_attempt();
                return Err(error);
            }
        }
        Ok(())
    }

    fn is_closing(&self) -> bool {
        self.stopping.load(Ordering::Acquire) || self.control.is_closing()
    }
}

fn channel() -> (Arc<DriverWake>, mpsc::Receiver<DriverCommand>) {
    let (sender, receiver) = mpsc::sync_channel(DRIVER_COMMAND_CAPACITY);
    (
        Arc::new(DriverWake {
            queue_woken: AtomicBool::new(false),
            source_changed: tokio::sync::Notify::new(),
            source_clock_dirty: AtomicBool::new(false),
            source_command_queued: AtomicBool::new(false),
            sender,
            admission: Mutex::new(()),
            stopping: AtomicBool::new(false),
            control: Arc::new(LiveAgentControl::new()),
        }),
        receiver,
    )
}

/// Drives the existing Agent, owner, registry and journal on one host thread.
///
/// Startup attaches a coalesced wake capability without claiming Queue input.
/// Explicit shutdown stops new claims, finishes the admitted Turn, withdraws
/// only this owner and joins. Pending entries and durable Agent state survive.
/// Drop requests the same stop without joining or cancelling an active Turn.
pub struct BoundAgentDriver {
    canonical_ref: String,
    wake: Arc<DriverWake>,
    harness_activator: Option<Arc<DriverHarnessActivator>>,
    worker: Option<JoinHandle<Result<()>>>,
}

impl BoundAgentDriver {
    pub fn start(
        agent: Agent,
        selection: ProviderSelection,
        close: Arc<RootAgentClose>,
    ) -> Result<Self> {
        Self::start_inner(agent, selection, close, None)
    }

    /// Attach trusted native resolution to this already-adopted Agent only.
    /// Resolution runs before command admission and must not wait on the Agent.
    pub fn start_with_harness_resolver(
        agent: Agent,
        selection: ProviderSelection,
        close: Arc<RootAgentClose>,
        resolver: Arc<dyn aw_host::HarnessResolver>,
    ) -> Result<Self> {
        Self::start_inner(agent, selection, close, Some(resolver))
    }

    fn start_inner(
        agent: Agent,
        selection: ProviderSelection,
        close: Arc<RootAgentClose>,
        resolver: Option<Arc<dyn aw_host::HarnessResolver>>,
    ) -> Result<Self> {
        close.owner.require_ordinary_driver()?;
        verify_receiver(&close, &agent)?;
        if resolver.is_some() && agent.harness_execution_pin().is_none() {
            return Err(Error::Denied("native resolution requires an adopted Agent"));
        }
        let (wake, receiver) = channel();
        close.router.attach_capabilities(
            &close.canonical_ref,
            &close.owner,
            Some(wake.clone()),
            close.jobs.as_ref(),
        )?;
        Self::spawn_registered(
            agent,
            selection,
            close,
            wake,
            receiver,
            resolver.map_or(DriverResolution::Installed, DriverResolution::Native),
        )
    }

    fn spawn_registered(
        agent: Agent,
        selection: ProviderSelection,
        close: Arc<RootAgentClose>,
        wake: Arc<DriverWake>,
        receiver: mpsc::Receiver<DriverCommand>,
        resolution: DriverResolution,
    ) -> Result<Self> {
        let harness_activator = agent.harness_execution_pin().map(|_| {
            Arc::new(DriverHarnessActivator {
                close: close.clone(),
                wake: wake.clone(),
                resolution,
            })
        });
        let canonical_ref = close.canonical_ref.clone();
        let worker_close = close.clone();
        let worker_wake = wake.clone();
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<()>>(1);
        let spawned = std::thread::Builder::new()
            .name(format!(
                "aw-host-agent-{}",
                canonical_ref.chars().rev().take(8).collect::<String>()
            ))
            .spawn(move || {
                struct Withdrawal {
                    close: Arc<RootAgentClose>,
                    armed: bool,
                }
                impl Withdrawal {
                    fn clear(&mut self) -> Result<()> {
                        let result = self
                            .close
                            .router
                            .clear_live_owner_if(&self.close.canonical_ref, &self.close.owner)
                            .map(|_| ());
                        self.armed = false;
                        result
                    }
                }
                impl Drop for Withdrawal {
                    fn drop(&mut self) {
                        if self.armed {
                            let _ = self.clear();
                        }
                    }
                }
                let mut withdrawal = Withdrawal {
                    close: worker_close.clone(),
                    armed: true,
                };
                let runtime = match build_agent_runtime(worker_close.jobs.is_some()) {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = ready_tx.send(Err(Error::Io(error)));
                        return withdrawal.clear();
                    }
                };
                if ready_tx.send(Ok(())).is_err() {
                    return withdrawal.clear();
                }
                let mut agent = agent;
                let driven = drive(
                    &mut agent,
                    selection,
                    worker_close,
                    worker_wake,
                    receiver,
                    &runtime,
                );
                let retired = runtime.block_on(agent.retire_session_worker());
                let withdrawn = withdrawal.clear();
                driven.and(retired).and(withdrawn)
            });
        let worker = match spawned {
            Ok(worker) => worker,
            Err(error) => {
                let _ = close
                    .router
                    .clear_live_owner_if(&canonical_ref, &close.owner);
                return Err(Error::Io(error));
            }
        };
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                canonical_ref,
                wake,
                harness_activator,
                worker: Some(worker),
            }),
            failure => {
                let _ = worker.join();
                match failure {
                    Ok(Err(error)) => Err(error),
                    _ => Err(Error::Storage("bound Agent driver ended before readiness")),
                }
            }
        }
    }

    /// Cold activation of this driver's already adopted native composition.
    /// Unadopted Agents expose no activation capability or implicit adoption.
    pub fn harness_activator(&self) -> Option<Arc<dyn aw_host::HarnessActivator>> {
        self.harness_activator.clone().map(|driver| driver as _)
    }

    /// Install a published, compatible successor on the idle driver before its next Queue claim.
    /// Does not publish a binding, wake a parked Prompt, or resolve new native components.
    pub fn restore_installed(&self, selected: aw_store::HarnessBinding) -> Result<()> {
        self.restore_with_preparation(selected, None)
    }

    /// Install an immediate successor before the next claim, using trusted native
    /// handles prepared outside driver admission. Does not activate or resolve.
    pub fn restore_with_preparation(
        &self,
        selected: aw_store::HarnessBinding,
        preparation: Option<aw_host::NativeHarnessPreparation>,
    ) -> Result<()> {
        if self.harness_activator.is_none() {
            return Err(Error::Denied(
                "native installation requires an adopted Agent",
            ));
        }
        if selected.agent_ref != self.canonical_ref {
            return Err(Error::Denied(
                "native installation requires this original driver Agent",
            ));
        }
        let (reply, receiver) = mpsc::sync_channel(1);
        let sent = {
            let _admission = self.wake.lock_admission()?;
            self.wake.require_idle()?;
            self.wake
                .sender
                .try_send(DriverCommand::Harness(Box::new(HarnessCommand {
                    operation: HarnessOperation::Install(selected, reply),
                    preparation,
                })))
        };
        command_reply(
            receiver,
            sent,
            Error::Conflict("native installation reply was lost"),
        )
    }

    /// Stop new claims and wait for the admitted Turn and owner withdrawal.
    /// This blocks; async hosts should use a blocking lane while continuing to
    /// drive any attached transport tasks.
    pub fn shutdown(mut self) -> Result<()> {
        let stopped = self.wake.stop();
        let joined = self
            .worker
            .take()
            .map(|worker| {
                worker
                    .join()
                    .map_err(|_| Error::Storage("bound Agent driver panicked"))?
            })
            .unwrap_or(Ok(()));
        stopped?;
        joined
    }

    pub(super) fn detach(mut self) -> ActivatedHostAgent {
        self.worker.take();
        self.handle()
    }

    fn handle(&self) -> ActivatedHostAgent {
        ActivatedHostAgent {
            canonical_ref: self.canonical_ref.clone(),
            wake: self.wake.clone(),
        }
    }
}

impl Drop for BoundAgentDriver {
    fn drop(&mut self) {
        if self.worker.is_some() {
            self.wake.request_stop();
        }
    }
}

/// Owns the child drivers installed by one host creation binding.
pub struct ChildAgentWorkers(Mutex<Option<ChildDrivers>>);

#[derive(Default)]
struct ChildDrivers {
    drivers: Vec<BoundAgentDriver>,
    mcp_tools: Option<(aw_control::OperationKey, aw_mcp::PreparedTools)>,
    failure: Option<Error>,
}

impl ChildDrivers {
    fn live_worker(&self, agent_ref: &str) -> Option<&BoundAgentDriver> {
        self.drivers.iter().rev().find(|driver| {
            driver.canonical_ref == agent_ref
                && driver
                    .worker
                    .as_ref()
                    .is_some_and(|worker| !worker.is_finished())
        })
    }
}

impl Default for ChildAgentWorkers {
    fn default() -> Self {
        Self(Mutex::new(Some(ChildDrivers::default())))
    }
}

impl ChildAgentWorkers {
    fn lock_children(&self) -> Result<std::sync::MutexGuard<'_, Option<ChildDrivers>>> {
        self.0
            .lock()
            .map_err(|_| Error::Storage("child driver lock poisoned"))
    }

    /// Offer the already-connected tools to one child of this creation binding.
    pub fn offer_mcp_tools(
        &self,
        key: aw_control::OperationKey,
        tools: aw_mcp::PreparedTools,
    ) -> Result<()> {
        let mut slot = self.lock_children()?;
        let children = slot
            .as_mut()
            .ok_or(Error::Unavailable("child worker owner retired"))?;
        if children.mcp_tools.is_some() {
            return Err(Error::Conflict("child MCP tools already configured"));
        }
        children.mcp_tools = Some((key, tools));
        Ok(())
    }

    /// Look up the live offer under the child's original creation key.
    pub fn mcp_tools_for(&self, key: &str) -> Result<Option<aw_mcp::PreparedTools>> {
        let slot = self.lock_children()?;
        let children = slot
            .as_ref()
            .ok_or(Error::Unavailable("child worker owner retired"))?;
        Ok(children
            .mcp_tools
            .as_ref()
            .filter(|(offered, _)| offered.as_str() == key)
            .map(|(_, tools)| tools.clone()))
    }

    pub(super) fn activate(
        &self,
        start: impl FnOnce() -> Result<Option<BoundAgentDriver>>,
    ) -> Result<Option<ActivatedHostAgent>> {
        // Serialize the live-owner probe, journal activation and driver handoff
        // with same-key retries and binding retirement.
        let mut slot = self.lock_children()?;
        let children = slot
            .as_mut()
            .ok_or(Error::Unavailable("child worker owner retired"))?;
        let Some(driver) = start()? else {
            return Ok(None);
        };
        let handle = driver.handle();
        // Reap closed children before growing the registry, retaining the first
        // failure for retirement without attributing it to a later creation.
        if children.drivers.len() == children.drivers.capacity() {
            let finished = children.drivers.extract_if(.., |driver| {
                driver.worker.as_ref().is_some_and(JoinHandle::is_finished)
            });
            for driver in finished {
                if let Err(error) = driver.shutdown() {
                    children.failure.get_or_insert(error);
                }
            }
        }
        children.drivers.push(driver);
        Ok(Some(handle))
    }
}

impl aw_host::service::ChildWorkerOwner for ChildAgentWorkers {
    fn supports_pending_send_resume(&self) -> bool {
        true
    }

    fn resume_pending_send(&self, send: aw_store::PendingChildSend) -> Result<()> {
        let (receiver, sent) = {
            let slot = self.lock_children()?;
            let children = slot
                .as_ref()
                .ok_or(Error::Unavailable("child worker owner retired"))?;
            let worker = children
                .live_worker(send.agent_ref())
                .ok_or(Error::Unavailable("selected child worker unavailable"))?;
            let _admission = worker.wake.lock_admission()?;
            worker.wake.require_idle()?;
            let (reply, receiver) = mpsc::sync_channel(1);
            let sent = worker
                .wake
                .sender
                .try_send(DriverCommand::ResumeChild(Box::new(send), reply));
            (receiver, sent)
        };
        command_reply(
            receiver,
            sent,
            Error::Storage("child resume reply was lost; inspect the original Input"),
        )
    }

    fn activate_harness(
        &self,
        activation: aw_store::PreparedHarnessActivation,
    ) -> Result<aw_control::HarnessActivationReceipt> {
        // Clone the exact live port before waiting, so other workers and
        // retirement do not contend on this child's native preparation.
        let port = self
            .lock_children()?
            .as_ref()
            .and_then(|children| children.live_worker(activation.agent_ref()))
            .and_then(|driver| driver.harness_activator.clone())
            .ok_or(Error::Unavailable(
                "selected child harness worker unavailable",
            ))?;
        port.activate_prepared(activation)
    }

    fn retire(&self) -> Result<()> {
        let mut slot = self.0.lock().unwrap_or_else(|poison| poison.into_inner());
        let Some(children) = slot.take() else {
            return Ok(());
        };
        drop(slot);
        // Signal all before waiting on any admitted Turn. Joining withdraws
        // only the matching live registrations and preserves Store custody.
        for driver in &children.drivers {
            driver.wake.request_stop();
        }
        children
            .drivers
            .into_iter()
            .fold(children.failure.map_or(Ok(()), Err), |result, driver| {
                result.and(driver.shutdown())
            })
    }
}

fn verify_receiver(close: &RootAgentClose, agent: &Agent) -> Result<()> {
    close.owner.verify_rpc_agent(agent)?;
    let (actor, session, branch, _, _) = close.owner.bound_peer_scope();
    if !agent.execution_binding().is_some_and(|binding| {
        binding.canonical_ref() == close.canonical_ref
            && binding.session_id() == session
            && binding.branch_id() == branch
    }) {
        return Err(Error::Denied("bound driver requires its original Agent"));
    }
    if agent.harness_execution_pin().is_some() || agent.journal_owner_incarnation().is_some() {
        close.store.require_native_journal(agent)?;
    }
    close
        .store
        .check_current_harness(actor, session, branch, agent.harness_execution_pin())
}

pub(super) fn activate(
    agent: Agent,
    selection: ProviderSelection,
    close: Arc<RootAgentClose>,
    startup: StartupWake<'_>,
    ceiling: Option<creation_harness::CreationCeiling>,
    origin: Option<&Arc<CreationOrigin>>,
) -> Result<Option<BoundAgentDriver>> {
    verify_receiver(&close, &agent)?;
    let (wake, receiver) = channel();
    match startup {
        StartupWake::Explicit => wake.queue_woken.store(true, Ordering::Release),
        StartupWake::Created(_) => {
            let initial = close
                .store
                .agent_created_initial_task(&close.actor, &close.canonical_ref)?;
            // A settled task must not compete with a pending Send on reattach.
            // Queue first, before publishing the ordinary wake capability.
            if let Some(id) = initial {
                if close.owner.queue_fact(&id)?.state == aw_store::QueueState::Pending {
                    wake.sender
                        .send(DriverCommand::Initial(id, origin.cloned()))
                        .map_err(|_| Error::Storage("missing initial driver channel"))?;
                }
            }
        }
    }
    // Installation can reconcile Inputs. Never publish a worker built
    // across an origin or destination writer handoff.
    if let StartupWake::Created(Some(recheck)) = startup {
        recheck(close.owner.bound_peer_scope().4)?;
    }
    if !close.router.install_live_owner(
        &close.canonical_ref,
        close.owner.clone(),
        Some(wake.clone()),
        agent.tool_binding_authority(),
        close.jobs.as_ref(),
        agent_jobs::OwnerInstall::DriverIfAbsent,
    )? {
        return Ok(None);
    }
    let resolution = ceiling.map_or(DriverResolution::Installed, |ceiling| {
        DriverResolution::Created(ceiling, agent.tool_binding_authority().downgrade())
    });
    BoundAgentDriver::spawn_registered(agent, selection, close, wake, receiver, resolution)
        .map(Some)
}

fn harness_context(close: &RootAgentClose) -> Result<aw_host::CallContext<'_>> {
    let (project, _) = close
        .canonical_ref
        .rsplit_once("/a:")
        .ok_or(Error::Storage("native driver lost its canonical Project"))?;
    aw_host::CallContext::from_trusted_host(&close.actor, &close.canonical_ref, project)
}

struct QueueRetry {
    root: Option<aw_store::QueueRootWait>,
    at: Instant,
    delay: Duration,
}

impl QueueRetry {
    fn schedule(pending: &mut Option<Self>, root: Option<aw_store::QueueRootWait>) {
        match pending {
            Some(retry) => {
                retry.root = root;
                retry.back_off();
            }
            None => {
                let delay = Duration::from_millis(50);
                *pending = Some(Self {
                    at: Self::next_check(root.as_ref(), delay),
                    root,
                    delay,
                });
            }
        }
    }

    fn next_check(root: Option<&aw_store::QueueRootWait>, contention: Duration) -> Instant {
        // Long budget waits check only the wall clock, not the Store or provider.
        Instant::now()
            + root
                .and_then(aw_store::QueueRootWait::renewal_delay)
                .map_or(contention, |delay| delay.min(Duration::from_secs(30)))
    }

    // Readiness only permits another admission attempt. An ordinary signal
    // can reveal a settlement, but cannot shorten a Store contention wait.
    fn ready(&mut self, signaled: bool) -> Result<bool> {
        let due = self.at <= Instant::now();
        if !due && (!signaled || self.root.is_none()) {
            return Ok(false);
        }
        if let Some(root) = &self.root {
            if root.blocked()? {
                if due {
                    self.back_off();
                }
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn back_off(&mut self) {
        self.delay = (self.delay * 2).min(Duration::from_secs(1));
        self.at = Self::next_check(self.root.as_ref(), self.delay);
    }
}

/// Blocking wake adapter for a long-lived child. Signals are hints, never
/// custody. The original mailbox and writer transaction choose every Input.
pub struct LiveAgentSignals {
    receiver: mpsc::Receiver<LiveAgentCommand>,
    wakes: usize,
    pending_close: bool,
    delegation: Option<LiveDelegation>,
}

struct LiveDelegation {
    router: Arc<agent_jobs::Router>,
    child: String,
    root: String,
    allocation: String,
    issuer: aw_agent_core::tool::WeakToolBindingAuthority,
    wake: aw_agent_core::tool::ToolCapabilitySnapshot,
}

impl From<mpsc::Receiver<LiveAgentCommand>> for LiveAgentSignals {
    fn from(receiver: mpsc::Receiver<LiveAgentCommand>) -> Self {
        Self {
            receiver,
            wakes: 0,
            pending_close: false,
            delegation: None,
        }
    }
}

impl LiveAgentSignals {
    /// Bind the resident constructor's existing wake grant, not a new one
    /// selected by name after a wait. No provider or task is reconstructed.
    pub fn for_delegation(
        receiver: mpsc::Receiver<LiveAgentCommand>,
        router: Arc<agent_jobs::Router>,
        agent: &Agent,
        original: &aw_store::SubagentInfo,
    ) -> Result<Self> {
        let (root, allocation) = original
            .delegation_root_id
            .as_ref()
            .zip(original.delegation_allocation_id.as_ref())
            .ok_or(Error::Denied("missing original delegation"))?;
        let authority = agent.tool_binding_authority();
        let wake = authority.permitted_capability_binding(
            agent.actor(),
            aw_tools_adapter::agent_jobs::CONSTRUCTOR_WAKE_CAPABILITY,
            &aw_agent_core::ToolSource::trusted_host(),
            &aw_agent_core::ToolEffect::Control,
        )?;
        Ok(Self {
            delegation: Some(LiveDelegation {
                router,
                child: original.id.clone(),
                root: root.clone(),
                allocation: allocation.clone(),
                issuer: authority.downgrade(),
                wake,
            }),
            ..Self::from(receiver)
        })
    }

    fn recheck(
        &self,
        owner: &actor_owner::Service,
        agent: &Agent,
        selection: &ProviderSelection,
    ) -> Result<()> {
        owner.verify_queue_driver(agent, selection.identity())?;
        let Some(live) = &self.delegation else {
            return owner.require_ordinary_driver();
        };
        let binding = agent
            .execution_binding()
            .ok_or(Error::Denied("delegated Agent lost its binding"))?;
        let (actor, session, branch, _, _) = owner.bound_peer_scope();
        let store = live.router.event_store();
        if !owner.shares_store(store)
            || !live.issuer.belongs_to(&agent.tool_binding_authority())
            || binding.session_id() != session
            || binding.branch_id() != branch
            || !selection.same_selection(&agent.default_selection()?)
        {
            return Err(Error::Denied("delegated Agent receiver changed"));
        }
        store.require_native_journal(agent)?;
        let child = store.live_delegation(actor, session, branch)?;
        if child.id != live.child
            || child.identity != *selection.identity()
            || child.delegation_root_id.as_ref() != Some(&live.root)
            || child.delegation_allocation_id.as_ref() != Some(&live.allocation)
        {
            return Err(Error::Conflict("original delegation is no longer live"));
        }
        require_registered(&live.router, owner, binding.canonical_ref())
    }

    /// Retire only pre-settlement wake hints, never Inputs or Close. Call
    /// before releasing busy and publishing new events, not at the next claim.
    pub fn settled(&mut self, result: &Result<aw_agent_core::TurnRecord>) {
        if !result
            .as_ref()
            .is_ok_and(aw_agent_core::TurnRecord::can_advance_queue)
        {
            self.wakes = 0;
            self.pending_close |= self
                .receiver
                .try_iter()
                .any(|signal| matches!(signal, LiveAgentCommand::Close));
        }
    }

    /// Consume one wake per claimed Turn. Close interrupts a wait for renewal.
    pub fn claim(
        &mut self,
        control: &LiveAgentControl,
        owner: &actor_owner::Service,
        agent: &Agent,
        selection: &ProviderSelection,
    ) -> Result<Option<aw_store::QueueExecutionPermit>> {
        use aw_store::QueueAdmission;
        let disconnected = || Error::Conflict("stable Agent wake channel disconnected");
        if std::mem::take(&mut self.pending_close) {
            return Ok(None);
        }
        let mut retry = None;
        loop {
            if control.is_closing() || self.wakes == 0 {
                match self.receiver.recv().map_err(|_| disconnected())? {
                    LiveAgentCommand::Close => return Ok(None),
                    LiveAgentCommand::Wake if control.is_closing() => continue,
                    LiveAgentCommand::Wake => self.wakes = 1,
                }
            }
            let verified = self
                .recheck(owner, agent, selection)
                .and_then(|_| selection.revalidate());
            let admission = match verified {
                Ok(()) if control.is_closing() => continue,
                Ok(()) => {
                    let claim = || {
                        owner.admit_for_driver(
                            agent,
                            selection.identity(),
                            aw_store::QueueDriverInput::Next,
                        )
                    };
                    // Serialize this one synchronous claim with revocation. No
                    // authority guard survives into a root wait or a Turn.
                    match &self.delegation {
                        Some(live) => agent.tool_binding_authority().with_revalidated_authority(
                            agent.actor(),
                            &[],
                            &[&live.wake],
                            claim,
                        ),
                        None => claim(),
                    }
                }
                Err(error) => QueueAdmission::preclaim_error(error),
            };
            match admission {
                Ok(QueueAdmission::Claimed(permit)) => {
                    self.wakes -= 1;
                    return Ok(Some(permit));
                }
                Ok(QueueAdmission::Deferred(root)) => QueueRetry::schedule(&mut retry, Some(root)),
                Ok(QueueAdmission::StoreBusy(_)) => QueueRetry::schedule(&mut retry, None),
                Ok(QueueAdmission::Idle) | Err(_) => {
                    // No retry on denied, changed or ambiguous custody.
                    self.wakes = 0;
                    retry = None;
                    continue;
                }
            }
            let Some(wait) = retry.as_mut() else { continue };
            loop {
                let timeout = wait.at.saturating_duration_since(Instant::now());
                let signaled = match self.receiver.recv_timeout(timeout) {
                    Ok(LiveAgentCommand::Close) => return Ok(None),
                    Ok(LiveAgentCommand::Wake) => {
                        self.wakes = self.wakes.saturating_add(1);
                        true
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Err(disconnected()),
                    Err(mpsc::RecvTimeoutError::Timeout) => false,
                };
                match wait.ready(signaled) {
                    Ok(false) => continue,
                    Ok(true) => break,
                    Err(_) => {
                        self.wakes = 0;
                        retry = None;
                        break;
                    }
                }
            }
        }
    }
}

fn drive(
    agent: &mut Agent,
    selection: ProviderSelection,
    close: Arc<RootAgentClose>,
    wake: Arc<DriverWake>,
    receiver: mpsc::Receiver<DriverCommand>,
    runtime: &tokio::runtime::Runtime,
) -> Result<()> {
    struct RejectOnExit<'a> {
        receiver: &'a mpsc::Receiver<DriverCommand>,
        wake: &'a DriverWake,
    }
    impl Drop for RejectOnExit<'_> {
        fn drop(&mut self) {
            self.wake.stopping.store(true, Ordering::Release);
            for command in self.receiver.try_iter() {
                let DriverCommand::Harness(command) = command else {
                    continue;
                };
                match command.operation {
                    HarnessOperation::Activate { reply, .. } => {
                        let _ = reply.send(Err(Error::Conflict(
                            "bound Agent driver stopped before activation",
                        )));
                    }
                    HarnessOperation::Install(_, reply) => {
                        let _ = reply.send(Err(Error::Conflict(
                            "bound Agent driver stopped before installation",
                        )));
                    }
                }
            }
        }
    }
    let _reject_on_exit = RejectOnExit {
        receiver: &receiver,
        wake: &wake,
    };
    // This driver already owns the Agent's queue and lifecycle. Clock expiry
    // only settles source Jobs. An explicit prearmed EventInput supplies the
    // separate ordinary queue wake if its grant is still current.
    let recovery = std::time::Duration::from_secs(30);
    let mut next_scan = std::time::Instant::now() + recovery;
    let mut next_clock = || {
        if std::time::Instant::now() >= next_scan {
            let _ = close
                .router
                .reconcile_recipient_events(&close.canonical_ref);
            next_scan = std::time::Instant::now() + recovery;
        }
        let delay = close
            .store
            .source_clock_delay(&close.actor, &close.canonical_ref)
            .ok()
            .flatten()
            .unwrap_or(recovery);
        if delay.is_zero() {
            match close.store.source_jobs_tick(
                &close.actor,
                aw_store::AgentStateOrigin::new(
                    &close.canonical_ref,
                    Some(close.owner.bound_peer_scope().4),
                ),
                64,
            ) {
                Ok(count) if count > 0 => {
                    close.router.notify_event_subscribers();
                    std::time::Duration::from_millis(1)
                }
                _ => std::time::Duration::from_secs(1),
            }
        } else {
            delay.min(next_scan.saturating_duration_since(std::time::Instant::now()))
        }
    };
    // A signaled queue can wait for Store access or a live execution root.
    // Completed and uncertain claims never arm this timer.
    let mut queue_retry: Option<QueueRetry> = None;
    // Only an answered scoped Turn can release a coalesced drain. Never
    // fall back to Next after a displaced, edited or unauthorized Input.
    let mut queue_work = None;
    let mut source_at = Instant::now();
    loop {
        if (wake.stopping.load(Ordering::Acquire) || agent.residence_lost())
            && !wake.control.is_closing()
        {
            return Ok(());
        }
        if wake.source_clock_dirty.swap(false, Ordering::AcqRel) || source_at <= Instant::now() {
            source_at = Instant::now() + next_clock();
        }
        let wake_at = queue_retry
            .as_ref()
            .map_or(source_at, |retry| retry.at.min(source_at));
        // A failed Close remains held until its controller signals again.
        // Do not turn an unconsumed drain bit into a busy close loop.
        let mut command = if queue_work.is_none()
            && wake.queue_woken.load(Ordering::Acquire)
            && !wake.control.is_closing()
        {
            Some(DriverCommand::Wake)
        } else {
            match receiver.recv_timeout(wake_at.saturating_duration_since(Instant::now())) {
                Ok(DriverCommand::Sources) => {
                    wake.source_command_queued.store(false, Ordering::Release);
                    None
                }
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
                Ok(command) => Some(command),
            }
        };
        if command.is_none()
            && queue_retry
                .as_ref()
                .is_none_or(|retry| retry.at > Instant::now())
        {
            continue;
        }
        loop {
            // Explicit lifecycle close precedes a host-only stop and preserves
            // its original cooperative cancellation and terminal Store checks.
            if wake.control.is_closing() {
                queue_retry = None;
                let closed = runtime.block_on(close.close(None));
                if closed.is_ok() {
                    return Ok(());
                }
                wake.control.finish_close_attempt();
                if wake.stopping.load(Ordering::Acquire) {
                    return closed.map(|_| ());
                }
                break;
            }
            // A lost generation withdraws its exact live owner. Only a
            // new, authorized activation may resume Pending work.
            if agent.residence_lost() {
                return Ok(());
            }
            // Drop retired and candidate handles outside admission (including on errors).
            // Ordinary wakes and claims allocate nothing here.
            let mut native_custody = Vec::new();
            let (turn_selection, permit, token, guard) = {
                let _admission = wake.lock_admission()?;
                if wake.stopping.load(Ordering::Acquire) {
                    return Ok(());
                }
                if wake.control.is_closing() {
                    continue;
                }
                // Commands accepted before this claim run on the original Agent.
                // A dropped reply never cancels already accepted activation.
                // Wake producers do not hold admission. Bound draining so a
                // continuous wake stream cannot starve the next Queue claim.
                let mut queue_wake = false;
                let mut resume_reply = None;
                for _ in 0..=DRIVER_COMMAND_CAPACITY {
                    if wake.stopping.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    let Some(next) = command.take().or_else(|| receiver.try_recv().ok()) else {
                        break;
                    };
                    let command = match next {
                        DriverCommand::Harness(command) => {
                            // The installed provider can change the effective execution root.
                            queue_retry = None;
                            command
                        }
                        DriverCommand::Wake => {
                            queue_wake = true;
                            continue;
                        }
                        DriverCommand::ResumeChild(send, reply) => {
                            // A fresh proof can recheck the same deferred send,
                            // never displace a different exact Input or reply.
                            let available = match &queue_work {
                                None | Some(QueueWork::Drain) => true,
                                Some(QueueWork::Initial(..)) => false,
                                Some(QueueWork::ChildSend(prior)) => {
                                    resume_reply.is_none()
                                        && prior.request_id() == send.request_id()
                                }
                            };
                            if !available {
                                let _ = reply.send(Err(Error::Conflict(
                                    "child driver already has a scoped queue wake",
                                )));
                            } else {
                                if matches!(queue_work, Some(QueueWork::Drain)) {
                                    wake.queue_woken.store(true, Ordering::Release);
                                }
                                queue_retry = None;
                                queue_work = Some(QueueWork::ChildSend(send));
                                queue_wake = true;
                                resume_reply = Some(reply);
                            }
                            continue;
                        }
                        DriverCommand::Initial(id, origin) => {
                            queue_work = Some(QueueWork::Initial(id, origin));
                            queue_wake = true;
                            continue;
                        }
                        DriverCommand::Sources => {
                            wake.source_command_queued.store(false, Ordering::Release);
                            continue;
                        }
                    };
                    let prepared = command.preparation.map(|prepared| {
                        native_custody.push((agent.retain_harness_hook_custody(), prepared));
                        &native_custody.last().unwrap().1
                    });
                    let context = harness_context(&close);
                    let service = aw_host::Service::from_store(close.store.clone());
                    let harnesses = service.harnesses();
                    match command.operation {
                        HarnessOperation::Install(selected, reply) => {
                            let _ = reply.send(context.and_then(|context| {
                                harnesses
                                    .restore_with_preparation(&context, &selected, prepared, agent)
                            }));
                        }
                        HarnessOperation::Activate { activation, reply } => {
                            let _ = reply.send(context.and_then(|context| {
                                harnesses.resume_activation(&context, activation, prepared, agent)
                            }));
                        }
                    }
                }
                if wake.stopping.load(Ordering::Acquire) {
                    return Ok(());
                }
                let scoped = matches!(
                    queue_work,
                    Some(QueueWork::Initial(..) | QueueWork::ChildSend(_))
                );
                if !scoped && wake.queue_woken.swap(false, Ordering::AcqRel) {
                    queue_work = Some(QueueWork::Drain);
                    queue_wake = true;
                }
                let Some(work) = queue_work.as_ref() else {
                    break;
                };
                if let Some(retry) = queue_retry.as_mut() {
                    match retry.ready(queue_wake) {
                        Ok(true) => {}
                        Ok(false) => break,
                        Err(_) => {
                            if scoped {
                                queue_work = None;
                                wake.queue_woken.store(false, Ordering::Release);
                            }
                            queue_retry = None;
                            break;
                        }
                    }
                }
                let admission = (|| {
                    let installed = agent.frozen_provider_selection()?;
                    let selected = installed.as_ref().unwrap_or(&selection);
                    selected.revalidate()?;
                    close
                        .owner
                        .verify_queue_driver(agent, selected.identity())?;
                    if scoped && !selected.same_selection(&selection) {
                        return Err(Error::Denied("child driver provider selection changed"));
                    }
                    require_registered(&close.router, &close.owner, &close.canonical_ref)?;
                    let input = work.input(&close)?;
                    Ok((installed, input))
                })();
                // Classify contention only before the irreversible claim.
                let admission = match admission {
                    Ok((installed, input)) => {
                        let selected = installed.as_ref().unwrap_or(&selection);
                        close
                            .owner
                            .admit_for_driver(agent, selected.identity(), input)
                            .and_then(|claim| claim.try_map(|permit| Ok((installed, permit))))
                    }
                    Err(error) => aw_store::QueueAdmission::preclaim_error(error),
                };
                let (installed, permit) = match admission {
                    Ok(aw_store::QueueAdmission::Claimed(claim)) => {
                        queue_retry = None;
                        claim
                    }
                    Ok(aw_store::QueueAdmission::Deferred(root)) => {
                        if let Some(reply) = resume_reply {
                            let _ = reply.send(Ok(()));
                        }
                        QueueRetry::schedule(&mut queue_retry, Some(root));
                        break;
                    }
                    Ok(aw_store::QueueAdmission::StoreBusy(_)) => {
                        if let Some(reply) = resume_reply {
                            let _ = reply.send(Ok(()));
                        }
                        QueueRetry::schedule(&mut queue_retry, None);
                        break;
                    }
                    Ok(aw_store::QueueAdmission::Idle) => {
                        if let Some(reply) = resume_reply {
                            let _ = reply.send(Err(Error::Conflict(
                                "original child Input is not the next eligible queue entry",
                            )));
                        }
                        if scoped {
                            wake.queue_woken.store(false, Ordering::Release);
                        }
                        queue_work = None;
                        queue_retry = None;
                        break;
                    }
                    Err(error) => {
                        if let (Some(reply), QueueWork::ChildSend(send)) = (resume_reply, work) {
                            let error = if close
                                .owner
                                .queue_fact(send.request_id())
                                .is_ok_and(|fact| fact.state == aw_store::QueueState::Pending)
                            {
                                error
                            } else {
                                Error::Storage("original child Input claim requires inspection")
                            };
                            let _ = reply.send(Err(error));
                        }
                        // Harness restore may retry an ordinary drain. A failed
                        // exact wake requires a new authorization, not a fallback.
                        if scoped {
                            queue_work = None;
                            wake.queue_woken.store(false, Ordering::Release);
                        }
                        queue_retry = None;
                        break;
                    }
                };
                // Publish busy under the same fence as the claim so a parked
                // Turn cannot wait on this worker.
                let token = CancellationToken::new();
                let guard = wake.control.begin_turn(token.clone())?;
                if let Some(reply) = resume_reply {
                    let _ = reply.send(Ok(()));
                }
                (installed, permit, token, guard)
            };
            drop(native_custody);
            let ran = runtime.block_on(async {
                let turn = close.owner.run_once_selected_with_cancel(
                    agent,
                    turn_selection.as_ref().unwrap_or(&selection),
                    token,
                    |_| Ok(()),
                );
                let turn = permit.run(turn);
                tokio::pin!(turn);
                loop {
                    // A call inside this Turn may register and wait on its own clock.
                    let delay = next_clock();
                    tokio::select! {
                        result = &mut turn => break result,
                        _ = wake.source_changed.notified() => {}
                        _ = tokio::time::sleep(delay) => {}
                    }
                }
            });
            let answered = matches!(&ran, Ok(Some(turn)) if turn.can_advance_queue());
            if !answered {
                // A mailbox ACK or a failed Turn is not an answer. Retire
                // coalesced drain hints before releasing busy; preserve the
                // pending head for a fresh wake, never replay this Input.
                wake.queue_woken.store(false, Ordering::Release);
            }
            drop(guard);
            source_at = Instant::now();
            let _ = runtime.block_on(
                aw_tools_adapter::agent_jobs::AgentJobRouter::deliver_source_events(
                    close.router.as_ref(),
                    &close.canonical_ref,
                ),
            );
            if !matches!(queue_work, Some(QueueWork::Drain)) || !answered {
                queue_work = None;
                break;
            }
            // One hint drains safely Pending work; hints coalesce while a Turn
            // runs. Stop and close are checked again before each claim.
        }
    }
}
