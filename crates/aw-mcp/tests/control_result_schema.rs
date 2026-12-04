//! Exercise the control contract with this crate's existing Draft 2020-12 validator.
//! No server, dispatch, or validator dependency in aw-control.
#![cfg(feature = "server")]

use aw_control::wire::*;
use serde_json::{json, to_value, Value};

const AGENT: &str = "/d:d/i:i/p:p/a:a";
const PROJECT: &str = "/d:d/i:i/p:p";
const TURN: &str = "/d:d/i:i/p:p/a:a/t:9007199254740993";
const REV: &str = "9007199254740993";

// Exercise ResultValue's real discriminator, validation and serialization, not
// just a plausible JSON fixture or a schema title. Only result.value is described.
fn success(method: Method, fixture: Value) -> Value {
    let result: ResultValue =
        serde_json::from_value(json!({"method":method,"value":fixture})).unwrap();
    let response = Response::success(RequestId::new("transport").unwrap(), result);
    let encoded = to_value(response).unwrap();
    assert_eq!(encoded["result"]["method"], method.as_str());
    let schema = method.result_schema();
    assert_eq!(
        schema["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    let value = &encoded["result"]["value"];
    validator
        .validate(value)
        .unwrap_or_else(|e| panic!("{method}: {e}"));
    assert!(
        !validator.is_valid(&encoded["result"]),
        "{method} accepted result envelope"
    );
    value.clone()
}

fn rejects(method: Method, value: &Value) {
    let validator = jsonschema::draft202012::new(&method.result_schema()).unwrap();
    assert!(
        !validator.is_valid(value),
        "{method} accepted malformed payload"
    );
}

fn input_receipt(operation: InputOperation) -> Value {
    json!({"agent_ref":AGENT,"request_id":"r".repeat(128),"operation":operation,
           "state":"applied","resulting_revision":REV,"input_ids":["q.1"]})
}

fn definition() -> NormalizedHarness {
    let roots = [
        ComponentRole::Context,
        ComponentRole::Strategy,
        ComponentRole::Route,
        ComponentRole::Toolset,
    ]
    .map(|role| ComponentRef {
        role,
        owner: "fixture".into(),
        id: "default".into(),
        revision: "r1".into(),
        contract_version: 1,
    });
    HarnessDefinition {
        definition_schema: 2,
        name: "test".into(),
        instructions: vec![],
        context: roots[0].clone(),
        strategy: roots[1].clone(),
        route: roots[2].clone(),
        toolset: roots[3].clone(),
        limits: HarnessLimits {
            max_model_rounds: 1,
            max_tool_calls: 0,
            max_children: 0,
            max_depth: 0,
            max_output_bytes: 1,
        },
        hooks: Some(vec![]),
        settings: Default::default(),
        components: roots
            .into_iter()
            .map(|component| ComponentBinding {
                component,
                dependencies: vec![],
            })
            .collect(),
    }
    .normalize()
    .unwrap()
}

#[test]
fn every_method_selects_its_serialized_success_payload() {
    let definition = definition();
    let digest = definition.digest().unwrap();
    let permissions = AgentPermissions {
        view: true,
        ..AgentPermissions::default()
    };
    let view = json!({"agent_ref":AGENT,"title":"test","revision":REV,"lifecycle":"open","admission":"held","permissions":permissions});
    let binding = json!({"agent_ref":AGENT,"revision":"r1","digest":digest,"binding_revision":REV});
    let job = json!({"execution_ref":TURN,"observation":null});
    for method in Method::ALL {
        use Method::*;
        let value = match method {
            SystemDescribe => {
                to_value(SystemDescription::baseline(AgentRef::new(AGENT).unwrap())).unwrap()
            }
            SandboxesList => {
                json!({"project":PROJECT,"items":[{"ref":format!("{PROJECT}/s:s"),"project":PROJECT,"rev":REV,"lifecycle":"open","parent":null,"source_count":0}],"next_cursor":null})
            }
            AgentsGet | AgentsCreate | AgentsEdit | AgentsAdmission | AgentsAccessSet => {
                view.clone()
            }
            AgentsClose => {
                rejects(method, &view);
                let mut closed = view.clone();
                closed["lifecycle"] = "closed".into();
                closed
            }
            AgentsList => json!({"project_ref":PROJECT,"agents":[view],"next_after":null}),
            AgentsAccessList => {
                json!({"agent_ref":AGENT,"owner_ref":"/d:d/i:i","entries":[{"principal_ref":"/d:d/i:g","kind":"group","permissions":permissions,"grant_revision":REV}],"revision":REV,"acl_revision":REV,"permissions":permissions})
            }
            AgentsSend => {
                json!({"request_id":"r.1","state":"claimed","revision":REV,"turn_id":REV})
            }
            JobsGet => job.clone(),
            JobsCancel => json!({"request_id":"cancel","turn_id":REV,"state":"inspected"}),
            OperationsGet => json!({"operation_key":"key","operation":null}),
            ObservationsRead => {
                json!({"status":"snapshot","cursor":"one","value":{"kind":"turn","value":job}})
            }
            ObservationsWatch => {
                json!({"status":"snapshot","cursor":"two","value":{"kind":"agent","value":view}})
            }
            InputsList => {
                json!({"agent_ref":AGENT,"revision":REV,"items":[{"id":"q","intent":{"kind":"followup"}}]})
            }
            InputsRead => {
                json!({"agent_ref":AGENT,"id":"q","revision":REV,"offset":0,"total_bytes":2,"text":"é","next_offset":null})
            }
            InputsAdd => input_receipt(InputOperation::Add),
            InputsEdit => input_receipt(InputOperation::Edit),
            InputsDelete => input_receipt(InputOperation::Delete),
            InputsSend => input_receipt(InputOperation::Send),
            HarnessesPrepare => {
                json!({"request_id":"prepare","revision":"r1","digest":digest,"scope_agent_ref":AGENT})
            }
            HarnessesList => {
                json!({"scope_agent_ref":AGENT,"candidates":[{"revision":"r1","digest":digest}],"next_after":digest})
            }
            HarnessesGet => {
                json!({"revision":"r1","scope_agent_ref":AGENT,"digest":digest,"definition":definition.as_definition()})
            }
            HarnessesFork => json!({"revision":"r1","definition":definition.as_definition()}),
            HarnessesDiff => {
                json!({"before":"r1","after":"r2","diff":{"fields":["definition_schema","hooks"],"settings":["s"],"components":[{"role":"source_driver","owner":"fixture","id":"s"}]}})
            }
            HarnessesBinding => json!({"agent_ref":AGENT,"binding":null}),
            HarnessesForTurn => json!({"execution_ref":TURN,"binding":binding}),
            HarnessesActivate => json!({"request_id":"activate","binding":binding}),
        };
        let mut payload = success(method, value);
        if method == HarnessesFork {
            // Defaulted on decode, but the authoring DTO always serializes settings.
            payload["definition"]
                .as_object_mut()
                .unwrap()
                .remove("settings");
            rejects(method, &payload);
        }
        // The retained send/cancel projections wrap the original receipt with
        // its target. Creation retains publication custody, not the AgentView.
        if method.requires_operation_key() {
            let retained = match method {
                AgentsSend => json!({"agent_ref":AGENT,"receipt":payload}),
                JobsCancel => json!({"execution_ref":TURN,"receipt":payload}),
                AgentsCreate => json!({"request_id":"r","state":"applied","agent_ref":AGENT}),
                _ => payload,
            };
            success(
                OperationsGet,
                json!({"operation_key":"k","operation":{"method":method,"value":retained}}),
            );
        }
    }
}

#[test]
fn nullable_members_are_present_but_unallocated_submission_ids_are_omitted() {
    for (method, mut value, member) in [
        (
            Method::OperationsGet,
            json!({"operation_key":"key","operation":null}),
            "operation",
        ),
        (
            Method::JobsGet,
            json!({"execution_ref":TURN,"observation":null}),
            "observation",
        ),
        (
            Method::HarnessesForTurn,
            json!({"execution_ref":TURN,"binding":null}),
            "binding",
        ),
        (
            Method::HarnessesBinding,
            json!({"agent_ref":AGENT,"binding":null}),
            "binding",
        ),
        (
            Method::AgentsList,
            json!({"project_ref":PROJECT,"agents":[],"next_after":null}),
            "next_after",
        ),
        (
            Method::HarnessesList,
            json!({"scope_agent_ref":AGENT,"candidates":[],"next_after":null}),
            "next_after",
        ),
    ] {
        assert_eq!(
            success(method, value.clone()).get(member),
            Some(&Value::Null)
        );
        value.as_object_mut().unwrap().remove(member);
        rejects(method, &value);
    }
    let mut pending = success(
        Method::AgentsSend,
        json!({"request_id":"r","state":"pending","revision":REV}),
    );
    assert!(pending.get("turn_id").is_none());
    for invalid in [Value::Null, json!(1), json!("0"), json!("01")] {
        pending["turn_id"] = invalid;
        rejects(Method::AgentsSend, &pending);
    }
}

#[test]
fn applied_write_and_original_read_receipts_are_not_interchangeable() {
    let mut receipt = input_receipt(InputOperation::Edit);
    receipt["state"] = "unknown".into();
    receipt["resulting_revision"] = Value::Null;
    let lookup =
        |method, value| json!({"operation_key":"key","operation":{"method":method,"value":value}});
    success(
        Method::OperationsGet,
        lookup(Method::InputsEdit, receipt.clone()),
    );
    rejects(Method::InputsEdit, &receipt);
    let mut pending = input_receipt(InputOperation::Edit);
    pending["resulting_revision"] = Value::Null;
    rejects(Method::InputsEdit, &pending);
    receipt
        .as_object_mut()
        .unwrap()
        .remove("resulting_revision");
    rejects(Method::OperationsGet, &lookup(Method::InputsEdit, receipt));
    let mut edit = input_receipt(InputOperation::Edit);
    rejects(Method::InputsAdd, &edit);
    edit["input_ids"] = json!(["a", "b"]);
    rejects(Method::InputsEdit, &edit);
    let creation = json!({"state":"prepared","agent_ref":null,"request_id":"original"});
    success(
        Method::OperationsGet,
        lookup(Method::AgentsCreate, creation.clone()),
    );
    rejects(Method::AgentsCreate, &creation); // direct creation returns an AgentView
    rejects(Method::OperationsGet, &lookup(Method::AgentsGet, creation)); // not a retained write
}

#[test]
fn observation_variants_and_portable_bounds_match_the_wire() {
    use Method::*;
    success(
        ObservationsWatch,
        json!({"status":"unchanged","cursor":"same"}),
    );
    success(ObservationsWatch, json!({"status":"stale"}));
    rejects(
        ObservationsWatch,
        &json!({"status":"stale","cursor":"same"}),
    );
    rejects(
        ObservationsWatch,
        &json!({"status":"unchanged","cursor":"a".repeat(MAX_OBSERVATION_CURSOR_BYTES + 1)}),
    );
    let mut job = json!({"execution_ref":TURN,"observation":{"status":"interrupted","attachment":"conflict","provider_dispatch_unknown":true,"result":null}});
    success(JobsGet, job.clone());
    job["observation"].as_object_mut().unwrap().remove("result");
    rejects(JobsGet, &job);
    job["observation"]["result"] = json!({"answer":"a".repeat(MAX_ANSWER_BYTES),"answer_truncated":true,"needs_reconciliation":true});
    success(JobsGet, job.clone());
    job["observation"]["result"]["answer"] = "a".repeat(MAX_ANSWER_BYTES + 1).into();
    rejects(JobsGet, &job);

    let mut receipt = input_receipt(InputOperation::Add);
    receipt["request_id"] = "r".repeat(129).into();
    rejects(InputsAdd, &receipt);
    let row = json!({"revision":"r1","digest":"a".repeat(64)});
    rejects(
        HarnessesList,
        &json!({"scope_agent_ref":AGENT,"candidates":vec![row; usize::from(MAX_HARNESS_LIST) + 1],"next_after":null}),
    );
    rejects(
        HarnessesList,
        &json!({"scope_agent_ref":AGENT,"candidates":[],"next_after":"not-a-digest"}),
    );
}

#[test]
fn input_chunk_byte_progress_and_request_identity_still_need_typed_validation() {
    let method = Method::InputsRead;
    let mut chunk = success(
        method,
        json!({"agent_ref":AGENT,"id":"a","revision":REV,"offset":0,"total_bytes":3,"text":"é","next_offset":2}),
    );
    let schema = jsonschema::draft202012::new(&method.result_schema()).unwrap();
    let request = Request::new(
        RequestId::new("transport").unwrap(),
        Call::InputsRead(ReadInputRequest {
            agent_ref: AgentRef::new(AGENT).unwrap(),
            id: InputId::new("different").unwrap(),
            expected_revision: DecimalU64::new(9_007_199_254_740_993),
            offset: 0,
            limit: MIN_INPUT_READ_BYTES,
        }),
        None,
    )
    .unwrap();
    let value = |chunk| ResultValue::InputsRead(serde_json::from_value(chunk).unwrap());
    assert!(Response::success(request.id.clone(), value(chunk.clone()))
        .validate_for(&request)
        .is_err());
    chunk["next_offset"] = 1.into(); // after one character, not after its UTF-8 bytes
    assert!(schema.is_valid(&chunk));
    assert!(value(chunk.clone()).validate().is_err());
    chunk["next_offset"] = MAX_TEXT_BYTES.into();
    rejects(method, &chunk);
    chunk["next_offset"] = Value::Null;
    chunk["text"] = "x".repeat(MAX_INPUT_READ_BYTES as usize + 1).into();
    rejects(method, &chunk);
}
