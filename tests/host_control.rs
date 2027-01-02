//! Typed stdio reaches the original Store, queue and active Turn controller.
#![cfg(all(feature = "durable", unix))]

use aw::{actor_owner, agent_jobs, headless};
use aw_agent_core::{
    Agent, AgentOptions, CancellationToken, Error, ModelCall, ModelFuture, ModelIntent,
    ModelOutput, ModelReply, PrincipalId, Provider, RequestSupport, Result, TurnRecord as Turn,
};
use aw_control::{
    AgentAdmission, AgentPermissions, AgentRef, Call, CancelJobRequest, ControlState,
    DescribeRequest, EditAgentRequest, EffectState, ErrorCode, GetAgentRequest, GetJobRequest,
    GetOperationRequest, ListAgentAccessRequest, ListAgentsRequest, OperationKey, OperationView,
    Outcome, PrincipalKind, PrincipalRef, ProjectRef, Request, RequestId, Response, ResultValue,
    SendTextRequest, SetAgentAccessRequest, SetAgentAdmissionRequest, TurnAttachment, TurnRef,
    TurnStatus,
};
use aw_host::{CallContext, Control, Service};
use aw_store::{HostOperationReceipt, QueueState, SessionBinding, SessionStore};
use aw_store_api::SessionBackend as _;
#[cfg(feature = "mcp-server")]
use std::io;
use std::{
    io::Cursor,
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Notify;

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct WaitingProvider(Arc<Notify>);
impl Provider for WaitingProvider {
    fn invoke<'a>(&'a self, _: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        Box::pin(async move {
            self.0.notify_one();
            std::future::pending().await
        })
    }
}

#[path = "host_control/model_surface.rs"]
mod model_surface;

#[path = "host_control/state_coexistence.rs"]
mod state_coexistence;

#[cfg(feature = "mcp-server")]
#[path = "host_control/tasks.rs"]
mod tasks;

/// Real journaled receiver; only the test owning `agent` can advance its Turn.
fn waiting_owner(
    store: &SessionStore,
    caller: &PrincipalId,
    session: &str,
    branch: &str,
    canonical: &str,
) -> (Agent, actor_owner::Service, Arc<Notify>) {
    let entered = Arc::new(Notify::new());
    let mut agent = Agent::builder()
        .model(
            Arc::new(WaitingProvider(entered.clone())),
            AgentOptions::new("fixture", "model"),
        )
        .build()
        .unwrap();
    let (view, journal) = store.activate(caller, session, branch).unwrap();
    agent
        .load_history(view.history, Some(Arc::new(journal)))
        .unwrap();
    agent
        .bind_execution_owner(store.agent_execution_binding(caller, canonical).unwrap())
        .unwrap();
    let owner =
        actor_owner::Service::attach_for_agent(store.clone(), session, branch, &agent).unwrap();
    (agent, owner, entered)
}

#[path = "support/attached_control.rs"]
mod attached_control;
#[cfg(feature = "client")]
use attached_control::attach;
#[cfg(feature = "mcp-server")]
use attached_control::mcp_call;
use attached_control::{lose_reply, Driver};

fn request(id: &str, call: Call, key: Option<&str>) -> Request {
    Request::new(
        RequestId::new(id).unwrap(),
        call,
        key.map(|value| OperationKey::new(value).unwrap()),
    )
    .unwrap()
}

fn serve(driver: &mut Driver, requests: &[Request]) -> Vec<Response> {
    let mut input = Vec::new();
    for request in requests {
        serde_json::to_writer(&mut input, request).unwrap();
        input.push(b'\n');
    }
    let mut output = Vec::new();
    headless::serve_stdio(driver, Cursor::new(input), &mut output, false).unwrap();
    let mut lines = output
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty());
    let hello: serde_json::Value = serde_json::from_slice(lines.next().unwrap()).unwrap();
    assert_eq!(hello["v"], 1);
    assert_eq!(hello["data"]["capabilities"]["control_v2"], true);
    lines
        .map(|line| aw_control::decode_response(line).unwrap())
        .collect()
}

fn exchange(driver: &mut Driver, id: &str, call: Call) -> Response {
    let request = request(id, call, None);
    let mut replies = serve(driver, std::slice::from_ref(&request));
    assert_eq!(replies.len(), 1);
    let response = replies.pop().unwrap();
    response.validate_for(&request).unwrap();
    response
}

fn result(response: &Response) -> &ResultValue {
    match &response.outcome {
        Outcome::Result(value) => value,
        Outcome::Error(error) => panic!("unexpected control error: {error}"),
    }
}

fn harness_definition() -> aw_control::HarnessDefinition {
    use aw_control::{
        ComponentBinding, ComponentRef, ComponentRole, HarnessDefinition, HarnessLimits,
        HarnessSetting,
    };
    let refs = [
        ComponentRole::Context,
        ComponentRole::Strategy,
        ComponentRole::Route,
        ComponentRole::Toolset,
    ]
    .map(|role| ComponentRef {
        role,
        owner: "host-fixture".into(),
        id: "default".into(),
        revision: "native-v1".into(),
        contract_version: 1,
    });
    HarnessDefinition {
        definition_schema: 1,
        tools: None,
        hooks: None,
        name: "private fixture".into(),
        instructions: vec![format!(
            "Private candidate instructions: {}",
            "x".repeat(60 * 1024)
        )],
        context: refs[0].clone(),
        strategy: refs[1].clone(),
        route: refs[2].clone(),
        toolset: refs[3].clone(),
        limits: HarnessLimits {
            max_model_rounds: 8,
            max_tool_calls: 16,
            max_children: 0,
            max_depth: 0,
            max_output_bytes: 4096,
        },
        settings: (0..3)
            .map(|index| {
                (
                    format!("note-{index}"),
                    HarnessSetting::Text("s".repeat(4096)),
                )
            })
            .collect(),
        components: refs
            .into_iter()
            .map(|component| ComponentBinding {
                component,
                dependencies: vec![],
            })
            .collect(),
    }
}

#[cfg(all(feature = "client", feature = "mcp-server"))]
#[tokio::test]
async fn created_agents_drive_their_first_selected_turn_through_shared_control() {
    use aw::agent_lifecycle::{
        fixed_creation_components, HostAgentActivation, HostAgentClose, HostAgentCreator,
        RootAgentClose,
    };
    use aw_client::{ActivationRequest, AgentSpec};
    use aw_control::{CreateAgentRequest, Method, PrepareHarnessRequest};
    use rmcp::ServiceExt;
    use serde_json::json;
    struct Probe(
        tokio::sync::mpsc::UnboundedSender<(String, String)>,
        Arc<Notify>,
    );
    impl Provider for Probe {
        fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            // ToolMode::Off must hold even when the provider advertises tool support.
            assert!(call.request().tools().is_empty());
            Box::pin(async move {
                let prompt = messages
                    .iter()
                    .find(|m| m.role == aw_agent_core::Role::System)
                    .unwrap();
                self.0
                    .send((
                        prompt.content.clone(),
                        messages.last().unwrap().content.clone(),
                    ))
                    .unwrap();
                self.1.notified().await;
                out.text("custom result")?;
                Ok(ModelReply::answer(Default::default()))
            })
        }
    }
    let temp = Temp(std::env::temp_dir().join(format!(
            "aw-create-driver-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        )));
    aw_platform::ensure_private_dir(&temp.0).unwrap();
    let store = SessionStore::open(&temp.0).unwrap();
    let caller = PrincipalId::new("local").unwrap();
    let stored = SessionBinding {
        working_directory: temp.0.clone(),
        tool_root: temp.0.clone(),
        system_prompt: "unselected".into(),
        profile_hint: "fixture".into(),
        model_hint: "model".into(),
        destination_fingerprint: "0".repeat(64),
    };
    let (s, b) = store.create(&caller, "origin", stored.clone()).unwrap();
    let child_actor =
        aw_store::stable_user_principal(&store.current_user(&caller).unwrap().user_id).unwrap();
    let address = store.agent_binding(&caller, &s.id, &b.id).unwrap();
    let project = format!(
        "/d:{}/i:{}/p:{}",
        address.domain_handle, address.identity_handle, address.project_handle
    );
    let root = AgentRef::new(format!("{project}/a:{}", address.agent_handle)).unwrap();
    let (tx, mut entered) = tokio::sync::mpsc::unbounded_channel();
    let options = AgentOptions::new("fixture", "model");
    let release = Arc::new(Notify::new());
    let seed = |actor: &PrincipalId| {
        Agent::builder()
            .model(
                Arc::new(Probe(tx.clone(), release.clone())),
                options.clone(),
            )
            .account(
                aw_agent_core::AccountDescriptor::personal(
                    "fixture",
                    actor.clone(),
                    "local",
                    ["model".into()],
                ),
                actor.clone(),
                "local",
            )
            .build()
            .unwrap()
    };
    let mut agent = seed(&caller);
    let child_selection = seed(&child_actor)
        .provider_accounts()
        .select(&child_actor, "fixture", "model")
        .unwrap();
    let selection = agent
        .provider_accounts()
        .select(&caller, "fixture", "model")
        .unwrap();
    let (view, journal) = store.activate(&caller, &s.id, &b.id).unwrap();
    agent
        .load_history(view.history, Some(Arc::new(journal)))
        .unwrap();
    agent
        .bind_execution_owner(
            store
                .agent_execution_binding(&caller, root.as_str())
                .unwrap(),
        )
        .unwrap();
    let components = fixed_creation_components();
    let base = aw_control::HarnessDefinition {
        components: components.clone().into(),
        context: components[0].component.clone(),
        strategy: components[1].component.clone(),
        route: components[2].component.clone(),
        toolset: components[3].component.clone(),
        definition_schema: 1,
        tools: None,
        name: "fixed".into(),
        instructions: vec!["Default instructions".into()],
        hooks: None,
        settings: Default::default(),
        limits: aw_control::HarnessLimits {
            max_model_rounds: 1,
            max_tool_calls: 0,
            max_children: 64,
            max_depth: 8,
            max_output_bytes: 256,
        },
    };
    let service = Service::from_store(store.clone());
    let context = CallContext::from_trusted_host(&caller, root.as_str(), &project).unwrap();
    let default = service
        .harnesses()
        .prepare(&context, "base", base.clone())
        .unwrap();
    let inventory = aw_host::FrozenComponents::new(
        components.into(),
        (selection.clone(), agent.tool_binding_authority()),
    )
    .unwrap();
    let prepared = inventory.prepare(base.clone()).unwrap().prepared.unwrap();
    service
        .harnesses()
        .bind_native(
            &context,
            root.as_str(),
            default.revision.as_str(),
            &prepared,
            &mut agent,
        )
        .unwrap();
    let owner =
        actor_owner::Service::attach_for_agent(store.clone(), &s.id, &b.id, &agent).unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), caller.clone(), 8).unwrap());
    router
        .register_live_owner(root.as_str(), owner.clone(), agent.tool_binding_authority())
        .unwrap();
    let close = Arc::new(
        RootAgentClose::new(
            store.clone(),
            caller.clone(),
            root.as_str(),
            owner,
            None,
            router.clone(),
        )
        .unwrap(),
    );
    let close = Arc::new(
        HostAgentClose::new(store.clone(), caller.clone(), close, router.clone()).unwrap(),
    );
    let driver = close.start_driver(agent, selection).unwrap();
    let activation = HostAgentActivation::new(
        store.clone(),
        child_actor.clone(),
        child_selection,
        options,
        aw_tools_adapter::LocalToolOptions::new(temp.0.clone(), aw_tools_adapter::ToolMode::Off),
        router.clone(),
    )
    .unwrap();
    #[cfg(feature = "web")]
    let activation = activation.with_session_executor(Arc::new(
        aw::session_process::SessionProcess::new(env!("CARGO_BIN_EXE_aw").into(), false).unwrap(),
    ));
    let creator = HostAgentCreator::new(
        store.clone(),
        caller.clone(),
        root.as_str(),
        stored.clone(),
        "local",
        activation.clone(),
    )
    .unwrap();
    let control = Control::new(
        service.clone(),
        caller.clone(),
        root.as_str().to_owned(),
        project.clone(),
        router.clone(),
    )
    .unwrap();

    // This pre-selection host would publish an unselected child and start its
    // worker. A selected request must not enter it, even with a valid candidate.
    struct DropsSelection(HostAgentCreator, std::sync::atomic::AtomicUsize);
    impl aw_host::AgentCreator for DropsSelection {
        fn caller(&self) -> &PrincipalId {
            self.0.caller()
        }
        fn current_agent_ref(&self) -> &str {
            self.0.current_agent_ref()
        }
        fn create(
            &self,
            key: &str,
            mut req: aw_store::AgentCreateRequest,
        ) -> Result<aw_store::AgentSnapshot> {
            self.1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            req.harness_revision = None;
            self.0.create_keyed(key, req)
        }
    }
    let legacy = Arc::new(DropsSelection(creator.clone(), Default::default()));
    let legacy_control = control.clone().with_creator(legacy.clone()).unwrap();
    assert!(!legacy_control.supports_initial_harness());
    let refuse = |key, req| {
        let response =
            legacy_control.dispatch(request("legacy", Call::AgentsCreate(req), Some(key)));
        let Outcome::Error(error) = response.outcome else {
            panic!("legacy creator accepted selection")
        };
        assert_eq!(
            (error.code, error.effect_state),
            (ErrorCode::Unsupported, EffectState::NotStarted)
        );
        assert_eq!(legacy.1.load(std::sync::atomic::Ordering::SeqCst), 0);
    };
    let rows = || service.agents().list(&context, None, None, 16).unwrap();
    let original_rows = rows();
    refuse(
        "legacy-selected",
        CreateAgentRequest {
            harness_revision: Some(default.revision.clone()),
            task: Some("never publish".into()),
            ..Default::default()
        },
    );
    assert_eq!(rows(), original_rows);
    assert!(service
        .operations()
        .get(&context, "legacy-selected")
        .unwrap()
        .is_none());

    let control = Arc::new(
        control
            .with_creator(Arc::new(
                creator.with_default_harness(default.revision.clone()),
            ))
            .unwrap()
            .with_closer(close.clone())
            .unwrap()
            .with_harness_activator(driver.harness_activator().unwrap())
            .unwrap(),
    );

    assert!(control.supports_initial_harness());
    let (mut attached, stdio) = attach(control.clone(), &root).await;
    let connect = |profile| {
        let control = control.clone();
        async move {
            let (client_io, server_io) = tokio::io::duplex(256 * 1024);
            let (r, w) = tokio::io::split(server_io);
            let serving = tokio::spawn(
                aw_mcp::server::ControlServer::with_profile(control, profile)
                    .unwrap()
                    .serve(r, w),
            );
            let mcp = rmcp::model::ClientConfig::new(
                Default::default(),
                rmcp::model::Implementation::new("aw-create", "1"),
            )
            .serve(client_io)
            .await
            .unwrap();
            (mcp, serving)
        }
    };
    let (mcp, serving) = connect(aw_mcp::server::ExportProfile::Authoring).await;
    let (inspect, inspecting) = connect(aw_mcp::server::ExportProfile::Inspect).await;
    async fn read_binding(client: &rmcp::Peer<rmcp::RoleClient>) -> aw_control::HarnessBinding {
        use rmcp::model::{ReadResourceRequestParams, ResourceContents};
        let r = client
            .read_resource(ReadResourceRequestParams::new("aw://origin/job"))
            .await
            .unwrap();
        let [ResourceContents::TextResourceContents { text, .. }] = &r.contents[..] else {
            panic!("expected origin binding")
        };
        match serde_json::from_str::<aw_control::JobSnapshot>(text).unwrap() {
            aw_control::JobSnapshot::Snapshot {
                value:
                    aw_control::JobSnapshotValue::Agent {
                        selected_harness: aw_control::HarnessSelection::Bound(binding),
                        ..
                    },
                ..
            } => binding,
            _ => panic!("expected selected harness in the origin job snapshot"),
        }
    }
    // Both transports share replayable checkpoints, keyed Event mutation and immutable candidate.
    {
        use aw_control::events::*;
        let capabilities = &attached.description().capabilities;
        for method in [
            Method::EventsRead,
            Method::EventsSubscribe,
            Method::EventsPublish,
        ] {
            assert!(capabilities.supports(method));
        }
        let inspect_tools = inspect.peer().list_all_tools().await.unwrap();
        assert!(inspect_tools
            .iter()
            .any(|tool| tool.name == "aw_events_read"));
        assert!(inspect_tools.iter().all(|tool| !matches!(
            tool.name.as_ref(),
            "aw_events_subscribe" | "aw_events_publish"
        )));
        let subject = EventSubject::from_resource_ref(root.as_str(), "#review").unwrap();
        let pattern = EventPattern::parse_absolute(subject.as_str()).unwrap();
        let mut read = ReadEventsRequest {
            subject: pattern.clone(),
            after: ReadAfter::Now,
            limit: 8,
            wait_ms: 0,
        };
        let EventReadResult::Page { next, events } =
            attached.events_read(read.clone()).await.unwrap()
        else {
            panic!("expected initial Event cursor")
        };
        assert!(events.is_empty());
        let subscription = SubscribeEventsRequest {
            subject: pattern,
            recipient_ref: root.clone(),
            enabled: true,
            once: true,
        };
        let subscribed = attached
            .events_subscribe(
                OperationKey::new("portable-watch").unwrap(),
                subscription.clone(),
            )
            .await
            .unwrap();
        assert_eq!(subscribed.value.unwrap().subscription, subscription);
        let published: aw_control::OperationReceipt<EventPublication> = serde_json::from_value(
            mcp_call(
                mcp.peer(),
                "aw_events_publish",
                json!({"operation_key":"portable-publish","subject":subject}),
            )
            .await,
        )
        .unwrap();
        let key = OperationKey::new("portable-publish").unwrap();
        let replay = attached
            .events_publish(key.clone(), PublishEventRequest { subject })
            .await
            .unwrap();
        assert_eq!(replay, published);
        assert_eq!(
            attached.operation(&key).await.unwrap().operation,
            published.value.clone().map(OperationView::EventsPublish)
        );
        read.after = ReadAfter::Checkpoint(next);
        let page: EventReadResult = serde_json::from_value(
            mcp_call(
                mcp.peer(),
                "aw_events_read",
                serde_json::to_value(&read).unwrap(),
            )
            .await,
        )
        .unwrap();
        let EventReadResult::Page { events, .. } = page else {
            panic!("expected published Event")
        };
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_rev, published.value.unwrap().event_rev);
        let disable_args = json!({
            "operation_key": "portable-unwatch",
            "recipient_ref": root,
            "enabled": false,
            "subject": subscription.subject
        });
        let removed = mcp_call(mcp.peer(), "aw_events_subscribe", disable_args).await;
        let removed: aw_control::OperationReceipt<SubscriptionUpdate> =
            serde_json::from_value(removed).unwrap();
        assert!(removed.value.unwrap().changed);
        let changes = aw_control::HarnessChanges {
            name: Some("derived fixture".into()),
            ..Default::default()
        };
        let prepare_args = json!({
            "operation_key": "derive-portable",
            "from": default.revision,
            "changes": changes
        });
        let candidate = attached
            .harnesses()
            .prepare(
                &OperationKey::new("derive-portable").unwrap(),
                aw_control::DeriveHarnessRequest {
                    from: default.revision.clone(),
                    changes,
                },
            )
            .await
            .unwrap();
        let replay: aw_control::HarnessPrepareReceipt = serde_json::from_value(
            mcp_call(mcp.peer(), "aw_harnesses_prepare", prepare_args).await,
        )
        .unwrap();
        assert_eq!(candidate.receipt, replay);
    }
    let original = read_binding(inspect.peer()).await;
    assert_eq!(original.agent_ref, root);
    assert_eq!(original.revision, default.revision);
    assert_eq!(original.binding_revision.get(), 1);
    let key = |s: &str| OperationKey::new(s).unwrap();
    let operation = |s: &str| aw_control::OperationRef {
        origin_agent_ref: root.clone(),
        operation_key: key(s),
    };
    let mut variant = base.clone();
    variant.instructions = vec!["Custom instructions".into()];
    let custom: aw_control::HarnessPrepareReceipt = serde_json::from_value(
        mcp_call(
            mcp.peer(),
            "aw_harnesses_prepare",
            json!({"operation_key":"variant","definition":variant}),
        )
        .await,
    )
    .unwrap();
    let candidate = attached
        .harnesses()
        .recover_prepare(&operation("variant"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(candidate.operation_ref, operation("variant"));
    assert_eq!(candidate.receipt, custom);
    assert_eq!(
        candidate.get(&mut attached).await.unwrap().digest,
        custom.digest
    );
    let activate =
        |target: AgentRef| ActivationRequest::next_turn(target, custom.revision.clone(), 1.into());
    let activated = attached
        .agent(&root)
        .use_harness(custom.revision.clone(), 1.into(), key("root-variant"))
        .await
        .unwrap();
    assert_eq!(read_binding(inspect.peer()).await, activated.binding);
    assert_eq!(
        attached.agent(&root).harness().await.unwrap(),
        Some(activated.binding.clone())
    );
    inspect.cancel().await.unwrap();
    inspecting.await.unwrap().unwrap();

    // Default does not inherit the root's new revision. Only a fresh Send wakes
    // this task-less child. The other child already has a committed initial task.
    let first: aw_control::AgentView = serde_json::from_value(
        mcp_call(
            mcp.peer(),
            "aw_agents_create",
            json!({"operation_key":"new-default","title":"Default reviewer"}),
        )
        .await,
    )
    .unwrap();
    let recovered = attached
        .agents()
        .recover_create(&operation("new-default"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(recovered.operation_ref, operation("new-default"));
    assert!(recovered.view.is_none());
    assert_eq!(recovered.receipt.agent_ref.as_ref(), Some(&first.agent_ref));
    assert!(recovered.receipt.initial_input.is_none());
    assert!(router
        .host_live_owner(first.agent_ref.as_str())
        .unwrap()
        .queue_list()
        .unwrap()
        .is_empty());
    let mut replay = AgentSpec::new("Reviewer").harness(candidate.revision().clone());
    replay.task = Some("park custom".into());
    let creation = attached
        .agents()
        .create(&key("new-custom"), replay.clone())
        .await
        .unwrap();
    assert_eq!(creation.operation_ref, operation("new-custom"));
    let second = creation.view.as_ref().unwrap();
    assert_eq!(creation.receipt.agent_ref.as_ref(), Some(&second.agent_ref));
    assert_ne!(first.agent_ref, second.agent_ref);
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(5), entered.recv())
            .await
            .unwrap()
            .unwrap(),
        ("Custom instructions".into(), "park custom".into())
    );
    // The custom child is inside the provider. The other child shares its physical
    // root and must retain this keyed Input until execution can start.
    let contender_key = key("contending-default");
    let contender_operation = attached.operation_ref(&contender_key);
    let contender = attached
        .agent(&first.agent_ref)
        .send("contending default", contender_key)
        .await
        .unwrap();
    let contender_turn = TurnRef::new(format!("{}/t:1", first.agent_ref)).unwrap();
    let selected_send = |child: &AgentRef, create_key, send_key| {
        control.dispatch_child_send(
            request(
                "child-send",
                Call::AgentsSend(SendTextRequest {
                    agent_ref: child.clone(),
                    text: "contending default".into(),
                    expected_revision: None,
                }),
                Some(send_key),
            ),
            &key(create_key),
        )
    };
    assert!(matches!(
        selected_send(&first.agent_ref, "new-custom", "wrong-child").outcome,
        Outcome::Error(error) if error.code == ErrorCode::PermissionDenied
            && error.effect_state == EffectState::NotStarted
    ));
    assert!(attached
        .operation(&key("wrong-child"))
        .await
        .unwrap()
        .operation
        .is_none());
    // An incapable host may refuse this attempt. The original keyed fact stays
    // available through operations.get without running either creation route.
    let fact = attached.operation(&key("new-custom")).await.unwrap();
    let Some(OperationView::AgentsCreate(publication)) = fact.operation.as_ref() else {
        panic!("expected original child publication");
    };
    let initial_id = &creation.receipt.initial_input.as_ref().unwrap().request_id;
    assert_eq!(publication.request_id, creation.receipt.request_id);
    assert_eq!(publication.agent_ref.as_ref(), Some(&second.agent_ref));
    assert_eq!(
        &publication.initial_input.as_ref().unwrap().request_id,
        initial_id
    );
    refuse("new-custom", replay.clone());
    assert_eq!(attached.operation(&key("new-custom")).await.unwrap(), fact);
    let args = json!({"operation_key":"new-custom","title":"Reviewer","task":"park custom","harness_revision":custom.revision});
    let replayed: aw_control::AgentView =
        serde_json::from_value(mcp_call(mcp.peer(), "aw_agents_create", args).await).unwrap();
    assert_eq!(replayed.agent_ref, second.agent_ref);
    assert_eq!(rows().len(), original_rows.len() + 2);
    assert!(attached
        .create(
            key("new-custom"),
            CreateAgentRequest {
                harness_revision: None,
                ..replay
            }
        )
        .await
        .is_err());
    let parked = attached
        .agent(&first.agent_ref)
        .resume_run(
            &contender_operation,
            aw_client::RunWait {
                max_reads: 2,
                poll_interval_ms: 50,
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(parked.submission.request_id, contender.request_id);
    assert_eq!(parked.submission.state, aw_control::QueueState::Pending);
    assert!(parked.submission.turn_id.is_none());
    let original_contender =
        || control.cancellable_child_turn(&key("new-default"), Some(&key("contending-default")));
    assert!(original_contender().is_err());
    // A same-text revision keeps the request ID and digest, but replaces the
    // original encrypted payload. Only general Jobs authority may see its Turn.
    let original = router
        .host_live_owner(first.agent_ref.as_str())
        .unwrap()
        .queue_fact(&contender.request_id)
        .unwrap();
    let edited = store
        .actor_queue_update(
            &child_actor,
            &original.request.session_id,
            &contender.request_id,
            original.request.writer_epoch,
            original.revision,
            "contending default",
            original.request.priority,
        )
        .unwrap();
    assert_eq!(original.payload_sha256, edited.payload_sha256);
    assert_ne!(original.payload_ref, edited.payload_ref);
    assert!(service
        .jobs()
        .get(&context, contender_turn.as_str())
        .unwrap()
        .is_none());
    for (child, revision, number) in [
        (&second.agent_ref, &custom.revision, 1),
        (&first.agent_ref, &default.revision, 2),
    ] {
        if child == &first.agent_ref {
            attached
                .send(
                    key("drive-default"),
                    SendTextRequest {
                        agent_ref: child.clone(),
                        text: "park default".into(),
                        expected_revision: None,
                    },
                )
                .await
                .unwrap();
            assert_eq!(
                tokio::time::timeout(Duration::from_secs(5), entered.recv())
                    .await
                    .unwrap()
                    .unwrap(),
                ("Default instructions".into(), "park default".into())
            );
        }
        let turn = TurnRef::new(format!("{child}/t:{number}")).unwrap();
        let aw_control::JobSnapshot::Snapshot {
            value:
                aw_control::JobSnapshotValue::Turn {
                    job,
                    admitted_harness: aw_control::HarnessSelection::Bound(pin),
                    ..
                },
            ..
        } = attached.jobs_get(turn.clone()).await.unwrap()
        else {
            panic!("expected running Turn and its admission")
        };
        assert_eq!(job.observation.unwrap().status, TurnStatus::Running);
        assert_eq!(&pin.revision, revision);
        assert_eq!(pin.binding_revision.get(), 1);
        if child == &second.agent_ref {
            release.notify_one();
        } else {
            let cancelled = mcp_call(
                mcp.peer(),
                "aw_jobs_cancel",
                json!({"operation_key":"cancel-default","ref":turn}),
            )
            .await;
            assert_eq!(cancelled["state"], "applied");
        }
        let child_owner = router.host_live_owner(child.as_str()).unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let queue = child_owner.queue_list().unwrap();
                assert_eq!(queue.len(), number);
                if queue.iter().all(|input| input.state == QueueState::Settled) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let aw_control::JobSnapshot::Snapshot {
            value: aw_control::JobSnapshotValue::Turn { job: lookup, .. },
            ..
        } = attached.jobs_get(turn.clone()).await.unwrap()
        else {
            panic!("expected Turn snapshot")
        };
        let observed = lookup.observation.as_ref().unwrap();
        if child == &second.agent_ref {
            assert_eq!(lookup.execution_ref, turn);
            assert_eq!(observed.status, TurnStatus::Completed);
            let result = observed.result.as_ref().unwrap();
            assert_eq!(result.answer, "custom result");

            let native = service
                .jobs()
                .get(&context, turn.as_str())
                .unwrap()
                .unwrap();
            assert_eq!(native.execution_ref, turn.as_str());
            assert_eq!(native.status, aw_store::TurnStatus::Completed);
            assert_eq!(json!(native.attachment), json!(observed.attachment));
            assert_eq!(
                native.provider_dispatch_unknown,
                observed.provider_dispatch_unknown
            );
            let native_result = native.result.unwrap();
            assert_eq!(native_result.answer, result.answer);
            assert_eq!(native_result.answer_truncated, result.answer_truncated);
            assert_eq!(
                native_result.needs_reconciliation,
                result.needs_reconciliation
            );

            let mcp_lookup: aw_control::JobSnapshot = serde_json::from_value(
                mcp_call(mcp.peer(), "aw_jobs_get", json!({"ref": turn})).await,
            )
            .unwrap();
            assert!(
                matches!(mcp_lookup, aw_control::JobSnapshot::Snapshot {value:aw_control::JobSnapshotValue::Turn {job, ..}, ..} if job == lookup)
            );

            // The original send wakes without a client resubmission and completes
            // on the default child's first Turn with one provider invocation.
            assert_eq!(
                tokio::time::timeout(Duration::from_secs(5), entered.recv())
                    .await
                    .unwrap()
                    .unwrap(),
                ("Default instructions".into(), "contending default".into())
            );
            // The replacement is running, even with identical text and Queue ID.
            // Its original send key cannot select it before or after settlement.
            assert_eq!(
                service
                    .jobs()
                    .get(&context, contender_turn.as_str())
                    .unwrap()
                    .unwrap()
                    .status,
                aw_store::TurnStatus::Running
            );
            assert!(control
                .sent_child_turn(&key("new-default"), &key("contending-default"))
                .is_err());
            assert!(original_contender().is_err());
            release.notify_one();
            let resumed = attached
                .agent(&first.agent_ref)
                .resume_run(&contender_operation, aw_client::RunWait::default())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(resumed.submission.request_id, contender.request_id);
            assert_eq!(resumed.submission.state, aw_control::QueueState::Settled);
            let settled = resumed.turn.unwrap();
            assert_eq!(settled.execution_ref, contender_turn);
            assert!(original_contender().is_err());
            assert_eq!(settled.observation.unwrap().status, TurnStatus::Completed);
            let denied = control.dispatch_child_turn_now(
                request(
                    "edited-child-turn",
                    Call::JobsGet(GetJobRequest {
                        target: contender_turn.clone().into(),
                        after: None,
                        wait_ms: 0,
                    }),
                    None,
                ),
                &key("new-default"),
                Some(&key("contending-default")),
            );
            assert!(matches!(
                denied.outcome, Outcome::Error(error) if error.code == ErrorCode::PermissionDenied
            ));
            for (target, prompt) in [
                (&second.agent_ref, "park custom"),
                (&first.agent_ref, "contending default"),
            ] {
                let binding = store
                    .agent_execution_binding(&caller, target.as_str())
                    .unwrap();
                let history = store
                    .read_branch_view(&child_actor, binding.session_id(), binding.branch_id())
                    .unwrap()
                    .history;
                let [original] = history.turns.as_slice() else {
                    panic!("expected one original Turn for {target}");
                };
                assert_eq!(original.prompt, prompt);
                assert_eq!(original.invocations.len(), 1);
            }

            // The origin owns the key for a run on its child.
            release.notify_one();
            let run = creation
                .bind(&mut attached)
                .unwrap()
                .unwrap()
                .run(
                    "next review",
                    &key("review-next"),
                    aw_client::RunWait::default(),
                )
                .await
                .unwrap();
            assert_eq!(run.operation_ref.origin_agent_ref, root);
            assert_eq!(run.operation_ref.operation_key, key("review-next"));
            let job = run.turn.unwrap();
            assert_eq!(
                job.execution_ref,
                TurnRef::new(format!("{}/t:2", child.as_str())).unwrap()
            );
            assert_eq!(
                control
                    .sent_child_turn(&key("new-custom"), &key("review-next"))
                    .unwrap(),
                job.execution_ref
            );
            assert!(control
                .sent_child_turn(&key("new-default"), &key("review-next"))
                .is_err());
            let finished = job.observation.unwrap();
            assert_eq!(finished.status, TurnStatus::Completed);
            assert_eq!(finished.result.unwrap().answer, "custom result");
            assert_eq!(
                entered.try_recv().unwrap(),
                ("Custom instructions".into(), "next review".into())
            );
            // A new attachment knows only the creation key. Resume the initial task
            // after a later Turn has finished on this very same child.
            let (mut fresh, fresh_server) = attach(control.clone(), &root).await;
            let original = fresh.operation_ref(&key("new-custom"));
            let restored = fresh
                .agents()
                .recover_create(&original)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(restored.receipt.agent_ref.as_ref(), Some(child));
            let initial_run = restored
                .bind(&mut fresh)
                .unwrap()
                .unwrap()
                .resume_run(
                    &original,
                    aw_client::RunWait {
                        max_reads: 2,
                        poll_interval_ms: 0,
                    },
                )
                .await
                .unwrap()
                .unwrap();
            assert_eq!(&initial_run.submission.request_id, initial_id);
            assert_eq!(initial_run.turn.as_ref(), Some(&lookup));
            assert_eq!(
                initial_run.admitted_harness,
                Some(aw_control::HarnessSelection::Bound(pin))
            );
            let receipt = fresh.operation_receipt(&original).await.unwrap().unwrap();
            assert_eq!(receipt.execution_ref.unwrap().canonical(), turn.as_str());
            let mcp_receipt: aw_control::OperationLookup = serde_json::from_value(
                mcp_call(
                    mcp.peer(),
                    "aw_operations_get",
                    json!({"operation_key":"new-custom"}),
                )
                .await,
            )
            .unwrap();
            assert_eq!(
                mcp_receipt.operation,
                Some(OperationView::AgentsCreate(restored.receipt))
            );
            drop(fresh);
            fresh_server.join().unwrap();
            assert_eq!(child_owner.queue_list().unwrap().len(), 2);
        } else {
            assert_eq!(observed.status, TurnStatus::Cancelled);
        }
        // The advertised activation capability belongs to the root, not every live child.
        assert!(attached
            .harnesses_activate(key("no-child-activate"), activate(child.clone()))
            .await
            .is_err());
        assert!(attached
            .operation(&key("no-child-activate"))
            .await
            .unwrap()
            .operation
            .is_none());
        close.close(child.as_str(), None).await.unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            while router.has_live_owner(child.as_str()).unwrap() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }
    assert!(entered.try_recv().is_err());

    let closed = attached
        .create(key("new-default"), AgentSpec::new("Default reviewer"))
        .await
        .unwrap();
    assert_eq!(closed.lifecycle, aw_control::AgentLifecycle::Closed);
    assert!(!router.has_live_owner(first.agent_ref.as_str()).unwrap());

    // Exact replay of a closed child's send reads the original receipt without waking it.
    let replay = selected_send(&first.agent_ref, "new-default", "contending-default");
    assert!(matches!(
        result(&replay), ResultValue::AgentsSend(submission)
            if submission.request_id == contender.request_id && submission.state == aw_control::QueueState::Settled
    ));
    assert!(!router.has_live_owner(first.agent_ref.as_str()).unwrap());

    // A durable candidate is not proof of installed code. Neither publication
    // nor a same-key retry may let an unbound worker take this task.
    let missing = base.route.clone();
    let mut absent = base;
    absent.repin_component(&missing, "absent").unwrap();
    let absent = attached
        .harnesses_prepare(key("missing"), PrepareHarnessRequest { definition: absent })
        .await
        .unwrap();
    let req = CreateAgentRequest {
        task: Some("must not dispatch".into()),
        harness_revision: Some(absent.revision.clone()),
        ..Default::default()
    };
    for _ in 0..2 {
        assert!(
            matches!(attached.create(key("held"), req.clone()).await, Err(aw_client::Error::Control(e)) if e.code == ErrorCode::Unavailable)
        );
    }
    let receipt = attached
        .operation_receipt(&aw_control::OperationRef {
            origin_agent_ref: root.clone(),
            operation_key: key("held"),
        })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(receipt.disposition, aw_control::Disposition::Applied);
    assert!(receipt.execution_ref.is_none());
    let Some(OperationView::AgentsCreate(fact)) = receipt.value else {
        panic!("missing original publication")
    };
    assert_eq!(fact.state, aw_control::AgentCreateState::Applied);
    let held_input = fact.initial_input.unwrap();
    assert_eq!(held_input.state, aw_control::QueueState::Pending);
    assert!(held_input.turn_id.is_none());
    let held = fact.agent_ref.unwrap();
    assert!(!router.has_live_owner(held.as_str()).unwrap());
    let refused = selected_send(&held, "held", "cold-send");
    assert!(
        matches!(refused.outcome, Outcome::Error(error) if error.effect_state == EffectState::NotStarted)
    );
    assert!(attached
        .operation(&key("cold-send"))
        .await
        .unwrap()
        .operation
        .is_none());
    assert!(!router.has_live_owner(held.as_str()).unwrap());
    let held_binding = store
        .agent_execution_binding(&caller, held.as_str())
        .unwrap();
    let initial = store
        .agent_created_initial_task(&caller, held.as_str())
        .unwrap()
        .unwrap();
    assert_eq!(held_input.request_id, initial);
    assert_eq!(
        store
            .actor_queue_fact(&child_actor, held_binding.session_id(), &initial)
            .unwrap()
            .state,
        QueueState::Pending
    );
    assert_eq!(
        attached
            .agent(&held)
            .harness()
            .await
            .unwrap()
            .unwrap()
            .revision,
        absent.revision
    );
    assert!(matches!(
        attached
            .jobs_get(TurnRef::new(format!("{}/t:1", held.as_str())).unwrap())
            .await
            .unwrap(),
        aw_control::JobSnapshot::Snapshot {
            value: aw_control::JobSnapshotValue::Turn {
                job: aw_control::JobLookup {
                    observation: None,
                    ..
                },
                ..
            },
            ..
        }
    ));
    // A nonexistent/private revision cannot publish even the child or its initial
    // binding. Task custody has its original rejection, never a task-less fallback.
    let denied = CreateAgentRequest {
        harness_revision: Some(aw_control::HarnessRevisionRef::new("not-a-candidate").unwrap()),
        ..req
    };
    assert!(
        matches!(attached.create(key("denied"), denied.clone()).await, Err(aw_client::Error::Control(e)) if e.code == ErrorCode::PermissionDenied)
    );
    let denied_creation = attached
        .agents()
        .recover_create(&operation("denied"))
        .await
        .unwrap()
        .unwrap();
    assert!(denied_creation.bind(&mut attached).unwrap().is_none());
    let fact = denied_creation.receipt;
    assert_eq!(fact.state, aw_control::AgentCreateState::Rejected);
    assert!(fact.agent_ref.is_none());
    // Rejected custody is terminal. Neither an identical retry nor removing
    // the task/revision can turn it into a new publication or provider call.
    for retry in [denied, CreateAgentRequest::default()] {
        assert!(attached.create(key("denied"), retry).await.is_err());
        assert_eq!(
            attached.operation(&key("denied")).await.unwrap().operation,
            Some(OperationView::AgentsCreate(fact.clone()))
        );
    }
    assert!(entered.try_recv().is_err());
    mcp.cancel().await.unwrap();
    serving.await.unwrap().unwrap();
    drop(attached);
    stdio.join().unwrap();
    // A creator who owns the destination Project can lose View of a shared parent.
    // Bind while visible, then withdraw that grant during a real conditional read.
    let parent_owner = PrincipalId::new("internal:fixture:shared-parent").unwrap();
    let (session, branch) = store
        .create(&parent_owner, "shared parent", stored.clone())
        .unwrap();
    let address = store
        .agent_binding(&parent_owner, &session.id, &branch.id)
        .unwrap();
    let parent_project = format!(
        "/d:{}/i:{}/p:{}",
        address.domain_handle, address.identity_handle, address.project_handle
    );
    let parent = format!("{parent_project}/a:{}", address.agent_handle);
    let readers = store
        .create_principal_group(
            &parent_owner,
            Some(&address.domain_handle),
            "Parent readers",
            std::slice::from_ref(&caller),
        )
        .unwrap();
    let grant = |permissions| {
        let revision = store.agent_get(&parent_owner, &parent).unwrap().rev;
        store
            .agent_access_set_ref(
                &parent_owner,
                &parent,
                &readers.reference,
                permissions,
                revision,
            )
            .unwrap();
    };
    grant(Some(aw_store::AgentPermissions::VIEW_ONLY));
    let creation_key = key("shared-child");
    let child = store
        .host_agent_create(
            &caller,
            &parent,
            creation_key.as_str(),
            &aw_store::AgentCreateContext {
                current_project_ref: parent_project.clone(),
                current_agent_ref: Some(parent.clone()),
                binding: stored,
                auto_sandbox_ref: None,
                request_id: None,
                execution_site: "local".into(),
            },
            aw_store::AgentCreateRequest {
                project: Some(project.clone()),
                sandbox: aw_store::AgentSandboxSelection::Existing(
                    store
                        .agent_get(&caller, root.as_str())
                        .unwrap()
                        .sandbox_ref
                        .unwrap(),
                ),
                task: Some("shared parent task".into()),
                ..Default::default()
            },
        )
        .unwrap();
    let control = Control::new(
        service,
        caller.clone(),
        parent.clone(),
        parent_project,
        router.clone(),
    )
    .unwrap();
    // The broader constructor can explicitly publish into another Project.
    // Its original initial task remains observable under its existing authority.
    assert!(matches!(
        control.created_child(&creation_key),
        Err(error) if error.code == ErrorCode::PermissionDenied
    ));
    assert!(control.created_turn(&creation_key).is_err());
    release.notify_one();
    let worker = activation.activate(&child.canonical_ref).unwrap().unwrap();
    let turn = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Ok(turn) = control.created_turn(&creation_key) {
                break turn;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    worker.close().unwrap();
    assert!(control.cancellable_child_turn(&creation_key, None).is_err());
    let get = |target: TurnRef, after, wait_ms| {
        request(
            "child-turn",
            Call::JobsGet(GetJobRequest {
                target: target.into(),
                after,
                wait_ms,
            }),
            None,
        )
    };
    for (target, key) in [
        (turn.clone(), key("guessed")),
        (
            TurnRef::new(format!("{}/t:2", child.canonical_ref)).unwrap(),
            creation_key.clone(),
        ),
        (
            TurnRef::new(format!("{}/t:1", second.agent_ref)).unwrap(),
            creation_key.clone(),
        ),
    ] {
        let result = control
            .dispatch_created_turn(get(target, None, 0), &key)
            .await;
        assert!(
            matches!(result.outcome, Outcome::Error(error) if error.code == ErrorCode::PermissionDenied)
        );
    }
    let baseline = control
        .dispatch_created_turn(get(turn.clone(), None, 0), &creation_key)
        .await;
    let ResultValue::JobsGet(aw_control::JobSnapshot::Snapshot { version, .. }) = result(&baseline)
    else {
        panic!("expected initial child Turn snapshot")
    };
    let (watched, ()) = tokio::join!(biased;
        control.dispatch_created_turn(get(turn, Some(version.clone()), 250), &creation_key),
        async { grant(None) }
    );
    assert!(
        matches!(watched.outcome, Outcome::Error(error) if error.code == ErrorCode::PermissionDenied)
    );
    assert!(store.agent_get(&caller, &child.canonical_ref).is_ok());
    assert!(control.created_turn(&creation_key).is_err());
    driver.shutdown().unwrap();
}

#[tokio::test]
async fn stdio_reconnect_replays_original_queue_and_cancels_exact_running_turn() {
    let temp = Temp(std::env::temp_dir().join(format!(
        "aw-host-control-{}-{}",
        std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    )));
    aw_platform::ensure_private_dir(&temp.0).unwrap();
    let store = SessionStore::open(&temp.0).unwrap();
    let caller = PrincipalId::new("local").unwrap();
    let stored_binding = SessionBinding {
        working_directory: temp.0.clone(),
        tool_root: temp.0.clone(),
        system_prompt: "system".into(),
        profile_hint: "fixture".into(),
        model_hint: "model".into(),
        destination_fingerprint: "0".repeat(64),
    };
    let (session, branch) = store
        .create(&caller, "typed control", stored_binding.clone())
        .unwrap();
    let binding = store
        .agent_binding(&caller, &session.id, &branch.id)
        .unwrap();
    let project = format!(
        "/d:{}/i:{}/p:{}",
        binding.domain_handle, binding.identity_handle, binding.project_handle
    );
    let canonical = format!("{project}/a:{}", binding.agent_handle);
    let agent_ref = AgentRef::new(canonical.clone()).unwrap();
    let turn_ref = TurnRef::new(format!("{canonical}/t:1")).unwrap();
    let (mut agent, owner, entered) =
        waiting_owner(&store, &caller, &session.id, &branch.id, &canonical);
    let router = Arc::new(agent_jobs::Router::new(store.clone(), caller.clone(), 8).unwrap());
    router
        .register_live_owner(&canonical, owner.clone(), agent.tool_binding_authority())
        .unwrap();
    let service = Service::from_store(store.clone());
    let context = CallContext::from_trusted_host(&caller, &canonical, &project).unwrap();
    let native = service.agents().get(&context, &canonical).unwrap();
    let request_stop = CancellationToken::new();
    let credits = Arc::new(tokio::sync::Semaphore::new(512));
    let budget = credits.clone();
    let control = Arc::new(
        Control::new(
            Service::from_store(store.clone()),
            caller.clone(),
            canonical.clone(),
            project.clone(),
            router.clone(),
        )
        .unwrap()
        .with_request_limits(
            request_stop.clone(),
            tokio::time::Instant::now() + Duration::from_secs(120),
            Arc::new(move || {
                budget
                    .try_acquire()
                    .map(|p| p.forget())
                    .map_err(|_| Error::Limit("request budget exhausted"))
            }),
        )
        .unwrap(),
    );
    let mut driver = Driver(control.clone());
    let send = SendTextRequest {
        agent_ref: agent_ref.clone(),
        text: "one original queue entry".into(),
        expected_revision: Some(native.rev.into()),
    };
    let first = [
        request("describe", Call::SystemDescribe(DescribeRequest {}), None),
        request(
            "get",
            Call::AgentsGet(GetAgentRequest {
                agent_ref: agent_ref.clone(),
            }),
            None,
        ),
    ];
    let replies = serve(&mut driver, &first);
    assert_eq!(replies.len(), first.len());
    assert_eq!(credits.available_permits(), 512 - first.len());
    for (reply, request) in replies.iter().zip(&first) {
        reply.validate_for(request).unwrap();
    }
    let ResultValue::SystemDescribe(description) = result(&replies[0]) else {
        panic!()
    };
    assert_eq!(description.origin_agent_ref, agent_ref);
    assert!(!description
        .capabilities
        .supports(aw_control::Method::HarnessesActivate));
    assert!(!description
        .capabilities
        .supports(aw_control::Method::AgentsCreate));
    assert!(!description
        .capabilities
        .supports(aw_control::Method::AgentsClose));
    let unsupported_close = control
        .dispatch_async(request(
            "close-without-capability",
            Call::AgentsClose(aw_control::CloseAgentRequest {
                agent_ref: agent_ref.clone(),
                expected_revision: native.rev.into(),
            }),
            None,
        ))
        .await;
    assert!(matches!(unsupported_close.outcome,
        Outcome::Error(error) if error.code == ErrorCode::Unsupported
            && error.effect_state == EffectState::NotStarted
    ));
    assert_eq!(
        store.agent_get(&caller, &canonical).unwrap().lifecycle,
        aw_store::AgentLifecycle::Open,
    );
    let unsupported = control.dispatch(request(
        "create-without-capability",
        Call::AgentsCreate(aw_control::CreateAgentRequest::default()),
        Some("unsupported-create"),
    ));
    let Outcome::Error(unsupported) = unsupported.outcome else {
        panic!()
    };
    assert_eq!(unsupported.code, aw_control::ErrorCode::Unsupported);
    assert_eq!(
        unsupported.effect_state,
        aw_control::EffectState::NotStarted
    );
    assert!(service
        .operations()
        .get(&context, "unsupported-create")
        .unwrap()
        .is_none());

    let ResultValue::AgentsGet(snapshot) = result(&replies[1]) else {
        panic!()
    };
    assert_eq!(snapshot.revision.get(), native.rev);
    assert_eq!(snapshot.title, native.title);
    assert!(owner.queue_list().unwrap().is_empty());

    // Candidate preparation uses original operation custody without entering
    // execution. Its encrypted payload crosses the existing 64 KiB vault limit.
    let candidate_definition = harness_definition();
    assert!(
        candidate_definition
            .clone()
            .normalize()
            .unwrap()
            .canonical_json()
            .unwrap()
            .len()
            > 64 * 1024
    );
    let candidate_prepare = aw_control::PrepareHarnessRequest {
        definition: candidate_definition.clone(),
    };
    let candidate_request = request(
        "candidate-lost",
        Call::HarnessesPrepare(Box::new(candidate_prepare.clone())),
        Some("harness-candidate"),
    );
    lose_reply(&mut driver, &candidate_request);
    let recovered_candidate = exchange(
        &mut driver,
        "candidate-recovery",
        Call::OperationsGet(GetOperationRequest {
            operation_key: OperationKey::new("harness-candidate").unwrap(),
        }),
    );
    let ResultValue::OperationsGet(recovered_candidate) = result(&recovered_candidate) else {
        panic!()
    };
    let Some(OperationView::HarnessesPrepare(candidate_receipt)) = &recovered_candidate.operation
    else {
        panic!()
    };
    let candidate_receipt = candidate_receipt.clone();
    assert_eq!(candidate_receipt.scope_agent_ref, agent_ref);
    let unsupported_activation = control.dispatch(request(
        "activate-without-capability",
        Call::HarnessesActivate(aw_control::ActivateHarnessRequest {
            agent_ref: agent_ref.clone(),
            revision: candidate_receipt.revision.clone(),
            expected_binding: 1.into(),
            boundary: aw_control::HarnessActivationBoundary::NextTurn,
        }),
        Some("unsupported-activation"),
    ));
    assert!(matches!(unsupported_activation.outcome,
        Outcome::Error(error) if error.code == ErrorCode::Unsupported
            && error.effect_state == EffectState::NotStarted
    ));
    assert!(service
        .operations()
        .get(&context, "unsupported-activation")
        .unwrap()
        .is_none());
    let candidate_replay = serve(&mut driver, std::slice::from_ref(&candidate_request));
    assert_eq!(
        result(&candidate_replay[0]),
        &ResultValue::HarnessesPrepare(candidate_receipt.clone())
    );
    let candidate_view = service
        .harnesses()
        .get(&context, candidate_receipt.revision.as_str())
        .unwrap();
    assert_eq!(
        candidate_view.definition,
        candidate_definition
            .clone()
            .normalize()
            .unwrap()
            .into_definition()
    );
    assert_eq!(candidate_view.digest, candidate_receipt.digest);
    let local_variant = service
        .harnesses()
        .fork(
            &context,
            candidate_receipt.revision.as_str(),
            Some("local variant"),
        )
        .unwrap();
    assert_eq!(local_variant.name, "local variant");
    assert!(service
        .harnesses()
        .diff(
            &context,
            candidate_receipt.revision.as_str(),
            candidate_receipt.revision.as_str()
        )
        .unwrap()
        .is_empty());
    assert!(owner.queue_list().unwrap().is_empty());
    assert!(owner.controls().unwrap().is_empty());

    // The actual adapter fails to write its reply after the original owner has
    // durably accepted the send. No successful wire receipt reaches this client.
    let first_send = request(
        "transport-1",
        Call::AgentsSend(send.clone()),
        Some("durable-send"),
    );
    lose_reply(&mut driver, &first_send);
    let queued = owner.queue_list().unwrap();
    assert_eq!(queued.len(), 1);
    let accepted = aw_store::ActorQueueView::from(&queued[0]);
    assert_eq!(accepted.state, QueueState::Pending);
    assert_eq!(accepted.turn_id, None);

    // Lost-reply recovery observes original custody without a live route or
    // re-submitting the mutation. Pending queue acceptance has no Turn yet.
    router.clear_live_owner(&canonical).unwrap();
    let native_pending = service
        .operations()
        .get(&context, "durable-send")
        .unwrap()
        .unwrap();
    let HostOperationReceipt::Send {
        agent_ref: observed_ref,
        receipt: native_pending,
    } = native_pending
    else {
        panic!()
    };
    assert_eq!(observed_ref, canonical);
    assert_eq!(native_pending, accepted);
    let pending_request = request(
        "observe-pending",
        Call::OperationsGet(GetOperationRequest {
            operation_key: OperationKey::new("durable-send").unwrap(),
        }),
        None,
    );
    let pending = serve(&mut driver, std::slice::from_ref(&pending_request));
    pending[0].validate_for(&pending_request).unwrap();
    let ResultValue::OperationsGet(pending) = result(&pending[0]) else {
        panic!()
    };
    assert_eq!(pending.operation_key.as_str(), "durable-send");
    let Some(OperationView::AgentsSend(observed)) = &pending.operation else {
        panic!()
    };
    assert_eq!(observed.agent_ref, agent_ref);
    assert_eq!(observed.receipt.request_id, accepted.request_id);
    assert_eq!(observed.receipt.state, aw_control::QueueState::Pending);
    assert_eq!(observed.receipt.turn_id, None);
    #[cfg(feature = "client")]
    let lost_send = aw_control::OperationRef {
        origin_agent_ref: agent_ref.clone(),
        operation_key: pending.operation_key.clone(),
    };
    #[cfg(feature = "client")]
    {
        let (mut client, server) = attach(control.clone(), &agent_ref).await;
        let run = client
            .agent(&agent_ref)
            .resume_run(
                &lost_send,
                aw_client::RunWait {
                    max_reads: 1,
                    poll_interval_ms: 0,
                },
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(run.operation_ref, lost_send);
        assert_eq!(run.submission, observed.receipt);
        assert!(run.turn.is_none());
        drop(client);
        server.join().unwrap();
    }
    assert_eq!(owner.queue_list().unwrap().len(), 1);
    assert!(owner.controls().unwrap().is_empty());

    // A pending send is not an admitted Turn. Observation reads the original
    // run journal without allocating a Turn or needing its live runtime route.
    assert!(service
        .jobs()
        .get(&context, turn_ref.as_str())
        .unwrap()
        .is_none());
    let unallocated_request = request(
        "observe-unallocated-turn",
        Call::JobsGet(turn_ref.clone().into()),
        None,
    );
    let unallocated = serve(&mut driver, std::slice::from_ref(&unallocated_request));
    unallocated[0].validate_for(&unallocated_request).unwrap();
    let ResultValue::JobsGet(aw_control::JobSnapshot::Snapshot {
        value: aw_control::JobSnapshotValue::Turn {
            job: unallocated, ..
        },
        ..
    }) = result(&unallocated[0])
    else {
        panic!()
    };
    assert_eq!(unallocated.execution_ref, turn_ref);
    assert!(unallocated.observation.is_none());
    assert_eq!(owner.queue_list().unwrap().len(), 1);

    // Reconnect changes the transport ID, never the durable operation key.
    // The root queue is driven by its original owner, not a transport executor.
    router
        .register_live_owner(&canonical, owner.clone(), agent.tool_binding_authority())
        .unwrap();
    owner.admit_next_queued(&agent).unwrap().unwrap();
    let running_owner = owner.clone();
    let running = tokio::spawn(async move {
        running_owner
            .run_once_with_cancel(&mut agent, CancellationToken::new(), |_| Ok(()))
            .await
    });
    tokio::time::timeout(Duration::from_secs(3), entered.notified())
        .await
        .unwrap();

    let native_running = service
        .jobs()
        .get(&context, turn_ref.as_str())
        .unwrap()
        .unwrap();
    assert_eq!(native_running.execution_ref, turn_ref.as_str());
    assert_eq!(native_running.status, aw_store::TurnStatus::Running);
    assert_eq!(native_running.attachment, aw_store::TurnAttachment::Pending);
    // The original journal says provider_started, not terminal unknown. A
    // Running status still makes clear that the provider has not settled.
    assert!(!native_running.provider_dispatch_unknown);
    assert!(native_running.result.is_none());
    let running_request = request(
        "observe-running-turn",
        Call::JobsGet(turn_ref.clone().into()),
        None,
    );
    let running_observation = serve(&mut driver, std::slice::from_ref(&running_request));
    running_observation[0]
        .validate_for(&running_request)
        .unwrap();
    let ResultValue::JobsGet(aw_control::JobSnapshot::Snapshot {
        value:
            aw_control::JobSnapshotValue::Turn {
                job: running_observation,
                ..
            },
        ..
    }) = result(&running_observation[0])
    else {
        panic!()
    };
    assert_eq!(running_observation.execution_ref, turn_ref);
    let running_observation = running_observation.observation.as_ref().unwrap();
    assert_eq!(running_observation.status, TurnStatus::Running);
    assert_eq!(running_observation.attachment, TurnAttachment::Pending);
    assert_eq!(
        running_observation.provider_dispatch_unknown,
        native_running.provider_dispatch_unknown
    );
    assert!(running_observation.result.is_none());
    assert!(owner.controls().unwrap().is_empty());

    // State changes operate on the same Agent while its original provider is
    // blocked. They must neither retarget nor cancel that admitted Turn.
    let peer = store
        .agent_create(
            &caller,
            &aw_store::AgentCreateContext {
                current_project_ref: project.clone(),
                current_agent_ref: Some(canonical.clone()),
                binding: stored_binding.clone(),
                auto_sandbox_ref: native.sandbox_ref.clone(),
                request_id: None,
                execution_site: "local".into(),
            },
            aw_store::AgentCreateRequest {
                title: Some("listed peer".into()),
                ..Default::default()
            },
        )
        .unwrap();
    let project_ref = ProjectRef::new(project.clone()).unwrap();
    let page = exchange(
        &mut driver,
        "list-first",
        Call::AgentsList(ListAgentsRequest {
            project_ref: project_ref.clone(),
            after: None,
            limit: 1,
        }),
    );
    let ResultValue::AgentsList(page) = result(&page) else {
        panic!()
    };
    assert_eq!(page.project_ref, project_ref);
    assert_eq!(page.agents.len(), 1);
    let cursor = page.next_after.clone().unwrap();
    assert_eq!(cursor, page.agents[0].agent_ref);
    let remaining = exchange(
        &mut driver,
        "list-rest",
        Call::AgentsList(ListAgentsRequest {
            project_ref: project_ref.clone(),
            after: Some(cursor),
            limit: 8,
        }),
    );
    let ResultValue::AgentsList(remaining) = result(&remaining) else {
        panic!()
    };
    assert!(remaining.next_after.is_none());
    let mut listed = page
        .agents
        .iter()
        .chain(&remaining.agents)
        .map(|value| value.agent_ref.as_str())
        .collect::<Vec<_>>();
    listed.sort_unstable();
    let mut expected = vec![canonical.as_str(), peer.canonical_ref.as_str()];
    expected.sort_unstable();
    assert_eq!(listed, expected);

    let before_edit = service.agents().get(&context, &canonical).unwrap();
    let edit_request = EditAgentRequest {
        agent_ref: agent_ref.clone(),
        expected_revision: before_edit.rev.into(),
        title: "live programmable title".into(),
    };
    let edited = exchange(&mut driver, "edit", Call::AgentsEdit(edit_request.clone()));
    let ResultValue::AgentsEdit(edited) = result(&edited) else {
        panic!()
    };
    assert_eq!(edited.title, edit_request.title);
    assert_eq!(edited.active_turn.unwrap().get(), 1);
    let stale = exchange(&mut driver, "edit-stale", Call::AgentsEdit(edit_request));
    let Outcome::Error(stale) = stale.outcome else {
        panic!()
    };
    assert_eq!(stale.code, ErrorCode::Conflict);
    assert_eq!(stale.effect_state, EffectState::Unknown);
    assert_eq!(
        service.agents().get(&context, &canonical).unwrap().rev,
        edited.revision.get()
    );

    let held = exchange(
        &mut driver,
        "hold",
        Call::AgentsAdmission(SetAgentAdmissionRequest {
            agent_ref: agent_ref.clone(),
            expected_revision: edited.revision,
            state: AgentAdmission::Held,
        }),
    );
    let ResultValue::AgentsAdmission(held) = result(&held) else {
        panic!()
    };
    assert_eq!(held.admission, AgentAdmission::Held);
    assert_eq!(held.active_turn.unwrap().get(), 1);
    let opened = exchange(
        &mut driver,
        "open",
        Call::AgentsAdmission(SetAgentAdmissionRequest {
            agent_ref: agent_ref.clone(),
            expected_revision: held.revision,
            state: AgentAdmission::Open,
        }),
    );
    let ResultValue::AgentsAdmission(opened) = result(&opened) else {
        panic!()
    };
    assert_eq!(opened.admission, AgentAdmission::Open);
    assert_eq!(opened.active_turn.unwrap().get(), 1);

    // A real guest has its own visible origin. Grant and revoke access through
    // the same control surface, then check retained target and origin bindings.
    let guest = PrincipalId::new("internal:fixture:control-guest").unwrap();
    let (guest_session, guest_branch) = store
        .create(&guest, "guest origin", stored_binding)
        .unwrap();
    let guest_binding = store
        .agent_binding(&guest, &guest_session.id, &guest_branch.id)
        .unwrap();
    let guest_project = format!(
        "/d:{}/i:{}/p:{}",
        guest_binding.domain_handle, guest_binding.identity_handle, guest_binding.project_handle
    );
    let guest_ref = format!("{guest_project}/a:{}", guest_binding.agent_handle);
    let guest_agent_ref = AgentRef::new(guest_ref.clone()).unwrap();
    let group = store
        .create_principal_group(
            &caller,
            None,
            "control state readers",
            std::slice::from_ref(&guest),
        )
        .unwrap();
    let principal_ref = PrincipalRef::new(group.reference.clone()).unwrap();
    let granted = exchange(
        &mut driver,
        "grant",
        Call::AgentsAccessSet(SetAgentAccessRequest {
            agent_ref: agent_ref.clone(),
            expected_revision: opened.revision,
            principal_ref: principal_ref.clone(),
            permissions: Some(AgentPermissions {
                view: true,
                contribute: false,
                submit: false,
                control: false,
                derive: false,
                share: false,
                manage: true,
            }),
        }),
    );
    let ResultValue::AgentsAccessSet(granted) = result(&granted) else {
        panic!()
    };
    let access = exchange(
        &mut driver,
        "access",
        Call::AgentsAccessList(ListAgentAccessRequest {
            agent_ref: agent_ref.clone(),
        }),
    );
    let ResultValue::AgentsAccessList(access) = result(&access) else {
        panic!()
    };
    assert_eq!(access.agent_ref, agent_ref);
    assert_eq!(access.revision, granted.revision);
    assert!(access.permissions.manage);
    let grant = access
        .entries
        .iter()
        .find(|entry| entry.principal_ref == principal_ref)
        .unwrap();
    assert_eq!(grant.kind, PrincipalKind::Group);
    assert!(grant.permissions.view && grant.permissions.manage);

    let mut guest_driver = Driver(Arc::new(
        Control::new(
            service.clone(),
            guest.clone(),
            guest_ref.clone(),
            guest_project,
            router.clone(),
        )
        .unwrap(),
    ));
    let mut retained_origin_driver = Driver(Arc::new(
        Control::new(
            service.clone(),
            guest.clone(),
            canonical.clone(),
            project.clone(),
            router.clone(),
        )
        .unwrap(),
    ));
    let visible = exchange(
        &mut guest_driver,
        "guest-visible",
        Call::AgentsAccessList(ListAgentAccessRequest {
            agent_ref: agent_ref.clone(),
        }),
    );
    assert!(matches!(result(&visible), ResultValue::AgentsAccessList(_)));
    let revoked = exchange(
        &mut driver,
        "revoke",
        Call::AgentsAccessSet(SetAgentAccessRequest {
            agent_ref: agent_ref.clone(),
            expected_revision: granted.revision,
            principal_ref,
            permissions: None,
        }),
    );
    let ResultValue::AgentsAccessSet(revoked) = result(&revoked) else {
        panic!()
    };
    let denied_target = exchange(
        &mut guest_driver,
        "denied-target",
        Call::AgentsEdit(EditAgentRequest {
            agent_ref: agent_ref.clone(),
            expected_revision: revoked.revision,
            title: "must not be written".into(),
        }),
    );
    let Outcome::Error(denied_target) = denied_target.outcome else {
        panic!()
    };
    assert_eq!(denied_target.code, ErrorCode::PermissionDenied);
    assert_eq!(denied_target.effect_state, EffectState::Unknown);
    let guest_before = store.agent_get(&guest, &guest_ref).unwrap();
    let denied_origin = exchange(
        &mut retained_origin_driver,
        "denied-origin",
        Call::AgentsEdit(EditAgentRequest {
            agent_ref: guest_agent_ref,
            expected_revision: guest_before.rev.into(),
            title: "must not cross revoked origin".into(),
        }),
    );
    let Outcome::Error(denied_origin) = denied_origin.outcome else {
        panic!()
    };
    assert_eq!(denied_origin.code, ErrorCode::PermissionDenied);
    assert_eq!(denied_origin.effect_state, EffectState::Unknown);
    assert_eq!(
        store.agent_get(&guest, &guest_ref).unwrap().rev,
        guest_before.rev
    );
    let current = service.agents().get(&context, &canonical).unwrap();
    assert_eq!(current.rev, revoked.revision.get());
    assert_eq!(current.title, "live programmable title");
    assert_eq!(current.active_turn, Some(1));
    assert_eq!(
        service
            .jobs()
            .get(&context, turn_ref.as_str())
            .unwrap()
            .unwrap()
            .status,
        aw_store::TurnStatus::Running
    );
    assert_eq!(owner.queue_list().unwrap().len(), 1);
    assert!(owner.controls().unwrap().is_empty());

    let cancel = CancelJobRequest {
        target: turn_ref.clone().into(),
        expected_revision: None,
    };
    #[cfg(feature = "mcp-server")]
    let (client, serving, mcp_cancel) = {
        use rmcp::{ClientLifecycleMode, ClientServiceExt};
        let (client_io, server_io) = tokio::io::duplex(256 * 1024);
        let (reader, writer) = tokio::io::split(server_io);
        let server = aw_mcp::server::ControlServer::with_profile(
            control.clone(),
            aw_mcp::server::ExportProfile::Authoring,
        )
        .unwrap();
        let serving = tokio::spawn(server.serve(reader, writer));
        let client = rmcp::model::ClientConfig::new(
            Default::default(),
            rmcp::model::Implementation::new("aw-input-fixture", "1"),
        )
        .with_protocol_version(rmcp::model::ProtocolVersion::V_2026_07_28)
        .serve_with_lifecycle(
            client_io,
            ClientLifecycleMode::Discover {
                preferred_versions: vec![rmcp::model::ProtocolVersion::V_2026_07_28],
            },
        )
        .await
        .unwrap();
        let mut args = serde_json::to_value(&cancel).unwrap();
        args["operation_key"] = "durable-cancel".into();
        let receipt: aw_control::CancelReceipt =
            serde_json::from_value(mcp_call(client.peer(), "aw_jobs_cancel", args).await).unwrap();
        (client, serving, receipt)
    };
    let second = [
        request(
            "transport-2",
            Call::AgentsSend(send.clone()),
            Some("durable-send"),
        ),
        // A connection duplicate must not reach a fresh durable mutation.
        request(
            "transport-2",
            Call::AgentsSend(send.clone()),
            Some("never-dispatched"),
        ),
        request(
            "cancel",
            Call::JobsCancel(cancel.clone()),
            Some("durable-cancel"),
        ),
    ];
    let replies = serve(&mut driver, &second);
    let ResultValue::AgentsSend(replayed) = result(&replies[0]) else {
        panic!()
    };
    assert_eq!(replayed.request_id, accepted.request_id);
    assert_eq!(replayed.turn_id.unwrap().get(), 1);
    let Outcome::Error(duplicate) = &replies[1].outcome else {
        panic!()
    };
    assert_eq!(duplicate.code, ErrorCode::InvalidArgument);
    assert_eq!(duplicate.effect_state, EffectState::NotStarted);
    let ResultValue::JobsCancel(cancelled) = result(&replies[2]) else {
        panic!()
    };
    #[cfg(feature = "mcp-server")]
    assert_eq!(cancelled, &mcp_cancel);
    assert_eq!(cancelled.state, ControlState::Applied);
    assert_eq!(cancelled.target.as_str(), turn_ref.as_str());
    let turn = tokio::time::timeout(Duration::from_secs(3), running)
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(turn.outcome, aw_agent_core::Outcome::Cancelled);
    assert_eq!(owner.queue_list().unwrap().len(), 1);
    assert_eq!(
        owner.queue_fact(&accepted.request_id).unwrap().state,
        QueueState::Settled
    );
    assert_eq!(owner.controls().unwrap().len(), 1);

    // Staged Inputs share bounded inspection and original keyed custody.
    // Large payloads are read in revision-checked windows, never copied into
    // whole-plan or mutation responses.
    let plan = exchange(
        &mut driver,
        "input-plan",
        Call::InputsList(aw_control::ListInputsRequest {
            agent_ref: agent_ref.clone(),
        }),
    );
    let ResultValue::InputsList(plan) = result(&plan) else {
        panic!()
    };
    let large_text = "☃".repeat(12_000);
    let add_request = request(
        "input-add",
        Call::InputsAdd(aw_control::AddInputsRequest {
            agent_ref: agent_ref.clone(),
            expected_revision: plan.revision,
            items: vec![
                aw_control::InputAdd {
                    text: large_text.clone(),
                    intent: aw_control::InputIntent::Followup { after: None },
                    before: None,
                    after: None,
                },
                aw_control::InputAdd {
                    text: "edit then delete".into(),
                    intent: aw_control::InputIntent::Followup { after: None },
                    before: None,
                    after: None,
                },
            ],
        }),
        Some("input-add-key"),
    );
    let added = serve(&mut driver, std::slice::from_ref(&add_request));
    let ResultValue::InputsAdd(added) = result(&added[0]) else {
        panic!()
    };
    let original_add = added.clone();
    assert_eq!(added.input_ids.len(), 2);
    let input_id = added.input_ids[0].clone();
    let edited_id = added.input_ids[1].clone();
    let plan_revision = added.resulting_revision.unwrap();
    let metadata = exchange(
        &mut driver,
        "input-metadata",
        Call::InputsList(aw_control::ListInputsRequest {
            agent_ref: agent_ref.clone(),
        }),
    );
    assert!(serde_json::to_vec(&metadata).unwrap().len() < 4096);
    // Metadata needs no vault access; a text read never recreates a missing key.
    let master = temp.0.join("secrets/master.key");
    let held_master = temp.0.join("secrets/fixture-held-master.key");
    std::fs::rename(&master, &held_master).unwrap();
    let metadata_without_key = exchange(
        &mut driver,
        "input-metadata-no-key",
        Call::InputsList(aw_control::ListInputsRequest {
            agent_ref: agent_ref.clone(),
        }),
    );
    assert!(
        matches!(result(&metadata_without_key), ResultValue::InputsList(plan) if plan.items.len() == 2)
    );
    let unavailable = exchange(
        &mut driver,
        "input-read-no-key",
        Call::InputsRead(aw_control::ReadInputRequest {
            agent_ref: agent_ref.clone(),
            id: input_id.clone(),
            expected_revision: plan_revision,
            offset: 0,
            limit: 4,
        }),
    );
    assert!(matches!(unavailable.outcome, Outcome::Error(_)));
    assert!(!master.exists());
    std::fs::rename(&held_master, &master).unwrap();
    let mut recovered = String::new();
    let mut offset = 0;
    loop {
        let read = exchange(
            &mut driver,
            "input-read",
            Call::InputsRead(aw_control::ReadInputRequest {
                agent_ref: agent_ref.clone(),
                id: input_id.clone(),
                expected_revision: plan_revision,
                offset,
                limit: aw_control::MAX_INPUT_READ_BYTES,
            }),
        );
        let ResultValue::InputsRead(chunk) = result(&read) else {
            panic!()
        };
        assert!(chunk.text.len() <= aw_control::MAX_INPUT_READ_BYTES as usize);
        recovered.push_str(&chunk.text);
        match chunk.next_offset {
            Some(next) => offset = next,
            None => break,
        }
    }
    assert_eq!(recovered, large_text);
    let invalid_boundary = exchange(
        &mut driver,
        "input-boundary",
        Call::InputsRead(aw_control::ReadInputRequest {
            agent_ref: agent_ref.clone(),
            id: input_id.clone(),
            expected_revision: plan_revision,
            offset: 1,
            limit: 4,
        }),
    );
    assert!(matches!(invalid_boundary.outcome, Outcome::Error(_)));
    let edit_request = request(
        "input-edit",
        Call::InputsEdit(aw_control::EditInputRequest {
            agent_ref: agent_ref.clone(),
            id: edited_id.clone(),
            expected_revision: plan_revision,
            edit: aw_control::InputEdit {
                text: Some("edited".into()),
                intent: None,
                before: None,
                after: None,
            },
        }),
        Some("input-edit-key"),
    );
    let edited = serve(&mut driver, std::slice::from_ref(&edit_request));
    let ResultValue::InputsEdit(edited) = result(&edited[0]) else {
        panic!()
    };
    let edit_revision = edited.resulting_revision.unwrap();
    let stale_read = exchange(
        &mut driver,
        "input-stale",
        Call::InputsRead(aw_control::ReadInputRequest {
            agent_ref: agent_ref.clone(),
            id: input_id.clone(),
            expected_revision: plan_revision,
            offset: 0,
            limit: 4,
        }),
    );
    assert!(
        matches!(stale_read.outcome, Outcome::Error(error) if error.code == ErrorCode::Conflict)
    );
    let replayed_add = serve(&mut driver, std::slice::from_ref(&add_request));
    assert_eq!(
        result(&replayed_add[0]),
        &ResultValue::InputsAdd(original_add.clone())
    );
    let key_collision = control.dispatch(request(
        "input-key-collision",
        edit_request.call.clone(),
        Some("input-add-key"),
    ));
    assert!(
        matches!(key_collision.outcome, Outcome::Error(error) if error.code == ErrorCode::Conflict)
    );

    let delete_request = aw_control::DeleteInputsRequest {
        agent_ref: agent_ref.clone(),
        ids: vec![edited_id],
        expected_revision: edit_revision,
    };
    #[cfg(feature = "mcp-server")]
    let deleted: aw_control::InputMutationReceipt = {
        let mut args = serde_json::to_value(&delete_request).unwrap();
        args["operation_key"] = serde_json::json!("input-delete-key");
        let receipt =
            serde_json::from_value(mcp_call(client.peer(), "aw_inputs_delete", args).await)
                .unwrap();
        // The same connection prepares and inspects private harness metadata.
        let tools = client.list_all_tools().await.unwrap();
        assert!(tools.iter().any(|tool| tool.name == "aw_inputs_read"));
        assert!(tools.iter().any(|tool| tool.name == "aw_harnesses_prepare"));
        assert!(tools.iter().any(|tool| tool.name == "aw_harnesses_list"));
        assert!(!tools
            .iter()
            .any(|tool| tool.name == "aw_harnesses_activate"));
        let mut variant = local_variant.clone();
        variant
            .instructions
            .push("Review the proposed change.".into());
        let variant_receipt: aw_control::HarnessPrepareReceipt = serde_json::from_value(
            mcp_call(
                client.peer(),
                "aw_harnesses_prepare",
                serde_json::json!({"definition": variant, "operation_key": "harness-mcp-variant"}),
            )
            .await,
        )
        .unwrap();
        // Neither candidate is bound; discover both in digest order without a receipt key.
        let mut expected = [&candidate_receipt, &variant_receipt];
        expected.sort_unstable_by_key(|receipt| &receipt.digest);
        let mut after = None;
        for (index, expected) in expected.into_iter().enumerate() {
            let page: aw_control::HarnessPage = serde_json::from_value(
                mcp_call(
                    client.peer(),
                    "aw_harnesses_list",
                    serde_json::json!({"after": after, "limit": 1}),
                )
                .await,
            )
            .unwrap();
            assert_eq!(page.scope_agent_ref, agent_ref);
            let [summary] = page.candidates.as_slice() else {
                panic!("expected one harness per page")
            };
            assert_eq!(summary.revision, expected.revision);
            assert_eq!(summary.digest, expected.digest);
            assert_eq!(
                page.next_after.as_ref(),
                (index == 0).then_some(&summary.digest)
            );
            after = page.next_after;
        }
        for (name, params) in [
            ("aw_jobs_get", serde_json::json!({"ref": agent_ref})),
            (
                "aw_harnesses_get",
                serde_json::json!({"revision": candidate_receipt.revision}),
            ),
            (
                "aw_harnesses_diff",
                serde_json::json!({"before": candidate_receipt.revision, "after": variant_receipt.revision}),
            ),
        ] {
            let value = mcp_call(client.peer(), name, params).await;
            match name {
                "aw_jobs_get" => {
                    assert_eq!(value["value"]["agent"]["agent_ref"], agent_ref.as_str());
                    assert_eq!(value["value"]["selected_harness"]["status"], "unbound");
                }
                "aw_harnesses_get" => {
                    let revision: aw_control::HarnessRevision =
                        serde_json::from_value(value).unwrap();
                    assert_eq!(revision, candidate_view);
                }
                _ => {
                    let diff: aw_control::DiffHarnessResult =
                        serde_json::from_value(value).unwrap();
                    assert_eq!(
                        diff.diff.fields,
                        vec![
                            aw_control::HarnessField::Name,
                            aw_control::HarnessField::Instructions
                        ]
                    );
                }
            }
        }
        receipt
    };
    #[cfg(not(feature = "mcp-server"))]
    let deleted = {
        let reply = control.dispatch(request(
            "input-delete",
            Call::InputsDelete(delete_request),
            Some("input-delete-key"),
        ));
        let ResultValue::InputsDelete(receipt) = result(&reply) else {
            panic!()
        };
        receipt.clone()
    };
    let input_send = aw_control::SendInputsRequest {
        agent_ref: agent_ref.clone(),
        expected_revision: deleted.resulting_revision.unwrap(),
        ids: Some(vec![input_id]),
    };
    let input_send_request = request(
        "input-send-lost",
        Call::InputsSend(input_send.clone()),
        Some("input-send-key"),
    );
    lose_reply(&mut driver, &input_send_request);
    let receipt = exchange(
        &mut driver,
        "input-receipt",
        Call::OperationsGet(GetOperationRequest {
            operation_key: OperationKey::new("input-send-key").unwrap(),
        }),
    );
    let ResultValue::OperationsGet(receipt) = result(&receipt) else {
        panic!()
    };
    let Some(OperationView::InputsSend(input_sent)) = &receipt.operation else {
        panic!()
    };
    let input_sent = input_sent.clone();
    assert_eq!(input_sent.state, aw_control::InputMutationState::Applied);
    let retained_queue_len = owner.queue_list().unwrap().len();
    assert_eq!(retained_queue_len, 2);

    // Observation still works after live routing disappears, and preserves
    // Queue and Control facts rather than inferring a terminal Turn outcome.
    router.clear_live_owner(&canonical).unwrap();
    let input_replay = serve(&mut driver, std::slice::from_ref(&input_send_request));
    assert_eq!(
        result(&input_replay[0]),
        &ResultValue::InputsSend(input_sent.clone())
    );
    let compact = exchange(
        &mut driver,
        "input-empty",
        Call::InputsList(aw_control::ListInputsRequest {
            agent_ref: agent_ref.clone(),
        }),
    );
    assert!(matches!(result(&compact), ResultValue::InputsList(plan) if plan.items.is_empty()));

    let observations = ["durable-send", "durable-cancel", "never-dispatched"].map(|key| {
        request(
            key,
            Call::OperationsGet(GetOperationRequest {
                operation_key: OperationKey::new(key).unwrap(),
            }),
            None,
        )
    });
    let observed = serve(&mut driver, &observations);
    for (response, request) in observed.iter().zip(&observations) {
        response.validate_for(request).unwrap();
    }
    let ResultValue::OperationsGet(send_observation) = result(&observed[0]) else {
        panic!()
    };
    let Some(OperationView::AgentsSend(send_observation)) = &send_observation.operation else {
        panic!()
    };
    assert_eq!(send_observation.agent_ref, agent_ref);
    assert_eq!(send_observation.receipt.request_id, accepted.request_id);
    assert_eq!(
        send_observation.receipt.state,
        aw_control::QueueState::Settled
    );
    assert_eq!(send_observation.receipt.turn_id.unwrap().get(), 1);
    let native_settled = service
        .operations()
        .get(&context, "durable-send")
        .unwrap()
        .unwrap();
    let HostOperationReceipt::Send {
        agent_ref: observed_ref,
        receipt: native_settled,
    } = native_settled
    else {
        panic!()
    };
    assert_eq!(observed_ref, canonical);
    assert_eq!(
        native_settled.request_id,
        send_observation.receipt.request_id
    );
    assert_eq!(native_settled.state, QueueState::Settled);
    assert_eq!(
        native_settled.revision,
        send_observation.receipt.revision.get()
    );
    let ResultValue::OperationsGet(cancel_observation) = result(&observed[1]) else {
        panic!()
    };
    let Some(OperationView::JobsCancel(cancel_observation)) = &cancel_observation.operation else {
        panic!()
    };
    assert_eq!(
        cancel_observation.target.as_str(),
        format!("{canonical}/t:1")
    );
    assert_eq!(cancel_observation, cancelled);
    let native_cancel = service
        .operations()
        .get(&context, "durable-cancel")
        .unwrap()
        .unwrap();
    let HostOperationReceipt::Cancel {
        agent_ref: observed_ref,
        receipt: native_cancel,
    } = native_cancel
    else {
        panic!()
    };
    assert_eq!(observed_ref, canonical);
    assert_eq!(native_cancel.request_id, cancelled.request_id);
    assert_eq!(native_cancel.turn_id, turn_ref.turn_id());
    assert_eq!(native_cancel.state, aw_store::ActorControlState::Applied);
    let ResultValue::OperationsGet(absent) = result(&observed[2]) else {
        panic!()
    };
    assert_eq!(absent.operation_key.as_str(), "never-dispatched");
    assert!(absent.operation.is_none());
    assert!(service
        .operations()
        .get(&context, "never-dispatched")
        .unwrap()
        .is_none());
    assert_eq!(owner.queue_list().unwrap().len(), retained_queue_len);
    assert_eq!(owner.controls().unwrap().len(), 1);

    // Cancellation, attachment and unknown provider effects are independent
    // original facts. The retained Turn stays observable after routing is gone.
    let native_cancelled = service
        .jobs()
        .get(&context, turn_ref.as_str())
        .unwrap()
        .unwrap();
    assert_eq!(native_cancelled.execution_ref, turn_ref.as_str());
    assert_eq!(native_cancelled.status, aw_store::TurnStatus::Cancelled);
    assert_eq!(
        native_cancelled.attachment,
        aw_store::TurnAttachment::Attached
    );
    assert!(native_cancelled.provider_dispatch_unknown);
    let native_result = native_cancelled.result.as_ref().unwrap();
    assert_eq!(native_result.answer, turn.answer);
    assert!(!native_result.answer_truncated);
    assert_eq!(
        native_result.needs_reconciliation,
        turn.needs_reconciliation
    );
    let missing_turn = TurnRef::new(format!("{canonical}/t:2")).unwrap();
    let turn_requests = [
        request(
            "observe-cancelled-turn",
            Call::JobsGet(turn_ref.clone().into()),
            None,
        ),
        request(
            "observe-missing-turn",
            Call::JobsGet(missing_turn.clone().into()),
            None,
        ),
    ];
    let turn_replies = serve(&mut driver, &turn_requests);
    for (reply, request) in turn_replies.iter().zip(&turn_requests) {
        reply.validate_for(request).unwrap();
    }
    let ResultValue::JobsGet(aw_control::JobSnapshot::Snapshot {
        value:
            aw_control::JobSnapshotValue::Turn {
                job: cancelled_turn,
                ..
            },
        ..
    }) = result(&turn_replies[0])
    else {
        panic!()
    };
    #[cfg(feature = "mcp-server")]
    {
        let before = credits.available_permits();
        let lookup: aw_control::JobSnapshot = serde_json::from_value(
            mcp_call(
                client.peer(),
                "aw_jobs_get",
                serde_json::json!({"ref": turn_ref}),
            )
            .await,
        )
        .unwrap();
        assert_eq!(credits.available_permits(), before - 1);
        assert!(
            matches!(lookup, aw_control::JobSnapshot::Snapshot {value: aw_control::JobSnapshotValue::Turn {job, ..}, ..} if &job == cancelled_turn)
        );
        // Candidate preparation is refused before custody, even over MCP.
        let held = credits
            .try_acquire_many(credits.available_permits() as u32)
            .unwrap();
        let args = serde_json::json!({"operation_key":"budget-refused", "definition":harness_definition()});
        let rmcp::model::CallToolResponse::Complete(refused) = client
            .peer()
            .call_tool_once(
                rmcp::model::CallToolRequestParams::new("aw_harnesses_prepare")
                    .with_arguments(args.as_object().unwrap().clone()),
            )
            .await
            .unwrap()
        else {
            panic!("expected completed refusal")
        };
        assert_eq!(refused.is_error, Some(true));
        let error: aw_control::ControlError =
            serde_json::from_value(refused.structured_content.unwrap()).unwrap();
        assert_eq!(
            (error.code, error.effect_state),
            (ErrorCode::LimitExceeded, EffectState::NotStarted)
        );
        assert!(service
            .operations()
            .get(&context, "budget-refused")
            .unwrap()
            .is_none());
        drop(held);
        client.cancel().await.unwrap();
        serving.await.unwrap().unwrap();
    }
    assert_eq!(cancelled_turn.execution_ref, turn_ref);
    let cancelled_turn = cancelled_turn.observation.as_ref().unwrap();
    assert_eq!(cancelled_turn.status, TurnStatus::Cancelled);
    assert_eq!(cancelled_turn.attachment, TurnAttachment::Attached);
    assert!(cancelled_turn.provider_dispatch_unknown);
    let cancelled_result = cancelled_turn.result.as_ref().unwrap();
    assert_eq!(cancelled_result.answer, native_result.answer);
    assert_eq!(
        cancelled_result.answer_truncated,
        native_result.answer_truncated
    );
    assert_eq!(
        cancelled_result.needs_reconciliation,
        native_result.needs_reconciliation
    );
    let ResultValue::JobsGet(aw_control::JobSnapshot::Snapshot {
        value: aw_control::JobSnapshotValue::Turn { job: missing, .. },
        ..
    }) = result(&turn_replies[1])
    else {
        panic!()
    };
    assert_eq!(missing.execution_ref, missing_turn);
    assert!(missing.observation.is_none());
    assert!(service
        .jobs()
        .get(&context, missing_turn.as_str())
        .unwrap()
        .is_none());
    assert_eq!(owner.queue_list().unwrap().len(), retained_queue_len);
    assert_eq!(owner.controls().unwrap().len(), 1);

    // Snapshot observation is repeatable and needs no live owner. The same
    // cursor sees the same change after a lost reply, and a watch only waits.
    let observation_read = aw_control::GetJobRequest {
        target: aw_control::JobTarget::Turn(turn_ref.clone()),
        after: None,
        wait_ms: 0,
    };
    let baseline = exchange(
        &mut driver,
        "observation-baseline",
        Call::JobsGet(observation_read.clone()),
    );
    let ResultValue::JobsGet(aw_control::JobSnapshot::Snapshot {
        version: cursor,
        value,
    }) = result(&baseline)
    else {
        panic!("expected exact Turn snapshot")
    };
    let aw_control::JobSnapshotValue::Turn { job: value, .. } = value else {
        panic!("expected Turn projection")
    };
    assert_eq!(
        value.observation.as_ref().unwrap().status,
        TurnStatus::Cancelled
    );
    let cursor = cursor.clone();
    let watched = exchange(
        &mut driver,
        "observation-watch",
        Call::JobsGet(aw_control::GetJobRequest {
            target: observation_read.target.clone(),
            after: Some(cursor.clone()),
            wait_ms: 1,
        }),
    );
    assert!(matches!(
        result(&watched),
        ResultValue::JobsGet(aw_control::JobSnapshot::Unchanged { version: same })
            if same == &cursor
    ));
    let native_observation = service
        .jobs()
        .snapshot(
            &context,
            &GetJobRequest {
                target: turn_ref.clone().into(),
                after: Some(cursor.clone()),
                wait_ms: 0,
            },
        )
        .await
        .unwrap();
    assert!(matches!(native_observation,
        aw_control::JobSnapshot::Unchanged { version: same } if same == cursor
    ));

    let agent_baseline = exchange(
        &mut driver,
        "agent-observation-baseline",
        Call::JobsGet(aw_control::GetJobRequest {
            target: aw_control::JobTarget::Agent(agent_ref.clone()),
            after: None,
            wait_ms: 0,
        }),
    );
    let ResultValue::JobsGet(aw_control::JobSnapshot::Snapshot {
        version: before, ..
    }) = result(&agent_baseline)
    else {
        panic!("expected Agent snapshot")
    };
    let current = service.agents().get(&context, &canonical).unwrap();
    service
        .agents()
        .edit(&context, &canonical, current.rev, "observed edit")
        .unwrap();
    let changed_read = aw_control::GetJobRequest {
        target: aw_control::JobTarget::Agent(agent_ref.clone()),
        after: Some(before.clone()),
        wait_ms: 0,
    };
    let changed_once = exchange(
        &mut driver,
        "changed-once",
        Call::JobsGet(changed_read.clone()),
    );
    let changed_again = exchange(&mut driver, "changed-again", Call::JobsGet(changed_read));
    assert_eq!(result(&changed_once), result(&changed_again));
    assert!(matches!(result(&changed_once),
        ResultValue::JobsGet(aw_control::JobSnapshot::Snapshot {
            value: aw_control::JobSnapshotValue::Agent { agent: value, .. }, ..
        }) if value.title == "observed edit"
    ));

    assert_eq!(owner.queue_list().unwrap().len(), retained_queue_len);
    assert_eq!(owner.controls().unwrap().len(), 1);

    // A changed request under the same durable key stays uncertain to the
    // remote caller; it cannot silently create another original queue entry.
    let mut changed = send;
    changed.text = "different payload".into();
    let conflict = control.dispatch(request(
        "changed",
        Call::AgentsSend(changed),
        Some("durable-send"),
    ));
    let Outcome::Error(error) = conflict.outcome else {
        panic!()
    };
    assert_eq!(error.code, ErrorCode::Conflict);
    assert_eq!(error.effect_state, EffectState::Unknown);
    assert_eq!(owner.queue_list().unwrap().len(), retained_queue_len);

    // Closing uses the same retained root owner even after its live route is
    // withdrawn. Losing the reply cannot undo terminal Store settlement.
    let closer = Arc::new(
        aw::agent_lifecycle::HostAgentClose::new(
            store.clone(),
            caller.clone(),
            Arc::new(
                aw::agent_lifecycle::RootAgentClose::new(
                    store.clone(),
                    caller.clone(),
                    canonical.clone(),
                    owner.clone(),
                    None,
                    router.clone(),
                )
                .unwrap(),
            ),
            router.clone(),
        )
        .unwrap(),
    );
    assert!(matches!(
        guest_driver.0.as_ref().clone().with_closer(closer.clone()),
        Err(Error::Denied(_))
    ));
    let control = Arc::new(control.as_ref().clone().with_closer(closer).unwrap());
    let mut driver = Driver(control.clone());
    let current = service.agents().get(&context, &canonical).unwrap();
    let stale_close = exchange(
        &mut driver,
        "stale-close",
        Call::AgentsClose(aw_control::CloseAgentRequest {
            agent_ref: agent_ref.clone(),
            expected_revision: current.rev.saturating_sub(1).max(1).into(),
        }),
    );
    assert!(matches!(stale_close.outcome,
        Outcome::Error(error) if error.code == ErrorCode::Conflict
    ));
    assert_eq!(
        store.agent_get(&caller, &canonical).unwrap().lifecycle,
        aw_store::AgentLifecycle::Open,
    );
    let close_request = request(
        "close-lost-response",
        Call::AgentsClose(aw_control::CloseAgentRequest {
            agent_ref: agent_ref.clone(),
            expected_revision: current.rev.into(),
        }),
        None,
    );
    lose_reply(&mut driver, &close_request);
    let closed = service.agents().get(&context, &canonical).unwrap();
    assert_eq!(closed.lifecycle, aw_store::AgentLifecycle::Closed);
    assert_eq!(closed.admission, aw_store::AgentAdmission::Held);
    #[cfg(feature = "client")]
    {
        let (mut client, server) = attach(control.clone(), &agent_ref).await;
        let run = client
            .agent(&agent_ref)
            .resume_run(&lost_send, aw_client::RunWait::default())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(run.operation_ref, lost_send);
        assert_eq!(run.submission.request_id, accepted.request_id);
        let original = run.turn.unwrap();
        assert_eq!(original.execution_ref, turn_ref);
        assert_eq!(original.observation.as_ref(), Some(cancelled_turn));
        // No live route: replay returns the original Control receipt.
        // Only the journaled Turn establishes the outcome.
        assert_eq!(
            client
                .jobs_cancel(OperationKey::new("durable-cancel").unwrap(), cancel)
                .await
                .unwrap(),
            *cancelled
        );
        assert!(
            matches!(client.jobs_get(turn_ref.clone()).await.unwrap(), aw_control::JobSnapshot::Snapshot {
            value: aw_control::JobSnapshotValue::Turn {job, ..}, ..
        } if job.observation.as_ref() == Some(cancelled_turn))
        );
        // The window pulls from this same authorized owner; exhaustion is local.
        let before = credits.available_permits();
        let mut window = client
            .watch_job(observation_read.target.clone(), 2, 1)
            .unwrap();
        let observed = window.next().await.unwrap().unwrap();
        let aw_control::JobSnapshot::Snapshot {
            version: attached_cursor,
            value,
        } = observed
        else {
            panic!("expected attached snapshot")
        };
        assert_eq!(attached_cursor, cursor);
        assert!(matches!(value, aw_control::JobSnapshotValue::Turn { .. }));
        assert_eq!(
            window.next().await.unwrap(),
            Some(aw_control::JobSnapshot::Unchanged {
                version: attached_cursor
            })
        );
        assert!(window.next().await.unwrap().is_none());
        assert_eq!(credits.available_permits(), before - 2);
        let plan = client.inputs_list(&agent_ref).await.unwrap();
        assert!(plan.items.is_empty());
        let replay = client
            .inputs_send(
                OperationKey::new("input-send-key").unwrap(),
                input_send.clone(),
            )
            .await
            .unwrap();
        assert_eq!(replay, input_sent);
        let page = client
            .harnesses_list(aw_control::ListHarnessesRequest {
                scope_agent_ref: Some(agent_ref.clone()),
                after: None,
                limit: 16,
            })
            .await
            .unwrap();
        assert_eq!(page.scope_agent_ref, agent_ref);
        assert!(page.next_after.is_none());
        let summary = page
            .candidates
            .iter()
            .find(|candidate| candidate.digest == candidate_receipt.digest)
            .expect("discover inactive candidate without its revision");
        let stored_candidate = client.harnesses_get(&summary.revision).await.unwrap();
        assert_eq!(stored_candidate, candidate_view);
        assert!(client.agent(&agent_ref).harness().await.unwrap().is_none());
        assert!(matches!(
            client.jobs_get(turn_ref.clone()).await.unwrap(),
            aw_control::JobSnapshot::Snapshot {
                value: aw_control::JobSnapshotValue::Turn {
                    admitted_harness: aw_control::HarnessSelection::Unbound,
                    ..
                },
                ..
            }
        ));
        let replayed_candidate = client
            .harnesses_prepare(
                OperationKey::new("harness-candidate").unwrap(),
                candidate_prepare.clone(),
            )
            .await
            .unwrap();
        assert_eq!(replayed_candidate, candidate_receipt);
        let mut local_copy = stored_candidate.definition.clone();
        local_copy.name = "SDK local copy".into();
        local_copy
            .repin_component(&stored_candidate.definition.route, "sdk-route-v2")
            .unwrap();
        let edited = client
            .harnesses_prepare(
                OperationKey::new("sdk-route-edit").unwrap(),
                aw_control::PrepareHarnessRequest {
                    definition: local_copy,
                },
            )
            .await
            .unwrap();
        let diff = client
            .harnesses_diff(aw_control::DiffHarnessRequest {
                before: stored_candidate.revision,
                after: edited.revision,
            })
            .await
            .unwrap();
        assert_eq!(
            diff.diff.fields,
            [
                aw_control::HarnessField::Name,
                aw_control::HarnessField::Route
            ]
        );
        let described = client.describe().await.unwrap();
        assert!(described
            .capabilities
            .supports(aw_control::Method::AgentsClose));
        let repeated = client
            .agents_close(aw_control::CloseAgentRequest {
                agent_ref: agent_ref.clone(),
                expected_revision: closed.rev.into(),
            })
            .await
            .unwrap();
        assert_eq!(repeated.lifecycle, aw_control::AgentLifecycle::Closed);
        assert_eq!(repeated.revision.get(), closed.rev);
        let aw_control::JobSnapshot::Snapshot {
            version: cursor, ..
        } = client.jobs_get(observation_read.clone()).await.unwrap()
        else {
            panic!("expected baseline")
        };
        let watch = request(
            "stop-watch",
            Call::JobsGet(aw_control::GetJobRequest {
                target: observation_read.target,
                after: Some(cursor),
                wait_ms: 30_000,
            }),
            None,
        );
        let before = credits.available_permits();
        let (response, ()) =
            tokio::join!(biased; control.dispatch_async(watch), async { request_stop.cancel() });
        assert!(
            matches!(response.outcome, Outcome::Error(error) if error.effect_state == EffectState::NotStarted && error.code == ErrorCode::Unavailable)
        );
        assert_eq!(credits.available_permits(), before - 1);
        let before = credits.available_permits();
        assert!(matches!(client.agents_close(aw_control::CloseAgentRequest {
            agent_ref: agent_ref.clone(), expected_revision: closed.rev.into(),
        }).await, Err(aw_client::Error::Control(error)) if error.effect_state == EffectState::NotStarted && error.code == ErrorCode::Unavailable));
        assert_eq!(credits.available_permits(), before);
        drop(client);
        server.join().unwrap();
    }
    assert_eq!(owner.queue_list().unwrap().len(), retained_queue_len);
    assert_eq!(owner.controls().unwrap().len(), 1);
}
