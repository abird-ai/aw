//! Native Anthropic Messages wire adapter: bounded streaming blocks, exact
//! tool-use/result pairing and opaque same-model thinking continuation.
//! No durable/private history exports, independent Agent loop or hidden retries.
use crate::{
    config::{Dialect, Profile},
    Error, Message, Result,
};
use aw_agent_core::{
    completion::CompletionMeta,
    limits::json_size_within,
    tool::{MAX_TOOL_ARGUMENT_BYTES, MAX_TOOL_CALLS_PER_ROUND},
    ModelReply, Role, ToolCall, ToolSpec,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

use super::decode::Decoded;

const MAX_PRIVATE_CONTEXT: usize = 512 * 1024;
const MAX_THINKING_BYTES: usize = 384 * 1024;
const MAX_TEXT_BYTES: usize = 512 * 1024;

fn str_field<'a>(obj: &'a Value, key: &str) -> Result<&'a str> {
    obj.get(key)
        .and_then(Value::as_str)
        .ok_or(Error::Protocol("missing/invalid Anthropic event field"))
}
fn usize_field(obj: &Value, key: &str) -> Result<usize> {
    obj.get(key)
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(Error::Protocol(
            "missing/invalid Anthropic content block index",
        ))
}
// Messages reports ordinary input, cache writes and reads separately.
#[derive(Default)]
struct InputUsage {
    parts: [Option<u64>; 3],
    writes_by_ttl: [bool; 2],
}

impl InputUsage {
    fn observe(&mut self, usage: &Value) -> Result<Option<u64>> {
        let cache = |key: &str| {
            usage
                .get(key)
                .map(|v| {
                    v.as_u64()
                        .ok_or(Error::Protocol("invalid Anthropic cache token usage"))
                })
                .transpose()
        };
        let total = super::decode::cumulative_tokens(
            &mut self.parts,
            [
                usage["input_tokens"].as_u64(),
                cache("cache_creation_input_tokens")?,
                cache("cache_read_input_tokens")?,
            ],
        )?;
        // Lifetimes bound the missing write count, not the ordinary input.
        if self.parts[1].is_none() {
            let details = super::decode::message_write_ttls(&usage["cache_creation"]);
            for (positive, value) in self.writes_by_ttl.iter_mut().zip(details) {
                if let Some(n) = value.as_u64() {
                    *positive = n > 0;
                }
            }
            if self.writes_by_ttl.contains(&true) {
                return Ok(None);
            }
        }
        Ok(total)
    }
}

fn append(out: &mut String, part: &str, cap: usize) -> Result<()> {
    if out.len().saturating_add(part.len()) > cap {
        return Err(Error::Limit(
            "Anthropic streaming block exceeds a bounded limit",
        ));
    }
    out.push_str(part);
    Ok(())
}

fn requires_signature(profile: &Profile) -> bool {
    profile.adapter().dialect != Dialect::OptionalSignatures
}

/// Opaque provider-private blocks are re-included ONLY within an active, same
/// model and destination context. The SDK does not journal/serialize this data.
/// Any mismatch fails before a new network request (no history fallback).
fn private_blocks(
    message: &Message,
    model: &str,
    profile: &Profile,
    raw: Option<&str>,
) -> Result<Vec<Value>> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    if raw.len() > MAX_PRIVATE_CONTEXT {
        return Err(Error::Limit(
            "Anthropic private continuation exceeds 512 KiB",
        ));
    }
    let saved = aw_agent_core::json::object(
        raw.as_bytes(),
        MAX_PRIVATE_CONTEXT,
        aw_agent_core::json::MAX_DEPTH,
    )
    .map_err(|_| Error::Protocol("invalid Anthropic private continuation"))?;
    if saved["provider"] != "anthropic"
        || saved["model"] != model
        || saved["endpoint"] != profile.base_url
    {
        return Err(Error::Denied(
            "Anthropic continuation belongs to another destination/model",
        ));
    }
    let parts = saved["blocks"]
        .as_array()
        .ok_or(Error::Protocol("Anthropic continuation has no blocks"))?;
    if parts.len() > 64 {
        return Err(Error::Limit("too many Anthropic continuation blocks"));
    }
    let mut text = String::new();
    let mut tools = Vec::new();
    for part in parts {
        match part["type"].as_str() {
            Some("thinking") => {
                if (requires_signature(profile) && str_field(part, "signature")?.is_empty())
                    || part["thinking"].as_str().is_none()
                {
                    return Err(Error::Protocol("incomplete Anthropic thinking signature"));
                }
            }
            Some("redacted_thinking") => {
                if str_field(part, "data")?.is_empty() {
                    return Err(Error::Protocol("empty Anthropic redacted thinking"));
                }
            }
            Some("text") => append(&mut text, str_field(part, "text")?, MAX_TEXT_BYTES)?,
            Some("tool_use") => {
                let call = ToolCall {
                    id: str_field(part, "id")?.to_owned(),
                    name: str_field(part, "name")?.to_owned(),
                    arguments: part
                        .get("input")
                        .cloned()
                        .ok_or(Error::Protocol("Anthropic tool input missing"))?,
                };
                call.validate_envelope()?;
                tools.push(call);
            }
            _ => return Err(Error::Protocol("unexpected Anthropic continuation block")),
        }
    }
    if text != message.content || tools != message.tool_calls {
        return Err(Error::Protocol(
            "Anthropic continuation differs from public message",
        ));
    }
    Ok(parts.clone())
}

#[cfg(test)]
fn body(profile: &Profile, messages: &[Message], model: &str, tools: &[ToolSpec]) -> Result<Value> {
    body_with_parts(
        profile,
        profile.resolve_model(model)?,
        messages,
        model,
        tools,
        None,
        None,
    )
}

pub(super) fn body_with_parts(
    profile: &Profile,
    contract: super::ModelContract,
    messages: &[Message],
    model: &str,
    tools: &[ToolSpec],
    mut input: Option<super::UserParts>,
    continuation: Option<&super::Continuation>,
) -> Result<Value> {
    let mut system = Vec::new();
    let mut requests = Vec::new();
    for (index, message) in messages.iter().enumerate() {
        match message.role {
            Role::System => {
                if !message.content.is_empty() {
                    system.push(message.content.clone());
                }
            }
            Role::User => {
                requests.push(super::take_user_message(&mut input, message)
                    .unwrap_or_else(|| json!({"role":"user","content":[{"type":"text","text":message.content}]})));
            }
            Role::Tool => {
                let id = message
                    .tool_call_id
                    .as_deref()
                    .ok_or(Error::Protocol("Anthropic tool result missing tool_use_id"))?;
                // Consecutive tool_result items must be part of one user message,
                // not separate provider turns. Tool IDs are SDK validated.
                let result = json!({
                    "type":"tool_result",
                    "tool_use_id": id,
                    "content": message.content,
                    "is_error": message.content.starts_with("ERROR:")
                });
                if requests.last().is_some_and(|m: &Value| {
                    m["role"] == "user"
                        && m.get("content")
                            .and_then(Value::as_array)
                            .is_some_and(|c| c.first().is_some_and(|v| v["type"] == "tool_result"))
                }) {
                    requests.last_mut().unwrap()["content"]
                        .as_array_mut()
                        .unwrap()
                        .push(result);
                } else {
                    requests.push(json!({"role":"user","content":[result]}));
                }
            }
            Role::Assistant => {
                // An in-flight provider snapshot carries exact block order,
                // including public content. Never duplicate the tool calls.
                let raw = super::Continuation::native_content(continuation, index, message)?;
                let mut blocks = private_blocks(message, model, profile, raw)?;
                if blocks.is_empty() {
                    if !message.content.is_empty() {
                        blocks.push(json!({"type":"text","text":message.content}));
                    }
                    for call in &message.tool_calls {
                        call.validate_envelope()?;
                        blocks.push(json!({"type":"tool_use","id":call.id,
                            "name":call.name,"input":call.arguments}));
                    }
                }
                if blocks.is_empty() {
                    blocks.push(json!({"type":"text","text":""}));
                }
                requests.push(json!({"role":"assistant","content":blocks}));
            }
        }
    }
    let mut body = json!({
        "model": model,
        "max_tokens": contract.max_tokens,
        "stream": true
    });
    body["messages"] = Value::Array(requests);
    if !system.is_empty() {
        body["system"] = json!(system.join("\n\n"));
    }
    if let Some(crate::config::GenerationOptions::Anthropic { budget_tokens }) = contract.options {
        body["thinking"] = json!({"type":"enabled","budget_tokens":budget_tokens});
    } else if let Some(effort) = contract.wire_effort() {
        body["thinking"] = json!({"type":"adaptive"});
        body["output_config"] = json!({"effort":effort.api_value()});
    } else if contract.reasoning_effort == Some(crate::config::ReasoningEffort::Instant) {
        // Do not silently reinterpret an explicit no-thinking request.
        body["thinking"] = json!({"type":"disabled"});
    }
    if let Some(temp) = contract.temperature {
        body["temperature"] = json!(temp);
    }
    if !tools.is_empty() {
        body["tools"] = Value::Array(
            tools
                .iter()
                .map(|tool| {
                    json!({
                        "name":tool.name,
                        "description":tool.description,
                        "input_schema":tool.parameters
                    })
                })
                .collect(),
        );
    }
    Ok(body)
}

fn initial_tool_input(block: &Value) -> Result<Option<Map<String, Value>>> {
    let Some(input) = block.get("input") else {
        return Ok(None);
    };
    let input = input
        .as_object()
        .ok_or(Error::Protocol("Anthropic tool input is not a JSON object"))?;
    json_size_within(input, MAX_TOOL_ARGUMENT_BYTES)
        .map_err(|_| Error::Protocol("invalid Anthropic initial tool arguments"))?
        .ok_or(Error::Limit("Anthropic initial tool input exceeds limit"))?;
    Ok(Some(input.clone()))
}

enum Block {
    Text {
        content: String,
        closed: bool,
    },
    Tool {
        id: String,
        name: String,
        arguments: String,
        input: Option<Map<String, Value>>,
        closed: bool,
    },
    Thinking {
        thinking: String,
        signature: String,
        closed: bool,
    },
    Redacted {
        data: String,
        closed: bool,
    },
}
impl Block {
    fn close(&mut self) -> Result<()> {
        match self {
            Block::Text { closed, .. }
            | Block::Tool { closed, .. }
            | Block::Thinking { closed, .. }
            | Block::Redacted { closed, .. } => {
                if *closed {
                    return Err(Error::Protocol("duplicate Anthropic content block close"));
                }
                *closed = true;
                Ok(())
            }
        }
    }
    fn is_closed(&self) -> bool {
        match self {
            Block::Text { closed, .. }
            | Block::Tool { closed, .. }
            | Block::Thinking { closed, .. }
            | Block::Redacted { closed, .. } => *closed,
        }
    }
}

pub(super) struct Decoder {
    pub(super) meta: CompletionMeta,
    pub(super) structured_answer: bool,
    input: InputUsage,
    blocks: BTreeMap<usize, Block>,
    allow_tools: bool,
    require_signature: bool,
    started: bool,
    delta_received: bool,
    ended: bool,
    model: String,
    endpoint: String,
}

impl Decoder {
    pub(super) fn new(allow_tools: bool, model: &str, profile: &Profile) -> Self {
        Self {
            meta: CompletionMeta::default(),
            structured_answer: false,
            input: InputUsage::default(),
            blocks: BTreeMap::new(),
            allow_tools,
            require_signature: requires_signature(profile),
            started: false,
            delta_received: false,
            ended: false,
            model: model.to_owned(),
            endpoint: profile.base_url.clone(),
        }
    }

    fn observe_usage(
        &mut self,
        message: &Value,
        observation: Option<&mut crate::metering::Observation>,
        final_output: bool,
    ) -> Result<()> {
        let usage = &message["usage"];
        let input = self.input.observe(usage);
        // A failed sum invalidates the old input total, not the other counters.
        self.meta.usage.input_tokens = input.as_ref().copied().unwrap_or(None);
        // Only an accepted delta can replace partial output with an unknown final count.
        let output = usage["output_tokens"].as_u64();
        if output.is_some() || (final_output && input.is_ok()) {
            self.meta.usage.output_tokens = output;
        }
        if let Some(obs) = observation {
            obs.invalid_usage |= input.is_err();
            obs.messages(message, &self.meta.usage);
        }
        input.map(|_| ())
    }

    #[cfg(test)]
    pub(super) fn event(&mut self, data: &str) -> Result<Decoded> {
        self.event_observed(data, None)
    }

    pub(super) fn event_observed(
        &mut self,
        data: &str,
        observation: Option<&mut crate::metering::Observation>,
    ) -> Result<Decoded> {
        let value = super::decode::event_object(data)
            .map_err(|_| Error::Protocol("invalid Anthropic streaming JSON"))?;
        let kind = str_field(&value, "type")?;
        if self.ended {
            return Err(Error::Protocol("Anthropic events after message_stop"));
        }
        match kind {
            "ping" => Ok(Decoded::default()),
            "error" => Err(Error::Protocol("Anthropic stream error (details withheld)")),
            "message_start" => {
                if self.started {
                    return Err(Error::Protocol("duplicate Anthropic message_start"));
                }
                if value["message"]["type"] != "message" || value["message"]["role"] != "assistant"
                {
                    return Err(Error::Protocol("invalid Anthropic message_start"));
                }
                if value["message"]["model"] != self.model {
                    return Err(Error::Protocol(
                        "Anthropic response model differs from request",
                    ));
                }
                self.observe_usage(&value["message"], observation, false)?;
                self.started = true;
                Ok(Decoded::default())
            }
            "content_block_start" => {
                if !self.started || self.delta_received {
                    return Err(Error::Protocol(
                        "Anthropic content block outside active message",
                    ));
                }
                let index = usize_field(&value, "index")?;
                if index >= 64 || self.blocks.contains_key(&index) {
                    return Err(Error::Protocol(
                        "duplicate/oversized Anthropic content index",
                    ));
                }
                let block = &value["content_block"];
                let state = match str_field(block, "type")? {
                    "text" => Block::Text {
                        content: block
                            .get("text")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned(),
                        closed: false,
                    },
                    "tool_use" => {
                        if !self.allow_tools {
                            return Err(Error::Protocol(
                                "Anthropic emitted an ungranted tool call",
                            ));
                        }
                        if self
                            .blocks
                            .values()
                            .filter(|b| matches!(b, Block::Tool { .. }))
                            .count()
                            >= MAX_TOOL_CALLS_PER_ROUND
                        {
                            return Err(Error::Limit("too many Anthropic tool calls"));
                        }
                        let id = str_field(block, "id")?.to_owned();
                        let name = str_field(block, "name")?.to_owned();
                        Block::Tool {
                            id,
                            name,
                            input: initial_tool_input(block)?,
                            arguments: String::new(),
                            closed: false,
                        }
                    }
                    "thinking" => {
                        let thinking = block.get("thinking").and_then(Value::as_str).unwrap_or("");
                        let signature =
                            block.get("signature").and_then(Value::as_str).unwrap_or("");
                        if thinking.len() > MAX_THINKING_BYTES || signature.len() > 8192 {
                            return Err(Error::Limit("Anthropic initial thinking block too large"));
                        }
                        Block::Thinking {
                            thinking: thinking.to_owned(),
                            signature: signature.to_owned(),
                            closed: false,
                        }
                    }
                    "redacted_thinking" => {
                        let data = str_field(block, "data")?;
                        if data.len() > MAX_THINKING_BYTES {
                            return Err(Error::Limit("Anthropic redacted thinking too large"));
                        }
                        Block::Redacted {
                            data: data.to_owned(),
                            closed: false,
                        }
                    }
                    _ => return Err(Error::Protocol("unsupported Anthropic content block")),
                };
                self.blocks.insert(index, state);
                if block["type"] == "text" {
                    let initial = block.get("text").and_then(Value::as_str).unwrap_or("");
                    if initial.len() > MAX_TEXT_BYTES {
                        return Err(Error::Limit("Anthropic text block too large"));
                    }
                    return Ok(Decoded {
                        text: Some(initial.to_owned()),
                        done: false,
                    });
                }
                Ok(Decoded::default())
            }
            "content_block_delta" => {
                if !self.started || self.delta_received {
                    return Err(Error::Protocol(
                        "Anthropic content delta after message completion",
                    ));
                }
                let index = usize_field(&value, "index")?;
                let block = self
                    .blocks
                    .get_mut(&index)
                    .ok_or(Error::Protocol("Anthropic delta before block start"))?;
                if block.is_closed() {
                    return Err(Error::Protocol("Anthropic delta after block close"));
                }
                let delta = &value["delta"];
                match (block, str_field(delta, "type")?) {
                    (Block::Text { content, .. }, "text_delta") => {
                        let text = str_field(delta, "text")?;
                        append(content, text, MAX_TEXT_BYTES)?;
                        Ok(Decoded {
                            text: Some(text.into()),
                            done: false,
                        })
                    }
                    (Block::Tool { arguments, .. }, "input_json_delta") => {
                        append(
                            arguments,
                            str_field(delta, "partial_json")?,
                            MAX_TOOL_ARGUMENT_BYTES,
                        )?;
                        Ok(Decoded::default())
                    }
                    (Block::Thinking { thinking, .. }, "thinking_delta") => {
                        append(thinking, str_field(delta, "thinking")?, MAX_THINKING_BYTES)?;
                        Ok(Decoded::default())
                    }
                    (Block::Thinking { signature, .. }, "signature_delta") => {
                        append(signature, str_field(delta, "signature")?, 8192)?;
                        Ok(Decoded::default())
                    }
                    _ => Err(Error::Protocol(
                        "mismatched Anthropic streaming block delta",
                    )),
                }
            }
            "content_block_stop" => {
                let index = usize_field(&value, "index")?;
                let block = self
                    .blocks
                    .get_mut(&index)
                    .ok_or(Error::Protocol("Anthropic block_stop before start"))?;
                // A closed block can still be a truncated proposal. Wait for stop_reason.
                block.close()?;
                Ok(Decoded::default())
            }
            "message_delta" => {
                if !self.started || self.delta_received {
                    return Err(Error::Protocol("duplicate Anthropic message_delta"));
                }
                let unclosed = self.blocks.values().any(|block| !block.is_closed());
                let stop = str_field(&value["delta"], "stop_reason");
                let finish = match stop {
                    Ok("end_turn" | "stop_sequence") => Some("stop"),
                    Ok("tool_use") => Some("tool_calls"),
                    Ok("max_tokens") => Some("length"),
                    Ok("refusal") if self.structured_answer => Some("refusal"),
                    Ok("model_context_window_exceeded") if self.structured_answer => Some("length"),
                    _ => None,
                };
                let Some(reason) = finish.filter(|_| !unclosed) else {
                    // A recognized stop can report usage even when the reply
                    // is rejected. The protocol error takes precedence.
                    if finish.is_some()
                        || matches!(stop, Ok("refusal" | "model_context_window_exceeded"))
                    {
                        let _ = self.observe_usage(&value, observation, false);
                    }
                    if unclosed {
                        return Err(Error::Protocol(
                            "Anthropic message_delta with unclosed blocks",
                        ));
                    }
                    stop?;
                    return Err(Error::Protocol("unsupported Anthropic stop reason"));
                };
                self.meta.finish_reason = reason.into();
                self.observe_usage(&value, observation, true)?;
                self.delta_received = true;
                Ok(Decoded::default())
            }
            "message_stop" => {
                if !self.delta_received {
                    return Err(Error::Protocol(
                        "Anthropic message_stop without final delta",
                    ));
                }
                self.ended = true;
                Ok(Decoded {
                    text: None,
                    done: true,
                })
            }
            // Future optional event types can be ignored; unknown content
            // *blocks* and missing end markers are never silently accepted.
            _ => Ok(Decoded::default()),
        }
    }

    pub(super) fn finish(self) -> Result<ModelReply> {
        if !self.ended || !self.delta_received {
            return Err(Error::Protocol("incomplete Anthropic stream"));
        }
        if self.structured_answer
            && !self.meta.complete()
            && self.meta.finish_reason != "tool_calls"
        {
            return ModelReply::from_parts(self.meta, Vec::new(), None);
        }
        let mut calls = Vec::new();
        let mut blocks = Vec::new();
        let mut requires_continuation = false;
        for (_, block) in self.blocks {
            if !block.is_closed() {
                return Err(Error::Protocol("unfinished Anthropic content block"));
            }
            match block {
                Block::Tool {
                    id,
                    name,
                    input,
                    arguments,
                    ..
                } => {
                    let arguments = if arguments.is_empty() {
                        Value::Object(input.ok_or(Error::Protocol("Anthropic tool input missing"))?)
                    } else {
                        let data = super::decode::joined_arguments(&arguments)?;
                        let object = data
                            .as_object()
                            .ok_or(Error::Protocol("Anthropic tool input must be an object"))?;
                        if input
                            .as_ref()
                            .is_some_and(|initial| !initial.is_empty() && initial != object)
                        {
                            return Err(Error::Protocol("conflicting Anthropic tool inputs"));
                        }
                        data
                    };
                    let call = ToolCall {
                        id,
                        name,
                        arguments,
                    };
                    call.validate_envelope()?;
                    blocks.push(json!({"type":"tool_use","id":call.id,
                        "name":call.name,"input":call.arguments}));
                    calls.push(call);
                    requires_continuation = true;
                }
                Block::Thinking {
                    thinking,
                    signature,
                    ..
                } => {
                    if self.require_signature && signature.is_empty() {
                        return Err(Error::Protocol("Anthropic thinking signature missing"));
                    }
                    let mut block = json!({"type":"thinking","thinking":thinking});
                    if !signature.is_empty() {
                        block["signature"] = signature.into();
                    }
                    blocks.push(block);
                    requires_continuation = true;
                }
                Block::Redacted { data, .. } => {
                    if data.is_empty() {
                        return Err(Error::Protocol("empty Anthropic redacted thinking"));
                    }
                    blocks.push(json!({"type":"redacted_thinking","data":data}));
                    requires_continuation = true;
                }
                Block::Text { content, .. } => {
                    blocks.push(json!({"type":"text","text":content}));
                }
            }
        }
        if !calls.is_empty() && self.meta.finish_reason != "tool_calls" {
            return Err(Error::Protocol("Anthropic tools without tool_use stop"));
        }
        if calls.is_empty() && self.meta.finish_reason == "tool_calls" {
            return Err(Error::Protocol("Anthropic tool_use stop without tools"));
        }
        // Keep every provider block in its original order only when a tool or
        // private thinking continuation must be sent again in this live round.
        // None of this opaque envelope is persisted in ordinary Session JSONL.
        let provider_context = if !requires_continuation {
            None
        } else {
            let raw = json!({"provider":"anthropic","model":self.model,
                "endpoint":self.endpoint,"blocks":blocks})
            .to_string();
            if raw.len() > MAX_PRIVATE_CONTEXT {
                return Err(Error::Limit(
                    "Anthropic private continuation exceeds 512 KiB",
                ));
            }
            Some(raw)
        };
        ModelReply::from_parts(self.meta, calls, provider_context)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_agent_core::{tool::ToolEffect, ToolCall};

    fn profile() -> Profile {
        crate::config::builtins().remove("anthropic").unwrap()
    }
    fn event(value: Value) -> String {
        value.to_string()
    }
    fn begin_with_usage(usage: Value) -> String {
        event(json!({"type":"message_start","message":{
            "type":"message","role":"assistant","model":"claude-test","usage":usage
        }}))
    }
    fn begin() -> String {
        begin_with_usage(json!({"input_tokens":12,"output_tokens":0}))
    }
    fn end(reason: &str) -> [String; 2] {
        [
            event(
                json!({"type":"message_delta","delta":{"stop_reason":reason},
            "usage":{"output_tokens":7}}),
            ),
            event(json!({"type":"message_stop"})),
        ]
    }
    fn pass(decoder: &mut Decoder, events: &[String]) -> Result<String> {
        let mut text = String::new();
        for item in events {
            let delta = decoder.event(item)?;
            if let Some(part) = delta.text {
                text.push_str(&part);
            }
        }
        Ok(text)
    }
    fn tool() -> ToolSpec {
        ToolSpec {
            name: "read".into(),
            description: "Read a file".into(),
            parameters: json!({"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}),
            effect: ToolEffect::Read,
        }
    }
    #[test]
    fn anthropic_effort_and_thinking_are_distinct_native_settings() {
        let msg = Message::text(1, Role::User, "hello");
        for effort in [
            crate::config::ReasoningEffort::Low,
            crate::config::ReasoningEffort::Medium,
            crate::config::ReasoningEffort::High,
            crate::config::ReasoningEffort::Xhigh,
            crate::config::ReasoningEffort::Max,
        ] {
            let mut p = profile();
            p.reasoning_effort = Some(effort);
            let native = body(&p, std::slice::from_ref(&msg), "claude-test", &[]).unwrap();
            assert_eq!(native["thinking"]["type"], "adaptive");
            assert_eq!(native["output_config"]["effort"], effort.api_value());
        }
        let mut instant = profile();
        instant.reasoning_effort = Some(crate::config::ReasoningEffort::Instant);
        let native = body(&instant, std::slice::from_ref(&msg), "claude-test", &[]).unwrap();
        assert_eq!(native["thinking"]["type"], "disabled");
        assert!(native.get("output_config").is_none());
    }

    #[test]
    fn cache_usage_sums_without_forging_unknown_or_overflowed_tokens() {
        let initial = |usage: &Value| InputUsage::default().observe(usage);
        assert_eq!(
            initial(&json!({"input_tokens":3,"cache_creation_input_tokens":4,
            "cache_read_input_tokens":5}))
            .unwrap(),
            Some(12)
        );
        assert_eq!(
            initial(&json!({"cache_read_input_tokens":100})).unwrap(),
            None
        );
        assert!(initial(&json!({"input_tokens":1,"cache_read_input_tokens":-1})).is_err());
        assert!(initial(&json!({"input_tokens":u64::MAX,
            "cache_read_input_tokens":1}))
        .is_err());
    }

    #[test]
    fn input_overflow_invalidates_usage_but_preserves_reported_counts() {
        let start = begin_with_usage(json!({"input_tokens":12,"output_tokens":3}));
        let reads = u64::MAX - 11;
        for (usage, output) in [
            (
                json!({"cache_read_input_tokens":reads,"output_tokens":7}),
                Some(7),
            ),
            (json!({"cache_read_input_tokens":reads}), Some(3)),
        ] {
            let mut decoder = Decoder::new(false, "claude-test", &profile());
            let mut obs = crate::metering::Observation::default();
            decoder.event_observed(&start, Some(&mut obs)).unwrap();
            assert!(!obs.invalid_usage);
            assert_eq!(obs.usage.totals.input_tokens, Some(12));
            let delta = event(
                json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},
                "usage":usage}),
            );
            assert!(matches!(
                decoder.event_observed(&delta, Some(&mut obs)),
                Err(Error::Limit("reported token usage overflow"))
            ));
            assert!(obs.invalid_usage);
            assert_eq!(obs.usage.totals.input_tokens, None);
            assert_eq!(obs.usage.totals.output_tokens, output);
            assert_eq!(obs.usage.cache_read, Some(reads));
        }
    }

    #[test]
    fn unsupported_stop_preserves_usage_and_takes_precedence_over_overflow() {
        let [refusal, _] = end("refusal");
        let [context_limit, _] = end("model_context_window_exceeded");
        let overflow = event(json!({
            "type":"message_delta","delta":{"stop_reason":"refusal"},
            "usage":{"output_tokens":7,"cache_read_input_tokens":u64::MAX}
        }));
        let omitted = event(json!({"type":"message_delta","delta":{"stop_reason":"refusal"}}));
        for (delta, input, output) in [
            (omitted, Some(12), 0),
            (refusal, Some(12), 7),
            (context_limit, Some(12), 7),
            (overflow, None, 7),
        ] {
            let mut decoder = Decoder::new(false, "claude-test", &profile());
            let mut obs = crate::metering::Observation::default();
            decoder.event_observed(&begin(), Some(&mut obs)).unwrap();
            assert!(matches!(
                decoder.event_observed(&delta, Some(&mut obs)),
                Err(Error::Protocol("unsupported Anthropic stop reason"))
            ));
            assert_eq!(obs.usage.totals.input_tokens, input);
            assert_eq!(obs.usage.totals.output_tokens, Some(output));
            assert_eq!(obs.invalid_usage, input.is_none());
        }
    }

    #[test]
    fn unclosed_block_preserves_usage_and_takes_precedence_over_overflow() {
        let start = begin_with_usage(json!({"input_tokens":12,"output_tokens":9}));
        let open = event(json!({"type":"content_block_start","index":0,
            "content_block":{"type":"text","text":"Hi"}}));
        let reject = |delta: &str| {
            let mut decoder = Decoder::new(false, "claude-test", &profile());
            let mut obs = crate::metering::Observation::default();
            decoder.event_observed(&start, Some(&mut obs)).unwrap();
            decoder.event(&open).unwrap();
            assert!(matches!(
                decoder.event_observed(delta, Some(&mut obs)),
                Err(Error::Protocol(
                    "Anthropic message_delta with unclosed blocks"
                ))
            ));
            obs
        };

        // An unrecognized stop supplies no new evidence.
        let [unknown, _] = end("unknown");
        assert_eq!(reject(&unknown).usage.totals.output_tokens, Some(9));

        let [corrected, _] = end("end_turn");
        let obs = reject(&corrected);
        assert_eq!(obs.usage.totals.output_tokens, Some(7));
        assert!(!obs.invalid_usage);

        let omitted = event(json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}));
        let obs = reject(&omitted);
        assert_eq!(obs.usage.totals.output_tokens, Some(9));
        assert!(!obs.invalid_usage);

        let overflow = event(json!({
            "type":"message_delta","delta":{"stop_reason":"end_turn"},
            "usage":{"output_tokens":7,"cache_read_input_tokens":u64::MAX}
        }));
        let obs = reject(&overflow);
        assert!(obs.invalid_usage);
        assert_eq!(obs.usage.totals.input_tokens, None);
        assert_eq!(obs.usage.totals.output_tokens, Some(7));
        assert_eq!(obs.usage.cache_read, Some(u64::MAX));
    }

    #[test]
    fn accepted_delta_without_output_does_not_confirm_the_start_count() {
        let mut decoder = Decoder::new(false, "claude-test", &profile());
        let mut obs = crate::metering::Observation::default();
        decoder.event_observed(&begin(), Some(&mut obs)).unwrap();
        let delta = event(json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}));
        decoder.event_observed(&delta, Some(&mut obs)).unwrap();
        assert_eq!(obs.usage.totals.output_tokens, None);
        assert!(!obs.invalid_usage);
    }

    #[test]
    fn rejected_start_usage_preserves_only_independent_counts() {
        for writes in [json!(u64::MAX), json!("unknown")] {
            let count = writes.as_u64();
            let start = begin_with_usage(json!({"input_tokens":12,"output_tokens":0,
                "cache_creation_input_tokens":writes}));
            let mut decoder = Decoder::new(false, "claude-test", &profile());
            let mut obs = crate::metering::Observation::default();
            let error = decoder.event_observed(&start, Some(&mut obs)).unwrap_err();
            assert!(matches!(
                (count, error),
                (Some(_), Error::Limit("reported token usage overflow"))
                    | (None, Error::Protocol("invalid Anthropic cache token usage"))
            ));
            assert!(obs.invalid_usage);
            assert_eq!(obs.usage.totals.input_tokens, None);
            assert_eq!(obs.usage.totals.output_tokens, Some(0));
            assert_eq!(obs.usage.cache_write, count);
        }
    }

    #[test]
    fn cache_and_ordinary_input_counters_update_independently() {
        let first = json!({"type":"message_start","message":{"type":"message","role":"assistant","model":"claude-test",
            "usage":{"input_tokens":5,"cache_read_input_tokens":3,"cache_creation_input_tokens":9,
            "cache_creation":{"ephemeral_1h_input_tokens":4,"ephemeral_5m_input_tokens":5}}}});
        for (usage, expected) in [
            (json!({"output_tokens":7}), 17),
            (json!({"output_tokens":7,"input_tokens":6}), 18),
            (json!({"output_tokens":7,"cache_read_input_tokens":0}), 14),
        ] {
            let mut decoder = Decoder::new(false, "claude-test", &profile());
            let mut obs = crate::metering::Observation::default();
            let delta =
                json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":usage});
            for data in [&first, &delta] {
                decoder
                    .event_observed(&data.to_string(), Some(&mut obs))
                    .unwrap();
            }
            assert_eq!(obs.usage.totals.input_tokens, Some(expected));
            assert_eq!(obs.usage.totals.output_tokens, Some(7));
            assert_eq!((obs.usage.write_5m, obs.usage.write_1h), (Some(5), Some(4)));
        }
    }

    #[test]
    fn write_ttl_needs_a_parent_for_inclusive_message_usage() {
        let start = begin_with_usage(json!({"input_tokens":1,
            "cache_creation":{"ephemeral_5m_input_tokens":2}}));
        let ordinary = begin();
        let [_, stop] = end("end_turn");
        for (first, usage, expected) in [
            (
                &ordinary,
                json!({"output_tokens":7,"cache_creation":{"ephemeral_1h_input_tokens":3}}),
                None,
            ),
            (&start, json!({"output_tokens":7}), None),
            (
                &start,
                json!({"output_tokens":7,"cache_creation":{"ephemeral_1h_input_tokens":0}}),
                None,
            ),
            (
                &start,
                json!({"output_tokens":7,"cache_creation":{"ephemeral_5m_input_tokens":0}}),
                Some(1),
            ),
            (
                &start,
                json!({"output_tokens":7,"cache_creation_input_tokens":3}),
                Some(4),
            ),
        ] {
            let mut decoder = Decoder::new(false, "claude-test", &profile());
            decoder.event(first).unwrap();
            let delta = event(
                json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":usage}),
            );
            decoder.event(&delta).unwrap();
            decoder.event(&stop).unwrap();
            let usage = decoder.finish().unwrap().meta().usage;
            assert_eq!(
                (usage.input_tokens, usage.output_tokens),
                (expected, Some(7))
            );
        }
    }

    #[test]
    fn streaming_text_and_usage_are_bounded_and_complete() {
        let profile = profile();
        let mut decoder = Decoder::new(false, "claude-test", &profile);
        let mut events = vec![
            begin(),
            event(
                json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":"Hi "}}),
            ),
            event(
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"there"}}),
            ),
            event(json!({"type":"content_block_stop","index":0})),
        ];
        events.extend(end("end_turn"));
        assert_eq!(pass(&mut decoder, &events).unwrap(), "Hi there");
        let result = decoder.finish().unwrap();
        assert_eq!(result.meta().finish_reason, "stop");
        assert_eq!(result.meta().usage.input_tokens, Some(12));
        assert_eq!(result.meta().usage.output_tokens, Some(7));
        assert!(result.tool_calls().is_empty());
        assert!(result.provider_context.is_none());
    }
    #[test]
    fn partial_json_tools_and_signed_thinking_continue_exactly_for_same_model() {
        let profile = profile();
        let mut decoder = Decoder::new(true, "claude-test", &profile);
        let events = vec![
            begin(),
            event(
                json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}),
            ),
            event(
                json!({"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"private thoughts"}}),
            ),
            event(
                json!({"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"signed-token"}}),
            ),
            event(json!({"type":"content_block_stop","index":0})),
            event(
                json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_123","name":"read","input":{}}}),
            ),
            event(
                json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path\":"}}),
            ),
            event(
                json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"\"a.txt\"}"}}),
            ),
            event(json!({"type":"content_block_stop","index":1})),
            end("tool_use")[0].clone(),
            end("tool_use")[1].clone(),
        ];
        assert!(pass(&mut decoder, &events).unwrap().is_empty());
        let mut result = decoder.finish().unwrap();
        assert_eq!(result.meta().finish_reason, "tool_calls");
        assert_eq!(result.tool_calls().len(), 1);
        assert_eq!(result.tool_calls()[0].id, "toolu_123");
        assert_eq!(result.tool_calls()[0].arguments, json!({"path":"a.txt"}));
        let mut assistant = Message::text(1, Role::Assistant, "");
        assistant.tool_calls = result.tool_calls().to_vec();
        assistant.provider_context = result.provider_context.clone();
        let mut answer = Message::text(2, Role::Tool, "the contents");
        answer.tool_call_id = Some("toolu_123".into());
        let built = body(
            &profile,
            &[assistant.clone(), answer.clone()],
            "claude-test",
            &[tool()],
        )
        .unwrap();
        assert_eq!(built["tools"][0]["input_schema"], tool().parameters);
        assert_eq!(
            built["messages"][0]["content"][0]["signature"],
            "signed-token"
        );
        assert_eq!(
            built["messages"][0]["content"][0]["thinking"],
            "private thoughts"
        );
        assert_eq!(built["messages"][0]["content"][1]["type"], "tool_use");
        assert_eq!(
            built["messages"][1]["content"][0]["tool_use_id"],
            "toolu_123"
        );
        assert!(serde_json::to_string(&assistant)
            .unwrap()
            .find("signed-token")
            .is_none());
        assert!(body(
            &profile,
            &[assistant.clone(), answer.clone()],
            "different-model",
            &[]
        )
        .is_err());
        // A signed block from a manual-budget Turn must not change budgets mid-round.
        let budget = |budget_tokens| {
            profile
                .resolve_request(
                    "claude-test",
                    &crate::config::RequestOptions {
                        options: Some(crate::config::GenerationOptions::Anthropic {
                            budget_tokens,
                        }),
                        ..Default::default()
                    },
                )
                .unwrap()
        };
        let scope = |tokens, messages: &[Message]| {
            super::super::Continuation::new(&profile, "claude-test", budget(tokens), None, messages)
                .unwrap()
        };
        scope(1024, &[]).bind(&mut result).unwrap();
        let mut bound = assistant.clone();
        bound.provider_context = result.provider_context;
        let history = [bound, answer.clone()];
        let follow = |tokens| {
            body_with_parts(
                &profile,
                budget(tokens),
                &history,
                "claude-test",
                &[tool()],
                None,
                Some(&scope(tokens, &history)),
            )
        };
        assert_eq!(follow(1024).unwrap()["messages"], built["messages"]);
        assert!(follow(2048).is_err());

        let mut different_destination = profile.clone();
        different_destination.base_url = "https://gateway.example/v1".into();
        assert!(body(
            &different_destination,
            &[assistant, answer],
            "claude-test",
            &[]
        )
        .is_err());
    }
    #[test]
    fn tool_result_pairing_is_native_anthropic_user_content() {
        let profile = profile();
        let mut assistant = Message::text(1, Role::Assistant, "I'll check");
        assistant.tool_calls = vec![
            ToolCall {
                id: "toolu_a".into(),
                name: "read".into(),
                arguments: json!({"path":"x"}),
            },
            ToolCall {
                id: "toolu_b".into(),
                name: "read".into(),
                arguments: json!({"path":"y"}),
            },
        ];
        let mut a = Message::text(2, Role::Tool, "first");
        a.tool_call_id = Some("toolu_a".into());
        let mut b = Message::text(3, Role::Tool, "ERROR: failed");
        b.tool_call_id = Some("toolu_b".into());
        let payload = body(
            &profile,
            &[
                Message::text(0, Role::System, "system rules"),
                Message::text(0, Role::User, "check files"),
                assistant,
                a,
                b,
            ],
            "claude-test",
            &[tool()],
        )
        .unwrap();
        assert_eq!(payload["system"], "system rules");
        assert_eq!(payload["max_tokens"], 4096);
        assert_eq!(payload["messages"].as_array().unwrap().len(), 3);
        assert_eq!(payload["messages"][1]["content"][0]["type"], "text");
        assert_eq!(payload["messages"][1]["content"][1]["type"], "tool_use");
        assert_eq!(
            payload["messages"][2]["content"].as_array().unwrap().len(),
            2
        );
        assert_eq!(payload["messages"][2]["content"][1]["is_error"], true);
    }
    #[test]
    fn interleaved_thinking_and_multiple_tools_preserve_exact_provider_block_order() {
        let profile = profile();
        let mut stream = Decoder::new(true, "claude-test", &profile);
        let packets = vec![
            begin(),
            event(json!({"type":"content_block_start","index":0,
                "content_block":{"type":"text","text":"First "}})),
            event(json!({"type":"content_block_stop","index":0})),
            event(json!({"type":"content_block_start","index":1,
                "content_block":{"type":"tool_use","id":"toolu_a","name":"read","input":{"path":"a"}}})),
            event(json!({"type":"content_block_stop","index":1})),
            event(json!({"type":"content_block_start","index":2,
                "content_block":{"type":"thinking","thinking":"","signature":""}})),
            event(json!({"type":"content_block_delta","index":2,
                "delta":{"type":"signature_delta","signature":"secret-signature"}})),
            event(json!({"type":"content_block_stop","index":2})),
            event(json!({"type":"content_block_start","index":3,
                "content_block":{"type":"text","text":"next "}})),
            event(json!({"type":"content_block_stop","index":3})),
            event(json!({"type":"content_block_start","index":4,
                "content_block":{"type":"tool_use","id":"toolu_b","name":"read","input":{"path":"b"}}})),
            event(json!({"type":"content_block_stop","index":4})),
            end("tool_use")[0].clone(),
            end("tool_use")[1].clone(),
        ];
        let text = pass(&mut stream, &packets).unwrap();
        assert_eq!(text, "First next ");
        let result = stream.finish().unwrap();
        let mut assistant = Message::text(1, Role::Assistant, text);
        assistant.tool_calls = result.tool_calls().to_vec();
        assistant.provider_context = result.provider_context;
        let payload = body(&profile, &[assistant.clone()], "claude-test", &[tool()]).unwrap();
        let blocks = payload["messages"][0]["content"].as_array().unwrap();
        assert_eq!(
            blocks
                .iter()
                .map(|b| b["type"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["text", "tool_use", "thinking", "text", "tool_use"]
        );
        assert_eq!(blocks[2]["signature"], "secret-signature");
        let mut forged = assistant.clone();
        forged.content.push_str("tamper");
        assert!(body(&profile, &[forged], "claude-test", &[]).is_err());
        let mut forged_tool = assistant;
        forged_tool.tool_calls[0].arguments = json!({"path":"elsewhere"});
        assert!(body(&profile, &[forged_tool], "claude-test", &[]).is_err());
    }

    #[test]
    fn schema_tool_release_requires_an_argument_object() {
        let p = profile();
        let decode = |initial: Option<Value>, partial: &str, stop| {
            let mut decoder = Decoder::new(true, "claude-test", &p);
            decoder.structured_answer = true;
            let mut block = json!({"type":"tool_use","id":"toolu_1","name":"read"});
            if let Some(input) = initial {
                block["input"] = input;
            }
            let mut events = vec![
                begin(),
                event(json!({"type":"content_block_start","index":0,"content_block":block})),
                event(json!({"type":"content_block_delta","index":0,
                    "delta":{"type":"input_json_delta","partial_json":partial}})),
                event(json!({"type":"content_block_stop","index":0})),
            ];
            events.extend(end(stop));
            assert!(pass(&mut decoder, &events)?.is_empty());
            decoder.finish()
        };
        let partial = r#"{"path":"a"#;
        for (stop, reason) in [("max_tokens", "length"), ("refusal", "refusal")] {
            for (initial, delta) in [(Some(json!({})), partial), (None, "")] {
                let reply = decode(initial, delta, stop).unwrap();
                assert_eq!(reply.meta().finish_reason, reason);
                assert_eq!(reply.meta().usage.input_tokens, Some(12));
                assert_eq!(reply.meta().usage.output_tokens, Some(7));
                assert!(reply.tool_calls().is_empty() && reply.provider_context.is_none());
            }
        }
        assert!(matches!(
            decode(None, "", "tool_use"),
            Err(Error::Protocol(_))
        ));
        let large = json!({"path":"x".repeat(MAX_TOOL_ARGUMENT_BYTES)});
        assert!(matches!(
            decode(Some(large), "", "refusal"),
            Err(Error::Limit(_))
        ));
        assert!(decode(Some(json!({})), partial, "tool_use").is_err());
        assert!(decode(None, r#"{"x":1,"\u0078":2}"#, "tool_use").is_err());
        let complete = r#"{"path":"a"}"#;
        assert!(decode(Some(json!({"path":"b"})), complete, "tool_use").is_err());
        for (initial, delta, expected) in [
            (Some(json!({})), "", json!({})),
            (None, complete, json!({"path":"a"})),
            (Some(json!({"path":"a"})), complete, json!({"path":"a"})),
        ] {
            let reply = decode(initial, delta, "tool_use").unwrap();
            assert_eq!(reply.tool_calls().len(), 1);
            assert_eq!(reply.tool_calls()[0].arguments, expected);
        }
    }

    #[test]
    fn malformed_partial_unsafe_or_unsigned_stream_cannot_dispatch_tools() {
        let profile = profile();
        let mut no_tools = Decoder::new(false, "claude-test", &profile);
        no_tools.event(&begin()).unwrap();
        assert!(no_tools
            .event(&event(json!({"type":"content_block_start","index":0,
            "content_block":{"type":"tool_use","id":"1","name":"read","input":{}}})))
            .is_err());
        let mut incomplete = Decoder::new(true, "claude-test", &profile);
        incomplete.event(&begin()).unwrap();
        incomplete
            .event(&event(json!({"type":"content_block_start","index":0,
            "content_block":{"type":"tool_use","id":"toolu_1","name":"read","input":{}}})))
            .unwrap();
        incomplete
            .event(&event(json!({"type":"content_block_delta","index":0,
            "delta":{"type":"input_json_delta","partial_json":"{bad"}})))
            .unwrap();
        incomplete
            .event(&event(json!({"type":"content_block_stop","index":0})))
            .unwrap();
        pass(&mut incomplete, &end("tool_use")).unwrap();
        assert!(incomplete.finish().is_err());
        let mut truncated = Decoder::new(true, "claude-test", &profile);
        truncated.event(&begin()).unwrap();
        assert!(truncated.finish().is_err());
        let mut unsigned = Decoder::new(true, "claude-test", &profile);
        let mut events = vec![
            begin(),
            event(json!({"type":"content_block_start","index":0,
            "content_block":{"type":"thinking","thinking":"","signature":""}})),
            event(json!({"type":"content_block_stop","index":0})),
        ];
        events.extend(end("end_turn"));
        pass(&mut unsigned, &events).unwrap();
        assert!(unsigned.finish().is_err());
        let gateway = crate::config::Preset::named("moonshot-anthropic")
            .unwrap()
            .profile();
        let mut compatible = Decoder::new(true, "claude-test", &gateway);
        assert!(pass(&mut compatible, &events).unwrap().is_empty());
        let mut message = Message::text(1, Role::Assistant, "");
        message.provider_context = compatible.finish().unwrap().provider_context;
        assert!(private_blocks(
            &message,
            "claude-test",
            &gateway,
            message.provider_context.as_deref()
        )
        .is_ok());
        assert!(private_blocks(
            &message,
            "claude-test",
            &profile,
            message.provider_context.as_deref()
        )
        .is_err());
        let mut wrong_model = Decoder::new(false, "claude-test", &profile);
        assert!(wrong_model
            .event(&event(json!({"type":"message_start","message":{
            "type":"message","role":"assistant","model":"wrong"}})))
            .is_err());
    }
}
