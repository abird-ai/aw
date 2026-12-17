//! Shared Process offer publication, not callback authority or durable activation.
mod restart;
pub use restart::ProcessInstallation;

use super::{
    action::stage_action,
    agent_members::{model_name, ProcessAgentHook, ProcessAgentView, ProcessTool},
    callback::{prepare_callbacks, Callback, Package},
    definitions::InertKeys,
    Error, Options, ProcessAction, ProcessDefinitions, Result, ScopedProcessInvocation,
};
use aw_agent_core::{
    extension_registry::{
        authoring::{ActionHandle, ExtensionToolKey},
        validate_local_id,
    },
    ComponentVersion, EventHandlerKey, ExtensionRegistration, ExtensionRegistry, HookKey,
    ViewHandle,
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

/// Install the entire Action-only offer in the caller's original registry. A
/// mixed offer is inspectable but never partially installed by this operation.
pub async fn install_process_actions(
    registry: &ExtensionRegistry,
    expected_revision: u64,
    options: &Options,
) -> Result<Vec<ActionHandle<ProcessAction>>> {
    let (members, ()) = Offer::action_only(registry, expected_revision, options)
        .await?
        .publish(
            Target::Install(registry, &[]),
            expected_revision,
            |_| Ok(()),
        )?;
    Ok(members.callbacks.actions)
}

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
    /// Optional host registrations for a restartable mixed installation.
    pub inert: Option<super::SelectedInertDefinitions<'a>>,
}

#[derive(Default)]
pub struct InstalledProcessMembers {
    pub tools: Vec<ExtensionToolKey<ProcessTool>>,
    pub hooks: Vec<HookKey<ProcessAgentHook>>,
    pub agent_views: Vec<ViewHandle<ProcessAgentView>>,
    pub callbacks: InstalledProcessCallbackSet,
    inert: Option<InertKeys>,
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
    let handlers = selection.handlers;
    select_offer(registry, expected_revision, options, selection, definitions)
        .await?
        .publish(
            Target::Install(registry, handlers),
            expected_revision,
            register,
        )
}

struct Offer<'a> {
    extension: Package<'a>,
    callbacks: Vec<Callback>,
    epoch: Option<NonZeroU64>,
}

impl Offer<'static> {
    async fn action_only(
        registry: &ExtensionRegistry,
        expected_revision: u64,
        options: &Options,
    ) -> Result<Self> {
        let (extension, callbacks) = prepare_callbacks(
            registry,
            expected_revision,
            options,
            None,
            &[],
            |declarations| {
                if declarations.is_empty()
                    || declarations
                        .iter()
                        .any(|d| d.definition.role != Role::Action)
                {
                    return Err(Error::Denied(
                        "Action installation needs an Action-only offer",
                    ));
                }
                Ok(())
            },
        )
        .await?;
        Ok(Self {
            extension,
            callbacks,
            epoch: None,
        })
    }
}

async fn select_offer<'a>(
    registry: &ExtensionRegistry,
    expected_revision: u64,
    options: &Options,
    selection: SelectedProcessMembers<'a>,
    definitions: &[Declaration],
) -> Result<Offer<'a>> {
    let SelectedProcessMembers {
        tools,
        hooks,
        agent_views,
        actions,
        handlers,
        inert,
    } = selection;
    let retained = inert.as_ref().map_or(&[][..], |plan| plan.declarations);
    let pins = tools.map_or(&[][..], |(_, pins)| pins);
    if pins.len() > super::MAX_TOOLS
        || hooks.len() > super::MAX_HOOKS
        || agent_views.len() > aw_agent_core::view::MAX_VIEW_NAMES
        || (pins.len() + hooks.len() + agent_views.len())
            .saturating_add(actions.len())
            .saturating_add(handlers.len())
            .saturating_add(definitions.len())
            .saturating_add(retained.len())
            > MAX_DEFINITIONS
    {
        return Err(Error::Limit("too many selected callbacks"));
    }
    let combined;
    let definitions = if inert.is_some() {
        if retained.is_empty()
            || retained.iter().any(|d| d.definition.role.callable())
            || definitions.iter().any(|d| d.definition.role != Role::Ui)
            || (pins.is_empty()
                && hooks.is_empty()
                && agent_views.is_empty()
                && actions.is_empty()
                && handlers.is_empty()
                && definitions.is_empty())
        {
            return Err(Error::Denied(
                "expected inert definitions alongside executable members",
            ));
        }
        if definitions.is_empty() {
            retained
        } else {
            aw_control::bounded_json_size(
                &(retained, definitions),
                aw_control::process_extension::MAX_MANIFEST_BYTES,
            )
            .map_err(|_| Error::Limit("selected definitions exceed manifest bound"))?;
            combined = [retained, definitions].concat();
            &combined
        }
    } else {
        definitions
    };
    super::definitions::validate_selection(definitions)?;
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
    let (extension, callbacks) = prepare_callbacks(
        registry,
        expected_revision,
        options,
        Some(owner),
        definitions,
        |declarations| {
            if declarations.len() != wanted.len()
                || declarations.iter().any(|d| {
                    let pin = &d.definition;
                    wanted.get(&(pin.role, &pin.id)).copied() != Some(pin)
                })
            {
                return Err(Error::Denied("offer differs from selected callbacks"));
            }
            Ok(())
        },
    )
    .await?;

    Ok(Offer {
        extension: Package {
            id: extension.id,
            inert,
        },
        callbacks,
        epoch: tools
            .filter(|(_, pins)| !pins.is_empty())
            .map(|(epoch, _)| epoch),
    })
}

enum Target<'a> {
    Install(&'a ExtensionRegistry, &'a [SelectedProcessHandler<'a>]),
    Restart(&'a mut ExtensionRegistry, &'a ProcessInstallation),
}

impl<'a> Target<'a> {
    fn handler(&self, pin: &DefinitionRef) -> Result<(&'a str, NonZeroU32)> {
        match self {
            Self::Install(_, handlers) => handlers
                .iter()
                .find(|h| h.definition == pin)
                .map(|h| (h.selector.as_str(), h.delivery_schema)),
            Self::Restart(_, previous) => previous
                .members()
                .callbacks
                .handlers
                .iter()
                .find(|h| h.id() == pin.id.as_str())
                .map(|h| {
                    (
                        h.pattern(),
                        NonZeroU32::new(h.schema_version()).expect("registered Handler schema"),
                    )
                }),
        }
        .ok_or(Error::Denied("missing selected Process Handler"))
    }
}

impl Offer<'_> {
    fn publish<T>(
        self,
        target: Target<'_>,
        expected_revision: u64,
        register: impl FnOnce(&mut ProcessDefinitions<'_, '_>) -> Result<T>,
    ) -> Result<(InstalledProcessMembers, T)> {
        let Self {
            extension: Package {
                id: extension,
                inert,
            },
            callbacks,
            epoch,
        } = self;
        // Restart preflight checked the exact host keys at this root revision.
        // The candidate matched the original declarations and the update
        // below fences the revision through publication.
        let retained = match &target {
            Target::Restart(_, original) => original.members().inert.clone(),
            Target::Install(..) => None,
        };
        let mut pending = Vec::new();
        let mut host = Vec::new();
        let mut prepared = Vec::new();
        let mut selected_hooks = Vec::new();
        let mut selected_views = Vec::new();
        let mut selected_actions = Vec::new();
        let mut selected_handlers = Vec::new();
        let mut peer = None;
        for callback in callbacks {
            let role = callback.definition().role;
            if !role.callable() {
                if inert.is_some() {
                    host.push(callback);
                } else if retained.is_none() {
                    pending.push(callback);
                }
                continue;
            }
            if peer.is_none() {
                callback.require_available()?;
                peer = Some(callback.client.clone());
            }
            let def = callback.definition();
            match def.role {
                Role::Tool => {
                    let epoch = epoch.ok_or(Error::Denied("missing Process Tool epoch"))?;
                    prepared.push((def.clone(), ProcessTool::prepare(callback, epoch)?));
                }
                Role::PromptHook | Role::ToolCallHook | Role::ToolResultHook => {
                    selected_hooks.push((def.clone(), ProcessAgentHook::new(callback)?));
                }
                Role::View => selected_views.push((def.clone(), ProcessAgentView::new(callback)?)),
                Role::Action => selected_actions.push(callback),
                Role::EventHandler => {
                    let (pattern, schema) = target.handler(def)?;
                    selected_handlers.push((callback, pattern, schema));
                }
                Role::Ui => pending.push(callback),
                _ => return Err(Error::Denied("unexpected executable Process role")),
            }
        }
        let publish = |stage: &mut ExtensionRegistration<'_>, tools| {
            let mut installed = InstalledProcessMembers {
                tools,
                ..Default::default()
            };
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
            for (c, pattern, schema) in selected_handlers {
                let pin = c.definition().clone();
                installed
                    .callbacks
                    .handlers
                    .push(stage.pinned_event_handler(
                        pin.id.as_str(),
                        pattern,
                        schema,
                        ComponentVersion::new(pin.revision.as_str(), pin.contract_version.get())?,
                        ProcessHandler(c),
                    )?);
            }
            installed.inert = if let Some(plan) = inert {
                let ((), keys) = ProcessDefinitions::publish(stage, host, plan.bind, true)?;
                keys
            } else {
                retained
            };
            let (keys, _) = ProcessDefinitions::publish(stage, pending, register, false)?;
            Ok((installed, keys))
        };
        let require_peer = || {
            let Some(peer) = &peer else { return Ok(()) };
            // This provisional peer is not dispatchable yet. Check once at
            // the original registry commit, without waiting or doing teardown
            // under the writer. Refusal drops the candidate outside the lock.
            let unavailable = || Error::Unavailable("selected callback process unavailable");
            let mut slot = peer.io.try_lock().map_err(|_| unavailable())?;
            let io = slot.as_mut().ok_or_else(unavailable)?;
            if !io.usable(None)? {
                return Err(unavailable());
            }
            Ok(())
        };
        match target {
            Target::Install(registry, _) => registry.register_checked(
                &extension,
                Some(expected_revision),
                |stage| {
                    let tools = prepared
                        .into_iter()
                        .map(|(_, tool)| stage.tool(tool))
                        .collect::<Result<_>>()?;
                    publish(stage, tools)
                },
                require_peer,
            ),
            Target::Restart(registry, original) => registry
                .update_checked(
                    &extension,
                    expected_revision,
                    |edit| {
                        #[cfg(feature = "native-ui")]
                        if let Some(status) = original.status() {
                            edit.remove_ui(status.key())?;
                        }
                        let previous = original.members();
                        for key in &previous.hooks {
                            edit.remove_hook(key)?;
                        }
                        for key in &previous.agent_views {
                            edit.remove_view(key)?;
                        }
                        for key in &previous.callbacks.actions {
                            edit.remove_action(key)?;
                        }
                        for key in &previous.callbacks.handlers {
                            edit.remove_event_handler(key)?;
                        }
                        let tools = prepared
                            .into_iter()
                            .map(|(pin, tool)| {
                                let name = model_name(&pin)?;
                                let key = previous
                                    .tools
                                    .iter()
                                    .find(|key| key.name() == name)
                                    .ok_or(Error::Denied("missing original Process Tool"))?;
                                edit.replace_tool(key, tool)
                            })
                            .collect::<Result<_>>()?;
                        publish(edit.registration(), tools)
                    },
                    require_peer,
                )
                .map(|(_, result)| result),
        }
    }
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

    /// Check the exact approved result schema before releasing input and
    /// decode under the original Process dispatch. A codec mismatch retires
    /// the connection. Neither a typed return nor an error advances a receipt.
    pub async fn invoke_typed<'a, T: serde::de::DeserializeOwned>(
        &self,
        ctx: impl Into<ScopedProcessInvocation<'a>>,
        released: Body,
        result_schema: &Body,
    ) -> Result<std::result::Result<T, Fault>> {
        self.0
            .invoke_typed(ctx.into(), released, result_schema)
            .await
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use aw_control::process_extension::Token;
    use serde_json::json;

    #[tokio::test]
    async fn peer_retirement_during_staging_aborts_offer_publication() -> Result<()> {
        let pin = DefinitionRef {
            owner: Token::new("demo").unwrap(),
            role: Role::Action,
            id: Token::new("plain").unwrap(),
            revision: Token::new("r1").unwrap(),
            contract_version: NonZeroU32::MIN,
        };
        let manifest = json!({"name":"demo", "revision":"v1", "definitions":[{
            "definition": &pin,
            "input_schema": {"type":"string"},
            "result_schema": {"type":"string"},
            "requested_ports": [],
        }]});
        let options = Options {
            abi: Some(3),
            processes: vec!["demo=/bin/sh".into()],
            pins: vec!["demo=v1".into()],
            child_args: vec![
                concat!("demo=", env!("CARGO_MANIFEST_DIR"), "/tests/action_peer.sh").into(),
                format!("demo={manifest}"),
            ],
            ..Default::default()
        };
        let registry = ExtensionRegistry::new();
        let offer = Offer::action_only(&registry, 0, &options).await?;
        let peer = offer.callbacks[0].client.clone();
        let result = offer.publish(Target::Install(&registry, &[]), 0, |_| {
            // Drop the real connection after staging the executable, but before CAS.
            assert!(peer.io.try_lock().unwrap().take().is_some());
            Ok(())
        });
        assert!(matches!(
            result,
            Err(Error::Unavailable("selected callback process unavailable"))
        ));
        assert_eq!(registry.revision()?, 0);
        Ok(())
    }
}
