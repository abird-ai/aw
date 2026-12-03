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
    let CallToolResponse::Complete(projected) = project_response(Method::AgentsSend, response)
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
        Method::AgentsCreate,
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
        let response = Response::success(internal_id(), ResultValue::JobsGet(observation));
        response.validate().unwrap();
        let CallToolResponse::Complete(projected) = project_response(Method::JobsGet, response)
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
        fitted.structured_content.unwrap()["observation"]["result"]["answer"],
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
