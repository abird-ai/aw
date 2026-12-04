#![cfg(feature = "wire")]
use aw_control::{experiments::*, Method};
use serde_json::{from_value, json};

#[test]
fn compare_page_and_authority_fields_are_not_optional_fallbacks() {
    let origin = "/d:d/i:i/p:p/a:origin";
    let other = "/d:d/i:i/p:p/a:other";
    let spec = json!({
        "baseline": {"agent_ref":origin,"revision":"r1","digest":"a".repeat(64),"binding_revision":"1"},
        "candidate":"r2", "cases":{"digest":"b".repeat(64),"partition":"held_out"},
        "evaluator":{"role":"evaluator","owner":"independent","id":"score","revision":"one","contract_version":1},
        "initial_evidence":"0".repeat(64), "model":{"account_id":"local","inference_executor":"here","model":"m"},
        "case_count":2,"repetitions":3,"parallelism":1,"budget":{
            "max_model_rounds":12,"max_tool_calls":0,"max_children":8,"max_depth":1,"max_output_bytes":256}
    });
    let original: ExperimentSpec = from_value(spec.clone()).unwrap();
    assert_eq!(original.requested_per_arm(), 6);
    let run = ExperimentRef {
        origin: origin.parse().unwrap(),
        key: "key-b".parse().unwrap(),
    };
    let start = ExperimentStart {
        experiment_ref: run.clone(),
        spec_digest: original.digest().unwrap(),
    };
    start.validate_for(&run, &original).unwrap();
    let mut changed = original.clone();
    changed.repetitions = 2;
    assert!(start.validate_for(&run, &changed).is_err());
    changed.evaluator.role = aw_control::ComponentRole::View;
    assert!(changed.validate().is_err());
    let mut injected = spec;
    injected["payer"] = json!("use-other-account");
    assert!(from_value::<ExperimentSpec>(injected).is_err());
    let mut page = ExperimentPage {
        starts: vec![start],
        next_after: Some(run.key.clone()),
    };
    let req = ListExperimentsRequest {
        origin: run.origin.clone(),
        after: Some("key-a".parse().unwrap()),
        limit: 1,
    };
    page.validate_for(&req).unwrap();
    page.starts[0].experiment_ref.origin = other.parse().unwrap();
    assert!(page.validate_for(&req).is_err());
    // Known standalone contracts, NOT installed methods or model grants.
    for name in [
        "experiments.compare",
        "experiments.list",
        "experiments.get",
        "experiments.report",
        "experiments.cancel",
    ] {
        assert!(Method::ALL.iter().all(|m| m.as_str() != name));
    }
}

#[cfg(feature = "schema")]
#[test]
fn schema_compiles_for_the_same_contributor_and_owner_values() {
    let spec = schemars::schema_for!(ExperimentSpec).to_value();
    assert_eq!(spec["additionalProperties"], false);
    assert_eq!(spec["properties"]["case_count"]["maximum"], 1024);
    let page = schemars::schema_for!(ExperimentPage).to_value();
    assert_eq!(page["properties"]["starts"]["maxItems"], 64);
    for schema in [
        schemars::schema_for!(TrialMeasurement),
        schemars::schema_for!(ExperimentReport),
        schemars::schema_for!(ImprovementSpec),
        schemars::schema_for!(PromotionEvidence),
    ] {
        assert_eq!(schema.to_value()["additionalProperties"], false);
    }
}
