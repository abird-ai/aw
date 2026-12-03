//! Queue driving for an already-built Agent and its original attached owner.
use super::*;
use std::{sync::mpsc::TrySendError, thread::JoinHandle};

const DRIVER_COMMAND_CAPACITY: usize = 16;

enum DriverCommand {
    Wake,
    Activate(Box<Activation>),
}

struct Activation {
    operation_key: String,
    request: aw_control::ActivateHarnessRequest,
    preparation: Option<aw_host::NativeHarnessPreparation>,
    reply: mpsc::SyncSender<Result<aw_control::HarnessActivationReceipt>>,
}

struct DriverHarnessActivator {
    close: Arc<RootAgentClose>,
    wake: Arc<DriverWake>,
    resolver: Option<Arc<dyn aw_host::HarnessResolver>>,
}

impl DriverHarnessActivator {
    fn replay(
        &self,
        operation_key: &str,
        request: &aw_control::ActivateHarnessRequest,
    ) -> Result<Option<aw_control::HarnessActivationReceipt>> {
        match self.close.store.host_harness_activate_prepare(
            &self.close.actor,
            &self.close.canonical_ref,
            operation_key,
            request,
        )? {
            aw_store::HarnessActivationStart::Replay(receipt) => Ok(Some(receipt)),
            aw_store::HarnessActivationStart::Prepared(_) => Ok(None),
        }
    }

    fn require_idle(&self) -> Result<()> {
        if self.wake.stopping.load(Ordering::Acquire) || self.wake.control.is_closing() {
            return Err(Error::Conflict("bound Agent driver is stopping or closing"));
        }
        if self
            .wake
            .control
            .active_cancel
            .lock()
            .map_err(|_| Error::Storage("live Agent cancellation state poisoned"))?
            .is_some()
        {
            return Err(Error::Conflict("native activation requires an idle Agent"));
        }
        Ok(())
    }

    fn resolve(
        &self,
        request: &aw_control::ActivateHarnessRequest,
    ) -> Result<Option<aw_host::NativeHarnessPreparation>> {
        let Some(resolver) = &self.resolver else {
            return Ok(None);
        };
        let binding = self
            .close
            .store
            .host_harness_binding(
                &self.close.actor,
                &self.close.canonical_ref,
                request.agent_ref.as_str(),
            )?
            .ok_or(Error::Conflict(
                "native activation requires an adopted harness",
            ))?;
        let previous = self.close.store.host_harness_get(
            &self.close.actor,
            &self.close.canonical_ref,
            &binding.revision,
        )?;
        let candidate = self.close.store.host_harness_get(
            &self.close.actor,
            &self.close.canonical_ref,
            request.revision.as_str(),
        )?;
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
        if let Some(receipt) = self.replay(operation_key, request)? {
            return Ok(receipt);
        }
        self.require_idle()?;
        // Resolve only authorized immutable metadata, outside the Queue claim
        // fence. The callback receives no Agent, Store or invocation authority.
        let preparation = self.resolve(request)?;
        let (receiver, sent) = {
            let _admission = self
                .wake
                .admission
                .lock()
                .map_err(|_| Error::Storage("bound Agent admission lock poisoned"))?;
            // Recheck under the Queue claim fence before availability: a
            // concurrent commit remains replayable even if the driver stops.
            if let Some(receipt) = self.replay(operation_key, request)? {
                return Ok(receipt);
            }
            self.require_idle()?;
            // A self-MCP call during a Turn fails before enqueue instead of
            // waiting for its own caller to finish.
            let (reply, receiver) = mpsc::sync_channel(1);
            let sent = self
                .wake
                .sender
                .try_send(DriverCommand::Activate(Box::new(Activation {
                    operation_key: operation_key.to_owned(),
                    request: request.clone(),
                    preparation,
                    reply,
                })));
            (receiver, sent)
        };
        // Rejected native custody is released only after the admission fence.
        match sent {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                return Err(Error::Conflict("bound Agent command queue is full"));
            }
            Err(TrySendError::Disconnected(_)) => {
                return Err(Error::Conflict("bound Agent driver is unavailable"));
            }
        }
        receiver.recv().map_err(|_| {
            Error::Conflict("native activation reply was lost; recover the original operation key")
        })?
    }
}

struct DriverWake {
    sender: mpsc::SyncSender<DriverCommand>,
    admission: Mutex<()>,
    stopping: AtomicBool,
    control: Arc<LiveAgentControl>,
}

impl DriverWake {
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
        let admission = self
            .admission
            .lock()
            .map_err(|_| Error::Storage("bound Agent admission lock poisoned"));
        self.request_stop();
        admission.map(|_| ())
    }
}

impl agent_jobs::LiveAgentWake for DriverWake {
    fn wake(&self) -> Result<()> {
        if self.stopping.load(Ordering::Acquire) || self.control.is_closing() {
            return Err(Error::Conflict("bound Agent driver is stopping or closing"));
        }
        self.signal()
    }

    fn close(&self) -> Result<()> {
        let _admission = self
            .admission
            .lock()
            .map_err(|_| Error::Storage("bound Agent admission lock poisoned"))?;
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
    harness_activator: Option<Arc<dyn aw_host::HarnessActivator>>,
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
        Self::spawn_registered(agent, selection, close, wake, receiver, resolver)
    }

    fn spawn_registered(
        agent: Agent,
        selection: ProviderSelection,
        close: Arc<RootAgentClose>,
        wake: Arc<DriverWake>,
        receiver: mpsc::Receiver<DriverCommand>,
        resolver: Option<Arc<dyn aw_host::HarnessResolver>>,
    ) -> Result<Self> {
        let harness_activator = agent.harness_execution_pin().map(|_| {
            Arc::new(DriverHarnessActivator {
                close: close.clone(),
                wake: wake.clone(),
                resolver,
            }) as Arc<dyn aw_host::HarnessActivator>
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
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .max_blocking_threads(4)
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = ready_tx.send(Err(Error::Io(error)));
                        return withdrawal.clear();
                    }
                };
                if ready_tx.send(Ok(())).is_err() {
                    return withdrawal.clear();
                }
                let driven = drive(
                    agent,
                    selection,
                    worker_close,
                    worker_wake,
                    receiver,
                    runtime,
                );
                let withdrawn = withdrawal.clear();
                driven.and(withdrawn)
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
        self.harness_activator.clone()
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

    fn detach(mut self) -> ActivatedHostAgent {
        self.worker.take();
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
    close
        .store
        .check_current_harness(actor, session, branch, agent.harness_execution_pin())
}

pub(super) fn activate(
    agent: Agent,
    selection: ProviderSelection,
    close: Arc<RootAgentClose>,
) -> Result<Option<ActivatedHostAgent>> {
    verify_receiver(&close, &agent)?;
    let (wake, receiver) = channel();
    if !close.router.install_live_owner(
        &close.canonical_ref,
        close.owner.clone(),
        Some(wake.clone()),
        agent.tool_binding_authority(),
        close.jobs.as_ref(),
        true,
    )? {
        return Ok(None);
    }
    let driver =
        BoundAgentDriver::spawn_registered(agent, selection, close, wake.clone(), receiver, None)?;
    agent_jobs::LiveAgentWake::wake(wake.as_ref())?;
    Ok(Some(driver.detach()))
}

fn drive(
    mut agent: Agent,
    selection: ProviderSelection,
    close: Arc<RootAgentClose>,
    wake: Arc<DriverWake>,
    receiver: mpsc::Receiver<DriverCommand>,
    runtime: tokio::runtime::Runtime,
) -> Result<()> {
    struct RejectOnExit<'a> {
        receiver: &'a mpsc::Receiver<DriverCommand>,
        wake: &'a DriverWake,
    }
    impl Drop for RejectOnExit<'_> {
        fn drop(&mut self) {
            self.wake.stopping.store(true, Ordering::Release);
            for command in self.receiver.try_iter() {
                if let DriverCommand::Activate(activation) = command {
                    let _ = activation.reply.send(Err(Error::Conflict(
                        "bound Agent driver stopped before activation",
                    )));
                }
            }
        }
    }
    let _reject_on_exit = RejectOnExit {
        receiver: &receiver,
        wake: &wake,
    };
    while let Ok(command) = receiver.recv() {
        let mut command = Some(command);
        loop {
            // Explicit lifecycle close precedes a host-only stop and preserves
            // its original cooperative cancellation and terminal Store checks.
            if wake.control.is_closing() {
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
            // Cold activation may release the last native Hook, Context or bundle owner.
            // Retain both installed and candidate custody outside the fence;
            // these vectors stay empty on ordinary Queue/Turn work.
            let mut retired_harnesses = Vec::new();
            let mut processed_preparations = Vec::new();
            let mut turn_selection = selection.clone();
            let claimed = {
                let _admission = wake
                    .admission
                    .lock()
                    .map_err(|_| Error::Storage("bound Agent admission lock poisoned"))?;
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
                for _ in 0..=DRIVER_COMMAND_CAPACITY {
                    if wake.stopping.load(Ordering::Acquire) {
                        return Ok(());
                    }
                    let Some(next) = command.take().or_else(|| receiver.try_recv().ok()) else {
                        break;
                    };
                    if let DriverCommand::Activate(activation) = next {
                        let Activation {
                            operation_key,
                            request,
                            preparation,
                            reply,
                        } = *activation;
                        retired_harnesses.push(agent.retain_harness_hook_custody());
                        processed_preparations.push(preparation);
                        let prepared = processed_preparations.last().and_then(Option::as_ref);
                        let activated = (|| {
                            let project = close
                                .canonical_ref
                                .rsplit_once("/a:")
                                .map(|(project, _)| project)
                                .ok_or(Error::Storage(
                                    "native driver lost its canonical Project",
                                ))?;
                            let context = aw_host::CallContext::from_trusted_host(
                                &close.actor,
                                &close.canonical_ref,
                                project,
                            )?;
                            let service = aw_host::Service::from_store(close.store.clone());
                            match prepared {
                                Some(prepared) => service.harnesses().activate_prepared(
                                    &context,
                                    &operation_key,
                                    &request,
                                    prepared,
                                    &mut agent,
                                ),
                                None => service.harnesses().activate_installed(
                                    &context,
                                    &operation_key,
                                    &request,
                                    &mut agent,
                                ),
                            }
                        })();
                        let _ = reply.send(activated);
                    }
                }
                if wake.stopping.load(Ordering::Acquire) {
                    return Ok(());
                }
                agent.frozen_provider_selection().and_then(|installed| {
                    if let Some(installed) = installed {
                        turn_selection = installed;
                    }
                    close.owner.admit_next_queued(&agent)
                })
            };
            drop(retired_harnesses);
            drop(processed_preparations);
            match claimed {
                Ok(Some(_)) => {}
                // Errors retain original claim/Turn uncertainty. Never infer
                // that an unacknowledged effect is safe to execute again.
                Ok(None) | Err(_) => break,
            }
            let token = CancellationToken::new();
            let guard = wake.control.begin_turn(token.clone())?;
            let ran = runtime.block_on(close.owner.run_once_selected_with_cancel(
                &mut agent,
                &turn_selection,
                token,
                |_| Ok(()),
            ));
            drop(guard);
            let _ = runtime.block_on(
                aw_tools_adapter::agent_jobs::AgentJobRouter::deliver_source_events(
                    close.router.as_ref(),
                    &close.canonical_ref,
                ),
            );
            if ran.is_err() {
                break;
            }
            // One hint drains safely Pending work; hints coalesce while a Turn
            // runs. Stop and close are checked again before each claim.
        }
    }
    Ok(())
}
