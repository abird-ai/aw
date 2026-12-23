//! Two original Actors, one live ABI 3 gate and Store, separate Process layouts.
use super::*;
use aw::actor_owner::{AgentProcess, ProcessOwners};
use aw_agent_kernel::hook_contract::Continuation;
use aw_control::process_extension::{Body, DefinitionRef, Fault, Role, Token};
use aw_extensions::{
    Options, ProcessInstallation, ProcessInvocation, ProcessReplacement, ProcessWorkOwner,
    SelectedProcessMembers,
};
use tokio::sync::oneshot;

fn action_pin() -> DefinitionRef {
    DefinitionRef {
        owner: Token::new("demo").unwrap(),
        role: Role::Action,
        id: Token::new("probe").unwrap(),
        revision: Token::new("r1").unwrap(),
        contract_version: 1.try_into().unwrap(),
    }
}

fn gate(revision: &str, root: &Temp) -> (Options, DefinitionRef) {
    let pin = DefinitionRef {
        owner: Token::new("demo").unwrap(),
        role: Role::PromptHook,
        id: Token::new("gate").unwrap(),
        revision: Token::new(revision).unwrap(),
        contract_version: 1.try_into().unwrap(),
    };
    let manifest = json!({"name":"demo","revision":revision,"definitions":[{
        "definition":pin, "input_schema":{"type":"object"},
        "result_schema":{"enum":["allow","veto"]}, "requested_ports":[]
    }, {
        "definition":action_pin(), "input_schema":{"type":"string"},
        "result_schema":{"type":"string"}, "requested_ports":[]
    }]});
    let options = Options {
        abi: Some(3),
        processes: vec!["demo=/bin/sh".into()],
        pins: vec![format!("demo={revision}")],
        child_args: vec![
            concat!(
                "demo=",
                env!("CARGO_MANIFEST_DIR"),
                "/crates/aw-extensions/tests/action_peer.sh"
            )
            .into(),
            format!("demo={manifest}"),
            format!("demo={}", root.0.join("calls").display()),
        ],
        ..Default::default()
    };
    (options, pin)
}

struct Park(Mutex<Option<oneshot::Sender<(Continuation, HookEvent)>>>);
impl Hook for Park {
    fn name(&self) -> &str {
        "park-bash-result"
    }
    fn wants_stage(&self, stage: HookStage) -> bool {
        stage == HookStage::Tool
    }
    fn on_hook<'a>(&'a self, ctx: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            if matches!(&event, HookEvent::ToolResult { call, receipt, .. } if call.name == "bash" && !receipt.is_error)
            {
                let token = ctx.continuation.unwrap();
                self.0
                    .lock()
                    .unwrap()
                    .take()
                    .unwrap()
                    .send((token, event))
                    .unwrap();
                return Ok(HookFlow::Defer(token));
            }
            Ok(HookFlow::Next(Some(event)))
        })
    }
}

async fn bash_agent(
    root: &Temp,
    store: &SessionStore,
    actor: &PrincipalId,
) -> Result<JournalAgent> {
    let (session, branch) = store.create(actor, "reload", root.binding())?;
    let binding = store.agent_binding(actor, &session.id, &branch.id)?;
    let mut tools = LocalToolOptions::new(&root.0, ToolMode::Trusted);
    tools.selected_tools = vec!["bash".into()];
    tools.bash = bash_executable();
    tools.process_input = true;
    tools.agent_jobs.replace(Arc::new(agent_jobs::Router::new(
        store.clone(),
        actor.clone(),
        8,
    )?))?;
    Ok(JournalAgent::publish_bound(store, actor, Script::with_calls(vec![]), tools, binding).await)
}

async fn install_gate(
    registry: &ExtensionRegistry,
    owners: &ProcessOwners,
    root: &Temp,
) -> Result<(AgentProcess, Options)> {
    let (current, hook) = gate("r1", root);
    let installed = ProcessInstallation::install(
        registry,
        0,
        &current,
        SelectedProcessMembers {
            hooks: &[hook],
            actions: &[action_pin()],
            ..Default::default()
        },
    )
    .await?;
    Ok((owners.guard_process(installed), current))
}

fn detach_bash(script: &Script) {
    // Block until released by the test, bounded even on an assertion failure.
    script.then(
        "bash",
        json!({
            "command":"until [[ -e release ]]; do read -r -t 0.1 || :; done; printf ready",
            "interactive":true, "background":true, "timeout_secs":15
        }),
    );
}

async fn require_blocked(
    guarded: &mut AgentProcess,
    registry: &mut ExtensionRegistry,
    next: &Options,
    changed: &DefinitionRef,
    reason: &str,
) -> Result<()> {
    let expected = registry.revision()?;
    let reload = ProcessReplacement::Reload(std::slice::from_ref(changed));
    assert!(matches!(
        guarded.replace(registry, expected, next, None, reload).await,
        Err(Error::Conflict(why)) if why == reason
    ));
    assert!(
        matches!(guarded.withdraw(registry, expected), Err(Error::Conflict(why)) if why == reason)
    );
    assert_eq!(registry.revision()?, expected);
    assert!(!guarded.retired()?);
    registry.snapshot()?.hook(&guarded.members().hooks[0])?;
    Ok(())
}

#[tokio::test]
async fn shared_loss_requires_drain_before_exact_restart_without_replay() -> Result<()> {
    use ProcessReplacement::Restart;

    let state = Temp::empty();
    let store = SessionStore::open(&state.0.join("state"))?;
    let actor = PrincipalId::new("local")?;
    let first_root = Temp::empty();
    let second_root = Temp::empty();
    let mut first = bash_agent(&first_root, &store, &actor).await?;
    let mut second = bash_agent(&second_root, &store, &actor).await?;
    let first_owner = first.attach_owner(&store);
    let second_owner = second.attach_owner(&store);
    let owners = ProcessOwners::new(&[&first_owner, &second_owner])?;
    let mut registry = ExtensionRegistry::new();
    let (mut guarded, current) = install_gate(&registry, &owners, &state).await?;
    let calls = || std::fs::read_to_string(state.0.join("calls")).unwrap();
    let hook = guarded.members().hooks[0].clone();
    let key = guarded.members().callbacks.actions[0].clone();
    for agent in [&mut first.agent, &mut second.agent] {
        agent.register_host_hook(registry.snapshot()?.hook(&hook)?)?;
    }
    detach_bash(&second.script);
    second_owner.submit_bound_text(&second.agent, "start one Process")?;
    let turn = second_owner
        .run_once(&mut second.agent, |_| Ok(()))
        .await?
        .unwrap();
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    let receipt = turn.tool_records[0].output.as_ref().unwrap();
    let job = receipt.content.split_whitespace().next().unwrap();
    drop((first.agent, second.agent));

    // A sibling Action poisons the shared connection, not the detached Job.
    let action = registry.snapshot()?.action(&key)?;
    let weak = Arc::downgrade(&action);
    let call = ProcessInvocation {
        deadline: tokio::time::Instant::now() + Duration::from_secs(3),
        cancellation: &CancellationToken::new(),
        nested_calls: 0,
        setting: None,
    };
    assert_eq!(
        action
            .invoke(call, Body::new(json!("unknown")).unwrap())
            .await?,
        Err(Fault::UnknownOutcome)
    );
    drop(action);
    assert!(guarded.retired()?);
    assert!(matches!(
        guarded
            .replace(&mut registry, 1, &current, None, Restart)
            .await,
        Err(Error::Conflict("Agent finite work requires settlement"))
    ));
    std::fs::write(second_root.0.join("release"), []).unwrap();
    settled(&second.host, job).await?;
    assert!(matches!(
        guarded
            .replace(&mut registry, 1, &current, None, Restart)
            .await,
        Err(Error::Conflict("native definition still has live users"))
    ));
    assert!(weak.upgrade().is_some());
    drop(weak);
    let (next, changed) = gate("r2", &state);
    let reload = ProcessReplacement::Reload(std::slice::from_ref(&changed));
    assert!(matches!(
        guarded.replace(&mut registry, 1, &next, None, reload).await,
        Err(Error::Unavailable(_))
    ));
    assert!(matches!(
        guarded.withdraw(&mut registry, 1),
        Err(Error::Unavailable(_))
    ));
    assert!(matches!(
        guarded
            .replace(&mut registry, 1, &next, None, Restart)
            .await,
        Err(Error::Denied(
            "restart requires the original package revision"
        ))
    ));
    assert_eq!(registry.revision()?, 1);
    registry.snapshot()?.hook(&hook)?;
    registry.snapshot()?.action(&key)?;
    assert_eq!(
        calls(),
        "SDII",
        "no candidate launch or uncertain callback retry"
    );

    drop((owners, first_owner, second_owner));
    guarded
        .replace(&mut registry, 1, &current, None, Restart)
        .await?;
    assert_eq!(guarded.package_revision(), "r1");
    assert_eq!(registry.revision()?, 2);
    assert!(registry.snapshot()?.hook(&hook).is_err());
    assert!(registry.snapshot()?.action(&key).is_err());
    assert!(!guarded.retired()?);

    // The restarted offer still answers to the second Actor, even with no pins.
    let reserved = format!(
        "{}/t:{}/j:after-restart",
        agent_ref(&second.binding),
        turn.id
    );
    store.finite_job_exposure_reserve_new(&actor, &second.binding, "existing", &reserved, 8)?;
    require_blocked(
        &mut guarded,
        &mut registry,
        &next,
        &changed,
        "Agent finite work requires settlement",
    )
    .await?;
    assert_eq!(calls(), "SDIISD", "only the exact restart described a peer");
    store.finite_job_exposure_release_unpublished(
        &actor,
        &second.binding,
        "existing",
        &reserved,
    )?;
    guarded
        .replace(
            &mut registry,
            2,
            &next,
            None,
            ProcessReplacement::Reload(&[changed]),
        )
        .await?;
    assert_eq!(guarded.package_revision(), "r2");
    assert_eq!(guarded.withdraw(&mut registry, 3)?, 4);
    assert_eq!(calls(), "SDIISDSD", "no callback replay across generations");
    Ok(())
}

#[tokio::test]
async fn shared_package_requires_both_original_actors_to_drain() -> Result<()> {
    shared_drain(false).await?;
    shared_drain(true).await
}

async fn shared_drain(reverse: bool) -> Result<()> {
    let state = Temp::empty();
    let store = SessionStore::open(&state.0.join("state"))?;
    let actor = PrincipalId::new("local")?;
    // Distinct roots: one Actor's layout check cannot stand in for the other's.
    let first_root = Temp::empty();
    let root = Temp::empty();
    let mut first = bash_agent(&first_root, &store, &actor).await?;
    let mut target = bash_agent(&root, &store, &actor).await?;
    let first_owner = first.attach_owner(&store);
    let owner = target.attach_owner(&store);
    let owners = ProcessOwners::new(&[&first_owner, &owner])?;
    let mut registry = ExtensionRegistry::new();
    let (mut guarded, _) = install_gate(&registry, &owners, &state).await?;
    let mut grants = Vec::new();
    for agent in [&mut first.agent, &mut target.agent] {
        agent.register_host_hook(registry.snapshot()?.hook(&guarded.members().hooks[0])?)?;
        grants.push((
            agent.tool_binding_authority(),
            agent.permitted_tool_binding(&actor, "bash")?,
        ));
    }
    let (send, parked) = oneshot::channel();
    target
        .agent
        .register_host_hook(Arc::new(Park(Mutex::new(Some(send)))))?;
    let (next, changed) = gate("r2", &state);
    let reload = || ProcessReplacement::Reload(std::slice::from_ref(&changed));
    let calls = || std::fs::read_to_string(state.0.join("calls")).unwrap();

    // Both Actors are idle but the Agents still pin the original gate.
    require_blocked(
        &mut guarded,
        &mut registry,
        &next,
        &changed,
        "native definition still has live users",
    )
    .await?;
    assert_eq!(
        calls(),
        "SD",
        "a retained Hook must prevent candidate launch"
    );
    detach_bash(&first.script);
    detach_bash(&target.script);
    let accepted = owner.submit_bound_text(&target.agent, "start one Process")?;
    let turn = {
        let mut run = Box::pin(owner.run_once(&mut target.agent, |_| Ok(())));
        let (token, event) = tokio::select! {
            notice = parked => notice.unwrap(),
            ended = &mut run => panic!("Turn ended without parking: {ended:?}"),
        };
        let unsettled = "Actor admission is not settled";
        assert_eq!(owner.hook_custody()?.unresolved_agent_hooks, 1);
        require_blocked(&mut guarded, &mut registry, &next, &changed, unsettled).await?;
        owner.resolve_hook(token, HookFlow::Next(Some(event)))?;
        assert_eq!(owner.hook_custody()?.resolved_agent_hooks, 1);
        require_blocked(&mut guarded, &mut registry, &next, &changed, unsettled).await?;
        run.await?.unwrap()
    };
    assert_eq!(turn.id, accepted.admission.turn_id);
    assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
    assert_eq!(owner.hook_custody()?, Default::default());
    first_owner.submit_bound_text(&first.agent, "start another Process")?;
    let first_turn = first_owner
        .run_once(&mut first.agent, |_| Ok(()))
        .await?
        .unwrap();
    assert_eq!(
        first_turn.outcome,
        Outcome::Completed,
        "{:?}",
        first_turn.error
    );
    drop((target.agent, first.agent)); // No remaining implementation pins on the gate.
    let finite = "Agent finite work requires settlement";
    let mut jobs = [
        (&first.host, &first_root, &first_turn),
        (&target.host, &root, &turn),
    ];
    if reverse {
        jobs.reverse();
    }
    for (host, layout, completed) in jobs {
        assert_eq!(completed.tool_records.len(), 1);
        let receipt = completed.tool_records[0].output.as_ref().unwrap();
        let job = receipt.content.split_whitespace().next().unwrap();
        let (id, _) = host.resolve_job_ref(job)?;
        assert!(!host.manager().get(&id).unwrap().is_known_terminal());
        require_blocked(&mut guarded, &mut registry, &next, &changed, finite).await?;
        assert_eq!(calls(), "SDII"); // Only the original describe and two Prompts.
        std::fs::write(layout.0.join("release"), []).unwrap();
        settled(host, job).await?;
    }

    // Recreate custody after preflight, during the candidate handshake.
    // A durable reservation has no corresponding live implementation pin.
    let reserved = format!("{}/t:{}/j:reserved", agent_ref(&target.binding), turn.id);
    {
        let mut attempt = Box::pin(guarded.replace(&mut registry, 1, &next, None, reload()));
        tokio::select! {
            biased;
            _ = &mut attempt => panic!("expected an asynchronous describe"),
            () = std::future::ready(()) => (),
        }
        // The pending describe holds neither admission, Runtime nor Store locks.
        owners.with_idle_work(|| Ok(()))?;
        store.finite_job_exposure_reserve_new(&actor, &target.binding, "existing", &reserved, 8)?;
        assert!(matches!(
            attempt.await,
            Err(Error::Conflict("Agent finite work requires settlement"))
        ));
    }
    // Only the second Actor has work now. No further candidate may launch.
    require_blocked(&mut guarded, &mut registry, &next, &changed, finite).await?;
    assert_eq!(calls(), "SDIISD");
    // Releasing unpublished work is not evidence of physical worker release.
    let claim = store.claim_finite_process_layout(
        &actor,
        &target.binding,
        "existing",
        &reserved,
        1,
        &root.0,
    )?;
    store.finite_job_exposure_release_unpublished(
        &actor,
        &target.binding,
        "existing",
        &reserved,
    )?;
    require_blocked(
        &mut guarded,
        &mut registry,
        &next,
        &changed,
        "Sandbox layout still has unresolved Process custody",
    )
    .await?;
    for (authority, grant) in &grants {
        authority.revalidate(&actor, grant)?;
    }
    claim.settle(Some(
        aw_tools::filesystem::runner::ProcessReleaseEvidence::NotStarted,
    ))?;
    drop((owners, first_owner, owner));
    let old = guarded.members().hooks[0].clone();
    guarded
        .replace(&mut registry, 1, &next, None, reload())
        .await?;
    assert_eq!(guarded.package_revision(), "r2");
    assert_eq!(registry.revision()?, 2);
    assert!(registry.snapshot()?.hook_descriptor(&old).is_err());
    assert!(matches!(
        guarded.withdraw(&mut registry, 1),
        Err(Error::Conflict(_))
    ));

    // No new assignment: the first Actor can still block withdrawal after reload.
    let reserved = format!(
        "{}/t:{}/j:after-reload",
        agent_ref(&first.binding),
        first_turn.id
    );
    store.finite_job_exposure_reserve_new(&actor, &first.binding, "existing", &reserved, 8)?;
    assert!(
        matches!(guarded.withdraw(&mut registry, 2), Err(Error::Conflict(why)) if why == finite)
    );
    registry.snapshot()?.hook(&guarded.members().hooks[0])?;
    store.finite_job_exposure_release_unpublished(&actor, &first.binding, "existing", &reserved)?;
    assert_eq!(guarded.withdraw(&mut registry, 2)?, 3);
    assert!(registry
        .snapshot()?
        .hook(&guarded.members().hooks[0])
        .is_err());
    assert_eq!(calls(), "SDIISDSD"); // No launch or replay on withdrawal.
    Ok(())
}
