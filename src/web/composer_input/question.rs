//! Original native questions use keyed steers for answer delivery.
use super::*;
use aw_agent_core::{
    tool::{ToolBindingAuthority, ToolBindingSnapshot},
    ToolContext, ToolStatus,
};
use aw_tools_adapter::question::{QuestionResponder, UserQuestion, ASK_USER};
use std::pin::Pin;
use tokio::sync::oneshot;

const SKIPPED: &str = "user skipped the required question";

#[derive(PartialEq, Eq)]
struct Answer {
    revision: u64,
    digest: String,
}

impl Answer {
    fn from_command(input: &Command) -> Option<Self> {
        let Command::Send {
            inputs_revision,
            text,
            ..
        } = input
        else {
            return None;
        };
        Some(Self {
            revision: *inputs_revision,
            digest: format!("{:x}", Sha256::digest(text.as_bytes())),
        })
    }

    fn matches(&self, status: &Status) -> bool {
        let Outcome::Steer {
            payload_sha256: Some(digest),
            ..
        } = &status.outcome
        else {
            return false;
        };
        original_revision(status) == Some(self.revision) && *digest == self.digest
    }
}

fn original_revision(status: &Status) -> Option<u64> {
    status.add.as_ref()?.resulting_revision?.checked_sub(1)
}

enum Decision {
    Waiting {
        tx: oneshot::Sender<Result<()>>,
        submitted: Option<Answer>,
    },
    Closing,
    Closed,
}

impl Decision {
    fn ready(&self) -> bool {
        matches!(self, Self::Waiting{tx,..} if !tx.is_closed())
    }

    fn finish(&mut self, next: Self, result: Result<()>) -> Result<()> {
        let Self::Waiting { tx, .. } = std::mem::replace(self, Self::Closed) else {
            return Err(Error::Conflict("question is no longer waiting"));
        };
        tx.send(result)
            .map_err(|_| Error::Conflict("question wait ended before the reply"))?;
        *self = next;
        Ok(())
    }

    fn observe(&mut self, status: &Status) -> Result<()> {
        let Self::Waiting { submitted, .. } = self else {
            return Ok(());
        };
        let conflict = match state(status, true) {
            "closed" if status.send.is_some() => Some("required answer Send rejected"),
            "accepted" | "applied" => {
                let Some(answer) = submitted else {
                    return Ok(());
                };
                (!answer.matches(status))
                    .then_some("published answer differs from the original reply")
            }
            _ => {
                if status.add.is_none() {
                    *submitted = None;
                }
                return Ok(());
            }
        };
        if let Some(reason) = conflict {
            let _ = self.finish(Self::Closed, Err(Error::Conflict(reason)));
            Err(Error::Conflict(reason))
        } else {
            self.finish(Self::Closed, Ok(()))
        }
    }
}

/// One serial Control tool can wait in an original foreground Turn.
pub(in crate::web) struct Waiting {
    turn: u64,
    call: String,
    decision: Mutex<Decision>,
}

pub(in crate::web) struct Responder {
    session: Arc<Session>,
    run: u64,
    request: String,
    tools: ToolBindingAuthority,
    binding: ToolBindingSnapshot,
}

impl Responder {
    pub(in crate::web) fn new(
        session: &Arc<Session>,
        agent: &Agent,
        run: u64,
        request: &str,
    ) -> Option<Self> {
        let tools = agent.tool_binding_authority();
        let binding = tools.permitted_binding(&session.actor, ASK_USER).ok()?;
        Some(Self {
            session: session.clone(),
            run,
            request: request.into(),
            tools,
            binding,
        })
    }
}

pub(in crate::web) async fn drive<F: Future>(responder: Option<Responder>, work: F) -> F::Output {
    match responder {
        Some(r) => aw_tools_adapter::question::with_responder(Arc::new(r), work).await,
        None => work.await,
    }
}

impl QuestionResponder for Responder {
    fn wait<'a>(
        &'a self,
        ctx: &'a ToolContext,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            ctx.authorize_peer_tool(&self.binding)?;
            self.tools.revalidate(&ctx.actor, &self.binding)?;
            if ctx.actor != self.session.actor
                || ctx.source != self.binding.source
                || ctx.effect != self.binding.effect
                || ctx.execution_scope.is_some()
            {
                return Err(Error::Denied(
                    "question requires its original foreground tool",
                ));
            }
            let store = self
                .session
                .store
                .clone()
                .ok_or(Error::Unavailable("question needs durable Input"))?;
            let (actor, request, call) =
                (ctx.actor.clone(), self.request.clone(), ctx.call_id.clone());
            let (receipt, record, _) = tokio::task::spawn_blocking(move || {
                store.web_host_tool_progress(&actor, &request, &call)
            })
            .await
            .map_err(|_| Error::Storage("question reader failed"))??
            .ok_or(Error::Denied("original question unavailable"))?;
            if receipt.run_id != self.run
                || receipt.turn_id != Some(ctx.turn_id)
                || receipt.state != "accepted"
                || ctx.execution_owner.as_ref().is_none_or(|owner| {
                    owner.session_id() != receipt.session_id
                        || owner.branch_id() != receipt.branch_id
                })
                || ctx.scope.as_ref().is_none_or(|scope| {
                    scope.session_id != receipt.session_id || scope.branch_id != receipt.branch_id
                })
                || record.status != ToolStatus::Running
                || UserQuestion::from_record(&record).is_none_or(|q| q.wait_for.is_none())
            {
                return Err(Error::Denied(
                    "question is outside its original tool invocation",
                ));
            }
            let (tx, rx) = oneshot::channel();
            {
                let mut state = lock(&self.session.state);
                let Some(ForegroundRun::Web {
                    receipt,
                    owner: Some(_),
                    question,
                    cancel,
                    ..
                }) = &mut state.running
                else {
                    return Err(Error::Conflict("question owner changed"));
                };
                if *receipt != self.run || cancel.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                *question = Some(Arc::new(Waiting {
                    turn: ctx.turn_id,
                    call: ctx.call_id.clone(),
                    decision: Mutex::new(Decision::Waiting {
                        tx,
                        submitted: None,
                    }),
                }));
                let event = wire(
                    &mut state.snapshot,
                    "changed",
                    serde_json::json!({"tool_changed":true}),
                );
                let _ = self.session.events.send(event);
            }
            tokio::select! {
                biased;
                () = self.tools.wait_until_not_live(&ctx.actor, &self.binding) => Err(Error::Denied("question tool grant revoked")),
                reply = rx => {
                    reply.map_err(|_| Error::Cancelled)??;
                    ctx.authorize_peer_tool(&self.binding)?;
                    self.tools.revalidate(&ctx.actor, &self.binding)
                }
            }
        })
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::web) enum QuestionCommand {
    Inspect {
        request_id: String,
        call_id: String,
    },
    Skip {
        request_id: String,
        call_id: String,
        expected_instance: String,
        run_id: u64,
        turn_id: u64,
    },
    Answer {
        request_id: String,
        call_id: String,
        expected_instance: String,
        run_id: u64,
        turn_id: u64,
        inputs_revision: u64,
        text: String,
    },
}

impl QuestionCommand {
    fn ids(&self) -> (&str, &str) {
        match self {
            Self::Inspect {
                request_id,
                call_id,
            }
            | Self::Skip {
                request_id,
                call_id,
                ..
            }
            | Self::Answer {
                request_id,
                call_id,
                ..
            } => (request_id, call_id),
        }
    }

    fn target(&self) -> Option<(&str, u64, u64)> {
        match self {
            Self::Inspect { .. } => None,
            Self::Answer {
                expected_instance,
                run_id,
                turn_id,
                ..
            }
            | Self::Skip {
                expected_instance,
                run_id,
                turn_id,
                ..
            } => Some((expected_instance, *run_id, *turn_id)),
        }
    }

    fn into_input(self) -> Result<Command> {
        match self {
            Self::Inspect {
                request_id,
                call_id,
            }
            | Self::Skip {
                request_id,
                call_id,
                ..
            } => Ok(Command::Inspect {
                request_id,
                key: call_id,
            }),
            Self::Answer {
                request_id,
                call_id,
                expected_instance,
                run_id,
                turn_id,
                inputs_revision,
                text,
            } => {
                if text.len() > 4096 {
                    return Err(Error::Limit("question answer exceeds 4096 bytes"));
                }
                if text.trim().is_empty()
                    || text
                        .chars()
                        .any(|c| c.is_control() && c != '\n' && c != '\t')
                {
                    return Err(Error::Protocol("invalid question answer"));
                }
                let body =
                    serde_json::json!({"question_call_id": call_id, "answer": text}).to_string();
                Ok(Command::Send {
                    request_id,
                    key: call_id,
                    expected_instance,
                    run_id,
                    turn_id,
                    inputs_revision,
                    text: body,
                })
            }
        }
    }
}

fn state(status: &Status, open: bool) -> &'static str {
    use AgentInputMutationState as Mutation;
    match (&status.outcome, status.send.as_ref().map(|send| send.state)) {
        (
            Outcome::Steer {
                delivery: Some(delivery),
                ..
            },
            Some(Mutation::Applied),
        ) => match delivery {
            AuthoritySteerState::Accepted => "accepted",
            AuthoritySteerState::Applied => "applied",
            AuthoritySteerState::Rejected => "closed",
            _ => "unknown",
        },
        (_, Some(Mutation::Rejected)) => "closed",
        (_, Some(_)) => "unknown",
        (_, None) if !open => "closed",
        (_, None) => match status.add.as_ref().map(|add| add.state) {
            None => "pending",
            Some(Mutation::Applied) => "staged",
            Some(Mutation::Rejected) => "closed",
            _ => "unknown",
        },
    }
}

fn active_wait(session: &Session, run: u64, turn: u64) -> Option<Arc<Waiting>> {
    let state = lock(&session.state);
    match &state.running {
        Some(ForegroundRun::Web {
            receipt,
            question: Some(wait),
            ..
        }) if *receipt == run && wait.turn == turn => Some(wait.clone()),
        _ => None,
    }
}

pub(super) fn blocks_other_steer(
    app: &AppState,
    run: u64,
    turn: u64,
    answer: Option<&str>,
) -> bool {
    active_wait(&app.0.session, run, turn)
        .is_some_and(|wait| answer != Some(wait.call.as_str()) && lock(&wait.decision).ready())
}

struct Original<'a> {
    app: &'a AppState,
    store: &'a SessionStore,
    receipt: WebReceipt,
    record: ToolRecord,
    error: Option<String>,
}

impl Original<'_> {
    fn execute(&self, cmd: Command) -> Result<Status> {
        execute_for_receipt(self.app, self.store, Action::Answer, cmd, &self.receipt)
    }

    fn resolve(
        &self,
        input: Command,
        skip: bool,
        decision: Option<&mut Decision>,
        skipped: bool,
    ) -> Result<Status> {
        let (request, call) = input.ids();
        let inspect = Command::Inspect {
            request_id: request.into(),
            key: call.into(),
        };
        let answer = Answer::from_command(&input);
        let Some(gate) = decision.filter(|d| d.ready()) else {
            // Compare immutable published body and original Add revision; this path is read-only.
            let prior = self.execute(inspect)?;
            if (skip && skipped) || answer.as_ref().is_some_and(|a| a.matches(&prior)) {
                return Ok(prior);
            }
            return Err(Error::Conflict("question has ended or its reply differs"));
        };
        if skip {
            let status = self.execute(inspect)?;
            gate.observe(&status)?;
            gate.finish(Decision::Closing, Err(Error::Denied(SKIPPED)))?;
            return Ok(status);
        }
        let answer = answer.ok_or(Error::Protocol("required question needs an answer"))?;
        if matches!(
            gate,
            Decision::Waiting {
                submitted: Some(_),
                ..
            }
        ) {
            // A prior POST may have lost readback after a successful Send.
            let status = self.execute(Command::Inspect {
                request_id: request.into(),
                key: call.into(),
            })?;
            gate.observe(&status)?;
            if status.send.is_some() {
                if answer.matches(&status) {
                    return Ok(status);
                }
                return Err(Error::Conflict(
                    "question reply differs or its outcome is unknown",
                ));
            }
        }
        if let Decision::Waiting { submitted, .. } = gate {
            if submitted.as_ref().is_some_and(|first| first != &answer) {
                return Err(Error::Conflict(
                    "question reply differs from the staged answer",
                ));
            }
            *submitted = Some(answer);
        }
        match self.execute(input) {
            Ok(status) => {
                gate.observe(&status)?;
                Ok(status)
            }
            Err(error) => {
                if let Ok(status) = self.execute(inspect) {
                    let _ = gate.observe(&status);
                }
                Err(error)
            }
        }
    }
}

fn required_state(
    open: bool,
    record: &ToolRecord,
    error: Option<&str>,
    gate: Option<&Decision>,
) -> &'static str {
    if let Some(error) = error {
        return if error == Error::Denied(SKIPPED).to_string() {
            "skipped"
        } else if error == Error::Timeout.to_string() {
            "expired"
        } else {
            "closed"
        };
    }
    if matches!(gate, Some(Decision::Closing)) {
        "closing"
    } else if !open || record.status != ToolStatus::Running {
        "closed"
    } else if gate.is_some_and(Decision::ready) {
        "waiting"
    } else if gate.is_none() {
        "opening"
    } else {
        "closed"
    }
}

impl<'a> Original<'a> {
    fn load(app: &'a AppState, request: &str, call: &str) -> Result<Self> {
        if !auth_alive(app) {
            return Err(Error::Denied("browser access expired"));
        }
        let session = &app.0.session;
        let store = session
            .store
            .as_ref()
            .ok_or(Error::Unavailable("question requires a durable owner"))?;
        let (receipt, record, error) = store
            .web_host_tool_progress(&session.actor, request, call)?
            .ok_or(Error::Denied("original native question unavailable"))?;
        Ok(Self {
            app,
            store,
            receipt,
            record,
            error,
        })
    }

    fn command(&self, command: QuestionCommand, required: bool) -> Result<(Status, &'static str)> {
        let turn = self
            .receipt
            .turn_id
            .ok_or(Error::Conflict("original Turn unavailable"))?;
        let run = self.receipt.run_id;
        let session = &self.app.0.session;
        let instance = lock(&session.state).snapshot.instance.clone();
        let open = active_owner(self.app, &instance, &self.receipt, run, turn).is_ok();
        let skip = matches!(command, QuestionCommand::Skip { .. });
        if !required {
            if skip {
                return Err(Error::Conflict(
                    "only a required question can stop its Turn",
                ));
            }
            let status = self.execute(command.into_input()?)?;
            let label = state(&status, open);
            return Ok((status, label));
        }
        let waiting = active_wait(session, run, turn).filter(|w| w.call == self.record.call.id);
        let mut gate = waiting.as_ref().map(|w| lock(&w.decision));
        let phase = |gate: Option<&Decision>| {
            required_state(open, &self.record, self.error.as_deref(), gate)
        };
        let status = if let Some(target) = command.target() {
            if target != (instance.as_str(), run, turn) {
                return Err(Error::Conflict("original question target changed"));
            }
            let skipped = matches!(phase(gate.as_deref()), "closing" | "skipped");
            self.resolve(
                command.into_input()?,
                skip,
                if open { gate.as_deref_mut() } else { None },
                skipped,
            )?
        } else {
            let status = self.execute(command.into_input()?)?;
            if let Some(gate) = gate.as_deref_mut() {
                let _ = gate.observe(&status);
            }
            status
        };
        let label = if status.send.is_some() {
            state(&status, open)
        } else {
            phase(gate.as_deref())
        };
        Ok((status, label))
    }
}

fn perform(app: &AppState, command: QuestionCommand) -> Result<serde_json::Value> {
    let (request, call) = command.ids();
    let original = Original::load(app, request, call)?;
    let question = UserQuestion::from_record(&original.record)
        .ok_or(Error::Denied("invalid question receipt"))?;
    let (status, label) = original.command(command, question.wait_for.is_some())?;
    let revision = original_revision(&status).unwrap_or(status.inputs_revision);
    Ok(serde_json::json!({"question":question,"status":label,"inputs_revision":revision}))
}

pub(in crate::web) async fn handle(
    State(app): State<AppState>,
    payload: std::result::Result<Json<QuestionCommand>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Json<serde_json::Value>> {
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid question action"))?;
    let (request, call) = command.ids();
    validate_prompt_id(request)?;
    if call.is_empty()
        || call.len() > aw_agent_kernel::turn::MAX_CALL_ID_BYTES
        || !call
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "invalid tool call ID"));
    }
    let worker = app.clone();
    let status = store_work(move || perform(&worker, command)).await?;
    if !auth_alive(&app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "browser access expired"));
    }
    Ok(Json(status))
}
