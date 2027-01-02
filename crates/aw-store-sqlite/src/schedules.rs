use super::*;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

const MAX_SCHEDULES_PER_USER: i64 = 1024;
const MAX_OCCURRENCES_PER_SCHEDULE: i64 = 100_000;
const MAX_DUE_SCAN: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleOverlapPolicy {
    Skip,
    Serial,
}

impl ScheduleOverlapPolicy {
    fn as_str(self) -> &'static str {
        match self {
            Self::Skip => "skip",
            Self::Serial => "serial",
        }
    }

    fn parse(value: &str) -> Result<Self> {
        match value {
            "skip" => Ok(Self::Skip),
            "serial" => Ok(Self::Serial),
            _ => Err(Error::Storage("invalid stored schedule overlap policy")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineScheduleInfo {
    pub id: String,
    pub name: String,
    pub pipeline_id: String,
    pub revision_id: String,
    pub binding_id: String,
    pub input: String,
    pub interval_seconds: u64,
    pub overlap_policy: ScheduleOverlapPolicy,
    pub state: String,
    pub generation: u64,
    pub next_due_at: i64,
    pub next_occurrence_no: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_subject: Option<String>,
}

/// Actor-scoped inventory without pipeline inputs or claim credentials.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduleSummary {
    scope: store_scope::StoreScope,
    actor: PrincipalId,
    pub id: String,
    pub generation: u64,
    pub overlap_policy: ScheduleOverlapPolicy,
    pub name: String,
    pub pipeline: String,
    pub binding: String,
    pub interval_seconds: u64,
    pub next_due_at: i64,
    pub paused: bool,
    pub last_state: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineScheduleOccurrenceInfo {
    pub id: String,
    pub schedule_id: String,
    pub occurrence_no: u64,
    pub due_at: i64,
    pub state: String,
    pub claim_generation: u64,
    pub claimed_by: String,
    pub request_id: String,
    pub pipeline_run_id: Option<String>,
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_status: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipelineScheduleClaim {
    pub schedule: PipelineScheduleInfo,
    pub occurrence: PipelineScheduleOccurrenceInfo,
}

/// One explicit driver handoff. Reading an admitted run is not a dispatch claim.
#[derive(Debug, PartialEq, Eq)]
pub struct ScheduleRunDue {
    scope: store_scope::StoreScope,
    process_id: String,
    actor: PrincipalId,
    schedule_id: String,
    occurrence_id: String,
    claimed_by: String,
    claim_generation: u64,
    run_id: String,
    binding_revision: u64,
}

impl ScheduleRunDue {
    pub fn run_id(&self) -> &str {
        &self.run_id
    }

    // The exclusive driver may be recovering a previous claimant. Pin both;
    // neither a replacement owner nor a linked principal inherits this handoff.
    pub(super) fn require_current(
        &self,
        store: &SessionStore,
        c: &Connection,
        actor: &PrincipalId,
    ) -> Result<()> {
        if actor != &self.actor || store.trusted_local_direct() {
            return Err(Error::Denied("schedule run-due claimant changed"));
        }
        let driver = store.coordinated_process()?;
        let current = run_due_candidate(
            c,
            actor,
            &driver.process_id,
            DueCheck::Advance(&self.occurrence_id),
        )?;
        if current.as_ref() != Some(self) {
            return Err(Error::Conflict("schedule run-due handoff changed"));
        }
        Ok(())
    }
}

// Only the returning driver can park its handoff. A lost owner, a hold and a
// cancelled preparation can all leave the same bare 'admitted' pipeline row.
const PRE_INTENT_LIMIT: &str = "limit before first Agent intent";

enum DueCheck<'a> {
    First(&'a str),
    Advance(&'a str),
    Park(&'a str),
    Resume { visited: &'a str },
    Expired(&'a str),
}

enum IntervalDriver<'a> {
    Claim {
        exclusive: bool,
    },
    RunDue {
        parked: Option<&'a ScheduleRunDue>,
        visited: &'a str,
    },
}

fn run_due_candidate(
    c: &Connection,
    actor: &PrincipalId,
    process_id: &str,
    check: DueCheck<'_>,
) -> Result<Option<ScheduleRunDue>> {
    let Some(user) = user_for_principal(c, actor)? else {
        return Ok(None);
    };
    let scope = store_scope::StoreScope::load(c)?;
    let first = matches!(check, DueCheck::First(_));
    let advancing = matches!(check, DueCheck::Advance(_));
    let visited = match check {
        DueCheck::Resume { visited } => visited,
        _ => "[]",
    };
    let (occurrence, reason, expired) = match check {
        DueCheck::First(id) => (Some(id), None, Some(false)),
        // The live pipeline writer checks the deadline and owns expiry.
        DueCheck::Advance(id) => (Some(id), None, None),
        // Preparation can run past the deadline. Retain proof of the
        // returned limit for expiry, never as permission to resume late.
        DueCheck::Park(id) => (Some(id), None, None),
        DueCheck::Resume { .. } => (None, Some(PRE_INTENT_LIMIT), Some(false)),
        DueCheck::Expired(id) => (Some(id), Some(PRE_INTENT_LIMIT), Some(true)),
    };
    // Recheck the immutable request and current task authority by ID, not name.
    // Only a live handoff can advance past its settled Agents. Parking and
    // recovery require the stricter deterministic prefix, with no target.
    db(c.query_row(
        "SELECT o.id,r.id,b.revision,s.id,o.claimed_by,o.claim_generation FROM pipeline_runs r
         JOIN pipeline_schedule_occurrences o ON o.pipeline_run_id=r.id
         JOIN pipeline_schedules s ON s.id=o.schedule_id
         JOIN local_process_incarnations i ON i.process_id=o.claimed_by
         JOIN pipeline_bindings b ON b.id=s.binding_id
         JOIN pipelines p ON p.id=s.pipeline_id
         JOIN pipeline_revisions v ON v.revision_id=s.revision_id AND v.pipeline_id=p.id
         WHERE r.actor_user_id=?1 AND s.actor_user_id=?1 AND p.owner_user_id=?1
           AND i.store_id=?2 AND i.store_generation=?3
           AND (i.process_id=?9 OR i.state IN ('stopped','fenced'))
           AND s.id NOT IN (SELECT value FROM json_each(?10))
           AND (?4 IS NULL OR o.id=?4) AND o.reason IS ?5 AND o.state='admitted'
           AND s.state='active' AND s.generation=o.claim_generation
           AND p.status='active' AND b.status='active' AND b.mode='task'
           AND b.scope_kind='user' AND b.scope_user_id=?1
           AND b.pipeline_id=s.pipeline_id AND b.revision_id=s.revision_id
           AND r.pipeline_id=s.pipeline_id AND r.revision_id=s.revision_id
           AND r.binding_id=s.binding_id AND r.input_utf8=s.input_utf8
           AND r.request_id=o.request_id AND o.request_id='sched:'||s.id||':'||o.occurrence_no
           AND r.state='admitted' AND r.failure_code IS NULL
           AND (?8 IS NULL OR (r.deadline_at<?6)=?8)
           AND (r.next_step_index<>0 OR r.current_utf8=r.input_utf8)
           AND r.session_id IS NULL AND r.branch_id IS NULL AND r.output_utf8 IS NULL
           AND NOT EXISTS (SELECT 1 FROM pipeline_approvals WHERE run_id=r.id)
           AND NOT EXISTS (SELECT 1 FROM pipeline_step_attempts a WHERE a.run_id=r.id
               AND (a.state<>'completed' OR a.step_index>=r.next_step_index
                    OR (NOT ?11 AND (a.kind NOT IN ('check','transform') OR a.agent_session_id IS NOT NULL))))
           AND r.next_step_index=(SELECT count(*) FROM pipeline_step_attempts WHERE run_id=r.id)
           AND (?11 OR (
               r.run_revision=r.next_step_index+1
               AND NOT EXISTS (SELECT 1 FROM pipeline_harness_constraints WHERE pipeline_run_id=r.id)
               AND CASE WHEN ?7 THEN r.next_step_index=0
                        ELSE json_extract(v.definition_json,'$.steps['||r.next_step_index||'].kind')='agent' END
           ))
         ORDER BY o.updated_at,o.id LIMIT 1",
        params![
            user,
            scope.id().as_str(),
            scope.restore_generation(),
            occurrence,
            reason,
            now(),
            first,
            expired,
            process_id,
            visited,
            advancing
        ],
        |row| {
            Ok(ScheduleRunDue {
                scope: scope.clone(),
                process_id: process_id.to_owned(),
                actor: actor.clone(),
                occurrence_id: row.get(0)?,
                run_id: row.get(1)?,
                binding_revision: row.get(2)?,
                schedule_id: row.get(3)?,
                claimed_by: row.get(4)?,
                claim_generation: row.get(5)?,
            })
        },
    )
    .optional())
}

fn validate_schedule_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > 128
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err(Error::Config(
            "schedule names must be portable 1..128 byte labels".into(),
        ));
    }
    Ok(())
}

// Both CLI and reviewed changes use the same exact-ID transition. Claims can
// advance the due time without changing the rule's configuration generation.
fn write_schedule_state(
    c: &Connection,
    user: &str,
    id: &str,
    generation: u64,
    due: i64,
    paused: bool,
) -> Result<()> {
    let state = if paused { "paused" } else { "active" };
    // Resume keeps a future deadline, but never backfills a missed interval.
    let changed = db(c.execute(
        "UPDATE pipeline_schedules
         SET state=?1, generation=generation+1, updated_at=?2,
             next_due_at=CASE WHEN ?1='active' AND next_due_at<=?2
                              THEN ?2 + interval_seconds * 1000000 ELSE next_due_at END
         WHERE id=?3 AND actor_user_id=?4 AND generation=?5 AND next_due_at=?6 AND state<>?1",
        params![state, now(), id, user, generation, due],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict(
            "schedule changed; refresh and review again",
        ));
    }
    Ok(())
}

fn advance_interval_due(current_due: i64, interval_seconds: u64, at: i64) -> i64 {
    let interval = (interval_seconds as i64).saturating_mul(1_000_000);
    let nominal = current_due.saturating_add(interval);
    if nominal <= at {
        at.saturating_add(interval)
    } else {
        nominal
    }
}

fn validate_client_id(client: &str) -> Result<()> {
    if client.is_empty()
        || client.len() > 128
        || !client
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
    {
        return Err(Error::Config("invalid schedule claim client ID".into()));
    }
    Ok(())
}

fn schedule_row(c: &Connection, user: &str, selector: &str) -> Result<PipelineScheduleInfo> {
    let row: Option<(
        String,
        String,
        String,
        String,
        String,
        Vec<u8>,
        i64,
        String,
        String,
        i64,
        i64,
        i64,
    )> = db(c
        .query_row(
            // A legal display name can shadow the exact ID selected by the driver.
            "SELECT id,name,pipeline_id,revision_id,binding_id,input_utf8,interval_seconds,
                    overlap_policy,state,generation,next_due_at,next_occurrence_no
             FROM pipeline_schedules WHERE actor_user_id=?1 AND (id=?2 OR name=?2)
             ORDER BY id=?2 DESC LIMIT 1",
            params![user, selector],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                    r.get(11)?,
                ))
            },
        )
        .optional())?;
    let Some((
        id,
        name,
        pipeline_id,
        revision_id,
        binding_id,
        input,
        interval_seconds,
        overlap_policy,
        state,
        generation,
        next_due_at,
        next_occurrence_no,
    )) = row
    else {
        return Err(Error::Denied("schedule unavailable or not permitted"));
    };
    let input = String::from_utf8(input)
        .map_err(|_| Error::Storage("stored schedule input is not UTF-8"))?;
    let route: Option<String> = db(c
        .query_row(
            "SELECT agent_ref FROM pipeline_schedule_event_routes WHERE schedule_id=?1",
            [&id],
            |r| r.get(0),
        )
        .optional())?;
    let event_subject = route
        .map(|agent| {
            aw_control::events::EventSubject::from_resource_ref(&agent, &id)
                .map(|subject| subject.as_str().to_owned())
                .map_err(|_| Error::Storage("invalid schedule Event route"))
        })
        .transpose()?;
    Ok(PipelineScheduleInfo {
        id,
        name,
        pipeline_id,
        revision_id,
        binding_id,
        input,
        interval_seconds: interval_seconds as u64,
        overlap_policy: ScheduleOverlapPolicy::parse(&overlap_policy)?,
        state,
        generation: generation as u64,
        next_due_at,
        next_occurrence_no: next_occurrence_no as u64,
        event_subject,
    })
}

fn occurrence_row(c: &Connection, id: &str) -> Result<PipelineScheduleOccurrenceInfo> {
    let row: Option<(String, i64, i64, String, i64, String, String, Option<String>, Option<String>)> =
        db(c
            .query_row(
                "SELECT schedule_id,occurrence_no,due_at,state,claim_generation,claimed_by,                 request_id,pipeline_run_id,reason                  FROM pipeline_schedule_occurrences WHERE id=?1",
                [id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                    ))
                },
            )
            .optional())?;
    let Some((
        schedule_id,
        occurrence_no,
        due_at,
        state,
        claim_generation,
        claimed_by,
        request_id,
        pipeline_run_id,
        reason,
    )) = row
    else {
        return Err(Error::Denied("schedule occurrence unavailable"));
    };
    Ok(PipelineScheduleOccurrenceInfo {
        id: id.to_owned(),
        schedule_id,
        occurrence_no: occurrence_no as u64,
        due_at,
        state,
        claim_generation: claim_generation as u64,
        claimed_by,
        request_id,
        pipeline_run_id,
        reason,
        event_status: db(c
            .query_row(
                "SELECT status FROM pipeline_schedule_event_facts WHERE occurrence_id=?1",
                [id],
                |r| r.get(0),
            )
            .optional())?,
    })
}

fn stable_actor_user(c: &Connection, actor: &PrincipalId) -> Result<String> {
    ensure_user_for_principal(c, actor)
}

// Follow the exact journaled first Turn back to its occurrence. An attempted
// target, a matching prompt or an Event delivery is not evidence of execution.
pub(super) fn started_session(c: &Connection, actor: &PrincipalId, session: &str) -> Result<bool> {
    let owner: Option<String> = db(c
        .query_row(
            "SELECT s.actor_user_id FROM runs r
             JOIN pipeline_step_attempts a ON a.native_run_id=r.id
             JOIN pipeline_schedule_occurrences o ON o.pipeline_run_id=a.run_id
             JOIN pipeline_schedules s ON s.id=o.schedule_id
             WHERE r.session_id=?1 AND r.turn_id=1 AND a.kind='agent'
               AND a.agent_session_id=r.session_id AND a.agent_branch_id=r.branch_id",
            [session],
            |row| row.get(0),
        )
        .optional())?;
    Ok(owner.is_some() && owner == user_for_principal(c, actor)?)
}

fn claimant_process_live(c: &Connection, claimant: &str, at: i64) -> Result<Option<bool>> {
    let row: Option<(u64, String, Option<i64>)> = db(c
        .query_row(
            "SELECT store_generation,state,lease_expires_at FROM local_process_incarnations WHERE process_id=?1",
            [claimant],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional())?;
    let Some((generation, state, expires_at)) = row else {
        return Ok(None);
    };
    let current_generation: String = db(c.query_row(
        "SELECT value FROM store_meta WHERE key='restore_generation'",
        [],
        |r| r.get(0),
    ))?;
    let current_generation = current_generation
        .parse::<u64>()
        .map_err(|_| Error::Storage("invalid restore generation"))?;
    Ok(Some(
        generation == current_generation
            && state == "active"
            && expires_at.is_none_or(|expires| expires > at),
    ))
}

fn claim_recoverable(
    c: &Connection,
    claimed_by: &str,
    current_client: &str,
    at: i64,
    owner_may_recover_unknown: bool,
) -> Result<bool> {
    if claimed_by == current_client {
        return Ok(true);
    }
    match claimant_process_live(c, claimed_by, at)? {
        Some(live) => Ok(!live),
        None => Ok(owner_may_recover_unknown),
    }
}

fn schedule_has_active_occurrence(
    c: &Connection,
    schedule_id: &str,
    owner: Option<(&PrincipalId, &str)>,
) -> Result<bool> {
    let row: Option<(String, String, Option<String>, bool)> = db(c
        .query_row(
            "SELECT id,state,pipeline_run_id,reason IS ?2 FROM pipeline_schedule_occurrences
             WHERE schedule_id=?1 AND state IN ('claimed','admitted') ORDER BY occurrence_no DESC LIMIT 1",
            params![schedule_id, PRE_INTENT_LIMIT],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional())?;
    let Some((occurrence_id, state, run_id, parked)) = row else {
        return Ok(false);
    };
    if state == "claimed" {
        return Ok(true);
    }
    let Some(run_id) = run_id else {
        return Ok(true);
    };
    if let (true, Some((actor, client))) = (parked, owner) {
        // Prove the same pre-intent boundary under this writer. Never advance
        // the pipeline to probe expiry or use the caller's cadence clock.
        let expired = run_due_candidate(c, actor, client, DueCheck::Expired(&occurrence_id))?;
        if let Some(due) = expired {
            crate::pipelines::expire_run_in(c, due.run_id(), now())?;
        }
    }
    let run_state: Option<String> = db(c
        .query_row(
            "SELECT state FROM pipeline_runs WHERE id=?1",
            [run_id],
            |r| r.get(0),
        )
        .optional())?;
    match run_state.as_deref() {
        Some("admitted" | "running_external" | "waiting_approval") => Ok(true),
        Some("completed") => {
            db(c.execute(
                "UPDATE pipeline_schedule_occurrences SET state='completed',updated_at=?1 WHERE id=?2 AND state='admitted'",
                params![now(), occurrence_id],
            ))?;
            Ok(false)
        }
        Some("failed" | "cancelled") => {
            db(c.execute(
                "UPDATE pipeline_schedule_occurrences SET state='failed',reason=?1,updated_at=?2 WHERE id=?3 AND state='admitted'",
                params![run_state, now(), occurrence_id],
            ))?;
            Ok(false)
        }
        _ => Ok(true),
    }
}

// Bind recurring publication to the selected Agent and its exact current authority.
fn schedule_event_authority(
    c: &Connection,
    actor: &PrincipalId,
    agent_ref: &str,
) -> Result<([u8; 32], u64, u64)> {
    let (session, branch) = agent_owner::key_for_ref(c, agent_ref)?;
    let key = agent_owner::AgentKey::new(&session, &branch);
    if agent_owner::canonical_ref(c, key)? != agent_ref
        || agent_owner::lifecycle(c, key)?.0 != "open"
    {
        return Err(Error::Denied(
            "schedule requires an open canonical Event Agent",
        ));
    }
    let permission =
        agent_owner::authorize_permission(c, actor, key, agent_owner::AgentPermission::Control)?;
    let generation = store_scope::StoreScope::load(c)?.restore_generation();
    let writer = workspace_writer::require_workspace_writer_for_session(c, &session)?.writer_epoch;
    Ok((permission.access_generation, generation, writer))
}

fn emit_occurrence(
    c: &Connection,
    actor: &PrincipalId,
    schedule: &PipelineScheduleInfo,
    occurrence: &str,
    skipped: bool,
) -> Result<bool> {
    let Some(subject) = &schedule.event_subject else {
        return Ok(false);
    };
    let event = aw_control::events::EventSubject::parse(subject)
        .map_err(|_| Error::Storage("invalid schedule Event"))?;
    let saved: ([u8;32],u64,u64) = db(c.query_row(
        "SELECT access_generation,restore_generation,writer_epoch FROM pipeline_schedule_event_routes WHERE schedule_id=?1", [&schedule.id], |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))
    ))?;
    let allowed = match schedule_event_authority(c, actor, event.source_ref()) {
        Ok(current) => current == saved,
        Err(Error::Denied(_) | Error::Conflict(_)) => false,
        Err(error) => return Err(error),
    };
    let status = if allowed {
        let data = serde_json::json!({"occurrence":schedule.next_occurrence_no.to_string(),"skipped":skipped});
        event_source::emit_from(
            c,
            event.source_ref(),
            actor.into(),
            &[event_source::SystemEvent {
                name: event.event_name(),
                data: Some(&data),
            }],
        )?
        .ok_or(Error::Storage("schedule Event owner unavailable"))?;
        "published"
    } else {
        "withheld"
    };
    db(c.execute(
        "INSERT INTO pipeline_schedule_event_facts(occurrence_id,status) VALUES(?1,?2)",
        params![occurrence, status],
    ))?;
    Ok(allowed)
}

impl SessionStore {
    pub fn schedule_define(
        &self,
        actor: &PrincipalId,
        name: &str,
        binding_id: &str,
        input: &str,
        interval_seconds: u64,
        overlap_policy: ScheduleOverlapPolicy,
        delay_seconds: u64,
    ) -> Result<PipelineScheduleInfo> {
        self.schedule_define_with_events(
            actor,
            name,
            binding_id,
            input,
            interval_seconds,
            overlap_policy,
            delay_seconds,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn schedule_define_with_events(
        &self,
        actor: &PrincipalId,
        name: &str,
        binding_id: &str,
        input: &str,
        interval_seconds: u64,
        overlap_policy: ScheduleOverlapPolicy,
        delay_seconds: u64,
        event_agent: Option<&str>,
    ) -> Result<PipelineScheduleInfo> {
        validate_schedule_name(name)?;
        if !(60..=2_592_000).contains(&interval_seconds) {
            return Err(Error::Config(
                "schedule interval_seconds must be 60..=2592000".into(),
            ));
        }
        if delay_seconds > 2_592_000 {
            return Err(Error::Config(
                "schedule delay_seconds must be 0..=2592000".into(),
            ));
        }

        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = stable_actor_user(&tx, actor)?;
        let row: Option<(String, String, String, Option<String>, String, String, String)> = db(tx
            .query_row(
                "SELECT b.pipeline_id,b.revision_id,b.scope_kind,b.scope_user_id,b.mode,b.status,                 p.owner_user_id                  FROM pipeline_bindings b JOIN pipelines p ON p.id=b.pipeline_id WHERE b.id=?1",
                [binding_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .optional())?;
        let Some((pipeline_id, revision_id, scope_kind, scope_user_id, mode, status, owner)) = row
        else {
            return Err(Error::Denied("pipeline binding unavailable"));
        };
        if owner != user
            || scope_kind != "user"
            || scope_user_id.as_deref() != Some(user.as_str())
            || mode != "task"
            || status != "active"
        {
            return Err(Error::Denied(
                "schedule requires an active caller-owned user-scoped task binding",
            ));
        }

        let definition_json: String = db(tx.query_row(
            "SELECT definition_json FROM pipeline_revisions WHERE revision_id=?1 AND pipeline_id=?2",
            params![revision_id, pipeline_id],
            |r| r.get(0),
        ))?;
        let definition: aw_pipeline::PipelineDefinition = serde_json::from_str(&definition_json)
            .map_err(|_| Error::Storage("stored pipeline definition is invalid"))?;
        if input.len() > definition.limits.max_input_bytes as usize {
            return Err(Error::Limit(
                "schedule input exceeds pipeline revision limit",
            ));
        }

        let count: i64 = db(tx.query_row(
            "SELECT count(*) FROM pipeline_schedules WHERE actor_user_id=?1",
            [user.as_str()],
            |r| r.get(0),
        ))?;
        if count >= MAX_SCHEDULES_PER_USER {
            return Err(Error::Limit("schedule retention limit reached"));
        }

        let id = id("sched")?;
        let at = now();
        let next_due_at = at.saturating_add((delay_seconds as i64).saturating_mul(1_000_000));
        db(tx.execute(
            "INSERT INTO pipeline_schedules(             id,actor_user_id,name,pipeline_id,revision_id,binding_id,input_utf8,interval_seconds,             overlap_policy,state,generation,next_due_at,next_occurrence_no,created_at,updated_at)             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'active',1,?10,1,?11,?11)",
            params![
                id,
                user,
                name,
                pipeline_id,
                revision_id,
                binding_id,
                input.as_bytes(),
                interval_seconds as i64,
                overlap_policy.as_str(),
                next_due_at,
                at
            ],
        ))?;
        if let Some(agent) = event_agent {
            let (access, restore, writer) = schedule_event_authority(&tx, actor, agent)?;
            db(tx.execute("INSERT INTO pipeline_schedule_event_routes(schedule_id,agent_ref,access_generation,restore_generation,writer_epoch) VALUES(?1,?2,?3,?4,?5)",params![id,agent,access,restore,writer]))?;
        }
        let out = schedule_row(&tx, &stable_actor_user(&tx, actor)?, &id)?;
        db(tx.commit())?;
        Ok(out)
    }

    /// Browsing must not provision a user, claim an occurrence or start a run.
    pub fn schedule_summaries(&self, actor: &PrincipalId) -> Result<Vec<ScheduleSummary>> {
        let c = self.connection()?;
        let Some(user) = user_for_principal(&c, actor)? else {
            return Ok(Vec::new());
        };
        let scope = store_scope::StoreScope::load(&c)?;
        let mut query = db(c.prepare(
            "SELECT s.name,s.binding_id,s.interval_seconds,s.next_due_at,s.state='paused',
                    (SELECT o.state FROM pipeline_schedule_occurrences o
                     WHERE o.schedule_id=s.id ORDER BY o.occurrence_no DESC LIMIT 1),
                    s.pipeline_id,s.id,s.generation,s.overlap_policy='skip'
             FROM pipeline_schedules s WHERE s.actor_user_id=?1
             ORDER BY s.next_due_at,s.id LIMIT ?2",
        ))?;
        let rows = db(query.query_map(params![user, MAX_SCHEDULES_PER_USER], |r| {
            Ok(ScheduleSummary {
                scope: scope.clone(),
                actor: actor.clone(),
                name: r.get(0)?,
                binding: r.get(1)?,
                interval_seconds: r.get(2)?,
                next_due_at: r.get(3)?,
                paused: r.get(4)?,
                last_state: r.get(5)?,
                pipeline: r.get(6)?,
                id: r.get(7)?,
                generation: r.get(8)?,
                overlap_policy: if r.get::<_, bool>(9)? {
                    ScheduleOverlapPolicy::Skip
                } else {
                    ScheduleOverlapPolicy::Serial
                },
            })
        }))?;
        db(rows.collect())
    }

    pub fn schedules(&self, actor: &PrincipalId) -> Result<Vec<PipelineScheduleInfo>> {
        let c = self.connection()?;
        let user = stable_actor_user(&c, actor)?;
        let mut q = db(c.prepare(
            "SELECT id FROM pipeline_schedules WHERE actor_user_id=?1 ORDER BY created_at,id LIMIT 1024",
        ))?;
        let ids = db(q.query_map([user.as_str()], |r| r.get::<_, String>(0)))?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| Error::Storage("cannot read schedules"))?;
        ids.into_iter()
            .map(|id| schedule_row(&c, &user, &id))
            .collect()
    }

    pub fn schedule(&self, actor: &PrincipalId, selector: &str) -> Result<PipelineScheduleInfo> {
        let c = self.connection()?;
        let user = stable_actor_user(&c, actor)?;
        schedule_row(&c, &user, selector)
    }

    /// Apply a reviewed inventory action without resolving aliases, provisioning
    /// a user, or loading the pipeline input. Recheck authority under the lock.
    pub fn schedule_set_paused_reviewed(
        &self,
        actor: &PrincipalId,
        expected: &ScheduleSummary,
        paused: bool,
    ) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if actor != &expected.actor || store_scope::StoreScope::load(&tx)? != expected.scope {
            return Err(Error::Denied("schedule authority changed"));
        }
        let user = user_for_principal(&tx, actor)?.ok_or(Error::Denied("schedule unavailable"))?;
        write_schedule_state(
            &tx,
            &user,
            &expected.id,
            expected.generation,
            expected.next_due_at,
            paused,
        )?;
        db(tx.commit())
    }

    pub fn schedule_set_paused(
        &self,
        actor: &PrincipalId,
        selector: &str,
        expected_generation: u64,
        paused: bool,
    ) -> Result<PipelineScheduleInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = stable_actor_user(&tx, actor)?;
        let current = schedule_row(&tx, &user, selector)?;
        if current.generation != expected_generation {
            return Err(Error::Conflict("schedule generation changed"));
        }
        let already_requested =
            (paused && current.state == "paused") || (!paused && current.state == "active");
        if already_requested {
            db(tx.commit())?;
            return Ok(current);
        }
        write_schedule_state(
            &tx,
            &user,
            &current.id,
            expected_generation,
            current.next_due_at,
            paused,
        )?;
        let out = schedule_row(&tx, &stable_actor_user(&tx, actor)?, &current.id)?;
        db(tx.commit())?;
        Ok(out)
    }

    pub fn schedule_occurrences(
        &self,
        actor: &PrincipalId,
        selector: &str,
    ) -> Result<Vec<PipelineScheduleOccurrenceInfo>> {
        let c = self.connection()?;
        let user = stable_actor_user(&c, actor)?;
        let schedule = schedule_row(&c, &user, selector)?;
        let mut q = db(c.prepare(
            "SELECT id FROM pipeline_schedule_occurrences WHERE schedule_id=?1              ORDER BY occurrence_no DESC LIMIT 1024",
        ))?;
        let ids = db(q.query_map([schedule.id], |r| r.get::<_, String>(0)))?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| Error::Storage("cannot read schedule occurrences"))?;
        ids.into_iter().map(|id| occurrence_row(&c, &id)).collect()
    }

    pub fn schedule_claim_due(
        &self,
        actor: &PrincipalId,
        client_id: &str,
        at: i64,
    ) -> Result<Option<PipelineScheduleClaim>> {
        validate_client_id(client_id)?;
        let process = self.process_identity()?;
        if let Some(process) = process.as_ref() {
            if process.process_id != client_id {
                return Err(Error::Denied(
                    "persistent schedule claims must use the store process identity",
                ));
            }
        }
        let exclusive = process.is_some() && !self.trusted_local_direct();
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let driver = IntervalDriver::Claim { exclusive };
        let (claim, published) = Self::claim_interval_in(&tx, actor, client_id, at, driver)?;
        db(tx.commit())?;
        if published {
            self.signal_event_wake();
        }
        Ok(claim)
    }

    fn claim_interval_in(
        tx: &Connection,
        actor: &PrincipalId,
        client_id: &str,
        at: i64,
        driver: IntervalDriver<'_>,
    ) -> Result<(Option<PipelineScheduleClaim>, bool)> {
        let user = stable_actor_user(tx, actor)?;
        let (exclusive, parked, owner, visited) = match driver {
            IntervalDriver::Claim { exclusive } => (exclusive, None, None, "[]"),
            IntervalDriver::RunDue { parked, visited } => {
                (true, parked, Some((actor, client_id)), visited)
            }
        };

        // A claim is persisted before pipeline admission. If that process dies,
        // the next valid process must reconcile the same occurrence rather than
        // deadlocking serial schedules or manufacturing later skips forever.
        let mut claimed = db(tx.prepare(
            "SELECT o.id FROM pipeline_schedule_occurrences o
             JOIN pipeline_schedules s ON s.id=o.schedule_id
             WHERE s.actor_user_id=?1 AND s.state='active' AND o.state='claimed'
               AND s.id NOT IN (SELECT value FROM json_each(?2))
               AND (?3 IS NULL OR (s.generation=o.claim_generation AND EXISTS (
                   SELECT 1 FROM local_process_incarnations i
                   JOIN local_process_incarnations d ON d.process_id=?3
                   WHERE i.process_id=o.claimed_by AND i.store_id=d.store_id
                     AND i.store_generation=d.store_generation
                     AND (i.process_id=d.process_id OR i.state IN ('stopped','fenced'))
               )))
             ORDER BY o.due_at,o.occurrence_no LIMIT 64",
        ))?;
        let driver = owner.map(|(_, client)| client);
        let claimed_ids =
            db(claimed.query_map(params![user, visited, driver], |r| r.get::<_, String>(0)))?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|_| Error::Storage("cannot scan claimed schedule occurrences"))?;
        drop(claimed);
        for occurrence_id in claimed_ids {
            let occurrence = occurrence_row(tx, &occurrence_id)?;
            if owner.is_some()
                || claim_recoverable(tx, &occurrence.claimed_by, client_id, at, exclusive)?
            {
                let schedule = schedule_row(tx, &user, &occurrence.schedule_id)?;
                let claim = PipelineScheduleClaim {
                    schedule,
                    occurrence,
                };
                return Ok((Some(claim), false));
            }
        }

        // A limit puts the run behind independent intervals already due when
        // it parked. Never advance its own cadence while resuming it.
        let mut q = db(tx.prepare(
            "SELECT s.id FROM pipeline_schedules s
             LEFT JOIN pipeline_schedule_occurrences o ON o.id=?3
             WHERE s.actor_user_id=?1 AND s.state='active' AND s.next_due_at<=?2
               AND s.id NOT IN (SELECT value FROM json_each(?4))
               AND (o.id IS NULL OR (s.id<>o.schedule_id AND s.next_due_at<=o.updated_at))
             ORDER BY s.next_due_at,s.id LIMIT 64",
        ))?;
        let marker = parked.map(|due| due.occurrence_id.as_str());
        let ids = db(q.query_map(params![user, at, marker, visited], |r| {
            r.get::<_, String>(0)
        }))?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| Error::Storage("cannot scan due schedules"))?;
        drop(q);

        let mut published = false;
        for schedule_id in ids.into_iter().take(MAX_DUE_SCAN) {
            let schedule = schedule_row(tx, &user, &schedule_id)?;
            let active = schedule_has_active_occurrence(tx, &schedule.id, owner)?;
            let occurrence_no = schedule.next_occurrence_no;
            let request_id = format!("sched:{}:{}", schedule.id, occurrence_no);
            let occurrence_id = id("socc")?;
            let updated = now();
            let next_due_at =
                advance_interval_due(schedule.next_due_at, schedule.interval_seconds, at);

            if active {
                if schedule.overlap_policy == ScheduleOverlapPolicy::Serial {
                    continue;
                }
                let count: i64 = db(tx.query_row(
                    "SELECT count(*) FROM pipeline_schedule_occurrences WHERE schedule_id=?1",
                    [schedule.id.as_str()],
                    |r| r.get(0),
                ))?;
                if count >= MAX_OCCURRENCES_PER_SCHEDULE {
                    return Err(Error::Limit("schedule occurrence retention limit reached"));
                }
                db(tx.execute(
                    "INSERT INTO pipeline_schedule_occurrences(                     id,schedule_id,occurrence_no,due_at,state,claim_generation,claimed_by,                     request_id,reason,created_at,updated_at)                     VALUES(?1,?2,?3,?4,'skipped',?5,?6,?7,'overlap policy skip',?8,?8)",
                    params![
                        occurrence_id,
                        schedule.id,
                        occurrence_no as i64,
                        schedule.next_due_at,
                        schedule.generation as i64,
                        client_id,
                        request_id,
                        updated
                    ],
                ))?;
                db(tx.execute(
                    "UPDATE pipeline_schedules SET next_due_at=?1,                     next_occurrence_no=next_occurrence_no+1,updated_at=?2 WHERE id=?3",
                    params![next_due_at, updated, schedule.id],
                ))?;
                published |= emit_occurrence(tx, actor, &schedule, &occurrence_id, true)?;
                continue;
            }

            let count: i64 = db(tx.query_row(
                "SELECT count(*) FROM pipeline_schedule_occurrences WHERE schedule_id=?1",
                [schedule.id.as_str()],
                |r| r.get(0),
            ))?;
            if count >= MAX_OCCURRENCES_PER_SCHEDULE {
                return Err(Error::Limit("schedule occurrence retention limit reached"));
            }
            db(tx.execute(
                "INSERT INTO pipeline_schedule_occurrences(                 id,schedule_id,occurrence_no,due_at,state,claim_generation,claimed_by,                 request_id,created_at,updated_at)                 VALUES(?1,?2,?3,?4,'claimed',?5,?6,?7,?8,?8)",
                params![
                    occurrence_id,
                    schedule.id,
                    occurrence_no as i64,
                    schedule.next_due_at,
                    schedule.generation as i64,
                    client_id,
                    request_id,
                    updated
                ],
            ))?;
            db(tx.execute(
                "UPDATE pipeline_schedules SET next_due_at=?1,                 next_occurrence_no=next_occurrence_no+1,updated_at=?2 WHERE id=?3",
                params![next_due_at, updated, schedule.id],
            ))?;
            published |= emit_occurrence(tx, actor, &schedule, &occurrence_id, false)?;
            let claim = PipelineScheduleClaim {
                schedule: schedule_row(tx, &user, &schedule.id)?,
                occurrence: occurrence_row(tx, &occurrence_id)?,
            };
            return Ok((Some(claim), published));
        }

        Ok((None, published))
    }

    /// Explicit owner only. Neither opening the Store nor ordinary claim
    /// recovery resumes a parked receipt.
    pub fn schedule_claim_run_due(
        &self,
        actor: &PrincipalId,
        at: i64,
    ) -> Result<Option<ScheduleRunDue>> {
        self.claim_run_due_except(actor, at, "[]")
    }

    /// Drive 1..=64 distinct schedules at a fixed interval cutoff. Use
    /// `pipeline_next_due_prepared` in `drive`; no transaction spans it.
    /// A verified pre-intent limit yields to independent work. Return the
    /// first such limit after the sweep; other errors stop it immediately.
    pub fn schedule_run_due_sweep(
        &self,
        actor: &PrincipalId,
        at: i64,
        limit: usize,
        mut drive: impl FnMut(&ScheduleRunDue) -> Result<()>,
    ) -> Result<usize> {
        if !(1..=MAX_DUE_SCAN).contains(&limit) {
            return Err(Error::Config("schedule sweep limit must be 1..=64".into()));
        }
        let mut visited = Vec::with_capacity(limit);
        let mut blocked = None;
        while visited.len() < limit {
            let Some(due) = self.claim_run_due_except(actor, at, &json(&visited)?)? else {
                break;
            };
            visited.push(due.schedule_id.clone());
            let result = drive(&due);
            let settled = self.schedule_finish_run_due(due, result.as_ref().err())?;
            if let Err(error) = result {
                if settled.reason.as_deref() != Some(PRE_INTENT_LIMIT) {
                    return Err(error);
                }
                blocked.get_or_insert(error);
            }
        }
        blocked.map_or(Ok(visited.len()), Err)
    }

    fn claim_run_due_except(
        &self,
        actor: &PrincipalId,
        at: i64,
        visited: &str,
    ) -> Result<Option<ScheduleRunDue>> {
        if self.trusted_local_direct() {
            return Err(Error::Denied(
                "schedule run-due requires the exclusive owner",
            ));
        }
        let client = self.local_process_info()?.process_id;
        let claim = {
            let mut c = self.connection()?;
            let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
            let parked = run_due_candidate(&tx, actor, &client, DueCheck::Resume { visited })?;
            let driver = IntervalDriver::RunDue {
                parked: parked.as_ref(),
                visited,
            };
            let (claim, published) = Self::claim_interval_in(&tx, actor, &client, at, driver)?;
            if let (None, Some(due)) = (&claim, &parked) {
                let changed = db(tx.execute(
                    "UPDATE pipeline_schedule_occurrences SET reason=NULL,updated_at=?1
                     WHERE id=?2 AND pipeline_run_id=?3 AND state='admitted' AND reason=?4
                       AND ?1<=(SELECT deadline_at FROM pipeline_runs WHERE id=?3)",
                    params![now(), due.occurrence_id, due.run_id, PRE_INTENT_LIMIT],
                ))?;
                if changed != 1 {
                    return Err(Error::Conflict("schedule resumption changed"));
                }
            }
            db(tx.commit())?;
            if published {
                self.signal_event_wake();
            }
            let Some(claim) = claim else {
                return Ok(parked);
            };
            claim
        };
        let occurrence = &claim.occurrence;
        self.admit_schedule_claim(
            actor,
            &occurrence.id,
            &client,
            occurrence.claim_generation,
            true,
        )
        .map(|(_, due)| due)
    }

    pub fn schedule_admit_claim(
        &self,
        actor: &PrincipalId,
        occurrence_id: &str,
        client_id: &str,
        claim_generation: u64,
    ) -> Result<PipelineRunInfo> {
        self.admit_schedule_claim(actor, occurrence_id, client_id, claim_generation, false)
            .map(|(run, _)| run)
    }

    fn admit_schedule_claim(
        &self,
        actor: &PrincipalId,
        occurrence_id: &str,
        client_id: &str,
        claim_generation: u64,
        run_due: bool,
    ) -> Result<(PipelineRunInfo, Option<ScheduleRunDue>)> {
        validate_client_id(client_id)?;
        let process = self.process_identity()?;
        if let Some(process) = process.as_ref() {
            if process.process_id != client_id {
                return Err(Error::Denied(
                    "persistent schedule admission must use the store process identity",
                ));
            }
        }
        let owner_may_recover_unknown = process.is_some() && !self.trusted_local_direct();
        let at = now();
        let (schedule, occurrence, existing_run_id) = {
            let c = self.connection()?;
            let user = stable_actor_user(&c, actor)?;
            let occurrence = occurrence_row(&c, occurrence_id)?;
            let schedule = schedule_row(&c, &user, &occurrence.schedule_id)?;
            let expected_request_id = format!("sched:{}:{}", schedule.id, occurrence.occurrence_no);
            if occurrence.request_id != expected_request_id {
                return Err(Error::Storage(
                    "schedule occurrence request identity does not match its immutable schedule/number",
                ));
            }

            if occurrence.state == "admitted" {
                let run_id = occurrence
                    .pipeline_run_id
                    .clone()
                    .ok_or(Error::Storage("admitted schedule occurrence has no run"))?;
                // pipeline_run performs its own authorized lookup and acquires
                // the store connection; do not recursively lock this guard.
                drop(c);
                return self.pipeline_run(actor, &run_id).map(|run| (run, None));
            }
            if occurrence.state != "claimed"
                || occurrence.claim_generation != claim_generation
                || !claim_recoverable(
                    &c,
                    &occurrence.claimed_by,
                    client_id,
                    at,
                    owner_may_recover_unknown,
                )?
            {
                return Err(Error::Conflict("schedule occurrence claim changed"));
            }

            // The process may have crashed after pipeline admission committed but
            // before the occurrence was linked to that run. Reconcile the exact
            // deterministic request ID first, even if the binding was disabled
            // afterwards; an already-admitted run is durable evidence, not new
            // authority to dispatch again.
            let existing: Option<(String, String, String, Option<String>, Vec<u8>)> = db(c
                .query_row(
                    "SELECT id,pipeline_id,revision_id,binding_id,input_utf8 FROM pipeline_runs \
                     WHERE actor_user_id=?1 AND request_id=?2",
                    params![user, occurrence.request_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional())?;
            let existing_run_id =
                if let Some((run_id, pipeline_id, revision_id, binding_id, input)) = existing {
                    if pipeline_id != schedule.pipeline_id
                        || revision_id != schedule.revision_id
                        || binding_id.as_deref() != Some(schedule.binding_id.as_str())
                        || input != schedule.input.as_bytes()
                    {
                        return Err(Error::Conflict(
                            "schedule request ID belongs to a different pipeline admission",
                        ));
                    }
                    Some(run_id)
                } else {
                    None
                };
            if existing_run_id.is_none()
                && (schedule.state != "active" || schedule.generation != claim_generation)
            {
                return Err(Error::Conflict(
                    "schedule changed before claimed occurrence was admitted",
                ));
            }
            (schedule, occurrence, existing_run_id)
        };

        let run = if let Some(run_id) = existing_run_id {
            self.pipeline_run(actor, &run_id)?
        } else {
            match self.pipeline_admit_scheduled(
                actor,
                &schedule.pipeline_id,
                Some(&schedule.revision_id),
                Some(&schedule.binding_id),
                &occurrence.request_id,
                &schedule.input,
            ) {
                Ok(run) => run,
                Err(error) => {
                    let mut c = self.connection()?;
                    let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
                    let _ = tx.execute(
                        "UPDATE pipeline_schedule_occurrences SET state='blocked',reason='pipeline admission rejected', \
                         updated_at=?1 WHERE id=?2 AND state='claimed' AND claimed_by=?3 AND claim_generation=?4",
                        params![
                            now(),
                            occurrence_id,
                            occurrence.claimed_by,
                            claim_generation as i64
                        ],
                    );
                    db(tx.commit())?;
                    return Err(error);
                }
            }
        };

        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let changed = db(tx.execute(
            "UPDATE pipeline_schedule_occurrences SET state='admitted',pipeline_run_id=?1,updated_at=?2 \
             WHERE id=?3 AND state='claimed' AND claimed_by=?4 AND claim_generation=?5",
            params![
                run.id,
                now(),
                occurrence_id,
                occurrence.claimed_by,
                claim_generation as i64
            ],
        ))?;
        if changed != 1 {
            let latest = occurrence_row(&tx, occurrence_id)?;
            if latest.state != "admitted"
                || latest.pipeline_run_id.as_deref() != Some(run.id.as_str())
            {
                return Err(Error::Conflict(
                    "schedule occurrence claim changed after admission",
                ));
            }
        }
        // Only the winner of the link CAS gets an initial handoff. Preserve
        // even an ineligible admission as evidence, not authority to dispatch.
        let first = run_due && changed == 1;
        let due = if first {
            run_due_candidate(&tx, actor, client_id, DueCheck::First(occurrence_id))?
        } else {
            None
        };
        db(tx.commit())?;
        if first && due.is_none() {
            return Err(Error::Conflict(
                "schedule run no longer eligible for dispatch",
            ));
        }
        Ok((run, due))
    }

    /// Consume the handoff even on failure. Only a limit with a proven
    /// pre-intent cursor can be tried by another explicit run-due invocation.
    pub fn schedule_finish_run_due(
        &self,
        due: ScheduleRunDue,
        error: Option<&Error>,
    ) -> Result<PipelineScheduleOccurrenceInfo> {
        if self.trusted_local_direct() {
            return Err(Error::Denied(
                "schedule run-due requires the exclusive owner",
            ));
        }
        if self.coordinated_process()?.process_id != due.process_id {
            return Err(Error::Conflict("schedule run-due owner changed"));
        }
        self.settle_occurrence(&due.actor, &due.occurrence_id, Some((&due, error)))
    }

    pub fn schedule_settle_occurrence(
        &self,
        actor: &PrincipalId,
        occurrence_id: &str,
    ) -> Result<PipelineScheduleOccurrenceInfo> {
        self.settle_occurrence(actor, occurrence_id, None)
    }

    fn settle_occurrence(
        &self,
        actor: &PrincipalId,
        occurrence_id: &str,
        driver: Option<(&ScheduleRunDue, Option<&Error>)>,
    ) -> Result<PipelineScheduleOccurrenceInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = stable_actor_user(&tx, actor)?;
        let occurrence = occurrence_row(&tx, occurrence_id)?;
        let owned: bool = db(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pipeline_schedules WHERE id=?1 AND actor_user_id=?2)",
            params![occurrence.schedule_id, user],
            |row| row.get(0),
        ))?;
        if !owned {
            return Err(Error::Denied("schedule unavailable or not permitted"));
        }
        if let Some((due, _)) = driver {
            if due.scope != store_scope::StoreScope::load(&tx)?
                || occurrence.schedule_id != due.schedule_id
                || occurrence.claimed_by != due.claimed_by
                || occurrence.claim_generation != due.claim_generation
                || occurrence.pipeline_run_id.as_deref() != Some(due.run_id())
            {
                return Err(Error::Conflict("schedule run-due handoff changed"));
            }
        }
        let Some(run_id) = occurrence.pipeline_run_id.as_deref() else {
            db(tx.commit())?;
            return Ok(occurrence);
        };
        let run_state: String = db(tx.query_row(
            "SELECT state FROM pipeline_runs WHERE id=?1 AND actor_user_id=?2",
            params![run_id, user],
            |r| r.get(0),
        ))?;
        let disposition = match (run_state.as_str(), driver) {
            ("completed", _) => Some(("completed", None::<&str>)),
            ("failed" | "cancelled", _) => Some(("failed", Some(run_state.as_str()))),
            ("admitted", Some((due, Some(Error::Limit(_))))) => {
                let pending =
                    run_due_candidate(&tx, actor, &due.process_id, DueCheck::Park(occurrence_id))?;
                (pending.as_ref() == Some(due)).then_some(("admitted", Some(PRE_INTENT_LIMIT)))
            }
            _ => None,
        };
        if let Some((state, reason)) = disposition {
            db(tx.execute(
                "UPDATE pipeline_schedule_occurrences SET state=?1,reason=?2,updated_at=?3
                 WHERE id=?4 AND state='admitted'",
                params![state, reason, now(), occurrence_id],
            ))?;
        }
        let out = occurrence_row(&tx, occurrence_id)?;
        db(tx.commit())?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_pipeline::{CheckSpec, PipelineDefinition, PipelineLimits, PipelineStep, TransformSpec};

    fn setup() -> (SessionStore, PrincipalId, PipelineBindingInfo) {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("internal:schedule:alice").unwrap();
        let def = PipelineDefinition {
            name: "scheduled".into(),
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
                PipelineStep::Emit { id: "emit".into() },
            ],
        };
        let pipeline = store.pipeline_define(&actor, def).unwrap();
        let binding = store
            .pipeline_bind(
                &actor,
                &pipeline.pipeline_id,
                Some(&pipeline.revision_id),
                PipelineBindingScope::User,
                "self",
                PipelineBindingMode::Task,
            )
            .unwrap();
        (store, actor, binding)
    }

    fn session_binding() -> SessionBinding {
        SessionBinding {
            working_directory: "/workspace".into(),
            tool_root: "/workspace".into(),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "fixture".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    #[test]
    fn schedule_occurrence_commits_one_replayable_marker_under_the_selected_agent() {
        let (store, actor, binding) = setup();
        let (session, branch) = store
            .create(&actor, "schedule events", session_binding())
            .unwrap();
        let agent = {
            let c = store.connection().unwrap();
            agent_owner::canonical_ref(&c, agent_owner::AgentKey::new(&session.id, &branch.id))
                .unwrap()
        };
        let schedule = store
            .schedule_define_with_events(
                &actor,
                "ticks",
                &binding.id,
                "input",
                60,
                ScheduleOverlapPolicy::Serial,
                0,
                Some(&agent),
            )
            .unwrap();
        let subject = schedule.event_subject.unwrap();
        let page = |after| match store.events_read_page(&actor, &subject, after, 8).unwrap() {
            EventReadOutcome::Page(page) => page,
            other => panic!("unexpected {other:?}"),
        };
        let cursor = page(EventReadAfter::Now).next;
        let claim = store
            .schedule_claim_due(&actor, "test-client", schedule.next_due_at)
            .unwrap()
            .unwrap();
        assert_eq!(claim.occurrence.event_status.as_deref(), Some("published"));
        let recovered = store
            .schedule_claim_due(&actor, "test-client", schedule.next_due_at)
            .unwrap()
            .unwrap();
        assert_eq!(claim.occurrence.id, recovered.occurrence.id);
        let events = page(EventReadAfter::Checkpoint(cursor.clone()));
        assert_eq!(events.events.len(), 1);
        assert_eq!(events.events[0].subject, subject);
        assert_eq!(
            events.events[0].data,
            Some(serde_json::json!({"occurrence":"1","skipped":false}))
        );
        let replay = page(EventReadAfter::Checkpoint(cursor));
        assert_eq!(replay.events, events.events);
        for next in [events.next, replay.next] {
            assert!(page(EventReadAfter::Checkpoint(next)).events.is_empty());
        }
    }

    #[test]
    fn interval_advance_coalesces_long_downtime_without_burst_backfill() {
        let interval = 60;
        assert_eq!(
            advance_interval_due(100_000_000, interval, 120_000_000),
            160_000_000
        );
        assert_eq!(
            advance_interval_due(100_000_000, interval, 500_000_000),
            560_000_000
        );
    }

    #[test]
    fn schedule_claim_is_generation_fenced_and_pipeline_admission_is_idempotent() {
        let (store, actor, binding) = setup();
        let schedule = store
            .schedule_define(
                &actor,
                "daily",
                &binding.id,
                "  hello  ",
                60,
                ScheduleOverlapPolicy::Serial,
                0,
            )
            .unwrap();
        assert_eq!(schedule.generation, 1);

        let claim = store
            .schedule_claim_due(&actor, "test-client", i64::MAX)
            .unwrap()
            .unwrap();
        assert_eq!(claim.occurrence.state, "claimed");
        assert!(store
            .schedule_admit_claim(
                &actor,
                &claim.occurrence.id,
                "wrong-client",
                claim.occurrence.claim_generation
            )
            .is_err());

        let run = store
            .schedule_admit_claim(
                &actor,
                &claim.occurrence.id,
                "test-client",
                claim.occurrence.claim_generation,
            )
            .unwrap();
        let (completed, result) = std::sync::mpsc::channel();
        let repeat_store = store.clone();
        let repeat_actor = actor.clone();
        let occurrence_id = claim.occurrence.id.clone();
        let generation = claim.occurrence.claim_generation;
        let repeat = std::thread::spawn(move || {
            let admitted = repeat_store.schedule_admit_claim(
                &repeat_actor,
                &occurrence_id,
                "test-client",
                generation,
            );
            let _ = completed.send(admitted);
        });
        let again = result
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("idempotent admission must not recursively lock the store")
            .unwrap();
        repeat.join().unwrap();
        assert_eq!(run.id, again.id);
        let other_actor = PrincipalId::new("internal:schedule:other").unwrap();
        assert!(store
            .schedule_admit_claim(
                &other_actor,
                &claim.occurrence.id,
                "test-client",
                generation,
            )
            .is_err());

        match store.pipeline_next(&actor, &run.id).unwrap() {
            PipelineDirective::Completed { .. } => {}
            PipelineDirective::Failed { .. } => panic!("deterministic scheduled pipeline failed"),
            PipelineDirective::Agent { .. }
            | PipelineDirective::Approval { .. }
            | PipelineDirective::UnknownExternal { .. } => {
                panic!("fixture pipeline should remain deterministic")
            }
        }
        let settled = store
            .schedule_settle_occurrence(&actor, &claim.occurrence.id)
            .unwrap();
        assert_eq!(settled.state, "completed");
    }

    #[test]
    fn pause_is_cas_idempotent_and_resume_does_not_backfill_missed_intervals() {
        let (store, actor, binding) = setup();
        let schedule = store
            .schedule_define(
                &actor,
                "hourly",
                &binding.id,
                "hello",
                3600,
                ScheduleOverlapPolicy::Skip,
                0,
            )
            .unwrap();
        assert!(store
            .schedule_set_paused(&actor, &schedule.id, 9, true)
            .is_err());
        let paused = store
            .schedule_set_paused(&actor, &schedule.id, 1, true)
            .unwrap();
        assert_eq!(paused.state, "paused");
        assert_eq!(paused.generation, 2);
        let summaries = store.schedule_summaries(&actor).unwrap();
        assert_eq!(summaries.len(), 1);
        assert!(summaries[0].paused);
        assert_eq!(summaries[0].name, "hourly");
        assert!(summaries[0].last_state.is_none());
        let same = store
            .schedule_set_paused(&actor, &schedule.id, 2, true)
            .unwrap();
        assert_eq!(same.generation, 2);
        assert!(store
            .schedule_claim_due(&actor, "test-client", i64::MAX)
            .unwrap()
            .is_none());

        {
            let c = store.connection().unwrap();
            c.execute(
                "UPDATE pipeline_schedules SET next_due_at=0 WHERE id=?1",
                [&schedule.id],
            )
            .unwrap();
        }
        let before = now();
        let resumed = store
            .schedule_set_paused(&actor, &schedule.id, 2, false)
            .unwrap();
        assert_eq!(resumed.state, "active");
        assert_eq!(resumed.generation, 3);
        assert!(resumed.next_due_at >= before + 3_599_000_000);
        assert!(store
            .schedule_claim_due(&actor, "test-client", before)
            .unwrap()
            .is_none());
    }

    #[test]
    fn reviewed_schedule_state_is_exact_and_does_not_start_work() {
        let (store, actor, binding) = setup();
        let define = |name| {
            store
                .schedule_define(
                    &actor,
                    name,
                    &binding.id,
                    "private input",
                    600,
                    ScheduleOverlapPolicy::Skip,
                    1200,
                )
                .unwrap()
        };
        let original = define("review");
        // A legal name can shadow another schedule's ID.
        let shadow = define(&original.id);
        assert_eq!(store.schedule(&actor, &original.id).unwrap(), original);
        let summary = |id: &str| {
            store
                .schedule_summaries(&actor)
                .unwrap()
                .into_iter()
                .find(|s| s.id == id)
                .unwrap()
        };
        let shown = summary(&original.id);
        assert_eq!(shown.overlap_policy, ScheduleOverlapPolicy::Skip);
        let other = PrincipalId::new("internal:schedule:bob").unwrap();
        assert!(store
            .schedule_set_paused_reviewed(&other, &shown, true)
            .is_err());
        let mut stale = shown.clone();
        let (other_store, _, _) = setup();
        stale.scope = store_scope::StoreScope::load(&other_store.connection().unwrap()).unwrap();
        assert!(store
            .schedule_set_paused_reviewed(&actor, &stale, true)
            .is_err());
        store
            .schedule_set_paused_reviewed(&actor, &shown, true)
            .unwrap();
        let paused = summary(&original.id);
        assert!(paused.paused && !summary(&shadow.id).paused);
        assert_eq!(paused.generation, 2);
        store
            .schedule_set_paused_reviewed(&actor, &paused, false)
            .unwrap();
        assert!(store
            .schedule_set_paused_reviewed(&actor, &shown, true)
            .is_err());
        let resumed = summary(&original.id);
        assert_eq!(resumed.generation, 3);
        assert!(!resumed.paused);
        assert_eq!(resumed.next_due_at, original.next_due_at);
        assert!(store
            .schedule_occurrences(&actor, "review")
            .unwrap()
            .is_empty());
        assert_eq!(
            store.schedule(&actor, "review").unwrap().input,
            "private input"
        );
    }

    #[test]
    fn paused_schedule_cannot_admit_unadmitted_claim_through_store_api() {
        let (store, actor, binding) = setup();
        let schedule = store
            .schedule_define(
                &actor,
                "pause-before-admit",
                &binding.id,
                "hello",
                60,
                ScheduleOverlapPolicy::Serial,
                0,
            )
            .unwrap();
        let out_of_date = store.schedule_summaries(&actor).unwrap().remove(0);
        let claim = store
            .schedule_claim_due(&actor, "test-client", i64::MAX)
            .unwrap()
            .unwrap();
        assert!(store
            .schedule_set_paused_reviewed(&actor, &out_of_date, true)
            .is_err());
        let paused = store
            .schedule_set_paused(&actor, &schedule.id, schedule.generation, true)
            .unwrap();
        assert_eq!(paused.state, "paused");
        assert!(store
            .schedule_admit_claim(
                &actor,
                &claim.occurrence.id,
                "test-client",
                claim.occurrence.claim_generation,
            )
            .is_err());
    }

    fn persistent_setup(label: &str) -> (std::path::PathBuf, PrincipalId, String, String) {
        let root = std::env::temp_dir().join(format!(
            "aw-schedule-review-{label}-{}-{}",
            std::process::id(),
            id("t").unwrap()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let store = SessionStore::open(&root).unwrap();
        let actor = PrincipalId::new(format!("internal:schedule:{label}")).unwrap();
        let def = PipelineDefinition {
            name: format!("scheduled-{label}"),
            description: String::new(),
            limits: PipelineLimits::default(),
            steps: vec![
                PipelineStep::Check {
                    id: "nonempty".into(),
                    check: CheckSpec::NonEmpty,
                },
                PipelineStep::Agent {
                    id: "agent".into(),
                    role: "main".into(),
                },
                PipelineStep::Emit { id: "emit".into() },
            ],
        };
        let pipeline = store.pipeline_define(&actor, def).unwrap();
        let binding = store
            .pipeline_bind(
                &actor,
                &pipeline.pipeline_id,
                Some(&pipeline.revision_id),
                PipelineBindingScope::User,
                "self",
                PipelineBindingMode::Task,
            )
            .unwrap();
        let schedule = store
            .schedule_define(
                &actor,
                "restart",
                &binding.id,
                "hello",
                60,
                ScheduleOverlapPolicy::Serial,
                0,
            )
            .unwrap();
        drop(store);
        (root, actor, binding.id, schedule.id)
    }

    #[test]
    fn run_due_resumes_one_pre_intent_limit_without_another_occurrence() {
        use aw_agent_core::budget::{ChatBudget, ChatLimit, ChatScope};

        let (root, actor, _, schedule_id) = persistent_setup("limit");
        let store = SessionStore::open(&root).unwrap();
        let at = store.schedule(&actor, &schedule_id).unwrap().next_due_at;
        let due = store.schedule_claim_run_due(&actor, at).unwrap().unwrap();
        let cadence = store.schedule(&actor, &schedule_id).unwrap();
        let (session, branch) = store
            .create(&actor, "scheduled", session_binding())
            .unwrap();
        let prepare = |input: &str, original: Option<(&str, &str)>| {
            assert!(original.is_none());
            Ok(PipelineAgentTarget {
                session_id: session.id.clone(),
                branch_id: branch.id.clone(),
                effective_prompt: input.into(),
                harness: None,
            })
        };
        store
            .install_chat_budgets(&[ChatBudget {
                scope: ChatScope::Task,
                id: Some(due.run_id().to_owned()),
                workspace: None,
                limit: ChatLimit::Attempts(0),
                default: false,
                period: Default::default(),
            }])
            .unwrap();
        let limit = store
            .pipeline_next_due_prepared(&actor, &due, prepare)
            .unwrap_err();
        assert!(matches!(limit, Error::Limit(_)));
        let run = store.pipeline_run(&actor, due.run_id()).unwrap();
        let prefix = store.pipeline_steps(&actor, &run.id).unwrap();
        assert_eq!(prefix.len(), 1);
        assert_eq!(prefix[0].kind, "check");
        // A bare admitted row is not permission to start again.
        assert!(store.schedule_claim_run_due(&actor, at).unwrap().is_none());
        let parked = store.schedule_finish_run_due(due, Some(&limit)).unwrap();
        assert_eq!(parked.state, "admitted");
        assert_eq!(parked.reason.as_deref(), Some(PRE_INTENT_LIMIT));

        // A future cadence cutoff cannot expire a live run. If the task is
        // still blocked, an independent interval must get the next handoff.
        let retry = store
            .schedule_claim_run_due(&actor, i64::MAX)
            .unwrap()
            .unwrap();
        assert_eq!(retry.run_id(), run.id);
        let independent = store
            .schedule_define(
                &actor,
                "independent",
                &cadence.binding_id,
                "different task",
                60,
                ScheduleOverlapPolicy::Serial,
                0,
            )
            .unwrap();
        let blocked = store
            .pipeline_next_due_prepared(&actor, &retry, prepare)
            .unwrap_err();
        assert_eq!(
            store
                .schedule_finish_run_due(retry, Some(&blocked))
                .unwrap(),
            parked
        );
        let other = store
            .schedule_claim_run_due(&actor, independent.next_due_at)
            .unwrap()
            .unwrap();
        let stopped = store
            .schedule_finish_run_due(other, Some(&Error::Cancelled))
            .unwrap();
        assert_eq!(stopped.schedule_id, independent.id);
        drop(store);

        let store = SessionStore::open(&root).unwrap();
        let other = PrincipalId::new("internal:schedule:other").unwrap();
        assert!(store.schedule_claim_run_due(&other, at).unwrap().is_none());
        let claim = || store.schedule_claim_run_due(&actor, at).unwrap();
        let (one, two) = std::thread::scope(|scope| {
            let peer = scope.spawn(claim);
            (claim(), peer.join().unwrap())
        });
        let resumed = one.xor(two).expect("exactly one handoff");
        assert_eq!(resumed.run_id(), run.id);
        let linked = stable_user_principal(&run.actor_user_id).unwrap();
        assert_eq!(store.pipeline_run(&linked, &run.id).unwrap(), run);
        assert!(matches!(
            store.pipeline_next_due_prepared(&linked, &resumed, |_, _| panic!("linked Actor")),
            Err(Error::Denied(_))
        ));
        assert_eq!(store.pipeline_run(&actor, &run.id).unwrap(), run);
        assert_eq!(store.pipeline_steps(&actor, &run.id).unwrap(), prefix);
        assert_eq!(store.schedule(&actor, &schedule_id).unwrap(), cadence);
        let mut original = parked;
        original.reason = None;
        assert_eq!(
            store.schedule_occurrences(&actor, &schedule_id).unwrap(),
            [original]
        );

        assert!(matches!(
            store
                .pipeline_next_due_prepared(&actor, &resumed, prepare)
                .unwrap(),
            PipelineDirective::Agent { .. }
        ));
        // Even another limit is not permission to repeat a committed intent.
        store
            .schedule_finish_run_due(resumed, Some(&limit))
            .unwrap();
        assert!(claim().is_none());
        assert!(matches!(
            store.pipeline_next(&actor, &run.id).unwrap(),
            PipelineDirective::UnknownExternal { .. }
        ));
        drop(store);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn run_due_fences_changes_during_local_preparation_before_agent_intent() {
        for change_binding in [false, true] {
            let (root, actor, binding, schedule) = persistent_setup("preparation");
            let store = SessionStore::open(&root).unwrap();
            let at = store.schedule(&actor, &schedule).unwrap().next_due_at;
            let due = store.schedule_claim_run_due(&actor, at).unwrap().unwrap();
            let (session, branch) = store.create(&actor, "task", session_binding()).unwrap();
            let result = store.pipeline_next_due_prepared(&actor, &due, |input, _| {
                if change_binding {
                    store.pipeline_binding_set(&actor, &binding, 1, false, None)?;
                    store.pipeline_binding_set(&actor, &binding, 2, true, None)?;
                } else {
                    store.schedule_set_paused(&actor, &schedule, 1, true)?;
                    store.schedule_set_paused(&actor, &schedule, 2, false)?;
                }
                Ok(PipelineAgentTarget {
                    session_id: session.id.clone(),
                    branch_id: branch.id.clone(),
                    effective_prompt: input.into(),
                    harness: None,
                })
            });
            assert!(matches!(result, Err(Error::Conflict(_))));
            let steps = store.pipeline_steps(&actor, due.run_id()).unwrap();
            assert_eq!(steps.len(), 1);
            assert_eq!(steps[0].kind, "check");
            let held = store
                .schedule_finish_run_due(due, result.as_ref().err())
                .unwrap();
            assert!(held.reason.is_none());
            assert!(store.schedule_claim_run_due(&actor, at).unwrap().is_none());
            drop(store);
            let _ = std::fs::remove_dir_all(root);
        }
    }

    #[test]
    fn run_due_sweep_yields_once_per_schedule_even_when_every_task_parks() {
        let (root, actor, binding, first) = persistent_setup("sweep");
        let store = SessionStore::open(&root).unwrap();
        let client = store.local_process_info().unwrap().process_id;
        let orphan = store
            .schedule_claim_due(&actor, &client, now())
            .unwrap()
            .unwrap();
        drop(store);
        let store = SessionStore::open(&root).unwrap();
        let second = store
            .schedule_define(
                &actor,
                "independent",
                &binding,
                "other",
                60,
                ScheduleOverlapPolicy::Serial,
                1,
            )
            .unwrap();
        let at = second.next_due_at;
        let mut visits = Vec::new();
        let outcome = store.schedule_run_due_sweep(&actor, at, 3, |due| {
            if visits.is_empty() {
                assert_eq!(due.occurrence_id, orphan.occurrence.id);
                assert_eq!(due.claimed_by, client);
                assert_ne!(due.process_id, client);
            }
            visits.push(due.schedule_id.clone());
            store
                .pipeline_next_due_prepared(&actor, due, |_, _| Err(Error::Limit("fixture")))
                .map(drop)
        });
        assert!(matches!(outcome, Err(Error::Limit("fixture"))));
        assert_eq!(visits, [first, second.id]);
        for schedule in visits {
            let history = store.schedule_occurrences(&actor, &schedule).unwrap();
            assert_eq!(history.len(), 1);
            assert_eq!(history[0].reason.as_deref(), Some(PRE_INTENT_LIMIT));
        }
        drop(store);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn run_due_expires_only_verified_parked_work_before_the_next_interval() {
        let (root, actor, _, schedule) = persistent_setup("expiry");
        let store = SessionStore::open(&root).unwrap();
        let claim = |at| store.schedule_claim_run_due(&actor, at).unwrap();
        let cadence = || store.schedule(&actor, &schedule).unwrap().next_due_at;
        let expire = |run: &str| {
            store
                .connection()
                .unwrap()
                .execute("UPDATE pipeline_runs SET deadline_at=0 WHERE id=?1", [run])
                .unwrap();
        };
        let at = cadence();
        let due = claim(at).unwrap();
        let limit = store
            .pipeline_next_due_prepared(&actor, &due, |_, _| Err(Error::Limit("fixture")))
            .unwrap_err();
        let run = store.pipeline_run(&actor, due.run_id()).unwrap();
        let prefix = store.pipeline_steps(&actor, &run.id).unwrap();
        let parked = store.schedule_finish_run_due(due, Some(&limit)).unwrap();
        expire(&run.id);
        let client = store.local_process_info().unwrap().process_id;
        assert!(store
            .schedule_claim_due(&actor, &client, cadence())
            .unwrap()
            .is_none());
        assert_eq!(
            store.pipeline_run(&actor, &run.id).unwrap().state,
            "admitted"
        );
        assert!(claim(at).is_none());
        let next = claim(cadence()).unwrap();
        let failed = store.pipeline_run(&actor, &run.id).unwrap();
        assert_eq!(failed.state, "failed");
        assert_eq!(failed.failure_code.as_deref(), Some("deadline_exceeded"));
        assert_eq!(failed.run_revision, run.run_revision + 1);
        assert_eq!(store.pipeline_steps(&actor, &run.id).unwrap(), prefix);
        let history = store.schedule_occurrences(&actor, &schedule).unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[1].id, parked.id);
        assert_eq!(history[1].state, "failed");
        assert_eq!(history[0].occurrence_no, 2);
        assert_eq!(history[0].pipeline_run_id.as_deref(), Some(next.run_id()));

        // The same cursor without a returned handoff is not proof of parking.
        let limit = store
            .pipeline_next_due_prepared(&actor, &next, |_, _| Err(Error::Limit("fixture")))
            .unwrap_err();
        expire(next.run_id());
        assert!(claim(cadence()).is_none());
        assert_eq!(
            store.pipeline_run(&actor, next.run_id()).unwrap().state,
            "admitted"
        );
        // A limit returned after expiry still proves the pre-intent boundary.
        let late = store.schedule_finish_run_due(next, Some(&limit)).unwrap();
        assert!(claim(cadence()).is_some());
        assert_eq!(
            store
                .pipeline_run(&actor, late.pipeline_run_id.as_deref().unwrap())
                .unwrap()
                .failure_code
                .as_deref(),
            Some("deadline_exceeded")
        );
        drop(store);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn lost_run_due_handoff_cannot_park_on_a_replacement_owner() {
        let (root, actor, _, schedule) = persistent_setup("lost-handoff");
        let store = SessionStore::open(&root).unwrap();
        let at = store.schedule(&actor, &schedule).unwrap().next_due_at;
        let due = store.schedule_claim_run_due(&actor, at).unwrap().unwrap();
        let limit = store
            .pipeline_next_due_prepared(&actor, &due, |_, _| Err(Error::Limit("fixture")))
            .unwrap_err();
        drop(store);
        let store = SessionStore::open(&root).unwrap();
        assert!(matches!(
            store.pipeline_next_due_prepared(&actor, &due, |_, _| panic!("replacement owner")),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.schedule_finish_run_due(due, Some(&limit)),
            Err(Error::Conflict(_))
        ));
        assert!(store.schedule_claim_run_due(&actor, at).unwrap().is_none());
        drop(store);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn run_due_rechecks_authority_and_never_rearms_a_hold_or_cancel() {
        for stop in [Error::Denied("Agent admission is held"), Error::Cancelled] {
            let (root, actor, binding, schedule) = persistent_setup("stop");
            let store = SessionStore::open(&root).unwrap();
            let at = store.schedule(&actor, &schedule).unwrap().next_due_at;
            let claim = || store.schedule_claim_run_due(&actor, at).unwrap();
            let due = claim().unwrap();
            let blocked = store
                .pipeline_next_due_prepared(&actor, &due, |_, _| Err(Error::Limit("fixture")))
                .unwrap_err();
            store.schedule_finish_run_due(due, Some(&blocked)).unwrap();
            store
                .pipeline_binding_set(&actor, &binding, 1, false, None)
                .unwrap();
            assert!(claim().is_none());
            store
                .pipeline_binding_set(&actor, &binding, 2, true, None)
                .unwrap();
            let due = claim().unwrap();
            let held = store.schedule_finish_run_due(due, Some(&stop)).unwrap();
            assert_eq!(held.state, "admitted");
            assert!(held.reason.is_none());
            assert!(claim().is_none());
            drop(store);
            let _ = std::fs::remove_dir_all(root);
        }
    }

    #[test]
    fn owner_restart_recovers_orphaned_pre_admission_claim() {
        let (root, actor, _binding, schedule_id) = persistent_setup("orphan-claim");
        let first = SessionStore::open(&root).unwrap();
        let old_client = first.local_process_info().unwrap().process_id;
        let claim = first
            .schedule_claim_due(&actor, &old_client, i64::MAX)
            .unwrap()
            .unwrap();
        drop(first);

        let second = SessionStore::open(&root).unwrap();
        let new_client = second.local_process_info().unwrap().process_id;
        assert_ne!(old_client, new_client);
        let recovered = second
            .schedule_claim_due(&actor, &new_client, i64::MAX)
            .unwrap()
            .unwrap();
        assert_eq!(recovered.schedule.id, schedule_id);
        assert_eq!(recovered.occurrence.id, claim.occurrence.id);
        assert_eq!(recovered.occurrence.claimed_by, old_client);
        let run = second
            .schedule_admit_claim(
                &actor,
                &recovered.occurrence.id,
                &new_client,
                recovered.occurrence.claim_generation,
            )
            .unwrap();
        assert_eq!(run.request_id, recovered.occurrence.request_id);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn owner_restart_reconciles_run_committed_before_occurrence_link() {
        let (root, actor, binding_id, schedule_id) = persistent_setup("admit-window");
        let first = SessionStore::open(&root).unwrap();
        let old_client = first.local_process_info().unwrap().process_id;
        let claim = first
            .schedule_claim_due(&actor, &old_client, i64::MAX)
            .unwrap()
            .unwrap();
        let existing = first
            .pipeline_admit_scheduled(
                &actor,
                &claim.schedule.pipeline_id,
                Some(&claim.schedule.revision_id),
                Some(&binding_id),
                &claim.occurrence.request_id,
                &claim.schedule.input,
            )
            .unwrap();
        drop(first);

        let second = SessionStore::open(&root).unwrap();
        let new_client = second.local_process_info().unwrap().process_id;
        let recovered = second
            .schedule_claim_due(&actor, &new_client, i64::MAX)
            .unwrap()
            .unwrap();
        assert_eq!(recovered.schedule.id, schedule_id);
        let run = second
            .schedule_admit_claim(
                &actor,
                &recovered.occurrence.id,
                &new_client,
                recovered.occurrence.claim_generation,
            )
            .unwrap();
        assert_eq!(run.id, existing.id);
        let occurrence = second
            .schedule_occurrences(&actor, &schedule_id)
            .unwrap()
            .into_iter()
            .find(|item| item.id == recovered.occurrence.id)
            .unwrap();
        assert_eq!(occurrence.state, "admitted");
        assert_eq!(
            occurrence.pipeline_run_id.as_deref(),
            Some(existing.id.as_str())
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
