//! Effect-free harness normalization and exact resolution against a frozen installation.
//!
//! The trusted host attests that its descriptors describe the concrete handles
//! it supplies. Resolution neither proves that attestation nor grants authority.
//! Invocation still uses each handle's original owner and current authorization.
//! No registration, Store mutation, process startup or model call occurs here.

mod authoring;
pub mod evaluation;
pub mod inference;
#[cfg(feature = "pipeline-strategy")]
pub mod strategy;

use crate::ResolvedDefinition;
use aw_agent_core::{harness::NativeToolset, tool::ToolBindingAuthority};
use aw_agent_core::{
    ComponentVersion, ContextProgram, ContextProgramKey, DriverKey, DriverNamespace, Error,
    EventHandlerKey, EventKey, EventPayload, Extension, ExtensionRegistrySnapshot, HookKey,
    LoopStrategy, LoopStrategyKey, NativeStateKey, NativeStateOwner, ProviderSelection, Result,
    SandboxDriverHandle, SourceDriverHandle, StateContract, ToolSelection, VaultProviderHandle,
    View, ViewHandle,
};
pub use aw_control::{
    normalize_component_bindings, ComponentBinding, ComponentRef, HarnessDefinition,
    NormalizedHarness,
};
use aw_control::{normalize_installed_bindings, ComponentRole};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Default)]
struct NativeSelections {
    hooks: BTreeMap<ComponentRef, Arc<dyn Extension>>,
    contexts: BTreeMap<ComponentRef, Arc<dyn ContextProgram>>,
    strategies: BTreeMap<ComponentRef, Arc<LoopStrategy>>,
    toolsets: BTreeMap<ComponentRef, Arc<ToolSelection>>,
    routes: BTreeMap<ComponentRef, ProviderSelection>,
    scoped_states: BTreeMap<ComponentRef, StateOwner>,
}

type ErasedState = Arc<dyn std::any::Any + Send + Sync>;

struct StateOwner {
    handle: ErasedState,
    contract: Arc<StateContract>,
}

type NativeHandle = Arc<dyn Send + Sync>;

struct FixedBundle<T> {
    components: T,
    _handles: Vec<NativeHandle>,
}

enum Bundle<T> {
    Attested(T),
    Snapshot {
        components: T,
        _snapshot: ExtensionRegistrySnapshot,
    },
    Resolved(Arc<FixedBundle<T>>),
}

struct Frozen<T> {
    bindings: Vec<ComponentBinding>,
    bundle: Bundle<T>,
    selections: NativeSelections,
}

/// An immutable descriptor set and its trusted concrete native handle bundle.
///
/// `T` can be a tuple or an application-owned struct of existing typed handles.
/// It needs no serialization, type erasure or cloning implementation. The host
/// must verify descriptors against those original owners before construction;
/// matching portable metadata alone cannot authenticate an implementation.
pub struct FrozenComponents<T> {
    inner: Arc<Frozen<T>>,
}

impl<T> Clone for FrozenComponents<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T> FrozenComponents<T> {
    /// Validate and freeze one complete installed dependency graph.
    ///
    /// Registration identity, schema and dependency declarations are exact.
    /// The set may include components unused by a particular harness. Schema-2
    /// managed hooks require checked snapshot resolution; metadata and arbitrary
    /// fields of `T` cannot substitute for those handles.
    pub fn new(bindings: Vec<ComponentBinding>, components: T) -> Result<Self> {
        let bindings = normalize_component_bindings(bindings).map_err(invalid_definition)?;
        Ok(Self {
            inner: Arc::new(Frozen {
                bindings,
                bundle: Bundle::Attested(components),
                selections: NativeSelections::default(),
            }),
        })
    }

    /// Resolve a native bundle against one owned coherent definition snapshot.
    ///
    /// The inventory may contain multiple exact revisions of a component. A
    /// candidate still declares at most one, and preparation never selects a latest.
    /// The graph is validated before the trusted host callback runs. Every
    /// declared Event, EventHandler, Evaluator, View, Hook, Context, Strategy, State and native driver must resolve
    /// through its exact typed key with matching role, namespace, local ID and
    /// contract version.
    /// Errors abort construction even when the callback catches them. Other
    /// roles retain the trusted host attestation contract of [`Self::new`].
    /// Toolsets and Routes additionally require exact selections from the original
    /// ToolRegistry and ProviderAccounts; reference mappings remain host attestation.
    ///
    /// Registered revisions must match the native entry. Schema-only Events,
    /// EventHandlers and Views cannot satisfy a pin. State also requires an exact
    /// owner contract; its value schema is independent of the interface version.
    /// Dependency declarations remain host assertions. Registration does not
    /// authenticate code; publication generations are not implementation revisions.
    /// Checked lookups do not inspect arbitrary fields of the returned `T`.
    /// The callback constructs `T` without serde or Clone bounds and should only
    /// perform effect-free resolution. The library invokes no component, grants
    /// no authority, and does not install or replace an Agent's native components.
    /// The resulting bundle retains this snapshot throughout preparation custody.
    pub fn from_snapshot(
        bindings: Vec<ComponentBinding>,
        snapshot: ExtensionRegistrySnapshot,
        resolve: impl FnOnce(&mut SnapshotResolver<'_>) -> Result<T>,
    ) -> Result<Self> {
        let bindings = normalize_installed_bindings(bindings).map_err(invalid_definition)?;
        let (components, selections) = Self::resolve(&bindings, &snapshot, resolve, None)?;
        Ok(Self {
            inner: Arc::new(Frozen {
                bindings,
                bundle: Bundle::Snapshot {
                    components,
                    _snapshot: snapshot,
                },
                selections,
            }),
        })
    }

    /// Resolve against one coherent snapshot, retaining exact handles rather than the root.
    ///
    /// `T` owns fixed host dependencies. Keep replaceable selections out of `T`
    /// unless the base needs them. Installed Hooks, selected roots and captured
    /// executions retain their own handles. Referenced dependencies and distinct
    /// logical roots of the same role stay fixed. Same-name revision alternatives
    /// alone do not keep an unused selection alive. A declared but
    /// unselected Hook conservatively pins the entire bundle.
    /// Unlike [`Self::from_snapshot`], this does not keep the registry snapshot alive.
    pub fn from_resolved(
        bindings: Vec<ComponentBinding>,
        snapshot: &ExtensionRegistrySnapshot,
        resolve: impl FnOnce(&mut SnapshotResolver<'_>) -> Result<T>,
    ) -> Result<Self> {
        let bindings = normalize_installed_bindings(bindings).map_err(invalid_definition)?;
        let mut handles = Vec::new();
        let (components, selections) =
            Self::resolve(&bindings, snapshot, resolve, Some(&mut handles))?;
        Ok(Self {
            inner: Arc::new(Frozen {
                bindings,
                bundle: Bundle::Resolved(Arc::new(FixedBundle {
                    components,
                    _handles: handles,
                })),
                selections,
            }),
        })
    }

    fn resolve(
        bindings: &[ComponentBinding],
        snapshot: &ExtensionRegistrySnapshot,
        resolve: impl FnOnce(&mut SnapshotResolver<'_>) -> Result<T>,
        fixed: Option<&mut Vec<NativeHandle>>,
    ) -> Result<(T, NativeSelections)> {
        let mut resolver = SnapshotResolver {
            bindings,
            snapshot,
            fixed,
            resolved: bindings
                .iter()
                .map(|binding| {
                    !matches!(
                        binding.component.role,
                        ComponentRole::Event
                            | ComponentRole::Action
                            | ComponentRole::Resource
                            | ComponentRole::Setting
                            | ComponentRole::EventHandler
                            | ComponentRole::Evaluator
                            | ComponentRole::View
                            | ComponentRole::Hook
                            | ComponentRole::Context
                            | ComponentRole::Strategy
                            | ComponentRole::Toolset
                            | ComponentRole::Route
                            | ComponentRole::State
                            | ComponentRole::SourceDriver
                            | ComponentRole::SandboxDriver
                            | ComponentRole::VaultProvider
                    )
                })
                .collect(),
            selections: NativeSelections::default(),
            failed: false,
        };
        let components = resolve(&mut resolver)?;
        let selections = resolver.finish()?;
        Ok((components, selections))
    }

    pub fn bindings(&self) -> &[ComponentBinding] {
        &self.inner.bindings
    }

    /// Normalize and resolve without effects or fallback to another revision.
    ///
    /// A valid definition with missing exact dependencies returns an unavailable
    /// summary. A matching reference with a different dependency declaration is
    /// invalid; a caller cannot reduce the installed implementation's closure.
    pub fn prepare(&self, definition: HarnessDefinition) -> Result<HarnessResolution<T>> {
        let definition = definition.normalize().map_err(invalid_definition)?;
        let digest = definition.digest().map_err(invalid_definition)?;
        let metadata = Arc::new(ResolvedDefinition { definition, digest });

        let mut missing = Vec::new();
        for required in &metadata.definition.as_definition().components {
            match self
                .inner
                .bindings
                .binary_search_by(|installed| installed.component.cmp(&required.component))
            {
                Ok(index) => {
                    if self.inner.bindings[index].dependencies != required.dependencies {
                        return Err(Error::Config(
                            "component dependency manifest differs from frozen installation".into(),
                        ));
                    }
                }
                Err(_) => missing.push(required.component.clone()),
            }
        }

        let ordered_hooks = metadata
            .definition
            .as_definition()
            .hooks
            .as_ref()
            .map(|order| {
                order
                    .iter()
                    .filter_map(
                        |reference| match self.inner.selections.hooks.get(reference) {
                            Some(hook) => Some(hook.clone()),
                            None => {
                                missing.push(reference.clone());
                                None
                            }
                        },
                    )
                    .collect()
            });
        let checked = !matches!(self.inner.bundle, Bundle::Attested(_));
        if !checked {
            // Evaluator readiness requires the exact native registration, not a
            // matching descriptor or an arbitrary field in the opaque bundle.
            missing.extend(
                metadata
                    .definition
                    .as_definition()
                    .components
                    .iter()
                    .map(|b| &b.component)
                    .filter(|r| r.role == ComponentRole::Evaluator)
                    .cloned(),
            );
        }
        let context_ref = &metadata.definition.as_definition().context;
        let context_program = self.inner.selections.contexts.get(context_ref).cloned();
        if checked && context_program.is_none() {
            missing.push(context_ref.clone());
        }
        let strategy_ref = &metadata.definition.as_definition().strategy;
        let loop_strategy = self.inner.selections.strategies.get(strategy_ref).cloned();
        if checked && loop_strategy.is_none() {
            missing.push(strategy_ref.clone());
        }
        let toolset_ref = &metadata.definition.as_definition().toolset;
        let toolset = self
            .inner
            .selections
            .toolsets
            .get(toolset_ref)
            .cloned()
            .map(NativeToolset::Selected);
        if checked && toolset.is_none() {
            missing.push(toolset_ref.clone());
        }
        let route_ref = &metadata.definition.as_definition().route;
        let route = self.inner.selections.routes.get(route_ref).cloned();
        if checked && route.is_none() {
            missing.push(route_ref.clone());
        }
        missing.sort_unstable();
        missing.dedup();

        let prepared = missing.is_empty().then(|| PreparedHarness {
            definition: metadata.clone(),
            installed: self.inner.clone(),
            independent_hooks: matches!(self.inner.bundle, Bundle::Resolved(_)) && {
                let graph = metadata.definition.as_definition();
                // Normalization already proved selection is a distinct subset of declarations.
                graph.hooks.as_deref().unwrap_or_default().len()
                    == graph
                        .components
                        .iter()
                        .filter(|b| b.component.role == ComponentRole::Hook)
                        .count()
            },
            ordered_hooks,
            context_program,
            loop_strategy,
            toolset,
            route,
        });
        Ok(HarnessResolution {
            summary: HarnessResolutionSummary {
                definition: metadata,
                missing,
            },
            prepared,
        })
    }
}

/// A checked installation retains each selected handle in its original Agent slot.
/// Distinct logical roots may coexist in a candidate; revisions of one root cannot.
fn needs_fixed_handle(bindings: &[ComponentBinding], index: usize) -> bool {
    let component = &bindings[index].component;
    let root = match component.role {
        ComponentRole::Context
        | ComponentRole::Strategy
        | ComponentRole::Toolset
        | ComponentRole::Route => true,
        ComponentRole::Hook => false,
        _ => return true,
    };
    bindings.iter().any(|binding| {
        binding.dependencies.contains(component)
            || (root
                && binding.component.role == component.role
                && !binding.component.same_component(component))
    })
}

fn invalid_definition(error: aw_control::ValidationError) -> Error {
    Error::Config(error.to_string())
}

/// Checked typed lookup during native snapshot resolution.
///
/// This transient facade owns no registry or execution authority. Each successful
/// lookup covers one declared component; repeated lookup of the same exact
/// component is allowed. Event, EventHandler and View contracts use the leaf schema
/// and require an implementation pin. State additionally checks the owner contract,
/// independently of the component contract version. Toolsets map declared refs
/// to cached selections from the original ToolRegistry; Routes retain original
/// ProviderAccounts selections. Neither introduces a second registry.
pub struct SnapshotResolver<'a> {
    bindings: &'a [ComponentBinding],
    snapshot: &'a ExtensionRegistrySnapshot,
    fixed: Option<&'a mut Vec<NativeHandle>>,
    resolved: Vec<bool>,
    selections: NativeSelections,
    failed: bool,
}

impl SnapshotResolver<'_> {
    fn declared(&self, reference: &ComponentRef, role: ComponentRole) -> Result<usize> {
        if reference.role != role {
            return Err(Error::Conflict(
                "component role differs from typed snapshot lookup",
            ));
        }
        self.bindings
            .binary_search_by(|binding| binding.component.cmp(reference))
            .map_err(|_| {
                Error::Denied("snapshot lookup requires an exact declared component reference")
            })
    }

    fn validate_contract(
        reference: &ComponentRef,
        owner: &str,
        id: &str,
        contract_version: u32,
        implementation_revision: &str,
    ) -> Result<()> {
        if reference.owner != owner
            || reference.id != id
            || reference.contract_version != contract_version
            || reference.revision != implementation_revision
        {
            return Err(Error::Conflict(
                "snapshot registration differs from declared component contract",
            ));
        }
        Ok(())
    }

    fn validate_version(
        reference: &ComponentRef,
        owner: &str,
        id: &str,
        version: Option<&ComponentVersion>,
    ) -> Result<()> {
        let version = version.ok_or(Error::Conflict(
            "native registration has no component version",
        ))?;
        Self::validate_contract(
            reference,
            owner,
            id,
            version.contract_version(),
            version.implementation_revision(),
        )
    }

    fn record<T>(
        &mut self,
        result: Result<(usize, T)>,
        retain: impl FnOnce(&T) -> NativeHandle,
    ) -> Result<T> {
        match result {
            Ok((index, value)) => {
                if let Some(fixed) = self.fixed.as_mut() {
                    if !self.resolved[index] && needs_fixed_handle(self.bindings, index) {
                        fixed.push(retain(&value));
                    }
                }
                self.resolved[index] = true;
                Ok(value)
            }
            Err(error) => {
                self.failed = true;
                Err(error)
            }
        }
    }

    fn finish(self) -> Result<NativeSelections> {
        if self.failed {
            return Err(Error::Conflict(
                "snapshot resolution contains a rejected component",
            ));
        }
        if self.resolved.iter().any(|resolved| !resolved) {
            return Err(Error::Conflict(
                "snapshot resolution omitted a declared registered component",
            ));
        }
        Ok(self.selections)
    }

    pub fn event_type<T: EventPayload>(
        &mut self,
        reference: &ComponentRef,
        key: &EventKey<T>,
    ) -> Result<EventKey<T>> {
        let result = (|| {
            let index = self.declared(reference, ComponentRole::Event)?;
            let descriptor = self.snapshot.event_type(key)?;
            Self::validate_version(
                reference,
                &descriptor.extension,
                &descriptor.id,
                key.component_version(),
            )?;
            Ok((index, key.clone()))
        })();
        self.record(result, |key| Arc::new(key.clone()))
    }

    /// Shorthand for Handlers whose interface version is also their delivery schema.
    pub fn event_handler<H: Send + Sync + 'static>(
        &mut self,
        reference: &ComponentRef,
        key: &EventHandlerKey<H>,
    ) -> Result<Arc<H>> {
        self.event_handler_with_schema(reference, key, reference.contract_version)
    }

    /// Resolve the exact callback pin and the independently expected delivery schema.
    /// This selects an implementation, not an active subscription or Event receipt.
    pub fn event_handler_with_schema<H: Send + Sync + 'static>(
        &mut self,
        reference: &ComponentRef,
        key: &EventHandlerKey<H>,
        delivery_schema: u32,
    ) -> Result<Arc<H>> {
        let result = (|| {
            let index = self.declared(reference, ComponentRole::EventHandler)?;
            let handler = self.snapshot.event_handler(key)?;
            if key.schema_version() != delivery_schema {
                return Err(Error::Conflict(
                    "EventHandler delivery schema differs from expected schema",
                ));
            }
            Self::validate_version(
                reference,
                key.extension(),
                key.id(),
                key.component_version(),
            )?;
            Ok((index, handler))
        })();
        self.record(result, |value| value.clone())
    }

    fn driver<T: Send + Sync + 'static>(
        &mut self,
        reference: &ComponentRef,
        role: ComponentRole,
        key: &DriverKey,
        version: Option<&ComponentVersion>,
        resolve: impl FnOnce(&ExtensionRegistrySnapshot) -> Result<Arc<T>>,
    ) -> Result<Arc<T>> {
        let result = (|| {
            let index = self.declared(reference, role)?;
            let owner = match &key.namespace {
                // ':' cannot occur in an extension namespace.
                DriverNamespace::Builtin => "aw:builtin",
                DriverNamespace::Extension(owner) => owner,
            };
            Self::validate_version(reference, owner, &key.local_id, version)?;
            Ok((index, resolve(self.snapshot)?))
        })();
        self.record(result, |driver| driver.clone())
    }

    /// Retain the exact Source implementation, not permission to use a bound source.
    pub fn source_driver<T: Send + Sync + 'static>(
        &mut self,
        reference: &ComponentRef,
        handle: &SourceDriverHandle<T>,
    ) -> Result<Arc<T>> {
        self.driver(
            reference,
            ComponentRole::SourceDriver,
            handle.driver(),
            handle.component_version(),
            |snapshot| snapshot.source_driver(handle),
        )
    }

    /// Retain the exact Sandbox implementation without realizing or launching anything.
    pub fn sandbox_driver<T: Send + Sync + 'static>(
        &mut self,
        reference: &ComponentRef,
        handle: &SandboxDriverHandle<T>,
    ) -> Result<Arc<T>> {
        self.driver(
            reference,
            ComponentRole::SandboxDriver,
            &handle.descriptor().driver,
            handle.component_version(),
            |snapshot| snapshot.sandbox_driver(handle),
        )
    }

    /// Retain the exact Vault implementation, never an entry, projection or credential.
    pub fn vault_provider<T: Send + Sync + 'static>(
        &mut self,
        reference: &ComponentRef,
        handle: &VaultProviderHandle<T>,
    ) -> Result<Arc<T>> {
        self.driver(
            reference,
            ComponentRole::VaultProvider,
            &handle.descriptor().provider,
            handle.component_version(),
            |snapshot| snapshot.vault_provider(handle),
        )
    }

    /// Resolve and retain the exact registered native hook without invoking it.
    /// Schema-2 preparation selects these checked handles in its declared order.
    pub fn hook<H: Extension + 'static>(
        &mut self,
        reference: &ComponentRef,
        key: &HookKey<H>,
    ) -> Result<Arc<H>> {
        let result = (|| {
            let index = self.declared(reference, ComponentRole::Hook)?;
            let hook = self.snapshot.hook(key)?;
            let descriptor = key.descriptor();
            Self::validate_contract(
                reference,
                &descriptor.extension,
                &descriptor.id,
                descriptor.schema_version,
                &descriptor.implementation_revision,
            )?;
            Ok((index, hook))
        })();
        let hook = self.record(result, |value| value.clone())?;
        self.selections
            .hooks
            .entry(reference.clone())
            .or_insert_with(|| hook.clone());
        Ok(hook)
    }

    /// Resolve and retain the exact registered Context program without invoking it.
    /// Preparation selects the checked handle named by the definition's Context root.
    pub fn context<P: ContextProgram + 'static>(
        &mut self,
        reference: &ComponentRef,
        key: &ContextProgramKey<P>,
    ) -> Result<Arc<P>> {
        let result = (|| {
            let index = self.declared(reference, ComponentRole::Context)?;
            let program = self.snapshot.context(key)?;
            let descriptor = key.descriptor();
            Self::validate_contract(
                reference,
                &descriptor.extension,
                &descriptor.id,
                descriptor.contract_version,
                &descriptor.implementation_revision,
            )?;
            Ok((index, program))
        })();
        let program = self.record(result, |value| value.clone())?;
        self.selections
            .contexts
            .entry(reference.clone())
            .or_insert_with(|| program.clone());
        Ok(program)
    }

    /// Resolve exact scheduling for the original Agent loop; invokes no work.
    pub fn loop_strategy(
        &mut self,
        reference: &ComponentRef,
        key: &LoopStrategyKey,
    ) -> Result<Arc<LoopStrategy>> {
        let result = (|| {
            let index = self.declared(reference, ComponentRole::Strategy)?;
            let strategy = self.snapshot.loop_strategy(key)?;
            let descriptor = key.descriptor();
            Self::validate_contract(
                reference,
                &descriptor.extension,
                &descriptor.id,
                descriptor.contract_version,
                &descriptor.implementation_revision,
            )?;
            Ok((index, strategy))
        })();
        let strategy = self.record(result, |value| value.clone())?;
        self.selections
            .strategies
            .entry(reference.clone())
            .or_insert_with(|| strategy.clone());
        Ok(strategy)
    }

    /// Bind a trusted Toolset reference to an exact original-registry selection.
    /// The Toolset identity is host-attested. Direct Tool dependencies must match
    /// versioned members of this selection; neither check invokes a Tool.
    pub fn toolset(
        &mut self,
        reference: &ComponentRef,
        selection: &Arc<ToolSelection>,
    ) -> Result<Arc<ToolSelection>> {
        let result = (|| {
            let index = self.declared(reference, ComponentRole::Toolset)?;
            selection.revalidate()?;
            for tool in self.bindings[index]
                .dependencies
                .iter()
                .filter(|r| r.role == ComponentRole::Tool)
            {
                let (source, version) = selection.pinned_tool(&tool.id).ok_or(Error::Conflict(
                    "Toolset dependency requires a selected, versioned Tool",
                ))?;
                Self::validate_contract(
                    tool,
                    &source.id,
                    &tool.id,
                    version.contract_version(),
                    version.implementation_revision(),
                )?;
            }
            if self
                .selections
                .toolsets
                .get(reference)
                .is_some_and(|previous| !Arc::ptr_eq(previous, selection))
            {
                return Err(Error::Conflict(
                    "Toolset reference resolved to different native selections",
                ));
            }
            Ok((index, selection.clone()))
        })();
        let selected = self.record(result, |value| value.clone())?;
        self.selections
            .toolsets
            .entry(reference.clone())
            .or_insert_with(|| selected.clone());
        Ok(selected)
    }

    /// Bind a trusted Route to its authorized account selection. Direct Provider
    /// dependencies pin the registered adapter, not the model behind an alias.
    /// Resolution invokes no provider and publishes no model permission.
    pub fn route(
        &mut self,
        reference: &ComponentRef,
        selection: &ProviderSelection,
    ) -> Result<ProviderSelection> {
        let result = (|| {
            let index = self.declared(reference, ComponentRole::Route)?;
            let adapter = selection.authorized_component()?;
            for provider in self.bindings[index]
                .dependencies
                .iter()
                .filter(|r| r.role == ComponentRole::Provider)
            {
                let adapter = adapter.as_ref().ok_or(Error::Conflict(
                    "Route dependency requires a versioned Provider registration",
                ))?;
                Self::validate_contract(
                    provider,
                    &adapter.owner,
                    &adapter.id,
                    adapter.version.contract_version(),
                    adapter.version.implementation_revision(),
                )?;
            }
            if self
                .selections
                .routes
                .get(reference)
                .is_some_and(|previous| {
                    !previous.same_account_registration(selection)
                        || previous.identity() != selection.identity()
                })
            {
                return Err(Error::Conflict(
                    "Route reference resolved to different native selections",
                ));
            }
            Ok((index, selection.clone()))
        })();
        let selected = self.record(result, |route| Arc::new(route.clone()))?;
        self.selections
            .routes
            .entry(reference.clone())
            .or_insert_with(|| selected.clone());
        Ok(selected)
    }

    /// Resolve the original application's typed State owner without reading or
    /// writing its value. Exact declaration equality does not prove allocation
    /// isolation, safe concurrent writers, current authority or migration safety.
    /// See [`PreparedHarness::bind_state_writer`] for writable owner types.
    pub fn state<T: Send + Sync + 'static>(
        &mut self,
        reference: &ComponentRef,
        key: &NativeStateKey<T>,
        expected_contract: &StateContract,
    ) -> Result<Arc<T>> {
        let result = (|| {
            let index = self.declared(reference, ComponentRole::State)?;
            let descriptor = self.snapshot.state_descriptor(key)?;
            Self::validate_contract(
                reference,
                &descriptor.extension,
                &descriptor.id,
                descriptor.contract_version,
                &descriptor.implementation_revision,
            )?;
            if &descriptor.contract != expected_contract {
                return Err(Error::Conflict(
                    "snapshot State owner contract differs from expected declaration",
                ));
            }
            Ok((index, (self.snapshot.state(key)?, descriptor.contract)))
        })();
        let (owner, contract) = self.record(result, |(value, _)| value.clone())?;
        if matches!(
            contract.scope,
            aw_agent_core::StateScope::Agent | aw_agent_core::StateScope::SharedService(_)
        ) {
            self.selections
                .scoped_states
                .entry(reference.clone())
                .or_insert_with(|| StateOwner {
                    handle: owner.clone(),
                    contract: Arc::new(contract),
                });
        }
        Ok(owner)
    }

    pub fn view<V: View>(
        &mut self,
        reference: &ComponentRef,
        handle: &ViewHandle<V>,
    ) -> Result<Arc<V>> {
        let result = (|| {
            let index = self.declared(reference, ComponentRole::View)?;
            let view = self.snapshot.view(handle)?;
            let descriptor = handle.descriptor();
            let (owner, id) = descriptor
                .name
                .rsplit_once('.')
                .ok_or(Error::Storage("invalid published View registration name"))?;
            Self::validate_version(reference, owner, id, handle.component_version())?;
            Ok((index, view))
        })();
        self.record(result, |value| value.clone())
    }
}

/// Metadata availability in this frozen installation, not execution permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HarnessReadiness {
    Ready,
    Unavailable,
}

/// The normalized candidate is retained even when native dependencies are absent.
///
/// This is a local resolution result, not a durable preparation receipt or
/// server-issued harness revision. Its digest is metadata, never authority.
#[derive(Clone, Debug)]
pub struct HarnessResolutionSummary {
    definition: Arc<ResolvedDefinition>,
    missing: Vec<ComponentRef>,
}

impl HarnessResolutionSummary {
    pub fn definition(&self) -> &HarnessDefinition {
        self.definition.definition.as_definition()
    }

    /// SHA-256 of the domain-separated canonical normalized definition.
    pub fn digest(&self) -> &str {
        &self.definition.digest
    }

    /// Exact references absent from the frozen installation, in canonical order.
    /// This includes schema-2 hooks and snapshot Context/Strategy/Toolset/Route roots without a checked
    /// native implementation.
    pub fn missing(&self) -> &[ComponentRef] {
        &self.missing
    }

    pub fn readiness(&self) -> HarnessReadiness {
        if self.missing.is_empty() {
            HarnessReadiness::Ready
        } else {
            HarnessReadiness::Unavailable
        }
    }
}

/// One normalized result and, when every exact dependency resolves, its custody.
pub struct HarnessResolution<T> {
    pub summary: HarnessResolutionSummary,
    pub prepared: Option<PreparedHarness<T>>,
}

/// Retains the exact original native bundle without serializing its handles.
///
/// Preparation does not bypass a handle's current authorization or lifecycle.
/// Removing/replacing underlying registrations remains subject to their owner;
/// this wrapper introduces no new retirement or activation authority.
pub struct PreparedHarness<T> {
    installed: Arc<Frozen<T>>,
    independent_hooks: bool,
    pub(crate) definition: Arc<ResolvedDefinition>,
    // None keeps legacy Hooks; an empty ordered segment explicitly selects none.
    pub(crate) ordered_hooks: Option<Arc<[Arc<dyn Extension>]>>,
    pub(crate) context_program: Option<Arc<dyn ContextProgram>>,
    pub(crate) loop_strategy: Option<Arc<LoopStrategy>>,
    pub(crate) toolset: Option<NativeToolset>,
    pub(crate) route: Option<ProviderSelection>,
}

impl<T> Clone for PreparedHarness<T> {
    fn clone(&self) -> Self {
        Self {
            definition: self.definition.clone(),
            installed: self.installed.clone(),
            independent_hooks: self.independent_hooks,
            ordered_hooks: self.ordered_hooks.clone(),
            context_program: self.context_program.clone(),
            loop_strategy: self.loop_strategy.clone(),
            toolset: self.toolset.clone(),
            route: self.route.clone(),
        }
    }
}

impl<T> PreparedHarness<T> {
    pub fn definition(&self) -> &HarnessDefinition {
        self.definition.definition.as_definition()
    }

    pub fn digest(&self) -> &str {
        &self.definition.digest
    }

    /// Resolve the dependency-free Toolset of a fixed host preparation to an
    /// exact subset of its receiver's registrations. Selection grants no tools.
    pub fn with_toolset(self, selection: Arc<ToolSelection>) -> Result<Self> {
        selection.revalidate()?;
        self.with_attested_toolset(NativeToolset::Selected(selection))
    }

    /// Resolve the dependency-free Toolset of a fixed host preparation to the
    /// receiver's original dynamic registry under its current policy.
    pub fn with_host_toolset(self, owner: &ToolBindingAuthority) -> Result<Self> {
        self.with_attested_toolset(NativeToolset::Host(owner.downgrade()))
    }

    fn with_attested_toolset(mut self, toolset: NativeToolset) -> Result<Self> {
        let graph = self.definition();
        if !matches!(self.installed.bundle, Bundle::Attested(_))
            || self.toolset.is_some()
            || !graph.components.iter().any(|binding| {
                binding.component == graph.toolset && binding.dependencies.is_empty()
            })
        {
            return Err(Error::Conflict(
                "Toolset requires an unresolved dependency-free fixed host slot",
            ));
        }
        self.toolset = Some(toolset);
        Ok(self)
    }

    /// Enroll one selected Write Tool against a direct, checked State dependency.
    /// Agent State requires the original `NativeAgentState<V>`; a named shared
    /// service requires a `Publisher<V>`. Enrollment never allocates a value.
    /// Re-enroll explicitly after a binding change.
    pub fn bind_state_writer<V: Send + Sync + 'static>(
        &self,
        agent: &aw_agent_core::Agent,
        actor: &aw_agent_core::PrincipalId,
        tool: &str,
        state: &ComponentRef,
    ) -> Result<aw_agent_core::NativeStateWriter<V>>
    where
        T: Send + Sync + 'static,
    {
        let definition = self.definition();
        let declared = definition
            .components
            .binary_search_by(|b| b.component.cmp(&definition.toolset))
            .is_ok_and(|i| {
                definition.components[i]
                    .dependencies
                    .binary_search(state)
                    .is_ok()
            });
        if !declared {
            return Err(Error::Denied(
                "selected Toolset has no direct dependency on this State",
            ));
        }
        let owner = self
            .installed
            .selections
            .scoped_states
            .get(state)
            .ok_or(Error::Denied(
                "State writer requires checked Agent or shared-service State",
            ))?;
        let owner = match owner.contract.scope {
            aw_agent_core::StateScope::Agent => {
                owner.handle.clone().downcast().map(NativeStateOwner::Agent)
            }
            aw_agent_core::StateScope::SharedService(_) => owner
                .handle
                .clone()
                .downcast()
                .map(NativeStateOwner::Shared),
            _ => return Err(Error::Denied("State scope has no Tool writer")),
        }
        .map_err(|_| {
            Error::Conflict("registered State owner differs from requested type or scope")
        })?;
        agent.bind_installed_state_writer(actor, tool, owner, self.digest(), &self.custody())
    }

    /// Installed selections retain their own handles; never split an opaque dependency.
    pub(crate) fn custody(&self) -> Arc<dyn Send + Sync>
    where
        T: Send + Sync + 'static,
    {
        if let Bundle::Resolved(fixed) = &self.installed.bundle {
            if self.independent_hooks {
                return fixed.clone();
            }
        }
        self.installed.clone()
    }

    /// The trusted host's original concrete handles, with their normal contracts.
    pub fn components(&self) -> &T {
        match &self.installed.bundle {
            Bundle::Attested(components) | Bundle::Snapshot { components, .. } => components,
            Bundle::Resolved(fixed) => &fixed.components,
        }
    }
}
