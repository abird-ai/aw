//! Executable Handler publication, not selector authority, durable activation or ACK.
use super::{
    action::stage_action,
    agent_members::{model_name, ProcessAgentHook, ProcessAgentView, ProcessTool},
    callback::{prepare_callbacks, Callback},
    Error, Options, ProcessAction, ProcessDefinitions, Result, ScopedProcessInvocation,
};
use aw_agent_core::{
    extension_registry::{
        authoring::{ActionHandle, ExtensionToolKey},
        validate_local_id,
    },
    ComponentVersion, EventHandlerKey, ExtensionRegistry, HookKey, ViewHandle,
};
use aw_control::{
    event_subject::EventPattern,
    process_extension::{Body, Declaration, DefinitionRef, Fault, Role, MAX_DEFINITIONS},
};
use std::{
    collections::BTreeMap,
    num::{NonZeroU32, NonZeroU64},
};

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

#[derive(Default)]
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
    Ok(install_process_members(
        registry,
        expected_revision,
        options,
        SelectedProcessMembers {
            actions,
            handlers,
            ..Default::default()
        },
    )
    .await?
    .callbacks)
}

/// Exact complete offer. The host supplies one fresh source epoch for the
/// selected Tools; Hook selection here is not Agent attachment.
#[derive(Default)]
pub struct SelectedProcessMembers<'a> {
    pub tools: Option<(NonZeroU64, &'a [DefinitionRef])>,
    pub hooks: &'a [DefinitionRef],
    pub agent_views: &'a [DefinitionRef],
    pub actions: &'a [DefinitionRef],
    pub handlers: &'a [SelectedProcessHandler<'a>],
}

#[derive(Default)]
pub struct InstalledProcessMembers {
    pub tools: Vec<ExtensionToolKey<ProcessTool>>,
    pub hooks: Vec<HookKey<ProcessAgentHook>>,
    pub agent_views: Vec<ViewHandle<ProcessAgentView>>,
    pub callbacks: InstalledProcessCallbackSet,
}

/// Publish a whole pinned Tool/Hook/View/Action/Handler set in one root generation.
/// No ToolPolicy grant, Agent binding, port release or durable activation.
pub async fn install_process_members(
    registry: &ExtensionRegistry,
    expected_revision: u64,
    options: &Options,
    selection: SelectedProcessMembers<'_>,
) -> Result<InstalledProcessMembers> {
    install_process_offer(registry, expected_revision, options, selection, &[], |_| {
        Ok(())
    })
    .await
    .map(|(members, ())| members)
}

/// Publish the entire offer in one root transaction. In addition to member
/// pins, select exact Resource/Event/State/Setting/UI declarations. Supply
/// each host type, owner or presentation slot exactly once in 'register'.
pub async fn install_process_offer<T>(
    registry: &ExtensionRegistry,
    expected_revision: u64,
    options: &Options,
    selection: SelectedProcessMembers<'_>,
    definitions: &[Declaration],
    register: impl FnOnce(&mut ProcessDefinitions<'_, '_>) -> Result<T>,
) -> Result<(InstalledProcessMembers, T)> {
    let SelectedProcessMembers {
        tools,
        hooks,
        agent_views,
        actions,
        handlers,
    } = selection;
    let pins = tools.map_or(&[][..], |(_, pins)| pins);
    if pins.len() > super::MAX_TOOLS
        || hooks.len() > super::MAX_HOOKS
        || agent_views.len() > aw_agent_core::view::MAX_VIEW_NAMES
        || (pins.len() + hooks.len() + agent_views.len())
            .saturating_add(actions.len())
            .saturating_add(handlers.len())
            .saturating_add(definitions.len())
            > MAX_DEFINITIONS
    {
        return Err(Error::Limit("too many selected callbacks"));
    }
    for def in definitions {
        match def.definition.role {
            Role::Event | Role::Resource | Role::State => {}
            #[cfg(feature = "native-ui")]
            Role::Setting | Role::Ui => {}
            _ => return Err(Error::Denied("unsupported host-bound Process definition")),
        }
    }
    let mut wanted = BTreeMap::new();
    let mut hook_ids = std::collections::BTreeSet::new();
    for (pin, role) in actions
        .iter()
        .map(|p| (p, Role::Action))
        .chain(pins.iter().map(|p| (p, Role::Tool)))
        .chain(hooks.iter().map(|p| (p, p.role)))
        .chain(agent_views.iter().map(|p| (p, Role::View)))
        .chain(handlers.iter().map(|h| (h.definition, Role::EventHandler)))
        .chain(
            definitions
                .iter()
                .map(|d| (&d.definition, d.definition.role)),
        )
    {
        validate_local_id(pin.id.as_str())?;
        if role != pin.role || wanted.insert((role, &pin.id), pin).is_some() {
            return Err(Error::Denied("invalid or duplicate selected callback"));
        }
    }
    for pin in hooks {
        if !matches!(
            pin.role,
            Role::PromptHook | Role::ToolCallHook | Role::ToolResultHook
        ) || !hook_ids.insert(&pin.id)
        {
            return Err(Error::Denied("invalid or duplicate selected Agent Hook"));
        }
    }
    for pin in pins {
        model_name(pin)?;
    }
    let owner = &wanted
        .values()
        .next()
        .ok_or(Error::Denied("select at least one callback definition"))?
        .owner;
    if wanted.values().any(|p| p.owner != *owner) {
        return Err(Error::Denied("selected callbacks have different owners"));
    }
    let (extension, callbacks) =
        prepare_callbacks(registry, expected_revision, options, Some(owner)).await?;
    let mismatch = || Error::Denied("offer differs from selected callbacks");
    if callbacks.len() != wanted.len()
        || callbacks.iter().any(|c| {
            let pin = c.definition();
            wanted.remove(&(pin.role, &pin.id)) != Some(pin)
        })
    {
        return Err(mismatch());
    }

    let mut pending = Vec::with_capacity(definitions.len());
    let mut prepared = Vec::with_capacity(pins.len());
    let mut selected_hooks = Vec::with_capacity(hooks.len());
    let mut selected_views = Vec::with_capacity(agent_views.len());
    let mut selected_actions = Vec::with_capacity(actions.len());
    let mut selected_handlers = Vec::with_capacity(handlers.len());
    for callback in callbacks {
        let role = callback.definition().role;
        if role.callable() {
            callback.require_available()?;
        }
        if !role.callable() || role == Role::Ui {
            if !definitions.contains(callback.declaration()) {
                return Err(Error::Denied(
                    "Process declaration differs from host contract",
                ));
            }
            pending.push(callback);
            continue;
        }
        let def = callback.definition();
        match def.role {
            Role::Tool => prepared.push(ProcessTool::prepare(
                callback,
                tools.ok_or_else(mismatch)?.0,
            )?),
            Role::PromptHook | Role::ToolCallHook | Role::ToolResultHook => {
                selected_hooks.push((def.clone(), ProcessAgentHook::new(callback)?));
            }
            Role::View => selected_views.push((def.clone(), ProcessAgentView::new(callback)?)),
            Role::Action => selected_actions.push(callback),
            Role::EventHandler => {
                let h = handlers
                    .iter()
                    .find(|h| h.definition == def)
                    .ok_or_else(mismatch)?;
                selected_handlers.push((callback, h));
            }
            _ => return Err(mismatch()),
        }
    }
    registry.register(&extension, Some(expected_revision), |stage| {
        let mut installed = InstalledProcessMembers::default();
        for tool in prepared {
            installed.tools.push(stage.tool(tool)?);
        }
        for (pin, hook) in selected_hooks {
            installed.hooks.push(stage.hook(
                pin.id.as_str(),
                pin.revision.as_str(),
                pin.contract_version.get(),
                hook,
            )?);
        }
        for (pin, view) in selected_views {
            installed.agent_views.push(stage.view(
                pin.id.as_str(),
                ComponentVersion::new(pin.revision.as_str(), pin.contract_version.get())?,
                view,
            )?);
        }
        for callback in selected_actions {
            installed
                .callbacks
                .actions
                .push(stage_action(stage, callback)?);
        }
        for (c, h) in selected_handlers {
            c.require_available()?;
            installed
                .callbacks
                .handlers
                .push(stage.pinned_event_handler(
                    h.definition.id.as_str(),
                    h.selector.as_str(),
                    h.delivery_schema,
                    ComponentVersion::new(
                        h.definition.revision.as_str(),
                        h.definition.contract_version.get(),
                    )?,
                    ProcessHandler(c),
                )?);
        }
        let keys = ProcessDefinitions::publish(stage, pending, register)?;
        Ok((installed, keys))
    })
}

impl ProcessHandler {
    /// Only a poisoned connection or observed leader exit qualifies. Busy is false;
    /// an observation failure is an error, not loss. Never claims descendant exit.
    pub fn retired(&self) -> Result<bool> {
        self.0.retired()
    }

    /// Observe this exact connection. Cancelling the wait neither cancels a
    /// callback nor retires the Process. No receipt or activation is changed.
    pub async fn wait_retired(&self) -> Result<()> {
        self.0.wait_retired().await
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
