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
        let prepared = match self.store.agent_send_prepare(
            context.caller,
            context.current_agent_ref,
            canonical,
            operation_key,
            text,
            expected_rev,
        )? {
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
        let prepared = match self.store.agent_cancel_prepare(
            context.caller,
            context.current_agent_ref,
            canonical_turn_ref,
            operation_key,
            expected_rev,
        )? {
            AgentCancelStart::Replay(receipt) => return Ok(receipt),
            AgentCancelStart::Prepared(prepared) => prepared,
        };

        call.check()?;
        let live = runtime.owner(prepared.agent_ref())?;
        call.check()?;
        live.cancel(prepared)
    }
}
