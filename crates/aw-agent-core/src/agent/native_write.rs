use super::{Agent, RevisionEvidence, TurnAccess};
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
    owner: Arc<Publisher<T>>,
    grant: CapturedToolGrant,
    journal: Weak<dyn TurnJournal>,
    scope: InvocationScope,
    installation: Option<Weak<crate::HarnessExecutionPin>>,
}

impl Agent {
    /// Enroll a fixed-host State owner. Adopted harnesses must resolve declared
    /// dependencies from their prepared installation, not inject a writer here.
    pub fn bind_state_writer<T>(
        &self,
        actor: &PrincipalId,
        tool: &str,
        owner: Arc<Publisher<T>>,
    ) -> Result<NativeStateWriter<T>> {
        self.require_unfrozen_harness()?;
        self.capture_state_writer(actor, tool, owner)
    }

    /// Trusted installer boundary. The caller must resolve the publisher from a
    /// declared State dependency. Only the installer of this exact fixed base
    /// and Toolset can attest it; a digest or Tool grant by itself cannot.
    pub fn bind_installed_state_writer<T>(
        &self,
        actor: &PrincipalId,
        tool: &str,
        owner: Arc<Publisher<T>>,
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
        self.capture_state_writer(actor, tool, owner)
    }

    fn capture_state_writer<T>(
        &self,
        actor: &PrincipalId,
        tool: &str,
        owner: Arc<Publisher<T>>,
    ) -> Result<NativeStateWriter<T>> {
        let journal = self
            .journal
            .as_ref()
            .ok_or(Error::Denied("State writer requires a scoped journal"))?;
        let scope = journal
            .invocation_scope()?
            .ok_or(Error::Denied("State writer requires a scoped journal"))?;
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
            let snapshot = writer.owner.current()?;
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
                .update_from(base, |_| {
                    call.check_live()?;
                    Ok((next, ()))
                })
                .map(|(generation, ())| generation)
        })
        .await
    }
}
