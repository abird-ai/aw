//! Atomic native definition composition over the original typed leaf owners.
//!
//! Registration publishes definitions, never grants or runtime activation.
//! SourceDriver, SandboxDriver and VaultProvider share publication with Events,
//! Views, Hooks, Context, LoopStrategy and State. Maintenance stays with each leaf.

pub mod authoring;
pub mod evaluation;

pub use crate::registry::{validate_extension_id, validate_local_id};

use crate::{
    context_registry::{self, ContextProgramSnapshot},
    event_handler::{self, EventHandlerSnapshot},
    event_type::{self, EventTypeSnapshot},
    hook_registry::{self, HookSnapshot},
    loop_strategy_registry::{self, LoopStrategySnapshot},
    publication,
    registry::{self, StagedRegistry},
    sandbox_driver::{self, SandboxDriverSnapshot},
    source_driver::{self, SourceDriverSnapshot},
    state_registry::{self, StateDefinitionSnapshot},
    vault_provider::{self, VaultProviderSnapshot},
    view::{self, AsyncView, ViewSnapshot},
    ContextProgram, ContextProgramDescriptor, ContextProgramKey, ContextProgramRegistry, DriverKey,
    DriverRegistration, Error, EventHandlerDescriptor, EventHandlerKey, EventHandlerRegistry,
    EventKey, EventPayload, EventTypeDescriptor, EventTypeRegistry, Hook, HookDescriptor, HookKey,
    HookRegistry, LoopStrategy, LoopStrategyDescriptor, LoopStrategyKey, LoopStrategyRegistry,
    NativeStateKey, Result, SandboxDriverHandle, SandboxDriverRegistry, SchemaRegistration,
    SourceDriverHandle, SourceDriverRegistry, SourceDriverSchemas, StateContract, StateDescriptor,
    StateKey, StateRegistry, VaultProjection, VaultProviderHandle, VaultProviderRegistry, View,
    ViewHandle, ViewRegistry,
};
use futures_util::FutureExt;
use serde::{de::DeserializeOwned, Serialize};
use std::sync::{Arc, Weak};

#[derive(Clone, Default)]
pub(crate) struct DefinitionSnapshot {
    authoring: authoring::AuthoringDefinitions,
    evaluators: evaluation::EvaluatorDefinitions,
    pub(crate) event_types: EventTypeSnapshot,
    pub(crate) event_handlers: EventHandlerSnapshot,
    pub(crate) views: ViewSnapshot,
    pub(crate) hooks: HookSnapshot,
    pub(crate) contexts: ContextProgramSnapshot,
    pub(crate) strategies: LoopStrategySnapshot,
    pub(crate) states: StateDefinitionSnapshot,
    pub(crate) source_drivers: SourceDriverSnapshot,
    pub(crate) sandbox_drivers: SandboxDriverSnapshot,
    pub(crate) vault_providers: VaultProviderSnapshot,
}

fn validate_snapshot(snapshot: &DefinitionSnapshot) -> Result<()> {
    event_type::validate_snapshot(&snapshot.event_types)?;
    event_handler::validate_snapshot(&snapshot.event_handlers)?;
    view::validate_snapshot(&snapshot.views)?;
    hook_registry::validate_snapshot(&snapshot.hooks)?;
    context_registry::validate_snapshot(&snapshot.contexts)?;
    loop_strategy_registry::validate_snapshot(&snapshot.strategies)?;
    state_registry::validate_snapshot(&snapshot.states)?;
    snapshot.source_drivers.validate()?;
    snapshot.sandbox_drivers.validate()?;
    snapshot.vault_providers.validate()
}

/// A compiled-in unit of definitions, not an Agent callback. The host selects
/// the namespace and implementation revision. Returned handles are inert.
/// `register` receives staging access only; publication cannot undo side effects
/// performed by trusted native author code outside the registry.
pub trait Extension: Send + Sync + 'static {
    const ID: &'static str;
    const REVISION: &'static str;
    type Handles;

    fn register(&self, stage: &mut ExtensionRegistration<'_>) -> Result<Self::Handles>;
}

/// One publication root for existing typed native definition registries.
///
/// Root generations fence complete publication. Each leaf retains its own
/// revision, and unrelated publication does not invalidate exact typed handles.
/// Registration is additive. A host update can also retire exact registrations
/// once other root facades and owned snapshots release custody.
#[derive(Clone)]
pub struct ExtensionRegistry {
    owner: Arc<StagedRegistry<DefinitionSnapshot>>,
    identity: Arc<()>,
}

impl Default for ExtensionRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl ExtensionRegistry {
    pub fn new() -> Self {
        Self {
            owner: Arc::new(StagedRegistry::new(DefinitionSnapshot::default())),
            identity: Arc::new(()),
        }
    }

    pub fn revision(&self) -> Result<u64> {
        Ok(self.owner.current()?.generation)
    }

    pub fn event_types(&self) -> EventTypeRegistry {
        EventTypeRegistry::from_owner(self.owner.clone())
    }

    pub fn event_handlers(&self) -> EventHandlerRegistry {
        EventHandlerRegistry::from_owner(self.owner.clone())
    }

    pub fn views(&self) -> ViewRegistry {
        ViewRegistry::from_owner(self.owner.clone(), self.identity.clone())
    }

    /// Resolve one included name only within the host's exact disclosure
    /// selection. Do not hold the full snapshot over a potentially slow read.
    pub async fn read_included_view<V: AsyncView>(
        &self,
        selected: &[ViewHandle<V>],
        name: &str,
        resource: &V::Resource,
        query: V::Query,
    ) -> std::result::Result<V::Output, view::ViewFailure> {
        use view::ViewFailure;
        let key = view::selected(selected, name, |key| &key.descriptor().name)?;
        let view = self
            .snapshot()
            .and_then(|s| s.view(key))
            .map_err(|_| ViewFailure::Unavailable)?;
        // Guard both construction and polling of the author's future.
        std::panic::AssertUnwindSafe(async { view.read_async(resource, query).await })
            .catch_unwind()
            .await
            .unwrap_or(Err(ViewFailure::ExecutionFailed))
    }

    /// Quiescent withdrawal by root generation, retaining the shared registry.
    pub fn remove_view<V: AsyncView>(
        &mut self,
        handle: &ViewHandle<V>,
        expected: Option<u64>,
    ) -> Result<u64> {
        view::withdraw(&mut self.owner, &self.identity, handle, expected, None)
            .map(|(root, _)| root)
    }

    pub fn hooks(&self) -> HookRegistry {
        HookRegistry::from_owner(self.owner.clone())
    }

    pub fn contexts(&self) -> ContextProgramRegistry {
        ContextProgramRegistry::from_owner(self.owner.clone())
    }

    pub fn strategies(&self) -> LoopStrategyRegistry {
        LoopStrategyRegistry::from_owner(self.owner.clone())
    }

    pub fn states(&self) -> StateRegistry {
        StateRegistry::from_owner(self.owner.clone())
    }

    pub fn source_drivers(&self) -> SourceDriverRegistry {
        SourceDriverRegistry::from_owner(self.owner.clone())
    }

    pub fn sandbox_drivers(&self) -> SandboxDriverRegistry {
        SandboxDriverRegistry::from_owner(self.owner.clone())
    }

    pub fn vault_providers(&self) -> VaultProviderRegistry {
        VaultProviderRegistry::from_owner(self.owner.clone())
    }

    /// Publish an explicitly selected native unit through the same root CAS.
    /// The unit revision identifies author code, not a root generation or a
    /// replacement for the individual component pins.
    pub fn install<E: Extension>(
        &self,
        id: &str,
        revision: &str,
        expected_generation: Option<u64>,
        unit: &E,
    ) -> Result<E::Handles> {
        if id != E::ID || revision != E::REVISION {
            return Err(Error::Denied("native Extension selection mismatch"));
        }
        registry::validate_implementation_revision(revision)?;
        self.register(id, expected_generation, |stage| unit.register(stage))
    }

    /// Stage one namespace's contributions, validate all leaves, then publish once.
    ///
    /// Any rejected contribution aborts the whole transaction, even when the
    /// callback catches its error. Empty registrations are rejected. Results
    /// become usable only after publication; retained tentative handles from an
    /// aborted stage cannot alias a later registration with the same name.
    pub fn register<R>(
        &self,
        extension: &str,
        expected_revision: Option<u64>,
        register: impl FnOnce(&mut ExtensionRegistration<'_>) -> Result<R>,
    ) -> Result<R> {
        self.register_checked(extension, expected_revision, register, || Ok(()))
    }

    /// As `register`, with a trusted host check after validation and the
    /// exact-base comparison, before the swap. `check` runs under the registry
    /// writer lock: it must not block, reenter or execute author code.
    pub fn register_checked<R>(
        &self,
        extension: &str,
        expected_revision: Option<u64>,
        register: impl FnOnce(&mut ExtensionRegistration<'_>) -> Result<R>,
        check: impl FnOnce() -> Result<()>,
    ) -> Result<R> {
        let stage = stage_extension(
            &self.owner,
            &self.identity,
            extension,
            expected_revision,
            |edit| register(edit.registration()),
        )?;
        self.owner
            .publish_checked(stage, check)
            .map(|(_, result)| result)
    }

    /// Publish one host-selected removal or reload at an exact root generation.
    /// Release facades, snapshots and native custody first. An error, even a
    /// caught staging error, publishes nothing. No implicit activation, data
    /// cleanup, driver maintenance or revocation of an admitted execution.
    pub fn update<R>(
        &mut self,
        extension: &str,
        expected: u64,
        change: impl FnOnce(&mut ExtensionUpdate<'_>) -> Result<R>,
    ) -> Result<(u64, R)> {
        self.update_checked(extension, expected, change, || Ok(()))
    }

    /// As `update`, with the same pre-publication check as `register_checked`.
    pub fn update_checked<R>(
        &mut self,
        extension: &str,
        expected: u64,
        change: impl FnOnce(&mut ExtensionUpdate<'_>) -> Result<R>,
        check: impl FnOnce() -> Result<()>,
    ) -> Result<(u64, R)> {
        self.change_exclusive(extension, Some(expected), change, check)
    }

    fn change_exclusive<R>(
        &mut self,
        extension: &str,
        expected: Option<u64>,
        change: impl FnOnce(&mut ExtensionUpdate<'_>) -> Result<R>,
        check: impl FnOnce() -> Result<()>,
    ) -> Result<(u64, R)> {
        let owner = StagedRegistry::exclusive(&mut self.owner)?;
        let stage = stage_extension(owner, &self.identity, extension, expected, change)?;
        owner.withdraw_checked(stage, check)
    }

    /// Inspect pins before preparing a replacement, excluding stale catalog
    /// copies just as `update` does. Drop the snapshot before publication.
    /// This is not a reservation; the update repeats the custody checks.
    pub fn maintenance_snapshot(&mut self) -> Result<ExtensionRegistrySnapshot> {
        StagedRegistry::exclusive(&mut self.owner)?;
        self.snapshot()
    }

    /// Own one coherent version for all typed lookups in a composition.
    /// This pins definitions only; current execution/disclosure owners still
    /// authorize their use. The snapshot remains usable after registry owners
    /// drop; it does not report current availability or native runtime readiness.
    pub fn snapshot(&self) -> Result<ExtensionRegistrySnapshot> {
        Ok(ExtensionRegistrySnapshot {
            version: self.owner.current()?,
            identity: self.identity.clone(),
            _owner: Arc::downgrade(&self.owner),
        })
    }
}

fn stage_extension<R>(
    owner: &StagedRegistry<DefinitionSnapshot>,
    identity: &Arc<()>,
    extension: &str,
    expected: Option<u64>,
    change: impl FnOnce(&mut ExtensionUpdate<'_>) -> Result<R>,
) -> Result<registry::RegistryStage<DefinitionSnapshot, R>> {
    registry::validate_extension_id(extension)?;
    owner.stage(
        expected,
        |current, _| {
            let mut next = current.clone();
            let mut edit = ExtensionUpdate {
                base: current,
                registration: ExtensionRegistration {
                    extension,
                    snapshot: &mut next,
                    identity,
                    changed: false,
                    failed: false,
                },
            };
            let result = change(&mut edit)?;
            if edit.registration.failed {
                return Err(Error::Conflict(
                    "extension registration contains a rejected contribution",
                ));
            }
            if !edit.registration.changed {
                return Err(Error::Config(
                    "extension registration requires a contribution".into(),
                ));
            }
            Ok((next, result))
        },
        validate_snapshot,
    )
}

/// Host maintenance for one namespace. Additive author callbacks receive
/// only the narrower registration interface, never withdrawal access.
pub struct ExtensionUpdate<'a> {
    base: &'a DefinitionSnapshot,
    registration: ExtensionRegistration<'a>,
}

impl<'a> ExtensionUpdate<'a> {
    pub fn registration(&mut self) -> &mut ExtensionRegistration<'a> {
        &mut self.registration
    }

    fn edit<R>(
        &mut self,
        extension: &str,
        change: impl FnOnce(&mut DefinitionSnapshot) -> Result<R>,
    ) -> Result<R> {
        let stage = &mut self.registration;
        let result = if stage.extension == extension {
            change(stage.snapshot)
        } else {
            Err(Error::Denied("definition belongs to another extension"))
        };
        stage.contribution(result)
    }

    pub fn remove_event_type<T: EventPayload>(&mut self, key: &EventKey<T>) -> Result<()> {
        self.edit(key.extension(), |s| {
            event_type::remove_in(&mut s.event_types, key)
        })
    }

    pub fn remove_event_handler<H: Send + Sync + 'static>(
        &mut self,
        key: &EventHandlerKey<H>,
    ) -> Result<()> {
        self.edit(key.extension(), |s| {
            event_handler::remove_in(&mut s.event_handlers, key)
        })
    }

    /// Live replacement must drain the executor, unlike withdrawal after loss.
    /// Neither operation suspends delivery or advances the Store cursor.
    pub fn remove_idle_event_handler<H: Send + Sync + 'static>(
        &mut self,
        key: &EventHandlerKey<H>,
    ) -> Result<()> {
        self.edit(key.extension(), |s| {
            event_handler::require_idle_in(&s.event_handlers, key)?;
            event_handler::remove_in(&mut s.event_handlers, key)
        })
    }

    pub fn remove_view<V: AsyncView>(&mut self, key: &ViewHandle<V>) -> Result<()> {
        let identity = self.registration.identity;
        self.edit(key.extension(), |s| {
            view::remove_in(&mut s.views, identity, key)
        })
    }

    pub fn remove_hook<H: Hook + 'static>(&mut self, key: &HookKey<H>) -> Result<()> {
        self.edit(key.extension(), |s| {
            hook_registry::remove_in(&mut s.hooks, key)
        })
    }

    pub fn remove_context<P: ContextProgram + 'static>(
        &mut self,
        key: &ContextProgramKey<P>,
    ) -> Result<()> {
        self.edit(key.extension(), |s| {
            context_registry::remove_in(&mut s.contexts, key)
        })
    }

    pub fn remove_loop_strategy(&mut self, key: &LoopStrategyKey) -> Result<()> {
        self.edit(key.extension(), |s| {
            loop_strategy_registry::remove_in(&mut s.strategies, key)
        })
    }

    /// Withdraw an idle provider definition, never its grants or entries.
    pub fn remove_vault_provider<T: Send + Sync + 'static>(
        &mut self,
        handle: &VaultProviderHandle<T>,
    ) -> Result<()> {
        let crate::DriverNamespace::Extension(owner) = &handle.descriptor().provider.namespace
        else {
            return self.registration.contribution(Err(Error::Denied(
                "built-in VaultProvider does not belong to an extension",
            )));
        };
        self.edit(owner, |s| {
            vault_provider::remove_in(&mut s.vault_providers, handle).map(drop)
        })
    }

    /// Withdraw the native definition only, not the owner's State values.
    pub fn remove_state<T: Send + Sync + 'static>(
        &mut self,
        key: &NativeStateKey<T>,
    ) -> Result<()> {
        self.edit(key.extension(), |s| {
            state_registry::remove_in(&mut s.states, key)
        })
    }

    /// Withdraw the declaration without retiring any durable values.
    pub fn remove_durable_state<T: Send + Sync + 'static>(
        &mut self,
        key: &StateKey<T>,
    ) -> Result<()> {
        self.remove_state(&key.0)
    }
}

/// Namespace-scoped staging access. No contribution is published by these methods.
pub struct ExtensionRegistration<'a> {
    extension: &'a str,
    snapshot: &'a mut DefinitionSnapshot,
    identity: &'a Arc<()>,
    changed: bool,
    failed: bool,
}

impl DriverRegistration<&str> {
    fn in_extension(self, extension: &str) -> Result<DriverRegistration<DriverKey>> {
        Ok(DriverRegistration {
            key: DriverKey::extension(extension, self.key)?,
            component_version: self.component_version,
        })
    }
}

impl ExtensionRegistration<'_> {
    fn contribution<T>(&mut self, result: Result<T>) -> Result<T> {
        self.changed |= result.is_ok();
        self.failed |= result.is_err();
        result
    }

    pub fn event_type<T: EventPayload>(
        &mut self,
        id: &str,
        version: impl Into<SchemaRegistration>,
    ) -> Result<EventKey<T>> {
        let result = event_type::register_in(
            &mut self.snapshot.event_types,
            self.extension,
            id,
            version.into(),
        );
        self.contribution(result)
    }

    pub fn event_handler<H: Send + Sync + 'static>(
        &mut self,
        id: &str,
        pattern: &str,
        version: impl Into<SchemaRegistration>,
        handler: H,
    ) -> Result<EventHandlerKey<H>> {
        let result = event_handler::register_in(
            &mut self.snapshot.event_handlers,
            self.extension,
            id,
            pattern,
            version.into(),
            handler,
        );
        self.contribution(result)
    }

    /// Pin the executable interface independently of the host's durable delivery schema.
    pub fn pinned_event_handler<H: Send + Sync + 'static>(
        &mut self,
        id: &str,
        pattern: &str,
        delivery_schema: std::num::NonZeroU32,
        component: crate::ComponentVersion,
        handler: H,
    ) -> Result<EventHandlerKey<H>> {
        let result = event_handler::register_with_schema_in(
            &mut self.snapshot.event_handlers,
            self.extension,
            id,
            pattern,
            delivery_schema.get(),
            Some(component),
            handler,
        );
        self.contribution(result)
    }

    pub fn view<V: AsyncView>(
        &mut self,
        id: &str,
        version: impl Into<SchemaRegistration>,
        view: V,
    ) -> Result<ViewHandle<V>> {
        let result = view::register_native_in(
            &mut self.snapshot.views,
            self.extension,
            id,
            version.into(),
            view,
            self.identity,
        );
        self.contribution(result)
    }

    pub fn wire_view<V: View>(
        &mut self,
        id: &str,
        version: impl Into<SchemaRegistration>,
        view: V,
    ) -> Result<ViewHandle<V>>
    where
        V::Query: DeserializeOwned,
        V::Output: Serialize,
    {
        let result = view::register_wire_in(
            &mut self.snapshot.views,
            self.extension,
            id,
            version.into(),
            view,
            self.identity,
        );
        self.contribution(result)
    }

    pub fn source_driver<'a, T: source_driver::SourceDriverCompatibility>(
        &mut self,
        id: impl Into<DriverRegistration<&'a str>>,
        schemas: SourceDriverSchemas,
        implementation: T,
    ) -> Result<SourceDriverHandle<T>> {
        let result = id.into().in_extension(self.extension).and_then(|driver| {
            source_driver::register_in(
                &mut self.snapshot.source_drivers,
                driver,
                schemas,
                implementation,
            )
        });
        self.contribution(result)
    }

    pub fn sandbox_driver<'a, T: Send + Sync + 'static>(
        &mut self,
        id: impl Into<DriverRegistration<&'a str>>,
        implementation: T,
    ) -> Result<SandboxDriverHandle<T>> {
        let result = id.into().in_extension(self.extension).and_then(|driver| {
            sandbox_driver::register_in(&mut self.snapshot.sandbox_drivers, driver, implementation)
        });
        self.contribution(result)
    }

    pub fn vault_provider<'a, T: Send + Sync + 'static>(
        &mut self,
        id: impl Into<DriverRegistration<&'a str>>,
        projections: Vec<VaultProjection>,
        implementation: T,
    ) -> Result<VaultProviderHandle<T>> {
        let result = id.into().in_extension(self.extension).and_then(|provider| {
            vault_provider::register_in(
                &mut self.snapshot.vault_providers,
                provider,
                projections,
                implementation,
            )
        });
        self.contribution(result)
    }

    /// Declare Store-owned, per-Agent State. Keep the schema and semantic
    /// contract stable across compatible implementation revisions.
    pub fn durable_state<T: Serialize + DeserializeOwned + Send + Sync + 'static>(
        &mut self,
        id: &str,
        implementation_revision: &str,
        schema_version: u32,
        semantic_contract: &str,
    ) -> Result<StateKey<T>> {
        let result = state_registry::register_durable_in(
            &mut self.snapshot.states,
            self.extension,
            id,
            implementation_revision,
            schema_version,
            semantic_contract,
        );
        self.contribution(result)
    }

    /// Retain one exact original state-owner handle without accessing its values.
    pub fn state<T: Send + Sync + 'static>(
        &mut self,
        id: &str,
        implementation_revision: &str,
        contract_version: u32,
        contract: StateContract,
        owner: Arc<T>,
    ) -> Result<NativeStateKey<T>> {
        let result = state_registry::register_in(
            &mut self.snapshot.states,
            self.extension,
            id,
            implementation_revision,
            contract_version,
            contract,
            owner,
        );
        self.contribution(result)
    }

    pub fn context<P: ContextProgram + 'static>(
        &mut self,
        id: &str,
        implementation_revision: &str,
        contract_version: u32,
        program: P,
    ) -> Result<ContextProgramKey<P>> {
        let result = context_registry::register_in(
            &mut self.snapshot.contexts,
            self.extension,
            id,
            implementation_revision,
            contract_version,
            program,
        );
        self.contribution(result)
    }

    pub fn loop_strategy(
        &mut self,
        id: &str,
        implementation_revision: &str,
        contract_version: u32,
        strategy: LoopStrategy,
    ) -> Result<LoopStrategyKey> {
        let result = loop_strategy_registry::register_in(
            &mut self.snapshot.strategies,
            self.extension,
            id,
            implementation_revision,
            contract_version,
            strategy,
        );
        self.contribution(result)
    }

    pub fn hook<H: Hook + 'static>(
        &mut self,
        id: &str,
        implementation_revision: &str,
        schema_version: u32,
        hook: H,
    ) -> Result<HookKey<H>> {
        let result = hook_registry::register_in(
            &mut self.snapshot.hooks,
            self.extension,
            id,
            implementation_revision,
            schema_version,
            hook,
        );
        self.contribution(result)
    }
}

/// An owned, coherent definition version with exact typed native lookups.
/// Existing snapshots retain their definitions across later root publication.
/// Unlike a live leaf reader, an owned snapshot also retains exact definitions
/// after the publisher drops. This custody grants no execution or disclosure
/// authority; their original owners must still authorize each use.
#[derive(Clone)]
pub struct ExtensionRegistrySnapshot {
    version: Arc<publication::Version<DefinitionSnapshot>>,
    identity: Arc<()>,
    // A snapshot can resolve withdrawn definitions later, so it fences withdrawal.
    _owner: Weak<StagedRegistry<DefinitionSnapshot>>,
}

impl ExtensionRegistrySnapshot {
    /// Surrender lookup rights before exclusive maintenance, but defer final
    /// native destructors until the host has released its other owner locks.
    pub fn into_retirement_guard(self) -> impl Send + Sync + 'static {
        self.version
    }

    pub fn revision(&self) -> u64 {
        self.version.generation
    }

    pub fn event_type<T: EventPayload>(&self, key: &EventKey<T>) -> Result<EventTypeDescriptor> {
        event_type::revalidate_snapshot(&self.version.value.event_types, key).cloned()
    }

    pub fn event_handler<H: Send + Sync + 'static>(
        &self,
        key: &EventHandlerKey<H>,
    ) -> Result<Arc<H>> {
        event_handler::get_in(&self.version.value.event_handlers, key)
    }

    pub fn event_handler_descriptor<H: Send + Sync + 'static>(
        &self,
        key: &EventHandlerKey<H>,
    ) -> Result<EventHandlerDescriptor> {
        event_handler::descriptor_in(&self.version.value.event_handlers, key)
    }

    pub fn view<V: AsyncView>(&self, handle: &ViewHandle<V>) -> Result<Arc<V>> {
        view::get_in(&self.version.value.views, &self.identity, handle)
    }

    /// Preflight exact native pins without acquiring an executor. No reservation:
    /// the exclusive update must repeat the check before publication.
    pub fn require_idle_event_handler<H: Send + Sync + 'static>(
        &self,
        key: &EventHandlerKey<H>,
    ) -> Result<()> {
        event_handler::require_idle_in(&self.version.value.event_handlers, key)
    }

    pub fn require_idle_view<V: AsyncView>(&self, handle: &ViewHandle<V>) -> Result<()> {
        view::require_idle_in(&self.version.value.views, &self.identity, handle)
    }

    pub fn require_idle_hook<H: Hook + 'static>(&self, key: &HookKey<H>) -> Result<()> {
        hook_registry::require_idle_in(&self.version.value.hooks, key)
    }

    /// Resolve a wire facet in this definition snapshot. The caller supplies
    /// an already-authorized resource; the snapshot grants no read authority.
    pub fn read_wire_view<R: Send + Sync + 'static>(
        &self,
        name: &str,
        resource: &R,
        query: serde_json::Value,
        max_bytes: usize,
    ) -> crate::ViewOutcome {
        view::read_wire_in(&self.version.value.views, name, resource, query, max_bytes)
    }

    pub fn source_driver<T: Send + Sync + 'static>(
        &self,
        handle: &SourceDriverHandle<T>,
    ) -> Result<Arc<T>> {
        source_driver::get_in(&self.version.value.source_drivers, handle)
    }

    pub fn sandbox_driver<T: Send + Sync + 'static>(
        &self,
        handle: &SandboxDriverHandle<T>,
    ) -> Result<Arc<T>> {
        sandbox_driver::get_in(&self.version.value.sandbox_drivers, handle)
    }

    pub fn vault_provider<T: Send + Sync + 'static>(
        &self,
        handle: &VaultProviderHandle<T>,
    ) -> Result<Arc<T>> {
        vault_provider::get_in(&self.version.value.vault_providers, handle)
    }

    /// Resolve the original native State owner; this is not a value snapshot.
    pub fn state<T: Send + Sync + 'static>(&self, key: &NativeStateKey<T>) -> Result<Arc<T>> {
        state_registry::get_in(&self.version.value.states, key)
    }

    pub fn state_descriptor<T: Send + Sync + 'static>(
        &self,
        key: &NativeStateKey<T>,
    ) -> Result<StateDescriptor> {
        state_registry::descriptor_in(&self.version.value.states, key)
    }

    /// Check the exact Store-owned registration in this root generation.
    pub fn durable_state_descriptor<T: Send + Sync + 'static>(
        &self,
        key: &StateKey<T>,
    ) -> Result<StateDescriptor> {
        self.state_descriptor(&key.0)
    }

    pub fn context<P: ContextProgram + 'static>(
        &self,
        key: &ContextProgramKey<P>,
    ) -> Result<Arc<P>> {
        context_registry::get_in(&self.version.value.contexts, key)
    }

    pub fn context_descriptor<P: ContextProgram + 'static>(
        &self,
        key: &ContextProgramKey<P>,
    ) -> Result<ContextProgramDescriptor> {
        context_registry::descriptor_in(&self.version.value.contexts, key)
    }

    pub fn loop_strategy(&self, key: &LoopStrategyKey) -> Result<Arc<LoopStrategy>> {
        loop_strategy_registry::get_in(&self.version.value.strategies, key)
    }

    pub fn loop_strategy_descriptor(
        &self,
        key: &LoopStrategyKey,
    ) -> Result<LoopStrategyDescriptor> {
        loop_strategy_registry::descriptor_in(&self.version.value.strategies, key)
    }

    pub fn hook<H: Hook + 'static>(&self, key: &HookKey<H>) -> Result<Arc<H>> {
        hook_registry::get_in(&self.version.value.hooks, key)
    }

    pub fn hook_descriptor<H: Hook + 'static>(&self, key: &HookKey<H>) -> Result<HookDescriptor> {
        hook_registry::descriptor_in(&self.version.value.hooks, key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Score(u64);
    impl View for Score {
        type Resource = u64;
        type Query = u64;
        type Output = u64;

        fn read(&self, resource: &u64, query: u64) -> std::result::Result<u64, crate::ViewFailure> {
            Ok(resource + query + self.0)
        }
    }

    #[derive(Debug)]
    struct Handler(u64);

    fn drivers(
        registration: &mut ExtensionRegistration<'_>,
    ) -> Result<(SandboxDriverHandle<Handler>, VaultProviderHandle<Handler>)> {
        Ok((
            registration.sandbox_driver("native", Handler(7))?,
            registration.vault_provider("native", vec![VaultProjection::Broker], Handler(9))?,
        ))
    }

    #[test]
    fn composition_publishes_typed_definitions_once_and_preserves_exact_custody() {
        let root = ExtensionRegistry::new();
        let sandbox = root.sandbox_drivers().reader().unwrap();
        let vault = root.vault_providers().reader().unwrap();
        let (event, handler, view, (driver, provider)) = root
            .register("fixture", Some(0), |registration| {
                Ok((
                    registration.event_type::<u64>("accepted", 1)?,
                    registration.event_handler("handler", "#fixture_accepted", 1, Handler(3))?,
                    registration.view("score", 1, Score(5))?,
                    drivers(registration)?,
                ))
            })
            .unwrap();
        let snapshot = root.snapshot().unwrap();
        assert_eq!(snapshot.revision(), 1);
        let key = DriverKey::extension("fixture", "native").unwrap();
        assert_eq!(driver.descriptor().driver, key);
        assert_eq!(provider.descriptor().provider, key);
        assert!(Arc::ptr_eq(
            &snapshot.sandbox_driver(&driver).unwrap(),
            &sandbox.get(&driver).unwrap()
        ));
        assert!(Arc::ptr_eq(
            &snapshot.vault_provider(&provider).unwrap(),
            &vault.get(&provider).unwrap()
        ));
        assert_eq!(
            snapshot.event_type(&event).unwrap().event,
            "#fixture_accepted"
        );
        assert_eq!(snapshot.event_handler(&handler).unwrap().0, 3);
        assert_eq!(snapshot.view(&view).unwrap().read(&7, 2).unwrap(), 14);
        assert_eq!(root.event_types().revision().unwrap(), 1);
        assert_eq!(root.event_handlers().revision().unwrap(), 1);
        assert_eq!(root.views().revision().unwrap(), 1);

        let later = root
            .views()
            .register("other", "score", 1, Score(9), Some(1))
            .unwrap();
        assert_eq!(root.revision().unwrap(), 2);
        assert_eq!(root.views().revision().unwrap(), 2);
        assert_eq!(root.event_types().revision().unwrap(), 1);
        assert_eq!(root.event_handlers().revision().unwrap(), 1);
        assert!(snapshot.view(&later).is_err());
        assert_eq!(snapshot.view(&view).unwrap().read(&7, 2).unwrap(), 14);
        root.event_types().revalidate(&event).unwrap();
        root.event_handlers()
            .reader()
            .unwrap()
            .get(&handler)
            .unwrap();

        // Swallowing a rejected contribution cannot publish the preceding
        // contributions. Its tentative handle cannot alias a later retry.
        let mut abandoned = None;
        assert!(root
            .register("retry", Some(2), |registration| {
                abandoned = Some((
                    registration.event_type::<u64>("accepted", 1)?,
                    registration.event_handler("handler", "#retry_accepted", 1, Handler(4))?,
                    registration.view("score", 1, Score(6))?,
                    drivers(registration)?,
                ));
                let _ = registration.vault_provider("invalid", vec![], ());
                Ok(())
            })
            .is_err());
        assert_eq!(root.revision().unwrap(), 2);
        assert_eq!(root.event_types().revision().unwrap(), 1);
        assert_eq!(root.event_handlers().revision().unwrap(), 1);
        assert_eq!(root.views().revision().unwrap(), 2);
        assert_eq!(sandbox.revision().unwrap(), 1);
        assert_eq!(vault.revision().unwrap(), 1);
        let (accepted_event, accepted_handler, accepted_view, (driver_retry, provider_retry)) =
            root.register("retry", Some(2), |registration| {
                Ok((
                    registration.event_type::<u64>("accepted", 1)?,
                    registration.event_handler("handler", "#retry_accepted", 1, Handler(4))?,
                    registration.view("score", 1, Score(6))?,
                    drivers(registration)?,
                ))
            })
            .unwrap();
        let (abandoned_event, abandoned_handler, abandoned_view, (bad_driver, bad_provider)) =
            abandoned.unwrap();
        assert_eq!(driver_retry.descriptor(), bad_driver.descriptor());
        assert_eq!(provider_retry.descriptor(), bad_provider.descriptor());
        assert!(root
            .snapshot()
            .unwrap()
            .sandbox_driver(&bad_driver)
            .is_err());
        assert!(vault.get(&bad_provider).is_err());
        assert!(snapshot.vault_provider(&provider_retry).is_err());
        assert_eq!(
            abandoned_event.registration_revision(),
            accepted_event.registration_revision()
        );
        assert_eq!(
            abandoned_handler.descriptor(),
            accepted_handler.descriptor()
        );
        assert_eq!(abandoned_view.descriptor(), accepted_view.descriptor());
        assert_ne!(abandoned_event, accepted_event);
        assert!(root
            .snapshot()
            .unwrap()
            .event_type(&abandoned_event)
            .is_err());
        assert!(root
            .snapshot()
            .unwrap()
            .event_handler(&abandoned_handler)
            .is_err());
        assert!(root.snapshot().unwrap().view(&abandoned_view).is_err());
        root.snapshot()
            .unwrap()
            .event_type(&accepted_event)
            .unwrap();
        assert_eq!(
            root.snapshot()
                .unwrap()
                .event_handler(&accepted_handler)
                .unwrap()
                .0,
            4
        );
        assert_eq!(
            root.snapshot()
                .unwrap()
                .view(&accepted_view)
                .unwrap()
                .read(&7, 2)
                .unwrap(),
            15
        );

        let mut called = false;
        assert!(root
            .register("stale", Some(2), |_| {
                called = true;
                Ok(())
            })
            .is_err());
        assert!(!called);

        // An independent leaf mutation while the successor is being built
        // wins its own publication; final root CAS refuses the stale successor.
        let concurrent = root.clone();
        let before = root.revision().unwrap();
        assert!(matches!(
            root.register_checked(
                "racing",
                Some(before),
                |registration| {
                    registration.event_type::<u64>("candidate", 1)?;
                    concurrent.event_handlers().register(
                        "other",
                        "handler",
                        "#fixture_accepted",
                        1,
                        Handler(8),
                    )?;
                    Ok(())
                },
                || panic!("a stale stage cannot run its commit check"),
            ),
            Err(Error::Conflict(_))
        ));
        assert_eq!(root.revision().unwrap(), before + 1);
        assert_eq!(root.event_types().revision().unwrap(), 2);

        let foreign = ExtensionRegistry::new();
        let (foreign_event, foreign_handler, foreign_view) = foreign
            .register("fixture", Some(0), |registration| {
                Ok((
                    registration.event_type::<u64>("accepted", 1)?,
                    registration.event_handler("handler", "#fixture_accepted", 1, Handler(3))?,
                    registration.view("score", 1, Score(5))?,
                ))
            })
            .unwrap();
        assert!(snapshot.event_type(&foreign_event).is_err());
        assert!(snapshot.event_handler(&foreign_handler).is_err());
        assert!(snapshot.view(&foreign_view).is_err());
        let retained = foreign.snapshot().unwrap();
        drop(foreign);
        assert_eq!(
            retained.view(&foreign_view).unwrap().read(&7, 2).unwrap(),
            14
        );

        let mut views = root.views();
        drop(vault);
        drop(concurrent);
        drop(root);
        assert!(
            views.remove(&view, None).is_err(),
            "coherent snapshots retain the original View retirement fence"
        );
        drop(snapshot);
        views.remove(&view, None).unwrap();
    }

    #[test]
    fn driver_facades_keep_leaf_cas_and_quiescent_vault_withdrawal() {
        let mut root = ExtensionRegistry::new();
        let id = DriverKey::builtin("fixture").unwrap();
        let driver = root
            .sandbox_drivers()
            .register_if(id.clone(), (), Some(0))
            .unwrap();
        let provider = root
            .vault_providers()
            .register_if(id, vec![VaultProjection::Broker], (), Some(0))
            .unwrap();
        // An Extension named "builtin" cannot withdraw a built-in, even
        // alongside a staged registration with the same local name.
        assert!(root
            .update("builtin", 2, |edit| {
                edit.registration()
                    .vault_provider("fixture", vec![VaultProjection::Broker], ())?;
                let _ = edit.remove_vault_provider(&provider);
                Ok(())
            })
            .is_err());
        let mut vault = root.vault_providers();
        let snapshot = root.snapshot().unwrap();
        assert_eq!(snapshot.revision(), 2);
        snapshot.sandbox_driver(&driver).unwrap();
        snapshot.vault_provider(&provider).unwrap();
        drop(root);
        assert!(vault.remove(&provider, Some(1)).is_err());
        drop(snapshot);
        assert!(vault.remove(&provider, Some(2)).is_err()); // root, not leaf, revision
        assert_eq!(vault.remove(&provider, Some(1)).unwrap(), 2);
    }
}
