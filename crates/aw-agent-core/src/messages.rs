use crate::{limits, Error, Message, Result, Role, ToolCall};
use std::collections::BTreeSet;

/// Revalidate provider-bound context. Results may arrive in any order within
/// their batch, and later batches may reuse IDs. See [`OrderedMessages`].
pub fn validate_messages(messages: &[Message]) -> Result<()> {
    validate(messages, Pairing::Pending)
}

/// Checked history with ordered results and unique call IDs across this slice.
/// The owner still checks omitted IDs, exact receipts and retry eligibility.
#[derive(Clone, Copy, Debug)]
pub struct OrderedMessages<'a>(&'a [Message]);

impl<'a> OrderedMessages<'a> {
    pub fn new(messages: &'a [Message]) -> Result<Self> {
        validate(messages, Pairing::Ordered)?;
        Ok(Self(messages))
    }

    /// Each singleton or proposal plus all of its results, without copying.
    pub fn groups(&self) -> impl Iterator<Item = &'a [Message]> + '_ {
        let mut rest = self.0;
        std::iter::from_fn(move || {
            let count = 1 + rest.first()?.tool_calls.len();
            let (group, tail) = rest.split_at(count);
            rest = tail;
            Some(group)
        })
    }
}

enum Pairing {
    Pending,
    Ordered,
}

fn validate(messages: &[Message], pairing: Pairing) -> Result<()> {
    if messages.is_empty() || messages.len() > limits::MAX_MESSAGES {
        return Err(Error::Limit("context must contain 1..1024 messages"));
    }
    let mut remaining = limits::MAX_CONTEXT_BYTES;
    let mut ids = BTreeSet::<&str>::new();
    let mut expected: &[ToolCall] = &[];
    for (index, message) in messages.iter().enumerate() {
        if message.tool_calls.len() > messages.len() - index - 1 {
            return Err(Error::Protocol(
                "missing tool results in provider-bound context",
            ));
        }
        let bytes = message.context_bytes_with(ToolCall::validated_argument_bytes)?;
        remaining = remaining.checked_sub(bytes).ok_or(Error::Limit(
            "local context limit reached; use /new (no hidden truncation)",
        ))?;
        if message.role == Role::Tool {
            if !message.tool_calls.is_empty() || message.provider_context.is_some() {
                return Err(Error::Protocol(
                    "tool results contain invalid assistant-only fields",
                ));
            }
            let id = message
                .tool_call_id
                .as_deref()
                .ok_or(Error::Protocol("tool result missing call ID"))?;
            let (call, tail) = expected
                .split_first()
                .ok_or(Error::Protocol("orphan/duplicate tool result"))?;
            match pairing {
                Pairing::Pending if !ids.remove(id) => {
                    return Err(Error::Protocol("orphan/duplicate tool result"));
                }
                Pairing::Ordered if id != call.id => {
                    return Err(Error::Protocol("tool result out of call order"));
                }
                _ => expected = tail,
            }
        } else {
            if message.tool_call_id.is_some()
                || (message.role != Role::Assistant && message.provider_context.is_some())
            {
                return Err(Error::Protocol(
                    "unexpected tool/private fields on context message",
                ));
            }
            if !expected.is_empty() {
                return Err(Error::Protocol("incomplete tool batch in context"));
            }
            if !message.tool_calls.is_empty() && message.role != Role::Assistant {
                return Err(Error::Protocol("tool calls on non-assistant message"));
            }
            expected = &message.tool_calls;
            for call in expected {
                if !ids.insert(call.id.as_str()) {
                    return Err(Error::Protocol("duplicate tool call"));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_groups_borrow_ordered_batches_without_changing_legacy_pairing() {
        let mut proposal = Message::text(2, Role::Assistant, "");
        for id in ["a", "b"] {
            proposal.tool_calls.push(ToolCall {
                id: id.into(),
                name: "historical".into(),
                arguments: serde_json::json!({}),
            });
        }
        let mut messages = vec![Message::text(1, Role::User, "go"), proposal];
        for (index, id) in [(3, "a"), (4, "b")] {
            let mut result = Message::text(index, Role::Tool, "result");
            result.tool_call_id = Some(id.into());
            messages.push(result);
        }
        messages.push(Message::text(5, Role::Assistant, "done"));
        {
            let ordered = OrderedMessages::new(&messages).unwrap();
            let mut groups = ordered.groups();
            for group in [&messages[..1], &messages[1..4], &messages[4..]] {
                assert!(std::ptr::eq(groups.next().unwrap(), group));
            }
            assert!(groups.next().is_none());
        }
        assert!(OrderedMessages::new(&messages[..3]).is_err());
        messages.swap(2, 3);
        validate_messages(&messages).unwrap();
        assert!(OrderedMessages::new(&messages).is_err());
        messages.swap(2, 3);
        messages.extend_from_within(1..4);
        validate_messages(&messages).unwrap();
        assert!(OrderedMessages::new(&messages).is_err());
    }
}
