use super::*;
use aw_store_api::SessionBinding;
use std::path::PathBuf;

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn page(outcome: EventReadOutcome) -> EventReadPage {
    let EventReadOutcome::Page(page) = outcome else {
        panic!("expected a page, got {outcome:?}")
    };
    page
}

#[test]
fn checkpoints_replay_retained_pages_across_restart_and_enforce_scope() {
    let dir = Fixture(std::env::temp_dir().join(crate::id("aw-event-checkpoint").unwrap()));
    aw_platform::ensure_private_dir(&dir.0).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let store = SessionStore::open(&dir.0).unwrap();
    let (session, branch) = store
        .create(
            &actor,
            "index source",
            SessionBinding {
                working_directory: dir.0.clone(),
                tool_root: dir.0.clone(),
                system_prompt: String::new(),
                profile_hint: "fixture".into(),
                model_hint: "model".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )
        .unwrap();
    let origin = agent_owner::canonical_ref(
        &store.connection().unwrap(),
        agent_owner::AgentKey::new(&session.id, &branch.id),
    )
    .unwrap();
    let subject =
        aw_tools::event_subject::EventSubject::from_resource_ref(&origin, "#ready").unwrap();
    for _ in 0..2 {
        store
            .events_publish(&actor, &origin, "#ready", None)
            .unwrap();
    }
    let read = |store: &SessionStore, after| {
        store
            .events_page_scoped(&actor, Some(&origin), subject.as_str(), after, 1)
            .unwrap()
    };
    let history = page(read(&store, EventReadAfter::Earliest));
    assert!(history.events.is_empty());
    let future = page(read(&store, EventReadAfter::Now)).next;
    let start = EventReadAfter::Checkpoint(history.next);
    let lost = page(read(&store, start.clone()));
    assert_eq!(lost.events.len(), 1);
    drop(store);

    let reopened = SessionStore::open(&dir.0).unwrap();
    let retried = page(read(&reopened, start.clone()));
    assert_eq!(retried.events, lost.events);
    let next = page(read(&reopened, EventReadAfter::Checkpoint(retried.next)));
    assert_eq!(next.events.len(), 1);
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
            .events_page_scoped(&actor, Some(&origin), other.as_str(), start.clone(), 1)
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
