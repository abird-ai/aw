#![cfg(any(feature = "sqlite", all(unix, feature = "postgres")))]
#[cfg(all(unix, feature = "postgres"))]
mod support;

use aw_agent_core::{
    AccountOwner, BillingOwner, CredentialCustody, InvocationContext, InvocationIdentity,
    InvocationScope, InvocationStart, PrincipalId,
};
use aw_store::api::admission::{
    AdmissionStatus, Intent, Namespace, SubmissionChange, WorkflowInput, Writer,
};

fn operation() -> Intent {
    let actor = PrincipalId::new("owner").unwrap();
    let writer = Writer::new(
        Namespace::new("test", "accounts").unwrap(),
        actor.clone(),
        5,
    )
    .unwrap();
    let identity = InvocationIdentity {
        actor: actor.clone(),
        account_id: "test".into(),
        account_owner: AccountOwner::User(actor.clone()),
        payer: BillingOwner::User(actor),
        credential_custody: CredentialCustody::UserDevice("local".into()),
        credential_version: None,
        inference_executor: "local".into(),
        model: "m".into(),
        grant_revision: 1,
    };
    let scope = InvocationScope {
        session_id: "s".into(),
        branch_id: "b".into(),
    };
    let context = InvocationContext {
        purpose: Default::default(),
        scope: Some(scope.clone()),
        turn_id: 2,
        ordinal: 1,
        identity: identity.clone(),
    };
    let intent = Intent::new(
        &writer,
        "op",
        [11; 32],
        &context,
        InvocationStart::new(1, identity, None).unwrap(),
    )
    .unwrap();
    intent.check(&writer, &scope, 2, &[]).unwrap();
    assert!(intent.check(&writer, &scope, 3, &[]).is_err());
    intent
}

// Fixture only: the application owns these relations, constraints and grants.
const APP:&str="
CREATE TABLE aw_writers(store_id text,tenant text,principal text,generation bigint,enabled boolean,
    PRIMARY KEY(store_id,tenant,principal));
INSERT INTO aw_writers VALUES('test','accounts','owner',5,true);
CREATE TABLE aw_invocations(store_id text,tenant text,principal text,generation bigint,operation text,reservation text,
    session_id text,branch_id text,turn_id bigint,ordinal integer,request bytea,intent bytea,admitted boolean NOT NULL DEFAULT false,
    PRIMARY KEY(store_id,tenant,operation),UNIQUE(store_id,tenant,session_id,branch_id,turn_id,ordinal));
CREATE TABLE workflow(ticket text PRIMARY KEY, operation text UNIQUE, session_id text, branch_id text, body text);
INSERT INTO workflow VALUES('review',NULL,'s','b','check');";
const RESERVE:&str="INSERT INTO aw_invocations VALUES('test','accounts','owner',5,'op','r','s','b',2,1,$1,$2,false)";
const ITEM: &str = "SELECT session_id,branch_id,body,operation FROM workflow WHERE ticket='review'";
const LINK: &str = "UPDATE workflow SET operation=$1 WHERE ticket='review' AND operation IS NULL";

// The application owns this private ticket, its immutable text and its CAS.
// Neither the workflow nor its revision belongs to the invocation journal.
fn link(
    op: &Intent,
    session_id: String,
    branch_id: String,
    text: String,
    original: Option<String>,
) -> Option<&str> {
    let item = WorkflowInput {
        writer: op.writer(),
        scope: &InvocationScope {
            session_id,
            branch_id,
        },
        text: &text,
        submission: original.as_deref(),
    };
    let check = |text| {
        item.check_submission(
            op.writer(),
            op.scope(),
            op.operation(),
            &aw_agent_core::Input::follow_up(text),
        )
    };
    assert!(check("different").is_err());
    match check("check").unwrap() {
        SubmissionChange::Link(key) => Some(key),
        SubmissionChange::AlreadyLinked => None,
    }
}

#[cfg(feature = "sqlite")]
#[test]
fn sqlite_borrows_only_the_current_application_transaction() {
    use rusqlite::{params, Connection, TransactionBehavior};
    let op = operation();
    let store = aw_store::EmbeddedSqlite::new(op.writer().namespace().clone());
    let inspect = |row: &rusqlite::Row<'_>| {
        Ok(link(
            &op,
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
        ))
    };
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch(APP).unwrap();
    db.pragma_update(None, "user_version", 712).unwrap();
    for commit in [false, true] {
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        tx.execute(RESERVE, params![op.request(), op.entry()])
            .unwrap();
        let pending = store.in_transaction(&tx);
        assert!(pending.admit(&op, "wrong").is_err());
        pending.admit(&op, "r").unwrap();
        assert!(pending.admit(&op, "r").is_err());
        pending.check_writer(op.writer()).unwrap();
        let key = tx.query_row(ITEM, [], inspect).unwrap().unwrap();
        assert_eq!(tx.execute(LINK, [key]).unwrap(), 1);
        if commit {
            tx.commit().unwrap()
        } else {
            tx.rollback().unwrap()
        }
        for table in ["aw_invocations", "workflow"] {
            assert_eq!(
                db.query_row(
                    &format!("SELECT count(*) FROM {table} WHERE operation='op'"),
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
                i64::from(commit)
            );
        }
    }
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    store.in_transaction(&tx).check_writer(op.writer()).unwrap();
    assert!(tx.query_row(ITEM, [], inspect).unwrap().is_none());
    assert_eq!(
        store.in_transaction(&tx).status(&op, "r").unwrap(),
        AdmissionStatus::Admitted
    );
    tx.execute_batch("UPDATE aw_writers SET generation=6")
        .unwrap();
    assert!(store.in_transaction(&tx).status(&op, "r").is_err());
    assert!(store.in_transaction(&tx).check_writer(op.writer()).is_err());
    tx.commit().unwrap();
    assert_eq!(
        db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
            .unwrap(),
        712
    );
}

#[cfg(all(feature = "postgres", unix))]
#[tokio::test]
#[ignore = "requires an explicitly provisioned private disposable PostgreSQL cluster"]
async fn postgres_borrows_and_reconciles_across_two_instances() {
    use aw_store::{
        postgres::{driver::NoTls, Config, Manager, Pool},
        Postgres,
    };
    let socket = std::path::PathBuf::from(
        std::env::var_os("AW_TEST_POSTGRES_SOCKET").expect("private PostgreSQL fixture"),
    );
    assert!(
        socket.is_absolute()
            && socket
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("aw-pg-test.")
    );
    let mut cfg = Config::new();
    cfg.host_path(&socket).user("fixture").dbname("postgres");
    let pool = Pool::builder(Manager::new(cfg.clone(), NoTls))
        .max_size(3)
        .build()
        .unwrap();
    let mut client = pool.get().await.unwrap();
    assert_eq!(
        client
            .query_one("SHOW data_directory", &[])
            .await
            .unwrap()
            .get::<_, String>(0),
        socket.join("data").to_str().unwrap()
    );
    client
        .batch_execute("CREATE SCHEMA aw; SET search_path=aw,pg_catalog")
        .await
        .unwrap();
    client.batch_execute(APP).await.unwrap();
    client.batch_execute("
        INSERT INTO aw_writers VALUES('test','accounts','local',5,true);
        CREATE TABLE aw_sessions(store_id text,tenant text,principal text NOT NULL,session_id text,
            created_at bigint NOT NULL,updated_at bigint NOT NULL,info bytea NOT NULL,active text,active_generation bigint,
            next_turn bigint NOT NULL DEFAULT 1,review boolean NOT NULL DEFAULT false,PRIMARY KEY(store_id,tenant,session_id));
        CREATE TABLE aw_facts(store_id text,tenant text,session_id text,turn_id bigint,step integer,kind text NOT NULL,
            fact bytea NOT NULL,PRIMARY KEY(store_id,tenant,session_id,turn_id,step),
            FOREIGN KEY(store_id,tenant,session_id) REFERENCES aw_sessions);
        SET search_path=pg_catalog;").await.unwrap();
    let op = operation();
    let namespace = op.writer().namespace().clone();
    let store = Postgres::from_pool(pool.clone(), namespace.clone())
        .schema("aw")
        .open()
        .await
        .unwrap();
    let peer = Postgres::connect(cfg, namespace).await.unwrap();
    assert!(
        Postgres::from_pool(pool.clone(), Namespace::new("test", "other").unwrap())
            .open()
            .await
            .is_err()
    );
    let local = PrincipalId::new("local").unwrap();
    let writer = Writer::new(op.writer().namespace().clone(), local, 5).unwrap();
    let sessions = store.sessions(&writer).unwrap();
    let remote = peer.sessions(&writer).unwrap();
    let mut tx = client.transaction().await.unwrap();
    let scope = store
        .in_transaction(&mut tx)
        .create(&writer, "Fixture", support::binding(&socket))
        .await
        .unwrap();
    let id = scope.session_id;
    assert!(remote.open(&id, "main").await.is_err());
    tx.commit().await.unwrap();
    let branch = sessions.open(&id, "main").await.unwrap();
    let stale = remote.open(&id, "main").await.unwrap();
    let past = aw_store::Fork::new(stale.view(), "past", 1).unwrap();
    support::drive(branch).await;
    let reopened = remote.open(&id, "main").await.unwrap();
    assert_eq!(reopened.view().history.turns[0].answer, "kept");
    assert_eq!(reopened.view().history.turns[0].invocations.len(), 1);
    assert_eq!(remote.list(None, 1).await.unwrap().items[0].id, id);
    assert!(sessions.fork(&past).await.is_err());
    let request = aw_store::Fork::new(reopened.view(), "alternate", 2).unwrap();
    for commit in [false, true] {
        let mut tx = client.transaction().await.unwrap();
        let dest = store
            .in_transaction(&mut tx)
            .fork(&writer, &request)
            .await
            .unwrap();
        tx.execute(
            "INSERT INTO aw.workflow(ticket,session_id) VALUES('fork',$1)",
            &[&dest.session_id],
        )
        .await
        .unwrap();
        if commit {
            tx.commit().await.unwrap();
        } else {
            tx.rollback().await.unwrap();
        }
        let other = remote.open(&dest.session_id, &dest.branch_id).await;
        if !commit {
            assert!(other.is_err());
            continue;
        }
        let other = other.unwrap();
        assert_eq!(
            other.view().history.turns[0].invocations,
            reopened.view().history.turns[0].invocations
        );
        assert!(sessions.fork(&request).await.is_err());
        support::drive(other).await;
        assert_eq!(
            remote
                .open(&dest.session_id, "main")
                .await
                .unwrap()
                .view()
                .history
                .turns
                .len(),
            2
        );
        assert_eq!(
            remote
                .open(&id, "main")
                .await
                .unwrap()
                .view()
                .history
                .turns
                .len(),
            1
        );
    }
    let active = aw_store::Fork::new(reopened.view(), "busy", 3).unwrap();
    let aw_agent_core::SessionJournal::Recorded(_, stale) = stale.journal() else {
        unreachable!()
    };
    let mut detached = reopened.view().history.turns[0].clone();
    detached.id = 2;
    detached.prompt = "race".into();
    let identity = reopened.view().history.turns[0].invocations[0]
        .identity
        .clone();
    let input = |turn_id| {
        aw_agent_core::TurnStart {
            turn_id,
            identity: identity.clone(),
            prompt: "race".into(),
        }
        .into()
    };
    assert!(stale.begin(input(1)).await.is_err());
    assert!(store
        .sessions(op.writer())
        .unwrap()
        .open(&id, "main")
        .await
        .is_err());
    let other = sessions.open(&id, "main").await.unwrap();
    let aw_agent_core::SessionJournal::Recorded(_, first) = reopened.journal() else {
        unreachable!()
    };
    let aw_agent_core::SessionJournal::Recorded(_, second) = other.journal() else {
        unreachable!()
    };
    let (left, right) = tokio::join!(first.begin(input(2)), second.begin(input(2)));
    assert_ne!(left.is_ok(), right.is_ok());
    assert!(sessions.fork(&active).await.is_err());
    assert!(
        sessions
            .open(&id, "main")
            .await
            .unwrap()
            .view()
            .history
            .needs_reconciliation
    );
    let winner = if left.is_ok() { first } else { second };
    let receipt = detached.invocations[0].clone();
    winner
        .start_invocation(
            2,
            InvocationStart::new(1, identity.clone(), receipt.tool_declarations).unwrap(),
        )
        .await
        .unwrap()
        .require_commit()
        .unwrap();
    let running = remote.inspect_active(&id, "main", 2).await.unwrap();
    assert!(running.detached.is_none() && running.receipts.has_unfinished_effect);
    client
        .batch_execute("SET search_path=aw,pg_catalog")
        .await
        .unwrap();
    for commit in [false, true] {
        let mut tx = client.transaction().await.unwrap();
        tx.execute(RESERVE, &[&op.request(), &op.entry()])
            .await
            .unwrap();
        let mut aw = store.in_transaction(&mut tx);
        assert!(aw.admit(&op, "wrong").await.is_err());
        aw.admit(&op, "r").await.unwrap();
        aw.check_writer(op.writer()).await.unwrap();
        let row = tx
            .query_one(&format!("{ITEM} FOR UPDATE"), &[])
            .await
            .unwrap();
        let key = link(&op, row.get(0), row.get(1), row.get(2), row.get(3)).unwrap();
        assert_eq!(tx.execute(LINK, &[&key]).await.unwrap(), 1);
        if commit {
            tx.commit().await.unwrap()
        } else {
            tx.rollback().await.unwrap()
        }
        for table in ["aw_invocations", "workflow"] {
            assert_eq!(
                client
                    .query_one(
                        &format!("SELECT count(*) FROM aw.{table} WHERE operation='op'"),
                        &[]
                    )
                    .await
                    .unwrap()
                    .get::<_, i64>(0),
                i64::from(commit)
            );
        }
    }
    // Discard the response. A second service inspects rather than dispatching.
    assert_eq!(
        peer.status(&op, "r").await.unwrap(),
        AdmissionStatus::Admitted
    );
    let mut tx = client.transaction().await.unwrap();
    peer.in_transaction(&mut tx)
        .check_writer(op.writer())
        .await
        .unwrap();
    let row = tx.query_one(ITEM, &[]).await.unwrap();
    assert!(link(&op, row.get(0), row.get(1), row.get(2), row.get(3)).is_none());
    assert!(peer.in_transaction(&mut tx).admit(&op, "r").await.is_err());
    tx.rollback().await.unwrap();
    client
        .execute("UPDATE aw.aw_writers SET generation=6", &[])
        .await
        .unwrap();
    assert!(store.status(&op, "r").await.is_err());
    assert!(sessions.open(&id, "main").await.is_err());
    winner
        .append(
            2,
            aw_agent_core::JournalEntry::InvocationFinished { record: receipt },
        )
        .await
        .unwrap();
    assert!(winner.finish(detached.into()).await.is_err());
    assert!(remote.inspect_active(&id, "main", 2).await.is_err());
    let successor = Writer::new(writer.namespace().clone(), writer.principal().clone(), 6).unwrap();
    let current = peer.sessions(&successor).unwrap();
    let retained = current.inspect_active(&id, "main", 2).await.unwrap();
    assert_eq!(retained.detached.unwrap().answer, "kept");
    assert!(!retained.receipts.has_unfinished_effect);
    assert!(current.inspect_active(&id, "main", 1).await.is_err());
    let blocked = current.open(&id, "main").await.unwrap();
    assert_eq!(blocked.view().history.turns.len(), 1);
    assert!(blocked.view().history.needs_reconciliation);
    assert!(winner
        .start_invocation(2, InvocationStart::new(2, identity, None).unwrap())
        .await
        .is_err());
}
