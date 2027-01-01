//! Live tool follow-ups bound to the effective contract. The envelope never
//! enters the transcript. Invocation ordinal changes between rounds of a Turn.
use crate::{Error, Message, Result};
#[cfg(any(test, feature = "http"))]
use aw_agent_core::ModelReply;
use aw_agent_core::ToolCall;
use sha2::{Digest, Sha256};
#[cfg(any(test, feature = "http"))]
use {
    crate::config::{destination_fingerprint, Profile},
    aw_agent_core::{InvocationContext, TurnOptions},
};

pub(super) const MAX_REASONING: usize = 128 * 1024;

pub(super) struct Continuation {
    history: std::collections::BTreeMap<usize, [u8; 32]>,
    #[cfg(any(test, feature = "http"))]
    current: [u8; 32],
    #[cfg(any(test, feature = "http"))]
    required: bool,
}

impl Continuation {
    #[cfg(any(test, feature = "http"))]
    pub(super) fn new(
        profile: &Profile,
        model: &str,
        contract: crate::config::ModelContract,
        turn: Option<(&InvocationContext, &TurnOptions)>,
        messages: &[Message],
    ) -> Result<Self> {
        let binding = serde_json::to_vec(&(
            destination_fingerprint(profile)?,
            model,
            contract,
            turn.map(|(ctx, _)| (&ctx.scope, ctx.turn_id, &ctx.purpose, &ctx.identity)),
        ))
        .map_err(|_| Error::Protocol("invalid provider continuation binding"))?;
        // Bind every live tool call to the public prefix that produced it.
        // Message serialization always omits the private envelope itself.
        let mut digest = Sha256::new();
        digest.update(binding);
        if let Some(schema) = turn.and_then(|(_, options)| options.output_schema()) {
            serde_json::to_writer(&mut digest, schema)
                .map_err(|_| Error::Protocol("invalid continuation schema"))?;
        }
        // The public prefix identifies attachment types, not their bytes.
        #[cfg(feature = "prompt-image")]
        if let Some((_, options)) = turn {
            if let Some(image) = &options.image {
                digest.update(b"\0png");
                digest.update(image.descriptor().sha256);
            }
            for (index, part) in options.parts.iter().enumerate() {
                if let aw_agent_core::PromptPart::Media(media) = part {
                    digest.update(b"\0media");
                    digest.update((index as u64).to_le_bytes());
                    digest.update(media.descriptor().sha256);
                }
            }
        }
        let mut history = std::collections::BTreeMap::new();
        for (index, message) in messages.iter().enumerate() {
            if message.provider_context.is_some() {
                history.insert(index, digest.clone().finalize().into());
            }
            serde_json::to_writer(&mut digest, message)
                .map_err(|_| Error::Protocol("invalid continuation history"))?;
        }
        Ok(Self {
            history,
            #[cfg(any(test, feature = "http"))]
            current: digest.finalize().into(),
            #[cfg(any(test, feature = "http"))]
            required: contract.requires_replay(),
        })
    }

    fn prefix(binding: &[u8; 32], calls: &[ToolCall]) -> Result<String> {
        let calls =
            serde_json::to_vec(calls).map_err(|_| Error::Protocol("invalid continuation calls"))?;
        let digest = Sha256::new()
            .chain_update(binding)
            .chain_update(calls)
            .finalize();
        Ok(format!("aw:http:2:{digest:x}:"))
    }

    #[cfg(any(test, feature = "http"))]
    pub(super) fn bind(&self, reply: &mut ModelReply) -> Result<()> {
        if self.required && !reply.tool_calls().is_empty() && reply.provider_context.is_none() {
            return Err(Error::Protocol(
                "missing DeepSeek thinking continuation for tool calls",
            ));
        }
        if let Some(content) = reply.provider_context.take() {
            if !reply.tool_calls().is_empty() {
                let mut private = Self::prefix(&self.current, reply.tool_calls())?;
                private.push_str(&content);
                reply.provider_context = Some(private);
            }
        }
        Ok(())
    }

    pub(super) fn replay<'a>(
        scope: Option<&Self>,
        index: usize,
        message: &'a Message,
    ) -> Result<Option<&'a str>> {
        let content = Self::bound_content(scope, index, message)?;
        if content.is_some_and(|text| text.len() > MAX_REASONING) {
            return Err(Error::Protocol("invalid provider continuation"));
        }
        Ok(content)
    }

    /// Messages and Gemini own the size and signature checks on their native
    /// JSON blocks. Input parts or generation overrides also bind them to this Turn.
    pub(super) fn native_content<'a>(
        scope: Option<&Self>,
        index: usize,
        message: &'a Message,
    ) -> Result<Option<&'a str>> {
        if scope.is_none() {
            return Ok(message.provider_context.as_deref());
        }
        Self::bound_content(scope, index, message)
    }

    fn bound_content<'a>(
        scope: Option<&Self>,
        index: usize,
        message: &'a Message,
    ) -> Result<Option<&'a str>> {
        let Some(raw) = message.provider_context.as_deref() else {
            return Ok(None);
        };
        let scope = scope.ok_or(Error::Denied("unexpected private continuation"))?;
        let binding = scope
            .history
            .get(&index)
            .ok_or(Error::Denied("unbound private continuation"))?;
        let content = raw
            .strip_prefix(&Self::prefix(binding, &message.tool_calls)?)
            .ok_or(Error::Denied(
                "provider continuation belongs to another invocation",
            ))?;
        if message.tool_calls.is_empty() || content.is_empty() {
            return Err(Error::Protocol("invalid provider continuation"));
        }
        Ok(Some(content))
    }
}
