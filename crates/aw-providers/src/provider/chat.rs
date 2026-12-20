//! Chat Completions and Ollama share the transcript shape, not tool or
//! continuation semantics. Nothing here resolves accounts or performs I/O.
use super::{take_user_parts, Continuation, UserParts};
use crate::{
    config::{ChatFormat, Profile, Protocol, ReasoningEffort, TokenField},
    Message, Result,
};
use aw_agent_core::Role;
use serde_json::{json, Map, Value};

pub(super) fn body(
    profile: &Profile,
    protocol: Protocol,
    messages: &[Message],
    model: &str,
    mut parts: Option<UserParts>,
    continuation: Option<&Continuation>,
) -> Result<Value> {
    let ollama = protocol == Protocol::Ollama;
    let leading_system = protocol == Protocol::Chat(ChatFormat::LeadingSystem);
    let mut system = Vec::new();
    let mut entries = Vec::with_capacity(messages.len());
    for m in messages {
        if leading_system && m.role == Role::System {
            system.push(m.content.as_str());
            continue;
        }
        let mut entry = json!({"role":m.role});
        entry["content"] = take_user_parts(&mut parts, m).unwrap_or_else(|| json!(m.content));
        if !m.tool_calls.is_empty() {
            entry["tool_calls"] = Value::Array(m.tool_calls.iter().enumerate().map(|(index,c)| {
                if ollama {
                    json!({"type":"function","function":{"index":index,"name":c.name,"arguments":c.arguments}})
                } else {
                    json!({"id":c.id,"type":"function","function":{"name":c.name,"arguments":c.arguments.to_string()}})
                }
            }).collect());
        }
        if m.role == Role::Tool {
            if ollama {
                entry["tool_name"] = json!(m.name);
            } else {
                entry["tool_call_id"] = json!(m.tool_call_id);
            }
        }
        if m.role == Role::Assistant {
            let private = Continuation::replay(continuation, m)?;
            if protocol == Protocol::Chat(ChatFormat::ReasoningContent) {
                entry["reasoning_content"] = json!(private.unwrap_or_default());
            } else if let Some(thinking) = private {
                entry["thinking"] = json!(thinking);
            }
        }
        entries.push(entry);
    }
    if !system.is_empty() {
        entries.insert(0, json!({"role":"system","content":system.join("\n\n")}));
    }
    let mut body = json!({"model":model,"stream":true});
    body["messages"] = Value::Array(entries);
    let reasoning = profile
        .reasoning_effort
        .is_some_and(|e| e != ReasoningEffort::Instant);
    if ollama {
        let mut options = Map::new();
        if let Some(n) = profile.max_tokens {
            options.insert("num_predict".into(), json!(n));
        }
        if let Some(t) = profile.temperature {
            options.insert("temperature".into(), json!(t));
        }
        if !options.is_empty() {
            body["options"] = Value::Object(options);
        }
        body["think"] = json!(profile.think.unwrap_or(reasoning));
    } else {
        if let Some(n) = profile.max_tokens {
            body[match profile.token_field {
                TokenField::MaxTokens => "max_tokens",
                TokenField::MaxCompletionTokens => "max_completion_tokens",
            }] = json!(n);
        }
        if let Some(effort) = profile
            .reasoning_effort
            .filter(|_| protocol != Protocol::Chat(ChatFormat::TextOnly))
        {
            body["reasoning_effort"] = json!(effort.api_value());
        }
        if protocol == Protocol::Chat(ChatFormat::TextOnly) {
            body["temperature"] = json!(0);
        } else if !reasoning {
            if let Some(t) = profile.temperature {
                body["temperature"] = json!(t);
            }
        }
        if profile.include_usage {
            body["stream_options"] = json!({"include_usage":true});
        }
    }
    Ok(body)
}
