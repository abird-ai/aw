//! Durable candidate metadata through the original Store and operation custody.
//! Metadata persistence and trusted native installation retain their original owners.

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
    /// Restoring the exact current binding is allowed at any binding revision;
    /// replacement uses the keyed activation path.
    #[cfg(feature = "harness")]
    pub fn bind_native<T: Send + Sync + 'static>(
        &self,
        context: &CallContext<'_>,
        agent_ref: &str,
        revision: &str,
        prepared: &crate::harness::PreparedHarness<T>,
        agent: &mut aw_agent_core::Agent,
    ) -> Result<aw_store::HarnessBinding> {
        require_native_agent(context, agent_ref, agent)?;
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
        let installation = agent.prepare_frozen_harness(
            pin.clone(),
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
        // Exact restoration is read-only. A concurrent A→B→A activation must
        // not install the older preparation under a newer binding generation.
        if binding.revision != pin.revision
            || binding.digest != pin.digest
            || binding.binding_revision != pin.binding_revision
        {
            return Err(aw_agent_core::Error::Conflict(
                "harness binding changed during native restoration",
            ));
        }
        installation.install();
        Ok(binding)
    }

    /// Commit a compatible next-Turn selection and replace this idle native
    /// Agent's instructions/limits while retaining its original implementations.
    /// Historical or concurrent key replay returns the original receipt only.
    #[cfg(feature = "harness")]
    pub fn activate_native<T: Send + Sync + 'static>(
        &self,
        context: &CallContext<'_>,
        operation_key: &str,
        request: &aw_control::ActivateHarnessRequest,
        prepared: &crate::harness::PreparedHarness<T>,
        agent: &mut aw_agent_core::Agent,
    ) -> Result<aw_control::HarnessActivationReceipt> {
        self.activate_installed_inner(
            context,
            operation_key,
            request,
            Some((prepared.definition(), prepared.digest())),
            agent,
        )
    }

    /// Activate compatible candidate metadata over this Agent's retained native
    /// composition. Initial adoption already attested the concrete components;
    /// replacement preserves those handles and their original provider exactly.
    ///
    /// No executable component comes from the request or candidate. Historical
    /// replay returns its original receipt without requiring native installation.
    pub fn activate_installed(
        &self,
        context: &CallContext<'_>,
        operation_key: &str,
        request: &aw_control::ActivateHarnessRequest,
        agent: &mut aw_agent_core::Agent,
    ) -> Result<aw_control::HarnessActivationReceipt> {
        self.activate_installed_inner(context, operation_key, request, None, agent)
    }

    fn activate_installed_inner(
        &self,
        context: &CallContext<'_>,
        operation_key: &str,
        request: &aw_control::ActivateHarnessRequest,
        prepared: Option<(&HarnessDefinition, &str)>,
        agent: &mut aw_agent_core::Agent,
    ) -> Result<aw_control::HarnessActivationReceipt> {
        let activation = match self.store.host_harness_activate_prepare(
            context.caller,
            context.current_agent_ref,
            operation_key,
            request,
        )? {
            aw_store::HarnessActivationStart::Replay(receipt) => return Ok(receipt),
            aw_store::HarnessActivationStart::Prepared(activation) => activation,
        };
        require_native_agent(context, request.agent_ref.as_str(), agent)?;
        let expected = activation.expected_pin();
        let candidate = self.get(context, request.revision.as_str())?;
        if candidate.digest != activation.next_pin().digest
            || prepared.is_some_and(|(definition, digest)| {
                candidate.digest != digest || &candidate.definition != definition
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
        if before.context != after.context
            || before.strategy != after.strategy
            || before.route != after.route
            || before.toolset != after.toolset
            || before.components != after.components
        {
            return Err(aw_agent_core::Error::Conflict(
                "frozen native activation requires the original exact component graph",
            ));
        }
        let installation = agent.prepare_frozen_harness_replacement(
            expected,
            activation.next_pin().clone(),
            after.instructions.join("\n\n"),
            after
                .limits
                .try_into()
                .map_err(|error: aw_control::ValidationError| {
                    aw_agent_core::Error::Config(error.to_string())
                })?,
        )?;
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

fn require_native_agent(
    context: &CallContext<'_>,
    agent_ref: &str,
    agent: &aw_agent_core::Agent,
) -> Result<()> {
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
    Ok(())
}
