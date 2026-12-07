use crate::execution_ref::{ExecutionRef, ExecutionSegment, Handle};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{fmt, str::FromStr};

/// A bounded contract violation. It contains no request body or authority data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValidationError(pub(crate) &'static str);

impl fmt::Display for ValidationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}
impl std::error::Error for ValidationError {}

pub(crate) fn identifier(value: &str, max: usize) -> Result<(), ValidationError> {
    if value.is_empty()
        || value.len() > max
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-:".contains(&byte))
    {
        return Err(ValidationError(
            "identifier is empty, oversized, or contains unsupported bytes",
        ));
    }
    Ok(())
}

/// Shared staged/direct Input text bound; byte semantics stay outside JSON Schema.
pub(super) fn input_text(value: &str) -> Result<(), ValidationError> {
    if value.is_empty()
        || value.len() > super::MAX_TEXT_BYTES
        || value
            .chars()
            .any(|value| value.is_control() && value != '\n' && value != '\t')
    {
        return Err(ValidationError(
            "text must contain 1..65536 safe UTF-8 bytes",
        ));
    }
    Ok(())
}

macro_rules! string_value {
    ($name:ident, $validate:expr) => {
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);
        impl $name {
            pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
                let value = value.into();
                ($validate)(&value)?;
                Ok(Self(value))
            }
            pub fn as_str(&self) -> &str {
                &self.0
            }
            pub fn into_string(self) -> String {
                self.0
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }
        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }
        impl FromStr for $name {
            type Err = ValidationError;
            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::new(value)
            }
        }
        impl TryFrom<String> for $name {
            type Error = ValidationError;
            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }
        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.0)
            }
        }
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
            }
        }
    };
}

string_value!(RequestId, |value: &str| identifier(value, 64));
// Opaque owner-issued immutable candidate identity, never a disclosure grant.
string_value!(HarnessRevisionRef, |value: &str| identifier(value, 128));
string_value!(InputId, |value: &str| identifier(
    value,
    super::MAX_INPUT_ID_BYTES
));
string_value!(OperationKey, |value: &str| identifier(
    value,
    super::MAX_OPERATION_KEY_BYTES
));

// Portable opaque owner-issued comparison token. Contents never grant authority.
string_value!(JobVersion, |value: &str| identifier(
    value,
    super::MAX_JOB_VERSION_BYTES
));

fn canonical_agent(value: &str) -> Result<(), ValidationError> {
    let parsed =
        ExecutionRef::parse(value).map_err(|_| ValidationError("invalid canonical Agent ref"))?;
    if !parsed.is_canonical() {
        return Err(ValidationError("Agent ref must be fully canonical"));
    }
    let resolved = parsed
        .resolve(None, None)
        .map_err(|_| ValidationError("invalid canonical Agent ref"))?;
    if !resolved.suffix().is_empty() {
        return Err(ValidationError("Agent ref must identify an Agent root"));
    }
    Ok(())
}

string_value!(AgentRef, canonical_agent);

impl AgentRef {
    /// Address a numbered Turn of this Agent. The reference alone does not establish allocation.
    pub fn turn_ref(&self, id: DecimalU64) -> Result<TurnRef, ValidationError> {
        TurnRef::new(format!("{self}/t:{id}"))
    }

    /// Borrow the canonical Project scope without allocation.
    pub fn project_ref(&self) -> &str {
        self.0.rsplit_once("/a:").expect("validated Agent ref").0
    }
    pub fn domain_ref(&self) -> &str {
        self.0.split_once("/i:").expect("validated Agent ref").0
    }
}

fn canonical_scope(value: &str, prefixes: &[&str]) -> Result<(), ValidationError> {
    let body = value
        .strip_prefix('/')
        .ok_or(ValidationError("scope ref must be fully canonical"))?;
    let mut segments = body.split('/');
    for prefix in prefixes {
        let handle = segments
            .next()
            .and_then(|segment| segment.strip_prefix(prefix))
            .ok_or(ValidationError("invalid canonical scope ref"))?;
        Handle::new(handle).map_err(|_| ValidationError("invalid canonical scope handle"))?;
    }
    if segments.next().is_some() {
        return Err(ValidationError("unexpected canonical scope suffix"));
    }
    Ok(())
}

// Canonical Project target, never an authority grant.
string_value!(ProjectRef, |value: &str| canonical_scope(
    value,
    &["d:", "i:", "p:"]
));
// Canonical user or group principal target; kind is resolved by the owner.
string_value!(PrincipalRef, |value: &str| canonical_scope(
    value,
    &["d:", "i:"]
));

string_value!(SandboxRef, |value: &str| canonical_scope(
    value,
    &["d:", "i:", "p:", "s:"]
));

impl SandboxRef {
    pub fn project_ref(&self) -> &str {
        self.0.rsplit_once("/s:").expect("validated Sandbox ref").0
    }
}

impl ProjectRef {
    pub fn domain_ref(&self) -> &str {
        self.0.split_once("/i:").expect("validated Project ref").0
    }
}
impl PrincipalRef {
    pub fn domain_ref(&self) -> &str {
        self.0.split_once("/i:").expect("validated principal ref").0
    }
}

// A durable source issued under an exact parent Turn.
string_value!(SourceJobRef, |value: &str| {
    let (parent, handle) = value
        .rsplit_once("/j:")
        .ok_or(ValidationError("missing source job suffix"))?;
    TurnRef::new(parent)?;
    if !SourceJobRef::is_source_handle(handle) {
        return Err(ValidationError("invalid source job identifier"));
    }
    Ok(())
});
impl SourceJobRef {
    /// The reserved handle allocated by the durable source owner.
    pub fn is_source_handle(handle: &str) -> bool {
        handle.strip_prefix("src_").is_some_and(|id| {
            id.len() == 32
                && id
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
    }
    pub fn parent_turn_ref(&self) -> &str {
        self.as_str()
            .rsplit_once("/j:")
            .expect("validated source job")
            .0
    }
}

/// Exact canonical Turn target; no relative reference or Job suffix is accepted.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TurnRef {
    value: String,
    agent_len: usize,
    turn_id: u64,
}
impl TurnRef {
    pub fn new(value: impl Into<String>) -> Result<Self, ValidationError> {
        let value = value.into();
        let parsed = ExecutionRef::parse(&value)
            .map_err(|_| ValidationError("invalid canonical Turn ref"))?;
        if !parsed.is_canonical() {
            return Err(ValidationError("Turn ref must be fully canonical"));
        }
        let resolved = parsed
            .resolve(None, None)
            .map_err(|_| ValidationError("invalid canonical Turn ref"))?;
        let [ExecutionSegment::Turn(turn)] = resolved.suffix() else {
            return Err(ValidationError("Turn ref requires exactly one Turn suffix"));
        };
        let turn_id = turn
            .as_str()
            .parse::<u64>()
            .ok()
            .filter(|number| *number != 0 && number.to_string() == turn.as_str())
            .ok_or(ValidationError(
                "Turn ID must be a positive canonical decimal",
            ))?;
        let agent_len = value
            .rfind("/t:")
            .ok_or(ValidationError("Turn suffix is missing"))?;
        Ok(Self {
            value,
            agent_len,
            turn_id,
        })
    }
    pub fn as_str(&self) -> &str {
        &self.value
    }
    pub fn agent_ref(&self) -> &str {
        &self.value[..self.agent_len]
    }
    pub fn turn_id(&self) -> u64 {
        self.turn_id
    }
    pub fn into_string(self) -> String {
        self.value
    }
}
impl fmt::Display for TurnRef {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.value)
    }
}
impl AsRef<str> for TurnRef {
    fn as_ref(&self) -> &str {
        &self.value
    }
}
impl FromStr for TurnRef {
    type Err = ValidationError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}
impl TryFrom<String> for TurnRef {
    type Error = ValidationError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}
impl Serialize for TurnRef {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.value)
    }
}
impl<'de> Deserialize<'de> for TurnRef {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

/// Native u64 whose JSON representation is always a canonical decimal string.
/// Numeric JSON, signs, leading zeroes and overflow are rejected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DecimalU64(u64);
impl DecimalU64 {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}
impl From<u64> for DecimalU64 {
    fn from(value: u64) -> Self {
        Self(value)
    }
}
impl fmt::Display for DecimalU64 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}
impl Serialize for DecimalU64 {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}
impl<'de> Deserialize<'de> for DecimalU64 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = DecimalU64;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a canonical decimal u64 string")
            }
            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                if value.is_empty()
                    || value.len() > 20
                    || (value.len() > 1 && value.starts_with('0'))
                    || !value.bytes().all(|byte| byte.is_ascii_digit())
                {
                    return Err(E::custom("invalid canonical decimal u64"));
                }
                value.parse::<u64>().map(DecimalU64).map_err(E::custom)
            }
        }
        deserializer.deserialize_str(Visitor)
    }
}
