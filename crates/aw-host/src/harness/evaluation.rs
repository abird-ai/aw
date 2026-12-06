//! Read-only native scoring, paired reports and policy inputs.
//! The trusted host owns case release, current disclosure, cancellation and
//! trial admission under the original budget. Nothing here starts, retries or
//! commits work. A candidate cannot select its judge by declaring a dependency.

pub mod paired;

use super::{invalid_definition, SnapshotResolver};
pub use aw_agent_core::extension_registry::evaluation::{
    EvaluationInput, EvaluationResult, Evaluator, EvaluatorKey, Score,
};
use aw_agent_core::{Error, ExtensionRegistrySnapshot, Result};
pub use aw_control::experiments::*;
use aw_control::{
    ActivateHarnessRequest, ComponentRef, ComponentRole, DiffHarnessResult, HarnessBinding,
    JobLookup, TurnHarnessLookup, TurnStatus,
};
use std::sync::Arc;

/// Project usage already obtained from the original invocation owner for this
/// scope. An unavailable summary stays `None`; never default it to zero calls.
pub fn trial_usage(summary: &aw_agent_core::UsageSummary) -> TrialUsage {
    TrialUsage {
        model_calls: summary.model_calls.into(),
        input_tokens: summary.input_tokens.map(Into::into),
        output_tokens: summary.output_tokens.map(Into::into),
        calls_without_complete_usage: summary.calls_without_complete_usage.into(),
    }
}

pub struct PreparedEvaluator {
    reference: ComponentRef,
    evaluator: Arc<dyn Evaluator>,
}

impl SnapshotResolver<'_> {
    pub fn evaluator(
        &mut self,
        reference: &ComponentRef,
        key: &EvaluatorKey,
    ) -> Result<PreparedEvaluator> {
        let resolved = (|| {
            let index = self.declared(reference, ComponentRole::Evaluator)?;
            Ok((
                index,
                PreparedEvaluator::from_snapshot(self.snapshot, reference, key)?,
            ))
        })();
        self.record(resolved, |e| e.evaluator.clone())
    }
}

/// Scorer-only projection; the host releases the selected row for immediate use.
/// No label or dataset enumeration port is exposed to the candidate.
pub struct ReleasedCase<'a> {
    pub set: &'a CaseSetRef,
    pub index: u16,
    pub text: &'a str,
}

impl PreparedEvaluator {
    /// Resolve the host's independent judge without adding it to either arm.
    pub fn from_snapshot(
        snapshot: &ExtensionRegistrySnapshot,
        reference: &ComponentRef,
        key: &EvaluatorKey,
    ) -> Result<Self> {
        if reference.role != ComponentRole::Evaluator {
            return Err(Error::Conflict("scorer requires an evaluator reference"));
        }
        SnapshotResolver::validate_version(reference, key.owner(), key.id(), Some(key.version()))?;
        Ok(Self {
            reference: reference.clone(),
            evaluator: snapshot.evaluator(key)?,
        })
    }

    /// Score only a complete released answer against the requested arm and its
    /// historical admission. The host must obtain these facts from the original
    /// owners, not accept client-supplied text or a claim of membership. A lost
    /// history attachment does not erase a retained answer. This read does not
    /// infer token counts from text or an immutable inference pin from a model.
    pub fn measure(
        &self,
        run: &ExperimentRef,
        spec: &ExperimentSpec,
        trial: TrialRef,
        case: ReleasedCase<'_>,
        turn: &JobLookup,
        admitted: &TurnHarnessLookup,
    ) -> Result<TrialMeasurement> {
        trial.validate_for(run, spec).map_err(invalid_definition)?;
        turn.validate().map_err(invalid_definition)?;
        admitted.validate().map_err(invalid_definition)?;
        if case.set != &spec.cases
            || case.index != trial.case_index
            || self.reference != spec.evaluator
            || trial.execution != turn.execution_ref
            || trial.execution != admitted.execution_ref
        {
            return Err(Error::Conflict(
                "case, evaluator or execution differs from trial",
            ));
        }
        let revision = match trial.arm {
            Arm::Baseline => &spec.baseline.revision,
            Arm::Candidate => &spec.candidate,
        };
        let binding = admitted.binding.as_ref().ok_or(Error::Unavailable(
            "trial has no recorded harness admission",
        ))?;
        if &binding.revision != revision {
            return Err(Error::Conflict("trial admitted another harness revision"));
        }
        let answer = turn
            .observation
            .as_ref()
            .filter(|o| o.status == TurnStatus::Completed && !o.provider_dispatch_unknown)
            .and_then(|o| o.result.as_ref())
            .filter(|r| !r.needs_reconciliation && !r.answer_truncated);
        let score_bps = match answer {
            Some(result) => match self
                .evaluator
                .evaluate(EvaluationInput::new(case.text, &result.answer)?)
            {
                EvaluationResult::Scored(score) => Some(score.basis_points()),
                EvaluationResult::Inconclusive => None,
            },
            None => None,
        };
        Ok(TrialMeasurement {
            trial,
            revision: revision.clone(),
            evaluator: self.reference.clone(),
            score_bps,
            usage: None,
            inference: None,
        })
    }
}

/// Synchronous read-only eligibility check. No model, Tool, publication or
/// authority port. Even `Eligible` is advisory; activation needs fresh checks.
pub trait PromotionPolicy {
    fn assess(&self, report: &ExperimentReport, diff: &DiffHarnessResult) -> Eligibility;
}

/// Trusted policy configuration, independent of the proposal. No fallback
/// when a required policy or immutable report is unavailable.
pub struct PromotionRequirement<'a> {
    pub scope: &'a PromotionScope,
    pub implementation: Option<&'a dyn PromotionPolicy>,
}

impl PromotionRequirement<'_> {
    /// Compare authorized owner projections before policy code. Never locks or
    /// changes a binding. At commit the activation owner must recheck authority,
    /// evidence identity/freshness, state, policy and expected binding at CAS.
    pub fn check(
        &self,
        report: &ExperimentReport,
        evidence: &PromotionEvidence,
        current: &HarnessBinding,
        request: &ActivateHarnessRequest,
        diff: &DiffHarnessResult,
    ) -> Result<Eligibility> {
        let policy = self.implementation.ok_or(Error::Unavailable(
            "required promotion policy not installed",
        ))?;
        report
            .validate_for(&evidence.experiment_ref)
            .map_err(invalid_definition)?;
        current.validate().map_err(invalid_definition)?;
        request.validate().map_err(invalid_definition)?;
        diff.validate().map_err(invalid_definition)?;
        if !matches!(&report.state, ReportState::Sealed { report_digest } if report_digest == &evidence.report_digest)
            || report.policy.as_ref() != Some(&self.scope.policy)
            || &report.spec.baseline != current
            || request.agent_ref != current.agent_ref
            || request.expected_binding != current.binding_revision
            || report.spec.candidate != request.revision
            || diff.before != current.revision
            || diff.after != request.revision
        {
            return Err(Error::Conflict(
                "report differs from requested promotion scope",
            ));
        }
        if !self
            .scope
            .permits(&report.spec, &diff.diff)
            .map_err(invalid_definition)?
        {
            return Ok(Eligibility::Ineligible);
        }
        Ok(policy.assess(report, diff))
    }
}
