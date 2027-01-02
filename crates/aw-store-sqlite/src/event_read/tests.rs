use super::*;
use aw_store_api::SessionBinding;
use std::path::PathBuf;

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn page<E: std::fmt::Debug>(outcome: EventReadOutcome<E>) -> EventReadPage<E> {
    let EventReadOutcome::Page(page) = outcome else {
        panic!("expected a page, got {outcome:?}")
    };
    page
}

pub(crate) fn agent_changes(
    store: &SessionStore,
    actor: &PrincipalId,
    agent: &str,
    after: EventReadAfter,
) -> EventReadPage {
    let subject =
        aw_tools::event_subject::EventSubject::from_resource_ref(agent, "changed").unwrap();
    page(
        store
            .events_read_page(actor, subject.as_str(), after, 16)
            .unwrap(),
    )
}

/// All authoritative transitions of a fixture Sandbox, including across restart.
pub(crate) fn assert_sandbox_changes(
    store: &SessionStore,
    actor: &PrincipalId,
    sandbox: &str,
    expected: &[(&str, u64)],
) {
    let subject =
        aw_tools::event_subject::EventSubject::from_resource_ref(sandbox, "changed").unwrap();
    let read = |after| {
        page(
            store
                .events_read_page(actor, subject.as_str(), after, 16)
                .unwrap(),
        )
    };
    let start = read(EventReadAfter::Earliest).next;
    let events = read(EventReadAfter::Checkpoint(start)).events;
    assert_eq!(events.len(), expected.len());
    for (index, (event, (aspect, rev))) in events.iter().zip(expected).enumerate() {
        assert_eq!(event.subject, subject.as_str());
        assert_eq!(event.event_rev, index as u64 + 1);
        assert_eq!(
            event.data,
            Some(serde_json::json!({"aspect":aspect,"rev":rev}))
        );
        assert_eq!(event.actor, None);
        assert_eq!(event.turn, None);
    }
}

pub(crate) fn create_agent(
    store: &SessionStore,
    actor: &PrincipalId,
    cwd: &std::path::Path,
) -> String {
    let (session, branch) = store
        .create(
            actor,
            "index source",
            SessionBinding {
                working_directory: cwd.to_owned(),
                tool_root: cwd.to_owned(),
                system_prompt: String::new(),
                profile_hint: "fixture".into(),
                model_hint: "model".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )
        .unwrap();
    agent_owner::canonical_ref(
        &store.connection().unwrap(),
        agent_owner::AgentKey::new(&session.id, &branch.id),
    )
    .unwrap()
}

#[test]
fn checkpoints_replay_retained_pages_across_restart_and_enforce_scope() {
    let dir = Fixture(std::env::temp_dir().join(crate::id("aw-event-checkpoint").unwrap()));
    aw_platform::ensure_private_dir(&dir.0).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let store = SessionStore::open(&dir.0).unwrap();
    let origin = create_agent(&store, &actor, &dir.0);
    let subject =
        aw_tools::event_subject::EventSubject::from_resource_ref(&origin, "#ready").unwrap();
    let payload = serde_json::json!({"ready":["first", "second"]});
    store
        .events_publish(&actor, &origin, "#ready", Some(&payload))
        .unwrap();
    store
        .events_publish(&actor, &origin, "#ready", None)
        .unwrap();
    let read = |store: &SessionStore, after| {
        store
            .events_page_scoped(
                &actor,
                ReadScope::host(&origin),
                subject.as_str(),
                after,
                &mut PageBudget::new(1),
            )
            .unwrap()
    };
    let history = page(read(&store, EventReadAfter::Earliest));
    assert!(history.events.is_empty());
    let future = page(read(&store, EventReadAfter::Now)).next;
    let start = EventReadAfter::Checkpoint(history.next);
    let lost = page(read(&store, start.clone()));
    assert_eq!(lost.events.len(), 1);
    assert_eq!(lost.events[0].data, Some(payload));
    drop(store);

    let reopened = SessionStore::open(&dir.0).unwrap();
    let retried = page(read(&reopened, start.clone()));
    assert_eq!(retried.events, lost.events);
    let next = page(read(&reopened, EventReadAfter::Checkpoint(retried.next)));
    assert_eq!(next.events.len(), 1);
    assert_eq!(next.events[0].data, None);
    assert_ne!(next.events[0].id, retried.events[0].id);
    assert!(page(read(&reopened, EventReadAfter::Checkpoint(next.next)))
        .events
        .is_empty());
    assert!(page(read(&reopened, EventReadAfter::Checkpoint(future)))
        .events
        .is_empty());
    // Native and bound-origin access, and distinct selectors, are separate scopes.
    assert_eq!(
        reopened
            .events_read_page(&actor, subject.as_str(), start.clone(), 1)
            .unwrap(),
        EventReadOutcome::CheckpointStale
    );
    let other =
        aw_tools::event_subject::EventSubject::from_resource_ref(&origin, "#other").unwrap();
    assert_eq!(
        reopened
            .events_page_scoped(
                &actor,
                ReadScope::host(&origin),
                other.as_str(),
                start.clone(),
                &mut PageBudget::new(1)
            )
            .unwrap(),
        EventReadOutcome::CheckpointStale
    );
    assert_eq!(
        read(&reopened, EventReadAfter::Checkpoint("ec1_forged".into())),
        EventReadOutcome::CheckpointStale
    );
    // Restore invalidates old checkpoints even when the database carries its original key.
    {
        let mut c = reopened.connection().unwrap();
        c.execute(
            "UPDATE store_meta SET value=CAST(value AS INTEGER)+1 WHERE key='restore_generation'",
            [],
        )
        .unwrap();
        event_projection::normalize(&mut c).unwrap();
    }
    drop(reopened);
    let restored = SessionStore::open(&dir.0).unwrap();
    assert_eq!(read(&restored, start), EventReadOutcome::CheckpointStale);
}

#[test]
fn typed_event_data_counts_escaped_bytes_before_committing() {
    use aw_agent_core::EventTypeRegistry;
    use serde_json::{json, Value};
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let agent =
        aw_control::AgentRef::new(create_agent(&store, &actor, &std::env::temp_dir())).unwrap();
    let registry = EventTypeRegistry::new();
    let key = registry.register::<Value>("example", "note", 1).unwrap();
    let reader = registry.reader().unwrap();
    let publish =
        |data: &Value| store.events_publish_typed(&reader, &key, &actor, agent.as_str(), data);
    let tail = || StorePos::tail(&store.connection().unwrap()).unwrap();
    let before = tail();
    let quotes = "\"".repeat(2044); // {"v":""} + 4088 escaped bytes
    assert!(matches!(
        publish(&json!({"v": format!("{quotes}x")})),
        Err(Error::Limit("Event data exceeds 4096 bytes"))
    ));
    let nested = (0..8).fold(Value::Null, |v, _| json!({"v":v}));
    assert!(matches!(
        publish(&json!({"v": nested})),
        Err(Error::Limit("Event data nesting exceeds 8 levels"))
    ));
    assert!(matches!(publish(&Value::Null), Err(Error::Denied(_))));
    assert_eq!(tail(), before);
    let exact = json!({"v": quotes});
    publish(&exact).unwrap();
    publish(&nested).unwrap();
    let baseline = page(
        store
            .events_read_typed_page(&reader, &key, &actor, &agent, EventReadAfter::Earliest, 2)
            .unwrap(),
    );
    let rows = page(
        store
            .events_read_typed_page(
                &reader,
                &key,
                &actor,
                &agent,
                EventReadAfter::Checkpoint(baseline.next),
                2,
            )
            .unwrap(),
    );
    assert_eq!(
        rows.events.into_iter().map(|e| e.data).collect::<Vec<_>>(),
        [exact, nested]
    );
}

async fn assert_parked<F: std::future::Future + Send>(wait: std::pin::Pin<&mut F>) {
    tokio::select! { biased;
        _ = wait => panic!("Event read did not park"),
        () = std::future::ready(()) => (),
    }
}

#[tokio::test]
async fn checkpoint_wait_spends_one_scan_budget_across_wakes() {
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("reader").unwrap();
    let agent = create_agent(&store, &actor, &std::env::temp_dir());
    let subject =
        aw_tools::event_subject::EventSubject::from_resource_ref(&agent, "#ready").unwrap();
    let read = |after| store.events_read_page(&actor, subject.as_str(), after, 1);
    let checkpoint = EventReadAfter::Checkpoint;
    let start = checkpoint(page(read(EventReadAfter::Now).unwrap()).next);
    let budget = PageBudget {
        limit: 1,
        scan_left: 2,
    };
    let mut wait = std::pin::pin!(store.wait_for_page(start, 30_000, budget, |after, budget| {
        store.events_page_scoped(
            &actor,
            ReadScope::default(),
            subject.as_str(),
            after,
            budget,
        )
    }));
    assert_parked(wait.as_mut()).await;
    store
        .events_publish(&actor, &agent, "#other", None)
        .unwrap();
    assert_parked(wait.as_mut()).await; // End after one nonmatch
    store
        .events_publish(&actor, &agent, "#other", None)
        .unwrap();
    store
        .events_publish(&actor, &agent, "#ready", None)
        .unwrap();
    let cut = tokio::select! { biased;
        out = wait => page(out.unwrap()),
        () = std::future::ready(()) => panic!("scan limit must return without another wake"),
    };
    assert!(cut.events.is_empty());
    let next = page(read(checkpoint(cut.next)).unwrap());
    assert_eq!(next.events.len(), 1);
    assert_eq!(next.events[0].subject, subject.as_str());
}

#[tokio::test]
async fn typed_wait_ignores_manual_wakes_and_rechecks_the_key_at_timeout() {
    use aw_agent_core::EventTypeRegistry;
    use serde_json::{json, Value};
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("reader").unwrap();
    let agent =
        aw_control::AgentRef::new(create_agent(&store, &actor, &std::env::temp_dir())).unwrap();
    let registry = EventTypeRegistry::new();
    let key = registry.register::<Value>("meter", "count", 1).unwrap();
    let writer = registry.reader().unwrap();
    let mut reader = registry.reader().unwrap();
    let start = EventReadAfter::Checkpoint(
        page(
            store
                .events_read_typed(
                    &mut reader,
                    &key,
                    &actor,
                    &agent,
                    EventReadAfter::Now,
                    1,
                    30_000,
                )
                .await
                .unwrap(),
        )
        .next,
    );
    let found = {
        let mut wait = std::pin::pin!(store.events_read_typed(
            &mut reader,
            &key,
            &actor,
            &agent,
            start.clone(),
            1,
            30_000,
        ));
        assert_parked(wait.as_mut()).await;
        store
            .events_publish(&actor, agent.as_str(), key.event(), Some(&json!({"n":99})))
            .unwrap();
        assert_parked(wait.as_mut()).await;
        store
            .events_publish_typed(&writer, &key, &actor, agent.as_str(), &json!({"n":7}))
            .unwrap();
        tokio::select! { biased;
            out = wait => page(out.unwrap()),
            () = std::future::ready(()) => panic!("typed publication did not wake the read"),
        }
    };
    assert_eq!(found.events.len(), 1);
    assert_eq!(found.events[0].data, json!({"n":7}));
    let fresh = {
        let mut wait = std::pin::pin!(store.events_read_typed(
            &mut reader,
            &key,
            &actor,
            &agent,
            EventReadAfter::Checkpoint(found.next),
            1,
            200,
        ));
        assert_parked(wait.as_mut()).await;
        registry.remove(&key, None).unwrap();
        let fresh = registry.register::<Value>("meter", "count", 1).unwrap();
        // Registry replacement does not signal the Store watch.
        assert!(matches!(
            wait.await,
            Err(Error::Denied("EventType handle is stale"))
        ));
        fresh
    };
    let replay = page(
        store
            .events_read_typed_page(&reader, &fresh, &actor, &agent, start, 1)
            .unwrap(),
    );
    assert_eq!(replay.events, found.events);
}

#[test]
fn typed_pages_replay_only_the_selected_schema_under_current_agent_access() {
    use aw_agent_core::EventTypeRegistry;
    use std::cell::RefCell;

    #[derive(Debug, PartialEq, Serialize)]
    struct Count {
        n: u32,
    }

    type DecodeAction = Box<dyn FnOnce() -> std::result::Result<(), &'static str>>;
    thread_local! {
        static ON_DECODE: RefCell<Option<DecodeAction>> = const { RefCell::new(None) };
    }

    impl<'de> Deserialize<'de> for Count {
        fn deserialize<D: serde::Deserializer<'de>>(de: D) -> std::result::Result<Self, D::Error> {
            #[derive(Deserialize)]
            struct Payload {
                n: u32,
            }
            let Payload { n } = Payload::deserialize(de)?;
            if let Some(action) = ON_DECODE.take() {
                action().map_err(serde::de::Error::custom)?;
            }
            Ok(Self { n })
        }
    }

    let dir = Fixture(std::env::temp_dir().join(crate::id("aw-typed-event-page").unwrap()));
    aw_platform::ensure_private_dir(&dir.0).unwrap();
    let store = SessionStore::open(&dir.0).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let agent = aw_control::AgentRef::new(create_agent(&store, &actor, &dir.0)).unwrap();
    let registry = EventTypeRegistry::new();
    let reader = registry.reader().unwrap();
    let key = registry.register::<Count>("example", "count", 1).unwrap();
    let read = |store: &SessionStore, key: &EventKey<Count>, after| {
        store.events_read_typed_page(&reader, key, &actor, &agent, after, 1)
    };
    let checkpoint = EventReadAfter::Checkpoint;
    let start = checkpoint(page(read(&store, &key, EventReadAfter::Now).unwrap()).next);
    store
        .events_publish(
            &actor,
            agent.as_str(),
            key.event(),
            Some(&serde_json::json!({"n":99})),
        )
        .unwrap();
    store
        .events_publish_typed(&reader, &key, &actor, agent.as_str(), &Count { n: 7 })
        .unwrap();
    // A manual row with a plausible payload neither decodes nor spends the result slot.
    let first = page(read(&store, &key, start.clone()).unwrap());
    assert_eq!(first.events.len(), 1);
    assert_eq!(first.events[0].data.n, 7);
    let subject =
        aw_tools::event_subject::EventSubject::from_resource_ref(agent.as_str(), key.event())
            .unwrap();
    let ordinary = |after| {
        store
            .events_read_page(&actor, subject.as_str(), after, 2)
            .unwrap()
    };
    assert_eq!(ordinary(start.clone()), EventReadOutcome::CheckpointStale);
    let raw_start = checkpoint(page(ordinary(EventReadAfter::Earliest)).next);
    assert_eq!(
        read(&store, &key, raw_start.clone()).unwrap(),
        EventReadOutcome::CheckpointStale
    );
    let raw = page(ordinary(raw_start));
    assert_eq!(raw.events.len(), 2);
    assert_eq!(first.events[0].id, raw.events[1].id);
    let viewer = PrincipalId::new("internal:fixture:typed-page-viewer").unwrap();
    let read_viewer =
        |after| store.events_read_typed_page(&reader, &key, &viewer, &agent, after, 1);
    assert!(matches!(
        read_viewer(EventReadAfter::Now),
        Err(Error::Denied(_))
    ));
    let group = store
        .create_principal_group(&actor, None, "Readers", std::slice::from_ref(&viewer))
        .unwrap();
    let grant = {
        let (store, actor, agent) = (store.clone(), actor.clone(), agent.clone());
        move |allow: bool| {
            store
                .agent_access_set_ref(
                    &actor,
                    agent.as_str(),
                    &group.reference,
                    allow.then_some(crate::AgentPermissions::VIEW_ONLY),
                    store.agent_get(&actor, agent.as_str()).unwrap().rev,
                )
                .unwrap();
        }
    };
    grant(true);
    let viewer_start = checkpoint(page(read_viewer(EventReadAfter::Earliest).unwrap()).next);
    for result in [Ok(()), Err("fixture codec refusal")] {
        let revoke = grant.clone();
        ON_DECODE.set(Some(Box::new(move || {
            revoke(false);
            result
        })));
        assert_eq!(
            read_viewer(viewer_start.clone()).unwrap(),
            EventReadOutcome::AuthorizationUnavailable
        );
        grant(true);
    }
    assert_eq!(
        page(read_viewer(viewer_start).unwrap()).events,
        first.events
    );
    drop(grant);
    drop(store);
    let store = SessionStore::open(&dir.0).unwrap();
    let withdraw = registry.clone();
    let retiring = key.clone();
    ON_DECODE.set(Some(Box::new(move || {
        withdraw.remove(&retiring, None).unwrap();
        Ok(())
    })));
    assert!(matches!(
        read(&store, &key, start.clone()),
        Err(Error::Denied("EventType handle is stale"))
    ));
    let compatible = registry.register::<Count>("example", "count", 1).unwrap();
    assert_eq!(
        page(read(&store, &compatible, start.clone()).unwrap()).events,
        first.events
    );
    let withdraw = registry.clone();
    let retiring = compatible.clone();
    ON_DECODE.set(Some(Box::new(move || {
        withdraw.remove(&retiring, None).unwrap();
        Err("fixture codec refusal")
    })));
    assert!(matches!(
        reader.decode_owned(
            &compatible,
            Some(&compatible.schema()),
            Some(serde_json::json!({"n": 7})),
        ),
        Err(Error::Denied("EventType handle is stale"))
    ));
    let wrong_type = registry.register::<String>("example", "count", 1).unwrap();
    assert!(matches!(
        store.events_read_typed_page(&reader, &wrong_type, &actor, &agent, start.clone(), 1),
        Err(Error::Denied(
            "Event payload does not match registered Rust type"
        ))
    ));
    registry.remove(&wrong_type, None).unwrap();
    let next = registry.register::<Count>("example", "count", 2).unwrap();
    assert_eq!(
        read(&store, &next, start).unwrap(),
        EventReadOutcome::CheckpointStale
    );
}
