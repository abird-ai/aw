use aw_control::{
    job_contracts::{payload::*, JobLimits, JobMethod},
    AgentRef, InputSubmission, OperationKey, QueueState, TurnRef,
};
use aw_tools::{
    filesystem::job_manager::{OutputAck, OutputPage, OutputStream},
    jobs_list::{JobListItem, JobListPage},
};
use aw_tools_adapter::job_payloads::{ack_receipt, binary_stream_page, stream_page, turn_children};
use serde_json::{json, Value};

const AGENT: &str = "/d:0/i:0/p:0/a:worker";
const TURN: &str = "/d:0/i:0/p:0/a:worker/t:7";
const JOB: &str = "/d:0/i:0/p:0/a:worker/t:7/j:git";
const NODE: &str = "/d:0/i:0/p:0/a:worker/t:7/j:git/n:1";

fn check(
    method: JobMethod,
    args: &Value,
    key: Option<&OperationKey>,
    payload: &JobPayload,
) -> bool {
    let limits = JobLimits {
        list_items: 2,
        read_bytes: 32,
        ..JobLimits::MAX
    };
    let Ok(request) = method.parse(args, limits) else {
        return false;
    };
    let body = serde_json::to_vec(payload).unwrap();
    JobPayload::decode_for(&body, body.len(), &request, limits, key)
        .is_ok_and(|decoded| &decoded == payload)
}

#[test]
fn child_page_and_raw_range_bind_exact_owner_selector_and_limit() {
    let page = JobListPage {
        items: vec![JobListItem {
            reference: JOB.into(),
            after_cursor: "next-owner-cut".into(),
        }],
        next_cursor: Some("next-owner-cut".into()),
    };
    let children = turn_children(
        TurnRef::new(TURN).unwrap(),
        Some("owner-cut".into()),
        1,
        page,
    )
    .unwrap();
    let result = JobPayload::List(children.clone());
    let args = json!({"ref":TURN,"scope":"children","cursor":"owner-cut","limit":1});
    assert!(check(JobMethod::List, &args, None, &result));
    for (key, value) in [
        ("ref", json!(".")),
        ("ref", json!(AGENT)),
        ("scope", json!("tree")),
        ("cursor", json!("other-cut")),
        ("limit", json!(2)),
    ] {
        let mut wrong = args.clone();
        wrong[key] = value;
        assert!(!check(JobMethod::List, &wrong, None, &result));
    }
    let mut retired = children.clone();
    retired.children.clear();
    assert!(check(
        JobMethod::List,
        &args,
        None,
        &JobPayload::List(retired)
    ));
    let mut bad = children.clone();
    bad.next_cursor = bad.after.clone();
    assert!(!check(JobMethod::List, &args, None, &JobPayload::List(bad)));
    let mut bad = children;
    bad.children[0] = FiniteRef::try_from(JOB.replace("/t:7/", "/t:8/")).unwrap();
    assert!(!check(JobMethod::List, &args, None, &JobPayload::List(bad)));

    let read = json!({"ref":NODE,"view":"stdout","offset":9,"limit":4});
    let page = OutputPage {
        offset: 9,
        bytes: "é".as_bytes().to_vec(),
        next_offset: Some(11),
        writer_finished: false,
        truncated: true,
        source: aw_tools::filesystem::job_manager::OutputSource::Materialized,
        observed_bytes: 20,
        retained_bytes: 14,
    };
    let target = FiniteRef::try_from(NODE.to_owned()).unwrap();
    let raw = stream_page(target.clone(), OutputStream::Stdout, 4, page.clone()).unwrap();
    let result = JobPayload::Read(raw.clone().into());
    assert!(check(JobMethod::Read, &read, None, &result));
    assert!(!check(JobMethod::List, &args, None, &result));
    for (key, value) in [
        ("view", json!("stderr")),
        ("offset", json!(8)),
        ("limit", json!(5)),
        ("cursor", json!("owner-cut")),
        ("encoding", json!("base64")),
        ("ref", json!("j:git/n:1")),
    ] {
        let mut wrong = read.clone();
        wrong[key] = value;
        assert!(!check(JobMethod::Read, &wrong, None, &result));
    }
    let mut bad = raw;
    bad.next_offset = Some(10.into());
    assert!(!check(
        JobMethod::Read,
        &read,
        None,
        &JobPayload::Read(bad.into())
    ));
    let binary = OutputPage {
        bytes: vec![0xff, 0x00],
        ..page
    };
    assert!(stream_page(target.clone(), OutputStream::Stdout, 4, binary.clone()).is_err());
    let bytes = binary_stream_page(target, OutputStream::Stdout, 4, binary).unwrap();
    let payload = JobPayload::Read(bytes.into());
    let mut encoded = read.clone();
    encoded["encoding"] = json!("base64");
    assert!(check(JobMethod::Read, &encoded, None, &payload));
    assert!(!check(JobMethod::Read, &read, None, &payload));
    let req = JobMethod::Read.parse(&read, JobLimits::MAX).unwrap();
    let bytes = serde_json::to_vec(&result).unwrap();
    assert!(JobPayload::decode_for(&bytes, bytes.len() - 1, &req, JobLimits::MAX, None).is_err());
    for bad in ["j:git", ".", AGENT, TURNNODE] {
        assert!(FiniteRef::try_from(bad.to_owned()).is_err())
    }
}
const TURNNODE: &str = "/d:0/i:0/p:0/a:worker/t:7/n:1";

#[test]
fn original_input_and_ack_facts_match_method_key_input_and_exact_target() {
    let key = OperationKey::new("intent-1").unwrap();
    let send = json!({"ref":AGENT,"input":{"text":"review"}});
    let agent = JobPayload::Send(SendReceipt::AgentQueue {
        operation_key: key.clone(),
        target: AgentRef::new(AGENT).unwrap(),
        submission: InputSubmission {
            request_id: "input-1".into(),
            state: QueueState::Pending,
            revision: 2.into(),
            turn_id: None,
        },
    });
    assert!(check(JobMethod::Send, &send, Some(&key), &agent));
    let mut legacy = send.clone();
    legacy["mode"] = json!("queue");
    assert!(!check(JobMethod::Send, &legacy, Some(&key), &agent));
    assert!(!check(JobMethod::Send, &send, None, &agent));
    let eof = json!({"ref":JOB,"input":{"eof":true},"rev":7});
    let process = JobPayload::Send(SendReceipt::ProcessInput {
        operation_key: key.clone(),
        target: FiniteRef::try_from(JOB.to_owned()).unwrap(),
        input: ProcessInputKind::Eof,
        revision: 8.into(),
    });
    assert!(check(JobMethod::Send, &eof, Some(&key), &process));
    assert!(!check(JobMethod::Send, &send, Some(&key), &process));
    assert!(!check(
        JobMethod::Send,
        &json!({"ref":JOB,"input":{"text":""}}),
        Some(&key),
        &process
    ));
    assert!(!check(
        JobMethod::Send,
        &eof,
        Some(&OperationKey::new("other").unwrap()),
        &process
    ));
    let target = FiniteRef::try_from(NODE.to_owned()).unwrap();
    let fact = OutputAck {
        outstanding: Default::default(),
        changed: false,
        released: false,
    };
    let through = JobPayload::Ack(ack_receipt(
        key.clone(),
        target.clone(),
        AckBoundary::Through {
            stream: Stream::Stdout,
            through: 0.into(),
        },
        fact,
    ));
    let finish = JobPayload::Ack(ack_receipt(
        key.clone(),
        target,
        AckBoundary::Finish {},
        OutputAck {
            outstanding: Default::default(),
            changed: true,
            released: true,
        },
    ));
    let ack = json!({"ref":NODE,"view":"stdout","offset":0});
    assert!(check(JobMethod::Ack, &ack, Some(&key), &through));
    assert!(!check(JobMethod::Ack, &ack, Some(&key), &finish));
    assert!(check(
        JobMethod::Ack,
        &json!({"ref":NODE}),
        Some(&key),
        &finish
    ));
    for wrong in [
        json!({"ref":JOB}),
        json!({"ref":NODE,"offset":1,"view":"stdout"}),
        json!({"ref":NODE,"offset":0,"view":"stderr"}),
    ] {
        assert!(!check(JobMethod::Ack, &wrong, Some(&key), &through));
    }
}
