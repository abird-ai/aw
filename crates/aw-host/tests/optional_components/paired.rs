//! Pure projection boundary tests, not owner-issued execution evidence.
use super::*;
use aw_control::{
    experiments::*, HarnessBinding, InputSubmission, JobLookup, OperationLookup, OperationView,
    QueueState, SendOperation, TurnAttachment, TurnHarnessLookup, TurnObservation, TurnRef,
    TurnResult, TurnStatus,
};
use paired::{provisional_report, trial_send_key, RecordedTrial};

struct Case {
    spec: ExperimentSpec,
    run: ExperimentRef,
    send: OperationLookup,
    turn: JobLookup,
    binding: TurnHarnessLookup,
    evaluator: PreparedEvaluator,
    calls: Arc<AtomicUsize>,
}
impl Case {
    fn new() -> Result<Self> {
        let judge = component(ComponentRole::Evaluator);
        let root = ExtensionRegistry::new();
        let calls = Arc::new(AtomicUsize::new(0));
        let k = root.register(&judge.owner, None, |r| {
            r.evaluator(
                &judge.id,
                ComponentVersion::new("v1", 1)?,
                ExactMatch(calls.clone()),
            )
        })?;
        let evaluator = PreparedEvaluator::from_snapshot(&root.snapshot()?, &judge, &k)?;
        let origin: AgentRef = "/d:d/i:i/p:p/a:base".parse().unwrap();
        let run = ExperimentRef {
            origin: origin.clone(),
            key: "pair".parse().unwrap(),
        };
        let base = HarnessBinding {
            agent_ref: origin,
            revision: "base".parse().unwrap(),
            digest: "3".repeat(64),
            binding_revision: 1.into(),
        };
        let spec = ExperimentSpec {
            baseline: base.clone(),
            candidate: "candidate".parse().unwrap(),
            cases: CaseSetRef {
                digest: Digest::try_from("1".repeat(64)).unwrap(),
                partition: Partition::HeldOut,
            },
            evaluator: judge,
            initial_evidence: Digest::try_from("2".repeat(64)).unwrap(),
            model: InferenceTargetRef {
                account_id: "local".into(),
                inference_executor: "here".into(),
                model: "m".into(),
            },
            case_count: 2,
            repetitions: 1,
            parallelism: 1,
            budget: graph().limits,
        };
        let agent: AgentRef = "/d:d/i:i/p:p/a:trial".parse().unwrap();
        let execution: TurnRef = format!("{agent}/t:2").parse().unwrap();
        let send = OperationLookup {
            operation_key: trial_send_key(&run, &spec, 0, Arm::Baseline, 0)?,
            operation: Some(OperationView::AgentsSend(SendOperation {
                agent_ref: agent.clone(),
                receipt: InputSubmission {
                    request_id: format!("ho_{}", "a".repeat(64)),
                    state: QueueState::Settled,
                    revision: 4.into(),
                    turn_id: Some(2.into()),
                },
            })),
        };
        let turn = JobLookup {
            execution_ref: execution.clone(),
            observation: Some(TurnObservation {
                status: TurnStatus::Completed,
                attachment: TurnAttachment::Attached,
                provider_dispatch_unknown: false,
                result: Some(TurnResult {
                    answer: "answer".into(),
                    answer_truncated: false,
                    needs_reconciliation: false,
                }),
            }),
        };
        let binding = TurnHarnessLookup {
            execution_ref: execution,
            binding: Some(HarnessBinding {
                agent_ref: agent,
                ..base
            }),
        };
        Ok(Self {
            spec,
            run,
            send,
            turn,
            binding,
            evaluator,
            calls,
        })
    }
    fn row(&self, case_index: u16) -> RecordedTrial<'_> {
        RecordedTrial {
            trial: TrialRef {
                experiment_ref: self.run.clone(),
                case_index,
                arm: Arm::Baseline,
                repetition: 0,
                execution: self.turn.execution_ref.clone(),
            },
            case: ReleasedCase {
                set: &self.spec.cases,
                index: case_index,
                text: "answer",
            },
            send: &self.send,
            turn: &self.turn,
            admitted: &self.binding,
            usage: None,
        }
    }
    fn report(&self, rows: &[RecordedTrial<'_>]) -> Result<ExperimentReport> {
        provisional_report(&self.run, &self.spec, &self.evaluator, rows)
    }
}

#[test]
fn an_original_send_cannot_be_relabelled_or_counted_twice() -> Result<()> {
    let c = Case::new()?;
    assert!(
        c.report(&[c.row(1)]).is_err(),
        "same send, different declared case"
    );
    assert!(c.report(&[c.row(0), c.row(0)]).is_err());
    let mut other = c.send.clone();
    other.operation_key = trial_send_key(&c.run, &c.spec, 1, Arm::Baseline, 0)?;
    assert!(
        c.report(&[
            c.row(0),
            RecordedTrial {
                send: &other,
                ..c.row(1)
            }
        ])
        .is_err(),
        "distinct keys cannot reuse an execution"
    );
    assert_eq!(c.calls.load(Ordering::Relaxed), 0);
    let mut partial = c.send.clone();
    let Some(OperationView::AgentsSend(op)) = &mut partial.operation else {
        unreachable!()
    };
    op.receipt.state = QueueState::Inspected;
    assert!(c
        .report(&[RecordedTrial {
            send: &partial,
            ..c.row(0)
        }])
        .is_err());
    let mut wrong = c.binding.clone();
    wrong.binding.as_mut().unwrap().digest = "4".repeat(64);
    assert!(c
        .report(&[RecordedTrial {
            admitted: &wrong,
            ..c.row(0)
        }])
        .is_err());
    let mut other_spec = c.spec.clone();
    other_spec.initial_evidence = Digest::try_from("f".repeat(64)).unwrap();
    assert!(provisional_report(&c.run, &other_spec, &c.evaluator, &[c.row(0)]).is_err());
    assert_eq!(c.calls.load(Ordering::Relaxed), 0);
    Ok(())
}

#[test]
fn execution_coverage_is_not_score_or_token_coverage() -> Result<()> {
    let mut c = Case::new()?;
    let empty = c.report(&[])?;
    assert_eq!((empty.baseline.requested, empty.baseline.scored), (2, 0));
    assert!(empty.baseline.usage.is_none() && empty.baseline.observed_mean_bps.is_none());
    let full_answer = c.report(&[c.row(0)])?;
    assert_eq!(full_answer.baseline.observed_mean_bps, Some(10000));
    c.turn
        .observation
        .as_mut()
        .unwrap()
        .result
        .as_mut()
        .unwrap()
        .answer_truncated = true;
    let partial = c.report(&[c.row(0)])?;
    assert_eq!(
        (partial.baseline.outcomes.completed, partial.baseline.scored),
        (1, 0)
    );
    assert_ne!(partial.trial_manifest, full_answer.trial_manifest);
    c.turn.observation.as_mut().unwrap().status = TurnStatus::Cancelled;
    c.turn
        .observation
        .as_mut()
        .unwrap()
        .provider_dispatch_unknown = true;
    let cancelled = c.report(&[c.row(0)])?;
    assert_eq!(
        (
            cancelled.baseline.outcomes.cancelled,
            cancelled.baseline.scored
        ),
        (1, 0)
    );
    assert_ne!(partial.trial_manifest, cancelled.trial_manifest);
    assert_eq!(c.calls.load(Ordering::Relaxed), 1);
    Ok(())
}
