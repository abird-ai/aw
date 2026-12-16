//! Recover a keyed interactive write, then close stdin and read the original bytes.
use super::*;
use attached_control::{lose_reply, mcp_call, Driver};
use aw_control::{
    Call, Disposition, FiniteJobKind, FiniteJobState, OperationKey, OperationLookup,
    OperationReceipt, OperationView, ProcessInput, ProcessInputKind, ReadStreamRequest, Request,
    RequestId, SendJobRequest, SendReceipt, Stream,
};
use finite_control::ShellJobs;

#[tokio::test]
async fn send_interactive_process_input_across_clients_without_duplicate_bytes() {
    let root = Temp::empty();
    let state = Temp::empty();
    let (mut attached, jobs) =
        ShellJobs::open(&root, &state, "printf ready >&2; exec 2>&-; exec cat", true).await;
    let mut receipts = Vec::new();
    for (job, version) in jobs {
        let target = match job.kind {
            FiniteJobKind::Process => job.job_ref.clone(),
            FiniteJobKind::Graph => job.node(1).unwrap(),
        };
        let stream = |view| ReadStreamRequest {
            target: target.clone(),
            view,
            offset: 0.into(),
            limit: 128,
        };
        // Wait for the real child to enter the interactive session.
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if attached
                    .sdk
                    .jobs_read(stream(Stream::Stderr))
                    .await
                    .is_ok_and(|page| page.text == "ready")
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("interactive child did not become ready");

        let request = |input| SendJobRequest::Process {
            target: target.clone(),
            input,
            rev: None,
        };
        let text = format!("one {:?} line λ\n", job.kind);
        let write = request(ProcessInput::Text { text: text.clone() });
        let write_key = OperationKey::new(format!("write-{:?}", job.kind)).unwrap();
        let (live, stale) = attached.stale_jobs();
        assert!(matches!(
            live.send(&stale, &write_key, &write).await,
            Err(Error::Conflict("finite Job origin writer changed"))
        ));
        assert!(attached
            .sdk
            .operation(&write_key)
            .await
            .unwrap()
            .operation
            .is_none());
        if job.kind == FiniteJobKind::Graph {
            attached
                .target
                .agent
                .revoke_host_capability(&attached.caller, "process.input")
                .unwrap();
            let denied = OperationKey::new("withheld-stdin").unwrap();
            assert!(attached
                .sdk
                .jobs_send(denied.clone(), write.clone())
                .await
                .is_err());
            assert!(attached
                .sdk
                .operation(&denied)
                .await
                .unwrap()
                .operation
                .is_none());
            attached
                .target
                .agent
                .permit_host_capability(
                    attached.caller.clone(),
                    "process.input",
                    &ToolEffect::Control,
                )
                .unwrap();
        }
        let receipt: OperationReceipt<SendReceipt> = match job.kind {
            FiniteJobKind::Process => {
                let frame = Request::new(
                    RequestId::new("lost-input").unwrap(),
                    Call::JobsSend(write.clone()),
                    Some(write_key.clone()),
                )
                .unwrap();
                let mut driver = Driver(attached.control.clone());
                // The stdio handler awaits the actual runner on this test's runtime.
                tokio::task::spawn_blocking(move || lose_reply(&mut driver, &frame))
                    .await
                    .unwrap();
                let lookup: OperationLookup = serde_json::from_value(
                    mcp_call(
                        attached.mcp.peer(),
                        "aw_operations_get",
                        json!({"operation_key":write_key}),
                    )
                    .await,
                )
                .unwrap();
                let Some(OperationView::JobsSend(receipt)) = lookup.operation else {
                    panic!("lost input receipt missing")
                };
                *receipt
            }
            FiniteJobKind::Graph => {
                let mut args = serde_json::to_value(&write).unwrap();
                args["operation_key"] = json!(write_key);
                serde_json::from_value(mcp_call(attached.mcp.peer(), "aw_jobs_send", args).await)
                    .unwrap()
            }
        };
        assert_eq!(receipt.disposition, Disposition::Applied);
        assert_eq!(receipt.operation_ref.origin_agent_ref, attached.origin);
        assert_eq!(receipt.operation_ref.operation_key, write_key);
        assert!(receipt.execution_ref.is_none() && receipt.observation.is_none());
        assert!(matches!(&receipt.value,
            Some(SendReceipt::ProcessInput {operation_key, target: written, input: ProcessInputKind::Text, revision})
            if operation_key == &write_key && written == &target && revision.get() > 0));
        assert_eq!(
            attached
                .sdk
                .jobs_send(write_key.clone(), write.clone())
                .await
                .unwrap(),
            receipt
        );
        let (live, stale) = attached.stale_jobs();
        assert_eq!(
            live.send(&stale, &write_key, &write).await.unwrap(),
            receipt
        );
        let changed = request(ProcessInput::Text {
            text: "must never arrive\n".into(),
        });
        assert!(
            matches!(attached.sdk.jobs_send(write_key.clone(), changed).await,
            Err(aw_client::Error::Control(error)) if error.code == aw_control::ErrorCode::Conflict)
        );

        let eof_key = OperationKey::new(format!("close-{:?}", job.kind)).unwrap();
        let (live, stale) = attached.stale_jobs();
        assert!(matches!(
            live.send(&stale, &eof_key, &request(ProcessInput::Eof {}))
                .await,
            Err(Error::Conflict("finite Job origin writer changed"))
        ));
        let eof = attached
            .sdk
            .jobs_send(eof_key.clone(), request(ProcessInput::Eof {}))
            .await
            .unwrap();
        assert_eq!(eof.disposition, Disposition::Applied);
        assert!(
            matches!(eof.value, Some(SendReceipt::ProcessInput { operation_key, target: closed, input: ProcessInputKind::Eof, .. }) if operation_key == eof_key && closed == target)
        );
        let final_status = attached.settled(&job.job_ref, version).await;
        assert_eq!(final_status.state, FiniteJobState::Ok);
        let stdout = attached
            .sdk
            .jobs_read(stream(Stream::Stdout))
            .await
            .unwrap();
        assert!(stdout.writer_finished);
        assert_eq!(stdout.text, text);

        let (id, _) = attached
            .target
            .host
            .resolve_job_ref(job.job_ref.as_str())
            .unwrap();
        attached.target.host.manager().expire_terminal(&id).unwrap();
        assert!(attached.sdk.jobs_get(job.job_ref).await.is_err());
        let operation = OperationView::JobsSend(Box::new(receipt));
        assert_eq!(
            attached.sdk.operation(&write_key).await.unwrap().operation,
            Some(operation.clone())
        );
        receipts.push((write_key, operation));
    }
    attached.assert_reopened(&state, receipts).await;
}
