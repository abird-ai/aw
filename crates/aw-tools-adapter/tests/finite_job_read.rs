use aw_agent_core::*;
use aw_tools::filesystem::job_manager::{Error as JobError, OutputPosition, OutputStream};
use aw_tools_adapter::{
    configure_with_runtime,
    finite_job_read::{FiniteJobRead, JobReadEncoding},
    job_runtime::JobRuntime,
    LocalToolOptions, ToolMode,
};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    fs,
    future::pending,
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
};

struct TempRoot(PathBuf);
impl TempRoot {
    fn new() -> Self {
        let mut bytes = [0u8; 8];
        getrandom::fill(&mut bytes).unwrap();
        let suffix = u64::from_le_bytes(bytes);
        let path = std::env::temp_dir().join(format!("aw-finite-read-{suffix:016x}"));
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
    fn acknowledge<'a>(&'a self, _: String) -> JournalFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
}

enum Reply {
    Batch,
    Read(u64),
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
                Reply::Read(offset) => {
                    let mut reference = self.reference.lock().unwrap();
                    if reference.is_none() {
                        let receipt = messages
                            .iter()
                            .rev()
                            .find(|m| m.role == Role::Tool)
                            .unwrap();
                        assert!(receipt.content.contains("no-rerun"), "{}", receipt.content);
                        *reference = Some(format!(
                            "{}/n:1",
                            receipt.content.split_whitespace().next().unwrap()
                        ));
                    }
                    (
                        "inspect_payload",
                        json!({"ref":reference.as_deref().unwrap(),"offset":offset}),
                    )
                }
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
                    id: format!("native-read-{ordinal}"),
                    name: name.into(),
                    arguments,
                }],
                ..Default::default()
            })
        })
    }
}

struct NativeReader {
    runtime: Arc<JobRuntime>,
    journal: Arc<AuditJournal>,
    entered: Arc<AtomicUsize>,
    context: Arc<Mutex<Option<ToolContext>>>,
}
impl Tool for NativeReader {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "inspect_payload".into(),
            description: "Read one bounded retained Job page through its original owner".into(),
            parameters: json!({
                "type":"object",
                "properties":{"ref":{"type":"string"},"offset":{"type":"integer","minimum":0}},
                "required":["ref","offset"],
                "additionalProperties":false
            }),
            effect: ToolEffect::Read,
        }
    }
    fn result_ceiling_bytes(&self) -> usize {
        512
    }
    fn validate(&self, arguments: &Value) -> Result<()> {
        if arguments
            .as_object()
            .is_some_and(|object| object.len() == 2)
            && arguments["ref"].as_str().is_some()
            && arguments["offset"].as_u64().is_some()
        {
            Ok(())
        } else {
            Err(Error::Denied("expected finite Job ref and offset"))
        }
    }
    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            assert!(
                self.journal.entries.lock().unwrap().iter().any(|entry| {
                    matches!(entry, JournalEntry::ToolStarted { record, source: Some(_) }
                    if record.call.id == ctx.call_id && record.call.name == "inspect_payload")
                }),
                "native consumer must enter only after original ToolStarted acknowledgment"
            );
            let ordinal = self.entered.fetch_add(1, Ordering::SeqCst);
            *self.context.lock().unwrap() = Some(ctx.clone());
            assert_eq!(ctx.result_budget_bytes, 512);
            let request = FiniteJobRead {
                view: Some(OutputStream::Result),
                position: OutputPosition::Absolute(arguments["offset"].as_u64().unwrap()),
                limit: Some(4096),
                encoding: JobReadEncoding::Base64,
                // The final read has ready bytes and uses the configured ceiling.
                wait_ms: if ordinal == 2 { 2_000 } else { 1000 },
                ..FiniteJobRead::new(arguments["ref"].as_str().unwrap())
            };
            if ordinal == 0 {
                for invalid in [
                    FiniteJobRead {
                        limit: Some(0),
                        ..request
                    },
                    FiniteJobRead {
                        limit: Some(4097),
                        ..request
                    },
                    FiniteJobRead {
                        wait_ms: 2_001,
                        ..request
                    },
                    FiniteJobRead {
                        position: OutputPosition::Tail(1),
                        ..request
                    },
                ] {
                    assert!(
                        matches!(
                            self.runtime.read_finite(&ctx, invalid).await,
                            Err(Error::Denied(_))
                        ),
                        "typed requests must pass the original bounds without JSON validation"
                    );
                }
                let host = self.runtime.host_for(&ctx)?;
                let (id, _) = host.resolve_job_ref(request.reference)?;
                let owner = host.manager().job_output_owner(&id).unwrap();
                assert!(
                    host.manager()
                        .acknowledge_delivered_output(&id, 1, OutputStream::Result, owner, 1)
                        .is_err(),
                    "invalid requests create no delivery proof"
                );
            }
            self.runtime.read_finite(&ctx, request).await
        })
    }
}

fn last_native_record(journal: &AuditJournal) -> ToolRecord {
    journal
        .entries
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find_map(|entry| match entry {
            JournalEntry::ToolFinished { record } if record.call.name == "inspect_payload" => {
                Some(record.clone())
            }
            _ => None,
        })
        .unwrap()
}

fn last_native_output(journal: &AuditJournal) -> ToolOutput {
    last_native_record(journal).output.unwrap()
}

fn next_offset(output: &ToolOutput) -> u64 {
    output
        .content
        .lines()
        .find_map(|line| line.strip_prefix("more offset="))
        .unwrap()
        .parse()
        .unwrap()
}

#[tokio::test]
async fn admitted_native_reader_uses_original_job_authority_budget_and_credit() {
    let root = TempRoot::new();
    fs::write(root.0.join("payload.txt"), "secret".repeat(400)).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let journal = Arc::new(AuditJournal {
        scope: InvocationScope {
            session_id: "typed-finite-read".into(),
            branch_id: "main".into(),
        },
        entries: Mutex::new(Vec::new()),
    });
    let provider = Arc::new(Script {
        replies: Mutex::new(VecDeque::new()),
        reference: Mutex::new(None),
        calls: AtomicUsize::new(0),
    });
    provider.enqueue([Reply::Batch, Reply::Read(0), Reply::Done]);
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
    let context = Arc::new(Mutex::new(None));
    let mut agent = configured
        .builder
        .tool(NativeReader {
            runtime: runtime.clone(),
            journal: journal.clone(),
            entered: entered.clone(),
            context: context.clone(),
        })
        .build()
        .unwrap();
    agent
        .permit_registered_host_tool(actor.clone(), "inspect_payload")
        .unwrap();
    agent
        .load_history(HistoryState::default(), Some(journal.clone()))
        .unwrap();
    agent
        .bind_execution_owner(
            AgentExecutionBinding::from_trusted_host(
                "/d:0/i:0/p:0/a:reader",
                &journal.scope.session_id,
                &journal.scope.branch_id,
            )
            .unwrap(),
        )
        .unwrap();

    agent
        .prompt("read a retained result", pending::<()>(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 1);
    let output = last_native_output(&journal);
    assert!(!output.is_error, "{}", output.content);
    assert!(output.content.len() <= 512);
    // A public consumer sees exactly the owner's fitted projection, including
    // the raw continuation, not a newly computed rendered-text offset.
    use aw_control::job_contracts::{JobMethod, JobOutput};
    let wire = serde_json::to_vec(&output).unwrap();
    let projection = JobOutput::decode(&wire, JobMethod::Read, 512).unwrap();
    assert_eq!(serde_json::to_vec(&projection).unwrap(), wire);
    let first_end = next_offset(&output);
    assert!(first_end > 0 && first_end < 2400);
    let ctx = context.lock().unwrap().clone().unwrap();
    let host = runtime.host_for(&ctx).unwrap();
    let reference = provider.reference.lock().unwrap().clone().unwrap();
    let (id, coordinate) = host.resolve_job_ref(&reference).unwrap();
    assert_eq!(coordinate, Some(1));
    let owner = host.manager().job_output_owner(&id).unwrap();
    let state = host
        .manager()
        .output_owner_state(&id, 1, OutputStream::Result, owner)
        .unwrap();
    assert_eq!(state.through, 0, "reading never ACKs");
    assert!(!state.acknowledged);

    // Trusted fixture inspection of the *next* raw page. Mapping a fact does
    // not credit it: the first_end + 1 ACK below must still fail.
    use aw_control::job_contracts::{
        payload::{FiniteRef, JobPayload},
        JobLimits,
    };
    let node = format!(
        "{}/n:1",
        host.finite_job_provenance(&id).unwrap().canonical_job_ref
    );
    let raw = host
        .manager()
        .output_page_for_owner_at(
            &id,
            1,
            OutputStream::Result,
            owner,
            OutputPosition::Absolute(first_end),
            8,
        )
        .unwrap();
    let payload = JobPayload::Read(
        aw_tools_adapter::job_payloads::stream_page(
            FiniteRef::try_from(node.clone()).unwrap(),
            OutputStream::Result,
            8,
            raw,
        )
        .unwrap()
        .into(),
    );
    let args = serde_json::json!({"ref":node,"view":"result","offset":first_end,"limit":8});
    let request = JobMethod::Read.parse(&args, JobLimits::MAX).unwrap();
    JobPayload::decode_for(
        &serde_json::to_vec(&payload).unwrap(),
        512,
        &request,
        JobLimits::MAX,
        None,
    )
    .unwrap();
    assert_eq!(
        host.manager().acknowledge_delivered_output(
            &id,
            1,
            OutputStream::Result,
            owner,
            first_end + 1
        ),
        Err(JobError::InvalidOutput),
        "serialized budget must not credit unreturned raw bytes"
    );
    host.manager()
        .acknowledge_delivered_output(&id, 1, OutputStream::Result, owner, first_end)
        .unwrap();

    agent
        .revoke_registered_source_tool(&actor, "jobs_read", &ToolSource::trusted_host())
        .unwrap();
    provider.enqueue([Reply::Read(first_end), Reply::Done]);
    let refused = agent
        .prompt(
            "wrapper grant cannot replace read grant",
            pending::<()>(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 2);
    assert_eq!(refused.outcome, Outcome::Failed);
    assert!(refused
        .error
        .as_deref()
        .unwrap()
        .contains("Job payload authority is not live"));
    let record = last_native_record(&journal);
    assert_eq!(record.status, ToolStatus::Interrupted);
    assert!(
        record.output.is_none(),
        "failed peer read must not fabricate an output"
    );
    assert_eq!(
        host.manager().acknowledge_delivered_output(
            &id,
            1,
            OutputStream::Result,
            owner,
            first_end + 1
        ),
        Err(JobError::InvalidOutput),
        "refused native read creates no new delivery proof"
    );

    agent
        .permit_registered_host_tool(actor, "jobs_read")
        .unwrap();
    provider.enqueue([Reply::Read(first_end), Reply::Done]);
    agent
        .prompt("fresh authorized reader", pending::<()>(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(entered.load(Ordering::SeqCst), 3);
    let fresh = last_native_output(&journal);
    assert!(!fresh.is_error, "{}", fresh.content);
    let second_end = next_offset(&fresh);
    assert!(second_end > first_end);
    host.manager()
        .acknowledge_delivered_output(&id, 1, OutputStream::Result, owner, second_end)
        .unwrap();
}
