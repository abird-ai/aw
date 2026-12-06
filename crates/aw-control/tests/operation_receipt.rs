#![cfg(feature = "wire")]

use aw_control::*;
use serde_json::json;

const ORIGIN: &str = "/d:local/i:user/p:repo/a:main";
const TARGET: &str = "/d:local/i:user/p:repo/a:peer";
const TURN: u64 = 9_007_199_254_740_993;

fn reference() -> OperationRef {
    OperationRef {
        origin_agent_ref: AgentRef::new(ORIGIN).unwrap(),
        operation_key: OperationKey::new("intent:one").unwrap(),
    }
}

fn lookup(operation: Option<OperationView>) -> OperationLookup {
    OperationLookup {
        operation_key: reference().operation_key,
        operation,
    }
}

fn check(
    view: OperationView,
    disposition: Disposition,
    allocated: Option<u64>,
) -> OperationReceipt<OperationView> {
    let r = reference();
    let receipt = lookup(Some(view.clone()))
        .into_receipt(&r.origin_agent_ref, &r)
        .unwrap()
        .unwrap();
    assert_eq!(receipt.operation_ref, r);
    assert_eq!(receipt.disposition, disposition);
    assert_eq!(receipt.value.as_ref(), Some(&view));
    assert_eq!(
        receipt.execution_ref.as_ref().map(|r| r.canonical()),
        allocated.map(|id| format!("{TARGET}/t:{id}"))
    );
    assert!(receipt.observation.is_none());
    let bytes = serde_json::to_vec(&receipt).unwrap();
    let decoded = OperationReceipt::decode_for(&bytes, &r).unwrap();
    assert_eq!(receipt, decoded);
    decoded
        .validate_projection_for(&r.origin_agent_ref, &r)
        .unwrap();
    receipt
}

fn send(state: QueueState, turn: Option<u64>) -> OperationView {
    OperationView::AgentsSend(SendOperation {
        agent_ref: AgentRef::new(TARGET).unwrap(),
        receipt: InputSubmission {
            request_id: "queue:original".into(),
            state,
            revision: 1.into(),
            turn_id: turn.map(Into::into),
        },
    })
}

#[test]
fn queue_receipt_is_not_turn_status_and_uses_allocated_target_not_origin() {
    for (state, turn, disposition, execution) in [
        (QueueState::Pending, None, Disposition::Accepted, None),
        (QueueState::Claimed, Some(TURN), Disposition::Accepted, None),
        (
            QueueState::Accepted,
            Some(TURN),
            Disposition::Accepted,
            None,
        ),
        (
            QueueState::Settled,
            Some(TURN),
            Disposition::Applied,
            Some(TURN),
        ),
        (QueueState::Deleted, None, Disposition::Cancelled, None),
        (
            QueueState::Inspected,
            Some(TURN),
            Disposition::Unknown,
            None,
        ),
    ] {
        let submission = send(state, turn);
        check(submission.clone(), disposition, execution);
        let OperationView::AgentsSend(send) = submission else {
            unreachable!()
        };
        check(
            OperationView::AgentsCreate(CreateAgentReceipt {
                request_id: "creation:original".into(),
                state: AgentCreateState::Applied,
                agent_ref: Some(send.agent_ref),
                initial_input: Some(send.receipt),
            }),
            Disposition::Applied,
            execution,
        );
    }
    let r = reference();
    for invalid in [
        send(QueueState::Pending, Some(TURN)),
        send(QueueState::Claimed, None),
    ] {
        assert!(lookup(Some(invalid))
            .into_receipt(&r.origin_agent_ref, &r)
            .is_err());
    }
}

#[test]
fn control_target_is_preserved_but_never_a_spawn_or_terminal_execution() {
    for (state, disposition) in [
        (ControlState::Prepared, Disposition::Accepted),
        (ControlState::Applied, Disposition::Applied),
        (ControlState::Rejected, Disposition::Failed),
        (ControlState::Unknown, Disposition::Unknown),
        (ControlState::Inspected, Disposition::Unknown),
    ] {
        let op = OperationView::JobsCancel(CancelReceipt {
            target: TurnRef::new(format!("{TARGET}/t:{TURN}")).unwrap().into(),
            request_id: "control:original".into(),
            state,
        });
        check(op, disposition, None);
    }
}

#[test]
fn construction_input_and_binding_dispositions_preserve_domain_facts() {
    let target = AgentRef::new(TARGET).unwrap();
    for (state, disposition) in [
        (AgentCreateState::Prepared, Disposition::Accepted),
        (AgentCreateState::Applied, Disposition::Applied),
        (AgentCreateState::Rejected, Disposition::Failed),
        (AgentCreateState::Unknown, Disposition::Unknown),
    ] {
        check(
            OperationView::AgentsCreate(CreateAgentReceipt {
                initial_input: None,
                request_id: "owner:id".into(),
                state,
                agent_ref: (state == AgentCreateState::Applied).then(|| target.clone()),
            }),
            disposition,
            None,
        );
    }
    for (op, state, disposition) in [
        (
            InputOperation::Add,
            InputMutationState::Prepared,
            Disposition::Accepted,
        ),
        (
            InputOperation::Edit,
            InputMutationState::Applied,
            Disposition::Applied,
        ),
        (
            InputOperation::Delete,
            InputMutationState::Rejected,
            Disposition::Failed,
        ),
        (
            InputOperation::Send,
            InputMutationState::Unknown,
            Disposition::Unknown,
        ),
    ] {
        let value = InputMutationReceipt {
            agent_ref: target.clone(),
            request_id: "input:original".into(),
            operation: op,
            state,
            resulting_revision: (state == InputMutationState::Applied).then(|| 7.into()),
            input_ids: vec![InputId::new("q:1").unwrap()],
        };
        let view = match op {
            InputOperation::Add => OperationView::InputsAdd(value),
            InputOperation::Edit => OperationView::InputsEdit(value),
            InputOperation::Delete => OperationView::InputsDelete(value),
            InputOperation::Send => OperationView::InputsSend(value),
        };
        check(view, disposition, None);
    }
    let r = reference();
    let mut prepared = HarnessPrepareReceipt {
        request_id: "prepare:id".into(),
        revision: HarnessRevisionRef::new("hrev:exact").unwrap(),
        digest: "a".repeat(64),
        scope_agent_ref: r.origin_agent_ref.clone(),
    };
    check(
        OperationView::HarnessesPrepare(prepared.clone()),
        Disposition::Applied,
        None,
    );
    prepared.scope_agent_ref = target.clone();
    assert!(
        lookup(Some(OperationView::HarnessesPrepare(prepared.clone())))
            .into_receipt(&r.origin_agent_ref, &r)
            .is_err()
    );
    check(
        OperationView::HarnessesActivate(HarnessActivationReceipt {
            request_id: "activate:id".into(),
            binding: HarnessBinding {
                agent_ref: target,
                revision: prepared.revision,
                digest: prepared.digest,
                binding_revision: 3.into(),
            },
        }),
        Disposition::Applied,
        None,
    );
}

#[test]
fn absence_is_not_a_receipt_and_projection_rejects_miscorrelation_or_invented_metadata() {
    let r = reference();
    let other_origin = AgentRef::new(TARGET).unwrap();
    let other_key = OperationRef {
        operation_key: OperationKey::new("intent:other").unwrap(),
        ..r.clone()
    };
    assert_eq!(
        lookup(None).into_receipt(&r.origin_agent_ref, &r).unwrap(),
        None
    );
    for op in [None, Some(send(QueueState::Pending, None))] {
        assert!(lookup(op.clone())
            .into_receipt(&r.origin_agent_ref, &other_key)
            .is_err());
        assert!(lookup(op).into_receipt(&other_origin, &r).is_err());
    }
    let receipt = check(
        send(QueueState::Settled, Some(TURN)),
        Disposition::Applied,
        Some(TURN),
    );
    assert!(receipt
        .validate_projection_for(&r.origin_agent_ref, &other_key)
        .is_err());
    assert!(receipt.validate_projection_for(&other_origin, &r).is_err());
    let invalid = |changed: OperationReceipt<OperationView>| {
        assert!(changed
            .validate_projection_for(&r.origin_agent_ref, &r)
            .is_err())
    };
    invalid(OperationReceipt {
        execution_ref: None,
        ..receipt.clone()
    });
    invalid(OperationReceipt {
        disposition: Disposition::Running,
        ..receipt.clone()
    });
    invalid(OperationReceipt {
        observation: Some(JobVersion::new("made:up").unwrap()),
        ..receipt.clone()
    });
    invalid(OperationReceipt {
        value: None,
        ..receipt
    });
}

#[test]
fn closed_bounded_shape_omits_absent_members_and_rejects_unbound_refs() {
    let r = reference();
    let base = json!({"operation_ref":{"origin_agent_ref":ORIGIN,"operation_key":"intent:one"},"disposition":"compacted"});
    let decode = |v: &serde_json::Value| {
        OperationReceipt::<String>::decode_for(&serde_json::to_vec(v).unwrap(), &r)
    };
    let receipt = decode(&base).unwrap();
    assert_eq!(serde_json::to_value(&receipt).unwrap(), base);
    for (field, val) in [
        ("status", json!("settled")),
        ("observation", json!(null)),
        ("execution_ref", json!(null)),
        ("value", json!(null)),
        ("execution_ref", json!("t:7")),
        ("execution_ref", json!(format!("{ORIGIN}/n:4"))),
        ("observation", json!("x".repeat(MAX_JOB_VERSION_BYTES + 1))),
    ] {
        let mut bad = base.clone();
        bad[field] = val;
        assert!(decode(&bad).is_err(), "{field}");
    }
    for (field, val) in [
        ("host", json!("chosen")),
        (
            "operation_key",
            json!("x".repeat(MAX_OPERATION_KEY_BYTES + 1)),
        ),
        ("origin_agent_ref", json!(".")),
    ] {
        let mut bad = base.clone();
        bad["operation_ref"][field] = val;
        assert!(decode(&bad).is_err(), "{field}");
    }
    let mut native = base.clone();
    native["execution_ref"] = json!(format!("{TARGET}/t:7/j:graph/n:1"));
    native["disposition"] = json!("accepted");
    native["observation"] = json!("owner:cursor");
    native["value"] = json!("domain");
    assert_eq!(
        serde_json::to_value(decode(&native).unwrap()).unwrap(),
        native
    );
    let oversized = OperationReceipt {
        value: Some("\n".repeat(MAX_RESPONSE_BYTES / 2)),
        ..receipt
    };
    assert!(oversized.validate_for(&r).is_err()); // escaped JSON bytes, not character count
    let mut padded = serde_json::to_vec(&base).unwrap();
    padded.resize(MAX_RESPONSE_BYTES + 1, b' ');
    assert!(OperationReceipt::<String>::decode_for(&padded, &r).is_err());
}

#[cfg(feature = "schema")]
#[test]
fn only_declared_keyed_results_use_receipt_schemas() {
    let wrapped = [
        "jobs.send",
        "jobs.ack",
        "extensions.reload",
        "extensions.withdraw",
        "context.prepare",
        "context.apply",
        "events.subscribe",
        "events.publish",
        "checkpoints.create",
        "checkpoints.restore",
        "experiments.compare",
        "experiments.cancel",
    ];
    for name in catalog::DECLARATIONS
        .iter()
        .copied()
        .chain(Method::ALL.map(|m| m.as_str()))
    {
        let schema = catalog::lookup(name).unwrap().result;
        assert_eq!(
            schema["properties"].get("operation_ref").is_some(),
            wrapped.contains(&name),
            "{name}"
        );
    }
    let schema = catalog::lookup("experiments.compare").unwrap().result;
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(schema["required"], json!(["operation_ref", "disposition"]));
    assert_eq!(
        schema["properties"]["value"]["$ref"],
        "#/$defs/ExperimentStart"
    );
    assert_eq!(
        schema["properties"]["observation"]["maxLength"],
        MAX_JOB_VERSION_BYTES
    );
    assert_eq!(
        schema["properties"]["execution_ref"]["$ref"],
        "#/$defs/ResolvedExecutionRef"
    );
    assert_eq!(
        schema["$defs"]["ResolvedExecutionRef"]["maxLength"],
        execution_ref::MAX_REF_BYTES
    );
    let r = &schema["$defs"]["OperationRef"];
    assert_eq!(r["additionalProperties"], false);
    assert_eq!(r["required"], json!(["origin_agent_ref", "operation_key"]));
    assert_eq!(
        r["properties"]["operation_key"]["maxLength"],
        MAX_OPERATION_KEY_BYTES
    );
    assert_eq!(
        schema["$defs"]["Disposition"]["enum"],
        json!([
            "not_started",
            "accepted",
            "running",
            "applied",
            "failed",
            "cancelled",
            "unknown",
            "compacted"
        ])
    );
}
