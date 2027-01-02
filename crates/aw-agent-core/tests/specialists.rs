//! Direct specialists share an actual registered provider and the ordinary
//! Tool loop. No child tasks, external provider, transcripts or Store.
use aw_agent_core::*;
use serde_json::json;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

struct Script(Arc<AtomicUsize>, Option<CancellationToken>);
impl Provider for Script {
    fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
        if intent.model() == "text-only" {
            return intent.text(true);
        }
        Ok(RequestSupport::text(
            intent.model() != "schema-without-tools" || intent.options().output_schema().is_none(),
        ))
    }
    fn invoke<'a>(&'a self, call: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        Box::pin(async move {
            call.revalidate()?;
            self.0.fetch_add(1, Ordering::Relaxed);
            let request = call.request();
            let last = request.messages().last().unwrap();
            if let Some(stop) = self.1.as_ref().filter(|_| last.content == "leaf") {
                out.note_possible_dispatch();
                stop.cancel();
                return std::future::pending().await;
            }
            let usage = Usage {
                input_tokens: Some(13),
                output_tokens: Some(7),
            };
            let structured = request.options().output_schema().is_some();
            if structured && last.content != "Review diff" {
                let valid = r#"{"summary":"clean","note":"child-only"}"#;
                match last.content.as_str() {
                    "Review refused" => {
                        return ModelReply::new(Finish::Refused, usage)
                            .with_refusal_text(valid.into());
                    }
                    "Review incomplete" => {
                        out.text(valid)?;
                        return Ok(ModelReply::new(Finish::Incomplete, usage));
                    }
                    "Review invalid" => out.text(r#"{"note":"child-only"}"#)?,
                    "public" if last.role == Role::Tool => out.text(valid)?,
                    _ => panic!("unexpected structured task"),
                }
                return Ok(ModelReply::answer(usage));
            }
            if last.role == Role::Tool {
                assert!(!last.content.contains("child-only"));
                out.text(&format!("seen {}", last.content))?;
            } else if let Some(tool) = request.tools().first() {
                if structured {
                    assert_eq!(tool.name, "lookup");
                    out.text("child-only progress")?;
                }
                let arguments = match tool.name.as_str() {
                    "delegate" => json!({"agent":"review","task":"nested"}),
                    "typed" => json!({"change":last.content}),
                    "lookup" => json!({"symbol":"diff"}),
                    "find" => json!({"query":"review"}),
                    "review" | "verify" => json!({"task":"leaf"}),
                    _ => panic!("unselected specialist"),
                };
                return ModelReply::calls(
                    vec![ToolCall {
                        id: "inspect".into(),
                        name: tool.name.clone(),
                        arguments,
                    }],
                    usage,
                );
            } else {
                if last.content != "prior" {
                    assert_eq!(
                        request
                            .messages()
                            .iter()
                            .filter(|m| m.role == Role::User)
                            .count(),
                        1
                    );
                    assert!(!request.messages().iter().any(|m| m.content == "prior"));
                }
                out.text(match last.content.as_str() {
                    "prior" => "earlier",
                    "leaf" => "clean",
                    _ => panic!("unexpected task"),
                })?;
            }
            Ok(ModelReply::answer(usage))
        })
    }
}

fn fixture() -> Result<(ProviderSelection, Arc<AtomicUsize>)> {
    script("model", None)
}
fn script(
    model: &str,
    stop: Option<CancellationToken>,
) -> Result<(ProviderSelection, Arc<AtomicUsize>)> {
    let calls = Arc::new(AtomicUsize::new(0));
    let accounts = ProviderAccounts::new("local")?;
    let actor = PrincipalId::new("local")?;
    accounts.register(
        AccountDescriptor::personal("fixture", actor.clone(), "local", [model.into()]),
        Arc::new(Script(calls.clone(), stop)),
    )?;
    Ok((accounts.select(&actor, "fixture", model)?, calls))
}
fn parent(selection: &ProviderSelection, tool: Specialist, rounds: u32) -> Result<Agent> {
    let mut policy = ToolPolicy {
        max_model_rounds: rounds,
        ..Default::default()
    };
    policy.permit_host(
        selection.identity().actor.clone(),
        &tool.spec().name,
        &ToolEffect::Process,
    )?;
    Agent::builder()
        .provider(selection.clone())
        .tool_policy(policy)
        .tool(tool)
        .build()
}

#[tokio::test]
async fn recursive_offers_preserve_freshness_and_report_each_original_attempt() -> Result<()> {
    let (selection, calls) = fixture()?;
    let mut leaf = Agent::builder()
        .provider(selection.clone())
        .instructions("Private checker")
        .build()?;
    leaf.prompt("prior").await?;
    let mut private = leaf.subscribe();
    let review = parent(
        &selection,
        leaf.as_tool("verify", "Check public change")?,
        5,
    )?;
    let catalog = Agents::new()
        .insert(review.as_tool("review", "Review one change")?)?
        .insert(leaf.as_tool("hidden", "Undisclosed option")?)?;
    assert!(catalog.select(&["missing"]).is_err());
    let offer = catalog
        .ranked(&["review"], 1, |name, _| {
            assert_eq!(name, "review", "filter before ranking");
            Some(1)
        })?
        .as_tool()?;
    assert!(!offer.spec().description.contains("Undisclosed"));
    assert!(offer
        .validate(&json!({"agent":"hidden","task":"not authorized"}))
        .is_err());
    let mut root = parent(&selection, offer, 5)?;
    let mut updates = root.subscribe_delegations();
    for _ in 0..2 {
        let turn = root.prompt("check").await?;
        assert_eq!(
            turn.answer().and_then(|a| a.text()),
            Some("seen seen clean"),
            "{:?}",
            turn.record().error
        );
        let [review, checker] = turn.delegations() else {
            panic!("missing child evidence")
        };
        assert_eq!(
            (
                review.parent,
                review.specialist.as_str(),
                review.invocations.len()
            ),
            (None, "review", 2)
        );
        assert_eq!(
            (
                checker.parent,
                checker.specialist.as_str(),
                checker.invocations.len()
            ),
            (Some(0), "verify", 1)
        );
        use DelegationStage::*;
        for (slot, stage) in [
            (0, Started),
            (0, Invoking { ordinal: 1 }),
            (1, Started),
            (1, Invoking { ordinal: 1 }),
            (1, Settled(Outcome::Completed)),
            (0, Invoking { ordinal: 2 }),
            (0, Settled(Outcome::Completed)),
        ] {
            let event = updates.try_recv().unwrap();
            assert_eq!(
                (event.root_turn, event.slot, event.stage),
                (turn.record().id, slot, stage)
            );
            let receipt = &turn.delegations()[slot];
            assert_eq!(event.call_id, receipt.call_id);
            assert_eq!(event.parent, receipt.parent);
            if stage != Started {
                assert_eq!(event.child_turn, Some(1));
            }
        }
        assert!(updates.try_recv().is_err());
        assert_eq!(review.outcome, Some(Outcome::Completed));
        assert_eq!(checker.outcome, Some(Outcome::Completed));
        assert_eq!(turn.record().invocations.len(), 2);
        assert_eq!(turn.record().tool_records[0].effect, ToolEffect::Process);
    }
    assert_eq!(calls.load(Ordering::Relaxed), 11);
    assert_eq!(leaf.turns().len(), 1);
    assert!(private.try_recv().is_err());
    Ok(())
}

#[tokio::test]
async fn a_registration_is_not_a_grant_or_an_extra_attempt_budget() -> Result<()> {
    let (selection, calls) = fixture()?;
    let reviewer = Agent::builder().provider(selection.clone()).build()?;
    let tool = reviewer.as_tool("review", "Review one change")?;
    let mut ungranted = Agent::builder()
        .provider(selection.clone())
        .tool(tool.clone())
        .build()?;
    assert!(ungranted.tool_specs().is_empty());
    assert!(ungranted.prompt("prior").await?.delegations().is_empty());
    let (foreign, other) = fixture()?;
    let mut mismatched = parent(&foreign, tool.clone(), 4)?;
    assert!(mismatched.prompt("check").await.is_err());
    assert_eq!(other.load(Ordering::Relaxed), 0);
    let mut root = parent(&selection, tool, 2)?;
    let turn = root.prompt("check").await?;
    assert_eq!(turn.record().outcome, Outcome::Failed);
    assert_eq!(turn.delegations()[0].outcome, Some(Outcome::Completed));
    assert_eq!(turn.record().tool_records[0].status, ToolStatus::Succeeded);
    assert_eq!(calls.load(Ordering::Relaxed), 3);
    Ok(())
}

#[cfg(feature = "typed")]
#[tokio::test]
async fn typed_specialist_maps_the_effective_input_once_and_only_releases_the_projection(
) -> Result<()> {
    use schemars::JsonSchema;
    use serde::Deserialize;
    #[derive(Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Request {
        change: String,
    }
    #[derive(Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Review {
        summary: String,
        note: String,
    }
    let (selection, calls) = fixture()?;
    let mut child = with_lookup(&selection, Arc::default())?;
    let contract = OutputSchema::of::<Review>()?;
    let direct = child.prompt("Review diff").schema(&contract).await?;
    let Some(StructuredAnswer::Validated(value)) = contract.decode(&direct)? else {
        panic!("missing direct review")
    };
    assert_eq!(value.summary, "clean");
    assert_eq!(value.note, "child-only");
    assert!(contract.clone().typed::<Request>().decode(&direct).is_err());
    let mappings = Arc::new(AtomicUsize::new(0));
    let mapped = mappings.clone();
    let typed = child
        .as_tool("typed", "Review a diff")?
        .input(move |request: Request| {
            mapped.fetch_add(1, Ordering::Relaxed);
            Ok(Input::follow_up(format!("Review {}", request.change)))
        })?
        .schema(&contract)
        .project(|review| {
            assert_eq!(review.note, "child-only");
            ToolOutput::text(&review.summary)
        })?;
    assert!(typed
        .validate(&json!({"change":"diff","override":true}))
        .is_err());
    let mut agent = parent(&selection, typed.clone(), 4)?;
    let turn = agent.prompt("diff").await?;
    assert_eq!(turn.answer().and_then(|a| a.text()), Some("seen clean"));
    assert_eq!(turn.delegations()[0].invocations.len(), 2);
    assert_eq!(mappings.load(Ordering::Relaxed), 1);
    assert_eq!(calls.load(Ordering::Relaxed), 6);
    assert!(!serde_json::to_string(turn.record())
        .unwrap()
        .contains("child-only"));

    // A parent stopping or closing its preview cannot undo a settled review.
    let stop = CancellationToken::new();
    let mut stopped = parent(&selection, typed.clone(), 4)?;
    let turn = stopped
        .prompt("diff")
        .cancel_on(&stop)
        .on_event(|event| {
            if matches!(event, AgentEvent::ToolFinished { .. }) {
                stop.cancel();
            }
            Ok(())
        })
        .await?;
    assert_eq!(turn.record().outcome, Outcome::Cancelled);
    assert_eq!(turn.record().invocations.len(), 1);
    assert_eq!(turn.delegations()[0].outcome, Some(Outcome::Completed));
    let mut closed = parent(&selection, typed.clone(), 4)?;
    let turn = closed
        .prompt("diff")
        .on_preview(|text| {
            assert_eq!(text, "seen clean");
            Err(Error::Unavailable("preview closed"))
        })
        .await?;
    assert!(turn.answer().is_none());
    assert_eq!(turn.record().invocations[1].outcome, "stream_rejected");
    assert_eq!(turn.delegations()[0].invocations.len(), 2);
    assert_eq!(calls.load(Ordering::Relaxed), 13);

    // Even syntactically valid content isn't a release on a non-answer finish.
    for (task, reason, outcome) in [
        ("refused", "refusal", Outcome::Incomplete),
        ("incomplete", "incomplete", Outcome::Incomplete),
        ("invalid", "stop", Outcome::Failed),
    ] {
        let prior = calls.load(Ordering::Relaxed);
        let direct = child
            .prompt(format!("Review {task}"))
            .schema(&contract)
            .await?;
        assert!(matches!(
            (task, contract.decode(&direct)?),
            ("refused", Some(StructuredAnswer::Refused))
                | ("incomplete", Some(StructuredAnswer::Incomplete))
                | ("invalid", Some(StructuredAnswer::Invalid))
        ));
        let mut agent = parent(&selection, typed.clone(), 4)?;
        let turn = agent.prompt(task).await?;
        assert!(turn.answer().is_none());
        let [delegation] = turn.delegations() else {
            panic!("expected one review")
        };
        assert_eq!(delegation.outcome, Some(outcome));
        let [attempt] = delegation.invocations.as_slice() else {
            panic!("review was retried")
        };
        let meta = attempt.meta.as_ref().unwrap();
        assert_eq!(meta.finish_reason, reason);
        assert_eq!(meta.usage.output_tokens, Some(7));
        assert_eq!(calls.load(Ordering::Relaxed), prior + 3);
        assert!(!serde_json::to_string(turn.record())
            .unwrap()
            .contains("child-only"));
    }
    for model in ["text-only", "schema-without-tools"] {
        let (other, attempts) = script(model, None)?;
        let child = with_lookup(&other, Arc::default())?;
        let offer = child
            .as_tool("review", "Review one change")?
            .schema(&contract)
            .project(|_| panic!("unavailable review"))?;
        let mut root = parent(&other, offer, 4)?;
        assert!(root.prompt("diff").await.is_err());
        assert!(root.turns().is_empty());
        assert_eq!(attempts.load(Ordering::Relaxed), 0);
    }
    Ok(())
}

#[tokio::test]
async fn stop_retains_only_the_unsettled_child_identity() -> Result<()> {
    let stop = CancellationToken::new();
    let (selection, calls) = script("model", Some(stop.clone()))?;
    let leaf = Agent::builder().provider(selection.clone()).build()?;
    let mut root = parent(&selection, leaf.as_tool("review", "Review")?, 4)?;
    let mut updates = root.subscribe_delegations();
    let turn = root.prompt("check").cancel_on(&stop).await?;
    assert_eq!(updates.try_recv().unwrap().stage, DelegationStage::Started);
    assert_eq!(
        updates.try_recv().unwrap().stage,
        DelegationStage::Invoking { ordinal: 1 }
    );
    assert_eq!(
        updates.try_recv().unwrap().stage,
        DelegationStage::Unconfirmed
    );
    assert_eq!(turn.record().outcome, Outcome::Cancelled);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    let [child] = turn.delegations() else {
        panic!("missing child")
    };
    assert!(child.outcome.is_none());
    assert!(child.invocations.is_empty());
    assert_eq!(child.unsettled.as_ref().unwrap().ordinal, 1);
    assert_eq!(
        turn.record().tool_records[0].status,
        ToolStatus::Interrupted
    );
    Ok(())
}

#[tokio::test]
async fn intermediate_budget_and_revocation_survive_reuse_and_nesting() -> Result<()> {
    let (selection, calls) = fixture()?;
    let leaf = Agent::builder().provider(selection.clone()).build()?;
    let mut review = parent(&selection, leaf.as_tool("verify", "Verify")?, 2)?;
    let offer = review.as_tool("review", "Review")?;
    let mut root = parent(&selection, offer.clone(), 10)?;
    let turn = root.prompt("check").await?;
    assert_eq!(
        calls.load(Ordering::Relaxed),
        3,
        "outer capacity cannot replenish review"
    );
    assert_eq!(turn.delegations()[0].outcome, Some(Outcome::Failed));
    assert_eq!(turn.delegations()[1].outcome, Some(Outcome::Completed));
    review.revoke_host_capability(&selection.identity().actor, "verify")?;
    review.permit_registered_host_tool(selection.identity().actor.clone(), "verify")?;
    let mut stale = parent(&selection, offer, 10)?;
    assert!(stale.prompt("check").await.is_err());
    assert_eq!(calls.load(Ordering::Relaxed), 3);
    Ok(())
}

#[tokio::test]
async fn four_serial_levels_share_one_bounded_tree() -> Result<()> {
    let (selection, calls) = fixture()?;
    let mut root = Agent::builder().provider(selection.clone()).build()?;
    for _ in 0..4 {
        root = parent(&selection, root.as_tool("verify", "Check")?, 10)?;
    }
    let turn = root.prompt("check").await?;
    assert_eq!(
        turn.answer().and_then(|a| a.text()),
        Some("seen seen seen seen clean")
    );
    assert_eq!(turn.delegations().len(), 4);
    assert_eq!(calls.load(Ordering::Relaxed), 9);
    Ok(())
}

#[cfg(feature = "typed")]
fn with_lookup(selection: &ProviderSelection, made: Arc<AtomicUsize>) -> Result<Agent> {
    #[derive(serde::Deserialize, schemars::JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Query {
        symbol: String,
    }
    let lookup = tool::read_factory(
        "lookup",
        "Find symbol",
        move || {
            made.fetch_add(1, Ordering::Relaxed);
            |_: ToolContext, q: Query| async move {
                assert_eq!(q.symbol, "diff");
                Ok("public")
            }
        },
        |value| ToolOutput::text(*value),
    )?;
    let mut policy = ToolPolicy::default();
    policy.permit_host(
        selection.identity().actor.clone(),
        "lookup",
        &ToolEffect::Read,
    )?;
    Agent::builder()
        .provider(selection.clone())
        .instructions("child-only instructions")
        .tool_policy(policy)
        .tool(lookup)
        .build()
}

#[cfg(feature = "typed")]
#[tokio::test]
async fn explicitly_granted_function_stays_inside_the_specialist() -> Result<()> {
    let (selection, calls) = fixture()?;
    let instances = Arc::new(AtomicUsize::new(0));
    let child = with_lookup(&selection, instances.clone())?;
    let mut root = parent(&selection, child.as_tool("review", "Review")?, 4)?;
    assert_eq!(instances.load(Ordering::Relaxed), 0);
    let mut other = root.fresh_execution_identity()?;
    other.prompt("check").await?;
    let turn = root.prompt("check").await?;
    assert_eq!(
        turn.answer().and_then(|a| a.text()),
        Some("seen seen public")
    );
    assert_eq!(instances.load(Ordering::Relaxed), 2);
    assert_eq!(calls.load(Ordering::Relaxed), 8);
    assert!(!serde_json::to_string(turn.record())
        .unwrap()
        .contains("lookup"));
    Ok(())
}

#[tokio::test]
async fn revoke_and_regrant_after_disclosure_cannot_replace_the_original_offer() -> Result<()> {
    let (selection, calls) = fixture()?;
    let leaf = Agent::builder().provider(selection.clone()).build()?;
    let catalog = Agents::new().insert(leaf.as_tool("review", "Review")?)?;
    let offer = catalog.ranked(&["review"], 1, |_, _| Some(1))?.as_tool()?;
    let mut root = parent(&selection, offer, 4)?;
    let mut issuer = root.fresh_execution_identity()?;
    let mut changed = false;
    let turn = root
        .prompt("check")
        .on_event(|event| {
            if !changed && matches!(event, AgentEvent::InvocationFinished { .. }) {
                let actor = &selection.identity().actor;
                issuer.revoke_host_capability(actor, "delegate")?;
                issuer.permit_registered_host_tool(actor.clone(), "delegate")?;
                changed = true;
            }
            Ok(())
        })
        .await?;
    assert!(changed);
    assert!(turn.delegations().is_empty());
    assert_eq!(turn.record().tool_records[0].status, ToolStatus::Denied);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    Ok(())
}

#[tokio::test]
async fn discovery_only_reads_bounded_public_metadata_and_grants_no_call() -> Result<()> {
    let (selection, calls) = fixture()?;
    let leaf = Agent::builder().provider(selection.clone()).build()?;
    let catalog = Agents::new()
        .insert(leaf.as_tool("review", "Public summary")?)?
        .insert(leaf.as_tool("other", "Also review")?)?
        .insert(leaf.as_tool("hidden", "Undisclosed review")?)?;
    let allowed = &["other", "review"];
    assert!(catalog.ranked(allowed, 0, |_, _| Some(0)).is_err());
    assert!(catalog
        .ranked(&["other", "other"], 1, |_, _| Some(0))
        .is_err());
    let matches = catalog
        .ranked(allowed, 1, |name, _| Some(u32::from(name == "review")))?
        .as_tool()?;
    assert!(matches
        .validate(&json!({"agent":"other", "task":"x"}))
        .is_err());
    let search = catalog.search_tool(allowed, "find", "Find a specialist", 1)?;
    drop((catalog, matches, leaf));
    let mut policy = ToolPolicy::default();
    policy.permit_host(
        selection.identity().actor.clone(),
        "find",
        &ToolEffect::Read,
    )?;
    let mut agent = Agent::builder()
        .provider(selection)
        .tool_policy(policy)
        .tool(search)
        .build()?;
    let turn = agent.prompt("check").await?;
    assert_eq!(
        turn.record().tool_records[0]
            .output
            .as_ref()
            .unwrap()
            .content,
        json!([{"name":"review","description":"Public summary"}]).to_string()
    );
    assert!(turn.delegations().is_empty());
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    Ok(())
}
