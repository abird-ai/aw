//! Actual executable, private Store/Git fixture and loopback provider.
//! The model only sees the approved native filesystem schema. Every
//! queue/Turn goes through the real stdio owner; no test-only host route.
#![cfg(all(feature = "workspace", unix))]

use aw::{config, sessions};
use aw_agent_core::{
    CheckpointPolicy, PrincipalId, SourceAccess, SourceDriverRegistry, SourceName,
};
use aw_git::source_driver::GitSourceDriver;
use aw_store::{
    AgentAdmission, AgentHistoryForkAccess, CheckpointRestoreRequest, SessionBinding, SessionStore,
};
use aw_store_api::SessionBackend;
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn frames(output: &Output) -> Vec<Value> {
    assert!(
        output.status.success(),
        "RPC failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn frame(id: &str, method: &str, params: Value) -> Value {
    json!({"v":1,"id":id,"method":method,"params":params})
}

fn settled<'a>(events: &'a [Value], id: &str) -> &'a Value {
    &events
        .iter()
        .find(|event| event["id"] == id && event["type"] == "settled")
        .unwrap_or_else(|| panic!("missing settlement for {id}: {events:?}"))["data"]
}

fn fixture_provider(layout: &Layout) -> (String, Arc<AtomicUsize>, thread::JoinHandle<()>) {
    let named = matches!(layout, Layout::Named);
    let expected = if matches!(layout, Layout::Linked) {
        11
    } else {
        12
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let thread = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(180);
        let (read_path, write_path) = if named {
            ("docs/tracked", "code/created")
        } else {
            ("tracked", "created")
        };
        while counter.load(Ordering::SeqCst) < expected {
            assert!(Instant::now() < deadline, "provider fixture deadline");
            let (mut socket, _) = match listener.accept() {
                Ok(value) => value,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10));
                    continue;
                }
                Err(error) => panic!("provider accept: {error}"),
            };
            socket
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            socket
                .set_write_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut bytes = Vec::new();
            let request: Value = loop {
                let mut chunk = [0; 4096];
                let n = socket.read(&mut chunk).unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&chunk[..n]);
                assert!(bytes.len() < 2 * 1024 * 1024);
                if let Some(end) = bytes.windows(4).position(|x| x == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&bytes[..end]);
                    let length: usize = headers
                        .lines()
                        .find_map(|line| {
                            let (key, value) = line.split_once(':')?;
                            key.eq_ignore_ascii_case("content-length")
                                .then(|| value.trim().parse().unwrap())
                        })
                        .unwrap();
                    if bytes.len() >= end + 4 + length {
                        break serde_json::from_slice(&bytes[end + 4..end + 4 + length]).unwrap();
                    }
                }
            };
            let mut names: Vec<_> = request["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|tool| tool["function"]["name"].as_str().unwrap())
                .collect();
            names.sort_unstable();
            let ordinal = counter.fetch_add(1, Ordering::SeqCst);
            if (3..6).contains(&ordinal) || (named && (8..=10).contains(&ordinal)) {
                assert_eq!(names, ["batch", "read", "write"]);
                let batch = request["tools"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|tool| tool["function"]["name"] == "batch")
                    .unwrap();
                let params = &batch["function"]["parameters"];
                assert!(params["properties"].get("background").is_none());
                assert!(!params.to_string().contains("bash"));
            } else {
                assert_eq!(names, ["read", "write"]);
            }
            if matches!(ordinal, 6 | 7 | 10) {
                // A real dispatched provider attempt: withdraw or kill the
                // owning process while waiting, without a fabricated reply.
                let _ = socket.read(&mut [0u8; 1]);
                continue;
            }
            let call = |id: &str, name: &str, args: Value| {
                (
                    json!({"tool_calls":[{"index":0,"id":id,"type":"function",
                    "function":{"name":name,"arguments":args.to_string()}}]}),
                    "tool_calls",
                )
            };
            let result = || {
                let message = request["messages"].as_array().unwrap().last().unwrap();
                assert_eq!(message["role"], "tool");
                message["content"].to_string()
            };
            let (delta, reason) = match ordinal {
                0 => call("read-0", "read", json!({"path":read_path})),
                1 => {
                    assert!(result().contains("fixture data"));
                    call(
                        "write-1",
                        "write",
                        json!({"path":write_path,"content":"native rpc"}),
                    )
                }
                2 => (json!({"content":"done"}), "stop"),
                3 if named => call(
                    "graph-3",
                    "batch",
                    json!({"ops":[
                        ["read",{"path":"outside"}],
                        ["write",{"path":"docs/forbidden","content":"no"},"1.fail"]
                    ]}),
                ),
                3 => call(
                    "graph-3",
                    "batch",
                    json!({"background":true,"ops":[
                        ["write",{"path":"forbidden","content":"no"}]
                    ]}),
                ),
                4 => call(
                    "graph-4",
                    "batch",
                    json!({"ops":[
                        ["read",{"path":read_path}],
                        ["write",{"path":write_path,"content":"foreground graph"}],
                        ["read",{"path":write_path}],
                        ["write",{"path":write_path,"content":"skipped"},"1.fail"]
                    ]}),
                ),
                5 => {
                    let text = result();
                    assert!(
                        text.contains("fixture data") && text.contains("foreground graph"),
                        "{text}"
                    );
                    (json!({"content":"done"}), "stop")
                }
                8 if named => call(
                    "graph-recovery",
                    "batch",
                    json!({"ops":[
                        ["read",{"path":read_path}],
                        ["read",{"path":write_path}],
                        ["write",{"path":write_path,"content":"skipped"},"1.fail"]
                    ]}),
                ),
                8 => call("read-recovery", "read", json!({"path":read_path})),
                9 => {
                    assert!(result().contains("fixture data"));
                    call(
                        "write-recovery",
                        "write",
                        json!({"path":write_path,"content":"recovery write"}),
                    )
                }
                11 => (json!({"content":"next input only"}), "stop"),
                _ => unreachable!(),
            };
            let body = format!(
                "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
                json!({"choices":[{"index":0,"delta":delta}]}),
                json!({"choices":[{"index":0,"delta":{},"finish_reason":reason}]})
            );
            write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
        }
    });
    (url, calls, thread)
}

#[test]
fn offline_agent_changes_use_the_manager_not_a_runtime_or_session_grant() {
    use aw_store::{ActorQueueRequest, AgentPermissions, QueueState, QueueTarget};

    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce).unwrap();
    let temp = Temp(std::env::temp_dir().join(format!(
        "aw-agent-access-{:032x}",
        u128::from_be_bytes(nonce)
    )));
    aw_platform::ensure_private_dir(&temp.0).unwrap();
    let root = temp.0.canonicalize().unwrap();
    let state = root.join("state");
    let manager = PrincipalId::new(aw_platform::local_principal().unwrap()).unwrap();
    let owner = PrincipalId::new("internal:fixture:other-owner").unwrap();
    let open = || sessions::open_sqlite_owner(&state).unwrap();
    let store = open();
    let (session, main) = store
        .create(
            &owner,
            "private",
            SessionBinding {
                working_directory: root.clone(),
                tool_root: root,
                system_prompt: "fixture".into(),
                profile_hint: "not-configured".into(),
                model_hint: "fixture".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )
        .unwrap();
    let branch = store
        .fork(&owner, &session.id, "other", &main.head)
        .unwrap();
    let pending = store
        .actor_queue_enqueue(
            &owner,
            ActorQueueRequest {
                request_id: "original".into(),
                session_id: session.id.clone(),
                branch_id: branch.id.clone(),
                recipient_site: "local".into(),
                sender: "r9g1a1g1".into(),
                message_id: 1,
                writer_epoch: store
                    .workspace_writer(&owner, None, &session.workspace_id)
                    .unwrap()
                    .writer_epoch,
                target: QueueTarget::Auto,
                priority: 0,
            },
            "private pending task",
        )
        .unwrap();
    assert_eq!(pending.state, QueueState::Pending);
    let primary = store
        .branch_agent_snapshot(&owner, &session.id, &main.id)
        .unwrap();
    let target = store
        .branch_agent_snapshot(&owner, &session.id, &branch.id)
        .unwrap();
    let agent = target.canonical_ref.as_str();
    let group = store
        .create_principal_group(&owner, None, "Managers", std::slice::from_ref(&manager))
        .unwrap();
    let user = group.member_refs().next().unwrap();
    let view = store
        .agent_access_set_ref(
            &owner,
            agent,
            &user,
            Some(AgentPermissions::VIEW_ONLY),
            target.rev,
        )
        .unwrap();

    let apply = |args: &[&str], rev: u64, id: &str| {
        Command::new(env!("CARGO_BIN_EXE_aw"))
            .args(["agent"])
            .args(args)
            .arg(agent)
            .arg("--state-dir")
            .arg(&state)
            .args(["--agent-rev", &rev.to_string(), "--agent-request-id", id])
            .output()
            .unwrap()
    };
    let admission =
        |state: &str, rev, id: &str| apply(&["admission", "--agent-state", state], rev, id);
    let set = |principal: &str, permissions: &str, rev, id: &str| {
        apply(
            &[
                "access",
                "set",
                "--agent-principal",
                principal,
                "--agent-permissions",
                permissions,
            ],
            rev,
            id,
        )
    };
    let success = |result: Output| -> Value {
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice(&result.stdout).unwrap()
    };
    let seed = store
        .agent_inputs_add(
            &owner,
            agent,
            &[aw_store::AgentInputAdd {
                text: "private seed".into(),
                intent: aw_store::AgentInputIntent::Followup { after: None },
                before: None,
                after: None,
            }],
            Some(1),
        )
        .unwrap();
    let draft = &seed.items[0].id;
    let inputs = |verb: &str, args: &[&str], body: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_aw"))
            .args(["agent", "inputs", verb, agent, "--state-dir"])
            .arg(&state)
            .args(args)
            .arg("--output-json")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(body.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    };
    let add = |body: &str| {
        inputs(
            "add",
            &["--agent-inputs-rev", "2", "--agent-operation-key", "batch"],
            body,
        )
    };
    let batch = r#"[{"text":"private first","intent":{"kind":"followup"}},{"text":"private second","intent":{"kind":"followup"}}]"#;
    let metadata = || success(inputs("list", &[], ""));
    let full = || success(inputs("list", &["--agent-include-text"], ""));
    drop(store);
    let plan = metadata();
    assert_eq!(plan["agent_ref"], agent);
    assert_eq!(plan["inputs_rev"], 2);
    assert_eq!(plan["items"][0]["id"], *draft);
    assert!(plan["items"][0].get("text").is_none());
    assert_eq!(full(), serde_json::to_value(&seed).unwrap());
    assert!(!add(batch).status.success(), "View cannot add a draft");
    assert!(!admission("held", view.rev, "viewer").status.success());
    assert!(!set(&user, r#"["view","manage"]"#, view.rev, "self")
        .status
        .success());

    // Manage via group alone. Neither private startup nor roster access is required.
    let store = open();
    let grant = store
        .agent_access_set_ref(
            &owner,
            agent,
            &group.reference,
            Some(AgentPermissions {
                manage: true,
                ..AgentPermissions::VIEW_ONLY
            }),
            view.rev,
        )
        .unwrap();
    assert!(store.select_local_agent(&manager, agent, None).is_err());
    let hold = || admission("held", grant.rev, "hold");
    assert!(!hold().status.success()); // exclusive owner
    drop(store);
    let held = success(hold());
    assert_eq!(held["ref"], agent);
    assert_eq!(held["admission"], "held");
    assert_eq!(held["rev"], grant.rev + 1);
    assert!(!admission("open", grant.rev, "stale").status.success());
    let rev = grant.rev + 1;
    assert_eq!(success(admission("held", rev, "no-op")), held);
    assert!(!admission("open", rev, "no-op").status.success());
    for invalid in [
        "[]",
        r#"["submit"]"#,
        r#"["view","view"]"#,
        r#"["view","unknown"]"#,
    ] {
        assert!(!set(&user, invalid, rev, "invalid").status.success());
    }
    assert!(!set(&target.owner_ref, "null", rev, "owner")
        .status
        .success());
    assert!(!set("/d:other/i:member", "null", rev, "foreign")
        .status
        .success());
    assert!(!add(batch).status.success(), "Manage is not Contribute");
    let replace = || set(&user, r#"["view","contribute","submit"]"#, rev, "change");
    let changed = success(replace());
    assert_eq!(
        changed["caller_permissions"],
        json!(["view", "contribute", "submit", "manage"])
    );
    assert_eq!(changed["rev"], rev + 1);
    assert!(changed.get("entries").is_none());
    assert!(!set(&user, "null", rev + 1, "change").status.success());
    // The held non-primary Agent has no driver. Each batch is atomic.
    let malformed = add(r#"[{"private invalid field":true}]"#);
    assert!(!malformed.status.success());
    assert!(!String::from_utf8_lossy(&malformed.stderr).contains("private invalid field"));
    assert!(!add(r#"[{"text":"first","intent":{"kind":"followup"}},{"text":"control","intent":{"kind":"steer","turn":1}}]"#).status.success());
    assert_eq!(metadata(), plan);
    let receipt = success(add(batch));
    assert_eq!(receipt["resulting_revision"], 3);
    assert_eq!(receipt["operation"], "add");
    assert_eq!(receipt["input_ids"].as_array().unwrap().len(), 2);
    assert!(!receipt.to_string().contains("private"));
    let first = receipt["input_ids"][0].as_str().unwrap();
    let second = receipt["input_ids"][1].as_str().unwrap();
    let edit = json!({"text":"private edit","after":first}).to_string();
    let amend = |rev: &str| {
        inputs(
            "edit",
            &[
                draft,
                "--agent-inputs-rev",
                rev,
                "--agent-operation-key",
                "move",
            ],
            &edit,
        )
    };
    assert!(!amend("2").status.success());
    let edited = success(amend("3"));
    assert_eq!(edited["resulting_revision"], 4);
    let current = full();
    let items = current["items"].as_array().unwrap();
    assert_eq!(
        items
            .iter()
            .map(|i| i["id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [first, draft, second]
    );
    assert_eq!(items[1]["text"], "private edit");
    assert_eq!(items[1]["creator"], target.owner_ref);
    assert_eq!(items[1]["last_editor"], user);
    assert_eq!(items[1]["source"], "host");
    let delete = |a: &str, b: &str| {
        inputs(
            "delete",
            &[
                a,
                b,
                "--agent-inputs-rev",
                "4",
                "--agent-operation-key",
                "remove-drafts",
            ],
            "",
        )
    };
    assert!(!delete(first, "original").status.success());
    assert!(!delete(first, first).status.success());
    assert_eq!(full(), current);
    let deleted = success(delete(second, first));
    assert_eq!(deleted["resulting_revision"], 5);
    assert_eq!(success(delete(first, second)), deleted);
    assert_eq!(success(amend("3")), edited);
    assert_eq!(success(add(batch)), receipt);
    assert!(!add(&batch.replace("first", "changed")).status.success());
    let remaining = metadata();
    assert_eq!(remaining["inputs_rev"], 5);
    assert_eq!(remaining["items"].as_array().unwrap().len(), 1);
    assert_eq!(remaining["items"][0]["id"], *draft);
    let removed = success(set(&user, "null", rev + 1, "remove"));
    assert_eq!(success(add(batch)), receipt); // View, but not Contribute
    assert!(!inputs(
        "delete",
        &[
            draft,
            "--agent-inputs-rev",
            "5",
            "--agent-operation-key",
            "fresh"
        ],
        ""
    )
    .status
    .success());
    assert_eq!(removed["caller_permissions"], json!(["view", "manage"]));
    assert_eq!(success(replace()), removed);
    let opened = success(admission("open", rev + 2, "open"));
    assert_eq!(opened["admission"], "open");
    assert_eq!(success(hold()), opened);

    // Revoking the last path commits even when the response cannot disclose the Agent.
    let leave = || set(&group.reference, "null", rev + 3, "leave");
    let opaque = json!({"status":"prior_invocation"});
    assert_eq!(success(leave()), opaque);
    assert_eq!(success(leave()), opaque);
    assert_eq!(success(hold()), opaque);
    assert!(!admission("held", rev + 4, "new").status.success());
    assert!(
        !add(batch).status.success(),
        "a replay still needs current View"
    );
    assert!(!inputs("list", &["--agent-include-text"], "")
        .status
        .success());
    let store = open();
    let acl = store.agent_access_list_ref(&owner, agent).unwrap();
    assert_eq!(acl.rev, rev + 4);
    assert!(acl.entries.is_empty());
    assert_eq!(
        store.agent_get(&owner, &primary.canonical_ref).unwrap(),
        primary
    );
    assert_eq!(
        store.actor_queue_list(&owner, &session.id).unwrap(),
        [pending]
    );
}

#[test]
fn configured_native_root_stdio_uses_original_actor_and_current_grant() {
    exercise_native_root_stdio(Layout::Standalone);
    exercise_native_root_stdio(Layout::Linked);
}

#[test]
fn configured_native_root_stdio_fences_named_graph_peers() {
    exercise_native_root_stdio(Layout::Named);
}

enum Layout {
    Standalone,
    Linked,
    Named,
}

fn exercise_native_root_stdio(layout: Layout) {
    let linked = matches!(layout, Layout::Linked);
    let named = matches!(layout, Layout::Named);
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).unwrap();
    let temp = Temp(std::env::temp_dir().join(format!(
        "aw-native-root-rpc-{:032x}",
        u128::from_be_bytes(nonce)
    )));
    aw_platform::ensure_private_dir(&temp.0).unwrap();
    let root = temp.0.canonicalize().unwrap();
    let state = root.join("state");
    let base = root.join("repo");
    let repo = if named {
        base.join("code")
    } else {
        base.clone()
    };
    let docs = base.join("docs");
    let initial = root.join("initial");
    let approvals = root.join("approval");
    let backing = if linked {
        root.join("backing")
    } else {
        repo.clone()
    };
    if named {
        aw_platform::ensure_private_dir(&base).unwrap();
        aw_platform::ensure_private_dir(&docs).unwrap();
        fs::write(base.join("outside"), "parent sentinel").unwrap();
    }
    for path in [&state, &backing, &initial, &approvals] {
        aw_platform::ensure_private_dir(path).unwrap();
    }
    let executable = std::env::var_os("AW_GIT")
        .map(PathBuf::from)
        .or_else(|| option_env!("AW_DEFAULT_GIT").map(PathBuf::from))
        .expect("trusted Git executable");
    let git_at = |path: &Path, args: &[&str]| {
        let output = Command::new(&executable)
            .current_dir(path)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Git fixture: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .unwrap()
            .trim_end()
            .to_owned()
    };
    let init = |path: &Path, text: &str| {
        git_at(path, &["init", "-q"]);
        git_at(path, &["config", "user.name", "Fixture"]);
        git_at(path, &["config", "user.email", "fixture@example.invalid"]);
        fs::write(path.join("tracked"), text).unwrap();
        git_at(path, &["add", "tracked"]);
        git_at(path, &["commit", "--no-gpg-sign", "-qm", "fixture"]);
    };
    if named {
        init(&docs, "fixture data");
        init(&backing, "different data");
    } else {
        init(&backing, "fixture data");
    }
    if linked {
        use std::os::unix::fs::PermissionsExt;
        git_at(
            &backing,
            &[
                "worktree",
                "add",
                "--detach",
                repo.to_str().unwrap(),
                "HEAD",
            ],
        );
        fs::set_permissions(&repo, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let git = |args: &[&str]| git_at(&repo, args);
    let head = git(&["rev-parse", "HEAD"]);
    let git_dir = PathBuf::from(git(&["rev-parse", "--absolute-git-dir"]));
    let common_dir = PathBuf::from(git(&[
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
    ]));
    let index = fs::read(git_dir.join("index")).unwrap();
    let backing_index = fs::read(common_dir.join("index")).unwrap();
    let linked_markers = linked.then(|| {
        [
            fs::read(repo.join(".git")).unwrap(),
            fs::read(git_dir.join("commondir")).unwrap(),
            fs::read(git_dir.join("gitdir")).unwrap(),
        ]
    });

    let (url, calls, provider) = fixture_provider(&layout);
    let mut profile = config::builtins().remove("llama").unwrap();
    profile.base_url = url.clone();
    profile.api_key_env = None;
    profile.model = Some("fixture".into());
    profile.allow_insecure_http = true;
    let fingerprint = sessions::destination_fingerprint(&profile).unwrap();
    let layout = |path: &Path| SessionBinding {
        working_directory: path.to_owned(),
        tool_root: path.to_owned(),
        system_prompt: "fixture".into(),
        profile_hint: "llama".into(),
        model_hint: "fixture".into(),
        destination_fingerprint: fingerprint.clone(),
    };
    let config_path = root.join("config.toml");
    aw_platform::open_private_new(&config_path).unwrap(); // empty config, no user credentials
    let manager = PrincipalId::new(aw_platform::local_principal().unwrap()).unwrap();
    let registry = SourceDriverRegistry::new();
    let handle = GitSourceDriver::new(&executable)
        .unwrap()
        .register(&registry)
        .unwrap();
    let store =
        SessionStore::open_with_sources(&state, registry.clone(), Default::default()).unwrap();
    let (parent, branch) = store.create(&manager, "fixture", layout(&initial)).unwrap();
    let info = store
        .agent_binding(&manager, &parent.id, &branch.id)
        .unwrap();
    let parent_ref = format!(
        "/d:{}/i:{}/p:{}/a:{}",
        info.domain_handle, info.identity_handle, info.project_handle, info.agent_handle
    );
    let history = store
        .checkpoint_create_history_only(&manager, &parent_ref, None, "fixture:history")
        .unwrap();
    let name = SourceName::new("code").unwrap();
    let binding = store
        .source_driver(&handle)
        .unwrap()
        .binding(
            &repo,
            name.clone(),
            SourceAccess::ReadWrite,
            CheckpointPolicy::Required,
        )
        .unwrap();
    let mut bindings = vec![binding];
    if named {
        bindings.push(
            store
                .source_driver(&handle)
                .unwrap()
                .binding(
                    &docs,
                    SourceName::new("docs").unwrap(),
                    SourceAccess::ReadOnly,
                    CheckpointPolicy::Required,
                )
                .unwrap(),
        );
    }
    let restored = store
        .checkpoint_restore_baseline(
            &manager,
            &CheckpointRestoreRequest {
                checkpoint: history.id,
                project: None,
                title: None,
                access: AgentHistoryForkAccess::Private,
                task: None,
            },
            &layout(&base),
            &bindings,
            "fixture:baseline",
            "local",
        )
        .unwrap();
    let reference = restored.agent.canonical_ref;
    let execution = store.agent_execution_binding(&manager, &reference).unwrap();
    let session = execution.session_id().to_owned();
    let branch = execution.branch_id().to_owned();
    let owner = store.session(&manager, &session).unwrap().owner;
    let before = store.agent_get(&manager, &reference).unwrap();
    assert_eq!(before.admission, AgentAdmission::Held);
    let sandbox = store
        .sandbox_get(&manager, before.sandbox_ref.as_deref().unwrap())
        .unwrap();
    let mut approval = json!({
        "version":1,"store_directory":state,"store_generation":store.local_process_info().unwrap().store_generation,
        "manager":manager,"actor":owner,"agent_ref":reference,"sandbox_ref":sandbox.canonical_ref,
        "sandbox_rev":sandbox.rev,"policy_ref":"host:fixture-native-root","base":base,
        "directories":[{"name":name,"repository":repo,
            "repository_identity":aw_platform::DirectoryIdentity::open(&repo).unwrap().identity().unwrap(),
            "binding_rev":sandbox.sources[0].binding_rev,"access":"read_write"}]
    });
    if named {
        approval["directories"].as_array_mut().unwrap().push(json!({
            "name":"docs","repository":docs,
            "repository_identity":aw_platform::DirectoryIdentity::open(&docs).unwrap().identity().unwrap(),
            "binding_rev":sandbox.sources[1].binding_rev,"access":"read_only"
        }));
    }
    let approval_path = approvals.join("git-native.json");
    aw_platform::open_private_new(&approval_path)
        .unwrap()
        .write_all(&serde_json::to_vec(&approval).unwrap())
        .unwrap();
    if !named {
        // No live-owner bypass, implicit origin or approval file for offline discovery.
        let inspect = |args: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_aw"))
                .env("AW_GIT", &executable)
                .env("AW_STATE_DIR", &state)
                .args(args)
                .arg("--output-json")
                .output()
                .unwrap()
        };
        assert!(!inspect(&["agent", "get", &reference]).status.success());
        assert!(!inspect(&["agent", "history", &reference]).status.success());
        let domain = &info.domain_handle;
        let group = store
            .create_principal_group(
                &manager,
                Some(domain),
                "Reviewers",
                std::slice::from_ref(&manager),
            )
            .unwrap();
        let draft = store
            .agent_inputs_add(
                &manager,
                &parent_ref,
                &[aw_store::AgentInputAdd {
                    text: "not in inspection".into(),
                    intent: aw_store::AgentInputIntent::Followup { after: None },
                    before: None,
                    after: None,
                }],
                Some(1),
            )
            .unwrap();
        drop(store);
        let read = |args: &[&str]| -> Value {
            let result = inspect(args);
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            serde_json::from_slice(&result.stdout).unwrap()
        };
        let domains = read(&["domain", "discover", "--domain-limit", "1"]);
        let domain_ref = format!("/d:{domain}");
        assert_eq!(domains["next_cursor"], domain_ref);
        assert_eq!(read(&["domain", "get", &domain_ref]), domains["items"][0]);
        assert!(!inspect(&["domain", "get", domain]).status.success());
        let tail = read(&["domain", "discover", "--domain-cursor", &domain_ref]);
        assert_eq!(tail["items"], json!([]));
        // Existing administrative clients consume an array of DomainInfo records.
        let admin = read(&["domain", "list"]);
        assert_eq!(admin[0]["id"], *domain);
        assert_eq!(
            domains["items"][0],
            json!({"ref":domain_ref, "name":admin[0]["name"]})
        );
        let metadata = read(&[
            "principal",
            "list",
            "--domain-id",
            domain,
            "--principal-limit",
            "1",
        ]);
        assert_eq!(metadata["next_cursor"], group.reference);
        let item = read(&["principal", "get", &group.reference]);
        assert_eq!(metadata["items"][0], item);
        assert_eq!(
            item,
            json!({"ref":group.reference, "kind":"group", "name":"Reviewers"})
        );
        let users = read(&[
            "principal",
            "list",
            "--domain-id",
            domain,
            "--principal-cursor",
            &group.reference,
        ]);
        let member = format!("/d:{domain}/i:{}", info.identity_handle);
        assert_eq!(users["items"][0]["ref"], member);
        let groups = read(&["group", "list", "--domain-id", domain, "--group-limit", "1"]);
        assert_eq!(
            groups["items"][0],
            json!({"ref":group.reference,"name":"Reviewers","rev":1})
        );
        let roster = read(&["group", "get", &group.reference]);
        assert_eq!(roster["members"], json!([member]));
        assert!(!inspect(&["group", "get", &member]).status.success());
        if !linked {
            let members = json!([member, member]).to_string();
            let create = [
                "group",
                "create",
                "--domain-id",
                domain,
                "--group-name",
                "Team",
                "--group-members",
                &members,
                "--group-request-id",
                "team",
            ];
            let made = read(&create);
            let reference = made["ref"].as_str().unwrap();
            assert_eq!(made, json!({"ref": reference, "rev": 1}));
            let rename = [
                "group",
                "edit",
                reference,
                "--group-name",
                "Operators",
                "--group-rev",
                "1",
                "--group-request-id",
                "rename",
            ];
            assert_eq!(read(&rename)["rev"], 2);
            assert_eq!(
                read(&["group", "get", reference]),
                json!({"ref": reference, "rev": 2, "name": "Operators", "members": [member]})
            );
            let clear = [
                "group",
                "edit",
                reference,
                "--group-members",
                "[]",
                "--group-rev",
                "2",
                "--group-request-id",
                "clear",
            ];
            assert_eq!(read(&clear)["rev"], 3);
            assert_eq!(read(&["group", "get", reference])["members"], json!([]));
            let delete = [
                "group",
                "delete",
                reference,
                "--group-rev",
                "3",
                "--group-request-id",
                "delete",
            ];
            assert_eq!(read(&delete), json!({"ref": reference, "rev": 4}));
            assert_eq!(read(&create), made);
            assert_eq!(read(&rename)["rev"], 2);
            assert_eq!(read(&delete)["rev"], 4);
            assert!(!inspect(&["group", "get", reference]).status.success());
            assert!(!inspect(&[
                "group",
                "edit",
                &member,
                "--group-name",
                "User",
                "--group-rev",
                "1",
                "--group-request-id",
                "wrong-kind"
            ])
            .status
            .success());
        }
        let projects = read(&["project", "list"]);
        let project = projects["items"][0]["ref"].as_str().unwrap();
        assert_eq!(project, before.project_ref);
        assert_eq!(read(&["project", "get", project]), projects["items"][0]);
        assert_eq!(
            read(&["project", "list", "--project-principal", &member]),
            projects
        );
        assert!(
            !inspect(&["project", "list", "--project-principal", &group.reference])
                .status
                .success()
        );
        let list =
            |option, value| read(&["agent", "list", "--agent-project", project, option, value]);
        let page = list("--agent-limit", "1");
        let cursor = page["next_cursor"].as_str().unwrap();
        assert_eq!(page["items"][0]["ref"], cursor);
        let rest = list("--agent-cursor", cursor);
        assert!(rest["next_cursor"].is_null());
        assert_eq!(rest["items"].as_array().unwrap().len(), 1);
        let snapshot = read(&["agent", "get", &reference]);
        let found = if cursor == reference { &page } else { &rest };
        assert_eq!(snapshot, found["items"][0]);
        assert_eq!(snapshot["rev"], before.rev);
        assert_eq!(snapshot["admission"], "held");
        let history = read(&["agent", "history", &reference]);
        assert_eq!(history["inspection_only"], true);
        assert_eq!(history["agent_ref"], reference);
        assert_eq!(history["title"], snapshot["title"]);
        assert_eq!(history["history"]["turns"], json!([]));
        assert!(history.get("session").is_none() && history.get("branch").is_none());
        assert!(!inspect(&["agent", "history", &session]).status.success());
        // Even a manager at the exact revision needs an independently approved source.
        let reopen = inspect(&[
            "agent",
            "admission",
            &reference,
            "--agent-state",
            "open",
            "--agent-rev",
            &before.rev.to_string(),
            "--agent-request-id",
            "unapproved",
        ]);
        assert!(!reopen.status.success());
        assert_eq!(read(&["agent", "get", &reference]), snapshot);
        let access = read(&["agent", "access", "list", &reference]);
        assert_eq!(access["ref"], reference);
        assert_eq!(access["rev"], before.rev);
        assert_eq!(access["owner"], member);
        assert_eq!(access["entries"], json!([]));
        assert_eq!(access["access_generation"], snapshot["access_generation"]);
        assert_eq!(
            access["audience"],
            json!({"principals":1,"active_viewers":1})
        );
        assert!(!inspect(&["agent", "access", "list", &session])
            .status
            .success());
        // A frozen non-primary Agent handle can itself be the branch handle.
        // The public ref stays intact, but neither raw locator is a field.
        assert_eq!(snapshot["ref"], reference);
        let text = snapshot.to_string();
        assert!(!text.contains(&session) && !text.contains(&format!("\"{branch}\"")));
        // Rename the other Agent without touching this held admission.
        let other = if cursor == reference { &rest } else { &page };
        let other = &other["items"][0];
        let target = other["ref"].as_str().unwrap();
        assert_eq!(target, parent_ref);
        let mut expected = other.clone();
        expected["inputs"] = json!({"inputs_rev":draft.inputs_rev,"staged":1});
        expected["work"] = json!({"state":"idle","queued":"0","current_turn":"1"});
        assert_eq!(
            read(&["agent", "get", "--agent-summaries", target]),
            expected
        );
        let revision = other["rev"].to_string();
        let edit = [
            "agent",
            "edit",
            target,
            "--agent-rev",
            &revision,
            "--agent-title",
            "Local only",
        ];
        let renamed = read(&edit);
        assert_eq!(renamed["title"], "Local only");
        assert_eq!(renamed["rev"], other["rev"].as_u64().unwrap() + 1);
        assert!(!inspect(&edit).status.success());
        assert_eq!(read(&["agent", "get", target]), renamed);
        assert_eq!(read(&["agent", "get", &reference]), snapshot);
        assert!(!Command::new(env!("CARGO_BIN_EXE_aw"))
            .env("AW_STATE_DIR", &state)
            .args(["session", "title", &session, "all branches"])
            .output()
            .unwrap()
            .status
            .success());
        assert!(!inspect(&["agent", "get", &session]).status.success());
        assert!(!inspect(&["agent", "list"]).status.success());
        assert!(
            !inspect(&["agent", "--session-id", &session, "get", &reference])
                .status
                .success()
        );
    } else {
        drop(store);
    }

    let spawn =
        |native: bool, grant: Option<u64>, open: Option<u64>, tools: &str, extras: &[&str]| {
            let mut command = Command::new(env!("CARGO_BIN_EXE_aw"));
            command
                .current_dir(&initial)
                .env("AW_GIT", &executable)
                .args(["rpc", "--agent-stdio", "--agent-actor-owner", "--state-dir"])
                .arg(&state);
            if linked || named {
                command.args(["--session-id", &session, "--session-branch", &branch]);
            } else {
                command.args(["--agent-ref", &reference]);
            }
            command.arg("--config-file").arg(&config_path).args([
                "--provider-profile",
                "llama",
                "--provider-base-url",
                &url,
                "--model-id",
                "fixture",
                "--security-allow-insecure-http",
                "--provider-timeout",
                "10",
                "--provider-idle-timeout",
                "10",
            ]);
            if native {
                command
                    .arg("--agent-native-source-root")
                    .arg(&approvals)
                    .args(["--tools-mode", "rw", "--tools-allow", tools]);
            }
            if let Some(rev) = grant {
                command
                    .arg("--agent-native-source-grant-rev")
                    .arg(rev.to_string());
            }
            if let Some(rev) = open {
                command
                    .arg("--agent-native-source-open-rev")
                    .arg(rev.to_string());
            }
            command.args(extras);
            command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        };
    let invoke = |native, grant, open, tools: &str, extras: &[&str], input: &[Value]| {
        let mut child = spawn(native, grant, open, tools, extras);
        let mut stdin = child.stdin.take().unwrap();
        for request in input {
            writeln!(stdin, "{request}").unwrap();
        }
        drop(stdin);
        child.wait_with_output().unwrap()
    };
    for result in [
        invoke(false, None, None, "", &[], &[]),
        invoke(true, None, Some(before.rev), "read,write", &[], &[]),
        invoke(true, Some(0), None, "read,write", &[], &[]),
        invoke(true, Some(0), Some(before.rev + 1), "read,write", &[], &[]),
        invoke(true, Some(0), Some(before.rev), "read,bash", &[], &[]),
        invoke(true, Some(0), Some(before.rev), "batch", &[], &[]),
        invoke(true, Some(0), Some(before.rev), "bread,batch", &[], &[]),
        invoke(true, Some(0), Some(before.rev), "batch,read,bash", &[], &[]),
        invoke(
            true,
            Some(0),
            Some(before.rev),
            "read,write",
            &["--agent-checkpoint-create"],
            &[],
        ),
    ] {
        assert!(
            !result.status.success(),
            "unsupported startup reached stdio"
        );
    }
    if named {
        let mut partial = approval.clone();
        partial["directories"].as_array_mut().unwrap().pop();
        fs::write(&approval_path, serde_json::to_vec(&partial).unwrap()).unwrap();
        assert!(!invoke(
            true,
            Some(0),
            Some(before.rev),
            "read,write,batch",
            &[],
            &[]
        )
        .status
        .success());
    }
    let mut wrong = approval.clone();
    wrong["directories"][0]["repository_identity"] = json!([0, 0]);
    fs::write(&approval_path, serde_json::to_vec(&wrong).unwrap()).unwrap();
    assert!(
        !invoke(true, Some(0), Some(before.rev), "read,write", &[], &[])
            .status
            .success()
    );
    fs::write(&approval_path, serde_json::to_vec(&approval).unwrap()).unwrap();
    let store =
        SessionStore::open_with_sources(&state, registry.clone(), Default::default()).unwrap();
    assert_eq!(store.agent_get(&manager, &reference).unwrap(), before);
    assert_eq!(
        store
            .sandbox_grant_status(&manager, &reference)
            .unwrap()
            .revision,
        0
    );
    drop(store);
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    let first = frames(&invoke(
        true,
        Some(0),
        Some(before.rev),
        "read,write",
        &[],
        &[
            frame("raw", "prompt", json!({"text":"unowned prompt"})),
            frame(
                "enqueue",
                "actor_enqueue",
                json!({"request_id":"fixture-first","message_id":1,"text":"first native task"}),
            ),
            frame("step", "actor_step", json!({})),
            frame(
                "pending",
                "actor_enqueue",
                json!({"request_id":"fixture-pending","message_id":20,"text":"second native task"}),
            ),
        ],
    ));
    assert_eq!(first[0]["data"]["capabilities"]["actor_step"], true);
    assert_eq!(first[0]["data"]["capabilities"]["prompt"], false);
    assert!(first.iter().any(|event| event["id"] == "raw"
        && event["type"] == "error"
        && event["data"]["code"] == "unsupported_method"));
    assert_eq!(first[0]["data"]["capabilities"]["agent_create"], false);
    assert_eq!(
        first[0]["data"]["capabilities"]["sandbox_sources_set"],
        false
    );
    assert_eq!(settled(&first, "enqueue")["status"], "settled");
    let turn = settled(&first, "step");
    assert_eq!(turn["status"], "settled", "{first:?}");
    assert_eq!(turn["result"]["outcome"], "completed", "{turn:?}");
    assert_eq!(settled(&first, "pending")["status"], "settled");
    assert_eq!(fs::read(repo.join("created")).unwrap(), b"native rpc");
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    let store =
        SessionStore::open_with_sources(&state, registry.clone(), Default::default()).unwrap();
    assert_eq!(
        store.agent_get(&manager, &reference).unwrap().admission,
        AgentAdmission::Open
    );
    let grant = store.sandbox_grant_status(&manager, &reference).unwrap();
    assert_eq!(grant.revision, 1);
    assert_eq!(
        store
            .read_agent_branch_view(&owner, &session, &branch)
            .unwrap()
            .history
            .turns
            .len(),
        1
    );
    let current = store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap();
    assert!(current.rev > sandbox.rev);
    assert_eq!(current.sources, sandbox.sources);
    let first_id = aw_store::queued_input_request_id(&session, "fixture-first");
    let first_fact = store.actor_input_fact(&owner, &session, &first_id).unwrap();
    drop(store);
    // A new process cannot reuse stale approval revision or grant evidence.
    assert!(
        !invoke(true, Some(grant.revision), None, "read,write", &[], &[])
            .status
            .success()
    );
    approval["sandbox_rev"] = json!(current.rev);
    fs::write(&approval_path, serde_json::to_vec(&approval).unwrap()).unwrap();
    assert!(!invoke(true, Some(0), None, "read,write", &[], &[])
        .status
        .success());
    assert_eq!(calls.load(Ordering::SeqCst), 3);
    let second = frames(&invoke(
        true,
        Some(grant.revision),
        None,
        "read,write,batch",
        &[],
        &[
            frame(
                "original",
                "actor_query",
                json!({"operation":{
                    "op":"query_input", "request_id":first_id
                }}),
            ),
            frame(
                "not-a-query",
                "actor_query",
                json!({"operation":{
                    "op":"delete_queue", "request_id":"fixture-pending"
                }}),
            ),
            frame("resume-step", "actor_step", json!({})),
            frame("idle", "actor_step", json!({})),
        ],
    ));
    let original = second
        .iter()
        .find(|event| event["id"] == "original")
        .unwrap();
    assert_eq!(original["type"], "response");
    assert_eq!(
        original["data"],
        json!({
            "kind":"input", "request_id":first_id,
            "turn_id":first_fact.admission.turn_id, "state":"settled", "note":first_fact.note,
        })
    );
    assert!(second
        .iter()
        .any(|event| event["id"] == "not-a-query" && event["type"] == "error"));
    assert_eq!(
        settled(&second, "resume-step")["result"]["outcome"],
        "completed",
        "{second:?}"
    );
    assert_eq!(settled(&second, "idle")["status"], "idle");
    assert_eq!(calls.load(Ordering::SeqCst), 6);
    let store =
        SessionStore::open_with_sources(&state, registry.clone(), Default::default()).unwrap();
    let view = store
        .read_agent_branch_view(&owner, &session, &branch)
        .unwrap();
    assert_eq!(view.history.turns.len(), 2);
    assert_eq!(view.history.turns[1].prompt, "second native task");
    let records = &view.history.turns[1].tool_records;
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|r| r.call.name == "batch"));
    if named {
        let failed = records[0].output.as_ref().unwrap();
        assert!(
            failed.is_error && !failed.content.contains("parent sentinel"),
            "{failed:?}"
        );
        assert!(!docs.join("forbidden").exists());
    } else {
        assert_eq!(records[0].status, aw_agent_core::ToolStatus::Denied);
    }
    assert_eq!(records[1].status, aw_agent_core::ToolStatus::Succeeded);
    assert!(!repo.join("forbidden").exists());
    assert_eq!(fs::read(repo.join("created")).unwrap(), b"foreground graph");
    let after = store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap();
    // Settled write-capable nodes advance the fence even on a known refusal.
    assert_eq!(after.rev, current.rev + 1 + u64::from(named));
    assert_eq!(after.sources, current.sources);
    assert!(store
        .actor_queue_list(&owner, &session)
        .unwrap()
        .iter()
        .all(|fact| fact.state == aw_store::QueueState::Settled));
    assert_eq!(
        store
            .sandbox_grant_status(&manager, &reference)
            .unwrap()
            .revision,
        2
    );
    assert!(store.activate(&owner, &session, &branch).is_err());
    approval["sandbox_rev"] = json!(after.rev);
    drop(store);
    fs::write(&approval_path, serde_json::to_vec(&approval).unwrap()).unwrap();

    // Keep the same real executable and provider fixture. A duplicate
    // transport identity and malformed withdrawal must do nothing;
    // then withdraw during the actual seventh, in-flight provider call.
    let mut child = spawn(true, Some(2), None, "read,write", &[]);
    let mut stdin = child.stdin.take().unwrap();
    for request in [
        frame("used-id", "get_state", json!({})),
        frame("used-id", "native_source_withdraw", json!({})),
        frame(
            "bad-withdraw",
            "native_source_withdraw",
            json!({"ref":"another"}),
        ),
        frame(
            "third",
            "actor_enqueue",
            json!({"request_id":"fixture-third","message_id":40,"text":"cancel active task"}),
        ),
        frame(
            "fourth",
            "actor_enqueue",
            json!({"request_id":"fixture-fourth","message_id":50,"text":"keep pending task"}),
        ),
        frame("active-step", "actor_step", json!({})),
    ] {
        writeln!(stdin, "{request}").unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while calls.load(Ordering::SeqCst) != 7 {
        if Instant::now() >= deadline || child.try_wait().unwrap().is_some() {
            let _ = child.kill();
            drop(stdin);
            let output = child.wait_with_output().unwrap();
            panic!(
                "provider was not dispatched after rejected withdrawal: {} {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        thread::sleep(Duration::from_millis(10));
    }
    for request in [
        frame("withdraw", "native_source_withdraw", json!({})),
        frame("withdraw-again", "native_source_withdraw", json!({})),
        frame("blocked-step", "actor_step", json!({})),
        frame(
            "queue-state",
            "actor_query",
            json!({"operation":{"op":"list_queue"}}),
        ),
    ] {
        writeln!(stdin, "{request}").unwrap();
    }
    drop(stdin);
    let third = frames(&child.wait_with_output().unwrap());
    assert_eq!(
        third[0]["data"]["capabilities"]["native_source_withdraw"],
        true
    );
    assert!(third
        .iter()
        .any(|event| event["id"] == "used-id" && event["data"]["code"] == "duplicate_request_id"));
    assert!(third
        .iter()
        .any(|event| event["id"] == "bad-withdraw" && event["type"] == "error"));
    let withdrawn = third
        .iter()
        .find(|event| event["id"] == "withdraw" && event["type"] == "response")
        .unwrap();
    assert_eq!(withdrawn["data"]["admission"], "withdrawn");
    assert_eq!(withdrawn["data"]["newly_withdrawn"], true);
    assert_eq!(withdrawn["data"]["cancel_requested"], true);
    assert_eq!(withdrawn["data"]["durable_grant"], "unchanged");
    let repeated = third
        .iter()
        .find(|event| event["id"] == "withdraw-again" && event["type"] == "response")
        .unwrap();
    assert_eq!(repeated["data"]["newly_withdrawn"], false);
    let cancelled = settled(&third, "active-step");
    assert_eq!(cancelled["status"], "settled", "{third:?}");
    assert_eq!(cancelled["result"]["outcome"], "cancelled", "{cancelled:?}");
    assert_eq!(
        cancelled["result"]["attempts"][0]["outcome"],
        "failed_or_cancelled"
    );
    assert_eq!(cancelled["result"]["attempts"][0]["usage_verified"], false);
    assert_eq!(
        settled(&third, "blocked-step")["status"],
        "unknown_or_rejected"
    );
    let store =
        SessionStore::open_with_sources(&state, registry.clone(), Default::default()).unwrap();
    let view = store
        .read_agent_branch_view(&owner, &session, &branch)
        .unwrap();
    assert_eq!(view.history.turns.len(), 3);
    assert_eq!(
        view.history.turns[2].outcome,
        aw_agent_core::Outcome::Cancelled
    );
    assert!(view.branch.active_run.is_none());
    let queue = store.actor_queue_list(&owner, &session).unwrap();
    assert_eq!(
        queue
            .iter()
            .filter(|fact| fact.state == aw_store::QueueState::Settled)
            .count(),
        3
    );
    assert_eq!(
        queue
            .iter()
            .filter(|fact| fact.state == aw_store::QueueState::Pending)
            .count(),
        1
    );
    let grant = store.sandbox_grant_status(&manager, &reference).unwrap();
    assert_eq!(grant.revision, 3);
    assert!(grant.active);
    assert_eq!(calls.load(Ordering::SeqCst), 7);
    approval["sandbox_rev"] = json!(
        store
            .sandbox_get(&manager, &sandbox.canonical_ref)
            .unwrap()
            .rev
    );
    drop(store);
    fs::write(&approval_path, serde_json::to_vec(&approval).unwrap()).unwrap();

    // Actual process loss before ANY source-tool intent. The original
    // Run must be recoverable even though there is no source claim.
    let mut child = spawn(true, Some(3), None, "read,write", &[]);
    let mut stdin = child.stdin.take().unwrap();
    for request in [
        frame(
            "fifth",
            "actor_enqueue",
            json!({"request_id":"fixture-fifth","message_id":60,"text":"write after recovery","priority":1}),
        ),
        frame("crash", "actor_step", json!({})),
    ] {
        writeln!(stdin, "{request}").unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while calls.load(Ordering::SeqCst) != 8 {
        if Instant::now() >= deadline || child.try_wait().unwrap().is_some() {
            let _ = child.kill();
            drop(stdin);
            let output = child.wait_with_output().unwrap();
            panic!(
                "pre-tool crash fixture did not dispatch: {} {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        thread::sleep(Duration::from_millis(10));
    }
    child.kill().unwrap();
    drop(stdin);
    assert!(!child.wait_with_output().unwrap().status.success());
    let store =
        SessionStore::open_with_sources(&state, registry.clone(), Default::default()).unwrap();
    let recovered = store
        .read_agent_branch_view(&owner, &session, &branch)
        .unwrap();
    assert_eq!(recovered.history.turns.len(), 4);
    let interrupted = &recovered.history.turns[3];
    assert_eq!(interrupted.outcome, aw_agent_core::Outcome::Failed);
    assert!(interrupted.tool_records.is_empty());
    assert!(!recovered.history.needs_reconciliation);
    assert_eq!(interrupted.invocations[0].outcome, "interrupted_unknown");
    assert!(!interrupted.invocations[0].usage_verified);
    assert!(recovered.branch.active_run.is_none());
    let queue = store
        .actor_queue_fact(&owner, &session, "fixture-fourth")
        .unwrap();
    assert_eq!(queue.state, aw_store::QueueState::Accepted);
    assert_eq!(
        store
            .actor_queue_fact(&owner, &session, "fixture-fifth")
            .unwrap()
            .state,
        aw_store::QueueState::Pending
    );
    let input_id = aw_store::queued_input_request_id(&session, "fixture-fourth");
    let input = store.actor_input_fact(&owner, &session, &input_id).unwrap();
    assert_eq!(input.state, aw_store::InputAdmissionState::Dispatching);
    let sandbox_before = store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap();
    let store_id = store.store_id().unwrap();
    let store_generation = store.local_process_info().unwrap().store_generation;
    drop(store);
    let reconcile = |command: &str, turn: u64| {
        Command::new(env!("CARGO_BIN_EXE_aw"))
            .env("AW_GIT", &executable)
            .args([command, "--state-dir"])
            .arg(&state)
            .arg(&reference)
            .arg(turn.to_string())
            .output()
            .unwrap()
    };
    let disposition = |output: Output| -> Value {
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let native = "native-turn-reconcile";
    let source = "source-turn-reconcile";
    assert!(!reconcile(native, 99).status.success());
    if !named {
        // The denied background constructor had no intent. Count only the
        // later foreground Graph's three releases and its one skipped node.
        let settled = disposition(reconcile(native, 2));
        assert_eq!(settled["source_effects"], 3);
        assert_eq!(settled["unclaimed_no_start"], 1);
        assert_eq!(settled["input"], "settled");
        assert_eq!(settled["queue"], "settled");
        assert_eq!(settled["changed"], false);
    }
    let result = disposition(reconcile(native, 4));
    assert_eq!(result["source_effects"], 0);
    assert_eq!(result["unclaimed_no_start"], 0);
    assert_eq!(result["hazard_cleared"], false);
    assert_eq!(result["input"], "inspected");
    assert_eq!(result["queue"], "inspected");
    assert_eq!(result["changed"], true);
    assert_eq!(disposition(reconcile(native, 4))["changed"], false);
    let store =
        SessionStore::open_with_sources(&state, registry.clone(), Default::default()).unwrap();
    assert_eq!(
        json!(
            store
                .read_agent_branch_view(&owner, &session, &branch)
                .unwrap()
                .history
        ),
        json!(recovered.history)
    );
    assert_eq!(
        store
            .actor_input_fact(&owner, &session, &input_id)
            .unwrap()
            .state,
        aw_store::InputAdmissionState::Inspected
    );
    assert_eq!(
        store
            .actor_queue_fact(&owner, &session, "fixture-fourth")
            .unwrap()
            .state,
        aw_store::QueueState::Inspected
    );
    assert_eq!(
        store
            .actor_queue_fact(&owner, &session, "fixture-fifth")
            .unwrap()
            .state,
        aw_store::QueueState::Pending
    );
    assert_eq!(calls.load(Ordering::SeqCst), 8);
    drop(store);

    // Fault fixture at the original durable Stage boundary (same lower
    // artifact registry as native execution). A real native write must
    // retain source custody while the exact private record is unresolved.
    use aw_tools::filesystem::private_artifact::{Kind, ObjectIdentity};
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let object_identity = |path: &Path| {
        let meta = fs::symlink_metadata(path).unwrap();
        ObjectIdentity {
            volume: meta.dev(),
            object: meta.ino(),
        }
    };
    let stage_name = ".aw-stage-recovery-fixture.tmp";
    let stage = repo.join(stage_name);
    let unowned = repo.join(".aw-stage-unowned-fixture.tmp");
    {
        let artifacts =
            aw_tools_adapter::native_filesystem::reopen_source_artifacts(&repo, &approvals)
                .unwrap();
        let mut reservation = artifacts
            .reserve_name(
                Kind::Stage,
                String::new(),
                object_identity(&repo),
                stage_name.into(),
            )
            .unwrap();
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&stage)
            .unwrap();
        let lease = reservation.finalize(object_identity(&stage)).unwrap();
        file.write_all(b"private staged bytes").unwrap();
        file.sync_all().unwrap();
        drop(lease);
        fs::write(&unowned, b"not owned").unwrap();
    }
    // Stop the original process after a native read and write, while
    // the next provider attempt is in flight. The read is already
    // released; the write has original unresolved artifact custody.
    let tools = if named {
        "read,write,batch"
    } else {
        "read,write"
    };
    let mut child = spawn(true, Some(4), None, tools, &[]);
    let mut stdin = child.stdin.take().unwrap();
    for request in [
        frame(
            "sixth",
            "actor_enqueue",
            json!({"request_id":"fixture-sixth","message_id":70,"text":"next input only","priority":2}),
        ),
        frame("write-step", "actor_step", json!({})),
    ] {
        writeln!(stdin, "{request}").unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    while calls.load(Ordering::SeqCst) != 11 {
        if Instant::now() >= deadline || child.try_wait().unwrap().is_some() {
            let _ = child.kill();
            drop(stdin);
            let output = child.wait_with_output().unwrap();
            panic!(
                "native mutation recovery fixture did not reach provider: {} {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        thread::sleep(Duration::from_millis(10));
    }
    child.kill().unwrap();
    drop(stdin);
    assert!(!child.wait_with_output().unwrap().status.success());
    assert_eq!(calls.load(Ordering::SeqCst), 11);
    assert_eq!(fs::read(repo.join("created")).unwrap(), b"recovery write");
    assert!(stage.is_file());
    let store =
        SessionStore::open_with_sources(&state, registry.clone(), Default::default()).unwrap();
    // Even the read-only sibling remains fenced by the unresolved write.
    let source_set = aw_store::SourceMutationSet::from_bindings(&bindings).unwrap();
    if named {
        let docs_only = aw_store::SourceMutationSet::from_bindings(&bindings[1..]).unwrap();
        assert!(store
            .acquire_source_mutation_barrier(&docs_only, "fixture:docs-in-use")
            .is_err());
    }
    assert!(store
        .acquire_source_mutation_barrier(&source_set, "fixture:before-native-recovery")
        .is_err());
    let original = store
        .read_agent_branch_view(&owner, &session, &branch)
        .unwrap()
        .history;
    assert!(original.needs_reconciliation);
    assert_eq!(original.turns[4].outcome, aw_agent_core::Outcome::Failed);
    assert_eq!(original.turns[4].tool_records.len(), 2);
    assert_eq!(
        original.turns[4].invocations.last().unwrap().outcome,
        "interrupted_unknown"
    );
    let write_input = aw_store::queued_input_request_id(&session, "fixture-fifth");
    assert_eq!(
        store
            .actor_input_fact(&owner, &session, &write_input)
            .unwrap()
            .state,
        aw_store::InputAdmissionState::Dispatching
    );
    assert_eq!(
        store
            .actor_queue_fact(&owner, &session, "fixture-fifth")
            .unwrap()
            .state,
        aw_store::QueueState::Accepted
    );
    let current = store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap();
    assert_eq!(current.rev, sandbox_before.rev);
    let mut recover_config = json!({
        "version":1,"store_directory":state,"store_id":store_id,"store_generation":store_generation,
        "manager":manager,"agent":reference,"sandbox":sandbox.canonical_ref,"turn":5,"call":"write-recovery",
        "base":base,"base_identity":aw_platform::DirectoryIdentity::open(&base).unwrap().identity().unwrap(),
        "artifact_state_identity":aw_platform::DirectoryIdentity::open(&approvals).unwrap().identity().unwrap(),
        "repositories":[{"location":{"name":name,"repository":repo,"repository_identity":aw_platform::DirectoryIdentity::open(&repo).unwrap().identity().unwrap()},
            "binding_rev":current.sources[0].binding_rev,"access":"read_write"}]
    });
    if named {
        recover_config["repositories"].as_array_mut().unwrap().push(json!({
            "location":{"name":"docs","repository":docs,"repository_identity":approval["directories"][1]["repository_identity"]},
            "binding_rev":current.sources[1].binding_rev,"access":"read_only"
        }));
    }
    if linked {
        let identity = |path: &Path| {
            aw_platform::DirectoryIdentity::open(path)
                .unwrap()
                .identity()
                .unwrap()
        };
        recover_config["version"] = json!(2);
        recover_config["repositories"][0]["linked"] = json!({
            "git_directory":git_dir,"git_identity":identity(&git_dir),
            "common_directory":common_dir,"common_identity":identity(&common_dir),
            "objects_identity":identity(&common_dir.join("objects")),
        });
    }
    drop(store);
    // Even with the exact driver and call, a native write is not a Process.
    let denied = Command::new(env!("CARGO_BIN_EXE_aw"))
        .env("AW_GIT", &executable)
        .args(["source-process-release", "--state-dir"])
        .arg(&state)
        .arg("--agent-sandbox")
        .arg(&sandbox.canonical_ref)
        .args(["--agent-driver", "native-filesystem"])
        .arg(&reference)
        .args(["5", "write-recovery"])
        .output()
        .unwrap();
    assert!(!denied.status.success());
    let reason = String::from_utf8_lossy(&denied.stderr);
    assert!(
        reason.contains("recorded Process differs from original source route"),
        "{reason}"
    );
    // A read release cannot clear the unresolved write or its Run.
    for command in [native, source] {
        assert!(!reconcile(command, 5).status.success());
    }
    let store =
        SessionStore::open_with_sources(&state, registry.clone(), Default::default()).unwrap();
    assert_eq!(
        json!(
            store
                .read_agent_branch_view(&owner, &session, &branch)
                .unwrap()
                .history
        ),
        json!(original)
    );
    assert_eq!(
        store
            .actor_input_fact(&owner, &session, &write_input)
            .unwrap()
            .state,
        aw_store::InputAdmissionState::Dispatching
    );
    drop(store);
    let recovery_path = approvals.join("recover.json");
    aw_platform::open_private_new(&recovery_path)
        .unwrap()
        .write_all(&serde_json::to_vec(&recover_config).unwrap())
        .unwrap();
    let recover = || {
        Command::new(env!("CARGO_BIN_EXE_aw"))
            .env("AW_GIT", &executable)
            .args(["native-source-recover"])
            .arg(&recovery_path)
            .output()
            .unwrap()
    };
    if named {
        let mut partial = recover_config.clone();
        partial["repositories"].as_array_mut().unwrap().pop();
        fs::write(&recovery_path, serde_json::to_vec(&partial).unwrap()).unwrap();
        assert!(!recover().status.success());
        assert!(stage.is_file());
    }
    // A Graph-node selector cannot reinterpret the original direct write.
    let mut wrong = recover_config.clone();
    wrong["version"] = json!(3);
    wrong["node"] = json!(1);
    fs::write(&recovery_path, serde_json::to_vec(&wrong).unwrap()).unwrap();
    assert!(!recover().status.success());
    assert!(stage.is_file());
    let mut wrong = recover_config.clone();
    wrong["artifact_state_identity"] = json!([0, 0]);
    fs::write(&recovery_path, serde_json::to_vec(&wrong).unwrap()).unwrap();
    assert!(!recover().status.success());
    assert!(stage.is_file());
    if let Some(markers) = &linked_markers {
        // A linked checkout is never implicitly authorized by the ordinary
        // v1 layout, or by an otherwise correct root identity alone.
        let mut ordinary = recover_config.clone();
        ordinary["version"] = json!(1);
        ordinary["repositories"][0]
            .as_object_mut()
            .unwrap()
            .remove("linked");
        fs::write(&recovery_path, serde_json::to_vec(&ordinary).unwrap()).unwrap();
        assert!(!recover().status.success());
        assert!(stage.is_file());
        for field in ["git_identity", "common_identity", "objects_identity"] {
            let mut wrong = recover_config.clone();
            wrong["repositories"][0]["linked"][field] = json!([0, 0]);
            fs::write(&recovery_path, serde_json::to_vec(&wrong).unwrap()).unwrap();
            assert!(
                !recover().status.success(),
                "wrong linked identity: {field}"
            );
            assert!(stage.is_file());
        }
        fs::write(&recovery_path, serde_json::to_vec(&recover_config).unwrap()).unwrap();
        // The independently approved paths must match the original pointer,
        // common mapping and reciprocal backlink before any Git discovery.
        for (path, original) in [
            repo.join(".git"),
            git_dir.join("commondir"),
            git_dir.join("gitdir"),
        ]
        .iter()
        .zip(markers)
        {
            fs::write(path, b"unapproved mapping\n").unwrap();
            let refused = recover();
            fs::write(path, original).unwrap();
            assert!(
                !refused.status.success(),
                "changed linked mapping: {path:?}"
            );
            assert!(stage.is_file());
        }
        // Even freshly approved observations cannot replace the original
        // durable Git identity. Move the original object contents to a
        // different directory object at the same path, then restore it.
        let objects = common_dir.join("objects");
        let saved = common_dir.join("fixture-original-objects");
        fs::rename(&objects, &saved).unwrap();
        fs::create_dir(&objects).unwrap();
        let move_entries = |from: &Path, to: &Path| {
            for entry in fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                fs::rename(entry.path(), to.join(entry.file_name())).unwrap();
            }
        };
        move_entries(&saved, &objects);
        let mut substituted = recover_config.clone();
        substituted["repositories"][0]["linked"]["objects_identity"] =
            json!(aw_platform::DirectoryIdentity::open(&objects)
                .unwrap()
                .identity()
                .unwrap());
        fs::write(&recovery_path, serde_json::to_vec(&substituted).unwrap()).unwrap();
        let refused = recover();
        move_entries(&objects, &saved);
        fs::remove_dir(&objects).unwrap();
        fs::rename(&saved, &objects).unwrap();
        assert!(!refused.status.success());
        assert!(
            String::from_utf8_lossy(&refused.stderr)
                .contains("Git source or materialization identity changed"),
            "{}",
            String::from_utf8_lossy(&refused.stderr)
        );
        assert!(stage.is_file());
        assert_eq!(fs::read(common_dir.join("index")).unwrap(), backing_index);
        let store =
            SessionStore::open_with_sources(&state, registry.clone(), Default::default()).unwrap();
        assert_eq!(
            store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap(),
            current
        );
        assert!(store
            .acquire_source_mutation_barrier(&source_set, "fixture:linked-proof-refused")
            .is_err());
    }
    fs::write(&recovery_path, serde_json::to_vec(&recover_config).unwrap()).unwrap();
    let output = recover();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["outcome"], "settled");
    assert_eq!(result["scope"], "source_effect_only");
    assert!(!stage.exists());
    assert_eq!(fs::read(&unowned).unwrap(), b"not owned");
    let store =
        SessionStore::open_with_sources(&state, registry.clone(), Default::default()).unwrap();
    let after = store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap();
    assert_eq!(after.rev, current.rev + 1);
    assert_eq!(
        json!(
            store
                .read_agent_branch_view(&owner, &session, &branch)
                .unwrap()
                .history
        ),
        json!(original)
    );
    store
        .acquire_source_mutation_barrier(&source_set, "fixture:after-native-recovery")
        .unwrap()
        .settle(aw_store::SourceMutationOutcome::Settled)
        .unwrap();
    drop(store);

    // Terminal release replay is original immutable evidence, not new
    // inspection of a different Sandbox or a substituted artifact path.
    wrong = recover_config.clone();
    wrong["sandbox"] = json!("/d:wrong/i:wrong/p:wrong/s:wrong");
    fs::write(&recovery_path, serde_json::to_vec(&wrong).unwrap()).unwrap();
    assert!(!recover().status.success());
    fs::write(&recovery_path, serde_json::to_vec(&recover_config).unwrap()).unwrap();
    let moved = root.join("temporarily-hidden-checkout");
    let moved_backing = root.join("temporarily-hidden-backing");
    fs::rename(&repo, &moved).unwrap();
    if linked {
        fs::rename(&backing, &moved_backing).unwrap();
    }
    let output = recover();
    if linked {
        fs::rename(&moved_backing, &backing).unwrap();
    }
    fs::rename(&moved, &repo).unwrap();
    assert!(
        output.status.success(),
        "terminal replay probed Git: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let store =
        SessionStore::open_with_sources(&state, registry.clone(), Default::default()).unwrap();
    assert_eq!(
        store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap(),
        after
    );
    assert!(store
        .sandbox_recover_tool_source_effect_exact(
            &manager,
            &reference,
            5,
            "write-recovery",
            aw_store::SandboxToolRecoverySelection {
                driver: &aw_agent_core::DriverKey::builtin("other-driver").unwrap(),
                sandbox_ref: Some(&sandbox.canonical_ref),
                effects: &[aw_agent_core::ToolEffect::Write],
                source: &aw_agent_core::ToolSource::trusted_host(),
                execution_site: Some("local"),
            },
            |_| panic!("foreign driver cannot consume original release"),
        )
        .is_err());
    // The linked case closes instead of dispatching the pending successor.
    let before_reconcile = if linked {
        let closing = store
            .agent_request_close(&manager, &reference, None)
            .unwrap();
        assert_eq!(closing.lifecycle, aw_store::AgentLifecycle::Closing);
        assert_eq!(closing.admission, AgentAdmission::Held);
        assert!(matches!(
            store.agent_finish_close(&manager, &reference),
            Err(aw::Error::Conflict(
                "queue receiver has unresolved effect hazards"
            ))
        ));
        closing
    } else {
        store.agent_get(&manager, &reference).unwrap()
    };
    assert!(
        store
            .read_agent_branch_view(&owner, &session, &branch)
            .unwrap()
            .history
            .needs_reconciliation
    );
    // Both commands select the same disposition; neither can take it
    // from a live owner. Exercise each as first writer and as replay.
    assert!(!reconcile(source, 5).status.success());
    drop(store);
    let (first, second) = if named {
        (native, source)
    } else {
        (source, native)
    };
    let result = disposition(reconcile(first, 5));
    assert_eq!(result["source_effects"], if named { 3 } else { 2 });
    assert_eq!(result["unclaimed_no_start"], u64::from(named));
    assert_eq!(result["hazard_cleared"], true);
    assert_eq!(result["input"], "inspected");
    assert_eq!(result["queue"], "inspected");
    assert_eq!(result["changed"], true);
    let replay = disposition(reconcile(second, 5));
    assert_eq!(replay["source_effects"], result["source_effects"]);
    assert_eq!(replay["unclaimed_no_start"], result["unclaimed_no_start"]);
    assert_eq!(replay["changed"], false);
    assert_eq!(replay["hazard_cleared"], false);
    let store =
        SessionStore::open_with_sources(&state, registry.clone(), Default::default()).unwrap();
    let view = store
        .read_agent_branch_view(&owner, &session, &branch)
        .unwrap();
    assert!(!view.history.needs_reconciliation);
    assert_eq!(json!(view.history.turns), json!(original.turns));
    assert_eq!(
        store.agent_get(&manager, &reference).unwrap().rev,
        before_reconcile.rev + 1
    );
    assert_eq!(
        store.sandbox_get(&manager, &sandbox.canonical_ref).unwrap(),
        after
    );
    assert_eq!(
        store
            .actor_input_fact(&owner, &session, &write_input)
            .unwrap()
            .state,
        aw_store::InputAdmissionState::Inspected
    );
    assert_eq!(
        store
            .actor_queue_fact(&owner, &session, "fixture-fifth")
            .unwrap()
            .state,
        aw_store::QueueState::Inspected
    );
    let pending = store
        .actor_queue_fact(&owner, &session, "fixture-sixth")
        .unwrap();
    assert_eq!(pending.state, aw_store::QueueState::Pending);
    assert_eq!(calls.load(Ordering::SeqCst), 11);
    let store = if linked {
        let current = store.agent_get(&manager, &reference).unwrap();
        assert_eq!(current.lifecycle, aw_store::AgentLifecycle::Closing);
        assert_eq!(current.admission, AgentAdmission::Held);
        store
            .actor_queue_delete(
                &owner,
                &session,
                "fixture-sixth",
                pending.request.writer_epoch,
            )
            .unwrap();
        let closed = store.agent_finish_close(&manager, &reference).unwrap();
        assert_eq!(closed.lifecycle, aw_store::AgentLifecycle::Closed);
        assert!(store
            .reconcile_source_turn(&manager, &reference, 5)
            .is_err());
        store
    } else {
        let grant = store.sandbox_grant_status(&manager, &reference).unwrap();
        assert_eq!(grant.revision, 5);
        drop(store);
        approval["sandbox_rev"] = json!(after.rev);
        fs::write(&approval_path, serde_json::to_vec(&approval).unwrap()).unwrap();
        let next = frames(&invoke(
            true,
            Some(grant.revision),
            None,
            "read,write",
            &[],
            &[
                frame("next-step", "actor_step", json!({})),
                frame("next-idle", "actor_step", json!({})),
            ],
        ));
        assert_eq!(
            settled(&next, "next-step")["result"]["outcome"],
            "completed"
        );
        assert_eq!(settled(&next, "next-idle")["status"], "idle");
        assert_eq!(calls.load(Ordering::SeqCst), 12);
        let store = SessionStore::open_with_sources(&state, registry, Default::default()).unwrap();
        let view = store
            .read_agent_branch_view(&owner, &session, &branch)
            .unwrap();
        assert_eq!(view.history.turns.len(), 6);
        assert_eq!(view.history.turns[5].prompt, "next input only");
        assert_eq!(json!(view.history.turns[..5]), json!(original.turns));
        store
    };
    provider.join().unwrap();
    // The ordinary checkout already exercises a real durable source
    // claim. Reuse it to qualify private context transfer; linked Git
    // recovery has its own existing coverage.
    if !linked && !named {
        context_transfer::exercise(&store, &owner, &session, &branch, &parent.id, &root);
    }
    assert_eq!(git(&["rev-parse", "HEAD"]), head);
    assert_eq!(fs::read(git_dir.join("index")).unwrap(), index);
    assert_eq!(fs::read(common_dir.join("index")).unwrap(), backing_index);
    if named {
        assert_eq!(fs::read(docs.join("tracked")).unwrap(), b"fixture data");
        assert_eq!(fs::read(repo.join("tracked")).unwrap(), b"different data");
        assert_eq!(fs::read(base.join("outside")).unwrap(), b"parent sentinel");
    } else {
        assert_eq!(fs::read(repo.join("tracked")).unwrap(), b"fixture data");
    }
    if let Some(markers) = linked_markers {
        assert_eq!(fs::read(repo.join(".git")).unwrap(), markers[0]);
        assert_eq!(fs::read(git_dir.join("commondir")).unwrap(), markers[1]);
        assert_eq!(fs::read(git_dir.join("gitdir")).unwrap(), markers[2]);
        assert_eq!(git_at(&backing, &["rev-parse", "HEAD"]), head);
        assert_eq!(fs::read(backing.join("tracked")).unwrap(), b"fixture data");
        assert!(!backing.join("created").exists());
    }
}

#[path = "native_source_rpc/context_transfer.rs"]
mod context_transfer;
#[path = "native_source_rpc/empty_baseline.rs"]
mod empty_baseline;
#[path = "native_source_rpc/maintenance.rs"]
mod maintenance;
