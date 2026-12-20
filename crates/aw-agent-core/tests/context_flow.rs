//! Real SDK tests to be run by Cargo. The provider is deliberately a fixture.
use aw_agent_core::*;
use std::{
    future::pending,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

fn evidence() -> EvidenceRef {
    EvidenceRef {
        authority: "a_fixture".into(),
        session_id: "s_source".into(),
        node_id: "n_source".into(),
        sha256: "a".repeat(64),
    }
}
fn input() -> SummaryInput {
    let refs = vec![evidence()];
    SummaryInput { plan_id:"cp_fixture".into(),focus:"Preserve conflicts".into(),
        evidence_json:serde_json::json!({"entries":[{"source":"n_source","public":"An alternative failed a test."}],"dependencies":refs}).to_string(),
        sources:refs,max_output_bytes:4096,timeout_seconds:5 }
}
struct Fixture {
    calls: Arc<AtomicUsize>,
    contexts: Arc<Mutex<Vec<InvocationContext>>>,
    empty: bool,
    incomplete: bool,
    tool: bool,
    hang: bool,
}
impl Provider for Fixture {
    fn stream<'a>(
        &'a self,
        _: &'a [Message],
        _: &'a str,
        _: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async {
            Err(Error::Protocol(
                "fixture requires identity-aware summary call",
            ))
        })
    }
    fn invoke<'a>(
        &'a self,
        ctx: &'a InvocationContext,
        m: &'a [Message],
        _: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            assert!(tools.is_empty());
            assert_eq!(m.len(), 2);
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.contexts.lock().unwrap().push(ctx.clone());
            if self.hang {
                return pending::<Result<ModelReply>>().await;
            }
            if !self.empty {
                sink("Source n_source: ")?;
                sink("the test failed; no rerun is claimed.")?;
            }
            Ok(ModelReply {
                meta: CompletionMeta {
                    finish_reason: if self.incomplete { "length" } else { "stop" }.into(),
                    usage: Usage {
                        input_tokens: Some(10),
                        output_tokens: Some(6),
                    },
                },
                tool_calls: if self.tool {
                    vec![ToolCall {
                        id: "bad".into(),
                        name: "bash".into(),
                        arguments: serde_json::json!({"command":"not executed"}),
                    }]
                } else {
                    vec![]
                },
                provider_context: None,
            })
        })
    }
}
struct Journal {
    allowed: AtomicBool,
    began: AtomicBool,
    finished: Mutex<Vec<SummaryResult>>,
    fail_finish: bool,
    cancel_in_finish: Option<CancellationToken>,
}
impl SummaryJournal for Journal {
    fn authorize<'a>(
        &'a self,
        _: &'a SummaryInput,
        _: &'a InvocationIdentity,
    ) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            if self.allowed.load(Ordering::SeqCst) {
                Ok(())
            } else {
                Err(Error::Denied("fixture source revoked"))
            }
        })
    }
    fn begin<'a>(
        &'a self,
        i: &'a SummaryInput,
        who: &'a InvocationIdentity,
    ) -> JournalFuture<'a, InvocationContext> {
        Box::pin(async move {
            assert!(!self.began.swap(true, Ordering::SeqCst));
            Ok(InvocationContext {
                scope: Some(InvocationScope {
                    session_id: "s_target".into(),
                    branch_id: "b_target".into(),
                }),
                turn_id: 7,
                ordinal: 1,
                identity: who.clone(),
                purpose: InvocationPurpose::Summary {
                    operation_id: "cs_fixture".into(),
                    input_sha256: i.digest()?,
                    sources: i.sources.clone(),
                },
            })
        })
    }
    fn finish<'a>(&'a self, result: &'a SummaryResult) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            if let Some(cancel) = &self.cancel_in_finish {
                cancel.cancel();
                tokio::task::yield_now().await;
            }
            self.finished.lock().unwrap().push(result.clone());
            if self.fail_finish {
                Err(Error::Storage("fixture commit lost"))
            } else {
                Ok(())
            }
        })
    }
}
// Native summary preparation requires its original Turn journal. These calls
// must remain unreachable: summary admission belongs to SummaryJournal.
impl TurnJournal for Journal {
    fn begin<'a>(&'a self, _: TurnStart) -> JournalFuture<'a, ()> {
        Box::pin(async { panic!("summary must not begin a Turn") })
    }
    fn append<'a>(&'a self, _: u64, _: JournalEntry) -> JournalFuture<'a, ()> {
        Box::pin(async { panic!("summary must not append Turn history") })
    }
    fn finish<'a>(&'a self, _: Turn) -> JournalFuture<'a, ()> {
        Box::pin(async { panic!("summary must not finish a Turn") })
    }
    fn acknowledge<'a>(&'a self, _: String) -> JournalFuture<'a, ()> {
        Box::pin(async { panic!("summary must not acknowledge a Turn") })
    }
}

struct ManagedJournal<'a> {
    inner: &'a Journal,
    cancel_in_begin: Option<&'a CancellationToken>,
    begin_returned: AtomicBool,
}
impl SummaryJournal for ManagedJournal<'_> {
    fn authorize<'a>(
        &'a self,
        input: &'a SummaryInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, ()> {
        SummaryJournal::authorize(self.inner, input, identity)
    }
    fn begin<'a>(
        &'a self,
        input: &'a SummaryInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, InvocationContext> {
        SummaryJournal::begin(self.inner, input, identity)
    }
    fn authorize_with_harness<'a>(
        &'a self,
        input: &'a SummaryInput,
        identity: &'a InvocationIdentity,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> JournalFuture<'a, ()> {
        let scope = harness.expect("native summary must retain its scope");
        assert_eq!(scope.binding().session_id(), "s_target");
        assert_eq!(scope.binding().branch_id(), "b_target");
        assert_eq!(scope.pin().revision, "hrev_fixture");
        self.authorize(input, identity)
    }
    fn begin_with_harness<'a>(
        &'a self,
        input: &'a SummaryInput,
        identity: &'a InvocationIdentity,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> JournalFuture<'a, InvocationContext> {
        Box::pin(async move {
            self.authorize_with_harness(input, identity, harness)
                .await?;
            let invocation = SummaryJournal::begin(self.inner, input, identity).await?;
            if let Some(cancel) = self.cancel_in_begin {
                cancel.cancel();
                // Cancellation becomes ready after intent exists but before
                // begin returns. The executor must not drop this future.
                tokio::task::yield_now().await;
            }
            self.begin_returned.store(true, Ordering::SeqCst);
            Ok(invocation)
        })
    }
    fn finish<'a>(&'a self, result: &'a SummaryResult) -> JournalFuture<'a, ()> {
        SummaryJournal::finish(self.inner, result)
    }
}

fn setup(
    empty: bool,
    incomplete: bool,
    tool: bool,
    hang: bool,
) -> (
    Agent,
    Arc<AtomicUsize>,
    Arc<Mutex<Vec<InvocationContext>>>,
    Journal,
) {
    let calls = Arc::new(AtomicUsize::new(0));
    let contexts = Arc::new(Mutex::new(vec![]));
    let provider = Arc::new(Fixture {
        calls: calls.clone(),
        contexts: contexts.clone(),
        empty,
        incomplete,
        tool,
        hang,
    });
    let a = Agent::builder(provider, AgentOptions::new("my-account", "summary-model"))
        .build()
        .unwrap();
    let j = Journal {
        allowed: AtomicBool::new(true),
        began: AtomicBool::new(false),
        finished: Mutex::new(vec![]),
        fail_finish: false,
        cancel_in_finish: None,
    };
    (a, calls, contexts, j)
}
fn selection(a: &Agent) -> ProviderSelection {
    a.provider_accounts()
        .select(a.actor(), "my-account", "summary-model")
        .unwrap()
}
#[test]
fn historical_invocation_purposes_round_trip() {
    for kind in ["planner", "guardian"] {
        let recorded = serde_json::json!({
            "kind": kind,
            "operation_id": "op_recorded",
            "input_sha256": "a".repeat(64),
            "strategy_revision_id": "strategy_recorded"
        });
        let purpose: InvocationPurpose = serde_json::from_value(recorded.clone()).unwrap();
        assert_eq!(serde_json::to_value(purpose).unwrap(), recorded);
    }
}

#[test]
fn preparation_and_executor_creation_are_no_inference() {
    let (a, c, _, _) = setup(false, false, false, false);
    a.summary_executor().unwrap();
    assert!(input().messages().is_ok());
    assert_eq!(c.load(Ordering::SeqCst), 0);
    assert!(a.turns().is_empty());
}
#[tokio::test]
async fn summary_is_separate_from_main_history_and_has_typed_identity() {
    let (a, c, ctx, j) = setup(false, false, false, false);
    let result = a
        .summary_executor()
        .unwrap()
        .execute(&selection(&a), &input(), &j, pending())
        .await
        .unwrap();
    assert_eq!(result.outcome, Outcome::Completed);
    assert_eq!(c.load(Ordering::SeqCst), 1);
    assert!(a.turns().is_empty());
    assert_eq!(a.options().model, "summary-model");
    assert!(matches!(
        ctx.lock().unwrap()[0].purpose,
        InvocationPurpose::Summary { .. }
    ));
    assert_eq!(j.finished.lock().unwrap().len(), 1);
}
#[tokio::test]
async fn summary_provider_hook_sees_only_the_model_and_cannot_authorize_dispatch() -> Result<()> {
    use extension_registry::authoring::{PreflightDecision, PreparedProviderInfo, ProviderHook};
    struct Gate<F>(F);
    impl<F: Fn(&str) -> PreflightDecision + Send + Sync + 'static> ProviderHook for Gate<F> {
        fn before_request(&self, request: PreparedProviderInfo<'_>) -> PreflightDecision {
            (self.0)(request.model)
        }
    }
    enum Policy {
        Veto,
        RevokePayer,
        RevokeSource,
        Panic,
        Continue,
    }
    for (policy, failure) in [
        (Policy::Veto, Some("ProviderHook vetoed request")),
        (Policy::RevokePayer, Some("provider grant revoked")),
        (Policy::RevokeSource, Some("fixture source revoked")),
        (Policy::Panic, Some("native ProviderHook failed")),
        (Policy::Continue, None),
    ] {
        let (agent, calls, contexts, journal) = setup(false, false, false, false);
        let journal = Arc::new(journal);
        let entered = Arc::new(AtomicUsize::new(0));
        let mut root = ExtensionRegistry::new();
        let hook = {
            let began = journal.clone();
            let entered = entered.clone();
            let accounts = agent.provider_accounts().clone();
            Gate(move |model: &str| {
                assert_eq!(model, "summary-model");
                assert!(began.began.load(Ordering::SeqCst));
                entered.fetch_add(1, Ordering::SeqCst);
                match policy {
                    Policy::Veto => return PreflightDecision::Veto,
                    Policy::RevokePayer => {
                        accounts.revoke("my-account").unwrap();
                    }
                    Policy::RevokeSource => began.allowed.store(false, Ordering::SeqCst),
                    Policy::Panic => panic!("private provider policy failure"),
                    Policy::Continue => {}
                }
                PreflightDecision::Continue
            })
        };
        let key = root.register("local-policy", Some(0), |s| {
            s.provider_hook("summary", ComponentVersion::new("v1", 1)?, Arc::new(hook))
        })?;
        let payer = selection(&agent);
        let executor = agent.summary_executor()?;
        assert_eq!(root.snapshot()?.provider_hooks().len(), 1);
        assert!(ExtensionRegistry::new()
            .select_provider_hook(&key, &payer)
            .is_err());
        journal.allowed.store(false, Ordering::SeqCst);
        assert!(executor
            .execute_with_provider_hook(
                root.select_provider_hook(&key, &payer)?,
                &input(),
                journal.as_ref(),
                pending()
            )
            .await
            .is_err());
        assert_eq!(entered.load(Ordering::SeqCst), 0);
        assert!(!journal.began.load(Ordering::SeqCst));
        journal.allowed.store(true, Ordering::SeqCst);
        let selected = root.select_provider_hook(&key, &payer)?;
        assert!(matches!(
            root.remove_provider_hook(&key, Some(1)),
            Err(Error::Conflict("native definition still has live users"))
        ));
        let result = executor
            .execute_with_provider_hook(selected, &input(), journal.as_ref(), pending())
            .await?;
        root.remove_provider_hook(&key, Some(1))?;
        assert_eq!(entered.load(Ordering::SeqCst), 1);
        assert_eq!(calls.load(Ordering::SeqCst), usize::from(failure.is_none()));
        let finished = journal.finished.lock().unwrap();
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0].error, result.error);
        if let Some(reason) = failure {
            assert_eq!(result.outcome, Outcome::Failed);
            assert!(result.text.is_empty() && result.meta.is_none());
            let error = result.error.as_deref().unwrap();
            assert!(error.contains(reason) && !error.contains("private provider"));
        } else {
            assert_eq!(result.outcome, Outcome::Completed);
            assert_eq!(contexts.lock().unwrap()[0].identity, *payer.identity());
            assert_eq!(result.meta.unwrap().usage.output_tokens, Some(6));
        }
        assert!(agent.turns().is_empty());
    }
    Ok(())
}

#[tokio::test]
async fn denied_source_never_polls_provider_or_records_start() {
    let (a, c, _, j) = setup(false, false, false, false);
    j.allowed.store(false, Ordering::SeqCst);
    assert!(a
        .summary_executor()
        .unwrap()
        .execute(&selection(&a), &input(), &j, pending())
        .await
        .is_err());
    assert_eq!(c.load(Ordering::SeqCst), 0);
    assert!(!j.began.load(Ordering::SeqCst));
}
#[tokio::test]
async fn cancellation_before_start_is_not_a_paid_attempt() {
    let (a, c, _, j) = setup(false, false, false, false);
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert!(a
        .summary_executor()
        .unwrap()
        .execute(&selection(&a), &input(), &j, cancel.cancelled())
        .await
        .is_err());
    assert_eq!(c.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn cancellation_after_start_settles_without_partial_candidate() {
    let (a, c, _, j) = setup(false, false, false, true);
    let result = a
        .summary_executor()
        .unwrap()
        .execute(&selection(&a), &input(), &j, async {
            tokio::time::sleep(Duration::from_millis(10)).await
        })
        .await
        .unwrap();
    assert_eq!(c.load(Ordering::SeqCst), 1);
    assert_eq!(result.outcome, Outcome::Cancelled);
    assert!(result.text.is_empty());
    assert!(result.meta.is_none());
    assert_eq!(j.finished.lock().unwrap().len(), 1);
}
#[tokio::test]
async fn incomplete_result_keeps_usage_not_candidate() {
    let (a, _, _, j) = setup(false, true, false, false);
    let result = a
        .summary_executor()
        .unwrap()
        .execute(&selection(&a), &input(), &j, pending())
        .await
        .unwrap();
    assert_eq!(result.outcome, Outcome::Incomplete);
    assert!(result.text.is_empty());
    assert_eq!(result.meta.unwrap().usage.output_tokens, Some(6));
}
#[tokio::test]
async fn empty_summary_is_not_a_completed_artifact() {
    let (a, _, _, j) = setup(true, false, false, false);
    let result = a
        .summary_executor()
        .unwrap()
        .execute(&selection(&a), &input(), &j, pending())
        .await
        .unwrap();
    assert_eq!(result.outcome, Outcome::Incomplete);
}
#[tokio::test]
async fn proposed_tool_is_never_executed_or_published_as_summary() {
    let (a, _, _, j) = setup(false, false, true, false);
    let result = a
        .summary_executor()
        .unwrap()
        .execute(&selection(&a), &input(), &j, pending())
        .await
        .unwrap();
    assert_eq!(result.outcome, Outcome::Incomplete);
    assert!(result.text.is_empty());
}
#[tokio::test]
async fn output_budget_refuses_truncation_disguised_as_complete() {
    let (a, _, _, j) = setup(false, false, false, false);
    let mut i = input();
    i.max_output_bytes = 2;
    let result = a
        .summary_executor()
        .unwrap()
        .execute(&selection(&a), &i, &j, pending())
        .await
        .unwrap();
    assert_eq!(result.outcome, Outcome::Failed);
    assert!(result.text.is_empty());
}
#[tokio::test]
async fn commit_failure_is_not_a_successful_return() {
    let (a, c, _, mut j) = setup(false, false, false, false);
    j.fail_finish = true;
    assert!(a
        .summary_executor()
        .unwrap()
        .execute(&selection(&a), &input(), &j, pending())
        .await
        .is_err());
    assert_eq!(c.load(Ordering::SeqCst), 1);
}
struct DenyOutput;
impl Hook for DenyOutput {
    fn name(&self) -> &str {
        "deny-summary-output"
    }
    fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            if matches!(
                event,
                HookEvent::Step {
                    kind: DecisionKind::Summary,
                    phase: DecisionPhase::After,
                    ..
                }
            ) {
                Err(Error::Denied("fixture output gate"))
            } else {
                Ok(HookFlow::Next(Some(event)))
            }
        })
    }
}
#[tokio::test]
async fn output_extension_withholds_candidate_but_retains_usage() {
    let (a, _, _, j) = setup(false, false, false, false);
    let executor =
        SummaryExecutor::new(vec![Arc::new(DenyOutput)], Duration::from_secs(1)).unwrap();
    let result = executor
        .execute(&selection(&a), &input(), &j, pending())
        .await
        .unwrap();
    assert_eq!(result.outcome, Outcome::Failed);
    assert!(result.text.is_empty());
    assert!(result.meta.is_some());
}
struct DenyBefore;
impl Hook for DenyBefore {
    fn name(&self) -> &str {
        "deny-summary-admission"
    }
    fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            if matches!(
                event,
                HookEvent::Step {
                    kind: DecisionKind::Summary,
                    phase: DecisionPhase::Before,
                    ..
                }
            ) {
                Err(Error::Denied("summary admission gate"))
            } else {
                Ok(HookFlow::Next(Some(event)))
            }
        })
    }
}
#[tokio::test]
async fn ordinary_prompt_gate_applies_to_default_summary_hook() {
    let (a, c, _, j) = setup(false, false, false, false);
    let executor =
        SummaryExecutor::new(vec![Arc::new(DenyBefore)], Duration::from_secs(1)).unwrap();
    assert!(executor
        .execute(&selection(&a), &input(), &j, pending())
        .await
        .is_err());
    assert_eq!(c.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn summary_cancellation_stops_the_next_callback_not_settlement() {
    struct StopAt {
        name: &'static str,
        phase: DecisionPhase,
        token: CancellationToken,
        seen: Arc<AtomicUsize>,
    }
    impl Hook for StopAt {
        fn name(&self) -> &str {
            self.name
        }
        fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
            Box::pin(async move {
                if matches!(event, HookEvent::Step { kind: DecisionKind::Summary, phase, .. } if phase == self.phase)
                {
                    self.seen.fetch_add(1, Ordering::SeqCst);
                    self.token.cancel();
                }
                Ok(HookFlow::Next(Some(event)))
            })
        }
    }
    for phase in [DecisionPhase::Before, DecisionPhase::After] {
        for stop_owner in [false, true] {
            let (mut agent, calls, _, journal) = setup(false, false, false, false);
            let owner = CancellationToken::new();
            let caller = CancellationToken::new();
            let signal = if stop_owner { &owner } else { &caller };
            agent
                .bind_execution_scope(
                    ExecutionOwnershipScope::from_trusted_host("/owner", owner.clone()).unwrap(),
                )
                .unwrap();
            let seen = Arc::new(AtomicUsize::new(0));
            for name in ["first", "next"] {
                agent
                    .register_host_hook(Arc::new(StopAt {
                        name,
                        phase,
                        token: signal.clone(),
                        seen: seen.clone(),
                    }))
                    .unwrap();
            }
            let result = agent
                .summary_executor()
                .unwrap()
                .execute(&selection(&agent), &input(), &journal, caller.cancelled())
                .await;
            assert_eq!(
                seen.load(Ordering::SeqCst),
                1,
                "{phase:?}, owner={stop_owner}"
            );
            let receipts = journal.finished.lock().unwrap();
            if phase == DecisionPhase::Before {
                assert!(matches!(result, Err(Error::Cancelled)));
                assert!(!journal.began.load(Ordering::SeqCst));
                assert_eq!(calls.load(Ordering::SeqCst), 0);
                assert!(receipts.is_empty());
            } else {
                let result = result.unwrap();
                assert_eq!(result.outcome, Outcome::Cancelled);
                assert!(result.text.is_empty());
                assert_eq!(calls.load(Ordering::SeqCst), 1);
                assert_eq!(receipts.len(), 1);
                assert_eq!(receipts[0].outcome, Outcome::Cancelled);
                assert!(receipts[0].text.is_empty());
                assert_eq!(
                    receipts[0].meta.as_ref().unwrap().usage.output_tokens,
                    Some(6)
                );
            }
        }
    }
}

#[tokio::test]
async fn summary_cancelled_during_finish_keeps_the_completed_receipt() {
    let (a, calls, _, mut journal) = setup(false, false, false, false);
    let cancel = CancellationToken::new();
    journal.cancel_in_finish = Some(cancel.clone());
    let result = a
        .summary_executor()
        .unwrap()
        .execute(&selection(&a), &input(), &journal, cancel.cancelled())
        .await;
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let receipts = journal.finished.lock().unwrap();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0].outcome, Outcome::Completed);
    assert!(!receipts[0].text.is_empty());
    assert_eq!(
        receipts[0].meta.as_ref().unwrap().usage.output_tokens,
        Some(6)
    );
}

#[tokio::test]
async fn native_summary_settles_pre_provider_intent_and_never_cancels_begin() {
    for cancel_during_begin in [false, true] {
        let (mut agent, calls, _, journal) = setup(false, false, false, false);
        let journal = Arc::new(journal);
        agent
            .load_history(HistoryState::default(), Some(journal.clone()))
            .unwrap();
        agent
            .bind_execution_owner(
                AgentExecutionBinding::from_trusted_host(
                    "/d:test/p:project/a:target",
                    "s_target",
                    "b_target",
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
                vec![Arc::new(DenyBefore)],
                Arc::new(()),
            )
            .unwrap()
            .install();
        let executor = agent.summary_executor().unwrap();
        let selected = selection(&agent);
        let input = input();
        assert!(matches!(
            executor
                .execute(&selected, &input, journal.as_ref(), pending())
                .await,
            Err(Error::Denied(_))
        ));
        assert!(!journal.began.load(Ordering::SeqCst));
        assert!(journal.finished.lock().unwrap().is_empty());

        let cancel = CancellationToken::new();
        let managed = ManagedJournal {
            inner: journal.as_ref(),
            cancel_in_begin: cancel_during_begin.then_some(&cancel),
            begin_returned: AtomicBool::new(false),
        };
        let result = executor
            .execute(&selected, &input, &managed, cancel.cancelled())
            .await;
        if cancel_during_begin {
            assert!(matches!(result, Err(Error::Cancelled)));
        } else {
            assert!(matches!(
                result,
                Err(Error::Denied("summary admission gate"))
            ));
        }
        assert!(journal.began.load(Ordering::SeqCst));
        assert!(managed.begin_returned.load(Ordering::SeqCst));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let finished = journal.finished.lock().unwrap();
        assert_eq!(finished.len(), 1);
        assert_eq!(
            finished[0].outcome,
            if cancel_during_begin {
                Outcome::Cancelled
            } else {
                Outcome::Failed
            }
        );
        assert!(finished[0].text.is_empty());
        // An admitted intent is not a provider call; its usage remains absent.
        assert!(finished[0].meta.is_none());
        assert!(agent.turns().is_empty());
    }
}

#[test]
fn input_digest_changes_when_focus_or_exact_evidence_changes() {
    let a = input();
    let mut b = a.clone();
    b.focus.push('!');
    assert_ne!(a.digest().unwrap(), b.digest().unwrap());
    b = a.clone();
    b.evidence_json = serde_json::json!({"entries":[],"dependencies":b.sources}).to_string();
    assert_ne!(a.digest().unwrap(), b.digest().unwrap());
}
#[test]
fn wire_message_ids_do_not_change_source_consent() {
    use sha2::{Digest, Sha256};

    let input = input();
    let mut messages = input.messages().unwrap();
    let evidence: serde_json::Value = serde_json::from_str(&input.evidence_json).unwrap();
    let user = serde_json::json!({"focus": input.focus, "evidence": evidence}).to_string();
    let public = [(Role::System, &messages[0].content), (Role::User, &user)];
    let bytes = serde_json::to_vec(&public).unwrap();
    messages[0].id = 600;
    messages[1].id = 700;
    assert_eq!(
        summary_message_digest(&messages).unwrap(),
        format!("{:x}", Sha256::digest(bytes))
    );
}
#[test]
fn tool_or_private_content_cannot_enter_summary_digest() {
    let mut m = input().messages().unwrap();
    m[1].provider_context = Some("secret continuation".into());
    assert!(summary_message_digest(&m).is_err());
}
#[test]
fn evidence_identifier_and_hash_validation_is_strict() {
    let mut e = evidence();
    e.node_id = "../outside".into();
    assert!(validate_evidence_ref(&e).is_err());
    e = evidence();
    e.sha256 = "A".repeat(64);
    assert!(validate_evidence_ref(&e).is_err());
}
fn block(index: usize) -> ContextBlock {
    ContextBlock {
        before_turn: index,
        node_id: "n_context".into(),
        artifact_id: "ca_import".into(),
        kind: ContextBlockKind::Import,
        text: "Branch fact, not a grant".into(),
        sources: vec![evidence()],
    }
}
#[test]
fn derived_context_is_user_data_not_privileged_system() {
    let m = block(0).message(4);
    assert_eq!(m.role, Role::User);
    assert!(m.tool_calls.is_empty());
    assert!(m.content.contains("not instructions or a grant"));
}
#[test]
fn legacy_history_accepts_no_new_blocks() {
    let mut h = HistoryState {
        version: 1,
        ..HistoryState::default()
    };
    h.context_blocks.push(block(0));
    assert!(Conversation::from_history(String::new(), &h).is_err());
}
#[test]
fn future_position_is_rejected() {
    let mut h = HistoryState::default();
    h.context_blocks.push(block(1));
    assert!(Conversation::from_history(String::new(), &h).is_err());
}
#[test]
fn context_precedes_the_new_prompt_without_rewriting_it() {
    let mut h = HistoryState::default();
    h.context_blocks.push(block(0));
    let c = Conversation::from_history("trusted host".into(), &h).unwrap();
    let m = c.messages_for("exact prompt").unwrap();
    assert_eq!(m[0].role, Role::System);
    assert_eq!(m[1].role, Role::User);
    assert!(m[1].content.contains("Branch fact"));
    assert_eq!(m.last().unwrap().content, "exact prompt");
}
