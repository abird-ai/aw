use super::*;
use aw_pipeline::{
    apply_deterministic, definition_sha256, text_sha256, PipelineDefinition, PipelineStep,
};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MAX_PIPELINE_RUNS: i64 = 100_000;
const MAX_PIPELINE_REVISIONS: i64 = 4096;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineRevisionInfo {
    pub pipeline_id: String,
    pub revision_id: String,
    pub revision_no: u64,
    pub name: String,
    pub owner_user_id: String,
    pub definition_sha256: String,
    pub definition: PipelineDefinition,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineBindingScope {
    User,
    Session,
}

impl PipelineBindingScope {
    fn as_str(&self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Session => "session",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineBindingMode {
    Gate,
    Transform,
    Observer,
    Task,
}
impl PipelineBindingMode {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Gate => "gate",
            Self::Transform => "transform",
            Self::Observer => "observer",
            Self::Task => "task",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineBindingInfo {
    pub id: String,
    pub pipeline_id: String,
    pub revision_id: String,
    pub scope: PipelineBindingScope,
    pub scope_user_id: Option<String>,
    pub scope_session_id: Option<String>,
    pub mode: PipelineBindingMode,
    pub revision: u64,
    pub status: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineRunInfo {
    pub id: String,
    pub pipeline_id: String,
    pub revision_id: String,
    pub binding_id: Option<String>,
    pub actor_user_id: String,
    pub session_id: Option<String>,
    pub branch_id: Option<String>,
    pub request_id: String,
    pub state: String,
    pub run_revision: u64,
    pub next_step_index: usize,
    pub input: String,
    pub current: String,
    pub output: Option<String>,
    pub deadline_at: i64,
    pub failure_code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineStepAttemptInfo {
    pub id: String,
    pub run_id: String,
    pub step_index: usize,
    pub step_id: String,
    pub kind: String,
    pub state: String,
    pub input_sha256: String,
    pub output_sha256: Option<String>,
    pub receipt: Option<serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineApprovalInfo {
    pub id: String,
    pub run_id: String,
    pub step_attempt_id: String,
    pub message: String,
    pub state: String,
    pub requested_by_user_id: String,
    pub decided_by_user_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PipelineDirective {
    Agent {
        run: PipelineRunInfo,
        attempt: PipelineStepAttemptInfo,
        role: String,
        input: String,
    },
    Approval {
        run: PipelineRunInfo,
        approval: PipelineApprovalInfo,
    },
    UnknownExternal {
        run: PipelineRunInfo,
        attempt: PipelineStepAttemptInfo,
    },
    Completed {
        run: PipelineRunInfo,
    },
    Failed {
        run: PipelineRunInfo,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineAgentReceipt {
    pub turn_id: u64,
    pub outcome: String,
    pub model: String,
    pub profile: String,
    pub session_id: Option<String>,
    pub branch_id: Option<String>,
    pub model_calls: u64,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub calls_without_complete_usage: u64,
}

fn pipeline_error<T>(value: aw_pipeline::Result<T>) -> Result<T> {
    value.map_err(|error| match error {
        aw_pipeline::PipelineError::Definition(_) => Error::Config(error.to_string()),
        aw_pipeline::PipelineError::TextLimit => {
            Error::Limit("pipeline text exceeds configured bound")
        }
        aw_pipeline::PipelineError::CheckFailed => {
            Error::Denied("pipeline deterministic check failed")
        }
    })
}

fn stable_actor_user(c: &Connection, actor: &PrincipalId) -> Result<String> {
    ensure_user_for_principal(c, actor)
}

fn definition_row(
    c: &Connection,
    selector: &str,
    revision: Option<&str>,
) -> Result<PipelineRevisionInfo> {
    let row: Option<(String, String, i64, String, String, String, String, i64)> = if let Some(
        revision,
    ) = revision
    {
        db(c.query_row(
            "SELECT p.id,r.revision_id,r.revision_no,p.name,p.owner_user_id,r.definition_sha256,r.definition_json,r.created_at FROM pipelines p JOIN pipeline_revisions r ON r.pipeline_id=p.id WHERE (p.id=?1 OR p.name=?1) AND (r.revision_id=?2 OR CAST(r.revision_no AS TEXT)=?2) AND p.status='active'",
            params![selector,revision],
            |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?)),
        ).optional())?
    } else {
        db(c.query_row(
            "SELECT p.id,r.revision_id,r.revision_no,p.name,p.owner_user_id,r.definition_sha256,r.definition_json,r.created_at FROM pipelines p JOIN pipeline_revisions r ON r.pipeline_id=p.id WHERE (p.id=?1 OR p.name=?1) AND p.status='active' ORDER BY r.revision_no DESC LIMIT 1",
            [selector],
            |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?)),
        ).optional())?
    };
    let Some((
        pipeline_id,
        revision_id,
        revision_no,
        name,
        owner_user_id,
        digest,
        body,
        created_at,
    )) = row
    else {
        return Err(Error::Denied("pipeline unavailable or not permitted"));
    };
    let definition: PipelineDefinition = decode(&body)?;
    pipeline_error(aw_pipeline::validate_definition(&definition))?;
    Ok(PipelineRevisionInfo {
        pipeline_id,
        revision_id,
        revision_no: revision_no as u64,
        name,
        owner_user_id,
        definition_sha256: digest,
        definition,
        created_at,
    })
}

fn definition_row_owned(
    c: &Connection,
    owner_user_id: &str,
    selector: &str,
    revision: Option<&str>,
) -> Result<PipelineRevisionInfo> {
    let pipeline_id: Option<String> = db(c
        .query_row(
            "SELECT id FROM pipelines WHERE owner_user_id=?1 AND (id=?2 OR name=?2) AND status='active'",
            params![owner_user_id, selector],
            |r| r.get(0),
        )
        .optional())?;
    let pipeline_id = pipeline_id.ok_or(Error::Denied("pipeline unavailable or not permitted"))?;
    definition_row(c, &pipeline_id, revision)
}

fn run_row(c: &Connection, run_id: &str) -> Result<PipelineRunInfo> {
    let row:Option<(String,String,Option<String>,String,Option<String>,Option<String>,String,String,i64,i64,Vec<u8>,Vec<u8>,Option<Vec<u8>>,i64,Option<String>)>=db(c.query_row(
        "SELECT pipeline_id,revision_id,binding_id,actor_user_id,session_id,branch_id,request_id,state,run_revision,next_step_index,input_utf8,current_utf8,output_utf8,deadline_at,failure_code FROM pipeline_runs WHERE id=?1",
        [run_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?,r.get(9)?,r.get(10)?,r.get(11)?,r.get(12)?,r.get(13)?,r.get(14)?))).optional())?;
    let Some((
        pipeline_id,
        revision_id,
        binding_id,
        actor_user_id,
        session_id,
        branch_id,
        request_id,
        state,
        run_revision,
        next_step_index,
        input,
        current,
        output,
        deadline_at,
        failure_code,
    )) = row
    else {
        return Err(Error::Denied("pipeline run unavailable"));
    };
    Ok(PipelineRunInfo {
        id: run_id.to_owned(),
        pipeline_id,
        revision_id,
        binding_id,
        actor_user_id,
        session_id,
        branch_id,
        request_id,
        state,
        run_revision: run_revision as u64,
        next_step_index: next_step_index as usize,
        input: String::from_utf8(input)
            .map_err(|_| Error::Storage("pipeline input is not UTF-8"))?,
        current: String::from_utf8(current)
            .map_err(|_| Error::Storage("pipeline current value is not UTF-8"))?,
        output: output
            .map(String::from_utf8)
            .transpose()
            .map_err(|_| Error::Storage("pipeline output is not UTF-8"))?,
        deadline_at,
        failure_code,
    })
}

fn attempt_row(c: &Connection, attempt_id: &str) -> Result<PipelineStepAttemptInfo> {
    let row:Option<(String,i64,String,String,String,String,Option<String>,Option<String>)>=db(c.query_row("SELECT run_id,step_index,step_id,kind,state,input_sha256,output_sha256,receipt_json FROM pipeline_step_attempts WHERE id=?1",[attempt_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?))).optional())?;
    let Some((run_id, step_index, step_id, kind, state, input_sha256, output_sha256, receipt_json)) =
        row
    else {
        return Err(Error::Denied("pipeline step attempt unavailable"));
    };
    Ok(PipelineStepAttemptInfo {
        id: attempt_id.to_owned(),
        run_id,
        step_index: step_index as usize,
        step_id,
        kind,
        state,
        input_sha256,
        output_sha256,
        receipt: receipt_json
            .map(|v| {
                serde_json::from_str(&v)
                    .map_err(|_| Error::Storage("invalid pipeline step receipt"))
            })
            .transpose()?,
    })
}

fn approval_row(c: &Connection, id: &str) -> Result<PipelineApprovalInfo> {
    let row:Option<(String,String,String,String,String,Option<String>)>=db(c.query_row("SELECT run_id,step_attempt_id,message,state,requested_by_user_id,decided_by_user_id FROM pipeline_approvals WHERE id=?1",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional())?;
    let Some((run_id, step_attempt_id, message, state, requested_by_user_id, decided_by_user_id)) =
        row
    else {
        return Err(Error::Denied("pipeline approval unavailable"));
    };
    Ok(PipelineApprovalInfo {
        id: id.to_owned(),
        run_id,
        step_attempt_id,
        message,
        state,
        requested_by_user_id,
        decided_by_user_id,
    })
}

fn authorize_run(
    c: &Connection,
    actor: &PrincipalId,
    run_id: &str,
) -> Result<(String, PipelineRunInfo)> {
    let user = stable_actor_user(c, actor)?;
    let run = run_row(c, run_id)?;
    if run.actor_user_id != user {
        return Err(Error::Denied("pipeline run unavailable"));
    }
    Ok((user, run))
}

struct PipelineHarnessTarget {
    session: String,
    branch: String,
    constraint: crate::harness_binding::HarnessConstraint,
}

fn harness_version_in(c: &Connection, run: &str) -> Result<u64> {
    db(c.query_row(
        "SELECT harness_constraint_version FROM pipeline_runs WHERE id=?1",
        [run],
        |row| row.get(0),
    ))
}

fn harness_target_in(c: &Connection, run: &str) -> Result<Option<PipelineHarnessTarget>> {
    use crate::harness_binding::HarnessConstraint;
    let row: Option<(String, String, Option<String>, Option<String>, u64)> = db(c
        .query_row(
            "SELECT p.session_id,p.branch_id,p.revision,c.digest,p.binding_revision
         FROM pipeline_harness_constraints p
         LEFT JOIN harness_candidates c ON c.revision=p.revision WHERE p.pipeline_run_id=?1",
            [run],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .optional())?;
    row.map(|(session, branch, revision, digest, binding_revision)| {
        let constraint = match (revision, digest, binding_revision) {
            (None, None, 0) => HarnessConstraint::Unbound,
            (Some(revision), Some(digest), binding_revision) => {
                let pin = aw_agent_core::HarnessExecutionPin {
                    revision,
                    digest,
                    binding_revision,
                };
                pin.validate()?;
                HarnessConstraint::Exact(pin)
            }
            _ => return Err(Error::Storage("invalid pipeline harness constraint")),
        };
        Ok(PipelineHarnessTarget {
            session,
            branch,
            constraint,
        })
    })
    .transpose()
}

fn capture_harness_target_in(
    c: &Connection,
    actor: &PrincipalId,
    run: &str,
    session: &str,
    branch: &str,
) -> Result<()> {
    use crate::harness_binding::HarnessConstraint;
    let constraint = crate::harness_binding::current_constraint_in(c, actor, session, branch)?;
    let (revision, binding_revision) = match &constraint {
        HarnessConstraint::Unbound => (None, 0),
        HarnessConstraint::Exact(pin) => (Some(pin.revision.as_str()), pin.binding_revision),
        HarnessConstraint::Legacy => {
            return Err(Error::Storage(
                "new pipeline cannot capture legacy provenance",
            ))
        }
    };
    db(c.execute(
        "INSERT INTO pipeline_harness_constraints(
            pipeline_run_id,session_id,branch_id,revision,binding_revision
         ) VALUES(?1,?2,?3,?4,?5)",
        params![run, session, branch, revision, binding_revision],
    ))?;
    Ok(())
}

fn constraint_for_target_in(
    c: &Connection,
    actor: &PrincipalId,
    run: &PipelineRunInfo,
    session: &str,
    branch: &str,
) -> Result<crate::harness_binding::HarnessConstraint> {
    use crate::harness_binding::HarnessConstraint;
    authorize(c, session, actor, false)?;
    let _ = branch_in(c, session, branch)?;
    if run
        .session_id
        .as_deref()
        .is_some_and(|original| original != session)
        || run
            .branch_id
            .as_deref()
            .is_some_and(|original| original != branch)
    {
        return Err(Error::Conflict(
            "pipeline Agent differs from its admitted target",
        ));
    }
    let target = harness_target_in(c, &run.id)?;
    let constraint = match (harness_version_in(c, &run.id)?, target) {
        (0, None) => HarnessConstraint::Legacy,
        (1, Some(target)) if target.session == session && target.branch == branch => {
            target.constraint
        }
        (1, Some(_)) => {
            return Err(Error::Conflict(
                "pipeline Agent differs from its original harness target",
            ))
        }
        (1, None) => return Err(Error::Storage("pipeline has no original harness target")),
        _ => {
            return Err(Error::Storage(
                "pipeline harness provenance is inconsistent",
            ))
        }
    };
    let prepared = match &constraint {
        HarnessConstraint::Exact(pin) => Some(pin),
        HarnessConstraint::Legacy | HarnessConstraint::Unbound => None,
    };
    // This authorizes retained metadata; the journal separately checks the real
    // native preparation before hooks and original admission.
    crate::harness_binding::validate_constraint_in(
        c,
        actor,
        session,
        branch,
        &constraint,
        prepared,
    )?;
    Ok(constraint)
}

pub(crate) fn pipeline_harness_constraint_in(
    c: &Connection,
    actor: &PrincipalId,
    pipeline_run: &str,
    attempt: &str,
    session: &str,
    branch: &str,
    prompt: Option<&str>,
) -> Result<crate::harness_binding::HarnessConstraint> {
    let (_, run) = authorize_run(c, actor, pipeline_run)?;
    let step = attempt_row(c, attempt)?;
    if run.state != "running_external"
        || step.run_id != pipeline_run
        || step.step_index != run.next_step_index
        || step.kind != "agent"
        || step.state != "started"
    {
        return Err(Error::Conflict(
            "pipeline Agent attempt is not awaiting original admission",
        ));
    }
    let (target_session,target_branch,native_run,prompt_digest): (Option<String>,Option<String>,Option<String>,Option<String>) = db(c.query_row(
        "SELECT agent_session_id,agent_branch_id,native_run_id,agent_prompt_sha256 FROM pipeline_step_attempts WHERE id=?1",
        [attempt], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)),
    ))?;
    if target_session.as_deref() != Some(session)
        || target_branch.as_deref() != Some(branch)
        || native_run.is_some()
    {
        return Err(Error::Conflict(
            "pipeline Agent target is absent, changed, or already consumed",
        ));
    }
    if prompt_digest.is_none()
        || prompt.is_some_and(|prompt| Some(text_sha256(prompt)) != prompt_digest)
    {
        return Err(Error::Conflict(
            "pipeline prompt differs from its original step input",
        ));
    }
    constraint_for_target_in(c, actor, &run, session, branch)
}

pub(crate) fn record_pipeline_run_in(
    c: &Connection,
    actor: &PrincipalId,
    pipeline_run: &str,
    attempt: &str,
    session: &str,
    branch: &str,
    prompt: &str,
    native_run: &str,
) -> Result<()> {
    let constraint = pipeline_harness_constraint_in(
        c,
        actor,
        pipeline_run,
        attempt,
        session,
        branch,
        Some(prompt),
    )?;
    let matches: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM runs r JOIN nodes n ON n.id=r.prompt_node
         WHERE r.id=?1 AND r.session_id=?2 AND r.branch_id=?3 AND r.status='running'
           AND json_extract(r.identity_json,'$.actor')=?4
           AND json_extract(n.payload,'$.prompt')=?5)",
        params![native_run, session, branch, actor.as_str(), prompt],
        |row| row.get(0),
    ))?;
    if !matches || crate::harness_binding::constraint_from_run_in(c, native_run)? != constraint {
        return Err(Error::Conflict(
            "pipeline original run differs from its admitted intent",
        ));
    }
    let changed = db(c.execute(
        "UPDATE pipeline_step_attempts SET native_run_id=?1
         WHERE id=?2 AND run_id=?3 AND state='started' AND kind='agent'
           AND native_run_id IS NULL AND agent_session_id=?4 AND agent_branch_id=?5",
        params![native_run, attempt, pipeline_run, session, branch],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict(
            "pipeline Agent attempt was already consumed",
        ));
    }
    Ok(())
}

fn verify_agent_settlement_in(
    c: &Connection,
    run: &PipelineRunInfo,
    attempt: &PipelineStepAttemptInfo,
    output: &str,
    receipt: &PipelineAgentReceipt,
) -> Result<()> {
    let native_run: Option<String> = db(c.query_row(
        "SELECT native_run_id FROM pipeline_step_attempts WHERE id=?1",
        [&attempt.id],
        |row| row.get(0),
    ))?;
    let Some(native_run) = native_run else {
        return if harness_version_in(c, &run.id)? == 0 {
            Ok(())
        } else {
            Err(Error::Conflict(
                "pipeline has no original admitted Agent run",
            ))
        };
    };
    let row: Option<(String, String, u64, String, String, String, String)> = db(c
        .query_row(
            "SELECT r.session_id,r.branch_id,r.turn_id,r.status,
                json_extract(n.payload,'$.model'),json_extract(n.payload,'$.profile'),
                json_extract(n.payload,'$.answer')
         FROM runs r JOIN nodes n ON n.id=r.final_node
         WHERE r.id=?1 AND r.status<>'running'",
            [native_run],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            },
        )
        .optional())?;
    let Some((session, branch, turn, status, model, profile, answer)) = row else {
        return Err(Error::Conflict(
            "pipeline Agent run has no settled original result",
        ));
    };
    let (prompt, expected_prompt): (String, String) = db(c.query_row(
        "SELECT json_extract(n.payload,'$.prompt'),a.agent_prompt_sha256
         FROM pipeline_step_attempts a JOIN runs r ON r.id=a.native_run_id
         JOIN nodes n ON n.id=r.prompt_node WHERE a.id=?1",
        [&attempt.id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ))?;
    if text_sha256(&prompt) != expected_prompt
        || receipt.session_id.as_deref() != Some(session.as_str())
        || receipt.branch_id.as_deref() != Some(branch.as_str())
        || receipt.turn_id != turn
        || receipt.outcome != status
        || receipt.model != model
        || receipt.profile != profile
        || output != answer
    {
        return Err(Error::Conflict(
            "pipeline settlement differs from its original Agent result",
        ));
    }
    Ok(())
}

fn request_fingerprint(
    revision_id: &str,
    binding_id: Option<&str>,
    session: Option<&str>,
    branch: Option<&str>,
    input: &str,
) -> String {
    let mut h = Sha256::new();
    h.update(b"aw-pipeline-run-v1\0");
    h.update(revision_id.as_bytes());
    h.update(b"\0");
    h.update(binding_id.unwrap_or("").as_bytes());
    h.update(b"\0");
    h.update(session.unwrap_or("").as_bytes());
    h.update(b"\0");
    h.update(branch.unwrap_or("").as_bytes());
    h.update(b"\0");
    h.update(input.as_bytes());
    format!("{:x}", h.finalize())
}

fn binding_mode(value: &str) -> Result<PipelineBindingMode> {
    match value {
        "gate" => Ok(PipelineBindingMode::Gate),
        "transform" => Ok(PipelineBindingMode::Transform),
        "observer" => Ok(PipelineBindingMode::Observer),
        "task" => Ok(PipelineBindingMode::Task),
        _ => Err(Error::Storage("invalid pipeline binding mode")),
    }
}
fn binding_scope(value: &str) -> Result<PipelineBindingScope> {
    match value {
        "user" => Ok(PipelineBindingScope::User),
        "session" => Ok(PipelineBindingScope::Session),
        _ => Err(Error::Storage("invalid pipeline binding scope")),
    }
}

impl SessionStore {
    pub fn pipeline_define(
        &self,
        actor: &PrincipalId,
        definition: PipelineDefinition,
    ) -> Result<PipelineRevisionInfo> {
        pipeline_error(aw_pipeline::validate_definition(&definition))?;
        let digest = pipeline_error(definition_sha256(&definition))?;
        let body = json(&definition)?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = stable_actor_user(&tx, actor)?;
        let existing: Option<String> = db(tx
            .query_row(
                "SELECT id FROM pipelines WHERE owner_user_id=?1 AND name=?2 AND status='active'",
                params![user, definition.name],
                |r| r.get(0),
            )
            .optional())?;
        let pipeline_id = match existing {
            Some(id) => id,
            None => {
                let id = id("pipe")?;
                db(tx.execute("INSERT INTO pipelines(id,owner_user_id,name,status,created_at) VALUES(?1,?2,?3,'active',?4)",params![id,user,definition.name,now()]))?;
                id
            }
        };
        if let Some(revision_id)=db(tx.query_row("SELECT revision_id FROM pipeline_revisions WHERE pipeline_id=?1 AND definition_sha256=?2",params![pipeline_id,digest],|r|r.get::<_,String>(0)).optional())?{let out=definition_row(&tx,&pipeline_id,Some(&revision_id))?;db(tx.commit())?;return Ok(out);}
        let count: i64 = db(tx.query_row(
            "SELECT count(*) FROM pipeline_revisions WHERE pipeline_id=?1",
            [&pipeline_id],
            |r| r.get(0),
        ))?;
        if count >= MAX_PIPELINE_REVISIONS {
            return Err(Error::Limit("pipeline revision limit reached"));
        }
        let revision_no: i64 = db(tx.query_row(
            "SELECT coalesce(max(revision_no),0)+1 FROM pipeline_revisions WHERE pipeline_id=?1",
            [&pipeline_id],
            |r| r.get(0),
        ))?;
        let revision_id = id("prev")?;
        let at = now();
        db(tx.execute("INSERT INTO pipeline_revisions(revision_id,pipeline_id,revision_no,definition_sha256,definition_json,created_by_user_id,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![revision_id,pipeline_id,revision_no,digest,body,user,at]))?;
        let out = definition_row(&tx, &pipeline_id, Some(&revision_id))?;
        db(tx.commit())?;
        Ok(out)
    }

    pub fn pipeline_revision(
        &self,
        actor: &PrincipalId,
        selector: &str,
        revision: Option<&str>,
    ) -> Result<PipelineRevisionInfo> {
        let c = self.connection()?;
        let user = stable_actor_user(&c, actor)?;
        let info = definition_row_owned(&c, &user, selector, revision)?;
        Ok(info)
    }

    pub fn pipelines(&self, actor: &PrincipalId) -> Result<Vec<PipelineRevisionInfo>> {
        let c = self.connection()?;
        let user = stable_actor_user(&c, actor)?;
        let mut q=db(c.prepare("SELECT p.id FROM pipelines p WHERE p.owner_user_id=?1 AND p.status='active' ORDER BY p.name,p.id LIMIT 512"))?;
        let rows = db(q.query_map([user], |r| r.get::<_, String>(0)))?;
        let ids = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
        ids.into_iter()
            .map(|id| definition_row(&c, &id, None))
            .collect()
    }

    pub fn pipeline_bind(
        &self,
        actor: &PrincipalId,
        selector: &str,
        revision: Option<&str>,
        scope: PipelineBindingScope,
        scope_id: &str,
        mode: PipelineBindingMode,
    ) -> Result<PipelineBindingInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = stable_actor_user(&tx, actor)?;
        let def = definition_row_owned(&tx, &user, selector, revision)?;
        let (scope_user, scope_session) = match scope {
            PipelineBindingScope::User => {
                let target = if scope_id == "self" {
                    user.clone()
                } else {
                    scope_id.to_owned()
                };
                if target != user {
                    return Err(Error::Denied("Phase 39 user bindings are owner-self only"));
                }
                (Some(target), None)
            }
            PipelineBindingScope::Session => {
                let session = session_in(&tx, scope_id)?;
                if !principal_is_session_owner(&tx, &session.id, actor)? {
                    return Err(Error::Denied("Session owner required to bind pipeline"));
                }
                (None, Some(session.id))
            }
        };
        let id = id("pbind")?;
        let at = now();
        db(tx.execute("INSERT INTO pipeline_bindings(id,pipeline_id,revision_id,scope_kind,scope_user_id,scope_session_id,mode,trigger_kind,revision,status,created_by_user_id,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,'manual',1,'active',?8,?9,?9)",params![id,def.pipeline_id,def.revision_id,scope.as_str(),scope_user,scope_session,mode.as_str(),user,at]))?;
        let out = PipelineBindingInfo {
            id: id.clone(),
            pipeline_id: def.pipeline_id,
            revision_id: def.revision_id,
            scope,
            scope_user_id: scope_user,
            scope_session_id: scope_session,
            mode,
            revision: 1,
            status: "active".into(),
        };
        db(tx.commit())?;
        Ok(out)
    }

    pub fn pipeline_binding_set(
        &self,
        actor: &PrincipalId,
        binding_id: &str,
        expected_revision: u64,
        enabled: bool,
        revision_id: Option<&str>,
    ) -> Result<PipelineBindingInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = stable_actor_user(&tx, actor)?;
        let row:Option<(String,String,String,Option<String>,Option<String>,String,i64)>=db(tx.query_row("SELECT b.pipeline_id,p.owner_user_id,b.scope_kind,b.scope_user_id,b.scope_session_id,b.mode,b.revision FROM pipeline_bindings b JOIN pipelines p ON p.id=b.pipeline_id WHERE b.id=?1",[binding_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).optional())?;
        let Some((pipeline_id, owner, scope_kind, scope_user_id, scope_session_id, mode, revision)) =
            row
        else {
            return Err(Error::Denied("pipeline binding unavailable"));
        };
        if owner != user {
            return Err(Error::Denied("only pipeline owner may update binding"));
        }
        if revision as u64 != expected_revision {
            return Err(Error::Conflict("pipeline binding revision changed"));
        }
        let next_revision_id = if let Some(rid) = revision_id {
            let d = definition_row(&tx, &pipeline_id, Some(rid))?;
            d.revision_id
        } else {
            db(tx.query_row(
                "SELECT revision_id FROM pipeline_bindings WHERE id=?1",
                [binding_id],
                |r| r.get(0),
            ))?
        };
        let changed=db(tx.execute("UPDATE pipeline_bindings SET revision_id=?1,revision=revision+1,status=?2,updated_at=?3 WHERE id=?4 AND revision=?5",params![next_revision_id,if enabled{"active"}else{"disabled"},now(),binding_id,expected_revision]))?;
        if changed != 1 {
            return Err(Error::Conflict("pipeline binding revision changed"));
        }
        let out = PipelineBindingInfo {
            id: binding_id.to_owned(),
            pipeline_id,
            revision_id: next_revision_id,
            scope: binding_scope(&scope_kind)?,
            scope_user_id,
            scope_session_id,
            mode: binding_mode(&mode)?,
            revision: expected_revision + 1,
            status: if enabled {
                "active".into()
            } else {
                "disabled".into()
            },
        };
        db(tx.commit())?;
        Ok(out)
    }

    pub fn pipeline_bindings(&self, actor: &PrincipalId) -> Result<Vec<PipelineBindingInfo>> {
        let c = self.connection()?;
        let user = stable_actor_user(&c, actor)?;
        let mut q=db(c.prepare("SELECT b.id,b.pipeline_id,b.revision_id,b.scope_kind,b.scope_user_id,b.scope_session_id,b.mode,b.revision,b.status FROM pipeline_bindings b JOIN pipelines p ON p.id=b.pipeline_id WHERE p.owner_user_id=?1 ORDER BY b.created_at,b.id LIMIT 1024"))?;
        let rows = db(q.query_map([user], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, i64>(7)?,
                r.get::<_, String>(8)?,
            ))
        }))?;
        let mut out = Vec::new();
        for row in rows {
            let (
                id,
                pipeline_id,
                revision_id,
                scope,
                scope_user_id,
                scope_session_id,
                mode,
                revision,
                status,
            ) = db(row)?;
            out.push(PipelineBindingInfo {
                id,
                pipeline_id,
                revision_id,
                scope: binding_scope(&scope)?,
                scope_user_id,
                scope_session_id,
                mode: binding_mode(&mode)?,
                revision: revision as u64,
                status,
            });
        }
        Ok(out)
    }

    pub fn pipeline_admit_manual(
        &self,
        actor: &PrincipalId,
        selector: &str,
        revision: Option<&str>,
        binding_id: Option<&str>,
        request_id: &str,
        input: &str,
        session: Option<&str>,
        branch: Option<&str>,
    ) -> Result<PipelineRunInfo> {
        if request_id.starts_with("sched:") {
            return Err(Error::Config(
                "pipeline request IDs beginning with sched: are reserved for durable schedule occurrences".into(),
            ));
        }
        self.pipeline_admit(
            actor, selector, revision, binding_id, request_id, input, session, branch,
        )
    }

    pub(crate) fn pipeline_admit_scheduled(
        &self,
        actor: &PrincipalId,
        selector: &str,
        revision: Option<&str>,
        binding_id: Option<&str>,
        request_id: &str,
        input: &str,
    ) -> Result<PipelineRunInfo> {
        if !request_id.starts_with("sched:") {
            return Err(Error::Config(
                "scheduled pipeline admission requires the reserved sched: request namespace"
                    .into(),
            ));
        }
        self.pipeline_admit(
            actor, selector, revision, binding_id, request_id, input, None, None,
        )
    }

    fn pipeline_admit(
        &self,
        actor: &PrincipalId,
        selector: &str,
        revision: Option<&str>,
        binding_id: Option<&str>,
        request_id: &str,
        input: &str,
        session: Option<&str>,
        branch: Option<&str>,
    ) -> Result<PipelineRunInfo> {
        if request_id.is_empty()
            || request_id.len() > 128
            || !request_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
        {
            return Err(Error::Config("invalid pipeline request ID".into()));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = stable_actor_user(&tx, actor)?;
        let (def, selected_binding) = if let Some(binding_id) = binding_id {
            let row:Option<(String,String,String,Option<String>,Option<String>,String,String)>=db(tx.query_row("SELECT pipeline_id,revision_id,scope_kind,scope_user_id,scope_session_id,mode,status FROM pipeline_bindings WHERE id=?1",[binding_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).optional())?;
            let Some((
                pipeline_id,
                bound_revision_id,
                scope_kind,
                scope_user,
                scope_session,
                mode,
                status,
            )) = row
            else {
                return Err(Error::Denied("pipeline binding unavailable"));
            };
            if status != "active" || mode != "task" {
                return Err(Error::Denied(
                    "pipeline binding is not active task/manual authority",
                ));
            }
            let def = definition_row(&tx, &pipeline_id, Some(&bound_revision_id))?;
            if selector != def.pipeline_id && selector != def.name {
                return Err(Error::Denied("pipeline selector does not match binding"));
            }
            if revision.is_some_and(|requested| {
                requested != def.revision_id && requested != def.revision_no.to_string()
            }) {
                return Err(Error::Denied(
                    "requested pipeline revision differs from binding",
                ));
            }
            match scope_kind.as_str() {
                "user" if scope_user.as_deref() == Some(&user) => {}
                "session" => {
                    let target = scope_session.ok_or(Error::Denied("invalid session binding"))?;
                    if session != Some(target.as_str()) {
                        return Err(Error::Denied(
                            "pipeline binding requires exact Session target",
                        ));
                    }
                    authorize(&tx, &target, actor, false)?;
                }
                _ => return Err(Error::Denied("pipeline binding does not authorize caller")),
            }
            (def, Some(binding_id.to_owned()))
        } else {
            (definition_row_owned(&tx, &user, selector, revision)?, None)
        };
        if input.len() > def.definition.limits.max_input_bytes as usize {
            return Err(Error::Limit("pipeline input exceeds revision limit"));
        }
        let target_branch = if let Some(session) = session {
            authorize(&tx, session, actor, false)?;
            let branch = branch.ok_or_else(|| {
                Error::Config("Session-scoped pipeline run requires exact branch".into())
            })?;
            Some(branch_in(&tx, session, branch)?.id)
        } else {
            if branch.is_some() {
                return Err(Error::Config("pipeline branch requires Session".into()));
            }
            None
        };
        let fp = request_fingerprint(
            &def.revision_id,
            selected_binding.as_deref(),
            session,
            target_branch.as_deref(),
            input,
        );
        if let Some((existing_fp,run_id))=db(tx.query_row("SELECT request_fingerprint,id FROM pipeline_runs WHERE actor_user_id=?1 AND request_id=?2",params![user,request_id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).optional())?{if existing_fp!=fp{return Err(Error::Conflict("pipeline request ID already belongs to different input/revision"));}let out=run_row(&tx,&run_id)?;db(tx.commit())?;return Ok(out);}
        let count: i64 = db(tx.query_row("SELECT count(*) FROM pipeline_runs", [], |r| r.get(0)))?;
        if count >= MAX_PIPELINE_RUNS {
            return Err(Error::Limit("pipeline run retention limit reached"));
        }
        let run_id = id("prun")?;
        let at = now();
        let deadline = at.saturating_add(def.definition.limits.max_wall_seconds as i64 * 1_000_000);
        db(tx.execute("INSERT INTO pipeline_runs(id,pipeline_id,revision_id,binding_id,actor_user_id,session_id,branch_id,request_id,request_fingerprint,state,run_revision,next_step_index,input_utf8,current_utf8,deadline_at,created_at,updated_at,harness_constraint_version) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'admitted',1,0,?10,?10,?11,?12,?12,1)",params![run_id,def.pipeline_id,def.revision_id,selected_binding,user,session,target_branch,request_id,fp,input.as_bytes(),deadline,at]))?;
        if let (Some(session), Some(branch)) = (session, target_branch.as_deref()) {
            capture_harness_target_in(&tx, actor, &run_id, session, branch)?;
        }
        let out = run_row(&tx, &run_id)?;
        db(tx.commit())?;
        Ok(out)
    }

    pub fn pipeline_run(&self, actor: &PrincipalId, run_id: &str) -> Result<PipelineRunInfo> {
        let c = self.connection()?;
        authorize_run(&c, actor, run_id).map(|(_, run)| run)
    }

    fn check_agent_budget(
        &self,
        c: &Connection,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
        run: &str,
        attempt: &str,
    ) -> Result<()> {
        if self.inner.chat_budgets.get().is_none() {
            return Ok(());
        }
        let step = crate::chat_budget::ChatStep {
            session,
            branch,
            turn: session_in(c, session)?.next_turn,
            actor,
            retry: None,
        };
        match self.chat_budget_block_for(c, step, now(), Some((run, attempt)))? {
            Some(block) => Err(block.reason),
            None => Ok(()),
        }
    }

    pub fn pipeline_next(&self, actor: &PrincipalId, run_id: &str) -> Result<PipelineDirective> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (_, mut run) = authorize_run(&tx, actor, run_id)?;
        if run.state == "completed" {
            db(tx.commit())?;
            return Ok(PipelineDirective::Completed { run });
        }
        if run.state == "failed" || run.state == "cancelled" {
            db(tx.commit())?;
            return Ok(PipelineDirective::Failed { run });
        }
        // Once an external agent step has a durable started intent, preserve
        // uncertainty ahead of wall-clock timeout. A deadline must never erase
        // evidence that provider effects may already have happened.
        if let Some(attempt_id) = db(tx
            .query_row(
                "SELECT id FROM pipeline_step_attempts WHERE run_id=?1 AND step_index=?2 AND state='started'",
                params![run_id, run.next_step_index],
                |r| r.get::<_, String>(0),
            )
            .optional())?
        {
            let attempt = attempt_row(&tx, &attempt_id)?;
            db(tx.commit())?;
            return Ok(PipelineDirective::UnknownExternal { run, attempt });
        }
        if now() > run.deadline_at {
            db(tx.execute("UPDATE pipeline_runs SET state='failed',failure_code='deadline_exceeded',run_revision=run_revision+1,updated_at=?1 WHERE id=?2",params![now(),run_id]))?;
            run = run_row(&tx, run_id)?;
            db(tx.commit())?;
            return Ok(PipelineDirective::Failed { run });
        }
        let def = definition_row(&tx, &run.pipeline_id, Some(&run.revision_id))?;
        loop {
            if run.next_step_index >= def.definition.steps.len() {
                db(tx.execute("UPDATE pipeline_runs SET state='completed',output_utf8=current_utf8,run_revision=run_revision+1,updated_at=?1 WHERE id=?2",params![now(),run_id]))?;
                run = run_row(&tx, run_id)?;
                db(tx.commit())?;
                return Ok(PipelineDirective::Completed { run });
            }
            if let Some(attempt_id) = db(tx
                .query_row(
                    "SELECT id FROM pipeline_step_attempts WHERE run_id=?1 AND step_index=?2",
                    params![run_id, run.next_step_index],
                    |r| r.get::<_, String>(0),
                )
                .optional())?
            {
                let attempt = attempt_row(&tx, &attempt_id)?;
                match attempt.state.as_str() {
                    "started" => {
                        db(tx.commit())?;
                        return Ok(PipelineDirective::UnknownExternal { run, attempt });
                    }
                    "waiting_approval" => {
                        let approval_id: String = db(tx.query_row(
                            "SELECT id FROM pipeline_approvals WHERE step_attempt_id=?1",
                            [attempt_id],
                            |r| r.get(0),
                        ))?;
                        let approval = approval_row(&tx, &approval_id)?;
                        db(tx.commit())?;
                        return Ok(PipelineDirective::Approval { run, approval });
                    }
                    "failed" => {
                        db(tx.commit())?;
                        return Ok(PipelineDirective::Failed { run });
                    }
                    "completed" => {
                        return Err(Error::Storage(
                            "pipeline completed step did not advance cursor",
                        ))
                    }
                    _ => return Err(Error::Storage("invalid pipeline step state")),
                }
            }
            let step = &def.definition.steps[run.next_step_index];
            let input = run.current.clone();
            let input_digest = text_sha256(&input);
            match step {
                PipelineStep::Check { .. } | PipelineStep::Transform { .. } => {
                    let attempt_id = id("pstep")?;
                    let at = now();
                    match apply_deterministic(
                        step,
                        &input,
                        def.definition.limits.max_output_bytes as usize,
                    ) {
                        Ok((output, receipt)) => {
                            db(tx.execute("INSERT INTO pipeline_step_attempts(id,run_id,step_index,step_id,kind,state,input_sha256,output_sha256,receipt_json,started_at,settled_at) VALUES(?1,?2,?3,?4,?5,'completed',?6,?7,?8,?9,?9)",params![attempt_id,run_id,run.next_step_index,step.id(),step.kind_name(),receipt.input_sha256,receipt.output_sha256,json(&receipt)?,at]))?;
                            db(tx.execute("UPDATE pipeline_runs SET current_utf8=?1,next_step_index=next_step_index+1,run_revision=run_revision+1,updated_at=?2 WHERE id=?3",params![output.as_bytes(),at,run_id]))?;
                            run = run_row(&tx, run_id)?;
                        }
                        Err(error) => {
                            let code = match error {
                                aw_pipeline::PipelineError::CheckFailed => "check_failed",
                                aw_pipeline::PipelineError::TextLimit => "text_limit",
                                aw_pipeline::PipelineError::Definition(_) => "invalid_definition",
                            };
                            db(tx.execute("INSERT INTO pipeline_step_attempts(id,run_id,step_index,step_id,kind,state,input_sha256,receipt_json,started_at,settled_at) VALUES(?1,?2,?3,?4,?5,'failed',?6,?7,?8,?8)",params![attempt_id,run_id,run.next_step_index,step.id(),step.kind_name(),input_digest,serde_json::json!({"error":error.to_string()}).to_string(),at]))?;
                            db(tx.execute("UPDATE pipeline_runs SET state='failed',failure_code=?1,run_revision=run_revision+1,updated_at=?2 WHERE id=?3",params![code,at,run_id]))?;
                            run = run_row(&tx, run_id)?;
                            db(tx.commit())?;
                            return Ok(PipelineDirective::Failed { run });
                        }
                    }
                }
                PipelineStep::Approval {
                    id: step_id,
                    message,
                } => {
                    let attempt_id = id("pstep")?;
                    let approval_id = id("pappr")?;
                    let user = run.actor_user_id.clone();
                    let at = now();
                    db(tx.execute("INSERT INTO pipeline_step_attempts(id,run_id,step_index,step_id,kind,state,input_sha256,started_at) VALUES(?1,?2,?3,?4,'approval','waiting_approval',?5,?6)",params![attempt_id,run_id,run.next_step_index,step_id,input_digest,at]))?;
                    db(tx.execute("INSERT INTO pipeline_approvals(id,run_id,step_attempt_id,message,state,requested_by_user_id,created_at) VALUES(?1,?2,?3,?4,'waiting',?5,?6)",params![approval_id,run_id,attempt_id,message,user,at]))?;
                    db(tx.execute("UPDATE pipeline_runs SET state='waiting_approval',run_revision=run_revision+1,updated_at=?1 WHERE id=?2",params![at,run_id]))?;
                    run = run_row(&tx, run_id)?;
                    let approval = approval_row(&tx, &approval_id)?;
                    db(tx.commit())?;
                    return Ok(PipelineDirective::Approval { run, approval });
                }
                PipelineStep::Agent { id: step_id, role } => {
                    let attempt_id = id("pstep")?;
                    // Park a known target before writing external intent. On
                    // renewal the same occurrence can try this step again.
                    if self.inner.chat_budgets.get().is_some() {
                        if let Some(target) = harness_target_in(&tx, run_id)? {
                            authorize(&tx, &target.session, actor, false)?;
                            self.check_agent_budget(
                                &tx,
                                actor,
                                &target.session,
                                &target.branch,
                                run_id,
                                &attempt_id,
                            )?;
                        }
                    }
                    let at = now();
                    db(tx.execute("INSERT INTO pipeline_step_attempts(id,run_id,step_index,step_id,kind,state,input_sha256,started_at) VALUES(?1,?2,?3,?4,'agent','started',?5,?6)",params![attempt_id,run_id,run.next_step_index,step_id,input_digest,at]))?;
                    db(tx.execute("UPDATE pipeline_runs SET state='running_external',run_revision=run_revision+1,updated_at=?1 WHERE id=?2",params![at,run_id]))?;
                    run = run_row(&tx, run_id)?;
                    let attempt = attempt_row(&tx, &attempt_id)?;
                    let role = role.clone();
                    db(tx.commit())?;
                    return Ok(PipelineDirective::Agent {
                        run,
                        attempt,
                        role,
                        input,
                    });
                }
                PipelineStep::Emit { id: step_id } => {
                    let attempt_id = id("pstep")?;
                    let at = now();
                    let digest = text_sha256(&input);
                    db(tx.execute("INSERT INTO pipeline_step_attempts(id,run_id,step_index,step_id,kind,state,input_sha256,output_sha256,receipt_json,started_at,settled_at) VALUES(?1,?2,?3,?4,'emit','completed',?5,?5,?6,?7,?7)",params![attempt_id,run_id,run.next_step_index,step_id,digest,serde_json::json!({"output_sha256":digest}).to_string(),at]))?;
                    db(tx.execute("UPDATE pipeline_runs SET state='completed',output_utf8=current_utf8,next_step_index=next_step_index+1,run_revision=run_revision+1,updated_at=?1 WHERE id=?2",params![at,run_id]))?;
                    run = run_row(&tx, run_id)?;
                    db(tx.commit())?;
                    return Ok(PipelineDirective::Completed { run });
                }
            }
        }
    }

    pub fn pipeline_note_agent_target(
        &self,
        actor: &PrincipalId,
        run_id: &str,
        attempt_id: &str,
        session_id: &str,
        branch_id: &str,
        effective_prompt: &str,
    ) -> Result<PipelineStepAttemptInfo> {
        if effective_prompt.trim().is_empty()
            || effective_prompt.len() > aw_agent_core::limits::MAX_PROMPT_BYTES
        {
            return Err(Error::Limit("invalid pipeline Agent prompt size"));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (_, run) = authorize_run(&tx, actor, run_id)?;
        let attempt = attempt_row(&tx, attempt_id)?;
        if run.state != "running_external"
            || attempt.run_id != run_id
            || attempt.step_index != run.next_step_index
            || attempt.state != "started"
            || attempt.kind != "agent"
        {
            return Err(Error::Conflict("pipeline agent attempt no longer current"));
        }
        authorize(&tx, session_id, actor, false)?;
        let _ = branch_in(&tx, session_id, branch_id)?;
        if harness_version_in(&tx, run_id)? == 1 && harness_target_in(&tx, run_id)?.is_none() {
            if run.session_id.is_some() || run.branch_id.is_some() {
                return Err(Error::Storage(
                    "targeted pipeline lost its original harness constraint",
                ));
            }
            capture_harness_target_in(&tx, actor, run_id, session_id, branch_id)?;
        }
        constraint_for_target_in(&tx, actor, &run, session_id, branch_id)?;
        self.check_agent_budget(&tx, actor, session_id, branch_id, run_id, attempt_id)?;
        let changed = db(tx.execute(
            "UPDATE pipeline_step_attempts
             SET receipt_json=?1,agent_session_id=?3,agent_branch_id=?4,agent_prompt_sha256=?5
             WHERE id=?2 AND state='started' AND receipt_json IS NULL
               AND agent_session_id IS NULL AND agent_branch_id IS NULL AND native_run_id IS NULL",
            params![
                serde_json::json!({
                    "intent": "agent",
                    "session_id": session_id,
                    "branch_id": branch_id,
                })
                .to_string(),
                attempt_id,
                session_id,
                branch_id,
                text_sha256(effective_prompt),
            ],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict(
                "pipeline agent target already recorded or attempt settled",
            ));
        }
        let out = attempt_row(&tx, attempt_id)?;
        db(tx.commit())?;
        Ok(out)
    }

    pub fn pipeline_settle_agent(
        &self,
        actor: &PrincipalId,
        run_id: &str,
        attempt_id: &str,
        output: &str,
        receipt: &PipelineAgentReceipt,
    ) -> Result<PipelineRunInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (_, run) = authorize_run(&tx, actor, run_id)?;
        if output.len() > aw_pipeline::MAX_PIPELINE_TEXT_BYTES {
            return Err(Error::Limit("pipeline agent output exceeds bound"));
        }
        let attempt = attempt_row(&tx, attempt_id)?;
        if attempt.run_id != run_id
            || attempt.step_index != run.next_step_index
            || attempt.state != "started"
            || attempt.kind != "agent"
        {
            return Err(Error::Conflict("pipeline agent attempt no longer current"));
        }
        verify_agent_settlement_in(&tx, &run, &attempt, output, receipt)?;
        let at = now();
        let digest = text_sha256(output);
        let changed=db(tx.execute("UPDATE pipeline_step_attempts SET state='completed',output_sha256=?1,receipt_json=?2,settled_at=?3 WHERE id=?4 AND state='started'",params![digest,json(receipt)?,at,attempt_id]))?;
        if changed != 1 {
            return Err(Error::Conflict("pipeline agent attempt already settled"));
        }
        let advanced = db(tx.execute(
            "UPDATE pipeline_runs
             SET state='admitted',current_utf8=?1,next_step_index=next_step_index+1,
                 run_revision=run_revision+1,updated_at=?2
             WHERE id=?3 AND state='running_external' AND next_step_index=?4",
            params![output.as_bytes(), at, run_id, run.next_step_index],
        ))?;
        if advanced != 1 {
            return Err(Error::Conflict(
                "pipeline run changed before agent settlement",
            ));
        }
        let out = run_row(&tx, run_id)?;
        db(tx.commit())?;
        Ok(out)
    }

    pub fn pipeline_fail_agent(
        &self,
        actor: &PrincipalId,
        run_id: &str,
        attempt_id: &str,
        code: &str,
    ) -> Result<PipelineRunInfo> {
        if code.is_empty()
            || code.len() > 64
            || !code
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        {
            return Err(Error::Config("invalid pipeline failure code".into()));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (_, run) = authorize_run(&tx, actor, run_id)?;
        let attempt = attempt_row(&tx, attempt_id)?;
        if attempt.run_id != run_id
            || attempt.step_index != run.next_step_index
            || attempt.state != "started"
        {
            return Err(Error::Conflict("pipeline agent attempt no longer current"));
        }
        let at = now();
        let mut failure_receipt = attempt
            .receipt
            .clone()
            .unwrap_or_else(|| serde_json::json!({}));
        if let Some(object) = failure_receipt.as_object_mut() {
            object.insert(
                "failure_code".into(),
                serde_json::Value::String(code.to_owned()),
            );
        } else {
            failure_receipt = serde_json::json!({"failure_code":code});
        }
        let settled = db(tx.execute(
            "UPDATE pipeline_step_attempts
             SET state='failed',receipt_json=?1,settled_at=?2
             WHERE id=?3 AND state='started'",
            params![failure_receipt.to_string(), at, attempt_id],
        ))?;
        if settled != 1 {
            return Err(Error::Conflict("pipeline agent attempt already settled"));
        }
        let failed = db(tx.execute(
            "UPDATE pipeline_runs
             SET state='failed',failure_code=?1,run_revision=run_revision+1,updated_at=?2
             WHERE id=?3 AND state='running_external' AND next_step_index=?4",
            params![code, at, run_id, run.next_step_index],
        ))?;
        if failed != 1 {
            return Err(Error::Conflict(
                "pipeline run changed before agent failure settlement",
            ));
        }
        let out = run_row(&tx, run_id)?;
        db(tx.commit())?;
        Ok(out)
    }

    pub fn pipeline_approve(
        &self,
        actor: &PrincipalId,
        approval_id: &str,
        approve: bool,
    ) -> Result<PipelineRunInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let approval = approval_row(&tx, approval_id)?;
        let (user, run) = authorize_run(&tx, actor, &approval.run_id)?;
        if approval.requested_by_user_id != user {
            return Err(Error::Denied(
                "Phase 39 approval belongs to initiating user",
            ));
        }
        if approval.state != "waiting" || run.state != "waiting_approval" {
            return Err(Error::Conflict("pipeline approval no longer waiting"));
        }
        let at = now();
        let state = if approve { "approved" } else { "denied" };
        db(tx.execute("UPDATE pipeline_approvals SET state=?1,decided_by_user_id=?2,decided_at=?3 WHERE id=?4 AND state='waiting'",params![state,user,at,approval_id]))?;
        if approve {
            db(tx.execute("UPDATE pipeline_step_attempts SET state='completed',output_sha256=input_sha256,receipt_json=?1,settled_at=?2 WHERE id=?3 AND state='waiting_approval'",params![serde_json::json!({"decision":"approved","approver_user_id":user}).to_string(),at,approval.step_attempt_id]))?;
            db(tx.execute("UPDATE pipeline_runs SET state='admitted',next_step_index=next_step_index+1,run_revision=run_revision+1,updated_at=?1 WHERE id=?2",params![at,run.id]))?;
        } else {
            db(tx.execute("UPDATE pipeline_step_attempts SET state='failed',receipt_json=?1,settled_at=?2 WHERE id=?3 AND state='waiting_approval'",params![serde_json::json!({"decision":"denied","approver_user_id":user}).to_string(),at,approval.step_attempt_id]))?;
            db(tx.execute("UPDATE pipeline_runs SET state='failed',failure_code='approval_denied',run_revision=run_revision+1,updated_at=?1 WHERE id=?2",params![at,run.id]))?;
        }
        let out = run_row(&tx, &run.id)?;
        db(tx.commit())?;
        Ok(out)
    }

    pub fn pipeline_steps(
        &self,
        actor: &PrincipalId,
        run_id: &str,
    ) -> Result<Vec<PipelineStepAttemptInfo>> {
        let c = self.connection()?;
        authorize_run(&c, actor, run_id)?;
        let mut q = db(
            c.prepare("SELECT id FROM pipeline_step_attempts WHERE run_id=?1 ORDER BY step_index")
        )?;
        let rows = db(q.query_map([run_id], |r| r.get::<_, String>(0)))?;
        let ids = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
        ids.into_iter().map(|id| attempt_row(&c, &id)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_pipeline::{CheckSpec, PipelineLimits, TransformSpec};
    use std::path::PathBuf;

    fn binding() -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from("/tmp"),
            tool_root: PathBuf::from("/tmp"),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "fixture".into(),
            destination_fingerprint: "a".repeat(64),
        }
    }
    fn def() -> PipelineDefinition {
        PipelineDefinition {
            name: "phase39".into(),
            description: String::new(),
            limits: PipelineLimits::default(),
            steps: vec![
                PipelineStep::Check {
                    id: "nonempty".into(),
                    check: CheckSpec::NonEmpty,
                },
                PipelineStep::Transform {
                    id: "trim".into(),
                    transform: TransformSpec::Trim,
                },
                PipelineStep::Approval {
                    id: "approval".into(),
                    message: "Continue".into(),
                },
                PipelineStep::Agent {
                    id: "agent".into(),
                    role: "main".into(),
                },
                PipelineStep::Emit { id: "emit".into() },
            ],
        }
    }
    fn setup() -> (SessionStore, PrincipalId) {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("internal:pipeline:alice").unwrap();
        (store, actor)
    }

    fn finish_original_turn(
        store: &SessionStore,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
        prompt: &str,
        answer: &str,
        pipeline: Option<(&str, &str)>,
        pin: Option<&aw_agent_core::HarnessExecutionPin>,
    ) -> (String, PipelineAgentReceipt) {
        use aw_agent_core::{
            AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity, Outcome, Turn,
            TurnJournal, TurnStart,
        };
        let (view, handle) = store.activate(actor, session, branch).unwrap();
        let identity = InvocationIdentity {
            actor: actor.clone(),
            account_id: "fixture".into(),
            account_owner: AccountOwner::User(actor.clone()),
            payer: BillingOwner::User(actor.clone()),
            credential_custody: CredentialCustody::UserDevice("fixture".into()),
            credential_version: None,
            inference_executor: "fixture".into(),
            model: "fixture".into(),
            grant_revision: 1,
        };
        let turn_id = view.session.next_turn;
        let _scope = pipeline
            .map(|(run, attempt)| handle.bind_pipeline_attempt_scoped(run, attempt).unwrap());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(async {
            handle
                .validate_harness(&identity, prompt, pin)
                .await
                .unwrap();
            let start = TurnStart {
                turn_id,
                prompt: prompt.into(),
                identity: identity.clone(),
            };
            match pin {
                Some(pin) => handle.begin_with_harness(start, pin.clone()).await.unwrap(),
                None => handle.begin(start).await.unwrap(),
            }
            // Later model rounds retain the original admitted owner constraint.
            handle
                .validate_admitted_harness(turn_id, &identity, prompt, pin)
                .await
                .unwrap();
            handle
                .finish(Turn {
                    id: turn_id,
                    prompt: prompt.into(),
                    answer: answer.into(),
                    model: identity.model.clone(),
                    profile: identity.account_id.clone(),
                    outcome: Outcome::Completed,
                    meta: None,
                    error: None,
                    actor: Some(actor.clone()),
                    tool_records: vec![],
                    invocations: vec![],
                    context_messages: vec![],
                    needs_reconciliation: false,
                })
                .await
                .unwrap();
        });
        let native_run = store
            .connection()
            .unwrap()
            .query_row(
                "SELECT id FROM runs WHERE session_id=?1 AND branch_id=?2 AND turn_id=?3",
                params![session, branch, turn_id],
                |row| row.get(0),
            )
            .unwrap();
        (
            native_run,
            PipelineAgentReceipt {
                turn_id,
                outcome: "completed".into(),
                model: identity.model,
                profile: identity.account_id,
                session_id: Some(session.into()),
                branch_id: Some(branch.into()),
                model_calls: 0,
                input_tokens: None,
                output_tokens: None,
                calls_without_complete_usage: 0,
            },
        )
    }

    #[test]
    fn revisions_are_immutable_and_deduplicate_exact_definition() {
        let (store, a) = setup();
        let first = store.pipeline_define(&a, def()).unwrap();
        let same = store.pipeline_define(&a, def()).unwrap();
        assert_eq!(first.revision_id, same.revision_id);
        let c = store.connection().unwrap();
        assert!(c
            .execute(
                "UPDATE pipeline_revisions SET revision_no=9 WHERE revision_id=?1",
                [first.revision_id]
            )
            .is_err());
    }
    #[test]
    fn binding_cas_and_manual_scope_are_explicit() {
        let (store, a) = setup();
        let p = store.pipeline_define(&a, def()).unwrap();
        let b = store
            .pipeline_bind(
                &a,
                &p.pipeline_id,
                None,
                PipelineBindingScope::User,
                "self",
                PipelineBindingMode::Task,
            )
            .unwrap();
        assert!(store
            .pipeline_binding_set(&a, &b.id, 9, false, None)
            .is_err());
        let off = store
            .pipeline_binding_set(&a, &b.id, 1, false, None)
            .unwrap();
        assert_eq!(off.revision, 2);
        assert_eq!(off.status, "disabled");
    }
    #[test]
    fn manual_pipeline_request_cannot_preclaim_schedule_namespace() {
        let (store, a) = setup();
        let p = store.pipeline_define(&a, def()).unwrap();
        assert!(store
            .pipeline_admit_manual(
                &a,
                &p.pipeline_id,
                None,
                None,
                "sched:forged:1",
                "hello",
                None,
                None,
            )
            .is_err());
    }

    #[test]
    fn exact_request_dedup_and_changed_input_conflict() {
        let (store, a) = setup();
        let p = store.pipeline_define(&a, def()).unwrap();
        let one = store
            .pipeline_admit_manual(&a, &p.pipeline_id, None, None, "req1", " hi ", None, None)
            .unwrap();
        let two = store
            .pipeline_admit_manual(&a, &p.pipeline_id, None, None, "req1", " hi ", None, None)
            .unwrap();
        assert_eq!(one.id, two.id);
        assert!(matches!(
            store.pipeline_admit_manual(
                &a,
                &p.pipeline_id,
                None,
                None,
                "req1",
                "different",
                None,
                None
            ),
            Err(Error::Conflict(_))
        ));
    }
    #[test]
    fn deterministic_steps_pause_for_approval_then_agent_then_emit() {
        let (store, a) = setup();
        let p = store.pipeline_define(&a, def()).unwrap();
        let run = store
            .pipeline_admit_manual(&a, &p.pipeline_id, None, None, "req2", " hi ", None, None)
            .unwrap();
        let approval = match store.pipeline_next(&a, &run.id).unwrap() {
            PipelineDirective::Approval { run, approval } => {
                assert_eq!(run.current, "hi");
                approval
            }
            other => panic!("unexpected {other:?}"),
        };
        store.pipeline_approve(&a, &approval.id, true).unwrap();
        let (agent_attempt, input) = match store.pipeline_next(&a, &run.id).unwrap() {
            PipelineDirective::Agent { attempt, input, .. } => (attempt, input),
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(input, "hi");
        assert!(matches!(
            store.pipeline_next(&a, &run.id).unwrap(),
            PipelineDirective::UnknownExternal { .. }
        ));
        let (session, branch) = store.create(&a, "pipeline target", binding()).unwrap();
        store
            .pipeline_note_agent_target(
                &a,
                &run.id,
                &agent_attempt.id,
                &session.id,
                &branch.id,
                &input,
            )
            .unwrap();
        let (_, receipt) = finish_original_turn(
            &store,
            &a,
            &session.id,
            &branch.id,
            &input,
            " answer ",
            Some((&run.id, &agent_attempt.id)),
            None,
        );
        store
            .pipeline_settle_agent(&a, &run.id, &agent_attempt.id, " answer ", &receipt)
            .unwrap();
        let done = match store.pipeline_next(&a, &run.id).unwrap() {
            PipelineDirective::Completed { run } => run,
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(done.output.as_deref(), Some(" answer "));
        assert!(!store.session_is_autonomous(&a, &session.id).unwrap());
    }

    #[test]
    fn schedule_labels_only_sessions_it_starts() {
        for existing in [false, true] {
            let (store, actor) = setup();
            let mut task = def();
            task.steps
                .retain(|step| !matches!(step, PipelineStep::Approval { .. }));
            let pipeline = store.pipeline_define(&actor, task).unwrap();
            let task = store
                .pipeline_bind(
                    &actor,
                    &pipeline.pipeline_id,
                    None,
                    PipelineBindingScope::User,
                    "self",
                    PipelineBindingMode::Task,
                )
                .unwrap();
            let schedule = store
                .schedule_define(
                    &actor,
                    "daily",
                    &task.id,
                    "check",
                    60,
                    ScheduleOverlapPolicy::Serial,
                    0,
                )
                .unwrap();
            let claim = store
                .schedule_claim_due(&actor, "fixture", schedule.next_due_at)
                .unwrap()
                .unwrap();
            let run = store
                .schedule_admit_claim(
                    &actor,
                    &claim.occurrence.id,
                    "fixture",
                    claim.occurrence.claim_generation,
                )
                .unwrap();
            let PipelineDirective::Agent { attempt, input, .. } =
                store.pipeline_next(&actor, &run.id).unwrap()
            else {
                panic!("expected Agent")
            };
            let (session, branch) = store.create(&actor, "daily", binding()).unwrap();
            if existing {
                finish_original_turn(
                    &store,
                    &actor,
                    &session.id,
                    &branch.id,
                    "check",
                    "ok",
                    None,
                    None,
                );
            }
            store
                .pipeline_note_agent_target(
                    &actor,
                    &run.id,
                    &attempt.id,
                    &session.id,
                    &branch.id,
                    &input,
                )
                .unwrap();
            assert!(!store.session_is_autonomous(&actor, &session.id).unwrap());
            finish_original_turn(
                &store,
                &actor,
                &session.id,
                &branch.id,
                &input,
                "ok",
                Some((&run.id, &attempt.id)),
                None,
            );
            assert_eq!(
                store.session_is_autonomous(&actor, &session.id).unwrap(),
                !existing
            );
            assert_eq!(store.list(&actor).unwrap()[0].id, session.id);
        }
    }

    #[test]
    fn unresolved_external_intent_keeps_inspectable_target_even_after_deadline() {
        let (store, a) = setup();
        let p = store.pipeline_define(&a, def()).unwrap();
        let run = store
            .pipeline_admit_manual(
                &a,
                &p.pipeline_id,
                None,
                None,
                "req-target",
                "hello",
                None,
                None,
            )
            .unwrap();
        let approval = match store.pipeline_next(&a, &run.id).unwrap() {
            PipelineDirective::Approval { approval, .. } => approval,
            other => panic!("unexpected {other:?}"),
        };
        store.pipeline_approve(&a, &approval.id, true).unwrap();
        let attempt = match store.pipeline_next(&a, &run.id).unwrap() {
            PipelineDirective::Agent { attempt, .. } => attempt,
            other => panic!("unexpected {other:?}"),
        };
        let (session, branch) = store.create(&a, "agent-target", binding()).unwrap();
        let noted = store
            .pipeline_note_agent_target(&a, &run.id, &attempt.id, &session.id, &branch.id, "hello")
            .unwrap();
        assert_eq!(
            noted.receipt.as_ref().unwrap()["session_id"],
            serde_json::Value::String(session.id.clone())
        );
        let c = store.connection().unwrap();
        c.execute(
            "UPDATE pipeline_runs SET deadline_at=0 WHERE id=?1",
            [&run.id],
        )
        .unwrap();
        drop(c);
        match store.pipeline_next(&a, &run.id).unwrap() {
            PipelineDirective::UnknownExternal {
                run: unknown,
                attempt,
            } => {
                assert_eq!(unknown.state, "running_external");
                assert_eq!(
                    attempt.receipt.as_ref().unwrap()["branch_id"],
                    serde_json::Value::String(branch.id)
                );
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn harness_pipeline_constraints_survive_migration_and_new_defaults() {
        use crate::harness_binding::{constraint_from_run_in, HarnessConstraint};
        use aw_agent_core::HarnessExecutionPin;
        use aw_control::{
            ComponentBinding, ComponentRef, ComponentRole, HarnessDefinition, HarnessLimits,
        };
        struct Temp(std::path::PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let path = std::env::temp_dir().join(crate::id("pipeline-harness").unwrap());
        aw_platform::ensure_private_dir(&path).unwrap();
        let temp = Temp(path);
        let actor = PrincipalId::new("internal:fixture:pipeline-harness").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch) = store.create(&actor, "exact", binding()).unwrap();
        let reference = crate::agent_owner::canonical_ref(
            &store.connection().unwrap(),
            crate::agent_owner::AgentKey::new(&session.id, &branch.id),
        )
        .unwrap();
        let components = [
            ComponentRole::Context,
            ComponentRole::Strategy,
            ComponentRole::Route,
            ComponentRole::Toolset,
        ]
        .map(|role| ComponentBinding {
            component: ComponentRef {
                role,
                owner: "fixture".into(),
                id: "native".into(),
                revision: "v1".into(),
                contract_version: 1,
            },
            dependencies: vec![],
        });
        let definition = HarnessDefinition {
            definition_schema: 1,
            tools: None,
            hooks: None,
            name: "first".into(),
            instructions: vec!["private instruction".into()],
            context: components[0].component.clone(),
            strategy: components[1].component.clone(),
            route: components[2].component.clone(),
            toolset: components[3].component.clone(),
            limits: HarnessLimits {
                max_model_rounds: 2,
                max_tool_calls: 1,
                max_children: 0,
                max_depth: 0,
                max_output_bytes: 1024,
            },
            settings: std::collections::BTreeMap::new(),
            components: components.into_iter().collect(),
        };
        let first = store
            .host_harness_prepare(&actor, &reference, "first", definition.clone())
            .unwrap();
        let mut changed = definition;
        changed.name = "second".into();
        let second = store
            .host_harness_prepare(&actor, &reference, "second", changed)
            .unwrap();
        let pin = HarnessExecutionPin {
            revision: first.revision.as_str().into(),
            digest: first.digest.clone(),
            binding_revision: 1,
        };
        store
            .host_harness_bind_native(&actor, &reference, &reference, &pin.revision, &pin.digest)
            .unwrap();
        let (exact_run, _) = finish_original_turn(
            &store,
            &actor,
            &session.id,
            &branch.id,
            "exact old Turn",
            "done",
            None,
            Some(&pin),
        );
        let (old_session, old_branch) = store.create(&actor, "legacy", binding()).unwrap();
        let (legacy_run, _) = finish_original_turn(
            &store,
            &actor,
            &old_session.id,
            &old_branch.id,
            "legacy old Turn",
            "done",
            None,
            None,
        );
        {
            let c = store.connection().unwrap();
            // Reconstruct the actual predecessor shape, preserving its exact rows only.
            crate::remove_post_v66_fixture_objects(&c);
            c.execute_batch(
                "DROP TABLE routing_harness_constraints;
                 DROP TABLE pipeline_harness_constraints;
                 DROP TRIGGER pipeline_step_agent_target_immutable;
                 DROP TRIGGER pipeline_step_native_run_immutable;
                 DROP INDEX pipeline_step_native_run;
                 ALTER TABLE pipeline_step_attempts DROP COLUMN native_run_id;
                 ALTER TABLE pipeline_step_attempts DROP COLUMN agent_prompt_sha256;
                 ALTER TABLE pipeline_step_attempts DROP COLUMN agent_branch_id;
                 ALTER TABLE pipeline_step_attempts DROP COLUMN agent_session_id;
                 ALTER TABLE pipeline_runs DROP COLUMN harness_constraint_version;
                 CREATE TABLE run_harness_64(
                   run_id TEXT PRIMARY KEY REFERENCES runs(id) ON DELETE RESTRICT,
                   revision TEXT NOT NULL REFERENCES harness_candidates(revision) ON DELETE RESTRICT,
                   binding_revision INTEGER NOT NULL CHECK(binding_revision>0));
                 INSERT INTO run_harness_64 SELECT * FROM run_harness WHERE revision IS NOT NULL;
                 DROP TABLE run_harness;
                 ALTER TABLE run_harness_64 RENAME TO run_harness;
                 CREATE TRIGGER run_harness_immutable_update BEFORE UPDATE ON run_harness BEGIN
                   SELECT RAISE(ABORT,'admitted harness identity is immutable'); END;
                 CREATE TRIGGER run_harness_immutable_delete BEFORE DELETE ON run_harness BEGIN
                   SELECT RAISE(ABORT,'admitted harness identity is immutable'); END;
                 UPDATE store_meta SET value='64' WHERE key='schema_epoch';
                 UPDATE schema_meta SET schema_epoch=64,activation_epoch=64,migration_phase='ready' WHERE singleton=1;
                 UPDATE migration_lease SET holder_client_id=NULL,current_epoch=64,target_epoch=NULL,lease_expires_at=NULL WHERE singleton=1;
                 PRAGMA user_version=64;"
            ).unwrap();
        }
        drop(store);
        let store = SessionStore::open(&temp.0).unwrap();
        {
            let c = store.connection().unwrap();
            assert_eq!(
                c.pragma_query_value(None, "user_version", |row| row.get::<_, u64>(0))
                    .unwrap(),
                crate::LATEST_SCHEMA_VERSION as u64
            );
            assert_eq!(
                constraint_from_run_in(&c, &exact_run).unwrap(),
                HarnessConstraint::Exact(pin.clone())
            );
            assert_eq!(
                constraint_from_run_in(&c, &legacy_run).unwrap(),
                HarnessConstraint::Legacy
            );
            assert!(c
                .execute("UPDATE run_harness SET binding_revision=9", [])
                .is_err());
        }
        let pipeline = store
            .pipeline_define(
                &actor,
                PipelineDefinition {
                    name: "pinned-agent".into(),
                    description: String::new(),
                    limits: PipelineLimits::default(),
                    steps: vec![
                        PipelineStep::Agent {
                            id: "first".into(),
                            role: "main".into(),
                        },
                        PipelineStep::Agent {
                            id: "second".into(),
                            role: "main".into(),
                        },
                        PipelineStep::Emit { id: "emit".into() },
                    ],
                },
            )
            .unwrap();
        let run = store
            .pipeline_admit_manual(
                &actor,
                &pipeline.pipeline_id,
                None,
                None,
                "pinned",
                "raw input",
                Some(&session.id),
                Some(&branch.id),
            )
            .unwrap();
        {
            let c = store.connection().unwrap();
            // Simulate a future desired-binding CAS; no mutable public API is exposed here.
            c.execute(
                "UPDATE agent_state_current SET desired_harness_revision=?1,harness_binding_rev=2,rev=rev+1
                 WHERE session_id=?2 AND branch_id=?3",
                params![second.revision.as_str(),session.id,branch.id],
            ).unwrap();
        }
        assert_eq!(
            store
                .pipeline_admit_manual(
                    &actor,
                    &pipeline.pipeline_id,
                    None,
                    None,
                    "pinned",
                    "raw input",
                    Some(&session.id),
                    Some(&branch.id),
                )
                .unwrap()
                .id,
            run.id
        );
        let attempt = match store.pipeline_next(&actor, &run.id).unwrap() {
            PipelineDirective::Agent { attempt, .. } => attempt,
            other => panic!("unexpected {other:?}"),
        };
        let effective = "template[raw input]";
        store
            .pipeline_note_agent_target(
                &actor,
                &run.id,
                &attempt.id,
                &session.id,
                &branch.id,
                effective,
            )
            .unwrap();
        {
            let c = store.connection().unwrap();
            assert_eq!(
                pipeline_harness_constraint_in(
                    &c,
                    &actor,
                    &run.id,
                    &attempt.id,
                    &session.id,
                    &branch.id,
                    Some(effective),
                )
                .unwrap(),
                HarnessConstraint::Exact(pin.clone())
            );
            assert!(pipeline_harness_constraint_in(
                &c,
                &actor,
                &run.id,
                &attempt.id,
                &session.id,
                &branch.id,
                Some("raw input"),
            )
            .is_err());
            assert!(pipeline_harness_constraint_in(
                &c,
                &actor,
                &run.id,
                &attempt.id,
                &old_session.id,
                &old_branch.id,
                Some(effective),
            )
            .is_err());
            let (original,rendered):(String,String)=c.query_row(
                "SELECT input_sha256,agent_prompt_sha256 FROM pipeline_step_attempts WHERE id=?1",
                [&attempt.id],|row|Ok((row.get(0)?,row.get(1)?)),
            ).unwrap();
            assert_eq!(original, text_sha256("raw input"));
            assert_eq!(rendered, text_sha256(effective));
            assert!(c.execute(
                "UPDATE pipeline_harness_constraints SET binding_revision=2 WHERE pipeline_run_id=?1",
                [&run.id],
            ).is_err());
            assert!(c
                .execute(
                    "UPDATE pipeline_step_attempts SET agent_prompt_sha256=?1 WHERE id=?2",
                    params![text_sha256("changed"), attempt.id],
                )
                .is_err());
        }
        let (native_run, receipt) = finish_original_turn(
            &store,
            &actor,
            &session.id,
            &branch.id,
            effective,
            "first answer",
            Some((&run.id, &attempt.id)),
            Some(&pin),
        );
        let mut forged = receipt.clone();
        forged.turn_id += 1;
        assert!(store
            .pipeline_settle_agent(&actor, &run.id, &attempt.id, "first answer", &forged)
            .is_err());
        assert!(store
            .pipeline_settle_agent(&actor, &run.id, &attempt.id, "changed", &receipt)
            .is_err());
        store
            .pipeline_settle_agent(&actor, &run.id, &attempt.id, "first answer", &receipt)
            .unwrap();
        {
            let c = store.connection().unwrap();
            assert_eq!(
                constraint_from_run_in(&c, &native_run).unwrap(),
                HarnessConstraint::Exact(pin.clone())
            );
            assert!(pipeline_harness_constraint_in(
                &c,
                &actor,
                &run.id,
                &attempt.id,
                &session.id,
                &branch.id,
                Some(effective),
            )
            .is_err());
        }
        let next = match store.pipeline_next(&actor, &run.id).unwrap() {
            PipelineDirective::Agent { attempt, .. } => attempt,
            other => panic!("unexpected {other:?}"),
        };
        store
            .pipeline_note_agent_target(
                &actor,
                &run.id,
                &next.id,
                &session.id,
                &branch.id,
                "first answer",
            )
            .unwrap();
        let (_, receipt) = finish_original_turn(
            &store,
            &actor,
            &session.id,
            &branch.id,
            "first answer",
            "second answer",
            Some((&run.id, &next.id)),
            Some(&pin),
        );
        store
            .pipeline_settle_agent(&actor, &run.id, &next.id, "second answer", &receipt)
            .unwrap();

        // A new untargeted workflow captures explicit unbound once at its first target.
        let (unbound_session, unbound_branch) = store.create(&actor, "unbound", binding()).unwrap();
        let run = store
            .pipeline_admit_manual(
                &actor,
                &pipeline.pipeline_id,
                None,
                None,
                "unbound",
                "raw",
                None,
                None,
            )
            .unwrap();
        let attempt = match store.pipeline_next(&actor, &run.id).unwrap() {
            PipelineDirective::Agent { attempt, .. } => attempt,
            other => panic!("unexpected {other:?}"),
        };
        store
            .pipeline_note_agent_target(
                &actor,
                &run.id,
                &attempt.id,
                &unbound_session.id,
                &unbound_branch.id,
                "rendered raw",
            )
            .unwrap();
        {
            let c = store.connection().unwrap();
            c.execute(
                "UPDATE agent_state_current SET desired_harness_revision=?1,harness_binding_rev=1,rev=rev+1
                 WHERE session_id=?2 AND branch_id=?3",
                params![first.revision.as_str(),unbound_session.id,unbound_branch.id],
            ).unwrap();
        }
        let (unbound_run, receipt) = finish_original_turn(
            &store,
            &actor,
            &unbound_session.id,
            &unbound_branch.id,
            "rendered raw",
            "unbound answer",
            Some((&run.id, &attempt.id)),
            None,
        );
        store
            .pipeline_settle_agent(&actor, &run.id, &attempt.id, "unbound answer", &receipt)
            .unwrap();
        // The untargeted run retains its captured target between Agent steps,
        // after the first attempt has settled and before the next one starts.
        let target = crate::agent_owner::canonical_ref(
            &store.connection().unwrap(),
            crate::agent_owner::AgentKey::new(&unbound_session.id, &unbound_branch.id),
        )
        .unwrap();
        let activation = aw_control::ActivateHarnessRequest {
            agent_ref: aw_control::AgentRef::new(target).unwrap(),
            revision: second.revision.clone(),
            expected_binding: 1.into(),
            boundary: aw_control::HarnessActivationBoundary::NextTurn,
        };
        assert!(matches!(
            store.host_harness_activate_prepare(
                &actor,
                &reference,
                "between-pipeline-steps",
                &activation
            ),
            Err(Error::Conflict(
                "harness activation requires original workflow and retry custody to settle"
            ))
        ));
        assert_eq!(
            constraint_from_run_in(&store.connection().unwrap(), &unbound_run).unwrap(),
            HarnessConstraint::Unbound
        );
        drop(store);
        let store = SessionStore::open(&temp.0).unwrap();
        assert_eq!(
            constraint_from_run_in(&store.connection().unwrap(), &exact_run).unwrap(),
            HarnessConstraint::Exact(pin)
        );
        assert_eq!(
            constraint_from_run_in(&store.connection().unwrap(), &legacy_run).unwrap(),
            HarnessConstraint::Legacy
        );
        assert_eq!(
            constraint_from_run_in(&store.connection().unwrap(), &unbound_run).unwrap(),
            HarnessConstraint::Unbound
        );
    }

    #[test]
    fn denied_approval_stops_before_external_step() {
        let (store, a) = setup();
        let p = store.pipeline_define(&a, def()).unwrap();
        let run = store
            .pipeline_admit_manual(&a, &p.pipeline_id, None, None, "req3", "hello", None, None)
            .unwrap();
        let approval = match store.pipeline_next(&a, &run.id).unwrap() {
            PipelineDirective::Approval { approval, .. } => approval,
            _ => panic!(),
        };
        let failed = store.pipeline_approve(&a, &approval.id, false).unwrap();
        assert_eq!(failed.state, "failed");
        assert_eq!(store.pipeline_steps(&a, &run.id).unwrap().len(), 3);
    }
}
