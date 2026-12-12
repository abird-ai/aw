//! Durable custody for same-Turn Agent steering boundaries.
//!
//! This is an immutable audit + encrypted SecretStore receipt, not another
//! mailbox or Agent journal. The authoritative TurnJournal records the actual
//! AuthoritySegment application; these facts only prove custody/admission and
//! prevent replay after ambiguous delivery.

use crate::{
    audit, branch_in, context, db, principal_is_session_owner, workspace_writer, Error,
    ParticipantInputAdmission, PrincipalId, Result, SecretStore, SessionParticipationAction,
    SessionStore,
};
use getrandom::fill;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

const ACTION: &str = "actor.authority_steer";
const MAX_EVENTS: usize = 4096;
const MAX_BODY: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthoritySteerState {
    Prepared,
    Accepted,
    Applied,
    Rejected,
    Unknown,
    Inspected,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthoritySteerRequest {
    pub request_id: String,
    pub session_id: String,
    pub branch_id: String,
    pub writer_epoch: u64,
    pub turn_id: u64,
    pub canonical_target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub participant: Option<ParticipantInputAdmission>,
}

impl AuthoritySteerRequest {
    /// Preparation does not reserve the running Turn for later acceptance.
    fn active_target_in(&self, c: &rusqlite::Connection) -> Result<crate::BranchInfo> {
        let branch = branch_in(c, &self.session_id, &self.branch_id)?;
        let turn = crate::turn_observation::running_turn_in(
            c,
            &self.session_id,
            &self.branch_id,
            branch.active_run.as_deref(),
        )?
        .ok_or(Error::Conflict(
            "AuthoritySteer requires an active durable Turn",
        ))?;
        if self.turn_id != turn {
            return Err(Error::Conflict(
                "AuthoritySteer targets a different active Turn",
            ));
        }
        let key = crate::agent_owner::AgentKey::new(&self.session_id, &self.branch_id);
        // A hold permits same-Turn input; closing forbids new custody and acceptance.
        if crate::agent_owner::lifecycle(c, key)?.0 != "open" {
            return Err(Error::Denied("Agent is closing or closed"));
        }
        if self.canonical_target
            != format!("{}/t:{turn}", crate::agent_owner::canonical_ref(c, key)?)
        {
            return Err(Error::Denied(
                "AuthoritySteer targets a different Agent Turn",
            ));
        }
        Ok(branch)
    }

    fn validate(&self) -> Result<()> {
        let valid = |value: &str, max: usize| {
            !value.is_empty()
                && value.len() <= max
                && value.is_ascii()
                && !value.chars().any(char::is_control)
        };
        if !valid(&self.request_id, 128)
            || !valid(&self.session_id, 128)
            || !valid(&self.branch_id, 128)
            || !valid(&self.canonical_target, 1024)
            || self.writer_epoch == 0
            || self.turn_id == 0
        {
            return Err(Error::Denied("invalid AuthoritySteer request"));
        }
        if let Some(participant) = &self.participant {
            participant.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthoritySteerFact {
    pub request: AuthoritySteerRequest,
    pub state: AuthoritySteerState,
    pub revision: u64,
    pub payload_sha256: String,
    /// Opaque encrypted write-once SecretStore item; never plaintext in audit.
    pub payload_ref: String,
    pub segment_ordinal: Option<u32>,
    pub segment_fingerprint: Option<[u8; 32]>,
    pub note: Option<String>,
}

pub struct ClaimedAuthoritySteer {
    pub fact: AuthoritySteerFact,
    pub payload: Zeroizing<String>,
}

fn hash_payload(payload: &[u8]) -> String {
    format!("{:x}", Sha256::digest(payload))
}

fn random_secret_ref(session: &str, request_id: &str) -> Result<String> {
    let mut entropy = [0u8; 32];
    fill(&mut entropy)
        .map_err(|_| Error::Storage("OS randomness unavailable for steer custody"))?;
    let mut hash = Sha256::new();
    hash.update(b"aw-authority-steer-secret-v1\0");
    hash.update(session.as_bytes());
    hash.update([0]);
    hash.update(request_id.as_bytes());
    hash.update(entropy);
    Ok(format!("sec_{:x}", hash.finalize()))
}

pub(crate) fn events(c: &rusqlite::Connection, session: &str) -> Result<Vec<AuthoritySteerFact>> {
    let mut query = db(c.prepare(
        "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2 ORDER BY seq LIMIT 4097",
    ))?;
    let rows = db(query.query_map(params![session, ACTION], |row| row.get::<_, String>(0)))?;
    let encoded = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
    if encoded.len() > MAX_EVENTS {
        return Err(Error::Limit("AuthoritySteer audit requires inspection"));
    }
    encoded
        .into_iter()
        .map(|value| crate::decode::<AuthoritySteerFact>(&value))
        .collect()
}

fn latest<'a>(
    events: &'a [AuthoritySteerFact],
    request_id: &str,
) -> Option<&'a AuthoritySteerFact> {
    events
        .iter()
        .rev()
        .find(|fact| fact.request.request_id == request_id)
}

fn writer(c: &rusqlite::Connection, owner: &PrincipalId, session: &str, epoch: u64) -> Result<()> {
    if !principal_is_session_owner(c, session, owner)? {
        return Err(Error::Denied(
            "AuthoritySteer requires the durable Session owner",
        ));
    }
    let status = workspace_writer::verify_writer_epoch_for_session(c, session, epoch)?;
    if status.state != "active" {
        return Err(Error::Denied("AuthoritySteer writer is no longer active"));
    }
    Ok(())
}

fn audit_fact(
    c: &rusqlite::Connection,
    owner: &PrincipalId,
    fact: &AuthoritySteerFact,
) -> Result<()> {
    audit(
        c,
        &fact.request.session_id,
        owner,
        ACTION,
        serde_json::to_value(fact)
            .map_err(|_| Error::Storage("cannot serialize AuthoritySteer fact"))?,
    )
}

fn accept_in(
    connection: &rusqlite::Connection,
    owner: &PrincipalId,
    prepared: &AuthoritySteerFact,
    segment: &aw_agent_core::AuthoritySegment,
) -> Result<AuthoritySteerFact> {
    segment.validate()?;
    if prepared.state != AuthoritySteerState::Prepared
        || prepared.segment_ordinal.is_some()
        || prepared.segment_fingerprint.is_some()
    {
        return Err(Error::Conflict(
            "AuthoritySteer accept requires exact Prepared fact",
        ));
    }
    if segment.boundary_id != prepared.request.request_id
        || !matches!(
            segment.boundary,
            aw_agent_core::AuthorityBoundaryKind::Steer
                | aw_agent_core::AuthorityBoundaryKind::Interrupt
        )
    {
        return Err(Error::Denied(
            "AuthoritySteer segment targets a different boundary",
        ));
    }
    if let Some(participant) = &prepared.request.participant {
        participant.require_current_in(
            connection,
            crate::agent_owner::AgentKey::new(
                &prepared.request.session_id,
                &prepared.request.branch_id,
            ),
            SessionParticipationAction::Control,
        )?;
        let expected = participant.authority_segment_evidence()?;
        if segment.evidence.as_deref() != Some(&expected) {
            return Err(Error::Denied(
                "staged AuthoritySegment differs from admitted participant Control evidence",
            ));
        }
    }
    writer(
        connection,
        owner,
        &prepared.request.session_id,
        prepared.request.writer_epoch,
    )?;
    let all = events(connection, &prepared.request.session_id)?;
    let current = latest(&all, &prepared.request.request_id)
        .ok_or(Error::Denied("AuthoritySteer fact disappeared"))?;
    if current != prepared {
        return Err(Error::Conflict("AuthoritySteer fact changed before accept"));
    }
    prepared.request.active_target_in(connection)?;
    let mut next = prepared.clone();
    next.state = AuthoritySteerState::Accepted;
    next.revision = next
        .revision
        .checked_add(1)
        .ok_or(Error::Limit("AuthoritySteer revision exhausted"))?;
    next.segment_ordinal = Some(segment.ordinal);
    next.segment_fingerprint = Some(segment.fingerprint);
    audit_fact(connection, owner, &next)?;
    Ok(next)
}

/// A participant Control segment must have been accepted by the existing
/// encrypted receipt owner before it can enter the original TurnJournal.
pub(crate) fn require_accepted_segment_in(
    c: &rusqlite::Connection,
    session: &str,
    branch: &str,
    turn: u64,
    segment: &aw_agent_core::AuthoritySegment,
) -> Result<()> {
    let all = events(c, session)?;
    let fact = latest(&all, &segment.boundary_id).ok_or(Error::Denied(
        "participant Control lacks its exact accepted receipt",
    ))?;
    if fact.state != AuthoritySteerState::Accepted
        || fact.request.branch_id != branch
        || fact.request.turn_id != turn
        || fact.segment_ordinal != Some(segment.ordinal)
        || fact.segment_fingerprint != Some(segment.fingerprint)
    {
        return Err(Error::Denied(
            "participant Control receipt differs from journal segment",
        ));
    }
    if let Some(participant) = &fact.request.participant {
        if segment.evidence.as_deref() != Some(&participant.authority_segment_evidence()?) {
            return Err(Error::Denied(
                "participant Control evidence differs from accepted receipt",
            ));
        }
    }
    Ok(())
}

impl SessionStore {
    pub fn authority_steer_prepare(
        &self,
        owner: &PrincipalId,
        request: AuthoritySteerRequest,
        payload: &str,
    ) -> Result<AuthoritySteerFact> {
        self.prepare_steer_bounded(owner, request, payload, MAX_EVENTS)
    }

    fn prepare_steer_bounded(
        &self,
        owner: &PrincipalId,
        request: AuthoritySteerRequest,
        payload: &str,
        audit_limit: usize,
    ) -> Result<AuthoritySteerFact> {
        request.validate()?;
        if payload.is_empty() || payload.len() > MAX_BODY || payload.contains('\0') {
            return Err(Error::Limit(
                "AuthoritySteer text must contain 1..65536 safe bytes",
            ));
        }
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(&tx, owner, &request.session_id, request.writer_epoch)?;
        let branch = request.active_target_in(&tx)?;
        if let Some(participant) = &request.participant {
            if participant.actor == *owner {
                return Err(Error::Denied(
                    "Session owner Control uses the owner authority path",
                ));
            }
            let key = crate::agent_owner::AgentKey::new(&request.session_id, &request.branch_id);
            participant.require_current_in(&tx, key, SessionParticipationAction::Control)?;
            context::authorize_node(&tx, &request.session_id, &branch.head, &participant.actor)?;
            context::authorize_model_context_with_source(
                &tx,
                &request.session_id,
                &branch,
                &participant.identity,
                SessionParticipationAction::Control,
                None,
                context::ModelContextScope::Admitted,
            )?;
        }
        let all = events(&tx, &request.session_id)?;
        // Count history once; reserve the longest remaining path for each live receipt.
        let mut needed = all.len() + 3; // new Prepared, Accepted, then Applied or Unknown
        for current in crate::current_facts(&all, |f| &f.request.request_id) {
            if current.request.request_id == request.request_id {
                return Err(Error::Conflict("AuthoritySteer request ID already used"));
            }
            needed += match current.state {
                AuthoritySteerState::Prepared => 2,
                AuthoritySteerState::Accepted => 1,
                AuthoritySteerState::Applied
                | AuthoritySteerState::Rejected
                | AuthoritySteerState::Unknown
                | AuthoritySteerState::Inspected => 0,
            };
        }
        if needed > audit_limit {
            return Err(Error::Limit(
                "AuthoritySteer audit reserves closure capacity",
            ));
        }
        // Open/write only after authorization and audit capacity checks, under the same writer.
        let vault = self.local_secret_store_in(&tx)?;
        let payload_ref = random_secret_ref(&request.session_id, &request.request_id)?;
        vault.put(&payload_ref, payload.as_bytes())?;
        let fact = AuthoritySteerFact {
            request,
            state: AuthoritySteerState::Prepared,
            revision: 1,
            payload_sha256: hash_payload(payload.as_bytes()),
            payload_ref,
            segment_ordinal: None,
            segment_fingerprint: None,
            note: None,
        };
        if let Err(error) = audit_fact(&tx, owner, &fact).and_then(|()| db(tx.commit())) {
            let _ = vault.delete(&fact.payload_ref);
            return Err(error);
        }
        Ok(fact)
    }

    pub fn authority_steer_fact(
        &self,
        owner: &PrincipalId,
        session: &str,
        request_id: &str,
    ) -> Result<AuthoritySteerFact> {
        let connection = self.connection()?;
        if !principal_is_session_owner(&connection, session, owner)? {
            return Err(Error::Denied(
                "AuthoritySteer fact belongs to Session owner",
            ));
        }
        let all = events(&connection, session)?;
        latest(&all, request_id)
            .cloned()
            .ok_or(Error::Denied("AuthoritySteer fact unavailable"))
    }

    pub fn authority_steer_accept(
        &self,
        owner: &PrincipalId,
        prepared: &AuthoritySteerFact,
        segment: &aw_agent_core::AuthoritySegment,
    ) -> Result<AuthoritySteerFact> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let next = accept_in(&tx, owner, prepared, segment)?;
        db(tx.commit())?;
        Ok(next)
    }

    pub(crate) fn authority_steer_accept_in(
        &self,
        connection: &rusqlite::Connection,
        owner: &PrincipalId,
        prepared: &AuthoritySteerFact,
        segment: &aw_agent_core::AuthoritySegment,
    ) -> Result<AuthoritySteerFact> {
        accept_in(connection, owner, prepared, segment)
    }

    pub fn authority_steer_reject_prepared(
        &self,
        owner: &PrincipalId,
        prepared: &AuthoritySteerFact,
        note: &str,
    ) -> Result<AuthoritySteerFact> {
        if prepared.state != AuthoritySteerState::Prepared
            || note.trim().is_empty()
            || note.len() > 1024
        {
            return Err(Error::Conflict(
                "AuthoritySteer rejection requires exact Prepared fact and note",
            ));
        }
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(
            &tx,
            owner,
            &prepared.request.session_id,
            prepared.request.writer_epoch,
        )?;
        let all = events(&tx, &prepared.request.session_id)?;
        let current = latest(&all, &prepared.request.request_id)
            .ok_or(Error::Denied("AuthoritySteer fact disappeared"))?;
        if current != prepared {
            return Err(Error::Conflict(
                "AuthoritySteer fact changed before rejection",
            ));
        }
        let mut next = prepared.clone();
        next.state = AuthoritySteerState::Rejected;
        next.revision = next
            .revision
            .checked_add(1)
            .ok_or(Error::Limit("AuthoritySteer revision exhausted"))?;
        next.note = Some(note.to_owned());
        audit_fact(&tx, owner, &next)?;
        db(tx.commit())?;
        let _ = self
            .existing_local_secret_store()?
            .delete(&prepared.payload_ref);
        Ok(next)
    }

    pub fn authority_steer_mark_unknown(
        &self,
        owner: &PrincipalId,
        fact: &AuthoritySteerFact,
        note: &str,
    ) -> Result<AuthoritySteerFact> {
        if note.trim().is_empty() || note.len() > 1024 {
            return Err(Error::Denied("AuthoritySteer unknown note is invalid"));
        }
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(
            &tx,
            owner,
            &fact.request.session_id,
            fact.request.writer_epoch,
        )?;
        let all = events(&tx, &fact.request.session_id)?;
        let current = latest(&all, &fact.request.request_id)
            .ok_or(Error::Denied("AuthoritySteer fact disappeared"))?;
        if current != fact
            || !matches!(
                fact.state,
                AuthoritySteerState::Prepared | AuthoritySteerState::Accepted
            )
        {
            return Err(Error::Conflict(
                "AuthoritySteer unknown requires exact unsettled fact",
            ));
        }
        let mut next = fact.clone();
        next.state = AuthoritySteerState::Unknown;
        next.revision = next
            .revision
            .checked_add(1)
            .ok_or(Error::Limit("AuthoritySteer revision exhausted"))?;
        next.note = Some(note.to_owned());
        audit_fact(&tx, owner, &next)?;
        db(tx.commit())?;
        Ok(next)
    }

    /// Close an accepted steer only if the original immutable TurnJournal
    /// actually contains the matching AuthoritySegment. This never replays the
    /// encrypted payload or infers application from Runtime memory.
    pub fn authority_steer_finalize_turn(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
        writer_epoch: u64,
        turn_id: u64,
    ) -> Result<()> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(&tx, owner, session, writer_epoch)?;
        let all = events(&tx, session)?;
        let accepted = crate::current_facts(&all, |fact| &fact.request.request_id)
            .filter(|fact| {
                fact.request.branch_id == branch
                    && fact.request.turn_id == turn_id
                    && fact.state == AuthoritySteerState::Accepted
            })
            .collect::<Vec<_>>();
        if accepted.is_empty() {
            db(tx.commit())?;
            return Ok(());
        }
        let run: Option<String> = db(tx
            .query_row(
                "SELECT id FROM runs WHERE session_id=?1 AND branch_id=?2 AND turn_id=?3
                 ORDER BY started_at DESC LIMIT 1",
                params![session, branch, turn_id],
                |row| row.get(0),
            )
            .optional())?;
        let run = run.ok_or(Error::Conflict(
            "AuthoritySteer finalize cannot find original Turn journal",
        ))?;
        let encoded = {
            let mut query = db(
                tx.prepare("SELECT payload FROM run_events WHERE run_id=?1 ORDER BY seq LIMIT 513")
            )?;
            let rows = db(query.query_map([&run], |row| row.get::<_, String>(0)))?;
            db(rows.collect::<rusqlite::Result<Vec<_>>>())?
        };
        if encoded.len() > 512 {
            return Err(Error::Limit(
                "AuthoritySteer journal inspection exceeds bound",
            ));
        }
        let journal = encoded
            .into_iter()
            .map(|value| crate::decode::<aw_agent_core::JournalEntry>(&value))
            .collect::<Result<Vec<_>>>()?;
        // Keep the original chronological order of Applied audit entries.
        for fact in accepted.into_iter().rev() {
            let applied = journal.iter().any(|entry| {
                matches!(
                    entry,
                    aw_agent_core::JournalEntry::AuthoritySegmentStarted { segment }
                        if Some(segment.ordinal) == fact.segment_ordinal
                            && Some(segment.fingerprint) == fact.segment_fingerprint
                            && segment.boundary_id == fact.request.request_id
                )
            });
            if !applied {
                return Err(Error::Conflict(
                    "accepted AuthoritySteer lacks matching TurnJournal segment",
                ));
            }
            let mut next = fact.clone();
            next.state = AuthoritySteerState::Applied;
            next.revision = next
                .revision
                .checked_add(1)
                .ok_or(Error::Limit("AuthoritySteer revision exhausted"))?;
            audit_fact(&tx, owner, &next)?;
        }
        db(tx.commit())?;
        Ok(())
    }

    pub fn authority_steer_payload(
        &self,
        owner: &PrincipalId,
        fact: &AuthoritySteerFact,
    ) -> Result<ClaimedAuthoritySteer> {
        if fact.state != AuthoritySteerState::Accepted {
            return Err(Error::Denied(
                "AuthoritySteer payload requires exact Accepted custody",
            ));
        }
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer(
            &tx,
            owner,
            &fact.request.session_id,
            fact.request.writer_epoch,
        )?;
        let all = events(&tx, &fact.request.session_id)?;
        if latest(&all, &fact.request.request_id) != Some(fact) {
            return Err(Error::Conflict("AuthoritySteer payload receipt changed"));
        }
        let bytes = self.existing_local_secret_store()?.get(&fact.payload_ref)?;
        if hash_payload(&bytes) != fact.payload_sha256 {
            return Err(Error::Denied(
                "AuthoritySteer encrypted payload hash changed",
            ));
        }
        db(tx.commit())?;
        let text = String::from_utf8(bytes.to_vec())
            .map_err(|_| Error::Denied("AuthoritySteer payload is not UTF-8"))?;
        Ok(ClaimedAuthoritySteer {
            fact: fact.clone(),
            payload: Zeroizing::new(text),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_binding::tests::{create, turn_start, PrivateTemp};
    use aw_agent_core::{AuthorityBoundaryKind, AuthoritySegment, TurnJournal};

    #[tokio::test]
    async fn closing_blocks_new_steer_custody_and_acceptance_not_settlement() -> Result<()> {
        let dir = PrivateTemp::new();
        let store = SessionStore::open(&dir.0)?;
        let actor = PrincipalId::new("local")?;
        let (session, branch, agent) = create(&store, &actor, &dir.0);
        let epoch = store
            .workspace_writer(&actor, None, &session.workspace_id)?
            .writer_epoch;
        let prepare = |id: &str| {
            store.authority_steer_prepare(
                &actor,
                AuthoritySteerRequest {
                    request_id: id.into(),
                    session_id: session.id.clone(),
                    branch_id: branch.id.clone(),
                    writer_epoch: epoch,
                    turn_id: 1,
                    canonical_target: format!("{agent}/t:1"),
                    participant: None,
                },
                "private update",
            )
        };
        assert!(matches!(
            prepare("idle"),
            Err(Error::Conflict(
                "AuthoritySteer requires an active durable Turn"
            ))
        ));
        assert!(!dir.0.join("secrets/master.key").exists());
        let (_, journal) = store.activate(&actor, &session.id, &branch.id)?;
        journal.begin(turn_start(&actor)).await?;
        store.host_agent_admission(&actor, &agent, &agent, crate::AgentAdmission::Held, None)?;
        let pending = prepare("pending")?;
        let accept = |fact: &AuthoritySteerFact| {
            store.authority_steer_accept(
                &actor,
                fact,
                &AuthoritySegment {
                    ordinal: 2,
                    boundary: AuthorityBoundaryKind::Steer,
                    boundary_id: fact.request.request_id.clone(),
                    fingerprint: [2; 32],
                    evidence: None,
                },
            )
        };
        let accepted = accept(&prepare("accepted")?)?;
        assert_eq!(
            store.agent_request_close(&actor, &agent, None)?.lifecycle,
            crate::AgentLifecycle::Closing
        );
        assert!(matches!(
            prepare("late"),
            Err(Error::Denied("Agent is closing or closed"))
        ));
        assert!(matches!(
            accept(&pending),
            Err(Error::Denied("Agent is closing or closed"))
        ));
        assert!(matches!(
            store.authority_steer_fact(&actor, &session.id, "late"),
            Err(Error::Denied("AuthoritySteer fact unavailable"))
        ));
        assert_eq!(
            store
                .authority_steer_reject_prepared(&actor, &pending, "not delivered")?
                .state,
            AuthoritySteerState::Rejected
        );
        assert_eq!(
            store
                .authority_steer_mark_unknown(&actor, &accepted, "delivery unconfirmed")?
                .state,
            AuthoritySteerState::Unknown
        );
        Ok(())
    }

    #[tokio::test]
    async fn overlapping_steers_keep_room_for_their_original_receipts() -> Result<()> {
        let dir = PrivateTemp::new();
        let store = SessionStore::open(&dir.0)?;
        let actor = PrincipalId::new("local")?;
        let (session, branch, agent) = create(&store, &actor, &dir.0);
        let epoch = store
            .workspace_writer(&actor, None, &session.workspace_id)?
            .writer_epoch;
        let (_, journal) = store.activate(&actor, &session.id, &branch.id)?;
        journal.begin(turn_start(&actor)).await?;
        let prepare = |id: &str| {
            store.prepare_steer_bounded(
                &actor,
                AuthoritySteerRequest {
                    request_id: id.into(),
                    session_id: session.id.clone(),
                    branch_id: branch.id.clone(),
                    writer_epoch: epoch,
                    turn_id: 1,
                    canonical_target: format!("{agent}/t:1"),
                    participant: None,
                },
                "private update",
                8,
            )
        };
        let accept = |fact: &AuthoritySteerFact, ordinal: u32| {
            store.authority_steer_accept(
                &actor,
                fact,
                &AuthoritySegment {
                    boundary_id: fact.request.request_id.clone(),
                    ordinal,
                    boundary: AuthorityBoundaryKind::Steer,
                    fingerprint: [ordinal as u8; 32],
                    evidence: None,
                },
            )
        };
        let a = prepare("a")?;
        let b = prepare("b")?;
        let full = |r| {
            assert!(matches!(
                r,
                Err(Error::Limit(
                    "AuthoritySteer audit reserves closure capacity"
                ))
            ))
        };
        full(prepare("c"));
        let a = accept(&a, 2)?;
        full(prepare("c"));
        store.authority_steer_reject_prepared(&actor, &b, "not staged")?;
        // Rejection used one of b's two slots. That leaves exactly three for c.
        let c = prepare("c")?;
        full(prepare("d"));
        let a = store.authority_steer_mark_unknown(&actor, &a, "delivery not confirmed")?;
        let c = accept(&c, 3)?;
        let c = store.authority_steer_mark_unknown(&actor, &c, "delivery not confirmed")?;
        let count = {
            let conn = store.connection()?;
            events(&conn, &session.id)?.len()
        };
        assert_eq!(count, 8);
        assert_eq!(store.authority_steer_fact(&actor, &session.id, "a")?, a);
        assert_eq!(store.authority_steer_fact(&actor, &session.id, "c")?, c);
        assert_eq!(
            (a.state, c.state),
            (AuthoritySteerState::Unknown, AuthoritySteerState::Unknown)
        );
        full(prepare("d"));
        assert!(matches!(
            prepare("a"),
            Err(Error::Conflict("AuthoritySteer request ID already used"))
        ));
        assert!(matches!(
            store.authority_steer_fact(&actor, &session.id, "d"),
            Err(Error::Denied("AuthoritySteer fact unavailable"))
        ));
        Ok(())
    }
}
