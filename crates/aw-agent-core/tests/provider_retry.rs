//! R10 actual hosted Agent retry receipt tests. BeforeDispatch is a
//! trusted adapter proof: Transport/Timeout/HTTP/stream fragments cannot
//! enable automatic hidden replay, and tool effects are never retried.
use aw_agent_core::{
    journal::{
        AdmittedInputSource, InvocationStart, JournalAppend, JournalEntry, JournalFuture,
        TurnAdmission, TurnJournal, TurnSettlement,
    },
    provider::{target::ModelFacts, ModelFuture},
    Agent, AgentEvent, AgentOptions, Error, ModelCall, ModelIntent, ModelOutput, ModelReply,
    Outcome, Provider, RequestSupport, Result, Tool, ToolContext, ToolDeclarationEvidence,
    ToolEffect, ToolFuture, ToolSpec, TurnOptions, Usage,
};
use serde_json::Value;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};
#[derive(Default)]
struct ProviderFixture {
    attempts: Arc<AtomicUsize>,
    metadata_reads: AtomicUsize,
    revoke_on_support: Mutex<Option<aw_agent_core::ProviderAccounts>>,
    predispatch: usize,
    partial: bool,
    ambiguous: bool,
    generation: Option<u32>,
}
impl Provider for ProviderFixture {
    fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
        let _ = intent.options().generation::<u32>()?;
        if let Some(pool) = self.revoke_on_support.lock().unwrap().take() {
            pool.revoke("p").unwrap();
        }
        Ok(RequestSupport::text(true))
    }

    fn recorded_inference(&self, _: &str) -> Result<Option<ModelFacts>> {
        self.metadata_reads.fetch_add(1, Ordering::SeqCst);
        Err(Error::Unavailable("missing model metadata"))
    }

    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        call.require_admission()
            .expect("Agent dispatch requires admission");
        let tools = call.request().tools();
        let options = call.request().options();
        assert!(tools.is_empty(), "tool preflight must precede dispatch");
        assert_eq!(
            options.generation::<u32>().unwrap().copied(),
            self.generation
        );
        Box::pin(async move {
            let index = self.attempts.fetch_add(1, Ordering::SeqCst);
            if self.partial {
                out.text("partial")?;
            }
            if self.ambiguous {
                return Err(Error::Transport("request may have been dispatched"));
            }
            if index < self.predispatch {
                return Err(Error::BeforeDispatch("no bytes dispatched"));
            }
            out.text("complete")?;
            Ok(ModelReply::answer(Usage::default()))
        })
    }
}
#[derive(Default)]
struct Journal(Arc<Mutex<Vec<String>>>, bool);
impl aw_agent_core::RequestJournal for Journal {
    fn start_planned_invocation<'a>(
        &'a self,
        plan: aw_agent_core::InvocationPlan<'a>,
    ) -> JournalFuture<'a, JournalAppend> {
        Box::pin(async move {
            let ctx = plan.context();
            let request = plan.request();
            assert_eq!(plan.start().ordinal(), ctx.ordinal);
            assert_eq!(plan.start().identity(), &ctx.identity);
            assert_eq!(request.model(), "m");
            assert_eq!(
                plan.start().tool_declarations(),
                Some(ToolDeclarationEvidence::from_specs(request.tools())?)
            );
            assert!(plan.remaining_bytes() > 0);
            assert!(
                ModelCall::bound(ctx, request.messages(), request.tools(), request.options())
                    .require_admission()
                    .is_err()
            );
            let prompt = &request.messages().last().unwrap().content;
            self.0
                .lock()
                .unwrap()
                .push(format!("plan:{}:{prompt}", ctx.ordinal));
            let _start = plan.into_start();
            if prompt == "lost" {
                return Err(Error::Storage("admission ACK lost"));
            }
            Ok(JournalAppend::Committed)
        })
    }
}
impl TurnJournal for Journal {
    fn invocation_scope(&self) -> Result<Option<aw_agent_core::InvocationScope>> {
        Ok(self.1.then(|| aw_agent_core::InvocationScope {
            session_id: "session".into(),
            branch_id: "branch".into(),
        }))
    }
    fn owner_incarnation(&self) -> Option<&str> {
        self.1.then_some("writer")
    }

    fn begin(&self, input: TurnAdmission) -> JournalFuture<'_, AdmittedInputSource> {
        Box::pin(async move {
            let (_, source) = input.into_plain()?;
            self.0.lock().unwrap().push("turn".into());
            Ok(source.into())
        })
    }
    fn start_invocation(&self, _: u64, start: InvocationStart) -> JournalFuture<'_, JournalAppend> {
        Box::pin(async move {
            let ordinal = start.ordinal();
            assert_eq!(start.is_opening_retry(), ordinal > 1);
            assert_eq!(
                start.tool_declarations(),
                Some(ToolDeclarationEvidence::from_specs(&[]).unwrap())
            );
            self.0.lock().unwrap().push(format!("start:{ordinal}"));
            Ok(JournalAppend::Committed)
        })
    }
    fn append<'a>(&'a self, _: u64, entry: JournalEntry) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            let value = match entry {
                JournalEntry::InvocationStarted { .. } => unreachable!("typed start required"),
                JournalEntry::InvocationFinished { record } => {
                    assert_eq!(
                        record.tool_declarations,
                        Some(ToolDeclarationEvidence::from_specs(&[]).unwrap())
                    );
                    format!("finish:{}:{}", record.ordinal, record.outcome)
                }
                JournalEntry::Assistant { .. } => "assistant".into(),
                JournalEntry::ToolStarted { .. }
                | JournalEntry::ToolFinished { .. }
                | JournalEntry::ToolDenied { .. }
                | JournalEntry::ToolRevised { .. } => {
                    panic!("provider retry must never invent a tool side effect")
                }
                JournalEntry::AuthoritySegmentStarted { .. }
                | JournalEntry::ModelInvocationAdmitted { .. } => {
                    panic!("plain provider retry must not invent Actor authority admissions")
                }
            };
            self.0.lock().unwrap().push(value);
            Ok(())
        })
    }
    fn finish<'a>(&'a self, _: TurnSettlement<'a>) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            self.0.lock().unwrap().push("finished".into());
            Ok(())
        })
    }
    fn acknowledge<'a>(&'a self, _: String) -> JournalFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
}
fn agent(
    predispatch: usize,
    partial: bool,
    ambiguous: bool,
    retries: u8,
) -> (Agent, Arc<AtomicUsize>, Arc<Mutex<Vec<String>>>) {
    let count = Arc::new(AtomicUsize::new(0));
    let audit = Arc::new(Mutex::new(Vec::new()));
    let provider = Arc::new(ProviderFixture {
        attempts: count.clone(),
        predispatch,
        partial,
        ambiguous,
        ..Default::default()
    });
    let mut options = AgentOptions::new("p", "m");
    options.retry = aw_agent_core::PreDispatchRetryPolicy::new(retries).unwrap();
    let mut host = Agent::builder().model(provider, options).build().unwrap();
    host.load_history(
        aw_agent_core::HistoryState::default(),
        Some(Arc::new(Journal(audit.clone(), false))),
    )
    .unwrap();
    (host, count, audit)
}
#[tokio::test]
async fn planned_attempts_are_opt_in_and_uncertain_admission_never_dispatches() -> Result<()> {
    use aw_agent_core::HistoryState;
    assert!(ModelCall::direct("m", &[], &[])
        .require_admission()
        .is_err());
    for prompt in ["hello", "lost"] {
        let (mut host, count, audit) = agent(1, false, false, 1);
        let journal = Arc::new(Journal(audit.clone(), true));
        host.load_history_with_requests(HistoryState::default(), journal.clone())?;
        assert!(host
            .load_history_with_requests(HistoryState::default(), Arc::new(Journal::default()))
            .is_err());
        let turn = host.prompt(prompt).await?.into_record();
        let log = audit.lock().unwrap().clone();
        assert_eq!(log[1], format!("plan:1:{prompt}"));
        assert!(!log.iter().any(|s| s.starts_with("start:")));
        if prompt == "lost" {
            assert_eq!(turn.outcome, Outcome::Failed);
            assert!(host.needs_reconciliation());
            assert_eq!(count.load(Ordering::SeqCst), 0);
        } else {
            assert_eq!(turn.outcome, Outcome::Completed);
            assert!(log.iter().any(|s| s == "plan:2:hello"));
            assert_eq!(count.load(Ordering::SeqCst), 2);
            host.load_history(HistoryState::default(), Some(journal))?;
            host.prompt("plain").await?.into_record();
            assert!(audit.lock().unwrap().iter().any(|s| s == "start:1"));
        }
    }
    Ok(())
}

#[tokio::test]
async fn generation_override_is_not_accepted_by_a_journal() {
    let request = TurnOptions::default().with_generation(42u32);
    let (mut durable, count, audit) = agent(0, false, false, 0);
    use aw_agent_core::{ContentType, Generate, OutputSpec};
    let mixed = Generate::text("no").output(OutputSpec::allow([ContentType::Image]));
    for submission in [request.generate("no"), mixed] {
        assert!(durable
            .generate(submission)
            .on_event(|_| panic!("no event before admission"))
            .await
            .is_err());
    }
    assert!(audit.lock().unwrap().is_empty());
    assert_eq!(count.load(Ordering::SeqCst), 0);
}

struct Status;
impl Tool for Status {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "status".into(),
            description: "Read current status".into(),
            parameters: serde_json::json!({"type": "object"}),
            effect: ToolEffect::Read,
        }
    }
    fn validate(&self, _: &Value) -> Result<()> {
        unreachable!()
    }
    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        unreachable!()
    }
}

#[test]
fn revocation_in_protocol_check_stops_before_model_metadata() -> Result<()> {
    let provider = Arc::new(ProviderFixture::default());
    let live = Agent::builder()
        .model(provider.clone(), AgentOptions::new("p", "m"))
        .build()?;
    let selected = live.default_selection()?;
    assert!(matches!(
        selected.supports_tools(),
        Err(Error::Unavailable("missing model metadata"))
    ));
    assert_eq!(provider.metadata_reads.load(Ordering::SeqCst), 1);

    *provider.revoke_on_support.lock().unwrap() = Some(live.provider_accounts());
    assert!(matches!(
        selected.supports_tools(),
        Err(Error::Denied("provider grant revoked"))
    ));
    assert_eq!(provider.metadata_reads.load(Ordering::SeqCst), 1);
    Ok(())
}

#[tokio::test]
async fn generation_override_retries_without_metadata_until_tools_are_visible() -> Result<()> {
    let request = TurnOptions::default().with_generation(42u32);
    let provider = Arc::new(ProviderFixture {
        predispatch: 1,
        generation: Some(42),
        ..Default::default()
    });
    let mut options = AgentOptions::new("p", "m");
    options.retry = aw_agent_core::PreDispatchRetryPolicy::new(1)?;
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let prepare = seen.clone();
    let handlers = aw_agent_core::Hooks::new().before(
        aw_agent_core::hooks::model::prepare(),
        move |cx, attempt| {
            prepare
                .lock()
                .unwrap()
                .push((cx.turn_id(), attempt.ordinal));
            Ok(cx.next())
        },
    );
    let mut live = Agent::builder()
        .model(provider.clone(), options)
        .hooks(handlers)?
        .build()?;
    let turn = live
        .generate(request.generate("hello"))
        .await?
        .into_record();
    assert_eq!(turn.outcome, Outcome::Completed);
    assert_eq!(provider.attempts.load(Ordering::SeqCst), 2);
    assert_eq!(provider.metadata_reads.load(Ordering::SeqCst), 0);

    assert_eq!(&*seen.lock().unwrap(), &[(1, 1), (1, 2)]);
    live.register_host_tool(Arc::new(Status))?;
    assert_eq!(live.tool_specs().len(), 1);
    let result = live
        .generate(request.generate("status"))
        .on_event(|event| {
            assert!(!matches!(event, AgentEvent::Started { .. }));
            Ok(())
        })
        .await;
    assert!(matches!(
        result,
        Err(Error::Unavailable("missing model metadata"))
    ));
    assert_eq!(provider.attempts.load(Ordering::SeqCst), 2);
    Ok(())
}

#[tokio::test]
async fn user_opted_pre_dispatch_attempts_are_individually_journaled_and_bound() {
    let (mut host, count, history) = agent(2, false, false, 2);
    let turn = host.prompt("hello").await.unwrap().into_record();
    assert_eq!(turn.outcome, Outcome::Completed);
    assert_eq!(turn.answer, "complete");
    assert_eq!(count.load(Ordering::SeqCst), 3);
    assert_eq!(turn.invocations.len(), 3);
    let empty = ToolDeclarationEvidence::from_specs(&[]).unwrap();
    assert!(turn
        .invocations
        .iter()
        .all(|record| record.tool_declarations == Some(empty)));
    let mut legacy = turn.invocations[0].clone();
    legacy.tool_declarations = None;
    let legacy_bytes = serde_json::to_string(&legacy).unwrap();
    assert!(!legacy_bytes.contains("tool_declarations"));
    let restored: aw_agent_core::InvocationRecord = serde_json::from_str(&legacy_bytes).unwrap();
    assert!(restored.tool_declarations.is_none());
    assert_eq!(serde_json::to_string(&restored).unwrap(), legacy_bytes);
    let start = JournalEntry::InvocationStarted {
        ordinal: legacy.ordinal,
        identity: legacy.identity.clone(),
        tool_declarations: None,
    };
    let expected = format!(
        "{{\"type\":\"invocation_started\",\"ordinal\":{},\"identity\":{}}}",
        legacy.ordinal,
        serde_json::to_string(&legacy.identity).unwrap(),
    );
    assert_eq!(serde_json::to_string(&start).unwrap(), expected);
    let restored: JournalEntry = serde_json::from_str(&expected).unwrap();
    assert_eq!(serde_json::to_string(&restored).unwrap(), expected);
    let mut bad_history = host.history_state();
    bad_history.turns[0].invocations[0]
        .tool_declarations
        .as_mut()
        .unwrap()
        .version = 2;
    assert!(host.load_history(bad_history, None).is_err());
    assert_eq!(
        turn.invocations
            .iter()
            .map(|r| r.ordinal)
            .collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert_eq!(
        turn.invocations
            .iter()
            .map(|r| r.outcome.as_str())
            .collect::<Vec<_>>(),
        vec!["not_dispatched", "not_dispatched", "response_received"]
    );
    assert_eq!(
        *history.lock().unwrap(),
        vec![
            "turn",
            "start:1",
            "finish:1:not_dispatched",
            "start:2",
            "finish:2:not_dispatched",
            "start:3",
            "finish:3:response_received",
            "assistant",
            "finished",
        ]
    );
}
#[tokio::test]
async fn cancelling_backoff_never_starts_the_next_attempt() -> Result<()> {
    let (mut host, count, history) = agent(2, false, false, 2);
    host.set_pre_dispatch_policy(aw_agent_core::PreDispatchRetryPolicy {
        pre_dispatch_retries: 2,
        initial_delay_ms: 60_000,
    })?;
    let cancel = aw_agent_core::CancellationToken::new();
    let run = host
        .prompt("hello")
        .cancel_when(cancel.cancelled())
        .on_output(|event| {
            if matches!(event, AgentEvent::InvocationFinished { .. }) {
                cancel.cancel();
            }
            Ok(())
        })
        .into_future();
    let turn = tokio::time::timeout(std::time::Duration::from_secs(2), run)
        .await
        .expect("long backoff must be interruptible")?
        .into_record();
    assert_eq!(turn.outcome, Outcome::Cancelled);
    assert_eq!(count.load(Ordering::SeqCst), 1);
    assert_eq!(
        *history.lock().unwrap(),
        ["turn", "start:1", "finish:1:not_dispatched", "finished"]
    );
    Ok(())
}

#[tokio::test]
async fn default_retry_off_and_after_exhaustion_are_not_silent() {
    let (mut host, count, _) = agent(2, false, false, 0);
    let turn = host.prompt("x").await.unwrap().into_record();
    assert_eq!(turn.outcome, Outcome::Failed);
    assert_eq!(count.load(Ordering::SeqCst), 1);
    assert_eq!(turn.invocations.len(), 1);
    let (mut host, count, _) = agent(3, false, false, 1);
    let turn = host.prompt("x").await.unwrap().into_record();
    assert_eq!(turn.outcome, Outcome::Failed);
    assert_eq!(count.load(Ordering::SeqCst), 2);
    assert_eq!(turn.invocations.len(), 2);
}
#[tokio::test]
async fn streaming_fragments_and_ambiguous_transport_never_auto_retry() {
    for (partial, ambiguous) in [(true, false), (false, true), (true, true)] {
        let (mut host, count, _) = agent(4, partial, ambiguous, 2);
        let turn = host.prompt("x").await.unwrap().into_record();
        assert_eq!(turn.outcome, Outcome::Failed);
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert_eq!(turn.invocations.len(), 1);
        if partial && !ambiguous {
            assert_eq!(turn.invocations[0].outcome, "stream_rejected");
            assert!(!turn
                .error
                .as_deref()
                .unwrap()
                .contains("no bytes dispatched"));
        }
    }
}
use std::future::IntoFuture;
