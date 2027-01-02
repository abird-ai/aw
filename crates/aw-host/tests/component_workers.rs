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
    env, process,
    sync::{Arc, Barrier},
    thread,
    time::Duration,
};

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    match (args.next().as_deref(), args.next()) {
        (Some("__aw-component-worker-v1"), None) => team::serve(false, handler()),
        (Some("__aw-component-worker-v1-sandboxed"), None) => team::serve(true, handler()),
        (Some("__aw-agent-group-v1"), None) => agents::serve(
            false,
            Arc::new(aw_agent_core::resident::WithSpecialists(WorkerImage::new())),
        ),
        (Some("__aw-agent-group-v1-sandboxed"), None) => agents::serve(
            true,
            Arc::new(aw_agent_core::resident::WithSpecialists(WorkerImage::new())),
        ),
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
    let turn = agent.prompt(prompt).await?.into_record();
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
    let build = || {
        Agent::builder()
            .model(provider.clone(), AgentOptions::new("test", "echo"))
            .build()
    };
    let (mut a, mut b) = (build()?, build()?);
    group.bind(&first, &mut a)?;
    // Distinct IDs must not alias either the parent or a live sibling.
    let alias = |owner: &AgentExecutionBinding| {
        AgentExecutionBinding::from_trusted_host(owner.canonical_ref(), "other", "main")
            .map(|binding| cohort.session(binding))
    };
    assert!(select()?.prepare(&[], &alias(root.binding())?).is_err());
    let sibling = alias(left.binding())?;
    assert!(group
        .bind(&select()?.prepare(&[], &sibling)?, &mut b)
        .is_err());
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
            .prompt("abandoned")
            .cancel_when(cancel.cancelled())
            .on_output(|event| {
                if matches!(event, AgentEvent::Started { .. }) {
                    cancel.cancel();
                }
                Ok(())
            })
            .await?
            .into_record();
        assert_eq!(turn.outcome, Outcome::Cancelled);
        ask(&mut a, "a2", "a1 a2").await
    };
    tokio::try_join!(resume, ask(&mut b, "b2", "b1 b2"))?;
    Ok(())
}

struct Delegate;
impl Provider for Delegate {
    fn preflight(
        &self,
        intent: aw_agent_core::ModelIntent<'_>,
    ) -> Result<aw_agent_core::RequestSupport> {
        intent.text(true)
    }
    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        Box::pin(async move {
            call.revalidate()?;
            let request = call.request();
            let last = request.messages().last().unwrap();
            if matches!(request.tools(), [only] if only.name == "check_source") {
                if last.role != Role::Tool {
                    assert_eq!(last.content, "documentation query");
                    return ModelReply::calls(
                        vec![aw_agent_core::ToolCall {
                            id: "source".into(),
                            name: "check_source".into(),
                            arguments: serde_json::json!({"task":"one source"}),
                        }],
                        Default::default(),
                    );
                }
                assert_eq!(last.content, "checked");
                out.text("checked")?;
            } else if request.tools().is_empty() {
                assert!(matches!(last.content.as_str(), "exact diff" | "one source"));
                assert!(request
                    .messages()
                    .iter()
                    .all(|m| !matches!(m.content.as_str(), "private parent" | "private research")));
                out.text("checked")?;
            } else if last.role == Role::Tool {
                if request
                    .messages()
                    .iter()
                    .rev()
                    .find(|m| m.role == Role::User)
                    .is_some_and(|m| matches!(m.content.as_str(), "alias" | "veto"))
                {
                    out.text("denied")?;
                } else {
                    assert_eq!(last.content, "checked");
                    out.text("done")?;
                }
            } else {
                assert!(matches!(request.tools().len(), 1 | 3));
                return ModelReply::calls(
                    request
                        .tools()
                        .iter()
                        .map(|spec| aw_agent_core::ToolCall {
                            id: spec.name.clone(),
                            name: spec.name.clone(),
                            arguments: match spec.name.as_str() {
                                "delegate" => serde_json::json!({"agent":"research", "task":"documentation query"}),
                                "review" | "verify" => serde_json::json!({"task":"exact diff"}),
                                _ => panic!("unexpected offer"),
                            },
                        })
                        .chain([aw_agent_core::ToolCall {
                            id: "second-review".into(),
                            name: "review".into(),
                            arguments: serde_json::json!({"task":"exact diff"}),
                        }])
                        .collect::<Vec<_>>(),
                    Default::default(),
                );
            }
            Ok(ModelReply::answer(Default::default()))
        })
    }
}

async fn placed_specialists(worker: Worker) -> Result<()> {
    use aw_agent_core::{AccountDescriptor, PrincipalId, ProviderAccounts};
    use std::sync::atomic::{AtomicU64, Ordering};
    let worker = worker.threads(3)?;
    let supervisor = Supervisor::new().support(worker.clone());
    let cohort = supervisor.cohort();
    let shared = supervisor.agent_group(&cohort, worker.clone())?;
    let choices = Children::new(Child::WithParent)
        .offer("own", Child::Own(worker.clone()))?
        .offer("shared", Child::Shared(shared))?;
    let plan = Execution::per_session(worker).children(choices);
    let session = |id: &str| {
        AgentExecutionBinding::from_trusted_host(format!("/d:test/i:host/a:{id}"), id, "main")
            .map(|s| cohort.session(s))
    };
    let root = session("root")?;
    let parent = supervisor.prepare(&plan, &[], &root)?;
    let grants = parent
        .child_offers()
        .map(|o| o.grant(None, 7))
        .collect::<Result<Vec<_>>>()?;
    let bind = |label| parent.resolve_child(None, label, 7, &grants);
    let (local, own, grouped) = (session("review")?, session("research")?, session("verify")?);
    let left = bind(None)?.prepare(&[], &local)?;
    let right = bind(Some("own"))?.prepare(&[], &own)?;
    let shared = bind(Some("shared"))?.prepare(&[], &grouped)?;
    let exe = env::current_exe()?;
    let workers = Arc::new(agents::Group::start(&parent, &exe).await?);
    let own_group = agents::Group::start(&right, &exe).await?;
    let shared_group = agents::Group::start(&shared, &exe).await?;
    let accounts = ProviderAccounts::new("local")?;
    let actor = PrincipalId::new("local")?;
    accounts.register(
        AccountDescriptor::personal("test", actor.clone(), "local", ["model".into()]),
        Arc::new(Delegate),
    )?;
    let selection = accounts.select(&actor, "test", "model")?;
    let reviewer = Agent::builder()
        .provider(selection.clone())
        .instructions("private reviewer")
        .build()?;
    let mut researcher = Agent::builder()
        .provider(selection.clone())
        .instructions("private research")
        .build()?;
    let mut agent = Agent::builder()
        .provider(selection)
        .instructions("private parent")
        .build()?;
    workers.bind(&parent, &mut agent)?;
    let offer = |name| reviewer.as_tool(name, "Check this diff");
    assert!(workers
        .place(&agent, &left, &own_group, offer("bad")?, || Ok(7))
        .is_err());
    assert!(workers
        .place(&agent, &right, &workers, offer("bad")?, || Ok(7))
        .is_err());
    assert!(workers
        .place(&agent, &right, &own_group, offer("stale")?, || Ok(8))
        .is_err());
    // A discovery Read must not own the worker lane. Reuse that exact
    // reservation below while retaining the Read.
    let catalog = aw_agent_core::Agents::new().insert(workers.place(
        &agent,
        &left,
        &workers,
        offer("review")?,
        || Ok(7),
    )?)?;
    let search = catalog.search_tool(&["review"], "find", "Find a reviewer", 1)?;
    drop(catalog);
    let generation = Arc::new(AtomicU64::new(7));
    // The checker's WithParent means the private research group, not root.
    own_group.bind(&right, &mut researcher)?;
    let checker = session("checker")?;
    let grant = right.child_offers().next().unwrap().grant(None, 9)?;
    let nested = right
        .resolve_child(None, None, 9, &[grant])?
        .prepare(&[], &checker)?;
    assert!(own_group
        .place(&researcher, &nested, &workers, offer("bad")?, || Ok(9))
        .is_err());
    let check = own_group.place(
        &researcher,
        &nested,
        &own_group,
        offer("check_source")?,
        || Ok(9),
    )?;
    let spare = session("unused-checker")?;
    let unused = right
        .resolve_child(None, None, 9, &[grant])?
        .prepare(&[], &spare)?;
    let check = own_group.place(&researcher, &unused, &own_group, check, || Ok(9))?;
    researcher.register_host_tool(Arc::new(check))?;
    assert!(researcher.fresh_execution_identity().is_err());
    let live = generation.clone();
    let research = workers.place_nested(
        &agent,
        &right,
        &own_group,
        researcher,
        ("research", "Check documentation"),
        move || Ok(live.load(Ordering::Acquire)),
    )?;
    agent.register_host_tool(Arc::new(
        aw_agent_core::Agents::new().insert(research)?.as_tool()?,
    ))?;
    for (name, prepared, target) in [
        ("review", &left, workers.as_ref()),
        ("verify", &shared, &shared_group),
    ] {
        let live = generation.clone();
        let placed = workers.place(&agent, prepared, target, offer(name)?, move || {
            Ok(live.load(Ordering::Acquire))
        })?;
        let tool = if name == "review" {
            let again = session("second-review")?;
            let next = bind(None)?.prepare(&[], &again)?;
            let live = generation.clone();
            workers.place(&agent, &next, target, placed, move || {
                Ok(live.load(Ordering::Acquire))
            })?
        } else {
            placed
        };
        agent.register_host_tool(Arc::new(tool))?;
    }
    drop(search);
    let extra = session("extra")?;
    let fourth = bind(None)?.prepare(&[], &extra)?;
    assert!(workers
        .place(&agent, &fourth, &workers, offer("busy")?, || Ok(7))
        .is_err());
    let turn = agent.prompt("check").await?;
    assert_eq!(
        turn.answer().and_then(|a| a.text()),
        Some("done"),
        "{:?}",
        turn.record().error
    );
    let receipts = turn.delegations();
    assert_eq!(receipts.len(), 5);
    let nested = receipts
        .iter()
        .find(|d| d.specialist == "check_source")
        .unwrap();
    let research = &receipts[nested.parent.unwrap()];
    assert_eq!(research.call_id, "delegate");
    assert_eq!(research.specialist, "research");
    assert_eq!(research.invocations.len(), 2);
    assert!(receipts
        .iter()
        .all(|d| d.outcome == Some(Outcome::Completed)));
    assert_eq!(
        receipts.iter().map(|d| d.invocations.len()).sum::<usize>(),
        6
    );
    // Keeping the parent and its evidence must not keep an unused lane busy.
    own_group.bind(&unused, &mut reviewer.fresh_execution_identity()?)?;
    agent.retire_session_worker().await?;
    drop(agent);

    // A new root uses the same prepared group, without re-registering its
    // reviewer between Turns. Two calls in one batch need independent lanes.
    use aw_agent_core::{hooks::child, Hooks};
    let finished = Arc::new(AtomicU64::new(0));
    let observed = finished.clone();
    let hooks = Hooks::new()
        .before(child::start().named("review"), |cx, call| {
            if cx.turn_id() == 4 && call.id == "second-review" {
                return Ok(cx.deny());
            }
            Ok(cx.next())
        })
        .on(child::finished(), move |child| {
            if child.worker.is_some() && child.outcome == Some(Outcome::Completed) {
                observed.fetch_add(1, Ordering::Relaxed);
            }
        });
    let mut repeat = Agent::builder()
        .provider(reviewer.default_selection()?)
        .hooks(hooks)?
        .build()?;
    workers.bind(&parent, &mut repeat)?;
    let supplied = Arc::new(AtomicU64::new(0));
    let ids = supplied.clone();
    let pool = cohort.clone();
    let live = generation.clone();
    let review = workers.place_each(
        &repeat,
        &fourth,
        &workers,
        offer("review")?,
        move || Ok(live.load(Ordering::Acquire)),
        move || {
            let n = ids.fetch_add(1, Ordering::Relaxed);
            // Deliberately alias the first lane of the third batch.
            let address = if n == 4 { 3 } else { n };
            Ok(pool.session(AgentExecutionBinding::from_trusted_host(
                format!("/d:test/i:host/a:review-{address}"),
                format!("review-{n}"),
                "main",
            )?))
        },
    )?;
    repeat.register_host_tool(Arc::new(review))?;
    assert_eq!(supplied.load(Ordering::Relaxed), 0);
    for expected in [["extra", "review-0"], ["review-1", "review-2"]] {
        let turn = repeat.prompt("another diff").await?;
        assert_eq!(
            turn.answer().and_then(|a| a.text()),
            Some("done"),
            "{:?}",
            turn.record().error
        );
        assert!(turn
            .delegations()
            .iter()
            .map(|d| d.worker.as_ref().unwrap().session_id())
            .eq(expected));
    }
    for reason in ["alias", "veto"] {
        let denied = repeat.prompt(reason).await?;
        assert!(denied.delegations().is_empty());
        assert_eq!(denied.record().tool_records.len(), 2);
        assert!(denied
            .record()
            .tool_records
            .iter()
            .all(|r| r.status == aw_agent_core::ToolStatus::Denied));
        assert_eq!(finished.load(Ordering::Relaxed), 4);
    }
    // No abandoned pin holds a slot or redirects the failed call.
    assert_eq!(repeat.prompt("another diff").await?.delegations().len(), 2);
    generation.store(8, Ordering::Release);
    assert!(repeat.prompt("stale").await.is_err());
    assert_eq!(supplied.load(Ordering::Relaxed), 9);
    assert_eq!(finished.load(Ordering::Relaxed), 6);
    repeat.retire_session_worker().await?;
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
            shared_agents(worker.clone()).await?;
            placed_specialists(worker).await?;
        }
        Ok(())
    })
    .await
    .expect("component worker stalled")
}
