//! Direct host Input submission and exact-Turn observation and cancellation.
//!
//! Authorization, operation identity and replay remain in the original Store
//! custody. A fresh operation then reaches the same live owner used by staged
//! Inputs. No model ToolContext, hidden draft, runtime registry or retry ledger
//! is synthesized by this facade.

use super::{
    Agents, InputOwner, InputRuntime, ScopedCall, Service, TextViews, WithView, WithViews,
};
use aw_agent_core::{
    extension_registry::authoring::{Action, ActionHandle},
    AsyncView, CancellationToken, Error, ExtensionRegistry, ExtensionRegistrySnapshot, Result,
    ViewFailure, ViewHandle,
};
use aw_control::job_contracts::payload::{AckNodeRequest, AckReceipt};
use aw_control::{
    FiniteRef, GetJobRequest, JobSnapshot, JobSnapshotValue, JobTarget, JobVersion, OperationKey,
    OperationReceipt, ProcessInput, ReadStreamRequest, SendJobRequest, SendReceipt, StreamEncoding,
    StreamPage, StreamReadPage,
};
use aw_store::{
    ActorQueueView, AgentCancelReceipt, AgentCancelStart, AgentSendAdmission, AgentSendStart,
    AgentTurnView, PreparedAgentCancel, PreparedAgentSend, SessionStore,
};

/// Direct host operations supported by the original live Input/Control owner.
///
/// Each prepared request comes from the Store's authenticated operation path.
/// The implementation must verify its exact Agent/Turn and original live
/// binding, then use the existing Queue or Control custody. A prepared request
/// does not replace current authorization or writer checks at acceptance.
pub trait AgentExecutionOwner: InputOwner {
    fn send(&self, request: PreparedAgentSend) -> Result<ActorQueueView>;

    /// Owners that can resolve a competing acceptance inside `send` report replay
    /// here so the host delivers a wake only for a newly published Input.
    fn admit_send(&self, request: PreparedAgentSend) -> Result<AgentSendAdmission> {
        self.send(request).map(|receipt| AgentSendAdmission {
            receipt,
            newly_accepted: true,
        })
    }

    fn cancel(&self, request: PreparedAgentCancel) -> Result<AgentCancelReceipt>;
}

/// A detachable wait for the original Process input owner.
pub type FiniteSendFuture<'a> = std::pin::Pin<
    Box<dyn std::future::Future<Output = Result<OperationReceipt<SendReceipt>>> + Send + 'a>,
>;

/// Original execution registry bound to this caller and Store. Finite Jobs use
/// their publisher, and optional Turn history uses the bound Agent. Each read
/// must check its own live identity and disclosure authority.
pub trait FiniteJobsRuntime: Send + Sync {
    /// Existing finite Job runtimes implement `list_turn_children` by contract.
    /// A runtime with optional publishers can narrow discovery to visible ones.
    fn supports_finite_list(
        &self,
        _store: &SessionStore,
        _context: super::CallContext<'_>,
    ) -> bool {
        true
    }

    /// Whether this owner offers the current Agent's journaled Turn timeline.
    fn supports_turn_timeline(
        &self,
        _store: &SessionStore,
        _context: super::CallContext<'_>,
    ) -> bool {
        false
    }

    fn list_agent_turns(
        &self,
        _store: &SessionStore,
        _context: super::CallContext<'_>,
        _request: &aw_control::ListTurnsRequest,
        _stop: &CancellationToken,
    ) -> Result<aw_control::AgentTurns> {
        Err(Error::Unavailable("no bound Turn timeline owner"))
    }

    /// Availability of the original live route for one verified private publication.
    fn supports_child_turn_timeline(
        &self,
        _store: &SessionStore,
        _context: super::CallContext<'_>,
        _child: &aw_control::AgentRef,
    ) -> bool {
        false
    }

    /// List only this caller's private child with the original parent as observer.
    fn list_child_turns(
        &self,
        _store: &SessionStore,
        _context: super::CallContext<'_>,
        _creation_key: &aw_control::OperationKey,
        _request: &aw_control::ListTurnsRequest,
        _stop: &CancellationToken,
    ) -> Result<aw_control::AgentTurns> {
        Err(Error::Unavailable("no private child Turn timeline owner"))
    }

    fn list_turn_children(
        &self,
        store: &SessionStore,
        context: super::CallContext<'_>,
        request: &aw_control::ListChildrenRequest,
        stop: &aw_agent_core::CancellationToken,
    ) -> Result<aw_control::TurnChildren>;

    /// When subscribing, register the manager wake before sampling status. An
    /// unchanged observation then carries the receiver for that exact live Job.
    fn get_finite_job(
        &self,
        store: &SessionStore,
        context: super::CallContext<'_>,
        reference: &FiniteRef,
        after: Option<&JobVersion>,
        subscribe: bool,
        stop: &CancellationToken,
    ) -> Result<(JobSnapshot, Option<tokio::sync::watch::Receiver<u64>>)>;

    fn supports_finite_ack(&self, _store: &SessionStore, _context: super::CallContext<'_>) -> bool {
        false
    }

    /// Acknowledge original delivery credit or finish an exact terminal Node.
    fn ack_finite_job(
        &self,
        _store: &SessionStore,
        _context: super::CallContext<'_>,
        _request: &AckNodeRequest,
        _key: &OperationKey,
        _stop: &CancellationToken,
    ) -> Result<OperationReceipt<AckReceipt>> {
        Err(Error::Unavailable("no bound finite output ACK owner"))
    }

    /// Deliver a fitted UTF-8 page to this authenticated consumer. The original
    /// manager records contiguous delivery, independently of ordinary inspection.
    fn deliver_finite_stream(
        &self,
        _store: &SessionStore,
        _context: super::CallContext<'_>,
        _request: &ReadStreamRequest,
        _stop: &CancellationToken,
    ) -> Result<StreamPage> {
        Err(Error::Unavailable("no bound finite output delivery owner"))
    }

    fn supports_finite_send(
        &self,
        _store: &SessionStore,
        _context: super::CallContext<'_>,
    ) -> bool {
        false
    }

    /// Check CallContext::matches_agent_writer against the selected owner and
    /// enqueue under the original authority. After handoff the Process owner
    /// must retain its completion and receipt even if this caller detaches.
    #[allow(clippy::too_many_arguments)]
    fn send_finite_job<'a>(
        &'a self,
        _store: &'a SessionStore,
        _context: super::CallContext<'a>,
        _reference: &'a FiniteRef,
        _input: &'a ProcessInput,
        _expected_revision: Option<u64>,
        _key: &'a OperationKey,
        _stop: &'a CancellationToken,
    ) -> FiniteSendFuture<'a> {
        Box::pin(async { Err(Error::Unavailable("no bound finite Process input owner")) })
    }

    /// Whether this origin can submit new cancellations to its finite Job owner.
    fn supports_finite_cancel(
        &self,
        _store: &SessionStore,
        _context: super::CallContext<'_>,
    ) -> bool {
        false
    }

    /// Check CallContext::matches_agent_writer against the selected owner.
    /// Submit through that owner and persist its acceptance in Store custody.
    fn cancel_finite_job(
        &self,
        _store: &SessionStore,
        _context: super::CallContext<'_>,
        _reference: &FiniteRef,
        _expected_revision: Option<u64>,
        _operation_key: &str,
        _stop: &CancellationToken,
    ) -> Result<aw_control::CancelReceipt> {
        Err(Error::Unavailable("no bound finite Job cancellation owner"))
    }

    /// Discover the current origin's live stream reader independently of Job status.
    fn supports_finite_stream_read(
        &self,
        _store: &SessionStore,
        _context: super::CallContext<'_>,
    ) -> bool {
        false
    }

    /// Whether this implementation can return raw bytes from the same authorized reader.
    fn supports_finite_binary_read(&self) -> bool {
        false
    }

    /// Read retained finite output. The default delegates the text profile to existing
    /// implementations. Credited reads enroll only the caller's exact node stream.
    fn read_finite_page(
        &self,
        store: &SessionStore,
        context: super::CallContext<'_>,
        request: &ReadStreamRequest,
        encoding: StreamEncoding,
        for_ack: bool,
        stop: &CancellationToken,
    ) -> Result<StreamReadPage> {
        if encoding == StreamEncoding::Base64 {
            return Err(Error::Unavailable("no bound binary finite Job reader"));
        }
        let page = if for_ack {
            self.deliver_finite_stream(store, context, request, stop)?
        } else {
            self.read_finite_stream(store, context, request, stop)?
        };
        Ok(StreamReadPage::Text(page))
    }

    /// Return one authorized page, rechecking the original producer and live origin.
    /// Reading leaves every consumer's retention and acknowledgment state untouched.
    fn read_finite_stream(
        &self,
        _store: &SessionStore,
        _context: super::CallContext<'_>,
        _request: &ReadStreamRequest,
        _stop: &CancellationToken,
    ) -> Result<StreamPage> {
        Err(Error::Unavailable("no bound finite Job stream reader"))
    }
}

/// Single-use native port. The host chose the Agent, caller, key, revision
/// and text before entry. No runtime, steering or general Send capability.
pub struct ActionInput<'a>(Box<dyn FnOnce() -> Result<ActorQueueView> + Send + 'a>);

impl ActionInput<'_> {
    pub fn submit(self) -> Result<ActorQueueView> {
        (self.0)()
    }
}

pub enum ActionSendStart<'a, A> {
    Replay(ActorQueueView),
    Ready(PreparedActionSend<'a, A>),
}

/// Fresh host selection, not a claim that the Action has never run.
/// Only the original Queue receipt proves that its Input was accepted.
pub struct PreparedActionSend<'a, A> {
    action: std::sync::Arc<A>,
    call: ScopedCall<'a>,
    port: ActionInput<'a>,
}

impl<A> PreparedActionSend<'_, A>
where
    A: for<'a> Action<Context<'a> = ActionInput<'a>>,
{
    /// Explicitly invoke the selected Action. Its return is not a receipt.
    pub async fn run(self, input: A::Input) -> Result<A::Output> {
        self.call.check()?;
        self.action.run(self.port, input).await
    }
}

impl Agents<'_> {
    /// Release one approved direct Send to a native Action, current Agent only.
    /// A factual replay needs neither a live registration nor a routed owner.
    /// Authorize the Action separately; keep its other effects independently keyed.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_action_send<'c, A, R>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        key: &OperationKey,
        text: &str,
        expected_rev: Option<u64>,
        definitions: &ExtensionRegistrySnapshot,
        action: &ActionHandle<A>,
        runtime: &'c R,
    ) -> Result<ActionSendStart<'c, A>>
    where
        A: for<'a> Action<Context<'a> = ActionInput<'a>>,
        R: InputRuntime + Sync + ?Sized,
        R::Owner: AgentExecutionOwner + Send,
    {
        let call = context.into().enter()?;
        let current = call.origin.current_agent_ref;
        let start = self.store.action_send_prepare(
            call.origin.caller,
            current,
            key,
            text,
            expected_rev,
            call.origin.state_writer_epoch,
            definitions,
            action,
        )?;
        let prepared = match start {
            AgentSendStart::Replay(receipt) => return Ok(ActionSendStart::Replay(receipt)),
            AgentSendStart::Prepared(prepared) => prepared,
        };
        let live = Self::send_owner(call, runtime, &prepared)?;
        Ok(ActionSendStart::Ready(PreparedActionSend {
            action: definitions.action(action)?,
            call,
            port: ActionInput(Box::new(move || {
                call.check()?;
                Self::send_to_owner(current, runtime, prepared, live)
            })),
        }))
    }

    /// Queue text directly through the original host Input owner.
    ///
    /// `operation_key` identifies this mutation in the caller's bound current
    /// Agent scope. Its namespace is shared with exact-Turn cancellation;
    /// changed operation content under an existing key conflicts.
    ///
    /// Exact replay is authorized and returned before live routing. A fresh
    /// successful return reports durable queue acceptance, not completed
    /// inference. A wake failure does not undo that accepted queue entry or
    /// turn the result into a retryable submission failure.
    pub fn send<'c, R: InputRuntime + ?Sized>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        reference: &str,
        text: &str,
        expected_rev: Option<u64>,
        runtime: &R,
    ) -> Result<ActorQueueView>
    where
        R::Owner: AgentExecutionOwner,
    {
        let call = context.into().enter()?;
        let canonical = call.origin.resolve_agent(reference)?;
        let start = self.prepare_send(call, canonical, operation_key, text, expected_rev)?;
        Self::finish_send(call, canonical, runtime, start)
    }

    pub(super) fn prepare_send(
        &self,
        call: ScopedCall<'_>,
        canonical: &str,
        operation_key: &str,
        text: &str,
        expected_rev: Option<u64>,
    ) -> Result<AgentSendStart> {
        self.store.agent_send_prepare(
            call.origin.caller,
            call.origin.state_origin(),
            canonical,
            operation_key,
            text,
            expected_rev,
        )
    }

    pub(super) fn finish_send<R: InputRuntime + ?Sized>(
        call: ScopedCall<'_>,
        canonical: &str,
        runtime: &R,
        start: AgentSendStart,
    ) -> Result<ActorQueueView>
    where
        R::Owner: AgentExecutionOwner,
    {
        Self::finish_send_with(call, runtime, start, |prepared, live| {
            Self::send_to_owner(canonical, runtime, prepared, live)
        })
    }

    pub(super) fn send_to_owner<R: InputRuntime + ?Sized>(
        canonical: &str,
        runtime: &R,
        prepared: PreparedAgentSend,
        live: R::Owner,
    ) -> Result<ActorQueueView>
    where
        R::Owner: AgentExecutionOwner,
    {
        let admission = live.admit_send(prepared)?;
        if admission.newly_accepted {
            let _ = runtime.wake(canonical);
        }
        Ok(admission.receipt)
    }

    pub(super) fn finish_send_with<R: InputRuntime + ?Sized>(
        call: ScopedCall<'_>,
        runtime: &R,
        start: AgentSendStart,
        accept: impl FnOnce(PreparedAgentSend, R::Owner) -> Result<ActorQueueView>,
    ) -> Result<ActorQueueView> {
        let prepared = match start {
            AgentSendStart::Replay(receipt) => return Ok(receipt),
            AgentSendStart::Prepared(prepared) => prepared,
        };

        let live = Self::send_owner(call, runtime, &prepared)?;
        accept(prepared, live)
    }

    pub(super) fn send_owner<R: InputRuntime + ?Sized>(
        call: ScopedCall<'_>,
        runtime: &R,
        prepared: &PreparedAgentSend,
    ) -> Result<R::Owner> {
        // Resolve only after authorization and replay checks, then pin this owner through acceptance.
        call.check()?;
        let live = runtime.owner(prepared.agent_ref())?;
        call.check()?;
        Ok(live)
    }
}

/// Reads durable Agent, Turn and source state from the Store. Finite Job
/// reads use the optionally bound live registry. Cancellation reaches the
/// original execution owner.
#[derive(Clone, Copy)]
pub struct Jobs<'a> {
    store: &'a SessionStore,
    runtime: Option<&'a dyn FiniteJobsRuntime>,
}

impl Service {
    /// Borrow execution operations without allocating or starting runtime work.
    #[inline]
    pub fn jobs(&self) -> Jobs<'_> {
        self.jobs_with_runtime(None)
    }

    pub fn jobs_with_runtime<'a>(&'a self, runtime: Option<&'a dyn FiniteJobsRuntime>) -> Jobs<'a> {
        Jobs {
            store: &self.store,
            runtime,
        }
    }
}

impl Jobs<'_> {
    fn finite_jobs(&self) -> Result<&dyn FiniteJobsRuntime> {
        self.runtime
            .ok_or(Error::Unavailable("no live finite Job owner"))
    }

    /// Published finite Jobs directly under one exact Turn, on their current owner.
    pub fn list<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &aw_control::ListChildrenRequest,
    ) -> Result<aw_control::TurnChildren> {
        let call = context.into();
        call.read(|origin| {
            request
                .params()
                .map_err(|_| aw_agent_core::Error::Protocol("invalid Turn children request"))?;
            let stop = call.cancellation().cloned().unwrap_or_default();
            self.finite_jobs()?
                .list_turn_children(self.store, origin, request, &stop)
        })
    }

    /// Read a bounded page of Turn refs at the original owner's membership cut.
    pub fn list_turns<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &aw_control::ListTurnsRequest,
    ) -> Result<aw_control::AgentTurns> {
        let call = context.into();
        call.read(|origin| {
            request
                .params()
                .map_err(|_| Error::Protocol("invalid Turn timeline request"))?;
            if request.agent.as_str() != origin.current_agent_ref() {
                return Err(Error::Denied("Turn timeline requires the bound Agent"));
            }
            let stop = call.cancellation().cloned().unwrap_or_default();
            self.finite_jobs()?
                .list_agent_turns(self.store, origin, request, &stop)
        })
    }

    /// Read one immediate, absolute UTF-8 page from this origin's retained finite output.
    pub fn read<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &ReadStreamRequest,
    ) -> Result<StreamPage> {
        self.read_page(context, request, StreamEncoding::Text, false)?
            .into_text()
            .map_err(|_| Error::Protocol("expected finite text page"))
    }

    /// Opt into a per-consumer retention lease and delivery credit on one exact Node.
    pub fn read_for_ack<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &ReadStreamRequest,
    ) -> Result<StreamPage> {
        self.read_page(context, request, StreamEncoding::Text, true)?
            .into_text()
            .map_err(|_| Error::Protocol("expected finite text page"))
    }

    /// Select the page representation. All positions and delivery credit count raw bytes.
    pub fn read_page<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &ReadStreamRequest,
        encoding: StreamEncoding,
        for_ack: bool,
    ) -> Result<StreamReadPage> {
        let call = context.into().enter()?;
        if for_ack {
            if self.store.directory().is_none() {
                return Err(Error::Unavailable(
                    "finite output delivery requires a persistent Store",
                ));
            }
            if !request.target.is_node() {
                return Err(Error::Protocol(
                    "finite output delivery requires an exact Node",
                ));
            }
        }
        request
            .params_with_encoding(encoding)
            .map_err(|_| Error::Protocol("invalid Job stream request"))?;
        let runtime = self.finite_jobs()?;
        if encoding == StreamEncoding::Base64 && !runtime.supports_finite_binary_read() {
            return Err(Error::Unavailable("no bound binary finite Job reader"));
        }
        let stop = call.cancellation().cloned().unwrap_or_default();
        let page =
            runtime.read_finite_page(self.store, call.origin, request, encoding, for_ack, &stop)?;
        page.validate_for(request, encoding).map_err(|_| {
            if for_ack {
                Error::Transport("original finite output delivery cannot be represented")
            } else {
                Error::Storage("invalid original finite Job stream page")
            }
        })?;
        if !for_ack {
            call.check()?;
        }
        Ok(page)
    }

    /// A keyed Through acknowledges only this consumer's delivered bytes. Finish
    /// relinquishes its retained terminal output under the same original manager.
    pub fn ack<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        key: &OperationKey,
        request: &AckNodeRequest,
    ) -> Result<OperationReceipt<AckReceipt>> {
        let call = context.into().enter()?;
        let origin = call.origin;
        if self.store.directory().is_none() {
            return Err(Error::Unavailable(
                "portable finite ACK requires a persistent Store",
            ));
        }
        if let Some(receipt) =
            self.store
                .finite_ack_replay(origin.caller, origin.current_agent_ref, key, request)?
        {
            call.check()?;
            return Ok(receipt);
        }
        call.check()?;
        let stop = call.cancellation().cloned().unwrap_or_default();
        self.finite_jobs()?
            .ack_finite_job(self.store, origin, request, key, &stop)
    }

    /// Current state of a canonical Agent, Turn, source or live finite Job,
    /// optionally compared to a previous version.
    /// Waiting consumes no events and checks disclosure again on every wake.
    pub async fn snapshot<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &GetJobRequest,
    ) -> Result<JobSnapshot> {
        self.snapshot_with(
            context.into(),
            request,
            aw_store::SnapshotContent::Full,
            None,
        )
        .await
    }

    /// Status-only projection for a tool whose grant excludes reading Turn results.
    pub async fn status_snapshot<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &GetJobRequest,
    ) -> Result<JobSnapshot> {
        self.snapshot_with(
            context.into(),
            request,
            aw_store::SnapshotContent::Status,
            None,
        )
        .await
    }

    /// Include presentation Views on a full observation, which may contain
    /// a Turn answer. The version belongs to the caller, not to a View.
    pub async fn snapshot_with_views<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &GetJobRequest,
        views: TextViews<'_, JobSnapshotValue>,
    ) -> Result<WithViews<JobSnapshot>> {
        let call = context.into();
        let snapshot = self.snapshot(call, request).await?;
        self.present(call, request, snapshot, views)
    }

    /// Use the original status-only projection before both comparison and
    /// presentation. Never fetch a full Turn to enrich a status read.
    pub async fn status_snapshot_with_views<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &GetJobRequest,
        views: TextViews<'_, JobSnapshotValue>,
    ) -> Result<WithViews<JobSnapshot>> {
        let call = context.into();
        let snapshot = self.status_snapshot(call, request).await?;
        self.present(call, request, snapshot, views)
    }

    /// Include one native typed View on a full observation. The View sees the
    /// captured value (which may include an answer), not the comparison version.
    /// If there is no presentable value, the core is returned with
    /// [`ViewFailure::Unavailable`]. A wait and its View share one admission.
    pub async fn snapshot_with_view<'c, V: AsyncView<Resource = JobSnapshotValue>>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &GetJobRequest,
        registry: &ExtensionRegistry,
        approved: &[ViewHandle<V>],
        name: &str,
        query: V::Query,
    ) -> Result<WithView<JobSnapshot, V::Output>> {
        let call = context.into().enter()?;
        let snapshot = self.snapshot(call, request).await?;
        Self::validate_view_snapshot(&snapshot, request)?;
        self.present_typed(call, snapshot, registry, approved, name, query)
            .await
    }

    /// Include one native typed View without fetching a Turn result, even for
    /// comparison. Approve handles for this caller, target and projection.
    /// Otherwise follows [`Self::snapshot_with_view`].
    pub async fn status_snapshot_with_view<'c, V: AsyncView<Resource = JobSnapshotValue>>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &GetJobRequest,
        registry: &ExtensionRegistry,
        approved: &[ViewHandle<V>],
        name: &str,
        query: V::Query,
    ) -> Result<WithView<JobSnapshot, V::Output>> {
        let call = context.into().enter()?;
        let snapshot = self.status_snapshot(call, request).await?;
        Self::validate_view_snapshot(&snapshot, request)?;
        self.present_typed(call, snapshot, registry, approved, name, query)
            .await
    }

    fn present(
        &self,
        call: ScopedCall<'_>,
        request: &GetJobRequest,
        snapshot: JobSnapshot,
        views: TextViews<'_, JobSnapshotValue>,
    ) -> Result<WithViews<JobSnapshot>> {
        Self::validate_view_snapshot(&snapshot, request)?;
        views.read_from_guarded(
            snapshot,
            |reply| match reply {
                JobSnapshot::Snapshot { value, .. } if Self::has_view_value(value) => Some(value),
                _ => None,
            },
            |reply| {
                super::check_view(call, || match reply {
                    JobSnapshot::Snapshot { value, version } => {
                        self.require_job_view(call, value, version)
                    }
                    _ => Ok(()),
                })
            },
        )
    }

    async fn present_typed<V: AsyncView<Resource = JobSnapshotValue>>(
        &self,
        call: ScopedCall<'_>,
        snapshot: JobSnapshot,
        registry: &ExtensionRegistry,
        approved: &[ViewHandle<V>],
        name: &str,
        query: V::Query,
    ) -> Result<WithView<JobSnapshot, V::Output>> {
        let JobSnapshot::Snapshot { value, version } = snapshot else {
            call.check()?;
            return Ok(WithView {
                core: snapshot,
                view: Err(ViewFailure::Unavailable),
            });
        };
        let WithView { core: value, view } = if Self::has_view_value(&value) {
            super::read_typed_view(call, value, registry, approved, name, query, |value| {
                self.require_job_view(call, value, &version)
            })
            .await?
        } else {
            super::check_view(call, || self.require_job_view(call, &value, &version))?;
            WithView {
                core: value,
                view: Err(ViewFailure::Unavailable),
            }
        };
        Ok(WithView {
            core: JobSnapshot::Snapshot { value, version },
            view,
        })
    }

    fn validate_view_snapshot(snapshot: &JobSnapshot, request: &GetJobRequest) -> Result<()> {
        // Finite runtimes supply their own replies; do not release a different Job.
        snapshot
            .validate_for(request)
            .and_then(|()| snapshot.validate())
            .map_err(|_| Error::Protocol("invalid Job observation for requested target"))
    }

    fn has_view_value(value: &JobSnapshotValue) -> bool {
        // Waiting or inherited activity isn't a retained Turn observation.
        match value {
            JobSnapshotValue::Turn { job, .. } => job.observation.is_some(),
            JobSnapshotValue::Source { job } => job.observation.is_some(),
            _ => true,
        }
    }

    fn require_job_view(
        &self,
        call: ScopedCall<'_>,
        value: &JobSnapshotValue,
        version: &JobVersion,
    ) -> Result<()> {
        match value {
            JobSnapshotValue::Finite { job } => {
                self.require_finite_view(call, &job.job_ref, version)
            }
            _ => self.store.require_host_job_view(
                call.origin.caller(),
                call.origin.current_agent_ref(),
                value,
            ),
        }
    }

    fn require_finite_view(
        &self,
        call: ScopedCall<'_>,
        reference: &FiniteRef,
        version: &JobVersion,
    ) -> Result<()> {
        // The original manager's comparison fences the live registration and
        // grants. A different state in the same scope does not replace this read.
        let stop = call.cancellation().cloned().unwrap_or_default();
        let (current, _) = self.finite_jobs()?.get_finite_job(
            self.store,
            call.origin,
            reference,
            Some(version),
            false,
            &stop,
        )?;
        current
            .validate()
            .map_err(|_| Error::Protocol("invalid finite Job observation"))?;
        match current {
            JobSnapshot::Stale => Err(Error::Denied("original finite Job authority changed")),
            JobSnapshot::Unchanged { version: current } if &current == version => Ok(()),
            JobSnapshot::Snapshot {
                value: JobSnapshotValue::Finite { job },
                version: current,
            } if &job.job_ref == reference && &current != version => Ok(()),
            _ => Err(Error::Protocol(
                "finite Job reply differs from requested observation",
            )),
        }
    }

    pub(super) async fn snapshot_with(
        &self,
        call: ScopedCall<'_>,
        request: &GetJobRequest,
        content: aw_store::SnapshotContent,
        child: Option<aw_store::ChildObservation<'_>>,
    ) -> Result<JobSnapshot> {
        if request.wait_ms == 0 {
            return self.snapshot_now(call, request, content, child);
        }
        request
            .validate()
            .map_err(|_| aw_agent_core::Error::Protocol("invalid job snapshot request"))?;
        let after = request
            .after
            .as_ref()
            .ok_or(aw_agent_core::Error::Protocol(
                "job wait requires a version",
            ))?;
        if let JobTarget::Finite(reference) = &request.target {
            return call
                .watch(self.watch_finite(call, reference, after, request.wait_ms))
                .await;
        }
        let outcome = call
            .watch(self.store.observation_watch(
                content,
                aw_store::ObservationCaller::with_selection(call.origin.caller, child),
                call.origin.current_agent_ref,
                request.target.as_str(),
                after.as_str(),
                u64::from(request.wait_ms),
            ))
            .await?;
        super::control::job_snapshot(outcome)
    }

    async fn watch_finite(
        &self,
        call: ScopedCall<'_>,
        reference: &FiniteRef,
        after: &JobVersion,
        wait_ms: u32,
    ) -> Result<JobSnapshot> {
        let runtime = self.finite_jobs()?;
        let stop = call.cancellation().cloned().unwrap_or_default();
        let deadline =
            tokio::time::Instant::now() + std::time::Duration::from_millis(wait_ms.into());
        let read = |subscribe| {
            call.check()?;
            runtime.get_finite_job(
                self.store,
                call.origin,
                reference,
                Some(after),
                subscribe,
                &stop,
            )
        };
        let (initial, receiver) = read(true)?;
        if !matches!(initial, JobSnapshot::Unchanged { .. }) {
            return Ok(initial);
        }
        let mut wake =
            receiver.ok_or(Error::Protocol("finite Job observation missing its wake"))?;
        loop {
            let changed = tokio::time::timeout_at(deadline, wake.changed()).await;
            // A wake, closed registration or timeout all require a fresh authorized read.
            let (current, _) = read(false)?;
            if !matches!(current, JobSnapshot::Unchanged { .. })
                || !matches!(changed, Ok(Ok(())))
                || tokio::time::Instant::now() >= deadline
            {
                return Ok(current);
            }
        }
    }

    pub(super) fn snapshot_now(
        &self,
        call: ScopedCall<'_>,
        request: &GetJobRequest,
        content: aw_store::SnapshotContent,
        child: Option<aw_store::ChildObservation<'_>>,
    ) -> Result<JobSnapshot> {
        call.read(|context| {
            request
                .validate()
                .map_err(|_| Error::Protocol("invalid job snapshot request"))?;
            if let JobTarget::Finite(reference) = &request.target {
                let stop = call.cancellation().cloned().unwrap_or_default();
                return self
                    .finite_jobs()?
                    .get_finite_job(
                        self.store,
                        context,
                        reference,
                        request.after.as_ref(),
                        false,
                        &stop,
                    )
                    .map(|(snapshot, _)| snapshot);
            }
            self.store
                .observation_read(
                    content,
                    aw_store::ObservationCaller::with_selection(context.caller, child),
                    context.current_agent_ref,
                    request.target.as_str(),
                    request.after.as_ref().map(aw_control::JobVersion::as_str),
                )
                .and_then(super::control::job_snapshot)
        })
    }

    /// Observe one fully canonical, exact Agent Turn in the original journal.
    ///
    /// The Store rechecks origin, target and source access in one read snapshot.
    /// A visible Agent with no matching Turn returns `None`; this is not evidence
    /// that an earlier submission had no effect. Status, history attachment,
    /// provider uncertainty and any retained public answer are independent facts.
    /// No live runtime, operation key or polling task is required.
    pub fn get<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        canonical_turn_ref: &str,
    ) -> Result<Option<AgentTurnView>> {
        context.into().read(|context| {
            self.store.agent_turn_get(
                context.caller,
                context.current_agent_ref,
                canonical_turn_ref,
            )
        })
    }

    /// Present an exact original Turn only if retained and readable.
    /// This is a full read, not the status-only projection. Recheck the
    /// original disclosure before each callback and before returning.
    pub fn get_with_views<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        canonical_turn_ref: &str,
        views: TextViews<'_, AgentTurnView>,
    ) -> Result<WithViews<Option<AgentTurnView>>> {
        let call = context.into();
        let turn = self.get(call, canonical_turn_ref)?;
        views.read_from_guarded(turn, Option::as_ref, |turn| {
            call.check()?;
            if let Some(turn) = turn {
                self.store.require_host_turn_view(
                    call.origin.caller(),
                    call.origin.current_agent_ref(),
                    &turn.execution_ref,
                )?;
            }
            call.check()
        })
    }

    /// Deliver text or EOF to the original interactive Process. An observed OS
    /// write can be distinguished from an unconfirmed handoff through operations.get.
    pub async fn send<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        key: &OperationKey,
        request: &SendJobRequest,
    ) -> Result<OperationReceipt<SendReceipt>> {
        let call = context.into().enter()?;
        let origin = call.origin;
        let SendJobRequest::Process { target, input, rev } = request else {
            return Err(Error::Protocol("jobs.send requires Process input"));
        };
        if self.store.directory().is_none() {
            return Err(Error::Unavailable(
                "portable Process input requires a persistent Store",
            ));
        }
        let revision = rev.map(aw_control::DecimalU64::get);
        if let Some(receipt) = self.store.finite_send_replay(
            origin.caller,
            origin.current_agent_ref,
            key,
            target,
            input,
            revision,
        )? {
            call.check()?;
            return Ok(receipt);
        }
        let runtime = self.finite_jobs()?;
        let stop = call.cancellation().cloned().unwrap_or_default();
        call.watch(runtime.send_finite_job(self.store, origin, target, input, revision, key, &stop))
            .await
    }

    /// Request cancellation from a listed Process or Graph's native owner. The
    /// original keyed receipt describes acceptance; observe settlement with get.
    pub fn cancel_finite<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        reference: &FiniteRef,
        expected_revision: Option<u64>,
    ) -> Result<aw_control::CancelReceipt> {
        let call = context.into().enter()?;
        let origin = call.origin;
        if self.store.directory().is_none() {
            return Err(Error::Unavailable(
                "portable finite cancellation requires a persistent Store",
            ));
        }
        if let Some(receipt) = self.store.finite_cancel_replay(
            origin.caller,
            origin.current_agent_ref,
            operation_key,
            reference,
            expected_revision,
        )? {
            call.check()?;
            return Ok(receipt);
        }
        call.check()?;
        let runtime = self.finite_jobs()?;
        let stop = call.cancellation().cloned().unwrap_or_default();
        runtime.cancel_finite_job(
            self.store,
            origin,
            reference,
            expected_revision,
            operation_key,
            &stop,
        )
    }

    /// Cancel a finite source through its durable owner. A completed source stays completed.
    pub fn cancel_source<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        reference: &aw_control::SourceJobRef,
        expected_revision: Option<aw_control::DecimalU64>,
    ) -> Result<aw_control::CancelReceipt> {
        let context = context.into().enter()?.origin;
        let (request_id, job) = self.store.source_job_cancel(
            context.caller,
            context.state_origin(),
            reference.as_str(),
            operation_key,
            expected_revision.map(aw_control::DecimalU64::get),
        )?;
        job.into_cancel_receipt(request_id)
    }

    /// Request cancellation of one fully canonical, exact Agent Turn.
    ///
    /// The target must contain exactly one positive canonical-decimal Turn
    /// suffix; Agent roots, relative selectors and Job/Node suffixes are not
    /// accepted. The Store performs this validation together with current
    /// authorization and operation replay before any live-owner lookup.
    ///
    /// An applied Control receipt means cancellation was requested through the
    /// original owner. Observe that Turn for its eventual terminal outcome.
    /// This operation does not close the Agent or cancel its other work.
    pub fn cancel<'c, R: InputRuntime + ?Sized>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        canonical_turn_ref: &str,
        expected_rev: Option<u64>,
        runtime: &R,
    ) -> Result<AgentCancelReceipt>
    where
        R::Owner: AgentExecutionOwner,
    {
        let (call, start) =
            self.prepare_cancel(context, operation_key, canonical_turn_ref, expected_rev)?;
        Self::finish_cancel(call, runtime, start)
    }

    pub(super) fn prepare_cancel<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        canonical_turn_ref: &str,
        expected_rev: Option<u64>,
    ) -> Result<(ScopedCall<'c>, AgentCancelStart)> {
        let call = context.into().enter()?;
        let context = call.origin;
        let start = self.store.agent_cancel_prepare(
            context.caller,
            context.state_origin(),
            canonical_turn_ref,
            operation_key,
            expected_rev,
        )?;
        Ok((call, start))
    }

    pub(super) fn finish_cancel<R: InputRuntime + ?Sized>(
        call: ScopedCall<'_>,
        runtime: &R,
        start: AgentCancelStart,
    ) -> Result<AgentCancelReceipt>
    where
        R::Owner: AgentExecutionOwner,
    {
        Self::finish_cancel_with(call, start, |prepared| {
            let live = runtime.owner(prepared.agent_ref())?;
            call.check()?;
            live.cancel(prepared)
        })
    }

    pub(super) fn finish_cancel_with(
        call: ScopedCall<'_>,
        start: AgentCancelStart,
        cancel: impl FnOnce(PreparedAgentCancel) -> Result<AgentCancelReceipt>,
    ) -> Result<AgentCancelReceipt> {
        match start {
            AgentCancelStart::Replay(receipt) => Ok(receipt),
            AgentCancelStart::Prepared(prepared) => {
                call.check()?;
                cancel(prepared)
            }
        }
    }
}
