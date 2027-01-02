//! Finite generation. Media stays with the caller, never the text transcript.
use crate::{DeltaSink, Error, Outcome, ProviderSelection, Result, TurnOptions, TurnRecord};
#[cfg(feature = "prompt-image")]
use crate::{PromptMedia, PromptPart};
pub use aw_agent_kernel::message::ContentType;
#[cfg(feature = "prompt-image")]
mod indexed;
pub mod response;
#[cfg(feature = "prompt-image")]
pub use indexed::IndexedOutput;
use std::{borrow::Cow, ops::Range};

/// A borrowed, validated in-memory payload. No implicit fetch or replay.
#[cfg(feature = "prompt-image")]
#[derive(Clone, Copy, Debug)]
pub struct MediaRef<'a>(&'a PromptMedia);

#[cfg(feature = "prompt-image")]
impl<'a> MediaRef<'a> {
    pub fn kind(self) -> ContentType {
        // PromptMedia already checked the container tracks, not just the signature.
        Self::mime_kind(self.0.mime_type())
    }

    fn mime_kind(mime: &str) -> ContentType {
        match mime.split_once('/') {
            Some(("image", _)) => ContentType::Image,
            Some(("audio", _)) => ContentType::Audio,
            Some(("video", _)) => ContentType::Video,
            _ => ContentType::Binary,
        }
    }

    pub fn descriptor(self) -> &'a aw_tools::media::MediaDescriptor {
        self.0.descriptor()
    }

    pub fn bytes(self) -> &'a [u8] {
        self.0.bytes()
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Part<'a> {
    Text(&'a str),
    #[cfg(feature = "prompt-image")]
    Media(MediaRef<'a>),
}

impl<'a> Part<'a> {
    #[cfg(feature = "prompt-image")]
    pub fn media(media: &'a PromptMedia) -> Self {
        Self::Media(MediaRef(media))
    }

    pub fn kind(self) -> ContentType {
        match self {
            Self::Text(_) => ContentType::Text,
            #[cfg(feature = "prompt-image")]
            Self::Media(media) => media.kind(),
        }
    }
}

/// Allowed and required kinds, not a part count or an ordering constraint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputSpec {
    allowed: u8,
    required: u8,
}

fn bit(kind: ContentType) -> u8 {
    1 << kind as u8
}

fn kinds(types: impl IntoIterator<Item = ContentType>) -> u8 {
    types.into_iter().fold(0, |set, kind| set | bit(kind))
}

impl Default for OutputSpec {
    fn default() -> Self {
        Self::allow([ContentType::Text])
    }
}

impl OutputSpec {
    /// An empty set is rejected before admission, as is an unsupported format.
    pub fn allow(types: impl IntoIterator<Item = ContentType>) -> Self {
        Self {
            allowed: kinds(types),
            required: 0,
        }
    }

    pub fn require(mut self, types: impl IntoIterator<Item = ContentType>) -> Result<Self> {
        self.required = kinds(types);
        if self.allowed == 0 || self.required & !self.allowed != 0 {
            return Err(Error::Config("invalid required output kinds".into()));
        }
        Ok(self)
    }

    pub fn allows(self, kind: ContentType) -> bool {
        self.allowed & bit(kind) != 0
    }

    pub fn requires(self, kind: ContentType) -> bool {
        self.required & bit(kind) != 0
    }

    pub fn is_text(self) -> bool {
        self.allowed == bit(ContentType::Text)
    }

    pub fn validate(self) -> Result<()> {
        if self.allowed == 0 {
            return Err(Error::Config("at least one output kind is required".into()));
        }
        if self.allows(ContentType::Binary)
            || (!cfg!(feature = "prompt-image") && self.allows(ContentType::Image))
            || (!cfg!(feature = "prompt-media")
                && (self.allows(ContentType::Audio) || self.allows(ContentType::Video)))
        {
            return Err(Error::Unavailable("unsupported output format"));
        }
        Ok(())
    }
}

enum Input<'a> {
    Text(Cow<'a, str>),
    Parts(&'a [Part<'a>]),
}

/// One submission. Provider selection and delivery are not model settings.
pub struct Generate<'a> {
    input: Input<'a>,
    options: Cow<'a, TurnOptions>,
    pub(crate) selected: Option<&'a ProviderSelection>,
}

impl TurnOptions {
    /// SDK ingress for an existing options value. A nonempty prompt precedes its parts.
    pub fn generate<'a>(&'a self, prompt: &'a str) -> Generate<'a> {
        Generate {
            options: Cow::Borrowed(self),
            ..Generate::text(prompt)
        }
    }
}

impl<'a> Generate<'a> {
    pub fn text(text: impl Into<Cow<'a, str>>) -> Self {
        Self {
            input: Input::Text(text.into()),
            options: Cow::Owned(TurnOptions::default()),
            selected: None,
        }
    }

    #[cfg(feature = "prompt-image")]
    pub(crate) fn ordered(parts: Vec<PromptPart>) -> Result<Self> {
        TurnOptions::validate_ordered_parts(&parts, "")?;
        let mut request = Self::text("");
        request.options.to_mut().parts = parts;
        Ok(request)
    }

    pub fn new(parts: &'a [Part<'a>]) -> Self {
        Self {
            input: Input::Parts(parts),
            ..Self::text("")
        }
    }

    pub fn using(mut self, selected: &'a ProviderSelection) -> Self {
        self.selected = Some(selected);
        self
    }

    /// Provider-specific controls, checked against the selected model at preflight.
    pub fn settings(mut self, settings: impl Into<crate::GenerationSettings>) -> Self {
        self.options.to_mut().generation = Some(settings.into());
        self
    }

    pub fn output(mut self, spec: OutputSpec) -> Self {
        self.options.to_mut().output = spec;
        self
    }

    #[cfg(feature = "structured-output")]
    pub fn schema(mut self, schema: &crate::OutputSchema) -> Self {
        self.options.to_mut().output_schema = Some(schema.clone());
        self
    }

    pub(crate) fn prepare(self) -> Result<(String, Cow<'a, TurnOptions>)> {
        let prompt = match self.input {
            Input::Text(text) => text,
            Input::Parts([] | [Part::Text("")]) => {
                return Err(Error::Config("empty generation input".into()));
            }
            Input::Parts([Part::Text(text)]) => Cow::Borrowed(*text),
            #[cfg(feature = "prompt-image")]
            Input::Parts(parts) => {
                if parts.len() > TurnOptions::MAX_INPUT_PARTS {
                    return Err(Error::Limit("at most 32 input parts per Turn"));
                }
                let mut remaining = crate::limits::MAX_PROMPT_BYTES;
                let mut options = self.options;
                options.to_mut().parts = parts
                    .iter()
                    .map(|part| match *part {
                        Part::Text(text) => {
                            remaining = remaining
                                .checked_sub(text.len())
                                .ok_or(Error::Limit("prompt exceeds 128 KiB"))?;
                            Ok(PromptPart::Text(text.into()))
                        }
                        Part::Media(media) => Ok(PromptPart::Media(media.0.clone())),
                    })
                    .collect::<Result<_>>()?;
                return Ok((String::new(), options));
            }
            #[cfg(not(feature = "prompt-image"))]
            Input::Parts(_) => return Err(Error::Unavailable("ordered input is not enabled")),
        };
        if prompt.len() > crate::limits::MAX_PROMPT_BYTES {
            return Err(Error::Limit("prompt exceeds 128 KiB"));
        }
        Ok((prompt.into_owned(), self.options))
    }
}

#[derive(Debug)]
enum StoredPart {
    Text(Range<usize>),
    #[cfg(feature = "prompt-image")]
    Media(PromptMedia),
}

/// A Turn and, only on acceptance, the final round's ordered answer.
#[derive(Debug)]
pub struct Turn {
    pub(crate) record: TurnRecord,
    #[cfg(feature = "realtime")]
    pub(crate) playback: Option<crate::CancellationToken>,
    delegations: Vec<crate::Delegation>,
    parts: Vec<StoredPart>,
    #[cfg(feature = "structured-output")]
    pub(crate) schema: Option<crate::OutputSchema>,
    #[cfg(feature = "structured-output")]
    pub(crate) withheld_invalid: bool,
}

impl Turn {
    pub(crate) fn new(
        record: TurnRecord,
        content: Content,
        delegations: Vec<crate::Delegation>,
        _options: &TurnOptions,
        #[cfg(feature = "structured-output")] withheld_invalid: bool,
    ) -> Self {
        Self {
            record,
            delegations,
            parts: content.parts,
            #[cfg(feature = "realtime")]
            playback: None,
            #[cfg(feature = "structured-output")]
            schema: _options.output_schema.clone(),
            #[cfg(feature = "structured-output")]
            withheld_invalid,
        }
    }

    /// Direct specialist evidence, in admission order. Never reconstructed
    /// from the parent transcript or sent to the parent model.
    pub fn delegations(&self) -> &[crate::Delegation] {
        &self.delegations
    }

    /// Durable evidence. Contains neither generated media nor its original disclosure grant.
    pub fn record(&self) -> &TurnRecord {
        &self.record
    }

    /// Keep the text transcript and receipts, dropping any generated media.
    pub fn into_record(self) -> TurnRecord {
        self.record
    }

    /// Accepted final round only; never prior progress or a rejected proposal.
    pub fn answer(&self) -> Option<Answer<'_>> {
        if self.record.outcome != Outcome::Completed {
            return None;
        }
        Some(Answer {
            text: &self.record.context_messages.last()?.content,
            parts: &self.parts,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Answer<'a> {
    text: &'a str,
    parts: &'a [StoredPart],
}

impl<'a> Answer<'a> {
    /// The complete text answer, never a caption cut from mixed output.
    pub fn text(self) -> Option<&'a str> {
        self.parts
            .iter()
            .all(|part| matches!(part, StoredPart::Text(_)))
            .then_some(self.text)
    }

    pub fn parts(self) -> impl Iterator<Item = Part<'a>> {
        let text = self.text;
        self.parts
            .is_empty()
            .then_some(Part::Text(text))
            .into_iter()
            .chain(self.parts.iter().map(move |part| match part {
                StoredPart::Text(range) => Part::Text(&text[range.clone()]),
                #[cfg(feature = "prompt-image")]
                StoredPart::Media(media) => Part::media(media),
            }))
    }
}

/// Ranges refer to the final assistant message, never accumulated progress.
#[derive(Default)]
pub(crate) struct Content {
    parts: Vec<StoredPart>,
    seen: u8,
    text_bytes: usize,
    split: bool,
}

impl Content {
    pub(crate) fn is_empty(&self) -> bool {
        self.seen == 0
    }

    pub(crate) fn has_media(&self) -> bool {
        self.seen & !bit(ContentType::Text) != 0
    }

    pub(crate) fn satisfies(&self, spec: OutputSpec) -> bool {
        !self.is_empty() && self.seen & spec.required == spec.required
    }

    fn push(&mut self, part: StoredPart) -> Result<()> {
        if self.parts.is_empty() && self.text_bytes != 0 {
            self.parts.push(StoredPart::Text(0..self.text_bytes));
        }
        if self.parts.len() >= ModelOutput::MAX_PARTS {
            return Err(Error::Limit("too many output parts"));
        }
        self.parts.push(part);
        Ok(())
    }

    fn text(&mut self, bytes: usize) -> Result<()> {
        let end = self.text_bytes + bytes;
        if self.split {
            self.push(StoredPart::Text(self.text_bytes..end))?;
        } else if let Some(StoredPart::Text(range)) = self.parts.last_mut() {
            range.end = end;
        }
        self.split = false;
        self.text_bytes = end;
        self.seen |= bit(ContentType::Text);
        Ok(())
    }
}

enum Sink<'a> {
    Direct(&'a mut DeltaSink<'a>),
    Private(String),
}

/// Synchronous bounded writer for exactly one provider attempt. A failed write
/// poisons the attempt even if the provider ignores the returned error.
pub struct ModelOutput<'s> {
    sink: Sink<'s>,
    possible_dispatch: bool,
    spec: OutputSpec,
    remaining: usize,
    content: Content,
    failure: Option<Error>,
    #[cfg(feature = "prompt-image")]
    indexed: Option<Box<[indexed::Slot]>>,
}

impl<'s> ModelOutput<'s> {
    pub const MAX_PARTS: usize = 32;

    /// Direct callers have only a text destination.
    pub fn new(sink: &'s mut crate::DeltaSink<'_>) -> Self {
        Self::for_agent(sink, OutputSpec::default(), crate::limits::MAX_OUTPUT_BYTES)
    }

    pub(crate) fn for_agent(
        sink: &'s mut DeltaSink<'_>,
        spec: OutputSpec,
        remaining: usize,
    ) -> Self {
        Self::writer(Sink::Direct(sink), spec, remaining)
    }

    fn writer(sink: Sink<'s>, spec: OutputSpec, remaining: usize) -> Self {
        Self {
            sink,
            possible_dispatch: false,
            spec,
            remaining,
            content: Content::default(),
            failure: None,
            #[cfg(feature = "prompt-image")]
            indexed: None,
        }
    }

    /// A managed adapter may make several sends. Once any handoff could
    /// have happened, a later refusal cannot attest logical non-dispatch.
    pub fn note_possible_dispatch(&mut self) {
        self.possible_dispatch = true;
    }

    /// Remaining capacity of this attempt, not a new per-response allowance.
    pub fn remaining_bytes(&self) -> usize {
        // Reservations transfer to ordered writes at settlement, not at seal.
        #[cfg(feature = "prompt-image")]
        if let Some(slots) = &self.indexed {
            return self.remaining
                - slots
                    .iter()
                    .map(indexed::Slot::reserved_bytes)
                    .sum::<usize>();
        }
        self.remaining
    }

    pub fn output_spec(&self) -> OutputSpec {
        self.spec
    }

    pub fn check(&self) -> Result<()> {
        if self.failure.is_some() {
            Err(Error::Protocol("stream already rejected"))
        } else {
            Ok(())
        }
    }

    fn ordered(&mut self) -> Result<()> {
        self.check()?;
        #[cfg(feature = "prompt-image")]
        if self.indexed.is_some() {
            return record(
                &mut self.failure,
                Err(Error::Protocol("mixed output writer modes")),
            );
        }
        Ok(())
    }

    fn write(
        &mut self,
        kind: ContentType,
        bytes: usize,
        add: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<()> {
        self.ordered()?;
        let result = if !self.spec.allows(kind) {
            Err(Error::Protocol("unexpected output kind"))
        } else if bytes > self.remaining {
            Err(Error::Limit(if kind == ContentType::Text {
                "response text limit reached"
            } else {
                "response media limit reached"
            }))
        } else {
            self.remaining -= bytes;
            add(self)
        };
        record(&mut self.failure, result)
    }

    /// Consecutive deltas extend the current text part.
    pub fn text(&mut self, s: &str) -> Result<()> {
        if s.is_empty() {
            return self.check();
        }
        self.write(ContentType::Text, s.len(), |out| {
            out.content.text(s.len())?;
            match &mut out.sink {
                Sink::Direct(sink) => sink(s),
                Sink::Private(text) => {
                    text.push_str(s);
                    Ok(())
                }
            }
        })
    }

    /// Separate adjacent text parts without creating an empty part.
    pub fn text_boundary(&mut self) -> Result<()> {
        self.ordered()?;
        self.content.split = !self.content.is_empty();
        Ok(())
    }

    /// A complete, validated payload. No bytes pass through the text event port.
    #[cfg(feature = "prompt-image")]
    pub fn media(&mut self, media: aw_tools::media::PromptMedia) -> Result<()> {
        let kind = MediaRef(&media).kind();
        self.write(kind, media.bytes().len(), |out| {
            out.content.push(StoredPart::Media(media))?;
            out.content.seen |= bit(kind);
            out.content.split = true;
            Ok(())
        })
    }

    /// Recover the first writer or sink error after a direct invocation.
    /// Only the owner, not the provider borrowing the writer, can take it.
    pub fn into_result(self) -> Result<()> {
        self.failure.map_or(Ok(()), Err)
    }

    /// Finish a direct invocation. Save any reported usage first: a writer
    /// failure or contradictory terminal rejects the reply, not its cost.
    pub fn settle(self, reply: Result<crate::ModelReply>) -> Result<crate::ModelReply> {
        let (_, failure) = self.finish(&reply);
        failure.map_or(reply, Err)
    }

    /// Settle the terminal and writer together, before classifying retries.
    pub(crate) fn finish(mut self, reply: &Result<crate::ModelReply>) -> (Content, Option<Error>) {
        self.finalize(reply);
        (self.content, self.failure)
    }

    fn finalize(&mut self, reply: &Result<crate::ModelReply>) {
        let started = self.possible_dispatch || !self.content.is_empty();
        #[cfg(feature = "prompt-image")]
        let started = started || self.indexed.is_some();
        if started && matches!(reply, Err(Error::BeforeDispatch(_))) {
            self.failure.get_or_insert(Error::Protocol(
                "provider claimed non-dispatch after output",
            ));
        }
        #[cfg(feature = "prompt-image")]
        self.settle_indexed(reply);
    }
}

fn record(failure: &mut Option<Error>, result: Result<()>) -> Result<()> {
    result.map_err(|error| {
        // A sink cannot attest whether the provider dispatched a request.
        failure.get_or_insert(match error {
            Error::BeforeDispatch(_) => Error::Protocol("output callback claimed non-dispatch"),
            other => other,
        });
        Error::Protocol("stream callback rejected")
    })
}
