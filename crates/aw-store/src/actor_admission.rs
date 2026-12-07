//! AW-P6-9A. Immutable, writer-CAS-fenced Input admissions over existing
//! SQLite v33 audit facts. Nothing here persists replayable message text or
//! claims an acknowledged input was a provider/tool/OS effect receipt.
//! This is a host-only fact API; authentication is the existing SessionStore.
use crate::{
    agent_owner, audit_with_security_metadata, branch_in, db, principal_is_session_owner,
    session_in, workspace_writer, SessionStore,
};
use aw_agent_core::{AuthoritySegmentEvidence, Error, InvocationIdentity, PrincipalId, Result};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

pub(super) const ACTION: &str = "actor.input";
const MAX_ADMISSIONS_PER_SESSION: i64 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputAdmissionState {
    Prepared,
    Accepted,
    Dispatching,
    Settled,
    Rejected,
    Unknown,
    Inspected,
}
impl InputAdmissionState {
    pub fn needs_inspection(self) -> bool {
        matches!(
            self,
            Self::Prepared | Self::Accepted | Self::Dispatching | Self::Unknown
        )
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParticipantInputAdmission {
    pub actor: PrincipalId,
    pub identity: InvocationIdentity,
    pub membership_epoch: u64,
    pub audience_epoch: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_generation: Option<[u8; 32]>,
    pub causal_root: String,
    pub payer_ref: String,
    pub provider_model_ceiling_ref: String,
    pub tool_envelope_ref: String,
    pub disclosure_projection_ref: String,
    pub context_fingerprint: [u8; 32],
}

impl ParticipantInputAdmission {
    pub fn authority_segment_evidence(&self) -> Result<AuthoritySegmentEvidence> {
        self.validate()?;
        Ok(AuthoritySegmentEvidence {
            actor: self.actor.clone(),
            identity: Some(self.identity.clone()),
            payer_ref: self.payer_ref.clone(),
            causal_root: self.causal_root.clone(),
            membership_epoch: self.membership_epoch,
            audience_epoch: self.audience_epoch,
            access_generation: self.access_generation,
            provider_model_ceiling_ref: self.provider_model_ceiling_ref.clone(),
            tool_envelope_ref: self.tool_envelope_ref.clone(),
            disclosure_projection_ref: self.disclosure_projection_ref.clone(),
            context_fingerprint: self.context_fingerprint,
        })
    }

    pub(crate) fn require_current_in(
        &self,
        c: &rusqlite::Connection,
        agent: agent_owner::AgentKey<'_>,
        action: crate::SessionParticipationAction,
    ) -> Result<()> {
        self.validate()?;
        crate::session_participation::require_execution_in(
            c,
            &self.actor,
            agent,
            action,
            self.membership_epoch,
            self.audience_epoch,
            self.access_generation,
        )
    }

    pub fn validate(&self) -> Result<()> {
        let bounded = |value: &str, max: usize| {
            !value.is_empty()
                && value.len() <= max
                && value.is_ascii()
                && !value.chars().any(char::is_control)
        };
        if self.identity.actor != self.actor
            || self.membership_epoch == 0
            || self.audience_epoch == 0
            || self.access_generation == Some([0; 32])
            || !bounded(&self.causal_root, 256)
            || !bounded(&self.payer_ref, 256)
            || !bounded(&self.provider_model_ceiling_ref, 512)
            || !bounded(&self.tool_envelope_ref, 512)
            || !bounded(&self.disclosure_projection_ref, 512)
            || self.context_fingerprint == [0; 32]
            || AuthoritySegmentEvidence::payer_ref(&self.identity)? != self.payer_ref
            || AuthoritySegmentEvidence::provider_model_ceiling_ref(&self.identity)?
                != self.provider_model_ceiling_ref
        {
            return Err(Error::Denied(
                "invalid immutable participant Input admission",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorInputAdmission {
    pub request_id: String,
    pub session_id: String,
    pub branch_id: String,
    pub branch_head: String,
    pub branch_revision: u64,
    pub writer_epoch: u64,
    pub turn_id: u64,
    pub sender: String,
    pub target: String,
    pub message_id: u64,
    pub payload_sha256: String,
    pub priority: i8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub participant: Option<ParticipantInputAdmission>,
}
impl ActorInputAdmission {
    pub fn validate(&self) -> Result<()> {
        let simple = |s: &str, max: usize| {
            !s.is_empty()
                && s.len() <= max
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_:-.@".contains(&c))
        };
        if !simple(&self.request_id, 128)
            || !simple(&self.session_id, 128)
            || !simple(&self.branch_id, 128)
            || !simple(&self.branch_head, 128)
            || !simple(&self.sender, 128)
            || !simple(&self.target, 128)
            || self.writer_epoch == 0
            || self.turn_id == 0
            || self.message_id == 0
            || !(-20..=19).contains(&self.priority)
            || self.payload_sha256.len() != 64
            || !self.payload_sha256.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(Error::Denied("invalid immutable Actor Input admission"));
        }
        if let Some(participant) = &self.participant {
            participant.validate()?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorInputFact {
    pub admission: ActorInputAdmission,
    pub state: InputAdmissionState,
    /// Exact peer funding binding, never a reservation or execution grant.
    /// Read the prepare-only spelling; those older readers must refuse new funded facts.
    #[serde(
        default,
        rename = "issuer_funding_v1",
        alias = "sponsorship",
        skip_serializing_if = "Option::is_none"
    )]
    pub sponsorship: Option<Box<crate::sponsored_fork::InputBinding>>,
    /// Deliberately not the tool-result state. Only factual Run journal
    /// completion can cause Settled; Unknown requires explicit inspection.
    pub note: Option<String>,
}

pub(crate) fn events(c: &rusqlite::Connection, session: &str) -> Result<Vec<ActorInputFact>> {
    let mut query = db(c.prepare(
        "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2
         ORDER BY seq ASC LIMIT 32769",
    ))?;
    let list = db(query.query_map(params![session, ACTION], |row| row.get::<_, String>(0)))?;
    let encoded = db(list.collect::<rusqlite::Result<Vec<_>>>())?;
    if encoded.len() > 32768 {
        return Err(Error::Limit("Actor Input admission ledger requires review"));
    }
    encoded
        .into_iter()
        .map(|s| crate::decode::<ActorInputFact>(&s))
        .collect()
}
fn current(events: &[ActorInputFact], request_id: &str) -> Option<ActorInputFact> {
    events
        .iter()
        .rev()
        .find(|event| event.admission.request_id == request_id)
        .cloned()
}
fn writer_guard(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    admission: &ActorInputAdmission,
    require_branch_anchor: bool,
) -> Result<()> {
    if !principal_is_session_owner(c, &admission.session_id, actor)? {
        return Err(Error::Denied(
            "only the durable Session owner may admit Actor Input",
        ));
    }
    let writer = workspace_writer::verify_writer_epoch_for_session(
        c,
        &admission.session_id,
        admission.writer_epoch,
    )?;
    if writer.state != "active" {
        return Err(Error::Denied("Workspace owner writer no longer active"));
    }
    let session = session_in(c, &admission.session_id)?;
    let branch = branch_in(c, &admission.session_id, &admission.branch_id)?;
    if branch.id != admission.branch_id || session.id != admission.session_id {
        return Err(Error::Denied("Actor Input branch/Session identity differs"));
    }
    if require_branch_anchor
        && (branch.revision != admission.branch_revision
            || branch.head != admission.branch_head
            || branch.active_run.is_some()
            || session.next_turn != admission.turn_id)
    {
        return Err(Error::Conflict(
            "Actor Input Session/branch/Turn CAS changed",
        ));
    }
    if require_branch_anchor {
        if let Some(participant) = &admission.participant {
            if participant.actor == *actor {
                return Err(Error::Denied(
                    "owner Input must use the legacy owner admission path",
                ));
            }
            participant.require_current_in(
                c,
                agent_owner::AgentKey::new(&admission.session_id, &admission.branch_id),
                crate::SessionParticipationAction::Submit,
            )?;
            crate::context::authorize_node(
                c,
                &admission.session_id,
                &branch.head,
                &participant.actor,
            )?;
            crate::context::authorize_model_context(
                c,
                &admission.session_id,
                &branch,
                &participant.identity,
            )?;
        }
    }
    Ok(())
}
/// Exact original owner Input at a Run's admission anchor. A current
/// Dispatching fact is required at Turn begin; later source effects and
/// recovery can use the immutable original Dispatching transition.
#[allow(clippy::too_many_arguments)]
pub(crate) fn source_dispatch_in(
    c: &rusqlite::Connection,
    session: &str,
    branch: &str,
    head: &str,
    revision: u64,
    turn: u64,
    writer_epoch: u64,
    prompt: &str,
    require_current: bool,
) -> Result<ActorInputAdmission> {
    dispatch_in(
        c,
        session,
        branch,
        head,
        revision,
        turn,
        writer_epoch,
        prompt,
        require_current,
        None,
    )
}

/// The participant Run begins only from the original currently Dispatching
/// Input, not from an owner-selected provider identity or current ACL alone.
#[allow(clippy::too_many_arguments)]
pub(crate) fn participant_dispatch_in(
    c: &rusqlite::Connection,
    session: &str,
    branch: &str,
    head: &str,
    revision: u64,
    turn: u64,
    writer_epoch: u64,
    prompt: &str,
    identity: &InvocationIdentity,
) -> Result<ActorInputAdmission> {
    let admission = dispatch_in(
        c,
        session,
        branch,
        head,
        revision,
        turn,
        writer_epoch,
        prompt,
        true,
        Some(identity),
    )?;
    admission
        .participant
        .as_ref()
        .ok_or(Error::Denied("participant dispatch evidence missing"))?
        .require_current_in(
            c,
            agent_owner::AgentKey::new(session, branch),
            crate::SessionParticipationAction::Submit,
        )?;
    Ok(admission)
}

#[allow(clippy::too_many_arguments)]
fn dispatch_in(
    c: &rusqlite::Connection,
    session: &str,
    branch: &str,
    head: &str,
    revision: u64,
    turn: u64,
    writer_epoch: u64,
    prompt: &str,
    require_current: bool,
    participant: Option<&InvocationIdentity>,
) -> Result<ActorInputAdmission> {
    use sha2::{Digest, Sha256};
    let digest = format!("{:x}", Sha256::digest(prompt.as_bytes()));
    let all = events(c, session)?;
    let matches = |fact: &&ActorInputFact| {
        fact.state == InputAdmissionState::Dispatching
            && fact.admission.branch_id == branch
            && fact.admission.branch_head == head
            && fact.admission.branch_revision == revision
            && fact.admission.writer_epoch == writer_epoch
            && fact.admission.turn_id == turn
            && fact.admission.payload_sha256 == digest
            && match (participant, &fact.admission.participant) {
                (None, None) => true,
                (Some(identity), Some(evidence)) => identity == &evidence.identity,
                _ => false,
            }
    };
    let mut matched = all.iter().filter(matches);
    let fact = matched
        .next()
        .ok_or(Error::Denied(if participant.is_some() {
            "participant Turn requires its exact original Actor Input dispatch"
        } else {
            "source Turn requires its exact original Actor Input dispatch"
        }))?;
    if matched.next().is_some()
        || (require_current
            && all
                .iter()
                .rev()
                .find(|later| later.admission.request_id == fact.admission.request_id)
                .is_none_or(|latest| latest.state != InputAdmissionState::Dispatching))
    {
        return Err(Error::Denied(
            "Actor Input dispatch is ambiguous or no longer current",
        ));
    }
    Ok(fact.admission.clone())
}

/// Retire exactly the original dispatched Input after its Run has
/// been independently reconciled in the enclosing owner transaction.
pub(crate) fn inspect_recovered_in(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    admission: &ActorInputAdmission,
    note: &str,
) -> Result<(InputAdmissionState, bool)> {
    writer_guard(c, actor, admission, false)?;
    let old = current(&events(c, &admission.session_id)?, &admission.request_id)
        .ok_or(Error::Denied("original recovered Input unavailable"))?;
    if old.admission != *admission {
        return Err(Error::Conflict("recovered Input identity changed"));
    }
    match old.state {
        InputAdmissionState::Dispatching | InputAdmissionState::Unknown => {
            inspect_fact_in(c, actor, old, note)?;
            Ok((InputAdmissionState::Inspected, true))
        }
        InputAdmissionState::Inspected | InputAdmissionState::Settled => Ok((old.state, false)),
        _ => Err(Error::Denied(
            "recovered Run has no original dispatched Input custody",
        )),
    }
}

fn inspect_fact_in(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    old: ActorInputFact,
    note: &str,
) -> Result<ActorInputFact> {
    let result = ActorInputFact {
        state: InputAdmissionState::Inspected,
        note: Some(note.to_owned()),
        ..old
    };
    append(c, actor, &result)?;
    Ok(result)
}

fn append(c: &rusqlite::Connection, actor: &PrincipalId, fact: &ActorInputFact) -> Result<()> {
    // Budget and lease locators belong to the original owner's Input, not the security feed.
    let summary = fact
        .sponsorship
        .as_ref()
        .map(|_| serde_json::json!({"state":fact.state}));
    audit_with_security_metadata(
        c,
        &fact.admission.session_id,
        actor,
        ACTION,
        serde_json::to_value(fact)
            .map_err(|_| Error::Storage("cannot serialize Actor Input fact"))?,
        summary,
    )
}
impl SessionStore {
    /// Preclaim check before consuming the original in-memory Input. The
    /// durable Dispatching transition repeats it inside the writer fence.
    pub fn revalidate_participant_input(&self, admission: &ActorInputAdmission) -> Result<()> {
        let participant = admission.participant.as_ref().ok_or(Error::Denied(
            "participant Input requires original admission evidence",
        ))?;
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        participant.require_current_in(
            &tx,
            agent_owner::AgentKey::new(&admission.session_id, &admission.branch_id),
            crate::SessionParticipationAction::Submit,
        )?;
        db(tx.commit())
    }

    /// Existing SQLite owner-and-epoch test exposed as a host-only fence:
    /// every model/tool boundary must consult THIS current Workspace writer.
    pub fn actor_input_writer_fence(
        &self,
        actor: &PrincipalId,
        session: &str,
        expected_epoch: u64,
    ) -> Result<()> {
        let c = self.connection()?;
        if !principal_is_session_owner(&c, session, actor)? {
            return Err(Error::Denied("Actor controller is not the Session owner"));
        }
        workspace_writer::verify_writer_epoch_for_session(&c, session, expected_epoch)?;
        Ok(())
    }
    /// Durable *proposal*, not accepted queue state. The sole owner validates
    /// the exact existing SQLite writer epoch + branch head/revision + Turn.
    /// Duplicate IDs cannot revive even after a crash or process restart.
    pub fn actor_input_prepare(
        &self,
        actor: &PrincipalId,
        admission: ActorInputAdmission,
    ) -> Result<ActorInputFact> {
        self.actor_input_prepare_in(actor, admission, None, None)
    }

    pub fn actor_input_prepare_with_source(
        &self,
        source: &crate::SandboxExecution,
        admission: ActorInputAdmission,
    ) -> Result<ActorInputFact> {
        self.actor_input_prepare_in(source.actor(), admission, Some(source), None)
    }

    pub(crate) fn actor_input_prepare_in(
        &self,
        actor: &PrincipalId,
        admission: ActorInputAdmission,
        source: Option<&crate::SandboxExecution>,
        funding: Option<&crate::sponsored_fork::SourceProposal<'_>>,
    ) -> Result<ActorInputFact> {
        admission.validate()?;
        if source.is_some_and(|source| {
            admission.participant.is_some()
                || admission.writer_epoch != source.writer_epoch()
                || admission.session_id != source.agent().session_id()
                || admission.branch_id != source.agent().branch_id()
        }) {
            return Err(Error::Denied(
                "native source admission supports only the exact owner Input",
            ));
        }
        let guard = crate::sandbox_owner::execution::read(source, self)?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer_guard(&tx, actor, &admission, true)?;
        // P6-9D2B2B2: check the one durable original Agent future pause
        // UNDER THE SAME SQLite writer transaction before allocating an
        // Input Prepared fact. A model cannot interrupt its own paid Turn;
        // this only blocks another Turn after the current one.
        crate::sandbox_owner::execution::require_future_in(
            &tx,
            actor,
            crate::agent_owner::AgentKey::new(&admission.session_id, &admission.branch_id),
            guard.as_ref(),
        )?;
        crate::model_agent_pause::require_future_admission(
            &tx,
            &admission.session_id,
            &admission.branch_id,
        )?;
        let prior = events(&tx, &admission.session_id)?;
        if prior
            .iter()
            .any(|event| event.admission.request_id == admission.request_id)
            || crate::actor_control::events(&tx, &admission.session_id)?
                .iter()
                .any(|event| event.admission.request_id == admission.request_id)
            || crate::actor_queue::events(&tx, &admission.session_id)?
                .iter()
                .any(|event| event.request.request_id == admission.request_id)
            || crate::actor_notice::events(&tx, &admission.session_id)?
                .iter()
                .any(|event| event.request.request_id == admission.request_id)
        {
            return Err(Error::Conflict(
                "Actor request ID already used by Input or Control",
            ));
        }
        let mut latest = std::collections::BTreeMap::new();
        for event in &prior {
            latest.insert(&event.admission.request_id, event.state);
        }
        if latest.values().any(|state| state.needs_inspection()) {
            return Err(Error::Conflict(
                "an unsettled Actor Input blocks automatic replay",
            ));
        }
        // A pending enqueue reserves its original source sequence. One
        // queue claim may *consume its own* newly minted Runtime sequence
        // exactly once; other claims, earlier sequences and forged IDs may
        // not borrow that exemption.
        if crate::actor_notice::events(&tx, &admission.session_id)?
            .iter()
            .any(|event| {
                event.request.sender == admission.sender
                    && event.request.message_id >= admission.message_id
            })
        {
            return Err(Error::Denied(
                "Actor Input source sequence already used by Notify",
            ));
        }
        let queue = crate::actor_queue::events(&tx, &admission.session_id)?;
        let mut current_queue = std::collections::BTreeMap::new();
        for fact in queue {
            current_queue.insert(fact.request.request_id.clone(), fact);
        }
        if admission.request_id.starts_with("qi_")
            && !current_queue.values().any(|event| {
                event.state == crate::QueueState::Claimed
                    && event.claim.as_ref().is_some_and(|claim| {
                        admission.request_id
                            == crate::queued_input_request_id(
                                &admission.session_id,
                                &event.request.request_id,
                            )
                            && claim.recipient_actor == admission.sender
                            && claim.recipient_actor == admission.target
                            && claim.message_id == admission.message_id
                            && claim.turn_id == admission.turn_id
                            && claim.writer_epoch == admission.writer_epoch
                            && event.request.branch_id == admission.branch_id
                            && event.payload_sha256 == admission.payload_sha256
                            && event.request.priority == admission.priority
                    })
            })
        {
            return Err(Error::Denied(
                "reserved queue Input ID requires its exact current claim",
            ));
        }
        if current_queue.values().any(|event| {
            (event.request.sender == admission.sender
                && event.request.message_id >= admission.message_id)
                || event.claim.as_ref().is_some_and(|claim| {
                    if claim.recipient_actor != admission.sender
                        || claim.message_id < admission.message_id
                    {
                        return false;
                    }
                    !(event.state == crate::QueueState::Claimed
                        && claim.message_id == admission.message_id
                        && claim.turn_id == admission.turn_id
                        && claim.writer_epoch == admission.writer_epoch
                        && claim.recipient_actor == admission.target
                        && event.request.branch_id == admission.branch_id
                        && event.payload_sha256 == admission.payload_sha256
                        && event.request.priority == admission.priority
                        && admission.request_id
                            == crate::queued_input_request_id(
                                &admission.session_id,
                                &event.request.request_id,
                            ))
                })
        }) {
            return Err(Error::Denied(
                "Actor Input sender sequence was already reserved by the queue",
            ));
        }
        let count: i64 = db(tx.query_row(
            "SELECT count(*) FROM audit WHERE session_id=?1 AND action=?2",
            params![admission.session_id, ACTION],
            |row| row.get(0),
        ))?;
        if count >= MAX_ADMISSIONS_PER_SESSION {
            return Err(Error::Limit("Actor Input audit capacity reached"));
        }
        let sponsorship = funding
            .map(|p| p.bind_in(&tx, &admission).map(Box::new))
            .transpose()?;
        let fact = ActorInputFact {
            admission,
            state: InputAdmissionState::Prepared,
            sponsorship,
            note: None,
        };
        append(&tx, actor, &fact)?;
        db(tx.commit())?;
        Ok(fact)
    }
    /// Monotonic immutable transition. An Accepted is an inbox-acceptance FACT
    /// only; Dispatching is a guarded claim, NOT evidence of a model call.
    pub fn actor_input_transition(
        &self,
        actor: &PrincipalId,
        admission: &ActorInputAdmission,
        expect: InputAdmissionState,
        next: InputAdmissionState,
    ) -> Result<ActorInputFact> {
        self.actor_input_transition_in(actor, admission, expect, next, None, None)
    }

    pub fn actor_input_transition_with_source(
        &self,
        source: &crate::SandboxExecution,
        admission: &ActorInputAdmission,
        expect: InputAdmissionState,
        next: InputAdmissionState,
    ) -> Result<ActorInputFact> {
        self.actor_input_transition_in(source.actor(), admission, expect, next, Some(source), None)
    }

    pub(crate) fn actor_input_transition_in(
        &self,
        actor: &PrincipalId,
        admission: &ActorInputAdmission,
        expect: InputAdmissionState,
        next: InputAdmissionState,
        source: Option<&crate::SandboxExecution>,
        funding: Option<&crate::sponsored_fork::SourceProposal<'_>>,
    ) -> Result<ActorInputFact> {
        admission.validate()?;
        let legal = matches!(
            (expect, next),
            (InputAdmissionState::Prepared, InputAdmissionState::Accepted)
                | (InputAdmissionState::Prepared, InputAdmissionState::Rejected)
                | (InputAdmissionState::Prepared, InputAdmissionState::Unknown)
                | (
                    InputAdmissionState::Accepted,
                    InputAdmissionState::Dispatching
                )
                | (InputAdmissionState::Accepted, InputAdmissionState::Rejected)
                | (InputAdmissionState::Accepted, InputAdmissionState::Unknown)
                | (
                    InputAdmissionState::Dispatching,
                    InputAdmissionState::Unknown
                )
                | (
                    InputAdmissionState::Dispatching,
                    InputAdmissionState::Settled
                )
        );
        if !legal {
            return Err(Error::Denied("invalid Actor Input fact transition"));
        }
        // Positive new custody/dispatch requires live authority; factual
        // rejection/Unknown/settlement must remain journalable after withdrawal.
        let admits = matches!(
            next,
            InputAdmissionState::Accepted | InputAdmissionState::Dispatching
        );
        if source.is_some_and(|source| {
            admission.participant.is_some()
                || admission.writer_epoch != source.writer_epoch()
                || admission.session_id != source.agent().session_id()
                || admission.branch_id != source.agent().branch_id()
        }) {
            return Err(Error::Denied(
                "native source Input authority differs from its exact owner",
            ));
        }
        let guard =
            crate::sandbox_owner::execution::read(if admits { source } else { None }, self)?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if admits {
            match guard.as_ref() {
                Some(guard) => crate::sandbox_owner::execution::require_future_in(
                    &tx,
                    actor,
                    agent_owner::AgentKey::new(&admission.session_id, &admission.branch_id),
                    Some(guard),
                )?,
                None => crate::sandbox_owner::require_execution_in(&tx, &admission.session_id)?,
            }
        }
        writer_guard(
            &tx,
            actor,
            admission,
            next != InputAdmissionState::Settled
                && next != InputAdmissionState::Unknown
                && next != InputAdmissionState::Rejected,
        )?;
        let events = events(&tx, &admission.session_id)?;
        let old = current(&events, &admission.request_id)
            .ok_or(Error::Denied("no prepared Actor Input exists"))?;
        if old.admission != *admission || old.state != expect {
            return Err(Error::Conflict(
                "Actor Input changed or CAS already advanced",
            ));
        }
        if admits {
            match (old.sponsorship.as_deref(), funding) {
                (None, None) => {}
                (Some(original), Some(proposal))
                    if &proposal.bind_in(&tx, admission)? == original => {}
                _ => {
                    return Err(Error::Denied(
                        "sponsored child Input requires issuer-backed admission",
                    ))
                }
            }
        }
        if next == InputAdmissionState::Settled {
            let result: Option<(String, Option<String>)> = db(tx
                .query_row(
                    "SELECT r.status,h.state FROM runs r
                 LEFT JOIN hazards h ON h.run_id=r.id
                 WHERE r.session_id=?1 AND r.branch_id=?2 AND r.turn_id=?3
                 ORDER BY r.started_at DESC LIMIT 1",
                    params![admission.session_id, admission.branch_id, admission.turn_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional())?;
            if !matches!(result.as_ref(),
                Some((status,hazard))
                if matches!(status.as_str(),"completed"|"failed"|"cancelled"|"incomplete")
                    && !matches!(hazard.as_deref(),Some("running"|"needs_inspection"))
            ) {
                return Err(Error::Denied(
                    "Actor Input cannot settle without final durable Turn and resolved external hazards"
                ));
            }
        }
        let fact = ActorInputFact {
            state: next,
            note: None,
            ..old
        };
        append(&tx, actor, &fact)?;
        if next == InputAdmissionState::Accepted {
            // Prepared is only private proposal custody. Accepted is the first
            // committed inbox admission owned by this exact Agent; later queue/
            // dispatch bookkeeping and Turn settlement have their own owners.
            agent_owner::changed(
                &tx,
                agent_owner::AgentKey::new(&admission.session_id, &admission.branch_id),
            )?;
        }
        db(tx.commit())?;
        Ok(fact)
    }
    /// Read-only inspection: an unfinished admission is NOT a replay token.
    pub fn actor_input_fact(
        &self,
        actor: &PrincipalId,
        session: &str,
        request_id: &str,
    ) -> Result<ActorInputFact> {
        let c = self.connection()?;
        Self::actor_input_fact_in(&c, actor, session, request_id)
    }
    pub(crate) fn actor_input_fact_in(
        c: &rusqlite::Connection,
        actor: &PrincipalId,
        session: &str,
        request_id: &str,
    ) -> Result<ActorInputFact> {
        if !principal_is_session_owner(c, session, actor)? {
            return Err(Error::Denied("Actor queue facts belong to Session owner"));
        }
        current(&events(c, session)?, request_id)
            .ok_or(Error::Denied("Actor Input admission not found"))
    }
    /// Human-reviewed disposition of a prepared, accepted, dispatched or
    /// Unknown admission. Never starts/resumes any model/tool/process effect
    /// and cannot acknowledge the independent TurnJournal's hazards.
    pub fn actor_input_inspect(
        &self,
        actor: &PrincipalId,
        session: &str,
        request_id: &str,
        expected_writer_epoch: u64,
        note: &str,
    ) -> Result<ActorInputFact> {
        if note.trim().is_empty() || note.len() > 4096 || note.chars().any(char::is_control) {
            return Err(Error::Config(
                "inspection note must be bounded and printable".into(),
            ));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if !principal_is_session_owner(&tx, session, actor)? {
            return Err(Error::Denied("only Session owner can inspect Actor queue"));
        }
        workspace_writer::verify_writer_epoch_for_session(&tx, session, expected_writer_epoch)?;
        let facts = events(&tx, session)?;
        let old =
            current(&facts, request_id).ok_or(Error::Denied("Actor Input admission not found"))?;
        if !old.state.needs_inspection() {
            return Err(Error::Conflict("Actor Input admission already terminal"));
        }
        // The note does not remove the original immutable fact or make the
        // same request_id eligible for retry; a new explicit user request is
        // a *new* operation with its own id and current branch revision.
        let result = inspect_fact_in(&tx, actor, old, note)?;
        db(tx.commit())?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SessionBinding;
    use std::path::PathBuf;
    fn owner() -> PrincipalId {
        PrincipalId::new("local").unwrap()
    }
    fn store() -> (SessionStore, ActorInputAdmission) {
        let store = SessionStore::in_memory().unwrap();
        let user = owner();
        let (session, branch) = store
            .create(
                &user,
                "Actor queue",
                SessionBinding {
                    working_directory: PathBuf::from("/tmp"),
                    tool_root: PathBuf::from("/tmp"),
                    system_prompt: "policy".into(),
                    profile_hint: "p".into(),
                    model_hint: "m".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let writer = store
            .workspace_writer(&user, None, &session.workspace_id)
            .unwrap();
        let admission = ActorInputAdmission {
            request_id: "req1".into(),
            session_id: session.id,
            branch_id: branch.id,
            branch_head: branch.head,
            branch_revision: branch.revision,
            writer_epoch: writer.writer_epoch,
            turn_id: session.next_turn,
            sender: "actor:1:1:1".into(),
            target: "actor:1:2:1".into(),
            message_id: 1,
            payload_sha256: "e".repeat(64),
            priority: 0,
            participant: None,
        };
        (store, admission)
    }
    #[test]
    fn sponsorship_locators_stay_out_of_security_metadata() {
        let (store, admission) = store();
        let mut fact = ActorInputFact {
            admission,
            state: InputAdmissionState::Prepared,
            note: None,
            sponsorship: Some(Box::new(crate::sponsored_fork::InputBinding {
                issuer_store: "issuer".into(),
                issuer_domain: "domain".into(),
                source_store: "host".into(),
                remote_ref_id: "child-ref".into(),
                budget_id: "private".into(),
                terms_revision: 1,
                offer_sha256: [1; 32],
                export_lease: "export".into(),
                acceptance_lease: "accept".into(),
                onward: None,
            })),
        };
        let mut legacy = serde_json::to_value(&fact).unwrap();
        assert!(legacy["issuer_funding_v1"].get("onward").is_none());
        legacy["sponsorship"] = legacy
            .as_object_mut()
            .unwrap()
            .remove("issuer_funding_v1")
            .unwrap();
        assert_eq!(
            serde_json::from_value::<ActorInputFact>(legacy).unwrap(),
            fact
        );
        fact.sponsorship.as_mut().unwrap().onward = Some(crate::sponsored_fork::OnwardBinding {
            parent_input_sha256: [2; 32],
            grant_id: "private-terminal-grant".into(),
        });
        let c = store.connection().unwrap();
        append(&c, &owner(), &fact).unwrap();
        let metadata: String = c.query_row(
            "SELECT metadata_json FROM security_audit_events WHERE resource_id=?1 AND action=?2",
            params![fact.admission.session_id, ACTION], |row| row.get(0),
        ).unwrap();
        assert_eq!(
            crate::decode::<serde_json::Value>(&metadata).unwrap(),
            serde_json::json!({"state":"prepared"})
        );
        assert_eq!(events(&c, &fact.admission.session_id).unwrap(), [fact]);
    }

    #[test]
    fn sqlite_prepare_accept_dispatch_is_cas_and_never_a_receipt() {
        let (store, request) = store();
        let principal = owner();
        let prepared = store
            .actor_input_prepare(&principal, request.clone())
            .unwrap();
        assert_eq!(prepared.state, InputAdmissionState::Prepared);
        assert!(serde_json::to_value(&prepared)
            .unwrap()
            .get("issuer_funding_v1")
            .is_none());
        assert!(prepared.state.needs_inspection());
        assert!(store
            .actor_input_prepare(&principal, request.clone())
            .is_err());
        let mut bad = request.clone();
        bad.writer_epoch += 1;
        assert!(store
            .actor_input_transition(
                &principal,
                &bad,
                InputAdmissionState::Prepared,
                InputAdmissionState::Accepted
            )
            .is_err());
        bad = request.clone();
        bad.payload_sha256 = "f".repeat(64);
        assert!(store
            .actor_input_transition(
                &principal,
                &bad,
                InputAdmissionState::Prepared,
                InputAdmissionState::Accepted
            )
            .is_err());
        assert!(store
            .actor_input_transition(
                &principal,
                &request,
                InputAdmissionState::Prepared,
                InputAdmissionState::Dispatching
            )
            .is_err());
        store
            .actor_input_transition(
                &principal,
                &request,
                InputAdmissionState::Prepared,
                InputAdmissionState::Accepted,
            )
            .unwrap();
        assert!(store
            .actor_input_prepare(
                &principal,
                ActorInputAdmission {
                    request_id: "another".into(),
                    participant: None,
                    ..request.clone()
                }
            )
            .is_err());
        assert!(store
            .actor_input_transition(
                &principal,
                &request,
                InputAdmissionState::Dispatching,
                InputAdmissionState::Settled
            )
            .is_err());
        store
            .actor_input_transition(
                &principal,
                &request,
                InputAdmissionState::Accepted,
                InputAdmissionState::Dispatching,
            )
            .unwrap();
        assert_eq!(
            store
                .actor_input_fact(&principal, &request.session_id, "req1")
                .unwrap()
                .state,
            InputAdmissionState::Dispatching
        );
        assert!(store
            .actor_input_prepare(
                &PrincipalId::new("another").unwrap(),
                ActorInputAdmission {
                    request_id: "other".into(),
                    participant: None,
                    ..request.clone()
                }
            )
            .is_err());
        store
            .actor_input_transition(
                &principal,
                &request,
                InputAdmissionState::Dispatching,
                InputAdmissionState::Unknown,
            )
            .unwrap();
        assert!(store
            .actor_input_prepare(
                &principal,
                ActorInputAdmission {
                    request_id: "another".into(),
                    participant: None,
                    ..request.clone()
                }
            )
            .is_err());
        store
            .actor_input_inspect(
                &principal,
                &request.session_id,
                "req1",
                request.writer_epoch,
                "owner confirmed no automatic replay",
            )
            .unwrap();
        let next = ActorInputAdmission {
            request_id: "new-explicit-user-request".into(),
            participant: None,
            ..request.clone()
        };
        store.actor_input_prepare(&principal, next).unwrap();
        assert_eq!(
            store
                .actor_input_fact(&principal, &request.session_id, "req1")
                .unwrap()
                .state,
            InputAdmissionState::Inspected
        );
        assert!(store.actor_input_prepare(&principal, request).is_err());
    }
    #[test]
    fn queued_input_rejects_stale_writer_branch_and_unbounded_metadata() {
        let (store, request) = store();
        let user = owner();
        for modified in [
            ActorInputAdmission {
                writer_epoch: request.writer_epoch + 1,
                participant: None,
                ..request.clone()
            },
            ActorInputAdmission {
                branch_revision: request.branch_revision + 1,
                participant: None,
                ..request.clone()
            },
            ActorInputAdmission {
                branch_head: "not_current".into(),
                participant: None,
                ..request.clone()
            },
            ActorInputAdmission {
                turn_id: request.turn_id + 1,
                participant: None,
                ..request.clone()
            },
            ActorInputAdmission {
                request_id: "".into(),
                participant: None,
                ..request.clone()
            },
            ActorInputAdmission {
                priority: 20,
                participant: None,
                ..request.clone()
            },
            ActorInputAdmission {
                payload_sha256: "aaa".into(),
                participant: None,
                ..request.clone()
            },
            ActorInputAdmission {
                sender: "bad source with spaces".into(),
                participant: None,
                ..request.clone()
            },
        ] {
            assert!(store.actor_input_prepare(&user, modified).is_err());
        }
        let current = store.actor_input_prepare(&user, request.clone()).unwrap();
        assert_eq!(current.state, InputAdmissionState::Prepared);
        store
            .actor_input_transition(
                &user,
                &request,
                InputAdmissionState::Prepared,
                InputAdmissionState::Rejected,
            )
            .unwrap();
        assert_eq!(
            store
                .actor_input_fact(&user, &request.session_id, &request.request_id)
                .unwrap()
                .state,
            InputAdmissionState::Rejected
        );
        assert!(store
            .actor_input_inspect(
                &user,
                &request.session_id,
                &request.request_id,
                request.writer_epoch,
                "cannot inspect a rejected request"
            )
            .is_err());
    }
}
