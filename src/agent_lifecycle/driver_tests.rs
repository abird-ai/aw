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
}

impl Provider for GatedProvider {
    fn stream<'a>(
        &'a self,
        _messages: &'a [Message],
        _model: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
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

#[tokio::test]
async fn original_root_driver_coalesces_wakes_and_detaches_without_cancelling_work() {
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
    let mut agent = Agent::builder(
        Arc::new(GatedProvider {
            calls: calls.clone(),
            entered: entered.clone(),
            release: release.clone(),
        }),
        AgentOptions::new("fixture", "model"),
    )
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
    let service = aw_host::Service::from_store(store.clone());
    let context = aw_host::CallContext::from_trusted_host(&actor, &canonical, &project).unwrap();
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
    // Starting a transport does not replay retained Queue work.
    assert_eq!(calls.load(Ordering::SeqCst), 0);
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
    let replay = send(&client, &canonical, "root-one", "first").await;
    assert_eq!(replay.request_id, first.request_id);
    assert_eq!(calls.load(Ordering::SeqCst), 3);

    let fourth = send(&client, &canonical, "root-four", "fourth").await;
    tokio::time::timeout(Duration::from_secs(3), entered.notified())
        .await
        .unwrap();
    let pending = send(&client, &canonical, "root-five", "fifth").await;
    client.cancel().await.unwrap();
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
    assert!(service
        .operations()
        .get(&context, "root-five")
        .unwrap()
        .is_some());
    drop(lifecycle);
    drop(service);
    drop(owner);
    drop(router);
    drop(store);
    std::fs::remove_dir_all(directory).unwrap();
}
