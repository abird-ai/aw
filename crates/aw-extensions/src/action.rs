//! Explicit installation of an Action-only offer in the original native registry.
use super::{
    callback::{prepare_callbacks, Callback},
    Error, Options, ProcessInvocation, Result, ScopedProcessInvocation,
};
use aw_agent_core::{
    extension_registry::authoring::{Action, ActionHandle},
    ComponentVersion, ExtensionRegistration, ExtensionRegistry,
};
use aw_control::process_extension::{Body, Fault, Role};
use std::sync::Arc;

pub type ActionInvocation<'a> = ProcessInvocation<'a>;
pub struct ProcessAction(Callback);

/// Install the entire Action-only offer in the caller's original registry. A
/// mixed offer is inspectable but never partially installed by this operation.
pub async fn install_process_actions(
    registry: &ExtensionRegistry,
    expected_revision: u64,
    options: &Options,
) -> Result<Vec<ActionHandle<ProcessAction>>> {
    let (owner, callbacks) = prepare_callbacks(registry, expected_revision, options, None).await?;
    if callbacks.is_empty()
        || callbacks
            .iter()
            .any(|c| c.definition().role != Role::Action)
    {
        return Err(Error::Denied(
            "Action installation needs an Action-only offer",
        ));
    }
    registry.register(&owner, Some(expected_revision), |stage| {
        callbacks
            .into_iter()
            .map(|callback| stage_action(stage, callback))
            .collect()
    })
}

pub(super) fn stage_action(
    stage: &mut ExtensionRegistration<'_>,
    callback: Callback,
) -> Result<ActionHandle<ProcessAction>> {
    callback.require_available()?;
    let action = Arc::new(ProcessAction(callback));
    let def = action.0.definition();
    stage.action(
        def.id.as_str(),
        ComponentVersion::new(def.revision.as_str(), def.contract_version.get())?,
        def.id.as_str(),
        "",
        action.clone(),
    )
}

impl Action for ProcessAction {
    type Input = Body;
    type Output = std::result::Result<Body, Fault>;
    type Context<'a> = ActionInvocation<'a>;
    async fn run<'a>(&'a self, ctx: Self::Context<'a>, input: Body) -> Result<Self::Output> {
        self.invoke(ctx, input).await
    }
}

impl ProcessAction {
    /// Invoke with the host's scoped releases; plain `Action::run` remains supported.
    pub async fn invoke<'a>(
        &self,
        ctx: impl Into<ScopedProcessInvocation<'a>>,
        input: Body,
    ) -> Result<std::result::Result<Body, Fault>> {
        self.0.invoke(ctx.into(), input).await
    }

    /// Observation only, not authority or proof of descendant exit.
    pub fn is_available(&self) -> bool {
        self.0.available()
    }
}
