//! Read-only projections of original operation custody. No ledger, dispatch or retry policy.

use crate::{
    bounded_json::encoded_size,
    execution_ref::{ExecutionRef, ResolvedExecutionRef},
    AgentCreateState, AgentRef, ControlState, InputMutationState, JobVersion, OperationKey,
    OperationLookup, OperationView, QueueState, ValidationError, MAX_RESPONSE_BYTES,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Valid only at the same authenticated host/Store and stable caller. Neither member grants
/// authority. `origin_agent_ref` is the original bound origin, **not** the mutation target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OperationRef {
    pub origin_agent_ref: AgentRef,
    pub operation_key: OperationKey,
}

impl OperationRef {
    /// Local guard before issuing a key-only lookup. Authenticating the host and principal
    /// and checking current disclosure authority remain the connection and owner's jobs.
    pub fn validate_origin(&self, bound_origin: &AgentRef) -> Result<(), ValidationError> {
        if &self.origin_agent_ref != bound_origin {
            return Err(ValidationError("operation ref differs from bound origin"));
        }
        Ok(())
    }
}

/// Disposition of the mutation, not the target's execution or external effect status.
/// None of these is permission to replay. Compaction requires an actual owner tombstone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Disposition {
    NotStarted,
    Accepted,
    Running,
    Applied,
    Failed,
    Cancelled,
    Unknown,
    Compacted,
}

/// Domain value and optional metadata issued by the original owner. Only a canonical,
/// allocated execution belongs here; a requested target or observation is not an allocation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "T: Deserialize<'de>"))]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OperationReceipt<T> {
    pub operation_ref: OperationRef,
    pub disposition: Disposition,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(feature = "schema", schemars(with = "ResolvedExecutionRef"))]
    pub execution_ref: Option<ResolvedExecutionRef>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(feature = "schema", schemars(with = "T"))]
    pub value: Option<T>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    #[cfg_attr(feature = "schema", schemars(with = "JobVersion"))]
    pub observation: Option<JobVersion>,
}

pub(crate) fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    d: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

// Use the existing resolved identity, never a contextual ref interpreted at a new default.
impl Serialize for ResolvedExecutionRef {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.canonical())
    }
}

fn canonical_execution(s: &str) -> Result<ResolvedExecutionRef, ValidationError> {
    let r = ExecutionRef::parse(s).map_err(|_| ValidationError("invalid execution ref"))?;
    if !r.is_canonical() {
        return Err(ValidationError("execution ref must be canonical"));
    }
    r.resolve(None, None)
        .map_err(|_| ValidationError("invalid execution ref"))
}

impl<'de> Deserialize<'de> for ResolvedExecutionRef {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        canonical_execution(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

#[cfg(feature = "schema")]
impl schemars::JsonSchema for ResolvedExecutionRef {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "ResolvedExecutionRef".into()
    }
    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        use crate::execution_ref::{MAX_HANDLE_BYTES, MAX_REF_BYTES, MAX_REF_SEGMENTS};
        let h = format!("[A-Za-z0-9][A-Za-z0-9._~-]{{0,{}}}", MAX_HANDLE_BYTES - 1);
        // The typed parser also checks u32 overflow on a Node coordinate.
        let path = format!("^/d:{h}/i:{h}/p:{h}/a:{h}(/t:{h})?(/j:{h}(/n:[1-9][0-9]{{0,9}})?)*$");
        let segments = format!("^(/[^/]+){{4,{MAX_REF_SEGMENTS}}}$");
        schemars::json_schema!({"type":"string", "pattern":path, "maxLength":MAX_REF_BYTES,
            "allOf":[{"pattern":segments}]})
    }
}

impl<T: Serialize> OperationReceipt<T> {
    /// Check outer correlation and the total serialized payload ceiling. Validate `T` against
    /// its original request separately; a transport may impose a smaller envelope limit.
    pub fn validate_for(&self, expected: &OperationRef) -> Result<(), ValidationError> {
        if &self.operation_ref != expected {
            return Err(ValidationError(
                "receipt differs from original operation ref",
            ));
        }
        encoded_size(self, MAX_RESPONSE_BYTES).map(|_| ())
    }

    /// Decode a standalone receipt payload, bounding bytes before deserializing `T`.
    /// This is not a v2 response decoder and does not replace domain validation.
    pub fn decode_for<'de>(
        bytes: &'de [u8],
        expected: &OperationRef,
    ) -> Result<Self, ValidationError>
    where
        T: Deserialize<'de>,
    {
        if bytes.len() > MAX_RESPONSE_BYTES {
            return Err(ValidationError("operation receipt exceeds byte limit"));
        }
        let receipt: Self = serde_json::from_slice(bytes)
            .map_err(|_| ValidationError("invalid closed operation receipt"))?;
        receipt.validate_for(expected)?;
        Ok(receipt)
    }
}

impl OperationLookup {
    /// Consume a snapshot from the existing, authorized `operations.get` read. Absence at
    /// this instant is not a disposition. No projection creates an observation cursor.
    pub fn into_receipt(
        self,
        bound_origin: &AgentRef,
        expected: &OperationRef,
    ) -> Result<Option<OperationReceipt<OperationView>>, ValidationError> {
        expected.validate_origin(bound_origin)?;
        if self.operation_key != expected.operation_key {
            return Err(ValidationError(
                "lookup differs from original operation key",
            ));
        }
        let Some(view) = self.operation else {
            return Ok(None);
        };
        let (disposition, execution_ref) = fields(&view, expected)?;
        Ok(Some(OperationReceipt {
            operation_ref: expected.clone(),
            disposition,
            execution_ref,
            value: Some(view),
            observation: None,
        }))
    }
}

impl OperationReceipt<OperationView> {
    /// Validate a serialized projection of today's lookup (not a future owner's receipt).
    pub fn validate_projection_for(
        &self,
        bound_origin: &AgentRef,
        expected: &OperationRef,
    ) -> Result<(), ValidationError> {
        expected.validate_origin(bound_origin)?;
        self.validate_for(expected)?;
        let view = self
            .value
            .as_ref()
            .ok_or(ValidationError("original operation value missing"))?;
        let (disposition, execution_ref) = fields(view, expected)?;
        if self.disposition != disposition
            || self.execution_ref != execution_ref
            || self.observation.is_some()
        {
            return Err(ValidationError(
                "projection differs from original operation custody",
            ));
        }
        Ok(())
    }
}

fn input_execution(
    input: &crate::InputSubmission,
    agent: &AgentRef,
) -> Result<Option<ResolvedExecutionRef>, ValidationError> {
    input
        .settled_turn(agent)?
        .map(|turn| canonical_execution(turn.as_str()))
        .transpose()
}

fn fields(
    view: &OperationView,
    expected: &OperationRef,
) -> Result<(Disposition, Option<ResolvedExecutionRef>), ValidationError> {
    view.validate()?;
    if view
        .operation_ref()
        .is_some_and(|original| original != expected)
    {
        return Err(ValidationError(
            "receipt differs from original operation ref",
        ));
    }
    let origin = &expected.origin_agent_ref;
    let disposition = match view {
        OperationView::AgentsCreate(op) => {
            let disposition = match op.state {
                AgentCreateState::Prepared => Disposition::Accepted,
                AgentCreateState::Applied => Disposition::Applied,
                AgentCreateState::Rejected => Disposition::Failed,
                AgentCreateState::Unknown => Disposition::Unknown,
            };
            if let (Some(agent), Some(input)) = (&op.agent_ref, &op.initial_input) {
                return Ok((disposition, input_execution(input, agent)?));
            }
            disposition
        }
        OperationView::AgentsSend(op) => {
            let disposition = match op.receipt.state {
                QueueState::Pending | QueueState::Claimed | QueueState::Accepted => {
                    Disposition::Accepted
                }
                QueueState::Settled => Disposition::Applied,
                QueueState::Deleted => Disposition::Cancelled,
                QueueState::Inspected => Disposition::Unknown,
            };
            return Ok((disposition, input_execution(&op.receipt, &op.agent_ref)?));
        }
        OperationView::JobsSend(op) => op.disposition,
        OperationView::JobsAck(op) => op.disposition,
        OperationView::JobsCancel(op) => match op.state {
            ControlState::Prepared => Disposition::Accepted,
            ControlState::Applied => Disposition::Applied, // control applied, not Turn settlement
            ControlState::Rejected => Disposition::Failed,
            ControlState::Unknown | ControlState::Inspected => Disposition::Unknown,
        },
        OperationView::InputsAdd(op)
        | OperationView::InputsEdit(op)
        | OperationView::InputsDelete(op)
        | OperationView::InputsSend(op) => match op.state {
            InputMutationState::Prepared => Disposition::Accepted,
            InputMutationState::Applied => Disposition::Applied,
            InputMutationState::Rejected => Disposition::Failed,
            InputMutationState::Unknown => Disposition::Unknown,
        },
        OperationView::HarnessesPrepare(op) => {
            if &op.scope_agent_ref != origin {
                return Err(ValidationError(
                    "prepared revision differs from bound origin",
                ));
            }
            Disposition::Applied
        }
        OperationView::Alarm(job) | OperationView::FsWatch(job) => {
            if crate::TurnRef::new(&job.parent_turn_ref)?.agent_ref() != origin.as_str() {
                return Err(ValidationError("source Job belongs to another origin"));
            }
            return Ok((
                Disposition::Applied,
                Some(canonical_execution(&job.job_ref)?),
            ));
        }
        OperationView::HarnessesActivate(_)
        | OperationView::EventsSubscribe(_)
        | OperationView::EventsPublish(_) => Disposition::Applied,
    };
    Ok((disposition, None))
}
