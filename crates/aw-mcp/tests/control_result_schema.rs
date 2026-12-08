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
        tools: None,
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
fn harness_prepare_accepts_one_constructor_shape_and_one_method() {
    let method = Method::HarnessesPrepare;
    let validator = jsonschema::draft202012::new(&method.params_schema()).unwrap();
    let mut full = json!({"definition": definition().into_definition()});
    full["definition"]["tools"] = json!(["read"]);
    let derived =
        json!({"from":"r1","changes":{"tools":null,"append_instruction":"Cite the source."}});
    assert!(!validator.is_valid(&json!({"from":"r1","changes":{"tools":["read","read"]}})));
    assert!(!validator.is_valid(&json!({"from":"r1","changes":{}})));
    let skill = json!({"from":"r1","changes":{"append_skill":"citations-v1"}});
    for invalid in [json!(null), json!(".hidden"), json!("skill=/local/file")] {
        let params = json!({"from":"r1","changes":{"append_skill":invalid}});
        assert!(!validator.is_valid(&params));
    }
    for params in [&full, &derived, &skill] {
        assert!(validator.is_valid(params));
        let raw = serde_json::value::to_raw_value(params).unwrap();
        let call = Call::decode_params(method, &raw).unwrap();
        let request = Request::new(
            RequestId::new("try").unwrap(),
            call,
            Some(OperationKey::new("try").unwrap()),
        )
        .unwrap();
        assert_eq!(to_value(&request).unwrap()["params"], *params);
        assert_eq!(request.method(), method);
    }
    for params in [
        json!({"definition":full["definition"],"from":"r1"}),
        json!({"changes":derived["changes"]}),
        json!({"definition":full["definition"],"from":"r1","changes":derived["changes"]}),
    ] {
        assert!(!validator.is_valid(&params));
        assert!(
            Call::decode_params(method, &serde_json::value::to_raw_value(&params).unwrap())
                .is_err()
        );
    }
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
    let watch_ref = format!("{TURN}/j:src_{}", "a".repeat(32));
    let changed =
        aw_control::events::EventSubject::from_resource_ref(&watch_ref, "changed").unwrap();
    for method in Method::ALL {
        use Method::*;
        let value = match method {
            SystemDescribe => {
                let mut description = SystemDescription::baseline(AgentRef::new(AGENT).unwrap());
                description
                    .capabilities
                    .methods
                    .push(Alarm.as_str().to_owned());
                to_value(description).unwrap()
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
            JobsList => {
                json!({"turn":TURN,"after":"prior","limit":2,"children":[format!("{TURN}/j:batch")],"next_cursor":"more"})
            }
            JobsGet => {
                json!({"status":"snapshot","version":"one","value":{"kind":"turn","job":job,"activity":null,"admitted_harness":{"status":"unbound"}}})
            }
            JobsRead => json!({
                "target":format!("{TURN}/j:batch/n:1"), "stream":"result",
                "offset":"0", "limit":2, "text":"é", "next_offset":"2",
                "retained_bytes":"5", "total_bytes":"5", "truncated":false,
                "writer_finished":true
            }),
            JobsAck => json!({"operation_ref":{"origin_agent_ref":AGENT,"operation_key":"key"},
                "disposition":"applied","value":{"operation_key":"key","target":format!("{TURN}/j:batch/n:1"),
                "boundary":{"mode":"through","stream":"stdout","through":"2"},"changed":true,"released":false}}),
            JobsSend => json!({"operation_ref":{"origin_agent_ref":AGENT,"operation_key":"key"},
                "disposition":"applied","value":{"kind":"process_input","operation_key":"key",
                "target":format!("{TURN}/j:sh"),"input":"text","revision":REV}}),
            JobsCancel => json!({"request_id":"cancel","ref":TURN,"state":"inspected"}),
            OperationsGet => json!({"operation_key":"key","operation":null}),
            Alarm | FsWatch => {
                if method == FsWatch {
                    let mut watch = json!({
                        "turn":TURN, "ref":watch_ref,
                        "condition":{"kind":"changes","path":"src","on":["create"]},
                        "stream":{"subject":changed,"after":"ec1_start"}
                    });
                    success(FsWatch, watch.clone());
                    watch.as_object_mut().unwrap().remove("stream");
                    rejects(FsWatch, &watch);
                }
                let registration = json!({
                    "turn": TURN, "ref":watch_ref,
                    "condition": if method == Alarm {json!({"kind":"alarm","at":"10"})}
                        else {json!({"kind":"file","path":"out","until":"present"})}
                });
                rejects(if method == Alarm { FsWatch } else { Alarm }, &registration);
                registration
            }
            EventsRead => json!({"status":"page","next":"ec1_original","events":[{
                "id":"event-1","subject":changed,"event_rev":"1",
                "data":{"kind":"create","path":"parser.rs"}
            }]}),
            EventsSubscribe => {
                json!({"operation_ref":{"origin_agent_ref":AGENT,"operation_key":"key"},
                "disposition":"applied","value":{"subscription":{"recipient_ref":AGENT,"subject":"d:d.i:i.p:p.a:a.e:#ready","enabled":true},"changed":true,"generation":"1"}})
            }
            EventsPublish => {
                json!({"operation_ref":{"origin_agent_ref":AGENT,"operation_key":"key"},
                "disposition":"applied","value":{"subject":"d:d.i:i.p:p.a:a.e:#ready","event_rev":"1","outcome":"published"}})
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
            HarnessesDiff => {
                json!({"before":"r1","after":"r2","diff":{"fields":["definition_schema","hooks"],"settings":["s"],"components":[{"role":"source_driver","owner":"fixture","id":"s"}]}})
            }
            HarnessesActivate => json!({"request_id":"activate","binding":binding}),
        };
        let payload = success(method, value);
        if method == JobsRead {
            let mut binary = payload.clone();
            binary.as_object_mut().unwrap().remove("text");
            binary["base64"] = json!("/wA=");
            assert_eq!(success(method, binary.clone()), binary);
            binary["text"] = json!("é");
            rejects(method, &binary);
        }
        // The retained send/cancel projections wrap the original receipt with
        // its target. Creation retains publication custody, not the AgentView.
        if method.requires_operation_key() {
            if matches!(method, JobsSend | JobsAck) {
                let mut unconfirmed = payload.clone();
                unconfirmed["disposition"] = "unknown".into();
                rejects(method, &unconfirmed);
                rejects(
                    OperationsGet,
                    &json!({"operation_key":"key","operation":{"method":method,"value":unconfirmed}}),
                );
                unconfirmed.as_object_mut().unwrap().remove("value");
                success(method, unconfirmed.clone());
                success(
                    OperationsGet,
                    json!({"operation_key":"key","operation":{"method":method,"value":unconfirmed}}),
                );
            }
            let retained = match method {
                EventsPublish | EventsSubscribe => payload["value"].clone(),
                AgentsSend => json!({"agent_ref":AGENT,"receipt":payload}),
                AgentsCreate => json!({"request_id":"r","state":"applied","agent_ref":AGENT}),
                _ => payload,
            };
            success(
                OperationsGet,
                json!({"operation_key":"key","operation":{"method":method,"value":retained}}),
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
fn jobs_list_schema_bounds_the_page_and_requires_nullable_cursors() {
    use Method::JobsList;
    let history = success(
        JobsList,
        json!({"agent":AGENT,"after":null,"limit":1,"turns":[TURN],"next_cursor":"more"}),
    );
    let mut wrong_kind = history;
    wrong_kind["turns"] = json!([format!("{TURN}/j:build")]);
    rejects(JobsList, &wrong_kind);

    let empty = success(
        JobsList,
        json!({"turn":TURN,"after":null,"limit":1,"children":[],"next_cursor":null}),
    );
    for cursor in ["after", "next_cursor"] {
        let mut page = empty.clone();
        page.as_object_mut().unwrap().remove(cursor);
        rejects(JobsList, &page);
        for invalid in ["".to_owned(), "x".repeat(513), "é".to_owned()] {
            page[cursor] = invalid.into();
            rejects(JobsList, &page);
        }
    }
    let mut page = empty;
    page["limit"] = 64.into();
    page["after"] = "a".repeat(512).into();
    page["next_cursor"] = "b".repeat(512).into();
    let children: Vec<_> = (0..64).map(|n| format!("{TURN}/j:job{n}")).collect();
    page["children"] = json!(children);
    success(JobsList, page.clone());
    for limit in [0, 65] {
        page["limit"] = limit.into();
        rejects(JobsList, &page);
    }
    page["limit"] = 64.into();
    page["children"]
        .as_array_mut()
        .unwrap()
        .push(format!("{TURN}/j:extra").into());
    rejects(JobsList, &page);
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
    success(JobsGet, json!({"status":"unchanged","version":"same"}));
    success(JobsGet, json!({"status":"stale"}));
    rejects(JobsGet, &json!({"status":"stale","version":"same"}));
    rejects(
        JobsGet,
        &json!({"status":"unchanged","version":"a".repeat(MAX_JOB_VERSION_BYTES + 1)}),
    );
    let snapshot = |job: &Value| {
        json!({"status":"snapshot","version":"one","value":{
            "kind":"turn","job":job,"activity":{"state":"settled","outcome":"incomplete"},"admitted_harness":{"status":"unbound"}
        }})
    };
    let mut job = json!({"execution_ref":TURN,"observation":{"status":"interrupted","attachment":"conflict","provider_dispatch_unknown":true,"result":null}});
    success(JobsGet, snapshot(&job));
    job["observation"].as_object_mut().unwrap().remove("result");
    rejects(JobsGet, &snapshot(&job));
    job["observation"]["result"] = json!({"answer":"a".repeat(MAX_ANSWER_BYTES),"answer_truncated":true,"needs_reconciliation":true});
    success(JobsGet, snapshot(&job));
    job["observation"]["result"]["answer"] = "a".repeat(MAX_ANSWER_BYTES + 1).into();
    rejects(JobsGet, &snapshot(&job));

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
