//! Typed Store metadata, never a host Jobs invocation.
use super::*;
use crate::{
    TurnStatus, TurnTimelinePage,
    TurnTimelineStatus::{Inherited, Local},
};

fn unavailable(r: Result<TurnTimelinePage>) {
    assert!(
        matches!(r, Err(Error::Denied("Turn timeline page unavailable"))),
        "{r:?}"
    );
}

#[tokio::test]
async fn snapshot_settlement_keeps_cut_but_refreshes_fields_and_agent_revision() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&owner, "snapshot", binding()).unwrap();
    let target = exec(&store, &b);
    let pager = JobRootPager::new("metadata".into()).unwrap();
    let cancel = CancellationToken::new();
    let read = |cursor, limit| {
        pager.turn_timeline_snapshot(
            &store,
            &owner,
            &target,
            None,
            request(cursor, limit),
            None,
            &cancel,
        )
    };
    let refs = |cursor| {
        pager.turn_timeline_page(
            &store,
            &owner,
            &target,
            None,
            request(cursor, 1),
            None,
            &cancel,
        )
    };
    let empty = read(None, 1).unwrap();
    assert!(empty.items.is_empty() && empty.next_cursor.is_none());
    let (_, j) = store.activate(&owner, &s.id, &b.id).unwrap();
    start_turn(&j, &owner, 1).await;
    finish_turn(&j, &owner, 1).await;
    start_turn(&j, &owner, 2).await;
    let first = read(None, 1).unwrap();
    let row = &first.items[0];
    assert_eq!(row.reference, format!("{}/t:2", target.canonical_ref()));
    assert_eq!(
        row.rev,
        store.agent_public_revision(&owner, &s.id, &b.id).unwrap()
    );
    assert_eq!(row.status, Local(TurnStatus::Running));
    assert!(row.fact.is_none());
    let token = first.next_cursor.as_deref();
    assert_eq!(token, Some(row.after_cursor.as_str()));
    assert_eq!(row.after_cursor.len(), 112);
    denied(refs(token));
    let ref_page = refs(None).unwrap();
    unavailable(read(ref_page.next_cursor.as_deref(), 1));
    finish_turn(&j, &owner, 2).await;
    start_turn(&j, &owner, 3).await;
    let last = read(token, 3).unwrap();
    assert!(last.next_cursor.is_none());
    assert_eq!(last.items.len(), 1);
    let prev = &last.items[0];
    assert_eq!(prev.reference, format!("{}/t:1", target.canonical_ref()));
    assert_eq!(
        prev.rev,
        store.agent_public_revision(&owner, &s.id, &b.id).unwrap()
    );
    assert!(prev.rev > row.rev);
    assert_eq!(
        prev.fact.as_ref().unwrap(),
        &store
            .committed_turn_fact(&owner, target.canonical_ref(), &prev.reference)
            .unwrap()
    );
    // A status/fact read succeeds with answers unavailable to the Get owner.
    store.connection().unwrap().execute_batch("CREATE TEMP VIEW nodes AS SELECT seq,id,session_id,parent_id,kind,created_at,actor,
        json_object('id',json_extract(payload,'$.id'),'turn_id',json_extract(payload,'$.turn_id')) AS payload FROM main.nodes").unwrap();
    let fresh = read(None, 3).unwrap();
    assert_eq!(fresh.items.len(), 3);
    assert_eq!(fresh.items[0].status, Local(TurnStatus::Running));
    assert_eq!(fresh.items[1].status, Local(TurnStatus::Completed));
    assert_eq!(fresh.items[1].reference, row.reference);
    assert!(fresh.items[1].fact.as_ref().unwrap().provenance.is_some());
    assert!(store
        .agent_turn_get(&owner, target.canonical_ref(), &row.reference)
        .is_err());
    cancel.cancel();
    assert!(matches!(read(token, 1), Err(Error::Cancelled)));
}

#[tokio::test]
async fn snapshot_retains_settled_result_before_attachment_without_repairing_it() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&owner, "pending", binding()).unwrap();
    let target = exec(&store, &b);
    let (_, j) = store.activate(&owner, &s.id, &b.id).unwrap();
    start_turn(&j, &owner, 1).await;
    store.connection().unwrap().execute_batch("CREATE TEMP TRIGGER hold_attachment BEFORE UPDATE ON main.branches
        WHEN OLD.active_run IS NOT NULL AND NEW.active_run IS NULL BEGIN SELECT RAISE(ABORT,'hold attachment'); END").unwrap();
    let result = j
        .finish(
            Turn {
                id: 1,
                prompt: "seed".into(),
                answer: String::new(),
                model: "fixture".into(),
                profile: "fixture".into(),
                outcome: Outcome::Cancelled,
                meta: None,
                error: None,
                actor: Some(owner.clone()),
                tool_records: vec![],
                invocations: vec![],
                context_messages: vec![],
                needs_reconciliation: false,
            }
            .into(),
        )
        .await;
    assert!(result.is_err());
    let reference = format!("{}/t:1", target.canonical_ref());
    let before = store
        .agent_turn_get(&owner, target.canonical_ref(), &reference)
        .unwrap()
        .unwrap();
    assert_eq!(before.attachment, crate::TurnAttachment::Pending);
    let row = JobRootPager::new("pending".into())
        .unwrap()
        .turn_timeline_snapshot(
            &store,
            &owner,
            &target,
            None,
            request(None, 1),
            None,
            &CancellationToken::new(),
        )
        .unwrap()
        .items
        .remove(0);
    assert_eq!(row.status, Local(TurnStatus::Cancelled));
    assert_eq!(row.reference, reference);
    assert_eq!(
        row.fact.unwrap(),
        store
            .committed_turn_fact(&owner, target.canonical_ref(), &reference)
            .unwrap()
    );
    assert_eq!(
        store
            .agent_turn_get(&owner, target.canonical_ref(), &reference)
            .unwrap()
            .unwrap(),
        before
    );
    assert!(store.branches(&owner, &s.id).unwrap()[0]
        .active_run
        .is_some());
}

#[tokio::test]
async fn snapshot_sealed_outcome_and_fact_do_not_disclose_unauthorized_source() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let viewer = PrincipalId::new("reader").unwrap();
    let group = store
        .create_principal_group(&owner, None, "readers", std::slice::from_ref(&viewer))
        .unwrap();
    let (s, b) = store.create(&owner, "source", binding()).unwrap();
    let source = exec(&store, &b);
    let (_, j) = store.activate(&owner, &s.id, &b.id).unwrap();
    for turn in 1..=2 {
        start_turn(&j, &owner, turn).await;
        finish_turn(&j, &owner, turn).await;
    }
    let (d, branch) = store
        .create_agent_from_agent_history(
            &owner,
            &s.id,
            &b.id,
            "fork",
            binding(),
            AgentHistoryForkAccess::Custom(vec![crate::AgentCreateAccessGrant {
                principal: group.reference.clone(),
                permissions: crate::AgentPermissions::VIEW_ONLY,
            }]),
        )
        .unwrap();
    let (_, cb) = store.create(&viewer, "observer", binding()).unwrap();
    let caller = exec(&store, &cb);
    let dest = exec(&store, &branch);
    let pager = JobRootPager::new("attribution".into()).unwrap();
    let cancel = CancellationToken::new();
    let read = |cursor, route| {
        pager.turn_timeline_snapshot(
            &store,
            &viewer,
            &caller,
            Some((&dest, route, 1)),
            request(cursor, 1),
            Some(1),
            &cancel,
        )
    };
    let original = store
        .committed_turn_fact(
            &owner,
            source.canonical_ref(),
            &format!("{}/t:1", source.canonical_ref()),
        )
        .unwrap();
    let first = read(None, [4; 32]).unwrap();
    let token = first.next_cursor.as_deref();
    unavailable(read(token, [5; 32]));
    let second = || read(token, [4; 32]).map(|mut p| p.items.remove(0));
    let check_hidden = || {
        let row = second().unwrap();
        assert_eq!(row.reference, format!("{}/t:1", dest.canonical_ref()));
        assert_eq!(
            row.rev,
            store
                .agent_public_revision(&viewer, &d.id, &branch.id)
                .unwrap()
        );
        assert_eq!(row.status, Inherited(Outcome::Completed));
        let fact = row.fact.unwrap();
        assert!(fact.inherited);
        assert_eq!(fact.turn_ref, row.reference);
        assert_eq!(fact.history_fact_id, original.history_fact_id);
        assert!(fact.provenance.is_none());
    };
    // Result metadata only. Even selecting actor/created_at would fail.
    store.connection().unwrap().execute_batch("CREATE TEMP VIEW nodes AS SELECT seq,id,session_id,parent_id,kind,json('not-json') AS actor,
        json('not-json') AS created_at,json_object('id',json_extract(payload,'$.id'),'outcome',json_extract(payload,'$.outcome'),
        'turn_id',json_extract(payload,'$.turn_id')) AS payload FROM main.nodes").unwrap();
    check_hidden();
    store
        .connection()
        .unwrap()
        .execute_batch("DROP VIEW temp.nodes")
        .unwrap();
    // Malformed history metadata on the second selected row is private;
    // do not return the first row or silently substitute the source run state.
    store.connection().unwrap().execute_batch("CREATE TEMP VIEW nodes AS SELECT seq,id,session_id,parent_id,kind,created_at,actor,
        CASE WHEN kind='turn' AND json_extract(payload,'$.id')=1 THEN json_set(payload,'$.outcome',json_object('failed',NULL)) ELSE payload END AS payload
        FROM main.nodes").unwrap();
    unavailable(pager.turn_timeline_snapshot(
        &store,
        &viewer,
        &caller,
        Some((&dest, [4; 32], 1)),
        request(None, 2),
        Some(1),
        &cancel,
    ));
    store
        .connection()
        .unwrap()
        .execute_batch("DROP VIEW temp.nodes")
        .unwrap();
    let rev = store.agent_public_revision(&owner, &s.id, &b.id).unwrap();
    store
        .set_agent_collaboration_access(
            &owner,
            &s.id,
            &b.id,
            &viewer,
            crate::SessionParticipationPermissions {
                view: true,
                ..Default::default()
            },
            rev,
        )
        .unwrap();
    check_hidden(); // source View without the original node grant
    store.grant(&owner, &s.id, &viewer, Some(false)).unwrap();
    assert_eq!(
        second().unwrap().fact.unwrap().provenance,
        original.provenance
    );
    store.grant(&owner, &s.id, &viewer, None).unwrap();
    check_hidden();
    let rev = store
        .edit_principal_group(
            &owner,
            Some(&group.domain_handle),
            &group.principal_handle,
            None,
            Some(&[]),
            group.rev,
        )
        .unwrap()
        .rev;
    unavailable(read(token, [4; 32]));
    store
        .edit_principal_group(
            &owner,
            Some(&group.domain_handle),
            &group.principal_handle,
            None,
            Some(std::slice::from_ref(&viewer)),
            rev,
        )
        .unwrap();
    unavailable(read(token, [4; 32]));
    assert!(read(None, [4; 32]).is_ok());
}

#[cfg(unix)]
#[tokio::test]
async fn snapshot_held_reader_sees_one_settlement_and_forks_only_inherit_outcomes() {
    use crate::{
        history_owner::turn_order::{timeline_in, TimelineCut},
        store_scope::StoreId,
    };
    use std::os::unix::fs::DirBuilderExt;
    struct PrivateDir(PathBuf);
    impl Drop for PrivateDir {
        fn drop(&mut self) {
            for file in [
                "sessions.sqlite3-shm",
                "sessions.sqlite3-wal",
                "sessions.sqlite3",
                "owner.lock",
            ] {
                let _ = std::fs::remove_file(self.0.join(file));
            }
            let _ = std::fs::remove_dir(&self.0);
        }
    }
    let path = std::env::temp_dir().join(id("aw-turn-fields").unwrap());
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .unwrap();
    let dir = PrivateDir(path);
    let owner = PrincipalId::new("local").unwrap();
    let store = SessionStore::open(&dir.0).unwrap();
    let (s, b) = store.create(&owner, "journal", binding()).unwrap();
    let target = exec(&store, &b);
    let (_, j) = store.activate(&owner, &s.id, &b.id).unwrap();
    start_turn(&j, &owner, 1).await;
    let key = agent_owner::AgentKey::new(&s.id, &b.id);
    let mut reader = Connection::open_with_flags(
        dir.0.join("sessions.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let tx = reader.transaction().unwrap();
    crate::turn_observation::authorize_read_in(
        &tx,
        &owner,
        target.canonical_ref(),
        target.canonical_ref(),
    )
    .unwrap();
    let order = timeline_in(
        &tx,
        &owner,
        key,
        target.canonical_ref(),
        TimelineCut::FirstPage,
        &|| Ok(()),
    )
    .unwrap();
    finish_turn(&j, &owner, 1).await;
    start_turn(&j, &owner, 2).await;
    // These are the exact field projections used by the pager. The row can
    // only project on the connection and for the viewer that proved it.
    assert_eq!(order.rows.len(), 1);
    let fields = order.rows[0]
        .fields_in(&StoreId::load(&tx).unwrap(), false)
        .unwrap();
    assert_eq!(
        (fields.status, fields.fact),
        (Local(TurnStatus::Running), None)
    );
    let old_rev = agent_owner::revision(&tx, key).unwrap();
    drop(order);
    tx.commit().unwrap();
    drop(reader);
    let page = JobRootPager::new("first-owner".into())
        .unwrap()
        .turn_timeline_snapshot(
            &store,
            &owner,
            &target,
            None,
            request(None, 2),
            None,
            &CancellationToken::new(),
        )
        .unwrap();
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.items[0].status, Local(TurnStatus::Running));
    assert_eq!(page.items[1].status, Local(TurnStatus::Completed));
    assert!(page.items[1].fact.is_some() && page.items[1].rev > old_rev);
    // Exclusive owner restart settles the outstanding run as interrupted;
    // the immutable history node records Failed, not a new local interruption.
    drop(j);
    drop(store);
    let store = SessionStore::open(&dir.0).unwrap();
    let head = store
        .branches(&owner, &s.id)
        .unwrap()
        .into_iter()
        .find(|r| r.id == b.id)
        .unwrap()
        .head;
    let legacy = store.fork(&owner, &s.id, "legacy", &head).unwrap();
    let (dest, seal) = store
        .create_agent_from_agent_history(
            &owner,
            &s.id,
            &legacy.id,
            "nested",
            binding(),
            AgentHistoryForkAccess::Private,
        )
        .unwrap();
    let pager = JobRootPager::new("second-owner".into()).unwrap();
    let read = |agent: &AgentExecutionBinding| {
        pager
            .turn_timeline_snapshot(
                &store,
                &owner,
                agent,
                None,
                request(None, 2),
                None,
                &CancellationToken::new(),
            )
            .unwrap()
            .items
            .remove(0)
    };
    let local = read(&target);
    assert_eq!(local.status, Local(TurnStatus::Interrupted));
    let original = local.fact.unwrap();
    for (session, branch) in [(&s, &legacy), (&dest, &seal)] {
        let agent = exec(&store, branch);
        let row = read(&agent);
        assert_eq!(row.status, Inherited(Outcome::Failed));
        assert_eq!(row.reference, format!("{}/t:2", agent.canonical_ref()));
        assert_eq!(
            row.rev,
            store
                .agent_public_revision(&owner, &session.id, &branch.id)
                .unwrap()
        );
        let fact = row.fact.unwrap();
        assert!(fact.inherited);
        assert_eq!(fact.history_fact_id, original.history_fact_id);
        assert_eq!(fact.provenance, original.provenance);
    }
}
