use super::*;

#[test]
fn recovery_requires_the_original_key_method_and_target() {
    let key = OperationKey::new("send-1").unwrap();
    let agent = AgentRef::new("/d:d/i:i/p:p/a:one").unwrap();
    let read = |k: &str, op: Value| {
        let lookup = serde_json::from_value(json!({"operation_key": k, "operation":op})).unwrap();
        recovered(lookup, &key, &agent)
    };
    let op = json!({"method":"agents.send","value":{"agent_ref":agent,"receipt":{
        "request_id":"original", "state":"pending", "revision":"1"}}});
    assert!(read("send-1", Value::Null).unwrap().is_none());
    assert_eq!(
        read("send-1", op.clone()).unwrap().unwrap().request_id,
        "original"
    );
    assert!(read("another", op.clone()).is_err());
    let mut foreign = op;
    foreign["value"]["agent_ref"] = json!("/d:d/i:i/p:p/a:two");
    assert!(read("send-1", foreign).is_err());
    let other = json!({"method":"jobs.cancel","value":{"ref":"/d:d/i:i/p:p/a:one/t:1","request_id":"cancel-1","state":"applied"}});
    assert!(read("send-1", other).is_err());
}

#[test]
fn absent_optional_discriminator_retains_the_submission_receipt() {
    let mut result = CallToolResult::structured(
        json!({"request_id":"original","revision":"1","state":"pending"}),
    );
    result.result_type = None;
    let receipt: InputSubmission = content(result).unwrap();
    receipt.validate().unwrap();
    assert_eq!(receipt.request_id, "original");
}

#[test]
fn accepted_tool_error_is_not_a_missing_or_retryable_receipt() {
    let result = CallToolResult::structured_error(
        json!({"code":"unavailable","effect_state":"accepted","message":"Task disclosure withheld."}),
    );
    let error = content::<InputSubmission>(result).unwrap_err();
    assert!(error.to_string().contains("effect_state=Accepted"));
}
