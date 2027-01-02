//! Recovery of pre-cutover future-admission holds. Fresh holds use Agent admission.
//!
//! An original Armed audit fact still blocks later Input admission and Queue
//! claims. Only the current authenticated owner can release it after the
//! original Input factually settles; Unknown remains held.
use crate::{
    actor_admission, audit, branch_in, db, principal_is_session_owner, retain_current_fact,
    workspace_writer, ActorAudit, SessionStore,
};
use aw_agent_core::{Error, PrincipalId, Result};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const AUDIT: ActorAudit = ActorAudit {
    action: "actor.model.future_pause",
    limit: 4096,
    overflow: "original model Agent pause audit requires explicit owner review",
    invalid_data: "invalid original model Agent pause audit payload",
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelAgentPauseState {
    Armed,
    Released,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelAgentPauseRequest {
    pub intent_id: String,
    pub input_request_id: String,
    pub session_id: String,
    pub branch_id: String,
    pub sender: String,
    pub writer_epoch: u64,
    pub turn_id: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelAgentPauseFact {
    pub request: ModelAgentPauseRequest,
    pub state: ModelAgentPauseState,
    pub owner_note: Option<String>,
}
/// This is the SAME ID in both the original bound owner and the store;
/// a provider/ToolCall ID or prompt text cannot control another pause scope.
pub fn model_agent_pause_id(session: &str, branch: &str, turn: u64) -> String {
    let mut hash = Sha256::new();
    hash.update(b"aw-model-agent-future-admission-pause-v1\0");
    for part in [session.as_bytes(), branch.as_bytes(), &turn.to_be_bytes()] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    format!("ap_{:x}", hash.finalize())
}
impl ModelAgentPauseRequest {
    fn validate(&self) -> Result<()> {
        let valid = |s: &str| {
            !s.is_empty()
                && s.len() <= 128
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_:-.@".contains(&c))
        };
        if !valid(&self.input_request_id)
            || !valid(&self.session_id)
            || !valid(&self.branch_id)
            || !valid(&self.sender)
            || self.writer_epoch == 0
            || self.turn_id == 0
            || self.intent_id
                != model_agent_pause_id(&self.session_id, &self.branch_id, self.turn_id)
        {
            return Err(Error::Denied("invalid original model Agent pause identity"));
        }
        Ok(())
    }
}
fn scan_facts(
    conn: &rusqlite::Connection,
    session: &str,
    mut visit: impl FnMut(ModelAgentPauseFact),
) -> Result<usize> {
    // Even facts outside the selected branch or intent count and must validate.
    AUDIT.scan_indexed(conn, session, |_, fact: ModelAgentPauseFact| {
        if fact.request.session_id != session {
            return Err(Error::Denied(
                "model Agent pause belongs to another Session",
            ));
        }
        fact.request.validate()?;
        visit(fact);
        Ok(())
    })
}

fn current_armed(
    conn: &rusqlite::Connection,
    session: &str,
    branch: &str,
) -> Result<Option<ModelAgentPauseFact>> {
    let mut armed = BTreeMap::new();
    scan_facts(conn, session, |fact| {
        retain_current_fact(
            &mut armed,
            fact,
            |fact| &fact.request.intent_id,
            |fact| fact.request.branch_id == branch && fact.state == ModelAgentPauseState::Armed,
        );
    })?;
    Ok(armed.into_values().next())
}
fn writer(
    conn: &rusqlite::Connection,
    owner: &PrincipalId,
    session: &str,
    epoch: u64,
) -> Result<()> {
    if !principal_is_session_owner(conn, session, owner)? {
        return Err(Error::Denied(
            "Agent future pause belongs to the original Session owner",
        ));
    }
    let current = workspace_writer::verify_writer_epoch_for_session(conn, session, epoch)?;
    if current.state != "active" {
        return Err(Error::Denied(
            "Agent future pause requires the active original writer",
        ));
    }
    Ok(())
}
fn append(
    conn: &rusqlite::Connection,
    owner: &PrincipalId,
    fact: &ModelAgentPauseFact,
) -> Result<()> {
    audit(
        conn,
        &fact.request.session_id,
        owner,
        AUDIT.action,
        serde_json::to_value(fact)
            .map_err(|_| Error::Storage("cannot encode original Agent future pause fact"))?,
    )
}
/// **Inside the existing original Input/Queue SQLite writer transaction**.
/// No new counter/clock/worker: one still-Armed model pause gates next
/// admission, even when the source Turn is Unknown or the Process restarted.
pub(crate) fn require_future_admission(
    conn: &rusqlite::Connection,
    session: &str,
    branch: &str,
) -> Result<()> {
    if current_armed(conn, session, branch)?.is_some() {
        return Err(Error::Conflict(
            "original Agent future turn admission is held; exact current owner must explicitly release after Turn settlement",
        ));
    }
    Ok(())
}
impl SessionStore {
    /// Read-only current-writer-bound factual pause view, NEVER a means
    /// of granting model Agent/Control or clearing an Unknown paid effect.
    pub fn model_agent_pause_current(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
        epoch: u64,
    ) -> Result<Option<ModelAgentPauseFact>> {
        let conn = self.connection()?;
        writer(&conn, owner, session, epoch)?;
        branch_in(&conn, session, branch)?;
        current_armed(&conn, session, branch)
    }
    /// Independently explicit owning host approval AFTER the original paid
    /// source Input is FACTUALLY Settled. The model cannot call this API.
    /// Unknown/Inspected/active source Turn remains held for human inspection.
    pub fn model_agent_pause_release(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
        epoch: u64,
        intent_id: &str,
        note: &str,
    ) -> Result<ModelAgentPauseFact> {
        if note.trim().is_empty() || note.len() > 256 || note.chars().any(char::is_control) {
            return Err(Error::Denied(
                "Agent pause release needs a bounded printable owner note",
            ));
        }
        let mut conn = self.connection()?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(&tx, owner, session, epoch)?;
        branch_in(&tx, session, branch)?;
        let mut prior = None;
        let count = scan_facts(&tx, session, |fact| {
            if fact.request.intent_id == intent_id {
                prior = Some(fact);
            }
        })?;
        let prior = prior.ok_or(Error::Denied("no exact model Agent pause to release"))?;
        if prior.request.branch_id != branch || prior.state != ModelAgentPauseState::Armed {
            return Err(Error::Conflict(
                "Agent future pause is not Armed on this branch",
            ));
        }
        let active = db(tx
            .query_row(
                "SELECT b.active_run FROM branches b WHERE b.id=?1 AND b.session_id=?2",
                params![branch, session],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional())?;
        if active.flatten().is_some() {
            return Err(Error::Conflict(
                "cannot release pause while original paid Turn is running",
            ));
        }
        // Keep the original Input and unresolved siblings across the Session.
        let mut original = None;
        let mut siblings = BTreeMap::new();
        actor_admission::scan_events(&tx, session, |fact| {
            if fact.admission.request_id == prior.request.input_request_id {
                original = Some(fact);
            } else {
                actor_admission::retain_unsettled(&mut siblings, fact, None);
            }
        })?;
        let original = original.ok_or(Error::Denied("paused original Turn disappeared"))?;
        if original.state != actor_admission::InputAdmissionState::Settled
            || original.admission.turn_id != prior.request.turn_id
            || original.admission.sender != prior.request.sender
            || original.admission.branch_id != branch
            || original.admission.session_id != session
        {
            return Err(Error::Conflict(
                "cannot release model Agent future pause until its original Turn actually Settled",
            ));
        }
        if !siblings.is_empty() {
            return Err(Error::Conflict(
                "unsettled separate Actor Input hazard requires inspection before pause release",
            ));
        }
        let result = ModelAgentPauseFact {
            state: ModelAgentPauseState::Released,
            owner_note: Some(note.to_owned()),
            ..prior
        };
        if count >= AUDIT.limit {
            return Err(Error::Limit("model Agent pause log full; require review"));
        }
        append(&tx, owner, &result)?;
        db(tx.commit())?;
        Ok(result)
    }
}
