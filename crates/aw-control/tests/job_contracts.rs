#![cfg(feature = "wire")]

use aw_control::{
    job_contracts::{
        Encoding, JobInput, JobLimits, JobMethod, JobOutput, JobParams, JobView, ListScope, Offset,
        SendMode,
    },
    Call, Method, OperationKey,
};
use serde_json::json;

#[test]
fn six_jobs_use_original_arguments_without_expanding_control_discovery() {
    let limits = JobLimits {
        list_items: 10,
        tail_bytes: 12,
        get_wait_ms: 2000,
        read_bytes: 4096,
        read_wait_ms: 1000,
    };
    let turn = "/d:local/i:alice/p:proj/a:helper/t:7";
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
            reference: turn,
            rev: None,
            mode: SendMode::Steer,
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
    // No new v2 methods, and original v2 get/cancel do not accept JobsTool selectors.
    assert_eq!(
        Method::ALL
            .iter()
            .filter(|m| m.as_str().starts_with("jobs."))
            .count(),
        2
    );
    let params = serde_json::value::to_raw_value(&json!({"ref":"j:shell"})).unwrap();
    for method in [Method::JobsGet, Method::JobsCancel] {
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
        AckNodeRequest, ListChildrenRequest, ReadNodeRequest, SendJobRequest,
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
    let ack: AckNodeRequest =
        from_value(json!({"ref":node,"boundary":{"mode":"through","through":n,"stream":"stdout"}}))
            .unwrap();
    assert!(
        matches!(ack.params().unwrap(),JobParams::Ack{reference:r,offset:Some(u64::MAX),..} if r==node)
    );
    assert!(from_value::<ReadNodeRequest>(
        json!({"ref":node,"offset":u64::MAX,"view":"stdout","limit":42})
    )
    .is_err());
    let queue: SendJobRequest =
        from_value(json!({"mode":"queue","ref":agent,"text":"next","rev":n})).unwrap();
    let stdin: SendJobRequest =
        from_value(json!({"mode":"process","ref":node,"input":{"kind":"eof"}})).unwrap();
    assert!(
        matches!(queue.params().unwrap(), JobParams::Send{reference:r,mode:SendMode::Queue,rev:Some(u64::MAX),input:JobInput::Text("next")} if r==agent)
    );
    assert!(
        matches!(stdin.params().unwrap(), JobParams::Send{reference:r,mode:SendMode::Auto,input:JobInput::Eof,..} if r==node)
    );
}
