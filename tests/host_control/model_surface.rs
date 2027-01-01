use super::*;
use aw_agent_core::{
    AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity, InvocationScope,
    ToolContext, ToolEffect, ToolSource,
};
use serde_json::{json, Value};

#[tokio::test]
async fn model_harness_recovery_and_event_observation_share_control() {
    let temp = Temp(std::env::temp_dir().join(format!(
            "aw-model-surface-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        )));
    aw_platform::ensure_private_dir(&temp.0).unwrap();
    let store = SessionStore::open(&temp.0).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let (session, branch) = store
        .create(
            &actor,
            "api",
            SessionBinding {
                working_directory: temp.0.clone(),
                tool_root: temp.0.clone(),
                system_prompt: "system".into(),
                profile_hint: "fixture".into(),
                model_hint: "model".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )
        .unwrap();
    let binding = store
        .agent_binding(&actor, &session.id, &branch.id)
        .unwrap();
    let project = format!(
        "/d:{}/i:{}/p:{}",
        binding.domain_handle, binding.identity_handle, binding.project_handle
    );
    let origin = format!("{project}/a:{}", binding.agent_handle);
    let router = Arc::new(agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap());
    let control = Arc::new(
        Control::new(
            Service::from_store(store.clone()),
            actor.clone(),
            origin.clone(),
            project,
            router.clone(),
        )
        .unwrap(),
    );
    assert!(control.model_tools(&[]).unwrap().is_empty());
    assert!(control.model_tools(&["agents_access_set"]).is_err());
    // A model constructor binds the parent from the journaled call.
    assert!(control.model_tools_for_driver(&["clock_at"]).is_err());
    let alarm = control
        .model_tools_for_driver(&["alarm"])
        .unwrap()
        .remove(0);
    let parameters = alarm.spec().parameters;
    assert!(parameters["properties"].get("turn").is_none());
    assert!(alarm
        .validate(&json!({"at":"9007199254740993","wake":true}))
        .is_ok());
    assert!(alarm
        .validate(&json!({"at":"10","turn":format!("{origin}/t:2")}))
        .is_err());
    assert!(alarm.validate(&json!({"at":10})).is_err());
    let tools = control
        .model_tools(&["harness", "operations_get", "events_read"])
        .unwrap();
    let context = |id: &str, effect: ToolEffect| ToolContext {
        actor: actor.clone(),
        turn_id: 1,
        call_id: id.into(),
        source: ToolSource::trusted_host(),
        effect,
        execution_site: "local".into(),
        cancellation: CancellationToken::new(),
        result_budget_bytes: 8192,
        identity: InvocationIdentity {
            actor: actor.clone(),
            account_id: "fixture".into(),
            account_owner: AccountOwner::User(actor.clone()),
            payer: BillingOwner::User(actor.clone()),
            credential_custody: CredentialCustody::UserDevice("fixture".into()),
            credential_version: None,
            inference_executor: "fixture".into(),
            model: "model".into(),
            grant_revision: 1,
        },
        scope: Some(InvocationScope {
            session_id: session.id.clone(),
            branch_id: branch.id.clone(),
        }),
        execution_owner: Some(store.agent_execution_binding(&actor, &origin).unwrap()),
        resource_domain: None,
        execution_scope: None,
        live_step_gate: None,
    };
    let invoke = |index: usize, id: &'static str, args: Value| {
        let tool = tools[index].clone();
        let ctx = context(id, tool.spec().effect);
        async move {
            tool.validate(&args).unwrap();
            let output = tool.execute(ctx, &args).await.unwrap();
            assert!(!output.is_error, "{}", output.content);
            serde_json::from_str::<Value>(&output.content).unwrap()
        }
    };
    let mut def = harness_definition();
    def.instructions = vec!["review".into()];
    def.settings.clear();
    let first = invoke(0, "create", json!({"definition":def})).await;
    let derived = json!({"from":first["revision"],"changes":{"append_instruction":"cite files"}});
    let next = invoke(0, "derive", derived.clone()).await;
    assert_eq!(next, invoke(0, "derive", derived).await);
    assert_ne!(next["revision"], first["revision"]);
    let recovery = invoke(1, "recover", json!({"operation_key":next["operation_key"]})).await;
    assert_eq!(recovery["operation"]["value"]["revision"], next["revision"]);
    use aw_tools_adapter::agent_jobs::AgentJobRouter;
    let ctx = context("snapshot", ToolEffect::Read);
    let baseline = router
        .get_snapshot(&ctx, ".", None, 0)
        .await
        .unwrap()
        .unwrap();
    let baseline: Value = serde_json::from_str(&baseline.content).unwrap();
    assert_eq!(baseline["status"], "snapshot");
    let version = baseline["version"].as_str().unwrap();
    let unchanged = router
        .get_snapshot(&ctx, &origin, Some(version), 1)
        .await
        .unwrap()
        .unwrap();
    let unchanged: Value = serde_json::from_str(&unchanged.content).unwrap();
    assert_eq!(unchanged, json!({"status":"unchanged","version":version}));
    let mut wrong = context("snapshot", ToolEffect::Read);
    wrong.scope.as_mut().unwrap().branch_id = "another".into();
    assert!(router.get_snapshot(&wrong, ".", None, 0).await.is_err());
    let subject =
        aw_control::events::EventSubject::from_resource_ref(&origin, "#reviewed").unwrap();
    let page = invoke(
        2,
        "open",
        json!({"subject":subject,"after":"now","limit":1,"wait_ms":0}),
    )
    .await;
    let marker = aw_control::events::PublishEventRequest {
        subject: subject.clone(),
    };
    let published = control.dispatch(request(
        "publish",
        Call::EventsPublish(marker.clone()),
        Some("one-marker"),
    ));
    assert!(
        matches!(
            published.outcome,
            Outcome::Result(ResultValue::EventsPublish(_))
        ),
        "{published:?}"
    );
    let replay = control.dispatch(request(
        "replay",
        Call::EventsPublish(marker),
        Some("one-marker"),
    ));
    assert_eq!(result(&published), result(&replay));
    let read = json!({"subject":subject,"after":page["next"],"limit":2,"wait_ms":0});
    let seen = invoke(2, "scan", read.clone()).await;
    assert_eq!(seen["events"].as_array().unwrap().len(), 1);
    assert_eq!(invoke(2, "again", read).await["events"], seen["events"]);
}
