//! Verify terminal items against the actual stream before private replay.
use crate::{Error, Result};
use aw_agent_core::limits::{json_size_within, MAX_CONTEXT_BYTES, MAX_MESSAGES, MAX_OUTPUT_BYTES};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, ops::Range};

pub(super) const MAX_WINDOW: usize = MAX_CONTEXT_BYTES * 2;
// Even empty confirmed parts must all fit in the terminal SSE event.
const MAX_TEXT_PARTS: usize =
    crate::provider::framing::MAX_FRAME_BYTES / r#"{"type":"output_text","text":""}"#.len();

pub(super) fn bound(items: &(impl Serialize + ?Sized)) -> Result<()> {
    json_size_within(items, MAX_WINDOW)
        .ok()
        .flatten()
        .ok_or(Error::Limit("Responses private window exceeds 2 MiB"))?;
    Ok(())
}

fn fingerprint(item: &Value) -> Result<[u8; 32]> {
    let mut digest = Sha256::new();
    serde_json::to_writer(&mut digest, item)
        .map_err(|_| Error::Protocol("invalid Responses item"))?;
    Ok(digest.finalize().into())
}

fn output_index(event: &Value) -> Option<usize> {
    event["output_index"]
        .as_u64()
        .filter(|&i| i < MAX_MESSAGES as u64)
        .map(|i| i as usize)
}

#[derive(Default)]
pub(in crate::provider) struct Capture {
    pub(super) text: String,
    pub(super) output: Vec<Value>,
    done: BTreeMap<usize, [u8; 32]>,
    // A message owns its first through last indexed byte. A completion
    // without a part number claims the message but no byte positions.
    messages: BTreeMap<usize, Option<Range<usize>>>,
    parts: BTreeMap<(usize, usize), [u8; 32]>,
    invalid_parts: bool,
}

impl Capture {
    fn confirm_text(&mut self, event: &Value, text: &Value) -> Result<()> {
        let part = &event["content_index"];
        if self.invalid_parts || event["output_index"].is_null() || text.is_null() {
            return Ok(());
        }
        if part.is_null() {
            if text.as_str().is_some_and(|s| !s.is_empty()) {
                let index = output_index(event).unwrap_or(MAX_MESSAGES);
                self.messages.entry(index).or_default();
            }
            return Ok(());
        }
        // Defer conflicts to response.completed so we still observe usage.
        let (Some(item), Some(part)) = (
            output_index(event),
            part.as_u64().filter(|&i| i < MAX_TEXT_PARTS as u64),
        ) else {
            self.invalid_parts = true;
            return Ok(());
        };
        let digest = fingerprint(text)?;
        let previous = self.parts.insert((item, part as usize), digest);
        self.invalid_parts =
            self.parts.len() > MAX_TEXT_PARTS || previous.is_some_and(|old| old != digest);
        Ok(())
    }

    pub(in crate::provider) fn event(&mut self, kind: &str, event: &Value) -> Result<()> {
        match kind {
            "response.output_text.delta" => {
                if let Some(delta) = event["delta"].as_str() {
                    let start = self.text.len();
                    let end = start + delta.len();
                    if end > MAX_OUTPUT_BYTES {
                        return Err(Error::Limit("Responses visible output too large"));
                    }
                    if !delta.is_empty() && !event["output_index"].is_null() {
                        // One unmatched slot for invalid indices. Wait for terminal usage.
                        let index = output_index(event).unwrap_or(MAX_MESSAGES);
                        let span = self.messages.entry(index).or_default();
                        span.get_or_insert(start..end).end = end;
                    }
                    self.text.push_str(delta);
                }
            }
            "response.output_text.done" => self.confirm_text(event, &event["text"])?,
            "response.content_part.done" if event["part"]["type"] == "output_text" => {
                self.confirm_text(event, &event["part"]["text"])?;
            }
            "response.output_item.done" => {
                let index =
                    output_index(event).ok_or(Error::Protocol("invalid Responses output index"))?;
                if self
                    .done
                    .insert(index, fingerprint(&event["item"])?)
                    .is_some()
                {
                    return Err(Error::Protocol("duplicate Responses item"));
                }
            }
            "response.completed" => {
                let items = output(&event["response"], Some(self))?;
                for (&index, digest) in &self.done {
                    if items.get(index).map(fingerprint).transpose()?.as_ref() != Some(digest) {
                        return Err(Error::Protocol(
                            "Responses terminal items conflict with the stream",
                        ));
                    }
                }
                if self.invalid_parts {
                    return Err(Error::Protocol("invalid Responses text confirmation"));
                }
                for (&(index, part), digest) in &self.parts {
                    let text = items
                        .get(index)
                        .filter(|item| item["type"] == "message")
                        .and_then(|item| item["content"].get(part))
                        .map(|part| &part["text"]);
                    if text.map(fingerprint).transpose()?.as_ref() != Some(digest) {
                        return Err(Error::Protocol(
                            "Responses terminal text conflicts with the stream",
                        ));
                    }
                }
                self.output = items.to_vec();
            }
            _ => {}
        }
        Ok(())
    }
}

/// Standalone windows can include retained user input and call results.
/// Do not accept new instruction, configuration or tool-declaration items.
pub(super) fn output<'a>(response: &'a Value, streamed: Option<&Capture>) -> Result<&'a [Value]> {
    let items = response["output"]
        .as_array()
        .filter(|items| !items.is_empty() && items.len() <= MAX_MESSAGES)
        .ok_or(Error::Protocol("missing or oversized Responses output"))?;
    bound(items)?;
    let mut offset = 0;
    let mut confirmed = 0;
    let mut compacted = false;
    for (index, item) in items.iter().enumerate() {
        let kind = item["type"].as_str();
        match kind {
            Some("compaction" | "reasoning") => {
                if item["encrypted_content"]
                    .as_str()
                    .is_none_or(|s| s.trim().is_empty())
                {
                    return Err(Error::Protocol("missing encrypted Responses item"));
                }
                if kind == Some("compaction") {
                    if item["id"].as_str().is_none_or(str::is_empty) {
                        return Err(Error::Protocol("missing compaction identity"));
                    }
                    compacted = true;
                }
            }
            Some("message") | None
                if item["role"] == "assistant" && (kind.is_some() || streamed.is_none()) =>
            {
                if item["content"].is_string() && streamed.is_none() {
                    continue;
                }
                let start = offset;
                let parts = item["content"]
                    .as_array()
                    .ok_or(Error::Protocol("invalid Responses message"))?;
                for part in parts {
                    if part["type"] != "output_text"
                        && !(streamed.is_none() && part["type"] == "input_text")
                    {
                        return Err(Error::Protocol("unsupported compacted message content"));
                    }
                    let text = part["text"]
                        .as_str()
                        .ok_or(Error::Protocol("missing Responses text"))?;
                    let end = offset + text.len();
                    if streamed.is_some_and(|s| s.text.get(offset..end) != Some(text)) {
                        return Err(Error::Protocol("unconfirmed Responses output window"));
                    }
                    offset = end;
                }
                if let Some(span) = streamed.and_then(|s| s.messages.get(&index)) {
                    if span
                        .as_ref()
                        .is_some_and(|r| r.start < start || r.end > offset)
                    {
                        return Err(Error::Protocol(
                            "Responses text conflicts with its output index",
                        ));
                    }
                    confirmed += 1;
                }
            }
            Some("message") | None if streamed.is_none() && item["role"] == "user" => {
                if !(item["content"].is_string()
                    || item["content"].as_array().is_some_and(|parts| {
                        parts
                            .iter()
                            .all(|p| p["type"] == "input_text" && p["text"].is_string())
                    }))
                {
                    return Err(Error::Protocol("invalid retained user input"));
                }
            }
            Some("function_call")
                if item["call_id"].is_string()
                    && item["name"].is_string()
                    && item["arguments"].is_string() => {}
            Some("function_call_output")
                if streamed.is_none()
                    && item["call_id"].is_string()
                    && item["output"].is_string() => {}
            _ => return Err(Error::Protocol("unsupported private Responses item")),
        }
    }
    if streamed.is_some_and(|s| offset != s.text.len() || confirmed != s.messages.len())
        || (streamed.is_none() && !compacted)
    {
        return Err(Error::Protocol("unconfirmed Responses output window"));
    }
    Ok(items)
}
