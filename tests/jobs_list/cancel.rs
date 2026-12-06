//! Control intent and its durable receipt survive a lost reply independently of the finite Job.
use super::*;
use attached_control::{lose_reply, mcp_call, Driver};
use aw_control::{
    Call, CancelJobRequest, CancelReceipt, ControlState, FiniteJobKind, OperationKey,
    OperationLookup, OperationView, Request, RequestId,
};
use finite_control::ShellJobs;

#[tokio::test]
async fn cancel_listed_process_and_graph_recovers_the_original_receipt() {
    let root = Temp::empty();
    let state = Temp::empty();
    let (mut attached, jobs) = ShellJobs::open(&root, &state, "exec sleep 30", false).await;
    let mut receipts = Vec::<(OperationKey, OperationView)>::new();
    for (before, version) in jobs {
        let kind = before.kind;
        let job = &before.job_ref;
        let key = OperationKey::new(format!("stop-{kind:?}")).unwrap();
        let cancel = CancelJobRequest {
            target: job.clone().into(),
            expected_revision: None,
        };
        if let Some((previous, _)) = receipts.first() {
            assert!(matches!(
                attached.sdk.jobs_cancel(previous.clone(), cancel.clone()).await,
                Err(aw_client::Error::Control(error)) if error.code == aw_control::ErrorCode::Conflict
            ));
        }
        let (id, _) = attached.target.host.resolve_job_ref(job.as_str()).unwrap();
        if kind == FiniteJobKind::Graph {
            attached
                .target
                .agent
                .revoke_registered_source_tool(
                    &attached.caller,
                    "jobs_cancel",
                    &ToolSource::trusted_host(),
                )
                .unwrap();
            let fresh = OperationKey::new("stop-while-revoked").unwrap();
            assert!(attached
                .sdk
                .jobs_cancel(fresh.clone(), cancel.clone())
                .await
                .is_err());
            assert!(attached
                .sdk
                .operation(&fresh)
                .await
                .unwrap()
                .operation
                .is_none());
            assert_eq!(
                attached.target.host.manager().get(&id).unwrap().stop_reason,
                None
            );
            assert!(attached.sdk.jobs_get(job.clone()).await.is_ok());
            attached
                .target
                .agent
                .permit_registered_host_tool(attached.caller.clone(), "jobs_cancel")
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
                lose_reply(&mut Driver(attached.control.clone()), &request);
                let lookup: OperationLookup = serde_json::from_value(
                    mcp_call(
                        attached.mcp.peer(),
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
                    attached.mcp.peer(),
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
            attached
                .sdk
                .jobs_cancel(key.clone(), cancel.clone())
                .await
                .unwrap(),
            receipt
        );
        // Applied records the stop request. Observe the original runner until its work settles.
        let final_status = attached.settled(job, version).await;
        let native = attached.target.host.manager().get(&id).unwrap();
        assert_eq!(
            native.stop_reason,
            Some(aw_tools::filesystem::job::StopReason::Cancelled)
        );
        assert_eq!(final_status.state, native.status());
        assert_eq!(final_status.finished, final_status.total);
        attached.target.host.manager().expire_terminal(&id).unwrap();
        assert!(attached.sdk.jobs_get(job.clone()).await.is_err());
        assert_eq!(
            attached.sdk.operation(&key).await.unwrap().operation,
            Some(OperationView::JobsCancel(receipt.clone()))
        );
        receipts.push((key, OperationView::JobsCancel(receipt)));
    }
    attached.assert_reopened(&state, receipts).await;
}
