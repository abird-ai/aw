use super::*;
use aw_agent_core::{
    provider::{CompletionFuture, DeltaSink, Provider},
    AccountDescriptor, CompletionMeta, Message, Usage,
};
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, ClientConfig, Implementation, ProtocolVersion,
    },
    ClientLifecycleMode, ClientServiceExt,
};
use std::{sync::atomic::AtomicUsize, time::Duration};

struct GatedProvider {
    calls: Arc<AtomicUsize>,
    entered: Arc<tokio::sync::Notify>,
    release: Arc<tokio::sync::Notify>,
    prompts: Arc<Mutex<Vec<Vec<Message>>>>,
}

impl Provider for GatedProvider {
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        _model: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            self.prompts.lock().unwrap().push(messages.to_vec());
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
        HarnessActivationBoundary, HarnessDefinition, HarnessLimits, ObservationOutcome,
        ObservationValue,
    };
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
    let provider = Arc::new(GatedProvider {
        calls: calls.clone(),
        entered: entered.clone(),
        release: release.clone(),
        prompts: prompts.clone(),
    });
    let mut agent = Agent::builder(provider.clone(), AgentOptions::new("fixture", "model"))
        .account(
            AccountDescriptor::personal("fixture", actor.clone(), "local", ["model".into()]),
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
    let selection = agent
        .provider_accounts()
        .select(&actor, "fixture", "model")
        .unwrap();
    let service = aw_host::Service::from_store(store.clone());
    let context = aw_host::CallContext::from_trusted_host(&actor, &canonical, &project).unwrap();
    let components = [
        ComponentRole::Context,
        ComponentRole::Strategy,
        ComponentRole::Route,
        ComponentRole::Toolset,
    ]
    .map(|role| ComponentRef {
        role,
        owner: "fixture.driver".into(),
        id: "original".into(),
        revision: "native-v1".into(),
        contract_version: 1,
    });
    let mut definition = HarnessDefinition {
        definition_schema: 1,
        name: "native root driver".into(),
        instructions: vec!["Original driver instructions.".into()],
        context: components[0].clone(),
        strategy: components[1].clone(),
        route: components[2].clone(),
        toolset: components[3].clone(),
        limits: HarnessLimits {
            max_model_rounds: 32,
            max_tool_calls: 128,
            max_children: 64,
            max_depth: 8,
            max_output_bytes: 32 * 1024,
        },
        settings: Default::default(),
        components: components
            .into_iter()
            .map(|component| ComponentBinding {
                component,
                dependencies: vec![],
            })
            .collect(),
    };
    let original_harness = service
        .harnesses()
        .prepare(&context, "driver-native-original", definition.clone())
        .unwrap();
    // Trusted host adoption retains the concrete provider already installed in
    // this Agent. No transport request can create this native installation.
    let installation = agent
        .prepare_frozen_harness(
            aw_agent_core::HarnessExecutionPin {
                revision: original_harness.revision.as_str().to_owned(),
                digest: original_harness.digest.clone(),
                binding_revision: 1,
            },
            definition.instructions.join("\n\n"),
            definition.limits.try_into().unwrap(),
            provider.clone(),
        )
        .unwrap();
    store
        .host_harness_bind_native(
            &actor,
            &canonical,
            &canonical,
            original_harness.revision.as_str(),
            &original_harness.digest,
        )
        .unwrap();
    installation.install();
    definition.instructions = vec!["Updated driver instructions.".into()];
    let next_harness = service
        .harnesses()
        .prepare(&context, "driver-native-next", definition)
        .unwrap();
    let activation_request = ActivateHarnessRequest {
        agent_ref: aw_control::AgentRef::new(canonical.clone()).unwrap(),
        revision: next_harness.revision.clone(),
        expected_binding: DecimalU64::new(1),
        boundary: HarnessActivationBoundary::NextTurn,
    };
    let mut activation_arguments = serde_json::to_value(&activation_request).unwrap();
    activation_arguments.as_object_mut().unwrap().insert(
        "operation_key".into(),
        serde_json::json!("driver-native-activate"),
    );
    let owner =
        actor_owner::Service::attach_for_agent(store.clone(), &session.id, &branch.id, &agent)
            .unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    router
        .register_live_owner(&canonical, owner.clone(), agent.tool_binding_authority())
        .unwrap();
    let root_close = Arc::new(
        RootAgentClose::new(
            store.clone(),
            actor.clone(),
            canonical.clone(),
            owner.clone(),
            None,
            router.clone(),
        )
        .unwrap(),
    );
    let lifecycle =
        HostAgentClose::new(store.clone(), actor.clone(), root_close, router.clone()).unwrap();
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

    let driver = lifecycle.start_driver(agent, selection).unwrap();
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
    let server = aw_mcp::server::ControlServer::new(control).unwrap();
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
    assert!(tools
        .iter()
        .any(|tool| tool.name == "aw_harnesses_activate"));
    for name in ["aw_observations_read", "aw_observations_watch"] {
        assert!(tools.iter().any(|tool| tool.name == name));
    }
    {
        let initial: ObservationOutcome = serde_json::from_value(
            control_result(
                client.peer(),
                "aw_observations_read",
                serde_json::json!({"target": canonical, "after": null}),
            )
            .await,
        )
        .unwrap();
        let ObservationOutcome::Snapshot {
            cursor,
            value: ObservationValue::Agent(initial),
        } = initial
        else {
            panic!("the first Agent observation must be a snapshot");
        };
        assert_eq!(initial.agent_ref.as_str(), canonical);
        for method in ["aw_observations_read", "aw_observations_watch"] {
            let mut arguments = serde_json::json!({"target": canonical, "after": cursor.as_str()});
            if method == "aw_observations_watch" {
                arguments["wait_ms"] = serde_json::json!(1);
            }
            let unchanged: ObservationOutcome =
                serde_json::from_value(control_result(client.peer(), method, arguments).await)
                    .unwrap();
            assert_eq!(
                unchanged,
                ObservationOutcome::Unchanged {
                    cursor: cursor.clone()
                }
            );
        }
        let watch = control_result(
            client.peer(),
            "aw_observations_watch",
            serde_json::json!({"target": canonical, "after": cursor.as_str(), "wait_ms": 100}),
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
        let changed: ObservationOutcome = serde_json::from_value(
            tokio::time::timeout(Duration::from_secs(3), &mut watch)
                .await
                .unwrap(),
        )
        .unwrap();
        let ObservationOutcome::Snapshot {
            cursor: changed_cursor,
            value: ObservationValue::Agent(changed),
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
    assert_eq!(
        store
            .host_harness_binding(&actor, &canonical, &canonical)
            .unwrap()
            .unwrap()
            .binding_revision,
        1
    );
    let first_turn_ref = format!("{canonical}/t:1");
    let first_running: ObservationOutcome = serde_json::from_value(
        control_result(
            client.peer(),
            "aw_observations_read",
            serde_json::json!({"target": first_turn_ref}),
        )
        .await,
    )
    .unwrap();
    let ObservationOutcome::Snapshot {
        cursor: first_running_cursor,
        value: ObservationValue::Turn(first_running),
    } = first_running
    else {
        panic!("expected original running Turn");
    };
    assert_eq!(
        first_running.observation.unwrap().status,
        aw_control::TurnStatus::Running
    );
    let first_peer = client.peer().clone();
    let first_watch_ref = first_turn_ref.clone();
    let mut completed_watch = tokio::spawn(async move {
        control_result(
            &first_peer,
            "aw_observations_watch",
            serde_json::json!({
                "target": first_watch_ref, "after": first_running_cursor, "wait_ms": 3000,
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
    let completed_change: ObservationOutcome = serde_json::from_value(
        tokio::time::timeout(Duration::from_secs(3), completed_watch)
            .await
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let ObservationOutcome::Snapshot {
        value: ObservationValue::Turn(completed_change),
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
    let completed: ObservationOutcome = serde_json::from_value(
        control_result(
            client.peer(),
            "aw_observations_read",
            serde_json::json!({"target": completed_ref, "after": null}),
        )
        .await,
    )
    .unwrap();
    let ObservationOutcome::Snapshot {
        value: ObservationValue::Turn(completed),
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

    let activated: aw_control::HarnessActivationReceipt = serde_json::from_value(
        control_result(
            client.peer(),
            "aw_harnesses_activate",
            activation_arguments.clone(),
        )
        .await,
    )
    .unwrap();
    assert_eq!(activated.binding.binding_revision.get(), 2);
    assert_eq!(activated.binding.revision, next_harness.revision);
    assert!(prompts
        .lock()
        .unwrap()
        .iter()
        .all(|prompt| prompt[0].content.contains("Original driver instructions.")));
    let fourth = send(&client, &canonical, "root-four", "fourth").await;
    tokio::time::timeout(Duration::from_secs(3), entered.notified())
        .await
        .unwrap();
    assert!(prompts.lock().unwrap()[3][0]
        .content
        .contains("Updated driver instructions."));
    let replay: aw_control::HarnessActivationReceipt = serde_json::from_value(
        control_result(client.peer(), "aw_harnesses_activate", activation_arguments).await,
    )
    .unwrap();
    assert_eq!(
        replay, activated,
        "historical replay stays observational during a Turn"
    );
    let pending = send(&client, &canonical, "root-five", "fifth").await;
    let active_ref = format!("{canonical}/t:4");
    let active: ObservationOutcome = serde_json::from_value(
        control_result(
            client.peer(),
            "aw_observations_read",
            serde_json::json!({"target": active_ref, "after": null}),
        )
        .await,
    )
    .unwrap();
    let ObservationOutcome::Snapshot { cursor, .. } = active else {
        panic!("active Turn must be observable");
    };
    let peer = client.peer().clone();
    let mut disconnected_watch = tokio::spawn(async move {
        peer.call_tool_once(
            CallToolRequestParams::new("aw_observations_watch").with_arguments(
                serde_json::json!({"target": active_ref, "after": cursor.as_str(), "wait_ms": 3000})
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
    stopped_request.expected_binding = DecimalU64::new(2);
    assert!(activator
        .activate("driver-native-stopped", &stopped_request)
        .is_err());
    assert_eq!(
        store
            .host_harness_binding(&actor, &canonical, &canonical)
            .unwrap()
            .unwrap()
            .binding_revision,
        2
    );
    assert!(service
        .operations()
        .get(&context, "root-five")
        .unwrap()
        .is_some());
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
    let server = aw_mcp::server::ControlServer::new(control).unwrap();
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
    drop(lifecycle);
    drop(service);
    drop(owner);
    drop(router);
    drop(store);
    std::fs::remove_dir_all(directory).unwrap();
}
