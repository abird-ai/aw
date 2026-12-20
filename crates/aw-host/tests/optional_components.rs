//! Independent native contributors. No CLI modules, vendor SDK, network, Tool
//! effects or experiment engine. The SQLite case uses original admitted Turn
//! data; the sealed-report projection is test input, not an AW-issued report.
#![cfg(feature = "harness")]

#[path = "optional_components/paired.rs"]
mod paired_projection;

use aw_agent_core::{
    provider::target::{ModelFacts, ModelPin},
    AccountDescriptor, CompletionFuture, CompletionMeta, ComponentVersion, DeltaSink, Error,
    ExtensionRegistry, Message, PrincipalId, Provider, ProviderAccounts, Result,
};
use aw_control::{
    AgentRef, ComponentBinding, ComponentRef, ComponentRole, HarnessDefinition, HarnessLimits,
};
use aw_host::{
    harness::{evaluation::*, inference::*},
    FrozenComponents,
};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};

#[derive(Default)]
struct Local {
    invocations: AtomicUsize,
    facts: Option<ModelFacts>,
    revoke: Mutex<Option<ProviderAccounts>>,
}
impl Provider for Local {
    fn recorded_inference(&self, _: &str) -> Result<Option<ModelFacts>> {
        if let Some(pool) = self.revoke.lock().unwrap().take() {
            pool.revoke("local")?;
        }
        Ok(self.facts.clone())
    }
    fn stream<'a>(
        &'a self,
        _: &'a [Message],
        _: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            self.invocations.fetch_add(1, Ordering::Relaxed);
            sink("retained answer")?;
            Ok(CompletionMeta {
                finish_reason: "stop".into(),
                ..Default::default()
            })
        })
    }
}

#[test]
fn optional_target_facts_follow_original_account_and_never_invoke_or_fall_back() -> Result<()> {
    let actor = PrincipalId::new("owner")?;
    let pool = ProviderAccounts::new("here")?;
    let account = AccountDescriptor::personal("local", actor.clone(), "here", ["m".to_owned()]);
    let agent: AgentRef = "/d:d/i:i/p:p/a:a".parse().unwrap();
    let mut req = InspectInferenceRequest {
        agent_ref: agent.clone(),
        expected: Some(InferenceTargetRef {
            account_id: "local".into(),
            inference_executor: "here".into(),
            model: "m".into(),
        }),
        required_revision: None,
    };
    let exact = InferenceRevision {
        issuer: "vendor:1".into(),
        revision: "r1".into(),
    };
    for pin in [
        None,
        Some(ModelPin::Unknown),
        Some(ModelPin::AliasOnly),
        Some(ModelPin::Exact {
            issuer: exact.issuer.clone(),
            revision: exact.revision.clone(),
        }),
    ] {
        let provider = Arc::new(Local {
            facts: pin.clone().map(|pin| ModelFacts {
                pin,
                supports_remote_cancel: Some(false),
                ..Default::default()
            }),
            ..Default::default()
        });
        pool.register(account.clone(), provider.clone())?;
        let selection = pool.select(&actor, "local", "m")?;
        req.required_revision = None;
        let facts = inspect(&agent, &selection, &req)?;
        #[cfg(feature = "service")]
        if matches!(pin, Some(ModelPin::Exact { .. })) {
            let origin = aw_host::CallContext::from_trusted_host(
                &actor,
                agent.as_str(),
                agent.project_ref(),
            )?;
            let stop = aw_agent_core::CancellationToken::new();
            let count = AtomicUsize::new(0);
            let charge = || {
                count.fetch_add(1, Ordering::Relaxed);
                Ok(())
            };
            let call = origin.for_request(
                &stop,
                tokio::time::Instant::now() + std::time::Duration::from_secs(5),
                &charge,
            );
            assert!(matches!(
                call.read_port(|| {
                    let facts = inspect(&agent, &selection, &req)?;
                    assert!(facts.is_some());
                    stop.cancel();
                    Ok(facts)
                }),
                Err(Error::Cancelled)
            ));
            assert!(matches!(call.admit_port(), Err(Error::Cancelled)));
            assert_eq!(count.load(Ordering::Relaxed), 1);
        }
        let expected = pin.as_ref().map(|pin| match pin {
            ModelPin::Unknown => InferenceResolution::Unknown {},
            ModelPin::AliasOnly => InferenceResolution::AliasOnly {},
            ModelPin::Exact { .. } => InferenceResolution::Exact { pin: exact.clone() },
        });
        assert_eq!(
            facts.map(|facts| {
                assert_eq!(facts.reports_token_usage, None);
                facts.resolved.resolution
            }),
            expected
        );
        req.required_revision = Some(exact.clone());
        if matches!(pin, Some(ModelPin::Exact { .. })) {
            inspect(&agent, &selection, &req)?;
            req.required_revision.as_mut().unwrap().issuer = "other".into();
        }
        assert!(matches!(
            inspect(&agent, &selection, &req),
            Err(Error::Unavailable(_))
        ));
        *provider.revoke.lock().unwrap() = Some(pool.clone());
        assert!(matches!(
            inspect(&agent, &selection, &req),
            Err(Error::Denied(_))
        ));
        assert_eq!(provider.invocations.load(Ordering::Relaxed), 0);
    }
    Ok(())
}

struct ExactMatch(Arc<AtomicUsize>);
impl Evaluator for ExactMatch {
    fn evaluate(&self, input: EvaluationInput<'_>) -> EvaluationResult {
        self.0.fetch_add(1, Ordering::Relaxed);
        EvaluationResult::Scored(
            Score::from_basis_points(if input.case() == input.answer() {
                10000
            } else {
                0
            })
            .unwrap(),
        )
    }
}
fn component(role: ComponentRole) -> ComponentRef {
    ComponentRef {
        role,
        owner: "independent".into(),
        id: "native".into(),
        revision: "v1".into(),
        contract_version: 1,
    }
}
fn graph() -> HarnessDefinition {
    let roots = [
        ComponentRole::Context,
        ComponentRole::Strategy,
        ComponentRole::Route,
        ComponentRole::Toolset,
    ]
    .map(component);
    HarnessDefinition {
        definition_schema: 1,
        tools: None,
        name: "baseline".into(),
        instructions: vec!["Answer the case.".into()],
        context: roots[0].clone(),
        strategy: roots[1].clone(),
        route: roots[2].clone(),
        toolset: roots[3].clone(),
        hooks: None,
        settings: Default::default(),
        limits: HarnessLimits {
            max_model_rounds: 2,
            max_tool_calls: 0,
            max_children: 0,
            max_depth: 0,
            max_output_bytes: 1024,
        },
        components: roots
            .map(|component| ComponentBinding {
                component,
                dependencies: vec![],
            })
            .into(),
    }
}

#[test]
fn evaluator_requires_an_exact_published_registration_even_if_metadata_exists() -> Result<()> {
    let root = ExtensionRegistry::new();
    let before = root.snapshot()?;
    let r = component(ComponentRole::Evaluator);
    let calls = Arc::new(AtomicUsize::new(0));
    let install = |reg: &mut aw_agent_core::ExtensionRegistration<'_>| {
        reg.evaluator(
            &r.id,
            ComponentVersion::new("v1", 1)?,
            ExactMatch(calls.clone()),
        )
    };
    let key = root.register(&r.owner, Some(0), install)?;
    let snapshot = root.snapshot()?;
    let foreign = ExtensionRegistry::new().register(&r.owner, None, install)?;
    assert!(PreparedEvaluator::from_snapshot(&before, &r, &key).is_err());
    assert!(PreparedEvaluator::from_snapshot(&snapshot, &r, &foreign).is_err());
    let bindings = vec![ComponentBinding {
        component: r.clone(),
        dependencies: vec![],
    }];
    FrozenComponents::from_resolved(bindings.clone(), &snapshot, |resolver| {
        resolver.evaluator(&r, &key)
    })?;
    assert!(FrozenComponents::from_resolved(bindings.clone(), &snapshot, |_| Ok(())).is_err());
    let mut def = graph();
    def.components.extend(bindings);
    let opaque = FrozenComponents::new(def.components.clone(), ())?;
    assert!(opaque.prepare(def)?.prepared.is_none());
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    Ok(())
}

#[cfg(all(feature = "service", unix))]
#[tokio::test]
async fn independent_scorer_reads_an_original_turn_and_policy_cannot_retarget_it() -> Result<()> {
    use aw_agent_core::{Agent, AgentOptions, Outcome};
    use aw_control::{
        ActivateHarnessRequest, DiffHarnessResult, GetJobRequest, HarnessActivationBoundary,
        HarnessBinding, HarnessField, JobLookup, JobSnapshot, JobSnapshotValue, TurnAttachment,
        TurnHarnessLookup, TurnObservation, TurnRef, TurnResult, TurnStatus,
    };
    use aw_host::{CallContext, Service};
    use aw_store::{SessionBinding, SessionStore};
    use aw_store_api::SessionBackend;
    use std::{future::pending, os::unix::fs::DirBuilderExt, path::PathBuf};

    struct PrivateRoot(PathBuf);
    impl Drop for PrivateRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let path = std::env::temp_dir().join(format!(
        "aw-native-scorer-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::DirBuilder::new().mode(0o700).create(&path)?;
    let root = PrivateRoot(path);
    let store = SessionStore::open(&root.0)?;
    let caller = PrincipalId::new("local")?;
    let layout = SessionBinding {
        working_directory: root.0.clone(),
        tool_root: root.0.clone(),
        system_prompt: "ordinary".into(),
        profile_hint: "local".into(),
        model_hint: "m".into(),
        destination_fingerprint: "0".repeat(64),
    };
    let (session, branch) = store.create(&caller, "evaluator", layout.clone())?;
    let address = store.agent_binding(&caller, &session.id, &branch.id)?;
    let name = AgentRef::new(format!(
        "/d:{}/i:{}/p:{}/a:{}",
        address.domain_handle,
        address.identity_handle,
        address.project_handle,
        address.agent_handle
    ))
    .unwrap();
    let provider = Arc::new(Local::default());
    let mut agent = Agent::builder(provider.clone(), AgentOptions::new("local", "m"))
        .account(
            AccountDescriptor::personal("local", caller.clone(), "here", ["m".into()]),
            caller.clone(),
            "here",
        )
        .build()?;
    let (view, journal) = store.activate(&caller, &session.id, &branch.id)?;
    agent.load_history(view.history, Some(Arc::new(journal)))?;
    agent.bind_execution_owner(store.agent_execution_binding(&caller, name.as_str())?)?;
    let service = Service::from_store(store.clone());
    let context = CallContext::from_trusted_host(&caller, name.as_str(), name.project_ref())?;
    let h = service.harnesses();
    let definition = graph();
    let native = FrozenComponents::new(definition.components.clone(), ())?
        .prepare(definition.clone())?
        .prepared
        .unwrap();
    let baseline = h.prepare(&context, "base", definition.clone())?.revision;
    h.bind_native(
        &context,
        name.as_str(),
        baseline.as_str(),
        &native,
        &mut agent,
    )?;
    let budget = definition.limits;
    let candidate = h
        .prepare(
            &context,
            "candidate",
            HarnessDefinition {
                instructions: vec!["Review the case.".into()],
                ..definition
            },
        )?
        .revision;
    let turn = agent.prompt("public task", pending(), |_| Ok(())).await?;
    assert_eq!(turn.outcome, Outcome::Completed);
    let execution = TurnRef::new(format!("{name}/t:{}", turn.id)).unwrap();
    let pin = h.for_turn(&context, execution.as_str())?.unwrap();
    let observed = service.jobs().get(&context, execution.as_str())?.unwrap();
    assert_eq!(
        (observed.status, observed.attachment),
        (
            aw_store::TurnStatus::Completed,
            aw_store::TurnAttachment::Attached
        )
    );
    // Revoke View on the call origin inside the callback. The exact Turn
    // remains readable from the original owner context.
    use aw_agent_core::{View, ViewFailure};
    use aw_host::service::{AgentPermissions, TextViews};
    struct Revoke<T, F>(F, fn(&T));
    impl<T: Send + Sync + 'static, F: Fn() + Send + Sync + 'static> View for Revoke<T, F> {
        type Resource = T;
        type Query = ();
        type Output = String;
        fn read(&self, view: &T, (): ()) -> std::result::Result<String, ViewFailure> {
            (self.1)(view);
            (self.0)();
            Ok("private presentation".into())
        }
    }
    let reviewer = PrincipalId::new("internal:fixture:scorer-reviewer")?;
    let (origin_session, origin_branch) = store.create(&reviewer, "reviewer", layout)?;
    let origin = store.branch_agent_snapshot(&reviewer, &origin_session.id, &origin_branch.id)?;
    let group = store.create_principal_group(
        &reviewer,
        None,
        "Reviewers",
        std::slice::from_ref(&caller),
    )?;
    let access = {
        let store = store.clone();
        let origin = origin.canonical_ref.clone();
        move |permissions| {
            let rev = store.host_agent_get(&reviewer, &origin, &origin)?.rev;
            store.host_agent_access_set(
                &reviewer,
                origin.as_str(),
                &origin,
                &group.reference,
                permissions,
                rev,
            )
        }
    };
    access(Some(AgentPermissions::VIEW_ONLY))?;
    let review =
        CallContext::from_trusted_host(&caller, &origin.canonical_ref, &origin.project_ref)?;
    assert_eq!(
        service
            .jobs()
            .get(&review, execution.as_str())
            .expect("View on both call endpoints"),
        Some(observed.clone())
    );
    let registry = ExtensionRegistry::new();
    let revoke_origin = {
        let access = access.clone();
        move || {
            access(None).unwrap();
        }
    };
    #[derive(Debug, PartialEq)]
    struct StatusLabel(bool);
    struct LabelStatus;
    impl View for LabelStatus {
        type Resource = JobSnapshotValue;
        type Query = TurnStatus;
        type Output = StatusLabel;
        fn read(
            &self,
            value: &JobSnapshotValue,
            status: TurnStatus,
        ) -> std::result::Result<StatusLabel, ViewFailure> {
            let JobSnapshotValue::Turn { job, .. } = value else {
                panic!("expected exact Turn");
            };
            let observation = job.observation.as_ref().unwrap();
            assert!(observation.result.is_none());
            Ok(StatusLabel(observation.status == status))
        }
    }
    let (revoke_turn, revoke_snapshot, label) = registry.register("review", None, |reg| {
        let turn = reg.view(
            "answer",
            1,
            Revoke(revoke_origin.clone(), |view: &aw_store::AgentTurnView| {
                assert_eq!(view.result.as_ref().unwrap().answer, "retained answer");
            }),
        )?;
        let snapshot = reg.view(
            "snapshot",
            1,
            Revoke(revoke_origin, |value: &JobSnapshotValue| {
                let JobSnapshotValue::Turn { job, .. } = value else {
                    panic!("expected exact Turn")
                };
                let result = job.observation.as_ref().unwrap().result.as_ref().unwrap();
                assert_eq!(result.answer, "retained answer");
            }),
        )?;
        Ok((turn, snapshot, reg.view("status", 1, LabelStatus)?))
    })?;
    let mut views = TextViews::new(&registry, &["review.answer"])?;
    views.approve(&revoke_turn)?;
    assert!(matches!(
        service
            .jobs()
            .get_with_views(&review, execution.as_str(), views),
        Err(Error::Denied(_))
    ));
    access(Some(AgentPermissions::VIEW_ONLY))?;
    let request = GetJobRequest::from(execution.clone());
    let jobs = service.jobs();
    let admissions = AtomicUsize::new(0);
    let charge = || {
        admissions.fetch_add(1, Ordering::Relaxed);
        Ok(())
    };
    let stop = aw_agent_core::CancellationToken::new();
    let window = review.for_request(
        &stop,
        tokio::time::Instant::now() + std::time::Duration::from_secs(30),
        &charge,
    );
    let status = jobs
        .status_snapshot_with_view(
            window,
            &request,
            &registry,
            std::slice::from_ref(&label),
            "review.status",
            TurnStatus::Completed,
        )
        .await?;
    assert_eq!(status.view, Ok(StatusLabel(true)));
    assert_eq!(status.core, jobs.status_snapshot(&review, &request).await?);
    let JobSnapshot::Snapshot { version, .. } = status.core else {
        panic!("expected retained Turn status");
    };
    let compared = jobs
        .status_snapshot_with_view(
            window,
            &GetJobRequest {
                after: Some(version.clone()),
                wait_ms: 1,
                ..request.clone()
            },
            &registry,
            std::slice::from_ref(&label),
            "review.status",
            TurnStatus::Completed,
        )
        .await?;
    assert_eq!(compared.core, JobSnapshot::Unchanged { version });
    assert_eq!(compared.view, Err(ViewFailure::Unavailable));
    assert!(matches!(
        jobs.snapshot_with_view(
            window,
            &request,
            &registry,
            std::slice::from_ref(&revoke_snapshot),
            "review.snapshot",
            (),
        )
        .await,
        Err(Error::Denied(_))
    ));
    assert_eq!(admissions.load(Ordering::Relaxed), 3);
    assert!(matches!(
        service.agents().get(&review, "."),
        Err(Error::Denied(_))
    ));
    assert_eq!(
        service.jobs().get(&context, execution.as_str())?,
        Some(observed.clone())
    );

    let result = observed.result.unwrap();
    let lookup = JobLookup {
        execution_ref: observed.execution_ref.parse().unwrap(),
        observation: Some(TurnObservation {
            status: TurnStatus::Completed,
            attachment: TurnAttachment::Attached,
            provider_dispatch_unknown: observed.provider_dispatch_unknown,
            result: Some(TurnResult {
                answer: result.answer,
                answer_truncated: result.answer_truncated,
                needs_reconciliation: result.needs_reconciliation,
            }),
        }),
    };
    let binding = HarnessBinding {
        agent_ref: pin.agent_ref.parse().unwrap(),
        revision: pin.revision.parse().unwrap(),
        digest: pin.digest,
        binding_revision: pin.binding_revision.into(),
    };
    let admitted = TurnHarnessLookup {
        execution_ref: execution.clone(),
        binding: Some(binding.clone()),
    };
    let r = component(ComponentRole::Evaluator);
    let root = ExtensionRegistry::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let key = root.register(&r.owner, None, |reg| {
        reg.evaluator(
            &r.id,
            ComponentVersion::new("v1", 1)?,
            ExactMatch(calls.clone()),
        )
    })?;
    let evaluator = PreparedEvaluator::from_snapshot(&root.snapshot()?, &r, &key)?;
    let digest = |n: &str| Digest::try_from(n.repeat(64)).unwrap();
    let spec = ExperimentSpec {
        baseline: binding.clone(),
        candidate: candidate.clone(),
        cases: CaseSetRef {
            digest: digest("1"),
            partition: Partition::HeldOut,
        },
        evaluator: r.clone(),
        initial_evidence: digest("2"),
        model: InferenceTargetRef {
            account_id: "local".into(),
            inference_executor: "here".into(),
            model: "m".into(),
        },
        case_count: 1,
        repetitions: 1,
        parallelism: 1,
        budget,
    };
    let run = ExperimentRef {
        origin: name.clone(),
        key: "compare".parse().unwrap(),
    };
    let trial = TrialRef {
        experiment_ref: run.clone(),
        case_index: 0,
        arm: Arm::Baseline,
        repetition: 0,
        execution,
    };
    let case = || ReleasedCase {
        set: &spec.cases,
        index: 0,
        text: "retained answer",
    };
    let measure = |trial, lookup| evaluator.measure(&run, &spec, trial, case(), lookup, &admitted);
    let measured = measure(trial.clone(), &lookup)?;
    measured.validate_for(&run, &spec).unwrap();
    assert_eq!(measured.score_bps, Some(10000));
    assert_eq!(measured.usage, None);
    let wrong = TrialRef {
        arm: Arm::Candidate,
        ..trial.clone()
    };
    assert!(measure(wrong, &lookup).is_err());
    let mut partial = lookup.clone();
    partial
        .observation
        .as_mut()
        .unwrap()
        .result
        .as_mut()
        .unwrap()
        .answer_truncated = true;
    assert_eq!(measure(trial, &partial)?.score_bps, None);
    assert_eq!(calls.load(Ordering::Relaxed), 1);

    struct AllPaired;
    impl PromotionPolicy for AllPaired {
        fn assess(&self, report: &ExperimentReport, diff: &DiffHarnessResult) -> Eligibility {
            if diff.diff.fields == [HarnessField::Instructions]
                && report.baseline.scored == report.baseline.requested
                && report.candidate.scored == report.candidate.requested
            {
                Eligibility::Eligible
            } else {
                Eligibility::Ineligible
            }
        }
    }
    let policy = PolicyRef {
        owner: "/d:d/i:i".parse().unwrap(),
        digest: digest("3"),
    };
    let usage = trial_usage(&aw_agent_core::usage_for(
        std::slice::from_ref(&turn),
        &caller,
    ));
    assert_eq!(usage.model_calls.get(), 1);
    assert_eq!(usage.calls_without_complete_usage.get(), 1);
    assert_eq!(usage.output_tokens, None);
    let mut report = ExperimentReport {
        state: ReportState::Provisional {},
        start: ExperimentStart {
            experiment_ref: run,
            spec_digest: spec.digest().unwrap(),
        },
        policy: Some(policy.clone()),
        trial_manifest: digest("6"),
        baseline: ArmReport {
            requested: 1,
            outcomes: TrialOutcomes {
                completed: 1,
                ..Default::default()
            },
            scored: 1,
            observed_mean_bps: measured.score_bps,
            usage: Some(usage),
        },
        candidate: ArmReport {
            requested: 1,
            outcomes: TrialOutcomes {
                refused: 1,
                ..Default::default()
            },
            scored: 0,
            observed_mean_bps: None,
            usage: None,
        },
        spec,
    };
    let evidence = PromotionEvidence {
        experiment_ref: report.start.experiment_ref.clone(),
        report_digest: report.content_digest().unwrap(),
    };
    report.state = ReportState::Sealed {
        report_digest: evidence.report_digest.clone(),
    };
    let report: ExperimentReport =
        serde_json::from_slice(&serde_json::to_vec(&report).unwrap()).unwrap();
    let diff = DiffHarnessResult {
        before: baseline.clone(),
        after: candidate.clone(),
        diff: h.diff(&context, baseline.as_str(), candidate.as_str())?,
    };
    let mut req = ActivateHarnessRequest {
        agent_ref: name,
        revision: candidate,
        expected_binding: binding.binding_revision,
        boundary: HarnessActivationBoundary::NextTurn,
    };
    let scope = PromotionScope {
        policy,
        target: binding.agent_ref.clone(),
        cases: report.spec.cases.clone(),
        evaluator: r,
        budget_ceiling: budget,
    };
    let mut requirement = PromotionRequirement {
        scope: &scope,
        implementation: None,
    };
    assert!(matches!(
        requirement.check(&report, &evidence, &binding, &req, &diff),
        Err(Error::Unavailable(_))
    ));
    requirement.implementation = Some(&AllPaired);
    assert_eq!(
        requirement.check(&report, &evidence, &binding, &req, &diff)?,
        Eligibility::Ineligible
    );
    let mut altered = report.clone();
    altered.candidate.outcomes.completed = 1;
    altered.candidate.outcomes.refused = 0;
    altered.candidate.scored = 1;
    altered.candidate.observed_mean_bps = Some(10000);
    assert!(requirement
        .check(&altered, &evidence, &binding, &req, &diff)
        .is_err());
    req.expected_binding = 2.into();
    assert!(matches!(
        requirement.check(&report, &evidence, &binding, &req, &diff),
        Err(Error::Conflict(_))
    ));
    assert_eq!(provider.invocations.load(Ordering::Relaxed), 1);
    Ok(())
}
