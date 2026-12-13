//! Native host/user actions, content, Providers and Compactors. Definition lookup never enters
//! user code. Neither a key, a UI binding nor a retained snapshot is a grant.
//! The surface owner (`native-ui`) supplies the existing presentation, settings,
//! validation and resolution contracts; headless consumers do not link it.

mod process_hook;
mod provider_hook;
mod tool_catalog;
pub use process_hook::{PreparedProcessInfo, ProcessHook};
pub use provider_hook::{PreparedProviderInfo, ProviderHook, SelectedProviderHook};
pub use tool_catalog::{ExtensionToolKey, PreparedExtensionTool};

/// A preflight can object, never authorize the underlying operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreflightDecision {
    Continue,
    Veto,
}
pub use PreflightDecision as ProcessHookDecision;

use super::{
    DefinitionSnapshot, ExtensionRegistration, ExtensionRegistry, ExtensionRegistrySnapshot,
};
use crate::{
    compaction::{CompactionPreview, Compactor},
    registry::{self, NativeDefinition},
    AccountDescriptor, CompactionPolicy, ComponentVersion, Error, HistoryState, Provider,
    ProviderAccounts, ProviderComponent, Result,
};
use std::{future::Future, marker::PhantomData, sync::Arc};

/// A host-selected native operation. `Context` is the borrowed role-specific
/// input from the invoking owner, not a ToolContext or mutable registry. The
/// owner authenticates the caller, admits each effect and owns cancellation,
/// deadlines and settlement. Dropping the future is not an effect receipt.
pub trait Action: Send + Sync + 'static {
    type Input: Send + Sync + 'static;
    type Output: Send + Sync + 'static;
    type Context<'a>: Send;
    fn run<'a>(
        &'a self,
        ctx: Self::Context<'a>,
        input: Self::Input,
    ) -> impl Future<Output = Result<Self::Output>> + Send + 'a;
}

#[derive(Debug)]
pub struct DefinitionName {
    pub extension: String,
    pub id: String,
    pub version: ComponentVersion,
}

macro_rules! handle {
    ($name:ident) => {
        pub struct $name<T>(Arc<DefinitionName>, PhantomData<fn() -> T>);
        impl<T> Clone for $name<T> {
            fn clone(&self) -> Self {
                Self(self.0.clone(), PhantomData)
            }
        }
        impl<T> $name<T> {
            pub fn name(&self) -> &DefinitionName {
                &self.0
            }
        }
    };
}
handle!(ActionHandle);
handle!(ResourceHandle);
handle!(ProviderHandle);
handle!(CompactorHandle);
handle!(ProcessHookHandle);
handle!(ProviderHookHandle);

#[derive(Clone)]
pub struct ActionDescriptor {
    pub name: Arc<DefinitionName>,
    pub title: String,
    pub description: String,
}

// Small bounded definition lists. COW across unrelated publications; native
// erasure and idle checks stay in the original NativeDefinition primitive.
#[derive(Default, Clone)]
pub(super) struct AuthoringDefinitions {
    tools: Arc<crate::ToolRegistry>,
    actions: Arc<Vec<(ActionDescriptor, NativeDefinition)>>,
    resources: NamedDefinitions,
    providers: NamedDefinitions,
    compactors: NamedDefinitions,
    process_hooks: NamedDefinitions,
    provider_hooks: NamedDefinitions,
    #[cfg(feature = "native-ui")]
    surface: Arc<aw_ui_extension::Registry>,
}

fn new_name<'a>(
    extension: &str,
    id: &str,
    version: ComponentVersion,
    entries: impl ExactSizeIterator<Item = &'a DefinitionName>,
) -> Result<Arc<DefinitionName>> {
    registry::validate_local_id(id)?;
    if entries.len() >= 256 {
        return Err(Error::Limit("too many native definitions for role"));
    }
    for entry in entries {
        if entry.extension == extension
            && entry.id == id
            && entry.version.implementation_revision() == version.implementation_revision()
        {
            return Err(Error::Conflict("native revision already registered"));
        }
    }
    Ok(Arc::new(DefinitionName {
        extension: extension.into(),
        id: id.into(),
        version,
    }))
}

#[derive(Clone, Default)]
struct NamedDefinitions {
    entries: Arc<Vec<(Arc<DefinitionName>, NativeDefinition)>>,
    revision: u64,
}

impl NamedDefinitions {
    fn names(&self) -> impl ExactSizeIterator<Item = &DefinitionName> {
        self.entries.iter().map(|(name, _)| name.as_ref())
    }

    fn next_revision(&self) -> Result<u64> {
        self.revision
            .checked_add(1)
            .ok_or(Error::Limit("native definition revision exhausted"))
    }

    fn insert<T: Send + Sync + 'static>(
        &mut self,
        extension: &str,
        id: &str,
        version: ComponentVersion,
        value: Arc<T>,
    ) -> Result<Arc<DefinitionName>> {
        let name = new_name(extension, id, version, self.names())?;
        let revision = self.next_revision()?;
        Arc::make_mut(&mut self.entries).push((name.clone(), NativeDefinition::from_arc(value)));
        self.revision = revision;
        Ok(name)
    }

    fn index(&self, key: &Arc<DefinitionName>) -> Result<usize> {
        self.entries
            .iter()
            .position(|(name, _)| Arc::ptr_eq(name, key))
            .ok_or(Error::Unavailable("native definition not in snapshot"))
    }

    fn get<T: Send + Sync + 'static>(&self, key: &Arc<DefinitionName>) -> Result<Arc<T>> {
        self.entries[self.index(key)?].1.get()
    }

    fn remove(&mut self, key: &Arc<DefinitionName>) -> Result<()> {
        let index = self.index(key)?;
        self.entries[index].1.require_idle()?;
        let revision = self.next_revision()?;
        Arc::make_mut(&mut self.entries).remove(index);
        self.revision = revision;
        Ok(())
    }
}

impl ExtensionRegistration<'_> {
    pub fn action<A: Action>(
        &mut self,
        id: &str,
        version: ComponentVersion,
        title: &str,
        description: &str,
        action: Arc<A>,
    ) -> Result<ActionHandle<A>> {
        let result = (|| {
            if title.is_empty()
                || title.len() > 128
                || description.len() > 512
                || title
                    .chars()
                    .chain(description.chars())
                    .any(char::is_control)
            {
                return Err(Error::Config(
                    "invalid native Action title/description".into(),
                ));
            }
            let actions = &mut self.snapshot.authoring.actions;
            let name = new_name(
                self.extension,
                id,
                version,
                actions.iter().map(|(d, _)| d.name.as_ref()),
            )?;
            Arc::make_mut(actions).push((
                ActionDescriptor {
                    name: name.clone(),
                    title: title.into(),
                    description: description.into(),
                },
                NativeDefinition::from_arc(action),
            ));
            Ok(ActionHandle(name, PhantomData))
        })();
        self.contribution(result)
    }

    /// Trusted publisher supplies inert, bounded content (or an inert reference
    /// requiring a separate owner read). No file read, context admission, project
    /// trust, disclosure decision or serde codec is implicit in this operation.
    pub fn resource<T: Send + Sync + 'static>(
        &mut self,
        id: &str,
        version: ComponentVersion,
        content: Arc<T>,
    ) -> Result<ResourceHandle<T>> {
        let result = self
            .snapshot
            .authoring
            .resources
            .insert(self.extension, id, version, content)
            .map(|name| ResourceHandle(name, PhantomData));
        self.contribution(result)
    }

    pub fn compactor<C: Compactor>(
        &mut self,
        id: &str,
        version: ComponentVersion,
        compactor: Arc<C>,
    ) -> Result<CompactorHandle<C>> {
        let result = self
            .snapshot
            .authoring
            .compactors
            .insert(self.extension, id, version, compactor)
            .map(|name| CompactorHandle(name, PhantomData));
        self.contribution(result)
    }

    /// Publish a host-local adapter definition, not an account or model grant.
    pub fn provider<P: Provider + 'static>(
        &mut self,
        id: &str,
        version: ComponentVersion,
        provider: Arc<P>,
    ) -> Result<ProviderHandle<P>> {
        let result = self
            .snapshot
            .authoring
            .providers
            .insert(self.extension, id, version, provider)
            .map(|name| ProviderHandle(name, PhantomData));
        self.contribution(result)
    }
}

impl ExtensionRegistrySnapshot {
    pub fn actions(&self) -> impl Iterator<Item = &ActionDescriptor> {
        self.version.value.authoring.actions.iter().map(|(d, _)| d)
    }
    pub fn resources(&self) -> impl Iterator<Item = &DefinitionName> {
        self.version.value.authoring.resources.names()
    }

    pub fn compactors(&self) -> impl ExactSizeIterator<Item = &DefinitionName> {
        self.version.value.authoring.compactors.names()
    }

    pub fn compactor_revision(&self) -> u64 {
        self.version.value.authoring.compactors.revision
    }

    /// The caller authorizes the input history and output audience. No callback
    /// runs on registration, on failed lookup, or before policy checks.
    pub fn preview_compaction<C: Compactor>(
        &self,
        key: &CompactorHandle<C>,
        policy: &CompactionPolicy,
        released: &HistoryState,
    ) -> Result<CompactionPreview> {
        let implementation: Arc<C> = self.version.value.authoring.compactors.get(&key.0)?;
        policy.preview(released, implementation.as_ref())
    }

    pub fn providers(&self) -> impl ExactSizeIterator<Item = &DefinitionName> {
        self.version.value.authoring.providers.names()
    }

    pub fn provider_revision(&self) -> u64 {
        self.version.value.authoring.providers.revision
    }

    pub fn action<A: Action>(&self, key: &ActionHandle<A>) -> Result<Arc<A>> {
        self.version
            .value
            .authoring
            .actions
            .iter()
            .find(|(d, _)| Arc::ptr_eq(&d.name, &key.0))
            .ok_or(Error::Unavailable("Action not in snapshot"))?
            .1
            .get()
    }
    pub fn resource<T: Send + Sync + 'static>(&self, key: &ResourceHandle<T>) -> Result<Arc<T>> {
        self.version.value.authoring.resources.get(&key.0)
    }
}

impl ExtensionRegistry {
    /// Host-only: bind an exact adapter through the existing local account
    /// owner. Neither a definition snapshot nor an account pool can extract it.
    pub fn bind_provider<P: Provider + 'static>(
        &self,
        key: &ProviderHandle<P>,
        accounts: &ProviderAccounts,
        account: AccountDescriptor,
    ) -> Result<()> {
        let provider: Arc<P> = self
            .owner
            .current()?
            .value
            .authoring
            .providers
            .get(&key.0)?;
        accounts.register_versioned(
            account,
            provider,
            ProviderComponent {
                owner: key.0.extension.clone(),
                id: key.0.id.clone(),
                version: key.0.version.clone(),
            },
        )
    }

    // Like the native leaves: no shared facade, snapshot or reader during
    // withdrawal. Compare the expected *root* revision at this root API.
    fn change_authored_exclusive<R>(
        &mut self,
        expected: Option<u64>,
        change: impl FnOnce(&mut AuthoringDefinitions) -> Result<R>,
    ) -> Result<(u64, R)> {
        let owner = Arc::get_mut(&mut self.owner)
            .ok_or(Error::Conflict("registry still has owners or readers"))?;
        owner.reclaim_inactive()?;
        let stage = owner.stage(
            expected,
            |current: &DefinitionSnapshot, _| {
                let mut next = current.clone();
                let result = change(&mut next.authoring)?;
                Ok((next, result))
            },
            super::validate_snapshot,
        )?;
        owner.withdraw(stage)
    }

    fn withdraw_authored(
        &mut self,
        expected: Option<u64>,
        change: impl FnOnce(&mut AuthoringDefinitions) -> Result<()>,
    ) -> Result<u64> {
        Ok(self.change_authored_exclusive(expected, change)?.0)
    }

    pub fn remove_action<A: Action>(
        &mut self,
        key: &ActionHandle<A>,
        expected: Option<u64>,
    ) -> Result<u64> {
        self.withdraw_authored(expected, |defs| {
            let index = defs
                .actions
                .iter()
                .position(|(d, _)| Arc::ptr_eq(&d.name, &key.0))
                .ok_or(Error::Unavailable("Action not registered"))?;
            defs.actions[index].1.require_idle()?;
            Arc::make_mut(&mut defs.actions).remove(index);
            Ok(())
        })
    }
    pub fn remove_resource<T>(
        &mut self,
        key: &ResourceHandle<T>,
        expected: Option<u64>,
    ) -> Result<u64> {
        self.withdraw_authored(expected, |defs| defs.resources.remove(&key.0))
    }

    pub fn remove_compactor<C: Compactor>(
        &mut self,
        key: &CompactorHandle<C>,
        expected: Option<u64>,
    ) -> Result<u64> {
        self.withdraw_authored(expected, |defs| defs.compactors.remove(&key.0))
    }

    /// An account or selection retaining the adapter prevents withdrawal.
    pub fn remove_provider<P: Provider + 'static>(
        &mut self,
        key: &ProviderHandle<P>,
        expected: Option<u64>,
    ) -> Result<u64> {
        self.withdraw_authored(expected, |defs| defs.providers.remove(&key.0))
    }
}

#[cfg(feature = "native-ui")]
mod surface {
    use super::*;
    use aw_ui_extension::{
        settings::{OrdinarySetting, SettingDefinition, SettingKey, SettingsRegistry},
        AsyncStatus, Context, Line, Manifest, Slot, UiExtension, UiKey,
    };

    /// Presentation-only pair selected by the host; no separate command name,
    /// dispatcher or invocation authority. Both registrations are exact.
    pub struct UiAction<A> {
        ui: UiKey,
        action: ActionHandle<A>,
    }

    /// Typed projection pin. The original UI key also fences Action bindings
    /// and withdrawal; the renderer does not live in the handle.
    pub struct StatusKey<T> {
        key: UiKey,
        name: DefinitionName,
        marker: PhantomData<fn() -> T>,
    }
    impl<T> StatusKey<T> {
        pub fn key(&self) -> &UiKey {
            &self.key
        }
        pub fn name(&self) -> &DefinitionName {
            &self.name
        }
    }

    /// A version pin for an ordinary setting registered by the trusted native
    /// publisher. The actual typed configuration key and resolver stay in UI.
    #[derive(Clone)]
    pub struct PinnedSetting<T> {
        key: SettingKey<T>,
        version: ComponentVersion,
    }
    impl<T> PinnedSetting<T> {
        pub fn key(&self) -> &SettingKey<T> {
            &self.key
        }
        pub fn version(&self) -> &ComponentVersion {
            &self.version
        }
    }

    impl ExtensionRegistration<'_> {
        /// `manifest` is original host-prepared declaration data. Staging never
        /// calls `manifest`, `project` or `event` on the native implementation.
        pub fn ui(
            &mut self,
            manifest: Manifest,
            extension: impl UiExtension + 'static,
        ) -> Result<UiKey> {
            let result = if manifest.id == self.extension {
                Arc::make_mut(&mut self.snapshot.authoring.surface)
                    .add_native(manifest, extension)
                    .map_err(|_| Error::Denied("invalid native UI definition"))
            } else {
                Err(Error::Denied("UI manifest belongs to another extension"))
            };
            self.contribution(result)
        }
        pub fn status<T: AsyncStatus>(
            &mut self,
            id: &str,
            version: ComponentVersion,
            slot: Slot,
            renderer: T,
        ) -> Result<StatusKey<T>> {
            let result = registry::validate_local_id(id).and_then(|()| {
                Arc::make_mut(&mut self.snapshot.authoring.surface)
                    .add_status(self.extension, slot, renderer)
                    .map(|key| StatusKey {
                        key,
                        name: DefinitionName {
                            extension: self.extension.into(),
                            id: id.into(),
                            version,
                        },
                        marker: PhantomData,
                    })
                    .map_err(|_| Error::Denied("invalid UI status registration"))
            });
            self.contribution(result)
        }
        pub fn setting<T: OrdinarySetting>(
            &mut self,
            version: ComponentVersion,
            definition: SettingDefinition,
        ) -> Result<PinnedSetting<T>> {
            let result = if definition.extension == self.extension {
                Arc::make_mut(&mut self.snapshot.authoring.surface)
                    .add_setting(definition)
                    .map(|key| PinnedSetting { key, version })
                    .map_err(|_| Error::Denied("invalid native ordinary setting"))
            } else {
                Err(Error::Denied("setting belongs to another extension"))
            };
            self.contribution(result)
        }
    }
    impl ExtensionRegistrySnapshot {
        /// Original inert definitions, not access to the host's saved config.
        pub fn settings(&self) -> &SettingsRegistry {
            self.version.value.authoring.surface.settings()
        }
        pub fn project_ui(&self, key: &UiKey, slot: Slot, released: &Context) -> Result<Vec<Line>> {
            self.version
                .value
                .authoring
                .surface
                .project_one(key, slot, released)
                .map_err(|_| Error::Denied("native UI projection unavailable"))
        }
        pub fn bind_ui_action<A: Action>(
            &self,
            ui: &UiKey,
            action: &ActionHandle<A>,
        ) -> Result<UiAction<A>> {
            if !self.version.value.authoring.surface.contains(ui) {
                return Err(Error::Unavailable("UI not in snapshot"));
            }
            self.action(action)?;
            Ok(UiAction {
                ui: ui.clone(),
                action: action.clone(),
            })
        }
        /// Revalidate both ends. The invoker must still authorize the caller and
        /// supply the original owner's context; binding does not perform a call.
        pub fn bound_action<A: Action>(&self, binding: &UiAction<A>) -> Result<Arc<A>> {
            if !self.version.value.authoring.surface.contains(&binding.ui) {
                return Err(Error::Unavailable("UI not in snapshot"));
            }
            self.action(&binding.action)
        }
    }
    impl ExtensionRegistry {
        /// Authorize disclosure first. No registry snapshot spans renderer I/O.
        pub async fn project_status<T: AsyncStatus>(
            &self,
            key: &StatusKey<T>,
            slot: Slot,
            released: T::Input,
        ) -> Result<Line> {
            let project = self
                .owner
                .current()?
                .value
                .authoring
                .surface
                .project_status::<T>(key.key(), slot, released)
                .map_err(|_| Error::Denied("UI status not selected"))?;
            project
                .await
                .map_err(|_| Error::Unavailable("UI status unavailable"))
        }
        pub fn remove_ui(&mut self, key: &UiKey, expected: Option<u64>) -> Result<u64> {
            self.withdraw_authored(expected, |defs| {
                Arc::make_mut(&mut defs.surface)
                    .remove_ui(key)
                    .map_err(|_| Error::Denied("UI not registered"))
            })
        }
        pub fn remove_setting<T>(
            &mut self,
            key: &SettingKey<T>,
            expected: Option<u64>,
        ) -> Result<u64> {
            self.withdraw_authored(expected, |defs| {
                Arc::make_mut(&mut defs.surface)
                    .remove_setting(key)
                    .map_err(|_| Error::Denied("setting not independently registered"))
            })
        }
    }
}
/// The existing surface contracts, not a parallel SDK.
#[cfg(feature = "native-ui")]
pub use aw_ui_extension as ui;
#[cfg(feature = "native-ui")]
pub use surface::{PinnedSetting, StatusKey, UiAction};
