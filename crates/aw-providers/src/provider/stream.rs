//! One decoder per invocation. Framing, timeouts and size limits are shared;
//! only the selected protocol may establish terminal success.
use super::{
    anthropic,
    decode::{Decoded, OllamaDecoder, OpenAiDecoder, ResponsesDecoder},
    framing::{Lines, Sse},
    gemini, DeltaSink, ModelReply,
};
use crate::{
    config::{Profile, Protocol},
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
        protocol: Protocol,
        profile: &Profile,
        model: &str,
        tools: bool,
        structured: bool,
    ) -> Self {
        match protocol {
            Protocol::Chat(format) => Self::Chat(OpenAiDecoder::for_chat(tools, format)),
            Protocol::Responses(_) => {
                let mut decoder = ResponsesDecoder::with_tools(tools);
                decoder.structured_answer = structured;
                Self::Responses(decoder)
            }
            Protocol::Messages(_) => Self::Messages(anthropic::Decoder::new(tools, model, profile)),
            Protocol::Gemini => Self::Gemini(gemini::Decoder::new(tools, model, profile)),
            Protocol::Ollama => Self::Ollama(OllamaDecoder::with_tools(tools)),
        }
    }

    fn line(&mut self, sse: &mut Sse, line: &str) -> Result<Decoded> {
        if let Self::Ollama(d) = self {
            return d.line(line);
        }
        let Some(event) = sse.line(line)? else {
            return Ok(Decoded::default());
        };
        match self {
            Self::Chat(d) => d.event(&event),
            Self::Responses(d) => d.event(&event),
            Self::Messages(d) => d.event(&event),
            Self::Gemini(d) => d.event(&event),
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
        if matches!(self, Self::Ollama(_)) {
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
        let mut wire_bytes = 0usize;
        while let Some(chunk) = tokio::time::timeout(idle, stream.next())
            .await
            .map_err(|_| Error::Timeout)?
        {
            let chunk = chunk.map_err(crate::transport)?;
            wire_bytes = wire_bytes.saturating_add(chunk.len());
            if wire_bytes > MAX_WIRE_BYTES {
                return Err(Error::Limit("provider stream exceeds 32 MiB"));
            }
            for line in lines.push(&chunk)? {
                if emit(self.line(&mut sse, &line)?, sink)? {
                    return self.finish();
                }
            }
        }
        let trailing = lines.finish()?;
        match self {
            Self::Ollama(mut d) => {
                if let Some(line) = trailing {
                    if emit(d.line(&line)?, sink)? {
                        return d.finish();
                    }
                }
            }
            // Gemini has no [DONE]. Require finishReason and successful EOF.
            Self::Gemini(d) if trailing.is_none() => return d.finish(),
            _ => {}
        }
        Err(Error::Protocol("stream ended without its completion marker; partial output was not committed to context"))
    }
}

fn emit(item: Decoded, sink: &mut DeltaSink<'_>) -> Result<bool> {
    if let Some(text) = item.text.filter(|t| !t.is_empty()) {
        sink(&text)?;
    }
    Ok(item.done)
}
