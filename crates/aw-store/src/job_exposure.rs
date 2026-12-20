//! Durable mixed Job exposure ordering over the existing immutable commit log.
//!
//! Agent roots reuse their authoritative Session/branch creation sequence.
//! Finite Jobs reserve one common list position before effects, then publish or
//! release that exact reservation. This module stores routing/list evidence only;
//! Agent lifecycle/history stay in SessionStore and finite lifecycle stays in
//! JobManager.

// A reservation's first closure fixes both launch eligibility and page order.
macro_rules! finite_closure_position {
    () => {
        "(SELECT c.seq FROM commit_log c
          WHERE c.entity_type=r.entity_type AND c.entity_id=r.entity_id AND c.seq>r.seq
          ORDER BY c.seq LIMIT 1)"
    };
}

macro_rules! finite_publication_source {
    () => {
        concat!(
            "SELECT e.*,r.actor AS producer,p.seq AS page_position
             FROM job_exposure_current e INDEXED BY job_exposure_finite_page
             CROSS JOIN commit_log r ON r.seq=e.position
             CROSS JOIN commit_log p ON p.seq=",
            finite_closure_position!(),
            " WHERE e.kind='finite' AND e.state='published'
               AND r.kind='job.exposure.reserved' AND r.entity_type='job_exposure'
               AND p.kind='job.exposure.published'"
        )
    };
}

mod pager;
pub(crate) use pager::original_publication;
pub use pager::{
    HostTurnListing, JobRootPager, PreparedRootPage, PreparedTurnTimeline, TurnPageDecision,
    TurnTimelineItem, TurnTimelinePage,
};

use crate::store_scope::{StorePos, StoreScope};
use crate::{
    agent_binding_in, db, durability, workspace_writer, AgentBindingInfo, Error, PrincipalId,
    Result, SessionStore,
};
use aw_tools::execution_ref::{ExecutionRef, ExecutionSegment};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest as _, Sha256};

const ENTITY: &str = "job_exposure";
const RESERVED: &str = "job.exposure.reserved";
const PUBLISHED: &str = "job.exposure.published";
const RELEASED: &str = "job.exposure.released";
const MAX_EXPOSURES: usize = 8_192;

#[derive(Clone, Debug, PartialEq, Eq)]
struct AgentExposureSeed {
    canonical_ref: String,
    domain_handle: String,
    identity_handle: String,
    project_handle: String,
    session_id: String,
    branch_id: String,
    position: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FiniteExposureState {
    Reserved,
    Published,
    Released,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FiniteExposure {
    pub canonical_ref: String,
    pub position: u64,
    pub state: FiniteExposureState,
    pub generation: String,
    pub domain_handle: String,
    pub identity_handle: String,
    pub project_handle: String,
    pub session_id: String,
    pub branch_id: String,
    pub writer_epoch: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FiniteExposureProvenance {
    pub canonical_job_ref: String,
    pub original_agent_ref: String,
    pub original_turn: u64,
    pub initiating_actor: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobExposureListItem {
    pub canonical_ref: String,
    pub position: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Payload {
    generation: String,
    canonical_ref: String,
    domain_handle: String,
    identity_handle: String,
    project_handle: String,
    session_id: String,
    branch_id: String,
    writer_epoch: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provenance: Option<FiniteExposureProvenance>,
    #[serde(default)]
    reservation_position: Option<u64>,
}

fn validate_generation(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 128
        || !value.is_ascii()
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte))
    {
        return Err(Error::Denied("invalid finite Job exposure generation"));
    }
    Ok(())
}

fn agent_ref(
    domain_handle: &str,
    identity_handle: &str,
    project_handle: &str,
    agent_handle: &str,
) -> String {
    format!("/d:{domain_handle}/i:{identity_handle}/p:{project_handle}/a:{agent_handle}")
}

fn root_ref(binding: &AgentBindingInfo) -> String {
    agent_ref(
        &binding.domain_handle,
        &binding.identity_handle,
        &binding.project_handle,
        &binding.agent_handle,
    )
}

fn validate_ref(binding: &AgentBindingInfo, canonical_ref: &str) -> Result<()> {
    validate_owner_ref(binding, &binding.agent_handle, canonical_ref)
}

fn validate_owner_ref(project: &AgentBindingInfo, owner: &str, canonical_ref: &str) -> Result<()> {
    let parsed = ExecutionRef::parse(canonical_ref)
        .map_err(|_| Error::Denied("invalid finite Job exposure ref"))?;
    if !parsed.is_canonical() {
        return Err(Error::Denied("finite Job exposure ref must be canonical"));
    }
    let resolved = parsed
        .resolve(None, None)
        .map_err(|_| Error::Denied("invalid canonical finite Job exposure ref"))?;
    let agent = resolved.agent_ref();
    if agent.domain.as_str() != project.domain_handle
        || agent.identity.as_str() != project.identity_handle
        || agent.project.as_str() != project.project_handle
        || agent.agent.as_str() != owner
        || !matches!(
            resolved.suffix(),
            [ExecutionSegment::Turn(_), ExecutionSegment::Job(_)]
        )
    {
        return Err(Error::Denied(
            "finite Job exposure ref is outside the exact authoritative Agent Turn/Job owner",
        ));
    }
    Ok(())
}

fn provenance_from_ref(
    canonical_ref: &str,
    initiating_actor: &str,
) -> Result<FiniteExposureProvenance> {
    let parsed = ExecutionRef::parse(canonical_ref)
        .map_err(|_| Error::Denied("invalid finite Job provenance ref"))?;
    let resolved = parsed
        .resolve(None, None)
        .map_err(|_| Error::Denied("invalid canonical finite Job provenance ref"))?;
    let [ExecutionSegment::Turn(turn), ExecutionSegment::Job(_)] = resolved.suffix() else {
        return Err(Error::Denied(
            "finite Job provenance requires exact Agent/Turn/Job ref",
        ));
    };
    let original_turn = turn
        .as_str()
        .parse::<u64>()
        .ok()
        .filter(|turn| *turn > 0)
        .ok_or(Error::Denied("finite Job provenance Turn is invalid"))?;
    if initiating_actor.is_empty()
        || initiating_actor.len() > 256
        || initiating_actor.chars().any(char::is_control)
    {
        return Err(Error::Denied("finite Job initiating actor is invalid"));
    }
    Ok(FiniteExposureProvenance {
        canonical_job_ref: canonical_ref.to_owned(),
        original_agent_ref: resolved.agent_ref().canonical(),
        original_turn,
        initiating_actor: initiating_actor.to_owned(),
    })
}

fn entity_key(generation: &str, canonical_ref: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"aw-job-exposure-entity-v1\0");
    hash.update((generation.len() as u64).to_be_bytes());
    hash.update(generation.as_bytes());
    hash.update((canonical_ref.len() as u64).to_be_bytes());
    hash.update(canonical_ref.as_bytes());
    format!("jx_{:x}", hash.finalize())
}

fn kind_state(kind: &str) -> Result<FiniteExposureState> {
    match kind {
        RESERVED => Ok(FiniteExposureState::Reserved),
        PUBLISHED => Ok(FiniteExposureState::Published),
        RELEASED => Ok(FiniteExposureState::Released),
        _ => Err(Error::Storage("invalid finite Job exposure event kind")),
    }
}

fn project_agent(
    c: &rusqlite::Connection,
    session_id: &str,
    branch_id: &str,
    position: StorePos,
) -> Result<()> {
    let binding = crate::legacy_agent_binding_unchecked(c, session_id, branch_id)?;
    insert_agent_projection(
        c,
        &AgentExposureSeed {
            canonical_ref: root_ref(&binding),
            domain_handle: binding.domain_handle,
            identity_handle: binding.identity_handle,
            project_handle: binding.project_handle,
            session_id: binding.session_id,
            branch_id: binding.branch_id,
            position: position.get(),
        },
    )
}

fn insert_agent_projection(c: &rusqlite::Connection, seed: &AgentExposureSeed) -> Result<()> {
    let changed = db(c.execute(
        "INSERT INTO job_exposure_current(
             kind,generation,canonical_ref,domain_handle,identity_handle,project_handle,
             session_id,branch_id,position,state,writer_epoch
         ) VALUES('agent','',?1,?2,?3,?4,?5,?6,?7,'published',NULL)
         ON CONFLICT(kind,generation,canonical_ref) DO UPDATE SET
             canonical_ref=excluded.canonical_ref
         WHERE job_exposure_current.session_id=excluded.session_id
           AND job_exposure_current.branch_id=excluded.branch_id
           AND job_exposure_current.position=excluded.position
           AND job_exposure_current.domain_handle=excluded.domain_handle
           AND job_exposure_current.identity_handle=excluded.identity_handle
           AND job_exposure_current.project_handle=excluded.project_handle",
        params![
            seed.canonical_ref,
            seed.domain_handle,
            seed.identity_handle,
            seed.project_handle,
            seed.session_id,
            seed.branch_id,
            seed.position,
        ],
    ))?;
    if changed != 1 {
        return Err(Error::Storage(
            "Agent exposure projection conflicts with immutable creation evidence",
        ));
    }
    Ok(())
}

fn project_finite(
    c: &rusqlite::Connection,
    kind: &str,
    seq: StorePos,
    payload: &Payload,
) -> Result<()> {
    let state = kind_state(kind)?;
    let position = match state {
        FiniteExposureState::Reserved => seq,
        FiniteExposureState::Published | FiniteExposureState::Released => {
            StorePos::new(payload.reservation_position.ok_or(Error::Storage(
                "finite Job exposure closure lacks reservation position",
            ))?)
        }
    };
    let state = match state {
        FiniteExposureState::Reserved => "reserved",
        FiniteExposureState::Published => "published",
        FiniteExposureState::Released => "released",
    };
    let changed = db(c.execute(
        "INSERT INTO job_exposure_current(
             kind,generation,canonical_ref,domain_handle,identity_handle,project_handle,
             session_id,branch_id,position,state,writer_epoch
         ) VALUES('finite',?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
         ON CONFLICT(kind,generation,canonical_ref) DO UPDATE SET state=excluded.state
         WHERE job_exposure_current.domain_handle=excluded.domain_handle
           AND job_exposure_current.identity_handle=excluded.identity_handle
           AND job_exposure_current.project_handle=excluded.project_handle
           AND job_exposure_current.session_id=excluded.session_id
           AND job_exposure_current.branch_id=excluded.branch_id
           AND job_exposure_current.position=excluded.position
           AND job_exposure_current.writer_epoch=excluded.writer_epoch",
        params![
            payload.generation,
            payload.canonical_ref,
            payload.domain_handle,
            payload.identity_handle,
            payload.project_handle,
            payload.session_id,
            payload.branch_id,
            position.get(),
            state,
            payload.writer_epoch,
        ],
    ))?;
    if changed != 1 {
        return Err(Error::Storage(
            "finite Job exposure projection conflicts with immutable reservation evidence",
        ));
    }
    Ok(())
}

pub(crate) fn publish_agent_branch_created(
    c: &rusqlite::Connection,
    txid: &str,
    actor: Option<&PrincipalId>,
    session_id: &str,
    branch_id: &str,
    head: &str,
    name: &str,
) -> Result<()> {
    durability::commit_event(
        c,
        txid,
        "branch.created",
        "branch",
        branch_id,
        actor,
        serde_json::json!({"session_id":session_id,"head":head,"name":name}),
    )
}

pub(crate) fn repair_missing_agent_exposures(c: &rusqlite::Connection) -> Result<usize> {
    // Pre-v38 migration repair only. Once agent_state_current is activated,
    // authoritative rebuilds must use normalize_agent_exposures() below.
    let mut query = db(c.prepare(
        "SELECT b.session_id,b.id,b.head,b.name,s.owner
         FROM branches b JOIN sessions s ON s.id=b.session_id
         LEFT JOIN job_exposure_current e
           ON e.kind='agent' AND e.generation=''
          AND e.session_id=b.session_id AND e.branch_id=b.id
         WHERE e.canonical_ref IS NULL
         ORDER BY b.created_at,b.session_id,b.id",
    ))?;
    let rows = db(query.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
        ))
    }))?
    .collect::<rusqlite::Result<Vec<_>>>()
    .map_err(|_| Error::Storage("cannot enumerate missing Agent exposure bindings"))?;
    if rows.is_empty() {
        return Ok(0);
    }
    let txid = durability::tx_id()?;
    for (session_id, branch_id, head, name, owner) in &rows {
        let actor = PrincipalId::new(owner.clone())?;
        publish_agent_branch_created(c, &txid, Some(&actor), session_id, branch_id, head, name)?;
    }
    Ok(rows.len())
}

fn authoritative_agent_exposure_seeds(c: &rusqlite::Connection) -> Result<Vec<AgentExposureSeed>> {
    let mut query = db(c.prepare(
        "SELECT
             '/d:' || a.domain_handle || '/i:' || a.identity_handle ||
             '/p:' || a.project_handle || '/a:' || a.agent_handle,
             a.domain_handle,a.identity_handle,a.project_handle,
             a.session_id,a.branch_id,
             (
                 SELECT MIN(e.seq)
                 FROM commit_log e
                 WHERE (
                     e.kind='session.created'
                     AND e.entity_type='session'
                     AND e.entity_id=a.session_id
                     AND json_extract(e.payload_json,'$.branch_id')=a.branch_id
                 ) OR (
                     e.kind='branch.created'
                     AND e.entity_type='branch'
                     AND e.entity_id=a.branch_id
                     AND json_extract(e.payload_json,'$.session_id')=a.session_id
                 )
             )
         FROM agent_state_current a
         ORDER BY a.domain_handle,a.identity_handle,a.project_handle,a.agent_handle",
    ))?;
    let rows = db(query.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, String>(5)?,
            row.get::<_, Option<u64>>(6)?,
        ))
    }))?;
    rows.map(|row| {
        let (canonical_ref, domain, identity, project, session, branch, position) = db(row)?;
        Ok(AgentExposureSeed {
            canonical_ref,
            domain_handle: domain,
            identity_handle: identity,
            project_handle: project,
            session_id: session,
            branch_id: branch,
            position: position.ok_or(Error::Storage(
                "authoritative Agent lacks immutable creation position",
            ))?,
        })
    })
    .collect()
}

fn projected_agent_exposure_seeds(c: &rusqlite::Connection) -> Result<Vec<AgentExposureSeed>> {
    let mut query = db(c.prepare(
        "SELECT canonical_ref,domain_handle,identity_handle,project_handle,
                session_id,branch_id,position
         FROM job_exposure_current
         WHERE kind='agent' AND generation='' AND state='published' AND writer_epoch IS NULL
         ORDER BY domain_handle,identity_handle,project_handle,canonical_ref",
    ))?;
    let rows = db(query.query_map([], |row| {
        Ok(AgentExposureSeed {
            canonical_ref: row.get(0)?,
            domain_handle: row.get(1)?,
            identity_handle: row.get(2)?,
            project_handle: row.get(3)?,
            session_id: row.get(4)?,
            branch_id: row.get(5)?,
            position: row.get(6)?,
        })
    }))?;
    db(rows.collect::<rusqlite::Result<Vec<_>>>())
}

/// Private replacement for only the Agent rows of the Jobs projection.
struct AgentExposureRepair {
    scope: StoreScope,
    through: StorePos,
    rows: Vec<AgentExposureSeed>,
}

impl AgentExposureRepair {
    fn prepare(c: &mut rusqlite::Connection) -> Result<Option<Self>> {
        let tx = db(c.transaction())?;
        let rows = authoritative_agent_exposure_seeds(&tx)?;
        let repair = if rows == projected_agent_exposure_seeds(&tx)? {
            None
        } else {
            Some(Self {
                scope: StoreScope::load(&tx)?,
                through: StorePos::tail(&tx)?,
                rows,
            })
        };
        db(tx.commit())?;
        Ok(repair)
    }

    fn install(self, c: &mut rusqlite::Connection) -> Result<usize> {
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if StoreScope::load(&tx)? != self.scope {
            return Err(Error::Conflict(
                "Agent exposure repair Store generation changed",
            ));
        }
        // A concurrent publication invalidates the prepared set, not the
        // publication. In that case rebuild from the owner under the write fence.
        let rows = if StorePos::tail(&tx)? == self.through {
            self.rows
        } else {
            authoritative_agent_exposure_seeds(&tx)?
        };
        db(tx.execute(
            "DELETE FROM job_exposure_current WHERE kind='agent' AND generation=''",
            [],
        ))?;
        for seed in &rows {
            insert_agent_projection(&tx, seed)?;
        }
        if projected_agent_exposure_seeds(&tx)? != rows {
            return Err(Error::Storage(
                "authoritative Agent exposure rebuild did not converge",
            ));
        }
        db(tx.commit())?;
        Ok(rows.len())
    }
}

/// Owner-open self-heal. Agent state supplies identities, the original commit
/// supplies order. No changes to owner state, finite reservations or history.
pub(crate) fn normalize_agent_exposures(c: &mut rusqlite::Connection) -> Result<usize> {
    match AgentExposureRepair::prepare(c)? {
        Some(repair) => repair.install(c),
        None => Ok(0),
    }
}

pub(crate) fn project_commit_event(
    c: &rusqlite::Connection,
    kind: &str,
    entity_type: &str,
    entity_id: &str,
    payload: &Value,
    position: StorePos,
) -> Result<()> {
    match (kind, entity_type) {
        ("session.created", "session") => {
            let branch = payload
                .get("branch_id")
                .and_then(Value::as_str)
                .ok_or(Error::Storage(
                    "Session creation event lacks Agent branch identity",
                ))?;
            project_agent(c, entity_id, branch, position)
        }
        ("branch.created", "branch") => {
            let session =
                payload
                    .get("session_id")
                    .and_then(Value::as_str)
                    .ok_or(Error::Storage(
                        "branch creation event lacks Agent Session identity",
                    ))?;
            project_agent(c, session, entity_id, position)
        }
        (RESERVED | PUBLISHED | RELEASED, ENTITY) => {
            let payload: Payload = serde_json::from_value(payload.clone())
                .map_err(|_| Error::Storage("invalid finite Job exposure event payload"))?;
            project_finite(c, kind, position, &payload)
        }
        _ => Ok(()),
    }
}

pub(crate) fn backfill_current(c: &rusqlite::Connection) -> Result<()> {
    let mut query = db(c.prepare(
        "SELECT seq,kind,entity_type,entity_id,payload_json
         FROM commit_log
         WHERE kind IN ('session.created','branch.created',?1,?2,?3)
         ORDER BY seq",
    ))?;
    let rows = db(
        query.query_map(params![RESERVED, PUBLISHED, RELEASED], |row| {
            Ok((
                row.get::<_, u64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        }),
    )?;
    for row in rows {
        let (position, kind, entity_type, entity_id, encoded) = db(row)?;
        let payload: Value = crate::decode(&encoded)?;
        project_commit_event(
            c,
            &kind,
            &entity_type,
            &entity_id,
            &payload,
            StorePos::new(position),
        )?;
    }
    Ok(())
}

fn latest(
    c: &rusqlite::Connection,
    generation: &str,
    canonical_ref: &str,
) -> Result<Option<FiniteExposure>> {
    let mut query = db(c.prepare_cached(
        "SELECT canonical_ref,position,state,generation,domain_handle,identity_handle,
                project_handle,session_id,branch_id,writer_epoch
         FROM job_exposure_current
         WHERE kind='finite' AND generation=?1 AND canonical_ref=?2",
    ))?;
    let mut rows = db(query.query(params![generation, canonical_ref]))?;
    let Some(row) = db(rows.next())? else {
        return Ok(None);
    };
    let state = match db(row.get_ref(2))?.as_str() {
        Ok("reserved") => FiniteExposureState::Reserved,
        Ok("published") => FiniteExposureState::Published,
        Ok("released") => FiniteExposureState::Released,
        _ => {
            return Err(Error::Storage(
                "invalid finite Job exposure projection state",
            ))
        }
    };
    Ok(Some(FiniteExposure {
        canonical_ref: db(row.get(0))?,
        position: db(row.get(1))?,
        state,
        generation: db(row.get(3))?,
        domain_handle: db(row.get(4))?,
        identity_handle: db(row.get(5))?,
        project_handle: db(row.get(6))?,
        session_id: db(row.get(7))?,
        branch_id: db(row.get(8))?,
        writer_epoch: db(row.get(9))?,
    }))
}

// Only a never-reserved identity permits fresh admission or an absent release.
fn require_no_exposure_history(c: &rusqlite::Connection, key: &str) -> Result<()> {
    let mut query = db(c.prepare_cached(
        "SELECT EXISTS(SELECT 1 FROM commit_log WHERE entity_type=?1 AND entity_id=?2)",
    ))?;
    if db(query.query_row(params![ENTITY, key], |row| row.get::<_, bool>(0)))? {
        return Err(Error::Conflict("finite Job exposure projection is missing"));
    }
    Ok(())
}

/// Finite roots own exactly one terminal Event transition. Use its source
/// watermark, not a retained projection row or disappearance of the runtime.
/// A single source counter cannot disambiguate two published generations.
pub(crate) fn require_settled_in(
    c: &rusqlite::Connection,
    agent: crate::agent_owner::AgentKey<'_>,
) -> Result<()> {
    let pending: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM job_exposure_current e
         LEFT JOIN event_sources_current s ON s.source_ref=e.canonical_ref
         WHERE e.kind='finite' AND e.session_id=?1 AND e.branch_id=?2
           AND e.state<>'released'
         GROUP BY e.canonical_ref
         HAVING COUNT(*)<>1 OR MIN(e.state)='reserved' OR COALESCE(MAX(s.next_event_rev),1)=1)",
        params![agent.session, agent.branch],
        |row| row.get(0),
    ))?;
    if pending {
        return Err(Error::Conflict("Agent finite work requires settlement"));
    }
    Ok(())
}

fn authoritative_binding(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    binding: &AgentBindingInfo,
) -> Result<AgentBindingInfo> {
    authoritative_view(c, actor, binding).map(|(actual, _)| actual)
}

fn authoritative_view(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    binding: &AgentBindingInfo,
) -> Result<(AgentBindingInfo, [u8; 32])> {
    let (actual, view) =
        crate::agent_binding_view_in(c, actor, &binding.session_id, &binding.branch_id)?;
    if &actual != binding {
        return Err(Error::Denied(
            "finite Job exposure Agent binding changed before publication",
        ));
    }
    Ok((actual, view))
}

fn require_finite_layout_owner(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    binding: &AgentBindingInfo,
    generation: &str,
    canonical_ref: &str,
) -> Result<FiniteLayoutOwner> {
    let (actual, view) = authoritative_view(c, actor, binding)?;
    let writer = workspace_writer::require_workspace_writer_for_session(c, &actual.session_id)?;
    let existing = latest(c, generation, canonical_ref)?
        .ok_or(Error::Denied("finite Job exposure reservation is missing"))?;
    if existing.session_id != actual.session_id
        || existing.branch_id != actual.branch_id
        || existing.writer_epoch != writer.writer_epoch
    {
        return Err(Error::Denied("finite Job layout writer/owner changed"));
    }
    original_exposure(c, &existing, actor.as_str())?;
    Ok(FiniteLayoutOwner {
        position: existing.position,
        generation: existing.generation,
        reference: existing.canonical_ref,
        session: existing.session_id,
        branch: existing.branch_id,
        writer_epoch: existing.writer_epoch,
        actor: actor.clone(),
        view,
    })
}

/// Recheck the selected reservation and first closure at worker entry without
/// carrying a publication or decoding the original payloads again.
pub(crate) struct FiniteLayoutOwner {
    position: u64,
    generation: String,
    reference: String,
    session: String,
    branch: String,
    writer_epoch: u64,
    actor: PrincipalId,
    view: [u8; 32],
}

impl FiniteLayoutOwner {
    fn with_admission(self, store: &SessionStore, admit: impl FnOnce()) -> Result<()> {
        let mut conn = store.coordination_connection()?;
        crate::coordination::validate_ordinary_access(&conn)?;
        let tx = db(conn.transaction())?;
        self.require_launch_in(&tx)?;
        admit();
        Ok(())
    }

    fn require_available_in(&self, c: &rusqlite::Connection) -> Result<()> {
        let mut query = db(c.prepare_cached(concat!(
            "SELECT EXISTS(SELECT 1 FROM job_exposure_current e
             JOIN commit_log r ON r.seq=e.position
             LEFT JOIN commit_log p ON p.seq=",
            finite_closure_position!(),
            " LEFT JOIN event_sources_current s ON s.source_ref=e.canonical_ref
             WHERE e.kind='finite' AND e.generation=?1 AND e.canonical_ref=?2
               AND e.session_id=?3 AND e.branch_id=?4 AND e.writer_epoch=?5
               AND e.position=?6 AND COALESCE(s.next_event_rev,1)=1
               AND ((e.state='reserved' AND p.seq IS NULL)
                 OR (e.state='published' AND p.kind='job.exposure.published')))"
        )))?;
        let live: bool = db(query.query_row(
            params![
                self.generation,
                self.reference,
                self.session,
                self.branch,
                self.writer_epoch,
                self.position
            ],
            |row| row.get(0),
        ))?;
        if !live {
            return Err(Error::Denied(
                "finite Job layout reservation is no longer runnable",
            ));
        }
        Ok(())
    }

    pub(crate) fn require_launch_in(&self, c: &rusqlite::Connection) -> Result<()> {
        let agent = crate::agent_owner::AgentKey::new(&self.session, &self.branch);
        crate::sandbox_owner::layout_use::require_layout_actor_in(
            c,
            &self.actor,
            agent,
            self.writer_epoch,
            self.view,
        )?;
        self.require_available_in(c)?;
        crate::sandbox_owner::layout_use::require_ambient_admission_in(c, agent).map(drop)
    }
}

/// Offline disposition of one original finite Process layout claim.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FiniteLayoutRecovery {
    /// The durable reservation proves the launch was never armed.
    Unarmed,
    /// The operator independently verified that no worker can still use the layout.
    /// This is not a Process result or backend containment proof.
    OperatorConfirmedQuiescent,
}

/// One best-effort launch, bound to the reservation selected before queueing.
/// Keep the separate layout pin through managed Process teardown.
#[must_use]
pub struct FiniteProcessLaunch {
    store: SessionStore,
    owner: FiniteLayoutOwner,
}

impl FiniteProcessLaunch {
    /// Hold the exclusive owner's connection through synchronous spawn.
    /// No await, Store reentry or post-spawn commit.
    pub fn with_admission(self, launch: impl FnOnce()) -> Result<()> {
        self.owner.with_admission(&self.store, launch)
    }
}

/// The projection is a locator. Verify the reservation and its first
/// closure in commit order before trusting the owner, writer or state.
struct OriginalExposure {
    provenance: FiniteExposureProvenance,
    // Legacy facts allow owner recovery, not a new disclosure proof.
    explicit_publication: Option<u64>,
}

fn original_exposure(
    c: &rusqlite::Connection,
    root: &FiniteExposure,
    initiating_actor: &str,
) -> Result<OriginalExposure> {
    const UNAVAILABLE: Error = Error::Denied("finite Job publication unavailable for caller");
    let mut query = db(c.prepare_cached(
        "SELECT seq,kind,payload_json,
                actor IS ?3 AND store_id=(SELECT value FROM store_meta WHERE key='store_id')
         FROM commit_log WHERE entity_type=?1 AND entity_id=?2 ORDER BY seq LIMIT 2",
    ))?;
    let mut rows = db(query.query(params![
        ENTITY,
        entity_key(&root.generation, &root.canonical_ref),
        initiating_actor
    ]))?;
    let provenance = provenance_from_ref(&root.canonical_ref, initiating_actor)?;
    let mut explicit = true;
    let mut check =
        |row: &rusqlite::Row<'_>, kind: &str, reservation: Option<u64>| -> Result<u64> {
            if !db(row.get::<_, bool>(3))?
                || db(row.get_ref(1))?.as_str().map_err(|_| UNAVAILABLE)? != kind
            {
                return Err(UNAVAILABLE);
            }
            let encoded = db(row.get_ref(2))?.as_str().map_err(|_| UNAVAILABLE)?;
            let fact: Payload = crate::decode(encoded)?;
            if fact.reservation_position != reservation
                || fact.generation != root.generation
                || fact.canonical_ref != root.canonical_ref
                || fact.domain_handle != root.domain_handle
                || fact.identity_handle != root.identity_handle
                || fact.project_handle != root.project_handle
                || fact.session_id != root.session_id
                || fact.branch_id != root.branch_id
                || fact.writer_epoch != root.writer_epoch
                || fact
                    .provenance
                    .as_ref()
                    .is_some_and(|stored| stored != &provenance)
            {
                return Err(UNAVAILABLE);
            }
            explicit &= fact.provenance.is_some();
            db(row.get(0))
        };
    let first = db(rows.next())?.ok_or(UNAVAILABLE)?;
    if check(first, RESERVED, None)? != root.position {
        return Err(UNAVAILABLE);
    }
    let explicit_publication = match (root.state, db(rows.next())?) {
        (FiniteExposureState::Reserved, None) => None,
        (FiniteExposureState::Released, Some(row)) => {
            check(row, RELEASED, Some(root.position))?;
            None
        }
        (FiniteExposureState::Published, Some(row)) => {
            let position = check(row, PUBLISHED, Some(root.position))?;
            explicit.then_some(position)
        }
        _ => return Err(UNAVAILABLE),
    };
    Ok(OriginalExposure {
        provenance,
        explicit_publication,
    })
}

fn payload(
    binding: &AgentBindingInfo,
    generation: &str,
    canonical_ref: &str,
    writer_epoch: u64,
    provenance: Option<FiniteExposureProvenance>,
    reservation_position: Option<u64>,
) -> Payload {
    Payload {
        generation: generation.to_owned(),
        canonical_ref: canonical_ref.to_owned(),
        domain_handle: binding.domain_handle.clone(),
        identity_handle: binding.identity_handle.clone(),
        project_handle: binding.project_handle.clone(),
        session_id: binding.session_id.clone(),
        branch_id: binding.branch_id.clone(),
        writer_epoch,
        provenance,
        reservation_position,
    }
}

// Private selection evidence; raw position callers receive only the public item.
#[derive(PartialEq, Eq)]
struct SelectedRoot {
    item: JobExposureListItem,
    session: String,
    branch: String,
    view: [u8; 32],
    // Agent state revision, or current workspace writer epoch for a finite host.
    owner_epoch: u64,
    reservation_writer: Option<u64>,
    producer: Option<String>,
}

#[derive(Clone, Copy)]
struct RootRange<'a> {
    cancel: Option<&'a aw_agent_core::CancellationToken>,
    // Only the raw seek excludes an entire position rather than one tuple.
    before: Option<(u64, Option<&'a str>)>,
    // None only for the raw reservation-position seek.
    published_through: Option<StorePos>,
}

// Check the raw slice before *any* closure probes; corrupt projections may
// violate the normal reservation cap. OFFSET visits at most MAX_EXPOSURES+1
// index entries even if every released reservation was marked published.
const OVERSIZED_SLICE_SQL: &str =
    "SELECT EXISTS(SELECT 1 FROM job_exposure_current INDEXED BY job_exposure_finite_page
    WHERE kind='finite' AND domain_handle=?1 AND identity_handle=?2 AND project_handle=?3
      AND generation=?4 AND state='published' LIMIT 1 OFFSET ?5)";

fn require_bounded_publications(
    c: &rusqlite::Connection,
    binding: &AgentBindingInfo,
    generation: &str,
) -> Result<()> {
    let mut slice = db(c.prepare_cached(OVERSIZED_SLICE_SQL))?;
    let oversized: bool = db(slice.query_row(
        params![
            binding.domain_handle,
            binding.identity_handle,
            binding.project_handle,
            generation,
            MAX_EXPOSURES
        ],
        |row| row.get(0),
    ))?;
    if oversized {
        return Err(Error::Limit("finite publication slice exceeds capacity"));
    }
    Ok(())
}

fn visible_projection_page(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    binding: &AgentBindingInfo,
    kind: &str,
    generation: &str,
    range: RootRange<'_>,
    limit: usize,
) -> Result<Vec<SelectedRoot>> {
    let actor_user = crate::user_for_principal(c, actor)?;
    let (mut ceiling, mut after) = match range.before {
        Some((position, reference)) => {
            let position = i64::try_from(position)
                .map_err(|_| Error::Denied("invalid mixed Job exposure page cursor"))?;
            (
                position - i64::from(reference.is_none()),
                reference.map(str::to_owned),
            )
        }
        None => (i64::MAX, None),
    };
    let through = range.published_through.map(StorePos::get);
    if let Some(head) = through {
        ceiling = ceiling.min(head as i64);
    }
    let batch = limit.clamp(32, 257);
    let mut out = Vec::with_capacity(limit);
    macro_rules! visible_page {
        ($source:expr) => { concat!("WITH exposure AS (", $source, ")
        SELECT e.canonical_ref,e.page_position,e.session_id,e.branch_id,
                CASE WHEN e.kind='agent' THEN a.rev ELSE (
                    SELECT w.writer_epoch FROM sessions s JOIN workspace_writer_state w ON w.workspace_id=s.workspace_id WHERE s.id=e.session_id
                ) END,e.producer,e.writer_epoch,
                a.domain_handle=e.domain_handle AND a.identity_handle=e.identity_handle
                    AND a.project_handle=e.project_handle, a.agent_handle
             FROM exposure e
             JOIN agent_state_current a
               ON a.session_id=e.session_id AND a.branch_id=e.branch_id
             WHERE e.domain_handle=?1
               AND e.identity_handle=?2
               AND e.project_handle=?3
               AND e.kind=?4 AND e.generation=?5 AND e.state='published'
               AND e.position<=?6
               AND e.page_position<=?6
               AND (e.page_position<?6 OR ?9 IS NULL OR e.canonical_ref>?9)
               AND ?7 IS NOT NULL
               AND (
                    (a.owner_kind='user' AND a.owner_handle=?7)
                    OR (a.owner_kind='group' AND EXISTS(
                        SELECT 1
                        FROM principal_group_members m
                        JOIN principal_groups g
                          ON g.domain_id=m.domain_id AND g.principal_handle=m.group_handle
                         AND g.deleted_at IS NULL
                        JOIN domain_principals dp
                          ON dp.domain_id=m.domain_id AND dp.principal_handle=m.group_handle
                         AND dp.kind='group' AND dp.status='active'
                        WHERE m.domain_id=a.domain_handle AND m.group_handle=a.owner_handle
                          AND m.member_handle=?7 AND m.state='active'
                    ))
                    OR EXISTS(
                        SELECT 1 FROM agent_acl_current p
                        WHERE p.session_id=e.session_id AND p.branch_id=e.branch_id
                          AND p.principal_kind='user' AND p.principal_handle=?7
                          AND p.can_view=1
                    )
                    OR EXISTS(
                        SELECT 1
                        FROM agent_acl_current p
                        JOIN principal_group_members m
                          ON m.domain_id=a.domain_handle AND m.group_handle=p.principal_handle
                         AND m.member_handle=?7 AND m.state='active'
                        JOIN principal_groups g
                          ON g.domain_id=m.domain_id AND g.principal_handle=m.group_handle
                         AND g.deleted_at IS NULL
                        JOIN domain_principals dp
                          ON dp.domain_id=m.domain_id AND dp.principal_handle=m.group_handle
                         AND dp.kind='group' AND dp.status='active'
                        WHERE p.session_id=e.session_id AND p.branch_id=e.branch_id
                          AND p.principal_kind='group' AND p.can_view=1
                    )
               )
             ORDER BY e.page_position DESC,e.canonical_ref
             LIMIT ?8") };
    }
    let query = if kind == "finite" && through.is_some() {
        require_bounded_publications(c, binding, generation)?;
        visible_page!(finite_publication_source!())
    } else {
        visible_page!(
            "SELECT e.*,e.position AS page_position, CASE WHEN e.kind='finite' THEN
           (SELECT r.actor FROM commit_log r WHERE r.seq=e.position) END AS producer
           FROM job_exposure_current e"
        )
    };
    let mut query = db(c.prepare_cached(query))?;
    while out.len() < limit {
        let rows = db(query.query_map(
            params![
                binding.domain_handle,
                binding.identity_handle,
                binding.project_handle,
                kind,
                generation,
                ceiling,
                actor_user,
                batch as i64,
                after,
            ],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, u64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, u64>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<u64>>(6)?,
                    row.get::<_, bool>(7)?,
                    row.get::<_, String>(8)?,
                ))
            },
        ))?;
        let mut fetched = 0usize;
        for row in rows {
            if range.cancel.is_some_and(|c| c.is_cancelled()) {
                return Err(Error::Cancelled);
            }
            let (
                canonical_ref,
                position,
                session_id,
                branch_id,
                owner_epoch,
                producer,
                reservation_writer,
                project_matches,
                agent,
            ) = db(row)?;
            fetched += 1;
            if fetched == batch {
                ceiling = position as i64;
                after = Some(canonical_ref.clone());
            }
            match crate::agent_owner::authorize_access(
                c,
                actor,
                crate::agent_owner::AgentKey::new(&session_id, &branch_id),
                crate::SessionParticipationAction::View,
            ) {
                Ok(access) => {
                    if !project_matches || (kind == "finite") != producer.is_some() {
                        return Err(Error::Storage("invalid mixed Job exposure owner"));
                    }
                    if kind == "finite" {
                        validate_owner_ref(binding, &agent, &canonical_ref)?;
                    } else if canonical_ref
                        != agent_ref(
                            &binding.domain_handle,
                            &binding.identity_handle,
                            &binding.project_handle,
                            &agent,
                        )
                    {
                        return Err(Error::Storage("Agent exposure does not match its owner"));
                    }
                    out.push(SelectedRoot {
                        item: JobExposureListItem {
                            canonical_ref,
                            position,
                        },
                        session: session_id,
                        branch: branch_id,
                        view: access.access_generation,
                        owner_epoch,
                        reservation_writer,
                        producer,
                    });
                }
                // As for direct children, a per-target disclosure bound
                // cannot distinguish a private Agent from an absent one.
                Err(Error::Denied(_) | Error::Limit(_)) => {}
                Err(error) => return Err(error),
            }
            if out.len() == limit {
                break;
            }
        }
        if out.len() == limit || fetched < batch {
            break;
        }
    }
    Ok(out)
}

fn mixed_projection_page(
    tx: &rusqlite::Transaction<'_>,
    actor: &PrincipalId,
    actual: &AgentBindingInfo,
    generation: &str,
    range: RootRange<'_>,
    limit: usize,
) -> Result<Vec<SelectedRoot>> {
    let mut rows = visible_projection_page(tx, actor, actual, "agent", "", range, limit)?;
    rows.extend(visible_projection_page(
        tx, actor, actual, "finite", generation, range, limit,
    )?);
    rows.sort_unstable_by(|a, b| {
        b.item
            .position
            .cmp(&a.item.position)
            .then_with(|| a.item.canonical_ref.cmp(&b.item.canonical_ref))
    });
    rows.truncate(limit);
    Ok(rows)
}

impl SessionStore {
    pub fn agent_binding_by_handles(
        &self,
        actor: &PrincipalId,
        domain_handle: &str,
        identity_handle: &str,
        project_handle: &str,
        agent_handle: &str,
    ) -> Result<AgentBindingInfo> {
        for value in [domain_handle, identity_handle, project_handle, agent_handle] {
            crate::validate_agent_handle_component(value)?;
        }
        let canonical_ref = agent_ref(domain_handle, identity_handle, project_handle, agent_handle);
        self.read_agent_snapshot(|tx| {
            let (session, branch) = crate::agent_owner::key_for_ref(tx, &canonical_ref)?;
            agent_binding_in(tx, actor, &session, &branch)
        })
    }

    /// Live Store seek in descending exposure order. Each call reads one snapshot;
    /// `before` is an exclusive position, not a publication cut or an access grant.
    /// A reservation published between calls can appear below an earlier position.
    /// For fixed-cut Jobs traversal use [`JobRootPager::page`].
    pub fn job_exposure_page(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        generation: &str,
        before: Option<u64>,
        limit: usize,
    ) -> Result<Vec<JobExposureListItem>> {
        validate_generation(generation)?;
        if limit == 0 || limit > 257 {
            return Err(Error::Limit("invalid mixed Job exposure page limit"));
        }
        if before == Some(0) {
            return Err(Error::Denied("invalid mixed Job exposure page cursor"));
        }
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let actual = authoritative_binding(&tx, actor, binding)?;
        let rows = mixed_projection_page(
            &tx,
            actor,
            &actual,
            generation,
            RootRange {
                before: before.map(|position| (position, None)),
                published_through: None,
                cancel: None,
            },
            limit,
        )?;
        db(tx.commit())?;
        Ok(rows.into_iter().map(|r| r.item).collect())
    }

    pub fn finite_job_exposure_reserve(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        generation: &str,
        canonical_ref: &str,
        capacity: usize,
    ) -> Result<FiniteExposure> {
        self.reserve_exposure(actor, binding, generation, canonical_ref, capacity, false)
    }

    /// A newly allocated finite host identity must not adopt a reservation or
    /// publication from a different manager, even for the same actor and ref.
    pub fn finite_job_exposure_reserve_new(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        generation: &str,
        canonical_ref: &str,
        capacity: usize,
    ) -> Result<FiniteExposure> {
        self.reserve_exposure(actor, binding, generation, canonical_ref, capacity, true)
    }

    fn reserve_exposure(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        generation: &str,
        canonical_ref: &str,
        capacity: usize,
        fresh: bool,
    ) -> Result<FiniteExposure> {
        validate_generation(generation)?;
        if capacity == 0 || capacity > MAX_EXPOSURES {
            return Err(Error::Limit("invalid finite Job exposure capacity"));
        }
        validate_ref(binding, canonical_ref)?;
        let key = entity_key(generation, canonical_ref);
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let actual = authoritative_binding(&tx, actor, binding)?;
        let writer =
            workspace_writer::require_workspace_writer_for_session(&tx, &actual.session_id)?;

        if let Some(existing) = latest(&tx, generation, canonical_ref)? {
            if existing.domain_handle != actual.domain_handle
                || existing.identity_handle != actual.identity_handle
                || existing.project_handle != actual.project_handle
                || existing.session_id != actual.session_id
                || existing.branch_id != actual.branch_id
            {
                return Err(Error::Denied(
                    "finite Job exposure identity was reused across owners",
                ));
            }
            original_exposure(&tx, &existing, actor.as_str())?;
            if fresh {
                return Err(Error::Conflict("finite Job exposure ref already reserved"));
            }
            return match existing.state {
                FiniteExposureState::Reserved | FiniteExposureState::Published => Ok(existing),
                FiniteExposureState::Released => Err(Error::Conflict(
                    "released finite Job exposure ref cannot be reserved again",
                )),
            };
        }

        require_no_exposure_history(&tx, &key)?;
        let agent = crate::agent_owner::AgentKey::new(&actual.session_id, &actual.branch_id);
        if crate::agent_owner::lifecycle(&tx, agent)?.0 != "open" {
            return Err(Error::Denied("Agent is closing or closed"));
        }
        let active: u64 = db(tx.query_row(
            "SELECT COUNT(*) FROM job_exposure_current
             WHERE kind='finite' AND generation=?1
               AND domain_handle=?2 AND identity_handle=?3 AND project_handle=?4
               AND state IN ('reserved','published')",
            params![
                generation,
                actual.domain_handle,
                actual.identity_handle,
                actual.project_handle,
            ],
            |row| row.get(0),
        ))?;
        if active >= capacity as u64 {
            return Err(Error::Limit(
                "project finite Job exposure recoverability capacity exhausted",
            ));
        }

        let txid = durability::tx_id()?;
        let provenance = provenance_from_ref(canonical_ref, actor.as_str())?;
        let encoded = serde_json::to_value(payload(
            &actual,
            generation,
            canonical_ref,
            writer.writer_epoch,
            Some(provenance),
            None,
        ))
        .map_err(|_| Error::Storage("cannot encode finite Job exposure reservation"))?;
        let position = durability::commit_event_position(
            &tx,
            &txid,
            RESERVED,
            ENTITY,
            &key,
            Some(actor),
            encoded,
        )?;
        db(tx.commit())?;
        Ok(FiniteExposure {
            canonical_ref: canonical_ref.to_owned(),
            position: position.get(),
            state: FiniteExposureState::Reserved,
            generation: generation.to_owned(),
            domain_handle: actual.domain_handle,
            identity_handle: actual.identity_handle,
            project_handle: actual.project_handle,
            session_id: actual.session_id,
            branch_id: actual.branch_id,
            writer_epoch: writer.writer_epoch,
        })
    }

    /// Pin a routed finite Job's layout for in-process work or managed Process teardown.
    /// The original reservation's writer must still own admission. Not a writer lease.
    pub fn hold_finite_native_layout(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        generation: &str,
        canonical_ref: &str,
        tool_root: &std::path::Path,
    ) -> Result<crate::SandboxLayoutUse> {
        self.prepare_finite_native_worker(actor, binding, generation, canonical_ref, tool_root)
            .map(|(pin, _)| pin)
    }

    /// Pin through worker exit. Recheck the original grant at worker entry;
    /// do not hold the Store connection during filesystem work.
    pub fn prepare_finite_native_worker(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        generation: &str,
        canonical_ref: &str,
        tool_root: &std::path::Path,
    ) -> Result<(
        crate::SandboxLayoutUse,
        impl FnOnce() -> Result<()> + Send + 'static,
    )> {
        validate_generation(generation)?;
        validate_ref(binding, canonical_ref)?;
        let agent = crate::agent_owner::AgentKey::new(&binding.session_id, &binding.branch_id);
        let (pin, owner) = self.hold_ambient_sandbox_layout(agent, tool_root, |tx| {
            let owner = require_finite_layout_owner(tx, actor, binding, generation, canonical_ref)?;
            owner.require_available_in(tx)?;
            Ok(owner)
        })?;
        let store = self.clone();
        Ok((pin, move || owner.with_admission(&store, || {})))
    }

    /// Select the original Actor and Job for the local spawn lane. No
    /// durable descendant claim or release evidence.
    pub fn prepare_finite_process_launch(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        generation: &str,
        canonical_ref: &str,
    ) -> Result<FiniteProcessLaunch> {
        validate_generation(generation)?;
        validate_ref(binding, canonical_ref)?;
        if self.inner.mode == crate::StoreMode::TrustedLocalDirect {
            return Err(Error::Denied(
                "finite Process launch requires a single Store owner",
            ));
        }
        let mut conn = self.coordination_connection()?;
        crate::coordination::validate_ordinary_access(&conn)?;
        let tx = db(conn.transaction())?;
        let owner = require_finite_layout_owner(&tx, actor, binding, generation, canonical_ref)?;
        owner.require_available_in(&tx)?;
        Ok(FiniteProcessLaunch {
            store: self.clone(),
            owner,
        })
    }

    /// Pin the exact finite node's layout before launching a Process under
    /// a trusted closed-descendant policy. This does not grant launch authority.
    pub fn claim_finite_process_layout(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        generation: &str,
        canonical_ref: &str,
        coordinate: u32,
        tool_root: &std::path::Path,
    ) -> Result<crate::FiniteProcessLayoutUse> {
        use crate::sandbox_owner::{layout_process, layout_use};
        validate_generation(generation)?;
        validate_ref(binding, canonical_ref)?;
        if coordinate == 0 || self.inner.mode == crate::StoreMode::TrustedLocalDirect {
            return Err(Error::Denied("invalid finite Process layout owner"));
        }
        let process = self.process_identity()?;
        let mut conn = self.coordination_connection()?;
        crate::coordination::validate_ordinary_access(&conn)?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let owner = require_finite_layout_owner(&tx, actor, binding, generation, canonical_ref)?;
        owner.require_available_in(&tx)?;
        let agent = crate::agent_owner::AgentKey::new(&binding.session_id, &binding.branch_id);
        let (root, cwd) = layout_use::require_ambient_admission_in(&tx, agent)?;
        if tool_root != std::path::Path::new(&root) {
            return Err(Error::Denied(
                "finite Process root differs from its Store layout",
            ));
        }
        let node = format!("{generation}:{canonical_ref}/n:{coordinate}");
        let claim = layout_process::Claim::acquire_in(&tx, process, root, cwd, &node)?;
        db(tx.commit())?;
        Ok(claim.bind(self.clone(), owner))
    }

    /// Recover a lost router namespace for one known canonical Job, never
    /// the newest of several generations. The selector proves neither
    /// publication nor Process release. Only the original Actor and writer
    /// may recover it through the exclusive Store owner.
    pub fn finite_job_recovery_generation(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        canonical_ref: &str,
    ) -> Result<String> {
        const UNAVAILABLE: Error =
            Error::Denied("unique finite Job recovery generation unavailable");
        if self.inner.mode != crate::StoreMode::OwnerLock {
            return Err(UNAVAILABLE);
        }
        validate_ref(binding, canonical_ref)?;
        self.read_agent_snapshot(|tx| {
            // Seek the Project across namespaces. Include released reservations:
            // exposure retirement says nothing about physical layout custody.
            let mut query = db(tx.prepare_cached(
                "SELECT generation FROM job_exposure_current INDEXED BY job_exposure_finite_page
                 WHERE kind='finite' AND domain_handle=?1 AND identity_handle=?2
                   AND project_handle=?3 AND canonical_ref=?4 LIMIT 2",
            ))?;
            let mut rows = db(query.query(params![
                binding.domain_handle,
                binding.identity_handle,
                binding.project_handle,
                canonical_ref
            ]))?;
            let row = db(rows.next())?.ok_or(UNAVAILABLE)?;
            let generation: String = db(row.get(0))?;
            if db(rows.next())?.is_some() {
                return Err(UNAVAILABLE);
            }
            validate_generation(&generation)?;
            match require_finite_layout_owner(tx, actor, binding, &generation, canonical_ref) {
                Ok(owner) => Ok(owner.generation),
                Err(Error::Denied(_)) => Err(UNAVAILABLE),
                Err(error) => Err(error),
            }
        })
    }

    /// Release the original node's unarmed layout reservation after an owner
    /// restart, or confirm the same already released reservation. The
    /// persisted pre-launch state is positive no-start proof; armed, legacy
    /// and missing claims are refused. Does not settle or rerun the Job.
    pub fn release_unarmed_finite_process_layout(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        generation: &str,
        canonical_ref: &str,
        coordinate: u32,
    ) -> Result<()> {
        self.release_finite_process_layout(
            actor,
            binding,
            generation,
            canonical_ref,
            coordinate,
            FiniteLayoutRecovery::Unarmed,
        )
    }

    /// Offline recovery by the original Actor and writer. Operator confirmation
    /// additionally requires current Manage; it resolves only an armed or legacy
    /// layout hazard, never the Job, command outcome or another owner's claims.
    pub fn release_finite_process_layout(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        generation: &str,
        canonical_ref: &str,
        coordinate: u32,
        recovery: FiniteLayoutRecovery,
    ) -> Result<()> {
        use crate::agent_owner::{self, AgentKey, AgentPermission};
        use crate::sandbox_owner::{layout_process, layout_use};
        validate_generation(generation)?;
        validate_ref(binding, canonical_ref)?;
        if coordinate == 0 || self.inner.mode != crate::StoreMode::OwnerLock {
            return Err(Error::Denied(
                "finite Process layout recovery requires the exclusive Store owner",
            ));
        }
        let process = self.coordinated_process()?;
        let mut conn = self.coordination_connection()?;
        crate::coordination::validate_ordinary_access(&conn)?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        require_finite_layout_owner(&tx, actor, binding, generation, canonical_ref)?;
        let operator = match recovery {
            FiniteLayoutRecovery::Unarmed => None,
            FiniteLayoutRecovery::OperatorConfirmedQuiescent => {
                let agent = AgentKey::new(&binding.session_id, &binding.branch_id);
                agent_owner::authorize_permission(&tx, actor, agent, AgentPermission::Manage)?;
                crate::resources::project::require_active_agent_project(&tx, agent)?;
                Some(actor)
            }
        };
        let (root, cwd) = layout_use::backing_paths_in(&tx, &binding.session_id)?;
        let node = format!("{generation}:{canonical_ref}/n:{coordinate}");
        layout_process::release_in(&tx, &process, &root, &cwd, &node, operator)?;
        db(tx.commit())
    }

    pub fn finite_job_exposure_publish(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        generation: &str,
        canonical_ref: &str,
    ) -> Result<FiniteExposure> {
        validate_generation(generation)?;
        validate_ref(binding, canonical_ref)?;
        let key = entity_key(generation, canonical_ref);
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let actual = authoritative_binding(&tx, actor, binding)?;
        let writer =
            workspace_writer::require_workspace_writer_for_session(&tx, &actual.session_id)?;
        let existing = latest(&tx, generation, canonical_ref)?
            .ok_or(Error::Denied("finite Job exposure reservation is missing"))?;
        if existing.session_id != actual.session_id
            || existing.branch_id != actual.branch_id
            || existing.writer_epoch != writer.writer_epoch
        {
            return Err(Error::Denied(
                "finite Job exposure writer/owner changed before publication",
            ));
        }
        let provenance = original_exposure(&tx, &existing, actor.as_str())?.provenance;
        match existing.state {
            FiniteExposureState::Published => return Ok(existing),
            FiniteExposureState::Released => {
                return Err(Error::Conflict(
                    "released finite Job exposure cannot be published",
                ))
            }
            FiniteExposureState::Reserved => {}
        }

        let txid = durability::tx_id()?;
        let encoded = serde_json::to_value(payload(
            &actual,
            generation,
            canonical_ref,
            existing.writer_epoch,
            Some(provenance),
            Some(existing.position),
        ))
        .map_err(|_| Error::Storage("cannot encode finite Job exposure publication"))?;
        durability::commit_event(&tx, &txid, PUBLISHED, ENTITY, &key, Some(actor), encoded)?;
        db(tx.commit())?;
        Ok(FiniteExposure {
            state: FiniteExposureState::Published,
            ..existing
        })
    }

    /// Publish the result and settlement of one exposed finite root, observed by its
    /// original runtime. Both names belong to the same terminal transition.
    pub fn finite_job_events_settled(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        generation: &str,
        canonical_ref: &str,
    ) -> Result<()> {
        validate_generation(generation)?;
        validate_ref(binding, canonical_ref)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let actual = authoritative_binding(&tx, actor, binding)?;
        let writer =
            workspace_writer::require_workspace_writer_for_session(&tx, &actual.session_id)?;
        let exposure = latest(&tx, generation, canonical_ref)?
            .ok_or(Error::Denied("finite Event source is unavailable"))?;
        if exposure.state != FiniteExposureState::Published
            || exposure.session_id != actual.session_id
            || exposure.branch_id != actual.branch_id
            || exposure.writer_epoch != writer.writer_epoch
        {
            return Err(Error::Denied(
                "finite Event source is not a current publication",
            ));
        }
        let provenance = original_exposure(&tx, &exposure, actor.as_str())?.provenance;

        // These are the only system Events on a finite root. The existing
        // source counter records the one terminal transition across replay,
        // including causal-budget suppression and projection retention.
        if crate::event_source::next_event_revision(&tx, canonical_ref)? == 1 {
            use crate::event_source::{emit_from, SystemEvent, SystemOrigin};
            emit_from(
                &tx,
                canonical_ref,
                SystemOrigin::Source(actor, Some(provenance.original_turn)),
                &[SystemEvent::new("result"), SystemEvent::new("settled")],
            )?;
        }
        db(tx.commit())
    }

    pub fn finite_job_exposure_release_unpublished(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        generation: &str,
        canonical_ref: &str,
    ) -> Result<()> {
        validate_generation(generation)?;
        validate_ref(binding, canonical_ref)?;
        let key = entity_key(generation, canonical_ref);
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let actual = authoritative_binding(&tx, actor, binding)?;
        let existing = match latest(&tx, generation, canonical_ref)? {
            None => {
                require_no_exposure_history(&tx, &key)?;
                db(tx.commit())?;
                return Ok(());
            }
            Some(existing) => existing,
        };
        let provenance = original_exposure(&tx, &existing, actor.as_str())?.provenance;
        match existing.state {
            FiniteExposureState::Released => {
                db(tx.commit())?;
                return Ok(());
            }
            FiniteExposureState::Published => {
                return Err(Error::Conflict(
                    "published finite Job exposure cannot be released as hidden",
                ))
            }
            FiniteExposureState::Reserved => {}
        }
        if existing.session_id != actual.session_id || existing.branch_id != actual.branch_id {
            return Err(Error::Denied("finite Job exposure release owner changed"));
        }
        let txid = durability::tx_id()?;
        let encoded = serde_json::to_value(payload(
            &actual,
            generation,
            canonical_ref,
            existing.writer_epoch,
            Some(provenance),
            Some(existing.position),
        ))
        .map_err(|_| Error::Storage("cannot encode finite Job exposure release"))?;
        durability::commit_event(&tx, &txid, RELEASED, ENTITY, &key, Some(actor), encoded)?;
        db(tx.commit())?;
        Ok(())
    }

    /// Live Project seek in reservation order, filtered by each owning
    /// Agent's current View. A caller binding is not a Project-wide grant.
    pub fn finite_job_exposures(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        generation: &str,
        limit: usize,
    ) -> Result<Vec<FiniteExposure>> {
        validate_generation(generation)?;
        if limit == 0 || limit > MAX_EXPOSURES {
            return Err(Error::Limit("invalid finite Job exposure list limit"));
        }
        self.read_agent_snapshot(|tx| {
            let actual = authoritative_binding(tx, actor, binding)?;
            let rows = visible_projection_page(
                tx,
                actor,
                &actual,
                "finite",
                generation,
                RootRange {
                    before: None,
                    published_through: None,
                    cancel: None,
                },
                limit,
            )?;
            rows.into_iter()
                .map(|row| {
                    Ok(FiniteExposure {
                        canonical_ref: row.item.canonical_ref,
                        position: row.item.position,
                        state: FiniteExposureState::Published,
                        generation: generation.to_owned(),
                        domain_handle: actual.domain_handle.clone(),
                        identity_handle: actual.identity_handle.clone(),
                        project_handle: actual.project_handle.clone(),
                        session_id: row.session,
                        branch_id: row.branch,
                        writer_epoch: row
                            .reservation_writer
                            .ok_or(Error::Storage("missing finite Job reservation writer"))?,
                    })
                })
                .collect()
        })
    }

    pub fn agent_job_exposure_position(
        &self,
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
    ) -> Result<u64> {
        self.read_agent_snapshot(|tx| {
            let actual = authoritative_binding(tx, actor, binding)?;
            db(tx
                .query_row(
                    "SELECT position FROM job_exposure_current
                 WHERE kind='agent' AND generation='' AND state='published'
                   AND canonical_ref=?1 AND session_id=?2 AND branch_id=?3",
                    params![root_ref(&actual), actual.session_id, actual.branch_id],
                    |row| row.get(0),
                )
                .optional())?
            .ok_or(Error::Storage(
                "Agent creation exposure position is unavailable",
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AgentAdmission, SessionBinding};
    use aw_store_api::SessionBackend;
    use std::path::PathBuf;

    fn binding() -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from("/tmp"),
            tool_root: PathBuf::from("/tmp"),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    #[test]
    fn close_requires_original_finite_settlement_across_reservation_and_publication() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let (session, branch) = store.create(&actor, "finite close", binding()).unwrap();
        let binding = store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap();
        let agent = root_ref(&binding);
        let job = format!("{agent}/t:1/j:owned");
        let finish = || store.agent_finish_close(&actor, &agent);
        store
            .finite_job_exposure_reserve_new(&actor, &binding, "host", &job, 8)
            .unwrap();
        store.agent_request_close(&actor, &agent, None).unwrap();
        assert!(matches!(finish(), Err(Error::Conflict(_))));
        assert!(matches!(
            store.finite_job_exposure_reserve_new(
                &actor,
                &binding,
                "host",
                &format!("{agent}/t:1/j:late"),
                8
            ),
            Err(Error::Denied(_))
        ));
        store
            .finite_job_exposure_publish(&actor, &binding, "host", &job)
            .unwrap();
        assert!(matches!(finish(), Err(Error::Conflict(_))));
        store
            .finite_job_events_settled(&actor, &binding, "host", &job)
            .unwrap();
        assert_eq!(finish().unwrap().lifecycle, crate::AgentLifecycle::Closed);
    }

    #[test]
    fn finite_process_layout_release_is_independent_of_job_settlement_and_restart() {
        use aw_tools::filesystem::runner::ProcessReleaseEvidence;

        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let state = Temp(std::env::temp_dir().join(crate::id("aw-process-layout").unwrap()));
        let store = SessionStore::open(&state.0).unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let paths = SessionBinding {
            tool_root: PathBuf::from("/tmp/process"),
            ..binding()
        };
        let (session, branch) = store
            .create(&actor, "Process owner", paths.clone())
            .unwrap();
        let owner = store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap();
        let agent = root_ref(&owner);
        let project = agent.rsplit_once("/a:").unwrap().0;
        let alias = |root, cwd| SessionBinding {
            tool_root: PathBuf::from(root),
            working_directory: PathBuf::from(cwd),
            ..binding()
        };
        let first = store
            .sandbox_create_fresh(&actor, project, &alias("/tmp/alias", "/tmp"))
            .unwrap();
        let second = store
            .sandbox_create_fresh(&actor, project, &alias("/tmp/other-alias", "/tmp/."))
            .unwrap();
        let close = |store: &SessionStore, sandbox: &crate::SandboxSnapshot, id| {
            store.sandbox_close_host(
                &actor,
                project,
                &sandbox.canonical_ref,
                Some(sandbox.rev),
                id,
            )
        };
        let reserve = |job: &str| {
            store
                .finite_job_exposure_reserve_new(&actor, &owner, "host", job, 8)
                .unwrap();
        };
        let claim = |job: &str, coordinate, path: &std::path::Path| {
            store.claim_finite_process_layout(&actor, &owner, "host", job, coordinate, path)
        };
        let hold = |job: &str| {
            store.hold_finite_native_layout(&actor, &owner, "host", job, &paths.tool_root)
        };
        let job = format!("{agent}/t:1/j:process");
        reserve(&job);
        assert!(claim(&job, 1, &paths.working_directory).is_err());
        let no_start = claim(&job, 1, &paths.tool_root).unwrap();
        assert!(matches!(
            close(&store, &first, "first"),
            Err(Error::Conflict(
                "Sandbox layout still has unresolved Process custody"
            ))
        ));
        no_start
            .settle(Some(ProcessReleaseEvidence::NotStarted))
            .unwrap();
        assert!(
            claim(&job, 1, &paths.tool_root).is_err(),
            "no-start does not authorize replay"
        );
        let mut stale = claim(&job, 2, &paths.tool_root).unwrap();
        let prepared = hold(&job).unwrap();
        let local = store
            .prepare_finite_process_launch(&actor, &owner, "host", &job)
            .unwrap();
        // Model failback after claim: same local writer, different epoch.
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE workspace_writer_state SET writer_epoch=writer_epoch+1 WHERE workspace_id=?1",
                [&session.workspace_id],
            )
            .unwrap();
        assert!(matches!(stale.arm(), Err(Error::Conflict(_))));
        assert!(matches!(
            local.with_admission(|| panic!("a preparation pin cannot authorize a stale launch")),
            Err(Error::Conflict(_))
        ));
        drop(prepared);
        assert!(matches!(
            hold(&job),
            Err(Error::Denied("finite Job layout writer/owner changed"))
        ));
        // A rebuilt index cannot rebind the original reservation to the new writer.
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE job_exposure_current SET writer_epoch=writer_epoch+1
             WHERE kind='finite' AND generation='host' AND canonical_ref=?1",
                [&job],
            )
            .unwrap();
        assert!(matches!(hold(&job), Err(Error::Denied(_))));
        assert!(store
            .finite_job_recovery_generation(&actor, &owner, &job)
            .is_err());
        assert!(matches!(
            close(&store, &first, "first"),
            Err(Error::Conflict(
                "Sandbox layout still has unresolved Process custody"
            ))
        ));
        stale
            .settle(Some(ProcessReleaseEvidence::NotStarted))
            .unwrap();
        let retired = format!("{agent}/t:1/j:retired-before-arm");
        reserve(&retired);
        let mut retired_claim = claim(&retired, 1, &paths.tool_root).unwrap();
        store
            .finite_job_exposure_release_unpublished(&actor, &owner, "host", &retired)
            .unwrap();
        // A stale projection cannot revive a release while the node waits to spawn.
        let changed = store
            .connection()
            .unwrap()
            .execute(
                "UPDATE job_exposure_current SET state='reserved'
                 WHERE kind='finite' AND generation='host' AND canonical_ref=?1 AND state='released'",
                [&retired],
            )
            .unwrap();
        assert_eq!(changed, 1);
        let unavailable = "finite Job layout reservation is no longer runnable";
        assert!(matches!(retired_claim.arm(), Err(Error::Denied(msg)) if msg == unavailable));
        assert!(matches!(
            close(&store, &first, "first"),
            Err(Error::Conflict(
                "Sandbox layout still has unresolved Process custody"
            ))
        ));
        retired_claim
            .settle(Some(ProcessReleaseEvidence::NotStarted))
            .unwrap();
        close(&store, &first, "first").unwrap().unwrap();

        // Fresh work uses a new Job. Never update the old reservation's writer.
        let job = format!("{agent}/t:1/j:process-current");
        reserve(&job);
        let (pin, admit_worker) = store
            .prepare_finite_native_worker(&actor, &owner, "host", &job, &paths.tool_root)
            .unwrap();
        assert!(matches!(
            close(&store, &second, "second"),
            Err(Error::Conflict("Sandbox layout still has native workers"))
        ));
        let queued = store
            .prepare_finite_process_launch(&actor, &owner, "host", &job)
            .unwrap();
        // Same active principal after an authority rotation, not the same grant.
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE users SET security_epoch=security_epoch+1
             WHERE user_id=(SELECT owner_user_id FROM sessions WHERE id=?1)",
                [&session.id],
            )
            .unwrap();
        assert!(matches!(
            queued.with_admission(|| panic!("changed Actor must not reach spawn")),
            Err(Error::Denied("native layout Actor authority changed"))
        ));
        assert!(matches!(admit_worker(), Err(Error::Denied(_))));
        drop(pin);
        let mut held = claim(&job, 6, &paths.tool_root).unwrap();
        store
            .agent_admission(&actor, &agent, crate::AgentAdmission::Held, None)
            .unwrap();
        assert!(matches!(
            held.arm_with(|| panic!("held Agent must not reach spawn")),
            Err(Error::Denied("Agent admission is held"))
        ));
        assert!(matches!(
            close(&store, &second, "second"),
            Err(Error::Conflict(
                "Sandbox layout still has unresolved Process custody"
            ))
        ));
        held.settle(Some(ProcessReleaseEvidence::NotStarted))
            .unwrap();
        store
            .agent_admission(&actor, &agent, crate::AgentAdmission::Open, None)
            .unwrap();
        // Losing a reservation before arming is different from losing an
        // armed worker. Neither may be released from the Job's terminal fact.
        let pending = claim(&job, 2, &paths.tool_root).unwrap();
        assert!(store
            .release_unarmed_finite_process_layout(&actor, &owner, "host", &job, 2)
            .is_err());
        let node = format!("host:{job}/n:2");
        let reservation = format!("layout-unarmed-v1:{node}");
        let change_last = |store: &SessionStore, from: &str, to: &str| {
            store
                .connection()
                .unwrap()
                .execute(
                    "UPDATE local_coordination_leases SET run_id=?2 WHERE rowid=(
                       SELECT rowid FROM local_coordination_leases
                       WHERE scope_kind='execution' AND run_id=?1 ORDER BY rowid DESC LIMIT 1)",
                    params![from, to],
                )
                .unwrap()
        };
        // If only the cwd looks armed, roll back the root release too.
        // Both paths must still recover after reopen.
        assert_eq!(change_last(&store, &reservation, &node), 1);
        assert!(matches!(
            pending.settle(Some(ProcessReleaseEvidence::NotStarted)),
            Err(Error::Conflict(_))
        ));
        assert_eq!(change_last(&store, &node, &reservation), 1);
        let fresh_node = format!("host:{job}/n:7");
        assert_eq!(change_last(&store, &reservation, &fresh_node), 1);
        assert!(matches!(
            claim(&job, 7, &paths.tool_root),
            Err(Error::Conflict(
                "original Process layout claim already exists"
            ))
        ));
        assert_eq!(change_last(&store, &fresh_node, &reservation), 1);
        let mut fresh = claim(&job, 7, &paths.tool_root).unwrap();
        assert_eq!(change_last(&store, &reservation, &fresh_node), 1);
        assert!(matches!(
            fresh.arm(),
            Err(Error::Conflict(
                "finite Process layout claim has extra paths"
            ))
        ));
        assert_eq!(change_last(&store, &fresh_node, &reservation), 1);
        // Publication, unlike release, keeps a queued node runnable.
        store
            .finite_job_exposure_publish(&actor, &owner, "host", &job)
            .unwrap();
        fresh
            .arm_with(|| {
                assert!(
                    store.inner.conn.try_lock().is_err(),
                    "retain writer exclusion through spawn"
                );
            })
            .unwrap();
        fresh
            .settle(Some(ProcessReleaseEvidence::NotStarted))
            .unwrap();

        let mut armed = claim(&job, 3, &paths.tool_root).unwrap();
        armed.arm().unwrap();
        let extra = format!("layout-unarmed-v1:host:{job}/n:3");
        assert_eq!(change_last(&store, &reservation, &extra), 1);
        assert!(matches!(
            armed.settle(Some(ProcessReleaseEvidence::ClosedScopeEmpty)),
            Err(Error::Conflict(
                "finite Process layout claim has extra paths"
            ))
        ));
        assert_eq!(change_last(&store, &extra, &reservation), 1);
        let mut late = claim(&job, 4, &paths.tool_root).unwrap();
        store
            .finite_job_events_settled(&actor, &owner, "host", &job)
            .unwrap();
        assert!(matches!(late.arm(), Err(Error::Denied(msg)) if msg == unavailable));
        assert!(matches!(hold(&job), Err(Error::Denied(msg)) if msg == unavailable));
        assert!(
            matches!(claim(&job, 5, &paths.tool_root), Err(Error::Denied(msg)) if msg == unavailable)
        );
        late.settle(Some(ProcessReleaseEvidence::NotStarted))
            .unwrap();
        drop(store);

        let reopened = SessionStore::open(&state.0).unwrap();
        // Model a mixed durable set: cwd was marked armed, but the earlier
        // root row still looks unarmed. Neither may be partially released.
        assert_eq!(change_last(&reopened, &reservation, &node), 1);
        assert!(matches!(
            reopened.release_unarmed_finite_process_layout(&actor, &owner, "host", &job, 2),
            Err(Error::Conflict(
                "exact unarmed finite Process layout hazard is unavailable"
            ))
        ));
        let confirm = |store: &SessionStore, coordinate| {
            store.release_finite_process_layout(
                &actor,
                &owner,
                "host",
                &job,
                coordinate,
                FiniteLayoutRecovery::OperatorConfirmedQuiescent,
            )
        };
        assert!(confirm(&reopened, 2).is_err(), "mixed arm state");
        let hazards = || -> u64 {
            reopened
                .connection()
                .unwrap()
                .query_row(
                    "SELECT count(*) FROM local_coordination_leases
                     WHERE scope_kind='execution' AND state='hazard' AND run_id IN (?1, ?2)",
                    params![reservation, node],
                    |row| row.get(0),
                )
                .unwrap()
        };
        assert_eq!(
            hazards(),
            2,
            "a refused mixed set releases neither layout path"
        );
        assert_eq!(change_last(&reopened, &node, &reservation), 1);

        // Both expected paths are unarmed, but another armed row identifies
        // this Node. Do not report a complete no-start release for the subset.
        let other_node = format!("host:{job}/n:3");
        assert_eq!(change_last(&reopened, &other_node, &node), 1);
        assert!(matches!(
            reopened.release_unarmed_finite_process_layout(&actor, &owner, "host", &job, 2),
            Err(Error::Conflict(
                "finite Process layout claim has extra paths"
            ))
        ));
        assert_eq!(hazards(), 3);
        assert_eq!(change_last(&reopened, &node, &other_node), 1);
        let original = reopened
            .finite_job_recovery_generation(&actor, &owner, &job)
            .unwrap();
        assert_eq!(original, "host");
        // A second generation cannot shadow the original, even after
        // withdrawing its own unpublished reservation.
        reopened
            .finite_job_exposure_reserve_new(&actor, &owner, "replacement", &job, 8)
            .unwrap();
        reopened
            .finite_job_exposure_release_unpublished(&actor, &owner, "replacement", &job)
            .unwrap();
        assert!(reopened
            .finite_job_recovery_generation(&actor, &owner, &job)
            .is_err());
        reopened
            .release_unarmed_finite_process_layout(&actor, &owner, &original, &job, 2)
            .unwrap();
        drop(reopened);
        let reopened = SessionStore::open(&state.0).unwrap();
        reopened
            .release_unarmed_finite_process_layout(&actor, &owner, "host", &job, 2)
            .unwrap();
        assert!(reopened
            .claim_finite_process_layout(&actor, &owner, "host", &job, 2, &paths.tool_root)
            .is_err());
        assert!(matches!(
            reopened.release_unarmed_finite_process_layout(&actor, &owner, "host", &job, 3),
            Err(Error::Conflict(
                "exact unarmed finite Process layout hazard is unavailable"
            ))
        ));
        assert!(matches!(
            close(&reopened, &second, "second"),
            Err(Error::Conflict(
                "Sandbox layout still has unresolved Process custody"
            ))
        ));
        let conn = reopened.connection().unwrap();
        let releases: u64 = conn
            .query_row(
                "SELECT count(*) FROM local_coordination_events WHERE kind='lease.released'
             AND json_extract(payload_json,'$.run_id')=?1",
                [format!("host:{job}/n:2")],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(releases, 2, "one release per retained layout path");
        let (key, generation) = conn
            .query_row(
                "SELECT scope_key,generation FROM local_coordination_leases
             WHERE scope_key GLOB 'layout-process:*' AND state='hazard' AND run_id=?1 LIMIT 1",
                [format!("host:{job}/n:3")],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, u64>(1)?)),
            )
            .unwrap();
        drop(conn);
        assert!(matches!(
            reopened.resolve_local_execution_hazard(&key, generation, "operator note"),
            Err(Error::Denied(_))
        ));
        confirm(&reopened, 3).unwrap();
        confirm(&reopened, 3).unwrap();
        close(&reopened, &second, "second").unwrap().unwrap();
        let resolutions: u64 = reopened
            .connection()
            .unwrap()
            .query_row(
                "SELECT count(*) FROM local_coordination_events WHERE kind='lease.hazard_resolved'
                 AND json_extract(payload_json,'$.run_id')=?1
                 AND json_extract(payload_json,'$.operator')=?2
                 AND json_extract(payload_json,'$.operator_confirmed_quiescent')=1
                 AND json_type(payload_json,'$.process_release') IS NULL",
                params![other_node, actor.as_str()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            resolutions, 2,
            "one manual resolution per path, no invented proof"
        );
    }

    #[test]
    fn finite_settlement_replays_one_public_event_pair_and_delivers_only_to_other_agents() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let make_agent = |name| {
            let (session, branch) = store.create(&actor, name, binding()).unwrap();
            store
                .agent_binding(&actor, &session.id, &branch.id)
                .unwrap()
        };
        let source = make_agent("source");
        let source_ref = root_ref(&source);
        let recipient_binding = make_agent("recipient");
        let recipient = root_ref(&recipient_binding);
        let job = format!("{source_ref}/t:1/j:fast");
        let subject = aw_tools::event_subject::EventSubject::from_resource_ref(&job, "settled")
            .unwrap()
            .into_string();
        for target in [&recipient, &source_ref] {
            store
                .events_subscribe(&actor, &subject, target, true)
                .unwrap();
        }
        store
            .finite_job_exposure_reserve_new(&actor, &source, "host", &job, 8)
            .unwrap();
        let settle = || store.finite_job_events_settled(&actor, &source, "host", &job);
        assert!(settle().is_err());
        store
            .finite_job_exposure_publish(&actor, &source, "host", &job)
            .unwrap();
        settle().unwrap();
        settle().unwrap();
        assert!(store
            .finite_job_events_settled(&actor, &source, "other-host", &job)
            .is_err());

        let delivered = store
            .deliver_current_event_for_test(&recipient, &subject, 16)
            .unwrap();
        assert_eq!(delivered.ready_inputs.len(), 1);
        let rule = store
            .events_subscriptions_list(&actor, &recipient, None, 1)
            .unwrap()
            .remove(0);
        let epoch = {
            let conn = store.connection().unwrap();
            crate::workspace_writer::workspace_writer_for_session(
                &conn,
                &recipient_binding.session_id,
            )
            .unwrap()
            .writer_epoch
        };
        let mut ready = Vec::new();
        store
            .reconcile_event_wake(
                &actor,
                &rule,
                1,
                epoch,
                || Ok(()),
                |input| {
                    ready.push(input.clone());
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(ready.len(), 1);
        assert_eq!(ready[0].delivery_id, delivered.ready_inputs[0]);
        let body: serde_json::Value = serde_json::from_str(&ready[0].payload).unwrap();
        assert_eq!(body["source_ref"], job);
        assert_eq!(body["subject"], subject);
        assert_eq!(
            store
                .deliver_current_event_for_test(&recipient, &subject, 16)
                .unwrap()
                .accepted,
            0
        );
        let own = store
            .deliver_current_event_for_test(&source_ref, &subject, 16)
            .unwrap();
        assert_eq!((own.accepted, own.skipped), (0, 1));

        // Two exposure generations share a canonical source. The earlier
        // terminal pair must not certify the later publication.
        store
            .finite_job_exposure_reserve_new(&actor, &source, "replacement", &job, 8)
            .unwrap();
        store
            .finite_job_exposure_publish(&actor, &source, "replacement", &job)
            .unwrap();
        store
            .agent_request_close(&actor, &source_ref, None)
            .unwrap();
        assert!(matches!(
            store.agent_finish_close(&actor, &source_ref),
            Err(Error::Conflict(_))
        ));

        let connection = store.connection().unwrap();
        let mut projection = connection.prepare(
            "SELECT subject,event_rev FROM event_projection_index WHERE source_ref=?1 ORDER BY commit_position"
        ).unwrap();
        let rows = projection
            .query_map([&job], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, u64>(1)?))
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(
            rows,
            [
                (subject.replace(".e:settled", ".e:result"), 1),
                (subject, 1)
            ]
        );
    }

    #[test]
    fn authoritative_agent_exposure_rebuild_preserves_owner_state_and_publication_order() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("internal:fixture:agent-exposure-rebuild").unwrap();
        let (first_session, first_branch) = store.create(&actor, "first", binding()).unwrap();
        let first_binding = store
            .agent_binding(&actor, &first_session.id, &first_branch.id)
            .unwrap();
        let first_ref = root_ref(&first_binding);
        let first_position = store
            .agent_job_exposure_position(&actor, &first_binding)
            .unwrap();

        let first = store.agent_get(&actor, &first_ref).unwrap();
        let edited = store
            .agent_edit(&actor, &first_ref, first.rev, "renamed first")
            .unwrap();
        let held = store
            .agent_admission(&actor, &first_ref, AgentAdmission::Held, Some(edited.rev))
            .unwrap();

        let (second_session, second_branch) = store.create(&actor, "second", binding()).unwrap();
        let second_binding = store
            .agent_binding(&actor, &second_session.id, &second_branch.id)
            .unwrap();
        let second_ref = root_ref(&second_binding);
        let second_position = store
            .agent_job_exposure_position(&actor, &second_binding)
            .unwrap();
        let second = store.agent_get(&actor, &second_ref).unwrap();

        let finite_ref = format!("{first_ref}/t:1/j:finite-rebuild");
        store
            .finite_job_exposure_reserve(
                &actor,
                &first_binding,
                "rebuild-generation",
                &finite_ref,
                8,
            )
            .unwrap();
        // A wrong indexed candidate must not retarget a read, even for a
        // caller with View on both Agents. No fallback namespace scan.
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE job_exposure_current SET session_id=?2,branch_id=?3
             WHERE kind='agent' AND generation='' AND canonical_ref=?1",
                params![first_ref, second_session.id, second_branch.id],
            )
            .unwrap();
        assert!(matches!(
            store.agent_get(&actor, &first_ref),
            Err(Error::Storage(_))
        ));
        assert!(matches!(
            store.job_exposure_page(&actor, &second_binding, "rebuild-generation", None, 8),
            Err(Error::Storage(_))
        ));
        let repair = {
            let mut connection = store.connection().unwrap();
            connection
                .execute(
                    "DELETE FROM job_exposure_current WHERE kind='agent' AND generation=''",
                    [],
                )
                .unwrap();
            AgentExposureRepair::prepare(&mut connection)
                .unwrap()
                .unwrap()
        };
        // Real owner publication after the replacement read its cut. The
        // candidate has two Agent rows; installing it as-is would lose this one.
        let (late, branch) = store.create(&actor, "late Agent", binding()).unwrap();
        let late = store.agent_binding(&actor, &late.id, &branch.id).unwrap();
        let late_position = store.agent_job_exposure_position(&actor, &late).unwrap();
        assert!(late_position > repair.through.get());
        store
            .finite_job_exposure_publish(&actor, &first_binding, "rebuild-generation", &finite_ref)
            .unwrap();
        let finite_before = store
            .finite_job_exposures(&actor, &first_binding, "rebuild-generation", 8)
            .unwrap();
        let commits_before = {
            let mut connection = store.connection().unwrap();
            let before = StorePos::tail(&connection).unwrap();
            assert_eq!(repair.install(&mut connection).unwrap(), 3);
            assert_eq!(
                normalize_agent_exposures(&mut connection).unwrap(),
                0,
                "already-exact projection must not churn on Store open"
            );
            before
        };
        assert_eq!(
            store.agent_job_exposure_position(&actor, &late).unwrap(),
            late_position
        );
        assert_eq!(store.agent_get(&actor, &first_ref).unwrap(), held);
        assert_eq!(store.agent_get(&actor, &second_ref).unwrap(), second);
        assert_eq!(
            store
                .agent_job_exposure_position(&actor, &first_binding)
                .unwrap(),
            first_position
        );
        assert_eq!(
            store
                .agent_job_exposure_position(&actor, &second_binding)
                .unwrap(),
            second_position
        );
        assert_eq!(
            store
                .finite_job_exposures(&actor, &first_binding, "rebuild-generation", 8)
                .unwrap(),
            finite_before,
            "Agent projection rebuild must not disturb finite Job rows"
        );
        let commits_after = StorePos::tail(&store.connection().unwrap()).unwrap();
        assert_eq!(
            commits_after, commits_before,
            "projection rebuild must not manufacture publication evidence"
        );
        assert_eq!(
            store
                .agent_binding_by_handles(
                    &actor,
                    &first_binding.domain_handle,
                    &first_binding.identity_handle,
                    &first_binding.project_handle,
                    &first_binding.agent_handle,
                )
                .unwrap(),
            first_binding
        );
    }
}
