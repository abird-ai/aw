use aw_agent_core::{
    provider::{CompletionFuture, DeltaSink, Provider},
    publication, AccountDescriptor, Agent, AgentOptions, ComponentVersion, ContextFuture,
    ContextInput, ContextProgram, ContextProjection, Error, Extension, ExtensionRegistry,
    HookContext, HookEvent, HookFlow, HookFuture, HookStage, LoopStrategy, Message, ModelFuture,
    ModelReply, NativeStateWriter, NativeToolWrite, PrincipalId, Result, Role, StateContract,
    StateScope, Tool, ToolCall, ToolContext, ToolEffect, ToolFuture, ToolOutput, ToolSpec, Usage,
};
use aw_agent_kernel::hook_contract::Continuation;
use aw_control::{ComponentBinding, ComponentRef, ComponentRole, HarnessDefinition, HarnessLimits};
use aw_host::{CallContext, FrozenComponents, Service};
use aw_store::{HarnessBinding, SessionStore};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::sync::oneshot;

const INCREMENT: &str = "increment";
const OWNER: &str = "fixture.native";
const REV: &str = "native-v1";

pub(super) type Parked = oneshot::Sender<(Continuation, HookEvent)>;

pub(super) enum Behavior<'a> {
    ParkResult(Parked),
    HoldSnapshot {
        captured: oneshot::Sender<()>,
        release: oneshot::Receiver<()>,
    },
    Immediate,
    // Resolve an already published revision against this receiver's own handles.
    Pinned {
        origin: CallContext<'a>,
        revision: &'a aw_control::HarnessRevisionRef,
        provider: Arc<dyn Provider>,
        parked: Option<Parked>,
    },
}

pub(super) struct CounterProvider;
impl Provider for CounterProvider {
    fn supports_tools(&self) -> bool {
        true
    }

    fn stream<'a>(
        &'a self,
        _: &'a [Message],
        _: &'a str,
        _: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async { Err(Error::Protocol("expected Tool-capable invocation")) })
    }

    fn stream_tools<'a>(
        &'a self,
        messages: &'a [Message],
        _: &'a str,
        specs: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            let last = messages
                .last()
                .ok_or(Error::Protocol("empty counter prompt"))?;
            let mut reply = ModelReply::default();
            reply.meta.usage = Usage {
                input_tokens: Some(7),
                output_tokens: Some(3),
            };
            reply.meta.finish_reason = match last.role {
                Role::User if matches!(specs, [tool] if tool.name == INCREMENT) => {
                    reply.tool_calls.push(ToolCall {
                        id: format!("increment-{}", last.id),
                        name: INCREMENT.into(),
                        arguments: json!({}),
                    });
                    "tool_calls"
                }
                Role::Tool if last.name.as_deref() == Some(INCREMENT) => {
                    sink(&last.content)?;
                    "stop"
                }
                _ => return Err(Error::Protocol("expected increment prompt or result")),
            }
            .into();
            Ok(reply)
        })
    }
}

struct Increment {
    writer: OnceLock<NativeStateWriter<u64>>,
    hold: Mutex<Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>>,
}
impl Tool for Increment {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: INCREMENT.into(),
            description: "Increment the shared counter".into(),
            parameters: json!({"type":"object", "additionalProperties":false}),
            effect: ToolEffect::Write,
        }
    }

    fn validate(&self, args: &Value) -> Result<()> {
        if args == &json!({}) {
            Ok(())
        } else {
            Err(Error::Denied("expected empty arguments"))
        }
    }

    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async { Err(Error::Denied("requires journaled Write")) })
    }

    fn execute_write<'a>(&'a self, mut call: NativeToolWrite<'a>, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            let writer = self
                .writer
                .get()
                .ok_or(Error::Denied("writer not enrolled"))?;
            let base = call.snapshot(writer).await?;
            let hold = self.hold.lock().unwrap().take();
            if let Some((captured, release)) = hold {
                captured
                    .send(())
                    .map_err(|_| Error::Conflict("snapshot observer gone"))?;
                release
                    .await
                    .map_err(|_| Error::Conflict("snapshot release dropped"))?;
            }
            let generation = call.replace(writer, &base, base.value + 1).await?;
            Ok(ToolOutput::text(format!("published {generation}")))
        })
    }
}

struct ParkResult(Mutex<Option<Parked>>);
impl Extension for ParkResult {
    fn name(&self) -> &str {
        "park-result"
    }

    fn wants_stage(&self, stage: HookStage) -> bool {
        stage == HookStage::Tool
    }

    fn on_hook<'a>(&'a self, ctx: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            if matches!(&event, HookEvent::ToolResult { call, receipt, .. } if call.name == INCREMENT && !receipt.is_error)
            {
                if let Some(parked) = self.0.lock().unwrap().take() {
                    let token = ctx
                        .continuation
                        .ok_or(Error::Denied("no owned continuation"))?;
                    parked
                        .send((token, event))
                        .map_err(|_| Error::Conflict("result observer gone"))?;
                    return Ok(HookFlow::Defer(token));
                }
            }
            Ok(HookFlow::Next(Some(event)))
        })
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

fn component(role: ComponentRole, id: &str) -> ComponentRef {
    ComponentRef {
        role,
        owner: OWNER.into(),
        id: id.into(),
        revision: REV.into(),
        contract_version: 1,
    }
}

fn definition(label: &str, state: &ComponentRef, hook: Option<&ComponentRef>) -> HarnessDefinition {
    use ComponentRole::{Context, Route, Strategy, Toolset};
    let [context, strategy, route, toolset] =
        [Context, Strategy, Route, Toolset].map(|role| component(role, "counter"));
    let tool = ComponentRef {
        owner: "trusted-host".into(),
        ..component(ComponentRole::Tool, INCREMENT)
    };
    let mut components: Vec<_> = [&context, &strategy, &route, state, &tool]
        .into_iter()
        .chain(hook)
        .map(|r| ComponentBinding {
            component: r.clone(),
            dependencies: vec![],
        })
        .collect();
    components.push(ComponentBinding {
        component: toolset.clone(),
        dependencies: vec![tool, state.clone()],
    });
    HarnessDefinition {
        definition_schema: 2,
        tools: None,
        name: "Shared counter".into(),
        instructions: vec![format!("Increment the counter ({label}).")],
        context,
        strategy,
        route,
        toolset,
        components,
        hooks: Some(hook.into_iter().cloned().collect()),
        limits: HarnessLimits {
            max_model_rounds: 2,
            max_tool_calls: 1,
            // Match the root Actor envelope; this does not grant delegation.
            max_children: 64,
            max_depth: 8,
            max_output_bytes: 128,
        },
        settings: Default::default(),
    }
}

pub(super) fn parked_definition() -> HarnessDefinition {
    definition(
        "r1",
        &component(ComponentRole::State, "counter"),
        Some(&component(ComponentRole::Hook, "park-result")),
    )
}

pub(super) fn install(
    store: &SessionStore,
    caller: &PrincipalId,
    site: &super::Site,
    state: Arc<publication::Publisher<u64>>,
    behavior: Behavior<'_>,
) -> Result<(Agent, aw::actor_owner::Service, HarnessBinding)> {
    let service = Service::from_store(store.clone());
    let harnesses = service.harnesses();
    let state_ref = component(ComponentRole::State, "counter");
    let hook_ref = component(ComponentRole::Hook, "park-result");
    let mut ctx = super::origin(caller, &site.target)?;
    let mut provider: Arc<dyn Provider> = Arc::new(CounterProvider);
    let (graph, pinned, parked, hold) = match behavior {
        Behavior::ParkResult(sender) => (parked_definition(), None, Some(sender), None),
        Behavior::HoldSnapshot { captured, release } => (
            definition("r1", &state_ref, None),
            None,
            None,
            Some((captured, release)),
        ),
        Behavior::Immediate => (definition("r2", &state_ref, None), None, None, None),
        Behavior::Pinned {
            origin,
            revision,
            provider: selected,
            parked,
        } => {
            ctx = origin;
            provider = selected;
            (
                harnesses.get(&ctx, revision.as_str())?.definition,
                Some(revision),
                parked,
                None,
            )
        }
    };
    let tool = Arc::new(Increment {
        writer: OnceLock::new(),
        hold: Mutex::new(hold),
    });
    let mut agent = Agent::builder(provider, AgentOptions::new("fixture", "model"))
        .account(
            AccountDescriptor::personal("fixture", caller.clone(), "local", ["model".into()]),
            caller.clone(),
            "local",
        )
        .versioned_tool(tool.clone(), ComponentVersion::new(REV, 1)?)
        .build()?;
    let (view, journal) = store.activate(caller, &site.session, &site.branch)?;
    agent.load_history(view.history, Some(Arc::new(journal)))?;
    agent.bind_execution_owner(store.agent_execution_binding(caller, &site.target)?)?;
    let contract = StateContract {
        owner: OWNER.into(),
        namespace: "counters".into(),
        key: "total".into(),
        scope: StateScope::SharedService("metrics".into()),
        schema_version: 1,
        semantic_contract: "count-v1".into(),
    };
    let registry = ExtensionRegistry::new();
    let (context, strategy, counter, hook) = registry.register(OWNER, None, |r| {
        Ok((
            r.context(&graph.context.id, REV, 1, KeepContext)?,
            r.loop_strategy(
                &graph.strategy.id,
                REV,
                1,
                LoopStrategy::new(Default::default())?,
            )?,
            r.state(&state_ref.id, REV, 1, contract.clone(), state)?,
            parked
                .map(|tx| r.hook(&hook_ref.id, REV, 1, ParkResult(Mutex::new(Some(tx)))))
                .transpose()?,
        ))
    })?;
    let tools = Arc::new(agent.tool_binding_authority().select_tools(&[INCREMENT])?);
    let route = agent
        .provider_accounts()
        .select(caller, "fixture", "model")?;
    let installed =
        FrozenComponents::from_resolved(graph.components.clone(), &registry.snapshot()?, |r| {
            r.context(&graph.context, &context)?;
            r.loop_strategy(&graph.strategy, &strategy)?;
            r.toolset(&graph.toolset, &tools)?;
            r.route(&graph.route, &route)?;
            r.state(&state_ref, &counter, &contract)?;
            if let Some(hook) = &hook {
                r.hook(&hook_ref, hook)?;
            }
            Ok(())
        })?;

    let (revision, prepared) = if let Some(pin) = pinned {
        (pin.clone(), installed.prepare(graph)?.prepared)
    } else {
        let p = harnesses.prepare_native(&ctx, "counter", graph, &installed)?;
        (
            p.summary().receipt().revision.clone(),
            p.prepared().cloned(),
        )
    };
    let prepared = prepared.ok_or(Error::Unavailable("counter not resolved"))?;
    let binding =
        harnesses.bind_native(&ctx, &site.target, revision.as_str(), &prepared, &mut agent)?;
    agent.permit_registered_host_tool(caller.clone(), INCREMENT)?;
    tool.writer
        .set(prepared.bind_state_writer(&agent, caller, INCREMENT, &state_ref)?)
        .map_err(|_| Error::Conflict("writer already enrolled"))?;
    let owner = aw::actor_owner::Service::attach_for_agent(
        store.clone(),
        &site.session,
        &site.branch,
        &agent,
    )?;
    Ok((agent, owner, binding))
}
