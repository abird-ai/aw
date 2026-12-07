//! Source-owned Job constructors. Registration is keyed at its issuing Agent.
mod file;
use crate::{DecimalU64, TurnRef, ValidationError};
pub use file::{
    FileChange, FileChangeKind, FileChanges, FileCondition, FileWatch, FileWatchSpec,
    MAX_FILE_CHANGE_BYTES,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SourceCondition {
    Alarm {
        #[serde(with = "milliseconds")]
        #[cfg_attr(feature = "schema", schemars(with = "DecimalU64"))]
        at: u64,
    },
    File(FileWatch),
    Changes(FileChanges),
}

mod milliseconds {
    use super::DecimalU64;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(millis: &u64, serializer: S) -> Result<S::Ok, S::Error> {
        DecimalU64::new(*millis).serialize(serializer)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
        DecimalU64::deserialize(deserializer).map(DecimalU64::get)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AlarmRequest {
    pub turn: TurnRef,
    /// UTC Unix time in milliseconds, as a canonical decimal string.
    pub at: DecimalU64,
    #[serde(default)]
    pub wake: bool,
}

fn validate_deadline(at: u64) -> Result<(), ValidationError> {
    if at > i64::MAX as u64 {
        return Err(ValidationError("alarm deadline exceeds supported range"));
    }
    Ok(())
}

impl AlarmRequest {
    /// A local attachment can register a non-waking alarm on its issuing Agent's Turn.
    pub fn is_registration_for(&self, origin: &crate::AgentRef) -> bool {
        !self.wake && self.turn.agent_ref() == origin.as_str()
    }

    pub fn validate(&self) -> Result<(), ValidationError> {
        validate_deadline(self.at.get())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchFileRequest {
    pub turn: TurnRef,
    #[serde(flatten)]
    pub watch: FileWatchSpec,
    #[serde(default)]
    pub wake: bool,
}

impl WatchFileRequest {
    /// Attached directory registration uses the issuing Agent's Turn and leaves wake disabled.
    pub fn is_directory_registration_for(&self, origin: &crate::AgentRef) -> bool {
        !self.wake
            && matches!(self.watch, FileWatchSpec::On(_))
            && self.turn.agent_ref() == origin.as_str()
    }

    pub fn new(turn: TurnRef, watch: impl Into<FileWatchSpec>) -> Self {
        Self {
            turn,
            watch: watch.into(),
            wake: false,
        }
    }
}

/// Scope-bound checkpoint captured before the first change can be recorded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChangeStream {
    pub subject: crate::events::EventSubject,
    pub after: crate::events::EventCheckpoint,
}

impl ChangeStream {
    /// Read retained changes from the position captured when this watch was created.
    pub fn into_read_request(self) -> crate::events::ReadEventsRequest {
        crate::events::ReadEventsRequest::new(
            self.subject.into(),
            crate::events::ReadAfter::Checkpoint(self.after),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(extend(
    "if" = {"properties":{"condition":{"properties":{"kind":{"const":"changes"}}}}},
    "then" = {"required":["stream"]},
    "else" = {"not":{"required":["stream"]}}
)))]
pub struct SourceJobRegistration {
    #[serde(rename = "ref")]
    pub job_ref: String,
    #[serde(rename = "turn")]
    pub parent_turn_ref: String,
    pub condition: SourceCondition,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::operation_receipt::present"
    )]
    #[cfg_attr(feature = "schema", schemars(with = "ChangeStream"))]
    pub stream: Option<ChangeStream>,
}

impl SourceJobRegistration {
    /// Use the issued reference directly with jobs.get or jobs.cancel.
    pub fn reference(&self) -> Result<crate::SourceJobRef, ValidationError> {
        crate::SourceJobRef::new(&self.job_ref)
    }

    pub fn validate(&self) -> Result<(), ValidationError> {
        let turn = TurnRef::new(&self.parent_turn_ref)?;
        let job = crate::SourceJobRef::new(&self.job_ref)?;
        if job.parent_turn_ref() != turn.as_str() {
            return Err(ValidationError("source Job differs from its issuing Turn"));
        }
        match (&self.condition, &self.stream) {
            (SourceCondition::Alarm { at }, None) => validate_deadline(*at),
            (SourceCondition::File(watch), None) => watch.validate(),
            (SourceCondition::Changes(watch), Some(stream))
                if stream.subject.event_name() == "changed"
                    && stream.subject.source_ref() == job.as_str() =>
            {
                watch.validate()
            }
            _ => Err(ValidationError(
                "change stream differs from its registered Job",
            )),
        }
    }

    pub(crate) fn validate_alarm(&self) -> Result<(), ValidationError> {
        if !matches!(self.condition, SourceCondition::Alarm { .. }) {
            return Err(ValidationError("expected alarm registration"));
        }
        self.validate()
    }

    pub(crate) fn validate_file(&self) -> Result<(), ValidationError> {
        if matches!(self.condition, SourceCondition::Alarm { .. }) {
            return Err(ValidationError("expected file registration"));
        }
        self.validate()
    }

    pub(crate) fn validate_for(
        &self,
        turn: &TurnRef,
        condition: &SourceCondition,
    ) -> Result<(), ValidationError> {
        self.validate()?;
        if self.parent_turn_ref != turn.as_str() || self.condition != *condition {
            return Err(ValidationError(
                "source Job differs from its requested registration",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn journaled_alarm_keeps_its_original_operation_key() {
        assert_eq!(
            crate::tool_arguments::invocation_key(crate::Method::Alarm, 7, "call-1").as_str(),
            "d0d3bc2cb4be519ab675015ae85995617b5c7758206fcd9ee5f9e9f96e185e36"
        );
    }

    #[test]
    fn directory_registration_binds_its_initial_checkpoint_to_the_changed_subject() {
        use crate::events::EventSubject;
        let turn = "/d:d/i:i/p:p/a:a/t:1";
        let job = format!("{turn}/j:src_{}", "a".repeat(32));
        let changed = EventSubject::from_resource_ref(&job, "changed").unwrap();
        let spec = json!({"kind":"changes","path":"src","on":["create"]});
        let mut wire = json!({"ref":job,"turn":turn,"condition":spec});
        let validate = |value: &serde_json::Value| {
            serde_json::from_value::<SourceJobRegistration>(value.clone())
                .is_ok_and(|receipt| receipt.validate_file().is_ok())
        };
        assert!(!validate(&wire));
        wire["stream"] = json!({"subject":changed,"after":"ec1_start"});
        assert!(validate(&wire));
        let stream = serde_json::from_value::<SourceJobRegistration>(wire.clone())
            .unwrap()
            .stream
            .unwrap();
        let read = stream.into_read_request();
        assert_eq!(read.subject.as_str(), changed.as_str());
        assert!(
            matches!(read.after, crate::events::ReadAfter::Checkpoint(c) if c.as_str() == "ec1_start")
        );
        wire["stream"]["subject"] =
            json!(EventSubject::from_resource_ref(&job, "settled").unwrap());
        assert!(!validate(&wire));
        wire["stream"]["subject"] = json!(changed);
        wire["condition"] = json!({"kind":"file","path":"src","until":"present"});
        assert!(!validate(&wire));
    }

    #[test]
    fn alarm_registrations_preserve_exact_milliseconds_in_requests_and_receipts() {
        let turn = "/d:d/i:i/p:p/a:a/t:1";
        let job = format!("{turn}/j:src_{}", "1".repeat(32));
        for value in ["9007199254740993", "9223372036854775807"] {
            let request: AlarmRequest =
                serde_json::from_value(json!({"turn":turn,"at":value})).unwrap();
            request.validate().unwrap();
            let wire = json!({"ref":job, "turn":turn, "condition":{"kind":"alarm","at":value}});
            let receipt: SourceJobRegistration = serde_json::from_value(wire.clone()).unwrap();
            receipt.validate_alarm().unwrap();
            assert_eq!(serde_json::to_value(&receipt).unwrap(), wire);
            receipt
                .validate_for(
                    &request.turn,
                    &SourceCondition::Alarm {
                        at: request.at.get(),
                    },
                )
                .unwrap();
        }
        let overflow: AlarmRequest =
            serde_json::from_value(json!({"turn":turn,"at":"9223372036854775808"})).unwrap();
        assert!(overflow.validate().is_err());
        assert!(
            serde_json::from_value::<SourceCondition>(json!({"kind":"alarm","at":10})).is_err()
        );
    }
}
