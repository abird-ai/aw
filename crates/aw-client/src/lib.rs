//! Owner-client SDK. No provider, agent engine, SQLite or HTTP dependency.
//! Unix attachment uses same-UID Linux IPC. Typed control v2 uses trusted host
//! stdio pipes or an explicitly upgraded local owner connection.
pub mod control;
pub use aw_control as contracts;
pub use aw_control::{
    ActivationRequest, AgentSpec, ComponentRepin, DeriveHarnessRequest, HarnessChanges,
    HarnessDefinition, HarnessSpec,
};
pub use control::{AgentCreation, AgentRun, Candidate, RunWait, StdioClient};
pub mod framing;
pub mod local;
pub mod protocol;
pub use protocol::{
    AccountChoice, Command, Hello, Packet, PromptInput, Receipt, SavedPromptLocator, Snapshot,
};
use protocol::{Request, Response, MAX_REQUEST_BYTES, MAX_RESPONSE_BYTES, VERSION};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::{path::Path, time::Duration};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("local transport I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("owner protocol: {0}")]
    Protocol(&'static str),
    #[error("local endpoint: {0}")]
    Local(&'static str),
    #[error("owner rejected request ({code}): {message}")]
    Rejected { code: u16, message: String },
    #[error(transparent)]
    Control(aw_control::ControlError),
    /// A send receipt was observed before a later read failed. Resume by its original ref.
    #[error("could not finish observing the original submission: {source}")]
    RunObservation {
        run: Box<AgentRun>,
        source: Box<Error>,
    },
    /// The owner returned the created Agent before the construction receipt could be read.
    #[error("could not confirm the original Agent creation receipt: {source}")]
    CreateObservation {
        operation_ref: Box<aw_control::OperationRef>,
        agent: Box<aw_control::AgentView>,
        source: Box<Error>,
    },
    #[error("owner connection timed out; outcome may be unknown, do not automatically replay")]
    Timeout,
    #[error("owner connection closed; outcome may be unknown, do not automatically replay")]
    Closed,
    #[error("local owner attachment is supported on Linux only")]
    Unsupported,
}
pub type Result<T> = std::result::Result<T, Error>;
pub fn request_id() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| Error::Local("OS randomness unavailable"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Typed Control connection to an authenticated Linux owner socket.
#[cfg(target_os = "linux")]
pub type LocalControlClient =
    StdioClient<tokio::net::unix::OwnedReadHalf, tokio::net::unix::OwnedWriteHalf>;

/// One ordered connection. Mutating-call cancellation/error poisons the socket,
/// never retries it. Follow reads retain decoder state across cancelled polls.
#[cfg(target_os = "linux")]
pub struct Client {
    stream: Option<tokio::net::UnixStream>,
    reader: framing::Reader,
    next_id: u64,
    hello: Hello,
    following: Option<Follow>,
    timeout: Duration,
}
#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
struct Follow {
    request_id: u64,
    saved_run: Option<u64>,
}
#[cfg(target_os = "linux")]
impl Client {
    pub async fn connect(path: &Path) -> Result<Self> {
        let uid = local::effective_uid()?;
        let before = local::socket_identity(path, uid)?;
        let mut stream = tokio::time::timeout(
            Duration::from_secs(10),
            tokio::net::UnixStream::connect(path),
        )
        .await
        .map_err(|_| Error::Timeout)??;
        if stream.peer_cred()?.uid() != uid || local::socket_identity(path, uid)? != before {
            return Err(Error::Local(
                "owner peer or socket changed during connection",
            ));
        }
        let request = Request {
            version: VERSION,
            id: 1,
            expected_instance: None,
            command: Command::Hello,
        };
        let mut reader = framing::Reader::new();
        let reply = tokio::time::timeout(Duration::from_secs(10), async {
            framing::write(&mut stream, &request, MAX_REQUEST_BYTES).await?;
            reader
                .next::<_, Response>(&mut stream, MAX_RESPONSE_BYTES)
                .await?
                .ok_or(Error::Closed)
        })
        .await
        .map_err(|_| Error::Timeout)??;
        validate_response(&reply, 1)?;
        let hello: Hello = decode_result(reply.packet)?;
        if hello.protocol != VERSION
            || hello.owner_uid != uid
            || hello.principal != format!("unix:{uid}")
            || hello.instance.len() != 64
            || !hello.instance.bytes().all(|b| b.is_ascii_hexdigit())
            || hello.package_version.is_empty()
            || hello.package_version.len() > 128
            || hello.package_version.chars().any(char::is_control)
            || hello.inference_location.len() > 512
            || hello.inference_location.chars().any(char::is_control)
            || hello.capabilities.len() > 32
            || hello.extensions.len() > 32
            || hello
                .capabilities
                .iter()
                .chain(&hello.extensions)
                .any(|c| c.is_empty() || c.len() > 128 || c.chars().any(char::is_control))
        {
            return Err(Error::Protocol("invalid or oversized owner handshake"));
        }
        Ok(Self {
            stream: Some(stream),
            reader,
            next_id: 2,
            hello,
            following: None,
            timeout: Duration::from_secs(30),
        })
    }
    pub fn hello(&self) -> &Hello {
        &self.hello
    }
    pub fn is_connected(&self) -> bool {
        self.stream.is_some()
    }
    /// Inspect the current Control origin without selecting a Session or reading its history.
    pub async fn control_origin(&mut self) -> Result<contracts::AgentRef> {
        let binding: protocol::ControlAttachment = self.call(Command::ControlOrigin).await?;
        Ok(binding.origin)
    }

    /// Consume an authenticated local connection and negotiate typed Control with the same owner.
    pub async fn into_control(self, origin: &contracts::AgentRef) -> Result<LocalControlClient> {
        let (reader, writer) = self.into_control_stream(origin).await?.into_split();
        StdioClient::attach_to(reader, writer, origin).await
    }

    /// Attach to the original parent and select its child's admitted initial Turn.
    /// Before the owner can prove admission, observe the Queue receipt with `operations.get`.
    pub async fn into_control_for_creation(
        self,
        origin: &contracts::AgentRef,
        key: &contracts::OperationKey,
    ) -> Result<LocalControlClient> {
        if !self
            .hello
            .capabilities
            .iter()
            .any(|c| c == protocol::CONTROL_CHILD_TURN)
        {
            return Err(Error::Protocol(
                "local owner does not offer child Turn observation",
            ));
        }
        let command = Command::AttachChildTurn {
            origin: origin.clone(),
            creation_key: key.clone(),
        };
        let (reader, writer) = self.upgrade_stream(origin, command).await?.into_split();
        let mut client = StdioClient::attach_to(reader, writer, origin).await?;
        let operation = client.operation_ref(key);
        let creation = client
            .agents()
            .recover_create(&operation)
            .await?
            .ok_or(Error::Protocol("original creation receipt unavailable"))?;
        let child = creation
            .receipt
            .agent_ref
            .as_ref()
            .filter(|child| *child != origin)
            .ok_or(Error::Protocol("original creation did not publish a child"))?;
        let input = creation
            .receipt
            .initial_input
            .as_ref()
            .ok_or(Error::Protocol("original initial Input unavailable"))?;
        client.bind_child_input(contracts::Method::AgentsCreate, key, child, input)?;
        Ok(client)
    }

    /// Select a private child under its original parent. Omit `send_key` to send a
    /// new Input, or supply its original send key to observe its admitted Turn.
    pub async fn into_control_for_child(
        self,
        origin: &contracts::AgentRef,
        creation_key: &contracts::OperationKey,
        send_key: Option<&contracts::OperationKey>,
    ) -> Result<LocalControlClient> {
        let capability = if send_key.is_some() {
            protocol::CONTROL_CHILD_SEND_TURN
        } else {
            protocol::CONTROL_CHILD_SEND
        };
        let command = Command::AttachChild {
            origin: origin.clone(),
            creation_key: creation_key.clone(),
            send_key: send_key.cloned(),
        };
        let (mut client, child, _) = self
            .attach_published_child(origin, creation_key, capability, command)
            .await?;
        if let Some(key) = send_key {
            let input = Self::child_send_input(&mut client, &child, key).await?;
            client.bind_child_input(contracts::Method::AgentsSend, key, &child, &input)?;
        } else if client.selected_child_agent() != Some(&child)
            || client.selected_child_resume_key().is_some()
        {
            return Err(Error::Protocol(
                "child send selection differs from the original request",
            ));
        }
        Ok(client)
    }

    /// Select an accepted follow-up on an existing child. Attachment only reads its receipts.
    /// Call `send` with the saved key and request to drive the original pending Input.
    pub async fn into_control_for_child_resume(
        self,
        origin: &contracts::AgentRef,
        creation_key: &contracts::OperationKey,
        send_key: &contracts::OperationKey,
    ) -> Result<LocalControlClient> {
        let command = Command::AttachChildResume {
            origin: origin.clone(),
            creation_key: creation_key.clone(),
            send_key: send_key.clone(),
        };
        let (mut client, child, _) = self
            .attach_published_child(
                origin,
                creation_key,
                protocol::CONTROL_CHILD_RESUME,
                command,
            )
            .await?;
        if client.selected_child_agent() != Some(&child)
            || client.selected_child_resume_key() != Some(send_key)
        {
            return Err(Error::Protocol(
                "child recovery selection differs from the original request",
            ));
        }
        Self::child_send_input(&mut client, &child, send_key).await?;
        Ok(client)
    }

    /// Select one admitted private child Turn for keyed cancellation. Supply the original
    /// send key for a follow-up Input, or omit it for the creation's initial Input.
    /// Save the cancellation key separately for receipt recovery through the parent.
    pub async fn into_control_for_child_cancel(
        self,
        origin: &contracts::AgentRef,
        creation_key: &contracts::OperationKey,
        send_key: Option<&contracts::OperationKey>,
    ) -> Result<LocalControlClient> {
        let command = Command::AttachChildCancel {
            origin: origin.clone(),
            creation_key: creation_key.clone(),
            send_key: send_key.cloned(),
        };
        let (mut client, child, initial_input) = self
            .attach_published_child(
                origin,
                creation_key,
                protocol::CONTROL_CHILD_CANCEL,
                command,
            )
            .await?;
        let input = match send_key {
            Some(key) => Self::child_send_input(&mut client, &child, key).await?,
            None => initial_input.ok_or(Error::Protocol("original initial Input unavailable"))?,
        };
        LocalControlClient::confirmed_input_turn(
            client.selected_child_cancel_turn(),
            &child,
            &input,
        )?;
        Ok(client)
    }

    async fn child_send_input(
        client: &mut LocalControlClient,
        child: &contracts::AgentRef,
        key: &contracts::OperationKey,
    ) -> Result<contracts::InputSubmission> {
        let operation = client.operation_ref(key);
        let receipt = client.operation_receipt(&operation).await?;
        let Some(contracts::OperationView::AgentsSend(send)) = receipt.and_then(|r| r.value) else {
            return Err(Error::Protocol("original child send unavailable"));
        };
        if &send.agent_ref != child {
            return Err(Error::Protocol(
                "original send belongs to a different child",
            ));
        }
        Ok(send.receipt)
    }

    /// Observe the published child's current Agent snapshot, including its selected harness.
    pub async fn into_control_for_child_observation(
        self,
        origin: &contracts::AgentRef,
        creation_key: &contracts::OperationKey,
    ) -> Result<LocalControlClient> {
        let command = Command::AttachChildAgent {
            origin: origin.clone(),
            creation_key: creation_key.clone(),
        };
        let (client, child, _) = self
            .attach_published_child(origin, creation_key, protocol::CONTROL_CHILD_AGENT, command)
            .await?;
        if client.observed_child_agent() != Some(&child) {
            return Err(Error::Protocol(
                "observed Agent differs from original creation",
            ));
        }
        Ok(client)
    }

    /// Page the published private child's history through its original parent and live registration.
    pub async fn into_control_for_child_history(
        self,
        origin: &contracts::AgentRef,
        creation_key: &contracts::OperationKey,
    ) -> Result<LocalControlClient> {
        let command = Command::AttachChildHistory {
            origin: origin.clone(),
            creation_key: creation_key.clone(),
        };
        let (client, child, _) = self
            .attach_published_child(
                origin,
                creation_key,
                protocol::CONTROL_CHILD_HISTORY,
                command,
            )
            .await?;
        if client.selected_child_history_agent() != Some(&child) {
            return Err(Error::Protocol(
                "child history target differs from original creation",
            ));
        }
        Ok(client)
    }

    /// Select one private child for keyed harness activation through its original worker.
    pub async fn into_control_for_child_harness(
        self,
        origin: &contracts::AgentRef,
        creation_key: &contracts::OperationKey,
    ) -> Result<LocalControlClient> {
        let command = Command::AttachChildHarness {
            origin: origin.clone(),
            creation_key: creation_key.clone(),
        };
        let (client, child, _) = self
            .attach_published_child(
                origin,
                creation_key,
                protocol::CONTROL_CHILD_HARNESS,
                command,
            )
            .await?;
        if client.selected_harness_agent() != Some(&child) {
            return Err(Error::Protocol(
                "child activation target differs from original creation",
            ));
        }
        Ok(client)
    }

    async fn attach_published_child(
        self,
        origin: &contracts::AgentRef,
        creation_key: &contracts::OperationKey,
        capability: &str,
        command: Command,
    ) -> Result<(
        LocalControlClient,
        contracts::AgentRef,
        Option<contracts::InputSubmission>,
    )> {
        if !self.hello.capabilities.iter().any(|c| c == capability) {
            return Err(Error::Protocol(
                "local owner does not offer this child selection",
            ));
        }
        let (reader, writer) = self.upgrade_stream(origin, command).await?.into_split();
        let mut client = StdioClient::attach_to(reader, writer, origin).await?;
        let operation = client.operation_ref(creation_key);
        let creation = client
            .agents()
            .recover_create(&operation)
            .await?
            .ok_or(Error::Protocol("original child publication unavailable"))?;
        let child = creation
            .receipt
            .agent_ref
            .filter(|child| {
                creation.receipt.state == contracts::AgentCreateState::Applied && child != origin
            })
            .ok_or(Error::Protocol("original creation did not publish a child"))?;
        Ok((client, child, creation.receipt.initial_input))
    }

    /// Upgrade a verified socket for a byte relay. Its first unread line is the Control greeting.
    pub async fn into_control_stream(
        self,
        origin: &contracts::AgentRef,
    ) -> Result<tokio::net::UnixStream> {
        let supports = |capability: &str| self.hello.capabilities.iter().any(|c| c == capability);
        let profile = if supports(protocol::CONTROL_TURN_TIMELINE) {
            Some(protocol::ControlProfile::TurnTimeline)
        } else if supports(protocol::CONTROL_JOB_TARGETS) {
            Some(protocol::ControlProfile::JobTargets)
        } else {
            None
        };
        let command = match profile {
            Some(accept) => Command::AttachControlWith {
                origin: origin.clone(),
                accept,
            },
            None => Command::AttachControl {
                origin: origin.clone(),
            },
        };
        self.upgrade_stream(origin, command).await
    }

    /// Upgrade a verified local connection to the original Agent's MCP Tasks server.
    pub async fn into_mcp_tasks_stream(
        self,
        origin: &contracts::AgentRef,
    ) -> Result<tokio::net::UnixStream> {
        if !self
            .hello
            .capabilities
            .iter()
            .any(|c| c == protocol::MCP_TASKS)
        {
            return Err(Error::Protocol("local owner does not offer MCP Tasks"));
        }
        self.upgrade_stream(
            origin,
            Command::AttachMcpTasks {
                origin: origin.clone(),
            },
        )
        .await
    }

    async fn upgrade_stream(
        mut self,
        origin: &contracts::AgentRef,
        command: Command,
    ) -> Result<tokio::net::UnixStream> {
        let accepted: protocol::ControlAttachment = self.exchange(command).await?;
        if &accepted.origin != origin {
            return Err(Error::Protocol(
                "local owner accepted a different Agent origin",
            ));
        }
        self.stream.take().ok_or(Error::Closed)
    }

    pub async fn snapshot(&mut self) -> Result<Snapshot> {
        self.call(Command::Snapshot).await
    }
    pub async fn call<T: DeserializeOwned>(&mut self, command: Command) -> Result<T> {
        if matches!(
            &command,
            Command::Follow { .. } | Command::FollowSavedPrompt { .. }
        ) {
            return Err(Error::Protocol("use the typed Follow API for this command"));
        }
        if command.control_upgrade().is_some() || matches!(command, Command::AttachMcpTasks { .. })
        {
            return Err(Error::Protocol(
                "use the typed stream upgrade for this connection",
            ));
        }
        self.exchange(command).await
    }
    async fn exchange<T: DeserializeOwned>(&mut self, command: Command) -> Result<T> {
        if self.following.is_some() {
            return Err(Error::Protocol(
                "connection is following a run; use another client for control",
            ));
        }
        if (command.control_upgrade().is_some() || matches!(command, Command::ControlOrigin))
            && !self
                .hello
                .capabilities
                .iter()
                .any(|c| c == protocol::CONTROL_V2)
        {
            return Err(Error::Protocol("local owner does not offer Control v2"));
        }
        let extension = match &command {
            Command::QueueStatus(_) => Some(protocol::QUEUE_STATUS),
            Command::QueueControl { .. } => Some(protocol::QUEUE_CONTROL),
            _ => None,
        };
        if extension.is_some_and(|required| !self.hello.extensions.iter().any(|c| c == required)) {
            return Err(Error::Protocol(
                "local owner does not offer the selected Queue command",
            ));
        }
        let capability = match &command {
            Command::PromptHistory(_) => Some(protocol::PROMPT_HISTORY),
            Command::Steer(_) => Some(protocol::PROMPT_STEER),
            Command::Followup(_) => Some(protocol::PROMPT_FOLLOWUP),
            Command::Question(_) => Some(protocol::PROMPT_QUESTION),
            Command::Approval(_) => Some(protocol::PROMPT_APPROVAL),
            Command::ResumePrompt { .. } => Some(protocol::PROMPT_RESUME),
            Command::SavedPromptStatus { .. } => Some(protocol::SAVED_PROMPT_STATUS),
            Command::SubmitSavedPrompt { .. } => Some(protocol::SAVED_PROMPT_SUBMIT),
            Command::ResumeSavedPrompt { .. } => Some(protocol::SAVED_PROMPT_RESUME),
            Command::FollowSavedPrompt { .. } => Some(protocol::SAVED_PROMPT_FOLLOW),
            Command::InspectAgentHistory { .. } => Some(protocol::AGENT_HISTORY_INSPECT),
            Command::OpenAgent { .. } => Some(protocol::AGENT_OPEN),
            _ => None,
        };
        if capability.is_some_and(|required| !self.hello.capabilities.iter().any(|c| c == required))
        {
            return Err(Error::Protocol(
                "local owner does not offer the selected native command",
            ));
        }
        command.validate().map_err(Error::Protocol)?;
        if matches!(command, Command::Hello) {
            return Err(Error::Protocol("handshake already completed"));
        }
        let id = self.next_id;
        self.next_id = id
            .checked_add(1)
            .ok_or(Error::Protocol("request sequence exhausted"))?;
        let request = Request {
            version: VERSION,
            id,
            expected_instance: Some(self.hello.instance.clone()),
            command,
        };
        // Taking ownership is intentional. Dropping this future drops the socket.
        let mut socket = self.stream.take().ok_or(Error::Closed)?;
        let mut reader = std::mem::take(&mut self.reader);
        let response = tokio::time::timeout(self.timeout, async {
            framing::write(&mut socket, &request, MAX_REQUEST_BYTES).await?;
            let response = reader
                .next::<_, Response>(&mut socket, MAX_RESPONSE_BYTES)
                .await?
                .ok_or(Error::Closed)?;
            validate_response(&response, id)?;
            Ok::<_, Error>(response)
        })
        .await
        .map_err(|_| Error::Timeout)??;
        self.stream = Some(socket);
        self.reader = reader;
        let result = decode_result(response.packet);
        // An application denial is a complete reply. An invalid reply schema
        // poisons the transport: unread/unsolicited data must never become the
        // answer to a later command, especially after an ambiguous mutation.
        if matches!(&result, Err(Error::Protocol(_))) {
            self.stream = None;
        }
        result
    }
    pub async fn start_follow(&mut self, run_id: u64) -> Result<()> {
        let id = self.next_id;
        let _: Value = self.exchange(Command::Follow { run_id }).await?;
        self.following = Some(Follow {
            request_id: id,
            saved_run: None,
        });
        Ok(())
    }
    /// Cancellation-safe while waiting for a frame. A control request must use
    /// another authenticated connection; dropping this client merely detaches.
    pub async fn next_event(&mut self) -> Result<Option<Packet>> {
        let follow = self
            .following
            .ok_or(Error::Protocol("not following a run"))?;
        let socket = self.stream.as_mut().ok_or(Error::Closed)?;
        let response = match self
            .reader
            .next::<_, Response>(socket, MAX_RESPONSE_BYTES)
            .await
        {
            Ok(Some(frame)) => frame,
            Ok(None) => {
                self.stream = None;
                self.following = None;
                return Err(Error::Closed);
            }
            Err(error) => {
                self.stream = None;
                self.following = None;
                return Err(error);
            }
        };
        if let Err(e) = validate_response(&response, follow.request_id) {
            self.stream = None;
            self.following = None;
            return Err(e);
        }
        match response.packet {
            Packet::End { reason } => {
                self.following = None;
                Ok(Some(Packet::End { reason }))
            }
            packet @ Packet::Event { .. } => {
                if let (Some(run), Packet::Event { event, data, .. }) = (follow.saved_run, &packet)
                {
                    let matches = match event.as_str() {
                        "snapshot" => {
                            data["instance"].as_str() == Some(self.hello.instance.as_str())
                                && data["pending"]["run_id"].as_u64() == Some(run)
                        }
                        "delta" => data["run_id"].as_u64() == Some(run),
                        _ => true,
                    };
                    if !matches {
                        self.stream = None;
                        self.following = None;
                        return Err(Error::Protocol("unexpected saved prompt event"));
                    }
                }
                Ok(Some(packet))
            }
            Packet::Error { code, message } => {
                self.stream = None;
                self.following = None;
                Err(Error::Rejected { code, message })
            }
            _ => {
                self.stream = None;
                self.following = None;
                Err(Error::Protocol("unexpected following reply"))
            }
        }
    }
    /// Inspect a retained prompt without following, submitting, or retrying.
    /// Use the recorded owner instance, not this connection's instance.
    /// Prefer the exact saved-Agent path when the original has both coordinates
    /// and the owner advertises it. Volatile receipts cannot cross instances.
    pub async fn lookup_prompt(
        &mut self,
        original_instance: &str,
        original: PromptInput,
    ) -> Result<Value> {
        let command = if original.session_id.is_some()
            && original.branch_id.is_some()
            && self
                .hello
                .capabilities
                .iter()
                .any(|c| c == protocol::SAVED_PROMPT_STATUS)
        {
            Command::SavedPromptStatus {
                locator: SavedPromptLocator::V1 { original },
            }
        } else {
            Command::PromptStatus { original }
        };
        self.read_prompt_status(original_instance, command).await
    }

    /// Look up a retained v1 or v2 locator without following the Run.
    /// Use the recorded instance. Only durable receipts cross owner instances.
    pub async fn lookup_saved_prompt(
        &mut self,
        original_instance: &str,
        locator: SavedPromptLocator,
    ) -> Result<Value> {
        self.read_prompt_status(original_instance, Command::SavedPromptStatus { locator })
            .await
    }

    async fn read_prompt_status(
        &mut self,
        original_instance: &str,
        command: Command,
    ) -> Result<Value> {
        let status = self.call(command).await?;
        self.require_prompt_receipt_instance(original_instance, &status)?;
        Ok(status)
    }

    fn require_prompt_receipt_instance(
        &self,
        original_instance: &str,
        status: &Value,
    ) -> Result<()> {
        if self.hello.instance != original_instance
            && status["found"].as_bool() == Some(true)
            && status["durable"].as_bool() != Some(true)
        {
            return Err(Error::Protocol(
                "volatile receipt belongs to a different owner instance",
            ));
        }
        Ok(())
    }

    /// Observe the exact saved prompt, returning its authoritative
    /// PromptStatus. Live run numbers are instance-local. After owner
    /// replacement, recover only by the original input fingerprint.
    /// No submission or cancellation; callback failure detaches.
    pub async fn observe_prompt(
        &mut self,
        original_instance: &str,
        original: PromptInput,
        mut observe: impl FnMut(Packet) -> Result<()>,
    ) -> Result<Value> {
        let (session, branch) = original
            .session_id
            .as_deref()
            .zip(original.branch_id.as_deref())
            .ok_or(Error::Protocol(
                "exact observation requires a saved Session and branch",
            ))?;
        let status = Command::PromptStatus {
            original: original.clone(),
        };
        let result: Value = self.call(status.clone()).await?;
        self.require_prompt_receipt_instance(original_instance, &result)?;
        if result["found"].as_bool() != Some(true) || result["durable"].as_bool() != Some(true) {
            return Ok(result);
        }
        if result["receipt"]["session_id"].as_str() != Some(session)
            || result["receipt"]["branch_id"].as_str() != Some(branch)
        {
            return Err(Error::Protocol("original receipt target changed"));
        }
        if result["receipt"]["state"] != "accepted" || self.hello.instance != original_instance {
            return Ok(result);
        }
        let run = result["receipt"]["run_id"]
            .as_u64()
            .filter(|id| *id != 0)
            .ok_or(Error::Protocol("invalid original receipt run ID"))?;
        drop(result);
        let mut matching = false;
        self.follow(run, |packet| {
            match &packet {
                Packet::Event { event, data, .. } if event == "snapshot" => {
                    matching = data["instance"].as_str() == Some(original_instance)
                        && data["saved"]["session_id"].as_str() == Some(session)
                        && data["saved"]["branch_id"].as_str() == Some(branch)
                        && data["pending"]["run_id"].as_u64() == Some(run);
                    // The end snapshot may contain a different active view.
                    if matching {
                        observe(packet)?;
                    }
                }
                Packet::Event { event, data, .. } if matching && event == "delta" => {
                    if data["run_id"].as_u64() != Some(run) {
                        return Err(Error::Protocol("unexpected observation run"));
                    }
                    observe(packet)?;
                }
                Packet::End { .. } => observe_prompt_end(packet, &mut observe)?,
                _ => {}
            }
            Ok(())
        })
        .await?;
        self.call(status).await
    }

    /// Begin exact observation for a caller driving `next_event` itself.
    /// Only `Following` borrows the stream. A replacement owner can only
    /// return durable status, never follow a previous instance's run.
    pub async fn start_saved_prompt_follow(
        &mut self,
        original_instance: &str,
        locator: SavedPromptLocator,
    ) -> Result<protocol::SavedPromptFollow> {
        use protocol::SavedPromptFollow;
        if self.hello.instance != original_instance {
            return self
                .lookup_saved_prompt(original_instance, locator)
                .await
                .map(SavedPromptFollow::Status);
        }
        let id = self.next_id;
        let reply = self
            .exchange(Command::FollowSavedPrompt { locator })
            .await?;
        match reply {
            SavedPromptFollow::Status(_) => {}
            SavedPromptFollow::Following(0) => {
                self.stream = None;
                return Err(Error::Protocol("invalid saved prompt follow reply"));
            }
            SavedPromptFollow::Following(run) => {
                self.following = Some(Follow {
                    request_id: id,
                    saved_run: Some(run),
                });
            }
        }
        Ok(reply)
    }

    /// Observe a retained v1 or v2 locator. On a replaced owner only read
    /// durable status; never follow a run number from an earlier instance.
    pub async fn observe_saved_prompt(
        &mut self,
        original_instance: &str,
        locator: SavedPromptLocator,
        mut observe: impl FnMut(Packet) -> Result<()>,
    ) -> Result<Value> {
        if let protocol::SavedPromptFollow::Status(status) = self
            .start_saved_prompt_follow(original_instance, locator.clone())
            .await?
        {
            return Ok(status);
        }
        self.receive_follow(|packet| match &packet {
            Packet::Event { event, .. } if matches!(event.as_str(), "snapshot" | "delta") => {
                observe(packet)
            }
            Packet::End { .. } => observe_prompt_end(packet, &mut observe),
            _ => Ok(()),
        })
        .await?;
        self.call(Command::SavedPromptStatus { locator }).await
    }

    /// Convenience observer. Returning an error detaches locally without
    /// claiming the owner stopped. Do not use observation as an approval hook.
    pub async fn follow(
        &mut self,
        run_id: u64,
        observe: impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        self.start_follow(run_id).await?;
        self.receive_follow(observe).await
    }

    async fn receive_follow(
        &mut self,
        mut observe: impl FnMut(Packet) -> Result<()>,
    ) -> Result<()> {
        loop {
            let event = self.next_event().await?.ok_or(Error::Closed)?;
            let end = matches!(&event, Packet::End { .. });
            if let Err(error) = observe(event) {
                self.stream = None;
                self.following = None;
                return Err(error);
            }
            if end {
                return Ok(());
            }
        }
    }
}

fn observe_prompt_end(
    packet: Packet,
    observe: &mut impl FnMut(Packet) -> Result<()>,
) -> Result<()> {
    let revoked =
        matches!(&packet, Packet::End { reason } if reason.starts_with("context_revoked"));
    observe(packet)?;
    if revoked {
        return Err(Error::Protocol(
            "context revoked; discard cached derived content",
        ));
    }
    Ok(())
}

fn validate_response(frame: &Response, id: u64) -> Result<()> {
    if frame.version != VERSION || frame.id != id {
        return Err(Error::Protocol("unexpected protocol version or reply ID"));
    }
    Ok(())
}
fn decode_result<T: DeserializeOwned>(packet: Packet) -> Result<T> {
    match packet {
        Packet::Result { value } => {
            serde_json::from_value(value).map_err(|_| Error::Protocol("unexpected result schema"))
        }
        Packet::Error { code, message } => Err(Error::Rejected { code, message }),
        _ => Err(Error::Protocol(
            "unexpected streaming packet in command reply",
        )),
    }
}
