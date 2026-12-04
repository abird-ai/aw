#![cfg(feature = "wire")]

use aw_control::{inference::*, AgentRef};
use serde_json::{from_value, json, to_value};

#[test]
fn exact_target_read_cannot_downgrade_or_substitute_an_issuer() {
    let agent = AgentRef::new("/d:d/i:i/p:p/a:a").unwrap();
    let observed =
        json!({"account_id":"account@host", "inference_executor":"device:01", "model":"org/model"});
    let pin = json!({"issuer":"deployment:public-a", "revision":"build.9"});
    let mut request: InspectInferenceRequest =
        from_value(json!({"agent_ref":agent, "expected":observed, "required_revision":pin}))
            .unwrap();
    let facts = json!({"resolved":{"agent_ref":agent, "target":observed, "resolution":{"kind":"exact","pin":pin}}, "supports_remote_cancel":false});
    let mut caps: InferenceCapabilities = from_value(facts.clone()).unwrap();
    caps.validate_for(&request).unwrap();
    assert_eq!(to_value(&caps).unwrap(), facts); // missing usage is not false
    let mut different = caps.clone();
    different.resolved.target.inference_executor = "device:02".into();
    assert!(different.validate_for(&request).is_err());
    different.resolved.target = caps.resolved.target.clone();
    if let InferenceResolution::Exact { pin } = &mut different.resolved.resolution {
        pin.issuer = "other".into();
    }
    assert!(different.validate_for(&request).is_err());
    for resolution in [
        InferenceResolution::AliasOnly {},
        InferenceResolution::Unknown {},
    ] {
        caps.resolved.resolution = resolution;
        assert!(caps.validate_for(&request).is_err());
    }
    assert!(from_value::<InspectInferenceRequest>(
        json!({"agent_ref":agent, "required_revision":null})
    )
    .is_err());
    assert!(
        from_value::<InspectInferenceRequest>(json!({"agent_ref":agent, "payer":"caller"}))
            .is_err()
    );
    request.expected = None;
    assert!(request.validate().is_err());
    request.required_revision = None;
    caps.validate_for(&request).unwrap();
    caps.context_tokens = Some(0);
    assert!(caps.validate_for(&request).is_err());
    caps.context_tokens = None;
    caps.resolved.target.model = "é".repeat(129);
    assert!(caps.validate_for(&request).is_err());
}
