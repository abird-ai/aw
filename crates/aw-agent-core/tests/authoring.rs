//! Direct SDK caller without network, storage, credentials or an ambient provider.
use aw_agent_core::*;
use std::sync::Arc;

struct Script;
impl Provider for Script {
    fn preflight(&self, _: ModelIntent<'_>) -> Result<RequestSupport> {
        Ok(RequestSupport::text(true))
    }
    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        Box::pin(async move {
            let request = call.request();
            if request.messages().last().unwrap().role == Role::Tool {
                assert_eq!(request.messages().last().unwrap().content, "model view");
                out.text(r#"{"summary":"done","needs_changes":false}"#)?;
            } else if !request.tools().is_empty() {
                return ModelReply::calls(
                    vec![ToolCall {
                        id: "lookup-1".into(),
                        name: "lookup".into(),
                        arguments: serde_json::json!({"symbol":"main"}),
                    }],
                    Usage::default(),
                );
            } else {
                out.text("ready")?;
            }
            Ok(ModelReply::answer(Usage::default()))
        })
    }
}
fn provider() -> Result<ProviderSelection> {
    let accounts = ProviderAccounts::new("local")?;
    let actor = PrincipalId::new("local")?;
    accounts.register(
        AccountDescriptor::personal("fixture", actor.clone(), "local", ["model".to_owned()]),
        Arc::new(Script),
    )?;
    accounts.select(&actor, "fixture", "model")
}

#[tokio::test]
async fn direct_and_ordered_share_an_answer_view() -> Result<()> {
    let provider = provider()?;
    let mut agent = Agent::builder()
        .provider(provider.clone())
        .instructions("Be concise.")
        .build()?;
    drop(agent.prompt("never polled"));
    assert!(agent.turns().is_empty());
    let mut previews = String::new();
    let stop = CancellationToken::new();
    let turn: Turn = agent
        .prompt("Hello")
        .on_event(|event| {
            assert!(!matches!(event, AgentEvent::Delta { .. }));
            Ok(())
        })
        .on_preview(|delta| {
            previews.push_str(delta);
            Ok(())
        })
        .cancel_on(&stop)
        .await?;
    assert_eq!(turn.answer().unwrap().text(), Some("ready"));
    assert_eq!(previews, "ready");
    let parts = [Part::Text("Another")];
    let turn = agent
        .generate_from(Default::default(), Generate::new(&parts).using(&provider))
        .await?;
    assert_eq!(turn.record().id, 2);
    assert_eq!(turn.into_record().outcome, Outcome::Completed);
    let order = std::sync::Mutex::new(Vec::new());
    let turn = agent
        .prompt("Order")
        .on_event(|_| {
            order.lock().unwrap().push("observe");
            Ok(())
        })
        .on_output(|e| {
            order
                .lock()
                .unwrap()
                .push(if matches!(e, AgentEvent::Delta { .. }) {
                    "preview"
                } else {
                    "deliver"
                });
            Ok(())
        })
        .await?;
    assert!(turn.answer().is_some());
    let order = order.into_inner().unwrap();
    assert_eq!(order.iter().filter(|v| **v == "preview").count(), 1);
    let facts: Vec<_> = order.into_iter().filter(|v| *v != "preview").collect();
    assert!(!facts.is_empty());
    assert!(facts.chunks(2).all(|pair| pair == ["observe", "deliver"]));
    Ok(())
}

#[cfg(feature = "typed")]
#[tokio::test]
async fn typed_lookup_projects_public_result_and_decodes_original_answer() -> Result<()> {
    use schemars::JsonSchema;
    use serde::Deserialize;
    #[derive(Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Lookup {
        symbol: String,
    }
    #[derive(Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Review {
        summary: String,
        needs_changes: bool,
    }
    struct Hit {
        signature: String,
        _private: String,
    }
    let lookup = tool::read(
        "lookup",
        "Find a symbol",
        |cx: ToolContext, query: Lookup| async move {
            cx.check_cancellation()?;
            assert_eq!(query.symbol, "main");
            Ok(Hit {
                signature: "public".into(),
                _private: "not for model".into(),
            })
        },
    )?
    .project(|hit: &Hit| ToolOutput::text(&hit.signature));
    assert!(lookup
        .validate(&serde_json::json!({"symbol":"main","extra":true}))
        .is_err());
    let mut policy = ToolPolicy::default();
    policy.permit_host(PrincipalId::new("local")?, "lookup", &ToolEffect::Read)?;
    let facts = Arc::new(std::sync::Mutex::new(Vec::new()));
    let results = facts.clone();
    let handlers = Hooks::new()
        .before(hooks::tool::call().writes(), |_, _| panic!("not a Write"))
        .before(hooks::tool::call().named("lookup"), |gate, call| {
            assert_eq!(call.name, gate.declaration().name);
            Ok(gate.next())
        })
        .before(hooks::tool::result(), |cx, result| {
            assert_eq!(result.content, "public");
            Ok(cx.project("model view"))
        })
        .on(hooks::tool::finished(), move |record| {
            results.lock().unwrap().push(record.call.id.clone())
        });
    let mut agent = Agent::builder()
        .provider(provider()?)
        .hooks(handlers)?
        .tool_policy(policy)
        .tool(lookup)
        .build()?;
    let review = OutputSchema::of::<Review>()?;
    let turn = agent.prompt("Review").schema(&review).await?;
    let Some(StructuredAnswer::Validated(value)) = review.decode(&turn)? else {
        panic!("missing validated review")
    };
    assert_eq!(value.summary, "done");
    assert!(!value.needs_changes);
    assert_eq!(turn.record().invocations.len(), 2);
    assert_eq!(&*facts.lock().unwrap(), &["lookup-1"]);
    assert_eq!(
        turn.record().tool_records[0]
            .output
            .as_ref()
            .unwrap()
            .content,
        "public"
    );
    assert!(OutputSchema::of::<Lookup>()?.decode(&turn).is_err());
    assert!(review.clone().typed::<Lookup>().decode(&turn).is_err());
    assert_eq!(agent.turns().len(), 1);
    let mut gated = Agent::builder()
        .provider(provider()?)
        .hooks(Hooks::new().before(hooks::turn::finish(), |_, _| {
            panic!("invalid JSON cannot be released")
        }))?
        .build()?;
    let invalid = gated.prompt("typed").schema(&review).await?;
    assert!(invalid.record().answer.is_empty());
    assert!(matches!(
        review.decode(&invalid)?,
        Some(StructuredAnswer::Invalid)
    ));
    Ok(())
}

#[tokio::test]
async fn finish_gate_withholds_before_preview_and_preserves_the_attempt() -> Result<()> {
    use hooks::{context, input, turn};
    let outcomes = Arc::new(std::sync::Mutex::new(Vec::new()));
    let observer = outcomes.clone();
    let handlers = Hooks::new()
        .before(input::admit(), |cx, text| {
            Ok(if text == "deny" { cx.deny() } else { cx.next() })
        })
        .before(context::prepare(), |cx, _| {
            Ok(cx.prepend_system("Use concise answers."))
        })
        .before(turn::finish(), |cx, answer| {
            assert_eq!(answer, "ready");
            Ok(if cx.turn_id() == 1 {
                cx.deny()
            } else {
                cx.next()
            })
        })
        .on(turn::finished().failed(), |_| panic!("observer failure"))
        .on(turn::finished(), move |t| {
            observer.lock().unwrap().push((t.id, t.answer.clone()))
        });
    let mut agent = Agent::builder()
        .provider(provider()?)
        .hooks(handlers)?
        .build()?;
    let mut feed = agent.subscribe();
    assert!(agent.prompt("deny").await.is_err());
    assert!(agent.turns().is_empty());
    let turn = agent
        .prompt("first")
        .on_preview(|_| panic!("preview leaked"))
        .await?;
    assert!(turn.answer().is_none());
    assert_eq!(turn.record().outcome, Outcome::Failed);
    assert_eq!(turn.record().invocations.len(), 1);
    assert_eq!(turn.record().invocations[0].outcome, "response_received");
    let mut finished = false;
    while let Ok(event) = feed.try_recv() {
        match event {
            AgentEvent::Delta { .. } => panic!("candidate broadcast"),
            AgentEvent::Finished { turn } => {
                assert!(turn.answer.is_empty());
                finished = true;
            }
            _ => {}
        }
    }
    assert!(finished);
    assert!(turn
        .record()
        .context_messages
        .iter()
        .all(|m| m.role != Role::Assistant));
    let turn = agent
        .prompt("second")
        .on_preview(|_| panic!("preview leaked"))
        .await?;
    assert_eq!(turn.answer().unwrap().text(), Some("ready"));
    assert_eq!(
        &*outcomes.lock().unwrap(),
        &[(1, String::new()), (2, "ready".into())]
    );
    Ok(())
}

#[tokio::test]
async fn prepare_fails_closed_before_attempt_and_stop_skips_finish() -> Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let seen = Arc::new(AtomicUsize::new(0));
    let finished = seen.clone();
    let stop = CancellationToken::new();
    let interrupt = stop.clone();
    let hooks = Hooks::new()
        .before(hooks::model::prepare(), |cx, attempt| {
            if attempt.turn_id == 1 {
                panic!("gate disconnected")
            }
            Ok(cx.next())
        })
        .on(hooks::model::finished(), move |_| interrupt.cancel())
        .before(hooks::turn::finish(), move |cx, _| {
            finished.fetch_add(1, Ordering::Relaxed);
            Ok(cx.next())
        });
    let mut agent = Agent::builder()
        .provider(provider()?)
        .hooks(hooks)?
        .build()?;
    let denied = agent.prompt("first").await?;
    assert_eq!(denied.record().outcome, Outcome::Failed);
    assert!(denied.record().invocations.is_empty());
    let stopped = agent.prompt("second").cancel_on(&stop).await?;
    assert_eq!(stopped.record().outcome, Outcome::Cancelled);
    assert_eq!(stopped.record().invocations.len(), 1);
    assert!(stopped.record().answer.is_empty());
    assert_eq!(seen.load(Ordering::Relaxed), 0);
    Ok(())
}
