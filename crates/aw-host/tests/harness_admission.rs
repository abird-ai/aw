#![cfg(all(feature = "harness", feature = "service", unix))]

use aw_agent_core::{
    provider::{CompletionFuture, DeltaSink, Provider},
    AccountDescriptor, Agent, AgentOptions, CompletionMeta, ContextFuture, ContextInput,
    ContextPrefix, ContextProgram, ContextProgramKey, ContextProjection, Extension,
    ExtensionRegistry, HookContext, HookEvent, HookFlow, HookFuture, HookKey, HookStage,
    InstructionFuture, InstructionHook, InstructionInput, InstructionProgram,
    InstructionProjection, LoopStrategy, LoopStrategyKey, Message, PrincipalId, ProviderAccounts,
    ProviderSelection, Role, Tool, ToolContext, ToolEffect, ToolFuture, ToolOutput,
    ToolParallelism, ToolPolicyLifecycle, ToolSelection, ToolSpec, ToolVisibilityScope, View,
    ViewFailure, ViewHandle,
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
    os::unix::fs::PermissionsExt,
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
        stage == HookStage::Prompt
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
}
impl ToolPolicyLifecycle for SchedulingLifecycle {
    fn validate_parallelism(&self, next: ToolParallelism) -> aw_agent_core::Result<()> {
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
            let context = registration.context(
                "original",
                "native-v1",
                1,
                NativeContextProgram {
                    name: "context-v1",
                    prefix_bytes: 15,
                    tool_scope: context_tools,
                    order: order.clone(),
                },
            )?;
            let strategy = registration.loop_strategy(
                "original",
                "native-v1",
                1,
                LoopStrategy::new(SERIAL_STRATEGY)?,
            )?;
            let view = registration.view(
                "context",
                1,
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

fn definition() -> HarnessDefinition {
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
    let view = context_view_reference();
    let hook = context_hook_reference();
    let mut components = refs
        .iter()
        .map(|component| ComponentBinding {
            component: component.clone(),
            dependencies: if component.role == ComponentRole::Context {
                vec![view.clone()]
            } else {
                vec![]
            },
        })
        .collect::<Vec<_>>();
    components.push(ComponentBinding {
        component: view,
        dependencies: vec![],
    });
    components.push(ComponentBinding {
        component: hook.clone(),
        dependencies: vec![],
    });
    let audit = audit_hook_reference();
    components.push(ComponentBinding {
        component: audit.clone(),
        dependencies: vec![],
    });
    HarnessDefinition {
        definition_schema: 2,
        hooks: Some(vec![hook, audit]),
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
        components,
    }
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
    let (view, journal) = store.activate(caller, session, branch).unwrap();
    agent
        .load_history(view.history, Some(Arc::new(journal)))
        .unwrap();
    agent
        .bind_execution_owner(store.agent_execution_binding(caller, canonical).unwrap())
        .unwrap();
    agent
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

#[tokio::test]
async fn frozen_native_activation_drives_original_turns_and_recovers_exact_provenance() {
    let temp = Temp(std::env::temp_dir().join(format!(
        "aw-native-harness-{}-{}", std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
    )));
    std::fs::create_dir(&temp.0).unwrap();
    std::fs::set_permissions(&temp.0, std::fs::Permissions::from_mode(0o700)).unwrap();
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
            let context = registration.context(
                "original",
                "native-v2",
                1,
                NativeContextProgram {
                    name: "context-v2",
                    prefix_bytes: 15,
                    tool_scope: selected_tools.clone(),
                    order: order.clone(),
                },
            )?;
            let strategy = registration.loop_strategy(
                "original",
                "native-v2",
                1,
                LoopStrategy::new(PARALLEL_STRATEGY)?,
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
    let mut changed_graph = replacement.clone();
    let old_context = changed_graph.context.clone();
    let new_context = ComponentRef {
        revision: "native-v2".into(),
        ..old_context.clone()
    };
    changed_graph.context = new_context.clone();
    let old_strategy = changed_graph.strategy.clone();
    let new_strategy = ComponentRef {
        revision: "native-v2".into(),
        ..old_strategy.clone()
    };
    changed_graph.strategy = new_strategy.clone();
    let old_toolset = changed_graph.toolset.clone();
    let new_toolset = ComponentRef {
        revision: "native-v2".into(),
        ..old_toolset.clone()
    };
    changed_graph.toolset = new_toolset.clone();
    let old_route = changed_graph.route.clone();
    let new_route = ComponentRef {
        revision: "native-v2".into(),
        ..old_route.clone()
    };
    changed_graph.route = new_route.clone();
    let old_hook = context_hook_reference();
    let mut new_hook = old_hook.clone();
    new_hook.revision = "hook-v2".into();
    for binding in &mut changed_graph.components {
        if binding.component == old_context {
            binding.component = new_context.clone();
        }
        if binding.component == old_hook {
            binding.component = new_hook.clone();
        }
        if binding.component == old_strategy {
            binding.component = new_strategy.clone();
        }
        if binding.component == old_toolset {
            binding.component = new_toolset.clone();
        }
        if binding.component == old_route {
            binding.component = new_route.clone();
        }
        for dependency in &mut binding.dependencies {
            if *dependency == old_hook {
                *dependency = new_hook.clone();
            }
        }
    }
    changed_graph.hooks = Some(vec![audit_hook_reference(), new_hook.clone()]);
    let changed_snapshot = registry.snapshot().unwrap();
    let resolve = |graph: &HarnessDefinition, strategy| {
        FrozenComponents::from_resolved(graph.components.clone(), &changed_snapshot, |resolver| {
            drop(resolver.context(&new_context, &next_context)?);
            drop(resolver.loop_strategy(&graph.strategy, strategy)?);
            drop(resolver.toolset(&new_toolset, &empty_tools)?);
            drop(resolver.route(&new_route, &next_route)?);
            drop(resolver.view(&context_view_reference(), &prepared.components().view_key)?);
            if !graph.hooks.as_ref().unwrap().is_empty() {
                drop(resolver.hook(&audit_hook_reference(), &prepared.components().audit_key)?);
                drop(resolver.hook(&new_hook, &next_hook)?);
            }
            Ok(())
        })
        .unwrap()
    };
    let changed_installed = resolve(&changed_graph, &next_strategy);
    // Keep the R2 Context while switching back to serial scheduling and no managed Hooks.
    let mut empty_definition = changed_graph.clone();
    empty_definition.hooks = Some(vec![]);
    empty_definition
        .components
        .retain(|binding| binding.component.role != ComponentRole::Hook);
    empty_definition.strategy = old_strategy.clone();
    empty_definition
        .components
        .iter_mut()
        .find(|binding| binding.component == new_strategy)
        .unwrap()
        .component = old_strategy.clone();
    let empty_prepared = resolve(&empty_definition, &prepared.components().strategy_key)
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
    for (unchanged_context, unchanged_strategy, unchanged_toolset, unchanged_route, kind) in [
        (true, false, false, false, "base"),
        (false, false, false, false, "hook"),
        (false, true, false, false, "strategy"),
        (false, false, true, false, "toolset"),
        (false, false, false, true, "route"),
    ] {
        let mut incompatible = changed_prepared.definition().clone();
        let dependency_owner = if unchanged_context {
            incompatible.context = old_context.clone();
            incompatible
                .components
                .iter_mut()
                .find(|binding| binding.component == new_context)
                .unwrap()
                .component = old_context.clone();
            old_context.clone()
        } else if unchanged_strategy {
            incompatible.strategy = old_strategy.clone();
            incompatible
                .components
                .iter_mut()
                .find(|binding| binding.component == new_strategy)
                .unwrap()
                .component = old_strategy.clone();
            old_strategy.clone()
        } else if unchanged_toolset {
            incompatible.toolset = old_toolset.clone();
            incompatible
                .components
                .iter_mut()
                .find(|binding| binding.component == new_toolset)
                .unwrap()
                .component = old_toolset.clone();
            old_toolset.clone()
        } else if unchanged_route {
            incompatible.route = old_route.clone();
            incompatible
                .components
                .iter_mut()
                .find(|binding| binding.component == new_route)
                .unwrap()
                .component = old_route.clone();
            old_route.clone()
        } else {
            audit_hook_reference()
        };
        incompatible
            .components
            .iter_mut()
            .find(|binding| binding.component == dependency_owner)
            .unwrap()
            .dependencies
            .push(new_hook.clone());
        let bad_native = FrozenComponents::from_snapshot(
            incompatible.components.clone(),
            changed_snapshot.clone(),
            |resolver| {
                let key = if unchanged_context {
                    &prepared.components().context_key
                } else {
                    &next_context
                };
                drop(resolver.context(&incompatible.context, key)?);
                let strategy_key = if unchanged_strategy {
                    &prepared.components().strategy_key
                } else {
                    &next_strategy
                };
                drop(resolver.loop_strategy(&incompatible.strategy, strategy_key)?);
                let tools = if unchanged_toolset {
                    &prepared.components().toolset
                } else {
                    &empty_tools
                };
                drop(resolver.toolset(&incompatible.toolset, tools)?);
                let route = if unchanged_route {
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
