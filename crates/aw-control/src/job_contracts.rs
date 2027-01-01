//! The six Jobs operations, using the admitted `jobs_*` argument grammar. These
//! values install no Tool or host route. Portable `jobs.get` accepts canonical
//! Agent, Turn, and durable source targets. A bound finite host also supports
//! canonical Process and Graph status and immediate named-stream reads.
//!
//! A ref, cursor, operation key or rendered receipt is not authority. The host
//! supplies the caller, original execution/Actor binding, grants, cancellation
//! and output owner; none may come from params. Routing, waits, disclosure and
//! effects still require the original owners (including current source access).
//! `j:<handle>[/n:<coordinate>]` is local to its host. A canonical Agent/Turn
//! path or contextual `.`/`^` resolves at the captured owner, not at a new
//! default on retry. Receiving a projection does not authorize provider release.
//!
//! * List/get return status. A Process tail also needs `jobs_read` and producer
//!   access; it creates no delivery proof. List/history cursors are opaque and
//!   bound to the original traversal, host and disclosure scope.
//! * Read returns a fitted raw finite prefix or an authorized Agent projection.
//!   A finite continuation is a raw offset, not the length of rendered text or
//!   Base64. Native delivery can earn owner credit. Portable named-stream
//!   reads leave delivery and ACK watermarks untouched.
//! * Model Send accepts ordinary Agent text or Process-root stdin/EOF
//!   (independent `process.input`). Host-selected input modes and interactive
//!   node writes are separate. A reply or its loss cannot restart work.
//! * ACK is finite-only. Through requires contiguous delivered credit; Finish
//!   releases this owner's known-terminal streams, never independent child Jobs.
//!   Cancel requests intent, not release or physical settlement; closing an
//!   unrelated/root Agent cannot be authorized by a Job reference.
//!
//! Native `aw-tools-adapter::JobRuntime` entries: `list_jobs` and its typed
//! children/tree/Turn selectors, `get_finite`, `read_finite`, `send_finite`,
//! `ack_finite_through`/`finish_finite`, `cancel_finite`. The installed
//! `AgentJobRouter` supplies Agent/Turn status, history, directed Input and
//! control; it is not a second finite output owner.

pub mod payload;

use crate::{execution_ref::MAX_REF_BYTES, OperationKey, ValidationError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Declared operations, not discovery. Never use this list as an enabled profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum JobMethod {
    #[serde(rename = "jobs.list")]
    List,
    #[serde(rename = "jobs.get")]
    Get,
    #[serde(rename = "jobs.read")]
    Read,
    #[serde(rename = "jobs.send")]
    Send,
    #[serde(rename = "jobs.ack")]
    Ack,
    #[serde(rename = "jobs.cancel")]
    Cancel,
}

impl JobMethod {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::List => "jobs.list",
            Self::Get => "jobs.get",
            Self::Read => "jobs.read",
            Self::Send => "jobs.send",
            Self::Ack => "jobs.ack",
            Self::Cancel => "jobs.cancel",
        }
    }

    /// Public mutations require an envelope key, not a key inside Tool params.
    /// Bind it to *original* custody or do not offer the route. Native send/cancel
    /// fingerprint literal arguments (including null vs absent) and retain the
    /// resolved target. The ACK owner uses monotone watermarks/terminal Finish;
    /// that is not a keyed public receipt. Do not advertise one by analogy.
    /// Inspect original custody after loss; never silently resend or re-key.
    pub fn validate_key(self, key: Option<&OperationKey>) -> Result<(), ValidationError> {
        if matches!(self, Self::Send | Self::Ack | Self::Cancel) != key.is_some() {
            return Err(ValidationError("incorrect Jobs operation key presence"));
        }
        Ok(())
    }
}

/// Method-specific ceilings; the original host profile may always narrow them.
/// Raw read bytes and returned/serialized bytes are independent budgets.
#[derive(Clone, Copy, Debug)]
pub struct JobLimits {
    pub list_items: usize,
    pub tail_bytes: usize,
    pub get_wait_ms: u64,
    pub read_bytes: usize,
    pub read_wait_ms: u64,
}

impl JobLimits {
    pub const MAX: Self = Self {
        list_items: 256,
        tail_bytes: 1024,
        get_wait_ms: 30_000,
        read_bytes: 8 * 1024 * 1024,
        read_wait_ms: 30_000,
    };

    pub fn validate(self) -> Result<(), ValidationError> {
        if !(1..=Self::MAX.list_items).contains(&self.list_items)
            || self.tail_bytes > Self::MAX.tail_bytes
            || self.get_wait_ms > Self::MAX.get_wait_ms
            || !(1..=Self::MAX.read_bytes).contains(&self.read_bytes)
            || self.read_wait_ms > Self::MAX.read_wait_ms
        {
            return Err(ValidationError("invalid Jobs limits"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListScope {
    Children,
    Tree,
    Turns,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum JobView {
    Result,
    Stdout,
    Stderr,
    Messages,
    ToolCalls,
    ToolOutputs,
    Trace,
}

impl JobView {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Result => "result",
            Self::Stdout => "stdout",
            Self::Stderr => "stderr",
            Self::Messages => "messages",
            Self::ToolCalls => "tool_calls",
            Self::ToolOutputs => "tool_outputs",
            Self::Trace => "trace",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Encoding {
    Text,
    Base64,
}

/// Raw finite positions. Negative offsets are immediate tail snapshots, not
/// history cursors. Nonnegative offsets span the full unsigned owner range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Offset {
    Absolute(u64),
    Signed(i64),
}

/// One literal input member. EOF serializes as exactly `{"eof":true}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobInput<'a> {
    Text(&'a str),
    Eof,
}

impl Serialize for JobInput<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut input = serializer.serialize_map(Some(1))?;
        match self {
            Self::Text(text) => input.serialize_entry("text", text)?,
            Self::Eof => input.serialize_entry("eof", &true)?,
        }
        input.end()
    }
}

/// Parsed arguments borrow the original JSON. Serializing a constructed value
/// builds fresh Tool arguments; it must not replace the original replay fingerprint.
/// List without ref/scope means mixed roots, not children of `.`.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(untagged)]
pub enum JobParams<'a> {
    List {
        #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
        reference: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        scope: Option<ListScope>,
        #[serde(skip_serializing_if = "Option::is_none")]
        cursor: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        limit: Option<usize>,
    },
    Get {
        #[serde(rename = "ref")]
        reference: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        rev: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        after: Option<&'a str>,
        wait_ms: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        tail: Option<usize>,
    },
    Read {
        #[serde(rename = "ref")]
        reference: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        view: Option<JobView>,
        /// Original bounded Agent history filter; finite streams have none.
        #[serde(skip_serializing_if = "Option::is_none")]
        filter: Option<&'a Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        cursor: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        offset: Option<Offset>,
        #[serde(skip_serializing_if = "Option::is_none")]
        limit: Option<usize>,
        encoding: Encoding,
        wait_ms: u64,
    },
    Send {
        #[serde(rename = "ref")]
        reference: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        rev: Option<u64>,
        input: JobInput<'a>,
    },
    Ack {
        #[serde(rename = "ref")]
        reference: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        view: Option<JobView>,
        /// Some(0) still requires delivery proof. Omitted means explicit Finish
        /// of known-terminal owned output, including unread bytes. Never null.
        #[serde(skip_serializing_if = "Option::is_none")]
        offset: Option<u64>,
    },
    Cancel {
        #[serde(rename = "ref")]
        reference: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        rev: Option<u64>,
    },
}

enum StatusOwner {
    Agent,
    Source,
    Finite,
}

/// Does the reference use the durable status router rather than the live JobManager?
pub fn uses_job_snapshot(reference: &str) -> Result<bool, &'static str> {
    Ok(!matches!(status_owner(reference)?, StatusOwner::Finite))
}

fn status_owner(reference: &str) -> Result<StatusOwner, &'static str> {
    use crate::execution_ref::{ExecutionRef, ExecutionSegment};
    let parsed = ExecutionRef::parse(reference).map_err(|_| "invalid Job status reference")?;
    match parsed.suffix() {
        [] | [ExecutionSegment::Turn(_)] => Ok(StatusOwner::Agent),
        [ExecutionSegment::Job(h)] | [ExecutionSegment::Turn(_), ExecutionSegment::Job(h)] => {
            Ok(if crate::SourceJobRef::is_source_handle(h.as_str()) {
                StatusOwner::Source
            } else {
                StatusOwner::Finite
            })
        }
        [.., ExecutionSegment::Job(h), ExecutionSegment::Node(_)]
            if !crate::SourceJobRef::is_source_handle(h.as_str()) =>
        {
            Ok(StatusOwner::Finite)
        }
        _ => Err("invalid Job status reference"),
    }
}

impl JobParams<'_> {
    pub fn method(&self) -> JobMethod {
        match self {
            Self::List { .. } => JobMethod::List,
            Self::Get { .. } => JobMethod::Get,
            Self::Read { .. } => JobMethod::Read,
            Self::Send { .. } => JobMethod::Send,
            Self::Ack { .. } => JobMethod::Ack,
            Self::Cancel { .. } => JobMethod::Cancel,
        }
    }
}

fn optional<'a, T: Deserialize<'a>>(
    args: &'a Value,
    key: &str,
) -> Result<Option<T>, ValidationError> {
    args.get(key)
        .filter(|v| !v.is_null())
        .map(T::deserialize)
        .transpose()
        .map_err(|_| ValidationError("invalid Jobs argument type or value"))
}

// Serde also accepts externally tagged unit variants ({"text":null}); the
// deployed Tool grammar accepts only a string or null here.
fn keyword<'a, T: Deserialize<'a>>(
    args: &'a Value,
    key: &str,
) -> Result<Option<T>, ValidationError> {
    if args
        .get(key)
        .is_some_and(|v| !v.is_string() && !v.is_null())
    {
        return Err(ValidationError("Jobs keyword must be a string"));
    }
    optional(args, key)
}

fn bounded<T: PartialOrd>(n: Option<T>, low: T, high: T) -> Result<Option<T>, ValidationError> {
    if n.as_ref().is_some_and(|n| n < &low || n > &high) {
        return Err(ValidationError("Jobs argument exceeds configured bound"));
    }
    Ok(n)
}

fn history_filter(filter: &Value) -> Result<(), ValidationError> {
    if matches!(filter.as_str(), Some("default" | "none")) {
        return Ok(());
    }
    let err = ValidationError("invalid Agent history filter");
    let fields = filter.as_object().ok_or(err)?;
    let enabled = |key| fields.get(key).and_then(Value::as_bool) == Some(true);
    if !["result", "messages", "tool_calls", "tool_outputs"]
        .into_iter()
        .any(enabled)
    {
        return Err(err);
    }
    for (key, value) in fields {
        match key.as_str() {
            "result" | "messages" | "tool_calls" | "tool_outputs" | "exclude"
                if value.is_boolean() => {}
            "tools" if enabled("tool_calls") || enabled("tool_outputs") => {
                let names = value.as_array().filter(|v| v.len() <= 64).ok_or(err)?;
                let mut seen = std::collections::BTreeSet::new();
                for name in names {
                    let name = name
                        .as_str()
                        .filter(|n| !n.is_empty() && n.len() <= 128)
                        .ok_or(err)?;
                    if !seen.insert(name) {
                        return Err(err);
                    }
                }
            }
            _ => return Err(err),
        }
    }
    Ok(())
}

/// Local Process and Graph controls. This grammar does not grant access to a Job.
#[derive(Clone, Copy, Debug)]
pub struct FiniteJobs {
    limits: JobLimits,
    node_input: bool,
}

impl FiniteJobs {
    pub fn new(limits: JobLimits) -> Result<Self, ValidationError> {
        limits.validate()?;
        Ok(Self {
            limits,
            node_input: false,
        })
    }
    /// Allow addressing an interactive Graph node. The host still checks its live input grant.
    #[must_use]
    pub fn with_node_input(mut self) -> Self {
        self.node_input = true;
        self
    }

    fn accepts_node(self, method: JobMethod) -> bool {
        match method {
            JobMethod::Cancel | JobMethod::List => false,
            JobMethod::Send => self.node_input,
            _ => true,
        }
    }

    pub fn schema(self, method: JobMethod) -> Result<Value, ValidationError> {
        let mut schema = method.params_schema(self.limits)?;
        let props = schema["properties"]
            .as_object_mut()
            .expect("Job schema object");
        for key in ["scope", "after", "filter"] {
            props.remove(key);
        }
        if method == JobMethod::List {
            props.remove("ref");
            return Ok(schema);
        }
        props.remove("cursor");
        if method == JobMethod::Read {
            props.get_mut("view").expect("read view")["enum"] =
                json!(["result", "stdout", "stderr", null]);
        }
        let pattern = if self.accepts_node(method) {
            "^j:[a-zA-Z0-9][a-zA-Z0-9._~-]{0,63}(/n:[1-9][0-9]{0,9})?$"
        } else {
            "^j:[a-zA-Z0-9][a-zA-Z0-9._~-]{0,63}$"
        };
        props.insert(
            "ref".into(),
            json!({
                "type": "string",
                "maxLength": crate::execution_ref::MAX_JOB_REF_BYTES,
                "pattern": pattern,
            }),
        );
        schema["required"] = if method == JobMethod::Send {
            json!(["ref", "input"])
        } else {
            json!(["ref"])
        };
        Ok(schema)
    }

    /// Decode only after duplicate-safe framing. Never default a missing ref to an Agent.
    pub fn parse<'a>(
        &self,
        method: JobMethod,
        args: &'a Value,
    ) -> Result<JobParams<'a>, ValidationError> {
        method.parse_params(args, self.limits, Some(*self))
    }
}

impl JobMethod {
    /// Original JobsTool parameter schema; descriptors can narrow limits and add
    /// presentation text, never authority. Byte and cross-field checks also run
    /// in `parse`; the resolved target may refuse unsupported combinations.
    pub fn params_schema(self, limits: JobLimits) -> Result<Value, ValidationError> {
        limits.validate()?;
        let reference = json!({"type":"string", "minLength":1, "maxLength":MAX_REF_BYTES});
        let rev = json!({"type":["integer","null"],"minimum":1});
        let cursor = json!({"type":["string","null"],"minLength":1,"maxLength":512});
        let range =
            |min: u64, max: u64| json!({"type":["integer","null"],"minimum":min,"maximum":max});
        let properties = match self {
            Self::List => {
                json!({"ref":reference,"scope":{"type":"string","enum":["children","tree","turns"],"description":"turns lists the selected Agent Turn timeline, newest admission first. children is the default for an explicit ref. tree visits each visible work subtree before the next sibling, excluding the anchor and all Turns. With tree or turns alone the anchor is the current Agent."}, "cursor":cursor, "limit":range(1,limits.list_items as u64)})
            }
            Self::Get => {
                json!({"ref":reference,"rev":rev,"after":{"type":["string","null"],"minLength":1,"maxLength":crate::MAX_JOB_VERSION_BYTES,"description":"Agent, Turn or durable source snapshot version from jobs_get. Use instead of rev for visible snapshot changes."},"wait_ms":range(0, limits.get_wait_ms),"tail":range(0,limits.tail_bytes as u64)})
            }
            Self::Read => {
                json!({"ref":reference,"view":{"type":["string","null"],"enum":["result","stdout","stderr","messages","tool_calls","tool_outputs","trace",null]},
                "filter":{"oneOf":[{"type":"string","enum":["default","none"]},{"type":"object","properties":{
                    "result":{"type":"boolean"},"messages":{"type":"boolean"},"tool_calls":{"type":"boolean"},"tool_outputs":{"type":"boolean"},
                    "tools":{"type":"array","maxItems":64,"items":{"type":"string","minLength":1,"maxLength":128}},"exclude":{"type":"boolean"}},"additionalProperties":false},{"type":"null"}]},
                "cursor":cursor,"offset":{"type":["integer","null"]},"limit":range(1,limits.read_bytes as u64),
                "encoding":{"type":["string","null"],"enum":["text","base64",null]},"wait_ms":range(0,limits.read_wait_ms)})
            }
            Self::Send => {
                json!({"ref":reference,"rev":rev,
                "input":{"oneOf":[{"type":"object","properties":{"text":{"type":"string","maxLength":crate::MAX_TEXT_BYTES}},"required":["text"],"additionalProperties":false},
                    {"type":"object","properties":{"eof":{"const":true}},"required":["eof"],"additionalProperties":false}]}})
            }
            Self::Ack => {
                json!({"ref":reference,"view":{"type":["string","null"],"enum":["result","stdout","stderr",null]},"offset":{"type":"integer","minimum":0}})
            }
            Self::Cancel => json!({"ref":reference,"rev":rev}),
        };
        let mut schema =
            json!({"type":"object","properties":properties,"additionalProperties":false});
        match self {
            Self::Ack | Self::Cancel => schema["required"] = json!(["ref"]),
            Self::Send => schema["required"] = json!(["input"]),
            _ => (),
        }
        Ok(schema)
    }

    /// Structural parser for the original JobsTool params, after bounded frame
    /// decode. This isn't a frame decoder: an attached adapter must reject
    /// duplicate fields before converting wire input to `Value`. Resolving a
    /// ref, validating an anchor/path, granting delivery
    /// credit or acting on a mutation belongs exclusively to its original owner.
    pub fn parse(self, args: &Value, limits: JobLimits) -> Result<JobParams<'_>, &'static str> {
        self.parse_params(args, limits, None).map_err(|err| err.0)
    }

    fn parse_params(
        self,
        args: &Value,
        limits: JobLimits,
        finite: Option<FiniteJobs>,
    ) -> Result<JobParams<'_>, ValidationError> {
        limits.validate()?;
        let keys: &[&str] = match self {
            Self::List => &["ref", "scope", "cursor", "limit"],
            Self::Get => &["ref", "rev", "after", "wait_ms", "tail"],
            Self::Read => &[
                "ref", "view", "filter", "cursor", "offset", "limit", "encoding", "wait_ms",
            ],
            Self::Send => &["ref", "rev", "input"],
            Self::Ack => &["ref", "view", "offset"],
            Self::Cancel => &["ref", "rev"],
        };
        if args
            .as_object()
            .is_none_or(|o| o.keys().any(|k| !keys.contains(&k.as_str())))
        {
            return Err(ValidationError("invalid Jobs argument object"));
        }
        let reference: Option<&str> = optional(args, "ref")?;
        if reference.is_some_and(|r| {
            r.is_empty() || r.len() > MAX_REF_BYTES || r.chars().any(char::is_control)
        }) {
            return Err(ValidationError("invalid execution ref"));
        }
        let required_ref = || reference.ok_or(ValidationError("explicit Job ref required"));
        if let Some(profile) = finite {
            if args.get("scope").is_some()
                || args.get("filter").is_some()
                || args.get("after").is_some()
                || (self != Self::List && args.get("cursor").is_some())
                || (self == Self::List && args.get("ref").is_some())
            {
                return Err(ValidationError("invalid finite Job selector"));
            }
            if self != Self::List {
                let (id, node) = crate::execution_ref::JobRef::parse_parts(required_ref()?)
                    .map_err(|_| ValidationError("expected local finite Job ref"))?;
                if crate::SourceJobRef::is_source_handle(id)
                    || (node.is_some() && !profile.accepts_node(self))
                {
                    return Err(ValidationError("invalid finite Job target"));
                }
            }
        }
        let rev = bounded(optional(args, "rev")?, 1, u64::MAX)?;
        let cursor: Option<&str> = optional(args, "cursor")?;
        if cursor.is_some_and(|s| s.is_empty() || s.len() > 512) {
            return Err(ValidationError("invalid Jobs cursor"));
        }
        let wait = |max| bounded(optional(args, "wait_ms")?, 0, max).map(|n| n.unwrap_or(0));
        let limit = |max| bounded(optional(args, "limit")?, 1, max);
        Ok(match self {
            Self::List => {
                if args.get("ref").is_some_and(Value::is_null)
                    || args.get("scope").is_some_and(Value::is_null)
                {
                    return Err(ValidationError("invalid Jobs list selector"));
                }
                JobParams::List {
                    reference,
                    scope: keyword(args, "scope")?,
                    cursor,
                    limit: limit(limits.list_items)?,
                }
            }
            Self::Get => {
                let after: Option<&str> = optional(args, "after")?;
                let tail = bounded(optional(args, "tail")?, 0, limits.tail_bytes)?;
                let reference = reference.unwrap_or(".");
                let wait_ms = wait(limits.get_wait_ms)?;
                let owner = if finite.is_some() {
                    StatusOwner::Finite
                } else {
                    status_owner(reference).map_err(ValidationError)?
                };
                if !matches!(owner, StatusOwner::Finite) {
                    if tail.is_some() {
                        return Err(ValidationError("tail requires a Process or Graph"));
                    }
                    if rev.is_some() && (after.is_some() || matches!(owner, StatusOwner::Source)) {
                        return Err(ValidationError(
                            "rev cannot select a source Job or combine with after",
                        ));
                    }
                    if wait_ms > 0 && after.is_none() && rev.is_none() {
                        return Err(ValidationError(
                            "waiting requires a revision or snapshot version",
                        ));
                    }
                    if wait_ms > u64::from(crate::MAX_JOB_WAIT_MS) {
                        return Err(ValidationError("snapshot wait exceeds its bound"));
                    }
                    if let Some(version) = after {
                        crate::JobVersion::new(version)?;
                    }
                } else if after.is_some() {
                    return Err(ValidationError(
                        "after requires an Agent, Turn or durable source Job",
                    ));
                }
                JobParams::Get {
                    reference,
                    rev,
                    after,
                    wait_ms,
                    tail,
                }
            }
            Self::Read => {
                let view = keyword(args, "view")?;
                if finite.is_some()
                    && !matches!(
                        view,
                        None | Some(JobView::Result | JobView::Stdout | JobView::Stderr)
                    )
                {
                    return Err(ValidationError("expected finite Job view"));
                }
                let filter = args.get("filter").filter(|f| !f.is_null());
                if let Some(filter) = filter {
                    if view.is_some() {
                        return Err(ValidationError(
                            "jobs_read view and filter are mutually exclusive",
                        ));
                    }
                    history_filter(filter)?;
                }
                let wait_ms = wait(limits.read_wait_ms)?;
                if finite.is_some()
                    && wait_ms != 0
                    && args
                        .get("offset")
                        .and_then(Value::as_i64)
                        .is_some_and(|n| n < 0)
                {
                    return Err(ValidationError(
                        "negative-offset jobs_read is an immediate tail snapshot",
                    ));
                }
                JobParams::Read {
                    reference: reference.unwrap_or("."),
                    view,
                    filter,
                    cursor,
                    offset: args
                        .get("offset")
                        .filter(|v| !v.is_null())
                        .map(|v| {
                            v.as_u64()
                                .map(Offset::Absolute)
                                .or_else(|| v.as_i64().map(Offset::Signed))
                                .ok_or(ValidationError("offset must be a signed byte integer"))
                        })
                        .transpose()?,
                    limit: limit(limits.read_bytes)?,
                    encoding: keyword(args, "encoding")?.unwrap_or(Encoding::Text),
                    wait_ms,
                }
            }
            Self::Send => {
                let err =
                    ValidationError("jobs_send input must be exactly {text:string} or {eof:true}");
                let input = args
                    .get("input")
                    .and_then(Value::as_object)
                    .filter(|o| o.len() == 1)
                    .ok_or(err)?;
                let input = if let Some(text) = input
                    .get("text")
                    .and_then(Value::as_str)
                    .filter(|s| s.len() <= crate::MAX_TEXT_BYTES)
                {
                    JobInput::Text(text)
                } else if input.get("eof").and_then(Value::as_bool) == Some(true) {
                    JobInput::Eof
                } else {
                    return Err(err);
                };
                use crate::execution_ref::{
                    ExecutionRef,
                    ExecutionSegment::{Job, Turn},
                };
                let reference = reference.unwrap_or(".");
                if finite.is_none() {
                    let target = ExecutionRef::parse(reference)
                        .map_err(|_| ValidationError("invalid Job input reference"))?;
                    match target.suffix() {
                        [] if matches!(input, JobInput::Text(_)) => {}
                        // The original Job owner distinguishes Process from Graph.
                        [Job(h)] | [Turn(_), Job(h)]
                            if !crate::SourceJobRef::is_source_handle(h.as_str()) => {}
                        _ => {
                            return Err(ValidationError(
                                "jobs_send requires Agent text or Process root input",
                            ))
                        }
                    }
                }
                JobParams::Send {
                    reference,
                    rev,
                    input,
                }
            }
            Self::Ack => {
                let view = keyword(args, "view")?;
                if !matches!(
                    view,
                    None | Some(JobView::Stdout | JobView::Stderr | JobView::Result)
                ) || args.get("offset").is_some_and(Value::is_null)
                {
                    return Err(ValidationError("invalid Job ACK view or offset"));
                }
                JobParams::Ack {
                    reference: required_ref()?,
                    view,
                    offset: optional(args, "offset")?,
                }
            }
            Self::Cancel => JobParams::Cancel {
                reference: required_ref()?,
                rev,
            },
        })
    }
}

/// Original compact `ToolOutput` projection, not a transcript, mutable Job
/// record or new receipt. Do not derive authority, effect state, raw credit or
/// a replay decision by parsing `content` (which may include untrusted bytes).
/// A failed/absent receipt may follow a committed ACK or partial stdin write;
/// an accepted cancellation is not settlement. Inspect original custody. A
/// transport must report the owner's [`crate::EffectState`] independently;
/// `is_error` is not evidence for `NotStarted`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct JobOutput {
    #[cfg_attr(feature = "schema", schemars(length(max = 262144)))]
    pub content: String,
    pub is_error: bool,
    pub truncated: bool,
}

impl JobOutput {
    /// Decode only a bounded wire projection; never reconstruct or re-run a
    /// Job to fill in a missing response. Outer transports must bound framing.
    pub fn decode(bytes: &[u8], method: JobMethod, budget: usize) -> Result<Self, ValidationError> {
        if bytes.len() > crate::MAX_RESPONSE_BYTES {
            return Err(ValidationError("oversized Jobs response"));
        }
        let output: Self = serde_json::from_slice(bytes)
            .map_err(|_| ValidationError("invalid Jobs output projection"))?;
        output.validate_for(method, budget)?;
        Ok(output)
    }

    /// Apply the original caller's (possibly narrower) content budget. A
    /// transport must also bound its entire encoded frame, including escapes.
    pub fn validate_for(&self, method: JobMethod, budget: usize) -> Result<(), ValidationError> {
        let ceiling = if method == JobMethod::Read {
            256 * 1024
        } else {
            128 * 1024
        };
        if self.content.len() > budget.min(ceiling) {
            return Err(ValidationError("Job projection exceeds result budget"));
        }
        Ok(())
    }
}

#[test]
fn finite_arguments_preserve_terminal_intent_and_target_scope() {
    use JobMethod::*;
    let jobs = FiniteJobs::new(JobLimits::MAX).unwrap();
    for (offset, expected) in [(None, None), (Some(0), Some(0)), (Some(6), Some(6))] {
        let mut args = json!({"ref":"j:local"});
        if let Some(n) = offset {
            args["offset"] = json!(n);
        }
        assert!(matches!(
            jobs.parse(Ack, &args),
            Ok(JobParams::Ack { offset, .. }) if offset == expected
        ));
    }
    assert!(jobs
        .parse(Ack, &json!({"ref":"j:local","offset":null}))
        .is_err());
    let send = json!({"ref":"j:local/n:2","input":{"eof":true}});
    assert!(jobs.parse(Send, &send).is_err());
    assert!(jobs.with_node_input().parse(Send, &send).is_ok());
    assert!(Send.parse(&send, JobLimits::MAX).is_err());
    let read = jobs.schema(Read).unwrap();
    assert!(read["properties"].get("filter").is_none());
    for args in [
        json!({"ref":"."}),
        json!({"ref":"j:local","filter":null}),
        json!({"ref":"j:local","view":"messages"}),
        json!({"ref":"j:local","offset":-1,"wait_ms":1}),
    ] {
        assert!(jobs.parse(Read, &args).is_err());
    }
}
