use super::*;
use crate::{ActorQueueRequest, AgentPermissions, PreparedAgentSend, QueueTarget};
use aw_store_api::{SessionBackend, SessionBinding};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

struct PrivateDir(PathBuf);
impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn fill_session_audit(c: &Connection, session: &str, total: u16) -> Result<()> {
    let n: u16 = db(c.query_row(
        "SELECT COUNT(*) FROM audit WHERE session_id=?1",
        [session],
        |row| row.get(0),
    ))?;
    assert!(n < total);
    db(c.execute("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<?2)
        INSERT INTO audit(session_id,actor,action,data_json,created_at) SELECT ?1,'test','fixture','{}',0 FROM n",
        params![session, total - n]))?;
    Ok(())
}

fn prepared(start: Result<AgentSendStart>) -> PreparedAgentSend {
    match start.unwrap() {
        AgentSendStart::Prepared(p) => p,
        AgentSendStart::Replay(_) => panic!("unexpected admission"),
    }
}

fn replay(start: Result<AgentSendStart>) -> ActorQueueView {
    match start.unwrap() {
        AgentSendStart::Prepared(_) => panic!("original receipt missing"),
        AgentSendStart::Replay(v) => v,
    }
}

#[test]
fn only_an_original_member_replays_and_reads_follow_current_authority() -> Result<()> {
    let dir = PrivateDir(std::env::temp_dir().join(format!(
            "aw-paired-send-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        )));
    aw_platform::ensure_private_dir(&dir.0)?;
    let store = SessionStore::open(&dir.0)?;
    let owner = PrincipalId::new("internal:fixture:paired-owner")?;
    let caller = PrincipalId::new("internal:fixture:paired-caller")?;
    let create = |title| -> Result<_> {
        let (s, b) = store.create(
            &owner,
            title,
            SessionBinding {
                working_directory: dir.0.clone(),
                tool_root: dir.0.clone(),
                system_prompt: "system".into(),
                profile_hint: "fixture".into(),
                model_hint: "fixture".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )?;
        let a = store.agent_binding(&owner, &s.id, &b.id)?;
        let r = format!(
            "/d:{}/i:{}/p:{}/a:{}",
            a.domain_handle, a.identity_handle, a.project_handle, a.agent_handle
        );
        let epoch = store
            .workspace_writer(&owner, None, &s.workspace_id)?
            .writer_epoch;
        Ok((r, a.domain_handle, epoch))
    };
    let (origin, domain, _) = create("origin")?;
    let (a, _, epoch_a) = create("a")?;
    let (b, _, epoch_b) = create("b")?;
    let acl = store.create_principal_group(
        &owner,
        Some(&domain),
        "Paired submitters",
        std::slice::from_ref(&caller),
    )?;
    let grant = |r: &str, permissions| -> Result<()> {
        store.agent_access_set_ref(
            &owner,
            r,
            &acl.reference,
            Some(permissions),
            store.agent_get(&owner, r)?.rev,
        )?;
        Ok(())
    };
    let submit = AgentPermissions {
        view: true,
        submit: true,
        ..Default::default()
    };
    grant(&origin, AgentPermissions::VIEW_ONLY)?;
    grant(&a, submit)?;
    grant(&b, submit)?;
    let run = ExperimentRef {
        origin: origin.parse().unwrap(),
        key: "private-group-key".parse().unwrap(),
    };
    let spec: ExperimentSpec = serde_json::from_value(json!({
        "baseline": {"agent_ref":origin,"revision":"r1","digest":"a".repeat(64),"binding_revision":"1"},
        "candidate":"r2", "cases":{"digest":"b".repeat(64),"partition":"held_out"},
        "evaluator":{"role":"evaluator","owner":"independent","id":"score","revision":"one","contract_version":1},
        "initial_evidence":"0".repeat(64), "model":{"account_id":"local","inference_executor":"here","model":"m"},
        "case_count":2,"repetitions":1,"parallelism":1,"budget":{
            "max_model_rounds":12,"max_tool_calls":0,"max_children":8,"max_depth":1,"max_output_bytes":256}
    })).unwrap();
    let text = "private trial prompt";
    let start = |s, target, case, arm| {
        store.paired_send_prepare(&caller, &origin, target, text, &run, s, case, arm, 0)
    };
    let key = |s, case, arm| paired_send_key(&run, s, case, arm, 0).unwrap();
    let accept = |p: &PreparedAgentSend, epoch| {
        store.agent_send_accept(
            &owner,
            p,
            ActorQueueRequest {
                request_id: p.request_id().to_owned(),
                session_id: p.session_id().to_owned(),
                branch_id: p.branch_id().to_owned(),
                recipient_site: "local".into(),
                sender: "r9g1a1g1".into(),
                message_id: 0,
                writer_epoch: epoch,
                target: QueueTarget::Auto,
                priority: 0,
            },
        )
    };
    let list = || store.paired_members(&caller, &origin, &run);
    use Arm::{Baseline, Candidate};
    assert!(start(&spec, &origin, 0, Baseline).is_err());
    assert!(start(&spec, &a, 2, Baseline).is_err());
    assert!(matches!(
        SessionStore::in_memory()?
            .paired_send_prepare(&caller, &origin, &a, text, &run, &spec, 0, Baseline, 0),
        Err(Error::Unavailable(_))
    ));

    // Prepared before an ordinary sender wins. Both the public replay and
    // the exact fast path used under the writer lock must refuse adoption.
    let unpaired = prepared(start(&spec, &a, 0, Candidate));
    let plain_key = key(&spec, 0, Candidate);
    let ordinary =
        prepared(store.agent_send_prepare(&caller, &origin, &a, plain_key.as_str(), text, None));
    let plain_view = accept(&ordinary, epoch_a)?;
    assert!(matches!(
        accept(&unpaired, epoch_a),
        Err(Error::Conflict(_))
    ));
    assert!(matches!(
        start(&spec, &a, 0, Candidate),
        Err(Error::Conflict(_))
    ));
    {
        let mut c = store.connection()?;
        let tx = db(c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate))?;
        assert!(matches!(
            unpaired.operation.queue_replay_in(&tx),
            Err(Error::Conflict(_))
        ));
    }
    assert_eq!(
        replay(store.agent_send_prepare(&caller, &origin, &a, plain_key.as_str(), text, None)),
        plain_view
    );

    // No spec/group at preflight, including concurrent preparations for
    // different immutable specs and failed attempts at the actual publication.
    let mut changed = spec.clone();
    changed.parallelism = 2;
    let incompatible = prepared(start(&changed, &b, 0, Baseline));
    let first = prepared(start(&spec, &a, 1, Candidate));
    let later = prepared(start(&spec, &b, 0, Baseline));
    let first_key = key(&spec, 1, Candidate);
    let no_first = || -> Result<()> {
        assert!(list()?.is_empty());
        assert!(store
            .host_operation_get(&caller, &origin, first_key.as_str())?
            .is_none());
        assert_eq!(store.actor_queue_list(&owner, first.session_id())?.len(), 1); // ordinary send only
        Ok(())
    };
    no_first()?;
    {
        let mut c = store.connection()?;
        let tx = db(c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate))?;
        db(tx.execute(
            "UPDATE store_meta SET value=CAST(value AS INTEGER)+1 WHERE key='restore_generation'",
            [],
        ))?;
        assert!(matches!(
            first.operation.queue_replay_in(&tx),
            Err(Error::Conflict(_))
        ));
    } // test-only generation change rolled back
    {
        let mut c = store.connection()?;
        let tx = db(c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate))?;
        // 3 obligations for the earlier ordinary Pending + 4 for a new send.
        fill_session_audit(&tx, first.session_id(), 8192 - 7)?;
        assert!(first.operation.queue_replay_in(&tx)?.is_none());
        db(tx.execute("INSERT INTO audit(session_id,actor,action,data_json,created_at) VALUES (?1,'test','fixture','{}',0)", [first.session_id()]))?;
        assert!(matches!(
            first.operation.queue_replay_in(&tx),
            Err(Error::Limit(_))
        ));
    } // capacity fixture rolled back
    grant(&a, AgentPermissions::VIEW_ONLY)?;
    assert!(matches!(accept(&first, epoch_a), Err(Error::Denied(_))));
    no_first()?;
    grant(&a, submit)?;
    db(store.connection()?.execute_batch(&format!("CREATE TEMP TRIGGER fail_stamp BEFORE INSERT ON audit WHEN NEW.action='{ACTION}' BEGIN SELECT RAISE(ABORT,'fixture stamp failure'); END")))?;
    assert!(accept(&first, epoch_a).is_err());
    no_first()?; // both earlier INSERTs in that same transaction rolled back
    db(store.connection()?.execute_batch("DROP TRIGGER fail_stamp"))?;
    let mut first_view = accept(&first, epoch_a)?;
    assert_eq!(
        first_view,
        replay(store.agent_send_prepare(&caller, &origin, &a, first_key.as_str(), text, None))
    );
    assert_eq!(first_view, replay(start(&spec, &a, 1, Candidate)));
    assert!(matches!(
        start(&spec, &b, 1, Candidate),
        Err(Error::Conflict(_))
    ));
    assert!(matches!(
        accept(&incompatible, epoch_b),
        Err(Error::Conflict(_))
    ));
    assert!(matches!(
        start(&changed, &b, 0, Baseline),
        Err(Error::Conflict(_))
    ));
    assert!(store
        .host_operation_get(&caller, &origin, key(&changed, 0, Baseline).as_str())?
        .is_none());
    assert!(store
        .actor_queue_list(&owner, later.session_id())?
        .is_empty());
    let second_view = accept(&later, epoch_b)?;
    // Membership must join the latest original queue state, not a copy at creation.
    first_view = (&store.actor_queue_update(
        &owner,
        first.session_id(),
        first.request_id(),
        epoch_a,
        first_view.revision,
        "edited",
        1,
    )?)
        .into();
    let snapshot = list()?;
    let observed_scope = StoreScope::load(&*store.connection()?)?;
    assert!(!format!("{:?}", snapshot[0]).contains(observed_scope.id().as_str()));
    assert_eq!(
        snapshot,
        vec![
            PairedMember {
                scope: observed_scope.clone(),
                case_index: 1,
                arm: Candidate,
                repetition: 0,
                spec_digest: spec.digest().unwrap(),
                send_key: first_key.clone(),
                agent_ref: a.clone(),
                submission: first_view.clone()
            },
            PairedMember {
                scope: observed_scope,
                case_index: 0,
                arm: Baseline,
                repetition: 0,
                spec_digest: spec.digest().unwrap(),
                send_key: key(&spec, 0, Baseline),
                agent_ref: b.clone(),
                submission: second_view
            },
        ]
    );
    assert_eq!(replay(start(&spec, &a, 1, Candidate)), first_view);
    assert!(store.paired_members(&owner, &origin, &run)?.is_empty());
    let other = ExperimentRef {
        origin: b.parse().unwrap(),
        key: run.key.clone(),
    };
    assert!(store.paired_members(&caller, &b, &other)?.is_empty());
    assert!(store.paired_members(&caller, &b, &run).is_err());
    {
        let c = store.connection()?;
        let (meta, safe): (String,String) = db(c.query_row("SELECT a.data_json,s.metadata_json FROM audit a JOIN security_audit_events s ON a.action=s.action WHERE a.action=?1 LIMIT 1", [ACTION], |r| Ok((r.get(0)?,r.get(1)?))))?;
        let value: Value = serde_json::from_str(&meta).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 6);
        assert_eq!(value["slot"].as_object().unwrap().len(), 3);
        assert!(
            !meta.contains(text)
                && !meta.contains(run.key.as_str())
                && !meta.contains(first_key.as_str())
                && !meta.contains("sec_")
        );
        assert_eq!(safe, "{}");
    }
    let count = || {
        db(store
            .connection()?
            .query_row("SELECT COUNT(*) FROM audit", [], |r| r.get::<_, u64>(0)))
    };
    grant(&b, AgentPermissions::default())?;
    let before = count()?;
    assert!(matches!(list(), Err(Error::Denied(_))));
    assert_eq!(
        store.paired_member(&caller, &origin, &run, 1, Candidate, 0)?,
        Some(snapshot[0].clone())
    );
    assert!(matches!(
        store.paired_member(&caller, &origin, &run, 0, Baseline, 0),
        Err(Error::Denied(_))
    ));
    assert!(store
        .paired_member(&caller, &origin, &run, 0, Candidate, 0)?
        .is_none());
    assert_eq!(count()?, before);
    grant(&origin, AgentPermissions::default())?;
    assert!(matches!(
        store.paired_member(&caller, &origin, &run, 0, Candidate, 0),
        Err(Error::Denied(_))
    ));
    grant(&origin, AgentPermissions::VIEW_ONLY)?;
    fill_session_audit(&*store.connection()?, first.session_id(), 8193)?;
    assert!(matches!(
        store.paired_member(&caller, &origin, &run, 1, Candidate, 0),
        Err(Error::Limit(_))
    ));
    fill_session_audit(&*store.connection()?, &first.operation.origin_session, 8193)?;
    // Not even an actually absent slot is reported absent outside the read span.
    assert!(matches!(
        store.paired_member(&caller, &origin, &run, 0, Candidate, 0),
        Err(Error::Limit(_))
    ));
    Ok(())
}
