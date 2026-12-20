//! Chat Completions and Ollama share the transcript shape, not tool or
//! continuation semantics. Nothing here resolves accounts or performs I/O.
use super::{take_user_parts, Continuation, UserParts};
use crate::{
    config::{
        Dialect, GenerationOptions, ModelContract, Profile, Protocol, RouterReasoning, TokenField,
    },
    Message, Result,
};
use aw_agent_core::Role;
use serde_json::{json, Map, Value};

pub(super) fn body(
    profile: &Profile,
    contract: ModelContract,
    messages: &[Message],
    model: &str,
    mut parts: Option<UserParts>,
    continuation: Option<&Continuation>,
) -> Result<Value> {
    let ollama = contract.protocol == Protocol::Ollama;
    let leading_system = contract.dialect == Dialect::Mistral;
    let mut system = Vec::new();
    let mut entries = Vec::with_capacity(messages.len());
    for (index, m) in messages.iter().enumerate() {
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
            if let Some(private) = Continuation::replay(continuation, index, m)? {
                let field = if contract.dialect.reasoning_content() {
                    "reasoning_content"
                } else {
                    "thinking"
                };
                entry[field] = json!(private);
            }
        }
        entries.push(entry);
    }
    if !system.is_empty() {
        entries.insert(0, json!({"role":"system","content":system.join("\n\n")}));
    }
    let mut body = json!({"model":model,"stream":true});
    body["messages"] = Value::Array(entries);
    let reasoning = contract.thinking == Some(true);
    if ollama {
        let mut options = Map::new();
        if let Some(n) = contract.max_tokens {
            options.insert("num_predict".into(), json!(n));
        }
        if let Some(t) = contract.temperature {
            options.insert("temperature".into(), json!(t));
        }
        if !options.is_empty() {
            body["options"] = Value::Object(options);
        }
        body["think"] = json!(reasoning);
    } else {
        if let Some(n) = contract.max_tokens {
            body[match profile.token_field {
                TokenField::MaxTokens => "max_tokens",
                TokenField::MaxCompletionTokens => "max_completion_tokens",
            }] = json!(n);
        }
        match contract.options {
            Some(GenerationOptions::Deepseek { thinking, effort }) => {
                body["thinking"] = json!({"type": if thinking {"enabled"} else {"disabled"}});
                if let Some(effort) = effort {
                    body["reasoning_effort"] = json!(effort);
                }
            }
            Some(GenerationOptions::Openrouter { reasoning }) => {
                body["reasoning"] = match reasoning {
                    RouterReasoning::Enabled => json!({"enabled": true}),
                    RouterReasoning::Disabled => json!({"effort": "none"}),
                    RouterReasoning::Effort(level) => json!({"effort": level.api_value()}),
                    RouterReasoning::MaxTokens(n) => json!({"max_tokens": n}),
                };
            }
            _ => {}
        }
        if let Some(effort) = contract
            .reasoning_effort
            .filter(|_| contract.dialect != Dialect::DeterministicText)
        {
            body["reasoning_effort"] = json!(effort.api_value());
        }
        if contract.dialect == Dialect::DeterministicText {
            body["temperature"] = json!(0);
        } else if let Some(t) = contract.temperature {
            body["temperature"] = json!(t);
        }
        if profile.include_usage {
            body["stream_options"] = json!({"include_usage":true});
        }
    }
    Ok(body)
}
