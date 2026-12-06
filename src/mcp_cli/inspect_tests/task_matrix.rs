use super::*;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};

const EXT: &str = "io.modelcontextprotocol/tasks";

fn server(
    store: &SessionStore,
    profile: ExportProfile,
    calls: Arc<AtomicUsize>,
) -> aw::Result<ControlServer<Router>> {
    let caller = PrincipalId::new("internal:fixture:task-matrix").unwrap();
    let (_, origin) = create_origin(store, &caller, "Task origin");
    let router = Arc::new(Router::new(store.clone(), caller.clone(), 8).unwrap());
    let control = aw_host::Control::new(
        aw_host::Service::from_store(store.clone()),
        caller,
        origin.canonical_ref,
        origin.project_ref,
        router,
    )?
    .with_request_limits(
        Default::default(),
        tokio::time::Instant::now() + std::time::Duration::from_secs(30),
        Arc::new(move || {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }),
    )?;
    ControlServer::with_profile(Arc::new(control), profile)
}

async fn rpc(io: &mut BufReader<DuplexStream>, method: &str, params: Value) -> Value {
    let request = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
    io.write_all(format!("{request}\n").as_bytes())
        .await
        .unwrap();
    let mut line = String::new();
    tokio::time::timeout(std::time::Duration::from_secs(5), io.read_line(&mut line))
        .await
        .unwrap()
        .unwrap();
    serde_json::from_str(&line).unwrap()
}

fn meta(version: &str, caps: Value) -> Value {
    json!({"io.modelcontextprotocol/protocolVersion":version,"io.modelcontextprotocol/clientCapabilities":caps})
}

#[tokio::test]
async fn tasks_require_persistence_and_negotiate_per_request_before_admission() {
    let calls = Arc::new(AtomicUsize::new(0));
    assert!(server(
        &SessionStore::in_memory().unwrap(),
        ExportProfile::Tasks,
        calls.clone()
    )
    .is_err());
    let dir = crate::test_support::temp_dir("mcp-task-matrix");
    let store = SessionStore::open(&dir).unwrap();
    for profile in [
        ExportProfile::Tasks,
        ExportProfile::Inspect,
        ExportProfile::Authoring,
    ] {
        let server = server(&store, profile, calls.clone()).unwrap();
        let initial = calls.load(Ordering::SeqCst);
        let (client, transport) = tokio::io::duplex(256 * 1024);
        let (r, w) = tokio::io::split(transport);
        let running = tokio::spawn(server.serve(r, w));
        let mut io = BufReader::new(client);
        let supported = json!({"extensions":{(EXT):{}}});
        let modern = meta("2026-07-28", supported.clone());
        let result = rpc(&mut io, "server/discover", json!({"_meta":modern})).await;
        let info = &result["result"];
        assert_eq!(info["resultType"], "complete", "{result}");
        assert_eq!(
            info["capabilities"]["extensions"].get(EXT).is_some(),
            profile == ExportProfile::Tasks
        );
        if profile == ExportProfile::Tasks {
            assert_eq!(info["supportedVersions"], json!(["2026-07-28"]));
            let list = rpc(&mut io, "tools/list", json!({"_meta":modern})).await;
            let names: Vec<_> = list["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["name"].as_str().unwrap())
                .collect();
            assert_eq!(names.len(), 4);
            for tool in [
                "aw_agents_send",
                "aw_operations_get",
                "aw_jobs_get",
                "aw_jobs_cancel",
            ] {
                assert!(names.contains(&tool));
            }
            for (metadata, expected) in [
                (meta("2025-11-25", supported), -32022),
                (
                    meta(
                        "2026-07-28",
                        json!({"extensions":{(EXT):{"unexpected":true}}}),
                    ),
                    -32602,
                ),
            ] {
                let res = rpc(&mut io,"tools/call",json!({"_meta":metadata,"name":"aw_agents_send","arguments":{"agent_ref":".","text":"refuse","operation_key":"forbidden"}})).await;
                assert_eq!(res["error"]["code"], expected, "{res}");
            }
        }
        for (method, args) in [
            ("tasks/get", json!({})),
            ("tasks/cancel", json!({})),
            ("tasks/update", json!({"inputResponses":{}})),
        ] {
            let mut args = args;
            args["taskId"] = json!("not-a-handle");
            for (metadata, code) in [
                (modern.clone(), -32602),
                (meta("2026-07-28", json!({})), -32021),
            ] {
                args["_meta"] = metadata;
                let res = rpc(&mut io, method, args.clone()).await;
                assert_eq!(
                    res["error"]["code"],
                    if profile == ExportProfile::Tasks {
                        code
                    } else {
                        -32601
                    },
                    "{res}"
                );
            }
        }
        assert_eq!(initial, calls.load(Ordering::SeqCst));
        drop(io);
        running.await.unwrap().unwrap();
    }
    // 2025 initialize cannot establish a Tasks session, even with the extension key.
    let server = server(&store, ExportProfile::Tasks, calls).unwrap();
    let (client, transport) = tokio::io::duplex(4096);
    let (r, w) = tokio::io::split(transport);
    let running = tokio::spawn(server.serve(r, w));
    let res = rpc(&mut BufReader::new(client), "initialize", json!({"protocolVersion":"2025-11-25","capabilities":{"extensions":{(EXT):{}}},"clientInfo":{"name":"legacy","version":"1"}})).await;
    assert_eq!(res["error"]["code"], -32022, "{res}");
    assert!(running.await.unwrap().is_err());
    drop(store);
    std::fs::remove_dir_all(dir).unwrap();
}
