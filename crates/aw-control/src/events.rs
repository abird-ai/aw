//! Portable Control contracts for Events. Checkpoints record caller-owned progress.
//! The Store checks current authorization for every page. Durable subscription
//! generations survive transport disconnects.
pub use crate::event_subject::{EventPattern, EventSubject};
use crate::{
    sources::{FileChange, MAX_FILE_CHANGE_BYTES},
    AgentRef, DecimalU64, SourceJobRef, ValidationError,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub const MAX_EVENT_WAIT_MS: u32 = 30_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomEventDataError {
    NotObject,
    TooDeep,
    TooLarge,
}

/// Check a custom Event's application payload, not a source Job's EventData or a grant.
/// Count compact JSON bytes without allocating an encoded copy.
pub fn validate_custom_event_data(value: &serde_json::Value) -> Result<(), CustomEventDataError> {
    use serde_json::Value;
    const MAX_BYTES: usize = 4096;
    fn visit(value: &Value, depth: u8, left: &mut usize) -> Result<(), CustomEventDataError> {
        if depth > 8 {
            return Err(CustomEventDataError::TooDeep);
        }
        // Every JSON node occupies at least one byte. Bound shape work on wide inputs too.
        *left = left.checked_sub(1).ok_or(CustomEventDataError::TooLarge)?;
        match value {
            Value::Array(a) => a.iter().try_for_each(|v| visit(v, depth + 1, left)),
            Value::Object(o) => o.values().try_for_each(|v| visit(v, depth + 1, left)),
            _ => Ok(()),
        }
    }
    if !value.is_object() {
        return Err(CustomEventDataError::NotObject);
    }
    let mut left = MAX_BYTES;
    visit(value, 0, &mut left)?;
    crate::bounded_json::encoded_size(value, MAX_BYTES)
        .map(|_| ())
        .map_err(|_| CustomEventDataError::TooLarge)
}

const fn default_read_limit() -> u16 {
    32
}

// Preserve the one existing canonical parser and matcher; no serialized parsed internals.
macro_rules! subject_wire {
    ($ty:ident, $parse:ident) => {
        impl Serialize for $ty {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { s.serialize_str(self.as_str()) }
        }
        impl<'de> Deserialize<'de> for $ty {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                Self::$parse(&String::deserialize(d)?).map_err(|_| serde::de::Error::custom("invalid canonical Event subject or selector"))
            }
        }
        #[cfg(feature = "schema")]
        impl schemars::JsonSchema for $ty {
            fn schema_name() -> std::borrow::Cow<'static,str> { stringify!($ty).into() }
            fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
                schemars::json_schema!({"type":"string","minLength":1,"maxLength":crate::event_subject::MAX_EVENT_SUBJECT_BYTES})
            }
        }
    }
}
subject_wire!(EventPattern, parse_absolute);
subject_wire!(EventSubject, parse);

/// Opaque, immutable position in one caller, bound origin and selector scope.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(!try_from, transparent))]
pub struct EventCheckpoint(
    #[cfg_attr(
        feature = "schema",
        schemars(length(min = 5, max = 96), regex(pattern = "^ec1_[A-Za-z0-9_-]+$"))
    )]
    String,
);
impl TryFrom<String> for EventCheckpoint {
    type Error = ValidationError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        if !(5..=96).contains(&s.len())
            || !s.starts_with("ec1_")
            || !s[4..]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(ValidationError("invalid Event checkpoint"));
        }
        Ok(Self(s))
    }
}
impl EventCheckpoint {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ReadAfter {
    Now,
    Earliest,
    #[serde(untagged)]
    Checkpoint(EventCheckpoint),
}

/// `now` and `earliest` return an empty page with a concrete starting checkpoint.
/// Pass that checkpoint to read markers or wait for future commits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ReadEventsRequest {
    pub subject: EventPattern,
    pub after: ReadAfter,
    /// Maximum visible markers in one response. Defaults to 32.
    #[serde(default = "default_read_limit")]
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 128)))]
    pub limit: u16,
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(range(max = MAX_EVENT_WAIT_MS)))]
    pub wait_ms: u32,
}
impl ReadEventsRequest {
    pub fn new(subject: EventPattern, after: ReadAfter) -> Self {
        Self {
            subject,
            after,
            limit: default_read_limit(),
            wait_ms: 0,
        }
    }

    /// Exact source of a standing watch's change selector. Its owner verifies registration.
    pub fn file_change_source(&self) -> Option<SourceJobRef> {
        self.subject.file_change_source()
    }

    pub fn waits(&self) -> bool {
        self.wait_ms > 0 && matches!(self.after, ReadAfter::Checkpoint(_))
    }

    /// Reserve enough space for a complete Event page. Subjects
    /// are canonical ASCII without JSON escapes. Allow escaped IDs, decimal revisions,
    /// checkpoint, transport wrapper and a short notice when the redundant MCP text is omitted.
    pub fn limit_for_budget(&mut self, bytes: usize) -> Result<(), ValidationError> {
        self.validate()?;
        const WRAPPER_BYTES: usize = 1024;
        const ROW_BYTES: usize = crate::event_subject::MAX_EVENT_SUBJECT_BYTES + 4 * 128 + 128;
        if bytes >= WRAPPER_BYTES && !matches!(self.after, ReadAfter::Checkpoint(_)) {
            // The original owner can return only the new empty baseline here.
            return Ok(());
        }
        let selector = self.subject.as_str();
        let may_include_changes = match selector.rsplit_once(".e:") {
            Some((resource, "changed" | "*")) => resource
                .rsplit('.')
                .next()
                .and_then(|segment| segment.strip_prefix("j:"))
                .is_some_and(|job| job == "*" || SourceJobRef::is_source_handle(job)),
            _ => selector.ends_with(".>"),
        };
        let row_bytes = if may_include_changes {
            ROW_BYTES + MAX_FILE_CHANGE_BYTES + 8 // ,"data":<value>
        } else {
            ROW_BYTES
        };
        let capacity = bytes.saturating_sub(WRAPPER_BYTES) / row_bytes;
        if capacity == 0 {
            return Err(ValidationError(
                "insufficient budget for a complete Event page",
            ));
        }
        self.limit = self.limit.min(u16::try_from(capacity).unwrap_or(u16::MAX));
        Ok(())
    }

    pub fn validate(&self) -> Result<(), ValidationError> {
        if !(1..=128).contains(&self.limit) || self.wait_ms > MAX_EVENT_WAIT_MS {
            return Err(ValidationError("invalid Event read limit or wait"));
        }
        Ok(())
    }
}

impl EventPattern {
    /// The source of an exact directory change selector. Registration belongs to the owner.
    pub fn file_change_source(&self) -> Option<SourceJobRef> {
        EventSubject::parse(self.as_str())
            .ok()?
            .file_change_source()
    }
}

impl EventSubject {
    /// The issuing source Job for a concrete file change marker.
    pub fn file_change_source(&self) -> Option<SourceJobRef> {
        if self.event_name() != "changed" {
            return None;
        }
        SourceJobRef::new(self.source_ref()).ok()
    }
}

/// Typed data emitted by a source owner. The subject selects its domain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum EventData {
    FileChange(FileChange),
}

impl From<FileChange> for EventData {
    fn from(change: FileChange) -> Self {
        Self::FileChange(change)
    }
}

impl EventData {
    fn validate_for(&self, subject: &EventSubject) -> Result<(), ValidationError> {
        match self {
            Self::FileChange(change) => {
                if subject.file_change_source().is_none() {
                    return Err(ValidationError("file change requires its source Job Event"));
                }
                change.validate()
            }
        }
    }
}

/// One authorized original Event. Revisions belong to sources, not one
/// global sequence; different subjects can have the same revision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EventFact {
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 128)))]
    pub id: String,
    pub subject: EventSubject,
    pub event_rev: DecimalU64,
    /// Immutable detail of a Job-scoped directory change.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::operation_receipt::present"
    )]
    #[cfg_attr(feature = "schema", schemars(with = "EventData"))]
    pub data: Option<EventData>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum EventReadResult {
    Page {
        next: EventCheckpoint,
        #[cfg_attr(feature = "schema", schemars(length(max = 128)))]
        events: Vec<EventFact>,
    },
    AuthorizationUnavailable {},
    CheckpointStale {},
    CheckpointExpired {},
}
impl EventReadResult {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if let Self::Page { events, .. } = self {
            if events.len() > 128 {
                return Err(ValidationError("invalid Event page size"));
            }
            let mut ids = std::collections::BTreeSet::new();
            for e in events {
                if e.event_rev.get() == 0
                    || e.id.is_empty()
                    || e.id.len() > 128
                    || !e.id.is_ascii()
                    || e.id.bytes().any(|b| b.is_ascii_control())
                    || !ids.insert(&e.id)
                {
                    return Err(ValidationError("invalid or repeated Event fact"));
                }
                if let Some(data) = &e.data {
                    data.validate_for(&e.subject)?;
                }
            }
        }
        Ok(())
    }

    pub fn validate_for(&self, req: &ReadEventsRequest) -> Result<(), ValidationError> {
        req.validate()?;
        self.validate()?;
        if !matches!(req.after, ReadAfter::Checkpoint(_))
            && !matches!(self, Self::Page { events, .. } if events.is_empty())
        {
            return Err(ValidationError(
                "immediate Event baseline must be an empty page",
            ));
        }
        if let Self::Page { events, .. } = self {
            if events.len() > usize::from(req.limit) {
                return Err(ValidationError("invalid Event page size"));
            }
            if events
                .iter()
                .any(|e| !req.subject.matches_canonical(e.subject.as_str()))
            {
                return Err(ValidationError("out-of-scope Event fact"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SubscribeEventsRequest {
    pub recipient_ref: AgentRef,
    pub subject: EventPattern,
    pub enabled: bool,
    /// Stop after the first durable EventInput admission for this generation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SubscriptionUpdate {
    pub subscription: SubscribeEventsRequest,
    pub changed: bool,
    /// Absent only when disabling a subscription that never existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<DecimalU64>,
}
impl SubscriptionUpdate {
    pub fn validate_for(&self, req: &SubscribeEventsRequest) -> Result<(), ValidationError> {
        if &self.subscription != req
            || self.generation.is_some_and(|n| n.get() == 0)
            || ((req.enabled || self.changed) && self.generation.is_none())
        {
            return Err(ValidationError("invalid Event subscription update"));
        }
        Ok(())
    }
}

/// Host-side marker publication; source must be an exact open Agent under current Control.
/// No caller-selected causal root/hop, data, Turn, schema registration or system Event name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PublishEventRequest {
    pub subject: EventSubject,
}
impl PublishEventRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if !self.subject.event_name().starts_with('#')
            || AgentRef::new(self.subject.source_ref()).is_err()
        {
            return Err(ValidationError("custom Event requires exact Agent source"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum PublicationOutcome {
    Published,
    CausalExhausted,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EventPublication {
    pub subject: EventSubject,
    pub event_rev: DecimalU64,
    pub outcome: PublicationOutcome,
}
pub(crate) fn applied_value<T>(
    receipt: &crate::OperationReceipt<T>,
) -> Result<&T, ValidationError> {
    if receipt.disposition != crate::Disposition::Applied
        || receipt.execution_ref.is_some()
        || receipt.observation.is_some()
    {
        return Err(ValidationError(
            "Event receipt must be an applied marker operation",
        ));
    }
    receipt
        .value
        .as_ref()
        .ok_or(ValidationError("Event receipt is missing its value"))
}

impl EventPublication {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.event_rev.get() == 0
            || !self.subject.event_name().starts_with('#')
            || AgentRef::new(self.subject.source_ref()).is_err()
        {
            return Err(ValidationError("invalid custom Agent Event publication"));
        }
        Ok(())
    }

    pub fn validate_for(&self, req: &PublishEventRequest) -> Result<(), ValidationError> {
        req.validate()?;
        if self.subject != req.subject || self.event_rev.get() == 0 {
            return Err(ValidationError("invalid Event publication result"));
        }
        Ok(())
    }
}
