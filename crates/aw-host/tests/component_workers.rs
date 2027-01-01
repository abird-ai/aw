//! Harness-free: re-enter this executable before starting a runtime in the child.
use aw_agent_core::{
    Agent, AgentEvent, AgentExecutionBinding, AgentOptions, CancellationToken, ModelCall,
    ModelFuture, ModelOutput, ModelReply, Outcome, Provider, Result, Role,
};
use aw_host::execution::{
    agents,
    components::WorkerImage,
    team::{self, Handler, Team},
    Child, Children, Execution, Supervisor, Worker,
};
use std::{
    env,
    future::pending,
    process,
    sync::{Arc, Barrier},
    thread,
    time::Duration,
};

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    match (args.next().as_deref(), args.next()) {
        (Some("__aw-component-worker-v1"), None) => team::serve(false, handler()),
        (Some("__aw-component-worker-v1-sandboxed"), None) => team::serve(true, handler()),
        (Some("__aw-agent-group-v1"), None) => agents::serve(false, Arc::new(WorkerImage::new())),
        (Some("__aw-agent-group-v1-sandboxed"), None) => {
            agents::serve(true, Arc::new(WorkerImage::new()))
        }
        (Some(arg), _) if arg.starts_with("__aw-") => panic!("unexpected worker entry: {arg}"),
        _ => run(),
    }
}

const LANES: usize = 3;
struct Probe(Barrier);

fn handler() -> Arc<dyn Handler> {
    Arc::new(Probe(Barrier::new(LANES)))
}

impl Handler for Probe {
    fn call(&self, request: &[u8]) -> Result<Vec<u8>> {
        let tag = std::str::from_utf8(request).unwrap();
        match tag {
            // Both calls must be inside the worker before the third lane can
            // acknowledge entry or abort. Only a subsequent call releases them.
            "left" | "right" => {
                self.0.wait();
                self.0.wait();
            }
            "entered" | "release" => {
                self.0.wait();
            }
            "abort" | "exit" => {
                self.0.wait();
                if tag == "exit" {
                    process::exit(86);
                }
                process::abort();
            }
            "confined" => assert_eq!(
                std::fs::metadata("/").unwrap_err().kind(),
                std::io::ErrorKind::PermissionDenied
            ),
            "ping" => {}
            _ => panic!("unexpected probe: {tag}"),
        }
        let lane = format!("{:?}", thread::current().id());
        Ok(serde_json::to_vec(&(tag, process::id(), lane)).unwrap())
    }
}

async fn observe(team: &Team, tag: &str) -> Result<(u32, String)> {
    let bytes = team.call(tag.as_bytes()).await?;
    let (echo, pid, lane): (&str, u32, String) = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(echo, tag);
    assert_ne!(pid, process::id());
    Ok((pid, lane))
}

async fn exercise(worker: Worker) -> Result<()> {
    let exe = env::current_exe()?;
    let worker = worker.threads(LANES)?;
    let team = Team::start(&worker, &exe, handler()).await?;
    let peer = team.clone();

    // Dispatch in order; the third reply must arrive first. Drop only left.
    let mut right = std::pin::pin!(observe(&peer, "right"));
    let (pid, lane) = tokio::select! {
        biased;
        result = team.call(b"left") => panic!("left returned early: {result:?}"),
        result = &mut right => panic!("right returned early: {result:?}"),
        entered = observe(&team, "entered") => entered?,
    };
    let (survivor, release) = tokio::join!(right, observe(&team, "release"));
    let (peer_pid, peer_lane) = survivor?;
    assert_eq!(pid, peer_pid);
    assert_ne!(lane, peer_lane);
    assert_eq!(release?.0, pid);

    // Compute denies the signal syscalls used by libc abort. Exit directly
    // there rather than depending on a libc-specific fallback trap.
    let (ping, loss) = if worker.profile().is_some() {
        ("confined", "exit")
    } else {
        ("ping", "abort")
    };
    assert_eq!(observe(&team, ping).await?.0, pid);

    // Compare live generations so PID reuse cannot mask sharing.
    let fresh = Team::start(&worker, &exe, handler()).await?;
    let fresh_pid = observe(&fresh, ping).await?.0;
    assert_ne!(fresh_pid, pid);

    let (left, right, crash) = tokio::join!(
        team.call(b"left"),
        peer.call(b"right"),
        team.call(loss.as_bytes()),
    );
    assert!(left.is_err() && right.is_err() && crash.is_err());
    assert!(peer.call(b"ping").await.is_err(), "lost team restarted");
    assert_eq!(observe(&fresh, ping).await?.0, fresh_pid);
    Ok(())
}

// Neither Session can finish until both residents have requested a model reply.
struct PairedEcho(tokio::sync::Barrier);

impl Provider for PairedEcho {
    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        let messages = call.request().messages();
        Box::pin(async move {
            self.0.wait().await;
            let prompts: Vec<_> = messages
                .iter()
                .filter(|m| m.role == Role::User)
                .map(|m| m.content.as_str())
                .collect();
            out.text(&prompts.join(" "))?;
            Ok(ModelReply::answer(Default::default()))
        })
    }
}

async fn ask(agent: &mut Agent, prompt: &str, expected: &str) -> Result<()> {
    let turn = agent.prompt(prompt, pending(), |_| Ok(())).await?;
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    assert_eq!(turn.answer, expected);
    Ok(())
}

async fn shared_agents(worker: Worker) -> Result<()> {
    let worker = worker.threads(2)?;
    let supervisor = Supervisor::new().support(worker.clone());
    let cohort = supervisor.cohort();
    let shared = supervisor.agent_group(&cohort, worker)?;
    let plan = Execution::local().children(Children::new(Child::Shared(shared)));
    let session = |id: &str| {
        AgentExecutionBinding::from_trusted_host(format!("/d:test/i:host/a:{id}"), id, "main")
            .map(|binding| cohort.session(binding))
    };
    let (root, left, right) = (session("root")?, session("left")?, session("right")?);
    let parent = supervisor.prepare(&plan, &[], &root)?;
    let grants = [parent.child_offers().next().unwrap().grant(None, 1)?];
    let select = || parent.resolve_child(None, None, 1, &grants);
    let first = select()?.prepare(&[], &left)?;
    let second = select()?.prepare(&[], &right)?;

    let group = agents::Group::start(&first, &env::current_exe()?).await?;
    let provider = Arc::new(PairedEcho(tokio::sync::Barrier::new(2)));
    let build = || Agent::builder(provider.clone(), AgentOptions::new("test", "echo")).build();
    let (mut a, mut b) = (build()?, build()?);
    group.bind(&first, &mut a)?;
    group.bind(&second, &mut b)?;
    assert!(a
        .session_executor()
        .unwrap()
        .check_binding(b.execution_binding())
        .is_err());
    tokio::try_join!(ask(&mut a, "a1", "a1"), ask(&mut b, "b1", "b1"))?;

    // Continue was sent, but the pending Model frame belongs only to this lease.
    let resume = async {
        let cancel = CancellationToken::new();
        let turn = a
            .prompt("abandoned", cancel.cancelled(), |event| {
                if matches!(event, AgentEvent::Started { .. }) {
                    cancel.cancel();
                }
                Ok(())
            })
            .await?;
        assert_eq!(turn.outcome, Outcome::Cancelled);
        ask(&mut a, "a2", "a1 a2").await
    };
    tokio::try_join!(resume, ask(&mut b, "b2", "b1 b2"))?;
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn run() -> Result<()> {
    tokio::time::timeout(Duration::from_secs(30), async {
        for worker in [
            Worker::process(),
            #[cfg(target_os = "linux")]
            Worker::sandboxed(aw_host::execution::SandboxProfile::Compute),
        ] {
            exercise(worker.clone()).await?;
            shared_agents(worker).await?;
        }
        Ok(())
    })
    .await
    .expect("component worker stalled")
}
