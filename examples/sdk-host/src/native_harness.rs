//! Adopt a default Route, then switch the next Turn to another local fixture model.
mod fixture;
#[cfg(test)]
mod timing;

use aw_agent_core::{
    AccountDescriptor, Agent, AgentOptions, ContextFuture, ContextInput, ContextProgram,
    ContextProjection, ExtensionRegistry, LoopStrategy, Outcome, PrincipalId, ToolPolicy,
};
use aw_control::{
    ActivateHarnessRequest, AgentRef, ComponentBinding, ComponentRef, ComponentRole,
    HarnessActivationBoundary, HarnessDefinition, HarnessLimits,
};
use aw_host::{CallContext, FrozenComponents, Service};
use aw_store::{SessionBinding, SessionStore};
use aw_store_api::SessionBackend as _;
use fixture::LocalFixture;
use std::{future::pending, path::Path, sync::Arc};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const OWNER: &str = "sdk.fixture";
const INSTRUCTION: &str = "Echo the input.";
const LIMITS: HarnessLimits = HarnessLimits {
    max_model_rounds: 1,
    max_tool_calls: 0,
    max_children: 0,
    max_depth: 0,
    max_output_bytes: 128,
};

fn leaf(component: ComponentRef) -> ComponentBinding {
    ComponentBinding {
        component,
        dependencies: vec![],
    }
}

fn default_definition() -> HarnessDefinition {
    use ComponentRole::{Context, Route, Strategy, Toolset};
    let roots = [Context, Strategy, Route, Toolset].map(|role| ComponentRef {
        role,
        owner: OWNER.into(),
        id: "local".into(),
        revision: "v1".into(),
        contract_version: 1,
    });
    let [context, strategy, route, toolset] = roots.clone();
    HarnessDefinition {
        name: "SDK echo".into(),
        definition_schema: 2,
        hooks: Some(vec![]),
        instructions: vec![INSTRUCTION.into()],
        components: roots.map(leaf).into(),
        context,
        strategy,
        route,
        toolset,
        limits: LIMITS,
        settings: Default::default(),
    }
}

struct KeepContext;
impl ContextProgram for KeepContext {
    fn project<'a>(&'a self, input: ContextInput<'a>) -> ContextFuture<'a> {
        Box::pin(async move {
            ContextProjection::new(input.blocks().iter().map(|b| b.node_id.clone()).collect())
        })
    }
}

fn installation(
    agent: &Agent,
    caller: &PrincipalId,
    default: &HarnessDefinition,
    custom_route: &ComponentRef,
) -> Result<FrozenComponents<()>> {
    let registry = ExtensionRegistry::new();
    let (context, strategy) = registry.register(OWNER, None, |r| {
        Ok((
            r.context("local", "v1", 1, KeepContext)?,
            r.loop_strategy("local", "v1", 1, LoopStrategy::new(Default::default())?)?,
        ))
    })?;
    let tools = Arc::new(agent.tool_binding_authority().select_tools(&[])?);
    let accounts = agent.provider_accounts();
    let mut bindings = default.components.clone();
    bindings.push(leaf(custom_route.clone()));
    Ok(FrozenComponents::from_resolved(
        bindings,
        &registry.snapshot()?,
        |r| {
            r.context(&default.context, &context)?;
            r.loop_strategy(&default.strategy, &strategy)?;
            r.toolset(&default.toolset, &tools)?;
            r.route(&default.route, &accounts.select(caller, "fixture", "echo")?)?;
            r.route(custom_route, &accounts.select(caller, "fixture", "review")?)?;
            Ok(())
        },
    )?)
}

// Both Turns use this Agent and its original Store journal.
fn receiver(
    store: &SessionStore,
    dir: &Path,
    caller: &PrincipalId,
    provider: Arc<LocalFixture>,
) -> Result<(Agent, String, String)> {
    let (session, branch) = store.create(
        caller,
        "SDK example",
        SessionBinding {
            working_directory: dir.into(),
            tool_root: dir.into(),
            system_prompt: INSTRUCTION.into(),
            profile_hint: "fixture".into(),
            model_hint: "echo".into(),
            destination_fingerprint: "0".repeat(64),
        },
    )?;
    let address = store.agent_binding(caller, &session.id, &branch.id)?;
    let project = format!(
        "/d:{}/i:{}/p:{}",
        address.domain_handle, address.identity_handle, address.project_handle
    );
    let target = format!("{project}/a:{}", address.agent_handle);
    let mut options = AgentOptions::new("fixture", "echo");
    options.system_prompt = INSTRUCTION.into();
    options.max_output_bytes = LIMITS.max_output_bytes as usize;
    let mut agent = Agent::builder(provider, options)
        .tool_policy(ToolPolicy {
            max_model_rounds: LIMITS.max_model_rounds,
            max_tool_calls: LIMITS.max_tool_calls,
            ..Default::default()
        })
        .account(
            AccountDescriptor::personal(
                "fixture",
                caller.clone(),
                "local",
                ["echo".into(), "review".into()],
            ),
            caller.clone(),
            "local",
        )
        .build()?;
    let (view, journal) = store.activate(caller, &session.id, &branch.id)?;
    agent.load_history(view.history, Some(Arc::new(journal)))?;
    agent.bind_execution_owner(store.agent_execution_binding(caller, &target)?)?;
    Ok((agent, target, project))
}

async fn prompt(agent: &mut Agent, expected_model: &str) -> Result<u64> {
    let turn = agent.prompt("hello", pending(), |_| Ok(())).await?;
    assert_eq!(turn.outcome, Outcome::Completed);
    assert_eq!(
        turn.answer,
        format!("[SDK fixture, not an LLM] {expected_model}: hello")
    );
    println!("Turn {}: {}", turn.id, turn.answer);
    Ok(turn.id)
}

fn empty_store(dir: &Path) -> Result<SessionStore> {
    if dir.read_dir()?.next().is_some() {
        return Err("use an empty private directory".into());
    }
    Ok(SessionStore::open(dir)?)
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let dir = std::env::args_os()
        .nth(1)
        .ok_or("pass an empty private directory")?;
    let dir = Path::new(&dir).canonicalize()?;
    let store = empty_store(&dir)?;
    let caller = PrincipalId::new("local")?;
    let (mut agent, target, project) = receiver(&store, &dir, &caller, Arc::new(LocalFixture))?;
    let service = Service::from_store(store);
    let harnesses = service.harnesses();
    let ctx = CallContext::from_trusted_host(&caller, &target, &project)?;

    let default = default_definition();
    let mut custom = default.clone();
    let review = custom.repin_component(&default.route, "v2")?;
    let installed = installation(&agent, &caller, &default, review)?;

    // Local resolution holds the native handles; durable preparation stores only the definition.
    let prepare = |key: &str, definition: HarnessDefinition| -> Result<_> {
        let native = installed
            .prepare(definition.clone())?
            .prepared
            .ok_or("exact native components unavailable")?;
        Ok((native, harnesses.prepare(&ctx, key, definition)?))
    };
    let (native, candidate) = prepare("default", default)?;
    let first = harnesses.bind_native(
        &ctx,
        &target,
        candidate.revision.as_str(),
        &native,
        &mut agent,
    )?;
    let t1 = prompt(&mut agent, "echo").await?;

    let (native, candidate) = prepare("custom", custom)?;
    let request = ActivateHarnessRequest {
        agent_ref: AgentRef::new(target.clone())?,
        revision: candidate.revision,
        expected_binding: first.binding_revision.into(),
        boundary: HarnessActivationBoundary::NextTurn,
    };
    let activated =
        harnesses.activate_native(&ctx, "switch-route", &request, &native, &mut agent)?;
    let t2 = prompt(&mut agent, "review").await?;

    // Both lookups happen after activation. R2 never rewrites the Turn admitted on R1.
    assert_eq!(
        harnesses
            .for_turn(&ctx, &format!("{target}/t:{t1}"))?
            .as_ref(),
        Some(&first)
    );
    let second = harnesses
        .for_turn(&ctx, &format!("{target}/t:{t2}"))?
        .ok_or("missing Turn binding")?;
    assert_eq!(
        second.binding_revision,
        activated.binding.binding_revision.get()
    );
    assert_eq!(second.revision, request.revision.as_str());
    assert_eq!(second.digest, candidate.digest);
    println!(
        "Turn {t1} binding: {}; Turn {t2} binding: {}",
        first.binding_revision, second.binding_revision
    );
    Ok(())
}
