//! Compare all one-shot attachments with a byte-bounded selection from a pinned
//! source. Both branches inherit the same Turn. No project reads, tools or live model.
//! Run: `scripts/aw-cargo run --locked --offline -j2 -p aw-context-example --example recent_pinned`.
use aw_agent_core::{
    context_program::RecentPinnedContext, Agent, AgentOptions, CompletionFuture, CompletionMeta,
    DeltaSink, Message, Outcome, Provider, Result, Role, TurnJournal,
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
    let a = store.context_manual(&actor, &pin.id, "alpha", "Fix α.", None)?;
    let b = store.context_manual(&actor, &pin.id, "beta", "Fix β.", None)?;
    let long = store.context_manual(
        &actor,
        &pin.id,
        "long",
        "Neither alternative has been approved.",
        None,
    )?;
    let both_turns = store.context_manual(&actor, &mixed.id, "mixed", "?", None)?;
    let wrong_turn = store.context_manual(&actor, &neighbor.id, "neighbor", "!", None)?;
    // Three complete notes fit. Both off-pin notes would also fit the spare bytes.
    let budget = 3 * a.text.len() + 2;
    for (target, use_recipe) in [(&baseline, false), (&bounded, true)] {
        let builder = builder();
        let mut agent = if use_recipe {
            builder.context_program(RecentPinnedContext::new(pin.dependencies.clone(), budget)?)
        } else {
            builder
        }
        .build()?;
        for (i, note) in [&a, &b, &a, &b, &long, &both_turns, &wrong_turn]
            .into_iter()
            .enumerate()
        {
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
        let expected = if use_recipe {
            capture
                .blocks
                .iter()
                .filter(|block| block.artifact_id == a.id || block.artifact_id == b.id)
                .skip(1)
                .collect::<Vec<_>>() // The last three eligible occurrences, repeats intact.
        } else {
            capture.blocks.iter().collect()
        };
        let mut messages = vec![
            (Role::User, "Review alternatives".into()),
            (Role::Assistant, "Fixture answer".into()),
        ];
        for block in expected {
            let m = block.message(0);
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
            !use_recipe
        );
    }
    assert_eq!(store.usage(&actor, &session.id)?.model_calls, 5);
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    compare().await?;
    println!("Fixture only: baseline sent seven one-shot notes; the pinned recipe sent three whole notes in capture order. One invocation per comparison Turn.");
    Ok(())
}

#[tokio::test]
async fn pinned_vs_baseline_through_original_turn_admission() -> Result<()> {
    compare().await
}
