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

impl PreflightDecision {
    /// Guard only the native callback, never the effect or its settlement.
    pub(crate) fn check(
        invoke: impl FnOnce() -> Self,
        veto: &'static str,
        failed: &'static str,
    ) -> Result<()> {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(invoke)) {
            Ok(Self::Continue) => Ok(()),
            Ok(Self::Veto) => Err(Error::Denied(veto)),
            Err(_) => Err(Error::Protocol(failed)),
        }
    }
}

use super::{ExtensionRegistration, ExtensionRegistry, ExtensionRegistrySnapshot, ExtensionUpdate};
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

/// Inert display choice. Keep the original choice, not its text or list index,
/// when a host releases a snapshot while waiting for selection.
#[derive(Clone)]
pub struct ActionCompletion(Arc<str>);

impl ActionCompletion {
    pub fn label(&self) -> &str {
        &self.0
    }
}

#[derive(Clone)]
pub struct ActionDescriptor {
    pub name: Arc<DefinitionName>,
    pub title: String,
    pub description: String,
    completions: Arc<[ActionCompletion]>,
}

impl ActionDescriptor {
    /// Case-sensitive prefix in publisher order. No host input leaves this lookup.
    pub fn completions<'a>(
        &'a self,
        prefix: &'a str,
    ) -> impl Iterator<Item = &'a ActionCompletion> {
        self.completions
            .iter()
            .filter(move |item| item.label().starts_with(prefix))
    }
}

/// Borrowed from one exact registration. Neither the descriptor nor a retained
/// display choice holds the Action implementation or its typed inputs.
pub struct ActionHelp<'a, I> {
    descriptor: &'a ActionDescriptor,
    inputs: &'a [I],
}

impl<'a, I> ActionHelp<'a, I> {
    pub fn descriptor(&self) -> &'a ActionDescriptor {
        self.descriptor
    }

    /// Only a choice from this registration can select an input. The caller
    /// still authorizes invocation separately and supplies a fresh context.
    pub fn input(&self, choice: &ActionCompletion) -> Result<&'a I> {
        self.descriptor
            .completions
            .iter()
            .position(|item| Arc::ptr_eq(&item.0, &choice.0))
            .and_then(|i| self.inputs.get(i))
            .ok_or(Error::Unavailable("completion not in Action registration"))
    }
}

#[derive(Clone)]
struct ActionEntry {
    descriptor: ActionDescriptor,
    implementation: NativeDefinition,
    // Immutable Vec<A::Input> in descriptor order. No Clone or codec bound.
    inputs: Option<Arc<dyn std::any::Any + Send + Sync>>,
}

fn action_text(s: &str, limit: usize) -> bool {
    s.len() <= limit
        && !s.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

// Small bounded definition lists. COW across unrelated publications; native
// erasure and idle checks stay in the original NativeDefinition primitive.
#[derive(Default, Clone)]
pub(super) struct AuthoringDefinitions {
    tools: Arc<crate::ToolRegistry>,
    retired_tools: Arc<tool_catalog::RetiredTools>,
    actions: Arc<Vec<ActionEntry>>,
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
        self.action_with_completions(id, version, title, description, action, [])
    }

    /// Stage up to 32 inert presets. Labels are public metadata; supply only
    /// bounded non-secret inputs, never grants, live state or caller context.
    pub fn action_with_completions<'a, A: Action>(
        &mut self,
        id: &str,
        version: ComponentVersion,
        title: &str,
        description: &str,
        action: Arc<A>,
        completions: impl IntoIterator<Item = (&'a str, A::Input)>,
    ) -> Result<ActionHandle<A>> {
        let result = (|| {
            if !action_text(title, 128) || title.trim().is_empty() || !action_text(description, 512)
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
                actions.iter().map(|entry| entry.descriptor.name.as_ref()),
            )?;
            let mut labels = Vec::<ActionCompletion>::new();
            let mut inputs = Vec::new();
            for (label, input) in completions {
                if labels.len() == 32 {
                    return Err(Error::Limit("too many Action completions"));
                }
                if !action_text(label, 128)
                    || label.is_empty()
                    || label.trim() != label
                    || labels.iter().any(|item| item.label() == label)
                {
                    return Err(Error::Config(
                        "invalid or duplicate Action completion".into(),
                    ));
                }
                labels.push(ActionCompletion(label.into()));
                inputs.push(input);
            }
            Arc::make_mut(actions).push(ActionEntry {
                descriptor: ActionDescriptor {
                    name: name.clone(),
                    title: title.into(),
                    description: description.into(),
                    completions: labels.into(),
                },
                implementation: NativeDefinition::from_arc(action),
                inputs: if inputs.is_empty() {
                    None
                } else {
                    Some(Arc::new(inputs))
                },
            });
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
        self.version
            .value
            .authoring
            .actions
            .iter()
            .map(|entry| &entry.descriptor)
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

    /// Pin the exact registered projector. The live menu separately grants
    /// access to the Session prefix and its projection on every use.
    pub fn compaction_method<C: Compactor>(
        &self,
        key: &CompactorHandle<C>,
        policy: CompactionPolicy,
    ) -> Result<crate::compaction::live::Method> {
        let compactor: Arc<C> = self.version.value.authoring.compactors.get(&key.0)?;
        Ok(crate::compaction::live::Method::Project { policy, compactor })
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

    fn action_entry<A: Action>(&self, key: &ActionHandle<A>) -> Result<&ActionEntry> {
        self.version
            .value
            .authoring
            .actions
            .iter()
            .find(|entry| Arc::ptr_eq(&entry.descriptor.name, &key.0))
            .ok_or(Error::Unavailable("Action not in snapshot"))
    }

    /// Exact metadata and presets without acquiring or invoking the implementation.
    pub fn action_help<A: Action>(
        &self,
        key: &ActionHandle<A>,
    ) -> Result<ActionHelp<'_, A::Input>> {
        let entry = self.action_entry(key)?;
        let inputs = match &entry.inputs {
            None => &[][..],
            Some(values) => values
                .downcast_ref::<Vec<A::Input>>()
                .ok_or(Error::Denied("Action completion type changed"))?
                .as_slice(),
        };
        Ok(ActionHelp {
            descriptor: &entry.descriptor,
            inputs,
        })
    }

    pub fn action<A: Action>(&self, key: &ActionHandle<A>) -> Result<Arc<A>> {
        self.action_entry(key)?.implementation.get()
    }

    /// Preflight only. Removal rechecks pins under the registry writer.
    pub fn require_idle_action<A: Action>(&self, key: &ActionHandle<A>) -> Result<()> {
        self.action_entry(key)?.implementation.require_idle()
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

    fn withdraw_authored(
        &mut self,
        extension: &str,
        expected: Option<u64>,
        change: impl FnOnce(&mut ExtensionUpdate<'_>) -> Result<()>,
    ) -> Result<u64> {
        Ok(self
            .change_exclusive(extension, expected, change, || Ok(()))?
            .0)
    }

    pub fn remove_action<A: Action>(
        &mut self,
        key: &ActionHandle<A>,
        expected: Option<u64>,
    ) -> Result<u64> {
        self.withdraw_authored(&key.name().extension, expected, |edit| {
            edit.remove_action(key)
        })
    }
    pub fn remove_resource<T>(
        &mut self,
        key: &ResourceHandle<T>,
        expected: Option<u64>,
    ) -> Result<u64> {
        self.withdraw_authored(&key.name().extension, expected, |edit| {
            edit.remove_resource(key)
        })
    }

    pub fn remove_compactor<C: Compactor>(
        &mut self,
        key: &CompactorHandle<C>,
        expected: Option<u64>,
    ) -> Result<u64> {
        self.withdraw_authored(&key.name().extension, expected, |edit| {
            edit.remove_compactor(key)
        })
    }

    /// An account or selection retaining the adapter prevents withdrawal.
    pub fn remove_provider<P: Provider + 'static>(
        &mut self,
        key: &ProviderHandle<P>,
        expected: Option<u64>,
    ) -> Result<u64> {
        self.withdraw_authored(&key.name().extension, expected, |edit| {
            edit.remove_provider(key)
        })
    }
}

impl ExtensionUpdate<'_> {
    pub fn remove_action<A: Action>(&mut self, key: &ActionHandle<A>) -> Result<()> {
        self.edit(&key.name().extension, |s| {
            let actions = &mut s.authoring.actions;
            let index = actions
                .iter()
                .position(|entry| Arc::ptr_eq(&entry.descriptor.name, &key.0))
                .ok_or(Error::Unavailable("Action not registered"))?;
            actions[index].implementation.require_idle()?;
            Arc::make_mut(actions).remove(index);
            Ok(())
        })
    }

    pub fn remove_resource<T>(&mut self, key: &ResourceHandle<T>) -> Result<()> {
        self.edit(&key.name().extension, |s| {
            s.authoring.resources.remove(&key.0)
        })
    }

    pub fn remove_compactor<C: Compactor>(&mut self, key: &CompactorHandle<C>) -> Result<()> {
        self.edit(&key.name().extension, |s| {
            s.authoring.compactors.remove(&key.0)
        })
    }

    pub fn remove_provider<P: Provider + 'static>(
        &mut self,
        key: &ProviderHandle<P>,
    ) -> Result<()> {
        self.edit(&key.name().extension, |s| {
            s.authoring.providers.remove(&key.0)
        })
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
        /// The one host-selected slot fixed by `add_status`.
        pub fn slot(&self) -> Slot {
            self.key.manifest().slots[0]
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
        /// Exact registration check without rendering or binding an Action.
        pub fn require_ui(&self, key: &UiKey) -> Result<()> {
            self.version
                .value
                .authoring
                .surface
                .contains(key)
                .then_some(())
                .ok_or(Error::Unavailable("UI not in snapshot"))
        }
        pub fn bind_ui_action<A: Action>(
            &self,
            ui: &UiKey,
            action: &ActionHandle<A>,
        ) -> Result<UiAction<A>> {
            self.require_ui(ui)?;
            self.action(action)?;
            Ok(UiAction {
                ui: ui.clone(),
                action: action.clone(),
            })
        }
        /// Inspect only this binding, without rendering or dispatching either end.
        pub fn bound_action_help<A: Action>(
            &self,
            binding: &UiAction<A>,
        ) -> Result<ActionHelp<'_, A::Input>> {
            self.require_ui(&binding.ui)?;
            self.action_help(&binding.action)
        }
        /// Revalidate both ends. The invoker must still authorize the caller and
        /// supply the original owner's context; binding does not perform a call.
        pub fn bound_action<A: Action>(&self, binding: &UiAction<A>) -> Result<Arc<A>> {
            self.require_ui(&binding.ui)?;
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
            self.withdraw_authored(&key.manifest().id, expected, |edit| edit.remove_ui(key))
        }
        pub fn remove_setting<T>(
            &mut self,
            key: &SettingKey<T>,
            expected: Option<u64>,
        ) -> Result<u64> {
            self.withdraw_authored(&key.definition().extension, expected, |edit| {
                edit.remove_setting(key)
            })
        }
    }

    impl ExtensionUpdate<'_> {
        pub fn remove_ui(&mut self, key: &UiKey) -> Result<()> {
            self.edit(&key.manifest().id, |s| {
                Arc::make_mut(&mut s.authoring.surface)
                    .remove_ui(key)
                    .map_err(|_| Error::Denied("UI not registered"))
            })
        }

        pub fn remove_setting<T>(&mut self, key: &SettingKey<T>) -> Result<()> {
            self.edit(&key.definition().extension, |s| {
                Arc::make_mut(&mut s.authoring.surface)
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
