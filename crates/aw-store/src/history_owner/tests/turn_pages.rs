use super::*;
mod disclosure;
mod snapshot;
use crate::JobRootPager;
use aw_agent_core::{AgentExecutionBinding, CancellationToken};
use aw_store_api::SessionBackend as _;
use aw_tools::jobs_list::{JobListPage, JobListRequest};

fn exec(store: &SessionStore, b: &crate::BranchInfo) -> AgentExecutionBinding {
    let key = agent_owner::AgentKey::new(&b.session_id, &b.id);
    AgentExecutionBinding::from_trusted_host(
        agent_owner::canonical_ref(&store.connection().unwrap(), key).unwrap(),
        &b.session_id,
        &b.id,
    )
    .unwrap()
}

fn request(cursor: Option<&str>, limit: usize) -> JobListRequest {
    JobListRequest {
        cursor: cursor.map(str::to_owned),
        limit,
        authority_fingerprint: [7; 32],
    }
}

fn denied(r: Result<JobListPage>) {
    assert!(
        matches!(r, Err(Error::Denied("Turn timeline page unavailable"))),
        "{r:?}"
    );
}

fn expect(page: &JobListPage, agent: &AgentExecutionBinding, turns: &[u64], more: bool) {
    assert_eq!(
        page.items
            .iter()
            .map(|r| r.reference.as_str())
            .collect::<Vec<_>>(),
        turns
            .iter()
            .map(|t| format!("{}/t:{t}", agent.canonical_ref()))
            .collect::<Vec<_>>()
    );
    assert_eq!(page.next_cursor.is_some(), more);
    if more {
        assert_eq!(
            page.next_cursor.as_ref(),
            page.items.last().map(|r| &r.after_cursor)
        );
    }
}

#[tokio::test]
async fn turn_pages_preserve_cut_after_settlement_and_new_native_admissions() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&owner, "native", binding()).unwrap();
    let target = exec(&store, &b);
    let cancel = CancellationToken::new();
    let pager = JobRootPager::new("turns".into()).unwrap();
    let read = |cursor, limit| {
        pager.turn_timeline_page(
            &store,
            &owner,
            &target,
            None,
            request(cursor, limit),
            None,
            &cancel,
        )
    };
    expect(&read(None, 1).unwrap(), &target, &[], false);
    let (_, j) = store.activate(&owner, &s.id, &b.id).unwrap();
    for turn in 1..=3 {
        start_turn(&j, &owner, turn).await;
        finish_turn(&j, &owner, turn).await;
    }
    start_turn(&j, &owner, 4).await;
    let first = read(None, 2).unwrap();
    expect(&first, &target, &[4, 3], true);
    let mid = &first.items[0].after_cursor;
    let token = first.next_cursor.as_deref().unwrap();
    assert_eq!(first.items[0].after_cursor.len(), 112);
    assert_ne!(read(None, 2).unwrap().next_cursor.as_deref(), Some(token));
    finish_turn(&j, &owner, 4).await;
    for turn in 5..=6 {
        start_turn(&j, &owner, turn).await;
        finish_turn(&j, &owner, turn).await;
    }
    let last = read(Some(token), 3).unwrap();
    expect(&last, &target, &[2, 1], false);
    expect(&read(Some(mid), 2).unwrap(), &target, &[3, 2], true);
    expect(
        &read(Some(&last.items[1].after_cursor), 2).unwrap(),
        &target,
        &[],
        false,
    );
    expect(&read(None, 6).unwrap(), &target, &[6, 5, 4, 3, 2, 1], false);

    denied(pager.turn_timeline_page(
        &store,
        &owner,
        &target,
        None,
        JobListRequest {
            authority_fingerprint: [8; 32],
            ..request(Some(token), 2)
        },
        None,
        &cancel,
    ));
    denied(
        JobRootPager::new("turns".into())
            .unwrap()
            .turn_timeline_page(
                &store,
                &owner,
                &target,
                None,
                request(Some(token), 2),
                None,
                &cancel,
            ),
    );
    let mut altered = token.as_bytes().to_vec();
    altered[18] = if altered[18] == b'A' { b'B' } else { b'A' };
    denied(read(Some(std::str::from_utf8(&altered).unwrap()), 1));
    let mut bad_ends = String::from(token);
    bad_ends.push('=');
    denied(read(Some(&bad_ends), 1));
    // An unresolved hint, whether an old non-frontier row or a new
    // post-cut member, makes this anchor unsupported. Never shorten its page.
    for turn in [1, 6] {
        store.connection().unwrap().execute_batch(&format!(
            "CREATE TEMP VIEW commit_log AS SELECT * FROM main.commit_log WHERE NOT (
            kind='branch.advanced' AND json_extract(payload_json,'$.cause_type')='prompt_admitted'
            AND json_extract(payload_json,'$.cause_id') IN (SELECT id FROM runs WHERE turn_id={turn}))"
        )).unwrap();
        denied(read(Some(token), 1));
        store
            .connection()
            .unwrap()
            .execute_batch("DROP VIEW temp.commit_log")
            .unwrap();
    }
    let binding = store.agent_binding(&owner, &s.id, &b.id).unwrap();
    let root = pager
        .page(&store, &owner, &binding, request(None, 1))
        .unwrap();
    denied(read(Some(&root.items[0].after_cursor), 1));
    assert!(pager
        .page(&store, &owner, &binding, request(Some(token), 1))
        .is_err());
    store
        .connection()
        .unwrap()
        .execute(
            "UPDATE store_meta SET value='2' WHERE key='restore_generation'",
            [],
        )
        .unwrap();
    denied(read(Some(token), 1));
    expect(&read(None, 1).unwrap(), &target, &[6], true);
    cancel.cancel();
    assert!(matches!(read(Some(token), 1), Err(Error::Cancelled)));
}

#[tokio::test]
async fn turn_pages_exclude_old_source_history_attached_after_the_cut() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&owner, "source", binding()).unwrap();
    let (_, j) = store.activate(&owner, &s.id, &b.id).unwrap();
    start_turn(&j, &owner, 1).await;
    finish_turn(&j, &owner, 1).await;
    let (d, branch) = store.create(&owner, "destination", binding()).unwrap();
    // Leave a disjoint destination coordinate for later inheritance.
    store
        .connection()
        .unwrap()
        .execute("UPDATE sessions SET next_turn=2 WHERE id=?1", [&d.id])
        .unwrap();
    let (_, cont) = store.activate(&owner, &d.id, &branch.id).unwrap();
    for turn in 2..=3 {
        start_turn(&cont, &owner, turn).await;
        finish_turn(&cont, &owner, turn).await;
    }
    let target = exec(&store, &branch);
    let source = exec(&store, &b);
    let pager = JobRootPager::new("attachment".into()).unwrap();
    let cancel = CancellationToken::new();
    let read = |cursor, limit| {
        pager.turn_timeline_page(
            &store,
            &owner,
            &target,
            None,
            request(cursor, limit),
            None,
            &cancel,
        )
    };
    let first = read(None, 1).unwrap();
    expect(&first, &target, &[3], true);
    {
        let mut c = store.connection().unwrap();
        let tx = c.transaction().unwrap();
        attach_canonical_history_to_existing_agent_in(
            &tx,
            &owner,
            source.canonical_ref(),
            &d.id,
            &branch.id,
            AgentHistoryForkAccess::Private,
        )
        .unwrap();
        tx.commit().unwrap();
    }
    let last = read(first.next_cursor.as_deref(), 2).unwrap();
    expect(&last, &target, &[2], false);
    let fresh = read(None, 2).unwrap();
    expect(&fresh, &target, &[3, 2], true);
    expect(
        &read(fresh.next_cursor.as_deref(), 1).unwrap(),
        &target,
        &[1],
        false,
    );
    // Simulate losing *both* the prefix pointer and its event. Fresh coverage
    // looks complete; the old frontier still exists, but dropping its tail
    // would be false EOF. The original full-membership commitment must match.
    {
        let c = store.connection().unwrap();
        let (base,grant):(String,String)=c.query_row("SELECT history_base_id,history_grant_id FROM agent_state_current WHERE session_id=?1",[&d.id],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        c.execute("UPDATE agent_state_current SET history_base_id=NULL,history_grant_id=NULL WHERE session_id=?1",[&d.id]).unwrap();
        c.execute_batch("CREATE TEMP VIEW commit_log AS SELECT * FROM main.commit_log WHERE kind<>'agent.history_inherited'").unwrap();
        drop(c);
        expect(&read(None, 2).unwrap(), &target, &[3, 2], false);
        denied(read(fresh.next_cursor.as_deref(), 1));
        let c = store.connection().unwrap();
        c.execute_batch("DROP VIEW temp.commit_log").unwrap();
        c.execute("UPDATE agent_state_current SET history_base_id=?2,history_grant_id=?3 WHERE session_id=?1",params![d.id,base,grant]).unwrap();
    }
    // A later local prompt reusing the inherited ordinal cannot replace it.
    store
        .connection()
        .unwrap()
        .execute("UPDATE sessions SET next_turn=1 WHERE id=?1", [&d.id])
        .unwrap();
    start_turn(&cont, &owner, 1).await;
    denied(read(fresh.next_cursor.as_deref(), 1));
}

#[tokio::test]
async fn turn_pages_routed_seal_does_not_use_live_source_view_or_survive_group_regrant() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let reader = PrincipalId::new("sealed-reader").unwrap();
    let group = store
        .create_principal_group(&owner, None, "readers", std::slice::from_ref(&reader))
        .unwrap();
    let (s, b) = store.create(&owner, "source", binding()).unwrap();
    let (_, j) = store.activate(&owner, &s.id, &b.id).unwrap();
    for turn in 1..=3 {
        start_turn(&j, &owner, turn).await;
        finish_turn(&j, &owner, turn).await;
    }
    let (_, fork) = store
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
    let (_, caller_branch) = store.create(&reader, "observer", binding()).unwrap();
    let target = exec(&store, &fork);
    let source = exec(&store, &b);
    let caller = exec(&store, &caller_branch);
    let pager = JobRootPager::new("route".into()).unwrap();
    let cancel = CancellationToken::new();
    let read = |cursor, route| {
        pager.turn_timeline_page(
            &store,
            &reader,
            &caller,
            Some((&target, route, 1)),
            request(cursor, 1),
            Some(1),
            &cancel,
        )
    };
    denied(pager.turn_timeline_page(
        &store,
        &reader,
        &caller,
        Some((&source, [1; 32], 1)),
        request(None, 1),
        Some(1),
        &cancel,
    ));
    // The reader never gets source View, answer or attribution just to
    // identify a coordinate on the destination.
    store.connection().unwrap().execute_batch("CREATE TEMP VIEW nodes AS
        SELECT seq,id,session_id,parent_id,kind,created_at,json('not-json') AS actor,
        json_object('id',json_extract(payload,'$.id'),'turn_id',json_extract(payload,'$.turn_id')) AS payload
        FROM main.nodes").unwrap();
    let first = read(None, [1; 32]).unwrap();
    expect(&first, &target, &[3], true);
    let token = first.next_cursor.as_deref();
    expect(&read(token, [1; 32]).unwrap(), &target, &[2], true);
    store
        .connection()
        .unwrap()
        .execute_batch("DROP VIEW temp.nodes")
        .unwrap();
    denied(read(token, [2; 32]));
    denied(pager.turn_timeline_page(
        &store,
        &reader,
        &caller,
        Some((&target, [1; 32], 2)),
        request(token, 1),
        Some(1),
        &cancel,
    ));
    denied(pager.turn_timeline_page(
        &store,
        &reader,
        &target,
        None,
        request(token, 1),
        None,
        &cancel,
    ));
    denied(pager.turn_timeline_page(
        &store,
        &owner,
        &caller,
        Some((&target, [1; 32], 1)),
        request(token, 1),
        Some(1),
        &cancel,
    ));
    denied(pager.turn_timeline_page(
        &store,
        &reader,
        &caller,
        Some((&target, [1; 32], 1)),
        request(token, 1),
        None,
        &cancel,
    ));
    let edit = |users: &[PrincipalId], rev| {
        store
            .edit_principal_group(
                &owner,
                Some(&group.domain_handle),
                &group.principal_handle,
                None,
                Some(users),
                rev,
            )
            .unwrap()
            .rev
    };
    let rev = edit(&[], group.rev);
    denied(read(token, [1; 32]));
    edit(std::slice::from_ref(&reader), rev);
    denied(read(token, [1; 32]));
    expect(&read(None, [1; 32]).unwrap(), &target, &[3], true);
}

#[tokio::test]
async fn turn_pages_budget_overflow_is_not_end_of_timeline() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&owner, "bounded", binding()).unwrap();
    let (_, j) = store.activate(&owner, &s.id, &b.id).unwrap();
    for turn in 1..=2 {
        start_turn(&j, &owner, turn).await;
        finish_turn(&j, &owner, turn).await;
    }
    let target = exec(&store, &b);
    let pager = JobRootPager::new("budget".into()).unwrap();
    let cancel = CancellationToken::new();
    let read = |cursor| {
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
    let first = read(None).unwrap();
    expect(&first, &target, &[2], true);
    // Changes outside candidate windows are irrelevant. Dense in-scope events,
    // even after the cut, can exhaust current completeness verification.
    store.connection().unwrap().execute("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<8193)
        INSERT INTO commit_log(event_id,store_id,tx_id,kind,entity_type,entity_id,schema_version,payload_json,created_at)
        SELECT 'page-noise-'||x,(SELECT value FROM store_meta WHERE key='store_id'),'noise','fixture.note',
        'branch',?1,1,'{}',0 FROM n",[&b.id]).unwrap();
    denied(read(first.next_cursor.as_deref()));
    denied(read(None));
}

#[tokio::test]
async fn private_child_turn_pages_require_the_original_publication_on_every_page() {
    let store = SessionStore::in_memory().unwrap();
    let viewer = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&viewer, "parent", binding()).unwrap();
    let parent = exec(&store, &b);
    let origin = parent.canonical_ref();
    let context = crate::AgentCreateContext {
        current_project_ref: store.agent_get(&viewer, origin).unwrap().project_ref,
        current_agent_ref: Some(origin.into()),
        binding: s.binding,
        auto_sandbox_ref: None,
        request_id: None,
        execution_site: "local".into(),
    };
    let key: aw_control::OperationKey = "create".parse().unwrap();
    let created = store
        .host_agent_create(&viewer, origin, key.as_str(), &context, Default::default())
        .unwrap();
    let child = store
        .agent_execution_binding(&viewer, &created.canonical_ref)
        .unwrap();
    let (_, journal) = store
        .activate(&viewer, child.session_id(), child.branch_id())
        .unwrap();
    for turn in 1..=2 {
        start_turn(&journal, &viewer, turn).await;
        finish_turn(&journal, &viewer, turn).await;
    }

    let cancel = CancellationToken::new();
    let pager = JobRootPager::new("child-timeline".into()).unwrap();
    let route = (&child, [9; 32], 1);
    let selected = |cursor: Option<&str>| {
        pager.private_child_turn_timeline_page(
            &store,
            &viewer,
            &parent,
            route,
            &key,
            request(cursor, 1),
            1,
            &cancel,
        )
    };
    let routed = |cursor: Option<&str>| {
        pager.turn_timeline_page(
            &store,
            &viewer,
            &parent,
            Some(route),
            request(cursor, 1),
            Some(1),
            &cancel,
        )
    };
    let first = selected(None).unwrap();
    expect(&first, &child, &[2], true);
    let next = first.next_cursor.as_deref();
    expect(&selected(next).unwrap(), &child, &[1], false);
    denied(routed(next));
    denied(selected(routed(None).unwrap().next_cursor.as_deref()));

    // Retain a usable live route and Turn membership while hiding only the
    // original operation locator. An existing selection or cursor proves neither.
    store.connection().unwrap().execute_batch(
        "CREATE TEMP VIEW audit AS SELECT * FROM main.audit WHERE action != 'actor.host.operation'"
    ).unwrap();
    expect(&routed(None).unwrap(), &child, &[2], true);
    denied(selected(None));
    denied(selected(next));
}
