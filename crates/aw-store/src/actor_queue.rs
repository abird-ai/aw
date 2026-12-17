//! AW-P6-9B2: encrypted, immutable-fact, writer-fenced pending Actor Input.
//!
//! This is a *derived service* over the existing Actor Message and SQLite v33
//! audit, not a second mailbox, transcript, effect journal or authority source.
//! A queued item may be admitted to the original Agent only once by the
//! current owner. A crash after its claim is an inspection obligation, never
//! authorization to repeat a possibly paid or effectful Turn.
use crate::{
    actor_admission, actor_control, audit, branch_in, current_facts, db,
    principal_is_session_owner, session_in, workspace_writer, SecretStore, SessionStore,
};
use aw_agent_core::{
    Error, InvocationIdentity, JournalEntry, PrincipalId, Result, Role, ToolCall, ToolEffect,
    ToolRecord, ToolSourceEvidence, ToolStatus,
};
use getrandom::fill;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, ops::ControlFlow};
use zeroize::Zeroizing;

pub(super) const ACTION: &str = "actor.queue";
const EXECUTION_SCOPE_ACTION: &str = "actor.queue.execution_scope";
pub(super) const MAX_EVENTS: usize = 8192;
pub(super) const MAX_PENDING_PER_RECIPIENT: usize = 32;
const MAX_BODY: usize = 64 * 1024;

/// AW-P6-9D2B1: one immutable disposition per original journaled Turn.
/// This is a derived audit action in existing SQLite v33, not a new queue.
const MODEL_DISPOSITION_ACTION: &str = "actor.model.queue_disposition";
const MAX_MODEL_DISPOSITIONS: usize = 4096;
const MAX_MODEL_EDIT: usize = 4096;

/// AW-P6-10C: canonical, stable original Queue Update/Delete identity.
/// The same Session/branch/Turn hash is used by BOTH the owning Agent and
/// existing SQLite writer; `md_` spelling alone cannot authorize aliases.
/// This preserves the 9D2B1 original hash domain and stored IDs unchanged.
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
pub enum ModelQueueDispositionKind {
    Update,
    Delete,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelQueueDispositionRequest {
    pub intent_id: String,
    pub originating_input_request_id: String,
    pub originating_turn_id: u64,
    pub session_id: String,
    pub branch_id: String,
    pub recipient_site: String,
    pub sender: String,
    pub writer_epoch: u64,
    pub target_request_id: String,
    pub expected_revision: u64,
    pub kind: ModelQueueDispositionKind,
}
impl ModelQueueDispositionRequest {
    fn validate(&self) -> Result<()> {
        if !token(&self.intent_id, 128)
            || !token(&self.originating_input_request_id, 128)
            || !token(&self.session_id, 128)
            || !token(&self.branch_id, 128)
            || !token(&self.recipient_site, 128)
            || !token(&self.sender, 128)
            || !token(&self.target_request_id, 128)
            || !self.target_request_id.starts_with("mq_")
            || self.originating_turn_id == 0
            || self.expected_revision == 0
            || self.writer_epoch == 0
            || self.intent_id
                != model_queue_disposition_id(
                    &self.session_id,
                    &self.branch_id,
                    self.originating_turn_id,
                )
        {
            return Err(Error::Denied(
                "invalid current model queue disposition authority",
            ));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelQueueDispositionFact {
    request: ModelQueueDispositionRequest,
    resulting_revision: u64,
    resulting_state: QueueState,
}
fn model_disposition_events(
    conn: &rusqlite::Connection,
    session: &str,
) -> Result<Vec<ModelQueueDispositionFact>> {
    let mut query = db(conn.prepare(
        "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2 ORDER BY seq LIMIT 4097",
    ))?;
    let rows = db(
        query.query_map(params![session, MODEL_DISPOSITION_ACTION], |row| {
            row.get::<_, String>(0)
        }),
    )?;
    let encoded = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
    if encoded.len() > MAX_MODEL_DISPOSITIONS {
        return Err(Error::Limit(
            "model queue disposition ledger requires owner inspection",
        ));
    }
    encoded.iter().map(|value| crate::decode(value)).collect()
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
    fn recipient(&self) -> crate::agent_owner::AgentKey<'_> {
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

/// Native queue admission. Root and Store contention retain an unclaimed Input.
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
    pub fact: ActorQueueFact,
    pub payload: Zeroizing<String>,
}
/// Same domain-separated deterministic D2A model enqueue identity used by
/// the original owning Service and by D2B provenance checks. A model-created
/// `mq_` prefix WITHOUT this origin Turn proof is never enough to grant an
/// effectful update/delete over the original user's queue.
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

/// Factual queue identity shared by finite Job wakes and the v54 bridge.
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
    format!("jc_{:x}", hash.finalize())
}

pub(crate) fn hash_payload(payload: &[u8]) -> String {
    format!("{:x}", Sha256::digest(payload))
}
pub(crate) fn events(c: &rusqlite::Connection, session: &str) -> Result<Vec<ActorQueueFact>> {
    let mut query = db(c.prepare(
        "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2 ORDER BY seq LIMIT 8193",
    ))?;
    let items = db(query.query_map(params![session, ACTION], |row| row.get::<_, String>(0)))?;
    let encoded = db(items.collect::<rusqlite::Result<Vec<_>>>())?;
    if encoded.len() > MAX_EVENTS {
        return Err(Error::Limit("Actor queue audit requires review"));
    }
    encoded
        .into_iter()
        .map(|value| crate::decode::<ActorQueueFact>(&value))
        .collect()
}
pub(super) enum QueueEnd {
    Original,
    Current,
}

/// Select the exact immutable Queue fact by audit order, without decrypting
/// its payload or decoding the recipient's unrelated Queue history.
pub(super) fn fact_by_id_in(
    c: &rusqlite::Connection,
    session: &str,
    request_id: &str,
    end: QueueEnd,
) -> Result<Option<ActorQueueFact>> {
    let sql = match end {
        QueueEnd::Original => {
            "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2
             AND json_extract(data_json,'$.request.request_id')=?3 ORDER BY seq LIMIT 1"
        }
        QueueEnd::Current => {
            "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2
             AND json_extract(data_json,'$.request.request_id')=?3 ORDER BY seq DESC LIMIT 1"
        }
    };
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
    let encoded = db(row.get_ref(column))?
        .as_str()
        .map_err(|_| Error::Storage("invalid Queue audit data"))?;
    let fact: ActorQueueFact = crate::decode(encoded)?;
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
        || original.revision != 1
        || original.state != QueueState::Pending
        || original.claim.is_some()
        || !crate::is_sha256_id(&original.payload_ref, "sec_")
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

pub(crate) fn owner_queue_in(
    c: &rusqlite::Connection,
    owner: &PrincipalId,
    session: &str,
) -> Result<Vec<ActorQueueFact>> {
    require_metadata_owner_in(c, owner, session)?;
    Ok(queue_by_id_in(c, session)?.into_values().collect())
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
    Ok(latest(&events(c, session)?))
}

fn latest(items: &[ActorQueueFact]) -> BTreeMap<String, ActorQueueFact> {
    let mut state = BTreeMap::new();
    for item in items {
        state.insert(item.request.request_id.clone(), item.clone());
    }
    state
}
/// Reserve the remaining immutable facts for every already-accepted item.
/// A future claim, native acceptance and factual closure must never fail
/// solely because subsequent new queue requests filled an audit limit.
pub(super) fn future_facts(all: &[ActorQueueFact]) -> usize {
    current_facts(all, |f| f.request.request_id.as_str())
        .map(|fact| match fact.state {
            QueueState::Pending => 3,  // claimed / ACKed / settled
            QueueState::Claimed => 2,  // ACKed / settled (or inspection)
            QueueState::Accepted => 1, // original Turn factual closure
            QueueState::Settled | QueueState::Deleted | QueueState::Inspected => 0,
        })
        .sum()
}
fn reserve_audit(all: &[ActorQueueFact], next_count: usize, next_reserve: usize) -> Result<()> {
    let total = all
        .len()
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
    let mut matches = latest(&events(c, &input.session_id)?)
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
    let fact = retire_in(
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

fn retire_in(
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

fn collision(c: &rusqlite::Connection, session: &str, request_id: &str) -> Result<bool> {
    Ok(crate::actor_notice::events(c, session)?
        .iter()
        .any(|x| x.request.request_id == request_id)
        || actor_admission::events(c, session)?
            .iter()
            .any(|x| x.admission.request_id == request_id)
        || actor_control::events(c, session)?
            .iter()
            .any(|x| x.admission.request_id == request_id))
}
fn max_sequence(
    c: &rusqlite::Connection,
    session: &str,
    sender: &str,
    qs: &[ActorQueueFact],
) -> Result<u64> {
    let mut max = qs
        .iter()
        .filter(|x| x.request.sender == sender)
        .map(|x| x.request.message_id)
        .max()
        .unwrap_or(0);
    for x in qs.iter().filter_map(|x| x.claim.as_ref()) {
        if x.recipient_actor == sender {
            max = max.max(x.message_id);
        }
    }
    for x in actor_admission::events(c, session)? {
        if x.admission.sender == sender {
            max = max.max(x.admission.message_id);
        }
    }
    for x in actor_control::events(c, session)? {
        if x.admission.sender == sender {
            max = max.max(x.admission.message_id);
        }
    }
    for x in crate::actor_notice::events(c, session)? {
        if x.request.sender == sender {
            max = max.max(x.request.message_id);
        }
    }
    Ok(max)
}
fn same_recipient(fact: &ActorQueueFact, branch: &str, site: &str) -> bool {
    fact.request.branch_id == branch && fact.request.recipient_site == site
}
/// Order by priority and original enqueue position. After four urgent claims
/// prefer an eligible normal Input. A prospective enqueue is the final fact.
fn next_pending<'a>(
    facts: impl Iterator<Item = &'a ActorQueueFact>,
    branch: &str,
    site: &str,
    turn: u64,
) -> Result<Option<&'a ActorQueueFact>> {
    let mut latest = BTreeMap::new();
    let mut urgent_claims = 0;
    for (order, fact) in facts.enumerate() {
        // Keep the first position even when an edit changes the priority.
        latest
            .entry(fact.request.request_id.as_str())
            .or_insert((order, fact))
            .1 = fact;
        if fact.state == QueueState::Claimed && same_recipient(fact, branch, site) {
            urgent_claims = if fact.request.priority < 0 {
                urgent_claims + 1
            } else {
                0
            };
        }
    }
    let mut head = None;
    for (order, fact) in latest
        .into_values()
        .filter(|(_, f)| same_recipient(f, branch, site))
    {
        if fact.state.needs_inspection() {
            return Err(Error::Conflict(
                "claimed queue item requires inspection, not replay",
            ));
        }
        if fact.state != QueueState::Pending {
            continue;
        }
        if matches!(fact.request.target, QueueTarget::Exact(t) if t < turn) {
            return Err(Error::Conflict(
                "stale explicit Turn needs pending queue deletion",
            ));
        }
        if fact.request.target.matches_next(turn) {
            let priority = fact.request.priority;
            let rank = (urgent_claims >= 4 && priority < 0, priority, order);
            if head.is_none_or(|(best, _)| rank < best) {
                head = Some((rank, fact));
            }
        }
    }
    Ok(head.map(|(_, fact)| fact))
}

fn idle_turn(c: &rusqlite::Connection, session: &str, branch: &str) -> Result<u64> {
    let current = session_in(c, session)?;
    let current_branch = branch_in(c, session, branch)?;
    if current_branch.active_run.is_some() || current.next_turn == 0 {
        return Err(Error::Conflict("queue receiver has an active Turn"));
    }
    Ok(current.next_turn)
}

/// A single unsettled Input may own the current Run. Hazards and Controls
/// remain unconditional fences, including when publishing a successor.
fn unsettled_input_in(
    c: &rusqlite::Connection,
    session: &str,
    branch: Option<&str>,
) -> Result<Option<crate::ActorInputFact>> {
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
    if current_facts(&actor_control::events(c, session)?, |f| {
        &f.admission.request_id
    })
    .any(|f| branch.is_none_or(|b| f.admission.branch_id == b) && f.state.needs_inspection())
    {
        return Err(Error::Conflict(
            "uncertain Actor Control forbids queue delivery",
        ));
    }
    let inputs = actor_admission::events(c, session)?;
    let mut unresolved = current_facts(&inputs, |f| &f.admission.request_id).filter(|f| {
        branch.is_none_or(|b| f.admission.branch_id == b) && f.state.needs_inspection()
    });
    let input = unresolved.next();
    if unresolved.next().is_some() {
        return Err(Error::Conflict("multiple unsettled Actor Inputs"));
    }
    Ok(input.cloned())
}

/// Closing an Agent neither consumes nor waits on a sibling branch's custody.
pub(crate) fn require_close_boundary_in(
    c: &rusqlite::Connection,
    agent: crate::agent_owner::AgentKey<'_>,
) -> Result<()> {
    if unsettled_input_in(c, agent.session, Some(agent.branch))?.is_some()
        || current_facts(&events(c, agent.session)?, |f| &f.request.request_id)
            .any(|f| f.outstanding_on(agent.session, agent.branch))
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

pub(crate) fn require_queue_boundary_in(
    c: &rusqlite::Connection,
    session: &str,
    overlapping: Option<(
        &str,
        &crate::coordination::ProcessIdentity,
        &crate::harness_binding::LiveInput,
    )>,
) -> Result<()> {
    let input = unsettled_input_in(c, session, None)?;
    let queue = events(c, session)?;
    let mut unresolved = current_facts(&queue, |f| &f.request.request_id)
        .filter(|fact| matches!(fact.state, QueueState::Claimed | QueueState::Accepted));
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
    let all = events(connection, &request.session_id)?;
    if all
        .iter()
        .any(|item| item.request.request_id == request.request_id)
        || collision(connection, &request.session_id, &request.request_id)?
    {
        return Err(Error::Conflict("Actor request ID already used"));
    }
    let current = latest(&all);
    if current
        .values()
        .filter(|fact| {
            same_recipient(fact, &request.branch_id, &request.recipient_site)
                && matches!(fact.state, QueueState::Pending | QueueState::Claimed)
        })
        .count()
        >= MAX_PENDING_PER_RECIPIENT
    {
        return Err(Error::Limit("Actor pending queue capacity reached"));
    }
    reserve_audit(&all, 1, future_facts(&all) + 3)?;
    let last_sequence = max_sequence(connection, &request.session_id, &request.sender, &all)?;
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
    let all = events(connection, session)?;
    max_sequence(connection, session, sender, &all)?
        .checked_add(1)
        .ok_or(Error::Limit("Actor queue sender sequence exhausted"))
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

impl SessionStore {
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
                let existing = events(&tx, &request.session_id)?
                    .into_iter()
                    .rev()
                    .find(|fact| fact.request.request_id == request.request_id)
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
        let all = events(&tx, &request.session_id)?;
        if let Some(projection) = projection {
            if let Some(existing) = all
                .iter()
                .rev()
                .find(|item| item.request.request_id == request.request_id)
            {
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
                let existing = existing.clone();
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
        if (projection.is_none()
            && all
                .iter()
                .any(|item| item.request.request_id == request.request_id))
            || collision(&tx, &request.session_id, &request.request_id)?
        {
            return Err(Error::Conflict("Actor request ID already used"));
        }
        if current_facts(&all, |f| f.request.request_id.as_str())
            .filter(|f| {
                same_recipient(f, &request.branch_id, &request.recipient_site)
                    && matches!(f.state, QueueState::Pending | QueueState::Claimed)
            })
            .count()
            >= MAX_PENDING_PER_RECIPIENT
        {
            return Err(Error::Limit("Actor pending queue capacity reached"));
        }
        reserve_audit(&all, 1, future_facts(&all) + 3)?;
        let last_sequence = max_sequence(&tx, &request.session_id, &request.sender, &all)?;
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
        if let Some((_, Some(turn))) = direct_send {
            let head = next_pending(
                all.iter().chain([&fact]),
                &fact.request.branch_id,
                &fact.request.recipient_site,
                turn,
            )?;
            if head.is_none_or(|head| head.request.request_id != fact.request.request_id) {
                return Err(Error::Conflict(
                    "another Input is next for this foreground Agent",
                ));
            }
        }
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
        let old = latest(&all)
            .remove(request_id)
            .ok_or(Error::Denied("queue item does not exist"))?;
        if old.state != QueueState::Pending || old.revision != expected_revision {
            return Err(Error::Conflict(
                "queue edit requires exact pending revision",
            ));
        }
        if old.request.request_id.starts_with("edi_") {
            return Err(Error::Denied("accepted EventInput cannot be edited"));
        }
        old.request.require_open_for_payload(&tx)?;
        reserve_audit(&all, 1, future_facts(&all))?;
        let vault = self.existing_local_secret_store()?;
        let new_ref = random_secret_ref(session, request_id)?;
        let mut next = old;
        let retired = std::mem::replace(&mut next.payload_ref, new_ref);
        next.revision += 1;
        next.payload_sha256 = hash_payload(payload.as_bytes());
        next.request.priority = priority;
        vault.put_then_publish(&next.payload_ref, payload.as_bytes(), || {
            audit_fact(&tx, owner, &next)?;
            db(tx.commit())
        })?;
        drop(conn);
        vault.delete(&retired)?;
        Ok(next)
    }

    /// AW-P6-10D: a matching `mq_` hash plus a Settled Input is NOT proof
    /// that the original model actually requested and received a successful
    /// `queue_enqueue` Tool receipt. Inspect the ONE existing immutable
    /// TurnJournal in the SAME SQLite writer transaction as disposition.
    /// Never copy provider-private data, model arguments or queue ciphertext
    /// into the disposition/queue audit. No second journal/provenance table.
    fn original_model_enqueue_receipt(
        conn: &rusqlite::Connection,
        owner: &PrincipalId,
        origin: &actor_admission::ActorInputFact,
        initial: &ActorQueueFact,
    ) -> Result<bool> {
        let session = &origin.admission.session_id;
        let branch = &origin.admission.branch_id;
        let mut runs = db(conn.prepare(
            "SELECT id,identity_json FROM runs
             WHERE session_id=?1 AND branch_id=?2 AND turn_id=?3
               AND produced_from_writer_epoch=?4
               AND status='completed' AND attach_status='attached'
             ORDER BY id LIMIT 2",
        ))?;
        let matches = db(runs.query_map(
            params![
                session,
                branch,
                origin.admission.turn_id,
                origin.admission.writer_epoch
            ],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        ))?;
        let matches = db(matches.collect::<rusqlite::Result<Vec<_>>>())?;
        if matches.len() != 1 {
            return Ok(false);
        }
        let (run_id, identity) = &matches[0];
        let identity: InvocationIdentity = crate::decode(identity)?;
        if identity.actor != *owner {
            return Ok(false);
        }
        let mut query =
            db(conn
                .prepare("SELECT payload FROM run_events WHERE run_id=?1 ORDER BY seq LIMIT 513"))?;
        let entries = db(query.query_map([run_id], |row| row.get::<_, String>(0)))?;
        let mut invocation_started = BTreeMap::<
            u32,
            (
                InvocationIdentity,
                Option<aw_agent_core::ToolDeclarationEvidence>,
            ),
        >::new();
        let mut model_reply_received = false;
        let mut proposals = BTreeMap::<String, ToolCall>::new();
        let mut revisions = BTreeMap::<String, ToolCall>::new();
        let mut started = BTreeMap::<String, ToolRecord>::new();
        let mut matched_receipts = 0u32;
        let mut count = 0;
        for encoded in entries {
            count += 1;
            if count > 512 {
                return Err(Error::Limit(
                    "original model ToolJournal requires owner inspection",
                ));
            }
            let entry: JournalEntry = crate::decode(&db(encoded)?)?;
            match entry {
                JournalEntry::InvocationStarted {
                    ordinal,
                    identity,
                    tool_declarations,
                } if identity.actor == *owner => {
                    invocation_started.insert(ordinal, (identity, tool_declarations));
                }
                JournalEntry::InvocationFinished { record } => {
                    model_reply_received = record.outcome == "response_received"
                        && record.meta.is_some()
                        && invocation_started.get(&record.ordinal).is_some_and(
                            |(identity, declarations)| {
                                identity == &record.identity
                                    && declarations == &record.tool_declarations
                            },
                        );
                }
                JournalEntry::Assistant { message } => {
                    if message.role == Role::Assistant && model_reply_received {
                        for call in message.tool_calls {
                            if call.name == "queue_enqueue" {
                                proposals.insert(call.id.clone(), call);
                            }
                        }
                    }
                    model_reply_received = false;
                }
                JournalEntry::ToolRevised {
                    original,
                    revised,
                    source_id,
                    source_kind,
                    source_epoch,
                    effect,
                } if proposals.get(&original.id) == Some(&original)
                    && revised.name == "queue_enqueue"
                    && revised.id == original.id
                    && effect == ToolEffect::Write
                    && source_kind == "host"
                    && source_id == "trusted-host"
                    && source_epoch == 1 =>
                {
                    revisions.insert(original.id, revised);
                }
                JournalEntry::ToolStarted { record, source } => {
                    // Exact original Host/trusted-host/epoch1 provenance is
                    // recorded by the SAME trusted Agent/ToolRegistry before
                    // effect dispatch. Legacy/unattributed or foreign intents
                    // remain readable but cannot claim model-owned Queue.
                    if source.as_ref() != Some(&ToolSourceEvidence::trusted_host()) {
                        continue;
                    }
                    if record.call.name != "queue_enqueue"
                        || record.effect != ToolEffect::Write
                        || record.status != ToolStatus::Running
                        || record.execution_site != initial.request.recipient_site
                    {
                        continue;
                    }
                    let proposed = proposals.get(&record.call.id) == Some(&record.call)
                        || revisions.get(&record.call.id) == Some(&record.call);
                    let args = record.call.arguments.as_object();
                    let text = args.and_then(|args| {
                        (args.len() == 2
                            && args.get("op").and_then(|v| v.as_str()) == Some("enqueue"))
                        .then(|| args.get("text").and_then(|v| v.as_str()))
                        .flatten()
                    });
                    if proposed
                        && text
                            .is_some_and(|t| hash_payload(t.as_bytes()) == initial.payload_sha256)
                    {
                        started.insert(record.call.id.clone(), record);
                    }
                }
                JournalEntry::ToolFinished { record } => {
                    let started_matches = started.get(&record.call.id).is_some_and(|intent| {
                        intent.call == record.call
                            && intent.effect == record.effect
                            && intent.execution_site == record.execution_site
                    });
                    if !started_matches || record.status != ToolStatus::Succeeded {
                        continue;
                    }
                    let Some(output) = &record.output else {
                        continue;
                    };
                    if output.is_error || output.truncated {
                        continue;
                    }
                    let Ok(output) = serde_json::from_str::<serde_json::Value>(&output.content)
                    else {
                        continue;
                    };
                    if output.get("kind").and_then(|v| v.as_str()) == Some("queued_future_input")
                        && output.get("request_id").and_then(|v| v.as_str())
                            == Some(&initial.request.request_id)
                        && output.get("state").and_then(|v| v.as_str()) == Some("pending")
                        && output.get("revision").and_then(|v| v.as_u64()) == Some(1)
                        && output.get("target").and_then(|v| v.as_str()) == Some("auto")
                        && output.get("priority").and_then(|v| v.as_i64()) == Some(0)
                        && output.get("execution").and_then(|v| v.as_str())
                            == Some("NOT_DISPATCHED")
                        && output.get("retry").and_then(|v| v.as_str()) == Some("NEVER_AUTOMATIC")
                    {
                        matched_receipts += 1;
                    }
                }
                _ => {}
            }
        }
        Ok(matched_receipts == 1)
    }

    /// Original actor queue UPDATE/DELETE under exactly one original
    /// active journaled model Turn, without a model-controlled sender/target.
    /// BOTH the queue fact and the stable per-Turn disposition audit marker
    /// commit atomically in the SAME original SQLite v33 BEGIN IMMEDIATE.
    /// The model may only edit an *unclaimed* prior model-created `mq_` item
    /// from this same original sender/branch/site, at an exact revision.
    /// No standalone call may retry after an uncertain postcommit unlink.
    pub fn actor_queue_model_disposition(
        &self,
        owner: &PrincipalId,
        request: ModelQueueDispositionRequest,
        replacement: Option<&str>,
    ) -> Result<ActorQueueView> {
        request.validate()?;
        match (request.kind, replacement) {
            (ModelQueueDispositionKind::Update, Some(text))
                if !text.is_empty()
                    && text.len() <= MAX_MODEL_EDIT
                    && !text.contains('\0')
                    && !text
                        .chars()
                        .any(|c| c.is_control() && c != '\n' && c != '\t') => {}
            (ModelQueueDispositionKind::Delete, None) => {}
            _ => {
                return Err(Error::Denied(
                    "model queue disposition requires exact update text or deletion-only intent",
                ))
            }
        }
        let mut conn = self.connection()?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(&tx, owner, &request.session_id, request.writer_epoch)?;
        branch_in(&tx, &request.session_id, &request.branch_id)?;
        // No caller-supplied ToolContext can substitute for the latest
        // ORIGINAL immutable Input Dispatching fact during this CAS.
        let origin = actor_admission::events(&tx, &request.session_id)?
            .into_iter()
            .rev()
            .find(|fact| fact.admission.request_id == request.originating_input_request_id)
            .ok_or(Error::Denied(
                "model disposition has no original Input admission",
            ))?;
        if origin.state != actor_admission::InputAdmissionState::Dispatching
            || origin.admission.session_id != request.session_id
            || origin.admission.branch_id != request.branch_id
            || origin.admission.writer_epoch != request.writer_epoch
            || origin.admission.turn_id != request.originating_turn_id
            || origin.admission.sender != request.sender
            || origin.admission.target != request.sender
        {
            return Err(Error::Denied(
                "model disposition must match original running Input",
            ));
        }
        // A string beginning `mq_` is NOT provenance. The target must
        // literally be the D2A deterministic receipt of an EARLIER,
        // factually settled original owning Agent Turn in this Session,
        // branch and exact same Actor generation. A forged queued item
        // with a model-looking ID cannot be modified as model-owned.
        let mut historical = BTreeMap::new();
        for fact in actor_admission::events(&tx, &request.session_id)? {
            historical.insert(fact.admission.request_id.clone(), fact);
        }
        let original_origin = historical
            .values()
            .find(|fact| {
                fact.state == actor_admission::InputAdmissionState::Settled
                    && fact.admission.turn_id < request.originating_turn_id
                    && fact.admission.session_id == request.session_id
                    && fact.admission.branch_id == request.branch_id
                    && fact.admission.sender == request.sender
                    && fact.admission.target == request.sender
                    && model_queue_request_id(
                        &request.session_id,
                        &request.branch_id,
                        fact.admission.turn_id,
                    ) == request.target_request_id
            })
            .ok_or(Error::Denied(
                "model queue target lacks settled original model-enqueue Turn provenance",
            ))?;
        let dispositions = model_disposition_events(&tx, &request.session_id)?;
        if dispositions.len() >= MAX_MODEL_DISPOSITIONS
            || dispositions.iter().any(|fact| {
                fact.request.intent_id == request.intent_id
                    || (fact.request.branch_id == request.branch_id
                        && fact.request.originating_turn_id == request.originating_turn_id)
            })
        {
            return Err(Error::Conflict(
                "original Turn already committed one model queue disposition",
            ));
        }
        let all = events(&tx, &request.session_id)?;
        let old = latest(&all)
            .remove(&request.target_request_id)
            .ok_or(Error::Denied("model queue target does not exist"))?;
        if old.request.branch_id != request.branch_id
            || old.request.recipient_site != request.recipient_site
            || old.request.sender != request.sender
            || old.state != QueueState::Pending
            || old.revision != request.expected_revision
        {
            return Err(Error::Conflict(
                "model queue target must be same owner, site, and exact Pending revision",
            ));
        }
        // The FIRST immutable queue fact is the Tool's original encrypted
        // Pending payload, even if a later owner edited its ciphertext.
        // Verify actual original journal evidence atomically with the new
        // model disposition; the old mq_ name alone proves nothing.
        let initial = all
            .iter()
            .find(|fact| fact.request.request_id == old.request.request_id)
            .ok_or(Error::Denied("original model queue creation fact missing"))?;
        if initial.state != QueueState::Pending
            || initial.revision != 1
            || initial.request.target != QueueTarget::Auto
            || initial.request.priority != 0
            || initial.request.branch_id != old.request.branch_id
            || initial.request.recipient_site != old.request.recipient_site
            || initial.request.sender != old.request.sender
            || initial.request.message_id != old.request.message_id
            || !Self::original_model_enqueue_receipt(&tx, owner, original_origin, initial)?
        {
            return Err(Error::Denied(
                "model queue disposition lacks original successful queue_enqueue Tool receipt",
            ));
        }
        let revision = old
            .revision
            .checked_add(1)
            .ok_or(Error::Limit("model queue target revision exhausted"))?;
        // Queue service still reserves all claims/acceptance/closure facts.
        // One separately immutable disposition audit must also fit.
        reserve_audit(&all, 1, future_facts(&all))?;
        let mut next = old;
        next.revision = revision;
        let record = |tx: &rusqlite::Connection, next: &ActorQueueFact| {
            audit_fact(tx, owner, next)?;
            audit(
                tx,
                &request.session_id,
                owner,
                MODEL_DISPOSITION_ACTION,
                serde_json::to_value(ModelQueueDispositionFact {
                    request: request.clone(),
                    resulting_revision: revision,
                    resulting_state: next.state,
                })
                .map_err(|_| {
                    Error::Storage("cannot serialize bounded model disposition receipt")
                })?,
            )
        };
        if let Some(body) = replacement {
            next.request.require_open_for_payload(&tx)?;
            let vault = self.existing_local_secret_store()?;
            let new_ref = random_secret_ref(&request.session_id, &request.intent_id)?;
            let retired = std::mem::replace(&mut next.payload_ref, new_ref);
            next.payload_sha256 = hash_payload(body.as_bytes());
            vault.put_then_publish(&next.payload_ref, body.as_bytes(), || {
                record(&tx, &next)?;
                db(tx.commit())
            })?;
            drop(conn);
            vault.delete(&retired)?;
        } else {
            next.state = QueueState::Deleted;
            record(&tx, &next)?;
            self.commit_queue_retirement(tx, owner, &next)?;
        }
        Ok(ActorQueueView::from(&next))
    }

    /// An owner-only metadata snapshot never returns plaintext. Even the
    /// encrypted custody reference is not an authorization to read it.
    pub fn actor_queue_list(
        &self,
        owner: &PrincipalId,
        session: &str,
    ) -> Result<Vec<ActorQueueFact>> {
        let conn = self.connection()?;
        owner_queue_in(&conn, owner, session)
    }
    pub fn actor_queue_fact(
        &self,
        owner: &PrincipalId,
        session: &str,
        id: &str,
    ) -> Result<ActorQueueFact> {
        let conn = self.connection()?;
        require_metadata_owner_in(&conn, owner, session)?;
        fact_by_id_in(&conn, session, id, QueueEnd::Current)?
            .ok_or(Error::Denied("Actor queue request not found"))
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
        let current = latest(&events(&tx, session)?);
        let fact = current.get(request_id).ok_or(Error::Denied(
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
    /// acceptance ordering, with a four-urgent fairness cap. Only an unclaimed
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

    /// Reserve the execution root in the same transaction as the original queue claim.
    #[allow(clippy::too_many_arguments)]
    pub fn actor_queue_claim_next_for_driver(
        &self,
        agent: &aw_agent_core::Agent,
        scope: &aw_agent_core::InvocationScope,
        site: &str,
        recipient_actor: &str,
        writer_epoch: u64,
        source: Option<&crate::SandboxExecution>,
        identity: &InvocationIdentity,
    ) -> Result<QueueAdmission<(ClaimedQueueInput, crate::QueueExecutionPermit)>> {
        self.actor_queue_claim_selected_for_driver(
            agent,
            scope,
            site,
            recipient_actor,
            writer_epoch,
            source,
            identity,
            QueueDriverInput::Next,
        )
    }

    /// With a bound send, only that untouched Input may claim the next ordinary
    /// mailbox slot. Earlier work keeps its priority and remains Pending.
    #[allow(clippy::too_many_arguments)]
    pub fn actor_queue_claim_for_driver(
        &self,
        agent: &aw_agent_core::Agent,
        scope: &aw_agent_core::InvocationScope,
        site: &str,
        recipient_actor: &str,
        writer_epoch: u64,
        source: Option<&crate::SandboxExecution>,
        identity: &InvocationIdentity,
        bound_send: Option<&crate::PreparedAgentSend>,
    ) -> Result<QueueAdmission<(ClaimedQueueInput, crate::QueueExecutionPermit)>> {
        self.actor_queue_claim_selected_for_driver(
            agent,
            scope,
            site,
            recipient_actor,
            writer_epoch,
            source,
            identity,
            bound_send.map_or(QueueDriverInput::Next, QueueDriverInput::Direct),
        )
    }

    /// A scoped hint may claim only its untouched original Input when selected by the mailbox.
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
                let reservation = crate::queue_execution::reserve_in(
                    tx,
                    process,
                    scope,
                    turn,
                    &selected.request.request_id,
                    &selected.payload_sha256,
                    identity,
                )?;
                Ok(match reservation {
                    Some(reservation) => ControlFlow::Continue(reservation),
                    None => ControlFlow::Break(crate::QueueRootWait::new(
                        self,
                        &scope.session_id,
                        identity,
                    )),
                })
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
            |_, _, _, _| Ok(ControlFlow::Continue(())),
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
        let all = events(&tx, session)?;
        let Some(selected) = next_pending(all.iter(), branch, site, turn)? else {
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
                send.require_original(selected)?;
                None
            }
            QueueDriverInput::ChildSend(send) => {
                if selected.request.request_id != send.request_id() {
                    return Ok(QueueAdmission::Idle);
                }
                // A cold receiver has a new ActorKey. The original audit fact binds
                // the old sender, pristine revision, and exact encrypted payload.
                send.require_original(selected)?;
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
        let reservation = match reserve(&tx, process, turn, selected) {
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
        let next_id = max_sequence(&tx, session, recipient_actor, &all)?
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
            ..selected.clone()
        };
        audit_fact(&tx, owner, &fact)?;
        self.commit_and_wake(tx)?;
        Ok(QueueAdmission::Claimed((
            ClaimedQueueInput { fact, payload },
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
        if expected.state != QueueState::Claimed {
            return Err(Error::Denied("queue ACK needs exact claim"));
        }
        let claim = expected
            .claim
            .as_ref()
            .ok_or(Error::Denied("queue claim missing"))?;
        let process = self
            .process_identity()?
            .ok_or(Error::Denied("queue ACK needs current owner process"))?;
        if claim.owner_process_id.as_deref() != Some(process.process_id.as_str())
            || claim.owner_store_generation != Some(process.store_generation)
        {
            return Err(Error::Conflict(
                "restarted queue owner cannot ACK previous delivery",
            ));
        }
        let mut conn = self.connection()?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(&tx, owner, &expected.request.session_id, claim.writer_epoch)?;
        let all = events(&tx, &expected.request.session_id)?;
        if latest(&all).get(&expected.request.request_id) != Some(expected) {
            return Err(Error::Conflict("queue ACK claim CAS changed"));
        }
        let input_id =
            queued_input_request_id(&expected.request.session_id, &expected.request.request_id);
        let accepted = actor_admission::events(&tx, &expected.request.session_id)?
            .into_iter()
            .rev()
            .find(|x| x.admission.request_id == input_id)
            .ok_or(Error::Denied("queue has no original accepted Actor Input"))?;
        if accepted.state != actor_admission::InputAdmissionState::Accepted
            || !expected.matches_input(&accepted.admission)
        {
            return Err(Error::Denied(
                "queue ACK does not match actual accepted Actor Input",
            ));
        }
        let fact = ActorQueueFact {
            state: QueueState::Accepted,
            revision: expected.revision + 1,
            ..expected.clone()
        };
        audit_fact(&tx, owner, &fact)?;
        self.commit_and_wake(tx)?;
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
        let all = events(&tx, &input.session_id)?;
        let Some(old) = latest(&all).into_values().find(|f| {
            queued_input_request_id(&input.session_id, &f.request.request_id) == input.request_id
        }) else {
            return Ok(None);
        };
        let process = self
            .process_identity()?
            .ok_or(Error::Denied("queue finalize needs owner process"))?;
        if old.state != QueueState::Accepted {
            return Err(Error::Conflict(
                "queue finalization requires accepted custody",
            ));
        }
        require_input_claim(&old, input, &process.process_id, process.store_generation)?;
        let input_fact = actor_admission::events(&tx, &input.session_id)?
            .into_iter()
            .rev()
            .find(|x| x.admission.request_id == input.request_id)
            .ok_or(Error::Denied("queue lacks original settled Input fact"))?;
        if input_fact.admission != *input
            || input_fact.state != actor_admission::InputAdmissionState::Settled
        {
            return Err(Error::Denied(
                "queue cannot finalize before factual settled Input",
            ));
        }
        let fact = retire_in(&tx, owner, old, QueueState::Settled, None)?;
        self.commit_queue_retirement(tx, owner, &fact)?;
        Ok(Some(fact))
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
        let old = latest(&events(&tx, session)?)
            .remove(id)
            .ok_or(Error::Denied("queued request does not exist"))?;
        if old.state != QueueState::Pending {
            return Err(Error::Conflict("only pending queue can be deleted"));
        }
        let fact = ActorQueueFact {
            state: QueueState::Deleted,
            revision: old.revision + 1,
            ..old
        };
        audit_fact(&tx, owner, &fact)?;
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
        let old = latest(&events(&tx, session)?)
            .remove(id)
            .ok_or(Error::Denied("queue claim not found"))?;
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
        let fact = retire_in(&tx, owner, old, QueueState::Inspected, Some(note))?;
        self.commit_queue_retirement(tx, owner, &fact)?;
        Ok(fact)
    }
}
