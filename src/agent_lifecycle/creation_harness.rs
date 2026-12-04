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

pub(super) fn install(
    host: &HostAgentActivation,
    target: &str,
    ceiling: &aw_agent_core::ToolPolicy,
    agent: &mut Agent,
) -> Result<()> {
    let project = target
        .rsplit_once("/a:")
        .ok_or(Error::Storage("invalid created Agent ref"))?
        .0;
    let context = aw_host::CallContext::from_trusted_host(&host.actor, target, project)?;
    let service = aw_host::Service::from_store(host.store.clone());
    let harnesses = service.harnesses();
    let Some(binding) = harnesses.binding(&context, target)? else {
        return Ok(()); // Legacy/unselected: keep the host's fixed configuration.
    };
    let candidate = harnesses.get(&context, &binding.revision)?;
    let limits = candidate.definition.limits;
    // This original Actor owner supplies a 64-child, depth-8 envelope. Do not
    // claim a task that this receiver cannot run, or enlarge the host policy.
    if limits.max_children != 64
        || limits.max_depth != 8
        || limits.max_model_rounds > ceiling.max_model_rounds
        || limits.max_tool_calls > ceiling.max_tool_calls
        || limits.max_output_bytes as usize > agent.options().max_output_bytes
    {
        return Err(Error::Denied(
            "creation harness incompatible with original execution limits",
        ));
    }
    let inventory = aw_host::FrozenComponents::new(
        fixed_creation_components().into(),
        (host.selection.clone(), agent.tool_binding_authority()),
    )?;
    let prepared = inventory
        .prepare(candidate.definition)?
        .prepared
        .ok_or(Error::Unavailable(
            "exact creation harness components are not installed",
        ))?;
    harnesses.bind_native(&context, target, &binding.revision, &prepared, agent)?;
    let installed = agent
        .frozen_provider_selection()?
        .ok_or(Error::Storage("creation harness not installed"))?;
    if installed.identity() != host.selection.identity()
        || !installed.same_account_registration(&host.selection)
    {
        return Err(Error::Denied(
            "creation harness lost its original provider selection",
        ));
    }
    Ok(())
}
