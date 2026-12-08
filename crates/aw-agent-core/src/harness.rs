//! Adoption and bounded updates of an exact native Agent composition.
//! This module owns no component registry or execution authority.

use crate::{
    Agent, AgentExecutionBinding, ContextProgram, Error, Extension, LoopStrategy,
    ProviderSelection, Result, ToolSelection,
};
use aw_agent_kernel::envelope::Budget;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Exact host-selected candidate evidence, never an execution or disclosure grant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HarnessExecutionPin {
    pub revision: String,
    pub digest: String,
    pub binding_revision: u64,
}

impl HarnessExecutionPin {
    pub fn validate(&self) -> Result<()> {
        if self.revision.is_empty()
            || self.revision.len() > 128
            || !self
                .revision
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-:".contains(&byte))
            || !crate::valid_digest(&self.digest)
            || self.binding_revision == 0
        {
            return Err(Error::Denied("invalid harness execution pin"));
        }
        Ok(())
    }
}

/// Exact native composition and original Agent owner captured for one execution.
/// This evidence grants no authority; the operation's journal must authorize it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HarnessExecutionScope {
    binding: AgentExecutionBinding,
    pin: Arc<HarnessExecutionPin>,
}

impl HarnessExecutionScope {
    pub(crate) fn new(
        binding: AgentExecutionBinding,
        pin: impl Into<Arc<HarnessExecutionPin>>,
    ) -> Self {
        Self {
            binding,
            pin: pin.into(),
        }
    }

    pub fn binding(&self) -> &AgentExecutionBinding {
        &self.binding
    }

    pub fn pin(&self) -> &HarnessExecutionPin {
        &self.pin
    }
}

/// Captured native evidence and custody; each executor keeps its own Hook chain.
#[derive(Clone)]
pub(crate) struct HarnessExecutionCapture {
    pub scope: HarnessExecutionScope,
    _custody: Arc<dyn Send + Sync>,
    _hook_custody: Arc<dyn Send + Sync>,
    _context: Option<HarnessContext>,
    _loop_strategy: Option<HarnessLoopStrategy>,
    _toolset: Option<HarnessToolset>,
    _route: ProviderSelection,
    _route_custody: Option<Arc<dyn Send + Sync>>,
}

impl HarnessExecutionCapture {
    pub fn new(harness: &FrozenHarness, binding: &AgentExecutionBinding) -> Self {
        Self {
            scope: HarnessExecutionScope::new(binding.clone(), harness.pin.clone()),
            _custody: harness.custody.clone(),
            _hook_custody: harness._hook_custody.clone(),
            _context: harness.context.clone(),
            _loop_strategy: harness.loop_strategy.clone(),
            _toolset: harness.toolset.clone(),
            _route: harness.selection.clone(),
            _route_custody: harness._route_custody.clone(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct HarnessContext {
    pub program: Arc<dyn ContextProgram>,
    _custody: Arc<dyn Send + Sync>,
}

#[derive(Clone)]
pub(crate) struct HarnessLoopStrategy {
    pub strategy: Arc<LoopStrategy>,
    _custody: Arc<dyn Send + Sync>,
}

/// Tool declaration resolved by a trusted native host for one receiver.
#[derive(Clone, Debug)]
pub enum NativeToolset {
    /// Use the exact captured registrations under their current grants.
    Selected(Arc<ToolSelection>),
    /// Resume the original registry's dynamic, policy-filtered declarations.
    Host(crate::tool::WeakToolBindingAuthority),
}

#[derive(Clone)]
pub(crate) struct HarnessToolset {
    pub selection: Arc<ToolSelection>,
    pub custody: Arc<dyn Send + Sync>,
}

pub(crate) struct FrozenHarness {
    pub pin: Arc<HarnessExecutionPin>,
    pub selection: ProviderSelection,
    pub limits: Budget,
    // The original Turn dispatcher sees fixed host hooks followed by the
    // selected harness segment. Scoped auxiliary executors capture this chain;
    // other auxiliary owners keep their fixed chain.
    pub effective_extensions: Vec<Arc<dyn Extension>>,
    pub context: Option<HarnessContext>,
    pub loop_strategy: Option<HarnessLoopStrategy>,
    pub toolset: Option<HarnessToolset>,
    // Bits follow this receiver's registry order, frozen for the harness lifetime.
    pub allowed_tool_mask: u32,
    pub _route_custody: Option<Arc<dyn Send + Sync>>,
    // Exact fixed installation; invocation stays on the original typed owners.
    pub custody: Arc<dyn Send + Sync>,
    // May share the fixed base or retain independent Hook dependencies.
    pub _hook_custody: Arc<dyn Send + Sync>,
}

impl FrozenHarness {
    pub fn validate_selection(&self, selected: &ProviderSelection) -> Result<()> {
        if selected.identity() != self.selection.identity()
            || !selected.same_account_registration(&self.selection)
        {
            return Err(Error::Denied(
                "frozen harness requires its original exact provider selection",
            ));
        }
        self.selection.revalidate()
    }
}

/// Validated native installation holding exclusive access to the same Agent.
///
/// A trusted host can commit its durable binding while holding this guard, then
/// install without another fallible runtime step. Dropping it changes nothing.
/// Existing tools, fixed host hooks, grants, history and journal retain their
/// owners. Replacement preserves the original account registration and custody;
/// an explicit Route may select another model already authorized by that account.
/// Explicitly selected hooks form a replaceable suffix of the original Turn
/// chain. Scoped auxiliary executors capture it with its original Agent scope;
/// other auxiliary executors retain their fixed host configuration. A selected
/// Context program uses original captured ContextFlow preparation and admission.
/// Loop scheduling uses the original ToolPolicy lifecycle and TurnMachine.
/// Toolset changes model declaration over exact original registrations, never grants.
#[must_use = "commit the matching host binding, then install; dropping leaves the Agent unchanged"]
pub struct FrozenHarnessInstallation<'a> {
    pub(crate) agent: &'a mut Agent,
    pub(crate) harness: FrozenHarness,
    pub(crate) system_prompt: String,
}

impl FrozenHarnessInstallation<'_> {
    /// Exact selection to be committed before installation.
    pub fn pin(&self) -> &HarnessExecutionPin {
        &self.harness.pin
    }

    /// The original receiver, still exclusively borrowed until install or drop.
    pub fn receiver(&self) -> &Agent {
        self.agent
    }

    /// Compare exact fixed native custody without exposing the owner's handles.
    pub fn retains_base(&self, custody: &Arc<dyn Send + Sync>) -> bool {
        Arc::ptr_eq(&self.harness.custody, custody)
    }

    /// Stage a replaceable Hook suffix and its dependencies. Fixed host hooks
    /// and base custody stay installed. Captured executions keep their old suffix.
    pub fn with_hooks(
        mut self,
        ordered_hooks: Vec<Arc<dyn Extension>>,
        custody: Arc<dyn Send + Sync>,
    ) -> Result<Self> {
        self.harness.effective_extensions = self.agent.prepare_harness_hook_chain(ordered_hooks)?;
        self.harness._hook_custody = custody;
        Ok(self)
    }

    /// Stage the trusted host's exact checked Context selection before binding CAS.
    /// It replaces the managed program while retaining the fixed host fallback.
    /// Scope is checked without evaluating project or changing Agent state.
    pub fn with_context_program(
        mut self,
        program: Arc<dyn ContextProgram>,
        custody: Arc<dyn Send + Sync>,
    ) -> Result<Self> {
        self.agent.validate_context_program(program.as_ref())?;
        self.harness.context = Some(HarnessContext {
            program,
            _custody: custody,
        });
        Ok(self)
    }

    /// Stage exact original-loop scheduling; every lifecycle validates before CAS.
    /// Dropping this guard changes neither policy nor runtime listeners.
    pub fn with_loop_strategy(
        mut self,
        strategy: Arc<LoopStrategy>,
        custody: Arc<dyn Send + Sync>,
    ) -> Result<Self> {
        self.agent
            .validate_tool_parallelism(strategy.parallelism())?;
        self.harness.loop_strategy = Some(HarnessLoopStrategy {
            strategy,
            _custody: custody,
        });
        Ok(self)
    }

    /// Stage an original-owner Tool declaration without invoking any Tool method.
    /// Exact local and current owner registrations are checked before binding CAS.
    pub fn with_toolset(
        mut self,
        selection: Arc<ToolSelection>,
        custody: Arc<dyn Send + Sync>,
    ) -> Result<Self> {
        self.agent.validate_toolset(&selection)?;
        self.harness.toolset = Some(HarnessToolset { selection, custody });
        Ok(self)
    }

    /// Narrow the model's declaration to named registrations, independently of the
    /// native Toolset and current grants. Absent names contribute nothing. An
    /// omitted list restores the base declaration and an empty one hides all tools.
    pub fn with_allowed_tools(mut self, names: Option<&[String]>) -> Result<Self> {
        self.harness.allowed_tool_mask = self.agent.tool_allowlist_mask(names)?;
        Ok(self)
    }

    /// Stage an exact subset or the explicit original host declaration.
    pub fn with_native_toolset(
        mut self,
        toolset: &NativeToolset,
        custody: Arc<dyn Send + Sync>,
    ) -> Result<Self> {
        match toolset {
            NativeToolset::Selected(selection) => self.with_toolset(selection.clone(), custody),
            NativeToolset::Host(owner) => {
                if !owner.belongs_to(&self.agent.tool_binding_authority()) {
                    return Err(Error::Denied(
                        "host Toolset belongs to another authority owner",
                    ));
                }
                self.harness.toolset = None;
                Ok(self)
            }
        }
    }

    /// Stage a model-only Route within the exact original account registration.
    /// Both original and candidate leases are checked before binding CAS; no
    /// provider method, permission publication or Agent mutation occurs here.
    pub fn with_route(
        mut self,
        selection: ProviderSelection,
        custody: Arc<dyn Send + Sync>,
    ) -> Result<Self> {
        selection.validate_model_change_from(&self.harness.selection)?;
        let mut options = self.agent.options().clone();
        options.model = selection.identity().model.clone();
        options.validate()?;
        self.harness.selection = selection;
        self.harness._route_custody = Some(custody);
        Ok(self)
    }

    pub fn install(self) {
        self.agent
            .install_frozen_harness(self.harness, self.system_prompt);
    }
}
