//! Read-only compatibility for records written by the retired built-in workflows.
use super::*;

mod admission;
mod planner;
mod records;
mod reviews;
mod teams;
pub use admission::WorkflowHarnessAdmission;
pub use planner::*;
pub use records::*;
pub use reviews::*;
pub use teams::*;

/// Preserve uncertainty for old in-flight work after an exclusive owner restart.
pub(super) fn recover_in(c: &Connection, direct: bool) -> Result<()> {
    if direct {
        return Ok(());
    }
    let at = now();
    db(c.execute(
        "UPDATE team_run_members
         SET state='interrupted',started_at=COALESCE(started_at,?1),settled_at=?1,
             error='owner restarted before team member/join completion; no automatic replay'
         WHERE state IN ('pending','running')
           AND team_run_id IN (
             SELECT id FROM team_runs WHERE state IN ('admitted','running')
           )",
        [at],
    ))?;
    db(c.execute(
        "UPDATE team_runs
         SET state='interrupted',started_at=COALESCE(started_at,?1),settled_at=?1,
             failure_code='owner_restart_interrupted'
         WHERE state IN ('admitted','running')",
        [at],
    ))?;
    db(c.execute(
        "UPDATE planner_task_runs
         SET state='interrupted',started_at=COALESCE(started_at,?1),settled_at=?1,
             error='owner restarted before planned task/join completion; no automatic replay'
         WHERE state IN ('pending','running')
           AND planner_operation_id IN (
             SELECT id FROM planner_operations WHERE state IN ('planned','running')
           )",
        [at],
    ))?;
    db(c.execute(
        "UPDATE planner_operations
         SET state='interrupted',settled_at=?1,error='owner restarted before workflow completion; no automatic task replay'
         WHERE state IN ('admitted','planned','running')",
        [at],
    ))?;
    db(c.execute(
        "UPDATE planner_operations
         SET state='unknown',settled_at=?1,error='owner restarted after planner provider intent; no automatic replay'
         WHERE state='started'",
        [at],
    ))?;
    db(c.execute(
        "UPDATE review_operations
         SET state='interrupted',settled_at=?1,
             error='owner restarted before guardian provider intent; no automatic replay'
         WHERE state='admitted'",
        [at],
    ))?;
    db(c.execute(
        "UPDATE review_operations
         SET state='unknown',settled_at=?1,
             error='owner restarted after guardian provider intent; no automatic replay'
         WHERE state='started'",
        [at],
    ))?;
    Ok(())
}
