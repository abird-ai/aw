#![cfg(all(feature = "harness", feature = "service", unix))]

#[path = "harness_admission/cold_state.rs"]
mod cold_state;
#[path = "harness_admission/preparation.rs"]
mod preparation;

use aw_agent_core::{
    provider::{CompletionFuture, DeltaSink, Provider},
    publication, AccountDescriptor, Agent, AgentOptions, CompletionMeta, ContextFuture,
    ContextInput, ContextPrefix, ContextProgram, ContextProgramKey, ContextProjection, Extension,
    ExtensionRegistration, ExtensionRegistry, HookContext, HookEvent, HookFlow, HookFuture,
    HookKey, HookStage, InstructionFuture, InstructionHook, InstructionInput, InstructionProgram,
    InstructionProjection, LoopStrategy, LoopStrategyKey, Message, ModelFuture, ModelReply,
    NativeStateWriter, NativeToolWrite, Outcome, PrincipalId, ProviderAccounts, ProviderSelection,
    Role, StateContract, StateScope, Tool, ToolCall, ToolContext, ToolEffect, ToolFuture,
    ToolOutput, ToolParallelism, ToolPolicyLifecycle, ToolSelection, ToolSpec, ToolStatus,
    ToolVisibilityScope, Turn, View, ViewFailure, ViewHandle,
};
use aw_control::{
    ActivateHarnessRequest, AgentRef, ComponentBinding, ComponentRef, ComponentRole, DecimalU64,
    HarnessActivationBoundary, HarnessDefinition, HarnessLimits,
};
use aw_host::{CallContext, FrozenComponents, Service};
use aw_store::{
    ApplyContext, ApplyMode, PlanKind, PrepareContext, Selection, SessionBinding, SessionStore,
    SourceSelection,
};
use aw_store_api::SessionBackend as _;
use std::{
    collections::BTreeMap,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct RecordingProvider {
    prompts: Mutex<Vec<Vec<Message>>>,
    models: Mutex<Vec<String>>,
}
impl Provider for RecordingProvider {
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            self.prompts.lock().unwrap().push(messages.to_vec());
            self.models.lock().unwrap().push(model.to_owned());
            sink("original loop result")?;
            Ok(CompletionMeta {
                finish_reason: "stop".into(),
                ..CompletionMeta::default()
            })
        })
    }
}

const ORIGINAL_PREFIX: &str = "Registered native context hook v1.";
const NEXT_PREFIX: &str = "Registered native context hook v2.";
const TOOL_GUIDANCE: &str =
    "Registered tool metadata: native_probe. Tools available for this request: none.";

struct NativePromptHook {
    name: &'static str,
    prefix: &'static str,
    calls: Arc<AtomicUsize>,
    order: Arc<Mutex<Vec<&'static str>>>,
    tool_scope: Option<Arc<ToolSelection>>,
    tool_visibility: Option<Arc<ToolVisibilityScope>>,
}
impl Extension for NativePromptHook {
    fn name(&self) -> &str {
        self.name
    }

    fn wants_stage(&self, stage: HookStage) -> bool {
        stage == HookStage::Context
    }

    fn tool_scope(&self) -> Option<&ToolSelection> {
        self.tool_scope.as_deref()
    }

    fn tool_visibility_scope(&self) -> Option<&ToolVisibilityScope> {
        self.tool_visibility.as_deref()
    }

    fn on_hook<'a>(&'a self, ctx: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            match event {
                HookEvent::Prompt {
                    input,
                    mut messages,
                } => {
                    match (&self.tool_scope, ctx.tools) {
                        (Some(scope), Some(tools)) => {
                            let names = |specs: Vec<ToolSpec>| {
                                specs.into_iter().map(|spec| spec.name).collect::<Vec<_>>()
                            };
                            assert_eq!(names(tools.registered()), names(scope.specs()));
                            assert!(tools.callable().is_empty(), "registration is no grant");
                            assert!(tools.visible().is_empty());
                        }
                        (None, None) => {}
                        _ => panic!("native inspection must match explicit original-owner scope"),
                    }
                    match (&self.tool_visibility, ctx.tool_visibility) {
                        (Some(_), Some(visibility)) => visibility.restrict_visible(&[])?,
                        (None, None) => {}
                        _ => panic!("native visibility requires separate original-owner authority"),
                    }
                    self.calls.fetch_add(1, Ordering::Relaxed);
                    self.order.lock().unwrap().push(self.name);
                    if !self.prefix.is_empty() {
                        messages.insert(0, Message::text(999, Role::System, self.prefix));
                    }
                    Ok(HookFlow::Next(Some(HookEvent::Prompt { input, messages })))
                }
                other => Ok(HookFlow::Next(Some(other))),
            }
        })
    }
}

// Independently authored typed instructions use the existing Hook adapter;
// the fixed host and audit Hooks above keep their separate raw contracts.
struct NativeInstructionProgram {
    prefix: &'static str,
    model: &'static str,
    tool_scope: Arc<ToolSelection>,
    calls: Arc<AtomicUsize>,
    order: Arc<Mutex<Vec<&'static str>>>,
}
impl InstructionProgram for NativeInstructionProgram {
    fn tool_scope(&self) -> Option<&ToolSelection> {
        Some(&self.tool_scope)
    }

    fn project<'a>(&'a self, input: InstructionInput<'a>) -> InstructionFuture<'a> {
        Box::pin(async move {
            assert!(!input.prompt().is_empty());
            assert_eq!(input.context().model, self.model);
            assert!(input.context().tool_visibility.is_none());
            let tools = input.context().tools.expect("explicit native Tool scope");
            let names = |specs: Vec<ToolSpec>| {
                if specs.is_empty() {
                    "none".to_owned()
                } else {
                    specs
                        .into_iter()
                        .map(|spec| spec.name)
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            };
            let guidance = format!(
                "Registered tool metadata: {}. Tools available for this request: {}.",
                names(tools.registered()),
                names(tools.visible()),
            );
            self.calls.fetch_add(1, Ordering::Relaxed);
            self.order.lock().unwrap().push("context");
            InstructionProjection::new(vec![self.prefix.into(), guidance])
        })
    }
}

struct NativeContextProgram {
    name: &'static str,
    prefix_bytes: usize,
    tool_scope: Arc<ToolSelection>,
    order: Arc<Mutex<Vec<&'static str>>>,
}
impl ContextProgram for NativeContextProgram {
    fn tool_scope(&self) -> Option<&ToolSelection> {
        Some(&self.tool_scope)
    }

    fn project<'a>(&'a self, input: ContextInput<'a>) -> ContextFuture<'a> {
        Box::pin(async move {
            let tools = input.tools().expect("explicit native Context Tool scope");
            let registered = tools.registered();
            assert!(tools.callable().is_empty(), "registration is no grant");
            // Keep compact guidance while this registered Tool is unavailable
            // to the prospective model invocation.
            let compact = registered.iter().any(|spec| spec.name == PROBE_TOOL)
                && !tools.visible().iter().any(|spec| spec.name == PROBE_TOOL);
            self.order.lock().unwrap().push(self.name);
            let mut projection = ContextProjection::new(
                input
                    .blocks()
                    .iter()
                    .map(|block| block.node_id.clone())
                    .collect(),
            )?;
            if compact {
                for block in input.blocks() {
                    projection = projection
                        .with_prefix(&block.node_id, ContextPrefix::new(self.prefix_bytes)?)?;
                }
            }
            Ok(projection)
        })
    }
}

const SERIAL_STRATEGY: ToolParallelism = ToolParallelism {
    max_parallel_reads: 1,
    allow_parallel_shell: false,
    max_parallel_shell: 1,
};
const PARALLEL_STRATEGY: ToolParallelism = ToolParallelism {
    max_parallel_reads: 4,
    allow_parallel_shell: true,
    max_parallel_shell: 2,
};

#[derive(Default)]
struct SchedulingLifecycle {
    reject_parallel: AtomicBool,
    applied: Mutex<Vec<ToolParallelism>>,
    restore: Mutex<Option<(SessionStore, PathBuf)>>,
}
impl ToolPolicyLifecycle for SchedulingLifecycle {
    fn validate_parallelism(&self, next: ToolParallelism) -> aw_agent_core::Result<()> {
        if let Some((store, backup)) = self.restore.lock().unwrap().take() {
            store.restore_backup(&backup)?;
        }
        if self.reject_parallel.load(Ordering::Relaxed) && next.max_parallel_reads > 1 {
            return Err(aw_agent_core::Error::Denied(
                "parallel strategy unavailable",
            ));
        }
        Ok(())
    }

    fn apply_parallelism(&self, next: ToolParallelism) {
        self.applied.lock().unwrap().push(next);
    }
}

const PROBE_TOOL: &str = "native_probe";

#[derive(Default)]
struct ToolProbeCalls {
    spec: AtomicUsize,
    available: AtomicUsize,
    validate: AtomicUsize,
    execute: AtomicUsize,
}
impl ToolProbeCalls {
    fn snapshot(&self) -> [usize; 4] {
        [&self.spec, &self.available, &self.validate, &self.execute]
            .map(|count| count.load(Ordering::Relaxed))
    }
}
struct NativeProbeTool(Arc<ToolProbeCalls>);
impl Tool for NativeProbeTool {
    fn spec(&self) -> ToolSpec {
        self.0.spec.fetch_add(1, Ordering::Relaxed);
        ToolSpec {
            name: PROBE_TOOL.into(),
            description: "Registered without a grant".into(),
            parameters: serde_json::json!({"type": "object"}),
            effect: ToolEffect::Read,
        }
    }

    fn is_available(&self) -> bool {
        self.0.available.fetch_add(1, Ordering::Relaxed);
        true
    }

    fn validate(&self, _: &serde_json::Value) -> aw_agent_core::Result<()> {
        self.0.validate.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    fn execute<'a>(&'a self, _: ToolContext, _: &'a serde_json::Value) -> ToolFuture<'a> {
        Box::pin(async move {
            self.0.execute.fetch_add(1, Ordering::Relaxed);
            Ok(ToolOutput::text("ungranted probe"))
        })
    }
}

struct NativeComponents {
    _provider: Arc<RecordingProvider>,
    _hook: Arc<InstructionHook<NativeInstructionProgram>>,
    view_key: ViewHandle<NativeContextView>,
    audit_key: HookKey<NativePromptHook>,
    context_key: ContextProgramKey<NativeContextProgram>,
    strategy_key: LoopStrategyKey,
    toolset: Arc<ToolSelection>,
    route: ProviderSelection,
    retired: Arc<AtomicUsize>,
}
impl Drop for NativeComponents {
    fn drop(&mut self) {
        self.retired.fetch_add(1, Ordering::Relaxed);
    }
}

struct NativeContextView {
    retired: Arc<AtomicUsize>,
}
impl View for NativeContextView {
    type Resource = String;
    type Query = ();
    type Output = String;

    fn read(&self, resource: &String, (): ()) -> Result<String, ViewFailure> {
        Ok(resource.clone())
    }
}
impl Drop for NativeContextView {
    fn drop(&mut self) {
        self.retired.fetch_add(1, Ordering::Relaxed);
    }
}

fn context_view_reference() -> ComponentRef {
    ComponentRef {
        role: ComponentRole::View,
        owner: "fixture.native".into(),
        id: "context".into(),
        revision: "native-v1".into(),
        contract_version: 1,
    }
}

fn context_hook_reference() -> ComponentRef {
    ComponentRef {
        role: ComponentRole::Hook,
        owner: "fixture.native".into(),
        id: "context-prefix".into(),
        revision: "hook-v1".into(),
        contract_version: 1,
    }
}

fn audit_hook_reference() -> ComponentRef {
    ComponentRef {
        id: "turn-audit".into(),
        ..context_hook_reference()
    }
}

fn register_programs(
    registration: &mut ExtensionRegistration<'_>,
    revision: &str,
    name: &'static str,
    parallelism: ToolParallelism,
    tool_scope: Arc<ToolSelection>,
    order: Arc<Mutex<Vec<&'static str>>>,
) -> aw_agent_core::Result<(ContextProgramKey<NativeContextProgram>, LoopStrategyKey)> {
    let context = registration.context(
        "original",
        revision,
        1,
        NativeContextProgram {
            name,
            prefix_bytes: 15,
            tool_scope,
            order,
        },
    )?;
    let strategy =
        registration.loop_strategy("original", revision, 1, LoopStrategy::new(parallelism)?)?;
    Ok((context, strategy))
}

#[expect(
    clippy::too_many_arguments,
    reason = "independent native registrations and lifetime probes"
)]
fn frozen_components(
    definition: &HarnessDefinition,
    toolset: Arc<ToolSelection>,
    tool_visibility: Arc<ToolVisibilityScope>,
    context_tools: Arc<ToolSelection>,
    route: ProviderSelection,
    provider: Arc<RecordingProvider>,
    retired: Arc<AtomicUsize>,
    view_retired: Arc<AtomicUsize>,
    hook_calls: Arc<AtomicUsize>,
    order: Arc<Mutex<Vec<&'static str>>>,
) -> (FrozenComponents<NativeComponents>, ExtensionRegistry) {
    let registry = ExtensionRegistry::new();
    let (context, strategy, view, hook, audit) = registry
        .register("fixture.native", Some(0), |registration| {
            let (context, strategy) = register_programs(
                registration,
                "native-v1",
                "context-v1",
                SERIAL_STRATEGY,
                context_tools,
                order.clone(),
            )?;
            let view = registration.view(
                "context",
                aw_agent_core::ComponentVersion::new("native-v1", 1)?,
                NativeContextView {
                    retired: view_retired,
                },
            )?;
            let hook = registration.hook(
                "context-prefix",
                "hook-v1",
                1,
                InstructionHook::new(
                    "context",
                    NativeInstructionProgram {
                        prefix: ORIGINAL_PREFIX,
                        model: "model",
                        tool_scope: toolset.clone(),
                        calls: hook_calls,
                        order: order.clone(),
                    },
                ),
            )?;
            let audit = registration.hook(
                "turn-audit",
                "hook-v1",
                1,
                NativePromptHook {
                    name: "audit",
                    prefix: "",
                    calls: Arc::new(AtomicUsize::new(0)),
                    order,
                    tool_scope: Some(toolset.clone()),
                    tool_visibility: Some(tool_visibility),
                },
            )?;
            Ok((context, strategy, view, hook, audit))
        })
        .unwrap();
    let installed = FrozenComponents::from_resolved(
        definition.components.clone(),
        &registry.snapshot().unwrap(),
        |resolver| {
            // Resolve exact native membership, then release the returned Arc.
            // Fixed custody carries the checked View, with no extra Arc in T.
            drop(resolver.context(&definition.context, &context)?);
            drop(resolver.loop_strategy(&definition.strategy, &strategy)?);
            drop(resolver.view(&context_view_reference(), &view)?);
            drop(resolver.hook(&audit_hook_reference(), &audit)?);
            Ok(NativeComponents {
                _provider: provider,
                _hook: resolver.hook(&context_hook_reference(), &hook)?,
                view_key: view.clone(),
                audit_key: audit.clone(),
                context_key: context.clone(),
                strategy_key: strategy.clone(),
                toolset: resolver.toolset(&definition.toolset, &toolset)?,
                route: resolver.route(&definition.route, &route)?,
                retired,
            })
        },
    )
    .unwrap();
    (installed, registry)
}

fn base_definition() -> HarnessDefinition {
    let refs = [
        ComponentRole::Context,
        ComponentRole::Strategy,
        ComponentRole::Route,
        ComponentRole::Toolset,
    ]
    .map(|role| ComponentRef {
        role,
        owner: "fixture.native".into(),
        id: "original".into(),
        revision: "native-v1".into(),
        contract_version: 1,
    });
    HarnessDefinition {
        definition_schema: 2,
        tools: None,
        hooks: Some(vec![]),
        name: "native precise assistant".into(),
        instructions: vec![
            "Be concise.".into(),
            "Preserve exact source identity.".into(),
        ],
        context: refs[0].clone(),
        strategy: refs[1].clone(),
        route: refs[2].clone(),
        toolset: refs[3].clone(),
        limits: HarnessLimits {
            max_model_rounds: 2,
            max_tool_calls: 0,
            max_children: 0,
            max_depth: 0,
            max_output_bytes: 128,
        },
        settings: BTreeMap::new(),
        components: refs
            .map(|component| ComponentBinding {
                component,
                dependencies: vec![],
            })
            .into(),
    }
}

fn definition() -> HarnessDefinition {
    let mut graph = base_definition();
    let view = context_view_reference();
    let hook = context_hook_reference();
    let audit = audit_hook_reference();
    graph.hooks = Some(vec![hook.clone(), audit.clone()]);
    graph
        .components
        .iter_mut()
        .find(|b| b.component == graph.context)
        .unwrap()
        .dependencies
        .push(view.clone());
    graph
        .components
        .extend([view, hook, audit].map(|component| ComponentBinding {
            component,
            dependencies: vec![],
        }));
    graph
}

#[expect(
    clippy::too_many_arguments,
    reason = "restore the exact original fixture owners"
)]
fn load_agent(
    store: &SessionStore,
    caller: &PrincipalId,
    canonical: &str,
    session: &str,
    branch: &str,
    provider: Arc<RecordingProvider>,
    hook: Option<Arc<NativePromptHook>>,
    lifecycle: Arc<SchedulingLifecycle>,
    tool_calls: Arc<ToolProbeCalls>,
) -> Agent {
    let mut options = AgentOptions::new("fixture", "model");
    options.system_prompt = "legacy instructions".into();
    let mut builder = Agent::builder(provider, options)
        .account(
            AccountDescriptor::personal(
                "fixture",
                caller.clone(),
                "local",
                ["model".into(), "model-next".into()],
            ),
            caller.clone(),
            "local",
        )
        .tool_policy_lifecycle(lifecycle)
        .tool(NativeProbeTool(tool_calls));
    if let Some(hook) = hook {
        builder = builder.shared_extension(hook);
    }
    let mut agent = builder.build().unwrap();
    attach_journal(&mut agent, store, caller, canonical, session, branch);
    agent
}

fn attach_journal(
    agent: &mut Agent,
    store: &SessionStore,
    caller: &PrincipalId,
    canonical: &str,
    session: &str,
    branch: &str,
) {
    let (view, journal) = store.activate(caller, session, branch).unwrap();
    agent
        .load_history(view.history, Some(Arc::new(journal)))
        .unwrap();
    agent
        .bind_execution_owner(store.agent_execution_binding(caller, canonical).unwrap())
        .unwrap();
}

fn attach_native_context(
    store: &SessionStore,
    caller: &PrincipalId,
    session: &str,
    branch: &str,
    request_id: &str,
) -> String {
    let target = store.context_target(caller, session, branch).unwrap();
    let plan = store
        .context_prepare(
            caller,
            PrepareContext {
                target: target.clone(),
                sources: vec![SourceSelection {
                    session_id: session.into(),
                    branch: branch.into(),
                    head: None,
                    selection: Selection::Standalone,
                }],
                kind: PlanKind::Import,
                focus: "Retain selected native context evidence".into(),
                max_input_bytes: 32 * 1024,
                max_output_bytes: 1024,
                timeout_seconds: 10,
            },
        )
        .unwrap();
    let artifact = store
        .context_manual(
            caller,
            &plan.id,
            &format!("{request_id}-artifact"),
            "Selected native context evidence.",
            None,
        )
        .unwrap();
    store
        .context_apply(
            caller,
            ApplyContext {
                artifact_id: artifact.id.clone(),
                target,
                mode: ApplyMode::NextPrompt,
                request_id: request_id.into(),
                confirmed_disclosure: true,
            },
        )
        .unwrap();
    artifact.id
}

struct HarnessSession {
    temp: Temp,
    store: SessionStore,
    caller: PrincipalId,
    session: aw_store::SessionInfo,
    branch: aw_store::BranchInfo,
    project: String,
    canonical: String,
}

fn harness_session() -> HarnessSession {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "aw-native-harness-{}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        NEXT.fetch_add(1, Ordering::Relaxed),
    ));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .unwrap();
    let temp = Temp(path);
    let store = SessionStore::open(&temp.0).unwrap();
    let caller = PrincipalId::new("local").unwrap();
    let (session, branch) = store
        .create(
            &caller,
            "native harness",
            SessionBinding {
                working_directory: temp.0.clone(),
                tool_root: temp.0.clone(),
                system_prompt: "legacy instructions".into(),
                profile_hint: "fixture".into(),
                model_hint: "model".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )
        .unwrap();
    let address = store
        .agent_binding(&caller, &session.id, &branch.id)
        .unwrap();
    let project = format!(
        "/d:{}/i:{}/p:{}",
        address.domain_handle, address.identity_handle, address.project_handle
    );
    let canonical = format!("{project}/a:{}", address.agent_handle);
    HarnessSession {
        temp,
        store,
        caller,
        session,
        branch,
        project,
        canonical,
    }
}

#[tokio::test]
async fn fresh_agents_take_default_and_custom_first_turns_from_one_installation(
) -> aw_agent_core::Result<()> {
    let s = harness_session();
    let (peer, branch) = s
        .store
        .create(&s.caller, "custom receiver", s.session.binding.clone())?;
    let address = s.store.agent_binding(&s.caller, &peer.id, &branch.id)?;
    let peer_ref = format!("{}/a:{}", s.project, address.agent_handle);
    assert_ne!(peer_ref, s.canonical);
    let targets = [
        (&s.canonical, &s.session.id, &s.branch.id),
        (&peer_ref, &peer.id, &branch.id),
    ];
    let providers: [Arc<RecordingProvider>; 2] = Default::default();
    let mut agents = [0, 1].map(|i| {
        let (target, session, branch) = targets[i];
        load_agent(
            &s.store,
            &s.caller,
            target,
            session,
            branch,
            providers[i].clone(),
            None,
            Default::default(),
            Default::default(),
        )
    });
    let tools = agents.each_ref().map(|agent| {
        Arc::new(
            agent
                .tool_binding_authority()
                .select_tools(&[PROBE_TOOL])
                .unwrap(),
        )
    });
    let models = ["model", "model-next"];
    let routes = [0, 1].map(|i| {
        agents[i]
            .provider_accounts()
            .select(&s.caller, "fixture", models[i])
            .unwrap()
    });
    assert!(!routes[0].same_account_registration(&routes[1]));

    let default = base_definition();
    let mut custom = default.clone();
    for root in [
        &default.context,
        &default.strategy,
        &default.toolset,
        &default.route,
    ] {
        custom.repin_component(root, "custom-v1").unwrap();
    }
    custom.instructions = vec!["Follow the custom review instructions.".into()];
    let hook_ref = context_hook_reference();
    custom.hooks = Some(vec![hook_ref.clone()]);
    custom.components.push(ComponentBinding {
        component: hook_ref.clone(),
        dependencies: vec![custom.toolset.clone()],
    });
    let graphs = [default, custom];
    let names = ["default", "custom"];
    let strategies = [SERIAL_STRATEGY, PARALLEL_STRATEGY];
    let registry = ExtensionRegistry::new();
    let (programs, hook) = registry.register(&hook_ref.owner, None, |r| {
        let [base, custom] = [0, 1].map(|i| {
            register_programs(
                r,
                &graphs[i].context.revision,
                names[i],
                strategies[i],
                tools[i].clone(),
                Default::default(),
            )
        });
        let hook = r.hook(
            &hook_ref.id,
            &hook_ref.revision,
            1,
            InstructionHook::new(
                "context",
                NativeInstructionProgram {
                    prefix: NEXT_PREFIX,
                    model: models[1],
                    tool_scope: tools[1].clone(),
                    calls: Default::default(),
                    order: Default::default(),
                },
            ),
        )?;
        Ok(([base?, custom?], hook))
    })?;
    let inventory = FrozenComponents::from_resolved(
        graphs
            .iter()
            .flat_map(|d| d.components.iter().cloned())
            .collect(),
        &registry.snapshot().unwrap(),
        |r| {
            for (i, graph) in graphs.iter().enumerate() {
                r.context(&graph.context, &programs[i].0)?;
                r.loop_strategy(&graph.strategy, &programs[i].1)?;
                r.toolset(&graph.toolset, &tools[i])?;
                r.route(&graph.route, &routes[i])?;
            }
            r.hook(&hook_ref, &hook)?;
            Ok(())
        },
    )?;

    let service = Service::from_store(s.store.clone());
    let harnesses = service.harnesses();
    let mut bindings = Vec::new();
    for (i, graph) in graphs.iter().enumerate() {
        let target = targets[i].0;
        let context = CallContext::from_trusted_host(&s.caller, target, &s.project)?;
        let prepared = inventory.prepare(graph.clone())?.prepared.unwrap();
        let receipt = harnesses.prepare(&context, names[i], graph.clone())?;
        let binding = harnesses.bind_native(
            &context,
            target,
            receipt.revision.as_str(),
            &prepared,
            &mut agents[i],
        )?;
        assert_eq!(binding.revision, receipt.revision.as_str());
        assert_eq!(binding.digest, receipt.digest);
        assert_eq!(binding.binding_revision, 1);
        bindings.push((context, binding));
    }
    // Both receivers coexist before either Turn; no resolution during inference.
    drop(inventory);
    for (i, (context, binding)) in bindings.into_iter().enumerate() {
        assert_eq!(agents[i].tool_parallelism(), strategies[i]);
        let turn = agents[i]
            .prompt(names[i], std::future::pending(), |_| Ok(()))
            .await?;
        assert_eq!((turn.id, turn.outcome), (1, Outcome::Completed));
        assert_eq!(&turn.invocations[0].identity, routes[i].identity());
        assert_eq!(
            harnesses.for_turn(&context, &format!("{}/t:1", binding.agent_ref))?,
            Some(binding)
        );
        assert_eq!(*providers[i].models.lock().unwrap(), [models[i]]);
        let prompts = providers[i].prompts.lock().unwrap();
        let [messages] = prompts.as_slice() else {
            panic!("expected one real inference per receiver")
        };
        assert_eq!(messages.last().unwrap().content, names[i]);
        assert!(messages
            .iter()
            .any(|m| m.content.contains(&graphs[i].instructions[0])));
        for prefix in [NEXT_PREFIX, TOOL_GUIDANCE] {
            assert_eq!(messages.iter().any(|m| m.content == prefix), i == 1);
        }
    }
    Ok(())
}

#[tokio::test]
async fn frozen_native_activation_drives_original_turns_and_recovers_exact_provenance() {
    let HarnessSession {
        temp,
        store,
        caller,
        session,
        branch,
        project,
        canonical,
    } = harness_session();
    let context = CallContext::from_trusted_host(&caller, &canonical, &project).unwrap();
    let service = Service::from_store(store.clone());
    let provider = Arc::new(RecordingProvider::default());
    let retired = Arc::new(AtomicUsize::new(0));
    let view_retired = Arc::new(AtomicUsize::new(0));
    let hook_calls = Arc::new(AtomicUsize::new(0));
    let order = Arc::new(Mutex::new(Vec::new()));
    let fixed_calls = Arc::new(AtomicUsize::new(0));
    let fixed_hook = Arc::new(NativePromptHook {
        name: "host",
        prefix: "",
        calls: fixed_calls.clone(),
        order: order.clone(),
        tool_scope: None,
        tool_visibility: None,
    });
    let lifecycle = Arc::new(SchedulingLifecycle::default());
    let tool_calls = Arc::new(ToolProbeCalls::default());
    let mut agent = load_agent(
        &store,
        &caller,
        &canonical,
        &session.id,
        &branch.id,
        provider.clone(),
        Some(fixed_hook.clone()),
        lifecycle.clone(),
        tool_calls.clone(),
    );
    let tool_authority = agent.tool_binding_authority();
    let original_tool_bindings = tool_authority.permitted_bindings(&caller).unwrap();
    assert!(original_tool_bindings.is_empty());
    assert_eq!(tool_calls.spec.load(Ordering::Relaxed), 1);
    let accounts = agent.provider_accounts();
    let original_accounts = accounts.visible_accounts(&caller).unwrap();
    let initial_route = accounts.select(&caller, "fixture", "model").unwrap();
    let next_route = accounts.select(&caller, "fixture", "model-next").unwrap();
    assert!(accounts.select(&caller, "fixture", "unauthorized").is_err());
    let before_preparation = tool_calls.snapshot();
    let selected_tools = Arc::new(tool_authority.select_tools(&[PROBE_TOOL]).unwrap());
    let selected_visibility = Arc::new(
        tool_authority
            .authorize_tool_visibility(&[PROBE_TOOL])
            .unwrap(),
    );
    let empty_tools = Arc::new(tool_authority.select_tools(&[]).unwrap());
    assert_eq!(selected_tools.specs()[0].name, PROBE_TOOL);
    selected_tools.revalidate().unwrap();
    let definition = definition();
    let (installed, registry) = frozen_components(
        &definition,
        selected_tools.clone(),
        selected_visibility.clone(),
        empty_tools.clone(),
        initial_route.clone(),
        provider.clone(),
        retired.clone(),
        view_retired.clone(),
        hook_calls.clone(),
        order.clone(),
    );
    assert_eq!(view_retired.load(Ordering::Relaxed), 0);
    assert_eq!(hook_calls.load(Ordering::Relaxed), 0);
    let prepared = installed
        .prepare(definition.clone())
        .unwrap()
        .prepared
        .unwrap();
    let receipt = service
        .harnesses()
        .prepare(&context, "native-candidate", definition.clone())
        .unwrap();
    assert_eq!(tool_calls.snapshot(), before_preparation);
    assert!(lifecycle.applied.lock().unwrap().is_empty());
    assert!(agent.frozen_provider_selection().unwrap().is_none());
    let original_identity = agent.default_identity().unwrap();
    assert!(service
        .harnesses()
        .binding(&context, &canonical)
        .unwrap()
        .is_none());

    let mut unjournaled = Agent::builder(provider.clone(), AgentOptions::new("fixture", "model"))
        .build()
        .unwrap();
    unjournaled
        .bind_execution_owner(store.agent_execution_binding(&caller, &canonical).unwrap())
        .unwrap();
    assert!(service
        .harnesses()
        .bind_native(
            &context,
            &canonical,
            receipt.revision.as_str(),
            &prepared,
            &mut unjournaled,
        )
        .is_err());
    assert!(service
        .harnesses()
        .binding(&context, &canonical)
        .unwrap()
        .is_none());

    let binding = service
        .harnesses()
        .bind_native(
            &context,
            &canonical,
            receipt.revision.as_str(),
            &prepared,
            &mut agent,
        )
        .unwrap();
    assert_eq!(binding.binding_revision, 1);
    assert_eq!(tool_calls.snapshot(), before_preparation);
    assert!(Arc::ptr_eq(&prepared.components().toolset, &selected_tools));
    assert_eq!(
        prepared.components().route.identity(),
        initial_route.identity()
    );
    assert!(prepared
        .components()
        .route
        .same_account_registration(&initial_route));
    assert_eq!(
        accounts.visible_accounts(&caller).unwrap(),
        original_accounts
    );
    assert_eq!(binding.revision, receipt.revision.as_str());
    assert_eq!(binding.digest, receipt.digest);
    assert_eq!(
        agent.options().system_prompt,
        definition.instructions.join("\n\n")
    );
    assert_eq!(agent.options().max_output_bytes, 128);
    assert_eq!(agent.tool_parallelism(), SERIAL_STRATEGY);
    assert_eq!(*lifecycle.applied.lock().unwrap(), vec![SERIAL_STRATEGY]);
    let selected = agent.frozen_provider_selection().unwrap().unwrap();
    assert_eq!(selected.identity(), &original_identity);
    let idle_r1 = agent.auxiliary_executor().unwrap();

    // A rejected replacement leaves the actual Agent and original binding intact.
    let mut replacement = definition.clone();
    replacement.instructions = vec!["Different instructions.".into()];
    replacement.limits.max_model_rounds = 3;
    replacement.limits.max_output_bytes = 32;
    // A preparation can come from another attested bundle. Replacement must
    // preserve the original Agent's actual provider and component custody.
    let replacement_retired = Arc::new(AtomicUsize::new(0));
    let replacement_view_retired = Arc::new(AtomicUsize::new(0));
    let replacement_provider = Arc::new(RecordingProvider::default());
    let replacement_hook_calls = Arc::new(AtomicUsize::new(0));
    let (replacement_installed, replacement_registry) = frozen_components(
        &replacement,
        Arc::new(tool_authority.select_tools(&[]).unwrap()),
        selected_visibility.clone(),
        empty_tools.clone(),
        initial_route.clone(),
        replacement_provider.clone(),
        replacement_retired.clone(),
        replacement_view_retired.clone(),
        replacement_hook_calls.clone(),
        order.clone(),
    );
    drop(replacement_registry);
    let replacement_prepared = replacement_installed
        .prepare(replacement.clone())
        .unwrap()
        .prepared
        .unwrap();
    let replacement_receipt = service
        .harnesses()
        .prepare(&context, "native-replacement", replacement.clone())
        .unwrap();
    assert!(service
        .harnesses()
        .bind_native(
            &context,
            &canonical,
            replacement_receipt.revision.as_str(),
            &replacement_prepared,
            &mut agent,
        )
        .is_err());
    assert_eq!(
        agent.options().system_prompt,
        definition.instructions.join("\n\n")
    );
    assert_eq!(
        service.harnesses().binding(&context, &canonical).unwrap(),
        Some(binding.clone())
    );
    assert_eq!(retired.load(Ordering::Relaxed), 0);
    assert_eq!(hook_calls.load(Ordering::Relaxed), 0);
    assert_eq!(replacement_hook_calls.load(Ordering::Relaxed), 0);
    assert_eq!(fixed_calls.load(Ordering::Relaxed), 0);
    assert!(provider.prompts.lock().unwrap().is_empty());

    let turn = agent
        .prompt_as(
            &selected,
            "first exact turn",
            std::future::pending(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(turn.answer, "original loop result");
    assert_eq!(turn.id, 1);
    assert_eq!(turn.prompt, "first exact turn");
    assert!(turn
        .context_messages
        .iter()
        .all(|message| message.content != ORIGINAL_PREFIX && message.content != TOOL_GUIDANCE));
    assert_eq!(hook_calls.load(Ordering::Relaxed), 1);
    assert_eq!(
        *order.lock().unwrap(),
        vec!["context-v1", "host", "context", "audit"]
    );
    order.lock().unwrap().clear();
    {
        let prompts = provider.prompts.lock().unwrap();
        assert_eq!(prompts[0][0].content, ORIGINAL_PREFIX);
        assert_eq!(prompts[0][0].role, Role::System);
        assert!(prompts[0][2].content.contains("Be concise."));
        assert!(prompts[0][2]
            .content
            .contains("Preserve exact source identity."));
        assert!(!prompts[0][2].content.contains("legacy instructions"));
        assert_eq!(prompts[0].last().unwrap().content, "first exact turn");
    }
    assert_eq!(
        service
            .harnesses()
            .for_turn(&context, &format!("{canonical}/t:1"))
            .unwrap(),
        Some(binding.clone())
    );
    // Publishing another implementation leaves the exact installed R1 handle
    // and the original shared Prompt pipeline unchanged.
    let next_hook_calls = Arc::new(AtomicUsize::new(0));
    let (next_context, next_strategy, next_hook) = registry
        .register("fixture.native", Some(1), |registration| {
            let (context, strategy) = register_programs(
                registration,
                "native-v2",
                "context-v2",
                PARALLEL_STRATEGY,
                selected_tools.clone(),
                order.clone(),
            )?;
            let hook = registration.hook(
                "context-prefix",
                "hook-v2",
                1,
                InstructionHook::new(
                    "context",
                    NativeInstructionProgram {
                        prefix: NEXT_PREFIX,
                        model: "model-next",
                        tool_scope: selected_tools.clone(),
                        calls: next_hook_calls.clone(),
                        order: order.clone(),
                    },
                ),
            )?;
            Ok((context, strategy, hook))
        })
        .unwrap();
    assert_eq!(next_hook.descriptor().implementation_revision, "hook-v2");
    assert_eq!(
        next_strategy.descriptor().implementation_revision,
        "native-v2"
    );
    assert_eq!(agent.tool_parallelism(), SERIAL_STRATEGY);
    assert_eq!(registry.hooks().list().unwrap().len(), 3);
    let mut registered_hooks = registry.hooks();
    let parallel_strategy = Arc::downgrade(&registry.strategies().get(&next_strategy).unwrap());
    assert!(Arc::ptr_eq(
        &registry.snapshot().unwrap().hook(&next_hook).unwrap(),
        &registry.hooks().get(&next_hook).unwrap(),
    ));
    assert_eq!(
        next_hook_calls.load(Ordering::Relaxed),
        0,
        "publication and exact typed resolution do not evaluate authored instructions",
    );

    let activation = ActivateHarnessRequest {
        agent_ref: AgentRef::new(canonical.clone()).unwrap(),
        revision: replacement_receipt.revision.clone(),
        expected_binding: DecimalU64::new(1),
        boundary: HarnessActivationBoundary::NextTurn,
    };
    let activated = service
        .harnesses()
        .activate_installed(&context, "native-activation", &activation, &mut agent)
        .unwrap();
    assert_eq!(activated.binding.binding_revision.get(), 2);
    assert_eq!(activated.binding.revision, replacement_receipt.revision);
    let binding2 = service
        .harnesses()
        .binding(&context, &canonical)
        .unwrap()
        .unwrap();
    assert_eq!(binding2.binding_revision, 2);
    assert_eq!(agent.harness_execution_pin().unwrap().binding_revision, 2);
    assert_eq!(
        agent.options().system_prompt,
        replacement.instructions.join("\n\n")
    );
    assert_eq!(agent.options().max_output_bytes, 32);
    assert_eq!(agent.tool_parallelism(), SERIAL_STRATEGY);
    assert_eq!(
        agent
            .frozen_provider_selection()
            .unwrap()
            .unwrap()
            .identity(),
        &original_identity
    );

    // A stale CAS and changed semantics under an accepted key change neither
    // the durable selection nor the real Agent configuration.
    assert!(service
        .harnesses()
        .activate_native(
            &context,
            "stale-activation",
            &activation,
            &replacement_prepared,
            &mut agent,
        )
        .is_err());
    let mut collision = activation.clone();
    collision.revision = receipt.revision.clone();
    assert!(service
        .harnesses()
        .activate_native(
            &context,
            "native-activation",
            &collision,
            &prepared,
            &mut agent,
        )
        .is_err());
    assert_eq!(
        service.harnesses().binding(&context, &canonical).unwrap(),
        Some(binding2.clone())
    );
    assert_eq!(
        agent.options().system_prompt,
        replacement.instructions.join("\n\n")
    );

    let second = agent
        .prompt("second exact turn", std::future::pending(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(second.id, 2);
    assert_eq!(second.answer, "original loop result");
    assert_eq!(second.prompt, "second exact turn");
    assert_eq!(
        *order.lock().unwrap(),
        vec!["context-v1", "host", "context", "audit"]
    );
    order.lock().unwrap().clear();
    assert_eq!(hook_calls.load(Ordering::Relaxed), 2);
    assert_eq!(replacement_hook_calls.load(Ordering::Relaxed), 0);
    assert_eq!(next_hook_calls.load(Ordering::Relaxed), 0);
    assert_eq!(provider.prompts.lock().unwrap().len(), 2);
    {
        let prompts = provider.prompts.lock().unwrap();
        assert_eq!(prompts[1][0].content, ORIGINAL_PREFIX);
        assert!(prompts[1][2].content.contains("Different instructions."));
        assert_eq!(
            prompts[1]
                .iter()
                .filter(|message| message.content == ORIGINAL_PREFIX)
                .count(),
            1
        );
        assert_eq!(
            prompts[1]
                .iter()
                .filter(|message| message.role == Role::User)
                .map(|message| message.content.as_str())
                .collect::<Vec<_>>(),
            vec!["first exact turn", "second exact turn"]
        );
    }
    assert!(replacement_provider.prompts.lock().unwrap().is_empty());
    assert_eq!(view_retired.load(Ordering::Relaxed), 0);
    assert_eq!(replacement_view_retired.load(Ordering::Relaxed), 0);
    assert_eq!(
        service
            .harnesses()
            .for_turn(&context, &format!("{canonical}/t:1"))
            .unwrap(),
        Some(binding.clone())
    );
    assert_eq!(
        service
            .harnesses()
            .for_turn(&context, &format!("{canonical}/t:2"))
            .unwrap(),
        Some(binding2.clone())
    );

    // Metadata-only activation cannot manufacture R2. Native preparation uses
    // the exact registered implementation and reverses the selected order.
    let mut changed_graph = service
        .harnesses()
        .fork(&context, &binding2.revision, None)
        .unwrap();
    let [new_context, new_strategy, new_toolset, new_route] = [
        &replacement.context,
        &replacement.strategy,
        &replacement.toolset,
        &replacement.route,
    ]
    .map(|root| {
        changed_graph
            .repin_component(root, "native-v2")
            .unwrap()
            .clone()
    });
    let new_hook = changed_graph
        .repin_component(&context_hook_reference(), "hook-v2")
        .unwrap()
        .clone();
    changed_graph.hooks.as_mut().unwrap().reverse();
    let changed_snapshot = registry.snapshot().unwrap();
    // Both exact revisions of the same Strategy are available in one installation.
    let mut inventory = changed_graph.components.clone();
    inventory.push(ComponentBinding {
        component: replacement.strategy.clone(),
        dependencies: vec![],
    });
    let changed_installed =
        FrozenComponents::from_resolved(inventory, &changed_snapshot, |resolver| {
            resolver.context(&new_context, &next_context)?;
            resolver.loop_strategy(&new_strategy, &next_strategy)?;
            resolver.loop_strategy(&replacement.strategy, &prepared.components().strategy_key)?;
            resolver.toolset(&new_toolset, &empty_tools)?;
            resolver.route(&new_route, &next_route)?;
            resolver.view(&context_view_reference(), &prepared.components().view_key)?;
            resolver.hook(&audit_hook_reference(), &prepared.components().audit_key)?;
            resolver.hook(&new_hook, &next_hook)?;
            Ok(())
        })
        .unwrap();
    // Keep the R2 Context while switching back to serial scheduling and no managed Hooks.
    let mut empty_definition = changed_graph.clone();
    empty_definition.hooks = Some(vec![]);
    empty_definition
        .components
        .retain(|binding| binding.component.role != ComponentRole::Hook);
    empty_definition
        .repin_component(&new_strategy, &replacement.strategy.revision)
        .unwrap();
    let empty_prepared = changed_installed
        .prepare(empty_definition.clone())
        .unwrap()
        .prepared
        .unwrap();
    let changed_prepared = changed_installed
        .prepare(changed_graph.clone())
        .unwrap()
        .prepared
        .unwrap();
    drop(registry);
    let changed_candidate = service
        .harnesses()
        .prepare(&context, "native-hook-change", changed_graph)
        .unwrap();
    let changed_request = ActivateHarnessRequest {
        agent_ref: activation.agent_ref.clone(),
        revision: changed_candidate.revision,
        expected_binding: DecimalU64::new(2),
        boundary: HarnessActivationBoundary::NextTurn,
    };
    assert!(service
        .harnesses()
        .activate_installed(
            &context,
            "native-hook-activation",
            &changed_request,
            &mut agent,
        )
        .is_err());
    assert_eq!(
        service.harnesses().binding(&context, &canonical).unwrap(),
        Some(binding2.clone())
    );
    assert_eq!(hook_calls.load(Ordering::Relaxed), 2);
    assert_eq!(next_hook_calls.load(Ordering::Relaxed), 0);

    // Every unchanged selected reference keeps its exact dependencies, even
    // when other executable roles have checked replacement handles.
    let audit = audit_hook_reference();
    for (current, retained, kind) in [
        (&new_context, &replacement.context, "base"),
        (&audit, &audit, "hook"),
        (&new_strategy, &replacement.strategy, "strategy"),
        (&new_toolset, &replacement.toolset, "toolset"),
        (&new_route, &replacement.route, "route"),
    ] {
        let mut incompatible = changed_prepared.definition().clone();
        incompatible
            .repin_component(current, &retained.revision)
            .unwrap();
        incompatible
            .components
            .iter_mut()
            .find(|binding| &binding.component == retained)
            .unwrap()
            .dependencies
            .push(new_hook.clone());
        let bad_native = FrozenComponents::from_snapshot(
            incompatible.components.clone(),
            changed_snapshot.clone(),
            |resolver| {
                let key = if retained.role == ComponentRole::Context {
                    &prepared.components().context_key
                } else {
                    &next_context
                };
                drop(resolver.context(&incompatible.context, key)?);
                let strategy_key = if retained.role == ComponentRole::Strategy {
                    &prepared.components().strategy_key
                } else {
                    &next_strategy
                };
                drop(resolver.loop_strategy(&incompatible.strategy, strategy_key)?);
                let tools = if retained.role == ComponentRole::Toolset {
                    &prepared.components().toolset
                } else {
                    &empty_tools
                };
                drop(resolver.toolset(&incompatible.toolset, tools)?);
                let route = if retained.role == ComponentRole::Route {
                    &initial_route
                } else {
                    &next_route
                };
                drop(resolver.route(&incompatible.route, route)?);
                drop(resolver.view(&context_view_reference(), &prepared.components().view_key)?);
                drop(resolver.hook(&audit_hook_reference(), &prepared.components().audit_key)?);
                resolver.hook(&new_hook, &next_hook)
            },
        )
        .unwrap();
        let bad_prepared = bad_native
            .prepare(incompatible.clone())
            .unwrap()
            .prepared
            .unwrap();
        let bad_candidate = service
            .harnesses()
            .prepare(
                &context,
                &format!("changed-{kind}-dependency"),
                incompatible,
            )
            .unwrap();
        let bad_request = ActivateHarnessRequest {
            revision: bad_candidate.revision,
            ..changed_request.clone()
        };
        assert!(service
            .harnesses()
            .activate_native(
                &context,
                &format!("reject-{kind}-dependency"),
                &bad_request,
                &bad_prepared,
                &mut agent,
            )
            .is_err());
        assert_eq!(
            service.harnesses().binding(&context, &canonical).unwrap(),
            Some(binding2.clone())
        );
    }
    // Equal empty selections from another original owner are not interchangeable.
    let foreign_authority = aw_agent_core::tool::ToolBindingAuthority::default();
    let foreign_tools = Arc::new(foreign_authority.select_tools(&[]).unwrap());
    let foreign_installed = FrozenComponents::from_snapshot(
        changed_prepared.definition().components.clone(),
        changed_snapshot.clone(),
        |resolver| {
            drop(resolver.context(&new_context, &next_context)?);
            drop(resolver.loop_strategy(&new_strategy, &next_strategy)?);
            drop(resolver.toolset(&new_toolset, &foreign_tools)?);
            drop(resolver.route(&new_route, &next_route)?);
            drop(resolver.view(&context_view_reference(), &prepared.components().view_key)?);
            drop(resolver.hook(&audit_hook_reference(), &prepared.components().audit_key)?);
            resolver.hook(&new_hook, &next_hook)
        },
    )
    .unwrap();
    let foreign_prepared = foreign_installed
        .prepare(changed_prepared.definition().clone())
        .unwrap()
        .prepared
        .unwrap();
    let before_foreign = tool_calls.snapshot();
    assert!(service
        .harnesses()
        .activate_native(
            &context,
            "foreign-toolset-owner",
            &changed_request,
            &foreign_prepared,
            &mut agent,
        )
        .is_err());
    assert_eq!(tool_calls.snapshot(), before_foreign);
    assert_eq!(
        service.harnesses().binding(&context, &canonical).unwrap(),
        Some(binding2.clone())
    );
    assert_eq!(agent.tool_parallelism(), SERIAL_STRATEGY);
    drop(foreign_prepared);
    drop(foreign_installed);

    // Equal account metadata and the same provider allocation do not transfer
    // custody from a foreign original account pool into this Agent.
    let foreign_accounts = ProviderAccounts::new("local").unwrap();
    foreign_accounts
        .register(original_accounts[0].clone(), provider.clone())
        .unwrap();
    let foreign_route = foreign_accounts
        .select(&caller, "fixture", "model-next")
        .unwrap();
    assert_eq!(foreign_route.identity(), next_route.identity());
    assert!(!foreign_route.same_account_registration(&next_route));
    let foreign_installed = FrozenComponents::from_snapshot(
        changed_prepared.definition().components.clone(),
        changed_snapshot.clone(),
        |resolver| {
            drop(resolver.context(&new_context, &next_context)?);
            drop(resolver.loop_strategy(&new_strategy, &next_strategy)?);
            drop(resolver.toolset(&new_toolset, &empty_tools)?);
            drop(resolver.route(&new_route, &foreign_route)?);
            drop(resolver.view(&context_view_reference(), &prepared.components().view_key)?);
            drop(resolver.hook(&audit_hook_reference(), &prepared.components().audit_key)?);
            resolver.hook(&new_hook, &next_hook)
        },
    )
    .unwrap();
    let foreign_prepared = foreign_installed
        .prepare(changed_prepared.definition().clone())
        .unwrap()
        .prepared
        .unwrap();
    assert!(service
        .harnesses()
        .activate_native(
            &context,
            "foreign-route-owner",
            &changed_request,
            &foreign_prepared,
            &mut agent,
        )
        .is_err());
    assert_eq!(
        service.harnesses().binding(&context, &canonical).unwrap(),
        Some(binding2.clone())
    );
    assert_eq!(agent.default_identity().unwrap(), original_identity);
    assert_eq!(agent.options().model, "model");
    assert_eq!(provider.models.lock().unwrap().len(), 2);
    assert_eq!(
        accounts.visible_accounts(&caller).unwrap(),
        original_accounts
    );
    drop(foreign_prepared);
    drop(foreign_installed);
    drop(changed_snapshot);

    // The original scheduling owner can refuse a supported strategy before CAS.
    // No partial native installation or lifecycle apply survives that refusal.
    let applied_before = lifecycle.applied.lock().unwrap().len();
    lifecycle.reject_parallel.store(true, Ordering::Relaxed);
    let refused = service
        .harnesses()
        .activate_native(
            &context,
            "reject-loop-strategy",
            &changed_request,
            &changed_prepared,
            &mut agent,
        )
        .expect_err("original lifecycle must reject unsupported scheduling");
    assert!(refused
        .to_string()
        .contains("parallel strategy unavailable"));
    assert_eq!(
        service.harnesses().binding(&context, &canonical).unwrap(),
        Some(binding2.clone())
    );
    assert_eq!(agent.tool_parallelism(), SERIAL_STRATEGY);
    assert_eq!(lifecycle.applied.lock().unwrap().len(), applied_before);
    lifecycle.reject_parallel.store(false, Ordering::Relaxed);

    let before_activation = tool_calls.snapshot();
    let hook_activation = service
        .harnesses()
        .activate_native(
            &context,
            "native-hook-install",
            &changed_request,
            &changed_prepared,
            &mut agent,
        )
        .unwrap();
    assert_eq!(hook_activation.binding.binding_revision.get(), 3);
    assert_eq!(&agent.default_identity().unwrap(), next_route.identity());
    assert_eq!(agent.options().model, "model-next");
    assert!(agent
        .frozen_provider_selection()
        .unwrap()
        .unwrap()
        .same_account_registration(&initial_route));
    assert_eq!(
        accounts.visible_accounts(&caller).unwrap(),
        original_accounts
    );
    assert_eq!(tool_calls.snapshot(), before_activation);
    assert_eq!(agent.tool_parallelism(), PARALLEL_STRATEGY);
    assert_eq!(
        lifecycle.applied.lock().unwrap().last(),
        Some(&PARALLEL_STRATEGY)
    );
    assert!(tool_authority
        .downgrade()
        .belongs_to(&agent.tool_binding_authority()));
    assert_eq!(
        tool_authority.permitted_bindings(&caller).unwrap(),
        original_tool_bindings
    );
    let applied_after = lifecycle.applied.lock().unwrap().len();
    assert_eq!(
        service
            .harnesses()
            .activate_native(
                &context,
                "native-hook-install",
                &changed_request,
                &changed_prepared,
                &mut agent,
            )
            .unwrap(),
        hook_activation
    );
    assert_eq!(lifecycle.applied.lock().unwrap().len(), applied_after);
    let idle_r2 = agent.auxiliary_executor().unwrap();
    let artifact = attach_native_context(
        &store,
        &caller,
        &session.id,
        &branch.id,
        "native-context-attach",
    );
    let third = agent
        .prompt(
            "third revised hook turn",
            std::future::pending(),
            |_| Ok(()),
        )
        .await
        .unwrap();
    assert_eq!(third.id, 3);
    assert_eq!(third.invocations.len(), 1);
    assert_eq!(&third.invocations[0].identity, next_route.identity());
    assert_eq!(
        provider.models.lock().unwrap().last().unwrap(),
        "model-next"
    );
    assert_eq!(third.prompt, "third revised hook turn");
    assert_eq!(
        *order.lock().unwrap(),
        vec!["context-v2", "host", "audit", "context"]
    );
    order.lock().unwrap().clear();
    assert_eq!(fixed_calls.load(Ordering::Relaxed), 3);
    assert_eq!(hook_calls.load(Ordering::Relaxed), 2);
    assert_eq!(next_hook_calls.load(Ordering::Relaxed), 1);
    assert_eq!(provider.prompts.lock().unwrap()[2][0].content, NEXT_PREFIX);
    assert!(provider.prompts.lock().unwrap()[2]
        .iter()
        .any(|message| message.content.contains("Selected native")));
    assert!(provider.prompts.lock().unwrap()[2]
        .iter()
        .all(|message| !message
            .content
            .contains("Selected native context evidence.")));
    {
        let db = rusqlite::Connection::open_with_flags(
            temp.0.join("sessions.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let (artifacts, prefixes): (String, String) = db.query_row(
            "SELECT artifact_ids_json,prefix_bytes_json FROM context_prompt_projections WHERE prefix_bytes_json IS NOT NULL",
            [], |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap();
        assert_eq!(artifacts, format!("[\"{}\"]", artifact));
        assert_eq!(prefixes, "[15]");
    }
    assert!(store
        .context_pending(&caller, &session.id, &branch.id)
        .unwrap()
        .is_empty());
    assert!(third
        .context_messages
        .iter()
        .all(|message| message.content != NEXT_PREFIX && message.content != TOOL_GUIDANCE));
    assert_eq!(
        service
            .harnesses()
            .for_turn(&context, &format!("{canonical}/t:3"))
            .unwrap()
            .unwrap()
            .revision,
        hook_activation.binding.revision.as_str()
    );

    // Explicitly clearing the selected suffix still runs the fixed host guard.
    let empty_candidate = service
        .harnesses()
        .prepare(&context, "no-selected-hooks", empty_definition)
        .unwrap();
    let empty_request = ActivateHarnessRequest {
        revision: empty_candidate.revision,
        expected_binding: DecimalU64::new(3),
        ..changed_request.clone()
    };
    let emptied = service
        .harnesses()
        .activate_prepared(
            &context,
            "clear-selected-hooks",
            &empty_request,
            &empty_prepared.into(),
            &mut agent,
        )
        .unwrap();
    assert_eq!(emptied.binding.binding_revision.get(), 4);
    assert_eq!(agent.tool_parallelism(), SERIAL_STRATEGY);
    // Superseded selections stay alive for the captured executor, not the live Context.
    drop(changed_prepared);
    drop(changed_installed);
    assert!(matches!(
        registered_hooks.remove(&next_hook, None),
        Err(aw_agent_core::Error::Conflict(_))
    ));
    drop(idle_r2);
    registered_hooks.remove(&next_hook, None).unwrap();
    drop(registered_hooks);
    assert!(
        parallel_strategy.upgrade().is_none(),
        "unchanged Context still pins replaced Strategy"
    );
    let fourth = agent
        .prompt("fourth host-only turn", std::future::pending(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(fourth.id, 4);
    assert_eq!(
        *provider.models.lock().unwrap(),
        vec!["model", "model", "model-next", "model-next"]
    );
    assert_eq!(*order.lock().unwrap(), vec!["context-v2", "host"]);
    order.lock().unwrap().clear();
    assert_eq!(fixed_calls.load(Ordering::Relaxed), 4);
    assert_eq!(hook_calls.load(Ordering::Relaxed), 2);
    assert_eq!(next_hook_calls.load(Ordering::Relaxed), 1);
    assert!(provider.prompts.lock().unwrap()[3]
        .iter()
        .all(|message| message.content != ORIGINAL_PREFIX
            && message.content != NEXT_PREFIX
            && message.content != TOOL_GUIDANCE));
    let accepted = store
        .read_agent_branch_view(&caller, &session.id, &branch.id)
        .unwrap();
    assert_eq!(accepted.history.turns.len(), 4);
    assert_eq!(
        accepted
            .history
            .turns
            .iter()
            .flat_map(|turn| &turn.invocations)
            .map(|invocation| invocation.identity.model.as_str())
            .collect::<Vec<_>>(),
        vec!["model", "model", "model-next", "model-next"]
    );
    assert!(accepted.history.turns.iter().all(|turn| {
        turn.context_messages.iter().all(|message| {
            message.content != ORIGINAL_PREFIX
                && message.content != NEXT_PREFIX
                && message.content != TOOL_GUIDANCE
        })
    }));

    let rollback = ActivateHarnessRequest {
        agent_ref: activation.agent_ref.clone(),
        revision: receipt.revision.clone(),
        expected_binding: DecimalU64::new(4),
        boundary: HarnessActivationBoundary::NextTurn,
    };
    let rolled_back = service
        .harnesses()
        .activate_native(
            &context,
            "native-rollback",
            &rollback,
            &prepared,
            &mut agent,
        )
        .unwrap();
    assert_eq!(rolled_back.binding.binding_revision.get(), 5);
    assert_eq!(agent.default_identity().unwrap(), original_identity);
    assert_eq!(agent.options().model, "model");
    assert_eq!(
        accounts.visible_accounts(&caller).unwrap(),
        original_accounts
    );
    let binding3 = service
        .harnesses()
        .binding(&context, &canonical)
        .unwrap()
        .unwrap();
    assert_eq!(binding3.revision, binding.revision);
    assert_eq!(binding3.binding_revision, 5);
    assert_eq!(
        agent.options().system_prompt,
        definition.instructions.join("\n\n")
    );
    assert_eq!(agent.options().max_output_bytes, 128);
    assert_eq!(agent.tool_parallelism(), SERIAL_STRATEGY);
    let applied_before_replay = lifecycle.applied.lock().unwrap().len();
    let replay = service
        .harnesses()
        .activate_installed(&context, "native-activation", &activation, &mut agent)
        .unwrap();
    assert_eq!(replay, activated);
    assert_eq!(agent.tool_parallelism(), SERIAL_STRATEGY);
    assert_eq!(
        lifecycle.applied.lock().unwrap().len(),
        applied_before_replay
    );
    assert_eq!(
        tool_authority.permitted_bindings(&caller).unwrap(),
        original_tool_bindings
    );
    assert_eq!(agent.harness_execution_pin().unwrap().binding_revision, 5);
    assert_eq!(
        agent.options().system_prompt,
        definition.instructions.join("\n\n")
    );
    assert_eq!(
        service.harnesses().binding(&context, &canonical).unwrap(),
        Some(binding3.clone())
    );
    // Rollback selects R1 at a new binding generation; an idle old capture
    // retains code but cannot use that new admission or start another effect.
    let stale_input = aw_agent_core::AuxiliaryInput {
        kind: aw_agent_core::AuxiliaryKind::Side,
        messages: vec![Message::text(0, Role::User, "stale captured executor")],
        max_output_bytes: 128,
        timeout: std::time::Duration::from_secs(1),
    };
    let stale_journal = aw_store::AuxiliaryJournalHandle::new(
        store.clone(),
        caller.clone(),
        &session.id,
        &branch.name,
    );
    assert!(idle_r1
        .execute(
            &selected,
            &stale_input,
            &stale_journal,
            std::future::pending()
        )
        .await
        .is_err());
    assert_eq!(provider.prompts.lock().unwrap().len(), 4);
    drop(stale_journal);
    drop(replacement_prepared);
    drop(replacement_installed);
    assert_eq!(replacement_retired.load(Ordering::Relaxed), 1);
    assert_eq!(replacement_view_retired.load(Ordering::Relaxed), 1);
    drop(prepared);
    drop(installed);
    assert_eq!(retired.load(Ordering::Relaxed), 0);
    assert_eq!(view_retired.load(Ordering::Relaxed), 0);
    drop(agent);
    assert_eq!(retired.load(Ordering::Relaxed), 0);
    assert_eq!(view_retired.load(Ordering::Relaxed), 0);
    drop(idle_r1);
    assert_eq!(retired.load(Ordering::Relaxed), 1);
    assert_eq!(view_retired.load(Ordering::Relaxed), 1);
    drop(service);
    drop(store);

    // Reopen restores only metadata. A legacy Agent cannot execute under its label.
    let store = SessionStore::open(&temp.0).unwrap();
    let service = Service::from_store(store.clone());
    let restored_lifecycle = Arc::new(SchedulingLifecycle::default());
    let restored_tool_calls = Arc::new(ToolProbeCalls::default());
    let mut missing = load_agent(
        &store,
        &caller,
        &canonical,
        &session.id,
        &branch.id,
        provider.clone(),
        Some(fixed_hook.clone()),
        restored_lifecycle.clone(),
        restored_tool_calls.clone(),
    );
    assert!(missing
        .prompt("must not run", std::future::pending(), |_| Ok(()))
        .await
        .is_err());
    assert_eq!(provider.prompts.lock().unwrap().len(), 4);
    assert_eq!(
        service.harnesses().binding(&context, &canonical).unwrap(),
        Some(binding3.clone())
    );
    assert_eq!(
        service
            .harnesses()
            .for_turn(&context, &format!("{canonical}/t:1"))
            .unwrap(),
        Some(binding.clone())
    );

    let restored_hook_calls = Arc::new(AtomicUsize::new(0));
    let restored_tools = Arc::new(
        missing
            .tool_binding_authority()
            .select_tools(&[PROBE_TOOL])
            .unwrap(),
    );
    let restored_visibility = Arc::new(
        missing
            .tool_binding_authority()
            .authorize_tool_visibility(&[PROBE_TOOL])
            .unwrap(),
    );
    assert_eq!(
        serde_json::to_value(restored_tools.specs()).unwrap(),
        serde_json::to_value(selected_tools.specs()).unwrap()
    );
    let restored_route = missing
        .provider_accounts()
        .select(&caller, "fixture", "model")
        .unwrap();
    assert_eq!(restored_route.identity(), initial_route.identity());
    assert!(!restored_route.same_account_registration(&initial_route));
    let restored_context_tools =
        Arc::new(missing.tool_binding_authority().select_tools(&[]).unwrap());
    let before_restore = restored_tool_calls.snapshot();
    // Restore validates Toolset, Route, visibility and Context scopes separately.
    for (tools, visibility, context_tools, route) in [
        (
            selected_tools.clone(),
            restored_visibility.clone(),
            restored_context_tools.clone(),
            restored_route.clone(),
        ),
        (
            restored_tools.clone(),
            restored_visibility.clone(),
            restored_context_tools.clone(),
            initial_route.clone(),
        ),
        (
            restored_tools.clone(),
            selected_visibility.clone(),
            restored_context_tools.clone(),
            restored_route.clone(),
        ),
        (
            restored_tools.clone(),
            restored_visibility.clone(),
            empty_tools.clone(),
            restored_route.clone(),
        ),
    ] {
        let (stale_installed, _) = frozen_components(
            &definition,
            tools,
            visibility,
            context_tools,
            route,
            provider.clone(),
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicUsize::new(0)),
            order.clone(),
        );
        let stale_prepared = stale_installed
            .prepare(definition.clone())
            .unwrap()
            .prepared
            .unwrap();
        assert!(service
            .harnesses()
            .bind_native(
                &context,
                &canonical,
                receipt.revision.as_str(),
                &stale_prepared,
                &mut missing,
            )
            .is_err());
        assert!(missing.harness_execution_pin().is_none());
        assert_eq!(restored_tool_calls.snapshot(), before_restore);
        assert_eq!(provider.models.lock().unwrap().len(), 4);
    }
    let (installed, restored_registry) = frozen_components(
        &definition,
        restored_tools,
        restored_visibility,
        restored_context_tools,
        restored_route.clone(),
        provider.clone(),
        retired.clone(),
        view_retired.clone(),
        restored_hook_calls.clone(),
        order.clone(),
    );
    drop(restored_registry);
    let prepared = installed.prepare(definition).unwrap().prepared.unwrap();
    let restored = service
        .harnesses()
        .bind_native(
            &context,
            &canonical,
            receipt.revision.as_str(),
            &prepared,
            &mut missing,
        )
        .unwrap();
    assert_eq!(restored, binding3);
    assert_eq!(missing.default_identity().unwrap(), original_identity);
    assert_eq!(missing.options().model, "model");
    assert_eq!(
        missing
            .provider_accounts()
            .visible_accounts(&caller)
            .unwrap(),
        original_accounts
    );
    assert_eq!(restored_tool_calls.snapshot(), before_restore);
    assert!(missing
        .tool_binding_authority()
        .permitted_bindings(&caller)
        .unwrap()
        .is_empty());
    assert_eq!(missing.tool_parallelism(), SERIAL_STRATEGY);
    assert_eq!(
        *restored_lifecycle.applied.lock().unwrap(),
        vec![SERIAL_STRATEGY]
    );
    assert_eq!(missing.harness_execution_pin().unwrap().binding_revision, 5);
    let full_artifact = attach_native_context(
        &store,
        &caller,
        &session.id,
        &branch.id,
        "restored-native-context-attach",
    );
    // Publish after journal admission but before the original provider call.
    let successor = ActivateHarnessRequest {
        expected_binding: restored.binding_revision.into(),
        ..activation
    };
    let fifth = missing
        .prompt("fifth exact turn", std::future::pending(), |event| {
            if matches!(event, aw_agent_core::AgentEvent::Started { .. }) {
                let aw_store::HarnessActivationStart::Prepared(change) = store
                    .host_harness_activate_prepare(
                        &caller,
                        &canonical,
                        "live-successor",
                        &successor,
                    )?
                else {
                    panic!("expected fresh activation")
                };
                change.commit()?;
            }
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(fifth.answer, "original loop result");
    assert_eq!(
        service
            .harnesses()
            .binding(&context, &canonical)
            .unwrap()
            .unwrap()
            .binding_revision,
        6
    );
    assert_eq!(fifth.id, 5);
    assert_eq!(fifth.invocations.len(), 1);
    assert_eq!(fifth.invocations[0].identity, original_identity);
    assert_eq!(
        *provider.models.lock().unwrap(),
        vec!["model", "model", "model-next", "model-next", "model"]
    );
    assert_eq!(
        service
            .harnesses()
            .for_turn(&context, &format!("{canonical}/t:5"))
            .unwrap(),
        Some(binding3)
    );
    assert_eq!(provider.prompts.lock().unwrap().len(), 5);
    assert_eq!(
        provider.prompts.lock().unwrap()[4][0].content,
        ORIGINAL_PREFIX
    );
    assert!(provider.prompts.lock().unwrap()[4][2]
        .content
        .contains("Be concise."));
    assert_eq!(fifth.prompt, "fifth exact turn");
    assert!(provider.prompts.lock().unwrap()[4]
        .iter()
        .any(|message| message
            .content
            .contains("Selected native context evidence.")));
    {
        let db = rusqlite::Connection::open_with_flags(
            temp.0.join("sessions.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let prefixes: Option<String> = db
            .query_row(
                "SELECT prefix_bytes_json FROM context_prompt_projections WHERE artifact_ids_json=?1",
                [format!("[\"{}\"]", full_artifact)],
                |row| row.get(0),
            )
            .unwrap();
        assert!(
            prefixes.is_none(),
            "empty disclosure scope preserves full text"
        );
    }
    assert!(store
        .context_pending(&caller, &session.id, &branch.id)
        .unwrap()
        .is_empty());
    for (index, messages) in provider.prompts.lock().unwrap().iter().enumerate() {
        let guidance = messages
            .iter()
            .filter(|message| message.content == TOOL_GUIDANCE)
            .collect::<Vec<_>>();
        if index == 3 {
            assert!(
                guidance.is_empty(),
                "empty Hook selection contributes no guidance"
            );
        } else {
            assert_eq!(
                guidance.len(),
                1,
                "selected program contributes exactly once"
            );
            assert_eq!(messages[1].content, TOOL_GUIDANCE);
            assert_eq!(guidance[0].role, Role::System);
        }
    }
    assert!(fifth
        .context_messages
        .iter()
        .all(|message| message.content != TOOL_GUIDANCE));
    assert_eq!(
        *order.lock().unwrap(),
        vec!["context-v1", "host", "context", "audit"]
    );
    assert_eq!(fixed_calls.load(Ordering::Relaxed), 5);
    assert_eq!(restored_hook_calls.load(Ordering::Relaxed), 1);

    let live = service
        .harnesses()
        .binding(&context, &canonical)
        .unwrap()
        .unwrap();
    let stale = service
        .harnesses()
        .restore_installed(&context, &restored, &mut missing);
    assert!(matches!(stale, Err(aw_agent_core::Error::Conflict(_))));
    assert_eq!(missing.harness_execution_pin().unwrap().binding_revision, 5);
    service
        .harnesses()
        .restore_installed(&context, &live, &mut missing)
        .unwrap();
    let sixth = missing
        .prompt("next on original Agent", std::future::pending(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(sixth.id, 6);
    assert!(provider.prompts.lock().unwrap()[5]
        .iter()
        .any(|message| message.content.contains("Different instructions.")));
    assert_eq!(
        service
            .harnesses()
            .for_turn(&context, &format!("{canonical}/t:6"))
            .unwrap(),
        Some(live)
    );
    let restored_selection = missing.frozen_provider_selection().unwrap().unwrap();
    assert_eq!(restored_selection.identity(), &original_identity);
    missing
        .provider_accounts()
        .revoke(&original_identity.account_id)
        .unwrap();
    assert!(missing.frozen_provider_selection().is_err());
    assert!(restored_selection.revalidate().is_err());
    assert!(missing
        .prompt("revoked original owner", std::future::pending(), |_| Ok(()))
        .await
        .is_err());
    assert_eq!(restored_hook_calls.load(Ordering::Relaxed), 2);
    assert_eq!(provider.prompts.lock().unwrap().len(), 6);
    assert_eq!(tool_calls.spec.load(Ordering::Relaxed), 1);
    assert_eq!(tool_calls.validate.load(Ordering::Relaxed), 0);
    assert_eq!(tool_calls.execute.load(Ordering::Relaxed), 0);
    assert_eq!(restored_tool_calls.spec.load(Ordering::Relaxed), 1);
    assert_eq!(restored_tool_calls.validate.load(Ordering::Relaxed), 0);
    assert_eq!(restored_tool_calls.execute.load(Ordering::Relaxed), 0);
    drop(prepared);
    drop(installed);
    assert_eq!(view_retired.load(Ordering::Relaxed), 1);
    drop(missing);
    assert_eq!(retired.load(Ordering::Relaxed), 2);
    assert_eq!(view_retired.load(Ordering::Relaxed), 2);
}

const INCREMENT: &str = "increment";

struct CounterProvider;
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
        Box::pin(async { Err(aw_agent_core::Error::Protocol("expected Tool invocation")) })
    }

    fn stream_tools<'a>(
        &'a self,
        messages: &'a [Message],
        _: &'a str,
        specs: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            let last = messages.last().unwrap();
            let mut reply = ModelReply::default();
            if last.role == Role::User {
                assert!(matches!(specs, [tool] if tool.name == INCREMENT));
                reply.tool_calls.push(ToolCall {
                    id: format!("increment-{}", last.id),
                    name: INCREMENT.into(),
                    arguments: serde_json::json!({}),
                });
                reply.meta.finish_reason = "tool_calls".into();
            } else {
                assert_eq!(last.role, Role::Tool);
                sink(&last.content)?;
                reply.meta.finish_reason = "stop".into();
            }
            Ok(reply)
        })
    }
}

#[derive(Default)]
struct IncrementTool(Mutex<Option<Arc<NativeStateWriter<u64>>>>);
impl Tool for IncrementTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: INCREMENT.into(),
            description: "Increment the selected counter".into(),
            parameters: serde_json::json!({"type":"object", "additionalProperties":false}),
            effect: ToolEffect::Write,
        }
    }

    fn validate(&self, args: &serde_json::Value) -> aw_agent_core::Result<()> {
        if args == &serde_json::json!({}) {
            Ok(())
        } else {
            Err(aw_agent_core::Error::Denied("expected empty arguments"))
        }
    }

    fn execute<'a>(&'a self, _: ToolContext, _: &'a serde_json::Value) -> ToolFuture<'a> {
        Box::pin(async { Err(aw_agent_core::Error::Denied("requires journaled Write")) })
    }

    fn execute_write<'a>(
        &'a self,
        mut call: NativeToolWrite<'a>,
        _: &'a serde_json::Value,
    ) -> ToolFuture<'a> {
        Box::pin(async move {
            let writer = self.0.lock().unwrap().clone().unwrap();
            let base = call.snapshot(&writer).await?;
            let generation = call.replace(&writer, &base, base.value + 1).await?;
            Ok(ToolOutput::text(format!("published {generation}")))
        })
    }
}

async fn increment(agent: &mut Agent) -> Turn {
    agent
        .prompt("increment", std::future::pending(), |_| Ok(()))
        .await
        .unwrap()
}

#[tokio::test]
async fn prepared_state_writer_follows_the_installed_toolset_and_binding_generation() {
    let HarnessSession {
        temp: _temp,
        store,
        caller,
        session,
        branch,
        project,
        canonical,
    } = harness_session();
    let context = CallContext::from_trusted_host(&caller, &canonical, &project).unwrap();
    let service = Service::from_store(store.clone());
    let harnesses = service.harnesses();
    let lifecycle = Arc::new(SchedulingLifecycle::default());
    let tool = Arc::new(IncrementTool::default());
    let mut agent = Agent::builder(
        Arc::new(CounterProvider),
        AgentOptions::new("fixture", "model"),
    )
    .versioned_tool(
        tool.clone(),
        aw_agent_core::ComponentVersion::new("counter-v1", 1).unwrap(),
    )
    .tool_policy_lifecycle(lifecycle.clone())
    .build()
    .unwrap();
    attach_journal(
        &mut agent,
        &store,
        &caller,
        &canonical,
        &session.id,
        &branch.id,
    );

    let mut graph = base_definition();
    graph.limits.max_tool_calls = 1;
    let increment_ref = ComponentRef {
        role: ComponentRole::Tool,
        owner: "trusted-host".into(),
        id: INCREMENT.into(),
        revision: "counter-v1".into(),
        contract_version: 1,
    };
    let state_ref = ComponentRef {
        role: ComponentRole::State,
        id: "counter".into(),
        ..graph.toolset.clone()
    };
    let local_ref = ComponentRef {
        id: "local-counter".into(),
        ..state_ref.clone()
    };
    let first_agent_ref = ComponentRef {
        id: "first-agent-counter".into(),
        ..state_ref.clone()
    };
    graph
        .components
        .iter_mut()
        .find(|b| b.component == graph.toolset)
        .unwrap()
        .dependencies
        .extend([
            increment_ref.clone(),
            state_ref.clone(),
            local_ref.clone(),
            first_agent_ref.clone(),
        ]);
    let unselected = ComponentRef {
        id: "other-counter".into(),
        ..state_ref.clone()
    };
    graph.components.extend(
        [
            &increment_ref,
            &state_ref,
            &local_ref,
            &first_agent_ref,
            &unselected,
        ]
        .map(|reference| ComponentBinding {
            component: reference.clone(),
            dependencies: vec![],
        }),
    );
    let contract = StateContract {
        owner: state_ref.owner.clone(),
        namespace: "counters".into(),
        key: "total".into(),
        scope: StateScope::SharedService("metrics".into()),
        schema_version: 1,
        semantic_contract: "count-v1".into(),
    };
    let authority = agent.tool_binding_authority();
    let selected = Arc::new(authority.select_tools(&[INCREMENT]).unwrap());
    let route = agent
        .provider_accounts()
        .select(&caller, "fixture", "model")
        .unwrap();
    let local_contract = StateContract {
        key: "local-total".into(),
        scope: StateScope::Agent,
        ..contract.clone()
    };
    let local = Arc::new(agent.allocate_state(0_u64).unwrap());
    let next_toolset = ComponentRef {
        revision: "native-v2".into(),
        ..graph.toolset.clone()
    };
    let freeze = |graph: &HarnessDefinition, publisher, private| {
        let registry = ExtensionRegistry::new();
        let (context, strategy, state, other, local_key, first_key) = registry
            .register(&state_ref.owner, None, |r| {
                let (context, strategy) = register_programs(
                    r,
                    "native-v1",
                    "context-v1",
                    SERIAL_STRATEGY,
                    Arc::new(authority.select_tools(&[])?),
                    Default::default(),
                )?;
                let mut register = |state: &ComponentRef, owner| {
                    r.state(&state.id, &state.revision, 1, contract.clone(), owner)
                };
                let state = register(&state_ref, publisher)?;
                let other = register(&unselected, Arc::new(publication::channel(0).0))?;
                let local_key = r.state(
                    &local_ref.id,
                    &local_ref.revision,
                    1,
                    local_contract.clone(),
                    private,
                )?;
                let first_key = r.state(
                    &first_agent_ref.id,
                    &first_agent_ref.revision,
                    1,
                    local_contract.clone(),
                    local.clone(),
                )?;
                Ok((context, strategy, state, other, local_key, first_key))
            })
            .unwrap();
        let mut inventory = graph.components.clone();
        let dependencies = inventory
            .iter()
            .find(|b| b.component == graph.toolset)
            .unwrap()
            .dependencies
            .clone();
        inventory.push(ComponentBinding {
            component: next_toolset.clone(),
            dependencies,
        });
        FrozenComponents::from_resolved(inventory, &registry.snapshot().unwrap(), |r| {
            r.context(&graph.context, &context)?;
            r.loop_strategy(&graph.strategy, &strategy)?;
            r.toolset(&graph.toolset, &selected)?;
            r.toolset(&next_toolset, &selected)?;
            r.route(&graph.route, &route)?;
            r.state(&state_ref, &state, &contract)?;
            r.state(&unselected, &other, &contract)?;
            r.state(&local_ref, &local_key, &local_contract)?;
            r.state(&first_agent_ref, &first_key, &local_contract)?;
            Ok(())
        })
    };
    let publisher = Arc::new(publication::channel(40_u64).0);
    let mut relabeled = graph.clone();
    relabeled
        .repin_component(&increment_ref, "counter-v2")
        .unwrap();
    assert!(
        freeze(&relabeled, publisher.clone(), local.clone()).is_err(),
        "a new label must not select the old Tool"
    );
    let installed = freeze(&graph, publisher.clone(), local.clone()).unwrap();
    let prepared = installed.prepare(graph.clone()).unwrap().prepared.unwrap();
    let receipt = harnesses
        .prepare(&context, "counter", graph.clone())
        .unwrap();
    let binding = harnesses
        .bind_native(
            &context,
            &canonical,
            receipt.revision.as_str(),
            &prepared,
            &mut agent,
        )
        .unwrap();

    let enroll = |prepared: &aw_host::PreparedHarness<()>, agent: &Agent, state: &ComponentRef| {
        let writer = prepared.bind_state_writer(agent, &caller, INCREMENT, state)?;
        *tool.0.lock().unwrap() = Some(Arc::new(writer));
        aw_agent_core::Result::Ok(())
    };
    assert!(
        enroll(&prepared, &agent, &state_ref).is_err(),
        "a pinned Write is not a grant"
    );
    agent
        .permit_registered_host_tool(caller.clone(), INCREMENT)
        .unwrap();
    // Registering a service in the graph does not select it for this Toolset.
    assert!(enroll(&prepared, &agent, &unselected).is_err());
    // Same declaration, Tool grant and Route; the other publisher is not installed.
    let foreign_state = Arc::new(publication::channel(40_u64).0);
    let foreign = freeze(&graph, foreign_state.clone(), local.clone()).unwrap();
    let other = foreign.prepare(graph.clone()).unwrap().prepared.unwrap();
    assert_eq!(other.digest(), prepared.digest());
    assert!(matches!(
        enroll(&other, &agent, &state_ref),
        Err(aw_agent_core::Error::Denied(_))
    ));
    let mut next_graph = graph.clone();
    next_graph.instructions = vec!["Keep counting.".into()];
    let next = installed
        .prepare(next_graph.clone())
        .unwrap()
        .prepared
        .unwrap();
    let next_receipt = harnesses
        .prepare(&context, "counter-next", next_graph)
        .unwrap();
    let request = ActivateHarnessRequest {
        agent_ref: AgentRef::new(&canonical).unwrap(),
        revision: next_receipt.revision,
        expected_binding: binding.binding_revision.into(),
        boundary: HarnessActivationBoundary::NextTurn,
    };
    let key = "activate-counter-next";
    let aw_store::HarnessActivationStart::Prepared(change) = store
        .host_harness_activate_prepare(&caller, &canonical, key, &request)
        .unwrap()
    else {
        panic!("expected fresh activation")
    };
    let mut change = Some(change);
    enroll(&prepared, &agent, &state_ref).unwrap();
    let first = agent
        .prompt("increment", std::future::pending(), |event| {
            if matches!(event, aw_agent_core::AgentEvent::Started { .. }) {
                let result = change.take().unwrap().commit().map(|_| ());
                assert!(
                    matches!(
                        result,
                        Err(aw_agent_core::Error::Conflict(
                            "declared State requires admitted harness work to settle"
                        ))
                    ),
                    "{result:?}"
                );
            }
            Ok(())
        })
        .await
        .unwrap();
    assert!(change.is_none());
    assert_eq!(first.answer, "published 1", "{:?}", first.error);
    let before = publisher.current().unwrap();
    assert_eq!((before.generation, before.value), (1, 41));

    let activated = harnesses
        .activate_installed(&context, key, &request, &mut agent)
        .unwrap();
    let stale = increment(&mut agent).await;
    assert_eq!(stale.outcome, Outcome::Failed);
    assert!(stale.needs_reconciliation);
    assert!(Arc::ptr_eq(&before, &publisher.current().unwrap()));
    agent
        .acknowledge_reconciliation("Inspected the shared counter; publication unchanged.")
        .await
        .unwrap();

    enroll(&next, &agent, &state_ref).unwrap();
    let fresh = increment(&mut agent).await;
    assert_eq!(fresh.answer, "published 2", "{:?}", fresh.error);
    let after = publisher.current().unwrap();
    assert_eq!((after.generation, after.value), (2, 42));
    let history = store
        .read_agent_branch_view(&caller, &session.id, &branch.id)
        .unwrap()
        .history;
    let statuses: Vec<_> = history
        .turns
        .iter()
        .map(|turn| {
            let [record] = turn.tool_records.as_slice() else {
                panic!("expected one journaled Write")
            };
            assert_eq!(record.call.name, INCREMENT);
            record.status.clone()
        })
        .collect();
    assert_eq!(
        statuses,
        [
            ToolStatus::Succeeded,
            ToolStatus::Interrupted,
            ToolStatus::Succeeded
        ]
    );

    // Equal pins but a different allocation. Do not commit a Toolset whose
    // writer cannot be enrolled against the retained State owner.
    let mut successor = next.definition().clone();
    successor
        .repin_component(&graph.toolset, &next_toolset.revision)
        .unwrap();
    let changed = installed
        .prepare(successor.clone())
        .unwrap()
        .prepared
        .unwrap();
    let wrong = foreign
        .prepare(successor.clone())
        .unwrap()
        .prepared
        .unwrap();
    assert_eq!(wrong.digest(), changed.digest());
    let request = ActivateHarnessRequest {
        revision: harnesses
            .prepare(&context, "new-toolset", successor)
            .unwrap()
            .revision,
        expected_binding: activated.binding.binding_revision,
        ..request
    };
    let pin = agent.harness_execution_pin().unwrap().clone();
    let key = "replace-toolset";
    let result = harnesses.activate_native(&context, key, &request, &wrong, &mut agent);
    assert!(
        matches!(
            result,
            Err(aw_agent_core::Error::Conflict(
                "State-bearing replacement requires the installed native base"
            ))
        ),
        "{result:?}"
    );
    assert_eq!(agent.harness_execution_pin().unwrap(), &pin);
    assert_eq!(
        harnesses
            .binding(&context, &canonical)
            .unwrap()
            .unwrap()
            .binding_revision,
        pin.binding_revision
    );
    // Recover a separately committed desired selection on the warm receiver.
    let aw_store::HarnessActivationStart::Prepared(change) = store
        .host_harness_activate_prepare(&caller, &canonical, key, &request)
        .unwrap()
    else {
        panic!("refused preparation must not consume the key")
    };
    change.commit().unwrap();
    let desired = harnesses.binding(&context, &canonical).unwrap().unwrap();
    assert_eq!(desired.revision, request.revision.as_str());
    assert!(matches!(
        harnesses.restore_with_preparation(&context, &desired, Some(&wrong.into()), &mut agent),
        Err(aw_agent_core::Error::Conflict(
            "State-bearing replacement requires the installed native base"
        ))
    ));
    assert_eq!(agent.harness_execution_pin(), Some(&pin));
    harnesses
        .restore_with_preparation(
            &context,
            &desired,
            Some(&changed.clone().into()),
            &mut agent,
        )
        .unwrap();
    enroll(&changed, &agent, &state_ref).unwrap();
    assert_eq!(increment(&mut agent).await.answer, "published 3");
    assert_eq!(foreign_state.current().unwrap().generation, 0);

    // A fresh Agent can reuse the Tool registration, Route and graph, not the
    // first Agent's private value. Enrollment is explicit in each installation.
    enroll(&changed, &agent, &local_ref).unwrap();
    assert_eq!(increment(&mut agent).await.answer, "published 1");
    let mut second = harness_session();
    let second_service = Service::from_store(second.store.clone());
    let facet = second_service.harnesses();
    let second_ctx =
        CallContext::from_trusted_host(&second.caller, &second.canonical, &second.project).unwrap();
    let receipt = facet
        .prepare(&second_ctx, "counter", graph.clone())
        .unwrap();
    let load = |store: &SessionStore| {
        let mut peer = agent.fresh_execution_identity().unwrap();
        attach_journal(
            &mut peer,
            store,
            &second.caller,
            &second.canonical,
            &second.session.id,
            &second.branch.id,
        );
        peer
    };
    let prepare_peer = |peer: &Agent| {
        let state = Arc::new(peer.allocate_state(100_u64).unwrap());
        let prepared = freeze(&graph, publisher.clone(), state.clone())
            .unwrap()
            .prepare(graph.clone())
            .unwrap()
            .prepared
            .unwrap();
        (state, prepared)
    };
    // Restore after host preflight, while native Strategy validation is running.
    // A stale receiver must not publish an initial binding in the restored Store.
    let backup = second.temp.0.join("before-adoption.sqlite3");
    second.store.backup(&backup).unwrap();
    let mut stale = load(&second.store);
    let (_, stale_prepared) = prepare_peer(&stale);
    *lifecycle.restore.lock().unwrap() = Some((second.store.clone(), backup));
    let result = facet.bind_native(
        &second_ctx,
        &second.canonical,
        receipt.revision.as_str(),
        &stale_prepared,
        &mut stale,
    );
    assert!(
        matches!(
            result,
            Err(aw_agent_core::Error::Conflict(
                "journal belongs to another Store incarnation"
            ))
        ),
        "{result:?}"
    );
    assert!(stale.harness_execution_pin().is_none());
    assert_eq!(facet.binding(&second_ctx, &second.canonical).unwrap(), None);
    drop(stale);
    drop(second_service);
    drop(second.store);
    // Reopen also rebuilds the original Event projection for the restored StoreScope.
    second.store = SessionStore::open(&second.temp.0).unwrap();
    let second_service = Service::from_store(second.store.clone());
    let facet = second_service.harnesses();
    let mut peer = load(&second.store);
    let (peer_state, peer_prepared) = prepare_peer(&peer);
    assert_eq!(peer_prepared.digest(), prepared.digest());
    let installed = facet
        .bind_native(
            &second_ctx,
            &second.canonical,
            receipt.revision.as_str(),
            &peer_prepared,
            &mut peer,
        )
        .unwrap();
    assert!(matches!(
        enroll(&peer_prepared, &peer, &first_agent_ref),
        Err(aw_agent_core::Error::Denied(
            "State belongs to a different Agent or journal"
        ))
    ));
    enroll(&peer_prepared, &peer, &local_ref).unwrap();
    assert_eq!(increment(&mut peer).await.answer, "published 1");
    assert_eq!(peer_state.current().unwrap().value, 101);
    assert_eq!(local.current().unwrap().value, 1);
    assert_eq!(publisher.current().unwrap().value, 43);

    let epoch = second
        .store
        .workspace_writer(&second.caller, None, &second.session.workspace_id)
        .unwrap()
        .writer_epoch;
    let pending = second
        .store
        .actor_queue_enqueue_minted(
            &second.caller,
            aw_store::ActorQueueRequest {
                request_id: "next-increment".into(),
                session_id: second.session.id.clone(),
                branch_id: second.branch.id.clone(),
                recipient_site: "local".into(),
                sender: "r9g2a1g1".into(),
                message_id: 0,
                writer_epoch: epoch,
                target: aw_store::QueueTarget::Auto,
                priority: 0,
            },
            "increment",
        )
        .unwrap();
    // Same live Store object, durable pin and branch head; restore replaces
    // the owner Process. The pre-restore publisher is not recovered State.
    let backup = second.temp.0.join("before-restore.sqlite3");
    second.store.backup(&backup).unwrap();
    second.store.restore_backup(&backup).unwrap();
    let claim = second
        .store
        .actor_queue_claim_next_for_agent(
            &peer,
            &peer.journal_scope().unwrap().unwrap(),
            "local",
            "r1g1a1g1",
            epoch,
            None,
        )
        .map(|claim| claim.map(|c| c.fact.state));
    assert!(
        matches!(
            claim,
            Err(aw_agent_core::Error::Conflict(
                "journal belongs to another Store incarnation"
            ))
        ),
        "{claim:?}"
    );
    assert!(matches!(
        peer.prompt("increment", std::future::pending(), |_| Ok(()))
            .await,
        Err(aw_agent_core::Error::Conflict(
            "journal belongs to another Store incarnation"
        ))
    ));
    let selected = peer.frozen_provider_selection().unwrap().unwrap();
    let projection = peer.auxiliary_messages(&selected, "side question").await;
    assert!(matches!(
        projection,
        Err(aw_agent_core::Error::Conflict(
            "journal belongs to another Store incarnation"
        ))
    ));
    let (view, journal) = second
        .store
        .activate(&second.caller, &second.session.id, &second.branch.id)
        .unwrap();
    assert!(peer
        .load_history(view.history, Some(Arc::new(journal)))
        .is_err());
    drop(peer);
    drop(second_service);
    drop(second.store);
    let store = SessionStore::open(&second.temp.0).unwrap();
    let mut reopened = load(&store);
    let replacement = Arc::new(reopened.allocate_state(0_u64).unwrap());
    let fresh = freeze(&graph, publisher.clone(), replacement.clone())
        .unwrap()
        .prepare(graph)
        .unwrap()
        .prepared
        .unwrap();
    let service = Service::from_store(store.clone());
    assert!(matches!(
        service.harnesses().bind_native(
            &second_ctx,
            &second.canonical,
            receipt.revision.as_str(),
            &fresh,
            &mut reopened
        ),
        Err(aw_agent_core::Error::Unavailable(_))
    ));
    assert!(reopened.harness_execution_pin().is_none());
    assert_eq!(
        service
            .harnesses()
            .binding(&second_ctx, &second.canonical)
            .unwrap(),
        Some(installed)
    );
    assert!(matches!(
        store.actor_queue_claim_next_for_agent(
            &reopened,
            &reopened.journal_scope().unwrap().unwrap(),
            "local",
            "r1g1a1g1",
            epoch,
            None
        ),
        Err(aw_agent_core::Error::Denied(
            "selected harness requires its exact native preparation"
        ))
    ));
    assert_eq!(
        store
            .actor_queue_fact(
                &second.caller,
                &second.session.id,
                &pending.request.request_id
            )
            .unwrap(),
        pending
    );
    assert_eq!(peer_state.current().unwrap().value, 101);
    assert_eq!(replacement.current().unwrap().value, 0);
}
