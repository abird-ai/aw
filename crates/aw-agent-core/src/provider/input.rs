//! Caller-owned input to a single model Turn; bytes stay out of text history.
use super::{target::ModelFacts, TurnOptions};
use crate::{limits::MAX_PROMPT_BYTES, Error, Message, PromptMedia, Result, Role};
use std::borrow::Cow;

#[derive(Clone, Debug)]
pub enum PromptPart {
    Text(String),
    Media(PromptMedia),
}

impl PromptPart {
    fn media(&self) -> Option<&PromptMedia> {
        match self {
            Self::Media(media) => Some(media),
            Self::Text(_) => None,
        }
    }

    /// Hooks and later text history see the supplied text and the media type in order.
    fn transcript_fragments(&self) -> [&str; 3] {
        match self {
            Self::Text(text) => ["", text, ""],
            Self::Media(media) => ["[attachment ", media.mime_type(), "]"],
        }
    }
}

impl TurnOptions {
    pub const MAX_INPUT_PARTS: usize = 32;
    pub const MAX_MEDIA_BYTES: usize = PromptMedia::MAX_BYTES;

    pub(crate) fn media(&self) -> impl Iterator<Item = &PromptMedia> {
        self.parts.iter().filter_map(PromptPart::media)
    }

    fn transcript_fragments(parts: &[PromptPart]) -> impl Iterator<Item = &str> {
        parts.iter().enumerate().flat_map(|(index, part)| {
            let separator = if index == 0 { "" } else { "\n" };
            std::iter::once(separator).chain(part.transcript_fragments())
        })
    }

    /// Canonical text visible to the Actor, context hooks, and later history.
    pub fn project_input_parts(parts: &[PromptPart]) -> String {
        Self::transcript_fragments(parts).collect()
    }

    pub(crate) fn matches_prompt_text(&self, text: &str) -> bool {
        Self::transcript_fragments(&self.parts)
            .try_fold(text, |rest, fragment| rest.strip_prefix(fragment))
            == Some("")
    }

    /// Locate the original user message after context hooks. Explicit ordered
    /// input can be dispatched only while its text projection still matches.
    pub fn projected_user_message<'a>(
        &self,
        turn_id: u64,
        messages: &'a [Message],
    ) -> Result<&'a Message> {
        let id = turn_id
            .checked_mul(1024)
            .ok_or(Error::Limit("prompt message ID overflow"))?;
        let mut matching = messages.iter().filter(|message| message.id == id);
        let message = matching
            .next()
            .filter(|message| message.role == Role::User && matching.next().is_none())
            .ok_or(Error::BeforeDispatch(
                "original media prompt is missing or ambiguous",
            ))?;
        if !self.parts.is_empty() && !self.matches_prompt_text(&message.content) {
            return Err(Error::BeforeDispatch(
                "ordered prompt text changed during context projection",
            ));
        }
        Ok(message)
    }

    pub(super) fn check_parts(&self, leading: &str) -> Result<()> {
        if self.image.is_some() && !self.parts.is_empty() {
            return Err(Error::Config(
                "choose ordered prompt parts or the single PNG input".into(),
            ));
        }
        Self::validate_ordered_parts(&self.parts, leading)
    }

    /// Validate a borrowed input sequence before admission or encoding.
    pub fn validate_ordered_parts(parts: &[PromptPart], leading: &str) -> Result<()> {
        Self::checked_prompt_bytes(parts, leading).map(drop)
    }

    pub(crate) fn checked_prompt_bytes(parts: &[PromptPart], leading: &str) -> Result<usize> {
        Self::check_sequence(parts.iter(), leading)
    }

    /// Also accepts a proposed splice, before any part changes ownership.
    pub(crate) fn check_sequence<'a>(
        parts: impl Iterator<Item = &'a PromptPart>,
        leading: &str,
    ) -> Result<usize> {
        let mut text_bytes = leading.len();
        let mut media_bytes = 0;
        let prefix = usize::from(!leading.is_empty());
        for (index, part) in parts.enumerate() {
            if index >= Self::MAX_INPUT_PARTS - prefix {
                return Err(Error::Limit("at most 32 input parts per Turn"));
            }
            if matches!(part, PromptPart::Text(text) if text.is_empty()) {
                return Err(Error::Config("an explicit text part is empty".into()));
            }
            if let Some(media) = part.media() {
                media_bytes += media.bytes().len();
                if media_bytes > Self::MAX_MEDIA_BYTES {
                    return Err(Error::Limit("prompt media exceed 32 MiB per Turn"));
                }
            }
            text_bytes = text_bytes.saturating_add(usize::from(index + prefix != 0));
            for fragment in part.transcript_fragments() {
                text_bytes = text_bytes.saturating_add(fragment.len());
            }
        }
        if text_bytes > MAX_PROMPT_BYTES {
            return Err(Error::Limit("prompt exceeds 128 KiB"));
        }
        Ok(text_bytes)
    }

    pub(crate) fn prepare_input(&self, leading: String) -> Result<(String, Cow<'_, Self>)> {
        if !self.has_input_parts() {
            return Ok((leading, Cow::Borrowed(self)));
        }
        self.check_parts(&leading)?;
        let mut options = Cow::Borrowed(self);
        if self.image.is_some() {
            let options = options.to_mut();
            if let Some(image) = options.image.take() {
                options.parts.push(PromptPart::Media(image.into()));
            }
        }
        if !leading.is_empty() {
            options.to_mut().parts.insert(0, PromptPart::Text(leading));
        }
        let prompt = Self::project_input_parts(&options.parts);
        Ok((prompt, options))
    }

    /// Check explicit local modality refusals without reading any credentials.
    pub fn check_model_input(&self, facts: &ModelFacts) -> Result<()> {
        if self.has_image() && facts.supports_image_input == Some(false) {
            return Err(Error::Unavailable(
                "selected model does not accept image input",
            ));
        }
        for media in self.media() {
            let mime = media.mime_type();
            if mime.starts_with("audio/") && facts.supports_audio_input == Some(false) {
                return Err(Error::Unavailable(
                    "selected model does not accept audio input",
                ));
            }
            if mime.starts_with("video/") && facts.supports_video_input == Some(false) {
                return Err(Error::Unavailable(
                    "selected model does not accept video input",
                ));
            }
        }
        Ok(())
    }
}
