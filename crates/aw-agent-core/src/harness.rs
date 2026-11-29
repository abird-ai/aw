//! Adoption and bounded updates of an exact native Agent composition.
//! This module owns no component registry or execution authority.

use crate::{Agent, AgentExecutionBinding, Error, Extension, ProviderSelection, Result};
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
    pin: HarnessExecutionPin,
}

impl HarnessExecutionScope {
    #[cfg(any(feature = "routing", feature = "planner"))]
    pub(crate) fn new(binding: AgentExecutionBinding, pin: HarnessExecutionPin) -> Self {
        Self { binding, pin }
    }

    pub fn binding(&self) -> &AgentExecutionBinding {
        &self.binding
    }

    pub fn pin(&self) -> &HarnessExecutionPin {
        &self.pin
    }
}

/// Captured native evidence and custody; each executor keeps its own Hook chain.
#[cfg(any(feature = "routing", feature = "planner"))]
#[derive(Clone)]
pub(crate) struct HarnessExecutionCapture {
    pub scope: HarnessExecutionScope,
    _custody: Arc<dyn Send + Sync>,
    _hook_custody: Arc<dyn Send + Sync>,
}

#[cfg(any(feature = "routing", feature = "planner"))]
impl HarnessExecutionCapture {
    pub fn new(harness: &FrozenHarness, binding: &AgentExecutionBinding) -> Self {
        Self {
            scope: HarnessExecutionScope::new(binding.clone(), harness.pin.clone()),
            _custody: harness._custody.clone(),
            _hook_custody: harness._hook_custody.clone(),
        }
    }
}

pub(crate) struct FrozenHarness {
    pub pin: HarnessExecutionPin,
    pub selection: ProviderSelection,
    pub limits: Budget,
    // The original Turn dispatcher sees fixed host hooks followed by the
    // selected harness segment. Routing and planning can capture this same chain;
    // other auxiliary owners keep their fixed chain.
    pub effective_extensions: Vec<Arc<dyn Extension>>,
    // Lifetime custody only. Invocation stays on the original typed owners.
    pub _custody: Arc<dyn Send + Sync>,
    // Current selected-hook custody can change without replacing original
    // provider/tool/component custody. The initial preparation remains retained.
    pub _hook_custody: Arc<dyn Send + Sync>,
}

impl FrozenHarness {
    pub fn validate_selection(&self, selected: &ProviderSelection) -> Result<()> {
        if selected.identity() != self.selection.identity()
            || !Arc::ptr_eq(&selected.provider_arc(), &self.selection.provider_arc())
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
/// owners. Replacement preserves original provider selection and custody.
/// Explicitly selected hooks form a replaceable suffix of the original Turn
/// chain. Routing and planning capture that chain with its original Agent scope;
/// other auxiliary executors retain their fixed host configuration.
#[must_use = "commit the matching host binding, then install; dropping leaves the Agent unchanged"]
pub struct FrozenHarnessInstallation<'a> {
    pub(crate) agent: &'a mut Agent,
    pub(crate) harness: FrozenHarness,
    pub(crate) system_prompt: String,
}

impl FrozenHarnessInstallation<'_> {
    pub fn install(self) {
        self.agent
            .install_frozen_harness(self.harness, self.system_prompt);
    }
}
