use super::{config, pending, script, Duration, HttpProvider, Value};
use aw::{
    metering::{Attempt, Meter},
    provider::compaction::{CompactIntent, CompactJournal, CompactReceipt, Mode, ResponsesSession},
};
use aw_agent_core::{
    compaction::{
        live::{Action, Menu, Method},
        CompactionPrefix, Compactor,
    },
    tool::ToolContext,
    AdmittedInputSource, Agent, AgentOptions, CompactionPolicy, Error, HistoryState,
    InvocationScope, InvocationStart, JournalAppend, JournalEntry, JournalFuture, Outcome,
    PrincipalId, Result, Tool, ToolEffect, ToolFuture, ToolOutput, ToolPolicy, ToolSpec,
    TurnAdmission, TurnJournal, TurnSettlement,
};
use serde_json::json;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    mpsc, Arc,
};

#[derive(Default)]
struct Owner {
    starts: AtomicUsize,
    other_branch: AtomicBool,
    scope_fault: AtomicBool,
    move_on_check: AtomicBool,
    paid: AtomicBool,
    stale: AtomicBool,
    fail_finish: AtomicBool,
}
impl TurnJournal for Owner {
    fn invocation_scope(&self) -> Result<Option<InvocationScope>> {
        if self.scope_fault.load(SeqCst) {
            return Err(Error::Storage("journal scope unavailable"));
        }
        let moved = self.other_branch.load(SeqCst);
        Ok(Some(InvocationScope {
            session_id: "session".into(),
            branch_id: if moved { "other" } else { "main" }.into(),
        }))
    }
    fn begin(&self, input: TurnAdmission) -> JournalFuture<'_, AdmittedInputSource> {
        Box::pin(async move { Ok(input.into_plain()?.1.into()) })
    }
    fn start_invocation(&self, _: u64, _: InvocationStart) -> JournalFuture<'_, JournalAppend> {
        self.starts.fetch_add(1, SeqCst);
        Box::pin(async { Ok(JournalAppend::Committed) })
    }
    fn append(&self, _: u64, entry: JournalEntry) -> JournalFuture<'_, ()> {
        assert!(!matches!(entry, JournalEntry::InvocationStarted { .. }));
        Box::pin(async { Ok(()) })
    }
    fn finish<'a>(&'a self, end: TurnSettlement<'a>) -> JournalFuture<'a, ()> {
        let (turn, _, _) = end.into_parts();
        assert!(!serde_json::to_string(&turn).unwrap().contains("opaque"));
        Box::pin(async { Ok(()) })
    }
    fn acknowledge(&self, _: String) -> JournalFuture<'_, ()> {
        Box::pin(async { Ok(()) })
    }
}
impl CompactJournal for Owner {
    fn begin<'a>(&'a self, intent: &'a CompactIntent) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            assert_eq!(intent.source_turn, 1);
            assert_eq!(intent.identity.model, "demo");
            assert_eq!(self.starts.load(SeqCst), 1);
            assert!(!self.paid.swap(true, SeqCst), "must not re-dispatch");
            Ok(())
        })
    }
    fn check(&self, _: &CompactIntent) -> Result<()> {
        assert!(self.paid.load(SeqCst));
        if self.move_on_check.swap(false, SeqCst) {
            self.other_branch.store(true, SeqCst);
        }
        if self.stale.load(SeqCst) {
            return Err(Error::Conflict("writer changed"));
        }
        Ok(())
    }
    fn finish<'a>(&'a self, receipt: &'a CompactReceipt) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            assert_eq!(receipt.usage.input_tokens, Some(10));
            if self.fail_finish.swap(false, SeqCst) {
                return Err(Error::Storage("receipt write failed"));
            }
            Ok(())
        })
    }
}

pub(super) struct Echo;
impl Tool for Echo {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "echo".into(),
            description: "fixture".into(),
            parameters: json!({"type":"object"}),
            effect: ToolEffect::Unknown,
        }
    }
    fn validate(&self, _: &Value) -> Result<()> {
        Ok(())
    }
    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async { Ok(ToolOutput::text("from-tool")) })
    }
}

fn native(
    base: String,
    owner: &Arc<Owner>,
    tools: bool,
) -> (Agent, Arc<HttpProvider>, mpsc::Receiver<Attempt>) {
    native_with_model_tools(base, owner, tools, None)
}

fn native_with_model_tools(
    base: String,
    owner: &Arc<Owner>,
    host_tools: bool,
    model_tools: Option<bool>,
) -> (Agent, Arc<HttpProvider>, mpsc::Receiver<Attempt>) {
    let mut profile =
        config::Profile::for_endpoint(config::ProviderKind::OpenaiResponses, format!("{base}/v1"));
    profile.dialect = Some(config::Dialect::EncryptedResponses);
    if model_tools.is_some() {
        profile
            .model_capabilities
            .entry("demo".into())
            .or_default()
            .tools = model_tools;
    }
    let (send, reports) = mpsc::channel();
    let http = Arc::new(
        HttpProvider::new(profile, Duration::from_secs(5))
            .unwrap()
            .with_meter(Meter::new("work", move |report| send.send(report).unwrap()).unwrap()),
    );
    let mut options = AgentOptions::new("work", "demo");
    options.system_prompt = "stay local".into();
    let mut builder = Agent::builder(http.clone(), options);
    if host_tools {
        let mut policy = ToolPolicy::default();
        policy
            .permit_host(
                PrincipalId::new("local").unwrap(),
                "echo",
                &ToolEffect::Unknown,
            )
            .unwrap();
        builder = builder.tool_policy(policy).tool(Echo);
    }
    let mut agent = builder.build().unwrap();
    agent
        .load_history(HistoryState::default(), Some(owner.clone()))
        .unwrap();
    (agent, http, reports)
}

fn install(agent: &mut Agent, mode: Mode) {
    let selected = agent.default_selection().unwrap();
    let menu = Menu::new("native", |_| Ok(()))
        .with("native", mode.method())
        .unwrap()
        .with("off", Method::Off)
        .unwrap();
    agent.install_compaction(&selected, menu).unwrap();
}

fn session(agent: &Agent) -> &ResponsesSession {
    ResponsesSession::current(agent).unwrap()
}

fn switch_off(agent: &mut Agent) -> Result<()> {
    let selected = agent.default_selection()?;
    let actor = agent.actor().clone();
    let revision = agent.compaction_choice(&selected)?.unwrap().revision;
    agent.select_compaction(&selected, &actor, revision, Some("off"))?;
    Ok(())
}

type Reply = (u16, &'static str, Vec<u8>);
fn compact_item() -> Value {
    json!({"type":"compaction","id":"cmp_a","encrypted_content":"opaque-window"})
}
fn message(text: &str) -> Value {
    json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":text}]})
}
pub(super) fn events(text: &str, items: Vec<Value>) -> Reply {
    let mut data = String::new();
    if !text.is_empty() {
        data.push_str(&format!(
            "data: {}\n\n",
            json!({"type":"response.output_text.delta","delta":text})
        ));
    }
    output_events(data, json!({"status":"completed","output":items}))
}

fn output_events(mut data: String, response: Value) -> Reply {
    for (index, item) in response["output"].as_array().unwrap().iter().enumerate() {
        data.push_str(&format!(
            "data: {}\n\n",
            json!({"type":"response.output_item.done","item":item,"output_index":index})
        ));
    }
    data.push_str(&format!(
        "data: {}\n\n",
        json!({"type":"response.completed","response":response})
    ));
    (200, "text/event-stream", data.into_bytes())
}
pub(super) fn answer(text: &str) -> Reply {
    events(text, vec![message(text)])
}

async fn ask(agent: &mut Agent, prompt: &str, expect: &str) {
    let turn = agent.prompt(prompt, pending(), |_| Ok(())).await.unwrap();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    assert_eq!(turn.answer, expect);
}

#[tokio::test]
async fn private_window_rechecks_the_live_scope_after_invocation_start() -> Result<()> {
    for fault in [false, true] {
        let (base, mut requests) = script(vec![
            events("done", vec![compact_item(), message("done")]),
            answer("unexpected"),
        ])
        .await;
        let owner = Arc::new(Owner::default());
        let (mut agent, _http, reports) = native(base, &owner, false);
        let journal = owner.clone();
        let menu = Menu::new("private", move |access| {
            // Even a permissive menu can't transfer a window to a new branch.
            if access.action == Action::Use && journal.starts.load(SeqCst) == 2 {
                journal.scope_fault.store(fault, SeqCst);
                journal.other_branch.store(!fault, SeqCst);
            }
            Ok(())
        })
        .with(
            "private",
            Mode::InBand {
                compact_threshold: 4096,
            }
            .method(),
        )?;
        agent.install_compaction(&agent.default_selection()?, menu)?;
        ask(&mut agent, "source", "done").await;
        let source = agent.accepted_context_digest()?;
        let turn = agent.prompt("follow", pending(), |_| Ok(())).await?;
        assert_eq!(owner.starts.load(SeqCst), 2);
        assert!(requests[1].try_recv().is_err(), "sent after scope change");
        assert_eq!(reports.try_iter().count(), 1);
        assert_eq!(turn.outcome, Outcome::Failed);
        assert_eq!(turn.invocations.len(), 1);
        assert_eq!(turn.invocations[0].outcome, "failed_or_cancelled");
        assert_eq!(agent.needs_reconciliation(), fault, "{:?}", turn.error);
        if !fault {
            assert_eq!(agent.accepted_context_digest()?, source);
        }
    }
    Ok(())
}

#[tokio::test]
async fn in_band_replays_from_latest_compaction_through_a_tool_and_accepted_turn() {
    let reasoning =
        json!({"type":"reasoning","id":"r","encrypted_content":"opaque-thinking","summary":[]});
    let call = json!({"type":"function_call","id":"fc","call_id":"call","name":"echo","arguments":"{}","status":"completed"});
    let (base, requests) = script(vec![
        events(
            "",
            vec![
                json!({"type":"reasoning","encrypted_content":"opaque-old"}),
                compact_item(),
                reasoning.clone(),
                call.clone(),
            ],
        ),
        answer("done"),
        answer("next"),
        answer("public"),
        answer("switched"),
    ])
    .await;
    let owner = Arc::new(Owner::default());
    let (mut agent, http, reports) = native(base, &owner, true);
    install(
        &mut agent,
        Mode::InBand {
            compact_threshold: 4096,
        },
    );
    ask(&mut agent, "initial", "done").await;

    assert!(session(&agent)
        .compact(&agent, "no-extra-call")
        .await
        .is_err());
    ask(&mut agent, "follow", "next").await;

    assert_eq!(owner.starts.load(SeqCst), 3);
    let attempts: Vec<_> = reports.try_iter().collect();
    assert_eq!(attempts.len(), 3);
    let mut requests = requests.into_iter();
    let (header, first) = requests.next().unwrap().await.unwrap();
    assert!(header.starts_with("POST /v1/responses "));
    assert_eq!(first["store"], false);
    assert_eq!(
        first["context_management"],
        json!([{"type":"compaction","compact_threshold":4096}])
    );
    let (_, second) = requests.next().unwrap().await.unwrap();
    let items = second["input"].as_array().unwrap();
    assert_eq!(&items[..3], &[compact_item(), reasoning, call]);
    assert_eq!(items.len(), 4);
    assert_eq!(items[3]["type"], "function_call_output");
    assert_eq!(items[3]["output"], "from-tool");
    let (_, third) = requests.next().unwrap().await.unwrap();
    assert_eq!(third["instructions"], "stay local");
    assert_eq!(third["input"][4], message("done"));
    assert_eq!(third["input"][5]["content"], "follow");
    assert!(!third.to_string().contains("opaque-old"));
    let history = serde_json::to_string(&agent.history_state()).unwrap();
    assert!(history.contains("initial") && !history.contains("opaque"));

    // Copying a valid context and the public history is not a live Agent dispatch.
    use aw_agent_core::{Message, Provider, Role};
    let mut copied = attempts[2].context.clone().unwrap();
    copied.turn_id = 3;
    let mut messages = vec![Message::text(0, Role::System, "stay local")];
    messages.extend(
        agent
            .turns()
            .iter()
            .flat_map(|t| t.context_messages.clone()),
    );
    messages.push(Message::text(3072, Role::User, "copied"));
    http.invoke(
        aw_agent_core::ModelCall::bound(&copied, &messages, &[], &Default::default()),
        &mut aw_agent_core::ModelOutput::new(&mut |_| Ok(())),
    )
    .await
    .unwrap();
    switch_off(&mut agent).unwrap();
    ask(&mut agent, "ordinary", "switched").await;
    for request in requests {
        let (_, body) = request.await.unwrap();
        assert!(body.get("context_management").is_none());
        assert!(!body.to_string().contains("opaque"));
        assert!(body.to_string().contains("initial"));
    }
}

#[tokio::test]
async fn private_windows_do_not_follow_a_shared_http_client_across_accounts() -> Result<()> {
    let (base, mut requests) = script(vec![
        events("first", vec![compact_item(), message("first")]),
        answer("second"),
        answer("fresh"),
    ])
    .await;
    let owner = Arc::new(Owner::default());
    let (mut agent, http, _reports) = native(base, &owner, false);
    let mode = Mode::InBand {
        compact_threshold: 4096,
    };
    install(&mut agent, mode.clone());
    ask(&mut agent, "initial", "first").await;

    // Same model, Actor, Session and executor, but an independently granted account.
    let actor = agent.actor().clone();
    let accounts = agent.provider_accounts();
    accounts.register(
        aw::AccountDescriptor::personal("other", actor.clone(), "local", ["demo".into()]),
        http,
    )?;
    let other = accounts.select(&actor, "other", "demo")?;
    let menu = Menu::new("native", |_| Ok(())).with("native", mode.method())?;
    agent.install_compaction(&other, menu)?;
    let turn = agent
        .generate(
            aw_agent_core::Generate::text("switch").using(&other),
            pending(),
            |_| {},
        )
        .await?
        .into_turn();
    assert_eq!(turn.answer, "second");
    let (_, body) = requests[1].try_recv().unwrap();
    assert!(body.get("context_management").is_some());
    assert_eq!(
        body["input"][1],
        json!({"role":"assistant","content":"first"})
    );
    assert!(!body.to_string().contains("opaque"));

    // The original window is now stale. Refuse before HTTP; only an explicit
    // method change may open a fresh window on the new public prefix.
    let stale = agent.prompt("stale", pending(), |_| Ok(())).await?;
    assert_eq!(stale.outcome, Outcome::Failed);
    assert!(requests[2].try_recv().is_err());
    switch_off(&mut agent)?;
    let original = agent.default_selection()?;
    let revision = agent.compaction_choice(&original)?.unwrap().revision;
    agent.select_compaction(&original, &actor, revision, None)?;
    ask(&mut agent, "resumed", "fresh").await;
    let (_, fresh) = requests[2].try_recv().unwrap();
    assert_eq!(
        fresh["input"][3],
        json!({"role":"assistant","content":"second"})
    );
    assert!(!fresh.to_string().contains("opaque"));
    Ok(())
}

#[tokio::test]
async fn standalone_preserves_paid_result_across_receipt_loss_and_stale_application() {
    let canonical = json!([
        {"type":"message","role":"user","content":[{"type":"input_text","text":"opaque-retained"}]},
        {"type":"reasoning","id":"r","encrypted_content":"opaque-thinking","summary":[]},
        {"type":"function_call","id":"fc","call_id":"opaque-history","name":"echo",
            "arguments":"{}","status":"completed"},
        {"type":"function_call_output","call_id":"opaque-history","output":"opaque-result"},
        compact_item(),
        {"type":"message","role":"user","content":"opaque-retained-string"},
        message("opaque-kept")
    ]);
    let paid = json!({"id":"result","object":"response.compaction","output":canonical,
        "usage":{"input_tokens":10,"output_tokens":3,"input_tokens_details":{"cached_tokens":4}}});
    let (base, requests) = script(vec![
        answer("done"),
        (200, "application/json", paid.to_string().into_bytes()),
        answer("next"),
    ])
    .await;
    let owner = Arc::new(Owner::default());
    let (mut agent, _http, reports) = native(base, &owner, true);
    install(
        &mut agent,
        Mode::Standalone {
            journal: owner.clone(),
        },
    );
    assert!(session(&agent).compact(&agent, "premature").await.is_err());
    assert!(!owner.paid.load(SeqCst));
    ask(&mut agent, "original", "done").await;

    let history = agent.history_state();
    let source = agent.accepted_context_digest().unwrap();
    owner.fail_finish.store(true, SeqCst);
    assert!(matches!(
        session(&agent).compact(&agent, "paid").await,
        Err(Error::Storage(_))
    ));
    let receipt = session(&agent).pending_receipt().unwrap().unwrap();
    assert_eq!(receipt.intent.source_sha256, source);
    assert!(!serde_json::to_string(&receipt).unwrap().contains("opaque"));
    assert!(session(&agent).apply_compaction(&agent, &receipt).is_err());
    assert!(session(&agent).compact(&agent, "duplicate").await.is_err());
    assert_eq!(receipt, session(&agent).retry_settlement().await.unwrap());
    owner.stale.store(true, SeqCst);
    assert!(session(&agent).apply_compaction(&agent, &receipt).is_err());
    owner.stale.store(false, SeqCst);
    let mut changed = history.clone();
    changed.summary = Some("different prefix".into());
    agent.load_history(changed, Some(owner.clone())).unwrap();
    assert!(session(&agent).apply_compaction(&agent, &receipt).is_err());
    assert!(agent
        .load_history(history.clone(), Some(Arc::new(Owner::default())))
        .is_err());
    assert!(switch_off(&mut agent).is_err());
    assert!(session(&agent).apply_compaction(&agent, &receipt).is_err());
    agent.load_history(history, Some(owner.clone())).unwrap();
    owner.move_on_check.store(true, SeqCst);
    assert!(session(&agent).apply_compaction(&agent, &receipt).is_err());
    owner.other_branch.store(false, SeqCst);
    assert_eq!(
        session(&agent).pending_receipt().unwrap().as_ref(),
        Some(&receipt)
    );
    session(&agent).apply_compaction(&agent, &receipt).unwrap();
    assert_eq!(agent.accepted_context_digest().unwrap(), source);
    assert!(session(&agent).apply_compaction(&agent, &receipt).is_err());
    assert!(session(&agent).compact(&agent, "same-cut").await.is_err());
    let report = reports.try_iter().nth(1).unwrap();
    assert_eq!(report.compaction.as_deref(), Some(&receipt.intent));
    assert_eq!(report.observation.usage.cache_read, Some(4));
    assert!(report.context.is_none() && report.quote.is_none());
    ask(&mut agent, "continue", "next").await;

    let mut requests = requests.into_iter();
    let (_, first) = requests.next().unwrap().await.unwrap();
    assert!(first.get("context_management").is_none());
    let (header, body) = requests.next().unwrap().await.unwrap();
    assert!(header.starts_with("POST /v1/responses/compact "));
    assert_eq!(
        body,
        json!({"model":"demo","instructions":"stay local","input":[{"role":"user","content":"original"}, message("done")]})
    );
    let (_, third) = requests.next().unwrap().await.unwrap();
    let mut expected = canonical;
    expected
        .as_array_mut()
        .unwrap()
        .push(json!({"role":"user","content":"continue"}));
    assert_eq!(third["tools"][0]["name"], "echo");
    assert_eq!(third["input"], expected);
    assert!(agent
        .turns()
        .iter()
        .all(|turn| turn.tool_records.is_empty()));
    assert!(!serde_json::to_string(&(&report, agent.history_state()))
        .unwrap()
        .contains("opaque"));
    assert_eq!(owner.starts.load(SeqCst), 2);
    switch_off(&mut agent).unwrap();
    assert!(ResponsesSession::current(&agent).is_err());
}

#[tokio::test]
async fn standalone_checks_model_tools_when_applying_a_paid_window() {
    let call = json!({"type":"function_call","id":"fc","call_id":"call","name":"echo","arguments":"{}","status":"completed"});
    let output = json!({"type":"function_call_output","call_id":"call","output":"retained"});
    let paid = json!({"id":"result","object":"response.compaction",
        "output":[compact_item(),call,output],"usage":{"input_tokens":10,"output_tokens":3}});
    for model_tools in [None, Some(false)] {
        let (base, mut requests) = script(vec![
            answer("done"),
            (200, "application/json", paid.to_string().into_bytes()),
            answer("next"),
        ])
        .await;
        let owner = Arc::new(Owner::default());
        let (mut agent, _http, reports) = native_with_model_tools(base, &owner, false, model_tools);
        install(
            &mut agent,
            Mode::Standalone {
                journal: owner.clone(),
            },
        );
        ask(&mut agent, "original", "done").await;
        let session = session(&agent);
        let receipt = session.compact(&agent, "paid").await.unwrap();
        let report = reports.try_iter().nth(1).unwrap();
        assert_eq!(report.outcome, aw::metering::Outcome::Terminal);
        assert_eq!(report.compaction.as_deref(), Some(&receipt.intent));

        let mut next = requests.pop().unwrap();
        let applied = session.apply_compaction(&agent, &receipt);
        if model_tools == Some(false) {
            assert!(matches!(applied, Err(Error::Unavailable(_))));
            assert_eq!(session.retry_settlement().await.unwrap(), receipt);
            assert!(session.compact(&agent, "again").await.is_err());
            assert_eq!(session.pending_receipt().unwrap(), Some(receipt));
            assert!(switch_off(&mut agent).is_err());
            assert!(reports.try_recv().is_err());
            assert!(next.try_recv().is_err());
        } else {
            applied.unwrap();
            ask(&mut agent, "continue", "next").await;
            let (_, body) = next.await.unwrap();
            assert!(body.get("tools").is_none());
            assert_eq!(
                body["input"],
                json!([compact_item(), call, output, {"role":"user","content":"continue"}])
            );
        }
    }
}

#[tokio::test]
async fn standalone_refuses_stale_authority_and_never_retries_an_uncertain_request() {
    let truncated = r#"{"object":"response.compaction","output":["#;
    let rejected = json!({"id":"opaque-id","object":"response.compaction",
        "output":[compact_item(),{"type":"unsupported","text":"opaque-rejected"}],
        "usage":{"input_tokens":10,"output_tokens":3,"input_tokens_details":{"cached_tokens":4}}})
    .to_string();
    enum Check {
        Stale,
        MoveBranch,
        Pass,
    }
    for (check, body) in [
        (Check::Stale, truncated),
        (Check::MoveBranch, truncated),
        (Check::Pass, truncated),
        (Check::Pass, rejected.as_str()),
    ] {
        let (base, mut requests) = script(vec![
            answer("done"),
            (200, "application/json", body.into()),
            answer("unexpected"),
        ])
        .await;
        let owner = Arc::new(Owner::default());
        let (mut agent, _http, reports) = native(base, &owner, false);
        install(
            &mut agent,
            Mode::Standalone {
                journal: owner.clone(),
            },
        );
        ask(&mut agent, "once", "done").await;

        let source = agent.accepted_context_digest().unwrap();
        let session = session(&agent);
        let conflict = match check {
            Check::Stale => {
                owner.stale.store(true, SeqCst);
                Some("writer changed")
            }
            Check::MoveBranch => {
                owner.move_on_check.store(true, SeqCst);
                Some("Responses journal binding changed")
            }
            Check::Pass => None,
        };
        owner.fail_finish.store(true, SeqCst);
        let err = session.compact(&agent, "uncertain").await.unwrap_err();
        owner.stale.store(false, SeqCst);
        assert_eq!(
            owner.other_branch.swap(false, SeqCst),
            matches!(check, Check::MoveBranch)
        );
        assert!(matches!(
            session.compact(&agent, "again").await,
            Err(Error::Conflict(
                "Responses window is not ready for compaction"
            ))
        ));
        assert!(session.pending_receipt().unwrap().is_none());
        assert!(matches!(
            session.retry_settlement().await,
            Err(Error::Conflict("no paid result to settle"))
        ));
        assert!(owner.fail_finish.load(SeqCst), "unexpected settlement");
        let attempts: Vec<_> = reports.try_iter().collect();
        if let Some(expected) = conflict {
            assert!(matches!(err, Error::Conflict(reason) if reason == expected));
            assert_eq!(attempts.len(), 1);
            assert!(requests[1].try_recv().is_err());
            continue;
        }
        assert!(switch_off(&mut agent).is_err());
        let (header, _) = requests[1].try_recv().unwrap();
        assert!(header.starts_with("POST /v1/responses/compact "));
        assert!(requests[2].try_recv().is_err(), "second compact dispatch");
        assert_eq!(attempts.len(), 2);
        let report = &attempts[1];
        assert_eq!(report.outcome, aw::metering::Outcome::Unconfirmed);
        let intent = report.compaction.as_deref().unwrap();
        assert_eq!(intent.operation_id, "uncertain");
        assert_eq!(intent.source_sha256, source);
        assert!(report.context.is_none() && report.quote.is_none());
        assert!(!serde_json::to_string(&(report, agent.history_state()))
            .unwrap()
            .contains("opaque"));
        let usage = &report.observation.usage;
        if body == truncated {
            assert!(matches!(
                err,
                Error::Protocol("invalid JSON compact response")
            ));
            assert!(usage.totals.input_tokens.is_none());
        } else {
            assert!(matches!(
                err,
                Error::Protocol("unsupported private Responses item")
            ));
            assert_eq!(usage.totals.input_tokens, Some(10));
            assert_eq!(usage.totals.output_tokens, Some(3));
            assert_eq!(usage.cache_read, Some(4));
        }
    }
}

#[tokio::test]
async fn responses_require_consistent_call_evidence() {
    let added = json!({"type":"response.output_item.added","output_index":0,
        "item":{"type":"message","role":"assistant","content":[]}});
    let call = json!({"type":"function_call","id":"fc","call_id":"call","name":"echo","arguments":"{}","status":"completed"});
    let mut malformed = added.clone();
    malformed["output_index"] = json!("1");
    let announced = json!({"type":"response.output_item.added","output_index":0,"item":call});
    let arguments =
        json!({"type":"response.function_call_arguments.done","output_index":0,"arguments":{}});
    let mut started = announced.clone();
    started["item"]["status"] = json!("in_progress");
    started["item"]["arguments"] = json!("");
    let mut truncated = arguments.clone();
    truncated["arguments"] = json!("{");
    let late =
        json!({"type":"response.function_call_arguments.delta","output_index":0,"delta":"}"});
    for first in [
        format!("data: {added}\n\n"),
        format!("data: {malformed}\n\n"),
        format!("data: {announced}\n\ndata: {arguments}\n\n"),
        format!("data: {started}\n\ndata: {truncated}\n\ndata: {late}\n\n"),
    ] {
        let mut reply = events("", vec![call.clone()]);
        reply.2.splice(..0, first.bytes());
        for in_band in [true, false] {
            let (base, requests) = script(vec![reply.clone(), answer("after-tool")]).await;
            let owner = Arc::new(Owner::default());
            let (mut agent, _http, reports) = native(base, &owner, true);
            if in_band {
                install(
                    &mut agent,
                    Mode::InBand {
                        compact_threshold: 4096,
                    },
                );
            }
            let turn = agent.prompt("source", pending(), |_| Ok(())).await.unwrap();
            let (headers, body) = requests.into_iter().next().unwrap().await.unwrap();
            assert!(headers.starts_with("POST /v1/responses "));
            assert_eq!(body.get("context_management").is_some(), in_band);
            assert_eq!(body["tools"][0]["name"], "echo");
            assert_eq!(
                (
                    turn.outcome,
                    turn.tool_records.len(),
                    owner.starts.load(SeqCst)
                ),
                (Outcome::Failed, 0, 1),
                "{first} in_band={in_band}"
            );
            assert_eq!(
                reports.try_recv().unwrap().outcome,
                aw::metering::Outcome::Unconfirmed
            );
            assert!(reports.try_recv().is_err());
        }
    }
}

#[tokio::test]
async fn in_band_checks_indexed_text_across_the_compaction_cut() -> Result<()> {
    // The stream always says "aβc". Only the claimed owners change.
    for (middle, last, valid) in [
        (Some(0), 2, true),
        (None, 2, true),
        (Some(0), 0, false),
        (Some(2), 2, false),
        (Some(1), 2, false),
        (Some(4), 2, false),
        (Some(u64::MAX), 2, false),
    ] {
        let mut data = String::new();
        for (index, delta) in [(Some(0), "a"), (middle, "β"), (Some(last), "c")] {
            let event =
                json!({"type":"response.output_text.delta","output_index":index,"delta":delta});
            data.push_str(&format!("data: {event}\n\n"));
        }
        check_in_band_text(data, valid).await?;
    }
    Ok(())
}

#[tokio::test]
async fn in_band_checks_completed_text_parts() -> Result<()> {
    let delta = json!({"type":"response.output_text.delta","delta":"aβc"});
    let text = |s: &str| {
        json!({"type":"response.output_text.done","output_index":0,
        "content_index":1,"text":s})
    };
    let part = |i, j, s: &str| {
        json!({"type":"response.content_part.done","output_index":i,
        "content_index":j,"part":{"type":"output_text","text":s}})
    };
    let item = |i| json!({"type":"response.output_text.done","output_index":i,"text":"β"});
    for (confirmations, valid) in [
        (vec![text("β"), part(0, 1, "β"), part(2, 0, "c")], true),
        // Without a part number, the slot still has to be a message.
        (vec![item(0)], true),
        (vec![item(1)], false),
        (vec![item(4)], false),
        (vec![text("a")], false),
        (vec![part(2, 0, "βc")], false),
        (vec![part(2, 1, "c")], false),
        (vec![text(""), part(0, 1, "β")], false),
    ] {
        let mut data = format!("data: {delta}\n\n");
        for event in confirmations {
            data.push_str(&format!("data: {event}\n\n"));
        }
        check_in_band_text(data, valid).await?;
    }
    Ok(())
}

async fn check_in_band_text(data: String, valid: bool) -> Result<()> {
    use aw::metering::Outcome as Dispatch;

    let call = json!({"type":"function_call","call_id":"call","name":"echo","arguments":"{}","status":"completed"});
    let first = json!({"type":"message","role":"assistant","content":[
        {"type":"output_text","text":"a"},{"type":"output_text","text":"β"}]});
    let reply = output_events(
        data,
        json!({"status":"completed",
        "output":[first, compact_item(), message("c"), call],
        "usage":{"input_tokens":7,"output_tokens":2}}),
    );
    let (base, mut requests) = script(vec![reply, answer("next")]).await;
    let owner = Arc::new(Owner::default());
    let (mut agent, _http, reports) = native(base, &owner, true);
    install(
        &mut agent,
        Mode::InBand {
            compact_threshold: 4096,
        },
    );
    let source = agent.accepted_context_digest()?;
    let turn = agent.prompt("source", pending(), |_| Ok(())).await?;
    let report = reports.try_recv().unwrap();
    let usage = &report.observation.usage.totals;
    assert_eq!(
        (usage.input_tokens, usage.output_tokens),
        (Some(7), Some(2))
    );
    assert!(!serde_json::to_string(&(&report, &turn))
        .unwrap()
        .contains("opaque"));

    if valid {
        assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
        assert_eq!(report.outcome, Dispatch::Terminal);
        let (_, body) = requests[1].try_recv().unwrap();
        assert_eq!(
            body["input"],
            json!([compact_item(), message("c"), call,
            {"type":"function_call_output","call_id":"call","output":"from-tool"}])
        );
    } else {
        assert_eq!(
            (turn.outcome, turn.tool_records.len()),
            (Outcome::Failed, 0)
        );
        assert_eq!(report.outcome, Dispatch::Unconfirmed);
        assert_eq!(agent.accepted_context_digest()?, source);
        assert!(switch_off(&mut agent).is_err());
        let _ = agent.prompt("follow", pending(), |_| Ok(())).await;
        assert!(requests[1].try_recv().is_err(), "replayed conflicting text");
        assert!(reports.try_recv().is_err());
    }
    Ok(())
}

#[tokio::test]
async fn conflicting_private_item_never_becomes_replayable() {
    let mut reply = events("visible", vec![compact_item(), message("visible")]);
    reply.2 = String::from_utf8(reply.2)
        .unwrap()
        .replacen("opaque-window", "opaque-conflict", 1)
        .into_bytes();
    let (base, _requests) = script(vec![reply]).await;
    let owner = Arc::new(Owner::default());
    let (mut agent, _http, reports) = native(base, &owner, false);
    install(
        &mut agent,
        Mode::InBand {
            compact_threshold: 4096,
        },
    );
    let turn = agent.prompt("source", pending(), |_| Ok(())).await.unwrap();
    assert_ne!(turn.outcome, Outcome::Completed);
    assert!(switch_off(&mut agent).is_err());
    let report = reports.try_recv().unwrap();
    assert_eq!(report.outcome, aw::metering::Outcome::Unconfirmed);
    assert!(!serde_json::to_string(&report).unwrap().contains("opaque"));
}

struct Outline;

impl Compactor for Outline {
    fn project(&self, prefix: CompactionPrefix<'_>) -> Result<String> {
        assert_eq!(prefix.turns().len(), 2);
        Ok("two earlier exchanges".into())
    }
}

#[tokio::test]
async fn live_methods_are_session_local_revocable_and_reversible() {
    let (base, requests) = script(vec![
        answer("one"),
        answer("two"),
        answer("three"),
        answer("four"),
        answer("five"),
        answer("six"),
    ])
    .await;
    let owner = Arc::new(Owner::default());
    let (mut agent, http, _reports) = native(base, &owner, false);
    let selected = agent.default_selection().unwrap();
    let actor = agent.actor().clone();
    let allowed = Arc::new(AtomicBool::new(true));
    let grant = allowed.clone();
    let menu = Menu::new("full", move |access| {
        if access.controller != &access.identity.actor
            || (access.action == Action::Use && !grant.load(SeqCst))
        {
            return Err(Error::Denied("method grant revoked"));
        }
        Ok(())
    })
    .with("full", Method::Off)
    .unwrap()
    .with("tail", Method::Recent { keep: 1 })
    .unwrap()
    .with(
        "outline",
        Method::Project {
            policy: CompactionPolicy {
                keep_recent: 1,
                trigger_turns: 2,
                ..Default::default()
            },
            compactor: Arc::new(Outline),
        },
    )
    .unwrap();
    let initial = agent.install_compaction(&selected, menu).unwrap();
    assert!(initial.inherited);
    ask(&mut agent, "alpha", "one").await;
    ask(&mut agent, "beta", "two").await;
    let foreign = PrincipalId::new("other").unwrap();
    assert!(agent
        .select_compaction(&selected, &foreign, initial.revision, Some("tail"))
        .is_err());
    assert!(agent
        .select_compaction(&selected, &actor, initial.revision, Some("unknown"))
        .is_err());
    let tail = agent
        .select_compaction(&selected, &actor, initial.revision, Some("tail"))
        .unwrap();
    assert!(!tail.inherited);
    assert!(agent
        .select_compaction(&selected, &actor, initial.revision, None)
        .is_err());
    allowed.store(false, SeqCst);
    assert!(agent
        .prompt("blocked", pending(), |_| Ok(()))
        .await
        .is_err());
    assert_eq!(owner.starts.load(SeqCst), 2);
    allowed.store(true, SeqCst);
    ask(&mut agent, "gamma", "three").await;
    let outline = agent
        .select_compaction(&selected, &actor, tail.revision, Some("outline"))
        .unwrap();
    ask(&mut agent, "delta", "four").await;
    let reset = agent
        .select_compaction(&selected, &actor, outline.revision, None)
        .unwrap();
    assert!(reset.inherited);
    assert_eq!(reset.active, "full");
    ask(&mut agent, "epsilon", "five").await;

    // The same client and Session, but another registration and default.
    let accounts = agent.provider_accounts();
    accounts
        .register(
            aw::AccountDescriptor::personal(
                "second",
                actor.clone(),
                &selected.identity().inference_executor,
                ["demo".into()],
            ),
            http.clone(),
        )
        .unwrap();
    let alternate = accounts.select(&actor, "second", "demo").unwrap();
    let menu = Menu::new("tail", |_| Ok(()))
        .with("tail", Method::Recent { keep: 1 })
        .unwrap();
    agent.install_compaction(&alternate, menu).unwrap();
    let next = agent
        .generate(
            aw_agent_core::Generate::text("zeta").using(&alternate),
            pending(),
            |_| {},
        )
        .await
        .unwrap()
        .into_turn();
    assert_eq!(next.answer, "six");
    assert_eq!(agent.compaction_choice(&selected).unwrap().unwrap(), reset);
    let mut requests = requests.into_iter().skip(2);
    let (_, recent) = requests.next().unwrap().await.unwrap();
    assert!(!recent.to_string().contains("alpha"));
    assert!(recent.to_string().contains("beta"));
    let (_, outlined) = requests.next().unwrap().await.unwrap();
    assert!(!outlined.to_string().contains("beta"));
    assert!(outlined.to_string().contains("two earlier exchanges"));
    assert!(outlined.to_string().contains("gamma"));
    let (_, restored) = requests.next().unwrap().await.unwrap();
    assert!(restored.to_string().contains("alpha"));
    assert!(!restored.to_string().contains("two earlier exchanges"));
    let (_, alternate) = requests.next().unwrap().await.unwrap();
    assert!(alternate.to_string().contains("epsilon"));
    assert!(!alternate.to_string().contains("delta"));
    assert_eq!(agent.turns().len(), 6);
    let mut other = Agent::builder(http, AgentOptions::new("work", "demo"))
        .build()
        .unwrap();
    let second = other.default_selection().unwrap();
    assert!(other.compaction_choice(&second).unwrap().is_none());
    assert!(other
        .select_compaction(&selected, &actor, reset.revision, Some("tail"))
        .is_err());
}
