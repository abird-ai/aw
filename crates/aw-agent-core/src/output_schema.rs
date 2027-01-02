//! A caller-selected final answer for one Turn. Compile once, validate at settlement.
use crate::{
    conversation::{Outcome, Turn},
    json::{object, MAX_DEPTH},
    Error, Finish, Result,
};
use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;

/// Terminal value for a Turn submitted with a caller-selected answer schema.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", content = "value", rename_all = "snake_case")]
pub enum StructuredAnswer<T = Value> {
    Validated(T),
    Refused,
    Incomplete,
    Invalid,
}

#[derive(Debug, Clone)]
pub struct OutputSchema {
    schema: Arc<Value>,
    validator: Arc<jsonschema::Validator>,
}

/// Checked answer contract and local decoder. No second model call.
#[derive(Debug)]
pub struct TypedSchema<T> {
    schema: OutputSchema,
    marker: std::marker::PhantomData<fn() -> T>,
}
impl<T> std::ops::Deref for TypedSchema<T> {
    type Target = OutputSchema;
    fn deref(&self) -> &OutputSchema {
        &self.schema
    }
}
impl<T: serde::de::DeserializeOwned> TypedSchema<T> {
    pub fn decode(&self, turn: &crate::Turn) -> Result<Option<StructuredAnswer<T>>> {
        if !turn.schema.as_ref().is_some_and(|bound| {
            Arc::ptr_eq(&bound.schema, &self.schema.schema)
                || bound.schema() == self.schema.schema()
        }) {
            return Err(Error::Conflict(
                "answer contract differs from submitted schema",
            ));
        }
        if let Some(answer) = turn.answer() {
            let text = answer
                .text()
                .ok_or(Error::Protocol("structured answer must be text"))?;
            // Settlement validated these exact bytes. Never decode progress.
            let value = serde_json::from_str(text)
                .map_err(|_| Error::Protocol("answer does not match local type"))?;
            return Ok(Some(StructuredAnswer::Validated(value)));
        }
        if turn.withheld_invalid {
            return Ok(Some(StructuredAnswer::Invalid));
        }
        Ok(match self.schema.answer(turn.record()) {
            Some(StructuredAnswer::Refused) => Some(StructuredAnswer::Refused),
            Some(StructuredAnswer::Incomplete) => Some(StructuredAnswer::Incomplete),
            Some(StructuredAnswer::Invalid) => Some(StructuredAnswer::Invalid),
            _ => None,
        })
    }
}

impl OutputSchema {
    pub fn typed<T: serde::de::DeserializeOwned>(self) -> TypedSchema<T> {
        TypedSchema {
            schema: self,
            marker: std::marker::PhantomData,
        }
    }

    /// Use the same closed, portable schema subset as from_slice.
    #[cfg(feature = "typed")]
    pub fn of<T: schemars::JsonSchema + serde::de::DeserializeOwned>() -> Result<TypedSchema<T>> {
        let mut settings = schemars::generate::SchemaSettings::draft2020_12();
        settings.meta_schema = None;
        settings.inline_subschemas = true;
        let schema = settings.into_generator().into_root_schema_for::<T>();
        let bytes = serde_json::to_vec(&schema)
            .map_err(|_| Error::Protocol("cannot encode answer schema"))?;
        Ok(Self::from_slice(&bytes)?.typed())
    }

    pub(crate) fn accepts(&self, value: &Value) -> bool {
        self.validator.is_valid(value)
    }

    pub const MAX_BYTES: usize = 64 * 1024;

    /// Closed object schemas with required properties, arrays, scalar types, enums
    /// and nested anyOf. String lengths, numeric minimum, scalar const, simple
    /// literal patterns and date assertions also need selected codec support.
    pub fn from_slice(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > Self::MAX_BYTES {
            return Err(Error::Limit("answer schema exceeds 64 KiB"));
        }
        let schema = object(bytes, Self::MAX_BYTES, MAX_DEPTH)
            .map_err(|_| Error::Config("invalid or ambiguous answer schema JSON".into()))?;
        if schema["type"] != "object" || schema.get("anyOf").is_some() {
            return Err(Error::Config("answer schema root must be an object".into()));
        }
        check_supported(&schema, 0)?;
        jsonschema::draft202012::meta::validate(&schema)
            .map_err(|_| Error::Config("invalid answer schema".into()))?;
        let validator = jsonschema::draft202012::options()
            .offline()
            .should_validate_formats(true)
            .build(&schema)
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
        let meta = turn.meta.as_ref()?;
        match (turn.outcome, Finish::answer_from(meta)) {
            (Outcome::Completed, Some(Finish::Answer)) => {
                Some(match self.parse_answer(&turn.answer) {
                    Ok(value) => StructuredAnswer::Validated(value),
                    Err(_) => StructuredAnswer::Invalid,
                })
            }
            (Outcome::Incomplete, Some(Finish::Refused)) => Some(StructuredAnswer::Refused),
            (Outcome::Incomplete, _) => Some(StructuredAnswer::Incomplete),
            (Outcome::Failed, Some(Finish::Answer)) => {
                // A local validation failure preserves the provider's actual stop and usage.
                // Tool/transport failures may also follow an earlier completed model round.
                let last = turn.context_messages.last()?;
                (last.role == crate::conversation::Role::Assistant
                    && last.tool_calls.is_empty()
                    && self.parse_answer(&last.content).is_err())
                .then_some(StructuredAnswer::Invalid)
            }
            // In-memory Turns from earlier SDKs used a synthetic finish reason.
            (Outcome::Failed, None) if meta.finish_reason == "invalid_output" => {
                Some(StructuredAnswer::Invalid)
            }
            _ => None,
        }
    }

    pub fn parse_answer(&self, text: &str) -> Result<Value> {
        let value = object(text.as_bytes(), crate::limits::MAX_OUTPUT_BYTES, MAX_DEPTH)?;
        if !self.validator.is_valid(&value) {
            return Err(Error::Protocol(
                "final answer does not satisfy the selected schema",
            ));
        }
        Ok(value)
    }
}

// Literal ASCII with optional edge anchors only. No escapes, quantifiers,
// character classes or other constructs with engine-specific semantics.
fn literal_pattern(pattern: &str) -> bool {
    if pattern.len() > 128 {
        return false;
    }
    let literal = pattern.strip_prefix('^').unwrap_or(pattern);
    let literal = literal.strip_suffix('$').unwrap_or(literal);
    !literal.is_empty()
        && literal
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" _:-".contains(&b))
}

fn check_supported(schema: &Value, depth: usize) -> Result<()> {
    if depth > 16 {
        return Err(Error::Limit("answer schema nesting exceeds 16 levels"));
    }
    let map = schema
        .as_object()
        .ok_or(Error::Denied("expected an object schema node"))?;
    let includes = |kind: &str| {
        schema["type"] == kind
            || schema["type"]
                .as_array()
                .is_some_and(|types| types.iter().any(|v| v == kind))
    };
    for (key, value) in map {
        let supported = match key.as_str() {
            "type"
            | "properties"
            | "required"
            | "additionalProperties"
            | "items"
            | "enum"
            | "anyOf"
            | "description"
            | "title" => true,
            "minLength" | "maxLength" => includes("string") && value.is_u64(),
            "minimum" => (includes("integer") || includes("number")) && value.is_number(),
            "const" => !value.is_array() && !value.is_object(),
            "pattern" => includes("string") && value.as_str().is_some_and(literal_pattern),
            "format" => includes("string") && value == "date",
            _ => false,
        };
        if !supported {
            return Err(Error::Denied("unsupported strict answer schema keyword"));
        }
    }
    // Never admit an unchecked additionalProperties subschema beside anyOf.
    if includes("object")
        || map.contains_key("properties")
        || map.contains_key("additionalProperties")
    {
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
    fn duplicate_schema_and_answer_keys_are_not_normalized() {
        let duplicate = br#"{"type":"object","properties":{"x":{"type":"string","\u0074ype":"integer"}},"required":["x"],"additionalProperties":false}"#;
        assert!(OutputSchema::from_slice(duplicate).is_err());
        let schema = OutputSchema::from_slice(
            br#"{"type":"object","properties":{"x":{"type":"integer"}},"required":["x"],"additionalProperties":false}"#,
        )
        .unwrap();
        assert!(schema.parse_answer(r#"{"x":0,"\u0078":1}"#).is_err());
    }

    #[test]
    fn admitted_assertions_are_enforced_locally() {
        let mut schema = json!({
            "type":"object", "additionalProperties":false,
            "required":["tag","count","day","kind"],
            "properties":{
                "tag":{"type":"string","minLength":2,"maxLength":3,"pattern":"^A"},
                "count":{"type":"integer","minimum":1},
                "day":{"type":"string","format":"date"},
                "kind":{"type":"string","const":"read"}
            }
        });
        let compile =
            |schema: &Value| OutputSchema::from_slice(&serde_json::to_vec(schema).unwrap());
        let selected = compile(&schema).unwrap();
        let valid = json!({"tag":"A🦉","count":1,"day":"2024-02-29","kind":"read"});
        assert_eq!(selected.parse_answer(&valid.to_string()).unwrap(), valid);
        for (key, bad) in [
            ("tag", json!("A")),
            ("tag", json!("A123")),
            ("tag", json!("BA")),
            ("count", json!(0)),
            ("day", json!("2023-02-29")),
            ("kind", json!("write")),
        ] {
            let mut invalid = valid.clone();
            invalid[key] = bad;
            assert!(selected.parse_answer(&invalid.to_string()).is_err());
        }
        for unsupported in [
            json!({"type":"string","format":"custom"}),
            json!({"type":"string","pattern":"(a+)+"}),
            json!({"type":"string","pattern":"a".repeat(129)}),
            json!({"type":"string","minimum":0}),
            json!({"type":"integer","maximum":9}),
            json!({"anyOf":[{"type":"string"}],"additionalProperties":{"pattern":"(a+)+"}}),
        ] {
            schema["properties"]["tag"] = unsupported;
            assert!(compile(&schema).is_err());
        }
    }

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
