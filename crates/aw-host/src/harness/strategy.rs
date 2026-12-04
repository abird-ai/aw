//! Native strategy references for a trusted embedding host. Only the original
//! loop has an Agent installation slot. Selecting a workflow or controller here
//! neither changes that slot nor authorizes any work.

use aw_agent_core::{
    extension_registry::authoring::{Action, ActionHandle},
    CancellationToken, Error, ExtensionRegistrySnapshot, LoopStrategy, LoopStrategyKey,
    PrincipalId, Result,
};
use aw_store::{PipelineDirective, PipelineRevisionInfo, PipelineStepAttemptInfo, SessionStore};
use std::sync::Arc;

/// An exact native registration or an immutable revision from the pipeline owner.
/// No latest/name selector, registry generation, or policy routing preference.
pub enum StrategyRef<'a, A: Action> {
    OriginalLoop(&'a LoopStrategyKey),
    Workflow(&'a PipelineRevisionInfo),
    Controller(&'a ActionHandle<A>),
}

pub enum ResolvedStrategy<'a, A: Action> {
    OriginalLoop(Arc<LoopStrategy>),
    Workflow(Workflow<'a>),
    Controller(Arc<A>),
}

impl<'a, A: Action> StrategyRef<'a, A> {
    /// Resolve without starting a run or invoking an Action. For a workflow,
    /// the host supplies its configured Store and authenticated principal.
    /// A missing owner is unavailable; lookup denial is not a fallback to Loop.
    pub fn resolve(
        self,
        registrations: &ExtensionRegistrySnapshot,
        pipelines: Option<(&'a SessionStore, &'a PrincipalId)>,
    ) -> Result<ResolvedStrategy<'a, A>> {
        match self {
            Self::OriginalLoop(key) => registrations
                .loop_strategy(key)
                .map(ResolvedStrategy::OriginalLoop),
            Self::Controller(key) => registrations.action(key).map(ResolvedStrategy::Controller),
            Self::Workflow(revision) => {
                let (store, actor) =
                    pipelines.ok_or(Error::Unavailable("no pipeline owner configured"))?;
                let actual = store.pipeline_revision(
                    actor,
                    &revision.pipeline_id,
                    Some(&revision.revision_id),
                )?;
                // Store also accepts names and revision numbers. Only the exact
                // returned identity and immutable definition satisfy this pin.
                if &actual != revision {
                    return Err(Error::Conflict(
                        "pipeline revision differs from strategy pin",
                    ));
                }
                Ok(ResolvedStrategy::Workflow(Workflow {
                    store,
                    actor,
                    revision,
                }))
            }
        }
    }
}

/// Definition custody only; not a pipeline binding, Agent or admitted run.
pub struct Workflow<'a> {
    store: &'a SessionStore,
    actor: &'a PrincipalId,
    revision: &'a PipelineRevisionInfo,
}

impl Workflow<'_> {
    pub fn revision(&self) -> &PipelineRevisionInfo {
        self.revision
    }

    /// Narrow a controller invocation to one already-admitted run. The run's
    /// revision is immutable; each subsequent Store operation reauthorizes it.
    pub fn for_run<'a>(
        &'a self,
        id: &'a str,
        stop: &'a CancellationToken,
    ) -> Result<PipelineWork<'a>> {
        check_stop(stop)?;
        let run = self.store.pipeline_run(self.actor, id)?;
        if run.pipeline_id != self.revision.pipeline_id
            || run.revision_id != self.revision.revision_id
        {
            return Err(Error::Conflict(
                "run was admitted under another pipeline revision",
            ));
        }
        Ok(PipelineWork {
            store: self.store,
            actor: self.actor,
            id,
            stop,
        })
    }
}

/// Single-use Action context. Drop to stop local coordination without changing
/// the run. No new admission, target choice, paid dispatch or settlement port.
pub struct PipelineWork<'a> {
    store: &'a SessionStore,
    actor: &'a PrincipalId,
    id: &'a str,
    stop: &'a CancellationToken,
}

impl PipelineWork<'_> {
    /// One `pipeline_next` call, which may commit multiple deterministic steps
    /// under the admitted limits/deadline. `Agent` is an intent, not child success;
    /// `UnknownExternal` still requires inspection. Do not poll it as a retry.
    /// Cooperative stop is checked before entry, never in place of a committed
    /// outcome. Cancelling an actual child Turn requires its original owner.
    pub fn advance(self) -> Result<PipelineDirective> {
        check_stop(self.stop)?;
        self.store.pipeline_next(self.actor, self.id)
    }

    /// Read the original bounded step history, including pending attempts. No
    /// join receipt is manufactured from a started, failed or missing child.
    pub fn attempts(self) -> Result<Vec<PipelineStepAttemptInfo>> {
        check_stop(self.stop)?;
        let attempts = self.store.pipeline_steps(self.actor, self.id)?;
        check_stop(self.stop)?;
        Ok(attempts)
    }
}

fn check_stop(stop: &CancellationToken) -> Result<()> {
    if stop.is_cancelled() {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}
