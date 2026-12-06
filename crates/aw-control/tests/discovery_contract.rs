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
    for retired in [
        "clock.at",
        "clock_at",
        "observations.read",
        "observations.watch",
        "harnesses.binding",
        "harnesses.for_turn",
        "harnesses.fork",
    ] {
        assert!(catalog::lookup(retired).is_none());
        let frame = serde_json::to_vec(&json!({"v":2,"id":"retired","method":retired,"params":{}}))
            .unwrap();
        assert!(matches!(
            decode_incoming(&frame),
            Err(IncomingError::Unsupported(_))
        ));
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

#[test]
fn a_single_component_method_is_discoverable_and_routable() {
    let mut caps = Capabilities::baseline();
    assert!(!caps.supports(Method::Alarm));
    caps.methods.push(Method::Alarm.as_str().into());
    caps.validate().unwrap();
    let params = json!({"turn":"/d:d/i:i/p:p/a:a/t:1","at":"0"});
    let mut frame = json!({"v":2,"id":"a","operation_key":"set","method":"alarm","params":params});
    assert_eq!(
        decode_incoming(&serde_json::to_vec(&frame).unwrap())
            .unwrap()
            .call
            .method(),
        Method::Alarm
    );
    frame["v"] = json!(1);
    assert!(matches!(
        decode_incoming(&serde_json::to_vec(&frame).unwrap()),
        Err(IncomingError::Invalid(_))
    ));

    for malformed in ["", ".alarm", "alarm.", "alarm..get", "Alarm", "9alarm"] {
        *caps.methods.last_mut().unwrap() = malformed.into();
        assert!(caps.validate().is_err(), "{malformed}");
    }
}
