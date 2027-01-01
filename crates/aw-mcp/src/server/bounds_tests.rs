use super::*;
use aw_control::{
    DecimalU64, InputSubmission, JobLookup, QueueState, TurnAttachment, TurnObservation, TurnRef,
    TurnResult, TurnStatus,
};
use rmcp::{
    model::ClientJsonRpcMessage,
    transport::async_rw::{JsonRpcMessageCodec, JsonRpcMessageCodecError},
};
use tokio_util::{bytes::BytesMut, codec::Decoder};

#[test]
fn sandbox_pages_keep_exact_rows_and_cursor_or_refuse_the_complete_result() {
    use aw_control::{ProjectRef, SandboxLifecycle, SandboxPage, SandboxRef, SandboxSummary};
    let handle = "a".repeat(64);
    let project = ProjectRef::new(format!("/d:{handle}/i:{handle}/p:{handle}")).unwrap();
    let parent = SandboxRef::new(format!("{project}/s:{handle}")).unwrap();
    for count in [120, usize::from(aw_control::MAX_SANDBOX_LIST)] {
        let items: Vec<_> = (0..count)
            .map(|n| SandboxSummary {
                sandbox_ref: SandboxRef::new(format!("{project}/s:{n:064}")).unwrap(),
                project: project.clone(),
                rev: u64::MAX.into(),
                lifecycle: SandboxLifecycle::Open,
                parent: Some(parent.clone()),
                source_count: 1,
            })
            .collect();
        let page = SandboxPage {
            project: project.clone(),
            next_cursor: Some(items.last().unwrap().sandbox_ref.clone()),
            items,
        };
        let expected = serde_json::to_value(&page).unwrap();
        let response = Response::success(internal_id(), ResultValue::SandboxesList(page));
        response.validate().unwrap();
        let CallToolResponse::Complete(result) =
            project_response(Method::SandboxesList.is_mutating(), response)
        else {
            panic!("expected complete MCP result")
        };
        assert!(aw_mcp_protocol::serialized_result_len(&result).unwrap() <= MAX_TOOL_RESULT_BYTES);
        if count == 120 {
            assert_eq!(result.structured_content, Some(expected));
            assert!(result.content[0]
                .as_text()
                .unwrap()
                .text
                .contains("omitted"));
        } else {
            let error: ControlError =
                serde_json::from_value(result.structured_content.unwrap()).unwrap();
            assert_eq!(
                (error.code, error.effect_state),
                (ErrorCode::LimitExceeded, EffectState::NotStarted)
            );
        }
    }
}

#[test]
fn finite_page_fits_the_final_timestamped_mcp_envelope() {
    use aw_mcp_protocol::{serialized_result_len, ResultProjection};
    use aw_tools::{
        filesystem::job_manager::{JobReadEncoding, OutputPage, OutputSource},
        receipt_policy::ReceiptProfile,
        OperationId,
    };
    let bytes = "雪\n\"".repeat(128).into_bytes();
    let page = OutputPage {
        offset: 0,
        next_offset: None,
        observed_bytes: bytes.len() as u64,
        retained_bytes: bytes.len() as u64,
        writer_finished: true,
        truncated: false,
        source: OutputSource::Materialized,
        bytes,
    };
    let ceiling = SerializedResultBytes::new(256).unwrap();
    let projection = ResultProjection::new(
        ReceiptProfile {
            unix_ts: true,
            ..Default::default()
        },
        OperationId::JobsRead,
        Some(77),
        ceiling,
    );
    let (result, represented) = page
        .fit(JobReadEncoding::Text, |chunk| {
            projection.try_exact(CallToolResult::success(vec![
                ContentBlock::text(chunk.data.to_owned()),
                ContentBlock::text(format!("next={}", chunk.next_offset)),
            ]))
        })
        .unwrap()
        .unwrap();
    assert!(represented > 0 && represented < page.bytes.len());
    assert_eq!(
        result.content[0].as_text().unwrap().text.as_bytes(),
        &page.bytes[..represented]
    );
    assert_eq!(
        result.content[1].as_text().unwrap().text,
        format!("next={represented}")
    );
    assert!(serialized_result_len(&result).unwrap() <= ceiling.get());
    assert!(aw_mcp_protocol::has_visible_receipt_timestamp(&result, 77));
}

#[test]
fn largest_escaped_stream_page_preserves_the_complete_raw_range() {
    use aw_control::{job_contracts::payload::MAX_STREAM_BYTES, FiniteRef, Stream, StreamPage};
    let page = StreamPage {
        target: FiniteRef::try_from("/d:d/i:i/p:p/a:a/t:1/j:shell".to_owned()).unwrap(),
        stream: Stream::Stdout,
        offset: 0.into(),
        limit: MAX_STREAM_BYTES as u16,
        text: "\0".repeat(MAX_STREAM_BYTES),
        next_offset: Some((MAX_STREAM_BYTES as u64).into()),
        retained_bytes: (MAX_STREAM_BYTES as u64 + 10).into(),
        total_bytes: (MAX_STREAM_BYTES as u64 + 10).into(),
        truncated: false,
        writer_finished: true,
    };
    let expected = serde_json::to_value(&page).unwrap();
    let response = Response::success(
        internal_id(),
        ResultValue::JobsRead(aw_control::StreamReadPage::Text(page)),
    );
    response.validate().unwrap();
    let CallToolResponse::Complete(result) =
        project_response(Method::JobsRead.is_mutating(), response)
    else {
        panic!("expected a complete stream page");
    };
    assert!(aw_mcp_protocol::serialized_result_len(&result).unwrap() <= MAX_TOOL_RESULT_BYTES);
    assert_eq!(result.structured_content, Some(expected));
}

#[test]
fn bounded_codec_and_projection_preserve_original_facts() {
    let mut codec =
        JsonRpcMessageCodec::<ClientJsonRpcMessage>::new_with_max_length(MAX_MCP_REQUEST_BYTES);
    let mut input = BytesMut::from(
        r#"{"jsonrpc":"2.0","id":"framing","method":"tools/list","params":{}}"#.as_bytes(),
    );
    assert!(codec.decode(&mut input).unwrap().is_none());
    input.extend_from_slice(b"\n");
    assert!(codec.decode(&mut input).unwrap().is_some());
    input.extend_from_slice(&vec![b'x'; MAX_MCP_REQUEST_BYTES + 1]);
    assert!(matches!(
        codec.decode(&mut input),
        Err(JsonRpcMessageCodecError::MaxLineLengthExceeded)
    ));

    let receipt = InputSubmission {
        request_id: "original-queue-intent".into(),
        state: QueueState::Pending,
        revision: DecimalU64::new(1),
        turn_id: None,
    };
    let response = Response::success(internal_id(), ResultValue::AgentsSend(receipt.clone()));
    response.validate().unwrap();
    let CallToolResponse::Complete(projected) =
        project_response(Method::AgentsSend.is_mutating(), response)
    else {
        panic!("control calls return complete MCP submissions")
    };
    assert_eq!(projected.is_error, Some(false));
    let text = projected.content[0].as_text().unwrap();
    assert!(text.text.contains("original-queue-intent"));
    assert_eq!(
        serde_json::from_str::<Value>(&text.text).unwrap(),
        serde_json::to_value(&receipt).unwrap()
    );
    assert_eq!(
        projected.structured_content,
        Some(serde_json::to_value(&receipt).unwrap())
    );
    assert_eq!(
        serde_json::to_value(&projected).unwrap()["resultType"],
        "complete"
    );

    let error = control_error(
        ErrorCode::UnknownOutcome,
        "Inspect the original operation after response loss.",
        EffectState::Unknown,
    );
    let CallToolResponse::Complete(projected) = project_response(
        Method::AgentsCreate.is_mutating(),
        Response::error(internal_id(), error.clone()),
    ) else {
        panic!("an uncertain outcome remains a tool error")
    };
    assert_eq!(projected.is_error, Some(true));
    assert_eq!(
        serde_json::from_str::<ControlError>(&projected.content[0].as_text().unwrap().text)
            .unwrap(),
        error
    );
    assert_eq!(
        projected.structured_content,
        Some(serde_json::to_value(error).unwrap())
    );

    let project_answer = |answer: &str| {
        let observation = JobLookup {
            execution_ref: TurnRef::new("/d:local/i:alice/p:repo/a:root/t:1").unwrap(),
            observation: Some(TurnObservation {
                status: TurnStatus::Completed,
                attachment: TurnAttachment::Conflict,
                provider_dispatch_unknown: false,
                result: Some(TurnResult {
                    answer: answer.into(),
                    answer_truncated: false,
                    needs_reconciliation: true,
                }),
            }),
        };
        let response = Response::success(
            internal_id(),
            ResultValue::JobsGet(aw_control::JobSnapshot::Snapshot {
                version: aw_control::JobVersion::new("original").unwrap(),
                value: aw_control::JobSnapshotValue::Turn {
                    job: observation,
                    activity: Some(aw_control::TurnJobActivity::Settled {
                        outcome: aw_control::SettledTurnOutcome::Completed,
                    }),
                    admitted_harness: aw_control::HarnessSelection::Unbound,
                },
            }),
        );
        response.validate().unwrap();
        let CallToolResponse::Complete(projected) =
            project_response(Method::JobsGet.is_mutating(), response)
        else {
            panic!("expected a complete MCP result")
        };
        projected
    };
    // Escaped payload bytes count toward the whole result, not block metadata.
    let answer = "\n".repeat(20 * 1024);
    let fitted = project_answer(&answer);
    assert_eq!(fitted.is_error, Some(false));
    assert_eq!(
        fitted.structured_content.unwrap()["value"]["job"]["observation"]["result"]["answer"],
        answer
    );

    // Beyond the result ceiling, retain the original fact instead of truncating it.
    let projected = project_answer(&"\n".repeat(aw_control::MAX_ANSWER_BYTES));
    assert_eq!(projected.is_error, Some(true));
    let error: ControlError =
        serde_json::from_value(projected.structured_content.clone().unwrap()).unwrap();
    assert_eq!(error.code, ErrorCode::LimitExceeded);
    assert_eq!(error.effect_state, EffectState::NotStarted);
    assert!(aw_mcp_protocol::serialized_result_len(&projected).unwrap() <= MAX_TOOL_RESULT_BYTES);
}
