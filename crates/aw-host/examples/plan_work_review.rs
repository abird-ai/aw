//! Turn a draft into a changelog bullet: agree on the plan, format, review, emit.
//! `scripts/aw-cargo run --locked --offline -j2 -p aw-host --features pipeline-strategy --example plan_work_review -- 3 '  Fixed the scrollbar.  '`
//! Answer `yes`/`no` at each gate. One credit permits one `advance`, which may
//! commit several steps. Credits never approve a gate. Rejection is terminal
//! (zero repairs). The in-memory Store lasts until exit. No Agent or tool runs.

use aw_agent_core::{
    extension_registry::authoring::Action, CancellationToken, ComponentVersion, Error,
    ExtensionRegistry, PrincipalId, Result,
};
use aw_host::harness::strategy::{PipelineWork, ResolvedStrategy, StrategyRef};
use aw_store::{PipelineDirective, PipelineRevisionInfo, PipelineRunInfo, SessionStore};
use std::{
    io::{self, BufRead, Read},
    sync::Arc,
};

struct Advance;
impl Action for Advance {
    type Context<'a> = PipelineWork<'a>;
    type Input = ();
    type Output = PipelineDirective;

    async fn run<'a>(&'a self, work: PipelineWork<'a>, (): ()) -> Result<PipelineDirective> {
        work.advance()
    }
}

fn define(store: &SessionStore, actor: &PrincipalId) -> Result<PipelineRevisionInfo> {
    let definition = serde_json::from_value(serde_json::json!({
        "name": "changelog-bullet",
        "limits": {"max_steps":6, "max_agent_steps":0, "max_wall_seconds":300,
                   "max_input_bytes":1024, "max_output_bytes":1026},
        "steps": [
            {"id":"plan", "kind":"approval", "message":"Trim this draft and prefix it with a Markdown bullet?"},
            {"id":"nonempty", "kind":"check", "check":{"builtin":"non_empty"}},
            {"id":"trim", "kind":"transform", "transform":{"builtin":"trim"}},
            {"id":"bullet", "kind":"transform", "transform":{"builtin":"prefix", "text":"- "}},
            {"id":"review", "kind":"approval", "message":"Emit this changelog entry?"},
            {"id":"emit", "kind":"emit"}
        ]
    })).map_err(|e| Error::Config(e.to_string()))?;
    store.pipeline_define(actor, definition)
}

async fn drive(
    store: &SessionStore,
    actor: &PrincipalId,
    pin: &PipelineRevisionInfo,
    run_id: &str,
    credits: u8,
    mut decide: impl FnMut(&str, &str) -> Result<Option<bool>>,
) -> Result<Option<PipelineDirective>> {
    let registry = ExtensionRegistry::new();
    let key = registry.register("changelog", Some(0), |r| {
        r.action(
            "advance",
            ComponentVersion::new("v1", 1)?,
            "Advance",
            "",
            Arc::new(Advance),
        )
    })?;
    let snapshot = registry.snapshot()?;
    let ResolvedStrategy::Controller(controller) =
        StrategyRef::Controller(&key).resolve(&snapshot, None)?
    else {
        unreachable!()
    };
    let ResolvedStrategy::Workflow(workflow) =
        StrategyRef::<Advance>::Workflow(pin).resolve(&snapshot, Some((store, actor)))?
    else {
        unreachable!()
    };

    let stop = CancellationToken::new();
    for _ in 0..credits {
        let next = controller.run(workflow.for_run(run_id, &stop)?, ()).await?;
        let PipelineDirective::Approval { run, approval } = &next else {
            // Return terminal or external facts intact. Never poll a started Agent intent.
            return Ok(Some(next));
        };
        let Some(yes) = decide(&approval.message, &run.current)? else {
            return Ok(Some(next));
        };
        // The initiating caller, not the controller, decides this exact gate.
        store.pipeline_approve(actor, &approval.id, yes)?;
        if !yes {
            break;
        }
    }
    Ok(None)
}

fn admit(
    store: &SessionStore,
    actor: &PrincipalId,
    pin: &PipelineRevisionInfo,
    draft: &str,
) -> Result<PipelineRunInfo> {
    store.pipeline_admit_manual(
        actor,
        &pin.pipeline_id,
        Some(&pin.revision_id),
        None,
        "changelog-1",
        draft,
        None,
        None,
    )
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<std::process::ExitCode> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [credits, draft] = args.as_slice() else {
        return Err(Error::Config("expected ADVANCES(0..3) DRAFT".into()));
    };
    let credits = credits
        .parse::<u8>()
        .ok()
        .filter(|n| *n <= 3)
        .ok_or(Error::Limit("expected 0..3 advance credits"))?;
    // Isolated local caller for this example, not a principal selected from user input.
    let actor = PrincipalId::new("internal:example:editor")?;
    let store = SessionStore::in_memory()?;
    let pin = define(&store, &actor)?;
    let run = admit(&store, &actor, &pin, draft)?;
    let next = drive(&store, &actor, &pin, &run.id, credits, |message, text| {
        eprintln!("{message} [yes/no; otherwise stop]\n{text:?}");
        let mut answer = String::new();
        io::stdin().lock().take(8).read_line(&mut answer)?;
        Ok(match answer.trim_end_matches(['\r', '\n']) {
            "yes" => Some(true),
            "no" => Some(false),
            _ => None,
        })
    })
    .await?;
    if let Some(
        PipelineDirective::Agent { attempt, .. }
        | PipelineDirective::UnknownExternal { attempt, .. },
    ) = next
    {
        eprintln!(
            "Inspect original attempt {} of run {}; no dispatch",
            attempt.id, run.id
        );
    }
    let run = store.pipeline_run(&actor, &run.id)?;
    println!("{}: {}", run.id, run.state);
    if let Some(code) = run.failure_code {
        eprintln!("{code}");
        return Ok(std::process::ExitCode::FAILURE);
    }
    if let Some(output) = run.output {
        println!("{output}");
    }
    Ok(std::process::ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn credits_do_not_replay_or_settle_external_work() -> Result<()> {
        let store = SessionStore::in_memory()?;
        let actor = PrincipalId::new("internal:example:editor")?;
        // Alternate fixture revision: an external work intent, not a funded child Turn.
        let mut external = define(&store, &actor)?.definition;
        external.limits.max_agent_steps = 1;
        external.steps[2] =
            serde_json::from_value(serde_json::json!({"id":"work", "kind":"agent", "role":"main"}))
                .unwrap();
        let pin = store.pipeline_define(&actor, external)?;
        let run = admit(&store, &actor, &pin, "Fix scrolling")?;
        let Some(PipelineDirective::Agent {
            attempt,
            run: started,
            ..
        }) = drive(&store, &actor, &pin, &run.id, 3, |_, _| Ok(Some(true))).await?
        else {
            panic!("expected original work intent")
        };
        let Some(PipelineDirective::UnknownExternal {
            attempt: pending,
            run: observed,
        }) = drive(&store, &actor, &pin, &run.id, 3, |_, _| unreachable!()).await?
        else {
            panic!("must inspect, not repeat the work")
        };
        assert_eq!(pending, attempt);
        assert_eq!(started, observed);
        assert_eq!(pending.state, "started");
        assert!(pending.receipt.is_none() && observed.output.is_none());
        assert_eq!(
            store.pipeline_steps(&actor, &run.id)?.last(),
            Some(&pending)
        );
        Ok(())
    }

    #[tokio::test]
    async fn only_reviewed_work_emits_under_the_admitted_revision() -> Result<()> {
        for approve_review in [false, true] {
            let store = SessionStore::in_memory()?;
            let actor = PrincipalId::new("internal:example:editor")?;
            let pin = define(&store, &actor)?;
            let run = admit(&store, &actor, &pin, "  Fixed scrolling.  ")?;
            let mut replacement = pin.definition.clone();
            replacement.steps.pop(); // New latest revision has no emit step.
            let newer = store.pipeline_define(&actor, replacement)?;
            assert!(matches!(
                drive(&store, &actor, &newer, &run.id, 1, |_, _| unreachable!()).await,
                Err(Error::Conflict(_))
            ));
            drive(&store, &actor, &pin, &run.id, 0, |_, _| unreachable!()).await?;
            assert_eq!(store.pipeline_run(&actor, &run.id)?, run);

            // Credits alone cannot decide the gate, even with enough to finish the run.
            let Some(PipelineDirective::Approval { approval, .. }) =
                drive(&store, &actor, &pin, &run.id, 3, |_, _| Ok(None)).await?
            else {
                panic!("expected the pending plan")
            };
            let waiting = store.pipeline_steps(&actor, &run.id)?;
            assert_eq!(waiting.len(), 1);
            assert_eq!(waiting[0].id, approval.step_attempt_id);

            // Synthetic caller decisions; all attempts and outputs come from the Store.
            drive(&store, &actor, &pin, &run.id, 1, |_, text| {
                assert_eq!(text, run.input);
                Ok(Some(true))
            })
            .await?;
            assert_eq!(store.pipeline_steps(&actor, &run.id)?.len(), 1);
            drive(&store, &actor, &pin, &run.id, 2, |_, text| {
                assert_eq!(text, "- Fixed scrolling.");
                Ok(Some(approve_review))
            })
            .await?;
            let done = store.pipeline_run(&actor, &run.id)?;
            let steps = store.pipeline_steps(&actor, &run.id)?;
            assert_eq!(steps[4].step_id, "review");
            if approve_review {
                assert_eq!(done.state, "completed");
                assert_eq!(done.output.as_deref(), Some("- Fixed scrolling."));
                assert_eq!(steps[5].step_id, "emit");
            } else {
                assert_eq!(done.failure_code.as_deref(), Some("approval_denied"));
                assert!(done.output.is_none());
                assert_eq!(steps.len(), 5);
            }
        }
        Ok(())
    }
}
