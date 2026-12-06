//! Native membership is committed by the original Queue admission. No wire
//! route, experiment scheduler, outcome ledger or implicit cancel-on-drop.

use super::*;
use crate::harness::evaluation::paired::{
    trial_cancel_key, trial_send_key, SettledTrialProjection,
};
use aw_control::experiments::{Arm, ExperimentRef, ExperimentSpec};

impl<R> Control<R>
where
    R: InputRuntime + Send + Sync + ?Sized,
    R::Owner: AgentExecutionOwner,
{
    /// Explicitly submit one isolated trial under the host's existing budget.
    /// Same-slot replay reads original Queue custody; an ordinary send cannot
    /// become a member after the fact. The caller owns case and State isolation.
    /// Receipt loss is recovered with `trial_members`, not another submission.
    #[allow(clippy::too_many_arguments)]
    pub fn submit_trial(
        &self,
        run: &ExperimentRef,
        spec: &ExperimentSpec,
        case_index: u16,
        arm: Arm,
        repetition: u8,
        target: &AgentRef,
        text: &str,
    ) -> Result<InputSubmission> {
        let call = self.scoped_context().enter()?;
        let start = self.service.store.paired_send_prepare(
            call.origin.caller,
            call.origin.current_agent_ref,
            target.as_str(),
            text,
            run,
            spec,
            case_index,
            arm,
            repetition,
        )?;
        let receipt = Agents::finish_send(call, target.as_str(), self.runtime.as_ref(), start)?;
        Ok(receipt.into())
    }

    /// All retained members in original admission order, or an error if any
    /// cannot be disclosed. Reads within one Store snapshot; no runtime lookup.
    /// An empty list is not a no-effect receipt or permission to retry.
    pub fn trial_members(&self, run: &ExperimentRef) -> Result<Vec<aw_store::PairedMember>> {
        self.scoped_context().read(|ctx| {
            self.service
                .store
                .paired_members(ctx.caller, ctx.current_agent_ref, run)
        })
    }

    /// Read a settled slot for scoring. Unlike a manual `settled_trial`, this
    /// checks membership and original evidence together. A stale roster cannot
    /// turn an ordinary send in a restored Store into a member.
    pub fn settled_member(
        &self,
        run: &ExperimentRef,
        spec: &ExperimentSpec,
        member: &aw_store::PairedMember,
        expected_input: &str,
    ) -> Result<SettledTrialProjection> {
        self.scoped_context().read(|ctx| {
            let (key, execution, facts) = self.service.store.host_settled_member(
                ctx.caller,
                ctx.current_agent_ref,
                run,
                spec,
                member,
                expected_input,
            )?;
            project(key, &execution, facts)
        })
    }

    /// Stop only the original member's active, journaled Turn. A Queue claim
    /// is not enough: the original control owner also checks the exact Actor
    /// Input at commit. Pending does not schedule cancellation. Applied is a
    /// control receipt, not proof that the Turn or its effects have settled.
    pub fn cancel_trial(
        &self,
        run: &ExperimentRef,
        spec: &ExperimentSpec,
        case_index: u16,
        arm: Arm,
        repetition: u8,
    ) -> Result<aw_store::AgentCancelReceipt> {
        let call = self.scoped_context().enter()?;
        let key = trial_send_key(run, spec, case_index, arm, repetition)?;
        let ctx = call.origin;
        let member = self
            .service
            .store
            .paired_member(
                ctx.caller,
                ctx.current_agent_ref,
                run,
                case_index,
                arm,
                repetition,
            )?
            .ok_or(Error::Unavailable("no retained trial submission"))?;
        if member.send_key != key {
            return Err(Error::Conflict("trial differs from admitted specification"));
        }
        let receipt = &member.submission;
        let turn = receipt
            .turn_id
            .ok_or(Error::Unavailable("trial has no claimed Turn"))?;
        let execution = format!("{}/t:{turn}", member.agent_ref);
        let cancel_key = trial_cancel_key(&key)?;
        call.check()?;
        let start = self
            .service
            .store
            .agent_cancel_prepare_for_input_at_member_scope(
                ctx.caller,
                ctx.current_agent_ref,
                &execution,
                cancel_key.as_str(),
                &receipt.request_id,
                &member,
            )?;
        if !matches!(
            receipt.state,
            aw_store::QueueState::Claimed | aw_store::QueueState::Accepted
        ) && matches!(start, aw_store::AgentCancelStart::Prepared(_))
        {
            return Err(Error::Conflict(
                "terminal trial has no original cancellation",
            ));
        }
        super::super::Jobs::finish_cancel(call, self.runtime.as_ref(), start)
    }
}

pub(super) fn project(
    key: aw_control::OperationKey,
    execution: &aw_control::TurnRef,
    facts: aw_store::SettledTrialFacts,
) -> Result<SettledTrialProjection> {
    let send = send_operation(execution.agent_ref().to_owned(), facts.submission)?;
    let receipt = aw_control::OperationLookup {
        operation_key: key,
        operation: Some(aw_control::OperationView::AgentsSend(send)),
    };
    receipt
        .validate()
        .map_err(|_| Error::Storage("invalid settled trial submission"))?;
    let turn = job_lookup(execution, Some(facts.turn))?;
    turn.validate()
        .map_err(|_| Error::Storage("invalid trial Turn observation"))?;
    let admitted = aw_control::TurnHarnessLookup {
        execution_ref: execution.clone(),
        binding: Some(facts.binding.try_into()?),
    };
    Ok((receipt, turn, admitted, facts.usage))
}
