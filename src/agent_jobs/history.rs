//! Borrowed history selection. Build wire JSON only for a candidate page row.

use super::{AgentJobRead, Error, Result};
use aw_agent_core::{ToolRecord, TurnRecord as Turn};
use aw_store::TurnFactProvenance;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub(super) enum Row<'a> {
    Message(u64, &'static str, &'a str),
    ToolCall(u64, &'a ToolRecord),
    Result(u64, &'a str),
    Projection,
}

impl Row<'_> {
    pub(super) fn json(&self, provenance: &BTreeMap<u64, TurnFactProvenance>) -> Result<Value> {
        let fact = |turn: &u64| {
            provenance
                .get(turn)
                .ok_or(Error::Storage("committed Turn provenance disappeared"))
        };
        Ok(match self {
            Self::Message(turn, role, content) => json!({
                "turn": turn, "kind": "message", "role": role, "content": content,
                "provenance": fact(turn)?,
            }),
            Self::ToolCall(turn, record) => {
                // Same-Turn identity only; arguments, output and authored source stay private.
                let mut row = json!({
                    "turn": turn, "kind": "tool_call", "id": record.call.id,
                    "tool": record.call.name, "status": record.status,
                    "provenance": fact(turn)?, "arguments_redacted": true,
                });
                if let Some(origin) = &record.authored {
                    row["authored_parent_call_id"] = json!(origin.parent_call_id);
                }
                row
            }
            Self::Result(turn, content) => json!({
                "turn": turn, "kind": "result", "content": content, "provenance": fact(turn)?,
            }),
            Self::Projection => json!({
                "kind": "projection", "redacted": ["tool_outputs", "trace", "tool_arguments"],
            }),
        })
    }
}

pub(super) fn rows<'a>(
    turns: &'a [Turn],
    request: &'a AgentJobRead,
) -> Result<impl Iterator<Item = Row<'a>>> {
    let filter = request.filter.as_ref();
    let flag = |key: &str| filter.and_then(|f| f.get(key)).and_then(Value::as_bool) == Some(true);
    let exclude = flag("exclude");
    let all = filter.is_some_and(|f| f == "none");
    match request.view.as_deref() {
        Some("messages" | "tool_calls") => {}
        Some("tool_outputs" | "trace") => {
            return Err(Error::Denied(
                "historical tool output/trace disclosure requires current resource revalidation",
            ))
        }
        Some("stdout" | "stderr") => {
            return Err(Error::Denied("Agent history has no stdout/stderr view"))
        }
        None if flag("tool_outputs") && !exclude => {
            return Err(Error::Denied(
                "historical tool output disclosure requires current resource revalidation",
            ))
        }
        None if all || filter.is_some_and(Value::is_object) => {}
        None if filter.is_some() => return Err(Error::Denied("invalid Agent history filter")),
        _ => return Err(Error::Denied("invalid Agent history selection")),
    }

    let includes = |category| match request.view.as_deref() {
        Some(view) => view == category,
        None => all || flag(category) != exclude,
    };
    let messages = includes("messages");
    let results = includes("result");
    let names = filter
        .filter(|_| flag("tool_calls"))
        .and_then(|f| f.get("tools"))
        .and_then(Value::as_array);
    // A named exclusion removes only matching calls, not the whole category.
    let calls = includes("tool_calls") || names.is_some();
    let selected = turns.iter().flat_map(move |turn| {
        let records = if calls {
            turn.tool_records.as_slice()
        } else {
            &[]
        };
        let calls = records.iter().filter(move |record| {
            names.is_none_or(|names| {
                names
                    .iter()
                    .any(|name| name.as_str() == Some(record.call.name.as_str()))
                    != exclude
            })
        });
        let answered = !turn.answer.is_empty();
        messages
            .then_some(Row::Message(turn.id, "user", &turn.prompt))
            .into_iter()
            .chain((messages && answered).then_some(Row::Message(
                turn.id,
                "assistant",
                &turn.answer,
            )))
            .chain(calls.map(move |record| Row::ToolCall(turn.id, record)))
            .chain((results && answered).then_some(Row::Result(turn.id, &turn.answer)))
    });
    Ok(selected.chain(all.then_some(Row::Projection)))
}
