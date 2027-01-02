//! Canonical user-backed Project scope. A live Project is a prerequisite,
//! not an Agent ACL, source grant, or provider decision.
use crate::{
    agent_owner::AgentKey, db, user_for_principal, workspace_writer, Error, PrincipalId, Result,
};
use rusqlite::{params, Connection};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProjectRef {
    pub(crate) domain: String,
    pub(crate) identity: String,
    pub(crate) project: String,
}

impl ProjectRef {
    pub(crate) fn canonical(&self) -> String {
        format!("/d:{}/i:{}/p:{}", self.domain, self.identity, self.project)
    }
}

pub(crate) fn parse_project_ref(value: &str) -> Result<ProjectRef> {
    let Some(body) = value.strip_prefix('/') else {
        return Err(Error::Denied("Project ref must be canonical"));
    };
    let mut parts = body.split('/');
    let domain = parts
        .next()
        .and_then(|value| value.strip_prefix("d:"))
        .ok_or(Error::Denied("invalid canonical Project ref"))?;
    let identity = parts
        .next()
        .and_then(|value| value.strip_prefix("i:"))
        .ok_or(Error::Denied("invalid canonical Project ref"))?;
    let project = parts
        .next()
        .and_then(|value| value.strip_prefix("p:"))
        .ok_or(Error::Denied("invalid canonical Project ref"))?;
    if parts.next().is_some() {
        return Err(Error::Denied("invalid canonical Project ref"));
    }
    for value in [domain, identity, project] {
        crate::validate_agent_handle_component(value)?;
    }
    Ok(ProjectRef {
        domain: domain.to_owned(),
        identity: identity.to_owned(),
        project: project.to_owned(),
    })
}

pub(crate) fn authorize_project(
    connection: &Connection,
    actor: &PrincipalId,
    project: &ProjectRef,
    write: bool,
) -> Result<()> {
    let user = user_for_principal(connection, actor)?
        .ok_or(Error::Denied("Project authority unavailable"))?;
    authorize_project_user(connection, &user, project, write)
}

pub(crate) fn authorize_project_user(
    connection: &Connection,
    user: &str,
    project: &ProjectRef,
    write: bool,
) -> Result<()> {
    if user != project.identity {
        return Err(Error::Denied(
            "Project principal differs from authenticated user",
        ));
    }
    require_active(connection, project)?;
    if write {
        workspace_writer::require_workspace_writer(connection, &project.project)?;
    }
    Ok(())
}

pub(crate) fn authorize_project_create(
    connection: &Connection,
    actor: &PrincipalId,
    project: &ProjectRef,
) -> Result<workspace_writer::WorkspaceWriterInfo> {
    authorize_project(connection, actor, project, false)?;
    workspace_writer::require_workspace_writer(connection, &project.project)
}

/// Use the frozen Project identity, not the current Agent owner or caller.
/// The caller separately authorizes the particular Agent operation.
pub(crate) fn require_active_agent_project(
    connection: &Connection,
    key: AgentKey<'_>,
) -> Result<()> {
    let mut lookup = db(connection.prepare_cached(
        "SELECT domain_handle,identity_handle,project_handle FROM agent_state_current
         WHERE session_id=?1 AND branch_id=?2",
    ))?;
    let project = db(lookup.query_row(params![key.session, key.branch], |row| {
        Ok(ProjectRef {
            domain: row.get(0)?,
            identity: row.get(1)?,
            project: row.get(2)?,
        })
    }))?;
    require_active(connection, &project)
}

fn require_active(connection: &Connection, project: &ProjectRef) -> Result<()> {
    let mut check = db(connection.prepare_cached(
        "SELECT EXISTS(
             SELECT 1
             FROM workspaces w
             JOIN domains d ON d.domain_id=w.domain_id AND d.status='active'
             JOIN users u ON u.user_id=?2 AND u.status='active'
             JOIN domain_memberships m
               ON m.domain_id=w.domain_id AND m.user_id=?2 AND m.status='active'
             JOIN domain_principals p
               ON p.domain_id=w.domain_id AND p.principal_handle=?2
              AND p.kind='user' AND p.user_id=?2 AND p.status='active'
             WHERE w.workspace_id=?1 AND w.domain_id=?3 AND w.archived_at IS NULL
         )",
    ))?;
    let authorized: bool = db(check.query_row(
        params![project.project, project.identity, project.domain],
        |row| row.get(0),
    ))?;
    if !authorized {
        return Err(Error::Denied("Project is unavailable or not permitted"));
    }
    Ok(())
}
