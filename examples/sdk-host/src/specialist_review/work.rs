use super::{fixture, Result};
use aw_agent_core::{Agent, Error, Outcome, PlannerInput, ProviderSelection, Turn};
use aw_pipeline::{
    join_planner_results, text_sha256, PlannerEvidence, PlannerTask, PlannerTaskResult,
    MAX_PLANNER_TASK_IMPORT_BYTES,
};
use aw_store::{
    BranchInfo, DelegationLimits, PlannerJoinInfo, PlannerOperationInfo, SessionInfo, SessionStore,
    SubagentMode,
};
use aw_store_api::SessionBackend;
use std::{future::pending, sync::Arc};

const LIMITS: DelegationLimits = DelegationLimits {
    max_children_created: 1,
    max_active_children: 1,
    max_model_attempts: 3, // planner, specialist, guardian
    max_depth: 1,
    deadline_seconds: 300,
};

pub(super) async fn run(
    store: &SessionStore,
    parent: &SessionInfo,
    branch: &BranchInfo,
    turn_id: u64,
    parent_agent: &Agent,
) -> Result<PlannerJoinInfo> {
    let actor = parent_agent.actor();
    let specialist = parent_agent.default_selection()?;
    let planner = parent_agent.provider_accounts().select(
        actor,
        &specialist.identity().account_id,
        "planner",
    )?;
    let input = PlannerInput {
        strategy_revision_id: fixture::strategy(store, "planner", planner.identity())?,
        evidence: PlannerEvidence {
            task: fixture::OBJECTIVE.into(),
            allowed_roles: vec![fixture::ROLE.into()],
            max_tasks: 1,
        },
        timeout_seconds: 30,
    };
    let plan = store.planner_admit(
        actor,
        &parent.id,
        &branch.id,
        turn_id,
        LIMITS,
        None,
        &input,
        planner.identity(),
    )?;
    let journal = store.planner_journal(actor.clone(), &plan.id)?;
    let result = parent_agent
        .planner_executor()?
        .execute(&planner, &input, &journal, pending())
        .await?;
    let proposal = result.proposal.ok_or_else(|| {
        result
            .error
            .unwrap_or_else(|| "planner did not produce a proposal".into())
    })?;
    let [task] = proposal.tasks.as_slice() else {
        return Err("expected one validated specialist task".into());
    };
    store.planner_start_task(actor, &plan.id, &task.id)?;
    let answer = match run_specialist(store, parent_agent, specialist, &plan, task).await {
        Ok(answer) => answer,
        Err(error) => {
            store.planner_fail_task(actor, &plan.id, &task.id, &error.to_string())?;
            return Err(error);
        }
    };
    let receipt = join_planner_results(
        &input.evidence,
        &proposal,
        vec![PlannerTaskResult {
            id: task.id.clone(),
            role: task.role.clone(),
            answer,
            answer_truncated: false,
        }],
    )?;
    let (_, joined) = store.planner_join(actor, &plan.id, &receipt)?;
    Ok(joined)
}

async fn run_specialist(
    store: &SessionStore,
    parent: &Agent,
    selected: ProviderSelection,
    plan: &PlannerOperationInfo,
    task: &PlannerTask,
) -> Result<String> {
    let actor = parent.actor();
    let mut options = parent.options().clone();
    options.max_output_bytes = options.max_output_bytes.min(MAX_PLANNER_TASK_IMPORT_BYTES);
    let mut specialist = Agent::builder_from_selection(selected.clone(), options).build()?;
    let (root, allocation) = store.reserve_delegation_child(
        actor,
        &plan.parent_session_id,
        &plan.parent_branch_id,
        plan.parent_turn_id,
        LIMITS,
        None,
        1,
    )?;
    let created = store.create_subagent_session(
        actor,
        &plan.parent_session_id,
        &plan.parent_branch_id,
        plan.parent_turn_id,
        &task.id,
        &text_sha256(&task.task),
        selected.identity(),
        &root.id,
        &allocation.id,
        allocation.depth,
        "off",
        None,
        SubagentMode::Foreground,
    );
    let (relation, child, branch) = match created {
        Ok(created) => created,
        Err(error) => {
            store.fail_delegation_child_allocation(actor, &allocation.id, &error.to_string())?;
            return Err(error.into());
        }
    };
    if let Err(error) = store.mark_subagent_running(actor, &relation.id) {
        store.fail_admitted_subagent(actor, &relation.id, &error.to_string())?;
        return Err(error.into());
    }
    let invoked: aw_agent_core::Result<Turn> = async {
        let (view, handle) = store.activate(actor, &child.id, &branch.id)?;
        specialist.load_history(
            view.history,
            Some(Arc::new(handle.with_delegation_budget(root.id))),
        )?;
        let binding = store.agent_binding(actor, &child.id, &branch.id)?;
        let reference = format!(
            "/d:{}/i:{}/p:{}/a:{}",
            binding.domain_handle,
            binding.identity_handle,
            binding.project_handle,
            binding.agent_handle
        );
        specialist.bind_execution_owner(store.agent_execution_binding(actor, &reference)?)?;
        specialist
            .prompt_as(&selected, &task.task, pending(), |_| Ok(()))
            .await
    }
    .await;
    let turn = match invoked {
        Ok(turn) if turn.outcome == Outcome::Completed => turn,
        Ok(turn) => {
            let state = if turn.outcome == Outcome::Cancelled {
                "cancelled"
            } else {
                "failed"
            };
            let detail = turn
                .error
                .as_deref()
                .unwrap_or("specialist turn did not complete");
            store.settle_subagent(actor, &relation.id, state, Some(detail))?;
            return Err(detail.into());
        }
        Err(error) => {
            let state = if matches!(error, Error::Cancelled) {
                "cancelled"
            } else {
                "failed"
            };
            store.settle_subagent(actor, &relation.id, state, Some(&error.to_string()))?;
            return Err(error.into());
        }
    };
    store.settle_subagent(actor, &relation.id, "completed", None)?;
    store.planner_complete_task(
        actor,
        &plan.id,
        &task.id,
        &relation.id,
        &child.id,
        &turn.answer,
        false,
    )?;
    Ok(turn.answer)
}
