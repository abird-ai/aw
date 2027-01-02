//! Immutable Actor Input admissions under the Session writer and branch CAS.
//! Private web Inputs bind ordered content to the receipt in the prepare transaction.
//! The TurnJournal records provider and tool effects.
use crate::{
    agent_owner, audit_with_security_metadata, branch_in, db, principal_is_session_owner,
    session_in, workspace_writer, SessionStore,
};
use aw_agent_core::{AuthoritySegmentEvidence, Error, InvocationIdentity, PrincipalId, Result};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(super) const ACTION: &str = "actor.input";
pub(super) const OUTPUT_SCHEMA_ACTION: &str = "actor.input.output_schema";
const UNSETTLED_INPUT: Error = Error::Conflict("an unsettled Actor Input blocks automatic replay");
const MAX_ADMISSIONS_PER_SESSION: i64 = 4096;
const MAX_EVENTS: usize = 32_768;
pub(super) const AUDIT: crate::ActorAudit = crate::ActorAudit {
    action: ACTION,
    limit: MAX_EVENTS,
    overflow: "Actor Input admission ledger requires review",
    invalid_data: "invalid Input audit data",
};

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
/// Private provider selection and browser receipt bound at the original Input proposal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WebInputBinding {
    pub run_id: u64,
    pub identity: InvocationIdentity,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<crate::WebPartDescriptor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_schema_sha256: Option<String>,
}

impl WebInputBinding {
    /// A restarted local host can register an unchanged personal profile in
    /// a different order. This comparison alone never authorizes delivery.
    pub fn matches_local_registration(&self, current: &InvocationIdentity) -> bool {
        use aw_agent_core::{AccountOwner, BillingOwner, CredentialCustody};
        let mut original = self.identity.clone();
        original.grant_revision = current.grant_revision;
        original == *current
            && matches!(&current.account_owner, AccountOwner::User(owner) if owner == &current.actor)
            && matches!(&current.payer, BillingOwner::User(payer) if payer == &current.actor)
            && matches!(&current.credential_custody, CredentialCustody::UserDevice(site) if site == "local")
            && current.inference_executor == "local"
    }

    pub fn has_turn_options(&self) -> bool {
        !self.parts.is_empty() || self.output_schema_sha256.is_some()
    }
}

struct WebSubmission<'a> {
    resume: bool,
    request: &'a crate::WebInputRequest<'a>,
    identity: &'a InvocationIdentity,
    parts: Vec<(crate::WebPartDescriptor, &'a [u8])>,
    output_schema: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActorInputFact {
    pub admission: ActorInputAdmission,
    pub state: InputAdmissionState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web: Option<Box<WebInputBinding>>,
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
    let mut facts = Vec::new();
    scan_events(c, session, |fact| facts.push(fact))?;
    Ok(facts)
}

pub(super) fn scan_sender_history(
    c: &rusqlite::Connection,
    session: &str,
    history: &mut crate::ActorSenderHistory<'_>,
) -> Result<()> {
    scan_events(c, session, |fact| {
        let admission = &fact.admission;
        history.record(
            &admission.request_id,
            &admission.sender,
            admission.message_id,
        );
    })
}

pub(super) fn scan_events(
    c: &rusqlite::Connection,
    session: &str,
    visit: impl FnMut(ActorInputFact),
) -> Result<()> {
    AUDIT.scan(c, session, visit)
}

pub(super) fn current_in(
    c: &rusqlite::Connection,
    session: &str,
    request_id: &str,
) -> Result<Option<ActorInputFact>> {
    let mut latest = None;
    scan_events(c, session, |fact| {
        if fact.admission.request_id == request_id {
            latest = Some(fact);
        }
    })?;
    Ok(latest)
}

/// Return the one unsettled Input only after checking the whole bounded ledger.
/// Scope to one branch for Agent close, or to the Session for execution custody.
pub(super) fn one_unsettled_in(
    c: &rusqlite::Connection,
    session: &str,
    branch: Option<&str>,
) -> Result<Option<ActorInputFact>> {
    let mut state = BTreeMap::new();
    scan_events(c, session, |fact| {
        retain_unsettled(&mut state, fact, branch)
    })?;
    take_one_unsettled(state)
}

pub(super) fn retain_unsettled(
    state: &mut BTreeMap<String, ActorInputFact>,
    fact: ActorInputFact,
    branch: Option<&str>,
) {
    crate::retain_current_fact(
        state,
        fact,
        |f| &f.admission.request_id,
        |f| f.state.needs_inspection() && branch.is_none_or(|b| f.admission.branch_id == b),
    );
}

pub(super) fn take_one_unsettled(
    state: BTreeMap<String, ActorInputFact>,
) -> Result<Option<ActorInputFact>> {
    if state.len() > 1 {
        return Err(Error::Conflict("multiple unsettled Actor Inputs"));
    }
    Ok(state.into_values().next())
}

pub(crate) fn web_input_fact_in(
    c: &rusqlite::Connection,
    session: &str,
    receipt: u64,
) -> Result<Option<ActorInputFact>> {
    let encoded: Option<String> = db(c
        .query_row(
            "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2
          AND json_extract(data_json,'$.web.run_id')=?3 ORDER BY seq DESC LIMIT 1",
            params![session, ACTION, receipt],
            |row| row.get(0),
        )
        .optional())?;
    encoded.as_deref().map(crate::decode).transpose()
}

const WEB_OWNER_LOST_BEFORE_DISPATCH: &str = "original web worker lost before Actor dispatch";

pub(crate) fn retire_unstarted_web_in(
    c: &rusqlite::Connection,
    receipt: u64,
    actor: &PrincipalId,
    session: &str,
    request: &str,
    owner_lost: bool,
) -> Result<bool> {
    if let Some(mut fact) = web_input_fact_in(c, session, receipt)? {
        let id = &fact.admission.request_id;
        if (*id != crate::types::web_input_id(actor, request)
            && *id != crate::types::web_resume_input_id(actor, request))
            || fact.web.as_ref().is_none_or(|b| &b.identity.actor != actor)
        {
            return Err(Error::Storage("web receipt differs from original Input"));
        }
        if matches!(
            fact.state,
            InputAdmissionState::Prepared | InputAdmissionState::Accepted
        ) {
            let resumable = owner_lost && fact.state == InputAdmissionState::Accepted;
            fact.state = InputAdmissionState::Rejected;
            fact.note = Some(
                if resumable {
                    WEB_OWNER_LOST_BEFORE_DISPATCH
                } else {
                    "original worker stopped before Actor dispatch"
                }
                .into(),
            );
            append(c, actor, &fact)?;
        }
        return Ok(true);
    }
    Ok(false)
}

/// A linked web receipt can acquire only the native Run claimed by its exact Input.
pub(crate) fn require_web_dispatch_in(
    c: &rusqlite::Connection,
    receipt: u64,
    web_actor: bool,
    session: &str,
    branch: &crate::BranchInfo,
    writer_epoch: u64,
    start: &aw_agent_core::TurnStart,
) -> Result<Option<Box<WebInputBinding>>> {
    use sha2::{Digest, Sha256};

    let Some(fact) = web_input_fact_in(c, session, receipt)? else {
        return if web_actor {
            Err(Error::Conflict(
                "web driver requires its original Actor Input",
            ))
        } else {
            Ok(None)
        };
    };
    let input = fact.admission;
    if !web_actor
        || fact.state != InputAdmissionState::Dispatching
        || input.session_id != session
        || input.branch_id != branch.id
        || input.branch_head != branch.head
        || input.branch_revision != branch.revision
        || input.writer_epoch != writer_epoch
        || input.turn_id != start.turn_id
        || input.payload_sha256 != format!("{:x}", Sha256::digest(start.prompt.as_bytes()))
        || fact
            .web
            .as_ref()
            .is_none_or(|binding| binding.identity != start.identity)
    {
        return Err(Error::Conflict(
            "native Turn differs from the original web Input",
        ));
    }
    if fact
        .web
        .as_ref()
        .is_some_and(|binding| binding.has_turn_options())
    {
        authorize_input_options(c, session, &start.identity.actor)?;
    }
    Ok(fact.web)
}

pub(crate) fn authorize_input_options(
    c: &rusqlite::Connection,
    session: &str,
    actor: &PrincipalId,
) -> Result<()> {
    let user = crate::user_for_principal(c, actor)?
        .ok_or(Error::Denied("private Input owner is unavailable"))?;
    crate::history_owner::source::require_private_audience(c, session, &user)?;
    crate::context::authorize_tree(c, session, actor)
}

fn current(events: &[ActorInputFact], request_id: &str) -> Option<ActorInputFact> {
    events
        .iter()
        .rev()
        .find(|event| event.admission.request_id == request_id)
        .cloned()
}

pub(crate) fn require_owner_epoch_in(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    session: &str,
    expected_epoch: u64,
) -> Result<()> {
    if !principal_is_session_owner(c, session, actor)? {
        return Err(Error::Denied("Actor controller is not the Session owner"));
    }
    workspace_writer::verify_writer_epoch_for_session(c, session, expected_epoch)?;
    Ok(())
}

pub(crate) fn writer_guard(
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
    let matches = |fact: &ActorInputFact| {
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
    let mut original: Option<(ActorInputAdmission, InputAdmissionState)> = None;
    let mut ambiguous = false;
    scan_events(c, session, |fact| {
        if let Some((admission, latest)) = &mut original {
            ambiguous |= matches(&fact);
            if admission.request_id == fact.admission.request_id {
                *latest = fact.state;
            }
        } else if matches(&fact) {
            original = Some((fact.admission, fact.state));
        }
    })?;
    let (admission, latest) = original.ok_or(Error::Denied(if participant.is_some() {
        "participant Turn requires its exact original Actor Input dispatch"
    } else {
        "source Turn requires its exact original Actor Input dispatch"
    }))?;
    if ambiguous || (require_current && latest != InputAdmissionState::Dispatching) {
        return Err(Error::Denied(
            "Actor Input dispatch is ambiguous or no longer current",
        ));
    }
    Ok(admission)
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
    let old = current_in(c, &admission.session_id, &admission.request_id)?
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

/// Check the entire native proposal/ACK/dispatch chain, not just its last state.
fn original_queue_input_in(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    queue: &crate::ActorQueueFact,
    require_branch_anchor: bool,
) -> Result<(Option<ActorInputFact>, usize)> {
    use InputAdmissionState::{Accepted, Dispatching, Prepared, Settled};

    let session = &queue.request.session_id;
    let request = crate::queued_input_request_id(session, &queue.request.request_id);
    let conflict = || Error::Conflict("cannot prove original Queue admission");
    let claim = queue.claim.as_ref().ok_or_else(conflict)?;
    let mut original: Option<ActorInputFact> = None;
    let mut other = BTreeMap::new();
    let count = AUDIT.scan_indexed(c, session, |_, fact: ActorInputFact| {
        let input = &fact.admission;
        if input.request_id != request {
            if input.turn_id == claim.turn_id {
                return Err(conflict());
            }
            retain_unsettled(&mut other, fact, None);
            return Ok(());
        }
        if input.participant.is_some()
            || fact.sponsorship.is_some()
            || fact.web.is_some()
            || fact.note.is_some()
            || !queue.matches_input(input)
        {
            return Err(conflict());
        }
        match (&original, fact.state) {
            (None, Prepared) => {
                input.validate()?;
                writer_guard(c, actor, input, require_branch_anchor)?;
            }
            (Some(last), next)
                if last.admission == *input
                    && matches!(
                        (last.state, next),
                        (Prepared, Accepted) | (Accepted, Dispatching) | (Dispatching, Settled)
                    ) => {}
            _ => return Err(conflict()),
        }
        original = Some(fact);
        Ok(())
    })?;
    if !other.is_empty() {
        return Err(UNSETTLED_INPUT);
    }
    Ok((original, count))
}

/// Read-only proof after the Queue owner fenced the claimant and excluded Run admission.
pub(super) fn unstarted_queue_in(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    queue: &crate::ActorQueueFact,
) -> Result<Option<ActorInputFact>> {
    use InputAdmissionState::{Accepted, Prepared};

    let (original, mut count) = original_queue_input_in(c, actor, queue, true)?;
    match (queue.state, original.as_ref().map(|fact| fact.state)) {
        (crate::QueueState::Claimed, None | Some(Prepared))
        | (crate::QueueState::Accepted, Some(Accepted)) => {}
        _ => {
            return Err(Error::Conflict(
                "cannot prove unstarted original Queue admission",
            ))
        }
    }
    if original.is_some() {
        AUDIT.count_row(&mut count)?;
    }
    Ok(original)
}

pub(super) fn inspect_unstarted_queue_in(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    queue: &crate::ActorQueueFact,
    note: &str,
) -> Result<()> {
    if let Some(fact) = unstarted_queue_in(c, actor, queue)? {
        inspect_fact_in(c, actor, fact, note)?;
    }
    Ok(())
}

/// The attached Run, not the current branch head, must prove the dispatch anchor.
/// A missed Queue-only finalization must not append a second Input settlement.
pub(super) fn settle_attached_queue_in<T>(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    queue: &crate::ActorQueueFact,
    verify: impl FnOnce(&ActorInputAdmission) -> Result<T>,
) -> Result<T> {
    use InputAdmissionState::{Dispatching, Settled};

    let (original, mut count) = original_queue_input_in(c, actor, queue, false)?;
    let fact = original
        .filter(|fact| matches!(fact.state, Dispatching | Settled))
        .ok_or(Error::Conflict("expected original dispatched Queue Input"))?;
    let result = verify(&fact.admission)?;
    if fact.state == Dispatching {
        AUDIT.count_row(&mut count)?;
        append_transition_in(c, actor, fact, Settled)?;
    }
    Ok(result)
}

/// Only the journal acknowledgement transaction supplies the Runs it just inspected.
/// Input custody is independent of whether any Followup still exists.
pub(super) fn settle_inspected_web_in(
    c: &rusqlite::Connection,
    handle: &crate::SessionHandle,
    branch: &crate::BranchInfo,
    process: Option<&crate::coordination::ProcessIdentity>,
    inspected: &[String],
) -> Result<bool> {
    use aw_agent_core::TurnJournal;
    use InputAdmissionState::{Dispatching, Settled};

    let Some(fact) =
        one_unsettled_in(c, handle.session_id(), None)?.filter(|f| f.state == Dispatching)
    else {
        return Ok(false);
    };
    let Some(web) = &fact.web else {
        return Ok(false);
    };
    let input = &fact.admission;
    let original: Option<(String, String, String)> = db(c.query_row(
        "SELECT r.id,w.request_id,json_extract(p.payload,'$.prompt')
         FROM web_requests w JOIN runs r ON r.id=w.native_run_id
         JOIN nodes p ON p.session_id=r.session_id AND p.id=r.prompt_node AND p.kind='prompt'
         JOIN nodes t ON t.session_id=r.session_id AND t.id=r.final_node AND t.kind='turn'
         JOIN llm_attempts a ON a.run_id=r.id AND a.operation_id=r.operation_id AND a.attempt_no=r.attempt_no
         WHERE w.seq=?1 AND w.state='settled' AND w.actor=?2 AND w.session_id=?3 AND w.branch_id=?4
           AND r.session_id=w.session_id AND r.branch_id=w.branch_id AND r.turn_id=?5
           AND r.owner_process_id=w.owner_process_id AND r.owner_store_generation=w.owner_store_generation
           AND r.produced_from_head=?6 AND r.produced_from_revision=?7 AND r.produced_from_writer_epoch=?8
           AND r.identity_json=?9 AND r.owner_store_generation=?10 AND r.attempt_no=1
           AND r.ended_at IS NOT NULL AND r.attach_status='attached'
           AND p.actor=w.actor AND p.parent_id=?6 AND json_extract(p.payload,'$.turn_id')=r.turn_id
           AND t.actor=w.actor AND t.parent_id=p.id
           AND json_extract(t.payload,'$.id')=r.turn_id AND json_extract(t.payload,'$.outcome')=r.status
           AND a.outcome=r.status AND a.dispatch_state='provider_settled'
           AND NOT EXISTS(SELECT 1 FROM invocation_receipts i WHERE i.run_id=r.id AND i.state<>'received')",
        params![
            web.run_id,
            web.identity.actor.as_str(),
            input.session_id,
            input.branch_id,
            input.turn_id,
            input.branch_head,
            input.branch_revision,
            input.writer_epoch,
            crate::json(&web.identity)?,
            process.map(|p| p.store_generation),
        ],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).optional())?;
    let Some((_, request, prompt)) = original.filter(|(run, _, _)| inspected.contains(run)) else {
        return Ok(false);
    };

    let actor = handle.actor();
    crate::coordination::require_journal_owner(process, handle.owner_incarnation())?;
    input.validate()?;
    if web.identity.actor != *actor
        || input.session_id != handle.session_id()
        || input.branch_id != branch.id
        || crate::session_imported_in(c, handle.session_id())?
        || input.participant.is_some()
        || fact.sponsorship.is_some()
        || (input.request_id != crate::types::web_input_id(actor, &request)
            && input.request_id != crate::types::web_resume_input_id(actor, &request))
        || input.payload_sha256 != crate::actor_queue::hash_payload(prompt.as_bytes())
        || handle.require_web_editor_in(c, branch)? != input.writer_epoch
    {
        return Err(Error::Conflict(
            "inspect the original web Input as its owner",
        ));
    }
    append_transition_in(c, actor, fact, Settled)?;
    Ok(true)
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

// Callers check the current fact and transition under the same writer transaction.
fn append_transition_in(
    c: &rusqlite::Connection,
    actor: &PrincipalId,
    old: ActorInputFact,
    next: InputAdmissionState,
) -> Result<ActorInputFact> {
    if next == InputAdmissionState::Settled {
        let admission = &old.admission;
        let result: Option<(String, Option<String>)> = db(c
            .query_row(
                "SELECT r.status,h.state FROM runs r
                 LEFT JOIN hazards h ON h.run_id=r.id
                 WHERE r.session_id=?1 AND r.branch_id=?2 AND r.turn_id=?3
                   AND (?4 IS NULL OR r.id=(
                     SELECT native_run_id FROM web_requests WHERE seq=?4 AND actor=?5
                       AND session_id=r.session_id AND branch_id=r.branch_id))
                 ORDER BY r.started_at DESC LIMIT 1",
                params![
                    admission.session_id,
                    admission.branch_id,
                    admission.turn_id,
                    old.web.as_ref().map(|web| web.run_id),
                    actor.as_str()
                ],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional())?;
        if !matches!(result.as_ref(),
            Some((status,hazard))
            if matches!(status.as_str(),"completed"|"failed"|"cancelled"|"incomplete")
                && !matches!(hazard.as_deref(),Some("running"|"needs_inspection"))
        ) {
            return Err(Error::Denied(
                "Actor Input cannot settle without final durable Turn and resolved external hazards",
            ));
        }
    }
    let fact = ActorInputFact {
        state: next,
        note: None,
        ..old
    };
    append(c, actor, &fact)?;
    Ok(fact)
}

fn append(c: &rusqlite::Connection, actor: &PrincipalId, fact: &ActorInputFact) -> Result<()> {
    // The original Input retains private funding locators and provider selection.
    let summary = (fact.sponsorship.is_some() || fact.web.is_some())
        .then(|| serde_json::json!({"state":fact.state}));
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
    /// Check Session-wide custody before preparing a new Input. This read
    /// does not reserve the next Turn or replace transactional admission.
    pub fn require_settled_actor_inputs(
        &self,
        owner: &PrincipalId,
        session: &str,
        expected_epoch: u64,
    ) -> Result<()> {
        self.read_agent_snapshot(|tx| {
            require_owner_epoch_in(tx, owner, session, expected_epoch)?;
            if one_unsettled_in(tx, session, None)?.is_some() {
                return Err(UNSETTLED_INPUT);
            }
            crate::queue_execution::require_previous_delivery_in(tx, session)
        })
    }

    /// Check future admission on this Agent and Input custody across the
    /// Session. Return any prior use of this exact ID, even after inspection.
    /// This snapshot does not reserve a Turn or replace writer checks.
    pub fn preflight_actor_input_slot(
        &self,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
        expected_epoch: u64,
        request_id: &str,
    ) -> Result<Option<InputAdmissionState>> {
        self.read_agent_snapshot(|tx| {
            require_owner_epoch_in(tx, owner, session, expected_epoch)?;
            let mut prior = None;
            let mut unsettled = BTreeMap::new();
            scan_events(tx, session, |fact| {
                if fact.admission.request_id == request_id {
                    prior = Some(fact.state);
                }
                retain_unsettled(&mut unsettled, fact, None);
            })?;
            if take_one_unsettled(unsettled)?.is_some() {
                return Err(UNSETTLED_INPUT);
            }
            crate::queue_execution::require_previous_delivery_in(tx, session)?;
            agent_owner::require_open_admission(tx, agent_owner::AgentKey::new(session, branch))?;
            Ok(prior)
        })
    }

    /// Check current admission before consuming the live Runtime message. This
    /// read neither reserves dispatch nor replaces its transactional checks.
    pub fn preflight_actor_input_claim(
        &self,
        owner: &PrincipalId,
        admission: &ActorInputAdmission,
    ) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        writer_guard(&tx, owner, admission, true)?;
        agent_owner::require_open_admission(
            &tx,
            agent_owner::AgentKey::new(&admission.session_id, &admission.branch_id),
        )?;
        db(tx.commit())
    }

    /// Recheck participant authority only; this does not authorize claim or dispatch.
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
        require_owner_epoch_in(&c, actor, session, expected_epoch)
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
        self.prepare_input_bound(actor, admission, source, funding, None)
            .map(|(fact, _)| fact)
    }

    /// Reserve the web receipt and propose its exact Actor Input in one transaction.
    pub fn prepare_web_input(
        &self,
        owner: &PrincipalId,
        admission: ActorInputAdmission,
        identity: &InvocationIdentity,
        web: &crate::WebInputRequest<'_>,
    ) -> Result<crate::WebReceipt> {
        self.prepare_web_submission(
            owner,
            admission,
            WebSubmission {
                resume: false,
                request: web,
                identity,
                parts: Vec::new(),
                output_schema: None,
            },
        )
    }

    /// Explicitly re-admit one proven unstarted private text Input after
    /// owner loss. The old admission and logical web receipt are retained.
    pub fn prepare_web_resume_text(
        &self,
        owner: &PrincipalId,
        admission: ActorInputAdmission,
        identity: &InvocationIdentity,
        web: &crate::WebInputRequest<'_>,
    ) -> Result<crate::WebReceipt> {
        self.prepare_web_submission(
            owner,
            admission,
            WebSubmission {
                resume: true,
                request: web,
                identity,
                parts: Vec::new(),
                output_schema: None,
            },
        )
    }

    /// Reserve ordered parts and their exact original Input in the same writer transaction.
    #[cfg(feature = "prompt-image")]
    pub fn prepare_web_input_with_parts(
        &self,
        owner: &PrincipalId,
        admission: ActorInputAdmission,
        identity: &InvocationIdentity,
        web: &crate::WebInputRequest<'_>,
        parts: &[aw_agent_core::PromptPart],
    ) -> Result<crate::WebReceipt> {
        let parts = crate::input_media::bind(parts, &admission.payload_sha256)?;
        self.prepare_web_submission(
            owner,
            admission,
            WebSubmission {
                resume: false,
                request: web,
                identity,
                parts,
                output_schema: None,
            },
        )
    }

    /// Pin the caller's ordered input and final answer contract to the original receipt.
    #[cfg(any(feature = "prompt-image", feature = "structured-output"))]
    pub fn prepare_web_input_with_options(
        &self,
        owner: &PrincipalId,
        admission: ActorInputAdmission,
        identity: &InvocationIdentity,
        web: &crate::WebInputRequest<'_>,
        options: &aw_agent_core::TurnOptions,
    ) -> Result<crate::WebReceipt> {
        if options.generation.is_some() || !options.output.is_text() {
            return Err(Error::Denied(
                "durable Input cannot retain generation overrides or rich output",
            ));
        }
        #[cfg(feature = "prompt-image")]
        let parts = {
            if options.image.is_some() {
                return Err(Error::Denied("durable Input media requires ordered parts"));
            }
            crate::input_media::bind(&options.parts, &admission.payload_sha256)?
        };
        #[cfg(not(feature = "prompt-image"))]
        let parts = {
            if options.has_input_parts() {
                return Err(Error::Denied("Input media is unavailable in this build"));
            }
            Vec::new()
        };
        let output_schema = options.output_schema().map(crate::json).transpose()?;
        #[cfg(feature = "structured-output")]
        if output_schema
            .as_ref()
            .is_some_and(|json| json.len() > aw_agent_core::OutputSchema::MAX_BYTES)
        {
            return Err(Error::Limit("answer schema exceeds 64 KiB"));
        }
        #[cfg(not(feature = "structured-output"))]
        if output_schema.is_some() {
            return Err(Error::Denied(
                "structured output is unavailable in this build",
            ));
        }
        self.prepare_web_submission(
            owner,
            admission,
            WebSubmission {
                resume: false,
                request: web,
                identity,
                parts,
                output_schema,
            },
        )
    }

    fn prepare_web_submission(
        &self,
        owner: &PrincipalId,
        admission: ActorInputAdmission,
        submission: WebSubmission<'_>,
    ) -> Result<crate::WebReceipt> {
        if submission.identity.actor != *owner
            || admission.participant.is_some()
            || admission.request_id
                != if submission.resume {
                    submission.request.resume_input_id(owner)
                } else {
                    submission.request.input_id(owner)
                }
        {
            return Err(Error::Denied(
                "web Input differs from original owner or request",
            ));
        }
        self.prepare_input_bound(owner, admission, None, None, Some(submission))?
            .1
            .ok_or(Error::Storage("missing prepared web receipt"))
    }

    fn prepare_input_bound(
        &self,
        actor: &PrincipalId,
        admission: ActorInputAdmission,
        source: Option<&crate::SandboxExecution>,
        funding: Option<&crate::sponsored_fork::SourceProposal<'_>>,
        web: Option<WebSubmission<'_>>,
    ) -> Result<(ActorInputFact, Option<crate::WebReceipt>)> {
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
        let process = &c.process;
        let tx = db(c
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate))?;
        writer_guard(&tx, actor, &admission, true)?;
        crate::queue_execution::require_previous_delivery_in(&tx, &admission.session_id)?;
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
        let duplicate = || Error::Conflict("Actor request ID already used by Input or Control");
        let prior = events(&tx, &admission.session_id)?;
        if prior
            .iter()
            .any(|event| event.admission.request_id == admission.request_id)
            || crate::actor_control::events(&tx, &admission.session_id)?
                .iter()
                .any(|event| event.admission.request_id == admission.request_id)
        {
            return Err(duplicate());
        }
        let queue =
            crate::actor_queue::queue_by_id_matching_in(&tx, &admission.session_id, |fact| {
                fact.request.request_id == admission.request_id
                    || fact.sender_sequence(&admission.sender) >= admission.message_id
            })?;
        if queue.contains_key(&admission.request_id) {
            return Err(duplicate());
        }
        let mut notices =
            crate::ActorSenderHistory::new(&admission.sender, Some(&admission.request_id));
        crate::actor_notice::scan_sender_history(&tx, &admission.session_id, &mut notices)?;
        if notices.request_used {
            return Err(duplicate());
        }
        let mut latest = std::collections::BTreeMap::new();
        for event in &prior {
            latest.insert(&event.admission.request_id, event.state);
        }
        if latest.values().any(|state| state.needs_inspection()) {
            return Err(UNSETTLED_INPUT);
        }
        if admission.message_id <= notices.last_message_id {
            return Err(Error::Denied(
                "Actor Input source sequence already used by Notify",
            ));
        }
        // One exact Queue claim may consume its own receiver sequence, not
        // the enqueue sequence or any other claim's sequence.
        let from_queue = admission.request_id.starts_with("qi_");
        let (mut exact_claim, mut reused_sequence) = (false, false);
        for fact in queue.into_values() {
            let consumes_claim = from_queue
                && fact.state == crate::QueueState::Claimed
                && fact.matches_input(&admission)
                && admission.request_id
                    == crate::queued_input_request_id(
                        &admission.session_id,
                        &fact.request.request_id,
                    );
            exact_claim |= consumes_claim;
            reused_sequence |= if consumes_claim {
                // The exception covers the receiver claim, not the enqueue sequence.
                fact.request.sender == admission.sender
                    && fact.request.message_id >= admission.message_id
            } else {
                fact.sender_sequence(&admission.sender) >= admission.message_id
            };
        }
        if from_queue && !exact_claim {
            return Err(Error::Denied(
                "reserved queue Input ID requires its exact current claim",
            ));
        }
        // A known-empty allowance must not strand a direct Input in the
        // mailbox. Queue claims already checked before irreversible custody.
        if !from_queue {
            let step = crate::chat_budget::ChatStep {
                session: &admission.session_id,
                branch: &admission.branch_id,
                turn: admission.turn_id,
                actor: admission.participant.as_ref().map_or(actor, |p| &p.actor),
                retry: None,
            };
            if let Some(block) = self.chat_budget_block(&tx, step, crate::now())? {
                return Err(block.reason);
            }
        }
        if reused_sequence {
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
        let mut receipt = None;
        let binding = if let Some(web) = web {
            let (mut saved, new) = crate::journal::reserve_web_in(
                &tx,
                process.as_ref(),
                actor,
                web.request,
                &admission.session_id,
                &admission.branch_id,
            )?;
            if web.resume {
                if new || self.trusted_local_direct() {
                    return Err(Error::Denied(
                        "web resume requires its original exclusive owner receipt",
                    ));
                }
                let original_id = web.request.input_id(actor);
                let original = current(&prior, &original_id)
                    .ok_or(Error::Denied("original web Input is unavailable"))?;
                let binding = original
                    .web
                    .as_ref()
                    .ok_or(Error::Denied("original web Input binding is unavailable"))?;
                // A fresh grant revision may authorize the same destination.
                // All other identity fields, including credential version, stay exact.
                let mut identity = binding.identity.clone();
                identity.grant_revision = web.identity.grant_revision;
                let old = &original.admission;
                if saved.state != "interrupted"
                    || saved.native_run_id.is_some()
                    || saved.turn_id.is_some()
                    || saved.input_id.as_deref() != Some(original_id.as_str())
                    || original.state != InputAdmissionState::Rejected
                    || original.note.as_deref() != Some(WEB_OWNER_LOST_BEFORE_DISPATCH)
                    || binding.run_id != saved.run_id
                    || binding.has_turn_options()
                    || !web.parts.is_empty()
                    || web.output_schema.is_some()
                    || &identity != web.identity
                    || old.session_id != admission.session_id
                    || old.branch_id != admission.branch_id
                    || old.branch_head != admission.branch_head
                    || old.branch_revision != admission.branch_revision
                    || old.writer_epoch != admission.writer_epoch
                    || old.turn_id != admission.turn_id
                    || old.payload_sha256 != admission.payload_sha256
                    || old.priority != admission.priority
                {
                    return Err(Error::Conflict(
                        "original web Input is not a proven unstarted exact text request",
                    ));
                }
                authorize_input_options(&tx, &admission.session_id, actor)?;
                // This transaction already holds the original writer/branch
                // fence. A new Prepared fact records the new Runtime delivery.
                let process = process
                    .as_ref()
                    .ok_or(Error::Denied("web resume requires a durable process owner"))?;
                if db(tx.execute(
                    "UPDATE web_requests SET state='accepted',owner_process_id=?1,owner_store_generation=?2
                     WHERE seq=?3 AND actor=?4 AND state='interrupted' AND native_run_id IS NULL
                       AND owner_process_id IS NOT NULL AND owner_process_id<>?1",
                    params![process.process_id, process.store_generation, saved.run_id, actor.as_str()],
                ))? != 1 {
                    return Err(Error::Conflict("original web owner receipt changed"));
                }
                saved.state = "accepted".into();
            } else if !new {
                return Err(Error::Conflict("web request already has a receipt"));
            }
            if !web.parts.is_empty() || web.output_schema.is_some() {
                authorize_input_options(&tx, &admission.session_id, actor)?;
            }
            // Keep one immutable schema body. Actor transitions and security events
            // only need the original binding, so they never copy its contents.
            if let Some(encoded) = web.output_schema {
                use sha2::{Digest, Sha256};
                let digest = format!("{:x}", Sha256::digest(encoded.as_bytes()));
                audit_with_security_metadata(
                    &tx,
                    &admission.session_id,
                    actor,
                    OUTPUT_SCHEMA_ACTION,
                    serde_json::json!({"receipt":saved.run_id,"schema_json":encoded}),
                    Some(serde_json::json!({"receipt":saved.run_id})),
                )?;
                saved.output_schema_sha256 = Some(digest);
            }
            if !web.parts.is_empty() {
                let mut insert = db(tx.prepare(
                    "INSERT INTO web_input_parts(receipt, position, content) VALUES(?1, ?2, ?3)",
                ))?;
                for (index, (descriptor, bytes)) in web.parts.into_iter().enumerate() {
                    db(insert.execute(params![saved.run_id, index, bytes]))?;
                    saved.parts.push(descriptor);
                }
            }
            let binding = WebInputBinding {
                run_id: saved.run_id,
                identity: web.identity.clone(),
                parts: saved.parts.clone(),
                output_schema_sha256: saved.output_schema_sha256.clone(),
            };
            saved.input_id = Some(admission.request_id.clone());
            receipt = Some(saved);
            Some(Box::new(binding))
        } else {
            None
        };
        let fact = ActorInputFact {
            admission,
            state: InputAdmissionState::Prepared,
            sponsorship,
            web: binding,
            note: None,
        };
        append(&tx, actor, &fact)?;
        db(tx.commit())?;
        Ok((fact, receipt))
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
        self.transition_with_receipt(actor, admission, (expect, next), source, funding, |_, _| {
            Ok(())
        })
        .map(|(fact, ())| fact)
    }

    /// The native Queue can commit its receipt with the original Input fact.
    /// No external callbacks or private I/O inside this transaction.
    pub(super) fn transition_with_receipt<T>(
        &self,
        actor: &PrincipalId,
        admission: &ActorInputAdmission,
        (expect, next): (InputAdmissionState, InputAdmissionState),
        source: Option<&crate::SandboxExecution>,
        funding: Option<&crate::sponsored_fork::SourceProposal<'_>>,
        receipt: impl FnOnce(&rusqlite::Connection, &ActorInputFact) -> Result<T>,
    ) -> Result<(ActorInputFact, T)> {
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
        writer_guard(&tx, actor, admission, admits)?;
        let events = events(&tx, &admission.session_id)?;
        let old = current(&events, &admission.request_id)
            .ok_or(Error::Denied("no prepared Actor Input exists"))?;
        if old.admission != *admission || old.state != expect {
            return Err(Error::Conflict(
                "Actor Input changed or CAS already advanced",
            ));
        }
        if admits {
            crate::sandbox_owner::execution::require_future_in(
                &tx,
                actor,
                agent_owner::AgentKey::new(&admission.session_id, &admission.branch_id),
                guard.as_ref(),
            )?;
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
        let fact = append_transition_in(&tx, actor, old, next)?;
        if let Some(web) = &fact.web {
            if matches!(
                next,
                InputAdmissionState::Rejected | InputAdmissionState::Unknown
            ) {
                db(tx.execute(
                    "UPDATE web_requests SET state='interrupted' WHERE seq=?1 AND actor=?2
                     AND session_id=?3 AND branch_id=?4 AND state='accepted' AND native_run_id IS NULL",
                    params![web.run_id, actor.as_str(), admission.session_id, admission.branch_id],
                ))?;
            }
        }
        let result = receipt(&tx, &fact)?;
        if next == InputAdmissionState::Accepted {
            // Prepared is only proposal custody. Accepted is the first
            // committed inbox admission owned by this exact Agent.
            agent_owner::changed(
                &tx,
                agent_owner::AgentKey::new(&admission.session_id, &admission.branch_id),
            )?;
        }
        if matches!(
            next,
            InputAdmissionState::Accepted | InputAdmissionState::Settled
        ) {
            self.commit_and_wake(tx)?;
        } else {
            db(tx.commit())?;
        }
        Ok((fact, result))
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
        current_in(c, session, request_id)?.ok_or(Error::Denied("Actor Input admission not found"))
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
        let old = current_in(&tx, session, request_id)?
            .ok_or(Error::Denied("Actor Input admission not found"))?;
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
pub(crate) mod tests {
    use super::*;
    use crate::SessionBinding;
    use std::path::PathBuf;
    fn owner() -> PrincipalId {
        PrincipalId::new("local").unwrap()
    }
    pub(crate) fn store() -> (SessionStore, ActorInputAdmission) {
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
    #[tokio::test]
    async fn unresolved_original_media_cannot_start_a_text_turn() {
        use aw_agent_core::{
            AccountOwner, BillingOwner, CredentialCustody, TurnJournal, TurnStart,
        };
        use sha2::{Digest, Sha256};

        let (store, mut input) = store();
        let owner = owner();
        let identity = InvocationIdentity {
            actor: owner.clone(),
            account_id: "p".into(),
            account_owner: AccountOwner::User(owner.clone()),
            payer: BillingOwner::User(owner.clone()),
            credential_custody: CredentialCustody::UserDevice("local".into()),
            credential_version: None,
            inference_executor: "local".into(),
            model: "m".into(),
            grant_revision: 1,
        };
        let web = crate::WebInputRequest {
            request_id: "media",
            fingerprint: &"a".repeat(64),
            view_revision: 1,
        };
        let prompt = "[attachment video/webm]";
        input.request_id = web.input_id(&owner);
        input.payload_sha256 = format!("{:x}", Sha256::digest(prompt.as_bytes()));
        let bytes = include_bytes!("../../../examples/sdk-client/fixtures/pixel.webm");
        let descriptor = crate::WebPartDescriptor::Media {
            mime_type: "video/webm".into(),
            bytes: bytes.len(),
            sha256: format!("{:x}", Sha256::digest(bytes)),
        };
        let receipt = store
            .prepare_web_submission(
                &owner,
                input.clone(),
                WebSubmission {
                    resume: false,
                    request: &web,
                    identity: &identity,
                    parts: vec![(descriptor, bytes)],
                    output_schema: None,
                },
            )
            .unwrap();
        use InputAdmissionState::{Accepted, Dispatching, Prepared};
        for (from, to) in [(Prepared, Accepted), (Accepted, Dispatching)] {
            store
                .actor_input_transition(&owner, &input, from, to)
                .unwrap();
        }
        let (_, handle) = store
            .activate(&owner, &input.session_id, &input.branch_id)
            .unwrap();
        // Direct journal clients and builds without prompt media can see the text projection.
        let start = TurnStart {
            turn_id: input.turn_id,
            identity,
            prompt: prompt.into(),
        };
        let result = store
            .run_web_input(
                &input.session_id,
                &input.branch_id,
                receipt.run_id,
                handle.begin(start.into()),
            )
            .await;
        assert!(
            matches!(
                result,
                Err(Error::Denied(
                    "original Actor Input options were not resolved"
                ))
            ),
            "{result:?}"
        );
        assert!(store
            .web_receipt(&owner, web.request_id)
            .unwrap()
            .unwrap()
            .native_run_id
            .is_none());
        assert_eq!(
            store.web_attachment(&owner, web.request_id, 0).unwrap().1,
            bytes
        );
        store
            .set_session_participation(
                &owner,
                &input.session_id,
                &PrincipalId::new("viewer").unwrap(),
                crate::SessionParticipationPermissions {
                    view: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(matches!(
            store.web_attachment(&owner, web.request_id, 0),
            Err(Error::Denied(_))
        ));
    }

    #[test]
    fn sponsorship_locators_stay_out_of_security_metadata() {
        let (store, admission) = store();
        let mut fact = ActorInputFact {
            admission,
            state: InputAdmissionState::Prepared,
            note: None,
            web: None,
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

    #[tokio::test]
    async fn sqlite_prepare_accept_dispatch_is_cas_and_never_a_receipt() {
        use crate::{AgentAdmission, ObservationOutcome, ObservationValue, SnapshotContent};
        use InputAdmissionState::{Accepted, Dispatching, Prepared, Unknown};
        let (store, mut request) = store();
        let prompt = "original dispatch";
        request.payload_sha256 = crate::actor_queue::hash_payload(prompt.as_bytes());
        let principal = owner();
        let proof = |current| {
            source_dispatch_in(
                &store.connection().unwrap(),
                &request.session_id,
                &request.branch_id,
                &request.branch_head,
                request.branch_revision,
                request.turn_id,
                request.writer_epoch,
                prompt,
                current,
            )
        };
        let reference = agent_owner::canonical_ref(
            &store.connection().unwrap(),
            agent_owner::AgentKey::new(&request.session_id, &request.branch_id),
        )
        .unwrap();
        let set = |state| {
            let rev = store.agent_get(&principal, &reference).unwrap().rev;
            store
                .host_agent_admission(&principal, &reference, &reference, state, Some(rev))
                .unwrap()
        };
        let transition = |from, to| store.actor_input_transition(&principal, &request, from, to);
        let fact = || {
            store
                .actor_input_fact(&principal, &request.session_id, &request.request_id)
                .unwrap()
        };
        let refuse_while_held = |before: &ActorInputFact, next| {
            let held = set(AgentAdmission::Held);
            assert!(matches!(
                transition(before.state, next),
                Err(Error::Denied("Agent admission is held"))
            ));
            assert_eq!(&fact(), before);
            assert_eq!(store.agent_get(&principal, &reference).unwrap(), held);
            set(AgentAdmission::Open).rev
        };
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
        let rev = refuse_while_held(&prepared, Accepted);
        let ObservationOutcome::Snapshot { cursor, .. } = store
            .observation_read(
                SnapshotContent::Status,
                &principal,
                &reference,
                &reference,
                None,
            )
            .unwrap()
        else {
            panic!("expected Agent status")
        };
        let watch = store.observation_watch(
            SnapshotContent::Status,
            &principal,
            &reference,
            &reference,
            &cursor,
            crate::MAX_OBSERVATION_WAIT_MS,
        );
        let (changed, accepted) = tokio::join!(biased;
            tokio::time::timeout(std::time::Duration::from_secs(3), watch),
            async { transition(Prepared, Accepted).unwrap() }
        );
        assert!(
            matches!(changed.expect("Accepted must wake the parked reader").unwrap(), ObservationOutcome::Snapshot {value: ObservationValue::Agent {agent, ..}, ..} if agent.rev == rev + 1 && agent.active_turn.is_none())
        );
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
        refuse_while_held(&accepted, Dispatching);
        transition(Accepted, Dispatching).unwrap();
        assert_eq!(fact().state, Dispatching);
        assert_eq!(proof(true).unwrap(), request);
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
        set(AgentAdmission::Held);
        transition(Dispatching, Unknown).unwrap();
        assert!(matches!(
            proof(true),
            Err(Error::Denied(
                "Actor Input dispatch is ambiguous or no longer current"
            ))
        ));
        assert_eq!(proof(false).unwrap(), request);
        set(AgentAdmission::Open);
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
        assert!(store
            .actor_input_prepare(&principal, request.clone())
            .is_err());

        let c = store.connection().unwrap();
        crate::audit(
            &c,
            &request.session_id,
            &principal,
            ACTION,
            serde_json::json!({"admission": {"request_id": "unrelated"}}),
        )
        .unwrap();
        assert!(matches!(
            SessionStore::actor_input_fact_in(&c, &principal, &request.session_id, "req1"),
            Err(Error::Storage("invalid or unsupported stored record"))
        ));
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
