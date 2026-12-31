//! Actual Rust/duplex tests, requiring a compiler. These are NOT substituted by
//! the independent Python wire/ledger probes in the source-candidate evidence.
use crate::{
    protocol::{
        self, Authenticator, Event, Failure, PairingKey, Receiver, Request, Sender, WireMessage,
        WireTool,
    },
    receipts::{ReceiptBook, State},
    test_support::*,
    worker::DeviceWorker,
    Result,
};
use aw_agent_core::{
    provider::target::ModelFacts, CancellationToken, CompletionMeta, Message, ModelCall,
    ModelFuture, ModelIntent, ModelOutput, ModelReply, Provider, RequestSupport, Role, ToolCall,
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::io::{DuplexStream, ReadHalf, WriteHalf};
struct Fake {
    calls: Arc<AtomicUsize>,
    kind: &'static str,
    grant_path: PathBuf,
    stop: CancellationToken,
}
impl Provider for Fake {
    fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
        if self.kind == "cancel-on-support" {
            self.stop.cancel();
        }
        if self.kind == "revoke-on-support" {
            std::fs::remove_file(&self.grant_path).unwrap();
            return intent.text(true);
        }
        intent.text(matches!(
            self.kind,
            "tools" | "model-denied" | "revoke-on-metadata"
        ))
    }

    fn recorded_inference(&self, model: &str) -> Result<Option<ModelFacts>> {
        assert_eq!(model, "fixture");
        assert_ne!(self.kind, "revoke-on-support", "metadata after revocation");
        if self.kind == "revoke-on-metadata" {
            std::fs::remove_file(&self.grant_path).unwrap();
        }
        if self.kind == "metadata-conflict" {
            return Err(crate::Error::Conflict("model configuration changed"));
        }
        if self.kind == "tools" {
            return Ok(Some(ModelFacts {
                supports_tools: Some(true),
                requires_tool_continuation: Some(true),
                ..Default::default()
            }));
        }
        Ok((self.kind == "model-denied").then_some(ModelFacts {
            supports_tools: Some(false),
            ..Default::default()
        }))
    }

    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        assert!(call.context().is_none());
        let messages = call.request().messages();
        let tools = call.request().tools();
        Box::pin(async move {
            let step = self.calls.fetch_add(1, Ordering::SeqCst);
            match self.kind {
                "model-denied" if messages.iter().any(|m| m.role == Role::Tool) => {
                    return Err(crate::Error::Unavailable("model rejects tool history"));
                }
                "slow" => return std::future::pending().await,
                "large" => out.text(&"x".repeat(9000))?,
                "oversized" => {
                    out.text(&"x".repeat(aw_agent_core::limits::MAX_OUTPUT_BYTES + 1))?
                }
                "tools" => {
                    assert_eq!(tools.len(), 1);
                    if step == 0 {
                        out.text("inspect")?;
                        return ModelReply::from_parts(
                            CompletionMeta {
                                finish_reason: "tool_calls".into(),
                                ..Default::default()
                            },
                            vec![read_call()],
                            Some("PRIVATE_CONTINUATION_ONLY_ON_DEVICE".into()),
                        );
                    }
                    assert!(messages.iter().any(|m| m.provider_context.as_deref()
                        == Some("PRIVATE_CONTINUATION_ONLY_ON_DEVICE")));
                    out.text("done")?;
                }
                _ => out.text("fixture ✓")?,
            }
            Ok(ModelReply::answer(Default::default()))
        })
    }
}
struct Harness {
    dir: PathBuf,
    request: Request,
    tx: Sender<WriteHalf<DuplexStream>>,
    rx: Receiver<ReadHalf<DuplexStream>>,
    calls: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<Result<()>>,
}
impl Harness {
    async fn start(kind: &'static str) -> Self {
        Self::start_custom(kind, None).await
    }
    async fn start_custom(kind: &'static str, custom: Option<(crate::Grant, Request)>) -> Self {
        let dir = private_dir();
        let (mut g, mut prepared) = match custom {
            Some((g, r)) => (g, Some(r)),
            None => (grant(), None),
        };
        if kind == "tools" {
            g.allowed_tools.insert("read".into());
        }
        crate::private::create(&dir.join("grant.json"), &serde_json::to_vec(&g).unwrap()).unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let stop = CancellationToken::new();
        let mut worker = DeviceWorker::open(
            Arc::new(Fake {
                calls: calls.clone(),
                kind,
                grant_path: dir.join("grant.json"),
                stop: stop.clone(),
            }),
            &dir.join("grant.json"),
            &dir.join("receipts.json"),
            &"11".repeat(32),
        )
        .unwrap();
        let key = Arc::new(PairingKey::from_bytes([7; 32]));
        let device_key = key.clone();
        let (mut owner, device) = tokio::io::duplex(65536);
        let task = tokio::spawn(async move { worker.run_stream(device, device_key, stop).await });
        let (hello, nonce) = protocol::owner_handshake(&mut owner, &key, g.binding.clone())
            .await
            .unwrap();
        let (read, write) = tokio::io::split(owner);
        let mut r = prepared.take().unwrap_or_else(|| request(&g));
        r.epoch = hello.epoch.clone();
        Self {
            dir,
            request: r,
            tx: Sender::new(
                write,
                Authenticator::new(key.clone(), &hello, &nonce, true).unwrap(),
            ),
            rx: Receiver::new(read, Authenticator::new(key, &hello, &nonce, true).unwrap()),
            calls,
            task,
        }
    }
    async fn events(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        loop {
            let event = tokio::time::timeout(Duration::from_secs(2), self.rx.next::<Event>())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            let done = !matches!(&event, Event::Delta { .. });
            out.push(event);
            if done {
                return out;
            }
        }
    }
    async fn assert_denied_before_reservation(&mut self) {
        self.tx.send(&self.request).await.unwrap();
        let events = self.events().await;
        let ledger = ReceiptBook::inspect(&self.dir.join("receipts.json")).unwrap();
        assert_eq!(
            (self.calls.load(Ordering::SeqCst), ledger.receipts.len()),
            (0, 0),
            "{events:?}"
        );
        assert!(matches!(
            events.last(),
            Some(Event::Failed {
                code: Failure::Denied,
                ..
            })
        ));
    }
    async fn close(self) {
        let Self {
            dir, tx, rx, task, ..
        } = self;
        drop(tx);
        drop(rx);
        tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .unwrap()
            .unwrap()
            .unwrap_err();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
#[tokio::test]
async fn exact_model_round_then_duplicate_is_not_reexecuted() {
    let mut h = Harness::start("text").await;
    h.tx.send(&h.request).await.unwrap();
    let events = h.events().await;
    assert!(matches!(events.last(), Some(Event::Finished { .. })));
    assert!(events
        .iter()
        .any(|e| matches!(e,Event::Delta{text,..} if text=="fixture ✓")));
    h.tx.send(&h.request).await.unwrap();
    assert!(matches!(
        h.events().await.last(),
        Some(Event::Failed {
            code: Failure::AlreadyAttempted,
            ..
        })
    ));
    assert_eq!(h.calls.load(Ordering::SeqCst), 1);
    h.close().await;
}
#[tokio::test]
async fn unauthorized_model_is_denied_before_inference() {
    let mut h = Harness::start("text").await;
    h.request.context.identity.model = "not-granted".into();
    h.tx.send(&h.request).await.unwrap();
    assert!(matches!(
        h.events().await.last(),
        Some(Event::Failed {
            code: Failure::Denied,
            ..
        })
    ));
    assert_eq!(h.calls.load(Ordering::SeqCst), 0);
    h.close().await;
}
#[tokio::test]
async fn cross_session_denied_before_any_local_secret_use() {
    let mut h = Harness::start("text").await;
    h.request.context.scope.as_mut().unwrap().session_id = "s_foreign".into();
    h.request.id = Request::identity(&h.request.context).unwrap();
    h.tx.send(&h.request).await.unwrap();
    assert!(matches!(
        h.events().await.last(),
        Some(Event::Failed {
            code: Failure::Denied,
            ..
        })
    ));
    assert_eq!(h.calls.load(Ordering::SeqCst), 0);
    h.close().await;
}
#[tokio::test]
async fn visible_output_limit_is_not_a_success() {
    for kind in ["large", "oversized"] {
        let mut h = Harness::start(kind).await;
        h.tx.send(&h.request).await.unwrap();
        assert!(matches!(
            h.events().await.last(),
            Some(Event::Failed {
                code: Failure::Limit,
                ..
            })
        ));
        assert_eq!(
            ReceiptBook::inspect(&h.dir.join("receipts.json"))
                .unwrap()
                .receipts[&h.request.id]
                .state,
            State::Failed
        );
        h.close().await;
    }
}
#[tokio::test]
async fn owner_disconnect_records_uncertainty_and_drops_future() {
    let h = Harness::start("slow").await;
    let Harness {
        dir,
        request,
        mut tx,
        rx,
        calls,
        task,
        ..
    } = h;
    tx.send(&request).await.unwrap();
    for _ in 0..100 {
        if calls.load(Ordering::SeqCst) > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    drop(tx);
    drop(rx);
    assert!(tokio::time::timeout(Duration::from_secs(2), task)
        .await
        .unwrap()
        .unwrap()
        .is_err());
    assert_eq!(
        ReceiptBook::inspect(&dir.join("receipts.json"))
            .unwrap()
            .receipts[&request.id]
            .state,
        State::Interrupted
    );
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn worker_requires_the_grant_used_to_configure_the_provider() -> Result<()> {
    let dir = private_dir();
    let path = dir.join("grant.json");
    let receipts = dir.join("receipts.json");
    let mut consent = grant();
    let configured = protocol::digest(&consent)?;
    consent.max_output_tokens /= 2;
    crate::private::create(&path, &serde_json::to_vec(&consent).unwrap())?;
    let profile = "11".repeat(32);
    let provider = Arc::new(Fake {
        calls: Arc::default(),
        kind: "text",
        grant_path: path.clone(),
        stop: CancellationToken::new(),
    });
    let open = |expected: &str| {
        DeviceWorker::open_pinned(provider.clone(), &path, &receipts, &profile, expected)
    };
    assert!(matches!(open(&configured), Err(crate::Error::Denied(_))));
    assert!(!receipts.exists() && !receipts.with_extension("device-lock").exists());

    let (_, current) = crate::Grant::load(&path)?;
    let worker = open(&current)?;
    let ledger = worker.receipts().summary();
    assert_eq!(ledger.grant_digest, current);
    assert_eq!(ledger.profile_digest, profile);
    drop(worker);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[tokio::test]
async fn deleting_grant_stops_future_processing() {
    let mut h = Harness::start("slow").await;
    h.tx.send(&h.request).await.unwrap();
    for _ in 0..100 {
        if h.calls.load(Ordering::SeqCst) > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    std::fs::remove_file(h.dir.join("grant.json")).unwrap();
    let Harness {
        dir, tx, rx, task, ..
    } = h;
    assert!(tokio::time::timeout(Duration::from_secs(2), task)
        .await
        .unwrap()
        .unwrap()
        .is_err());
    drop(tx);
    drop(rx);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn cancellation_during_preflight_does_not_spend_a_reservation() {
    let mut h = Harness::start("cancel-on-support").await;
    h.tx.send(&h.request).await.unwrap();
    let frame = tokio::time::timeout(Duration::from_secs(2), h.rx.next::<Event>()).await;
    assert!(matches!(frame, Ok(Ok(None))));
    let ledger = ReceiptBook::inspect(&h.dir.join("receipts.json")).unwrap();
    assert!(ledger.receipts.is_empty());
    assert_eq!(h.calls.load(Ordering::SeqCst), 0);
    h.close().await;
}

#[tokio::test]
async fn revocation_during_tool_admission_closes_before_reservation() {
    for kind in ["revoke-on-support", "revoke-on-metadata"] {
        let mut g = grant();
        g.allowed_tools.insert("read".into());
        let mut request = request(&g);
        request.tools.push(read_schema());
        let mut h = Harness::start_custom(kind, Some((g, request))).await;
        h.tx.send(&h.request).await.unwrap();
        let frame = tokio::time::timeout(Duration::from_secs(2), h.rx.next::<Event>()).await;
        let ledger = ReceiptBook::inspect(&h.dir.join("receipts.json")).unwrap();
        let counts = (h.calls.load(Ordering::SeqCst), ledger.receipts.len());
        assert!(!h.dir.join("grant.json").exists());
        h.close().await;
        assert_eq!(counts, (0, 0), "{kind}: {frame:?}");
        assert!(matches!(frame, Ok(Ok(None))), "{kind}: {frame:?}");
    }
}

fn read_schema() -> WireTool {
    WireTool {
        name: "read".into(),
        description: "fixture schema, no local execution".into(),
        parameters: serde_json::json!({"type":"object"}),
        effect: aw_agent_core::ToolEffect::Read,
    }
}

fn read_call() -> ToolCall {
    ToolCall {
        id: "tool-one".into(),
        name: "read".into(),
        arguments: serde_json::json!({"path":"x"}),
    }
}

fn append_read_result(r: &mut Request, calls: Vec<ToolCall>, continuation: Option<String>) {
    r.messages.push(WireMessage {
        id: 2,
        role: Role::Assistant,
        content: "inspect".into(),
        tool_calls: calls,
        tool_call_id: None,
        name: None,
        continuation,
    });
    r.messages.push(WireMessage {
        id: 3,
        role: Role::Tool,
        content: "fixture result from OWNER tool".into(),
        tool_calls: vec![],
        tool_call_id: Some("tool-one".into()),
        name: Some("read".into()),
        continuation: None,
    });
}

#[tokio::test]
async fn model_tool_refusal_blocks_history_before_reservation() {
    // The grant and provider allow the schema, but the model does not.
    let mut g = grant();
    g.allowed_tools.insert("read".into());
    let mut r = request(&g);
    r.tools.push(read_schema());
    let mut h = Harness::start_custom("model-denied", Some((g, r))).await;
    h.assert_denied_before_reservation().await;
    h.close().await;

    let mut h = Harness::start("model-denied").await;
    append_read_result(&mut h.request, vec![read_call()], None);
    h.assert_denied_before_reservation().await;

    // No reservation: the same invocation ID still works for plain input.
    let history = h.request.messages.split_off(1);
    h.tx.send(&h.request).await.unwrap();
    assert!(matches!(
        h.events().await.last(),
        Some(Event::Finished { .. })
    ));
    h.request.messages.extend(history);
    h.tx.send(&h.request).await.unwrap();
    let events = h.events().await;
    assert!(
        matches!(
            events.last(),
            Some(Event::Failed {
                code: Failure::AlreadyAttempted,
                ..
            })
        ),
        "{events:?}"
    );
    assert_eq!(h.calls.load(Ordering::SeqCst), 1);
    h.close().await;

    // History is approved context, not a new schema or a tool grant.
    let mut h = Harness::start("text").await;
    append_read_result(&mut h.request, vec![read_call()], None);
    h.tx.send(&h.request).await.unwrap();
    assert!(matches!(
        h.events().await.last(),
        Some(Event::Finished { .. })
    ));
    h.close().await;
}

#[tokio::test]
async fn model_tool_metadata_conflict_is_not_an_attempt() {
    let mut h = Harness::start("metadata-conflict").await;
    append_read_result(&mut h.request, vec![read_call()], None);
    h.tx.send(&h.request).await.unwrap();
    let events = h.events().await;
    assert!(ReceiptBook::inspect(&h.dir.join("receipts.json"))
        .unwrap()
        .receipts
        .is_empty());
    assert_eq!(h.calls.load(Ordering::SeqCst), 0);
    assert!(
        matches!(
            events.last(),
            Some(Event::Failed {
                code: Failure::Provider,
                ..
            })
        ),
        "{events:?}"
    );
    h.close().await;
}

#[tokio::test]
async fn rejected_tool_batch_keeps_the_provider_receipt() {
    let mut g = grant();
    // The text fits, but the full proposal does not.
    g.max_output_bytes = "inspect".len();
    let mut r = request(&g);
    r.tools.push(read_schema());
    let mut h = Harness::start_custom("tools", Some((g, r))).await;
    h.tx.send(&h.request).await.unwrap();
    assert!(matches!(
        h.events().await.last(),
        Some(Event::Failed {
            code: Failure::Limit,
            ..
        })
    ));
    let ledger = ReceiptBook::inspect(&h.dir.join("receipts.json")).unwrap();
    let receipt = &ledger.receipts[&h.request.id];
    assert_eq!(receipt.state, State::Failed);
    assert_eq!(receipt.meta.as_ref().unwrap().finish_reason, "tool_calls");
    h.close().await;
}

#[tokio::test]
async fn private_continuation_stays_local_across_tool_rounds() {
    let mut h = Harness::start("tools").await;
    // Historical calls require continuation even without active schemas.
    append_read_result(&mut h.request, vec![read_call()], None);
    h.assert_denied_before_reservation().await;

    // With an authorized schema, even a text-only assistant needs context.
    h.request.messages.truncate(2);
    h.request.messages[1].tool_calls.clear();
    h.request
        .messages
        .push(WireMessage::from_message(&Message::text(
            3,
            Role::User,
            "next",
        )));
    h.request.tools.push(read_schema());
    h.assert_denied_before_reservation().await;

    // Same ID and schema, now with just the initial user message.
    h.request.messages.truncate(1);
    h.tx.send(&h.request).await.unwrap();
    let first = h.events().await;
    let (calls, continuation) = match first.last().unwrap() {
        Event::Finished {
            tool_calls,
            continuation,
            ..
        } => (tool_calls.clone(), continuation.clone()),
        _ => panic!("expected tool proposal"),
    };
    assert!(!serde_json::to_string(&first)
        .unwrap()
        .contains("PRIVATE_CONTINUATION"));
    assert_eq!(calls[0].name, "read");
    h.request.context.ordinal = 2;
    h.request.id = Request::identity(&h.request.context).unwrap();
    append_read_result(&mut h.request, calls, continuation);
    h.tx.send(&h.request).await.unwrap();
    assert!(matches!(
        h.events().await.last(),
        Some(Event::Finished { .. })
    ));
    assert_eq!(h.calls.load(Ordering::SeqCst), 2);
    h.close().await;
}
#[tokio::test]
async fn modified_assistant_block_cannot_reuse_private_handle() {
    let mut h = Harness::start("tools").await;
    h.request.tools.push(WireTool {
        name: "read".into(),
        description: "fixture".into(),
        parameters: serde_json::json!({}),
        effect: aw_agent_core::ToolEffect::Read,
    });
    h.tx.send(&h.request).await.unwrap();
    let first = h.events().await;
    let token = match first.last().unwrap() {
        Event::Finished { continuation, .. } => continuation.clone(),
        _ => panic!("missing response"),
    };
    h.request.context.ordinal = 2;
    h.request.id = Request::identity(&h.request.context).unwrap();
    h.request.messages.push(WireMessage {
        id: 2,
        role: Role::Assistant,
        content: "changed".into(),
        tool_calls: vec![],
        tool_call_id: None,
        name: None,
        continuation: token,
    });
    h.tx.send(&h.request).await.unwrap();
    assert!(matches!(
        h.events().await.last(),
        Some(Event::Failed {
            code: Failure::Denied,
            ..
        })
    ));
    assert_eq!(h.calls.load(Ordering::SeqCst), 1);
    h.close().await;
}

fn summary_fixture() -> (crate::Grant, Request) {
    let mut g = grant();
    g.version = 2;
    let refs = vec![aw_agent_core::EvidenceRef {
        authority: "realm-a".into(),
        session_id: "s_source".into(),
        node_id: "n_source".into(),
        sha256: "12".repeat(32),
    }];
    let input = aw_agent_core::SummaryInput { plan_id: "cp_fixture".into(), focus: "Qualified source findings".into(),
        evidence_json: serde_json::json!({"entries": [{"text":"public fixture evidence"}], "dependencies": refs}).to_string(),
        sources: refs.clone(), max_output_bytes: 1024, timeout_seconds: 5 };
    let digest = input.digest().unwrap();
    g.allowed_summary_digests.insert(digest.clone());
    let mut r = request(&g);
    r.context.purpose = aw_agent_core::InvocationPurpose::Summary {
        operation_id: "cs_fixture".into(),
        input_sha256: digest,
        sources: refs,
    };
    r.messages = input
        .messages()
        .unwrap()
        .into_iter()
        .map(|m| WireMessage {
            id: m.id,
            role: m.role,
            content: m.content,
            tool_calls: vec![],
            tool_call_id: None,
            name: None,
            continuation: None,
        })
        .collect();
    (g, r)
}
#[tokio::test]
async fn summary_v2_worker_accepts_only_the_consented_tool_free_envelope() {
    let mut h = Harness::start_custom("text", Some(summary_fixture())).await;
    h.tx.send(&h.request).await.unwrap();
    assert!(matches!(
        h.events().await.last(),
        Some(Event::Finished { .. })
    ));
    assert_eq!(h.calls.load(Ordering::SeqCst), 1);
    h.tx.send(&h.request).await.unwrap();
    assert!(matches!(
        h.events().await.last(),
        Some(Event::Failed {
            code: Failure::AlreadyAttempted,
            ..
        })
    ));
    assert_eq!(h.calls.load(Ordering::SeqCst), 1);
    h.close().await;
}
#[tokio::test]
async fn summary_v2_worker_rejects_changed_evidence_before_provider_use() {
    let mut h = Harness::start_custom("text", Some(summary_fixture())).await;
    h.request.messages[1].content.push(' ');
    h.tx.send(&h.request).await.unwrap();
    assert!(matches!(
        h.events().await.last(),
        Some(Event::Failed { .. })
    ));
    assert_eq!(h.calls.load(Ordering::SeqCst), 0);
    h.close().await;
}
#[tokio::test]
async fn historical_invocation_cannot_start_a_device_call() {
    let mut h = Harness::start("text").await;
    let admission = format!("pa_{}", "cd".repeat(32));
    let strategy_purpose = |kind| {
        serde_json::json!({
            "kind": kind,
            "operation_id": "op_recorded",
            "input_sha256": "ab".repeat(32),
            "strategy_revision_id": "strategy_recorded"
        })
    };
    let auxiliary = |kind: &str, id: &str| {
        serde_json::json!({
            "kind": "auxiliary",
            "auxiliary_kind": kind,
            "operation_id": id,
            "input_sha256": "ab".repeat(32)
        })
    };
    for recorded in [
        strategy_purpose("planner"),
        strategy_purpose("guardian"),
        auxiliary("side", &admission),
        auxiliary("title", &admission),
    ] {
        h.request.context.purpose = serde_json::from_value(recorded).unwrap();
        h.tx.send(&h.request).await.unwrap();
        assert!(matches!(
            h.events().await.last(),
            Some(Event::Failed {
                code: Failure::Denied,
                ..
            })
        ));
    }
    assert_eq!(h.calls.load(Ordering::SeqCst), 0);
    // A denied request consumes no receipt. The same Turn/ordinal can still
    // serve a permitted side or title under the existing grant.
    for (ordinal, purpose) in [
        (1, auxiliary("side", "pa_user_authored")),
        (1, auxiliary("title", "aux_title")),
        (1, auxiliary("side", &format!("pa_{}", "AB".repeat(32)))),
        (2, auxiliary("side", &admission)),
    ] {
        h.request.context.purpose = serde_json::from_value(purpose).unwrap();
        h.request.context.ordinal = ordinal;
        h.request.id = Request::identity(&h.request.context).unwrap();
        h.tx.send(&h.request).await.unwrap();
        assert!(matches!(
            h.events().await.last(),
            Some(Event::Finished { .. })
        ));
        h.request.context.turn_id += 1;
    }
    assert_eq!(h.calls.load(Ordering::SeqCst), 4);
    h.close().await;
}
#[tokio::test]
async fn legacy_chat_grant_does_not_authorize_worker_summary() {
    let (mut g, r) = summary_fixture();
    g.version = 1;
    g.allowed_summary_digests.clear();
    let mut h = Harness::start_custom("text", Some((g, r))).await;
    h.tx.send(&h.request).await.unwrap();
    assert!(matches!(
        h.events().await.last(),
        Some(Event::Failed {
            code: Failure::Denied,
            ..
        })
    ));
    assert_eq!(h.calls.load(Ordering::SeqCst), 0);
    h.close().await;
}
