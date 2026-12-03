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
            || !binding.source.is_trusted_host()
            || binding.claim_route.is_some()
        {
            return Err(Error::Denied(
                "State writer requires a native non-claim Write Tool",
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

/// Borrowed from one original Write after its Tool intent is acknowledged.
/// Not clonable; submitting a replacement consumes the callback's write port.
pub struct NativeToolWrite<'a> {
    pub(super) context: ToolContext,
    pub(super) access: &'a TurnAccess<'a>,
    pub(super) reader: &'a mut SelectionReader,
    pub(super) name: &'a str,
    pub(super) revision: Option<RevisionEvidence<'a>>,
    pub(super) deadline: Instant,
}

impl NativeToolWrite<'_> {
    pub fn context(&self) -> &ToolContext {
        &self.context
    }

    pub(crate) fn into_context(self) -> ToolContext {
        self.context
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
            || binding.name != self.name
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
    pub async fn snapshot<T>(&mut self, writer: &NativeStateWriter<T>) -> Result<Arc<Version<T>>> {
        self.with_state(writer, |call| {
            let snapshot = writer.owner.publisher().current()?;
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
        self.with_state(writer, |call| {
            writer
                .owner
                .publisher()
                .update_from(base, |_| {
                    call.check_live()?;
                    Ok((next, ()))
                })
                .map(|(generation, ())| generation)
        })
        .await
    }
}
