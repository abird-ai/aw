//! Control intent and its durable receipt survive a lost reply independently of the finite Job.
use super::*;
use attached_control::{attach, lose_reply, mcp_call, Driver};
use aw_control::{
    AgentRef, Call, CancelJobRequest, CancelReceipt, ControlState, FiniteJobKind, FiniteJobState,
    GetJobRequest, JobSnapshot, JobSnapshotValue, ListChildrenRequest, OperationKey,
    OperationLookup, OperationView, Request, RequestId, TurnRef,
};
use aw_mcp::server::ControlServer;
use rmcp::ServiceExt;

#[tokio::test]
async fn cancel_listed_process_and_graph_recovers_the_original_receipt() {
    let root = Temp::empty();
    let state = Temp::empty();
    let store = SessionStore::open(&state.0.join("state")).unwrap();
    let caller = PrincipalId::new("local").unwrap();
    let router = Arc::new(agent_jobs::Router::new(store.clone(), caller.clone(), 8).unwrap());
    let (session, branch) = store
        .create(&caller, "finite control", root.binding())
        .unwrap();
    let binding = store
        .agent_binding(&caller, &session.id, &branch.id)
        .unwrap();
    let origin = AgentRef::new(agent_ref(&binding)).unwrap();
    let mut tools = LocalToolOptions::new(&root.0, ToolMode::Trusted);
    tools.bash = bash_executable();
    tools.selected_tools = ["bash", "batch"].map(String::from).into();
    let mut target = JournalAgent::publish_bound(
        &store,
        &caller,
        router.clone(),
        Script::with_calls(vec![]),
        tools,
        binding,
    )
    .await;
    let mut turns = Vec::new();
    // Keep both constructors live while the enclosing Turns finish.
    for (name, args) in [
        ("bash", json!({"command":"exec sleep 30","background":true})),
        (
            "batch",
            json!({"ops":[["bash",{"command":"exec sleep 30"}]],"background":true}),
        ),
    ] {
        target.script.then(name, args);
        let turn = target
            .agent
            .prompt("publish a background Job", pending::<()>(), |_| Ok(()))
            .await
            .unwrap();
        assert_eq!(turn.outcome, Outcome::Completed, "{:?}", turn.error);
        turns.push(TurnRef::new(format!("{origin}/t:{}", turn.id)).unwrap());
    }

    router
        .register_live_owner_with_jobs(
            origin.as_str(),
            target.attach_owner(&store),
            None,
            target.agent.tool_binding_authority(),
            Some(&target.runtime),
        )
        .unwrap();
    let control = Arc::new(
        aw_host::Control::new(
            aw_host::Service::from_store(store),
            caller.clone(),
            origin.as_str().to_owned(),
            origin.project_ref().to_owned(),
            router,
        )
        .unwrap(),
    );
    let (mut sdk, stdio) = attach(control.clone(), &origin).await;
    let (client_io, server_io) = tokio::io::duplex(65_536);
    let (reader, writer) = tokio::io::split(server_io);
    let serving = tokio::spawn(
        ControlServer::new(control.clone())
            .unwrap()
            .serve(reader, writer),
    );
    let mcp = rmcp::model::ClientConfig::new(
        Default::default(),
        rmcp::model::Implementation::new("finite-cancel", "1"),
    )
    .serve(client_io)
    .await
    .unwrap();

    let mut receipts = Vec::<(OperationKey, CancelReceipt)>::new();
    for (turn, kind) in turns
        .into_iter()
        .zip([FiniteJobKind::Process, FiniteJobKind::Graph])
    {
        let page = sdk
            .jobs_list(ListChildrenRequest {
                turn,
                cursor: None,
                limit: 2,
            })
            .await
            .unwrap();
        let [job] = page.children.as_slice() else {
            panic!("expected one child: {page:?}")
        };
        let JobSnapshot::Snapshot {
            version,
            value: JobSnapshotValue::Finite { job: before },
        } = sdk.jobs_get(job.clone()).await.unwrap()
        else {
            panic!("expected finite snapshot")
        };
        assert_eq!(before.kind, kind);
        assert_eq!(before.state, FiniteJobState::Running);
        assert!(!before.settled);
        let key = OperationKey::new(format!("stop-{kind:?}")).unwrap();
        let cancel = CancelJobRequest {
            target: job.clone().into(),
            expected_revision: None,
        };
        if let Some((previous, _)) = receipts.first() {
            assert!(matches!(
                sdk.jobs_cancel(previous.clone(), cancel.clone()).await,
                Err(aw_client::Error::Control(error)) if error.code == aw_control::ErrorCode::Conflict
            ));
        }
        let (id, _) = target.host.resolve_job_ref(job.as_str()).unwrap();
        if kind == FiniteJobKind::Graph {
            target
                .agent
                .revoke_registered_source_tool(&caller, "jobs_cancel", &ToolSource::trusted_host())
                .unwrap();
            let fresh = OperationKey::new("stop-while-revoked").unwrap();
            assert!(sdk
                .jobs_cancel(fresh.clone(), cancel.clone())
                .await
                .is_err());
            assert!(sdk.operation(&fresh).await.unwrap().operation.is_none());
            assert_eq!(target.host.manager().get(&id).unwrap().stop_reason, None);
            assert!(sdk.jobs_get(job.clone()).await.is_ok());
            target
                .agent
                .permit_registered_host_tool(caller.clone(), "jobs_cancel")
                .unwrap();
        }
        let receipt: CancelReceipt = match kind {
            FiniteJobKind::Process => {
                let request = Request::new(
                    RequestId::new("lost-reply").unwrap(),
                    Call::JobsCancel(cancel.clone()),
                    Some(key.clone()),
                )
                .unwrap();
                lose_reply(&mut Driver(control.clone()), &request);
                let lookup: OperationLookup = serde_json::from_value(
                    mcp_call(
                        mcp.peer(),
                        "aw_operations_get",
                        json!({"operation_key":key}),
                    )
                    .await,
                )
                .unwrap();
                assert_eq!(lookup.operation_key, key);
                let Some(OperationView::JobsCancel(receipt)) = lookup.operation else {
                    panic!("lost reply must be recoverable")
                };
                receipt
            }
            FiniteJobKind::Graph => serde_json::from_value(
                mcp_call(
                    mcp.peer(),
                    "aw_jobs_cancel",
                    json!({"operation_key":key, "ref": job}),
                )
                .await,
            )
            .unwrap(),
        };
        assert_eq!(receipt.target, cancel.target);
        assert_eq!(receipt.state, ControlState::Applied);
        assert_eq!(
            sdk.jobs_cancel(key.clone(), cancel.clone()).await.unwrap(),
            receipt
        );
        // Applied records the stop request. Observe the original runner until its work settles.
        let mut comparison = GetJobRequest::from(job.clone());
        comparison.after = Some(version);
        comparison.wait_ms = 3_000;
        let final_status = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let snapshot = sdk.jobs_get(comparison.clone()).await.unwrap();
                let JobSnapshot::Snapshot {
                    value: JobSnapshotValue::Finite { job },
                    version,
                } = snapshot
                else {
                    panic!("expected progress towards settlement: {snapshot:?}")
                };
                if job.settled {
                    break job;
                }
                comparison.after = Some(version);
            }
        })
        .await
        .expect("finite runner did not settle");
        let native = target.host.manager().get(&id).unwrap();
        assert_eq!(
            native.stop_reason,
            Some(aw_tools::filesystem::job::StopReason::Cancelled)
        );
        assert_eq!(final_status.state, native.status());
        assert_eq!(final_status.finished, final_status.total);
        target.host.manager().expire_terminal(&id).unwrap();
        assert!(sdk.jobs_get(job.clone()).await.is_err());
        assert_eq!(
            sdk.operation(&key).await.unwrap().operation,
            Some(OperationView::JobsCancel(receipt.clone()))
        );
        receipts.push((key, receipt));
    }
    mcp.cancel().await.unwrap();
    serving.await.unwrap().unwrap();
    drop(sdk);
    stdio.join().unwrap();
    target.slot.clear().unwrap();
    drop(control);
    drop(target);
    let reopened = SessionStore::open(&state.0.join("state")).unwrap();
    for (key, receipt) in receipts {
        assert_eq!(
            reopened
                .host_operation_get(&caller, origin.as_str(), key.as_str())
                .unwrap(),
            Some(aw_store::HostOperationReceipt::FiniteCancel(receipt))
        );
    }
}
