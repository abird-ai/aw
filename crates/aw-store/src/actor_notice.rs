//! AW-P6-9B2B: authenticated, immutable-fact custody of observational Notify.
//!
//! A notification is never an Input/Control/Hook, provider or effect receipt.
//! Prepared is NOT delivery. Accepted records only a real in-memory Runtime
//! mailbox acceptance, not user observation; a crash before that ACK is
//! Unknown and NEVER re-enqueued by this store. Accepted private observations
//! may be read after restart under a CURRENT Session owner/writer without
//! reviving their original sender/Actor generation.
use crate::{
    actor_queue, audit, branch_in, db, principal_is_session_owner, retain_current_fact,
    workspace_writer, ActorAudit, QueueTarget, SecretStore, SessionStore,
};
use aw_agent_core::{Error, PrincipalId, Result};
use getrandom::fill;
use rusqlite::{Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use zeroize::Zeroizing;

const ACTION: &str = "actor.notice";
const MAX_EVENTS: usize = 8192;
const MAX_LIVE: usize = 32;
const MAX_BODY: usize = 64 * 1024;
const AUDIT: ActorAudit = ActorAudit {
    action: ACTION,
    limit: MAX_EVENTS,
    overflow: "Notify fact audit requires review",
    invalid_data: "invalid Notify audit data",
};

fn token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-:.@".contains(&b))
}
fn payload_digest(body: &[u8]) -> String {
    format!("{:x}", Sha256::digest(body))
}
fn new_blob_ref(session: &str, request: &str) -> Result<String> {
    let mut entropy = [0u8; 32];
    fill(&mut entropy).map_err(|_| Error::Storage("OS randomness unavailable for Notify"))?;
    let mut h = Sha256::new();
    h.update(b"aw-actor-notice-blob-v1\0");
    h.update(session.as_bytes());
    h.update([0]);
    h.update(request.as_bytes());
    h.update(entropy);
    Ok(format!("sec_{:x}", h.finalize()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorNoticeState {
    Prepared,
    Accepted,
    Read,
    Rejected,
    Unknown,
    Inspected,
}
impl ActorNoticeState {
    fn remaining_facts(self) -> usize {
        match self {
            Self::Prepared => 2, // accepted then Read, or Unknown then Inspected
            Self::Accepted | Self::Unknown => 1,
            Self::Read | Self::Rejected | Self::Inspected => 0,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorNoticeRequest {
    pub request_id: String,
    pub session_id: String,
    pub branch_id: String,
    pub recipient_site: String,
    pub sender: String,
    pub recipient: String,
    pub message_id: u64,
    pub writer_epoch: u64,
    pub turn: QueueTarget,
    pub priority: i8,
}
impl ActorNoticeRequest {
    pub fn validate(&self) -> Result<()> {
        if !token(&self.request_id)
            || self.request_id.starts_with("qi_")
            || !token(&self.session_id)
            || !token(&self.branch_id)
            || !token(&self.recipient_site)
            || !token(&self.sender)
            || !token(&self.recipient)
            || self.sender == self.recipient
            || self.message_id == 0
            || self.writer_epoch == 0
            || !(-20..=19).contains(&self.priority)
            || matches!(self.turn, QueueTarget::Exact(0))
        {
            return Err(Error::Denied("invalid bounded Notify identity"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorNoticeFact {
    pub request: ActorNoticeRequest,
    pub state: ActorNoticeState,
    pub revision: u64,
    pub payload_sha256: String,
    /// Write-once private encrypted custody, never a portable reading grant.
    pub payload_ref: String,
    pub owner_process_id: String,
    pub owner_store_generation: u64,
    pub note: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorNoticeView {
    pub request_id: String,
    pub state: ActorNoticeState,
    pub revision: u64,
    pub sender: String,
    pub turn: QueueTarget,
    pub note: Option<String>,
}
impl From<&ActorNoticeFact> for ActorNoticeView {
    fn from(f: &ActorNoticeFact) -> Self {
        Self {
            request_id: f.request.request_id.clone(),
            state: f.state,
            revision: f.revision,
            sender: f.request.sender.clone(),
            turn: f.request.turn,
            note: f.note.clone(),
        }
    }
}

pub(super) fn scan_sender_history(
    c: &Connection,
    session: &str,
    history: &mut crate::ActorSenderHistory<'_>,
) -> Result<()> {
    scan_events(c, session, |fact| {
        let request = &fact.request;
        history.record(&request.request_id, &request.sender, request.message_id);
    })
}

fn scan_events(c: &Connection, session: &str, visit: impl FnMut(ActorNoticeFact)) -> Result<()> {
    AUDIT.scan(c, session, visit)
}

pub(crate) fn events(c: &Connection, session: &str) -> Result<Vec<ActorNoticeFact>> {
    let mut facts = Vec::new();
    scan_events(c, session, |fact| facts.push(fact))?;
    Ok(facts)
}

fn current(c: &Connection, session: &str, id: &str) -> Result<Option<ActorNoticeFact>> {
    let mut latest = None;
    scan_events(c, session, |fact| {
        if fact.request.request_id == id {
            latest = Some(fact);
        }
    })?;
    Ok(latest)
}

fn require_metadata_owner(c: &Connection, owner: &PrincipalId, session: &str) -> Result<()> {
    if !principal_is_session_owner(c, session, owner)? {
        return Err(Error::Denied("Notify metadata belongs to Session owner"));
    }
    Ok(())
}

fn writer(c: &Connection, owner: &PrincipalId, session: &str, epoch: u64) -> Result<()> {
    if !principal_is_session_owner(c, session, owner)? {
        return Err(Error::Denied("Notify belongs to the current Session owner"));
    }
    let status = workspace_writer::verify_writer_epoch_for_session(c, session, epoch)?;
    if status.state != "active" {
        return Err(Error::Denied("Notify writer is no longer active"));
    }
    Ok(())
}
fn append(c: &Connection, owner: &PrincipalId, fact: &ActorNoticeFact) -> Result<()> {
    audit(
        c,
        &fact.request.session_id,
        owner,
        ACTION,
        serde_json::to_value(fact)
            .map_err(|_| Error::Storage("cannot serialize immutable Notify fact"))?,
    )
}
impl SessionStore {
    /// Two durable actions precede Runtime delivery: encrypt private body,
    /// then append immutable Prepared intent. This MUST be followed by an
    /// independently verified current-generation Runtime `Delivery::Queued`
    /// before an `Accepted` may be recorded. No automatic retry is possible.
    pub fn actor_notice_prepare(
        &self,
        owner: &PrincipalId,
        request: ActorNoticeRequest,
        body: &str,
    ) -> Result<ActorNoticeFact> {
        request.validate()?;
        if body.is_empty() || body.len() > MAX_BODY || body.contains('\0') {
            return Err(Error::Limit("Notify body must contain 1..65536 safe bytes"));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(&tx, owner, &request.session_id, request.writer_epoch)?;
        let process = self.process_identity()?.ok_or(Error::Denied(
            "durable Notify requires a real owner process",
        ))?;
        branch_in(&tx, &request.session_id, &request.branch_id)?;
        let mut live = BTreeMap::new();
        let mut count = 0;
        let mut history =
            crate::ActorSenderHistory::new(&request.sender, Some(&request.request_id));
        scan_events(&tx, &request.session_id, |fact| {
            count += 1;
            history.record(
                &fact.request.request_id,
                &fact.request.sender,
                fact.request.message_id,
            );
            retain_current_fact(
                &mut live,
                fact,
                |f| &f.request.request_id,
                |f| f.state.remaining_facts() != 0,
            );
        })?;
        history.scan_input_and_control(&tx, &request.session_id)?;
        if history.request_used {
            return Err(Error::Conflict("Actor request ID already used"));
        }
        let queue = actor_queue::sender_history_in(
            &tx,
            &request.session_id,
            &request.sender,
            Some(&request.request_id),
        )?;
        if queue.request_used {
            return Err(Error::Conflict("Actor request ID already used"));
        }
        let reserved: usize = live.values().map(|f| f.state.remaining_facts()).sum();
        if count + reserved + 3 > MAX_EVENTS {
            return Err(Error::Limit("Notify audit reserves closure facts"));
        }
        if live
            .values()
            .filter(|f| {
                f.request.branch_id == request.branch_id
                    && f.request.recipient_site == request.recipient_site
            })
            .count()
            >= MAX_LIVE
        {
            return Err(Error::Limit("unacknowledged Notify capacity reached"));
        }
        if request.message_id <= history.last_message_id.max(queue.last_message_id) {
            return Err(Error::Denied("Notify sender sequence was reused or stale"));
        }
        let blob = new_blob_ref(&request.session_id, &request.request_id)?;
        let vault = self.local_secret_store_in(&tx)?;
        let fact = ActorNoticeFact {
            request,
            state: ActorNoticeState::Prepared,
            revision: 1,
            payload_sha256: payload_digest(body.as_bytes()),
            payload_ref: blob,
            owner_process_id: process.process_id,
            owner_store_generation: process.store_generation,
            note: None,
        };
        vault.put_then_publish(&fact.payload_ref, body.as_bytes(), || {
            append(&tx, owner, &fact)?;
            db(tx.commit())
        })?;
        Ok(fact)
    }

    /// Same-process receipt of the actual Runtime outcome, not an effect
    /// receipt. If the process died after Prepared, only manual inspection is
    /// allowed. Rejected is an explicit `Consumed`; unknown includes deferred
    /// or failed transport and is never replayable.
    pub fn actor_notice_transition(
        &self,
        owner: &PrincipalId,
        expected: &ActorNoticeFact,
        next: ActorNoticeState,
    ) -> Result<ActorNoticeFact> {
        if expected.state != ActorNoticeState::Prepared
            || !matches!(
                next,
                ActorNoticeState::Accepted | ActorNoticeState::Rejected | ActorNoticeState::Unknown
            )
        {
            return Err(Error::Denied("Notify outcome requires Prepared fact"));
        }
        let process = self.process_identity()?.ok_or(Error::Denied(
            "Notify outcome requires current real owner process",
        ))?;
        if expected.owner_process_id != process.process_id
            || expected.owner_store_generation != process.store_generation
        {
            return Err(Error::Conflict(
                "restarted owner cannot fabricate Notify acceptance",
            ));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(
            &tx,
            owner,
            &expected.request.session_id,
            expected.request.writer_epoch,
        )?;
        if current(
            &tx,
            &expected.request.session_id,
            &expected.request.request_id,
        )?
        .as_ref()
            != Some(expected)
        {
            return Err(Error::Conflict("Notify outcome CAS changed"));
        }
        let fact = ActorNoticeFact {
            state: next,
            revision: expected.revision + 1,
            ..expected.clone()
        };
        append(&tx, owner, &fact)?;
        db(tx.commit())?;
        if next == ActorNoticeState::Rejected {
            self.existing_local_secret_store()?
                .delete(&fact.payload_ref)?;
        }
        Ok(fact)
    }

    /// Metadata is read-only, bounded and Session-owner scoped. Neither this
    /// nor ActorOperation exports a plaintext body or its encrypted-item ref.
    pub fn actor_notice_list(
        &self,
        owner: &PrincipalId,
        session: &str,
    ) -> Result<Vec<ActorNoticeFact>> {
        let c = self.connection()?;
        require_metadata_owner(&c, owner, session)?;
        let mut latest = BTreeMap::new();
        scan_events(&c, session, |fact| {
            retain_current_fact(&mut latest, fact, |f| &f.request.request_id, |_| true);
        })?;
        Ok(latest.into_values().collect())
    }
    pub fn actor_notice_fact(
        &self,
        owner: &PrincipalId,
        session: &str,
        id: &str,
    ) -> Result<ActorNoticeFact> {
        let c = self.connection()?;
        require_metadata_owner(&c, owner, session)?;
        current(&c, session, id)?.ok_or(Error::Denied("Notify fact not found"))
    }
    /// Explicit current-writer private observation. Read does NOT re-inject
    /// a notification, contact the Agent, or mark it user-observed.
    pub fn actor_notice_read(
        &self,
        owner: &PrincipalId,
        session: &str,
        id: &str,
        epoch: u64,
    ) -> Result<Zeroizing<String>> {
        let c = self.connection()?;
        writer(&c, owner, session, epoch)?;
        let fact = current(&c, session, id)?.ok_or(Error::Denied("Notify not found"))?;
        if fact.state != ActorNoticeState::Accepted {
            return Err(Error::Conflict(
                "Notify body not accepted or already acknowledged",
            ));
        }
        let bytes = self.existing_local_secret_store()?.get(&fact.payload_ref)?;
        if payload_digest(bytes.as_slice()) != fact.payload_sha256 {
            return Err(Error::Denied("Notify private body digest mismatch"));
        }
        Ok(Zeroizing::new(String::from_utf8(bytes.to_vec()).map_err(
            |_| Error::Denied("Notify private body is not UTF-8"),
        )?))
    }
    /// Acknowledgment is an authorized reader fact, NEVER an external effect
    /// success. A different current writer may read/ack an old Accepted fact
    /// after failover, but cannot retroactively fake Runtime acceptance.
    pub fn actor_notice_ack_read(
        &self,
        owner: &PrincipalId,
        session: &str,
        id: &str,
        epoch: u64,
        expected_revision: u64,
    ) -> Result<ActorNoticeFact> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(&tx, owner, session, epoch)?;
        let old = current(&tx, session, id)?.ok_or(Error::Denied("Notify not found"))?;
        if old.state != ActorNoticeState::Accepted || old.revision != expected_revision {
            return Err(Error::Conflict(
                "Notify read ACK requires exact Accepted revision",
            ));
        }
        let fact = ActorNoticeFact {
            state: ActorNoticeState::Read,
            revision: old.revision + 1,
            ..old
        };
        append(&tx, owner, &fact)?;
        db(tx.commit())?;
        self.existing_local_secret_store()?
            .delete(&fact.payload_ref)?;
        Ok(fact)
    }
    /// Explicit disposition of ambiguous Prepared / Unknown; never turns it
    /// into Accepted, Read, or a new Runtime dispatch. Audit note is printable.
    pub fn actor_notice_inspect(
        &self,
        owner: &PrincipalId,
        session: &str,
        id: &str,
        epoch: u64,
        note: &str,
    ) -> Result<ActorNoticeFact> {
        if note.trim().is_empty() || note.len() > 4096 || note.chars().any(char::is_control) {
            return Err(Error::Denied(
                "Notify inspection note must be bounded printable text",
            ));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(&tx, owner, session, epoch)?;
        let old = current(&tx, session, id)?.ok_or(Error::Denied("Notify not found"))?;
        if !matches!(
            old.state,
            ActorNoticeState::Prepared | ActorNoticeState::Unknown
        ) {
            return Err(Error::Conflict("only ambiguous Notify requires inspection"));
        }
        let fact = ActorNoticeFact {
            state: ActorNoticeState::Inspected,
            revision: old.revision + 1,
            note: Some(note.to_owned()),
            ..old
        };
        append(&tx, owner, &fact)?;
        db(tx.commit())?;
        self.existing_local_secret_store()?
            .delete(&fact.payload_ref)?;
        Ok(fact)
    }
}
