//! Single-use delegation of an existing host Jobs cancellation to an ABI 3 Action.
use super::*;
use aw_control::{
    process_extension::{Body, Fault},
    AgentRef, CancelReceipt, FiniteJobKind, FiniteRef, OperationKey, TurnRef,
};
use aw_extensions::{ProcessAction, ProcessInvocation};
use aw_host::CallContext;
use tokio::{sync::oneshot, time::Instant};

/// Not a reservation. The Action gets an opaque alias, never the Job ref or operation key.
pub struct PreparedProcessStop<'a> {
    router: &'a Router,
    origin: AgentRef,
    target: FiniteRef,
    key: OperationKey,
    approval: Approval,
}

pub(super) struct Approval {
    proof: [u8; 32],
    binding: ToolBindingSnapshot,
    authority: aw_store::FiniteControlAuthority,
}

impl Router {
    /// Trusted host only. Select one live Process published by the bound Actor.
    /// Receipt disclosure to the Action is a separate host decision.
    pub fn prepare_process_stop(
        &self,
        origin: &AgentRef,
        target: &FiniteRef,
        key: OperationKey,
    ) -> Result<PreparedProcessStop<'_>> {
        if self.store.directory().is_none()
            || target.is_node()
            || target.agent_ref() != origin.as_str()
        {
            return Err(FINITE_UNAVAILABLE);
        }
        if self
            .store
            .finite_cancel_replay(&self.actor, origin.as_str(), key.as_str(), target, None)?
            .is_some()
        {
            return Err(Error::Conflict(
                "prior invocation; inspect the original operation",
            ));
        }
        let ctx =
            CallContext::from_trusted_host(&self.actor, origin.as_str(), origin.project_ref())?;
        let turn = TurnRef::new(target.parent_turn_ref()).map_err(|_| FINITE_UNAVAILABLE)?;
        let stop = aw_agent_core::CancellationToken::new();
        let publication = self.own_finite_publication(&self.store, ctx, &turn, &stop)?;
        let (job, _) =
            publication
                .host
                .finite_job_status(&publication.authority, target, false, |job| {
                    publication.verify(job)
                })?;
        if job.kind != FiniteJobKind::Process || job.state != aw_control::FiniteJobState::Running {
            return Err(FINITE_UNAVAILABLE);
        }
        publication
            .owner
            .require_model_tool_grant("jobs_cancel", &ToolEffect::Control)?;
        let grant = publication.cancel_grant()?;
        let approval = Approval {
            proof: publication.proof,
            binding: grant.binding().clone(),
            authority: self
                .store
                .finite_control_authority(&self.actor, origin.as_str(), target)?,
        };
        Ok(PreparedProcessStop {
            router: self,
            origin: origin.clone(),
            target: target.clone(),
            key,
            approval,
        })
    }
}

impl PreparedProcessStop<'_> {
    /// Applied means stop requested, not exit. Inspect the original operation on loss.
    pub async fn invoke(
        self,
        action: &ProcessAction,
        ctx: ProcessInvocation<'_>,
    ) -> Result<std::result::Result<Body, Fault>> {
        let Self {
            router,
            origin,
            target,
            key,
            approval,
        } = self;
        let deadline = ctx.deadline;
        let stop = ctx.cancellation;
        let request = async {
            let (tx, rx) = oneshot::channel();
            let stop = stop.clone();
            let router = (*router).clone();
            let target = target.clone();
            tokio::task::spawn_blocking(move || {
                let check = || {
                    if tx.is_closed() || stop.is_cancelled() || Instant::now() >= deadline {
                        return Err(Error::Cancelled);
                    }
                    Ok(())
                };
                let result = (|| {
                    check()?;
                    let context = CallContext::from_trusted_host(
                        &router.actor,
                        origin.as_str(),
                        origin.project_ref(),
                    )?;
                    let turn =
                        TurnRef::new(target.parent_turn_ref()).map_err(|_| FINITE_UNAVAILABLE)?;
                    let publication =
                        router.own_finite_publication(&router.store, context, &turn, &stop)?;
                    publication.cancel(&target, None, key.as_str(), Some(approval), check)
                })();
                let _ = tx.send(result);
            });
            rx.await
                .map_err(|_| Error::Transport("lost Process stop worker"))?
        };
        action
            .invoke_with_process_stop(&router.actor, ctx, &target, request)
            .await
    }
}

impl FinitePublication<'_> {
    fn cancel_grant(&self) -> Result<aw_tools_adapter::job_runtime::FiniteCancelGrant<'_>> {
        let (_, _, _, site, _) = self.owner.bound_peer_scope();
        self.host
            .finite_cancel_grant(&self.authority, self.context.caller(), site)
    }

    pub(super) fn cancel(
        &self,
        reference: &FiniteRef,
        expected_revision: Option<u64>,
        operation_key: &str,
        approval: Option<Approval>,
        check: impl Fn() -> Result<()>,
    ) -> Result<CancelReceipt> {
        let grant = self.cancel_grant()?;
        if approval
            .as_ref()
            .is_some_and(|prior| prior.proof != self.proof || &prior.binding != grant.binding())
        {
            return Err(Error::Denied("original Process stop authority changed"));
        }
        grant.cancel(
            reference,
            self.owner.bound_tool_controller(),
            |provenance| self.verify(provenance).map_err(private_finite_host),
            |intent| {
                check()?;
                match self.store.finite_cancel_claim_with_authority(
                    self.context.caller(),
                    self.context.current_agent_ref(),
                    operation_key,
                    reference,
                    expected_revision,
                    self.owner.bound_peer_scope().4,
                    self.pager.generation(),
                    approval.map(|prior| prior.authority),
                )? {
                    aw_store::FiniteCancelClaim::Replay(receipt) => Ok(receipt),
                    aw_store::FiniteCancelClaim::Fresh(claim) => claim.apply(|| {
                        check()?;
                        intent.apply(expected_revision)
                    }),
                }
            },
        )
    }
}
