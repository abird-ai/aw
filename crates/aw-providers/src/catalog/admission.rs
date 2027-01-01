//! Explicit, offline selection for one live Chat request. No cache access at use.
use super::{fresh_at, now, Cache, CredentialCheck, ModelInfo};
use crate::{
    config::{
        destination_fingerprint, Capabilities, CatalogRoute, Dialect, DiscoveryMode,
        GenerationOptions::{Deepseek, Gemini, Openrouter, Responses},
        ModelContract, Profile, Protocol, ReasoningEffort, RequestOptions, RouterReasoning,
        TokenField,
    },
    Error, Result,
};
use aw_agent_core::TurnOptions;

/// Process-local generation settings for `TurnOptions::with_generation`.
/// Neither a model grant, a serving-route pin nor a price quote.
pub struct AdmittedRequest {
    pub(crate) request: RequestOptions,
    pub(crate) structured_outputs: Option<bool>,
    model: String,
    destination: String,
    token_field: TokenField,
    #[cfg_attr(not(feature = "http"), allow(dead_code))]
    credential: CredentialCheck,
    fetched_at: u64,
    local: ModelContract,
    capabilities: Capabilities,
}

impl From<AdmittedRequest> for aw_agent_core::GenerationSettings {
    fn from(request: AdmittedRequest) -> Self {
        Self::new(request)
    }
}

impl From<RequestOptions> for aw_agent_core::GenerationSettings {
    fn from(request: RequestOptions) -> Self {
        Self::new(request)
    }
}

impl Cache {
    /// Require a fresh, exact discovery entry at this destination and credential.
    /// Never refresh, infer a model from configured IDs or select another route.
    pub fn admit_request(
        &self,
        profile: &Profile,
        model: &str,
        request: RequestOptions,
    ) -> Result<AdmittedRequest> {
        let local = profile.resolve_request(model, &request)?;
        require_discovery(profile)?;
        let snapshot = self.load(profile)?.ok_or(Error::Unavailable(
            "no cached model discovery for this connection and credential",
        ))?;
        require_fresh(snapshot.fetched_at)?;
        let info =
            snapshot
                .models
                .into_iter()
                .find(|m| m.id == model)
                .ok_or(Error::Unavailable(
                    "selected model missing from discovery snapshot",
                ))?;
        let capabilities = info.admit(local)?;
        let structured_outputs = info.facets.parameter("structured_outputs");
        if request.schema_protocol.is_some() && structured_outputs == Some(false) {
            return Err(Error::Unavailable("selected model rejects strict schemas"));
        }
        Ok(AdmittedRequest {
            request,
            structured_outputs,
            model: info.id,
            destination: destination_fingerprint(profile)?,
            token_field: profile.token_field,
            credential: CredentialCheck::new(&snapshot.salt_hex, snapshot.credential_tag)?,
            fetched_at: snapshot.fetched_at,
            local,
            capabilities,
        })
    }
}

fn require_discovery(profile: &Profile) -> Result<()> {
    if profile.discovery_mode() == DiscoveryMode::Manual
        || profile.adapter().endpoint.catalog == CatalogRoute::Manual
    {
        return Err(Error::Denied(
            "manual discovery disables snapshot selection",
        ));
    }
    Ok(())
}

fn require_fresh(at: u64) -> Result<()> {
    if !fresh_at(at, now()?) {
        return Err(Error::Unavailable(
            "model discovery snapshot is stale or future-dated",
        ));
    }
    Ok(())
}

impl ModelInfo {
    pub(crate) fn admit(&self, mut contract: ModelContract) -> Result<Capabilities> {
        if self.lifecycle.as_deref() == Some("retired") {
            return Err(Error::Unavailable("selected model is retired"));
        }
        for modalities in [
            &self.facets.input_modalities,
            &self.facets.output_modalities,
        ]
        .into_iter()
        .flatten()
        {
            if !modalities.iter().any(|kind| kind == "text") {
                return Err(Error::Unavailable(
                    "selected model lacks text input or output",
                ));
            }
        }
        // Opt-in evidence can only narrow the local contract, not override it.
        contract.capabilities = contract
            .capabilities
            .constrain(self.observed_capabilities());
        contract.check_generation(self.output_tokens)?;
        self.facets.check_request(contract)?;
        Ok(contract.capabilities)
    }
}

impl super::ModelFacets {
    fn check_request(&self, contract: ModelContract) -> Result<()> {
        if contract.max_tokens.is_some() && self.parameter("max_tokens") == Some(false) {
            return Err(Error::Unavailable("selected model rejects max_tokens"));
        }
        if contract.temperature.is_some() && self.parameter("temperature") == Some(false) {
            return Err(Error::Unavailable("selected model rejects temperature"));
        }
        if matches!(contract.options, Some(Responses { .. }))
            && self.parameter("verbosity") == Some(false)
        {
            return Err(Error::Unavailable("selected model rejects verbosity"));
        }
        let details = self.reasoning.as_ref();
        let effort = contract.wire_effort();
        if let Some(reasoning) = details {
            reasoning.check_request(contract, effort)?;
        }
        if self.parameter("reasoning") != Some(false) {
            return Ok(());
        }
        // A more specific claim covers only that control, not all reasoning.
        let supported = match contract.options {
            Some(Openrouter {
                reasoning: RouterReasoning::MaxTokens(_),
            }) => details.is_some_and(|r| r.supports_max_tokens == Some(true)),
            Some(Openrouter {
                reasoning: RouterReasoning::Enabled,
            }) => false,
            // An explicitly empty list excludes native switches, not inferred defaults.
            _ if contract.protocol == Protocol::Ollama
                || matches!(
                    contract.options,
                    Some(Deepseek { effort: None, .. } | Gemini { .. })
                ) =>
            {
                !matches!(self.supported_parameters.as_deref(), Some([]))
            }
            _ if effort.is_some() => {
                self.parameter("reasoning_effort") == Some(true)
                    || details.is_some_and(|r| r.supported_efforts.is_some())
            }
            _ => true,
        };
        if !supported {
            return Err(Error::Unavailable(
                "selected model rejects reasoning control",
            ));
        }
        Ok(())
    }
}

impl super::ReasoningInfo {
    fn check_request(
        &self,
        contract: ModelContract,
        effort: Option<ReasoningEffort>,
    ) -> Result<()> {
        let mandatory = self.mandatory == Some(true);
        if mandatory && contract.thinking == Some(false) {
            return Err(Error::Unavailable("selected model requires reasoning"));
        }
        // Neither an inferred Gemini default nor deterministic text's off
        // requirement sends a switch that can override a default-on model.
        let gemini_default =
            contract.protocol == Protocol::Gemini && contract.options.is_none() && effort.is_none();
        if (contract.thinking.is_none()
            || gemini_default
            || contract.dialect == Dialect::DeterministicText)
            && (mandatory || self.default_enabled == Some(true))
            && (contract.capabilities.thinking == Some(false)
                || contract.temperature_conflicts_with_thinking())
        {
            return Err(Error::Unavailable(
                "default model reasoning conflicts with request",
            ));
        }
        if self.supports_max_tokens == Some(false)
            && matches!(
                contract.options,
                Some(Openrouter {
                    reasoning: RouterReasoning::MaxTokens(_)
                })
            )
        {
            return Err(Error::Unavailable(
                "selected model rejects reasoning budgets",
            ));
        }
        if let (Some(level), Some(supported)) = (effort, &self.supported_efforts) {
            if !supported.iter().flatten().any(|s| s == level.api_value()) {
                return Err(Error::Unavailable(
                    "unsupported reasoning effort for selected model",
                ));
            }
        }
        Ok(())
    }
}

impl AdmittedRequest {
    pub fn fetched_at(&self) -> u64 {
        self.fetched_at
    }

    pub fn contract(&self) -> ModelContract {
        ModelContract {
            capabilities: self.capabilities,
            ..self.local
        }
    }

    pub(crate) fn from_turn(options: &TurnOptions) -> Option<&Self> {
        options.generation::<Self>().ok().flatten()
    }

    pub(crate) fn revalidate(
        &self,
        profile: &Profile,
        model: &str,
        local: ModelContract,
    ) -> Result<ModelContract> {
        require_discovery(profile)?;
        if self.model != model
            || self.local != local
            || self.token_field != profile.token_field
            || self.destination != destination_fingerprint(profile)?
        {
            return Err(Error::Denied("model snapshot does not match this request"));
        }
        require_fresh(self.fetched_at)?;
        Ok(self.contract())
    }

    // Check the actual HTTP key, not a second resolution of its reference.
    #[cfg(feature = "http")]
    pub(crate) fn check_dispatch(&self, key: Option<&str>) -> Result<()> {
        require_fresh(self.fetched_at)?;
        if !self.credential.matches(key) {
            return Err(Error::Denied("model snapshot credential changed"));
        }
        Ok(())
    }
}
