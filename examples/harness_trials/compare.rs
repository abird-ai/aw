//! The judge sees a separate case. Exploration never supplies a member or score.
use super::{invoice, worker, Host, Trials};
use aw_agent_core::{ComponentVersion, Error, ExtensionRegistry, Result};
use aw_control::{
    ComponentRef, ComponentRole, HarnessBinding, HarnessLimits, HarnessPrepareReceipt,
    HarnessRevisionRef, OperationKey, TurnRef,
};
use aw_host::harness::evaluation::{
    paired::{provisional_report, RecordedTrial},
    *,
};
use sha2::{Digest as _, Sha256};

const TASK: &str = "Add 5";
const LABEL: &str = "judge-only:total=45";

#[derive(Clone, Copy)]
struct Case {
    task: &'static str,
    label: &'static str,
    limits: HarnessLimits,
    initial: u64,
    invoices: bool,
}

// Released only to validation workers (source) and the evaluator (label).
fn validation(task: super::harness2::Task) -> Case {
    use super::harness2::Task::*;
    let (source, label) = match task {
        A => (
            "905 R/4/301 S/4/504 R/4/301 R/5/100",
            "judge-only:checked 9.05|checked 9.05 rows=3",
        ),
        B => (
            "1275 G/8/888 H/8/200 G/8/1075",
            "judge-only:checked 12.75|checked 12.75 rows=2",
        ),
    };
    Case {
        task: source,
        label,
        limits: invoice::LIMITS,
        initial: invoice::SCALE,
        invoices: true,
    }
}

struct Exact;
impl Evaluator for Exact {
    fn evaluate(&self, input: EvaluationInput<'_>) -> EvaluationResult {
        let correct = input
            .case()
            .strip_prefix("judge-only:")
            .is_some_and(|allowed| allowed.split('|').any(|answer| answer == input.answer()));
        EvaluationResult::Scored(
            Score::from_basis_points(if correct { 10_000 } else { 0 }).unwrap(),
        )
    }
}

fn digest(value: impl serde::Serialize) -> Digest {
    format!("{:x}", Sha256::digest(serde_json::to_vec(&value).unwrap()))
        .try_into()
        .unwrap()
}

pub struct Check {
    case: Case,
    run: ExperimentRef,
    spec: ExperimentSpec,
    scorer: PreparedEvaluator,
}

impl Check {
    pub fn new(baseline: HarnessBinding, candidate: &HarnessPrepareReceipt) -> Result<Self> {
        Self::prepare(
            "held-out",
            baseline,
            &candidate.revision,
            Case {
                task: TASK,
                label: LABEL,
                limits: worker::LIMITS,
                initial: worker::INITIAL,
                invoices: false,
            },
        )
    }

    pub fn invoices(
        key: &str,
        baseline: HarnessBinding,
        candidate: &HarnessRevisionRef,
        task: super::harness2::Task,
    ) -> Result<Self> {
        Self::prepare(key, baseline, candidate, validation(task))
    }

    fn prepare(
        key: &str,
        baseline: HarnessBinding,
        candidate: &HarnessRevisionRef,
        case: Case,
    ) -> Result<Self> {
        let run = ExperimentRef {
            origin: baseline.agent_ref.clone(),
            key: OperationKey::new(key).unwrap(),
        };
        let evaluator = ComponentRef {
            role: ComponentRole::Evaluator,
            owner: "example.judge".into(),
            id: if case.invoices {
                "invoice-exact"
            } else {
                "exact"
            }
            .into(),
            revision: "v1".into(),
            contract_version: 1,
        };
        let registry = ExtensionRegistry::new();
        let key = registry.register(&evaluator.owner, None, |r| {
            r.evaluator(
                &evaluator.id,
                ComponentVersion::new(&evaluator.revision, 1)?,
                Exact,
            )
        })?;
        let scorer = PreparedEvaluator::from_snapshot(&registry.snapshot()?, &evaluator, &key)?;
        let limits = case.limits;
        let spec = ExperimentSpec {
            baseline,
            candidate: candidate.clone(),
            cases: CaseSetRef {
                digest: digest((case.task, case.label)),
                partition: Partition::HeldOut,
            },
            evaluator,
            initial_evidence: digest(case.initial),
            model: worker::model(),
            case_count: 1,
            repetitions: 1,
            parallelism: 1,
            budget: HarnessLimits {
                max_model_rounds: 2 * (limits.max_model_rounds + u32::from(case.invoices)),
                max_tool_calls: 2 * limits.max_tool_calls,
                max_output_bytes: 2 * (limits.max_output_bytes + u32::from(case.invoices) * 6),
                max_children: if case.invoices { 2 } else { 0 },
                max_depth: u8::from(case.invoices),
            },
        };
        Ok(Self {
            run,
            spec,
            scorer,
            case,
        })
    }

    pub async fn execute(&self, trials: &Trials<'_>, digest: &str) -> Result<ExperimentReport> {
        let submit = trials.host.control.clone().with_request_limits(
            trials.stop.clone(),
            trials.deadline,
            trials.reserve.clone(),
        )?;
        let base = &self.spec.baseline;
        for (arm, name, revision, expected) in [
            (
                Arm::Baseline,
                "hold-base",
                &base.revision,
                base.digest.as_str(),
            ),
            (Arm::Candidate, "hold-edited", &self.spec.candidate, digest),
        ] {
            let mut worker = trials.worker(
                &format!("{}-{name}", self.run.key.as_str()),
                revision,
                expected,
            )?;
            let input = submit.submit_trial(
                &self.run,
                &self.spec,
                0,
                arm,
                0,
                &worker.pin.agent_ref,
                self.case.task,
            )?;
            trials.drive(&mut worker, &input.request_id).await?;
            if arm == Arm::Baseline && !self.case.invoices {
                let partial = self.report(trials.host)?;
                assert_eq!(partial.baseline.observed_mean_bps, Some(0));
                assert_eq!(partial.candidate.observed_mean_bps, None);
                assert!(partial.candidate.usage.is_none());
            }
        }
        let report = self.report(trials.host)?;
        assert_eq!(report.state, ReportState::Provisional {});
        if self.case.invoices {
            return Ok(report);
        }
        for (arm, score) in [(&report.baseline, 0), (&report.candidate, 10_000)] {
            assert_eq!(
                (arm.requested, arm.scored, arm.observed_mean_bps),
                (1, 1, Some(score))
            );
            let usage = arm.usage.as_ref().unwrap();
            assert_eq!(usage.model_calls, 2.into());
            assert_eq!(usage.output_tokens, None);
        }
        println!(
            "Held-out provisional scores: baseline 0/10000, candidate 10000/10000, 2/2 scored"
        );
        Ok(report)
    }

    pub fn report(&self, host: &Host) -> Result<ExperimentReport> {
        let mut facts = Vec::new();
        let roster = host.control.trial_members(&self.run)?;
        for member in &roster {
            if member.submission.state != aw_store::QueueState::Settled {
                continue;
            }
            let id = member
                .submission
                .turn_id
                .ok_or(Error::Unavailable("missing Turn"))?;
            let trial = TrialRef {
                experiment_ref: self.run.clone(),
                case_index: member.case_index,
                arm: member.arm,
                repetition: member.repetition,
                execution: TurnRef::new(format!("{}/t:{id}", member.agent_ref)).unwrap(),
            };
            let observed =
                host.control
                    .settled_member(&self.run, &self.spec, member, self.case.task)?;
            facts.push((trial, observed));
        }
        let rows = facts
            .iter()
            .map(|(trial, (send, turn, admitted, usage))| RecordedTrial {
                trial: trial.clone(),
                case: ReleasedCase {
                    set: &self.spec.cases,
                    index: trial.case_index,
                    text: self.case.label,
                },
                send,
                turn,
                admitted,
                usage: usage.as_ref(),
            })
            .collect::<Vec<_>>();
        let report = provisional_report(&self.run, &self.spec, &self.scorer, &rows)?;
        // Scoring invokes application code. Do not release stale facts after it.
        for (trial, _) in &facts {
            host.recheck(&trial.execution)?;
        }
        if host.control.trial_members(&self.run)? != roster {
            return Err(Error::Conflict("roster changed; rebuild the report"));
        }
        Ok(report)
    }
}
