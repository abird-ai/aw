//! Staged Input composition over the original durable and live owners.
//!
//! The Store owns the Input plan, authorization, revisions, payload custody and
//! existing mutation receipts. A host supplies its original live Input owner
//! and wake route. This module coordinates those owners without creating a
//! controller, queue, runtime registry or retry ledger.

use super::{ScopedCall, Service};
use aw_agent_core::{input_history::Source, AuthoritySegment, Error, PrincipalId, Result};
use aw_store::{
    AgentInputAdd, AgentInputEdit, AgentInputMutationReceipt, AgentInputPlanSnapshot,
    AgentInputPlanView, AgentInputSendControl, AgentInputSendStart, AgentInputText,
    HostAgentInputSendStart, PreparedAgentInputSend, SessionStore,
};
use std::sync::Arc;

pub use aw_store::InputOwnerBinding;

/// The existing live authority owner used throughout one staged Input Send.
///
/// Implementations must retain the original controller and its current
/// authority checks. Staging and withdrawal act on the same owner returned
/// by `InputRuntime::owner`, even if the host's routing changes meanwhile.
pub trait InputOwner {
    fn binding(&self) -> InputOwnerBinding<'_>;

    fn stage(&self, control: &AgentInputSendControl) -> Result<AuthoritySegment>;

    fn withdraw(&self, control: &AgentInputSendControl, segment: &AuthoritySegment) -> Result<()>;

    /// A concurrent Step must not consume the update before Store acceptance.
    /// Serialize staging and commit, or override this with the Runtime's
    /// committed admission. Only a provisional segment needs withdrawal.
    fn publish_control<T>(
        &self,
        control: &AgentInputSendControl,
        commit: impl FnOnce(&AuthoritySegment) -> Result<T>,
    ) -> std::result::Result<T, (Error, Option<AuthoritySegment>)>
    where
        Self: Sized,
    {
        let segment = self.stage(control).map_err(|error| (error, None))?;
        commit(&segment).map_err(|error| (error, Some(segment)))
    }
}

/// Narrow host routing for the original live Input owner.
///
/// `Owner` is a concrete handle; the facade introduces no dynamic dispatch or
/// additional registry. Implementations must resolve the original owner of
/// the exact canonical Agent and retain it for the duration of Send.
pub trait InputRuntime {
    type Owner: InputOwner;

    fn source_runtime(&self) -> Option<&dyn super::sources::SourceRuntime> {
        None
    }

    /// Bind this endpoint's original finite publication registry once. The
    /// registry rechecks the caller, origin and target on each read.
    fn bind_finite_jobs(
        self: Arc<Self>,
        _store: &SessionStore,
        _caller: &PrincipalId,
    ) -> Option<Arc<dyn super::execution::FiniteJobsRuntime>> {
        None
    }

    /// An attached host may use the same original live recipient for EventInputs.
    fn event_runtime(&self) -> Option<&dyn super::events::EventRuntime> {
        None
    }

    /// Resolve after the Store has authorized and prepared the selected Input.
    fn owner(&self, canonical_ref: &str) -> Result<Self::Owner>;

    /// Signal the existing worker after durable publication.
    ///
    /// A wake failure cannot roll back an accepted Send. Pending work remains
    /// in the original durable queue for the host's existing recovery path.
    fn wake(&self, canonical_ref: &str) -> Result<()>;
}

/// What this call did, distinct from the original receipt's Applied state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddDisposition {
    Added,
    Replayed,
}

/// Borrowed staged Input operations. Only Send needs a live host route.
///
/// Mutations preserve the existing Input request identities, revision checks,
/// replay and uncertain-outcome behavior. The keyed methods use the shared
/// caller/origin/key namespace and return compact original mutation receipts.
pub struct Inputs<'a, R: ?Sized> {
    store: &'a SessionStore,
    runtime: &'a R,
    source: Source,
    web_receipt: Option<u64>,
}

impl Service {
    /// Read and edit the original plan without binding a runtime. This
    /// handle has no Send methods; it cannot publish, drive or wake work.
    pub fn drafts(&self) -> Inputs<'_, ()> {
        Inputs {
            store: &self.store,
            runtime: &(),
            source: Source::default(),
            web_receipt: None,
        }
    }

    /// Compose staged Inputs with the host's existing live runtime route.
    ///
    /// This borrows both owners without allocating, cloning the runtime, or
    /// installing a fallback owner. No runtime work starts during construction.
    #[inline]
    pub fn inputs<'a, R: InputRuntime + ?Sized>(&'a self, runtime: &'a R) -> Inputs<'a, R> {
        Inputs {
            store: &self.store,
            runtime,
            source: Source::default(),
            web_receipt: None,
        }
    }
}

impl<R: ?Sized> Inputs<'_, R> {
    /// Inspect the complete bounded plan metadata without loading payloads.
    pub fn plan<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
    ) -> Result<AgentInputPlanView> {
        context.into().read(|context| {
            self.store.host_inputs_list(
                context.caller,
                context.current_agent_ref,
                context.resolve_agent(reference)?,
            )
        })
    }

    /// Read a UTF-8 byte window at an exact Input-plan revision.
    pub fn read<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
        id: &str,
        expected_rev: u64,
        offset: u32,
        limit: u32,
    ) -> Result<AgentInputText> {
        context.into().read(|context| {
            self.store.host_inputs_read(
                context.caller,
                context.current_agent_ref,
                context.resolve_agent(reference)?,
                id,
                expected_rev,
                offset,
                limit,
            )
        })
    }

    pub fn add_keyed<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        reference: &str,
        items: &[AgentInputAdd],
        expected_rev: u64,
    ) -> Result<AgentInputMutationReceipt> {
        self.add_keyed_with_disposition(context, operation_key, reference, items, expected_rev)
            .map(|(receipt, _)| receipt)
    }

    /// Distinguish new drafts from receipt replay in the Add transaction.
    pub fn add_keyed_with_disposition<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        reference: &str,
        items: &[AgentInputAdd],
        expected_rev: u64,
    ) -> Result<(AgentInputMutationReceipt, AddDisposition)> {
        let context = context.into().enter()?.origin;
        let (receipt, fresh) = self.store.host_inputs_add_with_status(
            context.caller,
            context.state_origin(),
            context.resolve_agent(reference)?,
            operation_key,
            items,
            expected_rev,
        )?;
        let disposition = if fresh {
            AddDisposition::Added
        } else {
            AddDisposition::Replayed
        };
        Ok((receipt, disposition))
    }

    pub fn edit_keyed<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        reference: &str,
        id: &str,
        edit: AgentInputEdit,
        expected_rev: u64,
    ) -> Result<AgentInputMutationReceipt> {
        let context = context.into().enter()?.origin;
        self.store.host_inputs_edit(
            context.caller,
            context.state_origin(),
            context.resolve_agent(reference)?,
            operation_key,
            id,
            edit,
            expected_rev,
        )
    }

    pub fn delete_keyed<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        reference: &str,
        ids: &[String],
        expected_rev: u64,
    ) -> Result<AgentInputMutationReceipt> {
        let context = context.into().enter()?.origin;
        self.store.host_inputs_delete(
            context.caller,
            context.state_origin(),
            context.resolve_agent(reference)?,
            operation_key,
            ids,
            expected_rev,
        )
    }

    fn plan_target<'a>(
        context: super::CallContext<'a>,
        reference: &'a str,
    ) -> Result<aw_store::AgentInputTarget<'a>> {
        context
            .resolve_agent(reference)
            .map_err(|_| Error::Denied("invalid Agent input ref"))?;
        Ok(aw_store::AgentInputTarget::bound(
            context.state_origin(),
            reference,
        ))
    }

    pub fn list<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
    ) -> Result<AgentInputPlanSnapshot> {
        context.into().read(|context| {
            self.store
                .agent_inputs_list(context.caller, Self::plan_target(context, reference)?)
        })
    }

    pub fn add<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request_id: &str,
        reference: &str,
        items: &[AgentInputAdd],
        expected_rev: Option<u64>,
    ) -> Result<AgentInputPlanSnapshot> {
        let context = context.into().enter()?.origin;
        self.store.agent_inputs_add_host(
            context.caller,
            Self::plan_target(context, reference)?,
            request_id,
            items,
            expected_rev,
        )
    }

    pub fn edit<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request_id: &str,
        reference: &str,
        id: &str,
        edit: AgentInputEdit,
        expected_rev: u64,
    ) -> Result<AgentInputPlanSnapshot> {
        let context = context.into().enter()?.origin;
        self.store.agent_inputs_edit_host(
            context.caller,
            Self::plan_target(context, reference)?,
            request_id,
            id,
            edit,
            expected_rev,
        )
    }

    pub fn delete<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request_id: &str,
        reference: &str,
        ids: &[String],
        expected_rev: u64,
    ) -> Result<AgentInputPlanSnapshot> {
        let context = context.into().enter()?.origin;
        self.store.agent_inputs_delete_host(
            context.caller,
            Self::plan_target(context, reference)?,
            request_id,
            ids,
            expected_rev,
        )
    }
}

impl<R: InputRuntime + ?Sized> Inputs<'_, R> {
    /// Trusted host evidence for a new self-authored follow-up, not a grant.
    /// Replaying a prior Send never changes its source.
    pub fn with_followup_source(mut self, source: Source) -> Self {
        self.source = source;
        self
    }

    /// Only for a trusted private browser's fresh Add and keyed Followup Send.
    /// The original receipt sequence is not part of the operation identity.
    pub fn with_web_followup_receipt(mut self, receipt: u64) -> Self {
        self.web_receipt = Some(receipt);
        self
    }

    /// Send once through original custody; replay never resolves or wakes a route.
    pub fn send_keyed<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        reference: &str,
        ids: Option<&[String]>,
        expected_rev: u64,
    ) -> Result<AgentInputMutationReceipt> {
        let call = context.into().enter()?;
        let context = call.origin;
        let canonical = context.resolve_agent(reference)?;
        let start = self.store.host_inputs_prepare_send(
            context.caller,
            context.state_origin(),
            canonical,
            operation_key,
            ids,
            expected_rev,
        )?;
        self.publish_keyed(call, canonical, start)
    }

    /// Publish one observed native draft, including a same-Turn control.
    /// Pulling, changing intent and dispatch are separate explicit choices.
    pub fn send_draft<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        client: &aw_store::inputs::Inputs,
        draft: &aw_store::inputs::Draft,
        key: &str,
    ) -> Result<AgentInputMutationReceipt> {
        let call = context.into().enter()?;
        if self.web_receipt.is_some() {
            return Err(Error::Denied("native draft cannot carry a web receipt"));
        }
        let start = client.prepare_send(
            self.store,
            call.origin.caller,
            call.origin.state_origin(),
            draft,
            key,
        )?;
        self.publish_keyed(call, call.origin.current_agent_ref, start)
    }

    fn publish_keyed(
        &self,
        call: ScopedCall<'_>,
        canonical: &str,
        start: HostAgentInputSendStart,
    ) -> Result<AgentInputMutationReceipt> {
        let mut prepared = match start {
            HostAgentInputSendStart::Replay(receipt) => return Ok(receipt),
            HostAgentInputSendStart::Prepared(prepared) => {
                (*prepared).with_followup_source(self.source.clone())
            }
        };
        if let Some(receipt) = self.web_receipt {
            prepared = prepared.with_web_followup_receipt(receipt);
        }
        self.publish_send(
            call,
            canonical,
            prepared,
            |store, actor, prepared, segment| {
                store.host_inputs_commit_send(actor, prepared, segment)
            },
        )
    }

    /// Publish staged Inputs through their existing live and durable owners.
    ///
    /// A successful return means the Inputs were accepted, not that a Turn
    /// completed. Exact replay returns through the Store before live lookup.
    pub fn send<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request_id: &str,
        reference: &str,
        ids: Option<&[String]>,
        expected_rev: u64,
    ) -> Result<AgentInputPlanSnapshot> {
        let call = context.into().enter()?;
        let context = call.origin;
        let target = Self::plan_target(context, reference)?;
        let prepared = match self.store.agent_inputs_prepare_send(
            context.caller,
            target,
            request_id,
            ids,
            expected_rev,
        )? {
            AgentInputSendStart::Replay(snapshot) => return Ok(snapshot),
            AgentInputSendStart::Prepared(prepared) => *prepared,
        };

        self.publish_send(
            call,
            target.canonical(),
            prepared,
            |store, actor, prepared, segment| {
                store.agent_inputs_publish_send(actor, prepared, segment)
            },
        )?;
        self.store.agent_inputs_list(context.caller, target)
    }

    fn publish_send<T>(
        &self,
        call: ScopedCall<'_>,
        canonical: &str,
        prepared: PreparedAgentInputSend,
        commit: impl FnOnce(
            &SessionStore,
            &PrincipalId,
            &PreparedAgentInputSend,
            Option<&AuthoritySegment>,
        ) -> Result<T>,
    ) -> Result<T> {
        // Authorization intentionally precedes topology lookup. Retain this
        // same original owner for binding, staging and any later withdrawal.
        call.check()?;
        let live = self.runtime.owner(canonical)?;
        let binding = live.binding();
        // Binding can record Prepared control custody. Finish publication or
        // withdrawal on the same owner even if this request stops thereafter.
        call.check()?;
        let context = call.origin;
        let bound = binding.bind(context.caller, prepared)?;

        let result = if let Some(control) = bound.control() {
            match live.publish_control(control, |segment| {
                commit(self.store, context.caller, &bound, Some(segment))
            }) {
                Ok(result) => result,
                Err((error, provisional)) => {
                    bound.require_unpublished_control()?;
                    let uncertain = provisional
                        .as_ref()
                        .is_some_and(|segment| live.withdraw(control, segment).is_err());
                    let _ = self.store.agent_inputs_abort_send(
                        &bound,
                        uncertain,
                        if uncertain {
                            "Send publication failed and live control withdrawal was uncertain"
                        } else {
                            "Send publication failed without a live control"
                        },
                    );
                    if uncertain {
                        return Err(Error::Conflict(
                            "Agent input Send outcome is unknown; inspect before retry",
                        ));
                    }
                    return Err(error);
                }
            }
        } else {
            call.check()?;
            commit(self.store, context.caller, &bound, None)?
        };
        let _ = self.runtime.wake(canonical);
        Ok(result)
    }
}
