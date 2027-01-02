//! Recovery of pre-cutover model-requested Process effects in the original audit.
//!
//! New EOF and cancellation use canonical Jobs controls. A retained Prepared
//! receipt can settle only in its original Process incarnation. After restart,
//! inspection records uncertainty without replaying OS I/O.
use crate::{
    audit, branch_in, db, principal_is_session_owner, workspace_writer, ActorAudit, SessionStore,
};
use aw_agent_core::{Error, PrincipalId, Result};
use rusqlite::{Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Original domain-separated Process Write identity for retained receipts.
pub fn model_process_intent_id(session: &str, branch: &str, turn: u64) -> String {
    let mut digest = Sha256::new();
    digest.update(b"aw-model-process-one-io-intent-per-turn-v1\0");
    for value in [session.as_bytes(), branch.as_bytes(), &turn.to_be_bytes()] {
        digest.update((value.len() as u64).to_be_bytes());
        digest.update(value);
    }
    format!("mp_{:x}", digest.finalize())
}

const AUDIT: ActorAudit = ActorAudit {
    action: "actor.model.process",
    limit: 4096,
    overflow: "model Process audit limit requires inspection",
    invalid_data: "invalid model Process audit payload",
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelProcessAction {
    CloseStdin,
    /// Only a separately original-host-registered, per-incarnation Process.
    Terminate,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelProcessState {
    Prepared,
    Applied,
    Rejected,
    Unknown,
    Inspected,
}
impl ModelProcessState {
    pub const fn needs_inspection(self) -> bool {
        matches!(self, Self::Prepared | Self::Unknown)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelProcessRequest {
    pub intent_id: String,
    pub input_request_id: String,
    pub session_id: String,
    pub branch_id: String,
    pub recipient_site: String,
    pub sender: String,
    pub writer_epoch: u64,
    pub turn_id: u64,
    pub handle: String,
    pub action: ModelProcessAction,
    /// Random host-minted Process incarnation for termination. Historically
    /// absent/empty for CloseStdin; NEVER deserialized from model arguments.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub process_binding: String,
}
impl ModelProcessRequest {
    fn validate(&self) -> Result<()> {
        let token = |s: &str, max: usize| {
            !s.is_empty()
                && s.len() <= max
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.@:".contains(&b))
        };
        if !token(&self.intent_id, 128)
            || !token(&self.input_request_id, 128)
            || !token(&self.session_id, 128)
            || !token(&self.branch_id, 128)
            || !token(&self.recipient_site, 128)
            || !token(&self.sender, 128)
            || !token(&self.handle, 64)
            || self.writer_epoch == 0
            || self.turn_id == 0
            || match self.action {
                ModelProcessAction::CloseStdin => !self.process_binding.is_empty(),
                ModelProcessAction::Terminate => {
                    self.process_binding.len() != 64
                        || !self.process_binding.bytes().all(|b| b.is_ascii_hexdigit())
                }
            }
            || self.intent_id
                != model_process_intent_id(&self.session_id, &self.branch_id, self.turn_id)
        {
            return Err(Error::Denied("invalid immutable model Process intent"));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelProcessProvenance {
    pub canonical_agent_ref: String,
    pub original_turn: u64,
    pub initiating_actor: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelProcessFact {
    pub request: ModelProcessRequest,
    pub state: ModelProcessState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<ModelProcessProvenance>,
    /// No PID, Process program, argv, root, env or output bytes in audit.
    pub owner_process_id: Option<String>,
    pub owner_store_generation: Option<u64>,
    pub note: Option<String>,
}

/// Decode the full ledger, retaining only the latest matching receipt.
fn latest_in(
    conn: &Connection,
    session: &str,
    id: &str,
) -> Result<(Option<ModelProcessFact>, usize)> {
    let mut latest = None;
    let count = AUDIT.scan_indexed(conn, session, |_, fact: ModelProcessFact| {
        if fact.request.session_id != session {
            return Err(Error::Denied(
                "model Process intent belongs to another Session",
            ));
        }
        if fact.request.intent_id == id {
            latest = Some(fact);
        }
        Ok(())
    })?;
    Ok((latest, count))
}

fn original_writer(
    conn: &Connection,
    principal: &PrincipalId,
    request: &ModelProcessRequest,
) -> Result<()> {
    if !principal_is_session_owner(conn, &request.session_id, principal)? {
        return Err(Error::Denied(
            "model Process intent requires current Session owner",
        ));
    }
    let writer = workspace_writer::verify_writer_epoch_for_session(
        conn,
        &request.session_id,
        request.writer_epoch,
    )?;
    if writer.state != "active" {
        return Err(Error::Denied("model Process writer is no longer active"));
    }
    branch_in(conn, &request.session_id, &request.branch_id)?;
    Ok(())
}

fn append(
    conn: &Connection,
    owner: &PrincipalId,
    fact: &ModelProcessFact,
    count: usize,
) -> Result<()> {
    if count >= AUDIT.limit {
        return Err(Error::Limit(AUDIT.overflow));
    }
    audit(
        conn,
        &fact.request.session_id,
        owner,
        AUDIT.action,
        serde_json::to_value(fact)
            .map_err(|_| Error::Storage("cannot encode model Process audit fact"))?,
    )
}
impl SessionStore {
    /// Commit Applied/Rejected/Unknown only from the SAME owner Process
    /// incarnation as Prepared. A restarted owner can INSPECT but cannot
    /// manufacture success or retry OS I/O after a crash.
    pub fn model_process_transition(
        &self,
        owner: &PrincipalId,
        expected: &ModelProcessFact,
        next: ModelProcessState,
    ) -> Result<ModelProcessFact> {
        if expected.state != ModelProcessState::Prepared
            || !matches!(
                next,
                ModelProcessState::Applied
                    | ModelProcessState::Rejected
                    | ModelProcessState::Unknown
            )
        {
            return Err(Error::Denied("invalid model Process terminal transition"));
        }
        expected.request.validate()?;
        let incarnation = self.coordinated_process()?;
        let mut conn = self.connection()?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        original_writer(&tx, owner, &expected.request)?;
        let (old, count) = latest_in(
            &tx,
            &expected.request.session_id,
            &expected.request.intent_id,
        )?;
        let old = old.ok_or(Error::Denied("missing prepared model Process intent"))?;
        if &old != expected {
            return Err(Error::Conflict(
                "model Process intent changed before terminal receipt",
            ));
        }
        if old.owner_process_id.as_deref() != Some(incarnation.process_id.as_str())
            || old.owner_store_generation != Some(incarnation.store_generation)
        {
            return Err(Error::Conflict(
                "a restarted Process owner may not fabricate terminal OS effect receipt",
            ));
        }
        let fact = ModelProcessFact { state: next, ..old };
        append(&tx, owner, &fact, count)?;
        db(tx.commit())?;
        Ok(fact)
    }
    pub fn model_process_fact(
        &self,
        owner: &PrincipalId,
        session: &str,
        id: &str,
    ) -> Result<ModelProcessFact> {
        let conn = self.connection()?;
        if !principal_is_session_owner(&conn, session, owner)? {
            return Err(Error::Denied("model Process fact belongs to Session owner"));
        }
        let (fact, _) = latest_in(&conn, session, id)?;
        fact.ok_or(Error::Denied("model Process intent not found"))
    }
    pub fn model_process_inspect(
        &self,
        owner: &PrincipalId,
        session: &str,
        id: &str,
        epoch: u64,
        note: &str,
    ) -> Result<ModelProcessFact> {
        if note.trim().is_empty() || note.len() > 512 || note.chars().any(char::is_control) {
            return Err(Error::Denied(
                "model Process inspection requires printable bounded note",
            ));
        }
        let mut conn = self.connection()?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if !principal_is_session_owner(&tx, session, owner)? {
            return Err(Error::Denied(
                "model Process inspection belongs to Session owner",
            ));
        }
        workspace_writer::verify_writer_epoch_for_session(&tx, session, epoch)?;
        let (old, count) = latest_in(&tx, session, id)?;
        let old = old.ok_or(Error::Denied("model Process intent not found"))?;
        if !old.state.needs_inspection() {
            return Err(Error::Conflict("model Process receipt already terminal"));
        }
        let fact = ModelProcessFact {
            state: ModelProcessState::Inspected,
            note: Some(note.into()),
            ..old
        };
        append(&tx, owner, &fact, count)?;
        db(tx.commit())?;
        Ok(fact)
    }
}
