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

/// Local preparation only. The host must wait for committed Agent intent
/// before dispatch, even when the target was already known.
pub struct PipelineAgentTarget {
    pub session_id: String,
    pub branch_id: String,
    pub effective_prompt: String,
    pub harness: Option<aw_agent_core::HarnessExecutionPin>,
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

// The caller must first rule out unresolved Agent intent under this writer.
pub(super) fn expire_run_in(c: &Connection, run_id: &str, at: i64) -> Result<()> {
    let changed = db(c.execute(
        "UPDATE pipeline_runs SET state='failed',failure_code='deadline_exceeded',
                run_revision=run_revision+1,updated_at=?1
         WHERE id=?2 AND deadline_at<?1 AND state NOT IN ('failed','cancelled','completed')",
        params![at, run_id],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict("pipeline deadline or state changed"));
    }
    Ok(())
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

fn harness_target_in(
    c: &Connection,
    run: &PipelineRunInfo,
) -> Result<Option<PipelineHarnessTarget>> {
    use crate::harness_binding::HarnessConstraint;
    let row = db(c
        .query_row(
            "SELECT p.session_id,p.branch_id,p.revision,c.digest,p.binding_revision
             FROM pipeline_harness_constraints p
             LEFT JOIN harness_candidates c ON c.revision=p.revision WHERE p.pipeline_run_id=?1",
            [&run.id],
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
    let Some((session, branch, revision, digest, binding_revision)) = row else {
        // Only an initially untargeted run before its first Agent target can
        // capture today's default. Later steps must keep the original selection.
        if run.session_id.is_some()
            || run.branch_id.is_some()
            || db(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM pipeline_step_attempts
                 WHERE run_id=?1 AND kind='agent'
                   AND (state='completed' OR agent_session_id IS NOT NULL
                     OR (state='started' AND receipt_json IS NOT NULL)))",
                [&run.id],
                |row| row.get(0),
            ))?
        {
            return Err(Error::Storage("pipeline lost its original harness target"));
        }
        return Ok(None);
    };
    match (run.session_id.as_deref(), run.branch_id.as_deref()) {
        (None, None) => {}
        (Some(s), Some(b)) if s == session && b == branch => {}
        _ => return Err(Error::Storage("inconsistent pipeline harness target")),
    }
    Ok(Some(PipelineHarnessTarget {
        session,
        branch,
        constraint: HarnessConstraint::from_stored(revision, digest, binding_revision)?,
    }))
}

fn capture_harness_target_in(
    c: &Connection,
    actor: &PrincipalId,
    run: &str,
    session: &str,
    branch: &str,
) -> Result<crate::harness_binding::HarnessConstraint> {
    let constraint = crate::harness_binding::current_constraint_in(c, actor, session, branch)?;
    let (revision, binding_revision) = constraint.stored_parts()?;
    db(c.execute(
        "INSERT INTO pipeline_harness_constraints(
            pipeline_run_id,session_id,branch_id,revision,binding_revision
         ) VALUES(?1,?2,?3,?4,?5)",
        params![run, session, branch, revision, binding_revision],
    ))?;
    Ok(constraint)
}

fn constraint_for_target_in(
    c: &Connection,
    actor: &PrincipalId,
    run: &PipelineRunInfo,
    session: &str,
    branch: &str,
) -> Result<Option<crate::harness_binding::HarnessConstraint>> {
    authorize(c, session, actor, false)?;
    let _ = branch_in(c, session, branch)?;
    let Some(target) = harness_target_in(c, run)? else {
        return Ok(None);
    };
    if target.session != session || target.branch != branch {
        return Err(Error::Conflict(
            "pipeline Agent differs from its original harness target",
        ));
    }
    // The journal separately checks the real native preparation before dispatch.
    crate::harness_binding::authorize_constraint_in(c, actor, session, branch, &target.constraint)?;
    Ok(Some(target.constraint))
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
    let (target_session, target_branch, prompt_digest) =
        match (target_session, target_branch, prompt_digest, step.receipt) {
            (None, None, None, None) if native_run.is_none() => {
                return Err(Error::Conflict("pipeline Agent target not yet recorded"))
            }
            (Some(session), Some(branch), Some(digest), Some(_)) => (session, branch, digest),
            _ => return Err(Error::Storage("incomplete pipeline Agent target")),
        };
    if target_session != session || target_branch != branch || native_run.is_some() {
        return Err(Error::Conflict(
            "pipeline Agent target changed or already consumed",
        ));
    }
    if prompt.is_some_and(|prompt| text_sha256(prompt) != prompt_digest) {
        return Err(Error::Conflict(
            "pipeline prompt differs from its original step input",
        ));
    }
    constraint_for_target_in(c, actor, &run, session, branch)?
        .ok_or(Error::Storage("pipeline has no original harness target"))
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

struct AgentSettlement {
    receipt: PipelineAgentReceipt,
    failure: Option<&'static str>,
}

fn agent_settlement_in(
    c: &Connection,
    run: &PipelineRunInfo,
    attempt: &PipelineStepAttemptInfo,
    submitted: Option<(&str, &PipelineAgentReceipt)>,
) -> Result<Option<AgentSettlement>> {
    let native_run: Option<String> = db(c.query_row(
        "SELECT native_run_id FROM pipeline_step_attempts WHERE id=?1",
        [&attempt.id],
        |row| row.get(0),
    ))?;
    let Some(native_run) = native_run else {
        return Ok(None);
    };
    let row: Option<(String, String, u64, String, String, String, String)> = db(c
        .query_row(
            "SELECT r.session_id,r.branch_id,r.turn_id,r.status,r.attach_status,
                    a.dispatch_state,n.payload
             FROM runs r JOIN nodes n ON n.id=r.final_node AND n.session_id=r.session_id
             JOIN llm_attempts a ON a.run_id=r.id
             WHERE r.id=?1 AND r.status<>'running' AND n.kind='turn'",
            [&native_run],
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
    let Some((session, branch, turn_id, status, attachment, dispatch, payload)) = row else {
        return Err(Error::Conflict(
            "pipeline Agent run has no settled original result",
        ));
    };
    // Verify immutable provenance, not today's selection or candidate access.
    let target = harness_target_in(c, run)?
        .ok_or(Error::Storage("pipeline has no original harness target"))?;
    if target.session != session
        || target.branch != branch
        || target.constraint != crate::harness_binding::constraint_from_run_in(c, &native_run)?
    {
        return Err(Error::Storage("inconsistent pipeline Agent provenance"));
    }
    let (prompt, expected_prompt): (String, String) = db(c.query_row(
        "SELECT json_extract(n.payload,'$.prompt'),a.agent_prompt_sha256
         FROM pipeline_step_attempts a JOIN runs r ON r.id=a.native_run_id
         JOIN nodes n ON n.id=r.prompt_node WHERE a.id=?1",
        [&attempt.id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ))?;
    let turn: aw_agent_core::TurnRecord = decode(&payload)?;
    if text_sha256(&prompt) != expected_prompt || turn.prompt != prompt || turn.id != turn_id {
        return Err(Error::Storage("inconsistent pipeline Agent result"));
    }
    if let Some((output, receipt)) = submitted {
        if receipt.session_id.as_deref() != Some(session.as_str())
            || receipt.branch_id.as_deref() != Some(branch.as_str())
            || receipt.turn_id != turn_id
            || receipt.outcome != status
            || receipt.model != turn.model
            || receipt.profile != turn.profile
            || output != turn.answer
        {
            return Err(Error::Conflict(
                "pipeline settlement differs from its original Agent result",
            ));
        }
    }
    // A returned Turn is a receipt, not proof of success or branch attachment.
    let failure = match status.as_str() {
        "failed" => Some("agent_failed"),
        "cancelled" => Some("agent_cancelled"),
        "incomplete" => Some("agent_incomplete"),
        "interrupted" => Some("agent_interrupted"),
        "completed" if attachment != "attached" => Some("agent_unattached"),
        "completed" if dispatch != "provider_settled" || !turn.can_advance_queue() => {
            Some("agent_needs_reconciliation")
        }
        "completed" if turn.answer.len() > aw_pipeline::MAX_PIPELINE_TEXT_BYTES => {
            Some("text_limit")
        }
        "completed" => None,
        _ => return Err(Error::Storage("invalid pipeline Agent run status")),
    };
    let actor = turn
        .actor
        .as_ref()
        .ok_or(Error::Storage("missing pipeline Agent actor"))?;
    let usage = aw_agent_core::conversation::usage_for(std::slice::from_ref(&turn), actor);
    Ok(Some(AgentSettlement {
        receipt: PipelineAgentReceipt {
            turn_id,
            outcome: status,
            model: turn.model,
            profile: turn.profile,
            session_id: Some(session),
            branch_id: Some(branch),
            model_calls: usage.model_calls,
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
            calls_without_complete_usage: usage.calls_without_complete_usage,
        },
        failure,
    }))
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
        db(tx.execute(
            "INSERT INTO pipeline_runs(
                id,pipeline_id,revision_id,binding_id,actor_user_id,session_id,branch_id,
                request_id,request_fingerprint,state,run_revision,next_step_index,
                input_utf8,current_utf8,deadline_at,created_at,updated_at
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'admitted',1,0,?10,?10,?11,?12,?12)",
            params![
                run_id,
                def.pipeline_id,
                def.revision_id,
                selected_binding,
                user,
                session,
                target_branch,
                request_id,
                fp,
                input.as_bytes(),
                deadline,
                at
            ],
        ))?;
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

    fn check_agent_ready(
        &self,
        c: &Connection,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
        run: &str,
        attempt: &str,
    ) -> Result<()> {
        authorize(c, session, actor, true)?;
        let agent = crate::agent_owner::AgentKey::new(session, branch);
        crate::agent_owner::authorize_permission(c, actor, agent, AgentPermission::Submit)?;
        crate::agent_owner::require_open_admission(c, agent)?;
        crate::model_agent_pause::require_future_admission(c, session, branch)?;
        crate::workspace_writer::require_workspace_writer_for_session(c, session)?;
        crate::resources::project::require_active_agent_project(c, agent)?;
        let info = session_in(c, session)?;
        if branch_in(c, session, branch)?.active_run.is_some()
            || crate::context::needs_reconciliation_in(c, &info)?
        {
            return Err(Error::Conflict(
                "pipeline Agent is busy or needs inspection",
            ));
        }
        let step = crate::chat_budget::ChatStep {
            session,
            branch,
            turn: info.next_turn,
            actor,
            retry: None,
        };
        match self.chat_budget_block_for(c, step, now(), Some((run, attempt)))? {
            Some(block) => Err(block.reason),
            None => Ok(()),
        }
    }

    pub fn pipeline_next(&self, actor: &PrincipalId, run_id: &str) -> Result<PipelineDirective> {
        self.pipeline_advance(actor, run_id, None, None)
    }

    /// Resolve the local Agent outside the writer lock, then commit its target,
    /// rendered prompt digest and intent together. A blocked preparation leaves
    /// the step pending. `Agent.input` is the prepared prompt on this path.
    pub fn pipeline_next_prepared(
        &self,
        actor: &PrincipalId,
        run_id: &str,
        mut prepare: impl FnMut(&str, Option<(&str, &str)>) -> Result<PipelineAgentTarget>,
    ) -> Result<PipelineDirective> {
        self.pipeline_advance(actor, run_id, None, Some(&mut prepare))
    }

    /// Drive the claimed occurrence, not an ordinary resume by public run ID.
    /// Keep the original handoff through every step and return it at settlement.
    pub fn pipeline_next_due_prepared(
        &self,
        actor: &PrincipalId,
        due: &ScheduleRunDue,
        mut prepare: impl FnMut(&str, Option<(&str, &str)>) -> Result<PipelineAgentTarget>,
    ) -> Result<PipelineDirective> {
        self.pipeline_advance(actor, due.run_id(), Some(due), Some(&mut prepare))
    }

    fn pipeline_advance(
        &self,
        actor: &PrincipalId,
        run_id: &str,
        due: Option<&ScheduleRunDue>,
        prepare: Option<&mut dyn FnMut(&str, Option<(&str, &str)>) -> Result<PipelineAgentTarget>>,
    ) -> Result<PipelineDirective> {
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
        if let Some(due) = due {
            due.require_current(self, &tx, actor)?;
        }
        let at = now();
        if at > run.deadline_at {
            expire_run_in(&tx, run_id, at)?;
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
                    let target = harness_target_in(&tx, &run)?;
                    let mut writer;
                    let (tx, prepared) = if let Some(prepare) = prepare {
                        db(tx.commit())?;
                        drop(c);
                        let original = target
                            .as_ref()
                            .map(|t| (t.session.as_str(), t.branch.as_str()));
                        let prepared = prepare(&input, original)?;
                        writer = self.connection()?;
                        let tx =
                            db(writer.transaction_with_behavior(TransactionBehavior::Immediate))?;
                        // Local preparation ran outside SQLite. Neither pause/resume
                        // nor a binding revision change mutates the pipeline cursor.
                        if let Some(due) = due {
                            due.require_current(self, &tx, actor)?;
                        }
                        let (_, current) = authorize_run(&tx, actor, run_id)?;
                        if current != run || now() > current.deadline_at {
                            return Err(Error::Conflict(
                                "pipeline changed during Agent preparation",
                            ));
                        }
                        (tx, Some(prepared))
                    } else {
                        if let Some(target) = target {
                            self.check_agent_ready(
                                &tx,
                                actor,
                                &target.session,
                                &target.branch,
                                run_id,
                                &attempt_id,
                            )?;
                            crate::harness_binding::authorize_constraint_in(
                                &tx,
                                actor,
                                &target.session,
                                &target.branch,
                                &target.constraint,
                            )?;
                        }
                        (tx, None)
                    };
                    let at = now();
                    db(tx.execute("INSERT INTO pipeline_step_attempts(id,run_id,step_index,step_id,kind,state,input_sha256,started_at) VALUES(?1,?2,?3,?4,'agent','started',?5,?6)",params![attempt_id,run_id,run.next_step_index,step_id,input_digest,at]))?;
                    db(tx.execute("UPDATE pipeline_runs SET state='running_external',run_revision=run_revision+1,updated_at=?1 WHERE id=?2",params![at,run_id]))?;
                    run = run_row(&tx, run_id)?;
                    let input = if let Some(prepared) = prepared {
                        let constraint = self.note_agent_target_in(
                            &tx,
                            actor,
                            &run,
                            &attempt_id,
                            &prepared.session_id,
                            &prepared.branch_id,
                            &prepared.effective_prompt,
                        )?;
                        constraint.require_prepared(prepared.harness.as_ref())?;
                        prepared.effective_prompt
                    } else {
                        input
                    };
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
        self.note_agent_target_in(
            &tx,
            actor,
            &run,
            attempt_id,
            session_id,
            branch_id,
            effective_prompt,
        )?;
        let out = attempt_row(&tx, attempt_id)?;
        db(tx.commit())?;
        Ok(out)
    }

    fn note_agent_target_in(
        &self,
        tx: &Connection,
        actor: &PrincipalId,
        run: &PipelineRunInfo,
        attempt_id: &str,
        session_id: &str,
        branch_id: &str,
        effective_prompt: &str,
    ) -> Result<crate::harness_binding::HarnessConstraint> {
        if effective_prompt.trim().is_empty()
            || effective_prompt.len() > aw_agent_core::limits::MAX_PROMPT_BYTES
        {
            return Err(Error::Limit("invalid pipeline Agent prompt size"));
        }
        let constraint = match constraint_for_target_in(tx, actor, run, session_id, branch_id)? {
            Some(constraint) => constraint,
            None => capture_harness_target_in(tx, actor, &run.id, session_id, branch_id)?,
        };
        self.check_agent_ready(tx, actor, session_id, branch_id, &run.id, attempt_id)?;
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
        Ok(constraint)
    }

    /// A successful settlement transaction may return a failed pipeline.
    pub fn pipeline_settle_agent(
        &self,
        actor: &PrincipalId,
        run_id: &str,
        attempt_id: &str,
        output: &str,
        receipt: &PipelineAgentReceipt,
    ) -> Result<PipelineRunInfo> {
        self.finish_pipeline_agent(actor, run_id, attempt_id, Ok((output, receipt)))
    }

    /// Record a known pre-target failure or fail against a settled native Run.
    /// A targeted intent alone cannot rule out external effects (e.g. routing).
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
        self.finish_pipeline_agent(actor, run_id, attempt_id, Err(code))
    }

    fn finish_pipeline_agent(
        &self,
        actor: &PrincipalId,
        run_id: &str,
        attempt_id: &str,
        result: std::result::Result<(&str, &PipelineAgentReceipt), &str>,
    ) -> Result<PipelineRunInfo> {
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
        // Even a host error can follow a durable paid result. Never replace it
        // with a preflight receipt or settle an in-flight native Run.
        let (receipt, failure) = match agent_settlement_in(&tx, &run, &attempt, result.ok())? {
            Some(original) => (json(&original.receipt)?, original.failure.or(result.err())),
            None => {
                let (Err(code), None) = (result, attempt.receipt) else {
                    return Err(Error::Conflict(
                        "pipeline has no original admitted Agent run",
                    ));
                };
                (
                    serde_json::json!({"failure_code":code}).to_string(),
                    Some(code),
                )
            }
        };
        let at = now();
        let output = result
            .ok()
            .map(|(answer, _)| answer)
            .filter(|_| failure.is_none());
        let settled = db(tx.execute(
            "UPDATE pipeline_step_attempts
             SET state=?1,output_sha256=?2,receipt_json=?3,settled_at=?4
             WHERE id=?5 AND state='started'",
            params![
                if output.is_some() {
                    "completed"
                } else {
                    "failed"
                },
                output.map(text_sha256),
                receipt,
                at,
                attempt_id
            ],
        ))?;
        if settled != 1 {
            return Err(Error::Conflict("pipeline agent attempt already settled"));
        }
        let changed = if let Some(output) = output {
            db(tx.execute(
                "UPDATE pipeline_runs
                 SET state='admitted',current_utf8=?1,next_step_index=next_step_index+1,
                     run_revision=run_revision+1,updated_at=?2
                 WHERE id=?3 AND state='running_external' AND next_step_index=?4",
                params![output.as_bytes(), at, run_id, run.next_step_index],
            ))?
        } else {
            db(tx.execute(
                "UPDATE pipeline_runs
                 SET state='failed',failure_code=?1,run_revision=run_revision+1,updated_at=?2
                 WHERE id=?3 AND state='running_external' AND next_step_index=?4",
                params![failure, at, run_id, run.next_step_index],
            ))?
        };
        if changed != 1 {
            return Err(Error::Conflict(
                "pipeline run changed before agent settlement",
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
        finish_turn(
            store,
            actor,
            session,
            branch,
            prompt,
            answer,
            pipeline,
            pin,
            Outcome::Completed,
            false,
        )
    }

    fn finish_turn(
        store: &SessionStore,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
        prompt: &str,
        answer: &str,
        pipeline: Option<(&str, &str)>,
        pin: Option<&aw_agent_core::HarnessExecutionPin>,
        outcome: Outcome,
        lose_attachment: bool,
    ) -> (String, PipelineAgentReceipt) {
        use aw_agent_core::{
            AccountOwner, BillingOwner, ContextCheck, CredentialCustody, InvocationIdentity,
            InvocationRecord, JournalEntry, TurnAdmission, TurnJournal, TurnRecord as Turn,
            TurnStart,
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
                .validate_context(ContextCheck::Proposed {
                    identity: &identity,
                    prompt,
                    harness: pin,
                })
                .await
                .unwrap();
            let start = TurnStart {
                turn_id,
                prompt: prompt.into(),
                identity: identity.clone(),
            };
            handle
                .begin(TurnAdmission::from(start).with_harness(pin.cloned()))
                .await
                .unwrap();
            // Later model rounds retain the original admitted owner constraint.
            handle
                .validate_context(ContextCheck::Admitted {
                    turn_id,
                    identity: &identity,
                    prompt,
                    harness: pin,
                    segment: None,
                })
                .await
                .unwrap();
            handle
                .start_invocation(
                    turn_id,
                    aw_agent_core::InvocationStart::new(1, identity.clone(), None).unwrap(),
                )
                .await
                .unwrap()
                .require_commit()
                .unwrap();
            let mut meta = aw_agent_core::CompletionMeta::default();
            meta.usage.input_tokens = Some(17);
            meta.usage.output_tokens = Some(3);
            let record = InvocationRecord {
                ordinal: 1,
                identity: identity.clone(),
                tool_declarations: None,
                meta: Some(meta),
                outcome: "response_received".into(),
                usage_verified: true,
            };
            handle
                .append(
                    turn_id,
                    JournalEntry::InvocationFinished {
                        record: record.clone(),
                    },
                )
                .await
                .unwrap();
            if lose_attachment {
                // Lose the writer fence after the paid call, before attachment CAS.
                store
                    .connection()
                    .unwrap()
                    .execute(
                        "UPDATE runs SET produced_from_writer_epoch=produced_from_writer_epoch+1
                         WHERE session_id=?1 AND turn_id=?2",
                        params![session, turn_id],
                    )
                    .unwrap();
            }
            handle
                .finish(
                    Turn {
                        id: turn_id,
                        prompt: prompt.into(),
                        answer: answer.into(),
                        model: identity.model.clone(),
                        profile: identity.account_id.clone(),
                        outcome,
                        meta: None,
                        error: None,
                        actor: Some(actor.clone()),
                        tool_records: vec![],
                        invocations: vec![record],
                        context_messages: vec![],
                        needs_reconciliation: false,
                    }
                    .into(),
                )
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
                outcome: format!("{outcome:?}").to_ascii_lowercase(),
                model: identity.model,
                profile: identity.account_id,
                session_id: Some(session.into()),
                branch_id: Some(branch.into()),
                model_calls: 1,
                input_tokens: Some(17),
                output_tokens: Some(3),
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
    fn paid_non_success_never_advances_or_emits() {
        let (store, actor) = setup();
        let (session, branch) = store.create(&actor, "task", binding()).unwrap();
        let mut task = def();
        task.steps
            .retain(|step| matches!(step, PipelineStep::Agent { .. } | PipelineStep::Emit { .. }));
        let p = store.pipeline_define(&actor, task).unwrap();
        for (outcome, lose_attachment, code) in [
            (Outcome::Failed, false, "agent_failed"),
            (Outcome::Incomplete, false, "agent_incomplete"),
            (Outcome::Cancelled, false, "agent_cancelled"),
            (Outcome::Completed, false, "agent_error"),
            (Outcome::Completed, true, "agent_unattached"),
        ] {
            let run = store
                .pipeline_admit_manual(&actor, &p.pipeline_id, None, None, code, "in", None, None)
                .unwrap();
            let directive = store
                .pipeline_next_prepared(&actor, &run.id, |input, original| {
                    assert!(original.is_none());
                    Ok(PipelineAgentTarget {
                        session_id: session.id.clone(),
                        branch_id: branch.id.clone(),
                        effective_prompt: format!("rendered {input}"),
                        harness: None,
                    })
                })
                .unwrap();
            let PipelineDirective::Agent { attempt, input, .. } = directive else {
                panic!("expected Agent")
            };
            assert_eq!(input, "rendered in");
            let (_, receipt) = finish_turn(
                &store,
                &actor,
                &session.id,
                &branch.id,
                &input,
                "partial",
                Some((&run.id, &attempt.id)),
                None,
                outcome,
                lose_attachment,
            );
            let failed = if code == "agent_error" {
                store.pipeline_fail_agent(&actor, &run.id, &attempt.id, code)
            } else {
                let mut submitted = receipt.clone();
                // A presenter cannot erase the paid usage on failure.
                submitted.model_calls = 0;
                submitted.input_tokens = None;
                store.pipeline_settle_agent(&actor, &run.id, &attempt.id, "partial", &submitted)
            }
            .unwrap();
            assert_eq!(failed.state, "failed");
            assert_eq!(failed.failure_code.as_deref(), Some(code));
            assert_eq!(failed.next_step_index, 0);
            assert_eq!(failed.current, "in");
            assert!(failed.output.is_none());
            assert!(matches!(
                store.pipeline_next(&actor, &run.id).unwrap(),
                PipelineDirective::Failed { .. }
            ));
            let steps = store.pipeline_steps(&actor, &run.id).unwrap();
            assert_eq!(steps.len(), 1);
            assert_eq!(steps[0].state, "failed");
            assert!(steps[0].output_sha256.is_none());
            assert_eq!(
                steps[0].receipt,
                Some(serde_json::to_value(receipt).unwrap())
            );
        }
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
            let next = || {
                store.pipeline_next_prepared(&actor, &run.id, |input, original| {
                    assert!(original.is_none());
                    Ok(PipelineAgentTarget {
                        session_id: session.id.clone(),
                        branch_id: branch.id.clone(),
                        effective_prompt: input.into(),
                        harness: None,
                    })
                })
            };
            // A schedule has no target at admission. A blocked first target
            // must not consume its occurrence or create uncertain intent.
            let reference = crate::agent_owner::canonical_ref(
                &store.connection().unwrap(),
                crate::agent_owner::AgentKey::new(&session.id, &branch.id),
            )
            .unwrap();
            let held = store
                .agent_admission(&actor, &reference, AgentAdmission::Held, None)
                .unwrap();
            assert!(matches!(
                next(),
                Err(Error::Denied("Agent admission is held"))
            ));
            assert_eq!(
                store.pipeline_run(&actor, &run.id).unwrap().state,
                "admitted"
            );
            assert!(store
                .pipeline_steps(&actor, &run.id)
                .unwrap()
                .iter()
                .all(|s| s.kind != "agent"));
            let occurrence = store
                .schedule_settle_occurrence(&actor, &claim.occurrence.id)
                .unwrap();
            assert_eq!(occurrence.state, "admitted");
            store
                .agent_admission(&actor, &reference, AgentAdmission::Open, Some(held.rev))
                .unwrap();
            let PipelineDirective::Agent { attempt, input, .. } = next().unwrap() else {
                panic!("expected Agent")
            };
            assert!(matches!(
                next().unwrap(),
                PipelineDirective::UnknownExternal { .. }
            ));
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
    fn missing_target_constraint_blocks_external_intent() {
        let (store, actor) = setup();
        let (session, branch) = store.create(&actor, "target", binding()).unwrap();
        let mut task = def();
        task.steps
            .retain(|step| matches!(step, PipelineStep::Agent { .. } | PipelineStep::Emit { .. }));
        let p = store.pipeline_define(&actor, task).unwrap();
        let run = store
            .pipeline_admit_manual(&actor, &p.pipeline_id, None, None, "lost", "hi", None, None)
            .unwrap();
        // Model a targeted admission without its required immutable selection.
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE pipeline_runs SET session_id=?1,branch_id=?2 WHERE id=?3",
                params![session.id, branch.id, run.id],
            )
            .unwrap();
        assert!(matches!(
            store.pipeline_next(&actor, &run.id),
            Err(Error::Storage(_))
        ));
        assert!(store.pipeline_steps(&actor, &run.id).unwrap().is_empty());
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
        assert!(store
            .pipeline_fail_agent(&a, &run.id, &attempt.id, "agent_error")
            .is_err());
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
    fn harness_pipeline_constraints_survive_reopen_and_new_defaults() {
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
        let (exact_run, prior_receipt) = finish_original_turn(
            &store,
            &actor,
            &session.id,
            &branch.id,
            "exact old Turn",
            "done",
            None,
            Some(&pin),
        );
        let (old_session, old_branch) = store.create(&actor, "unbound", binding()).unwrap();
        let (prior_unbound_run, _) = finish_original_turn(
            &store,
            &actor,
            &old_session.id,
            &old_branch.id,
            "unbound old Turn",
            "done",
            None,
            None,
        );
        drop(store);
        let store = SessionStore::open(&temp.0).unwrap();
        {
            let c = store.connection().unwrap();
            assert_eq!(
                constraint_from_run_in(&c, &exact_run).unwrap(),
                HarnessConstraint::Exact(pin.clone())
            );
            assert_eq!(
                constraint_from_run_in(&c, &prior_unbound_run).unwrap(),
                HarnessConstraint::Unbound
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
        // A prior result for this exact Agent is not an admitted run for this step.
        assert!(store
            .pipeline_settle_agent(&actor, &run.id, &attempt.id, "done", &prior_receipt)
            .is_err());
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
            constraint_from_run_in(&store.connection().unwrap(), &prior_unbound_run).unwrap(),
            HarnessConstraint::Unbound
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
