//! Admitted native List over the original Store's mixed Agent/finite exposure.
#![cfg(feature = "durable")]

use aw::agent_jobs;
use aw_agent_core::*;
use aw_store::{SessionBinding, SessionStore};
use aw_store_api::SessionBackend as _;
use aw_tools::filesystem::job_manager::OutputStream;
use aw_tools_adapter::{
    configure_with_runtime, job_runtime::JobRuntime, jobs_list::JobsList, LocalToolOptions,
    ToolMode,
};
use serde_json::{json, Value};
use std::{
    future::pending,
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Script {
    step: AtomicUsize,
    finite: Arc<Mutex<Option<String>>>,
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
            let step = self.step.fetch_add(1, Ordering::SeqCst);
            let (name, arguments) = match step {
                0 => (
                    "batch",
                    json!({"background":true,"ops":[["read",{"path":"payload.txt","numbered":false}]]}),
                ),
                2 => ("native_jobs_list", json!({})),
                1 | 3 => {
                    if step == 1 {
                        let receipt = messages
                            .iter()
                            .rev()
                            .find(|message| message.role == Role::Tool)
                            .unwrap();
                        assert!(receipt.content.contains("no-rerun"), "{}", receipt.content);
                        *self.finite.lock().unwrap() = Some(
                            receipt
                                .content
                                .split_whitespace()
                                .next()
                                .unwrap()
                                .to_owned(),
                        );
                    }
                    sink("done")?;
                    return Ok(ModelReply {
                        meta: CompletionMeta {
                            finish_reason: "stop".into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    });
                }
                _ => panic!("unexpected provider step"),
            };
            Ok(ModelReply {
                meta: CompletionMeta {
                    finish_reason: "tool_calls".into(),
                    ..Default::default()
                },
                tool_calls: vec![ToolCall {
                    id: format!("mixed-list-{step}"),
                    name: name.into(),
                    arguments,
                }],
                ..Default::default()
            })
        })
    }
}

struct NativeList {
    runtime: Arc<JobRuntime>,
    expected: Arc<Mutex<Vec<String>>>,
    started: Arc<Mutex<Vec<String>>>,
    entered: Arc<AtomicUsize>,
}
impl Tool for NativeList {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "native_jobs_list".into(),
            description: "List original mixed Job owners through a typed native call".into(),
            parameters: json!({"type":"object","properties":{},"additionalProperties":false}),
            effect: ToolEffect::Read,
        }
    }
    fn result_ceiling_bytes(&self) -> usize {
        1024
    }
    fn validate(&self, value: &Value) -> Result<()> {
        if value.as_object().is_some_and(|object| object.is_empty()) {
            Ok(())
        } else {
            Err(Error::Denied("expected empty listing arguments"))
        }
    }
    fn execute<'a>(&'a self, ctx: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            self.entered.fetch_add(1, Ordering::SeqCst);
            assert!(self.started.lock().unwrap().contains(&ctx.call_id));
            assert_eq!(ctx.effect, ToolEffect::Read);
            assert_eq!(ctx.result_budget_bytes, 1024);
            let expected = self.expected.lock().unwrap().clone();
            assert_eq!(expected.len(), 3);
            assert_eq!(
                ctx.execution_owner.as_ref().unwrap().canonical_ref(),
                expected[2]
            );
            let host = self.runtime.host_for(&ctx)?;
            let (id, node) = host.resolve_job_ref(&expected[1])?;
            assert_eq!(node, None);
            let mut changes = host.manager().subscribe_changes(&id).unwrap();
            tokio::time::timeout(Duration::from_secs(2), async {
                while !host.manager().get(&id).unwrap().is_known_terminal() {
                    changes.changed().await.unwrap();
                }
            })
            .await
            .expect("original finite read must settle");

            let mut foreign = ctx.clone();
            foreign
                .scope
                .as_mut()
                .unwrap()
                .branch_id
                .push_str("-foreign");
            assert!(matches!(
                self.runtime
                    .list_jobs(
                        &foreign,
                        JobsList {
                            cursor: None,
                            limit: Some(1)
                        }
                    )
                    .await,
                Err(Error::Denied(_))
            ));
            let mut cancelled = ctx.clone();
            cancelled.cancellation = CancellationToken::new();
            cancelled.cancellation.cancel();
            assert!(matches!(
                self.runtime
                    .list_jobs(
                        &cancelled,
                        JobsList {
                            cursor: None,
                            limit: Some(1)
                        }
                    )
                    .await,
                Err(Error::Cancelled)
            ));

            let mut cursor = None::<String>;
            let mut observed = Vec::new();
            let mut rows = Vec::new();
            let last = loop {
                assert!(
                    observed.len() < expected.len(),
                    "mixed cursor must progress"
                );
                let page = self
                    .runtime
                    .list_jobs(
                        &ctx,
                        JobsList {
                            cursor: cursor.as_deref(),
                            limit: Some(1),
                        },
                    )
                    .await?;
                page.validate_with_limit(1024)?;
                assert!(!page.is_error && !page.truncated);
                assert!(!page.content.contains("private payload"));
                let mut next = None;
                for row in page.content.lines() {
                    if let Some(value) = row.strip_prefix("more cursor=") {
                        next = Some(value.to_owned());
                    } else {
                        observed.push(row.split_whitespace().next().unwrap().to_owned());
                        rows.push(row.to_owned());
                    }
                }
                match next {
                    Some(next) => {
                        assert_ne!(cursor.as_ref(), Some(&next));
                        cursor = Some(next);
                    }
                    None => break page,
                }
            };
            assert_eq!(
                observed, expected,
                "Store owns one interleaved exposure order"
            );
            assert!(rows[0].contains("agent idle"), "{}", rows[0]);
            assert!(rows[1].contains("provenance="), "{}", rows[1]);
            assert!(rows[2].contains("agent running"), "{}", rows[2]);
            let owner = host.manager().job_output_owner(&id).unwrap();
            let untouched = host
                .manager()
                .output_owner_state(&id, 1, OutputStream::Result, owner)
                .unwrap();
            assert_eq!(untouched.through, 0);
            assert!(!untouched.acknowledged && !untouched.released);
            let (summary, _) = host
                .manager()
                .output_summary(&id, 1, OutputStream::Result)
                .unwrap();
            assert!(summary.retained_bytes > 0);
            assert_eq!(summary.delivered_high_water, 0);
            Ok(last)
        })
    }
}

#[tokio::test]
async fn admitted_native_list_uses_original_mixed_store_order_and_current_agent_status() {
    let root = Temp(std::env::temp_dir().join(format!(
        "aw-native-jobs-list-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    )));
    std::fs::create_dir(&root.0).unwrap();
    std::fs::write(root.0.join("payload.txt"), "private payload").unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let store = SessionStore::in_memory().unwrap();
    let binding = SessionBinding {
        working_directory: root.0.clone(),
        tool_root: root.0.clone(),
        system_prompt: "system".into(),
        profile_hint: "fixture".into(),
        model_hint: "model".into(),
        destination_fingerprint: "0".repeat(64),
    };
    let (session, branch) = store
        .create(&actor, "first Agent", binding.clone())
        .unwrap();
    let first = store
        .agent_binding(&actor, &session.id, &branch.id)
        .unwrap();
    let first_ref = format!(
        "/d:{}/i:{}/p:{}/a:{}",
        first.domain_handle, first.identity_handle, first.project_handle, first.agent_handle
    );
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let options = LocalToolOptions::new(&root.0, ToolMode::ReadOnly);
    options.agent_jobs.replace(router).unwrap();
    let finite = Arc::new(Mutex::new(None));
    let expected = Arc::new(Mutex::new(Vec::new()));
    let started = Arc::new(Mutex::new(Vec::new()));
    let entered = Arc::new(AtomicUsize::new(0));
    let configured = configure_with_runtime(
        Agent::builder(
            Arc::new(Script {
                step: AtomicUsize::new(0),
                finite: finite.clone(),
            }),
            AgentOptions::new("fixture", "model"),
        ),
        actor.clone(),
        &options,
    )
    .unwrap();
    let mut agent = configured
        .builder
        .tool(NativeList {
            runtime: configured.job_runtime.unwrap(),
            expected: expected.clone(),
            started: started.clone(),
            entered: entered.clone(),
        })
        .build()
        .unwrap();
    agent
        .permit_registered_host_tool(actor.clone(), "native_jobs_list")
        .unwrap();
    let (view, journal) = store.activate(&actor, &session.id, &branch.id).unwrap();
    agent
        .load_history(view.history, Some(Arc::new(journal)))
        .unwrap();
    agent
        .bind_execution_owner(store.agent_execution_binding(&actor, &first_ref).unwrap())
        .unwrap();
    let admitted = agent
        .prompt("expose one finite Job", pending::<()>(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(admitted.outcome, Outcome::Completed);
    let finite_ref = finite.lock().unwrap().clone().unwrap();

    let (second_session, second_branch) = store.create(&actor, "second Agent", binding).unwrap();
    let second = store
        .agent_binding(&actor, &second_session.id, &second_branch.id)
        .unwrap();
    let second_ref = format!(
        "/d:{}/i:{}/p:{}/a:{}",
        second.domain_handle, second.identity_handle, second.project_handle, second.agent_handle
    );
    *expected.lock().unwrap() = vec![second_ref, finite_ref, first_ref];
    for name in ["jobs_get", "jobs_read", "jobs_ack", "jobs_cancel"] {
        agent
            .revoke_registered_source_tool(&actor, name, &ToolSource::trusted_host())
            .unwrap();
    }
    let completed = agent
        .prompt("list original mixed owners", pending::<()>(), |event| {
            if let AgentEvent::ToolStarted { record, .. } = event {
                started.lock().unwrap().push(record.call.id.clone());
            }
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(completed.outcome, Outcome::Completed);
    assert_eq!(entered.load(Ordering::SeqCst), 1);
    assert!(!agent.needs_reconciliation());
    let restored = store
        .read_branch_view(&actor, &session.id, &branch.id)
        .unwrap();
    let record = restored
        .history
        .turns
        .last()
        .unwrap()
        .tool_records
        .iter()
        .find(|record| record.call.name == "native_jobs_list")
        .unwrap();
    assert_eq!(record.effect, ToolEffect::Read);
    assert_eq!(record.status, ToolStatus::Succeeded);
    record
        .output
        .as_ref()
        .unwrap()
        .validate_with_limit(1024)
        .unwrap();
}
