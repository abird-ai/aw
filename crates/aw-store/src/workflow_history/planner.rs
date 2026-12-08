use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannerOperationInfo {
    pub id: String,
    pub root_id: String,
    pub parent_session_id: String,
    pub parent_branch_id: String,
    pub parent_turn_id: u64,
    pub strategy_revision_id: String,
    pub planner_identity: InvocationIdentity,
    pub state: String,
    pub input_sha256: String,
    pub proposal_sha256: Option<String>,
    pub proposal: Option<ArchivedPlannerProposal>,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub planned_at: Option<i64>,
    pub settled_at: Option<i64>,
    pub error: Option<String>,
}

pub type PlannerHarnessAdmission = WorkflowHarnessAdmission;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannerTaskRunInfo {
    pub planner_operation_id: String,
    pub task_id: String,
    pub ordinal: usize,
    pub role: String,
    pub dependencies: Vec<String>,
    pub state: String,
    pub subagent_id: Option<String>,
    pub child_session_id: Option<String>,
    pub answer_sha256: Option<String>,
    pub answer_truncated: bool,
    pub started_at: Option<i64>,
    pub settled_at: Option<i64>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannerJoinInfo {
    pub planner_operation_id: String,
    pub manifest: serde_json::Value,
    pub joined_sha256: String,
    pub created_at: i64,
}

pub(super) fn planner_operation_row(c: &Connection, id: &str) -> Result<PlannerOperationInfo> {
    let mut statement = db(c.prepare_cached(
        "SELECT root_id,parent_session_id,parent_branch_id,parent_turn_id,
                    strategy_revision_id,planner_identity_json,state,input_sha256,
                    proposal_sha256,proposal_json,created_at,started_at,
                    planned_at,settled_at,error,evidence_json
             FROM planner_operations WHERE id=?1",
    ))?;
    let mut rows = db(statement.query([id]))?;
    let row = db(rows.next())?.ok_or(Error::Denied("planner operation unavailable"))?;
    records::check_planner_evidence(&db(row.get::<_, String>(15))?)?;
    Ok(PlannerOperationInfo {
        id: id.to_owned(),
        root_id: db(row.get(0))?,
        parent_session_id: db(row.get(1))?,
        parent_branch_id: db(row.get(2))?,
        parent_turn_id: db(row.get(3))?,
        strategy_revision_id: db(row.get(4))?,
        planner_identity: decode(&db(row.get::<_, String>(5))?)?,
        state: db(row.get(6))?,
        input_sha256: db(row.get(7))?,
        proposal_sha256: db(row.get(8))?,
        proposal: db(row.get::<_, Option<String>>(9))?
            .as_deref()
            .map(decode)
            .transpose()?,
        created_at: db(row.get(10))?,
        started_at: db(row.get(11))?,
        planned_at: db(row.get(12))?,
        settled_at: db(row.get(13))?,
        error: db(row.get(14))?,
    })
}

fn planner_task_row(
    c: &Connection,
    operation_id: &str,
    task_id: &str,
) -> Result<PlannerTaskRunInfo> {
    let mut statement = db(c.prepare_cached(
        "SELECT ordinal,role,state,subagent_id,child_session_id,answer_sha256,
                    answer_truncated,started_at,settled_at,error,dependencies_json
             FROM planner_task_runs WHERE planner_operation_id=?1 AND task_id=?2",
    ))?;
    let mut rows = db(statement.query(params![operation_id, task_id]))?;
    let row = db(rows.next())?.ok_or(Error::Denied("planner task unavailable"))?;
    Ok(PlannerTaskRunInfo {
        planner_operation_id: operation_id.to_owned(),
        task_id: task_id.to_owned(),
        ordinal: db(row.get(0))?,
        role: db(row.get(1))?,
        state: db(row.get(2))?,
        subagent_id: db(row.get(3))?,
        child_session_id: db(row.get(4))?,
        answer_sha256: db(row.get(5))?,
        answer_truncated: db(row.get(6))?,
        started_at: db(row.get(7))?,
        settled_at: db(row.get(8))?,
        error: db(row.get(9))?,
        dependencies: decode(&db(row.get::<_, String>(10))?)?,
    })
}

fn planner_task_rows(c: &Connection, operation_id: &str) -> Result<Vec<PlannerTaskRunInfo>> {
    let mut q = db(c.prepare(
        "SELECT task_id FROM planner_task_runs WHERE planner_operation_id=?1 ORDER BY ordinal",
    ))?;
    let rows = db(q.query_map([operation_id], |r| r.get::<_, String>(0)))?;
    let ids = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
    ids.into_iter()
        .map(|task_id| planner_task_row(c, operation_id, &task_id))
        .collect()
}

impl SessionStore {
    pub fn planner_operation(
        &self,
        actor: &PrincipalId,
        operation_id: &str,
    ) -> Result<PlannerOperationInfo> {
        let c = self.connection()?;
        let op = planner_operation_row(&c, operation_id)?;
        authorize(&c, &op.parent_session_id, actor, false)?;
        Ok(op)
    }

    /// Inspect private execution evidence through its original owners. Missing
    /// evidence remains uncaptured; it is never inferred from parent provenance.
    pub fn planner_harness_admission(
        &self,
        actor: &PrincipalId,
        operation_id: &str,
    ) -> Result<Option<PlannerHarnessAdmission>> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let admission =
            admission::harness_admission(&tx, actor, admission::Workflow::Planner, operation_id)?;
        db(tx.commit())?;
        Ok(admission)
    }

    pub fn planner_tasks(
        &self,
        actor: &PrincipalId,
        operation_id: &str,
    ) -> Result<Vec<PlannerTaskRunInfo>> {
        let c = self.connection()?;
        let op = planner_operation_row(&c, operation_id)?;
        authorize(&c, &op.parent_session_id, actor, false)?;
        planner_task_rows(&c, operation_id)
    }

    pub fn planner_join_receipt(
        &self,
        actor: &PrincipalId,
        operation_id: &str,
    ) -> Result<Option<PlannerJoinInfo>> {
        let c = self.connection()?;
        let op = planner_operation_row(&c, operation_id)?;
        authorize(&c, &op.parent_session_id, actor, false)?;
        let row: Option<(String, String, i64)> = db(c
            .query_row(
                "SELECT manifest_json,joined_sha256,created_at FROM planner_join_receipts
                 WHERE planner_operation_id=?1",
                [operation_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional())?;
        row.map(|(manifest, joined_sha256, created_at)| {
            Ok(PlannerJoinInfo {
                planner_operation_id: operation_id.to_owned(),
                manifest: decode(&manifest)?,
                joined_sha256,
                created_at,
            })
        })
        .transpose()
    }
}
