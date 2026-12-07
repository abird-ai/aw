//! Durable candidate metadata through the original Store and operation custody.
//! Metadata persistence and trusted native installation retain their original owners.

use super::{ScopedCall, Service};
use crate::ResolvedDefinition;
use aw_agent_core::{Error, Result};
use aw_control::{
    ComponentRef, ComponentRole, HarnessDefinition, HarnessDiff, HarnessPrepareReceipt,
    HarnessRevision,
};
use aw_store::{GuardianSelection, GuardianStateProof, SessionStore};
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct GuardianStateOwner {
    pub(crate) contract: Arc<aw_agent_core::StateContract>,
    pub(crate) publisher:
        Arc<aw_agent_core::publication::Publisher<Option<aw_store::GuardianStateRelease>>>,
}

/// Only selected Hooks run. No dependency ports except one direct State release.
fn guardian_dependency(def: &HarnessDefinition) -> Result<Option<(&ComponentRef, &ComponentRef)>> {
    let hooks = def.hooks.as_deref().ok_or(Error::Unavailable(
        "guardian requires an explicit Hook selection",
    ))?;
    let dependencies = |r: &ComponentRef| {
        def.components
            .binary_search_by(|b| b.component.cmp(r))
            .map(|i| def.components[i].dependencies.as_slice())
            .map_err(|_| Error::Unavailable("missing guardian dependency declaration"))
    };
    for hook in hooks {
        match dependencies(hook)? {
            [] => (),
            [state]
                if hooks.len() == 1
                    && state.role == ComponentRole::State
                    && dependencies(state)?.is_empty() =>
            {
                return Ok(Some((hook, state)))
            }
            _ => return Err(Error::Unavailable("unsupported guardian Hook dependencies")),
        }
    }
    Ok(None)
}

/// Exact native preparation retained across the original driver's command queue.
///
/// Only a trusted `PreparedHarness<T>` can construct this value. The concrete
/// bundle stays retained without exposing it to transports or changing any of
/// its original authority, dependency or retirement contracts.
#[derive(Clone)]
pub struct NativeHarnessPreparation {
    definition: Arc<ResolvedDefinition>,
    hooks: Option<Arc<[Arc<dyn aw_agent_core::Extension>]>>,
    guardian_state: Option<GuardianStateOwner>,
    context_program: Option<Arc<dyn aw_agent_core::ContextProgram>>,
    loop_strategy: Option<Arc<aw_agent_core::LoopStrategy>>,
    toolset: Option<Arc<aw_agent_core::ToolSelection>>,
    route: Option<aw_agent_core::ProviderSelection>,
    custody: Arc<dyn Send + Sync>,
}

#[cfg(feature = "harness")]
impl<T: Send + Sync + 'static> From<crate::harness::PreparedHarness<T>>
    for NativeHarnessPreparation
{
    fn from(prepared: crate::harness::PreparedHarness<T>) -> Self {
        Self {
            // Ordinary binding is not a guardian invocation. Unsupported dependencies
            // remain installed and are refused if later selected for that purpose.
            guardian_state: guardian_dependency(prepared.definition())
                .ok()
                .flatten()
                .and_then(|(_, state)| prepared.guardian_state_owner(state)),
            custody: prepared.custody(),
            definition: prepared.definition,
            hooks: prepared.ordered_hooks,
            context_program: prepared.context_program,
            loop_strategy: prepared.loop_strategy,
            toolset: prepared.toolset,
            route: prepared.route,
        }
    }
}

/// Trusted, effect-free native resolution for an already-authorized candidate.
///
/// Bind this capability to the original adopted Agent driver. Implementations
/// resolve installed exact handles and must not start processes, invoke models,
/// acquire grants or wait for Agent work. Missing exact native dependencies return
/// `Error::Unavailable`; portable candidate metadata never substitutes for code.
/// Activation independently checks candidate identity, compatibility and current
/// authority through the original Store and Agent owners.
pub trait HarnessResolver: Send + Sync {
    fn resolve(&self, candidate: &HarnessRevision) -> Result<NativeHarnessPreparation>;
}

/// Use one frozen installation as the driver's resolver. Exact missing pins are
/// unavailable; successful resolution neither activates the candidate nor grants access.
#[cfg(feature = "harness")]
impl<T: Send + Sync + 'static> HarnessResolver for crate::harness::FrozenComponents<T> {
    fn resolve(&self, candidate: &HarnessRevision) -> Result<NativeHarnessPreparation> {
        let resolved = self.prepare(candidate.definition.clone())?;
        if resolved.summary.digest() != candidate.digest
            || resolved.summary.definition() != &candidate.definition
        {
            return Err(aw_agent_core::Error::Conflict(
                "native preparation differs from the candidate",
            ));
        }
        resolved
            .prepared
            .map(Into::into)
            .ok_or(aw_agent_core::Error::Unavailable(
                "exact harness components are not installed",
            ))
    }
}

impl<F> HarnessResolver for F
where
    F: Fn(&HarnessRevision) -> Result<NativeHarnessPreparation> + Send + Sync,
{
    fn resolve(&self, candidate: &HarnessRevision) -> Result<NativeHarnessPreparation> {
        self(candidate)
    }
}

struct NativePreparation<'a> {
    definition: &'a HarnessDefinition,
    digest: &'a str,
    hooks: Option<&'a [Arc<dyn aw_agent_core::Extension>]>,
    context_program: Option<&'a Arc<dyn aw_agent_core::ContextProgram>>,
    loop_strategy: Option<&'a Arc<aw_agent_core::LoopStrategy>>,
    toolset: Option<&'a Arc<aw_agent_core::ToolSelection>>,
    route: Option<&'a aw_agent_core::ProviderSelection>,
    custody: Arc<dyn Send + Sync>,
}

struct BoundGuardianHooks<'a> {
    hooks: &'a [Arc<dyn aw_agent_core::Extension>],
    state: Option<GuardianStateProof>,
}

impl NativeHarnessPreparation {
    fn bound_guardian_hooks(
        &self,
        selection: GuardianSelection<'_>,
    ) -> Result<BoundGuardianHooks<'_>> {
        if self.definition.digest != selection.candidate.digest {
            return Err(aw_agent_core::Error::Conflict(
                "guardian preparation differs from reserved candidate",
            ));
        }
        let state = match (
            guardian_dependency(self.definition.definition.as_definition())?,
            selection.state,
        ) {
            (None, None) => None,
            (Some((hook, state)), Some(proof))
                if selection.stages == aw_agent_core::AuxiliaryHookStages::PromptAndSteps =>
            {
                let resolved = self.guardian_state.as_ref().ok_or(Error::Unavailable(
                    "guardian requires the registered shared State publisher",
                ))?;
                Some(proof.check_binding(&resolved.publisher, state, &resolved.contract, hook)?)
            }
            _ => {
                return Err(Error::Denied(
                    "guardian State requires one Prompt Hook and its direct release",
                ))
            }
        };
        let hooks = self.hooks.as_deref().ok_or(Error::Unavailable(
            "auxiliary Steps require an explicit ordered Hook selection",
        ))?;
        Ok(BoundGuardianHooks { hooks, state })
    }

    /// Effect-free native preflight. Pass the checked proof, if any, to the fresh claim.
    pub fn check_guardian_binding(
        &self,
        selection: GuardianSelection<'_>,
        provider: &aw_agent_core::ProviderSelection,
    ) -> Result<Option<GuardianStateProof>> {
        let bound = self.bound_guardian_hooks(selection)?;
        match &bound.state {
            Some(proof) => proof.require_recipients(bound.hooks, provider)?,
            None => provider.revalidate()?,
        }
        Ok(bound.state)
    }

    /// Pair one original claim with the selected Hooks and any exact owner release.
    /// The borrow retains native custody without exposing raw handles.
    pub fn prepare_guardian_hooks<'a>(
        &'a self,
        journal: aw_store::PolicyGuardianJournal,
        claim: &aw_store::PolicyAdmissionFact,
        selection: GuardianSelection<'_>,
    ) -> Result<aw_store::PreparedPolicyGuardian<'a>> {
        let bound = self.bound_guardian_hooks(selection)?;
        journal.with_trusted_hooks(
            GuardianSelection {
                state: bound.state.as_ref(),
                ..selection
            },
            claim,
            bound.hooks,
        )
    }

    fn as_native(&self) -> NativePreparation<'_> {
        NativePreparation {
            definition: self.definition.definition.as_definition(),
            digest: &self.definition.digest,
            hooks: self.hooks.as_deref(),
            context_program: self.context_program.as_ref(),
            loop_strategy: self.loop_strategy.as_ref(),
            toolset: self.toolset.as_ref(),
            route: self.route.as_ref(),
            custody: self.custody.clone(),
        }
    }
}

/// A factual keyed preparation and its optional local closure. Only the summary is portable.
#[cfg(feature = "harness")]
pub struct Preparation<T> {
    operation_ref: aw_control::OperationRef,
    summary: aw_control::PreparationSummary,
    prepared: Option<crate::PreparedHarness<T>>,
}

#[cfg(feature = "harness")]
impl<T> Preparation<T> {
    pub fn summary(&self) -> &aw_control::PreparationSummary {
        &self.summary
    }

    /// Project this same operation, not a second prepare or a live inventory lookup.
    /// `Applied` is the original publication, including when exact components are absent.
    /// No native handle, executable hint or authority survives serialization.
    pub fn portable_receipt(&self) -> aw_control::OperationReceipt<aw_control::PreparationSummary> {
        aw_control::OperationReceipt {
            operation_ref: self.operation_ref.clone(),
            disposition: aw_control::Disposition::Applied,
            value: Some(self.summary.clone()),
            execution_ref: None,
            observation: None,
        }
    }

    pub fn prepared(&self) -> Option<&crate::PreparedHarness<T>> {
        self.prepared.as_ref()
    }
}

#[derive(Clone, Copy)]
pub struct Harnesses<'a> {
    store: &'a SessionStore,
}

impl Service {
    #[inline]
    pub fn harnesses(&self) -> Harnesses<'_> {
        Harnesses { store: &self.store }
    }
}

impl Harnesses<'_> {
    /// Encrypted candidate custody requires the existing persistent Store.
    pub fn is_available(&self) -> bool {
        self.store.directory().is_some()
    }

    /// Adopt an exact candidate against this host's frozen native composition.
    ///
    /// The host attests that the prepared descriptors/handles are the components
    /// already installed on this Agent. Schema 2 additionally installs its exact
    /// checked, ordered Hook selection after the fixed host hooks. A checked
    /// Context root selects its native program. Instructions and execution ceilings
    /// use the original Agent; grants remain host-owned.
    /// Initial adoption requires an idle Agent with no prior admitted Turn.
    /// A fresh Agent can restore a stateless binding at any revision. If the
    /// graph declares State, its digest does not recover the value. An installed
    /// Agent uses the keyed activation or catch-up path with retained custody.
    #[cfg(feature = "harness")]
    pub fn bind_native<'c, T: Send + Sync + 'static>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        agent_ref: &str,
        revision: &str,
        prepared: &crate::harness::PreparedHarness<T>,
        agent: &mut aw_agent_core::Agent,
    ) -> Result<aw_store::HarnessBinding> {
        let context = context.into().enter()?;
        self.store
            .require_native_receiver(context.origin.caller, agent_ref, agent)?;
        let candidate = self.get(context, revision)?;
        if candidate.digest != prepared.digest() || &candidate.definition != prepared.definition() {
            return Err(aw_agent_core::Error::Conflict(
                "native preparation differs from the durable candidate",
            ));
        }
        if !candidate.definition.settings.is_empty() {
            return Err(aw_agent_core::Error::Config(
                "frozen native adoption does not support harness settings".into(),
            ));
        }
        let current = self.binding(context, agent_ref)?;
        let binding_revision = match current {
            Some(current) if current.revision == revision && current.digest == candidate.digest => {
                current.binding_revision
            }
            Some(_) => {
                return Err(aw_agent_core::Error::Conflict(
                    "restoration requires the exact current harness binding",
                ))
            }
            None => 1,
        };
        let pin = aw_agent_core::HarnessExecutionPin {
            revision: candidate.revision.as_str().to_owned(),
            digest: candidate.digest.clone(),
            binding_revision,
        };
        let instructions = candidate.definition.instructions.join("\n\n");
        let limits = candidate.definition.limits.try_into().map_err(
            |error: aw_control::ValidationError| aw_agent_core::Error::Config(error.to_string()),
        )?;
        let mut installation = agent.prepare_frozen_harness_with_hooks(
            pin,
            instructions,
            limits,
            prepared
                .ordered_hooks
                .as_deref()
                .unwrap_or_default()
                .to_vec(),
            prepared.custody(),
        )?;
        if let Some(program) = prepared.context_program.as_ref() {
            installation =
                installation.with_context_program(program.clone(), prepared.custody())?;
        }
        if let Some(strategy) = prepared.loop_strategy.as_ref() {
            installation = installation.with_loop_strategy(strategy.clone(), prepared.custody())?;
        }
        if let Some(toolset) = prepared.toolset.as_ref() {
            installation = installation.with_toolset(toolset.clone(), prepared.custody())?;
        }
        if let Some(route) = prepared.route.as_ref() {
            installation = installation.with_route(route.clone(), prepared.custody())?;
        }
        context.check()?;
        let binding = self.store.host_harness_bind_installation(
            context.origin.caller,
            context.origin.current_agent_ref,
            agent_ref,
            &installation,
        )?;
        installation.install();
        Ok(binding)
    }

    /// Commit a compatible next-Turn selection and replace this idle native
    /// Agent's instructions, limits and selected Hook, Context, loop Strategy, Toolset and Route.
    /// Fixed host hooks and unchanged native components retain their original custody.
    /// A State-bearing graph may replace slots only from the same fixed native base;
    /// portable declarations cannot prove continuity between allocations.
    /// Historical or concurrent key replay returns the original receipt only.
    #[cfg(feature = "harness")]
    pub fn activate_native<'c, T: Send + Sync + 'static>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        request: &aw_control::ActivateHarnessRequest,
        prepared: &crate::harness::PreparedHarness<T>,
        agent: &mut aw_agent_core::Agent,
    ) -> Result<aw_control::HarnessActivationReceipt> {
        self.activate_installed_inner(
            context.into().enter()?,
            operation_key,
            request,
            Some(NativePreparation {
                definition: prepared.definition(),
                digest: prepared.digest(),
                hooks: prepared.ordered_hooks.as_deref(),
                context_program: prepared.context_program.as_ref(),
                loop_strategy: prepared.loop_strategy.as_ref(),
                toolset: prepared.toolset.as_ref(),
                route: prepared.route.as_ref(),
                custody: prepared.custody(),
            }),
            agent,
        )
    }

    /// Activate retained resolver output through the same native validation,
    /// binding CAS and installation path as `activate_native`.
    /// Replay returns its original receipt without reinstalling old handles.
    pub fn activate_prepared<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        request: &aw_control::ActivateHarnessRequest,
        prepared: &NativeHarnessPreparation,
        agent: &mut aw_agent_core::Agent,
    ) -> Result<aw_control::HarnessActivationReceipt> {
        self.activate_installed_inner(
            context.into().enter()?,
            operation_key,
            request,
            Some(prepared.as_native()),
            agent,
        )
    }

    /// Activate compatible candidate metadata over this Agent's retained native
    /// composition. Initial adoption already attested the concrete components;
    /// replacement preserves those handles and their original provider exactly.
    ///
    /// No executable component comes from the request or candidate. Historical
    /// replay returns its original receipt without requiring native installation.
    pub fn activate_installed<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        request: &aw_control::ActivateHarnessRequest,
        agent: &mut aw_agent_core::Agent,
    ) -> Result<aw_control::HarnessActivationReceipt> {
        self.activate_installed_inner(context.into().enter()?, operation_key, request, None, agent)
    }

    fn activate_installed_inner(
        &self,
        context: ScopedCall<'_>,
        operation_key: &str,
        request: &aw_control::ActivateHarnessRequest,
        prepared: Option<NativePreparation<'_>>,
        agent: &mut aw_agent_core::Agent,
    ) -> Result<aw_control::HarnessActivationReceipt> {
        let start = self.store.host_harness_activate_prepare(
            context.origin.caller,
            context.origin.current_agent_ref,
            operation_key,
            request,
        )?;
        self.install_activation(context, start, prepared, agent)
    }

    /// Finish an activation staged before native resolution or Queue handoff.
    /// Recheck the original Store, caller and epochs before touching the Agent.
    pub fn resume_activation<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        activation: aw_store::PreparedHarnessActivation,
        prepared: Option<&NativeHarnessPreparation>,
        agent: &mut aw_agent_core::Agent,
    ) -> Result<aw_control::HarnessActivationReceipt> {
        let context = context.into().enter()?;
        let start = activation.resume_on_driver(
            self.store,
            context.origin.caller,
            context.origin.current_agent_ref,
        )?;
        self.install_activation(
            context,
            start,
            prepared.map(NativeHarnessPreparation::as_native),
            agent,
        )
    }

    fn install_activation(
        &self,
        context: ScopedCall<'_>,
        start: aw_store::HarnessActivationStart,
        prepared: Option<NativePreparation<'_>>,
        agent: &mut aw_agent_core::Agent,
    ) -> Result<aw_control::HarnessActivationReceipt> {
        let activation = match start {
            aw_store::HarnessActivationStart::Replay(receipt) => return Ok(receipt),
            aw_store::HarnessActivationStart::Prepared(activation) => activation,
        };
        self.store
            .require_native_receiver(context.origin.caller, activation.agent_ref(), agent)?;
        let installation = self.prepare_replacement(
            context,
            activation.expected_pin(),
            activation.next_pin(),
            prepared,
            agent,
        )?;
        context.check()?;
        match activation.commit()? {
            aw_store::HarnessActivationCommit::Applied(receipt) => {
                installation.install();
                Ok(receipt)
            }
            aw_store::HarnessActivationCommit::Replayed(receipt) => {
                drop(installation);
                Ok(receipt)
            }
        }
    }

    /// Install an already-published immediate successor over the same native components.
    /// The caller owns the idle original Agent. Replay does not call this method;
    /// preparation and install both check the exact current binding and Queue custody.
    /// A later publication still fences the next claim and Turn admission.
    pub fn restore_installed<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        selected: &aw_store::HarnessBinding,
        agent: &mut aw_agent_core::Agent,
    ) -> Result<()> {
        self.restore_with_preparation(context, selected, None, agent)
    }

    /// Catch up an idle original Agent without publishing. Changed components require
    /// the exact native preparation; unchanged components keep their installed handles.
    pub fn restore_with_preparation<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        selected: &aw_store::HarnessBinding,
        prepared: Option<&NativeHarnessPreparation>,
        agent: &mut aw_agent_core::Agent,
    ) -> Result<()> {
        let context = context.into().enter()?;
        self.store
            .require_native_receiver(context.origin.caller, &selected.agent_ref, agent)?;
        let expected =
            agent
                .harness_execution_pin()
                .cloned()
                .ok_or(aw_agent_core::Error::Conflict(
                    "restoring installed components requires an adopted Agent",
                ))?;
        let check = || {
            context.read(|origin| {
                self.store.host_harness_check_install(
                    origin.caller,
                    origin.current_agent_ref,
                    selected,
                )
            })
        };
        check()?;
        let next = aw_agent_core::HarnessExecutionPin {
            revision: selected.revision.clone(),
            digest: selected.digest.clone(),
            binding_revision: selected.binding_revision,
        };
        if expected == next {
            // Idempotent installation never swaps handles, even with fresh preparation.
            if prepared.is_some_and(|native| native.definition.digest != next.digest) {
                return Err(aw_agent_core::Error::Conflict(
                    "native preparation differs from the installed binding",
                ));
            }
            return Ok(());
        }
        let installation = self.prepare_replacement(
            context,
            &expected,
            &next,
            prepared.map(NativeHarnessPreparation::as_native),
            agent,
        )?;
        check()?;
        installation.install();
        Ok(())
    }

    fn prepare_replacement<'a>(
        &self,
        context: ScopedCall<'_>,
        expected: &aw_agent_core::HarnessExecutionPin,
        next: &aw_agent_core::HarnessExecutionPin,
        prepared: Option<NativePreparation<'_>>,
        agent: &'a mut aw_agent_core::Agent,
    ) -> Result<aw_agent_core::FrozenHarnessInstallation<'a>> {
        let candidate = self.get(context, &next.revision)?;
        if candidate.digest != next.digest
            || prepared.as_ref().is_some_and(|native| {
                candidate.digest != native.digest || &candidate.definition != native.definition
            })
        {
            return Err(aw_agent_core::Error::Conflict(
                "native preparation differs from the activation candidate",
            ));
        }
        let previous = self.get(context, &expected.revision)?;
        if previous.digest != expected.digest {
            return Err(aw_agent_core::Error::Conflict(
                "current native candidate identity changed",
            ));
        }
        let before = &previous.definition;
        let after = &candidate.definition;
        if !before.settings.is_empty() || !after.settings.is_empty() {
            return Err(aw_agent_core::Error::Config(
                "frozen native activation does not support harness settings".into(),
            ));
        }
        let replace_hooks = before.hooks != after.hooks;
        let replace_context = before.context != after.context;
        let replace_strategy = before.strategy != after.strategy;
        let replace_toolset = before.toolset != after.toolset;
        let replace_route = before.route != after.route;
        let checked_hooks = prepared
            .as_ref()
            .is_some_and(|native| native.hooks.is_some());
        let checked_context = prepared
            .as_ref()
            .is_some_and(|native| native.context_program.is_some());
        let checked_strategy = prepared
            .as_ref()
            .is_some_and(|native| native.loop_strategy.is_some());
        let checked_toolset = prepared
            .as_ref()
            .is_some_and(|native| native.toolset.is_some());
        let checked_route = prepared
            .as_ref()
            .is_some_and(|native| native.route.is_some());
        if !same_base_components(before, after)
            || (replace_hooks && !checked_hooks)
            || (replace_context && !checked_context)
            || (replace_strategy && !checked_strategy)
            || (replace_toolset && !checked_toolset)
            || (replace_route && !checked_route)
            || (before.definition_schema != after.definition_schema && !checked_hooks)
        {
            return Err(aw_agent_core::Error::Conflict(
                "native activation requires unchanged base components and exact preparation for Hook, Context, Strategy, Toolset or Route changes",
            ));
        }
        let instructions = after.instructions.join("\n\n");
        let limits = after
            .limits
            .try_into()
            .map_err(|error: aw_control::ValidationError| {
                aw_agent_core::Error::Config(error.to_string())
            })?;
        let mut installation = match prepared.as_ref().filter(|_| replace_hooks) {
            Some(NativePreparation {
                hooks: Some(hooks),
                custody,
                ..
            }) => agent.prepare_frozen_harness_replacement_with_hooks(
                expected,
                next.clone(),
                instructions,
                limits,
                hooks.to_vec(),
                custody.clone(),
            )?,
            _ => agent.prepare_frozen_harness_replacement(
                expected,
                next.clone(),
                instructions,
                limits,
            )?,
        };
        // A new slot can retain dependencies from its preparation. Do not mix
        // native bases under one State declaration, even with identical pins.
        let replaces_slot = replace_hooks
            || replace_context
            || replace_strategy
            || replace_toolset
            || replace_route;
        if replaces_slot
            && prepared
                .as_ref()
                .is_some_and(|native| !installation.retains_base(&native.custody))
            && after
                .components
                .iter()
                .any(|b| b.component.role == ComponentRole::State)
        {
            return Err(Error::Conflict(
                "State-bearing replacement requires the installed native base",
            ));
        }
        if let Some(NativePreparation {
            context_program: Some(program),
            custody,
            ..
        }) = prepared.as_ref().filter(|_| replace_context)
        {
            installation =
                installation.with_context_program((*program).clone(), custody.clone())?;
        }
        if let Some(NativePreparation {
            loop_strategy: Some(strategy),
            custody,
            ..
        }) = prepared.as_ref().filter(|_| replace_strategy)
        {
            installation = installation.with_loop_strategy((*strategy).clone(), custody.clone())?;
        }
        if let Some(NativePreparation {
            toolset: Some(toolset),
            custody,
            ..
        }) = prepared.as_ref().filter(|_| replace_toolset)
        {
            installation = installation.with_toolset((*toolset).clone(), custody.clone())?;
        }
        if let Some(NativePreparation {
            route: Some(route),
            custody,
            ..
        }) = prepared.as_ref().filter(|_| replace_route)
        {
            installation = installation.with_route((*route).clone(), custody.clone())?;
        }
        Ok(installation)
    }

    pub fn binding<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        agent_ref: &str,
    ) -> Result<Option<aw_store::HarnessBinding>> {
        context.into().read(|context| {
            self.store
                .host_harness_binding(context.caller, context.current_agent_ref, agent_ref)
        })
    }

    /// Exact original Turn association; absence is explicitly legacy/unbound.
    pub fn for_turn<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        turn_ref: &str,
    ) -> Result<Option<aw_store::HarnessBinding>> {
        context.into().read(|context| {
            self.store
                .host_harness_for_turn(context.caller, context.current_agent_ref, turn_ref)
        })
    }

    pub fn prepare<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        definition: impl Into<aw_control::HarnessSpec>,
    ) -> Result<HarnessPrepareReceipt> {
        let context = context.into().enter()?.origin;
        self.store.host_harness_prepare(
            context.caller,
            context.current_agent_ref,
            operation_key,
            definition,
        )
    }

    /// Publish metadata once and resolve that exact authorized candidate without executing it.
    /// Replay keeps the original receipt but reports availability in `installed` now. Ready
    /// describes resolved components, not authorization, binding compatibility or activation.
    /// If the subsequent read or resolution fails, inspect the original key via `operations.get`.
    #[cfg(feature = "harness")]
    pub fn prepare_native<'c, T>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        operation_key: &str,
        definition: impl Into<aw_control::HarnessSpec>,
        installed: &crate::FrozenComponents<T>,
    ) -> Result<Preparation<T>> {
        let call = context.into().enter()?;
        let operation_ref = aw_control::OperationRef {
            origin_agent_ref: aw_control::AgentRef::new(call.origin.current_agent_ref)
                .map_err(|_| Error::Protocol("invalid harness origin"))?,
            operation_key: aw_control::OperationKey::new(operation_key)
                .map_err(|_| Error::Protocol("invalid operation key"))?,
        };
        let receipt = self.prepare(call, operation_key, definition)?;
        let candidate = self.get(call, receipt.revision.as_str())?;
        if candidate.revision != receipt.revision
            || candidate.digest != receipt.digest
            || candidate.scope_agent_ref != receipt.scope_agent_ref
            || receipt.scope_agent_ref != operation_ref.origin_agent_ref
        {
            return Err(Error::Conflict(
                "read differs from original harness candidate",
            ));
        }
        let resolution = installed.prepare(candidate.definition);
        // Even a manifest mismatch reveals installation detail. Recheck current View,
        // caller, Project and original keyed custody before disclosing either outcome.
        let original = call.read(|origin| {
            self.store
                .host_operation_get(origin.caller, origin.current_agent_ref, operation_key)
        })?;
        if !matches!(original, Some(aw_store::HostOperationReceipt::HarnessPrepare(ref r)) if r == &receipt)
        {
            return Err(Error::Conflict("original harness preparation unavailable"));
        }
        let resolved = resolution?;
        let summary = match resolved.prepared {
            Some(_) => aw_control::PreparationSummary::Ready { receipt },
            None => aw_control::PreparationSummary::Unavailable {
                receipt,
                missing: resolved.summary.missing().to_vec(),
            },
        };
        call.check()?;
        Ok(Preparation {
            operation_ref,
            summary,
            prepared: resolved.prepared,
        })
    }

    /// Discover private candidate revisions without reading their definitions.
    pub fn list<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &aw_control::ListHarnessesRequest,
    ) -> Result<aw_control::HarnessPage> {
        context.into().read(|context| {
            self.store
                .host_harness_list(context.caller, context.current_agent_ref, request)
        })
    }

    pub fn get<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        revision: &str,
    ) -> Result<HarnessRevision> {
        context.into().read(|context| {
            self.store
                .host_harness_get(context.caller, context.current_agent_ref, revision)
        })
    }

    /// Return a local authoring value; no persistent draft is created.
    pub fn fork<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        revision: &str,
        proposed_name: Option<&str>,
    ) -> Result<HarnessDefinition> {
        context.into().read(|context| {
            self.store.host_harness_fork(
                context.caller,
                context.current_agent_ref,
                revision,
                proposed_name,
            )
        })
    }

    pub fn diff<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        before: &str,
        after: &str,
    ) -> Result<HarnessDiff> {
        context.into().read(|context| {
            self.store
                .host_harness_diff(context.caller, context.current_agent_ref, before, after)
        })
    }
}

// Exact references retain their complete dependency declarations, including
// unchanged selected Hooks. Only selected Hook bindings and changed Context or
// Strategy/Toolset/Route roots may vary; other components stay installed exactly.
fn same_base_components(before: &HarnessDefinition, after: &HarnessDefinition) -> bool {
    if before.components.iter().any(|binding| {
        after
            .components
            .binary_search_by(|other| other.component.cmp(&binding.component))
            .is_ok_and(|index| after.components[index].dependencies != binding.dependencies)
    }) {
        return false;
    }
    let selected = |component: &aw_control::ComponentRef| {
        (before.context != after.context
            && (component == &before.context || component == &after.context))
            || (before.strategy != after.strategy
                && (component == &before.strategy || component == &after.strategy))
            || (before.toolset != after.toolset
                && (component == &before.toolset || component == &after.toolset))
            || (before.route != after.route
                && (component == &before.route || component == &after.route))
            || before
                .hooks
                .as_deref()
                .unwrap_or_default()
                .contains(component)
            || after
                .hooks
                .as_deref()
                .unwrap_or_default()
                .contains(component)
    };
    before
        .components
        .iter()
        .filter(|binding| !selected(&binding.component))
        .eq(after
            .components
            .iter()
            .filter(|binding| !selected(&binding.component)))
}
