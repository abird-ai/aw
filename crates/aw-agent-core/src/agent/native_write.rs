use super::{Agent, AgentExecutionBinding, RevisionEvidence, TurnAccess};
use crate::{
    publication::{Publisher, Version},
    tool::CapturedToolGrant,
    Error, InvocationScope, PrincipalId, Result, SelectionReader, ToolContext, ToolEffect,
    TurnJournal,
};
use std::sync::{Arc, Weak};
use tokio::time::Instant;

/// A process-local State owner bound to one installation, journal and Tool
/// grant. Replacing any of them requires explicit enrollment.
pub struct NativeStateWriter<T> {
    owner: NativeStateOwner<T>,
    grant: CapturedToolGrant,
    journal: Weak<dyn TurnJournal>,
    scope: InvocationScope,
    installation: Option<Weak<crate::HarnessExecutionPin>>,
}

/// Process-local State allocated by the host for one bound Agent and journal.
pub struct NativeAgentState<T> {
    owner: Publisher<T>,
    binding: AgentExecutionBinding,
    journal: Weak<dyn TurnJournal>,
}

impl<T> NativeAgentState<T> {
    /// Trusted owner inspection, including after an interrupted Tool receipt.
    pub fn current(&self) -> Result<Arc<Version<T>>> {
        self.owner.current()
    }
}

/// Exact registered owner retained by an enrolled Write. An Agent allocation
/// cannot be converted into an unscoped shared publisher.
pub enum NativeStateOwner<T> {
    Shared(Arc<Publisher<T>>),
    Agent(Arc<NativeAgentState<T>>),
}

impl<T> From<Arc<Publisher<T>>> for NativeStateOwner<T> {
    fn from(owner: Arc<Publisher<T>>) -> Self {
        Self::Shared(owner)
    }
}

impl<T> NativeStateOwner<T> {
    fn publisher(&self) -> &Publisher<T> {
        match self {
            Self::Shared(owner) => owner,
            Self::Agent(state) => &state.owner,
        }
    }
}

impl Agent {
    /// Allocate a fresh value explicitly, not on prepare, enrollment or reload.
    /// Register this owner under an Agent-scoped State contract; keep it to
    /// preserve the value across compatible, explicitly re-enrolled bindings.
    pub fn allocate_state<T: Send + Sync>(&self, initial: T) -> Result<NativeAgentState<T>> {
        let (journal, scope) = self.state_journal()?;
        let binding = self
            .execution_binding()
            .filter(|b| b.matches_scope(&scope))
            .ok_or(Error::Denied(
                "Agent State requires its bound execution identity",
            ))?;
        Ok(NativeAgentState {
            owner: crate::publication::channel(initial).0,
            binding: binding.clone(),
            journal: Arc::downgrade(journal),
        })
    }

    fn state_journal(&self) -> Result<(&Arc<dyn TurnJournal>, InvocationScope)> {
        let journal = self
            .journal
            .as_ref()
            .ok_or(Error::Denied("State requires a scoped journal"))?;
        let scope = journal
            .invocation_scope()?
            .ok_or(Error::Denied("State requires a scoped journal"))?;
        Ok((journal, scope))
    }

    /// Enroll a fixed-host State owner. Adopted harnesses must resolve declared
    /// dependencies from their prepared installation, not inject a writer here.
    pub fn bind_state_writer<T>(
        &self,
        actor: &PrincipalId,
        tool: &str,
        owner: Arc<Publisher<T>>,
    ) -> Result<NativeStateWriter<T>> {
        self.require_unfrozen_harness()?;
        self.capture_state_writer(actor, tool, owner.into())
    }

    /// Trusted installer boundary. The caller must resolve the publisher from a
    /// declared State dependency. Only the installer of this exact fixed base
    /// and Toolset can attest it; a digest or Tool grant by itself cannot.
    pub fn bind_installed_state_writer<T>(
        &self,
        actor: &PrincipalId,
        tool: &str,
        owner: impl Into<NativeStateOwner<T>>,
        digest: &str,
        custody: &Arc<dyn Send + Sync>,
    ) -> Result<NativeStateWriter<T>> {
        let installed = self.frozen_harness.as_ref().ok_or(Error::Denied(
            "prepared State writer requires an installed harness",
        ))?;
        if installed.pin.digest != digest
            || !Arc::ptr_eq(&installed.custody, custody)
            || !installed.toolset.as_ref().is_some_and(|slot| {
                Arc::ptr_eq(&slot.custody, custody) && slot.selection.contains(tool)
            })
        {
            return Err(Error::Denied(
                "State writer differs from the installed base or Toolset",
            ));
        }
        self.capture_state_writer(actor, tool, owner.into())
    }

    fn capture_state_writer<T>(
        &self,
        actor: &PrincipalId,
        tool: &str,
        owner: NativeStateOwner<T>,
    ) -> Result<NativeStateWriter<T>> {
        let (journal, scope) = self.state_journal()?;
        if let NativeStateOwner::Agent(state) = &owner {
            if self.execution_binding() != Some(&state.binding)
                || !std::ptr::addr_eq(state.journal.as_ptr(), Arc::as_ptr(journal))
                || !state.binding.matches_scope(&scope)
            {
                return Err(Error::Denied(
                    "State belongs to a different Agent or journal",
                ));
            }
        }
        let grant = CapturedToolGrant::capture(&self.binding_authority, actor, tool)?;
        grant.require_registration(&self.tools)?;
        let binding = grant.binding();
        if binding.effect != ToolEffect::Write
            || self.requires_native_approval(tool)
            || !binding.source.is_trusted_host()
            || binding.claim_route.is_some()
        {
            return Err(Error::Denied(
                "State writer requires an unreviewed native non-claim Write Tool",
            ));
        }
        Ok(NativeStateWriter {
            owner,
            grant,
            journal: Arc::downgrade(journal),
            scope,
            installation: self.frozen_harness.as_ref().map(|h| Arc::downgrade(&h.pin)),
        })
    }
}

impl TurnAccess<'_> {
    pub(super) async fn approve_native_call(
        &self,
        approval: &dyn crate::tool::NativeToolApproval,
        reader: &mut SelectionReader,
        invocation: &crate::InvocationContext,
        (call, call_index): (&crate::ToolCall, usize),
        revision: Option<RevisionEvidence<'_>>,
        result_budget_bytes: usize,
    ) -> Result<CapturedToolGrant> {
        let agent = self.agent;
        let owner = agent
            .execution_binding
            .as_ref()
            .filter(|owner| {
                invocation
                    .scope
                    .as_ref()
                    .is_some_and(|scope| owner.matches_scope(scope))
            })
            .ok_or(Error::Denied("native approval requires its original owner"))?;
        let authority = &agent.binding_authority;
        let actor = &self.identity.actor;
        let grant = CapturedToolGrant::capture(authority, actor, &call.name)?;
        grant.require_registration(&agent.tools)?;
        let binding = grant.binding();
        if agent.journal.is_none()
            || agent
                .frozen_harness
                .as_ref()
                .is_some_and(|h| h.toolset.is_none())
            || !matches!(binding.effect, ToolEffect::Write | ToolEffect::Process)
            || !binding.source.is_trusted_host()
            || binding.claim_route.is_some()
        {
            return Err(Error::Denied(
                "approval requires a journaled native Write or Process",
            ));
        }
        self.check(reader).await?;
        self.check_tool(&call.name, revision)?;
        approval.check_receipt(crate::ApprovalRequest {
            invocation,
            owner,
            call,
            binding,
            result_budget_bytes,
        })?;
        let review = crate::hooks::Review {
            turn_id: invocation.turn_id,
            invocation: invocation.ordinal,
            call_index,
        };
        if let Some(handlers) = agent.lifecycle() {
            let spec = &agent
                .tools
                .get(&call.name)
                .ok_or(Error::Denied("missing reviewed Tool"))?
                .spec;
            handlers.approval(
                crate::HookContext::new(self.turn_id, self.identity),
                call,
                spec,
            )?;
            self.check(reader).await?;
            self.check_tool(&call.name, revision)?;
            authority.revalidate(actor, binding)?;
        }
        tokio::select! {
            biased;
            () = authority.wait_until_not_live(actor, binding) =>
                return Err(Error::Denied("native tool grant revoked during approval")),
            decision = async {
                if let Some(handlers) = agent.lifecycle() {
                    handlers.fact(crate::hooks::Fact::Requested(&review));
                    authority.revalidate(actor, binding)?;
                }
                approval.approve(invocation, owner, call, binding).await
            } => {
                if let Some(handlers) = agent.lifecycle() {
                    handlers.fact(crate::hooks::Fact::Resolved(&review, decision.is_ok()));
                }
                decision?;
            },
        }
        self.check(reader).await?;
        self.check_tool(&call.name, revision)?;
        authority.revalidate(actor, binding)?;
        Ok(grant)
    }
}

/// Borrowed from one original native dispatch after the Tool intent is acknowledged.
/// Publishing State requires a separate enrolled Write grant.
pub struct NativeToolCall<'a> {
    pub(super) context: ToolContext,
    pub(super) access: &'a TurnAccess<'a>,
    pub(super) reader: &'a mut SelectionReader,
    pub(super) call: &'a crate::ToolCall,
    pub(super) revision: Option<RevisionEvidence<'a>>,
    pub(super) approved: Option<(&'a dyn crate::Tool, &'a CapturedToolGrant)>,
    pub(super) deadline: Instant,
}

impl NativeToolCall<'_> {
    pub fn context(&self) -> &ToolContext {
        &self.context
    }

    /// Consume this original dispatch after matching both the approved registration and arguments.
    pub fn into_approved_context(
        self,
        tool: &dyn crate::Tool,
        arguments: &serde_json::Value,
    ) -> Result<ToolContext> {
        let (registered, grant) = self
            .approved
            .ok_or(Error::Denied("original approved native call required"))?;
        let agent = self.access.agent;
        let binding = grant.binding();
        if !crate::tool::same_tool(registered, tool)
            || !std::ptr::eq(&self.call.arguments, arguments)
            || self.call.name != binding.name
            || self.call.id != self.context.call_id
            || self.context.source != binding.source
            || self.context.effect != binding.effect
            || self.context.execution_site != binding.execution_site
            || self.context.execution_owner.as_ref() != agent.execution_binding()
            || self.context.scope != agent.journal_scope()?
        {
            return Err(Error::Denied("original approved native call required"));
        }
        self.reader.revalidate()?;
        self.access.check_tool(&self.call.name, self.revision)?;
        grant.require_registration(&agent.tools)?;
        grant.with_revalidated_binding(&agent.binding_authority, &self.context.actor, || {
            self.check_live()
        })?;
        Ok(self.context)
    }

    pub(crate) fn into_unreviewed_context(self) -> Result<ToolContext> {
        if self.approved.is_some() {
            return Err(Error::Denied("reviewed Tool requires approved dispatch"));
        }
        Ok(self.context)
    }

    fn check_live(&self) -> Result<()> {
        self.context.check_cancellation()?;
        if Instant::now() >= self.deadline {
            return Err(Error::Timeout);
        }
        Ok(())
    }

    async fn with_state<T, R>(
        &mut self,
        writer: &NativeStateWriter<T>,
        operation: impl FnOnce(&Self) -> Result<R>,
    ) -> Result<R> {
        let ctx = &self.context;
        let agent = self.access.agent;
        let binding = writer.grant.binding();
        if writer.installation.as_ref().map(Weak::as_ptr)
            != agent.frozen_harness.as_ref().map(|h| Arc::as_ptr(&h.pin))
            || self.approved.is_some()
            || binding.name != self.call.name
            || ctx.scope.as_ref() != Some(&writer.scope)
            || !agent.journal.as_ref().is_some_and(|journal| {
                std::ptr::addr_eq(Arc::as_ptr(journal), writer.journal.as_ptr())
            })
        {
            return Err(Error::Denied(
                "State writer differs from the admitted binding, Tool or journal",
            ));
        }
        writer.grant.require_registration(&agent.tools)?;
        self.check_live()?;
        self.access.check(self.reader).await?;
        self.access.check_revision(self.revision)?;
        writer
            .grant
            .with_revalidated_binding(&agent.binding_authority, &ctx.actor, || {
                ctx.with_peer_tool_commit(binding, || operation(self))
            })
    }

    /// Read after checking the original grant; keep State values immutable.
    /// Both reads and replacements conflict rather than waiting on a busy
    /// publisher under the Tool and Actor commit fences.
    pub async fn snapshot<T>(&mut self, writer: &NativeStateWriter<T>) -> Result<Arc<Version<T>>> {
        self.with_state(writer, |call| {
            let snapshot = writer.owner.publisher().try_current()?;
            call.check_live()?;
            Ok(snapshot)
        })
        .await
    }

    /// Publish a prebuilt value once. Recheck admitted access, then fence the
    /// grant, Actor and snapshot at the swap. A lost receipt is not a retry permit.
    pub async fn replace<T>(
        mut self,
        writer: &NativeStateWriter<T>,
        base: &Version<T>,
        next: T,
    ) -> Result<u64> {
        // On refusal, drop the caller's value outside both authority fences.
        let mut next = Some(next);
        self.with_state(writer, |call| {
            writer
                .owner
                .publisher()
                .try_update_from(base, |_| {
                    call.check_live()?;
                    Ok((next.take().expect("single State publication"), ()))
                })
                .map(|(generation, ())| generation)
        })
        .await
    }
}
