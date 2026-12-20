//! Local request contracts. No catalog, grant, secret or transport access.
use super::{Capabilities, Dialect, Profile, Protocol, ProviderKind, ReasoningEffort};
use crate::{Error, Result};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verbosity {
    Low,
    Medium,
    High,
}

/// An exact model replaces a connection's entire native option set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum GenerationOptions {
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
}

/// What AW can encode for this selection. Unknown capability is not a grant.
/// The default DeepSeek mode is active even when the switch is omitted.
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
    pub(crate) fn requires_replay(self) -> bool {
        self.dialect == Dialect::Deepseek && self.thinking == Some(true)
    }
}

impl Profile {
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
        self.contract(None)?;
        for id in self.model_options.keys() {
            super::validate_model(id)?;
            self.contract(Some(id))?;
        }
        for (_, policy) in self.policies() {
            policy.validate()?;
            for id in policy.models.keys() {
                self.contract(Some(id))?;
            }
        }
        Ok(())
    }

    pub fn resolve_model(&self, model: &str) -> Result<ModelContract> {
        super::validate_model(model)?;
        if !self.model_allowed(model) {
            return Err(Error::Denied("model excluded by active policy"));
        }
        self.contract(Some(model))
    }

    fn contract(&self, model: Option<&str>) -> Result<ModelContract> {
        let controls = self.controls(model, Capabilities::default());
        self.validate_controls(&controls)?;
        let adapter = self.adapter();
        let dialect = adapter.dialect;
        let protocol = adapter.protocol;
        let option_source = controls.option_source();
        let mut options = controls.options;
        let mut effort = controls.reasoning_effort;
        let mut thinking = controls
            .think
            .or_else(|| effort.map(|e| e != ReasoningEffort::Instant));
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
                match reasoning {
                    RouterReasoning::MaxTokens(n)
                        if n == 0 || controls.max_tokens.is_some_and(|max| n >= max) =>
                    {
                        return Err(Error::Config(
                            "reasoning budget must be positive and below max_tokens".into(),
                        ));
                    }
                    RouterReasoning::Effort(ReasoningEffort::Instant | ReasoningEffort::Max) => {
                        return Err(Error::Config(
                            "use disabled or a supported OpenRouter reasoning effort".into(),
                        ));
                    }
                    _ => {}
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
            None if dialect == Dialect::Deepseek => thinking = Some(true),
            None if protocol == Protocol::Ollama || dialect == Dialect::DeterministicText => {
                thinking = Some(thinking.unwrap_or(false));
            }
            None => {}
        }
        if thinking == Some(true)
            && controls.temperature.is_some()
            && !matches!(protocol, Protocol::Ollama | Protocol::Gemini)
        {
            return Err(Error::Config(
                "temperature conflicts with active thinking".into(),
            ));
        }
        Ok(ModelContract {
            protocol,
            dialect,
            max_tokens: controls
                .max_tokens
                .or((protocol == Protocol::Messages).then_some(4096)),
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
        })
    }
}
