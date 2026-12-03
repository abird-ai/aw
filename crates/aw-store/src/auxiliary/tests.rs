use super::*;
use crate::harness_binding::{
    tests::{assert_state_overlap_refused, completed, create, definition, turn_start, PrivateTemp},
    HarnessActivationStart,
};
use aw_agent_core::{
    AccountDescriptor, Agent, AgentOptions, AuxiliaryExecutor, DecisionKind, DecisionPhase,
    Extension, HookContext, HookEvent, HookFlow, HookFuture, HookStage, InvocationContext, Message,
    Role, TurnJournal, Usage,
};
use std::sync::atomic::{AtomicU8, Ordering};

type HookOrder = Arc<Mutex<Vec<(&'static str, DecisionKind, DecisionPhase, String)>>>;
type PromptOrder = Arc<Mutex<Vec<(&'static str, String, Vec<Message>)>>>;

fn operation_id(journal: &AuxiliaryJournalHandle) -> String {
    journal
        .operation
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .id
        .clone()
}

struct AuxiliaryHookControl {
    mode: AtomicU8,
    entered: tokio::sync::Notify,
    store: SessionStore,
    owner: PrincipalId,
}

struct NativeAuxiliaryHook {
    name: &'static str,
    order: HookOrder,
    prompts: PromptOrder,
    control: Option<Arc<AuxiliaryHookControl>>,
}

impl Extension for NativeAuxiliaryHook {
    fn name(&self) -> &str {
        self.name
    }
    fn wants_stage(&self, stage: HookStage) -> bool {
        matches!(stage, HookStage::Prompt | HookStage::Step)
    }
    fn on_hook<'a>(&'a self, ctx: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            if let HookEvent::Prompt {
                input,
                mut messages,
            } = event
            {
                assert!(messages
                    .iter()
                    .all(|message| message.provider_context.is_none()));
                self.prompts
                    .lock()
                    .unwrap()
                    .push((self.name, input.clone(), messages.clone()));
                if let Some(control) = &self.control {
                    match control.mode.load(Ordering::SeqCst) {
                        3 => {
                            control.entered.notify_one();
                            std::future::pending::<()>().await;
                        }
                        4 => {
                            messages.last_mut().unwrap().content =
                                "A substituted auxiliary request.".into();
                            return Ok(HookFlow::Next(Some(HookEvent::Prompt { input, messages })));
                        }
                        _ => {}
                    }
                }
                // Choose the prefix by the admitted purpose, not prompt text or turn_id.
                let purpose = match ctx.auxiliary_kind {
                    Some(AuxiliaryKind::Side) => "side",
                    Some(AuxiliaryKind::Title) => "title",
                    None => "auxiliary",
                };
                messages.insert(
                    0,
                    Message::text(
                        900_000,
                        Role::System,
                        format!("{} {purpose} Prompt prefix", self.name),
                    ),
                );
                return Ok(HookFlow::Next(Some(HookEvent::Prompt { input, messages })));
            }
            if let HookEvent::Step {
                kind,
                phase,
                evidence,
                ..
            } = &event
            {
                if matches!(kind, DecisionKind::Side | DecisionKind::Title) {
                    self.order
                        .lock()
                        .unwrap()
                        .push((self.name, *kind, *phase, evidence.clone()));
                    if let Some(control) = &self.control {
                        match (control.mode.load(Ordering::SeqCst), phase) {
                            (1, DecisionPhase::Before) if self.name == "r1" => {
                                control.entered.notify_one();
                                std::future::pending::<()>().await;
                            }
                            (2, DecisionPhase::After) if self.name == "host" => {
                                tokio::task::yield_now().await;
                                let connection = control.store.connection()?;
                                let user = crate::user_for_principal(&connection, &control.owner)?
                                    .unwrap();
                                db(connection.execute(
                                    "UPDATE domain_memberships SET status='revoked' WHERE user_id=?1",
                                    [&user],
                                ))?;
                            }
                            _ => {}
                        }
                    }
                }
            }
            Ok(HookFlow::Next(Some(event)))
        })
    }
}

#[derive(Default)]
struct NativeAuxiliaryProvider {
    invocations: Arc<Mutex<Vec<InvocationContext>>>,
    prompts: Arc<Mutex<Vec<Vec<Message>>>>,
    gate: AtomicU8,
    entered: tokio::sync::Notify,
    release: tokio::sync::Notify,
}

impl aw_agent_core::Provider for NativeAuxiliaryProvider {
    fn stream<'a>(
        &'a self,
        _: &'a [aw_agent_core::Message],
        _: &'a str,
        _: &'a mut aw_agent_core::DeltaSink<'_>,
    ) -> aw_agent_core::CompletionFuture<'a> {
        Box::pin(async {
            Err(Error::Protocol(
                "auxiliary fixture requires original invocation",
            ))
        })
    }
    fn invoke<'a>(
        &'a self,
        invocation: &'a InvocationContext,
        messages: &'a [aw_agent_core::Message],
        model: &'a str,
        tools: &'a [aw_agent_core::ToolSpec],
        sink: &'a mut aw_agent_core::DeltaSink<'_>,
    ) -> aw_agent_core::ModelFuture<'a> {
        Box::pin(async move {
            assert_eq!(model, "model");
            assert!(tools.is_empty());
            assert!(messages
                .iter()
                .all(|message| message.provider_context.is_none()));
            self.invocations.lock().unwrap().push(invocation.clone());
            self.prompts.lock().unwrap().push(messages.to_vec());
            if self.gate.load(Ordering::SeqCst) != 0 {
                self.entered.notify_one();
                self.release.notified().await;
            }
            let InvocationPurpose::Auxiliary { auxiliary_kind, .. } = &invocation.purpose else {
                panic!("auxiliary provider received another operation purpose");
            };
            sink(if auxiliary_kind == "title" {
                "Concise native title"
            } else {
                "Private side answer"
            })?;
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

#[tokio::test]
async fn hook_free_guardian_withholds_reply_after_participant_view_is_revoked() {
    let temp = PrivateTemp::new();
    let store = SessionStore::open(&temp.0).unwrap();
    let owner = PrincipalId::new("internal:fixture:guardian-owner").unwrap();
    let (session, branch, target) = create(&store, &owner, &temp.0);
    let (_, handle) = store.activate(&owner, &session.id, &branch.id).unwrap();
    handle.begin(turn_start(&owner)).await.unwrap();
    let provider = Arc::new(NativeAuxiliaryProvider {
        gate: AtomicU8::new(1),
        ..Default::default()
    });
    let agent = Agent::builder(provider.clone(), AgentOptions::new("guardian", "model"))
        .build()
        .unwrap();
    let actor = agent.actor();
    let selected = agent
        .provider_accounts()
        .select(actor, "guardian", "model")
        .unwrap();
    let grant = store
        .set_session_participation(
            &owner,
            &session.id,
            actor,
            SessionParticipationPermissions {
                view: true,
                submit: true,
                ..Default::default()
            },
        )
        .unwrap();
    let claim = store
        .policy_admission_claim(PolicyAdmissionRequest {
            session_id: session.id.clone(),
            branch_id: branch.id.clone(),
            turn_id: 1,
            writer_epoch: store
                .workspace_writer(&owner, None, &session.workspace_id)
                .unwrap()
                .writer_epoch,
            call_id: "guarded-call".into(),
            canonical_target: target,
            request_sha256: "a".repeat(64),
            subject: PolicyAdmissionSubject::from_participation(&grant),
            policy_revision_sha256: "b".repeat(64),
            authority_sha256: "c".repeat(64),
            candidate_local: true,
            candidate_delegate_agent: false,
            guardian_required: true,
            guardian_identity: Some(selected.identity().clone()),
            guardian_site: Some(selected.identity().inference_executor.clone()),
            approval_scope: None,
            authorized_approvers: Vec::new(),
            approval_expires_at: None,
        })
        .unwrap();
    let input = AuxiliaryInput {
        kind: AuxiliaryKind::Side,
        messages: vec![Message::text(1, Role::User, "Review this call.")],
        max_output_bytes: 512,
        timeout: std::time::Duration::from_secs(5),
    };
    let result = {
        let executor = AuxiliaryExecutor::default();
        let journal =
            PolicyGuardianJournal::new(store.clone(), actor.clone(), &session.id, &claim.id);
        let run = executor.execute(&selected, &input, &journal, std::future::pending());
        tokio::pin!(run);
        tokio::select! {
            result = &mut run => panic!("guardian did not reach provider gate: {result:?}"),
            _ = provider.entered.notified() => {}
        }
        store
            .revoke_session_participation(&owner, &session.id, actor)
            .unwrap();
        assert!(store
            .policy_admission_fact(actor, &session.id, &claim.id)
            .is_err());
        provider.release.notify_one();
        run.await.unwrap()
    };
    assert_eq!(result.outcome, Outcome::Failed);
    assert!(result.text.is_empty());
    drop((handle, store));
    let store = SessionStore::open(&temp.0).unwrap();
    let receipt = store
        .policy_admission_fact(&owner, &session.id, &claim.id)
        .unwrap();
    assert_eq!(receipt.state, PolicyAdmissionState::GuardianUnknown);
    assert!(receipt.guardian_result_sha256.is_none());
    assert!(receipt.decision_sha256.is_none());
    assert_eq!(
        receipt.guardian_meta.unwrap().usage,
        Usage {
            input_tokens: Some(7),
            output_tokens: Some(5)
        }
    );
    store
        .set_session_participation(&owner, &session.id, actor, grant.permissions)
        .unwrap();
    let replay = store.policy_admission_claim(claim.request).unwrap();
    assert_eq!(replay.id, claim.id);
    assert_eq!(replay.state, PolicyAdmissionState::GuardianUnknown);
    let journal = PolicyGuardianJournal::new(store, actor.clone(), session.id, claim.id);
    assert!(AuxiliaryExecutor::default()
        .execute(&selected, &input, &journal, std::future::pending())
        .await
        .is_err());
    assert_eq!(provider.invocations.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn native_auxiliary_retains_original_target_source_and_factual_settlement() {
    let temp = PrivateTemp::new();
    let owner = PrincipalId::new("internal:fixture:auxiliary-native-owner").unwrap();
    let store = SessionStore::open(&temp.0).unwrap();
    let (session, branch, reference) = create(&store, &owner, &temp.0);
    let start = turn_start(&owner);
    let mut original_definition = definition();
    let hook = aw_control::ComponentRef {
        role: aw_control::ComponentRole::Hook,
        owner: "fixture.auxiliary".into(),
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
            "auxiliary-source",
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
    let (_, seed_handle) = store.activate(&owner, &session.id, &branch.id).unwrap();
    seed_handle
        .begin_with_harness(start.clone(), pin.clone())
        .await
        .unwrap();
    seed_handle.finish(completed(&start)).await.unwrap();
    drop(seed_handle);
    let mut future_definition = original_definition.clone();
    future_definition.name = "future auxiliary target".into();
    future_definition.hooks.as_mut().unwrap()[0].revision = "r2".into();
    future_definition
        .components
        .last_mut()
        .unwrap()
        .component
        .revision = "r2".into();
    let future = store
        .host_harness_prepare(&owner, &reference, "auxiliary-future", future_definition)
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
    let order: HookOrder = Arc::new(Mutex::new(Vec::new()));
    let prompt_order: PromptOrder = Arc::new(Mutex::new(Vec::new()));
    let provider_prompts = Arc::new(Mutex::new(Vec::new()));
    let invocations = Arc::new(Mutex::new(Vec::new()));
    let control = Arc::new(AuxiliaryHookControl {
        mode: AtomicU8::new(0),
        entered: tokio::sync::Notify::new(),
        store: store.clone(),
        owner: owner.clone(),
    });
    let provider = Arc::new(NativeAuxiliaryProvider {
        invocations: invocations.clone(),
        prompts: provider_prompts.clone(),
        ..Default::default()
    });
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
        .extension(NativeAuxiliaryHook {
            name: "host",
            order: order.clone(),
            prompts: prompt_order.clone(),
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
    let mut hooks = aw_agent_core::HookRegistry::new();
    let r1 = hooks
        .register(
            "fixture",
            "auxiliary",
            "r1",
            1,
            NativeAuxiliaryHook {
                name: "r1",
                order: order.clone(),
                prompts: prompt_order.clone(),
                control: Some(control.clone()),
            },
        )
        .unwrap();
    let base = Arc::new(());
    let base_alive = Arc::downgrade(&base);
    let r1_dependencies = Arc::new(hooks.clone());
    let r1_alive = Arc::downgrade(&r1_dependencies);
    native_agent
        .prepare_frozen_harness(
            pin.clone(),
            original_definition.instructions.join("\n\n"),
            original_definition.limits.try_into().unwrap(),
            base,
        )
        .unwrap()
        .with_hooks(vec![hooks.get(&r1).unwrap()], r1_dependencies)
        .unwrap()
        .install();
    let selected = native_agent.frozen_provider_selection().unwrap().unwrap();
    let side_input = AuxiliaryInput {
        kind: AuxiliaryKind::Side,
        messages: native_agent
            .auxiliary_messages(&selected, "Answer a private side question.")
            .await
            .unwrap(),
        max_output_bytes: 4096,
        timeout: Duration::from_secs(30),
    };
    let title_input = AuxiliaryInput {
        kind: AuxiliaryKind::Title,
        messages: native_agent
            .auxiliary_messages(&selected, "Return only a concise title.")
            .await
            .unwrap(),
        max_output_bytes: 512,
        timeout: Duration::from_secs(30),
    };
    let side_digest = side_input.digest().unwrap();
    let title_digest = title_input.digest().unwrap();
    assert_eq!(
        prompt_order
            .lock()
            .unwrap()
            .iter()
            .map(|(name, _, _)| *name)
            .collect::<Vec<_>>(),
        ["host", "host"],
        "fixed Prompt preparation runs once per original auxiliary input"
    );
    let owner_cancel = aw_agent_core::CancellationToken::new();
    native_agent
        .bind_execution_scope(
            aw_agent_core::ExecutionOwnershipScope::from_trusted_host(
                &reference,
                owner_cancel.clone(),
            )
            .unwrap(),
        )
        .unwrap();
    let scoped_executor = native_agent.auxiliary_executor().unwrap();
    // Releasing the Agent's temporary binding does not retarget a captured executor.
    native_agent.clear_execution_scope();
    let original_executor = native_agent.auxiliary_executor().unwrap();
    assert_eq!(native_agent.turns().len(), 1);
    let original_nodes = store.tree(&owner, &session.id).unwrap().len();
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
    assert_eq!(
        other_pin, pin,
        "only the original canonical target Agent differs"
    );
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
            vec![Arc::new(NativeAuxiliaryHook {
                name: "other-target",
                order: order.clone(),
                prompts: prompt_order.clone(),
                control: None,
            })],
            Arc::new(()),
        )
        .unwrap()
        .install();
    let other_executor = other_agent.auxiliary_executor().unwrap();
    let new_journal =
        || AuxiliaryJournalHandle::new(store.clone(), owner.clone(), &session.id, &branch.name);
    let journal = new_journal();
    assert!(other_executor
        .execute(&selected, &side_input, &journal, std::future::pending())
        .await
        .is_err());
    assert!(journal.operation.lock().unwrap().is_none());
    assert!(order.lock().unwrap().is_empty());
    assert!(invocations.lock().unwrap().is_empty());
    assert_eq!(prompt_order.lock().unwrap().len(), 2);

    control.mode.store(3, Ordering::SeqCst);
    let prompt_journal = new_journal();
    let prompt_cancelled = {
        let run = scoped_executor.execute(
            &selected,
            &side_input,
            &prompt_journal,
            std::future::pending(),
        );
        tokio::pin!(run);
        tokio::select! {
            result = &mut run => panic!("selected Prompt gate unexpectedly completed: {result:?}"),
            _ = control.entered.notified() => {}
        }
        let operation = operation_id(&prompt_journal);
        let receipt = store
            .auxiliary_harness_admission(&owner, &operation)
            .unwrap()
            .unwrap();
        assert_eq!(receipt.harness, Some(binding.clone()));
        assert!(receipt.outcome.is_none());
        assert!(receipt.meta.is_none());
        let started: Started = serde_json::from_value(
            fact_in(
                &store.connection().unwrap(),
                &operation,
                "auxiliary.started",
            )
            .unwrap()
            .unwrap()
            .body,
        )
        .unwrap();
        assert_eq!(started.input_sha256, side_digest);
        assert!(order.lock().unwrap().is_empty(), "Step has not begun");
        assert!(invocations.lock().unwrap().is_empty());
        assert!(
            branch_in(&store.connection().unwrap(), &session.id, &branch.id)
                .unwrap()
                .active_run
                .is_none()
        );
        owner_cancel.cancel();
        run.await.unwrap()
    };
    assert_eq!(prompt_cancelled.outcome, Outcome::Cancelled);
    assert!(prompt_cancelled.meta.is_none());
    assert!(prompt_cancelled.text.is_empty());
    let prompt_receipt = store
        .auxiliary_harness_admission(&owner, &prompt_cancelled.operation_id)
        .unwrap()
        .unwrap();
    assert_eq!(prompt_receipt.outcome, Some(Outcome::Cancelled));
    assert!(prompt_receipt.meta.is_none());

    assert!(matches!(
        scoped_executor
            .execute(&selected, &side_input, &journal, std::future::pending())
            .await,
        Err(Error::Cancelled)
    ));
    assert!(
        journal.operation.lock().unwrap().is_none(),
        "no new intent after causal cancellation"
    );

    let mut malformed_tail = side_input.clone();
    malformed_tail.messages.last_mut().unwrap().role = Role::Assistant;
    let mut private_context = side_input.clone();
    private_context
        .messages
        .iter_mut()
        .find(|message| message.role == Role::Assistant)
        .unwrap()
        .provider_context = Some("private auxiliary continuation".into());
    let mut prompt_failures = Vec::new();
    for (mode, request) in [
        (0, malformed_tail),
        (0, private_context),
        (4, side_input.clone()),
    ] {
        control.mode.store(mode, Ordering::SeqCst);
        let rejected_journal = new_journal();
        let prompt_count = prompt_order.lock().unwrap().len();
        let rejected = original_executor
            .execute(
                &selected,
                &request,
                &rejected_journal,
                std::future::pending(),
            )
            .await
            .unwrap();
        assert_eq!(rejected.outcome, Outcome::Failed);
        assert!(rejected.meta.is_none());
        assert!(rejected.text.is_empty());
        assert_eq!(
            prompt_order.lock().unwrap().len(),
            prompt_count + usize::from(mode == 4),
            "invalid original context never reaches a selected callback"
        );
        assert!(order.lock().unwrap().is_empty());
        assert!(invocations.lock().unwrap().is_empty());
        let receipt = store
            .auxiliary_harness_admission(&owner, &rejected.operation_id)
            .unwrap()
            .unwrap();
        assert_eq!(receipt.harness, Some(binding.clone()));
        assert_eq!(receipt.outcome, Some(Outcome::Failed));
        assert!(receipt.meta.is_none());
        let started: Started = serde_json::from_value(
            fact_in(
                &store.connection().unwrap(),
                &rejected.operation_id,
                "auxiliary.started",
            )
            .unwrap()
            .unwrap()
            .body,
        )
        .unwrap();
        assert_eq!(started.input_sha256, request.digest().unwrap());
        prompt_failures.push(rejected.operation_id);
    }
    assert_eq!(side_input.digest().unwrap(), side_digest);
    assert_eq!(title_input.digest().unwrap(), title_digest);

    control.mode.store(1, Ordering::SeqCst);
    let cancel = tokio::sync::Notify::new();
    let cancelled = {
        let run = original_executor.execute(&selected, &side_input, &journal, cancel.notified());
        tokio::pin!(run);
        tokio::select! {
            result = &mut run => panic!("Before gate unexpectedly completed: {result:?}"),
            _ = control.entered.notified() => {}
        }
        let operation = operation_id(&journal);
        let receipt = store
            .auxiliary_harness_admission(&owner, &operation)
            .unwrap()
            .unwrap();
        assert_eq!(receipt.kind, AuxiliaryKind::Side);
        assert_eq!(receipt.harness, Some(binding.clone()));
        assert!(receipt.outcome.is_none());
        let forged = AuxiliaryResult {
            operation_id: operation.clone(),
            kind: AuxiliaryKind::Title,
            outcome: Outcome::Completed,
            text: "Forged title settlement".into(),
            meta: None,
            error: None,
        };
        assert!(journal.finish(&forged).await.is_err());
        assert!(store
            .auxiliary_harness_admission(&owner, &operation)
            .unwrap()
            .unwrap()
            .outcome
            .is_none());
        assert!(
            branch_in(&store.connection().unwrap(), &session.id, &branch.id)
                .unwrap()
                .active_run
                .is_none()
        );
        cancel.notify_one();
        run.await.unwrap()
    };
    assert_eq!(cancelled.outcome, Outcome::Cancelled);
    assert!(cancelled.meta.is_none());
    assert!(cancelled.text.is_empty());
    assert!(invocations.lock().unwrap().is_empty());
    assert!(journal.begin(&side_input, &start.identity).await.is_err());
    assert!(journal.finish(&cancelled).await.is_err());
    assert_eq!(
        store
            .auxiliary_harness_admission(&owner, &cancelled.operation_id)
            .unwrap()
            .unwrap()
            .outcome,
        Some(Outcome::Cancelled),
    );

    control.mode.store(0, Ordering::SeqCst);
    let title_journal = new_journal();
    let denied_journal = new_journal();
    let mut side = Box::pin(original_executor.execute(
        &selected,
        &side_input,
        &denied_journal,
        std::future::pending(),
    ));
    let rollback = aw_control::ActivateHarnessRequest {
        agent_ref: aw_control::AgentRef::new(reference.clone()).unwrap(),
        revision: candidate.revision.clone(),
        expected_binding: aw_control::DecimalU64::new(2),
        boundary: aw_control::HarnessActivationBoundary::NextTurn,
    };
    provider.gate.store(1, Ordering::SeqCst);
    let title = {
        let run = original_executor.execute(
            &selected,
            &title_input,
            &title_journal,
            std::future::pending(),
        );
        tokio::pin!(run);
        tokio::select! {
            result = &mut run => panic!("title never reached the provider: {result:?}"),
            _ = provider.entered.notified() => {}
        }
        tokio::select! {
            result = &mut side => panic!("side never reached the provider: {result:?}"),
            _ = provider.entered.notified() => {}
        }
        assert_state_overlap_refused(&store, &owner, &activation);
        let HarnessActivationStart::Prepared(change) = store
            .host_harness_activate_prepare(&owner, &reference, "auxiliary-overlap", &activation)
            .unwrap()
        else {
            panic!("new activation unexpectedly replayed")
        };
        let installation = native_agent
            .prepare_frozen_harness_replacement_with_hooks(
                &pin,
                future_pin.clone(),
                original_definition.instructions.join("\n\n"),
                original_definition.limits.try_into().unwrap(),
                vec![Arc::new(NativeAuxiliaryHook {
                    name: "r2",
                    order: order.clone(),
                    prompts: prompt_order.clone(),
                    control: None,
                })],
                Arc::new(()),
            )
            .unwrap();
        change.commit().unwrap();
        installation.install();
        // R1 can finish. It cannot admit a fresh call or carry a third selection.
        let fresh = new_journal();
        assert!(original_executor
            .execute(&selected, &title_input, &fresh, std::future::pending())
            .await
            .is_err());
        assert!(fresh.operation.lock().unwrap().is_none());
        assert!(matches!(
            store.host_harness_activate_prepare(&owner, &reference, "overlap-rollback", &rollback),
            Err(Error::Conflict(_))
        ));
        provider.gate.store(0, Ordering::SeqCst);
        provider.release.notify_waiters();
        run.await.unwrap()
    };
    let future_executor = native_agent.auxiliary_executor().unwrap();
    assert_eq!(title.outcome, Outcome::Completed);
    assert_eq!(title.text, "Concise native title");
    assert_eq!(
        store.session(&owner, &session.id).unwrap().title,
        session.title,
        "title generation does not perform caller-owned title publication"
    );
    assert_eq!(
        store.tree(&owner, &session.id).unwrap().len(),
        original_nodes
    );
    let title_receipt = store
        .auxiliary_harness_admission(&owner, &title.operation_id)
        .unwrap()
        .unwrap();
    assert_eq!(title_receipt.kind, AuxiliaryKind::Title);
    assert_eq!(title_receipt.harness, Some(binding.clone()));
    assert_eq!(title_receipt.outcome, Some(Outcome::Completed));
    let paid_usage = Usage {
        input_tokens: Some(7),
        output_tokens: Some(5),
    };
    assert_eq!(title_receipt.meta.as_ref().unwrap().usage, paid_usage);
    assert!(original_executor
        .execute(
            &selected,
            &title_input,
            &title_journal,
            std::future::pending(),
        )
        .await
        .is_err());
    assert_eq!(
        invocations.lock().unwrap().len(),
        2,
        "one original journal never rebills"
    );

    // The other R1 call returns after revocation; settle usage but withhold the answer.
    control.mode.store(2, Ordering::SeqCst);
    let denied = side.await.unwrap();
    // Idle R1 captures still own their Hook and its dependencies, not admission.
    drop(scoped_executor);
    assert!(r1_alive.upgrade().is_some());
    assert!(matches!(hooks.remove(&r1, None), Err(Error::Conflict(_))));
    drop(original_executor);
    hooks.remove(&r1, None).unwrap();
    assert!(r1_alive.upgrade().is_none());
    assert!(base_alive.upgrade().is_some());
    assert_eq!(denied.outcome, Outcome::Failed);
    assert!(denied.text.is_empty());
    assert_eq!(denied.meta.as_ref().unwrap().usage, paid_usage);
    assert!(store
        .auxiliary_harness_admission(&owner, &denied.operation_id)
        .is_err());
    let user = crate::user_for_principal(&store.connection().unwrap(), &owner)
        .unwrap()
        .unwrap();
    store
        .connection()
        .unwrap()
        .execute(
            "UPDATE domain_memberships SET status='active' WHERE user_id=?1",
            [&user],
        )
        .unwrap();
    control.mode.store(0, Ordering::SeqCst);
    let denied_receipt = store
        .auxiliary_harness_admission(&owner, &denied.operation_id)
        .unwrap()
        .unwrap();
    assert_eq!(denied_receipt.outcome, Some(Outcome::Failed));
    assert_eq!(denied_receipt.meta.as_ref().unwrap().usage, paid_usage);
    assert_eq!(denied_receipt.harness, Some(binding.clone()));

    let fixed_journal = new_journal();
    let fixed_executor = AuxiliaryExecutor::default();
    let before_fixed = order.lock().unwrap().len();
    let prompts_before_fixed = prompt_order.lock().unwrap().len();
    // A fixed-host call admitted after preflight still fences the actual CAS.
    let HarnessActivationStart::Prepared(change) = store
        .host_harness_activate_prepare(&owner, &reference, "fixed-rollback", &rollback)
        .unwrap()
    else {
        panic!("new activation unexpectedly replayed")
    };
    provider.gate.store(1, Ordering::SeqCst);
    let fixed = {
        let run = fixed_executor.execute(
            &selected,
            &side_input,
            &fixed_journal,
            std::future::pending(),
        );
        tokio::pin!(run);
        tokio::select! {
            result = &mut run => panic!("fixed call never reached the provider: {result:?}"),
            _ = provider.entered.notified() => {}
        }
        assert!(matches!(change.commit(), Err(Error::Conflict(_))));
        provider.gate.store(0, Ordering::SeqCst);
        provider.release.notify_one();
        run.await.unwrap()
    };
    assert_eq!(fixed.outcome, Outcome::Completed);
    assert_eq!(
        order.lock().unwrap().len(),
        before_fixed,
        "default auxiliary remains fixed and hook-free"
    );
    assert_eq!(prompt_order.lock().unwrap().len(), prompts_before_fixed);
    let fixed_receipt = store
        .auxiliary_harness_admission(&owner, &fixed.operation_id)
        .unwrap()
        .unwrap();
    assert!(fixed_receipt.harness.is_none());
    assert_eq!(fixed_receipt.kind, AuxiliaryKind::Side);
    assert_eq!(fixed_receipt.meta.as_ref().unwrap().usage, paid_usage);
    assert_eq!(
        store.tree(&owner, &session.id).unwrap().len(),
        original_nodes
    );
    assert_eq!(
        store.session(&owner, &session.id).unwrap().next_turn,
        2,
        "auxiliary inference never invents a parent Turn"
    );
    {
        let seen = order.lock().unwrap();
        assert_eq!(
            seen.len(),
            9,
            "the selected Hook never sees output after host revocation"
        );
        assert_eq!(seen[8].0, "host");
        for pair in seen[..8].chunks_exact(2) {
            assert_eq!(pair[0].0, "host");
            assert_eq!(pair[1].0, "r1");
            assert_eq!((pair[0].1, pair[0].2), (pair[1].1, pair[1].2));
            assert_eq!(pair[0].3, pair[1].3);
            if pair[0].2 == DecisionPhase::Before {
                assert_eq!(
                    pair[0].3,
                    if pair[0].1 == DecisionKind::Title {
                        &title_digest
                    } else {
                        &side_digest
                    }
                    .as_str()
                );
            }
        }
        assert_eq!(
            (seen[2].1, seen[2].2),
            (DecisionKind::Title, DecisionPhase::Before)
        );
        assert_eq!(
            (seen[6].1, seen[6].2),
            (DecisionKind::Title, DecisionPhase::After)
        );
        assert_eq!(
            (seen[8].1, seen[8].2),
            (DecisionKind::Side, DecisionPhase::After)
        );
    }

    {
        let prompts = prompt_order.lock().unwrap();
        assert_eq!(
            prompts.iter().map(|(name, _, _)| *name).collect::<Vec<_>>(),
            ["host", "host", "r1", "r1", "r1", "r1", "r1"]
        );
        for (_, input, messages) in prompts.iter().filter(|(name, _, _)| *name != "host") {
            let expected = if input == "Return only a concise title." {
                &title_input
            } else {
                &side_input
            };
            assert_eq!(input, &expected.messages.last().unwrap().content);
            assert_eq!(
                serde_json::to_value(messages).unwrap(),
                serde_json::to_value(&expected.messages).unwrap(),
                "selected Prompt receives the exact admitted public tail"
            );
        }
    }

    let stale_journal = new_journal();
    provider.gate.store(1, Ordering::SeqCst);
    let stale = {
        let run = future_executor.execute(
            &selected,
            &side_input,
            &stale_journal,
            std::future::pending(),
        );
        tokio::pin!(run);
        tokio::select! {
            result = &mut run => panic!("provider gate unexpectedly completed: {result:?}"),
            _ = provider.entered.notified() => {}
        }
        // The original journal advances its own cursor while the provider is in flight.
        let mut advanced = start.clone();
        advanced.turn_id = 2;
        advanced.prompt = "Advance the shared journal.".into();
        handle
            .begin_with_harness(advanced.clone(), future_pin.clone())
            .await
            .unwrap();
        handle.finish(completed(&advanced)).await.unwrap();
        assert!(
            branch_in(&store.connection().unwrap(), &session.id, &branch.id)
                .unwrap()
                .active_run
                .is_none()
        );
        provider.release.notify_one();
        run.await.unwrap()
    };
    provider.gate.store(0, Ordering::SeqCst);
    assert_eq!(stale.outcome, Outcome::Failed);
    assert!(stale.text.is_empty());
    assert_eq!(stale.meta.as_ref().unwrap().usage, paid_usage);
    assert!(stale
        .error
        .as_deref()
        .is_some_and(|error| error.contains("context changed")));
    assert_eq!(native_agent.turns().len(), 1);
    assert_eq!(
        store.tree(&owner, &session.id).unwrap().len(),
        original_nodes + 2
    );
    let stale_receipt = store
        .auxiliary_harness_admission(&owner, &stale.operation_id)
        .unwrap()
        .unwrap();
    assert_eq!(stale_receipt.outcome, Some(Outcome::Failed));
    assert_eq!(stale_receipt.meta.as_ref().unwrap().usage, paid_usage);
    assert_eq!(
        store
            .auxiliary_harness_admission(&owner, &title.operation_id)
            .unwrap()
            .unwrap()
            .harness,
        Some(binding),
        "historical admission retains exact R1 after history and desired selection move",
    );

    let reader = PrincipalId::new("internal:fixture:auxiliary-session-reader").unwrap();
    store
        .grant(&owner, &session.id, &reader, Some(false))
        .unwrap();
    assert!(store.tree(&reader, &session.id).is_ok());
    assert!(store
        .auxiliary_harness_admission(&reader, &title.operation_id)
        .is_err());
    let mut native_operations = vec![
        &prompt_cancelled.operation_id,
        &cancelled.operation_id,
        &title.operation_id,
        &denied.operation_id,
        &stale.operation_id,
    ];
    native_operations.extend(prompt_failures.iter());
    for actor in [&owner, &reader] {
        let events = store.commit_events_after(actor, 0, 512).unwrap();
        assert!(events.iter().all(|event| {
            !native_operations
                .iter()
                .any(|id| event.payload["operation_id"].as_str() == Some(id.as_str()))
        }));
        assert!(events.iter().any(|event| event.kind == "auxiliary.started"
            && event.payload["operation_id"] == fixed.operation_id));
        assert!(events.iter().any(|event| event.kind == "auxiliary.finished"
            && event.payload["operation_id"] == fixed.operation_id));
    }
    {
        let calls = invocations.lock().unwrap();
        assert_eq!(calls.len(), 4);
        let prompts = provider_prompts.lock().unwrap();
        for (index, (invocation, input)) in calls
            .iter()
            .zip([&title_input, &side_input, &side_input, &side_input])
            .enumerate()
        {
            let InvocationPurpose::Auxiliary { input_sha256, .. } = &invocation.purpose else {
                panic!("provider must retain original auxiliary identity");
            };
            assert_eq!(input_sha256, &input.digest().unwrap());
            let selected_prefix = usize::from(index != 2);
            if selected_prefix != 0 {
                assert_eq!(
                    prompts[index][0].content,
                    format!(
                        "{} {} Prompt prefix",
                        if index < 2 { "r1" } else { "r2" },
                        input.kind.label()
                    )
                );
            }
            assert_eq!(
                serde_json::to_value(&prompts[index][selected_prefix..]).unwrap(),
                serde_json::to_value(&input.messages).unwrap(),
                "the provider projection adds only the selected prefix"
            );
            assert_eq!(
                prompts[index]
                    .iter()
                    .filter(|message| message.content == "host auxiliary Prompt prefix")
                    .count(),
                1,
                "fixed host Prompt is not rerun by the native executor"
            );
            assert_eq!(invocation.identity, start.identity);
            assert_eq!(invocation.turn_id, 0);
            assert_eq!(invocation.ordinal, 1);
            assert_eq!(invocation.scope.as_ref().unwrap().session_id, session.id);
            assert_eq!(invocation.scope.as_ref().unwrap().branch_id, branch.id);
        }
    }

    // Recover only through the original process owner; dropping a callback does
    // not manufacture factual settlement or known zero usage.
    let (fresh_view, fresh_handle) = store.activate(&owner, &session.id, &branch.id).unwrap();
    let mut fresh_agent = make_agent(&reference, fresh_view.history, fresh_handle);
    fresh_agent
        .prepare_frozen_harness_with_hooks(
            future_pin,
            original_definition.instructions.join("\n\n"),
            original_definition.limits.try_into().unwrap(),
            vec![Arc::new(NativeAuxiliaryHook {
                name: "r2",
                order: order.clone(),
                prompts: prompt_order.clone(),
                control: None,
            })],
            Arc::new(()),
        )
        .unwrap()
        .install();
    let fresh_selected = fresh_agent.frozen_provider_selection().unwrap().unwrap();
    let fresh_prompt = aw_agent_core::AuxiliaryPrompt {
        kind: AuxiliaryKind::Side,
        prompt: "A fresh side question.",
        max_output_bytes: 4096,
        timeout: Duration::from_secs(30),
    };
    let abandoned_journal = new_journal();
    provider.gate.store(1, Ordering::SeqCst);
    let abandoned = {
        let run = fresh_agent.run_auxiliary(
            &fresh_selected,
            fresh_prompt,
            &abandoned_journal,
            std::future::pending(),
        );
        tokio::pin!(run);
        tokio::select! {
            result = &mut run => panic!("abandoned provider unexpectedly completed: {result:?}"),
            _ = provider.entered.notified() => {}
        }
        let operation = operation_id(&abandoned_journal);
        let receipt = store
            .auxiliary_harness_admission(&owner, &operation)
            .unwrap()
            .unwrap();
        assert!(receipt.outcome.is_none());
        assert!(receipt.meta.is_none());
        assert_eq!(
            receipt.harness.as_ref().unwrap().revision,
            future.revision.as_str()
        );
        operation
    };
    assert!(store
        .auxiliary_harness_admission(&owner, &abandoned)
        .unwrap()
        .unwrap()
        .outcome
        .is_none());
    assert_eq!(invocations.lock().unwrap().len(), 5);
    {
        let prompts = provider_prompts.lock().unwrap();
        assert_eq!(prompts[4][0].content, "r2 side Prompt prefix");
        let seen = prompt_order.lock().unwrap();
        let (hook, prompt, fixed_messages) = seen.last().unwrap();
        assert_eq!((*hook, prompt.as_str()), ("r2", fresh_prompt.prompt));
        assert_eq!(seen[seen.len() - 2].0, "host");
        assert_eq!(
            serde_json::to_value(&prompts[4][1..]).unwrap(),
            serde_json::to_value(fixed_messages).unwrap()
        );
    }
    drop((
        journal,
        prompt_journal,
        title_journal,
        denied_journal,
        fixed_journal,
        stale_journal,
        abandoned_journal,
    ));
    drop((handle, native_agent, other_agent, fresh_agent));
    drop((future_executor, other_executor, control));
    assert!(base_alive.upgrade().is_none());
    drop(store);
    let reopened = SessionStore::open(&temp.0).unwrap();
    let recovered = reopened
        .auxiliary_harness_admission(&owner, &abandoned)
        .unwrap()
        .unwrap();
    assert_eq!(recovered.outcome, Some(Outcome::Failed));
    assert!(recovered.meta.is_none());
    let error = recovered.error.as_deref().unwrap();
    assert!(
        error.contains("interrupted") && error.contains("unknown") && error.contains("no replay")
    );
    assert_eq!(
        recovered.harness.as_ref().unwrap().revision,
        future.revision.as_str()
    );
    assert!(
        matches!(
            reopened
                .host_harness_activate_prepare(
                    &owner,
                    &reference,
                    "auxiliary-owner-recovered",
                    &rollback,
                )
                .unwrap(),
            HarnessActivationStart::Prepared(_)
        ),
        "authoritative recovery releases admission without inventing completion"
    );
    let cancelled_prompt = reopened
        .auxiliary_harness_admission(&owner, &prompt_cancelled.operation_id)
        .unwrap()
        .unwrap();
    assert_eq!(cancelled_prompt.outcome, Some(Outcome::Cancelled));
    assert!(cancelled_prompt.meta.is_none());
    for operation in &prompt_failures {
        let failed = reopened
            .auxiliary_harness_admission(&owner, operation)
            .unwrap()
            .unwrap();
        assert_eq!(failed.outcome, Some(Outcome::Failed));
        assert!(failed.meta.is_none());
    }
    let historical = reopened
        .auxiliary_harness_admission(&owner, &title.operation_id)
        .unwrap()
        .unwrap();
    assert_eq!(historical.kind, AuxiliaryKind::Title);
    assert_eq!(historical.harness, title_receipt.harness);
    assert_eq!(historical.outcome, Some(Outcome::Completed));
    assert_eq!(historical.meta.as_ref().unwrap().usage, paid_usage);
    assert!(reopened
        .auxiliary_harness_admission(&owner, &fixed.operation_id)
        .unwrap()
        .unwrap()
        .harness
        .is_none());
    assert_eq!(
        reopened.tree(&owner, &session.id).unwrap().len(),
        original_nodes + 2
    );
    assert_eq!(
        reopened.session(&owner, &session.id).unwrap().title,
        session.title
    );
    assert_eq!(
        invocations.lock().unwrap().len(),
        5,
        "inspection and recovery do not replay original operations"
    );
}
