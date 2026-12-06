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
    for encoding in [None, Some("base64")] {
        if let Some(encoding) = encoding {
            args["encoding"] = json!(encoding);
        }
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
    }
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

#[tokio::test]
async fn binary_process_pages_share_raw_offsets_and_delivery_credit_across_clients() {
    let root = Temp::empty();
    let state = Temp::empty();
    // ff, NUL, the UTF-8 bytes for €, and an isolated continuation byte.
    let command =
        r"while [[ ! -e release ]]; do sleep 0.05; done; printf '\377\000\342\202\254\200'";
    let (mut attached, jobs) = ShellJobs::open(&root, &state, command, false).await;
    std::fs::write(root.0.join("release"), []).unwrap();
    let (process, version) = jobs
        .into_iter()
        .find(|(job, _)| job.kind == FiniteJobKind::Process)
        .unwrap();
    assert_eq!(
        attached.settled(&process.job_ref, version).await.state,
        FiniteJobState::Ok
    );
    let node = process.node(1).unwrap();
    let read = |target: &aw_control::FiniteRef, offset: u64, limit| ReadStreamRequest {
        target: target.clone(),
        view: Stream::Stdout,
        offset: offset.into(),
        limit,
    };
    let through = |end: u64| AckNodeRequest {
        node: node.clone(),
        boundary: AckBoundary::Through {
            stream: Stream::Stdout,
            through: end.into(),
        },
    };

    assert!(attached.sdk.supports_binary_read());
    let whole = read(&process.job_ref, 0, 6);
    assert!(matches!(attached.sdk.jobs_read(whole.clone()).await,
        Err(aw_client::Error::Control(error)) if error.code == aw_control::ErrorCode::InvalidArgument));
    let mid = attached
        .sdk
        .jobs_read_binary(read(&process.job_ref, 3, 2))
        .await
        .unwrap();
    assert_eq!(mid.bytes, [0x82, 0xac]);
    assert_eq!(mid.next_offset.unwrap().get(), 5);

    let (inspect, serving) = connect_mcp(
        attached.control.clone(),
        aw_mcp::server::ExportProfile::Inspect,
    )
    .await;
    let mut args = serde_json::to_value(&whole).unwrap();
    args["encoding"] = json!("base64");
    let peek = mcp_call(inspect.peer(), "aw_jobs_read", args).await;
    assert_eq!(peek["base64"], "/wDigqyA");
    assert!(peek.get("text").is_none());
    let peek: aw_control::BinaryStreamPage = serde_json::from_value(peek).unwrap();
    assert_eq!(peek.bytes, [0xff, 0, 0xe2, 0x82, 0xac, 0x80]);
    assert!(peek.writer_finished && peek.next_offset.is_none());
    inspect.cancel().await.unwrap();
    serving.await.unwrap().unwrap();

    let prefix = attached
        .sdk
        .jobs_read_binary_for_ack(read(&node, 0, 2))
        .await
        .unwrap();
    assert_eq!(prefix.bytes, [0xff, 0]);
    assert_eq!(prefix.next_offset.unwrap().get(), 2);
    // The four base64 characters for these two bytes confer exactly two bytes of credit.
    let over = attached
        .sdk
        .jobs_ack(OperationKey::new("over-ack").unwrap(), through(4))
        .await
        .unwrap();
    assert_eq!(over.disposition, Disposition::Failed);
    let acknowledged = attached
        .sdk
        .jobs_ack(OperationKey::new("processed-prefix").unwrap(), through(2))
        .await
        .unwrap();
    assert_eq!(acknowledged.disposition, Disposition::Applied);

    let scalar = attached
        .sdk
        .jobs_read_for_ack(read(&node, 2, 3))
        .await
        .unwrap();
    assert_eq!(scalar.text, "€");
    let mut last = serde_json::to_value(read(&node, 5, 1)).unwrap();
    last["encoding"] = json!("base64");
    last["for_ack"] = json!(true);
    let page = mcp_call(attached.mcp.peer(), "aw_jobs_read", last.clone()).await;
    assert_eq!(page["base64"], "gA==");
    assert_eq!(
        page,
        mcp_call(attached.mcp.peer(), "aw_jobs_read", last).await
    );

    let key = OperationKey::new("processed-all").unwrap();
    let receipt = attached
        .sdk
        .jobs_ack(key.clone(), through(6))
        .await
        .unwrap();
    assert_eq!(receipt.disposition, Disposition::Applied);
    assert!(receipt
        .value
        .as_ref()
        .is_some_and(|value| value.changed && !value.released));
    attached
        .assert_reopened(
            &state,
            vec![(key, OperationView::JobsAck(Box::new(receipt)))],
        )
        .await;
}
