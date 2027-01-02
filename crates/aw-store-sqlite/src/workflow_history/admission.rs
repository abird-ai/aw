use super::*;
use serde::Deserialize;

/// Private execution evidence recorded by a retired workflow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkflowHarnessAdmission {
    pub parent_run_id: String,
    pub ordinal: u32,
    pub harness: Option<HarnessBinding>,
}

pub(super) enum Workflow {
    Planner,
    Review,
}

pub(super) fn harness_admission(
    tx: &Connection,
    actor: &PrincipalId,
    workflow: Workflow,
    id: &str,
) -> Result<Option<WorkflowHarnessAdmission>> {
    let (owner_query, entity, kind) = match workflow {
        Workflow::Planner => (
            "SELECT actor_user_id FROM planner_operations WHERE id=?1",
            "planner_operation",
            "planner.started",
        ),
        Workflow::Review => (
            "SELECT actor_user_id FROM review_operations WHERE id=?1",
            "review_operation",
            "review.started",
        ),
    };
    let user =
        user_for_principal(tx, actor)?.ok_or(Error::Denied("workflow operation unavailable"))?;
    let owner: Option<String> = db(tx.query_row(owner_query, [id], |row| row.get(0)).optional())?;
    if owner.as_deref() != Some(user.as_str()) {
        return Err(Error::Denied("workflow operation unavailable"));
    }
    let (root_id, session, branch, turn, started_at) = match workflow {
        Workflow::Planner => {
            let op = planner::planner_operation_row(tx, id)?;
            (
                op.root_id,
                op.parent_session_id,
                op.parent_branch_id,
                op.parent_turn_id,
                op.started_at,
            )
        }
        Workflow::Review => {
            let op = reviews::review_operation_row(tx, id)?;
            (
                op.root_id,
                op.parent_session_id,
                op.parent_branch_id,
                op.parent_turn_id,
                op.started_at,
            )
        }
    };
    authorize(tx, &session, actor, false)?;
    let (store, payload) = {
        let mut query = db(tx.prepare_cached(
            "SELECT store_id,payload_json FROM commit_log
                 WHERE entity_type=?1 AND entity_id=?2 AND kind=?3 LIMIT 2",
        ))?;
        let mut rows = db(query.query(params![entity, id, kind]))?;
        let Some(row) = db(rows.next())? else {
            return Ok(None);
        };
        let store: String = db(row.get(0))?;
        let payload: String = db(row.get(1))?;
        if db(rows.next())?.is_some() {
            return Err(Error::Storage("duplicate archived admission fact"));
        }
        (store, payload)
    };
    if store != crate::store_scope::StoreId::load(tx)?.as_str() {
        return Err(Error::Conflict(
            "archived admission belongs to another Store",
        ));
    }
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct AdmissionFact {
        schema: u32,
        sync_scope: String,
        operation_id: String,
        root_id: String,
        parent_run_id: String,
        session_id: String,
        branch_id: String,
        turn_id: u64,
        ordinal: u32,
        agent_ref: Option<String>,
        native_harness: Option<aw_agent_core::HarnessExecutionPin>,
    }
    let payload: serde_json::Value = decode(&payload)?;
    if payload.get("native_harness").is_none() {
        return Err(Error::Storage(
            "archived admission lacks execution selection",
        ));
    }
    let fact: AdmissionFact = serde_json::from_value(payload)
        .map_err(|_| Error::Storage("invalid archived admission fact"))?;
    let root = crate::subagents::delegation_root_row(tx, &root_id)?;
    if fact.schema != 1
        || fact.sync_scope != "local"
        || fact.operation_id != id
        || fact.root_id != root_id
        || fact.session_id != session
        || fact.branch_id != branch
        || fact.turn_id != turn
        || fact.ordinal == 0
        || fact.ordinal > root.model_attempts_started
        || started_at.is_none()
    {
        return Err(Error::Storage(
            "archived admission differs from original operation",
        ));
    }
    let original_run: bool = db(tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM runs
             WHERE id=?1 AND session_id=?2 AND branch_id=?3 AND turn_id=?4)",
        params![fact.parent_run_id, session, branch, turn],
        |row| row.get(0),
    ))?;
    if !original_run {
        return Err(Error::Storage(
            "archived admission lost its original parent Turn",
        ));
    }
    let harness = match fact.native_harness {
        Some(pin) => {
            let constraint =
                crate::harness_binding::constraint_from_run_in(tx, &fact.parent_run_id)?;
            let binding = crate::harness_binding::validate_constraint_in(
                tx,
                actor,
                &session,
                &branch,
                &constraint,
                Some(&pin),
            )?
            .ok_or(Error::Storage("archived admission has no exact binding"))?;
            if fact.agent_ref.as_deref() != Some(binding.agent_ref.as_str()) {
                return Err(Error::Storage("archived admission Agent identity changed"));
            }
            Some(binding)
        }
        None if fact.agent_ref.is_none() => None,
        None => {
            return Err(Error::Storage(
                "fixed archived admission has a native Agent",
            ))
        }
    };

    Ok(Some(WorkflowHarnessAdmission {
        parent_run_id: fact.parent_run_id,
        ordinal: fact.ordinal,
        harness,
    }))
}
