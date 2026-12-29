//! Black-box SDK consumer tests: no terminal, HTTP or web dependencies.
use aw_agent_core::*;
use std::{
    future::pending,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

struct Echo {
    calls: Arc<AtomicUsize>,
    contexts: Arc<Mutex<Vec<Vec<Message>>>>,
}
impl Provider for Echo {
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        _: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.contexts.lock().unwrap().push(messages.to_vec());
            sink("answer")?;
            Ok(CompletionMeta {
                finish_reason: "stop".into(),
                ..Default::default()
            })
        })
    }
}
#[allow(clippy::type_complexity)]
fn fixture() -> (
    Arc<dyn Provider>,
    Arc<AtomicUsize>,
    Arc<Mutex<Vec<Vec<Message>>>>,
) {
    let calls = Arc::new(AtomicUsize::new(0));
    let contexts = Arc::new(Mutex::new(Vec::new()));
    (
        Arc::new(Echo {
            calls: calls.clone(),
            contexts: contexts.clone(),
        }),
        calls,
        contexts,
    )
}
struct Deny;
impl Hook for Deny {
    fn name(&self) -> &str {
        "deny"
    }
    fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            if matches!(event, HookEvent::Prompt { .. }) {
                Err(Error::Denied("fixture denial"))
            } else {
                Ok(HookFlow::Next(Some(event)))
            }
        })
    }
}
struct AddContext;
impl Hook for AddContext {
    fn name(&self) -> &str {
        "context"
    }
    fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            match event {
                HookEvent::Prompt {
                    input,
                    mut messages,
                } => {
                    messages.insert(0, Message::text(999, Role::System, "extra"));
                    Ok(HookFlow::Next(Some(HookEvent::Prompt { input, messages })))
                }
                other => Ok(HookFlow::Next(Some(other))),
            }
        })
    }
}
struct Rewrite;
impl Hook for Rewrite {
    fn name(&self) -> &str {
        "rewrite"
    }
    fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            match event {
                HookEvent::Prompt {
                    input,
                    mut messages,
                } => {
                    messages.last_mut().unwrap().content = "different user words".into();
                    Ok(HookFlow::Next(Some(HookEvent::Prompt { input, messages })))
                }
                other => Ok(HookFlow::Next(Some(other))),
            }
        })
    }
}
struct Hanging;
impl Hook for Hanging {
    fn name(&self) -> &str {
        "hanging"
    }
    fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            if matches!(event, HookEvent::Prompt { .. }) {
                pending::<Result<HookFlow<HookEvent>>>().await
            } else {
                Ok(HookFlow::Next(Some(event)))
            }
        })
    }
}
#[tokio::test]
async fn core_constructs_without_dispatch_or_observer() {
    let (p, c, _) = fixture();
    let a = Agent::builder(p, AgentOptions::new("test", "model"))
        .build()
        .unwrap();
    assert!(a.turns().is_empty());
    assert_eq!(c.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn prompt_emits_ordered_events_and_returns_completed_turn() {
    let (p, c, _) = fixture();
    let mut a = Agent::builder(p, AgentOptions::new("test", "model"))
        .build()
        .unwrap();
    let mut events = Vec::new();
    let t = a
        .prompt("hello", pending(), |e| {
            events.push(e.clone());
            Ok(())
        })
        .await
        .unwrap();
    assert_eq!(t.outcome, Outcome::Completed);
    assert_eq!(c.load(Ordering::SeqCst), 1);
    assert!(matches!(
        events.as_slice(),
        [
            AgentEvent::Started { .. },
            AgentEvent::Delta { .. },
            AgentEvent::InvocationFinished { .. },
            AgentEvent::Finished { .. }
        ]
    ));
}
#[tokio::test]
async fn private_sources_do_not_change_provider_messages_or_crowd_out_human_recall() -> Result<()> {
    use input_history::{Origin, Source, View};
    let (provider, _, contexts) = fixture();
    let mut agent = Agent::builder(provider.clone(), AgentOptions::new("test", "m")).build()?;
    let mut automated = Agent::builder(provider, AgentOptions::new("test", "m")).build()?;
    let human = Source::new(Origin::Human);
    let plugin = Source::new(Origin::Automation).with_tags(["plugin:ralph".into()])?;
    assert!(plugin.clone().with_tags(["origin:human".into()]).is_err());
    for (client, source) in [(&mut agent, human), (&mut automated, plugin.clone())] {
        let selected = client.default_selection()?;
        client
            .prompt_from(
                &selected,
                "continue",
                source,
                &TurnOptions::default(),
                pending(),
                |_| Ok(()),
            )
            .await?;
        client.prompt("next", pending(), |_| Ok(())).await?;
    }
    {
        let messages = contexts.lock().unwrap();
        assert_eq!(
            serde_json::to_vec(&messages[..2]).unwrap(),
            serde_json::to_vec(&messages[2..]).unwrap()
        );
    }
    let selected = agent.default_selection()?;
    for _ in 0..130 {
        agent
            .prompt_from(
                &selected,
                "loop",
                plugin.clone(),
                &TurnOptions::default(),
                pending(),
                |_| Ok(()),
            )
            .await?;
    }
    let history = agent.input_history();
    assert_eq!(
        history.recall(agent.turns(), View::UserMessages, 1),
        ["continue"]
    );
    assert_eq!(
        history.recall(agent.turns(), View::Mine(agent.actor().as_str()), 1),
        ["continue"]
    );
    assert_eq!(
        history.recall(agent.turns(), View::UserTurns, 1),
        ["continue"]
    );
    assert_eq!(
        history.recall(agent.turns(), View::Origin(Origin::Unknown), 1),
        ["next"]
    );
    assert_eq!(
        history
            .select(agent.turns(), View::Tag("plugin:ralph"))
            .count(),
        130
    );
    assert!(!serde_json::to_string(&agent.history_state())
        .unwrap()
        .contains("plugin:ralph"));
    assert_eq!(
        automated
            .input_history()
            .recall(automated.turns(), View::Tag("plugin:ralph"), 1),
        ["continue"]
    );
    agent.reset()?;
    agent.prompt("new history", pending(), |_| Ok(())).await?;
    assert_eq!(
        agent
            .input_history()
            .select(agent.turns(), View::UserMessages)
            .count(),
        0
    );
    Ok(())
}

#[tokio::test]
async fn multiple_turns_reuse_only_completed_context() {
    let (p, _, contexts) = fixture();
    let mut a = Agent::builder(p, AgentOptions::new("test", "m"))
        .build()
        .unwrap();
    for text in ["one", "two", "three"] {
        a.prompt(text, pending(), |_| Ok(())).await.unwrap();
    }
    let ctx = contexts.lock().unwrap();
    assert_eq!(ctx[2].len(), 5);
    assert_eq!(ctx[2][0].content, "one");
}
#[tokio::test]
async fn deny_prevents_network_and_history_mutation() {
    let (p, c, _) = fixture();
    let mut a = Agent::builder(p, AgentOptions::new("test", "m"))
        .hook(Deny)
        .build()
        .unwrap();
    let mut event = None;
    assert!(a
        .prompt("hello", pending(), |e| {
            event = Some(e.clone());
            Ok(())
        })
        .await
        .is_err());
    assert_eq!(c.load(Ordering::SeqCst), 0);
    assert!(a.turns().is_empty());
    assert!(matches!(event, Some(AgentEvent::Rejected { .. })));
}
#[tokio::test]
async fn context_injection_does_not_rewrite_history() {
    let (p, _, contexts) = fixture();
    let mut a = Agent::builder(p, AgentOptions::new("test", "m"))
        .hook(AddContext)
        .build()
        .unwrap();
    let t = a.prompt("hello", pending(), |_| Ok(())).await.unwrap();
    assert_eq!(t.prompt, "hello");
    assert_eq!(contexts.lock().unwrap()[0][0].content, "extra");
}
#[tokio::test]
async fn cannot_silently_rewrite_latest_prompt() {
    let (p, c, _) = fixture();
    let mut a = Agent::builder(p, AgentOptions::new("test", "m"))
        .hook(Rewrite)
        .build()
        .unwrap();
    assert!(matches!(
        a.prompt("hello", pending(), |_| Ok(())).await,
        Err(Error::Denied(_))
    ));
    assert_eq!(c.load(Ordering::SeqCst), 0);
}
#[test]
fn duplicate_extension_names_fail_registration() {
    let (p, _, _) = fixture();
    assert!(Agent::builder(p, AgentOptions::new("t", "m"))
        .hook(Deny)
        .hook(Deny)
        .build()
        .is_err());
}
#[tokio::test]
async fn gate_timeout_is_fail_closed() {
    let (p, c, _) = fixture();
    let mut o = AgentOptions::new("t", "m");
    o.hook_timeout = Duration::from_millis(1);
    let mut a = Agent::builder(p, o).hook(Hanging).build().unwrap();
    assert!(matches!(
        a.prompt("hello", pending(), |_| Ok(())).await,
        Err(Error::Timeout)
    ));
    assert_eq!(c.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn cancellation_works_during_hook() {
    let (p, c, _) = fixture();
    let mut a = Agent::builder(p, AgentOptions::new("t", "m"))
        .hook(Hanging)
        .build()
        .unwrap();
    let t = CancellationToken::new();
    t.cancel();
    assert!(matches!(
        a.prompt("hello", t.cancelled(), |_| Ok(())).await,
        Err(Error::Cancelled)
    ));
    assert_eq!(c.load(Ordering::SeqCst), 0);
}
#[tokio::test]
async fn final_observer_error_does_not_claim_rollback() {
    let (p, _, _) = fixture();
    let mut a = Agent::builder(p, AgentOptions::new("t", "m"))
        .build()
        .unwrap();
    let t = a
        .prompt("hello", pending(), |e| {
            if matches!(e, AgentEvent::Finished { .. }) {
                Err(Error::Protocol("observer gone"))
            } else {
                Ok(())
            }
        })
        .await
        .unwrap();
    assert_eq!(t.outcome, Outcome::Completed);
    assert_eq!(a.turns().len(), 1);
}
#[tokio::test]
async fn delta_observer_failure_is_an_incomplete_attempt() {
    let (p, _, _) = fixture();
    let mut a = Agent::builder(p, AgentOptions::new("t", "m"))
        .build()
        .unwrap();
    let t = a
        .prompt("hello", pending(), |e| {
            if matches!(e, AgentEvent::Delta { .. }) {
                Err(Error::Protocol("sink failed"))
            } else {
                Ok(())
            }
        })
        .await
        .unwrap();
    assert_eq!(t.outcome, Outcome::Failed);
    assert_eq!(a.retryable_prompt(), Some("hello"));
}
#[tokio::test]
async fn subscribe_is_observational() {
    let (p, c, _) = fixture();
    let mut a = Agent::builder(p, AgentOptions::new("t", "m"))
        .build()
        .unwrap();
    let mut rx = a.subscribe();
    a.prompt("hello", pending(), |_| Ok(())).await.unwrap();
    assert_eq!(c.load(Ordering::SeqCst), 1);
    assert!(matches!(rx.try_recv().unwrap(), AgentEvent::Started { .. }));
}
#[test]
fn limits_and_bad_models_rejected() {
    let (p, _, _) = fixture();
    let mut o = AgentOptions::new("t", "");
    assert!(Agent::builder(p.clone(), o.clone()).build().is_err());
    o.model = "m".into();
    o.max_output_bytes = 0;
    assert!(Agent::builder(p, o).build().is_err());
}
#[test]
fn rejected_model_at_account_limit_preserves_lease_and_allows_authorized_switch() {
    let (p, calls, _) = fixture();
    let actor = PrincipalId::new("local").unwrap();
    let models = (1..=128).map(|i| format!("m{i}"));
    let account = AccountDescriptor::personal("main", actor.clone(), "local", models);
    let mut a = Agent::builder(p, AgentOptions::new("main", "m1"))
        .account(account, actor, "local")
        .build()
        .unwrap();
    let original = a.default_selection().unwrap();

    assert!(matches!(a.set_model("m129"), Err(Error::Config(_))));
    original.revalidate().unwrap();
    assert!(original.same_selection(&a.default_selection().unwrap()));

    a.set_model("m128").unwrap();
    assert_eq!(a.default_identity().unwrap().model, "m128");
    assert!(matches!(a.set_model("m129"), Err(Error::Config(_))));
    original.revalidate().unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}
#[test]
fn model_selection_respects_live_registration_and_revocation() -> Result<()> {
    use aw_agent_core::compaction::live::{Menu, Method};
    let (p, calls, _) = fixture();
    let mut agent = Agent::builder(p, AgentOptions::new("main", "m")).build()?;
    let original = agent.default_selection()?;
    let menu = Menu::new("off", |_| Ok(()))
        .with("off", Method::Off)?
        .with("recent", Method::Recent { keep: 1 })?;
    let choice = agent.install_compaction_with(&original, menu, Some("recent"))?;
    agent.set_model("m")?;
    let same = agent.default_selection()?;
    assert!(original.same_selection(&same));
    assert_eq!(agent.compaction_choice(&same)?, Some(choice));

    agent.provider_accounts().revoke("main")?;
    assert!(matches!(agent.set_model("m"), Err(Error::Denied(_))));
    assert!(matches!(agent.set_model("another"), Err(Error::Denied(_))));
    assert!(agent.default_selection().is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    Ok(())
}

#[tokio::test]
async fn reset_clears_history_and_model_change_preserves_it() {
    let (p, _, _) = fixture();
    let mut a = Agent::builder(p, AgentOptions::new("t", "first"))
        .build()
        .unwrap();
    a.prompt("hello", pending(), |_| Ok(())).await.unwrap();
    a.set_model("second").unwrap();
    assert_eq!(a.turns()[0].model, "first");
    a.reset().unwrap();
    assert!(a.turns().is_empty());
    assert_eq!(a.options().model, "second");
    a.set_model("third").unwrap();
    assert_eq!(a.default_identity().unwrap().model, "third");
}
