//! Portable clients share their authenticated delivery credit and leave native output ownership intact.
use super::*;
use attached_control::{lose_reply, mcp_call, Driver};
use aw_control::{
    AckBoundary, AckNodeRequest, AckReceipt, Call, Disposition, FiniteJobKind, FiniteJobState,
    OperationKey, OperationLookup, OperationReceipt, OperationView, ReadStreamRequest, Request,
    RequestId, Stream, StreamPage,
};
use finite_control::{connect_mcp, ShellJobs};
use rmcp::model::{CallToolRequestParams, CallToolResponse};

#[tokio::test]
async fn ack_delivered_graph_output_across_clients_without_releasing_another_owner() {
    let root = Temp::empty();
    let state = Temp::empty();
    let command = "while [[ ! -e release ]]; do sleep 0.05; done; printf abcdef; printf unread >&2";
    let (mut attached, jobs) = ShellJobs::open(&root, &state, command, false).await;
    std::fs::write(root.0.join("release"), []).unwrap();
    let (graph, version) = jobs
        .into_iter()
        .find(|(job, _)| job.kind == FiniteJobKind::Graph)
        .unwrap();
    assert_eq!(
        attached.settled(&graph.job_ref, version).await.state,
        FiniteJobState::Ok
    );
    let node = graph.node(1).unwrap();
    let read = |view, limit| ReadStreamRequest {
        target: node.clone(),
        view,
        offset: 0.into(),
        limit,
    };
    let ack = |boundary| AckNodeRequest {
        node: node.clone(),
        boundary,
    };
    let through = ack(AckBoundary::Through {
        stream: Stream::Stdout,
        through: 3.into(),
    });
    let key = OperationKey::new("first-three").unwrap();

    let (inspect, serving) = connect_mcp(
        attached.control.clone(),
        aw_mcp::server::ExportProfile::Inspect,
    )
    .await;
    let tools = inspect.peer().list_all_tools().await.unwrap();
    assert!(tools.iter().any(|tool| tool.name == "aw_jobs_read"));
    assert!(!tools.iter().any(|tool| tool.name == "aw_jobs_ack"));
    let mut args = serde_json::to_value(read(Stream::Stdout, 6)).unwrap();
    let peek: StreamPage =
        serde_json::from_value(mcp_call(inspect.peer(), "aw_jobs_read", args.clone()).await)
            .unwrap();
    assert_eq!(peek.text, "abcdef");
    args["for_ack"] = json!(true);
    let CallToolResponse::Complete(refused) = inspect
        .peer()
        .call_tool_once(
            CallToolRequestParams::new("aw_jobs_read")
                .with_arguments(args.as_object().unwrap().clone()),
        )
        .await
        .unwrap()
    else {
        panic!("expected Inspect delivery refusal")
    };
    assert_eq!(refused.is_error, Some(true));
    let error: aw_control::ControlError =
        serde_json::from_value(refused.structured_content.unwrap()).unwrap();
    assert_eq!(
        (error.code, error.effect_state),
        (
            aw_control::ErrorCode::Unsupported,
            aw_control::EffectState::NotStarted
        )
    );
    inspect.cancel().await.unwrap();
    serving.await.unwrap().unwrap();

    let mut args = serde_json::to_value(read(Stream::Stdout, 3)).unwrap();
    args["for_ack"] = json!(true);
    let page: StreamPage =
        serde_json::from_value(mcp_call(attached.mcp.peer(), "aw_jobs_read", args).await).unwrap();
    assert_eq!(page.text, "abc");
    let unread = ack(AckBoundary::Through {
        stream: Stream::Stdout,
        through: 6.into(),
    });
    let premature = attached
        .sdk
        .jobs_ack(OperationKey::new("peek-only").unwrap(), unread)
        .await
        .unwrap();
    assert_eq!(
        premature.disposition,
        Disposition::Failed,
        "only the three delivered bytes are ACKable, even after absolute inspection of all six"
    );
    assert!(premature.value.is_none());

    let frame = Request::new(
        RequestId::new("lost-ack").unwrap(),
        Call::JobsAck(through.clone()),
        Some(key.clone()),
    )
    .unwrap();
    lose_reply(&mut Driver(attached.control.clone()), &frame);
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
    let Some(OperationView::JobsAck(receipt)) = lookup.operation else {
        panic!("lost ACK receipt missing")
    };
    assert_eq!(receipt.disposition, Disposition::Applied);
    assert_eq!(
        receipt.value.as_ref(),
        Some(&AckReceipt {
            operation_key: key.clone(),
            target: node.clone(),
            boundary: through.boundary,
            changed: true,
            released: false,
        })
    );
    assert_eq!(
        attached.sdk.jobs_ack(key.clone(), through).await.unwrap(),
        *receipt
    );

    // Enroll stderr and leave five bytes unread for explicit terminal Finish.
    let stderr = read(Stream::Stderr, 1);
    let prefix = attached
        .sdk
        .jobs_read_for_ack(stderr.clone())
        .await
        .unwrap();
    assert_eq!(prefix.text, "u");
    let finish = ack(AckBoundary::Finish {});
    assert!(
        matches!(attached.sdk.jobs_ack(key.clone(), finish.clone()).await,
        Err(aw_client::Error::Control(error)) if error.code == aw_control::ErrorCode::Conflict)
    );
    let finish_key = OperationKey::new("finish-node").unwrap();
    let mut args = serde_json::to_value(&finish).unwrap();
    args["operation_key"] = json!(finish_key);
    let finished: OperationReceipt<AckReceipt> =
        serde_json::from_value(mcp_call(attached.mcp.peer(), "aw_jobs_ack", args).await).unwrap();
    assert_eq!(finished.disposition, Disposition::Applied);
    assert_eq!(
        finished.value.as_ref(),
        Some(&AckReceipt {
            operation_key: finish_key.clone(),
            target: node.clone(),
            boundary: finish.boundary,
            changed: true,
            released: false,
        })
    );

    // The independent original Job owner still retains both streams, including the unread suffix.
    assert_eq!(
        attached
            .sdk
            .jobs_read(read(Stream::Stdout, 6))
            .await
            .unwrap()
            .text,
        "abcdef"
    );
    assert_eq!(
        attached
            .sdk
            .jobs_read(read(Stream::Stderr, 6))
            .await
            .unwrap()
            .text,
        "unread"
    );
    let (id, _) = attached.target.host.resolve_job_ref(node.as_str()).unwrap();
    let manager = attached.target.host.manager();
    let native_owner = manager.job_output_owner(&id).unwrap();
    let released = manager
        .finish_output_for_owner(&id, Some(1), Some(OutputStream::Stderr), native_owner)
        .unwrap();
    assert!(released.changed && released.released);
    assert!(attached.sdk.jobs_read(stderr).await.is_err());
    manager.expire_terminal(&id).unwrap();
    attached
        .assert_reopened(
            &state,
            vec![
                (key, OperationView::JobsAck(receipt)),
                (finish_key, OperationView::JobsAck(Box::new(finished))),
            ],
        )
        .await;
}
