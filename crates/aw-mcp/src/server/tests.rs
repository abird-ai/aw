use super::*;
use serde_json::json;

#[test]
fn catalog_arguments_preserve_control_identity_and_explicit_revocation() {
    // Exercise the exported catalog through AW's existing MCP client schema
    // admission, including nested definitions and the protocol's object shape.
    let catalog = Method::ALL.map(|method| {
        let tool = tool_definition(method).unwrap();
        let (_, _, validator) = crate::offered(&tool, "aw").unwrap();
        (method, validator)
    });
    let validator = |method| {
        &catalog
            .iter()
            .find(|(candidate, _)| *candidate == method)
            .unwrap()
            .1
    };
    let decode =
        |method, value: &Value| decode_arguments(method, value.as_object().unwrap().clone());

    let mut revoke = json!({
        "agent_ref": "/d:local/i:alice/p:repo/a:root",
        "expected_revision": "18446744073709551615",
        "principal_ref": "/d:local/i:bob",
        "permissions": null
    });
    assert!(validator(Method::AgentsAccessSet).is_valid(&revoke));
    let request = decode(Method::AgentsAccessSet, &revoke).unwrap();
    assert!(request.operation_key.is_none());
    assert!(matches!(
        request.call,
        Call::AgentsAccessSet(aw_control::SetAgentAccessRequest {
            permissions: None,
            ..
        })
    ));
    revoke.as_object_mut().unwrap().remove("permissions");
    assert!(!validator(Method::AgentsAccessSet).is_valid(&revoke));
    assert!(decode(Method::AgentsAccessSet, &revoke).is_err());
    revoke["permissions"] = Value::Null;
    revoke["expected_revision"] = json!(1);
    assert!(!validator(Method::AgentsAccessSet).is_valid(&revoke));
    assert!(decode(Method::AgentsAccessSet, &revoke).is_err());
    revoke["expected_revision"] = json!("1");
    revoke["operation_key"] = json!("not-a-CAS-receipt");
    assert!(!validator(Method::AgentsAccessSet).is_valid(&revoke));
    assert!(decode(Method::AgentsAccessSet, &revoke).is_err());

    let mut close = json!({
        "agent_ref": "/d:local/i:alice/p:repo/a:root",
        "expected_revision": "1",
    });
    assert!(validator(Method::AgentsClose).is_valid(&close));
    let request = decode(Method::AgentsClose, &close).unwrap();
    assert!(request.operation_key.is_none());
    assert!(matches!(request.call, Call::AgentsClose(_)));
    close["operation_key"] = json!("close-is-CAS");
    assert!(!validator(Method::AgentsClose).is_valid(&close));
    assert!(decode(Method::AgentsClose, &close).is_err());
    close.as_object_mut().unwrap().remove("operation_key");
    close.as_object_mut().unwrap().remove("expected_revision");
    assert!(!validator(Method::AgentsClose).is_valid(&close));
    assert!(decode(Method::AgentsClose, &close).is_err());

    let agent_ref = "/d:local/i:alice/p:repo/a:root";
    let input_id = format!("q:{}", "a".repeat(64));
    for (method, mut arguments) in [
        (Method::InputsList, json!({"agent_ref": agent_ref})),
        (Method::HarnessesList, json!({"limit": 1})),
        (Method::SandboxesList, json!({"limit": 1})),
        (
            Method::InputsRead,
            json!({
                "agent_ref": agent_ref, "id": input_id,
                "expected_revision": "1", "offset": 0, "limit": 4,
            }),
        ),
    ] {
        assert!(validator(method).is_valid(&arguments));
        assert!(decode(method, &arguments).unwrap().operation_key.is_none());
        arguments["operation_key"] = json!("inspection-is-read-only");
        assert!(!validator(method).is_valid(&arguments));
        assert!(decode(method, &arguments).is_err());
    }

    for (method, mut arguments) in [
        (
            Method::InputsAdd,
            json!({
                "agent_ref": agent_ref, "expected_revision": "1",
                "items": [{"text": "Draft input", "intent": {"kind": "followup"}}],
            }),
        ),
        (
            Method::InputsEdit,
            json!({
                "agent_ref": agent_ref, "expected_revision": "1",
                "id": input_id, "edit": {"text": "Revised draft"},
            }),
        ),
        (
            Method::InputsDelete,
            json!({
                "agent_ref": agent_ref, "expected_revision": "1",
                "ids": [input_id],
            }),
        ),
        (
            Method::InputsSend,
            json!({"agent_ref": agent_ref, "expected_revision": "1"}),
        ),
    ] {
        assert!(!validator(method).is_valid(&arguments));
        assert!(decode(method, &arguments).is_err());
        arguments["operation_key"] = json!("compose-inputs");
        assert!(validator(method).is_valid(&arguments));
        let request = decode(method, &arguments).unwrap();
        assert_eq!(request.call.method(), method);
        assert_eq!(request.operation_key.unwrap().as_str(), "compose-inputs");
        arguments
            .as_object_mut()
            .unwrap()
            .remove("expected_revision");
        assert!(!validator(method).is_valid(&arguments));
        assert!(decode(method, &arguments).is_err());
    }

    let mut activation = json!({
        "agent_ref": agent_ref, "revision": "hrev_exact",
        "expected_binding": "9007199254740993", "boundary": "next_turn",
    });
    assert!(!validator(Method::HarnessesActivate).is_valid(&activation));
    assert!(decode(Method::HarnessesActivate, &activation).is_err());
    activation["operation_key"] = json!("activate:one");
    assert!(validator(Method::HarnessesActivate).is_valid(&activation));
    let request = decode(Method::HarnessesActivate, &activation).unwrap();
    assert_eq!(request.operation_key.unwrap().as_str(), "activate:one");
    assert!(
        matches!(request.call, Call::HarnessesActivate(params) if params.expected_binding.get() == 9_007_199_254_740_993)
    );
    activation["boundary"] = json!("immediate");
    assert!(!validator(Method::HarnessesActivate).is_valid(&activation));
    assert!(decode(Method::HarnessesActivate, &activation).is_err());
    activation["boundary"] = json!("next_turn");
    activation["expected_binding"] = json!("18446744073709551615");
    assert!(decode(Method::HarnessesActivate, &activation).is_err());
    activation["expected_binding"] = json!("0");
    assert!(decode(Method::HarnessesActivate, &activation).is_err());
    activation["expected_binding"] = json!("1");
    activation["caller"] = json!("owner");
    assert!(!validator(Method::HarnessesActivate).is_valid(&activation));
    assert!(decode(Method::HarnessesActivate, &activation).is_err());

    let lookup = json!({"operation_key": "create-helper"});
    assert!(validator(Method::OperationsGet).is_valid(&lookup));
    let request = decode(Method::OperationsGet, &lookup).unwrap();
    assert!(request.operation_key.is_none());
    let Call::OperationsGet(params) = request.call else {
        panic!("lookup key was mistaken for an envelope key");
    };
    assert_eq!(params.operation_key.as_str(), "create-helper");

    let read = json!({"target": "/d:local/i:alice/p:repo/a:root", "after": null});
    assert!(validator(Method::ObservationsRead).is_valid(&read));
    assert!(matches!(
        decode(Method::ObservationsRead, &read).unwrap().call,
        Call::ObservationsRead(_)
    ));
    let mut watch = json!({
        "target": "/d:local/i:alice/p:repo/a:root/t:7",
        "after": "opaque-cursor",
        "wait_ms": aw_control::MAX_OBSERVATION_WAIT_MS,
    });
    assert!(validator(Method::ObservationsWatch).is_valid(&watch));
    assert!(decode(Method::ObservationsWatch, &watch)
        .unwrap()
        .operation_key
        .is_none());
    watch["wait_ms"] = json!(aw_control::MAX_OBSERVATION_WAIT_MS + 1);
    assert!(!validator(Method::ObservationsWatch).is_valid(&watch));
    assert!(decode(Method::ObservationsWatch, &watch).is_err());
    watch["wait_ms"] = json!(0);
    watch["after"] = Value::Null;
    assert!(!validator(Method::ObservationsWatch).is_valid(&watch));
    assert!(decode(Method::ObservationsWatch, &watch).is_err());

    let mut create = serde_json::to_value(aw_control::CreateAgentRequest {
        from: Some(aw_control::AgentHistorySource::Turn(
            aw_control::TurnRef::new("/d:local/i:alice/p:repo/a:root/t:7").unwrap(),
        )),
        title: Some("Helper".into()),
        task: Some("Inspect the project.".into()),
        access: aw_control::AgentCreateAccess::Custom(vec![aw_control::AgentCreateAccessGrant {
            principal_ref: aw_control::PrincipalRef::new("/d:local/i:bob").unwrap(),
            permissions: aw_control::AgentPermissions {
                view: true,
                ..Default::default()
            },
        }]),
        sandbox: aw_control::AgentSandboxSelection::Existing(
            aw_control::SandboxRef::new("/d:local/i:alice/p:repo/s:work").unwrap(),
        ),
        ..Default::default()
    })
    .unwrap();
    assert!(!validator(Method::AgentsCreate).is_valid(&create));
    assert!(decode(Method::AgentsCreate, &create).is_err());
    create["operation_key"] = json!("create-helper");
    assert!(validator(Method::AgentsCreate).is_valid(&create));
    let request = decode(Method::AgentsCreate, &create).unwrap();
    assert_eq!(request.operation_key.unwrap().as_str(), "create-helper");
    assert!(matches!(request.call, Call::AgentsCreate(_)));
    create["caller"] = json!("owner");
    assert!(!validator(Method::AgentsCreate).is_valid(&create));
    let error = decode(Method::AgentsCreate, &create).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(error.effect_state, EffectState::NotStarted);
}
