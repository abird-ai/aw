#![cfg(feature = "schema")]
use aw_control::{
    catalog, decode_incoming, decode_request, Capabilities, IncomingError, Method, VERSION,
};
use serde_json::json;

#[test]
fn schemas_are_not_capabilities_or_executable_requests() {
    let caps = Capabilities::baseline();
    for name in catalog::DECLARATIONS {
        let s = catalog::lookup(name).unwrap();
        assert_eq!(s.control_version, VERSION);
        for schema in [&s.params, &s.result] {
            assert_eq!(
                schema["$schema"],
                "https://json-schema.org/draft/2020-12/schema"
            );
        }
        assert!(!caps.methods.iter().any(|m| m == name));
        let bytes =
            serde_json::to_vec(&json!({"v":2,"method":name,"id":"independent","params":{}}))
                .unwrap();
        assert!(decode_request(&bytes).is_err());
        assert!(
            matches!(decode_incoming(&bytes),Err(IncomingError::Unsupported(id)) if id.as_str()=="independent")
        );
    }
    for method in Method::ALL {
        assert!(catalog::lookup(method.as_str()).is_some());
    }
    assert!(catalog::lookup("jobs.start").is_none());
    let job = catalog::lookup("jobs.read").unwrap();
    let offset = &job.params["properties"]["offset"];
    assert_eq!(offset["type"], "string"); // exact DecimalU64, not a JS number
    assert!(job.result["required"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p == "next_offset"));

    for frame in [
        r#"{"v":2,"method":"agents.get","id":"invalid","params":{}}"#,
        r#"{"v":2,"method":"context.apply","id":"invalid","id":"other","params":{}}"#,
        r#"{"v":1,"method":"context.apply","id":"legacy","params":{}}"#,
        r#"{"v":2,"method":"context.apply","id":"invalid","params":[],"caller":"owner"}"#,
    ] {
        assert!(matches!(
            decode_incoming(frame.as_bytes()),
            Err(IncomingError::Invalid(_))
        ));
    }
}
