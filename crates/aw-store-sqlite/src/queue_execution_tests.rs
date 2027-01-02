use super::{reserve_in, QueueExecutionPermit, QueueRootWait};
use crate::{
    BranchInfo, ChatSpend, SessionBinding, SessionInfo, SessionStore, TrustedLocalDirectOptions,
};
use aw_agent_core::{
    budget::{ChatBudget, ChatLimit, ChatScope, Period},
    AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity, InvocationStart,
    JournalEntry, Message, PrincipalId, Role, ToolCall, ToolEffect, ToolRecord, ToolSourceEvidence,
    ToolStatus, TurnJournal, TurnStart,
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
        store,
        &tx,
        &process,
        &aw_agent_core::InvocationScope {
            session_id: target.0.id.clone(),
            branch_id: target.1.id.clone(),
        },
        1,
        (request, &format!("{:x}", Sha256::digest(b"original"))),
        selected,
    )?;
    tx.commit().unwrap();
    Ok(reservation
        .continue_value()
        .map(|reservation| reservation.permit(store)))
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
        assert!(peer_journal.begin(start("original").into()).await.is_err());
        // Even a foreground caller with the exact session, branch, Turn and prompt
        // must supply the claim's native permit.
        assert!(queued_journal
            .begin(start("original").into())
            .await
            .is_err());
        assert!(permit
            .run(queued_journal.begin(start("substituted").into()))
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
        .run(queued_journal.begin(start("original").into()))
        .await
        .is_err());
    assert!(reserve(&peer, &foreground, "input-b").unwrap().is_none());
    assert_eq!(run_count(), 0);
    current
        .run(async {
            // Same actor, prompt and Turn, but a different valid provider selection.
            assert!(matches!(
                queued_journal.begin(alternate.clone().into()).await,
                Err(aw_agent_core::Error::Denied(
                    "queued Input root reservation differs from original admission"
                ))
            ));
            assert_eq!(run_count(), 0);
            assert!(reserve(&peer, &foreground, "input-b").unwrap().is_none());
            queued_journal
                .begin(start("original").into())
                .await
                .unwrap();
        })
        .await;
    assert_eq!(run_count(), 1);
    assert!(reserve(&peer, &foreground, "input-b").unwrap().is_none());
    assert!(peer_journal.begin(start("original").into()).await.is_err());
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
    assert!(peer_journal.begin(start("original").into()).await.is_err());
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
    next.run(peer_journal.begin(alternate.into()))
        .await
        .unwrap();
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
    store
        .install_chat_budgets(&[ChatBudget {
            scope: ChatScope::User,
            id: Some(actor.as_str().into()),
            workspace: None,
            default: false,
            limit: ChatLimit::Attempts(2),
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
    // The first claim holds one shared allowance even before mailbox ACK.
    // A second claim takes the last one. Dropping it must unblock admission.
    let second = reserve_with_identity(&store, &b, "input-b", &other)
        .unwrap()
        .unwrap();
    let block = b_journal.next_chat_budget_block().unwrap().unwrap();
    assert!(block.awaiting_settlement);
    let wait =
        QueueRootWait::budget(&store, &store.connection().unwrap(), block, crate::now()).unwrap();
    assert!(wait.blocked().unwrap());
    drop(second);
    assert!(!wait.blocked().unwrap());
    assert!(b_journal.next_chat_budget_block().unwrap().is_none());
    b_journal
        .begin(
            TurnStart {
                identity: other.clone(),
                ..start.clone()
            }
            .into(),
        )
        .await
        .unwrap();
    permit.run(a_journal.begin(start.into())).await.unwrap();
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
    // Both admitted roots can spend their own provisionally held slot.
    let (left, right) = tokio::join!(
        a_journal.start_invocation(1, InvocationStart::new(1, who, None).unwrap()),
        b_journal.start_invocation(1, InvocationStart::new(1, other, None).unwrap()),
    );
    left.unwrap().require_commit().unwrap();
    right.unwrap().require_commit().unwrap();
    assert!(matches!(
        b_journal.next_chat_budget_block().unwrap().unwrap().reason,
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
        a_journal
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

fn store_budget(limit: ChatLimit, period: Period) -> ChatBudget {
    ChatBudget {
        scope: ChatScope::Store,
        id: None,
        workspace: None,
        default: false,
        limit,
        period,
    }
}

fn spend(tokens: u64, usd_micros: u64) -> ChatSpend {
    ChatSpend {
        tokens: Some(tokens),
        usd_micros: Some(usd_micros),
    }
}

#[test]
fn hard_chat_budgets_refuse_missing_or_oversized_bounds() -> aw_agent_core::Result<()> {
    use aw_agent_core::Error;

    let store = SessionStore::in_memory()?;
    let rules = [
        ChatBudget {
            scope: ChatScope::Project,
            id: Some("/work/./project/".into()),
            ..store_budget(ChatLimit::Tokens(59), Period::Daily)
        },
        store_budget(ChatLimit::UsdMicros(1_000_000), Period::Monthly),
    ];
    assert!(matches!(
        store.install_chat_budgets(&rules),
        Err(Error::Denied(_))
    ));
    let maximum = spend(60, 600_000);
    for partial in [
        ChatSpend {
            tokens: None,
            ..maximum
        },
        ChatSpend {
            usd_micros: None,
            ..maximum
        },
    ] {
        assert!(matches!(
            store.install_bounded_chat_budgets(&rules, partial),
            Err(Error::Denied(_))
        ));
    }
    // Failed installs leave the owner free to supply both bounds. Even a
    // fresh daily allowance cannot admit a 60-token request against 59.
    let _owner = store.install_bounded_chat_budgets(&rules, maximum)?;
    let actor = PrincipalId::new("local")?;
    let (session, branch) =
        store.create(&actor, "oversized", binding(Path::new("/work/project")))?;
    let (_, journal) = store.activate(&actor, &session.id, &branch.id)?;
    let block = journal.next_chat_budget_block()?.unwrap();
    assert!(matches!(
        block.reason,
        Error::Limit("one chat request exceeds the entire budget")
    ));
    assert_eq!(block.renews_at, None);
    let (other, branch) = store.create(&actor, "other", binding(Path::new("/work/project-b")))?;
    let (_, journal) = store.activate(&actor, &other.id, &branch.id)?;
    assert!(journal.next_chat_budget_block()?.is_none());
    Ok(())
}

#[tokio::test]
async fn crash_releases_pre_intent_hold_but_overrun_survives_reset() -> aw_agent_core::Result<()> {
    let store = SessionStore::in_memory()?;
    let mut rules = [
        store_budget(ChatLimit::Attempts(2), Period::Total),
        store_budget(ChatLimit::Tokens(100), Period::Monthly),
    ];
    let owner = store.install_bounded_chat_budgets(&rules, spend(60, 600_000))?;
    let actor = PrincipalId::new("local")?;
    let (session, branch) = store.create(&actor, "recovery", binding(Path::new("/project")))?;
    let (_, journal) = store.activate(&actor, &session.id, &branch.id)?;
    let mut turn = crate::harness_binding::tests::turn_start(&actor);
    journal.begin(turn.clone().into()).await?;
    let pending = owner.status(&journal)?;
    assert_eq!(pending.balances[1].held, 60);
    assert!(pending.block.unwrap().awaiting_settlement);
    drop(journal);
    store.recover()?;

    let (_, journal) = store.activate(&actor, &session.id, &branch.id)?;
    assert_eq!(owner.status(&journal)?.balances[1].available, Some(100));
    turn.turn_id = 2;
    let intent = InvocationStart::new(1, turn.identity.clone(), None)?;
    journal.begin(turn.into()).await?;
    journal
        .start_invocation(2, intent)
        .await?
        .require_commit()?;
    drop(journal);
    store.recover()?;

    // The prior month's hold no longer counts, but 61 disproves the bound of 60.
    let next_month = Period::Monthly.window(crate::now())?.1.unwrap();
    let after_reset = || {
        let step = crate::chat_budget::ChatStep {
            session: &session.id,
            branch: &branch.id,
            turn: 3,
            actor: &actor,
            retry: None,
        };
        let c = store.connection()?;
        store.chat_budget_block(&c, step, next_month)
    };
    assert!(after_reset()?.is_none());
    // The permanent overrun must outrank an earlier adjustable lifetime cap.
    rules[0].limit = ChatLimit::Attempts(1);
    owner.update_limits(&owner.rules()?, &rules)?;
    assert!(after_reset()?.unwrap().adjustable);
    owner.settle(&session.id, 2, 1, spend(61, 150_000))?;
    let block = after_reset()?.unwrap();
    assert!(matches!(
        block.reason,
        aw_agent_core::Error::Limit("chat settlement exceeded the trusted executor bound")
    ));
    assert_eq!(block.renews_at, None);
    assert!(!block.awaiting_settlement);
    assert!(!block.adjustable);
    Ok(())
}

#[tokio::test]
async fn zero_bound_cannot_hide_missing_lifetime_spend() -> aw_agent_core::Result<()> {
    use aw_agent_core::Error;

    let state = StateDir::new();
    let actor = PrincipalId::new("local")?;
    let mut turn = crate::harness_binding::tests::turn_start(&actor);
    let intent = InvocationStart::new(1, turn.identity.clone(), None)?;
    let original = [store_budget(ChatLimit::Tokens(60), Period::Total)];
    let (session, branch) = {
        let store = SessionStore::open(&state.0)?;
        let _owner = store.install_bounded_chat_budgets(&original, spend(60, 0))?;
        let (session, branch) = store.create(&actor, "history", binding(&state.0))?;
        let (_, journal) = store.activate(&actor, &session.id, &branch.id)?;
        journal.begin(turn.clone().into()).await?;
        journal
            .start_invocation(1, intent.clone())
            .await?
            .require_commit()?;
        (session, branch)
    };
    {
        // Reopen recovers the receipt as terminal but unsettled.
        let store = SessionStore::open(&state.0)?;
        let owner = store.install_bounded_chat_budgets(&original, spend(60, 0))?;
        let (_, journal) = store.activate(&actor, &session.id, &branch.id)?;
        let wait = || {
            let block = journal.next_chat_budget_block()?.unwrap();
            QueueRootWait::budget(&store, &*store.connection()?, block, crate::now())
        };
        let parked = wait()?;
        assert!(parked.blocked()?);
        drop(owner);
        assert!(!parked.blocked()?);
        assert!(matches!(wait(), Err(Error::Limit(_))));
    }
    {
        // A later owner dispatched without a token reservation.
        let store = SessionStore::open(&state.0)?;
        let (_, journal) = store.activate(&actor, &session.id, &branch.id)?;
        turn.turn_id = 2;
        journal.begin(turn.into()).await?;
        journal
            .start_invocation(2, intent)
            .await?
            .require_commit()?;
    }
    let store = SessionStore::open(&state.0)?;
    let mut rules = [
        store_budget(ChatLimit::Attempts(3), Period::Total),
        store_budget(ChatLimit::Tokens(100), Period::Total),
    ];
    let owner = store.install_bounded_chat_budgets(&rules, spend(0, 0))?;
    owner.settle(&session.id, 1, 1, spend(40, 0))?;
    let (_, journal) = store.activate(&actor, &session.id, &branch.id)?;
    // The first debit reaches the lowered cap. Admission still needs the
    // second receipt, even though the next request costs at most zero.
    rules[1].limit = ChatLimit::Tokens(40);
    let revision = owner.update_limits(&owner.rules()?, &rules)?;
    let report = owner.status(&journal)?;
    assert_eq!(report.balances[1].spent, 40);
    assert_eq!(report.balances[1].available, None);
    assert!(!journal.next_chat_budget_block()?.unwrap().adjustable);

    rules[0].limit = ChatLimit::Attempts(2);
    owner.update_limits(&revision, &rules)?;
    let block = journal.next_chat_budget_block()?.unwrap();
    assert!(matches!(
        QueueRootWait::budget(&store, &*store.connection()?, block, crate::now()),
        Err(Error::Limit("chat token budget exhausted or reserved"))
    ));
    Ok(())
}

#[tokio::test]
async fn competing_roots_hold_unknown_chat_spend_until_settled() -> aw_agent_core::Result<()> {
    use aw_agent_core::Error;

    let state = StateDir::new();
    let store = SessionStore::open(&state.0)?;
    let rules = [
        store_budget(ChatLimit::UsdMicros(1_000_000), Period::Total),
        store_budget(ChatLimit::Tokens(120), Period::Total),
    ];
    let owner = store.install_bounded_chat_budgets(&rules, spend(60, 600_000))?;
    let actor = PrincipalId::new("local")?;
    let open = |name: &str| -> aw_agent_core::Result<_> {
        let root = state.0.join(name);
        std::fs::create_dir(&root).unwrap();
        let (session, branch) = store.create(&actor, name, binding(&root))?;
        let (_, journal) = store.activate(&actor, &session.id, &branch.id)?;
        Ok(journal)
    };
    let (a, b) = (open("left")?, open("right")?);
    let turn = || TurnStart {
        turn_id: 1,
        prompt: "original".into(),
        identity: identity(&actor),
    };
    let start = |ordinal| InvocationStart::new(ordinal, identity(&actor), None).unwrap();
    // Both token reservations fit, but two $0.60 holds exceed $1.
    let (winner, waiting) = match tokio::join!(a.begin(turn().into()), b.begin(turn().into())) {
        (Ok(_), Err(Error::Limit(_))) => (&a, &b),
        (Err(Error::Limit(_)), Ok(_)) => (&b, &a),
        results => panic!("expected one reservation: {results:?}"),
    };
    let opening = owner.status(waiting)?;
    assert_eq!(
        (opening.balances[0].spent, opening.balances[0].held),
        (0, 600_000)
    );
    winner
        .start_invocation(1, start(1))
        .await?
        .require_commit()?;

    // The other root is parked behind the live invocation's $0.60 hold.
    let block = waiting.next_chat_budget_block()?.unwrap();
    let wait = QueueRootWait::budget(&store, &*store.connection()?, block, crate::now())?;
    let original = owner.rules()?;
    let mut raised = original.to_vec();
    raised[0].limit = ChatLimit::UsdMicros(1_200_000);
    raised[1].period = Period::Daily;
    assert!(matches!(
        owner.update_limits(&original, &raised),
        Err(Error::Denied(_))
    ));
    store.ensure_chat_budgets(&rules)?;
    assert!(wait.blocked()?);
    raised[1].period = Period::Total;
    let updated = owner.update_limits(&original, &raised)?;
    assert!(!wait.blocked()?);
    assert!(waiting.next_chat_budget_block()?.is_none());
    store.ensure_chat_budgets(&raised)?;
    assert!(matches!(
        store.ensure_chat_budgets(&rules),
        Err(Error::Conflict(_))
    ));

    // Lowering fences the next admission, not the running request. A stale
    // writer cannot raise it again even though the amounts match its snapshot.
    let restored = owner.update_limits(&updated, &rules)?;
    assert!(matches!(
        owner.update_limits(&original, &raised),
        Err(Error::Conflict(_))
    ));
    let unknown = JournalEntry::InvocationFinished {
        record: aw_agent_core::InvocationRecord {
            ordinal: 1,
            identity: identity(&actor),
            tool_declarations: None,
            meta: None,
            outcome: "failed_or_cancelled".into(),
            usage_verified: false,
        },
    };
    let actual = spend(40, 150_000);
    let settle = |charge| owner.settle(winner.session_id(), 1, 1, charge);
    assert!(settle(actual).is_err());
    winner.append(1, unknown.clone()).await?;
    let report = owner.status(waiting)?;
    assert!(report.block.unwrap().awaiting_settlement);
    let usd = &report.balances[0];
    assert_eq!(
        (usd.spent, usd.held, usd.available),
        (0, 600_000, Some(400_000))
    );
    assert!(matches!(
        waiting.begin(turn().into()).await,
        Err(Error::Limit(_))
    ));

    settle(ChatSpend {
        usd_micros: None,
        ..actual
    })?;
    assert!(matches!(
        waiting.begin(turn().into()).await,
        Err(Error::Limit("chat USD budget exhausted or reserved"))
    ));
    settle(actual)?;
    assert!(matches!(
        settle(spend(40, 500_000)),
        Err(Error::Conflict(_))
    ));
    settle(actual)?;
    // Settling spend doesn't make the unknown provider result safe to retry.
    assert!(matches!(
        winner.start_invocation(1, start(2)).await,
        Err(Error::Denied(_))
    ));
    waiting.begin(turn().into()).await?;
    waiting
        .start_invocation(1, start(1))
        .await?
        .require_commit()?;
    waiting.append(1, unknown).await?;
    owner.settle(waiting.session_id(), 1, 1, actual)?;
    // $0.70 remains, but only 40 tokens.
    let report = owner.status(waiting)?;
    assert!(!report.block.unwrap().awaiting_settlement);
    assert_eq!(report.balances[0].available, Some(700_000));
    assert_eq!(report.balances[1].available, Some(40));
    // A fully spent lifetime ceiling cannot clear by settlement or time.
    // Wait only for the installing owner, not unrelated Store traffic.
    let block = waiting.next_chat_budget_block()?.unwrap();
    let wait = QueueRootWait::budget(&store, &*store.connection()?, block, crate::now())?;
    store.signal_event_wake();
    assert!(wait.blocked()?);
    let updated = owner.update_limits(&restored, &raised)?;
    assert!(!wait.blocked()?);
    assert!(matches!(
        waiting.next_chat_budget_block()?.unwrap().reason,
        Error::Limit("chat token budget exhausted or reserved")
    ));
    raised[1].limit = ChatLimit::Tokens(200);
    owner.update_limits(&updated, &raised)?;
    assert!(waiting.next_chat_budget_block()?.is_none());
    Ok(())
}

#[tokio::test]
async fn late_chat_settlement_debits_only_the_original_windows() -> aw_agent_core::Result<()> {
    use crate::{
        chat_budget::ChatStep, ActorQueueRequest, QueueAdmission, QueueDriverInput, QueueTarget,
    };
    use aw_agent_core::Error;

    const DAY: i64 = 86_400_000_000;
    let midnight = 2 * DAY; // 1970-01-03 00:00 UTC
    let quarter_past = midnight + 900_000_000;
    let february = 31 * DAY;
    let rules = [
        ChatBudget {
            scope: ChatScope::UserWorkspace,
            ..store_budget(ChatLimit::Tokens(60), Period::Daily)
        },
        ChatBudget {
            scope: ChatScope::Workspace,
            ..store_budget(ChatLimit::Tokens(100), Period::Monthly)
        },
        store_budget(
            ChatLimit::UsdMicros(1_000_000),
            Period::Interval {
                seconds: 3600,
                anchor_seconds: 900,
            },
        ),
        store_budget(ChatLimit::UsdMicros(1_200_000), Period::Total),
    ];
    let maximum = spend(60, 600_000);
    let state = StateDir::new();
    let mut agent = crate::input_history::tests::new_agent()?;
    let actor = agent.actor().clone();
    let session = {
        let store = SessionStore::open(&state.0)?;
        let _owner = store.install_bounded_chat_budgets(&rules, maximum)?;
        let (session, branch) = store.create(&actor, "interrupted", binding(&state.0))?;
        let (_, journal) = store.activate(&actor, &session.id, &branch.id)?;
        journal
            .begin(
                TurnStart {
                    turn_id: 1,
                    prompt: "original".into(),
                    identity: identity(&actor),
                }
                .into(),
            )
            .await?;
        // Seed the immutable intent one microsecond before midnight. Lose
        // the owner before any result, leaving recovery to classify it.
        let start = JournalEntry::InvocationStarted {
            ordinal: 1,
            identity: identity(&actor),
            tool_declarations: None,
        };
        let c = store.connection()?;
        c.execute(
            "INSERT INTO run_events(run_id,kind,payload,created_at)
             SELECT id,'invocation_started',?1,?2 FROM runs WHERE session_id=?3 AND turn_id=1",
            rusqlite::params![crate::json(&start)?, midnight - 1, session.id],
        )
        .unwrap();
        c.execute(
            "INSERT INTO invocation_receipts(
                 run_id,ordinal,identity_json,state,reserved_tokens,reserved_usd_micros)
             SELECT id,1,identity_json,'started',?1,?2 FROM runs WHERE session_id=?3 AND turn_id=1",
            rusqlite::params![maximum.tokens, maximum.usd_micros, session.id],
        )
        .unwrap();
        session
    };
    let store = SessionStore::open(&state.0)?;
    let owner = store.install_bounded_chat_budgets(&rules, maximum)?;
    let settle = |actual| owner.settle(&session.id, 1, 1, actual);
    // A different Session draws from the same user's day and Workspace's month.
    let (queued, branch) = store.create(&actor, "queued", binding(&state.0))?;
    let (view, handle) = store.activate(&actor, &queued.id, &branch.id)?;
    agent.load_history(view.history, Some(std::sync::Arc::new(handle)))?;
    let epoch = store
        .workspace_writer(&actor, None, &queued.workspace_id)?
        .writer_epoch;
    let pending = store.actor_queue_enqueue(
        &actor,
        ActorQueueRequest {
            request_id: "monthly".into(),
            session_id: queued.id.clone(),
            branch_id: branch.id.clone(),
            recipient_site: "local".into(),
            sender: "r9g1a1g1".into(),
            message_id: 1,
            writer_epoch: epoch,
            target: QueueTarget::Auto,
            priority: 0,
        },
        "original",
    )?;
    let block = |at| {
        let c = store.connection()?;
        store.chat_budget_block(
            &c,
            ChatStep {
                session: &queued.id,
                branch: &branch.id,
                turn: agent.next_turn_id(),
                actor: &actor,
                retry: None,
            },
            at,
        )
    };
    // Neither shorter renewal releases the unknown monthly token hold.
    assert!(matches!(
        settle(ChatSpend::default()),
        Err(Error::Denied(_))
    ));
    for at in [midnight, quarter_past, february - 1] {
        assert_eq!(block(at)?.unwrap().renews_at, Some(february));
    }
    assert!(block(february)?.is_none());

    let tokens = ChatSpend {
        tokens: Some(40),
        usd_micros: None,
    };
    settle(tokens)?;
    settle(tokens)?;
    // A conflicting correction cannot settle the missing USD half either.
    assert!(matches!(
        settle(spend(41, 400_000)),
        Err(Error::Conflict(_))
    ));
    for at in [midnight, quarter_past - 1] {
        assert_eq!(block(at)?.unwrap().renews_at, Some(quarter_past));
    }
    assert!(block(quarter_past)?.is_none());

    // With 40 spent, 99 cannot fit another 60. The Workspace reset takes
    // precedence over both the user's daily reset and the lifetime USD hold.
    let mut tighter = rules.clone();
    tighter[1].limit = ChatLimit::Tokens(99);
    tighter[3].limit = ChatLimit::UsdMicros(1_000_000);
    let revision = owner.update_limits(&owner.rules()?, &tighter)?;
    let january = block(midnight - 1)?.unwrap();
    assert!(!january.awaiting_settlement);
    assert_eq!(january.renews_at, Some(february));
    assert_eq!(block(quarter_past)?.unwrap().renews_at, Some(february));

    // All timed debits have expired at February's boundary and at the live
    // driver's clock. Neither gives the driver permission to take the Input.
    let remaining = block(february)?.unwrap();
    assert!(remaining.awaiting_settlement);
    assert_eq!(remaining.renews_at, None);
    let claim = || {
        store.actor_queue_claim_selected_for_driver(
            &agent,
            &agent.journal_scope()?.unwrap(),
            "local",
            "r9g1a2g1",
            epoch,
            None,
            &agent.default_identity()?,
            QueueDriverInput::Next,
        )
    };
    let QueueAdmission::Deferred(parked) = claim()? else {
        panic!("the lifetime USD hold must keep the Input pending");
    };
    // Repeating the token receipt cannot release the missing USD charge
    // or cause an unnecessary admission attempt.
    settle(tokens)?;
    assert!(parked.renewal_delay().is_some());
    assert_eq!(
        store.actor_queue_fact(&actor, &queued.id, "monthly")?,
        pending
    );
    let usd = ChatSpend {
        tokens: None,
        usd_micros: Some(400_000),
    };
    settle(usd)?;
    assert_eq!(parked.renewal_delay(), None);
    let QueueAdmission::Claimed((claimed, permit)) = claim()? else {
        panic!("settlement leaves exactly one request available");
    };
    assert_eq!(claimed.fact.request, pending.request);
    drop(permit);
    owner.update_limits(&revision, &rules)?;
    settle(usd)?;
    // Exactly 60 monthly tokens and $0.60 in the original hour remain.
    // The old day is still spent; the new one can admit exactly one call.
    assert_eq!(block(midnight - 1)?.unwrap().renews_at, Some(midnight));
    assert!(block(midnight)?.is_none());
    let charges: (u32, String, u64, u64) = store
        .connection()?
        .query_row(
            "SELECT count(*),min(state),sum(settled_tokens),sum(settled_usd_micros)
             FROM invocation_receipts",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(charges, (1, "unknown".into(), 40, 400_000));
    assert!(matches!(
        block(0)?.unwrap().reason,
        Error::Limit("chat budget clock moved behind a recorded period")
    ));
    Ok(())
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
    assert!(journal.input_activity()?.accepted_executions.is_empty());
    permit.run(journal.begin(start.clone().into())).await?;
    assert_eq!(
        journal.input_activity()?.accepted_executions[&queue_id].status,
        crate::TurnStatus::Running
    );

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
    assert!(journal.input_activity()?.accepted_executions.is_empty());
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
        .finish(crate::harness_binding::tests::completed(&start).into())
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
    journal.begin(start.clone().into()).await?;
    assert!(store.created_turn(&actor, &origin, &key).is_err());
    assert!(cancellable().is_err());
    journal
        .finish(crate::harness_binding::tests::completed(&start).into())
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
        .acquire_local_maintenance_lease("maintenance", ttl)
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
