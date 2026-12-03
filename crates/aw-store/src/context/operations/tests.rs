use super::*;
use crate::harness_binding::{
    tests::{assert_state_overlap_refused, completed, create, definition, turn_start, PrivateTemp},
    HarnessActivationStart,
};
use aw_agent_core::{
    AccountDescriptor, Agent, AgentOptions, CompletionMeta, DecisionPhase, Extension,
    HarnessExecutionPin, HookContext, HookEvent, HookFlow, HookFuture, HookStage, SummaryExecutor,
    TurnJournal, Usage,
};
use std::{
    sync::atomic::{AtomicU8, Ordering},
    time::Duration,
};

type HookOrder = Arc<Mutex<Vec<(&'static str, DecisionPhase)>>>;

struct SourceRelease {
    store: SessionStore,
    owner: PrincipalId,
    session: String,
    reader: PrincipalId,
    account: String,
}

impl SourceRelease {
    fn set(&self, allow: bool) -> Result<()> {
        self.store.context_grant_read(
            &self.owner,
            &self.session,
            &self.reader,
            allow,
            if allow {
                vec![self.account.clone()]
            } else {
                vec![]
            },
        )
    }
}

struct SummaryHookControl {
    mode: AtomicU8,
    entered: tokio::sync::Notify,
    source: SourceRelease,
}

struct NativeSummaryHook {
    name: &'static str,
    order: HookOrder,
    control: Option<Arc<SummaryHookControl>>,
}

impl Extension for NativeSummaryHook {
    fn name(&self) -> &str {
        self.name
    }
    fn wants_stage(&self, stage: HookStage) -> bool {
        stage == HookStage::Step
    }
    fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            if let HookEvent::Step {
                kind: aw_agent_core::DecisionKind::Summary,
                phase,
                ..
            } = &event
            {
                self.order.lock().unwrap().push((self.name, *phase));
                if let Some(control) = &self.control {
                    match (control.mode.load(Ordering::SeqCst), phase) {
                        (1, DecisionPhase::Before) if self.name == "r1" => {
                            control.entered.notify_one();
                            std::future::pending::<()>().await;
                        }
                        (2, DecisionPhase::Before) | (3, DecisionPhase::After)
                            if self.name == "host" =>
                        {
                            tokio::task::yield_now().await;
                            control.source.set(false)?;
                        }
                        _ => {}
                    }
                }
            }
            Ok(HookFlow::Next(Some(event)))
        })
    }
}

struct NativeSummaryProvider {
    invocations: Arc<Mutex<Vec<InvocationContext>>>,
    gate: AtomicU8,
    entered: tokio::sync::Notify,
    release: tokio::sync::Notify,
}

impl aw_agent_core::Provider for NativeSummaryProvider {
    fn stream<'a>(
        &'a self,
        _: &'a [aw_agent_core::Message],
        _: &'a str,
        _: &'a mut aw_agent_core::DeltaSink<'_>,
    ) -> aw_agent_core::CompletionFuture<'a> {
        Box::pin(async {
            Err(Error::Protocol(
                "summary fixture requires original invocation",
            ))
        })
    }
    fn invoke<'a>(
        &'a self,
        invocation: &'a InvocationContext,
        _: &'a [aw_agent_core::Message],
        model: &'a str,
        tools: &'a [aw_agent_core::ToolSpec],
        sink: &'a mut aw_agent_core::DeltaSink<'_>,
    ) -> aw_agent_core::ModelFuture<'a> {
        Box::pin(async move {
            assert_eq!(model, "model");
            assert!(tools.is_empty());
            self.invocations.lock().unwrap().push(invocation.clone());
            if self.gate.load(Ordering::SeqCst) != 0 {
                self.entered.notify_one();
                self.release.notified().await;
            }
            sink("Private summary candidate with source-qualified findings.")?;
            Ok(aw_agent_core::ModelReply {
                meta: CompletionMeta {
                    finish_reason: "stop".into(),
                    usage: Usage {
                        input_tokens: Some(7),
                        output_tokens: Some(5),
                    },
                },
                tool_calls: vec![],
                provider_context: None,
            })
        })
    }
}

fn source_plan(
    store: &SessionStore,
    owner: &PrincipalId,
    target: &TargetHead,
    source: &SessionInfo,
    source_branch: &BranchInfo,
) -> ContextPlan {
    store
        .context_prepare(
            owner,
            PrepareContext {
                target: target.clone(),
                sources: vec![SourceSelection {
                    session_id: source.id.clone(),
                    branch: source_branch.id.clone(),
                    head: Some(source_branch.head.clone()),
                    selection: Selection::Standalone,
                }],
                kind: PlanKind::Import,
                focus: "Preserve exact released source findings.".into(),
                max_input_bytes: 512 * 1024,
                max_output_bytes: 1024,
                timeout_seconds: 30,
            },
        )
        .unwrap()
}

#[tokio::test]
async fn native_summary_retains_target_custody_and_original_source_authority() {
    let temp = PrivateTemp::new();
    let source_temp = PrivateTemp::new();
    let owner = PrincipalId::new("internal:fixture:summary-target-owner").unwrap();
    let source_owner = PrincipalId::new("internal:fixture:summary-source-owner").unwrap();
    let store = SessionStore::open(&temp.0).unwrap();
    let (session, branch, reference) = create(&store, &owner, &temp.0);
    let (source, source_branch, _) = create(&store, &source_owner, &source_temp.0);
    let (_, source_handle) = store
        .activate(&source_owner, &source.id, &source_branch.id)
        .unwrap();
    let source_start = turn_start(&source_owner);
    source_handle.begin(source_start.clone()).await.unwrap();
    source_handle
        .finish(completed(&source_start))
        .await
        .unwrap();
    let source_branch = store
        .branches(&source_owner, &source.id)
        .unwrap()
        .into_iter()
        .find(|candidate| candidate.id == source_branch.id)
        .unwrap();

    let start = turn_start(&owner);
    let order: HookOrder = Arc::new(Mutex::new(Vec::new()));
    let invocations = Arc::new(Mutex::new(Vec::new()));
    let control = Arc::new(SummaryHookControl {
        mode: AtomicU8::new(0),
        entered: tokio::sync::Notify::new(),
        source: SourceRelease {
            store: store.clone(),
            owner: source_owner.clone(),
            session: source.id.clone(),
            reader: owner.clone(),
            account: start.identity.account_id.clone(),
        },
    });
    control.source.set(true).unwrap();
    let provider = Arc::new(NativeSummaryProvider {
        invocations: invocations.clone(),
        gate: AtomicU8::new(0),
        entered: tokio::sync::Notify::new(),
        release: tokio::sync::Notify::new(),
    });
    let mut original_definition = definition();
    let hook = aw_control::ComponentRef {
        role: aw_control::ComponentRole::Hook,
        owner: "fixture.summary".into(),
        id: "selected".into(),
        revision: "r1".into(),
        contract_version: 1,
    };
    original_definition.definition_schema = 2;
    original_definition.hooks = Some(vec![hook.clone()]);
    original_definition
        .components
        .push(aw_control::ComponentBinding {
            component: hook,
            dependencies: vec![],
        });
    let candidate = store
        .host_harness_prepare(
            &owner,
            &reference,
            "summary-source",
            original_definition.clone(),
        )
        .unwrap();
    let binding = store
        .host_harness_bind_native(
            &owner,
            &reference,
            &reference,
            candidate.revision.as_str(),
            &candidate.digest,
        )
        .unwrap();
    let pin = HarnessExecutionPin {
        revision: binding.revision.clone(),
        digest: binding.digest.clone(),
        binding_revision: binding.binding_revision,
    };
    let mut future_definition = original_definition.clone();
    future_definition.name = "future summary target".into();
    future_definition.hooks.as_mut().unwrap()[0].revision = "r2".into();
    future_definition
        .components
        .last_mut()
        .unwrap()
        .component
        .revision = "r2".into();
    let future = store
        .host_harness_prepare(&owner, &reference, "summary-future", future_definition)
        .unwrap();
    let future_pin = HarnessExecutionPin {
        revision: future.revision.as_str().into(),
        digest: future.digest.clone(),
        binding_revision: 2,
    };
    let activation = aw_control::ActivateHarnessRequest {
        agent_ref: aw_control::AgentRef::new(reference.clone()).unwrap(),
        revision: future.revision.clone(),
        expected_binding: aw_control::DecimalU64::new(1),
        boundary: aw_control::HarnessActivationBoundary::NextTurn,
    };
    let make_agent = |reference: &str, history, journal: crate::SessionHandle| {
        let mut agent = Agent::builder(
            provider.clone(),
            AgentOptions::new(&start.identity.account_id, &start.identity.model),
        )
        .account(
            AccountDescriptor::personal(
                &start.identity.account_id,
                owner.clone(),
                "fixture-local",
                [start.identity.model.clone()],
            ),
            owner.clone(),
            "fixture-local",
        )
        .extension(NativeSummaryHook {
            name: "host",
            order: order.clone(),
            control: Some(control.clone()),
        })
        .build()
        .unwrap();
        agent
            .load_history(history, Some(Arc::new(journal)))
            .unwrap();
        agent
            .bind_execution_owner(store.agent_execution_binding(&owner, reference).unwrap())
            .unwrap();
        agent
    };
    let (view, handle) = store.activate(&owner, &session.id, &branch.id).unwrap();
    let mut native_agent = make_agent(&reference, view.history, handle.clone());
    native_agent
        .prepare_frozen_harness_with_hooks(
            pin.clone(),
            original_definition.instructions.join("\n\n"),
            original_definition.limits.try_into().unwrap(),
            vec![Arc::new(NativeSummaryHook {
                name: "r1",
                order: order.clone(),
                control: Some(control.clone()),
            })],
            Arc::new(()),
        )
        .unwrap()
        .install();
    let original_executor = native_agent.summary_executor().unwrap();
    let selected = native_agent.frozen_provider_selection().unwrap().unwrap();
    assert_eq!(selected.identity(), &start.identity);
    let rollback = aw_control::ActivateHarnessRequest {
        agent_ref: aw_control::AgentRef::new(reference.clone()).unwrap(),
        revision: candidate.revision.clone(),
        expected_binding: aw_control::DecimalU64::new(2),
        boundary: aw_control::HarnessActivationBoundary::NextTurn,
    };
    let prepare = |key: &str, request: &aw_control::ActivateHarnessRequest| {
        let HarnessActivationStart::Prepared(change) = store
            .host_harness_activate_prepare(&owner, &reference, key, request)
            .unwrap()
        else {
            panic!("new activation unexpectedly replayed")
        };
        change
    };
    let (other_session, other_branch, other_ref) = create(&store, &owner, &temp.0);
    let other_binding = store
        .host_harness_bind_native(
            &owner,
            &reference,
            &other_ref,
            candidate.revision.as_str(),
            &candidate.digest,
        )
        .unwrap();
    let other_pin = HarnessExecutionPin {
        revision: other_binding.revision,
        digest: other_binding.digest,
        binding_revision: other_binding.binding_revision,
    };
    assert_eq!(other_pin, pin, "only the canonical target Agent differs");
    assert_ne!(other_ref, reference);
    let (other_view, other_handle) = store
        .activate(&owner, &other_session.id, &other_branch.id)
        .unwrap();
    let mut other_agent = make_agent(&other_ref, other_view.history, other_handle);
    other_agent
        .prepare_frozen_harness_with_hooks(
            other_pin,
            original_definition.instructions.join("\n\n"),
            original_definition.limits.try_into().unwrap(),
            vec![Arc::new(NativeSummaryHook {
                name: "other-target",
                order: order.clone(),
                control: None,
            })],
            Arc::new(()),
        )
        .unwrap()
        .install();
    let other_executor = other_agent.summary_executor().unwrap();

    let target = TargetHead::from(&branch);
    let plan = source_plan(&store, &owner, &target, &source, &source_branch);
    let input = plan.input().unwrap();
    let journal = store
        .summary_journal(&owner, &plan.id, "cancel-before")
        .unwrap();
    assert!(other_executor
        .execute(&selected, &input, &journal, std::future::pending())
        .await
        .is_err());
    let mut substituted = input.clone();
    substituted.evidence_json = "{}".into();
    assert!(original_executor
        .execute(&selected, &substituted, &journal, std::future::pending(),)
        .await
        .is_err());
    assert!(order.lock().unwrap().is_empty());
    assert!(invocations.lock().unwrap().is_empty());
    assert_eq!(store.session(&owner, &session.id).unwrap().next_turn, 1);
    assert!(store
        .context_generation_status(&owner, &plan.id, "cancel-before", &start.identity)
        .unwrap()
        .is_none());

    // With no parent Turn, original summary intent owns native Before Hook custody.
    control.mode.store(1, Ordering::SeqCst);
    let cancel = tokio::sync::Notify::new();
    {
        let run = original_executor.execute(&selected, &input, &journal, cancel.notified());
        tokio::pin!(run);
        tokio::select! {
            result = &mut run => panic!("Before gate unexpectedly completed: {result:?}"),
            _ = control.entered.notified() => {}
        }
        let pending = store.context_operation(&owner, "cancel-before").unwrap();
        assert_eq!(pending.state, "started");
        let receipt = store
            .summary_harness_admission(&owner, &pending.id)
            .unwrap()
            .unwrap();
        assert_eq!(receipt.turn_id, 1);
        assert_eq!(receipt.ordinal, 1);
        assert_eq!(receipt.harness, Some(binding.clone()));
        assert!(
            branch_in(&store.connection().unwrap(), &session.id, &branch.id)
                .unwrap()
                .active_run
                .is_none()
        );
        drop(prepare("summary-before", &activation));
        cancel.notify_one();
        assert!(matches!(run.await, Err(Error::Cancelled)));
    }
    let cancelled = store.context_operation(&owner, "cancel-before").unwrap();
    assert_eq!(cancelled.state, "cancelled");
    assert!(cancelled.meta.is_none());
    assert!(cancelled.artifact_id.is_none());
    assert!(invocations.lock().unwrap().is_empty());
    let before = store.usage(&owner, &session.id).unwrap();
    assert_eq!(
        (before.model_calls, before.calls_without_complete_usage),
        (1, 1)
    );
    assert_eq!((before.input_tokens, before.output_tokens), (None, None));

    use DecisionPhase::{After, Before};
    let take_order = || std::mem::take(&mut *order.lock().unwrap());
    assert_eq!(take_order(), [("host", Before), ("r1", Before)]);

    control.mode.store(2, Ordering::SeqCst);
    let before_journal = store
        .summary_journal(&owner, &plan.id, "source-before")
        .unwrap();
    assert!(original_executor
        .execute(&selected, &input, &before_journal, std::future::pending(),)
        .await
        .is_err());
    assert!(invocations.lock().unwrap().is_empty());
    let (_, denied_before) =
        operation_for_request(&store.connection().unwrap(), &owner, "source-before")
            .unwrap()
            .unwrap();
    assert_eq!(take_order(), [("host", Before)], "revoked Before evidence");
    assert_eq!(denied_before.state, "failed");
    assert!(denied_before.meta.is_none());
    assert!(store
        .summary_harness_admission(&owner, &denied_before.id)
        .is_err());
    control.source.set(true).unwrap();
    assert!(
        store.context_plan(&owner, &plan.id).is_err(),
        "renewal cannot revive old release provenance"
    );

    let after_plan = source_plan(&store, &owner, &target, &source, &source_branch);
    let after_input = after_plan.input().unwrap();
    let after_journal = store
        .summary_journal(&owner, &after_plan.id, "source-after")
        .unwrap();
    control.mode.store(3, Ordering::SeqCst);
    let withheld = original_executor
        .execute(
            &selected,
            &after_input,
            &after_journal,
            std::future::pending(),
        )
        .await
        .unwrap();
    assert_eq!(
        take_order(),
        [("host", Before), ("r1", Before), ("host", After)],
        "revoked paid text"
    );
    assert_eq!(withheld.outcome, Outcome::Failed);
    assert!(withheld.text.is_empty());
    let paid_usage = Usage {
        input_tokens: Some(7),
        output_tokens: Some(5),
    };
    assert_eq!(withheld.meta.as_ref().unwrap().usage, paid_usage);
    let (_, paid) = operation_for_request(&store.connection().unwrap(), &owner, "source-after")
        .unwrap()
        .unwrap();
    assert_eq!(paid.state, "failed");
    assert!(paid.artifact_id.is_none());
    assert_eq!(paid.meta.as_ref().unwrap().usage, paid_usage);
    assert!(store.summary_harness_admission(&owner, &paid.id).is_err());
    assert_eq!(invocations.lock().unwrap().len(), 1);
    control.source.set(true).unwrap();
    control.mode.store(0, Ordering::SeqCst);
    assert!(store.context_plan(&owner, &after_plan.id).is_err());

    let ready_plan = source_plan(&store, &owner, &target, &source, &source_branch);
    let ready_input = ready_plan.input().unwrap();
    let ready_journal = store
        .summary_journal(&owner, &ready_plan.id, "ready-native")
        .unwrap();
    provider.gate.store(1, Ordering::SeqCst);
    let ready = {
        let run = original_executor.execute(
            &selected,
            &ready_input,
            &ready_journal,
            std::future::pending(),
        );
        tokio::pin!(run);
        tokio::select! {
            result = &mut run => panic!("provider gate unexpectedly completed: {result:?}"),
            _ = provider.entered.notified() => {}
        }
        let operation = store.context_operation(&owner, "ready-native").unwrap();
        assert_eq!(operation.state, "started");
        // Generation keeps its selected target snapshot; ordinary history may advance.
        let mut advanced = start.clone();
        advanced.turn_id = store.session(&owner, &session.id).unwrap().next_turn;
        advanced.prompt = "A later independent target Turn.".into();
        handle
            .begin_with_harness(advanced.clone(), pin.clone())
            .await
            .unwrap();
        handle.finish(completed(&advanced)).await.unwrap();
        assert_ne!(
            store
                .context_target(&owner, &session.id, &branch.id)
                .unwrap()
                .head,
            target.head
        );
        assert!(
            branch_in(&store.connection().unwrap(), &session.id, &branch.id)
                .unwrap()
                .active_run
                .is_none()
        );
        assert_state_overlap_refused(&store, &owner, &activation);
        let change = prepare("summary-overlap", &activation);
        let installation = native_agent
            .prepare_frozen_harness_replacement_with_hooks(
                &pin,
                future_pin,
                original_definition.instructions.join("\n\n"),
                original_definition.limits.try_into().unwrap(),
                vec![Arc::new(NativeSummaryHook {
                    name: "r2",
                    order: order.clone(),
                    control: None,
                })],
                Arc::new(()),
            )
            .unwrap();
        change.commit().unwrap();
        installation.install();
        assert!(matches!(
            store.host_harness_activate_prepare(&owner, &reference, "summary-older-pin", &rollback),
            Err(Error::Conflict(_))
        ));
        provider.release.notify_one();
        run.await.unwrap()
    };
    provider.gate.store(0, Ordering::SeqCst);
    assert_eq!(ready.outcome, Outcome::Completed);
    assert_eq!(ready.meta.as_ref().unwrap().usage, paid_usage);
    let ready_operation = store.context_operation(&owner, "ready-native").unwrap();
    assert_eq!(ready_operation.state, "ready");
    let native_admission = store
        .summary_harness_admission(&owner, &ready_operation.id)
        .unwrap()
        .unwrap();
    assert_eq!(native_admission.turn_id, 4);
    assert_eq!(native_admission.ordinal, 1);
    assert_eq!(native_admission.harness, Some(binding));
    let artifact = store
        .context_artifact(&owner, ready_operation.artifact_id.as_ref().unwrap())
        .unwrap();
    assert_eq!(artifact.plan.target, target);
    let nodes = store.tree(&owner, &session.id).unwrap().len();
    assert_eq!(
        nodes, 3,
        "summary generation never appends fake conversation nodes"
    );
    assert!(store
        .context_apply(
            &owner,
            ApplyContext {
                artifact_id: artifact.id.clone(),
                target: target.clone(),
                mode: ApplyMode::Append,
                request_id: "stale-summary-apply".into(),
                confirmed_disclosure: true,
            }
        )
        .is_err());
    assert_eq!(
        store.context_artifact(&owner, &artifact.id).unwrap().id,
        artifact.id
    );
    assert_eq!(store.tree(&owner, &session.id).unwrap().len(), nodes);

    let future_executor = native_agent.summary_executor().unwrap();
    assert_eq!(
        store
            .summary_harness_admission(&owner, &ready_operation.id)
            .unwrap(),
        Some(native_admission.clone()),
        "historical admission retains R1 after desired R2 and target history movement",
    );
    let fresh_target = store
        .context_target(&owner, &session.id, &branch.id)
        .unwrap();
    let fixed_plan = source_plan(&store, &owner, &fresh_target, &source, &source_branch);
    let fixed_input = fixed_plan.input().unwrap();
    let stale_journal = store
        .summary_journal(&owner, &fixed_plan.id, "old-r1")
        .unwrap();
    assert!(original_executor
        .execute(
            &selected,
            &fixed_input,
            &stale_journal,
            std::future::pending(),
        )
        .await
        .is_err());
    assert!(store
        .context_generation_status(&owner, &fixed_plan.id, "old-r1", &start.identity)
        .unwrap()
        .is_none());
    let fixed_journal = store
        .summary_journal(&owner, &fixed_plan.id, "fixed")
        .unwrap();
    let fixed_executor = SummaryExecutor::new(Vec::new(), Duration::from_secs(1)).unwrap();
    let change = prepare("summary-before-fixed", &rollback);
    provider.gate.store(1, Ordering::SeqCst);
    let fixed = {
        let run = fixed_executor.execute(
            &selected,
            &fixed_input,
            &fixed_journal,
            std::future::pending(),
        );
        tokio::pin!(run);
        tokio::select! {
            result = &mut run => panic!("fixed provider gate unexpectedly completed: {result:?}"),
            _ = provider.entered.notified() => {}
        }
        assert!(matches!(change.commit(), Err(Error::Conflict(_))));
        provider.release.notify_one();
        run.await.unwrap()
    };
    assert_eq!(fixed.outcome, Outcome::Completed);
    let fixed_operation = store.context_operation(&owner, "fixed").unwrap();
    let fixed_admission = store
        .summary_harness_admission(&owner, &fixed_operation.id)
        .unwrap()
        .unwrap();
    assert!(fixed_admission.harness.is_none());
    assert_eq!(fixed_admission.ordinal, 1);
    let manual = store
        .context_manual(
            &owner,
            &fixed_plan.id,
            "manual",
            "A human-authored private summary.",
            None,
        )
        .unwrap();
    assert!(manual.identity.is_none());
    let manual_operation = store.context_operation(&owner, "manual").unwrap();
    assert!(store
        .summary_harness_admission(&owner, &manual_operation.id)
        .unwrap()
        .is_none());

    {
        let receipt_calls = invocations.lock().unwrap();
        assert_eq!(receipt_calls.len(), 3);
        let ready_call = &receipt_calls[1];
        assert_eq!(ready_call.identity, start.identity);
        assert_eq!(ready_call.turn_id, native_admission.turn_id);
        assert_eq!(ready_call.scope.as_ref().unwrap().session_id, session.id);
        assert_eq!(ready_call.scope.as_ref().unwrap().branch_id, branch.id);
        assert!(
            matches!(&ready_call.purpose, InvocationPurpose::Summary { operation_id, sources, .. }
            if operation_id == &ready_operation.id && sources == &ready_input.sources)
        );
    }
    assert_eq!(
        take_order(),
        [
            ("host", Before),
            ("r1", Before),
            ("host", After),
            ("r1", After)
        ]
    );
    let usage = store.usage(&owner, &session.id).unwrap();
    assert_eq!(
        (usage.model_calls, usage.calls_without_complete_usage),
        (5, 2)
    );
    assert_eq!((usage.input_tokens, usage.output_tokens), (None, None));
    let replay_journal = store
        .summary_journal(&owner, &fixed_plan.id, "fixed")
        .unwrap();
    assert!(fixed_executor
        .execute(
            &selected,
            &fixed_input,
            &replay_journal,
            std::future::pending(),
        )
        .await
        .is_err());
    assert_eq!(
        invocations.lock().unwrap().len(),
        3,
        "settled generation never rebills"
    );

    let reader = PrincipalId::new("internal:fixture:summary-session-reader").unwrap();
    store
        .context_grant_read(
            &source_owner,
            &source.id,
            &reader,
            true,
            vec![start.identity.account_id.clone()],
        )
        .unwrap();
    store
        .grant(&owner, &session.id, &reader, Some(false))
        .unwrap();
    assert!(store.tree(&reader, &session.id).is_ok());
    assert!(store
        .summary_harness_admission(&reader, &ready_operation.id)
        .is_err());
    for actor in [&owner, &reader] {
        assert!(store
            .commit_events_after(actor, 0, 512)
            .unwrap()
            .iter()
            .all(|event| event.kind != "context.generation_started"));
    }
    let user = crate::user_for_principal(&store.connection().unwrap(), &owner)
        .unwrap()
        .unwrap();
    for status in ["revoked", "active"] {
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE domain_memberships SET status=?1 WHERE user_id=?2",
                params![status, user],
            )
            .unwrap();
        assert_eq!(
            store
                .summary_harness_admission(&owner, &ready_operation.id)
                .is_ok(),
            status == "active"
        );
    }
    assert_eq!(store.tree(&owner, &session.id).unwrap().len(), nodes);
    // Abandon an entered R2 provider with no completion receipt. Only original
    // process recovery may release its admission; usage remains unknown.
    let abandoned_journal = store
        .summary_journal(&owner, &fixed_plan.id, "interrupted-native")
        .unwrap();
    provider.gate.store(1, Ordering::SeqCst);
    let (abandoned, abandoned_admission) = {
        let run = future_executor.execute(
            &selected,
            &fixed_input,
            &abandoned_journal,
            std::future::pending(),
        );
        tokio::pin!(run);
        tokio::select! {
            result = &mut run => panic!("abandoned provider gate unexpectedly completed: {result:?}"),
            _ = provider.entered.notified() => {}
        }
        let operation = store
            .context_operation(&owner, "interrupted-native")
            .unwrap();
        assert_eq!(operation.state, "started");
        let receipt = store
            .summary_harness_admission(&owner, &operation.id)
            .unwrap()
            .unwrap();
        assert_eq!(
            receipt.harness,
            store
                .host_harness_binding(&owner, &reference, &reference)
                .unwrap(),
        );
        assert_eq!(
            receipt.harness.as_ref().unwrap().revision,
            future.revision.as_str()
        );
        prepare("summary-rollback", &rollback).commit().unwrap();
        (operation, receipt)
    };
    assert_eq!(
        store
            .context_operation(&owner, &abandoned.id)
            .unwrap()
            .state,
        "started",
        "dropping a future cannot invent settlement or known usage",
    );
    let next = aw_control::ActivateHarnessRequest {
        expected_binding: aw_control::DecimalU64::new(3),
        ..activation
    };
    assert!(matches!(
        store.host_harness_activate_prepare(&owner, &reference, "summary-abandoned", &next),
        Err(Error::Conflict(_))
    ));
    assert_eq!(invocations.lock().unwrap().len(), 4);
    assert_eq!(take_order(), [("host", Before), ("r2", Before)]);
    drop((
        journal,
        before_journal,
        after_journal,
        ready_journal,
        fixed_journal,
        stale_journal,
        replay_journal,
        abandoned_journal,
    ));
    drop((handle, source_handle, native_agent, other_agent));
    drop((original_executor, future_executor, other_executor, control));
    drop(store);
    let reopened = SessionStore::open(&temp.0).unwrap();
    assert_eq!(
        reopened
            .summary_harness_admission(&owner, &ready_operation.id)
            .unwrap(),
        Some(native_admission),
    );
    assert_eq!(
        reopened
            .summary_harness_admission(&owner, &fixed_operation.id)
            .unwrap(),
        Some(fixed_admission),
    );
    assert!(reopened
        .summary_harness_admission(&owner, &manual_operation.id)
        .unwrap()
        .is_none());
    assert!(reopened
        .summary_harness_admission(&owner, &paid.id)
        .is_err());
    assert_eq!(
        reopened
            .context_operation(&owner, "ready-native")
            .unwrap()
            .state,
        "ready"
    );
    let recovered = reopened.context_operation(&owner, &abandoned.id).unwrap();
    assert_eq!(recovered.state, "interrupted");
    assert!(recovered.meta.is_none());
    assert!(recovered.artifact_id.is_none());
    assert!(recovered
        .error
        .as_deref()
        .is_some_and(|error| error.contains("no replay")));
    assert_eq!(
        reopened
            .summary_harness_admission(&owner, &abandoned.id)
            .unwrap(),
        Some(abandoned_admission),
    );
    let recovered_usage = reopened.usage(&owner, &session.id).unwrap();
    assert_eq!(
        (
            recovered_usage.model_calls,
            recovered_usage.calls_without_complete_usage
        ),
        (6, 3),
    );
    assert_eq!(
        (recovered_usage.input_tokens, recovered_usage.output_tokens),
        (None, None)
    );
    assert!(
        matches!(
            reopened
                .host_harness_activate_prepare(
                    &owner,
                    &reference,
                    "summary-owner-recovered",
                    &next,
                )
                .unwrap(),
            HarnessActivationStart::Prepared(_)
        ),
        "authoritatively recovered intent no longer holds admission"
    );
    let recovered_journal = reopened
        .summary_journal(&owner, &fixed_plan.id, "interrupted-native")
        .unwrap();
    assert!(fixed_executor
        .execute(
            &selected,
            &fixed_input,
            &recovered_journal,
            std::future::pending(),
        )
        .await
        .is_err());
    assert_eq!(
        reopened
            .context_generation_status(
                &owner,
                &fixed_plan.id,
                "interrupted-native",
                &start.identity,
            )
            .unwrap()
            .unwrap()
            .state,
        "interrupted",
    );
    assert_eq!(
        invocations.lock().unwrap().len(),
        4,
        "inspection, restart and retry never replay summaries"
    );
}
