#![cfg(feature = "wire")]

use aw_control::process_extension::{Answer, Reply, Request};
use serde_json::{json, Value};

fn request(wire: Value) -> Request {
    Request::decode(&serde_json::to_vec(&wire).unwrap()).unwrap()
}

#[test]
fn describe_and_invoke_are_correlated_not_activation_or_ctx_authority() {
    let describe =
        request(json!({"v":3,"id":"h:1","method":"describe","params":{"extension":"review"}}));
    let def =
        json!({"owner":"review","role":"view","id":"brief","revision":"v1","contract_version":1});
    let manifest = json!({"name":"review","revision":"host-v1","definitions":[{
        "definition":def,"input_schema":{"type":"object"},"result_schema":{"type":"string"},"requested_ports":["state_read"]
    }]});
    let answer = |id: &str, m: &Value| {
        serde_json::to_vec(&json!({"v":3,"id":id,"ok":true,"result":m})).unwrap()
    };
    let Answer::Manifest(m) = Reply::decode_for(&describe, &answer("h:1", &manifest)).unwrap()
    else {
        panic!("expected validated manifest")
    };
    assert!(Reply::decode_for(&describe, &answer("h:2", &manifest)).is_err());
    let mut wrong_role = manifest.clone();
    wrong_role["definitions"][0]["requested_ports"] = json!(["tools_call"]);
    assert!(Reply::decode_for(&describe, &answer("h:1", &wrong_role)).is_err());
    let mut external = manifest.clone();
    external["definitions"][0]["input_schema"] = json!({"$ref":"https://example.invalid/schema"});
    assert!(Reply::decode_for(&describe, &answer("h:1", &external)).is_err());

    let mut invoke = request(
        json!({"v":3,"id":"h:2","method":"invoke","params":{"definition":def,"invocation":"scope-1","budget":{"remaining_ms":12000,"nested_calls":2,"depth":0},"input":{}}}),
    );
    // Reusing a checked request still correlates each frame and counts
    // the encoded result against the View ceiling, not just text content.
    let (checked, frame) = invoke.encode_checked().unwrap();
    assert_eq!(
        frame.strip_suffix(b"\n"),
        Some(serde_json::to_vec(&invoke).unwrap().as_slice())
    );
    let text = "x".repeat(32 * 1024 - 2);
    assert!(checked.decode_reply(&answer("h:1", &json!(text))).is_err());
    assert!(checked.decode_reply(&answer("h:2", &json!(text))).is_ok());
    assert!(checked
        .decode_reply(&answer("h:2", &json!(text + "x")))
        .is_err());
    let child = request(
        json!({"v":3,"id":"c:1","method":"ctx.state.get","params":{"invocation":"scope-1","key":"settings"}}),
    );
    use aw_control::process_extension::{Call, HostCall, Port};
    let Call::Host(HostCall::Invoke(i)) = &invoke.call else {
        unreachable!()
    };
    let Call::Child(c) = &child.call else {
        unreachable!()
    };
    let decl = m.resolve(&i.definition).unwrap();
    assert!(i.check_port(c, decl, &[]).is_err());
    i.check_port(c, decl, &[Port::StateRead]).unwrap();
    let mut other = i.clone();
    other.invocation = aw_control::process_extension::Token::new("scope-2").unwrap();
    assert!(other.check_port(c, decl, &[Port::StateRead]).is_err());
    assert!(matches!(
        Reply::decode_for(
            &child,
            &answer(
                "c:1",
                &json!({"invocation":"scope-1","seq":"4","key":"settings","value":4})
            )
        )
        .unwrap(),
        Answer::Returned(_)
    ));
    assert!(Reply::decode_for(&child, &answer("h:1", &json!("wrong peer"))).is_err());

    // Backslashes take two bytes each in compact JSON, plus the string quotes.
    let escaped = "\\".repeat(32 * 1024 - 1);
    let Call::Host(HostCall::Invoke(i)) = &mut invoke.call else {
        unreachable!()
    };
    i.input = aw_control::process_extension::Body::new(json!(escaped)).unwrap();
    let (_, frame) = invoke.encode_checked().unwrap();
    assert!(Request::decode(frame.strip_suffix(b"\n").unwrap()).is_ok());
    let Call::Host(HostCall::Invoke(i)) = &mut invoke.call else {
        unreachable!()
    };
    i.input = aw_control::process_extension::Body::new(json!(escaped + "\\")).unwrap();
    assert!(invoke.encode_checked().is_err());
    assert!(invoke.checked().is_err());
}

#[test]
fn reject_legacy_ambiguous_and_unbounded_frames() {
    for frame in [
        r#"{"v":2,"id":"h:1","method":"describe","params":{"extension":"e"}}"#,
        r#"{"v":3,"id":"c:1","method":"describe","params":{"extension":"e"}}"#,
        r#"{"v":3,"id":"h:01","method":"describe","params":{"extension":"e"}}"#,
        r#"{"v":3,"id":"h:1","method":"describe","params":{"extension":"e"},"caller":"owner"}"#,
        r#"{"v":3,"id":"c:1","method":"ctx.agent.send","params":{}}"#,
        r#"{"v":3,"id":"h:1","method":"describe","params":{"extension":"e","abi":2}}"#,
    ] {
        assert!(Request::decode(frame.as_bytes()).is_err(), "{frame}");
    }
    let req = request(json!({"v":3,"id":"h:1","method":"describe","params":{"extension":"e"}}));
    let mut reply = br#"{"v":3,"id":"h:1","ok":true,"result":{ "#.to_vec();
    reply.resize(132 * 1024, b' ');
    reply.extend_from_slice(br#""name":"e","revision":"1","definitions":[]}}"#);
    assert!(Reply::decode_for(&req, &reply).is_err());
    assert!(Reply::decode_for(
        &req,
        br#"{"v":3,"id":"h:1","ok":false,"result":null,"error":"unavailable"}"#
    )
    .is_err());
}

#[cfg(feature = "schema")]
#[test]
fn closed_request_schemas_include_the_envelope_in_each_method() {
    let schema = schemars::schema_for!(Request).to_value();
    let mut methods = std::collections::BTreeSet::new();
    for branch in schema["oneOf"].as_array().unwrap() {
        let props = &branch["properties"];
        assert_eq!(branch["additionalProperties"], false);
        assert_eq!(props["v"]["const"], 3);
        assert_eq!(branch["required"], json!(["v", "id", "method", "params"]));
        let method = props["method"]["const"].as_str().unwrap();
        let ns = if method.starts_with("ctx.") {
            "^c:"
        } else {
            "^h:"
        };
        assert!(props["id"]["pattern"].as_str().unwrap().starts_with(ns));
        assert!(methods.insert(method));
    }
    assert!(methods.is_superset(&["describe", "invoke", "ctx.state.get"].into()));
}
