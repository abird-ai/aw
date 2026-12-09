//! Control-only JSONL after the local owner handshake. Each attachment remains pinned to its origin.
use super::*;
use crate::headless::{encode_control_response, reject_control, ControlFrame, Emitter};
use aw_control::{
    events::{EventReadResult, ReadAfter},
    AgentRef, Call, CancellableJobRef, DescribeRequest, ErrorCode, JobTarget, Method, OperationKey,
    Outcome, Request as ControlRequest, RequestId, Response as ControlResponse, ResultValue,
    SendJobRequest, TurnRef,
};
use aw_store::{ChildObservation, ChildTurnKeys};
use std::collections::BTreeSet;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

const METHODS: [Method; 18] = [
    Method::SystemDescribe,
    Method::AgentsCreate,
    Method::AgentsSend,
    Method::HarnessesPrepare,
    Method::HarnessesList,
    Method::HarnessesGet,
    Method::HarnessesDiff,
    Method::JobsList,
    Method::JobsGet,
    Method::JobsRead,
    Method::JobsAck,
    Method::JobsCancel,
    Method::JobsSend,
    Method::OperationsGet,
    Method::EventsRead,
    Method::EventsSubscribe,
    Method::FsWatch,
    Method::Alarm,
];

/// One connection's negotiated Job targets and the socket owner's selected methods.
#[derive(Clone, Copy, Default)]
pub(super) struct Projection {
    owner: LocalControlOptions,
    watch_jobs: bool,
    alarm_jobs: bool,
    turn_jobs: bool,
    agent_job: bool,
    turn_history: bool,
}

impl Projection {
    pub(super) fn new(
        owner: LocalControlOptions,
        accepted: Option<protocol::ControlProfile>,
    ) -> Self {
        let job_targets = matches!(
            accepted,
            Some(protocol::ControlProfile::JobTargets | protocol::ControlProfile::TurnTimeline)
        );
        let turn_history =
            owner.turn_history && accepted == Some(protocol::ControlProfile::TurnTimeline);
        Self {
            owner,
            watch_jobs: job_targets && owner.methods.watch_events,
            alarm_jobs: job_targets && owner.observe_alarms,
            turn_jobs: job_targets && owner.observe_turns,
            agent_job: job_targets && owner.observe_agent,
            turn_history,
        }
    }
}

#[derive(Clone)]
pub(super) enum ChildAgentMethod {
    Observe,
    History,
    Send,
    Resume(OperationKey),
    Activate,
}

impl ChildAgentMethod {
    fn target(
        &self,
        control: &LocalControl,
        key: &OperationKey,
    ) -> std::result::Result<AgentRef, aw_control::ControlError> {
        match self {
            Self::Observe | Self::Send | Self::Resume(_) => control.created_child(key),
            Self::Activate => control.created_harness_child(key),
            Self::History => control.history_child(key),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum ChildTurnMethod {
    Observe,
    Cancel,
}

impl ChildTurnMethod {
    fn target(
        self,
        control: &LocalControl,
        creation: &OperationKey,
        send: Option<&OperationKey>,
    ) -> std::result::Result<TurnRef, aw_control::ControlError> {
        match (self, send) {
            (Self::Observe, Some(key)) => control.sent_child_turn(creation, key),
            (Self::Observe, None) => control.created_turn(creation),
            (Self::Cancel, send) => control.cancellable_child_turn(creation, send),
        }
    }
}

#[derive(Clone)]
enum ChildSelection {
    Agent {
        method: ChildAgentMethod,
        creation_key: OperationKey,
        agent: AgentRef,
    },
    Turn {
        method: ChildTurnMethod,
        creation_key: OperationKey,
        send_key: Option<OperationKey>,
        turn: TurnRef,
    },
}

impl ChildSelection {
    // The original initial-Turn upgrade also offers the parent's selected methods.
    fn exclusive(&self) -> bool {
        !matches!(
            self,
            Self::Turn {
                method: ChildTurnMethod::Observe,
                send_key: None,
                ..
            }
        )
    }

    fn available(&self, control: &LocalControl) -> bool {
        match self {
            Self::Agent {
                method,
                creation_key,
                agent,
            } => method.target(control, creation_key).as_ref() == Ok(agent),
            Self::Turn {
                method,
                creation_key,
                send_key,
                turn,
            } => {
                method
                    .target(control, creation_key, send_key.as_ref())
                    .as_ref()
                    == Ok(turn)
            }
        }
    }

    fn observation(&self, call: &Call) -> Option<ChildObservation<'_>> {
        let Call::JobsGet(get) = call else {
            return None;
        };
        match (self, &get.target) {
            (
                Self::Agent {
                    method: ChildAgentMethod::Observe,
                    creation_key,
                    agent,
                },
                JobTarget::Agent(target),
            ) if agent == target => Some(ChildObservation::Agent(creation_key)),
            (
                Self::Turn {
                    method: ChildTurnMethod::Observe,
                    creation_key,
                    send_key,
                    turn,
                },
                JobTarget::Turn(target),
            ) if target == turn => Some(ChildObservation::Turn(ChildTurnKeys {
                creation: creation_key,
                send: send_key.as_ref(),
            })),
            _ => None,
        }
    }

    fn allows(&self, call: &Call) -> bool {
        match call {
            Call::SystemDescribe(_) | Call::OperationsGet(_) => true,
            Call::JobsListTurns(list) => {
                matches!(self, Self::Agent { method: ChildAgentMethod::History, agent, .. } if agent == &list.agent)
            }
            Call::AgentsSend(send) => {
                matches!(self, Self::Agent { method: ChildAgentMethod::Send | ChildAgentMethod::Resume(_), agent, .. } if agent == &send.agent_ref)
            }
            Call::HarnessesActivate(activate) => {
                matches!(self, Self::Agent { method: ChildAgentMethod::Activate, agent, .. } if agent == &activate.agent_ref)
            }
            Call::JobsCancel(cancel) => matches!((self, &cancel.target),
                (Self::Turn { method: ChildTurnMethod::Cancel, turn, .. }, CancellableJobRef::Turn(target)) if turn == target
            ),
            _ => self.observation(call).is_some(),
        }
    }
}

#[derive(Default, serde::Serialize)]
pub(super) struct Capabilities {
    #[serde(skip)]
    watch_events: bool,
    #[serde(skip)]
    register_alarm: bool,
    control_v2: bool,
    agents_create_task: bool,
    agents_create_harness: bool,
    jobs_read_base64: bool,
    jobs_watch_lifecycle: bool,
    jobs_alarm_lifecycle: bool,
    jobs_cancel_alarm: bool,
    jobs_turn_observation: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    jobs_child_turn: Option<TurnRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    jobs_cancel_child_turn: Option<TurnRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    jobs_child_agent: Option<AgentRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    jobs_list_child_turns: Option<AgentRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    agents_send_child: Option<AgentRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    agents_resume_input: Option<OperationKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    harnesses_activate_child: Option<AgentRef>,
    jobs_get_agent: bool,
    jobs_list_finite: bool,
    jobs_list_turns: bool,
    jobs_cancel_turn: bool,
    jobs_cancel_finite: bool,
}

impl Capabilities {
    fn for_owner(
        control: &LocalControl,
        description: &aw_control::SystemDescription,
        projection: Projection,
        child: Option<&ChildSelection>,
    ) -> Self {
        let child_turn = match child {
            Some(ChildSelection::Turn {
                method: ChildTurnMethod::Observe,
                turn,
                ..
            }) => Some(turn.clone()),
            _ => None,
        };
        if let Some(child) = child.filter(|child| child.exclusive()) {
            let mut capabilities = Self {
                control_v2: true,
                jobs_child_turn: child_turn,
                ..Self::default()
            };
            if let ChildSelection::Turn {
                method: ChildTurnMethod::Cancel,
                turn,
                ..
            } = child
            {
                capabilities.jobs_cancel_child_turn = Some(turn.clone());
            }
            if let ChildSelection::Agent { method, agent, .. } = child {
                let target = match method {
                    ChildAgentMethod::Observe => &mut capabilities.jobs_child_agent,
                    ChildAgentMethod::History => &mut capabilities.jobs_list_child_turns,
                    ChildAgentMethod::Send => &mut capabilities.agents_send_child,
                    ChildAgentMethod::Resume(key) => {
                        capabilities.agents_resume_input = Some(key.clone());
                        &mut capabilities.agents_send_child
                    }
                    ChildAgentMethod::Activate => &mut capabilities.harnesses_activate_child,
                };
                *target = Some(agent.clone());
            }
            return capabilities;
        }
        let watch_events = projection.owner.methods.watch_events
            && control.can_read_file_changes(None).unwrap_or(false);
        let clock = (projection.owner.register_alarm || projection.alarm_jobs)
            && control.can_observe_alarm(None).unwrap_or(false);
        let create = projection.owner.agent_create
            && description.capabilities.supports(Method::AgentsCreate);
        Self {
            watch_events,
            register_alarm: projection.owner.register_alarm && clock,
            control_v2: true,
            agents_create_task: create && projection.owner.create_task,
            agents_create_harness: create
                && projection.owner.create_harness
                && control.supports_initial_harness(),
            jobs_child_turn: child_turn,
            jobs_cancel_child_turn: None,
            jobs_child_agent: None,
            jobs_list_child_turns: None,
            agents_send_child: None,
            agents_resume_input: None,
            harnesses_activate_child: None,
            jobs_read_base64: description.capabilities.supports(Method::JobsRead)
                && control.supports_finite_binary_read(),
            jobs_watch_lifecycle: projection.watch_jobs && watch_events,
            jobs_alarm_lifecycle: projection.alarm_jobs && clock,
            // On a history-enabled owner the shared method bit can denote either page.
            jobs_list_finite: if projection.owner.turn_history {
                control.supports_finite_list()
            } else {
                description.capabilities.supports(Method::JobsList)
            },
            jobs_list_turns: projection.turn_history && control.supports_turn_timeline(),
            jobs_get_agent: projection.agent_job
                && description.capabilities.supports(Method::JobsGet),
            jobs_turn_observation: projection.turn_jobs
                && description.capabilities.supports(Method::JobsGet),
            jobs_cancel_turn: projection.turn_jobs
                && projection.owner.methods.writes.cancel
                && control.has_foreground_turn_cancellation(),
            jobs_cancel_alarm: projection.alarm_jobs
                && clock
                && projection.owner.methods.writes.cancel,
            jobs_cancel_finite: projection.owner.methods.writes.cancel
                && control.supports_finite_cancel(),
        }
    }
}

pub(super) struct Binding {
    pub(super) control: LocalControl,
    pub(super) description: aw_control::SystemDescription,
    capabilities: Capabilities,
    child: Option<ChildSelection>,
}

pub(super) async fn binding(
    app: &AppState,
    expected: Option<&AgentRef>,
    projection: Projection,
) -> ApiResult<Binding> {
    bind(app, expected, projection, false, |_| Ok(None)).await
}

pub(super) async fn binding_for_child_turn(
    app: &AppState,
    origin: &AgentRef,
    projection: Projection,
    creation_key: OperationKey,
    send_key: Option<OperationKey>,
    method: ChildTurnMethod,
) -> ApiResult<Binding> {
    let require_persistent = matches!(method, ChildTurnMethod::Cancel);
    bind(
        app,
        Some(origin),
        projection,
        require_persistent,
        move |control| {
            let turn = method.target(control, &creation_key, send_key.as_ref())?;
            Ok(Some(ChildSelection::Turn {
                method,
                creation_key,
                send_key,
                turn,
            }))
        },
    )
    .await
}

pub(super) async fn binding_for_child_agent(
    app: &AppState,
    origin: &AgentRef,
    projection: Projection,
    creation_key: OperationKey,
    method: ChildAgentMethod,
) -> ApiResult<Binding> {
    let require_persistent = matches!(
        method,
        ChildAgentMethod::History | ChildAgentMethod::Resume(_)
    );
    bind(
        app,
        Some(origin),
        projection,
        require_persistent,
        move |control| {
            if matches!(method, ChildAgentMethod::Resume(_))
                && !control.supports_child_send_resume()
            {
                return Err(aw_control::ControlError::new(
                    ErrorCode::Unsupported,
                    "child Input recovery unavailable",
                    aw_control::EffectState::NotStarted,
                )
                .expect("bounded static error"));
            }
            let agent = method.target(control, &creation_key)?;
            Ok(Some(ChildSelection::Agent {
                method,
                creation_key,
                agent,
            }))
        },
    )
    .await
}

async fn bind(
    app: &AppState,
    expected: Option<&AgentRef>,
    projection: Projection,
    require_persistent: bool,
    select: impl FnOnce(
            &LocalControl,
        ) -> std::result::Result<Option<ChildSelection>, aw_control::ControlError>
        + Send
        + 'static,
) -> ApiResult<Binding> {
    let unavailable = || ApiError(StatusCode::CONFLICT, "local Control binding unavailable");
    let binding = app.0.local_control.clone().read_owned().await;
    let app = app.clone();
    let expected = expected.cloned();
    tokio::task::spawn_blocking(move || {
        let control = binding
            .as_ref()
            .filter(|control| {
                auth_alive(&app)
                    && (!require_persistent || control.has_persistent_store())
                    && expected
                        .as_ref()
                        .is_none_or(|id| id.as_str() == control.origin_agent_ref())
            })
            .ok_or_else(unavailable)?;
        let request = ControlRequest::new(
            RequestId::new("local-binding").expect("static ID"),
            Call::SystemDescribe(DescribeRequest {}),
            None,
        )
        .expect("valid discovery request");
        let Outcome::Result(ResultValue::SystemDescribe(description)) =
            control.dispatch(request).outcome
        else {
            return Err(unavailable());
        };
        let child = select(control).map_err(|_| unavailable())?;
        let capabilities =
            Capabilities::for_owner(control, &description, projection, child.as_ref());
        Ok(Binding {
            control: control.clone(),
            description,
            capabilities,
            child,
        })
    })
    .await
    .map_err(|_| unavailable())?
}

pub(super) async fn serve(
    app: &AppState,
    mut socket: UnixStream,
    binding: Binding,
    projection: Projection,
) -> aw_client::Result<()> {
    let origin = binding.description.origin_agent_ref;
    let mut output = Vec::new();
    Emitter::new(&mut output)
        .emit(
            "hello",
            None,
            serde_json::json!({
                "protocol": "aw.rpc", "version": crate::headless::VERSION, "transport": "stdio",
                "capabilities": binding.capabilities
            }),
        )
        .map_err(|_| aw_client::Error::Protocol("cannot encode Control greeting"))?;
    let (read, mut write) = socket.split();
    let mut read = BufReader::new(read);
    let mut line = Vec::new();
    let mut seen = BTreeSet::new();
    write_frame(&mut write, &output).await?;
    loop {
        line.clear();
        // Limit before reading through a newline; a partial/oversized command closes the connection.
        let mut bounded = (&mut read).take(aw_control::MAX_REQUEST_BYTES as u64);
        let size = tokio::select! {
            _ = app.0.shutdown.cancelled() => return Ok(()),
            size = tokio::time::timeout(IDLE_TIMEOUT, bounded.read_until(b'\n', &mut line)) =>
                size.map_err(|_| aw_client::Error::Timeout)??,
        };
        if size == 0 {
            return Ok(());
        }
        if line.last() != Some(&b'\n') {
            return Err(aw_client::Error::Protocol(
                "incomplete or oversized Control command",
            ));
        }
        let (response, stop) = match ControlFrame::decode(&line, &mut seen) {
            Some(ControlFrame::Request(request)) => (
                dispatch_selected(
                    app,
                    &origin,
                    &binding.control,
                    request,
                    projection,
                    binding.child.as_ref(),
                )
                .await,
                false,
            ),
            Some(ControlFrame::Rejected {
                response,
                exhausted,
            }) => (response, exhausted),
            None => return Err(aw_client::Error::Protocol("invalid Control command")),
        };
        encode_control_response(&response, &mut output)
            .map_err(|_| aw_client::Error::Protocol("cannot encode Control response"))?;
        write_frame(&mut write, &output).await?;
        if stop {
            return Ok(());
        }
    }
}

async fn write_frame(
    writer: &mut tokio::net::unix::WriteHalf<'_>,
    bytes: &[u8],
) -> aw_client::Result<()> {
    tokio::time::timeout(WRITE_TIMEOUT, writer.write_all(bytes))
        .await
        .map_err(|_| aw_client::Error::Timeout)??;
    Ok(())
}

#[cfg(feature = "mcp-server")]
pub(super) async fn dispatch(
    app: &AppState,
    origin: &AgentRef,
    expected: &LocalControl,
    request: ControlRequest,
    projection: Projection,
) -> ControlResponse {
    dispatch_selected(app, origin, expected, request, projection, None).await
}

async fn dispatch_observation(
    control: &LocalControl,
    request: ControlRequest,
    child: Option<ChildObservation<'_>>,
) -> ControlResponse {
    match child {
        Some(selected) => control.dispatch_child_observation(request, selected).await,
        None => control.dispatch_async(request).await,
    }
}

async fn dispatch_selected(
    app: &AppState,
    origin: &AgentRef,
    expected: &LocalControl,
    request: ControlRequest,
    projection: Projection,
    child: Option<&ChildSelection>,
) -> ControlResponse {
    // View replacement takes the matching write lock. Pin the original binding for each
    // operation and release the lock before socket I/O.
    let binding = app.0.local_control.clone().read_owned().await;
    let Some(control) = binding
        .as_ref()
        .filter(|control| auth_alive(app) && Arc::ptr_eq(control, expected))
    else {
        return reject_control(
            request.id,
            ErrorCode::Unavailable,
            "original local Control binding unavailable",
        );
    };
    if child.is_some_and(|child| child.exclusive() && !child.allows(&request.call)) {
        return reject_control(
            request.id,
            ErrorCode::Unsupported,
            "operation outside selected child scope",
        );
    }
    let harness_list = projection.owner.harness_list && child.is_none();
    let harness_reads = projection.owner.harness_reads && child.is_none();
    let child_observation = child.and_then(|child| child.observation(&request.call));
    let bound_read = child_observation.is_some()
        || match &request.call {
            Call::JobsGet(get) => match &get.target {
                JobTarget::Agent(agent) => projection.agent_job && agent == origin,
                JobTarget::Turn(turn) => {
                    projection.turn_jobs && turn.agent_ref() == origin.as_str()
                }
                _ => false,
            },
            _ => false,
        };
    let source_read = match &request.call {
        Call::EventsRead(read) => Some((
            read.file_change_source()
                .filter(|_| projection.owner.methods.watch_events),
            false,
            matches!(read.after, ReadAfter::Checkpoint(_)),
        )),
        Call::JobsGet(aw_control::GetJobRequest {
            target: JobTarget::Source(job),
            ..
        }) if projection.watch_jobs || projection.alarm_jobs => {
            Some((Some(job.clone()), projection.alarm_jobs, false))
        }
        _ => None,
    };
    if let Some((source, allow_alarm, from_checkpoint)) = source_read {
        let Some(source) = source else {
            return reject_control(
                request.id,
                ErrorCode::Unsupported,
                "an exact local directory watch must be selected",
            );
        };
        let unavailable = |id| {
            if from_checkpoint {
                ControlResponse::success(
                    id,
                    ResultValue::EventsRead(EventReadResult::AuthorizationUnavailable {}),
                )
            } else {
                reject_control(
                    id,
                    ErrorCode::NotFoundOrInaccessible,
                    "original source Job unavailable",
                )
            }
        };
        let id = request.id.clone();
        let control = control.clone();
        let authorized = || {
            // An alarm on a mixed attachment can be read even if the file root is unavailable.
            if allow_alarm && control.can_observe_alarm(Some(&source))? {
                return Ok(true);
            }
            if projection.owner.methods.watch_events {
                return control.can_read_file_changes(Some(&source));
            }
            Ok(false)
        };
        let scope_failure = || match authorized() {
            Ok(true) => None,
            Ok(false) => Some(unavailable(id.clone())),
            Err(error) => Some(ControlResponse::error(id.clone(), error)),
        };
        if let Some(failure) = scope_failure() {
            return failure;
        }
        drop(binding);
        let response = tokio::select! {
            response = control.dispatch_async(request) => response,
            _ = app.0.local_control_retired.cancelled() => return unavailable(id),
            _ = app.0.shutdown.cancelled() => return reject_control(id, ErrorCode::Unavailable, "local owner stopped"),
        };
        // View replacement and grant revocation must be able to proceed during the wait.
        // Recheck both before disclosing even a baseline, cursor or empty page.
        let binding = app.0.local_control.read().await;
        if !auth_alive(app)
            || !binding
                .as_ref()
                .is_some_and(|bound| Arc::ptr_eq(bound, &control))
        {
            return unavailable(id);
        }
        return scope_failure().unwrap_or(response);
    }
    let allowed = match &request.call {
        Call::AgentsCreate(create) => {
            projection.owner.agent_create
                && create.is_private_child_with(
                    projection.owner.create_task,
                    projection.owner.create_harness,
                )
        }
        Call::HarnessesList(list) => harness_list && list.selects_origin(origin),
        Call::HarnessesGet(_) | Call::HarnessesDiff(_) => harness_reads,
        Call::HarnessesPrepare(_) | Call::HarnessesPrepareDerived(_) => {
            projection.owner.harness_prepare
        }
        Call::HarnessesActivate(_) => {
            projection.owner.harness_activate
                && child.is_some_and(|selected| selected.allows(&request.call))
        }
        Call::AgentsSend(send) => {
            projection.owner.agent_send
                && (child.is_some_and(|selected| selected.allows(&request.call))
                    || send.agent_ref == *origin && control.has_foreground_agent_send())
        }
        Call::Alarm(alarm) => projection.owner.register_alarm && alarm.is_registration_for(origin),
        Call::FsWatch(watch) => {
            projection.owner.register_watch && watch.is_directory_registration_for(origin)
        }
        Call::EventsSubscribe(sub) => {
            projection.owner.subscribe_watch
                && projection.owner.methods.watch_events
                && sub.recipient_ref == *origin
                && sub.subject.file_change_source().is_some()
        }
        call if !projection.owner.methods.writes.allows_call(call) => false,
        Call::JobsListTurns(list) => {
            projection.turn_history && list.agent == *origin
                || projection.owner.child_history
                    && child.is_some_and(|child| child.allows(&request.call))
        }
        Call::JobsGet(get) => bound_read || matches!(get.target, JobTarget::Finite(_)),
        Call::JobsCancel(cancel) => match &cancel.target {
            CancellableJobRef::Source(_) => projection.watch_jobs || projection.alarm_jobs,
            CancellableJobRef::Finite(_) => true,
            CancellableJobRef::Turn(turn) => {
                (projection.owner.child_cancel
                    && child.is_some_and(|child| child.allows(&request.call)))
                    || (projection.turn_jobs
                        && turn.agent_ref() == origin.as_str()
                        && control.has_foreground_turn_cancellation())
            }
        },
        Call::JobsSend(send) => matches!(send, SendJobRequest::Process { .. }),
        _ => METHODS.contains(&request.method()),
    };
    if !allowed {
        return reject_control(
            request.id,
            ErrorCode::Unsupported,
            "operation outside selected local Control profile",
        );
    }
    let id = request.id.clone();
    let mut request = request;
    let binding = if matches!(&request.call, Call::JobsGet(get) if get.wait_ms > 0) {
        if !bound_read {
            // The finite observation runs through the original live owner.
            return tokio::select! {
                response = control.dispatch_async(request) => response,
                _ = app.0.shutdown.cancelled() => reject_control(id, ErrorCode::Unavailable, "local owner stopped"),
            };
        }
        let control = control.clone();
        drop(binding);
        let unavailable = || {
            reject_control(
                id.clone(),
                ErrorCode::Unavailable,
                "original local Control binding unavailable",
            )
        };
        let response = tokio::select! {
            response = dispatch_observation(&control, request.clone(), child_observation) => response,
            _ = app.0.local_control_retired.cancelled() => return unavailable(),
            _ = app.0.shutdown.cancelled() => return unavailable(),
        };
        let (binding, contended) = match app.0.local_control.clone().try_read_owned() {
            Ok(binding) => (binding, false),
            Err(_) => (app.0.local_control.clone().read_owned().await, true),
        };
        if !auth_alive(app)
            || !binding
                .as_ref()
                .is_some_and(|bound| Arc::ptr_eq(bound, &control))
        {
            return unavailable();
        }
        if (child_observation.is_some() && matches!(response.outcome, Outcome::Error(_)))
            || (!contended && child_observation.is_none())
        {
            return response;
        }
        // Refresh creation custody and any comparison that overlapped a view change
        // under the surviving binding before releasing the answer or cursor.
        if let Call::JobsGet(get) = &mut request.call {
            get.wait_ms = 0;
        }
        binding
    } else {
        binding
    };
    let app = app.clone();
    let mutating = request.call.is_mutating();
    // The worker owns the binding through dispatch, even after a transport disconnect.
    let child = child.cloned();
    let worker = if matches!(request.call, Call::JobsSend(_)) {
        tokio::spawn(async move {
            if !auth_alive(&app) {
                return reject_control(request.id, ErrorCode::Unavailable, "local owner stopped");
            }
            let control = binding.as_ref().expect("checked binding held");
            control.dispatch_async(request).await
        })
    } else {
        tokio::task::spawn_blocking(move || {
            if !auth_alive(&app) {
                return reject_control(request.id, ErrorCode::Unavailable, "local owner stopped");
            }
            let control = binding.as_ref().expect("checked binding held");
            let mut response = match (child.as_ref(), &request.call) {
                (
                    Some(ChildSelection::Agent {
                        method: ChildAgentMethod::History,
                        creation_key,
                        ..
                    }),
                    Call::JobsListTurns(_),
                ) => control.dispatch_child_history(request, creation_key),
                (
                    Some(ChildSelection::Agent {
                        method: ChildAgentMethod::Resume(key),
                        creation_key,
                        ..
                    }),
                    Call::AgentsSend(_),
                ) => control.dispatch_child_send_resume(request, creation_key, key),
                (
                    Some(ChildSelection::Agent {
                        method: ChildAgentMethod::Send,
                        creation_key,
                        ..
                    }),
                    Call::AgentsSend(_),
                ) => control.dispatch_child_send(request, creation_key),
                (Some(ChildSelection::Agent { creation_key, .. }), Call::HarnessesActivate(_)) => {
                    control.dispatch_child_harness_activation(request, creation_key)
                }
                (
                    Some(ChildSelection::Turn {
                        method: ChildTurnMethod::Cancel,
                        creation_key,
                        send_key,
                        ..
                    }),
                    Call::JobsCancel(_),
                ) => control.dispatch_child_cancel(request, creation_key, send_key.as_ref()),
                (Some(selected), _) => match selected.observation(&request.call) {
                    Some(observation) => {
                        control.dispatch_child_observation_now(request, observation)
                    }
                    None => control.dispatch(request),
                },
                (None, _) => control.dispatch(request),
            };
            if let Outcome::Result(ResultValue::SystemDescribe(description)) = &mut response.outcome
            {
                let current = child.as_ref().filter(|child| child.available(control));
                let capabilities =
                    Capabilities::for_owner(control, description, projection, current);
                if child.as_ref().is_some_and(ChildSelection::exclusive) {
                    description.capabilities.methods.retain(|name| {
                        name == Method::SystemDescribe.as_str()
                            || name == Method::OperationsGet.as_str()
                            || name == Method::AgentsSend.as_str()
                                && capabilities.agents_send_child.is_some()
                            || name == Method::JobsGet.as_str()
                                && (capabilities.jobs_child_turn.is_some()
                                    || capabilities.jobs_child_agent.is_some())
                    });
                    // This activator belongs to the selected child, independently of the foreground Agent.
                    if capabilities.harnesses_activate_child.is_some() {
                        description
                            .capabilities
                            .methods
                            .push(Method::HarnessesActivate.as_str().into());
                    }
                    if capabilities.jobs_list_child_turns.is_some() {
                        description
                            .capabilities
                            .methods
                            .push(Method::JobsList.as_str().into());
                    }
                    if capabilities.jobs_cancel_child_turn.is_some() {
                        description
                            .capabilities
                            .methods
                            .push(Method::JobsCancel.as_str().into());
                    }
                    return response;
                }
                let watch = capabilities.jobs_watch_lifecycle;
                description.capabilities.methods.retain(|name| {
                    METHODS.iter().any(|method| {
                        name == method.as_str()
                            && match method {
                                Method::AgentsCreate => projection.owner.agent_create,
                                Method::HarnessesPrepare => projection.owner.harness_prepare,
                                Method::HarnessesList => harness_list,
                                Method::HarnessesGet | Method::HarnessesDiff => harness_reads,
                                Method::AgentsSend => {
                                    projection.owner.agent_send
                                        && control.has_foreground_agent_send()
                                }
                                Method::JobsList => {
                                    capabilities.jobs_list_finite || capabilities.jobs_list_turns
                                }
                                Method::JobsGet => {
                                    capabilities.jobs_list_finite
                                        || watch
                                        || capabilities.jobs_alarm_lifecycle
                                        || capabilities.jobs_get_agent
                                        || capabilities.jobs_turn_observation
                                        || capabilities.jobs_child_turn.is_some()
                                }
                                Method::JobsCancel => {
                                    capabilities.jobs_cancel_finite
                                        || capabilities.jobs_cancel_turn
                                        || capabilities.jobs_cancel_alarm
                                        || (watch && projection.owner.methods.writes.cancel)
                                }
                                Method::EventsRead => capabilities.watch_events,
                                Method::EventsSubscribe => {
                                    projection.owner.subscribe_watch && capabilities.watch_events
                                }
                                Method::FsWatch => projection.owner.register_watch,
                                Method::Alarm => capabilities.register_alarm,
                                _ => projection.owner.methods.writes.allows(*method),
                            }
                    })
                });
            }
            response
        })
    };
    worker.await.unwrap_or_else(|_| {
        if mutating {
            ControlResponse::error(
                id,
                aw_control::ControlError::new(
                    ErrorCode::UnknownOutcome,
                    "local Control worker stopped; inspect original custody",
                    aw_control::EffectState::Unknown,
                )
                .expect("bounded static error"),
            )
        } else {
            reject_control(
                id,
                ErrorCode::Unavailable,
                "local Control worker unavailable",
            )
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_turn_cancel_selects_one_target_and_has_no_observation_grant() {
        let turn = TurnRef::new("/d:local/i:owner/p:app/a:child/t:1").unwrap();
        let later = TurnRef::new("/d:local/i:owner/p:app/a:child/t:2").unwrap();
        let cancel = |turn: TurnRef| {
            Call::JobsCancel(aw_control::CancelJobRequest {
                target: turn.into(),
                expected_revision: None,
            })
        };
        for send_key in [None, Some(OperationKey::new("follow-up").unwrap())] {
            let selection = |method| ChildSelection::Turn {
                method,
                creation_key: OperationKey::new("child").unwrap(),
                send_key: send_key.clone(),
                turn: turn.clone(),
            };
            let writer = selection(ChildTurnMethod::Cancel);
            assert!(writer.exclusive());
            assert!(writer.allows(&cancel(turn.clone())));
            assert!(!writer.allows(&cancel(later.clone())));
            assert!(!writer.allows(&Call::JobsGet(turn.clone().into())));
            let reader = selection(ChildTurnMethod::Observe);
            assert!(reader.allows(&Call::JobsGet(turn.clone().into())));
            assert!(!reader.allows(&cancel(turn.clone())));
        }
    }
}
