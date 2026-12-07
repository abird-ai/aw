//! Initial installation on the host-created receiver, before Router publication.
use super::*;
use aw_control::{ComponentBinding, ComponentRef, ComponentRole};

/// The fixed CLI child loop: original context, scheduling, configured account and
/// configured tools. These roles do not select another account or register a tool.
/// A candidate can change instructions and narrow ceilings over these exact slots.
pub fn fixed_creation_components() -> [ComponentBinding; 4] {
    [
        ComponentRole::Context,
        ComponentRole::Strategy,
        ComponentRole::Route,
        ComponentRole::Toolset,
    ]
    .map(|role| ComponentBinding {
        component: ComponentRef {
            role,
            owner: "aw.cli".into(),
            id: "created-agent".into(),
            revision: "fixed-v1".into(),
            contract_version: 1,
        },
        dependencies: vec![],
    })
}

/// Restore the fixed creator's durable selection on its original, scoped receiver.
/// A model delegation additionally requires its explicitly requested initial revision.
pub fn install_creation_harness(
    store: &SessionStore,
    actor: &PrincipalId,
    selection: &ProviderSelection,
    expected_initial: Option<&aw_control::HarnessRevisionRef>,
    ceiling: &aw_agent_core::ToolPolicy,
    agent: &mut Agent,
) -> Result<()> {
    let target = agent
        .execution_binding()
        .ok_or(Error::Denied(
            "creation harness needs the bound destination Agent",
        ))?
        .canonical_ref()
        .to_owned();
    let target = target.as_str();
    let project = target
        .rsplit_once("/a:")
        .ok_or(Error::Storage("invalid created Agent ref"))?
        .0;
    let context = aw_host::CallContext::from_trusted_host(actor, target, project)?;
    let service = aw_host::Service::from_store(store.clone());
    let harnesses = service.harnesses();
    let Some(binding) = harnesses.binding(&context, target)? else {
        return if expected_initial.is_some() {
            Err(Error::Conflict("requested initial harness is missing"))
        } else {
            Ok(())
        };
    };
    if expected_initial.is_some_and(|revision| {
        revision.as_str() != binding.revision || binding.binding_revision != 1
    }) {
        return Err(Error::Conflict(
            "created Agent initial harness changed before installation",
        ));
    }
    let candidate = harnesses.get(&context, &binding.revision)?;
    let prepared = prepare_fixed_creation_harness(
        candidate.definition,
        ceiling,
        agent.options().max_output_bytes,
        (selection.clone(), agent.tool_binding_authority()),
    )?;
    harnesses.bind_native(&context, target, &binding.revision, &prepared, agent)?;
    let installed = agent
        .frozen_provider_selection()?
        .ok_or(Error::Storage("creation harness not installed"))?;
    if installed.identity() != selection.identity()
        || !installed.same_account_registration(selection)
    {
        return Err(Error::Denied(
            "creation harness lost its original provider selection",
        ));
    }
    Ok(())
}

/// The host ceiling captured before installing a narrower revision on this worker.
pub(super) struct CreationCeiling {
    model_rounds: u32,
    tool_calls: u32,
    output_bytes: usize,
}

impl CreationCeiling {
    pub(super) fn new(ceiling: &aw_agent_core::ToolPolicy, output_bytes: usize) -> Self {
        Self {
            model_rounds: ceiling.max_model_rounds,
            tool_calls: ceiling.max_tool_calls,
            output_bytes,
        }
    }

    pub(super) fn check(&self, definition: &aw_control::HarnessDefinition) -> Result<()> {
        if !definition.settings.is_empty() {
            return Err(Error::Denied(
                "fixed creation harness has no executable settings",
            ));
        }
        let limits = definition.limits;
        if limits.max_children != 64
            || limits.max_depth != 8
            || limits.max_model_rounds > self.model_rounds
            || limits.max_tool_calls > self.tool_calls
            || limits.max_output_bytes as usize > self.output_bytes
        {
            return Err(Error::Denied(
                "creation harness incompatible with original execution limits",
            ));
        }
        Ok(())
    }
}

/// Resolve and validate the fixed child composition without starting or funding work.
pub fn prepare_fixed_creation_harness<T>(
    definition: aw_control::HarnessDefinition,
    ceiling: &aw_agent_core::ToolPolicy,
    max_output_bytes: usize,
    custody: T,
) -> Result<aw_host::PreparedHarness<T>> {
    CreationCeiling::new(ceiling, max_output_bytes).check(&definition)?;
    aw_host::FrozenComponents::new(fixed_creation_components().into(), custody)?
        .prepare(definition)?
        .prepared
        .ok_or(Error::Unavailable(
            "exact creation harness components are not installed",
        ))
}
