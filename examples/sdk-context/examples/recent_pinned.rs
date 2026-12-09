//! Explain a pinned recipe's decisions and compare them with admitted Turn evidence
//! and actual fixture messages. All three branches inherit the same Turn.
//! Run: `scripts/aw-cargo run --locked --offline -j2 -p aw-context-example --example recent_pinned`.
use aw_agent_core::{
    context_program::{PinnedContextDecision, RecentPinnedContext},
    Agent, AgentOptions, CompletionFuture, CompletionMeta, ContextFuture, ContextInput,
    ContextProgram, DeltaSink, Message, Outcome, Provider, Result, Role, TurnJournal,
};
use aw_store::{
    ApplyContext, ApplyMode, PlanKind, PrepareContext, Selection, SessionBinding, SessionStore,
    SourceSelection, TargetHead,
};
use std::{
    future::pending,
    sync::{Arc, Mutex},
};

#[derive(Default)]
struct Fixture(Mutex<Vec<(Role, String)>>);
impl Provider for Fixture {
    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        _: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a> {
        Box::pin(async move {
            *self.0.lock().unwrap() = messages
                .iter()
                .map(|m| (m.role, m.content.clone()))
                .collect();
            sink("Fixture answer")?;
            Ok(CompletionMeta {
                finish_reason: "stop".into(),
                usage: Default::default(),
            })
        })
    }
}

// This consumer runs one bounded Turn. Keep only its occurrence IDs and decisions.
struct ExplainedRecipe {
    recipe: RecentPinnedContext,
    decisions: Mutex<Vec<(String, PinnedContextDecision)>>,
}

impl ContextProgram for ExplainedRecipe {
    fn project<'a>(&'a self, input: ContextInput<'a>) -> ContextFuture<'a> {
        Box::pin(async move {
            let mut decisions = Vec::with_capacity(input.blocks().len());
            let projection = self.recipe.project_with(input, |block, decision| {
                decisions.push((block.node_id.clone(), decision));
            })?;
            *self.decisions.lock().unwrap() = decisions;
            Ok(projection)
        })
    }
}

async fn compare() -> Result<()> {
    let store = SessionStore::in_memory()?;
    let fixture = Arc::new(Fixture::default());
    let builder = || Agent::builder(fixture.clone(), AgentOptions::new("fixture", "model"));
    let mut source = builder().build()?;
    let actor = source.actor().clone();
    let (session, branch) = store.create(
        &actor,
        "pinned notes",
        SessionBinding {
            working_directory: "/fixture".into(),
            tool_root: "/fixture".into(),
            system_prompt: String::new(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        },
    )?;
    let (view, journal) = store.activate(&actor, &session.id, &branch.id)?;
    source.load_history(view.history, Some(Arc::new(journal)))?;
    source
        .prompt("Review alternatives", pending(), |_| Ok(()))
        .await?;
    let shared = store.context_target(&actor, &session.id, &branch.id)?;
    let baseline = store.fork(&actor, &session.id, "baseline", &shared.head)?;
    let bounded = store.fork(&actor, &session.id, "bounded", &shared.head)?;
    let prefixed = store.fork(&actor, &session.id, "prefixed", &shared.head)?;
    source
        .prompt("Compare α and β", pending(), |_| Ok(()))
        .await?;
    let reviewed = store.context_target(&actor, &session.id, &branch.id)?;
    source
        .prompt("Later findings", pending(), |_| Ok(()))
        .await?;
    let later = store.context_target(&actor, &session.id, &branch.id)?;

    let prepare = |after: &TargetHead, from: &TargetHead| {
        store.context_prepare(
            &actor,
            PrepareContext {
                target: later.clone(), // The settled source branch does not move again.
                kind: PlanKind::Import,
                focus: "Review notes".into(),
                sources: vec![SourceSelection {
                    session_id: session.id.clone(),
                    branch: from.branch_id.clone(),
                    head: Some(from.head.clone()),
                    selection: Selection::Range {
                        start_exclusive: after.head.clone(),
                    },
                }],
                max_input_bytes: 131_072,
                max_output_bytes: 4096,
                timeout_seconds: 10,
            },
        )
    };
    let pin = prepare(&shared, &reviewed)?;
    let mixed = prepare(&shared, &later)?; // Contains the pin plus a later Turn.
    let neighbor = prepare(&reviewed, &later)?; // Same session and ref count; wrong Turn.
    let old = store.context_manual(&actor, &pin.id, "older", "Still in review.", None)?;
    let check = store.context_manual(&actor, &pin.id, "check", "✓.", None)?;
    let status = store.context_manual(&actor, &pin.id, "status", "Ready.\n🧪OK", None)?;
    let both_turns = store.context_manual(&actor, &mixed.id, "mixed", "?", None)?;
    let wrong_turn = store.context_manual(&actor, &neighbor.id, "neighbor", "!", None)?;
    let notes = [
        &old,
        &check,
        &check,
        &status,
        &status,
        &both_turns,
        &wrong_turn,
    ];
    // One 13-byte status and two 4-byte checks fit whole. Both off-pin notes would also fit.
    let budget = 23;
    let recipe = RecentPinnedContext::new(pin.dependencies.clone(), budget)?;
    for (target, recipe) in [
        (&baseline, None),
        (&bounded, Some(recipe.clone())),
        (&prefixed, Some(recipe.with_prefixes())),
    ] {
        let explained = recipe.map(|recipe| {
            Arc::new(ExplainedRecipe {
                recipe,
                decisions: Mutex::default(),
            })
        });
        let builder = builder();
        let mut agent = if let Some(explained) = &explained {
            builder.shared_context_program(explained.clone())
        } else {
            builder
        }
        .build()?;
        for (i, note) in notes.iter().enumerate() {
            store.context_apply(
                &actor,
                ApplyContext {
                    artifact_id: note.id.clone(),
                    target: target.into(),
                    mode: ApplyMode::NextPrompt,
                    request_id: format!("{}-{i}", target.name),
                    confirmed_disclosure: true,
                },
            )?;
        }
        let (view, journal) = store.activate(&actor, &session.id, &target.id)?;
        // Use the owner's order, not insertion order or lexicographic artifact IDs.
        let capture = journal
            .prepare_context_for_segment(&agent.default_identity()?, None)
            .await?;
        assert_eq!(capture.blocks.len(), 7);
        let newest = |artifact: &str| {
            capture
                .blocks
                .iter()
                .rfind(|b| b.artifact_id == artifact)
                .unwrap()
        };
        let latest_status = &newest(&status.id).node_id;
        let latest_check = &newest(&check.id).node_id;
        // The newest status leaves 10 bytes. On its older copy that cap lands inside
        // 🧪, so the 7-byte heading survives and the remaining 3 bytes can retain ✓.
        let expected: Vec<_> = capture
            .blocks
            .iter()
            .filter_map(|block| {
                let body = if target.id == baseline.id
                    || &block.node_id == latest_status
                    || (target.id == bounded.id && block.artifact_id == check.id)
                {
                    block.text.as_str()
                } else if target.id == prefixed.id && block.artifact_id == status.id {
                    "Ready.\n"
                } else if target.id == prefixed.id && &block.node_id == latest_check {
                    "✓"
                } else {
                    return None;
                };
                Some((block, body))
            })
            .collect();
        assert_eq!(expected.len(), if explained.is_some() { 3 } else { 7 });
        let mut messages = vec![
            (Role::User, "Review alternatives".into()),
            (Role::Assistant, "Fixture answer".into()),
        ];
        for &(block, body) in &expected {
            let mut admitted = block.clone();
            admitted.text = body.into();
            let m = admitted.message(0);
            messages.push((m.role, m.content));
        }
        messages.push((Role::User, "Continue".into()));
        agent.load_history(view.history, Some(Arc::new(journal)))?;
        let turn = agent.prompt("Continue", pending(), |_| Ok(())).await?;
        assert_eq!(turn.outcome, Outcome::Completed);
        assert_eq!(*fixture.0.lock().unwrap(), messages);
        assert!(store
            .context_pending(&actor, &session.id, &target.id)?
            .is_empty());

        // Read the admitted Turn back from its owner. Only baseline derives from
        // the extra source Turn; discards are not hidden dependencies or history.
        let view = store.read_branch_view(&actor, &session.id, &target.id)?;
        assert_eq!(view.history.turns.len(), 2);
        let calls = &view.history.turns[1].invocations;
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].identity, agent.default_identity()?);
        let derived = prepare(&shared, &TargetHead::from(&view.branch))?;
        assert!(pin
            .dependencies
            .iter()
            .all(|s| derived.dependencies.contains(s)));
        assert_eq!(neighbor.dependencies.len(), 1);
        assert_eq!(
            derived.dependencies.contains(&neighbor.dependencies[0]),
            explained.is_none()
        );

        // Re-read the authorized plan and select the exact settled Turn by its node.
        let saved = store.context_plan(&actor, &derived.id)?;
        let evidence = saved
            .evidence
            .iter()
            .find(|entry| entry.source.node_id == view.branch.head)
            .expect("settled Turn absent from the selected range");
        let admitted = evidence.content["one_prompt_context"].as_array().unwrap();
        assert_eq!(admitted.len(), expected.len());
        for (item, &(block, body)) in admitted.iter().zip(&expected) {
            assert_eq!(item["artifact_id"], block.artifact_id);
            assert_eq!(item["text"], body);
            if body == block.text {
                assert!(item.get("prefix_bytes").is_none());
            } else {
                assert_eq!(item["prefix_bytes"].as_u64(), Some(body.len() as u64));
            }
            let sources = item["sources"].as_array().unwrap();
            assert_eq!(sources.len(), block.sources.len());
            for (source, pin) in sources.iter().zip(&block.sources) {
                assert_eq!(source["authority"], pin.authority);
                assert_eq!(source["session_id"], pin.session_id);
                assert_eq!(source["node_id"], pin.node_id);
                assert_eq!(source["sha256"], pin.sha256);
            }
        }
        if let Some(explained) = explained {
            let decisions = explained.decisions.lock().unwrap();
            assert_eq!(decisions.len(), capture.blocks.len());
            println!(
                "{} on {} · {budget} attachment-body bytes · newest first",
                target.name, view.branch.head
            );
            println!("Occurrence\tArtifact\tBytes\tDecision\tSource nodes");
            let mut remaining = budget;
            for (block, (id, decision)) in capture.blocks.iter().rev().zip(decisions.iter()) {
                assert_eq!(id, &block.node_id);
                let kept = expected
                    .iter()
                    .find_map(|&(b, body)| (&b.node_id == id).then_some(body));
                let reason = match decision {
                    PinnedContextDecision::Selected => {
                        assert_eq!(kept, Some(block.text.as_str()));
                        remaining -= block.text.len();
                        "selected".into()
                    }
                    PinnedContextDecision::SelectedPrefix(prefix) => {
                        let body = kept.expect("prefix must be admitted");
                        assert!(body.len() < block.text.len());
                        assert_eq!(prefix.bytes(), body.len());
                        assert_eq!(prefix.text(&block.text)?, body);
                        remaining -= prefix.bytes();
                        format!("selected {}-byte prefix", prefix.bytes())
                    }
                    PinnedContextDecision::SourceMismatch => {
                        assert!(kept.is_none());
                        assert_ne!(block.sources, pin.dependencies);
                        "different source pin".into()
                    }
                    PinnedContextDecision::OverBudget { remaining_bytes } => {
                        assert!(kept.is_none());
                        assert_eq!(block.sources, pin.dependencies);
                        assert_eq!(*remaining_bytes, remaining);
                        assert!(block.text.len() > *remaining_bytes);
                        format!("over budget ({remaining_bytes} bytes left)")
                    }
                };
                let nodes: Vec<_> = block.sources.iter().map(|s| s.node_id.as_str()).collect();
                println!(
                    "{id}\t{}\t{}\t{reason}\t{}",
                    block.artifact_id,
                    block.text.len(),
                    nodes.join(", ")
                );
            }
            assert_eq!(remaining, if target.id == prefixed.id { 0 } else { 2 });
        }
    }
    assert_eq!(store.usage(&actor, &session.id)?.model_calls, 6);
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    compare().await?;
    println!("The fixture received all seven notes on the baseline Turn. With a 23-byte budget it received 21 bytes in whole-note mode and 23 in prefix mode. Each comparison Turn made one call.");
    Ok(())
}

#[tokio::test]
async fn pinned_vs_baseline_through_original_turn_admission() -> Result<()> {
    compare().await
}
