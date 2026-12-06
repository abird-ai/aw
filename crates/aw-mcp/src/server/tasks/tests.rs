use super::*;
use aw_control::{AgentRef, InputSubmission};
use serde_json::json;

// Upstream modelcontextprotocol/ext-tasks@cc9aaac, schema/2026-07-28/schema.json
// SHA-256 bf30afb7ac251e3e22c037b7a685f60ef6603031b5484c0d08b1fa0bbe86d460
fn official(name: &str) -> jsonschema::Validator {
    let mut schema: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/tasks-2026-07-28/schema.json"
    ))
    .unwrap();
    schema["$ref"] = json!(format!("#/$defs/{name}"));
    jsonschema::draft202012::new(&schema).unwrap()
}

#[test]
fn queue_states_match_the_versioned_tasks_schema_and_original_send_contract() {
    let create = official("CreateTaskResult");
    let get = official("GetTaskResult");
    let send_schema = jsonschema::draft202012::new(&Method::AgentsSend.result_schema()).unwrap();
    for (state, status) in [
        (QueueState::Pending, "working"),
        (QueueState::Claimed, "working"),
        (QueueState::Accepted, "working"),
        (QueueState::Settled, "completed"),
        (QueueState::Inspected, "completed"),
        (QueueState::Deleted, "cancelled"),
    ] {
        let receipt = InputSubmission {
            request_id: format!("ho_{}", "a".repeat(64)),
            state,
            revision: 1.into(),
            turn_id: (!matches!(state, QueueState::Pending | QueueState::Deleted))
                .then(|| 3.into()),
        };
        let send = SendOperation {
            agent_ref: AgentRef::new("/d:d/i:i/p:p/a:a").unwrap(),
            receipt: receipt.clone(),
        };
        let time = "2026-07-28T00:00:00.000Z".to_owned();
        let snapshot = Snapshot::new(send, time.clone(), time, "b".repeat(64));
        let seed = json!(CreateTaskResult::new(snapshot.task.clone()));
        create.validate(&seed).unwrap();
        let mut detail = json!(snapshot.detail().unwrap());
        get.validate(&detail).unwrap();
        assert_eq!(detail["status"], status);
        assert_eq!(seed["status"], status);
        assert_eq!(seed["taskId"], detail["taskId"]);
        assert!(seed.get("result").is_none());
        assert!(!get.is_valid(&seed));
        if status == "completed" {
            assert_eq!(detail["result"]["structuredContent"], json!(receipt));
            send_schema
                .validate(&detail["result"]["structuredContent"])
                .unwrap();
            detail.as_object_mut().unwrap().remove("result");
            assert!(!get.is_valid(&detail));
        } else {
            assert!(detail.get("result").is_none());
        }
    }
    let ack = json!(rmcp::model::TaskAckResult::new());
    assert_eq!(ack, json!({"resultType":"complete"}));
    for name in ["UpdateTaskResult", "CancelTaskResult"] {
        official(name).validate(&ack).unwrap();
    }
}
