//! Queue and control status comes from the original Session owner's audit.
use crate::{
    actor_control, actor_queue, context, principal_is_session_owner, session_in,
    turn_observation::{self, ReadAuthority, TurnStatus},
    AgentLifecycle, AgentTurnView, PrincipalId, Result,
};
use aw_control::{AgentJobActivity, AgentJobState, SettledTurnOutcome, TurnJobActivity};
use rusqlite::Connection;

// Queue details require the original Session owner and an accessible
// Session tree, in addition to the Agent View checked by the outer read.
fn queue_visible(c: &Connection, caller: &PrincipalId, session: &str) -> Result<bool> {
    if !principal_is_session_owner(c, session, caller)? {
        return Ok(false);
    }
    match context::authorize_tree(c, session, caller) {
        Ok(_) => Ok(true),
        Err(crate::Error::Denied(_)) => Ok(false),
        Err(error) => Err(error),
    }
}

pub(super) fn agent_activity_in(
    c: &Connection,
    caller: &PrincipalId,
    authority: &ReadAuthority,
    lifecycle: AgentLifecycle,
) -> Result<Option<AgentJobActivity>> {
    let (session, branch) = (&authority.session, &authority.branch);
    if !queue_visible(c, caller, session)? {
        return Ok(None);
    }
    let branch_activity = turn_observation::branch_activity_in(c, session, branch)?;
    let (state, queued) = match lifecycle {
        AgentLifecycle::Closed => (AgentJobState::Closed, 0),
        AgentLifecycle::Closing => (AgentJobState::Closing, 0),
        AgentLifecycle::Open => {
            let queue = actor_queue::owner_queue_in(c, caller, session)?;
            let controls = actor_control::owner_controls_in(c, caller, session)?;
            let blocked = queue.iter().any(|f| f.state.needs_inspection())
                || controls.iter().any(|f| f.state.needs_inspection())
                || !branch_activity.has_active_run
                    && context::needs_reconciliation_in(c, &session_in(c, session)?)?;
            let state = if blocked {
                AgentJobState::Blocked
            } else if branch_activity.has_active_run {
                AgentJobState::Running
            } else {
                AgentJobState::Idle
            };
            let queued = queue
                .iter()
                .filter(|f| f.outstanding_on(session, branch))
                .count() as u64;
            (state, queued)
        }
    };
    Ok(Some(AgentJobActivity {
        state,
        queued: queued.into(),
        current_turn: branch_activity
            .active_turn
            .unwrap_or(branch_activity.next_turn)
            .into(),
    }))
}

pub(super) fn turn_activity_in(
    c: &Connection,
    caller: &PrincipalId,
    authority: &ReadAuthority,
    turn: u64,
    observation: Option<&AgentTurnView>,
) -> Result<(Option<TurnJobActivity>, Option<[u8; 32]>)> {
    let (session, branch) = (&authority.session, &authority.branch);
    if let Some(observation) = observation {
        let activity = match observation.status {
            TurnStatus::Running => {
                let cancelling = queue_visible(c, caller, session)?
                    && actor_control::owner_controls_in(c, caller, session)?
                        .iter()
                        .any(|f| {
                            f.admission.branch_id == *branch
                                && f.admission.turn_id == turn
                                && f.admission.action == crate::ActorControlAction::CancelTurn
                                && matches!(
                                    f.state,
                                    crate::ActorControlState::Prepared
                                        | crate::ActorControlState::Applied
                                        | crate::ActorControlState::Unknown
                                )
                        });
                if cancelling {
                    TurnJobActivity::Cancelling
                } else {
                    TurnJobActivity::Running
                }
            }
            TurnStatus::Completed => TurnJobActivity::Settled {
                outcome: SettledTurnOutcome::Completed,
            },
            TurnStatus::Failed => TurnJobActivity::Settled {
                outcome: SettledTurnOutcome::Failed,
            },
            TurnStatus::Cancelled => TurnJobActivity::Settled {
                outcome: SettledTurnOutcome::Cancelled,
            },
            TurnStatus::Incomplete | TurnStatus::Interrupted => TurnJobActivity::Settled {
                outcome: SettledTurnOutcome::Incomplete,
            },
        };
        return Ok((Some(activity), None));
    }
    if queue_visible(c, caller, session)? {
        let branch_activity = turn_observation::branch_activity_in(c, session, branch)?;
        if turn >= branch_activity.next_turn {
            let waiting = turn == branch_activity.next_turn
                && actor_queue::owner_queue_in(c, caller, session)?
                    .iter()
                    .any(|f| f.waits_for_next(session, branch, turn));
            return Ok((waiting.then_some(TurnJobActivity::Waiting), None));
        }
    }
    Ok(
        match crate::history_owner::inherited_outcome_in(c, caller, session, branch, turn)? {
            Some((outcome, scope)) => {
                let outcome = match outcome {
                    aw_agent_core::Outcome::Completed => SettledTurnOutcome::Completed,
                    aw_agent_core::Outcome::Failed => SettledTurnOutcome::Failed,
                    aw_agent_core::Outcome::Cancelled => SettledTurnOutcome::Cancelled,
                    aw_agent_core::Outcome::Incomplete => SettledTurnOutcome::Incomplete,
                };
                (Some(TurnJobActivity::Settled { outcome }), Some(scope))
            }
            None => (None, None),
        },
    )
}
