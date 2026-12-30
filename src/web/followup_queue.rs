//! Private controls for pending browser follow-ups on the selected saved Agent.
use super::*;
use aw_store::AgentAdmission;

#[derive(Deserialize)]
pub(super) struct Target {
    expected_instance: String,
    expected_revision: u64,
    session_id: String,
    branch_id: String,
}

// Keep the tag on the wire enum: a buffered, flattened tag also accepts variant numbers.
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Command {
    List {
        #[serde(flatten)]
        target: Target,
    },
    Hold {
        #[serde(flatten)]
        target: Target,
        agent_revision: u64,
    },
    Resume {
        #[serde(flatten)]
        target: Target,
        agent_revision: u64,
    },
    Status {
        #[serde(flatten)]
        target: Target,
    },
    StopRetry {
        #[serde(flatten)]
        target: Target,
        turn: u64,
    },
    Inspect {
        #[serde(flatten)]
        target: Target,
        id: String,
        revision: u64,
    },
    Preview {
        #[serde(flatten)]
        target: Target,
        id: String,
        revision: u64,
    },
    Move {
        #[serde(flatten)]
        target: Target,
        id: String,
        revision: u64,
        anchor: String,
        anchor_revision: u64,
        before: bool,
    },
    Edit {
        #[serde(flatten)]
        target: Target,
        id: String,
        revision: u64,
        text: String,
    },
    Drop {
        #[serde(flatten)]
        target: Target,
        id: String,
        revision: u64,
    },
    Recover {
        #[serde(flatten)]
        target: Target,
        id: String,
        revision: u64,
    },
    Retire {
        #[serde(flatten)]
        target: Target,
        id: String,
        revision: u64,
    },
    Reconcile {
        #[serde(flatten)]
        target: Target,
        id: String,
        revision: u64,
    },
    Run {
        #[serde(flatten)]
        target: Target,
        id: String,
        revision: u64,
    },
}

#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum Reply {
    List {
        items: Vec<aw_store::WebFollowup>,
        admission: Admission,
        #[serde(skip_serializing_if = "Option::is_none")]
        delivery: Option<aw_store::WebDelivery>,
    },
    Reconciled {
        turn: u64,
        completed: bool,
    },
    Status {
        budget: Option<Budget>,
        retries: Vec<Retry>,
        #[serde(skip_serializing_if = "Option::is_none")]
        recovery: Option<String>,
    },
    Inspect {
        queue: aw_store::ActorQueueView,
    },
    Preview {
        text: String,
    },
    Done {},
}

#[derive(Serialize)]
pub(super) struct Admission {
    held: bool,
    revision: u64,
}

#[derive(Serialize)]
pub(super) struct Budget {
    reason: &'static str,
    reset_at: Option<i64>,
}

#[derive(Serialize)]
pub(super) struct Retry {
    turn: u64,
    next_attempt: u32,
    max_attempts: u32,
    at_head: bool,
    claimed: bool,
    due_at: i64,
    deadline_at: Option<i64>,
    policy_blocked: bool,
    unknown_attempts: u32,
}

fn status(
    block: Option<aw_store::ChatBudgetBlock>,
    retries: Vec<aw_store::PendingRetry>,
    recovery: Option<String>,
) -> Result<Reply> {
    let epoch_ms = |micros: i64| micros.div_euclid(1_000);
    let budget = block
        .map(|block| match block.reason {
            Error::Limit(reason) => Ok(Budget {
                reason,
                reset_at: block.renews_at.map(epoch_ms),
            }),
            error => Err(error),
        })
        .transpose()?;
    let retries = retries
        .into_iter()
        .map(|retry| Retry {
            turn: retry.turn,
            next_attempt: retry.next_attempt,
            max_attempts: retry.max_attempts,
            at_head: retry.at_head,
            claimed: retry.claimed,
            due_at: epoch_ms(retry.due_at),
            deadline_at: retry.deadline_at.map(epoch_ms),
            policy_blocked: retry.policy_blocked,
            unknown_attempts: retry.unknown_attempts,
        })
        .collect();
    Ok(Reply::Status {
        budget,
        retries,
        recovery,
    })
}

impl Target {
    fn current(&self, app: &AppState) -> Result<aw_store::SessionHandle> {
        idle_revision(app, self.expected_revision).map_err(|e| Error::Conflict(e.1))?;
        let p = current_persistence(app).map_err(|e| Error::Conflict(e.1))?;
        let branch = p.handle.branch()?;
        let state = lock(&app.0.session.state);
        if state.snapshot.instance != self.expected_instance
            || p.actor != app.0.session.actor
            || p.handle.session_id() != self.session_id
            || branch.id != self.branch_id
            || branch.active_run.is_some()
            || state.snapshot.saved.as_ref().is_none_or(|saved| {
                saved.session_id != self.session_id
                    || saved.branch_id != self.branch_id
                    || saved.head != branch.head
                    || saved.branch_revision != branch.revision
            })
        {
            return Err(Error::Conflict("saved conversation changed; refresh"));
        }
        Ok(p.handle)
    }
}

impl Command {
    fn target(&self) -> &Target {
        match self {
            Self::List { target }
            | Self::Hold { target, .. }
            | Self::Resume { target, .. }
            | Self::Status { target }
            | Self::StopRetry { target, .. }
            | Self::Inspect { target, .. }
            | Self::Preview { target, .. }
            | Self::Move { target, .. }
            | Self::Edit { target, .. }
            | Self::Drop { target, .. }
            | Self::Recover { target, .. }
            | Self::Retire { target, .. }
            | Self::Reconcile { target, .. }
            | Self::Run { target, .. } => target,
        }
    }

    fn execute(&self, app: &AppState) -> Result<Reply> {
        let target = self.target();
        let session = &app.0.session;
        // Keep both guards in the blocking worker even if the HTTP future is dropped.
        // Run takes its own admission and Agent locks and rechecks the view.
        let _idle = if matches!(self, Self::Run { .. }) {
            None
        } else {
            let admission = session
                .admission
                .try_lock()
                .map_err(|_| Error::Conflict("Session admission is busy"))?;
            let agent = session
                .agent
                .try_lock()
                .map_err(|_| Error::Conflict("foreground Agent is busy"))?;
            if agent.actor() != &session.actor
                || agent.execution_binding().is_none_or(|binding| {
                    binding.session_id() != target.session_id
                        || binding.branch_id() != target.branch_id
                })
            {
                return Err(Error::Conflict("foreground Agent changed"));
            }
            Some((agent, admission))
        };
        let handle = target.current(app)?;
        if !auth_alive(app) {
            return Err(Error::Denied("browser access expired"));
        }
        match self {
            Self::List { .. } => {
                let (items, state, revision, delivery) = handle.web_followup_queue()?;
                return Ok(Reply::List {
                    items,
                    delivery,
                    admission: Admission {
                        held: state == AgentAdmission::Held,
                        revision,
                    },
                });
            }
            Self::Hold { agent_revision, .. } => {
                handle.set_web_admission(AgentAdmission::Held, *agent_revision)?;
            }
            Self::Resume { agent_revision, .. } => {
                handle.set_web_admission(AgentAdmission::Open, *agent_revision)?;
            }
            Self::Status { .. } => {
                let (block, retries) = handle.web_queue_status()?;
                let recovery = handle.head_recovery_notice()?;
                target.current(app)?;
                return status(block, retries, recovery);
            }
            Self::StopRetry { turn, .. } => handle.stop_web_retry(*turn)?,
            Self::Inspect { id, revision, .. } => {
                return Ok(Reply::Inspect {
                    queue: handle.inspect_web_followup(id, *revision)?,
                });
            }
            Self::Preview { id, revision, .. } => {
                let text = handle.web_followup_text(id, *revision)?;
                if !auth_alive(app) {
                    return Err(Error::Denied("browser access expired"));
                }
                return Ok(Reply::Preview { text });
            }
            Self::Move {
                id,
                revision,
                anchor,
                anchor_revision,
                before,
                ..
            } => handle.move_web_followup(id, *revision, anchor, *anchor_revision, *before)?,
            Self::Edit {
                id, revision, text, ..
            } => handle.edit_web_followup(id, *revision, text)?,
            Self::Drop { id, revision, .. } => handle.discard_web_followup(id, *revision)?,
            Self::Recover { id, revision, .. } => {
                return Ok(Reply::Preview {
                    text: handle.recover_web_followup(id, *revision)?,
                });
            }
            Self::Retire { id, revision, .. } => handle.retire_web_followup(id, *revision)?,
            Self::Reconcile { id, revision, .. } => {
                let run = handle.reconcile_web_followup(id, *revision)?;
                return Ok(Reply::Reconciled {
                    turn: run.turn,
                    completed: run.status == aw_store::TurnStatus::Completed,
                });
            }
            Self::Run { id, revision, .. } => {
                let (receipt, publication) = handle.web_followup_revision(id, *revision)?;
                foreground::resume_followup(
                    app,
                    &receipt,
                    publication,
                    &target.expected_instance,
                    target.expected_revision,
                )?;
            }
        }
        Ok(Reply::Done {})
    }
}

pub(super) async fn handle(
    Extension(app): Extension<AppState>,
    payload: std::result::Result<Json<Command>, axum::extract::rejection::JsonRejection>,
) -> ApiResult<Json<Reply>> {
    if !prompt_input::private_browser(&app) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "private browser owner required",
        ));
    }
    let Json(command) =
        payload.map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid follow-up action"))?;
    let revision = command.target().expected_revision;
    let worker = app.clone();
    let result = store_work(move || command.execute(&worker)).await;
    if !auth_alive(&app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "session expired"));
    }
    let reply = result?;
    if !matches!(reply, Reply::Done {}) {
        idle_revision(&app, revision)?;
    }
    Ok(Json(reply))
}

#[test]
fn queue_requires_a_named_action_and_only_its_fields() {
    let mut body = serde_json::json!({
        "expected_instance": "i", "expected_revision": 0,
        "session_id": "s", "branch_id": "b", "action": "list"
    });
    let valid =
        |body: &serde_json::Value| serde_json::from_str::<Command>(&body.to_string()).is_ok();
    assert!(valid(&body));
    body["action"] = "status".into();
    assert!(valid(&body));

    for action in ["hold", "resume"] {
        let mut change = body.clone();
        change["action"] = action.into();
        assert!(!valid(&change));
        change["agent_revision"] = "7".into();
        assert!(!valid(&change));
        change["agent_revision"] = 7.into();
        assert!(valid(&change));
        change["revision"] = 1.into();
        assert!(!valid(&change));
    }

    let mut stop = body.clone();
    stop["action"] = "stop_retry".into();
    assert!(!valid(&stop));
    stop["turn"] = "7".into();
    assert!(!valid(&stop));
    stop["turn"] = (-1).into();
    assert!(!valid(&stop));
    stop["turn"] = 7.into();
    assert!(valid(&stop));
    stop["run_id"] = 7.into();
    assert!(!valid(&stop));

    body["action"] = "stop".into();
    assert!(!valid(&body));
    body["action"] = 0.into();
    assert!(!valid(&body));
    body["action"] = "list".into();
    body["id"] = "unexpected".into();
    assert!(!valid(&body));
    body["action"] = "status".into();
    assert!(!valid(&body));
    for action in ["run", "reconcile", "recover", "retire"] {
        let mut selected = body.clone();
        selected["action"] = action.into();
        assert!(!valid(&selected));
        selected["revision"] = 1.into();
        assert!(valid(&selected));
        selected["turn"] = 1.into();
        assert!(!valid(&selected));
    }
}

#[test]
fn status_exposes_only_retry_metadata_in_epoch_milliseconds() {
    let retry = aw_store::PendingRetry {
        turn: 7,
        next_attempt: 3,
        max_attempts: 2,
        at_head: false,
        claimed: true,
        due_at: 1_700_000_000_123_456,
        deadline_at: Some(1_700_000_060_123_456),
        policy_blocked: true,
        unknown_attempts: 1,
    };
    let reply = status(None, vec![retry], None).unwrap();
    assert_eq!(
        serde_json::to_value(reply).unwrap(),
        serde_json::json!({"budget": null, "retries": [{
            "turn": 7, "next_attempt": 3, "max_attempts": 2,
            "at_head": false, "claimed": true,
            "due_at": 1_700_000_000_123_i64, "deadline_at": 1_700_000_060_123_i64,
            "policy_blocked": true, "unknown_attempts": 1
        }]})
    );
}
