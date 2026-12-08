//! Bounded control and original-operation/Turn observation. No transport or authority owner.
mod candidates;
mod harness_spec;
pub use harness_spec::{ComponentRepin, DeriveHarnessRequest, HarnessChanges, HarnessSpec};
pub mod harness;
pub use candidates::{
    ActivateHarnessRequest, DiffHarnessRequest, DiffHarnessResult, GetHarnessRequest,
    HarnessActivationBoundary, HarnessActivationReceipt, HarnessBinding, HarnessPage,
    HarnessPrepareReceipt, HarnessRevision, HarnessSummary, ListHarnessesRequest,
    PreparationSummary, PrepareHarnessRequest, TurnHarnessLookup, MAX_HARNESS_LIST,
};
mod inputs;
mod job_snapshot;
mod sandboxes;
pub use sandboxes::{
    ListSandboxesRequest, SandboxLifecycle, SandboxPage, SandboxSummary, MAX_SANDBOX_LIST,
};
#[cfg(feature = "schema")]
pub(crate) mod schema;
mod values;
pub use harness::{
    normalize_component_bindings, normalize_installed_bindings, ComponentBinding, ComponentChange,
    ComponentRef, ComponentRole, HarnessDefinition, HarnessDiff, HarnessField, HarnessLimits,
    HarnessSetting, NormalizedHarness, HARNESS_DEFINITION_SCHEMA, MAX_COMPONENT_DEPENDENCIES,
    MAX_COMPONENT_ID_BYTES, MAX_COMPONENT_REVISION_BYTES, MAX_HARNESS_COMPONENTS,
    MAX_HARNESS_DEFINITION_BYTES, MAX_HARNESS_HOOKS, MAX_HARNESS_INSTRUCTIONS,
    MAX_HARNESS_INSTRUCTION_BYTES, MAX_HARNESS_SETTINGS, MAX_HARNESS_SETTING_BYTES,
    MAX_HARNESS_TOOLS,
};
pub use inputs::{
    AddInputsRequest, DeleteInputsRequest, EditInputRequest, InputAdd, InputEdit, InputIntent,
    InputMutationReceipt, InputMutationState, InputOperation, InputPlanView, InputSummary,
    InputText, ListInputsRequest, ReadInputRequest, SendInputsRequest, MAX_INPUT_ID_BYTES,
    MAX_INPUT_ITEMS, MAX_INPUT_READ_BYTES, MIN_INPUT_READ_BYTES,
};
pub use job_snapshot::{
    AgentJobActivity, AgentJobState, CancellableJobRef, FiniteJobView, GetJobRequest,
    HarnessSelection, JobSnapshot, JobSnapshotValue, JobTarget, SettledTurnOutcome, SourceJobKind,
    SourceJobState, SourceJobStatus, SourceJobView, TurnJobActivity, MAX_JOB_VERSION_BYTES,
    MAX_JOB_WAIT_MS,
};
pub use values::{
    AgentRef, DecimalU64, HarnessRevisionRef, InputId, JobVersion, OperationKey, PrincipalRef,
    ProjectRef, RequestId, SandboxRef, SourceJobRef, TurnRef, ValidationError,
};

use crate::events::{
    EventPublication, EventReadResult, PublishEventRequest, ReadEventsRequest,
    SubscribeEventsRequest, SubscriptionUpdate,
};
pub use crate::finite_job::{FiniteJobKind, FiniteJobState};
pub use crate::job_contracts::payload::{
    AckBoundary, AckNodeRequest, AckReceipt, AgentTurns, BinaryStreamPage, FiniteRef, JobListPage,
    ListChildrenRequest, ListTurnsRequest, ProcessInput, ProcessInputKind, ReadStreamRequest,
    SendJobRequest, SendReceipt, Stream, StreamPage, StreamReadPage, TurnChildren,
};
pub use crate::job_contracts::Encoding as StreamEncoding;
use crate::sources::{AlarmRequest, SourceCondition, SourceJobRegistration, WatchFileRequest};
use crate::OperationReceipt;
use serde::{ser::SerializeStruct, Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

pub const VERSION: u16 = 2;
pub const MAX_REQUEST_BYTES: usize = 192 * 1024;
pub const MAX_RESPONSE_BYTES: usize = 640 * 1024;
pub const MAX_TEXT_BYTES: usize = 65536;
/// Maximum UTF-8 bytes retained in one public Turn answer projection.
pub const MAX_ANSWER_BYTES: usize = 64 * 1024;
pub const MAX_OPERATION_KEY_BYTES: usize = 64;
pub const MAX_AGENT_LIST: usize = 256;
pub const MAX_AGENT_ACCESS: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Method {
    #[serde(rename = "alarm")]
    Alarm,
    #[serde(rename = "fs.watch")]
    FsWatch,
    #[serde(rename = "events.read")]
    EventsRead,
    #[serde(rename = "events.subscribe")]
    EventsSubscribe,
    #[serde(rename = "events.publish")]
    EventsPublish,
    #[serde(rename = "system.describe")]
    SystemDescribe,
    #[serde(rename = "sandboxes.list")]
    SandboxesList,
    #[serde(rename = "agents.get")]
    AgentsGet,
    #[serde(rename = "agents.list")]
    AgentsList,
    #[serde(rename = "agents.create")]
    AgentsCreate,
    #[serde(rename = "agents.edit")]
    AgentsEdit,
    #[serde(rename = "agents.admission")]
    AgentsAdmission,
    #[serde(rename = "agents.close")]
    AgentsClose,
    #[serde(rename = "agents.access.list")]
    AgentsAccessList,
    #[serde(rename = "agents.access.set")]
    AgentsAccessSet,
    #[serde(rename = "agents.send")]
    AgentsSend,
    #[serde(rename = "jobs.list")]
    JobsList,
    #[serde(rename = "jobs.get")]
    JobsGet,
    #[serde(rename = "jobs.read")]
    JobsRead,
    #[serde(rename = "jobs.ack")]
    JobsAck,
    #[serde(rename = "jobs.send")]
    JobsSend,
    #[serde(rename = "jobs.cancel")]
    JobsCancel,
    #[serde(rename = "operations.get")]
    OperationsGet,
    #[serde(rename = "inputs.list")]
    InputsList,
    #[serde(rename = "inputs.read")]
    InputsRead,
    #[serde(rename = "inputs.add")]
    InputsAdd,
    #[serde(rename = "inputs.edit")]
    InputsEdit,
    #[serde(rename = "inputs.delete")]
    InputsDelete,
    #[serde(rename = "inputs.send")]
    InputsSend,
    #[serde(rename = "harnesses.prepare")]
    HarnessesPrepare,
    #[serde(rename = "harnesses.list")]
    HarnessesList,
    #[serde(rename = "harnesses.get")]
    HarnessesGet,
    #[serde(rename = "harnesses.diff")]
    HarnessesDiff,
    #[serde(rename = "harnesses.activate")]
    HarnessesActivate,
}
impl Method {
    /// All locally understood methods; host capabilities select which are available.
    pub const ALL: [Self; 34] = [
        Self::Alarm,
        Self::FsWatch,
        Self::EventsRead,
        Self::EventsSubscribe,
        Self::EventsPublish,
        Self::SystemDescribe,
        Self::SandboxesList,
        Self::AgentsGet,
        Self::AgentsList,
        Self::AgentsCreate,
        Self::AgentsEdit,
        Self::AgentsAdmission,
        Self::AgentsClose,
        Self::AgentsAccessList,
        Self::AgentsAccessSet,
        Self::AgentsSend,
        Self::JobsList,
        Self::JobsGet,
        Self::JobsAck,
        Self::JobsSend,
        Self::JobsRead,
        Self::JobsCancel,
        Self::OperationsGet,
        Self::InputsList,
        Self::InputsRead,
        Self::InputsAdd,
        Self::InputsEdit,
        Self::InputsDelete,
        Self::InputsSend,
        Self::HarnessesPrepare,
        Self::HarnessesList,
        Self::HarnessesGet,
        Self::HarnessesDiff,
        Self::HarnessesActivate,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EventsRead => "events.read",
            Self::EventsSubscribe => "events.subscribe",
            Self::Alarm => "alarm",
            Self::FsWatch => "fs.watch",
            Self::EventsPublish => "events.publish",
            Self::SystemDescribe => "system.describe",
            Self::SandboxesList => "sandboxes.list",
            Self::AgentsGet => "agents.get",
            Self::AgentsList => "agents.list",
            Self::AgentsCreate => "agents.create",
            Self::AgentsEdit => "agents.edit",
            Self::AgentsAdmission => "agents.admission",
            Self::AgentsClose => "agents.close",
            Self::AgentsAccessList => "agents.access.list",
            Self::AgentsAccessSet => "agents.access.set",
            Self::AgentsSend => "agents.send",
            Self::JobsList => "jobs.list",
            Self::JobsGet => "jobs.get",
            Self::JobsAck => "jobs.ack",
            Self::JobsSend => "jobs.send",
            Self::JobsRead => "jobs.read",
            Self::JobsCancel => "jobs.cancel",
            Self::OperationsGet => "operations.get",
            Self::InputsList => "inputs.list",
            Self::InputsRead => "inputs.read",
            Self::InputsAdd => "inputs.add",
            Self::InputsEdit => "inputs.edit",
            Self::InputsDelete => "inputs.delete",
            Self::InputsSend => "inputs.send",
            Self::HarnessesPrepare => "harnesses.prepare",
            Self::HarnessesList => "harnesses.list",
            Self::HarnessesGet => "harnesses.get",
            Self::HarnessesDiff => "harnesses.diff",
            Self::HarnessesActivate => "harnesses.activate",
        }
    }
    pub const fn is_mutating(self) -> bool {
        matches!(
            self,
            Self::AgentsSend
                | Self::AgentsCreate
                | Self::JobsAck
                | Self::JobsSend
                | Self::JobsCancel
                | Self::EventsSubscribe
                | Self::EventsPublish
                | Self::Alarm
                | Self::FsWatch
                | Self::AgentsEdit
                | Self::AgentsAdmission
                | Self::AgentsClose
                | Self::AgentsAccessSet
                | Self::InputsAdd
                | Self::InputsEdit
                | Self::InputsDelete
                | Self::InputsSend
                | Self::HarnessesPrepare
                | Self::HarnessesActivate
        )
    }
    /// Only operations whose original owners retain keyed replay custody.
    pub const fn requires_operation_key(self) -> bool {
        matches!(
            self,
            Self::AgentsSend
                | Self::AgentsCreate
                | Self::JobsAck
                | Self::JobsSend
                | Self::JobsCancel
                | Self::EventsSubscribe
                | Self::EventsPublish
                | Self::Alarm
                | Self::FsWatch
                | Self::InputsAdd
                | Self::InputsEdit
                | Self::InputsDelete
                | Self::InputsSend
                | Self::HarnessesPrepare
                | Self::HarnessesActivate
        )
    }
}
impl fmt::Display for Method {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DescribeRequest {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GetAgentRequest {
    pub agent_ref: AgentRef,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ListAgentsRequest {
    pub project_ref: ProjectRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<AgentRef>,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = MAX_AGENT_LIST)))]
    pub limit: u16,
}

/// Canonical history ancestry. Serialization is a checked Agent or Turn string.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum AgentHistorySource {
    Agent(AgentRef),
    Turn(TurnRef),
}
impl AgentHistorySource {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Agent(reference) => reference.as_str(),
            Self::Turn(reference) => reference.as_str(),
        }
    }
    pub fn project_ref(&self) -> &str {
        match self {
            Self::Agent(reference) => reference.project_ref(),
            Self::Turn(reference) => {
                reference
                    .agent_ref()
                    .rsplit_once("/a:")
                    .expect("validated Turn ref")
                    .0
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentCreateAccessGrant {
    pub principal_ref: PrincipalRef,
    pub permissions: AgentPermissions,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    rename_all = "snake_case",
    tag = "mode",
    content = "grants",
    deny_unknown_fields
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum AgentCreateAccess {
    #[default]
    Private,
    Inherit,
    Custom(
        #[cfg_attr(feature = "schema", schemars(length(max = MAX_AGENT_ACCESS)))]
        Vec<AgentCreateAccessGrant>,
    ),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    rename_all = "snake_case",
    tag = "mode",
    content = "reference",
    deny_unknown_fields
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum AgentSandboxSelection {
    #[default]
    Auto,
    Existing(SandboxRef),
}

/// Caller-selected construction semantics. Execution binding, provider identity
/// and activation authority come only from the trusted host.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CreateAgentRequest {
    /// Exact initial candidate; omission keeps the host's configured creation default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness_revision: Option<HarnessRevisionRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<AgentHistorySource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_ref: Option<ProjectRef>,
    /// Nonblank title without control characters, at most 160 UTF-8 bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 160)))]
    pub title: Option<String>,
    /// Nonblank initial task without NUL, at most 65536 UTF-8 bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_TEXT_BYTES)))]
    pub task: Option<String>,
    #[serde(default)]
    pub access: AgentCreateAccess,
    #[serde(default)]
    pub sandbox: AgentSandboxSelection,
}
/// SDK name for the same canonical `harnesses.activate` parameters.
pub use ActivateHarnessRequest as ActivationRequest;
/// SDK name for the same canonical `agents.create` parameters.
pub use CreateAgentRequest as AgentSpec;

impl CreateAgentRequest {
    /// A fresh private child in the bound parent's Project, using the owner's defaults.
    pub fn is_private_taskless(&self) -> bool {
        self.is_private_child(false)
    }

    /// Whether the request fits private creation using the owner's default harness.
    pub fn is_private_child(&self, allow_task: bool) -> bool {
        self.is_private_child_with(allow_task, false)
    }

    /// Check the optional fields selected for private creation at the bound parent.
    pub fn is_private_child_with(&self, allow_task: bool, allow_harness: bool) -> bool {
        matches!(
            self,
            Self {
                title: _,
                task,
                from: None,
                project_ref: None,
                harness_revision,
                access: AgentCreateAccess::Private,
                sandbox: AgentSandboxSelection::Auto,
            } if (allow_task || task.is_none()) && (allow_harness || harness_revision.is_none())
        )
    }

    /// Name a private Agent; leave its Project, Sandbox and harness at owner defaults.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: Some(title.into()),
            ..Default::default()
        }
    }

    /// Select the exact initial revision. No preparation, grant or activation.
    #[must_use]
    pub fn harness(mut self, revision: HarnessRevisionRef) -> Self {
        self.harness_revision = Some(revision);
        self
    }

    /// Explicit or source-derived destination; None selects the bound origin's Project.
    pub fn destination_project(&self) -> Option<&str> {
        self.project_ref
            .as_ref()
            .map(ProjectRef::as_str)
            .or_else(|| self.from.as_ref().map(AgentHistorySource::project_ref))
    }
    pub fn validate(&self) -> Result<(), ValidationError> {
        if let Some(title) = &self.title {
            agent_title(title)?;
        }
        if self.task.as_ref().is_some_and(|task| {
            task.trim().is_empty() || task.len() > MAX_TEXT_BYTES || task.contains('\0')
        }) {
            return Err(ValidationError("invalid initial Agent task"));
        }
        match &self.access {
            AgentCreateAccess::Inherit
                if !matches!(self.from, Some(AgentHistorySource::Agent(_))) =>
            {
                return Err(ValidationError(
                    "inherited access requires an Agent history source",
                ));
            }
            AgentCreateAccess::Custom(grants) => {
                if grants.len() > MAX_AGENT_ACCESS {
                    return Err(ValidationError("initial Agent access exceeds its bound"));
                }
                for (index, grant) in grants.iter().enumerate() {
                    grant.permissions.validate()?;
                    if !grant.permissions.view
                        || grants[..index]
                            .iter()
                            .any(|other| other.principal_ref == grant.principal_ref)
                    {
                        return Err(ValidationError(
                            "initial Agent grants must be nonempty and unique",
                        ));
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// CAS-only state edit; no keyed replay receipt is implied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EditAgentRequest {
    pub agent_ref: AgentRef,
    pub expected_revision: DecimalU64,
    /// Nonblank title without control characters, at most 160 UTF-8 bytes.
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 160)))]
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SetAgentAdmissionRequest {
    pub agent_ref: AgentRef,
    pub expected_revision: DecimalU64,
    pub state: AgentAdmission,
}

/// Begin or continue close at an exact public Agent revision. This is a
/// state transition without an operation key or retained replay receipt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CloseAgentRequest {
    pub agent_ref: AgentRef,
    pub expected_revision: DecimalU64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ListAgentAccessRequest {
    pub agent_ref: AgentRef,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SetAgentAccessRequest {
    pub agent_ref: AgentRef,
    pub expected_revision: DecimalU64,
    pub principal_ref: PrincipalRef,
    /// Explicit null revokes the grant; omission is malformed.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "schema::RequiredNullable<AgentPermissions>")
    )]
    pub permissions: Option<AgentPermissions>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SendTextRequest {
    pub agent_ref: AgentRef,
    /// 1..65536 UTF-8 bytes; only tab and newline control characters are allowed.
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_TEXT_BYTES)))]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<DecimalU64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CancelJobRequest {
    #[serde(rename = "ref")]
    pub target: CancellableJobRef,
    /// For a finite Job this compares its native sequence at cancellation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<DecimalU64>,
}

/// Lookup uses the original key in the host-bound caller/origin namespace.
/// It does not accept a target or grant and never repeats the original mutation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GetOperationRequest {
    pub operation_key: OperationKey,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    Alarm(AlarmRequest),
    FsWatch(WatchFileRequest),
    EventsRead(ReadEventsRequest),
    EventsSubscribe(SubscribeEventsRequest),
    EventsPublish(PublishEventRequest),
    SystemDescribe(DescribeRequest),
    SandboxesList(ListSandboxesRequest),
    AgentsGet(GetAgentRequest),
    AgentsList(ListAgentsRequest),
    AgentsCreate(CreateAgentRequest),
    AgentsEdit(EditAgentRequest),
    AgentsAdmission(SetAgentAdmissionRequest),
    AgentsClose(CloseAgentRequest),
    AgentsAccessList(ListAgentAccessRequest),
    AgentsAccessSet(SetAgentAccessRequest),
    AgentsSend(SendTextRequest),
    JobsList(ListChildrenRequest),
    JobsListTurns(ListTurnsRequest),
    JobsGet(GetJobRequest),
    JobsSend(SendJobRequest),
    JobsRead(ReadStreamRequest),
    /// The same jobs.read method with explicit delivery to the authenticated output consumer.
    JobsReadDelivery(ReadStreamRequest),
    /// Exact raw bytes across either the inspection or credited delivery path.
    JobsReadBinary {
        request: ReadStreamRequest,
        for_ack: bool,
    },
    JobsAck(AckNodeRequest),
    JobsCancel(CancelJobRequest),
    OperationsGet(GetOperationRequest),
    InputsList(ListInputsRequest),
    InputsRead(ReadInputRequest),
    InputsAdd(AddInputsRequest),
    InputsEdit(EditInputRequest),
    InputsDelete(DeleteInputsRequest),
    InputsSend(SendInputsRequest),
    HarnessesPrepare(Box<PrepareHarnessRequest>),
    HarnessesPrepareDerived(Box<DeriveHarnessRequest>),
    HarnessesList(ListHarnessesRequest),
    HarnessesGet(GetHarnessRequest),
    HarnessesDiff(DiffHarnessRequest),
    HarnessesActivate(ActivateHarnessRequest),
}
#[derive(Deserialize)]
#[serde(untagged)]
enum ListParams {
    Children(ListChildrenRequest),
    Turns(ListTurnsRequest),
}

/// Keep the existing Rust page request and strict wire fields for both read profiles.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StreamReadParams<T> {
    #[serde(flatten)]
    page: T,
    #[serde(
        default,
        deserialize_with = "explicit_delivery",
        skip_serializing_if = "std::ops::Not::not"
    )]
    for_ack: bool,
    #[serde(
        default,
        deserialize_with = "crate::operation_receipt::present",
        skip_serializing_if = "Option::is_none"
    )]
    encoding: Option<StreamEncoding>,
}

fn explicit_delivery<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    if bool::deserialize(deserializer)? {
        Ok(true)
    } else {
        Err(serde::de::Error::custom(
            "omit for_ack for an inspection read",
        ))
    }
}

impl Call {
    /// Decode the original typed parameters without normalizing duplicate fields.
    /// This checks shape and checked values; use [`Request::new`] to validate
    /// cross-field semantics and the method's operation-key requirement.
    pub fn decode_params(
        method: Method,
        params: &serde_json::value::RawValue,
    ) -> Result<Self, serde_json::Error> {
        let params = params.get();
        Ok(match method {
            Method::EventsRead => Self::EventsRead(serde_json::from_str(params)?),
            Method::EventsSubscribe => Self::EventsSubscribe(serde_json::from_str(params)?),
            Method::Alarm => Self::Alarm(serde_json::from_str(params)?),
            Method::FsWatch => Self::FsWatch(serde_json::from_str(params)?),
            Method::EventsPublish => Self::EventsPublish(serde_json::from_str(params)?),
            Method::SystemDescribe => Self::SystemDescribe(serde_json::from_str(params)?),
            Method::SandboxesList => Self::SandboxesList(serde_json::from_str(params)?),
            Method::AgentsGet => Self::AgentsGet(serde_json::from_str(params)?),
            Method::AgentsList => Self::AgentsList(serde_json::from_str(params)?),
            Method::AgentsCreate => Self::AgentsCreate(serde_json::from_str(params)?),
            Method::AgentsEdit => Self::AgentsEdit(serde_json::from_str(params)?),
            Method::AgentsAdmission => Self::AgentsAdmission(serde_json::from_str(params)?),
            Method::AgentsClose => Self::AgentsClose(serde_json::from_str(params)?),
            Method::AgentsAccessList => Self::AgentsAccessList(serde_json::from_str(params)?),
            Method::AgentsAccessSet => Self::AgentsAccessSet(serde_json::from_str(params)?),
            Method::AgentsSend => Self::AgentsSend(serde_json::from_str(params)?),
            Method::JobsList => match serde_json::from_str(params)? {
                ListParams::Children(request) => Self::JobsList(request),
                ListParams::Turns(request) => Self::JobsListTurns(request),
            },
            Method::JobsGet => Self::JobsGet(serde_json::from_str(params)?),
            Method::JobsSend => Self::JobsSend(serde_json::from_str(params)?),
            Method::JobsRead => {
                let read: StreamReadParams<ReadStreamRequest> = serde_json::from_str(params)?;
                match read.encoding {
                    Some(StreamEncoding::Base64) => Self::JobsReadBinary {
                        request: read.page,
                        for_ack: read.for_ack,
                    },
                    Some(StreamEncoding::Text) => {
                        return Err(serde::de::Error::custom(
                            "omit encoding for a UTF-8 stream page",
                        ))
                    }
                    None if read.for_ack => Self::JobsReadDelivery(read.page),
                    None => Self::JobsRead(read.page),
                }
            }
            Method::JobsAck => Self::JobsAck(serde_json::from_str(params)?),
            Method::JobsCancel => Self::JobsCancel(serde_json::from_str(params)?),
            Method::OperationsGet => Self::OperationsGet(serde_json::from_str(params)?),
            Method::InputsList => Self::InputsList(serde_json::from_str(params)?),
            Method::InputsRead => Self::InputsRead(serde_json::from_str(params)?),
            Method::InputsAdd => Self::InputsAdd(serde_json::from_str(params)?),
            Method::InputsEdit => Self::InputsEdit(serde_json::from_str(params)?),
            Method::InputsDelete => Self::InputsDelete(serde_json::from_str(params)?),
            Method::InputsSend => Self::InputsSend(serde_json::from_str(params)?),
            Method::HarnessesPrepare => serde_json::from_str::<HarnessSpec>(params)?.into(),
            Method::HarnessesList => Self::HarnessesList(serde_json::from_str(params)?),
            Method::HarnessesGet => Self::HarnessesGet(serde_json::from_str(params)?),
            Method::HarnessesDiff => Self::HarnessesDiff(serde_json::from_str(params)?),
            Method::HarnessesActivate => Self::HarnessesActivate(serde_json::from_str(params)?),
        })
    }

    /// Delivery reads enroll a consumer and record credit under the jobs.read method.
    pub fn is_mutating(&self) -> bool {
        self.stream_read().is_some_and(|(_, _, for_ack)| for_ack) || self.method().is_mutating()
    }

    /// Page range, representation and credited-delivery selection for jobs.read.
    pub fn stream_read(&self) -> Option<(&ReadStreamRequest, StreamEncoding, bool)> {
        match self {
            Self::JobsRead(request) => Some((request, StreamEncoding::Text, false)),
            Self::JobsReadDelivery(request) => Some((request, StreamEncoding::Text, true)),
            Self::JobsReadBinary { request, for_ack } => {
                Some((request, StreamEncoding::Base64, *for_ack))
            }
            _ => None,
        }
    }

    pub fn method(&self) -> Method {
        match self {
            Self::SystemDescribe(_) => Method::SystemDescribe,
            Self::AgentsGet(_) => Method::AgentsGet,
            Self::AgentsList(_) => Method::AgentsList,
            Self::AgentsCreate(_) => Method::AgentsCreate,
            Self::AgentsEdit(_) => Method::AgentsEdit,
            Self::AgentsAdmission(_) => Method::AgentsAdmission,
            Self::AgentsClose(_) => Method::AgentsClose,
            Self::AgentsAccessList(_) => Method::AgentsAccessList,
            Self::AgentsAccessSet(_) => Method::AgentsAccessSet,
            Self::AgentsSend(_) => Method::AgentsSend,
            Self::JobsList(_) | Self::JobsListTurns(_) => Method::JobsList,
            Self::JobsGet(_) => Method::JobsGet,
            Self::JobsSend(_) => Method::JobsSend,
            Self::JobsRead(_) | Self::JobsReadDelivery(_) | Self::JobsReadBinary { .. } => {
                Method::JobsRead
            }
            Self::JobsAck(_) => Method::JobsAck,
            Self::JobsCancel(_) => Method::JobsCancel,
            Self::OperationsGet(_) => Method::OperationsGet,
            Self::InputsList(_) => Method::InputsList,
            Self::InputsRead(_) => Method::InputsRead,
            Self::InputsAdd(_) => Method::InputsAdd,
            Self::InputsEdit(_) => Method::InputsEdit,
            Self::InputsDelete(_) => Method::InputsDelete,
            Self::InputsSend(_) => Method::InputsSend,
            Self::EventsRead(_) => Method::EventsRead,
            Self::EventsSubscribe(_) => Method::EventsSubscribe,
            Self::Alarm(_) => Method::Alarm,
            Self::FsWatch(_) => Method::FsWatch,
            Self::EventsPublish(_) => Method::EventsPublish,
            Self::HarnessesPrepare(_) | Self::HarnessesPrepareDerived(_) => {
                Method::HarnessesPrepare
            }
            Self::HarnessesList(_) => Method::HarnessesList,
            Self::HarnessesGet(_) => Method::HarnessesGet,
            Self::HarnessesDiff(_) => Method::HarnessesDiff,
            Self::HarnessesActivate(_) => Method::HarnessesActivate,
            Self::SandboxesList(_) => Method::SandboxesList,
        }
    }
    pub fn validate(&self) -> Result<(), ValidationError> {
        if let Some((request, encoding, for_ack)) = self.stream_read() {
            if for_ack && !request.target.is_node() {
                return Err(ValidationError("output delivery requires an exact Node"));
            }
            return request.params_with_encoding(encoding).map(|_| ());
        }
        match self {
            Self::SandboxesList(request) => request.validate(),
            Self::AgentsCreate(request) => request.validate(),
            Self::HarnessesPrepare(request) => request.validate(),
            Self::HarnessesPrepareDerived(request) => request.changes.validate(),
            Self::EventsRead(request) => request.validate(),
            Self::Alarm(request) => request.validate(),
            Self::FsWatch(request) => request.watch.validate(),
            Self::EventsPublish(request) => request.validate(),
            Self::HarnessesList(request) => request.validate(),
            Self::HarnessesActivate(request) => request.validate(),
            Self::AgentsList(request) => {
                if request.limit == 0
                    || request.limit as usize > MAX_AGENT_LIST
                    || request
                        .after
                        .as_ref()
                        .is_some_and(|after| after.project_ref() != request.project_ref.as_str())
                {
                    return Err(ValidationError(
                        "invalid Agent page limit or Project cursor",
                    ));
                }
                Ok(())
            }
            Self::AgentsEdit(request) => {
                positive(request.expected_revision)?;
                agent_title(&request.title)
            }
            Self::AgentsAdmission(request) => positive(request.expected_revision),
            Self::AgentsClose(request) => positive(request.expected_revision),
            Self::AgentsAccessSet(request) => {
                positive(request.expected_revision)?;
                if request.agent_ref.domain_ref() != request.principal_ref.domain_ref() {
                    return Err(ValidationError(
                        "Agent access principal belongs to another Domain",
                    ));
                }
                request
                    .permissions
                    .as_ref()
                    .map(AgentPermissions::validate)
                    .transpose()
                    .map(|_| ())
            }
            Self::AgentsSend(request) => {
                values::input_text(&request.text)?;
                positive_optional(request.expected_revision)
            }
            Self::JobsCancel(request) => {
                request.target.validate()?;
                positive_optional(request.expected_revision)
            }
            Self::JobsList(request) => request.params().map(|_| ()),
            Self::JobsListTurns(request) => request.params().map(|_| ()),
            Self::JobsGet(request) => request.validate(),
            Self::JobsSend(request @ SendJobRequest::Process { .. }) => {
                request.params().map(|_| ())
            }
            Self::JobsSend(SendJobRequest::Queue { .. }) => {
                Err(ValidationError("portable jobs.send requires Process input"))
            }
            Self::JobsAck(request) => request.params().map(|_| ()),
            Self::InputsRead(request) => request.validate(),
            Self::InputsAdd(request) => request.validate(),
            Self::InputsEdit(request) => request.validate(),
            Self::InputsDelete(request) => request.validate(),
            Self::InputsSend(request) => request.validate(),
            _ => Ok(()),
        }
    }
}

/// Version is fixed by this type. Caller identity/origin and deadlines are never
/// accepted as request fields. Mutation keys are independent of transport IDs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub id: RequestId,
    pub operation_key: Option<OperationKey>,
    pub call: Call,
}
impl Request {
    pub fn new(
        id: RequestId,
        call: Call,
        operation_key: Option<OperationKey>,
    ) -> Result<Self, ValidationError> {
        let request = Self {
            id,
            operation_key,
            call,
        };
        request.validate()?;
        Ok(request)
    }
    pub fn method(&self) -> Method {
        self.call.method()
    }
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.method().requires_operation_key() != self.operation_key.is_some() {
            return Err(ValidationError(
                "keyed mutations require an operation key; reads and CAS-only writes forbid one",
            ));
        }
        self.call.validate()
    }
}
impl Serialize for Request {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        let mut output = serializer
            .serialize_struct("Request", if self.operation_key.is_some() { 5 } else { 4 })?;
        output.serialize_field("v", &VERSION)?;
        output.serialize_field("id", &self.id)?;
        if let Some(key) = &self.operation_key {
            output.serialize_field("operation_key", key)?;
        }
        output.serialize_field("method", &self.method())?;
        match &self.call {
            Call::EventsRead(params) => output.serialize_field("params", params)?,
            Call::EventsSubscribe(params) => output.serialize_field("params", params)?,
            Call::Alarm(params) => output.serialize_field("params", params)?,
            Call::FsWatch(params) => output.serialize_field("params", params)?,
            Call::EventsPublish(params) => output.serialize_field("params", params)?,
            Call::SystemDescribe(params) => output.serialize_field("params", params)?,
            Call::SandboxesList(params) => output.serialize_field("params", params)?,
            Call::AgentsGet(params) => output.serialize_field("params", params)?,
            Call::AgentsList(params) => output.serialize_field("params", params)?,
            Call::AgentsCreate(params) => output.serialize_field("params", params)?,
            Call::AgentsEdit(params) => output.serialize_field("params", params)?,
            Call::AgentsAdmission(params) => output.serialize_field("params", params)?,
            Call::AgentsClose(params) => output.serialize_field("params", params)?,
            Call::AgentsAccessList(params) => output.serialize_field("params", params)?,
            Call::AgentsAccessSet(params) => output.serialize_field("params", params)?,
            Call::AgentsSend(params) => output.serialize_field("params", params)?,
            Call::JobsList(params) => output.serialize_field("params", params)?,
            Call::JobsListTurns(params) => output.serialize_field("params", params)?,
            Call::JobsGet(params) => output.serialize_field("params", params)?,
            Call::JobsSend(params) => output.serialize_field("params", params)?,
            Call::JobsRead(params) => output.serialize_field("params", params)?,
            Call::JobsReadDelivery(page) => output.serialize_field(
                "params",
                &StreamReadParams {
                    page,
                    for_ack: true,
                    encoding: None,
                },
            )?,
            Call::JobsReadBinary { request, for_ack } => output.serialize_field(
                "params",
                &StreamReadParams {
                    page: request,
                    for_ack: *for_ack,
                    encoding: Some(StreamEncoding::Base64),
                },
            )?,
            Call::JobsAck(params) => output.serialize_field("params", params)?,
            Call::JobsCancel(params) => output.serialize_field("params", params)?,
            Call::OperationsGet(params) => output.serialize_field("params", params)?,
            Call::InputsList(params) => output.serialize_field("params", params)?,
            Call::InputsRead(params) => output.serialize_field("params", params)?,
            Call::InputsAdd(params) => output.serialize_field("params", params)?,
            Call::InputsEdit(params) => output.serialize_field("params", params)?,
            Call::InputsDelete(params) => output.serialize_field("params", params)?,
            Call::InputsSend(params) => output.serialize_field("params", params)?,
            Call::HarnessesPrepare(params) => output.serialize_field("params", params)?,
            Call::HarnessesPrepareDerived(params) => output.serialize_field("params", params)?,
            Call::HarnessesList(params) => output.serialize_field("params", params)?,
            Call::HarnessesGet(params) => output.serialize_field("params", params)?,
            Call::HarnessesDiff(params) => output.serialize_field("params", params)?,
            Call::HarnessesActivate(params) => output.serialize_field("params", params)?,
        }
        output.end()
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRequest<M, P = Box<serde_json::value::RawValue>> {
    v: u16,
    id: RequestId,
    #[serde(default)]
    operation_key: Option<OperationKey>,
    method: M,
    // Do not normalize duplicate parameter fields through an intermediate Value.
    params: P,
}
impl<M, P: std::ops::Deref<Target = serde_json::value::RawValue>> RawRequest<M, P> {
    fn into_request(self, method: Method) -> Result<Request, ValidationError> {
        if self.v != VERSION {
            return Err(ValidationError("unsupported control version"));
        }
        let call = Call::decode_params(method, &self.params)
            .map_err(|_| ValidationError("invalid closed control params"))?;
        Request::new(self.id, call, self.operation_key)
    }
}
impl<'de> Deserialize<'de> for Request {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RawRequest::<Method>::deserialize(deserializer)?;
        let method = raw.method;
        raw.into_request(method).map_err(serde::de::Error::custom)
    }
}

/// A valid incoming v2 envelope does not imply that this build implements the
/// requested operation. Unknown methods retain *only* their transport ID: there
/// is no executable call or receipt. The ordinary typed client remains closed.
#[derive(Debug)]
pub enum IncomingError {
    Invalid(ValidationError),
    Unsupported(RequestId),
}
impl From<ValidationError> for IncomingError {
    fn from(err: ValidationError) -> Self {
        Self::Invalid(err)
    }
}

fn valid_method_name(s: &str) -> bool {
    s.len() <= 128
        && s.split('.').all(|part| {
            part.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
}

/// Classify a bounded server-side frame before selecting a dispatcher. Never
/// downgrade an unimplemented v2 operation into an unrelated legacy method.
pub fn decode_incoming(bytes: &[u8]) -> Result<Request, IncomingError> {
    if bytes.is_empty() || bytes.len() > MAX_REQUEST_BYTES {
        return Err(ValidationError("control request frame outside bounds").into());
    }
    let raw: RawRequest<String, &serde_json::value::RawValue> = serde_json::from_slice(bytes)
        .map_err(|_| ValidationError("invalid closed control request"))?;
    if let Some(method) = Method::ALL.into_iter().find(|m| m.as_str() == raw.method) {
        return raw.into_request(method).map_err(Into::into);
    }
    if raw.v != VERSION || !valid_method_name(&raw.method) || !raw.params.get().starts_with('{') {
        return Err(ValidationError("invalid control version, method or parameters").into());
    }
    Err(IncomingError::Unsupported(raw.id))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Limits {
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = MAX_REQUEST_BYTES)))]
    pub request_bytes: u32,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = MAX_RESPONSE_BYTES)))]
    pub response_bytes: u32,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = MAX_TEXT_BYTES)))]
    pub text_bytes: u32,
    #[cfg_attr(feature = "schema", schemars(range(min = 1, max = MAX_OPERATION_KEY_BYTES)))]
    pub operation_key_bytes: u32,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            request_bytes: MAX_REQUEST_BYTES as u32,
            response_bytes: MAX_RESPONSE_BYTES as u32,
            text_bytes: MAX_TEXT_BYTES as u32,
            operation_key_bytes: MAX_OPERATION_KEY_BYTES as u32,
        }
    }
}
impl Limits {
    pub fn validate(&self) -> Result<(), ValidationError> {
        for (value, ceiling) in [
            (self.request_bytes, MAX_REQUEST_BYTES),
            (self.response_bytes, MAX_RESPONSE_BYTES),
            (self.text_bytes, MAX_TEXT_BYTES),
            (self.operation_key_bytes, MAX_OPERATION_KEY_BYTES),
        ] {
            if value == 0 || value as usize > ceiling {
                return Err(ValidationError("advertised control limit is invalid"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Capabilities {
    /// Additive discovery metadata; unknown methods confer no client behavior.
    #[cfg_attr(feature = "schema", schemars(
        length(min = 1, max = 64),
        inner(length(max = 128), regex(pattern = r"^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$")),
        extend("uniqueItems" = true, "contains" = {"const": Method::SystemDescribe})
    ))]
    pub methods: Vec<String>,
}
impl Capabilities {
    /// Only the operations implemented by this control contract.
    pub fn baseline() -> Self {
        Self {
            methods: [
                Method::SystemDescribe,
                Method::AgentsGet,
                Method::AgentsList,
                Method::AgentsEdit,
                Method::AgentsAdmission,
                Method::AgentsAccessList,
                Method::AgentsAccessSet,
                Method::AgentsSend,
                Method::JobsGet,
                Method::JobsCancel,
                Method::OperationsGet,
                Method::InputsList,
                Method::InputsRead,
                Method::InputsAdd,
                Method::InputsEdit,
                Method::InputsDelete,
                Method::InputsSend,
                Method::HarnessesPrepare,
                Method::HarnessesList,
                Method::HarnessesGet,
                Method::HarnessesDiff,
            ]
            .into_iter()
            .map(|method| method.as_str().to_owned())
            .collect(),
        }
    }
    pub fn supports(&self, method: Method) -> bool {
        self.methods.iter().any(|name| name == method.as_str())
    }
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.methods.is_empty()
            || self.methods.len() > 64
            || self.methods.iter().any(|name| !valid_method_name(name))
            || self
                .methods
                .iter()
                .enumerate()
                .any(|(index, value)| self.methods[..index].contains(value))
            || !self.supports(Method::SystemDescribe)
        {
            return Err(ValidationError("invalid or duplicate control capabilities"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SystemDescription {
    #[cfg_attr(feature = "schema", schemars(extend("const" = VERSION)))]
    pub api_version: u16,
    pub origin_agent_ref: AgentRef,
    pub capabilities: Capabilities,
    pub limits: Limits,
}
impl SystemDescription {
    pub fn baseline(origin_agent_ref: AgentRef) -> Self {
        Self {
            api_version: VERSION,
            origin_agent_ref,
            capabilities: Capabilities::baseline(),
            limits: Limits::default(),
        }
    }
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.api_version != VERSION {
            return Err(ValidationError("unsupported control API version"));
        }
        self.capabilities.validate()?;
        self.limits.validate()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum AgentLifecycle {
    Open,
    Closing,
    Closed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum AgentAdmission {
    Open,
    Held,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentPermissions {
    pub view: bool,
    pub contribute: bool,
    pub submit: bool,
    pub control: bool,
    pub derive: bool,
    pub share: bool,
    pub manage: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentView {
    pub agent_ref: AgentRef,
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 160)))]
    pub title: String,
    #[cfg_attr(feature = "schema", schemars(regex(pattern = schema::POSITIVE_DECIMAL)))]
    pub revision: DecimalU64,
    pub lifecycle: AgentLifecycle,
    pub admission: AgentAdmission,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "schema::optional_turn_schema")
    )]
    pub active_turn: Option<DecimalU64>,
    pub permissions: AgentPermissions,
}
impl AgentView {
    /// The journaled running Turn of this exact Agent, if one is visible.
    pub fn active_turn_ref(&self) -> Result<Option<TurnRef>, ValidationError> {
        self.active_turn
            .map(|id| self.agent_ref.turn_ref(id))
            .transpose()
    }

    pub fn validate(&self) -> Result<(), ValidationError> {
        agent_title(&self.title)?;
        positive(self.revision)?;
        positive_optional(self.active_turn)?;
        self.permissions.validate()
    }
}

fn agent_title(title: &str) -> Result<(), ValidationError> {
    if title.trim().is_empty() || title.len() > 160 || title.chars().any(char::is_control) {
        return Err(ValidationError("invalid Agent title"));
    }
    Ok(())
}

impl AgentPermissions {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if !self.view
            && (self.contribute
                || self.submit
                || self.control
                || self.derive
                || self.share
                || self.manage)
        {
            return Err(ValidationError("Agent permissions require View"));
        }
        Ok(())
    }
}

/// A bounded page in original creation order. A full page may continue to an
/// empty page; this is a continuation position, not a promise of more results.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentPage {
    pub project_ref: ProjectRef,
    #[cfg_attr(feature = "schema", schemars(length(max = MAX_AGENT_LIST)))]
    pub agents: Vec<AgentView>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "schema::RequiredNullable<AgentRef>")
    )]
    pub next_after: Option<AgentRef>,
}
impl AgentPage {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.agents.len() > MAX_AGENT_LIST {
            return Err(ValidationError("Agent page exceeds its bound"));
        }
        for (index, agent) in self.agents.iter().enumerate() {
            agent.validate()?;
            if agent.agent_ref.project_ref() != self.project_ref.as_str()
                || self.agents[..index]
                    .iter()
                    .any(|other| other.agent_ref == agent.agent_ref)
            {
                return Err(ValidationError(
                    "invalid Agent page scope or duplicate target",
                ));
            }
        }
        if self
            .next_after
            .as_ref()
            .is_some_and(|cursor| self.agents.last().map(|agent| &agent.agent_ref) != Some(cursor))
        {
            return Err(ValidationError(
                "Agent page continuation differs from its final item",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum PrincipalKind {
    User,
    Group,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentAccessEntry {
    pub principal_ref: PrincipalRef,
    pub kind: PrincipalKind,
    pub permissions: AgentPermissions,
    #[cfg_attr(feature = "schema", schemars(regex(pattern = schema::POSITIVE_DECIMAL)))]
    pub grant_revision: DecimalU64,
}

/// Current authorized ACL projection; internal authority generations stay private.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct AgentAccessView {
    pub agent_ref: AgentRef,
    pub owner_ref: PrincipalRef,
    #[cfg_attr(feature = "schema", schemars(length(max = MAX_AGENT_ACCESS)))]
    pub entries: Vec<AgentAccessEntry>,
    #[cfg_attr(feature = "schema", schemars(regex(pattern = schema::POSITIVE_DECIMAL)))]
    pub revision: DecimalU64,
    #[cfg_attr(feature = "schema", schemars(regex(pattern = schema::POSITIVE_DECIMAL)))]
    pub acl_revision: DecimalU64,
    pub permissions: AgentPermissions,
}
impl AgentAccessView {
    pub fn validate(&self) -> Result<(), ValidationError> {
        positive(self.revision)?;
        positive(self.acl_revision)?;
        self.permissions.validate()?;
        if self.entries.len() > MAX_AGENT_ACCESS
            || self.owner_ref.domain_ref() != self.agent_ref.domain_ref()
        {
            return Err(ValidationError("invalid Agent ACL bound or owner scope"));
        }
        for (index, entry) in self.entries.iter().enumerate() {
            entry.permissions.validate()?;
            positive(entry.grant_revision)?;
            if entry.principal_ref.domain_ref() != self.agent_ref.domain_ref()
                || self.entries[..index]
                    .iter()
                    .any(|other| other.principal_ref == entry.principal_ref)
            {
                return Err(ValidationError(
                    "invalid Agent ACL scope or duplicate principal",
                ));
            }
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum QueueState {
    Pending,
    Claimed,
    Accepted,
    Settled,
    Deleted,
    Inspected,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InputSubmission {
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "schema::receipt_id_schema")
    )]
    pub request_id: String,
    pub state: QueueState,
    #[cfg_attr(feature = "schema", schemars(regex(pattern = schema::POSITIVE_DECIMAL)))]
    pub revision: DecimalU64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "schema::optional_turn_schema")
    )]
    pub turn_id: Option<DecimalU64>,
}
impl InputSubmission {
    /// Resolve the original Turn after Queue settlement. A claimed or accepted
    /// Input can carry a prospective Turn number before an execution is proven.
    pub fn settled_turn(&self, agent: &AgentRef) -> Result<Option<TurnRef>, ValidationError> {
        if self.state != QueueState::Settled {
            return Ok(None);
        }
        let id = self
            .turn_id
            .ok_or(ValidationError("settled queue lacks original Turn"))?;
        agent.turn_ref(id).map(Some)
    }

    pub fn validate(&self) -> Result<(), ValidationError> {
        values::identifier(&self.request_id, 128)?;
        positive(self.revision)?;
        positive_optional(self.turn_id)?;
        if (self.state == QueueState::Pending && self.turn_id.is_some())
            || (matches!(
                self.state,
                QueueState::Claimed | QueueState::Accepted | QueueState::Settled
            ) && self.turn_id.is_none())
        {
            return Err(ValidationError(
                "queue state and original Turn allocation disagree",
            ));
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum ControlState {
    Prepared,
    Applied,
    Rejected,
    Unknown,
    Inspected,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CancelReceipt {
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "schema::receipt_id_schema")
    )]
    pub request_id: String,
    #[serde(rename = "ref")]
    pub target: CancellableJobRef,
    pub state: ControlState,
}
impl CancelReceipt {
    pub fn validate(&self) -> Result<(), ValidationError> {
        self.target.validate()?;
        values::identifier(&self.request_id, 128)
    }
}

/// The original execution owner's status, independent of history attachment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum TurnStatus {
    Running,
    Completed,
    Failed,
    Cancelled,
    Incomplete,
    Interrupted,
}

/// Whether the retained result entered its intended history. A conflict or a
/// pending attachment does not erase a paid result or request another execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum TurnAttachment {
    Pending,
    Attached,
    Conflict,
    Unattached,
}

/// Public result only; private provider reasoning and context are never exposed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TurnResult {
    #[cfg_attr(feature = "schema", schemars(length(max = MAX_ANSWER_BYTES)))]
    pub answer: String,
    pub answer_truncated: bool,
    /// The retained final Turn's tool-effect reconciliation flag. It does not
    /// track later reconciliation work or promise that external effects settled.
    pub needs_reconciliation: bool,
}
impl TurnResult {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.answer.len() > MAX_ANSWER_BYTES {
            return Err(ValidationError(
                "public Turn answer exceeds 65536 UTF-8 bytes",
            ));
        }
        Ok(())
    }
}

/// Snapshot from the original Turn owner. Execution, history attachment, and
/// unresolved effects remain separate facts. No field is inferred from Queue or
/// Control acknowledgements or the absence of a current runtime route.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TurnObservation {
    pub status: TurnStatus,
    pub attachment: TurnAttachment,
    /// True only for an original provider attempt's recorded unknown dispatch.
    /// False includes known in-flight attempts; it does not establish settlement.
    pub provider_dispatch_unknown: bool,
    // None means no retained final result, not a known empty result.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "schema::RequiredNullable<TurnResult>")
    )]
    pub result: Option<TurnResult>,
}
impl TurnObservation {
    pub fn validate(&self) -> Result<(), ValidationError> {
        self.result
            .as_ref()
            .map(TurnResult::validate)
            .transpose()
            .map(|_| ())
    }
}

/// One currently authorized observation of an exact Turn. An explicit null
/// observation means the Turn was absent at this read instant; it never means a
/// previous request had no effects or that the caller should replay it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct JobLookup {
    pub execution_ref: TurnRef,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "schema::RequiredNullable<TurnObservation>")
    )]
    pub observation: Option<TurnObservation>,
}
impl JobLookup {
    pub fn validate(&self) -> Result<(), ValidationError> {
        self.observation
            .as_ref()
            .map(TurnObservation::validate)
            .transpose()
            .map(|_| ())
    }
}

/// Original construction custody. Applied establishes durable publication,
/// independently of whether subsequent live activation succeeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum AgentCreateState {
    Prepared,
    Applied,
    Rejected,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CreateAgentReceipt {
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "schema::receipt_id_schema")
    )]
    pub request_id: String,
    pub state: AgentCreateState,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "schema::RequiredNullable<AgentRef>")
    )]
    pub agent_ref: Option<AgentRef>,
    /// Current receipt while the published, visible Input retains its original payload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_input: Option<InputSubmission>,
}
impl CreateAgentReceipt {
    /// Resolve the published child's original initial Turn once its Input has settled.
    pub fn settled_initial_turn(&self) -> Result<Option<TurnRef>, ValidationError> {
        self.validate()?;
        match (&self.agent_ref, &self.initial_input) {
            (Some(child), Some(input)) => input.settled_turn(child),
            _ => Ok(None),
        }
    }

    pub fn validate(&self) -> Result<(), ValidationError> {
        values::identifier(&self.request_id, 128)?;
        if (self.state == AgentCreateState::Applied) != self.agent_ref.is_some() {
            return Err(ValidationError(
                "creation target must identify only an applied publication",
            ));
        }
        if let Some(input) = &self.initial_input {
            if self.agent_ref.is_none() {
                return Err(ValidationError("initial Input requires a published Agent"));
            }
            input.validate()?;
        }
        Ok(())
    }
}

/// Read projection of an original direct-submission receipt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SendOperation {
    pub agent_ref: AgentRef,
    pub receipt: InputSubmission,
}

/// Original custody only. Construction, Queue and Control retain their factual states;
/// observing a receipt neither wakes work nor delivers a control.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", content = "value", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum OperationView {
    #[serde(rename = "alarm")]
    Alarm(SourceJobRegistration),
    #[serde(rename = "fs.watch")]
    FsWatch(SourceJobRegistration),
    #[serde(rename = "events.subscribe")]
    EventsSubscribe(SubscriptionUpdate),
    #[serde(rename = "events.publish")]
    EventsPublish(EventPublication),
    #[serde(rename = "agents.create")]
    AgentsCreate(CreateAgentReceipt),
    #[serde(rename = "agents.send")]
    AgentsSend(SendOperation),
    #[serde(rename = "jobs.send")]
    JobsSend(
        #[cfg_attr(
            feature = "schema",
            schemars(schema_with = "schema::retained_process_receipt")
        )]
        Box<OperationReceipt<SendReceipt>>,
    ),
    #[serde(rename = "jobs.ack")]
    JobsAck(
        #[cfg_attr(
            feature = "schema",
            schemars(schema_with = "schema::retained_ack_receipt")
        )]
        Box<OperationReceipt<AckReceipt>>,
    ),
    #[serde(rename = "jobs.cancel")]
    JobsCancel(CancelReceipt),
    #[serde(rename = "inputs.add")]
    InputsAdd(InputMutationReceipt),
    #[serde(rename = "inputs.edit")]
    InputsEdit(InputMutationReceipt),
    #[serde(rename = "inputs.delete")]
    InputsDelete(InputMutationReceipt),
    #[serde(rename = "inputs.send")]
    InputsSend(InputMutationReceipt),
    #[serde(rename = "harnesses.prepare")]
    HarnessesPrepare(HarnessPrepareReceipt),
    #[serde(rename = "harnesses.activate")]
    HarnessesActivate(HarnessActivationReceipt),
}
impl OperationView {
    /// The complete operation ref, when the original owner retained it in the receipt.
    pub fn operation_ref(&self) -> Option<&crate::OperationRef> {
        match self {
            Self::JobsAck(receipt) => Some(&receipt.operation_ref),
            Self::JobsSend(receipt) => Some(&receipt.operation_ref),
            _ => None,
        }
    }

    pub fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::EventsSubscribe(value) => value.validate_for(&value.subscription),
            Self::Alarm(job) => job.validate_alarm(),
            Self::FsWatch(job) => job.validate_file(),
            Self::EventsPublish(value) => value.validate(),
            Self::AgentsCreate(value) => value.validate(),
            Self::HarnessesPrepare(value) => value.validate(),
            Self::HarnessesActivate(value) => value.validate(),
            Self::AgentsSend(value) => value.receipt.validate(),
            Self::InputsAdd(value) => value.validate_operation(InputOperation::Add),
            Self::InputsEdit(value) => value.validate_operation(InputOperation::Edit),
            Self::InputsDelete(value) => value.validate_operation(InputOperation::Delete),
            Self::InputsSend(value) => value.validate_operation(InputOperation::Send),
            Self::JobsSend(value) => value.validate_process_send(),
            Self::JobsAck(value) => value.validate_finite_ack(),
            Self::JobsCancel(value) => value.validate(),
        }
    }
}

/// A lookup snapshot in the authenticated host-bound caller/origin namespace.
///
/// None means no retained locator existed at the read instant. It does not prove
/// that an earlier intent had no effects or authorize automatic resubmission.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OperationLookup {
    pub operation_key: OperationKey,
    // An explicit null is absence; a missing member is a malformed observation.
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "schema::RequiredNullable<OperationView>")
    )]
    pub operation: Option<OperationView>,
}
impl OperationLookup {
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self
            .operation
            .as_ref()
            .and_then(OperationView::operation_ref)
            .is_some_and(|r| r.operation_key != self.operation_key)
        {
            return Err(ValidationError("receipt differs from lookup key"));
        }
        self.operation
            .as_ref()
            .map(OperationView::validate)
            .transpose()
            .map(|_| ())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidArgument,
    Conflict,
    PermissionDenied,
    NotFoundOrInaccessible,
    Unsupported,
    Unavailable,
    LimitExceeded,
    UnknownOutcome,
    OutcomeCompacted,
    Internal,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectState {
    NotStarted,
    Accepted,
    Unknown,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlError {
    pub code: ErrorCode,
    pub message: String,
    pub effect_state: EffectState,
}
impl ControlError {
    pub fn new(
        code: ErrorCode,
        message: impl Into<String>,
        effect_state: EffectState,
    ) -> Result<Self, ValidationError> {
        let error = Self {
            code,
            message: message.into(),
            effect_state,
        };
        error.validate()?;
        Ok(error)
    }
    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.message.is_empty()
            || self.message.len() > 2048
            || self
                .message
                .chars()
                .any(|value| value.is_control() && value != '\n' && value != '\t')
        {
            return Err(ValidationError("invalid bounded control error message"));
        }
        if self.code == ErrorCode::UnknownOutcome && self.effect_state != EffectState::Unknown {
            return Err(ValidationError(
                "unknown outcome cannot assert a known effect state",
            ));
        }
        Ok(())
    }
}
impl fmt::Display for ControlError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:?}: {}", self.code, self.message)
    }
}
impl std::error::Error for ControlError {}

/// The method discriminator prevents a well-formed reply for another operation
/// from being consumed as this call's result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", content = "value", deny_unknown_fields)]
pub enum ResultValue {
    #[serde(rename = "alarm")]
    Alarm(SourceJobRegistration),
    #[serde(rename = "fs.watch")]
    FsWatch(SourceJobRegistration),
    #[serde(rename = "events.read")]
    EventsRead(EventReadResult),
    #[serde(rename = "events.subscribe")]
    EventsSubscribe(Box<OperationReceipt<SubscriptionUpdate>>),
    #[serde(rename = "events.publish")]
    EventsPublish(Box<OperationReceipt<EventPublication>>),
    #[serde(rename = "system.describe")]
    SystemDescribe(SystemDescription),
    #[serde(rename = "sandboxes.list")]
    SandboxesList(SandboxPage),
    #[serde(rename = "agents.get")]
    AgentsGet(AgentView),
    #[serde(rename = "agents.list")]
    AgentsList(AgentPage),
    #[serde(rename = "agents.create")]
    AgentsCreate(AgentView),
    #[serde(rename = "agents.edit")]
    AgentsEdit(AgentView),
    #[serde(rename = "agents.admission")]
    AgentsAdmission(AgentView),
    #[serde(rename = "agents.close")]
    AgentsClose(AgentView),
    #[serde(rename = "agents.access.list")]
    AgentsAccessList(AgentAccessView),
    #[serde(rename = "agents.access.set")]
    AgentsAccessSet(AgentView),
    #[serde(rename = "agents.send")]
    AgentsSend(InputSubmission),
    #[serde(rename = "jobs.list")]
    JobsList(JobListPage),
    #[serde(rename = "jobs.get")]
    JobsGet(JobSnapshot),
    #[serde(rename = "jobs.read")]
    JobsRead(StreamReadPage),
    #[serde(rename = "jobs.send")]
    JobsSend(Box<OperationReceipt<SendReceipt>>),
    #[serde(rename = "jobs.ack")]
    JobsAck(Box<OperationReceipt<AckReceipt>>),
    #[serde(rename = "jobs.cancel")]
    JobsCancel(CancelReceipt),
    #[serde(rename = "operations.get")]
    OperationsGet(OperationLookup),
    #[serde(rename = "inputs.list")]
    InputsList(InputPlanView),
    #[serde(rename = "inputs.read")]
    InputsRead(InputText),
    #[serde(rename = "inputs.add")]
    InputsAdd(InputMutationReceipt),
    #[serde(rename = "inputs.edit")]
    InputsEdit(InputMutationReceipt),
    #[serde(rename = "inputs.delete")]
    InputsDelete(InputMutationReceipt),
    #[serde(rename = "inputs.send")]
    InputsSend(InputMutationReceipt),
    #[serde(rename = "harnesses.prepare")]
    HarnessesPrepare(HarnessPrepareReceipt),
    #[serde(rename = "harnesses.list")]
    HarnessesList(HarnessPage),
    #[serde(rename = "harnesses.get")]
    HarnessesGet(Box<HarnessRevision>),
    #[serde(rename = "harnesses.diff")]
    HarnessesDiff(DiffHarnessResult),
    #[serde(rename = "harnesses.activate")]
    HarnessesActivate(HarnessActivationReceipt),
}
impl ResultValue {
    pub fn method(&self) -> Method {
        match self {
            Self::SandboxesList(_) => Method::SandboxesList,
            Self::SystemDescribe(_) => Method::SystemDescribe,
            Self::AgentsGet(_) => Method::AgentsGet,
            Self::AgentsList(_) => Method::AgentsList,
            Self::AgentsCreate(_) => Method::AgentsCreate,
            Self::AgentsEdit(_) => Method::AgentsEdit,
            Self::AgentsAdmission(_) => Method::AgentsAdmission,
            Self::AgentsClose(_) => Method::AgentsClose,
            Self::AgentsAccessList(_) => Method::AgentsAccessList,
            Self::AgentsAccessSet(_) => Method::AgentsAccessSet,
            Self::AgentsSend(_) => Method::AgentsSend,
            Self::JobsList(_) => Method::JobsList,
            Self::JobsGet(_) => Method::JobsGet,
            Self::JobsSend(_) => Method::JobsSend,
            Self::JobsRead(_) => Method::JobsRead,
            Self::JobsAck(_) => Method::JobsAck,
            Self::JobsCancel(_) => Method::JobsCancel,
            Self::OperationsGet(_) => Method::OperationsGet,
            Self::InputsList(_) => Method::InputsList,
            Self::InputsRead(_) => Method::InputsRead,
            Self::InputsAdd(_) => Method::InputsAdd,
            Self::InputsEdit(_) => Method::InputsEdit,
            Self::InputsDelete(_) => Method::InputsDelete,
            Self::InputsSend(_) => Method::InputsSend,
            Self::EventsRead(_) => Method::EventsRead,
            Self::EventsSubscribe(_) => Method::EventsSubscribe,
            Self::Alarm(_) => Method::Alarm,
            Self::FsWatch(_) => Method::FsWatch,
            Self::EventsPublish(_) => Method::EventsPublish,
            Self::HarnessesPrepare(_) => Method::HarnessesPrepare,
            Self::HarnessesList(_) => Method::HarnessesList,
            Self::HarnessesGet(_) => Method::HarnessesGet,
            Self::HarnessesDiff(_) => Method::HarnessesDiff,
            Self::HarnessesActivate(_) => Method::HarnessesActivate,
        }
    }
    pub fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::SystemDescribe(value) => value.validate(),
            Self::SandboxesList(value) => value.validate(),
            Self::AgentsGet(value)
            | Self::AgentsCreate(value)
            | Self::AgentsEdit(value)
            | Self::AgentsAdmission(value)
            | Self::AgentsAccessSet(value) => value.validate(),
            Self::AgentsClose(value) => {
                value.validate()?;
                if !matches!(
                    value.lifecycle,
                    AgentLifecycle::Closing | AgentLifecycle::Closed
                ) {
                    return Err(ValidationError(
                        "control Agent close result must identify a closing or closed Agent",
                    ));
                }
                Ok(())
            }
            Self::AgentsList(value) => value.validate(),
            Self::AgentsAccessList(value) => value.validate(),
            Self::AgentsSend(value) => value.validate(),
            Self::JobsList(value) => value.validate(),
            Self::JobsGet(value) => value.validate(),
            Self::JobsRead(value) => value.validate(),
            Self::JobsSend(value) => value.validate_process_send(),
            Self::JobsAck(value) => value.validate_finite_ack(),
            Self::JobsCancel(value) => value.validate(),
            Self::EventsRead(value) => value.validate(),
            Self::EventsSubscribe(receipt) => {
                let value = crate::events::applied_value(receipt)?;
                value.validate_for(&value.subscription)
            }
            Self::Alarm(job) => job.validate_alarm(),
            Self::FsWatch(job) => job.validate_file(),
            Self::EventsPublish(receipt) => crate::events::applied_value(receipt)?.validate(),
            Self::OperationsGet(value) => value.validate(),
            Self::InputsList(value) => value.validate(),
            Self::InputsRead(value) => value.validate(),
            Self::InputsAdd(value) => value.validate_applied(InputOperation::Add),
            Self::InputsEdit(value) => value.validate_applied(InputOperation::Edit),
            Self::InputsDelete(value) => value.validate_applied(InputOperation::Delete),
            Self::InputsSend(value) => value.validate_applied(InputOperation::Send),
            Self::HarnessesPrepare(value) => value.validate(),
            Self::HarnessesList(value) => value.validate(),
            Self::HarnessesGet(value) => value.validate(),
            Self::HarnessesDiff(value) => value.validate(),
            Self::HarnessesActivate(value) => value.validate(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Result(ResultValue),
    Error(ControlError),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub id: RequestId,
    pub outcome: Outcome,
}
impl Response {
    pub fn success(id: RequestId, result: ResultValue) -> Self {
        Self {
            id,
            outcome: Outcome::Result(result),
        }
    }
    pub fn error(id: RequestId, error: ControlError) -> Self {
        Self {
            id,
            outcome: Outcome::Error(error),
        }
    }
    pub fn validate(&self) -> Result<(), ValidationError> {
        match &self.outcome {
            Outcome::Result(value) => value.validate(),
            Outcome::Error(error) => error.validate(),
        }
    }
    pub fn validate_for(&self, request: &Request) -> Result<(), ValidationError> {
        self.validate()?;
        if self.id != request.id {
            return Err(ValidationError("control response ID differs from request"));
        }
        if let Outcome::Result(result) = &self.outcome {
            if result.method() != request.method() {
                return Err(ValidationError(
                    "control response method differs from request",
                ));
            }
            match (&request.call, result) {
                (Call::EventsRead(req), ResultValue::EventsRead(value)) => {
                    value.validate_for(req)?
                }
                (Call::EventsSubscribe(req), ResultValue::EventsSubscribe(receipt)) => {
                    if Some(&receipt.operation_ref.operation_key) != request.operation_key.as_ref()
                    {
                        return Err(ValidationError("Event subscription receipt has wrong key"));
                    }
                    crate::events::applied_value(receipt)?.validate_for(req)?;
                }
                (Call::Alarm(req), ResultValue::Alarm(job)) => {
                    job.validate_for(&req.turn, &SourceCondition::Alarm { at: req.at.get() })?
                }
                (Call::FsWatch(req), ResultValue::FsWatch(job)) => {
                    job.validate_for(&req.turn, &req.watch.clone().into())?
                }
                (Call::EventsPublish(req), ResultValue::EventsPublish(receipt)) => {
                    if Some(&receipt.operation_ref.operation_key) != request.operation_key.as_ref()
                    {
                        return Err(ValidationError("Event publication receipt has wrong key"));
                    }
                    crate::events::applied_value(receipt)?.validate_for(req)?;
                }
                (Call::HarnessesActivate(request), ResultValue::HarnessesActivate(value)) => {
                    value.validate_for(request)?;
                }
                (Call::HarnessesPrepare(request), ResultValue::HarnessesPrepare(value)) => {
                    value.validate_for(request)?;
                }
                (Call::SandboxesList(request), ResultValue::SandboxesList(value)) => {
                    value.validate_range(request)?;
                }
                (Call::HarnessesList(request), ResultValue::HarnessesList(value)) => {
                    value.validate_range(request)?;
                }
                (Call::HarnessesGet(request), ResultValue::HarnessesGet(value))
                    if value.revision != request.revision =>
                {
                    return Err(ValidationError(
                        "harness result differs from requested revision",
                    ));
                }
                (Call::HarnessesDiff(request), ResultValue::HarnessesDiff(value))
                    if value.before != request.before || value.after != request.after =>
                {
                    return Err(ValidationError(
                        "harness diff differs from requested revisions",
                    ));
                }
                (Call::InputsList(request), ResultValue::InputsList(value))
                    if value.agent_ref != request.agent_ref =>
                {
                    return Err(ValidationError("Input plan differs from requested Agent"));
                }
                (Call::InputsRead(request), ResultValue::InputsRead(value)) => {
                    value.validate_for(request)?;
                }
                (Call::InputsAdd(request), ResultValue::InputsAdd(value)) => {
                    value.validate_for(&request.agent_ref, request.expected_revision, None)?;
                    if value.input_ids.len() != request.items.len() {
                        return Err(ValidationError(
                            "Input add receipt count differs from request",
                        ));
                    }
                }
                (Call::InputsEdit(request), ResultValue::InputsEdit(value)) => {
                    value.validate_for(
                        &request.agent_ref,
                        request.expected_revision,
                        Some(std::slice::from_ref(&request.id)),
                    )?;
                }
                (Call::InputsDelete(request), ResultValue::InputsDelete(value)) => {
                    value.validate_for(
                        &request.agent_ref,
                        request.expected_revision,
                        Some(&request.ids),
                    )?;
                }
                (Call::InputsSend(request), ResultValue::InputsSend(value)) => {
                    value.validate_for(
                        &request.agent_ref,
                        request.expected_revision,
                        request.ids.as_deref(),
                    )?;
                }
                (Call::OperationsGet(request), ResultValue::OperationsGet(value))
                    if value.operation_key != request.operation_key =>
                {
                    return Err(ValidationError(
                        "control operation result differs from requested key",
                    ));
                }
                (Call::AgentsGet(request), ResultValue::AgentsGet(value))
                    if value.agent_ref != request.agent_ref =>
                {
                    return Err(ValidationError(
                        "control Agent result differs from requested target",
                    ));
                }
                (Call::AgentsCreate(request), ResultValue::AgentsCreate(value))
                    if request
                        .destination_project()
                        .is_some_and(|project| value.agent_ref.project_ref() != project) =>
                {
                    return Err(ValidationError(
                        "created Agent belongs to a different Project",
                    ));
                }
                (Call::AgentsList(request), ResultValue::AgentsList(value)) => {
                    let expected_cursor = if value.agents.len() == request.limit as usize {
                        value.agents.last().map(|agent| &agent.agent_ref)
                    } else {
                        None
                    };
                    if value.project_ref != request.project_ref
                        || value.agents.len() > request.limit as usize
                        || value.next_after.as_ref() != expected_cursor
                        || request.after.as_ref().is_some_and(|after| {
                            value.agents.iter().any(|agent| &agent.agent_ref == after)
                        })
                    {
                        return Err(ValidationError(
                            "control Agent page differs from requested scope",
                        ));
                    }
                }
                (Call::AgentsEdit(request), ResultValue::AgentsEdit(value))
                    if value.agent_ref != request.agent_ref =>
                {
                    return Err(ValidationError(
                        "control Agent edit result differs from requested target",
                    ));
                }
                (Call::AgentsAdmission(request), ResultValue::AgentsAdmission(value))
                    if value.agent_ref != request.agent_ref =>
                {
                    return Err(ValidationError(
                        "control Agent admission result differs from requested target",
                    ));
                }
                (Call::AgentsClose(request), ResultValue::AgentsClose(value))
                    if value.agent_ref != request.agent_ref =>
                {
                    return Err(ValidationError(
                        "control Agent close result differs from requested target",
                    ));
                }
                (Call::AgentsAccessList(request), ResultValue::AgentsAccessList(value))
                    if value.agent_ref != request.agent_ref =>
                {
                    return Err(ValidationError(
                        "control Agent access result differs from requested target",
                    ));
                }
                (Call::AgentsAccessSet(request), ResultValue::AgentsAccessSet(value))
                    if value.agent_ref != request.agent_ref =>
                {
                    return Err(ValidationError(
                        "control Agent access result differs from requested target",
                    ));
                }
                (Call::JobsListTurns(request), ResultValue::JobsList(JobListPage::Turns(page))) => {
                    page.validate_for(request)?;
                }
                (Call::JobsList(_), ResultValue::JobsList(JobListPage::Turns(_)))
                | (Call::JobsListTurns(_), ResultValue::JobsList(JobListPage::Children(_))) => {
                    return Err(ValidationError(
                        "Jobs page differs from requested list scope",
                    ));
                }
                (Call::JobsList(request), ResultValue::JobsList(JobListPage::Children(value))) => {
                    value.validate_range(
                        request.turn.as_str(),
                        request.cursor.as_deref(),
                        usize::from(request.limit),
                    )?;
                }
                (Call::JobsSend(params), ResultValue::JobsSend(value)) => {
                    value.validate_send_for(params, request.operation_key.as_ref())?;
                }
                (Call::JobsAck(params), ResultValue::JobsAck(value)) => {
                    value.validate_ack_for(params, request.operation_key.as_ref())?;
                }
                (call, ResultValue::JobsRead(value)) => {
                    let (page, encoding, _) = call
                        .stream_read()
                        .ok_or(ValidationError("expected finite stream request"))?;
                    value.validate_for(page, encoding)?;
                }
                (Call::JobsGet(request), ResultValue::JobsGet(value)) => {
                    value.validate_for(request)?;
                }
                (Call::JobsCancel(request), ResultValue::JobsCancel(value))
                    if value.target != request.target =>
                {
                    return Err(ValidationError(
                        "control cancellation result differs from requested Job",
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }
}
impl Serialize for Response {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        let mut output = serializer.serialize_struct("Response", 3)?;
        output.serialize_field("v", &VERSION)?;
        output.serialize_field("id", &self.id)?;
        match &self.outcome {
            Outcome::Result(result) => output.serialize_field("result", result)?,
            Outcome::Error(error) => output.serialize_field("error", error)?,
        }
        output.end()
    }
}
impl<'de> Deserialize<'de> for Response {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Success {
            v: u16,
            id: RequestId,
            result: ResultValue,
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Failure {
            v: u16,
            id: RequestId,
            error: ControlError,
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Success(Success),
            Failure(Failure),
        }
        let (version, response) = match Raw::deserialize(deserializer)? {
            Raw::Success(value) => (value.v, Self::success(value.id, value.result)),
            Raw::Failure(value) => (value.v, Self::error(value.id, value.error)),
        };
        if version != VERSION {
            return Err(serde::de::Error::custom("unsupported control version"));
        }
        response.validate().map_err(serde::de::Error::custom)?;
        Ok(response)
    }
}

pub fn decode_request(bytes: &[u8]) -> Result<Request, ValidationError> {
    if bytes.is_empty() || bytes.len() > MAX_REQUEST_BYTES {
        return Err(ValidationError("control request frame outside bounds"));
    }
    serde_json::from_slice(bytes).map_err(|_| ValidationError("invalid closed control request"))
}
pub fn decode_response(bytes: &[u8]) -> Result<Response, ValidationError> {
    if bytes.is_empty() || bytes.len() > MAX_RESPONSE_BYTES {
        return Err(ValidationError("control response frame outside bounds"));
    }
    serde_json::from_slice(bytes).map_err(|_| ValidationError("invalid closed control response"))
}
fn positive(value: DecimalU64) -> Result<(), ValidationError> {
    if value.get() == 0 {
        Err(ValidationError("revision or Turn ID must be positive"))
    } else {
        Ok(())
    }
}
fn positive_optional(value: Option<DecimalU64>) -> Result<(), ValidationError> {
    value.map(positive).transpose().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staged_inputs_preserve_original_receipts_and_bounded_text() {
        let agent = AgentRef::new("/d:local/i:alice/p:repo/a:root").unwrap();
        let id = InputId::new("q:first").unwrap();
        let second = InputId::new("q:second").unwrap();
        let revision = DecimalU64::new(9_007_199_254_740_993);
        let key = OperationKey::new("staged:add").unwrap();
        let add = Call::InputsAdd(AddInputsRequest {
            agent_ref: agent.clone(),
            expected_revision: revision,
            items: vec![InputAdd {
                text: "α🤖\n".into(),
                intent: InputIntent::Followup {
                    after: Some(revision),
                },
                before: None,
                after: None,
            }],
        });
        assert!(Request::new(RequestId::new("add").unwrap(), add.clone(), None).is_err());
        let request = Request::new(RequestId::new("add").unwrap(), add, Some(key.clone())).unwrap();
        let bytes = serde_json::to_vec(&request).unwrap();
        assert_eq!(decode_request(&bytes).unwrap(), request);
        assert!(String::from_utf8(bytes)
            .unwrap()
            .contains("\"expected_revision\":\"9007199254740993\""));
        let receipt = InputMutationReceipt {
            agent_ref: agent.clone(),
            request_id: format!("ho_{}", "a".repeat(64)),
            operation: InputOperation::Add,
            state: InputMutationState::Applied,
            resulting_revision: Some(DecimalU64::new(revision.get() + 1)),
            input_ids: vec![id.clone()],
        };
        let response =
            Response::success(request.id.clone(), ResultValue::InputsAdd(receipt.clone()));
        decode_response(&serde_json::to_vec(&response).unwrap())
            .unwrap()
            .validate_for(&request)
            .unwrap();
        let mut wrong = receipt.clone();
        wrong.operation = InputOperation::Send;
        assert!(ResultValue::InputsAdd(wrong).validate().is_err());
        let mut wrong = receipt.clone();
        wrong.resulting_revision = Some(revision);
        assert!(
            Response::success(request.id.clone(), ResultValue::InputsAdd(wrong))
                .validate_for(&request)
                .is_err()
        );

        let plan = InputPlanView {
            agent_ref: agent.clone(),
            revision: receipt.resulting_revision.unwrap(),
            items: vec![InputSummary {
                id: id.clone(),
                intent: InputIntent::Followup { after: None },
            }],
        };
        plan.validate().unwrap();
        let mut repeated = plan.clone();
        repeated.items.push(repeated.items[0].clone());
        assert!(repeated.validate().is_err());
        let read = ReadInputRequest {
            agent_ref: agent.clone(),
            id: id.clone(),
            expected_revision: plan.revision,
            offset: 0,
            limit: 4,
        };
        let read_request = Request::new(
            RequestId::new("read-input").unwrap(),
            Call::InputsRead(read.clone()),
            None,
        )
        .unwrap();
        let text = InputText {
            agent_ref: agent.clone(),
            id: id.clone(),
            revision: plan.revision,
            offset: 0,
            total_bytes: 7,
            text: "α".into(),
            next_offset: Some(2),
        };
        Response::success(
            read_request.id.clone(),
            ResultValue::InputsRead(text.clone()),
        )
        .validate_for(&read_request)
        .unwrap();
        let mut invalid = text.clone();
        invalid.next_offset = Some(1);
        assert!(invalid.validate().is_err());
        let mut wrong = text.clone();
        wrong.revision = revision;
        assert!(
            Response::success(read_request.id.clone(), ResultValue::InputsRead(wrong))
                .validate_for(&read_request)
                .is_err()
        );
        let mut end = text;
        end.offset = 7;
        end.text.clear();
        end.next_offset = None;
        end.validate().unwrap();
        assert!(ReadInputRequest { limit: 3, ..read }.validate().is_err());

        let send = Request::new(
            RequestId::new("send-inputs").unwrap(),
            Call::InputsSend(SendInputsRequest {
                agent_ref: agent.clone(),
                expected_revision: plan.revision,
                ids: Some(vec![id.clone(), second.clone()]),
            }),
            Some(OperationKey::new("staged:send").unwrap()),
        )
        .unwrap();
        let mut sent = receipt;
        sent.operation = InputOperation::Send;
        sent.request_id = format!("ho_{}", "b".repeat(64));
        sent.resulting_revision = Some(DecimalU64::new(plan.revision.get() + 1));
        sent.input_ids = vec![second, id.clone()];
        Response::success(send.id.clone(), ResultValue::InputsSend(sent.clone()))
            .validate_for(&send)
            .unwrap(); // selection array order is not semantic
        sent.state = InputMutationState::Unknown;
        assert!(sent.validate().is_err());
        sent.resulting_revision = None;
        assert!(ResultValue::InputsSend(sent.clone()).validate().is_err());
        let send_key = send.operation_key.clone().unwrap();
        let lookup = Request::new(
            RequestId::new("lookup").unwrap(),
            Call::OperationsGet(GetOperationRequest {
                operation_key: send_key.clone(),
            }),
            None,
        )
        .unwrap();
        let retained = Response::success(
            lookup.id.clone(),
            ResultValue::OperationsGet(OperationLookup {
                operation_key: send_key,
                operation: Some(OperationView::InputsSend(sent)),
            }),
        );
        decode_response(&serde_json::to_vec(&retained).unwrap())
            .unwrap()
            .validate_for(&lookup)
            .unwrap();

        assert!(EditInputRequest {
            agent_ref: agent.clone(),
            expected_revision: revision,
            id: id.clone(),
            edit: InputEdit {
                after: Some(id.clone()),
                ..Default::default()
            },
        }
        .validate()
        .is_err());
        assert!(InputEdit::default().validate().is_err());
        assert!(InputIntent::Followup {
            after: Some(DecimalU64::new(0))
        }
        .validate()
        .is_err());
        assert!(DeleteInputsRequest {
            agent_ref: agent,
            expected_revision: revision,
            ids: vec![id.clone(), id],
        }
        .validate()
        .is_err());
        assert!(InputId::new("x".repeat(MAX_INPUT_ID_BYTES + 1)).is_err());
        assert!(serde_json::from_str::<InputText>(
            r#"{"agent_ref":"/d:local/i:alice/p:repo/a:root","id":"q:first","revision":"1","offset":0,"total_bytes":1,"text":"x"}"#
        ).is_err());
        assert!(decode_request(
            br#"{"v":2,"id":"i","method":"inputs.send","operation_key":"key","params":{"agent_ref":"/d:local/i:alice/p:repo/a:root","expected_revision":"1","ids":[],"caller":"alice"}}"#
        ).is_err());
        #[cfg(feature = "schema")]
        {
            let schema = Method::InputsRead.params_schema();
            assert_eq!(
                schema["properties"]["limit"]["minimum"],
                MIN_INPUT_READ_BYTES
            );
            assert_eq!(
                schema["properties"]["limit"]["maximum"],
                MAX_INPUT_READ_BYTES
            );
            assert_eq!(schema["properties"]["id"]["maxLength"], MAX_INPUT_ID_BYTES);
            assert_eq!(schema["additionalProperties"], false);
            assert_eq!(
                Method::InputsAdd.params_schema()["properties"]["items"]["maxItems"],
                MAX_INPUT_ITEMS
            );
        }
    }

    #[test]
    fn closed_contract_preserves_counters_and_rejects_ambiguous_frames() {
        let agent = AgentRef::new("/d:local/i:alice/p:repo/a:root").unwrap();
        let request = Request::new(
            RequestId::new("transport-1").unwrap(),
            Call::AgentsSend(SendTextRequest {
                agent_ref: agent.clone(),
                text: "hello\nworld".into(),
                expected_revision: Some(DecimalU64::new(u64::MAX)),
            }),
            Some(OperationKey::new("retained-intent").unwrap()),
        )
        .unwrap();
        let encoded = serde_json::to_vec(&request).unwrap();
        assert_eq!(decode_request(&encoded).unwrap(), request);
        assert!(String::from_utf8(encoded)
            .unwrap()
            .contains("\"18446744073709551615\""));
        let response = Response::success(
            request.id.clone(),
            ResultValue::AgentsSend(InputSubmission {
                request_id: "ho_original".into(),
                state: QueueState::Pending,
                revision: DecimalU64::new(u64::MAX),
                turn_id: None,
            }),
        );
        let bytes = serde_json::to_vec(&response).unwrap();
        let decoded = decode_response(&bytes).unwrap();
        decoded.validate_for(&request).unwrap();
        assert_eq!(decoded, response);
        let wrong = Response::success(
            request.id.clone(),
            ResultValue::SystemDescribe(SystemDescription::baseline(agent)),
        );
        assert!(wrong.validate_for(&request).is_err());
        let target = AgentRef::new("/d:local/i:alice/p:repo/a:root").unwrap();
        let get = Request::new(
            RequestId::new("get").unwrap(),
            Call::AgentsGet(GetAgentRequest { agent_ref: target }),
            None,
        )
        .unwrap();
        let wrong_agent = Response::success(
            get.id.clone(),
            ResultValue::AgentsGet(AgentView {
                agent_ref: AgentRef::new("/d:local/i:alice/p:repo/a:other").unwrap(),
                title: "Other".into(),
                revision: DecimalU64::new(1),
                lifecycle: AgentLifecycle::Open,
                admission: AgentAdmission::Open,
                active_turn: None,
                permissions: AgentPermissions::default(),
            }),
        );
        assert!(wrong_agent.validate_for(&get).is_err());
        let cancel = Request::new(
            RequestId::new("cancel").unwrap(),
            Call::JobsCancel(CancelJobRequest {
                target: TurnRef::new("/d:local/i:alice/p:repo/a:root/t:7")
                    .unwrap()
                    .into(),
                expected_revision: None,
            }),
            Some(OperationKey::new("cancel-7").unwrap()),
        )
        .unwrap();
        let wrong_turn = Response::success(
            cancel.id.clone(),
            ResultValue::JobsCancel(CancelReceipt {
                request_id: "ho_cancel".into(),
                target: TurnRef::new("/d:local/i:alice/p:repo/a:root/t:8")
                    .unwrap()
                    .into(),
                state: ControlState::Applied,
            }),
        );
        assert!(wrong_turn.validate_for(&cancel).is_err());

        let key = OperationKey::new("retained-intent").unwrap();
        let lookup = Request::new(
            RequestId::new("lookup").unwrap(),
            Call::OperationsGet(GetOperationRequest {
                operation_key: key.clone(),
            }),
            None,
        )
        .unwrap();
        assert_eq!(
            decode_request(&serde_json::to_vec(&lookup).unwrap()).unwrap(),
            lookup
        );
        assert!(Request::new(lookup.id.clone(), lookup.call.clone(), Some(key.clone())).is_err());
        let found = Response::success(
            lookup.id.clone(),
            ResultValue::OperationsGet(OperationLookup {
                operation_key: key.clone(),
                operation: Some(OperationView::JobsCancel(CancelReceipt {
                    target: TurnRef::new("/d:local/i:alice/p:repo/a:root/t:7")
                        .unwrap()
                        .into(),
                    request_id: "ho_cancel".into(),
                    state: ControlState::Unknown,
                })),
            }),
        );
        let decoded = decode_response(&serde_json::to_vec(&found).unwrap()).unwrap();
        decoded.validate_for(&lookup).unwrap();
        assert_eq!(decoded, found);
        let mut wrong_key = found.clone();
        if let Outcome::Result(ResultValue::OperationsGet(value)) = &mut wrong_key.outcome {
            value.operation_key = OperationKey::new("another-intent").unwrap();
        }
        assert!(wrong_key.validate_for(&lookup).is_err());
        let absent = Response::success(
            lookup.id.clone(),
            ResultValue::OperationsGet(OperationLookup {
                operation_key: key,
                operation: None,
            }),
        );
        let decoded = decode_response(&serde_json::to_vec(&absent).unwrap()).unwrap();
        decoded.validate_for(&lookup).unwrap();
        assert_eq!(decoded, absent);
        assert!(decode_response(
            br#"{"v":2,"id":"lookup","result":{"method":"operations.get","value":{"operation_key":"retained-intent"}}}"#
        ).is_err());
        for malformed in [
            br#"{"v":2,"id":"lookup","method":"operations.get","params":{"operation_key":"one","operation_key":"two"}}"#.as_slice(),
            br#"{"v":2,"id":"lookup","method":"operations.get","params":{"operation_key":"one","caller":"owner"}}"#.as_slice(),
            br#"{"v":2,"id":"lookup","operation_key":"mutation","method":"operations.get","params":{"operation_key":"one"}}"#.as_slice(),
        ] {
            assert!(decode_request(malformed).is_err());
        }

        let execution_ref =
            TurnRef::new(format!("/d:local/i:alice/p:repo/a:root/t:{}", u64::MAX)).unwrap();
        let job = Request::new(
            RequestId::new("job").unwrap(),
            Call::JobsGet(GetJobRequest {
                target: execution_ref.clone().into(),
                after: None,
                wait_ms: 0,
            }),
            None,
        )
        .unwrap();
        assert_eq!(
            decode_request(&serde_json::to_vec(&job).unwrap()).unwrap(),
            job
        );
        assert!(Request::new(
            job.id.clone(),
            job.call.clone(),
            Some(OperationKey::new("not-a-mutation").unwrap())
        )
        .is_err());
        let snapshot = |job| {
            ResultValue::JobsGet(JobSnapshot::Snapshot {
                version: JobVersion::new("test-version").unwrap(),
                value: JobSnapshotValue::Turn {
                    job,
                    activity: None,
                    admitted_harness: HarnessSelection::Unbound,
                },
            })
        };
        let completed = Response::success(
            job.id.clone(),
            snapshot(JobLookup {
                execution_ref: execution_ref.clone(),
                observation: Some(TurnObservation {
                    status: TurnStatus::Completed,
                    attachment: TurnAttachment::Conflict,
                    provider_dispatch_unknown: true,
                    result: Some(TurnResult {
                        answer: "Paid result survives an attachment conflict.".into(),
                        answer_truncated: false,
                        needs_reconciliation: true,
                    }),
                }),
            }),
        );
        let decoded = decode_response(&serde_json::to_vec(&completed).unwrap()).unwrap();
        decoded.validate_for(&job).unwrap();
        assert_eq!(decoded, completed);
        let mut wrong_job = completed;
        if let Outcome::Result(ResultValue::JobsGet(JobSnapshot::Snapshot {
            value: JobSnapshotValue::Turn { job: value, .. },
            ..
        })) = &mut wrong_job.outcome
        {
            // Correlate the entire reference, including the owning Agent.
            value.execution_ref =
                TurnRef::new(format!("/d:local/i:alice/p:repo/a:other/t:{}", u64::MAX)).unwrap();
        }
        assert!(wrong_job.validate_for(&job).is_err());
        let absent_job = Response::success(
            job.id.clone(),
            snapshot(JobLookup {
                execution_ref,
                observation: None,
            }),
        );
        let bytes = serde_json::to_vec(&absent_job).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("\"observation\":null"));
        decode_response(&bytes).unwrap().validate_for(&job).unwrap();
        assert!(TurnResult {
            answer: "x".repeat(MAX_ANSWER_BYTES + 1),
            answer_truncated: true,
            needs_reconciliation: false,
        }
        .validate()
        .is_err());
        for malformed in [
            br#"{"v":2,"id":"job","result":{"method":"jobs.get","value":{"execution_ref":"/d:local/i:alice/p:repo/a:root/t:1"}}}"#.as_slice(),
            br#"{"v":2,"id":"job","result":{"method":"jobs.get","value":{"execution_ref":"/d:local/i:alice/p:repo/a:root/t:1","observation":{"status":"running","attachment":"pending","provider_dispatch_unknown":false}}}}"#.as_slice(),
        ] {
            assert!(decode_response(malformed).is_err());
        }
        for malformed in [
            br#"{"v":2,"id":"job","method":"jobs.get","params":{"execution_ref":"/d:local/i:alice/p:repo/a:root/t:1","caller":"owner"}}"#.as_slice(),
            br#"{"v":2,"id":"job","method":"jobs.get","params":{"execution_ref":"/d:local/i:alice/p:repo/a:root/j:1"}}"#.as_slice(),
        ] {
            assert!(decode_request(malformed).is_err());
        }

        let state_target = AgentRef::new("/d:local/i:alice/p:repo/a:root").unwrap();
        let state_view = AgentView {
            agent_ref: state_target.clone(),
            title: "Edited".into(),
            revision: DecimalU64::new(u64::MAX),
            lifecycle: AgentLifecycle::Open,
            admission: AgentAdmission::Held,
            active_turn: None,
            permissions: AgentPermissions {
                view: true,
                manage: true,
                ..Default::default()
            },
        };
        for call in [
            Call::AgentsEdit(EditAgentRequest {
                agent_ref: state_target.clone(),
                expected_revision: DecimalU64::new(u64::MAX - 1),
                title: "Edited".into(),
            }),
            Call::AgentsAdmission(SetAgentAdmissionRequest {
                agent_ref: state_target.clone(),
                expected_revision: DecimalU64::new(u64::MAX - 1),
                state: AgentAdmission::Held,
            }),
            Call::AgentsClose(CloseAgentRequest {
                agent_ref: state_target.clone(),
                expected_revision: DecimalU64::new(u64::MAX - 1),
            }),
            Call::AgentsAccessSet(SetAgentAccessRequest {
                agent_ref: state_target.clone(),
                expected_revision: DecimalU64::new(u64::MAX - 1),
                principal_ref: PrincipalRef::new("/d:local/i:bob").unwrap(),
                permissions: None,
            }),
        ] {
            assert!(call.method().is_mutating());
            assert!(!call.method().requires_operation_key());
            let request =
                Request::new(RequestId::new("state").unwrap(), call.clone(), None).unwrap();
            assert_eq!(
                decode_request(&serde_json::to_vec(&request).unwrap()).unwrap(),
                request
            );
            assert!(Request::new(
                request.id.clone(),
                call,
                Some(OperationKey::new("forbidden").unwrap())
            )
            .is_err());
            let result = match request.method() {
                Method::AgentsEdit => ResultValue::AgentsEdit(state_view.clone()),
                Method::AgentsAdmission => ResultValue::AgentsAdmission(state_view.clone()),
                Method::AgentsClose => {
                    let mut closing = state_view.clone();
                    closing.lifecycle = AgentLifecycle::Closing;
                    ResultValue::AgentsClose(closing)
                }
                Method::AgentsAccessSet => ResultValue::AgentsAccessSet(state_view.clone()),
                _ => unreachable!(),
            };
            let response = Response::success(request.id.clone(), result);
            decode_response(&serde_json::to_vec(&response).unwrap())
                .unwrap()
                .validate_for(&request)
                .unwrap();
            let mut wrong = response;
            match &mut wrong.outcome {
                Outcome::Result(
                    ResultValue::AgentsEdit(view)
                    | ResultValue::AgentsAdmission(view)
                    | ResultValue::AgentsClose(view)
                    | ResultValue::AgentsAccessSet(view),
                ) => view.agent_ref = AgentRef::new("/d:local/i:alice/p:repo/a:other").unwrap(),
                _ => unreachable!(),
            }
            assert!(wrong.validate_for(&request).is_err());
            if request.method() == Method::AgentsClose {
                assert!(ResultValue::AgentsClose(state_view.clone())
                    .validate()
                    .is_err());
                let mut closed = state_view.clone();
                closed.lifecycle = AgentLifecycle::Closed;
                Response::success(request.id.clone(), ResultValue::AgentsClose(closed))
                    .validate_for(&request)
                    .unwrap();
                assert!(!Capabilities::baseline().supports(Method::AgentsClose));
                #[cfg(feature = "schema")]
                {
                    let schema = Method::AgentsClose.params_schema();
                    assert_eq!(schema["additionalProperties"], false);
                    assert_eq!(schema["properties"]["expected_revision"]["type"], "string");
                    assert!(schema["required"]
                        .as_array()
                        .unwrap()
                        .contains(&"expected_revision".into()));
                }
            }
        }

        let project = ProjectRef::new("/d:local/i:alice/p:repo").unwrap();
        let page_request = Request::new(
            RequestId::new("page").unwrap(),
            Call::AgentsList(ListAgentsRequest {
                project_ref: project.clone(),
                after: None,
                limit: 1,
            }),
            None,
        )
        .unwrap();
        let page = AgentPage {
            project_ref: project.clone(),
            agents: vec![state_view.clone()],
            next_after: Some(state_target.clone()),
        };
        let page_response = Response::success(
            page_request.id.clone(),
            ResultValue::AgentsList(page.clone()),
        );
        decode_response(&serde_json::to_vec(&page_response).unwrap())
            .unwrap()
            .validate_for(&page_request)
            .unwrap();
        let mut invalid_page = page;
        invalid_page.next_after = None;
        assert!(Response::success(
            page_request.id.clone(),
            ResultValue::AgentsList(invalid_page)
        )
        .validate_for(&page_request)
        .is_err());
        assert!(Call::AgentsList(ListAgentsRequest {
            project_ref: project,
            after: Some(AgentRef::new("/d:local/i:alice/p:other/a:root").unwrap()),
            limit: 256,
        })
        .validate()
        .is_err());
        assert!(ProjectRef::new("/d:local/i:alice/p:repo/a:root").is_err());
        assert!(PrincipalRef::new("/d:local/i:bad name").is_err());

        let access_request = Request::new(
            RequestId::new("access").unwrap(),
            Call::AgentsAccessList(ListAgentAccessRequest {
                agent_ref: state_target.clone(),
            }),
            None,
        )
        .unwrap();
        let access = AgentAccessView {
            agent_ref: state_target,
            owner_ref: PrincipalRef::new("/d:local/i:alice").unwrap(),
            entries: vec![AgentAccessEntry {
                principal_ref: PrincipalRef::new("/d:local/i:bob").unwrap(),
                kind: PrincipalKind::User,
                permissions: AgentPermissions {
                    view: true,
                    ..Default::default()
                },
                grant_revision: DecimalU64::new(u64::MAX),
            }],
            revision: DecimalU64::new(u64::MAX),
            acl_revision: DecimalU64::new(u64::MAX),
            permissions: state_view.permissions,
        };
        let access_response = Response::success(
            access_request.id.clone(),
            ResultValue::AgentsAccessList(access),
        );
        decode_response(&serde_json::to_vec(&access_response).unwrap())
            .unwrap()
            .validate_for(&access_request)
            .unwrap();
        for malformed in [
            br#"{"v":2,"id":"state","method":"agents.edit","params":{"agent_ref":"/d:local/i:alice/p:repo/a:root","title":"Edited"}}"#.as_slice(),
            br#"{"v":2,"id":"state","method":"agents.admission","params":{"agent_ref":"/d:local/i:alice/p:repo/a:root","expected_revision":"0","state":"held"}}"#.as_slice(),
            br#"{"v":2,"id":"state","method":"agents.access.set","params":{"agent_ref":"/d:local/i:alice/p:repo/a:root","expected_revision":"1","principal_ref":"/d:local/i:bob"}}"#.as_slice(),
            br#"{"v":2,"id":"state","method":"agents.list","params":{"project_ref":"/d:local/i:alice/p:repo","limit":257}}"#.as_slice(),
            br#"{"v":2,"id":"state","method":"agents.close","params":{"agent_ref":"/d:local/i:alice/p:repo/a:root"}}"#.as_slice(),
            br#"{"v":2,"id":"state","method":"agents.close","params":{"agent_ref":"/d:local/i:alice/p:repo/a:root","expected_revision":"0"}}"#.as_slice(),
        ] {
            assert!(decode_request(malformed).is_err());
        }

        let creation = CreateAgentRequest {
            harness_revision: Some(HarnessRevisionRef::new("chosen").unwrap()),
            from: Some(AgentHistorySource::Agent(
                AgentRef::new("/d:local/i:alice/p:repo/a:root").unwrap(),
            )),
            project_ref: Some(ProjectRef::new("/d:local/i:alice/p:repo").unwrap()),
            title: Some("Helper".into()),
            task: Some("Inspect this project.".into()),
            access: AgentCreateAccess::Custom(vec![AgentCreateAccessGrant {
                principal_ref: PrincipalRef::new("/d:local/i:bob").unwrap(),
                permissions: AgentPermissions {
                    view: true,
                    ..Default::default()
                },
            }]),
            sandbox: AgentSandboxSelection::Existing(
                SandboxRef::new("/d:local/i:alice/p:repo/s:workspace").unwrap(),
            ),
        };
        let create = Request::new(
            RequestId::new("create").unwrap(),
            Call::AgentsCreate(creation.clone()),
            Some(OperationKey::new("create-helper").unwrap()),
        )
        .unwrap();
        assert_eq!(
            decode_request(&serde_json::to_vec(&create).unwrap()).unwrap(),
            create
        );
        assert!(create.method().is_mutating());
        assert!(create.method().requires_operation_key());
        #[cfg(feature = "schema")]
        {
            let access_schema = Method::AgentsAccessSet.params_schema();
            assert_eq!(access_schema["additionalProperties"], false);
            assert!(access_schema["required"]
                .as_array()
                .unwrap()
                .contains(&serde_json::json!("permissions")));
            assert!(access_schema["properties"]["permissions"]["anyOf"]
                .as_array()
                .unwrap()
                .iter()
                .any(|branch| branch["type"] == "null"));
            assert_eq!(
                access_schema["properties"]["expected_revision"]["type"],
                "string"
            );
            assert_eq!(OperationKey::schema()["maxLength"], MAX_OPERATION_KEY_BYTES);
        }
        assert!(Request::new(create.id.clone(), create.call.clone(), None).is_err());
        assert!(!Capabilities::baseline().supports(Method::AgentsCreate));
        let mut configured = Capabilities::baseline();
        configured
            .methods
            .push(Method::AgentsCreate.as_str().into());
        configured.validate().unwrap();
        let created = Response::success(
            create.id.clone(),
            ResultValue::AgentsCreate(state_view.clone()),
        );
        created.validate_for(&create).unwrap();
        let mut elsewhere = state_view.clone();
        elsewhere.agent_ref = AgentRef::new("/d:local/i:alice/p:other/a:helper").unwrap();
        assert!(
            Response::success(create.id.clone(), ResultValue::AgentsCreate(elsewhere))
                .validate_for(&create)
                .is_err()
        );
        let mut invalid_create = creation;
        invalid_create.access = AgentCreateAccess::Inherit;
        invalid_create.from = Some(AgentHistorySource::Turn(
            TurnRef::new("/d:local/i:alice/p:repo/a:root/t:1").unwrap(),
        ));
        assert!(invalid_create.validate().is_err());
        assert!(SandboxRef::new("/d:local/i:alice/p:repo/a:root").is_err());
        for state in [
            AgentCreateState::Prepared,
            AgentCreateState::Applied,
            AgentCreateState::Rejected,
            AgentCreateState::Unknown,
        ] {
            let receipt = CreateAgentReceipt {
                request_id: "construction-original".into(),
                state,
                initial_input: None,
                agent_ref: (state == AgentCreateState::Applied)
                    .then(|| AgentRef::new("/d:local/i:alice/p:repo/a:helper").unwrap()),
            };
            receipt.validate().unwrap();
            let sparse = serde_json::to_value(&receipt).unwrap();
            assert!(sparse.get("initial_input").is_none());
            if state != AgentCreateState::Applied {
                let mut unpublished = receipt.clone();
                unpublished.initial_input = Some(InputSubmission {
                    request_id: "initial-task".into(),
                    state: QueueState::Pending,
                    revision: 1.into(),
                    turn_id: None,
                });
                assert!(unpublished.validate().is_err());
            }
            let original = Response::success(
                RequestId::new("lookup-create").unwrap(),
                ResultValue::OperationsGet(OperationLookup {
                    operation_key: OperationKey::new("create-helper").unwrap(),
                    operation: Some(OperationView::AgentsCreate(receipt)),
                }),
            );
            assert_eq!(
                decode_response(&serde_json::to_vec(&original).unwrap()).unwrap(),
                original
            );
        }
        assert!(CreateAgentReceipt {
            request_id: "construction-original".into(),
            state: AgentCreateState::Applied,
            agent_ref: None,
            initial_input: None,
        }
        .validate()
        .is_err());
        for malformed in [
            br#"{"v":2,"id":"create","operation_key":"create-helper","method":"agents.create","params":{"from":"."}}"#.as_slice(),
            br#"{"v":2,"id":"create","operation_key":"create-helper","method":"agents.create","params":{"execution_site":"caller-selected"}}"#.as_slice(),
            br#"{"v":2,"id":"create","operation_key":"create-helper","method":"agents.create","params":{"access":{"mode":"private","caller":"owner"}}}"#.as_slice(),
            br#"{"v":2,"id":"create","operation_key":"create-helper","method":"agents.create","params":{"task":"   "}}"#.as_slice(),
        ] {
            assert!(decode_request(malformed).is_err());
        }
        assert!(decode_response(br#"{"v":2,"id":"lookup-create","result":{"method":"operations.get","value":{"operation_key":"create-helper","operation":{"method":"agents.create","value":{"request_id":"construction-original","state":"prepared"}}}}}"#).is_err());

        let mut future =
            SystemDescription::baseline(AgentRef::new("/d:local/i:alice/p:repo/a:root").unwrap());
        future.capabilities.methods.push("future.example".into());
        let advertised = Response::success(
            RequestId::new("describe").unwrap(),
            ResultValue::SystemDescribe(future.clone()),
        );
        let decoded = decode_response(&serde_json::to_vec(&advertised).unwrap()).unwrap();
        let Outcome::Result(ResultValue::SystemDescribe(description)) = decoded.outcome else {
            panic!("discovery result changed");
        };
        assert_eq!(description, future);
        assert!(description.capabilities.supports(Method::AgentsSend));
        assert!(description
            .capabilities
            .methods
            .iter()
            .any(|name| name == "future.example"));
        assert!(
            decode_request(br#"{"v":2,"id":"r","method":"future.example","params":{}}"#).is_err()
        );

        // Decode raw bytes: neither duplicate members nor unsupported authority
        // fields may be normalized away through a generic JSON Value.
        let prefix = r#"{"v":2,"id":"transport-1","operation_key":"retained-intent","method":"agents.send","params":"#;
        let target = r#""agent_ref":"/d:local/i:alice/p:repo/a:root""#;
        for params in [
            format!("{{{target},\"text\":\"first\",\"text\":\"second\"}}"),
            format!("{{{target},\"text\":\"hello\",\"actor\":\"owner\"}}"),
            format!("{{{target},\"text\":\"hello\",\"expected_revision\":9007199254740993}}"),
            format!("{{{target},\"text\":\"hello\",\"expected_revision\":\"01\"}}"),
        ] {
            assert!(decode_request(format!("{prefix}{params}}}").as_bytes()).is_err());
        }
        let no_deadline =
            r#"{"v":2,"id":"r","method":"system.describe","params":{},"timeout_ms":100}"#;
        assert!(decode_request(no_deadline.as_bytes()).is_err());
        assert!(TurnRef::new("/d:local/i:alice/p:repo/a:root/t:01").is_err());
        assert!(AgentRef::new(".").is_err());

        let result = r#"{"method":"agents.send","value":{"request_id":"ho_original","state":"pending","revision":"1"}}"#;
        let error = r#"{"code":"conflict","message":"inspect","effect_state":"unknown"}"#;
        for raw in [
            format!("{{\"v\":2,\"id\":\"a\",\"id\":\"b\",\"result\":{result}}}"),
            format!("{{\"v\":2,\"id\":\"a\",\"result\":{result},\"result\":{result}}}"),
            format!("{{\"v\":2,\"id\":\"a\",\"result\":{result},\"error\":{error}}}"),
            format!("{{\"v\":2,\"id\":\"a\",\"result\":{result},\"error\":null}}"),
            r#"{"v":2,"id":"a","result":{"method":"agents.send","value":{"request_id":"ho_original","state":"pending","revision":"1","revision":"2"}}}"#.into(),
        ] {
            assert!(decode_response(raw.as_bytes()).is_err(), "accepted ambiguous response");
        }
        assert_eq!(
            serde_json::from_str::<DecimalU64>("\"18446744073709551615\"")
                .unwrap()
                .get(),
            u64::MAX
        );
        assert!(serde_json::from_str::<DecimalU64>("\"18446744073709551616\"").is_err());
    }
}
