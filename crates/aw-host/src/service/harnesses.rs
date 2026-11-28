//! Durable candidate metadata through the original Store and operation custody.
//! Persistence does not resolve code, grant authority or activate an Agent.

use super::{CallContext, Service};
use aw_agent_core::Result;
use aw_control::{HarnessDefinition, HarnessDiff, HarnessPrepareReceipt, HarnessRevision};
use aw_store::SessionStore;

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
    /// already installed on this Agent. This applies ordered instructions and
    /// original execution ceilings; it neither installs code nor changes grants.
    /// Initial adoption requires an idle Agent with no prior admitted Turn.
    /// Restoring the same immutable binding is allowed; replacement is not.
    #[cfg(feature = "harness")]
    pub fn bind_native<T: Send + Sync + 'static>(
        &self,
        context: &CallContext<'_>,
        agent_ref: &str,
        revision: &str,
        prepared: &crate::harness::PreparedHarness<T>,
        agent: &mut aw_agent_core::Agent,
    ) -> Result<aw_store::HarnessBinding> {
        let execution = agent
            .execution_binding()
            .ok_or(aw_agent_core::Error::Conflict(
                "native harness requires an Agent execution owner",
            ))?;
        if execution.canonical_ref() != agent_ref || agent.actor() != context.caller {
            return Err(aw_agent_core::Error::Conflict(
                "native harness target or caller differs from the Agent execution owner",
            ));
        }
        let scope = agent.journal_scope()?.ok_or(aw_agent_core::Error::Denied(
            "native harness requires its original journal",
        ))?;
        if scope.session_id != execution.session_id() || scope.branch_id != execution.branch_id() {
            return Err(aw_agent_core::Error::Conflict(
                "native harness journal differs from the Agent execution owner",
            ));
        }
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
        let pin = aw_agent_core::HarnessExecutionPin {
            revision: candidate.revision.as_str().to_owned(),
            digest: candidate.digest.clone(),
            binding_revision: 1,
        };
        let installation = agent.prepare_frozen_harness(
            pin,
            candidate.definition.instructions.join("\n\n"),
            candidate.definition.limits.try_into().map_err(
                |error: aw_control::ValidationError| {
                    aw_agent_core::Error::Config(error.to_string())
                },
            )?,
            prepared.clone(),
        )?;
        let binding = self.store.host_harness_bind_native(
            context.caller,
            context.current_agent_ref,
            agent_ref,
            revision,
            &candidate.digest,
        )?;
        installation.install();
        Ok(binding)
    }

    pub fn binding(
        &self,
        context: &CallContext<'_>,
        agent_ref: &str,
    ) -> Result<Option<aw_store::HarnessBinding>> {
        self.store
            .host_harness_binding(context.caller, context.current_agent_ref, agent_ref)
    }

    /// Exact original Turn association; absence is explicitly legacy/unbound.
    pub fn for_turn(
        &self,
        context: &CallContext<'_>,
        turn_ref: &str,
    ) -> Result<Option<aw_store::HarnessBinding>> {
        self.store
            .host_harness_for_turn(context.caller, context.current_agent_ref, turn_ref)
    }

    pub fn prepare(
        &self,
        context: &CallContext<'_>,
        operation_key: &str,
        definition: HarnessDefinition,
    ) -> Result<HarnessPrepareReceipt> {
        self.store.host_harness_prepare(
            context.caller,
            context.current_agent_ref,
            operation_key,
            definition,
        )
    }

    pub fn get(&self, context: &CallContext<'_>, revision: &str) -> Result<HarnessRevision> {
        self.store
            .host_harness_get(context.caller, context.current_agent_ref, revision)
    }

    /// Return a local authoring value; no persistent draft is created.
    pub fn fork(
        &self,
        context: &CallContext<'_>,
        revision: &str,
        proposed_name: Option<&str>,
    ) -> Result<HarnessDefinition> {
        self.store.host_harness_fork(
            context.caller,
            context.current_agent_ref,
            revision,
            proposed_name,
        )
    }

    pub fn diff(
        &self,
        context: &CallContext<'_>,
        before: &str,
        after: &str,
    ) -> Result<HarnessDiff> {
        self.store
            .host_harness_diff(context.caller, context.current_agent_ref, before, after)
    }
}
