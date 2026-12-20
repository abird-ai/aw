//! Small backend-neutral owner composition of JSONL active-tail compaction.
//! The shared Agent SummaryExecutor is the ONLY paid tool-free generator, and
//! SessionCursor owns append-only intent/result/CAS. Both full and minimal
//! frontends call this, instead of copying a second summary execution loop.
use aw_agent_core::{Agent, CompactionPlan, CompactionPolicy, Error, Outcome, Result};
use aw_store_api::SessionCursor;
use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

pub async fn compact(
    agent: &mut Agent,
    cursor: &Arc<dyn SessionCursor>,
    policy: &CompactionPolicy,
) -> Result<u64> {
    policy.validate()?;
    let view = cursor.view()?;
    if &view.session.owner != agent.actor()
        || view.session.binding.profile_hint != agent.options().profile
    {
        return Err(Error::Denied(
            "current Agent actor/account differs from JSONL Session",
        ));
    }
    // Compaction updates the current projection; it is not a Session switch.
    let turn_journal = cursor.journal();
    let scope = turn_journal
        .invocation_scope()?
        .ok_or(Error::Denied("missing JSONL journal scope"))?;
    if scope.session_id != view.session.id
        || scope.branch_id != view.branch.id
        || agent
            .execution_binding()
            .is_some_and(|b| b.session_id() != scope.session_id || b.branch_id() != scope.branch_id)
    {
        return Err(Error::Denied(
            "compaction target differs from bound Session/branch",
        ));
    }
    if (agent.is_journaled() || agent.harness_execution_pin().is_some())
        && (agent.journal_scope()?.as_ref() != Some(&scope)
            || turn_journal.owner_incarnation().is_none()
            || agent.journal_owner_incarnation() != turn_journal.owner_incarnation())
    {
        return Err(Error::Denied(
            "compaction target differs from attached journal",
        ));
    }
    if let Some(request) = cursor.compaction_ready()? {
        let projected = cursor.apply_compaction(&request)?;
        let through = projected.compacted_through;
        agent.load_history(projected, Some(turn_journal))?;
        return Ok(through);
    }
    if agent.needs_reconciliation() || view.history.needs_reconciliation {
        return Err(Error::Denied(
            "unresolved effects or an uncertain paid summary require inspection",
        ));
    }
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Storage("system time unavailable"))?
        .as_nanos();
    let request_id = format!("r10_{}_{}", view.history.next_turn_id, at);
    let plan = CompactionPlan::prepare(&view.history, cursor.session_id(), &request_id, policy)?;
    let selected = agent.default_selection()?;
    if !agent.summary_enabled(&selected)? {
        return Err(Error::Denied("Session compaction is not set to summary"));
    }
    if selected.identity().actor != view.session.owner
        || selected.identity().account_id != view.session.binding.profile_hint
    {
        return Err(Error::Denied(
            "selected summary payer differs from JSONL Session",
        ));
    }
    let journal = cursor.compaction_journal(plan.clone())?;
    let result = agent
        .summary_executor()?
        .execute(
            &selected,
            &plan.input,
            journal.as_ref(),
            std::future::pending::<()>(),
        )
        .await?;
    if result.outcome != Outcome::Completed {
        return Err(Error::Protocol(
            "summary incomplete; no projection change or paid attempt replay",
        ));
    }
    let projected = cursor.apply_compaction(&plan.request_id)?;
    let through = projected.compacted_through;
    agent.load_history(projected, Some(turn_journal))?;
    Ok(through)
}

#[cfg(test)]
mod tests;
