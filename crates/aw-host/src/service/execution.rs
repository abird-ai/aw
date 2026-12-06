//! Direct host Input submission and exact-Turn observation and cancellation.
//!
//! Authorization, operation identity and replay remain in the original Store
//! custody. A fresh operation then reaches the same live owner used by staged
//! Inputs. No model ToolContext, hidden draft, runtime registry or retry ledger
//! is synthesized by this facade.

use super::{Agents, InputOwner, InputRuntime, ScopedCall, Service};
use aw_agent_core::Result;
use aw_store::{
    ActorQueueView, AgentCancelReceipt, AgentCancelStart, AgentSendStart, AgentTurnView,
    PreparedAgentCancel, PreparedAgentSend, SessionStore,
};

/// Direct host operations supported by the original live Input/Control owner.
///
/// Each prepared request comes from the Store's authenticated operation path.
/// The implementation must verify its exact Agent/Turn and original live
/// binding, then use the existing Queue or Control custody. A prepared request
/// does not replace current authorization or writer checks at acceptance.
pub trait AgentExecutionOwner: InputOwner {
    fn send(&self, request: PreparedAgentSend) -> Result<ActorQueueView>;

    fn cancel(&self, request: PreparedAgentCancel) -> Result<AgentCancelReceipt>;
}

/// The host's original, live finite Job publication owner. Each request must
/// authorize the bound origin and selected Turn and recheck visibility before return.
pub trait TurnChildrenRuntime: Send + Sync {
    fn list_turn_children(
        &self,
        store: &SessionStore,
        context: super::CallContext<'_>,
        request: &aw_control::ListChildrenRequest,
        stop: &aw_agent_core::CancellationToken,
    ) -> Result<aw_control::TurnChildren>;
}

impl Agents<'_> {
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
        let context = call.origin;
        let canonical = context.resolve_agent(reference)?;
        let start = self.store.agent_send_prepare(
            context.caller,
            context.current_agent_ref,
            canonical,
            operation_key,
            text,
            expected_rev,
        )?;
        Self::finish_send(call, canonical, runtime, start)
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
        let prepared = match start {
            AgentSendStart::Replay(receipt) => return Ok(receipt),
            AgentSendStart::Prepared(prepared) => prepared,
        };

        // Lookup only after current authorization and replay checks, and
        // retain the same original owner through the acceptance operation.
        call.check()?;
        let live = runtime.owner(prepared.agent_ref())?;
        call.check()?;
        let receipt = live.send(prepared)?;
        let _ = runtime.wake(canonical);
        Ok(receipt)
    }
}

/// Borrowed exact-Turn observation and cancellation through original owners.
///
/// Reads use the original Store journal without requiring a live owner.
/// Cancellation reaches the existing Control owner. This facet has no scheduler
/// or retained runtime.
#[derive(Clone, Copy)]
pub struct Jobs<'a> {
    store: &'a SessionStore,
}

impl Service {
    /// Borrow execution operations without allocating or starting runtime work.
    #[inline]
    pub fn jobs(&self) -> Jobs<'_> {
        Jobs { store: &self.store }
    }
}

impl Jobs<'_> {
    /// Published finite Jobs directly under one exact Turn, on their current owner.
    pub fn list<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &aw_control::ListChildrenRequest,
        runtime: &dyn TurnChildrenRuntime,
    ) -> Result<aw_control::TurnChildren> {
        let call = context.into();
        call.read(|origin| {
            request
                .params()
                .map_err(|_| aw_agent_core::Error::Protocol("invalid Turn children request"))?;
            let fallback;
            let stop = match call.cancellation() {
                Some(stop) => stop,
                None => {
                    fallback = aw_agent_core::CancellationToken::new();
                    &fallback
                }
            };
            runtime.list_turn_children(self.store, origin, request, stop)
        })
    }

    /// Current Agent, Turn or durable source state, optionally compared to a previous version.
    /// Waiting consumes no events and checks disclosure again on every wake.
    pub async fn snapshot<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &aw_control::GetJobRequest,
    ) -> Result<aw_control::JobSnapshot> {
        self.snapshot_with(context.into(), request, aw_store::SnapshotContent::Full)
            .await
    }

    /// Status-only projection for a tool whose grant excludes reading Turn results.
    pub async fn status_snapshot<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &aw_control::GetJobRequest,
    ) -> Result<aw_control::JobSnapshot> {
        self.snapshot_with(context.into(), request, aw_store::SnapshotContent::Status)
            .await
    }

    async fn snapshot_with(
        &self,
        call: ScopedCall<'_>,
        request: &aw_control::GetJobRequest,
        content: aw_store::SnapshotContent,
    ) -> Result<aw_control::JobSnapshot> {
        if request.wait_ms == 0 {
            return self.snapshot_now(call, request, content);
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
        let outcome = call
            .watch(self.store.observation_watch(
                content,
                call.origin.caller,
                call.origin.current_agent_ref,
                request.target.as_str(),
                after.as_str(),
                u64::from(request.wait_ms),
            ))
            .await?;
        super::control::job_snapshot(outcome)
    }

    pub(super) fn snapshot_now(
        &self,
        call: ScopedCall<'_>,
        request: &aw_control::GetJobRequest,
        content: aw_store::SnapshotContent,
    ) -> Result<aw_control::JobSnapshot> {
        call.read(|context| {
            self.store
                .observation_read(
                    content,
                    context.caller,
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
            context.current_agent_ref,
            reference.as_str(),
            operation_key,
            expected_revision.map(aw_control::DecimalU64::get),
        )?;
        super::control::source_cancel_receipt(request_id, job)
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
        let call = context.into().enter()?;
        let context = call.origin;
        let start = self.store.agent_cancel_prepare(
            context.caller,
            context.current_agent_ref,
            canonical_turn_ref,
            operation_key,
            expected_rev,
        )?;
        Self::finish_cancel(call, runtime, start)
    }

    pub(super) fn finish_cancel<R: InputRuntime + ?Sized>(
        call: ScopedCall<'_>,
        runtime: &R,
        start: AgentCancelStart,
    ) -> Result<AgentCancelReceipt>
    where
        R::Owner: AgentExecutionOwner,
    {
        let prepared = match start {
            AgentCancelStart::Replay(receipt) => return Ok(receipt),
            AgentCancelStart::Prepared(prepared) => prepared,
        };

        call.check()?;
        let live = runtime.owner(prepared.agent_ref())?;
        call.check()?;
        live.cancel(prepared)
    }
}
