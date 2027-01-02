//! Durable custody for same-Turn Agent steering boundaries.
//!
//! This is an immutable audit + encrypted SecretStore receipt, not another
//! mailbox or Agent journal. The authoritative TurnJournal records the actual
//! AuthoritySegment application; these facts only prove custody/admission and
//! prevent replay after ambiguous delivery.

mod stale;

use crate::{
    audit, branch_in, context, db, principal_is_session_owner, retain_current_fact,
    workspace_writer, ActorAudit, Error, ParticipantInputAdmission, PrincipalId, Result,
    SecretStore, SessionParticipationAction, SessionStore,
};
use aw_agent_core::{AuthorityBoundaryKind, AuthoritySegment};
use getrandom::fill;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use zeroize::Zeroizing;

const ACTION: &str = "actor.authority_steer";
const MAX_EVENTS: usize = 4096;
const MAX_BODY: usize = 64 * 1024;
const AUDIT_LIMIT: &str = "AuthoritySteer audit requires inspection";
const AUDIT: ActorAudit = ActorAudit {
    action: ACTION,
    limit: MAX_EVENTS,
    overflow: AUDIT_LIMIT,
    invalid_data: "invalid AuthoritySteer audit data",
};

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
        let (turn, admitted_epoch) = crate::turn_observation::running_turn_with_epoch_in(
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
        workspace_writer::require_epoch(admitted_epoch, self.writer_epoch)?;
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

impl AuthoritySteerFact {
    pub(crate) fn matches_segment(&self, segment: &AuthoritySegment) -> Result<bool> {
        if segment.boundary == AuthorityBoundaryKind::Input
            || segment.boundary_id != self.request.request_id
            || self.segment_ordinal != Some(segment.ordinal)
            || self.segment_fingerprint != Some(segment.fingerprint)
        {
            return Ok(false);
        }
        let expected = self
            .request
            .participant
            .as_ref()
            .map(ParticipantInputAdmission::authority_segment_evidence)
            .transpose()?;
        Ok(segment.evidence.as_deref() == expected.as_ref())
    }
}

/// One immutable Run per (Session, Turn). The current writer authorizes
/// recovery; it never replaces the writer recorded on the Run or request.
struct SteeringProof {
    target: String,
    epoch: u64,
    receipts: aw_agent_core::journal::OriginalRunReceipts,
}

impl SteeringProof {
    fn load(
        c: &rusqlite::Connection,
        session: &str,
        branch: &str,
        turn: u64,
        require_terminal: bool,
    ) -> Result<Self> {
        let (run, epoch, running): (String, u64, bool) = db(c
            .query_row(
                "SELECT id,produced_from_writer_epoch,status='running' FROM runs
             WHERE session_id=?1 AND branch_id=?2 AND turn_id=?3",
                params![session, branch, turn],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional())?
        .ok_or(Error::Conflict(
            "AuthoritySteer cannot find original Turn journal",
        ))?;
        if require_terminal && running {
            return Err(Error::Conflict("AuthoritySteer Turn is still running"));
        }
        let agent = crate::agent_owner::AgentKey::new(session, branch);
        Ok(Self {
            target: format!("{}/t:{turn}", crate::agent_owner::canonical_ref(c, agent)?),
            epoch,
            receipts: crate::journal::original_run_receipts(c, &run)?,
        })
    }

    fn boundary(&self, fact: &AuthoritySteerFact) -> Result<Option<AuthorityBoundaryKind>> {
        if fact.request.writer_epoch != self.epoch || fact.request.canonical_target != self.target {
            return Ok(None);
        }
        // The journal requires consecutive, one-based ordinals.
        let Some(segment) = fact
            .segment_ordinal
            .and_then(|n| n.checked_sub(1))
            .and_then(|index| self.receipts.authority_segments.get(index as usize))
        else {
            return Ok(None);
        };
        Ok(fact.matches_segment(segment)?.then_some(segment.boundary))
    }
}

/// Model counts refer only to this exact segment, not the whole Turn.
/// A provider response does not establish that the control was answered.
#[derive(Debug, PartialEq, Eq)]
pub struct ControlProgress {
    pub status: crate::TurnStatus,
    pub attachment: crate::TurnAttachment,
    pub provider_dispatch_unknown: bool,
    pub boundary: Option<AuthorityBoundaryKind>,
    pub model_admissions: usize,
    pub model_starts: usize,
    pub not_dispatched: usize,
    pub responses: usize,
}

/// Custody and original Run evidence at one read cut. Never a new answer.
#[derive(Debug, PartialEq, Eq)]
pub struct ControlDelivery {
    pub state: AuthoritySteerState,
    pub progress: Option<ControlProgress>,
}

impl ControlDelivery {
    pub fn is_pending(&self) -> bool {
        matches!(
            self.state,
            AuthoritySteerState::Accepted | AuthoritySteerState::Applied
        ) && self
            .progress
            .as_ref()
            .is_some_and(|p| p.status == crate::TurnStatus::Running)
    }
}

impl crate::SessionHandle {
    /// The journal can witness a boundary before Applied is finalized. Neither
    /// a boundary nor a terminal Turn proves that a model answered this Input.
    pub fn control_progress(&self, fact: &AuthoritySteerFact) -> Result<Option<ControlProgress>> {
        let request = &fact.request;
        let branch = self.branch()?;
        let key = crate::agent_owner::AgentKey::new(self.session_id(), &branch.id);
        self.store().read_agent_snapshot(|tx| {
            if request.session_id != key.session
                || request.branch_id != key.branch
                || !principal_is_session_owner(tx, key.session, self.actor())?
            {
                return Err(Error::Denied("control belongs to another Agent or owner"));
            }
            crate::agent_owner::authorize_permission(
                tx,
                self.actor(),
                key,
                crate::AgentPermission::View,
            )?;
            if current(tx, key.session, &request.request_id)?.as_ref() != Some(fact) {
                return Err(Error::Conflict(
                    "control changed; inspect the current receipt",
                ));
            }
            progress_in(tx, self.actor(), key, fact)
        })
    }

    /// Follow the owner’s exact self-Add and Send. No worker, queue drive
    /// or current writer required to read the original evidence.
    pub fn control_delivery(
        &self,
        add: &str,
        send: &str,
        intent: &crate::AgentInputIntent,
    ) -> Result<ControlDelivery> {
        let branch = self.branch()?;
        let key = crate::agent_owner::AgentKey::new(self.session_id(), &branch.id);
        self.store()
            .read_agent_snapshot(|tx| control_delivery_in(tx, self.actor(), key, add, send, intent))
    }
}

pub(crate) fn control_delivery_in(
    tx: &rusqlite::Connection,
    actor: &PrincipalId,
    key: crate::agent_owner::AgentKey<'_>,
    add: &str,
    send: &str,
    intent: &crate::AgentInputIntent,
) -> Result<ControlDelivery> {
    use crate::agent_input_plan::StoredIntent;
    let (turn, expected) = intent.control_target()?;
    if !principal_is_session_owner(tx, key.session, actor)? {
        return Err(Error::Denied("expected the original Session owner"));
    }
    crate::agent_owner::authorize_permission(tx, actor, key, crate::AgentPermission::View)?;
    let (_, id) = crate::host_operation::HostInputOperation::self_control_in(
        tx, actor, key, add, send, intent,
    )?;
    let fact =
        current(tx, key.session, &id)?.ok_or(Error::Conflict("control receipt unavailable"))?;
    let request = &fact.request;
    request.validate()?;
    if request.session_id != key.session
        || request.branch_id != key.branch
        || request.turn_id != turn
        || request.participant.is_some()
        || request.canonical_target
            != format!("{}/t:{turn}", crate::agent_owner::canonical_ref(tx, key)?)
    {
        return Err(Error::Conflict("control belongs to a different Turn"));
    }
    let progress = progress_in(tx, actor, key, &fact)?;
    if progress
        .as_ref()
        .and_then(|p| p.boundary)
        .is_some_and(|kind| kind != expected)
    {
        return Err(Error::Conflict(
            "control boundary differs from published intent",
        ));
    }
    Ok(ControlDelivery {
        state: fact.state,
        progress,
    })
}

fn progress_in(
    tx: &rusqlite::Connection,
    actor: &PrincipalId,
    key: crate::agent_owner::AgentKey<'_>,
    fact: &AuthoritySteerFact,
) -> Result<Option<ControlProgress>> {
    let request = &fact.request;
    let Some(run) = crate::turn_observation::metadata_for_view_in(tx, actor, key, request.turn_id)?
    else {
        return Ok(None);
    };
    let mut progress = ControlProgress {
        status: run.status,
        attachment: run.attachment,
        provider_dispatch_unknown: run.provider_dispatch_unknown,
        boundary: None,
        model_admissions: 0,
        model_starts: 0,
        not_dispatched: 0,
        responses: 0,
    };
    if matches!(
        fact.state,
        AuthoritySteerState::Accepted | AuthoritySteerState::Applied
    ) {
        let proof = SteeringProof::load(tx, key.session, key.branch, request.turn_id, false)?;
        progress.boundary = proof.boundary(fact)?;
        if progress.boundary.is_some() {
            let admitted = |a: &aw_agent_core::ModelInvocationAdmission| {
                Some(a.authority_segment) == fact.segment_ordinal
                    && Some(a.authority_fingerprint) == fact.segment_fingerprint
            };
            let receipts = &proof.receipts;
            progress.model_admissions =
                receipts.admissions.values().filter(|a| admitted(a)).count();
            for call in &receipts.invocations {
                let Some(a) = receipts
                    .admissions
                    .get(&call.ordinal)
                    .filter(|a| admitted(a))
                else {
                    continue;
                };
                if a.identity != call.identity || a.tool_declarations != call.tool_declarations {
                    return Err(Error::Storage(
                        "control invocation differs from its admission",
                    ));
                }
                progress.model_starts += 1;
                match call.outcome.as_str() {
                    "not_dispatched" => progress.not_dispatched += 1,
                    "response_received" => progress.responses += 1,
                    _ => (),
                }
            }
        }
    }
    Ok(Some(progress))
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

fn scan_events(
    c: &rusqlite::Connection,
    session: &str,
    mut visit: impl FnMut(usize, AuthoritySteerFact),
) -> Result<usize> {
    AUDIT.scan_indexed(c, session, |position, fact| {
        visit(position, fact);
        Ok(())
    })
}

#[cfg(test)]
pub(crate) fn events(c: &rusqlite::Connection, session: &str) -> Result<Vec<AuthoritySteerFact>> {
    let mut facts = Vec::new();
    scan_events(c, session, |_, fact| facts.push(fact))?;
    Ok(facts)
}

fn current(
    c: &rusqlite::Connection,
    session: &str,
    request_id: &str,
) -> Result<Option<AuthoritySteerFact>> {
    let mut current = None;
    scan_events(c, session, |_, fact| {
        if fact.request.request_id == request_id {
            current = Some(fact);
        }
    })?;
    Ok(current)
}

pub(crate) fn current_for_segments_in(
    c: &rusqlite::Connection,
    session: &str,
    segments: &[&AuthoritySegment],
) -> Result<BTreeMap<String, AuthoritySteerFact>> {
    let ids: BTreeSet<_> = segments
        .iter()
        .map(|segment| segment.boundary_id.as_str())
        .collect();
    matching_facts_in(c, session, |f| ids.contains(f.request.request_id.as_str()))
}

pub(crate) fn current_for_turn_in(
    c: &rusqlite::Connection,
    session: &str,
    turn: u64,
) -> Result<BTreeMap<String, AuthoritySteerFact>> {
    matching_facts_in(c, session, |f| f.request.turn_id == turn)
}

fn matching_facts_in(
    c: &rusqlite::Connection,
    session: &str,
    matches: impl Fn(&AuthoritySteerFact) -> bool,
) -> Result<BTreeMap<String, AuthoritySteerFact>> {
    let mut current = BTreeMap::new();
    scan_events(c, session, |_, fact| {
        if matches(&fact) {
            current.insert(fact.request.request_id.clone(), fact);
        }
    })?;
    Ok(current)
}

/// An accepted update can outlive the Input that carried its Turn. Only
/// the original disposition paths may close custody. Unknown remains an
/// immutable uncertainty, never evidence of a successful delivery.
pub(crate) fn require_close_boundary_in(
    c: &rusqlite::Connection,
    agent: crate::agent_owner::AgentKey<'_>,
) -> Result<()> {
    let mut outstanding = BTreeSet::new();
    scan_events(c, agent.session, |_, fact| {
        let id = fact.request.request_id;
        if fact.request.branch_id == agent.branch
            && matches!(
                fact.state,
                AuthoritySteerState::Prepared | AuthoritySteerState::Accepted
            )
        {
            outstanding.insert(id);
        } else {
            outstanding.remove(&id);
        }
    })?;
    if !outstanding.is_empty() {
        return Err(Error::Conflict(
            "Agent still has outstanding steering custody",
        ));
    }
    Ok(())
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

pub(crate) fn require_prepared_in(
    connection: &rusqlite::Connection,
    prepared: &AuthoritySteerFact,
) -> Result<()> {
    let current = current(
        connection,
        &prepared.request.session_id,
        &prepared.request.request_id,
    )?
    .ok_or(Error::Denied("AuthoritySteer fact disappeared"))?;
    if prepared.state != AuthoritySteerState::Prepared || &current != prepared {
        return Err(Error::Conflict("AuthoritySteer preparation changed"));
    }
    Ok(())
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
        || segment.ordinal < 2
        || segment.boundary == AuthorityBoundaryKind::Input
        || segment.evidence.is_some() != prepared.request.participant.is_some()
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
    require_prepared_in(connection, prepared)?;
    let branch = prepared.request.active_target_in(connection)?;
    let run = branch
        .active_run
        .as_deref()
        .ok_or(Error::Conflict("AuthoritySteer lost its active Run"))?;
    if crate::journal::latest_segment_in(connection, run)?
        .is_some_and(|prior| prior.ordinal >= segment.ordinal)
    {
        return Err(Error::Conflict(
            "AuthoritySteer segment ordinal already journaled",
        ));
    }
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

/// Staged and participant controls require durable acceptance before
/// journal admission. A provisional Runtime update is not sufficient.
pub(crate) fn require_accepted_segment_in(
    c: &rusqlite::Connection,
    session: &str,
    branch: &str,
    turn: u64,
    admitted_epoch: u64,
    segment: &AuthoritySegment,
) -> Result<()> {
    let Some(fact) = current(c, session, &segment.boundary_id)? else {
        if segment.evidence.is_some() {
            return Err(Error::Denied(
                "participant Control lacks its exact accepted receipt",
            ));
        }
        // Direct, same-actor native segments predate staged Input custody.
        return Ok(());
    };
    if fact.state != AuthoritySteerState::Accepted
        || fact.request.session_id != session
        || fact.request.branch_id != branch
        || fact.request.turn_id != turn
        || fact.request.writer_epoch != admitted_epoch
        || !fact.matches_segment(segment)?
    {
        return Err(Error::Denied(
            "steering receipt differs from journal segment",
        ));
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
        self.authority_steer_prepare_checked(owner, request, payload, |_| Ok(()))
    }

    pub(crate) fn authority_steer_prepare_checked(
        &self,
        owner: &PrincipalId,
        request: AuthoritySteerRequest,
        payload: &str,
        check: impl FnOnce(&rusqlite::Connection) -> Result<()>,
    ) -> Result<AuthoritySteerFact> {
        self.prepare_steer_bounded(owner, request, payload, MAX_EVENTS, check)
    }

    fn prepare_steer_bounded(
        &self,
        owner: &PrincipalId,
        request: AuthoritySteerRequest,
        payload: &str,
        audit_limit: usize,
        check: impl FnOnce(&rusqlite::Connection) -> Result<()>,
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
        check(&tx)?;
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
        // Count history once; reserve the longest remaining path for each live receipt.
        let mut remaining = BTreeMap::new();
        let mut request_used = false;
        let count = scan_events(&tx, &request.session_id, |_, fact| {
            let id = fact.request.request_id;
            request_used |= id == request.request_id;
            match fact.state {
                AuthoritySteerState::Prepared => {
                    remaining.insert(id, 2usize);
                }
                AuthoritySteerState::Accepted => {
                    remaining.insert(id, 1);
                }
                AuthoritySteerState::Applied
                | AuthoritySteerState::Rejected
                | AuthoritySteerState::Unknown
                | AuthoritySteerState::Inspected => {
                    remaining.remove(&id);
                }
            }
        })?;
        if request_used {
            return Err(Error::Conflict("AuthoritySteer request ID already used"));
        }
        // New Prepared, Accepted, then Applied or Unknown.
        let needed = count + 3 + remaining.into_values().sum::<usize>();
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
        current(&connection, session, request_id)?
            .ok_or(Error::Denied("AuthoritySteer fact unavailable"))
    }

    /// Recover a participant submission without publishing another Runtime
    /// update. The receipt alone cannot distinguish steer from interrupt.
    pub fn participant_control_replay(
        &self,
        owner: &PrincipalId,
        request: &AuthoritySteerRequest,
        boundary: AuthorityBoundaryKind,
        text: &str,
    ) -> Result<Option<AuthoritySteerFact>> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        if request.participant.is_none()
            || text.len() > MAX_BODY
            || !principal_is_session_owner(&tx, &request.session_id, owner)?
        {
            return Err(Error::Denied("invalid participant Control replay or owner"));
        }
        let Some(existing) = current(&tx, &request.session_id, &request.request_id)? else {
            return Ok(None);
        };
        let original = &existing.request;
        if original.session_id != request.session_id
            || original.branch_id != request.branch_id
            || original.turn_id != request.turn_id
            || original.canonical_target != request.canonical_target
            || original.participant != request.participant
            || existing.payload_sha256 != hash_payload(text.as_bytes())
        {
            return Err(Error::Denied(
                "participant Control replay identity reused with changed semantics",
            ));
        }
        if !matches!(
            existing.state,
            AuthoritySteerState::Accepted | AuthoritySteerState::Applied
        ) {
            return Err(Error::Conflict(
                "participant Control already recorded; inspect, do not replay",
            ));
        }
        let proof = SteeringProof::load(
            &tx,
            &original.session_id,
            &original.branch_id,
            original.turn_id,
            false,
        )?;
        match proof.boundary(&existing)? {
            Some(kind) if kind == boundary => Ok(Some(existing)),
            Some(_) => Err(Error::Denied("participant Control boundary changed")),
            None => Err(Error::Conflict(
                "participant Control boundary unconfirmed; inspect, do not replay",
            )),
        }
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
        require_prepared_in(&tx, prepared)?;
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
        let current = current(&tx, &fact.request.session_id, &fact.request.request_id)?
            .ok_or(Error::Denied("AuthoritySteer fact disappeared"))?;
        if &current != fact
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
    /// Proven applications commit even if a sibling lacks evidence. Inspect
    /// that original receipt after a conflict; do not repeat the Send.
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
        let mut accepted = BTreeMap::new();
        let count = scan_events(&tx, session, |position, fact| {
            retain_current_fact(
                &mut accepted,
                (position, fact),
                |(_, fact)| &fact.request.request_id,
                |(_, fact)| {
                    fact.request.session_id == session
                        && fact.request.branch_id == branch
                        && fact.request.turn_id == turn_id
                        && fact.state == AuthoritySteerState::Accepted
                },
            );
        })?;
        if accepted.is_empty() {
            db(tx.commit())?;
            return Ok(());
        }
        // Every Accepted receipt reserves one terminal record. Don't
        // overflow an already overcommitted historical audit.
        if count + accepted.len() > MAX_EVENTS {
            return Err(Error::Limit(AUDIT_LIMIT));
        }
        let proof = SteeringProof::load(&tx, session, branch, turn_id, true)?;
        let mut unmatched = false;
        // Keep the original chronological order of Applied audit entries.
        let mut ordered: Vec<_> = accepted.into_values().collect();
        ordered.sort_unstable_by_key(|(position, _)| *position);
        for (_, mut next) in ordered {
            if proof.boundary(&next)?.is_none() {
                unmatched = true;
                continue;
            }
            next.state = AuthoritySteerState::Applied;
            next.revision = next
                .revision
                .checked_add(1)
                .ok_or(Error::Limit("AuthoritySteer revision exhausted"))?;
            audit_fact(&tx, owner, &next)?;
        }
        db(tx.commit())?;
        if unmatched {
            return Err(Error::Conflict(
                "accepted AuthoritySteer lacks matching TurnJournal segment",
            ));
        }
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
        if current(&tx, &fact.request.session_id, &fact.request.request_id)?.as_ref() != Some(fact)
        {
            return Err(Error::Conflict("AuthoritySteer payload receipt changed"));
        }
        let payload = self.read_steer_text(fact)?;
        db(tx.commit())?;
        Ok(ClaimedAuthoritySteer {
            fact: fact.clone(),
            payload,
        })
    }

    // Call only under the writer after verifying current Accepted custody.
    fn read_steer_text(&self, fact: &AuthoritySteerFact) -> Result<Zeroizing<String>> {
        let bytes = self.existing_local_secret_store()?.get(&fact.payload_ref)?;
        if hash_payload(&bytes) != fact.payload_sha256 {
            return Err(Error::Denied(
                "AuthoritySteer encrypted payload hash changed",
            ));
        }
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| Error::Denied("AuthoritySteer payload is not UTF-8"))?;
        Ok(Zeroizing::new(text.to_owned()))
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
        journal.begin(turn_start(&actor).into()).await?;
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
        journal.begin(turn_start(&actor).into()).await?;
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
                |_| Ok(()),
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
        {
            let conn = store.connection()?;
            audit(
                &conn,
                &session.id,
                &actor,
                ACTION,
                serde_json::json!({"request": {"request_id": "d"}}),
            )?;
        }
        assert!(matches!(
            store.authority_steer_fact(&actor, &session.id, "a"),
            Err(Error::Storage("invalid or unsupported stored record"))
        ));
        Ok(())
    }
}
