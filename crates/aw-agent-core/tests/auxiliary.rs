use aw_agent_core::*;
use std::{
    future::pending,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

struct Fixture {
    calls: Arc<AtomicUsize>,
    contexts: Arc<Mutex<Vec<InvocationContext>>>,
    tool: bool,
    oversized: bool,
}

impl Provider for Fixture {
    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        let messages = call.request().messages();
        let tools = call.request().tools();
        Box::pin(async move {
            let context = call
                .context()
                .ok_or(Error::Protocol("identity-aware call required"))?;
            assert!(
                tools.is_empty(),
                "auxiliary inference must never receive tools"
            );
            assert_eq!(messages.last().map(|m| m.role), Some(Role::User));
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.contexts.lock().unwrap().push(context.clone());
            if self.oversized {
                out.text(&"x".repeat(1024))?;
            } else {
                out.text("auxiliary answer")?;
            }
            ModelReply::from_parts(
                CompletionMeta {
                    finish_reason: "stop".into(),
                    usage: Usage {
                        input_tokens: Some(7),
                        output_tokens: Some(3),
                    },
                },
                if self.tool {
                    vec![ToolCall {
                        id: "bad".into(),
                        name: "bash".into(),
                        arguments: serde_json::json!({"command":"never"}),
                    }]
                } else {
                    Vec::new()
                },
                None,
            )
        })
    }
}

struct Journal {
    allowed: AtomicBool,
    began: AtomicBool,
    finished: Mutex<Vec<AuxiliaryResult>>,
    fail_finish: bool,
    stop_in_finish: Option<CancellationToken>,
}

impl AuxiliaryJournal for Journal {
    fn authorize<'a>(
        &'a self,
        _: &'a AuxiliaryInput,
        _: &'a InvocationIdentity,
    ) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            if self.allowed.load(Ordering::SeqCst) {
                Ok(())
            } else {
                Err(Error::Denied("auxiliary denied"))
            }
        })
    }

    fn begin<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, InvocationContext> {
        Box::pin(async move {
            assert!(!self.began.swap(true, Ordering::SeqCst));
            Ok(InvocationContext {
                purpose: InvocationPurpose::Auxiliary {
                    operation_id: "aux_fixture".into(),
                    input_sha256: input.digest()?,
                    auxiliary_kind: input.kind.label().into(),
                },
                scope: Some(InvocationScope {
                    session_id: "s_fixture".into(),
                    branch_id: "b_fixture".into(),
                }),
                turn_id: 0,
                ordinal: 1,
                identity: identity.clone(),
            })
        })
    }

    fn finish<'a>(&'a self, result: &'a AuxiliaryResult) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            if let Some(token) = &self.stop_in_finish {
                token.cancel();
                tokio::task::yield_now().await;
            }
            self.finished.lock().unwrap().push(result.clone());
            if self.fail_finish {
                Err(Error::Storage("auxiliary settlement lost"))
            } else {
                Ok(())
            }
        })
    }
}

fn setup(
    tool: bool,
    oversized: bool,
    fail_finish: bool,
) -> (
    Agent,
    Arc<AtomicUsize>,
    Arc<Mutex<Vec<InvocationContext>>>,
    Journal,
) {
    let calls = Arc::new(AtomicUsize::new(0));
    let contexts = Arc::new(Mutex::new(Vec::new()));
    let provider = Arc::new(Fixture {
        calls: calls.clone(),
        contexts: contexts.clone(),
        tool,
        oversized,
    });
    let agent = Agent::builder(provider, AgentOptions::new("my-account", "aux-model"))
        .build()
        .unwrap();
    let journal = Journal {
        allowed: AtomicBool::new(true),
        began: AtomicBool::new(false),
        finished: Mutex::new(Vec::new()),
        fail_finish,
        stop_in_finish: None,
    };
    (agent, calls, contexts, journal)
}

fn selected(agent: &Agent) -> ProviderSelection {
    agent
        .provider_accounts()
        .select(agent.actor(), "my-account", "aux-model")
        .unwrap()
}

fn input(limit: usize) -> AuxiliaryInput {
    AuxiliaryInput {
        kind: AuxiliaryKind::Side,
        messages: vec![
            Message::text(1, Role::System, "context"),
            Message::text(2, Role::User, "side question"),
        ],
        max_output_bytes: limit,
        timeout: Duration::from_secs(5),
    }
}

#[tokio::test]
async fn auxiliary_is_tool_free_journaled_and_never_enters_chat_history() {
    let (agent, calls, contexts, journal) = setup(false, false, false);
    let result = agent
        .run_auxiliary(
            &selected(&agent),
            AuxiliaryPrompt {
                kind: AuxiliaryKind::Side,
                prompt: "side question",
                max_output_bytes: 4096,
                timeout: Duration::from_secs(5),
            },
            &journal,
            pending(),
        )
        .await
        .unwrap();
    assert_eq!(result.outcome, Outcome::Completed);
    assert_eq!(result.text, "auxiliary answer");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(agent.turns().is_empty());
    assert!(matches!(
        contexts.lock().unwrap()[0].purpose,
        InvocationPurpose::Auxiliary { .. }
    ));
    assert!(journal.began.load(Ordering::SeqCst));
    assert_eq!(journal.finished.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn cancellation_before_start_is_not_a_paid_auxiliary_attempt() {
    let (agent, calls, _, journal) = setup(false, false, false);
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert!(AuxiliaryExecutor::default()
        .execute(
            &selected(&agent),
            &input(4096),
            &journal,
            cancel.cancelled()
        )
        .await
        .is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(!journal.began.load(Ordering::SeqCst));
    assert!(journal.finished.lock().unwrap().is_empty());
}

#[tokio::test]
async fn denied_auxiliary_never_starts_or_polls_provider() {
    let (agent, calls, _, journal) = setup(false, false, false);
    journal.allowed.store(false, Ordering::SeqCst);
    assert!(AuxiliaryExecutor::default()
        .execute(&selected(&agent), &input(4096), &journal, pending())
        .await
        .is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(!journal.began.load(Ordering::SeqCst));
}

#[tokio::test]
async fn proposed_tool_is_never_accepted_as_auxiliary_answer() {
    let (agent, _, _, journal) = setup(true, false, false);
    let result = AuxiliaryExecutor::default()
        .execute(&selected(&agent), &input(4096), &journal, pending())
        .await
        .unwrap();
    assert_eq!(result.outcome, Outcome::Incomplete);
    assert!(result.text.is_empty());
}

#[tokio::test]
async fn output_limit_and_settlement_failure_never_publish_success() {
    let (agent, calls, _, journal) = setup(false, true, false);
    let result = AuxiliaryExecutor::default()
        .execute(&selected(&agent), &input(16), &journal, pending())
        .await
        .unwrap();
    assert_eq!(result.outcome, Outcome::Failed);
    assert!(result.text.is_empty());
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let (agent, calls, _, journal) = setup(false, false, true);
    assert!(AuxiliaryExecutor::default()
        .execute(&selected(&agent), &input(4096), &journal, pending())
        .await
        .is_err());
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "settlement failure must not cause automatic replay"
    );
}

#[tokio::test]
async fn cancellation_during_auxiliary_finish_withholds_delivery_not_the_receipt() {
    for stop_owner in [false, true] {
        let (mut agent, calls, _, mut journal) = setup(false, false, false);
        let owner = CancellationToken::new();
        let caller = CancellationToken::new();
        agent
            .bind_execution_scope(
                ExecutionOwnershipScope::from_trusted_host("/owner", owner.clone()).unwrap(),
            )
            .unwrap();
        journal.stop_in_finish = Some(if stop_owner { owner } else { caller.clone() });
        let result = agent
            .auxiliary_executor()
            .unwrap()
            .execute(
                &selected(&agent),
                &input(4096),
                &journal,
                caller.cancelled(),
            )
            .await;
        assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
        let receipts = journal.finished.lock().unwrap();
        let [receipt] = receipts.as_slice() else {
            panic!("expected one settled auxiliary attempt")
        };
        assert_eq!(receipt.outcome, Outcome::Completed);
        assert_eq!(receipt.text, "auxiliary answer");
        assert_eq!(receipt.meta.as_ref().unwrap().usage.output_tokens, Some(3));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn synchronous_auxiliary_hook_cancellation_preserves_only_factual_usage() {
    struct CancelAt(Option<DecisionPhase>, CancellationToken, &'static str);
    impl Hook for CancelAt {
        fn name(&self) -> &str {
            self.2
        }

        fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
            Box::pin(async move {
                if matches!(event, HookEvent::Prompt { .. } if self.0.is_none())
                    || matches!(event, HookEvent::Step { phase, .. } if Some(phase) == self.0)
                {
                    assert!(
                        !self.1.is_cancelled(),
                        "cancelled chain delivered to a later Hook"
                    );
                    self.1.cancel();
                }
                Ok(HookFlow::Next(Some(event)))
            })
        }
    }
    for (phase, cancel_owner) in [
        (None, false),
        (Some(DecisionPhase::Before), true),
        (Some(DecisionPhase::Before), false),
        (Some(DecisionPhase::After), true),
        (Some(DecisionPhase::After), false),
    ] {
        let (mut agent, calls, _, journal) = setup(false, false, false);
        let owner = CancellationToken::new();
        let caller = CancellationToken::new();
        let token = if cancel_owner { &owner } else { &caller };
        agent
            .bind_execution_scope(
                ExecutionOwnershipScope::from_trusted_host("/owner", owner.clone()).unwrap(),
            )
            .unwrap();
        for name in ["first", "next"] {
            agent
                .register_host_hook(Arc::new(CancelAt(phase, token.clone(), name)))
                .unwrap();
        }
        let result = agent
            .run_auxiliary(
                &selected(&agent),
                AuxiliaryPrompt {
                    kind: AuxiliaryKind::Side,
                    prompt: "side question",
                    max_output_bytes: 4096,
                    timeout: Duration::from_secs(5),
                },
                &journal,
                caller.cancelled(),
            )
            .await;
        if phase.is_none() {
            assert!(matches!(result, Err(Error::Cancelled)));
            assert_eq!(calls.load(Ordering::SeqCst), 0);
            assert!(!journal.began.load(Ordering::SeqCst));
            assert!(journal.finished.lock().unwrap().is_empty());
            continue;
        }
        let result = result.unwrap();
        assert_eq!(result.outcome, Outcome::Cancelled);
        assert!(result.text.is_empty());
        let paid = phase == Some(DecisionPhase::After);
        assert_eq!(calls.load(Ordering::SeqCst), usize::from(paid));
        let receipts = journal.finished.lock().unwrap();
        assert_eq!(receipts.len(), 1);
        assert_eq!(
            receipts[0]
                .meta
                .as_ref()
                .and_then(|m| m.usage.output_tokens),
            paid.then_some(3)
        );
    }
}

struct SourceJournal(Arc<AtomicBool>);
impl TurnJournal for SourceJournal {
    fn begin(&self, _: TurnAdmission) -> JournalFuture<'_, AdmittedInputSource> {
        Box::pin(async { panic!("auxiliary must not begin a Turn") })
    }
    fn start_invocation(&self, _: u64, _: InvocationStart) -> JournalFuture<'_, JournalAppend> {
        panic!("unexpected Turn invocation")
    }
    fn append<'a>(&'a self, _: u64, _: JournalEntry) -> JournalFuture<'a, ()> {
        Box::pin(async { panic!("auxiliary must not append Turn history") })
    }
    fn finish<'a>(&'a self, _: TurnSettlement<'a>) -> JournalFuture<'a, ()> {
        Box::pin(async { panic!("auxiliary must not finish a Turn") })
    }
    fn acknowledge<'a>(&'a self, _: String) -> JournalFuture<'a, ()> {
        Box::pin(async { panic!("auxiliary must not acknowledge a Turn") })
    }
    fn validate_context<'a>(&'a self, _: ContextCheck<'a>) -> JournalFuture<'a, ()> {
        Box::pin(async {
            if self.0.load(Ordering::SeqCst) {
                Ok(())
            } else {
                Err(Error::Denied("source context revoked"))
            }
        })
    }
}

#[tokio::test]
async fn fixed_prompt_source_revocation_stops_disclosure_before_intent() {
    struct Revoke(&'static str, Arc<AtomicBool>);
    impl Hook for Revoke {
        fn name(&self) -> &str {
            self.0
        }
        fn on_hook<'a>(&'a self, ctx: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
            Box::pin(async move {
                assert!(matches!(event, HookEvent::Prompt { .. }));
                assert!(ctx.auxiliary_kind.is_none());
                assert!(
                    self.1.swap(false, Ordering::SeqCst),
                    "source reached another fixed Prompt"
                );
                Ok(HookFlow::Next(Some(event)))
            })
        }
    }

    let (mut agent, calls, _, journal) = setup(false, false, false);
    let allowed = Arc::new(AtomicBool::new(true));
    agent
        .load_history(
            HistoryState::default(),
            Some(Arc::new(SourceJournal(allowed.clone()))),
        )
        .unwrap();
    for name in ["revoke", "later"] {
        agent
            .register_host_hook(Arc::new(Revoke(name, allowed.clone())))
            .unwrap();
    }
    let result = agent
        .run_auxiliary(
            &selected(&agent),
            AuxiliaryPrompt {
                kind: AuxiliaryKind::Title,
                prompt: "title",
                max_output_bytes: 512,
                timeout: Duration::from_secs(5),
            },
            &journal,
            pending(),
        )
        .await;
    assert!(matches!(
        result,
        Err(Error::Denied("source context revoked"))
    ));
    assert!(!journal.began.load(Ordering::SeqCst));

    allowed.store(true, Ordering::SeqCst);
    assert!(matches!(
        agent.prompt("ordinary Turn", pending(), |_| Ok(())).await,
        Err(Error::Denied("source context revoked"))
    ));
    assert!(agent.turns().is_empty());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

struct ManagedJournal<'a>(&'a Journal);
impl AuxiliaryJournal for ManagedJournal<'_> {
    fn authorize<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, ()> {
        self.0.authorize(input, identity)
    }
    fn begin<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, InvocationContext> {
        self.0.begin(input, identity)
    }
    fn authorize_with_harness<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        identity: &'a InvocationIdentity,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> JournalFuture<'a, ()> {
        let scope = harness.expect("native auxiliary must retain its scope");
        assert_eq!(scope.binding().session_id(), "s_fixture");
        assert_eq!(scope.binding().branch_id(), "b_fixture");
        assert_eq!(scope.pin().revision, "hrev_fixture");
        self.0.authorize(input, identity)
    }
    fn begin_with_harness<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        identity: &'a InvocationIdentity,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> JournalFuture<'a, InvocationContext> {
        Box::pin(async move {
            self.authorize_with_harness(input, identity, harness)
                .await?;
            self.0.begin(input, identity).await
        })
    }
    fn finish<'a>(&'a self, result: &'a AuxiliaryResult) -> JournalFuture<'a, ()> {
        self.0.finish(result)
    }
}

struct RevokeContext {
    allowed: Arc<AtomicBool>,
    phase: DecisionPhase,
    kind: DecisionKind,
    seen: Arc<Mutex<Vec<DecisionPhase>>>,
}
impl Hook for RevokeContext {
    fn name(&self) -> &str {
        "revoke-auxiliary-context"
    }
    fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            if let HookEvent::Step {
                kind,
                phase,
                evidence,
            } = &event
            {
                assert_eq!(*kind, self.kind);
                if *phase == DecisionPhase::Before {
                    assert_eq!(evidence.len(), 64, "Before carries the original digest");
                } else {
                    assert_eq!(evidence, "auxiliary answer");
                }
                self.seen.lock().unwrap().push(*phase);
                if *phase == self.phase {
                    self.allowed.store(false, Ordering::SeqCst);
                }
            }
            Ok(HookFlow::Next(Some(event)))
        })
    }
}

#[tokio::test]
async fn native_auxiliary_requires_scoped_journal_and_retains_original_source_gates() {
    for (kind, decision) in [
        (AuxiliaryKind::Side, DecisionKind::Side),
        (AuxiliaryKind::Title, DecisionKind::Title),
    ] {
        for phase in [DecisionPhase::Before, DecisionPhase::After] {
            let (mut agent, calls, _, journal) = setup(false, false, false);
            let allowed = Arc::new(AtomicBool::new(true));
            let seen = Arc::new(Mutex::new(Vec::new()));
            agent
                .load_history(
                    HistoryState::default(),
                    Some(Arc::new(SourceJournal(allowed.clone()))),
                )
                .unwrap();
            agent
                .bind_execution_owner(
                    AgentExecutionBinding::from_trusted_host(
                        "/d:test/p:project/a:target",
                        "s_fixture",
                        "b_fixture",
                    )
                    .unwrap(),
                )
                .unwrap();
            agent
                .prepare_frozen_harness_with_hooks(
                    HarnessExecutionPin {
                        revision: "hrev_fixture".into(),
                        digest: "a".repeat(64),
                        binding_revision: 1,
                    },
                    String::new(),
                    aw_agent_kernel::envelope::Budget {
                        max_model_rounds: 1,
                        max_tool_calls: 0,
                        max_children: 0,
                        max_depth: 0,
                        max_output_bytes: 4096,
                    },
                    vec![Arc::new(RevokeContext {
                        allowed,
                        phase,
                        kind: decision,
                        seen: seen.clone(),
                    })],
                    Arc::new(()),
                )
                .unwrap()
                .install();
            let executor = agent.auxiliary_executor().unwrap();
            let selected = selected(&agent);
            let mut input = input(4096);
            input.kind = kind;
            assert!(matches!(
                executor
                    .execute(&selected, &input, &journal, pending())
                    .await,
                Err(Error::Denied(
                    "auxiliary journal does not support harness admission"
                ))
            ));
            assert!(!journal.began.load(Ordering::SeqCst));
            assert!(seen.lock().unwrap().is_empty());
            assert_eq!(calls.load(Ordering::SeqCst), 0);

            let result = executor
                .execute(&selected, &input, &ManagedJournal(&journal), pending())
                .await
                .unwrap();
            assert_eq!(result.outcome, Outcome::Failed);
            assert!(result.text.is_empty());
            assert!(result
                .error
                .as_deref()
                .unwrap()
                .contains("source context revoked"));
            assert!(journal.began.load(Ordering::SeqCst));
            assert_eq!(journal.finished.lock().unwrap().len(), 1);
            if phase == DecisionPhase::Before {
                assert_eq!(calls.load(Ordering::SeqCst), 0);
                assert!(result.meta.is_none());
                assert_eq!(*seen.lock().unwrap(), [DecisionPhase::Before]);
            } else {
                assert_eq!(calls.load(Ordering::SeqCst), 1);
                assert_eq!(result.meta.unwrap().usage.output_tokens, Some(3));
                assert_eq!(
                    *seen.lock().unwrap(),
                    [DecisionPhase::Before, DecisionPhase::After]
                );
            }
            assert!(agent.turns().is_empty());
        }
    }
}
