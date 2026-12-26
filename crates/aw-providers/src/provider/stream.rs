//! One decoder per invocation. Framing, timeouts and size limits are shared;
//! only the selected protocol may establish terminal success.
use super::{
    anthropic,
    decode::{Decoded, OllamaDecoder, OpenAiDecoder, ResponsesDecoder},
    framing::{Lines, Sse},
    gemini, DeltaSink, ModelReply,
};
use crate::{
    config::{Adapter, Profile, Protocol},
    Error, Result,
};
use futures_util::StreamExt;
use std::time::Duration;

const MAX_WIRE_BYTES: usize = 32 * 1024 * 1024;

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
        observation: Option<&mut crate::metering::Observation>,
        capture: Option<&mut super::compaction::Capture>,
    ) -> Result<Decoded> {
        if let Self::Ollama(d) = self {
            return d.line_observed(line, observation);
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

    fn finish(self) -> Result<ModelReply> {
        match self {
            Self::Chat(d) => d.finish(),
            Self::Responses(d) => d.finish(),
            Self::Messages(d) => d.finish(),
            Self::Gemini(d) => d.finish(),
            Self::Ollama(d) => d.finish(),
        }
    }

    pub(super) async fn read(
        mut self,
        response: reqwest::Response,
        idle: Duration,
        mut observation: Option<&mut crate::metering::Observation>,
        mut capture: Option<&mut super::compaction::Capture>,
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
        let mut lines = Lines::default();
        let mut sse = Sse::default();
        let mut remaining = MAX_WIRE_BYTES;
        while let Some(chunk) = tokio::time::timeout(idle, stream.next())
            .await
            .map_err(|_| Error::Timeout)?
        {
            let chunk = chunk.map_err(crate::transport)?;
            if push_chunk(&mut lines, &mut remaining, &chunk, |line| {
                let item = self.line(
                    &mut sse,
                    line,
                    observation.as_deref_mut(),
                    capture.as_deref_mut(),
                )?;
                // An Ollama done record must be the last record in the HTTP body.
                Ok(emit(item, sink)? && !ndjson)
            })? {
                return self.finish();
            }
        }
        let trailing = lines.finish()?;
        match self {
            Self::Ollama(mut d) => {
                if let Some(line) = trailing {
                    emit(d.line_observed(&line, observation)?, sink)?;
                }
                return d.finish();
            }
            // Gemini has no [DONE]. Require finishReason and EOF between events.
            Self::Gemini(d) if trailing.is_none() && !sse.has_pending_data() => return d.finish(),
            _ => {}
        }
        Err(Error::Protocol("stream ended without its completion marker; partial output was not committed to context"))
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
