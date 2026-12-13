use aw::{agent_jobs::Router, PrincipalId};
use aw_mcp::server::{ControlServer, ExportProfile};
use aw_store::{AgentSnapshot, SessionStore};
use aw_store_api::{AgentBindingInfo, SessionBackend};
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, ClientConfig, Implementation, ProtocolVersion,
    },
    service::RunningService,
    ClientLifecycleMode, ClientServiceExt, RoleClient, ServiceError,
};
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

mod resources;
mod task_matrix;

fn create_origin(
    store: &SessionStore,
    owner: &PrincipalId,
    title: &str,
) -> (AgentBindingInfo, AgentSnapshot) {
    let (session, branch) = store
        .create(
            owner,
            title,
            aw_store::SessionBinding {
                working_directory: "/tmp".into(),
                tool_root: "/tmp".into(),
                system_prompt: "system".into(),
                profile_hint: "fixture".into(),
                model_hint: "fixture".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )
        .unwrap();
    let binding = store.agent_binding(owner, &session.id, &branch.id).unwrap();
    let project = format!(
        "/d:{}/i:{}/p:{}",
        binding.domain_handle, binding.identity_handle, binding.project_handle
    );
    let agent = format!("{project}/a:{}", binding.agent_handle);
    (binding, store.agent_get(owner, &agent).unwrap())
}

type Client = RunningService<RoleClient, ClientConfig>;
struct Connection {
    client: Client,
    serving: tokio::task::JoinHandle<aw::Result<()>>,
    admissions: Arc<AtomicUsize>,
}

impl Connection {
    async fn close(self) {
        self.client.cancel().await.unwrap();
        self.serving.await.unwrap().unwrap();
    }
}

async fn connect(
    store: &SessionStore,
    caller: &PrincipalId,
    origin: &AgentSnapshot,
    profile: ExportProfile,
    version: ProtocolVersion,
) -> Connection {
    let router = Arc::new(Router::new(store.clone(), caller.clone(), 8).unwrap());
    let admissions = Arc::new(AtomicUsize::new(0));
    let count = admissions.clone();
    let control = aw_host::Control::new(
        aw_host::Service::from_store(store.clone()),
        caller.clone(),
        origin.canonical_ref.clone(),
        origin.project_ref.clone(),
        router,
    )
    .unwrap()
    .with_request_limits(
        Default::default(),
        tokio::time::Instant::now() + std::time::Duration::from_secs(30),
        Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }),
    )
    .unwrap();
    let (client_io, server_io) = tokio::io::duplex(256 * 1024);
    let (reader, writer) = tokio::io::split(server_io);
    let server = ControlServer::with_profile(Arc::new(control), profile).unwrap();
    let serving = tokio::spawn(server.serve(reader, writer));
    let client = ClientConfig::new(Default::default(), Implementation::new("inspect-test", "1"))
        .with_protocol_version(version.clone())
        .serve_with_lifecycle(
            client_io,
            if version == ProtocolVersion::V_2025_11_25 {
                ClientLifecycleMode::Initialize
            } else {
                ClientLifecycleMode::Discover {
                    preferred_versions: vec![version.clone()],
                }
            },
        )
        .await
        .unwrap();
    assert_eq!(client.peer_info().unwrap().protocol_version, version);
    Connection {
        client,
        serving,
        admissions,
    }
}

fn complete(response: CallToolResponse) -> Value {
    let CallToolResponse::Complete(result) = response else {
        panic!("expected a complete read")
    };
    assert_eq!(result.is_error, Some(false));
    result.structured_content.unwrap()
}

#[tokio::test]
async fn inspect_lists_and_dispatches_only_exported_reads() {
    let store = SessionStore::in_memory().unwrap();
    let caller = PrincipalId::new("internal:fixture:inspect").unwrap();
    let (_, original) = create_origin(&store, &caller, "Original Agent");
    let agent = original.canonical_ref.as_str();
    let connection = connect(
        &store,
        &caller,
        &original,
        ExportProfile::Inspect,
        ProtocolVersion::V_2026_07_28,
    )
    .await;
    let client = &connection.client;
    let admissions = &connection.admissions;
    let mut names: Vec<_> = client
        .list_all_tools()
        .await
        .unwrap()
        .into_iter()
        .map(|tool| tool.name)
        .collect();
    names.sort();
    // No original finite publisher, candidate custody or Sandbox listing is attached.
    assert_eq!(
        names,
        [
            "aw_agents_access_list",
            "aw_agents_get",
            "aw_agents_list",
            "aw_inputs_list",
            "aw_inputs_read",
            "aw_jobs_get",
            "aw_operations_get",
            "aw_system_describe"
        ]
    );

    let call = |name: &'static str, args: Value| {
        client.call_tool_once(
            CallToolRequestParams::new(name).with_arguments(args.as_object().unwrap().clone()),
        )
    };
    let description: aw_control::SystemDescription = serde_json::from_value(complete(
        call("aw_system_describe", json!({})).await.unwrap(),
    ))
    .unwrap();
    // The underlying Control supports CAS edits and cancellation. Only the MCP export is narrower.
    assert!(description
        .capabilities
        .supports(aw_control::Method::AgentsEdit));
    assert!(description
        .capabilities
        .supports(aw_control::Method::JobsCancel));
    let view: aw_control::AgentView = serde_json::from_value(complete(
        call("aw_agents_get", json!({"agent_ref": agent}))
            .await
            .unwrap(),
    ))
    .unwrap();
    assert_eq!(view.agent_ref.as_str(), agent);
    assert_eq!(view.title, original.title);
    assert_eq!(view.revision.get(), original.rev);

    let before = admissions.load(Ordering::SeqCst);
    assert_eq!(before, 3, "initial discovery, describe and Agent read");
    for (name, args) in [
        (
            "aw_agents_edit",
            json!({"agent_ref": agent, "expected_revision": view.revision, "title": "must not change"}),
        ),
        (
            "aw_jobs_cancel",
            json!({"execution_ref": format!("{agent}/t:1"), "operation_key": "guessed-cancel"}),
        ),
        ("aw_jobs_cancel", json!({"invalid": true})), // refusal before AW decoding
        (
            "aw_jobs_list",
            json!({"ref":format!("{agent}/t:1"),"limit":1}),
        ),
        ("aw_sandboxes_list", json!({})), // read allowed by the profile but not this Control
    ] {
        let err = call(name, args).await.unwrap_err();
        assert!(
            matches!(err, ServiceError::McpError(ref data) if data.code == rmcp::model::ErrorCode::INVALID_PARAMS && data.message == "Unknown AW tool"),
            "{name}: {err:?}"
        );
    }
    assert_eq!(admissions.load(Ordering::SeqCst), before);
    assert_eq!(store.agent_get(&caller, agent).unwrap(), original);
    assert!(store
        .host_operation_get(&caller, agent, "guessed-cancel")
        .unwrap()
        .is_none());
    connection.close().await;
}
