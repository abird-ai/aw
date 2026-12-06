//! SEP-2663 is a wire projection of original Queue custody, not a second executor.
use super::*;
use aw_mcp::server::{ControlServer, ExportProfile};
use rmcp::model::{ClientCapabilities, TASKS_EXTENSION_ID};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};

const VERSION: &str = "2026-07-28";
const KEY: &str = "original-send";
const TEXT: &str = "private text for original queue";
type Endpoint = Arc<Control<agent_jobs::Router>>;
type Reply = std::result::Result<Value, Value>;

// Read the JSON lines themselves. Typed SDK results can supply a default
// discriminator when resultType is absent; that is not a modern wire result.
struct Wire {
    io: BufReader<DuplexStream>,
    serving: tokio::task::JoinHandle<Result<()>>,
    next_id: u64,
}

impl Wire {
    async fn open(endpoint: Endpoint) -> Self {
        let (client, server) = tokio::io::duplex(256 * 1024);
        let (r, w) = tokio::io::split(server);
        let serving = tokio::spawn(
            ControlServer::with_profile(endpoint, ExportProfile::Tasks)
                .unwrap()
                .serve(r, w),
        );
        let mut wire = Self {
            io: BufReader::new(client),
            serving,
            next_id: 0,
        };
        let discovery = wire.rpc("server/discover", json!({}), true).await.unwrap();
        assert_eq!(discovery["resultType"], "complete");
        assert_eq!(discovery["supportedVersions"], json!([VERSION]));
        assert!(discovery["capabilities"]["extensions"][TASKS_EXTENSION_ID].is_object());
        wire
    }

    async fn rpc(&mut self, method: &str, mut params: Value, tasks: bool) -> Reply {
        let caps = if tasks {
            ClientCapabilities::builder().enable_tasks().build()
        } else {
            ClientCapabilities::default()
        };
        params["_meta"] = json!({
            "io.modelcontextprotocol/protocolVersion": VERSION,
            "io.modelcontextprotocol/clientInfo": {"name":"aw-task-fixture", "version":"1"},
            "io.modelcontextprotocol/clientCapabilities": caps,
        });
        self.next_id += 1;
        let mut line = serde_json::to_vec(&json!({"jsonrpc":"2.0", "id":self.next_id,
            "method":method, "params":params}))
        .unwrap();
        line.push(b'\n');
        self.io.get_mut().write_all(&line).await.unwrap();
        let mut line = String::new();
        tokio::time::timeout(Duration::from_secs(5), self.io.read_line(&mut line))
            .await
            .expect("timed out waiting for MCP reply")
            .unwrap();
        let reply: Value = serde_json::from_str(&line).expect("expected JSON-RPC reply");
        assert_eq!(reply["jsonrpc"], "2.0");
        assert_eq!(reply["id"], self.next_id, "{method}: {reply}");
        match (reply.get("result"), reply.get("error")) {
            (Some(ok), None) => Ok(ok.clone()),
            (None, Some(err)) => Err(err.clone()),
            _ => panic!("invalid {method} reply: {reply}"),
        }
    }

    async fn tool(&mut self, name: &str, arguments: Value, tasks: bool) -> Value {
        self.rpc(
            "tools/call",
            json!({"name":name, "arguments":arguments}),
            tasks,
        )
        .await
        .unwrap()
    }

    async fn send(&mut self, target: &str, key: &str, tasks: bool) -> Value {
        self.tool(
            "aw_agents_send",
            json!({"agent_ref":target, "text":TEXT, "operation_key":key}),
            tasks,
        )
        .await
    }

    async fn operation(&mut self, key: &str) -> OperationView {
        let result = self
            .tool("aw_operations_get", json!({"operation_key": key}), true)
            .await;
        let lookup: aw_control::OperationLookup =
            serde_json::from_value(call_payload(&result).clone()).unwrap();
        assert_eq!(lookup.operation_key.as_str(), key);
        lookup.operation.expect("original operation not found")
    }

    async fn task(&mut self, method: &str, id: &str, tasks: bool) -> Reply {
        let mut params = json!({"taskId":id});
        if method == "tasks/update" {
            params["inputResponses"] = json!({"unsolicited": {"resultType":"complete"}});
        }
        self.rpc(method, params, tasks).await
    }

    async fn state(&mut self, id: &str, status: &str) -> Value {
        let detail = self.task("tasks/get", id, true).await.unwrap();
        assert_eq!(detail["resultType"], "complete");
        assert_eq!(detail["taskId"], id);
        assert_eq!(detail["status"], status, "{detail}");
        assert_eq!(detail.get("result").is_some(), status == "completed");
        assert!(detail.get("error").is_none() && detail.get("inputRequests").is_none());
        detail
    }

    async fn ack(&mut self, method: &str, id: &str) {
        let reply = self.task(method, id, true).await.unwrap();
        assert_eq!(reply["resultType"], "complete");
        // TaskAckResult rejects other fields (in particular a claimed status).
        serde_json::from_value::<rmcp::model::TaskAckResult>(reply).unwrap();
    }

    async fn close(self) {
        drop(self.io);
        tokio::time::timeout(Duration::from_secs(5), self.serving)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
}

fn call_payload(result: &Value) -> &Value {
    assert_eq!(result["resultType"], "complete");
    assert_eq!(result["isError"], false, "{result}");
    let payload = result.get("structuredContent").unwrap();
    let [block] = result["content"].as_array().unwrap().as_slice() else {
        panic!("expected one text copy")
    };
    assert_eq!(block["type"], "text");
    assert_eq!(
        &serde_json::from_str::<Value>(block["text"].as_str().unwrap()).unwrap(),
        payload
    );
    payload
}

fn stamps(task: &Value) -> (&str, &str) {
    (
        task["createdAt"].as_str().expect("missing createdAt"),
        task["lastUpdatedAt"]
            .as_str()
            .expect("missing lastUpdatedAt"),
    )
}

fn assert_audit_metadata(
    task: &Value,
    store: &SessionStore,
    caller: &PrincipalId,
    origin: &str,
    fact: &aw_store::ActorQueueFact,
) {
    let (_, latest, meta) = store
        .host_send_receipt_by_id(caller, origin, &fact.request.request_id, None)
        .unwrap()
        .unwrap();
    assert_eq!(latest, aw_store::ActorQueueView::from(fact));
    assert_eq!(
        stamps(task),
        (meta.created_at.as_str(), meta.last_updated_at.as_str())
    );
    assert_eq!(
        task["taskId"],
        format!("{}.{}", fact.request.request_id, meta.proof)
    );
}

fn seed_id(seed: &Value, fact: &aw_store::ActorQueueFact) -> String {
    assert_eq!(seed["resultType"], "task");
    assert_eq!(seed["status"], "working");
    assert!(seed.get("result").is_none() && seed.get("structuredContent").is_none());
    let id = seed["taskId"].as_str().unwrap();
    let (request_id, proof) = id.split_once('.').unwrap();
    assert_eq!(request_id, fact.request.request_id);
    assert!(request_id.starts_with("ho_"));
    assert_eq!(proof.len(), 64);
    assert!(proof.bytes().all(|b| b.is_ascii_hexdigit()));
    id.to_owned()
}

fn submission(fact: &aw_store::ActorQueueFact) -> Value {
    let mut value = json!({"request_id": fact.request.request_id, "state": fact.state,
        "revision": fact.revision.to_string()});
    if let Some(claim) = &fact.claim {
        value["turn_id"] = claim.turn_id.to_string().into();
    }
    value
}

fn endpoint(
    store: &SessionStore,
    router: &Arc<agent_jobs::Router>,
    caller: &PrincipalId,
    origin: &str,
) -> Endpoint {
    Arc::new(
        Control::new(
            Service::from_store(store.clone()),
            caller.clone(),
            origin.to_owned(),
            origin.rsplit_once("/a:").unwrap().0.to_owned(),
            router.clone(),
        )
        .unwrap(),
    )
}

struct Fixture {
    store: SessionStore,
    local: PrincipalId,
    guest: PrincipalId,
    origin: String,
    target: String,
    group: String,
    router: Arc<agent_jobs::Router>,
    owner: actor_owner::Service,
    agent: Agent,
    entered: Arc<Notify>,
}

fn temp_dir() -> Temp {
    use std::{
        os::unix::fs::DirBuilderExt,
        sync::atomic::{AtomicUsize, Ordering},
    };
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("aw-send-task-{}-{n}", std::process::id()));
        match std::fs::DirBuilder::new().mode(0o700).create(&path) {
            Ok(()) => return Temp(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("create private Task test store: {e}"),
        }
    }
}

fn grant(
    store: &SessionStore,
    local: &PrincipalId,
    target: &str,
    group: &str,
    permissions: Option<aw_store::AgentPermissions>,
) {
    let revision = store.agent_get(local, target).unwrap().rev;
    store
        .agent_access_set_ref(local, target, group, permissions, revision)
        .unwrap();
}

const SUBMITTER: aw_store::AgentPermissions = aw_store::AgentPermissions {
    submit: true,
    control: true,
    ..aw_store::AgentPermissions::VIEW_ONLY
};

impl Fixture {
    fn new(temp: &Temp) -> Self {
        let store = SessionStore::open(&temp.0).unwrap();
        let local = PrincipalId::new("local").unwrap();
        let guest = PrincipalId::new("internal:fixture:send-task-guest").unwrap();
        let create = |title| {
            let (s, b) = store
                .create(
                    &local,
                    title,
                    SessionBinding {
                        working_directory: temp.0.clone(),
                        tool_root: temp.0.clone(),
                        system_prompt: "system".into(),
                        profile_hint: "fixture".into(),
                        model_hint: "model".into(),
                        destination_fingerprint: "0".repeat(64),
                    },
                )
                .unwrap();
            let binding = store.agent_binding(&local, &s.id, &b.id).unwrap();
            let reference = format!(
                "/d:{}/i:{}/p:{}/a:{}",
                binding.domain_handle,
                binding.identity_handle,
                binding.project_handle,
                binding.agent_handle
            );
            (s.id, b.id, reference)
        };
        let (_, _, origin) = create("task origin");
        let (session, branch, target) = create("task target");
        let group = store
            .create_principal_group(
                &local,
                None,
                "task submitters",
                std::slice::from_ref(&guest),
            )
            .unwrap()
            .reference;
        grant(
            &store,
            &local,
            &origin,
            &group,
            Some(aw_store::AgentPermissions::VIEW_ONLY),
        );
        grant(&store, &local, &target, &group, Some(SUBMITTER));
        let (agent, owner, entered) = waiting_owner(&store, &local, &session, &branch, &target);
        let router = Arc::new(agent_jobs::Router::new(store.clone(), local.clone(), 8).unwrap());
        router
            .register_live_owner(&target, owner.clone(), agent.tool_binding_authority())
            .unwrap();
        Self {
            store,
            local,
            guest,
            origin,
            target,
            group,
            router,
            owner,
            agent,
            entered,
        }
    }

    fn port(&self) -> Endpoint {
        endpoint(&self.store, &self.router, &self.guest, &self.origin)
    }
}

async fn invalid_id(wire: &mut Wire, id: &str) {
    for method in ["tasks/get", "tasks/update", "tasks/cancel"] {
        let error = wire.task(method, id, true).await.unwrap_err();
        assert_eq!(error["code"], -32602, "{method}: {error}");
        let body = error.to_string();
        assert!(
            !body.contains(id) && !body.contains(TEXT),
            "{method} leaked task contents"
        );
    }
}

#[tokio::test]
async fn reconnected_task_cancels_original_turn_but_completes_only_when_queue_settles() {
    let temp = temp_dir();
    let mut f = Fixture::new(&temp);
    let port = f.port();
    let mut wire = Wire::open(port.clone()).await;
    let catalog = wire.rpc("tools/list", json!({}), true).await.unwrap();
    let mut names: Vec<_> = catalog["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "aw_agents_send",
            "aw_jobs_cancel",
            "aw_jobs_get",
            "aw_operations_get"
        ]
    );

    let seed = wire.send(&f.target, KEY, true).await;
    let queued = f.owner.queue_list().unwrap();
    let [pending] = queued.as_slice() else {
        panic!("expected one original queue item")
    };
    assert_eq!(pending.state, QueueState::Pending);
    let id = seed_id(&seed, pending);
    assert_audit_metadata(&seed, &f.store, &f.guest, &f.origin, pending);
    let initial = stamps(&seed);
    assert_eq!(initial.0, initial.1); // the same revision-1 Queue fact
    let req = &pending.request.request_id;
    // A valid receipt for another submission in the same namespace cannot seed this Task.
    assert!(port
        .send_receipt_by_id(req, Some(&OperationKey::new("different-key").unwrap()))
        .unwrap()
        .is_none());
    let OperationView::AgentsSend(operation) = wire.operation(KEY).await else {
        panic!("expected send")
    };
    assert_eq!(operation.agent_ref.as_str(), f.target);
    assert_eq!(
        serde_json::to_value(operation.receipt).unwrap(),
        submission(pending)
    );
    wire.close().await;

    let mut wire = Wire::open(port.clone()).await;
    assert_eq!(seed_id(&wire.send(&f.target, KEY, true).await, pending), id);
    assert_eq!(
        call_payload(&wire.send(&f.target, KEY, false).await),
        &submission(pending)
    );
    assert_eq!(stamps(&wire.state(&id, "working").await), initial);
    wire.ack("tasks/update", &id).await;
    wire.ack("tasks/cancel", &id).await;
    assert_eq!(f.owner.queue_list().unwrap(), queued);
    assert!(f.owner.controls().unwrap().is_empty());

    let mut tampered = id.clone();
    let last = tampered.pop().unwrap();
    tampered.push(if last == '0' { '1' } else { '0' });
    invalid_id(&mut wire, &tampered).await;
    invalid_id(&mut wire, req).await;
    invalid_id(
        &mut wire,
        &format!("ho_{}.{}", "0".repeat(64), "0".repeat(64)),
    )
    .await;
    // Both can see the target. Neither owns this (caller, origin) namespace.
    for (caller, origin) in [(&f.local, &f.origin), (&f.guest, &f.target)] {
        let mut foreign = Wire::open(endpoint(&f.store, &f.router, caller, origin)).await;
        invalid_id(&mut foreign, &id).await;
        foreign.close().await;
    }
    assert_eq!(f.owner.queue_list().unwrap(), queued);

    let accepted = f.owner.admit_next_queued(&f.agent).unwrap().unwrap();
    assert_eq!(accepted.state, QueueState::Accepted);
    assert_eq!(&accepted.request.request_id, req);
    let turn_id = accepted.claim.as_ref().unwrap().turn_id;
    let execution_ref = format!("{}/t:{turn_id}", f.target);
    let settled = {
        // Drive to actual provider entry, then STOP polling the Turn until the
        // ACK, its replay, and the still-working task have all crossed the wire.
        let running = f
            .owner
            .run_once_with_cancel(&mut f.agent, CancellationToken::new(), |_| Ok(()));
        tokio::pin!(running);
        tokio::select! {
            result = &mut running => panic!("premature Turn settlement: {result:?}"),
            result = tokio::time::timeout(Duration::from_secs(5), f.entered.notified()) => result.unwrap(),
        }
        // Turn disclosure has its own Session ACL. The submitter needs no
        // such grant to receive the original InputSubmission through Tasks.
        let job = f
            .store
            .agent_turn_get(&f.local, &f.origin, &execution_ref)
            .unwrap()
            .unwrap();
        assert_eq!(job.status, aw_store::TurnStatus::Running);
        // The discover request declared tasks, but these requests do not. Even
        // a known valid handle cannot read, supply input, or cancel the Turn.
        for method in ["tasks/get", "tasks/update", "tasks/cancel"] {
            let error = wire.task(method, &id, false).await.unwrap_err();
            assert_eq!(error["code"], -32021, "{method}: {error}");
        }
        grant(&f.store, &f.local, &f.target, &f.group, None);
        for method in ["tasks/get", "tasks/cancel"] {
            let error = wire.task(method, &id, true).await.unwrap_err();
            let body = error.to_string();
            assert!(!body.contains(id.as_str()) && !body.contains(TEXT));
        }
        assert!(f.owner.controls().unwrap().is_empty());
        grant(&f.store, &f.local, &f.target, &f.group, Some(SUBMITTER));
        let before_cancel = wire.state(&id, "working").await;
        assert_eq!(stamps(&before_cancel).0, initial.0);
        assert_audit_metadata(&before_cancel, &f.store, &f.guest, &f.origin, &accepted);
        wire.ack("tasks/cancel", &id).await;
        let controls = f.owner.controls().unwrap();
        let [fact] = controls.as_slice() else {
            panic!("expected one original cancel")
        };
        assert_eq!(fact.state, aw_store::ActorControlState::Applied);
        assert_eq!(
            fact.admission.action,
            aw_store::ActorControlAction::CancelTurn
        );
        assert_eq!(fact.admission.turn_id, turn_id);
        assert_eq!(
            fact.admission.input_request_id,
            aw_store::queued_input_request_id(&pending.request.session_id, req)
        );
        let OperationView::JobsCancel(cancel) =
            wire.operation(req.strip_prefix("ho_").unwrap()).await
        else {
            panic!("expected original jobs.cancel")
        };
        assert_eq!(cancel.target.as_str(), execution_ref);
        assert_eq!(cancel.request_id, fact.admission.request_id);
        assert_eq!(cancel.state, ControlState::Applied);
        wire.close().await;
        wire = Wire::open(port.clone()).await;
        wire.ack("tasks/cancel", &id).await;
        assert_eq!(f.owner.controls().unwrap(), controls);
        assert_eq!(f.owner.queue_fact(req).unwrap(), accepted);
        assert_eq!(
            stamps(&wire.state(&id, "working").await),
            stamps(&before_cancel)
        );

        let turn = tokio::time::timeout(Duration::from_secs(5), running)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(turn.id, turn_id);
        assert_eq!(turn.outcome, aw_agent_core::Outcome::Cancelled);
        f.owner.queue_fact(req).unwrap()
    };
    assert_eq!(settled.state, QueueState::Settled);
    let live_completed = wire.state(&id, "completed").await;
    assert_eq!(stamps(&live_completed).0, initial.0);
    wire.close().await;
    drop(port);
    let (caller, origin, target, local) = (
        f.guest.clone(),
        f.origin.clone(),
        f.target.clone(),
        f.local.clone(),
    );
    drop(f);

    // New Store owner process registration, new bound Control, empty router.
    let store = SessionStore::open(&temp.0).unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), local.clone(), 8).unwrap());
    let mut cold = Wire::open(endpoint(&store, &router, &caller, &origin)).await;
    let completed = cold.state(&id, "completed").await;
    assert_eq!(stamps(&completed), stamps(&live_completed));
    assert_audit_metadata(&completed, &store, &caller, &origin, &settled);
    let receipt = cold.send(&target, KEY, false).await;
    assert_eq!(call_payload(&receipt), &submission(&settled));
    assert_eq!(call_payload(&completed["result"]), call_payload(&receipt));
    cold.ack("tasks/cancel", &id).await;
    assert_eq!(
        store
            .actor_control_list(&local, &pending.request.session_id)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        store
            .actor_queue_list(&local, &pending.request.session_id)
            .unwrap(),
        [settled]
    );
    cold.close().await;
}

#[tokio::test]
async fn exhausted_seed_lookup_returns_accepted_error_and_leaves_send_recoverable() {
    let temp = temp_dir();
    let f = Fixture::new(&temp);
    let credits = Arc::new(tokio::sync::Semaphore::new(2));
    let budget = credits.clone();
    let limited = f
        .port()
        .as_ref()
        .clone()
        .with_request_limits(
            CancellationToken::new(),
            tokio::time::Instant::now() + Duration::from_secs(120),
            Arc::new(move || {
                budget
                    .try_acquire()
                    .map(|permit| permit.forget())
                    .map_err(|_| Error::Limit("seed lookup budget exhausted"))
            }),
        )
        .unwrap();
    let mut wire = Wire::open(Arc::new(limited)).await;
    assert_eq!(
        credits.available_permits(),
        1,
        "constructor discovery charges once"
    );
    let result = wire.send(&f.target, KEY, true).await;
    assert_eq!(credits.available_permits(), 0);
    assert_eq!(result["resultType"], "complete");
    assert!(result.get("taskId").is_none());
    assert_eq!(result["isError"], true);
    let error: aw_control::ControlError =
        serde_json::from_value(result["structuredContent"].clone()).unwrap();
    assert_eq!(error.effect_state, EffectState::Accepted);
    wire.close().await;

    let queued = f.owner.queue_list().unwrap();
    let [original] = queued.as_slice() else {
        panic!("expected one accepted send")
    };
    assert_eq!(original.state, QueueState::Pending);
    // Construct a fresh authorized Control. No failed request or handle is
    // retained; the caller only has the original operation key and intent.
    f.router.clear_live_owner(&f.target).unwrap();
    let mut fresh = Wire::open(f.port()).await;
    let OperationView::AgentsSend(op) = fresh.operation(KEY).await else {
        panic!("expected send")
    };
    assert_eq!(
        serde_json::to_value(op.receipt).unwrap(),
        submission(original)
    );
    let id = seed_id(&fresh.send(&f.target, KEY, true).await, original);
    fresh.state(&id, "working").await;
    assert_eq!(f.owner.queue_list().unwrap(), queued);
    assert!(f.owner.controls().unwrap().is_empty());
    fresh.close().await;
}

#[tokio::test]
async fn original_queue_deletion_and_inspection_drive_distinct_task_payloads() {
    let temp = temp_dir();
    let f = Fixture::new(&temp);
    let mut wire = Wire::open(f.port()).await;
    // No extension on this request: even a NEW send is a normal AW receipt.
    let normal = wire.send(&f.target, "delete-send", false).await;
    let pending = f
        .owner
        .queue_fact(call_payload(&normal)["request_id"].as_str().unwrap())
        .unwrap();
    assert_eq!(call_payload(&normal), &submission(&pending));
    let id = seed_id(&wire.send(&f.target, "delete-send", true).await, &pending);
    let r = &pending.request;
    // Replacing the pending payload mints NEW encrypted custody. Neither
    // validation of the issued ID nor replay may switch to that new secret.
    let edited = f
        .owner
        .update_queued(&r.request_id, pending.revision, "replacement text", 0)
        .unwrap();
    assert!(edited.payload_ref != pending.payload_ref);
    let detail = wire.state(&id, "working").await;
    assert_audit_metadata(&detail, &f.store, &f.guest, &f.origin, &edited);
    assert_eq!(
        seed_id(&wire.send(&f.target, "delete-send", true).await, &edited),
        id
    );
    f.store
        .actor_queue_delete(&f.local, &r.session_id, &r.request_id, r.writer_epoch)
        .unwrap();
    wire.state(&id, "cancelled").await;
    wire.ack("tasks/cancel", &id).await;

    let seed = wire.send(&f.target, "inspect-send", true).await;
    // Real Queue claim, stopped before acknowledging delivery to the Agent.
    let claim = f
        .store
        .actor_queue_claim_next_for_agent(
            &f.agent,
            &f.agent.journal_scope().unwrap().unwrap(),
            &r.recipient_site,
            &r.sender,
            r.writer_epoch,
            None,
        )
        .unwrap()
        .unwrap();
    assert_eq!(claim.fact.state, QueueState::Claimed);
    let id = seed_id(&seed, &claim.fact);
    wire.state(&id, "working").await;
    let inspected = f
        .store
        .actor_queue_inspect(
            &f.local,
            &r.session_id,
            &claim.fact.request.request_id,
            r.writer_epoch,
            "checked original claim",
        )
        .unwrap();
    assert_eq!(inspected.state, QueueState::Inspected);
    let completed = wire.state(&id, "completed").await;
    assert_eq!(call_payload(&completed["result"]), &submission(&inspected));
    wire.ack("tasks/update", &id).await;
    wire.ack("tasks/cancel", &id).await;
    assert_eq!(f.owner.queue_list().unwrap().len(), 2);
    assert!(f.owner.controls().unwrap().is_empty());
    wire.close().await;
}
