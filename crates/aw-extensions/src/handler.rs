//! Executable Handler publication, not selector authority, durable activation or ACK.
use super::{
    action::stage_action,
    callback::{prepare_callbacks, Callback},
    Error, Options, ProcessAction, Result, ScopedProcessInvocation,
};
use aw_agent_core::{
    extension_registry::authoring::ActionHandle, EventHandlerKey, ExtensionRegistry,
};
use aw_control::{
    event_subject::EventPattern,
    process_extension::{Body, DefinitionRef, Fault, Role, MAX_DEFINITIONS},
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
    let selection = SelectedProcessHandler {
        definition: selected,
        selector,
        delivery_schema,
    };
    Ok(
        install_process_callbacks(registry, expected_revision, options, &[], selection)
            .await?
            .handler,
    )
}

pub struct SelectedProcessHandler<'a> {
    pub definition: &'a DefinitionRef,
    pub selector: &'a EventPattern,
    pub delivery_schema: NonZeroU32,
}

pub struct InstalledProcessCallbacks {
    /// Returned in manifest order. Each handle identifies its exact Action registration.
    pub actions: Vec<ActionHandle<ProcessAction>>,
    pub handler: EventHandlerKey<ProcessHandler>,
}

/// Publish the exact selected set: one Handler and zero or more pinned Actions,
/// sharing one validated connection. Nothing is invoked or activated here.
pub async fn install_process_callbacks(
    registry: &ExtensionRegistry,
    expected_revision: u64,
    options: &Options,
    actions: &[DefinitionRef],
    handler: SelectedProcessHandler<'_>,
) -> Result<InstalledProcessCallbacks> {
    let selected = handler.definition;
    if selected.role != Role::EventHandler {
        return Err(Error::Denied("select an EventHandler definition"));
    }
    if actions.len() >= MAX_DEFINITIONS {
        return Err(Error::Limit("too many selected callbacks"));
    }
    let mut required = std::collections::BTreeMap::new();
    for pin in actions {
        if pin.owner != selected.owner
            || pin.role != Role::Action
            || required.insert(&pin.id, pin).is_some()
        {
            return Err(Error::Denied("invalid or duplicate selected Action"));
        }
    }
    let (owner, mut callbacks) =
        prepare_callbacks(registry, expected_revision, options, Some(&selected.owner)).await?;
    let mismatch = || Error::Denied("offer differs from selected Handler and Actions");
    if callbacks.len() != actions.len() + 1 {
        return Err(mismatch());
    }
    let index = callbacks
        .iter()
        .position(|c| c.definition() == selected)
        .ok_or_else(mismatch)?;
    let executable = callbacks.remove(index);
    for callback in &callbacks {
        let def = callback.definition();
        if required.remove(&def.id) != Some(def) {
            return Err(mismatch());
        }
    }
    registry.register(&owner, Some(expected_revision), |stage| {
        let actions = callbacks
            .into_iter()
            .map(|c| stage_action(stage, c))
            .collect::<Result<_>>()?;
        executable.require_available()?;
        let handler = stage.event_handler(
            selected.id.as_str(),
            handler.selector.as_str(),
            handler.delivery_schema.get(),
            ProcessHandler(executable),
        )?;
        Ok(InstalledProcessCallbacks { actions, handler })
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
    pub async fn invoke<'a>(
        &self,
        ctx: impl Into<ScopedProcessInvocation<'a>>,
        released: Body,
    ) -> Result<std::result::Result<Body, Fault>> {
        self.0.invoke(ctx.into(), released).await
    }
}
