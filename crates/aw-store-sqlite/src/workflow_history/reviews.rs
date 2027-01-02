use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewOperationInfo {
    pub id: String,
    pub root_id: String,
    pub parent_session_id: String,
    pub parent_branch_id: String,
    pub parent_turn_id: u64,
    pub source_kind: ArchivedReviewSourceKind,
    pub source_id: String,
    pub source_sha256: String,
    pub strategy_revision_id: String,
    pub parent_identity: InvocationIdentity,
    pub guardian_identity: InvocationIdentity,
    pub input_sha256: String,
    pub policy_sha256: String,
    pub policy: String,
    pub objective_sha256: String,
    pub state: String,
    pub verdict_sha256: Option<String>,
    pub verdict: Option<ArchivedReviewVerdict>,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub settled_at: Option<i64>,
    pub error: Option<String>,
}

pub type ReviewHarnessAdmission = WorkflowHarnessAdmission;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewApprovalInfo {
    pub review_operation_id: String,
    pub state: String,
    pub requested_by_user_id: String,
    pub decided_by_user_id: Option<String>,
    pub created_at: i64,
    pub decided_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewReleaseInfo {
    pub review_operation_id: String,
    pub source_sha256: String,
    pub basis: String,
    pub released_by_user_id: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewStatusInfo {
    pub operation: ReviewOperationInfo,
    pub approval: Option<ReviewApprovalInfo>,
    pub release: Option<ReviewReleaseInfo>,
}

pub(super) fn review_operation_row(c: &Connection, id: &str) -> Result<ReviewOperationInfo> {
    let mut statement = db(c.prepare_cached("SELECT root_id,parent_session_id,parent_branch_id,parent_turn_id,
                    source_kind,source_id,source_sha256,strategy_revision_id,
                    parent_identity_json,guardian_identity_json,input_sha256,policy_sha256,policy_text,
                    objective_sha256,state,verdict_sha256,verdict_json,
                    created_at,started_at,settled_at,error
             FROM review_operations WHERE id=?1"))?;
    let mut rows = db(statement.query([id]))?;
    let row = db(rows.next())?.ok_or(Error::Denied("review operation unavailable"))?;
    Ok(ReviewOperationInfo {
        id: id.to_owned(),
        root_id: db(row.get(0))?,
        parent_session_id: db(row.get(1))?,
        parent_branch_id: db(row.get(2))?,
        parent_turn_id: db(row.get(3))?,
        source_kind: match db(row.get::<_, String>(4))?.as_str() {
            "team" => ArchivedReviewSourceKind::Team,
            "planner" => ArchivedReviewSourceKind::Planner,
            _ => return Err(Error::Storage("invalid archived review source kind")),
        },
        source_id: db(row.get(5))?,
        source_sha256: db(row.get(6))?,
        strategy_revision_id: db(row.get(7))?,
        parent_identity: decode(&db(row.get::<_, String>(8))?)?,
        guardian_identity: decode(&db(row.get::<_, String>(9))?)?,
        input_sha256: db(row.get(10))?,
        policy_sha256: db(row.get(11))?,
        policy: db(row.get(12))?,
        objective_sha256: db(row.get(13))?,
        state: db(row.get(14))?,
        verdict_sha256: db(row.get(15))?,
        verdict: db(row.get::<_, Option<String>>(16))?
            .as_deref()
            .map(decode)
            .transpose()?,
        created_at: db(row.get(17))?,
        started_at: db(row.get(18))?,
        settled_at: db(row.get(19))?,
        error: db(row.get(20))?,
    })
}

fn review_approval_row(c: &Connection, id: &str) -> Result<Option<ReviewApprovalInfo>> {
    let row: Option<(String, String, Option<String>, i64, Option<i64>)> = db(c
        .query_row(
            "SELECT state,requested_by_user_id,decided_by_user_id,created_at,decided_at
             FROM review_human_approvals WHERE review_operation_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional())?;
    Ok(row.map(
        |(state, requested_by_user_id, decided_by_user_id, created_at, decided_at)| {
            ReviewApprovalInfo {
                review_operation_id: id.to_owned(),
                state,
                requested_by_user_id,
                decided_by_user_id,
                created_at,
                decided_at,
            }
        },
    ))
}

fn review_release_row(c: &Connection, id: &str) -> Result<Option<ReviewReleaseInfo>> {
    let row: Option<(String, String, String, i64)> = db(c
        .query_row(
            "SELECT source_sha256,basis,released_by_user_id,created_at
             FROM review_release_receipts WHERE review_operation_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional())?;
    Ok(row.map(
        |(source_sha256, basis, released_by_user_id, created_at)| ReviewReleaseInfo {
            review_operation_id: id.to_owned(),
            source_sha256,
            basis,
            released_by_user_id,
            created_at,
        },
    ))
}

impl SessionStore {
    pub fn review_operation(
        &self,
        actor: &PrincipalId,
        review_id: &str,
    ) -> Result<ReviewOperationInfo> {
        let c = self.connection()?;
        let op = review_operation_row(&c, review_id)?;
        if !principal_is_session_owner(&c, &op.parent_session_id, actor)? {
            return Err(Error::Denied("review operation belongs to another owner"));
        }
        Ok(op)
    }

    /// Inspect private execution evidence through its original owners. Missing
    /// evidence remains uncaptured; it is never inferred from parent provenance.
    pub fn review_harness_admission(
        &self,
        actor: &PrincipalId,
        review_id: &str,
    ) -> Result<Option<ReviewHarnessAdmission>> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let admission =
            admission::harness_admission(&tx, actor, admission::Workflow::Review, review_id)?;
        db(tx.commit())?;
        Ok(admission)
    }

    pub fn reviews(&self, actor: &PrincipalId) -> Result<Vec<ReviewStatusInfo>> {
        let c = self.connection()?;
        let Some(user) = user_for_principal(&c, actor)? else {
            return Ok(Vec::new());
        };
        let mut q = db(c.prepare(
            "SELECT r.id FROM review_operations r JOIN sessions s ON s.id=r.parent_session_id
             WHERE r.actor_user_id=?1 AND s.owner_user_id=?1 ORDER BY r.created_at DESC,r.id DESC LIMIT 1024",
        ))?;
        let rows = db(q.query_map([user], |r| r.get::<_, String>(0)))?;
        let ids = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
        ids.into_iter()
            .map(|id| {
                let operation = review_operation_row(&c, &id)?;
                Ok(ReviewStatusInfo {
                    approval: review_approval_row(&c, &id)?,
                    release: review_release_row(&c, &id)?,
                    operation,
                })
            })
            .collect()
    }

    pub fn review_status(&self, actor: &PrincipalId, review_id: &str) -> Result<ReviewStatusInfo> {
        let c = self.connection()?;
        let operation = review_operation_row(&c, review_id)?;
        if !principal_is_session_owner(&c, &operation.parent_session_id, actor)? {
            return Err(Error::Denied("review operation belongs to another owner"));
        }
        Ok(ReviewStatusInfo {
            approval: review_approval_row(&c, review_id)?,
            release: review_release_row(&c, review_id)?,
            operation,
        })
    }
}
