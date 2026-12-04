#![cfg(feature = "pipeline-strategy")]

use aw_agent_core::{
    extension_registry::authoring::Action, CancellationToken, ComponentVersion, Error,
    ExtensionRegistry, LoopStrategy, PrincipalId, Result, ToolParallelism,
};
use aw_host::harness::strategy::{PipelineWork, ResolvedStrategy, StrategyRef};
use aw_store::{PipelineDirective, PipelineRevisionInfo, PipelineRunInfo, SessionStore};
use serde_json::{json, Value};
use std::{sync::Arc, time::Duration};

// A registered native controller gets one existing-owner operation, not the
// Store, an Agent, or a way to manufacture a settled external-step receipt.
struct Next;
impl Action for Next {
    type Context<'a> = PipelineWork<'a>;
    type Input = ();
    type Output = PipelineDirective;
    async fn run<'a>(&'a self, work: PipelineWork<'a>, (): ()) -> Result<PipelineDirective> {
        work.advance()
    }
}

fn define(
    store: &SessionStore,
    actor: &PrincipalId,
    steps: Value,
    seconds: u32,
) -> Result<PipelineRevisionInfo> {
    // Use the public pipeline definition codec, not encoded strategy invocation.
    let definition = serde_json::from_value(json!({
        "name": "strategy-workflow",
        "limits": {"max_steps": 2, "max_agent_steps": 1, "max_wall_seconds": seconds, "max_input_bytes": 8, "max_output_bytes": 8},
        "steps": steps,
    })).unwrap();
    store.pipeline_define(actor, definition)
}

fn admit(
    store: &SessionStore,
    actor: &PrincipalId,
    pin: &PipelineRevisionInfo,
    key: &str,
    input: &str,
) -> Result<PipelineRunInfo> {
    store.pipeline_admit_manual(
        actor,
        &pin.pipeline_id,
        Some(&pin.revision_id),
        None,
        key,
        input,
        None,
        None,
    )
}

#[tokio::test]
async fn checked_strategy_pins_feed_one_real_controller_the_original_pipeline_run() -> Result<()> {
    let store = SessionStore::in_memory()?;
    let actor = PrincipalId::new("internal:strategy:owner")?;
    let other = PrincipalId::new("internal:strategy:other")?;
    let pin = define(
        &store,
        &actor,
        json!([
            {"kind":"transform", "id":"trim", "transform":{"builtin":"trim"}},
            {"kind":"emit", "id":"done"}
        ]),
        120,
    )?;
    let newer = define(&store, &actor, json!([{"kind":"emit", "id":"new"}]), 120)?;
    assert_eq!(pin.pipeline_id, newer.pipeline_id);
    assert_ne!(pin.revision_id, newer.revision_id);

    let root = ExtensionRegistry::new();
    let (loop_key, next) = root.register("native", Some(0), |r| {
        Ok((
            r.loop_strategy(
                "original",
                "serial:1",
                1,
                LoopStrategy::new(ToolParallelism::default())?,
            )?,
            r.action(
                "next",
                ComponentVersion::new("next-v1", 1)?,
                "Next",
                "Inspect or advance the admitted pipeline",
                Arc::new(Next),
            )?,
        ))
    })?;
    let snapshot = root.snapshot()?;
    let ResolvedStrategy::OriginalLoop(original) =
        StrategyRef::<Next>::OriginalLoop(&loop_key).resolve(&snapshot, None)?
    else {
        panic!("expected original loop")
    };
    assert!(Arc::ptr_eq(&original, &snapshot.loop_strategy(&loop_key)?));
    let ResolvedStrategy::Controller(controller) =
        StrategyRef::Controller(&next).resolve(&snapshot, None)?
    else {
        panic!("expected registered action")
    };
    assert!(Arc::ptr_eq(&controller, &snapshot.action(&next)?));
    let foreign = ExtensionRegistry::new().snapshot()?;
    assert!(StrategyRef::Controller(&next)
        .resolve(&foreign, None)
        .is_err());

    assert!(matches!(
        StrategyRef::<Next>::Workflow(&pin).resolve(&snapshot, None),
        Err(Error::Unavailable(_))
    ));
    assert!(matches!(
        StrategyRef::<Next>::Workflow(&pin).resolve(&snapshot, Some((&store, &other))),
        Err(Error::Denied(_))
    ));
    let mut alias = pin.clone();
    alias.revision_id = pin.revision_no.to_string();
    assert!(matches!(
        StrategyRef::<Next>::Workflow(&alias).resolve(&snapshot, Some((&store, &actor))),
        Err(Error::Conflict(_))
    ));
    let mut relaxed = pin.clone();
    relaxed.definition.limits.max_output_bytes += 1;
    assert!(matches!(
        StrategyRef::<Next>::Workflow(&relaxed).resolve(&snapshot, Some((&store, &actor))),
        Err(Error::Conflict(_))
    ));
    let ResolvedStrategy::Workflow(workflow) =
        StrategyRef::<Next>::Workflow(&pin).resolve(&snapshot, Some((&store, &actor)))?
    else {
        panic!("expected workflow")
    };
    assert_eq!(workflow.revision(), &pin);
    assert!(matches!(
        admit(&store, &actor, &pin, "oversize", "123456789"),
        Err(Error::Limit(_))
    ));
    let wrong = admit(&store, &actor, &newer, "new-run", "ok")?;
    let run = admit(&store, &actor, &pin, "exact-run", " hi ")?;
    let live = CancellationToken::new();
    assert!(matches!(
        workflow.for_run(&wrong.id, &live),
        Err(Error::Conflict(_))
    ));
    assert!(store.pipeline_steps(&actor, &wrong.id)?.is_empty());
    let stop = CancellationToken::new();
    let work = workflow.for_run(&run.id, &stop)?;
    stop.cancel();
    assert!(matches!(
        controller.run(work, ()).await,
        Err(Error::Cancelled)
    ));
    assert_eq!(store.pipeline_run(&actor, &run.id)?, run);

    let PipelineDirective::Completed { run: done } = controller
        .run(workflow.for_run(&run.id, &live)?, ())
        .await?
    else {
        panic!("expected original completion")
    };
    assert_eq!(done, store.pipeline_run(&actor, &run.id)?);
    assert_eq!(done.output.as_deref(), Some("hi"));
    assert_eq!(done.deadline_at, run.deadline_at);
    let attempts = workflow.for_run(&run.id, &live)?.attempts()?;
    assert_eq!(attempts, store.pipeline_steps(&actor, &run.id)?);
    assert_eq!(attempts.len(), 2);
    assert_eq!(attempts[0].receipt.as_ref().unwrap()["changed"], true);
    Ok(())
}

#[test]
fn expired_run_does_not_turn_a_started_agent_intent_into_a_retry_or_result() -> Result<()> {
    let store = SessionStore::in_memory()?;
    let actor = PrincipalId::new("internal:strategy:owner")?;
    let pin = define(
        &store,
        &actor,
        json!([{"kind":"agent", "id":"child", "role":"main"}]),
        2,
    )?;
    let snapshot = ExtensionRegistry::new().snapshot()?;
    let ResolvedStrategy::Workflow(workflow) =
        StrategyRef::<Next>::Workflow(&pin).resolve(&snapshot, Some((&store, &actor)))?
    else {
        panic!("expected workflow")
    };
    let live = CancellationToken::new();
    let submitted = admit(&store, &actor, &pin, "started", "question")?;
    let PipelineDirective::Agent { attempt, .. } =
        workflow.for_run(&submitted.id, &live)?.advance()?
    else {
        panic!("expected original Agent intent")
    };
    let idle = admit(&store, &actor, &pin, "idle", "question")?;
    // Use the real Store clock; no database or attempt manipulation.
    std::thread::sleep(Duration::from_millis(2100));
    let PipelineDirective::Failed { run } = workflow.for_run(&idle.id, &live)?.advance()? else {
        panic!("expected expired idle run")
    };
    assert_eq!(run.failure_code.as_deref(), Some("deadline_exceeded"));
    let PipelineDirective::UnknownExternal {
        run,
        attempt: pending,
    } = workflow.for_run(&submitted.id, &live)?.advance()?
    else {
        panic!("must inspect the started attempt, even after its deadline")
    };
    assert_eq!(pending, attempt);
    assert_eq!(run.deadline_at, submitted.deadline_at);
    assert!(run.output.is_none());
    assert_eq!(
        workflow.for_run(&submitted.id, &live)?.attempts()?,
        vec![attempt]
    );
    Ok(())
}
