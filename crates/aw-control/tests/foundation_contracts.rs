#![cfg(feature = "wire")]

use aw_control::{context::*, environments::*, events::*, extensions::*, AgentRef, ProjectRef};
use serde_json::{from_value, json, to_value};

#[test]
fn retired_checkpoint_replay_does_not_claim_empty_live_sources() {
    let project = ProjectRef::new("/d:d/i:i/p:p").unwrap();
    let agent = AgentRef::new("/d:d/i:i/p:p/a:a").unwrap();
    let request: CheckpointRequest = from_value(json!({"id":"cp_123"})).unwrap();
    let mut create: CreateCheckpointRequest = from_value(json!({
        "agent_ref":agent, "sources":"auto_all_required", "note":"before edit"
    }))
    .unwrap();
    let wire = json!({"id":"cp_123", "source_agent_ref":agent, "source_coverage":"auto_all_required", "state":{"lifecycle":"retired"}});
    let mut summary: CheckpointSummary = from_value(wire.clone()).unwrap();
    assert_eq!(to_value(&summary).unwrap(), wire);
    summary.validate_get(&request, &project).unwrap();
    summary.validate_create(&create, &project).unwrap(); // original-key replay
    summary.state = CheckpointState::Live { source_count: 1 };
    summary.validate_get(&request, &project).unwrap(); // source-bearing Auto exists
    assert!(summary.validate_create(&create, &project).is_err()); // not this empty capture
    summary.source_coverage = SourceCoverage::None;
    assert!(summary.validate_get(&request, &project).is_err());
    create.note = Some("é".repeat(1025));
    assert!(create.validate_for(&project).is_err());
    let mut retired_with_count = wire;
    retired_with_count["state"]["source_count"] = json!(0);
    assert!(from_value::<CheckpointSummary>(retired_with_count).is_err());
    assert!(from_value::<CheckpointRequest>(json!({"id":"cp_123","tool_root":"."})).is_err());
    assert!(from_value::<CheckpointRequest>(json!({"id":"x".repeat(129)})).is_err());
    let mut result: RestoredCheckpoint = from_value(json!({"id":"cp_123", "agent_ref":"/d:d/i:i/p:p/a:new", "sandbox_ref":"/d:d/i:i/p:p/s:new", "source_coverage":"none"})).unwrap();
    result.validate_for(&request, &project).unwrap();
    let row: aw_control::SandboxSummary = from_value(json!({"ref":result.sandbox_ref,"project":project,"rev":"1","lifecycle":"open","parent":null,"source_count":0})).unwrap();
    row.validate_get(
        &GetSandboxRequest {
            sandbox_ref: result.sandbox_ref.clone(),
        },
        &project,
    )
    .unwrap();
    result.sandbox_ref = "/d:d/i:i/p:other/s:new".parse().unwrap();
    assert!(result.validate_for(&request, &project).is_err());
    let get = GetSandboxRequest {
        sandbox_ref: result.sandbox_ref,
    };
    assert!(row.validate_get(&get, &project).is_err());
}

#[test]
fn event_pages_bind_selectors_and_return_reusable_checkpoints() {
    let mut req: ReadEventsRequest = from_value(json!({"subject":"d:d.i:i.p:p%2Efoo.a:*.e:*", "after":"ec1_original", "limit":1,"wait_ms":0})).unwrap();
    let mut bounded = req.clone();
    bounded.limit = 128;
    bounded.limit_for_budget(128 * 1024).unwrap();
    assert!((1..128).contains(&bounded.limit));
    assert!(bounded.limit_for_budget(256).is_err());
    let wire = json!({"status":"page","next":"ec1_successor","events":[{"id":"event_1", "event_rev":"1","subject":"d:d.i:i.p:p%2Efoo.a:a.e:#ready"}]});
    let result: EventReadResult = from_value(wire.clone()).unwrap();
    assert_eq!(to_value(&result).unwrap(), wire);
    result.validate_for(&req).unwrap();
    req.after = ReadAfter::Now;
    assert!(result.validate_for(&req).is_err()); // immediate new baseline cannot contain old rows
    assert!(EventReadResult::CheckpointExpired {}
        .validate_for(&req)
        .is_err());
    req.after = ReadAfter::Earliest;
    req.wait_ms = 100;
    assert!(result.validate_for(&req).is_err()); // starting baselines always return immediately and empty
    req.after = ReadAfter::Checkpoint("ec1_other".to_owned().try_into().unwrap());
    result.validate_for(&req).unwrap();
    req.subject = EventPattern::parse_absolute("d:d.i:i.p:other.a:*.e:*").unwrap();
    assert!(result.validate_for(&req).is_err());
    let publish = |name| from_value::<PublishEventRequest>(json!({"subject":name})).unwrap();
    publish("d:d.i:i.p:p.a:a.e:#ready").validate().unwrap();
    assert!(publish("d:d.i:i.p:p.a:a.e:closed").validate().is_err()); // system-only
    assert!(publish("d:d.i:i.p:p.a:a.t:1.e:#ready").validate().is_err()); // no caller-selected Turn
    let sub: SubscribeEventsRequest = from_value(
        json!({"subject":req.subject,"enabled":true,"recipient_ref":"/d:d/i:i/p:p/a:a"}),
    )
    .unwrap();
    let mut update = SubscriptionUpdate {
        subscription: sub.clone(),
        changed: false,
        generation: Some(1.into()),
    };
    update.validate_for(&sub).unwrap(); // active no-op retains its generation
    update.generation = None;
    assert!(update.validate_for(&sub).is_err());
}

#[test]
fn context_pending_and_reused_ancestor_preserve_the_original_head() {
    let head = json!({"agent_ref":"/d:d/i:i/p:p/a:a","head":"n_1","revision":"0"});
    let mut req: ApplyContextRequest = from_value(json!({"artifact_ref":"ca_x", "target":head,"mode":"next_prompt","confirmed_disclosure":true})).unwrap();
    let mut result: AppliedContext = from_value(json!({"artifact_ref":"ca_x", "target":head, "attachment":{"kind":"pending","pending_id":"cpending_1"}})).unwrap();
    result.validate_for(&req).unwrap();
    req.mode = ApplyMode::Append;
    assert!(result.validate_for(&req).is_err());
    result.attachment =
        from_value(json!({"kind":"node", "node":"n_older", "reused":true})).unwrap();
    result.validate_for(&req).unwrap();
    req.mode = ApplyMode::Compact;
    assert!(result.validate_for(&req).is_err());
    let node = ContextRef::try_from("n_new".to_owned()).unwrap();
    result.attachment = ContextAttachment::Node {
        node: node.clone(),
        reused: false,
    };
    result.target.head = node;
    result.target.revision = 1.into();
    result.validate_for(&req).unwrap();
    req.confirmed_disclosure = false;
    assert!(result.validate_for(&req).is_err());
    let mut prepare: PrepareContextRequest = from_value(json!({"target":head,"selection":{"kind":"compact","keep_recent_turns":2}, "focus":"summary", "max_input_bytes":16384,"max_output_bytes":512,"timeout_seconds":10})).unwrap();
    prepare.validate().unwrap();
    prepare.focus = "é".repeat(2049);
    assert!(prepare.validate().is_err()); // byte bound, not a character count
}

#[test]
fn extension_publication_is_not_a_manifest_revision_or_permission_to_spawn() {
    let change: ChangeExtensionRequest =
        from_value(json!({"extension_ref":"trusted", "expected_revision":"9"})).unwrap();
    assert!(from_value::<ChangeExtensionRequest>(
        json!({"extension_ref":"new","program":"/bin/x", "expected_revision":"0"})
    )
    .is_err());
    let wire = json!({"extension_ref":"trusted","revision":"10","publication":{"state":"published","abi":2,"manifest_revision":"rev_a"}});
    let mut record: ExtensionRecord = from_value(wire.clone()).unwrap();
    assert_eq!(to_value(&record).unwrap(), wire);
    record.validate_reload(&change).unwrap();
    assert!(record.validate_withdraw(&change).is_err());
    record.publication = ExtensionPublication::NotPublished {};
    record.validate_withdraw(&change).unwrap();
    record.revision = 9.into();
    assert!(record.validate_withdraw(&change).is_err());
    assert!(ExtensionInventory {
        items: vec![record.clone(), record]
    }
    .validate()
    .is_err());
}

#[cfg(feature = "schema")]
#[test]
fn bounded_schemas_are_not_runtime_capabilities() {
    let checkpoint = schemars::schema_for!(CheckpointRequest).to_value();
    assert_eq!(checkpoint["additionalProperties"], false);
    assert_eq!(checkpoint["$defs"]["CheckpointId"]["maxLength"], 128);
    assert_eq!(
        schemars::schema_for!(CreateCheckpointRequest).to_value()["properties"]["note"]
            ["maxLength"],
        2048
    );
    let events = schemars::schema_for!(ReadEventsRequest).to_value();
    assert_eq!(events["properties"]["limit"]["maximum"], 128);
    assert_eq!(events["$defs"]["EventPattern"]["maxLength"], 2048);
    assert_eq!(
        schemars::schema_for!(PrepareContextRequest).to_value()["properties"]["focus"]["maxLength"],
        4096
    );
    assert_eq!(
        schemars::schema_for!(ExtensionInventory).to_value()["properties"]["items"]["maxItems"],
        8
    );
    for name in [
        "checkpoints.get",
        "checkpoints.create",
        "checkpoints.restore",
        "sandboxes.get",
        "context.inspect",
        "context.prepare",
        "context.apply",
        "extensions.list",
        "extensions.get",
        "extensions.reload",
        "extensions.withdraw",
    ] {
        assert!(aw_control::Method::ALL.iter().all(|m| m.as_str() != name));
        assert!(from_value::<aw_control::Method>(json!(name)).is_err());
    }
}
