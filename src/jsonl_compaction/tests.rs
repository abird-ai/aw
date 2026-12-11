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

#[tokio::test]
async fn fresh_compaction_needs_the_retained_payer_but_apply_does_not() -> Result<()> {
    let root = crate::test_support::temp_dir("compact-payer");
    let store = JsonlStore::open(&root)?;
    let owner = PrincipalId::new("local")?;
    let opts = AgentOptions::new("fixture", "echo");
    let (session, _, cursor) = store.create(
        &owner,
        "compact",
        SessionBinding {
            working_directory: root.clone(),
            tool_root: root.clone(),
            system_prompt: opts.system_prompt.clone(),
            profile_hint: opts.profile.clone(),
            model_hint: opts.model.clone(),
            destination_fingerprint: "a".repeat(64),
        },
    )?;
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
    let cursor = reopened.open(&owner, &session.id, "main")?;
    assert_eq!(compact(&mut explicit_only, &cursor, &policy).await?, 2);
    assert_eq!(cursor.view()?.history.next_turn_id, 4);
    assert_eq!(cursor.compaction_ready()?, None);
    assert_eq!(provider.0.load(Ordering::SeqCst), 2);
    drop((explicit_only, cursor, reopened));
    std::fs::remove_dir_all(root)?;
    Ok(())
}
