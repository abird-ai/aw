//! Host operation identity over original queue, control, and creation custody.
//!
//! One immutable locator commits with the original Pending queue, Prepared
//! control/construction fact, or task-less Agent publication. It has no outcome
//! state. The authenticated caller and bound current Agent anchor replay across
//! targets using the existing audit_by_session index; original owners retain
//! all outcomes.

mod create;
mod events;
pub use events::{EventWake, EventWakeSelection, PreparedEventPublication};
mod finite;
mod finite_ack;
mod finite_cancel;
mod finite_send;
pub use finite::{FiniteControlAuthority, FiniteSendAuthority};
pub use finite_ack::{FiniteAckClaim, PreparedFiniteAck};
pub use finite_cancel::{FiniteCancelClaim, PreparedFiniteCancel};
pub use finite_send::{FiniteSendClaim, FiniteSendEnqueue, PendingFiniteSend, PreparedFiniteSend};
mod followup;
mod foreground_cancel;
pub use followup::PublishedFollowup;
mod harness;
mod harness_activation;
mod inputs;
mod paired;
mod send_receipt;
mod settled_trial;
pub(crate) mod sources;
pub(crate) use create::HostCreateOperation;
pub use create::{AgentCreateReceipt, AgentCreateState};
pub(crate) use harness::HostHarnessOperation;
pub(crate) use harness_activation::HostHarnessActivationOperation;
pub(crate) use inputs::HostInputOperation;
pub use paired::PairedMember;
pub use send_receipt::SendReceiptMetadata;
pub use settled_trial::SettledTrialFacts;

use crate::store_scope::StoreScope;
use crate::{
    actor_control, actor_queue, agent_owner, audit_with_security_metadata, db, user_for_principal,
    ActorControlFact, ActorControlState, ActorQueueView, AgentPermission, SessionStore,
};
use aw_agent_core::{
    extension_registry::authoring::{Action, ActionHandle, DefinitionName},
    Error, ExtensionRegistrySnapshot, PrincipalId, Result,
};
use aw_tools::execution_ref::{ExecutionRef, ExecutionSegment};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

const ACTION: &str = "actor.host.operation";
const MAX_ORIGINS_PER_SESSION: u64 = 8192;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HostOperationKind {
    Send,
    Cancel,
    FiniteCancel(Box<FiniteOrigin>),
    FiniteSend(Box<FiniteSendOrigin>),
    FiniteAck(Box<FiniteAckOrigin>),
    Create,
    InputsAdd,
    InputsEdit,
    InputsDelete,
    InputsSend,
    HarnessPrepare,
    HarnessActivate,
    EventsSubscribe,
    EventsPublish,
    SourceRegister,
    SourceCancel,
}

// Only finite locators carry this payload. Keep ordinary queue/control admissions compact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FiniteOrigin {
    target: aw_control::FiniteRef,
    actor: PrincipalId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FiniteSendOrigin {
    owner: FiniteOrigin,
    input: aw_control::ProcessInputKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FiniteAckOrigin {
    owner: FiniteOrigin,
    boundary: aw_control::job_contracts::payload::AckBoundary,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Locator {
    version: u8,
    caller_user: String,
    origin_branch: String,
    request_id: String,
    fingerprint: String,
    kind: HostOperationKind,
    target_session: String,
    target_branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    creation: Option<create::CreateCustody>,
}

impl Locator {
    // A changed-semantics conflict can reveal a private stdin fingerprint.
    // Even another constructor must respect the retained finite Turn's View.
    fn authorize_conflict_in(
        &self,
        connection: &Connection,
        caller: &PrincipalId,
        origin_session: &str,
    ) -> Result<()> {
        if matches!(
            self.kind,
            HostOperationKind::FiniteSend(_)
                | HostOperationKind::FiniteCancel(_)
                | HostOperationKind::FiniteAck(_)
        ) {
            finite::authorize_receipt(connection, caller, origin_session, self)?;
        }
        Ok(())
    }

    fn matches_queue(&self, fact: &crate::ActorQueueFact) -> bool {
        fact.request.request_id == self.request_id
            && fact.request.session_id == self.target_session
            && fact.request.branch_id == self.target_branch
    }

    fn queue_custody_in(&self, connection: &Connection) -> Result<actor_queue::QueueCustody> {
        actor_queue::custody_in(
            connection,
            &self.target_session,
            &self.target_branch,
            &self.request_id,
        )
    }
}

/// Factual original custody, read without admitting or redelivering work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostOperationReceipt {
    Send {
        agent_ref: String,
        receipt: ActorQueueView,
    },
    Cancel {
        agent_ref: String,
        receipt: AgentCancelReceipt,
    },
    FiniteCancel(aw_control::CancelReceipt),
    FiniteSend(Box<aw_control::OperationReceipt<aw_control::SendReceipt>>),
    FiniteAck(Box<aw_control::OperationReceipt<aw_control::job_contracts::payload::AckReceipt>>),
    Create(AgentCreateReceipt),
    Inputs(crate::AgentInputMutationReceipt),
    HarnessPrepare(aw_control::HarnessPrepareReceipt),
    HarnessActivate(aw_control::HarnessActivationReceipt),
    EventsSubscribe(aw_control::events::SubscriptionUpdate),
    EventsPublish(aw_control::events::EventPublication),
    SourceRegister(aw_control::sources::SourceJobRegistration),
    SourceCancel {
        request_id: String,
        job: crate::SourceJob,
    },
}

pub(crate) struct HostOperation {
    store: SessionStore,
    caller: PrincipalId,
    origin_session: String,
    agent_ref: String,
    expected_rev: Option<u64>,
    paired: Option<Box<paired::PreparedMembership>>,
    locator: Locator,
}

/// Original queue custody recovered without resolving or waking a live owner.
// Keep the prepared request and its Submit generation inline in this short-lived handoff.
#[allow(clippy::large_enum_variant)]
pub enum AgentSendStart {
    Replay(ActorQueueView),
    Prepared(PreparedAgentSend),
}

/// Opaque, Store-bound authorization preflight; acceptance rechecks authority.
/// Text remains private and is never serialized or included in Debug output.
pub struct PreparedAgentSend {
    pub(crate) operation: HostOperation,
    pub(crate) text: Zeroizing<String>,
    submit_generation: [u8; 32],
    store_generation: Option<u64>,
    pub(crate) writers: crate::workspace_writer::InputWriters,
    action: Option<std::sync::Arc<dyn Send + Sync>>,
    pinned: bool,
}

// The receipt binds stable component identity. Only a fresh handoff needs
// the live registration and original writer, never a serialized pointer.
struct ActionSource<'a> {
    definition: &'a DefinitionName,
    pin: &'a dyn Fn() -> Result<std::sync::Arc<dyn Send + Sync>>,
}

impl PreparedAgentSend {
    pub fn agent_ref(&self) -> &str {
        &self.operation.agent_ref
    }
    pub fn session_id(&self) -> &str {
        &self.operation.locator.target_session
    }
    pub fn branch_id(&self) -> &str {
        &self.operation.locator.target_branch
    }
    pub fn request_id(&self) -> &str {
        &self.operation.locator.request_id
    }

    /// Bind the original authorized offer, not a second lookup of the live
    /// recipient. The queue owner repeats the generation checks on acceptance.
    pub fn pin_recipient(
        mut self,
        owner: crate::InputOwnerBinding<'_>,
        selected: &crate::AgentSnapshot,
    ) -> Result<Self> {
        self.operation.require_store(owner.store)?;
        if self.session_id() != owner.session
            || self.branch_id() != owner.branch
            || self.writers.recipient != owner.writer_epoch
            || self.agent_ref() != selected.canonical_ref
            || self.operation.expected_rev != Some(selected.rev)
            || self.submit_generation != selected.access_generation
            || self.store_generation.is_none()
        {
            return Err(Error::Conflict("selected recipient changed"));
        }
        self.pinned = true;
        Ok(self)
    }

    /// A released Action input also cannot cross restore or
    /// revocation and regrant while its callback is running.
    pub(crate) fn require_submission(
        &self,
        connection: &Connection,
        store_generation: Option<u64>,
    ) -> Result<()> {
        let grant = self
            .operation
            .authorize_generation_in(connection, AgentPermission::Submit)?;
        if self.pinned
            && (self.store_generation != store_generation || self.submit_generation != grant)
        {
            return Err(Error::Conflict("selected recipient changed"));
        }
        if self.action.is_some() {
            if self.store_generation != store_generation {
                return Err(Error::Conflict("Action input owner changed"));
            }
            if self.submit_generation != grant {
                return Err(Error::Denied("Action input Submit authority changed"));
            }
        }
        Ok(())
    }

    /// Reauthorize the original owner at foreground acceptance and claim.
    pub(crate) fn require_bound_owner(
        &self,
        store: &SessionStore,
        connection: &Connection,
        receiver: &PrincipalId,
        session: &str,
        branch: &str,
        store_generation: u64,
    ) -> Result<()> {
        let op = &self.operation;
        op.require_store(store)?;
        if self.store_generation != Some(store_generation) {
            return Err(Error::Conflict(
                "direct send belongs to another Store incarnation",
            ));
        }
        if &op.caller != receiver
            || op.origin_session != session
            || op.locator.origin_branch != branch
            || self.session_id() != session
            || self.branch_id() != branch
            || op.paired.is_some()
            || self.action.is_some()
        {
            return Err(Error::Denied(
                "direct send requires the caller's own bound Agent",
            ));
        }
        if op.authorize_generation_in(connection, AgentPermission::Submit)?
            != self.submit_generation
        {
            return Err(Error::Denied("direct send Submit authority changed"));
        }
        Ok(())
    }

    pub(crate) fn require_queue_custody(&self, connection: &Connection) -> Result<()> {
        if !self.operation.exists_in(connection)? {
            return Err(Error::Conflict("direct send has no original queue custody"));
        }
        Ok(())
    }
}

/// Authority to drive one original, unedited pending send on a published private child.
/// Bound to the live Store and current grants. Contains no submitted plaintext.
pub struct PendingChildSend {
    operation: HostOperation,
    origin_ref: String,
    creation_key: aw_control::OperationKey,
    origin_writer_epoch: Option<u64>,
    original: crate::ActorQueueFact,
    submit_generation: [u8; 32],
    store_generation: u64,
}

impl PendingChildSend {
    pub fn agent_ref(&self) -> &str {
        &self.operation.agent_ref
    }

    pub fn request_id(&self) -> &str {
        &self.operation.locator.request_id
    }

    /// Recheck original parent, send, receive owner and Submit in the Queue claim.
    pub(crate) fn require_receiver(
        &self,
        store: &SessionStore,
        connection: &Connection,
        receiver: &PrincipalId,
        session: &str,
        branch: &str,
        store_generation: u64,
    ) -> Result<()> {
        let operation = &self.operation;
        operation.require_store(store)?;
        // Private child activation binds the caller's canonical stable user.
        // Keep the original submitting principal for disclosure and Submit checks.
        if receiver != &crate::stable_user_principal(&operation.locator.caller_user)?
            || session != operation.locator.target_session
            || branch != operation.locator.target_branch
            || store_generation != self.store_generation
        {
            return Err(Error::Denied(
                "pending child send belongs to another live receiver",
            ));
        }
        if let Some(epoch) = self.origin_writer_epoch {
            crate::workspace_writer::verify_writer_epoch_for_session(
                connection,
                &operation.origin_session,
                epoch,
            )?;
        }
        let child = created_child_in(
            connection,
            &operation.caller,
            &self.origin_ref,
            &self.creation_key,
        )?;
        if child.as_str() != self.agent_ref() || !operation.exists_in(connection)? {
            return Err(Error::Denied("original child send unavailable"));
        }
        if operation.authorize_generation_in(connection, AgentPermission::Submit)?
            != self.submit_generation
        {
            return Err(Error::Denied("pending child send Submit authority changed"));
        }
        Ok(())
    }

    pub(crate) fn require_original(&self, selected: &crate::ActorQueueFact) -> Result<()> {
        if selected != &self.original {
            return Err(Error::Conflict("original pending child Input changed"));
        }
        Ok(())
    }
}

/// Reduced projection of the original control receipt. Applied acknowledges the
/// cancellation control, not terminal execution settlement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentCancelReceipt {
    pub request_id: String,
    pub turn_id: u64,
    pub state: ActorControlState,
}

impl From<&ActorControlFact> for AgentCancelReceipt {
    fn from(fact: &ActorControlFact) -> Self {
        Self {
            request_id: fact.admission.request_id.clone(),
            turn_id: fact.admission.turn_id,
            state: fact.state,
        }
    }
}

// Short-lived handoff; keep preparation inline instead of adding a heap allocation.
#[allow(clippy::large_enum_variant)]
pub enum AgentCancelStart {
    Replay(AgentCancelReceipt),
    Prepared(PreparedAgentCancel),
}

/// Opaque cancellation preflight for one canonical Agent and exact Turn.
pub struct PreparedAgentCancel {
    pub(crate) operation: HostOperation,
    turn_id: u64,
    control_generation: [u8; 32],
    scope: StoreScope,
    writers: crate::workspace_writer::InputWriters,
    input_guard: Option<CancelInputGuard>,
}

struct CancelInputGuard {
    expected_input_request_id: String,
    // The selected child Queue must still be Accepted at the original Actor's write fence.
    child_queue_id: Option<String>,
}

// Both guards bind the same Actor Input. A Task also proves the original Queue custody.
enum CancelInput<'a> {
    Member { id: &'a str, scope: &'a StoreScope },
    Send { id: &'a str, proof: &'a str },
}

fn require_cancel_scope_in(connection: &Connection, expected: &StoreScope) -> Result<()> {
    if &StoreScope::load(connection)? != expected {
        return Err(Error::Conflict("host cancellation Store scope changed"));
    }
    Ok(())
}

impl PreparedAgentCancel {
    // Both the read-only recheck and the IMMEDIATE control transaction must
    // fence a restore before trusting even an exact-key factual replay.
    pub(crate) fn replay_in(&self, connection: &Connection) -> Result<Option<AgentCancelReceipt>> {
        require_cancel_scope_in(connection, &self.scope)?;
        self.operation
            .authorize_in(connection, AgentPermission::View)?;
        self.operation.control_replay_in(
            connection,
            self.turn_id,
            Error::Transport(
                "concurrent Actor cancellation is unresolved; inspect the original key",
            ),
        )
    }

    /// An unchanged grant and revision must authorize each new cancellation handoff.
    pub(crate) fn authorize_control_in(
        &self,
        connection: &Connection,
        live_epoch: u64,
    ) -> Result<()> {
        require_cancel_scope_in(connection, &self.scope)?;
        self.writers.require_live_in(connection, live_epoch)?;
        if self
            .operation
            .authorize_generation_in(connection, AgentPermission::Control)?
            != self.control_generation
        {
            return Err(Error::Denied(
                "original Agent cancellation authority changed",
            ));
        }
        if let Some(queue_id) = self
            .input_guard
            .as_ref()
            .and_then(|guard| guard.child_queue_id.as_deref())
        {
            let latest =
                actor_queue::custody_in(connection, self.session_id(), self.branch_id(), queue_id)?
                    .current;
            if latest.state != crate::QueueState::Accepted
                || latest.claim.as_ref().map(|claim| claim.turn_id) != Some(self.turn_id)
            {
                return Err(Error::Denied("original child Input is no longer active"));
            }
        }
        self.operation.require_revision_in(connection)
    }

    pub(crate) fn matches_input(&self, input_request_id: &str) -> bool {
        self.input_guard
            .as_ref()
            .is_none_or(|guard| guard.expected_input_request_id == input_request_id)
    }

    pub fn agent_ref(&self) -> &str {
        &self.operation.agent_ref
    }
    pub fn session_id(&self) -> &str {
        &self.operation.locator.target_session
    }
    pub fn branch_id(&self) -> &str {
        &self.operation.locator.target_branch
    }
    pub fn request_id(&self) -> &str {
        &self.operation.locator.request_id
    }
    pub fn turn_id(&self) -> u64 {
        self.turn_id
    }
}

/// Only Prepared permits the original owner to deliver a new Runtime control.
// Short-lived handoff of the existing fact; no extra allocation for dispatch.
#[allow(clippy::large_enum_variant)]
pub enum HostControlStart {
    Prepared(ActorControlFact),
    Replay(AgentCancelReceipt),
}

pub(crate) fn canonical_target(reference: &str, turn: bool) -> Result<(String, Option<u64>)> {
    let parsed = ExecutionRef::parse(reference)
        .map_err(|_| Error::Protocol("invalid canonical Agent execution ref"))?;
    if !parsed.is_canonical() {
        return Err(Error::Protocol("host execution requires a canonical ref"));
    }
    let resolved = parsed
        .resolve(None, None)
        .map_err(|_| Error::Protocol("invalid canonical Agent execution ref"))?;
    let turn_id = match (turn, resolved.suffix()) {
        (false, []) => None,
        (true, [ExecutionSegment::Turn(value)]) => {
            let number = value
                .as_str()
                .parse::<u64>()
                .ok()
                .filter(|number| *number != 0 && number.to_string() == value.as_str())
                .ok_or(Error::Protocol(
                    "Turn handle must be a positive canonical decimal",
                ))?;
            Some(number)
        }
        _ => return Err(Error::Protocol("unexpected host execution ref suffix")),
    };
    Ok((resolved.agent_ref().canonical(), turn_id))
}

pub(super) fn hash_parts(domain: &[u8], parts: &[&[u8]]) -> String {
    format!("{:x}", digest_parts(domain, parts))
}

fn digest_parts(domain: &[u8], parts: &[&[u8]]) -> sha2::digest::Output<Sha256> {
    let mut hash = Sha256::new();
    hash.update(domain);
    for part in parts {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    hash.finalize()
}

fn operation_request_id(
    caller_user: &str,
    origin_session: &str,
    origin_branch: &str,
    key: &str,
) -> Result<String> {
    if key.is_empty()
        || key.len() > 64
        || !key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-:".contains(&byte))
    {
        return Err(Error::Protocol(
            "host operation key must be 1..64 safe ASCII bytes",
        ));
    }
    Ok(format!(
        "ho_{}",
        hash_parts(
            b"aw-host-agent-operation-id-v1\0",
            &[
                caller_user.as_bytes(),
                origin_session.as_bytes(),
                origin_branch.as_bytes(),
                key.as_bytes(),
            ],
        )
    ))
}

fn locator_in(
    connection: &Connection,
    origin_session: &str,
    request_id: &str,
) -> Result<Option<Locator>> {
    // Existing audit_by_session is the bounded origin anchor, not an O(1)
    // operation-key index. Two rows detect broken uniqueness rather than retry.
    let mut query = db(connection.prepare(
        "SELECT data_json FROM audit
         WHERE session_id=?1 AND action=?2
           AND json_extract(data_json,'$.request_id')=?3
         ORDER BY seq LIMIT 2",
    ))?;
    let rows = db(
        query.query_map(params![origin_session, ACTION, request_id], |row| {
            row.get::<_, String>(0)
        }),
    )?;
    let values = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
    match values.as_slice() {
        [] => Ok(None),
        [value] => {
            let locator: Locator = crate::decode(value)?;
            if (locator.kind == HostOperationKind::Create) != locator.creation.is_some()
                || locator.version != 1
                || locator.request_id != request_id
                || locator.fingerprint.len() != 64
                || !locator
                    .fingerprint
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            {
                return Err(Error::Storage("invalid host operation origin locator"));
            }
            Ok(Some(locator))
        }
        _ => Err(Error::Storage("duplicate host operation origin locator")),
    }
}

// Used by mutation owners whose own receipts cannot be finite. A retained
// finite locator here is necessarily a collision, including at write admission.
fn nonfinite_locator_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_session: &str,
    request_id: &str,
) -> Result<Option<Locator>> {
    let locator = locator_in(connection, origin_session, request_id)?;
    if let Some(original) = &locator {
        original.authorize_conflict_in(connection, caller, origin_session)?;
    }
    Ok(locator)
}

fn queue_receipt_in(connection: &Connection, locator: &Locator) -> Result<ActorQueueView> {
    let fact =
        actor_queue::fact_by_id_in(connection, &locator.target_session, &locator.request_id)?
            .ok_or(Error::Storage(
                "host operation lost its original queue custody",
            ))?;
    if !locator.matches_queue(&fact) {
        return Err(Error::Storage(
            "host queue custody target differs from its origin locator",
        ));
    }
    Ok((&fact).into())
}

fn control_receipt_in(
    connection: &Connection,
    locator: &Locator,
    unresolved: Option<Error>,
) -> Result<AgentCancelReceipt> {
    if let Some(receipt) = foreground_cancel::receipt_in(connection, locator)? {
        return Ok(receipt);
    }
    let fact = actor_control::events(connection, &locator.target_session)?
        .into_iter()
        .rev()
        .find(|fact| fact.admission.request_id == locator.request_id)
        .ok_or(Error::Storage(
            "host operation lost its original control custody",
        ))?;
    if fact.admission.session_id != locator.target_session
        || fact.admission.branch_id != locator.target_branch
        || fact.admission.action != crate::ActorControlAction::CancelTurn
    {
        return Err(Error::Storage(
            "host control custody target differs from its origin locator",
        ));
    }
    if let Some(error) = unresolved.filter(|_| {
        !matches!(
            fact.state,
            ActorControlState::Applied | ActorControlState::Rejected
        )
    }) {
        return Err(error);
    }
    Ok((&fact).into())
}

fn outcome_in<T: serde::de::DeserializeOwned>(
    c: &Connection,
    locator: &Locator,
    action: &str,
) -> Result<Option<T>> {
    let mut query = db(c.prepare_cached(
        "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2
            AND json_extract(data_json,'$.request_id')=?3 ORDER BY seq LIMIT 2",
    ))?;
    let mut rows = db(query.query(params![locator.target_session, action, locator.request_id]))?;
    let Some(row) = db(rows.next())? else {
        return Ok(None);
    };
    let value = crate::decode(&db(row.get::<_, String>(0))?)?;
    if db(rows.next())?.is_some() {
        return Err(Error::Storage("duplicate host operation fact"));
    }
    Ok(Some(value))
}

fn record_outcome(
    c: &Connection,
    op: &HostOperation,
    action: &str,
    outcome: serde_json::Value,
) -> Result<()> {
    audit_with_security_metadata(
        c,
        &op.locator.target_session,
        &op.caller,
        action,
        outcome,
        Some(serde_json::json!({"request_id": op.locator.request_id})),
    )
}

fn send_target(agent_ref: &str, text: &str) -> Result<String> {
    if text.is_empty()
        || text.len() > 64 * 1024
        || text
            .chars()
            .any(|v| v.is_control() && v != '\n' && v != '\t')
    {
        return Err(Error::Limit("Agent text must contain 1..65536 safe bytes"));
    }
    canonical_target(agent_ref, false).map(|(target, _)| target)
}

impl HostOperation {
    #[allow(clippy::too_many_arguments)]
    fn prepare(
        store: &SessionStore,
        connection: &Connection,
        caller: &PrincipalId,
        origin_ref: &str,
        agent_ref: String,
        target_ref: &str,
        key: &str,
        text: &str,
        expected_rev: Option<u64>,
        kind: HostOperationKind,
    ) -> Result<Self> {
        canonical_target(origin_ref, false)?;
        let (origin_session, origin_branch) = agent_owner::key_for_ref(connection, origin_ref)?;
        let (target_session, target_branch) = agent_owner::key_for_ref(connection, &agent_ref)?;
        let caller_user = user_for_principal(connection, caller)?
            .ok_or(Error::Denied("host operation caller is unavailable"))?;
        let request_id = operation_request_id(&caller_user, &origin_session, &origin_branch, key)?;
        let method = match kind {
            HostOperationKind::Send => "agents.send",
            HostOperationKind::FiniteAck(_) => "jobs.ack",
            HostOperationKind::FiniteSend(ref send) => match send.input {
                aw_control::ProcessInputKind::Text => "jobs.send.text",
                aw_control::ProcessInputKind::Eof => "jobs.send.eof",
            },
            HostOperationKind::Cancel | HostOperationKind::FiniteCancel(_) => "jobs.cancel",
            HostOperationKind::EventsSubscribe
            | HostOperationKind::EventsPublish
            | HostOperationKind::SourceRegister
            | HostOperationKind::SourceCancel
            | HostOperationKind::Create
            | HostOperationKind::InputsAdd
            | HostOperationKind::InputsEdit
            | HostOperationKind::InputsDelete
            | HostOperationKind::InputsSend
            | HostOperationKind::HarnessPrepare
            | HostOperationKind::HarnessActivate => {
                return Err(Error::Protocol(
                    "host operation requires its original mutation owner",
                ))
            }
        };
        let revision = expected_rev
            .map(|value| value.to_string())
            .unwrap_or_default();
        let fingerprint = hash_parts(
            b"aw-host-agent-operation-fingerprint-v1\0",
            &[
                method.as_bytes(),
                target_ref.as_bytes(),
                text.as_bytes(),
                revision.as_bytes(),
            ],
        );
        let operation = Self {
            store: store.clone(),
            caller: caller.clone(),
            origin_session,
            agent_ref,
            expected_rev,
            paired: None,
            locator: Locator {
                version: 1,
                caller_user,
                origin_branch,
                request_id,
                fingerprint,
                kind,
                target_session,
                target_branch,
                creation: None,
            },
        };
        operation.authorize_in(connection, AgentPermission::View)?;
        Ok(operation)
    }

    fn attribute_to_action(&mut self, name: &DefinitionName) {
        // Never namespace the operation key by Action: another Action,
        // a changed version or a plain Send must collide, not enqueue.
        self.locator.fingerprint = hash_parts(
            b"aw-host-action-send-v1\0",
            &[
                self.locator.fingerprint.as_bytes(),
                self.caller.as_str().as_bytes(),
                name.extension.as_bytes(),
                name.id.as_bytes(),
                name.version.implementation_revision().as_bytes(),
                &name.version.contract_version().to_be_bytes(),
            ],
        );
    }

    pub(crate) fn require_store(&self, store: &SessionStore) -> Result<()> {
        if !self.store.shares_owner(store) {
            return Err(Error::Denied(
                "host operation belongs to another live Store owner",
            ));
        }
        Ok(())
    }

    pub(crate) fn expected_rev(&self) -> Option<u64> {
        self.expected_rev
    }

    pub(crate) fn authorize_in(
        &self,
        connection: &Connection,
        permission: AgentPermission,
    ) -> Result<()> {
        self.authorize_generation_in(connection, permission)
            .map(|_| ())
    }

    fn authorize_generation_in(
        &self,
        connection: &Connection,
        permission: AgentPermission,
    ) -> Result<[u8; 32]> {
        if user_for_principal(connection, &self.caller)?.as_deref()
            != Some(self.locator.caller_user.as_str())
        {
            return Err(Error::Denied("host operation caller identity changed"));
        }
        agent_owner::authorize_permission(
            connection,
            &self.caller,
            agent_owner::AgentKey::new(&self.origin_session, &self.locator.origin_branch),
            AgentPermission::View,
        )?;
        let (session, branch) = agent_owner::key_for_ref(connection, &self.agent_ref)?;
        if session != self.locator.target_session || branch != self.locator.target_branch {
            return Err(Error::Conflict("host operation target binding changed"));
        }
        Ok(agent_owner::authorize_permission(
            connection,
            &self.caller,
            agent_owner::AgentKey::new(&session, &branch),
            permission,
        )?
        .access_generation)
    }

    pub(crate) fn require_revision_in(&self, connection: &Connection) -> Result<()> {
        if let Some(expected) = self.expected_rev {
            let actual = agent_owner::revision(
                connection,
                agent_owner::AgentKey::new(
                    &self.locator.target_session,
                    &self.locator.target_branch,
                ),
            )?;
            if expected != actual {
                return Err(Error::Conflict("stale Agent revision"));
            }
        }
        Ok(())
    }

    fn exists_in(&self, connection: &Connection) -> Result<bool> {
        let Some(existing) =
            locator_in(connection, &self.origin_session, &self.locator.request_id)?
        else {
            return Ok(false);
        };
        if existing != self.locator {
            existing.authorize_conflict_in(connection, &self.caller, &self.origin_session)?;
            return Err(Error::Conflict(
                "host operation key was reused with changed semantics",
            ));
        }
        Ok(true)
    }

    pub(crate) fn queue_replay_in(
        &self,
        connection: &Connection,
    ) -> Result<Option<ActorQueueView>> {
        if let Some(paired) = &self.paired {
            return paired.replay_in(connection, self);
        }
        if !self.exists_in(connection)? {
            return Ok(None);
        }
        queue_receipt_in(connection, &self.locator).map(Some)
    }

    pub(crate) fn control_replay_in(
        &self,
        connection: &Connection,
        turn_id: u64,
        unresolved: Error,
    ) -> Result<Option<AgentCancelReceipt>> {
        if !self.exists_in(connection)? {
            return Ok(None);
        }
        let receipt = control_receipt_in(connection, &self.locator, Some(unresolved))?;
        if receipt.turn_id != turn_id {
            return Err(Error::Storage(
                "host control custody target differs from its origin locator",
            ));
        }
        Ok(Some(receipt))
    }

    fn cancel_start_in(
        self,
        connection: &Connection,
        origin: crate::AgentStateOrigin<'_>,
        turn_id: u64,
        input_guard: Option<CancelInputGuard>,
        active: Result<()>,
    ) -> Result<AgentCancelStart> {
        if let Some(receipt) = self.control_replay_in(
            connection,
            turn_id,
            Error::Conflict("host cancellation outcome is unresolved or inspected; do not replay"),
        )? {
            return Ok(AgentCancelStart::Replay(receipt));
        }
        active?;
        let control_generation =
            self.authorize_generation_in(connection, AgentPermission::Control)?;
        self.require_revision_in(connection)?;
        self.require_capacity_in(connection)?;
        let writers = crate::workspace_writer::InputWriters::capture(
            connection,
            &self.locator.target_session,
            &self.agent_ref,
            Some(origin),
        )?;
        Ok(AgentCancelStart::Prepared(PreparedAgentCancel {
            writers,
            scope: StoreScope::load(connection)?,
            operation: self,
            turn_id,
            control_generation,
            input_guard,
        }))
    }

    fn require_capacity_in(&self, connection: &Connection) -> Result<()> {
        require_capacity_in(connection, &self.origin_session)
    }

    pub(crate) fn record_in(&self, connection: &Connection) -> Result<()> {
        record_locator_in(
            connection,
            &self.origin_session,
            &self.caller,
            &self.locator,
        )?;
        if let Some(paired) = &self.paired {
            paired.record_in(connection, self)?;
        }
        Ok(())
    }
}

fn require_capacity_in(connection: &Connection, origin_session: &str) -> Result<()> {
    // Checked inside the original acceptance/preparation/publication transaction.
    let count: u64 = db(connection.query_row(
        "SELECT COUNT(*) FROM audit WHERE session_id=?1 AND action=?2",
        params![origin_session, ACTION],
        |row| row.get(0),
    ))?;
    if count >= MAX_ORIGINS_PER_SESSION {
        return Err(Error::Limit(
            "host operation origin capacity requires inspection",
        ));
    }
    Ok(())
}

fn record_locator_in(
    connection: &Connection,
    origin_session: &str,
    caller: &PrincipalId,
    locator: &Locator,
) -> Result<()> {
    require_capacity_in(connection, origin_session)?;
    let kind = match &locator.kind {
        HostOperationKind::FiniteCancel(_) => serde_json::json!("finite_cancel"),
        HostOperationKind::FiniteSend(_) => serde_json::json!("finite_send"),
        HostOperationKind::FiniteAck(_) => serde_json::json!("finite_ack"),
        kind => serde_json::json!(kind),
    };
    audit_with_security_metadata(
        connection,
        origin_session,
        caller,
        ACTION,
        serde_json::to_value(locator)
            .map_err(|_| Error::Storage("cannot encode host operation origin"))?,
        Some(serde_json::json!({"request_id":locator.request_id,"kind":kind})),
    )
}

pub(crate) fn authorized_origin_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
) -> Result<(String, String, String)> {
    let (session, branch) = agent_owner::key_for_ref(connection, origin_ref)?;
    agent_owner::authorize_permission(
        connection,
        caller,
        agent_owner::AgentKey::new(&session, &branch),
        AgentPermission::View,
    )?;
    let user = user_for_principal(connection, caller)?
        .ok_or(Error::Denied("host operation caller is unavailable"))?;
    Ok((session, branch, user))
}

fn authorized_target_ref(
    connection: &Connection,
    caller: &PrincipalId,
    locator: &Locator,
) -> Result<String> {
    let target = agent_owner::AgentKey::new(&locator.target_session, &locator.target_branch);
    agent_owner::authorize_permission(connection, caller, target, AgentPermission::View)?;
    agent_owner::canonical_ref(connection, target)
}

fn origin_locator_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    operation_key: &str,
) -> Result<Option<(String, Locator)>> {
    canonical_target(origin_ref, false)?;
    let (session, branch, user) = authorized_origin_in(connection, caller, origin_ref)?;
    let request_id = operation_request_id(&user, &session, &branch, operation_key)?;
    let Some(locator) = locator_in(connection, &session, &request_id)? else {
        return Ok(None);
    };
    if locator.caller_user != user || locator.origin_branch != branch {
        return Err(Error::Storage(
            "host operation locator scope differs from its identity",
        ));
    }
    Ok(Some((session, locator)))
}

/// Prove a fresh private child of this parent in the same Project. The locator
/// and publication commit at the original Store; a bare Agent ref is insufficient.
pub(crate) fn created_child_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    creation_key: &aw_control::OperationKey,
) -> Result<aw_control::AgentRef> {
    let missing = || Error::Denied("original private child unavailable");
    let (_, locator) = origin_locator_in(connection, caller, origin_ref, creation_key.as_str())?
        .filter(|(_, l)| l.kind == HostOperationKind::Create)
        .ok_or_else(missing)?;
    private_child_in(connection, caller, origin_ref, &locator)
}

fn private_child_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    locator: &Locator,
) -> Result<aw_control::AgentRef> {
    let missing = || Error::Denied("original private child unavailable");
    let (published, private) =
        create::published_child_in(connection, locator)?.ok_or_else(missing)?;
    let agent = aw_control::AgentRef::new(published)
        .map_err(|_| Error::Storage("invalid published child Agent reference"))?;
    if !private
        || Some(agent.project_ref()) != origin_ref.rsplit_once("/a:").map(|(p, _)| p)
        || agent.as_str() != authorized_target_ref(connection, caller, locator)?
    {
        return Err(missing());
    }
    Ok(agent)
}

pub(crate) fn child_turn_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    keys: crate::ChildTurnKeys<'_>,
) -> Result<aw_control::TurnRef> {
    Ok(child_input_turn_in(connection, caller, origin_ref, keys, ChildInputUse::Observe)?.0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChildInputUse {
    Observe,
    Cancel,
}

fn child_send_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    creation: &aw_control::OperationKey,
    send: &aw_control::OperationKey,
) -> Result<Option<(Locator, aw_control::AgentRef, crate::ActorQueueFact)>> {
    let missing = || Error::Denied("original child Input unavailable");
    let child = created_child_in(connection, caller, origin_ref, creation)?;
    let Some((_, locator)) = origin_locator_in(connection, caller, origin_ref, send.as_str())?
    else {
        return Ok(None);
    };
    if locator.kind != HostOperationKind::Send {
        return Err(missing());
    }
    let target = agent_owner::AgentKey::new(&locator.target_session, &locator.target_branch);
    if agent_owner::canonical_ref(connection, target)? != child.as_str() {
        return Err(missing());
    }
    agent_owner::authorize_permission(connection, caller, target, AgentPermission::Manage)?;
    let actor_queue::QueueCustody {
        original: first,
        current: latest,
        ..
    } = locator.queue_custody_in(connection)?;
    if first.payload_ref != latest.payload_ref || first.payload_sha256 != latest.payload_sha256 {
        return Err(missing());
    }
    Ok(Some((locator, child, latest)))
}

/// A Queue receipt and, only after original journal admission, the
/// authorized Turn. A claimed number alone is not admission evidence.
#[derive(Debug)]
pub struct ChildDelivery {
    pub receipt: ActorQueueView,
    pub turn: Option<crate::AgentTurnView>,
}

// Cancellation and observation share original Input custody. Only observation
// supports legacy settled Runs and the settled projection of broader constructors.
fn child_input_turn_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    keys: crate::ChildTurnKeys<'_>,
    usage: ChildInputUse,
) -> Result<(aw_control::TurnRef, aw_control::InputSubmission)> {
    use aw_control::QueueState::{Accepted, Settled};
    let missing = || Error::Denied("original child Input Turn unavailable");
    let (locator, agent, input) = if let Some(send) = keys.send {
        let (locator, child, latest) =
            child_send_in(connection, caller, origin_ref, keys.creation, send)?
                .ok_or_else(missing)?;
        (locator, child, ActorQueueView::from(&latest).into())
    } else {
        let (session, locator) =
            origin_locator_in(connection, caller, origin_ref, keys.creation.as_str())?
                .filter(|(_, l)| l.kind == HostOperationKind::Create)
                .ok_or_else(missing)?;
        let receipt = create::receipt_in(connection, caller, &session, &locator)?;
        let agent = aw_control::AgentRef::new(receipt.agent_ref.ok_or_else(missing)?)
            .map_err(|_| Error::Storage("invalid published child Agent reference"))?;
        let input = receipt.initial_input.ok_or_else(missing)?;
        if usage == ChildInputUse::Cancel || input.state == Accepted {
            private_child_in(connection, caller, origin_ref, &locator)?;
        }
        (locator, agent, input)
    };
    let turn = input.turn_id.ok_or_else(missing)?;
    if !matches!(input.state, Accepted | Settled) {
        return Err(missing());
    }
    let proof = crate::queue_execution::run_matches_input_in(
        connection,
        &locator.target_session,
        &locator.target_branch,
        turn.get(),
        &input.request_id,
    )?;
    if !proof.unwrap_or(usage == ChildInputUse::Observe && input.state == Settled) {
        return Err(missing());
    }
    let turn = agent
        .turn_ref(turn)
        .map_err(|_| Error::Storage("invalid original child Turn"))?;
    Ok((turn, input))
}

impl SessionStore {
    /// Read one private child's original Send and disclosed result together.
    /// Never substitute an edited Input or the child's latest Turn.
    pub fn child_delivery(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        creation: &aw_control::OperationKey,
        send: &aw_control::OperationKey,
    ) -> Result<Option<ChildDelivery>> {
        self.child_view(caller, origin_ref, creation, send, false)
    }

    /// Observe an already published delivery. Dropping this future stops
    /// observation only. Do not hold a worker root waiting for a child.
    pub async fn wait_child_delivery(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        creation: &aw_control::OperationKey,
        send: &aw_control::OperationKey,
    ) -> Result<ChildDelivery> {
        let sample = || {
            let store = self.clone();
            let (caller, origin) = (caller.clone(), origin_ref.to_owned());
            let (creation, send) = (creation.clone(), send.clone());
            aw_store_api::blocking(move || {
                store.child_view(&caller, &origin, &creation, &send, true)
            })
        };
        self.wait_for_delivery(None, sample, Option::is_none)
            .await?
            .ok_or(Error::Conflict("missing child delivery"))
    }

    fn child_view(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        creation: &aw_control::OperationKey,
        send: &aw_control::OperationKey,
        wait: bool,
    ) -> Result<Option<ChildDelivery>> {
        self.read_agent_snapshot(|tx| {
            let Some((locator, child, fact)) =
                child_send_in(tx, caller, origin_ref, creation, send)?
            else {
                if wait {
                    return Err(Error::Conflict("child submission not confirmed"));
                }
                return Ok(None);
            };
            if wait
                && matches!(
                    fact.state,
                    crate::QueueState::Pending
                        | crate::QueueState::Claimed
                        | crate::QueueState::Accepted
                )
            {
                let key =
                    agent_owner::AgentKey::new(&locator.target_session, &locator.target_branch);
                if fact.state == crate::QueueState::Pending {
                    agent_owner::require_open_admission(tx, key)?;
                    crate::model_agent_pause::require_future_admission(
                        tx,
                        key.session,
                        key.branch,
                    )?;
                }
                if crate::context::delivery_needs_inspection_in(
                    tx,
                    &crate::session_in(tx, key.session)?,
                )? {
                    return Err(Error::Conflict("child needs inspection"));
                }
                return Ok(None);
            }
            let turn = match fact.state {
                crate::QueueState::Accepted | crate::QueueState::Settled => {
                    if let Some(id) = fact.witnessed_turn_in(tx)? {
                        let authority = crate::turn_observation::authorize_read_in(
                            tx,
                            caller,
                            origin_ref,
                            child.as_str(),
                        )?;
                        let reference = child
                            .turn_ref(aw_control::DecimalU64::new(id))
                            .map_err(|_| Error::Storage("invalid child Turn reference"))?;
                        crate::turn_observation::turn_in(
                            tx,
                            caller,
                            &authority,
                            reference.as_str(),
                            id,
                            crate::SnapshotContent::Full,
                        )?
                        .0
                    } else {
                        None
                    }
                }
                _ => None,
            };
            Ok(Some(ChildDelivery {
                receipt: (&fact).into(),
                turn,
            }))
        })
    }

    /// Resolve the original caller's creation receipt to its admitted or settled initial Turn.
    pub fn created_turn(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        creation_key: &aw_control::OperationKey,
    ) -> Result<aw_control::TurnRef> {
        self.child_turn(
            caller,
            origin_ref,
            crate::ChildTurnKeys {
                creation: creation_key,
                send: None,
            },
        )
    }

    /// Resolve the current caller's immutable, private child publication at this parent.
    pub fn created_child(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        creation_key: &aw_control::OperationKey,
    ) -> Result<aw_control::AgentRef> {
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let child = created_child_in(&transaction, caller, origin_ref, creation_key)?;
        db(transaction.commit())?;
        Ok(child)
    }

    /// Select the original admitted or settled child Turn under its current source disclosure.
    pub fn child_turn(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        keys: crate::ChildTurnKeys<'_>,
    ) -> Result<aw_control::TurnRef> {
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let turn = child_turn_in(&transaction, caller, origin_ref, keys)?;
        let authority = crate::turn_observation::authorize_read_in(
            &transaction,
            caller,
            origin_ref,
            turn.agent_ref(),
        )?;
        crate::turn_observation::metadata_in(&transaction, caller, &authority, turn.turn_id())?;
        db(transaction.commit())?;
        Ok(turn)
    }

    /// Resolve only a private child's journal-proven original Turn. A settled
    /// selection permits factual recovery; fresh control checks active custody.
    pub fn cancellable_child_turn(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        keys: crate::ChildTurnKeys<'_>,
    ) -> Result<aw_control::TurnRef> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let (turn, _) = child_input_turn_in(&tx, caller, origin_ref, keys, ChildInputUse::Cancel)?;
        db(tx.commit())?;
        Ok(turn)
    }

    /// Read original host operation custody in the authenticated origin namespace.
    /// A missing locator means only that this owner has no retained receipt for
    /// the key. Reads never admit work, wake an owner or resolve an unknown effect.
    pub fn host_operation_get(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        operation_key: &str,
    ) -> Result<Option<HostOperationReceipt>> {
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let Some((origin_session, locator)) =
            origin_locator_in(&transaction, caller, origin_ref, operation_key)?
        else {
            db(transaction.commit())?;
            return Ok(None);
        };
        let receipt = match locator.kind {
            HostOperationKind::Send => HostOperationReceipt::Send {
                agent_ref: authorized_target_ref(&transaction, caller, &locator)?,
                receipt: queue_receipt_in(&transaction, &locator)?,
            },
            HostOperationKind::Cancel => HostOperationReceipt::Cancel {
                agent_ref: authorized_target_ref(&transaction, caller, &locator)?,
                receipt: control_receipt_in(&transaction, &locator, None)?,
            },
            HostOperationKind::FiniteAck(_) => {
                HostOperationReceipt::FiniteAck(Box::new(finite_ack::receipt_in(
                    &transaction,
                    caller,
                    &origin_session,
                    &locator,
                    &aw_control::OperationKey::new(operation_key)
                        .map_err(|_| Error::Protocol("invalid operation key"))?,
                )?))
            }
            HostOperationKind::FiniteSend(_) => {
                HostOperationReceipt::FiniteSend(Box::new(finite_send::receipt_in(
                    &transaction,
                    caller,
                    &origin_session,
                    &locator,
                    &aw_control::OperationKey::new(operation_key)
                        .map_err(|_| Error::Protocol("invalid operation key"))?,
                )?))
            }
            HostOperationKind::FiniteCancel(_) => HostOperationReceipt::FiniteCancel(
                finite_cancel::receipt_in(&transaction, caller, &origin_session, &locator)?,
            ),
            HostOperationKind::Create => HostOperationReceipt::Create(create::receipt_in(
                &transaction,
                caller,
                &origin_session,
                &locator,
            )?),
            HostOperationKind::HarnessPrepare => HostOperationReceipt::HarnessPrepare(
                harness::receipt_in(&transaction, caller, &origin_session, &locator)?,
            ),
            HostOperationKind::HarnessActivate => HostOperationReceipt::HarnessActivate(
                harness_activation::receipt_in(&transaction, caller, &origin_session, &locator)?,
            ),
            HostOperationKind::EventsSubscribe | HostOperationKind::EventsPublish => {
                events::receipt_in(&transaction, caller, &origin_session, &locator)?
            }
            HostOperationKind::SourceRegister | HostOperationKind::SourceCancel => {
                sources::receipt_in(&transaction, caller, origin_ref, &locator)?
            }
            HostOperationKind::InputsAdd
            | HostOperationKind::InputsEdit
            | HostOperationKind::InputsDelete
            | HostOperationKind::InputsSend => {
                let agent_ref = authorized_target_ref(&transaction, caller, &locator)?;
                HostOperationReceipt::Inputs(inputs::receipt_in(
                    &transaction,
                    &agent_ref,
                    &locator,
                )?)
            }
        };
        db(transaction.commit())?;
        Ok(Some(receipt))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn agent_send_prepare<'a>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        agent_ref: &str,
        operation_key: &str,
        text: &str,
        expected_rev: Option<u64>,
    ) -> Result<AgentSendStart> {
        self.send_prepare(
            caller,
            origin.into(),
            agent_ref,
            operation_key,
            text,
            expected_rev,
            None,
            |_| Ok(None),
        )
    }

    /// Trusted native host: one approved text for the caller's current Agent.
    /// A matching Send is factual replay, even after the Action is withdrawn.
    /// A new handoff pins its exact implementation until acceptance or drop.
    #[allow(clippy::too_many_arguments)]
    pub fn action_send_prepare<A: Action>(
        &self,
        caller: &PrincipalId,
        current: &str,
        operation_key: &aw_control::OperationKey,
        text: &str,
        expected_rev: Option<u64>,
        writer_epoch: Option<u64>,
        snapshot: &ExtensionRegistrySnapshot,
        action: &ActionHandle<A>,
    ) -> Result<AgentSendStart> {
        self.send_prepare(
            caller,
            crate::AgentStateOrigin::new(current, writer_epoch),
            current,
            operation_key.as_str(),
            text,
            expected_rev,
            Some(ActionSource {
                definition: action.name(),
                pin: &|| Ok(snapshot.action(action)?),
            }),
            |_| Ok(None),
        )
    }

    /// Verify a supplied Action identity against original Send custody,
    /// even on a cold host with no Extension registry or live Agent.
    pub fn action_send_receipt(
        &self,
        caller: &PrincipalId,
        current: &str,
        operation_key: &aw_control::OperationKey,
        text: &str,
        expected_rev: Option<u64>,
        action: &DefinitionName,
    ) -> Result<Option<ActorQueueView>> {
        aw_agent_core::extension_registry::validate_extension_id(&action.extension)?;
        aw_agent_core::extension_registry::validate_local_id(&action.id)?;
        let canonical = send_target(current, text)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let mut operation = HostOperation::prepare(
            self,
            &tx,
            caller,
            current,
            canonical,
            current,
            operation_key.as_str(),
            text,
            expected_rev,
            HostOperationKind::Send,
        )?;
        operation.attribute_to_action(action);
        let receipt = operation.queue_replay_in(&tx)?;
        db(tx.commit())?;
        Ok(receipt)
    }

    /// Check the immutable child publication alongside normal send admission and keyed replay.
    pub fn child_send_prepare<'a>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        creation_key: &aw_control::OperationKey,
        send_key: &aw_control::OperationKey,
        request: &aw_control::SendTextRequest,
    ) -> Result<AgentSendStart> {
        let origin = origin.into();
        self.send_prepare(
            caller,
            origin,
            request.agent_ref.as_str(),
            send_key.as_str(),
            &request.text,
            request.expected_revision.map(aw_control::DecimalU64::get),
            None,
            |connection| {
                if created_child_in(connection, caller, origin.reference, creation_key)?
                    != request.agent_ref
                {
                    return Err(Error::Denied("send targets a different child"));
                }
                Ok(None)
            },
        )
    }

    /// Recover a private child's original send for an explicit drive. Missing sends
    /// are never created. A claimed or terminal Input has no further drive authority.
    pub fn pending_child_send<'a>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        creation_key: &aw_control::OperationKey,
        send_key: &aw_control::OperationKey,
        request: &aw_control::SendTextRequest,
    ) -> Result<(ActorQueueView, Option<PendingChildSend>)> {
        let origin = origin.into();
        let origin_ref = origin.reference;
        let canonical = send_target(request.agent_ref.as_str(), &request.text)?;
        let mut connection = self.connection()?;
        let generation = connection.process.as_ref().map(|p| p.store_generation);
        let tx = db(connection.transaction())?;
        if created_child_in(&tx, caller, origin_ref, creation_key)? != request.agent_ref {
            return Err(Error::Denied("send targets a different child"));
        }
        let operation = HostOperation::prepare(
            self,
            &tx,
            caller,
            origin_ref,
            canonical,
            request.agent_ref.as_str(),
            send_key.as_str(),
            &request.text,
            request.expected_revision.map(aw_control::DecimalU64::get),
            HostOperationKind::Send,
        )?;
        if !operation.exists_in(&tx)? {
            return Err(Error::Denied("original child send unavailable"));
        }
        let actor_queue::QueueCustody {
            original: first,
            current: latest,
            ..
        } = operation.locator.queue_custody_in(&tx)?;
        if first.payload_sha256 != actor_queue::hash_payload(request.text.as_bytes())
            || latest.payload_ref != first.payload_ref
            || latest.payload_sha256 != first.payload_sha256
        {
            return Err(Error::Conflict("original child Input payload changed"));
        }
        let receipt = ActorQueueView::from(&latest);
        let proof = if latest.state == crate::QueueState::Pending {
            if latest != first {
                return Err(Error::Conflict("original pending child Input changed"));
            }
            if let Some(epoch) = origin.writer_epoch {
                crate::workspace_writer::verify_writer_epoch_for_session(
                    &tx,
                    &operation.origin_session,
                    epoch,
                )?;
            }
            Some(PendingChildSend {
                origin_writer_epoch: origin.writer_epoch,
                submit_generation: operation
                    .authorize_generation_in(&tx, AgentPermission::Submit)?,
                store_generation: generation
                    .ok_or(Error::Denied("child drive requires a live Store owner"))?,
                operation,
                origin_ref: origin_ref.to_owned(),
                creation_key: creation_key.clone(),
                original: first,
            })
        } else {
            None
        };
        db(tx.commit())?;
        Ok((receipt, proof))
    }

    #[allow(clippy::too_many_arguments)]
    fn send_prepare(
        &self,
        caller: &PrincipalId,
        origin: crate::AgentStateOrigin<'_>,
        agent_ref: &str,
        operation_key: &str,
        text: &str,
        expected_rev: Option<u64>,
        action: Option<ActionSource<'_>>,
        preflight: impl FnOnce(&Connection) -> Result<Option<Box<paired::PreparedMembership>>>,
    ) -> Result<AgentSendStart> {
        let canonical = send_target(agent_ref, text)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let mut operation = HostOperation::prepare(
            self,
            &tx,
            caller,
            origin.reference,
            canonical,
            agent_ref,
            operation_key,
            text,
            expected_rev,
            HostOperationKind::Send,
        )?;
        if let Some(source) = &action {
            operation.attribute_to_action(source.definition);
        }
        operation.paired = preflight(&tx)?;
        if let Some(receipt) = operation.queue_replay_in(&tx)? {
            db(tx.commit())?;
            return Ok(AgentSendStart::Replay(receipt));
        }
        let submit_generation = operation.authorize_generation_in(&tx, AgentPermission::Submit)?;
        operation.require_revision_in(&tx)?;
        operation.require_capacity_in(&tx)?;
        let writers = crate::workspace_writer::InputWriters::capture(
            &tx,
            &operation.locator.target_session,
            &operation.agent_ref,
            Some(origin),
        )?;
        let action = action.map(|source| (source.pin)()).transpose()?;
        db(tx.commit())?;
        Ok(AgentSendStart::Prepared(PreparedAgentSend {
            action,
            pinned: false,
            writers,
            operation,
            text: Zeroizing::new(text.to_owned()),
            submit_generation,
            store_generation: connection.process.as_ref().map(|p| p.store_generation),
        }))
    }

    pub fn agent_cancel_prepare<'a>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        canonical_turn_ref: &str,
        operation_key: &str,
        expected_rev: Option<u64>,
    ) -> Result<AgentCancelStart> {
        self.agent_cancel_prepare_inner(
            caller,
            origin.into(),
            canonical_turn_ref,
            operation_key,
            expected_rev,
            None,
        )
    }

    /// Read-only preflight for one queue request and exact Turn. The member supplies
    /// only the Store scope of the caller's membership read, not membership or Control
    /// authority. Exact terminal replay needs View; fresh admission rechecks Control,
    /// the same Store scope and the queue-derived Input before authorizing delivery.
    pub fn agent_cancel_prepare_for_input_at_member_scope<'a>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        canonical_turn_ref: &str,
        operation_key: &str,
        queue_request_id: &str,
        member: &PairedMember,
    ) -> Result<AgentCancelStart> {
        if !crate::is_sha256_id(queue_request_id, "ho_") {
            return Err(Error::Protocol("invalid host queue request ID"));
        }
        self.agent_cancel_prepare_inner(
            caller,
            origin.into(),
            canonical_turn_ref,
            operation_key,
            None,
            Some(CancelInput::Member {
                id: queue_request_id,
                scope: &member.scope,
            }),
        )
    }

    /// Guard a cancellation by the original direct send's Queue custody and exact Turn.
    pub fn agent_cancel_prepare_for_send<'a>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        turn: &aw_control::TurnRef,
        key: &aw_control::OperationKey,
        request_id: &str,
        proof: &str,
    ) -> Result<AgentCancelStart> {
        if !crate::is_sha256_id(request_id, "ho_") || !crate::is_sha256_id(proof, "") {
            return Err(Error::Denied("original direct send unavailable"));
        }
        self.agent_cancel_prepare_inner(
            caller,
            origin.into(),
            turn.as_str(),
            key.as_str(),
            None,
            Some(CancelInput::Send {
                id: request_id,
                proof,
            }),
        )
    }

    /// Prepare cancellation against a private child's original constructor or send Input.
    /// The independent cancellation key belongs to the original caller and parent.
    pub fn child_cancel_prepare<'a>(
        &self,
        caller: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        keys: crate::ChildTurnKeys<'_>,
        cancel_key: &aw_control::OperationKey,
        turn: &aw_control::TurnRef,
        expected_rev: Option<u64>,
    ) -> Result<AgentCancelStart> {
        let origin = origin.into();
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let (original, input) =
            child_input_turn_in(&tx, caller, origin.reference, keys, ChildInputUse::Cancel)?;
        if original != *turn {
            return Err(Error::Denied("cancellation targets a different child Turn"));
        }
        let operation = HostOperation::prepare(
            self,
            &tx,
            caller,
            origin.reference,
            turn.agent_ref().to_owned(),
            turn.as_str(),
            cancel_key.as_str(),
            &format!("child:{}", input.request_id),
            expected_rev,
            HostOperationKind::Cancel,
        )?;
        let guard = CancelInputGuard {
            expected_input_request_id: actor_queue::queued_input_request_id(
                &operation.locator.target_session,
                &input.request_id,
            ),
            child_queue_id: Some(input.request_id),
        };
        let active = (input.state == aw_control::QueueState::Accepted)
            .then_some(())
            .ok_or(Error::Denied("original child Input is no longer active"));
        let start = operation.cancel_start_in(&tx, origin, turn.turn_id(), Some(guard), active)?;
        db(tx.commit())?;
        Ok(start)
    }

    fn agent_cancel_prepare_inner(
        &self,
        caller: &PrincipalId,
        origin: crate::AgentStateOrigin<'_>,
        canonical_turn_ref: &str,
        operation_key: &str,
        expected_rev: Option<u64>,
        input: Option<CancelInput<'_>>,
    ) -> Result<AgentCancelStart> {
        let (agent_ref, turn_id) = canonical_target(canonical_turn_ref, true)?;
        let turn_id = turn_id.ok_or(Error::Protocol("host cancellation requires an exact Turn"))?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let send_intent;
        let intent = match &input {
            None => "",
            Some(CancelInput::Member { id, scope }) => {
                require_cancel_scope_in(&tx, scope)?;
                id
            }
            Some(CancelInput::Send { id, proof }) => {
                send_intent = format!("{id}.{proof}");
                &send_intent
            }
        };
        let operation = HostOperation::prepare(
            self,
            &tx,
            caller,
            origin.reference,
            agent_ref,
            canonical_turn_ref,
            operation_key,
            intent,
            expected_rev,
            HostOperationKind::Cancel,
        )?;
        let (guard, can_signal) = match input {
            None => (None, true),
            Some(CancelInput::Member { id, .. }) => (Some(id), true),
            Some(CancelInput::Send { id, proof }) => {
                // Same snapshot as preflight. Only the original owner may turn this
                // Queue claim into a signal for its matching Dispatching Actor Input.
                let (_, receipt, _) = send_receipt::send_at_origin_in(
                    &tx,
                    caller,
                    &operation.origin_session,
                    &operation.locator.origin_branch,
                    &operation.locator.caller_user,
                    id,
                )?
                .filter(|(agent, receipt, meta)| {
                    agent == &operation.agent_ref
                        && receipt.turn_id == Some(turn_id)
                        && meta.proof == proof
                })
                .ok_or(Error::Denied("original direct send unavailable"))?;
                let live = matches!(
                    receipt.state,
                    crate::QueueState::Claimed | crate::QueueState::Accepted
                );
                (Some(id), live)
            }
        };
        let guard = guard.map(|id| CancelInputGuard {
            expected_input_request_id: actor_queue::queued_input_request_id(
                &operation.locator.target_session,
                id,
            ),
            child_queue_id: None,
        });
        let active = can_signal
            .then_some(())
            .ok_or(Error::Conflict("original direct send is no longer active"));
        let start = operation.cancel_start_in(&tx, origin, turn_id, guard, active)?;
        db(tx.commit())?;
        Ok(start)
    }

    /// Recover original accepted text custody without requiring a surviving
    /// runtime binding. This does not admit, claim, or wake queued work.
    pub fn agent_send_replay(
        &self,
        prepared: &PreparedAgentSend,
    ) -> Result<Option<ActorQueueView>> {
        prepared.operation.require_store(self)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        prepared
            .operation
            .authorize_in(&tx, AgentPermission::View)?;
        let receipt = prepared.operation.queue_replay_in(&tx)?;
        db(tx.commit())?;
        Ok(receipt)
    }

    /// Recheck factual replay before touching a live owner, including under its
    /// state lock when another same-key caller may have already settled.
    pub fn agent_cancel_replay(
        &self,
        prepared: &PreparedAgentCancel,
    ) -> Result<Option<AgentCancelReceipt>> {
        prepared.operation.require_store(self)?;
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let receipt = prepared.replay_in(&tx)?;
        db(tx.commit())?;
        Ok(receipt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ActorControlAction, ActorControlAdmission, ActorQueueRequest, AgentPermissions, QueueTarget,
    };
    use aw_store_api::{SessionBackend, SessionBinding};
    use std::{
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    struct PrivateTemp(PathBuf);
    impl Drop for PrivateTemp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn host_operations_recheck_authority_and_share_one_cross_target_identity() {
        let temp = PrivateTemp(std::env::temp_dir().join(format!(
            "aw-host-operation-{}-{}", std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos(),
        )));
        aw_platform::ensure_private_dir(&temp.0).unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let owner = PrincipalId::new("internal:fixture:host-operation-owner").unwrap();
        let caller = PrincipalId::new("internal:fixture:host-operation-caller").unwrap();
        let binding = SessionBinding {
            working_directory: temp.0.clone(),
            tool_root: temp.0.clone(),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "fixture".into(),
            destination_fingerprint: "0".repeat(64),
        };
        let create = |title| {
            let (session, branch) = store.create(&owner, title, binding.clone()).unwrap();
            let bound = store
                .agent_binding(&owner, &session.id, &branch.id)
                .unwrap();
            let reference = format!(
                "/d:{}/i:{}/p:{}/a:{}",
                bound.domain_handle,
                bound.identity_handle,
                bound.project_handle,
                bound.agent_handle
            );
            (session, branch, bound, reference)
        };
        let (origin, _, origin_binding, origin_ref) = create("origin");
        let (target, _, _, target_ref) = create("target");
        let group = store
            .create_principal_group(
                &owner,
                Some(&origin_binding.domain_handle),
                "Host submitters",
                std::slice::from_ref(&caller),
            )
            .unwrap();
        let grant = |reference: &str, permissions| {
            let revision = store.agent_get(&owner, reference).unwrap().rev;
            store
                .agent_access_set_ref(
                    &owner,
                    reference,
                    &group.reference,
                    Some(permissions),
                    revision,
                )
                .unwrap()
        };
        grant(&origin_ref, AgentPermissions::VIEW_ONLY);
        let permissions = AgentPermissions {
            view: true,
            submit: true,
            control: true,
            ..Default::default()
        };
        grant(&target_ref, permissions);
        let epoch = store
            .workspace_writer(&owner, None, &target.workspace_id)
            .unwrap()
            .writer_epoch;
        let queue_request = |prepared: &PreparedAgentSend| ActorQueueRequest {
            request_id: prepared.request_id().to_owned(),
            session_id: prepared.session_id().to_owned(),
            branch_id: prepared.branch_id().to_owned(),
            recipient_site: "local".into(),
            sender: "r9g1a1g1".into(),
            message_id: 0,
            writer_epoch: epoch,
            target: QueueTarget::Auto,
            priority: 0,
        };
        let AgentSendStart::Prepared(send) = store
            .agent_send_prepare(
                &caller,
                &origin_ref,
                &target_ref,
                "revoked-send",
                "not accepted",
                None,
            )
            .unwrap()
        else {
            panic!("new send unexpectedly replayed")
        };
        let turn_ref = format!("{target_ref}/t:1");
        let AgentCancelStart::Prepared(cancel) = store
            .agent_cancel_prepare(&caller, &origin_ref, &turn_ref, "revoked-cancel", None)
            .unwrap()
        else {
            panic!("new cancel unexpectedly replayed")
        };

        // Preparation carries no surviving permission. Both original mutation
        // transactions must reject the revoked caller before publishing custody.
        grant(&target_ref, AgentPermissions::VIEW_ONLY);
        assert!(matches!(
            store.agent_send_accept(&owner, &send, queue_request(&send)),
            Err(Error::Denied(_))
        ));
        let control = ActorControlAdmission {
            request_id: cancel.request_id().to_owned(),
            input_request_id: "fixture-input".into(),
            session_id: cancel.session_id().to_owned(),
            branch_id: cancel.branch_id().to_owned(),
            writer_epoch: epoch,
            turn_id: cancel.turn_id(),
            sender: "r9g1a1g1".into(),
            target: "r9g1a1g1".into(),
            message_id: 2,
            action: ActorControlAction::CancelTurn,
        };
        assert!(matches!(
            store.actor_control_prepare_host(&owner, &cancel, control),
            Err(Error::Denied(_))
        ));
        assert!(store
            .actor_queue_list(&owner, &target.id)
            .unwrap()
            .is_empty());
        assert!(store
            .actor_control_list(&owner, &target.id)
            .unwrap()
            .is_empty());
        let locator_count = || {
            store
                .connection()
                .unwrap()
                .query_row(
                    "SELECT COUNT(*) FROM audit WHERE session_id=?1 AND action=?2",
                    params![origin.id, ACTION],
                    |row| row.get::<_, u64>(0),
                )
                .unwrap()
        };
        assert_eq!(locator_count(), 0);

        let revision = grant(&target_ref, permissions).rev;
        let prepare = || match store
            .agent_send_prepare(
                &caller,
                &origin_ref,
                &target_ref,
                "one-intent",
                "accepted once",
                Some(revision),
            )
            .unwrap()
        {
            AgentSendStart::Prepared(request) => request,
            AgentSendStart::Replay(_) => panic!("pre-acceptance request unexpectedly replayed"),
        };
        let first = prepare();
        let concurrent = prepare();
        let accepted = store
            .agent_send_accept(&owner, &first, queue_request(&first))
            .unwrap();
        let repeated = store
            .agent_send_accept(&owner, &concurrent, queue_request(&concurrent))
            .unwrap();
        assert_eq!(accepted, repeated);
        assert_eq!(locator_count(), 1);
        assert_eq!(store.actor_queue_list(&owner, &target.id).unwrap().len(), 1);

        // Origin lookup spans destination Sessions and both methods. Semantic
        // changes cannot escape the original receipt by deriving another ID.
        assert!(matches!(
            store.agent_send_prepare(
                &caller,
                &origin_ref,
                &origin_ref,
                "one-intent",
                "accepted once",
                Some(revision),
            ),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.agent_cancel_prepare(
                &caller,
                &origin_ref,
                &turn_ref,
                "one-intent",
                Some(revision),
            ),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.agent_send_prepare(
                &caller,
                &origin_ref,
                &target_ref,
                "one-intent",
                "changed text",
                Some(revision),
            ),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.agent_send_prepare(
                &caller,
                &origin_ref,
                &target_ref,
                "one-intent",
                "accepted once",
                None,
            ),
            Err(Error::Conflict(_))
        ));
        let AgentSendStart::Replay(replay) = store
            .agent_send_prepare(
                &caller,
                &origin_ref,
                &target_ref,
                "one-intent",
                "accepted once",
                Some(revision),
            )
            .unwrap()
        else {
            panic!("accepted intent lost its original receipt")
        };
        assert_eq!(replay, accepted);
        assert_eq!(locator_count(), 1);

        // Creation uses the same caller/origin/key namespace before any
        // destination publication or task preparation can occur.
        let create_context = crate::AgentCreateContext {
            current_project_ref: origin_ref.rsplit_once("/a:").unwrap().0.to_owned(),
            current_agent_ref: Some(origin_ref.clone()),
            binding: binding.clone(),
            auto_sandbox_ref: store.agent_get(&caller, &origin_ref).unwrap().sandbox_ref,
            request_id: None,
            execution_site: "local".into(),
        };
        assert!(matches!(
            store.host_agent_create(
                &caller,
                &origin_ref,
                "one-intent",
                &create_context,
                crate::AgentCreateRequest::default(),
            ),
            Err(Error::Conflict(_))
        ));
        assert_eq!(locator_count(), 1);

        let audit_count = || {
            store
                .connection()
                .unwrap()
                .query_row("SELECT COUNT(*) FROM audit", [], |row| row.get::<_, u64>(0))
                .unwrap()
        };
        let before_reads = audit_count();
        let expected = Some(HostOperationReceipt::Send {
            agent_ref: target_ref.clone(),
            receipt: accepted.clone(),
        });
        assert_eq!(
            store
                .host_operation_get(&caller, &origin_ref, "one-intent")
                .unwrap(),
            expected
        );
        // Neither a preflight nor an absent key is original accepted custody.
        for key in ["revoked-send", "revoked-cancel", "never-submitted"] {
            assert_eq!(
                store.host_operation_get(&caller, &origin_ref, key).unwrap(),
                None
            );
        }
        // Keys remain scoped to both the stable caller and original Agent.
        assert_eq!(
            store
                .host_operation_get(&owner, &origin_ref, "one-intent")
                .unwrap(),
            None
        );
        assert_eq!(
            store
                .host_operation_get(&caller, &target_ref, "one-intent")
                .unwrap(),
            None
        );
        assert_eq!(audit_count(), before_reads);
        assert_eq!(store.actor_queue_list(&owner, &target.id).unwrap().len(), 1);

        // Lookup needs current View only, and rechecks both ends on every call.
        grant(&target_ref, AgentPermissions::VIEW_ONLY);
        assert_eq!(
            store
                .host_operation_get(&caller, &origin_ref, "one-intent")
                .unwrap(),
            expected
        );
        grant(&target_ref, AgentPermissions::default());
        assert!(matches!(
            store.host_operation_get(&caller, &origin_ref, "one-intent"),
            Err(Error::Denied(_))
        ));
        grant(&target_ref, AgentPermissions::VIEW_ONLY);
        grant(&origin_ref, AgentPermissions::default());
        for key in ["one-intent", "never-submitted"] {
            assert!(matches!(
                store.host_operation_get(&caller, &origin_ref, key),
                Err(Error::Denied(_))
            ));
        }
        grant(&origin_ref, AgentPermissions::VIEW_ONLY);
        assert_eq!(
            store
                .host_operation_get(&caller, &origin_ref, "one-intent")
                .unwrap(),
            expected
        );

        // A same-text manager edit after drive selection replaces the queued payload.
        let creation = "private-child".parse().unwrap();
        let send_key = "follow-up".parse().unwrap();
        let child = store
            .host_agent_create(
                &owner,
                &origin_ref,
                "private-child",
                &create_context,
                Default::default(),
            )
            .unwrap();
        let request = aw_control::SendTextRequest {
            agent_ref: child.canonical_ref.parse().unwrap(),
            text: "review output".into(),
            expected_revision: None,
        };
        let AgentSendStart::Prepared(send) = store
            .child_send_prepare(&owner, &origin_ref, &creation, &send_key, &request)
            .unwrap()
        else {
            panic!("new child send unexpectedly replayed");
        };
        let accepted = store
            .agent_send_accept(&owner, &send, queue_request(&send))
            .unwrap();
        let recover =
            || store.pending_child_send(&owner, &origin_ref, &creation, &send_key, &request);
        let stale_parent = crate::AgentStateOrigin::new(&origin_ref, Some(epoch + 1));
        assert!(matches!(
            store.child_send_prepare(&owner, stale_parent, &creation, &send_key, &request),
            Ok(AgentSendStart::Replay(view)) if view == accepted
        ));
        assert!(matches!(
            store.pending_child_send(&owner, stale_parent, &creation, &send_key, &request),
            Err(Error::Conflict(_))
        ));
        let (receipt, proof) = recover().unwrap();
        assert_eq!(receipt, accepted);
        let proof = proof.unwrap();
        let canonical =
            crate::stable_user_principal(&store.known_user(&owner).unwrap().user_id).unwrap();
        {
            let connection = store.connection().unwrap();
            let verify = |receiver| {
                proof.require_receiver(
                    &store,
                    &connection,
                    receiver,
                    send.session_id(),
                    send.branch_id(),
                    connection.process.as_ref().unwrap().store_generation,
                )
            };
            verify(&canonical).unwrap();
            assert!(matches!(verify(&owner), Err(Error::Denied(_))));
            assert!(matches!(verify(&caller), Err(Error::Denied(_))));
        }
        let edited = store
            .actor_queue_update(
                &owner,
                send.session_id(),
                send.request_id(),
                epoch,
                receipt.revision,
                &request.text,
                receipt.priority,
            )
            .unwrap();
        assert!(matches!(
            proof.require_original(&edited),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(recover(), Err(Error::Conflict(_))));

        // A retained receipt survives grant changes and restore. Its earlier
        // preparation must never drive a Turn under replacement authority.
        grant(&origin_ref, permissions);
        let AgentSendStart::Prepared(bound) = store
            .agent_send_prepare(&caller, &origin_ref, &origin_ref, "bound", "original", None)
            .unwrap()
        else {
            panic!("new direct send");
        };
        let receipt = store
            .agent_send_accept(&owner, &bound, queue_request(&bound))
            .unwrap();
        let authorize = || {
            let connection = store.connection().unwrap();
            bound.require_bound_owner(
                &store,
                &connection,
                &caller,
                bound.session_id(),
                bound.branch_id(),
                connection.process.as_ref().unwrap().store_generation,
            )
        };
        authorize().unwrap();

        // The Action has no foreground drive right. Regrant and a restored
        // copy of the original grant cannot accept an outstanding release.
        struct Post;
        impl Action for Post {
            type Context<'a> = ();
            type Input = ();
            type Output = ();
            async fn run(&self, _: (), _: ()) -> Result<()> {
                unreachable!("Store must not invoke an Action")
            }
        }
        let registry = aw_agent_core::ExtensionRegistry::new();
        let post = registry
            .register("fixture", None, |r| {
                r.action(
                    "post",
                    aw_agent_core::ComponentVersion::new("v1", 1)?,
                    "Post",
                    "",
                    std::sync::Arc::new(Post),
                )
            })
            .unwrap();
        let release = |key: &str| {
            store.action_send_prepare(
                &caller,
                &origin_ref,
                &key.parse().unwrap(),
                "message",
                None,
                Some(epoch),
                &registry.snapshot().unwrap(),
                &post,
            )
        };
        let AgentSendStart::Prepared(pending) = release("pending").unwrap() else {
            panic!("new Action send");
        };
        let accept = |send| store.agent_send_accept(&owner, send, queue_request(send));
        let AgentSendStart::Prepared(sent) = release("sent").unwrap() else {
            panic!("new Action send");
        };
        let original = accept(&sent).unwrap();
        let snapshot = temp.0.join("bound.sqlite3");
        store.backup(&snapshot).unwrap();
        grant(&origin_ref, AgentPermissions::default());
        assert!(matches!(release("sent"), Err(Error::Denied(_))));
        grant(&origin_ref, AgentPermissions::VIEW_ONLY);
        assert!(matches!(authorize(), Err(Error::Denied(_))));
        assert!(matches!(release("sent"), Ok(AgentSendStart::Replay(r)) if r == original));
        assert!(matches!(release("new"), Err(Error::Denied(_))));
        grant(&origin_ref, permissions);
        assert!(matches!(authorize(), Err(Error::Denied(_))));
        assert!(matches!(accept(&pending), Err(Error::Denied(_))));
        store.restore_backup(&snapshot).unwrap();
        assert!(matches!(authorize(), Err(Error::Conflict(_))));
        assert!(matches!(accept(&pending), Err(Error::Conflict(_))));
        let verify = |version| {
            store.action_send_receipt(
                &caller,
                &origin_ref,
                &"sent".parse().unwrap(),
                "message",
                None,
                &DefinitionName {
                    extension: "fixture".into(),
                    id: "post".into(),
                    version: aw_agent_core::ComponentVersion::new("v1", version).unwrap(),
                },
            )
        };
        assert_eq!(verify(1).unwrap(), Some(original));
        assert!(matches!(verify(2), Err(Error::Conflict(_))));
        assert!(store.agent_send_replay(&pending).unwrap().is_none());
        assert_eq!(store.agent_send_replay(&bound).unwrap(), Some(receipt));

        // Deliberately broken retained facts must be errors, never an absent
        // operation that could be mistaken for permission to submit again.
        let append_locator = |locator: &Locator| {
            audit_with_security_metadata(
                &store.connection().unwrap(),
                &origin.id,
                &caller,
                ACTION,
                serde_json::to_value(locator).unwrap(),
                None,
            )
            .unwrap();
        };
        let mut dangling = first.operation.locator.clone();
        dangling.request_id = operation_request_id(
            &dangling.caller_user,
            &origin.id,
            &dangling.origin_branch,
            "dangling",
        )
        .unwrap();
        append_locator(&dangling);
        assert!(matches!(
            store.host_operation_get(&caller, &origin_ref, "dangling"),
            Err(Error::Storage(_))
        ));
        let mut malformed = dangling.clone();
        malformed.request_id = operation_request_id(
            &malformed.caller_user,
            &origin.id,
            &malformed.origin_branch,
            "malformed",
        )
        .unwrap();
        malformed.fingerprint.clear();
        append_locator(&malformed);
        assert!(matches!(
            store.host_operation_get(&caller, &origin_ref, "malformed"),
            Err(Error::Storage(_))
        ));
        append_locator(&first.operation.locator);
        let before_broken_read = audit_count();
        assert!(matches!(
            store.host_operation_get(&caller, &origin_ref, "one-intent"),
            Err(Error::Storage(_))
        ));
        assert_eq!(audit_count(), before_broken_read);
        assert_eq!(store.actor_queue_list(&owner, &target.id).unwrap().len(), 1);
    }
}
