//! AW-P6-9B2: encrypted, immutable-fact, writer-fenced pending Actor Input.
//!
//! This is a *derived service* over the existing Actor Message and SQLite
//! audit, not a second mailbox, transcript, effect journal or authority source.
//! A queued item may be admitted to the original Agent only once by the
//! current owner. A crash after its claim is an inspection obligation, never
//! authorization to repeat a possibly paid or effectful Turn.
use crate::{
    actor_admission, actor_control, audit, branch_in, current_facts, db,
    principal_is_session_owner, session_in, workspace_writer, SecretStore, SessionStore,
};
use aw_agent_core::{Error, InvocationIdentity, PrincipalId, Result, TurnJournal};
use getrandom::fill;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::ControlFlow,
};
use zeroize::Zeroizing;

pub mod inputs;
#[cfg(all(test, unix))]
mod tests;
pub(crate) mod web;
pub use web::{WebDelivery, WebFollowup};

pub(super) const ACTION: &str = "actor.queue";
const MOVE_ACTION: &str = "actor.queue.move";
const EXECUTION_SCOPE_ACTION: &str = "actor.queue.execution_scope";
pub(super) const MAX_EVENTS: usize = 8192;
const AUDIT: crate::ActorAudit = crate::ActorAudit {
    action: ACTION,
    limit: MAX_EVENTS,
    overflow: "Actor queue audit requires review",
    invalid_data: "invalid Queue audit data",
};
pub(super) const MAX_PENDING_PER_RECIPIENT: usize = 32;
const MAX_BODY: usize = 64 * 1024;

/// Original model Queue update/delete audit ID; not a mutation capability.
pub fn model_queue_disposition_id(session: &str, branch: &str, turn: u64) -> String {
    let mut hash = Sha256::new();
    hash.update(b"aw-model-queue-disposition-per-turn-v1\0");
    for part in [session.as_bytes(), branch.as_bytes(), &turn.to_be_bytes()] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    format!("md_{:x}", hash.finalize())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueTarget {
    Auto,
    Exact(u64),
}

impl QueueTarget {
    fn matches_next(self, next_turn: u64) -> bool {
        next_turn != 0 && (self == Self::Auto || self == Self::Exact(next_turn))
    }

    fn is_stale(self, next_turn: u64) -> bool {
        matches!(self, Self::Exact(turn) if turn < next_turn)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueState {
    Pending,
    Claimed,
    Accepted,
    Settled,
    Deleted,
    Inspected,
}
impl QueueState {
    pub const fn needs_inspection(self) -> bool {
        matches!(self, Self::Claimed)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorQueueRequest {
    pub request_id: String,
    pub session_id: String,
    pub branch_id: String,
    /// A logical execution site, not an ActorKey or a grant. Authenticated
    /// host binding is checked independently on every delivery attempt.
    pub recipient_site: String,
    pub sender: String,
    pub message_id: u64,
    pub writer_epoch: u64,
    pub target: QueueTarget,
    pub priority: i8,
}
fn token(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-:.@".contains(&b))
}
impl ActorQueueRequest {
    pub(crate) fn recipient(&self) -> crate::agent_owner::AgentKey<'_> {
        crate::agent_owner::AgentKey::new(&self.session_id, &self.branch_id)
    }

    // A hold stops future Turns, not queue edits. Close freezes new payload custody.
    fn require_open_for_payload(&self, c: &rusqlite::Connection) -> Result<()> {
        if crate::agent_owner::lifecycle(c, self.recipient())?.0 != "open" {
            return Err(Error::Denied("Agent is closing or closed"));
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        if !token(&self.request_id, 128)
            || self.request_id.starts_with("qi_")
            || !token(&self.session_id, 128)
            || !token(&self.branch_id, 128)
            || !token(&self.recipient_site, 128)
            || !token(&self.sender, 128)
            || self.message_id == 0
            || self.writer_epoch == 0
            || !(-20..=19).contains(&self.priority)
            || matches!(self.target, QueueTarget::Exact(0))
        {
            return Err(Error::Denied("invalid bounded Actor queue request"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueueClaim {
    /// New authenticated receiver binding, not the original enqueue actor.
    pub recipient_actor: String,
    pub message_id: u64,
    pub turn_id: u64,
    pub writer_epoch: u64,
    pub owner_process_id: Option<String>,
    pub owner_store_generation: Option<u64>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorQueueFact {
    pub request: ActorQueueRequest,
    pub state: QueueState,
    pub revision: u64,
    pub payload_sha256: String,
    /// Opaque encrypted write-once SecretStore item; never plaintext in audit.
    pub payload_ref: String,
    pub claim: Option<QueueClaim>,
    pub note: Option<String>,
}

impl ActorQueueFact {
    // A claim reserves a number. Only journal admission binds it to this Input.
    pub(crate) fn witnessed_turn_in(&self, c: &rusqlite::Connection) -> Result<Option<u64>> {
        let Some(claim) = &self.claim else {
            return Ok(None);
        };
        let r = &self.request;
        let matched = crate::queue_execution::run_matches_input_in(
            c,
            &r.session_id,
            &r.branch_id,
            claim.turn_id,
            &r.request_id,
        )?;
        Ok((matched == Some(true)).then_some(claim.turn_id))
    }

    pub(super) fn is_original_custody(&self) -> bool {
        self.revision == 1
            && self.state == QueueState::Pending
            && self.claim.is_none()
            && crate::is_sha256_id(&self.payload_ref, "sec_")
    }

    fn occupies_slot(&self, branch: &str, site: &str) -> bool {
        matches!(self.state, QueueState::Pending | QueueState::Claimed)
            && self.request.branch_id == branch
            && self.request.recipient_site == site
    }

    pub(super) fn sender_sequence(&self, sender: &str) -> u64 {
        let enqueue = if self.request.sender == sender {
            self.request.message_id
        } else {
            0
        };
        let claim = self
            .claim
            .as_ref()
            .filter(|claim| claim.recipient_actor == sender)
            .map_or(0, |claim| claim.message_id);
        enqueue.max(claim)
    }

    /// Match the durable delivery independently of live Process custody.
    pub(crate) fn matches_input(&self, input: &crate::ActorInputAdmission) -> bool {
        self.claim.as_ref().is_some_and(|claim| {
            claim.writer_epoch == input.writer_epoch
                && claim.turn_id == input.turn_id
                && claim.message_id == input.message_id
                && claim.recipient_actor == input.target
                && claim.recipient_actor == input.sender
                && self.payload_sha256 == input.payload_sha256
                && self.request.priority == input.priority
                && self.request.session_id == input.session_id
                && self.request.branch_id == input.branch_id
        })
    }

    /// Outstanding Input for this Agent, across its recipient sites. Not delivery authority.
    pub fn outstanding_on(&self, session: &str, branch: &str) -> bool {
        self.request.session_id == session
            && self.request.branch_id == branch
            && matches!(
                self.state,
                QueueState::Pending | QueueState::Claimed | QueueState::Accepted
            )
    }

    /// Pending Auto follows the allocator; a claim already names its original Turn.
    pub fn waits_for_next(&self, session: &str, branch: &str, next_turn: u64) -> bool {
        self.outstanding_on(session, branch)
            && self.request.target.matches_next(next_turn)
            && (self.state == QueueState::Pending
                || self.claim.as_ref().is_some_and(|c| c.turn_id == next_turn))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PreparedQueueCustody {
    pub(crate) payload_ref: String,
    pub(crate) payload_sha256: String,
}

pub(crate) fn mint_prepared_queue_custody(
    session: &str,
    request_id: &str,
    payload: &str,
) -> Result<PreparedQueueCustody> {
    if !token(session, 128)
        || !token(request_id, 128)
        || payload.is_empty()
        || payload.len() > MAX_BODY
        || payload.contains('\0')
    {
        return Err(Error::Limit(
            "prepared Actor queued text must contain 1..65536 safe bytes",
        ));
    }
    Ok(PreparedQueueCustody {
        payload_ref: random_secret_ref(session, request_id)?,
        payload_sha256: hash_payload(payload.as_bytes()),
    })
}
/// Deliberately reduced data-only projection for an authenticated host
/// query/transport. Never reveal encrypted-item lookup refs, plaintext,
/// unkeyed payload hashes or process-incarnation markers over ActorOperation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorQueueView {
    pub request_id: String,
    pub state: QueueState,
    pub revision: u64,
    pub priority: i8,
    pub target: QueueTarget,
    pub turn_id: Option<u64>,
    pub note: Option<String>,
}

/// Outcome at the original Queue owner's acceptance boundary. A concurrent replay
/// returns its current receipt and carries no wake for the existing worker.
pub struct AgentSendAdmission {
    pub receipt: ActorQueueView,
    pub newly_accepted: bool,
}

enum QueueReplay<'a> {
    DirectSend(&'a crate::PreparedAgentSend, Option<u64>),
    Projection(QueueProjection),
}

#[derive(Clone, Copy)]
enum QueueProjection {
    EventInput,
    Continuation,
}

fn require_projection_owner(id: &str, projection: Option<QueueProjection>) -> Result<()> {
    if id.starts_with("edi_") && !matches!(projection, Some(QueueProjection::EventInput)) {
        return Err(Error::Denied(
            "EventInput Queue identity requires original projection",
        ));
    }
    if id.starts_with("jc_") && !matches!(projection, Some(QueueProjection::Continuation)) {
        return Err(Error::Denied(
            "continuation Queue identity requires original projection",
        ));
    }
    Ok(())
}

pub(super) fn is_projection_id(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix).is_some_and(|suffix| {
        suffix.len() == 64 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

impl From<&ActorQueueFact> for ActorQueueView {
    fn from(f: &ActorQueueFact) -> Self {
        Self {
            request_id: f.request.request_id.clone(),
            state: f.state,
            revision: f.revision,
            priority: f.request.priority,
            target: f.request.target,
            turn_id: f.claim.as_ref().map(|claim| claim.turn_id),
            note: f.note.clone(),
        }
    }
}
impl From<ActorQueueView> for aw_control::InputSubmission {
    fn from(receipt: ActorQueueView) -> Self {
        Self {
            request_id: receipt.request_id,
            state: match receipt.state {
                QueueState::Pending => aw_control::QueueState::Pending,
                QueueState::Claimed => aw_control::QueueState::Claimed,
                QueueState::Accepted => aw_control::QueueState::Accepted,
                QueueState::Settled => aw_control::QueueState::Settled,
                QueueState::Deleted => aw_control::QueueState::Deleted,
                QueueState::Inspected => aw_control::QueueState::Inspected,
            },
            revision: receipt.revision.into(),
            turn_id: receipt.turn_id.map(Into::into),
        }
    }
}

/// Select which ordinary mailbox head a native driver may claim.
#[derive(Clone, Copy)]
pub enum QueueDriverInput<'a> {
    Next,
    /// Original Queue ID from this Agent's publication.
    Created(&'a str),
    Direct(&'a crate::PreparedAgentSend),
    /// Explicit drive of a parent-bound send on an existing private child.
    ChildSend(&'a crate::PendingChildSend),
    /// A single Followup from its original staged Send publication.
    Followup(&'a crate::PublishedFollowup),
}

/// Native queue admission. Root, budget and Store waits retain an unclaimed Input.
pub enum QueueAdmission<T> {
    Idle,
    Deferred(crate::QueueRootWait),
    /// Temporary Store acquisition failure before any queue claim was written.
    StoreBusy(Error),
    Claimed(T),
}

impl<T> QueueAdmission<T> {
    /// Classify only a read or acquisition performed before the durable Queue claim.
    pub fn preclaim_error(error: Error) -> Result<Self> {
        if crate::queue_store_contention(&error) {
            Ok(Self::StoreBusy(error))
        } else {
            Err(error)
        }
    }

    pub fn try_map<U>(self, admit: impl FnOnce(T) -> Result<U>) -> Result<QueueAdmission<U>> {
        Ok(match self {
            Self::Idle => QueueAdmission::Idle,
            Self::Deferred(wait) => QueueAdmission::Deferred(wait),
            Self::StoreBusy(error) => QueueAdmission::StoreBusy(error),
            Self::Claimed(claim) => QueueAdmission::Claimed(admit(claim)?),
        })
    }
}

/// A private, guarded payload for precisely one claimed receipt; deliberately
/// not Serialize/Debug so a query/CLI cannot accidentally export its body.
pub struct ClaimedQueueInput {
    pub source: aw_agent_core::input_history::Source,
    pub fact: ActorQueueFact,
    pub payload: Zeroizing<String>,
}
/// Original model Queue enqueue ID for retained audit facts. The spelling
/// does not grant Queue authority.
pub fn model_queue_request_id(session: &str, branch: &str, turn: u64) -> String {
    let mut sha = Sha256::new();
    sha.update(b"aw-model-queue-one-intent-per-turn-v1\0");
    for part in [session.as_bytes(), branch.as_bytes(), &turn.to_be_bytes()] {
        sha.update((part.len() as u64).to_be_bytes());
        sha.update(part);
    }
    format!("mq_{:x}", sha.finalize())
}

/// A stable unique 9A Input correlation for a queue claim. This is *not* an
/// effect/attempt ID and does not authorize retrying an uncertain attempt.
pub fn queued_input_request_id(session: &str, request_id: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"aw-actor-queue-input-id-v1\0");
    hash.update(session.as_bytes());
    hash.update([0]);
    hash.update(request_id.as_bytes());
    format!("qi_{:x}", hash.finalize())
}
fn random_secret_ref(session: &str, request_id: &str) -> Result<String> {
    let mut entropy = [0u8; 32];
    fill(&mut entropy)
        .map_err(|_| Error::Storage("OS randomness unavailable for queue custody"))?;
    let mut hash = Sha256::new();
    hash.update(b"aw-actor-queue-blob-v1\0");
    hash.update(session.as_bytes());
    hash.update([0]);
    hash.update(request_id.as_bytes());
    hash.update(entropy);
    Ok(format!("sec_{:x}", hash.finalize()))
}

pub(super) const JOB_EVENT_QUEUE_ID_PREFIX: &str = "jc_";

/// Factual queue identity for projected Input.
/// Auto and Queue have the same effective scheduling mode.
pub fn job_event_queue_id(
    source: &str,
    event_rev: u64,
    recipient: &str,
    generation: u64,
) -> String {
    let mut hash = Sha256::new();
    hash.update(b"aw-job-event-continuation-v1\0");
    for part in [
        source.as_bytes(),
        &event_rev.to_be_bytes(),
        recipient.as_bytes(),
        &generation.to_be_bytes(),
        b"queue",
    ] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    format!("{JOB_EVENT_QUEUE_ID_PREFIX}{:x}", hash.finalize())
}

pub(crate) fn hash_payload(payload: &[u8]) -> String {
    format!("{:x}", Sha256::digest(payload))
}
pub(crate) fn events(c: &rusqlite::Connection, session: &str) -> Result<Vec<ActorQueueFact>> {
    let mut facts = Vec::new();
    scan_events(c, session, |fact| facts.push(fact))?;
    Ok(facts)
}

pub(super) fn scan_events(
    c: &rusqlite::Connection,
    session: &str,
    accept: impl FnMut(ActorQueueFact),
) -> Result<()> {
    AUDIT.scan(c, session, accept)
}

/// IDs and enqueue/claim sequences remain reserved across all branches,
/// even when the latest disposition no longer holds Queue custody.
pub(super) fn sender_history_in<'a>(
    c: &rusqlite::Connection,
    session: &str,
    sender: &'a str,
    request_id: Option<&'a str>,
) -> Result<crate::ActorSenderHistory<'a>> {
    let mut history = crate::ActorSenderHistory::new(sender, request_id);
    scan_events(c, session, |fact| {
        history.record_sequence(&fact.request.request_id, fact.sender_sequence(sender));
    })?;
    Ok(history)
}

/// Select the exact immutable Queue fact by audit order, without decrypting
/// its payload or decoding the recipient's unrelated Queue history.
pub(super) fn fact_by_id_in(
    c: &rusqlite::Connection,
    session: &str,
    request_id: &str,
) -> Result<Option<ActorQueueFact>> {
    let sql = "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2
               AND json_extract(data_json,'$.request.request_id')=?3 ORDER BY seq DESC LIMIT 1";
    let mut query = db(c.prepare_cached(sql))?;
    let mut rows = db(query.query(params![session, ACTION, request_id]))?;
    let Some(row) = db(rows.next())? else {
        return Ok(None);
    };
    decode_exact_fact(row, 0, session, request_id).map(Some)
}

fn decode_exact_fact(
    row: &rusqlite::Row<'_>,
    column: usize,
    session: &str,
    request_id: &str,
) -> Result<ActorQueueFact> {
    let fact: ActorQueueFact = AUDIT.decode(row, column)?;
    if fact.request.session_id != session || fact.request.request_id != request_id {
        return Err(Error::Storage("invalid Queue audit identity"));
    }
    Ok(fact)
}

pub(super) struct QueueCustody {
    pub original: ActorQueueFact,
    pub current: ActorQueueFact,
    pub created_at_micros: i64,
    pub updated_at_micros: i64,
}

/// The original Pending receipt and its current disposition on the same
/// branch, selected in one SQLite read. Audit order, not wall time, owns custody.
pub(super) fn custody_in(
    c: &rusqlite::Connection,
    session: &str,
    branch: &str,
    request_id: &str,
) -> Result<QueueCustody> {
    let mut query = db(c.prepare_cached(
        "SELECT f.data_json,l.data_json,f.created_at,l.created_at
         FROM audit f JOIN audit l ON l.seq=(
             SELECT seq FROM audit WHERE session_id=?1 AND action=?2
               AND json_extract(data_json,'$.request.request_id')=?3 ORDER BY seq DESC LIMIT 1
         ) WHERE f.seq=(
             SELECT seq FROM audit WHERE session_id=?1 AND action=?2
               AND json_extract(data_json,'$.request.request_id')=?3 ORDER BY seq LIMIT 1
         )",
    ))?;
    let mut rows = db(query.query(params![session, ACTION, request_id]))?;
    let row = db(rows.next())?.ok_or(Error::Storage("original Queue custody unavailable"))?;
    let original = decode_exact_fact(row, 0, session, request_id)?;
    let current = decode_exact_fact(row, 1, session, request_id)?;
    if original.request.branch_id != branch
        || current.request.branch_id != branch
        || !original.is_original_custody()
    {
        return Err(Error::Storage("invalid original Queue custody"));
    }
    Ok(QueueCustody {
        original,
        current,
        created_at_micros: db(row.get(2))?,
        updated_at_micros: db(row.get(3))?,
    })
}

pub(super) fn owner_queue_matching_in(
    c: &rusqlite::Connection,
    owner: &PrincipalId,
    session: &str,
    keep: impl Fn(&ActorQueueFact) -> bool,
) -> Result<impl Iterator<Item = ActorQueueFact>> {
    require_metadata_owner_in(c, owner, session)?;
    Ok(queue_by_id_matching_in(c, session, keep)?.into_values())
}

pub(super) fn require_metadata_owner_in(
    c: &rusqlite::Connection,
    owner: &PrincipalId,
    session: &str,
) -> Result<()> {
    if !principal_is_session_owner(c, session, owner)? {
        return Err(Error::Denied(
            "Actor queue metadata belongs to Session owner",
        ));
    }
    Ok(())
}

pub(super) fn queue_by_id_in(
    c: &rusqlite::Connection,
    session: &str,
) -> Result<BTreeMap<String, ActorQueueFact>> {
    queue_by_id_matching_in(c, session, |_| true)
}

// A later nonmatching fact supersedes an earlier match. Still decode the
// whole bounded ledger; only the retained projection is smaller.
pub(super) fn queue_by_id_matching_in(
    c: &rusqlite::Connection,
    session: &str,
    keep: impl Fn(&ActorQueueFact) -> bool,
) -> Result<BTreeMap<String, ActorQueueFact>> {
    let mut state = BTreeMap::new();
    scan_events(c, session, |fact| {
        crate::retain_current_fact(&mut state, fact, |f| &f.request.request_id, &keep);
    })?;
    Ok(state)
}

// Mutations still require the complete bounded scan, even for one fact.
fn scan_current(
    c: &rusqlite::Connection,
    session: &str,
    request_id: &str,
) -> Result<Option<ActorQueueFact>> {
    let mut current = None;
    scan_events(c, session, |fact| {
        if fact.request.request_id == request_id {
            current = Some(fact);
        }
    })?;
    Ok(current)
}

fn current_fact<'a>(facts: &'a [ActorQueueFact], request_id: &str) -> Option<&'a ActorQueueFact> {
    facts
        .iter()
        .rev()
        .find(|fact| fact.request.request_id == request_id)
}
/// Reserve remaining immutable facts for claim, acceptance and closure.
fn remaining_facts(state: QueueState) -> usize {
    match state {
        QueueState::Pending => 3,  // claimed / ACKed / settled
        QueueState::Claimed => 2,  // ACKed / settled (or inspection)
        QueueState::Accepted => 1, // original Turn factual closure
        QueueState::Settled | QueueState::Deleted | QueueState::Inspected => 0,
    }
}

pub(super) fn future_facts(all: &[ActorQueueFact]) -> usize {
    current_facts(all, |f| f.request.request_id.as_str())
        .map(|fact| remaining_facts(fact.state))
        .sum()
}
fn reserve_audit(count: usize, next_count: usize, next_reserve: usize) -> Result<()> {
    let total = count
        .checked_add(next_count)
        .and_then(|sum| sum.checked_add(next_reserve))
        .ok_or(Error::Limit(
            "Actor queue immutable audit capacity overflow",
        ))?;
    if total > MAX_EVENTS {
        return Err(Error::Limit(
            "Actor queue immutable audit capacity reserved for existing Inputs",
        ));
    }
    Ok(())
}
fn writer(c: &rusqlite::Connection, owner: &PrincipalId, session: &str, epoch: u64) -> Result<()> {
    if !principal_is_session_owner(c, session, owner)? {
        return Err(Error::Denied("queue requires the durable Session owner"));
    }
    let status = workspace_writer::verify_writer_epoch_for_session(c, session, epoch)?;
    if status.state != "active" {
        return Err(Error::Denied("queue writer is no longer active"));
    }
    Ok(())
}
fn audit_fact(c: &rusqlite::Connection, owner: &PrincipalId, fact: &ActorQueueFact) -> Result<()> {
    audit(
        c,
        &fact.request.session_id,
        owner,
        ACTION,
        serde_json::to_value(fact)
            .map_err(|_| Error::Storage("cannot serialize Actor queue fact"))?,
    )
}
/// The restart reconciler supplies the original Run owner and Input;
/// never claim/decrypt/dispatch a queued payload here. A committed Input
/// settlement can close a missed queue ACK, otherwise retire as Inspected.
pub(crate) fn retire_recovered_in(
    c: &rusqlite::Connection,
    owner: &PrincipalId,
    input: &crate::ActorInputAdmission,
    process_id: &str,
    store_generation: u64,
    input_state: actor_admission::InputAdmissionState,
    note: &str,
) -> Result<(Option<ActorQueueFact>, bool)> {
    writer(c, owner, &input.session_id, input.writer_epoch)?;
    let mut matches = queue_by_id_in(c, &input.session_id)?
        .into_values()
        .filter(|f| {
            queued_input_request_id(&input.session_id, &f.request.request_id) == input.request_id
        });
    let Some(old) = matches.next() else {
        if input.request_id.starts_with("qi_") {
            return Err(Error::Denied(
                "original queued Input lost its queue custody",
            ));
        }
        return Ok((None, false));
    };
    if matches.next().is_some() || old.request.recipient_site != "local" {
        return Err(Error::Conflict(
            "recovered queue differs from original native Run",
        ));
    }
    require_input_claim(&old, input, process_id, store_generation)?;
    let next = match input_state {
        actor_admission::InputAdmissionState::Inspected => QueueState::Inspected,
        actor_admission::InputAdmissionState::Settled => QueueState::Settled,
        _ => {
            return Err(Error::Denied(
                "queue recovery requires terminal original Input",
            ))
        }
    };
    if old.state == next {
        return Ok((Some(old), false));
    }
    if old.state != QueueState::Accepted {
        return Err(Error::Conflict(
            "original recovered queue is not accepted custody",
        ));
    }
    let fact = revise_in(
        c,
        owner,
        old,
        next,
        (next == QueueState::Inspected).then_some(note),
    )?;
    Ok((Some(fact), true))
}

fn require_input_claim(
    fact: &ActorQueueFact,
    input: &crate::ActorInputAdmission,
    process_id: &str,
    store_generation: u64,
) -> Result<()> {
    let claim = fact
        .claim
        .as_ref()
        .ok_or(Error::Denied("original queue claim unavailable"))?;
    if claim.owner_process_id.as_deref() != Some(process_id)
        || claim.owner_store_generation != Some(store_generation)
        || !fact.matches_input(input)
    {
        return Err(Error::Conflict(
            "queue finalization does not match original claim",
        ));
    }
    Ok(())
}

fn revise_in(
    c: &rusqlite::Connection,
    owner: &PrincipalId,
    old: ActorQueueFact,
    state: QueueState,
    note: Option<&str>,
) -> Result<ActorQueueFact> {
    let fact = ActorQueueFact {
        state,
        revision: old
            .revision
            .checked_add(1)
            .ok_or(Error::Limit("queue revision exhausted"))?,
        note: note.map(str::to_owned).or(old.note.clone()),
        ..old
    };
    audit_fact(c, owner, &fact)?;
    Ok(fact)
}

/// Check cross-ledger IDs before capacity and reuse the same scan for the sequence.
fn other_enqueue_sequence(c: &rusqlite::Connection, request: &ActorQueueRequest) -> Result<u64> {
    let mut history = crate::ActorSenderHistory::new(&request.sender, Some(&request.request_id));
    crate::actor_notice::scan_sender_history(c, &request.session_id, &mut history)?;
    history.scan_input_and_control(c, &request.session_id)?;
    if history.request_used {
        return Err(Error::Conflict("Actor request ID already used"));
    }
    Ok(history.last_message_id)
}

/// Historical sender sequences across the original Actor audits in this Session.
pub(super) fn sender_sequence_in(
    c: &rusqlite::Connection,
    session: &str,
    sender: &str,
) -> Result<u64> {
    let other = nonqueue_sender_sequence_in(c, session, sender)?;
    Ok(other.max(sender_history_in(c, session, sender, None)?.last_message_id))
}

fn nonqueue_sender_sequence_in(
    c: &rusqlite::Connection,
    session: &str,
    sender: &str,
) -> Result<u64> {
    let mut history = crate::ActorSenderHistory::new(sender, None);
    history.scan_input_and_control(c, session)?;
    crate::actor_notice::scan_sender_history(c, session, &mut history)?;
    Ok(history.last_message_id)
}

#[derive(Default)]
struct EnqueueAudit {
    existing: Option<ActorQueueFact>,
    count: usize,
    remaining: usize,
    pending: usize,
    sender_sequence: u64,
}

impl EnqueueAudit {
    fn read_in(
        c: &rusqlite::Connection,
        request: &ActorQueueRequest,
        foreground_order: Option<&mut MailboxOrder>,
    ) -> Result<Self> {
        let mut audit = Self::default();
        let mut live = BTreeMap::new();
        let mut collect = |fact: ActorQueueFact, order: Option<&mut MailboxOrder>| {
            audit.count += 1;
            audit.sender_sequence = audit
                .sender_sequence
                .max(fact.sender_sequence(&request.sender));
            let remaining = remaining_facts(fact.state);
            let occupies_slot = fact.occupies_slot(&request.branch_id, &request.recipient_site);
            if fact.request.request_id == request.request_id {
                audit.existing = Some(fact.clone());
            }
            let id = if let Some(order) = order {
                let id = fact.request.request_id.clone();
                order.record_for_selection(fact, occupies_slot);
                id
            } else {
                fact.request.request_id
            };
            if remaining != 0 {
                live.insert(id, (remaining, occupies_slot));
            } else {
                live.remove(&id);
            }
        };
        if let Some(order) = foreground_order {
            order.scan_in(c, &request.session_id, |order, fact| {
                collect(fact, Some(order))
            })?;
        } else {
            scan_events(c, &request.session_id, |fact| collect(fact, None))?;
        }
        for (remaining, occupies_slot) in live.into_values() {
            audit.remaining += remaining;
            audit.pending += usize::from(occupies_slot);
        }
        Ok(audit)
    }

    fn admit_fresh(&self, c: &rusqlite::Connection, request: &ActorQueueRequest) -> Result<u64> {
        let other_sequence = other_enqueue_sequence(c, request)?;
        if self.pending >= MAX_PENDING_PER_RECIPIENT {
            return Err(Error::Limit("Actor pending queue capacity reached"));
        }
        reserve_audit(self.count, 1, self.remaining + 3)?;
        Ok(self.sender_sequence.max(other_sequence))
    }
}

/// One placement per moved Pending revision, in the same immutable audit.
/// Replay at that point, not against today's (possibly retired) anchor.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct QueueMove {
    request_id: String,
    revision: u64,
    anchor: String,
    anchor_revision: u64,
    before: bool,
}

/// Retired claims still count toward the four-urgent fairness cap;
/// edits keep the current mailbox position.
#[derive(Default)]
struct MailboxOrder {
    live: BTreeMap<String, (usize, ActorQueueFact)>,
    next_order: usize,
    urgent_claims: usize,
}

impl MailboxOrder {
    fn for_receiver(
        c: &rusqlite::Connection,
        agent: crate::agent_owner::AgentKey<'_>,
        site: &str,
        recipient: Option<&str>,
    ) -> Result<(Self, u64)> {
        let mut order = Self::default();
        let mut sequence = 0;
        order.scan_in(c, agent.session, |order, fact| {
            if let Some(actor) = recipient {
                sequence = sequence.max(fact.sender_sequence(actor));
            }
            let occupies_slot = fact.occupies_slot(agent.branch, site);
            order.record_for_selection(fact, occupies_slot);
        })?;
        Ok((order, sequence))
    }

    fn scan_in(
        &mut self,
        c: &rusqlite::Connection,
        session: &str,
        mut visit: impl FnMut(&mut Self, ActorQueueFact),
    ) -> Result<()> {
        let mut query = db(c.prepare_cached(
            "SELECT data_json,action=?3 FROM audit
             WHERE session_id=?1 AND action IN (?2,?3) ORDER BY seq",
        ))?;
        let mut rows = db(query.query(params![session, ACTION, MOVE_ACTION]))?;
        let (mut facts, mut moves) = (0, 0);
        while let Some(row) = db(rows.next())? {
            if db(row.get::<_, bool>(1))? {
                AUDIT.count_row(&mut moves)?;
                self.place(AUDIT.decode(row, 0)?)?;
            } else {
                AUDIT.count_row(&mut facts)?;
                visit(self, AUDIT.decode(row, 0)?);
            }
        }
        Ok(())
    }

    fn place(&mut self, placement: QueueMove) -> Result<()> {
        let (from, anchor) = match (
            self.live.get(&placement.request_id),
            self.live.get(&placement.anchor),
        ) {
            (None, None) => return Ok(()), // another branch or site
            (Some((from, item)), Some((to, anchor)))
                if from != to
                    && item.state == QueueState::Pending
                    && anchor.state == QueueState::Pending
                    && item.revision == placement.revision
                    && anchor.revision == placement.anchor_revision =>
            {
                (*from, *to)
            }
            _ => return Err(Error::Storage("invalid pending Queue placement")),
        };
        // Rotate just the affected interval. Retired slots can leave gaps.
        let to = if from < anchor {
            anchor - usize::from(placement.before)
        } else {
            anchor + usize::from(!placement.before)
        };
        for (position, _) in self.live.values_mut() {
            if *position == from {
                *position = to;
            } else if (from..=to).contains(position) {
                *position -= 1;
            } else if (to..=from).contains(position) {
                *position += 1;
            }
        }
        Ok(())
    }

    // Actor settlement can precede Queue retirement. A new claim anywhere in
    // the Session would block reconciliation of the Accepted delivery.
    fn record_for_selection(&mut self, fact: ActorQueueFact, occupies_slot: bool) {
        let live = occupies_slot || fact.state == QueueState::Accepted;
        self.record(fact, live);
    }

    fn record(&mut self, fact: ActorQueueFact, live: bool) {
        let id = &fact.request.request_id;
        if !live {
            self.live.remove(id);
            return;
        }
        if fact.state == QueueState::Claimed {
            self.urgent_claims = if fact.request.priority < 0 {
                self.urgent_claims + 1
            } else {
                0
            };
        }
        if let Some((_, current)) = self.live.get_mut(id) {
            *current = fact;
        } else {
            self.live.insert(id.clone(), (self.next_order, fact));
            self.next_order += 1;
        }
    }

    fn ordered(&self) -> impl Iterator<Item = &ActorQueueFact> {
        let mut pending: Vec<_> = self.live.values().collect();
        pending.sort_unstable_by_key(|(position, _)| *position);
        pending.into_iter().map(|(_, fact)| fact)
    }

    fn next_pending(
        self,
        turn: u64,
        prospective: Option<ActorQueueFact>,
    ) -> Result<Option<ActorQueueFact>> {
        let mut head = None;
        let incoming = prospective.map(|fact| (self.next_order, fact));
        for (order, fact) in self.live.into_values().chain(incoming) {
            if fact.state.needs_inspection() {
                return Err(Error::Conflict(
                    "claimed queue item requires inspection, not replay",
                ));
            }
            if fact.state == QueueState::Accepted {
                return Err(Error::Conflict("accepted queue item awaits settlement"));
            }
            if fact.request.target.is_stale(turn) {
                return Err(Error::Conflict(
                    "stale explicit Turn needs pending queue deletion",
                ));
            }
            if fact.request.target.matches_next(turn) {
                let priority = fact.request.priority;
                let rank = (self.urgent_claims >= 4 && priority < 0, priority, order);
                if head.as_ref().is_none_or(|(best, _)| rank < *best) {
                    head = Some((rank, fact));
                }
            }
        }
        Ok(head.map(|(_, fact)| fact))
    }
}

fn idle_turn(c: &rusqlite::Connection, session: &str, branch: &str) -> Result<u64> {
    let current = session_in(c, session)?;
    let current_branch = branch_in(c, session, branch)?;
    if current_branch.active_run.is_some() || current.next_turn == 0 {
        return Err(Error::Conflict("queue receiver has an active Turn"));
    }
    Ok(current.next_turn)
}

fn require_effect_hazards_clear_in(
    c: &rusqlite::Connection,
    session: &str,
    branch: Option<&str>,
) -> Result<()> {
    let hazardous: Option<i64> = db(c.query_row(
        "SELECT 1 FROM hazards h WHERE h.session_id=?1 AND h.state IN ('running','needs_inspection')
           AND (?2 IS NULL OR EXISTS(SELECT 1 FROM runs r WHERE r.id=h.run_id AND r.branch_id=?2))
         LIMIT 1",
        params![session,branch], |r| r.get(0),
    ).optional())?;
    if hazardous.is_some() {
        return Err(Error::Conflict(
            "queue receiver has unresolved effect hazards",
        ));
    }
    Ok(())
}

fn require_controls_clear(blocked: bool) -> Result<()> {
    if blocked {
        return Err(Error::Conflict(
            "uncertain Actor Control forbids queue delivery",
        ));
    }
    Ok(())
}

/// A single unsettled Input may own the current Run. Hazards and Controls
/// remain unconditional fences, including when publishing a successor.
fn unsettled_input_in(
    c: &rusqlite::Connection,
    session: &str,
    branch: Option<&str>,
) -> Result<Option<crate::ActorInputFact>> {
    require_effect_hazards_clear_in(c, session, branch)?;
    require_controls_clear(actor_control::has_current_matching_in(c, session, |f| {
        branch.is_none_or(|b| f.admission.branch_id == b) && f.state.needs_inspection()
    })?)?;
    actor_admission::one_unsettled_in(c, session, branch)
}

/// The Turn allocator is Session-wide. Auto follows it; an Exact Input
/// on any branch would lose its target if the retry took that Turn.
pub(crate) fn require_retry_slot_in(
    c: &rusqlite::Connection,
    session: &str,
    next_turn: u64,
) -> Result<()> {
    require_effect_hazards_clear_in(c, session, None)?;
    if !queue_by_id_matching_in(c, session, |fact| {
        matches!(fact.state, QueueState::Claimed | QueueState::Accepted)
            || (fact.state == QueueState::Pending
                && fact.request.target == QueueTarget::Exact(next_turn))
    })?
    .is_empty()
    {
        return Err(Error::Conflict("Actor Input already owns the retry slot"));
    }
    Ok(())
}

/// Closing an Agent neither consumes nor waits on a sibling branch's custody.
pub(crate) fn require_close_boundary_in(
    c: &rusqlite::Connection,
    agent: crate::agent_owner::AgentKey<'_>,
) -> Result<()> {
    if unsettled_input_in(c, agent.session, Some(agent.branch))?.is_some()
        || !queue_by_id_matching_in(c, agent.session, |fact| {
            fact.outstanding_on(agent.session, agent.branch)
        })?
        .is_empty()
    {
        return Err(Error::Conflict("Agent still has outstanding Input custody"));
    }
    Ok(())
}

fn safe_to_claim(c: &rusqlite::Connection, session: &str, branch: &str) -> Result<u64> {
    let turn = idle_turn(c, session, branch)?;
    if unsettled_input_in(c, session, None)?.is_some() {
        return Err(Error::Conflict(
            "unsettled Actor Input forbids queue delivery",
        ));
    }
    Ok(turn)
}

/// Cold structural mutation shares the original Actor Input/Control
/// quiescence check, but must also exclude a claimed or accepted queue
/// item even before its Run exists (or after a missed ACK).
/// Pending items have no execution custody and remain untouched.
pub(crate) fn require_structural_quiescence_in(
    c: &rusqlite::Connection,
    session: &str,
    branch: &str,
) -> Result<()> {
    idle_turn(c, session, branch)?;
    require_queue_boundary_in(c, session, None)
}

struct BoundaryCustody {
    input: Option<crate::ActorInputFact>,
    queue: BTreeMap<String, ActorQueueFact>,
}

/// Structural checks need all three ledgers. Read the Session's audit range
/// once, with the same decoder and independent bound for each ledger.
fn boundary_custody_in(c: &rusqlite::Connection, session: &str) -> Result<BoundaryCustody> {
    let mut query = db(c.prepare_cached(
        "SELECT data_json,action FROM audit
         WHERE session_id=?1 AND action IN (?2,?3,?4) ORDER BY seq",
    ))?;
    let mut rows = db(query.query(params![
        session,
        actor_control::ACTION,
        actor_admission::ACTION,
        ACTION
    ]))?;
    let (mut controls, mut inputs, mut queue) = (BTreeSet::new(), BTreeMap::new(), BTreeMap::new());
    let (mut control_count, mut input_count, mut queue_count) = (0, 0, 0);
    while let Some(row) = db(rows.next())? {
        let action = db(row.get_ref(1))?
            .as_str()
            .map_err(|_| Error::Storage("invalid Actor audit action"))?;
        match action {
            actor_control::ACTION => {
                actor_control::AUDIT.count_row(&mut control_count)?;
                let fact: crate::ActorControlFact = actor_control::AUDIT.decode(row, 0)?;
                if fact.state.needs_inspection() {
                    controls.insert(fact.admission.request_id);
                } else {
                    controls.remove(&fact.admission.request_id);
                }
            }
            actor_admission::ACTION => {
                actor_admission::AUDIT.count_row(&mut input_count)?;
                actor_admission::retain_unsettled(
                    &mut inputs,
                    actor_admission::AUDIT.decode(row, 0)?,
                    None,
                );
            }
            ACTION => {
                AUDIT.count_row(&mut queue_count)?;
                crate::retain_current_fact(
                    &mut queue,
                    AUDIT.decode(row, 0)?,
                    |f: &ActorQueueFact| &f.request.request_id,
                    |f| matches!(f.state, QueueState::Claimed | QueueState::Accepted),
                );
            }
            _ => return Err(Error::Storage("unexpected Actor audit action")),
        }
    }
    require_controls_clear(!controls.is_empty())?;
    Ok(BoundaryCustody {
        input: actor_admission::take_one_unsettled(inputs)?,
        queue,
    })
}

type LiveQueueOverlap<'a> = (
    &'a str,
    &'a crate::coordination::ProcessIdentity,
    &'a crate::harness_binding::LiveInput,
);

pub(crate) fn require_queue_boundary_in(
    c: &rusqlite::Connection,
    session: &str,
    overlapping: Option<LiveQueueOverlap<'_>>,
) -> Result<()> {
    require_effect_hazards_clear_in(c, session, None)?;
    require_actor_custody_in(c, session, overlapping)
}

/// Cold layout check after the layout owner has checked hazards in this snapshot.
pub(crate) fn require_cold_actor_custody_in(c: &rusqlite::Connection, session: &str) -> Result<()> {
    require_actor_custody_in(c, session, None)
}

fn require_actor_custody_in(
    c: &rusqlite::Connection,
    session: &str,
    overlapping: Option<LiveQueueOverlap<'_>>,
) -> Result<()> {
    let BoundaryCustody { input, queue } = boundary_custody_in(c, session)?;
    let mut unresolved = queue.values();
    match (unresolved.next(), input, overlapping) {
        (None, None, _) => Ok(()),
        (Some(queue), Some(fact), Some((run, process, live)))
            if unresolved.next().is_none()
                && queue.state == QueueState::Accepted
                && queue.request.recipient_site == "local"
                && fact.state == actor_admission::InputAdmissionState::Dispatching
                && live.request == fact.admission.request_id
                && fact.admission.participant.is_none()
                && fact.sponsorship.is_none()
                && queued_input_request_id(session, &queue.request.request_id)
                    == fact.admission.request_id =>
        {
            require_input_claim(
                queue,
                &fact.admission,
                &process.process_id,
                process.store_generation,
            )?;
            require_provider_input_in(c, run, &fact.admission, &live.segment)
        }
        _ => Err(Error::Conflict(
            "Actor queue still has unresolved execution custody",
        )),
    }
}

// A Dispatching fact alone can be a parked Prompt. Match the live provider
// attempt's journaled authority segment to the exact original Queue message.
fn require_provider_input_in(
    c: &rusqlite::Connection,
    run: &str,
    input: &crate::ActorInputAdmission,
    expected: &aw_agent_core::AuthoritySegment,
) -> Result<()> {
    let eligible: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM runs r
         WHERE r.id=?1 AND r.session_id=?2 AND r.branch_id=?3 AND r.turn_id=?4
           AND r.produced_from_head=?5 AND r.produced_from_revision=?6 AND r.produced_from_writer_epoch=?7
           AND EXISTS(SELECT 1 FROM invocation_receipts WHERE run_id=r.id AND state='started')
           AND NOT EXISTS(SELECT 1 FROM invocation_receipts WHERE run_id=r.id AND state='unknown'))",
        params![run, input.session_id, input.branch_id, input.turn_id, input.branch_head,
            input.branch_revision, input.writer_epoch],
        |row| row.get(0),
    ))?;
    if !eligible || crate::journal::latest_segment_in(c, run)?.as_ref() != Some(expected) {
        return Err(Error::Conflict(
            "queued Input differs from the active provider Run",
        ));
    }
    Ok(())
}

pub(crate) fn publish_prepared_queue_in(
    connection: &rusqlite::Connection,
    owner: &PrincipalId,
    request: ActorQueueRequest,
    prepared: &PreparedQueueCustody,
) -> Result<ActorQueueFact> {
    request.validate()?;
    require_projection_owner(&request.request_id, None)?;
    if prepared.payload_ref.len() != 68
        || !prepared.payload_ref.starts_with("sec_")
        || !prepared.payload_ref[4..]
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
        || prepared.payload_sha256.len() != 64
        || !prepared
            .payload_sha256
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(Error::Denied("invalid prepared queue custody evidence"));
    }
    writer(connection, owner, &request.session_id, request.writer_epoch)?;
    branch_in(connection, &request.session_id, &request.branch_id)?;
    let audit = EnqueueAudit::read_in(connection, &request, None)?;
    if audit.existing.is_some() {
        return Err(Error::Conflict("Actor request ID already used"));
    }
    let last_sequence = audit.admit_fresh(connection, &request)?;
    if request.message_id <= last_sequence {
        return Err(Error::Denied(
            "Actor queued source sequence is stale or duplicated",
        ));
    }
    let fact = ActorQueueFact {
        request,
        state: QueueState::Pending,
        revision: 1,
        payload_sha256: prepared.payload_sha256.clone(),
        payload_ref: prepared.payload_ref.clone(),
        claim: None,
        note: None,
    };
    audit_fact(connection, owner, &fact)?;
    Ok(fact)
}

pub(crate) fn next_message_id_in(
    connection: &rusqlite::Connection,
    session: &str,
    sender: &str,
) -> Result<u64> {
    if !token(session, 128) || !token(sender, 128) {
        return Err(Error::Denied("invalid Actor queue sender sequence scope"));
    }
    sender_sequence_in(connection, session, sender)?
        .checked_add(1)
        .ok_or(Error::Limit("Actor queue sender sequence exhausted"))
}

pub(crate) fn persist_pending(
    vault: &impl SecretStore,
    pending: &[(PreparedQueueCustody, &str)],
) -> Result<()> {
    for (index, (prepared, text)) in pending.iter().enumerate() {
        if let Err(error) = prepared.write(vault, text) {
            // No SQL commit attempted; only the completed prefix is ours.
            for (written, _) in &pending[..index] {
                let _ = written.discard(vault);
            }
            return Err(error);
        }
    }
    Ok(())
}

impl PreparedQueueCustody {
    // Also used by task-only construction while holding the original
    // Store connection across the bounded local encrypted write.
    pub(crate) fn write(&self, vault: &impl SecretStore, payload: &str) -> Result<()> {
        if payload.is_empty()
            || payload.len() > MAX_BODY
            || payload.contains('\0')
            || hash_payload(payload.as_bytes()) != self.payload_sha256
        {
            return Err(Error::Denied(
                "prepared queue payload differs from its immutable digest",
            ));
        }
        vault.put(&self.payload_ref, payload.as_bytes())
    }

    pub(crate) fn verify(&self, vault: &impl SecretStore) -> Result<()> {
        let bytes = vault.get(&self.payload_ref)?;
        if hash_payload(bytes.as_slice()) != self.payload_sha256 {
            return Err(Error::Denied(
                "prepared queue custody digest no longer matches",
            ));
        }
        Ok(())
    }

    pub(crate) fn discard(&self, vault: &impl SecretStore) -> Result<()> {
        vault.delete(&self.payload_ref)
    }
}

/// Metadata for one exact, disclosed native Run. No prompt or answer text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputExecution {
    pub turn: u64,
    pub status: crate::TurnStatus,
    pub attachment: crate::TurnAttachment,
    pub provider_dispatch_unknown: bool,
}

#[derive(Debug)]
pub struct InputDelivery {
    pub request_id: String,
    pub state: QueueState,
    /// Absent for an unwitnessed or unavailable Run, even if delivery settled.
    pub execution: Option<InputExecution>,
}

#[derive(Debug)]
pub struct InputActivity {
    /// Mailbox order across this branch's recipient sites, before priority and fairness.
    pub outstanding: Vec<ActorQueueView>,
    /// Witnessed Runs for accepted Inputs still awaiting finalization, by request ID.
    pub accepted_executions: BTreeMap<String, InputExecution>,
    /// Up to eight terminal deliveries, newest first. Not an execution queue.
    pub recent: Vec<InputDelivery>,
    pub latest_run: Option<InputExecution>,
    pub needs_reconciliation: bool,
}

pub(crate) fn pending_followup_in(
    c: &rusqlite::Connection,
    agent: crate::agent_owner::AgentKey<'_>,
    id: &str,
    revision: u64,
    browser: Option<&PrincipalId>,
) -> Result<(ActorQueueFact, String)> {
    let after = browser
        .map(|actor| web::registered_in(c, actor, agent, id).map(|r| r.after))
        .transpose()?;
    let (fact, send) = self_followup_in(c, agent, id, revision, after)?;
    if fact.state != QueueState::Pending || fact.claim.is_some() {
        return Err(Error::Conflict(
            "expected exact pending Input on this branch",
        ));
    }
    Ok((fact, send))
}

/// A sender token or request prefix alone is not provenance. Match the
/// original applied Send, including authorship of the staged text. Callers
/// check disposition, live writer and permissions in this same transaction.
fn self_followup_in(
    c: &rusqlite::Connection,
    agent: crate::agent_owner::AgentKey<'_>,
    id: &str,
    revision: u64,
    after: Option<u64>,
) -> Result<(ActorQueueFact, String)> {
    let (custody, send) = self_followup_custody_in(c, agent, id, after)?;
    if custody.current.revision != revision {
        return Err(Error::Conflict(
            "expected exact Input revision on this branch",
        ));
    }
    Ok((custody.current, send))
}

fn self_followup_custody_in(
    c: &rusqlite::Connection,
    agent: crate::agent_owner::AgentKey<'_>,
    id: &str,
    after: Option<u64>,
) -> Result<(QueueCustody, String)> {
    let user = crate::session_owner_user(c, agent.session)?;
    // Turn-bound Sends also record private attribution and publish Auto.
    // Only an explicit null in the original Send proves no Turn target.
    let send = db(c
        .query_row(
            "SELECT f.send_id FROM self_followups f JOIN agent_input_mutation_replay m
         ON m.actor_user_id=f.actor_user_id AND m.request_id=f.send_id
         WHERE f.queue_id=?1 AND f.actor_user_id=?2 AND m.session_id=?3 AND m.branch_id=?4
           AND m.operation='send' AND m.state='applied'
           AND json_array_length(m.result_json,'$.sent')=1
           AND json_extract(m.result_json,'$.sent[0].intent.kind')='followup'
           AND json_type(m.result_json,'$.sent[0].intent.after') IN ('null','integer')
           AND json_extract(m.result_json,'$.sent[0].intent.after') IS ?5",
            params![id, user, agent.session, agent.branch, after],
            |row| row.get::<_, String>(0),
        )
        .optional())?
    .ok_or(Error::Denied(
        "expected a single untargeted self-sent Followup",
    ))?;
    let custody = local_input_in(c, agent, id)?;
    let request = &custody.current.request;
    if !crate::is_sha256_id(id, "hi_")
        || request.target != QueueTarget::Auto
        || request.priority != 0
        || request.sender != crate::agent_input_plan::sender_token(&user)
        || custody.original.request != *request
    {
        return Err(Error::Denied("expected the owner's own published Followup"));
    }
    Ok((custody, send))
}

fn local_input_in(
    c: &rusqlite::Connection,
    agent: crate::agent_owner::AgentKey<'_>,
    id: &str,
) -> Result<QueueCustody> {
    let custody = custody_in(c, agent.session, agent.branch, id)?;
    let fact = &custody.current;
    if fact.request.recipient() != agent {
        return Err(Error::Conflict(
            "expected exact Input revision on this branch",
        ));
    }
    fact.request.validate()?;
    if fact.request.recipient_site != "local"
        || !crate::is_sha256_id(&fact.payload_ref, "sec_")
        || !crate::is_sha256_id(&fact.payload_sha256, "")
    {
        return Err(Error::Denied("expected local Queue custody"));
    }
    let scoped: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM audit WHERE session_id=?1 AND action=?2
         AND json_extract(data_json,'$.request_id')=?3)",
        params![agent.session, EXECUTION_SCOPE_ACTION, id],
        |row| row.get(0),
    ))?;
    if scoped {
        return Err(Error::Denied(
            "scoped Queue Input has a separate execution owner",
        ));
    }
    Ok(custody)
}

#[derive(Clone, Copy)]
enum Editor {
    Native(u64),
    Web,
}

impl Editor {
    fn browser(self, handle: &crate::SessionHandle) -> Option<&PrincipalId> {
        matches!(self, Self::Web).then(|| handle.actor())
    }
}

enum PendingOp<'a> {
    Editor(&'a str),
    Discard(&'a str),
}

fn discardable_input_in(
    c: &rusqlite::Connection,
    agent: crate::agent_owner::AgentKey<'_>,
    all: &[ActorQueueFact],
    id: &str,
    revision: u64,
) -> Result<ActorQueueFact> {
    // Staged Sends (including Turn-bound browser Inputs) publish Auto and
    // still require the original self-Followup proof.
    let old = current_fact(all, id)
        .filter(|fact| fact.request.recipient() == agent)
        .ok_or(Error::Denied("expected a Queue Input on this branch"))?;
    if old.request.target == QueueTarget::Auto {
        return pending_followup_in(c, agent, id, revision, None).map(|(fact, _)| fact);
    }
    require_projection_owner(id, None)?;
    let QueueCustody {
        original,
        current: fact,
        ..
    } = local_input_in(c, agent, id)?;
    // An ordinary Actor edit can change priority, never the target or sender.
    let expected = ActorQueueRequest {
        priority: fact.request.priority,
        ..original.request
    };
    let next = idle_turn(c, agent.session, agent.branch)?;
    if fact.revision != revision
        || fact.request != expected
        || fact.state != QueueState::Pending
        || fact.claim.is_some()
        || !fact.request.target.is_stale(next)
    {
        return Err(Error::Conflict("expected a stale pending Exact Input"));
    }
    Ok(fact)
}

fn place_in(
    tx: &rusqlite::Connection,
    actor: &PrincipalId,
    old: &ActorQueueFact,
    browser: Option<&PrincipalId>,
    anchor: &str,
    anchor_revision: u64,
    before: bool,
) -> Result<()> {
    if old.request.request_id == anchor {
        return Err(Error::Denied("pending Input cannot anchor itself"));
    }
    let (anchor_fact, _) = pending_followup_in(
        tx,
        old.request.recipient(),
        anchor,
        anchor_revision,
        browser,
    )?;
    if anchor_fact.request.writer_epoch != old.request.writer_epoch {
        return Err(Error::Conflict("pending anchor writer changed"));
    }
    old.request.require_open_for_payload(tx)?;
    let next = revise_in(tx, actor, old.clone(), QueueState::Pending, None)?;
    let placement = QueueMove {
        request_id: next.request.request_id,
        revision: next.revision,
        anchor: anchor.to_owned(),
        anchor_revision,
        before,
    };
    audit(
        tx,
        &old.request.session_id,
        actor,
        MOVE_ACTION,
        serde_json::to_value(placement)
            .map_err(|_| Error::Storage("cannot serialize pending Queue placement"))?,
    )?;
    Ok(())
}

fn editor_text<'a>(bytes: &'a [u8], old: &ActorQueueFact) -> Result<&'a str> {
    if hash_payload(bytes) != old.payload_sha256 {
        return Err(Error::Denied("queued private payload digest mismatch"));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| Error::Denied("queued private payload is not UTF-8"))?;
    if !safe_editor_text(text) {
        return Err(Error::Denied("queued Input is not safe editor text"));
    }
    Ok(text)
}

fn safe_editor_text(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_BODY
        && !text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
}

fn require_fenced_claim_in(
    c: &rusqlite::Connection,
    process: &crate::coordination::ProcessIdentity,
    claim: &QueueClaim,
) -> Result<()> {
    let scope = crate::store_scope::StoreScope::load(c)?;
    // Registration order includes direct opens. Only this exclusive registration
    // may have fenced the claimant; a clean stop or an intervening owner won't do.
    let fenced: bool = db(c.query_row(
        "WITH recent AS (
             SELECT seq,process_id,store_id,store_generation FROM local_coordination_events
             WHERE kind='process.registered' ORDER BY seq DESC LIMIT 2
         ) SELECT EXISTS(
             SELECT 1 FROM recent prev JOIN recent live ON prev.seq<live.seq
             JOIN local_process_incarnations p ON p.process_id=prev.process_id
             JOIN local_process_incarnations l ON l.process_id=live.process_id
             WHERE p.process_id=?1 AND l.process_id=?2
               AND p.store_id=?3 AND l.store_id=?3 AND prev.store_id=?3 AND live.store_id=?3
               AND p.store_generation=1 AND l.store_generation=1
               AND prev.store_generation=1 AND live.store_generation=1
               AND p.process_kind='owner_lock' AND l.process_kind='owner_lock'
               AND p.state='fenced' AND l.state='active' AND l.stopped_at IS NULL
               AND p.stopped_at=l.started_at
         )",
        params![
            claim.owner_process_id,
            process.process_id,
            scope.id().as_str()
        ],
        |row| row.get(0),
    ))?;
    if !fenced
        || scope.restore_generation() != 1
        || process.store_generation != 1
        || claim.owner_store_generation != Some(1)
    {
        return Err(Error::Denied(
            "Queue claimant is not the fenced previous owner",
        ));
    }
    Ok(())
}

// Delivery proof is not authority to edit, claim or retarget pending text.
enum DeliveryProof<'a> {
    Native(u64),
    Web,
    Composer(&'a str),
}

enum LostDelivery {
    Unstarted,
    Attached,
}

fn require_recovery_boundary_in<'a>(
    c: &rusqlite::Connection,
    process: &crate::coordination::ProcessIdentity,
    owner: &PrincipalId,
    branch: &crate::BranchInfo,
    old: &'a ActorQueueFact,
    writer_epoch: u64,
    recovery: LostDelivery,
) -> Result<&'a QueueClaim> {
    let claim = old
        .claim
        .as_ref()
        .ok_or(Error::Conflict("expected a claimed Input"))?;
    if !matches!(old.state, QueueState::Claimed | QueueState::Accepted)
        || old.request.writer_epoch != writer_epoch
        || claim.writer_epoch != writer_epoch
        || !token(&claim.recipient_actor, 128)
        || claim.message_id == 0
    {
        return Err(Error::Conflict("expected exact original Queue claim"));
    }
    require_fenced_claim_in(c, process, claim)?;
    let r = &old.request;
    let agent = r.recipient();
    let session = session_in(c, agent.session)?;
    let live = branch_in(c, agent.session, agent.branch)?;
    // Only the witnessed Run may have consumed the reserved Turn.
    // Exclude later Runs (even siblings) and context changes without a Run.
    let next_turn = match recovery {
        LostDelivery::Unstarted => claim.turn_id,
        LostDelivery::Attached => {
            if old.state != QueueState::Accepted || old.witnessed_turn_in(c)? != Some(claim.turn_id)
            {
                return Err(Error::Conflict(
                    "expected original witnessed Accepted Input",
                ));
            }
            claim
                .turn_id
                .checked_add(1)
                .ok_or(Error::Limit("Turn ID exhausted"))?
        }
    };
    let busy: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM runs WHERE session_id=?1 AND (turn_id>=?6 OR status='running'))
         OR EXISTS(SELECT 1 FROM branches WHERE session_id=?1 AND active_run IS NOT NULL)
         OR EXISTS(SELECT 1 FROM context_pending WHERE session_id=?1 AND branch_id=?3 AND state='pending')
         OR EXISTS(SELECT 1 FROM context_operations o JOIN context_plans p ON p.id=o.plan_id
                   WHERE p.target_session=?1 AND o.turn_id=?2)
         OR EXISTS(SELECT 1 FROM audit WHERE session_id=?1
                   AND action IN ('context.checkpoint','context.applied','agent.history_inherited')
                   AND seq>(SELECT seq FROM audit WHERE session_id=?1 AND action=?4
                            AND json_extract(data_json,'$.request.request_id')=?5
                            AND json_extract(data_json,'$.state')='claimed' ORDER BY seq LIMIT 1))",
        params![agent.session, claim.turn_id, agent.branch, ACTION, r.request_id, next_turn],
        |row| row.get(0),
    ))?;
    if busy
        || session.imported
        || session.next_turn != next_turn
        || branch.session_id != agent.session
        || live.id != branch.id
        || live.head != branch.head
        || live.revision != branch.revision
        || branch.active_run.is_some()
        || crate::context::needs_reconciliation_in(c, &session)?
    {
        return Err(Error::Conflict(
            "Queue Turn or original idle context changed",
        ));
    }
    crate::context::authorize_node(c, agent.session, &live.head, owner)?;
    crate::history_owner::source::require_private_audience(
        c,
        agent.session,
        &crate::session_owner_user(c, agent.session)?,
    )?;
    require_effect_hazards_clear_in(c, agent.session, None)?;
    crate::actor_authority_steer::require_close_boundary_in(c, agent)?;
    crate::job_exposure::require_settled_in(c, agent)?;
    let input = queued_input_request_id(agent.session, &r.request_id);
    require_controls_clear(actor_control::has_current_matching_in(
        c,
        agent.session,
        |f| {
            f.state.needs_inspection()
                || f.admission.turn_id == claim.turn_id
                || f.admission.input_request_id == input
        },
    )?)?;

    require_delivery_history_in(c, old)?;
    Ok(claim)
}

/// One original direct, tool-free attempt. The Queue witness identifies the Run;
/// neither an attached head nor a matching prompt is a substitute for it.
fn require_attached_run_in(
    c: &rusqlite::Connection,
    owner: &PrincipalId,
    claim: &QueueClaim,
    input: &crate::ActorInputAdmission,
) -> Result<crate::TurnStatus> {
    let agent = crate::agent_owner::AgentKey::new(&input.session_id, &input.branch_id);
    crate::subagents::require_detached_in(c, agent)?;
    crate::sandbox_owner::require_execution_in(c, agent.session)?;
    crate::sandbox_owner::require_released_in(c, agent)?;
    let conflict = || Error::Conflict("expected clean attached original Queue result");
    let row: Option<(String, String, Option<String>, String, String)> = db(c.query_row(
        "SELECT r.id,r.identity_json,i.metadata_json,json_extract(p.payload,'$.prompt'),t.payload
         FROM runs r JOIN sessions s ON s.id=r.session_id AND s.root_key=r.root_key
         JOIN branches b ON b.session_id=s.id AND b.id=r.branch_id
         JOIN nodes p ON p.session_id=s.id AND p.id=r.prompt_node AND p.kind='prompt'
         JOIN nodes t ON t.session_id=s.id AND t.id=r.final_node AND t.kind='turn'
         JOIN llm_operations o ON o.id=r.operation_id
         JOIN llm_attempts a ON a.run_id=r.id AND a.operation_id=o.id AND a.attempt_no=r.attempt_no
         JOIN invocation_receipts i ON i.run_id=r.id AND i.ordinal=1
         WHERE r.session_id=?1 AND r.branch_id=?2 AND r.turn_id=?3
           AND r.produced_from_head=?4 AND r.produced_from_revision=?5 AND r.produced_from_writer_epoch=?6
           AND r.owner_process_id=?7 AND r.owner_store_generation=?8
           AND r.status=json_extract(t.payload,'$.outcome') AND r.ended_at IS NOT NULL AND r.attach_status='attached'
           AND r.attempt_no=1 AND r.possible_effect=0 AND r.event_input_delivery_id IS NULL
           AND r.event_causal_root IS NULL AND r.event_causal_parent_hop IS NULL
           AND b.head=t.id AND b.revision=?5+2 AND t.parent_id=p.id AND p.parent_id=?4
           AND t.actor=?9 AND p.actor=?9 AND json_extract(p.payload,'$.turn_id')=?3
           AND json_type(p.payload,'$.has_input_media') IS NULL
           AND o.session_id=?1 AND o.origin_branch_id=?2 AND o.origin_head=?4
           AND o.origin_revision=?5 AND o.origin_writer_epoch=?6 AND o.prompt_node=p.id
           AND o.actor=?9 AND o.identity_json=r.identity_json AND o.routing_operation_id IS NULL
           AND o.settled_at IS NOT NULL
           AND a.dispatch_state='provider_settled' AND a.outcome=r.status AND a.settled_at IS NOT NULL
           AND i.identity_json=r.identity_json AND i.state='received'
           AND NOT EXISTS(SELECT 1 FROM llm_attempts WHERE operation_id=o.id AND attempt_no<>1)
           AND ((r.status='completed' AND o.state='completed' AND i.metadata_json IS NOT NULL
                 AND NOT EXISTS(SELECT 1 FROM invocation_receipts WHERE run_id=r.id AND ordinal<>1)
                 AND NOT EXISTS(SELECT 1 FROM retry_schedules WHERE operation_id=o.id)
                 AND NOT EXISTS(SELECT 1 FROM recovery_hints WHERE session_id=?1 AND state='open' AND operation_id=o.id))
                OR (r.status='failed' AND i.metadata_json IS NULL))
           AND NOT EXISTS(SELECT 1 FROM hazards WHERE run_id=r.id)
           AND NOT EXISTS(SELECT 1 FROM local_coordination_leases WHERE holder_process_id=?7
               AND state IN ('active','hazard') AND scope_kind='execution' AND run_id=r.id)
           AND NOT EXISTS(SELECT 1 FROM web_requests WHERE owner_process_id=?7
               AND owner_store_generation=?8 AND native_run_id=r.id)
           AND NOT EXISTS(SELECT 1 FROM pipeline_step_attempts WHERE native_run_id=r.id)
           AND NOT EXISTS(SELECT 1 FROM audit WHERE session_id=?1 AND action='actor.authority_steer'
               AND (json_extract(data_json,'$.request.turn_id')=?3 OR json_extract(data_json,'$.state')='unknown'))",
        params![
            agent.session, agent.branch, input.turn_id, input.branch_head, input.branch_revision,
            input.writer_epoch, claim.owner_process_id, claim.owner_store_generation, owner.as_str()
        ],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
    ).optional())?;
    let (run, identity, metadata, prompt, result) = row.ok_or_else(conflict)?;
    let identity: InvocationIdentity = crate::decode(&identity)?;
    let turn: aw_agent_core::TurnRecord = crate::decode(&result)?;
    let original = crate::journal::original_run_receipts(c, &run)?;
    let [segment] = original.authority_segments.as_slice() else {
        return Err(conflict());
    };
    // Match the same envelope the original foreground driver verified. The
    // message sequence alone does not bind the receiver or Exact target.
    use aw_agent_core::runtime::{HostRuntime, SessionBinding};
    use aw_agent_kernel::message::{ActorMessage, ContentType, Kind, TurnTarget};
    let receiver = claim.recipient_actor.parse().map_err(|_| conflict())?;
    let binding = SessionBinding::from_trusted_host(
        agent.session,
        std::num::NonZeroU64::new(input.writer_epoch),
    )?;
    let message = ActorMessage {
        id: input.message_id,
        source_sequence: input.message_id,
        from: receiver,
        to: receiver,
        kind: Kind::Input,
        turn: TurnTarget::Exact(input.turn_id),
        priority: input.priority,
        payload: prompt,
        content_type: ContentType::Text,
    };
    let expected = HostRuntime::initial_authority_segment(
        owner,
        receiver,
        &binding,
        &message,
        input.turn_id,
        None,
    )?;
    // A retry's admission commits before the start transaction checks budget.
    // It cannot replace even one positive no-dispatch receipt.
    let first = original.invocations.first().ok_or_else(conflict)?;
    let count = original.invocations.len();
    let trailing = turn.outcome == aw_agent_core::Outcome::Failed
        && count <= usize::from(aw_agent_core::MAX_PRE_DISPATCH_RETRIES)
        && original.admissions.len() == count + 1;
    if identity.actor != *owner
        || *segment != expected
        || (!trailing && original.admissions.len() != count)
        || original.has_unfinished_effect
        || !original.tool_records.is_empty()
        || turn.needs_reconciliation
        || turn.id != input.turn_id
        || turn.actor.as_ref() != Some(owner)
        || turn.profile != identity.account_id
        || turn.model != identity.model
        || turn.prompt != message.payload
        || hash_payload(message.payload.as_bytes()) != input.payload_sha256
        || crate::json(&turn.invocations)? != crate::json(&original.invocations)?
        || !turn.tool_records.is_empty()
    {
        return Err(conflict());
    }
    let mut ids = BTreeSet::new();
    for (ordinal, admission) in (1..).zip(original.admissions.values()) {
        admission.validate()?;
        if admission.ordinal != ordinal
            || admission.authority_segment != segment.ordinal
            || admission.authority_fingerprint != segment.fingerprint
            || admission.identity != identity
            || (trailing
                && (admission.tool_declarations.is_none()
                    || admission.tool_declarations != first.tool_declarations
                    || !ids.insert(&admission.invocation_id)))
        {
            return Err(conflict());
        }
    }
    for (invocation, admission) in original
        .invocations
        .iter()
        .zip(original.admissions.values())
    {
        if invocation.ordinal != admission.ordinal
            || invocation.identity != identity
            || invocation.tool_declarations != admission.tool_declarations
        {
            return Err(conflict());
        }
    }
    if turn.outcome == aw_agent_core::Outcome::Failed {
        if !original.assistants.is_empty()
            || !turn.answer.is_empty()
            || turn.meta.is_some()
            || !matches!(turn.context_messages.as_slice(), [user]
                if user.role == aw_agent_core::Role::User && user.content == turn.prompt)
            || original
                .invocations
                .iter()
                .any(|i| i.outcome != "not_dispatched" || i.meta.is_some())
        {
            return Err(conflict());
        }
        require_undispatched_in(c, &run, count, trailing)?;
        return Ok(crate::TurnStatus::Failed);
    }
    let ([invocation], [assistant], Some(metadata)) = (
        original.invocations.as_slice(),
        original.assistants.as_slice(),
        metadata,
    ) else {
        return Err(conflict());
    };
    if invocation.outcome != "response_received"
        || !invocation.meta.as_ref().is_some_and(|meta| meta.complete())
        || crate::json(&invocation.meta)? != metadata
        || turn.meta != invocation.meta
        || assistant.role != aw_agent_core::Role::Assistant
        || !assistant.tool_calls.is_empty()
        || assistant.content != turn.answer
        || turn.answer.trim().is_empty()
        || !turn.can_advance_queue()
        || turn.error.is_some()
    {
        return Err(conflict());
    }
    Ok(crate::TurnStatus::Completed)
}

// The ordinal projection loses order and duplicates. Require one segment,
// admission/start/finish triples, then at most one admission and nothing else.
// Only the triples may have receipts; zero spend alone proves nothing.
fn require_undispatched_in(
    c: &rusqlite::Connection,
    run: &str,
    count: usize,
    trailing: bool,
) -> Result<()> {
    // An interactive offer is not authorization. Stop leaves a cancelled
    // schedule and an interrupted operation, not an interrupted Run. A
    // budget-deferred fast retry can leave one admission but no start;
    // require the exact dismissed hint if it also created a durable wait.
    let verified: bool = db(c.query_row(
        "WITH events AS (
           SELECT kind,payload,row_number() OVER (ORDER BY seq) AS pos
           FROM run_events WHERE run_id=?1
         ) SELECT EXISTS(
           SELECT 1 FROM runs r JOIN llm_operations o ON o.id=r.operation_id
           LEFT JOIN retry_schedules w ON w.operation_id=o.id
           WHERE r.id=?1 AND w.claimed_by_client IS NULL AND w.claim_generation IS NULL
             AND (NOT ?3 OR (w.operation_id IS NULL AND NOT EXISTS(
                 SELECT 1 FROM recovery_hints WHERE operation_id=o.id))
               OR (w.state='cancelled' AND EXISTS(
                 SELECT 1 FROM recovery_hints h WHERE h.operation_id=o.id AND h.kind='retry_scheduled'
                   AND h.state='dismissed' AND h.session_id=r.session_id AND h.branch_id=r.branch_id
                   AND json_extract(h.action_json,'$.run_id')=r.id
                   AND json_extract(h.action_json,'$.effects_unknown')=0
                   AND json_extract(h.action_json,'$.provider_dispatch_unknown')=0)))
             AND ((o.state='failed' AND w.operation_id IS NULL)
               OR (o.state='failed' AND o.kind='interactive' AND w.state='waiting_user'
                   AND w.next_attempt_no=2 AND w.due_at IS NULL)
               OR (o.state='interrupted' AND o.kind='autonomous' AND w.state='cancelled'
                   AND w.next_attempt_no=2))
             AND NOT EXISTS(SELECT 1 FROM commit_log WHERE entity_type='llm_operation'
                 AND entity_id=o.id AND kind='llm.retry_authorized')
             AND NOT EXISTS(SELECT 1 FROM recovery_hints h WHERE h.operation_id=o.id AND h.state='open'
                 AND (h.kind NOT IN ('retry_available','llm_unknown') OR h.severity='blocking'
                   OR h.session_id<>r.session_id OR h.branch_id<>r.branch_id
                   OR json_extract(h.action_json,'$.run_id') IS NOT r.id
                   OR json_extract(h.action_json,'$.effects_unknown') IS NOT 0
                   OR json_extract(h.action_json,'$.provider_dispatch_unknown') IS NOT 0))
             AND (SELECT count(*)=?2 AND max(ordinal)=?2 AND count(*) FILTER (
                    WHERE identity_json=r.identity_json AND state='received' AND metadata_json IS NULL
                      AND settled_tokens=0 AND settled_usd_micros=0)=?2
                  FROM invocation_receipts WHERE run_id=r.id)
             AND (SELECT count(*)=1+3*?2+?3 AND count(*) FILTER (
                    WHERE kind=json_extract(payload,'$.type') AND pos=CASE kind
                      WHEN 'authority_segment_started' THEN 1
                      WHEN 'model_invocation_admitted' THEN 3*json_extract(payload,'$.admission.ordinal')-1
                      WHEN 'invocation_started' THEN 3*json_extract(payload,'$.ordinal')
                      WHEN 'invocation_finished' THEN 3*json_extract(payload,'$.record.ordinal')+1
                    END)=count(*) FROM events)
         )",
        params![run, count, trailing],
        |row| row.get(0),
    ))?;
    if !verified {
        return Err(Error::Conflict(
            "check original no-dispatch receipts and pending retries before closing delivery",
        ));
    }
    Ok(())
}

// The claim and any ACK must carry exactly the last Pending revision,
// including replacement ciphertext for an explicitly edited Followup.
fn require_delivery_history_in(c: &rusqlite::Connection, old: &ActorQueueFact) -> Result<()> {
    use QueueState::{Accepted, Claimed, Pending};

    let r = &old.request;
    let all = events(c, &r.session_id)?;
    reserve_audit(all.len(), 0, future_facts(&all))?;
    if current_facts(&all, |f| &f.request.request_id).any(|f| {
        f.request.request_id != r.request_id
            && (matches!(f.state, Claimed | Accepted)
                || (f.state == Pending && f.payload_ref == old.payload_ref))
    }) {
        return Err(Error::Conflict(
            "another Queue delivery requires inspection",
        ));
    }
    let original_ref: String = db(c.query_row(
        "SELECT payload_ref FROM self_followups WHERE queue_id=?1",
        [&r.request_id],
        |row| row.get(0),
    ))?;
    let mut previous: Option<&ActorQueueFact> = None;
    let history = all.iter().filter(|f| f.request.request_id == r.request_id);
    for (index, fact) in history.enumerate() {
        let valid = match (previous, fact.state) {
            (None, Pending) => fact.is_original_custody() && fact.payload_ref == original_ref,
            (Some(last), Pending) => last.state == Pending && fact.claim.is_none(),
            (Some(last), Claimed | Accepted) => {
                matches!(
                    (last.state, fact.state),
                    (Pending, Claimed) | (Claimed, Accepted)
                ) && fact.claim == old.claim
                    && fact.payload_ref == last.payload_ref
                    && fact.payload_sha256 == last.payload_sha256
            }
            _ => false,
        };
        if !valid || fact.request != *r || fact.revision != index as u64 + 1 || fact.note.is_some()
        {
            return Err(Error::Conflict("Queue claim differs from pending custody"));
        }
        previous = Some(fact);
    }
    if previous != Some(old) {
        return Err(Error::Conflict("Queue claim changed"));
    }
    Ok(())
}

impl SessionStore {
    /// One idle local pin, without a journal. The first recorded wait is
    /// not admission under the host's current settings or a reason to wake work.
    pub fn inspect_idle_branch_inputs(
        &self,
        actor: &PrincipalId,
        store_id: &str,
        session: &str,
        branch: &str,
        revision: u64,
    ) -> Result<(InputActivity, Option<crate::PendingRetry>)> {
        self.read_agent_snapshot(|tx| {
            if crate::store_scope::StoreId::load(tx)?.as_str() != store_id {
                return Err(Error::Denied("Input view belongs to a different Store"));
            }
            require_metadata_owner_in(tx, actor, session)?;
            let pin = crate::idle_agent_branch_in(tx, actor, session, branch)?;
            if pin.revision != revision
                || !matches!(
                    crate::resources::session_target_in(tx, session)?,
                    crate::SessionExecutionTarget::Local { .. }
                )
            {
                return Err(Error::Denied("expected the same local Agent revision"));
            }
            crate::context::authorize_tree(tx, session, actor)?;
            let key = crate::agent_owner::AgentKey::new(session, branch);
            let activity = input_activity_in(tx, actor, key)?;
            let mut waits = Self::pending_retries_in(tx, actor, key, Default::default(), 1, false)?;
            Ok((activity, waits.pop()))
        })
    }
}

fn observe_input_in(
    tx: &rusqlite::Connection,
    actor: &PrincipalId,
    key: crate::agent_owner::AgentKey<'_>,
    turn: u64,
) -> Result<Option<InputExecution>> {
    match crate::turn_observation::metadata_for_view_in(tx, actor, key, turn) {
        Ok(Some(run)) => Ok(Some(InputExecution {
            turn,
            status: run.status,
            attachment: run.attachment,
            provider_dispatch_unknown: run.provider_dispatch_unknown,
        })),
        // Losing a source must not hide unrelated mailbox entries.
        Ok(None) | Err(Error::Denied(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

// Requires Session ownership and exact Agent View in this read snapshot.
fn input_activity_in(
    tx: &rusqlite::Connection,
    actor: &PrincipalId,
    key: crate::agent_owner::AgentKey<'_>,
) -> Result<InputActivity> {
    const RECENT: usize = 8;
    let session = key.session;
    let mut order = MailboxOrder::default();
    let mut recent = std::collections::VecDeque::new();
    order.scan_in(tx, session, |order, fact| {
        let outstanding = fact.outstanding_on(session, key.branch);
        if fact.request.session_id == session
            && fact.request.branch_id == key.branch
            && matches!(fact.state, QueueState::Settled | QueueState::Inspected)
        {
            order.live.remove(&fact.request.request_id);
            if recent.len() == RECENT {
                recent.pop_back();
            }
            recent.push_front(fact);
        } else {
            order.record(fact, outstanding);
        }
    })?;
    let observe = |turn| observe_input_in(tx, actor, key, turn);
    let latest: Option<u64> = db(tx.query_row(
        "SELECT max(turn_id) FROM runs WHERE session_id=?1 AND branch_id=?2",
        params![session, key.branch],
        |r| r.get(0),
    ))?;
    let latest_run = latest.map(observe).transpose()?.flatten();
    let witnessed = |fact: &ActorQueueFact| match fact.witnessed_turn_in(tx)? {
        Some(turn) if Some(turn) == latest => Ok(latest_run),
        Some(turn) => observe(turn),
        None => Ok(None),
    };
    let mut outstanding = Vec::with_capacity(order.live.len());
    let mut accepted_executions = BTreeMap::new();
    for fact in order.ordered() {
        if fact.state == QueueState::Accepted {
            if let Some(run) = witnessed(fact)? {
                accepted_executions.insert(fact.request.request_id.clone(), run);
            }
        }
        outstanding.push(ActorQueueView::from(fact));
    }
    let recent = recent
        .into_iter()
        .map(|fact| {
            let execution = witnessed(&fact)?;
            Ok(InputDelivery {
                request_id: fact.request.request_id,
                state: fact.state,
                execution,
            })
        })
        .collect::<Result<_>>()?;
    Ok(InputActivity {
        outstanding,
        accepted_executions,
        recent,
        latest_run,
        needs_reconciliation: crate::context::needs_reconciliation_in(
            tx,
            &session_in(tx, session)?,
        )?,
    })
}

impl crate::SessionHandle {
    /// Branch-local observation. Never open ciphertext, claim work or infer
    /// an answer from mailbox settlement, the latest Turn or prompt equality.
    pub fn input_activity(&self) -> Result<InputActivity> {
        let branch = self.branch()?;
        let session = self.session_id();
        let actor = self.actor();
        self.store().read_agent_snapshot(|tx| {
            require_metadata_owner_in(tx, actor, session)?;
            let key = crate::agent_owner::AgentKey::new(session, &branch.id);
            crate::agent_owner::authorize_permission(tx, actor, key, crate::AgentPermission::View)?;
            input_activity_in(tx, actor, key)
        })
    }

    fn require_input_manager_in(
        &self,
        tx: &rusqlite::Connection,
        agent: crate::agent_owner::AgentKey<'_>,
        writer_epoch: u64,
    ) -> Result<()> {
        writer(tx, self.actor(), agent.session, writer_epoch)?;
        crate::agent_owner::authorize_permission(
            tx,
            self.actor(),
            agent,
            crate::AgentPermission::Manage,
        )?;
        crate::resources::project::require_active_agent_project(tx, agent)
    }

    fn mutate_pending<T>(
        &self,
        op: PendingOp<'_>,
        revision: u64,
        editor: Editor,
        apply: impl FnOnce(
            &SessionStore,
            rusqlite::Transaction<'_>,
            &[ActorQueueFact],
            &ActorQueueFact,
        ) -> Result<T>,
    ) -> Result<T> {
        let store = self.store();
        let branch = self.branch()?;
        let agent = crate::agent_owner::AgentKey::new(self.session_id(), &branch.id);
        let mut conn = store.connection()?;
        crate::coordination::require_journal_owner(
            conn.process.as_ref(),
            self.owner_incarnation(),
        )?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let writer_epoch = match editor {
            Editor::Native(epoch) => {
                self.require_input_manager_in(&tx, agent, epoch)?;
                epoch
            }
            Editor::Web => self.require_web_editor_in(&tx, &branch)?,
        };
        let all = events(&tx, agent.session)?;
        let old = match op {
            PendingOp::Editor(id) => {
                pending_followup_in(&tx, agent, id, revision, editor.browser(self))?.0
            }
            PendingOp::Discard(id) => discardable_input_in(&tx, agent, &all, id, revision)?,
        };
        if old.request.writer_epoch != writer_epoch {
            return Err(Error::Conflict("pending Input writer changed"));
        }
        crate::agent_owner::changed(&tx, agent)?;
        apply(&store, tx, &all, &old)
    }

    /// Replace only the displayed text. The original sender, position, target
    /// and priority stay with the same Queue request.
    pub fn edit_pending_input(
        &self,
        id: &str,
        revision: u64,
        writer_epoch: u64,
        text: &str,
    ) -> Result<()> {
        self.edit_followup(id, revision, Editor::Native(writer_epoch), text)
    }

    fn edit_followup(&self, id: &str, revision: u64, editor: Editor, text: &str) -> Result<()> {
        if !safe_editor_text(text) {
            return Err(Error::Limit("pending Input requires 1..65536 safe bytes"));
        }
        self.mutate_pending(
            PendingOp::Editor(id),
            revision,
            editor,
            |store, tx, all, old| {
                store.replace_pending_in(tx, self.actor(), all, old, text, old.request.priority)?;
                Ok(())
            },
        )
    }

    /// Move within one scheduling class. Only the moved receipt advances;
    /// neither ciphertext nor any sender sequence is reissued.
    #[allow(clippy::too_many_arguments)]
    pub fn move_pending_input(
        &self,
        id: &str,
        revision: u64,
        writer_epoch: u64,
        anchor: &str,
        anchor_revision: u64,
        before: bool,
    ) -> Result<()> {
        self.move_followup(
            id,
            revision,
            Editor::Native(writer_epoch),
            anchor,
            anchor_revision,
            before,
        )
    }

    fn move_followup(
        &self,
        id: &str,
        revision: u64,
        editor: Editor,
        anchor: &str,
        anchor_revision: u64,
        before: bool,
    ) -> Result<()> {
        self.mutate_pending(
            PendingOp::Editor(id),
            revision,
            editor,
            |store, tx, all, old| {
                reserve_audit(all.len(), 1, future_facts(all))?;
                place_in(
                    &tx,
                    self.actor(),
                    old,
                    editor.browser(self),
                    anchor,
                    anchor_revision,
                    before,
                )?;
                store.commit_and_wake(tx)
            },
        )
    }

    /// Read a previously pulled or recovered native draft using the same
    /// Queue ID and revision. Recheck the original branch, owner and custody.
    pub fn saved_input_draft(&self, id: &str, revision: u64, writer_epoch: u64) -> Result<String> {
        let store = self.store();
        let branch = self.branch()?;
        let agent = crate::agent_owner::AgentKey::new(self.session_id(), &branch.id);
        let mut c = store.connection()?;
        crate::coordination::require_journal_owner(c.process.as_ref(), self.owner_incarnation())?;
        let tx = db(c.transaction())?;
        self.require_input_manager_in(&tx, agent, writer_epoch)?;
        let retired = custody_in(&tx, agent.session, agent.branch, id)?.current;
        if !matches!(retired.state, QueueState::Deleted | QueueState::Inspected)
            || revision.checked_add(1) != Some(retired.revision)
        {
            return Err(Error::Conflict("no saved Input at this Queue revision"));
        }
        store.read_pulled_in(&tx, self.actor(), &retired, revision)
    }

    /// Retire only an exact native self-Followup. Commit the unsent
    /// encrypted Agent draft and keyed receipt before returning editor text.
    pub fn pull_pending_input(&self, id: &str, revision: u64, writer_epoch: u64) -> Result<String> {
        self.mutate_pending(
            PendingOp::Editor(id),
            revision,
            Editor::Native(writer_epoch),
            |store, tx, _, old| {
                store.transfer_draft_in(
                    tx,
                    self.actor(),
                    old,
                    DraftDisposition::Pull(None),
                    |text, _| text.to_owned(),
                )
            },
        )
    }

    /// Recover text only from the previous exclusive owner's proven pre-Run
    /// claim. Inspection is terminal; the caller gets an unsent draft, not a retry.
    pub fn recover_unstarted_input(
        &self,
        id: &str,
        revision: u64,
        writer_epoch: u64,
    ) -> Result<String> {
        self.retire_unstarted_followup(
            id,
            revision,
            DeliveryProof::Native(writer_epoch),
            |text, _| text.to_owned(),
        )
    }

    fn retire_unstarted_followup<T>(
        &self,
        id: &str,
        revision: u64,
        editor: DeliveryProof<'_>,
        capture: impl FnOnce(&str, Option<(String, u64)>) -> T,
    ) -> Result<T> {
        let disposition = if matches!(editor, DeliveryProof::Native(_)) {
            DraftDisposition::Recover
        } else {
            DraftDisposition::ConfirmedCopy
        };
        self.with_fenced_input(
            id,
            revision,
            editor,
            LostDelivery::Unstarted,
            |store, tx, old, _| {
                actor_admission::inspect_unstarted_queue_in(&tx, self.actor(), old, RECOVERY_NOTE)?;
                crate::agent_owner::changed(&tx, old.request.recipient())?;
                store.transfer_draft_in(tx, self.actor(), old, disposition, capture)
            },
        )
    }

    /// Close missed settlement of the previous exclusive owner's exact
    /// self-Followup revision. A failed Run requires non-dispatch evidence;
    /// its unanswered prompt stays in attached history. Never repeat any work.
    pub fn reconcile_accepted_input(
        &self,
        id: &str,
        revision: u64,
        writer_epoch: u64,
    ) -> Result<InputExecution> {
        self.reconcile_followup(id, revision, DeliveryProof::Native(writer_epoch))
    }

    fn reconcile_followup(
        &self,
        id: &str,
        revision: u64,
        editor: DeliveryProof<'_>,
    ) -> Result<InputExecution> {
        self.with_fenced_input(
            id,
            revision,
            editor,
            LostDelivery::Attached,
            |store, tx, old, claim| {
                let status =
                    actor_admission::settle_attached_queue_in(&tx, self.actor(), old, |input| {
                        require_attached_run_in(&tx, self.actor(), claim, input)
                    })?;
                let retired = revise_in(&tx, self.actor(), old.clone(), QueueState::Settled, None)?;
                crate::agent_owner::changed(&tx, old.request.recipient())?;
                store.commit_queue_retirement(tx, self.actor(), &retired)?;
                Ok(InputExecution {
                    turn: claim.turn_id,
                    status,
                    attachment: crate::TurnAttachment::Attached,
                    provider_dispatch_unknown: false,
                })
            },
        )
    }

    fn with_fenced_input<T>(
        &self,
        id: &str,
        revision: u64,
        editor: DeliveryProof<'_>,
        recovery: LostDelivery,
        apply: impl FnOnce(
            &SessionStore,
            rusqlite::Transaction<'_>,
            &ActorQueueFact,
            &QueueClaim,
        ) -> Result<T>,
    ) -> Result<T> {
        let store = self.store();
        if store.inner.mode != crate::StoreMode::OwnerLock {
            return Err(Error::Denied(
                "Input recovery requires the exclusive Store owner",
            ));
        }
        let branch = self.branch()?;
        let agent = crate::agent_owner::AgentKey::new(self.session_id(), &branch.id);
        let mut conn = store.connection()?;
        crate::coordination::require_journal_owner(
            conn.process.as_ref(),
            self.owner_incarnation(),
        )?;
        let process = conn
            .process
            .as_ref()
            .ok_or(Error::Denied("missing Store owner"))?;
        let tx = db(conn
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (writer_epoch, after) = match editor {
            DeliveryProof::Native(epoch) => {
                self.require_input_manager_in(&tx, agent, epoch)?;
                (epoch, None)
            }
            source => {
                let epoch = self.require_web_editor_in(&tx, &branch)?;
                let original = if let DeliveryProof::Composer(request) = source {
                    web::composer_in(&tx, self.actor(), agent, id, request)?
                } else {
                    web::registered_in(&tx, self.actor(), agent, id)?
                };
                original.settled_binding_in(&tx, process, self.actor(), agent, epoch)?;
                (epoch, Some(original.after))
            }
        };
        let (old, _) = self_followup_in(&tx, agent, id, revision, after)?;
        let claim = require_recovery_boundary_in(
            &tx,
            process,
            self.actor(),
            &branch,
            &old,
            writer_epoch,
            recovery,
        )?;
        apply(&store, tx, &old, claim)
    }

    /// Discard the displayed revision of a pending self-Followup or a local
    /// Exact Input that missed its Turn. Neither discloses nor retargets text.
    pub fn discard_pending_input(&self, id: &str, revision: u64, writer_epoch: u64) -> Result<()> {
        self.discard_followup(
            PendingOp::Discard(id),
            revision,
            Editor::Native(writer_epoch),
        )
    }

    fn discard_followup(&self, op: PendingOp<'_>, revision: u64, editor: Editor) -> Result<()> {
        self.mutate_pending(op, revision, editor, |store, tx, _, old| {
            let retired = revise_in(&tx, self.actor(), old.clone(), QueueState::Deleted, None)?;
            store.commit_queue_retirement(tx, self.actor(), &retired)
        })
    }
}

const RECOVERY_NOTE: &str = "owner lost before dispatch; retired to unsent draft";

enum DraftDisposition<'a> {
    Pull(Option<&'a crate::host_operation::HostInputOperation>),
    Recover,
    // Browser retirement is separate from its previous explicit copy.
    ConfirmedCopy,
}

impl SessionStore {
    fn transfer_draft_in<T>(
        &self,
        tx: rusqlite::Transaction<'_>,
        owner: &PrincipalId,
        old: &ActorQueueFact,
        disposition: DraftDisposition<'_>,
        capture: impl FnOnce(&str, Option<(String, u64)>) -> T,
    ) -> Result<T> {
        let vault = self.existing_local_secret_store()?;
        let bytes = vault.get(&old.payload_ref)?;
        let text = editor_text(&bytes, old)?;
        let (state, note, keyed) = match disposition {
            DraftDisposition::Pull(keyed) => (QueueState::Deleted, None, keyed),
            _ => (QueueState::Inspected, Some(RECOVERY_NOTE), None),
        };
        revise_in(&tx, owner, old.clone(), state, note)?;
        let draft = if matches!(disposition, DraftDisposition::ConfirmedCopy) {
            None
        } else {
            Some(self.save_pulled_in(&tx, owner, old, text, keyed)?)
        };
        self.commit_and_wake(tx)?;
        // The separate draft is durable. A sweep can retry this exact reference.
        let _ = vault.delete(&old.payload_ref);
        Ok(capture(text, draft))
    }

    pub(crate) fn write_prepared_queue_custody(
        &self,
        prepared: &PreparedQueueCustody,
        payload: &str,
    ) -> Result<()> {
        prepared.write(&self.local_secret_store()?, payload)
    }

    pub(crate) fn verify_prepared_queue_custody(
        &self,
        prepared: &PreparedQueueCustody,
    ) -> Result<()> {
        prepared.verify(&self.existing_local_secret_store()?)
    }

    pub(crate) fn discard_prepared_queue_custody(
        &self,
        prepared: &PreparedQueueCustody,
    ) -> Result<()> {
        prepared.discard(&self.existing_local_secret_store()?)
    }

    /// Persist encrypted custody BEFORE an immutable Pending fact. Only an
    /// existing on-disk private owner store is supported; minimal/stateless
    /// and in-memory stores cannot claim restart durability.
    pub fn actor_queue_enqueue(
        &self,
        owner: &PrincipalId,
        request: ActorQueueRequest,
        payload: &str,
    ) -> Result<ActorQueueFact> {
        self.actor_queue_enqueue_inner(owner, request, payload, false, None, None)
            .map(|(fact, _)| fact)
    }

    /// P6-9D2A: original journaled Agent's explicitly Host/Write-granted
    /// model-origin Input admission. Only the *current SQLite writer* mints
    /// source_sequence within the SAME BEGIN IMMEDIATE collision transaction,
    /// after checking every historical original Input/Control/Queue/Notify
    /// sender sequence. The caller supplies message_id=0 (not authority),
    /// and a deterministic once-per-originating-Turn request ID; no model
    /// supplied number or actor generation can reserve a future sequence.
    pub fn actor_queue_enqueue_minted(
        &self,
        owner: &PrincipalId,
        request: ActorQueueRequest,
        payload: &str,
    ) -> Result<ActorQueueFact> {
        self.actor_queue_enqueue_minted_at_revision(owner, request, payload, None)
    }

    /// Optional host Agent CAS at the actual queue acceptance transaction.
    /// Ordinary additive input requires no revision. Neither a failed CAS
    /// nor an existing request advances the Agent or accepts new custody.
    pub fn actor_queue_enqueue_minted_at_revision(
        &self,
        owner: &PrincipalId,
        request: ActorQueueRequest,
        payload: &str,
        expected_rev: Option<u64>,
    ) -> Result<ActorQueueFact> {
        if request.message_id != 0 {
            return Err(Error::Denied(
                "host-minted queued Input rejects caller-supplied message sequence",
            ));
        }
        self.actor_queue_enqueue_inner(owner, request, payload, true, expected_rev, None)
            .map(|(fact, _)| fact)
    }

    /// Project an authorized EventInput into the original Queue. Repeat
    /// delivery returns exact custody without allocating another sender sequence.
    pub fn actor_queue_admit_event_input(
        &self,
        owner: &PrincipalId,
        request: ActorQueueRequest,
        payload: &str,
    ) -> Result<(ActorQueueFact, bool)> {
        self.actor_queue_admit_projection(
            owner,
            request,
            payload,
            None,
            QueueProjection::EventInput,
        )
    }

    /// Commit a fresh delegated continuation's budget reservation with its
    /// original Queue custody. Replay consumes neither budget nor sequence.
    pub fn actor_queue_admit_continuation(
        &self,
        owner: &PrincipalId,
        request: ActorQueueRequest,
        payload: &str,
        expected_rev: Option<u64>,
    ) -> Result<(ActorQueueFact, bool)> {
        self.actor_queue_admit_projection(
            owner,
            request,
            payload,
            expected_rev,
            QueueProjection::Continuation,
        )
    }

    fn actor_queue_admit_projection(
        &self,
        owner: &PrincipalId,
        request: ActorQueueRequest,
        payload: &str,
        expected_rev: Option<u64>,
        projection: QueueProjection,
    ) -> Result<(ActorQueueFact, bool)> {
        let prefix = match projection {
            QueueProjection::EventInput => "edi_",
            QueueProjection::Continuation => "jc_",
        };
        if request.message_id != 0
            || request.target != QueueTarget::Auto
            || request.priority != 0
            || !is_projection_id(&request.request_id, prefix)
        {
            return Err(Error::Denied("invalid Actor Queue projection"));
        }
        self.actor_queue_enqueue_inner(
            owner,
            request,
            payload,
            true,
            expected_rev,
            Some(QueueReplay::Projection(projection)),
        )
    }

    /// Accept direct host text in the original queue. The prepared token is
    /// bound to this Store; the live owner supplies only its actual runtime
    /// binding. Caller permission and replay are rechecked in the acceptance
    /// transaction, which also records the immutable origin locator.
    pub fn agent_send_accept(
        &self,
        owner: &PrincipalId,
        prepared: &crate::PreparedAgentSend,
        request: ActorQueueRequest,
    ) -> Result<ActorQueueView> {
        self.agent_send_accept_for_turn(owner, prepared, request, None)
    }

    /// An optional bound Turn requires the fresh Input to win the ordinary
    /// mailbox's next slot in the same transaction that accepts custody.
    pub fn agent_send_accept_for_turn(
        &self,
        owner: &PrincipalId,
        prepared: &crate::PreparedAgentSend,
        request: ActorQueueRequest,
        next_turn: Option<u64>,
    ) -> Result<ActorQueueView> {
        self.agent_send_admit_for_turn(owner, prepared, request, next_turn)
            .map(|admission| admission.receipt)
    }

    /// Retain the Queue transaction's fresh-or-replayed decision for wake delivery.
    pub fn agent_send_admit_for_turn(
        &self,
        owner: &PrincipalId,
        prepared: &crate::PreparedAgentSend,
        request: ActorQueueRequest,
        next_turn: Option<u64>,
    ) -> Result<AgentSendAdmission> {
        prepared.operation.require_store(self)?;
        if request.request_id != prepared.request_id()
            || request.session_id != prepared.session_id()
            || request.branch_id != prepared.branch_id()
            || request.message_id != 0
            || request.target != QueueTarget::Auto
            || request.priority != 0
        {
            return Err(Error::Denied(
                "host send differs from its prepared runtime target",
            ));
        }
        // Factual replay may outlive the runtime writer. No new custody or
        // sequence is allocated for that read.
        if let Some(receipt) = self.agent_send_replay(prepared)? {
            return Ok(AgentSendAdmission {
                receipt,
                newly_accepted: false,
            });
        }
        let (fact, newly_accepted) = self.actor_queue_enqueue_inner(
            owner,
            request,
            prepared.text.as_str(),
            true,
            prepared.operation.expected_rev(),
            Some(QueueReplay::DirectSend(prepared, next_turn)),
        )?;
        Ok(AgentSendAdmission {
            receipt: (&fact).into(),
            newly_accepted,
        })
    }

    fn actor_queue_enqueue_inner(
        &self,
        owner: &PrincipalId,
        mut request: ActorQueueRequest,
        payload: &str,
        mint_sequence: bool,
        expected_rev: Option<u64>,
        replay: Option<QueueReplay<'_>>,
    ) -> Result<(ActorQueueFact, bool)> {
        if mint_sequence {
            request.message_id = 1;
        }
        request.validate()?;
        let projection = match replay {
            Some(QueueReplay::Projection(projection)) => Some(projection),
            _ => None,
        };
        require_projection_owner(&request.request_id, projection)?;
        if payload.is_empty() || payload.len() > MAX_BODY || payload.contains('\0') {
            return Err(Error::Limit(
                "Actor queued text must contain 1..65536 safe bytes",
            ));
        }
        let mut conn = self.connection()?;
        let generation = conn.process.as_ref().map(|p| p.store_generation);
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(&tx, owner, &request.session_id, request.writer_epoch)?;
        let direct_send = match replay {
            Some(QueueReplay::DirectSend(send, turn)) => Some((send, turn)),
            _ => None,
        };
        if let Some((send, next_turn)) = direct_send {
            let host = &send.operation;
            host.authorize_in(&tx, crate::AgentPermission::View)?;
            if host.queue_replay_in(&tx)?.is_some() {
                // Return the original fact without opening the vault.
                let existing = scan_current(&tx, &request.session_id, &request.request_id)?
                    .ok_or(Error::Storage("host send lost original queue fact"))?;
                db(tx.commit())?;
                return Ok((existing, false));
            }
            send.writers.require_live_in(&tx, request.writer_epoch)?;
            if let Some(next_turn) = next_turn {
                send.require_bound_owner(
                    self,
                    &tx,
                    owner,
                    &request.session_id,
                    &request.branch_id,
                    generation.ok_or(Error::Denied("bound send requires a live Store owner"))?,
                )?;
                if safe_to_claim(&tx, &request.session_id, &request.branch_id)? != next_turn {
                    return Err(Error::Conflict(
                        "foreground Agent has a different next Turn",
                    ));
                }
            } else {
                send.require_submission(&tx, generation)?;
            }
        }
        let branch = branch_in(&tx, &request.session_id, &request.branch_id)?;
        if branch.id != request.branch_id {
            return Err(Error::Denied(
                "queued Input requires its exact Agent branch",
            ));
        }
        let require_fresh = || {
            request.require_open_for_payload(&tx)?;
            if let Some(expected) = expected_rev {
                if crate::agent_owner::revision(&tx, request.recipient())? != expected {
                    return Err(Error::Conflict("stale Agent revision"));
                }
            }
            Ok(())
        };
        if projection.is_none() {
            require_fresh()?;
        }
        // Only a bound foreground submit must also compare the prospective
        // item with the original FIFO and claim-fairness history.
        let foreground_turn = direct_send.and_then(|(_, turn)| turn);
        let mut foreground_order = MailboxOrder::default();
        let mut audit = EnqueueAudit::read_in(
            &tx,
            &request,
            foreground_turn.map(|_| &mut foreground_order),
        )?;
        if let Some(projection) = projection {
            if let Some(existing) = audit.existing.take() {
                if existing.request.branch_id != request.branch_id
                    || existing.request.sender != request.sender
                    || existing.payload_sha256 != hash_payload(payload.as_bytes())
                    || (matches!(projection, QueueProjection::EventInput)
                        && (existing.request.priority != request.priority
                            || existing.request.target != request.target))
                {
                    return Err(Error::Denied(match projection {
                        QueueProjection::EventInput => {
                            "EventInput queue identity reused with changed semantics"
                        }
                        QueueProjection::Continuation => {
                            "delegation continuation identity reused with changed semantics"
                        }
                    }));
                }
                db(tx.commit())?;
                return Ok((existing, false));
            }
            require_fresh()?;
            if matches!(projection, QueueProjection::EventInput) {
                crate::event_input::require_queue_projection(&tx, &request, |original| {
                    payload == original
                })?;
            }
        }
        if audit.existing.is_some() {
            return Err(Error::Conflict("Actor request ID already used"));
        }
        let last_sequence = audit.admit_fresh(&tx, &request)?;
        if mint_sequence {
            request.message_id = last_sequence
                .checked_add(1)
                .ok_or(Error::Limit("Actor model queued sender sequence exhausted"))?;
        } else if request.message_id <= last_sequence {
            return Err(Error::Denied(
                "Actor queued source sequence is stale or duplicated",
            ));
        }
        let blob_ref = random_secret_ref(&request.session_id, &request.request_id)?;
        let fact = ActorQueueFact {
            request,
            state: QueueState::Pending,
            revision: 1,
            payload_sha256: hash_payload(payload.as_bytes()),
            payload_ref: blob_ref,
            claim: None,
            note: None,
        };
        let fact = if let Some((send, Some(turn))) = direct_send {
            foreground_order
                .next_pending(turn, Some(fact))?
                .filter(|head| head.request.request_id == send.request_id())
                .ok_or(Error::Conflict(
                    "another Input is next for this foreground Agent",
                ))?
        } else {
            fact
        };
        if matches!(projection, Some(QueueProjection::Continuation)) {
            Self::reserve_delegation_continuation_in(
                &tx,
                owner,
                fact.request.recipient(),
                &fact.request.request_id,
            )?;
        }
        let vault = self.local_secret_store_in(&tx)?;
        vault.put_then_publish(&fact.payload_ref, payload.as_bytes(), || {
            audit_fact(&tx, owner, &fact)?;
            if let Some((send, _)) = direct_send {
                send.operation.record_in(&tx)?;
            }
            crate::agent_owner::changed(&tx, fact.request.recipient())?;
            self.commit_and_wake(tx)
        })?;
        Ok((fact, true))
    }

    /// Pending edit is a NEW encrypted write-once blob and an immutable
    /// revision with SQLite writer CAS. It cannot retarget a recipient,
    /// change the message identity/Turn or rewrite a claimed Input. Stale
    /// revision and duplicate edit attempts are rejected without changing
    /// the existing accepted fact or payload.
    pub fn actor_queue_update(
        &self,
        owner: &PrincipalId,
        session: &str,
        request_id: &str,
        expected_epoch: u64,
        expected_revision: u64,
        payload: &str,
        priority: i8,
    ) -> Result<ActorQueueFact> {
        if payload.is_empty()
            || payload.len() > MAX_BODY
            || payload.contains('\0')
            || !(-20..=19).contains(&priority)
        {
            return Err(Error::Limit(
                "Actor queued edit must be bounded, safe text and priority",
            ));
        }
        let mut conn = self.connection()?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(&tx, owner, session, expected_epoch)?;
        let all = events(&tx, session)?;
        let old =
            current_fact(&all, request_id).ok_or(Error::Denied("queue item does not exist"))?;
        if old.state != QueueState::Pending || old.revision != expected_revision {
            return Err(Error::Conflict(
                "queue edit requires exact pending revision",
            ));
        }
        if old.request.request_id.starts_with("edi_") {
            return Err(Error::Denied("accepted EventInput cannot be edited"));
        }
        self.replace_pending_in(tx, owner, &all, old, payload, priority)
    }

    fn replace_pending_in(
        &self,
        tx: rusqlite::Transaction<'_>,
        owner: &PrincipalId,
        all: &[ActorQueueFact],
        old: &ActorQueueFact,
        payload: &str,
        priority: i8,
    ) -> Result<ActorQueueFact> {
        old.request.require_open_for_payload(&tx)?;
        reserve_audit(all.len(), 1, future_facts(all))?;
        let vault = self.existing_local_secret_store()?;
        let mut next = old.clone();
        next.payload_ref = random_secret_ref(&old.request.session_id, &old.request.request_id)?;
        next.revision = old
            .revision
            .checked_add(1)
            .ok_or(Error::Limit("queue revision exhausted"))?;
        next.payload_sha256 = hash_payload(payload.as_bytes());
        next.request.priority = priority;
        vault.put_then_publish(&next.payload_ref, payload.as_bytes(), || {
            audit_fact(&tx, owner, &next)?;
            self.commit_and_wake(tx)
        })?;
        vault.delete(&old.payload_ref)?;
        Ok(next)
    }

    /// An owner-only metadata snapshot never returns plaintext. Even the
    /// encrypted custody reference is not an authorization to read it.
    pub fn actor_queue_list(
        &self,
        owner: &PrincipalId,
        session: &str,
    ) -> Result<Vec<ActorQueueFact>> {
        let conn = self.connection()?;
        Ok(owner_queue_matching_in(&conn, owner, session, |_| true)?.collect())
    }
    pub fn actor_queue_fact(
        &self,
        owner: &PrincipalId,
        session: &str,
        id: &str,
    ) -> Result<ActorQueueFact> {
        let conn = self.connection()?;
        require_metadata_owner_in(&conn, owner, session)?;
        fact_by_id_in(&conn, session, id)?.ok_or(Error::Denied("Actor queue request not found"))
    }

    /// Bind one durable queue fact to an ephemeral live causal execution owner.
    /// Only the owner ref is persisted. The non-serializable live lease stays in
    /// the current host process; a restart therefore cannot silently relabel
    /// this queue item as independent work.
    pub fn actor_queue_bind_execution_scope(
        &self,
        owner: &PrincipalId,
        session: &str,
        request_id: &str,
        writer_epoch: u64,
        owner_ref: &str,
    ) -> Result<()> {
        if !token(request_id, 128)
            || !owner_ref.starts_with('/')
            || owner_ref.len() > 2048
            || !owner_ref.is_ascii()
            || owner_ref.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid queued execution ownership binding"));
        }
        let mut conn = self.connection()?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(&tx, owner, session, writer_epoch)?;
        let fact = scan_current(&tx, session, request_id)?.ok_or(Error::Denied(
            "queued execution owner requires an existing queue fact",
        ))?;
        if fact.state != QueueState::Pending {
            return Err(Error::Conflict(
                "queued execution owner can bind only a pending queue fact",
            ));
        }
        let existing: Option<String> = db(tx
            .query_row(
                "SELECT json_extract(data_json,'$.owner_ref')
                 FROM audit
                 WHERE session_id=?1 AND action=?2
                   AND json_extract(data_json,'$.request_id')=?3
                 ORDER BY seq DESC LIMIT 1",
                params![session, EXECUTION_SCOPE_ACTION, request_id],
                |row| row.get(0),
            )
            .optional())?;
        match existing.as_deref() {
            Some(existing) if existing == owner_ref => {
                db(tx.commit())?;
                return Ok(());
            }
            Some(_) => {
                return Err(Error::Denied(
                    "queued execution ownership cannot be rebound",
                ))
            }
            None => {}
        }
        audit(
            &tx,
            session,
            owner,
            EXECUTION_SCOPE_ACTION,
            serde_json::json!({
                "request_id": request_id,
                "owner_ref": owner_ref,
            }),
        )?;
        db(tx.commit())?;
        Ok(())
    }

    pub fn actor_queue_execution_scope(
        &self,
        owner: &PrincipalId,
        session: &str,
        request_id: &str,
    ) -> Result<Option<String>> {
        if !token(request_id, 128) {
            return Err(Error::Denied(
                "invalid queued execution ownership request id",
            ));
        }
        let conn = self.connection()?;
        if !principal_is_session_owner(&conn, session, owner)? {
            return Err(Error::Denied(
                "queued execution ownership belongs to Session owner",
            ));
        }
        db(conn
            .query_row(
                "SELECT json_extract(data_json,'$.owner_ref')
                 FROM audit
                 WHERE session_id=?1 AND action=?2
                   AND json_extract(data_json,'$.request_id')=?3
                 ORDER BY seq DESC LIMIT 1",
                params![session, EXECUTION_SCOPE_ACTION, request_id],
                |row| row.get(0),
            )
            .optional())
    }

    /// Select under BEGIN IMMEDIATE, original-mailbox priority and stable
    /// mailbox ordering, with a four-urgent fairness cap. Only an unclaimed
    /// Pending item is recoverable across restarts; a Claimed item is never
    /// replayable even if its corresponding Input receipt was lost.
    pub fn actor_queue_claim_next(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
        site: &str,
        recipient_actor: &str,
        writer_epoch: u64,
    ) -> Result<Option<ClaimedQueueInput>> {
        self.actor_queue_claim_unreserved(
            owner,
            session,
            branch,
            site,
            recipient_actor,
            writer_epoch,
            None,
            None,
        )
    }

    pub fn actor_queue_claim_next_with_source(
        &self,
        source: &crate::SandboxExecution,
        site: &str,
        recipient_actor: &str,
    ) -> Result<Option<ClaimedQueueInput>> {
        self.actor_queue_claim_unreserved(
            source.actor(),
            source.agent().session_id(),
            source.agent().branch_id(),
            site,
            recipient_actor,
            source.writer_epoch(),
            Some(source),
            None,
        )
    }

    /// Claim for the original Agent and its owner-verified journal scope.
    /// Portable harness metadata alone cannot stand in for a ready receiver.
    pub fn actor_queue_claim_next_for_agent(
        &self,
        agent: &aw_agent_core::Agent,
        scope: &aw_agent_core::InvocationScope,
        site: &str,
        recipient_actor: &str,
        writer_epoch: u64,
        source: Option<&crate::SandboxExecution>,
    ) -> Result<Option<ClaimedQueueInput>> {
        self.actor_queue_claim_unreserved(
            agent.actor(),
            &scope.session_id,
            &scope.branch_id,
            site,
            recipient_actor,
            writer_epoch,
            source,
            Some(agent),
        )
    }

    /// Reserve the execution root with the original Queue claim. A scoped
    /// selection can claim only its untouched Input at the mailbox head.
    #[allow(clippy::too_many_arguments)]
    pub fn actor_queue_claim_selected_for_driver(
        &self,
        agent: &aw_agent_core::Agent,
        scope: &aw_agent_core::InvocationScope,
        site: &str,
        recipient_actor: &str,
        writer_epoch: u64,
        source: Option<&crate::SandboxExecution>,
        identity: &InvocationIdentity,
        input: QueueDriverInput<'_>,
    ) -> Result<QueueAdmission<(ClaimedQueueInput, crate::QueueExecutionPermit)>> {
        self.actor_queue_claim_next_in(
            agent.actor(),
            &scope.session_id,
            &scope.branch_id,
            site,
            recipient_actor,
            writer_epoch,
            source,
            Some(agent),
            input,
            |tx, process, turn, selected| {
                web::require_selection_in(tx, selected, Some(identity), process, input)?;
                if let QueueDriverInput::Followup(send) = input {
                    send.require_driver_in(tx, agent, identity, source)?;
                }
                crate::queue_execution::reserve_in(
                    self,
                    tx,
                    process,
                    scope,
                    turn,
                    (&selected.request.request_id, &selected.payload_sha256),
                    identity,
                )
            },
        )?
        .try_map(|(claim, reservation)| Ok((claim, reservation.permit(self))))
    }

    #[allow(clippy::too_many_arguments)]
    fn actor_queue_claim_unreserved(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
        site: &str,
        recipient_actor: &str,
        writer_epoch: u64,
        source: Option<&crate::SandboxExecution>,
        receiver: Option<&aw_agent_core::Agent>,
    ) -> Result<Option<ClaimedQueueInput>> {
        match self.actor_queue_claim_next_in(
            owner,
            session,
            branch,
            site,
            recipient_actor,
            writer_epoch,
            source,
            receiver,
            QueueDriverInput::Next,
            |tx, process, turn, selected| {
                web::require_selection_in(tx, selected, None, process, QueueDriverInput::Next)?;
                if let Some(block) = self.chat_budget_block(
                    tx,
                    crate::chat_budget::ChatStep {
                        session,
                        branch,
                        turn,
                        actor: owner,
                        retry: None,
                    },
                    crate::now(),
                )? {
                    return Err(block.reason);
                }
                Ok(ControlFlow::Continue(()))
            },
        )? {
            QueueAdmission::Claimed((claim, ())) => Ok(Some(claim)),
            QueueAdmission::Idle => Ok(None),
            QueueAdmission::StoreBusy(error) => Err(error),
            QueueAdmission::Deferred(_) => Err(Error::Storage("unreserved queue claim deferred")),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn actor_queue_claim_next_in<R>(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
        site: &str,
        recipient_actor: &str,
        writer_epoch: u64,
        source: Option<&crate::SandboxExecution>,
        receiver: Option<&aw_agent_core::Agent>,
        input: QueueDriverInput<'_>,
        reserve: impl FnOnce(
            &rusqlite::Transaction<'_>,
            &crate::coordination::ProcessIdentity,
            u64,
            &ActorQueueFact,
        ) -> Result<ControlFlow<crate::QueueRootWait, R>>,
    ) -> Result<QueueAdmission<(ClaimedQueueInput, R)>> {
        if let Some(agent) = receiver {
            let prepared = agent.harness_execution_pin();
            if prepared.is_some()
                && !agent.execution_binding().is_some_and(|binding| {
                    binding.session_id() == session && binding.branch_id() == branch
                })
            {
                return Err(Error::Denied(
                    "native harness belongs to a different queue receiver",
                ));
            }
            if source.is_some_and(|s| {
                agent.execution_binding() != Some(s.agent())
                    || !s.matches_tools(&agent.tool_binding_authority())
            }) {
                return Err(Error::Denied(
                    "native source queue requires its original Agent and registry",
                ));
            }
        }
        if source.is_some_and(|s| site != s.execution_site()) {
            return Err(Error::Denied(
                "native source queue site differs from the approved route",
            ));
        }
        if !token(site, 128) || !token(recipient_actor, 128) {
            return Err(Error::Denied("invalid bound queue recipient"));
        }
        let prepared = receiver.and_then(aw_agent_core::Agent::harness_execution_pin);
        let incarnation = receiver.and_then(aw_agent_core::Agent::journal_owner_incarnation);
        let access = (|| {
            let guard = crate::sandbox_owner::execution::read(source, self)?;
            Ok((guard, self.connection()?))
        })();
        let (guard, mut conn) = match access {
            Ok(access) => access,
            Err(error) => return QueueAdmission::preclaim_error(error),
        };
        let process = conn
            .process
            .as_ref()
            .ok_or(Error::Denied("durable queue requires a real owner process"))?;
        if prepared.is_some() || incarnation.is_some() {
            crate::coordination::require_journal_owner(Some(process), incarnation)?;
        }
        let tx = match db(conn
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate))
        {
            Ok(tx) => tx,
            Err(error) => return QueueAdmission::preclaim_error(error),
        };
        writer(&tx, owner, session, writer_epoch)?;
        match input {
            QueueDriverInput::Direct(send) => {
                send.writers.require_live_in(&tx, writer_epoch)?;
                send.require_bound_owner(
                    self,
                    &tx,
                    owner,
                    session,
                    branch,
                    process.store_generation,
                )?;
                send.require_queue_custody(&tx)?;
            }
            QueueDriverInput::ChildSend(send) => {
                send.require_receiver(self, &tx, owner, session, branch, process.store_generation)?;
            }
            QueueDriverInput::Followup(send) => {
                send.require_receiver(self, &tx, owner, session, branch, process.store_generation)?;
            }
            _ => {}
        }
        // Model-origin future Agent pause is checked inside the ORIGINAL
        // queue Claim transaction, before custody/ref decryption or claim
        // append. A rejected attempt must leave Pending intact, including
        // after process restart or an uncertain original paid Turn.
        crate::sandbox_owner::execution::require_future_in(
            &tx,
            owner,
            crate::agent_owner::AgentKey::new(session, branch),
            guard.as_ref(),
        )?;
        crate::model_agent_pause::require_future_admission(&tx, session, branch)?;
        let turn = safe_to_claim(&tx, session, branch)?;
        if receiver.is_some_and(|agent| agent.next_turn_id() != turn) {
            return Err(Error::Conflict(
                "queue receiver branch/Turn/mailbox is not ready",
            ));
        }
        let (order, queue_sequence) = MailboxOrder::for_receiver(
            &tx,
            crate::agent_owner::AgentKey::new(session, branch),
            site,
            Some(recipient_actor),
        )?;
        let Some(selected) = order.next_pending(turn, None)? else {
            return Ok(QueueAdmission::Idle);
        };
        let original = match input {
            QueueDriverInput::Next => None,
            QueueDriverInput::Created(id) => Some((id, "host:create")),
            QueueDriverInput::Direct(send) => Some((send.request_id(), recipient_actor)),
            QueueDriverInput::Followup(send) => {
                if selected.request.request_id != send.queue().request_id {
                    return Ok(QueueAdmission::Idle);
                }
                send.require_original(&selected)?;
                None
            }
            QueueDriverInput::ChildSend(send) => {
                if selected.request.request_id != send.request_id() {
                    return Ok(QueueAdmission::Idle);
                }
                // A cold receiver has a new ActorKey. The original audit fact binds
                // the old sender, pristine revision, and exact encrypted payload.
                send.require_original(&selected)?;
                None
            }
        };
        if let Some((id, sender)) = original {
            if id != selected.request.request_id {
                return Ok(QueueAdmission::Idle);
            }
            if selected.request.sender != sender {
                return Err(Error::Denied(
                    "queued Input has a different original sender",
                ));
            }
            if selected.revision != 1 {
                return Err(Error::Conflict("the original pending Input was edited"));
            }
        }
        // A fresh Runtime incarnation may rebind a pending Input only when
        // the SAME current writer epoch still holds. Failover/revocation
        // requires an explicit new owner request, not an implicit transfer.
        if selected.request.writer_epoch != writer_epoch {
            return Err(Error::Conflict(
                "queued Input belonged to a different writer epoch; inspect before reauthorization",
            ));
        }
        // Older Pending custody may have been edited or projected without the original payload.
        if selected.request.request_id.starts_with("edi_") {
            crate::event_input::require_queue_projection(&tx, &selected.request, |original| {
                selected.payload_sha256 == hash_payload(original.as_bytes())
            })?;
        }
        // A claim is non-replayable. Fence the receiver before opening the payload.
        crate::harness_binding::current_constraint_in(&tx, owner, session, branch)?
            .require_prepared(prepared)?;
        let reservation = match reserve(&tx, process, turn, &selected) {
            Ok(ControlFlow::Continue(reservation)) => reservation,
            Ok(ControlFlow::Break(wait)) => return Ok(QueueAdmission::Deferred(wait)),
            Err(error) => return QueueAdmission::preclaim_error(error),
        };
        if selected.request.request_id.starts_with("jc_") {
            Self::claim_delegation_continuation_in(
                &tx,
                owner,
                selected.request.recipient(),
                &selected.request.request_id,
                turn,
            )?;
        }
        let bytes = self
            .existing_local_secret_store()?
            .get(&selected.payload_ref)?;
        if hash_payload(bytes.as_slice()) != selected.payload_sha256 {
            return Err(Error::Denied("queued private payload digest mismatch"));
        }
        if matches!(input, QueueDriverInput::Direct(send) if send.text.as_bytes() != bytes.as_slice())
        {
            return Err(Error::Conflict(
                "queued payload differs from the original direct send",
            ));
        }
        let payload = Zeroizing::new(
            String::from_utf8(bytes.to_vec())
                .map_err(|_| Error::Denied("queued private payload is not UTF-8"))?,
        );
        let next_id = queue_sequence
            .max(nonqueue_sender_sequence_in(&tx, session, recipient_actor)?)
            .checked_add(1)
            .ok_or(Error::Limit("Actor sender sequence exhausted"))?;
        let claim = QueueClaim {
            recipient_actor: recipient_actor.to_owned(),
            message_id: next_id,
            turn_id: turn,
            writer_epoch,
            owner_process_id: Some(process.process_id.clone()),
            owner_store_generation: Some(process.store_generation),
        };
        let fact = ActorQueueFact {
            state: QueueState::Claimed,
            revision: selected.revision + 1,
            claim: Some(claim),
            ..selected
        };
        let source = crate::input_history::queued_in(&tx, &fact)?;
        audit_fact(&tx, owner, &fact)?;
        self.commit_and_wake(tx)?;
        Ok(QueueAdmission::Claimed((
            ClaimedQueueInput {
                fact,
                payload,
                source,
            },
            reservation,
        )))
    }

    /// Confirm only a real 9A Accepted original Actor Input at the same
    /// recipient, exact Turn, SHA, source sequence and writer epoch. This is
    /// a queue-delivery ACK, NEVER proof of provider/tool/effect settlement.
    pub fn actor_queue_ack(
        &self,
        owner: &PrincipalId,
        expected: &ActorQueueFact,
    ) -> Result<ActorQueueFact> {
        let mut conn = self.connection()?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let session = &expected.request.session_id;
        require_metadata_owner_in(&tx, owner, session)?;
        let input_id = queued_input_request_id(session, &expected.request.request_id);
        let accepted = actor_admission::current_in(&tx, session, &input_id)?
            .ok_or(Error::Denied("queue has no original accepted Actor Input"))?;
        let fact = self.ack_in(&tx, owner, expected, &accepted)?;
        self.commit_and_wake(tx)?;
        Ok(fact)
    }

    /// Commit mailbox acceptance and the corresponding delivery ACK together.
    /// The original claim stays irreversible if the transaction fails.
    pub fn actor_queue_accept_input(
        &self,
        owner: &PrincipalId,
        source: Option<&crate::SandboxExecution>,
        expected: &ActorQueueFact,
        input: &crate::ActorInputAdmission,
    ) -> Result<(crate::ActorInputFact, ActorQueueFact)> {
        use actor_admission::InputAdmissionState::{Accepted, Prepared};
        if source.is_some_and(|s| {
            s.actor() != owner || s.execution_site() != expected.request.recipient_site
        }) {
            return Err(Error::Denied(
                "queue source differs from the original receiver",
            ));
        }
        self.transition_with_receipt(
            owner,
            input,
            (Prepared, Accepted),
            source,
            None,
            |tx, accepted| self.ack_in(tx, owner, expected, accepted),
        )
    }

    fn ack_in(
        &self,
        tx: &rusqlite::Connection,
        owner: &PrincipalId,
        expected: &ActorQueueFact,
        accepted: &crate::ActorInputFact,
    ) -> Result<ActorQueueFact> {
        if expected.state != QueueState::Claimed {
            return Err(Error::Denied("queue ACK needs exact claim"));
        }
        let request = &expected.request;
        let input = &accepted.admission;
        writer(tx, owner, &request.session_id, input.writer_epoch)?;
        if scan_current(tx, &request.session_id, &request.request_id)?.as_ref() != Some(expected) {
            return Err(Error::Conflict("queue ACK claim CAS changed"));
        }
        if accepted.state != actor_admission::InputAdmissionState::Accepted
            || input.request_id != queued_input_request_id(&request.session_id, &request.request_id)
        {
            return Err(Error::Denied(
                "queue ACK does not match actual accepted Actor Input",
            ));
        }
        let process = self.coordinated_process()?;
        require_input_claim(
            expected,
            input,
            &process.process_id,
            process.store_generation,
        )?;
        let fact = ActorQueueFact {
            state: QueueState::Accepted,
            revision: expected
                .revision
                .checked_add(1)
                .ok_or(Error::Limit("queue revision exhausted"))?,
            ..expected.clone()
        };
        audit_fact(tx, owner, &fact)?;
        Ok(fact)
    }

    /// Commit the fact first. Unlink failure does not roll it back; the
    /// original custody sweep can retry cleanup after the vault is restored.
    fn commit_queue_retirement(
        &self,
        tx: rusqlite::Transaction<'_>,
        owner: &PrincipalId,
        fact: &ActorQueueFact,
    ) -> Result<()> {
        let id = &fact.request.request_id;
        if fact.state == QueueState::Deleted && is_projection_id(id, "jc_") {
            Self::release_discarded_continuation_in(&tx, owner, &fact.request.session_id, id)?;
        }
        self.commit_and_wake(tx)?;
        self.existing_local_secret_store()?
            .delete(&fact.payload_ref)
    }

    /// After the ORIGINAL 9A admission has a terminal factual Turn receipt,
    /// retire the opaque queue ACK and release private encrypted payload
    /// custody. `Settled` here says only that the existing Turn journal was
    /// checked, not that every external effect was successful or reversed.
    pub fn actor_queue_finalize(
        &self,
        owner: &PrincipalId,
        input: &crate::ActorInputAdmission,
    ) -> Result<Option<ActorQueueFact>> {
        let mut conn = self.connection()?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(&tx, owner, &input.session_id, input.writer_epoch)?;
        if !input.request_id.starts_with("qi_") {
            return Ok(None);
        }
        let settled = actor_admission::current_in(&tx, &input.session_id, &input.request_id)?
            .ok_or(Error::Denied("queue lacks original settled Input fact"))?;
        if settled.admission != *input {
            return Err(Error::Denied("queue does not match original Input"));
        }
        let fact = self.finalize_in(&tx, owner, &settled)?;
        self.commit_queue_retirement(tx, owner, &fact)?;
        Ok(Some(fact))
    }

    /// Settle the original Input and Queue custody atomically. The ciphertext
    /// unlink follows commit; its failure is never a reason to repeat the Turn.
    pub fn actor_queue_settle_input(
        &self,
        owner: &PrincipalId,
        source: Option<&crate::SandboxExecution>,
        input: &crate::ActorInputAdmission,
    ) -> Result<ActorQueueFact> {
        use actor_admission::InputAdmissionState::{Dispatching, Settled};
        if source.is_some_and(|s| s.actor() != owner) {
            return Err(Error::Denied(
                "queue source differs from the original owner",
            ));
        }
        let (_, fact) = self.transition_with_receipt(
            owner,
            input,
            (Dispatching, Settled),
            source,
            None,
            |tx, settled| {
                writer(tx, owner, &input.session_id, input.writer_epoch)?;
                self.finalize_in(tx, owner, settled)
            },
        )?;
        self.existing_local_secret_store()?
            .delete(&fact.payload_ref)?;
        Ok(fact)
    }

    fn finalize_in(
        &self,
        tx: &rusqlite::Connection,
        owner: &PrincipalId,
        settled: &crate::ActorInputFact,
    ) -> Result<ActorQueueFact> {
        let input = &settled.admission;
        let old = queue_by_id_in(tx, &input.session_id)?
            .into_values()
            .find(|f| {
                queued_input_request_id(&input.session_id, &f.request.request_id)
                    == input.request_id
            })
            .ok_or(Error::Denied(
                "original queued Input lost its queue custody",
            ))?;
        if old.state != QueueState::Accepted {
            return Err(Error::Conflict(
                "queue finalization requires accepted custody",
            ));
        }
        if settled.state != actor_admission::InputAdmissionState::Settled {
            return Err(Error::Denied(
                "queue cannot finalize before factual settled Input",
            ));
        }
        let process = self.coordinated_process()?;
        require_input_claim(&old, input, &process.process_id, process.store_generation)?;
        revise_in(tx, owner, old, QueueState::Settled, None)
    }

    /// Pending deletion is a no-effect disposition: it is impossible after
    /// claim, and never erases separate accepted Input / paid receipts.
    pub fn actor_queue_delete(
        &self,
        owner: &PrincipalId,
        session: &str,
        id: &str,
        writer_epoch: u64,
    ) -> Result<ActorQueueFact> {
        let mut conn = self.connection()?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(&tx, owner, session, writer_epoch)?;
        let old = scan_current(&tx, session, id)?
            .ok_or(Error::Denied("queued request does not exist"))?;
        if old.state != QueueState::Pending {
            return Err(Error::Conflict("only pending queue can be deleted"));
        }
        let fact = revise_in(&tx, owner, old, QueueState::Deleted, None)?;
        self.commit_queue_retirement(tx, owner, &fact)?;
        Ok(fact)
    }
    pub fn actor_queue_inspect(
        &self,
        owner: &PrincipalId,
        session: &str,
        id: &str,
        writer_epoch: u64,
        note: &str,
    ) -> Result<ActorQueueFact> {
        if note.trim().is_empty() || note.len() > 4096 || note.chars().any(char::is_control) {
            return Err(Error::Denied(
                "queue inspection note must be bounded and printable",
            ));
        }
        let mut conn = self.connection()?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(&tx, owner, session, writer_epoch)?;
        let old = scan_current(&tx, session, id)?.ok_or(Error::Denied("queue claim not found"))?;
        if !matches!(old.state, QueueState::Claimed | QueueState::Accepted) {
            return Err(Error::Conflict(
                "only uncertain queue delivery needs inspection",
            ));
        }
        if old.state == QueueState::Accepted {
            let input_id = queued_input_request_id(session, &old.request.request_id);
            let independent = actor_admission::events(&tx, session)?
                .into_iter()
                .rev()
                .find(|item| item.admission.request_id == input_id)
                .ok_or(Error::Denied("accepted queue lost original Input fact"))?;
            // The original mailbox may have proved withdrawal before dispatch.
            // Never report that as a settled Turn or retire a different claim.
            if !old.matches_input(&independent.admission)
                || !matches!(
                    independent.state,
                    actor_admission::InputAdmissionState::Inspected
                        | actor_admission::InputAdmissionState::Rejected
                )
            {
                return Err(Error::Conflict(
                    "inspect the independently uncertain original Agent Input before retiring its queue receipt",
                ));
            }
        }
        let fact = revise_in(&tx, owner, old, QueueState::Inspected, Some(note))?;
        self.commit_queue_retirement(tx, owner, &fact)?;
        Ok(fact)
    }
}
