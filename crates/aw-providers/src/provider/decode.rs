//! Bounded decoders. Tools are buffered until an explicit complete response;
//! streamed argument fragments are never execution notifications.
use super::{
    codec::{CallFault, ModelResponse, RejectedProposal, ResponseSpec},
    continuation::MAX_REASONING,
};
use crate::{config::Dialect, Error, Result};
pub use aw_agent_core::completion::{CompletionMeta, Usage};
use aw_agent_core::{
    limits::MAX_MESSAGES,
    tool::{MAX_TOOL_ARGUMENT_BYTES, MAX_TOOL_CALLS_PER_ROUND},
    ModelReply, ToolCall,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::{AtomicU64, Ordering},
};

pub(super) fn event_object(data: &str) -> Result<Value> {
    aw_agent_core::json::object(
        data.as_bytes(),
        super::framing::MAX_FRAME_BYTES,
        aw_agent_core::json::MAX_DEPTH,
    )
}

// Only after joining all fragments. ToolCall also bounds the compact encoding.
pub(super) fn joined_arguments(data: &str) -> Result<Value> {
    aw_agent_core::json::object(
        data.as_bytes(),
        MAX_TOOL_ARGUMENT_BYTES,
        aw_agent_core::json::MAX_DEPTH,
    )
    .map_err(|_| Error::Protocol("incomplete/malformed tool arguments; no execution"))
}

/// Disjoint cumulative counters can arrive in separate events. Replace only
/// reported components. The first (ordinary) count is required for a total.
pub(super) fn cumulative_tokens<const N: usize>(
    parts: &mut [Option<u64>; N],
    update: [Option<u64>; N],
) -> Result<Option<u64>> {
    for (part, next) in parts.iter_mut().zip(update) {
        if next.is_some() {
            *part = next;
        }
    }
    let Some((Some(base), details)) = parts.split_first() else {
        return Ok(None);
    };
    details
        .iter()
        .flatten()
        .try_fold(*base, |sum, &n| sum.checked_add(n))
        .map(Some)
        .ok_or(Error::Limit("reported token usage overflow"))
}

pub(crate) fn message_write_ttls(details: &Value) -> [&Value; 2] {
    [
        &details["ephemeral_5m_input_tokens"],
        &details["ephemeral_1h_input_tokens"],
    ]
}

// Chat and Responses report inclusive totals, sometimes in separate events.
fn update_totals(totals: &mut Usage, input: &Value, output: &Value) {
    totals.input_tokens = input.as_u64().or(totals.input_tokens);
    totals.output_tokens = output.as_u64().or(totals.output_tokens);
}

// Chat and Gemini can omit the sole candidate's index, never select another.
pub(super) fn single_choice(choices: &[Value]) -> Option<&Value> {
    let [choice] = choices else {
        return None;
    };
    let index = &choice["index"];
    (index.is_null() || index.as_u64() == Some(0)).then_some(choice)
}

fn check_function_kind(call: &Value) -> Result<()> {
    let kind = &call["type"];
    if !kind.is_null() && kind != "function" {
        return Err(Error::Protocol("unknown tool-call type"));
    }
    Ok(())
}

// Only missing or null reasons can use an adapter's implicit stop.
fn reported_reason(value: &Value) -> Option<&str> {
    match value {
        Value::Null => None,
        Value::String(s) => Some(s),
        _ => Some("other"),
    }
}

fn reason(s: &str) -> &'static str {
    match s {
        "stop" => "stop",
        "length" => "length",
        "content_filter" => "content_filter",
        "tool_calls" => "tool_calls",
        _ => "other",
    }
}
#[derive(Debug, Default)]
pub struct Decoded {
    pub text: Option<String>,
    pub done: bool,
}
#[derive(Default)]
struct Fragments {
    id: String,
    name: String,
    arguments: String,
    // Responses can confirm one slot while others are still streaming.
    arguments_done: bool,
}

// Additional evidence for a prepared token contract only. Never reconstruct
// these facts from the final reply or apply them to ordinary HTTP.
mod bound;
struct ChatEvidence {
    bound: Option<bound::Bound>,
    model: String,
    id: Option<String>,
    offered: Vec<String>,
    reported: bool,
}

impl ChatEvidence {
    fn event(
        &mut self,
        root: &Value,
        finished: bool,
        observation: &mut crate::metering::Observation,
        usage: Option<crate::metering::chat::OpenAiFrame<'_>>,
    ) -> Result<()> {
        if let Some(bound) = &self.bound {
            bound.envelope(root, observation)?;
        }
        let id = root["id"]
            .as_str()
            .filter(|s| {
                !s.is_empty()
                    && s.len() <= 256
                    && !s.chars().any(|c| c.is_whitespace() || c.is_control())
            })
            .ok_or(Error::Protocol("missing or invalid Chat response ID"))?;
        if self.id.get_or_insert_with(|| id.to_owned()).as_str() != id
            || root["model"].as_str() != Some(self.model.as_str())
            || observation.conflicting_route
        {
            return Err(Error::Protocol("conflicting Chat response identity"));
        }
        if root
            .get("object")
            .is_some_and(|v| v != "chat.completion.chunk")
            || !root["delta"].is_null()
            || !root["message"].is_null()
            || !root["function_call"].is_null()
            || !root["tool_calls"].is_null()
            || !root["refusal"].is_null()
            || !root["finish_reason"].is_null()
        {
            return Err(Error::Protocol("invalid Chat chunk envelope"));
        }
        let choices = root["choices"]
            .as_array()
            .ok_or(Error::Protocol("missing choices"))?;
        let terminal = match choices.as_slice() {
            [] if finished && usage.is_some() => true,
            [choice] if !finished && choice["index"].as_u64() == Some(0) => {
                let delta = &choice["delta"];
                if !choice["message"].is_null()
                    || !choice["function_call"].is_null()
                    || !choice["tool_calls"].is_null()
                    || !choice["refusal"].is_null()
                    || !choice["usage"].is_null()
                    || delta["refusal"] == ""
                    || !delta["usage"].is_null()
                    || !delta["finish_reason"].is_null()
                {
                    return Err(Error::Protocol("invalid Chat choice"));
                }
                !choice["finish_reason"].is_null()
            }
            _ => return Err(Error::Protocol("ambiguous Chat choice or usage")),
        };
        if let Some(frame) = usage {
            if !terminal {
                return Err(Error::Protocol("nonterminal Chat usage"));
            }
            let validate = self.bound.as_ref().and_then(|b| b.policy.usage_validator);
            observation.require_chat_usage(frame, validate)?;
            self.reported = true;
        }
        Ok(())
    }

    fn fragment(
        &self,
        calls: &BTreeMap<u64, Fragments>,
        index: u64,
        first_in_delta: bool,
        call: &Value,
    ) -> Result<()> {
        let next = self
            .bound
            .as_ref()
            .map_or(calls.len() as u64, |b| u64::from(b.seen.count_ones()));
        let function = &call["function"];
        if index == next {
            let id = call["id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or(Error::Protocol("missing Chat call ID"))?;
            if call["type"] != "function"
                || function["name"].as_str().is_none_or(str::is_empty)
                || calls.values().any(|prior| prior.id == id)
            {
                return Err(Error::Protocol("invalid or duplicate Chat function call"));
            }
        } else if index + 1 != next
            || !first_in_delta
            || !call["id"].is_null()
            || !function["name"].is_null()
            || !function["arguments"].is_string()
        {
            // Never concatenate two IDs, reopen a slot, or fill an earlier gap.
            return Err(Error::Protocol("ambiguous Chat tool-call fragment"));
        }
        Ok(())
    }
}

// Direct decoders can outlive a failed input call, unlike the HTTP body
// that drops its decoder on failure. Never let a later terminal revive it.
#[derive(Default, PartialEq, Eq)]
enum StreamState {
    #[default]
    Open,
    Ended,
    Rejected,
}

#[derive(Default)]
pub struct OpenAiDecoder {
    pub meta: CompletionMeta,
    metered: Option<Box<ChatEvidence>>,
    allow_tools: bool,
    calls: BTreeMap<u64, Fragments>,
    state: StreamState,
    pub(super) structured_answer: bool,
    refused: bool,
    extended_finish: bool,
    capture_reasoning: bool,
    saw_reasoning: bool,
    saw_text: bool,
    reasoning: String,
}
impl OpenAiDecoder {
    pub(super) fn require_metering(&mut self, model: &str, tools: &[aw_agent_core::ToolSpec]) {
        self.metered = Some(Box::new(ChatEvidence {
            bound: None,
            model: model.to_owned(),
            id: None,
            offered: tools.iter().map(|tool| tool.name.clone()).collect(),
            reported: false,
        }));
    }

    pub(super) fn check_sse_line(&self, line: &str) -> Result<()> {
        // A named error event or an unframed record must not disappear as
        // ignored SSE metadata in a metered proof. Allow keepalive comments.
        if self.metered.is_some()
            && !line.is_empty()
            && !line.starts_with(':')
            && !line.starts_with("data:")
        {
            return Err(Error::Protocol("unexpected metered Chat SSE field"));
        }
        Ok(())
    }

    pub(super) fn for_chat(allow_tools: bool, format: Dialect) -> Self {
        Self {
            extended_finish: format == Dialect::Zai,
            capture_reasoning: allow_tools && format.reasoning_content(),
            ..Self::with_tools(allow_tools)
        }
    }
    pub fn with_tools(allow: bool) -> Self {
        Self {
            allow_tools: allow,
            ..Self::default()
        }
    }
    pub fn event(&mut self, data: &str) -> Result<Decoded> {
        self.event_observed(data, None)
            .inspect_err(|_| self.state = StreamState::Rejected)
    }

    pub(super) fn event_observed(
        &mut self,
        data: &str,
        observation: Option<&mut crate::metering::Observation>,
    ) -> Result<Decoded> {
        if self.state != StreamState::Open {
            return Err(Error::Protocol("data after provider completion"));
        }
        if data.trim() == "[DONE]" {
            if let Some(proof) = &self.metered {
                if data != "[DONE]" || !proof.reported {
                    return Err(Error::Protocol("missing terminal Chat evidence"));
                }
                let has_calls = if let Some(b) = &proof.bound {
                    b.terminal(&self.meta.finish_reason, self.saw_text)?;
                    b.seen != 0
                } else {
                    !self.calls.is_empty()
                };
                match self.meta.finish_reason.as_str() {
                    "tool_calls" if !self.refused && has_calls => {}
                    "stop" if (self.saw_text || self.refused) && !has_calls => {}
                    "content_filter" if !has_calls => {}
                    "length" if !self.refused && !has_calls => {}
                    _ => return Err(Error::Protocol("inconsistent Chat finish")),
                }
            }
            if self.refused && !self.structured_answer && self.meta.finish_reason == "tool_calls" {
                return Err(Error::Protocol("Chat refusal with tool finish"));
            }
            let filtered = self.structured_answer && self.meta.finish_reason == "content_filter";
            if self.refused || filtered {
                self.meta.finish_reason = "refusal".into();
            }
            if self.structured_answer {
                if self.meta.finish_reason.is_empty() {
                    self.meta.finish_reason = "other".into();
                }
                if !self.meta.complete() && self.meta.finish_reason != "tool_calls" {
                    self.calls.clear();
                }
            }
            if !self.calls.is_empty() && self.meta.finish_reason != "tool_calls" {
                return Err(Error::Protocol(
                    "tool stream ended without explicit tool_calls finish",
                ));
            }
            if self.meta.finish_reason.is_empty() {
                self.meta.finish_reason = "stop".into();
            }
            self.state = StreamState::Ended;
            return Ok(Decoded {
                text: None,
                done: true,
            });
        }
        if data.is_empty() && self.metered.is_none() {
            return Ok(Decoded::default());
        }
        let bound = self.metered.as_ref().and_then(|p| p.bound.as_ref());
        let mut o = match bound {
            Some(b) => aw_agent_core::json::object(
                data.as_bytes(),
                super::framing::MAX_FRAME_BYTES,
                b.policy.json.depth,
            ),
            None => event_object(data),
        }
        .map_err(|_| Error::Protocol("invalid chat-completions JSON"))?;
        let choices = o.get("choices").and_then(Value::as_array);
        let choice = choices.and_then(|items| single_choice(items));
        let delta = choice.and_then(|c| c.get("delta"));
        let reasoning = delta
            .and_then(|d| d.get("reasoning_content"))
            .filter(|v| !v.is_null());
        if let Some(obs) = observation {
            if let Some(b) = bound {
                b.observe(&o, obs);
            }
            if self.metered.as_ref().is_some_and(|proof| proof.reported) {
                // Keep the first report. A second one is ambiguous even if identical.
                obs.openai_metadata(&o, data, false);
                obs.invalid_usage |= !o["usage"].is_null();
                return Err(Error::Protocol("data after terminal Chat usage"));
            }
            let aliases = bound.map(|b| b.policy.aliases).unwrap_or_default();
            let usage = obs.openai_frame(&o, data, false, aliases);
            // A rejected frame can still report inclusive output. Observe
            // the split evidence without accepting or retaining the delta.
            obs.saw_reasoning |= self.meta.finish_reason.is_empty()
                && [reasoning, delta.and_then(|d| d.get("reasoning"))]
                    .into_iter()
                    .flatten()
                    .any(|v| v.as_str().is_some_and(|s| !s.is_empty()));
            if let Some(proof) = &mut self.metered {
                proof.event(&o, !self.meta.finish_reason.is_empty(), obs, usage)?;
                if proof.reported {
                    self.meta.usage.clone_from(&obs.usage.totals);
                }
            }
        }
        if o.get("error").is_some_and(|v| !v.is_null()) {
            return Err(Error::Protocol("provider error event (body withheld)"));
        }
        if self.metered.is_none() {
            if let Some(u) = o.get("usage") {
                update_totals(
                    &mut self.meta.usage,
                    &u["prompt_tokens"],
                    &u["completion_tokens"],
                );
            }
        }
        let choices = choices.ok_or(Error::Protocol("missing choices"))?;
        if choices.is_empty() {
            return Ok(Decoded::default());
        }
        if !self.meta.finish_reason.is_empty() {
            return Err(Error::Protocol("choice after Chat finish reason"));
        }
        let choice = choice.ok_or(Error::Protocol("multiple choices unsupported"))?;
        let d = delta.ok_or(Error::Protocol("missing delta"))?;
        if !d.is_object()
            || !choice["error"].is_null()
            || !d["error"].is_null()
            || !d["audio"].is_null()
            || !d["images"].is_null()
            || (!d["role"].is_null() && d["role"] != "assistant")
        {
            return Err(Error::Protocol("invalid Chat delta"));
        }
        if let Some(part) = d.get("refusal").filter(|v| !v.is_null()) {
            let part = part
                .as_str()
                .ok_or(Error::Protocol("invalid refusal delta"))?;
            self.refused |= !part.is_empty();
            if let Some(b) = self.metered.as_mut().and_then(|p| p.bound.as_mut()) {
                b.refuse(part)?;
            }
        }
        if let Some(part) = reasoning {
            let part = part
                .as_str()
                .ok_or(Error::Protocol("invalid chat continuation delta"))?;
            self.saw_reasoning |= !part.is_empty();
            if self.capture_reasoning {
                if self.reasoning.len().saturating_add(part.len()) > MAX_REASONING {
                    return Err(Error::Limit("chat continuation exceeds 128 KiB"));
                }
                self.reasoning.push_str(part);
            }
        }
        if d.get("function_call").is_some_and(|v| !v.is_null()) {
            return Err(Error::Protocol("legacy function_call protocol unsupported"));
        }
        if let Some(calls) = d.get("tool_calls").filter(|v| !v.is_null()) {
            let array = calls
                .as_array()
                .ok_or(Error::Protocol("invalid tool delta"))?;
            if !array.is_empty() && !self.allow_tools {
                return Err(Error::Protocol("tools not enabled"));
            }
            for (position, call) in array.iter().enumerate() {
                let index = call
                    .get("index")
                    .and_then(Value::as_u64)
                    .ok_or(Error::Protocol("tool delta has no index"))?;
                if index >= MAX_TOOL_CALLS_PER_ROUND as u64 {
                    return Err(Error::Limit("too many tool calls"));
                }
                if let Some(proof) = &mut self.metered {
                    if !proof.bound.as_ref().is_some_and(|b| b.policy.indexed) {
                        proof.fragment(&self.calls, index, position == 0, call)?;
                    }
                    if let Some(bound) = &mut proof.bound {
                        bound.fragment(&mut self.calls, index, call)?;
                        continue;
                    }
                }
                check_function_kind(call)?;
                let f = self.calls.entry(index).or_default();
                append(&mut f.id, call.get("id"), 128)?;
                if let Some(fun) = call.get("function") {
                    if !fun.is_object() {
                        return Err(Error::Protocol("invalid tool function delta"));
                    }
                    append(&mut f.name, fun.get("name"), 128)?;
                    append(
                        &mut f.arguments,
                        fun.get("arguments"),
                        MAX_TOOL_ARGUMENT_BYTES,
                    )?;
                }
            }
        }
        if let Some(r) = reported_reason(&choice["finish_reason"]) {
            if r == "tool_calls" && !self.allow_tools {
                return Err(Error::Protocol("tools not enabled"));
            }
            self.meta.finish_reason = match r {
                "model_context_window_exceeded" if self.extended_finish => "length",
                "sensitive" if self.extended_finish => "content_filter",
                _ => reason(r),
            }
            .into();
        }
        let text = take_text(o["choices"][0]["delta"].get_mut("content"))?;
        self.saw_text |= text.as_deref().is_some_and(|value| !value.is_empty());
        Ok(Decoded { text, done: false })
    }
    pub fn finish(self) -> Result<ModelReply> {
        self.finish_response(None)?.into_reply()
    }

    pub(super) fn finish_response(
        mut self,
        spec: Option<&ResponseSpec<'_>>,
    ) -> Result<ModelResponse> {
        if self.state != StreamState::Ended {
            return Err(Error::Protocol(
                "stream ended without its completion marker",
            ));
        }
        if self.saw_reasoning && !self.saw_text && self.calls.is_empty() && self.meta.complete() {
            return Err(Error::Protocol(
                "Chat returned private reasoning without a visible answer",
            ));
        }
        if let Some(bound) = self.metered.as_mut().and_then(|proof| proof.bound.take()) {
            return bound.finish(
                self.calls,
                self.meta,
                spec.ok_or(Error::Protocol("missing response spec"))?,
            );
        }
        let call_count = self.calls.len();
        let mut calls = Vec::with_capacity(call_count);
        for (position, (index, c)) in self.calls.into_iter().enumerate() {
            if index != position as u64 {
                return Err(Error::Protocol("missing Chat tool-call fragment"));
            }
            let arguments = match joined_arguments(&c.arguments) {
                Ok(arguments) => arguments,
                Err(_) if self.metered.is_some() => {
                    // Validate the original ID/name without admitting this call.
                    ToolCall {
                        id: c.id,
                        name: c.name,
                        arguments: Value::Object(Default::default()),
                    }
                    .validate_envelope()?;
                    continue;
                }
                Err(error) => return Err(error),
            };
            calls.push(ToolCall {
                id: c.id,
                name: c.name,
                arguments,
            });
        }
        if self.meta.finish_reason == "tool_calls" && call_count == 0 {
            return Err(Error::Protocol("tool finish without a call"));
        }
        if calls.len() != call_count {
            // A malformed sibling identity rules out a correctable rejection.
            for call in calls {
                call.validate_envelope()?;
            }
            return Ok(ModelResponse::Rejected(RejectedProposal::new(
                call_count,
                CallFault::InvalidArguments,
            )?));
        }
        let provider_context =
            (!calls.is_empty() && !self.reasoning.is_empty()).then_some(self.reasoning);
        let reply = ModelReply::from_parts(self.meta, calls, provider_context)?;
        if let Some(proof) = self.metered {
            if reply
                .tool_calls()
                .iter()
                .any(|c| !proof.offered.contains(&c.name))
            {
                return Ok(ModelResponse::Rejected(RejectedProposal::new(
                    call_count,
                    CallFault::UnofferedFunction,
                )?));
            }
        }
        Ok(ModelResponse::Reply(reply))
    }
}
#[derive(Default)]
pub struct ResponsesDecoder {
    pub meta: CompletionMeta,
    pub(super) structured_answer: bool,
    state: StreamState,
    refused: bool,
    allow_tools: bool,
    calls: BTreeMap<u64, Fragments>,
    non_function_slots: BTreeSet<u64>,
    invalid_confirmation: bool,
    reasoning: String,
    missing_continuation: bool,
}

fn responses_media(kind: &str) -> bool {
    matches!(
        kind,
        "image_generation_call"
            | "output_image"
            | "output_audio"
            | "output_video"
            | "audio"
            | "audio_transcript"
            | "output_audio_transcript"
    )
}

impl ResponsesDecoder {
    // Streams may report only the part, the enclosing item or the aggregate.
    // Even after a refusal, check the rest before releasing a terminal.
    fn observe_output(&mut self, item: &Value) -> Result<()> {
        if item["type"] == "message"
            && ((!item["role"].is_null() && item["role"] != "assistant")
                || (!item["content"].is_null() && !item["content"].is_array()))
        {
            return Err(Error::Protocol("invalid Responses assistant message"));
        }
        for part in std::iter::once(item).chain(item["content"].as_array().into_iter().flatten()) {
            match part["type"].as_str() {
                Some("refusal") => self.refused = true,
                Some(kind) if responses_media(kind) => {
                    return Err(Error::Protocol("unsupported Responses media output"))
                }
                _ => {}
            }
        }
        Ok(())
    }

    // Optional evidence may be absent, but a malformed field cannot
    // be ignored if we later release calls.
    fn confirmation_index(&mut self, event: &Value) -> Option<u64> {
        let value = &event["output_index"];
        let index = value.as_u64();
        self.invalid_confirmation |= !value.is_null() && index.is_none();
        index
    }

    fn note_non_function(&mut self, event: &Value) {
        // Indices can be sparse. One extra entry marks overflow;
        // only a reply releasing calls needs a complete check.
        if self.allow_tools && self.non_function_slots.len() <= MAX_MESSAGES {
            if let Some(index) = self.confirmation_index(event) {
                self.non_function_slots.insert(index);
            }
        }
    }

    fn confirm_calls(&mut self, response: &Value) -> Result<()> {
        // Check only calls about to be released. Structured refusals and
        // incomplete answers discard calls without confirming them.
        if !self.calls.is_empty() && self.non_function_slots.len() > MAX_MESSAGES {
            return Err(Error::Limit(
                "too many Responses output items to confirm calls",
            ));
        }
        if !self.calls.is_empty() && self.invalid_confirmation {
            return Err(Error::Protocol("invalid Responses call confirmation"));
        }
        if self
            .calls
            .keys()
            .any(|index| self.non_function_slots.contains(index))
        {
            return Err(Error::Protocol("conflicting Responses output item types"));
        }
        // Some compatible streams omit the aggregate. When present,
        // it must confirm every streamed tool, not replace it.
        if let Some(output) = response.get("output") {
            let items = output
                .as_array()
                .ok_or(Error::Protocol("invalid Responses output"))?;
            let mut confirmed = 0;
            for (index, item) in items.iter().enumerate() {
                if item["type"] == "function_call" {
                    if !self.calls.contains_key(&(index as u64)) {
                        return Err(Error::Protocol("unannounced Responses function call"));
                    }
                    self.function_item(index as u64, item, true)?;
                    confirmed += 1;
                }
            }
            if confirmed != self.calls.len() {
                return Err(Error::Protocol(
                    "Responses completion omitted a streamed call",
                ));
            }
        }
        Ok(())
    }

    fn function_item(&mut self, index: u64, item: &Value, complete: bool) -> Result<()> {
        if !self.allow_tools {
            return Err(Error::Protocol("tools not enabled"));
        }
        if self.calls.len() >= MAX_TOOL_CALLS_PER_ROUND && !self.calls.contains_key(&index) {
            return Err(Error::Limit("too many tool calls"));
        }
        let mut call = Fragments {
            arguments_done: complete,
            ..Default::default()
        };
        append(&mut call.id, item.get("call_id"), 128)?;
        append(&mut call.name, item.get("name"), 128)?;
        append(
            &mut call.arguments,
            item.get("arguments"),
            MAX_TOOL_ARGUMENT_BYTES,
        )?;
        if complete
            && (call.id.is_empty()
                || call.name.is_empty()
                || call.arguments.is_empty()
                || item.get("status").is_some_and(|s| s != "completed"))
        {
            return Err(Error::Protocol("incomplete Responses function item"));
        }
        if let Some(old) = self.calls.get(&index) {
            if !complete
                || old.id != call.id
                || old.name != call.name
                || (!old.arguments.is_empty() && call.arguments != old.arguments)
            {
                return Err(Error::Protocol("conflicting Responses function items"));
            }
        }
        self.calls.insert(index, call);
        Ok(())
    }

    pub fn with_tools(allow: bool) -> Self {
        Self {
            allow_tools: allow,
            ..Self::default()
        }
    }

    pub fn event(&mut self, data: &str) -> Result<Decoded> {
        self.event_observed(data, None)
            .inspect_err(|_| self.state = StreamState::Rejected)
    }

    pub(super) fn event_observed(
        &mut self,
        data: &str,
        observation: Option<&mut crate::metering::Observation>,
    ) -> Result<Decoded> {
        self.event_captured(data, observation, None)
    }

    pub(super) fn event_captured(
        &mut self,
        data: &str,
        observation: Option<&mut crate::metering::Observation>,
        capture: Option<&mut super::compaction::Capture>,
    ) -> Result<Decoded> {
        if self.state != StreamState::Open {
            return Err(Error::Protocol("data after provider completion"));
        }
        if data.trim() == "[DONE]" {
            return Err(Error::Protocol(
                "Responses stream ended without response.completed",
            ));
        }
        if data.trim().is_empty() {
            return Ok(Decoded::default());
        }
        let mut event =
            event_object(data).map_err(|_| Error::Protocol("invalid Responses API event JSON"))?;
        if let Some(response) = event.get("response") {
            if let Some(obs) = observation {
                obs.openai(response, data, true);
            }
            if let Some(u) = response.get("usage") {
                update_totals(
                    &mut self.meta.usage,
                    &u["input_tokens"],
                    &u["output_tokens"],
                );
            }
        }
        if event.get("error").is_some_and(|e| !e.is_null()) {
            return Err(Error::Protocol("Responses API error event (body withheld)"));
        }
        let kind = event
            .get("type")
            .and_then(Value::as_str)
            .ok_or(Error::Protocol("Responses API event has no type"))?;
        let capture_reasoning = self.allow_tools && capture.is_none();
        if let Some(capture) = capture {
            capture.event(kind, &event)?;
        }
        let output_index = || {
            event
                .get("output_index")
                .and_then(Value::as_u64)
                .ok_or(Error::Protocol(
                    "Responses function call has no output index",
                ))
        };
        match kind {
            "response.output_text.delta" | "response.refusal.delta" => {
                self.note_non_function(&event);
                self.refused |= kind == "response.refusal.delta";
                Ok(Decoded {
                    text: take_text(event.get_mut("delta"))?,
                    done: false,
                })
            }
            "response.content_part.added" | "response.content_part.done" => {
                self.note_non_function(&event);
                self.observe_output(&event["part"])?;
                Ok(Decoded::default())
            }
            "response.output_text.done" | "response.refusal.done" => {
                self.note_non_function(&event);
                self.refused |= kind == "response.refusal.done";
                Ok(Decoded::default())
            }
            "response.function_call_arguments.delta" => {
                if !self.allow_tools {
                    return Err(Error::Protocol("tools not enabled"));
                }
                let index = output_index()?;
                let call = self.calls.get_mut(&index).ok_or(Error::Protocol(
                    "Responses tool delta preceded its call item",
                ))?;
                let before = call.arguments.len();
                append(
                    &mut call.arguments,
                    event.get("delta"),
                    MAX_TOOL_ARGUMENT_BYTES,
                )?;
                self.invalid_confirmation |= call.arguments_done && call.arguments.len() != before;
                Ok(Decoded::default())
            }
            "response.output_item.added" | "response.output_item.done" => {
                let complete = kind == "response.output_item.done";
                let Some(item) = event.get("item") else {
                    if complete {
                        return Ok(Decoded::default());
                    }
                    return Err(Error::Protocol("Responses output item missing"));
                };
                self.observe_output(item)?;
                if item["type"] == "function_call" {
                    self.function_item(output_index()?, item, complete)?;
                } else {
                    self.note_non_function(&event);
                    if complete && capture_reasoning && item["type"] == "reasoning" {
                        if item["encrypted_content"].as_str().is_none_or(str::is_empty) {
                            self.missing_continuation = true;
                            return Ok(Decoded::default());
                        }
                        let encoded = serde_json::to_string(item)
                            .map_err(|_| Error::Protocol("invalid Responses reasoning item"))?;
                        if self.reasoning.len() + encoded.len() + 2 > MAX_REASONING {
                            return Err(Error::Limit(
                                "provider-private reasoning continuation exceeds 128 KiB",
                            ));
                        }
                        self.reasoning
                            .push(if self.reasoning.is_empty() { '[' } else { ',' });
                        self.reasoning.push_str(&encoded);
                    }
                }
                Ok(Decoded::default())
            }
            "response.function_call_arguments.done" => {
                let index = self.confirmation_index(&event);
                let arguments = &event["arguments"];
                self.invalid_confirmation |= !arguments.is_null() && !arguments.is_string();
                if let (Some(index), Some(arguments)) = (index, arguments.as_str()) {
                    let call = self.calls.get_mut(&index).ok_or(Error::Protocol(
                        "Responses tool completion preceded its call item",
                    ))?;
                    if arguments.len() > MAX_TOOL_ARGUMENT_BYTES {
                        return Err(Error::Limit("tool delta too large"));
                    }
                    // Only an announcement can use an empty string as a placeholder.
                    self.invalid_confirmation |= arguments.is_empty();
                    call.arguments_done = true;
                    if call.arguments.is_empty() {
                        call.arguments.push_str(arguments);
                    } else if call.arguments != arguments {
                        return Err(Error::Protocol("conflicting Responses function arguments"));
                    }
                }
                Ok(Decoded::default())
            }
            "response.completed" | "response.incomplete"
                if kind == "response.completed" || self.structured_answer =>
            {
                let response = event
                    .get("response")
                    .ok_or(Error::Protocol("Responses completion missing response"))?;
                if !response.is_object()
                    || response.get("status").is_some_and(|status| {
                        status != "completed" && !(self.structured_answer && status == "incomplete")
                    })
                    || response.get("error").is_some_and(|v| !v.is_null())
                {
                    return Err(Error::Protocol(
                        "Responses terminal status is inconsistent with completion",
                    ));
                }
                if let Some(items) = response["output"].as_array() {
                    for item in items {
                        self.observe_output(item)?;
                    }
                }
                let refused = self.refused;
                self.meta.finish_reason = if self.structured_answer
                    && (kind == "response.incomplete" || response["status"] == "incomplete")
                {
                    self.calls.clear();
                    "incomplete".into()
                } else if refused && self.structured_answer {
                    self.calls.clear();
                    "refusal".into()
                } else {
                    self.confirm_calls(response)?;
                    if refused && !self.calls.is_empty() {
                        return Err(Error::Protocol("Responses refusal with function calls"));
                    }
                    if refused {
                        "refusal".into()
                    } else if self.calls.is_empty() {
                        "stop".into()
                    } else {
                        "tool_calls".into()
                    }
                };
                self.state = StreamState::Ended;
                Ok(Decoded {
                    text: None,
                    done: true,
                })
            }
            "response.incomplete" => Err(Error::Protocol(
                "Responses API returned an incomplete response",
            )),
            "response.failed" | "error" => {
                Err(Error::Protocol("Responses API error event (body withheld)"))
            }
            kind if kind
                .strip_prefix("response.")
                .and_then(|tail| tail.split('.').next())
                .is_some_and(responses_media) =>
            {
                Err(Error::Protocol("unsupported Responses media output"))
            }
            // Reasoning/continuation events, lifecycle markers, annotations and
            // completed text items are intentionally not exposed as transcript
            // text. Provider-private reasoning remains private.
            _ => Ok(Decoded::default()),
        }
    }

    pub fn finish(self) -> Result<ModelReply> {
        if self.state != StreamState::Ended {
            return Err(Error::Protocol(
                "stream ended without its completion marker",
            ));
        }
        let mut calls = Vec::new();
        for (_, call) in self.calls {
            if call.id.is_empty() || call.name.is_empty() {
                return Err(Error::Protocol("incomplete Responses function call"));
            }
            let arguments = joined_arguments(&call.arguments)?;
            let call = ToolCall {
                id: call.id,
                name: call.name,
                arguments,
            };
            call.validate_envelope()?;
            calls.push(call);
        }
        if self.meta.finish_reason == "tool_calls" && calls.is_empty() {
            return Err(Error::Protocol("tool finish without a call"));
        }
        if !calls.is_empty() && self.missing_continuation {
            return Err(Error::Protocol(
                "stateless Responses tool round lacks encrypted continuation",
            ));
        }
        let provider_context = if self.reasoning.is_empty() || calls.is_empty() {
            None
        } else {
            let mut reasoning = self.reasoning;
            reasoning.push(']');
            Some(reasoning)
        };
        ModelReply::from_parts(self.meta, calls, provider_context)
    }
}

fn append(out: &mut String, value: Option<&Value>, max: usize) -> Result<()> {
    let Some(value) = value else {
        return Ok(());
    };
    if value.is_null() {
        return Ok(());
    }
    let part = value
        .as_str()
        .ok_or(Error::Protocol("expected string delta"))?;
    if out.len().saturating_add(part.len()) > max {
        return Err(Error::Limit("tool delta too large"));
    }
    out.push_str(part);
    Ok(())
}
fn take_text(value: Option<&mut Value>) -> Result<Option<String>> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(v)) => Ok(Some(std::mem::take(v))),
        _ => Err(Error::Protocol("non-text content unsupported")),
    }
}
static OLLAMA_INVOCATION: AtomicU64 = AtomicU64::new(1);
pub struct OllamaDecoder {
    pub meta: CompletionMeta,
    pub(super) structured_answer: bool,
    allow_tools: bool,
    calls: Vec<ToolCall>,
    thinking: String,
    saw_thinking: bool,
    saw_visible_text: bool,
    state: StreamState,
    nonce: u64,
}
impl Default for OllamaDecoder {
    fn default() -> Self {
        Self {
            meta: CompletionMeta::default(),
            structured_answer: false,
            allow_tools: false,
            calls: Vec::new(),
            thinking: String::new(),
            saw_thinking: false,
            saw_visible_text: false,
            state: StreamState::Open,
            nonce: OLLAMA_INVOCATION.fetch_add(1, Ordering::Relaxed),
        }
    }
}
impl OllamaDecoder {
    pub fn with_tools(allow: bool) -> Self {
        Self {
            allow_tools: allow,
            ..Self::default()
        }
    }
    pub fn line(&mut self, line: &str) -> Result<Decoded> {
        self.line_observed(line, None)
            .inspect_err(|_| self.state = StreamState::Rejected)
    }

    pub(super) fn line_observed(
        &mut self,
        line: &str,
        mut observation: Option<&mut crate::metering::Observation>,
    ) -> Result<Decoded> {
        if line.trim().is_empty() {
            return Ok(Decoded::default());
        }
        if self.state != StreamState::Open {
            return Err(Error::Protocol("data after Ollama completion"));
        }
        let mut o = event_object(line).map_err(|_| Error::Protocol("invalid Ollama JSON"))?;
        if o.get("error").is_some_and(|v| !v.is_null()) {
            return Err(Error::Protocol("Ollama error (body withheld)"));
        }
        let done = o
            .get("done")
            .and_then(Value::as_bool)
            .ok_or(Error::Protocol("missing Ollama done flag"))?;
        // Terminal counts survive a rejected payload. Do not mark the
        // decoder complete until the message itself has passed validation.
        let usage = done.then(|| {
            let input = &o["prompt_eval_count"];
            let output = &o["eval_count"];
            let totals = Usage {
                input_tokens: input.as_u64(),
                output_tokens: output.as_u64(),
            };
            if let Some(obs) = observation.as_deref_mut() {
                obs.invalid_usage |= (!input.is_null() && totals.input_tokens.is_none())
                    || (!output.is_null() && totals.output_tokens.is_none());
                obs.ollama(&o, &totals);
            }
            totals
        });
        let mut message = o.get_mut("message").map(Value::take).unwrap_or_default();
        if (!message.is_null() && !message.is_object())
            || (!message["role"].is_null() && message["role"] != "assistant")
        {
            return Err(Error::Protocol("invalid Ollama assistant message"));
        }
        let images = &message["images"];
        if !images.is_null() && !images.as_array().is_some_and(Vec::is_empty) {
            return Err(Error::Protocol("unsupported Ollama image output"));
        }
        if let Some(array) = message.get_mut("tool_calls").filter(|v| !v.is_null()) {
            let array = array
                .as_array_mut()
                .ok_or(Error::Protocol("invalid native tool calls"))?;
            if !array.is_empty() && !self.allow_tools {
                return Err(Error::Protocol("tools not enabled"));
            }
            if self.calls.len() + array.len() > MAX_TOOL_CALLS_PER_ROUND {
                return Err(Error::Limit("too many tool calls"));
            }
            // Native Ollama emits complete argument objects, not the OpenAI
            // string fragments. Do not guess/merge two incompatible protocols.
            for item in array {
                check_function_kind(item)?;
                let f = item
                    .get_mut("function")
                    .ok_or(Error::Protocol("tool function missing"))?;
                let name = f
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or(Error::Protocol("tool name missing"))?
                    .to_owned();
                let arguments = f
                    .get_mut("arguments")
                    .map(Value::take)
                    .ok_or(Error::Protocol("tool arguments missing"))?;
                let call = ToolCall {
                    id: format!("ollama_{}_{}", self.nonce, self.calls.len()),
                    name,
                    arguments,
                };
                call.validate_envelope()?;
                self.calls.push(call);
            }
        }
        let thinking = message
            .get("thinking")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty());
        if thinking.is_some() {
            self.saw_thinking = true;
        }
        if self.allow_tools {
            append(&mut self.thinking, message.get("thinking"), MAX_REASONING)?;
        }
        let visible = take_text(message.get_mut("content"))?;
        if visible.as_deref().is_some_and(|value| !value.is_empty()) {
            self.saw_visible_text = true;
        }
        if let Some(usage) = usage {
            self.state = StreamState::Ended;
            self.meta.finish_reason = match reported_reason(&o["done_reason"]) {
                Some("content_filter" | "refusal") if self.structured_answer => "refusal",
                Some(r) => reason(r),
                None if self.structured_answer => "other",
                None => "stop",
            }
            .into();
            self.meta.usage = usage;
        } else if let Some(obs) = observation {
            obs.ollama(&o, &self.meta.usage);
        }
        Ok(Decoded {
            text: visible,
            done,
        })
    }
    pub fn finish(self) -> Result<ModelReply> {
        if self.state != StreamState::Ended {
            return Err(Error::Protocol("Ollama stream ended without completion"));
        }
        if !self.calls.is_empty()
            && !matches!(self.meta.finish_reason.as_str(), "stop" | "tool_calls")
        {
            return Err(Error::Protocol("incomplete Ollama tool round"));
        }
        if self.calls.is_empty()
            && self.saw_thinking
            && !self.saw_visible_text
            && (!self.structured_answer || self.meta.complete())
        {
            return Err(Error::Protocol(
                "Ollama returned private reasoning without a visible answer; ordinary aw turns request think=false",
            ));
        }
        let private =
            (!self.calls.is_empty() && !self.thinking.is_empty()).then_some(self.thinking);
        ModelReply::from_parts(self.meta, self.calls, private)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn responses_stream_text_and_complete() {
        let mut decoder = ResponsesDecoder::with_tools(false);
        assert_eq!(
            decoder
                .event(r#"{"type":"response.output_text.delta","delta":"hello"}"#)
                .unwrap()
                .text
                .as_deref(),
            Some("hello")
        );
        let mut obs = crate::metering::Observation::default();
        assert!(decoder
            .event_observed(r#"{"type":"response.completed","response":{"service_tier":"default","usage":{"input_tokens":7,"output_tokens":2,"input_tokens_details":{"cached_tokens":5},"output_tokens_details":{"reasoning_tokens":1},"cost":0}}}"#, Some(&mut obs))
            .unwrap().done);
        assert_eq!(obs.usage.cache_read, Some(5));
        assert_eq!(obs.usage.reasoning, Some(1));
        assert_eq!(obs.service_tier.as_deref(), Some("default"));
        assert!(
            obs.reported_charge.is_none(),
            "generic cost has no established units"
        );
        let reply = decoder.finish().unwrap();
        assert_eq!(reply.meta().usage.input_tokens, Some(7));
        assert_eq!(reply.meta().usage.output_tokens, Some(2));
        assert_eq!(reply.meta().finish_reason, "stop");
    }

    #[test]
    fn responses_structured_refusal_and_incomplete_preserve_usage_without_tool_execution() {
        for (terminal, reason, output) in [
            (
                r#"{"type":"response.completed","response":{"status":"completed","output":[{"type":"message","content":[{"type":"refusal","refusal":"declined"}]}]}}"#,
                "refusal",
                2,
            ),
            (
                r#"{"type":"response.incomplete","response":{"status":"incomplete","usage":{"output_tokens":0}}}"#,
                "incomplete",
                0,
            ),
        ] {
            let mut decoder = ResponsesDecoder::with_tools(true);
            decoder.structured_answer = true;
            decoder.event(r#"{"type":"response.in_progress","response":{"usage":{"input_tokens":13,"output_tokens":2}}}"#).unwrap();
            decoder.event(r#"{"type":"response.output_item.added","output_index":0,"item":{"type":"function_call","call_id":"c0","name":"read","arguments":""}}"#).unwrap();
            decoder.event(r#"{"type":"response.output_item.done","output_index":0,"item":{"type":"message","role":"assistant","content":[]}}"#).unwrap();
            decoder
                .event(r#"{"type":"response.output_text.delta","output_index":"1","delta":"hi"}"#)
                .unwrap();
            decoder.event(r#"{"type":"response.function_call_arguments.done","output_index":0,"arguments":{}}"#).unwrap();
            decoder.event(r#"{"type":"response.function_call_arguments.done","output_index":0,"arguments":"{"}"#).unwrap();
            decoder.event(r#"{"type":"response.function_call_arguments.delta","output_index":0,"delta":"}"}"#).unwrap();
            assert!(decoder.event(terminal).unwrap().done);
            let reply = decoder.finish().unwrap();
            assert!(reply.tool_calls().is_empty());
            assert_eq!(reply.meta().finish_reason, reason);
            assert_eq!(reply.meta().usage.input_tokens, Some(13));
            assert_eq!(reply.meta().usage.output_tokens, Some(output));
        }
    }

    #[test]
    fn responses_structured_terminal_requires_a_consistent_status() {
        let mut decoder = ResponsesDecoder::with_tools(false);
        decoder.structured_answer = true;
        assert!(decoder
            .event(r#"{"type":"response.completed","response":{"status":"failed"}}"#)
            .is_err());
        assert!(decoder.finish().is_err());
        let mut decoder = ResponsesDecoder::with_tools(false);
        decoder.structured_answer = true;
        decoder
            .event(r#"{"type":"response.content_part.done","part":{"type":"refusal"}}"#)
            .unwrap();
        decoder
            .event(r#"{"type":"response.completed","response":{"status":"completed"}}"#)
            .unwrap();
        assert_eq!(decoder.finish().unwrap().meta().finish_reason, "refusal");
    }

    #[test]
    fn responses_done_marker_without_completed_event_is_not_success() {
        let mut decoder = ResponsesDecoder::with_tools(false);
        assert!(decoder.event("[DONE]").is_err());
    }

    #[test]
    fn responses_incomplete_is_not_success() {
        let mut decoder = ResponsesDecoder::with_tools(false);
        assert!(decoder
            .event(r#"{"type":"response.completed","response":{"status":"failed"}}"#)
            .is_err());
        assert!(ResponsesDecoder::default()
            .event(
                r#"{"type":"response.incomplete","response":{"incomplete_details":{"reason":"max_output_tokens"}}}"#
            )
            .is_err());
    }

    #[test]
    fn completed_function_items_still_require_terminal_success() {
        let done = r#"{"type":"response.output_item.done","output_index":0,"item":{"type":"function_call","call_id":"c1","name":"read","arguments":"{}"}}"#;
        assert!(ResponsesDecoder::default().event(done).is_err());
        let mut truncated = ResponsesDecoder::with_tools(true);
        assert!(!truncated.event(done).unwrap().done);
        assert!(truncated.finish().is_err());
        let mut conflict = ResponsesDecoder::with_tools(true);
        conflict.event(done).unwrap();
        assert!(conflict.event(&done.replace("c1", "different")).is_err());
        assert!(conflict
            .event(r#"{"type":"response.completed","response":{}}"#)
            .is_err());
        assert!(conflict.finish().is_err());
        let mut dropped = ResponsesDecoder::with_tools(true);
        dropped.event(done).unwrap();
        assert!(dropped
            .event(r#"{"type":"response.completed","response":{"status":"completed","output":[]}}"#)
            .is_err());
        let aggregate = r#"{"type":"response.completed","response":{"status":"completed","output":[{"type":"function_call","call_id":"c1","name":"read","arguments":"{}"}]}}"#;
        let complete = r#"{"type":"response.completed","response":{"status":"completed"}}"#;
        let decode = |items: &[&str], terminal: &str| -> Result<ModelReply> {
            let mut decoder = ResponsesDecoder::with_tools(true);
            for item in items {
                assert!(!decoder.event(item)?.done);
            }
            assert!(decoder.event(terminal)?.done);
            decoder.finish()
        };
        let added = done.replace(".done", ".added");
        let message = r#"{"type":"response.output_item.done","output_index":0,"item":{"type":"message","role":"assistant","content":[]}}"#;
        let other = message.replace("\"output_index\":0", "\"output_index\":37");
        let delta = r#"{"type":"response.output_text.delta","output_index":0,"delta":"hi"}"#;
        let content = r#"{"type":"response.content_part.done","output_index":0,"part":{"type":"output_text","text":"hi"}}"#;
        let text_done = r#"{"type":"response.output_text.done","output_index":0,"text":"hi"}"#;
        let refusal = r#"{"type":"response.refusal.done","output_index":0,"refusal":"declined"}"#;
        let other_refusal = refusal.replace("\"output_index\":0", "\"output_index\":1");
        let unindexed = r#"{"type":"response.output_text.delta","delta":"hi"}"#;
        let null_index = r#"{"type":"response.output_item.added","output_index":null,"item":{"type":"message"}}"#;
        let null_arguments =
            r#"{"type":"response.function_call_arguments.done","output_index":0,"arguments":null}"#;
        let start = added.replace("{}", "");
        let omitted = r#"{"type":"response.function_call_arguments.done","output_index":0}"#;
        let args_done =
            r#"{"type":"response.function_call_arguments.done","output_index":0,"arguments":"{}"}"#;
        for reply in [
            decode(&[&start, null_arguments, omitted, args_done], complete),
            decode(&[&start, args_done, args_done, done], aggregate),
            decode(&[done], aggregate),
            decode(&[&added, null_index, unindexed, null_arguments], complete),
            decode(&[&added, done], aggregate),
            decode(&[&other, done], complete),
        ] {
            let reply = reply.unwrap();
            assert_eq!(reply.tool_calls().len(), 1);
            assert_eq!(reply.tool_calls()[0].id, "c1");
        }
        let bad_arguments =
            r#"{"type":"response.function_call_arguments.done","output_index":0,"arguments":{}}"#;
        let bad_slot = r#"{"type":"response.function_call_arguments.done","output_index":"0","arguments":"{}"}"#;
        let bad_text = r#"{"type":"response.output_text.delta","output_index":"1","delta":"hi"}"#;
        let bad_item =
            r#"{"type":"response.output_item.added","output_index":-1,"item":{"type":"message"}}"#;
        let partial_done = done.replace("{}", "{");
        let suffix =
            r#"{"type":"response.function_call_arguments.delta","output_index":0,"delta":"}"}"#;
        // Confirming slot zero doesn't close the argument stream for slot one.
        let second = r#"{"type":"response.output_item.added","output_index":1,"item":{"type":"function_call","call_id":"c2","name":"read","arguments":"{"}}"#;
        let second_suffix =
            r#"{"type":"response.function_call_arguments.delta","output_index":1,"delta":"}"}"#;
        let both = decode(&[second, done, second_suffix], complete).unwrap();
        assert_eq!(both.tool_calls().len(), 2);

        let empty_args = args_done.replace("{}", "");
        assert!(matches!(
            decode(&[&start, &empty_args, args_done], complete),
            Err(Error::Protocol(_))
        ));
        // An optional aggregate cannot erase malformed or conflicting evidence.
        for (first, second, terminal) in [
            (added.as_str(), message, aggregate),
            (&partial_done, suffix, complete),
            (&start, &empty_args, aggregate),
            (&added, bad_arguments, aggregate),
            (&added, bad_slot, complete),
            (&added, bad_text, aggregate),
            (bad_item, done, complete),
            (message, done, complete),
            (done, message, complete),
            (delta, done, complete),
            (done, content, aggregate),
            (done, text_done, complete),
            (refusal, done, complete),
            (&other_refusal, done, aggregate),
        ] {
            assert!(
                matches!(decode(&[first, second], terminal), Err(Error::Protocol(_))),
                "{first} then {second}"
            );
        }
    }

    #[test]
    fn responses_bound_distinct_slots_only_when_confirming_calls() {
        let terminal = r#"{"type":"response.completed","response":{}}"#;
        for (slots, with_call) in [
            (MAX_MESSAGES, true),
            (MAX_MESSAGES + 1, false),
            (MAX_MESSAGES + 1, true),
        ] {
            let mut decoder = ResponsesDecoder::with_tools(true);
            for index in 1..=slots {
                let item = serde_json::json!({"type":"response.output_item.done",
                    "output_index":index,"item":{"type":"message"}});
                decoder.event(&item.to_string()).unwrap();
            }
            // Repeated evidence at an existing slot costs no new entry.
            decoder
                .event(r#"{"type":"response.output_text.done","output_index":1,"text":"ok"}"#)
                .unwrap();
            if with_call {
                decoder.event(r#"{"type":"response.output_item.done","output_index":0,"item":{"type":"function_call","call_id":"c","name":"read","arguments":"{}"}}"#).unwrap();
            }
            if with_call && slots > MAX_MESSAGES {
                assert!(matches!(decoder.event(terminal), Err(Error::Limit(_))));
            } else {
                assert!(decoder.event(terminal).unwrap().done);
            }
        }
    }

    #[test]
    fn responses_reasoning_is_opaque_provider_context() {
        let mut decoder = ResponsesDecoder::with_tools(true);
        decoder
            .event(
                r#"{"type":"response.output_item.done","item":{"id":"rs_1","type":"reasoning","summary":[],"encrypted_content":"opaque"}}"#,
            )
            .unwrap();
        decoder
            .event(
                r#"{"type":"response.output_item.added","output_index":1,"item":{"type":"function_call","call_id":"call_1","name":"read","arguments":""}}"#,
            )
            .unwrap();
        decoder
            .event(
                r#"{"type":"response.function_call_arguments.done","output_index":1,"arguments":"{\"path\":\"a\"}"}"#,
            )
            .unwrap();
        decoder
            .event(r#"{"type":"response.completed","response":{"usage":{}}}"#)
            .unwrap();
        let reply = decoder.finish().unwrap();
        assert_eq!(reply.tool_calls().len(), 1);
        let private = reply.provider_context.unwrap();
        assert!(private.contains("encrypted_content"));
        assert!(private.contains("opaque"));
    }

    #[test]
    fn openai_text_then_done() {
        let mut d = OpenAiDecoder::default();
        assert_eq!(
            d.event(r#"{"choices":[{"index":0,"delta":{"content":"hi"},"finish_reason":null}]}"#)
                .unwrap()
                .text
                .as_deref(),
            Some("hi")
        );
        assert!(d.event("[DONE]").unwrap().done);
    }
    #[test]
    fn openai_usage_only() {
        let mut d = OpenAiDecoder::default();
        d.event(r#"{"choices":[],"usage":{"prompt_tokens":12,"completion_tokens":3}}"#)
            .unwrap();
        assert_eq!(d.meta.usage.input_tokens, Some(12));
    }
    #[test]
    fn length_is_not_complete() {
        let mut d = OpenAiDecoder::default();
        d.event(r#"{"choices":[{"delta":{},"finish_reason":"length"}]}"#)
            .unwrap();
        d.event("[DONE]").unwrap();
        assert!(!d.meta.complete());
    }
    #[test]
    fn tool_calls_are_not_executed() {
        assert!(OpenAiDecoder::default()
            .event(r#"{"choices":[{"delta":{"tool_calls":[{}]}}]}"#)
            .is_err());
    }
    #[test]
    fn error_payload_never_echoed() {
        let e = OpenAiDecoder::default()
            .event(r#"{"error":{"message":"SECRET"}}"#)
            .unwrap_err();
        assert!(!e.to_string().contains("SECRET"));
    }
    #[test]
    fn reasoning_is_not_output() {
        let mut decoder = OpenAiDecoder::default();
        assert!(decoder
            .event(r#"{"choices":[{"delta":{"reasoning_content":"private"}}]}"#)
            .unwrap()
            .text
            .is_none());
        decoder.event("[DONE]").unwrap();
        assert!(decoder.finish().is_err());
    }
    #[test]
    fn ollama_observes_only_typed_completion_counts() {
        for invalid in [
            r#"{"done":true,"error":"no","eval_count":9}"#,
            r#"{"done":"true","eval_count":9}"#,
        ] {
            let mut obs = crate::metering::Observation::default();
            assert!(OllamaDecoder::default()
                .line_observed(invalid, Some(&mut obs))
                .is_err());
            assert_eq!(obs.usage.totals.output_tokens, None);
        }
        let mut obs = crate::metering::Observation::default();
        let mut decoder = OllamaDecoder::default();
        decoder
            .line_observed(r#"{"done":false,"eval_count":9}"#, Some(&mut obs))
            .unwrap();
        assert_eq!(obs.usage.totals.output_tokens, None);
        assert!(!obs.invalid_usage);
        let done =
            r#"{"done":true,"prompt_eval_count":false,"eval_count":0,"message":{"content":"ok"}}"#;
        decoder.line_observed(done, Some(&mut obs)).unwrap();
        assert_eq!(decoder.finish().unwrap().meta().usage, obs.usage.totals);
        assert_eq!(obs.usage.totals.output_tokens, Some(0));
        assert!(obs.invalid_usage);
    }

    #[test]
    fn ollama_final_usage() {
        let mut d = OllamaDecoder::default();
        let v = d
            .line(r#"{"message":{"content":"ok"},"done":true,"eval_count":2}"#)
            .unwrap();
        assert!(v.done);
        assert_eq!(d.meta.usage.output_tokens, Some(2));
    }
    #[test]
    fn malformed_record_rejected() {
        assert!(OllamaDecoder::default().line("not json").is_err());
        assert!(OpenAiDecoder::default().event("{}").is_err());
    }
    #[test]
    fn missing_done_is_not_success() {
        assert!(OllamaDecoder::default()
            .line(r#"{"message":{"content":"ok"}}"#)
            .is_err());
    }
    #[test]
    fn unknown_finish_reason_is_bounded_and_incomplete() {
        use serde_json::json;
        for (reason, expected) in [
            (json!("unknown-server-value"), "other"),
            (json!(false), "other"),
            (Value::Null, "stop"),
        ] {
            let mut ollama = OllamaDecoder::default();
            ollama
                .line(
                    &json!({"message":{"content":"x"},"done":true,"done_reason":reason})
                        .to_string(),
                )
                .unwrap();
            let mut chat = OpenAiDecoder::default();
            chat.event(
                &json!({"choices":[{"delta":{"content":"x"},"finish_reason":reason}]}).to_string(),
            )
            .unwrap();
            chat.event("[DONE]").unwrap();
            let finishes = [ollama.finish().unwrap(), chat.finish().unwrap()]
                .map(|reply| reply.meta().finish_reason);
            assert_eq!(finishes, [expected, expected], "{reason}");
        }
    }
    #[test]
    fn non_text_rejected() {
        let mut chat = OpenAiDecoder::default();
        assert!(chat
            .event(r#"{"choices":[{"delta":{"content":[1]}}]}"#)
            .is_err());
        assert!(chat.event("[DONE]").is_err());
        assert!(chat.finish().is_err());
    }
}

#[cfg(test)]
mod tool_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn fragmented_openai_tool_is_buffered_until_done() {
        let mut d = OpenAiDecoder::with_tools(true);
        d.event(&json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"read","arguments":"{\"path\":"}}]},"finish_reason":null}]}).to_string()).unwrap();
        d.event(&json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"a.txt\"}"}}]},"finish_reason":"tool_calls"}]}).to_string()).unwrap();
        d.event("[DONE]").unwrap();
        let r = d.finish().unwrap();
        assert_eq!(r.tool_calls()[0].arguments, json!({"path":"a.txt"}));
    }
    #[test]
    fn duplicate_keys_in_frames_and_joined_arguments_are_rejected() {
        let mut native = OllamaDecoder::with_tools(true);
        assert!(native
            .line(r#"{"message":{"tool_calls":[{"function":{"name":"read","arguments":{"x":1,"\u0078":2}}}]},"done":true}"#)
            .is_err());

        let mut chat = OpenAiDecoder::with_tools(true);
        let first = json!({"index":0,"id":"c","function":{
            "name":"read","arguments":r#"{"path":0,"\u00"#
        }});
        let last = json!({"index":0,"function":{"arguments":r#"70ath":1}"#}});
        for (call, finish) in [(first, None), (last, Some("tool_calls"))] {
            let event = json!({"choices":[{"delta":{"tool_calls":[call]},"finish_reason":finish}]});
            chat.event(&event.to_string()).unwrap();
        }
        chat.event("[DONE]").unwrap();
        assert!(chat.finish().is_err());
    }

    #[test]
    fn incomplete_tool_json_is_never_executable() {
        let mut d = OpenAiDecoder::with_tools(true);
        d.event(&json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c","function":{"name":"read","arguments":"{"}}]},"finish_reason":"tool_calls"}]}).to_string()).unwrap();
        d.event("[DONE]").unwrap();
        assert!(d.finish().is_err());
    }
    #[test]
    fn native_tool_kind_must_not_contradict_its_function() {
        let decode = |kind: Value| -> Result<usize> {
            let mut decoder = OllamaDecoder::with_tools(true);
            let item = json!({"type":kind,"function":{"name":"read","arguments":{}}});
            decoder.line(&json!({"message":{"tool_calls":[item]},"done":true}).to_string())?;
            Ok(decoder.finish()?.tool_calls().len())
        };
        assert_eq!(decode(Value::Null).unwrap(), 1);
        assert_eq!(decode(json!("function")).unwrap(), 1);
        let results = [decode(json!("custom")), decode(json!(false))];
        assert!(
            results.iter().all(|r| matches!(r, Err(Error::Protocol(_)))),
            "{results:?}"
        );
    }

    #[test]
    fn native_argument_strings_not_guessed_as_json() {
        let mut d = OllamaDecoder::with_tools(true);
        assert!(d.line(r#"{"message":{"tool_calls":[{"function":{"name":"read","arguments":{}}},{"function":{"name":"bad","arguments":"{}"}}]},"done":true}"#).is_err());
        // A later valid terminal cannot release the accepted prefix.
        assert!(d.line(r#"{"done":true}"#).is_err());
        assert!(d.finish().is_err());
    }
    #[test]
    fn tool_call_without_finish_marker_is_rejected() {
        let mut d = OpenAiDecoder::with_tools(true);
        d.event(&json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c","function":{"name":"read","arguments":"{}"}}]},"finish_reason":null}]}).to_string()).unwrap();
        assert!(d.event("[DONE]").is_err());
    }
    #[test]
    fn contradictory_or_truncated_tool_streams_never_release_calls() {
        let mut chat = OpenAiDecoder::with_tools(true);
        chat.event(r#"{"choices":[{"delta":{},"finish_reason":"length"}]}"#)
            .unwrap();
        assert!(chat.event(r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c","function":{"name":"read","arguments":"{}"}}]},"finish_reason":"tool_calls"}]}"#).is_err());
        for done in [false, true] {
            let mut ollama = OllamaDecoder::with_tools(true);
            ollama.line(&json!({"message":{"tool_calls":[{"function":{"name":"read","arguments":{}}}]},"done":done,"done_reason":"length"}).to_string()).unwrap();
            assert!(ollama.finish().is_err());
        }
    }

    #[test]
    fn tool_call_cap_is_enforced() {
        let mut d = OpenAiDecoder::with_tools(true);
        // Shared MAX_BATCH increased from 16 to 128 in R9. The first
        // out-of-range index remains rejected without allocating 129 calls.
        assert!(d
            .event(
                &json!({"choices":[{"delta":{"tool_calls":[{
                    "index":aw_agent_core::tool::MAX_TOOL_CALLS_PER_ROUND,
                    "id":"c","function":{"name":"x","arguments":"{}"}
                }]}}]})
                .to_string()
            )
            .is_err());
    }
    #[test]
    fn thinking_only_without_tools_is_not_exposed_or_accepted_as_blank_output() {
        let mut d = OllamaDecoder::default();
        let x = d
            .line(
                &json!({"message":{"thinking":"private-chain","content":""},"done":true})
                    .to_string(),
            )
            .unwrap();
        assert!(x.text.as_deref().is_none_or(str::is_empty));
        let error = d.finish().unwrap_err().to_string();
        assert!(error.contains("without a visible answer"));
        assert!(!error.contains("private-chain"));
    }

    #[test]
    fn native_thinking_is_continuation_not_text() {
        let mut d = OllamaDecoder::with_tools(true);
        let x=d.line(&json!({"message":{"thinking":"private-continuation","tool_calls":[{"function":{"name":"read","arguments":{"path":"a"}}}]},"done":true}).to_string()).unwrap();
        assert!(x.text.is_none());
        let r = d.finish().unwrap();
        assert_eq!(r.provider_context.as_deref(), Some("private-continuation"));
        assert_eq!(r.tool_calls().len(), 1);
        assert!(!serde_json::to_string(&r)
            .unwrap()
            .contains("private-continuation"));
    }
    #[test]
    fn usage_only_trailer_is_preserved_after_tools() {
        let mut d = OpenAiDecoder::with_tools(true);
        d.event(&json!({"choices":[{"delta":{},"finish_reason":"stop"}]}).to_string())
            .unwrap();
        d.event(
            &json!({"choices":[],"usage":{"prompt_tokens":9,"completion_tokens":7}}).to_string(),
        )
        .unwrap();
        d.event("[DONE]").unwrap();
        let r = d.finish().unwrap();
        assert_eq!(r.meta().usage.input_tokens, Some(9));
    }
}
