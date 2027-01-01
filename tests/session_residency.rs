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
        Some("__aw-test-mcp") => session_worker::mcp(),
        _ => owner(),
    }
}

#[tokio::main(flavor = "current_thread")]
async fn owner() -> Result<()> {
    tokio::time::timeout(Duration::from_secs(30), async {
        #[cfg(target_os = "linux")]
        if std::env::args().nth(1).as_deref() == Some("--delegated") {
            delegated().await?;
            return native_tools(true).await;
        }
        scenario(false).await?;
        #[cfg(target_os = "linux")]
        scenario(true).await?;
        lifecycle().await?;
        placed_tool().await?;
        authored().await?;
        native_tools(false).await?;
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
            if last.content == "wave" {
                return ModelReply::calls([1,3].map(|line| ToolCall {
                    id:format!("line-{line}"),name:"read".into(),
                    arguments:json!({"parallel":true,"path":"page","line":line,"lines":1,"numbered":false}),
                }).to_vec(),PROPOSAL_USAGE);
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
            let (name, arguments) = match last.content.as_str() {
                "read" => (
                    "read",
                    json!({"path":"page","line":2,"lines":1,"numbered":false}),
                ),
                "write" => ("write", json!({"path":"published","content":"once"})),
                "batch" => ("batch", json!({"ops":[["read",{"path":"page"}]]})),
                "bash" => ("bash", json!({"command":"printf session-process"})),
                "limited-shell" => (
                    "bash",
                    json!({"command":r#"IFS=: read -r id controllers group < /proc/self/cgroup; printf 'session-process:%s' "$(<"/sys/fs/cgroup$group/../pids.max")""#}),
                ),
                "jobs" => ("jobs_list", json!({})),
                "mcp" => ("mcp__fixture__echo", json!({"text":"source-bound"})),
                "state" => (session_worker::STATE, json!({})),
                "parent" => (session_worker::PARENT, json!({"abort":false})),
                _ => (NAME, json!({"abort": last.content == "abort"})),
            };
            ModelReply::calls(
                vec![ToolCall {
                    id: format!("pid-{send}"),
                    name: name.into(),
                    arguments,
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

#[cfg(target_os = "linux")]
async fn delegated() -> Result<()> {
    use aw_host::execution::{Execution, Scope, Support};
    let exe = std::env::current_exe()?;
    let worker = Worker::process().resources("cpu-quota=90%".parse()?)?;
    let policy = Arc::new(
        SessionProcess::for_worker(exe.clone(), &worker)?
            .resources("tasks-max=16,memory-max=256MiB".parse()?)?,
    );
    let (mut a, _, _) = session(Some(policy.clone()))?;
    let (mut b, _, _) = session(Some(policy))?;
    let root = a.resource_domain().unwrap().clone();
    assert_ne!(Some(&root), b.resource_domain());
    // Switching persisted Sessions must not inherit the previous Agent's Jobs.
    let fresh = a.fresh_execution_identity()?;
    let independent = fresh.resource_domain().unwrap();
    assert_ne!(independent, &root);
    assert_eq!(independent.limits(), root.limits());
    let (child, _, _) = session(a.session_executor())?;
    assert_eq!(child.resource_domain(), Some(&root));
    let pid = tool_pid(&mut a).await?;
    let other = tool_pid(&mut b).await?;
    let path = |pid| {
        let membership = std::fs::read_to_string(format!("/proc/{pid}/cgroup")).unwrap();
        std::path::Path::new("/sys/fs/cgroup").join(membership.trim().strip_prefix("0::/").unwrap())
    };
    assert_ne!(path(pid).ancestors().nth(2), path(other).ancestors().nth(2));
    assert_eq!(
        std::fs::read_to_string(path(pid).join("../cpu.max"))?.trim(),
        "90000 100000"
    );
    assert_eq!(tool_pid(&mut a).await?, pid);
    assert!(root.usage()?.tasks.unwrap() > 0);
    a.retire_session_worker().await?;
    assert_eq!(root.usage()?.tasks, Some(0));
    assert_eq!(tool_pid(&mut b).await?, other);
    b.retire_session_worker().await?;

    let supervisor = Supervisor::new()
        .support(worker.clone())
        .support(Worker::process());
    let cohort = supervisor.cohort();
    let owner = cohort.session(aw_agent_core::AgentExecutionBinding::from_trusted_host(
        "/d:a/i:a/p:a/a:a",
        "worker",
        "main",
    )?);
    let pins = [cohort.tool(
        aw_agent_core::ToolSource::trusted_host(),
        ComponentVersion::new("pid-v1", 1)?,
        [Support::Worker(Scope::PerAgent, worker.clone())],
    )?];
    let plan = Execution::per_session(Worker::process())
        .resources("tasks-max=16".parse()?)
        .tools(Placement::per_agent(worker));
    let prepared = supervisor.prepare(&plan, &pins, &owner)?;
    let builder = Agent::builder(
        Arc::new(Loopback::default()),
        AgentOptions::new("fixture", "pid"),
    );
    let deployment = compute_image()?.deploy(exe.clone());
    let mut agent = deployment
        .agent(builder)
        .bind_route(NAME, &prepared.routes()[0])
        .await?
        .finish()
        .build()?;
    agent.permit_registered_host_tool(agent.actor().clone(), NAME)?;
    let mut agent = prepared.activate(agent, &exe)?;
    let team = tool_pid(&mut agent).await?;
    assert_eq!(
        std::fs::read_to_string(path(team).join("../../pids.max"))?.trim(),
        "16"
    );
    assert!(agent.resource_domain().unwrap().usage()?.tasks.unwrap() >= 2);
    agent.retire_session_worker().await?;
    Ok(())
}

async fn lifecycle() -> Result<()> {
    let process = SessionProcess::new(std::env::current_exe()?, false)?;
    // A required domain that cannot be realized is not a local fallback.
    let domain = aw_agent_core::ResourceDomain::new(Default::default());
    let capacity = Arc::new(tokio::sync::Semaphore::new(1));
    let limited = process.clone().with_capacity(capacity.clone());
    let (mut refused, provider, _) = session(Some(Arc::new(limited.clone().in_domain(domain))))?;
    assert!(refused.prompt("pid", pending(), |_| Ok(())).await.is_err());
    assert_eq!(provider.sends.load(Ordering::Relaxed), 0);

    assert_eq!(capacity.available_permits(), 1, "proven no-start");
    let limited = Arc::new(limited);
    let (mut first, _, _) = session(Some(limited.clone()))?;
    let (mut second, sends, _) = session(Some(limited))?;
    let pid = tool_pid(&mut first).await?;
    assert!(matches!(
        second.prompt("pid", pending(), |_| Ok(())).await,
        Err(aw_agent_core::Error::Unavailable(_))
    ));
    assert_eq!(sends.sends.load(Ordering::Relaxed), 0);
    first.retire_session_worker().await?;
    assert_eq!(capacity.available_permits(), 1);
    #[cfg(target_os = "linux")]
    assert!(!std::path::Path::new(&format!("/proc/{pid}")).exists());
    assert_ne!(tool_pid(&mut second).await?, pid);
    second.retire_session_worker().await?;

    // Raw spawn I/O alone does not prove no-start at the Process boundary.
    let invalid = SessionProcess::new(std::env::current_exe()?.join("missing"), false)?
        .with_capacity(capacity.clone());
    assert!(matches!(
        invalid.open().start().await,
        Err(aw_agent_core::Error::Io(_))
    ));
    assert_eq!(capacity.available_permits(), 0, "uncertain launch");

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

    // The resident Agent keeps the separate per-call placement.
    c.set_session_executor(Some(Arc::new(SessionProcess::new(
        std::env::current_exe()?,
        false,
    )?)));
    let separate = tool_pid(&mut c).await?;
    assert_ne!(separate, std::process::id());
    assert_ne!(tool_pid(&mut c).await?, separate);
    assert_eq!(provider_c.sends.load(Ordering::Relaxed), 8);

    // The same selection must also hold under a journaled authored parent.
    let (mut nested, _) = bind(Placement::per_call(Worker::process())).await?;
    nested.set_session_executor(c.session_executor());
    session_worker::Parent::install(&mut nested, true)?;
    journal(&mut nested, &std::env::temp_dir())?;
    let turn = nested.prompt("parent", pending(), |_| Ok(())).await?;
    assert_eq!(turn.outcome, Outcome::Completed, "{turn:?}");
    assert_eq!(turn.tool_records.len(), 2);
    assert!(turn.tool_records[1].authored.is_some());
    Ok(())
}

fn journal(agent: &mut Agent, root: &std::path::Path) -> Result<()> {
    let store = aw_store::SessionStore::in_memory()?;
    let (session, branch) = store.create(
        agent.actor(),
        "resident",
        aw_store::SessionBinding {
            working_directory: root.to_owned(),
            tool_root: root.to_owned(),
            system_prompt: String::new(),
            profile_hint: "fixture".into(),
            model_hint: "pid".into(),
            destination_fingerprint: "0".repeat(64),
        },
    )?;
    let (view, journal) = store.activate(agent.actor(), &session.id, &branch.id)?;
    agent.bind_execution_owner(aw_agent_core::AgentExecutionBinding::from_trusted_host(
        "/d:0/i:0/p:0/a:0",
        &session.id,
        &branch.id,
    )?)?;
    agent.load_history(view.history, Some(Arc::new(journal)))
}

async fn authored() -> Result<()> {
    let (mut agent, provider, _) = session(Some(Arc::new(SessionProcess::new(
        std::env::current_exe()?,
        false,
    )?)))?;
    let counter = Arc::new(session_worker::Counter::default());
    agent.register_host_tool(counter.clone())?;
    session_worker::Parent::install(&mut agent, false)?;
    journal(&mut agent, &std::env::temp_dir())?;
    let state = Arc::new(aw_agent_core::publication::channel(0u64).0);
    let writer = agent.bind_state_writer(agent.actor(), session_worker::STATE, state.clone())?;
    assert!(counter.writer.set(writer).is_ok());
    let turn = agent.prompt("parent", pending(), |_| Ok(())).await?;
    assert_eq!(turn.outcome, Outcome::Completed, "{turn:?}");
    assert_eq!(turn.tool_records.len(), 2);
    assert!(turn.tool_records[1].authored.is_some());
    assert_eq!(turn.tool_records[0].output, turn.tool_records[1].output);
    assert_eq!(provider.sends.load(Ordering::Relaxed), 2);
    assert_eq!(turn.answer, format!("pid:{}", tool_pid(&mut agent).await?));
    // Authored Reads deliberately exclude Tool hooks. Enable the result
    // observer only after both Read receipts have settled.
    agent.register_host_hook(counter.clone())?;
    for value in 1..=2 {
        let turn = agent.prompt("state", pending(), |_| Ok(())).await?;
        assert_eq!(turn.answer, format!("pid:published {value}"), "{turn:?}");
        assert_eq!(state.current()?.value, value);
        assert_eq!(counter.observed.load(Ordering::Relaxed), value as usize);
    }
    Ok(())
}

#[derive(Default)]
struct Review(AtomicUsize);
impl aw_tools_adapter::approval::ToolApprovalResponder for Review {
    fn approve_tool<'a>(
        &'a self,
        _: &'a std::path::Path,
        _: &'a aw_agent_core::InvocationContext,
        _: &'a aw_agent_core::AgentExecutionBinding,
        call: &'a ToolCall,
        binding: &'a aw_agent_core::tool::ToolBindingSnapshot,
        _: Option<aw_tools_adapter::approval::ShellApprovalContext>,
    ) -> aw_agent_core::JournalFuture<'a, ()> {
        assert_eq!(call.name, binding.name);
        assert!(matches!(call.name.as_str(), "write" | "bash"));
        self.0.fetch_add(1, Ordering::Relaxed);
        Box::pin(async { Ok(()) })
    }
}

// The stock binary, not the test image. Both projections exercise the
// original routed registration; the confined image cannot open the file.
async fn native_tools(constrained: bool) -> Result<()> {
    use aw_tools_adapter::{configure, LocalToolOptions, ToolMode};
    use std::fs;
    let root = test_support::temp_dir("resident-read");
    let file = root.join("page");
    fs::write(&file, "one\ntwo\nthree\n")?;
    let mut options = LocalToolOptions::new(&root, ToolMode::Workspace);
    options.require_write_approval = true;
    #[cfg(unix)]
    if let Some(shell) = std::env::var_os("AW_BASH") {
        options.mode = ToolMode::Trusted;
        options.bash = Some(shell.into());
        options.require_bash_approval = true;
    }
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
    let options_mcp = aw_mcp::Options {
        stdio: vec![format!("fixture={}", std::env::current_exe()?.display())],
        args: vec!["fixture=__aw-test-mcp".into()],
        allow: vec!["fixture:echo".into()],
        ..Default::default()
    };
    let process = SessionProcess::new(env!("CARGO_BIN_EXE_aw").into(), cfg!(target_os = "linux"))?;
    let process = if constrained {
        process.resources("memory-max=512MiB,tasks-max=57".parse()?)?
    } else {
        process
    };
    isolated.set_session_executor(Some(Arc::new(process)));
    assert_eq!(aw_mcp::attach(&mut isolated, &options_mcp).await?, 1);
    if constrained {
        assert!(isolated.resource_domain().unwrap().usage()?.tasks.unwrap() > 0);
    }
    journal(&mut isolated, &root)?;
    let observed = isolated.prompt("read", pending(), |_| Ok(())).await?;
    assert_eq!(observed.outcome, Outcome::Completed, "{observed:?}");
    assert_eq!(observed.tool_records, expected.tool_records);
    assert_eq!(observed.tool_records[0].status, ToolStatus::Succeeded);
    assert!(observed.answer.contains("two"));
    let wave = isolated.prompt("wave", pending(), |_| Ok(())).await?;
    let local = direct.prompt("wave", pending(), |_| Ok(())).await?;
    assert_eq!(wave.outcome, Outcome::Completed, "{wave:?}");
    assert_eq!(wave.tool_records, local.tool_records);
    assert_eq!(wave.tool_records.len(), 2);
    assert!(wave.answer.contains("three"), "{wave:?}");
    let mcp = isolated.prompt("mcp", pending(), |_| Ok(())).await?;
    assert_eq!(mcp.answer, "pid:source-bound", "{mcp:?}");
    let reviewer = Arc::new(Review::default());
    for prompt in ["write", "batch", "jobs", "bash"] {
        if prompt == "bash" && options.bash.is_none() {
            continue;
        }
        let turn = aw_tools_adapter::approval::with_responder(
            reviewer.clone(),
            isolated.prompt(
                if prompt == "bash" && constrained {
                    "limited-shell"
                } else {
                    prompt
                },
                pending(),
                |_| Ok(()),
            ),
        )
        .await?;
        assert_eq!(turn.outcome, Outcome::Completed, "{prompt}: {turn:?}");
        assert_eq!(
            turn.tool_records[0].status,
            ToolStatus::Succeeded,
            "{prompt}: {turn:?}"
        );
        if prompt == "bash" {
            assert!(
                turn.answer.contains(if constrained {
                    "session-process:57"
                } else {
                    "session-process"
                }),
                "{turn:?}"
            );
        }
    }
    assert_eq!(
        reviewer.0.load(Ordering::Relaxed),
        1 + usize::from(options.bash.is_some())
    );
    assert_eq!(fs::read_to_string(root.join("published"))?, "once");
    fs::remove_file(root.join("published"))?;
    drop((direct, isolated));
    fs::remove_file(file)?;
    fs::remove_dir(root)?;
    Ok(())
}
