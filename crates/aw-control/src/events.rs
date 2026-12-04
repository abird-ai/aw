//! Data contracts, not Control methods. The original Event scan/placement/disclosure owners
//! authorize each read. A read cursor is **consuming**, unlike `ObservationCursor`. A dropped
//! reply may have advanced it. Subscription generations survive transport disconnects.
//! This initial public profile reads marker metadata and publishes payload-free custom signals.

pub use crate::event_subject::{EventPattern, EventSubject};
use crate::{AgentRef, DecimalU64, ValidationError, MAX_OBSERVATION_WAIT_MS};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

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

/// Store-issued progress in one selector, placement and caller scope. Never a Store position.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema), schemars(!try_from, transparent))]
pub struct EventCursor(#[cfg_attr(feature = "schema", schemars(length(min = 1, max = 96)))] String);
impl TryFrom<String> for EventCursor {
    type Error = ValidationError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        if s.is_empty() || s.len() > 96 || !s.is_ascii() || s.bytes().any(|b| b.is_ascii_control())
        {
            return Err(ValidationError("invalid Event cursor"));
        }
        Ok(Self(s))
    }
}
impl EventCursor {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ReadAfter {
    Now {},
    Cursor { cursor: EventCursor },
}

/// Explicit `now` opens a future-only cursor. A repeated `now` is another cursor, not replay.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ReadEventsRequest {
    pub subject: EventPattern,
    pub after: ReadAfter,
    /// Keep the entire metadata-only page representable before its owner advances the cursor.
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = 128)))]
    pub limit: u16,
    #[cfg_attr(feature = "schema", schemars(range(max = MAX_OBSERVATION_WAIT_MS)))]
    pub wait_ms: u32,
}
impl ReadEventsRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if !(1..=128).contains(&self.limit) || self.wait_ms > MAX_OBSERVATION_WAIT_MS {
            return Err(ValidationError("invalid Event read limit or wait"));
        }
        Ok(())
    }
}

/// Metadata from one authorized original marker. Revisions belong to sources, not one
/// global sequence; different subjects can have the same revision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EventFact {
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 128)))]
    pub id: String,
    pub subject: EventSubject,
    pub event_rev: DecimalU64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum EventReadResult {
    Page {
        cursor: EventCursor,
        #[cfg_attr(feature = "schema", schemars(length(max = 128)))]
        events: Vec<EventFact>,
    },
    AuthorizationUnavailable {
        cursor: EventCursor,
    },
    CursorStale {},
    CursorExpired {},
}
impl EventReadResult {
    pub fn validate_for(&self, req: &ReadEventsRequest) -> Result<(), ValidationError> {
        req.validate()?;
        if matches!(req.after, ReadAfter::Now {})
            && req.wait_ms == 0
            && !matches!(self, Self::Page { events, .. } if events.is_empty())
        {
            return Err(ValidationError(
                "immediate Event baseline must be an empty page",
            ));
        }
        let cursor = match self {
            Self::Page { cursor, events } => {
                if events.len() > usize::from(req.limit) {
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
                        || !req.subject.matches_canonical(e.subject.as_str())
                    {
                        return Err(ValidationError(
                            "invalid, repeated or out-of-scope Event fact",
                        ));
                    }
                }
                cursor
            }
            Self::AuthorizationUnavailable { cursor } => cursor,
            Self::CursorExpired {} | Self::CursorStale {} => return Ok(()),
        };
        if matches!(&req.after, ReadAfter::Cursor {cursor: prior} if prior != cursor) {
            return Err(ValidationError("wrong consuming Event cursor"));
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
impl EventPublication {
    pub fn validate_for(&self, req: &PublishEventRequest) -> Result<(), ValidationError> {
        req.validate()?;
        if self.subject != req.subject || self.event_rev.get() == 0 {
            return Err(ValidationError("invalid Event publication result"));
        }
        Ok(())
    }
}
