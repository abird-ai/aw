//! Bounded response requirements. Neither protocol evidence nor permission to send.
use super::{Answer, Content, ModelOutput, OutputSpec, Sink, StoredPart};
use crate::{
    limits,
    tool::{MAX_TOOL_ARGUMENT_BYTES, MAX_TOOL_CALLS_PER_ROUND},
    CallBatch, Error, Finish, ModelReply, ModelRequest, Result,
};
use aw_agent_kernel::turn::{valid_call_token, MAX_CALL_ID_BYTES, MAX_CALL_NAME_BYTES};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallLimits {
    pub max_calls: usize,
    /// Compact JSON per call. The decoder separately bounds input bytes.
    pub max_argument_bytes: usize,
}
impl Default for CallLimits {
    fn default() -> Self {
        Self {
            max_calls: MAX_TOOL_CALLS_PER_ROUND,
            max_argument_bytes: MAX_TOOL_ARGUMENT_BYTES,
        }
    }
}

#[derive(Default)]
pub struct CallSpec<'a> {
    names: Vec<&'a str>,
    used: Vec<&'a str>,
    limits: CallLimits,
}

fn tokens<'a>(
    values: impl IntoIterator<Item = &'a str>,
    count: usize,
    bytes: usize,
) -> Result<Vec<&'a str>> {
    let mut v = Vec::new();
    for item in values {
        if v.len() == count || !valid_call_token(item, bytes) {
            return Err(Error::Protocol("invalid response call token or count"));
        }
        v.push(item);
    }
    v.sort_unstable();
    if v.windows(2).any(|p| p[0] == p[1]) {
        return Err(Error::Protocol("duplicate response call token"));
    }
    Ok(v)
}

impl CallSpec<'_> {
    pub fn limits(&self) -> CallLimits {
        self.limits
    }
    pub fn offers(&self, name: &str) -> bool {
        self.names.binary_search(&name).is_ok()
    }
    pub fn used(&self, id: &str) -> bool {
        self.used.binary_search(&id).is_ok()
    }
    pub fn valid_id(id: &str) -> bool {
        valid_call_token(id, MAX_CALL_ID_BYTES)
    }
    pub fn valid_name(name: &str) -> bool {
        valid_call_token(name, MAX_CALL_NAME_BYTES)
    }
    pub fn check(&self, batch: &CallBatch) -> Result<()> {
        if batch.as_slice().len() > self.limits.max_calls {
            return Err(Error::Limit("response call count"));
        }
        for call in batch.as_slice() {
            if !self.offers(&call.name) || self.used(&call.id) {
                return Err(Error::Protocol("unoffered or repeated call"));
            }
        }
        if batch.largest_argument_bytes() > self.limits.max_argument_bytes {
            return Err(Error::Limit("response call arguments"));
        }
        Ok(())
    }
}

/// Immutable once projected from an actual request. Limits may only narrow.
pub struct ResponseSpec<'a> {
    model: &'a str,
    output: OutputSpec,
    bytes: usize,
    calls: CallSpec<'a>,
    bound: bool,
    #[cfg(feature = "structured-output")]
    schema: Option<&'a crate::OutputSchema>,
}

impl<'a> ModelRequest<'a> {
    pub fn response_spec(&self) -> Result<ResponseSpec<'a>> {
        crate::OrderedMessages::new(self.messages())?;
        let spec = ResponseSpec::new(self.model(), self.options().output)?;
        #[cfg(feature = "structured-output")]
        let spec = match &self.options().output_schema {
            Some(schema) => spec.with_schema(schema)?,
            None => spec,
        };
        spec.with_calls(
            self.tools().iter().map(|s| s.name.as_str()),
            self.messages()
                .iter()
                .flat_map(|m| m.tool_calls.iter().map(|c| c.id.as_str())),
        )
    }
}

impl<'a> ResponseSpec<'a> {
    pub fn new(model: &'a str, output: OutputSpec) -> Result<Self> {
        output.validate()?;
        if model.len() > 256 || model.trim().is_empty() || model.chars().any(char::is_control) {
            return Err(Error::Protocol("invalid response model"));
        }
        Ok(Self {
            model,
            output,
            bytes: limits::MAX_OUTPUT_BYTES,
            calls: CallSpec::default(),
            bound: false,
            #[cfg(feature = "structured-output")]
            schema: None,
        })
    }
    pub fn model(&self) -> &'a str {
        self.model
    }
    pub fn output(&self) -> OutputSpec {
        self.output
    }
    pub fn output_bytes(&self) -> usize {
        self.bytes
    }
    /// An answer-only request can still carry earlier Tool results.
    pub fn has_call_history(&self) -> bool {
        !self.calls.used.is_empty()
    }
    pub fn calls(&self) -> Option<&CallSpec<'a>> {
        (!self.calls.names.is_empty()).then_some(&self.calls)
    }
    #[cfg(feature = "structured-output")]
    pub fn schema(&self) -> Option<&'a crate::OutputSchema> {
        self.schema
    }
    pub fn schema_value(&self) -> Option<&serde_json::Value> {
        #[cfg(feature = "structured-output")]
        {
            self.schema.map(crate::OutputSchema::schema)
        }
        #[cfg(not(feature = "structured-output"))]
        {
            None
        }
    }
    #[cfg(feature = "structured-output")]
    pub fn with_schema(mut self, schema: &'a crate::OutputSchema) -> Result<Self> {
        if self.bound || self.schema.is_some() || !self.output.is_text() {
            return Err(Error::Conflict("cannot bind response schema"));
        }
        self.schema = Some(schema);
        Ok(self)
    }
    pub fn with_calls(
        mut self,
        offered: impl IntoIterator<Item = &'a str>,
        prior_ids: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self> {
        if self.bound {
            return Err(Error::Conflict("response offer already bound"));
        }
        self.calls.names = tokens(offered, 32, MAX_CALL_NAME_BYTES)?;
        self.calls.used = tokens(prior_ids, limits::MAX_MESSAGES, MAX_CALL_ID_BYTES)?;
        self.bound = true;
        Ok(self)
    }
    pub fn limit_calls(mut self, max: CallLimits) -> Result<Self> {
        let current = self.calls.limits;
        if !(1..=current.max_calls).contains(&max.max_calls)
            || !(2..=current.max_argument_bytes).contains(&max.max_argument_bytes)
        {
            return Err(Error::Limit("invalid response call limits"));
        }
        self.calls.limits = max;
        Ok(self)
    }
    pub fn limit_output(mut self, bytes: usize) -> Result<Self> {
        if !(1..=self.bytes).contains(&bytes) {
            return Err(Error::Limit("invalid response byte limit"));
        }
        self.bytes = bytes;
        Ok(self)
    }
    pub fn stage(&self) -> ResponseStage<'_> {
        ResponseStage {
            spec: self,
            writer: ModelOutput::writer(Sink::Private(String::new()), self.output, self.bytes),
        }
    }
}

/// A single decoded response, not a Turn or a payment decision.
#[derive(Debug)]
pub enum ModelResponse<R = ModelReply> {
    Reply(R),
    Rejected(RejectedProposal),
}

#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallFault {
    InvalidArguments,
    UnofferedFunction,
    InvalidId,
    TooManyCalls,
}

impl ModelResponse {
    pub fn into_reply(self) -> Result<ModelReply> {
        match self {
            Self::Reply(reply) => Ok(reply),
            Self::Rejected(_) => Err(Error::Protocol("unusable tool proposal")),
        }
    }
}

/// Structural evidence from a trusted decoder, never an executable subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RejectedProposal {
    count: usize,
    fault: CallFault,
}
impl RejectedProposal {
    pub fn new(count: usize, fault: CallFault) -> Result<Self> {
        if !(1..=MAX_TOOL_CALLS_PER_ROUND).contains(&count)
            || (count == 1 && fault == CallFault::TooManyCalls)
        {
            return Err(Error::Protocol("invalid rejected proposal count"));
        }
        Ok(Self { count, fault })
    }
    pub fn call_count(&self) -> usize {
        self.count
    }
    pub fn fault(&self) -> CallFault {
        self.fault
    }
}

#[must_use]
pub struct ResponseStage<'s> {
    spec: &'s ResponseSpec<'s>,
    writer: ModelOutput<'s>,
}
impl<'s> ResponseStage<'s> {
    pub fn writer(&mut self) -> &mut ModelOutput<'s> {
        &mut self.writer
    }
    pub fn settle(mut self, reply: Result<ModelReply>) -> Result<CapturedReply> {
        self.writer.finalize(&reply);
        if let Some(e) = self.writer.failure {
            return Err(e);
        }
        let reply = reply?;
        let Sink::Private(text) = self.writer.sink else {
            return Err(Error::Conflict("response writer replaced"));
        };
        let content = self.writer.content;
        let capture = match reply.finish() {
            Finish::Answer => {
                if !content.satisfies(self.spec.output) {
                    return Err(Error::Protocol("missing required response content"));
                }
                #[cfg(feature = "structured-output")]
                if let Some(schema) = self.spec.schema {
                    schema.parse_answer(&text)?;
                }
                Capture::Answer(text, content)
            }
            Finish::Calls(batch) => {
                if content.has_media() {
                    return Err(Error::Protocol("media in a tool round cannot be replayed"));
                }
                self.spec.calls.check(batch)?;
                // A private continuation may bind the exact original assistant
                // text. Do not silently break it or publish that text as progress.
                if reply.provider_context.is_some() && !text.is_empty() {
                    Capture::Continuation(text)
                } else {
                    Capture::None
                }
            }
            Finish::Refused | Finish::Incomplete => Capture::None,
        };
        Ok(CapturedReply { reply, capture })
    }

    pub fn finish(self, terminal: Result<ModelResponse>) -> Result<ModelResponse<CapturedReply>> {
        let reply = match terminal {
            Ok(ModelResponse::Rejected(r)) => {
                if let Some(e) = self.writer.failure {
                    return Err(e);
                }
                if self.writer.content.has_media()
                    || self.spec.calls().is_none()
                    || (r.count > self.spec.calls.limits.max_calls)
                        != (r.fault == CallFault::TooManyCalls)
                {
                    return Err(Error::Protocol("rejection contradicts response spec"));
                }
                #[cfg(feature = "prompt-image")]
                if self.writer.indexed.is_some() {
                    return Err(Error::Protocol("indexed output on rejected proposal"));
                }
                return Ok(ModelResponse::Rejected(r));
            }
            Ok(ModelResponse::Reply(r)) => Ok(r),
            Err(e) => Err(e),
        };
        self.settle(reply).map(ModelResponse::Reply)
    }
}

enum Capture {
    None,
    Answer(String, Content),
    Continuation(String),
}

pub struct CapturedReply {
    reply: ModelReply,
    capture: Capture,
}
impl CapturedReply {
    pub fn reply(&self) -> &ModelReply {
        &self.reply
    }
    pub fn answer(&self) -> Option<Answer<'_>> {
        match &self.capture {
            Capture::Answer(text, content) => Some(Answer {
                text,
                parts: &content.parts,
            }),
            _ => None,
        }
    }

    /// For an owner retaining private Tool history. Keep this assistant text
    /// with its original continuation, not in the public answer stream.
    pub fn into_call_parts(self) -> Result<(ModelReply, String)> {
        if !matches!(self.reply.finish(), Finish::Calls(_)) {
            return Err(Error::Protocol("expected a tool proposal"));
        }
        let text = match self.capture {
            Capture::Continuation(text) => text,
            _ => String::new(),
        };
        Ok((self.reply, text))
    }

    /// Deliberate publication of the selected answer only. A failed sink is terminal.
    /// Private calls bound to assistant text require [Self::into_call_parts] instead.
    pub fn forward(self, out: &mut ModelOutput<'_>) -> Result<ModelReply> {
        out.check()?;
        let (text, content) = match self.capture {
            Capture::None => return Ok(self.reply),
            Capture::Continuation(_) => {
                return Err(Error::Unavailable(
                    "cannot discard assistant text from private tool continuation",
                ))
            }
            Capture::Answer(text, content) => (text, content),
        };
        if content.parts.is_empty() {
            out.text(&text)?;
        }
        for part in content.parts {
            match part {
                StoredPart::Text(range) => {
                    out.text_boundary()?;
                    out.text(&text[range])?;
                }
                #[cfg(feature = "prompt-image")]
                StoredPart::Media(media) => out.media(media)?,
            }
        }
        Ok(self.reply)
    }
}
