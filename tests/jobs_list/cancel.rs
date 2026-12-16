//! Control intent and its durable receipt survive a lost reply independently of the finite Job.
use super::*;
use attached_control::{lose_reply, mcp_call, Driver};
use aw_control::{
    Call, CancelJobRequest, CancelReceipt, ControlState, FiniteJobKind, OperationKey,
    OperationLookup, OperationView, Request, RequestId,
};
use finite_control::ShellJobs;

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn action_stop_keeps_process_authority_and_the_original_durable_receipt() -> Result<()> {
    use aw_control::{process_extension::Fault, GetJobRequest, JobSnapshot, JobSnapshotValue};
    let definitions = ExtensionRegistry::new();
    let stop =
        action_read::install(&definitions, "cleanup", "demo.1", "stop-process.mts", None).await?;
    let probe = action_read::install(
        &definitions,
        "probe",
        "v1",
        "sdk.test.mjs",
        Some("stop-probe"),
    )
    .await?;
    let cancellation = CancellationToken::new();
    let call = || aw_extensions::ProcessInvocation {
        deadline: tokio::time::Instant::now() + Duration::from_secs(5),
        cancellation: &cancellation,
        nested_calls: 2,
        setting: None,
    };
    for lose in [false, true] {
        let root = Temp::empty();
        let state = Temp::empty();
        let (mut attached, mut jobs) = ShellJobs::open(&root, &state, "exec sleep 30", false).await;
        let (graph, mut graph_version) = jobs.pop().unwrap();
        let (process, mut version) = jobs.pop().unwrap();
        let target = &process.job_ref;
        let key = OperationKey::new("action-stop").unwrap();
        let prepare = |job| {
            attached
                .router
                .prepare_process_stop(&attached.origin, job, key.clone())
        };
        assert!(prepare(&graph.job_ref).is_err());
        let node = process.node(1).unwrap();
        assert!(prepare(&node).is_err());

        if !lose {
            // Even the same Actor, writer, tools and manager cannot stand
            // in for the original publication registration.
            let replaced = prepare(target)?;
            let owner = attached.router.host_live_owner(attached.origin.as_str())?;
            attached.router.register_live_owner_with_jobs(
                attached.origin.as_str(),
                owner,
                None,
                attached.target.agent.tool_binding_authority(),
                Some(&attached.target.runtime),
            )?;
            assert_eq!(
                replaced.invoke(&stop, call()).await?,
                Err(Fault::PermissionDenied)
            );
            assert!(attached
                .sdk
                .operation(&key)
                .await
                .unwrap()
                .operation
                .is_none());
            // Registration also fences the old observations, not the Jobs themselves.
            for (job, checkpoint) in [(target, &mut version), (&graph.job_ref, &mut graph_version)]
            {
                let mut old = GetJobRequest::from(job.clone());
                old.after = Some(checkpoint.clone());
                assert_eq!(
                    attached.sdk.jobs_get(old).await.unwrap(),
                    JobSnapshot::Stale
                );
                let JobSnapshot::Snapshot {
                    version: current,
                    value: JobSnapshotValue::Finite { job: live },
                } = attached.sdk.jobs_get(job.clone()).await.unwrap()
                else {
                    panic!("expected current finite snapshot")
                };
                assert_eq!(&live.job_ref, job);
                assert!(!live.settled);
                *checkpoint = current;
            }
            let stale = prepare(target)?;
            attached.target.agent.revoke_registered_source_tool(
                &attached.caller,
                "jobs_cancel",
                &ToolSource::trusted_host(),
            )?;
            assert!(prepare(target).is_err());
            attached
                .target
                .agent
                .permit_registered_host_tool(attached.caller.clone(), "jobs_cancel")?;
            assert_eq!(
                stale.invoke(&stop, call()).await?,
                Err(Fault::PermissionDenied)
            );
            // Substitution spends the release, not just a request credit.
            assert_eq!(
                prepare(target)?
                    .invoke(&probe, call())
                    .await?
                    .unwrap()
                    .get(),
                "stopped"
            );
            assert!(attached
                .sdk
                .operation(&key)
                .await
                .unwrap()
                .operation
                .is_none());
            let (id, _) = attached.target.host.resolve_job_ref(target.as_str())?;
            assert_eq!(
                attached.target.host.manager().get(&id).unwrap().stop_reason,
                None
            );
        }
        let result = prepare(target)?
            .invoke(if lose { &probe } else { &stop }, call())
            .await;
        let Some(OperationView::JobsCancel(receipt)) =
            attached.sdk.operation(&key).await.unwrap().operation
        else {
            panic!("expected original finite cancellation")
        };
        assert_eq!(receipt.target.as_str(), target.as_str());
        assert_eq!(receipt.state, ControlState::Applied);
        if lose {
            assert!(matches!(result, Err(Error::Transport(_))));
            assert!(!probe.is_available());
        } else {
            assert_eq!(result?.unwrap().get(), &receipt.request_id);
        }
        assert!(matches!(prepare(target), Err(Error::Conflict(_))));
        let cancel = CancelJobRequest {
            target: target.clone().into(),
            expected_revision: None,
        };
        assert_eq!(
            attached.sdk.jobs_cancel(key.clone(), cancel).await.unwrap(),
            receipt
        );
        attached.settled(target, version).await;
        // The separate Graph is still controlled only by its ordinary owner.
        attached
            .sdk
            .jobs_cancel(
                OperationKey::new("cleanup-graph").unwrap(),
                CancelJobRequest {
                    target: graph.job_ref.clone().into(),
                    expected_revision: None,
                },
            )
            .await
            .unwrap();
        attached.settled(&graph.job_ref, graph_version).await;
        attached
            .assert_reopened(&state, vec![(key, OperationView::JobsCancel(receipt))])
            .await;
    }
    Ok(())
}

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
        let (live, stale) = attached.stale_jobs();
        assert!(matches!(
            live.cancel_finite(&stale, key.as_str(), job, None),
            Err(Error::Conflict("finite Job origin writer changed"))
        ));
        assert!(attached
            .sdk
            .operation(&key)
            .await
            .unwrap()
            .operation
            .is_none());
        assert_eq!(
            attached.target.host.manager().get(&id).unwrap().stop_reason,
            None
        );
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
        let (live, stale) = attached.stale_jobs();
        assert_eq!(
            live.cancel_finite(&stale, key.as_str(), job, None).unwrap(),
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
