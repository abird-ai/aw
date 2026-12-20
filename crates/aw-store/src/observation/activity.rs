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
pub(crate) fn queue_visible(c: &Connection, caller: &PrincipalId, session: &str) -> Result<bool> {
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
            let queue = actor_queue::owner_queue_matching_in(c, caller, session, |fact| {
                fact.state.needs_inspection() || fact.outstanding_on(session, branch)
            })?;
            let mut queue_blocked = false;
            let mut queued = 0;
            for fact in queue {
                queue_blocked |= fact.state.needs_inspection();
                queued += u64::from(fact.outstanding_on(session, branch));
            }
            let control_blocked =
                actor_control::owner_has_current_matching_in(c, caller, session, |f| {
                    f.state.needs_inspection()
                })?;
            let blocked = queue_blocked
                || control_blocked
                || !branch_activity.has_active_run
                    && context::needs_reconciliation_in(c, &session_in(c, session)?)?;
            let state = if blocked {
                AgentJobState::Blocked
            } else if branch_activity.has_active_run {
                AgentJobState::Running
            } else {
                AgentJobState::Idle
            };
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

pub(super) fn settled_outcome(outcome: aw_agent_core::Outcome) -> SettledTurnOutcome {
    use aw_agent_core::Outcome;
    match outcome {
        Outcome::Completed => SettledTurnOutcome::Completed,
        Outcome::Failed => SettledTurnOutcome::Failed,
        Outcome::Cancelled => SettledTurnOutcome::Cancelled,
        Outcome::Incomplete => SettledTurnOutcome::Incomplete,
    }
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
                    && actor_control::owner_has_current_matching_in(c, caller, session, |f| {
                        f.admission.branch_id == *branch
                            && f.admission.turn_id == turn
                            && f.admission.action == crate::ActorControlAction::CancelTurn
                            && matches!(
                                f.state,
                                crate::ActorControlState::Prepared
                                    | crate::ActorControlState::Applied
                                    | crate::ActorControlState::Unknown
                            )
                    })?;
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
                && actor_queue::owner_queue_matching_in(c, caller, session, |fact| {
                    fact.waits_for_next(session, branch, turn)
                })?
                .next()
                .is_some();
            return Ok((waiting.then_some(TurnJobActivity::Waiting), None));
        }
    }
    Ok(
        match crate::history_owner::inherited_outcome_in(c, caller, session, branch, turn)? {
            Some((outcome, scope)) => {
                let outcome = settled_outcome(outcome);
                (Some(TurnJobActivity::Settled { outcome }), Some(scope))
            }
            None => (None, None),
        },
    )
}
