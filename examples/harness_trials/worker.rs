//! Two offline catalogs. The host, not an editor, installs each implementation.
use super::{invoice, Host, Site};
use aw::actor_owner;
use aw_agent_core::{
    provider::Provider, AccountDescriptor, Agent, AgentOptions, ComponentVersion, ContextFuture,
    ContextInput, ContextProgram, ContextProjection, Error, ExtensionRegistry, LoopStrategy,
    ModelCall, ModelFuture, ModelIntent, ModelOutput, ModelReply, NativeAgentState,
    NativeStateWriter, NativeToolCall, RequestSupport, Result, Role, StateContract, StateScope,
    Tool, ToolCall, ToolContext, ToolEffect, ToolFuture, ToolOutput, ToolSpec,
};
use aw_control::{
    inference::InferenceTargetRef, ComponentBinding, ComponentRef, ComponentRole, HarnessBinding,
    HarnessDefinition, HarnessLimits, HarnessRevisionRef,
};
use aw_host::FrozenComponents;
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc, OnceLock,
};

const OWNER: &str = "example.total";
pub const REV: &str = "v1";
pub const ADD: &str = "add";
pub const INITIAL: u64 = 40;
pub const LABEL: &str = "Label the tool result with total=.";
pub const LIMITS: HarnessLimits = HarnessLimits {
    max_model_rounds: 2,
    max_tool_calls: 1,
    max_output_bytes: 128,
    // Match the root Actor envelope. No child or delegation port is installed.
    max_children: 64,
    max_depth: 8,
};

pub fn model() -> InferenceTargetRef {
    InferenceTargetRef {
        account_id: "offline".into(),
        inference_executor: "local".into(),
        model: "adder".into(),
    }
}

#[derive(Default)]
pub struct Offline {
    pub invoices: bool,
    pub child_attempts: AtomicUsize,
    pub skill_bytes: AtomicUsize,
    pub skill_withdrawn: AtomicBool,
    pub attempts: AtomicUsize,
    pub calls: AtomicUsize,
}

impl Offline {
    pub fn initial(&self) -> u64 {
        if self.invoices {
            invoice::SCALE
        } else {
            INITIAL
        }
    }
}

impl Provider for Offline {
    fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
        intent.text(true)
    }

    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        let messages = call.request().messages();
        let selected = call.request().model();
        let tools = call.request().tools();
        Box::pin(async move {
            let ctx = call
                .context()
                .ok_or(Error::Protocol("expected a tool-capable invocation"))?;
            self.attempts.fetch_add(1, Ordering::Relaxed);
            let target = model();
            let who = &ctx.identity;
            assert_eq!(selected, target.model);
            assert_eq!(who.model, target.model);
            assert_eq!(who.account_id, target.account_id);
            assert_eq!(who.inference_executor, target.inference_executor);
            assert!(messages.iter().all(|m| !m.content.contains("judge-only:")));
            if tools.iter().any(|spec| spec.name == invoice::SUM) || tools.is_empty() {
                return invoice::invoke(self, messages, tools, &mut |s| out.text(s));
            }
            let last = messages.last().ok_or(Error::Protocol("missing input"))?;
            // This provider has no tokenizer. Never fabricate token coverage.
            let usage = Default::default();
            match last.role {
                Role::User if matches!(tools, [spec] if spec.name == ADD) => {
                    let amount = last
                        .content
                        .strip_prefix("Add ")
                        .and_then(|n| n.parse::<u64>().ok())
                        .ok_or(Error::Protocol("expected Add N"))?;
                    ModelReply::calls(
                        vec![ToolCall {
                            id: format!("add-{}", last.id),
                            name: ADD.into(),
                            arguments: json!({"amount":amount}),
                        }],
                        usage,
                    )
                }
                Role::Tool if last.name.as_deref() == Some(ADD) => {
                    if messages
                        .iter()
                        .any(|m| m.role == Role::System && m.content.contains(LABEL))
                    {
                        out.text("total=")?;
                    }
                    out.text(&last.content)?;
                    Ok(ModelReply::answer(usage))
                }
                _ => Err(Error::Protocol("unexpected offline input")),
            }
        })
    }
}

struct Totals {
    writer: OnceLock<NativeStateWriter<u64>>,
    counts: Arc<Offline>,
}

impl Tool for Totals {
    fn spec(&self) -> ToolSpec {
        if self.counts.invoices {
            return invoice::sum_spec();
        }
        ToolSpec {
            name: ADD.into(),
            description: "Add a single digit to this Agent's total".into(),
            parameters: json!({"type":"object","properties":{"amount":{"type":"integer","minimum":0}},
                "required":["amount"],"additionalProperties":false}),
            effect: ToolEffect::Write,
        }
    }

    fn validate(&self, args: &Value) -> Result<()> {
        if self.counts.invoices {
            return invoice::sum(args).map(|_| ());
        }
        if args["amount"].is_u64() && args.as_object().is_some_and(|obj| obj.len() == 1) {
            Ok(())
        } else {
            Err(Error::Denied("expected one unsigned amount"))
        }
    }

    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async { Err(Error::Denied("requires original journaled Write")) })
    }

    fn execute_write<'a>(
        &'a self,
        mut call: NativeToolCall<'a>,
        args: &'a Value,
    ) -> ToolFuture<'a> {
        Box::pin(async move {
            self.counts.calls.fetch_add(1, Ordering::Relaxed);
            let writer = self
                .writer
                .get()
                .ok_or(Error::Denied("no enrolled writer"))?;
            let base = call.snapshot(writer).await?;
            if self.counts.invoices {
                let cents = invoice::sum(args)?;
                let output = invoice::money(cents, args["decimal"].as_bool().unwrap(), base.value)?;
                call.replace(writer, &base, cents).await?;
                return Ok(ToolOutput::text(output));
            }
            let amount = args["amount"]
                .as_u64()
                .ok_or(Error::Denied("missing amount"))?;
            if amount > 9 {
                return Ok(ToolOutput::error("single digit required"));
            }
            let total = base
                .value
                .checked_add(amount)
                .ok_or(Error::Limit("total overflow"))?;
            call.replace(writer, &base, total).await?;
            Ok(ToolOutput::text(total.to_string()))
        })
    }
}

struct KeepContext;
impl ContextProgram for KeepContext {
    fn project<'a>(&'a self, input: ContextInput<'a>) -> ContextFuture<'a> {
        Box::pin(async move {
            ContextProjection::new(
                input
                    .blocks()
                    .iter()
                    .map(|block| block.node_id.clone())
                    .collect(),
            )
        })
    }
}

pub fn component(role: ComponentRole) -> ComponentRef {
    ComponentRef {
        role,
        owner: OWNER.into(),
        id: "total".into(),
        revision: REV.into(),
        contract_version: 1,
    }
}

fn catalog(role: ComponentRole, invoices: bool) -> ComponentRef {
    let mut c = component(role);
    if invoices {
        c.id = "invoice".into();
    }
    c
}

pub fn baseline(invoices: bool) -> HarnessDefinition {
    use ComponentRole::*;
    let [context, strategy, route, toolset, state] =
        [Context, Strategy, Route, Toolset, State].map(|role| catalog(role, invoices));
    let tool = ComponentRef {
        owner: "trusted-host".into(),
        id: if invoices { invoice::SUM } else { ADD }.into(),
        ..component(Tool)
    };
    let mut components: Vec<_> = [&context, &strategy, &route, &state, &tool]
        .into_iter()
        .map(|c| ComponentBinding {
            component: c.clone(),
            dependencies: vec![],
        })
        .collect();
    components.push(ComponentBinding {
        component: toolset.clone(),
        dependencies: vec![tool, state],
    });
    let mut graph = HarnessDefinition {
        definition_schema: 2,
        name: "Private total".into(),
        instructions: vec!["Add the amount and return the tool result.".into()],
        context,
        strategy,
        route,
        toolset,
        components,
        tools: None,
        hooks: Some(vec![]),
        limits: LIMITS,
        settings: Default::default(),
    };
    if invoices {
        invoice::install(&mut graph);
    }
    graph
}

pub struct Worker {
    pub agent: Agent,
    pub owner: actor_owner::Service,
    pub state: Arc<NativeAgentState<u64>>,
    pub pin: HarnessBinding,
    pub installed: FrozenComponents<()>,
}

pub fn builder(
    provider: Arc<Offline>,
    caller: &aw_agent_core::PrincipalId,
) -> aw_agent_core::AgentBuilder {
    let target = model();
    Agent::builder()
        .model(
            provider,
            AgentOptions::new(&target.account_id, &target.model),
        )
        .account(
            AccountDescriptor::personal(
                &target.account_id,
                caller.clone(),
                &target.inference_executor,
                [target.model],
            ),
            caller.clone(),
            "local",
        )
}

impl Host {
    pub fn install(
        &self,
        site: Site,
        provider: Arc<Offline>,
        revision: Option<&HarnessRevisionRef>,
    ) -> Result<Worker> {
        let ctx = &self.origin()?;
        let caller = &self.caller;
        let harnesses = self.service.harnesses();
        let invoices = provider.invoices;
        let graph = match revision {
            Some(pin) => harnesses.get(ctx, pin.as_str())?.definition,
            None => baseline(invoices),
        };
        // Never let a manifest attest a different installed component or enlarge a reservation.
        if invoices {
            invoice::Procedure::from_graph(&graph)?;
        } else {
            let mut expected = baseline(false);
            expected.instructions.clone_from(&graph.instructions);
            if graph.clone().normalize().unwrap() != expected.normalize().unwrap() {
                return Err(Error::Denied("only instructions are editable"));
            }
        }
        let tool = Arc::new(Totals {
            writer: OnceLock::new(),
            counts: provider.clone(),
        });
        let version = ComponentVersion::new(REV, 1)?;
        let mut builder =
            builder(provider.clone(), caller).versioned_tool(tool.clone(), version.clone());
        let names: &[&str] = if invoices {
            builder = builder.versioned_tool(
                Arc::new(invoice::Audit::new(self.store.clone(), provider.clone())),
                version,
            );
            &[invoice::SUM, invoice::AUDIT]
        } else {
            &[ADD]
        };
        let mut agent = builder.build()?;
        let (view, journal) = self.store.activate(caller, &site.session, &site.branch)?;
        agent.load_history(view.history, Some(Arc::new(journal)))?;
        agent.bind_execution_owner(
            self.store
                .agent_execution_binding(caller, site.target.as_str())?,
        )?;
        let state = Arc::new(agent.allocate_state(provider.initial())?);
        let state_ref = catalog(ComponentRole::State, invoices);
        let contract = StateContract {
            owner: OWNER.into(),
            namespace: "trials".into(),
            key: state_ref.id.clone(),
            scope: StateScope::Agent,
            schema_version: 1,
            semantic_contract: if invoices {
                "scale-then-cents-v1"
            } else {
                "unsigned-sum-v1"
            }
            .into(),
        };
        let registry = ExtensionRegistry::new();
        let (context, strategy, total, hook) = registry.register(OWNER, None, |r| {
            Ok((
                r.context(&graph.context.id, REV, 1, KeepContext)?,
                r.loop_strategy(
                    &graph.strategy.id,
                    REV,
                    1,
                    LoopStrategy::new(Default::default())?,
                )?,
                r.state(&state_ref.id, REV, 1, contract.clone(), state.clone())?,
                if invoices {
                    Some(r.hook(
                        invoice::HOOK,
                        REV,
                        1,
                        invoice::Skill::new(&agent, provider.clone())?,
                    )?)
                } else {
                    None
                },
            ))
        })?;
        let tools = Arc::new(agent.tool_binding_authority().select_tools(names)?);
        let route = agent
            .provider_accounts()
            .select(caller, "offline", "adder")?;
        let installed = FrozenComponents::from_resolved(
            graph.components.clone(),
            &registry.snapshot()?,
            |r| {
                r.context(&graph.context, &context)?;
                r.loop_strategy(&graph.strategy, &strategy)?;
                r.toolset(&graph.toolset, &tools)?;
                r.route(&graph.route, &route)?;
                r.state(&state_ref, &total, &contract)?;
                if let Some(key) = &hook {
                    r.hook(&invoice::hook_ref(), key)?;
                }
                Ok(())
            },
        )?;
        let (revision, prepared) = match revision {
            Some(pin) => (pin.clone(), installed.prepare(graph)?.prepared),
            None => {
                let p = harnesses.prepare_native(ctx, "base", graph, &installed)?;
                (
                    p.summary().receipt().revision.clone(),
                    p.prepared().cloned(),
                )
            }
        };
        let prepared = prepared.ok_or(Error::Unavailable("unresolved installation"))?;
        let pin = harnesses
            .bind_native(
                ctx,
                site.target.as_str(),
                revision.as_str(),
                &prepared,
                &mut agent,
            )?
            .try_into()?;
        for name in names {
            agent.permit_registered_host_tool(caller.clone(), name)?;
        }
        tool.writer
            .set(prepared.bind_state_writer(&agent, caller, names[0], &state_ref)?)
            .map_err(|_| Error::Conflict("writer already enrolled"))?;
        let owner = actor_owner::Service::attach_for_agent(
            self.store.clone(),
            &site.session,
            &site.branch,
            &agent,
        )?;
        Ok(Worker {
            agent,
            owner,
            state,
            pin,
            installed,
        })
    }
}
