//! R9 actual hosted parallel-read wave tests. Never infer concurrency from
//! source inspection: barriers prove simultaneous dispatch, bounded count,
//! deterministic journal/continuation order and absence of detached effects.
use aw_agent_core::*;
use aw_agent_kernel::turn::Event;
use serde_json::{json, Value};
use std::{
    future::pending,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tokio::sync::Barrier;

#[derive(Default)]
struct Proof {
    log: Mutex<Vec<String>>,
    active: AtomicUsize,
    max_active: AtomicUsize,
    effects: AtomicUsize,
    writes: AtomicUsize,
    finished: AtomicUsize,
    denied: AtomicBool,
    harness_revoked: AtomicBool,
    model_parallel: AtomicBool,
    refuse_post_tool_once: AtomicBool,
    provider_calls: AtomicUsize,
    spec_calls: AtomicUsize,
    availability_calls: AtomicUsize,
    validation_calls: AtomicUsize,
    tool_hooks: AtomicUsize,
    declared_tools: Mutex<Vec<Vec<ToolSpec>>>,
    invocation_evidence: Mutex<Vec<(u64, bool, u32, ToolDeclarationEvidence)>>,
    proposed_tools: Mutex<Option<Vec<String>>>,
}
impl Proof {
    fn emit(&self, value: impl Into<String>) {
        self.log.lock().unwrap().push(value.into());
    }
    fn entries(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
    fn assert_declarations(&self, turn: &TurnRecord) {
        let actual = self.declared_tools.lock().unwrap();
        let expected = actual
            .iter()
            .map(|specs| ToolDeclarationEvidence::from_specs(specs).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(turn.invocations.len(), expected.len());
        for (record, evidence) in turn.invocations.iter().zip(&expected) {
            assert_eq!(record.tool_declarations, Some(*evidence));
        }
        let journal = self.invocation_evidence.lock().unwrap();
        for started in [true, false] {
            let retained = journal
                .iter()
                .filter(|(id, is_start, _, _)| *id == turn.id && *is_start == started)
                .map(|(_, _, ordinal, evidence)| (*ordinal, *evidence))
                .collect::<Vec<_>>();
            assert_eq!(
                retained,
                turn.invocations
                    .iter()
                    .zip(&expected)
                    .map(|(record, evidence)| (record.ordinal, *evidence))
                    .collect::<Vec<_>>()
            );
        }
    }
    fn tool_callbacks(&self) -> [usize; 4] {
        [
            self.spec_calls.load(Ordering::SeqCst),
            self.availability_calls.load(Ordering::SeqCst),
            self.validation_calls.load(Ordering::SeqCst),
            self.effects.load(Ordering::SeqCst),
        ]
    }
    fn entered_read(&self) {
        let count = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_active.fetch_max(count, Ordering::SeqCst);
    }
}
struct ActiveRead(Arc<Proof>);
impl Drop for ActiveRead {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Clone)]
enum Behavior {
    Immediate,
    Capture(
        tokio::sync::mpsc::UnboundedSender<ToolContext>,
        Option<Arc<Barrier>>,
    ),
    Barrier(Arc<Barrier>, Duration),
    SwitchableBarrier(Arc<AtomicBool>, Arc<Barrier>),
    Hang,
    Fail,
    ErrorOutput,
    BigOutput(usize),
    RevokeDuringRead(Arc<Barrier>),
}
#[derive(Clone)]
struct FixtureTool {
    name: String,
    effect: ToolEffect,
    behavior: Behavior,
    proof: Arc<Proof>,
}
impl Tool for FixtureTool {
    fn spec(&self) -> ToolSpec {
        self.proof.spec_calls.fetch_add(1, Ordering::SeqCst);
        ToolSpec {
            name: self.name.clone(),
            description: "R9 bounded wave test tool".into(),
            parameters: json!({"type":"object","properties":{"parallel":{"type":"boolean"}},"additionalProperties":false}),
            effect: self.effect.clone(),
        }
    }
    fn is_available(&self) -> bool {
        self.proof.availability_calls.fetch_add(1, Ordering::SeqCst);
        !self.proof.denied.load(Ordering::SeqCst)
    }
    fn validate(&self, arguments: &Value) -> Result<()> {
        self.proof.validation_calls.fetch_add(1, Ordering::SeqCst);
        if arguments.as_object().is_some_and(|map| {
            map.is_empty() || (map.len() == 1 && map.get("parallel").is_some_and(Value::is_boolean))
        }) {
            Ok(())
        } else {
            Err(Error::Denied("unexpected arguments"))
        }
    }
    fn can_run_parallel(&self, first: &Value, second: &Value) -> bool {
        // The real trusted shell adapter performs conservative write-scope
        // overlap checks here. This fixture has no filesystem scopes, so the
        // explicit test contract is simply that two model-opted-in fake bash
        // calls are host-approved to overlap.
        self.name == "bash"
            && first.get("parallel").and_then(Value::as_bool) == Some(true)
            && second.get("parallel").and_then(Value::as_bool) == Some(true)
    }
    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            self.validate(arguments)?;
            let read = self.effect == ToolEffect::Read;
            let can_overlap = read || self.name == "bash";
            if can_overlap {
                self.proof.entered_read();
            } else {
                assert_eq!(
                    self.proof.active.load(Ordering::SeqCst),
                    0,
                    "write/process/unknown executed while a parallel wave was active"
                );
            }
            if !read {
                self.proof.writes.fetch_add(1, Ordering::SeqCst);
            }
            let _guard = can_overlap.then(|| ActiveRead(self.proof.clone()));
            self.proof.effects.fetch_add(1, Ordering::SeqCst);
            self.proof.emit(format!("effect:{}", self.name));
            let result = match &self.behavior {
                Behavior::Immediate => Ok(ToolOutput::text(format!("out:{}", self.name))),
                Behavior::Capture(entered, barrier) => {
                    entered.send(ctx).unwrap();
                    if let Some(barrier) = barrier {
                        barrier.wait().await;
                    }
                    Ok(ToolOutput::text(format!("out:{}", self.name)))
                }
                Behavior::Barrier(barrier, delay) => {
                    barrier.wait().await;
                    tokio::time::sleep(*delay).await;
                    Ok(ToolOutput::text(format!("out:{}", self.name)))
                }
                Behavior::SwitchableBarrier(enabled, barrier) => {
                    if enabled.load(Ordering::SeqCst) {
                        barrier.wait().await;
                    }
                    Ok(ToolOutput::text(format!("out:{}", self.name)))
                }
                Behavior::Hang => pending::<Result<ToolOutput>>().await,
                Behavior::Fail => Err(Error::Transport("R9 test-only tool crash")),
                Behavior::ErrorOutput => Ok(ToolOutput::error("fixture-error")),
                Behavior::BigOutput(bytes) => Ok(ToolOutput::text("x".repeat(*bytes))),
                Behavior::RevokeDuringRead(barrier) => {
                    barrier.wait().await;
                    self.proof.denied.store(true, Ordering::SeqCst);
                    Ok(ToolOutput::text("revoked-content-must-not-leak"))
                }
            };
            if result.is_ok() {
                self.proof.finished.fetch_add(1, Ordering::SeqCst);
                self.proof.emit(format!("done:{}", self.name));
            }
            result
        })
    }
}

struct Script {
    names: Vec<(String, ToolEffect)>,
    requests: Arc<Mutex<Vec<Vec<Message>>>>,
    proof: Arc<Proof>,
}
impl Provider for Script {
    fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
        intent.text(true)
    }

    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        let messages = call.request().messages();
        let specs = call.request().tools();
        Box::pin(async move {
            self.proof.provider_calls.fetch_add(1, Ordering::SeqCst);
            self.requests.lock().unwrap().push(messages.to_vec());
            self.proof
                .declared_tools
                .lock()
                .unwrap()
                .push(specs.to_vec());
            let proposed = self.proof.proposed_tools.lock().unwrap().clone();
            if messages
                .iter()
                .rev()
                .take_while(|message| message.role != Role::User)
                .any(|message| message.role == Role::Tool)
            {
                if self
                    .proof
                    .refuse_post_tool_once
                    .swap(false, Ordering::SeqCst)
                {
                    return Err(Error::BeforeDispatch("post-Tool request not sent"));
                }
                out.text("complete")?;
                Ok(ModelReply::answer(Usage::default()))
            } else {
                ModelReply::calls(
                    self.names
                        .iter()
                        .filter(|(name, _)| {
                            proposed.as_ref().is_none_or(|names| names.contains(name))
                        })
                        .enumerate()
                        .map(|(i, (name, effect))| ToolCall {
                            id: format!("call_{i}"),
                            name: name.clone(),
                            arguments: if (*effect == ToolEffect::Read || name == "bash")
                                && self.proof.model_parallel.load(Ordering::SeqCst)
                            {
                                json!({"parallel":true})
                            } else {
                                json!({})
                            },
                        })
                        .collect(),
                    Usage::default(),
                )
            }
        })
    }
}
struct Journal {
    proof: Arc<Proof>,
    fail_intent: Option<usize>,
    fail_receipt: Option<usize>,
    intents: AtomicUsize,
    receipts: AtomicUsize,
    harness: Option<Arc<Mutex<HarnessExecutionPin>>>,
}
impl TurnJournal for Journal {
    fn validate_context<'a>(&'a self, check: ContextCheck<'a>) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            let harness = match check {
                ContextCheck::Proposed { harness, .. } | ContextCheck::Admitted { harness, .. } => {
                    harness
                }
                _ => return Ok(()),
            };
            if harness.is_some() && self.proof.harness_revoked.load(Ordering::SeqCst) {
                return Err(Error::Denied("fixture harness access revoked"));
            }
            let expected = self.harness.as_ref().map(|pin| pin.lock().unwrap().clone());
            if harness != expected.as_ref() {
                return Err(Error::Denied(
                    "fixture harness differs from original journal",
                ));
            }
            Ok(())
        })
    }
    fn begin(&self, input: TurnAdmission) -> JournalFuture<'_, AdmittedInputSource> {
        Box::pin(async move {
            let harness = input.harness();
            self.validate_context(ContextCheck::Proposed {
                identity: &input.start().identity,
                prompt: &input.start().prompt,
                harness,
            })
            .await?;
            if let Some(harness) = harness {
                self.proof
                    .emit(format!("harness:{}", harness.binding_revision));
            }
            let (_, source) = input.with_harness(None).into_plain()?;
            self.proof.emit("turn.begin");
            Ok(source.into())
        })
    }
    fn start_invocation(
        &self,
        turn: u64,
        start: InvocationStart,
    ) -> JournalFuture<'_, JournalAppend> {
        Box::pin(async move {
            self.proof.invocation_evidence.lock().unwrap().push((
                turn,
                true,
                start.ordinal(),
                start
                    .tool_declarations()
                    .expect("actual original declaration"),
            ));
            self.proof.emit("model.start");
            Ok(JournalAppend::Committed)
        })
    }
    fn append<'a>(&'a self, turn: u64, entry: JournalEntry) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            if let JournalEntry::InvocationFinished { record } = &entry {
                self.proof.invocation_evidence.lock().unwrap().push((
                    turn,
                    false,
                    record.ordinal,
                    record
                        .tool_declarations
                        .expect("original declaration settlement"),
                ));
            }
            let name = match entry {
                JournalEntry::ToolStarted { record, source } => {
                    assert_eq!(
                        source.as_ref(),
                        Some(&ToolSourceEvidence::trusted_host()),
                        "original Agent must pin exact live Host source before wave effects"
                    );
                    let nth = self.intents.fetch_add(1, Ordering::SeqCst) + 1;
                    self.proof.emit(format!("intent:{}", record.call.name));
                    if self.fail_intent == Some(nth) {
                        return Err(Error::Storage("R9 test intent flush failure"));
                    }
                    return Ok(());
                }
                JournalEntry::ToolFinished { record } => {
                    let nth = self.receipts.fetch_add(1, Ordering::SeqCst) + 1;
                    self.proof
                        .emit(format!("receipt:{}:{:?}", record.call.name, record.status));
                    if self.fail_receipt == Some(nth) {
                        return Err(Error::Storage("R9 test receipt flush failure"));
                    }
                    return Ok(());
                }
                JournalEntry::Assistant { .. } => "assistant",
                JournalEntry::InvocationStarted { .. } => unreachable!("typed start required"),
                JournalEntry::InvocationFinished { .. } => "model.finish",
                JournalEntry::ToolDenied { .. } => "tool.denied",
                JournalEntry::ToolRevised { .. } => "tool.revised",
                JournalEntry::AuthoritySegmentStarted { .. }
                | JournalEntry::ModelInvocationAdmitted { .. } => {
                    panic!("plain parallel-read fixture must not invent Actor authority admissions")
                }
            };
            self.proof.emit(name);
            Ok(())
        })
    }
    fn finish<'a>(&'a self, _: TurnSettlement<'a>) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            self.proof.emit("turn.finish");
            Ok(())
        })
    }
    fn acknowledge<'a>(&'a self, _: String) -> JournalFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
}
struct Config {
    names: Vec<(&'static str, ToolEffect, Behavior)>,
    parallel: usize,
    timeout: Duration,
    fail_intent: Option<usize>,
    fail_receipt: Option<usize>,
}
type Requests = Arc<Mutex<Vec<Vec<Message>>>>;
fn setup(config: Config) -> (Agent, Arc<Proof>, Requests) {
    setup_with_native(config, None)
}
struct NativeSetup {
    pin: Arc<Mutex<HarnessExecutionPin>>,
    lifecycle: Arc<dyn ToolPolicyLifecycle>,
}
fn setup_with_native(config: Config, native: Option<NativeSetup>) -> (Agent, Arc<Proof>, Requests) {
    let proof = Arc::new(Proof::default());
    proof.model_parallel.store(true, Ordering::SeqCst);
    let requests = Arc::new(Mutex::new(Vec::new()));
    let mut policy = ToolPolicy {
        max_parallel_reads: config.parallel,
        timeout: config.timeout,
        ..ToolPolicy::default()
    };
    for (name, effect, _) in &config.names {
        policy
            .permit_host(PrincipalId::new("local").unwrap(), name, effect)
            .unwrap();
    }
    let mut builder = Agent::builder()
        .model(
            Arc::new(Script {
                names: config
                    .names
                    .iter()
                    .map(|(name, effect, _)| (name.to_string(), effect.clone()))
                    .collect(),
                requests: requests.clone(),
                proof: proof.clone(),
            }),
            AgentOptions::new("p", "m"),
        )
        .tool_policy(policy);
    if let Some(native) = &native {
        builder = builder.tool_policy_lifecycle(native.lifecycle.clone());
    }
    let mut registered = std::collections::BTreeSet::new();
    for (name, effect, behavior) in &config.names {
        if !registered.insert(*name) {
            continue;
        }
        builder = builder.tool(FixtureTool {
            name: (*name).into(),
            effect: effect.clone(),
            behavior: behavior.clone(),
            proof: proof.clone(),
        });
    }
    let mut agent = builder.build().unwrap();
    agent
        .load_history(
            HistoryState::default(),
            Some(Arc::new(Journal {
                proof: proof.clone(),
                fail_intent: config.fail_intent,
                fail_receipt: config.fail_receipt,
                intents: AtomicUsize::new(0),
                receipts: AtomicUsize::new(0),
                harness: native.map(|native| native.pin),
            })),
        )
        .unwrap();
    (agent, proof, requests)
}
async fn prompt(agent: &mut Agent) -> Result<TurnRecord> {
    agent.prompt("parallel").await.map(Turn::into_record)
}
fn verify_context(requests: &Arc<Mutex<Vec<Vec<Message>>>>, expected: &[&str]) {
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    let current = requests[1]
        .iter()
        .rposition(|message| message.role == Role::User)
        .unwrap();
    let tool_results = requests[1][current + 1..]
        .iter()
        .filter(|m| m.role == Role::Tool)
        .collect::<Vec<_>>();
    assert_eq!(tool_results.len(), expected.len());
    for (index, msg) in tool_results.iter().enumerate() {
        assert_eq!(msg.name.as_deref(), Some(expected[index]));
        assert_eq!(
            msg.tool_call_id.as_deref(),
            Some(format!("call_{index}").as_str())
        );
        assert_eq!(msg.content, format!("out:{}", expected[index]));
    }
}
#[tokio::test]
async fn post_tool_retry_requires_the_original_grant_and_never_repeats_the_effect() -> Result<()> {
    for effect in [ToolEffect::Read, ToolEffect::Write] {
        for regrant in [false, true] {
            let (mut agent, proof, requests) = setup(Config {
                names: vec![("probe", effect.clone(), Behavior::Immediate)],
                parallel: 1,
                timeout: Duration::from_secs(1),
                fail_intent: None,
                fail_receipt: None,
            });
            agent.set_pre_dispatch_retries(1)?;
            proof.refuse_post_tool_once.store(true, Ordering::SeqCst);
            let mut sibling = agent.fresh_execution_identity()?;
            let actor = agent.actor().clone();
            let original = agent.permitted_tool_binding(&actor, "probe")?;
            let turn = agent
                .prompt("retry answer")
                .on_output(|event| {
                    let AgentEvent::InvocationFinished { record, .. } = event else {
                        return Ok(());
                    };
                    if regrant && record.ordinal == 2 {
                        sibling.revoke_registered_source_tool(
                            &actor,
                            "probe",
                            &ToolSource::trusted_host(),
                        )?;
                        sibling.permit_registered_host_tool(actor.clone(), "probe")?;
                    }
                    Ok(())
                })
                .await?
                .into_record();
            proof.assert_declarations(&turn);
            assert_eq!(proof.effects.load(Ordering::SeqCst), 1);
            assert_eq!(turn.tool_records.len(), 1);
            assert_eq!(turn.tool_records[0].status, ToolStatus::Succeeded);
            assert_eq!(
                proof
                    .entries()
                    .iter()
                    .filter(|entry| entry.starts_with("receipt:"))
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                ["receipt:probe:Succeeded"]
            );
            let calls = if regrant { 2 } else { 3 };
            assert_eq!(proof.provider_calls.load(Ordering::SeqCst), calls);
            assert_eq!(turn.invocations.len(), calls);
            assert_eq!(turn.invocations[1].outcome, "not_dispatched");
            if regrant {
                let current = agent.permitted_tool_binding(&actor, "probe")?;
                assert_ne!(current.authority_revision, original.authority_revision);
                assert_eq!(turn.outcome, Outcome::Failed);
            } else {
                assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
                let requests = requests.lock().unwrap();
                assert_eq!(
                    Message::public_digest(&requests[1])?,
                    Message::public_digest(&requests[2])?
                );
                let refused = &turn.invocations[1];
                let retry = &turn.invocations[2];
                assert_eq!(refused.identity, retry.identity);
                assert_eq!(refused.tool_declarations, retry.tool_declarations);
            }
        }
    }
    Ok(())
}

#[tokio::test]
async fn four_reads_run_concurrently_but_receipts_and_model_results_stay_ordered() {
    let barrier = Arc::new(Barrier::new(4));
    let names = (0..4)
        .map(|i| match i {
            0 => (
                "read0",
                ToolEffect::Read,
                Behavior::Barrier(barrier.clone(), Duration::from_millis(40)),
            ),
            1 => (
                "read1",
                ToolEffect::Read,
                Behavior::Barrier(barrier.clone(), Duration::from_millis(25)),
            ),
            2 => (
                "read2",
                ToolEffect::Read,
                Behavior::Barrier(barrier.clone(), Duration::from_millis(10)),
            ),
            _ => (
                "read3",
                ToolEffect::Read,
                Behavior::Barrier(barrier.clone(), Duration::from_millis(0)),
            ),
        })
        .collect::<Vec<_>>();
    let (mut agent, proof, requests) = setup(Config {
        names,
        parallel: 4,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: None,
    });
    let turn = tokio::time::timeout(Duration::from_secs(2), prompt(&mut agent))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(turn.outcome, Outcome::Completed);
    assert_eq!(proof.max_active.load(Ordering::SeqCst), 4);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 4);
    let log = proof.entries();
    let intents = log
        .iter()
        .filter(|row| row.starts_with("intent:"))
        .cloned()
        .collect::<Vec<_>>();
    let receipts = log
        .iter()
        .filter(|row| row.starts_with("receipt:"))
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        intents,
        vec![
            "intent:read0",
            "intent:read1",
            "intent:read2",
            "intent:read3"
        ]
    );
    assert_eq!(
        receipts,
        vec![
            "receipt:read0:Succeeded",
            "receipt:read1:Succeeded",
            "receipt:read2:Succeeded",
            "receipt:read3:Succeeded"
        ]
    );
    let first_effect = log
        .iter()
        .position(|row| row.starts_with("effect:"))
        .unwrap();
    assert_eq!(
        log[..first_effect]
            .iter()
            .filter(|s| s.starts_with("intent:"))
            .count(),
        4
    );
    let done = log
        .iter()
        .filter(|s| s.starts_with("done:"))
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(
        done[0], "done:read3",
        "fixture actually completes in a different order"
    );
    verify_context(&requests, &["read0", "read1", "read2", "read3"]);
    assert_eq!(
        agent
            .portable_trace()
            .iter()
            .filter(|event| matches!(event, Event::ReadWaveStarted(_)))
            .count(),
        1
    );
    assert_eq!(
        agent
            .portable_trace()
            .iter()
            .filter(|event| matches!(event, Event::ReadWaveReceiptRecorded(_)))
            .count(),
        4
    );
}
#[tokio::test]
async fn mutations_and_unknown_effects_are_serial_barriers_across_read_waves() {
    let barrier_a = Arc::new(Barrier::new(2));
    let barrier_b = Arc::new(Barrier::new(2));
    let (mut agent, proof, requests) = setup(Config {
        names: vec![
            (
                "read0",
                ToolEffect::Read,
                Behavior::Barrier(barrier_a.clone(), Duration::ZERO),
            ),
            (
                "read1",
                ToolEffect::Read,
                Behavior::Barrier(barrier_a, Duration::ZERO),
            ),
            ("write", ToolEffect::Write, Behavior::Immediate),
            (
                "read2",
                ToolEffect::Read,
                Behavior::Barrier(barrier_b.clone(), Duration::ZERO),
            ),
            (
                "read3",
                ToolEffect::Read,
                Behavior::Barrier(barrier_b, Duration::ZERO),
            ),
            ("unknown", ToolEffect::Unknown, Behavior::Immediate),
            ("read4", ToolEffect::Read, Behavior::Immediate),
        ],
        parallel: 4,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: None,
    });
    let turn = tokio::time::timeout(Duration::from_secs(2), prompt(&mut agent))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    assert_eq!(proof.max_active.load(Ordering::SeqCst), 2);
    assert_eq!(proof.writes.load(Ordering::SeqCst), 2);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 7);
    verify_context(
        &requests,
        &[
            "read0", "read1", "write", "read2", "read3", "unknown", "read4",
        ],
    );
    let log = proof.entries();
    let after_first_reads = log
        .iter()
        .position(|row| row == "receipt:read1:Succeeded")
        .unwrap();
    let write_start = log.iter().position(|row| row == "effect:write").unwrap();
    let second_reads = log.iter().position(|row| row == "effect:read2").unwrap();
    let after_second_reads = log
        .iter()
        .position(|row| row == "receipt:read3:Succeeded")
        .unwrap();
    let unknown_start = log.iter().position(|row| row == "effect:unknown").unwrap();
    assert!(
        after_first_reads < write_start
            && write_start < second_reads
            && after_second_reads < unknown_start
    );
    let trace = agent.portable_trace();
    assert_eq!(
        trace
            .iter()
            .filter(|event| matches!(event, Event::ReadWaveStarted(_)))
            .count(),
        2
    );
    assert!(turn.tool_records.iter().any(
        |record| record.effect == ToolEffect::Unknown && record.status == ToolStatus::Succeeded
    ));
}
#[tokio::test]
async fn parallel_read_budget_four_does_not_start_fifth_until_first_wave_receipts() {
    let barrier = Arc::new(Barrier::new(4));
    let (mut agent, proof, requests) = setup(Config {
        names: vec![
            (
                "r0",
                ToolEffect::Read,
                Behavior::Barrier(barrier.clone(), Duration::ZERO),
            ),
            (
                "r1",
                ToolEffect::Read,
                Behavior::Barrier(barrier.clone(), Duration::ZERO),
            ),
            (
                "r2",
                ToolEffect::Read,
                Behavior::Barrier(barrier.clone(), Duration::ZERO),
            ),
            (
                "r3",
                ToolEffect::Read,
                Behavior::Barrier(barrier, Duration::ZERO),
            ),
            ("r4", ToolEffect::Read, Behavior::Immediate),
        ],
        parallel: 4,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: None,
    });
    let turn = tokio::time::timeout(Duration::from_secs(2), prompt(&mut agent))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(turn.outcome, Outcome::Completed);
    assert_eq!(proof.max_active.load(Ordering::SeqCst), 4);
    let log = proof.entries();
    assert!(
        log.iter().position(|x| x == "receipt:r3:Succeeded")
            < log.iter().position(|x| x == "effect:r4")
    );
    verify_context(&requests, &["r0", "r1", "r2", "r3", "r4"]);
}
#[tokio::test]
async fn parallelism_one_preserves_sequential_path_without_read_wave_events() {
    let (mut agent, proof, requests) = setup(Config {
        names: vec![
            ("r0", ToolEffect::Read, Behavior::Immediate),
            ("r1", ToolEffect::Read, Behavior::Immediate),
        ],
        parallel: 1,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: None,
    });
    assert_eq!(
        prompt(&mut agent).await.unwrap().outcome,
        Outcome::Completed
    );
    assert_eq!(proof.max_active.load(Ordering::SeqCst), 1);
    assert!(!agent
        .portable_trace()
        .iter()
        .any(|event| matches!(event, Event::ReadWaveStarted(_))));
    verify_context(&requests, &["r0", "r1"]);
}
#[tokio::test]
async fn native_loop_strategy_changes_original_read_waves_without_changing_grants() {
    #[derive(Default)]
    struct Lifecycle {
        reject: AtomicBool,
        applied: Mutex<Vec<ToolParallelism>>,
    }
    impl ToolPolicyLifecycle for Lifecycle {
        fn validate_parallelism(&self, _: ToolParallelism) -> Result<()> {
            if self.reject.load(Ordering::SeqCst) {
                Err(Error::Denied("fixture runtime cannot accept parallelism"))
            } else {
                Ok(())
            }
        }
        fn apply_parallelism(&self, next: ToolParallelism) {
            self.applied.lock().unwrap().push(next);
        }
    }

    let serial = ToolParallelism {
        max_parallel_reads: 1,
        ..ToolParallelism::default()
    };
    let bounded = ToolParallelism {
        max_parallel_reads: 2,
        ..serial
    };
    let first = HarnessExecutionPin {
        revision: "native-loop-serial".into(),
        digest: "1".repeat(64),
        binding_revision: 1,
    };
    let next = HarnessExecutionPin {
        revision: "native-loop-bounded".into(),
        digest: "2".repeat(64),
        binding_revision: 2,
    };
    let limits = aw_agent_kernel::envelope::Budget {
        max_model_rounds: 4,
        max_tool_calls: 8,
        max_children: 0,
        max_depth: 0,
        max_output_bytes: 4096,
    };
    let expected = Arc::new(Mutex::new(first.clone()));
    let lifecycle = Arc::new(Lifecycle::default());
    let enabled = Arc::new(AtomicBool::new(false));
    let barrier = Arc::new(Barrier::new(2));
    let (mut agent, proof, requests) = setup_with_native(
        Config {
            names: ["r0", "r1"]
                .into_iter()
                .map(|name| {
                    (
                        name,
                        ToolEffect::Read,
                        Behavior::SwitchableBarrier(enabled.clone(), barrier.clone()),
                    )
                })
                .collect(),
            parallel: 1,
            timeout: Duration::from_secs(1),
            fail_intent: None,
            fail_receipt: None,
        },
        Some(NativeSetup {
            pin: expected.clone(),
            lifecycle: lifecycle.clone(),
        }),
    );
    let actor = PrincipalId::new("local").unwrap();
    let authority = agent.tool_binding_authority();
    let binding = authority.permitted_binding(&actor, "r0").unwrap();
    agent
        .prepare_frozen_harness(first.clone(), String::new(), limits, ())
        .unwrap()
        .with_loop_strategy(Arc::new(LoopStrategy::new(serial).unwrap()), Arc::new(()))
        .unwrap()
        .install();
    assert_eq!(
        prompt(&mut agent).await.unwrap().outcome,
        Outcome::Completed
    );
    assert_eq!(proof.max_active.load(Ordering::SeqCst), 1);
    assert!(!agent
        .portable_trace()
        .iter()
        .any(|event| matches!(event, Event::ReadWaveStarted(_))));
    assert!(proof.entries().iter().any(|row| row == "harness:1"));
    verify_context(&requests, &["r0", "r1"]);

    let strategy = Arc::new(LoopStrategy::new(bounded).unwrap());
    drop(
        agent
            .prepare_frozen_harness_replacement(&first, next.clone(), String::new(), limits)
            .unwrap()
            .with_loop_strategy(strategy.clone(), Arc::new(()))
            .unwrap(),
    );
    lifecycle.reject.store(true, Ordering::SeqCst);
    assert!(matches!(
        agent
            .prepare_frozen_harness_replacement(&first, next.clone(), String::new(), limits)
            .unwrap()
            .with_loop_strategy(strategy.clone(), Arc::new(())),
        Err(Error::Denied("fixture runtime cannot accept parallelism"))
    ));
    assert_eq!(agent.harness_execution_pin(), Some(&first));
    assert_eq!(agent.tool_parallelism(), serial);
    assert_eq!(*lifecycle.applied.lock().unwrap(), [serial]);
    authority.revalidate(&actor, &binding).unwrap();

    lifecycle.reject.store(false, Ordering::SeqCst);
    let installation = agent
        .prepare_frozen_harness_replacement(&first, next.clone(), String::new(), limits)
        .unwrap()
        .with_loop_strategy(strategy, Arc::new(()))
        .unwrap();
    // The fixture journal's exact binding advances before runtime installation.
    // Store CAS and replay are covered by the native host admission fixture.
    *expected.lock().unwrap() = next.clone();
    installation.install();
    assert_eq!(agent.harness_execution_pin(), Some(&next));
    assert_eq!(agent.tool_parallelism(), bounded);
    assert_eq!(*lifecycle.applied.lock().unwrap(), [serial, bounded]);
    authority.revalidate(&actor, &binding).unwrap();

    proof.log.lock().unwrap().clear();
    requests.lock().unwrap().clear();
    proof.max_active.store(0, Ordering::SeqCst);
    proof.effects.store(0, Ordering::SeqCst);
    enabled.store(true, Ordering::SeqCst);
    let turn = tokio::time::timeout(Duration::from_secs(2), prompt(&mut agent))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    assert_eq!(proof.max_active.load(Ordering::SeqCst), 2);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 2);
    assert_eq!(proof.active.load(Ordering::SeqCst), 0);
    let log = proof.entries();
    assert!(log.iter().any(|row| row == "harness:2"));
    let first_effect = log
        .iter()
        .position(|row| row.starts_with("effect:"))
        .unwrap();
    assert_eq!(
        log[..first_effect]
            .iter()
            .filter(|row| row.starts_with("intent:"))
            .count(),
        2
    );
    assert_eq!(
        log.iter()
            .filter(|row| row.starts_with("receipt:"))
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["receipt:r0:Succeeded", "receipt:r1:Succeeded"]
    );
    assert_eq!(
        agent
            .portable_trace()
            .iter()
            .filter(|event| matches!(event, Event::ReadWaveStarted(_)))
            .count(),
        1
    );
    verify_context(&requests, &["r0", "r1"]);

    // ToolStarted acknowledges intent, not authority to enter native code.
    enabled.store(false, Ordering::SeqCst);
    for parallel in [false, true] {
        proof.model_parallel.store(parallel, Ordering::SeqCst);
        proof.effects.store(0, Ordering::SeqCst);
        proof.log.lock().unwrap().clear();
        let last_intent = if parallel { "r1" } else { "r0" };
        let turn = agent
            .prompt("revoke after intent").on_output(|event| {
                if matches!(event, AgentEvent::ToolStarted { record, .. } if record.call.name == last_intent) {
                    proof.harness_revoked.store(true, Ordering::SeqCst);
                }
                Ok(())
            })
            .await
            .unwrap().into_record();
        assert_eq!(proof.effects.load(Ordering::SeqCst), 0);
        assert!(turn
            .error
            .as_deref()
            .unwrap()
            .contains("harness access revoked"));
        assert_eq!(turn.tool_records.len(), if parallel { 2 } else { 1 });
        assert!(turn
            .tool_records
            .iter()
            .all(|r| r.status == ToolStatus::Interrupted && r.output.is_none()));
        assert_eq!(
            proof
                .entries()
                .iter()
                .filter(|s| s.ends_with(":Interrupted"))
                .count(),
            turn.tool_records.len()
        );
        proof.harness_revoked.store(false, Ordering::SeqCst);
    }

    agent
        .revoke_registered_source_tool(&actor, "r0", &ToolSource::trusted_host())
        .unwrap();
    assert!(authority.revalidate(&actor, &binding).is_err());
    assert!(authority.permitted_binding(&actor, "r1").is_ok());
    proof.log.lock().unwrap().clear();
    proof.effects.store(0, Ordering::SeqCst);
    let turn = prompt(&mut agent).await.unwrap();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 0);
    assert!(!proof.entries().iter().any(|row| row.starts_with("intent:")));
    assert_eq!(
        proof
            .entries()
            .iter()
            .filter(|row| row.as_str() == "tool.denied")
            .count(),
        2,
        "the complete proposed batch is denied before effects"
    );
}

#[tokio::test]
async fn native_toolset_restricts_declarations_without_creating_or_revoking_grants() {
    struct Lifecycle;
    impl ToolPolicyLifecycle for Lifecycle {}
    #[derive(Debug, PartialEq, Eq)]
    struct Inspection {
        registered: Vec<String>,
        callable: Vec<String>,
        visible: Vec<String>,
    }
    impl Inspection {
        fn read(tools: NativeToolInspection<'_>) -> Self {
            let names = |specs: Vec<ToolSpec>| specs.into_iter().map(|spec| spec.name).collect();
            Self {
                registered: names(tools.registered()),
                callable: names(tools.callable()),
                visible: names(tools.visible()),
            }
        }
    }
    struct RestrictTools {
        scope: ToolVisibilityScope,
        hide: Arc<AtomicBool>,
        proof: Arc<Proof>,
    }
    impl Hook for RestrictTools {
        fn name(&self) -> &str {
            "native_tool_visibility"
        }
        fn wants_stage(&self, stage: HookStage) -> bool {
            stage == HookStage::Context
        }
        fn tool_visibility_scope(&self) -> Option<&ToolVisibilityScope> {
            Some(&self.scope)
        }
        fn on_hook<'a>(&'a self, ctx: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
            Box::pin(async move {
                assert!(ctx.tools.is_none(), "visibility does not grant inspection");
                let visibility = ctx
                    .tool_visibility
                    .expect("explicit native visibility scope");
                assert!(
                    visibility.restrict_visible(&["a"]).is_err(),
                    "A is outside this capability even when selected and granted"
                );
                assert!(
                    visibility.restrict_visible(&["hidden"]).is_err(),
                    "a granted scoped registration cannot expand the selected Toolset"
                );
                if self.hide.load(Ordering::SeqCst) {
                    visibility.restrict_visible(&["b"])?;
                    self.proof.denied.store(true, Ordering::SeqCst);
                    tokio::task::yield_now().await;
                    assert!(
                        visibility.restrict_visible(&["b"]).is_err(),
                        "current availability must be rechecked after an await"
                    );
                    self.proof.denied.store(false, Ordering::SeqCst);
                    visibility.restrict_visible(&[])?;
                    assert!(
                        visibility.restrict_visible(&["b"]).is_err(),
                        "one Prompt preparation may only narrow visibility"
                    );
                }
                Ok(HookFlow::Next(Some(event)))
            })
        }
    }

    struct AvailableTools {
        proof: Arc<Proof>,
        scope: ToolSelection,
        inspected: Arc<Mutex<Vec<Inspection>>>,
    }
    impl InstructionProgram for AvailableTools {
        fn tool_scope(&self) -> Option<&ToolSelection> {
            Some(&self.scope)
        }
        fn project<'a>(&'a self, input: InstructionInput<'a>) -> InstructionFuture<'a> {
            Box::pin(async move {
                assert_eq!(input.prompt(), "parallel");
                assert!(input.context().tool_visibility.is_none());
                let tools = input
                    .context()
                    .tools
                    .expect("original scoped Prompt preparation");
                let snapshot = Inspection::read(tools);
                assert_eq!(snapshot.registered, vec!["a", "b", "c"]);
                // Cached registration survives an awaited availability change;
                // callability and visibility must consult the original owner again.
                self.proof.denied.store(true, Ordering::SeqCst);
                tokio::task::yield_now().await;
                let unavailable = Inspection::read(tools);
                assert_eq!(unavailable.registered, snapshot.registered);
                assert!(unavailable.callable.is_empty());
                assert!(unavailable.visible.is_empty());
                self.proof.denied.store(false, Ordering::SeqCst);
                let visible = if snapshot.visible.is_empty() {
                    "none".into()
                } else {
                    snapshot.visible.join(", ")
                };
                self.inspected.lock().unwrap().push(snapshot);
                InstructionProjection::new(vec![format!("Available tools: {visible}")])
            })
        }
    }

    struct BeforeTool(Arc<Proof>);
    impl Hook for BeforeTool {
        fn name(&self) -> &str {
            "native_toolset_before_tool"
        }
        fn on_hook<'a>(&'a self, ctx: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
            Box::pin(async move {
                assert!(ctx.tools.is_none(), "unscoped Hooks receive no metadata");
                assert!(ctx.tool_visibility.is_none());
                if matches!(event, HookEvent::ToolCall { .. }) {
                    self.0.tool_hooks.fetch_add(1, Ordering::SeqCst);
                }
                Ok(HookFlow::Next(Some(event)))
            })
        }
    }

    fn assert_instruction_requests(
        requests: &Requests,
        turn: &TurnRecord,
        accepted: &mut Vec<Message>,
        visible: &str,
    ) {
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2, "instructions must not add model rounds");
        let prefix = format!("Available tools: {visible}");
        let mut expected = vec![Message::text(0, Role::System, &prefix)];
        expected.extend_from_slice(accepted);
        expected.push(Message::text(turn.id * 1024, Role::User, &turn.prompt));
        assert_eq!(
            serde_json::to_value(&requests[0]).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
        for request in requests.iter() {
            assert_eq!(request[0].role, Role::System);
            assert_eq!(request[0].content, prefix);
            assert!(request[0].provider_context.is_none());
            assert_eq!(
                request
                    .iter()
                    .filter(|message| message.content.starts_with("Available tools: "))
                    .count(),
                1
            );
            assert_eq!(
                serde_json::to_value(&request[1..expected.len()]).unwrap(),
                serde_json::to_value(&expected[1..]).unwrap(),
                "accepted history and original prompt stay unchanged"
            );
        }
        assert!(turn
            .context_messages
            .iter()
            .all(|message| message.role != Role::System));
        accepted.extend_from_slice(&turn.context_messages);
    }

    let first = HarnessExecutionPin {
        revision: "native-toolset-a".into(),
        digest: "3".repeat(64),
        binding_revision: 1,
    };
    let next = HarnessExecutionPin {
        revision: "native-toolset-b".into(),
        digest: "4".repeat(64),
        binding_revision: 2,
    };
    let limits = aw_agent_kernel::envelope::Budget {
        max_model_rounds: 4,
        max_tool_calls: 8,
        max_children: 0,
        max_depth: 0,
        max_output_bytes: 4096,
    };
    let expected = Arc::new(Mutex::new(first.clone()));
    let (mut agent, proof, requests) = setup_with_native(
        Config {
            names: vec![
                ("a", ToolEffect::Read, Behavior::Immediate),
                ("b", ToolEffect::Read, Behavior::Immediate),
                ("c", ToolEffect::Read, Behavior::Immediate),
                ("hidden", ToolEffect::Read, Behavior::Immediate),
            ],
            parallel: 1,
            timeout: Duration::from_secs(1),
            fail_intent: None,
            fail_receipt: None,
        },
        Some(NativeSetup {
            pin: expected.clone(),
            lifecycle: Arc::new(Lifecycle),
        }),
    );
    let actor = PrincipalId::new("local").unwrap();
    agent
        .revoke_registered_source_tool(&actor, "c", &ToolSource::trusted_host())
        .unwrap();
    let authority = agent.tool_binding_authority();
    let inspected = Arc::new(Mutex::new(Vec::new()));
    let hide = Arc::new(AtomicBool::new(false));
    agent
        .register_host_hook(Arc::new(RestrictTools {
            scope: authority
                .authorize_tool_visibility(&["b", "hidden"])
                .unwrap(),
            hide: hide.clone(),
            proof: proof.clone(),
        }))
        .unwrap();
    agent
        .register_host_hook(Arc::new(InstructionHook::new(
            "native_toolset_instructions",
            AvailableTools {
                proof: proof.clone(),
                scope: authority.select_tools(&["a", "b", "c"]).unwrap(),
                inspected: inspected.clone(),
            },
        )))
        .unwrap();
    agent
        .register_host_hook(Arc::new(BeforeTool(proof.clone())))
        .unwrap();
    *proof.proposed_tools.lock().unwrap() = Some(vec!["a".into(), "b".into()]);
    let binding_a = authority.permitted_binding(&actor, "a").unwrap();
    let binding_b = authority.permitted_binding(&actor, "b").unwrap();
    let callbacks = proof.tool_callbacks();
    assert_eq!(
        callbacks[0], 4,
        "each original registration cached one spec"
    );
    let registered = |source: &ToolSource, effect: &ToolEffect| {
        authority
            .select_registered_tools(&["a", "hidden", "missing"], source, effect)
            .unwrap()
    };
    let selection_a = Arc::new(registered(&ToolSource::trusted_host(), &ToolEffect::Read));
    let selection_b = Arc::new(authority.select_tools(&["b"]).unwrap());
    assert_eq!(selection_a.specs().len(), 2);
    assert_eq!(selection_a.specs()[0].name, "a");
    assert!(registered(&ToolSource::trusted_host(), &ToolEffect::Write)
        .specs()
        .is_empty());
    let foreign_source = ToolSource::new(SourceKind::Mcp, "fixture", 1).unwrap();
    assert!(registered(&foreign_source, &ToolEffect::Read)
        .specs()
        .is_empty());
    assert_eq!(selection_b.specs()[0].name, "b");
    selection_a.revalidate().unwrap();
    selection_b.revalidate().unwrap();
    let installation = agent
        .prepare_frozen_harness(first.clone(), String::new(), limits, ())
        .unwrap()
        .with_toolset(selection_a, Arc::new(()))
        .unwrap()
        .with_allowed_tools(Some(&["a".into(), "b".into(), "missing".into()]))
        .unwrap();
    assert_eq!(
        proof.tool_callbacks(),
        callbacks,
        "native capture, cached specs, revalidation and staging invoke no Tool callback"
    );
    installation.install();

    // A is permitted and declared, but B is only permitted. Placing A first
    // proves the entire batch is checked before any Tool validation or Hook.
    let mut accepted = Vec::new();
    let turn = prompt(&mut agent).await.unwrap();
    proof.assert_declarations(&turn);
    assert_instruction_requests(&requests, &turn, &mut accepted, "a");
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    assert_eq!(turn.tool_records.len(), 2);
    assert!(turn
        .tool_records
        .iter()
        .all(|record| record.status == ToolStatus::Denied));
    assert_eq!(turn.tool_records[0].call.name, "a");
    assert_eq!(turn.tool_records[1].call.name, "b");
    assert!(proof
        .declared_tools
        .lock()
        .unwrap()
        .iter()
        .all(|specs| { specs.len() == 1 && specs[0].name == "a" }));
    assert_eq!(proof.validation_calls.load(Ordering::SeqCst), 0);
    assert_eq!(proof.tool_hooks.load(Ordering::SeqCst), 0);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 0);
    assert!(!proof.entries().iter().any(|row| row.starts_with("intent:")));
    authority.revalidate(&actor, &binding_a).unwrap();
    authority.revalidate(&actor, &binding_b).unwrap();

    let installation = agent
        .prepare_frozen_harness_replacement(&first, next.clone(), String::new(), limits)
        .unwrap()
        .with_toolset(selection_b.clone(), Arc::new(()))
        .unwrap();
    *expected.lock().unwrap() = next.clone();
    installation.install();
    *proof.proposed_tools.lock().unwrap() = Some(vec!["b".into()]);
    hide.store(true, Ordering::SeqCst);
    proof.declared_tools.lock().unwrap().clear();
    proof.log.lock().unwrap().clear();
    requests.lock().unwrap().clear();
    let hidden = prompt(&mut agent).await.unwrap();
    proof.assert_declarations(&hidden);
    assert_instruction_requests(&requests, &hidden, &mut accepted, "none");
    assert_eq!(hidden.outcome, Outcome::Completed, "{:?}", hidden.error);
    assert_eq!(hidden.tool_records.len(), 1);
    assert_eq!(hidden.tool_records[0].status, ToolStatus::Denied);
    assert!(proof
        .declared_tools
        .lock()
        .unwrap()
        .iter()
        .all(Vec::is_empty));
    assert_eq!(proof.validation_calls.load(Ordering::SeqCst), 0);
    assert_eq!(proof.tool_hooks.load(Ordering::SeqCst), 0);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 0);
    assert!(!proof.entries().iter().any(|row| row.starts_with("intent:")));
    authority.revalidate(&actor, &binding_a).unwrap();
    authority.revalidate(&actor, &binding_b).unwrap();

    // Visibility restrictions expire with Prompt preparation; the original
    // selected Toolset and grants still permit B on the next Turn.
    hide.store(false, Ordering::SeqCst);
    proof.declared_tools.lock().unwrap().clear();
    proof.log.lock().unwrap().clear();
    requests.lock().unwrap().clear();
    let turn = prompt(&mut agent).await.unwrap();
    proof.assert_declarations(&turn);
    assert_instruction_requests(&requests, &turn, &mut accepted, "b");
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    assert_eq!(turn.tool_records.len(), 1);
    assert_eq!(turn.tool_records[0].status, ToolStatus::Succeeded);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 1);
    assert_eq!(proof.tool_hooks.load(Ordering::SeqCst), 1);
    assert!(proof
        .declared_tools
        .lock()
        .unwrap()
        .iter()
        .all(|specs| { specs.len() == 1 && specs[0].name == "b" }));
    let log = proof.entries();
    assert!(log.iter().any(|row| row == "harness:2"));
    assert!(
        log.iter().position(|row| row == "intent:b").unwrap()
            < log.iter().position(|row| row == "effect:b").unwrap()
    );
    assert!(log.iter().any(|row| row == "receipt:b:Succeeded"));
    verify_context(&requests, &["b"]);
    authority.revalidate(&actor, &binding_a).unwrap();
    authority.revalidate(&actor, &binding_b).unwrap();

    agent
        .revoke_registered_source_tool(&actor, "b", &ToolSource::trusted_host())
        .unwrap();
    assert!(authority.revalidate(&actor, &binding_b).is_err());
    authority.revalidate(&actor, &binding_a).unwrap();
    let callbacks = proof.tool_callbacks();
    selection_b.revalidate().unwrap();
    assert_eq!(authority.select_tools(&["b"]).unwrap().specs()[0].name, "b");
    assert_eq!(proof.tool_callbacks(), callbacks);
    proof.declared_tools.lock().unwrap().clear();
    proof.log.lock().unwrap().clear();
    requests.lock().unwrap().clear();
    let turn = prompt(&mut agent).await.unwrap();
    proof.assert_declarations(&turn);
    assert_instruction_requests(&requests, &turn, &mut accepted, "none");
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    assert_eq!(turn.tool_records.len(), 1);
    assert_eq!(turn.tool_records[0].status, ToolStatus::Denied);
    assert!(proof
        .declared_tools
        .lock()
        .unwrap()
        .iter()
        .all(Vec::is_empty));
    assert_eq!(proof.validation_calls.load(Ordering::SeqCst), callbacks[2]);
    assert_eq!(proof.tool_hooks.load(Ordering::SeqCst), 1);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 1);
    assert!(!proof.entries().iter().any(|row| row.starts_with("intent:")));
    assert_eq!(proof.spec_calls.load(Ordering::SeqCst), 4);
    assert_eq!(
        *inspected.lock().unwrap(),
        vec![
            Inspection {
                registered: vec!["a".into(), "b".into(), "c".into()],
                callable: vec!["a".into(), "b".into()],
                visible: vec!["a".into()],
            },
            Inspection {
                registered: vec!["a".into(), "b".into(), "c".into()],
                callable: vec!["a".into(), "b".into()],
                visible: vec![],
            },
            Inspection {
                registered: vec!["a".into(), "b".into(), "c".into()],
                callable: vec!["a".into(), "b".into()],
                visible: vec!["b".into()],
            },
            Inspection {
                registered: vec!["a".into(), "b".into(), "c".into()],
                callable: vec!["a".into()],
                visible: vec![],
            },
        ]
    );
    authority
        .permitted_binding(&actor, "hidden")
        .expect("omitted registration is still callable outside this Hook scope");

    let restored = HarnessExecutionPin {
        revision: "native-host-toolset".into(),
        digest: "5".repeat(64),
        binding_revision: 3,
    };
    let foreign = tool::ToolBindingAuthority::default();
    assert!(agent
        .prepare_frozen_harness_replacement(&next, restored.clone(), String::new(), limits)
        .unwrap()
        .with_native_toolset(
            &harness::NativeToolset::Host(foreign.downgrade()),
            Arc::new(())
        )
        .is_err());
    assert_eq!(agent.harness_execution_pin(), Some(&next));
    assert!(agent.tool_specs().is_empty());
    agent
        .prepare_frozen_harness_replacement(&next, restored.clone(), String::new(), limits)
        .unwrap()
        .with_native_toolset(
            &harness::NativeToolset::Host(authority.downgrade()),
            Arc::new(()),
        )
        .unwrap()
        .install();
    let declared = |agent: &Agent| {
        agent
            .tool_specs()
            .into_iter()
            .map(|spec| spec.name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        declared(&agent),
        ["a"],
        "restoring the native slot retains the caller's ceiling"
    );
    let inherited = HarnessExecutionPin {
        revision: "native-host-unrestricted".into(),
        digest: "6".repeat(64),
        binding_revision: 4,
    };
    agent
        .prepare_frozen_harness_replacement(&restored, inherited, String::new(), limits)
        .unwrap()
        .with_allowed_tools(None)
        .unwrap()
        .install();
    assert_eq!(declared(&agent), ["a", "hidden"]);
}

#[tokio::test]
async fn failed_second_read_intent_blocks_all_read_effects() {
    let (mut agent, proof, _) = setup(Config {
        names: vec![
            ("a", ToolEffect::Read, Behavior::Immediate),
            ("b", ToolEffect::Read, Behavior::Immediate),
        ],
        parallel: 4,
        timeout: Duration::from_secs(1),
        fail_intent: Some(2),
        fail_receipt: None,
    });
    let turn = prompt(&mut agent).await.unwrap();
    assert_eq!(turn.outcome, Outcome::Failed);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 0);
    assert!(
        agent.needs_reconciliation(),
        "journal fault must fail closed even for reads"
    );
    assert_eq!(proof.provider_calls.load(Ordering::SeqCst), 1);
}
#[tokio::test]
async fn receipt_failure_after_concurrent_reads_prevents_next_model_and_no_auto_replay() {
    let barrier = Arc::new(Barrier::new(2));
    let (mut agent, proof, _) = setup(Config {
        names: vec![
            (
                "a",
                ToolEffect::Read,
                Behavior::Barrier(barrier.clone(), Duration::ZERO),
            ),
            (
                "b",
                ToolEffect::Read,
                Behavior::Barrier(barrier, Duration::ZERO),
            ),
        ],
        parallel: 4,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: Some(1),
    });
    let turn = prompt(&mut agent).await.unwrap();
    assert_eq!(turn.outcome, Outcome::Failed);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 2);
    assert_eq!(proof.provider_calls.load(Ordering::SeqCst), 1);
    assert!(agent.needs_reconciliation());
    assert!(agent.prompt("retry").await.is_err());
    assert_eq!(proof.effects.load(Ordering::SeqCst), 2);
}
#[tokio::test]
async fn revocation_on_last_intent_never_dispatches_the_read_wave() {
    let (mut agent, proof, _) = setup(Config {
        names: vec![
            ("a", ToolEffect::Read, Behavior::Immediate),
            ("b", ToolEffect::Read, Behavior::Immediate),
        ],
        parallel: 4,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: None,
    });
    let control = proof.clone();
    let turn = agent
        .prompt("parallel")
        .on_output(move |event| {
            if let AgentEvent::ToolStarted { record, .. } = event {
                if record.call.name == "b" {
                    control.denied.store(true, Ordering::SeqCst);
                }
            }
            Ok(())
        })
        .await
        .unwrap()
        .into_record();
    assert_eq!(turn.outcome, Outcome::Failed);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 0);
    assert!(
        turn.error.as_deref().unwrap_or("").contains("denied")
            || turn.error.as_deref().unwrap_or("").contains("revoked")
    );
    assert!(
        agent.tool_specs().is_empty(),
        "invalid source must not remain advertised"
    );
    let rows = proof
        .entries()
        .into_iter()
        .filter(|row| row.starts_with("receipt:"))
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        vec!["receipt:a:Interrupted", "receipt:b:Interrupted"],
        "source revocation after journaled intents must close both receipts"
    );
}
#[tokio::test]
async fn failed_read_cancels_other_futures_and_closes_interrupted_receipts_in_order() {
    let (mut agent, proof, requests) = setup(Config {
        names: vec![
            ("a", ToolEffect::Read, Behavior::Hang),
            ("b", ToolEffect::Read, Behavior::Fail),
        ],
        parallel: 4,
        timeout: Duration::from_secs(2),
        fail_intent: None,
        fail_receipt: None,
    });
    let turn = tokio::time::timeout(Duration::from_secs(1), prompt(&mut agent))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(turn.outcome, Outcome::Failed);
    assert_eq!(turn.tool_records.len(), 2);
    assert!(turn
        .tool_records
        .iter()
        .all(|record| record.status == ToolStatus::Interrupted));
    assert_eq!(
        proof.active.load(Ordering::SeqCst),
        0,
        "no detached read remains active"
    );
    assert_eq!(
        proof.provider_calls.load(Ordering::SeqCst),
        1,
        "failed read cannot cause a second provider invocation"
    );
    assert_eq!(
        requests.lock().unwrap().len(),
        1,
        "no partial result disclosed"
    );
    let receipts = proof
        .entries()
        .into_iter()
        .filter(|row| row.starts_with("receipt:"))
        .collect::<Vec<_>>();
    assert_eq!(
        receipts,
        vec!["receipt:a:Interrupted", "receipt:b:Interrupted"]
    );
    assert!(
        !turn.needs_reconciliation,
        "read-only wave needs no unsafe effect reconciliation"
    );
}
#[tokio::test]
async fn completed_wave_callback_expires_while_sibling_is_still_running() {
    let (first_tx, mut first_rx) = tokio::sync::mpsc::unbounded_channel();
    let (second_tx, mut second_rx) = tokio::sync::mpsc::unbounded_channel();
    let release = Arc::new(Barrier::new(2));
    let (mut agent, proof, _) = setup(Config {
        names: vec![
            ("a", ToolEffect::Read, Behavior::Capture(first_tx, None)),
            (
                "b",
                ToolEffect::Read,
                Behavior::Capture(second_tx, Some(release.clone())),
            ),
        ],
        parallel: 2,
        timeout: Duration::from_secs(2),
        fail_intent: None,
        fail_receipt: None,
    });
    let run = agent.prompt("parallel").into_future();
    tokio::pin!(run);
    let (first, second) = tokio::select! {
        pair = async { (first_rx.recv().await.unwrap(), second_rx.recv().await.unwrap()) } => pair,
        _ = &mut run => panic!("wave did not enter both callbacks"),
    };
    assert_eq!(proof.finished.load(Ordering::SeqCst), 1);
    assert!(matches!(first.check_cancellation(), Err(Error::Cancelled)));
    second.check_cancellation().unwrap();
    let (turn, _) = tokio::join!(run, release.wait());
    let turn = turn.unwrap().into_record();
    assert_eq!(turn.outcome, Outcome::Completed);
    assert!(matches!(second.check_cancellation(), Err(Error::Cancelled)));
    assert!(turn
        .tool_records
        .iter()
        .all(|r| r.status == ToolStatus::Succeeded));
}

#[tokio::test]
async fn canceled_wave_leaves_no_detached_reads_or_followup_mutations() {
    let (mut agent, proof, _) = setup(Config {
        names: vec![
            ("a", ToolEffect::Read, Behavior::Hang),
            ("b", ToolEffect::Read, Behavior::Hang),
            ("mut", ToolEffect::Write, Behavior::Immediate),
        ],
        parallel: 4,
        timeout: Duration::from_secs(2),
        fail_intent: None,
        fail_receipt: None,
    });
    let turn = tokio::time::timeout(
        Duration::from_secs(1),
        agent
            .prompt("parallel")
            .cancel_when(async { tokio::time::sleep(Duration::from_millis(35)).await }),
    )
    .await
    .unwrap()
    .unwrap()
    .into_record();
    assert_eq!(turn.outcome, Outcome::Cancelled);
    assert_eq!(proof.active.load(Ordering::SeqCst), 0);
    assert_eq!(proof.writes.load(Ordering::SeqCst), 0);
    assert_eq!(proof.provider_calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn process_effect_is_a_strict_barrier_and_never_overlaps_read_tool() {
    let barrier = Arc::new(Barrier::new(2));
    let (mut agent, proof, requests) = setup(Config {
        names: vec![
            (
                "a",
                ToolEffect::Read,
                Behavior::Barrier(barrier.clone(), Duration::ZERO),
            ),
            (
                "b",
                ToolEffect::Read,
                Behavior::Barrier(barrier, Duration::ZERO),
            ),
            ("proc", ToolEffect::Process, Behavior::Immediate),
            ("c", ToolEffect::Read, Behavior::Immediate),
        ],
        parallel: 4,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: None,
    });
    let result = tokio::time::timeout(Duration::from_secs(2), prompt(&mut agent))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result.outcome, Outcome::Completed);
    assert_eq!(proof.max_active.load(Ordering::SeqCst), 2);
    assert_eq!(proof.writes.load(Ordering::SeqCst), 1);
    verify_context(&requests, &["a", "b", "proc", "c"]);
    let log = proof.entries();
    assert!(
        log.iter().position(|entry| entry == "receipt:b:Succeeded")
            < log.iter().position(|entry| entry == "effect:proc")
    );
    assert!(
        log.iter()
            .position(|entry| entry == "receipt:proc:Succeeded")
            < log.iter().position(|entry| entry == "effect:c")
    );
}
#[tokio::test]
async fn source_revoked_while_reads_in_flight_suppresses_every_result() {
    let barrier = Arc::new(Barrier::new(2));
    let (mut agent, proof, requests) = setup(Config {
        names: vec![
            (
                "a",
                ToolEffect::Read,
                Behavior::RevokeDuringRead(barrier.clone()),
            ),
            (
                "b",
                ToolEffect::Read,
                Behavior::Barrier(barrier, Duration::ZERO),
            ),
        ],
        parallel: 4,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: None,
    });
    let turn = tokio::time::timeout(Duration::from_secs(2), prompt(&mut agent))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(turn.outcome, Outcome::Failed);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 2);
    assert_eq!(proof.provider_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        requests.lock().unwrap().len(),
        1,
        "revoked read data never returned to provider"
    );
    assert_eq!(proof.active.load(Ordering::SeqCst), 0);
    assert!(turn
        .tool_records
        .iter()
        .all(|r| r.status == ToolStatus::Interrupted));
    assert!(turn.tool_records.iter().all(|r| r.output.is_none()));
    assert!(!turn.needs_reconciliation);
    assert_eq!(
        proof
            .entries()
            .iter()
            .filter(|x| x.starts_with("receipt:"))
            .count(),
        2
    );
}
#[tokio::test]
async fn provider_receives_error_outputs_in_original_order() {
    let (mut agent, proof, requests) = setup(Config {
        names: vec![
            ("a", ToolEffect::Read, Behavior::Immediate),
            ("b", ToolEffect::Read, Behavior::ErrorOutput),
        ],
        parallel: 4,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: None,
    });
    let turn = prompt(&mut agent).await.unwrap();
    assert_eq!(turn.outcome, Outcome::Completed);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 2);
    let guard = requests.lock().unwrap();
    let tools = guard[1]
        .iter()
        .filter(|m| m.role == Role::Tool)
        .collect::<Vec<_>>();
    assert_eq!(tools.len(), 2);
    assert_eq!(tools[0].name.as_deref(), Some("a"));
    assert_eq!(tools[1].name.as_deref(), Some("b"));
    assert_eq!(tools[1].content, "ERROR: fixture-error");
    assert_eq!(turn.tool_records[1].status, ToolStatus::Failed);
}
#[tokio::test]
async fn scoped_tool_hooks_use_actual_declarations_and_preserve_receipts() {
    #[derive(Clone, Copy)]
    enum Projection {
        Redact,
        Oversize,
        Revoke,
        RevokeProposal,
    }
    struct CompanionPolicy {
        scope: ToolSelection,
        visibility: ToolVisibilityScope,
        hide_companion: Arc<AtomicBool>,
        projection: Arc<Mutex<Projection>>,
        accounts: ProviderAccounts,
        visibility_probes: Arc<AtomicUsize>,
        proof: Arc<Proof>,
    }
    impl Hook for CompanionPolicy {
        fn name(&self) -> &str {
            "declared_companion_policy"
        }
        fn wants_stage(&self, stage: HookStage) -> bool {
            matches!(stage, HookStage::Context | HookStage::Tool)
        }
        fn tool_scope(&self) -> Option<&ToolSelection> {
            Some(&self.scope)
        }
        fn tool_visibility_scope(&self) -> Option<&ToolVisibilityScope> {
            self.visibility_probes.fetch_add(1, Ordering::SeqCst);
            Some(&self.visibility)
        }
        fn on_hook<'a>(&'a self, ctx: HookContext<'a>, mut event: HookEvent) -> HookFuture<'a> {
            Box::pin(async move {
                if matches!(event, HookEvent::Prompt { .. }) {
                    if self.hide_companion.load(Ordering::SeqCst) {
                        ctx.tool_visibility.unwrap().restrict_visible(&[])?;
                    }
                    return Ok(HookFlow::Next(Some(event)));
                }
                if !matches!(
                    event,
                    HookEvent::ToolCall { .. } | HookEvent::ToolResult { .. }
                ) {
                    return Ok(HookFlow::Next(Some(event)));
                }
                assert!(
                    ctx.tool_visibility.is_none(),
                    "Tool callbacks are read-only"
                );
                let tools = ctx.tools.expect("explicit original Tool callback scope");
                let names = |specs: Vec<ToolSpec>| {
                    specs.into_iter().map(|spec| spec.name).collect::<Vec<_>>()
                };
                assert_eq!(names(tools.registered()), ["a", "b", "companion"]);
                let actual = self
                    .proof
                    .declared_tools
                    .lock()
                    .unwrap()
                    .last()
                    .unwrap()
                    .iter()
                    .filter(|spec| spec.name != "hidden")
                    .map(|spec| spec.name.clone())
                    .collect::<Vec<_>>();
                assert_eq!(names(tools.visible()), actual);
                match &mut event {
                    HookEvent::ToolCall { call, .. } => {
                        self.proof.emit(format!("hook:call:{}", call.name));
                        assert_eq!(names(tools.callable()), ["a", "b", "companion"]);
                        if !tools.visible().iter().any(|spec| spec.name == "companion") {
                            self.proof
                                .emit(format!("policy:undeclared-companion:{}", call.name));
                            return Err(Error::Denied("required companion was not declared"));
                        }
                        self.proof.denied.store(true, Ordering::SeqCst);
                        tokio::task::yield_now().await;
                        assert!(tools.callable().is_empty());
                        assert!(tools.visible().is_empty());
                        self.proof.denied.store(false, Ordering::SeqCst);
                        if matches!(*self.projection.lock().unwrap(), Projection::RevokeProposal) {
                            self.accounts.revoke(ctx.profile)?;
                        }
                    }
                    HookEvent::ToolResult {
                        call,
                        receipt,
                        visible,
                    } => {
                        self.proof.emit(format!("hook:result:{}", call.name));
                        assert_eq!(*receipt, ToolOutput::text(format!("out:{}", call.name)));
                        let projection = *self.projection.lock().unwrap();
                        match projection {
                            Projection::RevokeProposal => panic!("revoked proposal executed"),
                            Projection::Redact => {
                                visible.content = format!("redacted:{}", call.name);
                            }
                            Projection::Oversize => {
                                visible.content = "x".repeat(tool::MAX_TOOL_RESULT_BYTES + 1);
                            }
                            Projection::Revoke => {
                                self.proof.denied.store(true, Ordering::SeqCst);
                                tokio::task::yield_now().await;
                                assert!(tools.callable().is_empty());
                                assert!(tools.visible().is_empty());
                                visible.content = format!("redacted:{}", call.name);
                            }
                        }
                    }
                    _ => panic!("only original Prompt and Tool callbacks are requested"),
                }
                Ok(HookFlow::Next(Some(event)))
            })
        }
    }

    fn assert_receipts(turn: &TurnRecord, proof: &Proof, count: usize) {
        assert_eq!(turn.tool_records.len(), count);
        let log = proof.entries();
        assert_eq!(
            log.iter()
                .filter(|entry| entry.starts_with("receipt:"))
                .count(),
            count
        );
        for record in &turn.tool_records {
            assert_eq!(record.status, ToolStatus::Succeeded);
            assert_eq!(
                record.output,
                Some(ToolOutput::text(format!("out:{}", record.call.name)))
            );
            let receipt = format!("receipt:{}:Succeeded", record.call.name);
            let projected = format!("hook:result:{}", record.call.name);
            if let Some(hook) = log.iter().position(|entry| entry == &projected) {
                assert!(log.iter().position(|entry| entry == &receipt).unwrap() < hook);
            }
        }
        assert!(!turn.needs_reconciliation);
    }

    for parallel in [1, 2] {
        let barrier = Arc::new(Barrier::new(2));
        let behavior = if parallel == 2 {
            Behavior::Barrier(barrier, Duration::ZERO)
        } else {
            Behavior::Immediate
        };
        let (mut agent, proof, requests) = setup(Config {
            names: vec![
                ("a", ToolEffect::Read, behavior.clone()),
                ("b", ToolEffect::Read, behavior),
                ("companion", ToolEffect::Read, Behavior::Immediate),
                ("hidden", ToolEffect::Read, Behavior::Immediate),
            ],
            parallel,
            timeout: Duration::from_secs(1),
            fail_intent: None,
            fail_receipt: None,
        });
        *proof.proposed_tools.lock().unwrap() = Some(vec!["a".into(), "b".into()]);
        let authority = agent.tool_binding_authority();
        let actor = PrincipalId::new("local").unwrap();
        let companion = authority.permitted_binding(&actor, "companion").unwrap();
        let hide_companion = Arc::new(AtomicBool::new(true));
        let projection = Arc::new(Mutex::new(Projection::Redact));
        let probes = Arc::new(AtomicUsize::new(0));
        agent
            .register_host_hook(Arc::new(CompanionPolicy {
                scope: authority.select_tools(&["a", "b", "companion"]).unwrap(),
                visibility: authority.authorize_tool_visibility(&["companion"]).unwrap(),
                hide_companion: hide_companion.clone(),
                projection: projection.clone(),
                accounts: agent.provider_accounts(),
                visibility_probes: probes.clone(),
                proof: proof.clone(),
            }))
            .unwrap();

        agent
            .register_host_hook(Arc::new(AfterTrace(proof.clone())))
            .unwrap();
        let before = probes.load(Ordering::SeqCst);
        let denied = prompt(&mut agent).await.unwrap();
        proof.assert_declarations(&denied);
        assert_eq!(denied.outcome, Outcome::Completed, "{:?}", denied.error);
        assert_eq!(denied.tool_records.len(), 2);
        assert_eq!(
            proof
                .entries()
                .iter()
                .filter(|entry| entry.starts_with("hook:call:"))
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["hook:call:a", "hook:call:b"],
            "the companion policy inspects both otherwise declared calls"
        );
        assert_eq!(
            proof
                .entries()
                .iter()
                .filter(|entry| entry.starts_with("policy:undeclared-companion:"))
                .map(String::as_str)
                .collect::<Vec<_>>(),
            [
                "policy:undeclared-companion:a",
                "policy:undeclared-companion:b"
            ],
            "only the intended policy verdict proves the veto, not a caught assertion panic"
        );
        assert!(denied
            .tool_records
            .iter()
            .all(|record| record.status == ToolStatus::Denied));
        assert_eq!(proof.effects.load(Ordering::SeqCst), 0);
        assert!(!proof
            .entries()
            .iter()
            .any(|entry| entry.starts_with("intent:")));
        assert!(proof.declared_tools.lock().unwrap().iter().all(|specs| {
            specs
                .iter()
                .map(|spec| spec.name.as_str())
                .collect::<Vec<_>>()
                == ["a", "b", "hidden"]
        }));
        authority.revalidate(&actor, &companion).unwrap();
        assert_eq!(probes.load(Ordering::SeqCst) - before, 1);

        hide_companion.store(false, Ordering::SeqCst);
        proof.declared_tools.lock().unwrap().clear();
        proof.log.lock().unwrap().clear();
        requests.lock().unwrap().clear();
        let before = probes.load(Ordering::SeqCst);
        let redacted = tokio::time::timeout(Duration::from_secs(2), prompt(&mut agent))
            .await
            .unwrap()
            .unwrap();
        proof.assert_declarations(&redacted);
        assert_eq!(redacted.outcome, Outcome::Completed, "{:?}", redacted.error);
        assert_receipts(&redacted, &proof, 2);
        assert_eq!(proof.effects.load(Ordering::SeqCst), 2);
        assert_eq!(proof.max_active.load(Ordering::SeqCst), parallel);
        assert_eq!(
            agent
                .portable_trace()
                .iter()
                .any(|event| matches!(event, Event::ReadWaveStarted(2))),
            parallel == 2
        );
        assert_eq!(probes.load(Ordering::SeqCst) - before, 1);
        {
            let requests = requests.lock().unwrap();
            assert_eq!(requests.len(), 2);
            let current = requests[1]
                .iter()
                .rposition(|message| message.role == Role::User)
                .unwrap();
            let results = requests[1][current + 1..]
                .iter()
                .filter(|message| message.role == Role::Tool)
                .map(|message| message.content.as_str())
                .collect::<Vec<_>>();
            assert_eq!(results, ["redacted:a", "redacted:b"]);
        }
        authority.revalidate(&actor, &companion).unwrap();
        assert!(proof.entries().iter().any(|entry| entry == "hook:a"));

        for mode in [Projection::Oversize, Projection::Revoke] {
            *projection.lock().unwrap() = mode;
            proof.denied.store(false, Ordering::SeqCst);
            proof.effects.store(0, Ordering::SeqCst);
            proof.declared_tools.lock().unwrap().clear();
            proof.log.lock().unwrap().clear();
            requests.lock().unwrap().clear();
            let before = probes.load(Ordering::SeqCst);
            let refused = tokio::time::timeout(Duration::from_secs(2), prompt(&mut agent))
                .await
                .unwrap()
                .unwrap();
            proof.assert_declarations(&refused);
            assert_eq!(refused.outcome, Outcome::Failed);
            assert_receipts(&refused, &proof, parallel);
            assert_eq!(proof.effects.load(Ordering::SeqCst), parallel);
            assert_eq!(
                requests.lock().unwrap().len(),
                1,
                "no post-result model call"
            );
            assert_eq!(probes.load(Ordering::SeqCst) - before, 1);
            if matches!(mode, Projection::Revoke) {
                assert!(
                    !proof.entries().iter().any(|entry| entry == "hook:a"),
                    "next Hook received a revoked receipt"
                );
            }
            let expected = match mode {
                Projection::Oversize => "tool hook projection exceeded per-call context budget",
                Projection::Revoke => "tool grant revoked before disclosure",
                Projection::Redact | Projection::RevokeProposal => unreachable!(),
            };
            assert!(
                refused.error.as_deref().unwrap().contains(expected),
                "{:?}",
                refused.error
            );
        }
        proof.denied.store(false, Ordering::SeqCst);
        proof.log.lock().unwrap().clear();
        *projection.lock().unwrap() = Projection::RevokeProposal;
        let refused = prompt(&mut agent).await.unwrap();
        assert_eq!(refused.outcome, Outcome::Failed);
        assert_eq!(
            refused.invocations.len(),
            1,
            "original paid attempt retained"
        );
        let log = proof.entries();
        assert!(log.iter().any(|entry| entry == "hook:call:a"));
        assert!(!log
            .iter()
            .any(|entry| entry.starts_with("next-call:") || entry.starts_with("intent:")));
        assert_eq!(proof.spec_calls.load(Ordering::SeqCst), 4);
    }
}

struct AfterTrace(Arc<Proof>);
impl Hook for AfterTrace {
    fn name(&self) -> &str {
        "R9_after_trace"
    }
    fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            match &event {
                HookEvent::ToolCall { call, .. } => self.0.emit(format!("next-call:{}", call.name)),
                HookEvent::ToolResult { call, .. } => self.0.emit(format!("hook:{}", call.name)),
                _ => {}
            }
            Ok(HookFlow::Next(Some(event)))
        })
    }
}
#[tokio::test]
async fn post_tool_hooks_are_serial_and_in_original_proposal_order() {
    let barrier = Arc::new(Barrier::new(2));
    let (mut agent, proof, _) = setup(Config {
        names: vec![
            (
                "a",
                ToolEffect::Read,
                Behavior::Barrier(barrier.clone(), Duration::from_millis(15)),
            ),
            (
                "b",
                ToolEffect::Read,
                Behavior::Barrier(barrier, Duration::ZERO),
            ),
        ],
        parallel: 4,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: None,
    });
    agent
        .register_host_hook(Arc::new(AfterTrace(proof.clone())))
        .unwrap();
    assert_eq!(
        prompt(&mut agent).await.unwrap().outcome,
        Outcome::Completed
    );
    let entries = proof.entries();
    assert_eq!(
        entries
            .iter()
            .filter(|e| e.starts_with("hook:"))
            .cloned()
            .collect::<Vec<_>>(),
        vec!["hook:a", "hook:b"]
    );
    assert!(
        entries.iter().position(|e| e == "receipt:b:Succeeded")
            < entries.iter().position(|e| e == "hook:b")
    );
    assert!(
        entries.iter().position(|e| e == "hook:a") < entries.iter().position(|e| e == "hook:b")
    );
}

struct DenyAfterFirst;
impl Hook for DenyAfterFirst {
    fn name(&self) -> &str {
        "R9_after_veto"
    }
    fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            if matches!(&event,HookEvent::ToolResult{call,..} if call.name=="a") {
                Err(Error::Denied("fixture post-read hook veto"))
            } else {
                Ok(HookFlow::Next(Some(event)))
            }
        })
    }
}
#[tokio::test]
async fn post_read_hook_veto_does_not_erase_completed_effect_receipts_or_call_model() {
    let barrier = Arc::new(Barrier::new(2));
    let (mut agent, proof, requests) = setup(Config {
        names: vec![
            (
                "a",
                ToolEffect::Read,
                Behavior::Barrier(barrier.clone(), Duration::from_millis(15)),
            ),
            (
                "b",
                ToolEffect::Read,
                Behavior::Barrier(barrier, Duration::ZERO),
            ),
        ],
        parallel: 4,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: None,
    });
    agent.register_host_hook(Arc::new(DenyAfterFirst)).unwrap();
    let turn = prompt(&mut agent).await.unwrap();
    assert_eq!(turn.outcome, Outcome::Failed);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 2);
    assert_eq!(proof.provider_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        requests.lock().unwrap().len(),
        1,
        "post-hook denial must not expose partial results"
    );
    assert_eq!(
        turn.tool_records
            .iter()
            .filter(|r| r.status == ToolStatus::Succeeded)
            .count(),
        2
    );
    assert!(
        !turn.needs_reconciliation,
        "these were exact read effects only"
    );
    let receipts = proof
        .entries()
        .into_iter()
        .filter(|s| s.starts_with("receipt:"))
        .collect::<Vec<_>>();
    assert_eq!(
        receipts,
        vec!["receipt:a:Succeeded", "receipt:b:Succeeded"],
        "all factual receipts must be sealed BEFORE calling the first post-read hook"
    );
}

#[tokio::test]
async fn sixteen_model_selected_reads_really_overlap_under_default_ceiling() {
    let barrier = Arc::new(Barrier::new(16));
    let labels = [
        "read00", "read01", "read02", "read03", "read04", "read05", "read06", "read07", "read08",
        "read09", "read10", "read11", "read12", "read13", "read14", "read15",
    ];
    let (mut agent, proof, requests) = setup(Config {
        names: labels
            .iter()
            .map(|label| {
                (
                    *label,
                    ToolEffect::Read,
                    Behavior::Barrier(barrier.clone(), Duration::ZERO),
                )
            })
            .collect(),
        parallel: 16,
        timeout: Duration::from_secs(2),
        fail_intent: None,
        fail_receipt: None,
    });
    let turn = tokio::time::timeout(Duration::from_secs(3), prompt(&mut agent))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    assert_eq!(proof.max_active.load(Ordering::SeqCst), 16);
    assert_eq!(proof.effects.load(Ordering::SeqCst), 16);
    verify_context(&requests, &labels);
    assert!(agent.portable_trace().contains(&Event::ReadWaveStarted(16)));
    let entries = proof.entries();
    let first = entries
        .iter()
        .position(|entry| entry.starts_with("effect:"))
        .unwrap();
    assert_eq!(
        entries[..first]
            .iter()
            .filter(|entry| entry.starts_with("intent:"))
            .count(),
        16
    );
    assert_eq!(
        entries
            .iter()
            .filter(|entry| entry.starts_with("receipt:"))
            .count(),
        16
    );
}
#[tokio::test]
async fn two_model_selected_bash_process_calls_overlap_only_before_a_write_barrier() {
    let barrier = Arc::new(Barrier::new(2));
    let (mut agent, proof, requests) = setup(Config {
        names: vec![
            (
                "bash",
                ToolEffect::Process,
                Behavior::Barrier(barrier.clone(), Duration::ZERO),
            ),
            (
                "bash",
                ToolEffect::Process,
                Behavior::Barrier(barrier, Duration::ZERO),
            ),
            ("mut", ToolEffect::Write, Behavior::Immediate),
        ],
        parallel: 16,
        timeout: Duration::from_secs(2),
        fail_intent: None,
        fail_receipt: None,
    });
    let turn = tokio::time::timeout(Duration::from_secs(3), prompt(&mut agent))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    assert_eq!(proof.max_active.load(Ordering::SeqCst), 2);
    assert!(agent.portable_trace().contains(&Event::BashWaveStarted(2)));
    assert_eq!(turn.tool_records[0].effect, ToolEffect::Process);
    assert_eq!(turn.tool_records[1].effect, ToolEffect::Process);
    verify_context(&requests, &["bash", "bash", "mut"]);
    let log = proof.entries();
    assert!(
        log.iter()
            .position(|entry| entry == "receipt:bash:Succeeded")
            .unwrap()
            < log.iter().position(|entry| entry == "effect:mut").unwrap()
    );
}
#[tokio::test]
async fn host_bash_restriction_forces_serial_even_when_model_requests_parallel() {
    let (mut agent, proof, requests) = setup(Config {
        names: vec![
            ("bash", ToolEffect::Process, Behavior::Immediate),
            ("bash", ToolEffect::Process, Behavior::Immediate),
        ],
        parallel: 16,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: None,
    });
    agent.set_parallel_bash(false, 16).unwrap();
    let turn = prompt(&mut agent).await.unwrap();
    assert_eq!(turn.outcome, Outcome::Completed);
    assert_eq!(proof.max_active.load(Ordering::SeqCst), 1);
    assert!(!agent
        .portable_trace()
        .iter()
        .any(|e| matches!(e, Event::BashWaveStarted(_))));
    assert_eq!(proof.writes.load(Ordering::SeqCst), 2);
    verify_context(&requests, &["bash", "bash"]);
}

#[tokio::test]
async fn model_declines_parallel_reads_even_when_host_ceiling_is_sixteen() {
    let (mut agent, proof, requests) = setup(Config {
        names: vec![
            ("a", ToolEffect::Read, Behavior::Immediate),
            ("b", ToolEffect::Read, Behavior::Immediate),
        ],
        parallel: 16,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: None,
    });
    proof.model_parallel.store(false, Ordering::SeqCst);
    assert_eq!(
        prompt(&mut agent).await.unwrap().outcome,
        Outcome::Completed
    );
    assert_eq!(proof.max_active.load(Ordering::SeqCst), 1);
    assert!(!agent
        .portable_trace()
        .iter()
        .any(|e| matches!(e, Event::ReadWaveStarted(_))));
    verify_context(&requests, &["a", "b"]);
}
#[tokio::test]
async fn model_declines_parallel_bash_even_when_granted_and_host_allows() {
    let (mut agent, proof, requests) = setup(Config {
        names: vec![
            ("bash", ToolEffect::Process, Behavior::Immediate),
            ("bash", ToolEffect::Process, Behavior::Immediate),
        ],
        parallel: 16,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: None,
    });
    proof.model_parallel.store(false, Ordering::SeqCst);
    assert_eq!(
        prompt(&mut agent).await.unwrap().outcome,
        Outcome::Completed
    );
    assert_eq!(proof.max_active.load(Ordering::SeqCst), 1);
    assert!(!agent
        .portable_trace()
        .iter()
        .any(|e| matches!(e, Event::BashWaveStarted(_))));
    verify_context(&requests, &["bash", "bash"]);
}
#[tokio::test]
async fn failed_model_selected_bash_wave_remains_uncertain_and_never_replays() {
    let (mut agent, proof, requests) = setup(Config {
        names: vec![
            ("bash", ToolEffect::Process, Behavior::Fail),
            ("bash", ToolEffect::Process, Behavior::Fail),
        ],
        parallel: 16,
        timeout: Duration::from_secs(1),
        fail_intent: None,
        fail_receipt: None,
    });
    let turn = prompt(&mut agent).await.unwrap();
    assert_eq!(turn.outcome, Outcome::Failed);
    assert!(
        turn.needs_reconciliation,
        "Process intents must remain unsafe after failed parallel execution"
    );
    assert_eq!(turn.tool_records.len(), 2);
    assert!(turn
        .tool_records
        .iter()
        .all(|r| r.effect == ToolEffect::Process));
    assert!(turn
        .tool_records
        .iter()
        .all(|r| r.status == ToolStatus::Interrupted));
    assert_eq!(
        requests.lock().unwrap().len(),
        1,
        "no partial Process output can leak"
    );
    assert!(agent.needs_reconciliation());
    let before = proof.effects.load(Ordering::SeqCst);
    assert!(agent.prompt("retry").await.is_err());
    assert_eq!(proof.effects.load(Ordering::SeqCst), before);
}

#[tokio::test]
async fn sixteen_large_model_selected_outputs_truncate_but_keep_complete_ordered_batch() {
    let labels = [
        "large00", "large01", "large02", "large03", "large04", "large05", "large06", "large07",
        "large08", "large09", "large10", "large11", "large12", "large13", "large14", "large15",
    ];
    let (mut agent, proof, requests) = setup(Config {
        names: labels
            .iter()
            .map(|label| (*label, ToolEffect::Read, Behavior::BigOutput(128 * 1024)))
            .collect(),
        parallel: 16,
        timeout: Duration::from_secs(2),
        fail_intent: None,
        fail_receipt: None,
    });
    let turn = tokio::time::timeout(Duration::from_secs(3), prompt(&mut agent))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    assert_eq!(turn.tool_records.len(), 16);
    assert!(turn.tool_records.iter().all(|r| r
        .output
        .as_ref()
        .is_some_and(|o| o.truncated && o.content.len() < 128 * 1024)));
    assert_eq!(proof.effects.load(Ordering::SeqCst), 16);
    assert!(
        turn.context_messages
            .iter()
            .map(Message::context_bytes)
            .sum::<usize>()
            <= aw_agent_core::limits::MAX_CONTEXT_BYTES
    );
    let continuations = requests.lock().unwrap();
    assert_eq!(continuations.len(), 2);
    let tools = continuations[1]
        .iter()
        .filter(|msg| msg.role == Role::Tool)
        .collect::<Vec<_>>();
    assert_eq!(tools.len(), 16);
    assert!(tools
        .iter()
        .all(|msg| msg.content.ends_with("[output truncated]")));
    for (i, msg) in tools.iter().enumerate() {
        assert_eq!(
            msg.tool_call_id.as_deref(),
            Some(format!("call_{i}").as_str())
        );
    }
}

// Direct journal with a single open Run. Each transaction observes the same
// owner row; only the tests can stop between seal, claim and admission.
mod exchange {
    use super::*;
    use aw_agent_core::journal::exchange::*;
    use tokio::{sync::Notify, time::Instant};

    #[derive(Default)]
    struct Row {
        entries: Vec<JournalEntry>,
        seal: Option<(ExchangeBinding, TurnRecord, Instant)>,
        consumed: Option<ExchangeBinding>,
        starts: usize,
        planned: usize,
        begins: usize,
        finishes: usize,
    }
    #[derive(Default)]
    struct Owner {
        row: Mutex<Row>,
        sealed: Notify,
        release: Notify,
        interrupt: bool,
        lose_admission: bool,
    }
    const STALE: Error = Error::Denied("stale exchange");
    impl ExchangeJournal for Owner {
        fn head(&self, turn: u64) -> Result<[u8; 32]> {
            if turn != 1 {
                return Err(STALE);
            }
            Ok([7; 32])
        }
        fn inspect(&self, _: u64) -> JournalFuture<'_, ExchangeStatus> {
            Box::pin(async move {
                let row = self.row.lock().unwrap();
                Ok(match &row.seal {
                    Some((b, _, _)) if b.epoch() == 1 => {
                        ExchangeStatus::Sealed(b.reference().clone())
                    }
                    Some(_) => ExchangeStatus::Claimed,
                    None if row.consumed.is_some() => ExchangeStatus::Advanced,
                    None => ExchangeStatus::Unavailable,
                })
            })
        }
        fn complete<'a>(&'a self, next: CompletedReads<'a>) -> JournalFuture<'a, ExchangeBinding> {
            Box::pin(async move {
                let binding =
                    ExchangeBinding::new(next.reference.clone(), "owner".into(), 1, "live".into())?;
                {
                    let mut row = self.row.lock().unwrap();
                    let mut entries = row.entries.clone();
                    entries.push(next.receipt()?);
                    next.verify(&entries)?;
                    row.entries = entries;
                    assert_eq!(row.starts, 1);
                    assert_eq!(next.reference.next_round, 2);
                    assert_eq!(next.reference.next_ordinal, 2);
                    assert!(next.verify(&row.entries[..row.entries.len() - 1]).is_err());
                    row.seal = Some((binding.clone(), next.prefix.clone(), next.deadline));
                }
                self.sealed.notify_one();
                if self.interrupt {
                    self.release.notified().await;
                }
                Ok(binding)
            })
        }
        fn claim<'a>(
            &'a self,
            expected: &'a Checkpoint,
            operation: &'a str,
        ) -> JournalFuture<'a, ClaimedExchange> {
            Box::pin(async move {
                let claim = {
                    let mut row = self.row.lock().unwrap();
                    let (current, turn, deadline) = row.seal.as_ref().ok_or(STALE)?;
                    if current.epoch() != 1 || current.reference() != expected {
                        return Err(STALE);
                    }
                    let binding = ExchangeBinding::new(
                        expected.clone(),
                        "owner".into(),
                        2,
                        operation.into(),
                    )?;
                    let claim = ClaimedExchange::new(
                        binding.clone(),
                        turn.clone(),
                        Default::default(),
                        *deadline,
                        &row.entries,
                    )?;
                    row.seal.as_mut().unwrap().0 = binding;
                    claim
                };
                // A durable claim can precede delivery of its acknowledgement.
                tokio::task::yield_now().await;
                Ok(claim)
            })
        }
        fn revalidate(&self, binding: &ExchangeBinding) -> Result<()> {
            (self.row.lock().unwrap().consumed.as_ref() == Some(binding))
                .then_some(())
                .ok_or(STALE)
        }
    }
    impl RequestJournal for Owner {
        fn start_planned_invocation<'a>(
            &'a self,
            plan: InvocationPlan<'a>,
        ) -> JournalFuture<'a, JournalAppend> {
            let id = plan.context().turn_id;
            let ordinal = plan.start().ordinal();
            assert_eq!(plan.start().exchange().is_some(), ordinal == 2);
            let history = plan.request().messages();
            assert_eq!(
                history.iter().filter(|m| m.role == Role::Tool).count(),
                if ordinal == 1 { 0 } else { 2 }
            );
            self.row.lock().unwrap().planned += 1;
            self.start_invocation(id, plan.into_start())
        }
    }
    impl TurnJournal for Owner {
        fn exchanges(&self) -> Option<&dyn ExchangeJournal> {
            Some(self)
        }
        fn invocation_scope(&self) -> Result<Option<InvocationScope>> {
            Ok(Some(InvocationScope {
                session_id: "session".into(),
                branch_id: "main".into(),
            }))
        }
        fn owner_incarnation(&self) -> Option<&str> {
            Some("owner")
        }
        fn begin(&self, input: TurnAdmission) -> JournalFuture<'_, AdmittedInputSource> {
            Box::pin(async move {
                let (_, source) = input.into_plain()?;
                let mut row = self.row.lock().unwrap();
                if row.begins != 0 {
                    return Err(STALE);
                }
                row.begins += 1;
                Ok(source.into())
            })
        }
        fn start_invocation(
            &self,
            id: u64,
            start: InvocationStart,
        ) -> JournalFuture<'_, JournalAppend> {
            Box::pin(async move {
                let mut row = self.row.lock().unwrap();
                if row.starts != 0 {
                    let (binding, _, _) = row.seal.as_ref().ok_or(STALE)?;
                    if Some(binding) != start.exchange()
                        || binding.reference().turn != id
                        || binding.reference().next_ordinal != start.ordinal()
                    {
                        return Err(STALE);
                    }
                    row.consumed = Some(row.seal.take().unwrap().0);
                }
                row.starts += 1;
                if let Some(admission) = start.managed_admission() {
                    row.entries.push(JournalEntry::ModelInvocationAdmitted {
                        admission: admission.clone(),
                    });
                }
                row.entries.push(start.into_entry());
                if self.lose_admission && row.starts == 2 {
                    return Err(Error::Storage("lost acknowledgement"));
                }
                Ok(JournalAppend::Committed)
            })
        }
        fn append<'a>(&'a self, _: u64, entry: JournalEntry) -> JournalFuture<'a, ()> {
            Box::pin(async move {
                self.row.lock().unwrap().entries.push(entry);
                Ok(())
            })
        }
        fn finish<'a>(&'a self, _: TurnSettlement<'a>) -> JournalFuture<'a, ()> {
            Box::pin(async move {
                self.row.lock().unwrap().finishes += 1;
                Ok(())
            })
        }
        fn acknowledge(&self, _: String) -> JournalFuture<'_, ()> {
            Box::pin(async { Err(STALE) })
        }
    }
    struct Projected(Script);
    impl Provider for Projected {
        fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
            intent.text(true)
        }
        fn retry_projection(&self, _: RetryKind, request: &ModelRequest<'_>) -> Option<[u8; 32]> {
            Message::public_digest(request.messages()).ok()
        }
        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            call.revalidate().unwrap();
            self.0.invoke(call, out)
        }
    }
    fn open(
        owner: &Arc<Owner>,
        proof: &Arc<Proof>,
        requests: &Requests,
        behavior: Behavior,
    ) -> Result<Agent> {
        let mut policy = ToolPolicy::default();
        policy.permit_host(PrincipalId::new("local")?, "lookup", &ToolEffect::Read)?;
        let mut agent = Agent::builder()
            .model(
                Arc::new(Projected(Script {
                    names: vec![("lookup".into(), ToolEffect::Read); 2],
                    requests: requests.clone(),
                    proof: proof.clone(),
                })),
                AgentOptions::new("p", "m"),
            )
            .tool_policy(policy)
            .versioned_tool(
                Arc::new(FixtureTool {
                    name: "lookup".into(),
                    effect: ToolEffect::Read,
                    behavior,
                    proof: proof.clone(),
                }),
                ComponentVersion::new("lookup-v1", 1)?,
            )
            .build()?;
        agent.load_history(HistoryState::default(), Some(owner.clone()))?;
        Ok(agent)
    }

    #[tokio::test]
    async fn managed_claim_keeps_the_followup_and_consumes_one_planned_successor() -> Result<()> {
        use aw_agent_core::{control::AgentSessionController, runtime::*};
        use aw_agent_kernel::capability::{Effect, SourceKind};
        use std::num::NonZeroU64;
        let principal = PrincipalId::new("local")?;
        let key = RuntimeKey {
            id: NonZeroU64::MIN,
            generation: NonZeroU64::MIN,
        };
        let mut runtime = HostRuntime::new(principal.clone(), "local", key, 4, 2)?;
        let actor = runtime.bind_agent(
            &principal,
            SessionBinding::from_trusted_host("session", None)?,
            None,
            EnvelopeSpec {
                actor: "local".into(),
                site: "local".into(),
                revision: 1,
                access: Access::ReadWrite,
                network: Network::Deny,
                process: false,
                tty: false,
                microphone: false,
                speaker: false,
                budget: Budget {
                    max_model_rounds: 8,
                    max_tool_calls: 128,
                    max_children: 1,
                    max_depth: 1,
                    max_output_bytes: 524288,
                },
                grants: vec![ExactGrant {
                    name: "lookup".into(),
                    kind: SourceKind::Host,
                    source: "trusted-host".into(),
                    source_epoch: 1,
                    effect: Effect::Read,
                }],
            },
            "root",
        )?;
        runtime.record_state(&principal, actor, None, ActorState::Running)?;
        let controller =
            AgentSessionController::new(Arc::new(Mutex::new(runtime)), principal, actor, None)?;
        for (id, text) in [(1, "parallel"), (2, "later")] {
            controller.send(
                ActorMessage {
                    id,
                    from: actor,
                    to: actor,
                    kind: MessageKind::Input,
                    priority: 0,
                    turn: TurnTarget::Auto,
                    source_sequence: id,
                    payload: text.into(),
                    content_type: runtime::ContentType::Text,
                },
                1,
            )?;
        }
        let owner = Arc::new(Owner {
            interrupt: true,
            ..Default::default()
        });
        let proof = Arc::new(Proof::default());
        let requests = Requests::default();
        proof.model_parallel.store(true, Ordering::SeqCst);
        let mut agent = open(&owner, &proof, &requests, Behavior::Immediate)?;
        agent.load_history_with_requests(HistoryState::default(), owner.clone())?;
        let selected = agent.default_selection()?;
        let admitted = AtomicUsize::new(0);
        let mut session = controller.attach(agent, SessionJournal::Attached, |message, id| {
            assert_eq!((message.id, id), (1, 1));
            admitted.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })?;
        tokio::select! {
            t=session.turn(&selected).run_next()=>panic!("expected atomic cut: {t:?}"),
            _=owner.sealed.notified()=>{assert!(controller.admit_authority_steer(1,"s1","not eligible").is_err())}
        }
        let checkpoint = owner.checkpoint(1).await?;
        assert!(checkpoint.input.is_some());
        let mut direct = open(&owner, &proof, &requests, Behavior::Immediate)?;
        let direct_selection = direct.default_selection()?;
        assert!(direct
            .turn(&direct_selection)
            .resume(&checkpoint, "wrong-owner")
            .await
            .is_err());
        let mut replacement = controller.attach(direct, SessionJournal::Attached, |_, _| Ok(()))?;
        assert!(replacement
            .turn(&direct_selection)
            .resume(&checkpoint, "rebound")
            .await
            .is_err());
        let turn = session
            .turn(&selected)
            .resume(&checkpoint, "continue")
            .await?;
        assert_eq!(turn.record().outcome, Outcome::Completed);
        assert_eq!(controller.pending()?, 1);
        assert_eq!(admitted.load(Ordering::SeqCst), 1);
        assert_eq!(
            owner
                .row
                .lock()
                .unwrap()
                .entries
                .iter()
                .filter(|e| matches!(e, JournalEntry::ModelInvocationAdmitted { .. }))
                .count(),
            2
        );
        assert_eq!(proof.effects.load(Ordering::SeqCst), 2);
        let row = owner.row.lock().unwrap();
        assert_eq!(
            (row.begins, row.planned, row.starts, row.finishes),
            (1, 2, 2, 1)
        );
        assert_eq!(
            row.entries
                .iter()
                .filter(|e| matches!(e, JournalEntry::AuthoritySegmentStarted { .. }))
                .count(),
            1
        );
        Ok(())
    }

    #[tokio::test]
    async fn sealed_reads_have_one_successor_even_across_owner_loss() -> Result<()> {
        let mut live = None;
        for (interrupt, lose_admission) in [(false, false), (true, false), (true, true)] {
            let owner = Arc::new(Owner {
                interrupt,
                lose_admission,
                ..Default::default()
            });
            let proof = Arc::new(Proof::default());
            let requests = Requests::default();
            let mut agent = open(&owner, &proof, &requests, Behavior::Immediate)?;
            let original = prompt(&mut agent);
            tokio::pin!(original);
            if !interrupt {
                let turn = original.await?;
                assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
                live = Some(turn);
            } else {
                tokio::select! {
                    t=&mut original=>panic!("expected seal: {t:?}"),
                    _=owner.sealed.notified()=>{}
                }
                let reference = owner.checkpoint(1).await?;
                let mut fresh = open(&owner, &proof, &requests, Behavior::Immediate)?;
                let selected = fresh.default_selection()?;
                let cancel = CancellationToken::new();
                cancel.cancel();
                assert!(fresh
                    .turn(&selected)
                    .cancel_on(&cancel)
                    .resume(&reference, "restart")
                    .await
                    .is_err());
                let result = fresh
                    .turn(&selected)
                    .on_event(|e| {
                        assert!(!matches!(
                            e,
                            AgentEvent::Started { .. }
                                | AgentEvent::ToolStarted { .. }
                                | AgentEvent::ToolFinished { .. }
                        ));
                        Ok(())
                    })
                    .resume(&reference, "restart")
                    .await;
                if lose_admission {
                    assert!(result.is_err())
                } else {
                    assert_eq!(result?.record(), live.as_ref().unwrap())
                }
                assert_eq!(owner.inspect(1).await?, ExchangeStatus::Advanced);
                let mut other = open(&owner, &proof, &requests, Behavior::Immediate)?;
                let selected = other.default_selection()?;
                assert!(other
                    .turn(&selected)
                    .resume(&reference, "restart")
                    .await
                    .is_err());
                owner.release.notify_one();
                assert!(original.await.is_err());
            }
            let row = owner.row.lock().unwrap();
            assert_eq!(
                (row.begins, row.starts, row.finishes),
                (1, 2, usize::from(!lose_admission))
            );
            assert_eq!(proof.effects.load(Ordering::SeqCst), 2);
            assert_eq!(
                proof.provider_calls.load(Ordering::SeqCst),
                if lose_admission { 1 } else { 2 }
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn losing_the_claim_ack_fences_the_caller_without_repeating_reads() -> Result<()> {
        let owner = Arc::new(Owner {
            interrupt: true,
            ..Default::default()
        });
        let proof = Arc::new(Proof::default());
        let requests = Requests::default();
        let mut original = open(&owner, &proof, &requests, Behavior::Immediate)?;
        tokio::select! {
            t=prompt(&mut original)=>panic!("expected seal: {t:?}"),
            _=owner.sealed.notified()=>{}
        }
        let checkpoint = owner.checkpoint(1).await?;
        let mut next = open(&owner, &proof, &requests, Behavior::Immediate)?;
        let selected = next.default_selection()?;
        let resume = next.turn(&selected).resume(&checkpoint, "restart");
        assert!(futures_util::FutureExt::now_or_never(resume).is_none());
        assert_eq!(owner.inspect(1).await?, ExchangeStatus::Claimed);
        assert!(next.needs_reconciliation());
        assert!(prompt(&mut next).await.is_err());
        assert!(owner.claim(&checkpoint, "restart").await.is_err());
        assert_eq!(proof.effects.load(Ordering::SeqCst), 2);
        assert_eq!(proof.provider_calls.load(Ordering::SeqCst), 1);
        Ok(())
    }

    #[tokio::test]
    async fn unsuccessful_reads_settle_without_opening_a_claim() -> Result<()> {
        let owner = Arc::new(Owner::default());
        let mut agent = open(
            &owner,
            &Arc::default(),
            &Requests::default(),
            Behavior::ErrorOutput,
        )?;
        let turn = prompt(&mut agent).await?;
        assert_eq!(turn.outcome, Outcome::Failed);
        assert!(!agent.needs_reconciliation());
        let row = owner.row.lock().unwrap();
        assert_eq!((row.starts, row.finishes), (1, 1));
        assert!(row.seal.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn revoked_read_cannot_disclose_or_rearm_the_group() -> Result<()> {
        let owner = Arc::new(Owner {
            interrupt: true,
            ..Default::default()
        });
        let proof = Arc::new(Proof::default());
        let requests = Requests::default();
        let mut agent = open(&owner, &proof, &requests, Behavior::Immediate)?;
        tokio::select! {
            t=prompt(&mut agent)=>panic!("expected seal: {t:?}"),
            _=owner.sealed.notified()=>{}
        }
        let ExchangeStatus::Sealed(reference) = owner.inspect(1).await? else {
            panic!()
        };
        let mut fresh = open(&owner, &proof, &requests, Behavior::Immediate)?;
        let selected = fresh.default_selection()?;
        fresh.revoke_registered_source_tool(
            &PrincipalId::new("local")?,
            "lookup",
            &ToolSource::trusted_host(),
        )?;
        assert!(fresh
            .turn(&selected)
            .resume(&reference, "restart")
            .await
            .is_err());
        assert!(fresh.needs_reconciliation());
        assert_eq!(owner.inspect(1).await?, ExchangeStatus::Claimed);
        assert!(owner.claim(&reference, "restart").await.is_err());
        assert_eq!(proof.effects.load(Ordering::SeqCst), 2);
        assert_eq!(proof.provider_calls.load(Ordering::SeqCst), 1);
        Ok(())
    }
}
use std::future::IntoFuture;
