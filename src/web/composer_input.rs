//! Private composer actions over the original Actor's staged Input plan.
use super::*;
pub(super) mod question;
use aw_host::service::inputs::AddDisposition;
use aw_store::{
    ActorQueueView, AgentInputAdd, AgentInputIntent, AgentInputMutationOperation,
    AgentInputMutationReceipt, AgentInputMutationState, AuthoritySteerState, HostOperationReceipt,
    PublishedFollowup, WebReceipt,
};
use aw_store_api::SessionBackend;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Steer,
    Followup,
    Answer,
}

impl Action {
    fn key(self, request: &str, gesture: &str, method: &str) -> String {
        let namespace = match self {
            Self::Steer => "aw-web-steer-v1",
            Self::Followup => "aw-web-followup-v1",
            Self::Answer => "aw-web-question-answer-v1",
        };
        format!(
            "{:x}",
            Sha256::digest(format!("{namespace}\0{method}\0{request}\0{gesture}").as_bytes())
        )
    }

    fn intent(self, turn: u64) -> AgentInputIntent {
        match self {
            Self::Steer | Self::Answer => AgentInputIntent::Steer { turn },
            Self::Followup => AgentInputIntent::Followup { after: Some(turn) },
        }
    }
}

use aw_client::protocol::ComposerCommand as Command;

#[derive(Serialize)]
pub(super) struct Status {
    inputs_revision: u64,
    add: Option<AgentInputMutationReceipt>,
    send: Option<AgentInputMutationReceipt>,
    #[serde(flatten)]
    outcome: Outcome,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Outcome {
    Steer {
        delivery: Option<AuthoritySteerState>,
        #[serde(skip)]
        payload_sha256: Option<String>,
    },
    Followup {
        session_id: String,
        branch_id: String,
        queue: Option<ActorQueueView>,
    },
}

fn mutation(
    store: &SessionStore,
    actor: &PrincipalId,
    origin: &str,
    key: &str,
) -> Result<Option<AgentInputMutationReceipt>> {
    match store.host_operation_get(actor, origin, key)? {
        Some(HostOperationReceipt::Inputs(receipt)) if receipt.agent_ref == origin => {
            Ok(Some(receipt))
        }
        None => Ok(None),
        _ => Err(Error::Conflict(
            "operation key belongs to another operation",
        )),
    }
}

pub(super) fn active_owner(
    app: &AppState,
    expected_instance: &str,
    receipt: &WebReceipt,
    run: u64,
    turn: u64,
) -> Result<Arc<crate::actor_owner::Service>> {
    if receipt.state != "accepted" || receipt.run_id != run || receipt.turn_id != Some(turn) {
        return Err(Error::Conflict("original Actor Turn changed"));
    }
    let session = &app.0.session;
    let state = lock(&session.state);
    let Some(ForegroundRun::Web {
        receipt: active,
        owner: Some(owner),
        cancel,
        ..
    }) = &state.running
    else {
        return Err(Error::Conflict("original owner or run is no longer active"));
    };
    let (principal, owner_session, owner_branch, _, _) = owner.bound_peer_scope();
    if cancel.is_cancelled()
        || *active != run
        || state.snapshot.instance != expected_instance
        || principal != &session.actor
        || owner_session != receipt.session_id
        || owner_branch != receipt.branch_id
    {
        return Err(Error::Conflict("foreground Actor owner changed"));
    }
    Ok(owner.clone())
}

fn published(
    store: &SessionStore,
    actor: &PrincipalId,
    origin: &str,
    send_key: &str,
    turn: u64,
) -> Result<PublishedFollowup> {
    let item = store
        .published_followup(actor, origin, send_key)?
        .ok_or(Error::Conflict("no published follow-up for this key"))?;
    if item.agent_ref() != origin || item.after() != Some(turn) {
        return Err(Error::Conflict(
            "follow-up belongs to another original Turn",
        ));
    }
    Ok(item)
}

/// A displayed revision is not evidence of a local Send. Resolve its
/// original prompt and gesture; Store rechecks custody at the action.
pub(super) fn delivery_id(
    handle: &aw_store::SessionHandle,
    actor: &PrincipalId,
    request: &str,
    key: &str,
    revision: u64,
) -> Result<String> {
    let store = handle.store();
    let binding = store
        .agent_binding(actor, handle.session_id(), &handle.branch()?.id)?
        .into_execution_binding()?;
    let receipt = store
        .web_receipt(actor, request)?
        .ok_or(Error::Conflict("original prompt unavailable"))?;
    if receipt.session_id != binding.session_id() || receipt.branch_id != binding.branch_id() {
        return Err(Error::Conflict("original Agent changed"));
    }
    let turn = receipt
        .turn_id
        .ok_or(Error::Conflict("original Turn unavailable"))?;
    let item = published(
        &store,
        actor,
        binding.canonical_ref(),
        &Action::Followup.key(request, key, "send"),
        turn,
    )?;
    if item.queue().revision != revision {
        return Err(Error::Conflict("refresh the original delivery"));
    }
    Ok(item.queue().request_id.clone())
}

fn execute(app: &AppState, action: Action, command: Command) -> Result<Status> {
    if !auth_alive(app) {
        return Err(Error::Denied("browser access expired"));
    }
    let session = &app.0.session;
    let store = session
        .store
        .as_ref()
        .ok_or(Error::Unavailable("staged Inputs need a durable owner"))?;
    let receipt = store
        .web_receipt(&session.actor, command.ids().0)?
        .ok_or(Error::Denied("original prompt unavailable"))?;
    execute_for_receipt(app, store, action, command, &receipt)
}

fn execute_for_receipt(
    app: &AppState,
    store: &SessionStore,
    action: Action,
    command: Command,
    receipt: &WebReceipt,
) -> Result<Status> {
    let (id, key) = command.ids();
    let add_key = action.key(id, key, "add");
    let send_key = action.key(id, key, "send");
    let actor = &app.0.session.actor;
    let turn = receipt
        .turn_id
        .ok_or(Error::Conflict("original Actor Turn has not started"))?;
    if receipt.input_id.is_none() || store.session(actor, &receipt.session_id)?.owner != *actor {
        return Err(Error::Denied("an owned Actor Input is required"));
    }
    let binding = store
        .agent_binding(actor, &receipt.session_id, &receipt.branch_id)?
        .into_execution_binding()?;
    let canonical = binding.canonical_ref();

    match command {
        Command::Inspect { .. } => {}
        Command::Send {
            key,
            expected_instance,
            run_id,
            turn_id,
            inputs_revision,
            text,
            ..
        } => {
            let owner = active_owner(app, &expected_instance, receipt, run_id, turn_id)?;
            if action != Action::Followup
                && question::blocks_other_steer(
                    app,
                    run_id,
                    turn_id,
                    (action == Action::Answer).then_some(key.as_str()),
                )
            {
                return Err(Error::Conflict(
                    "answer or skip the required question before steering",
                ));
            }
            let target = store.agent_get(actor, canonical)?;
            let context =
                aw_host::CallContext::from_trusted_host(actor, canonical, &target.project_ref)?;
            let service = aw_host::Service::from_store(store.clone());
            let publish = || {
                let item = AgentInputAdd {
                    text,
                    intent: action.intent(turn),
                    before: None,
                    after: None,
                };
                let (add, disposition) = service.drafts().add_keyed_with_disposition(
                    &context,
                    &add_key,
                    canonical,
                    std::slice::from_ref(&item),
                    inputs_revision,
                )?;
                let [id] = add.input_ids.as_slice() else {
                    return Err(Error::Storage(
                        "a composer gesture must stage exactly one Input",
                    ));
                };
                let revision = if action == Action::Answer {
                    if let Some(sent) = mutation(store, actor, canonical, &send_key)? {
                        if sent.operation != AgentInputMutationOperation::Send
                            || sent.input_ids != add.input_ids
                        {
                            return Err(Error::Conflict("answer Send belongs to another Input"));
                        }
                        return Ok(sent);
                    }
                    store.host_inputs_pristine_revision(
                        actor,
                        canonical,
                        canonical,
                        id,
                        &item.intent,
                        &item.text,
                    )?
                } else {
                    add.resulting_revision
                        .ok_or(Error::Conflict("staged Input revision unavailable"))?
                };
                if !auth_alive(app) {
                    return Err(Error::Denied("browser access expired before Send"));
                }
                let same_owner = lock(&app.0.session.web_actor)
                    .as_ref()
                    .is_some_and(|live| live.same_instance(&owner));
                let source = if same_owner {
                    prompt_input::composer_source(app)
                } else {
                    Default::default()
                };
                let receiver = crate::actor_owner::ForegroundReceiver::new(
                    canonical,
                    &owner,
                    disposition,
                    source,
                );
                let mut inputs = receiver.inputs(&service);
                if action == Action::Followup
                    && disposition == AddDisposition::Added
                    && prompt_input::private_browser(app)
                {
                    let live = active_owner(app, &expected_instance, receipt, run_id, turn_id)?;
                    if !same_owner || !live.same_instance(&owner) {
                        return Err(Error::Conflict("foreground Actor owner changed"));
                    }
                    inputs = inputs.with_web_followup_receipt(receipt.run_id);
                }
                inputs.send_keyed(
                    &context,
                    &send_key,
                    canonical,
                    Some(std::slice::from_ref(id)),
                    revision,
                )
            };
            match action {
                Action::Steer | Action::Answer => {
                    publish()?;
                }
                Action::Followup => {
                    foreground::publish_followup(
                        app,
                        run_id,
                        turn_id,
                        &expected_instance,
                        &send_key,
                        publish,
                    )?;
                }
            }
        }
        Command::Resume {
            expected_instance,
            expected_revision,
            ..
        } => {
            if action != Action::Followup {
                return Err(Error::Protocol("only a queued follow-up can be resumed"));
            }
            let exact = published(store, actor, canonical, &send_key, turn)?;
            foreground::resume_followup(
                app,
                receipt,
                exact,
                &expected_instance,
                expected_revision,
            )?;
        }
    }
    let send = mutation(store, actor, canonical, &send_key)?;
    let add = mutation(store, actor, canonical, &add_key)?;
    if action == Action::Answer
        && (add.as_ref().is_some_and(|r| {
            r.operation != AgentInputMutationOperation::Add || r.input_ids.len() != 1
        }) || send.as_ref().is_some_and(|r| {
            r.operation != AgentInputMutationOperation::Send
                || add.as_ref().is_none_or(|a| a.input_ids != r.input_ids)
        }))
    {
        return Err(Error::Conflict(
            "answer receipts do not identify the same original Input",
        ));
    }
    let applied = send
        .as_ref()
        .filter(|send| send.state == AgentInputMutationState::Applied);
    let outcome = match action {
        Action::Steer | Action::Answer => {
            let fact = applied
                .map(|send| send.steer_fact(store, actor, &receipt.session_id, turn))
                .transpose()?;
            Outcome::Steer {
                delivery: fact.as_ref().map(|f| f.state),
                payload_sha256: fact.map(|f| f.payload_sha256),
            }
        }
        Action::Followup => Outcome::Followup {
            queue: applied
                .map(|_| {
                    published(store, actor, canonical, &send_key, turn)
                        .map(|item| item.queue().clone())
                })
                .transpose()?,
            session_id: receipt.session_id.clone(),
            branch_id: receipt.branch_id.clone(),
        },
    };
    let inputs_revision = store
        .host_inputs_list(actor, canonical, canonical)?
        .revision;
    Ok(Status {
        inputs_revision,
        add,
        send,
        outcome,
    })
}

type Payload = std::result::Result<Json<Command>, axum::extract::rejection::JsonRejection>;

async fn handle(app: AppState, action: Action, payload: Payload) -> ApiResult<Json<Status>> {
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid composer action"))?;
    execute_command(app, action, command).await.map(Json)
}

pub(super) async fn native_steer(app: &AppState, command: Command) -> ApiResult<Status> {
    execute_command(app.clone(), Action::Steer, command).await
}

pub(super) async fn native_followup(app: &AppState, command: Command) -> ApiResult<Status> {
    execute_command(app.clone(), Action::Followup, command).await
}

async fn execute_command(app: AppState, action: Action, command: Command) -> ApiResult<Status> {
    command
        .validate()
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid composer identity"))?;
    let worker = app.clone();
    let result = store_work(move || execute(&worker, action, command)).await?;
    if !auth_alive(&app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "browser access expired"));
    }
    Ok(result)
}

pub(super) async fn steer(
    Extension(app): Extension<AppState>,
    payload: Payload,
) -> ApiResult<Json<Status>> {
    handle(app, Action::Steer, payload).await
}

pub(super) async fn followup(
    Extension(app): Extension<AppState>,
    payload: Payload,
) -> ApiResult<Json<Status>> {
    handle(app, Action::Followup, payload).await
}
