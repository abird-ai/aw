//! Transport-neutral v2 dispatch over the original host service and owners.
//!
//! A trusted host binds the caller and origin once. Requests can name targets,
//! but cannot supply identity, change the origin, or create a runtime. Transport
//! IDs remain response correlation; operation keys reach original Store custody.

#[cfg(feature = "model-tools")]
pub mod model;
#[cfg(feature = "harness")]
mod paired;

use super::{
    AgentCloseRuntime, AgentCreator, AgentExecutionOwner, Agents, CallContext, InputRuntime,
    ScopedCall, Service,
};
use aw_agent_core::{CancellationToken, Error, PrincipalId, Result};
use aw_control::{
    AgentRef, AgentView, Call, CancelReceipt, ControlError, DecimalU64, EffectState, ErrorCode,
    InputSubmission, Request, Response, ResultValue, StreamEncoding, SystemDescription,
};
use aw_store::{ChildObservation, ChildTurnKeys};
use std::{collections::BTreeMap, future::Future, pin::Pin, sync::Arc};

const EVENT_METHODS: [aw_control::Method; 3] = [
    aw_control::Method::EventsRead,
    aw_control::Method::EventsSubscribe,
    aw_control::Method::EventsPublish,
];

/// Trusted native installation capability bound to an existing caller and origin.
///
/// Implementations acquire the original Agent owner and call
/// `Harnesses::activate_installed` or `Harnesses::activate_prepared` with its
/// actual native Agent. They retain
/// entered mutation work through response loss; requests never supply code,
/// provider identity, a replacement runtime, or an authority grant. Control
/// checks its bound request window before entry. Once entered, finish the
/// original queued driver command; do not turn expiry into a lost receipt.
pub trait HarnessActivator: Send + Sync {
    fn caller(&self) -> &PrincipalId;
    fn current_agent_ref(&self) -> &str;
    fn activate(
        &self,
        operation_key: &str,
        request: &aw_control::ActivateHarnessRequest,
    ) -> Result<aw_control::HarnessActivationReceipt>;
}

// Only the optional heterogeneous host boundary erases its future. Native
// Agents::close remains generic over the original lifecycle owner.
trait BoundAgentCloser: Send + Sync {
    fn close<'a>(
        &'a self,
        agents: Agents<'a>,
        context: ScopedCall<'a>,
        reference: &'a str,
        expected_rev: u64,
    ) -> Pin<Box<dyn Future<Output = Result<aw_store::AgentSnapshot>> + Send + 'a>>;
}

impl<C: AgentCloseRuntime + Send + Sync> BoundAgentCloser for C {
    fn close<'a>(
        &'a self,
        agents: Agents<'a>,
        context: ScopedCall<'a>,
        reference: &'a str,
        expected_rev: u64,
    ) -> Pin<Box<dyn Future<Output = Result<aw_store::AgentSnapshot>> + Send + 'a>> {
        Box::pin(async move {
            agents
                .close(context, reference, Some(expected_rev), self)
                .await
        })
    }
}

type ForegroundSend<R> = dyn Fn(&R, ScopedCall<'_>, aw_store::AgentSendStart) -> Result<aw_store::ActorQueueView>
    + Send
    + Sync;

type ForegroundCancel =
    dyn Fn(aw_store::PreparedAgentCancel) -> Result<aw_store::AgentCancelReceipt> + Send + Sync;

#[derive(Clone)]
struct RequestLimits {
    stop: CancellationToken,
    deadline: tokio::time::Instant,
    charge: Arc<dyn Fn() -> Result<()> + Send + Sync>,
}

/// A typed control endpoint bound to an existing host and immutable Agent origin.
///
/// This object owns no listener, task, registry or execution state. Its runtime
/// is the same original owner routing capability used by native host calls.
/// Construct it from authenticated host configuration, never request fields.
/// Reconnecting transports must retain this origin or explicitly reject a
/// changed binding; changing it changes the scope of operation-key identity.
pub struct Control<R: ?Sized> {
    service: Service,
    caller: PrincipalId,
    origin_agent_ref: AgentRef,
    origin_project_ref: String,
    state_writer_epoch: Option<u64>,
    runtime: Arc<R>,
    finite_jobs: Option<Arc<dyn super::execution::FiniteJobsRuntime>>,
    creator: Option<Arc<dyn AgentCreator>>,
    harness_activator: Option<Arc<dyn HarnessActivator>>,
    harness_skills: Arc<BTreeMap<String, String>>,
    closer: Option<Arc<dyn BoundAgentCloser>>,
    sandbox_list: bool,
    turn_history: bool,
    source_cancellation: Option<SourceCancellation>,
    foreground_cancel: Option<Arc<ForegroundCancel>>,
    foreground_send: Option<Arc<ForegroundSend<R>>>,
    directory_watch_subscriptions: bool,
    request_limits: Option<RequestLimits>,
}

#[derive(Clone, Copy)]
struct SourceCancellation {
    directory_watches: bool,
    alarms: bool,
}

impl<R: ?Sized> Clone for Control<R> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            caller: self.caller.clone(),
            origin_agent_ref: self.origin_agent_ref.clone(),
            origin_project_ref: self.origin_project_ref.clone(),
            state_writer_epoch: self.state_writer_epoch,
            runtime: self.runtime.clone(),
            finite_jobs: self.finite_jobs.clone(),
            creator: self.creator.clone(),
            harness_activator: self.harness_activator.clone(),
            harness_skills: self.harness_skills.clone(),
            closer: self.closer.clone(),
            sandbox_list: self.sandbox_list,
            turn_history: self.turn_history,
            source_cancellation: self.source_cancellation,
            foreground_cancel: self.foreground_cancel.clone(),
            foreground_send: self.foreground_send.clone(),
            directory_watch_subscriptions: self.directory_watch_subscriptions,
            request_limits: self.request_limits.clone(),
        }
    }
}

impl<R> Control<R>
where
    R: InputRuntime + Send + Sync + ?Sized,
    R::Owner: AgentExecutionOwner,
{
    /// Bind existing capabilities and verify the current origin is visible.
    ///
    /// Construction does not resolve a live owner or wake any work. Later calls
    /// reauthorize against current Store state; this binding is not a grant.
    pub fn new(
        service: Service,
        caller: PrincipalId,
        origin_agent_ref: String,
        origin_project_ref: String,
        runtime: Arc<R>,
    ) -> Result<Self> {
        let origin_agent_ref = AgentRef::new(origin_agent_ref)
            .map_err(|_| Error::Denied("control origin requires a canonical Agent root"))?;
        let context = CallContext::from_trusted_host(
            &caller,
            origin_agent_ref.as_str(),
            &origin_project_ref,
        )?;
        service.agents().get(&context, ".")?;
        let finite_jobs = runtime.clone().bind_finite_jobs(&service.store, &caller);
        Ok(Self {
            service,
            caller,
            origin_agent_ref,
            origin_project_ref,
            state_writer_epoch: None,
            runtime,
            finite_jobs,
            creator: None,
            harness_activator: None,
            harness_skills: Arc::default(),
            closer: None,
            sandbox_list: false,
            turn_history: false,
            source_cancellation: None,
            foreground_cancel: None,
            foreground_send: None,
            directory_watch_subscriptions: false,
            request_limits: None,
        })
    }

    /// Bind the existing host request budget and absolute deadline to this
    /// endpoint and its clones. No wire field or reconnect replenishes them.
    pub fn with_request_limits(
        mut self,
        stop: CancellationToken,
        deadline: tokio::time::Instant,
        charge: Arc<dyn Fn() -> Result<()> + Send + Sync>,
    ) -> Result<Self> {
        if self.request_limits.is_some() {
            return Err(Error::Conflict("Control request limits are already bound"));
        }
        self.request_limits = Some(RequestLimits {
            stop,
            deadline,
            charge,
        });
        Ok(self)
    }

    /// Detach the live finite Job registry from this endpoint and its future clones.
    pub fn without_finite_jobs(mut self) -> Self {
        self.finite_jobs = None;
        self
    }

    /// Select the original bound Agent's timeline for this endpoint.
    pub fn with_turn_history(mut self, enabled: bool) -> Self {
        self.turn_history = enabled;
        self
    }

    /// Restrict source Job cancellation on this endpoint to the caller's original directory
    /// watches. The live native file grant and the Store registration must agree at commit.
    pub fn with_source_cancellation_limited_to_directory_watches(self) -> Self {
        self.with_source_cancellation_limited_to(true, false)
    }

    /// Restrict this endpoint to the selected source owners. Each fresh cancellation checks
    /// the original registration and current authority at the transition.
    pub fn with_source_cancellation_limited_to(
        mut self,
        directory_watches: bool,
        alarms: bool,
    ) -> Self {
        self.source_cancellation = Some(SourceCancellation {
            directory_watches,
            alarms,
        });
        self
    }

    /// Drive a fresh send to this bound Agent through its resolved owner. Exact replay
    /// returns the original queue receipt before entering the foreground callback.
    /// Report a known pre-acceptance refusal as Denied, Conflict or Unavailable.
    /// Once accepted, return the receipt even when the Input cannot run immediately.
    pub fn with_foreground_agent_send(
        mut self,
        send: impl Fn(aw_store::PreparedAgentSend, R::Owner) -> Result<aw_store::ActorQueueView>
            + Send
            + Sync
            + 'static,
    ) -> Self {
        self.foreground_send = Some(Arc::new(move |runtime, call, start| {
            Agents::finish_send_with(call, runtime, start, &send)
        }));
        self
    }

    pub fn has_foreground_agent_send(&self) -> bool {
        self.foreground_send.is_some()
    }

    /// Bind this origin's original foreground prompt owner. Other Agents retain
    /// their own Actor route. Every fresh request still requires Store admission.
    /// The port may return Denied/Conflict for a known pre-effect refusal. Once
    /// custody or token delivery is uncertain it must return Transport.
    pub fn with_foreground_turn_cancellation(
        mut self,
        cancel: impl Fn(aw_store::PreparedAgentCancel) -> Result<aw_store::AgentCancelReceipt>
            + Send
            + Sync
            + 'static,
    ) -> Self {
        self.foreground_cancel = Some(Arc::new(cancel));
        self
    }

    pub fn has_foreground_turn_cancellation(&self) -> bool {
        self.foreground_cancel.is_some()
    }

    /// Limit subscription changes to the origin's own directory-watch EventInputs.
    /// No automatic Turn or paid model call is authorized by this attachment.
    pub fn with_directory_watch_subscriptions(mut self) -> Self {
        self.directory_watch_subscriptions = true;
        self
    }

    /// Expose logical Sandbox listing through this Control's original Store.
    /// Opt-in selects the route; each read still requires origin View and Project access.
    pub fn with_sandbox_list(mut self) -> Self {
        self.sandbox_list = true;
        self
    }

    /// Enable creation using the host's original, bound creation capability.
    ///
    /// The capability must have the same authenticated caller and immutable
    /// origin. It owns provider selection and activation; neither is supplied by
    /// wire fields. Creation is advertised only after this capability is bound.
    pub fn with_creator(mut self, creator: Arc<dyn AgentCreator>) -> Result<Self> {
        let epoch = creator.origin_writer_epoch();
        if creator.caller() != &self.caller
            || creator.current_agent_ref() != self.origin_agent_ref.as_str()
            || ((self.state_writer_epoch.is_some() || self.closer.is_some())
                && epoch != self.state_writer_epoch)
        {
            return Err(Error::Denied(
                "Agent creator binding differs from control origin",
            ));
        }
        self.state_writer_epoch = epoch;
        self.creator = Some(creator);
        Ok(self)
    }

    /// Withdraw creation from this projection. Keyed receipt recovery keeps its Store route.
    pub fn without_creator(mut self) -> Self {
        self.creator = None;
        self
    }

    /// Whether this bound creator can install an exact initial harness revision.
    pub fn supports_initial_harness(&self) -> bool {
        self.creator
            .as_deref()
            .is_some_and(AgentCreator::supports_initial_harness)
    }

    /// Worker owner of the exact creator bound to this Control, if supplied.
    pub fn child_worker_owner(&self) -> Option<&dyn super::ChildWorkerOwner> {
        self.creator.as_ref()?.child_worker_owner()
    }

    /// Enable keyed native activation through this host's original Agent owner.
    /// The immutable caller/origin binding must match; candidate metadata alone
    /// does not establish executable availability.
    pub fn with_harness_activator(mut self, activator: Arc<dyn HarnessActivator>) -> Result<Self> {
        if activator.caller() != &self.caller
            || activator.current_agent_ref() != self.origin_agent_ref.as_str()
        {
            return Err(Error::Denied(
                "harness activator binding differs from control origin",
            ));
        }
        if !self.service.harnesses().is_available() {
            return Err(Error::Denied(
                "native activation requires a persistent Store",
            ));
        }
        self.harness_activator = Some(activator);
        Ok(self)
    }

    /// Make these named instruction blocks available to derived harness preparations
    /// on this endpoint. Existing candidates retain their original instructions.
    pub fn with_harness_skills(mut self, skills: BTreeMap<String, String>) -> Self {
        self.harness_skills = Arc::new(skills);
        self
    }

    /// Enable close through the host's existing bound lifecycle capability.
    ///
    /// Current-Agent close waits for original work to settle; routed close may
    /// return Closing. The capability and control must share caller and origin.
    /// Transports retain an entered close future through response cancellation.
    pub fn with_closer<C>(mut self, closer: Arc<C>) -> Result<Self>
    where
        C: AgentCloseRuntime + Send + Sync + 'static,
    {
        if closer.caller() != &self.caller
            || closer.current_agent_ref() != self.origin_agent_ref.as_str()
        {
            return Err(Error::Denied(
                "Agent closer binding differs from control origin",
            ));
        }
        let epoch = closer.origin_writer_epoch();
        if (self.state_writer_epoch.is_some() || self.creator.is_some())
            && epoch != self.state_writer_epoch
        {
            return Err(Error::Denied(
                "Agent creator and closer have different writer bindings",
            ));
        }
        self.state_writer_epoch = epoch;
        self.closer = Some(closer);
        Ok(self)
    }

    /// Check the exact live Store, caller and Agent before exporting an existing endpoint.
    pub fn is_bound_to(
        &self,
        store: &aw_store::SessionStore,
        caller: &PrincipalId,
        origin: &str,
    ) -> bool {
        self.service.store.shares_owner(store)
            && &self.caller == caller
            && self.origin_agent_ref.as_str() == origin
    }

    /// The trusted origin used for relative scope and operation-key identity.
    pub fn origin_agent_ref(&self) -> &str {
        self.origin_agent_ref.as_str()
    }

    fn jobs(&self) -> super::execution::Jobs<'_> {
        self.service.jobs_with_runtime(self.finite_jobs.as_deref())
    }

    pub fn supports_finite_list(&self) -> bool {
        self.finite_jobs.as_ref().is_some_and(|runtime| {
            runtime.supports_finite_list(&self.service.store, self.context())
        })
    }

    pub fn supports_turn_timeline(&self) -> bool {
        self.turn_history
            && self.finite_jobs.as_ref().is_some_and(|runtime| {
                runtime.supports_turn_timeline(&self.service.store, self.context())
            })
    }

    fn supports_finite_stream_read(&self, origin: CallContext<'_>) -> bool {
        self.finite_jobs
            .as_ref()
            .is_some_and(|runtime| runtime.supports_finite_stream_read(&self.service.store, origin))
    }

    /// Discover Base64 only for an authorized reader with a bound implementation.
    pub fn supports_finite_binary_read(&self) -> bool {
        self.finite_jobs.as_ref().is_some_and(|runtime| {
            runtime.supports_finite_binary_read()
                && runtime.supports_finite_stream_read(&self.service.store, self.context())
        })
    }

    /// Whether this origin can acknowledge newly delivered finite output.
    pub fn supports_finite_ack(&self) -> bool {
        self.has_persistent_store()
            && self.finite_jobs.as_ref().is_some_and(|runtime| {
                runtime.supports_finite_ack(&self.service.store, self.context())
            })
    }

    /// Whether the bound original Agent can send new Process input.
    pub fn supports_finite_send(&self) -> bool {
        self.has_persistent_store()
            && self.finite_jobs.as_ref().is_some_and(|runtime| {
                runtime.supports_finite_send(&self.service.store, self.context())
            })
    }

    /// Discover fresh finite cancellation for this bound origin. Previously
    /// accepted operations remain readable under their original Store View.
    pub fn supports_finite_cancel(&self) -> bool {
        self.has_persistent_store()
            && self.finite_jobs.as_ref().is_some_and(|runtime| {
                runtime.supports_finite_cancel(&self.service.store, self.context())
            })
    }

    /// Discover the bound clock or authorize an exact alarm before releasing a Job observation.
    pub fn can_observe_alarm(
        &self,
        source: Option<&aw_control::SourceJobRef>,
    ) -> std::result::Result<bool, ControlError> {
        let origin = self.origin_agent_ref.as_str();
        if !self.has_persistent_store()
            || !self.runtime.source_runtime().is_some_and(|runtime| {
                runtime.available(&self.caller, origin, aw_control::Method::Alarm)
            })
        {
            return Ok(false);
        }
        match self
            .service
            .store
            .authorize_alarm_observation(&self.caller, origin, source)
        {
            Ok(()) => Ok(true),
            Err(Error::Denied(_)) => Ok(false),
            Err(error) => Err(host_error(error, EffectState::NotStarted)),
        }
    }

    fn cancel_foreground(
        &self,
        context: ScopedCall<'_>,
        key: &aw_control::OperationKey,
        turn: &aw_control::TurnRef,
        revision: Option<u64>,
        cancel: &ForegroundCancel,
    ) -> std::result::Result<CancelReceipt, ControlError> {
        let (call, start) = self
            .jobs()
            .prepare_cancel(context, key.as_str(), turn.as_str(), revision)
            .map_err(foreground_prepare_error)?;
        super::Jobs::finish_cancel_with(call, start, cancel)
            .and_then(|receipt| cancel_receipt(turn.agent_ref(), receipt))
            .map_err(foreground_admission_error)
    }

    /// Request cancellation only for this original direct send's active Actor Input and
    /// exact Turn. A successful receipt records control delivery; settlement stays observable.
    pub fn cancel_send_turn(
        &self,
        turn: &aw_control::TurnRef,
        cancel_key: &aw_control::OperationKey,
        request_id: &str,
        proof: &str,
    ) -> std::result::Result<CancelReceipt, ControlError> {
        let call = self
            .scoped_context()
            .enter()
            .map_err(foreground_prepare_error)?;
        let start = self
            .service
            .store
            .agent_cancel_prepare_for_send(
                call.origin.caller,
                call.origin.state_origin(),
                turn,
                cancel_key,
                request_id,
                proof,
            )
            .map_err(foreground_prepare_error)?;
        let receipt = match self
            .foreground_cancel
            .as_deref()
            .filter(|_| turn.agent_ref() == self.origin_agent_ref())
        {
            Some(cancel) => super::Jobs::finish_cancel_with(call, start, cancel)
                .map_err(foreground_admission_error)?,
            None => super::Jobs::finish_cancel(call, self.runtime.as_ref(), start)
                .map_err(|error| host_error(error, EffectState::Unknown))?,
        };
        let receipt = cancel_receipt(turn.agent_ref(), receipt)
            .map_err(|error| host_error(error, EffectState::Unknown))?;
        if receipt.target.as_str() != turn.as_str() || receipt.validate().is_err() {
            return Err(control_error(
                ErrorCode::Internal,
                "Invalid original Turn cancellation receipt.",
                EffectState::Unknown,
            ));
        }
        Ok(receipt)
    }

    fn cancel_selected_source(
        &self,
        selection: SourceCancellation,
        context: ScopedCall<'_>,
        key: &aw_control::OperationKey,
        job: &aw_control::SourceJobRef,
        revision: Option<u64>,
    ) -> std::result::Result<CancelReceipt, ControlError> {
        context
            .admit_port()
            .map_err(|error| host_error(error, EffectState::NotStarted))?;
        let unsupported = || {
            control_error(
                ErrorCode::Unsupported,
                "This host has no selected source cancellation owner.",
                EffectState::NotStarted,
            )
        };
        if !self.has_persistent_store() || (!selection.alarms && !selection.directory_watches) {
            return Err(unsupported());
        }
        let caller = &self.caller;
        let origin = self.origin_agent_ref();
        let store = &self.service.store;
        // Source refs deliberately hide the constructor. A mixed attachment routes by
        // its issued condition; the chosen owner repeats every check at commit.
        let alarm = if selection.alarms && selection.directory_watches {
            let source = store
                .source_job_get(caller, origin, job.as_str())
                .map_err(|error| host_error(error, EffectState::NotStarted))?;
            match source.map(|row| row.condition) {
                Some(aw_control::sources::SourceCondition::Alarm { .. }) => true,
                Some(aw_control::sources::SourceCondition::Changes(_)) => false,
                _ => {
                    return Err(host_error(
                        Error::Denied("original source Job unavailable"),
                        EffectState::NotStarted,
                    ))
                }
            }
        } else {
            selection.alarms
        };
        context
            .check()
            .map_err(|error| host_error(error, EffectState::NotStarted))?;
        let owner = self.runtime.source_runtime().ok_or_else(unsupported)?;
        let result = if alarm {
            owner.cancel_alarm(store, context.origin, key, job, revision)
        } else {
            owner.cancel_file_change(store, context.origin, key, job, revision)
        };
        result.map_err(|error| {
            let effect = match error {
                Error::Denied(_) | Error::Conflict(_) => EffectState::NotStarted,
                _ => EffectState::Unknown,
            };
            host_error(error, effect)
        })
    }

    /// Check native watch replay availability for discovery, or the original scope
    /// of an exact issued change stream before admitting or releasing a page.
    pub fn can_read_file_changes(
        &self,
        source: Option<&aw_control::SourceJobRef>,
    ) -> std::result::Result<bool, ControlError> {
        let Some(runtime) = self
            .runtime
            .event_runtime()
            .filter(|_| self.has_persistent_store())
        else {
            return Ok(false);
        };
        let ctx = self.context();
        match runtime.with_file_event_binding(ctx.caller, ctx.current_agent_ref, &mut |binding| {
            if let Some(job) = source {
                self.service.store.authorize_file_change_stream(
                    ctx.caller,
                    ctx.current_agent_ref,
                    job,
                    binding,
                )?;
            }
            Ok(())
        }) {
            Err(Error::Denied(_)) => Ok(false),
            result => result.map_err(|error| host_error(error, EffectState::NotStarted)),
        }
    }

    /// Whether this endpoint is backed by the original persistent Store.
    /// This is a capability check, not a grant to observe any receipt.
    pub fn has_persistent_store(&self) -> bool {
        self.service.store.directory().is_some()
    }

    /// Project one already settled trial in a single authorized Store snapshot.
    /// Charges one read, not another submission. Case/arm and scorer release
    /// belong to the trusted experiment host, not the holder of a Turn ref.
    #[cfg(feature = "harness")]
    pub fn settled_trial(
        &self,
        key: &aw_control::OperationKey,
        execution: &aw_control::TurnRef,
        model: &aw_control::inference::InferenceTargetRef,
        expected_input: &str,
    ) -> Result<crate::harness::evaluation::paired::SettledTrialProjection> {
        self.scoped_context().read(|ctx| {
            let facts = self.service.store.host_settled_trial(
                ctx.caller,
                ctx.current_agent_ref,
                key,
                execution,
                model,
                expected_input,
            )?;
            paired::project(key.clone(), execution, facts)
        })
    }

    /// Read an original direct send and its Queue audit metadata in the bound
    /// caller/origin namespace. An expected submission key also checks correlation
    /// before publishing a handle. This read never resolves a live owner.
    pub fn send_receipt_by_id(
        &self,
        request_id: &str,
        expected_key: Option<&aw_control::OperationKey>,
    ) -> std::result::Result<
        Option<(aw_control::SendOperation, super::SendReceiptMetadata)>,
        ControlError,
    > {
        self.scoped_context()
            .read(|context| {
                self.service
                    .store
                    .host_send_receipt_by_id(
                        context.caller,
                        context.current_agent_ref,
                        request_id,
                        expected_key,
                    )?
                    .map(|(agent_ref, receipt, metadata)| {
                        let send = send_operation(agent_ref, receipt)?;
                        send.receipt
                            .validate()
                            .map_err(|_| Error::Storage("invalid original direct send receipt"))?;
                        Ok((send, metadata))
                    })
                    .transpose()
            })
            .map_err(|error| host_error(error, EffectState::NotStarted))
    }

    /// Select a private child through its original caller and parent publication.
    pub fn created_child(
        &self,
        creation_key: &aw_control::OperationKey,
    ) -> std::result::Result<aw_control::AgentRef, ControlError> {
        self.scoped_context()
            .read(|context| {
                self.service.store.created_child(
                    context.caller,
                    context.current_agent_ref,
                    creation_key,
                )
            })
            .map_err(|error| host_error(error, EffectState::NotStarted))
    }

    /// Select the original private publication only when its timeline route is live.
    pub fn history_child(
        &self,
        creation_key: &aw_control::OperationKey,
    ) -> std::result::Result<aw_control::AgentRef, ControlError> {
        self.scoped_context()
            .read(|origin| {
                let child = self.service.store.created_child(
                    origin.caller,
                    origin.current_agent_ref,
                    creation_key,
                )?;
                if self.finite_jobs.as_ref().is_some_and(|runtime| {
                    runtime.supports_child_turn_timeline(&self.service.store, origin, &child)
                }) {
                    Ok(child)
                } else {
                    Err(Error::Unavailable("no live private child Turn timeline"))
                }
            })
            .map_err(|error| host_error(error, EffectState::NotStarted))
    }

    /// Read one page through the child's existing registration at the original parent.
    pub fn dispatch_child_history(
        &self,
        request: Request,
        creation_key: &aw_control::OperationKey,
    ) -> Response {
        let context = match self.enter(&request, None) {
            Ok(context) => context,
            Err(error) => return Response::error(request.id, error),
        };
        let Call::JobsListTurns(list) = &request.call else {
            return Response::error(request.id, invalid_request());
        };
        let result = context
            .read(|origin| {
                let store = &self.service.store;
                if store.created_child(origin.caller, origin.current_agent_ref, creation_key)?
                    != list.agent
                {
                    return Err(Error::Denied(
                        "Turn history target differs from original creation",
                    ));
                }
                let stop = context.cancellation().cloned().unwrap_or_default();
                self.finite_jobs
                    .as_ref()
                    .ok_or(Error::Unavailable("no private child Turn timeline owner"))?
                    .list_child_turns(store, origin, creation_key, list, &stop)
            })
            .map(|page| ResultValue::JobsList(page.into()))
            .map_err(|error| host_error(error, EffectState::NotStarted));
        self.finish(request, result, context)
    }

    /// Send through the selected child's live Actor. Keyed replay precedes live lookup.
    pub fn dispatch_child_send(
        &self,
        request: Request,
        creation_key: &aw_control::OperationKey,
    ) -> Response {
        let context = match self.enter(&request, None) {
            Ok(context) => context,
            Err(error) => return Response::error(request.id, error),
        };
        let result = (|| {
            let (Call::AgentsSend(params), Some(key)) =
                (&request.call, request.operation_key.as_ref())
            else {
                return Err(invalid_request());
            };
            let start = self
                .service
                .store
                .child_send_prepare(
                    context.origin.caller,
                    context.origin.state_origin(),
                    creation_key,
                    key,
                    params,
                )
                .map_err(foreground_prepare_error)?;
            let receipt = match start {
                aw_store::AgentSendStart::Replay(receipt) => receipt,
                aw_store::AgentSendStart::Prepared(prepared) => {
                    let runtime = self.runtime.as_ref();
                    let live = Agents::send_owner(context, runtime, &prepared)
                        .map_err(|err| host_error(err, EffectState::NotStarted))?;
                    // An owner can lose its reply after the original Store commits.
                    Agents::send_to_owner(params.agent_ref.as_str(), runtime, prepared, live)
                        .map_err(|err| host_error(err, EffectState::Unknown))?
                }
            };
            Ok(ResultValue::AgentsSend(receipt.into()))
        })();
        self.finish(request, result, context)
    }

    pub fn supports_child_send_resume(&self) -> bool {
        self.child_worker_owner()
            .is_some_and(|workers| workers.supports_pending_send_resume())
    }

    /// Drive an existing send only through a connection that selected its original key.
    /// This call cannot publish new input. A terminal receipt needs no worker.
    pub fn dispatch_child_send_resume(
        &self,
        request: Request,
        creation_key: &aw_control::OperationKey,
        send_key: &aw_control::OperationKey,
    ) -> Response {
        let context = match self.enter(&request, None) {
            Ok(context) => context,
            Err(error) => return Response::error(request.id, error),
        };
        let result = (|| {
            let Call::AgentsSend(params) = &request.call else {
                return Err(invalid_request());
            };
            if request.operation_key.as_ref() != Some(send_key) {
                return Err(invalid_request());
            }
            let (receipt, pending) = self
                .service
                .store
                .pending_child_send(
                    context.origin.caller,
                    context.origin.state_origin(),
                    creation_key,
                    send_key,
                    params,
                )
                .map_err(|err| host_error(err, EffectState::NotStarted))?;
            if let Some(pending) = pending {
                let workers = self.child_worker_owner().ok_or_else(|| {
                    host_error(
                        Error::Unavailable("child worker unavailable"),
                        EffectState::NotStarted,
                    )
                })?;
                context
                    .admit_port()
                    .map_err(|err| host_error(err, EffectState::NotStarted))?;
                workers
                    .resume_pending_send(pending)
                    .map_err(foreground_admission_error)?;
            }
            Ok(ResultValue::AgentsSend(receipt.into()))
        })();
        self.finish(request, result, context)
    }

    /// Resolve cancellation selection without disclosing the child's Turn contents.
    pub fn cancellable_child_turn(
        &self,
        creation_key: &aw_control::OperationKey,
        send_key: Option<&aw_control::OperationKey>,
    ) -> std::result::Result<aw_control::TurnRef, ControlError> {
        self.scoped_context()
            .read(|context| {
                self.service.store.cancellable_child_turn(
                    context.caller,
                    context.current_agent_ref,
                    ChildTurnKeys {
                        creation: creation_key,
                        send: send_key,
                    },
                )
            })
            .map_err(|err| host_error(err, EffectState::NotStarted))
    }

    /// Cancel only this parent's selected private child Input. Factual replay
    /// precedes live lookup; a fresh request goes to the original child Actor.
    pub fn dispatch_child_cancel(
        &self,
        request: Request,
        creation_key: &aw_control::OperationKey,
        send_key: Option<&aw_control::OperationKey>,
    ) -> Response {
        let context = match self.enter(&request, None) {
            Ok(context) => context,
            Err(error) => return Response::error(request.id, error),
        };
        let result = (|| {
            let (Call::JobsCancel(params), Some(key)) =
                (&request.call, request.operation_key.as_ref())
            else {
                return Err(invalid_request());
            };
            let aw_control::CancellableJobRef::Turn(turn) = &params.target else {
                return Err(invalid_request());
            };
            let start = self
                .service
                .store
                .child_cancel_prepare(
                    context.origin.caller,
                    context.origin.state_origin(),
                    ChildTurnKeys {
                        creation: creation_key,
                        send: send_key,
                    },
                    key,
                    turn,
                    params.expected_revision.map(DecimalU64::get),
                )
                .map_err(foreground_prepare_error)?;
            let receipt = super::Jobs::finish_cancel(context, self.runtime.as_ref(), start)
                .map_err(foreground_admission_error)?;
            cancel_receipt(turn.agent_ref(), receipt)
                .map(ResultValue::JobsCancel)
                .map_err(|err| host_error(err, EffectState::Unknown))
        })();
        self.finish(request, result, context)
    }

    /// Select an adopted private child on an attachment to this parent.
    pub fn created_harness_child(
        &self,
        creation_key: &aw_control::OperationKey,
    ) -> std::result::Result<aw_control::AgentRef, ControlError> {
        self.scoped_context()
            .read(|ctx| {
                self.service.store.created_harness_child(
                    ctx.caller,
                    ctx.current_agent_ref,
                    creation_key,
                )
            })
            .map_err(|err| host_error(err, EffectState::NotStarted))
    }

    /// Publish at the child's idle driver. Even after withdrawal, replay looks
    /// up the exact activation at the original Store, caller and parent.
    pub fn dispatch_child_harness_activation(
        &self,
        request: Request,
        creation_key: &aw_control::OperationKey,
    ) -> Response {
        let context = match self.enter(&request, None) {
            Ok(context) => context,
            Err(error) => return Response::error(request.id, error),
        };
        let result = (|| {
            let (Call::HarnessesActivate(params), Some(key)) =
                (&request.call, request.operation_key.as_ref())
            else {
                return Err(invalid_request());
            };
            let start = self
                .service
                .store
                .child_harness_activate_prepare(
                    context.origin.caller,
                    context.origin.current_agent_ref,
                    creation_key,
                    key,
                    params,
                )
                .map_err(foreground_prepare_error)?;
            let receipt = match start {
                aw_store::HarnessActivationStart::Replay(receipt) => receipt,
                aw_store::HarnessActivationStart::Prepared(activation) => {
                    let workers = self.child_worker_owner().ok_or_else(|| {
                        control_error(
                            ErrorCode::Unavailable,
                            "Child worker unavailable.",
                            EffectState::NotStarted,
                        )
                    })?;
                    context
                        .admit_port()
                        .map_err(|err| host_error(err, EffectState::NotStarted))?;
                    workers
                        .activate_harness(activation)
                        .map_err(|err| host_error(err, EffectState::Unknown))?
                }
            };
            Ok(ResultValue::HarnessesActivate(receipt))
        })();
        self.finish(request, result, context)
    }

    /// Resolve an attachment's creation key against the authenticated parent's Store.
    pub fn created_turn(
        &self,
        creation_key: &aw_control::OperationKey,
    ) -> std::result::Result<aw_control::TurnRef, ControlError> {
        self.child_turn(ChildTurnKeys {
            creation: creation_key,
            send: None,
        })
    }

    /// Resolve a direct send's admitted Turn under its original parent and private child.
    pub fn sent_child_turn(
        &self,
        creation_key: &aw_control::OperationKey,
        send_key: &aw_control::OperationKey,
    ) -> std::result::Result<aw_control::TurnRef, ControlError> {
        self.child_turn(ChildTurnKeys {
            creation: creation_key,
            send: Some(send_key),
        })
    }

    fn child_turn(
        &self,
        keys: ChildTurnKeys<'_>,
    ) -> std::result::Result<aw_control::TurnRef, ControlError> {
        self.scoped_context()
            .read(|context| {
                self.service
                    .store
                    .child_turn(context.caller, context.current_agent_ref, keys)
            })
            .map_err(|error| host_error(error, EffectState::NotStarted))
    }

    /// Reprove the selected creation in every snapshot, including during a bounded wait.
    pub async fn dispatch_child_observation(
        &self,
        request: Request,
        child: ChildObservation<'_>,
    ) -> Response {
        self.dispatch_async_with_child(request, Some(child)).await
    }

    /// Immediate comparison for a transport's blocking lane.
    pub fn dispatch_child_observation_now(
        &self,
        request: Request,
        child: ChildObservation<'_>,
    ) -> Response {
        self.dispatch_with_child(request, Some(child))
    }

    /// Read only the exact Turn proven by the original creation Input.
    pub async fn dispatch_created_turn(
        &self,
        request: Request,
        creation_key: &aw_control::OperationKey,
    ) -> Response {
        self.dispatch_child_turn(request, creation_key, None).await
    }

    /// The Store repeats the original Input proof in every snapshot, including bounded waits.
    pub async fn dispatch_child_turn(
        &self,
        request: Request,
        creation_key: &aw_control::OperationKey,
        send_key: Option<&aw_control::OperationKey>,
    ) -> Response {
        self.dispatch_child_observation(
            request,
            ChildObservation::Turn(ChildTurnKeys {
                creation: creation_key,
                send: send_key,
            }),
        )
        .await
    }

    /// Synchronous entry for transports' blocking lanes.
    pub fn dispatch_created_turn_now(
        &self,
        request: Request,
        creation_key: &aw_control::OperationKey,
    ) -> Response {
        self.dispatch_child_turn_now(request, creation_key, None)
    }

    pub fn dispatch_child_turn_now(
        &self,
        request: Request,
        creation_key: &aw_control::OperationKey,
        send_key: Option<&aw_control::OperationKey>,
    ) -> Response {
        self.dispatch_child_observation_now(
            request,
            ChildObservation::Turn(ChildTurnKeys {
                creation: creation_key,
                send: send_key,
            }),
        )
    }

    /// Dispatch one already-decoded request through the original native APIs.
    ///
    /// Wire decoders must use the closed `aw_control` request schema and its
    /// frame bounds. Validation here also protects direct Rust callers because
    /// request payload fields are public. This method is synchronous; transports
    /// may schedule it on their existing blocking lane without making client
    /// disconnect or timeout an implicit cancellation of accepted work.
    ///
    /// After a mutating native call begins, an error conservatively reports an
    /// unknown effect state. Keyed mutations retain their original operation key;
    /// CAS-only state changes require current-state inspection after uncertainty.
    /// Neither path retries automatically. Applied cancellation means original Runtime
    /// delivery was requested; it does not mean the Turn has already settled.
    pub fn dispatch(&self, request: Request) -> Response {
        self.dispatch_with_child(request, None)
    }

    fn dispatch_with_child(
        &self,
        request: Request,
        child: Option<ChildObservation<'_>>,
    ) -> Response {
        let context = match self.enter(&request, child) {
            Ok(context) => context,
            Err(error) => return Response::error(request.id, error),
        };
        let result = self.execute(&request, context, child);
        self.finish(request, result, context)
    }

    /// Dispatch through the same owners, including close and bounded waits.
    ///
    /// Dropping a watch future detaches observation only. An entered close
    /// future must be retained by the transport until its original owner
    /// settles; dropping it can leave the durable Agent Closing. Synchronous
    /// mutations retain their existing admission semantics.
    pub async fn dispatch_async(&self, request: Request) -> Response {
        self.dispatch_async_with_child(request, None).await
    }

    async fn dispatch_async_with_child(
        &self,
        request: Request,
        child: Option<ChildObservation<'_>>,
    ) -> Response {
        if !matches!(
            &request.call,
            Call::JobsGet(_) | Call::JobsSend(_) | Call::EventsRead(_) | Call::AgentsClose(_)
        ) {
            return self.dispatch_with_child(request, child);
        }
        let context = match self.enter(&request, child) {
            Ok(context) => context,
            Err(error) => return Response::error(request.id, error),
        };
        let result = match &request.call {
            Call::JobsSend(params) => match request.operation_key.as_ref() {
                Some(key) => self
                    .jobs()
                    .send(context, key, params)
                    .await
                    .map(Box::new)
                    .map(ResultValue::JobsSend)
                    .map_err(|error| host_error(error, EffectState::Unknown)),
                None => Err(invalid_request()),
            },
            Call::EventsRead(params) => self
                .service
                .events_with_runtime(self.runtime.event_runtime())
                .read(context, params)
                .await
                .map(ResultValue::EventsRead)
                .map_err(|error| host_error(error, EffectState::NotStarted)),
            Call::JobsGet(params) => self
                .jobs()
                .snapshot_with(context, params, aw_store::SnapshotContent::Full, child)
                .await
                .map(ResultValue::JobsGet)
                .map_err(|error| host_error(error, EffectState::NotStarted)),
            Call::AgentsClose(params) => match &self.closer {
                Some(closer) => closer
                    .close(
                        self.service.agents(),
                        context,
                        params.agent_ref.as_str(),
                        params.expected_revision.get(),
                    )
                    .await
                    .and_then(agent_view)
                    .map(ResultValue::AgentsClose)
                    .map_err(|error| host_error(error, EffectState::Unknown)),
                None => Err(control_error(
                    ErrorCode::Unsupported,
                    "This host has no bound Agent close capability.",
                    EffectState::NotStarted,
                )),
            },
            _ => unreachable!("asynchronous calls were selected above"),
        };
        self.finish(request, result, context)
    }

    fn enter(
        &self,
        request: &Request,
        child: Option<ChildObservation<'_>>,
    ) -> std::result::Result<ScopedCall<'_>, ControlError> {
        request.validate().map_err(|_| invalid_request())?;
        if let Some(child) = child {
            let Call::JobsGet(get) = &request.call else {
                return Err(invalid_request());
            };
            if !matches!(
                (child, &get.target),
                (ChildObservation::Agent(_), aw_control::JobTarget::Agent(_))
                    | (ChildObservation::Turn(_), aw_control::JobTarget::Turn(_))
            ) {
                return Err(invalid_request());
            }
        }
        if EVENT_METHODS.contains(&request.method()) && !self.has_persistent_store() {
            return Err(control_error(
                ErrorCode::Unsupported,
                "Portable Events require a persistent Store.",
                EffectState::NotStarted,
            ));
        }
        let context = self
            .scoped_context()
            .enter()
            .map_err(|error| host_error(error, EffectState::NotStarted))?;
        if self.finite_jobs.is_none()
            && matches!(
                &request.call,
                Call::JobsList(_)
                    | Call::JobsGet(aw_control::GetJobRequest {
                        target: aw_control::JobTarget::Finite(_),
                        ..
                    })
            )
        {
            return Err(control_error(
                ErrorCode::Unsupported,
                "This host has no bound finite Job owner.",
                EffectState::NotStarted,
            ));
        }
        if let Some((_, encoding, for_ack)) = request.call.stream_read() {
            if for_ack && !self.supports_finite_ack() {
                return Err(control_error(
                    ErrorCode::Unsupported,
                    "This origin has no bound finite output ACK capability.",
                    EffectState::NotStarted,
                ));
            }
            let supported = match encoding {
                StreamEncoding::Text => self.supports_finite_stream_read(context.origin),
                StreamEncoding::Base64 => self.supports_finite_binary_read(),
            };
            if !supported {
                return Err(control_error(
                    ErrorCode::Unsupported,
                    "This origin has no finite Job reader for the requested encoding.",
                    EffectState::NotStarted,
                ));
            }
        }
        Ok(context)
    }

    fn scoped_context(&self) -> ScopedCall<'_> {
        let origin = self.context();
        match &self.request_limits {
            Some(limits) => {
                origin.for_request(&limits.stop, limits.deadline, limits.charge.as_ref())
            }
            None => ScopedCall::from(&origin),
        }
    }

    fn finish(
        &self,
        request: Request,
        result: std::result::Result<ResultValue, ControlError>,
        context: ScopedCall<'_>,
    ) -> Response {
        let read = result.is_ok() && !request.call.is_mutating();
        let effect_state = match &result {
            Ok(_) if request.call.is_mutating() => EffectState::Accepted,
            Ok(_) => EffectState::NotStarted,
            Err(error) => error.effect_state,
        };
        let response = match result {
            Ok(value) => Response::success(request.id.clone(), value),
            Err(error) => Response::error(request.id.clone(), error),
        };
        if response.validate_for(&request).is_err() {
            // Never expose an invalid or oversized projection as a successful
            // result, or turn a post-acceptance projection failure into a denial.
            return Response::error(
                request.id,
                control_error(
                    ErrorCode::Internal,
                    "The original owner result cannot be represented by this control contract.",
                    effect_state,
                ),
            );
        }
        if read {
            if let Err(error) = context.check() {
                return Response::error(request.id, host_error(error, EffectState::NotStarted));
            }
        }
        response
    }

    fn context(&self) -> CallContext<'_> {
        // The strings were validated together at construction and are immutable.
        CallContext {
            caller: &self.caller,
            current_agent_ref: self.origin_agent_ref.as_str(),
            current_project_ref: &self.origin_project_ref,
            state_writer_epoch: self.state_writer_epoch,
        }
    }

    fn execute(
        &self,
        request: &Request,
        context: ScopedCall<'_>,
        child: Option<ChildObservation<'_>>,
    ) -> std::result::Result<ResultValue, ControlError> {
        let agents = self.service.agents();
        let prepare = |spec: aw_control::HarnessSpec| {
            let key = request.operation_key.as_ref().ok_or_else(invalid_request)?;
            self.service
                .harnesses()
                .prepare_with_skills(context, key.as_str(), spec, &self.harness_skills)
                .map(ResultValue::HarnessesPrepare)
                .map_err(|error| host_error(error, EffectState::Unknown))
        };
        let register = |parent: &aw_control::TurnRef,
                        condition: aw_control::sources::SourceCondition,
                        wake| {
            let handler = self
                .runtime
                .source_runtime()
                .filter(|handler| {
                    self.has_persistent_store()
                        && handler.available(
                            &self.caller,
                            self.origin_agent_ref.as_str(),
                            request.method(),
                        )
                })
                .ok_or_else(|| {
                    control_error(
                        ErrorCode::Unsupported,
                        "This host has no matching source driver.",
                        EffectState::NotStarted,
                    )
                })?;
            if parent.agent_ref() != self.origin_agent_ref.as_str() {
                return Err(control_error(
                    ErrorCode::InvalidArgument,
                    "Source Turn differs from the bound Agent.",
                    EffectState::NotStarted,
                ));
            }
            let key = request.operation_key.as_ref().ok_or_else(invalid_request)?;
            context
                .admit_port()
                .map_err(|e| host_error(e, EffectState::NotStarted))?;
            handler
                .register(
                    &self.service.store,
                    context.origin,
                    key,
                    parent,
                    &condition,
                    wake,
                )
                .map_err(|e| host_error(e, EffectState::Unknown))
        };
        let harness_available = self.service.harnesses().is_available();
        if !harness_available && needs_harness_store(request.method().as_str()) {
            return Err(control_error(
                ErrorCode::Unsupported,
                "Harness candidate custody requires a persistent Store.",
                EffectState::NotStarted,
            ));
        }
        match &request.call {
            Call::SystemDescribe(_) => {
                agents
                    .get(context, ".")
                    .map_err(|error| host_error(error, EffectState::NotStarted))?;
                let mut description = SystemDescription::baseline(self.origin_agent_ref.clone());
                if self.has_persistent_store() {
                    let watch_available = !self.directory_watch_subscriptions
                        || self.can_read_file_changes(None).unwrap_or(false);
                    description.capabilities.methods.extend(
                        EVENT_METHODS
                            .into_iter()
                            .filter(|m| {
                                *m != aw_control::Method::EventsSubscribe || watch_available
                            })
                            .map(|m| m.as_str().to_owned()),
                    );
                }
                if let Some(runtime) = self
                    .runtime
                    .source_runtime()
                    .filter(|_| self.has_persistent_store())
                {
                    for method in [aw_control::Method::Alarm, aw_control::Method::FsWatch] {
                        if runtime.available(&self.caller, self.origin_agent_ref.as_str(), method) {
                            description
                                .capabilities
                                .methods
                                .push(method.as_str().into());
                        }
                    }
                }
                if !harness_available {
                    description
                        .capabilities
                        .methods
                        .retain(|method| !needs_harness_store(method));
                }
                if self.supports_turn_timeline() || self.supports_finite_list() {
                    description
                        .capabilities
                        .methods
                        .push(aw_control::Method::JobsList.as_str().into());
                }
                if self.supports_finite_ack() {
                    description
                        .capabilities
                        .methods
                        .push(aw_control::Method::JobsAck.as_str().into());
                }
                if self.supports_finite_send() {
                    description
                        .capabilities
                        .methods
                        .push(aw_control::Method::JobsSend.as_str().into());
                }
                if self.supports_finite_stream_read(context.origin) {
                    description
                        .capabilities
                        .methods
                        .push(aw_control::Method::JobsRead.as_str().into());
                }
                if self.sandbox_list {
                    description
                        .capabilities
                        .methods
                        .push(aw_control::Method::SandboxesList.as_str().to_owned());
                }
                if self.creator.is_some() {
                    description
                        .capabilities
                        .methods
                        .push(aw_control::Method::AgentsCreate.as_str().to_owned());
                }
                if self.harness_activator.is_some() && harness_available {
                    description
                        .capabilities
                        .methods
                        .push(aw_control::Method::HarnessesActivate.as_str().to_owned());
                }
                if self.closer.is_some() {
                    description
                        .capabilities
                        .methods
                        .push(aw_control::Method::AgentsClose.as_str().to_owned());
                }
                Ok(ResultValue::SystemDescribe(description))
            }
            Call::SandboxesList(params) => {
                if !self.sandbox_list {
                    return Err(control_error(
                        ErrorCode::Unsupported,
                        "This host has not enabled Sandbox listing.",
                        EffectState::NotStarted,
                    ));
                }
                self.service
                    .sandboxes()
                    .list(context, params)
                    .map(ResultValue::SandboxesList)
                    .map_err(|error| host_error(error, EffectState::NotStarted))
            }
            Call::AgentsGet(params) => agents
                .get(context, params.agent_ref.as_str())
                .and_then(agent_view)
                .map(ResultValue::AgentsGet)
                .map_err(|error| host_error(error, EffectState::NotStarted)),
            Call::AgentsList(params) => {
                let snapshots = agents
                    .list(
                        context,
                        Some(params.project_ref.as_str()),
                        params.after.as_ref().map(AgentRef::as_str),
                        usize::from(params.limit),
                    )
                    .map_err(|error| host_error(error, EffectState::NotStarted))?;
                let agents = snapshots
                    .into_iter()
                    .map(agent_view)
                    .collect::<Result<Vec<_>>>()
                    .map_err(|error| host_error(error, EffectState::NotStarted))?;
                // A full page supplies a continuation, not a promise that more
                // visible rows exist. The next authorized page can be empty.
                let next_after = if agents.len() == usize::from(params.limit) {
                    agents.last().map(|agent| agent.agent_ref.clone())
                } else {
                    None
                };
                Ok(ResultValue::AgentsList(aw_control::AgentPage {
                    project_ref: params.project_ref.clone(),
                    agents,
                    next_after,
                }))
            }
            Call::AgentsCreate(params) => {
                let creator = self.creator.as_ref().ok_or_else(|| {
                    control_error(
                        ErrorCode::Unsupported,
                        "This host has no bound Agent creation capability.",
                        EffectState::NotStarted,
                    )
                })?;
                let key = request.operation_key.as_ref().ok_or_else(invalid_request)?;
                if params.harness_revision.is_some() && !creator.supports_initial_harness() {
                    return Err(control_error(
                        ErrorCode::Unsupported,
                        "This creator does not support initial harness selection. Use operations.get for prior receipts.",
                        EffectState::NotStarted,
                    ));
                }
                let creation = create_request(params);
                context
                    .admit_port()
                    .map_err(|e| host_error(e, EffectState::NotStarted))?;
                let snapshot = creator
                    .create(key.as_str(), creation)
                    .map_err(|error| host_error(error, EffectState::Unknown))?;
                let destination = params
                    .destination_project()
                    .unwrap_or(&self.origin_project_ref);
                if snapshot.project_ref != destination {
                    return Err(control_error(
                        ErrorCode::Internal,
                        "The created Agent belongs to an unexpected Project.",
                        EffectState::Accepted,
                    ));
                }
                agent_view(snapshot)
                    .map(ResultValue::AgentsCreate)
                    .map_err(|error| host_error(error, EffectState::Accepted))
            }
            Call::AgentsClose(_) => Err(control_error(
                ErrorCode::Unsupported,
                "Agent close requires asynchronous dispatch.",
                EffectState::NotStarted,
            )),
            Call::AgentsEdit(params) => agents
                .edit(
                    context,
                    params.agent_ref.as_str(),
                    params.expected_revision.get(),
                    &params.title,
                )
                .and_then(agent_view)
                .map(ResultValue::AgentsEdit)
                .map_err(|error| host_error(error, EffectState::Unknown)),
            Call::AgentsAdmission(params) => agents
                .admission(
                    context,
                    params.agent_ref.as_str(),
                    match params.state {
                        aw_control::AgentAdmission::Open => aw_store::AgentAdmission::Open,
                        aw_control::AgentAdmission::Held => aw_store::AgentAdmission::Held,
                    },
                    Some(params.expected_revision.get()),
                )
                .and_then(agent_view)
                .map(ResultValue::AgentsAdmission)
                .map_err(|error| host_error(error, EffectState::Unknown)),
            Call::AgentsAccessList(params) => agents
                .access_list(context, params.agent_ref.as_str())
                .and_then(|snapshot| agent_access_view(params.agent_ref.clone(), snapshot))
                .map(ResultValue::AgentsAccessList)
                .map_err(|error| host_error(error, EffectState::NotStarted)),
            Call::AgentsAccessSet(params) => agents
                .access_set(
                    context,
                    params.agent_ref.as_str(),
                    params.principal_ref.as_str(),
                    params.permissions.map(store_permissions),
                    params.expected_revision.get(),
                )
                .and_then(agent_view)
                .map(ResultValue::AgentsAccessSet)
                .map_err(|error| host_error(error, EffectState::Unknown)),
            Call::InputsList(params) => self
                .service
                .inputs(self.runtime.as_ref())
                .plan(context, params.agent_ref.as_str())
                .and_then(input_plan_view)
                .map(ResultValue::InputsList)
                .map_err(|error| host_error(error, EffectState::NotStarted)),
            Call::InputsRead(params) => self
                .service
                .inputs(self.runtime.as_ref())
                .read(
                    context,
                    params.agent_ref.as_str(),
                    params.id.as_str(),
                    params.expected_revision.get(),
                    params.offset,
                    params.limit,
                )
                .and_then(input_text)
                .map(ResultValue::InputsRead)
                .map_err(|error| host_error(error, EffectState::NotStarted)),
            Call::InputsAdd(params) => {
                let key = request.operation_key.as_ref().ok_or_else(invalid_request)?;
                let items = params
                    .items
                    .iter()
                    .map(|item| aw_store::AgentInputAdd {
                        text: item.text.clone(),
                        intent: store_input_intent(&item.intent),
                        before: item.before.as_ref().map(|id| id.as_str().to_owned()),
                        after: item.after.as_ref().map(|id| id.as_str().to_owned()),
                    })
                    .collect::<Vec<_>>();
                self.service
                    .inputs(self.runtime.as_ref())
                    .add_keyed(
                        context,
                        key.as_str(),
                        params.agent_ref.as_str(),
                        &items,
                        params.expected_revision.get(),
                    )
                    .and_then(input_mutation_receipt)
                    .map(ResultValue::InputsAdd)
                    .map_err(|error| host_error(error, EffectState::Unknown))
            }
            Call::InputsEdit(params) => {
                let key = request.operation_key.as_ref().ok_or_else(invalid_request)?;
                let edit = aw_store::AgentInputEdit {
                    text: params.edit.text.clone(),
                    intent: params.edit.intent.as_ref().map(store_input_intent),
                    before: params.edit.before.as_ref().map(|id| id.as_str().to_owned()),
                    after: params.edit.after.as_ref().map(|id| id.as_str().to_owned()),
                };
                self.service
                    .inputs(self.runtime.as_ref())
                    .edit_keyed(
                        context,
                        key.as_str(),
                        params.agent_ref.as_str(),
                        params.id.as_str(),
                        edit,
                        params.expected_revision.get(),
                    )
                    .and_then(input_mutation_receipt)
                    .map(ResultValue::InputsEdit)
                    .map_err(|error| host_error(error, EffectState::Unknown))
            }
            Call::InputsDelete(params) => {
                let key = request.operation_key.as_ref().ok_or_else(invalid_request)?;
                let ids = params
                    .ids
                    .iter()
                    .map(|id| id.as_str().to_owned())
                    .collect::<Vec<_>>();
                self.service
                    .inputs(self.runtime.as_ref())
                    .delete_keyed(
                        context,
                        key.as_str(),
                        params.agent_ref.as_str(),
                        &ids,
                        params.expected_revision.get(),
                    )
                    .and_then(input_mutation_receipt)
                    .map(ResultValue::InputsDelete)
                    .map_err(|error| host_error(error, EffectState::Unknown))
            }
            Call::InputsSend(params) => {
                let key = request.operation_key.as_ref().ok_or_else(invalid_request)?;
                let ids = params.ids.as_ref().map(|ids| {
                    ids.iter()
                        .map(|id| id.as_str().to_owned())
                        .collect::<Vec<_>>()
                });
                self.service
                    .inputs(self.runtime.as_ref())
                    .send_keyed(
                        context,
                        key.as_str(),
                        params.agent_ref.as_str(),
                        ids.as_deref(),
                        params.expected_revision.get(),
                    )
                    .and_then(input_mutation_receipt)
                    .map(ResultValue::InputsSend)
                    .map_err(|error| host_error(error, EffectState::Unknown))
            }
            Call::HarnessesActivate(params) => {
                let activator = self.harness_activator.as_ref().ok_or_else(|| {
                    control_error(
                        ErrorCode::Unsupported,
                        "This host has no bound native harness activation capability.",
                        EffectState::NotStarted,
                    )
                })?;
                let key = request.operation_key.as_ref().ok_or_else(invalid_request)?;
                context
                    .admit_port()
                    .map_err(|e| host_error(e, EffectState::NotStarted))?;
                activator
                    .activate(key.as_str(), params)
                    .map(ResultValue::HarnessesActivate)
                    .map_err(|error| host_error(error, EffectState::Unknown))
            }
            Call::HarnessesPrepare(params) => prepare((**params).clone().into()),
            Call::HarnessesPrepareDerived(params) => prepare((**params).clone().into()),
            Call::HarnessesList(params) => self
                .service
                .harnesses()
                .list(context, params)
                .map(ResultValue::HarnessesList)
                .map_err(|error| host_error(error, EffectState::NotStarted)),
            Call::HarnessesGet(params) => self
                .service
                .harnesses()
                .get(context, params.revision.as_str())
                .map(|revision| ResultValue::HarnessesGet(Box::new(revision)))
                .map_err(|error| host_error(error, EffectState::NotStarted)),
            Call::HarnessesDiff(params) => self
                .service
                .harnesses()
                .diff(context, params.before.as_str(), params.after.as_str())
                .map(|diff| {
                    ResultValue::HarnessesDiff(aw_control::DiffHarnessResult {
                        before: params.before.clone(),
                        after: params.after.clone(),
                        diff,
                    })
                })
                .map_err(|error| host_error(error, EffectState::NotStarted)),
            Call::JobsSend(_) => Err(control_error(
                ErrorCode::Unsupported,
                "Process input requires asynchronous dispatch.",
                EffectState::NotStarted,
            )),
            Call::JobsListTurns(params) => {
                if !self.turn_history {
                    return Err(control_error(
                        ErrorCode::Unsupported,
                        "This endpoint does not offer the bound Agent's Turn timeline.",
                        EffectState::NotStarted,
                    ));
                }
                self.jobs()
                    .list_turns(context, params)
                    .map(|page| ResultValue::JobsList(page.into()))
                    .map_err(|error| host_error(error, EffectState::NotStarted))
            }
            Call::JobsList(params) => self
                .jobs()
                .list(context, params)
                .map(|page| ResultValue::JobsList(page.into()))
                .map_err(|error| host_error(error, EffectState::NotStarted)),
            Call::JobsAck(params) => {
                let key = request.operation_key.as_ref().ok_or_else(invalid_request)?;
                self.jobs()
                    .ack(context, key, params)
                    .map(Box::new)
                    .map(ResultValue::JobsAck)
                    .map_err(|error| host_error(error, EffectState::Unknown))
            }
            Call::JobsRead(_) | Call::JobsReadDelivery(_) | Call::JobsReadBinary { .. } => {
                let (params, encoding, for_ack) =
                    request.call.stream_read().ok_or_else(invalid_request)?;
                self.jobs().read_page(context, params, encoding, for_ack)
                    .map(ResultValue::JobsRead)
                    .map_err(|error| match error {
                        Error::Protocol(_) if !for_ack => control_error(
                            ErrorCode::InvalidArgument,
                            match encoding {
                                StreamEncoding::Text => "Select a Process or Graph node, an available stream, and a retained byte range containing complete UTF-8 text.",
                                StreamEncoding::Base64 => "Select a Process or Graph node, an available stream, and a retained byte range.",
                            },
                            EffectState::NotStarted,
                        ),
                        other => host_error(other, if for_ack { EffectState::Unknown } else { EffectState::NotStarted }),
                    })
            }
            Call::JobsGet(params) if params.wait_ms > 0 => Err(control_error(
                ErrorCode::Unsupported,
                "Bounded job waits require asynchronous dispatch.",
                EffectState::NotStarted,
            )),
            Call::JobsGet(params) => self
                .jobs()
                .snapshot_now(context, params, aw_store::SnapshotContent::Full, child)
                .map(ResultValue::JobsGet)
                .map_err(|error| host_error(error, EffectState::NotStarted)),
            Call::Alarm(params) => register(
                &params.turn,
                aw_control::sources::SourceCondition::Alarm {
                    at: params.at.get(),
                },
                params.wake,
            )
            .map(ResultValue::Alarm),
            Call::FsWatch(params) => {
                register(&params.turn, params.watch.clone().into(), params.wake)
                    .map(ResultValue::FsWatch)
            }
            Call::EventsSubscribe(params) => {
                let events = self
                    .service
                    .events_with_runtime(self.runtime.event_runtime());
                let key = request.operation_key.as_ref().ok_or_else(invalid_request)?;
                if self.directory_watch_subscriptions {
                    events
                        .subscribe_directory_watch(context, key, params)
                        .map_err(|error| {
                            let effect = match error {
                                Error::Denied(_) | Error::Conflict(_) => EffectState::NotStarted,
                                _ => EffectState::Unknown,
                            };
                            host_error(error, effect)
                        })
                } else {
                    events
                        .subscribe(context, key, params)
                        .map_err(|error| host_error(error, EffectState::Unknown))
                }
                .map(|receipt| ResultValue::EventsSubscribe(Box::new(receipt)))
            }
            Call::EventsPublish(params) => self
                .service
                .events_with_runtime(self.runtime.event_runtime())
                .publish(
                    context,
                    request.operation_key.as_ref().ok_or_else(invalid_request)?,
                    params,
                )
                .map(|receipt| ResultValue::EventsPublish(Box::new(receipt)))
                .map_err(|e| host_error(e, EffectState::Unknown)),
            Call::EventsRead(_) => Err(control_error(
                ErrorCode::Unsupported,
                "Event reads require asynchronous dispatch.",
                EffectState::NotStarted,
            )),
            Call::OperationsGet(params) => {
                // A read error makes no claim about the original mutation's effects.
                let operation = self
                    .service
                    .operations()
                    .get(context, params.operation_key.as_str())
                    .and_then(|receipt| receipt.map(operation_view).transpose())
                    .map_err(|error| host_error(error, EffectState::NotStarted))?;
                Ok(ResultValue::OperationsGet(aw_control::OperationLookup {
                    operation_key: params.operation_key.clone(),
                    operation,
                }))
            }
            Call::AgentsSend(params) => {
                let key = request.operation_key.as_ref().ok_or_else(invalid_request)?;
                if let Some(send) = self.foreground_send.as_deref() {
                    if params.agent_ref != self.origin_agent_ref {
                        return Err(control_error(
                            ErrorCode::Unsupported,
                            "Foreground sends require the bound Agent.",
                            EffectState::NotStarted,
                        ));
                    }
                    let call = context
                        .enter()
                        .map_err(|e| host_error(e, EffectState::NotStarted))?;
                    let start = agents
                        .prepare_send(
                            call,
                            self.origin_agent_ref(),
                            key.as_str(),
                            &params.text,
                            params.expected_revision.map(DecimalU64::get),
                        )
                        .map_err(foreground_prepare_error)?;
                    return send(self.runtime.as_ref(), call, start)
                        .map(|receipt| ResultValue::AgentsSend(receipt.into()))
                        .map_err(foreground_admission_error);
                }
                agents
                    .send(
                        context,
                        key.as_str(),
                        params.agent_ref.as_str(),
                        &params.text,
                        params.expected_revision.map(DecimalU64::get),
                        self.runtime.as_ref(),
                    )
                    .map(InputSubmission::from)
                    .map(ResultValue::AgentsSend)
                    .map_err(|error| host_error(error, EffectState::Unknown))
            }
            Call::JobsCancel(params) => {
                let key = request.operation_key.as_ref().ok_or_else(invalid_request)?;
                let jobs = self.jobs();
                match &params.target {
                    aw_control::CancellableJobRef::Turn(turn) => {
                        let revision = params.expected_revision.map(DecimalU64::get);
                        if let Some(cancel) = self
                            .foreground_cancel
                            .as_ref()
                            .filter(|_| turn.agent_ref() == self.origin_agent_ref())
                        {
                            return self
                                .cancel_foreground(context, key, turn, revision, cancel.as_ref())
                                .map(ResultValue::JobsCancel);
                        }
                        jobs.cancel(
                            context,
                            key.as_str(),
                            turn.as_str(),
                            revision,
                            self.runtime.as_ref(),
                        )
                        .and_then(|receipt| cancel_receipt(turn.agent_ref(), receipt))
                    }
                    aw_control::CancellableJobRef::Source(job) => {
                        if let Some(selection) = self.source_cancellation {
                            return self
                                .cancel_selected_source(
                                    selection,
                                    context,
                                    key,
                                    job,
                                    params.expected_revision.map(DecimalU64::get),
                                )
                                .map(ResultValue::JobsCancel);
                        }
                        jobs.cancel_source(context, key.as_str(), job, params.expected_revision)
                    }
                    aw_control::CancellableJobRef::Finite(job) => jobs.cancel_finite(
                        context,
                        key.as_str(),
                        job,
                        params.expected_revision.map(DecimalU64::get),
                    ),
                }
                .map(ResultValue::JobsCancel)
                .map_err(|error| host_error(error, EffectState::Unknown))
            }
        }
    }
}

pub(super) fn agent_view(snapshot: aw_store::AgentSnapshot) -> Result<AgentView> {
    Ok(AgentView {
        agent_ref: AgentRef::new(snapshot.canonical_ref)
            .map_err(|_| Error::Storage("original Agent has an invalid canonical ref"))?,
        title: snapshot.title,
        revision: snapshot.rev.into(),
        lifecycle: match snapshot.lifecycle {
            aw_store::AgentLifecycle::Open => aw_control::AgentLifecycle::Open,
            aw_store::AgentLifecycle::Closing => aw_control::AgentLifecycle::Closing,
            aw_store::AgentLifecycle::Closed => aw_control::AgentLifecycle::Closed,
        },
        admission: match snapshot.admission {
            aw_store::AgentAdmission::Open => aw_control::AgentAdmission::Open,
            aw_store::AgentAdmission::Held => aw_control::AgentAdmission::Held,
        },
        active_turn: snapshot.active_turn.map(Into::into),
        permissions: public_permissions(snapshot.caller_permissions),
    })
}

fn public_permissions(permissions: aw_store::AgentPermissions) -> aw_control::AgentPermissions {
    aw_control::AgentPermissions {
        view: permissions.view,
        contribute: permissions.contribute,
        submit: permissions.submit,
        control: permissions.control,
        derive: permissions.derive,
        share: permissions.share,
        manage: permissions.manage,
    }
}

fn store_permissions(permissions: aw_control::AgentPermissions) -> aw_store::AgentPermissions {
    aw_store::AgentPermissions {
        view: permissions.view,
        contribute: permissions.contribute,
        submit: permissions.submit,
        control: permissions.control,
        derive: permissions.derive,
        share: permissions.share,
        manage: permissions.manage,
    }
}

fn agent_access_view(
    agent_ref: AgentRef,
    snapshot: aw_store::AgentAccessSnapshot,
) -> Result<aw_control::AgentAccessView> {
    let entries = snapshot
        .entries
        .into_iter()
        .map(|entry| {
            Ok(aw_control::AgentAccessEntry {
                principal_ref: aw_control::PrincipalRef::new(entry.principal_ref).map_err(
                    |_| Error::Storage("original Agent grant has an invalid principal ref"),
                )?,
                kind: match entry.principal_kind.as_str() {
                    "user" => aw_control::PrincipalKind::User,
                    "group" => aw_control::PrincipalKind::Group,
                    _ => {
                        return Err(Error::Storage(
                            "original Agent grant has an invalid principal kind",
                        ))
                    }
                },
                permissions: public_permissions(entry.permissions),
                grant_revision: entry.grant_revision.into(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(aw_control::AgentAccessView {
        agent_ref,
        owner_ref: aw_control::PrincipalRef::new(snapshot.owner_ref)
            .map_err(|_| Error::Storage("original Agent owner has an invalid principal ref"))?,
        entries,
        revision: snapshot.rev.into(),
        acl_revision: snapshot.acl_rev.into(),
        permissions: public_permissions(snapshot.caller_permissions),
    })
}

fn job_lookup(
    execution_ref: &aw_control::TurnRef,
    view: Option<aw_store::AgentTurnView>,
) -> Result<aw_control::JobLookup> {
    let observation = view
        .map(|view| {
            if view.execution_ref != execution_ref.as_str() {
                return Err(Error::Storage(
                    "original Turn observation has a different ref",
                ));
            }
            Ok(aw_control::TurnObservation {
                status: match view.status {
                    aw_store::TurnStatus::Running => aw_control::TurnStatus::Running,
                    aw_store::TurnStatus::Completed => aw_control::TurnStatus::Completed,
                    aw_store::TurnStatus::Failed => aw_control::TurnStatus::Failed,
                    aw_store::TurnStatus::Cancelled => aw_control::TurnStatus::Cancelled,
                    aw_store::TurnStatus::Incomplete => aw_control::TurnStatus::Incomplete,
                    aw_store::TurnStatus::Interrupted => aw_control::TurnStatus::Interrupted,
                },
                attachment: match view.attachment {
                    aw_store::TurnAttachment::Pending => aw_control::TurnAttachment::Pending,
                    aw_store::TurnAttachment::Attached => aw_control::TurnAttachment::Attached,
                    aw_store::TurnAttachment::Conflict => aw_control::TurnAttachment::Conflict,
                    aw_store::TurnAttachment::Unattached => aw_control::TurnAttachment::Unattached,
                },
                provider_dispatch_unknown: view.provider_dispatch_unknown,
                result: view.result.map(|result| aw_control::TurnResult {
                    answer: result.answer,
                    answer_truncated: result.answer_truncated,
                    needs_reconciliation: result.needs_reconciliation,
                }),
            })
        })
        .transpose()?;
    Ok(aw_control::JobLookup {
        execution_ref: execution_ref.clone(),
        observation,
    })
}

pub(super) fn job_snapshot(
    outcome: aw_store::ObservationOutcome,
) -> Result<aw_control::JobSnapshot> {
    use aw_control::{JobSnapshot, JobSnapshotValue, JobVersion};
    let version =
        |value| JobVersion::new(value).map_err(|_| Error::Storage("invalid stored job version"));
    Ok(match outcome {
        aw_store::ObservationOutcome::Snapshot { cursor, value } => {
            let value = match value {
                aw_store::ObservationValue::Source(job) => JobSnapshotValue::Source { job },
                aw_store::ObservationValue::Agent {
                    agent,
                    activity,
                    selected_harness,
                } => JobSnapshotValue::Agent {
                    agent: agent_view(agent)?,
                    activity,
                    selected_harness,
                },
                aw_store::ObservationValue::Turn {
                    execution_ref,
                    observation,
                    activity,
                    admitted_harness,
                } => {
                    let reference = aw_control::TurnRef::new(execution_ref)
                        .map_err(|_| Error::Storage("invalid stored Turn ref"))?;
                    JobSnapshotValue::Turn {
                        job: job_lookup(&reference, observation)?,
                        activity,
                        admitted_harness,
                    }
                }
            };
            JobSnapshot::Snapshot {
                version: version(cursor)?,
                value,
            }
        }
        aw_store::ObservationOutcome::Unchanged { cursor } => JobSnapshot::Unchanged {
            version: version(cursor)?,
        },
        aw_store::ObservationOutcome::Stale => JobSnapshot::Stale,
    })
}

fn store_input_intent(intent: &aw_control::InputIntent) -> aw_store::AgentInputIntent {
    match intent {
        aw_control::InputIntent::Followup { after } => aw_store::AgentInputIntent::Followup {
            after: after.map(DecimalU64::get),
        },
        aw_control::InputIntent::Steer { turn } => {
            aw_store::AgentInputIntent::Steer { turn: turn.get() }
        }
        aw_control::InputIntent::Interrupt { turn } => {
            aw_store::AgentInputIntent::Interrupt { turn: turn.get() }
        }
    }
}

fn public_input_intent(intent: aw_store::AgentInputIntent) -> aw_control::InputIntent {
    match intent {
        aw_store::AgentInputIntent::Followup { after } => aw_control::InputIntent::Followup {
            after: after.map(Into::into),
        },
        aw_store::AgentInputIntent::Steer { turn } => {
            aw_control::InputIntent::Steer { turn: turn.into() }
        }
        aw_store::AgentInputIntent::Interrupt { turn } => {
            aw_control::InputIntent::Interrupt { turn: turn.into() }
        }
    }
}

fn input_id(value: String) -> Result<aw_control::InputId> {
    aw_control::InputId::new(value)
        .map_err(|_| Error::Storage("original Input has an invalid identifier"))
}

fn input_plan_view(plan: aw_store::AgentInputPlanView) -> Result<aw_control::InputPlanView> {
    Ok(aw_control::InputPlanView {
        agent_ref: AgentRef::new(plan.agent_ref)
            .map_err(|_| Error::Storage("original Input plan has an invalid Agent ref"))?,
        revision: plan.revision.into(),
        items: plan
            .items
            .into_iter()
            .map(|item| {
                Ok(aw_control::InputSummary {
                    id: input_id(item.id)?,
                    intent: public_input_intent(item.intent),
                })
            })
            .collect::<Result<Vec<_>>>()?,
    })
}

fn input_text(value: aw_store::AgentInputText) -> Result<aw_control::InputText> {
    Ok(aw_control::InputText {
        agent_ref: AgentRef::new(value.agent_ref)
            .map_err(|_| Error::Storage("original Input has an invalid Agent ref"))?,
        id: input_id(value.id)?,
        revision: value.revision.into(),
        offset: value.offset,
        total_bytes: value.total_bytes,
        text: value.text,
        next_offset: value.next_offset,
    })
}

fn input_mutation_receipt(
    value: aw_store::AgentInputMutationReceipt,
) -> Result<aw_control::InputMutationReceipt> {
    Ok(aw_control::InputMutationReceipt {
        agent_ref: AgentRef::new(value.agent_ref)
            .map_err(|_| Error::Storage("original Input receipt has an invalid Agent ref"))?,
        request_id: value.request_id,
        operation: match value.operation {
            aw_store::AgentInputMutationOperation::Add => aw_control::InputOperation::Add,
            aw_store::AgentInputMutationOperation::Edit => aw_control::InputOperation::Edit,
            aw_store::AgentInputMutationOperation::Delete => aw_control::InputOperation::Delete,
            aw_store::AgentInputMutationOperation::Send => aw_control::InputOperation::Send,
        },
        state: match value.state {
            aw_store::AgentInputMutationState::Prepared => aw_control::InputMutationState::Prepared,
            aw_store::AgentInputMutationState::Applied => aw_control::InputMutationState::Applied,
            aw_store::AgentInputMutationState::Rejected => aw_control::InputMutationState::Rejected,
            aw_store::AgentInputMutationState::Unknown => aw_control::InputMutationState::Unknown,
        },
        resulting_revision: value.resulting_revision.map(Into::into),
        input_ids: value
            .input_ids
            .into_iter()
            .map(input_id)
            .collect::<Result<Vec<_>>>()?,
    })
}

// The entire harness facet reads or writes original durable candidate custody.
fn needs_harness_store(method: &str) -> bool {
    method.starts_with("harnesses.")
}

fn send_operation(
    agent_ref: String,
    receipt: aw_store::ActorQueueView,
) -> Result<aw_control::SendOperation> {
    Ok(aw_control::SendOperation {
        agent_ref: AgentRef::new(agent_ref)
            .map_err(|_| Error::Storage("original operation has an invalid Agent ref"))?,
        receipt: receipt.into(),
    })
}

fn operation_view(receipt: aw_store::HostOperationReceipt) -> Result<aw_control::OperationView> {
    match receipt {
        aw_store::HostOperationReceipt::Send { agent_ref, receipt } => {
            send_operation(agent_ref, receipt).map(aw_control::OperationView::AgentsSend)
        }
        aw_store::HostOperationReceipt::Cancel { agent_ref, receipt } => {
            cancel_receipt(&agent_ref, receipt).map(aw_control::OperationView::JobsCancel)
        }
        aw_store::HostOperationReceipt::FiniteAck(receipt) => {
            Ok(aw_control::OperationView::JobsAck(receipt))
        }
        aw_store::HostOperationReceipt::FiniteSend(receipt) => {
            Ok(aw_control::OperationView::JobsSend(receipt))
        }
        aw_store::HostOperationReceipt::FiniteCancel(receipt) => {
            Ok(aw_control::OperationView::JobsCancel(receipt))
        }
        aw_store::HostOperationReceipt::SourceCancel { request_id, job } => job
            .into_cancel_receipt(request_id)
            .map(aw_control::OperationView::JobsCancel),
        aw_store::HostOperationReceipt::SourceRegister(job) => Ok(match &job.condition {
            aw_control::sources::SourceCondition::Alarm { .. } => {
                aw_control::OperationView::Alarm(job)
            }
            aw_control::sources::SourceCondition::File(_)
            | aw_control::sources::SourceCondition::Changes(_) => {
                aw_control::OperationView::FsWatch(job)
            }
        }),
        aw_store::HostOperationReceipt::EventsSubscribe(update) => {
            Ok(aw_control::OperationView::EventsSubscribe(update))
        }
        aw_store::HostOperationReceipt::EventsPublish(publication) => {
            Ok(aw_control::OperationView::EventsPublish(publication))
        }
        aw_store::HostOperationReceipt::HarnessPrepare(receipt) => {
            Ok(aw_control::OperationView::HarnessesPrepare(receipt))
        }
        aw_store::HostOperationReceipt::HarnessActivate(receipt) => {
            Ok(aw_control::OperationView::HarnessesActivate(receipt))
        }
        aw_store::HostOperationReceipt::Inputs(receipt) => {
            let receipt = input_mutation_receipt(receipt)?;
            Ok(match receipt.operation {
                aw_control::InputOperation::Add => aw_control::OperationView::InputsAdd(receipt),
                aw_control::InputOperation::Edit => aw_control::OperationView::InputsEdit(receipt),
                aw_control::InputOperation::Delete => {
                    aw_control::OperationView::InputsDelete(receipt)
                }
                aw_control::InputOperation::Send => aw_control::OperationView::InputsSend(receipt),
            })
        }
        aw_store::HostOperationReceipt::Create(receipt) => Ok(
            aw_control::OperationView::AgentsCreate(aw_control::CreateAgentReceipt {
                request_id: receipt.request_id,
                initial_input: receipt.initial_input,
                state: match receipt.state {
                    aw_store::AgentCreateState::Prepared => aw_control::AgentCreateState::Prepared,
                    aw_store::AgentCreateState::Applied => aw_control::AgentCreateState::Applied,
                    aw_store::AgentCreateState::Rejected => aw_control::AgentCreateState::Rejected,
                    aw_store::AgentCreateState::Unknown => aw_control::AgentCreateState::Unknown,
                },
                agent_ref: receipt
                    .agent_ref
                    .map(AgentRef::new)
                    .transpose()
                    .map_err(|_| Error::Storage("original creation has an invalid Agent ref"))?,
            }),
        ),
    }
}

fn create_request(request: &aw_control::CreateAgentRequest) -> aw_store::AgentCreateRequest {
    aw_store::AgentCreateRequest {
        harness_revision: request.harness_revision.clone(),
        from: request
            .from
            .as_ref()
            .map(|reference| reference.as_str().to_owned()),
        project: request
            .project_ref
            .as_ref()
            .map(|reference| reference.as_str().to_owned()),
        title: request.title.clone(),
        task: request.task.clone(),
        access: match &request.access {
            aw_control::AgentCreateAccess::Private => aw_store::AgentCreateAccess::Private,
            aw_control::AgentCreateAccess::Inherit => aw_store::AgentCreateAccess::Inherit,
            aw_control::AgentCreateAccess::Custom(grants) => aw_store::AgentCreateAccess::Custom(
                grants
                    .iter()
                    .map(|grant| aw_store::AgentCreateAccessGrant {
                        principal: grant.principal_ref.as_str().to_owned(),
                        permissions: store_permissions(grant.permissions),
                    })
                    .collect(),
            ),
        },
        sandbox: match &request.sandbox {
            aw_control::AgentSandboxSelection::Auto => aw_store::AgentSandboxSelection::Auto,
            aw_control::AgentSandboxSelection::Existing(reference) => {
                aw_store::AgentSandboxSelection::Existing(reference.as_str().to_owned())
            }
        },
    }
}

fn cancel_receipt(agent_ref: &str, receipt: aw_store::AgentCancelReceipt) -> Result<CancelReceipt> {
    let target = aw_control::TurnRef::new(format!("{agent_ref}/t:{}", receipt.turn_id))
        .map_err(|_| Error::Storage("invalid stored cancellation target"))?
        .into();
    Ok(CancelReceipt {
        request_id: receipt.request_id,
        target,
        state: match receipt.state {
            aw_store::ActorControlState::Prepared => aw_control::ControlState::Prepared,
            aw_store::ActorControlState::Applied => aw_control::ControlState::Applied,
            aw_store::ActorControlState::Rejected => aw_control::ControlState::Rejected,
            aw_store::ActorControlState::Unknown => aw_control::ControlState::Unknown,
            aw_store::ActorControlState::Inspected => aw_control::ControlState::Inspected,
        },
    })
}

fn control_error(
    code: ErrorCode,
    message: &'static str,
    effect_state: EffectState,
) -> ControlError {
    // Only bounded, static host messages cross the transport. Native error text
    // may contain private storage or provider details and is never reflected.
    ControlError {
        code,
        message: message.to_owned(),
        effect_state,
    }
}

fn invalid_request() -> ControlError {
    control_error(
        ErrorCode::InvalidArgument,
        "Invalid or unsupported control request fields.",
        EffectState::NotStarted,
    )
}

// A preparation conflict can identify unresolved custody for this key. Once the
// original owner is entered, it distinguishes refusals from uncertain handoffs.
fn foreground_prepare_error(error: Error) -> ControlError {
    let effect = match error {
        Error::Denied(_)
        | Error::Protocol(_)
        | Error::Limit(_)
        | Error::Cancelled
        | Error::Timeout => EffectState::NotStarted,
        _ => EffectState::Unknown,
    };
    host_error(error, effect)
}

fn foreground_admission_error(error: Error) -> ControlError {
    let effect = match error {
        Error::Denied(_)
        | Error::Conflict(_)
        | Error::Unavailable(_)
        | Error::Cancelled
        | Error::Timeout => EffectState::NotStarted,
        _ => EffectState::Unknown,
    };
    host_error(error, effect)
}

fn host_error(error: Error, effect_state: EffectState) -> ControlError {
    let (code, message) = match error {
        Error::Denied(_) => (
            ErrorCode::PermissionDenied,
            "The operation is not permitted in the current Agent scope.",
        ),
        Error::Conflict(_) => (
            ErrorCode::Conflict,
            "The target, revision or original operation custody conflicts; inspect before retrying.",
        ),
        Error::Limit(_) => (
            ErrorCode::LimitExceeded,
            "The operation exceeds a supported owner or data bound.",
        ),
        Error::Unavailable(_) => (
            ErrorCode::Unavailable,
            "A required exact native resource is unavailable.",
        ),
        Error::Config(_) | Error::Protocol(_) => (
            ErrorCode::InvalidArgument,
            "The native Agent operation is invalid.",
        ),
        Error::Cancelled if effect_state == EffectState::NotStarted => (
            ErrorCode::Unavailable,
            "The host request was cancelled.",
        ),
        Error::Timeout if effect_state == EffectState::NotStarted => (
            ErrorCode::Unavailable,
            "The host request deadline expired.",
        ),
        _ if effect_state == EffectState::Unknown => (
            ErrorCode::UnknownOutcome,
            "The operation outcome is unavailable; inspect original custody before retrying.",
        ),
        _ => (
            ErrorCode::Unavailable,
            "The authoritative owner state is unavailable.",
        ),
    };
    control_error(code, message, effect_state)
}
