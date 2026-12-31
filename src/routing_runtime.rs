use crate::sessions::PersistentSession;
use aw::{config, Agent, Error, ProviderSelection, Result};
use aw_agent_core::{RoutingInput, TurnJournal};
use aw_routing::{candidate_options, target, RoutingEvidence, RoutingMode, RoutingTargetRef};
use aw_store::{RoutingOperationInfo, RoutingSelectionSource};
use std::{collections::BTreeMap, future::Future};

#[derive(Clone, Copy)]
pub(crate) struct RoutingEnvironment<'a> {
    pub bound_actor: Option<&'a aw::actor_owner::Service>,
    pub file_config: &'a config::FileConfig,
    pub idle_timeout: std::time::Duration,
    pub request_timeout: std::time::Duration,
}

#[derive(Clone, Debug)]
pub(crate) struct RoutingOptions {
    pub selector: Option<String>,
    pub revision: Option<String>,
    pub role: String,
    pub lineage: String,
}
impl Default for RoutingOptions {
    fn default() -> Self {
        Self {
            selector: None,
            revision: None,
            role: "main".into(),
            lineage: "main".into(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct RouteDecision {
    pub selection: ProviderSelection,
    pub operation: RoutingOperationInfo,
}

fn target_profile<'a>(
    profiles: &'a BTreeMap<String, config::Profile>,
    target: &RoutingTargetRef,
) -> Result<&'a config::Profile> {
    let profile = profiles.get(&target.account_id).ok_or_else(|| {
        Error::Config(format!(
            "routing target {} references unknown saved profile {}",
            target.id, target.account_id
        ))
    })?;
    if !profile
        .effective_models()
        .iter()
        .any(|model| model == &target.model)
    {
        return Err(Error::Denied(
            "routing target model is no longer explicitly allowed by its saved profile",
        ));
    }
    let current = crate::sessions::destination_fingerprint(profile)?;
    if current != target.destination_fingerprint {
        return Err(Error::Conflict(
            "routing target destination changed since this immutable strategy revision; define a new revision before disclosure",
        ));
    }
    Ok(profile)
}

pub(crate) fn register_target(
    agent: &Agent,
    _store: &aw_store::SessionStore,
    profiles: &BTreeMap<String, config::Profile>,
    target: &RoutingTargetRef,
    idle_timeout: std::time::Duration,
) -> Result<ProviderSelection> {
    let profile = target_profile(profiles, target)?;
    if let Some(selected) = agent.frozen_provider_selection()? {
        if selected.identity().account_id != target.account_id
            || selected.identity().model != target.model
        {
            return Err(Error::Denied(
                "frozen native routing requires its original installed account/model",
            ));
        }
        return Ok(selected);
    }
    if profile.oauth_connector.is_some() {
        #[cfg(feature = "oidc")]
        {
            aw::register_oauth_profile(
                agent,
                &target.account_id,
                profile,
                idle_timeout,
                _store.clone(),
            )?;
        }
        #[cfg(not(feature = "oidc"))]
        {
            return Err(Error::Config(
                "this build cannot resolve the OAuth-backed routing target".into(),
            ));
        }
    } else {
        aw::register_local_profile(agent, &target.account_id, profile, idle_timeout)?;
    }
    agent
        .provider_accounts()
        .select(agent.actor(), &target.account_id, &target.model)
}

/// Child decisions share the parent's live registry. Reuse its current account
/// without replacing the grant that the original parent Turn still owns.
pub(crate) fn register_child_target(
    agent: &Agent,
    store: &aw_store::SessionStore,
    profiles: &BTreeMap<String, config::Profile>,
    target: &RoutingTargetRef,
    idle_timeout: std::time::Duration,
    parent: &ProviderSelection,
) -> Result<ProviderSelection> {
    if target.account_id != parent.identity().account_id {
        return register_target(agent, store, profiles, target, idle_timeout);
    }
    let _ = target_profile(profiles, target)?;
    parent.revalidate()?;
    if target.model == parent.identity().model {
        return Ok(parent.clone());
    }
    agent
        .provider_accounts()
        .select(&parent.identity().actor, &target.account_id, &target.model)
}

pub(crate) fn preflight_strategy(
    file: &config::FileConfig,
    strategy: &aw_routing::RoutingStrategyDefinition,
) -> Result<BTreeMap<String, config::Profile>> {
    let profiles = file.connections();
    for candidate in strategy.candidates.iter().chain(strategy.classifier.iter()) {
        let _ = target_profile(&profiles, candidate)?;
    }
    Ok(profiles)
}

pub(crate) fn routing_input(
    revision_id: &str,
    strategy: &aw_routing::RoutingStrategyDefinition,
    role: &str,
    lineage: &str,
    prompt: &str,
    timeout: std::time::Duration,
) -> Result<RoutingInput> {
    let input = RoutingInput {
        evidence: RoutingEvidence {
            strategy_revision_id: revision_id.into(),
            role: role.into(),
            lineage: lineage.into(),
            prompt: prompt.into(),
            candidates: candidate_options(strategy)
                .map_err(|error| Error::Config(error.to_string()))?,
        },
        timeout_seconds: timeout.as_secs().clamp(1, 600),
    };
    input.validate()?;
    Ok(input)
}

fn check_bound_target(
    persistent: &PersistentSession,
    selected: &ProviderSelection,
    target: &RoutingTargetRef,
) -> Result<()> {
    let identity = selected.identity();
    if target.account_id != identity.account_id || target.model != identity.model {
        return Err(Error::Denied(
            "selected provider differs from legacy bound Agent identity",
        ));
    }
    if target.destination_fingerprint != persistent.binding.destination_fingerprint {
        return Err(Error::Conflict(
            "routing target differs from the active provider destination",
        ));
    }
    Ok(())
}

pub(crate) async fn select_main<C>(
    agent: &Agent,
    persistent: &PersistentSession,
    environment: RoutingEnvironment<'_>,
    options: &RoutingOptions,
    prompt: &str,
    cancel: C,
) -> Result<Option<RouteDecision>>
where
    C: Future<Output = ()> + Send,
{
    if options.role != "main" {
        return Err(Error::Config(
            "Phase 40 routes only the main Agent role; child roles are a later phase".into(),
        ));
    }
    let branch = persistent.handle.branch()?;
    let Some(resolved) = persistent.store.routing_resolve(
        &persistent.actor,
        options.selector.as_deref(),
        options.revision.as_deref(),
        persistent.handle.session_id(),
        &branch.id,
        &options.role,
    )?
    else {
        return Ok(None);
    };
    if let Some(owner) = environment.bound_actor {
        owner.preflight_bound_text(agent, prompt)?;
    }
    // Reject missing native custody or incompatible original operation constraints
    // before routing can construct a provider or pay for a classifier decision.
    let default = agent.default_selection()?;
    persistent
        .handle
        .validate_context(aw_agent_core::ContextCheck::Proposed { identity: default.identity(), prompt, harness: agent.harness_execution_pin() })
        .await?;
    // Don't admit a route or pay a classifier for a known-blocked Turn.
    if let Some(block) = persistent.handle.next_chat_budget_block()? {
        return Err(block.reason);
    }
    let strategy = &resolved.strategy.definition;
    let profiles = preflight_strategy(environment.file_config, strategy)?;
    let input = routing_input(
        &resolved.strategy.revision_id,
        strategy,
        &options.role,
        &options.lineage,
        prompt,
        environment.request_timeout,
    )?;
    let select_working = |id: &str| -> Result<ProviderSelection> {
        let target = target(strategy, id).map_err(|error| Error::Config(error.to_string()))?;
        let selected = if environment.bound_actor.is_some() {
            check_bound_target(persistent, &default, target)?;
            // Re-registering even the same ID would replace the live grant
            // and drop Session settings from the installed provider.
            default.clone()
        } else {
            register_target(
                agent,
                &persistent.store,
                &profiles,
                target,
                environment.idle_timeout,
            )?
        };
        selected.revalidate()?;
        Ok(selected)
    };
    let resolved_target = |id: &str, source| {
        let selection = select_working(id)?;
        let operation = persistent
            .handle
            .routing_admit_resolved(&input, source, id)?;
        Ok(Some(RouteDecision {
            selection,
            operation,
        }))
    };
    let affinity_revision = match strategy.mode {
        RoutingMode::Fixed => {
            let id = strategy
                .fixed_target
                .as_deref()
                .ok_or(Error::Storage("fixed routing strategy lost its target"))?;
            return resolved_target(id, RoutingSelectionSource::Fixed);
        }
        RoutingMode::RouteOnce => {
            let affinity = persistent.store.routing_affinity(
                &persistent.actor,
                persistent.handle.session_id(),
                &branch.id,
                &options.role,
                &options.lineage,
            )?;
            if let Some(hit) = affinity
                .as_ref()
                .filter(|a| a.strategy_revision_id == resolved.strategy.revision_id)
            {
                // Affinity pins a target, never a process-local grant.
                return resolved_target(&hit.target_id, RoutingSelectionSource::Affinity);
            }
            affinity.map(|a| a.revision)
        }
        RoutingMode::RouteEachPrompt => None,
    };
    // A classifier can choose any candidate. Never prune the immutable
    // evidence or pay for a decision the bound Actor cannot consume.
    if environment.bound_actor.is_some() {
        for candidate in &strategy.candidates {
            check_bound_target(persistent, &default, candidate)?;
        }
        default.revalidate()?;
    }
    let classifier = strategy.classifier.as_ref().ok_or(Error::Storage(
        "classified routing strategy lost its classifier",
    ))?;
    let classifier_selection = if environment.bound_actor.is_some()
        && classifier.account_id == default.identity().account_id
        && agent.harness_execution_pin().is_none()
    {
        // A separate classifier model still needs a live grant. Do not
        // publish the saved profile's entire allowlist over the working lease.
        let selected = agent.provider_accounts().select(
            agent.actor(),
            &classifier.account_id,
            &classifier.model,
        )?;
        selected.validate_model_change_from(&default)?;
        selected
    } else {
        register_target(
            agent,
            &persistent.store,
            &profiles,
            classifier,
            environment.idle_timeout,
        )?
    };
    let (operation_id, proposal) =
        classify(agent, persistent, &input, &classifier_selection, cancel).await?;
    let selection = select_working(&proposal.candidate_id)?;
    if strategy.mode == RoutingMode::RouteOnce {
        persistent.store.routing_affinity_establish(
            &persistent.actor,
            &operation_id,
            affinity_revision,
        )?;
    }
    let operation = persistent
        .store
        .routing_operation(&persistent.actor, &operation_id)?;
    Ok(Some(RouteDecision {
        selection,
        operation,
    }))
}

async fn classify<C>(
    agent: &Agent,
    persistent: &PersistentSession,
    input: &RoutingInput,
    classifier_selection: &ProviderSelection,
    cancel: C,
) -> Result<(String, aw_routing::RoutingProposal)>
where
    C: Future<Output = ()> + Send,
{
    // Construct the tool-free evaluator before durable admission so a local
    // extension/configuration error cannot leave an unstarted route behind.
    let executor = agent.routing_executor()?;
    let operation = persistent.handle.routing_admit_classifier(input)?;
    let journal = match persistent
        .store
        .routing_classifier_journal(persistent.actor.clone(), &operation.id)
    {
        Ok(journal) => journal,
        Err(error) => {
            persistent.store.routing_settle_unstarted(
                &persistent.actor,
                &operation.id,
                matches!(error, Error::Cancelled),
                &error.to_string(),
            )?;
            return Err(error);
        }
    };
    let result = match executor
        .execute(classifier_selection, input, &journal, cancel)
        .await
    {
        Ok(result) => result,
        Err(error) => {
            // This CAS can only settle an operation whose provider intent was
            // never persisted. If dispatch intent exists, it returns false and
            // normal settlement/recovery keeps unknown-effect semantics.
            persistent.store.routing_settle_unstarted(
                &persistent.actor,
                &operation.id,
                matches!(error, Error::Cancelled),
                &error.to_string(),
            )?;
            return Err(error);
        }
    };
    if result.outcome != aw::conversation::Outcome::Completed {
        return Err(Error::Protocol(
            "routing classifier did not produce one valid completed candidate; inspect `aw route status` before retrying",
        ));
    }
    let proposal = result.proposal.ok_or(Error::Protocol(
        "completed routing decision has no candidate",
    ))?;
    Ok((operation.id, proposal))
}

pub(crate) fn select_routed_retry(
    agent: &Agent,
    persistent: &PersistentSession,
    file_config: &config::FileConfig,
    idle_timeout: std::time::Duration,
    routing_operation_id: &str,
    original: &aw_agent_core::InvocationIdentity,
    bound: Option<ProviderSelection>,
) -> Result<ProviderSelection> {
    let operation = persistent
        .store
        .routing_operation(&persistent.actor, routing_operation_id)?;
    if operation.consumed_at.is_none() {
        return Err(Error::Conflict(
            "routed retry references a route selection that never admitted working Chat",
        ));
    }
    let recorded = operation.working_identity.as_ref().ok_or(Error::Storage(
        "consumed routing receipt has no working identity",
    ))?;
    if !aw_store::same_retry_destination(recorded, original) {
        return Err(Error::Conflict(
            "routed retry identity differs from the original logical operation",
        ));
    }
    let strategy = persistent.store.routing_strategy(
        &persistent.actor,
        &operation.strategy_id,
        Some(&operation.revision_id),
    )?;
    let target_id = operation
        .selected_target_id
        .as_deref()
        .ok_or(Error::Storage("routed operation has no selected target"))?;
    let target = target(&strategy.definition, target_id)
        .map_err(|error| Error::Config(error.to_string()))?;
    if target.account_id != original.account_id || target.model != original.model {
        return Err(Error::Conflict(
            "routed retry target differs from the original account/model",
        ));
    }
    let profiles = preflight_strategy(file_config, &strategy.definition)?;
    if let Some(selected) = bound {
        check_bound_target(persistent, &selected, target)?;
        selected.revalidate()?;
        return Ok(selected);
    }
    let selected = register_target(agent, &persistent.store, &profiles, target, idle_timeout)?;
    selected.revalidate()?;
    Ok(selected)
}
