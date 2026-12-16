use super::*;
use aw_agent_core::{
    provider::{CompletionFuture, DeltaSink, Provider},
    AccountDescriptor, CompletionMeta, ContextFuture, ContextInput, ContextProgram,
    ContextProjection, ExtensionRegistry, Hook, HookContext, HookEvent, HookFlow, HookFuture,
    HookStage, Message, Role, Usage,
};
use aw_agent_kernel::hook_contract::Continuation;
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, ClientConfig, Implementation, ProtocolVersion,
    },
    ClientLifecycleMode, ClientServiceExt,
};
use std::{sync::atomic::AtomicUsize, time::Duration};

struct NativeContextProgram {
    name: &'static str,
    order: Arc<Mutex<Vec<&'static str>>>,
}
impl ContextProgram for NativeContextProgram {
    fn project<'a>(&'a self, input: ContextInput<'a>) -> ContextFuture<'a> {
        Box::pin(async move {
            self.order.lock().unwrap().push(self.name);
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

struct NativePromptHook {
    name: &'static str,
    prefix: &'static str,
    order: Arc<Mutex<Vec<&'static str>>>,
    defer: Option<(
        AtomicBool,
        tokio::sync::mpsc::UnboundedSender<(Continuation, HookEvent)>,
    )>,
}

impl Hook for NativePromptHook {
    fn name(&self) -> &str {
        self.name
    }

    fn wants_stage(&self, stage: HookStage) -> bool {
        stage == HookStage::Context
    }

    fn on_hook<'a>(&'a self, ctx: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            match event {
                HookEvent::Prompt {
                    input,
                    mut messages,
                } => {
                    self.order.lock().unwrap().push(self.name);
                    if !self.prefix.is_empty() {
                        messages.insert(0, Message::text(999, Role::System, self.prefix));
                    }
                    let event = HookEvent::Prompt { input, messages };
                    if let Some((once, sender)) = &self.defer {
                        if once.swap(false, Ordering::SeqCst) {
                            let token = ctx.continuation.ok_or(Error::Denied(
                                "native Prompt requires its original Runtime continuation",
                            ))?;
                            sender
                                .send((token, event))
                                .map_err(|_| Error::Conflict("deferred Prompt receiver closed"))?;
                            return Ok(HookFlow::Defer(token));
                        }
                    }
                    Ok(HookFlow::Next(Some(event)))
                }
                other => Ok(HookFlow::Next(Some(other))),
            }
        })
    }
}

#[cfg(all(unix, feature = "client"))]
struct AttachedDriver(Arc<aw_host::Control<agent_jobs::Router>>);

#[cfg(all(unix, feature = "client"))]
impl crate::headless::Driver for AttachedDriver {
    fn prompt(
        &mut self,
        _: String,
        _: CancellationToken,
        _: &mut (dyn FnMut(&aw_agent_core::AgentEvent) -> Result<()> + Send),
    ) -> Result<aw_agent_core::Turn> {
        Err(Error::Denied("fixture exposes original typed control only"))
    }

    fn state(&self) -> crate::headless::State {
        crate::headless::State {
            profile: "fixture".into(),
            model: None,
            session: None,
            next_turn: 1,
            turn_count: 0,
            needs_reconciliation: false,
            tool_names: vec![],
        }
    }

    fn turns(&self) -> &[aw_agent_core::Turn] {
        &[]
    }

    fn control_port(&self) -> Option<Arc<dyn crate::headless::ControlPort>> {
        Some(self.0.clone())
    }
}

struct GatedProvider {
    calls: Arc<AtomicUsize>,
    entered: Arc<tokio::sync::Notify>,
    release: Arc<tokio::sync::Notify>,
    prompts: Arc<Mutex<Vec<Vec<Message>>>>,
    models: Arc<Mutex<Vec<String>>>,
}

impl Provider for GatedProvider {
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            self.prompts.lock().unwrap().push(messages.to_vec());
            self.models.lock().unwrap().push(model.to_owned());
            let call = self.calls.fetch_add(1, Ordering::SeqCst);
            if matches!(call, 0 | 3) {
                self.entered.notify_one();
                self.release.notified().await;
            }
            sink("root task complete")?;
            Ok(CompletionMeta {
                finish_reason: "stop".into(),
                usage: Usage {
                    input_tokens: Some(3),
                    output_tokens: Some(2),
                },
            })
        })
    }
}

// Keep the real lifecycle future entered after its durable work finishes,
// allowing transport loss to race response delivery deterministically.
struct HeldClose {
    inner: HostAgentClose,
    closed: Arc<tokio::sync::Notify>,
    release: Arc<tokio::sync::Notify>,
}

impl aw_host::service::AgentCloseRuntime for HeldClose {
    fn caller(&self) -> &PrincipalId {
        aw_host::service::AgentCloseRuntime::caller(&self.inner)
    }

    fn current_agent_ref(&self) -> &str {
        self.inner.root_ref()
    }

    async fn close_current(&self, expected_rev: Option<u64>) -> Result<AgentSnapshot> {
        let snapshot =
            aw_host::service::AgentCloseRuntime::close_current(&self.inner, expected_rev).await?;
        self.closed.notify_one();
        self.release.notified().await;
        Ok(snapshot)
    }

    fn has_close_controller(&self, reference: &str) -> Result<bool> {
        aw_host::service::AgentCloseRuntime::has_close_controller(&self.inner, reference)
    }

    fn request_close(&self, reference: &str) -> Result<()> {
        aw_host::service::AgentCloseRuntime::request_close(&self.inner, reference)
    }
}

async fn send(
    client: &rmcp::service::RunningService<rmcp::RoleClient, ClientConfig>,
    root: &str,
    key: &str,
    text: &str,
) -> aw_control::InputSubmission {
    let response = client
        .call_tool_once(
            CallToolRequestParams::new("aw_agents_send").with_arguments(
                serde_json::json!({
                    "agent_ref": root,
                    "operation_key": key,
                    "text": text,
                })
                .as_object()
                .unwrap()
                .clone(),
            ),
        )
        .await
        .unwrap();
    let CallToolResponse::Complete(result) = response else {
        panic!("queue submission is a complete receipt");
    };
    assert_eq!(result.is_error, Some(false), "send {key}: {result:?}");
    serde_json::from_value(result.structured_content.unwrap()).unwrap()
}

async fn control_result(
    client: &rmcp::Peer<rmcp::RoleClient>,
    method: &'static str,
    arguments: serde_json::Value,
) -> serde_json::Value {
    let response = client
        .call_tool_once(
            CallToolRequestParams::new(method)
                .with_arguments(arguments.as_object().unwrap().clone()),
        )
        .await
        .unwrap();
    let CallToolResponse::Complete(result) = response else {
        panic!("control observations return complete snapshots");
    };
    assert_eq!(result.is_error, Some(false), "{method}: {result:?}");
    result.structured_content.unwrap()
}

#[tokio::test]
async fn original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work() {
    use aw_control::{
        ActivateHarnessRequest, ComponentBinding, ComponentRef, ComponentRole, DecimalU64,
        HarnessActivationBoundary, JobSnapshot, JobSnapshotValue,
    };
    use aw_host::HarnessResolver;
    let actor = PrincipalId::new("internal:fixture:root-driver").unwrap();
    let directory = crate::test_support::temp_dir("root-driver");
    aw_platform::ensure_private_dir(&directory).unwrap();
    let store = SessionStore::open(&directory).unwrap();
    let (session, branch) = store
        .create(
            &actor,
            "root driver",
            SessionBinding {
                working_directory: directory.clone(),
                tool_root: directory.clone(),
                system_prompt: "system".into(),
                profile_hint: "fixture".into(),
                model_hint: "model".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )
        .unwrap();
    let binding = store
        .agent_binding(&actor, &session.id, &branch.id)
        .unwrap();
    let canonical = format!(
        "/d:{}/i:{}/p:{}/a:{}",
        binding.domain_handle,
        binding.identity_handle,
        binding.project_handle,
        binding.agent_handle,
    );
    let project = canonical.rsplit_once("/a:").unwrap().0.to_owned();
    let calls = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(tokio::sync::Notify::new());
    let release = Arc::new(tokio::sync::Notify::new());
    let prompts = Arc::new(Mutex::new(Vec::new()));
    let models = Arc::new(Mutex::new(Vec::new()));
    let hook_order = Arc::new(Mutex::new(Vec::new()));
    let (deferred_tx, mut deferred_rx) = tokio::sync::mpsc::unbounded_channel();
    let provider = Arc::new(GatedProvider {
        calls: calls.clone(),
        entered: entered.clone(),
        release: release.clone(),
        prompts: prompts.clone(),
        models: models.clone(),
    });
    let load_agent = || {
        let mut agent = Agent::builder(provider.clone(), AgentOptions::new("fixture", "model"))
            .hook(NativePromptHook {
                name: "host",
                prefix: "",
                order: hook_order.clone(),
                defer: None,
            })
            .account(
                AccountDescriptor::personal(
                    "fixture",
                    actor.clone(),
                    "local",
                    ["model".into(), "model-next".into()],
                ),
                actor.clone(),
                "local",
            )
            .build()
            .unwrap();
        let (view, journal) = store.activate(&actor, &session.id, &branch.id).unwrap();
        agent
            .load_history(view.history, Some(Arc::new(journal)))
            .unwrap();
        agent
            .bind_execution_owner(
                AgentExecutionBinding::from_trusted_host(
                    canonical.clone(),
                    session.id.clone(),
                    branch.id.clone(),
                )
                .unwrap(),
            )
            .unwrap();
        agent
    };
    let mut agent = load_agent();
    let selection = agent
        .provider_accounts()
        .select(&actor, "fixture", "model")
        .unwrap();
    let next_selection = agent
        .provider_accounts()
        .select(&actor, "fixture", "model-next")
        .unwrap();
    let service = aw_host::Service::from_store(store.clone());
    let context = aw_host::CallContext::from_trusted_host(&actor, &canonical, &project).unwrap();
    let mut definition = crate::actor_owner::fixture_harness_definition();
    let context_ref = definition.context.clone();
    let next_context_ref = ComponentRef {
        id: "alternative".into(),
        revision: "native-v2".into(),
        ..context_ref.clone()
    };
    definition.components.push(ComponentBinding {
        component: next_context_ref.clone(),
        dependencies: vec![],
    });
    let strategy_ref = definition.strategy.clone();
    let next_strategy_ref = ComponentRef {
        id: "parallel".into(),
        revision: "native-v2".into(),
        ..strategy_ref.clone()
    };
    definition.components.push(ComponentBinding {
        component: next_strategy_ref.clone(),
        dependencies: vec![],
    });
    let route_ref = definition.route.clone();
    let next_route_ref = ComponentRef {
        id: "next-model".into(),
        revision: "native-v2".into(),
        ..route_ref.clone()
    };
    definition.components.push(ComponentBinding {
        component: next_route_ref.clone(),
        dependencies: vec![],
    });
    let toolset_ref = definition.toolset.clone();
    let next_toolset_ref = ComponentRef {
        id: "selected-empty".into(),
        revision: "native-v2".into(),
        ..toolset_ref.clone()
    };
    definition.components.push(ComponentBinding {
        component: next_toolset_ref.clone(),
        dependencies: vec![],
    });
    let toolset = Arc::new(agent.tool_binding_authority().select_tools(&[]).unwrap());
    let next_toolset = Arc::new(agent.tool_binding_authority().select_tools(&[]).unwrap());
    let hook_ref = ComponentRef {
        role: ComponentRole::Hook,
        owner: "fixture.driver".into(),
        id: "context-prefix".into(),
        revision: "hook-v1".into(),
        contract_version: 1,
    };
    definition.hooks = Some(vec![hook_ref.clone()]);
    definition.components.push(ComponentBinding {
        component: hook_ref.clone(),
        dependencies: vec![],
    });
    let registry = ExtensionRegistry::new();
    let (context_key, next_context_key, strategy_key, next_strategy_key, hook_key) = registry
        .register("fixture.driver", None, |registration| {
            let context = registration.context(
                "original",
                "native-v1",
                1,
                NativeContextProgram {
                    name: "context-v1",
                    order: hook_order.clone(),
                },
            )?;
            let next_context = registration.context(
                "alternative",
                "native-v2",
                1,
                NativeContextProgram {
                    name: "context-v2",
                    order: hook_order.clone(),
                },
            )?;
            let hook = registration.hook(
                "context-prefix",
                "hook-v1",
                1,
                NativePromptHook {
                    name: "selected-v1",
                    prefix: "Resolved native hook v1.",
                    order: hook_order.clone(),
                    defer: Some((AtomicBool::new(true), deferred_tx)),
                },
            )?;
            let strategy = registration.loop_strategy(
                "original",
                "native-v1",
                1,
                aw_agent_core::LoopStrategy::new(aw_agent_core::ToolParallelism {
                    max_parallel_reads: 1,
                    allow_parallel_shell: false,
                    max_parallel_shell: 1,
                })?,
            )?;
            let next_strategy = registration.loop_strategy(
                "parallel",
                "native-v2",
                1,
                aw_agent_core::LoopStrategy::new(aw_agent_core::ToolParallelism {
                    max_parallel_reads: 4,
                    allow_parallel_shell: false,
                    max_parallel_shell: 2,
                })?,
            )?;
            Ok((context, next_context, strategy, next_strategy, hook))
        })
        .unwrap();
    let installed = aw_host::FrozenComponents::from_snapshot(
        definition.components.clone(),
        registry.snapshot().unwrap(),
        |resolver| {
            Ok((
                provider.clone(),
                resolver.context(&context_ref, &context_key)?,
                resolver.context(&next_context_ref, &next_context_key)?,
                resolver.loop_strategy(&strategy_ref, &strategy_key)?,
                resolver.loop_strategy(&next_strategy_ref, &next_strategy_key)?,
                resolver.toolset(&toolset_ref, &toolset)?,
                resolver.toolset(&next_toolset_ref, &next_toolset)?,
                resolver.route(&route_ref, &selection)?,
                resolver.route(&next_route_ref, &next_selection)?,
                resolver.hook(&hook_ref, &hook_key)?,
            ))
        },
    )
    .unwrap();
    let prepared = installed
        .prepare(definition.clone())
        .unwrap()
        .prepared
        .unwrap();
    let original_harness = service
        .harnesses()
        .prepare(&context, "driver-native-original", definition.clone())
        .unwrap();
    service
        .harnesses()
        .bind_native(
            &context,
            &canonical,
            original_harness.revision.as_str(),
            &prepared,
            &mut agent,
        )
        .unwrap();

    definition.instructions = vec!["Updated driver instructions.".into()];
    definition.strategy = next_strategy_ref.clone();
    definition.toolset = next_toolset_ref.clone();
    definition.route = next_route_ref.clone();
    let next_hook_ref = ComponentRef {
        revision: "hook-v2".into(),
        ..hook_ref.clone()
    };
    definition.hooks = Some(vec![next_hook_ref.clone()]);
    definition.components.last_mut().unwrap().component = next_hook_ref.clone();
    let inventory = Arc::new(Mutex::new(installed));
    let mut compatible_definition = service
        .harnesses()
        .get(&context, original_harness.revision.as_str())
        .unwrap()
        .definition;
    compatible_definition.instructions = vec!["Compatible driver instructions.".into()];
    compatible_definition.context = next_context_ref.clone();
    assert_eq!(
        compatible_definition.components,
        prepared.definition().components
    );
    let mut strategy_definition = compatible_definition.clone();
    strategy_definition.strategy = next_strategy_ref.clone();
    let mut toolset_definition = strategy_definition.clone();
    toolset_definition.toolset = next_toolset_ref.clone();
    let mut route_definition = toolset_definition.clone();
    route_definition.route = next_route_ref.clone();
    let route_harness = service
        .harnesses()
        .prepare(&context, "driver-native-route-candidate", route_definition)
        .unwrap();
    let toolset_harness = service
        .harnesses()
        .prepare(
            &context,
            "driver-native-toolset-candidate",
            toolset_definition,
        )
        .unwrap();
    let strategy_harness = service
        .harnesses()
        .prepare(
            &context,
            "driver-native-strategy-candidate",
            strategy_definition,
        )
        .unwrap();
    let compatible_harness = service
        .harnesses()
        .prepare(
            &context,
            "driver-native-compatible-candidate",
            compatible_definition,
        )
        .unwrap();
    let mut missing_definition = definition.clone();
    missing_definition
        .repin_component(&next_hook_ref, "not-installed")
        .unwrap();
    let missing_harness = service
        .harnesses()
        .prepare(
            &context,
            "driver-native-missing-candidate",
            missing_definition,
        )
        .unwrap();
    let mut wrong_definition = definition.clone();
    wrong_definition.name = "wrong native preparation".into();
    let wrong_harness = service
        .harnesses()
        .prepare(&context, "driver-native-wrong-candidate", wrong_definition)
        .unwrap();
    let resolver_calls = Arc::new(AtomicUsize::new(0));
    let pause_resolver = Arc::new(AtomicBool::new(false));
    let resolver_entered = Arc::new(tokio::sync::Notify::new());
    let resolver_release = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    let resolver = {
        let inventory = inventory.clone();
        let resolver_calls = resolver_calls.clone();
        let pause_resolver = pause_resolver.clone();
        let resolver_entered = resolver_entered.clone();
        let resolver_release = resolver_release.clone();
        Arc::new(move |candidate: &aw_control::HarnessRevision| {
            resolver_calls.fetch_add(1, Ordering::SeqCst);
            if pause_resolver.swap(false, Ordering::SeqCst) {
                resolver_entered.notify_one();
                let (released, wake) = &*resolver_release;
                if wake
                    .wait_timeout_while(
                        released.lock().unwrap(),
                        Duration::from_secs(10),
                        |released| !*released,
                    )
                    .unwrap()
                    .1
                    .timed_out()
                {
                    return Err(Error::Conflict("fixture preparation gate timed out"));
                }
            }
            if candidate.definition.name == "wrong native preparation" {
                return Ok(prepared.clone().into());
            }
            let installed = inventory.lock().unwrap().clone();
            installed.resolve(candidate)
        })
    };
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let attach = |agent: &Agent| {
        let owner =
            actor_owner::Service::attach_for_agent(store.clone(), &session.id, &branch.id, agent)
                .unwrap();
        router
            .register_live_owner(&canonical, owner.clone(), agent.tool_binding_authority())
            .unwrap();
        let root = RootAgentClose::new(
            store.clone(),
            actor.clone(),
            canonical.clone(),
            owner,
            None,
            router.clone(),
        )
        .unwrap();
        HostAgentClose::new(store.clone(), actor.clone(), Arc::new(root), router.clone()).unwrap()
    };
    let reloaded = load_agent();
    let receiver = attach(&reloaded);
    let original = service
        .agents()
        .send(
            &context,
            "root-one",
            &canonical,
            "first",
            None,
            router.as_ref(),
        )
        .unwrap();
    assert_eq!(original.state, QueueState::Pending);
    // Reloading the journal alone must not consume work for the selected harness.
    let claim = receiver.root.owner.admit_next_queued(&reloaded);
    assert!(
        matches!(
            claim,
            Err(Error::Denied(
                "selected harness requires its exact native preparation"
            ))
        ),
        "{claim:?}"
    );
    assert!(matches!(
        receiver.start_driver(reloaded, selection.clone()),
        Err(Error::Unavailable(_))
    ));
    assert!(!router.has_live_close_controller(&canonical).unwrap());
    assert_eq!(
        receiver
            .root
            .owner
            .queue_fact(&original.request_id)
            .unwrap()
            .state,
        QueueState::Pending
    );

    let lifecycle = attach(&agent);
    let owner = lifecycle.root.owner.clone();
    let driver = lifecycle
        .start_driver_with_harness_resolver(agent, selection.clone(), resolver)
        .unwrap();
    let activator = driver
        .harness_activator()
        .expect("actual adopted native Agent");
    assert!(router
        .host_live_owner(&canonical)
        .unwrap()
        .same_instance(&owner));
    let control = Arc::new(
        aw_host::Control::new(
            service.clone(),
            actor.clone(),
            canonical.clone(),
            project.clone(),
            router.clone(),
        )
        .unwrap()
        .with_harness_activator(activator.clone())
        .unwrap(),
    );
    let (client_io, server_io) = tokio::io::duplex(256 * 1024);
    let (reader, writer) = tokio::io::split(server_io);
    let server = aw_mcp::server::ControlServer::with_profile(
        control.clone(),
        aw_mcp::server::ExportProfile::Authoring,
    )
    .unwrap();
    let serving = tokio::spawn(server.serve(reader, writer));
    let client = ClientConfig::new(
        Default::default(),
        Implementation::new("aw-root-driver-fixture", "1"),
    )
    .with_protocol_version(ProtocolVersion::V_2026_07_28)
    .serve_with_lifecycle(
        client_io,
        ClientLifecycleMode::Discover {
            preferred_versions: vec![ProtocolVersion::V_2026_07_28],
        },
    )
    .await
    .unwrap();
    // Starting a transport or observing its Agent does not replay retained work.
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let tools = client.list_all_tools().await.unwrap();
    assert!(!tools.iter().any(|tool| tool.name == "aw_agents_close"));
    for name in [
        "aw_harnesses_prepare",
        "aw_harnesses_activate",
        "aw_jobs_get",
    ] {
        assert!(tools.iter().any(|tool| tool.name == name));
    }
    {
        let initial: JobSnapshot = serde_json::from_value(
            control_result(
                client.peer(),
                "aw_jobs_get",
                serde_json::json!({"ref": canonical, "after": null}),
            )
            .await,
        )
        .unwrap();
        let JobSnapshot::Snapshot {
            version: cursor,
            value: JobSnapshotValue::Agent { agent: initial, .. },
        } = initial
        else {
            panic!("the first Agent observation must be a snapshot");
        };
        assert_eq!(initial.agent_ref.as_str(), canonical);
        for wait_ms in [0, 1] {
            let arguments =
                serde_json::json!({"ref": canonical, "after": cursor.as_str(), "wait_ms": wait_ms});
            let unchanged: JobSnapshot = serde_json::from_value(
                control_result(client.peer(), "aw_jobs_get", arguments).await,
            )
            .unwrap();
            assert_eq!(
                unchanged,
                JobSnapshot::Unchanged {
                    version: cursor.clone()
                }
            );
        }
        let watch = control_result(
            client.peer(),
            "aw_jobs_get",
            serde_json::json!({"ref": canonical, "after": cursor.as_str(), "wait_ms": 100}),
        );
        tokio::pin!(watch);
        assert!(tokio::time::timeout(Duration::from_millis(20), &mut watch)
            .await
            .is_err());
        let edited = control_result(
            client.peer(),
            "aw_agents_edit",
            serde_json::json!({
                "agent_ref": canonical,
                "expected_revision": initial.revision,
                "title": "observed root",
            }),
        )
        .await;
        let changed: JobSnapshot = serde_json::from_value(
            tokio::time::timeout(Duration::from_secs(3), &mut watch)
                .await
                .unwrap(),
        )
        .unwrap();
        let JobSnapshot::Snapshot {
            version: changed_cursor,
            value: JobSnapshotValue::Agent { agent: changed, .. },
        } = changed
        else {
            panic!("the final durable read must observe an edit even without a wake hint");
        };
        assert_ne!(changed_cursor, cursor);
        assert_eq!(serde_json::to_value(changed).unwrap(), edited);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
    let first = send(&client, &canonical, "root-one", "first").await;
    assert_eq!(first.request_id, original.request_id);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "replay remains observational"
    );
    send(&client, &canonical, "root-two", "second").await;
    let (deferred_token, deferred_event) =
        tokio::time::timeout(Duration::from_secs(3), deferred_rx.recv())
            .await
            .unwrap()
            .expect("the selected native R1 Hook must park its original Prompt");
    assert_eq!(
        *hook_order.lock().unwrap(),
        ["context-v1", "host", "selected-v1"]
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(store.usage(&actor, &session.id).unwrap().model_calls, 0);
    assert!(store
        .agent_turn_get(&actor, &canonical, &format!("{canonical}/t:1"))
        .unwrap()
        .is_none());
    assert!(store
        .active_turn_for_branch(&actor, &session.id, &branch.id)
        .unwrap()
        .is_none());
    let claimed = owner.queue_fact(&first.request_id).unwrap();
    assert_eq!(claimed.state, QueueState::Accepted);
    assert_eq!(claimed.claim.unwrap().turn_id, 1);

    let mut hooks = registry.hooks();
    assert!(matches!(
        hooks.remove(&hook_key, None),
        Err(Error::Conflict(_))
    ));

    // Metadata preparation needs neither an idle Agent nor an installed R2 Hook.
    let next_harness: aw_control::HarnessPrepareReceipt = serde_json::from_value(
        control_result(
            client.peer(),
            "aw_harnesses_prepare",
            serde_json::json!({"definition": definition, "operation_key": "driver-native-next"}),
        )
        .await,
    )
    .unwrap();
    let current: JobSnapshot = serde_json::from_value(
        control_result(
            client.peer(),
            "aw_jobs_get",
            serde_json::json!({"ref":canonical}),
        )
        .await,
    )
    .unwrap();
    let JobSnapshot::Snapshot {
        value:
            JobSnapshotValue::Agent {
                selected_harness: aw_control::HarnessSelection::Bound(current),
                ..
            },
        ..
    } = current
    else {
        panic!("R1 remains selected")
    };
    assert_eq!(current.agent_ref.as_str(), canonical);
    assert_eq!(current.revision, original_harness.revision);
    assert_eq!(current.digest, original_harness.digest);
    assert_eq!(current.binding_revision.get(), 1);
    assert_eq!(next_harness.scope_agent_ref, current.agent_ref);
    assert_eq!(resolver_calls.load(Ordering::SeqCst), 0);
    let mut activation_request = ActivateHarnessRequest {
        agent_ref: current.agent_ref,
        revision: next_harness.revision.clone(),
        expected_binding: current.binding_revision,
        boundary: HarnessActivationBoundary::NextTurn,
    };
    let mut activation_arguments = serde_json::to_value(&activation_request).unwrap();
    activation_arguments["operation_key"] = serde_json::json!("driver-native-activate");

    // Publishing and preparing a future native revision does not mutate the
    // old snapshot or approve the original Runtime's parked continuation.
    let next_hook_key = registry
        .register("fixture.driver", None, |registration| {
            registration.hook(
                "context-prefix",
                "hook-v2",
                1,
                NativePromptHook {
                    name: "selected-v2",
                    prefix: "Resolved native hook v2.",
                    order: hook_order.clone(),
                    defer: None,
                },
            )
        })
        .unwrap();
    let mut bindings = definition.components.clone();
    bindings.push(ComponentBinding {
        component: hook_ref.clone(),
        dependencies: vec![],
    });
    let next_installation = aw_host::FrozenComponents::from_snapshot(
        bindings,
        registry.snapshot().unwrap(),
        |resolver| {
            resolver.hook(&hook_ref, &hook_key)?;
            Ok((
                provider.clone(),
                resolver.context(&context_ref, &context_key)?,
                resolver.context(&next_context_ref, &next_context_key)?,
                resolver.loop_strategy(&strategy_ref, &strategy_key)?,
                resolver.loop_strategy(&next_strategy_ref, &next_strategy_key)?,
                resolver.toolset(&toolset_ref, &toolset)?,
                resolver.toolset(&next_toolset_ref, &next_toolset)?,
                resolver.route(&route_ref, &selection)?,
                resolver.route(&next_route_ref, &next_selection)?,
                resolver.hook(&next_hook_ref, &next_hook_key)?,
            ))
        },
    )
    .unwrap();
    let previous_preparation = next_installation
        .prepare(definition.clone())
        .unwrap()
        .prepared
        .unwrap();
    *inventory.lock().unwrap() = next_installation;
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(matches!(
        store.host_harness_activate_prepare(
            &actor,
            &canonical,
            "driver-native-deferred-store",
            &activation_request,
        ),
        Err(Error::Conflict(_))
    ));
    assert!(service
        .operations()
        .get(&context, "driver-native-deferred-store")
        .unwrap()
        .is_none());
    let deferred_busy = tokio::time::timeout(
        Duration::from_secs(1),
        client.call_tool_once(
            CallToolRequestParams::new("aw_harnesses_activate")
                .with_arguments(activation_arguments.as_object().unwrap().clone()),
        ),
    )
    .await
    .expect("self-MCP must refuse while the original Input owns a parked native Hook")
    .unwrap();
    let CallToolResponse::Complete(deferred_busy) = deferred_busy else {
        panic!("parked activation rejects synchronously");
    };
    assert_eq!(deferred_busy.is_error, Some(true));
    assert_eq!(resolver_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        store
            .host_harness_binding(&actor, &canonical, &canonical)
            .unwrap()
            .unwrap()
            .binding_revision,
        1
    );

    let parked = service
        .harnesses()
        .binding(&context, &canonical)
        .unwrap()
        .unwrap();
    assert!(matches!(
        driver.restore_installed(parked),
        Err(Error::Conflict(_))
    ));

    let forged = Continuation {
        id: deferred_token.id.checked_add(1).unwrap(),
        ..deferred_token
    };
    assert!(owner
        .resolve_hook(forged, HookFlow::Next(Some(deferred_event.clone())))
        .is_err());
    owner
        .resolve_hook(deferred_token, HookFlow::Next(Some(deferred_event.clone())))
        .unwrap();
    assert!(owner
        .resolve_hook(deferred_token, HookFlow::Next(Some(deferred_event.clone())))
        .is_err());
    tokio::time::timeout(Duration::from_secs(3), entered.notified())
        .await
        .unwrap();
    send(&client, &canonical, "root-three", "third").await;
    let busy = tokio::time::timeout(
        Duration::from_secs(1),
        client.call_tool_once(
            CallToolRequestParams::new("aw_harnesses_activate")
                .with_arguments(activation_arguments.as_object().unwrap().clone()),
        ),
    )
    .await
    .expect("self-MCP activation must reject before waiting for its Turn")
    .unwrap();
    let CallToolResponse::Complete(busy) = busy else {
        panic!("activation rejects synchronously");
    };
    assert_eq!(busy.is_error, Some(true));
    assert_eq!(resolver_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        store
            .host_harness_binding(&actor, &canonical, &canonical)
            .unwrap()
            .unwrap()
            .binding_revision,
        1
    );
    let first_turn_ref = format!("{canonical}/t:1");
    let first_running: JobSnapshot = serde_json::from_value(
        control_result(
            client.peer(),
            "aw_jobs_get",
            serde_json::json!({"ref": first_turn_ref}),
        )
        .await,
    )
    .unwrap();
    let JobSnapshot::Snapshot {
        version: first_running_cursor,
        value: JobSnapshotValue::Turn {
            job: first_running, ..
        },
    } = first_running
    else {
        panic!("expected original running Turn");
    };
    assert_eq!(
        first_running.observation.unwrap().status,
        aw_control::TurnStatus::Running
    );
    // The provider is parked. The existing driver must settle an alarm Job in
    // this same Turn, without waiting for another model call or queue claim.
    let calls_before_alarm = calls.load(Ordering::SeqCst);
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis()
        + 80;
    let args = serde_json::json!({"turn": first_turn_ref, "operation_key":"alarm-test", "at":at.to_string()});
    let timer = control_result(client.peer(), "aw_alarm", args.clone()).await;
    assert_eq!(control_result(client.peer(), "aw_alarm", args).await, timer);
    assert_eq!(
        timer["condition"],
        serde_json::json!({"kind":"alarm","at":at.to_string()})
    );
    let reference = timer["ref"].as_str().unwrap();
    let subject =
        aw_control::events::EventSubject::from_resource_ref(reference, "settled").unwrap();
    let baseline = control_result(
        client.peer(),
        "aw_events_read",
        serde_json::json!({"subject":subject,"after":"earliest"}),
    )
    .await;
    let read = serde_json::json!({"subject":subject,"after":baseline["next"],"wait_ms":3000});
    let settled = control_result(client.peer(), "aw_events_read", read.clone()).await;
    assert_eq!(settled["events"].as_array().unwrap().len(), 1);
    assert_eq!(
        control_result(client.peer(), "aw_events_read", read).await["events"],
        settled["events"]
    );
    let snapshot = control_result(
        client.peer(),
        "aw_jobs_get",
        serde_json::json!({"ref":reference}),
    )
    .await;
    assert_eq!(
        snapshot["value"]["job"]["observation"]["state"],
        "completed"
    );
    assert_eq!(snapshot["value"]["job"]["observation"]["kind"], "alarm");
    assert_eq!(calls.load(Ordering::SeqCst), calls_before_alarm);
    let recovered = control_result(
        client.peer(),
        "aw_operations_get",
        serde_json::json!({"operation_key":"alarm-test"}),
    )
    .await;
    assert_eq!(recovered["operation"]["method"], "alarm");
    assert_eq!(recovered["operation"]["value"], timer);
    let first_peer = client.peer().clone();
    let first_watch_ref = first_turn_ref.clone();
    let mut completed_watch = tokio::spawn(async move {
        control_result(
            &first_peer,
            "aw_jobs_get",
            serde_json::json!({
                "ref": first_watch_ref, "after": first_running_cursor, "wait_ms": 3000,
            }),
        )
        .await
    });
    assert!(
        tokio::time::timeout(Duration::from_millis(20), &mut completed_watch)
            .await
            .is_err()
    );
    for _ in 0..128 {
        router.wake_live_if_supported(&canonical).unwrap();
    }
    release.notify_one();
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let facts = owner.queue_list().unwrap();
            if facts.len() == 3 && facts.iter().all(|fact| fact.state == QueueState::Settled) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("one coalesced hint must drain every eligible original Queue item");
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    let first_pin = store
        .host_harness_for_turn(&actor, &canonical, &format!("{canonical}/t:1"))
        .unwrap()
        .expect("resumed native R1 keeps its exact original admission");
    assert_eq!(first_pin.revision, original_harness.revision.as_str());
    assert_eq!(first_pin.binding_revision, 1);
    assert!(owner
        .resolve_hook(deferred_token, HookFlow::Next(Some(deferred_event.clone())))
        .is_err());
    let completed_change: JobSnapshot = serde_json::from_value(
        tokio::time::timeout(Duration::from_secs(3), completed_watch)
            .await
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let JobSnapshot::Snapshot {
        value: JobSnapshotValue::Turn {
            job: completed_change,
            ..
        },
        ..
    } = completed_change
    else {
        panic!("original Turn completion must change its snapshot, not stale its scope");
    };
    assert_eq!(completed_change.execution_ref.as_str(), first_turn_ref);
    assert_eq!(
        completed_change.observation.unwrap().status,
        aw_control::TurnStatus::Completed
    );
    let completed_ref = format!("{canonical}/t:1");
    let completed: JobSnapshot = serde_json::from_value(
        control_result(
            client.peer(),
            "aw_jobs_get",
            serde_json::json!({"ref": completed_ref, "after": null}),
        )
        .await,
    )
    .unwrap();
    let JobSnapshot::Snapshot {
        value: JobSnapshotValue::Turn { job: completed, .. },
        ..
    } = completed
    else {
        panic!("exact Turn observation must retain the original result");
    };
    assert_eq!(completed.execution_ref.as_str(), completed_ref);
    assert_eq!(
        completed.observation.unwrap().status,
        aw_control::TurnStatus::Completed
    );
    let replay = send(&client, &canonical, "root-one", "first").await;
    assert_eq!(replay.request_id, first.request_id);
    assert_eq!(calls.load(Ordering::SeqCst), 3);

    for (candidate, key, code) in [
        (&missing_harness, "driver-native-missing", "unavailable"),
        (&wrong_harness, "driver-native-wrong", "conflict"),
    ] {
        let mut arguments = activation_arguments.clone();
        arguments["revision"] = serde_json::to_value(&candidate.revision).unwrap();
        arguments["operation_key"] = serde_json::json!(key);
        let response = client
            .call_tool_once(
                CallToolRequestParams::new("aw_harnesses_activate")
                    .with_arguments(arguments.as_object().unwrap().clone()),
            )
            .await
            .unwrap();
        let CallToolResponse::Complete(result) = response else {
            panic!("failed preparation returns a complete error");
        };
        assert_eq!(result.is_error, Some(true));
        assert_eq!(result.structured_content.unwrap()["code"], code);
        assert!(service.operations().get(&context, key).unwrap().is_none());
        assert_eq!(
            store
                .host_harness_binding(&actor, &canonical, &canonical)
                .unwrap()
                .unwrap()
                .binding_revision,
            1
        );
    }

    // Effect-free preparation must not hold Queue/activation admission. A second
    // caller can activate while the first resolves; the first must recheck CAS.
    pause_resolver.store(true, Ordering::SeqCst);
    let racing_activator = activator.clone();
    let racing_request = activation_request.clone();
    let racing = tokio::task::spawn_blocking(move || {
        racing_activator.activate("driver-native-racing", &racing_request)
    });
    tokio::time::timeout(Duration::from_secs(3), resolver_entered.notified())
        .await
        .unwrap();
    #[cfg(all(unix, feature = "client"))]
    let attached = {
        let (socket, peer) = std::os::unix::net::UnixStream::pair().unwrap();
        socket.set_nonblocking(true).unwrap();
        let attached_control = control.clone();
        let server = std::thread::spawn(move || {
            let input = peer.try_clone().unwrap();
            let mut output = peer;
            crate::headless::serve_stdio(
                &mut AttachedDriver(attached_control),
                input,
                &mut output,
                false,
            )
            .unwrap();
        });
        let transport = tokio::net::UnixStream::from_std(socket).unwrap();
        let (reader, writer) = tokio::io::split(transport);
        let mut attached =
            aw_client::StdioClient::attach_to(reader, writer, &activation_request.agent_ref)
                .await
                .unwrap();
        let candidate = attached
            .harnesses_get(&next_harness.revision)
            .await
            .unwrap();
        assert_eq!(candidate.scope_agent_ref, next_harness.scope_agent_ref);
        assert_eq!(candidate.digest, next_harness.digest);
        assert_eq!(candidate.definition.hooks, definition.hooks);
        let receipt = tokio::time::timeout(
            Duration::from_secs(3),
            attached.harnesses_activate(
                aw_control::OperationKey::new("driver-native-attached").unwrap(),
                activation_request.clone(),
            ),
        )
        .await
        .expect("native preparation must release admission")
        .unwrap();
        let historical = attached
            .jobs_get(completed.execution_ref.clone())
            .await
            .unwrap();
        let JobSnapshot::Snapshot {
            value:
                JobSnapshotValue::Turn {
                    admitted_harness: aw_control::HarnessSelection::Bound(admitted),
                    ..
                },
            ..
        } = historical
        else {
            panic!("missing admission")
        };
        assert_eq!(admitted.revision, original_harness.revision);
        assert_eq!(admitted.digest, first_pin.digest);
        assert_eq!(admitted.binding_revision.get(), 1);
        drop(attached);
        server.join().unwrap();
        receipt
    };
    #[cfg(not(all(unix, feature = "client")))]
    let attached = {
        let competing_activator = activator.clone();
        let competing_request = activation_request.clone();
        tokio::time::timeout(
            Duration::from_secs(3),
            tokio::task::spawn_blocking(move || {
                competing_activator.activate("driver-native-attached", &competing_request)
            }),
        )
        .await
        .expect("native preparation must release admission")
        .unwrap()
        .unwrap()
    };
    assert_eq!(attached.binding.revision, next_harness.revision);
    assert_eq!(attached.binding.digest, next_harness.digest);
    assert_eq!(attached.binding.binding_revision.get(), 2);
    {
        let (released, wake) = &*resolver_release;
        *released.lock().unwrap() = true;
        wake.notify_one();
    }
    assert!(matches!(
        tokio::time::timeout(Duration::from_secs(3), racing)
            .await
            .unwrap()
            .unwrap(),
        Err(Error::Conflict(_))
    ));
    assert!(service
        .operations()
        .get(&context, "driver-native-racing")
        .unwrap()
        .is_none());
    let rollback_request = ActivateHarnessRequest {
        revision: original_harness.revision.clone(),
        expected_binding: DecimalU64::new(2),
        ..activation_request.clone()
    };
    let rollback = activator
        .activate("driver-native-rollback", &rollback_request)
        .unwrap();
    assert_eq!(rollback.binding.binding_revision.get(), 3);
    assert_eq!(
        activator
            .activate("driver-native-attached", &activation_request)
            .unwrap(),
        attached,
        "historical replay must not resolve or restore its old selected chain",
    );
    assert_eq!(resolver_calls.load(Ordering::SeqCst), 5);
    assert_eq!(
        store
            .host_harness_binding(&actor, &canonical, &canonical)
            .unwrap()
            .unwrap()
            .binding_revision,
        3
    );
    let compatible_request = ActivateHarnessRequest {
        revision: compatible_harness.revision,
        expected_binding: DecimalU64::new(3),
        ..activation_request.clone()
    };
    let compatible = activator
        .activate("driver-native-compatible", &compatible_request)
        .unwrap();
    assert_eq!(compatible.binding.binding_revision.get(), 4);
    assert_eq!(
        resolver_calls.load(Ordering::SeqCst),
        6,
        "a changed primary Context resolves native preparation even with identical component bindings"
    );

    let strategy_request = ActivateHarnessRequest {
        revision: strategy_harness.revision,
        expected_binding: DecimalU64::new(4),
        ..activation_request.clone()
    };
    let strategy_activated = activator
        .activate("driver-native-strategy", &strategy_request)
        .unwrap();
    assert_eq!(strategy_activated.binding.binding_revision.get(), 5);
    assert_eq!(
        resolver_calls.load(Ordering::SeqCst),
        7,
        "a changed Strategy root resolves even with identical component bindings"
    );

    let toolset_request = ActivateHarnessRequest {
        revision: toolset_harness.revision,
        expected_binding: DecimalU64::new(5),
        ..activation_request.clone()
    };
    let toolset_activated = activator
        .activate("driver-native-toolset", &toolset_request)
        .unwrap();
    assert_eq!(toolset_activated.binding.binding_revision.get(), 6);
    assert_eq!(
        resolver_calls.load(Ordering::SeqCst),
        8,
        "a changed Toolset root resolves even with identical component bindings"
    );

    let route_request = ActivateHarnessRequest {
        revision: route_harness.revision,
        expected_binding: DecimalU64::new(6),
        ..activation_request.clone()
    };
    let route_activated = activator
        .activate("driver-native-route", &route_request)
        .unwrap();
    assert_eq!(route_activated.binding.binding_revision.get(), 7);
    assert_eq!(
        resolver_calls.load(Ordering::SeqCst),
        9,
        "a changed Route root resolves even with identical component bindings"
    );

    activation_request.expected_binding = DecimalU64::new(7);
    activation_arguments["expected_binding"] = serde_json::json!("7");
    let activated: aw_control::HarnessActivationReceipt = serde_json::from_value(
        control_result(
            client.peer(),
            "aw_harnesses_activate",
            activation_arguments.clone(),
        )
        .await,
    )
    .unwrap();
    assert_eq!(activated.binding.binding_revision.get(), 8);
    assert_eq!(activated.binding.revision, next_harness.revision);
    assert_eq!(resolver_calls.load(Ordering::SeqCst), 10);
    let mut stale_request = activation_request.clone();
    stale_request.expected_binding = DecimalU64::new(1);
    stale_request.revision = original_harness.revision.clone();
    assert!(matches!(
        activator.activate("driver-native-stale", &stale_request),
        Err(Error::Conflict(_))
    ));
    assert_eq!(resolver_calls.load(Ordering::SeqCst), 10);
    assert!(prompts.lock().unwrap().iter().all(|prompt| {
        prompt[0].content == "Resolved native hook v1."
            && prompt
                .iter()
                .any(|message| message.content.contains("Original driver instructions."))
    }));
    // Independent publication changes metadata, not the original driver's handles.
    definition.instructions = vec!["Published driver instructions.".into()];
    definition.context = next_context_ref;
    let published_preparation = inventory
        .lock()
        .unwrap()
        .prepare(definition.clone())
        .unwrap()
        .prepared
        .unwrap();
    let published = service
        .harnesses()
        .prepare(&context, "driver-published-candidate", definition)
        .unwrap();
    let request = ActivateHarnessRequest {
        revision: published.revision.clone(),
        expected_binding: 8.into(),
        ..activation_request.clone()
    };
    let aw_store::HarnessActivationStart::Prepared(change) = store
        .host_harness_activate_prepare(&actor, &canonical, "driver-published", &request)
        .unwrap()
    else {
        panic!("expected fresh publication")
    };
    change.commit().unwrap();
    let selected = service
        .harnesses()
        .binding(&context, &canonical)
        .unwrap()
        .unwrap();
    let fourth = send(&client, &canonical, "root-four", "fourth").await;
    assert_eq!(
        owner.queue_fact(&fourth.request_id).unwrap().state,
        QueueState::Pending
    );
    assert!(matches!(
        driver.restore_installed(selected.clone()),
        Err(Error::Conflict(_))
    ));
    assert!(matches!(
        driver.restore_with_preparation(selected.clone(), Some(previous_preparation.into())),
        Err(Error::Conflict(_))
    ));
    assert_eq!(
        owner.queue_fact(&fourth.request_id).unwrap().state,
        QueueState::Pending
    );
    driver
        .restore_with_preparation(selected, Some(published_preparation.into()))
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), entered.notified())
        .await
        .unwrap();
    let fourth_ref = format!("{canonical}/t:4");
    let observed: JobSnapshot = serde_json::from_value(
        control_result(
            client.peer(),
            "aw_jobs_get",
            serde_json::json!({"ref": fourth_ref}),
        )
        .await,
    )
    .unwrap();
    let fourth_pin = store
        .host_harness_for_turn(&actor, &canonical, &fourth_ref)
        .unwrap()
        .expect("the next original Turn admits the selected native R2");
    assert_eq!(fourth_pin.revision, published.revision.as_str());
    assert_eq!(fourth_pin.binding_revision, 9);
    let JobSnapshot::Snapshot {
        value:
            JobSnapshotValue::Turn {
                job,
                admitted_harness: aw_control::HarnessSelection::Bound(admitted),
                ..
            },
        ..
    } = observed
    else {
        panic!("missing fourth admission")
    };
    assert_eq!(job.execution_ref.as_str(), fourth_ref);
    assert_eq!(admitted.revision, published.revision);
    assert_eq!(admitted.binding_revision.get(), fourth_pin.binding_revision);
    assert_eq!(
        *models.lock().unwrap(),
        ["model", "model", "model", "model-next"]
    );
    assert!(owner
        .resolve_hook(deferred_token, HookFlow::Next(Some(deferred_event)))
        .is_err());
    {
        let prompts = prompts.lock().unwrap();
        assert_eq!(prompts[3][0].content, "Resolved native hook v2.");
        assert!(prompts[3]
            .iter()
            .any(|message| message.content.contains("Published driver instructions.")));
    }
    assert_eq!(
        *hook_order.lock().unwrap(),
        [
            "context-v1",
            "host",
            "selected-v1",
            "context-v1",
            "host",
            "selected-v1",
            "context-v1",
            "host",
            "selected-v1",
            "context-v2",
            "host",
            "selected-v2",
        ]
    );
    let replay: aw_control::HarnessActivationReceipt = serde_json::from_value(
        control_result(client.peer(), "aw_harnesses_activate", activation_arguments).await,
    )
    .unwrap();
    assert_eq!(
        replay, activated,
        "historical replay stays observational during a Turn"
    );
    let pending = send(&client, &canonical, "root-five", "fifth").await;
    // While the fourth Input owns its provider call, publish (don't install)
    // the next selection. The old generation cannot span a second replacement.
    let mut successor = ActivateHarnessRequest {
        expected_binding: 9.into(),
        ..activation_request.clone()
    };
    let aw_store::HarnessActivationStart::Prepared(change) = store
        .host_harness_activate_prepare(&actor, &canonical, "driver-busy-publish", &successor)
        .unwrap()
    else {
        panic!("expected fresh publication")
    };
    change.commit().unwrap();
    successor.expected_binding = 10.into();
    assert!(matches!(
        store.host_harness_activate_prepare(&actor, &canonical, "driver-busy-again", &successor),
        Err(Error::Conflict(_))
    ));
    let active_ref = format!("{canonical}/t:4");
    let active: JobSnapshot = serde_json::from_value(
        control_result(
            client.peer(),
            "aw_jobs_get",
            serde_json::json!({"ref": active_ref, "after": null}),
        )
        .await,
    )
    .unwrap();
    let JobSnapshot::Snapshot {
        version: cursor, ..
    } = active
    else {
        panic!("active Turn must be observable");
    };
    let peer = client.peer().clone();
    let mut disconnected_watch =
        tokio::spawn(async move {
            peer.call_tool_once(
            CallToolRequestParams::new("aw_jobs_get").with_arguments(
                serde_json::json!({"ref": active_ref, "after": cursor.as_str(), "wait_ms": 3000})
                    .as_object().unwrap().clone(),
            ),
        )
        .await
        });
    assert!(
        tokio::time::timeout(Duration::from_millis(20), &mut disconnected_watch)
            .await
            .is_err()
    );
    client.cancel().await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_secs(3), disconnected_watch)
            .await
            .unwrap()
            .unwrap()
            .is_err()
    );
    tokio::time::timeout(Duration::from_secs(3), serving)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let selected_close = router.select_live_close(&canonical).unwrap();
    let joining = tokio::task::spawn_blocking(move || driver.shutdown());
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if router.wake_live_if_supported(&canonical).is_err() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("shutdown must stop new Queue admission before joining");
    assert!(!joining.is_finished(), "the current Turn must remain owned");
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    assert_eq!(
        owner.queue_fact(&pending.request_id).unwrap().state,
        QueueState::Pending
    );
    release.notify_one();
    tokio::time::timeout(Duration::from_secs(3), joining)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    assert_eq!(
        owner.queue_fact(&fourth.request_id).unwrap().state,
        QueueState::Settled
    );
    assert_eq!(
        owner.queue_fact(&pending.request_id).unwrap().state,
        QueueState::Pending
    );
    assert!(
        selected_close().is_err(),
        "a detached driver cannot accept a delayed close"
    );
    let snapshot = store.agent_get(&actor, &canonical).unwrap();
    assert_eq!(snapshot.lifecycle, AgentLifecycle::Open);
    assert_eq!(snapshot.admission, aw_store::AgentAdmission::Open);
    assert!(snapshot.active_turn.is_none());
    assert!(!router.has_live_owner(&canonical).unwrap());
    assert_eq!(
        activator
            .activate("driver-native-activate", &activation_request)
            .unwrap(),
        activated
    );
    let mut stopped_request = activation_request.clone();
    stopped_request.expected_binding = DecimalU64::new(10);
    stopped_request.revision = original_harness.revision.clone();
    assert!(activator
        .activate("driver-native-stopped", &stopped_request)
        .is_err());
    assert_eq!(
        store
            .host_harness_binding(&actor, &canonical, &canonical)
            .unwrap()
            .unwrap()
            .binding_revision,
        10
    );
    assert_eq!(
        store
            .host_harness_for_turn(&actor, &canonical, &format!("{canonical}/t:4"))
            .unwrap(),
        Some(fourth_pin)
    );
    assert_eq!(resolver_calls.load(Ordering::SeqCst), 10);
    assert!(service
        .operations()
        .get(&context, "root-five")
        .unwrap()
        .is_some());
    drop(control);
    drop(activator);
    drop(inventory);
    drop(registry);
    // Closing is an explicit lifecycle mutation. Its original future remains
    // entered through response loss; ordinary transport shutdown above did not
    // close this Agent or retire its pending work.
    let closed = Arc::new(tokio::sync::Notify::new());
    let close_release = Arc::new(tokio::sync::Notify::new());
    let control = Arc::new(
        aw_host::Control::new(
            service.clone(),
            actor.clone(),
            canonical.clone(),
            project.clone(),
            router.clone(),
        )
        .unwrap()
        .with_closer(Arc::new(HeldClose {
            inner: lifecycle.clone(),
            closed: closed.clone(),
            release: close_release.clone(),
        }))
        .unwrap(),
    );
    let (client_io, server_io) = tokio::io::duplex(256 * 1024);
    let (reader, writer) = tokio::io::split(server_io);
    let server = aw_mcp::server::ControlServer::with_profile(
        control,
        aw_mcp::server::ExportProfile::Authoring,
    )
    .unwrap();
    let mut close_serving = tokio::spawn(server.serve(reader, writer));
    let client = ClientConfig::new(
        Default::default(),
        Implementation::new("aw-close-loss-fixture", "1"),
    )
    .with_protocol_version(ProtocolVersion::V_2026_07_28)
    .serve_with_lifecycle(
        client_io,
        ClientLifecycleMode::Discover {
            preferred_versions: vec![ProtocolVersion::V_2026_07_28],
        },
    )
    .await
    .unwrap();
    assert!(client
        .list_all_tools()
        .await
        .unwrap()
        .iter()
        .any(|tool| tool.name == "aw_agents_close"));
    let peer = client.peer().clone();
    let close_ref = canonical.clone();
    let close_call = tokio::spawn(async move {
        peer.call_tool_once(
            CallToolRequestParams::new("aw_agents_close").with_arguments(
                serde_json::json!({
                    "agent_ref": close_ref,
                    "expected_revision": snapshot.rev.to_string(),
                })
                .as_object()
                .unwrap()
                .clone(),
            ),
        )
        .await
    });
    tokio::time::timeout(Duration::from_secs(3), closed.notified())
        .await
        .expect("the original root lifecycle must settle close");
    assert_eq!(
        store.agent_get(&actor, &canonical).unwrap().lifecycle,
        AgentLifecycle::Closed
    );
    assert_eq!(
        owner.queue_fact(&pending.request_id).unwrap().state,
        QueueState::Deleted
    );
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    client.cancel().await.unwrap();
    assert!(tokio::time::timeout(Duration::from_secs(3), close_call)
        .await
        .unwrap()
        .unwrap()
        .is_err());
    assert!(
        tokio::time::timeout(Duration::from_millis(20), &mut close_serving)
            .await
            .is_err(),
        "MCP shutdown must retain the entered lifecycle future"
    );
    close_release.notify_one();
    tokio::time::timeout(Duration::from_secs(3), close_serving)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(
        store.agent_get(&actor, &canonical).unwrap().lifecycle,
        AgentLifecycle::Closed
    );
    // Only R1 owns the continuation sender. After quiescent removal, retiring
    // its native implementation must not need another registry publication.
    assert!(!deferred_rx.is_closed());
    hooks.remove(&hook_key, None).unwrap();
    assert!(deferred_rx.is_closed());
    drop(lifecycle);
    drop(service);
    drop(owner);
    drop(router);
    drop(store);
    std::fs::remove_dir_all(directory).unwrap();
}
