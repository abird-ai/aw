//! MCP projection of an explicitly upgraded, same-user Linux owner.
use super::*;
use aw_client::{Client, StdioClient};
use aw_control::{
    events::{EventSubject, ReadAfter, ReadEventsRequest},
    AgentRef, CancellableJobRef, JobSnapshot, JobSnapshotValue, JobTarget, OperationView,
    SendJobRequest, SourceJobKind, SourceJobRef, TurnRef,
};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};
use tokio::{
    net::unix::{OwnedReadHalf, OwnedWriteHalf},
    sync::OwnedSemaphorePermit,
};

type Connection = StdioClient<OwnedReadHalf, OwnedWriteHalf>;

/// Reconnect through the original parent and the same child operation keys.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ChildAttachment {
    InitialTurn(OperationKey),
    CancelTurn {
        creation: OperationKey,
        send: Option<OperationKey>,
    },
    ObserveAgent(OperationKey),
    TurnHistory(OperationKey),
    Activate(OperationKey),
    Send(OperationKey),
    Resume {
        creation: OperationKey,
        send: OperationKey,
    },
    FollowUpTurn {
        creation: OperationKey,
        send: OperationKey,
    },
}

impl ChildAttachment {
    // The legacy initial-Turn attachment can also offer the parent's selected methods.
    fn exclusive_method(&self) -> Option<Method> {
        match self {
            Self::InitialTurn(_) => None,
            Self::TurnHistory(_) => Some(Method::JobsList),
            Self::CancelTurn { .. } => Some(Method::JobsCancel),
            Self::Activate(_) => Some(Method::HarnessesActivate),
            Self::Send(_) | Self::Resume { .. } => Some(Method::AgentsSend),
            Self::ObserveAgent(_) | Self::FollowUpTurn { .. } => Some(Method::JobsGet),
        }
    }
}

/// Select tools on an existing local owner attachment. The owner authorizes each call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum AttachedProfile {
    /// Inspect Job status, retained output and original operation receipts.
    #[default]
    Inspect,
    /// Allow selected Job writes, source registration and future Event delivery.
    Work,
    /// Inspect and prepare private candidates, or activate one on a selected child.
    Harness,
    /// Submit to this Agent and project its durable Input as a negotiated MCP Task.
    Tasks,
}

/// Connection-local selections intersected with the original owner's capabilities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachedOptions {
    pub writes: JobWrites,
    /// Original fs.watch operation key for one existing directory change stream.
    pub watch: Option<OperationKey>,
}

/// The methods selected for a connection to the original local owner.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttachedSelection {
    options: AttachedOptions,
    harness_prepare: bool,
    harness_activate: bool,
    agent_create: bool,
    create_task: bool,
    create_harness: bool,
    child: Option<ChildAttachment>,
    resume_pending: Option<OperationKey>,
    child_cancel: bool,
    agent_send: bool,
    turn_history: bool,
    observe_agent: bool,
    turn: Option<TurnRef>,
    alarm: Option<OperationKey>,
    register_alarm: bool,
    register_watch: bool,
    subscribe_watch: bool,
}

impl AttachedOptions {
    /// Select registration of standing directory watches on an attached Work connection.
    pub fn with_watch_registration(self, enabled: bool) -> AttachedSelection {
        AttachedSelection {
            options: self,
            register_watch: enabled,
            ..Default::default()
        }
    }
}

impl AttachedSelection {
    /// Select candidate preparation on a Harness connection.
    pub fn with_harness_prepare(mut self, enabled: bool) -> Self {
        self.harness_prepare = enabled;
        self
    }

    /// Select next-Turn activation on the child named by its original creation key.
    pub fn with_harness_activate(mut self, enabled: bool) -> Self {
        self.harness_activate = enabled;
        self
    }

    /// Allow Work to create private children under the bound Agent.
    pub fn with_agent_create(mut self, enabled: bool) -> Self {
        self.agent_create = enabled;
        self
    }

    /// Allow an optional initial task on explicitly selected private Agent creation.
    pub fn with_create_task(mut self, enabled: bool) -> Self {
        self.create_task = enabled;
        self
    }

    /// Allow an exact prepared revision on explicitly selected private Agent creation.
    pub fn with_create_harness(mut self, enabled: bool) -> Self {
        self.create_harness = enabled;
        self
    }

    /// Observe the admitted initial Turn of one child created at this origin.
    pub fn with_child_turn(mut self, key: Option<OperationKey>) -> Self {
        self.child = key.map(ChildAttachment::InitialTurn);
        self
    }

    /// Select a created child for Inspect, a Work send, Harness activation or a follow-up Turn read.
    pub fn with_child(mut self, selection: Option<(OperationKey, Option<OperationKey>)>) -> Self {
        if let Some((creation, send)) = selection {
            self.child = Some(match send {
                Some(send) => ChildAttachment::FollowUpTurn { creation, send },
                None => ChildAttachment::Send(creation),
            });
        }
        self
    }

    /// Restrict Work's child send to an explicit retry of one accepted Input.
    pub fn with_child_resume(mut self, send: Option<OperationKey>) -> Self {
        self.resume_pending = send;
        self
    }

    /// Select jobs.cancel for this exact child Turn on a Work connection.
    pub fn with_child_cancel(mut self, enabled: bool) -> Self {
        self.child_cancel = enabled;
        self
    }

    /// Page one private child's Turn history on Inspect using its original creation key.
    pub fn with_child_history(mut self, key: Option<OperationKey>) -> Self {
        if let Some(key) = key {
            self.child = Some(ChildAttachment::TurnHistory(key));
        }
        self
    }

    /// Allow Work to submit text to the socket's bound Agent.
    pub fn with_agent_send(mut self, enabled: bool) -> Self {
        self.agent_send = enabled;
        self
    }

    /// Select the original Turn timeline of this connection's bound Agent for jobs.list.
    pub fn with_turn_history(mut self, enabled: bool) -> Self {
        self.turn_history = enabled;
        self
    }

    /// Select the bound Agent itself as a jobs.get target, including its journaled active Turn ID.
    pub fn with_agent_observation(mut self, enabled: bool) -> Self {
        self.observe_agent = enabled;
        self
    }

    /// Select an existing Turn for observation and any permitted Work cancellation.
    pub fn with_turn(mut self, turn: Option<TurnRef>) -> Self {
        self.turn = turn;
        self
    }

    /// Select one alarm by its registration key for observation and any permitted Work cancellation.
    pub fn with_alarm(mut self, key: Option<OperationKey>) -> Self {
        self.alarm = key;
        self
    }

    /// Allow Work to register non-waking alarms under the issuing Agent's Turn.
    pub fn with_alarm_registration(mut self, enabled: bool) -> Self {
        self.register_alarm = enabled;
        self
    }

    /// Allow Work to set future delivery from its selected watch to the bound Agent.
    pub fn with_watch_subscription(mut self, enabled: bool) -> Self {
        self.subscribe_watch = enabled;
        self
    }
}

impl Default for AttachedOptions {
    fn default() -> Self {
        Self {
            writes: JobWrites::OUTPUT_ACK,
            watch: None,
        }
    }
}

/// Serve read-only MCP Inspect over stdin/stdout for an Agent on its running local owner.
pub async fn serve_stdio_attached_inspect(socket: &Path, origin: &AgentRef) -> Result<()> {
    serve_stdio_attached(socket, origin, AttachedProfile::Inspect).await
}

/// Serve the selected profile with output acknowledgement as the only eligible Work write.
pub async fn serve_stdio_attached(
    socket: &Path,
    origin: &AgentRef,
    profile: AttachedProfile,
) -> Result<()> {
    serve_stdio_attached_with_options(socket, origin, profile, AttachedOptions::default()).await
}

/// Serve an attached MCP profile with a connection-local selection of owner-granted writes.
pub async fn serve_stdio_attached_with_writes(
    socket: &Path,
    origin: &AgentRef,
    profile: AttachedProfile,
    writes: JobWrites,
) -> Result<()> {
    serve_stdio_attached_with_options(
        socket,
        origin,
        profile,
        AttachedOptions {
            writes,
            watch: None,
        },
    )
    .await
}

/// Serve the selected Job operations and, when requested, one existing directory watch.
pub async fn serve_stdio_attached_with_options(
    socket: &Path,
    origin: &AgentRef,
    profile: AttachedProfile,
    options: AttachedOptions,
) -> Result<()> {
    serve_stdio_attached_with_selection(
        socket,
        origin,
        profile,
        options.with_watch_registration(false),
    )
    .await
}

/// Serve the selected tools or relay negotiated submission Tasks on a verified owner socket.
pub async fn serve_stdio_attached_with_selection(
    socket: &Path,
    origin: &AgentRef,
    profile: AttachedProfile,
    mut selection: AttachedSelection,
) -> Result<()> {
    if let Some(send) = selection.resume_pending.take() {
        let Some(ChildAttachment::Send(creation)) = selection.child.take() else {
            return Err(Error::Denied(
                "pending Input recovery requires a selected child",
            ));
        };
        let send_only = AttachedSelection {
            options: AttachedOptions {
                writes: JobWrites::NONE,
                watch: None,
            },
            agent_send: true,
            ..Default::default()
        };
        if profile != AttachedProfile::Work || selection != send_only {
            return Err(Error::Denied(
                "pending Input recovery requires MCP Work with only agents.send",
            ));
        }
        selection.child = Some(ChildAttachment::Resume { creation, send });
    }
    if selection.harness_prepare && profile != AttachedProfile::Harness {
        return Err(Error::Denied("harnesses.prepare requires MCP Harness"));
    }
    if (selection.create_task || selection.create_harness)
        && (profile != AttachedProfile::Work || !selection.agent_create)
    {
        return Err(Error::Denied(
            "private creation options require MCP Work with agents.create",
        ));
    }
    if selection.turn.is_some() && selection.child.is_some() {
        return Err(Error::Denied("select one bound Turn or child creation key"));
    }
    if selection.child_cancel {
        if profile != AttachedProfile::Work || !selection.options.writes.cancel {
            return Err(Error::Denied(
                "child cancellation requires MCP Work with jobs.cancel",
            ));
        }
        selection.child = Some(match selection.child {
            Some(ChildAttachment::InitialTurn(creation)) => ChildAttachment::CancelTurn {
                creation,
                send: None,
            },
            Some(ChildAttachment::FollowUpTurn { creation, send }) => ChildAttachment::CancelTurn {
                creation,
                send: Some(send),
            },
            _ => {
                return Err(Error::Denied(
                    "child cancellation requires an initial or follow-up Turn selection",
                ))
            }
        });
    }
    selection.child = match (profile, selection.child, selection.harness_activate) {
        (AttachedProfile::Harness, Some(ChildAttachment::Send(creation)), true) => {
            Some(ChildAttachment::Activate(creation))
        }
        (_, _, true) => {
            return Err(Error::Denied(
                "harnesses.activate requires MCP Harness and --mcp-child",
            ))
        }
        (AttachedProfile::Inspect, Some(ChildAttachment::Send(creation)), false) => {
            Some(ChildAttachment::ObserveAgent(creation))
        }
        (_, child, false) => child,
    };
    let child_method = selection
        .child
        .as_ref()
        .and_then(ChildAttachment::exclusive_method);
    let selection = if let Some(method) = child_method {
        match method {
            Method::JobsList if profile != AttachedProfile::Inspect => {
                return Err(Error::Denied("child Turn history requires MCP Inspect"));
            }
            Method::AgentsSend if profile != AttachedProfile::Work || !selection.agent_send => {
                return Err(Error::Denied(
                    "sending to a selected child requires MCP Work with agents.send",
                ));
            }
            Method::JobsGet
                if !matches!(profile, AttachedProfile::Inspect | AttachedProfile::Work) =>
            {
                return Err(Error::Denied("select a child Turn on MCP Inspect or Work"));
            }
            _ => {}
        }
        // One child and one selected method, plus discovery and parent-key recovery.
        AttachedSelection {
            child: selection.child,
            options: AttachedOptions {
                writes: JobWrites {
                    cancel: method == Method::JobsCancel,
                    ..JobWrites::NONE
                },
                watch: None,
            },
            ..Default::default()
        }
    } else if profile == AttachedProfile::Harness {
        AttachedSelection {
            harness_prepare: selection.harness_prepare,
            ..Default::default()
        }
    } else {
        selection
    };
    let (export, writes) = match profile {
        AttachedProfile::Inspect if selection.register_alarm => {
            return Err(Error::Denied("alarm registration requires MCP Work"));
        }
        AttachedProfile::Inspect if selection.register_watch => {
            return Err(Error::Denied(
                "directory watch registration requires MCP Work",
            ));
        }
        AttachedProfile::Inspect => (ExportProfile::Inspect, JobWrites::NONE),
        AttachedProfile::Work => (ExportProfile::Work, selection.options.writes),
        AttachedProfile::Harness => (ExportProfile::Harness, JobWrites::NONE),
        AttachedProfile::Tasks => return serve_tasks(socket, origin, selection).await,
    };
    let AttachedSelection {
        options,
        harness_prepare,
        harness_activate: _,
        agent_create,
        create_task,
        create_harness,
        child,
        child_cancel: _,
        resume_pending: _,
        agent_send,
        turn_history,
        observe_agent,
        turn,
        alarm,
        register_alarm,
        register_watch,
        subscribe_watch,
    } = selection;
    let subscribe_watch = profile == AttachedProfile::Work && subscribe_watch;
    if subscribe_watch && options.watch.is_none() {
        return Err(Error::Denied(
            "events.subscribe requires selection of a directory watch",
        ));
    }
    let owner = Client::connect(socket)
        .await
        .map_err(|_| Error::Transport("cannot connect to the selected local owner"))?;
    let instance = owner.hello().instance.clone();
    let child_turn_read = matches!(
        child,
        Some(ChildAttachment::InitialTurn(_) | ChildAttachment::FollowUpTurn { .. })
    );
    let mut client = attach_control(owner, origin, child.as_ref())
        .await
        .map_err(|_| Error::Denied("local owner did not accept the requested Control origin"))?;
    let create_task = create_task && client.supports_create_task();
    let create_harness = create_harness && client.supports_create_harness();
    let history_agent = if child_method == Some(Method::JobsList) {
        Some(
            client
                .selected_child_history_agent()
                .cloned()
                .ok_or(Error::Denied(
                    "local owner did not select the child for Turn history",
                ))?,
        )
    } else if turn_history {
        if !client.supports_turn_timeline() {
            return Err(Error::Denied(
                "local owner does not offer bound Agent Turn history",
            ));
        }
        Some(origin.clone())
    } else {
        None
    };
    let observed_agent = if matches!(child, Some(ChildAttachment::ObserveAgent(_))) {
        Some(client.observed_child_agent().cloned().ok_or(Error::Denied(
            "local owner did not select the child for jobs.get",
        ))?)
    } else if observe_agent {
        if !client.supports_agent_observation() {
            return Err(Error::Denied(
                "local owner does not offer bound Agent observation",
            ));
        }
        Some(origin.clone())
    } else {
        None
    };
    if let Some(agent) = &observed_agent {
        // Check current View before publishing this ref. Every later read also goes to the owner.
        client
            .jobs_get(agent.clone())
            .await
            .map_err(|_| Error::Denied("selected Agent unavailable on this owner"))?;
    }
    let turn = if child_turn_read {
        Some(
            client
                .selected_child_turn()
                .cloned()
                .ok_or(Error::Denied("local owner did not select the child's Turn"))?,
        )
    } else {
        turn
    };
    if let Some(turn) = &turn {
        if !child_turn_read
            && (turn.agent_ref() != origin.as_str() || !client.supports_turn_observation())
        {
            return Err(Error::Denied(
                "local owner does not offer observation of the selected Turn",
            ));
        }
        verify_turn(&mut client, turn).await?;
    }
    let watch_subject = match options.watch {
        Some(key) => Some(select_watch(&mut client, &key).await?),
        None => None,
    };
    // A replay-only older socket can still serve the selected subject. Only a
    // lifecycle-capable owner may offer its Job as an additional get/cancel target.
    let watch_lifecycle = client.supports_watch_lifecycle();
    let watch_job = watch_subject
        .as_ref()
        .filter(|_| watch_lifecycle)
        .and_then(EventSubject::file_change_source);
    let alarm_job = match alarm {
        Some(key) => Some(select_alarm(&mut client, &key).await?),
        None => None,
    };
    let cancel_turn = if child_method == Some(Method::JobsCancel) {
        Some(
            client
                .selected_child_cancel_turn()
                .cloned()
                .ok_or(Error::Denied(
                    "local owner did not select the child Turn for jobs.cancel",
                ))?,
        )
    } else {
        turn.clone()
            .filter(|_| !child_turn_read && writes.cancel && client.supports_turn_cancel())
    };
    let cancel_alarm = writes.cancel && alarm_job.is_some() && client.supports_alarm_cancel();
    let mut description = client.description().clone();
    let supports = |method| description.capabilities.supports(method);
    let finite_list = child_method.is_none() && client.supports_finite_list();
    let finite = FiniteExports {
        attached: true,
        list: finite_list,
        get: finite_list && supports(Method::JobsGet),
        // Sockets predating source lifecycle offered cancellation for finite roots only.
        cancel: child_method.is_none()
            && writes.cancel
            && client.supports_finite_cancel().unwrap_or_else(|| {
                !watch_lifecycle
                    && !client.supports_alarm_lifecycle()
                    && !client.supports_turn_cancel()
                    && supports(Method::JobsCancel)
            }),
        binary_read: client.supports_binary_read(),
    };
    description.capabilities.methods.retain(|name| {
        if let Some(method) = child_method {
            return name == Method::SystemDescribe.as_str()
                || name == Method::OperationsGet.as_str()
                || name == method.as_str();
        }
        if profile == AttachedProfile::Harness {
            return name == Method::SystemDescribe.as_str()
                || name == Method::OperationsGet.as_str()
                || name == Method::HarnessesList.as_str()
                || name == Method::HarnessesGet.as_str()
                || name == Method::HarnessesDiff.as_str()
                || harness_prepare && name == Method::HarnessesPrepare.as_str();
        }
        if name == Method::AgentsCreate.as_str() {
            return profile == AttachedProfile::Work && agent_create;
        }
        if name == Method::AgentsSend.as_str() {
            return profile == AttachedProfile::Work && agent_send;
        }
        if name == Method::Alarm.as_str() {
            return register_alarm;
        }
        if name == Method::FsWatch.as_str() {
            return register_watch;
        }
        if name == Method::EventsRead.as_str() {
            return watch_subject.is_some();
        }
        if name == Method::EventsSubscribe.as_str() {
            return subscribe_watch;
        }
        if name == Method::JobsList.as_str() {
            return finite.list || history_agent.is_some();
        }
        if name == Method::JobsGet.as_str() {
            return observed_agent.is_some()
                || finite.get
                || turn.is_some()
                || watch_job.is_some()
                || alarm_job.is_some();
        }
        if name == Method::JobsCancel.as_str() {
            return finite.cancel
                || cancel_turn.is_some()
                || cancel_alarm
                || writes.cancel && watch_job.is_some();
        }
        [
            Method::SystemDescribe,
            Method::JobsRead,
            Method::JobsAck,
            Method::JobsSend,
            Method::OperationsGet,
        ]
        .iter()
        .any(|method| name == method.as_str() && writes.allows(*method))
    });
    let activate_agent = if child_method == Some(Method::HarnessesActivate) {
        Some(
            client
                .selected_harness_agent()
                .cloned()
                .ok_or(Error::Denied(
                    "local owner did not select the child for harnesses.activate",
                ))?,
        )
    } else {
        None
    };
    let send_agent = if child_method == Some(Method::AgentsSend) {
        Some(client.selected_child_agent().cloned().ok_or(Error::Denied(
            "local owner did not select the child for agents.send",
        ))?)
    } else if description.capabilities.supports(Method::AgentsSend) {
        Some(origin.clone())
    } else {
        None
    };
    let register_watch = description.capabilities.supports(Method::FsWatch);
    let endpoint = Arc::new(AttachedOwner {
        socket: socket.to_owned(),
        origin: origin.clone(),
        instance,
        writes,
        harness_profile: profile == AttachedProfile::Harness && child_method.is_none(),
        activate_agent,
        harness_prepare: description.capabilities.supports(Method::HarnessesPrepare),
        agent_create: description.capabilities.supports(Method::AgentsCreate),
        create_task,
        create_harness,
        child,
        send_agent,
        finite,
        history_agent,
        observed_agent,
        turn,
        cancel_turn,
        watch_subject,
        watch_job,
        alarm_job,
        cancel_alarm,
        register_alarm: description.capabilities.supports(Method::Alarm),
        register_watch,
        subscribe_watch: description.capabilities.supports(Method::EventsSubscribe),
        idle: Mutex::new(Some(client)),
    });
    ProjectedServer::project(
        endpoint.clone(),
        export,
        description,
        finite,
        AttachedExports {
            create_agent: endpoint.agent_create,
            create_task,
            create_harness,
            harness_list_scope: endpoint.harness_profile.then_some(origin),
            activate_agent: endpoint.activate_agent.as_ref(),
            send_agent: endpoint.send_agent.as_ref(),
            resume_key: match &endpoint.child {
                Some(ChildAttachment::Resume { send, .. }) => Some(send),
                _ => None,
            },
            turn_agent: None,
            history_agent: endpoint.history_agent.as_ref(),
            agent: endpoint.observed_agent.as_ref(),
            turn: endpoint.turn.as_ref(),
            cancel_turn: endpoint.cancel_turn.as_ref(),
            watch_subject: endpoint.watch_subject.as_ref(),
            watch_job: endpoint.watch_job.as_ref(),
            alarm_job: endpoint.alarm_job.as_ref(),
            cancel_alarm,
            alarm_origin: endpoint.register_alarm.then_some(origin),
            watch_origin: register_watch.then_some(origin),
            watch_recipient: endpoint.subscribe_watch.then_some(origin),
        },
    )?
    .serve(tokio::io::stdin(), tokio::io::stdout())
    .await
}

async fn serve_tasks(socket: &Path, origin: &AgentRef, selection: AttachedSelection) -> Result<()> {
    let required = AttachedSelection {
        agent_send: true,
        options: AttachedOptions {
            writes: JobWrites {
                cancel: true,
                ..JobWrites::NONE
            },
            watch: None,
        },
        ..Default::default()
    };
    if selection != required {
        return Err(Error::Denied(
            "attached MCP Tasks require exactly --mcp-writes agents.send,jobs.cancel and the bound Agent",
        ));
    }
    let owner = Client::connect(socket)
        .await
        .map_err(|_| Error::Transport("cannot connect to the selected local owner"))?;
    let stream = owner
        .into_mcp_tasks_stream(origin)
        .await
        .map_err(|_| Error::Denied("local owner did not accept MCP Tasks for this Agent"))?;
    let (mut reader, mut writer) = stream.into_split();
    let forward_requests = async {
        use tokio::io::AsyncWriteExt;
        // An MCP client may keep its request pipe open after the owner exits.
        // Register that pipe with Tokio so dropping this future cancels its read.
        match tokio::net::unix::pipe::OpenOptions::new().open_receiver("/proc/self/fd/0") {
            Ok(mut pipe) => tokio::io::copy(&mut pipe, &mut writer).await?,
            Err(_) => tokio::io::copy(&mut tokio::io::stdin(), &mut writer).await?,
        };
        writer.shutdown().await
    };
    let forward_replies = async {
        use tokio::io::AsyncWriteExt;
        let mut output = tokio::io::stdout();
        tokio::io::copy(&mut reader, &mut output).await?;
        output.flush().await
    };
    tokio::pin!(forward_replies);
    // Closing stdin ends requests; finish delivering any replies the owner still sends.
    let result = tokio::select! {
        done = &mut forward_replies => done,
        done = forward_requests => match done {
            Ok(()) => forward_replies.await,
            Err(error) => Err(error),
        },
    };
    result.map_err(|_| Error::Transport("MCP Tasks stdio relay failed"))
}

async fn attach_control(
    owner: Client,
    origin: &AgentRef,
    child: Option<&ChildAttachment>,
) -> aw_client::Result<Connection> {
    match child {
        Some(ChildAttachment::InitialTurn(key)) => {
            owner.into_control_for_creation(origin, key).await
        }
        Some(ChildAttachment::CancelTurn { creation, send }) => {
            owner
                .into_control_for_child_cancel(origin, creation, send.as_ref())
                .await
        }
        Some(ChildAttachment::Activate(key)) => {
            owner.into_control_for_child_harness(origin, key).await
        }
        Some(ChildAttachment::TurnHistory(key)) => {
            owner.into_control_for_child_history(origin, key).await
        }
        Some(ChildAttachment::ObserveAgent(key)) => {
            owner.into_control_for_child_observation(origin, key).await
        }
        Some(ChildAttachment::Send(key)) => owner.into_control_for_child(origin, key, None).await,
        Some(ChildAttachment::Resume { creation, send }) => {
            owner
                .into_control_for_child_resume(origin, creation, send)
                .await
        }
        Some(ChildAttachment::FollowUpTurn { creation, send }) => {
            owner
                .into_control_for_child(origin, creation, Some(send))
                .await
        }
        None => owner.into_control(origin).await,
    }
}

async fn verify_turn(client: &mut Connection, turn: &TurnRef) -> Result<()> {
    match client.jobs_get(turn.clone()).await {
        Ok(JobSnapshot::Snapshot {
            value: JobSnapshotValue::Turn { job, .. },
            ..
        }) if job.execution_ref == *turn && job.observation.is_some() => Ok(()),
        _ => Err(Error::Denied("selected Turn unavailable on this owner")),
    }
}

async fn select_alarm(client: &mut Connection, key: &OperationKey) -> Result<SourceJobRef> {
    if !client.supports_alarm_lifecycle() {
        return Err(Error::Denied(
            "local owner does not export alarm observation",
        ));
    }
    let reference = client.operation_ref(key);
    let receipt = client.operation_receipt(&reference).await.map_err(|_| {
        Error::Denied("cannot recover the selected alarm receipt on its original owner")
    })?;
    let Some(OperationView::Alarm(registration)) = receipt.and_then(|r| r.value) else {
        return Err(Error::Denied(
            "selected key has no alarm registration at this origin",
        ));
    };
    let job_ref = registration
        .reference()
        .map_err(|_| Error::Protocol("invalid alarm Job ref"))?;
    // A retained receipt is independent of current observation authority.
    let current = client
        .jobs_get(job_ref.clone())
        .await
        .map_err(|_| Error::Denied("local owner cannot observe the selected alarm"))?;
    match current {
        JobSnapshot::Snapshot {
            value: JobSnapshotValue::Source { job },
            ..
        } if job
            .observation
            .as_ref()
            .is_some_and(|status| status.kind == SourceJobKind::Alarm) =>
        {
            Ok(job_ref)
        }
        _ => Err(Error::Denied("selected alarm has no current observation")),
    }
}

async fn select_watch(client: &mut Connection, key: &OperationKey) -> Result<EventSubject> {
    if !client
        .description()
        .capabilities
        .supports(Method::EventsRead)
    {
        return Err(Error::Denied("local owner does not export Event replay"));
    }
    let reference = client.operation_ref(key);
    let receipt = client.operation_receipt(&reference).await.map_err(|_| {
        Error::Denied("cannot recover the selected fs.watch receipt on its original owner")
    })?;
    let Some(OperationView::FsWatch(registration)) = receipt.and_then(|r| r.value) else {
        return Err(Error::Denied(
            "selected key has no fs.watch registration at this origin",
        ));
    };
    // The SDK validates the issuing Agent, source Job and exact changed subject.
    let subject = registration
        .stream
        .ok_or(Error::Denied(
            "selected fs.watch has no directory change stream",
        ))?
        .subject;
    // A retained receipt can outlive its file grant. Resolve an empty baseline to check
    // present read authority before publishing this subject in the MCP catalog.
    client
        .events_read(ReadEventsRequest::new(
            subject.clone().into(),
            ReadAfter::Now,
        ))
        .await
        .map_err(|_| Error::Denied("local owner cannot read the selected fs.watch stream"))?;
    Ok(subject)
}

struct AttachedOwner {
    socket: PathBuf,
    origin: AgentRef,
    instance: String,
    writes: JobWrites,
    harness_profile: bool,
    harness_prepare: bool,
    activate_agent: Option<AgentRef>,
    agent_create: bool,
    create_task: bool,
    create_harness: bool,
    child: Option<ChildAttachment>,
    send_agent: Option<AgentRef>,
    finite: FiniteExports,
    history_agent: Option<AgentRef>,
    observed_agent: Option<AgentRef>,
    turn: Option<TurnRef>,
    cancel_turn: Option<TurnRef>,
    watch_subject: Option<EventSubject>,
    watch_job: Option<SourceJobRef>,
    alarm_job: Option<SourceJobRef>,
    cancel_alarm: bool,
    register_alarm: bool,
    register_watch: bool,
    subscribe_watch: bool,
    // Reuse one ordered connection between calls. Concurrent reads and waits take independent
    // verified connections so a wait or its cancellation cannot stall or poison another reader.
    idle: Mutex<Option<Connection>>,
}

impl AttachedOwner {
    async fn checkout(&self) -> aw_client::Result<Connection> {
        if let Some(client) = self.idle.lock().expect("socket slot").take() {
            return Ok(client);
        }
        let owner = Client::connect(&self.socket).await?;
        if owner.hello().instance != self.instance {
            return Err(aw_client::Error::Protocol(
                "original owner instance changed",
            ));
        }
        let client = attach_control(owner, &self.origin, self.child.as_ref()).await?;
        if self.child.is_some() && client.selected_child_turn() != self.turn.as_ref() {
            return Err(aw_client::Error::Protocol("original child Turn changed"));
        }
        if matches!(self.child, Some(ChildAttachment::CancelTurn { .. }))
            && client.selected_child_cancel_turn() != self.cancel_turn.as_ref()
        {
            return Err(aw_client::Error::Protocol(
                "original child cancellation target changed",
            ));
        }
        if matches!(self.child, Some(ChildAttachment::TurnHistory(_)))
            && client.selected_child_history_agent() != self.history_agent.as_ref()
        {
            return Err(aw_client::Error::Protocol(
                "original child timeline target changed",
            ));
        }
        if matches!(self.child, Some(ChildAttachment::ObserveAgent(_)))
            && client.observed_child_agent() != self.observed_agent.as_ref()
        {
            return Err(aw_client::Error::Protocol(
                "original observed child changed",
            ));
        }
        if client.selected_harness_agent() != self.activate_agent.as_ref() {
            return Err(aw_client::Error::Protocol(
                "original child activation target changed",
            ));
        }
        if matches!(
            self.child,
            Some(ChildAttachment::Send(_) | ChildAttachment::Resume { .. })
        ) && client.selected_child_agent() != self.send_agent.as_ref()
        {
            return Err(aw_client::Error::Protocol(
                "original child send target changed",
            ));
        }
        Ok(client)
    }

    async fn dispatch(&self, request: Request) -> Response {
        let mutating = request.call.is_mutating();
        let method = request.method();
        let id = request.id;
        let unavailable = || {
            control_error(
                ErrorCode::Unavailable,
                "Original local Control endpoint unavailable.",
                EffectState::NotStarted,
            )
        };
        let allowed = match &request.call {
            Call::HarnessesList(list) => self.harness_profile && list.selects_origin(&self.origin),
            Call::HarnessesGet(_) | Call::HarnessesDiff(_) => self.harness_profile,
            Call::HarnessesPrepare(_) | Call::HarnessesPrepareDerived(_) => self.harness_prepare,
            Call::HarnessesActivate(activate) => {
                self.activate_agent.as_ref() == Some(&activate.agent_ref)
            }
            Call::AgentsCreate(spec) => {
                self.agent_create
                    && spec.is_private_child_with(self.create_task, self.create_harness)
            }
            Call::AgentsSend(send) => {
                self.send_agent.as_ref() == Some(&send.agent_ref)
                    && !matches!(&self.child, Some(ChildAttachment::Resume { send: key, .. }) if request.operation_key.as_ref() != Some(key))
            }
            Call::Alarm(alarm) => self.register_alarm && alarm.is_registration_for(&self.origin),
            Call::FsWatch(watch) => {
                self.register_watch && watch.is_directory_registration_for(&self.origin)
            }
            Call::EventsRead(read) => {
                self.watch_subject.as_ref().map(EventSubject::as_str) == Some(read.subject.as_str())
            }
            Call::EventsSubscribe(subscribe) => {
                self.subscribe_watch
                    && subscribe.recipient_ref == self.origin
                    && self.watch_subject.as_ref().map(EventSubject::as_str)
                        == Some(subscribe.subject.as_str())
            }
            Call::JobsList(_) => self.finite.list,
            Call::JobsListTurns(list) => self.history_agent.as_ref() == Some(&list.agent),
            Call::JobsGet(get) => match &get.target {
                JobTarget::Agent(agent) => self.observed_agent.as_ref() == Some(agent),
                JobTarget::Turn(turn) => self.turn.as_ref() == Some(turn),
                JobTarget::Finite(_) => self.finite.get,
                JobTarget::Source(source) => {
                    self.watch_job.as_ref() == Some(source)
                        || self.alarm_job.as_ref() == Some(source)
                }
            },
            Call::JobsCancel(cancel) => match &cancel.target {
                CancellableJobRef::Turn(turn) => self.cancel_turn.as_ref() == Some(turn),
                CancellableJobRef::Finite(_) => self.finite.cancel,
                CancellableJobRef::Source(source) => {
                    self.writes.cancel && self.watch_job.as_ref() == Some(source)
                        || self.cancel_alarm && self.alarm_job.as_ref() == Some(source)
                }
            },
            _ => self.writes.allows_call(&request.call),
        };
        if !allowed {
            return Response::error(id, outside_profile());
        }
        let mut client = match self.checkout().await {
            Ok(client) => client,
            Err(aw_client::Error::Control(error)) => return Response::error(id, error),
            Err(_) => return Response::error(id, unavailable()),
        };
        let result = match (request.call, request.operation_key) {
            (Call::SystemDescribe(_), _) => {
                client.describe().await.map(ResultValue::SystemDescribe)
            }
            (Call::HarnessesList(list), _) => client
                .harnesses_list(list)
                .await
                .map(ResultValue::HarnessesList),
            (Call::HarnessesGet(get), _) => client
                .harnesses_get(&get.revision)
                .await
                .map(|revision| ResultValue::HarnessesGet(Box::new(revision))),
            (Call::HarnessesDiff(diff), _) => client
                .harnesses_diff(diff)
                .await
                .map(ResultValue::HarnessesDiff),
            (Call::HarnessesPrepare(spec), Some(key)) => client
                .harnesses_prepare(key, aw_control::HarnessSpec::Definition(spec))
                .await
                .map(ResultValue::HarnessesPrepare),
            (Call::HarnessesPrepareDerived(spec), Some(key)) => client
                .harnesses_prepare(key, aw_control::HarnessSpec::Derived(spec))
                .await
                .map(ResultValue::HarnessesPrepare),
            (Call::HarnessesActivate(activate), Some(key)) => client
                .harnesses_activate(key, activate)
                .await
                .map(ResultValue::HarnessesActivate),
            (Call::AgentsCreate(spec), Some(key)) => client
                .create(key, spec)
                .await
                .map(ResultValue::AgentsCreate),
            (Call::AgentsSend(send), Some(key)) => {
                client.send(key, send).await.map(ResultValue::AgentsSend)
            }
            (Call::Alarm(alarm), Some(key)) => {
                client.alarm(key, alarm).await.map(ResultValue::Alarm)
            }
            (Call::FsWatch(watch), Some(key)) => {
                client.fs_watch(key, watch).await.map(ResultValue::FsWatch)
            }
            (Call::EventsRead(read), _) => {
                client.events_read(read).await.map(ResultValue::EventsRead)
            }
            (Call::EventsSubscribe(subscribe), Some(key)) => client
                .events_subscribe(key, subscribe)
                .await
                .map(|receipt| ResultValue::EventsSubscribe(Box::new(receipt))),
            (Call::JobsList(get), _) => client
                .jobs_list(get)
                .await
                .map(|page| ResultValue::JobsList(page.into())),
            (Call::JobsListTurns(list), _) => client
                .jobs_list_turns(list)
                .await
                .map(|page| ResultValue::JobsList(page.into())),
            (Call::JobsGet(get), _) => client.jobs_get(get).await.map(ResultValue::JobsGet),
            (Call::OperationsGet(get), _) => client
                .operation(&get.operation_key)
                .await
                .map(ResultValue::OperationsGet),
            (Call::JobsRead(get), _) => client
                .jobs_read(get)
                .await
                .map(|p| ResultValue::JobsRead(p.into())),
            (Call::JobsReadDelivery(get), _) => client
                .jobs_read_for_ack(get)
                .await
                .map(|p| ResultValue::JobsRead(p.into())),
            (Call::JobsReadBinary { request, for_ack }, _) => {
                let page = if for_ack {
                    client.jobs_read_binary_for_ack(request).await
                } else {
                    client.jobs_read_binary(request).await
                };
                page.map(|p| ResultValue::JobsRead(p.into()))
            }
            (Call::JobsCancel(cancel), Some(key)) => client
                .jobs_cancel(key, cancel)
                .await
                .map(ResultValue::JobsCancel),
            (Call::JobsSend(send @ SendJobRequest::Process { .. }), Some(key)) => client
                .jobs_send(key, send)
                .await
                .map(|receipt| ResultValue::JobsSend(Box::new(receipt))),
            (Call::JobsAck(ack), Some(key)) => client
                .jobs_ack(key, ack)
                .await
                .map(|receipt| ResultValue::JobsAck(Box::new(receipt))),
            _ => Err(aw_client::Error::Control(outside_profile())),
        };
        // The SDK retains the socket on preflight rejection and verified owner responses.
        // A lost or invalid response poisons it after dispatch may have started.
        let connected = client.is_connected();
        if connected {
            self.idle.lock().expect("socket slot").get_or_insert(client);
        }
        match result {
            Ok(value) => Response::success(id, value),
            Err(aw_client::Error::Control(error)) => Response::error(id, error),
            Err(_) if mutating && !connected => Response::error(id, uncertain_delivery(method)),
            Err(_) => Response::error(id, unavailable()),
        }
    }
}

fn outside_profile() -> ControlError {
    control_error(
        ErrorCode::Unsupported,
        "Request outside the selected local Control profile.",
        EffectState::NotStarted,
    )
}

fn uncertain_delivery(method: Method) -> ControlError {
    control_error(
        ErrorCode::UnknownOutcome,
        match method {
            Method::HarnessesPrepare => "Preparation outcome unknown. Recover the original candidate with aw_operations_get using the original operation_key.",
            Method::HarnessesActivate => "Activation outcome unknown. Recover the original binding receipt with aw_operations_get using the activation key.",
            Method::AgentsCreate => "Creation outcome unknown. Recover the original child with aw_operations_get using the original operation_key.",
            Method::AgentsSend => "Submission outcome unknown. Recover the original Input with aw_operations_get using the original operation_key.",
            Method::Alarm => "Alarm registration outcome unknown. Recover the original Job with aw_operations_get using the original operation_key.",
            Method::FsWatch => "Watch registration outcome unknown. Look up the original operation_key with aw_operations_get to recover the change stream and its starting checkpoint.",
            Method::EventsSubscribe => "Subscription update outcome unknown. Look up the original operation_key with aw_operations_get before changing future delivery.",
            Method::JobsRead => "Output delivery credit is uncertain. Read again at the original offset before acknowledging.",
            Method::JobsCancel => "Cancellation outcome unknown. Look up the original operation_key with aw_operations_get and observe settlement with aw_jobs_get.",
            Method::JobsSend => "Stdin write outcome unknown. Input may have been partly written. Look up the original operation_key with aw_operations_get before sending more input.",
            Method::JobsAck => "Original ACK outcome unknown. Inspect aw_operations_get with the original operation_key.",
            _ => "Local Control outcome unknown. Inspect the original operation receipt.",
        },
        EffectState::Unknown,
    )
}

impl Endpoint for AttachedOwner {
    async fn watch(&self, request: Request) -> Response {
        self.dispatch(request).await
    }

    async fn dispatch_entered(
        self: Arc<Self>,
        request: Request,
        permit: OwnedSemaphorePermit,
    ) -> std::result::Result<Response, ControlError> {
        if !request.call.is_mutating() {
            return Ok(self.dispatch(request).await);
        }
        // Entered effects keep their original socket and permit through MCP disconnect.
        let method = request.method();
        tokio::spawn(async move {
            let _permit = permit;
            self.dispatch(request).await
        })
        .await
        .map_err(|_| uncertain_delivery(method))
    }
}
