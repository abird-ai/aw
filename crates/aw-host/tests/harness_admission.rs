#![cfg(all(feature = "harness", feature = "service", unix))]

use aw_agent_core::{
    provider::{CompletionFuture, DeltaSink, Provider},
    Agent, AgentOptions, CompletionMeta, Extension, ExtensionRegistry, HookContext, HookEvent,
    HookFlow, HookFuture, HookStage, Message, PrincipalId, Role, View, ViewFailure,
};
use aw_control::{
    ActivateHarnessRequest, AgentRef, ComponentBinding, ComponentRef, ComponentRole, DecimalU64,
    HarnessActivationBoundary, HarnessDefinition, HarnessLimits,
};
use aw_host::{CallContext, FrozenComponents, Service};
use aw_store::{SessionBinding, SessionStore};
use aw_store_api::SessionBackend as _;
use std::{
    collections::BTreeMap,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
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
}
impl Provider for RecordingProvider {
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        _: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            self.prompts.lock().unwrap().push(messages.to_vec());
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

struct NativePromptHook {
    prefix: &'static str,
    calls: Arc<AtomicUsize>,
}
impl Extension for NativePromptHook {
    fn name(&self) -> &str {
        "fixture.native.context-prefix"
    }

    fn wants_stage(&self, stage: HookStage) -> bool {
        stage == HookStage::Prompt
    }

    fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            match event {
                HookEvent::Prompt {
                    input,
                    mut messages,
                } => {
                    self.calls.fetch_add(1, Ordering::Relaxed);
                    messages.insert(0, Message::text(999, Role::System, self.prefix));
                    Ok(HookFlow::Next(Some(HookEvent::Prompt { input, messages })))
                }
                other => Ok(HookFlow::Next(Some(other))),
            }
        })
    }
}

struct NativeComponents {
    _provider: Arc<RecordingProvider>,
    hook: Arc<NativePromptHook>,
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

fn frozen_components(
    definition: &HarnessDefinition,
    provider: Arc<RecordingProvider>,
    retired: Arc<AtomicUsize>,
    view_retired: Arc<AtomicUsize>,
    hook_calls: Arc<AtomicUsize>,
) -> (FrozenComponents<NativeComponents>, ExtensionRegistry) {
    let registry = ExtensionRegistry::new();
    let (view, hook) = registry
        .register("fixture.native", Some(0), |registration| {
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
                NativePromptHook {
                    prefix: ORIGINAL_PREFIX,
                    calls: hook_calls,
                },
            )?;
            Ok((view, hook))
        })
        .unwrap();
    let installed = FrozenComponents::from_snapshot(
        definition.components.clone(),
        registry.snapshot().unwrap(),
        |resolver| {
            // Resolve exact native membership, then release the returned Arc.
            // Registry/snapshot custody carries the View, with no extra Arc in T.
            drop(resolver.view(&context_view_reference(), &view)?);
            Ok(NativeComponents {
                _provider: provider,
                hook: resolver.hook(&context_hook_reference(), &hook)?,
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
                vec![view.clone(), hook.clone()]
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
        component: hook,
        dependencies: vec![],
    });
    HarnessDefinition {
        definition_schema: 1,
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

fn load_agent(
    store: &SessionStore,
    caller: &PrincipalId,
    canonical: &str,
    session: &str,
    branch: &str,
    provider: Arc<RecordingProvider>,
    hook: Option<Arc<NativePromptHook>>,
) -> Agent {
    let mut options = AgentOptions::new("fixture", "model");
    options.system_prompt = "legacy instructions".into();
    let mut builder = Agent::builder(provider, options);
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
    let definition = definition();
    let (installed, registry) = frozen_components(
        &definition,
        provider.clone(),
        retired.clone(),
        view_retired.clone(),
        hook_calls.clone(),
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
    let mut agent = load_agent(
        &store,
        &caller,
        &canonical,
        &session.id,
        &branch.id,
        provider.clone(),
        Some(prepared.components().hook.clone()),
    );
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
    assert_eq!(binding.revision, receipt.revision.as_str());
    assert_eq!(binding.digest, receipt.digest);
    assert_eq!(
        agent.options().system_prompt,
        definition.instructions.join("\n\n")
    );
    assert_eq!(agent.options().max_output_bytes, 128);
    let selected = agent.frozen_provider_selection().unwrap().unwrap();
    assert_eq!(selected.identity(), &original_identity);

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
        replacement_provider.clone(),
        replacement_retired.clone(),
        replacement_view_retired.clone(),
        replacement_hook_calls.clone(),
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
        .all(|message| message.content != ORIGINAL_PREFIX));
    assert_eq!(hook_calls.load(Ordering::Relaxed), 1);
    let prompts = provider.prompts.lock().unwrap();
    assert_eq!(prompts[0][0].content, ORIGINAL_PREFIX);
    assert_eq!(prompts[0][0].role, Role::System);
    assert!(prompts[0][1].content.contains("Be concise."));
    assert!(prompts[0][1]
        .content
        .contains("Preserve exact source identity."));
    assert!(!prompts[0][1].content.contains("legacy instructions"));
    assert_eq!(prompts[0].last().unwrap().content, "first exact turn");
    drop(prompts);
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
    let next_hook = registry
        .register("fixture.native", Some(1), |registration| {
            registration.hook(
                "context-prefix",
                "hook-v2",
                1,
                NativePromptHook {
                    prefix: NEXT_PREFIX,
                    calls: next_hook_calls.clone(),
                },
            )
        })
        .unwrap();
    assert_eq!(next_hook.descriptor().implementation_revision, "hook-v2");
    assert_eq!(registry.hooks().list().unwrap().len(), 2);
    assert_eq!(
        registry
            .snapshot()
            .unwrap()
            .hook(&next_hook)
            .unwrap()
            .prefix,
        NEXT_PREFIX
    );
    drop(registry);

    let activation = ActivateHarnessRequest {
        agent_ref: AgentRef::new(canonical.clone()).unwrap(),
        revision: replacement_receipt.revision.clone(),
        expected_binding: DecimalU64::new(1),
        boundary: HarnessActivationBoundary::NextTurn,
    };
    let activated = service
        .harnesses()
        .activate_native(
            &context,
            "native-activation",
            &activation,
            &replacement_prepared,
            &mut agent,
        )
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
    assert_eq!(hook_calls.load(Ordering::Relaxed), 2);
    assert_eq!(replacement_hook_calls.load(Ordering::Relaxed), 0);
    assert_eq!(next_hook_calls.load(Ordering::Relaxed), 0);
    assert_eq!(provider.prompts.lock().unwrap().len(), 2);
    {
        let prompts = provider.prompts.lock().unwrap();
        assert_eq!(prompts[1][0].content, ORIGINAL_PREFIX);
        assert!(prompts[1][1].content.contains("Different instructions."));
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

    // The portable candidate cannot replace an executable hook chain. Even a
    // registered R2 requires a separate supported native installation boundary.
    let mut changed_graph = replacement.clone();
    let old_hook = context_hook_reference();
    let mut new_hook = old_hook.clone();
    new_hook.revision = "hook-v2".into();
    for binding in &mut changed_graph.components {
        if binding.component == old_hook {
            binding.component = new_hook.clone();
        }
        for dependency in &mut binding.dependencies {
            if *dependency == old_hook {
                *dependency = new_hook.clone();
            }
        }
    }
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

    let rollback = ActivateHarnessRequest {
        agent_ref: activation.agent_ref.clone(),
        revision: receipt.revision.clone(),
        expected_binding: DecimalU64::new(2),
        boundary: HarnessActivationBoundary::NextTurn,
    };
    let rolled_back = service
        .harnesses()
        .activate_installed(&context, "native-rollback", &rollback, &mut agent)
        .unwrap();
    assert_eq!(rolled_back.binding.binding_revision.get(), 3);
    let binding3 = service
        .harnesses()
        .binding(&context, &canonical)
        .unwrap()
        .unwrap();
    assert_eq!(binding3.revision, binding.revision);
    assert_eq!(binding3.binding_revision, 3);
    assert_eq!(
        agent.options().system_prompt,
        definition.instructions.join("\n\n")
    );
    assert_eq!(agent.options().max_output_bytes, 128);
    let replay = service
        .harnesses()
        .activate_installed(&context, "native-activation", &activation, &mut agent)
        .unwrap();
    assert_eq!(replay, activated);
    assert_eq!(agent.harness_execution_pin().unwrap().binding_revision, 3);
    assert_eq!(
        agent.options().system_prompt,
        definition.instructions.join("\n\n")
    );
    assert_eq!(
        service.harnesses().binding(&context, &canonical).unwrap(),
        Some(binding3.clone())
    );
    drop(replacement_prepared);
    drop(replacement_installed);
    assert_eq!(replacement_retired.load(Ordering::Relaxed), 1);
    assert_eq!(replacement_view_retired.load(Ordering::Relaxed), 1);
    drop(prepared);
    drop(installed);
    assert_eq!(retired.load(Ordering::Relaxed), 0);
    assert_eq!(view_retired.load(Ordering::Relaxed), 0);
    drop(agent);
    assert_eq!(retired.load(Ordering::Relaxed), 1);
    assert_eq!(view_retired.load(Ordering::Relaxed), 1);
    drop(service);
    drop(store);

    // Reopen restores only metadata. A legacy Agent cannot execute under its label.
    let store = SessionStore::open(&temp.0).unwrap();
    let service = Service::from_store(store.clone());
    let mut missing = load_agent(
        &store,
        &caller,
        &canonical,
        &session.id,
        &branch.id,
        provider.clone(),
        None,
    );
    assert!(missing
        .prompt("must not run", std::future::pending(), |_| Ok(()))
        .await
        .is_err());
    assert_eq!(provider.prompts.lock().unwrap().len(), 2);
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
    let (installed, restored_registry) = frozen_components(
        &definition,
        provider.clone(),
        retired.clone(),
        view_retired.clone(),
        restored_hook_calls.clone(),
    );
    drop(restored_registry);
    let prepared = installed.prepare(definition).unwrap().prepared.unwrap();
    missing
        .register_host_extension(prepared.components().hook.clone())
        .unwrap();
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
    assert_eq!(missing.harness_execution_pin().unwrap().binding_revision, 3);
    let third = missing
        .prompt("third exact turn", std::future::pending(), |_| Ok(()))
        .await
        .unwrap();
    assert_eq!(third.id, 3);
    assert_eq!(
        service
            .harnesses()
            .for_turn(&context, &format!("{canonical}/t:3"))
            .unwrap(),
        Some(binding3)
    );
    assert_eq!(provider.prompts.lock().unwrap().len(), 3);
    assert_eq!(
        provider.prompts.lock().unwrap()[2][0].content,
        ORIGINAL_PREFIX
    );
    assert!(provider.prompts.lock().unwrap()[2][1]
        .content
        .contains("Be concise."));
    assert_eq!(third.prompt, "third exact turn");
    assert_eq!(restored_hook_calls.load(Ordering::Relaxed), 1);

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
    assert_eq!(restored_hook_calls.load(Ordering::Relaxed), 1);
    assert_eq!(provider.prompts.lock().unwrap().len(), 3);
    drop(prepared);
    drop(installed);
    assert_eq!(view_retired.load(Ordering::Relaxed), 1);
    drop(missing);
    assert_eq!(retired.load(Ordering::Relaxed), 2);
    assert_eq!(view_retired.load(Ordering::Relaxed), 2);
}
