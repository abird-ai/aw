//! One independently accounted, tool-free side question on a live private Turn.
use super::*;
use aw_agent_core::{
    AuxiliaryKind, AuxiliaryPrompt, AuxiliaryResult, LiveAuxiliaryContext, Outcome,
    ProviderSelection,
};
use aw_store::{AuxiliaryJournalHandle, SessionHandle};

pub(super) struct Capture {
    context: LiveAuxiliaryContext,
    timeout: Duration,
    max_bytes: usize,
}

impl Capture {
    pub(super) fn new(agent: &Agent, selected: &ProviderSelection) -> Option<Self> {
        Some(Self {
            context: agent.live_auxiliary_context(selected).ok()?,
            timeout: agent
                .options()
                .request_timeout
                .min(Duration::from_secs(600)),
            max_bytes: agent
                .options()
                .max_output_bytes
                .min(aw_agent_core::MAX_AUXILIARY_OUTPUT),
        })
    }

    pub(super) fn install(self, session: &Session, run: u64, turn: u64, handle: &SessionHandle) {
        let Ok(source) =
            AuxiliaryJournalHandle::for_active_turn(handle, turn, self.context.identity())
        else {
            return;
        };
        let mut state = lock(&session.state);
        if let Some(ForegroundRun::Web {
            receipt,
            owner: Some(_),
            cancel,
            side,
            ..
        }) = &mut state.running
        {
            if *receipt == run && !cancel.is_cancelled() {
                *side = Some(Arc::new(Live {
                    capture: self,
                    source,
                    parent_cancel: cancel.clone(),
                    closed: CancellationToken::new(),
                    attempt: Mutex::new(None),
                }));
                if let Some(pending) = state.snapshot.pending.as_mut() {
                    pending.side_generation = Some(0);
                }
            }
        }
    }
}

pub(super) struct Live {
    capture: Capture,
    source: AuxiliaryJournalHandle,
    parent_cancel: CancellationToken,
    closed: CancellationToken,
    attempt: Mutex<Option<Attempt>>,
}

pub(super) fn close(running: &Option<ForegroundRun>) {
    if let Some(ForegroundRun::Web {
        side: Some(side), ..
    }) = running
    {
        side.closed.cancel();
    }
}

pub(super) async fn drain(session: &Session) {
    close(&lock(&session.state).running);
    // Join an already-admitted provider settlement, including after its foreground closed.
    let _ = tokio::time::timeout(Duration::from_secs(5), session.side_slot.acquire()).await;
}

struct Attempt {
    generation: u64,
    question: String,
    cancel: CancellationToken,
    result: Option<Result<AuxiliaryResult>>,
}

fn view(attempt: Option<&Attempt>) -> serde_json::Value {
    let Some(attempt) = attempt else {
        return serde_json::json!({"status":"available","generation":0});
    };
    let mut view = serde_json::json!({"status":"running", "generation":attempt.generation, "question":attempt.question});
    match &attempt.result {
        None => {}
        Some(Ok(result)) => {
            view["operation_id"] = result.operation_id.as_str().into();
            view["status"] = match result.outcome {
                Outcome::Completed => {
                    view["answer"] = result.text.as_str().into();
                    "completed"
                }
                Outcome::Cancelled => "cancelled",
                Outcome::Failed | Outcome::Incomplete => "failed",
            }
            .into();
        }
        Some(Err(Error::Cancelled)) => view["status"] = "cancelled".into(),
        Some(Err(_)) => view["status"] = "failed".into(),
    }
    view
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Inspect,
    Ask,
    Cancel,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Command {
    action: Action,
    expected_instance: String,
    request_id: String,
    run_id: u64,
    turn_id: u64,
    generation: Option<u64>,
    text: Option<String>,
}

impl Command {
    fn target(&self, app: &AppState) -> Result<(Arc<Live>, Option<String>)> {
        if !auth_alive(app) {
            return Err(Error::Denied("browser access expired"));
        }
        let state = lock(&app.0.session.state);
        let Some(ForegroundRun::Web {
            receipt,
            side: Some(side),
            ..
        }) = &state.running
        else {
            return Err(Error::Conflict("no live side question source"));
        };
        let pending = state
            .snapshot
            .pending
            .as_ref()
            .filter(|p| p.run_id == *receipt);
        let pending = pending
            .filter(|p| {
                p.steer
                    .as_ref()
                    .is_some_and(|s| s.request_id == self.request_id && s.turn_id == self.turn_id)
            })
            .ok_or(Error::Conflict("original foreground Turn changed"))?;
        if state.snapshot.instance != self.expected_instance || *receipt != self.run_id {
            return Err(Error::Conflict("original foreground owner changed"));
        }
        Ok((
            side.clone(),
            matches!(self.action, Action::Ask).then(|| pending.prompt.clone()),
        ))
    }

    fn perform(self, app: AppState) -> Result<serde_json::Value> {
        let (side, foreground) = self.target(&app)?;
        if !matches!(self.action, Action::Inspect) {
            side.authorize(&app)?;
        }
        let mut slot = lock(&side.attempt);
        let current = slot.as_ref().map_or(0, |a| a.generation);
        match (self.action, self.generation, self.text) {
            (Action::Inspect, None, None) => {}
            (Action::Cancel, Some(generation), None) if generation == current => {
                let attempt = slot
                    .as_ref()
                    .ok_or(Error::Conflict("no side question to cancel"))?;
                if attempt.result.is_none() {
                    attempt.cancel.cancel();
                }
            }
            (Action::Ask, Some(generation), Some(question)) => {
                let foreground =
                    foreground.ok_or(Error::Conflict("foreground prompt unavailable"))?;
                side.ask(&app, &mut slot, generation, question, foreground)?;
            }
            (Action::Cancel, Some(_), None) => {
                return Err(Error::Conflict("side question changed"))
            }
            _ => return Err(Error::Protocol("invalid side question action")),
        }
        side.authorize(&app)?;
        Ok(view(slot.as_ref()))
    }
}

impl Live {
    fn require_live(&self, app: &AppState) -> Result<()> {
        if !auth_alive(app) {
            return Err(Error::Denied("browser access expired"));
        }
        if self.parent_cancel.is_cancelled() || self.closed.is_cancelled() {
            return Err(Error::Conflict("foreground Turn closed"));
        }
        Ok(())
    }

    fn authorize(&self, app: &AppState) -> Result<()> {
        self.require_live(app)?;
        self.capture.context.revalidate()?;
        self.source.validate_source()
    }

    fn ask(
        self: &Arc<Self>,
        app: &AppState,
        slot: &mut Option<Attempt>,
        expected: u64,
        question: String,
        foreground: String,
    ) -> Result<()> {
        if question.len() > 4096 {
            return Err(Error::Limit("side question exceeds 4096 bytes"));
        }
        if question.trim().is_empty()
            || question
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            return Err(Error::Protocol("invalid side question"));
        }

        let current = slot.as_ref().map_or(0, |a| a.generation);
        if expected != current {
            // Only the exact original admission can recover its existing receipt.
            if expected.checked_add(1) == Some(current)
                && slot.as_ref().is_some_and(|a| a.question == question)
            {
                return Ok(());
            }
            return Err(Error::Conflict("side question changed"));
        }
        if slot.as_ref().is_some_and(|a| a.result.is_none()) {
            return Err(Error::Conflict("another side question is running"));
        }

        let next = current
            .checked_add(1)
            .ok_or(Error::Limit("side question generation exhausted"))?;
        let permit = app
            .0
            .session
            .side_slot
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Conflict("previous side question is settling"))?;
        let prompt = crate::presentation::side_prompt(&question);
        let cancel = CancellationToken::new();
        *slot = Some(Attempt {
            generation: next,
            question,
            cancel: cancel.clone(),
            result: None,
        });
        self.changed(app, next);

        let worker = self.clone();
        let app = app.clone();
        tokio::spawn(async move {
            let journal = worker.source.new_attempt();
            let result = std::panic::AssertUnwindSafe(worker.run(
                &app,
                &foreground,
                &prompt,
                &journal,
                &cancel,
            ))
            .catch_unwind()
            .await
            .unwrap_or(Err(Error::Storage(
                "side inference panicked; inspect the original attempt",
            )));
            {
                let mut slot = lock(&worker.attempt);
                if let Some(attempt) = slot.as_mut().filter(|a| a.generation == next) {
                    attempt.result = Some(result);
                }
                drop(permit);
            }
            worker.changed(&app, next);
        });
        Ok(())
    }

    fn changed(self: &Arc<Self>, app: &AppState, generation: u64) {
        let session = &app.0.session;
        let mut state = lock(&session.state);
        if matches!(&state.running, Some(ForegroundRun::Web {side: Some(s),..}) if Arc::ptr_eq(s,self))
        {
            if let Some(pending) = &mut state.snapshot.pending {
                pending.side_generation = pending.side_generation.max(Some(generation));
            }
            let event = wire(
                &mut state.snapshot,
                "changed",
                serde_json::json!({"side_changed":true}),
            );
            let _ = session.events.send(event);
        }
    }

    async fn run(
        &self,
        app: &AppState,
        foreground: &str,
        prompt: &str,
        journal: &AuxiliaryJournalHandle,
        cancel: &CancellationToken,
    ) -> Result<AuxiliaryResult> {
        self.require_live(app)?;
        let expiry = match app.1 {
            Authority::Browser => lock(&app.0.auth).session_expires,
            _ => None,
        };
        let cancelled = async {
            let expires = async {
                if let Some(expiry) = expiry {
                    tokio::time::sleep_until(expiry).await
                } else {
                    std::future::pending::<()>().await
                }
            };
            tokio::select! {
                () = expires => {},
                () = app.0.shutdown.cancelled() => {},
                () = self.closed.cancelled() => {},
                () = self.parent_cancel.cancelled() => {},
                () = cancel.cancelled() => {},
            }
        };
        let side = AuxiliaryPrompt {
            kind: AuxiliaryKind::Side,
            prompt,
            max_output_bytes: self.capture.max_bytes,
            timeout: self.capture.timeout,
        };
        self.capture
            .context
            .run(foreground, side, journal, cancelled)
            .await
    }
}

pub(super) async fn handle(
    State(app): State<AppState>,
    payload: std::result::Result<Json<Command>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Json<serde_json::Value>> {
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid side question"))?;
    validate_prompt_id(&command.request_id)?;
    let worker = app.clone();
    let view = store_work(move || command.perform(worker)).await?;
    if !auth_alive(&app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "browser access expired"));
    }
    Ok(Json(view))
}
