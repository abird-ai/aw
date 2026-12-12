//! Executable Handler publication, not selector authority, durable activation or ACK.
use super::{
    callback::{prepare_callbacks, Callback},
    Error, Options, ProcessInvocation, Result,
};
use aw_agent_core::{EventHandlerKey, ExtensionRegistry};
use aw_control::{
    event_subject::EventPattern,
    process_extension::{Body, DefinitionRef, Fault, Role},
};
use std::num::NonZeroU32;

pub struct ProcessHandler(Callback);

/// Install one exact Handler-only offer. The host supplies its selector and durable
/// delivery schema; neither is inferred from the child's requested ports or interface version.
pub async fn install_process_handler(
    registry: &ExtensionRegistry,
    expected_revision: u64,
    options: &Options,
    selected: &DefinitionRef,
    selector: &EventPattern,
    delivery_schema: NonZeroU32,
) -> Result<EventHandlerKey<ProcessHandler>> {
    if selected.role != Role::EventHandler {
        return Err(Error::Denied("select an EventHandler definition"));
    }
    let (owner, callbacks) =
        prepare_callbacks(registry, expected_revision, options, Some(&selected.owner)).await?;
    let [callback]: [Callback; 1] = callbacks
        .try_into()
        .map_err(|_| Error::Denied("select an exact Handler-only offer"))?;
    if callback.definition() != selected {
        return Err(Error::Denied("select an exact Handler-only offer"));
    }
    registry.register(&owner, Some(expected_revision), |stage| {
        callback.require_available()?;
        stage.event_handler(
            selected.id.as_str(),
            selector.as_str(),
            delivery_schema.get(),
            ProcessHandler(callback),
        )
    })
}

impl ProcessHandler {
    /// Only a poisoned connection or observed leader exit qualifies. Busy is false;
    /// an observation failure is an error, not loss. Never claims descendant exit.
    pub fn retired(&self) -> Result<bool> {
        self.0.retired()
    }

    /// Invoke once with data released by the receipt owner. Does not poll,
    /// ACK, restart or reconcile an unknown external effect.
    pub async fn invoke(
        &self,
        ctx: ProcessInvocation<'_>,
        released: Body,
    ) -> Result<std::result::Result<Body, Fault>> {
        self.0.invoke(ctx, released).await
    }
}
