//! Real configured empty-baseline task restore. After RPC opens the Store,
//! the fixture uses SQLite CLI to fail final publication after encrypted
//! task custody. No runtime hook.
use super::{frame, frames, Temp};
use aw::{config, sessions};
use aw_agent_core::PrincipalId;
use aw_store::{AgentAdmission, QueueState, SecretStore, SessionBinding};
use aw_store_api::SessionBackend;
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    process::{Child, Command, Output, Stdio},
};

#[test]
#[ignore = "requires sqlite3 CLI for private fixture publication fault; run explicitly"]
fn configured_empty_baseline_tasks_recover_and_abandon_original_custody() {
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce).unwrap();
    let temp = Temp(std::env::temp_dir().join(format!(
        "aw-empty-baseline-task-{:032x}",
        u128::from_be_bytes(nonce)
    )));
    aw_platform::ensure_private_dir(&temp.0).unwrap();
    let root = temp.0.canonicalize().unwrap();
    let state = root.join("state");
    let controller_root = root.join("controller");
    let fresh = root.join("fresh");
    let pending = root.join("pending");
    let abandoned = root.join("abandoned");
    let wrong = root.join("wrong");
    let absent = root.join("absent");
    for path in [&controller_root, &fresh, &pending, &abandoned, &wrong] {
        aw_platform::ensure_private_dir(path).unwrap();
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let mut profile = config::builtins().remove("llama").unwrap();
    profile.base_url = url.clone();
    profile.api_key_env = None;
    profile.model = Some("fixture".into());
    profile.allow_insecure_http = true;
    let binding = SessionBinding {
        working_directory: controller_root.clone(),
        tool_root: controller_root.clone(),
        system_prompt: "fixture".into(),
        profile_hint: "llama".into(),
        model_hint: "fixture".into(),
        destination_fingerprint: sessions::destination_fingerprint(&profile).unwrap(),
    };
    let config_path = root.join("config.toml");
    aw_platform::open_private_new(&config_path).unwrap();
    let actor = PrincipalId::new(aw_platform::local_principal().unwrap()).unwrap();
    let open = || sessions::open_sqlite_owner(&state).unwrap();
    let store = open();
    let (session, branch) = store
        .create(&actor, "baseline controller", binding.clone())
        .unwrap();
    let info = store
        .agent_binding(&actor, &session.id, &branch.id)
        .unwrap();
    let project = format!(
        "/d:{}/i:{}/p:{}",
        info.domain_handle, info.identity_handle, info.project_handle
    );
    let controller = format!("{project}/a:{}", info.agent_handle);
    let sibling = store
        .fork(&actor, &session.id, "alternate", &branch.head)
        .unwrap();
    let selected = store
        .agent_binding(&actor, &session.id, &sibling.id)
        .unwrap()
        .canonical_ref();
    assert_ne!(controller, selected);
    let before = store.agent_get(&actor, &controller).unwrap();
    let history = store
        .checkpoint_create_history_only(&actor, &controller, None, "fixture:history")
        .unwrap();
    let auto = store
        .checkpoint_create_empty_auto(&actor, &controller, None, "fixture:auto")
        .unwrap();
    let other = store
        .create_workspace(&actor, None, "history source")
        .unwrap();
    let other_root = root.join("source-controller");
    aw_platform::ensure_private_dir(&other_root).unwrap();
    let (source, branch2) = store
        .create_in_workspace(
            &actor,
            "source",
            SessionBinding {
                working_directory: other_root.clone(),
                tool_root: other_root,
                ..binding
            },
            Some(&other.domain_id),
            Some(&other.id),
            None,
        )
        .unwrap();
    let src = store
        .agent_binding(&actor, &source.id, &branch2.id)
        .unwrap();
    let src_project = format!(
        "/d:{}/i:{}/p:{}",
        src.domain_handle, src.identity_handle, src.project_handle
    );
    assert_ne!(src_project, project);
    let imported = store
        .checkpoint_create_history_only(
            &actor,
            &format!("{src_project}/a:{}", src.agent_handle),
            None,
            "fixture:other",
        )
        .unwrap();
    drop(store);

    let command = || {
        let mut c = Command::new(env!("CARGO_BIN_EXE_aw"));
        c.current_dir(&controller_root);
        c
    };
    let spawn = |mut c: Command| {
        c.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let finish = |mut child: Child, input: &[u8]| -> Output {
        child.stdin.take().unwrap().write_all(input).unwrap();
        child.wait_with_output().unwrap()
    };
    let start_rpc = |path: &Path, args: &[&str]| {
        let mut c = command();
        c.args(["rpc", "--agent-stdio", "--agent-actor-owner", "--state-dir"])
            .arg(&state)
            .args([
                "--session-id",
                &session.id,
                "--session-branch",
                &branch.id,
                "--config-file",
            ])
            .arg(&config_path)
            .args([
                "--provider-profile",
                "llama",
                "--provider-base-url",
                &url,
                "--model-id",
                "fixture",
                "--security-allow-insecure-http",
                "--tools-mode",
                "off",
                "--agent-checkpoint-restore-root",
            ])
            .arg(path)
            .args(args);
        spawn(c)
    };
    let rpc_with = |path: &Path, args: &[&str], requests: &[Value]| {
        let input = requests
            .iter()
            .map(|r| format!("{r}\n"))
            .collect::<String>();
        frames(&finish(start_rpc(path, args), input.as_bytes()))
    };
    let rpc = |path: &Path, requests: &[Value]| rpc_with(path, &[], requests);
    fn reply<'a>(events: &'a [Value], id: &str, kind: &str) -> &'a Value {
        &events
            .iter()
            .find(|e| e["id"] == id && e["type"] == kind)
            .unwrap_or_else(|| panic!("missing {kind} for {id}: {events:?}"))["data"]
    }
    // Select a non-primary branch, never the latest Session or the main branch.
    let start = |path: &Path, target: &str, extra: &[&str]| {
        let mut c = command();
        c.args(["rpc", "--agent-stdio", "--state-dir"])
            .arg(path)
            .args(["--agent-ref", target, "--config-file"])
            .arg(&config_path)
            .args([
                "--provider-base-url",
                &url,
                "--security-allow-insecure-http",
                "--tools-mode",
                "off",
            ])
            .args(extra);
        c
    };
    let request = format!("{}\n", frame("selected", "agent_get", json!({})));
    for actor_owner in [false, true] {
        let mut c = start(&state, &selected, &[]);
        if actor_owner {
            c.arg("--agent-actor-owner");
        }
        let events = frames(&finish(spawn(c), request.as_bytes()));
        assert_eq!(
            events[0]["data"]["capabilities"]["actor_query"],
            actor_owner
        );
        assert_eq!(reply(&events, "selected", "response")["ref"], selected);
    }
    let missing = root.join("no-store");
    for mut c in [
        start(&missing, &selected, &[]),
        start(&state, &format!("{project}/a:missing"), &[]),
        start(&state, ".", &[]),
        start(&state, &selected, &["--session-id", &session.id]),
        start(&state, &selected, &["--session-branch", "main"]),
        start(&state, &selected, &["--session-resume"]),
        start(&state, &selected, &["--state-backend", "jsonl"]),
        start(&state, &selected, &["--state-memory-only"]),
        start(&state, &selected, &["--agent-system", "changed"]),
    ] {
        assert!(!c.output().unwrap().status.success(), "{c:?}");
    }
    assert!(!missing.exists());
    assert_eq!(open().list(&actor).unwrap().len(), 2);
    let task = "Restore history — fixture initial task.\n";
    let restore = |id: &str, checkpoint: &str| {
        frame(
            id,
            "checkpoint_restore",
            json!({"id":checkpoint,"title":id,"task":task}),
        )
    };
    let offline_with =
        |path: &Path, checkpoint: &str, id: &str, mode: &str, payload: &[u8], args: &[&str]| {
            let mut c = command();
            c.args(["checkpoint-restore", "--state-dir"])
                .arg(&state)
                .arg(path)
                .args([
                    checkpoint,
                    id,
                    "--session-title",
                    id,
                    "--agent-rpc-request",
                    mode,
                    "--agent-task-stdin",
                    "--agent-baseline-controller",
                    &controller,
                ])
                .args(args);
            finish(spawn(c), payload)
        };
    let offline = |path: &Path, checkpoint: &str, id: &str, mode: &str, payload: &[u8]| {
        offline_with(path, checkpoint, id, mode, payload, &[])
    };
    let verify = |value: &Value, path: &Path| {
        let store = open();
        let reference = value["agent"]["ref"].as_str().unwrap();
        let agent = store.agent_get(&actor, reference).unwrap();
        assert_eq!(agent.admission, AgentAdmission::Open);
        assert_eq!(agent.project_ref, project);
        assert_eq!(
            store
                .sandbox_grant_status(&actor, reference)
                .unwrap()
                .revision,
            0
        );
        let execution = store.agent_execution_binding(&actor, reference).unwrap();
        let sandbox = store
            .sandbox_get(&actor, agent.sandbox_ref.as_deref().unwrap())
            .unwrap();
        assert_eq!(sandbox.tool_root, path);
        assert!(sandbox.sources.is_empty());
        let queue = store
            .actor_queue_list(&actor, execution.session_id())
            .unwrap();
        assert_eq!(queue.len(), 1);
        assert_eq!(queue[0].state, QueueState::Pending);
        assert_eq!(queue[0].request.recipient_site, "local");
        assert_eq!(
            store
                .local_secret_store()
                .unwrap()
                .get(&queue[0].payload_ref)
                .unwrap()
                .as_slice(),
            task.as_bytes()
        );
        assert!(!value.to_string().contains("fixture initial task"));
        queue[0].clone()
    };

    let request = restore("fresh", &history.id);
    let events = rpc(
        &fresh,
        &[
            frame(
                "invalid",
                "checkpoint_restore",
                json!({"id":history.id,"task":""}),
            ),
            frame(
                "inherit",
                "checkpoint_restore",
                json!({"id":history.id,"task":task,"access":"inherit"}),
            ),
            request.clone(),
        ],
    );
    reply(&events, "invalid", "error");
    reply(&events, "inherit", "error");
    let result = reply(&events, "fresh", "response").clone();
    let first = verify(&result, &fresh);
    assert_eq!(result["source_coverage"], "none");
    assert_eq!(
        reply(&rpc(&absent, &[request]), "fresh", "response"),
        &result
    );
    let output = offline(
        &absent,
        &history.id,
        "fresh",
        "--agent-recover",
        task.as_bytes(),
    );
    assert!(
        output.status.success(),
        "applied replay: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap()["ref"],
        result["agent"]["ref"]
    );
    assert!(!offline(
        &absent,
        &history.id,
        "fresh",
        "--agent-abandon",
        task.as_bytes()
    )
    .status
    .success());

    // Fault injection only in this disposable database. Original Store
    // publication must roll back while retaining its real task custody.
    let db = state.join("sessions.sqlite3");
    let sql = |query: &str| {
        let output = Command::new("sqlite3")
            .arg("-batch")
            .arg(&db)
            .arg(query)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "fixture sqlite3: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    let interrupt = |path: &Path, args: &[&str], request: Value| -> Value {
        let id = request["id"].as_str().unwrap();
        // Store open validates the exact catalog. Wait for hello before
        // installing the fault, with the restore request still unsent.
        let mut child = start_rpc(path, args);
        let mut hello = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut hello)
            .unwrap();
        let hello: Value = serde_json::from_str(&hello).expect("RPC hello after Store open");
        assert_eq!(hello["type"], "hello");
        assert_eq!(hello["data"]["capabilities"]["checkpoint_restore"], true);
        sql("CREATE TRIGGER fixture_fail_baseline BEFORE INSERT ON audit
            WHEN NEW.action='construction.preparation'
              AND json_extract(NEW.data_json,'$.operation')='checkpoint_restore'
              AND json_extract(NEW.data_json,'$.state')='applied'
            BEGIN SELECT RAISE(ABORT,'fixture baseline publication'); END;");
        let output = finish(child, format!("{request}\n").as_bytes());
        sql("DROP TRIGGER fixture_fail_baseline");
        let events = frames(&output);
        assert_eq!(reply(&events, id, "error")["needs_inspection"], true);
        let receipt: Value = serde_json::from_str(&sql(&format!(
            "SELECT data_json FROM audit WHERE action='construction.preparation'
             AND json_extract(data_json,'$.request_id')='rpc:stdio:checkpoint-restore:{id}'
             AND json_extract(data_json,'$.state')='unknown'"
        )))
        .unwrap();
        let store = open();
        assert!(store
            .session(&actor, receipt["candidate"]["session"].as_str().unwrap())
            .is_err());
        assert!(store
            .sandbox_get(&actor, receipt["candidate"]["sandbox"].as_str().unwrap())
            .is_err());
        assert_eq!(
            store
                .local_secret_store()
                .unwrap()
                .get(receipt["task"]["payload_ref"].as_str().unwrap())
                .unwrap()
                .as_slice(),
            task.as_bytes()
        );
        receipt
    };

    let receipt = interrupt(&pending, &[], restore("pending", &auto.id));
    let retry = rpc(&pending, &[restore("pending", &auto.id)]);
    assert_eq!(reply(&retry, "pending", "error")["needs_inspection"], true);
    assert!(
        !offline(&pending, &auto.id, "pending", "--agent-recover", b"changed")
            .status
            .success()
    );
    assert!(!offline(
        &wrong,
        &auto.id,
        "pending",
        "--agent-recover",
        task.as_bytes()
    )
    .status
    .success());
    fs::write(pending.join("foreign"), b"keep").unwrap();
    assert!(!offline(
        &pending,
        &auto.id,
        "pending",
        "--agent-recover",
        task.as_bytes()
    )
    .status
    .success());
    assert_eq!(fs::read(pending.join("foreign")).unwrap(), b"keep");
    fs::remove_file(pending.join("foreign")).unwrap();
    let output = offline(
        &pending,
        &auto.id,
        "pending",
        "--agent-recover",
        task.as_bytes(),
    );
    assert!(
        output.status.success(),
        "original recovery: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let recovered: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(recovered["sandbox_ref"], receipt["candidate"]["sandbox"]);
    assert_eq!(recovered["source_coverage"], "auto_all_required");
    let replay = rpc(&absent, &[restore("pending", &auto.id)]);
    let recovered = reply(&replay, "pending", "response");
    let queue = verify(recovered, &pending);
    assert_eq!(queue.payload_ref, receipt["task"]["payload_ref"]);
    assert_eq!(
        queue.request.request_id,
        receipt["task"]["queue_request_id"]
    );
    assert_eq!(queue.payload_sha256, receipt["task"]["payload_sha256"]);

    let receipt = interrupt(&abandoned, &[], restore("abandoned", &history.id));
    fs::write(abandoned.join("foreign"), b"keep").unwrap();
    assert!(!offline(
        &absent,
        &history.id,
        "abandoned",
        "--agent-abandon",
        b"changed"
    )
    .status
    .success());
    for _ in 0..2 {
        let output = offline(
            &absent,
            &history.id,
            "abandoned",
            "--agent-abandon",
            task.as_bytes(),
        );
        assert!(
            output.status.success(),
            "abandonment: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            serde_json::from_slice::<Value>(&output.stdout).unwrap()["status"],
            "rejected"
        );
    }
    assert_eq!(fs::read(abandoned.join("foreign")).unwrap(), b"keep");
    reply(
        &rpc(&abandoned, &[restore("abandoned", &history.id)]),
        "abandoned",
        "error",
    );
    // Same-Domain, different source Project. Neither root nor history-only
    // selection admits this input; recovery uses the original queued ciphertext.
    use sha2::{Digest, Sha256};
    let digest = format!("{:x}", Sha256::digest(task.as_bytes()));
    let other_digest = format!("{:x}", Sha256::digest(b"different"));
    let cross = root.join("import");
    aw_platform::ensure_private_dir(&cross).unwrap();
    let request = |id: &str| {
        frame(
            id,
            "checkpoint_restore",
            json!({"id":imported.id,"title":id,"task":task,"project":project}),
        )
    };
    let approve = [
        "--agent-checkpoint-restore-history",
        &imported.id,
        "--agent-checkpoint-restore-task-sha256",
        &digest,
    ];
    let inspect = [
        "--agent-project",
        &project,
        "--agent-checkpoint-restore-task-sha256",
        &digest,
    ];
    let wrong_digest = [
        "--agent-project",
        &project,
        "--agent-checkpoint-restore-task-sha256",
        &other_digest,
    ];
    let cross_offline = |path: &Path, id: &str, mode: &str, args: &[&str]| {
        offline_with(path, &imported.id, id, mode, task.as_bytes(), args)
    };
    for args in [
        &approve[..0],
        &approve[..2],
        &[approve[0], approve[1], approve[2], &other_digest],
    ] {
        reply(
            &rpc_with(&cross, args, &[request("cross")]),
            "cross",
            "error",
        );
    }
    let held = interrupt(&cross, &approve, request("cross"));
    assert_eq!(
        reply(
            &rpc_with(&cross, &approve, &[request("cross")]),
            "cross",
            "error"
        )["needs_inspection"],
        true
    );
    for args in [&inspect[..2], &wrong_digest] {
        for mode in ["--agent-recover", "--agent-abandon"] {
            assert!(!cross_offline(&cross, "cross", mode, args).status.success());
        }
    }
    let output = cross_offline(&cross, "cross", "--agent-recover", &inspect);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let replay = rpc_with(&absent, &approve, &[request("cross")]);
    let queue = verify(reply(&replay, "cross", "response"), &cross);
    assert_eq!(queue.request.request_id, held["task"]["queue_request_id"]);
    assert_eq!(queue.payload_ref, held["task"]["payload_ref"]);
    assert_eq!(queue.payload_sha256, digest);
    assert!(
        !cross_offline(&absent, "cross", "--agent-abandon", &inspect)
            .status
            .success()
    );
    reply(&rpc(&absent, &[request("cross")]), "cross", "error");

    let rejected = interrupt(&wrong, &approve, request("reject"));
    // Rotate only the disposable Store's destination writer. Returning to the
    // same node is not the original epoch. No peer transport or provider runs.
    {
        let store = open();
        let key = ed25519_dalek::SigningKey::from_bytes(&[64; 32])
            .verifying_key()
            .to_bytes();
        let node = format!("node_{:x}", Sha256::digest(key));
        let hex = key
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        store
            .trust_awnet_peer(&node, &hex, "fixture writer")
            .unwrap();
        store
            .register_remote_machine(&actor, None, &node, None)
            .unwrap();
        let writer = store
            .workspace_writer(&actor, None, &session.workspace_id)
            .unwrap();
        let transfer = |epoch, to: &str| {
            store
                .failover_workspace_writer(
                    &actor,
                    None,
                    &session.workspace_id,
                    epoch,
                    to,
                    "fixture transfer",
                )
                .unwrap()
                .writer_epoch
        };
        let (_, pin) = store.select_local_agent(&actor, &selected, None).unwrap();
        let away = transfer(writer.writer_epoch, &node);
        assert!(store.select_local_agent(&actor, &selected, None).is_err());
        assert!(transfer(away, &writer.writer_node_id) > writer.writer_epoch);
        assert!(store.activate_local_agent(&actor, &pin).is_err());
    }
    let output = cross_offline(&wrong, "reject", "--agent-recover", &inspect);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains("original baseline restore boundary changed"));
    assert_eq!(
        open()
            .local_secret_store()
            .unwrap()
            .get(rejected["task"]["payload_ref"].as_str().unwrap())
            .unwrap()
            .as_slice(),
        task.as_bytes()
    );
    assert!(
        cross_offline(&absent, "reject", "--agent-abandon", &inspect)
            .status
            .success()
    );
    assert!(open()
        .local_secret_store()
        .unwrap()
        .get(rejected["task"]["payload_ref"].as_str().unwrap())
        .is_err());
    reply(
        &rpc_with(&wrong, &approve, &[request("reject")]),
        "reject",
        "error",
    );
    let store = open();
    assert!(store
        .local_secret_store()
        .unwrap()
        .get(receipt["task"]["payload_ref"].as_str().unwrap())
        .is_err());
    assert!(store
        .session(&actor, receipt["candidate"]["session"].as_str().unwrap())
        .is_err());
    assert_eq!(store.agent_get(&actor, &controller).unwrap(), before);
    let original = store
        .agent_execution_binding(&actor, result["agent"]["ref"].as_str().unwrap())
        .unwrap();
    assert_eq!(
        store
            .actor_queue_list(&actor, original.session_id())
            .unwrap(),
        vec![first]
    );
    assert!(matches!(listener.accept(), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock));
    assert!(!absent.exists());
}
