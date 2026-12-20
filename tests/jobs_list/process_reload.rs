//! Two original Actors, one live ABI 3 gate and Store, separate Process layouts.
use super::*;
use aw::actor_owner::{AgentProcess, ProcessOwners};
use aw_agent_kernel::hook_contract::Continuation;
use aw_control::process_extension::{DefinitionRef, Role, Token};
use aw_extensions::{
    Options, ProcessInstallation, ProcessReplacement, ProcessWorkOwner, SelectedProcessMembers,
};
use tokio::sync::oneshot;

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

async fn require_blocked(
    original: &AgentProcess,
    registry: &mut ExtensionRegistry,
    next: &Options,
    changed: &DefinitionRef,
    reason: &str,
) -> Result<()> {
    let reload = ProcessReplacement::Reload(std::slice::from_ref(changed));
    assert!(matches!(
        original.replace(registry, 1, next, None, reload).await,
        Err(Error::Conflict(why)) if why == reason
    ));
    assert!(matches!(original.withdraw(registry, 1), Err(Error::Conflict(why)) if why == reason));
    assert_eq!(registry.revision()?, 1);
    assert!(!original.retired()?);
    registry.snapshot()?.hook(&original.members().hooks[0])?;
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
    let (current, hook) = gate("r1", &state);
    let installed = ProcessInstallation::install(
        &registry,
        0,
        &current,
        SelectedProcessMembers {
            hooks: &[hook],
            ..Default::default()
        },
    )
    .await?;
    let original = owners.guard_process(installed);
    let mut grants = Vec::new();
    for agent in [&mut first.agent, &mut target.agent] {
        agent.register_host_hook(registry.snapshot()?.hook(&original.members().hooks[0])?)?;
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

    // Block until released by the test, bounded even on an assertion failure.
    for script in [&first.script, &target.script] {
        script.then(
            "bash",
            json!({
                "command":"until [[ -e release ]]; do read -r -t 0.1 || :; done; printf ready",
                "interactive":true, "background":true, "timeout_secs":15
            }),
        );
    }
    let accepted = owner.submit_bound_text(&target.agent, "start one Process")?;
    let turn = {
        let mut run = Box::pin(owner.run_once(&mut target.agent, |_| Ok(())));
        let (token, event) = tokio::select! {
            notice = parked => notice.unwrap(),
            ended = &mut run => panic!("Turn ended without parking: {ended:?}"),
        };
        let unsettled = "Actor admission is not settled";
        assert_eq!(owner.hook_custody()?.unresolved_agent_hooks, 1);
        require_blocked(&original, &mut registry, &next, &changed, unsettled).await?;
        owner.resolve_hook(token, HookFlow::Next(Some(event)))?;
        assert_eq!(owner.hook_custody()?.resolved_agent_hooks, 1);
        require_blocked(&original, &mut registry, &next, &changed, unsettled).await?;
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
        require_blocked(&original, &mut registry, &next, &changed, finite).await?;
        assert_eq!(calls(), "SDII"); // Only the original describe and two Prompts.
        std::fs::write(layout.0.join("release"), []).unwrap();
        settled(host, job).await?;
    }

    // Recreate custody after preflight, during the candidate handshake.
    // A durable reservation has no corresponding live implementation pin.
    let reserved = format!("{}/t:{}/j:reserved", agent_ref(&target.binding), turn.id);
    {
        let mut attempt = Box::pin(original.replace(&mut registry, 1, &next, None, reload()));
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
    require_blocked(&original, &mut registry, &next, &changed, finite).await?;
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
        &original,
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
    let replacement = original
        .replace(&mut registry, 1, &next, None, reload())
        .await?;
    assert_eq!(replacement.package_revision(), "r2");
    assert_eq!(registry.revision()?, 2);
    assert!(registry
        .snapshot()?
        .hook_descriptor(&original.members().hooks[0])
        .is_err());
    let fresh = owners.guard_process(replacement);
    assert!(original.withdraw(&mut registry, 2).is_err());
    assert_eq!(fresh.withdraw(&mut registry, 2)?, 3);
    assert!(registry
        .snapshot()?
        .hook(&fresh.members().hooks[0])
        .is_err());
    assert_eq!(calls(), "SDIISDSD"); // No launch or replay on withdrawal.
    Ok(())
}
