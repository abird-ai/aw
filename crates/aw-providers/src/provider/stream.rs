//! One decoder per invocation. Framing, timeouts and size limits are shared;
//! only the selected protocol may establish terminal success.
#[cfg(feature = "http")]
use super::ModelReply;
use super::{
    anthropic,
    codec::{ModelResponse, ResponseSpec},
    compaction::Capture,
    decode::{Decoded, OllamaDecoder, OpenAiDecoder, ResponsesDecoder},
    framing::{Lines, Sse},
    gemini, DeltaSink,
};
use crate::{
    config::{Adapter, Profile, Protocol},
    metering::Observation,
    Error, Result,
};
#[cfg(feature = "http")]
use futures_util::StreamExt;
#[cfg(feature = "http")]
use std::time::Duration;

pub(super) const MAX_WIRE_BYTES: usize = 32 * 1024 * 1024;

pub(super) enum Decoder {
    Chat(OpenAiDecoder),
    Responses(ResponsesDecoder),
    Messages(anthropic::Decoder),
    Gemini(gemini::Decoder),
    Ollama(OllamaDecoder),
}

impl Decoder {
    pub(super) fn new(
        adapter: Adapter,
        profile: &Profile,
        model: &str,
        tools: bool,
        structured: bool,
    ) -> Self {
        match adapter.protocol {
            Protocol::Chat => {
                let mut decoder = OpenAiDecoder::for_chat(tools, adapter.dialect);
                decoder.structured_answer = structured;
                Self::Chat(decoder)
            }
            Protocol::Responses => {
                let mut decoder = ResponsesDecoder::with_tools(tools);
                decoder.structured_answer = structured;
                Self::Responses(decoder)
            }
            Protocol::Messages => {
                let mut decoder = anthropic::Decoder::new(tools, model, profile);
                decoder.structured_answer = structured;
                Self::Messages(decoder)
            }
            Protocol::Gemini => {
                let mut decoder = gemini::Decoder::new(tools, model, profile);
                decoder.structured_answer = structured;
                Self::Gemini(decoder)
            }
            Protocol::Ollama => {
                let mut decoder = OllamaDecoder::with_tools(tools);
                decoder.structured_answer = structured;
                Self::Ollama(decoder)
            }
        }
    }

    fn line(
        &mut self,
        sse: &mut Sse,
        line: &str,
        observation: Option<&mut Observation>,
        capture: Option<&mut Capture>,
    ) -> Result<Decoded> {
        if let Self::Ollama(d) = self {
            return d.line_observed(line, observation);
        }
        if let Self::Chat(d) = self {
            d.check_sse_line(line)?;
        }
        let Some(event) = sse.line(line)? else {
            return Ok(Decoded::default());
        };
        match self {
            Self::Chat(d) => d.event_observed(&event, observation),
            Self::Responses(d) => d.event_captured(&event, observation, capture),
            Self::Messages(d) => d.event_observed(&event, observation),
            Self::Gemini(d) => d.event_observed(&event, observation),
            Self::Ollama(_) => unreachable!("NDJSON handled before SSE framing"),
        }
    }

    fn finish(self, spec: Option<&ResponseSpec<'_>>) -> Result<ModelResponse> {
        match self {
            Self::Chat(d) => return d.finish_response(spec),
            Self::Responses(d) => d.finish(),
            Self::Messages(d) => d.finish(),
            Self::Gemini(d) => d.finish(),
            Self::Ollama(d) => d.finish(),
        }
        .map(ModelResponse::Reply)
    }

    #[cfg(feature = "http")]
    pub(super) async fn read(
        self,
        response: reqwest::Response,
        idle: Duration,
        mut observation: Option<&mut Observation>,
        mut capture: Option<&mut Capture>,
        sink: &mut DeltaSink<'_>,
    ) -> Result<ModelReply> {
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let ndjson = matches!(self, Self::Ollama(_));
        if ndjson {
            if !matches!(
                content_type.as_str(),
                "application/x-ndjson" | "application/json" | "application/jsonl"
            ) {
                return Err(Error::Protocol("expected an Ollama JSON-line stream"));
            }
        } else if content_type != "text/event-stream" {
            return Err(Error::Protocol("expected SSE text/event-stream"));
        }
        let mut stream = response.bytes_stream();
        let mut body = Body::new(self, End::Protocol);
        while let Some(chunk) = tokio::time::timeout(idle, stream.next())
            .await
            .map_err(|_| Error::Timeout)?
        {
            let chunk = chunk.map_err(crate::transport)?;
            if body.push(
                &chunk,
                observation.as_deref_mut(),
                capture.as_deref_mut(),
                sink,
            )? {
                break;
            }
        }
        body.finish(observation, sink, None)?.into_reply()
    }
}

pub(super) enum End {
    // Stock HTTP can stop at an SSE terminal without waiting on a live socket.
    #[cfg(feature = "http")]
    Protocol,
    // A restricted sender attests clean transport EOF separately.
    Eof,
}

impl End {
    fn protocol(&self) -> bool {
        match self {
            #[cfg(feature = "http")]
            Self::Protocol => true,
            Self::Eof => false,
        }
    }
}

pub(super) struct Body {
    decoder: Decoder,
    end: End,
    lines: Lines,
    sse: Sse,
    remaining: usize,
    marker: bool,
}

impl Body {
    pub(super) fn new(decoder: Decoder, end: End) -> Self {
        Self {
            decoder,
            end,
            lines: Lines::default(),
            sse: Sse::default(),
            remaining: MAX_WIRE_BYTES,
            marker: false,
        }
    }

    pub(super) fn push(
        &mut self,
        chunk: &[u8],
        mut observation: Option<&mut Observation>,
        mut capture: Option<&mut Capture>,
        sink: &mut DeltaSink<'_>,
    ) -> Result<bool> {
        let ndjson = matches!(self.decoder, Decoder::Ollama(_));
        push_chunk(&mut self.lines, &mut self.remaining, chunk, |line| {
            if self.marker {
                return Err(Error::Protocol("data after provider completion"));
            }
            let item = self.decoder.line(
                &mut self.sse,
                line,
                observation.as_deref_mut(),
                capture.as_deref_mut(),
            )?;
            // Ollama validates every record, including any unterminated tail.
            self.marker = emit(item, sink)? && !ndjson;
            Ok(self.marker && self.end.protocol())
        })
    }

    pub(super) fn finish(
        mut self,
        observation: Option<&mut Observation>,
        sink: &mut DeltaSink<'_>,
        spec: Option<&ResponseSpec<'_>>,
    ) -> Result<ModelResponse> {
        if self.marker && self.end.protocol() {
            return self.decoder.finish(spec);
        }
        let trailing = self.lines.finish()?;
        if let Decoder::Ollama(d) = &mut self.decoder {
            if let Some(line) = trailing {
                emit(d.line_observed(&line, observation)?, sink)?;
            }
        } else if trailing.is_some()
            || self.sse.has_pending_data()
            // Gemini has no marker. Its decoder requires a settled finishReason.
            || (!self.marker && !matches!(self.decoder, Decoder::Gemini(_)))
        {
            return Err(Error::Protocol("stream ended without its completion marker; partial output was not committed to context"));
        }
        self.decoder.finish(spec)
    }
}

fn push_chunk(
    lines: &mut Lines,
    remaining: &mut usize,
    chunk: &[u8],
    mut on_line: impl FnMut(&str) -> Result<bool>,
) -> Result<bool> {
    let n = chunk.len().min(*remaining);
    *remaining -= n;
    let mut done = false;
    lines.push_each(&chunk[..n], |line| {
        // Validate the rest of this chunk even after an SSE marker.
        if !done {
            done = on_line(&line)?;
        }
        Ok(())
    })?;
    if n < chunk.len() {
        return Err(Error::Limit("provider stream exceeds 32 MiB"));
    }
    Ok(done)
}

fn emit(item: Decoded, sink: &mut DeltaSink<'_>) -> Result<bool> {
    if let Some(text) = item.text.filter(|t| !t.is_empty()) {
        sink(&text)?;
    }
    Ok(item.done)
}

#[test]
fn wire_limit_preserves_only_complete_events_in_budget() {
    let event = b"data: {\"choices\":[],\"usage\":{\"completion_tokens\":2}}\n\n";
    let marker = b"data: [DONE]\n\n";
    let bytes = [event.as_slice(), marker, b"\xff\n"].concat();
    let end = event.len() + marker.len();

    let check = |mut remaining: usize, chunks: &[&[u8]], expected| {
        let mut lines = Lines::default();
        let mut sse = Sse::default();
        let mut decoder = Decoder::Chat(OpenAiDecoder::default());
        let mut obs = crate::metering::Observation::default();
        let mut result = Ok(false);
        for chunk in chunks {
            result = push_chunk(&mut lines, &mut remaining, chunk, |line| {
                Ok(decoder.line(&mut sse, line, Some(&mut obs), None)?.done)
            });
            if !matches!(result, Ok(false)) {
                break;
            }
        }
        assert_eq!(obs.usage.totals.output_tokens, expected);
        result
    };
    assert!(check(end, &[&bytes[..end]], Some(2)).unwrap());
    assert!(matches!(
        check(bytes.len(), &[&bytes], Some(2)),
        Err(Error::Protocol("invalid UTF-8 in response"))
    ));
    for (budget, expected) in [
        (event.len() - 1, None),
        (event.len(), Some(2)),
        (end, Some(2)),
    ] {
        // Keep any completed marker in the chunk that crosses the limit.
        for split in 0..=event.len() {
            assert!(matches!(
                check(budget, &[&bytes[..split], &bytes[split..]], expected),
                Err(Error::Limit("provider stream exceeds 32 MiB"))
            ));
        }
    }
}
