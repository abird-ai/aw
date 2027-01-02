//! Authored content. Delivery, attachment grants and execution are separate.
#[cfg(feature = "prompt-image")]
pub use crate::PromptPart as InputPart;
use crate::{limits::MAX_PROMPT_BYTES, Error, Generate, Result};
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
    /// Adopt an existing ordered sequence without copying attachment bytes.
    pub fn from_parts(intent: Intent, parts: Vec<InputPart>) -> Result<Self> {
        if parts.is_empty() {
            return Err(Error::Denied("empty Input"));
        }
        Ok(Self { intent, parts })
    }

    /// For an immediate Actor submission: bind the original parts and derive
    /// the matching Message payload. The owner still authorizes the claim.
    pub fn bind_immediate(self, options: &mut crate::TurnOptions) -> Result<String> {
        self.require_untargeted()?;
        if options.has_input_parts() || options.is_live() {
            return Err(Error::Conflict("Input already bound"));
        }
        options.validate_input_parts()?;
        self.validate()?;
        #[cfg(feature = "prompt-image")]
        if !matches!(self.parts.as_slice(), [InputPart::Text(_)]) {
            let prompt = crate::TurnOptions::project_input_parts(&self.parts);
            options.parts = self.parts;
            return Ok(prompt);
        }
        Ok(self.into_text()?.1)
    }

    /// Local content bounds only. The delivery owner checks intent, custody and grants.
    pub fn validate(&self) -> Result<()> {
        self.checked_prompt_bytes().map(drop)
    }

    fn checked_prompt_bytes(&self) -> Result<usize> {
        #[cfg(feature = "prompt-image")]
        return crate::TurnOptions::checked_prompt_bytes(&self.parts, "");
        #[cfg(not(feature = "prompt-image"))]
        match self.parts.as_slice() {
            [InputPart::Text(text)] if (1..=MAX_PROMPT_BYTES).contains(&text.len()) => {
                Ok(text.len())
            }
            [InputPart::Text(_)] => Err(Error::Limit("empty or oversized prompt")),
            _ => Err(Error::Unavailable("ordered input is not enabled")),
        }
    }

    /// Replace occurrences in a working copy. An empty range inserts; an
    /// empty replacement removes. Check the complete result before mutation.
    #[cfg(feature = "prompt-image")]
    pub fn replace_parts(
        &mut self,
        range: std::ops::Range<usize>,
        replacement: Vec<InputPart>,
    ) -> Result<()> {
        if self.parts.get(range.clone()).is_none() {
            return Err(Error::Conflict("invalid Input part range"));
        }
        if range.len() == self.parts.len() && replacement.is_empty() {
            return Err(Error::Denied("empty Input"));
        }
        let proposed = self.parts[..range.start]
            .iter()
            .chain(&replacement)
            .chain(&self.parts[range.end..]);
        crate::TurnOptions::check_sequence(proposed, "")?;
        self.parts.splice(range, replacement);
        Ok(())
    }

    /// Move one occurrence to its final index, without copying media bytes.
    #[cfg(feature = "prompt-image")]
    pub fn move_part(&mut self, from: usize, to: usize) -> Result<()> {
        if from.max(to) >= self.parts.len() {
            return Err(Error::Conflict("invalid Input part index"));
        }
        if from < to {
            self.parts[from..=to].rotate_left(1);
        } else if from > to {
            self.parts[to..=from].rotate_right(1);
        }
        Ok(())
    }

    /// Apply a final edit (e.g. dictated words) to one UTF-8 byte range on
    /// this working copy. Never target another part or change its attachments.
    pub fn replace_text(
        &mut self,
        part: usize,
        range: std::ops::Range<usize>,
        replacement: &str,
    ) -> Result<()> {
        let total = self.checked_prompt_bytes()?;
        let Some(InputPart::Text(text)) = self.parts.get_mut(part) else {
            return Err(Error::Conflict("expected a text part"));
        };
        if text.get(range.clone()).is_none()
            || (range.len() == text.len() && replacement.is_empty())
        {
            return Err(Error::Conflict("invalid text edit"));
        }
        if replacement.len() > MAX_PROMPT_BYTES - total + range.len() {
            return Err(Error::Limit("prompt exceeds 128 KiB"));
        }
        text.replace_range(range, replacement);
        Ok(())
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
    fn require_untargeted(&self) -> Result<()> {
        if !matches!(self.intent, Intent::Followup { after: None }) {
            return Err(Error::Denied(
                "targeted Input requires its original Session",
            ));
        }
        Ok(())
    }
    pub fn into_generate<'a>(self) -> Result<Generate<'a>> {
        self.require_untargeted()?;
        #[cfg(feature = "prompt-image")]
        if !matches!(self.parts.as_slice(), [InputPart::Text(_)]) {
            return Generate::ordered(self.parts);
        }
        Ok(Generate::text(self.into_text()?.1))
    }
}

/// One application-fed utterance. Partials replace the current span;
/// confirmed spans are ordered from zero, including any separators.
/// No recognizer, capture, storage or dispatch. Drop to cancel.
#[derive(Default)]
pub struct Transcript {
    words: String,
    ends: Vec<usize>,
    failed: bool,
}

impl Transcript {
    pub fn caption(&self) -> &str {
        &self.words
    }

    /// Replace (or retract with "") the one unconfirmed overlay.
    pub fn partial(&mut self, index: usize, text: &str) -> Result<()> {
        self.update(index, text, false)
    }

    pub fn confirm(&mut self, index: usize, text: &str) -> Result<()> {
        self.update(index, text, true)
    }

    fn update(&mut self, index: usize, text: &str, final_span: bool) -> Result<()> {
        if self.failed {
            return Err(Error::Conflict("invalid transcript"));
        }
        self.failed = true;
        let start = self.ends.last().copied().unwrap_or(0);
        if let Some(&end) = self.ends.get(index) {
            let begin = if index == 0 { 0 } else { self.ends[index - 1] };
            if !final_span || &self.words[begin..end] != text {
                return Err(Error::Conflict("confirmed dictation changed"));
            }
        } else {
            if index != self.ends.len() {
                return Err(Error::Conflict("missing dictation span"));
            }
            if index >= 256 || text.len() > MAX_PROMPT_BYTES - start {
                return Err(Error::Limit("dictation exceeds prompt bounds"));
            }
            if (final_span && text.is_empty())
                || text
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
            {
                return Err(Error::Denied("invalid dictation span"));
            }
            self.words.truncate(start);
            self.words.push_str(text);
            if final_span {
                self.ends.push(self.words.len());
            }
        }
        self.failed = false;
        Ok(())
    }

    /// Return only confirmed words. A failed take, silence or leftover
    /// partial is not a prompt, approval or implicit request to submit.
    pub fn finish(self) -> Result<String> {
        if self.failed
            || self.words.trim().is_empty()
            || self.ends.last() != Some(&self.words.len())
        {
            return Err(Error::Conflict("incomplete dictation"));
        }
        Ok(self.words)
    }
}
