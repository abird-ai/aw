//! Replay-safe current-state observations of exact Agent and Turn targets.
//!
//! Cursors are opaque comparison tokens, not authority or event positions. Reads
//! never consume them. Watch may coalesce intermediate changes and always checks
//! the original owner's current authority before returning a public snapshot.

use super::{AgentRef, AgentView, JobLookup, ObservationCursor, TurnRef, ValidationError};
use serde::{Deserialize, Serialize};

pub const MAX_OBSERVATION_CURSOR_BYTES: usize = 256;
pub const MAX_OBSERVATION_WAIT_MS: u32 = 30_000;

/// Exact canonical observation target, serialized as an Agent or Turn string.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ObservationTarget {
    Agent(AgentRef),
    Turn(TurnRef),
}
impl ObservationTarget {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Agent(reference) => reference.as_str(),
            Self::Turn(reference) => reference.as_str(),
        }
    }
}
impl From<AgentRef> for ObservationTarget {
    fn from(reference: AgentRef) -> Self {
        Self::Agent(reference)
    }
}
impl From<TurnRef> for ObservationTarget {
    fn from(reference: TurnRef) -> Self {
        Self::Turn(reference)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ReadObservationRequest {
    pub target: ObservationTarget,
    /// Omit for an initial snapshot. Reusing a cursor never consumes changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<ObservationCursor>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct WatchObservationRequest {
    pub target: ObservationTarget,
    pub after: ObservationCursor,
    /// Maximum server wait. Zero performs an immediate comparison.
    #[cfg_attr(
        feature = "schema",
        schemars(range(min = 0, max = MAX_OBSERVATION_WAIT_MS))
    )]
    pub wait_ms: u32,
}
impl WatchObservationRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.wait_ms > MAX_OBSERVATION_WAIT_MS {
            return Err(ValidationError(
                "observation wait exceeds 30000 milliseconds",
            ));
        }
        Ok(())
    }
}

/// The same bounded public projection returned by agents.get or jobs.get.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ObservationValue {
    Agent(AgentView),
    Turn(JobLookup),
}
impl ObservationValue {
    pub fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::Agent(value) => value.validate(),
            Self::Turn(value) => value.validate(),
        }
    }

    fn matches_target(&self, target: &ObservationTarget) -> bool {
        match (self, target) {
            (Self::Agent(value), ObservationTarget::Agent(reference)) => {
                &value.agent_ref == reference
            }
            (Self::Turn(value), ObservationTarget::Turn(reference)) => {
                &value.execution_ref == reference
            }
            _ => false,
        }
    }
}

/// Current-state comparison, never a claim that every intermediate event was read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ObservationOutcome {
    Snapshot {
        cursor: ObservationCursor,
        value: ObservationValue,
    },
    Unchanged {
        cursor: ObservationCursor,
    },
    /// The owner can no longer compare this cursor in the current authorized
    /// scope. Start a fresh read without a cursor; do not infer missing effects.
    Stale,
}

impl<'de> Deserialize<'de> for ObservationOutcome {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Serde's internally tagged unit variants accept extra fields. Decode
        // the empty variant as a closed object while preserving the public unit
        // variant and the same wire representation.
        #[derive(Deserialize)]
        #[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
        enum Wire {
            Snapshot {
                cursor: ObservationCursor,
                value: ObservationValue,
            },
            Unchanged {
                cursor: ObservationCursor,
            },
            Stale {},
        }
        Ok(match Wire::deserialize(deserializer)? {
            Wire::Snapshot { cursor, value } => Self::Snapshot { cursor, value },
            Wire::Unchanged { cursor } => Self::Unchanged { cursor },
            Wire::Stale {} => Self::Stale,
        })
    }
}

impl ObservationOutcome {
    pub fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::Snapshot { value, .. } => value.validate(),
            Self::Unchanged { .. } | Self::Stale => Ok(()),
        }
    }

    pub(super) fn validate_for(
        &self,
        target: &ObservationTarget,
        after: Option<&ObservationCursor>,
    ) -> Result<(), ValidationError> {
        match self {
            Self::Snapshot { cursor, value } => {
                if !value.matches_target(target) {
                    return Err(ValidationError(
                        "observation snapshot differs from requested target",
                    ));
                }
                if after == Some(cursor) {
                    return Err(ValidationError(
                        "changed observation snapshot must have a new cursor",
                    ));
                }
            }
            Self::Unchanged { cursor } if after != Some(cursor) => {
                return Err(ValidationError(
                    "unchanged observation must echo the requested cursor",
                ));
            }
            Self::Stale if after.is_none() => {
                return Err(ValidationError(
                    "initial observation must return a snapshot",
                ));
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;

    #[test]
    fn observations_preserve_snapshot_identity_and_require_explicit_comparison() {
        let turn = TurnRef::new("/d:personal/i:alice/p:project/a:main/t:9007199254740993").unwrap();
        let initial = Request::new(
            RequestId::new("read").unwrap(),
            Call::ObservationsRead(ReadObservationRequest {
                target: turn.clone().into(),
                after: None,
            }),
            None,
        )
        .unwrap();
        let first = ObservationCursor::new("obs1.first").unwrap();
        let next = ObservationCursor::new("obs1.next").unwrap();
        let value = ObservationValue::Turn(JobLookup {
            execution_ref: turn.clone(),
            observation: None,
        });
        let response = |request: &Request, outcome: ObservationOutcome| {
            Response::success(
                request.id.clone(),
                match request.method() {
                    Method::ObservationsRead => ResultValue::ObservationsRead(outcome),
                    Method::ObservationsWatch => ResultValue::ObservationsWatch(outcome),
                    _ => unreachable!(),
                },
            )
        };
        let snapshot = ObservationOutcome::Snapshot {
            cursor: first.clone(),
            value: value.clone(),
        };
        let encoded = serde_json::to_vec(&initial).unwrap();
        assert_eq!(decode_request(&encoded).unwrap(), initial);
        assert_eq!(
            serde_json::to_value(&initial).unwrap()["params"]["target"],
            turn.as_str()
        );
        let bytes = serde_json::to_vec(&response(&initial, snapshot.clone())).unwrap();
        decode_response(&bytes)
            .unwrap()
            .validate_for(&initial)
            .unwrap();
        assert!(response(
            &initial,
            ObservationOutcome::Unchanged {
                cursor: first.clone()
            }
        )
        .validate_for(&initial)
        .is_err());
        assert!(response(&initial, ObservationOutcome::Stale)
            .validate_for(&initial)
            .is_err());

        let compared = Request::new(
            RequestId::new("watch").unwrap(),
            Call::ObservationsWatch(WatchObservationRequest {
                target: turn.clone().into(),
                after: first.clone(),
                wait_ms: MAX_OBSERVATION_WAIT_MS,
            }),
            None,
        )
        .unwrap();
        for outcome in [
            ObservationOutcome::Unchanged {
                cursor: first.clone(),
            },
            ObservationOutcome::Snapshot {
                cursor: next.clone(),
                value: value.clone(),
            },
            ObservationOutcome::Stale,
        ] {
            response(&compared, outcome)
                .validate_for(&compared)
                .unwrap();
        }
        assert!(response(&compared, snapshot.clone())
            .validate_for(&compared)
            .is_err());
        assert!(response(
            &compared,
            ObservationOutcome::Unchanged {
                cursor: next.clone()
            }
        )
        .validate_for(&compared)
        .is_err());

        let wrong_turn = Request::new(
            initial.id.clone(),
            Call::ObservationsRead(ReadObservationRequest {
                target: TurnRef::new("/d:personal/i:alice/p:project/a:main/t:1")
                    .unwrap()
                    .into(),
                after: None,
            }),
            None,
        )
        .unwrap();
        assert!(response(&wrong_turn, snapshot.clone())
            .validate_for(&wrong_turn)
            .is_err());
        let wrong_kind = Request::new(
            initial.id.clone(),
            Call::ObservationsRead(ReadObservationRequest {
                target: AgentRef::new(turn.agent_ref()).unwrap().into(),
                after: None,
            }),
            None,
        )
        .unwrap();
        assert!(response(&wrong_kind, snapshot)
            .validate_for(&wrong_kind)
            .is_err());

        let mut watch = match compared.call {
            Call::ObservationsWatch(request) => request,
            _ => unreachable!(),
        };
        watch.wait_ms = 0;
        watch.validate().unwrap();
        watch.wait_ms = MAX_OBSERVATION_WAIT_MS + 1;
        assert!(watch.validate().is_err());
        assert!(ObservationCursor::new("x".repeat(MAX_OBSERVATION_CURSOR_BYTES)).is_ok());
        assert!(ObservationCursor::new("x".repeat(MAX_OBSERVATION_CURSOR_BYTES + 1)).is_err());
        assert!(ObservationCursor::new("not portable\n").is_err());
        assert!(serde_json::from_str::<ObservationTarget>(r#""a:main""#).is_err());
        assert!(serde_json::from_str::<ObservationOutcome>(
            r#"{"status":"stale","cursor":"obs1.forbidden"}"#
        )
        .is_err());
        assert!(serde_json::from_str::<ObservationOutcome>(
            r#"{"status":"unchanged","cursor":"obs1.first","value":null}"#
        )
        .is_err());
        assert!(serde_json::from_str::<WatchObservationRequest>(
            r#"{"target":"/d:personal/i:alice/p:project/a:main","after":"one","wait_ms":1,"caller":"alice"}"#
        ).is_err());

        #[cfg(feature = "schema")]
        {
            let schema = Method::ObservationsWatch.params_schema();
            assert_eq!(
                schema["properties"]["wait_ms"]["maximum"],
                MAX_OBSERVATION_WAIT_MS
            );
            assert_eq!(
                schema["properties"]["after"]["maxLength"],
                MAX_OBSERVATION_CURSOR_BYTES
            );
            assert_eq!(schema["additionalProperties"], false);
            assert!(schema["required"]
                .as_array()
                .unwrap()
                .contains(&"after".into()));
            assert!(Method::ObservationsRead.params_schema()["required"]
                .as_array()
                .unwrap()
                .contains(&"target".into()));
        }
    }
}
