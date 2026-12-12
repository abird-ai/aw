#![cfg(all(unix, feature = "store-events"))]
use aw_agent_core::{
    CancellationToken, ComponentVersion, EventKey, ExtensionRegistry, PrincipalId,
};
use aw_control::{
    process_extension::{Body, Fault},
    AgentRef,
};
use aw_extensions::{install_process_actions, Options, ProcessInvocation, ReleasedEventPage};
use aw_store::{AgentPermissions, EventReadAfter, EventReadOutcome, SessionBinding, SessionStore};
use aw_store_api::SessionBackend as _;
use serde_json::{json, Value};
use tokio::time::{Duration, Instant};

fn node_offer(name: &str, revision: &str, program: &str, arg: Option<&str>) -> Options {
    let mut child_args = vec![format!(
        "{name}={}/{program}",
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../examples/process-extension-ts"
        )
    )];
    child_args.extend(arg.map(|a| format!("{name}={a}")));
    Options {
        abi: Some(3),
        processes: vec![format!("{name}={}", std::env::var("AW_NODE").unwrap())],
        pins: vec![format!("{name}={revision}")],
        child_args,
        ..Default::default()
    }
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn process_reads_one_released_event_page_under_the_original_grant() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("internal:fixture:event-source").unwrap();
    let actor = PrincipalId::new("internal:fixture:event-reader").unwrap();
    let create = |p: &PrincipalId| {
        let (s, b) = store
            .create(
                p,
                "Events",
                SessionBinding {
                    working_directory: "/tmp".into(),
                    tool_root: "/tmp".into(),
                    system_prompt: String::new(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        store.agent_binding(p, &s.id, &b.id).unwrap()
    };
    let source = create(&owner);
    let viewer = create(&actor);
    let agent = AgentRef::new(format!(
        "/d:{}/i:{}/p:{}/a:{}",
        source.domain_handle, source.identity_handle, source.project_handle, source.agent_handle
    ))
    .unwrap();
    let principal = format!("/d:{}/i:{}", source.domain_handle, viewer.identity_handle);
    let view = |on: bool| {
        store
            .agent_access_set_ref(
                &owner,
                agent.as_str(),
                &principal,
                on.then_some(AgentPermissions::VIEW_ONLY),
                store.agent_get(&owner, agent.as_str()).unwrap().rev,
            )
            .unwrap()
    };
    view(true);
    let registry = ExtensionRegistry::new();
    let events = registry.event_types();
    let version = || ComponentVersion::new("native.1", 1).unwrap();
    let key = events
        .register::<Value>("meter", "count", version())
        .unwrap();
    let reader = events.reader().unwrap();
    let read = |key: &EventKey<Value>, after| {
        let EventReadOutcome::Page(page) = store
            .events_read_typed_page(&reader, key, &actor, &agent, after, 1)
            .unwrap()
        else {
            panic!("expected an authorized page")
        };
        page
    };
    let baseline = read(&key, EventReadAfter::Now).next;
    let release = |key: &EventKey<Value>, after: &str| {
        ReleasedEventPage::new(
            &store,
            &events,
            key,
            &actor,
            &agent,
            after.to_owned().try_into().unwrap(),
            1,
        )
        .unwrap()
    };
    // A release is not a cached result. Facts committed afterwards can appear on the page.
    let first = release(&key, &baseline);
    store
        .events_publish(&owner, agent.as_str(), key.event(), Some(&json!({"n":99})))
        .unwrap();
    for n in [7, 8] {
        store
            .events_publish_typed(&reader, &key, &owner, agent.as_str(), &json!({"n":n}))
            .unwrap();
    }
    let native = read(&key, EventReadAfter::Checkpoint(baseline.clone()));
    let options = node_offer("counts", "demo.1", "event-counts.mts", None);
    let keys = install_process_actions(&registry, registry.revision().unwrap(), &options)
        .await
        .unwrap();
    let list = registry.snapshot().unwrap().action(&keys[0]).unwrap();
    let cancel = CancellationToken::new();
    let ctx = || ProcessInvocation {
        deadline: Instant::now() + Duration::from_secs(4),
        cancellation: &cancel,
        nested_calls: 1,
        setting: None,
    };
    let input = |after: &str| Body::new(json!(after)).unwrap();
    assert_eq!(
        list.invoke(ctx(), input(&baseline)).await.unwrap(),
        Err(Fault::PermissionDenied)
    );
    assert_eq!(
        list.invoke(
            ctx().with_event_page(release(&key, &baseline)),
            input("earliest")
        )
        .await
        .unwrap(),
        Err(Fault::PermissionDenied)
    );
    let run = |page, after: &str| list.invoke(ctx().with_event_page(page), input(after));
    let decode = |body: Body| serde_json::from_str::<Value>(body.get().as_str().unwrap()).unwrap();
    let result = decode(run(first, &baseline).await.unwrap().unwrap());
    assert_eq!(
        result["events"],
        json!([{"id":native.events[0].id,"data":{"n":7}}])
    );
    let next = result["cursor"].as_str().unwrap();
    assert_eq!(
        run(release(&key, &baseline), next).await.unwrap(),
        Err(Fault::PermissionDenied)
    );
    let other_key = events
        .register::<Value>("meter", "other", version())
        .unwrap();
    assert_eq!(
        run(release(&other_key, &baseline), &baseline)
            .await
            .unwrap(),
        Err(Fault::PermissionDenied)
    );
    // Even a matching requested string is not an authenticated Store checkpoint.
    assert_eq!(
        run(release(&key, "ec1_invalid"), "ec1_invalid")
            .await
            .unwrap(),
        Err(Fault::Unavailable)
    );
    let twice = node_offer("probe", "v1", "sdk.test.mjs", Some("twice-page"));
    let handles = install_process_actions(&registry, registry.revision().unwrap(), &twice)
        .await
        .unwrap();
    let probe = registry.snapshot().unwrap().action(&handles[0]).unwrap();
    let two_calls = ProcessInvocation {
        nested_calls: 2,
        ..ctx()
    };
    assert_eq!(
        probe
            .invoke(
                two_calls.with_event_page(release(&key, &baseline)),
                input(&baseline)
            )
            .await
            .unwrap(),
        Err(Fault::PermissionDenied),
        "credit for two nested calls is not a second page release"
    );
    let stale_access = release(&key, next);
    view(false);
    view(true);
    assert_eq!(
        run(stale_access, next).await.unwrap(),
        Err(Fault::PermissionDenied)
    );
    let stale_key = release(&key, next);
    events.remove(&key, None).unwrap();
    let replaced = events
        .register::<Value>("meter", "count", version())
        .unwrap();
    assert_eq!(
        run(stale_key, next).await.unwrap(),
        Err(Fault::PermissionDenied)
    );
    let second = decode(run(release(&replaced, next), next).await.unwrap().unwrap());
    assert_eq!(second["events"][0]["data"], json!({"n":8}));
    assert!(list.is_available());
}
