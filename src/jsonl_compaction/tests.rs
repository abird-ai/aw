use super::*;
use aw_agent_core::{
    AccountDescriptor, AgentOptions, CompletionFuture, CompletionMeta, DeltaSink, Message,
    PrincipalId, Provider, ProviderAccounts,
};
use aw_store_api::{SessionBackend, SessionBinding};
use aw_store_jsonl::JsonlStore;
use std::{
    future::pending,
    sync::atomic::{AtomicUsize, Ordering},
};

#[derive(Default)]
struct LocalEcho(AtomicUsize);
impl Provider for LocalEcho {
    fn stream<'a>(
        &'a self,
        _: &'a [Message],
        _: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            self.0.fetch_add(1, Ordering::SeqCst);
            sink("fixture answer")?;
            Ok(CompletionMeta {
                finish_reason: "stop".into(),
                ..Default::default()
            })
        })
    }
}

fn binding(root: &std::path::Path, opts: &AgentOptions) -> SessionBinding {
    SessionBinding {
        working_directory: root.to_owned(),
        tool_root: root.to_owned(),
        system_prompt: opts.system_prompt.clone(),
        profile_hint: opts.profile.clone(),
        model_hint: opts.model.clone(),
        destination_fingerprint: "a".repeat(64),
    }
}

#[tokio::test]
async fn fresh_compaction_needs_the_retained_payer_but_apply_does_not() -> Result<()> {
    let root = crate::test_support::temp_dir("compact-payer");
    let store = JsonlStore::open(&root)?;
    let owner = PrincipalId::new("local")?;
    let opts = AgentOptions::new("fixture", "echo");
    let (session, _, cursor) = store.create(&owner, "compact", binding(&root, &opts))?;
    let accounts = ProviderAccounts::new("local")?;
    let account = AccountDescriptor::personal("fixture", owner.clone(), "local", ["echo".into()]);
    accounts.register(account.clone(), Arc::new(LocalEcho::default()))?;
    let mut original =
        Agent::builder_from_selection(accounts.select(&owner, "fixture", "echo")?, opts.clone())
            .build()?;
    original.load_history(cursor.view()?.history, Some(cursor.journal()))?;
    for prompt in ["one", "two", "three"] {
        original.prompt(prompt, pending(), |_| Ok(())).await?;
    }
    let log = root.join(format!("{}.jsonl", session.id));
    let before = std::fs::read(&log)?;
    let provider = Arc::new(LocalEcho::default());
    accounts.register(account, provider.clone())?;
    let selected = accounts.select(&owner, "fixture", "echo")?;
    let mut explicit_only =
        Agent::builder_for_explicit_selection(owner.clone(), selected.clone(), opts.clone())
            .build()?;
    let policy = CompactionPolicy {
        keep_recent: 2,
        ..CompactionPolicy::default()
    };
    assert!(compact(&mut original, &cursor, &policy).await.is_err());
    assert!(compact(&mut explicit_only, &cursor, &policy).await.is_err());
    assert_eq!(provider.0.load(Ordering::SeqCst), 0);
    assert_eq!(std::fs::read(&log)?, before);

    let mut current = Agent::builder_from_selection(selected.clone(), opts).build()?;
    assert_eq!(compact(&mut current, &cursor, &policy).await?, 1);
    assert_eq!(provider.0.load(Ordering::SeqCst), 1);

    // Settle the next cut without applying it, then remove all provider authority.
    let policy = CompactionPolicy {
        keep_recent: 1,
        ..policy
    };
    let plan = CompactionPlan::prepare(&cursor.view()?.history, &session.id, "settled", &policy)?;
    let journal = cursor.compaction_journal(plan.clone())?;
    let result = current
        .summary_executor()?
        .execute(&selected, &plan.input, journal.as_ref(), pending())
        .await?;
    assert_eq!(result.outcome, Outcome::Completed);
    assert_eq!(provider.0.load(Ordering::SeqCst), 2);
    accounts.revoke("fixture")?;
    drop((journal, current, original, cursor, store));
    let reopened = JsonlStore::open(&root)?;
    #[cfg(feature = "durable")]
    assert!(matches!(
        crate::sessions::JsonlPersistentSession::create(
            reopened.clone(),
            owner.clone(),
            session.binding.clone(),
            "sibling"
        ),
        Err(Error::Denied(_))
    ));
    let cursor = reopened.open(&owner, &session.id, "main")?;
    assert_eq!(compact(&mut explicit_only, &cursor, &policy).await?, 2);
    assert_eq!(cursor.view()?.history.next_turn_id, 4);
    assert_eq!(cursor.compaction_ready()?, None);
    assert_eq!(provider.0.load(Ordering::SeqCst), 2);
    drop((explicit_only, cursor, reopened));
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[tokio::test]
async fn compaction_is_not_a_session_or_storage_owner_switch() -> Result<()> {
    let root = crate::test_support::temp_dir("compact-origin");
    let other = crate::test_support::temp_dir("compact-independent");
    let store = JsonlStore::open(&root)?;
    let owner = PrincipalId::new("local")?;
    let opts = AgentOptions::new("fixture", "echo");
    let (session, _, cursor) = store.create(&owner, "origin", binding(&root, &opts))?;
    let (_, _, sibling) = store.create(&owner, "sibling", binding(&root, &opts))?;
    let accounts = ProviderAccounts::new("local")?;
    let provider = Arc::new(LocalEcho::default());
    accounts.register(
        AccountDescriptor::personal("fixture", owner.clone(), "local", ["echo".into()]),
        provider.clone(),
    )?;
    let payer = accounts.select(&owner, "fixture", "echo")?;
    let mut agent = Agent::builder_from_selection(payer.clone(), opts.clone()).build()?;
    agent.load_history(cursor.view()?.history, Some(cursor.journal()))?;
    for prompt in ["one", "two", "three"] {
        agent.prompt(prompt, pending(), |_| Ok(())).await?;
    }
    let policy = CompactionPolicy {
        keep_recent: 1,
        ..Default::default()
    };
    let mut bound = Agent::builder_from_selection(payer.clone(), opts).build()?;
    bound.bind_execution_owner(aw_agent_core::AgentExecutionBinding::from_trusted_host(
        "/d:fixture",
        &session.id,
        "different-branch",
    )?)?;
    assert!(matches!(
        compact(&mut bound, &cursor, &policy).await,
        Err(Error::Denied(
            "compaction target differs from bound Session/branch"
        ))
    ));
    assert!(matches!(
        compact(&mut agent, &sibling, &policy).await,
        Err(Error::Denied(
            "compaction target differs from attached journal"
        ))
    ));

    // Identical disposable log in a second private owner; all descriptive IDs match.
    let name = format!("{}.jsonl", session.id);
    let peer = JsonlStore::open(&other)?;
    std::fs::copy(root.join(&name), other.join(&name))?;
    let twin = peer.open(&owner, &session.id, "main")?;
    assert_eq!(twin.journal().invocation_scope()?, agent.journal_scope()?);
    let before = std::fs::read(other.join(&name))?;
    assert!(matches!(
        compact(&mut agent, &twin, &policy).await,
        Err(Error::Denied(
            "compaction target differs from attached journal"
        ))
    ));
    assert_eq!(std::fs::read(other.join(&name))?, before);
    assert_eq!(provider.0.load(Ordering::SeqCst), 3);

    let plan = CompactionPlan::prepare(&twin.view()?.history, &session.id, "peer", &policy)?;
    let journal = twin.compaction_journal(plan.clone())?;
    let peer_agent =
        Agent::builder_from_selection(payer.clone(), agent.options().clone()).build()?;
    assert_eq!(
        peer_agent
            .summary_executor()?
            .execute(&payer, &plan.input, journal.as_ref(), pending())
            .await?
            .outcome,
        Outcome::Completed
    );
    let settled = std::fs::read(other.join(&name))?;
    assert!(matches!(
        compact(&mut agent, &twin, &policy).await,
        Err(Error::Denied(
            "compaction target differs from attached journal"
        ))
    ));
    assert_eq!(std::fs::read(other.join(&name))?, settled);
    assert_eq!(twin.compaction_ready()?.as_deref(), Some("peer"));
    assert_eq!(agent.history_state().compacted_through, 0);
    assert_eq!(provider.0.load(Ordering::SeqCst), 4);
    let exact = store.open(&owner, &session.id, "main")?;
    use aw_agent_core::compaction::live::{Menu, Method};
    let menu = Menu::new("recent", |_| Ok(()))
        .with("recent", Method::Recent { keep: 1 })?
        .with("summary", Method::Summary)?;
    let initial = agent.install_compaction(&payer, menu)?;
    assert!(compact(&mut agent, &exact, &policy).await.is_err());
    assert_eq!(provider.0.load(Ordering::SeqCst), 4);
    let chosen = agent.select_compaction(&payer, &owner, initial.revision, Some("summary"))?;
    assert_eq!(compact(&mut agent, &exact, &policy).await?, 2);
    assert_eq!(agent.compaction_choice(&payer)?, Some(chosen));
    assert_eq!(provider.0.load(Ordering::SeqCst), 5);
    drop((
        journal, bound, agent, twin, peer, exact, sibling, cursor, store,
    ));
    std::fs::remove_dir_all(root)?;
    std::fs::remove_dir_all(other)?;
    Ok(())
}
