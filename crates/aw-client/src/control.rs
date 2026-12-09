//! Typed Control v2 over trusted host pipes or an upgraded local owner socket.
//!
//! An embedding supplies authenticated streams. On Linux, `Client::into_control`
//! upgrades an existing same-user connection after checking its owner and exact Agent.
//! The server binds each request to the caller and current Agent.
//!
//! One call may be in flight. Cancelling a call, a timeout, malformed output, or
//! transport loss closes both pipes without retrying. A lost mutation response
//! may have been accepted: inspect original custody and explicitly reuse its
//! operation key only against the same host-bound origin. CAS-only state writes
//! have no keyed receipt: inspect current state and choose a fresh revision
//! deliberately before another edit. The SDK never retries either kind. Use
//! [`StdioClient::attach_to`] to check that origin when attaching again. The
//! embedding application must still authenticate the same host and stable
//! principal; matching an Agent reference alone does not prove Store identity
//! or caller authority.

mod agent;
pub use agent::BoundAgent;
mod candidate;
pub use candidate::{Candidate, Harnesses};
mod creation;
pub use creation::{AgentCreation, Agents};
mod jobs;
pub use jobs::{JobWindow, TurnHistoryPages};
mod run;
pub use run::{AgentRun, RunWait};

use crate::{Error, Result};
use aw_control::{
    AckNodeRequest, AckReceipt, ActivateHarnessRequest, AddInputsRequest, AgentAccessView,
    AgentPage, AgentRef, AgentTurns, AgentView, BinaryStreamPage, Call, CancelJobRequest,
    CancelReceipt, CloseAgentRequest, CreateAgentRequest, DeleteInputsRequest, DescribeRequest,
    DiffHarnessRequest, DiffHarnessResult, EditAgentRequest, EditInputRequest, GetAgentRequest,
    GetHarnessRequest, GetJobRequest, GetOperationRequest, HarnessActivationReceipt, HarnessPage,
    HarnessPrepareReceipt, HarnessRevision, HarnessRevisionRef, InputMutationReceipt,
    InputPlanView, InputSubmission, InputText, JobListPage, JobSnapshot, ListAgentAccessRequest,
    ListAgentsRequest, ListChildrenRequest, ListHarnessesRequest, ListInputsRequest,
    ListSandboxesRequest, ListTurnsRequest, OperationKey, OperationLookup, OperationReceipt,
    OperationRef, OperationView, Outcome, ProcessInput, ProjectRef, ReadInputRequest,
    ReadStreamRequest, Request, RequestId, Response, ResultValue, SandboxPage, SendInputsRequest,
    SendJobRequest, SendReceipt, SendTextRequest, SetAgentAccessRequest, SetAgentAdmissionRequest,
    StreamPage, StreamReadPage, SystemDescription, TurnChildren, TurnRef, MAX_REQUEST_BYTES,
    MAX_RESPONSE_BYTES,
};
use serde::Deserialize;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

type Transport<R, W> = (BufReader<R>, W);

struct ChildTurnInput {
    method: aw_control::Method,
    key: OperationKey,
    request_id: String,
}

/// A typed, ordered connection to an already selected durable stdio host.
///
/// This owns the supplied pipes, not the host process or its runtime. Dropping
/// the client detaches; it does not cancel accepted work. For process pipes,
/// continue to drain the process's stderr independently.
pub struct StdioClient<R, W> {
    transport: Option<Transport<R, W>>,
    description: SystemDescription,
    greeting: GreetingCapabilities,
    child_turn_input: Option<ChildTurnInput>,
    next_id: u64,
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> StdioClient<R, W> {
    /// Consume the existing v1 hello and negotiate the advertised control v2
    /// subset through a read-only `system.describe` call.
    ///
    /// The caller must establish trusted pipes to the intended host. No process
    /// is spawned, endpoint selected, or authority inferred by this constructor.
    pub async fn attach(reader: R, writer: W) -> Result<Self> {
        let mut transport = (BufReader::new(reader), writer);
        let (description, greeting) = tokio::time::timeout(HANDSHAKE_TIMEOUT, async {
            let bytes = read_line(&mut transport.0, MAX_RESPONSE_BYTES).await?;
            let greeting: Greeting = serde_json::from_slice(&bytes)
                .map_err(|_| Error::Protocol("invalid stdio owner greeting"))?;
            greeting.validate()?;
            let request = request(1, Call::SystemDescribe(DescribeRequest {}), None)?;
            let encoded = encode_request(&request)?;
            let response = exchange(&mut transport, &request, &encoded, MAX_RESPONSE_BYTES).await?;
            match decode(response)? {
                ResultValue::SystemDescribe(description) => {
                    description
                        .validate()
                        .map_err(|_| Error::Protocol("invalid control description"))?;
                    Ok((description, greeting.data.capabilities))
                }
                _ => Err(Error::Protocol("unexpected control description result")),
            }
        })
        .await
        .map_err(|_| Error::Timeout)??;
        Ok(Self {
            transport: Some(transport),
            description,
            greeting,
            child_turn_input: None,
            next_id: 2,
        })
    }

    /// Attach and compare the server-bound origin before exposing the client.
    ///
    /// This is a local comparison guard, never a caller-selected authority field.
    /// It is useful when explicitly recovering an operation on a new connection.
    /// The embedding application must independently authenticate the same host
    /// and stable principal. This guard alone proves neither caller authority
    /// nor that the connection reaches the same Store.
    pub async fn attach_to(reader: R, writer: W, expected_origin: &AgentRef) -> Result<Self> {
        let client = Self::attach(reader, writer).await?;
        if &client.description.origin_agent_ref != expected_origin {
            return Err(Error::Protocol("control owner origin changed"));
        }
        Ok(client)
    }

    /// The last validated description, retaining the initially bound origin.
    pub fn description(&self) -> &SystemDescription {
        &self.description
    }

    /// Whether the attached stdio host offers base64 pages and currently advertises Jobs reads.
    pub fn supports_binary_read(&self) -> bool {
        self.greeting.jobs_read_base64
            && self
                .description
                .capabilities
                .supports(aw_control::Method::JobsRead)
    }

    /// Whether jobs.list offers direct finite children. Older owners offered only this scope.
    pub fn supports_finite_list(&self) -> bool {
        self.greeting.jobs_list_finite.unwrap_or(
            !self.greeting.jobs_list_turns && self.greeting.jobs_list_child_turns.is_none(),
        ) && self
            .description
            .capabilities
            .supports(aw_control::Method::JobsList)
    }

    /// Whether the local socket offers the bound Agent's Turn timeline.
    pub fn supports_turn_timeline(&self) -> bool {
        self.greeting.jobs_list_turns
            && self
                .description
                .capabilities
                .supports(aw_control::Method::JobsList)
    }

    /// The private child whose Turn history this connection can page.
    pub fn selected_child_history_agent(&self) -> Option<&AgentRef> {
        self.greeting.jobs_list_child_turns.as_ref().filter(|_| {
            self.description
                .capabilities
                .supports(aw_control::Method::JobsList)
        })
    }

    /// Whether the local socket advertises conditional jobs.get on its bound Agent.
    pub fn supports_agent_observation(&self) -> bool {
        self.greeting.jobs_get_agent
            && self
                .description
                .capabilities
                .supports(aw_control::Method::JobsGet)
    }

    /// Whether the local socket advertises conditional jobs.get for exact Turns of its bound Agent.
    pub fn supports_turn_observation(&self) -> bool {
        self.greeting.jobs_turn_observation == Some(true)
            && self
                .description
                .capabilities
                .supports(aw_control::Method::JobsGet)
    }

    /// The private child this attachment can send to under its original parent.
    pub fn selected_child_agent(&self) -> Option<&AgentRef> {
        self.greeting.agents_send_child.as_ref().filter(|_| {
            self.description
                .capabilities
                .supports(aw_control::Method::AgentsSend)
        })
    }

    /// The one accepted send selected for explicit recovery on this child attachment.
    pub fn selected_child_resume_key(&self) -> Option<&OperationKey> {
        self.greeting
            .agents_resume_input
            .as_ref()
            .filter(|_| self.selected_child_agent().is_some())
    }

    /// The private child whose Agent snapshot this connection can read.
    pub fn observed_child_agent(&self) -> Option<&AgentRef> {
        self.greeting.jobs_child_agent.as_ref().filter(|_| {
            self.description
                .capabilities
                .supports(aw_control::Method::JobsGet)
        })
    }

    /// The private child selected for harness activation under its original parent.
    pub fn selected_harness_agent(&self) -> Option<&AgentRef> {
        self.greeting.harnesses_activate_child.as_ref().filter(|_| {
            self.description
                .capabilities
                .supports(aw_control::Method::HarnessesActivate)
        })
    }

    /// The exact child Turn selected on this attachment by its original operation keys.
    pub fn selected_child_turn(&self) -> Option<&TurnRef> {
        self.greeting.jobs_child_turn.as_ref().filter(|_| {
            self.description
                .capabilities
                .supports(aw_control::Method::JobsGet)
        })
    }

    /// The exact child Turn this connection can cancel through its original parent.
    pub fn selected_child_cancel_turn(&self) -> Option<&TurnRef> {
        self.greeting.jobs_cancel_child_turn.as_ref().filter(|_| {
            self.description
                .capabilities
                .supports(aw_control::Method::JobsCancel)
        })
    }

    // The owner proved admission for the keyed attachment. Compare the original receipt
    // to that selection. An Accepted Queue coordinate alone is provisional.
    fn confirm_child_turn(&self, child: &AgentRef, input: &InputSubmission) -> Result<&TurnRef> {
        Self::confirmed_input_turn(self.selected_child_turn(), child, input)
    }

    pub(super) fn confirmed_input_turn<'a>(
        selected: Option<&'a TurnRef>,
        child: &AgentRef,
        input: &InputSubmission,
    ) -> Result<&'a TurnRef> {
        selected
            .filter(|turn| {
                matches!(
                    input.state,
                    aw_control::QueueState::Accepted | aw_control::QueueState::Settled
                ) && turn.agent_ref() == child.as_str()
                    && input.turn_id == Some(turn.turn_id().into())
            })
            .ok_or(Error::Protocol(
                "selected child Turn differs from original Input",
            ))
    }

    #[cfg(target_os = "linux")]
    pub(super) fn bind_child_input(
        &mut self,
        method: aw_control::Method,
        key: &OperationKey,
        agent: &AgentRef,
        input: &InputSubmission,
    ) -> Result<()> {
        self.confirm_child_turn(agent, input)?;
        self.child_turn_input = Some(ChildTurnInput {
            method,
            key: key.clone(),
            request_id: input.request_id.clone(),
        });
        Ok(())
    }

    /// Whether this local owner accepts an initial task on a private child creation.
    pub fn supports_create_task(&self) -> bool {
        self.greeting.agents_create_task
            && self
                .description
                .capabilities
                .supports(aw_control::Method::AgentsCreate)
    }

    /// Whether this local owner accepts an exact initial harness revision for a private child.
    pub fn supports_create_harness(&self) -> bool {
        self.greeting.agents_create_harness
            && self
                .description
                .capabilities
                .supports(aw_control::Method::AgentsCreate)
    }

    /// Whether this attachment offers keyed cancellation of an exact Turn of its bound Agent.
    pub fn supports_turn_cancel(&self) -> bool {
        self.greeting.jobs_cancel_turn
            && self.supports_turn_observation()
            && self
                .description
                .capabilities
                .supports(aw_control::Method::JobsCancel)
    }

    /// Whether the local socket offers lifecycle observation for scoped standing directory watches.
    /// A cancel also needs the advertised `jobs.cancel` method and current authority on the watch.
    pub fn supports_watch_lifecycle(&self) -> bool {
        self.greeting.jobs_watch_lifecycle
            && self
                .description
                .capabilities
                .supports(aw_control::Method::JobsGet)
            && self
                .description
                .capabilities
                .supports(aw_control::Method::EventsRead)
    }

    /// Whether this attachment offers Job status for alarms issued by its original clock.
    pub fn supports_alarm_lifecycle(&self) -> bool {
        self.greeting.jobs_alarm_lifecycle
            && self
                .description
                .capabilities
                .supports(aw_control::Method::JobsGet)
    }

    /// Whether this attachment explicitly offers keyed cancellation of the issuing Agent's alarms.
    pub fn supports_alarm_cancel(&self) -> bool {
        self.greeting.jobs_cancel_alarm
            && self.supports_alarm_lifecycle()
            && self
                .description
                .capabilities
                .supports(aw_control::Method::JobsCancel)
    }

    /// Whether the host offers cancellation of finite Process and Graph roots on this attachment.
    /// Older greetings cannot distinguish finite cancellation from other `jobs.cancel` targets.
    pub fn supports_finite_cancel(&self) -> Option<bool> {
        self.greeting.jobs_cancel_finite.map(|finite| {
            finite
                && self
                    .description
                    .capabilities
                    .supports(aw_control::Method::JobsCancel)
        })
    }

    pub fn is_connected(&self) -> bool {
        self.transport.is_some()
    }

    /// Refresh capabilities without permitting the connection to change origin.
    pub async fn describe(&mut self) -> Result<SystemDescription> {
        match self
            .call(Call::SystemDescribe(DescribeRequest {}), None)
            .await?
        {
            ResultValue::SystemDescribe(description) => {
                if description.origin_agent_ref != self.description.origin_agent_ref {
                    self.transport = None;
                    return Err(Error::Protocol("control owner origin changed"));
                }
                self.description = description.clone();
                Ok(description)
            }
            _ => self.unexpected_result(),
        }
    }

    /// Read an Agent using the original host's current authorization.
    pub async fn get(&mut self, agent_ref: &AgentRef) -> Result<AgentView> {
        match self
            .call(
                Call::AgentsGet(GetAgentRequest {
                    agent_ref: agent_ref.clone(),
                }),
                None,
            )
            .await?
        {
            ResultValue::AgentsGet(agent) => Ok(agent),
            _ => self.unexpected_result(),
        }
    }

    /// Enumerate a bounded Project page through the original visibility rules.
    pub async fn list(&mut self, request: ListAgentsRequest) -> Result<AgentPage> {
        match self.call(Call::AgentsList(request), None).await? {
            ResultValue::AgentsList(page) => Ok(page),
            _ => self.unexpected_result(),
        }
    }

    /// Publish through original keyed construction custody and activate the
    /// original live owner. Success returns its published Agent view.
    ///
    /// An activation error can follow durable publication. Inspect `operation`
    /// with the same key before explicitly recovering; no automatic retry follows.
    pub async fn create(
        &mut self,
        operation_key: OperationKey,
        request: CreateAgentRequest,
    ) -> Result<AgentView> {
        let project = request
            .destination_project()
            .unwrap_or_else(|| self.description.origin_agent_ref.project_ref())
            .to_owned();
        match self
            .call(Call::AgentsCreate(request), Some(operation_key))
            .await?
        {
            ResultValue::AgentsCreate(agent) if agent.agent_ref.project_ref() == project => {
                Ok(agent)
            }
            ResultValue::AgentsCreate(_) => {
                self.transport = None;
                Err(Error::Protocol(
                    "created Agent differs from the bound destination Project",
                ))
            }
            _ => self.unexpected_result(),
        }
    }

    /// Change a title at an exact revision. This has no keyed replay receipt.
    /// A lost reply requires inspecting current state before a deliberate new CAS.
    pub async fn edit(&mut self, request: EditAgentRequest) -> Result<AgentView> {
        match self.call(Call::AgentsEdit(request), None).await? {
            ResultValue::AgentsEdit(agent) => Ok(agent),
            _ => self.unexpected_result(),
        }
    }

    /// Change admission at an exact revision; this does not cancel an active Turn.
    /// The returned value is current state, not an immutable mutation receipt.
    pub async fn admission(&mut self, request: SetAgentAdmissionRequest) -> Result<AgentView> {
        match self.call(Call::AgentsAdmission(request), None).await? {
            ResultValue::AgentsAdmission(agent) => Ok(agent),
            _ => self.unexpected_result(),
        }
    }

    /// Begin or continue closing an Agent at an exact public revision.
    ///
    /// The host must advertise close support. A successful response reports
    /// Closing or Closed; Closing does not prove that active work has settled.
    /// There is no keyed replay receipt. After a lost reply, inspect current
    /// state before deliberately choosing a fresh revision. The SDK never
    /// retries close automatically.
    pub async fn agents_close(&mut self, request: CloseAgentRequest) -> Result<AgentView> {
        match self.call(Call::AgentsClose(request), None).await? {
            ResultValue::AgentsClose(agent) => Ok(agent),
            _ => self.unexpected_result(),
        }
    }

    /// Read the current ACL; the original owner requires Manage authority.
    pub async fn access_list(&mut self, agent_ref: &AgentRef) -> Result<AgentAccessView> {
        match self
            .call(
                Call::AgentsAccessList(ListAgentAccessRequest {
                    agent_ref: agent_ref.clone(),
                }),
                None,
            )
            .await?
        {
            ResultValue::AgentsAccessList(access) => Ok(access),
            _ => self.unexpected_result(),
        }
    }

    /// Set or revoke a grant at an exact revision, without a keyed replay receipt.
    pub async fn access_set(&mut self, request: SetAgentAccessRequest) -> Result<AgentView> {
        match self.call(Call::AgentsAccessSet(request), None).await? {
            ResultValue::AgentsAccessSet(agent) => Ok(agent),
            _ => self.unexpected_result(),
        }
    }

    /// List current ordered Input metadata without reading staged text bodies.
    /// The returned revision belongs to this Input plan, independently of Agent state.
    pub async fn inputs_list(&mut self, agent_ref: &AgentRef) -> Result<InputPlanView> {
        match self
            .call(
                Call::InputsList(ListInputsRequest {
                    agent_ref: agent_ref.clone(),
                }),
                None,
            )
            .await?
        {
            ResultValue::InputsList(plan) => Ok(plan),
            _ => self.unexpected_result(),
        }
    }

    /// Read one bounded UTF-8 text chunk at an exact Input-plan revision.
    /// Continue with next_offset and the same revision; a conflict requires a
    /// fresh plan inspection. The SDK neither assembles nor retries chunks.
    pub async fn inputs_read(&mut self, request: ReadInputRequest) -> Result<InputText> {
        match self.call(Call::InputsRead(request), None).await? {
            ResultValue::InputsRead(text) => Ok(text),
            _ => self.unexpected_result(),
        }
    }

    /// Add staged Inputs using the original keyed mutation owner.
    /// The receipt identifies the created items and original resulting revision.
    pub async fn inputs_add(
        &mut self,
        operation_key: OperationKey,
        request: AddInputsRequest,
    ) -> Result<InputMutationReceipt> {
        self.input_mutation(operation_key, Call::InputsAdd(request))
            .await
    }

    /// Edit or reorder one staged Input at an exact Input-plan revision.
    pub async fn inputs_edit(
        &mut self,
        operation_key: OperationKey,
        request: EditInputRequest,
    ) -> Result<InputMutationReceipt> {
        self.input_mutation(operation_key, Call::InputsEdit(request))
            .await
    }

    /// Delete the exact selected staged Inputs, retaining their mutation receipt.
    pub async fn inputs_delete(
        &mut self,
        operation_key: OperationKey,
        request: DeleteInputsRequest,
    ) -> Result<InputMutationReceipt> {
        self.input_mutation(operation_key, Call::InputsDelete(request))
            .await
    }

    /// Publish selected staged Inputs through the original live and durable owners.
    /// Omitted IDs select the whole plan at expected_revision. Applied acknowledges
    /// publication, independently of Turn completion or control settlement.
    pub async fn inputs_send(
        &mut self,
        operation_key: OperationKey,
        request: SendInputsRequest,
    ) -> Result<InputMutationReceipt> {
        self.input_mutation(operation_key, Call::InputsSend(request))
            .await
    }

    async fn input_mutation(
        &mut self,
        operation_key: OperationKey,
        call: Call,
    ) -> Result<InputMutationReceipt> {
        // call() validates the exact method, Agent, revision and original IDs.
        match self.call(call, Some(operation_key)).await? {
            ResultValue::InputsAdd(receipt)
            | ResultValue::InputsEdit(receipt)
            | ResultValue::InputsDelete(receipt)
            | ResultValue::InputsSend(receipt) => Ok(receipt),
            _ => self.unexpected_result(),
        }
    }

    /// Activate a compatible candidate through the owner's configured native
    /// installer. After uncertainty, inspect this original key; no retry or
    /// fallback is automatic. Existing admitted work remains under its owner.
    pub async fn harnesses_activate(
        &mut self,
        operation_key: OperationKey,
        request: ActivateHarnessRequest,
    ) -> Result<HarnessActivationReceipt> {
        match self
            .call(Call::HarnessesActivate(request), Some(operation_key))
            .await?
        {
            ResultValue::HarnessesActivate(receipt) => Ok(receipt),
            _ => self.unexpected_result(),
        }
    }

    /// Record a scoped immutable candidate without resolving or invoking code.
    /// A lost response is recovered through the original operation key.
    pub async fn harnesses_prepare(
        &mut self,
        operation_key: OperationKey,
        request: impl Into<aw_control::HarnessSpec>,
    ) -> Result<HarnessPrepareReceipt> {
        match self
            .call(Call::from(request.into()), Some(operation_key))
            .await?
        {
            ResultValue::HarnessesPrepare(receipt) => Ok(receipt),
            _ => self.unexpected_result(),
        }
    }

    /// List the caller's candidate metadata for one Agent (default: the bound origin).
    /// Continue with `next_after` and the same scope. This does not read definitions.
    pub async fn harnesses_list(&mut self, request: ListHarnessesRequest) -> Result<HarnessPage> {
        match self.call(Call::HarnessesList(request), None).await? {
            ResultValue::HarnessesList(page) => Ok(page),
            _ => self.unexpected_result(),
        }
    }

    /// Read an exact immutable candidate under current owner authorization.
    pub async fn harnesses_get(
        &mut self,
        revision: &HarnessRevisionRef,
    ) -> Result<HarnessRevision> {
        match self
            .call(
                Call::HarnessesGet(GetHarnessRequest {
                    revision: revision.clone(),
                }),
                None,
            )
            .await?
        {
            ResultValue::HarnessesGet(revision) => Ok(*revision),
            _ => self.unexpected_result(),
        }
    }

    /// Compare two exact candidates without changing either revision.
    pub async fn harnesses_diff(
        &mut self,
        request: DiffHarnessRequest,
    ) -> Result<DiffHarnessResult> {
        match self.call(Call::HarnessesDiff(request), None).await? {
            ResultValue::HarnessesDiff(diff) => Ok(diff),
            _ => self.unexpected_result(),
        }
    }

    /// Submit text through the original live owner and durable Queue.
    ///
    /// `operation_key` identifies semantic intent independently of connection
    /// request IDs. Pending acceptance does not promise that a Turn has started.
    pub async fn send(
        &mut self,
        operation_key: OperationKey,
        request: SendTextRequest,
    ) -> Result<InputSubmission> {
        if self.selected_child_resume_key().is_some_and(|key| {
            key != &operation_key || self.selected_child_agent() != Some(&request.agent_ref)
        }) {
            return Err(Error::Protocol(
                "send differs from this child recovery selection",
            ));
        }
        match self
            .call(Call::AgentsSend(request), Some(operation_key))
            .await?
        {
            ResultValue::AgentsSend(submission) => Ok(submission),
            _ => self.unexpected_result(),
        }
    }

    /// Register a one-shot alarm. Its issued Job can be read or cancelled.
    pub async fn alarm(
        &mut self,
        key: OperationKey,
        request: aw_control::sources::AlarmRequest,
    ) -> Result<aw_control::sources::SourceJobRegistration> {
        match self.call(Call::Alarm(request), Some(key)).await? {
            ResultValue::Alarm(job) => Ok(job),
            _ => self.unexpected_result(),
        }
    }

    /// Register a file predicate or a directory change stream under the bound read grant.
    /// For a stream, pass the receipt’s subject and initial checkpoint to `events_read`.
    pub async fn fs_watch(
        &mut self,
        key: OperationKey,
        request: aw_control::sources::WatchFileRequest,
    ) -> Result<aw_control::sources::SourceJobRegistration> {
        match self.call(Call::FsWatch(request), Some(key)).await? {
            ResultValue::FsWatch(job) => Ok(job),
            _ => self.unexpected_result(),
        }
    }

    /// Read one page of direct published Jobs under an exact Turn. An empty
    /// page can still carry a continuation. Finish when `next_cursor` is None.
    pub async fn jobs_list(&mut self, request: ListChildrenRequest) -> Result<TurnChildren> {
        if !self.supports_finite_list() {
            return Err(Error::Protocol(
                "owner does not advertise finite Job listing",
            ));
        }
        match self.call(Call::JobsList(request), None).await? {
            ResultValue::JobsList(JobListPage::Children(page)) => Ok(page),
            _ => self.unexpected_result(),
        }
    }

    /// Read a bounded page of Turn refs in the original Agent timeline.
    pub async fn jobs_list_turns(&mut self, request: ListTurnsRequest) -> Result<AgentTurns> {
        if let Some(child) = self.selected_child_history_agent() {
            if child != &request.agent {
                return Err(Error::Protocol("Turn history requires the selected child"));
            }
        } else if !self.supports_turn_timeline() {
            return Err(Error::Protocol(
                "owner does not advertise Agent Turn history",
            ));
        }
        match self.call(Call::JobsListTurns(request), None).await? {
            ResultValue::JobsList(JobListPage::Turns(page)) => Ok(page),
            _ => self.unexpected_result(),
        }
    }

    /// Inspect an Agent, Turn, durable source, or live finite Job and optionally compare a prior snapshot.
    /// A bounded wait may coalesce intermediate changes. Use events_read for history.
    pub async fn jobs_get(&mut self, request: impl Into<GetJobRequest>) -> Result<JobSnapshot> {
        match self.call(Call::JobsGet(request.into()), None).await? {
            ResultValue::JobsGet(snapshot) => Ok(snapshot),
            _ => self.unexpected_result(),
        }
    }

    /// Read one UTF-8 page of a Process or a Graph node's named stream.
    /// Offsets and limits count bytes. A null next offset reaches the retained
    /// end; an active writer may append more. Reads do not acknowledge output.
    pub async fn jobs_read(&mut self, request: ReadStreamRequest) -> Result<StreamPage> {
        self.stream_page(Call::JobsRead(request)).await
    }

    /// Enroll this authenticated consumer on a node stream and deliver a contiguous UTF-8 page.
    /// Repeat the same absolute offset after a lost reply. Acknowledgement is explicit.
    pub async fn jobs_read_for_ack(&mut self, request: ReadStreamRequest) -> Result<StreamPage> {
        self.stream_page(Call::JobsReadDelivery(request)).await
    }

    async fn stream_page(&mut self, call: Call) -> Result<StreamPage> {
        match self.call(call, None).await? {
            ResultValue::JobsRead(StreamReadPage::Text(page)) => Ok(page),
            _ => self.unexpected_result(),
        }
    }

    /// Read arbitrary bytes from a retained Process or Graph node stream at an absolute offset.
    /// The wire uses base64. The returned page contains the decoded bytes.
    pub async fn jobs_read_binary(
        &mut self,
        request: ReadStreamRequest,
    ) -> Result<BinaryStreamPage> {
        self.binary_stream_page(request, false).await
    }

    /// Deliver a contiguous range of raw bytes to this authenticated consumer on one exact node.
    /// ACK uses the exclusive raw byte offset, independently of the wire encoding.
    pub async fn jobs_read_binary_for_ack(
        &mut self,
        request: ReadStreamRequest,
    ) -> Result<BinaryStreamPage> {
        self.binary_stream_page(request, true).await
    }

    async fn binary_stream_page(
        &mut self,
        request: ReadStreamRequest,
        for_ack: bool,
    ) -> Result<BinaryStreamPage> {
        match self
            .call(Call::JobsReadBinary { request, for_ack }, None)
            .await?
        {
            ResultValue::JobsRead(StreamReadPage::Binary(page)) => Ok(page),
            _ => self.unexpected_result(),
        }
    }

    /// Acknowledge this consumer's delivered prefix or finish its terminal node streams.
    pub async fn jobs_ack(
        &mut self,
        key: OperationKey,
        request: AckNodeRequest,
    ) -> Result<OperationReceipt<AckReceipt>> {
        match self.call(Call::JobsAck(request), Some(key)).await? {
            ResultValue::JobsAck(receipt) => Ok(*receipt),
            _ => self.unexpected_result(),
        }
    }

    /// Write text or EOF to an open Process or Graph node. A lost response can be
    /// recovered with the same operation key at the original bound Agent.
    pub async fn jobs_send(
        &mut self,
        operation_key: OperationKey,
        request: SendJobRequest,
    ) -> Result<OperationReceipt<SendReceipt>> {
        match self
            .call(Call::JobsSend(request), Some(operation_key))
            .await?
        {
            ResultValue::JobsSend(receipt) => Ok(*receipt),
            _ => self.unexpected_result(),
        }
    }

    /// Request cancellation of an exact Turn, a durable source, or a listed finite Job root.
    ///
    /// Recover a lost response with `operation` on the same origin. Applied
    /// acknowledges the control request. Observe settlement with `jobs_get`.
    pub async fn jobs_cancel(
        &mut self,
        operation_key: OperationKey,
        request: CancelJobRequest,
    ) -> Result<CancelReceipt> {
        match self
            .call(Call::JobsCancel(request), Some(operation_key))
            .await?
        {
            ResultValue::JobsCancel(receipt) => Ok(receipt),
            _ => self.unexpected_result(),
        }
    }

    /// Inspect logical Sandboxes only in the attached origin's Project. A full
    /// page's continuation is exclusive; the next authorized page may be empty.
    pub async fn sandboxes_list(&mut self, request: ListSandboxesRequest) -> Result<SandboxPage> {
        let project = ProjectRef::new(self.description.origin_agent_ref.project_ref())
            .map_err(|_| Error::Protocol("invalid bound Project"))?;
        request
            .validate_for(&project)
            .map_err(|_| Error::Protocol("invalid Sandbox list range or Project"))?;
        match self.call(Call::SandboxesList(request), None).await? {
            ResultValue::SandboxesList(page) => Ok(page),
            _ => self.unexpected_result(),
        }
    }

    /// Observe original keyed mutation custody without submitting or replaying it.
    ///
    /// A missing locator is a snapshot at this owner, not proof that a lost
    /// request had no effects. No automatic retry follows either lookup result.
    pub async fn operation(&mut self, operation_key: &OperationKey) -> Result<OperationLookup> {
        match self
            .call(
                Call::OperationsGet(GetOperationRequest {
                    operation_key: operation_key.clone(),
                }),
                None,
            )
            .await?
        {
            ResultValue::OperationsGet(operation) => Ok(operation),
            _ => self.unexpected_result(),
        }
    }

    /// Bind a caller-selected key to this connection's origin without contacting the host.
    /// Record the ref before a write to support recovery if its reply is lost.
    pub fn operation_ref(&self, key: &OperationKey) -> OperationRef {
        OperationRef {
            origin_agent_ref: self.description.origin_agent_ref.clone(),
            operation_key: key.clone(),
        }
    }

    /// Read the original domain receipt using exactly one `operations.get`, never a mutation.
    /// A ref is portable only back to the same authenticated host and stable principal;
    /// this client checks the bound origin, not the identity of the supplied pipes.
    pub async fn operation_receipt(
        &mut self,
        reference: &OperationRef,
    ) -> Result<Option<OperationReceipt<OperationView>>> {
        reference
            .validate_origin(&self.description.origin_agent_ref)
            .map_err(|_| Error::Protocol("operation ref differs from bound origin"))?;
        self.operation(&reference.operation_key)
            .await?
            .into_receipt(&self.description.origin_agent_ref, reference)
            .map_err(|_| Error::Protocol("invalid original operation receipt"))
    }

    /// Read a bounded page of Event markers. Retry a lost page from the saved checkpoint.
    /// Persist its successor together with the local changes made from the page.
    pub async fn events_read(
        &mut self,
        request: aw_control::events::ReadEventsRequest,
    ) -> Result<aw_control::events::EventReadResult> {
        match self.call(Call::EventsRead(request), None).await? {
            ResultValue::EventsRead(page) => Ok(page),
            _ => self.unexpected_result(),
        }
    }

    /// Configure future Event delivery. Recover an uncertain reply using its original key.
    pub async fn events_subscribe(
        &mut self,
        key: OperationKey,
        request: aw_control::events::SubscribeEventsRequest,
    ) -> Result<OperationReceipt<aw_control::events::SubscriptionUpdate>> {
        match self.call(Call::EventsSubscribe(request), Some(key)).await? {
            ResultValue::EventsSubscribe(receipt) => Ok(*receipt),
            _ => self.unexpected_result(),
        }
    }

    /// Publish a custom marker under the target Agent's current authority.
    pub async fn events_publish(
        &mut self,
        key: OperationKey,
        request: aw_control::events::PublishEventRequest,
    ) -> Result<OperationReceipt<aw_control::events::EventPublication>> {
        match self.call(Call::EventsPublish(request), Some(key)).await? {
            ResultValue::EventsPublish(receipt) => Ok(*receipt),
            _ => self.unexpected_result(),
        }
    }

    async fn call(
        &mut self,
        call: Call,
        operation_key: Option<OperationKey>,
    ) -> Result<ResultValue> {
        if let Some((_, encoding, for_ack)) = call.stream_read() {
            if encoding == aw_control::StreamEncoding::Base64 && !self.supports_binary_read() {
                return Err(Error::Protocol(
                    "owner does not advertise binary stream reads",
                ));
            }
            if for_ack
                && !self
                    .description
                    .capabilities
                    .supports(aw_control::Method::JobsAck)
            {
                return Err(Error::Protocol(
                    "owner does not advertise finite output ACK",
                ));
            }
        }
        if !self.description.capabilities.supports(call.method()) {
            return Err(Error::Protocol(
                "owner does not advertise this control method",
            ));
        }
        if operation_key.as_ref().is_some_and(|key| {
            key.as_str().len() > self.description.limits.operation_key_bytes as usize
        }) || matches!(&call, Call::OperationsGet(request)
            if request.operation_key.as_str().len() > self.description.limits.operation_key_bytes as usize)
            || matches!(&call, Call::JobsSend(SendJobRequest::Process { input: ProcessInput::Text { text }, .. })
                if text.len() > self.description.limits.text_bytes as usize)
            || matches!(&call, Call::AgentsSend(request)
            if request.text.len() > self.description.limits.text_bytes as usize)
            || matches!(&call, Call::AgentsCreate(request)
            if request.task.as_ref().is_some_and(|task| task.len() > self.description.limits.text_bytes as usize))
            || matches!(&call, Call::InputsAdd(request)
            if request.items.iter().any(|item| item.text.len() > self.description.limits.text_bytes as usize))
            || matches!(&call, Call::InputsEdit(request)
            if request.edit.text.as_ref().is_some_and(|text| text.len() > self.description.limits.text_bytes as usize))
        {
            return Err(Error::Protocol("control request exceeds advertised limit"));
        }
        let id = self.next_id;
        let next_id = id
            .checked_add(1)
            .ok_or(Error::Protocol("control request sequence exhausted"))?;
        let request = request(id, call, operation_key)?;
        let timeout = match &request.call {
            Call::EventsRead(read) => {
                REQUEST_TIMEOUT + Duration::from_millis(u64::from(read.wait_ms))
            }
            Call::JobsGet(watch) => {
                REQUEST_TIMEOUT + Duration::from_millis(u64::from(watch.wait_ms))
            }
            _ => REQUEST_TIMEOUT,
        };
        // Validate and bound local input before changing connection state.
        let encoded = encode_request(&request)?;
        if encoded.len() > self.description.limits.request_bytes as usize {
            return Err(Error::Protocol(
                "control request exceeds advertised frame limit",
            ));
        }
        let mut transport = self.transport.take().ok_or(Error::Closed)?;
        self.next_id = next_id;
        // Taking both pipes before awaiting makes cancellation close the stream,
        // including a partially written request or a partly consumed response.
        let response = tokio::time::timeout(
            timeout,
            exchange(
                &mut transport,
                &request,
                &encoded,
                self.description.limits.response_bytes as usize,
            ),
        )
        .await
        .map_err(|_| Error::Timeout)??;
        // Only the attached connection knows the bound origin. Exact get/fork
        // can read another authorized Agent's revision; a prepare receipt cannot.
        let origin = &self.description.origin_agent_ref;
        let scope_matches = match (&request.call, &response.outcome) {
            (_, Outcome::Result(ResultValue::JobsAck(receipt))) => {
                &receipt.operation_ref.origin_agent_ref == origin
            }
            (_, Outcome::Result(ResultValue::JobsSend(receipt))) => {
                &receipt.operation_ref.origin_agent_ref == origin
            }
            (_, Outcome::Result(ResultValue::EventsSubscribe(receipt))) => {
                &receipt.operation_ref.origin_agent_ref == origin
            }
            (_, Outcome::Result(ResultValue::EventsPublish(receipt))) => {
                &receipt.operation_ref.origin_agent_ref == origin
            }
            (_, Outcome::Result(ResultValue::SandboxesList(page)))
                if page.project.as_str() != origin.project_ref() =>
            {
                return Err(Error::Protocol(
                    "Sandbox page differs from the bound Project",
                ));
            }
            (Call::HarnessesList(list), Outcome::Result(ResultValue::HarnessesList(page))) => {
                &page.scope_agent_ref == list.scope_agent_ref.as_ref().unwrap_or(origin)
                    && page.scope_agent_ref.project_ref() == origin.project_ref()
            }
            (_, Outcome::Result(ResultValue::HarnessesPrepare(receipt))) => {
                &receipt.scope_agent_ref == origin
            }
            (_, Outcome::Result(ResultValue::OperationsGet(lookup))) => match &lookup.operation {
                Some(OperationView::HarnessesPrepare(receipt)) => {
                    &receipt.scope_agent_ref == origin
                }
                Some(view) => view
                    .operation_ref()
                    .is_none_or(|r| &r.origin_agent_ref == origin),
                _ => true,
            },
            _ => true,
        };
        if !scope_matches {
            return Err(Error::Protocol(
                "control response differs from the bound scope",
            ));
        }
        // A validated application error is a complete response and does not
        // poison the connection. No automatic replay follows any error.
        self.transport = Some(transport);
        decode(response)
    }

    fn unexpected_result<T>(&mut self) -> Result<T> {
        self.transport = None;
        Err(Error::Protocol("unexpected control result type"))
    }
}

fn request(id: u64, call: Call, operation_key: Option<OperationKey>) -> Result<Request> {
    let id = RequestId::new(format!("control-{id}"))
        .map_err(|_| Error::Protocol("invalid control request ID"))?;
    Request::new(id, call, operation_key).map_err(|_| Error::Protocol("invalid control request"))
}

fn encode_request(request: &Request) -> Result<Vec<u8>> {
    request
        .validate()
        .map_err(|_| Error::Protocol("invalid control request"))?;
    let mut bytes = serde_json::to_vec(request)
        .map_err(|_| Error::Protocol("control request encoding failed"))?;
    // The stdio line ceiling includes its required newline delimiter.
    if bytes.len() >= MAX_REQUEST_BYTES {
        return Err(Error::Protocol("control request exceeds frame limit"));
    }
    bytes.push(b'\n');
    Ok(bytes)
}

async fn exchange<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    transport: &mut Transport<R, W>,
    request: &Request,
    encoded: &[u8],
    response_limit: usize,
) -> Result<Response> {
    transport.1.write_all(encoded).await?;
    transport.1.flush().await?;
    let bytes = read_line(&mut transport.0, response_limit).await?;
    let response = aw_control::decode_response(&bytes)
        .map_err(|_| Error::Protocol("invalid control response"))?;
    response
        .validate_for(request)
        .map_err(|_| Error::Protocol("unexpected control response"))?;
    Ok(response)
}

fn decode(response: Response) -> Result<ResultValue> {
    match response.outcome {
        Outcome::Result(value) => Ok(value),
        Outcome::Error(error) => Err(Error::Control(error)),
    }
}

/// Read one bounded line without allocating an oversized frame. Bytes after its
/// newline stay in the buffered reader for the next response.
async fn read_line<R: AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
    limit: usize,
) -> Result<Vec<u8>> {
    let mut line = Vec::new();
    loop {
        let bytes = reader.fill_buf().await?;
        if bytes.is_empty() {
            return if line.is_empty() {
                Err(Error::Closed)
            } else {
                Err(Error::Protocol("truncated control frame"))
            };
        }
        let end = bytes.iter().position(|byte| *byte == b'\n');
        let count = end.unwrap_or(bytes.len());
        // Keep one byte for this line's required newline, even when it has
        // not arrived in the current buffered chunk yet.
        if count >= limit.saturating_sub(line.len()) {
            return Err(Error::Protocol("control response exceeds frame limit"));
        }
        line.extend_from_slice(&bytes[..count]);
        reader.consume(count + usize::from(end.is_some()));
        if end.is_some() {
            return Ok(line);
        }
    }
}

// The legacy greeting remains extensible; only the fields necessary to identify
// this existing framing and opt-in control capability are consumed here.
#[derive(Deserialize)]
struct Greeting {
    v: u8,
    seq: u64,
    #[serde(rename = "type")]
    kind: String,
    id: Option<String>,
    data: GreetingData,
}

#[derive(Deserialize)]
struct GreetingData {
    protocol: String,
    version: u8,
    transport: String,
    capabilities: GreetingCapabilities,
}

// An omitted scope uses legacy method discovery. A present scope must be a boolean.
fn advertised_bool<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<bool>, D::Error> {
    bool::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
struct GreetingCapabilities {
    #[serde(default)]
    control_v2: bool,
    #[serde(default)]
    jobs_read_base64: bool,
    #[serde(default)]
    jobs_watch_lifecycle: bool,
    #[serde(default)]
    jobs_list_turns: bool,
    jobs_list_child_turns: Option<AgentRef>,
    jobs_list_finite: Option<bool>,
    #[serde(default)]
    jobs_get_agent: bool,
    #[serde(default, deserialize_with = "advertised_bool")]
    jobs_turn_observation: Option<bool>,
    jobs_child_turn: Option<TurnRef>,
    jobs_cancel_child_turn: Option<TurnRef>,
    jobs_child_agent: Option<AgentRef>,
    agents_send_child: Option<AgentRef>,
    agents_resume_input: Option<OperationKey>,
    harnesses_activate_child: Option<AgentRef>,
    #[serde(default)]
    agents_create_task: bool,
    #[serde(default)]
    agents_create_harness: bool,
    #[serde(default)]
    jobs_cancel_turn: bool,
    #[serde(default)]
    jobs_alarm_lifecycle: bool,
    #[serde(default)]
    jobs_cancel_alarm: bool,
    jobs_cancel_finite: Option<bool>,
}

impl Greeting {
    fn validate(&self) -> Result<()> {
        if self.v != 1
            || self.seq != 1
            || self.kind != "hello"
            || self.id.is_some()
            || self.data.protocol != "aw.rpc"
            || self.data.version != 1
            || self.data.transport != "stdio"
        {
            return Err(Error::Protocol("unexpected stdio owner greeting"));
        }
        if !self.data.capabilities.control_v2 {
            return Err(Error::Protocol("owner does not advertise control v2"));
        }
        Ok(())
    }
}
