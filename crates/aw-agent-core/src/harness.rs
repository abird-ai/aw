//! Adoption and bounded updates of a fixed native Agent composition.
//! This module owns no component registry or execution authority.

use crate::{Agent, Error, ProviderSelection, Result};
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

pub(crate) struct FrozenHarness {
    pub pin: HarnessExecutionPin,
    pub selection: ProviderSelection,
    pub limits: Budget,
    // Lifetime custody only. Invocation stays on the original typed owners.
    pub _custody: Arc<dyn Send + Sync>,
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
/// Existing tools, hooks, grants, history and journal remain in their owners.
/// Replacement retains the original provider selection and concrete custody;
/// only instructions, execution ceilings and their exact binding pin change.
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
