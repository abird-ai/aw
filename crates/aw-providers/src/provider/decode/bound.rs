//! Extra evidence for a caller-encoded metered response. Uses the ordinary
//! Chat parser, fragment storage, stream terminal and usage observation.
use super::{ChatEvidence, Fragments, OpenAiDecoder};
use crate::{
    codec::{
        chat::Completions, CallFault, CallLimits, CallSpec, ModelResponse, RejectedProposal,
        ResponseSpec,
    },
    metering::Observation,
    Error, Result,
};
use aw_agent_core::{json::object, Finish, ModelReply, ToolCall};
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) struct Bound {
    pub(super) policy: Completions,
    limits: CallLimits,
    pub(super) seen: u128,
    typed: u128,
    identified: u128,
    invalid_id: bool,
    invalid_args: bool,
    refusal: String,
    chars: usize,
}

impl OpenAiDecoder {
    pub(in crate::provider) fn bound(spec: &ResponseSpec<'_>, policy: Completions) -> Self {
        let limits = spec.calls().map(CallSpec::limits).unwrap_or_default();
        Self {
            metered: Some(Box::new(ChatEvidence {
                model: spec.model().to_owned(),
                id: None,
                offered: Vec::new(),
                reported: false,
                bound: Some(Bound {
                    policy,
                    limits,
                    seen: 0,
                    typed: 0,
                    identified: 0,
                    invalid_id: false,
                    invalid_args: false,
                    refusal: String::new(),
                    chars: 0,
                }),
            })),
            ..Self::with_tools(spec.calls().is_some())
        }
    }
}

fn over(value: &Value, cap: u64) -> bool {
    value.as_u64().map_or_else(
        || value.as_f64().is_some_and(|n| n > cap as f64),
        |n| n > cap,
    )
}

impl Bound {
    pub(super) fn observe(&self, root: &Value, obs: &mut Observation) {
        let usage = &root["usage"];
        obs.token_overrun |= over(&usage["prompt_tokens"], self.policy.tokens.input)
            || over(&usage["completion_tokens"], self.policy.tokens.output);
    }

    pub(super) fn envelope(&self, root: &Value, obs: &Observation) -> Result<()> {
        if obs.token_overrun {
            return Err(Error::Limit("reported token ceiling exceeded"));
        }
        let choice = &root["choices"][0];
        let delta = &choice["delta"];
        if self
            .policy
            .forbidden
            .iter()
            .any(|&key| [root, choice, delta].iter().any(|v| v.get(key).is_some()))
            || [root, choice, delta].iter().any(|v| {
                ["audio", "image", "images", "video", "modalities"]
                    .iter()
                    .any(|k| !v[*k].is_null())
            })
            || [root, choice].iter().any(|v| {
                !v["content"].is_null()
                    || !v["role"].is_null()
                    || !v["reasoning_content"].is_null()
                    || !v["reasoning"].is_null()
            })
            || !choice["choices"].is_null()
            || delta.get("role").is_some_and(|v| v != "assistant")
            || !delta["message"].is_null()
            || !delta["choices"].is_null()
            || ["reasoning", "reasoning_content"]
                .iter()
                .any(|k| !delta[*k].is_null() && !delta[*k].is_string())
            || delta["tool_calls"].as_array().is_some_and(Vec::is_empty)
            || (!root["usage"].is_null() && root["usage"]["total_tokens"].as_u64() == Some(0))
        {
            return Err(Error::Protocol("unsupported metered Chat envelope"));
        }
        Ok(())
    }

    pub(super) fn refuse(&mut self, part: &str) -> Result<()> {
        if let Some(max) = self.policy.refusal {
            self.chars += part.chars().count();
            if self.chars > max {
                return Err(Error::Limit("refusal too long"));
            }
            self.refusal.push_str(part);
        }
        Ok(())
    }
    pub(super) fn terminal(&self, finish: &str, saw_text: bool) -> Result<()> {
        if self.policy.refusal.is_some() {
            if finish == "content_filter" {
                if saw_text || self.refusal.trim().is_empty() {
                    return Err(Error::Protocol("missing filtered refusal"));
                }
            } else if !self.refusal.is_empty() {
                return Err(Error::Protocol("unexpected refusal"));
            }
        }
        if self.seen != self.typed || self.seen.count_ones() != self.seen.trailing_ones() {
            return Err(Error::Protocol("incomplete function slots"));
        }
        Ok(())
    }

    pub(super) fn fragment(
        &mut self,
        slots: &mut BTreeMap<u64, Fragments>,
        index: u64,
        call: &Value,
    ) -> Result<()> {
        // The shared decoder bounds index before every shift.
        let bit = 1u128 << index;
        self.seen |= bit;
        if let Some(kind) = call.get("type") {
            if kind != "function" {
                return Err(Error::Protocol("invalid tool fragment type"));
            }
            self.typed |= bit;
        }
        let function = &call["function"];
        if call.get("function").is_some() && !function.is_object() {
            return Err(Error::Protocol("invalid tool function delta"));
        }
        fn fragment(value: Option<&Value>) -> Result<&str> {
            match value {
                None => Ok(""),
                Some(Value::String(s)) => Ok(s),
                _ => Err(Error::Protocol("invalid tool fragment")),
            }
        }
        let id = fragment(call.get("id"))?;
        let name = fragment(function.get("name"))?;
        let args = fragment(function.get("arguments"))?;
        if u128::BITS - self.seen.leading_zeros() > self.limits.max_calls as u32 {
            slots.clear();
            return Ok(());
        }
        let collecting = !self.invalid_args && !self.invalid_id;
        let slot = slots.entry(index).or_default();
        if !id.is_empty() {
            self.identified |= bit;
            if !CallSpec::valid_id(id) || slot.id.len() + id.len() > 128 {
                self.invalid_id = true;
            } else {
                slot.id.push_str(id)
            }
        }
        if slot.name.len() + name.len() > 128 {
            return Err(Error::Protocol("function name too long"));
        }
        slot.name.push_str(name);
        if !self.invalid_args && !self.invalid_id {
            if slot.arguments.len() + args.len() > self.policy.json.raw_argument_bytes {
                self.invalid_args = true
            } else {
                slot.arguments.push_str(args)
            }
        }
        if collecting && (self.invalid_args || self.invalid_id) {
            for slot in slots.values_mut() {
                slot.arguments = String::new();
            }
        }
        Ok(())
    }

    pub(super) fn finish(
        self,
        slots: BTreeMap<u64, Fragments>,
        meta: super::CompletionMeta,
        spec: &ResponseSpec<'_>,
    ) -> Result<ModelResponse> {
        let count = self.seen.count_ones() as usize;
        let reject = |fault| RejectedProposal::new(count, fault).map(ModelResponse::Rejected);
        if count == 0 {
            let mut reply = ModelReply::from_parts(meta, Vec::new(), None)?;
            if !self.refusal.is_empty() {
                reply = reply.with_refusal_text(self.refusal)?;
            }
            return Ok(ModelResponse::Reply(reply));
        }
        let offer = spec.calls().ok_or(Error::Protocol("unexpected proposal"))?;
        if count > self.limits.max_calls {
            return reject(CallFault::TooManyCalls);
        }
        if slots.len() != count
            || self.identified != self.seen
            || slots.values().any(|s| !CallSpec::valid_name(&s.name))
        {
            return Err(Error::Protocol("incomplete function identity"));
        }
        if self.invalid_id {
            return reject(CallFault::InvalidId);
        }
        for (i, slot) in slots.values().enumerate() {
            if offer.used(&slot.id) || slots.values().take(i).any(|prior| prior.id == slot.id) {
                return reject(CallFault::InvalidId);
            }
        }
        if slots.values().any(|s| !offer.offers(&s.name)) {
            return reject(CallFault::UnofferedFunction);
        }
        if self.invalid_args {
            return reject(CallFault::InvalidArguments);
        }
        let mut calls = Vec::with_capacity(count);
        for slot in slots.into_values() {
            let Ok(arguments) = object(
                slot.arguments.as_bytes(),
                self.policy.json.raw_argument_bytes,
                self.policy.json.depth,
            ) else {
                return reject(CallFault::InvalidArguments);
            };
            calls.push(ToolCall {
                id: slot.id,
                name: slot.name,
                arguments,
            });
        }
        // The count, names and IDs have already been proved. For a nonempty
        // in-range batch of objects only the compact argument limit can fail.
        let reply = match ModelReply::from_parts(meta, calls, None) {
            Err(Error::Limit(_)) => return reject(CallFault::InvalidArguments),
            result => result?,
        };
        if matches!(reply.finish(), Finish::Calls(batch)
            if batch.largest_argument_bytes() > self.limits.max_argument_bytes)
        {
            return reject(CallFault::InvalidArguments);
        }
        Ok(ModelResponse::Reply(reply))
    }
}
