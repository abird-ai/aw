//! Same-machine, same-UID attachment to the EXISTING AppState/Agent/store.
//! Authentication never comes from a request's actor field or a browser cookie.
use super::*;
use aw_client::{
    framing,
    local::BoundSocket,
    protocol::{self, Command, Packet, PromptInput, Request, Response},
};
use tokio::net::UnixStream;

mod control;
#[cfg(feature = "mcp-server")]
mod tasks;

const CONNECTIONS: usize = 16;
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
const IDLE_TIMEOUT: Duration = Duration::from_secs(30 * 60);

pub(super) async fn serve(
    app: AppState,
    bound: BoundSocket,
    selection: LocalControlOptions,
) -> Result<()> {
    let uid = app
        .0
        .local_owner_uid
        .ok_or(Error::Denied("local owner capability absent"))?;
    let slots = Arc::new(Semaphore::new(CONNECTIONS));
    let mut children = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            biased;
            _ = app.0.shutdown.cancelled() => break,
            Some(_) = children.join_next(), if !children.is_empty() => {},
            accepted = bound.listener.accept() => {
                let (socket, _) = accepted?;
                // Kernel identity is checked before allocating a request buffer.
                if socket.peer_cred().map_or(true, |cred| cred.uid() != uid) { continue; }
                let Ok(permit) = slots.clone().try_acquire_owned() else { continue };
                let app = AppState(app.0.clone(), Authority::Local(uid));
                children.spawn(async move {
                    let _permit = permit;
                    // Protocol errors close only this connection, not the owner.
                    let _ = connection(app, socket, selection).await;
                });
            }
        }
    }
    children.abort_all();
    while children.join_next().await.is_some() {}
    drop(bound); // removes only our original socket inode
    Ok(())
}

async fn send(socket: &mut UnixStream, id: u64, packet: Packet) -> aw_client::Result<()> {
    tokio::time::timeout(
        WRITE_TIMEOUT,
        framing::write(
            socket,
            &Response {
                version: protocol::VERSION,
                id,
                packet,
            },
            protocol::MAX_RESPONSE_BYTES,
        ),
    )
    .await
    .map_err(|_| aw_client::Error::Timeout)?
}
fn failure(error: ApiError) -> Packet {
    Packet::Error {
        code: error.0.as_u16(),
        message: error.1.to_owned(),
    }
}
fn as_value<T: Serialize>(value: T) -> ApiResult<serde_json::Value> {
    serde_json::to_value(value).map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "cannot serialize owner result",
        )
    })
}
fn hello(
    app: &AppState,
    control: Option<&LocalControl>,
    selection: LocalControlOptions,
) -> aw_client::protocol::Hello {
    let mut capabilities = vec![
        "snapshot".into(),
        "prompt".into(),
        "prompt-receipt".into(),
        "follow".into(),
        "current-accounts".into(),
        "history-inspection".into(),
        "context-flow-v1".into(),
    ];
    #[cfg(feature = "structured-output")]
    capabilities.push("prompt-output-schema".into());
    if prompt_history::native_available(app) {
        capabilities.push(protocol::PROMPT_HISTORY.into());
    }
    // The full v1 profile already fills the legacy client's 32-name limit.
    let mut extensions = Vec::new();
    if followup_queue::native_available(app) {
        extensions.extend([
            protocol::QUEUE_STATUS.into(),
            protocol::QUEUE_CONTROL.into(),
        ]);
    }
    if app.0.session.store.is_some() {
        capabilities.extend([
            protocol::PROMPT_STEER.into(),
            protocol::PROMPT_FOLLOWUP.into(),
            protocol::PROMPT_QUESTION.into(),
        ]);
        if !app.0.owned_sessions_only {
            capabilities.push(protocol::PROMPT_APPROVAL.into());
            capabilities.extend([
                protocol::SAVED_PROMPT_STATUS.into(),
                protocol::SAVED_PROMPT_FOLLOW.into(),
                protocol::AGENT_HISTORY_INSPECT.into(),
                protocol::AGENT_OPEN.into(),
            ]);
            if cfg!(target_os = "linux") {
                capabilities.extend([
                    protocol::PROMPT_RESUME.into(),
                    protocol::SAVED_PROMPT_RESUME.into(),
                    protocol::SAVED_PROMPT_SUBMIT.into(),
                ]);
            }
        }
    }
    if let Some(control) = control {
        capabilities.extend([
            protocol::CONTROL_V2.into(),
            protocol::CONTROL_JOB_TARGETS.into(),
        ]);
        if selection.child_agents && control.has_persistent_store() {
            capabilities.push(protocol::CONTROL_CHILD_AGENT.into());
        }
        if selection.child_history && control.has_persistent_store() {
            capabilities.push(protocol::CONTROL_CHILD_HISTORY.into());
        }
        if selection.child_turns && control.has_persistent_store() {
            capabilities.push(protocol::CONTROL_CHILD_TURN.into());
            capabilities.push(protocol::CONTROL_CHILD_SEND_TURN.into());
        }
        if selection.child_cancel
            && selection.methods.writes.cancel
            && control.has_persistent_store()
        {
            capabilities.push(protocol::CONTROL_CHILD_CANCEL.into());
        }
        if selection.agent_send && selection.child_send && control.has_persistent_store() {
            capabilities.push(protocol::CONTROL_CHILD_SEND.into());
            if control.supports_child_send_resume() {
                capabilities.push(protocol::CONTROL_CHILD_RESUME.into());
            }
        }
        if selection.harness_activate && control.has_persistent_store() {
            capabilities.push(protocol::CONTROL_CHILD_HARNESS.into());
        }
        if selection.turn_history {
            capabilities.push(protocol::CONTROL_TURN_TIMELINE.into());
        }
        #[cfg(feature = "mcp-server")]
        if tasks::available(control, selection) {
            capabilities.push(protocol::MCP_TASKS.into());
        }
    }
    aw_client::protocol::Hello {
        protocol: protocol::VERSION,
        instance: lock(&app.0.session.state).snapshot.instance.clone(),
        principal: app.0.session.actor.as_str().to_owned(),
        owner_uid: app.0.local_owner_uid.unwrap_or(u32::MAX),
        package_version: env!("CARGO_PKG_VERSION").into(),
        capabilities,
        extensions,
        shared_active_view: true,
        inference_location: "explicit per-prompt registered accounts; personal-device custody requires an enabled authorized device link".into(),
    }
}
async fn connection(
    app: AppState,
    mut socket: UnixStream,
    selection: LocalControlOptions,
) -> aw_client::Result<()> {
    let mut reader = framing::Reader::new();
    let first: Request = tokio::time::timeout(
        Duration::from_secs(5),
        reader.next(&mut socket, protocol::MAX_REQUEST_BYTES),
    )
    .await
    .map_err(|_| aw_client::Error::Timeout)??
    .ok_or(aw_client::Error::Closed)?;
    if first.version != protocol::VERSION
        || first.id != 1
        || first.expected_instance.is_some()
        || !matches!(first.command, Command::Hello)
    {
        send(
            &mut socket,
            first.id,
            Packet::Error {
                code: 400,
                message: "versioned hello must be first".into(),
            },
        )
        .await?;
        return Ok(());
    }
    let greeting = hello(&app, app.0.local_control.read().await.as_ref(), selection);
    send(
        &mut socket,
        first.id,
        Packet::Result {
            value: serde_json::to_value(greeting)
                .map_err(|_| aw_client::Error::Protocol("hello serialization failed"))?,
        },
    )
    .await?;
    let mut previous = first.id;
    loop {
        let next = tokio::select! {
            _ = app.0.shutdown.cancelled() => return Ok(()),
            value = tokio::time::timeout(IDLE_TIMEOUT, reader.next::<_, Request>(&mut socket, protocol::MAX_REQUEST_BYTES)) => value,
        }.map_err(|_| aw_client::Error::Timeout)??;
        let Some(request) = next else { return Ok(()) };
        if request.version != protocol::VERSION
            || request.id <= previous
            || request.id == 0
            || matches!(request.command, Command::Hello)
        {
            send(
                &mut socket,
                request.id,
                Packet::Error {
                    code: 400,
                    message: "invalid request sequence/version".into(),
                },
            )
            .await?;
            return Ok(());
        }
        previous = request.id;
        let instance = lock(&app.0.session.state).snapshot.instance.clone();
        if request.expected_instance.as_deref() != Some(instance.as_str()) || !auth_alive(&app) {
            send(
                &mut socket,
                request.id,
                Packet::Error {
                    code: 409,
                    message:
                        "owner changed or stopped; reconnect and inspect, never blindly resend"
                            .into(),
                },
            )
            .await?;
            continue;
        }
        if request.command.validate().is_err() {
            send(
                &mut socket,
                request.id,
                Packet::Error {
                    code: 400,
                    message: "invalid bounded command".into(),
                },
            )
            .await?;
            continue;
        }
        if let Command::Follow { run_id } = &request.command {
            follow(&app, &mut socket, request.id, *run_id, None).await?;
            continue;
        }
        if let Command::FollowSavedPrompt { locator } = request.command {
            follow_saved_prompt(&app, &mut socket, request.id, locator).await?;
            continue;
        }
        #[cfg(feature = "mcp-server")]
        if let Command::AttachMcpTasks { origin } = &request.command {
            let server = match tasks::bind(&app, origin, selection).await {
                Ok(server) => server,
                Err(error) => {
                    send(&mut socket, request.id, failure(error)).await?;
                    continue;
                }
            };
            let value = as_value(protocol::ControlAttachment {
                origin: origin.clone(),
            })
            .map_err(|_| aw_client::Error::Protocol("cannot encode MCP binding"))?;
            send(&mut socket, request.id, Packet::Result { value }).await?;
            let (read, write) = socket.into_split();
            return server
                .serve(read, write)
                .await
                .map_err(|_| aw_client::Error::Protocol("MCP Tasks connection ended"));
        }
        if let Some((origin, accepted)) = request.command.control_upgrade() {
            let projection = control::Projection::new(selection, accepted);
            let selected = match &request.command {
                Command::AttachChildTurn { creation_key, .. } if selection.child_turns => {
                    control::binding_for_child_turn(
                        &app,
                        origin,
                        projection,
                        creation_key.clone(),
                        None,
                        control::ChildTurnMethod::Observe,
                    )
                    .await
                }
                Command::AttachChild {
                    creation_key,
                    send_key: Some(send_key),
                    ..
                } if selection.child_turns => {
                    control::binding_for_child_turn(
                        &app,
                        origin,
                        projection,
                        creation_key.clone(),
                        Some(send_key.clone()),
                        control::ChildTurnMethod::Observe,
                    )
                    .await
                }
                Command::AttachChild {
                    creation_key,
                    send_key: None,
                    ..
                } if selection.child_send && selection.agent_send => {
                    control::binding_for_child_agent(
                        &app,
                        origin,
                        projection,
                        creation_key.clone(),
                        control::ChildAgentMethod::Send,
                    )
                    .await
                }
                Command::AttachChildResume {
                    creation_key,
                    send_key,
                    ..
                } if selection.child_send && selection.agent_send => {
                    control::binding_for_child_agent(
                        &app,
                        origin,
                        projection,
                        creation_key.clone(),
                        control::ChildAgentMethod::Resume(send_key.clone()),
                    )
                    .await
                }
                Command::AttachChildCancel {
                    creation_key,
                    send_key,
                    ..
                } if selection.child_cancel && selection.methods.writes.cancel => {
                    control::binding_for_child_turn(
                        &app,
                        origin,
                        projection,
                        creation_key.clone(),
                        send_key.clone(),
                        control::ChildTurnMethod::Cancel,
                    )
                    .await
                }
                Command::AttachChildAgent { creation_key, .. } if selection.child_agents => {
                    control::binding_for_child_agent(
                        &app,
                        origin,
                        projection,
                        creation_key.clone(),
                        control::ChildAgentMethod::Observe,
                    )
                    .await
                }
                Command::AttachChildHistory { creation_key, .. } if selection.child_history => {
                    control::binding_for_child_agent(
                        &app,
                        origin,
                        projection,
                        creation_key.clone(),
                        control::ChildAgentMethod::History,
                    )
                    .await
                }
                Command::AttachChildHarness { creation_key, .. } if selection.harness_activate => {
                    control::binding_for_child_agent(
                        &app,
                        origin,
                        projection,
                        creation_key.clone(),
                        control::ChildAgentMethod::Activate,
                    )
                    .await
                }
                Command::AttachChild { .. }
                | Command::AttachChildResume { .. }
                | Command::AttachChildTurn { .. }
                | Command::AttachChildCancel { .. }
                | Command::AttachChildAgent { .. }
                | Command::AttachChildHistory { .. }
                | Command::AttachChildHarness { .. } => Err(ApiError(
                    StatusCode::CONFLICT,
                    "selected child operation unavailable",
                )),
                _ => control::binding(&app, Some(origin), projection).await,
            };
            let binding = match selected {
                Ok(binding) => binding,
                Err(error) => {
                    send(&mut socket, request.id, failure(error)).await?;
                    continue;
                }
            };
            let value = serde_json::to_value(protocol::ControlAttachment {
                origin: binding.description.origin_agent_ref.clone(),
            })
            .map_err(|_| aw_client::Error::Protocol("cannot encode Control binding"))?;
            send(&mut socket, request.id, Packet::Result { value }).await?;
            return control::serve(&app, socket, binding, projection).await;
        }
        let result = dispatch(&app, request.command).await;
        let packet = match result {
            Ok(value) => Packet::Result { value },
            Err(e) => failure(e),
        };
        // Large views fail explicitly; no truncated successful result.
        if serde_json::to_vec(&packet)
            .map_or(true, |p| p.len() + 128 > protocol::MAX_RESPONSE_BYTES)
        {
            send(
                &mut socket,
                request.id,
                Packet::Error {
                    code: 413,
                    message: "owner view exceeds native frame limit".into(),
                },
            )
            .await?;
        } else {
            send(&mut socket, request.id, packet).await?;
        }
    }
}
fn prompt_command(p: PromptInput) -> ApiResult<PromptCommand> {
    #[cfg(not(feature = "structured-output"))]
    if p.output_schema.is_some() {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "structured answers unavailable in this build",
        ));
    }
    Ok(PromptCommand {
        resume_revision: None,
        canonical_agent: None,
        #[cfg(feature = "surfaces")]
        expected_draft_scope: None,
        #[cfg(feature = "surfaces")]
        reviewed_file: None,
        #[cfg(feature = "prompt-media")]
        attachments: Vec::new(),
        #[cfg(feature = "structured-output")]
        output_schema: p
            .output_schema
            .as_ref()
            .map(serde_json::value::to_raw_value)
            .transpose()
            .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid output schema"))?,
        request_id: p.request_id,
        expected_revision: p.expected_revision,
        prompt: p.prompt,
        account_id: Some(p.account_id),
        model: Some(p.model),
        session_id: p.session_id,
        branch_id: p.branch_id,
        retry_operation_id: p.retry_operation_id,
    })
}
async fn dispatch(app: &AppState, command: Command) -> ApiResult<serde_json::Value> {
    if !auth_alive(app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "local owner stopped"));
    }
    match command {
        Command::Context {
            expected_revision,
            command,
        } => {
            let command = serde_json::from_value(command)
                .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid typed context command"))?;
            let response = context_flow::action(
                Extension(app.clone()),
                Ok(Json(context_flow::RequestBody {
                    expected_revision,
                    command,
                })),
            )
            .await?;
            let bytes = axum::body::to_bytes(response.into_body(), protocol::MAX_RESPONSE_BYTES)
                .await
                .map_err(|_| ApiError(StatusCode::PAYLOAD_TOO_LARGE, "context result too large"))?;
            serde_json::from_slice(&bytes)
                .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid context result"))
        }
        Command::ContextCancel { request_id } => Ok(context_flow::cancel_job(
            Extension(app.clone()),
            Ok(Json(context_flow::CancelJob { request_id })),
        )
        .await?
        .0),
        Command::Snapshot => as_value(snapshot(Extension(app.clone())).await?.0),
        Command::Accounts => as_value(accounts(Extension(app.clone())).await?.0),
        Command::Sessions => {
            let response = session_list(Extension(app.clone())).await?;
            let bytes = axum::body::to_bytes(response.into_body(), protocol::MAX_RESPONSE_BYTES)
                .await
                .map_err(|_| {
                    ApiError(StatusCode::PAYLOAD_TOO_LARGE, "session catalog too large")
                })?;
            serde_json::from_slice(&bytes)
                .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid session catalog"))
        }
        Command::Branches => Ok(branch_list(Extension(app.clone())).await?.0),
        Command::Tree => Ok(tree_view(Extension(app.clone())).await?.0),
        Command::Usage => as_value(stored_usage(Extension(app.clone())).await?.0),
        Command::Prompt(p) => {
            let (_, Json(receipt)) =
                prompt(Extension(app.clone()), Ok(Json(prompt_command(p)?))).await?;
            as_value(receipt)
        }
        Command::ResumePrompt {
            original,
            expected_revision,
        } => resume_prompt(app, original, expected_revision).await,
        Command::SubmitSavedPrompt { locator } => {
            let store = private_native_store(app)?;
            let (original, Some(agent_ref)) =
                resolve_saved_prompt(&store, &app.0.session.actor, locator).await?
            else {
                return Err(ApiError(
                    StatusCode::BAD_REQUEST,
                    "v2 prompt locator required",
                ));
            };
            let mut command = prompt_command(original)?;
            command.canonical_agent = Some(agent_ref);
            let (_, Json(receipt)) = submit_prompt(app.clone(), command).await?;
            as_value(receipt)
        }
        Command::PromptStatus { original } => receipt_status(app, original).await,
        Command::SavedPromptStatus { locator } => saved_prompt_status(app, locator).await,
        Command::ResumeSavedPrompt {
            locator,
            expected_revision,
        } => {
            let store = private_native_store(app)?;
            let (original, _) = resolve_saved_prompt(&store, &app.0.session.actor, locator).await?;
            resume_prompt(app, original, expected_revision).await
        }
        Command::PromptReceipt { request_id } => read_prompt_receipt(app, request_id).await,
        Command::PromptHistory(query) => as_value(prompt_history::native(app, query).await?),
        Command::QueueStatus(query) => as_value(followup_queue::native(app, query, None).await?),
        Command::QueueControl { target, change } => {
            as_value(followup_queue::native(app, target, Some(change)).await?)
        }
        Command::Steer(command) => as_value(composer_input::native_steer(app, command).await?),
        Command::Followup(command) => {
            as_value(composer_input::native_followup(app, command).await?)
        }
        Command::Question(command) => composer_input::question::execute_command(app, command).await,
        Command::Approval(command) => approval::execute_command(app, command).await,
        Command::Cancel { run_id } => Ok(cancel(
            Extension(app.clone()),
            Ok(Json(CancelCommand {
                run_id,
                expected_instance: None,
            })),
        )
        .await?
        .0),
        Command::Reset { expected_revision } => as_value(
            reset(
                Extension(app.clone()),
                Ok(Json(ResetCommand { expected_revision })),
            )
            .await?
            .0,
        ),
        Command::Open {
            expected_revision,
            session_id,
            branch,
        } => as_value(
            change_view(app, expected_revision, ViewChange::Open(session_id, branch))
                .await?
                .0,
        ),
        Command::OpenAgent {
            expected_revision,
            agent_ref,
        } => {
            private_native_store(app)?;
            as_value(
                change_view(app, expected_revision, ViewChange::OpenAgent(agent_ref))
                    .await?
                    .0,
            )
        }
        Command::Fork {
            expected_revision,
            name,
            at_node,
        } => as_value(
            change_view(app, expected_revision, ViewChange::Fork(name, at_node))
                .await?
                .0,
        ),
        Command::Checkpoint {
            expected_revision,
            summary,
        } => as_value(
            change_view(app, expected_revision, ViewChange::Checkpoint(summary))
                .await?
                .0,
        ),
        Command::Acknowledge {
            expected_revision,
            confirmed_inspected,
        } => as_value(
            acknowledge(
                Extension(app.clone()),
                Ok(Json(AcknowledgeCommand {
                    expected_revision,
                    confirmed_inspected,
                    expected_instance: None,
                    session_id: None,
                    branch_id: None,
                })),
            )
            .await?
            .0,
        ),
        Command::Inspect { session_id, branch } => {
            let current = current_persistence(app)?;
            let view = store_work(move || {
                // Reading a permitted branch does NOT install a journal, switch
                // the agent, reconstruct credentials or perform provider work.
                let (view, _) = current.store.activate(&current.actor, &session_id, &branch)?;
                Ok(serde_json::json!({"inspection_only":true,
                    "session":{"id":view.session.id,"title":view.session.title,"directory":view.session.binding.working_directory,"imported":view.session.imported},
                    "branch":view.branch,"history":view.history}))
            }).await?;
            Ok(view)
        }
        Command::InspectAgentHistory { agent_ref } => {
            let store = private_native_store(app)?;
            let actor = app.0.session.actor.clone();
            let (agent_ref, title, history) = store_work(move || {
                let (title, history) =
                    store.inspect_local_agent_history(&actor, agent_ref.as_str())?;
                Ok((agent_ref, title, history))
            })
            .await?;
            require_native_read_authority(app)?;
            as_value(crate::presentation::agent_history_inspection(
                agent_ref.as_str(),
                title,
                history,
            ))
        }
        Command::ControlOrigin => {
            let binding = control::binding(app, None, control::Projection::default()).await?;
            as_value(protocol::ControlAttachment {
                origin: binding.description.origin_agent_ref,
            })
        }
        Command::Hello
        | Command::AttachControl { .. }
        | Command::AttachControlWith { .. }
        | Command::AttachChildTurn { .. }
        | Command::AttachChild { .. }
        | Command::AttachChildResume { .. }
        | Command::AttachChildHarness { .. }
        | Command::AttachChildCancel { .. }
        | Command::AttachChildAgent { .. }
        | Command::AttachChildHistory { .. }
        | Command::AttachMcpTasks { .. }
        | Command::Follow { .. }
        | Command::FollowSavedPrompt { .. } => Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid dispatcher command",
        )),
    }
}
async fn receipt_fingerprint(
    app: &AppState,
    input: PromptInput,
) -> ApiResult<(PromptCommand, [u8; 32])> {
    let command = prompt_command(input)?;
    let account = command
        .account_id
        .as_deref()
        .ok_or(ApiError(StatusCode::BAD_REQUEST, "account required"))?;
    let model = command
        .model
        .as_deref()
        .ok_or(ApiError(StatusCode::BAD_REQUEST, "model required"))?;
    let fingerprint =
        prompt_input::fingerprint(&command, account, model, app.0.session.actor.as_str())?;
    let (command, _, fingerprint) = prompt_input::prepare(command, fingerprint).await?;
    Ok((command, fingerprint))
}

fn durable_prompt_status(found: Option<(aw_store::WebReceipt, Option<Turn>)>) -> serde_json::Value {
    match found {
        Some((receipt, turn)) => serde_json::json!({
            "found":true,"receipt":receipt,
            "completion":turn.as_ref().map(|t|serde_json::json!({"turn_id":t.id,"outcome":t.outcome,"error":t.error,"needs_reconciliation":t.needs_reconciliation})),
            "turn":turn,"durable":true,
        }),
        None => {
            serde_json::json!({"found":false,"receipt":null,"completion":null,"turn":null,"durable":true})
        }
    }
}

fn require_native_read_authority(app: &AppState) -> ApiResult<()> {
    if !auth_alive(app) {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "session expired before disclosure",
        ));
    }
    Ok(())
}

async fn resume_prompt(
    app: &AppState,
    original: PromptInput,
    expected_revision: u64,
) -> ApiResult<serde_json::Value> {
    let mut command = prompt_command(original)?;
    command.resume_revision = Some(expected_revision);
    let (_, Json(receipt)) = submit_prompt(app.clone(), command).await?;
    as_value(receipt)
}

fn private_native_store(app: &AppState) -> ApiResult<SessionStore> {
    if app.0.owned_sessions_only {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "private durable owner required",
        ));
    }
    current_store(app)
}

async fn resolve_saved_prompt(
    store: &SessionStore,
    actor: &PrincipalId,
    locator: protocol::SavedPromptLocator,
) -> ApiResult<(PromptInput, Option<aw_control::AgentRef>)> {
    use protocol::SavedPromptLocator;
    let (expected_agent, mut original) = match locator {
        SavedPromptLocator::V1 { original } => (None, original),
        SavedPromptLocator::V2 {
            agent_ref,
            original,
        } => (Some(agent_ref), original),
    };
    if let Some(reference) = &expected_agent {
        if original.session_id.is_some() || original.branch_id.is_some() {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "mixed saved prompt targets",
            ));
        }
        let owner = store.clone();
        let caller = actor.clone();
        let reference = reference.clone();
        let binding =
            store_work(move || owner.agent_execution_binding(&caller, reference.as_str())).await?;
        original.session_id = Some(binding.session_id().to_owned());
        original.branch_id = Some(binding.branch_id().to_owned());
    }
    Ok((original, expected_agent))
}

type SavedPromptResult = (String, aw_store::WebReceipt, Option<Turn>);

async fn read_saved_prompt(
    app: &AppState,
    locator: protocol::SavedPromptLocator,
) -> ApiResult<Option<SavedPromptResult>> {
    let store = private_native_store(app)?;
    let actor = app.0.session.actor.clone();
    let (original, expected_agent) = resolve_saved_prompt(&store, &actor, locator).await?;
    let (command, fingerprint) = receipt_fingerprint(app, original).await?;
    let Some((session, branch)) = command.session_id.zip(command.branch_id) else {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "original saved prompt target required",
        ));
    };
    let digest = format!("{:x}", sha2::digest::Output::<Sha256>::from(fingerprint));
    let found = store_work(move || {
        store.web_saved_prompt_result(&actor, &command.request_id, &digest, (&session, &branch))
    })
    .await?;
    require_native_read_authority(app)?;
    if expected_agent
        .as_ref()
        .zip(found.as_ref())
        .is_some_and(|(expected, (agent_ref, _, _))| expected.as_str() != agent_ref)
    {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "original Agent locator changed",
        ));
    }
    Ok(found)
}

async fn saved_prompt_status(
    app: &AppState,
    locator: protocol::SavedPromptLocator,
) -> ApiResult<serde_json::Value> {
    Ok(project_saved_prompt(read_saved_prompt(app, locator).await?))
}

fn project_saved_prompt(found: Option<SavedPromptResult>) -> serde_json::Value {
    let Some((agent_ref, receipt, turn)) = found else {
        return durable_prompt_status(None);
    };
    let mut status = durable_prompt_status(Some((receipt, turn)));
    status["agent_ref"] = agent_ref.into();
    if let Some(receipt) = status["receipt"].as_object_mut() {
        receipt.remove("session_id");
        receipt.remove("branch_id");
        receipt.remove("native_run_id");
    }
    status
}

async fn receipt_status(app: &AppState, original: PromptInput) -> ApiResult<serde_json::Value> {
    let (command, fingerprint) = receipt_fingerprint(app, original).await?;
    // A configured Store survives an unsaved view; that view cannot become the
    // authority for lookup of an already accepted durable prompt.
    let store = app.0.session.store.clone();
    if let Some(store) = &store {
        let digest = format!("{:x}", sha2::digest::Output::<Sha256>::from(fingerprint));
        let store = store.clone();
        let actor = app.0.session.actor.clone();
        let request = command.request_id.clone();
        let owned_only = app.0.owned_sessions_only;
        let found = store_work(move || {
            let result = store.web_result(&actor, &request, &digest)?;
            if let Some((receipt, _)) = &result {
                if owned_only && store.session(&actor, &receipt.session_id)?.owner != actor {
                    return Err(Error::Denied(
                        "receipt outside participant's private history",
                    ));
                }
            }
            Ok(result)
        })
        .await?;
        require_native_read_authority(app)?;
        if found.is_some() || command.session_id.is_some() {
            return Ok(durable_prompt_status(found));
        }
    }
    require_native_read_authority(app)?;
    let key = format!("{}:{}", app.0.session.actor.as_str(), command.request_id);
    let state = lock(&app.0.session.state);
    match state.receipts.get(&key) {
        Some((prior, receipt)) if prior == &fingerprint => Ok(
            serde_json::json!({"found":true,"receipt":receipt,"completion":state.completions.get(&receipt.run_id),"turn":null,"durable":false}),
        ),
        Some(_) => Err(ApiError(
            StatusCode::CONFLICT,
            "request ID belongs to different input",
        )),
        None => Ok(
            serde_json::json!({"found":false,"receipt":null,"completion":null,"turn":null,"durable":false}),
        ),
    }
}
async fn follow_saved_prompt(
    app: &AppState,
    socket: &mut UnixStream,
    id: u64,
    locator: protocol::SavedPromptLocator,
) -> aw_client::Result<()> {
    let found = match read_saved_prompt(app, locator).await {
        Ok(found) => found,
        Err(error) => return send(socket, id, failure(error)).await,
    };
    let found = match found {
        Some((_, receipt, _))
            if receipt.state == "accepted"
                && matches_saved_follow(&lock(&app.0.session.state).snapshot, &receipt) =>
        {
            return follow(app, socket, id, receipt.run_id, Some(Arc::new(receipt))).await;
        }
        found => found,
    };
    let value = protocol::SavedPromptFollow::Status(project_saved_prompt(found));
    send(
        socket,
        id,
        Packet::Result {
            value: serde_json::json!(value),
        },
    )
    .await
}

fn matches_saved_follow(snapshot: &Snapshot, receipt: &aw_store::WebReceipt) -> bool {
    snapshot
        .pending
        .as_ref()
        .is_some_and(|p| p.run_id == receipt.run_id)
        && snapshot.saved.as_ref().is_some_and(|saved| {
            saved.session_id == receipt.session_id && saved.branch_id == receipt.branch_id
        })
}

async fn follow_visible(
    app: &AppState,
    exact: Option<&Arc<aw_store::WebReceipt>>,
) -> ApiResult<()> {
    let Some(receipt) = exact else {
        return context_flow::visible(app).await;
    };
    let receipt = receipt.clone();
    let store = current_store(app)?;
    let actor = app.0.session.actor.clone();
    store_work(move || {
        store.require_saved_prompt_view(&actor, (&receipt.session_id, &receipt.branch_id))
    })
    .await?;
    require_native_read_authority(app)
}

async fn send_snapshot(
    app: &AppState,
    socket: &mut UnixStream,
    id: u64,
    run_id: u64,
    exact: Option<&aw_store::WebReceipt>,
) -> aw_client::Result<Option<u64>> {
    let snapshot = snapshot(Extension(app.clone()))
        .await
        .map_err(|_| aw_client::Error::Protocol("current derived context access denied"))?
        .0;
    if exact.is_some_and(|receipt| !matches_saved_follow(&snapshot, receipt)) {
        return Ok(None);
    }
    send(
        socket,
        id,
        Packet::Event {
            sequence: snapshot.sequence,
            event: "snapshot".into(),
            data: serde_json::to_value(&snapshot)
                .map_err(|_| aw_client::Error::Protocol("snapshot serialization failed"))?,
        },
    )
    .await?;
    Ok(snapshot
        .pending
        .is_some_and(|p| p.run_id == run_id)
        .then_some(snapshot.sequence))
}

async fn revoked_follow(socket: &mut UnixStream, id: u64) -> aw_client::Result<()> {
    send(
        socket,
        id,
        Packet::End {
            reason: "context_revoked; discard cached derived content".into(),
        },
    )
    .await
}

async fn follow(
    app: &AppState,
    socket: &mut UnixStream,
    id: u64,
    run_id: u64,
    exact: Option<Arc<aw_store::WebReceipt>>,
) -> aw_client::Result<()> {
    let permit = match app.0.event_slots.clone().try_acquire_owned() {
        Ok(permit) => permit,
        Err(_) => {
            return send(
                socket,
                id,
                Packet::Error {
                    code: 429,
                    message: "too many event observers".into(),
                },
            )
            .await;
        }
    };
    let _permit = permit;
    // Subscribe BEFORE snapshot to establish a high-water mark, as with SSE.
    let mut receiver = app.0.session.events.subscribe();
    // SavedPromptFollow::Following has the same acknowledgement as legacy Follow.
    send(
        socket,
        id,
        Packet::Result {
            value: serde_json::json!(protocol::SavedPromptFollow::Following(run_id)),
        },
    )
    .await?;
    if exact.is_some() && follow_visible(app, exact.as_ref()).await.is_err() {
        return revoked_follow(socket, id).await;
    }
    let mut last = send_snapshot(app, socket, id, run_id, exact.as_deref()).await?;
    while let Some(sequence) = last {
        let event = tokio::select! {
            _ = app.0.shutdown.cancelled() => return send(socket,id,Packet::End{reason:"owner_stopping; execution outcome may need recovery".into()}).await,
            value = receiver.recv() => Some(value),
            _ = tokio::time::sleep(Duration::from_secs(15)) => None,
        };
        if follow_visible(app, exact.as_ref()).await.is_err() {
            return revoked_follow(socket, id).await;
        }
        if exact.as_ref().is_some_and(|receipt| {
            !matches_saved_follow(&lock(&app.0.session.state).snapshot, receipt)
        }) {
            break;
        }
        match event {
            None => {
                send(
                    socket,
                    id,
                    Packet::Event {
                        sequence,
                        event: "keepalive".into(),
                        data: serde_json::json!({}),
                    },
                )
                .await?
            }
            Some(Ok(event)) if event.kind == "auth_expired" => {} // browser-only authority; local peer remains authenticated
            Some(Ok(event)) if event.sequence <= sequence => {}
            Some(Ok(event))
                if event.kind == "delta"
                    && event.data.get("run_id").and_then(serde_json::Value::as_u64)
                        == Some(run_id) =>
            {
                last = Some(event.sequence);
                send(
                    socket,
                    id,
                    Packet::Event {
                        sequence: event.sequence,
                        event: "delta".into(),
                        data: event.data,
                    },
                )
                .await?;
            }
            Some(Ok(_)) | Some(Err(broadcast::error::RecvError::Lagged(_))) => {
                last = send_snapshot(app, socket, id, run_id, exact.as_deref()).await?;
            }
            Some(Err(broadcast::error::RecvError::Closed)) => return Ok(()),
        }
    }
    send(
        socket,
        id,
        Packet::End {
            reason: "requested_run_not_active; inspect correlated receipt/history".into(),
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_agent_core::{
        AgentOptions, CompletionFuture, CompletionMeta, DeltaSink, Message, Provider,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Fixture {
        calls: Arc<AtomicUsize>,
        delay: Duration,
        start: Option<Arc<tokio::sync::Notify>>,
    }
    impl Provider for Fixture {
        fn stream<'a>(
            &'a self,
            _messages: &'a [Message],
            _model: &'a str,
            sink: &'a mut DeltaSink<'_>,
        ) -> CompletionFuture<'a> {
            Box::pin(async move {
                self.calls.fetch_add(1, Ordering::SeqCst);
                if let Some(start) = &self.start {
                    start.notified().await;
                }
                sink("fixture ")?;
                tokio::time::sleep(self.delay).await;
                sink("answer")?;
                Ok(CompletionMeta {
                    finish_reason: "stop".into(),
                    ..Default::default()
                })
            })
        }
    }
    fn fixture_agent(
        actor: &PrincipalId,
        calls: Arc<AtomicUsize>,
        start: Option<Arc<tokio::sync::Notify>>,
    ) -> Agent {
        let mut options = AgentOptions::new("fixture", "tiny");
        options.system_prompt = "test".into();
        Agent::builder(
            Arc::new(Fixture {
                calls,
                delay: Duration::from_millis(25),
                start,
            }),
            options,
        )
        .account(
            AccountDescriptor::personal("fixture", actor.clone(), "local", ["tiny".to_owned()]),
            actor.clone(),
            "local",
        )
        .build()
        .unwrap()
    }

    fn setup(durable: bool, local: bool) -> (AppState, Arc<AtomicUsize>) {
        let uid = aw_client::local::effective_uid().unwrap();
        let actor = PrincipalId::new(format!("unix:{uid}")).unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let agent = fixture_agent(&actor, calls.clone(), None);
        let persistence = if durable {
            let store = aw_store::SessionStore::in_memory().unwrap();
            Some(
                PersistentSession::create(
                    store,
                    actor,
                    aw_store::SessionBinding {
                        working_directory: "/tmp".into(),
                        tool_root: "/tmp".into(),
                        system_prompt: "test".into(),
                        profile_hint: "fixture".into(),
                        model_hint: "tiny".into(),
                        destination_fingerprint: "f".repeat(64),
                    },
                    "Native test",
                )
                .unwrap(),
            )
        } else {
            None
        };
        let (_, app) = application_configured(
            agent,
            persistence,
            None,
            SocketAddr::from(([127, 0, 0, 1], 8888)),
            &"b".repeat(64),
            local.then_some(uid),
        )
        .unwrap();
        (AppState(app.0, Authority::Local(uid)), calls)
    }
    async fn input(app: &AppState, id: &str) -> PromptInput {
        let view: protocol::Snapshot =
            serde_json::from_value(dispatch(app, Command::Snapshot).await.unwrap()).unwrap();
        view.prepare(id.into(), "A fixture request".into(), None)
            .unwrap()
    }
    async fn settled(app: &AppState) {
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if lock(&app.0.session.state).snapshot.pending.is_none() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
        .await
        .unwrap();
    }
    #[test]
    fn browser_owner_has_no_implicit_native_authority() {
        let (app, _) = setup(true, false);
        assert!(!auth_alive(&app));
        assert!(!prompt_history::native_available(&app));
        let browser = AppState(app.0, Authority::LocalWeb);
        assert!(!prompt_history::native_available(&browser));
    }
    #[test]
    fn local_authority_does_not_authenticate_browser() {
        let (app, _) = setup(false, true);
        assert!(auth_alive(&app));
        assert!(!auth_alive(&AppState(app.0.clone(), Authority::Browser)));
        assert!(!auth_alive(&AppState(app.0, Authority::Local(u32::MAX))));
    }
    #[test]
    fn handshake_contains_no_credentials_or_endpoints() {
        let (app, calls) = setup(false, true);
        let greeting = hello(&app, None, LocalControlOptions::default());
        assert!(!greeting
            .capabilities
            .iter()
            .any(|c| c == protocol::PROMPT_HISTORY));
        let value = serde_json::to_value(greeting).unwrap();
        assert!(value.get("extensions").is_none());
        assert_eq!(
            value["principal"],
            format!("unix:{}", aw_client::local::effective_uid().unwrap())
        );
        assert!(value.get("api_key").is_none());
        assert!(value.get("base_url").is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
    #[tokio::test]
    async fn receipt_lookup_never_dispatches() {
        let (app, calls) = setup(false, true);
        let p = input(&app, "missing").await;
        let result = dispatch(&app, Command::PromptStatus { original: p })
            .await
            .unwrap();
        assert_eq!(result["found"], false);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn resume_original_unstarted_text_after_owner_reopen() {
        use aw_store::{InputAdmissionState, SessionBinding, SessionStore, WebInputRequest};
        use aw_store_api::SessionBackend as _;

        struct Temp(std::path::PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        use std::os::unix::fs::DirBuilderExt;
        // Leave room for the Nix shell's TMPDIR in the 100-byte socket path.
        let path = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("aw-{}", &random_token().unwrap()[..24]));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .unwrap();
        let temp = Temp(path);
        let uid = aw_client::local::effective_uid().unwrap();
        let actor = PrincipalId::new(format!("unix:{uid}")).unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let binding = SessionBinding {
            working_directory: "/tmp".into(),
            tool_root: "/tmp".into(),
            system_prompt: "test".into(),
            profile_hint: "fixture".into(),
            model_hint: "tiny".into(),
            destination_fingerprint: "f".repeat(64),
        };
        let start = Arc::new(tokio::sync::Notify::new());
        let open = |persistence| {
            let (_, app) = application_configured(
                fixture_agent(&actor, calls.clone(), Some(start.clone())),
                Some(persistence),
                None,
                SocketAddr::from(([127, 0, 0, 1], 8888)),
                &"b".repeat(64),
                Some(uid),
            )
            .unwrap();
            AppState(app.0, Authority::Local(uid))
        };
        let attach = |app: &AppState, agent: &Agent| {
            let p = current_persistence(app).unwrap();
            let owner = crate::actor_owner::Service::attach_for_agent(
                p.store.clone(),
                p.handle.session_id(),
                &p.handle.branch().unwrap().id,
                agent,
            )
            .unwrap();
            *lock(&app.0.session.web_actor) = Some(owner.clone());
            owner
        };
        let (original, receipt, session, branch, original_input, digest, old_instance) = {
            let store = SessionStore::open(&temp.0).unwrap();
            let p =
                PersistentSession::create(store, actor.clone(), binding.clone(), "Native resume")
                    .unwrap();
            let session = p.handle.session_id().to_owned();
            let branch = p.handle.branch().unwrap().id;
            let app = open(p);
            let original = input(&app, "unstarted-original").await;
            let command = prompt_command(original.clone()).unwrap();
            let digest = prompt_input::fingerprint(
                &command,
                &original.account_id,
                &original.model,
                actor.as_str(),
            )
            .unwrap()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
            let agent = app.0.session.agent.lock().await;
            let owner = attach(&app, &agent);
            let selected = agent.default_selection().unwrap();
            let web = WebInputRequest {
                request_id: &original.request_id,
                fingerprint: &digest,
                view_revision: original.expected_revision + 1,
            };
            let receipt = owner
                .submit_web_text(
                    &agent,
                    &selected,
                    &original.prompt,
                    &web,
                    Default::default(),
                )
                .unwrap();
            let original_input = receipt.input_id.clone().unwrap();
            assert_eq!(
                owner.fact(&original_input).unwrap().state,
                InputAdmissionState::Accepted
            );
            assert_eq!(calls.load(Ordering::SeqCst), 0);
            let old_instance = lock(&app.0.session.state).snapshot.instance.clone();
            // Drop all original Runtime and Store custody before dispatch.
            (
                original,
                receipt,
                session,
                branch,
                original_input,
                digest,
                old_instance,
            )
        };
        let store = SessionStore::open(&temp.0).unwrap();
        let p = PersistentSession::open(
            store.clone(),
            actor.clone(),
            binding,
            &session,
            &branch,
            false,
        )
        .unwrap();
        let app = open(p);
        {
            let agent = app.0.session.agent.lock().await;
            attach(&app, &agent);
        }
        // Exercise the actual framed socket and SDK capability negotiation.
        let socket = temp.0.join("s");
        let bound = BoundSocket::bind(&socket).unwrap();
        let server = tokio::spawn(serve(app.clone(), bound, LocalControlOptions::default()));
        let mut client = aw_client::Client::connect(&socket).await.unwrap();
        for capability in [
            protocol::PROMPT_HISTORY,
            protocol::PROMPT_RESUME,
            protocol::SAVED_PROMPT_RESUME,
            protocol::SAVED_PROMPT_FOLLOW,
            protocol::SAVED_PROMPT_SUBMIT,
            protocol::AGENT_OPEN,
        ] {
            assert!(client.hello().capabilities.iter().any(|c| c == capability));
        }
        assert!(client
            .hello()
            .extensions
            .iter()
            .any(|c| c == protocol::QUEUE_STATUS));
        let interrupted: serde_json::Value = client
            .call(Command::PromptStatus {
                original: original.clone(),
            })
            .await
            .unwrap();
        assert_eq!(interrupted["receipt"]["state"], "interrupted");
        assert_eq!(interrupted["receipt"]["input_id"], original_input);
        assert!(interrupted["turn"].is_null());
        let migrated: serde_json::Value = client
            .call(Command::SavedPromptStatus {
                locator: protocol::SavedPromptLocator::V1 {
                    original: original.clone(),
                },
            })
            .await
            .unwrap();
        assert_eq!(migrated["receipt"]["input_id"], original_input);
        assert!(migrated["receipt"].get("session_id").is_none());
        assert!(migrated["receipt"].get("branch_id").is_none());
        let agent_ref = aw_control::AgentRef::new(migrated["agent_ref"].as_str().unwrap()).unwrap();
        let mut body = original.clone();
        body.session_id = None;
        body.branch_id = None;
        let locator = |agent_ref, original| protocol::SavedPromptLocator::V2 {
            agent_ref,
            original,
        };
        let saved_status = |agent_ref, original| Command::SavedPromptStatus {
            locator: locator(agent_ref, original),
        };
        let resume = |agent_ref, original, expected_revision| Command::ResumeSavedPrompt {
            locator: locator(agent_ref, original),
            expected_revision,
        };
        let canonical: serde_json::Value = client
            .call(saved_status(agent_ref.clone(), body.clone()))
            .await
            .unwrap();
        assert_eq!(canonical, migrated);
        let ordinary: serde_json::Value = client
            .call(Command::Prompt(original.clone()))
            .await
            .unwrap();
        assert_eq!(ordinary["state"], "interrupted");
        let revision = lock(&app.0.session.state).snapshot.revision;
        let queue = Command::QueueStatus(protocol::QueueStatusQuery {
            expected_instance: client.hello().instance.clone(),
            expected_revision: revision,
            session_id: session.clone(),
            branch_id: branch.clone(),
        });
        // Even a live private browser authority is not a verified local peer.
        let browser = AppState(app.0.clone(), Authority::LocalWeb);
        assert!(!followup_queue::native_available(&browser));
        assert_eq!(
            dispatch(&browser, queue.clone()).await.unwrap_err().0,
            StatusCode::FORBIDDEN
        );
        drop(browser);
        let report: serde_json::Value = client.call(queue).await.unwrap();
        assert_eq!(report["admission"]["held"], false);
        assert!(report["retries"].as_array().unwrap().is_empty());
        assert!(report.get("items").is_none());
        let mut changed = body.clone();
        changed.prompt.push_str(" changed");
        let mut missing = body.clone();
        missing.request_id = "missing".into();
        for (input, view_revision) in [
            (changed, revision),
            (missing, revision),
            (body.clone(), revision + 1),
        ] {
            assert!(matches!(
                client
                    .call::<serde_json::Value>(resume(agent_ref.clone(), input, view_revision))
                    .await,
                Err(aw_client::Error::Rejected { code: 409, .. })
            ));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 0);

        let accepted: serde_json::Value = client
            .call(resume(agent_ref.clone(), body.clone(), revision))
            .await
            .unwrap();
        assert_eq!(accepted["run_id"], receipt.run_id);
        assert_eq!(accepted["state"], "accepted");
        let replay: serde_json::Value = client
            .call(Command::ResumePrompt {
                original: original.clone(),
                expected_revision: revision,
            })
            .await
            .unwrap();
        assert_eq!(replay["run_id"], receipt.run_id);
        let instance = client.hello().instance.clone();
        assert_ne!(instance, old_instance);
        let saved = locator(agent_ref.clone(), body.clone());
        let cold = client
            .observe_saved_prompt(&old_instance, saved.clone(), |_| {
                panic!("replaced owner must not follow the active run")
            })
            .await
            .unwrap();
        assert_eq!(cold["receipt"]["state"], "accepted");
        let mut saw_snapshot = false;
        let canonical = tokio::time::timeout(
            Duration::from_secs(5),
            client.observe_saved_prompt(&instance, saved, |packet| {
                if let Packet::Event { event, data, .. } = &packet {
                    if event == "snapshot" {
                        assert_eq!(data["pending"]["run_id"], receipt.run_id);
                        saw_snapshot = true;
                        start.notify_one();
                    }
                }
                Ok(())
            }),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(saw_snapshot);
        let result = client
            .observe_prompt(&instance, original.clone(), |_| Ok(()))
            .await
            .unwrap();
        settled(&app).await;
        let web = WebInputRequest {
            request_id: &original.request_id,
            fingerprint: &digest,
            view_revision: receipt.revision,
        };
        let resumed_id = web.resume_input_id(&actor);
        assert_eq!(result["receipt"]["run_id"], receipt.run_id);
        assert_eq!(result["receipt"]["state"], "settled");
        assert_eq!(result["receipt"]["input_id"], resumed_id);
        assert_eq!(result["turn"]["id"], 1);
        assert_eq!(result["turn"]["prompt"], original.prompt);
        assert_eq!(result["turn"]["answer"], "fixture answer");
        assert_eq!(canonical["receipt"]["input_id"], resumed_id);
        assert_eq!(canonical["turn"], result["turn"]);
        assert_eq!(canonical["agent_ref"], agent_ref.as_str());
        let final_status = client
            .observe_saved_prompt(&instance, locator(agent_ref.clone(), body.clone()), |_| {
                panic!("settled receipt must not open a Follow stream")
            })
            .await
            .unwrap();
        assert_eq!(final_status, canonical);
        let head = current_persistence(&app)
            .unwrap()
            .handle
            .branch()
            .unwrap()
            .head;
        let sibling = store.fork(&actor, &session, "other", &head).unwrap();
        let other = store.agent_binding(&actor, &session, &sibling.id).unwrap();
        let other = aw_control::AgentRef::new(other.canonical_ref()).unwrap();
        for command in [
            saved_status(other.clone(), body.clone()),
            resume(other.clone(), body, revision),
        ] {
            assert!(matches!(
                client.call::<serde_json::Value>(command).await,
                Err(aw_client::Error::Rejected { code: 409, .. })
            ));
        }
        let before = client.snapshot().await.unwrap();
        let open = |expected_revision| Command::OpenAgent {
            expected_revision,
            agent_ref: other.clone(),
        };
        assert!(matches!(
            client
                .call::<protocol::Snapshot>(open(before.revision - 1))
                .await,
            Err(aw_client::Error::Rejected { code: 409, .. })
        ));
        assert_eq!(
            client.snapshot().await.unwrap().saved.unwrap().branch_id,
            branch
        );
        let selected: protocol::Snapshot = client.call(open(before.revision)).await.unwrap();
        assert_eq!(selected.revision, before.revision + 1);
        assert_eq!(selected.saved.unwrap().branch_id, sibling.id);
        assert_eq!(
            app.0
                .session
                .agent
                .lock()
                .await
                .execution_binding()
                .unwrap()
                .canonical_ref(),
            other.as_str()
        );
        assert!(lock(&app.0.session.web_actor).is_none());
        assert_eq!(
            store
                .actor_input_fact(&actor, &session, &original_input)
                .unwrap()
                .state,
            InputAdmissionState::Rejected
        );
        assert_eq!(
            store
                .actor_input_fact(&actor, &session, &resumed_id)
                .unwrap()
                .state,
            InputAdmissionState::Settled
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(lock(&app.0.session.state).snapshot.turns.len(), 1);

        let legacy = input(&app, "canonical-fresh").await;
        let mut by_agent = legacy.clone();
        by_agent.session_id = None;
        by_agent.branch_id = None;
        let submit = |agent, original| Command::SubmitSavedPrompt {
            locator: locator(agent, original),
        };
        // No direct-prompt fallback when the selected Actor is not attached.
        assert!(matches!(
            client
                .call::<protocol::Receipt>(submit(other.clone(), by_agent.clone()))
                .await,
            Err(aw_client::Error::Rejected { code: 403, .. })
        ));
        {
            let agent = app.0.session.agent.lock().await;
            attach(&app, &agent);
        }
        assert!(matches!(
            client
                .call::<protocol::Receipt>(submit(agent_ref, by_agent.clone()))
                .await,
            Err(aw_client::Error::Rejected { code: 409, .. })
        ));
        let fresh: protocol::Receipt = client
            .call(submit(other.clone(), by_agent.clone()))
            .await
            .unwrap();
        assert_eq!(fresh.state, "accepted");
        let legacy_replay: protocol::Receipt = client.call(Command::Prompt(legacy)).await.unwrap();
        assert_eq!(fresh.run_id, legacy_replay.run_id);
        assert_eq!(fresh.revision, legacy_replay.revision);
        start.notify_one();
        let saved = locator(other.clone(), by_agent.clone());
        let result = client
            .observe_saved_prompt(&instance, saved, |_| Ok(()))
            .await
            .unwrap();
        assert_eq!(result["agent_ref"], other.as_str());
        assert_eq!(result["receipt"]["run_id"], fresh.run_id);
        assert_eq!(result["receipt"]["state"], "settled");
        let replay: protocol::Receipt = client.call(submit(other, by_agent)).await.unwrap();
        assert_eq!(replay.run_id, fresh.run_id);
        assert_eq!(replay.state, "settled");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        drop(client);
        app.0.shutdown.cancel();
        server.await.unwrap().unwrap();
        drop(app);
        drop(store);
        let reopened = SessionStore::open(&temp.0).unwrap();
        let (cold, turn) = reopened
            .web_result(&actor, &original.request_id, &digest)
            .unwrap()
            .unwrap();
        assert_eq!(cold.run_id, receipt.run_id);
        assert_eq!(cold.input_id.as_deref(), Some(resumed_id.as_str()));
        assert_eq!(turn.unwrap().answer, "fixture answer");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn two_native_views_use_one_agent_and_exact_receipt() {
        let (app, calls) = setup(false, true);
        let other = app.clone();
        let p = input(&app, "once").await;
        let one = dispatch(&app, Command::Prompt(p.clone())).await.unwrap();
        settled(&app).await;
        let two = dispatch(&other, Command::Prompt(p.clone())).await.unwrap();
        assert_eq!(one["run_id"], two["run_id"]);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let result = dispatch(&other, Command::PromptStatus { original: p })
            .await
            .unwrap();
        assert_eq!(result["completion"]["outcome"], "completed");
        assert_eq!(lock(&app.0.session.state).snapshot.turns.len(), 1);
    }
    #[tokio::test]
    async fn stale_revision_is_not_silently_rebased() {
        let (app, calls) = setup(false, true);
        let p = input(&app, "first").await;
        let mut stale = p.clone();
        stale.request_id = "second".into();
        dispatch(&app, Command::Prompt(p)).await.unwrap();
        settled(&app).await;
        let error = dispatch(&app, Command::Prompt(stale)).await.unwrap_err();
        assert_eq!(error.0, StatusCode::CONFLICT);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
    #[tokio::test]
    async fn account_rejection_does_not_fallback() {
        let (app, calls) = setup(false, true);
        let mut p = input(&app, "denied").await;
        p.account_id = "someone-elses-key".into();
        assert_eq!(
            dispatch(&app, Command::Prompt(p)).await.unwrap_err().0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
    #[tokio::test]
    async fn memory_receipt_outcome_survives_reset_without_old_text_copy() {
        let (app, calls) = setup(false, true);
        let p = input(&app, "before-reset").await;
        dispatch(&app, Command::Prompt(p.clone())).await.unwrap();
        settled(&app).await;
        let revision = lock(&app.0.session.state).snapshot.revision;
        dispatch(
            &app,
            Command::Reset {
                expected_revision: revision,
            },
        )
        .await
        .unwrap();
        let result = dispatch(&app, Command::PromptStatus { original: p })
            .await
            .unwrap();
        assert_eq!(result["completion"]["outcome"], "completed");
        assert!(result["turn"].is_null());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
    #[tokio::test]
    async fn sessions_adapter_keeps_native_catalog_shape_without_selecting_or_dispatching() {
        let (app, calls) = setup(true, true);
        let current = current_persistence(&app).unwrap();
        let before = dispatch(&app, Command::Snapshot).await.unwrap();
        let catalog = dispatch(&app, Command::Sessions).await.unwrap();
        assert_eq!(catalog["store_id"], current.store.store_id().unwrap());
        assert_eq!(catalog["source_epoch"], before["instance"]);
        assert_eq!(catalog["sessions"][0]["id"], current.handle.session_id());
        assert!(catalog["sessions"][0]["branches"].is_array());
        let after = dispatch(&app, Command::Snapshot).await.unwrap();
        assert_eq!(before, after);
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
    #[tokio::test]
    async fn inspect_other_branch_does_not_select_or_dispatch() {
        use aw_store_api::SessionBackend as _;

        let (app, calls) = setup(true, true);
        let current = current_persistence(&app).unwrap();
        let b = current.handle.branch().unwrap();
        let other = current
            .store
            .fork(
                &current.actor,
                current.handle.session_id(),
                "alternative",
                &b.head,
            )
            .unwrap();
        let original = input(&app, "current-only").await;
        dispatch(&app, Command::Prompt(original)).await.unwrap();
        settled(&app).await;
        let before = dispatch(&app, Command::Snapshot).await.unwrap();
        let read = dispatch(
            &app,
            Command::Inspect {
                session_id: current.handle.session_id().into(),
                branch: other.id.clone(),
            },
        )
        .await
        .unwrap();
        assert_eq!(read["branch"]["id"], other.id);

        let agent_ref_for = |branch: &str| {
            let binding = current
                .store
                .agent_binding(&current.actor, current.handle.session_id(), branch)
                .unwrap();
            aw_control::AgentRef::new(binding.canonical_ref()).unwrap()
        };
        for (branch, turns) in [(&other, 0), (&b, 1)] {
            let agent_ref = agent_ref_for(&branch.id);
            let read = dispatch(
                &app,
                Command::InspectAgentHistory {
                    agent_ref: agent_ref.clone(),
                },
            )
            .await
            .unwrap();
            assert_eq!(read["agent_ref"], agent_ref.as_str());
            assert_eq!(read["history"]["turns"].as_array().unwrap().len(), turns);
            assert!(read.get("session").is_none() && read.get("branch").is_none());
            if turns == 1 {
                assert_eq!(read["history"]["turns"][0]["answer"], "fixture answer");
                assert_eq!(
                    read["history"]["turns"][0]["invocations"],
                    serde_json::json!([])
                );
                assert_eq!(
                    read["history"]["turns"][0]["context_messages"],
                    serde_json::json!([])
                );
            }
        }
        let current_ref = agent_ref_for(&b.id);
        let missing =
            aw_control::AgentRef::new(format!("{}/a:missing", current_ref.project_ref())).unwrap();
        assert_eq!(
            dispatch(&app, Command::InspectAgentHistory { agent_ref: missing })
                .await
                .unwrap_err()
                .0,
            StatusCode::FORBIDDEN
        );
        let after = dispatch(&app, Command::Snapshot).await.unwrap();
        assert_eq!(before, after);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
    #[tokio::test]
    async fn durable_result_is_correlated_after_active_view_switch() {
        let (app, calls) = setup(true, true);
        let p = input(&app, "durable").await;
        dispatch(&app, Command::Prompt(p.clone())).await.unwrap();
        settled(&app).await;
        let revision = lock(&app.0.session.state).snapshot.revision;
        dispatch(
            &app,
            Command::Reset {
                expected_revision: revision,
            },
        )
        .await
        .unwrap();
        let status = dispatch(
            &app,
            Command::PromptStatus {
                original: p.clone(),
            },
        )
        .await
        .unwrap();
        assert_eq!(status["turn"]["answer"], "fixture answer");
        assert_eq!(status["completion"]["outcome"], "completed");
        // A configured owner can also start with no saved view selected.
        *lock(&app.0.session.persistence) = None;
        lock(&app.0.session.state).snapshot.saved = None;
        let unsaved = dispatch(&app, Command::PromptStatus { original: p })
            .await
            .unwrap();
        assert_eq!(unsaved, status);
        assert!(lock(&app.0.session.state).snapshot.saved.is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
    #[tokio::test]
    async fn shared_browser_logout_does_not_cancel_native_run() {
        let (app, calls) = setup(false, true);
        let p = input(&app, "shared").await;
        dispatch(&app, Command::Prompt(p.clone())).await.unwrap();
        logout(
            Extension(AppState(app.0.clone(), Authority::Browser)),
            Extension(app.0.browser.primary.clone()),
        )
        .await
        .unwrap();
        settled(&app).await;
        assert!(auth_alive(&app));
        assert!(!auth_alive(&AppState(app.0.clone(), Authority::Browser)));
        let result = dispatch(&app, Command::PromptStatus { original: p })
            .await
            .unwrap();
        assert_eq!(result["completion"]["outcome"], "completed");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
    #[tokio::test]
    async fn transport_rejects_wrong_owner_instance_before_dispatch() {
        let (app, calls) = setup(false, true);
        let (server, mut client) = UnixStream::pair().unwrap();
        let task = tokio::spawn(connection(app, server, LocalControlOptions::default()));
        let mut r = framing::Reader::new();
        framing::write(
            &mut client,
            &Request {
                version: 1,
                id: 1,
                expected_instance: None,
                command: Command::Hello,
            },
            protocol::MAX_REQUEST_BYTES,
        )
        .await
        .unwrap();
        let _: Response = r
            .next(&mut client, protocol::MAX_RESPONSE_BYTES)
            .await
            .unwrap()
            .unwrap();
        framing::write(
            &mut client,
            &Request {
                version: 1,
                id: 2,
                expected_instance: Some("f".repeat(64)),
                command: Command::Snapshot,
            },
            protocol::MAX_REQUEST_BYTES,
        )
        .await
        .unwrap();
        let reply: Response = r
            .next(&mut client, protocol::MAX_RESPONSE_BYTES)
            .await
            .unwrap()
            .unwrap();
        assert!(matches!(reply.packet, Packet::Error { code: 409, .. }));
        drop(client);
        task.await.unwrap().unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
}
