#![cfg(feature = "wire")]

use aw_control::{
    job_contracts::{
        Encoding, JobInput, JobLimits, JobMethod, JobOutput, JobParams, JobView, ListScope, Offset,
    },
    Call, Method, OperationKey,
};
use serde_json::json;

#[test]
fn native_jobs_and_portable_control_use_their_own_selectors() {
    let limits = JobLimits {
        list_items: 10,
        tail_bytes: 12,
        get_wait_ms: 2000,
        read_bytes: 4096,
        read_wait_ms: 1000,
    };
    let agent = "/d:local/i:alice/p:proj/a:helper";
    let cases = [
        JobParams::List {
            reference: Some("."),
            scope: Some(ListScope::Turns),
            cursor: Some("owner-page"),
            limit: Some(10),
        },
        JobParams::Get {
            reference: "j:shell",
            rev: Some(3),
            after: None,
            wait_ms: 2000,
            tail: Some(0),
        },
        JobParams::Read {
            reference: "j:shell/n:1",
            view: Some(JobView::Stderr),
            filter: None,
            cursor: None,
            offset: Some(Offset::Absolute(u64::MAX)),
            limit: Some(4096),
            encoding: Encoding::Base64,
            wait_ms: 0,
        },
        JobParams::Send {
            reference: agent,
            rev: None,
            input: JobInput::Text("hi\n"),
        },
        JobParams::Ack {
            reference: "j:shell",
            view: None,
            offset: None,
        },
        JobParams::Cancel {
            reference: "a:helper",
            rev: Some(5),
        },
    ];
    let key = OperationKey::new("caller-intent").unwrap();
    for (args, name) in cases.into_iter().zip([
        "jobs.list",
        "jobs.get",
        "jobs.read",
        "jobs.send",
        "jobs.ack",
        "jobs.cancel",
    ]) {
        let method = args.method();
        assert_eq!(method.as_str(), name);
        assert_eq!(serde_json::to_value(method).unwrap(), name);
        let mutation = matches!(method, JobMethod::Send | JobMethod::Ack | JobMethod::Cancel);
        assert_eq!(method.validate_key(Some(&key)).is_ok(), mutation);
        assert_eq!(method.validate_key(None).is_ok(), !mutation);
        let schema = method.params_schema(limits).unwrap();
        assert_eq!(schema["additionalProperties"], false);
        let encoded = serde_json::to_value(args).unwrap();
        let parsed = method.parse(&encoded, limits).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), encoded);
        assert!(method
            .parse(&json!({"ref":".","actor":"trusted"}), limits)
            .is_err());
    }
    assert_eq!(
        JobMethod::Read.params_schema(limits).unwrap()["properties"]["limit"]["maximum"],
        4096
    );
    assert!(matches!(
        JobMethod::List.parse(&json!({}), limits).unwrap(),
        JobParams::List {
            reference: None,
            scope: None,
            ..
        }
    ));
    // Portable Jobs methods require canonical references.
    let params = serde_json::value::to_raw_value(&json!({"ref":"j:shell"})).unwrap();
    for method in [Method::JobsList, Method::JobsGet, Method::JobsCancel] {
        assert!(Call::decode_params(method, &params).is_err());
    }
}

#[test]
fn destructive_ack_and_process_input_are_unambiguous() {
    let parse =
        |method: JobMethod, value: serde_json::Value| method.parse(&value, JobLimits::MAX).is_ok();
    let reference = "j:p/n:1";
    assert!(matches!(
        JobMethod::Ack.parse(&json!({"ref":reference,"offset":0}), JobLimits::MAX),
        Ok(JobParams::Ack {
            offset: Some(0),
            ..
        })
    ));
    assert!(matches!(
        JobMethod::Ack.parse(&json!({"ref":reference}), JobLimits::MAX),
        Ok(JobParams::Ack { offset: None, .. })
    ));
    for bad in [
        json!({}),
        json!({"ref":reference,"offset":null}),
        json!({"ref":reference,"offset":-1}),
        json!({"ref":reference,"view":"tool_outputs"}),
        json!({"ref":reference,"cursor":"history-page"}),
    ] {
        assert!(!parse(JobMethod::Ack, bad));
    }
    let schema = JobMethod::Send.params_schema(JobLimits::MAX).unwrap();
    assert!(schema["properties"].get("mode").is_none());
    for mode in [
        json!(null),
        json!("auto"),
        json!("queue"),
        json!("steer"),
        json!("interrupt"),
        json!("pending"),
    ] {
        assert!(!parse(
            JobMethod::Send,
            json!({"input":{"text":"hi"}, "mode":mode})
        ));
    }
    for target in [
        reference,
        "t:1",
        "/d:d/i:i/p:p/a:a/t:1",
        "/d:d/i:i/p:p/a:a/t:1/j:p/n:1",
    ] {
        assert!(!parse(
            JobMethod::Send,
            json!({"input":{"text":"hi"}, "ref":target})
        ));
    }
    assert!(parse(JobMethod::Send, json!({"input":{"text":"hi"}})));
    assert!(!parse(JobMethod::Send, json!({"input":{"eof":true}})));
    assert!(parse(
        JobMethod::Send,
        json!({"ref":"/d:d/i:i/p:p/a:a/t:1/j:p","input":{"eof":true}})
    ));
    let reference = "j:p";
    for bad in [
        json!({"eof":false}),
        json!({"eof":true,"text":""}),
        json!({"text":"é".repeat(32769)}),
        json!({"text":"ok","site":"local"}),
    ] {
        assert!(!parse(
            JobMethod::Send,
            json!({"ref":reference,"input":bad})
        ));
    }
    assert!(!parse(
        JobMethod::Send,
        json!({"mode":{"queue":null},"input":{"text":"abc"}})
    ));
    assert!(parse(
        JobMethod::Send,
        json!({"ref":reference,"input":{"eof":true}})
    ));
    assert!(parse(
        JobMethod::Send,
        json!({"ref":reference,"input":{"text":"é".repeat(32768)}})
    ));
    assert!(!parse(JobMethod::Cancel, json!({"ref":reference,"rev":0})));
    assert!(!parse(
        JobMethod::Cancel,
        json!({"ref":reference,"operation_key":"forged"})
    ));
}

#[test]
fn history_continuations_stream_offsets_and_budgets_remain_separate() {
    let limits = JobLimits {
        list_items: 2,
        read_wait_ms: 0,
        read_bytes: 10,
        ..JobLimits::MAX
    };
    let history = json!({"ref":"a:helper","cursor":"owner-page","filter":{"tool_calls":true,"tools":["read"],"exclude":true}});
    assert!(matches!(
        JobMethod::Read.parse(&history, limits),
        Ok(JobParams::Read {
            cursor: Some("owner-page"),
            filter: Some(_),
            offset: None,
            ..
        })
    ));
    for invalid in [
        json!({"view":"messages","filter":"none"}),
        json!({"limit":11}),
        json!({"cursor":"x".repeat(513)}),
        json!({"wait_ms":1}),
        json!({"offset":1.5}),
        json!({"filter":{"messages":true,"tools":[]}}),
        json!({"filter":{"tool_calls":true,"tools":["r","r"]}}),
    ] {
        assert!(JobMethod::Read.parse(&invalid, limits).is_err());
    }
    assert!(JobMethod::List.parse(&json!({"limit":3}), limits).is_err());
    let error =
        json!({"content":"committed; inspect original owner", "is_error":true,"truncated":false});
    let payload = serde_json::to_vec(&error).unwrap();
    let result = JobOutput::decode(&payload, JobMethod::Send, 512).unwrap();
    assert!(result.is_error);
    assert_eq!(serde_json::to_value(result).unwrap(), error);
    assert!(JobOutput::decode(&payload, JobMethod::Send, 2).is_err());
    let escaped = serde_json::to_vec(
        &json!({"content":"\0".repeat(128*1024),"is_error":false,"truncated":false}),
    )
    .unwrap();
    assert!(JobOutput::decode(&escaped, JobMethod::Read, 256 * 1024).is_err());
    assert!(JobOutput::decode(
        br#"{"content":"","is_error":false,"truncated":false,"owner":"ignored?"}"#,
        JobMethod::List,
        512
    )
    .is_err());
}

#[test]
fn portable_domain_requests_preserve_original_targets_and_wide_counters() {
    use aw_control::job_contracts::payload::{
        AckNodeRequest, ListChildrenRequest, ReadNodeRequest, ReadStreamRequest, SendJobRequest,
    };
    use serde_json::from_value;
    let agent = "/d:d/i:i/p:p/a:a";
    let turn = format!("{agent}/t:1");
    let node = format!("{turn}/j:work/n:2");
    let n = "18446744073709551615";
    let list: ListChildrenRequest = from_value(json!({"ref":turn,"limit":5})).unwrap();
    assert!(
        matches!(list.params().unwrap(),JobParams::List{reference:Some(r),limit:Some(5), ..} if r==turn)
    );
    let read: ReadNodeRequest =
        from_value(json!({"ref":node,"offset":n,"view":"stdout","limit":42})).unwrap();
    assert!(
        matches!(read.params().unwrap(),JobParams::Read{reference:r,offset:Some(Offset::Absolute(u64::MAX)),..} if r==node)
    );
    let root = json!({"ref":format!("{turn}/j:work"),"offset":n,"view":"stdout","limit":42});
    assert!(from_value::<ReadNodeRequest>(root.clone())
        .unwrap()
        .params()
        .is_err());
    assert!(from_value::<ReadStreamRequest>(root)
        .unwrap()
        .params()
        .is_ok());
    let ack: AckNodeRequest =
        from_value(json!({"ref":node,"boundary":{"mode":"through","through":n,"stream":"stdout"}}))
            .unwrap();
    assert!(
        matches!(ack.params().unwrap(),JobParams::Ack{reference:r,offset:Some(u64::MAX),..} if r==node)
    );
    assert!(from_value::<ReadStreamRequest>(
        json!({"ref":node,"offset":u64::MAX,"view":"stdout","limit":42})
    )
    .is_err());
    let queue: SendJobRequest =
        from_value(json!({"mode":"queue","ref":agent,"text":"next","rev":n})).unwrap();
    let stdin: SendJobRequest =
        from_value(json!({"mode":"process","ref":node,"input":{"kind":"eof"}})).unwrap();
    assert!(
        matches!(queue.params().unwrap(), JobParams::Send{reference:r,rev:Some(u64::MAX),input:JobInput::Text("next")} if r==agent)
    );
    assert!(
        matches!(stdin.params().unwrap(), JobParams::Send{reference:r,input:JobInput::Eof,..} if r==node)
    );
}

#[test]
fn portable_send_recovers_only_its_original_input_result() {
    use aw_control::{decode_request, decode_response, OperationLookup};
    let agent = "/d:local/i:alice/p:repo/a:root";
    let target = format!("{agent}/t:1/j:shell");
    let request = decode_request(&serde_json::to_vec(&json!({"v":2,"id":"1","method":"jobs.send",
        "operation_key":"write","params":{"mode":"process","ref":target,"rev":"2","input":{"kind":"text","text":"hi"}}})).unwrap()).unwrap();
    let check = |value: &serde_json::Value| {
        let frame = json!({"v":2,"id":"1","result":{"method":"jobs.send","value":value}});
        decode_response(&serde_json::to_vec(&frame).unwrap()).and_then(|r| r.validate_for(&request))
    };
    let mut receipt = json!({"operation_ref":{"origin_agent_ref":agent,"operation_key":"write"},"disposition":"unknown"});
    assert!(check(&receipt).is_ok());
    receipt["disposition"] = "applied".into();
    assert!(check(&receipt).is_err());
    receipt["value"] = json!({"kind":"process_input","operation_key":"write","target":target,"input":"text","revision":"3"});
    assert!(check(&receipt).is_ok());
    receipt["value"]["input"] = "eof".into();
    assert!(check(&receipt).is_err());
    let lookup: OperationLookup = serde_json::from_value(json!({"operation_key":"other",
        "operation":{"method":"jobs.send","value":receipt}}))
    .unwrap();
    assert!(lookup.validate().is_err());
}

#[test]
fn finite_ack_correlates_the_original_node_boundary_and_read_profile() {
    use aw_control::{decode_request, decode_response};
    let agent = "/d:d/i:i/p:p/a:a";
    let node = format!("{agent}/t:1/j:build/n:1");
    let boundary = json!({"mode":"through","stream":"stderr","through":"1"});
    let frame = json!({"v":2,"id":"ack","method":"jobs.ack","operation_key":"done","params":{"ref":node,"boundary":boundary}});
    let request = decode_request(&serde_json::to_vec(&frame).unwrap()).unwrap();
    let check = |receipt| {
        let frame = json!({"v":2,"id":"ack","result":{"method":"jobs.ack","value":receipt}});
        decode_response(&serde_json::to_vec(&frame).unwrap()).and_then(|r| r.validate_for(&request))
    };
    let mut receipt = json!({"operation_ref":{"origin_agent_ref":agent,"operation_key":"done"},
        "disposition":"applied","value":{"operation_key":"done","target":node,"boundary":boundary,"changed":true,"released":false}});
    assert!(check(receipt.clone()).is_ok());
    receipt["value"]["boundary"] = json!({"mode":"finish"});
    assert!(check(receipt.clone()).is_err());
    receipt["disposition"] = "unknown".into();
    receipt.as_object_mut().unwrap().remove("value");
    assert!(check(receipt).is_ok());

    let read = format!(
        r#"{{"v":2,"id":"page","method":"jobs.read","params":{{"ref":"{node}","view":"stdout","offset":"0","limit":1,"for_ack":true}}}}"#
    );
    let delivered = decode_request(read.as_bytes()).unwrap();
    assert!(delivered.call.is_mutating());
    for invalid in [
        read.replace(r#""limit":1"#, r#""limit":1,"limit":2"#),
        read.replace(r#""for_ack":true"#, r#""for_ack":true,"for_ack":true"#),
        read.replace(r#""for_ack":true"#, r#""caller":"other","for_ack":true"#),
        read.replace(r#""for_ack":true"#, r#""for_ack":null"#),
        read.replace(r#""for_ack":true"#, r#""encoding":null"#),
        read.replace(r#""for_ack":true"#, r#""encoding":"unknown""#),
        read.replace(
            r#""for_ack":true"#,
            r#""encoding":"base64","encoding":"base64""#,
        ),
    ] {
        assert!(decode_request(invalid.as_bytes()).is_err());
    }
}

#[test]
fn status_selectors_belong_to_their_resource_owner() {
    let source = "j:src_00112233445566778899aabbccddeeff";
    let canonical = format!("/d:0/i:0/p:0/a:0/t:1/{source}");
    let parse = |args: serde_json::Value| JobMethod::Get.parse(&args, JobLimits::MAX).is_ok();
    for reference in [
        ".",
        "^",
        "a:child",
        "t:3",
        "/d:0/i:0/p:0/a:0/t:1",
        source,
        canonical.as_str(),
    ] {
        assert!(parse(json!({"ref":reference})));
        assert!(parse(json!({"ref":reference,"after":"job1.v","wait_ms":1})));
        assert_eq!(
            parse(json!({"ref":reference,"rev":1,"wait_ms":1})),
            !reference.ends_with(source),
            "{reference}"
        );
        for field in [
            json!({"rev":1,"after":"job1.v"}),
            json!({"tail":0}),
            json!({"wait_ms":1}),
        ] {
            let mut bad = field;
            bad["ref"] = json!(reference);
            assert!(!parse(bad), "{reference}");
        }
    }
    for reference in [
        "j:shell",
        "j:graph/n:1",
        "t:1/j:shell",
        "/d:0/i:0/p:0/a:0/t:1/j:graph/n:1",
    ] {
        assert!(parse(json!({"ref":reference,"rev":1,"tail":0,"wait_ms":1})));
        assert!(parse(json!({"ref":reference,"wait_ms":1})));
        assert!(!parse(json!({"ref":reference,"after":"job1.v"})));
    }
    assert!(!parse(json!({"ref":format!("{source}/n:1")})));
}

#[test]
fn jobs_list_response_binds_turn_range_and_original_continuation() {
    use aw_control::{decode_request, decode_response, Capabilities};

    let turn = "/d:d/i:i/p:p/a:a/t:1";
    let frame = json!({"v":2,"id":"page","method":"jobs.list","params":{"ref":turn,"cursor":"start","limit":2}});
    let request = decode_request(&serde_json::to_vec(&frame).unwrap()).unwrap();
    assert!(!Capabilities::baseline().supports(Method::JobsList));
    assert!(matches!(request.call, Call::JobsList(_)));
    let check = |page: serde_json::Value| {
        let bytes = serde_json::to_vec(
            &json!({"v":2,"id":"page","result":{"method":"jobs.list","value":page}}),
        )
        .unwrap();
        decode_response(&bytes).and_then(|response| response.validate_for(&request))
    };
    let page = json!({"turn":turn,"after":"start","limit":2,"children":[],"next_cursor":"more"});
    assert!(check(page.clone()).is_ok());
    let job = format!("{turn}/j:batch");
    let mut complete = page.clone();
    complete["children"] = json!([job]);
    complete["next_cursor"] = json!(null);
    assert!(check(complete).is_ok());

    for (field, value) in [
        ("turn", json!("/d:d/i:i/p:p/a:a/t:2")),
        ("after", json!("another")),
        ("limit", json!(1)),
        ("next_cursor", json!("start")),
        ("children", json!([job, job])),
        ("children", json!([format!("{job}/n:1")])),
        (
            "children",
            json!([format!("{turn}/j:src_00112233445566778899aabbccddeeff")]),
        ),
        ("children", json!(["/d:d/i:i/p:p/a:a/t:2/j:batch"])),
    ] {
        let mut mismatch = page.clone();
        mismatch[field] = value;
        assert!(check(mismatch).is_err(), "{field}");
    }
    let mut missing = page;
    missing.as_object_mut().unwrap().remove("next_cursor");
    assert!(check(missing).is_err());
}

#[test]
fn turn_timeline_preserves_list_scope_and_correlates_the_owners_page() {
    use aw_control::{decode_request, decode_response};
    let agent = "/d:d/i:i/p:p/a:a";
    let turn = format!("{agent}/t:17");
    let params = json!({"scope":"turns","ref":agent,"cursor":"start","limit":2});
    let request = |args| {
        let frame = json!({"v":2,"id":"list","method":"jobs.list","params":args});
        decode_request(&serde_json::to_vec(&frame).unwrap())
    };
    let query = request(params.clone()).unwrap();
    assert!(
        matches!(&query.call, Call::JobsListTurns(q) if matches!(q.params().unwrap(),
        JobParams::List { reference: Some(r), scope: Some(ListScope::Turns), .. } if r == agent))
    );
    assert_eq!(serde_json::to_value(&query).unwrap()["params"], params);
    let Call::JobsListTurns(typed) = &query.call else {
        unreachable!()
    };
    assert_eq!(serde_json::to_value(typed).unwrap(), params);
    for args in [
        json!({"ref":agent,"limit":2}),
        json!({"ref":agent,"scope":null,"limit":2}),
        json!({"ref":agent,"scope":{"turns":null},"limit":2}),
        json!({"ref":turn,"scope":"turns","limit":2}),
        json!({"ref":agent,"scope":"turns","limit":0}),
        json!({"ref":agent,"scope":"turns","limit":65}),
    ] {
        assert!(request(args).is_err());
    }
    let result = |page| {
        decode_response(
            &serde_json::to_vec(
                &json!({"v":2,"id":"list","result":{"method":"jobs.list","value":page}}),
            )
            .unwrap(),
        )
    };
    let page = json!({"agent":agent,"turns":[turn],"after":"start","limit":2,"next_cursor":"more"});
    let response = result(page.clone()).unwrap();
    assert!(response.validate_for(&query).is_ok());
    let children = request(json!({"ref":turn,"limit":2})).unwrap();
    assert!(response.validate_for(&children).is_err());
    let old = json!({"turn":turn,"children":[],"after":null,"limit":2,"next_cursor":null});
    assert!(result(old).unwrap().validate_for(&query).is_err());
    for (field, bad) in [
        ("agent", json!("/d:d/i:i/p:p/a:sibling")),
        ("turns", json!([turn, turn])),
        ("turns", json!(["/d:d/i:i/p:p/a:sibling/t:17"])),
        ("after", json!("different")),
        ("limit", json!(1)),
        ("next_cursor", json!("start")),
    ] {
        let mut wrong = page.clone();
        wrong[field] = bad;
        assert!(
            result(wrong).and_then(|r| r.validate_for(&query)).is_err(),
            "{field}"
        );
    }
}

#[test]
fn stream_pages_bind_the_request_and_preserve_exact_utf8_byte_offsets() {
    use aw_control::{decode_request, decode_response, Capabilities};

    let target = "/d:d/i:i/p:p/a:a/t:1/j:shell";
    assert!(!Capabilities::baseline().supports(Method::JobsRead));
    let request = decode_request(
        &serde_json::to_vec(&json!({
            "v":2,"id":"stream","method":"jobs.read",
            "params":{"ref":target,"view":"stdout","offset":"1","limit":2}
        }))
        .unwrap(),
    )
    .unwrap();
    let check = |page: serde_json::Value| {
        let frame = json!({"v":2,"id":"stream","result":{"method":"jobs.read","value":page}});
        decode_response(&serde_json::to_vec(&frame).unwrap()).and_then(|r| r.validate_for(&request))
    };
    let page = json!({"target":target,"stream":"stdout","offset":"1","limit":2,"text":"é",
        "next_offset":"3","retained_bytes":"5","total_bytes":"6","truncated":true,"writer_finished":false});
    assert!(check(page.clone()).is_ok());
    for (field, value) in [
        ("target", json!(format!("{target}/n:1"))),
        ("stream", json!("stderr")),
        ("offset", json!("0")),
        ("limit", json!(3)),
        ("text", json!("界")),
        ("text", json!("")),
        ("next_offset", json!("2")),
        ("next_offset", json!(null)),
        ("retained_bytes", json!("2")),
        ("total_bytes", json!("4")),
        ("truncated", json!(false)),
    ] {
        let mut wrong = page.clone();
        wrong[field] = value;
        assert!(check(wrong).is_err(), "{field}");
    }
    let mut missing = page.clone();
    missing.as_object_mut().unwrap().remove("next_offset");
    assert!(check(missing).is_err());
    let mut end = page;
    end["retained_bytes"] = json!("3");
    end["next_offset"] = json!(null);
    assert!(check(end.clone()).is_ok());
    end.as_object_mut().unwrap().remove("next_offset");
    assert!(check(end).is_ok());
}

#[test]
fn binary_stream_pages_bind_encoding_and_count_decoded_bytes() {
    use aw_control::{decode_request, decode_response, Outcome, ResultValue};

    let node = "/d:d/i:i/p:p/a:a/t:1/j:shell/n:1";
    let frame = json!({"v":2,"id":"page","method":"jobs.read","params":{
        "ref":node,"view":"stdout","offset":"7","limit":2,"encoding":"base64","for_ack":true
    }});
    let request = decode_request(&serde_json::to_vec(&frame).unwrap()).unwrap();
    assert_eq!(serde_json::to_value(&request).unwrap(), frame);
    assert!(request.call.is_mutating());
    let mut inspection = frame;
    inspection["params"]
        .as_object_mut()
        .unwrap()
        .remove("for_ack");
    let peek = decode_request(&serde_json::to_vec(&inspection).unwrap()).unwrap();
    assert!(!peek.call.is_mutating());
    assert_eq!(serde_json::to_value(&peek).unwrap(), inspection);
    inspection["params"]
        .as_object_mut()
        .unwrap()
        .remove("encoding");
    let text_request = decode_request(&serde_json::to_vec(&inspection).unwrap()).unwrap();

    let value = json!({"target":node,"stream":"stdout","offset":"7","limit":2,"base64":"/wA=",
        "next_offset":"9","retained_bytes":"10","total_bytes":"10","truncated":false,"writer_finished":true});
    let response = |value| {
        decode_response(
            &serde_json::to_vec(&json!({
                "v":2,"id":"page","result":{"method":"jobs.read","value":value}
            }))
            .unwrap(),
        )
    };
    let good = response(value.clone()).unwrap();
    good.validate_for(&request).unwrap();
    good.validate_for(&peek).unwrap();
    assert!(good.validate_for(&text_request).is_err());
    let Outcome::Result(ResultValue::JobsRead(page)) = good.outcome else {
        panic!("expected page")
    };
    assert_eq!(page.raw_len(), 2);
    assert_eq!(serde_json::to_value(&page).unwrap(), value);
    assert_eq!(page.into_binary().unwrap().bytes, [255, 0]);

    let mut mixed = value.clone();
    mixed["text"] = json!("ok");
    assert!(response(mixed.clone()).is_err());
    mixed.as_object_mut().unwrap().remove("base64");
    assert!(response(mixed).unwrap().validate_for(&request).is_err());
    for malformed in ["/wA", "/wA==", "/wB=", "_wA=", "AAECAw=="] {
        let mut bad = value.clone();
        bad["base64"] = json!(malformed);
        assert!(
            response(bad)
                .and_then(|r| r.validate_for(&request))
                .is_err(),
            "{malformed}"
        );
    }
}

#[test]
fn graph_snapshot_constructs_only_valid_node_coordinates() {
    use aw_control::{FiniteJobKind, FiniteJobState, FiniteJobView, FiniteRef};
    let root = "/d:d/i:i/p:p/a:a/t:8/j:build";
    let mut graph = FiniteJobView {
        job_ref: FiniteRef::try_from(root.to_owned()).unwrap(),
        kind: FiniteJobKind::Graph,
        state: FiniteJobState::Running,
        settled: false,
        finished: 0,
        total: 2,
    };
    assert_eq!(graph.node(1).unwrap().as_str(), format!("{root}/n:1"));
    assert_eq!(graph.node(2).unwrap().as_str(), format!("{root}/n:2"));
    assert!(graph.node(0).is_err());
    assert!(graph.node(3).is_err());
    graph.kind = FiniteJobKind::Process;
    graph.total = 1;
    assert_eq!(graph.node(1).unwrap().as_str(), format!("{root}/n:1"));
    assert!(graph.node(2).is_err());
}
