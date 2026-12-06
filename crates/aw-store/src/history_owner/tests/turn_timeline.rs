//! Timeline design witnesses, NOT a listing implementation. Prove what the
//! original journal publishes, and which real history cannot be found that way.
use super::*;
use crate::{store_scope::StorePos, turn_observation};

fn key(branch: &crate::BranchInfo) -> agent_owner::AgentKey<'_> {
    agent_owner::AgentKey::new(&branch.session_id, &branch.id)
}

const BRANCH_WINDOW: &str = "SELECT seq,tx_id,kind,
    json_extract(payload_json,'$.cause_type'), json_extract(payload_json,'$.cause_id'),
    json_extract(payload_json,'$.new_head') FROM commit_log
    WHERE entity_type='branch' AND entity_id=?1 AND seq<=?2
    ORDER BY seq DESC LIMIT ?3";

// Point proof for ONE candidate returned by a checked branch window. Correlate
// the branch advancement and the original operation fact from the same journal
// transaction. A newer, similar admission cannot be joined by just its ordinal.
const EXACT_ADMISSION: &str = "SELECT r.turn_id,c.seq FROM runs r
    JOIN llm_attempts a ON a.run_id=r.id AND a.operation_id=r.operation_id AND a.attempt_no=r.attempt_no
    JOIN commit_log c ON c.entity_type='llm_operation' AND c.entity_id=a.operation_id
    WHERE r.session_id=?1 AND r.branch_id=?2 AND r.id=?3 AND r.prompt_node=?4
      AND c.store_id=(SELECT value FROM store_meta WHERE key='store_id')
      AND c.tx_id=?5 AND c.seq<?6 AND c.kind='llm.attempt_admitted'
      AND json_extract(c.payload_json,'$.session_id')=r.session_id
      AND json_extract(c.payload_json,'$.branch_id')=r.branch_id
      AND json_extract(c.payload_json,'$.run_id')=r.id
      AND json_type(c.payload_json,'$.attempt_no')='integer'
      AND json_extract(c.payload_json,'$.attempt_no')=a.attempt_no
    LIMIT 2";

struct NativeFact {
    turn: u64,
    position: u64,
}

fn native_window(
    c: &Connection,
    branch: &crate::BranchInfo,
    ceiling: u64,
    raw: usize,
) -> Result<(Vec<NativeFact>, Option<u64>)> {
    let mut query = db(c.prepare(BRANCH_WINDOW))?;
    let mut rows = db(query.query(params![branch.id, ceiling, raw]))?;
    let mut facts = Vec::new();
    let mut last = None;
    while let Some(row) = db(rows.next())? {
        let seq: u64 = db(row.get(0))?;
        last = Some(seq);
        let kind: String = db(row.get(2))?;
        let cause: Option<String> = db(row.get(3))?;
        if kind != "branch.advanced" || cause.as_deref() != Some("prompt_admitted") {
            continue;
        }
        let tx: String = db(row.get(1))?;
        let run: String = db(row.get(4))?;
        let prompt: String = db(row.get(5))?;
        let mut q = db(c.prepare(EXACT_ADMISSION))?;
        let mut proof = db(q.query(params![branch.session_id, branch.id, run, prompt, tx, seq]))?;
        let one = db(proof.next())?.ok_or(Error::Denied("no native admission witness"))?;
        facts.push(NativeFact {
            turn: db(one.get(0))?,
            position: db(one.get(1))?,
        });
        if db(proof.next())?.is_some() {
            return Err(Error::Denied("ambiguous native admission witness"));
        }
    }
    Ok((facts, last))
}

#[tokio::test]
async fn turn_timeline_branch_seek_and_native_order_are_distinct_from_membership() {
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let (s, main) = store.create(&actor, "main", binding()).unwrap();
    let (_, journal) = store.activate(&actor, &s.id, &main.id).unwrap();
    start_turn(&journal, &actor, 1).await;
    finish_turn(&journal, &actor, 1).await;
    let fork = store
        .fork(&actor, &s.id, "first only", &journal.branch().unwrap().head)
        .unwrap();
    start_turn(&journal, &actor, 2).await;
    finish_turn(&journal, &actor, 2).await;
    let (_, fork_journal) = store.activate(&actor, &s.id, &fork.id).unwrap();
    start_turn(&fork_journal, &actor, 3).await;
    finish_turn(&fork_journal, &actor, 3).await;
    let cut = StorePos::tail(&store.connection().unwrap()).unwrap().get();
    start_turn(&journal, &actor, 4).await;
    let mut c = store.connection().unwrap();
    let tx = c.transaction().unwrap();
    let tail = StorePos::tail(&tx).unwrap().get();
    assert!(tail > cut);
    let (main_now, _) = native_window(&tx, &main, tail, 64).unwrap();
    assert_eq!(
        main_now.iter().map(|f| f.turn).collect::<Vec<_>>(),
        [4, 2, 1]
    );
    let (fork_work, _) = native_window(&tx, &fork, cut, 64).unwrap();
    assert_eq!(fork_work.len(), 1);
    assert_eq!(fork_work[0].turn, 3);
    assert!(
        main_now[2].position < main_now[1].position
            && main_now[1].position < fork_work[0].position
            && fork_work[0].position < main_now[0].position
    );
    let mut ceiling = cut;
    let mut seen = Vec::new();
    let mut empty_window = false;
    loop {
        let (facts, last) = native_window(&tx, &main, ceiling, 1).unwrap();
        let Some(last) = last else { break };
        empty_window |= facts.is_empty();
        seen.extend(facts.into_iter().map(|f| f.turn));
        ceiling = last.checked_sub(1).unwrap();
    }
    assert!(empty_window, "a non-admission branch event is not EOF");
    assert_eq!(seen, [2, 1]);
    let check = |turn| turn_children_origin(&tx, &actor, key(&fork), turn, &|| Ok(()));
    assert!(
        !check(1).unwrap().0,
        "real inherited member missing from native stream"
    );
    assert!(
        check(2).is_err(),
        "same Session and earlier ordinal is not membership"
    );
    assert!(check(3).unwrap().0);
    let plan = |sql, args: &[&dyn rusqlite::ToSql]| {
        let mut q = tx.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        q.query_map(args, |row| row.get::<_, String>(3))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
            .join("\n")
    };
    let access = plan(BRANCH_WINDOW, &[&main.id, &cut, &1]);
    assert!(
        access.contains("SEARCH commit_log USING INDEX commit_log_by_entity")
            && !access.contains("TEMP B-TREE"),
        "{access}"
    );
    let proof = plan(
        EXACT_ADMISSION,
        &[&s.id, &main.id, &"run", &"prompt", &"tx", &cut],
    );
    assert!(
        proof.contains("commit_log_by_entity") && !proof.contains("SCAN "),
        "{proof}"
    );
}

#[tokio::test]
async fn turn_timeline_retry_shares_operation_not_admission_or_branch() {
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let (s, main) = store.create(&actor, "retry", binding()).unwrap();
    let (_, first) = store.activate(&actor, &s.id, &main.id).unwrap();
    start_turn(&first, &actor, 1).await;
    first
        .finish(Turn {
            id: 1,
            prompt: "seed".into(),
            answer: String::new(),
            model: "fixture".into(),
            profile: "fixture".into(),
            outcome: Outcome::Failed,
            meta: None,
            error: Some("fixture stopped before provider dispatch".into()),
            actor: Some(actor.clone()),
            tool_records: vec![],
            invocations: vec![],
            context_messages: vec![],
            needs_reconciliation: false,
        })
        .await
        .unwrap();
    let op: String = store
        .connection()
        .unwrap()
        .query_row(
            "SELECT operation_id FROM runs WHERE session_id=?1 AND turn_id=1",
            [&s.id],
            |r| r.get(0),
        )
        .unwrap();
    let retry = store.authorize_retry(&actor, &op).unwrap();
    let fork = store
        .fork(&actor, &s.id, "same context", &retry.origin_head)
        .unwrap();
    let (_, second) = store.activate(&actor, &s.id, &fork.id).unwrap();
    let _binding = second.bind_retry_operation_scoped(op.clone()).unwrap();
    start_turn(&second, &actor, 2).await;
    finish_turn(&second, &actor, 2).await;
    for (b, turn) in [(&main, 1), (&fork, 2)] {
        let reference = agent_owner::canonical_ref(&store.connection().unwrap(), key(b)).unwrap();
        assert_eq!(
            store
                .turn_timeline_order(
                    &actor,
                    &reference,
                    &reference,
                    &aw_agent_core::CancellationToken::new()
                )
                .unwrap(),
            [format!("{reference}/t:{turn}")]
        );
    }
    let mut c = store.connection().unwrap();
    let tx = c.transaction().unwrap();
    let cut = StorePos::tail(&tx).unwrap().get();
    let first = native_window(&tx, &main, cut, 64).unwrap().0;
    let second = native_window(&tx, &fork, cut, 64).unwrap().0;
    assert_eq!(
        (first.len(), second.len(), first[0].turn, second[0].turn),
        (1, 1, 1, 2)
    );
    assert!(first[0].position < second[0].position);
    let count: u64 = tx
        .query_row(
            "SELECT count(*) FROM llm_attempts WHERE operation_id=?1",
            [&op],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(count, 2);
    assert!(turn_children_origin(&tx, &actor, key(&fork), 1, &|| Ok(())).is_err());

    // Corrupt a branch hint in a rolled-back transaction, without changing
    // the real attempt, operation, prompt, branch, or principal. Same tuple
    // but no admission in THIS transaction must not repeat the original row.
    tx.execute("INSERT INTO commit_log(event_id,store_id,tx_id,kind,entity_type,entity_id,actor,schema_version,payload_json,created_at)
      SELECT 'fake-hint',store_id,'unpaired-tx',kind,entity_type,entity_id,actor,schema_version,payload_json,created_at
      FROM commit_log WHERE entity_type='branch' AND entity_id=?1 AND kind='branch.advanced'
      AND json_extract(payload_json,'$.cause_type')='prompt_admitted'",[&fork.id]).unwrap();
    assert!(matches!(
        native_window(&tx, &fork, StorePos::tail(&tx).unwrap().get(), 64),
        Err(Error::Denied("no native admission witness"))
    ));
}

#[tokio::test]
async fn turn_timeline_status_read_does_not_evaluate_result_payload() {
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&actor, "status", binding()).unwrap();
    let (_, handle) = store.activate(&actor, &s.id, &b.id).unwrap();
    start_turn(&handle, &actor, 1).await;
    let canonical = agent_owner::canonical_ref(&store.connection().unwrap(), key(&b)).unwrap();
    let turn = format!("{canonical}/t:1");
    let running = store
        .agent_turn_get(&actor, &canonical, &turn)
        .unwrap()
        .unwrap();
    assert_eq!(running.status, crate::TurnStatus::Running);
    assert!(running.result.is_none());
    finish_turn(&handle, &actor, 1).await;
    assert_eq!(
        store
            .agent_turn_get(&actor, &canonical, &turn)
            .unwrap()
            .unwrap()
            .result
            .unwrap()
            .answer,
        "answer"
    );
    let mut c = store.connection().unwrap();
    let tx = c.transaction().unwrap();
    // Test-only read trap. Metadata can verify node existence and ACL; any
    // actual payload projection fails, even if its caller later drops the answer.
    tx.execute_batch(
        "CREATE TEMP VIEW nodes AS SELECT id,session_id,kind,parent_id,
        json('not-json') AS payload FROM main.nodes",
    )
    .unwrap();
    let read = turn_observation::authorize_read_in(&tx, &actor, &canonical, &canonical).unwrap();
    let meta = turn_observation::metadata_in(&tx, &actor, &read, 1)
        .unwrap()
        .unwrap();
    assert_eq!(meta.status, crate::TurnStatus::Completed);
    assert_eq!(meta.attachment, crate::TurnAttachment::Attached);
    assert!(!meta.provider_dispatch_unknown);
    assert!(turn_observation::metadata_in(&tx, &actor, &read, 2)
        .unwrap()
        .is_none());
    assert!(
        turn_observation::turn_in(&tx, &actor, &read, &turn, 1, crate::SnapshotContent::Full)
            .is_err(),
        "trap must actually fire for get"
    );
}

#[tokio::test]
async fn turn_timeline_jsonl_history_has_no_native_admission() {
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&actor, "source", binding()).unwrap();
    let (_, journal) = store.activate(&actor, &s.id, &b.id).unwrap();
    start_turn(&journal, &actor, 1).await;
    finish_turn(&journal, &actor, 1).await;
    let data = store.export_jsonl(&actor, &s.id).unwrap();
    let (imported, branch) = store.import_jsonl(&actor, &data, binding()).unwrap();
    let imported_turn_node = branch.head.clone();
    let (_, continuation) = store.activate(&actor, &imported.id, &branch.id).unwrap();
    continuation
        .acknowledge("reviewed imported history".into())
        .await
        .unwrap();
    start_turn(&continuation, &actor, 2).await;
    finish_turn(&continuation, &actor, 2).await;
    let mut c = store.connection().unwrap();
    let tx = c.transaction().unwrap();
    let cut = StorePos::tail(&tx).unwrap().get();
    let (original, _) = native_window(&tx, &b, cut, 64).unwrap();
    assert_eq!(original[0].turn, 1);
    let (import, _) = native_window(&tx, &branch, cut, 64).unwrap();
    assert_eq!(import.iter().map(|f| f.turn).collect::<Vec<_>>(), [2]);
    let review: bool = tx
        .query_row(
            "SELECT import_review_needed FROM sessions WHERE id=?1",
            [&imported.id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!review, "the review bit is not a coverage certificate");
    let id: u64 = tx
        .query_row(
            "SELECT json_extract(payload,'$.id') FROM nodes
        WHERE session_id=?1 AND id=?2 AND kind='turn'",
            params![imported.id, imported_turn_node],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(id, 1);
    assert_ne!(branch.head, journal.branch().unwrap().head);
}

#[tokio::test]
async fn turn_timeline_mixed_seal_keeps_original_nodes_but_not_a_single_execution_owner() {
    let store = SessionStore::in_memory().unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let reader = PrincipalId::new("timeline-reader").unwrap();
    let (s, main) = store.create(&actor, "original", binding()).unwrap();
    let (_, original) = store.activate(&actor, &s.id, &main.id).unwrap();
    start_turn(&original, &actor, 1).await;
    finish_turn(&original, &actor, 1).await;
    let node = original.branch().unwrap().head;
    let legacy = store.fork(&actor, &s.id, "prefix", &node).unwrap();
    let (_, extension) = store.activate(&actor, &s.id, &legacy.id).unwrap();
    start_turn(&extension, &actor, 2).await;
    finish_turn(&extension, &actor, 2).await;
    let group = store
        .create_principal_group(&actor, None, "readers", &[])
        .unwrap();
    let (_, fork) = store
        .create_agent_from_agent_history(
            &actor,
            &s.id,
            &legacy.id,
            "exact mixed prefix",
            binding(),
            AgentHistoryForkAccess::Custom(vec![crate::AgentCreateAccessGrant {
                principal: group.reference.clone(),
                permissions: crate::AgentPermissions::VIEW_ONLY,
            }]),
        )
        .unwrap();
    let members = |list: &[PrincipalId], rev| {
        store
            .edit_principal_group(
                &actor,
                Some(&group.domain_handle),
                &group.principal_handle,
                None,
                Some(list),
                rev,
            )
            .unwrap()
            .rev
    };
    let scope = |b: &crate::BranchInfo, turn| {
        let mut c = store.connection().unwrap();
        let tx = c.transaction().unwrap();
        turn_children_origin(&tx, &reader, key(b), turn, &|| Ok(()))
    };
    let added = members(std::slice::from_ref(&reader), group.rev);
    let (local, old) = scope(&fork, 1).unwrap();
    assert!(!local && !scope(&fork, 2).unwrap().0);
    assert!(scope(&main, 1).is_err() && scope(&legacy, 2).is_err());
    {
        let c = store.connection().unwrap();
        let actual: (String, String, String) = c
            .query_row(
                "SELECT s.backing_branch_id,h.node_id,r.branch_id FROM agent_state_current d
             JOIN history_bases b ON b.base_id=d.history_base_id
             JOIN history_spans s ON s.span_id=b.local_span_id
             JOIN history_span_nodes h ON h.span_id=s.span_id
             JOIN runs r ON r.session_id=s.backing_session_id AND r.final_node=h.node_id
             WHERE d.session_id=?1 AND d.branch_id=?2 AND r.turn_id=1",
                params![fork.session_id, fork.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(actual, (legacy.id.clone(), node, main.id.clone()));
    }
    let removed = members(&[], added);
    assert!(scope(&fork, 1).is_err());
    members(std::slice::from_ref(&reader), removed);
    assert_ne!(scope(&fork, 1).unwrap().1, old);
    start_turn(&original, &actor, 3).await;
    finish_turn(&original, &actor, 3).await;
    assert!(
        scope(&fork, 3).is_err(),
        "an original execution after sealing is not a prefix member"
    );
}

#[test]
fn turn_timeline_v3_backfill_adds_an_attempt_not_an_admission_position() {
    let c = Connection::open_in_memory().unwrap();
    c.execute_batch(crate::SCHEMA).unwrap();
    c.execute_batch(crate::CONTEXT_SCHEMA).unwrap();
    c.execute_batch("BEGIN;
        INSERT INTO sessions VALUES('s','local','old','{}','key','root',2,0,1,1);
        INSERT INTO nodes(id,session_id,parent_id,kind,actor,payload,created_at) VALUES
            ('root','s',NULL,'root','local','{}',1),
            ('p','s','root','prompt','local','{\"turn_id\":1}',2),
            ('n','s','p','turn','local','{\"id\":1}',3);
        INSERT INTO branches VALUES('b','s','main','n',2,NULL,1);
        INSERT INTO runs(id,session_id,branch_id,turn_id,prompt_node,identity_json,root_key,status,started_at,final_node)
            VALUES('r','s','b',1,'p','{\"actor\":\"local\"}','key','completed',2,'n');
        COMMIT;").unwrap();
    c.execute_batch(crate::DURABLE_RUNTIME_SCHEMA).unwrap();
    let (attempt, admissions): (u32, u32) = c
        .query_row(
            "SELECT a.attempt_no,
        (SELECT count(*) FROM commit_log WHERE kind='llm.attempt_admitted')
        FROM llm_attempts a JOIN runs r ON r.id=a.run_id AND r.operation_id=a.operation_id
        WHERE r.turn_id=1 AND r.session_id='s' AND r.branch_id='b'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((attempt, admissions), (1, 0));
}
