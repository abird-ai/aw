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
    #[serde(skip)]
    LocalDelivery {
        target: Target,
        request_id: String,
        key: String,
        revision: u64,
        step: aw_client::protocol::DeliveryStep,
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
        #[serde(skip_serializing_if = "Vec::is_empty")]
        balances: Vec<aw_store::ChatBudgetView>,
        #[serde(skip_serializing_if = "Option::is_none")]
        admission: Option<Admission>,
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

impl Admission {
    fn new(state: AgentAdmission, revision: u64) -> Self {
        Self {
            held: state == AgentAdmission::Held,
            revision,
        }
    }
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
    balances: Vec<aw_store::ChatBudgetView>,
    retries: Vec<aw_store::PendingRetry>,
    recovery: Option<String>,
    admission: Option<Admission>,
) -> Reply {
    let epoch_ms = |micros: i64| micros.div_euclid(1_000);
    // Keep the legacy block and the private rows on the same side of a renewal.
    // Only the legacy fields use milliseconds; balance rows retain Store units.
    let budget = match balances.last() {
        Some(&aw_store::ChatBudgetView::Blocked { reason, renews_at }) => Some(Budget {
            reason,
            reset_at: renews_at.map(epoch_ms),
        }),
        _ => None,
    };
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
    Reply::Status {
        budget,
        balances,
        admission,
        retries,
        recovery,
    }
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
            | Self::LocalDelivery { target, .. }
            | Self::Run { target, .. } => target,
        }
    }

    fn execute(&self, app: &AppState) -> Result<Reply> {
        let target = self.target();
        let session = &app.0.session;
        // Keep both guards in the blocking worker even if the caller disconnects.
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
            return Err(Error::Denied("session expired"));
        }
        match self {
            Self::List { .. } => {
                let (items, state, revision, delivery) = handle.web_followup_queue()?;
                return Ok(Reply::List {
                    items,
                    delivery,
                    admission: Admission::new(state, revision),
                });
            }
            Self::Hold { agent_revision, .. } => {
                handle.set_web_admission(AgentAdmission::Held, *agent_revision)?;
            }
            Self::Resume { agent_revision, .. } => {
                handle.set_web_admission(AgentAdmission::Open, *agent_revision)?;
            }
            Self::Status { .. } => {
                // Keep the private Queue editor checks, not just Agent View.
                let (_, retries) = handle.web_queue_status()?;
                let balances = handle.chat_budget_status()?;
                let recovery = handle.head_recovery_notice()?;
                // The browser gets admission with List. IPC needs no mailbox scan.
                let admission = if matches!(app.1, Authority::Local(_)) {
                    let agent = handle.store().branch_agent_snapshot(
                        &session.actor,
                        &target.session_id,
                        &target.branch_id,
                    )?;
                    Some(Admission::new(agent.admission, agent.rev))
                } else {
                    None
                };
                target.current(app)?;
                return Ok(status(balances, retries, recovery, admission));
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
            Self::LocalDelivery {
                request_id,
                key,
                revision,
                step,
                ..
            } => {
                use aw_client::protocol::DeliveryStep;
                let id = composer_input::delivery_id(
                    &handle,
                    &session.actor,
                    request_id,
                    key,
                    *revision,
                )?;
                match step {
                    DeliveryStep::Copy => {
                        let text = handle.copy_composer_delivery(&id, *revision, request_id)?;
                        target.current(app)?;
                        return Ok(Reply::Preview { text });
                    }
                    DeliveryStep::RetireAfterCopy => {
                        handle.retire_composer_delivery(&id, *revision, request_id)?
                    }
                    DeliveryStep::Reconcile => {
                        let run = handle.reconcile_composer_delivery(&id, *revision, request_id)?;
                        return Ok(Reply::Reconciled {
                            turn: run.turn,
                            completed: run.status == aw_store::TurnStatus::Completed,
                        });
                    }
                }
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

pub(super) fn native_available(app: &AppState) -> bool {
    matches!(app.1, Authority::Local(_))
        && auth_alive(app)
        && !app.0.owned_sessions_only
        && app
            .0
            .session
            .store
            .as_ref()
            .is_some_and(|store| store.directory().is_some())
}

pub(super) async fn native(
    app: &AppState,
    query: aw_client::protocol::QueueStatusQuery,
    change: Option<aw_client::protocol::QueueChange>,
) -> ApiResult<Reply> {
    use aw_client::protocol::QueueChange;
    if !native_available(app) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "private local Queue owner required",
        ));
    }
    let target = Target {
        expected_instance: query.expected_instance,
        expected_revision: query.expected_revision,
        session_id: query.session_id,
        branch_id: query.branch_id,
    };
    let command = match change {
        None => Command::Status { target },
        Some(QueueChange::Hold { agent_revision }) => Command::Hold {
            target,
            agent_revision,
        },
        Some(QueueChange::Resume { agent_revision }) => Command::Resume {
            target,
            agent_revision,
        },
        Some(QueueChange::StopRetry { turn }) => Command::StopRetry { target, turn },
        Some(QueueChange::Delivery {
            request_id,
            key,
            revision,
            step,
        }) => Command::LocalDelivery {
            target,
            request_id,
            key,
            revision,
            step,
        },
    };
    run_command(app, command).await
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
    run_command(&app, command).await.map(Json)
}

async fn run_command(app: &AppState, command: Command) -> ApiResult<Reply> {
    let revision = command.target().expected_revision;
    let worker = app.clone();
    let result = store_work(move || command.execute(&worker)).await;
    if !auth_alive(app) {
        return Err(ApiError(StatusCode::UNAUTHORIZED, "session expired"));
    }
    let reply = result?;
    if !matches!(reply, Reply::Done {}) {
        idle_revision(app, revision)?;
    }
    Ok(reply)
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
fn status_preserves_balance_micros_and_legacy_milliseconds() {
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
    let block = aw_store::ChatBudgetView::Blocked {
        reason: "limit reached",
        renews_at: Some(1_700_000_030_123_456),
    };
    let reply = status(vec![block], vec![retry], Some("inspect".into()), None);
    assert_eq!(
        serde_json::to_value(reply).unwrap(),
        serde_json::json!({
            "budget": {"reason": "limit reached", "reset_at": 1_700_000_030_123_i64},
            "balances": [{
                "kind": "blocked", "reason": "limit reached", "renews_at": 1_700_000_030_123_456_i64
            }],
            "recovery": "inspect",
            "retries": [{
                "turn": 7, "next_attempt": 3, "max_attempts": 2,
                "at_head": false, "claimed": true,
                "due_at": 1_700_000_000_123_i64, "deadline_at": 1_700_000_060_123_i64,
                "policy_blocked": true, "unknown_attempts": 1
            }]
        })
    );
}
