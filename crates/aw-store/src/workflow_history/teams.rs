use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamRevisionInfo {
    pub team_id: String,
    pub revision_id: String,
    pub revision_no: u64,
    pub name: String,
    pub owner_user_id: String,
    pub definition_sha256: String,
    pub definition: ArchivedTeamDefinition,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamRunInfo {
    pub id: String,
    pub revision_id: String,
    pub actor_user_id: String,
    pub parent_session_id: String,
    pub parent_branch_id: String,
    pub parent_turn_id: u64,
    pub state: String,
    pub task_sha256: String,
    pub publisher_kind: String,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub settled_at: Option<i64>,
    pub failure_code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamRunMemberInfo {
    pub team_run_id: String,
    pub member_id: String,
    pub ordinal: usize,
    pub role: String,
    pub state: String,
    pub subagent_id: Option<String>,
    pub child_session_id: Option<String>,
    pub answer_sha256: Option<String>,
    pub answer_truncated: bool,
    pub started_at: Option<i64>,
    pub settled_at: Option<i64>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamJoinInfo {
    pub team_run_id: String,
    pub policy: String,
    pub manifest: serde_json::Value,
    pub joined_sha256: String,
    pub created_at: i64,
}

fn team_revision_row(
    c: &rusqlite::Connection,
    team_id: &str,
    revision: Option<&str>,
) -> Result<TeamRevisionInfo> {
    let number = revision.and_then(|value| value.parse::<u64>().ok());
    let mut statement = db(c.prepare_cached(
        "SELECT r.revision_id,r.revision_no,t.name,t.owner_user_id,r.definition_sha256,r.definition_json,r.created_at
         FROM team_template_revisions r JOIN team_templates t ON t.id=r.team_id
         WHERE r.team_id=?1 AND (?2 IS NULL OR r.revision_no=?3 OR (?3 IS NULL AND r.revision_id=?2))
         ORDER BY r.revision_no DESC LIMIT 1",
    ))?;
    let mut rows = db(statement.query(params![team_id, revision, number]))?;
    let row = db(rows.next())?.ok_or(Error::Denied("team revision unavailable"))?;
    Ok(TeamRevisionInfo {
        team_id: team_id.to_owned(),
        revision_id: db(row.get(0))?,
        revision_no: db(row.get(1))?,
        name: db(row.get(2))?,
        owner_user_id: db(row.get(3))?,
        definition_sha256: db(row.get(4))?,
        definition: records::team_definition(&db(row.get::<_, String>(5))?)?,
        created_at: db(row.get(6))?,
    })
}

fn team_owned_row(
    c: &rusqlite::Connection,
    owner_user_id: &str,
    selector: &str,
    revision: Option<&str>,
) -> Result<TeamRevisionInfo> {
    let team_id: Option<String> = db(c
        .query_row(
            "SELECT id FROM team_templates
             WHERE owner_user_id=?1 AND status='active' AND (id=?2 OR name=?2)",
            params![owner_user_id, selector],
            |r| r.get(0),
        )
        .optional())?;
    let team_id = team_id.ok_or(Error::Denied("team template unavailable"))?;
    let info = team_revision_row(c, &team_id, revision)?;
    if info.owner_user_id != owner_user_id {
        return Err(Error::Denied("team template belongs to another owner"));
    }
    Ok(info)
}

fn team_run_row(c: &rusqlite::Connection, id: &str) -> Result<TeamRunInfo> {
    let mut statement = db(c.prepare_cached(
        "SELECT revision_id,actor_user_id,parent_session_id,parent_branch_id,parent_turn_id,
                    state,task_sha256,publisher_kind,created_at,started_at,settled_at,failure_code
             FROM team_runs WHERE id=?1",
    ))?;
    let mut rows = db(statement.query([id]))?;
    let row = db(rows.next())?.ok_or(Error::Denied("team run unavailable"))?;
    Ok(TeamRunInfo {
        id: id.to_owned(),
        revision_id: db(row.get(0))?,
        actor_user_id: db(row.get(1))?,
        parent_session_id: db(row.get(2))?,
        parent_branch_id: db(row.get(3))?,
        parent_turn_id: db(row.get(4))?,
        state: db(row.get(5))?,
        task_sha256: db(row.get(6))?,
        publisher_kind: db(row.get(7))?,
        created_at: db(row.get(8))?,
        started_at: db(row.get(9))?,
        settled_at: db(row.get(10))?,
        failure_code: db(row.get(11))?,
    })
}

fn team_member_row(
    c: &rusqlite::Connection,
    run_id: &str,
    member_id: &str,
) -> Result<TeamRunMemberInfo> {
    let mut statement = db(c.prepare_cached(
        "SELECT ordinal,role,state,subagent_id,child_session_id,answer_sha256,
                    answer_truncated,started_at,settled_at,error
             FROM team_run_members WHERE team_run_id=?1 AND member_id=?2",
    ))?;
    let mut rows = db(statement.query(params![run_id, member_id]))?;
    let row = db(rows.next())?.ok_or(Error::Denied("team member unavailable"))?;
    Ok(TeamRunMemberInfo {
        team_run_id: run_id.to_owned(),
        member_id: member_id.to_owned(),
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
    })
}

impl SessionStore {
    pub fn team_revision(
        &self,
        actor: &PrincipalId,
        selector: &str,
        revision: Option<&str>,
    ) -> Result<TeamRevisionInfo> {
        let c = self.connection()?;
        let user =
            user_for_principal(&c, actor)?.ok_or(Error::Denied("team template unavailable"))?;
        team_owned_row(&c, &user, selector, revision)
    }

    pub fn teams(&self, actor: &PrincipalId) -> Result<Vec<TeamRevisionInfo>> {
        let c = self.connection()?;
        let Some(user) = user_for_principal(&c, actor)? else {
            return Ok(Vec::new());
        };
        let mut q = db(c.prepare(
            "SELECT id FROM team_templates
             WHERE owner_user_id=?1 AND status='active'
             ORDER BY name,id LIMIT 512",
        ))?;
        let rows = db(q.query_map([user], |r| r.get::<_, String>(0)))?;
        let ids = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
        ids.into_iter()
            .map(|id| team_revision_row(&c, &id, None))
            .collect()
    }

    pub fn team_run(&self, actor: &PrincipalId, run_id: &str) -> Result<TeamRunInfo> {
        let c = self.connection()?;
        let run = team_run_row(&c, run_id)?;
        authorize(&c, &run.parent_session_id, actor, false)?;
        Ok(run)
    }

    pub fn team_run_members(
        &self,
        actor: &PrincipalId,
        run_id: &str,
    ) -> Result<Vec<TeamRunMemberInfo>> {
        let c = self.connection()?;
        let run = team_run_row(&c, run_id)?;
        authorize(&c, &run.parent_session_id, actor, false)?;
        let mut q = db(c.prepare(
            "SELECT member_id FROM team_run_members WHERE team_run_id=?1 ORDER BY ordinal",
        ))?;
        let rows = db(q.query_map([run_id], |r| r.get::<_, String>(0)))?;
        let ids = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
        ids.into_iter()
            .map(|member| team_member_row(&c, run_id, &member))
            .collect()
    }

    pub fn team_join_receipt(
        &self,
        actor: &PrincipalId,
        run_id: &str,
    ) -> Result<Option<TeamJoinInfo>> {
        let c = self.connection()?;
        let run = team_run_row(&c, run_id)?;
        authorize(&c, &run.parent_session_id, actor, false)?;
        let row: Option<(String, String, String, i64)> = db(c
            .query_row(
                "SELECT policy,manifest_json,joined_sha256,created_at
                 FROM team_join_receipts WHERE team_run_id=?1",
                [run_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional())?;
        row.map(|(policy, manifest, joined_sha256, created_at)| {
            Ok(TeamJoinInfo {
                team_run_id: run_id.to_owned(),
                policy,
                manifest: decode(&manifest)?,
                joined_sha256,
                created_at,
            })
        })
        .transpose()
    }
}
