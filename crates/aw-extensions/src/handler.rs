//! Executable Handler publication, not selector authority, durable activation or ACK.
use super::{
    action::stage_action,
    callback::{prepare_callbacks, Callback},
    Error, Options, ProcessAction, Result, ScopedProcessInvocation,
};
use aw_agent_core::{
    extension_registry::{authoring::ActionHandle, validate_local_id},
    ComponentVersion, EventHandlerKey, ExtensionRegistry,
};
use aw_control::{
    event_subject::EventPattern,
    process_extension::{Body, DefinitionRef, Fault, Role, MAX_DEFINITIONS},
};
use std::{collections::BTreeMap, num::NonZeroU32};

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

#[derive(Clone, Copy)]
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
    let mut installed =
        install_process_callback_set(registry, expected_revision, options, actions, &[handler])
            .await?;
    Ok(InstalledProcessCallbacks {
        actions: installed.actions,
        handler: installed
            .handlers
            .pop()
            .expect("one exact Handler selected"),
    })
}

pub struct InstalledProcessCallbackSet {
    /// Each list is in manifest order. Publication does not activate a cursor.
    pub actions: Vec<ActionHandle<ProcessAction>>,
    pub handlers: Vec<EventHandlerKey<ProcessHandler>>,
}

/// Publish one nonempty, exactly selected Action/Handler offer in the original
/// registry. An Action-only offer needs no Handler. Each selected Handler keeps
/// its own selector and delivery schema; all callbacks share the Process.
pub async fn install_process_callback_set(
    registry: &ExtensionRegistry,
    expected_revision: u64,
    options: &Options,
    actions: &[DefinitionRef],
    handlers: &[SelectedProcessHandler<'_>],
) -> Result<InstalledProcessCallbackSet> {
    if actions.len().saturating_add(handlers.len()) > MAX_DEFINITIONS {
        return Err(Error::Limit("too many selected callbacks"));
    }
    let first = actions
        .first()
        .or_else(|| handlers.first().map(|h| h.definition))
        .ok_or(Error::Denied("select at least one callback definition"))?;
    let owner = &first.owner;
    let mut wanted_actions = BTreeMap::new();
    for pin in actions {
        validate_local_id(pin.id.as_str())?;
        if &pin.owner != owner
            || pin.role != Role::Action
            || wanted_actions.insert(&pin.id, pin).is_some()
        {
            return Err(Error::Denied("invalid or duplicate selected Action"));
        }
    }
    let mut wanted_handlers = BTreeMap::new();
    for h in handlers {
        let pin = h.definition;
        validate_local_id(pin.id.as_str())?;
        if &pin.owner != owner
            || pin.role != Role::EventHandler
            || wanted_handlers.insert(&pin.id, h).is_some()
        {
            return Err(Error::Denied("invalid or duplicate selected Handler"));
        }
    }
    let (extension, callbacks) =
        prepare_callbacks(registry, expected_revision, options, Some(owner)).await?;
    let mismatch = || Error::Denied("offer differs from selected callbacks");
    if callbacks.len() != actions.len() + handlers.len() {
        return Err(mismatch());
    }
    let mut selected_actions = Vec::with_capacity(actions.len());
    let mut selected_handlers = Vec::with_capacity(handlers.len());
    for callback in callbacks {
        let def = callback.definition();
        match def.role {
            Role::Action if wanted_actions.remove(&def.id) == Some(def) => {
                selected_actions.push(callback)
            }
            Role::EventHandler => {
                let h = wanted_handlers
                    .remove(&def.id)
                    .filter(|h| h.definition == def)
                    .ok_or_else(mismatch)?;
                selected_handlers.push((callback, h));
            }
            _ => return Err(mismatch()),
        }
    }
    registry.register(&extension, Some(expected_revision), |stage| {
        let actions = selected_actions
            .into_iter()
            .map(|c| stage_action(stage, c))
            .collect::<Result<_>>()?;
        let handlers = selected_handlers
            .into_iter()
            .map(|(c, h)| {
                c.require_available()?;
                stage.pinned_event_handler(
                    h.definition.id.as_str(),
                    h.selector.as_str(),
                    h.delivery_schema,
                    ComponentVersion::new(
                        h.definition.revision.as_str(),
                        h.definition.contract_version.get(),
                    )?,
                    ProcessHandler(c),
                )
            })
            .collect::<Result<_>>()?;
        Ok(InstalledProcessCallbackSet { actions, handlers })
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
