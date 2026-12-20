//! Live tool follow-ups for Chat, Responses and Ollama. The envelope never
//! enters the transcript. Invocation ordinal changes between rounds of a Turn.
use crate::{
    config::{destination_fingerprint, Profile},
    Error, Message, Result,
};
use aw_agent_core::{InvocationContext, ModelReply, ToolCall};
use sha2::{Digest, Sha256};

pub(super) const MAX_REASONING: usize = 128 * 1024;

pub(super) struct Continuation(String);

impl Continuation {
    pub(super) fn new(
        profile: &Profile,
        model: &str,
        turn: Option<&InvocationContext>,
    ) -> Result<Self> {
        let binding = serde_json::to_vec(&(
            destination_fingerprint(profile)?,
            model,
            turn.map(|ctx| (&ctx.scope, ctx.turn_id, &ctx.purpose, &ctx.identity)),
        ))
        .map_err(|_| Error::Protocol("invalid provider continuation binding"))?;
        Ok(Self(format!("{:x}", Sha256::digest(binding))))
    }

    fn prefix(&self, calls: &[ToolCall]) -> Result<String> {
        let calls =
            serde_json::to_vec(calls).map_err(|_| Error::Protocol("invalid continuation calls"))?;
        Ok(format!("aw:http:1:{}:{:x}:", self.0, Sha256::digest(calls)))
    }

    pub(super) fn bind(&self, reply: &mut ModelReply) -> Result<()> {
        if let Some(content) = reply.provider_context.take() {
            if !reply.tool_calls.is_empty() {
                let mut private = self.prefix(&reply.tool_calls)?;
                private.push_str(&content);
                reply.provider_context = Some(private);
            }
        }
        Ok(())
    }

    pub(super) fn replay<'a>(
        scope: Option<&Self>,
        message: &'a Message,
    ) -> Result<Option<&'a str>> {
        let Some(raw) = message.provider_context.as_deref() else {
            return Ok(None);
        };
        let scope = scope.ok_or(Error::Denied("unexpected private continuation"))?;
        let content = raw
            .strip_prefix(&scope.prefix(&message.tool_calls)?)
            .ok_or(Error::Denied(
                "provider continuation belongs to another invocation",
            ))?;
        if message.tool_calls.is_empty() || content.len() > MAX_REASONING {
            return Err(Error::Protocol("invalid provider continuation"));
        }
        Ok(Some(content))
    }
}
