//! Harness-free: the same executable is the SDK owner and its private worker image.
#[path = "fixtures/session_worker.rs"]
mod session_worker;
#[path = "../src/test_support.rs"]
mod test_support;

use aw::session_process::{run_worker_with, SessionProcess};
use aw_agent_core::{
    resident::SessionExecutor, usage_for, Agent, AgentEvent, AgentOptions, ComponentVersion,
    ModelCall, ModelFuture, ModelIntent, ModelOutput, ModelReply, Outcome, Provider,
    RequestSupport, Result, Role, Tool, ToolCall, ToolOutput, ToolStatus, Turn, Usage,
    UsageSummary,
};
use aw_host::execution::{components::WorkerImage, Placement, Supervisor, Worker};
use serde_json::{json, Value};
use session_worker::{web_call, Image, Probe, NAME};
use std::{
    future::pending,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};

fn main() -> Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("__aw-session-worker-v1") => run_worker_with(false, &Image),
        Some("__aw-session-worker-v1-sandboxed") => run_worker_with(true, &Image),
        Some("__aw-component-worker-v1") => compute_image()?.serve(false),
        Some("__aw-test-paired") => paired_owner(),
        _ => owner(),
    }
}

#[tokio::main(flavor = "current_thread")]
async fn owner() -> Result<()> {
    tokio::time::timeout(Duration::from_secs(30), async {
        scenario(false).await?;
        #[cfg(target_os = "linux")]
        scenario(true).await?;
        lifecycle().await?;
        placed_tool().await?;
        native_read().await?;
        paired().await
    })
    .await
    .expect("Session worker scenario timed out")
}

const PROPOSAL_USAGE: Usage = Usage {
    input_tokens: Some(3),
    output_tokens: Some(2),
};

#[derive(Default)]
struct Loopback {
    sends: AtomicUsize,
    entered: tokio::sync::Notify,
}

impl Provider for Loopback {
    fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
        intent.text(true)
    }

    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        Box::pin(async move {
            call.revalidate()?;
            let send = self.sends.fetch_add(1, Ordering::Relaxed);
            let last = call.request().messages().last().unwrap();
            if last.role == Role::Tool {
                out.text("pid:")?;
                out.text(&last.content)?;
                return Ok(ModelReply::answer(Usage {
                    input_tokens: Some(7),
                    output_tokens: Some(1),
                }));
            }
            assert_eq!(last.role, Role::User);
            if last.content == "hold" {
                self.entered.notify_one();
                return pending().await;
            }
            if last.content == "partial" {
                out.text("not done")?;
                return ModelReply::from_parts(
                    aw_agent_core::CompletionMeta {
                        finish_reason: "length".into(),
                        usage: PROPOSAL_USAGE,
                    },
                    Vec::new(),
                    None,
                );
            }
            if last.content == "mixed" {
                return ModelReply::calls(
                    [json!({"abort":false}), json!({"abort":1})]
                        .into_iter()
                        .enumerate()
                        .map(|(index, arguments)| ToolCall {
                            id: format!("mixed-{send}-{index}"),
                            name: NAME.into(),
                            arguments,
                        })
                        .collect(),
                    PROPOSAL_USAGE,
                );
            }
            ModelReply::calls(
                vec![ToolCall {
                    id: format!("pid-{send}"),
                    name: if last.content == "read" { "read" } else { NAME }.into(),
                    arguments: if last.content == "read" {
                        json!({"path":"page","line":2,"lines":1,"numbered":false})
                    } else {
                        json!({"abort": last.content == "abort"})
                    },
                }],
                PROPOSAL_USAGE,
            )
        })
    }
}

fn session(
    executor: Option<Arc<dyn SessionExecutor>>,
) -> Result<(Agent, Arc<Loopback>, Arc<Probe>)> {
    let provider = Arc::new(Loopback::default());
    let probe = Arc::new(if executor.is_some() {
        Probe::default()
    } else {
        Probe::direct()
    });
    let options = AgentOptions::new("fixture", "pid");
    let mut agent = Agent::builder(provider.clone(), options).build()?;
    agent.register_host_tool(probe.clone())?;
    agent.set_session_executor(executor);
    Ok((agent, provider, probe))
}

async fn tool_pid(agent: &mut Agent) -> Result<u32> {
    let mut deltas = Vec::new();
    let turn = agent
        .prompt("pid", pending(), |event| {
            if let AgentEvent::Delta { turn_id, text } = event {
                deltas.push((*turn_id, text.clone()));
            }
            Ok(())
        })
        .await?;
    assert_eq!(turn.outcome, Outcome::Completed, "{turn:?}");
    assert_eq!(turn.tool_records.len(), 1);
    let record = &turn.tool_records[0];
    assert_eq!(record.status, ToolStatus::Succeeded);
    let output = record.output.as_ref().unwrap();
    assert_eq!(turn.answer, format!("pid:{}", output.content));
    assert_eq!(
        deltas,
        [
            (turn.id, "pid:".to_owned()),
            (turn.id, output.content.clone())
        ]
    );
    Ok(output.content.parse::<u32>().expect("Tool PID"))
}

// Normalize only rendered text, never IDs, invocation evidence or metering.
fn public_history(agent: &Agent, pid: u32) -> Value {
    let mut history = agent.history_state();
    let pid = pid.to_string();
    for turn in &mut history.turns {
        let output = turn.tool_records[0].output.as_mut().unwrap();
        output.content = output.content.replace(&pid, "<pid>");
        turn.answer = turn.answer.replace(&pid, "<pid>");
        for message in &mut turn.context_messages {
            message.content = message.content.replace(&pid, "<pid>");
        }
    }
    json!(history)
}

fn interrupted(turn: &Turn) {
    assert!(
        matches!(turn.outcome, Outcome::Failed | Outcome::Cancelled),
        "{turn:?}"
    );
    assert_eq!(turn.invocations.len(), 1);
    assert_eq!(
        turn.invocations[0].meta.as_ref().unwrap().usage,
        PROPOSAL_USAGE
    );
    assert_eq!(turn.tool_records.len(), 1);
    assert_eq!(turn.tool_records[0].status, ToolStatus::Interrupted);
    assert_eq!(turn.tool_records[0].call.arguments, json!({"abort": true}));
}

async fn scenario(sandboxed: bool) -> Result<()> {
    let executor = Arc::new(SessionProcess::new(std::env::current_exe()?, sandboxed)?);
    let (mut a, provider, probe) = session(Some(executor.clone()))?;
    let (mut b, _, _) = session(Some(executor.clone()))?;
    let a_pid = tool_pid(&mut a).await?;
    let b_pid = tool_pid(&mut b).await?;
    assert_ne!(a_pid, b_pid);
    assert_ne!(a_pid, std::process::id());
    assert_ne!(b_pid, std::process::id());
    assert_eq!(tool_pid(&mut a).await?, a_pid);

    let (mut local, _, _) = session(None)?;
    let local_pid = tool_pid(&mut local).await?;
    assert_eq!(local_pid, std::process::id());
    assert_eq!(tool_pid(&mut local).await?, local_pid);
    assert_eq!(public_history(&a, a_pid), public_history(&local, local_pid));
    let usage = usage_for(a.turns(), a.actor());
    assert_eq!(usage, usage_for(local.turns(), local.actor()));
    assert_eq!(
        usage,
        UsageSummary {
            model_calls: 4,
            input_tokens: Some(20),
            output_tokens: Some(6),
            calls_without_complete_usage: 0,
        }
    );

    let mut started = None;
    let lost = a
        .prompt("abort", pending(), |event| {
            if let AgentEvent::ToolStarted { record, .. } = event {
                assert!(
                    started.replace(record.clone()).is_none(),
                    "duplicate intent"
                );
            }
            Ok(())
        })
        .await?;
    interrupted(&lost);
    assert!(a.residence_lost());
    let mut intent = started.expect("missing acknowledged Tool intent");
    assert_eq!(intent.status, ToolStatus::Running);
    let (call_id, pid) = probe.abort.get().expect("Tool did not reach the abort");
    assert_eq!(call_id, &intent.call.id);
    assert_eq!(pid, &json!(a_pid));
    intent.status = ToolStatus::Interrupted;
    assert_eq!(lost.tool_records, [intent]);
    assert_eq!(a.retryable_prompt(), None);

    assert_eq!(tool_pid(&mut b).await?, b_pid);
    assert_eq!(a.turns().len(), 3);
    // Two completed call/answer pairs and just the abort proposal.
    assert_eq!(provider.sends.load(Ordering::Relaxed), 5);

    // Check exact paired evidence: the valid sibling was never malformed.
    let (mut resident, _, _) = session(Some(executor))?;
    let (mut local, _, _) = session(None)?;
    let expected = local.prompt("mixed", pending(), |_| Ok(())).await?;
    let mixed = resident.prompt("mixed", pending(), |_| Ok(())).await?;
    assert_eq!(mixed.outcome, Outcome::Completed, "{mixed:?}");
    assert_eq!(mixed.tool_records.len(), 2);
    assert_eq!(mixed.tool_records, expected.tool_records);
    assert_ne!(mixed.tool_records[0].output, mixed.tool_records[1].output);
    let partial = resident.prompt("partial", pending(), |_| Ok(())).await?;
    assert_eq!(partial.outcome, Outcome::Incomplete, "{partial:?}");
    assert_eq!(partial.answer, "not done");
    assert!(!resident.residence_lost());
    tool_pid(&mut resident).await?;
    Ok(())
}

// Observe the real lease without signalling an OS process by PID.
struct Observed {
    process: SessionProcess,
    death: std::sync::OnceLock<aw_agent_core::CancellationToken>,
}

impl SessionExecutor for Observed {
    fn open(&self) -> Box<dyn aw_agent_core::resident::SessionWorker> {
        let lease = self.process.open();
        assert!(
            self.death.set(lease.stopped()).is_ok(),
            "unexpected relaunch"
        );
        lease
    }
}

async fn lifecycle() -> Result<()> {
    let process = SessionProcess::new(std::env::current_exe()?, false)?;
    let observed = Arc::new(Observed {
        process: process.clone(),
        death: Default::default(),
    });
    let (mut idle, provider, _) = session(Some(observed.clone()))?;
    tool_pid(&mut idle).await?;
    observed.death.get().unwrap().cancel();
    idle.reset()?;
    assert!(idle.residence_lost());
    assert!(idle.prompt("pid", pending(), |_| Ok(())).await.is_err());
    assert_eq!(provider.sends.load(Ordering::Relaxed), 2);

    // After preparation, before provider disclosure: same Tool name, new grant.
    let (mut a, provider, _) = session(Some(Arc::new(process.clone())))?;
    let mut authority = a.fresh_execution_identity()?;
    let actor = a.actor().clone();
    let denied = a
        .prompt("pid", pending(), |event| {
            if matches!(event, AgentEvent::Started { .. }) {
                authority.revoke_registered_source_tool(
                    &actor,
                    NAME,
                    &aw_agent_core::ToolSource::trusted_host(),
                )?;
                authority.permit_registered_host_tool(actor.clone(), NAME)?;
            }
            Ok(())
        })
        .await?;
    assert_eq!(denied.outcome, Outcome::Failed);
    assert_eq!(provider.sends.load(Ordering::Relaxed), 0);
    assert!(!a.residence_lost());

    // Dropping the driver after admission is not a settled cancellation.
    let (mut dropped, provider, _) = session(Some(Arc::new(process)))?;
    tokio::select! {
        _ = provider.entered.notified() => (),
        result = dropped.prompt("hold", pending(), |_| Ok(())) => panic!("driver returned: {result:?}"),
    }
    assert!(dropped.residence_lost());
    assert!(dropped.prompt("pid", pending(), |_| Ok(())).await.is_err());
    assert_eq!(provider.sends.load(Ordering::Relaxed), 1);
    Ok(())
}

// serve() owns one memory Session. Keep B live under the same SDK host and executor.
#[tokio::main(flavor = "current_thread")]
async fn paired_owner() -> Result<()> {
    use std::io::Read;

    let executor = Arc::new(SessionProcess::new(std::env::current_exe()?, false)?);
    let (mut a, provider, probe) = session(Some(executor.clone()))?;
    let (mut b, _, _) = session(Some(executor))?;
    let a_pid = tool_pid(&mut a).await?;
    let b_pid = tool_pid(&mut b).await?;
    assert_ne!(a_pid, b_pid);
    assert_ne!(a_pid, std::process::id());
    assert_ne!(b_pid, std::process::id());

    let (stop, stopped) = tokio::sync::oneshot::channel();
    let server = aw::web::serve(a, ([127, 0, 0, 1], 0).into(), async move {
        let _ = stopped.await;
    });
    let sibling = async {
        // The browser signals only after reading the original settled receipt.
        tokio::task::spawn_blocking(|| std::io::stdin().read_exact(&mut [0]))
            .await
            .unwrap()?;
        let (_, pid) = probe.abort.get().expect("web Tool did not reach abort");
        assert_eq!(pid, &json!(a_pid));
        assert_eq!(tool_pid(&mut b).await?, b_pid);
        assert_eq!(provider.sends.load(Ordering::Relaxed), 3);
        stop.send(()).unwrap();
        Ok(())
    };
    tokio::try_join!(server, sibling)?;
    Ok(())
}

async fn paired() -> Result<()> {
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

    // The public foreground launcher announces its ephemeral address and code on stderr.
    let mut owner = tokio::process::Command::new(std::env::current_exe()?)
        .arg("__aw-test-paired")
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut lines = BufReader::new(owner.stderr.take().unwrap().take(8192)).lines();
    let url = lines.next_line().await?.expect("web listener announcement");
    let address = url
        .strip_prefix("aw web: http://")
        .unwrap()
        .parse()
        .unwrap();
    let code = loop {
        let line = lines.next_line().await?.expect("web pairing announcement");
        if line.starts_with("Pairing code ") {
            break line.rsplit_once(": ").unwrap().1.to_owned();
        }
    };
    let (_, cookie) = web_call(address, "pair", "", Some(&json!({"code": code}))).await?;
    let cookie = cookie.expect("paired browser cookie");
    let snapshot = async || -> Result<aw::web::Snapshot> {
        let (view, _) = web_call(address, "session", &cookie, None).await?;
        Ok(serde_json::from_value(view).unwrap())
    };
    let before = snapshot().await?;
    assert_eq!(before.turns.len(), 1);
    let command = json!({
        "request_id": "abort", "expected_revision": before.revision, "prompt": "abort"
    });
    let (mut receipt, _) = web_call(address, "prompts", &cookie, Some(&command)).await?;
    assert_eq!(receipt["state"], "accepted");
    assert!(receipt["run_id"].is_u64());
    let after = loop {
        let view = snapshot().await?;
        if !view.busy {
            break view;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    assert_eq!(after.instance, before.instance);
    assert_eq!(after.turns.len(), 2);
    assert_eq!(json!(after.turns[0]), json!(before.turns[0]));
    assert!(after.needs_reconciliation);
    interrupted(&after.turns[1]);
    let (settled, _) = web_call(address, "prompts", &cookie, Some(&command)).await?;
    receipt["state"] = "settled".into();
    assert_eq!(settled, receipt);
    owner.stdin.take().unwrap().write_all(&[1]).await?;
    let status = owner.wait().await?;
    assert!(status.success(), "paired owner: {status}");
    Ok(())
}

fn compute_image() -> Result<WorkerImage> {
    let mut image = WorkerImage::new();
    image.tool(
        Probe::default().spec(),
        ComponentVersion::new("pid-v1", 1)?,
        |args| Probe::default().validate(args),
        |args, _| {
            assert_eq!(
                std::env::args().nth(1).as_deref(),
                Some("__aw-component-worker-v1")
            );
            if args["abort"] == true {
                std::process::abort();
            }
            Ok(ToolOutput::text(std::process::id().to_string()))
        },
    )?;
    Ok(image)
}

// The Agent stays direct. Only this versioned Read crosses the component port.
async fn placed_tool() -> Result<()> {
    let worker = Worker::process().threads(2)?;
    let supervisor = Supervisor::new().support(worker.clone());
    let group = supervisor.component_group(&supervisor.cohort(), worker)?;
    let shared = Placement::shared(&group);
    let deployment = compute_image()?.deploy(std::env::current_exe()?);
    let ready = deployment.start_shared(&shared).await?;
    let bind = async |placement: Placement| {
        let provider = Arc::new(Loopback::default());
        let builder = Agent::builder(provider.clone(), AgentOptions::new("fixture", "pid"));
        let mut agent = deployment
            .agent(builder)
            .shared(ready.clone())?
            .bind(NAME, &placement)
            .await?
            .finish()
            .build()?;
        agent.permit_registered_host_tool(agent.actor().clone(), NAME)?;
        Ok::<_, aw_agent_core::Error>((agent, provider))
    };
    let (mut a, provider) = bind(shared.clone()).await?;
    let (mut b, _) = bind(shared).await?;
    let (mut c, provider_c) = bind(Placement::per_call(Worker::process())).await?;
    let (private, _) = bind(Placement::per_agent(Worker::process())).await?;
    assert!(private.fresh_execution_identity().is_err());
    assert!(a.fresh_execution_identity().is_ok());
    drop(private);
    let (left, right) = tokio::try_join!(tool_pid(&mut a), tool_pid(&mut b))?;
    assert_ne!(left, std::process::id());
    assert_eq!(left, right);
    let first = tool_pid(&mut c).await?;
    assert_ne!(first, left);
    interrupted(&a.prompt("abort", pending(), |_| Ok(())).await?);
    assert_eq!(provider.sends.load(Ordering::Relaxed), 3);
    assert_eq!(
        b.prompt("pid", pending(), |_| Ok(())).await?.tool_records[0].status,
        ToolStatus::Interrupted
    );
    assert_ne!(tool_pid(&mut c).await?, first);

    // A separate placement cannot silently collapse into a Session image.
    c.set_session_executor(Some(Arc::new(SessionProcess::new(
        std::env::current_exe()?,
        false,
    )?)));
    assert!(matches!(
        c.prompt("pid", pending(), |_| Ok(())).await,
        Err(aw_agent_core::Error::Config(_))
    ));
    assert_eq!(provider_c.sends.load(Ordering::Relaxed), 4);
    Ok(())
}

// The stock binary, not the test image. Both projections exercise the
// original routed registration; the confined image cannot open the file.
async fn native_read() -> Result<()> {
    use aw_tools_adapter::{configure, LocalToolOptions, ToolMode};
    use std::fs;
    let root = test_support::temp_dir("resident-read");
    let file = root.join("page");
    fs::write(&file, "one\ntwo\nthree\n")?;
    let mut options = LocalToolOptions::new(&root, ToolMode::ReadOnly);
    options.selected_tools = vec!["read".into()];
    let build = || {
        let builder = Agent::builder(
            Arc::new(Loopback::default()),
            AgentOptions::new("test", "read"),
        );
        configure(builder, aw_agent_core::PrincipalId::new("local")?, &options)?.build()
    };
    let mut direct = build()?;
    let expected = direct.prompt("read", pending(), |_| Ok(())).await?;
    let mut isolated = build()?;
    isolated.set_session_executor(Some(Arc::new(SessionProcess::new(
        env!("CARGO_BIN_EXE_aw").into(),
        cfg!(target_os = "linux"),
    )?)));
    let observed = isolated.prompt("read", pending(), |_| Ok(())).await?;
    assert_eq!(observed.outcome, Outcome::Completed, "{observed:?}");
    assert_eq!(observed.tool_records, expected.tool_records);
    assert_eq!(observed.tool_records[0].status, ToolStatus::Succeeded);
    assert!(observed.answer.contains("two"));
    drop((direct, isolated));
    fs::remove_file(file)?;
    fs::remove_dir(root)?;
    Ok(())
}
