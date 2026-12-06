use super::*;
use crate::harness::evaluation::{EvaluationInput, EvaluationResult, Evaluator, Score};
use aw_control::{
    inference::InferenceTargetRef, ComponentRef, ComponentRole, HarnessLimits, SendOperation,
    TurnRef, TurnResult,
};
use std::sync::Arc;

#[test]
fn usage_checks_only_publishable_totals_without_wrapping() {
    let metric = |input, output| {
        trial_usage(&UsageSummary {
            model_calls: 1,
            input_tokens: input,
            output_tokens: Some(output),
            calls_without_complete_usage: u64::from(input.is_none()),
        })
    };
    let mut rows = vec![metric(Some(u64::MAX), 1), metric(Some(1), 2)];
    assert!(aggregate_usage(&rows, 2).is_err());
    assert_eq!(aggregate_usage(&rows, 3).unwrap(), None);
    rows.push(metric(None, 3));
    let total = aggregate_usage(&rows, 3).unwrap().unwrap();
    assert_eq!(
        (total.input_tokens, total.output_tokens),
        (None, Some(6.into()))
    );
    assert_eq!(total.model_calls.get(), 3);
    assert_eq!(total.calls_without_complete_usage.get(), 1);
    rows[0].model_calls = u64::MAX.into();
    assert!(aggregate_usage(&rows, 3).is_err());
}

#[test]
fn pre_admission_key_v1_vector() {
    let run = ExperimentRef {
        origin: "/d:d/i:i/p:p/a:baseline".parse().unwrap(),
        key: "compare".parse().unwrap(),
    };
    let digest = Digest::try_from("a".repeat(64)).unwrap();
    assert_eq!(
        send_key(&run, &digest, 2, Arm::Candidate, 3)
            .unwrap()
            .as_str(),
        "619420cd44bdb8b9948414a1ddafddfa871a99d3987550ec32d6af342327284d"
    );
}

struct Judge;
impl Evaluator for Judge {
    fn evaluate(&self, input: EvaluationInput<'_>) -> EvaluationResult {
        match input.answer().bytes().next() {
            Some(b) => EvaluationResult::Scored(Score::from_basis_points(u16::from(b)).unwrap()),
            None => EvaluationResult::Inconclusive,
        }
    }
}

#[test]
fn canonical_order_score_denominator_and_manifest_content() {
    // Trial Agents can be isolated from the baseline Agent; attachment needn't succeed.
    let run = ExperimentRef {
        origin: "/d:d/i:i/p:p/a:baseline".parse().unwrap(),
        key: "compare".parse().unwrap(),
    };
    let digest = || Digest::try_from("a".repeat(64)).unwrap();
    let spec = ExperimentSpec {
        baseline: HarnessBinding {
            agent_ref: run.origin.clone(),
            revision: "r1".parse().unwrap(),
            digest: "b".repeat(64),
            binding_revision: 7.into(),
        },
        candidate: "r2".parse().unwrap(),
        cases: CaseSetRef {
            digest: digest(),
            partition: Partition::HeldOut,
        },
        evaluator: ComponentRef {
            role: ComponentRole::Evaluator,
            owner: "judge".into(),
            id: "score".into(),
            revision: "v1".into(),
            contract_version: 1,
        },
        initial_evidence: digest(),
        model: InferenceTargetRef {
            account_id: "local".into(),
            inference_executor: "native".into(),
            model: "m".into(),
        },
        case_count: 1,
        repetitions: 3,
        parallelism: 1,
        budget: HarnessLimits {
            max_model_rounds: 3,
            max_tool_calls: 0,
            max_children: 0,
            max_depth: 0,
            max_output_bytes: 1024,
        },
    };
    let evaluator = PreparedEvaluator {
        reference: spec.evaluator.clone(),
        evaluator: Arc::new(Judge),
    };
    let isolated = HarnessBinding {
        agent_ref: "/d:d/i:i/p:p/a:trial".parse().unwrap(),
        binding_revision: 1.into(),
        ..spec.baseline.clone()
    };
    let facts: Vec<_> = ["A", "B", ""]
        .into_iter()
        .enumerate()
        .map(|(i, answer)| {
            let id = i as u64 + 1;
            let execution: TurnRef = format!("{}/t:{id}", isolated.agent_ref).parse().unwrap();
            let trial = TrialRef {
                experiment_ref: run.clone(),
                case_index: 0,
                arm: Arm::Baseline,
                repetition: i as u8,
                execution: execution.clone(),
            };
            let send = OperationLookup {
                operation_key: trial_send_key(&run, &spec, 0, trial.arm, trial.repetition).unwrap(),
                operation: Some(OperationView::AgentsSend(SendOperation {
                    agent_ref: isolated.agent_ref.clone(),
                    receipt: InputSubmission {
                        request_id: format!("input-{id}"),
                        state: QueueState::Settled,
                        revision: 3.into(),
                        turn_id: Some(id.into()),
                    },
                })),
            };
            let turn = JobLookup {
                execution_ref: execution.clone(),
                observation: Some(TurnObservation {
                    status: TurnStatus::Completed,
                    attachment: TurnAttachment::Conflict,
                    provider_dispatch_unknown: false,
                    result: Some(TurnResult {
                        answer: answer.into(),
                        answer_truncated: false,
                        needs_reconciliation: false,
                    }),
                }),
            };
            let admitted = TurnHarnessLookup {
                execution_ref: execution,
                binding: Some(isolated.clone()),
            };
            (trial, send, turn, admitted)
        })
        .collect();
    let usage = UsageSummary::default(); // known zero, not missing
    let mut rows: Vec<_> = facts
        .iter()
        .map(|(trial, send, turn, admitted)| RecordedTrial {
            trial: trial.clone(),
            case: ReleasedCase {
                set: &spec.cases,
                index: 0,
                text: "held out",
            },
            send,
            turn,
            admitted,
            usage: Some(&usage),
        })
        .collect();
    let report =
        |rows: &[RecordedTrial<'_>]| provisional_report(&run, &spec, &evaluator, rows).unwrap();
    let full = report(&rows);
    assert_eq!(
        (
            full.baseline.requested,
            full.baseline.outcomes.completed,
            full.baseline.scored
        ),
        (3, 3, 2)
    );
    assert_eq!(full.baseline.observed_mean_bps, Some(65)); // floor((65 + 66) / 2)
    assert_eq!(full.baseline.usage, Some(trial_usage(&usage)));
    assert_eq!(full.candidate.usage, None);
    rows.reverse();
    rows[0].case.text = "not manifest content";
    assert_eq!(report(&rows), full);
    let partial = report(&rows[1..]);
    assert_eq!(partial.baseline.usage, None);
    assert_eq!(partial.baseline.requested, 3);
    rows[0].usage = None;
    let unknown = report(&rows);
    assert_eq!(unknown.baseline.usage, None);
    assert_ne!(unknown.trial_manifest, full.trial_manifest);
    assert_ne!(unknown.trial_manifest, partial.trial_manifest);
}
