//! Match ABI 3 definitions to host codecs, content, owners and UI slots.
//! The Process never receives a registry, State handle or Event key.
use super::callback::Callback;
use aw_agent_core::{
    extension_registry::authoring::ResourceHandle, ComponentVersion, Error, EventKey, EventPayload,
    ExtensionRegistration, ExtensionRegistrySnapshot, ExtensionUpdate, NativeStateKey, Result,
    StateContract, StateScope,
};
use aw_control::process_extension::{Declaration, Role};
use std::sync::Arc;

#[cfg(feature = "native-ui")]
use aw_agent_core::extension_registry::authoring::{
    ui::{
        settings::{OrdinarySetting, SettingDefinition, MAX_EXTENSION_SETTINGS},
        Slot,
    },
    PinnedSetting, StatusKey,
};

/// Native restrictions beyond the discovery wire contract.
pub(super) fn validate_selection<'a>(
    definitions: impl IntoIterator<Item = &'a Declaration>,
) -> Result<()> {
    #[cfg(feature = "native-ui")]
    let (mut settings, mut status) = (0, false);
    for def in definitions {
        let pin = &def.definition;
        match pin.role {
            Role::Event => {
                aw_agent_core::event_type::wire_event(pin.owner.as_str(), pin.id.as_str())?;
            }
            Role::Resource | Role::State => {}
            #[cfg(feature = "native-ui")]
            Role::Setting => {
                settings += 1;
                if settings > MAX_EXTENSION_SETTINGS {
                    return Err(Error::Limit("too many selected Process settings"));
                }
            }
            #[cfg(feature = "native-ui")]
            Role::Ui if !status => {
                super::ProcessStatus::validate(def)?;
                status = true;
            }
            _ => return Err(Error::Denied("unsupported host-bound Process definition")),
        }
    }
    Ok(())
}

type BindInert<'a> = Box<dyn FnOnce(&mut ProcessDefinitions<'_, '_>) -> Result<()> + Send + 'a>;

/// Host-owned declarations staged once alongside a restartable executable
/// offer. Only use returned keys after successful publication. UI renderers
/// are executable and selected separately with `install_with_status`.
pub struct SelectedInertDefinitions<'a> {
    pub(super) declarations: &'a [Declaration],
    pub(super) bind: BindInert<'a>,
}

impl<'a> SelectedInertDefinitions<'a> {
    pub fn new(
        declarations: &'a [Declaration],
        bind: impl FnOnce(&mut ProcessDefinitions<'_, '_>) -> Result<()> + Send + 'a,
    ) -> Self {
        Self {
            declarations,
            bind: Box::new(bind),
        }
    }
}

// Only the exact typed key survives. No registry, implementation, mutable
// value or author-supplied callback is retained for maintenance.
enum Access<'a, 'stage> {
    Check(&'a ExtensionRegistrySnapshot),
    Remove(&'a mut ExtensionUpdate<'stage>),
}
type InertKey = Box<dyn Fn(Access<'_, '_>) -> Result<()> + Send + Sync>;

#[derive(Clone)]
pub(super) struct InertKeys(Arc<[InertKey]>);

impl InertKeys {
    pub(super) fn require(&self, snapshot: &ExtensionRegistrySnapshot) -> Result<()> {
        self.0
            .iter()
            .try_for_each(|key| key(Access::Check(snapshot)))
    }

    pub(super) fn remove(&self, edit: &mut ExtensionUpdate<'_>) -> Result<()> {
        self.0.iter().try_for_each(|key| key(Access::Remove(edit)))
    }
}

/// One publication stage. Host-selected schemas must match the supplied
/// Rust types. As with native registration, do not perform effects here.
pub struct ProcessDefinitions<'a, 'stage> {
    stage: &'a mut ExtensionRegistration<'stage>,
    pending: Vec<Callback>,
    retained: Option<Vec<InertKey>>,
    failed: bool,
}

impl<'a, 'stage> ProcessDefinitions<'a, 'stage> {
    pub(super) fn publish<T>(
        stage: &'a mut ExtensionRegistration<'stage>,
        pending: Vec<Callback>,
        register: impl FnOnce(&mut Self) -> Result<T>,
        retain: bool,
    ) -> Result<(T, Option<InertKeys>)> {
        let mut defs = Self {
            stage,
            retained: retain.then(|| Vec::with_capacity(pending.len())),
            pending,
            failed: false,
        };
        let result = register(&mut defs)?;
        if defs.failed || !defs.pending.is_empty() {
            return Err(Error::Denied("incomplete Process definition binding"));
        }
        Ok((result, defs.retained.map(|keys| InertKeys(keys.into()))))
    }

    fn retain<T: Clone + Send + Sync + 'static>(
        &mut self,
        key: T,
        check: impl Fn(&ExtensionRegistrySnapshot, &T) -> Result<()> + Send + Sync + 'static,
        remove: impl Fn(&mut ExtensionUpdate<'_>, &T) -> Result<()> + Send + Sync + 'static,
    ) -> T {
        if let Some(keys) = &mut self.retained {
            let key = key.clone();
            keys.push(Box::new(move |access| match access {
                Access::Check(snapshot) => check(snapshot, &key),
                Access::Remove(edit) => remove(edit, &key),
            }));
        }
        key
    }

    fn bind<T>(
        &mut self,
        role: Role,
        id: &str,
        register: impl FnOnce(&mut ExtensionRegistration<'_>, Callback, ComponentVersion) -> Result<T>,
    ) -> Result<T> {
        if self.failed {
            return Err(Error::Denied("Process definition binding already failed"));
        }
        self.failed = true;
        let index = self
            .pending
            .iter()
            .position(|c| {
                let pin = c.definition();
                pin.role == role && pin.id.as_str() == id
            })
            .ok_or(Error::Denied("unselected or duplicate Process definition"))?;
        let member = self.pending.swap_remove(index);
        let pin = member.definition();
        let version = ComponentVersion::new(pin.revision.as_str(), pin.contract_version.get())?;
        let key = register(self.stage, member, version)?;
        self.failed = false;
        Ok(key)
    }

    /// Event schema only; no publication, subscription or Handler activation.
    pub fn event_type<T: EventPayload>(&mut self, id: &str) -> Result<EventKey<T>> {
        let key = self.bind(Role::Event, id, |stage, _, version| {
            stage.event_type(id, version)
        })?;
        Ok(self.retain(
            key,
            |s, key| s.event_type(key).map(drop),
            |edit, key| edit.remove_event_type(key),
        ))
    }

    /// Host-owned inert content or reference, not Project approval.
    pub fn resource<T: Send + Sync + 'static>(
        &mut self,
        id: &str,
        content: Arc<T>,
    ) -> Result<ResourceHandle<T>> {
        let key = self.bind(Role::Resource, id, |stage, _, version| {
            stage.resource(id, version, content)
        })?;
        Ok(self.retain(
            key,
            |s, key| s.resource(key).map(drop),
            |edit, key| edit.remove_resource(key),
        ))
    }

    /// Bind this exact declaration to the Store's typed Agent State contract.
    /// This registers a key, not a Store binding or a callback port grant.
    pub fn durable_state<
        T: serde::Serialize + serde::de::DeserializeOwned + Send + Sync + 'static,
    >(
        &mut self,
        id: &str,
    ) -> Result<aw_agent_core::StateKey<T>> {
        let key = self.bind(Role::State, id, |stage, member, version| {
            let state = member
                .declaration()
                .state
                .as_ref()
                .ok_or(Error::Denied("missing State contract"))?;
            let key = stage.durable_state::<T>(
                id,
                version.implementation_revision(),
                state.schema_version.get(),
                state.semantics.as_str(),
            )?;
            let descriptor = key.descriptor();
            if descriptor.contract.namespace != state.namespace.as_str()
                || descriptor.contract_version != version.contract_version()
            {
                return Err(Error::Denied(
                    "incompatible durable Agent State declaration",
                ));
            }
            Ok(key)
        })?;
        Ok(self.retain(
            key,
            |s, key| s.durable_state_descriptor(key).map(drop),
            |edit, key| edit.remove_durable_state(key),
        ))
    }

    /// Original host owner; no mutable value, access, persistence or CAS here.
    pub fn state<T: Send + Sync + 'static>(
        &mut self,
        id: &str,
        owner: Arc<T>,
    ) -> Result<NativeStateKey<T>> {
        let key = self.bind(Role::State, id, |stage, member, version| {
            let decl = member.declaration();
            let state = decl
                .state
                .as_ref()
                .ok_or(Error::Denied("missing State contract"))?;
            stage.state(
                id,
                version.implementation_revision(),
                version.contract_version(),
                StateContract {
                    owner: decl.definition.owner.as_str().into(),
                    namespace: state.namespace.as_str().into(),
                    key: id.into(),
                    scope: StateScope::Agent,
                    schema_version: state.schema_version.get(),
                    semantic_contract: state.semantics.as_str().into(),
                },
                owner,
            )
        })?;
        Ok(self.retain(
            key,
            |s, key| s.state_descriptor(key).map(drop),
            |edit, key| edit.remove_state(key),
        ))
    }

    /// One presentation-only renderer, in a host-selected status slot.
    #[cfg(feature = "native-ui")]
    pub fn status(&mut self, id: &str, slot: Slot) -> Result<StatusKey<super::ProcessStatus>> {
        self.bind(Role::Ui, id, |stage, member, version| {
            stage.status(id, version, slot, super::ProcessStatus::new(member)?)
        })
    }

    /// The host supplies the exact ordinary definition; never a secret.
    #[cfg(feature = "native-ui")]
    pub fn setting<T: OrdinarySetting + Clone + 'static>(
        &mut self,
        definition: SettingDefinition,
    ) -> Result<PinnedSetting<T>> {
        let name = definition.name.clone();
        let key = self.bind(Role::Setting, &name, |stage, _, version| {
            stage.setting(version, definition)
        })?;
        Ok(self.retain(
            key,
            |s, key| {
                s.settings()
                    .retain_definition(key.key())
                    .map(drop)
                    .map_err(|_| Error::Unavailable("Process setting not in snapshot"))
            },
            |edit, key| edit.remove_setting(key.key()),
        ))
    }
}
