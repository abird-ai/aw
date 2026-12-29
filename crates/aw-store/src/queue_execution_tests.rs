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
    use aw_agent_core::budget::{ChatBudget, ChatScope, Period};
    store
        .install_chat_budgets(&[ChatBudget {
            scope: ChatScope::User,
            id: Some(actor.as_str().into()),
            workspace: None,
            default: false,
            attempts: 1,
            period: Period::Total,
        }])
        .unwrap();
    let a = store.create(&actor, "queued", binding(&state.0)).unwrap();
    let b = store
        .create(&actor, "independent", binding(&other_root))
        .unwrap();
    let (_, a_journal) = store.activate(&actor, &a.0.id, &a.1.id).unwrap();
    // The other owner uses the same user's canonical principal, not the
    // external key selected by the policy.
    let canonical =
        crate::stable_user_principal(&store.current_user(&actor).unwrap().user_id).unwrap();
    let other = identity(&canonical);
    let (_, b_journal) = store.activate(&canonical, &b.0.id, &b.1.id).unwrap();
    let start = TurnStart {
        turn_id: 1,
        prompt: "original".into(),
        identity: who.clone(),
    };

    let admitted = |target: &(SessionInfo, BranchInfo), request: &str| {
        super::run_matches_input_in(
            &store.connection().unwrap(),
            &target.0.id,
            &target.1.id,
            1,
            request,
        )
        .unwrap()
    };
    let permit = reserve_with_identity(&store, &a, "input-a", &who)
        .unwrap()
        .unwrap();
    assert_eq!(admitted(&a, "input-a"), None);
    b_journal
        .begin(TurnStart {
            identity: other.clone(),
            ..start.clone()
        })
        .await
        .unwrap();
    permit.run(a_journal.begin(start)).await.unwrap();
    // The same Turn number and prompt on the other root have no queued admission.
    assert_eq!(admitted(&a, "input-a"), Some(true));
    assert_eq!(admitted(&a, "input-b"), Some(false));
    assert_eq!(admitted(&b, "input-a"), None);
    let public = store.commit_event_page_after(&actor, 0, 512).unwrap();
    assert!(public
        .events
        .iter()
        .any(|e| e.kind == "llm.attempt_admitted"));
    assert!(public.events.iter().all(|e| e.kind != super::RUN_ADMITTED));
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
    // Both Turns passed admission, but only one can spend the last shared start.
    let start = JournalEntry::InvocationStarted {
        ordinal: 1,
        identity: who,
        tool_declarations: None,
    };
    let (left, right) = tokio::join!(
        a_journal.append(1, start.clone()),
        b_journal.append(
            1,
            JournalEntry::InvocationStarted {
                ordinal: 1,
                identity: other,
                tool_declarations: None,
            }
        )
    );
    let (winner, denied) = match (left, right) {
        (Ok(()), Err(error)) => (&a_journal, error),
        (Err(error), Ok(())) => (&b_journal, error),
        results => panic!("expected one reservation: {results:?}"),
    };
    assert!(matches!(
        denied,
        aw_agent_core::Error::Limit("User chat attempt budget exhausted")
    ));
    // The last model start also fences a newly proposed external effect.
    let record = ToolRecord {
        authored: None,
        call: ToolCall {
            id: "call".into(),
            name: "write".into(),
            arguments: serde_json::json!({}),
        },
        effect: ToolEffect::Write,
        execution_site: "local".into(),
        status: ToolStatus::Running,
        output: None,
    };
    assert!(matches!(
        winner
            .append(
                1,
                JournalEntry::ToolStarted {
                    record,
                    source: Some(ToolSourceEvidence::trusted_host())
                }
            )
            .await,
        Err(aw_agent_core::Error::Limit(
            "User chat attempt budget exhausted"
        ))
    ));
}

struct PrivateChildInput {
    origin: String,
    key: aw_control::OperationKey,
    child: crate::AgentSnapshot,
    target: (SessionInfo, BranchInfo),
    queue_id: String,
    input: crate::ActorInputAdmission,
}

fn accept_private_child_input(
    store: &SessionStore,
    actor: &PrincipalId,
    root: &Path,
) -> aw_agent_core::Result<PrivateChildInput> {
    use crate::InputAdmissionState::{Accepted, Dispatching, Prepared};
    let (parent, _, origin) = crate::harness_binding::tests::create(store, actor, root);
    let key: aw_control::OperationKey = "initial".parse().unwrap();
    let child = store.host_agent_create(
        actor,
        &origin,
        key.as_str(),
        &crate::AgentCreateContext {
            current_project_ref: store.agent_get(actor, &origin)?.project_ref,
            current_agent_ref: Some(origin.clone()),
            binding: parent.binding,
            auto_sandbox_ref: None,
            request_id: None,
            execution_site: "local".into(),
        },
        crate::AgentCreateRequest {
            task: Some("original".into()),
            ..Default::default()
        },
    )?;
    let selected = || store.created_turn(actor, &origin, &key);
    let keys = crate::ChildTurnKeys {
        creation: &key,
        send: None,
    };
    let cancellable = || store.cancellable_child_turn(actor, &origin, keys);
    assert!(selected().is_err());
    assert!(
        cancellable().is_err(),
        "a pending Input has no control target"
    );
    let bound = store.agent_execution_binding(actor, &child.canonical_ref)?;
    let target = {
        let c = store.connection()?;
        (
            crate::session_in(&c, bound.session_id())?,
            crate::branch_in(&c, bound.session_id(), bound.branch_id())?,
        )
    };
    let (session, branch) = &target;
    let epoch = store
        .workspace_writer(actor, None, &session.workspace_id)?
        .writer_epoch;
    let recipient = "r9g1a2g1";
    let queued = store
        .actor_queue_claim_next(actor, &session.id, &branch.id, "local", recipient, epoch)?
        .unwrap()
        .fact;
    let claim = queued.claim.as_ref().unwrap();
    let input = crate::ActorInputAdmission {
        request_id: crate::queued_input_request_id(&session.id, &queued.request.request_id),
        session_id: session.id.clone(),
        branch_id: branch.id.clone(),
        branch_head: branch.head.clone(),
        branch_revision: branch.revision,
        writer_epoch: epoch,
        turn_id: claim.turn_id,
        sender: recipient.into(),
        target: recipient.into(),
        message_id: claim.message_id,
        payload_sha256: queued.payload_sha256.clone(),
        priority: queued.request.priority,
        participant: None,
    };
    store.actor_input_prepare(actor, input.clone())?;
    store.actor_input_transition(actor, &input, Prepared, Accepted)?;
    store.actor_queue_ack(actor, &queued)?;
    store.actor_input_transition(actor, &input, Accepted, Dispatching)?;
    Ok(PrivateChildInput {
        origin,
        key,
        child,
        target,
        queue_id: queued.request.request_id,
        input,
    })
}

#[tokio::test]
async fn keyed_child_turn_rechecks_source_access() -> aw_agent_core::Result<()> {
    use crate::InputAdmissionState::{Dispatching, Settled};

    let state = StateDir::new();
    let store = SessionStore::open(&state.0)?;
    let actor = PrincipalId::new("local")?;
    let source_owner = PrincipalId::new("internal:fixture:source-owner")?;
    let (source, _) = store.create(&source_owner, "Source", binding(&state.0))?;
    store.grant(&source_owner, &source.id, &actor, Some(false))?;
    let PrivateChildInput {
        origin,
        key,
        child,
        target,
        queue_id,
        input,
    } = accept_private_child_input(&store, &actor, &state.0)?;
    let (session, branch) = &target;
    let keys = crate::ChildTurnKeys {
        creation: &key,
        send: None,
    };
    let selected = || store.created_turn(&actor, &origin, &key);
    let cancellable = || store.cancellable_child_turn(&actor, &origin, keys);
    let group =
        store.create_principal_group(&actor, None, "Readers", std::slice::from_ref(&actor))?;
    store.agent_access_set_ref(
        &actor,
        &child.canonical_ref,
        &group.reference,
        Some(crate::AgentPermissions::VIEW_ONLY),
        store.agent_get(&actor, &child.canonical_ref)?.rev,
    )?;
    let who = identity(&actor);
    let permit = reserve_with_identity(&store, &target, &queue_id, &who)?.unwrap();
    assert!(
        selected().is_err(),
        "Queue acceptance precedes journal admission"
    );
    let (_, journal) = store.activate(&actor, &session.id, &branch.id)?;
    assert!(
        cancellable().is_err(),
        "queue acceptance alone cannot select cancellation"
    );
    let start = TurnStart {
        turn_id: input.turn_id,
        prompt: "original".into(),
        identity: who,
    };
    permit.run(journal.begin(start.clone())).await?;

    let turn = cancellable()?;
    let cancel_key: aw_control::OperationKey = "stop-original".parse().unwrap();
    let retired = crate::AgentStateOrigin::new(&origin, Some(u64::MAX));
    let stale_parent =
        || store.child_cancel_prepare(&actor, retired, keys, &cancel_key, &turn, None);
    assert!(matches!(
        stale_parent(),
        Err(aw_agent_core::Error::Conflict(_))
    ));
    let prepare = |key| store.child_cancel_prepare(&actor, &origin, keys, key, &turn, None);
    let crate::AgentCancelStart::Prepared(stale) = prepare(&cancel_key)? else {
        panic!("unexpected replay")
    };
    let control = crate::ActorControlAdmission {
        request_id: stale.request_id().to_owned(),
        input_request_id: input.request_id.clone(),
        session_id: session.id.clone(),
        branch_id: branch.id.clone(),
        writer_epoch: input.writer_epoch,
        turn_id: input.turn_id,
        sender: input.sender.clone(),
        target: input.target.clone(),
        message_id: input.message_id + 1,
        action: crate::ActorControlAction::CancelTurn,
    };
    // Revoke an ACL entry after read-only preflight. The original Actor must
    // reject the stale Control generation even though the owner still has Control.
    store.agent_access_set_ref(
        &actor,
        turn.agent_ref(),
        &group.reference,
        None,
        store.agent_get(&actor, turn.agent_ref())?.rev,
    )?;
    assert!(matches!(
        store.actor_control_prepare_host(&actor, &stale, control.clone()),
        Err(aw_agent_core::Error::Denied(_))
    ));
    assert!(store
        .host_operation_get(&actor, &origin, cancel_key.as_str())?
        .is_none());

    // A retained source dependency is checked separately from ownership of this child and Input.
    store
        .connection()?
        .execute(
            "INSERT INTO node_dependencies(node_id,source_session,source_node)
         SELECT prompt_node,?2,?3 FROM runs WHERE session_id=?1 AND turn_id=?4",
            rusqlite::params![session.id, source.id, source.root_node, input.turn_id],
        )
        .unwrap();
    assert_eq!(selected()?, turn);
    assert_eq!(turn.agent_ref(), child.canonical_ref);
    let observer = crate::ObservationCaller::new(&actor, Some(&key));
    let read = || {
        store.observation_read(
            crate::SnapshotContent::Full,
            observer,
            &origin,
            turn.as_str(),
            None,
        )
    };
    let crate::ObservationOutcome::Snapshot { cursor, .. } = read()? else {
        panic!("expected the running Turn");
    };
    let wait = store.observation_watch(
        crate::SnapshotContent::Full,
        observer,
        &origin,
        turn.as_str(),
        &cursor,
        10_000,
    );
    let (response, revoked) = tokio::join!(biased; tokio::time::timeout(Duration::from_secs(2), wait),
        async { store.grant(&source_owner, &source.id, &actor, None) });
    revoked?;
    assert!(matches!(
        response.unwrap(),
        Err(aw_agent_core::Error::Denied(_))
    ));
    assert!(matches!(selected(), Err(aw_agent_core::Error::Denied(_))));
    assert!(matches!(read(), Err(aw_agent_core::Error::Denied(_))));
    let Some(crate::HostOperationReceipt::Create(receipt)) =
        store.host_operation_get(&actor, &origin, key.as_str())?
    else {
        panic!("expected the original creation receipt");
    };
    assert_eq!(
        receipt.initial_input.unwrap().state,
        aw_control::QueueState::Accepted
    );
    assert_eq!(
        receipt.agent_ref.as_deref(),
        Some(child.canonical_ref.as_str())
    );

    // Control has independent authority from reading Turn contents. Even while
    // source access is withdrawn, only the original Dispatching Input can enter.
    let crate::AgentCancelStart::Prepared(prepared) = prepare(&cancel_key)? else {
        panic!("unexpected replay")
    };
    let mismatch = crate::ActorControlAdmission {
        input_request_id: "other-input".into(),
        ..control.clone()
    };
    assert!(store
        .actor_control_prepare_host(&actor, &prepared, mismatch)
        .is_err());
    assert!(matches!(
        store.actor_control_prepare_host(&actor, &prepared, control.clone())?,
        crate::HostControlStart::Prepared(_)
    ));
    assert!(
        prepare(&cancel_key).is_err(),
        "unresolved custody cannot admit another signal"
    );
    store.actor_control_transition(
        &actor,
        &control,
        crate::ActorControlState::Prepared,
        crate::ActorControlState::Applied,
    )?;

    let fresh = "fresh-after-settlement".parse().unwrap();
    let crate::AgentCancelStart::Prepared(late) = prepare(&fresh)? else {
        panic!("unexpected replay of a fresh key")
    };
    journal
        .finish(crate::harness_binding::tests::completed(&start))
        .await?;
    store.actor_input_transition(&actor, &input, Dispatching, Settled)?;
    store.actor_queue_finalize(&actor, &input)?;
    assert_eq!(cancellable()?, turn);
    let crate::AgentCancelStart::Replay(replay) = stale_parent()? else {
        panic!("a settled Turn cannot accept another signal")
    };
    assert!(
        matches!(store.host_operation_get(&actor, &origin, cancel_key.as_str())?, Some(crate::HostOperationReceipt::Cancel { receipt, .. }) if receipt == replay)
    );
    let late_control = crate::ActorControlAdmission {
        request_id: late.request_id().to_owned(),
        message_id: control.message_id + 1,
        ..control
    };
    assert!(matches!(
        store.actor_control_prepare_host(&actor, &late, late_control),
        Err(aw_agent_core::Error::Denied(_))
    ));
    assert!(matches!(
        prepare(&fresh),
        Err(aw_agent_core::Error::Denied(_))
    ));
    assert!(store
        .host_operation_get(&actor, &origin, fresh.as_str())?
        .is_none());
    Ok(())
}

#[tokio::test]
async fn unreserved_child_turn_preserves_only_settled_observation() -> aw_agent_core::Result<()> {
    let state = StateDir::new();
    let store = SessionStore::open(&state.0)?;
    let actor = PrincipalId::new("local")?;
    let PrivateChildInput {
        origin, key, input, ..
    } = accept_private_child_input(&store, &actor, &state.0)?;
    let (_, journal) = store.activate(&actor, &input.session_id, &input.branch_id)?;
    let start = TurnStart {
        turn_id: input.turn_id,
        prompt: "original".into(),
        identity: identity(&actor),
    };
    let keys = crate::ChildTurnKeys {
        creation: &key,
        send: None,
    };
    let cancellable = || store.cancellable_child_turn(&actor, &origin, keys);
    // Older Runs lack a committed link to the original queue reservation.
    journal.begin(start.clone()).await?;
    assert!(store.created_turn(&actor, &origin, &key).is_err());
    assert!(cancellable().is_err());
    journal
        .finish(crate::harness_binding::tests::completed(&start))
        .await?;
    store.actor_input_transition(
        &actor,
        &input,
        crate::InputAdmissionState::Dispatching,
        crate::InputAdmissionState::Settled,
    )?;
    store.actor_queue_finalize(&actor, &input)?;
    let settled = store.created_turn(&actor, &origin, &key)?;
    assert!(cancellable().is_err());
    let cancel_key = "legacy-cancel".parse().unwrap();
    assert!(store
        .child_cancel_prepare(&actor, &origin, keys, &cancel_key, &settled, None)
        .is_err());
    assert!(store
        .host_operation_get(&actor, &origin, cancel_key.as_str())?
        .is_none());
    Ok(())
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
