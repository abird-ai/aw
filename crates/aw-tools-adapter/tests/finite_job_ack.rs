use aw_agent_core::*;
use aw_tools::filesystem::job_manager::{OutputPosition, OutputStream};
use aw_tools_adapter::{
    configure_with_runtime,
    finite_job_ack::{FiniteJobAckThrough, FiniteJobFinish},
    finite_job_cancel::FiniteJobCancel,
    finite_job_get::FiniteJobGet,
    finite_job_read::{FiniteJobRead, JobReadEncoding},
    finite_job_send::{FiniteJobInput, FiniteJobSend},
    job_runtime::JobRuntime,
    jobs_list::JobsList,
    LocalToolOptions, ToolMode,
};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    fs,
    future::pending,
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
};

struct TempRoot(PathBuf);
impl TempRoot {
    fn new() -> Self {
        let mut bytes = [0u8; 8];
        getrandom::fill(&mut bytes).unwrap();
        let path =
            std::env::temp_dir().join(format!("aw-finite-ack-{:016x}", u64::from_le_bytes(bytes)));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct AuditJournal {
    scope: InvocationScope,
    entries: Mutex<Vec<JournalEntry>>,
    acknowledgements: Mutex<Vec<String>>,
}
impl TurnJournal for AuditJournal {
    fn invocation_scope(&self) -> Result<Option<InvocationScope>> {
        Ok(Some(self.scope.clone()))
    }
    fn begin<'a>(&'a self, _: TurnStart) -> JournalFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    fn append<'a>(&'a self, _: u64, entry: JournalEntry) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            self.entries.lock().unwrap().push(entry);
            Ok(())
        })
    }
    fn finish<'a>(&'a self, _: Turn) -> JournalFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    fn acknowledge<'a>(&'a self, note: String) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            self.acknowledgements.lock().unwrap().push(note);
            Ok(())
        })
    }
}

enum Reply {
    Batch,
    Process,
    InteractiveProcess,
    Ack,
    Finish,
    Cancel,
    Send,
    SendEof,
    List,
    Done,
}
struct Script {
    replies: Mutex<VecDeque<Reply>>,
    reference: Mutex<Option<String>>,
    calls: AtomicUsize,
}
impl Script {
    fn enqueue(&self, replies: impl IntoIterator<Item = Reply>) {
        *self.replies.lock().unwrap() = replies.into_iter().collect();
    }
}
impl Provider for Script {
    fn supports_tools(&self) -> bool {
        true
    }
    fn stream<'a>(
        &'a self,
        _: &'a [Message],
        _: &'a str,
        _: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async { Err(Error::Protocol("tool provider required")) })
    }
    fn stream_tools<'a>(
        &'a self,
        messages: &'a [Message],
        _: &'a str,
        _: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            let reply = self.replies.lock().unwrap().pop_front().unwrap();
            let (name, arguments) = match reply {
                Reply::Batch => (
                    "batch",
                    json!({"background":true,"ops":[["read",{"path":"payload.txt","numbered":false}]]}),
                ),
                Reply::Process => (
                    "bash",
                    // Flush the short retained tail at stdout EOF while the Process stays running.
                    json!({
                        "command":"printf retained; exec 1>&-; while :; do sleep 0.01; done",
                        "background":true,"timeout_secs":10
                    }),
                ),
                Reply::InteractiveProcess => (
                    "bash",
                    // Close the readiness stream so its short tail reaches the Job owner.
                    // Stdout remains open until EOF and then proves exactly-once input.
                    json!({
                        "command":"printf ready >&2; exec 2>&-; while IFS= read -r line; do printf '%s\\n' \"$line\"; done",
                        "background":true,"interactive":true,"timeout_secs":10
                    }),
                ),
                control @ (Reply::Ack
                | Reply::Finish
                | Reply::Cancel
                | Reply::Send
                | Reply::SendEof) => {
                    let (name, suffix, eof) = match control {
                        Reply::Finish => ("finish_payload", "/n:1", false),
                        Reply::Cancel => ("cancel_payload", "", false),
                        Reply::Send => ("send_payload", "", false),
                        Reply::SendEof => ("send_payload", "", true),
                        _ => ("ack_payload", "/n:1", false),
                    };
                    let mut reference = self.reference.lock().unwrap();
                    if reference.is_none() {
                        let receipt = messages
                            .iter()
                            .rev()
                            .find(|m| m.role == Role::Tool)
                            .unwrap();
                        assert!(receipt.content.contains("no-rerun"), "{}", receipt.content);
                        *reference = Some(format!(
                            "{}{suffix}",
                            receipt.content.split_whitespace().next().unwrap()
                        ));
                    }
                    let arguments = if eof {
                        json!({"ref":reference.as_deref().unwrap(),"eof":true})
                    } else {
                        json!({"ref":reference.as_deref().unwrap()})
                    };
                    (name, arguments)
                }
                Reply::List => ("list_payload", json!({})),
                Reply::Done => {
                    sink("done")?;
                    return Ok(ModelReply {
                        meta: CompletionMeta {
                            finish_reason: "stop".into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    });
                }
            };
            let ordinal = self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(ModelReply {
                meta: CompletionMeta {
                    finish_reason: "tool_calls".into(),
                    ..Default::default()
                },
                tool_calls: vec![ToolCall {
                    id: format!("native-ack-{ordinal}"),
                    name: name.into(),
                    arguments,
                }],
                ..Default::default()
            })
        })
    }
}

struct NativeAck {
    runtime: Arc<JobRuntime>,
    journal: Arc<AuditJournal>,
    entered: Arc<AtomicUsize>,
    delivered: Arc<AtomicU64>,
    context: Arc<Mutex<Option<ToolContext>>>,
}
impl Tool for NativeAck {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "ack_payload".into(),
            description: "Acknowledge delivered Job output through its original owner".into(),
            parameters: json!({
                "type":"object",
                "properties":{"ref":{"type":"string"}},
                "required":["ref"],
                "additionalProperties":false
            }),
            effect: ToolEffect::Control,
        }
    }
    fn result_ceiling_bytes(&self) -> usize {
        512
    }
    fn validate(&self, arguments: &Value) -> Result<()> {
        if arguments
            .as_object()
            .is_some_and(|object| object.len() == 1)
            && arguments["ref"].as_str().is_some()
        {
            Ok(())
        } else {
            Err(Error::Denied("expected finite Job ref"))
        }
    }
    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            assert!(
                self.journal.entries.lock().unwrap().iter().any(|entry| {
                    matches!(entry, JournalEntry::ToolStarted { record, source: Some(_) }
                    if record.call.id == ctx.call_id && record.call.name == "ack_payload")
                }),
                "native Control must enter after original ToolStarted acknowledgment"
            );
            assert_eq!(ctx.effect, ToolEffect::Control);
            assert_eq!(ctx.result_budget_bytes, 512);
            let ordinal = self.entered.fetch_add(1, Ordering::SeqCst);
            *self.context.lock().unwrap() = Some(ctx.clone());
            let reference = arguments["ref"].as_str().unwrap();
            if ordinal == 0 {
                let page = self
                    .runtime
                    .read_finite(
                        &ctx,
                        FiniteJobRead {
                            view: Some(OutputStream::Result),
                            position: OutputPosition::Absolute(0),
                            limit: Some(4096),
                            encoding: JobReadEncoding::Base64,
                            wait_ms: 2_000,
                            ..FiniteJobRead::new(reference)
                        },
                    )
                    .await?;
                assert!(page.content.len() <= 512);
                let end: u64 = page
                    .content
                    .lines()
                    .find_map(|line| line.strip_prefix("more offset="))
                    .unwrap()
                    .parse()
                    .unwrap();
                assert!(end > 3 && end < 2400);
                self.delivered.store(end, Ordering::SeqCst);
                let host = self.runtime.host_for(&ctx)?;
                let (id, coordinate) = host.resolve_job_ref(reference)?;
                assert_eq!(coordinate, Some(1));
                let owner = host.manager().job_output_owner(&id).unwrap();
                let before = host
                    .manager()
                    .output_owner_state(&id, 1, OutputStream::Result, owner)
                    .unwrap();
                assert_eq!(before.through, 0, "read must not ACK");
                assert!(!before.acknowledged);
                let read_context = ToolContext {
                    effect: ToolEffect::Read,
                    ..ctx.clone()
                };
                assert!(matches!(
                    self.runtime.ack_finite_through(
                        &read_context,
                        FiniteJobAckThrough {
                            reference,
                            view: Some(OutputStream::Result),
                            through: end / 3,
                        },
                    ),
                    Err(Error::Denied(_))
                ));
                assert_eq!(
                    host.manager()
                        .output_owner_state(&id, 1, OutputStream::Result, owner)
                        .unwrap(),
                    before,
                    "read effect must not acknowledge even with a live ACK peer grant"
                );
                assert!(matches!(
                    self.runtime.ack_finite_through(
                        &ctx,
                        FiniteJobAckThrough {
                            reference,
                            view: Some(OutputStream::Result),
                            through: end + 1,
                        },
                    ),
                    Err(Error::Denied(_))
                ));
                assert_eq!(
                    host.manager()
                        .output_owner_state(&id, 1, OutputStream::Result, owner)
                        .unwrap(),
                    before,
                    "over-ACK must leave the original watermark unchanged"
                );
            }

            let end = self.delivered.load(Ordering::SeqCst);
            let through = match ordinal {
                0 => end / 3,
                1 => end * 2 / 3,
                _ => end,
            };
            let request = FiniteJobAckThrough {
                reference,
                view: Some(OutputStream::Result),
                through,
            };
            let receipt = self.runtime.ack_finite_through(&ctx, request)?;
            assert!(!receipt.is_error, "{}", receipt.content);
            assert!(receipt.content.len() <= 512);
            assert!(receipt.content.contains(&format!("ack={through}")));
            if ordinal == 0 {
                let replay = self.runtime.ack_finite_through(&ctx, request)?;
                assert!(replay.content.contains("unchanged"), "{}", replay.content);
            }
            Ok(receipt)
        })
    }
}

fn last_native_record(journal: &AuditJournal, name: &str) -> ToolRecord {
    journal
        .entries
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find_map(|entry| match entry {
            JournalEntry::ToolFinished { record } if record.call.name == name => {
                Some(record.clone())
            }
            _ => None,
        })
        .unwrap()
}

#[tokio::test]
async fn admitted_native_ack_uses_original_credit_and_independent_control_authority() {
    let root = TempRoot::new();
    fs::write(root.0.join("payload.txt"), "secret".repeat(400)).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let journal = Arc::new(AuditJournal {
        scope: InvocationScope {
            session_id: "typed-finite-ack".into(),
            branch_id: "main".into(),
        },
        entries: Mutex::new(Vec::new()),
        acknowledgements: Mutex::new(Vec::new()),
    });
    let provider = Arc::new(Script {
        replies: Mutex::new(VecDeque::new()),
        reference: Mutex::new(None),
        calls: AtomicUsize::new(0),
    });
    provider.enqueue([Reply::Batch, Reply::Ack, Reply::Done]);
    let mut options = LocalToolOptions::new(&root.0, ToolMode::ReadOnly);
    options.limits.job_profile.read_page_default_bytes = 4096;
    options.limits.job_profile.read_page_max_bytes = 4096;
    options.limits.job_profile.read_wait_max_ms = 2_000;
    let configured = configure_with_runtime(
        Agent::builder(provider.clone(), AgentOptions::new("fixture", "model")),
        actor.clone(),
        &options,
    )
    .unwrap();
    let runtime = configured.job_runtime.unwrap();
    let entered = Arc::new(AtomicUsize::new(0));
    let delivered = Arc::new(AtomicU64::new(0));
    let context = Arc::new(Mutex::new(None));
    let mut agent = configured
        .builder
        .tool(NativeAck {
            runtime: runtime.clone(),
            journal: journal.clone(),
            entered: entered.clone(),
            delivered: delivered.clone(),
            context: context.clone(),
        })
        .build()
        .unwrap();
    agent
        .permit_registered_host_tool(actor.clone(), "ack_payload")
        .unwrap();
    agent
        .load_history(HistoryState::default(), Some(journal.clone()))
        .unwrap();
    agent
        .bind_execution_owner(
            AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:acker",
                &journal.scope.session_id,
                &journal.scope.branch_id,
            )
            .unwrap(),
        )
        .unwrap();

    agent
        .prompt("acknowledge delivered result", pending::<()>(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 1);
    let end = delivered.load(Ordering::SeqCst);
    let ctx = context.lock().unwrap().clone().unwrap();
    let host = runtime.host_for(&ctx).unwrap();
    let reference = provider.reference.lock().unwrap().clone().unwrap();
    let (id, _) = host.resolve_job_ref(&reference).unwrap();
    let owner = host.manager().job_output_owner(&id).unwrap();
    let watermark = || {
        host.manager()
            .output_owner_state(&id, 1, OutputStream::Result, owner)
            .unwrap()
            .through
    };
    assert_eq!(watermark(), end / 3);

    agent
        .revoke_registered_source_tool(&actor, "jobs_read", &ToolSource::trusted_host())
        .unwrap();
    provider.enqueue([Reply::Ack, Reply::Done]);
    agent
        .prompt(
            "ACK already-delivered bytes without a read grant",
            pending::<()>(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 2);
    assert_eq!(watermark(), end * 2 / 3);
    assert!(
        !last_native_record(&journal, "ack_payload")
            .output
            .unwrap()
            .is_error
    );

    agent
        .revoke_registered_source_tool(&actor, "jobs_ack", &ToolSource::trusted_host())
        .unwrap();
    provider.enqueue([Reply::Ack, Reply::Done]);
    let refused = agent
        .prompt(
            "wrapper grant cannot replace ACK grant",
            pending::<()>(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 3);
    assert_eq!(refused.outcome, Outcome::Failed);
    let record = last_native_record(&journal, "ack_payload");
    assert_eq!(record.status, ToolStatus::Interrupted);
    assert!(
        record.output.is_none(),
        "refusal must not fabricate a receipt"
    );
    assert_eq!(watermark(), end * 2 / 3);
    assert!(agent.needs_reconciliation());
    let inspected = "Inspected original Job owner: revoked ACK left watermark unchanged";
    agent.acknowledge_reconciliation(inspected).await.unwrap();
    assert_eq!(
        journal.acknowledgements.lock().unwrap().as_slice(),
        [inspected]
    );
    assert!(!agent.needs_reconciliation());

    agent
        .permit_registered_host_tool(actor, "jobs_ack")
        .unwrap();
    provider.enqueue([Reply::Ack, Reply::Done]);
    agent
        .prompt("fresh authorized ACK", pending::<()>(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 4);
    assert_eq!(watermark(), end);
    assert!(
        !last_native_record(&journal, "ack_payload")
            .output
            .unwrap()
            .is_error
    );
}

struct NativeFinish {
    runtime: Arc<JobRuntime>,
    journal: Arc<AuditJournal>,
    entered: Arc<AtomicUsize>,
    context: Arc<Mutex<Option<ToolContext>>>,
}
impl Tool for NativeFinish {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "finish_payload".into(),
            description: "Release unread Job output through its original owner".into(),
            parameters: json!({
                "type":"object",
                "properties":{"ref":{"type":"string"}},
                "required":["ref"],
                "additionalProperties":false
            }),
            effect: ToolEffect::Control,
        }
    }
    fn result_ceiling_bytes(&self) -> usize {
        512
    }
    fn validate(&self, arguments: &Value) -> Result<()> {
        if arguments
            .as_object()
            .is_some_and(|object| object.len() == 1)
            && arguments["ref"].as_str().is_some()
        {
            Ok(())
        } else {
            Err(Error::Denied("expected finite Job ref"))
        }
    }
    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            assert!(self.journal.entries.lock().unwrap().iter().any(|entry| {
                matches!(entry, JournalEntry::ToolStarted { record, source: Some(_) }
                    if record.call.id == ctx.call_id && record.call.name == "finish_payload")
            }));
            assert_eq!(ctx.effect, ToolEffect::Control);
            assert_eq!(ctx.result_budget_bytes, 512);
            let ordinal = self.entered.fetch_add(1, Ordering::SeqCst);
            *self.context.lock().unwrap() = Some(ctx.clone());
            let reference = arguments["ref"].as_str().unwrap();
            let host = self.runtime.host_for(&ctx)?;
            let (id, coordinate) = host.resolve_job_ref(reference)?;
            assert_eq!(coordinate, Some(1));
            // Public metadata observation retains independent jobs_get authority.
            let status = self
                .runtime
                .get_finite(
                    &ctx,
                    FiniteJobGet {
                        wait_ms: 2_000,
                        tail: Some(0),
                        ..FiniteJobGet::new(reference)
                    },
                )
                .await;
            if ordinal == 1 {
                assert!(matches!(&status, Err(Error::Denied(_))));
            }
            let status = status?;
            status.validate_with_limit(512)?;
            assert!(!status.is_error);
            assert!(
                status.content.contains("settled rev="),
                "{}",
                status.content
            );
            assert!(status.content.contains("provenance="));
            assert!(!status.content.contains("secret"));
            let owner = host.manager().job_output_owner(&id).unwrap();
            let before = host
                .manager()
                .output_owner_state(&id, 1, OutputStream::Result, owner)
                .unwrap();
            assert_eq!(before.through, 0);
            assert!(!before.acknowledged && !before.released);
            let (summary, writer_finished) = host
                .manager()
                .output_summary(&id, 1, OutputStream::Result)
                .unwrap();
            assert!(writer_finished);
            assert!(summary.retained_bytes > 0);
            assert_eq!(summary.delivered_high_water, 0);

            if ordinal == 2 {
                // This fresh invocation has jobs_get/jobs_ack but still no jobs_read.
                assert!(matches!(
                    self.runtime
                        .read_finite(&ctx, FiniteJobRead::new(reference))
                        .await,
                    Err(Error::Denied(_))
                ));
                assert!(matches!(
                    self.runtime
                        .ack_finite_through(&ctx, FiniteJobAckThrough::new(reference, 1),),
                    Err(Error::Denied(_))
                ));
                let read_context = ToolContext {
                    effect: ToolEffect::Read,
                    ..ctx.clone()
                };
                assert!(matches!(
                    self.runtime
                        .finish_finite(&read_context, FiniteJobFinish::new(reference)),
                    Err(Error::Denied(_))
                ));
                assert_eq!(
                    host.manager()
                        .output_owner_state(&id, 1, OutputStream::Result, owner)
                        .unwrap(),
                    before,
                    "refused read/Through-ACK/Read-effect Finish must not alter retention"
                );
            }

            let request = FiniteJobFinish::new(reference);
            let receipt = self.runtime.finish_finite(&ctx, request)?;
            receipt.validate_with_limit(512)?;
            assert!(!receipt.is_error);
            assert!(receipt.content.contains("ok ack=all released=true"));
            assert!(receipt.content.contains("provenance="));
            let after = host
                .manager()
                .output_owner_state(&id, 1, OutputStream::Result, owner)
                .unwrap();
            assert_eq!(after.through, summary.total_bytes);
            assert!(after.acknowledged && after.released);
            let replay = self.runtime.finish_finite(&ctx, request)?;
            replay.validate_with_limit(512)?;
            assert!(replay.content.contains("unchanged ack=all released=true"));
            Ok(receipt)
        })
    }
}

#[tokio::test]
async fn admitted_native_finish_releases_unread_output_with_independent_control_authority() {
    let root = TempRoot::new();
    fs::write(root.0.join("payload.txt"), "secret".repeat(400)).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let journal = Arc::new(AuditJournal {
        scope: InvocationScope {
            session_id: "typed-finite-finish".into(),
            branch_id: "main".into(),
        },
        entries: Mutex::new(Vec::new()),
        acknowledgements: Mutex::new(Vec::new()),
    });
    let provider = Arc::new(Script {
        replies: Mutex::new(VecDeque::new()),
        reference: Mutex::new(None),
        calls: AtomicUsize::new(0),
    });
    provider.enqueue([Reply::Batch, Reply::Finish, Reply::Done]);
    let configured = configure_with_runtime(
        Agent::builder(provider.clone(), AgentOptions::new("fixture", "model")),
        actor.clone(),
        &LocalToolOptions::new(&root.0, ToolMode::ReadOnly),
    )
    .unwrap();
    let runtime = configured.job_runtime.unwrap();
    let entered = Arc::new(AtomicUsize::new(0));
    let context = Arc::new(Mutex::new(None));
    let mut agent = configured
        .builder
        .tool(NativeFinish {
            runtime: runtime.clone(),
            journal: journal.clone(),
            entered: entered.clone(),
            context: context.clone(),
        })
        .build()
        .unwrap();
    agent
        .permit_registered_host_tool(actor.clone(), "finish_payload")
        .unwrap();
    agent
        .load_history(HistoryState::default(), Some(journal.clone()))
        .unwrap();
    agent
        .bind_execution_owner(
            AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:finisher",
                &journal.scope.session_id,
                &journal.scope.branch_id,
            )
            .unwrap(),
        )
        .unwrap();
    for name in ["jobs_read", "jobs_ack"] {
        agent
            .revoke_registered_source_tool(&actor, name, &ToolSource::trusted_host())
            .unwrap();
    }

    let refused = agent
        .prompt(
            "wrapper grant cannot replace Finish authority",
            pending::<()>(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 1);
    assert_eq!(refused.outcome, Outcome::Failed);
    let record = last_native_record(&journal, "finish_payload");
    assert_eq!(record.status, ToolStatus::Interrupted);
    assert!(record.output.is_none());
    let ctx = context.lock().unwrap().clone().unwrap();
    let host = runtime.host_for(&ctx).unwrap();
    let reference = provider.reference.lock().unwrap().clone().unwrap();
    let (id, _) = host.resolve_job_ref(&reference).unwrap();
    let owner = host.manager().job_output_owner(&id).unwrap();
    let unchanged = host
        .manager()
        .output_owner_state(&id, 1, OutputStream::Result, owner)
        .unwrap();
    assert_eq!(unchanged.through, 0);
    assert!(!unchanged.acknowledged && !unchanged.released);
    assert!(
        host.manager()
            .output_summary(&id, 1, OutputStream::Result)
            .unwrap()
            .0
            .retained_bytes
            > 0
    );
    assert!(agent.needs_reconciliation());
    let inspected = "Inspected original Job owner: revoked Finish left unread output retained";
    agent.acknowledge_reconciliation(inspected).await.unwrap();
    assert_eq!(
        journal.acknowledgements.lock().unwrap().as_slice(),
        [inspected]
    );
    assert!(!agent.needs_reconciliation());

    agent
        .revoke_registered_source_tool(&actor, "jobs_get", &ToolSource::trusted_host())
        .unwrap();
    provider.enqueue([Reply::Finish, Reply::Done]);
    let get_refused = agent
        .prompt(
            "wrapper grant cannot replace metadata authority",
            pending::<()>(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 2);
    assert_eq!(get_refused.outcome, Outcome::Failed);
    let record = last_native_record(&journal, "finish_payload");
    assert_eq!(record.status, ToolStatus::Interrupted);
    assert!(record.output.is_none());
    assert_eq!(
        host.manager()
            .output_owner_state(&id, 1, OutputStream::Result, owner)
            .unwrap(),
        unchanged
    );
    assert!(agent.needs_reconciliation());
    let inspected_get = "Inspected original Job owner: revoked Get left unread output retained";
    agent
        .acknowledge_reconciliation(inspected_get)
        .await
        .unwrap();
    assert_eq!(
        journal.acknowledgements.lock().unwrap().as_slice(),
        [inspected, inspected_get]
    );
    assert!(!agent.needs_reconciliation());

    for name in ["jobs_get", "jobs_ack"] {
        agent
            .permit_registered_host_tool(actor.clone(), name)
            .unwrap();
    }
    provider.enqueue([Reply::Finish, Reply::Done]);
    let finished = agent
        .prompt("finish unread result", pending::<()>(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 3);
    assert_eq!(finished.outcome, Outcome::Completed);
    assert!(
        !last_native_record(&journal, "finish_payload")
            .output
            .unwrap()
            .is_error
    );
    let released = host
        .manager()
        .output_owner_state(&id, 1, OutputStream::Result, owner)
        .unwrap();
    assert!(released.through > 0 && released.acknowledged && released.released);
}

#[cfg(unix)]
struct NativeCancel {
    runtime: Arc<JobRuntime>,
    journal: Arc<AuditJournal>,
    entered: Arc<AtomicUsize>,
}
#[cfg(unix)]
impl Tool for NativeCancel {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "cancel_payload".into(),
            description: "Cancel a finite Job through its original owner".into(),
            parameters: json!({
                "type":"object",
                "properties":{"ref":{"type":"string"}},
                "required":["ref"],
                "additionalProperties":false
            }),
            effect: ToolEffect::Control,
        }
    }
    fn result_ceiling_bytes(&self) -> usize {
        512
    }
    fn validate(&self, arguments: &Value) -> Result<()> {
        if arguments
            .as_object()
            .is_some_and(|object| object.len() == 1)
            && arguments["ref"].as_str().is_some()
        {
            Ok(())
        } else {
            Err(Error::Denied("expected finite Job ref"))
        }
    }
    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            assert!(self.journal.entries.lock().unwrap().iter().any(|entry| {
                matches!(entry, JournalEntry::ToolStarted { record, source: Some(_) }
                    if record.call.id == ctx.call_id && record.call.name == "cancel_payload")
            }));
            assert_eq!(ctx.effect, ToolEffect::Control);
            assert_eq!(ctx.result_budget_bytes, 512);
            let ordinal = self.entered.fetch_add(1, Ordering::SeqCst);
            let reference = arguments["ref"].as_str().unwrap();
            let host = self.runtime.host_for(&ctx)?;
            let (id, node) = host.resolve_job_ref(reference)?;
            assert_eq!(node, None);
            // Wait for retained bytes using only owner metadata, without delivery credit.
            let mut changes = host.manager().subscribe_changes(&id).unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(2), async {
                while !host
                    .manager()
                    .output_summary(&id, 1, OutputStream::Stdout)
                    .is_ok_and(|(summary, _)| summary.retained_bytes > 0)
                {
                    changes.changed().await.unwrap();
                }
            })
            .await
            .unwrap_or_else(|_| {
                panic!(
                    "Process retained-output wait: snapshot={:?}, stdout={:?}, stderr={:?}",
                    host.manager().get(&id),
                    host.manager().output_summary(&id, 1, OutputStream::Stdout),
                    host.manager().output_summary(&id, 1, OutputStream::Stderr),
                )
            });
            let before = host.manager().get(&id).unwrap();
            assert_eq!(
                before.lifecycle,
                aw_tools::filesystem::job::Lifecycle::Running
            );
            assert_eq!(before.stop_reason, None);
            let owner = host.manager().job_output_owner(&id).unwrap();
            let untouched = host
                .manager()
                .output_owner_state(&id, 1, OutputStream::Stdout, owner)
                .unwrap();
            assert_eq!(untouched.through, 0);
            assert!(!untouched.acknowledged && !untouched.released);
            let request = FiniteJobCancel {
                revision: Some(before.sequence),
                ..FiniteJobCancel::new(reference)
            };
            let receipt = self.runtime.cancel_finite(&ctx, request).await?;
            receipt.validate_with_limit(512)?;
            if ordinal == 0 {
                assert!(receipt.is_error);
                assert!(receipt.content.contains("denied"));
                assert_eq!(
                    self.runtime.cancel_finite(&ctx, request).await?,
                    receipt,
                    "known denied request replays its original receipt"
                );
                let unchanged = host.manager().get(&id).unwrap();
                assert_eq!(unchanged.sequence, before.sequence);
                assert_eq!(unchanged.stop_reason, None);
                assert_eq!(unchanged.lifecycle, before.lifecycle);
            } else {
                assert!(!receipt.is_error, "{}", receipt.content);
                assert!(receipt.content.contains("cancel=accepted"));
                assert!(receipt.content.contains("provenance="));
                assert!(!ctx.cancellation.is_cancelled());
                self.runtime
                    .get_finite(
                        &ctx,
                        FiniteJobGet {
                            wait_ms: 2_000,
                            tail: Some(0),
                            ..FiniteJobGet::new(reference)
                        },
                    )
                    .await?;
                let settled = host.manager().get(&id).unwrap();
                assert!(settled.is_known_terminal());
                assert_eq!(
                    settled.stop_reason,
                    Some(aw_tools::filesystem::job::StopReason::Cancelled)
                );
                assert!(settled.sequence > before.sequence);
                assert_eq!(
                    self.runtime.cancel_finite(&ctx, request).await?,
                    receipt,
                    "exact replay keeps original accepted receipt despite stale revision"
                );
                assert_eq!(host.manager().get(&id).unwrap().sequence, settled.sequence);
            }
            assert_eq!(
                host.manager()
                    .output_owner_state(&id, 1, OutputStream::Stdout, owner)
                    .unwrap(),
                untouched,
                "cancellation and replay must not acknowledge retained output"
            );
            let (summary, _) = host
                .manager()
                .output_summary(&id, 1, OutputStream::Stdout)
                .unwrap();
            assert!(summary.retained_bytes > 0);
            assert_eq!(summary.delivered_high_water, 0);
            Ok(receipt)
        })
    }
}

#[cfg(unix)]
#[tokio::test]
async fn admitted_native_cancel_retains_original_replay_and_unacknowledged_output() {
    let root = TempRoot::new();
    let actor = PrincipalId::new("local").unwrap();
    let journal = Arc::new(AuditJournal {
        scope: InvocationScope {
            session_id: "typed-finite-cancel".into(),
            branch_id: "main".into(),
        },
        entries: Mutex::new(Vec::new()),
        acknowledgements: Mutex::new(Vec::new()),
    });
    let provider = Arc::new(Script {
        replies: Mutex::new(VecDeque::new()),
        reference: Mutex::new(None),
        calls: AtomicUsize::new(0),
    });
    provider.enqueue([Reply::Process, Reply::Cancel, Reply::Done]);
    let mut options = LocalToolOptions::new(&root.0, ToolMode::Trusted);
    options.bash = std::env::var_os("AW_BASH").map(PathBuf::from).or_else(|| {
        ["/bin/bash", "/usr/bin/bash"]
            .iter()
            .map(PathBuf::from)
            .find(|path| path.is_file())
    });
    assert!(
        options.bash.is_some(),
        "native Process fixture requires Bash"
    );
    let configured = configure_with_runtime(
        Agent::builder(provider.clone(), AgentOptions::new("fixture", "model")),
        actor.clone(),
        &options,
    )
    .unwrap();
    let runtime = configured.job_runtime.unwrap();
    let entered = Arc::new(AtomicUsize::new(0));
    let mut agent = configured
        .builder
        .tool(NativeCancel {
            runtime,
            journal: journal.clone(),
            entered: entered.clone(),
        })
        .build()
        .unwrap();
    agent
        .permit_registered_host_tool(actor.clone(), "cancel_payload")
        .unwrap();
    agent
        .load_history(HistoryState::default(), Some(journal.clone()))
        .unwrap();
    agent
        .bind_execution_owner(
            AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:canceller",
                &journal.scope.session_id,
                &journal.scope.branch_id,
            )
            .unwrap(),
        )
        .unwrap();
    for name in ["jobs_read", "jobs_ack", "jobs_cancel"] {
        agent
            .revoke_registered_source_tool(&actor, name, &ToolSource::trusted_host())
            .unwrap();
    }
    agent
        .prompt(
            "cancel requires its independent grant",
            pending::<()>(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 1);
    assert!(
        last_native_record(&journal, "cancel_payload")
            .output
            .unwrap()
            .is_error
    );
    assert!(
        !agent.needs_reconciliation(),
        "a factual no-effect denial must not fabricate an interrupted Control"
    );
    agent
        .permit_registered_host_tool(actor, "jobs_cancel")
        .unwrap();
    provider.enqueue([Reply::Cancel, Reply::Done]);
    let finished = agent
        .prompt(
            "cancel without output read or ACK permission",
            pending::<()>(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 2);
    assert_eq!(finished.outcome, Outcome::Completed);
    assert!(
        !last_native_record(&journal, "cancel_payload")
            .output
            .unwrap()
            .is_error
    );
    assert!(!agent.needs_reconciliation());
}

#[cfg(unix)]
struct NativeSend {
    runtime: Arc<JobRuntime>,
    journal: Arc<AuditJournal>,
    entered: Arc<AtomicUsize>,
}
#[cfg(unix)]
impl Tool for NativeSend {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "send_payload".into(),
            description: "Send finite Process input through its original owner".into(),
            parameters: json!({
                "type":"object",
                "properties":{"ref":{"type":"string"},"eof":{"type":"boolean"}},
                "required":["ref"],
                "additionalProperties":false
            }),
            effect: ToolEffect::Control,
        }
    }
    fn result_ceiling_bytes(&self) -> usize {
        512
    }
    fn validate(&self, arguments: &Value) -> Result<()> {
        if arguments.as_object().is_some_and(|object| {
            (object.len() == 1
                || (object.len() == 2 && object.get("eof").and_then(Value::as_bool) == Some(true)))
                && object.get("ref").is_some_and(Value::is_string)
        }) {
            Ok(())
        } else {
            Err(Error::Denied("expected finite Job ref and optional EOF"))
        }
    }
    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            const INPUT: &str = "native input\n";
            assert!(self.journal.entries.lock().unwrap().iter().any(|entry| {
                matches!(entry, JournalEntry::ToolStarted { record, source: Some(_) }
                    if record.call.id == ctx.call_id && record.call.name == "send_payload")
            }));
            assert_eq!(ctx.effect, ToolEffect::Control);
            assert_eq!(ctx.result_budget_bytes, 512);
            let ordinal = self.entered.fetch_add(1, Ordering::SeqCst);
            let eof = arguments
                .get("eof")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            assert_eq!(eof, ordinal == 2);
            let reference = arguments["ref"].as_str().unwrap();
            let host = self.runtime.host_for(&ctx)?;
            let (id, node) = host.resolve_job_ref(reference)?;
            assert_eq!(node, None);
            let mut changes = host.manager().subscribe_changes(&id).unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(2), async {
                while !host
                    .manager()
                    .output_summary(&id, 1, OutputStream::Stderr)
                    .is_ok_and(|(summary, closed)| summary.retained_bytes == 5 && closed)
                {
                    changes.changed().await.unwrap();
                }
            })
            .await
            .expect("interactive Process must close its readiness stream");
            let before = host.manager().get(&id).unwrap();
            assert_eq!(
                before.lifecycle,
                aw_tools::filesystem::job::Lifecycle::Running
            );
            assert_eq!(before.stop_reason, None);
            let owner = host.manager().job_output_owner(&id).unwrap();
            let untouched = host
                .manager()
                .output_owner_state(&id, 1, OutputStream::Stdout, owner)
                .unwrap();
            assert_eq!(untouched.through, 0);
            assert!(!untouched.acknowledged && !untouched.released);
            let request = || FiniteJobSend {
                reference,
                revision: Some(before.sequence),
                input: if eof {
                    FiniteJobInput::Eof
                } else {
                    FiniteJobInput::Text(INPUT)
                },
            };
            let receipt = self.runtime.send_finite(&ctx, request()).await?;
            receipt.validate_with_limit(512)?;
            if ordinal == 0 {
                assert!(receipt.is_error);
                assert!(receipt.content.contains("denied"));
                assert_eq!(
                    self.runtime.send_finite(&ctx, request()).await?,
                    receipt,
                    "known denied input replays without writing"
                );
                assert_eq!(host.manager().get(&id).unwrap().sequence, before.sequence);
            } else {
                assert!(!receipt.is_error, "{}", receipt.content);
                assert!(receipt.content.contains("provenance="));
                assert!(!ctx.cancellation.is_cancelled());
                if eof {
                    self.runtime
                        .get_finite(
                            &ctx,
                            FiniteJobGet {
                                wait_ms: 2_000,
                                tail: Some(0),
                                ..FiniteJobGet::new(reference)
                            },
                        )
                        .await?;
                    assert!(host.manager().get(&id).unwrap().is_known_terminal());
                } else {
                    assert_eq!(
                        host.manager().get(&id).unwrap().sequence,
                        before.sequence + 1
                    );
                }
                let after = host.manager().get(&id).unwrap();
                assert_eq!(
                    self.runtime.send_finite(&ctx, request()).await?,
                    receipt,
                    "exact input replay preserves its receipt despite a stale revision"
                );
                assert_eq!(host.manager().get(&id).unwrap().sequence, after.sequence);
            }
            assert_eq!(
                host.manager()
                    .output_owner_state(&id, 1, OutputStream::Stdout, owner)
                    .unwrap(),
                untouched,
                "input and replay must not acknowledge retained output"
            );
            let (summary, closed) = host
                .manager()
                .output_summary(&id, 1, OutputStream::Stdout)
                .unwrap();
            assert_eq!(summary.delivered_high_water, 0);
            if eof {
                assert!(closed);
                assert_eq!(summary.total_bytes, INPUT.len() as u64);
                assert_eq!(summary.retained_bytes, INPUT.len() as u64);
            }
            Ok(receipt)
        })
    }
}

#[cfg(unix)]
#[tokio::test]
async fn admitted_native_send_replays_text_and_eof_without_output_read_authority() {
    let root = TempRoot::new();
    let actor = PrincipalId::new("local").unwrap();
    let journal = Arc::new(AuditJournal {
        scope: InvocationScope {
            session_id: "typed-finite-send".into(),
            branch_id: "main".into(),
        },
        entries: Mutex::new(Vec::new()),
        acknowledgements: Mutex::new(Vec::new()),
    });
    let provider = Arc::new(Script {
        replies: Mutex::new(VecDeque::new()),
        reference: Mutex::new(None),
        calls: AtomicUsize::new(0),
    });
    provider.enqueue([Reply::InteractiveProcess, Reply::Send, Reply::Done]);
    let mut options = LocalToolOptions::new(&root.0, ToolMode::Trusted);
    options.process_input = true;
    options.bash = std::env::var_os("AW_BASH").map(PathBuf::from).or_else(|| {
        ["/bin/bash", "/usr/bin/bash"]
            .iter()
            .map(PathBuf::from)
            .find(|path| path.is_file())
    });
    assert!(
        options.bash.is_some(),
        "native Process fixture requires Bash"
    );
    let configured = configure_with_runtime(
        Agent::builder(provider.clone(), AgentOptions::new("fixture", "model")),
        actor.clone(),
        &options,
    )
    .unwrap();
    let runtime = configured.job_runtime.unwrap();
    let entered = Arc::new(AtomicUsize::new(0));
    let mut agent = configured
        .builder
        .tool(NativeSend {
            runtime,
            journal: journal.clone(),
            entered: entered.clone(),
        })
        .build()
        .unwrap();
    agent
        .permit_registered_host_tool(actor.clone(), "send_payload")
        .unwrap();
    agent
        .load_history(HistoryState::default(), Some(journal.clone()))
        .unwrap();
    agent
        .bind_execution_owner(
            AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:sender",
                &journal.scope.session_id,
                &journal.scope.branch_id,
            )
            .unwrap(),
        )
        .unwrap();
    for name in ["jobs_read", "jobs_ack", "jobs_send"] {
        agent
            .revoke_registered_source_tool(&actor, name, &ToolSource::trusted_host())
            .unwrap();
    }
    agent
        .prompt(
            "input requires its independent grant",
            pending::<()>(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 1);
    assert!(
        last_native_record(&journal, "send_payload")
            .output
            .unwrap()
            .is_error
    );
    assert!(!agent.needs_reconciliation());
    agent
        .permit_registered_host_tool(actor, "jobs_send")
        .unwrap();
    provider.enqueue([Reply::Send, Reply::SendEof, Reply::Done]);
    let finished = agent
        .prompt(
            "send one line, then EOF, without reading output",
            pending::<()>(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 3);
    assert_eq!(finished.outcome, Outcome::Completed);
    assert!(
        !last_native_record(&journal, "send_payload")
            .output
            .unwrap()
            .is_error
    );
    assert!(!agent.needs_reconciliation());
}

struct NativeList {
    runtime: Arc<JobRuntime>,
    journal: Arc<AuditJournal>,
    entered: Arc<AtomicUsize>,
    first_cursor: Arc<Mutex<Option<String>>>,
}
impl Tool for NativeList {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "list_payload".into(),
            description: "List original finite Jobs without reading their output".into(),
            parameters: json!({"type":"object","properties":{},"additionalProperties":false}),
            effect: ToolEffect::Read,
        }
    }
    fn result_ceiling_bytes(&self) -> usize {
        512
    }
    fn validate(&self, arguments: &Value) -> Result<()> {
        if arguments
            .as_object()
            .is_some_and(|object| object.is_empty())
        {
            Ok(())
        } else {
            Err(Error::Denied("expected empty listing arguments"))
        }
    }
    fn execute<'a>(&'a self, ctx: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            assert!(self.journal.entries.lock().unwrap().iter().any(|entry| {
                matches!(entry, JournalEntry::ToolStarted { record, source: Some(_) }
                    if record.call.id == ctx.call_id && record.call.name == "list_payload")
            }));
            assert_eq!(ctx.effect, ToolEffect::Read);
            assert_eq!(ctx.result_budget_bytes, 512);
            let ordinal = self.entered.fetch_add(1, Ordering::SeqCst);
            // Original journal receipts survive a failed Read Turn; failed-Turn
            // model context is intentionally not replayed by the Agent.
            let expected = self
                .journal
                .entries
                .lock()
                .unwrap()
                .iter()
                .rev()
                .filter_map(|entry| match entry {
                    JournalEntry::ToolFinished { record } if record.call.name == "batch" => {
                        record.output.as_ref()
                    }
                    _ => None,
                })
                .map(|output| {
                    assert!(output.content.contains("no-rerun"));
                    output.content.split_whitespace().next().unwrap().to_owned()
                })
                .collect::<Vec<_>>();
            assert_eq!(expected.len(), 3);
            let host = self.runtime.host_for(&ctx)?;
            for reference in &expected {
                let (id, node) = host.resolve_job_ref(reference)?;
                assert_eq!(node, None);
                let mut changes = host.manager().subscribe_changes(&id).unwrap();
                tokio::time::timeout(std::time::Duration::from_secs(2), async {
                    while !host.manager().get(&id).unwrap().is_known_terminal() {
                        changes.changed().await.unwrap();
                    }
                })
                .await
                .expect("original read Job must settle");
            }
            if ordinal == 0 {
                let denied = self
                    .runtime
                    .list_jobs(
                        &ctx,
                        JobsList {
                            cursor: None,
                            limit: Some(3),
                        },
                    )
                    .await;
                assert!(matches!(&denied, Err(Error::Denied(_))));
                return denied;
            }
            if ordinal == 2 {
                let old = self.first_cursor.lock().unwrap().clone().unwrap();
                assert!(
                    matches!(
                        self.runtime
                            .list_jobs(
                                &ctx,
                                JobsList {
                                    cursor: Some(&old),
                                    limit: Some(3)
                                }
                            )
                            .await,
                        Err(Error::Denied(_))
                    ),
                    "regrant must not revive an old cursor"
                );
            }
            let mut cursor = None::<String>;
            let mut observed = Vec::new();
            let mut pages = 0;
            let last = loop {
                pages += 1;
                assert!(pages <= expected.len(), "cursor must make progress");
                let page = self
                    .runtime
                    .list_jobs(
                        &ctx,
                        JobsList {
                            cursor: cursor.as_deref(),
                            limit: Some(3),
                        },
                    )
                    .await?;
                page.validate_with_limit(512)?;
                assert!(!page.is_error && !page.truncated);
                assert!(!page.content.contains("private payload"));
                let mut next = None;
                for row in page.content.lines() {
                    if let Some(value) = row.strip_prefix("more cursor=") {
                        next = Some(value.to_owned());
                    } else {
                        observed.push(row.split_whitespace().next().unwrap().to_owned());
                        assert!(row.contains("provenance="));
                    }
                }
                if pages == 1 && ordinal == 1 {
                    *self.first_cursor.lock().unwrap() =
                        Some(next.clone().expect("512-byte page must continue"));
                }
                match next {
                    Some(next) => {
                        assert_ne!(cursor.as_ref(), Some(&next));
                        cursor = Some(next);
                    }
                    None => break page,
                }
            };
            assert!(pages > 1, "result budget must exercise continuation");
            assert_eq!(
                observed, expected,
                "every original exposed root appears exactly once"
            );
            for reference in &observed {
                let (id, _) = host.resolve_job_ref(reference)?;
                let owner = host.manager().job_output_owner(&id).unwrap();
                let state = host
                    .manager()
                    .output_owner_state(&id, 1, OutputStream::Result, owner)
                    .unwrap();
                assert_eq!(state.through, 0);
                assert!(!state.acknowledged && !state.released);
                let (summary, _) = host
                    .manager()
                    .output_summary(&id, 1, OutputStream::Result)
                    .unwrap();
                assert_eq!(summary.delivered_high_water, 0);
                assert!(summary.retained_bytes > 0);
            }
            Ok(last)
        })
    }
}

#[tokio::test]
async fn admitted_native_list_pages_all_roots_with_only_its_exact_read_grant() {
    let root = TempRoot::new();
    fs::write(root.0.join("payload.txt"), "private payload").unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let journal = Arc::new(AuditJournal {
        scope: InvocationScope {
            session_id: "typed-jobs-list".into(),
            branch_id: "main".into(),
        },
        entries: Mutex::new(Vec::new()),
        acknowledgements: Mutex::new(Vec::new()),
    });
    let provider = Arc::new(Script {
        replies: Mutex::new(VecDeque::new()),
        reference: Mutex::new(None),
        calls: AtomicUsize::new(0),
    });
    provider.enqueue([Reply::Batch, Reply::Batch, Reply::Batch, Reply::Done]);
    let configured = configure_with_runtime(
        Agent::builder(provider.clone(), AgentOptions::new("fixture", "model")),
        actor.clone(),
        &LocalToolOptions::new(&root.0, ToolMode::ReadOnly),
    )
    .unwrap();
    let entered = Arc::new(AtomicUsize::new(0));
    let mut agent = configured
        .builder
        .tool(NativeList {
            runtime: configured.job_runtime.unwrap(),
            journal: journal.clone(),
            entered: entered.clone(),
            first_cursor: Arc::new(Mutex::new(None)),
        })
        .build()
        .unwrap();
    agent
        .permit_registered_host_tool(actor.clone(), "list_payload")
        .unwrap();
    agent
        .load_history(HistoryState::default(), Some(journal.clone()))
        .unwrap();
    agent
        .bind_execution_owner(
            AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:lister",
                &journal.scope.session_id,
                &journal.scope.branch_id,
            )
            .unwrap(),
        )
        .unwrap();
    for name in [
        "jobs_list",
        "jobs_get",
        "jobs_read",
        "jobs_ack",
        "jobs_cancel",
    ] {
        agent
            .revoke_registered_source_tool(&actor, name, &ToolSource::trusted_host())
            .unwrap();
    }
    let exposed = agent
        .prompt("expose three original Jobs", pending::<()>(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(exposed.outcome, Outcome::Completed);
    provider.enqueue([Reply::List, Reply::Done]);
    let refused = agent
        .prompt(
            "listing needs its independent Read grant",
            pending::<()>(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(refused.outcome, Outcome::Failed);
    assert_eq!(entered.load(Ordering::SeqCst), 1);
    let interrupted = last_native_record(&journal, "list_payload");
    assert_eq!(interrupted.status, ToolStatus::Interrupted);
    assert!(interrupted.output.is_none());
    assert!(!agent.needs_reconciliation());

    agent
        .permit_registered_host_tool(actor.clone(), "jobs_list")
        .unwrap();
    provider.enqueue([Reply::List, Reply::Done]);
    agent
        .prompt(
            "list every root without reading output",
            pending::<()>(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 2);

    agent
        .revoke_registered_source_tool(&actor, "jobs_list", &ToolSource::trusted_host())
        .unwrap();
    agent
        .permit_registered_host_tool(actor, "jobs_list")
        .unwrap();
    provider.enqueue([Reply::List, Reply::Done]);
    let completed = agent
        .prompt("old cursor must stay revoked", pending::<()>(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 3);
    assert_eq!(completed.outcome, Outcome::Completed);
    assert!(!agent.needs_reconciliation());
}
