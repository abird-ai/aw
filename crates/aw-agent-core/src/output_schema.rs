//! A caller-selected final answer for one Turn. Compile once, validate at settlement.
use crate::{
    conversation::{Outcome, Turn},
    Error, Result,
};
use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;

/// Terminal value for a Turn submitted with a caller-selected answer schema.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", content = "value", rename_all = "snake_case")]
pub enum StructuredAnswer {
    Validated(Value),
    Refused,
    Incomplete,
    Invalid,
}

#[derive(Debug, Clone)]
pub struct OutputSchema {
    schema: Arc<Value>,
    validator: Arc<jsonschema::Validator>,
}

impl OutputSchema {
    pub const MAX_BYTES: usize = 64 * 1024;

    /// Closed object schemas with required properties, arrays, scalar types, enums
    /// and nested anyOf. Local validation uses the Draft 2020-12 validator.
    pub fn from_slice(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > Self::MAX_BYTES {
            return Err(Error::Limit("answer schema exceeds 64 KiB"));
        }
        let schema: Value = serde_json::from_slice(bytes)
            .map_err(|_| Error::Config("answer schema is not valid JSON".into()))?;
        if schema["type"] != "object" || schema.get("anyOf").is_some() {
            return Err(Error::Config("answer schema root must be an object".into()));
        }
        check_supported(&schema, 0)?;
        jsonschema::draft202012::meta::validate(&schema)
            .map_err(|_| Error::Config("invalid answer schema".into()))?;
        let validator = jsonschema::draft202012::new(&schema)
            .map_err(|_| Error::Config("invalid answer schema".into()))?;
        Ok(Self {
            schema: Arc::new(schema),
            validator: Arc::new(validator),
        })
    }

    pub fn schema(&self) -> &Value {
        &self.schema
    }

    /// Read a settled Turn submitted with this schema. Cancellation or a transport/tool
    /// failure may produce no final answer. Only validated values are exposed as JSON.
    pub fn answer(&self, turn: &Turn) -> Option<StructuredAnswer> {
        let reason = turn.meta.as_ref()?.finish_reason.as_str();
        match (turn.outcome, reason) {
            (Outcome::Completed, "stop") => Some(match self.parse_answer(&turn.answer) {
                Ok(value) => StructuredAnswer::Validated(value),
                Err(_) => StructuredAnswer::Invalid,
            }),
            (Outcome::Incomplete, "refusal") => Some(StructuredAnswer::Refused),
            (Outcome::Incomplete, _) => Some(StructuredAnswer::Incomplete),
            (Outcome::Failed, "stop") => {
                // A local validation failure preserves the provider's actual stop and usage.
                // Tool/transport failures may also follow an earlier completed model round.
                let last = turn.context_messages.last()?;
                (last.role == crate::conversation::Role::Assistant
                    && last.tool_calls.is_empty()
                    && self.parse_answer(&last.content).is_err())
                .then_some(StructuredAnswer::Invalid)
            }
            // In-memory Turns from earlier SDKs used a synthetic finish reason.
            (Outcome::Failed, "invalid_output") => Some(StructuredAnswer::Invalid),
            _ => None,
        }
    }

    pub fn parse_answer(&self, text: &str) -> Result<Value> {
        if text.len() > crate::limits::MAX_OUTPUT_BYTES {
            return Err(Error::Limit("final answer exceeds the output byte budget"));
        }
        let value: Value = serde_json::from_str(text)
            .map_err(|_| Error::Protocol("final answer is not valid JSON"))?;
        if !self.validator.is_valid(&value) {
            return Err(Error::Protocol(
                "final answer does not satisfy the selected schema",
            ));
        }
        Ok(value)
    }
}

fn check_supported(schema: &Value, depth: usize) -> Result<()> {
    if depth > 16 {
        return Err(Error::Limit("answer schema nesting exceeds 16 levels"));
    }
    let map = schema
        .as_object()
        .ok_or(Error::Denied("expected an object schema node"))?;
    for key in map.keys() {
        if !matches!(
            key.as_str(),
            "type"
                | "properties"
                | "required"
                | "additionalProperties"
                | "items"
                | "enum"
                | "anyOf"
                | "description"
                | "title"
        ) {
            return Err(Error::Denied("unsupported strict answer schema keyword"));
        }
    }
    let includes = |kind: &str| {
        schema["type"] == kind
            || schema["type"]
                .as_array()
                .is_some_and(|types| types.iter().any(|v| v == kind))
    };
    if includes("object") || map.contains_key("properties") {
        let properties = schema["properties"]
            .as_object()
            .ok_or(Error::Denied("object answer schema needs properties"))?;
        let required = schema["required"].as_array().ok_or(Error::Denied(
            "object answer schema needs required properties",
        ))?;
        if schema["additionalProperties"] != false
            || required.len() != properties.len()
            || !required
                .iter()
                .all(|v| v.as_str().is_some_and(|k| properties.contains_key(k)))
        {
            return Err(Error::Denied(
                "object answer schemas require every property and additionalProperties false",
            ));
        }
        for child in properties.values() {
            check_supported(child, depth + 1)?;
        }
    }
    if includes("array") || map.contains_key("items") {
        check_supported(&schema["items"], depth + 1)?;
    }
    if let Some(choices) = schema["anyOf"].as_array() {
        for child in choices {
            check_supported(child, depth + 1)?;
        }
    } else if !map.contains_key("type") {
        return Err(Error::Denied("answer schema needs type or anyOf"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn strict_final_value_and_schema_admission() {
        let mut schema = json!({
            "type":"object","properties":{"values":{"type":"array","items":{"anyOf":[
                {"type":"integer"},{"type":"string","enum":["skip"]}
            ]}}},"required":["values"],"additionalProperties":false
        });
        let compile = |value: &Value| OutputSchema::from_slice(&serde_json::to_vec(value).unwrap());
        let selected = compile(&schema).unwrap();
        assert!(selected.parse_answer(r#"{"values":[1,"skip"]}"#).is_ok());
        for invalid in [
            r#"{"values":[true]}"#,
            r#"{"values":[1],"extra":false}"#,
            "{} trailing",
        ] {
            assert!(selected.parse_answer(invalid).is_err());
        }
        schema["properties"]["values"]["items"] = json!({"$ref":"https://example.invalid/schema"});
        assert!(compile(&schema).is_err());
        schema["properties"]["values"] = json!({"type":"string"});
        schema["required"] = json!([]);
        assert!(compile(&schema).is_err());
        assert!(OutputSchema::from_slice(&vec![b' '; OutputSchema::MAX_BYTES + 1]).is_err());
    }
}
