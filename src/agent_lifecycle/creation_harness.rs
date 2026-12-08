//! Initial installation on the host-created receiver, before Router publication.
use super::*;
use aw_agent_core::{tool::ToolBindingAuthority, ToolEffect, ToolSource};
use aw_control::{ComponentBinding, ComponentRef, ComponentRole};
use aw_tools::filesystem::{access::Action, schema::Tool};

/// The original CLI child context, strategy, route and dynamic host Toolset.
/// A candidate may select the same Toolset slot at `read-only-v1` (the child's
/// registered native filesystem read leaves) or `none-v1` (no tools).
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
    let authority = agent.tool_binding_authority();
    let prepared = CreationCeiling::new(ceiling, agent.options().max_output_bytes).prepare(
        candidate.definition,
        &authority,
        (selection.clone(), authority.clone()),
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

    fn attest<T>(
        &self,
        definition: aw_control::HarnessDefinition,
        custody: T,
    ) -> Result<aw_host::PreparedHarness<T>> {
        self.check(&definition)?;
        let mut components = fixed_creation_components();
        match definition.toolset.revision.as_str() {
            "fixed-v1" | "read-only-v1" | "none-v1" => {
                components[3]
                    .component
                    .revision
                    .clone_from(&definition.toolset.revision);
            }
            _ => return Err(Error::Unavailable("unknown creation Toolset revision")),
        }
        aw_host::FrozenComponents::new(components.into(), custody)?
            .prepare(definition)?
            .prepared
            .ok_or(Error::Unavailable(
                "exact creation harness components are not installed",
            ))
    }

    pub(super) fn prepare<T>(
        &self,
        definition: aw_control::HarnessDefinition,
        authority: &ToolBindingAuthority,
        custody: T,
    ) -> Result<aw_host::PreparedHarness<T>> {
        let prepared = self.attest(definition, custody)?;
        let tools = match prepared.definition().toolset.revision.as_str() {
            "fixed-v1" => return prepared.with_host_toolset(authority),
            "none-v1" => authority.select_tools(&[])?,
            "read-only-v1" => {
                let reads: Vec<_> = Tool::ALL
                    .into_iter()
                    .filter(|tool| tool.action() == Action::Read)
                    .map(Tool::name)
                    .collect();
                authority.select_registered_tools(
                    &reads,
                    &ToolSource::trusted_host(),
                    &ToolEffect::Read,
                )?
            }
            _ => return Err(Error::Unavailable("unknown creation Toolset revision")),
        };
        prepared.with_toolset(Arc::new(tools))
    }
}

/// Check portable compatibility before a model delegation allocates a child.
/// Executable tools are selected only on the built child's registry.
pub fn validate_creation_harness(
    definition: aw_control::HarnessDefinition,
    ceiling: &aw_agent_core::ToolPolicy,
    max_output_bytes: usize,
) -> Result<()> {
    CreationCeiling::new(ceiling, max_output_bytes)
        .attest(definition, ())
        .map(drop)
}

/// Prepare the original fixed composition without starting or funding work.
pub fn prepare_fixed_creation_harness<T>(
    definition: aw_control::HarnessDefinition,
    ceiling: &aw_agent_core::ToolPolicy,
    max_output_bytes: usize,
    custody: T,
) -> Result<aw_host::PreparedHarness<T>> {
    if definition.toolset.revision != "fixed-v1" {
        return Err(Error::Unavailable(
            "selected Toolset requires the created Agent's registry",
        ));
    }
    CreationCeiling::new(ceiling, max_output_bytes).attest(definition, custody)
}
