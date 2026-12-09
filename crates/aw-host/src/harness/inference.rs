//! Explicit, local, effect-free inspection of the already-selected Provider.
//! No endpoint probing, model load or implicit fallback. This is a trusted
//! embedding API, not a Control handler: the host binds the authorized Agent
//! and its actual ProviderSelection. A caller-supplied Agent ref is no grant.

use super::invalid_definition;
use aw_agent_core::{provider::target::ModelPin, Error, ProviderSelection, Result};
pub use aw_control::inference::*;
use aw_control::AgentRef;

/// `None` means this provider does not supply the optional metadata facet.
/// This differs from supported inspection with unknown facts. A required pin
/// that cannot be satisfied is unavailable, never downgraded to an alias.
/// Facts for inspection/preparation only. Actual invocation, including any
/// immutable pin guarantee and recording under the original invocation intent,
/// belongs to the selected executor. This function never calls `Provider::invoke`.
pub fn inspect(
    bound_agent: &AgentRef,
    selected: &ProviderSelection,
    request: &InspectInferenceRequest,
) -> Result<Option<InferenceCapabilities>> {
    request.validate().map_err(invalid_definition)?;
    if &request.agent_ref != bound_agent {
        return Err(Error::Denied("inference inspection outside bound Agent"));
    }
    let identity = selected.identity();
    let target = InferenceTargetRef {
        account_id: identity.account_id.clone(),
        inference_executor: identity.inference_executor.clone(),
        model: identity.model.clone(),
    };
    if request
        .expected
        .as_ref()
        .is_some_and(|expected| expected != &target)
    {
        // Do not consult a stale selection even to disclose a mismatch.
        selected.revalidate()?;
        return Err(Error::Conflict(
            "expected inference target differs from selection",
        ));
    }
    let Some(facts) = selected.recorded_inference()? else {
        return if request.required_revision.is_some() {
            Err(Error::Unavailable(
                "selected provider has no immutable inference pin",
            ))
        } else {
            Ok(None)
        };
    };
    let resolution = match facts.pin {
        ModelPin::AliasOnly => InferenceResolution::AliasOnly {},
        ModelPin::Unknown => InferenceResolution::Unknown {},
        ModelPin::Exact { issuer, revision } => InferenceResolution::Exact {
            pin: InferenceRevision { issuer, revision },
        },
    };
    if let Some(required) = &request.required_revision {
        if !matches!(&resolution, InferenceResolution::Exact { pin } if pin == required) {
            return Err(Error::Unavailable(
                "selected executor cannot supply the required inference pin",
            ));
        }
    }
    let capabilities = InferenceCapabilities {
        resolved: ResolvedInferenceTarget {
            agent_ref: bound_agent.clone(),
            target,
            resolution,
        },
        supports_tools: facts.supports_tools,
        supports_image_input: facts.supports_image_input,
        supports_audio_input: facts.supports_audio_input,
        supports_video_input: facts.supports_video_input,
        supports_continuation: facts.supports_continuation,
        supports_remote_cancel: facts.supports_remote_cancel,
        reports_token_usage: facts.reports_token_usage,
        context_tokens: facts.context_tokens,
    };
    capabilities
        .validate_for(request)
        .map_err(invalid_definition)?;
    Ok(Some(capabilities))
}
