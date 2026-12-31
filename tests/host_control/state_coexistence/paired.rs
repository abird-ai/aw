//! Local HP-7 qualification: the fixture admits ordinary Inputs, not experiment Jobs.
use super::*;
use aw_agent_core::{ComponentVersion, ExtensionRegistry, Role};
use aw_control::{inference::InferenceTargetRef, ComponentRef, ComponentRole};
use aw_host::harness::evaluation::{
    paired::{provisional_report, trial_send_key, RecordedTrial},
    *,
};
use sha2::{Digest as _, Sha256};
use std::sync::atomic::{AtomicUsize, Ordering};
use Arm::{Baseline, Candidate};

#[path = "membership.rs"]
mod membership;

const INITIAL: u64 = 40;
const VARIANT: &str = "Prefix the final receipt with 'receipt: '.";
// Only the first column is dispatched. The second is released to the scorer.
const CASES: [(&str, &str); 2] = [
    (
        "increment and report the receipt",
        "judge-only:receipt: published 1",
    ),
    ("offline unavailable", "judge-only:unavailable"),
];

struct Exact;
impl Evaluator for Exact {
    fn evaluate(&self, input: EvaluationInput<'_>) -> EvaluationResult {
        let correct = input.case().strip_prefix("judge-only:") == Some(input.answer());
        EvaluationResult::Scored(
            Score::from_basis_points(if correct { 10_000 } else { 0 }).unwrap(),
        )
    }
}

struct Offline {
    expected: InferenceTargetRef,
    entries: AtomicUsize,
}
impl Provider for Offline {
    fn preflight(
        &self,
        intent: aw_agent_core::ModelIntent<'_>,
    ) -> aw_agent_core::Result<aw_agent_core::RequestSupport> {
        intent.text(true)
    }

    fn invoke<'a>(
        &'a self,
        call: aw_agent_core::ModelCall<'a>,
        out: &'a mut aw_agent_core::ModelOutput<'_>,
    ) -> aw_agent_core::ModelFuture<'a> {
        let messages = call.request().messages();
        let model = call.request().model();
        Box::pin(async move {
            let ctx = call.context().expect("bypassed identity-aware invocation");
            self.entries.fetch_add(1, Ordering::Relaxed);
            let who = &ctx.identity;
            assert_eq!(model, self.expected.model);
            assert_eq!(who.model, self.expected.model);
            assert_eq!(who.account_id, self.expected.account_id);
            assert_eq!(who.inference_executor, self.expected.inference_executor);
            assert!(messages.iter().all(|m| !m.content.contains("judge-only:")));
            let last = messages.last().unwrap();
            if last.role == Role::User && last.content == "offline unavailable" {
                // Trusted local adapter has neither emitted output nor entered a Tool/vendor.
                return Err(Error::BeforeDispatch("offline unavailable"));
            }
            // Deterministic model of one instruction edit. It sees the original
            // projected messages, never an arm ID, case label or expected score.
            if last.role == Role::Tool
                && messages
                    .iter()
                    .any(|m| m.role == Role::System && m.content.contains(VARIANT))
            {
                out.text("receipt: ")?;
            }
            let reply = native::CounterProvider.invoke(call, out).await?;
            if last.role != Role::Tool {
                return Ok(reply);
            }
            let (mut meta, calls, context) = reply.into_parts();
            meta.usage.output_tokens = None;
            aw_agent_core::ModelReply::from_parts(meta, calls, context)
        })
    }
}

fn digest(value: &impl serde::Serialize) -> Digest {
    format!("{:x}", Sha256::digest(serde_json::to_vec(value).unwrap()))
        .try_into()
        .unwrap()
}

fn baseline(
    control: &Control<agent_jobs::Router>,
    run: &ExperimentRef,
) -> aw_control::HarnessBinding {
    let reply = control.dispatch(request(
        "baseline",
        Call::JobsGet(run.origin.clone().into()),
        None,
    ));
    let ResultValue::JobsGet(aw_control::JobSnapshot::Snapshot {
        value:
            aw_control::JobSnapshotValue::Agent {
                selected_harness: aw_control::HarnessSelection::Bound(binding),
                ..
            },
        ..
    }) = result(&reply)
    else {
        panic!("missing baseline binding")
    };
    binding.clone()
}

fn comparison_spec(
    baseline: aw_control::HarnessBinding,
    candidate: aw_control::HarnessRevisionRef,
) -> ExperimentSpec {
    ExperimentSpec {
        baseline,
        candidate,
        cases: CaseSetRef {
            digest: digest(&CASES),
            partition: Partition::HeldOut,
        },
        evaluator: ComponentRef {
            role: ComponentRole::Evaluator,
            owner: "fixture.judge".into(),
            id: "exact".into(),
            revision: "v1".into(),
            contract_version: 1,
        },
        initial_evidence: digest(&INITIAL),
        model: InferenceTargetRef {
            account_id: "fixture".into(),
            inference_executor: "local".into(),
            model: "model".into(),
        },
        case_count: CASES.len().try_into().unwrap(),
        repetitions: 1,
        parallelism: 1,
        budget: aw_control::HarnessLimits {
            max_model_rounds: 6,
            max_tool_calls: 3,
            max_output_bytes: 384,
            max_children: 0,
            max_depth: 0,
        },
    }
}

fn observe(
    control: &Control<agent_jobs::Router>,
    run: &ExperimentRef,
    spec: &ExperimentSpec,
    scorer: &PreparedEvaluator,
) -> Result<ExperimentReport> {
    // Only the run crosses the membership lookup. Recover the exact key, Input
    // and allocated Turn from original custody, never by enumerating possible sends.
    let spec_digest = spec.digest().unwrap();
    let mut facts = Vec::new();
    for m in control.trial_members(run)? {
        assert_eq!(m.spec_digest, spec_digest);
        assert_eq!(
            m.send_key,
            trial_send_key(run, spec, m.case_index, m.arm, m.repetition)?
        );
        if m.submission.state != QueueState::Settled {
            continue; // retained membership, not yet a scoreable observation
        }
        let id = m
            .submission
            .turn_id
            .expect("settled member allocated a Turn");
        let trial = TrialRef {
            experiment_ref: run.clone(),
            case_index: m.case_index,
            arm: m.arm,
            repetition: m.repetition,
            execution: TurnRef::new(format!("{}/t:{id}", m.agent_ref)).unwrap(),
        };
        // Use the enumerated member itself: these refs alone would not fence a restore.
        let observed = control.settled_member(run, spec, &m, CASES[usize::from(m.case_index)].0)?;
        facts.push((trial, m.submission.request_id, observed));
    }
    let rows = facts
        .iter()
        .map(|(trial, input, (send, turn, admitted, usage))| {
            let index = trial.case_index;
            let Some(OperationView::AgentsSend(original)) = &send.operation else {
                panic!("missing original send")
            };
            assert_eq!(&original.receipt.request_id, input);
            assert_eq!(original.receipt.state, aw_control::QueueState::Settled);
            let usage = usage.as_ref().expect("journaled invocation");
            assert_eq!(usage.output_tokens, None);
            assert_eq!(usage.calls_without_complete_usage, 1);
            let expected = if index == 0 { (2, Some(14)) } else { (1, None) };
            assert_eq!((usage.model_calls, usage.input_tokens), expected);
            RecordedTrial {
                trial: trial.clone(),
                case: ReleasedCase {
                    set: &spec.cases,
                    index,
                    text: CASES[usize::from(index)].1,
                },
                send,
                turn,
                admitted,
                usage: Some(usage),
            }
        })
        .collect::<Vec<_>>();
    provisional_report(run, spec, scorer, &rows)
}

#[tokio::test]
async fn bounded_offline_pair_projects_only_settled_original_trials() -> Result<()> {
    let temp = private_temp()?;
    let caller = PrincipalId::new("local")?;
    let store = SessionStore::open(&temp.0.join("store"))?;
    let service = Service::from_store(store.clone());
    let router = Arc::new(agent_jobs::Router::new(store.clone(), caller.clone(), 1)?);
    let root = Site::new(&temp, &store, &caller, "production")?;
    let ctx = origin(&caller, &root.target)?;
    let run = ExperimentRef {
        origin: AgentRef::new(&root.target).unwrap(),
        key: OperationKey::new("offline-comparison").unwrap(),
    };
    let control = Control::new(
        service.clone(),
        caller.clone(),
        root.target.clone(),
        run.origin.project_ref().to_owned(),
        router.clone(),
    )?;
    let fresh = || Arc::new(publication::channel(INITIAL).0);
    let protected = fresh();
    let initial = protected.current()?;
    let (production, production_owner, installed) = native::install(
        &store,
        &caller,
        &root,
        protected.clone(),
        Behavior::Immediate,
    )?;
    // The root never receives a trial. Both immutable revision refs belong to this
    // original publication scope, not to fresh independently prepared lookalikes.
    let baseline = baseline(&control, &run);
    assert_eq!(baseline.agent_ref, run.origin);
    assert_eq!(baseline.revision.as_str(), installed.revision);
    let harnesses = service.harnesses();
    let mut variant = harnesses.fork(&ctx, baseline.revision.as_str(), None)?;
    variant.instructions.push(VARIANT.into());
    let per_turn = variant.limits;
    let candidate = harnesses.prepare(&ctx, "counter-variant", variant)?;
    assert_eq!(candidate.scope_agent_ref, run.origin);
    assert_ne!(candidate.digest, baseline.digest);

    let registry = ExtensionRegistry::new();
    let spec = comparison_spec(baseline, candidate.revision);
    assert_eq!(spec.initial_evidence, digest(&initial.value));
    let evaluator = &spec.evaluator;
    let key = registry.register(&evaluator.owner, None, |r| {
        r.evaluator(
            &evaluator.id,
            ComponentVersion::new(&evaluator.revision, 1)?,
            Exact,
        )
    })?;
    let scorer = PreparedEvaluator::from_snapshot(&registry.snapshot()?, evaluator, &key)?;
    let spec_digest = spec.digest().unwrap(); // immutable before first dispatch
    let empty = observe(&control, &run, &spec, &scorer)?;
    for arm in [&empty.baseline, &empty.candidate] {
        assert_eq!(
            (arm.requested, arm.scored, &arm.outcomes, &arm.usage),
            (2, 0, &TrialOutcomes::default(), &None)
        );
    }
    // Homogeneous reservations, charged once at entry to *each* send. There is one
    // selected Write, no child/delegation port and no paid judge. An early error
    // spends its whole reservation, not the observed receipt cost.
    assert_eq!(
        (
            per_turn.max_model_rounds,
            per_turn.max_tool_calls,
            per_turn.max_output_bytes
        ),
        (2, 1, 128)
    );
    let permits = [
        spec.budget.max_model_rounds / per_turn.max_model_rounds,
        spec.budget.max_tool_calls / per_turn.max_tool_calls,
        spec.budget.max_output_bytes / per_turn.max_output_bytes,
    ]
    .into_iter()
    .min()
    .unwrap();
    let budget = Arc::new(tokio::sync::Semaphore::new(permits as usize));
    let credits = budget.clone();
    let submitter = control.clone().with_request_limits(
        CancellationToken::new(),
        tokio::time::Instant::now() + Duration::from_secs(60),
        Arc::new(move || {
            credits
                .try_acquire()
                .map(|p| p.forget())
                .map_err(|_| Error::Limit("trial budget exhausted"))
        }),
    )?;
    let provider = Arc::new(Offline {
        expected: spec.model.clone(),
        entries: AtomicUsize::new(0),
    });
    let mut attempted = Vec::new();
    for case_index in 0..spec.case_count {
        let order = if case_index % 2 == 0 {
            [Baseline, Candidate]
        } else {
            [Candidate, Baseline]
        };
        for arm in order {
            let key = trial_send_key(&run, &spec, case_index, arm, 0)?;
            let site = Site::new(
                &temp,
                &store,
                &caller,
                &format!("case-{case_index}-{arm:?}"),
            )?;
            let state = fresh();
            let before = state.current()?;
            assert_eq!((before.generation, before.value), (0, initial.value));
            assert!(!Arc::ptr_eq(&protected, &state));
            let (revision, digest) = if arm == Baseline {
                (&spec.baseline.revision, &spec.baseline.digest)
            } else {
                (&spec.candidate, &candidate.digest)
            };
            let (mut agent, owner, pin) = native::install(
                &store,
                &caller,
                &site,
                state.clone(),
                Behavior::Pinned {
                    origin: ctx,
                    revision,
                    provider: provider.clone(),
                    parked: None,
                },
            )?;
            assert_eq!(
                (&pin.agent_ref, pin.revision.as_str(), &pin.digest),
                (&site.target, revision.as_str(), digest)
            );
            router.register_live_owner(
                &site.target,
                owner.clone(),
                agent.tool_binding_authority(),
            )?;
            let prompt = CASES[usize::from(case_index)].0;
            attempted.push((case_index, arm));
            let sent = submitter.submit_trial(
                &run,
                &spec,
                case_index,
                arm,
                0,
                &AgentRef::new(&site.target).unwrap(),
                prompt,
            );
            if case_index == 1 && arm == Baseline {
                assert!(matches!(sent, Err(Error::Limit("trial budget exhausted"))));
                assert!(owner.queue_list()?.is_empty());
                assert!(service.operations().get(&ctx, key.as_str())?.is_none());
                assert!(Arc::ptr_eq(&before, &state.current()?));
            } else {
                let input = sent?;
                if case_index == 0 && arm == Baseline {
                    assert_eq!(control.trial_members(&run)?.len(), 1);
                    assert_eq!(empty, observe(&control, &run, &spec, &scorer)?);
                }
                let admitted = owner.admit_next_queued(&agent)?.expect("admitted Input");
                assert_eq!(admitted.request.request_id, input.request_id);
                let turn_id = admitted.claim.unwrap().turn_id;
                let execution = TurnRef::new(format!("{}/t:{turn_id}", site.target)).unwrap();
                let turn = owner
                    .run_once(&mut agent, |_| Ok(()))
                    .await?
                    .expect("ran once");
                assert_eq!(turn.id, turn_id);
                assert_eq!(turn.prompt, prompt);
                assert_eq!(harnesses.for_turn(&ctx, execution.as_str())?, Some(pin));
                let after = state.current()?;
                if case_index == 0 {
                    assert_eq!(turn.outcome, TurnOutcome::Completed, "{:?}", turn.error);
                    assert_eq!(
                        turn.answer,
                        if arm == Baseline {
                            "published 1"
                        } else {
                            "receipt: published 1"
                        }
                    );
                    assert!(
                        matches!(turn.tool_records.as_slice(), [write] if write.call.name == "increment" && write.status == ToolStatus::Succeeded)
                    );
                    assert_eq!((after.generation, after.value), (1, INITIAL + 1));
                } else {
                    assert_eq!(turn.outcome, TurnOutcome::Failed, "{:?}", turn.error);
                    assert!(turn.tool_records.is_empty() && turn.answer.is_empty());
                    assert!(Arc::ptr_eq(&before, &after));
                }
                assert_eq!(
                    owner.queue_fact(&input.request_id)?.state,
                    QueueState::Settled
                );
                if case_index == 0 && arm == Candidate {
                    let other = trial_send_key(&run, &spec, 0, Baseline, 0)?;
                    let wrong = InferenceTargetRef {
                        model: "other".into(),
                        ..spec.model.clone()
                    };
                    for (k, model, text) in [
                        (&other, &spec.model, prompt),
                        (&key, &wrong, prompt),
                        (&key, &spec.model, CASES[1].0),
                    ] {
                        assert!(control.settled_trial(k, &execution, model, text).is_err());
                    }
                }
            }
            router.clear_live_owner(&site.target)?;
        }
    }
    assert_eq!(
        attempted,
        [(0, Baseline), (0, Candidate), (1, Candidate), (1, Baseline)]
    );
    assert_eq!(budget.available_permits(), 0);
    assert_eq!(provider.entries.load(Ordering::Relaxed), 5);
    assert_eq!(control.trial_members(&run)?.len(), 3);
    let report = observe(&control, &run, &spec, &scorer)?;
    assert_eq!(report.start.spec_digest, spec_digest);
    assert_eq!(report.state, ReportState::Provisional {});
    let partial = ArmReport {
        requested: 2,
        scored: 1,
        observed_mean_bps: Some(0), // observed wrong answer, not missing evidence
        outcomes: TrialOutcomes {
            completed: 1,
            ..Default::default()
        },
        usage: None, // no receipt at all for second baseline
    };
    assert_eq!(report.baseline, partial);
    assert_eq!(
        report.candidate,
        ArmReport {
            observed_mean_bps: Some(10_000),
            outcomes: TrialOutcomes {
                failed: 1,
                ..partial.outcomes
            },
            usage: Some(TrialUsage {
                model_calls: 3.into(),
                input_tokens: None,
                output_tokens: None,
                calls_without_complete_usage: 2.into()
            }),
            ..partial
        }
    );
    assert_eq!(provider.entries.load(Ordering::Relaxed), 5);
    assert!(Arc::ptr_eq(&initial, &protected.current()?));
    assert!(production_owner.queue_list()?.is_empty());
    assert_eq!(harnesses.binding(&ctx, &root.target)?, Some(installed));

    // Reopen the original receipts without reattaching any Agent, writer or provider.
    drop((
        production,
        production_owner,
        submitter,
        control,
        router,
        service,
        store,
    ));
    let reopened = SessionStore::open(&temp.0.join("store"))?;
    let observer = Arc::new(agent_jobs::Router::new(
        reopened.clone(),
        caller.clone(),
        1,
    )?);
    let control = Control::new(
        Service::from_store(reopened.clone()),
        caller.clone(),
        root.target,
        run.origin.project_ref().to_owned(),
        observer,
    )?;
    assert_eq!(report, observe(&control, &run, &spec, &scorer)?);

    // Even restoring the very same receipts invalidates the pre-restore roster.
    // No slot from that generation may be used to finish a mixed report.
    let roster = control.trial_members(&run)?;
    assert_eq!(roster.len(), 3);
    let backup = temp.0.join("settled.sqlite3");
    reopened.backup(&backup)?;
    reopened.restore_backup(&backup)?;
    for m in roster {
        assert!(control
            .settled_member(&run, &spec, &m, CASES[usize::from(m.case_index)].0)
            .is_err());
    }
    assert_eq!(report, observe(&control, &run, &spec, &scorer)?);
    assert_eq!(provider.entries.load(Ordering::Relaxed), 5);
    Ok(())
}

#[tokio::test]
async fn edited_pending_trial_cannot_be_scored_under_either_task_text() -> Result<()> {
    let temp = private_temp()?;
    let caller = PrincipalId::new("local")?;
    let store = SessionStore::open(&temp.0.join("store"))?;
    let site = Site::new(&temp, &store, &caller, "edited")?;
    let ctx = origin(&caller, &site.target)?;
    let router = Arc::new(agent_jobs::Router::new(store.clone(), caller.clone(), 1)?);
    let (mut agent, owner, _) = native::install(
        &store,
        &caller,
        &site,
        Arc::new(publication::channel(INITIAL).0),
        Behavior::Immediate,
    )?;
    router.register_live_owner(&site.target, owner.clone(), agent.tool_binding_authority())?;
    let service = Service::from_store(store);
    let control = Control::new(
        service.clone(),
        caller.clone(),
        site.target.clone(),
        site.target.rsplit_once("/a:").unwrap().0.to_owned(),
        router.clone(),
    )?;
    let key = OperationKey::new("edited-case").unwrap();
    let input = service.agents().send(
        &ctx,
        key.as_str(),
        &site.target,
        "expected",
        None,
        router.as_ref(),
    )?;
    let model = InferenceTargetRef {
        account_id: "fixture".into(),
        inference_executor: "local".into(),
        model: "model".into(),
    };
    let turn = TurnRef::new(format!("{}/t:1", site.target)).unwrap();
    owner.update_queued(&input.request_id, 1, "replacement", 0)?;
    owner.admit_next_queued(&agent)?.unwrap();
    let finished = owner.run_once(&mut agent, |_| Ok(())).await?.unwrap();
    assert_eq!(finished.prompt, "replacement");
    assert_eq!(
        owner.queue_fact(&input.request_id)?.state,
        QueueState::Settled
    );
    for text in ["expected", "replacement"] {
        assert!(matches!(
            control.settled_trial(&key, &turn, &model, text),
            Err(Error::Unavailable("no matching settled native trial"))
        ));
    }
    Ok(())
}
