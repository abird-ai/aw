//! Local, side-effect-free resolution for a selected HTTP model.
//! A declaration is not a model grant. No file, credential or live catalog reads.
use super::{Dialect, Profile, PromptFormat, Protocol, ToolSupport};
use crate::{Error, Result};
use aw_agent_core::provider::target::{ModelFacts, ModelPin};
use serde::{Deserialize, Serialize};

/// Sparse declarations. An explicit refusal is a ceiling, not a default
/// another layer can turn back on. An absent field means no information.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Capabilities {
    pub tools: Option<bool>,
    pub image_input: Option<bool>,
    pub audio_input: Option<bool>,
    pub video_input: Option<bool>,
    pub thinking: Option<bool>,
    pub context_tokens: Option<u32>,
}

impl Capabilities {
    pub(super) fn empty(&self) -> bool {
        *self == Self::default()
    }

    pub(super) fn validate(&self) -> Result<()> {
        if self
            .context_tokens
            .is_some_and(|n| !(1..=1_000_000_000).contains(&n))
        {
            return Err(Error::Config(
                "context_tokens outside supported range".into(),
            ));
        }
        Ok(())
    }

    /// Preferences may correct observations, but never an enforced limit.
    pub(super) fn overlay(self, next: Self) -> Self {
        Self {
            tools: next.tools.or(self.tools),
            image_input: next.image_input.or(self.image_input),
            audio_input: next.audio_input.or(self.audio_input),
            video_input: next.video_input.or(self.video_input),
            thinking: next.thinking.or(self.thinking),
            context_tokens: next.context_tokens.or(self.context_tokens),
        }
    }

    /// Combine independent constraints, not last-writer-wins configuration.
    pub fn constrain(self, other: Self) -> Self {
        fn intersect<T: Ord>(a: Option<T>, b: Option<T>) -> Option<T> {
            match (a, b) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }
        }
        Self {
            tools: intersect(self.tools, other.tools),
            image_input: intersect(self.image_input, other.image_input),
            audio_input: intersect(self.audio_input, other.audio_input),
            video_input: intersect(self.video_input, other.video_input),
            thinking: intersect(self.thinking, other.thinking),
            context_tokens: intersect(self.context_tokens, other.context_tokens),
        }
    }

    pub fn model_facts(self) -> ModelFacts {
        ModelFacts {
            pin: ModelPin::AliasOnly,
            supports_tools: self.tools,
            supports_image_input: self.image_input,
            supports_audio_input: self.audio_input,
            supports_video_input: self.video_input,
            context_tokens: self.context_tokens,
            ..Default::default()
        }
    }
}

impl Profile {
    /// What the installed adapter can rule out. An encoder cannot establish
    /// that a particular remote model actually accepts the encoded input.
    pub(super) fn adapter_limits(&self) -> Capabilities {
        let adapter = self.adapter();
        let media = cfg!(feature = "prompt-image")
            && self.oauth_connector.is_none()
            && adapter.prompt != PromptFormat::TextOnly;
        let av = media && cfg!(feature = "prompt-media");
        let router = adapter.dialect == Dialect::Openrouter;
        let audio = router || matches!(adapter.protocol, Protocol::Chat | Protocol::Gemini);
        let video = router || adapter.protocol == Protocol::Gemini;
        Capabilities {
            tools: (adapter.tools == ToolSupport::Disabled).then_some(false),
            image_input: (!media).then_some(false),
            audio_input: (!(av && audio)).then_some(false),
            video_input: (!(av && video)).then_some(false),
            thinking: (adapter.dialect == Dialect::DeterministicText).then_some(false),
            context_tokens: None,
        }
        .constrain(self.capabilities)
    }

    pub fn connection_capabilities(&self) -> Capabilities {
        self.controls(None, Capabilities::default()).capabilities
    }

    pub fn resolve_capabilities(&self, model: &str) -> Capabilities {
        self.project_capabilities(model, Capabilities::default())
    }

    pub(super) fn validate_capabilities(&self) -> Result<()> {
        self.capabilities.validate()?;
        if self.model_capabilities.len() > 128 {
            return Err(Error::Limit("at most 128 model capability declarations"));
        }
        for (name, caps) in &self.model_capabilities {
            super::validate_model(name)?;
            caps.validate()?;
        }
        Ok(())
    }
}
