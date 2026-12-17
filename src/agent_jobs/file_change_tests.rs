//! Exercise the shared Control surface against the native directory watcher.
use super::{Router, SessionStore};
use aw_agent_core::ToolContext;
use serde_json::{json, Value};
use std::{path::Path, sync::Arc};

pub(super) fn exercise(
    dir: &Path,
    model_context: ToolContext,
    store: &SessionStore,
    router: &Arc<Router>,
    sandbox_alias: &str,
    reattach: impl Fn(),
) {
    let origin = model_context
        .execution_owner
        .as_ref()
        .unwrap()
        .canonical_ref()
        .to_owned();
    let actor = model_context.actor.clone();
    let control = aw_host::Control::new(
        aw_host::Service::from_store(store.clone()),
        actor.clone(),
        origin.to_owned(),
        origin.rsplit_once("/a:").unwrap().0.to_owned(),
        router.clone(),
    )
    .unwrap();
    let control = Arc::new(control);
    let tool = control.model_tools(&["fs_watch"]).unwrap().remove(0);
    let model_args = json!({"path":"nested","on":["rename","create"],"recursive":true,"operation_key":"dir-watch"});
    assert!(tool.validate(&model_args).is_ok());
    assert!(tool.spec().parameters["properties"].get("turn").is_none());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let call = |method: &str, params: Value, key: Option<&str>| {
        let mut frame =
            json!({"v":aw_control::VERSION,"id":"file-test","method":method,"params":params});
        if let Some(key) = key {
            frame["operation_key"] = json!(key);
        }
        let request: aw_control::Request = serde_json::from_value(frame).unwrap();
        let reply = runtime.block_on(control.dispatch_async(request.clone()));
        reply.validate_for(&request).unwrap();
        let aw_control::Outcome::Result(value) = reply.outcome else {
            panic!("{method} failed: {:?}", reply.outcome);
        };
        serde_json::to_value(value).unwrap()["value"].take()
    };

    let sub = dir.join("nested/sub");
    std::fs::create_dir(&sub).unwrap();
    // Lose the model's reply and change a file before the reader knows the subject.
    let output = runtime
        .block_on(tool.execute(model_context, &model_args))
        .unwrap();
    assert!(!output.is_error, "{}", output.content);
    drop(output);
    // The empty alias has no bound Agent. Only the live kernel observer blocks close.
    assert!(matches!(
        store.sandbox_close(&actor, sandbox_alias, None),
        Err(crate::Error::Conflict(
            "Sandbox layout still has native workers"
        ))
    ));
    std::fs::write(sub.join("draft"), b"v1").unwrap();
    let recovered = call("operations.get", json!({"operation_key":"dir-watch"}), None);
    assert_eq!(recovered["operation"]["method"], "fs.watch");
    let receipt = &recovered["operation"]["value"];
    let retry = json!({"turn":format!("{origin}/t:1"),"path":"nested","on":["create","rename"],"recursive":true});
    assert_eq!(&call("fs.watch", retry, Some("dir-watch")), receipt);

    let stream = &receipt["stream"];
    let read = |after: &Value, wait_ms: u64| {
        call(
            "events.read",
            json!({"subject":stream["subject"],"after":after,"limit":1,"wait_ms":wait_ms}),
            None,
        )
    };
    let created = read(&stream["after"], 3000);
    assert_eq!(
        created["events"][0]["data"],
        json!({"kind":"create","path":"sub/draft"}),
        "{created}"
    );
    assert_eq!(read(&stream["after"], 0)["events"], created["events"]);
    #[cfg(feature = "mcp-server")]
    let next = runtime.block_on(check_mcp_stream(control.clone(), stream, &created));
    #[cfg(not(feature = "mcp-server"))]
    let next = created["next"].clone();
    std::fs::rename(sub.join("draft"), sub.join("report")).unwrap();
    let renamed = read(&next, 3000);
    assert_eq!(
        renamed["events"][0]["data"],
        json!({"kind":"rename","from":"sub/draft","to":"sub/report"}),
        "{renamed}"
    );

    router.clear_live_owner(&origin).unwrap();
    assert_eq!(
        read(&stream["after"], 0)["status"],
        "authorization_unavailable"
    );
    std::fs::write(sub.join("offline"), b"v2").unwrap();
    reattach();
    let gap = read(&renamed["next"], 3000);
    assert_eq!(
        gap["events"][0]["data"],
        json!({"kind":"rescan_required"}),
        "{gap}"
    );
    assert_eq!(read(&stream["after"], 0)["events"], created["events"]);

    let target = json!({"ref":receipt["ref"]});
    call("jobs.cancel", target.clone(), Some("stop-dir-watch"));
    assert_eq!(
        call("jobs.get", target, None)["value"]["job"]["observation"]["state"],
        "cancelled"
    );
    std::fs::write(sub.join("later"), b"v3").unwrap();
    assert_eq!(read(&gap["next"], 100)["events"], json!([]));

    // Losing the watched directory itself ends the Job on its lifecycle channel.
    let ephemeral = dir.join("ephemeral");
    std::fs::create_dir(&ephemeral).unwrap();
    let request = json!({"turn":format!("{origin}/t:1"),"path":"ephemeral","on":["create"]});
    let watch = call("fs.watch", request, Some("vanishing-watch"));
    let before = call("jobs.get", json!({"ref":watch["ref"]}), None);
    std::fs::remove_dir(ephemeral).unwrap();
    let end = call(
        "jobs.get",
        json!({"ref":watch["ref"], "after":before["version"], "wait_ms":5000}),
        None,
    );
    assert_eq!(
        end["value"]["job"]["observation"]["state"], "failed",
        "{end}"
    );
}

#[cfg(feature = "mcp-server")]
async fn check_mcp_stream(
    control: Arc<aw_host::Control<Router>>,
    stream: &Value,
    page: &Value,
) -> Value {
    use rmcp::{model::*, ServiceExt};
    let (client_io, server_io) = tokio::io::duplex(65536);
    let (r, w) = tokio::io::split(server_io);
    let server = aw_mcp::server::ControlServer::new(control).unwrap();
    let serving = tokio::spawn(server.serve(r, w));
    let client = ClientConfig::new(Default::default(), Implementation::new("file-test", "1"))
        .serve(client_io)
        .await
        .unwrap();
    let args = json!({"subject":stream["subject"], "after":stream["after"], "limit":1});
    let response = client
        .call_tool_once(
            CallToolRequestParams::new("aw_events_read")
                .with_arguments(args.as_object().unwrap().clone()),
        )
        .await
        .unwrap();
    let CallToolResponse::Complete(result) = response else {
        panic!("expected a completed Event read")
    };
    assert_eq!(result.is_error, Some(false), "{result:?}");
    let mut replay = result.structured_content.unwrap();
    assert_eq!(replay["status"], page["status"]);
    assert_eq!(replay["events"], page["events"]);
    client.cancel().await.unwrap();
    serving.await.unwrap().unwrap();
    // The checkpoint is opaque. Resume from it through the raw Control surface.
    replay["next"].take()
}
