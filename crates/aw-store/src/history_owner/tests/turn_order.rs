use super::*;
use aw_agent_core::CancellationToken;

fn reference(store: &SessionStore, b: &crate::BranchInfo) -> String {
    agent_owner::canonical_ref(
        &store.connection().unwrap(),
        agent_owner::AgentKey::new(&b.session_id, &b.id),
    )
    .unwrap()
}
fn order(store: &SessionStore, actor: &PrincipalId, target: &str) -> Result<Vec<String>> {
    store.turn_timeline_order(actor, target, target, &CancellationToken::new())
}
fn refs(target: &str, turns: &[u64]) -> Vec<String> {
    turns
        .iter()
        .map(|turn| format!("{target}/t:{turn}"))
        .collect()
}
fn unavailable(result: Result<Vec<String>>) {
    assert!(
        matches!(
            result,
            Err(Error::Denied("Turn timeline order unavailable"))
        ),
        "{result:?}"
    );
}

#[tokio::test]
async fn turn_order_merges_exact_fork_members_by_admission_not_ordinal() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let (s, main) = store.create(&owner, "main", binding()).unwrap();
    let main_ref = reference(&store, &main);
    assert!(order(&store, &owner, &main_ref).unwrap().is_empty());
    let (_, one) = store.activate(&owner, &s.id, &main.id).unwrap();
    start_turn(&one, &owner, 1).await;
    assert_eq!(
        order(&store, &owner, &main_ref).unwrap(),
        refs(&main_ref, &[1])
    );
    finish_turn(&one, &owner, 1).await;
    let legacy = store
        .fork(&owner, &s.id, "prefix", &one.branch().unwrap().head)
        .unwrap();
    start_turn(&one, &owner, 2).await;
    finish_turn(&one, &owner, 2).await;
    let (_, three) = store.activate(&owner, &s.id, &legacy.id).unwrap();
    start_turn(&three, &owner, 3).await;
    finish_turn(&three, &owner, 3).await;
    let legacy_ref = reference(&store, &legacy);
    assert_eq!(
        order(&store, &owner, &legacy_ref).unwrap(),
        refs(&legacy_ref, &[3, 1])
    );
    let (d, fork) = store
        .create_agent_from_agent_history(
            &owner,
            &s.id,
            &legacy.id,
            "mixed",
            binding(),
            AgentHistoryForkAccess::Private,
        )
        .unwrap();
    let dest = reference(&store, &fork);
    assert_eq!(order(&store, &owner, &dest).unwrap(), refs(&dest, &[3, 1]));
    let (_, extension) = store.activate(&owner, &d.id, &fork.id).unwrap();
    // A disjoint, out-of-order allocator value demonstrates that ordering is
    // by admission, not a sort of coordinates. No imported ordinal collision.
    store
        .connection()
        .unwrap()
        .execute("UPDATE sessions SET next_turn=2 WHERE id=?1", [&d.id])
        .unwrap();
    start_turn(&extension, &owner, 2).await;
    assert_eq!(
        order(&store, &owner, &dest).unwrap(),
        refs(&dest, &[2, 3, 1])
    );
    finish_turn(&extension, &owner, 2).await;
    store
        .connection()
        .unwrap()
        .execute("UPDATE sessions SET next_turn=4 WHERE id=?1", [&d.id])
        .unwrap();
    let (_, nested) = store
        .create_agent_from_agent_history(
            &owner,
            &d.id,
            &fork.id,
            "second seal",
            binding(),
            AgentHistoryForkAccess::Private,
        )
        .unwrap();
    let nested_ref = reference(&store, &nested);
    start_turn(&one, &owner, 4).await;
    assert_eq!(
        order(&store, &owner, &nested_ref).unwrap(),
        refs(&nested_ref, &[2, 3, 1])
    );
    assert_eq!(
        order(&store, &owner, &main_ref).unwrap(),
        refs(&main_ref, &[4, 2, 1])
    );
    assert!(store
        .turn_timeline_order(
            &owner,
            &dest,
            &format!("{dest}/t:1"),
            &CancellationToken::new()
        )
        .is_err());
}

#[tokio::test]
async fn turn_order_never_truncates_history_only_or_unproved_members() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&owner, "source", binding()).unwrap();
    let (_, j) = store.activate(&owner, &s.id, &b.id).unwrap();
    start_turn(&j, &owner, 1).await;
    finish_turn(&j, &owner, 1).await;
    let archive = store.export_jsonl(&owner, &s.id).unwrap();
    let (d, copy) = store.import_jsonl(&owner, &archive, binding()).unwrap();
    let target = reference(&store, &copy);
    let (_, cont) = store.activate(&owner, &d.id, &copy.id).unwrap();
    cont.acknowledge("reviewed".into()).await.unwrap();
    start_turn(&cont, &owner, 2).await;
    finish_turn(&cont, &owner, 2).await;
    unavailable(order(&store, &owner, &target)); // not just native Turn 2

    let native = reference(&store, &b);
    // Emulate a retained migrated attempt with no native admission commit.
    store
        .connection()
        .unwrap()
        .execute_batch(
            "CREATE TEMP VIEW commit_log AS SELECT * FROM main.commit_log
        WHERE kind<>'llm.attempt_admitted'",
        )
        .unwrap();
    unavailable(order(&store, &owner, &native));
    store
        .connection()
        .unwrap()
        .execute_batch("DROP VIEW temp.commit_log")
        .unwrap();
    assert_eq!(order(&store, &owner, &native).unwrap(), refs(&native, &[1]));
    for field in ["source_writer_epoch", "source_revision", "source_head"] {
        let c = store.connection().unwrap();
        c.execute_batch(&format!("CREATE TEMP VIEW commit_log AS
            SELECT seq,store_id,tx_id,kind,entity_id,entity_type,
              CASE WHEN kind='llm.attempt_admitted' THEN json_set(payload_json,'$.{field}',-1) ELSE payload_json END AS payload_json
            FROM main.commit_log")).unwrap();
        drop(c);
        unavailable(order(&store, &owner, &native));
        store
            .connection()
            .unwrap()
            .execute_batch("DROP VIEW temp.commit_log")
            .unwrap();
    }
    store.connection().unwrap().execute("INSERT INTO commit_log(event_id,store_id,tx_id,kind,entity_type,entity_id,actor,schema_version,payload_json,created_at)
        SELECT 'extra-hint',store_id,'unpaired',kind,entity_type,entity_id,actor,schema_version,payload_json,created_at
        FROM commit_log WHERE entity_type='branch' AND entity_id=?1 AND json_extract(payload_json,'$.cause_type')='prompt_admitted'",
        [&b.id]).unwrap();
    unavailable(order(&store, &owner, &native));
}

#[tokio::test]
async fn turn_order_checks_empty_and_nonempty_seals_under_current_authority() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let reader = PrincipalId::new("prefix-only").unwrap();
    let group = store
        .create_principal_group(
            &owner,
            None,
            "timeline readers",
            std::slice::from_ref(&reader),
        )
        .unwrap();
    let (s, b) = store.create(&owner, "source", binding()).unwrap();
    let fork = |title| {
        store
            .create_agent_from_agent_history(
                &owner,
                &s.id,
                &b.id,
                title,
                binding(),
                AgentHistoryForkAccess::Custom(vec![crate::AgentCreateAccessGrant {
                    principal: group.reference.clone(),
                    permissions: crate::AgentPermissions::VIEW_ONLY,
                }]),
            )
            .unwrap()
    };
    let (empty, eb) = fork("empty");
    let e = reference(&store, &eb);
    assert!(order(&store, &reader, &e).unwrap().is_empty());
    // Empty is a disclosure too. Active Agent ACL alone cannot prove it.
    store
        .connection()
        .unwrap()
        .execute_batch(
            "CREATE TEMP VIEW history_grants AS SELECT * FROM main.history_grants WHERE 0",
        )
        .unwrap();
    unavailable(order(&store, &reader, &e));
    store
        .connection()
        .unwrap()
        .execute_batch("DROP VIEW temp.history_grants")
        .unwrap();
    let (_, j) = store.activate(&owner, &s.id, &b.id).unwrap();
    start_turn(&j, &owner, 1).await;
    finish_turn(&j, &owner, 1).await;
    let (_, db) = fork("one");
    let dest = reference(&store, &db);
    let src = reference(&store, &b);
    store.connection().unwrap().execute_batch("CREATE TEMP VIEW commit_log AS SELECT * FROM main.commit_log WHERE kind<>'agent.history_inherited'").unwrap();
    unavailable(order(&store, &reader, &dest));
    store
        .connection()
        .unwrap()
        .execute_batch("DROP VIEW temp.commit_log")
        .unwrap();
    unavailable(order(&store, &reader, &src));
    assert_eq!(order(&store, &reader, &dest).unwrap(), refs(&dest, &[1]));
    unavailable(store.turn_timeline_order(&reader, &src, &dest, &CancellationToken::new()));
    // Keep only the ordinal fields in SQL. Neither read original attribution
    // on a sealed reader's behalf nor collect result payloads to sort by them.
    store.connection().unwrap().execute_batch("CREATE TEMP VIEW nodes AS
        SELECT seq,id,session_id,parent_id,kind,created_at,json('not-json') AS actor,
            json_object('id',json_extract(payload,'$.id'),'turn_id',json_extract(payload,'$.turn_id')) AS payload
        FROM main.nodes").unwrap();
    assert_eq!(order(&store, &reader, &dest).unwrap(), refs(&dest, &[1]));
    assert!(store
        .agent_turn_get(&owner, &src, &format!("{src}/t:1"))
        .is_err());
    store
        .connection()
        .unwrap()
        .execute_batch("DROP VIEW temp.nodes")
        .unwrap();
    store
        .edit_principal_group(
            &owner,
            Some(&group.domain_handle),
            &group.principal_handle,
            None,
            Some(&[]),
            group.rev,
        )
        .unwrap();
    unavailable(order(&store, &reader, &dest));
    assert_eq!(order(&store, &owner, &dest).unwrap(), refs(&dest, &[1]));
    store.connection().unwrap().execute("UPDATE agent_state_current SET history_base_id=NULL,history_grant_id=NULL WHERE session_id=?1",[&empty.id]).unwrap();
    unavailable(order(&store, &owner, &e)); // even a lost empty prefix is not EOF
}

#[cfg(unix)]
#[tokio::test]
async fn turn_order_snapshot_excludes_late_inheritance_and_admission() {
    use std::os::unix::fs::DirBuilderExt;
    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let path = std::env::temp_dir().join(id("aw-turn-order").unwrap());
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .unwrap();
    let tmp = Temp(path);
    let store = SessionStore::open(&tmp.0).unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&owner, "source", binding()).unwrap();
    let (_, j) = store.activate(&owner, &s.id, &b.id).unwrap();
    start_turn(&j, &owner, 1).await;
    finish_turn(&j, &owner, 1).await;
    let src = reference(&store, &b);
    let (d, branch) = store.create(&owner, "destination", binding()).unwrap();
    let dest = reference(&store, &branch);
    let mut reader = Connection::open_with_flags(
        tmp.0.join("sessions.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let snapshot = reader.transaction().unwrap();
    let h = crate::store_scope::StorePos::tail(&snapshot).unwrap();
    {
        let mut c = store.connection().unwrap();
        let tx = c.transaction().unwrap();
        attach_canonical_history_to_existing_agent_in(
            &tx,
            &owner,
            &src,
            &d.id,
            &branch.id,
            AgentHistoryForkAccess::Private,
        )
        .unwrap();
        tx.commit().unwrap();
    }
    let (_, cont) = store.activate(&owner, &d.id, &branch.id).unwrap();
    start_turn(&cont, &owner, 2).await;
    assert!(crate::store_scope::StorePos::tail(&store.connection().unwrap()).unwrap() > h);
    let old =
        crate::history_owner::turn_order::order_in(&snapshot, &owner, &dest, &dest, &|| Ok(()))
            .unwrap();
    assert!(
        old.is_empty(),
        "source Turn predates H, but publication into destination does not"
    );
    snapshot.commit().unwrap();
    assert_eq!(order(&store, &owner, &dest).unwrap(), refs(&dest, &[2, 1]));
}

#[tokio::test]
async fn turn_order_budget_and_cancellation_never_return_a_prefix() {
    use std::cell::Cell;
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&owner, "bounded", binding()).unwrap();
    let (_, j) = store.activate(&owner, &s.id, &b.id).unwrap();
    start_turn(&j, &owner, 1).await;
    finish_turn(&j, &owner, 1).await;
    let dest = reference(&store, &b);
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert!(matches!(
        store.turn_timeline_order(&owner, &dest, &dest, &cancel),
        Err(Error::Cancelled)
    ));
    {
        let mut c = store.connection().unwrap();
        let tx = c.transaction().unwrap();
        let n = Cell::new(0_u8);
        let result = crate::history_owner::turn_order::order_in(&tx, &owner, &dest, &dest, &|| {
            n.set(n.get() + 1);
            if n.get() == 7 {
                Err(Error::Cancelled)
            } else {
                Ok(())
            }
        });
        assert!(matches!(result, Err(Error::Cancelled)));
        assert_eq!(n.get(), 7);
    }
    assert_eq!(order(&store, &owner, &dest).unwrap(), refs(&dest, &[1]));
    // Nonmatching events after the valid native witness still cost work.
    store.connection().unwrap().execute("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<8193)
        INSERT INTO commit_log(event_id,store_id,tx_id,kind,entity_type,entity_id,schema_version,payload_json,created_at)
        SELECT 'noise-'||x,(SELECT value FROM store_meta WHERE key='store_id'),'noise','fixture.note',
        'llm_operation',(SELECT operation_id FROM runs WHERE session_id=?1 AND turn_id=1),1,'{}',0 FROM n",[&s.id]).unwrap();
    unavailable(order(&store, &owner, &dest));
}
