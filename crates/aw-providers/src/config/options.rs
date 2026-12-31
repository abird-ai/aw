//! Local request contracts. No catalog, grant, secret or transport access.
use super::{Capabilities, Dialect, Profile, Protocol, ProviderKind, ReasoningEffort};
use crate::{Error, Result};
use aw_agent_core::provider::target::ModelFacts;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeepseekEffort {
    Low,
    High,
    Max,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "mode",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum RouterReasoning {
    Enabled,
    Disabled,
    Effort(ReasoningEffort),
    MaxTokens(u32),
}

impl RouterReasoning {
    /// Leave room for the answer without inventing a request limit.
    pub(crate) fn budget_fits(self, limit: Option<u64>) -> bool {
        match self {
            Self::MaxTokens(n) => n > 0 && limit.is_none_or(|max| u64::from(n) < max),
            _ => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verbosity {
    Low,
    Medium,
    High,
}

const MIN_MESSAGES_BUDGET: u32 = 1024;

/// Replaced as a unit at each scope; never merged into arbitrary payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum GenerationOptions {
    Anthropic {
        budget_tokens: u32,
    },
    Gemini {
        thinking_budget: i32,
    },
    Deepseek {
        thinking: bool,
        effort: Option<DeepseekEffort>,
    },
    Openrouter {
        reasoning: RouterReasoning,
    },
    Responses {
        verbosity: Verbosity,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum OptionSource {
    ProviderDefault,
    Connection,
    Model,
    Request,
}

/// What AW can encode for this selection. Unknown capability is not a grant.
/// Thinking includes known defaults, without synthesizing wire controls.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ModelContract {
    pub protocol: Protocol,
    pub dialect: Dialect,
    pub capabilities: Capabilities,
    pub compaction: Option<super::CompactionDefaults>,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f64>,
    pub options: Option<GenerationOptions>,
    pub option_source: OptionSource,
    pub reasoning_effort: Option<ReasoningEffort>,
    pub thinking: Option<bool>,
}

impl ModelContract {
    /// Include selected replay requirements, not just declared capabilities.
    pub fn model_facts(self) -> ModelFacts {
        ModelFacts {
            requires_tool_continuation: Some(self.requires_replay()),
            ..self.capabilities.model_facts()
        }
    }

    /// Only an encoded level is subject to a catalog effort list. Some
    /// adapters retain the preference but send a switch or nothing at all.
    pub(crate) fn wire_effort(self) -> Option<ReasoningEffort> {
        match self.options {
            Some(GenerationOptions::Deepseek { effort, .. }) => effort.map(|level| match level {
                DeepseekEffort::Low => ReasoningEffort::Low,
                DeepseekEffort::High => ReasoningEffort::High,
                DeepseekEffort::Max => ReasoningEffort::Max,
            }),
            Some(GenerationOptions::Openrouter { reasoning }) => match reasoning {
                RouterReasoning::Disabled => Some(ReasoningEffort::Instant),
                RouterReasoning::Effort(level) => Some(level),
                RouterReasoning::Enabled | RouterReasoning::MaxTokens(_) => None,
            },
            _ if self.dialect == Dialect::DeterministicText => None,
            _ => match self.protocol {
                Protocol::Ollama => None,
                Protocol::Messages => self
                    .reasoning_effort
                    .filter(|e| *e != ReasoningEffort::Instant),
                Protocol::Chat | Protocol::Gemini | Protocol::Responses => self.reasoning_effort,
            },
        }
    }

    pub(crate) fn check_generation(self, output_limit: Option<u64>) -> Result<Self> {
        if self.capabilities.thinking == Some(false) && self.thinking == Some(true) {
            return Err(Error::Unavailable(
                "active thinking unavailable on selected model",
            ));
        }
        // Local context applies even without discovery. A snapshot can
        // only narrow it or supply a separate output ceiling.
        let capacity = output_limit
            .into_iter()
            .chain(self.capabilities.context_tokens.map(u64::from))
            .min();
        if self
            .max_tokens
            .zip(capacity)
            .is_some_and(|(n, limit)| u64::from(n) > limit)
        {
            return Err(Error::Unavailable(
                "max_tokens exceeds selected model capacity",
            ));
        }
        if let Some(GenerationOptions::Openrouter { reasoning }) = self.options {
            if !reasoning.budget_fits(capacity) {
                return Err(Error::Unavailable(
                    "reasoning budget leaves no room for an answer",
                ));
            }
        }
        Ok(self)
    }

    pub(crate) fn temperature_conflicts_with_thinking(&self) -> bool {
        self.temperature.is_some() && !matches!(self.protocol, Protocol::Ollama | Protocol::Gemini)
    }

    pub(crate) fn requires_replay(self) -> bool {
        self.dialect == Dialect::Deepseek && self.thinking == Some(true)
    }
}

fn check_gemini_budget(model: Option<&str>, tokens: i32) -> Result<()> {
    let valid = match model {
        None => (-1..=32768).contains(&tokens),
        Some("gemini-2.5-pro") => tokens == -1 || (128..=32768).contains(&tokens),
        Some("gemini-2.5-flash") => (-1..=24576).contains(&tokens),
        Some("gemini-2.5-flash-lite") => {
            matches!(tokens, -1 | 0) || (512..=24576).contains(&tokens)
        }
        _ => false,
    };
    if !valid {
        return Err(Error::Config(
            "unsupported thinking budget for selected Gemini model".into(),
        ));
    }
    Ok(())
}

impl Protocol {
    // Core already checked the schema. Inspect only schema nodes, not property
    // names or enum values which may happen to look like assertions.
    pub(crate) fn check_schema_assertions(self, node: &serde_json::Value) -> Result<()> {
        let unsupported: &[&str] = match self {
            Self::Chat | Self::Responses => return Ok(()),
            Self::Gemini => &["minLength", "maxLength", "const", "pattern"],
            Self::Messages | Self::Ollama => &[
                "minLength",
                "maxLength",
                "const",
                "pattern",
                "minimum",
                "format",
            ],
        };
        if unsupported.iter().any(|&key| node.get(key).is_some()) {
            return Err(Error::Unavailable(
                "selected codec does not support this answer schema assertion",
            ));
        }
        if let Some(properties) = node["properties"].as_object() {
            for child in properties.values() {
                self.check_schema_assertions(child)?;
            }
        }
        if let Some(items) = node.get("items") {
            self.check_schema_assertions(items)?;
        }
        if let Some(choices) = node["anyOf"].as_array() {
            for child in choices {
                self.check_schema_assertions(child)?;
            }
        }
        Ok(())
    }
}

impl Profile {
    /// Skip only a valid saved budget. Incompatible recipes and conflicts
    /// within the same patch must still reach native validation.
    pub(super) fn inactive_budget(&self, patch: &super::ModelSettings, ceiling: u32) -> bool {
        if patch.reasoning_effort.is_some() || patch.temperature.is_some() {
            return false;
        }
        let budget = match patch.options {
            Some(GenerationOptions::Anthropic { budget_tokens })
                if self.kind.protocol() == Protocol::Messages
                    && (MIN_MESSAGES_BUDGET..u32::MAX).contains(&budget_tokens) =>
            {
                budget_tokens
            }
            Some(GenerationOptions::Openrouter {
                reasoning: RouterReasoning::MaxTokens(n),
            }) if self.kind.protocol() == Protocol::Chat
                && self.adapter().dialect == Dialect::Openrouter =>
            {
                n
            }
            _ => return false,
        };
        budget >= ceiling && patch.max_tokens.is_none_or(|max| budget < max)
    }

    fn validate_controls(&self, controls: &super::policy::Controls) -> Result<()> {
        controls.check()?;
        let dialect = self.adapter().dialect;
        if !Dialect::for_api(self.kind).contains(&dialect) {
            return Err(Error::Config(
                "dialect incompatible with selected API".into(),
            ));
        }
        if self.oauth_connector.is_some()
            && !matches!(dialect, Dialect::Standard | Dialect::EncryptedResponses)
        {
            return Err(Error::Config("incompatible OAuth dialect".into()));
        }
        if controls.max_tokens == Some(0) {
            return Err(Error::Config("max_tokens must be positive".into()));
        }
        if controls
            .temperature
            .is_some_and(|v| !v.is_finite() || !(0.0..=2.0).contains(&v))
        {
            return Err(Error::Config(
                "temperature must be finite and between 0 and 2".into(),
            ));
        }
        if dialect == Dialect::DeterministicText
            && (controls
                .reasoning_effort
                .is_some_and(|e| e != ReasoningEffort::Instant)
                || controls.temperature.is_some_and(|t| t != 0.0))
        {
            return Err(Error::Config(
                "deterministic text requires zero temperature and no active reasoning".into(),
            ));
        }
        if self.kind != ProviderKind::Ollama && controls.think.is_some() {
            return Err(Error::Config(
                "think is supported only by the native Ollama adapter".into(),
            ));
        }
        if controls.think.is_some() && controls.reasoning_effort.is_some() {
            return Err(Error::Config(
                "configure either reasoning_effort or the legacy Ollama think flag, not both"
                    .into(),
            ));
        }
        if self.kind == ProviderKind::Anthropic && controls.temperature.is_some_and(|t| t > 1.0) {
            return Err(Error::Config(
                "Messages temperature must not exceed 1".into(),
            ));
        }
        if self.kind == ProviderKind::Gemini {
            if let Some(effort) = controls.reasoning_effort {
                if matches!(effort, ReasoningEffort::Xhigh | ReasoningEffort::Max) {
                    return Err(Error::Config(
                        "Gemini supports only explicitly native low/medium/high thinking; xhigh/max have no exact equivalent".into(),
                    ));
                }
            }
        }
        if self.kind == ProviderKind::Ollama
            && controls.reasoning_effort.is_some_and(|effort| {
                !matches!(effort, ReasoningEffort::Instant | ReasoningEffort::High)
            })
        {
            return Err(Error::Config(
                "native Ollama reasoning is boolean; use reasoning_effort='instant' or 'high'"
                    .into(),
            ));
        }
        if let Some(c) = controls.compaction {
            if c.keep_recent.is_some_and(|n| !(1..=64).contains(&n))
                || c.compact_threshold == Some(0)
            {
                return Err(Error::Config("invalid compaction limits".into()));
            }
            if c.method == Some(super::CompactMethod::InBand) && c.compact_threshold.is_none() {
                return Err(Error::Config(
                    "in-band compaction requires compact_threshold".into(),
                ));
            }
            if c.compact_threshold.is_some()
                && (dialect != Dialect::EncryptedResponses || self.oauth_connector.is_some())
            {
                return Err(Error::Config(
                    "compact_threshold needs stateless encrypted Responses".into(),
                ));
            }
        }
        Ok(())
    }

    pub(super) fn validate_options(&self) -> Result<()> {
        if self.model_options.len() > 128 {
            return Err(Error::Limit("at most 128 model option sets"));
        }
        if let Some(session) = self.session_policy() {
            session.validate_personal()?;
        }
        self.local_contract(None)?;
        for id in self.model_options.keys() {
            super::validate_model(id)?;
            self.local_contract(Some(id))?;
        }
        for (_, policy) in self.policies() {
            policy.validate()?;
            for id in policy.models.keys() {
                self.local_contract(Some(id))?;
            }
        }
        Ok(())
    }

    pub(crate) fn check_schema_protocol(&self, requested: Protocol) -> Result<()> {
        let adapter = self.adapter();
        if requested != adapter.protocol
            || !adapter.endpoint.strict_schema
            || !matches!(
                (adapter.protocol, adapter.dialect),
                (Protocol::Responses, _)
                    | (Protocol::Chat, Dialect::Standard | Dialect::Openrouter)
                    | (
                        Protocol::Messages | Protocol::Gemini | Protocol::Ollama,
                        Dialect::Standard
                    )
            )
        {
            return Err(Error::Unavailable(
                "strict schema protocol unavailable for this adapter",
            ));
        }
        Ok(())
    }

    pub fn resolve_model(&self, model: &str) -> Result<ModelContract> {
        self.check_model_selection(model)?;
        self.local_contract(Some(model))
    }

    /// Resolve one operation without mutating this profile or its Session.
    pub fn resolve_request(
        &self,
        model: &str,
        request: &super::RequestOptions,
    ) -> Result<ModelContract> {
        self.generation_contract(model, Some(request))
    }

    pub(crate) fn generation_contract(
        &self,
        model: &str,
        request: Option<&super::RequestOptions>,
    ) -> Result<ModelContract> {
        let oauth = self.oauth_connector.is_some();
        if request.is_some() && oauth {
            return Err(Error::Unavailable(
                "generation overrides are unavailable for OAuth",
            ));
        }
        self.check_model_selection(model)?;
        let controls = self.request_controls(Some(model), request, false)?;
        let contract = self.contract(Some(model), request, &controls)?;
        self.inference_model(model)?;
        let mut contract = contract.check_generation(None)?;
        if oauth {
            // The ChatGPT plan accepts a stateless Responses subset. Project
            // after resolution so policy cannot restore unsupported fields.
            if controls.requires_tuning() {
                return Err(Error::Unavailable(
                    "OAuth Responses cannot enforce max_tokens or temperature",
                ));
            }
            contract.max_tokens = None;
            contract.temperature = None;
        }
        Ok(contract)
    }

    fn check_model_selection(&self, model: &str) -> Result<()> {
        super::validate_model(model)?;
        if !self.model_allowed(model) {
            return Err(Error::Denied("model excluded by active policy"));
        }
        Ok(())
    }

    fn local_contract(&self, model: Option<&str>) -> Result<ModelContract> {
        self.contract(model, None, &self.controls(model, Capabilities::default()))
    }

    fn contract(
        &self,
        model: Option<&str>,
        request: Option<&super::RequestOptions>,
        controls: &super::policy::Controls,
    ) -> Result<ModelContract> {
        self.validate_controls(controls)?;
        let adapter = self.adapter();
        let dialect = adapter.dialect;
        let protocol = adapter.protocol;
        let option_source = if request.is_some_and(|r| {
            r.options.is_some() || (controls.options.is_none() && r.reasoning_effort.is_some())
        }) {
            OptionSource::Request
        } else {
            controls.option_source()
        };
        let max_tokens = controls
            .max_tokens
            .or((protocol == Protocol::Messages).then_some(4096));
        let mut options = controls.options;
        let mut effort = controls.reasoning_effort;
        let mut thinking = controls
            .think
            .or_else(|| effort.map(|e| e != ReasoningEffort::Instant));
        let gemini_model = model.map(|id| id.strip_prefix("models/").unwrap_or(id));
        if protocol == Protocol::Gemini && effort.is_some() && options.is_none() {
            if effort == Some(ReasoningEffort::Instant) {
                effort = None;
                options = Some(GenerationOptions::Gemini { thinking_budget: 0 });
            } else if gemini_model.is_some_and(|id| id.starts_with("gemini-2.5-")) {
                return Err(Error::Config(
                    "Gemini 2.5 requires a thinking budget, not an effort level".into(),
                ));
            } else if matches!(gemini_model, Some("gemini-3-pro-preview" | "gemini-3-pro"))
                && effort == Some(ReasoningEffort::Medium)
            {
                return Err(Error::Config(
                    "Gemini 3 Pro supports low or high thinking".into(),
                ));
            }
        }
        if matches!(dialect, Dialect::Deepseek | Dialect::Openrouter) && protocol == Protocol::Chat
        {
            if let Some(level) = effort.take() {
                if options.is_some() {
                    return Err(Error::Config(
                        "choose native thinking controls or reasoning_effort, not both".into(),
                    ));
                }
                options = Some(if dialect == Dialect::Deepseek {
                    GenerationOptions::Deepseek {
                        thinking: level != ReasoningEffort::Instant,
                        effort: match level {
                            ReasoningEffort::Instant => None,
                            ReasoningEffort::Low => Some(DeepseekEffort::Low),
                            ReasoningEffort::High => Some(DeepseekEffort::High),
                            ReasoningEffort::Max => Some(DeepseekEffort::Max),
                            _ => {
                                return Err(Error::Config(
                                    "DeepSeek supports instant, low, high or max".into(),
                                ))
                            }
                        },
                    }
                } else {
                    GenerationOptions::Openrouter {
                        reasoning: if level == ReasoningEffort::Instant {
                            RouterReasoning::Disabled
                        } else {
                            RouterReasoning::Effort(level)
                        },
                    }
                });
            }
        }
        match options {
            Some(GenerationOptions::Anthropic { budget_tokens })
                if protocol == Protocol::Messages =>
            {
                if effort.is_some()
                    || budget_tokens < MIN_MESSAGES_BUDGET
                    || max_tokens.is_none_or(|max| budget_tokens >= max)
                {
                    return Err(Error::Config(
                        "Messages thinking requires 1024 or more tokens below max_tokens and no reasoning_effort".into(),
                    ));
                }
                thinking = Some(true);
            }
            Some(GenerationOptions::Gemini { thinking_budget }) if protocol == Protocol::Gemini => {
                if effort.is_some() {
                    return Err(Error::Config(
                        "choose a Gemini thinking budget or reasoning_effort, not both".into(),
                    ));
                }
                check_gemini_budget(gemini_model, thinking_budget)?;
                thinking = Some(thinking_budget != 0);
            }
            Some(GenerationOptions::Deepseek {
                thinking: on,
                effort,
            }) if dialect == Dialect::Deepseek => {
                if !on && effort.is_some() {
                    return Err(Error::Config(
                        "disabled DeepSeek thinking cannot have an effort".into(),
                    ));
                }
                thinking = Some(on);
            }
            Some(GenerationOptions::Openrouter { reasoning })
                if dialect == Dialect::Openrouter && protocol == Protocol::Chat =>
            {
                if !reasoning.budget_fits(max_tokens.map(u64::from)) {
                    return Err(Error::Config(
                        "reasoning budget must be positive and below max_tokens".into(),
                    ));
                }
                if matches!(
                    reasoning,
                    RouterReasoning::Effort(ReasoningEffort::Instant | ReasoningEffort::Max)
                ) {
                    return Err(Error::Config(
                        "use disabled or a supported OpenRouter reasoning effort".into(),
                    ));
                }
                thinking = Some(reasoning != RouterReasoning::Disabled);
            }
            Some(GenerationOptions::Responses { .. })
                if protocol == Protocol::Responses && self.oauth_connector.is_none() => {}
            Some(_) => {
                return Err(Error::Config(
                    "native options incompatible with selected API, dialect or account".into(),
                ))
            }
            None if protocol == Protocol::Gemini && effort.is_none() => {
                // Omission (including a reset) restores the native model default.
                thinking = match gemini_model {
                    Some(
                        "gemini-2.5-pro"
                        | "gemini-2.5-flash"
                        | "gemini-3-pro"
                        | "gemini-3-pro-preview"
                        | "gemini-3-flash-preview",
                    ) => Some(true),
                    Some("gemini-2.5-flash-lite") => Some(false),
                    _ => None,
                };
            }
            None if dialect == Dialect::Deepseek => thinking = Some(true),
            None if protocol == Protocol::Ollama || dialect == Dialect::DeterministicText => {
                thinking = Some(thinking.unwrap_or(false));
            }
            None => {}
        }
        let contract = ModelContract {
            protocol,
            dialect,
            max_tokens,
            temperature: if dialect == Dialect::DeterministicText {
                Some(0.0)
            } else {
                controls.temperature
            },
            capabilities: controls.capabilities,
            compaction: controls.compaction,
            options,
            option_source,
            reasoning_effort: effort,
            thinking,
        };
        if thinking == Some(true) && contract.temperature_conflicts_with_thinking() {
            return Err(Error::Config(
                "temperature conflicts with active thinking".into(),
            ));
        }
        Ok(contract)
    }
}
