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

struct Readers {
    store: SessionStore,
    owner: PrincipalId,
    actor: PrincipalId,
    agent: AgentRef,
    principal: String,
}

fn readers(store: SessionStore) -> Readers {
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
    Readers {
        store,
        owner,
        actor,
        agent,
        principal,
    }
}

struct Temp(std::path::PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn temp_dir() -> Temp {
    use std::{fs, os::unix::fs::DirBuilderExt};
    let path =
        std::env::temp_dir().join(format!("aw-event-page-{:016x}", getrandom::u64().unwrap()));
    fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
    Temp(path)
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn process_reads_one_released_event_page_under_the_original_grant() {
    let dir = temp_dir();
    let Readers {
        store,
        owner,
        actor,
        agent,
        principal,
    } = readers(SessionStore::open(&dir.0).unwrap());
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
    let prior = events
        .register::<Value>(
            "meter",
            "count",
            ComponentVersion::new("native.0", 1).unwrap(),
        )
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
    let baseline = read(&prior, EventReadAfter::Now).next;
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
    let prior_release = release(&prior, &baseline);
    store
        .events_publish(
            &owner,
            agent.as_str(),
            prior.event(),
            Some(&json!({"n":99})),
        )
        .unwrap();
    store
        .events_publish_typed(&reader, &prior, &owner, agent.as_str(), &json!({"n":7}))
        .unwrap();
    let native = read(&prior, EventReadAfter::Checkpoint(baseline.clone()));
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
    // The peer selects native.1. Even a live native.0 release cannot satisfy that request.
    assert_eq!(
        list.invoke(ctx().with_event_page(prior_release), input(&baseline))
            .await
            .unwrap(),
        Err(Fault::PermissionDenied)
    );
    events.remove(&prior, None).unwrap();
    let incompatible = events
        .register::<Value>(
            "meter",
            "count",
            ComponentVersion::new("native.1", 2).unwrap(),
        )
        .unwrap();
    assert_eq!(
        store
            .events_read_typed_page(
                &reader,
                &incompatible,
                &actor,
                &agent,
                EventReadAfter::Checkpoint(baseline.clone()),
                1
            )
            .unwrap(),
        EventReadOutcome::CheckpointStale
    );
    events.remove(&incompatible, None).unwrap();
    let key = events
        .register::<Value>("meter", "count", version())
        .unwrap();
    assert_eq!(key.schema(), prior.schema());
    let first = release(&key, &baseline);
    assert!(matches!(
        ctx()
            .with_event_page(release(&key, &baseline))
            .with_event_page(release(&key, &baseline)),
        Err(aw_agent_core::Error::Conflict(_))
    ));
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
    let run = |page, after: &str| {
        list.invoke(
            aw_extensions::ScopedProcessInvocation::from(ctx())
                .with_event_page(page)
                .unwrap(),
            input(after),
        )
    };
    let decode = |body: Body| serde_json::from_str::<Value>(body.get().as_str().unwrap()).unwrap();
    let result = decode(run(first, &baseline).await.unwrap().unwrap());
    assert_eq!(
        result["events"],
        json!([{"id":native.events[0].id,"data":{"n":7}}])
    );
    let next = result["cursor"].as_str().unwrap();
    // A released cursor is not a cached result. Read a later commit without republishing n:7.
    let later = release(&key, next);
    store
        .events_publish_typed(&reader, &key, &owner, agent.as_str(), &json!({"n":8}))
        .unwrap();
    let later = decode(run(later, next).await.unwrap().unwrap());
    assert_eq!(later["events"][0]["data"], json!({"n":8}));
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
    assert_eq!(second["events"], later["events"]);
    let closed = release(&replaced, next);
    drop(store);
    let reopened = SessionStore::open(&dir.0).expect("an idle page must not retain owner.lock");
    assert_eq!(run(closed, next).await.unwrap(), Err(Fault::Unavailable));
    let fresh = ReleasedEventPage::new(
        &reopened,
        &events,
        &replaced,
        &actor,
        &agent,
        next.to_owned().try_into().unwrap(),
        1,
    )
    .unwrap();
    let replay = decode(run(fresh, next).await.unwrap().unwrap());
    assert_eq!(replay["events"], second["events"]);
    assert!(list.is_available());
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn typed_action_page_size_never_enlarges_a_grant_or_skips_an_oversized_page() {
    let Readers {
        store,
        owner,
        agent,
        ..
    } = readers(SessionStore::in_memory().unwrap());
    let registry = ExtensionRegistry::new();
    let events = registry.event_types();
    let key = events
        .register::<Value>(
            "meter",
            "count",
            ComponentVersion::new("native.1", 1).unwrap(),
        )
        .unwrap();
    let reader = events.reader().unwrap();
    let read = |after, limit| {
        let EventReadOutcome::Page(page) = store
            .events_read_typed_page(&reader, &key, &owner, &agent, after, limit)
            .unwrap()
        else {
            panic!("expected authorized page")
        };
        page
    };
    let start = read(EventReadAfter::Now, 1).next;
    let padding = "x".repeat(4000);
    for n in 0..34 {
        store
            .events_publish_typed(
                &reader,
                &key,
                &owner,
                agent.as_str(),
                &json!({"n":n, "text":padding}),
            )
            .unwrap();
    }
    let options = node_offer("counts", "demo.2", "event-counts.mts", Some("--page-size"));
    let keys = install_process_actions(&registry, registry.revision().unwrap(), &options)
        .await
        .unwrap();
    assert_eq!(keys.len(), 2);
    let snap = registry.snapshot().unwrap();
    let single = snap.action(&keys[0]).unwrap();
    let page = snap.action(&keys[1]).unwrap();
    let cancel = CancellationToken::new();
    let ctx = |limit| {
        ProcessInvocation {
            deadline: Instant::now() + Duration::from_secs(4),
            cancellation: &cancel,
            nested_calls: 1,
            setting: None,
        }
        .with_event_page(
            ReleasedEventPage::new(
                &store,
                &events,
                &key,
                &owner,
                &agent,
                start.clone().try_into().unwrap(),
                limit,
            )
            .unwrap(),
        )
    };
    let query = |limit| Body::new(json!({"after": start, "limit": limit})).unwrap();
    assert!(matches!(
        single.invoke(ctx(2), query(2)).await,
        Err(aw_agent_core::Error::Denied(
            "callback input fails selected schema"
        ))
    ));
    assert!(matches!(
        page.invoke(ctx(2), Body::new(json!(start)).unwrap()).await,
        Err(aw_agent_core::Error::Denied(
            "callback input fails selected schema"
        ))
    ));
    assert_eq!(
        page.invoke(ctx(1), query(2)).await.unwrap(),
        Err(Fault::PermissionDenied)
    );
    assert_eq!(
        page.invoke(ctx(34), query(34)).await.unwrap(),
        Err(Fault::LimitExceeded)
    );
    // A fresh, narrower read from the original checkpoint returns the first two original IDs.
    let body = page.invoke(ctx(2), query(2)).await.unwrap().unwrap();
    let result = serde_json::from_str::<Value>(body.get().as_str().unwrap()).unwrap();
    let rows = result["events"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    let expected = read(EventReadAfter::Checkpoint(start.clone()), 2);
    for (row, e) in rows.iter().zip(expected.events) {
        assert_eq!(row, &json!({"id":e.id, "data":e.data}));
    }
    let cursor = result["cursor"].as_str().unwrap();
    assert_eq!(
        read(EventReadAfter::Checkpoint(cursor.into()), 1).events[0].data["n"],
        2
    );

    // A typed peer reduces those same two released payloads. Neither the parser
    // nor its projection authorizes a read; the host still releases the full rows.
    let options = node_offer("counts", "demo.4", "event-counts.mts", Some("--total"));
    let keys = install_process_actions(&registry, registry.revision().unwrap(), &options)
        .await
        .unwrap();
    let total = registry.snapshot().unwrap().action(&keys[0]).unwrap();
    let after = || Body::new(json!(start)).unwrap();
    assert_eq!(
        total.invoke(ctx(1), after()).await.unwrap(),
        Err(Fault::PermissionDenied)
    );
    let body = total.invoke(ctx(2), after()).await.unwrap().unwrap();
    let report: Value = serde_json::from_str(body.get().as_str().unwrap()).unwrap();
    assert_eq!(report["ids"], json!([rows[0]["id"], rows[1]["id"]]));
    assert_eq!(report["total"], 1);

    #[derive(Debug, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Summary {
        cursor: String,
        ids: Vec<String>,
        total: i64,
    }
    let schema = Body::new(json!({
        "type":"object", "additionalProperties":false, "required":["cursor","ids","total"],
        "properties":{
            "cursor":{"type":"string"},
            "ids":{"type":"array","items":{"type":"string"},"maxItems":2},
            "total":{"type":"integer"}
        }
    }))
    .unwrap();
    // The original text contract is not an object contract, even if its text contains JSON.
    assert!(matches!(
        total
            .invoke_typed::<Summary>(ctx(2), after(), &schema)
            .await,
        Err(aw_agent_core::Error::Denied(
            "callback result schema differs from selection"
        ))
    ));
    assert!(total.is_available());

    let options = node_offer(
        "counts",
        "demo.6",
        "event-counts.mts",
        Some("--typed-total"),
    );
    let keys = install_process_actions(&registry, registry.revision().unwrap(), &options)
        .await
        .unwrap();
    let summary = registry.snapshot().unwrap().action(&keys[0]).unwrap();
    assert!(matches!(
        summary
            .invoke_typed::<Summary>(ctx(1), after(), &schema)
            .await,
        Ok(Err(Fault::PermissionDenied))
    ));
    let typed: Summary = summary
        .invoke_typed(ctx(2), after(), &schema)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(report["ids"], json!(typed.ids));
    assert_eq!(report["total"], typed.total);
    // Separate reads salt their opaque checkpoints independently.
    let next = |cursor| read(EventReadAfter::Checkpoint(cursor), 1).events.remove(0);
    let third = next(typed.cursor);
    assert_eq!(third.data["n"], 2);
    assert_eq!(third.id, next(report["cursor"].as_str().unwrap().into()).id);
}

#[tokio::test]
#[ignore = "requires AW_NODE pointing to an absolute Node 24 executable"]
async fn host_event_action_cannot_substitute_data_or_repeat_a_lost_publication() {
    use aw_agent_core::Error;
    use aw_control::OperationKey;
    let dir = temp_dir();
    let Readers {
        store,
        owner,
        actor,
        agent,
        principal,
    } = readers(SessionStore::open(&dir.0).unwrap());
    let registry = ExtensionRegistry::new();
    let events = registry.event_types();
    let register = || {
        events
            .register::<Value>(
                "meter",
                "count",
                ComponentVersion::new("native.1", 1).unwrap(),
            )
            .unwrap()
    };
    let original = register();
    let node = node_offer("counts", "demo.5", "event-counts.mts", Some("--publish"));
    let probe = node_offer("probe", "v1", "sdk.test.mjs", Some("lose-publication"));
    let handles = install_process_actions(&registry, registry.revision().unwrap(), &node)
        .await
        .unwrap();
    let action = registry.snapshot().unwrap().action(&handles[0]).unwrap();
    let handles = install_process_actions(&registry, registry.revision().unwrap(), &probe)
        .await
        .unwrap();
    let probe = registry.snapshot().unwrap().action(&handles[0]).unwrap();
    let grant = |permissions| {
        store
            .agent_access_set_ref(
                &owner,
                agent.as_str(),
                &principal,
                Some(permissions),
                store.agent_get(&owner, agent.as_str()).unwrap().rev,
            )
            .unwrap()
    };
    grant(AgentPermissions::VIEW_ONLY);
    let key = |name: &str| OperationKey::new(name).unwrap();
    let prepare = |event, name: &str, n: u32| {
        store.prepare_event_publication(&actor, &agent, key(name), &events, event, json!({"n":n}))
    };
    let cancel = CancellationToken::new();
    let ctx = || ProcessInvocation {
        deadline: Instant::now() + Duration::from_secs(5),
        cancellation: &cancel,
        nested_calls: 2,
        setting: None,
    };
    assert!(matches!(
        prepare(&original, "read-only", 7),
        Err(Error::Denied(_))
    ));
    let control = AgentPermissions {
        control: true,
        ..AgentPermissions::VIEW_ONLY
    };
    grant(control);
    let backup = dir.0.join("before.sqlite3");
    store.backup(&backup).unwrap();
    let before_restore = prepare(&original, "old-generation", 7).unwrap();
    store.restore_backup(&backup).unwrap();
    assert_eq!(
        action
            .invoke_with_event_publication(ctx(), before_restore)
            .await
            .unwrap(),
        Err(Fault::PermissionDenied)
    );
    let stale = prepare(&original, "old-grant", 7).unwrap();
    grant(AgentPermissions::VIEW_ONLY);
    grant(control);
    assert_eq!(
        action
            .invoke_with_event_publication(ctx(), stale)
            .await
            .unwrap(),
        Err(Fault::PermissionDenied)
    );
    let withdrawn = prepare(&original, "old-codec", 7).unwrap();
    events.remove(&original, None).unwrap();
    let event = register();
    assert_eq!(
        action
            .invoke_with_event_publication(ctx(), withdrawn)
            .await
            .unwrap(),
        Err(Fault::PermissionDenied)
    );
    assert_eq!(
        action
            .invoke(ctx(), Body::new(json!({"n":7})).unwrap())
            .await
            .unwrap(),
        Err(Fault::PermissionDenied)
    );
    let reader = events.reader().unwrap();
    let read = |store: &SessionStore, after| {
        let EventReadOutcome::Page(page) = store
            .events_read_typed_page(&reader, &event, &owner, &agent, after, 16)
            .unwrap()
        else {
            panic!("missing page")
        };
        page
    };
    let start = read(&store, EventReadAfter::Now).next;
    let denied = prepare(&event, "substitute", 7).unwrap();
    assert_eq!(
        probe
            .invoke_with_event_publication(ctx(), denied)
            .await
            .unwrap(),
        Err(Fault::PermissionDenied)
    );
    assert!(store
        .host_operation_get(&actor, agent.as_str(), "substitute")
        .unwrap()
        .is_none());

    let first = prepare(&event, "first", 7).unwrap();
    let same = prepare(&event, "first", 7).unwrap();
    let changed = prepare(&event, "first", 8).unwrap();
    let id = action
        .invoke_with_event_publication(ctx(), first)
        .await
        .unwrap()
        .unwrap()
        .into_value();
    assert_eq!(
        same.publish(ctx().deadline, &cancel).await.unwrap(),
        id.as_str().unwrap()
    );
    assert!(matches!(
        changed.publish(ctx().deadline, &cancel).await,
        Err(Error::Conflict(_))
    ));
    assert!(matches!(
        prepare(&event, "first", 7),
        Err(Error::Conflict(_))
    ));

    let lost = prepare(&event, "lost", 9).unwrap();
    assert!(probe
        .invoke_with_event_publication(ctx(), lost)
        .await
        .is_err());
    assert!(!probe.is_available());
    let idle = prepare(&event, "closed", 10).unwrap();
    drop(store);
    let store = SessionStore::open(&dir.0).unwrap();
    assert_eq!(
        action
            .invoke_with_event_publication(ctx(), idle)
            .await
            .unwrap(),
        Err(Fault::Unavailable)
    );
    let page = read(&store, EventReadAfter::Checkpoint(start));
    assert_eq!(page.events.len(), 2);
    assert_eq!(page.events[0].id, id.as_str().unwrap());
    assert_eq!(page.events[1].data, json!({"n":9}));
    events.remove(&event, None).unwrap();
    assert_eq!(
        store
            .host_published_event_id(&actor, &agent, &key("lost"))
            .unwrap()
            .as_deref(),
        Some(page.events[1].id.as_str())
    );
    store
        .agent_access_set_ref(
            &owner,
            agent.as_str(),
            &principal,
            Some(AgentPermissions::VIEW_ONLY),
            store.agent_get(&owner, agent.as_str()).unwrap().rev,
        )
        .unwrap();
    assert!(matches!(
        store.host_published_event_id(&actor, &agent, &key("lost")),
        Err(Error::Denied(_))
    ));
}
