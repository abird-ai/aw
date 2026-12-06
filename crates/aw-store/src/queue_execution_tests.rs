use super::{reserve_in, QueueExecutionPermit, QueueRootWait};
use crate::{BranchInfo, SessionBinding, SessionInfo, SessionStore, TrustedLocalDirectOptions};
use aw_agent_core::{
    AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity, JournalEntry, Message,
    PrincipalId, Role, ToolCall, ToolEffect, ToolRecord, ToolSourceEvidence, ToolStatus,
    TurnJournal, TurnStart,
};
use rusqlite::TransactionBehavior;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

struct StateDir(PathBuf);
impl StateDir {
    fn new() -> Self {
        Self(std::env::temp_dir().join(crate::id("aw-queue-root").unwrap()))
    }
}
impl Drop for StateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn direct_pair(path: &Path) -> (SessionStore, SessionStore) {
    // Two Store owners on independent SQLite connections see the same physical fence.
    drop(SessionStore::open(path).unwrap());
    let direct = || {
        SessionStore::open_trusted_local_direct(
            path,
            TrustedLocalDirectOptions {
                heartbeat_ttl: Duration::from_secs(30),
            },
        )
        .unwrap()
    };
    (direct(), direct())
}

fn binding(root: &Path) -> SessionBinding {
    SessionBinding {
        working_directory: root.into(),
        tool_root: root.into(),
        system_prompt: String::new(),
        profile_hint: "fixture".into(),
        model_hint: "model".into(),
        destination_fingerprint: "0".repeat(64),
    }
}

fn identity(actor: &PrincipalId) -> InvocationIdentity {
    InvocationIdentity {
        actor: actor.clone(),
        account_id: "fixture".into(),
        account_owner: AccountOwner::User(actor.clone()),
        payer: BillingOwner::User(actor.clone()),
        credential_custody: CredentialCustody::UserDevice("local".into()),
        credential_version: None,
        inference_executor: "local".into(),
        model: "model".into(),
        grant_revision: 1,
    }
}

fn reserve_with_identity(
    store: &SessionStore,
    target: &(SessionInfo, BranchInfo),
    request: &str,
    selected: &InvocationIdentity,
) -> aw_agent_core::Result<Option<QueueExecutionPermit>> {
    let mut connection = store.connection().unwrap();
    let process = connection.process.clone().unwrap();
    let tx = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    let reservation = reserve_in(
        &tx,
        &process,
        &aw_agent_core::InvocationScope {
            session_id: target.0.id.clone(),
            branch_id: target.1.id.clone(),
        },
        1,
        request,
        &format!("{:x}", Sha256::digest(b"original")),
        selected,
    )?;
    tx.commit().unwrap();
    Ok(reservation.map(|reservation| reservation.permit(store)))
}

#[tokio::test]
async fn reservation_fences_foreground_and_transfers_only_to_the_original_begin() {
    let state = StateDir::new();
    let (owner, peer) = direct_pair(&state.0);
    let actor = PrincipalId::new("local").unwrap();
    let binding = binding(&state.0);
    let queued = owner.create(&actor, "queued", binding.clone()).unwrap();
    let foreground = peer.create(&actor, "foreground", binding).unwrap();
    let (_, queued_journal) = owner.activate(&actor, &queued.0.id, &queued.1.id).unwrap();
    let (_, peer_journal) = peer
        .activate(&actor, &foreground.0.id, &foreground.1.id)
        .unwrap();
    let identity = identity(&actor);
    let start = |prompt: &str| TurnStart {
        prompt: prompt.into(),
        identity: identity.clone(),
        turn_id: 1,
    };
    let alternate = TurnStart {
        identity: InvocationIdentity {
            model: "alternate-model".into(),
            ..identity.clone()
        },
        ..start("original")
    };
    let reserve = |store: &SessionStore, target: &(SessionInfo, BranchInfo), request: &str| {
        reserve_with_identity(store, target, request, &identity)
    };
    let run_count = || -> usize {
        peer.connection()
            .unwrap()
            .query_row("SELECT count(*) FROM runs", [], |row| row.get(0))
            .unwrap()
    };

    let wait = QueueRootWait::new(&peer, &foreground.0.id, &identity);
    let audit_counts = || -> (i64, i64) {
        peer.coordination_connection().unwrap().query_row(
            "SELECT (SELECT count(*) FROM local_coordination_events), (SELECT count(*) FROM audit)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap()
    };
    assert!(!wait.blocked().unwrap());
    {
        let permit = reserve(&owner, &queued, "input-a").unwrap().unwrap();
        let before = audit_counts();
        for _ in 0..8 {
            assert!(wait.blocked().unwrap());
        }
        assert_eq!(audit_counts(), before);
        assert!(reserve(&owner, &queued, "input-a").unwrap().is_none());
        assert!(reserve(&peer, &foreground, "input-b").unwrap().is_none());
        assert!(peer_journal.begin(start("original")).await.is_err());
        // Even a foreground caller with the exact session, branch, Turn and prompt
        // must supply the claim's native permit.
        assert!(queued_journal.begin(start("original")).await.is_err());
        assert!(permit
            .run(queued_journal.begin(start("substituted")))
            .await
            .is_err());
        assert_eq!(run_count(), 0);
    }

    assert!(!wait.blocked().unwrap());

    // Model a delayed begin after its unspent reservation was released. Even
    // an identical successor belongs to another generation. The stale task
    // can neither start the Run nor release the successor when it drops.
    let stale = reserve(&owner, &queued, "input-a").unwrap().unwrap();
    stale.0.release_unused().unwrap();
    let current = reserve(&owner, &queued, "input-a").unwrap().unwrap();
    assert!(stale
        .run(queued_journal.begin(start("original")))
        .await
        .is_err());
    assert!(reserve(&peer, &foreground, "input-b").unwrap().is_none());
    assert_eq!(run_count(), 0);
    current
        .run(async {
            // Same actor, prompt and Turn, but a different valid provider selection.
            assert!(matches!(
                queued_journal.begin(alternate.clone()).await,
                Err(aw_agent_core::Error::Denied(
                    "queued Input root reservation differs from original admission"
                ))
            ));
            assert_eq!(run_count(), 0);
            assert!(reserve(&peer, &foreground, "input-b").unwrap().is_none());
            queued_journal.begin(start("original")).await.unwrap();
        })
        .await;
    assert_eq!(run_count(), 1);
    assert!(reserve(&peer, &foreground, "input-b").unwrap().is_none());
    assert!(peer_journal.begin(start("original")).await.is_err());
    assert_eq!(run_count(), 1);

    // A tool intent survives its owner. Recovery ends the Run, but the shared
    // root still requires inspection before another irreversible Queue claim.
    let call = ToolCall {
        id: "write-once".into(),
        name: "write".into(),
        arguments: serde_json::json!({ "path": "file" }),
    };
    let mut assistant = Message::text(2, Role::Assistant, "");
    assistant.tool_calls.push(call.clone());
    queued_journal
        .append(1, JournalEntry::Assistant { message: assistant })
        .await
        .unwrap();
    queued_journal
        .append(
            1,
            JournalEntry::ToolStarted {
                record: ToolRecord {
                    authored: None,
                    call,
                    effect: ToolEffect::Write,
                    execution_site: "local".into(),
                    status: ToolStatus::Running,
                    output: None,
                },
                source: Some(ToolSourceEvidence::trusted_host()),
            },
        )
        .await
        .unwrap();
    drop(queued_journal);
    drop(owner);
    peer.recover().unwrap();
    assert!(reserve(&peer, &foreground, "input-b").is_err());
    assert!(peer_journal.begin(start("original")).await.is_err());
    let (_, recovered) = peer
        .activate(&identity.actor, &queued.0.id, &queued.1.id)
        .unwrap();
    recovered
        .acknowledge("reviewed interrupted write".into())
        .await
        .unwrap();
    // The alternate selection is valid on this root when it owns the permit.
    let next = reserve_with_identity(&peer, &foreground, "input-b", &alternate.identity)
        .unwrap()
        .unwrap();
    next.run(peer_journal.begin(alternate)).await.unwrap();
    assert_eq!(run_count(), 2);
}

#[tokio::test]
async fn independent_root_can_start_while_an_unrelated_claim_is_reserved() {
    let state = StateDir::new();
    let store = SessionStore::open(&state.0).unwrap();
    let other_root = state.0.join("other-root");
    std::fs::create_dir(&other_root).unwrap();
    let actor = PrincipalId::new("local").unwrap();
    let who = identity(&actor);
    let a = store.create(&actor, "queued", binding(&state.0)).unwrap();
    let b = store
        .create(&actor, "independent", binding(&other_root))
        .unwrap();
    let (_, a_journal) = store.activate(&actor, &a.0.id, &a.1.id).unwrap();
    let (_, b_journal) = store.activate(&actor, &b.0.id, &b.1.id).unwrap();
    let start = TurnStart {
        turn_id: 1,
        prompt: "original".into(),
        identity: who.clone(),
    };

    let permit = reserve_with_identity(&store, &a, "input-a", &who)
        .unwrap()
        .unwrap();
    b_journal.begin(start.clone()).await.unwrap();
    permit.run(a_journal.begin(start)).await.unwrap();
    let roots: usize = store
        .connection()
        .unwrap()
        .query_row(
            "SELECT count(DISTINCT root_key) FROM runs WHERE status='running'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(roots, 2);
}

#[test]
fn readiness_survives_temporary_store_contention() {
    let state = StateDir::new();
    let (owner, peer) = direct_pair(&state.0);
    let actor = PrincipalId::new("local").unwrap();
    let (session, _) = owner.create(&actor, "waiting", binding(&state.0)).unwrap();
    let wait = QueueRootWait::new(&owner, &session.id, &identity(&actor));
    let ttl = Duration::from_secs(30);
    assert!(!wait.blocked().unwrap());

    let ordinary = peer
        .acquire_local_write_lease("store:ordinary-access", ttl)
        .unwrap();
    assert!(wait.blocked().unwrap());
    peer.settle_local_lease(&ordinary, false).unwrap();
    assert!(!wait.blocked().unwrap());

    let maintenance = peer
        .acquire_local_maintenance_lease("migration", ttl)
        .unwrap();
    assert!(wait.blocked().unwrap());
    peer.release_local_maintenance_lease(&maintenance).unwrap();
    assert!(!wait.blocked().unwrap());

    // WAL permits a read-only readiness snapshot while an independent SQLite
    // writer is active. The real admission must retry its write transaction.
    let mut raw = rusqlite::Connection::open(state.0.join("sessions.sqlite3")).unwrap();
    let writer = raw
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    assert!(!wait.blocked().unwrap());
    let Err(busy) = owner.connection() else {
        panic!("concurrent writer did not fence ordinary access")
    };
    assert!(crate::queue_store_contention(&busy), "{busy}");
    writer.rollback().unwrap();
    assert!(owner.connection().is_ok());
}
