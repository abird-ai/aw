//! Authored content. Delivery, attachment grants and execution are separate.
#[cfg(feature = "prompt-image")]
pub use crate::PromptPart as InputPart;
use crate::{Error, Generate, Result};
use serde::{Deserialize, Serialize};
#[cfg(not(feature = "prompt-image"))]
pub enum InputPart {
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Intent {
    Followup { after: Option<u64> },
    Steer { turn: u64 },
    Interrupt { turn: u64 },
}

/// Ordered intent only. No serialization of private media or backwards
/// projection of controls into ordinary prompts.
pub struct Input {
    intent: Intent,
    parts: Vec<InputPart>,
}
impl Input {
    pub fn new(intent: Intent, first: InputPart) -> Self {
        Self {
            intent,
            parts: vec![first],
        }
    }
    pub fn follow_up(text: impl Into<String>) -> Self {
        Self::new(
            Intent::Followup { after: None },
            InputPart::Text(text.into()),
        )
    }
    pub fn steer(turn: u64, text: impl Into<String>) -> Self {
        Self::new(Intent::Steer { turn }, InputPart::Text(text.into()))
    }
    pub fn interrupt(turn: u64, text: impl Into<String>) -> Self {
        Self::new(Intent::Interrupt { turn }, InputPart::Text(text.into()))
    }
    pub fn intent(&self) -> &Intent {
        &self.intent
    }
    pub fn parts(&self) -> &[InputPart] {
        &self.parts
    }
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.parts.push(InputPart::Text(text.into()));
        self
    }
    #[cfg(feature = "prompt-image")]
    pub fn attach(mut self, media: crate::PromptMedia) -> Self {
        self.parts.push(InputPart::Media(media));
        self
    }
    /// Text-only owners must refuse, never silently strip or concatenate parts.
    pub fn into_text(mut self) -> Result<(Intent, String)> {
        if self.parts.len() == 1 {
            if let Some(InputPart::Text(text)) = self.parts.pop() {
                return Ok((self.intent, text));
            }
        }
        Err(Error::Unavailable("this owner requires one text part"))
    }
    pub fn into_generate<'a>(self) -> Result<Generate<'a>> {
        if !matches!(self.intent, Intent::Followup { after: None }) {
            return Err(Error::Denied(
                "targeted Input requires its original Session",
            ));
        }
        #[cfg(feature = "prompt-image")]
        if !matches!(self.parts.as_slice(), [InputPart::Text(_)]) {
            return Generate::ordered(self.parts);
        }
        Ok(Generate::text(self.into_text()?.1))
    }
}
