//! Non-consuming snapshots of canonical Agent, Turn, durable source and finite Job roots.
use super::{
    AgentRef, AgentView, DecimalU64, HarnessBinding, JobLookup, JobVersion, SourceJobRef, TurnRef,
    ValidationError,
};
use crate::{FiniteJobKind, FiniteJobState, FiniteRef};
use serde::{Deserialize, Serialize};

pub const MAX_JOB_VERSION_BYTES: usize = 256;
pub const MAX_JOB_WAIT_MS: u32 = 30_000;

/// Exact canonical job snapshot target, serialized as a canonical resource reference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum JobTarget {
    Agent(AgentRef),
    Turn(TurnRef),
    Source(SourceJobRef),
    Finite(
        #[serde(deserialize_with = "finite_root")]
        #[cfg_attr(
            feature = "schema",
            schemars(schema_with = "super::schema::finite_root_ref")
        )]
        FiniteRef,
    ),
}
impl JobTarget {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Agent(reference) => reference.as_str(),
            Self::Turn(reference) => reference.as_str(),
            Self::Source(reference) => reference.as_str(),
            Self::Finite(reference) => reference.as_str(),
        }
    }
}
fn finite_root<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<FiniteRef, D::Error> {
    let reference = FiniteRef::deserialize(deserializer)?;
    if reference.is_node() {
        return Err(serde::de::Error::custom("expected a finite Job root"));
    }
    Ok(reference)
}

impl From<FiniteRef> for JobTarget {
    fn from(reference: FiniteRef) -> Self {
        Self::Finite(reference)
    }
}
impl From<AgentRef> for JobTarget {
    fn from(reference: AgentRef) -> Self {
        Self::Agent(reference)
    }
}
impl From<TurnRef> for JobTarget {
    fn from(reference: TurnRef) -> Self {
        Self::Turn(reference)
    }
}

impl From<SourceJobRef> for JobTarget {
    fn from(reference: SourceJobRef) -> Self {
        Self::Source(reference)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum CancellableJobRef {
    Turn(TurnRef),
    Source(SourceJobRef),
    Finite(
        #[serde(deserialize_with = "finite_root")]
        #[cfg_attr(
            feature = "schema",
            schemars(schema_with = "super::schema::finite_root_ref")
        )]
        FiniteRef,
    ),
}
impl CancellableJobRef {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Turn(r) => r.as_str(),
            Self::Source(r) => r.as_str(),
            Self::Finite(r) => r.as_str(),
        }
    }

    pub(super) fn validate(&self) -> Result<(), ValidationError> {
        if matches!(self, Self::Finite(r) if r.is_node()) {
            return Err(ValidationError("expected a finite Job root"));
        }
        Ok(())
    }
}
impl From<FiniteRef> for CancellableJobRef {
    fn from(r: FiniteRef) -> Self {
        Self::Finite(r)
    }
}
impl From<TurnRef> for CancellableJobRef {
    fn from(r: TurnRef) -> Self {
        Self::Turn(r)
    }
}
impl From<SourceJobRef> for CancellableJobRef {
    fn from(r: SourceJobRef) -> Self {
        Self::Source(r)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SourceJobKind {
    Alarm,
    File,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SourceJobState {
    Waiting,
    Completed,
    Cancelled,
    Failed,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SourceJobStatus {
    pub kind: SourceJobKind,
    pub state: SourceJobState,
    pub revision: DecimalU64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SourceJobView {
    #[serde(rename = "ref")]
    pub job_ref: SourceJobRef,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "super::schema::RequiredNullable<SourceJobStatus>")
    )]
    pub observation: Option<SourceJobStatus>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(extend(
    "if" = {"required":["wait_ms"],"properties":{"wait_ms":{"minimum":1}}},
    "then" = {"required":["after"],"properties":{"after":{"type":"string"}}}
)))]
pub struct GetJobRequest {
    #[serde(rename = "ref")]
    pub target: JobTarget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<JobVersion>,
    #[serde(default, skip_serializing_if = "is_zero")]
    #[cfg_attr(feature = "schema", schemars(range(min = 0, max = MAX_JOB_WAIT_MS)))]
    pub wait_ms: u32,
}

impl<T: Into<JobTarget>> From<T> for GetJobRequest {
    fn from(target: T) -> Self {
        Self {
            target: target.into(),
            after: None,
            wait_ms: 0,
        }
    }
}
impl From<CancellableJobRef> for GetJobRequest {
    fn from(target: CancellableJobRef) -> Self {
        match target {
            CancellableJobRef::Turn(r) => r.into(),
            CancellableJobRef::Source(r) => r.into(),
            CancellableJobRef::Finite(r) => r.into(),
        }
    }
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

impl GetJobRequest {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if matches!(&self.target, JobTarget::Finite(reference) if reference.is_node()) {
            return Err(ValidationError("expected a finite Job root"));
        }
        if self.wait_ms > MAX_JOB_WAIT_MS {
            return Err(ValidationError("job wait exceeds 30000 milliseconds"));
        }
        if self.wait_ms != 0 && self.after.is_none() {
            return Err(ValidationError("job wait requires a previous version"));
        }
        Ok(())
    }
}

/// Metadata of one exposed finite root. Uncertainty can exist before or after settlement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FiniteJobView {
    #[serde(rename = "ref", deserialize_with = "finite_root")]
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "super::schema::finite_root_ref")
    )]
    pub job_ref: FiniteRef,
    pub kind: FiniteJobKind,
    pub state: FiniteJobState,
    pub settled: bool,
    pub finished: u32,
    #[cfg_attr(feature = "schema", schemars(range(min = 1)))]
    pub total: u32,
}

impl FiniteJobView {
    /// Address one exact node for stream delivery and ACK. A Process has node 1;
    /// its root still addresses the Process directly for inspection and stdin.
    pub fn node(&self, coordinate: u32) -> Result<FiniteRef, ValidationError> {
        use crate::execution_ref::NodeCoordinate;
        let invalid = ValidationError("expected a coordinate within the finite Job");
        if coordinate > self.total || self.kind == FiniteJobKind::Process && coordinate != 1 {
            return Err(invalid);
        }
        let coordinate = NodeCoordinate::new(coordinate).map_err(|_| invalid)?;
        FiniteRef::try_from(format!("{}/n:{coordinate}", self.job_ref.as_str()))
    }

    fn validate(&self) -> Result<(), ValidationError> {
        let valid_settlement = match self.state {
            FiniteJobState::Running | FiniteJobState::Cancelling | FiniteJobState::Revoking => {
                !self.settled
            }
            FiniteJobState::Unknown => true,
            _ => self.settled,
        };
        if self.job_ref.is_node()
            || self.total == 0
            || self.finished > self.total
            || self.kind == FiniteJobKind::Process && self.total != 1
            || self.settled && self.finished != self.total
            || !valid_settlement
        {
            return Err(ValidationError("invalid finite Job status"));
        }
        Ok(())
    }
}

/// Visibility follows the original harness owner independently of Agent View.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    content = "binding",
    rename_all = "snake_case",
    deny_unknown_fields
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum HarnessSelection {
    Unavailable,
    Unbound,
    Bound(HarnessBinding),
}
impl HarnessSelection {
    fn validate_for(&self, agent_ref: &str) -> Result<(), ValidationError> {
        match self {
            Self::Bound(binding) => {
                super::candidates::validate_binding_at(Some(binding), agent_ref)
            }
            _ => Ok(()),
        }
    }
}

/// Live branch activity under the Session owner's queue and control authority.
/// The count covers outstanding Inputs on this branch. The current coordinate
/// is the running Turn, or the Session's next allocation when the branch is idle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentJobActivity {
    pub state: AgentJobState,
    pub queued: DecimalU64,
    pub current_turn: DecimalU64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum AgentJobState {
    Idle,
    Running,
    Blocked,
    Closing,
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum SettledTurnOutcome {
    Completed,
    Failed,
    Incomplete,
    Cancelled,
}

/// Queue intent, an observed run and its coarse outcome have separate custody.
/// Waiting carries no admitted run or execution rights.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum TurnJobActivity {
    Waiting,
    Running,
    Cancelling,
    Settled { outcome: SettledTurnOutcome },
}

impl TurnJobActivity {
    fn agrees_with(self, status: Option<super::TurnStatus>) -> bool {
        use super::TurnStatus as Status;
        use SettledTurnOutcome as Outcome;
        match self {
            Self::Waiting => status.is_none(),
            Self::Running | Self::Cancelling => status == Some(Status::Running),
            // An authorized inherited outcome has no locally admitted Turn.
            Self::Settled { outcome } => match status {
                None => true,
                Some(Status::Completed) => outcome == Outcome::Completed,
                Some(Status::Failed) => outcome == Outcome::Failed,
                Some(Status::Cancelled) => outcome == Outcome::Cancelled,
                Some(Status::Incomplete | Status::Interrupted) => outcome == Outcome::Incomplete,
                Some(Status::Running) => false,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum JobSnapshotValue {
    Finite {
        job: FiniteJobView,
    },
    Source {
        job: SourceJobView,
    },
    Agent {
        agent: AgentView,
        #[serde(deserialize_with = "Deserialize::deserialize")]
        #[cfg_attr(
            feature = "schema",
            schemars(with = "super::schema::RequiredNullable<AgentJobActivity>")
        )]
        activity: Option<AgentJobActivity>,
        selected_harness: HarnessSelection,
    },
    Turn {
        job: JobLookup,
        #[serde(deserialize_with = "Deserialize::deserialize")]
        #[cfg_attr(
            feature = "schema",
            schemars(with = "super::schema::RequiredNullable<TurnJobActivity>")
        )]
        activity: Option<TurnJobActivity>,
        admitted_harness: HarnessSelection,
    },
}
impl JobSnapshotValue {
    fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::Finite { job } => job.validate(),
            Self::Source { job } => job
                .observation
                .as_ref()
                .map(|v| super::positive(v.revision))
                .transpose()
                .map(|_| ()),
            Self::Agent {
                agent,
                activity,
                selected_harness,
            } => {
                agent.validate()?;
                if let Some(activity) = activity {
                    super::positive(activity.current_turn)?;
                }
                selected_harness.validate_for(agent.agent_ref.as_str())
            }
            Self::Turn {
                job,
                activity,
                admitted_harness,
            } => {
                job.validate()?;
                if activity
                    .is_some_and(|a| !a.agrees_with(job.observation.as_ref().map(|v| v.status)))
                {
                    return Err(ValidationError(
                        "Turn activity conflicts with its original observation",
                    ));
                }
                if job.observation.is_none()
                    && matches!(admitted_harness, HarnessSelection::Bound(_))
                {
                    return Err(ValidationError(
                        "missing Turn cannot carry an admitted harness",
                    ));
                }
                admitted_harness.validate_for(job.execution_ref.agent_ref())
            }
        }
    }
    fn matches_target(&self, target: &JobTarget) -> bool {
        match (self, target) {
            (Self::Finite { job }, JobTarget::Finite(reference)) => &job.job_ref == reference,
            (Self::Source { job }, JobTarget::Source(reference)) => &job.job_ref == reference,
            (Self::Agent { agent, .. }, JobTarget::Agent(reference)) => {
                &agent.agent_ref == reference
            }
            (Self::Turn { job, .. }, JobTarget::Turn(reference)) => &job.execution_ref == reference,
            _ => false,
        }
    }
}

/// Current-state comparison, never a claim that every intermediate event was read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum JobSnapshot {
    Snapshot {
        version: JobVersion,
        value: JobSnapshotValue,
    },
    Unchanged {
        version: JobVersion,
    },
    /// The owner can no longer compare this version in the current authorized
    /// scope. Start a fresh read without a version; do not infer missing effects.
    Stale,
}

impl<'de> Deserialize<'de> for JobSnapshot {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Serde's internally tagged unit variants accept extra fields. Decode
        // the empty variant as a closed object while preserving the public unit
        // variant and the same wire representation.
        #[derive(Deserialize)]
        #[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
        enum Wire {
            Snapshot {
                version: JobVersion,
                value: JobSnapshotValue,
            },
            Unchanged {
                version: JobVersion,
            },
            Stale {},
        }
        Ok(match Wire::deserialize(deserializer)? {
            Wire::Snapshot { version, value } => Self::Snapshot { version, value },
            Wire::Unchanged { version } => Self::Unchanged { version },
            Wire::Stale {} => Self::Stale,
        })
    }
}

impl JobSnapshot {
    pub fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::Snapshot { value, .. } => value.validate(),
            Self::Unchanged { .. } | Self::Stale => Ok(()),
        }
    }

    /// Check target and comparison correlation, not authority or value validity.
    /// Use alongside `validate` when accepting an external observation.
    pub fn validate_for(&self, request: &GetJobRequest) -> Result<(), ValidationError> {
        let target = &request.target;
        let after = request.after.as_ref();
        match self {
            Self::Snapshot { version, value } => {
                if !value.matches_target(target) {
                    return Err(ValidationError(
                        "job snapshot differs from requested target",
                    ));
                }
                if after == Some(version) {
                    return Err(ValidationError(
                        "changed job snapshot must have a new version",
                    ));
                }
            }
            Self::Unchanged { version } if after != Some(version) => {
                return Err(ValidationError(
                    "unchanged job must echo the requested version",
                ));
            }
            Self::Stale if after.is_none() => {
                return Err(ValidationError("initial job must return a snapshot"));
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
    fn finite_status_binds_the_exact_root_and_preserves_unknown_settlement() {
        let turn = "/d:local/i:alice/p:project/a:main/t:1";
        let root = FiniteRef::try_from(format!("{turn}/j:build")).unwrap();
        let request = GetJobRequest::from(root.clone());
        let mut job = FiniteJobView {
            job_ref: root,
            kind: crate::FiniteJobKind::Graph,
            state: crate::FiniteJobState::Unknown,
            settled: false,
            finished: 0,
            total: 2,
        };
        let snapshot = |job| JobSnapshot::Snapshot {
            version: JobVersion::new("version1").unwrap(),
            value: JobSnapshotValue::Finite { job },
        };
        assert!(snapshot(job.clone()).validate_for(&request).is_ok());
        assert!(snapshot(job.clone()).validate().is_ok());
        job.settled = true;
        assert!(snapshot(job.clone()).validate().is_err());
        job.finished = job.total;
        assert!(snapshot(job.clone()).validate().is_ok());
        job.job_ref = FiniteRef::try_from(format!("{turn}/j:other")).unwrap();
        assert!(snapshot(job).validate_for(&request).is_err());

        let node = FiniteRef::try_from(format!("{turn}/j:build/n:1")).unwrap();
        assert!(GetJobRequest::from(node.clone()).validate().is_err());
        let cancel = CancellableJobRef::from(node);
        assert!(Call::JobsCancel(CancelJobRequest {
            target: cancel.clone(),
            expected_revision: None,
        })
        .validate()
        .is_err());
        assert!(CancelReceipt {
            target: cancel,
            request_id: "cancel".into(),
            state: ControlState::Applied,
        }
        .validate()
        .is_err());
        assert!(serde_json::from_value::<GetJobRequest>(
            serde_json::json!({"ref":format!("{turn}/j:src_{}", "1".repeat(32))})
        )
        .is_ok_and(|r| matches!(r.target, JobTarget::Source(_))));
    }

    #[test]
    fn source_refs_and_cancellation_require_their_exact_issued_job() {
        let turn = "/d:local/i:alice/p:project/a:main/t:1";
        let a = SourceJobRef::new(format!("{turn}/j:src_{}", "1".repeat(32))).unwrap();
        let b = SourceJobRef::new(format!("{turn}/j:src_{}", "2".repeat(32))).unwrap();
        assert_eq!(a.parent_turn_ref(), turn);
        for bad in [
            format!("{turn}/j:shell"),
            format!("{turn}/j:src_short"),
            format!("{a}/n:1"),
        ] {
            assert!(SourceJobRef::new(bad).is_err());
        }
        let request = Request::new(
            RequestId::new("cancel").unwrap(),
            Call::JobsCancel(CancelJobRequest {
                target: a.clone().into(),
                expected_revision: Some(1.into()),
            }),
            Some(OperationKey::new("cancel-job").unwrap()),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&request).unwrap()["params"]["ref"],
            a.as_str()
        );
        let receipt = |r: SourceJobRef| {
            Response::success(
                request.id.clone(),
                ResultValue::JobsCancel(CancelReceipt {
                    target: r.into(),
                    request_id: "owner:cancel".into(),
                    state: ControlState::Applied,
                }),
            )
        };
        assert!(receipt(a.clone()).validate_for(&request).is_ok());
        assert!(receipt(b).validate_for(&request).is_err());
        let baseline = GetJobRequest::from(a.clone());
        let value = JobSnapshot::Snapshot {
            version: JobVersion::new("source-version").unwrap(),
            value: JobSnapshotValue::Source {
                job: SourceJobView {
                    job_ref: a,
                    observation: None,
                },
            },
        };
        assert!(value.validate_for(&baseline).is_ok());
    }

    #[test]
    fn compares_only_the_requested_snapshot_and_version() {
        let turn = TurnRef::new("/d:personal/i:alice/p:project/a:main/t:9007199254740993").unwrap();
        let initial = GetJobRequest {
            target: turn.clone().into(),
            after: None,
            wait_ms: 0,
        };
        let a = JobVersion::new("version.a").unwrap();
        let b = JobVersion::new("version.b").unwrap();
        let compared = GetJobRequest {
            after: Some(a.clone()),
            wait_ms: MAX_JOB_WAIT_MS,
            ..initial.clone()
        };
        let snapshot = |version| JobSnapshot::Snapshot {
            version,
            value: JobSnapshotValue::Turn {
                job: JobLookup {
                    execution_ref: turn.clone(),
                    observation: None,
                },
                activity: None,
                admitted_harness: HarnessSelection::Unbound,
            },
        };
        let check = |params: &GetJobRequest, value: JobSnapshot| {
            let request = Request::new(
                RequestId::new("job").unwrap(),
                Call::JobsGet(params.clone()),
                None,
            )
            .unwrap();
            let bytes = serde_json::to_vec(&Response::success(
                request.id.clone(),
                ResultValue::JobsGet(value),
            ))
            .unwrap();
            decode_response(&bytes)
                .unwrap()
                .validate_for(&request)
                .is_ok()
        };
        assert!(check(&initial, snapshot(a.clone())));
        assert!(!check(&initial, JobSnapshot::Stale));
        assert!(!check(
            &initial,
            JobSnapshot::Unchanged { version: a.clone() }
        ));
        assert!(check(
            &compared,
            JobSnapshot::Unchanged { version: a.clone() }
        ));
        assert!(check(&compared, JobSnapshot::Stale));
        assert!(check(&compared, snapshot(b.clone())));
        assert!(!check(&compared, snapshot(a)));
        assert!(!check(
            &compared,
            JobSnapshot::Unchanged { version: b.clone() }
        ));
        assert!(!check(
            &GetJobRequest {
                target: AgentRef::new(turn.agent_ref()).unwrap().into(),
                ..initial.clone()
            },
            snapshot(b)
        ));
        assert!(GetJobRequest {
            wait_ms: 1,
            ..initial.clone()
        }
        .validate()
        .is_err());
        assert!(GetJobRequest {
            wait_ms: MAX_JOB_WAIT_MS + 1,
            ..compared
        }
        .validate()
        .is_err());
        assert_eq!(
            serde_json::to_value(&initial).unwrap(),
            serde_json::json!({"ref":turn})
        );
        assert!(
            serde_json::from_str::<JobSnapshot>(r#"{"status":"stale","version":"forbidden"}"#)
                .is_err()
        );
        assert!(JobVersion::new("x".repeat(MAX_JOB_VERSION_BYTES + 1)).is_err());
        #[cfg(feature = "schema")]
        {
            let schema = Method::JobsGet.params_schema();
            assert_eq!(schema["properties"]["wait_ms"]["maximum"], MAX_JOB_WAIT_MS);
            assert_eq!(schema["required"], serde_json::json!(["ref"]));
        }
    }
}
