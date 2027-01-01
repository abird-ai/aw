//! Terminal evidence, separate from the bounded content writer.
use crate::{tool::MAX_TOOL_CALLS_PER_ROUND, CompletionMeta, Error, Result, ToolCall, Usage};

/// A nonempty proposal with bounded envelopes and distinct IDs, not a grant.
#[derive(Clone, Debug)]
pub struct CallBatch {
    calls: Vec<ToolCall>,
    largest_argument_bytes: usize,
}

impl TryFrom<Vec<ToolCall>> for CallBatch {
    type Error = Error;
    fn try_from(calls: Vec<ToolCall>) -> Result<Self> {
        if calls.is_empty() {
            return Err(Error::Protocol("tool finish without a call"));
        }
        if calls.len() > MAX_TOOL_CALLS_PER_ROUND {
            return Err(Error::Limit("too many tool calls"));
        }
        let mut largest_argument_bytes = 0;
        for (index, call) in calls.iter().enumerate() {
            largest_argument_bytes = largest_argument_bytes.max(call.validated_argument_bytes()?);
            // Bounded group, usually one call. Do not allocate a set per invocation.
            if calls[..index].iter().any(|prior| prior.id == call.id) {
                return Err(Error::Protocol("duplicate tool-call ID; no replay"));
            }
        }
        Ok(Self {
            calls,
            largest_argument_bytes,
        })
    }
}

impl CallBatch {
    pub fn as_slice(&self) -> &[ToolCall] {
        &self.calls
    }
    pub fn into_vec(self) -> Vec<ToolCall> {
        self.calls
    }
    /// Largest compact argument object. Measured once at envelope admission.
    pub fn largest_argument_bytes(&self) -> usize {
        self.largest_argument_bytes
    }
}

#[derive(Clone, Debug)]
pub enum Finish {
    Answer,
    Calls(CallBatch),
    Refused,
    Incomplete,
}

impl Finish {
    pub(crate) fn allows_calls(meta: &CompletionMeta) -> bool {
        matches!(meta.finish_reason.as_str(), "tool_calls" | "stop")
    }

    /// Decode the historical answer projection without inventing a call batch.
    pub(crate) fn answer_from(meta: &CompletionMeta) -> Option<Self> {
        match meta.finish_reason.as_str() {
            "stop" => Some(Self::Answer),
            "refusal" | "content_filter" => Some(Self::Refused),
            "incomplete" | "length" | "other" => Some(Self::Incomplete),
            _ => None,
        }
    }
}

/// A terminal candidate. Only the consumer can accept the assembled answer.
#[derive(Clone)]
pub struct ModelReply {
    finish: Finish,
    meta: CompletionMeta,
    pub provider_context: Option<String>,
    refusal: Option<Box<str>>,
}

impl ModelReply {
    pub fn answer(usage: Usage) -> Self {
        Self::new(Finish::Answer, usage)
    }

    pub fn calls(calls: Vec<ToolCall>, usage: Usage) -> Result<Self> {
        Ok(Self::new(Finish::Calls(calls.try_into()?), usage))
    }

    pub fn new(finish: Finish, usage: Usage) -> Self {
        let reason = match &finish {
            Finish::Answer => "stop",
            Finish::Calls(_) => "tool_calls",
            Finish::Refused => "refusal",
            Finish::Incomplete => "incomplete",
        };
        Self {
            finish,
            meta: CompletionMeta {
                finish_reason: reason.into(),
                usage,
            },
            provider_context: None,
            refusal: None,
        }
    }

    /// Ingress for a codec or receipt with an already normalized terminal.
    /// Retain the original bounded reason for the existing receipt projection.
    pub fn from_parts(
        meta: CompletionMeta,
        calls: Vec<ToolCall>,
        provider_context: Option<String>,
    ) -> Result<Self> {
        let finish = if calls.is_empty() {
            Finish::answer_from(&meta)
                .ok_or(Error::Protocol("invalid or contradictory provider finish"))?
        } else if Finish::allows_calls(&meta) {
            Finish::Calls(calls.try_into()?)
        } else {
            return Err(Error::Protocol("invalid or contradictory provider finish"));
        };
        Ok(Self {
            finish,
            meta,
            provider_context,
            refusal: None,
        })
    }

    /// Ephemeral explanation, deliberately absent from public receipts and replay.
    pub fn with_refusal_text(mut self, text: String) -> Result<Self> {
        if !matches!(self.finish, Finish::Refused)
            || self.refusal.is_some()
            || text.len() > crate::limits::MAX_OUTPUT_BYTES
            || text.trim().is_empty()
        {
            return Err(Error::Protocol("invalid refusal explanation"));
        }
        self.refusal = Some(text.into_boxed_str());
        Ok(self)
    }
    pub fn refusal_text(&self) -> Option<&str> {
        self.refusal.as_deref()
    }

    pub fn finish(&self) -> &Finish {
        &self.finish
    }
    pub fn usage(&self) -> &Usage {
        &self.meta.usage
    }
    pub fn meta(&self) -> CompletionMeta {
        self.meta.clone()
    }
    pub fn tool_calls(&self) -> &[ToolCall] {
        match &self.finish {
            Finish::Calls(calls) => calls.as_slice(),
            _ => &[],
        }
    }

    pub fn into_parts(self) -> (CompletionMeta, Vec<ToolCall>, Option<String>) {
        let calls = match self.finish {
            Finish::Calls(calls) => calls.into_vec(),
            _ => Vec::new(),
        };
        (self.meta, calls, self.provider_context)
    }
}

impl core::fmt::Debug for ModelReply {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ModelReply")
            .field("finish", &self.finish)
            .field("usage", self.usage())
            .finish_non_exhaustive()
    }
}

// Keep the existing public receipt shape. Private continuation never crosses it.
impl serde::Serialize for ModelReply {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut record = serializer.serialize_struct("ModelReply", 2)?;
        record.serialize_field("meta", &self.meta)?;
        record.serialize_field("tool_calls", self.tool_calls())?;
        record.end()
    }
}

impl<'de> serde::Deserialize<'de> for ModelReply {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        struct Wire {
            meta: CompletionMeta,
            tool_calls: Vec<ToolCall>,
        }
        let wire = Wire::deserialize(deserializer)?;
        Self::from_parts(wire.meta, wire.tool_calls, None).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn public_receipt_checks_the_whole_finish_without_importing_private_context() {
        let mut wire = json!({
            "meta":{"finish_reason":"stop","usage":{"input_tokens":8,"output_tokens":4}},
            "tool_calls":[{"id":"first","name":"read","arguments":{}}],
            "provider_context":"not portable"
        });
        let reply: ModelReply = serde_json::from_value(wire.clone()).unwrap();
        assert!(matches!(reply.finish(), Finish::Calls(_)));
        assert!(reply.provider_context.is_none());
        wire.as_object_mut().unwrap().remove("provider_context");
        assert_eq!(serde_json::to_value(reply).unwrap(), wire);

        wire["meta"]["finish_reason"] = json!("length");
        assert!(serde_json::from_value::<ModelReply>(wire.clone()).is_err());
        wire["meta"]["finish_reason"] = json!("tool_calls");
        let duplicate = wire["tool_calls"][0].clone();
        wire["tool_calls"].as_array_mut().unwrap().push(duplicate);
        assert!(serde_json::from_value::<ModelReply>(wire.clone()).is_err());
        wire["tool_calls"] = json!([]);
        assert!(serde_json::from_value::<ModelReply>(wire).is_err());
    }
}
