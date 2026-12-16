//! Agent publication and close composition using the original host owners.
//!
//! The Store remains the durable lifecycle and creation-custody owner. Hosts
//! provide their existing activation route and close controller; the service
//! does not construct a second Agent runtime or infer execution authority from
//! a request.

use super::{Agents, CallContext, ScopedCall};
use aw_agent_core::{Error, PrincipalId, Result};
use aw_store::{
    AgentCreateContext, AgentCreateRequest, AgentLifecycle, AgentSnapshot, SessionBinding,
};
use std::future::Future;

/// Trusted execution configuration for creating an Agent.
///
/// This configuration comes from the embedding host, independently of request
/// fields. It is deliberately not serializable. The current Agent, Project,
/// caller and default Sandbox are resolved through the authenticated context
/// and original Store.
#[derive(Clone, Copy, Debug)]
pub struct AgentCreateConfig<'a> {
    pub binding: &'a SessionBinding,
    pub execution_site: &'a str,
}

/// The host's existing post-publication activation route.
///
/// Implementations retain their original provider selection, source grants,
/// tool configuration, live-owner registration and worker-readiness checks.
/// Activating an already-live canonical Agent must reuse its original owner.
/// This is post-publication settlement, not a separately budgeted request.
pub trait AgentActivator {
    /// Exact runtime principal selected by trusted host configuration.
    fn actor(&self) -> &PrincipalId;

    /// Opt in only if this route installs the exact initial selection before
    /// work or fails closed. Not a readiness check for a particular revision.
    fn supports_initial_harness(&self) -> bool {
        false
    }

    /// Activate an already-published canonical Agent through its original route.
    fn activate(&self, canonical_ref: &str) -> Result<()>;

    /// Admitted by the service immediately before dispatch. Routes that build
    /// an Actor must recheck its attached epoch before publishing the worker.
    fn activate_created(
        &self,
        canonical_ref: &str,
        _recheck: &dyn Fn(u64) -> Result<()>,
    ) -> Result<()> {
        self.activate(canonical_ref)
    }
}

/// Live workers owned by one creation binding. Retirement stops new admissions
/// and joins those workers while preserving their durable Agents and Inputs.
pub trait ChildWorkerOwner: Send + Sync {
    /// Run a Store-prepared change on the selected, already adopted worker.
    fn activate_harness(
        &self,
        _activation: aw_store::PreparedHarnessActivation,
    ) -> Result<aw_control::HarnessActivationReceipt> {
        Err(Error::Unavailable("child harness activation unavailable"))
    }

    fn supports_pending_send_resume(&self) -> bool {
        false
    }

    /// Ask the already-owned child worker to claim this original pending send.
    /// Success acknowledges the claim attempt, including a deferred retry.
    /// Return a conflict for an ineligible head and a storage error for uncertain custody.
    /// Read the original send receipt for execution state.
    fn resume_pending_send(&self, _send: aw_store::PendingChildSend) -> Result<()> {
        Err(Error::Unavailable("child Input recovery unavailable"))
    }

    fn retire(&self) -> Result<()>;
}

/// Trusted, bound creation capability supplied by an embedding host.
///
/// Implementations use trusted provider and execution configuration with
/// `Agents::create_keyed` and the original activation route. A configured host
/// may resolve its current provider selection per call. The caller/origin binding
/// is immutable and checked when attaching it to `Control`. For request limits,
/// bind `Control::with_request_limits` or call `Agents::create_keyed` with
/// `CallContext::for_request`. Entered publication and activation stay together.
pub trait AgentCreator: Send + Sync {
    fn caller(&self) -> &PrincipalId;

    fn current_agent_ref(&self) -> &str;

    /// Immutable origin binding for Actor-backed creators.
    fn origin_writer_epoch(&self) -> Option<u64> {
        None
    }

    /// Present when this creator retains its workers for binding-scoped retirement.
    fn child_worker_owner(&self) -> Option<&dyn ChildWorkerOwner> {
        None
    }

    /// Opt in to forwarding initial selection to a capable activation route.
    /// Ordinary creation support alone makes no such promise.
    fn supports_initial_harness(&self) -> bool {
        false
    }

    fn create(&self, operation_key: &str, request: AgentCreateRequest) -> Result<AgentSnapshot>;
}

fn require_activation_profile<A: AgentActivator + ?Sized>(
    request: &AgentCreateRequest,
    activation: &A,
) -> Result<()> {
    if request.harness_revision.is_some() && !activation.supports_initial_harness() {
        return Err(Error::Unavailable(
            "activation route does not support initial harness selection; inspect operations.get for prior keyed publication",
        ));
    }
    Ok(())
}

/// The original host lifecycle owners for a bound current Agent and its routes.
///
/// This port does not replace Turn cancellation, finite-Job quiescence, pending
/// Input retirement or terminal Store settlement. `close_current` must compose
/// those existing owners and return their factual terminal result.
pub trait AgentCloseRuntime {
    fn caller(&self) -> &PrincipalId;

    fn current_agent_ref(&self) -> &str;

    /// Original writer of the current Agent. An Actor-backed runtime must
    /// return its immutable binding and recheck it in `close_current`.
    /// Unbound native runtimes do not supply a writer epoch.
    fn origin_writer_epoch(&self) -> Option<u64> {
        None
    }

    /// Keyed admission requires the runtime bound to this exact Store.
    /// Older runtimes can still own unkeyed close.
    fn supports_keyed_close(&self, _store: &aw_store::SessionStore) -> bool {
        false
    }

    fn close_current(
        &self,
        expected_rev: Option<u64>,
    ) -> impl Future<Output = Result<AgentSnapshot>> + Send;

    fn has_close_controller(&self, canonical_ref: &str) -> Result<bool>;

    /// Signal the original routed controller after durable close admission.
    fn request_close(&self, canonical_ref: &str) -> Result<()>;

    /// Mutable routers must capture the original registration, not look up
    /// a replacement by name after close admission.
    fn select_close_controller<'a>(
        &self,
        canonical_ref: &'a str,
    ) -> Result<impl FnOnce(&Self) -> Result<()> + Send + 'a> {
        if !self.has_close_controller(canonical_ref)? {
            return Err(Error::Conflict(
                "non-current Agent has no live close controller",
            ));
        }
        Ok(move |runtime: &Self| runtime.request_close(canonical_ref))
    }
}

impl Agents<'_> {
    /// Publish an Agent through the original Store, then activate its live owner.
    ///
    /// The current Agent's View access and authoritative Sandbox default are
    /// resolved for this call. All destination, history, Sandbox and task
    /// publication checks remain in the original Store.
    ///
    /// A stable request ID binds creation to this origin even without a
    /// task. External task custody still uses its original preparation.
    /// Publication survives activation failure. Retry with the same ID and
    /// request; use `create_keyed` for a Control operation receipt.
    pub fn create<'c, A: AgentActivator + ?Sized>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request_id: &str,
        request: AgentCreateRequest,
        config: AgentCreateConfig<'_>,
        activation: &A,
    ) -> Result<AgentSnapshot> {
        let call = context.into().enter()?;
        require_activation_profile(&request, activation)?;
        let creation =
            self.create_context(&call.origin, Some(request_id), config, activation.actor())?;
        call.check()?;
        let snapshot = self.store.host_agent_create(
            call.origin.caller,
            call.origin.state_origin(),
            None,
            &creation,
            request,
        )?;
        self.activate_created(call.origin, &snapshot, activation)?;
        Ok(snapshot)
    }

    /// Publish once in the caller/origin/key namespace, then activate its owner.
    ///
    /// Both task-bearing and task-less requests retain original durable creation
    /// custody. An explicit retry reuses a published Agent and its existing live
    /// owner. If activation fails, publication remains observable through
    /// `Operations::get`; an Applied creation receipt does not assert readiness.
    pub fn create_keyed<'c, A: AgentActivator + ?Sized>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        request: AgentCreateRequest,
        config: AgentCreateConfig<'_>,
        activation: &A,
    ) -> Result<AgentSnapshot> {
        let call = context.into().enter()?;
        require_activation_profile(&request, activation)?;
        let snapshot =
            self.publish_keyed(call, operation_key, request, config, activation.actor())?;
        self.activate_created(call.origin, &snapshot, activation)?;
        Ok(snapshot)
    }

    /// Publish through the same keyed creation owner, without starting or waking a worker.
    /// An embedding host can attach the exact published Agent and bind its native harness
    /// before first admission. An initial task, if supplied, goes to the original Queue;
    /// publication (including replay) neither claims it nor proves receiver readiness.
    pub fn publish_keyed<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        request: AgentCreateRequest,
        config: AgentCreateConfig<'_>,
        runtime_actor: &PrincipalId,
    ) -> Result<AgentSnapshot> {
        let call = context.into().enter()?;
        let creation = self.create_context(&call.origin, None, config, runtime_actor)?;
        call.check()?;
        self.store.host_agent_create(
            call.origin.caller,
            call.origin.state_origin(),
            operation_key,
            &creation,
            request,
        )
    }

    fn activate_created<A: AgentActivator + ?Sized>(
        &self,
        context: CallContext<'_>,
        snapshot: &AgentSnapshot,
        activation: &A,
    ) -> Result<()> {
        if snapshot.lifecycle != AgentLifecycle::Open {
            return Ok(());
        }
        // An Applied receipt discloses publication, not permission to start work.
        let reference = &snapshot.canonical_ref;
        let authorize = || {
            self.store.host_agent_activation_writer(
                context.caller,
                context.state_origin(),
                reference,
            )
        };
        let destination = authorize()?;
        activation.activate_created(reference, &|attached| {
            if attached != destination || authorize()? != destination {
                return Err(Error::Conflict(
                    "child Agent writer changed during activation",
                ));
            }
            Ok(())
        })
    }

    fn create_context(
        &self,
        context: &CallContext<'_>,
        request_id: Option<&str>,
        config: AgentCreateConfig<'_>,
        runtime_actor: &PrincipalId,
    ) -> Result<AgentCreateContext> {
        let current = self
            .store
            .agent_get(context.caller, context.current_agent_ref)?;
        let auto_sandbox_ref = current.sandbox_ref.ok_or(Error::Storage(
            "current Agent is missing its authoritative Sandbox binding",
        ))?;
        let stable_user = self.store.current_user(context.caller)?;
        let canonical_owner = aw_store::stable_user_principal(&stable_user.user_id)?;
        if runtime_actor != &canonical_owner {
            return Err(Error::Denied(
                "host Agent activation principal is not the caller's canonical stable user",
            ));
        }
        if config.execution_site.is_empty()
            || config.execution_site.len() > 128
            || !config.execution_site.is_ascii()
            || config.execution_site.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid trusted Agent execution site"));
        }
        Ok(AgentCreateContext {
            current_project_ref: current.project_ref,
            current_agent_ref: Some(context.current_agent_ref.to_owned()),
            binding: config.binding.clone(),
            auto_sandbox_ref: Some(auto_sandbox_ref),
            request_id: request_id.map(str::to_owned),
            execution_site: config.execution_site.to_owned(),
        })
    }

    /// Close through the original current or routed lifecycle controller.
    ///
    /// Current-Agent close waits for its original owner to settle. A routed
    /// close may return `Closing` after acceptance; observe the original Store
    /// for its eventual terminal result. Closing is not a synonym for merely
    /// cancelling the active Turn.
    pub async fn close<'c, R: AgentCloseRuntime + ?Sized>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
        expected_rev: Option<u64>,
        runtime: &R,
    ) -> Result<AgentSnapshot> {
        self.close_inner(context.into(), reference, expected_rev, runtime, None)
            .await?
            .ok_or(Error::Denied("Agent close result is not visible"))
    }

    /// Admit one authenticated close. Replay observes the original target
    /// without signalling a controller or retrying cancellation. None is an
    /// opaque acknowledgement when the snapshot is no longer visible.
    pub async fn close_keyed<'c, R: AgentCloseRuntime + ?Sized>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request_id: &str,
        reference: &str,
        expected_rev: Option<u64>,
        runtime: &R,
    ) -> Result<Option<AgentSnapshot>> {
        self.close_inner(
            context.into(),
            reference,
            expected_rev,
            runtime,
            Some(request_id),
        )
        .await
    }

    async fn close_inner<R: AgentCloseRuntime + ?Sized>(
        &self,
        call: ScopedCall<'_>,
        reference: &str,
        expected_rev: Option<u64>,
        runtime: &R,
        request_id: Option<&str>,
    ) -> Result<Option<AgentSnapshot>> {
        let call = call.enter()?;
        let context = call.origin;
        let actor = context.caller;
        let origin = context.current_agent_ref;
        if runtime.caller() != actor || runtime.current_agent_ref() != origin {
            return Err(Error::Denied(
                "host Agent close binding differs from the call context",
            ));
        }
        let target = context.resolve_agent(reference)?;
        let epoch = runtime.origin_writer_epoch();
        let state_origin =
            aw_store::AgentStateOrigin::new(origin, context.state_writer_epoch.or(epoch));
        let mut controller = None;
        let mut check_route = |current: &AgentSnapshot| {
            call.check()?;
            if context.state_writer_epoch.is_some() && context.state_writer_epoch != epoch {
                return Err(Error::Denied(
                    "Agent close runtime has a different writer binding",
                ));
            }
            if request_id.is_some() && !runtime.supports_keyed_close(self.store) {
                return Err(Error::Denied(
                    "Agent close runtime is not bound to this Store",
                ));
            }
            if target != origin && current.lifecycle != AgentLifecycle::Closed {
                controller = Some(runtime.select_close_controller(target)?);
            }
            call.check()
        };
        let observe = || self.store.host_agent_get(actor, origin, target);
        let current = if request_id.is_none() && target == origin {
            let current =
                self.store
                    .host_agent_close_preflight(actor, state_origin, target, expected_rev)?;
            check_route(&current)?;
            current
        } else {
            use aw_store::AgentCloseAdmission;
            match self.store.host_agent_admit_close(
                actor,
                state_origin,
                reference,
                expected_rev,
                request_id,
                check_route,
            )? {
                AgentCloseAdmission::Replay(snapshot) => return Ok(snapshot),
                AgentCloseAdmission::Accepted(snapshot) => snapshot,
            }
        };
        if current.lifecycle == AgentLifecycle::Closed {
            return Ok(Some(current));
        }
        if target == origin {
            // For keyed calls the CAS has already been consumed. Recheck
            // the admitted revision before the original owner settles.
            let revision = if request_id.is_some() {
                Some(current.rev)
            } else {
                expected_rev
            };
            runtime.close_current(revision).await?;
            return observe().map(Some);
        }
        let controller = controller.ok_or(Error::Conflict("Agent close controller unavailable"))?;
        match controller(runtime) {
            Ok(()) => observe().map(Some),
            Err(error) => {
                let observed = observe()?;
                if observed.lifecycle == AgentLifecycle::Closed {
                    Ok(Some(observed))
                } else {
                    Err(match error {
                        Error::Conflict(_) | Error::Denied(_) => Error::Conflict(
                            "Agent close was requested, but its live close controller became unavailable",
                        ),
                        error => error,
                    })
                }
            }
        }
    }
}
