//! The embedded JSON formats in historical rows have closed fields and tags.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchivedTeamDefinition {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub members: Vec<ArchivedTeamMember>,
    #[serde(default)]
    pub join: ArchivedTeamJoinPolicy,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchivedTeamMember {
    pub id: String,
    pub role: String,
    pub instruction: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ArchivedTeamJoinPolicy {
    #[default]
    AllRequired,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchivedPlannerTask {
    pub id: String,
    pub role: String,
    pub task: String,
    #[serde(default)]
    pub depends_on: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchivedPlannerProposal {
    pub tasks: Vec<ArchivedPlannerTask>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlannerEvidence {
    task: String,
    allowed_roles: Vec<String>,
    max_tasks: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchivedReviewSourceKind {
    Team,
    Planner,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchivedReviewDecision {
    Pass,
    Deny,
    NeedsHuman,
    RequireEvidence,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchivedReviewVerdict {
    pub decision: ArchivedReviewDecision,
    pub reason_code: String,
    pub summary: String,
}

fn valid_label(label: &str, punctuation: &[u8]) -> bool {
    !label.is_empty()
        && label.len() <= 64
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || punctuation.contains(&byte))
}

// These bounds were part of the original readers, including when inspecting a
// completed operation. Preserve their rejection of malformed database records.
pub(super) fn team_definition(body: &str) -> Result<ArchivedTeamDefinition> {
    let team: ArchivedTeamDefinition = decode(body)?;
    if team.name.trim().is_empty()
        || team.name.len() > 128
        || team.description.len() > 4096
        || !(2..=4).contains(&team.members.len())
    {
        return Err(Error::Storage("invalid archived team definition"));
    }
    let mut ids = BTreeSet::new();
    for member in &team.members {
        if !valid_label(&member.id, b"_-")
            || !ids.insert(&member.id)
            || !valid_label(&member.role, b"._-")
            || member.instruction.trim().is_empty()
            || member.instruction.len() > 4096
            || member.instruction.contains('\0')
        {
            return Err(Error::Storage("invalid archived team member"));
        }
    }
    Ok(team)
}

pub(super) fn check_planner_evidence(body: &str) -> Result<()> {
    let evidence: PlannerEvidence = decode(body)?;
    let mut roles = BTreeSet::new();
    if evidence.task.trim().is_empty()
        || evidence.task.len() > 128 * 1024
        || evidence.task.contains('\0')
        || !(1..=6).contains(&evidence.allowed_roles.len())
        || !(1..=6).contains(&evidence.max_tasks)
        || !evidence
            .allowed_roles
            .iter()
            .all(|role| valid_label(role, b"._-") && roles.insert(role))
    {
        return Err(Error::Storage("invalid archived planner evidence"));
    }
    Ok(())
}
