//! Data contracts for explicitly selected Process Extension ABI 3. No process,
//! provider, registry, scope table or grants are created by decoding a frame.
//! ABI 2 remains separate. Decoding is not installation or dispatch; the
//! selected host adapter owns connection lifetime, invocation scope and grants.

use crate::{
    bounded_json::{encoded_bytes, encoded_size},
    ValidationError,
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::{collections::BTreeSet, num::NonZeroU32};

mod ports;
pub use ports::*;

pub const ABI: u8 = 3;
pub const MAX_FRAME_BYTES: usize = 256 * 1024;
pub const MAX_MANIFEST_BYTES: usize = 128 * 1024;
pub const MAX_DEFINITIONS: usize = 64;
pub const MAX_NESTED_CALLS: u16 = 256;
pub const MAX_CALLBACK_DEPTH: u8 = 8;
const MAX_BODY_BYTES: usize = 128 * 1024;
const MAX_INPUT_BYTES: usize = 64 * 1024;
const MAX_SCHEMA_BYTES: usize = 16 * 1024;

type Result<T> = std::result::Result<T, ValidationError>;

/// Frame a JSONL value for either Process Extension ABI. Includes the newline
/// in the byte budget; `FileTooLarge` distinguishes a limit from serialization
/// failure. The caller still owns validation of the message shape.
pub fn encode_frame(value: &impl Serialize) -> serde_json::Result<Vec<u8>> {
    let mut frame = encoded_bytes(value, MAX_FRAME_BYTES - 1)?;
    frame.push(b'\n');
    Ok(frame)
}

/// Bounded protocol label; not an authenticated identity or access token.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct Token(String);
impl Token {
    pub fn new(s: impl Into<String>) -> Result<Self> {
        Self::try_from(s.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl TryFrom<String> for Token {
    type Error = ValidationError;
    fn try_from(s: String) -> Result<Self> {
        if s.is_empty()
            || s.len() > 128
            || !s
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
        {
            return Err(ValidationError("invalid extension label"));
        }
        Ok(Self(s))
    }
}
#[cfg(feature = "schema")]
impl schemars::JsonSchema for Token {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "ExtensionLabel".into()
    }
    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({"type":"string","minLength":1,"maxLength":128,"pattern":"^[A-Za-z0-9_.:-]+$"})
    }
}

/// Only encoded extension-owned values use JSON. Native callbacks stay typed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Value")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(with = "Value"))]
pub struct Body(Value);
impl Body {
    pub fn new(value: Value) -> Result<Self> {
        Self::try_from(value)
    }
    pub fn get(&self) -> &Value {
        &self.0
    }
    pub fn into_value(self) -> Value {
        self.0
    }

    /// Borrowed preflight before admitting an Agent Tool proposal.
    pub fn validate_input(value: &Value) -> Result<()> {
        Self::validate_size(value, MAX_INPUT_BYTES)
    }

    fn validate_size(value: &Value, limit: usize) -> Result<()> {
        fn walk(v: &Value, depth: u8, left: &mut usize) -> Result<()> {
            if depth > 32 || *left == 0 {
                return Err(ValidationError("extension value exceeds structural bound"));
            }
            *left -= 1;
            match v {
                Value::Array(a) => {
                    for item in a {
                        walk(item, depth + 1, left)?;
                    }
                }
                Value::Object(o) => {
                    for item in o.values() {
                        walk(item, depth + 1, left)?;
                    }
                }
                _ => (),
            }
            Ok(())
        }
        walk(value, 0, &mut 4096)?;
        encoded_size(value, limit).map(|_| ())
    }
}
impl TryFrom<Value> for Body {
    type Error = ValidationError;
    fn try_from(value: Value) -> Result<Self> {
        Self::validate_size(&value, MAX_BODY_BYTES)?;
        Ok(Self(value))
    }
}

/// Closed dynamic subset. In particular this is not the set of native roles:
/// provider/process hooks, trust policy and environment drivers cannot register.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Tool,
    PromptHook,
    ToolCallHook,
    ToolResultHook,
    Action,
    Resource,
    View,
    Event,
    EventHandler,
    Ui,
    Setting,
    State,
}
impl Role {
    /// Wire shape only. A callable declaration is not an invocation grant.
    pub fn callable(self) -> bool {
        !matches!(
            self,
            Self::Resource | Self::Event | Self::Setting | Self::State
        )
    }
    fn hook(self) -> bool {
        matches!(
            self,
            Self::PromptHook | Self::ToolCallHook | Self::ToolResultHook
        )
    }
    fn result_limit(self) -> usize {
        if self == Self::View {
            32 * 1024
        } else {
            MAX_BODY_BYTES
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DefinitionRef {
    pub owner: Token,
    pub role: Role,
    pub id: Token,
    pub revision: Token,
    pub contract_version: NonZeroU32,
}

/// Dynamic State is Agent-local. Shared-service/native writer authority is not
/// a selectable wire field. Semantic meaning and value schema are independent
/// of component implementation and interface versions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct StateContract {
    pub namespace: Token,
    pub schema_version: NonZeroU32,
    pub semantics: Token,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Declaration {
    pub definition: DefinitionRef,
    pub input_schema: Body,
    pub result_schema: Body,
    #[cfg_attr(feature = "schema", schemars(length(max = 24)))]
    pub requested_ports: Vec<Port>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<StateContract>,
}

impl Declaration {
    /// Wire checks shared by host selection and complete-offer validation.
    /// This neither compiles the schemas nor grants a port.
    pub fn validate(&self) -> Result<()> {
        let role = self.definition.role;
        if self.state.is_some() != (role == Role::State) {
            return Err(ValidationError(
                "State semantics required only on State keys",
            ));
        }
        let ports = &self.requested_ports;
        if ports.len() > 24
            || (!role.callable() && !ports.is_empty())
            || ports
                .iter()
                .enumerate()
                .any(|(i, p)| ports[..i].contains(p) || (role == Role::View && !p.is_read_only()))
        {
            return Err(ValidationError("invalid ports for extension role"));
        }
        check_schema(&self.input_schema)?;
        check_schema(&self.result_schema)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: Token,
    pub revision: Token,
    #[cfg_attr(feature="schema", schemars(length(max=MAX_DEFINITIONS)))]
    pub definitions: Vec<Declaration>,
}
impl Manifest {
    /// Validate the whole account-free advertisement before offering any member
    /// for native resolution. The host still compiles the schemas and applies
    /// its own selection and registry CAS; this is never an activation grant.
    pub fn validate_for(&self, selected: &Token) -> Result<()> {
        if &self.name != selected || self.definitions.len() > MAX_DEFINITIONS {
            return Err(ValidationError(
                "invalid selected extension or declaration count",
            ));
        }
        encoded_size(self, MAX_MANIFEST_BYTES)?;
        let mut ids = BTreeSet::new();
        let (mut tools, mut views, mut hooks) = (0, 0, 0);
        for decl in &self.definitions {
            let r = &decl.definition;
            if r.owner != self.name || !ids.insert((r.role, &r.id)) {
                return Err(ValidationError(
                    "foreign or duplicate extension contribution",
                ));
            }
            tools += usize::from(r.role == Role::Tool);
            views += usize::from(r.role == Role::View);
            hooks += usize::from(r.role.hook());
            if tools > 32 || hooks > 3 || views > 16 {
                return Err(ValidationError("extension role count exceeds bound"));
            }
            decl.validate()?;
        }
        Ok(())
    }

    pub fn resolve(&self, pin: &DefinitionRef) -> Result<&Declaration> {
        self.definitions
            .iter()
            .find(|d| &d.definition == pin)
            .ok_or(ValidationError("exact extension definition unavailable"))
    }
}

fn check_schema(schema: &Body) -> Result<()> {
    fn refs(v: &Value) -> bool {
        match v {
            Value::Object(o) => o.iter().all(|(k, v)| match k.as_str() {
                "$id" | "$dynamicRef" | "$recursiveRef" => false,
                "$ref" => v
                    .as_str()
                    .is_some_and(|s| s.starts_with("#/$defs/") || s.starts_with("#/definitions/")),
                "$schema" => v == "https://json-schema.org/draft/2020-12/schema",
                _ => refs(v),
            }),
            Value::Array(a) => a.iter().all(refs),
            _ => true,
        }
    }
    if !matches!(schema.get(), Value::Object(_) | Value::Bool(_)) || !refs(schema.get()) {
        return Err(ValidationError(
            "invalid or externally resolved extension schema",
        ));
    }
    encoded_size(schema, MAX_SCHEMA_BYTES).map(|_| ())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Budget {
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 600000)))]
    pub remaining_ms: u32,
    #[cfg_attr(feature="schema", schemars(range(max=MAX_NESTED_CALLS)))]
    pub nested_calls: u16,
    #[cfg_attr(feature="schema", schemars(range(max=MAX_CALLBACK_DEPTH)))]
    pub depth: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Invoke {
    pub definition: DefinitionRef,
    pub invocation: Token,
    pub budget: Budget,
    pub input: Body,
}
impl Invoke {
    /// Match this callback's exact contribution, host-selected invocation and
    /// currently granted port. Call only with the *live* callback of the same
    /// connection generation. The transport owner enforces root deadline,
    /// remaining credits, poison/expiry and no synchronous same-process re-entry;
    /// the original operation owner still checks its target, authority and intent.
    pub fn check_port(
        &self,
        call: &PortCall,
        declaration: &Declaration,
        granted: &[Port],
    ) -> Result<()> {
        let port = call.port();
        if self.definition != declaration.definition
            || self.invocation != *call.invocation()
            || !self.definition.role.callable()
            || !declaration.requested_ports.contains(&port)
            || !granted.contains(&port)
        {
            return Err(ValidationError("port is not selected for this invocation"));
        }
        call.validate()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(
    tag = "method",
    content = "params",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum HostCall {
    Describe { extension: Token },
    Invoke(Invoke),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum Call {
    Host(HostCall),
    Child(PortCall),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
// The flattened call's tagged grammar rejects unknown keys. Adding an outer
// `deny_unknown_fields` also rejects `method` and `params` on valid requests.
pub struct Request {
    pub v: u8,
    pub id: Token,
    #[serde(flatten)]
    pub call: Call,
}

// The tagged method branches are closed objects. Serde flattens v/id into
// each branch; merely intersecting two independently closed schemas would
// reject every legitimate frame. Derive method/params from the real DTOs.
#[cfg(feature = "schema")]
impl schemars::JsonSchema for Request {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "ExtensionRequest".into()
    }
    fn json_schema(g: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let mut branches = Vec::new();
        for (prefix, calls) in [
            ("h", HostCall::json_schema(g)),
            ("c", PortCall::json_schema(g)),
        ] {
            for mut branch in calls.to_value()["oneOf"]
                .as_array()
                .expect("tagged methods")
                .clone()
            {
                branch["properties"]["v"] = serde_json::json!({"const": ABI});
                branch["properties"]["id"] = serde_json::json!({"type":"string", "pattern": format!("^{prefix}:[1-9][0-9]{{0,19}}$")});
                branch["required"] = serde_json::json!(["v", "id", "method", "params"]);
                branches.push(branch);
            }
        }
        schemars::json_schema!({"oneOf":branches})
    }
}

/// Correlation IDs are positive canonical decimal u64s in disjoint namespaces.
fn valid_id(id: &Token, host: bool) -> bool {
    id.as_str()
        .strip_prefix(if host { "h:" } else { "c:" })
        .is_some_and(|n| {
            !n.is_empty()
                && !n.starts_with('0')
                && n.bytes().all(|b| b.is_ascii_digit())
                && n.parse::<u64>().is_ok()
        })
}

fn decode_line<'a, T: Deserialize<'a>>(line: &'a [u8]) -> Result<T> {
    if line.len() >= MAX_FRAME_BYTES || line.iter().any(|b| matches!(b, b'\r' | b'\n')) {
        return Err(ValidationError(
            "expected one bounded extension JSONL frame without its terminator",
        ));
    }
    // A derived struct can also accept a positional array. ABI 3 frames
    // are objects, regardless of the request or reply DTO's Serde behavior.
    if line.trim_ascii_start().first() != Some(&b'{') {
        return Err(ValidationError("expected an extension frame object"));
    }
    serde_json::from_slice(line).map_err(|_| ValidationError("invalid extension frame"))
}
impl Request {
    pub fn decode(line: &[u8]) -> Result<Self> {
        let r: Self = decode_line(line)?;
        r.validate()?;
        Ok(r)
    }
    pub fn validate(&self) -> Result<()> {
        self.validate_call()?;
        encoded_size(self, MAX_FRAME_BYTES - 1).map(|_| ())
    }

    fn validate_call(&self) -> Result<()> {
        if self.v != ABI || !valid_id(&self.id, matches!(self.call, Call::Host(_))) {
            return Err(ValidationError(
                "unsupported extension ABI or wrong peer request ID",
            ));
        }
        match &self.call {
            Call::Host(HostCall::Invoke(i)) => {
                if !i.definition.role.callable()
                    || !(1..=600_000).contains(&i.budget.remaining_ms)
                    || i.budget.depth > MAX_CALLBACK_DEPTH
                    || i.budget.nested_calls > MAX_NESTED_CALLS
                {
                    return Err(ValidationError(
                        "invalid extension callback or causal budget",
                    ));
                }
                encoded_size(&i.input, MAX_INPUT_BYTES)?;
            }
            Call::Child(c) => c.validate()?,
            Call::Host(HostCall::Describe { .. }) => (),
        }
        Ok(())
    }

    /// Validate the request once and borrow it for reply correlation.
    pub fn checked(&self) -> Result<CheckedRequest<'_>> {
        self.validate()?;
        Ok(CheckedRequest(self))
    }

    /// Encode a complete bounded JSONL request and retain its reply correlation.
    /// The frame's byte limit includes the newline.
    pub fn encode_checked(&self) -> Result<(CheckedRequest<'_>, Vec<u8>)> {
        self.validate_call()?;
        let frame = encode_frame(self)
            .map_err(|_| ValidationError("JSON encoding exceeds its byte bound"))?;
        Ok((CheckedRequest(self), frame))
    }
}

/// Immutable wire validation, not a live invocation, deadline or grant.
pub struct CheckedRequest<'a>(&'a Request);

/// Fixed error codes never quote a contribution's private input. Unknown means
/// inspect the original owner, never resend. Decoder errors and incomplete,
/// mismatched or cancelled IO poison the selected connection at its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    InvalidArgument,
    PermissionDenied,
    Unavailable,
    Conflict,
    LimitExceeded,
    UnknownOutcome,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
pub struct Reply<T = Body> {
    pub v: u8,
    pub id: Token,
    pub ok: bool,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub result: Option<T>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub error: Option<Fault>,
}
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

pub enum Answer {
    Manifest(Manifest),
    Returned(Body),
    Failed(Fault),
}
impl Reply {
    pub fn decode_for(request: &Request, line: &[u8]) -> Result<Answer> {
        request.checked()?.decode_reply(line)
    }
}

impl<'a> CheckedRequest<'a> {
    pub fn request(&self) -> &'a Request {
        self.0
    }

    /// Decode a reply without revalidating the immutable original request.
    pub fn decode_reply(&self, line: &[u8]) -> Result<Answer> {
        let request = self.request();
        let reply: Reply<&serde_json::value::RawValue> = decode_line(line)?;
        if reply.v != ABI || reply.id != request.id {
            return Err(ValidationError("mismatched extension response"));
        }
        match (reply.ok, reply.result, reply.error) {
            (false, None, Some(f)) => Ok(Answer::Failed(f)),
            (true, Some(raw), None) => match &request.call {
                Call::Host(HostCall::Describe { extension }) => {
                    if raw.get().len() > MAX_MANIFEST_BYTES {
                        return Err(ValidationError("extension manifest exceeds byte limit"));
                    }
                    let m: Manifest = serde_json::from_str(raw.get())
                        .map_err(|_| ValidationError("malformed extension manifest"))?;
                    m.validate_for(extension)?;
                    Ok(Answer::Manifest(m))
                }
                _ => {
                    let max = match &request.call {
                        Call::Host(HostCall::Invoke(i)) => i.definition.role.result_limit(),
                        _ => MAX_BODY_BYTES,
                    };
                    if raw.get().len() > max {
                        return Err(ValidationError("extension result exceeds role limit"));
                    }
                    let body: Body = serde_json::from_str(raw.get())
                        .map_err(|_| ValidationError("invalid extension result"))?;
                    if let Call::Child(c) = &request.call {
                        c.validate_reply(&body)?;
                    }
                    Ok(Answer::Returned(body))
                }
            },
            _ => Err(ValidationError(
                "invalid extension result/error combination",
            )),
        }
    }
}
