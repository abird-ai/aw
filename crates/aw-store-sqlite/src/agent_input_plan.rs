//! Mutable host-staged Agent input plan.
//!
//! Staged drafts are host state with one owner-local revision. Runtime custody
//! stays in ActorQueue/AuthoritySteer after the later Send boundary.

mod draft;
mod inspection;
pub use inspection::{AgentInputPlanView, AgentInputSummary, AgentInputText};

use crate::{
    actor_queue, agent_owner, db, host_operation::HostInputOperation, now, session_in,
    workspace_writer, AgentPermission, AgentPermissions, Error, PrincipalId, Result, SecretStore,
    SessionStore,
};
use getrandom::fill;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use zeroize::Zeroizing;

const MAX_ITEMS: usize = 256;
const MAX_TEXT_BYTES: usize = 64 * 1024;
const ORDER_STEP: i64 = 1024;
const REBALANCE_SHIFT: i64 = 1_000_000_000;

pub use aw_agent_core::Intent as AgentInputIntent;

pub(crate) trait StoredIntent: Sized {
    fn stored(&self) -> (&'static str, Option<u64>);
    fn from_stored(kind: &str, turn: Option<u64>) -> Result<Self>;
    fn control_target(&self) -> Result<(u64, aw_agent_core::AuthorityBoundaryKind)>;
    fn permission(&self, operation: AgentInputMutationOperation) -> AgentPermission;
}
impl StoredIntent for AgentInputIntent {
    fn stored(&self) -> (&'static str, Option<u64>) {
        match self {
            Self::Followup { after } => ("followup", *after),
            Self::Steer { turn } => ("steer", Some(*turn)),
            Self::Interrupt { turn } => ("interrupt", Some(*turn)),
        }
    }

    fn from_stored(kind: &str, turn: Option<u64>) -> Result<Self> {
        match (kind, turn) {
            ("followup", after) => Ok(Self::Followup { after }),
            ("steer", Some(turn)) if turn > 0 => Ok(Self::Steer { turn }),
            ("interrupt", Some(turn)) if turn > 0 => Ok(Self::Interrupt { turn }),
            _ => Err(Error::Storage("invalid staged Agent input intent")),
        }
    }

    fn control_target(&self) -> Result<(u64, aw_agent_core::AuthorityBoundaryKind)> {
        use aw_agent_core::AuthorityBoundaryKind;
        match *self {
            Self::Steer { turn } => Ok((turn, AuthorityBoundaryKind::Steer)),
            Self::Interrupt { turn } => Ok((turn, AuthorityBoundaryKind::Interrupt)),
            Self::Followup { .. } => Err(Error::Denied("a follow-up is not a staged control")),
        }
    }

    fn permission(&self, operation: AgentInputMutationOperation) -> AgentPermission {
        match self {
            Self::Followup { .. } if operation == AgentInputMutationOperation::Send => {
                AgentPermission::Submit
            }
            Self::Followup { .. } => AgentPermission::Contribute,
            Self::Steer { .. } | Self::Interrupt { .. } => AgentPermission::Control,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentInputAdd {
    pub text: String,
    pub intent: AgentInputIntent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentInputEdit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<AgentInputIntent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentInputPlanItem {
    pub id: String,
    pub text: String,
    pub intent: AgentInputIntent,
    pub creator: String,
    pub source: String,
    pub last_editor: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentInputPlanSnapshot {
    pub agent_ref: String,
    pub inputs_rev: u64,
    pub items: Vec<AgentInputPlanItem>,
}

#[derive(Clone, PartialEq, Eq)]
struct StoredItem {
    id: String,
    intent: AgentInputIntent,
    order: i64,
    creator: String,
    last_editor: String,
    payload_ref: String,
    payload_sha256: String,
    created_at: i64,
    updated_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentInputMutationState {
    Prepared,
    Applied,
    Rejected,
    Unknown,
}

impl AgentInputMutationState {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Prepared => "prepared",
            Self::Applied => "applied",
            Self::Rejected => "rejected",
            Self::Unknown => "unknown",
        }
    }

    fn parse(value: &str) -> Result<Self> {
        match value {
            "prepared" => Ok(Self::Prepared),
            "applied" => Ok(Self::Applied),
            "rejected" => Ok(Self::Rejected),
            "unknown" => Ok(Self::Unknown),
            _ => Err(Error::Storage("invalid staged Agent input replay state")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentInputMutationOperation {
    Add,
    Edit,
    Delete,
    Send,
}

impl AgentInputMutationOperation {
    fn as_str(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Edit => "edit",
            Self::Delete => "delete",
            Self::Send => "send",
        }
    }
}

/// Original mutation custody, without plaintext or a mutable plan snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentInputMutationReceipt {
    pub agent_ref: String,
    pub request_id: String,
    pub operation: AgentInputMutationOperation,
    pub state: AgentInputMutationState,
    pub resulting_revision: Option<u64>,
    pub input_ids: Vec<String>,
}

impl AgentInputMutationReceipt {
    /// Read whether the original Runtime applied a single published steer.
    /// The Send receipt records publication; delivery has its own durable fact.
    pub fn steer_state(
        &self,
        store: &SessionStore,
        actor: &PrincipalId,
        session: &str,
        turn: u64,
    ) -> Result<crate::AuthoritySteerState> {
        self.steer_fact(store, actor, session, turn)
            .map(|fact| fact.state)
    }

    /// Resolve one published steer under current custody.
    pub fn steer_fact(
        &self,
        store: &SessionStore,
        actor: &PrincipalId,
        session: &str,
        turn: u64,
    ) -> Result<crate::AuthoritySteerFact> {
        self.control_fact(store, actor, session, &AgentInputIntent::Steer { turn })
    }

    pub(crate) fn control_request(&self, intent: &AgentInputIntent) -> Result<(u64, String)> {
        let [id] = self.input_ids.as_slice() else {
            return Err(Error::Conflict("expected a single staged control"));
        };
        let (turn, _) = intent.control_target()?;
        if self.operation != AgentInputMutationOperation::Send
            || self.state != AgentInputMutationState::Applied
        {
            return Err(Error::Conflict("staged Send has not been published"));
        }
        let request = runtime_request_id(&self.request_id, &self.agent_ref, id, intent.stored().0);
        Ok((turn, request))
    }

    /// Inspect one published steer or interrupt by its original intent and Turn.
    pub fn control_fact(
        &self,
        store: &SessionStore,
        actor: &PrincipalId,
        session: &str,
        intent: &AgentInputIntent,
    ) -> Result<crate::AuthoritySteerFact> {
        let (turn, request) = self.control_request(intent)?;
        let fact = store.authority_steer_fact(actor, session, &request)?;
        if fact.request.turn_id != turn
            || fact.request.canonical_target != format!("{}/t:{turn}", self.agent_ref)
        {
            return Err(Error::Conflict("control belongs to a different Turn"));
        }
        Ok(fact)
    }
}

struct MutationReceipt {
    actor_user: String,
    request_id: String,
    operation: String,
    fingerprint: String,
    session: String,
    branch: String,
    state: AgentInputMutationState,
    resulting_inputs_rev: Option<u64>,
    result_json: String,
}

pub struct AgentInputSendControl {
    pub request_id: String,
    pub turn: u64,
    pub boundary: aw_agent_core::AuthorityBoundaryKind,
    text: Zeroizing<String>,
}

impl AgentInputSendControl {
    pub fn text(&self) -> &str {
        self.text.as_str()
    }
}

/// A full-plan host call binds its actual origin and the literal selector.
/// A bare canonical ref keeps the trusted direct Store API and its v1 receipts.
#[derive(Clone, Copy)]
pub struct AgentInputTarget<'a> {
    origin: Option<crate::AgentStateOrigin<'a>>,
    reference: &'a str,
}

impl<'a> AgentInputTarget<'a> {
    /// A trusted origin epoch fences fresh changes, including Send.
    /// The live recipient must independently match the prepared writer.
    pub fn bound(origin: impl Into<crate::AgentStateOrigin<'a>>, reference: &'a str) -> Self {
        Self {
            origin: Some(origin.into()),
            reference,
        }
    }

    fn writers_in(self, c: &Connection, session: &str) -> Result<workspace_writer::InputWriters> {
        workspace_writer::InputWriters::capture(c, session, self.canonical(), self.origin)
    }

    fn origin_ref(self) -> Option<&'a str> {
        self.origin.map(|origin| origin.reference)
    }

    pub fn canonical(self) -> &'a str {
        if self.reference == "." {
            self.origin_ref().unwrap_or(self.reference)
        } else {
            self.reference
        }
    }

    fn view_in(
        self,
        connection: &Connection,
        actor: &PrincipalId,
    ) -> Result<(String, String, AgentPermissions)> {
        plan_view_in(connection, actor, self.origin_ref(), self.canonical())
    }
}

/// Only the target's effective permissions apply to the plan, and only
/// within this snapshot. Binding and publication each resolve them anew.
fn plan_view_in(
    connection: &Connection,
    actor: &PrincipalId,
    origin: Option<&str>,
    target: &str,
) -> Result<(String, String, AgentPermissions)> {
    if let Some(origin) = origin.filter(|origin| *origin != target) {
        agent_owner::view_for_ref(connection, actor, origin)?;
    }
    let (session, branch, access) = agent_owner::view_for_ref(connection, actor, target)?;
    Ok((session, branch, access.effective_permissions))
}

impl<'a, T: AsRef<str> + ?Sized> From<&'a T> for AgentInputTarget<'a> {
    fn from(reference: &'a T) -> Self {
        Self {
            origin: None,
            reference: reference.as_ref(),
        }
    }
}

/// Borrowed from the original live Input owner. The target and open Store
/// must match the prepared Send, not just the owner, site and writer epoch.
#[derive(Clone, Copy)]
pub struct InputOwnerBinding<'a> {
    pub(crate) store: &'a SessionStore,
    pub(crate) session: &'a str,
    pub(crate) branch: &'a str,
    pub owner: &'a PrincipalId,
    pub execution_site: &'a str,
    pub writer_epoch: u64,
}

impl<'a> InputOwnerBinding<'a> {
    pub fn new(
        store: &'a SessionStore,
        owner: &'a PrincipalId,
        session: &'a str,
        branch: &'a str,
        execution_site: &'a str,
        writer_epoch: u64,
    ) -> Self {
        Self {
            store,
            owner,
            session,
            branch,
            execution_site,
            writer_epoch,
        }
    }

    pub fn bind(
        self,
        actor: &PrincipalId,
        prepared: PreparedAgentInputSend,
    ) -> Result<PreparedAgentInputSend> {
        if self.session != prepared.session || self.branch != prepared.branch {
            return Err(Error::Denied("live Input owner belongs to another Agent"));
        }
        self.store.agent_inputs_bind_send_runtime(
            actor,
            prepared,
            self.owner.clone(),
            self.execution_site,
            self.writer_epoch,
        )
    }
}

pub struct PreparedAgentInputSend {
    source: aw_agent_core::input_history::Source,
    web_receipt: Option<u64>,
    store: SessionStore,
    caller: PrincipalId,
    host: Option<HostInputOperation>,
    bound_origin: Option<String>,
    canonical_ref: String,
    session: String,
    branch: String,
    actor_user: String,
    request_id: String,
    fingerprint: String,
    expected_rev: u64,
    selected: Vec<StoredItem>,
    control: Option<AgentInputSendControl>,
    runtime_owner: Option<PrincipalId>,
    recipient_site: Option<String>,
    writers: workspace_writer::InputWriters,
    prepared_control: Option<crate::AuthoritySteerFact>,
}

impl PreparedAgentInputSend {
    /// Private evidence for the selected text. Never used to authorize Send.
    pub fn with_followup_source(mut self, source: aw_agent_core::input_history::Source) -> Self {
        self.source = source;
        self
    }

    /// Trusted host registration for a fresh private browser Followup, not a grant.
    pub fn with_web_followup_receipt(mut self, receipt: u64) -> Self {
        self.web_receipt = Some(receipt);
        self
    }

    pub(crate) fn is_native_followup(&self) -> bool {
        self.self_authored_input()
            .is_some_and(|i| matches!(i.intent, AgentInputIntent::Followup { after: None }))
            && self.web_receipt.is_none()
    }

    fn self_authored_input(&self) -> Option<&StoredItem> {
        let [item] = self.selected.as_slice() else {
            return None;
        };
        (self.host.is_some()
            && self.bound_origin.as_deref() == Some(self.canonical_ref.as_str())
            && item.creator == self.actor_user
            && item.last_editor == self.actor_user)
            .then_some(item)
    }

    fn require_scope(
        &self,
        store: &SessionStore,
        actor: &PrincipalId,
        connection: &Connection,
    ) -> Result<()> {
        if !store.shares_owner(&self.store) {
            return Err(Error::Denied(
                "prepared Input Send belongs to another live Store owner",
            ));
        }
        if crate::user_for_principal(connection, actor)?.as_deref()
            != Some(self.actor_user.as_str())
            || (actor != &self.caller
                && crate::user_for_principal(connection, &self.caller)?.as_deref()
                    != Some(self.actor_user.as_str()))
        {
            return Err(Error::Denied("prepared Input Send caller identity changed"));
        }
        Ok(())
    }

    /// Settlement follows the exact original locator and selected drafts,
    /// not the caller's current permission to inspect or submit them.
    fn control_receipt_in(&self, connection: &Connection) -> Result<MutationReceipt> {
        if let Some(host) = &self.host {
            host.require_recorded_in(connection)?;
        }
        let receipt = receipt_in(connection, &self.actor_user, &self.request_id)?.ok_or(
            Error::Storage("Agent input Send mutation receipt disappeared"),
        )?;
        validate_replay(
            &receipt,
            "send",
            &self.fingerprint,
            &self.session,
            &self.branch,
        )?;
        if receipt.result_json != send_result_json(&self.selected)? {
            return Err(Error::Storage(
                "Agent input Send selection differs from original",
            ));
        }
        Ok(receipt)
    }

    /// Recheck the same ordered selection at both live binding and publication.
    /// A revoked origin prevents new work, not settlement of existing custody.
    fn require_live_in(
        &self,
        store: &SessionStore,
        actor: &PrincipalId,
        connection: &Connection,
        owner: &PrincipalId,
        epoch: u64,
    ) -> Result<(String, String)> {
        self.require_scope(store, actor, connection)?;
        if let Some(host) = &self.host {
            host.check_in(store, actor, connection)?;
        }
        let (session, branch, permissions) = plan_view_in(
            connection,
            actor,
            self.bound_origin.as_deref(),
            &self.canonical_ref,
        )?;
        if session != self.session || branch != self.branch {
            return Err(Error::Conflict("Agent input Send target changed"));
        }
        require_open(connection, &session, &branch)?;
        require_rev(
            plan_rev(connection, &session, &branch)?,
            Some(self.expected_rev),
        )?;
        crate::actor_admission::require_owner_epoch_in(connection, owner, &session, epoch)?;
        self.writers.require_live_in(connection, epoch)?;
        let turns = PlanTurns::read(connection, &session, &branch)?;
        // Ordinary Followups may target a past Turn. Browser delivery requires its live Run.
        if let Some(seq) = self.web_receipt {
            let Some(AgentInputIntent::Followup { after: Some(after) }) =
                self.self_authored_input().map(|item| &item.intent)
            else {
                return Err(Error::Denied(
                    "browser delivery requires a single Turn-bound self Followup",
                ));
            };
            if actor != &self.caller || actor != owner || turns.active != Some(*after) {
                return Err(Error::Conflict("original browser Turn or owner changed"));
            }
            let linked: bool = db(connection.query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM web_requests w JOIN runs r ON r.id=w.native_run_id
                    WHERE w.seq=?1 AND w.actor=?2 AND w.session_id=?3 AND w.branch_id=?4
                      AND w.state='accepted' AND r.session_id=w.session_id AND r.branch_id=w.branch_id
                      AND r.turn_id=?5 AND r.status='running' AND r.produced_from_writer_epoch=?6)",
                params![seq, actor.as_str(), session, branch, after, epoch],
                |row| row.get(0),
            ))?;
            if !linked {
                return Err(Error::Conflict("original browser receipt no longer active"));
            }
        }
        let mut current = load_items(connection, &session, &branch)?.into_iter();
        for item in &self.selected {
            if !current.any(|candidate| &candidate == item) {
                return Err(Error::Conflict("staged Agent input selection changed"));
            }
            item.require_send(permissions, &self.actor_user, &turns)?;
        }
        Ok((session, branch))
    }

    pub fn canonical_ref(&self) -> &str {
        &self.canonical_ref
    }

    /// For the original coordinator after an unsuccessful publication.
    /// Absent, inaccessible or uncertain evidence never permits withdrawal.
    pub fn require_unpublished_control(&self) -> Result<()> {
        let fact = self
            .prepared_control
            .as_ref()
            .ok_or(Error::Conflict("Input Send lacks Prepared control"))?;
        let mut guard = self.store.connection()?;
        let connection = db(guard.transaction())?;
        if self.control_receipt_in(&connection)?.state == AgentInputMutationState::Prepared {
            return crate::actor_authority_steer::require_prepared_in(&connection, fact);
        }
        Err(Error::Conflict(
            "Input Send publication not known to be pending; inspect original receipt",
        ))
    }

    pub fn control(&self) -> Option<&AgentInputSendControl> {
        self.control.as_ref()
    }
}

pub enum AgentInputSendStart {
    Replay(AgentInputPlanSnapshot),
    Prepared(Box<PreparedAgentInputSend>),
}

pub enum HostAgentInputSendStart {
    Replay(AgentInputMutationReceipt),
    Prepared(Box<PreparedAgentInputSend>),
}

enum InputSendPreparation<T> {
    Replay(T),
    Prepared(Box<PreparedAgentInputSend>),
}

trait MutationProjection {
    type Output;
    type Captured;
    fn capture(
        connection: &Connection,
        store: &SessionStore,
        actor: &PrincipalId,
        host: Option<&HostInputOperation>,
    ) -> Result<Self::Captured>;
    fn finish(
        store: &SessionStore,
        actor: &PrincipalId,
        target: AgentInputTarget<'_>,
        captured: Self::Captured,
    ) -> Result<Self::Output>;
}

struct PlanProjection;
impl MutationProjection for PlanProjection {
    type Output = AgentInputPlanSnapshot;
    type Captured = ();
    fn capture(
        _: &Connection,
        _: &SessionStore,
        _: &PrincipalId,
        _: Option<&HostInputOperation>,
    ) -> Result<()> {
        Ok(())
    }
    fn finish(
        store: &SessionStore,
        actor: &PrincipalId,
        target: AgentInputTarget<'_>,
        _: (),
    ) -> Result<Self::Output> {
        store.agent_inputs_list(actor, target)
    }
}

struct ReceiptProjection;
impl MutationProjection for ReceiptProjection {
    type Output = AgentInputMutationReceipt;
    type Captured = AgentInputMutationReceipt;
    fn capture(
        connection: &Connection,
        store: &SessionStore,
        actor: &PrincipalId,
        host: Option<&HostInputOperation>,
    ) -> Result<Self::Captured> {
        host.ok_or(Error::Protocol(
            "shared Input mutation lacks its origin binding",
        ))?
        .receipt_in(store, actor, connection)
    }
    fn finish(
        _: &SessionStore,
        _: &PrincipalId,
        _: AgentInputTarget<'_>,
        captured: Self::Captured,
    ) -> Result<Self::Output> {
        Ok(captured)
    }
}

pub(crate) fn ensure_for_agent(connection: &Connection, session: &str, branch: &str) -> Result<()> {
    db(connection.execute(
        "INSERT INTO agent_input_plans(session_id,branch_id,inputs_rev)
         VALUES(?1,?2,1) ON CONFLICT(session_id,branch_id) DO NOTHING",
        params![session, branch],
    ))?;
    Ok(())
}

fn staged_text<'a>(bytes: &'a [u8], digest: &str) -> Result<&'a str> {
    if bytes.is_empty() || bytes.len() > MAX_TEXT_BYTES {
        return Err(Error::Storage(
            "staged Agent input payload exceeds its bound",
        ));
    }
    if actor_queue::hash_payload(bytes) != digest {
        return Err(Error::Storage(
            "staged Agent input payload digest no longer matches",
        ));
    }
    std::str::from_utf8(bytes)
        .map_err(|_| Error::Storage("staged Agent input payload is not UTF-8"))
}

pub(crate) fn validate_text(text: &str) -> Result<()> {
    if text.is_empty()
        || text.len() > MAX_TEXT_BYTES
        || text.contains('\0')
        || text
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(Error::Denied(
            "staged Agent input text must contain 1..65536 safe bytes",
        ));
    }
    Ok(())
}

fn validate_request_id(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 128
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-:".contains(&byte))
    {
        return Err(Error::Denied(
            "invalid staged Agent input mutation identity",
        ));
    }
    Ok(())
}

fn mutation_fingerprint(
    operation: &str,
    target: AgentInputTarget<'_>,
    semantic: serde_json::Value,
) -> Result<String> {
    let mut request = serde_json::json!({
        "version":1,
        "operation":operation,
        "agent":target.canonical(),
        "semantic":null,
    });
    if let Some(origin) = target.origin_ref() {
        request["origin"] = origin.into();
        request["reference"] = target.reference.into();
    }
    request["semantic"] = semantic;
    let mut hash = Sha256::new();
    hash.update(b"aw-agent-input-mutation-v1\0");
    serde_json::to_writer(&mut hash, &request)
        .map_err(|_| Error::Storage("cannot encode staged Agent input mutation fingerprint"))?;
    Ok(format!("{:x}", hash.finalize()))
}

fn receipt_in(
    connection: &Connection,
    actor_user: &str,
    request_id: &str,
) -> Result<Option<MutationReceipt>> {
    let row: Option<(String, String, String, String, String, String, Option<u64>, String)> = db(
        connection
            .query_row(
                "SELECT operation,fingerprint,session_id,branch_id,state,\n                        actor_user_id,resulting_inputs_rev,result_json\n                 FROM agent_input_mutation_replay\n                 WHERE actor_user_id=?1 AND request_id=?2",
                params![actor_user, request_id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                    ))
                },
            )
            .optional(),
    )?;
    row.map(
        |(operation, fingerprint, session, branch, state, stored_actor, rev, result_json)| {
            Ok(MutationReceipt {
                actor_user: stored_actor,
                request_id: request_id.to_owned(),
                operation,
                fingerprint,
                session,
                branch,
                state: AgentInputMutationState::parse(&state)?,
                resulting_inputs_rev: rev,
                result_json,
            })
        },
    )
    .transpose()
}

pub(crate) fn has_mutation_receipt_in(
    connection: &Connection,
    actor_user: &str,
    request_id: &str,
) -> Result<bool> {
    db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM agent_input_mutation_replay WHERE actor_user_id=?1 AND request_id=?2)",
        params![actor_user, request_id], |row| row.get(0),
    ))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn host_mutation_receipt_in(
    connection: &Connection,
    actor_user: &str,
    request_id: &str,
    canonical_ref: &str,
    operation: AgentInputMutationOperation,
    fingerprint: &str,
    session: &str,
    branch: &str,
) -> Result<(AgentInputMutationReceipt, serde_json::Value)> {
    let receipt = receipt_in(connection, actor_user, request_id)?.ok_or(Error::Storage(
        "host Input locator lost its original mutation receipt",
    ))?;
    validate_replay(&receipt, operation.as_str(), fingerprint, session, branch)?;
    let valid_revision = match receipt.state {
        AgentInputMutationState::Applied => receipt.resulting_inputs_rev.is_some_and(|rev| rev > 0),
        _ => receipt.resulting_inputs_rev.is_none(),
    };
    if !valid_revision
        || (operation != AgentInputMutationOperation::Send
            && receipt.state != AgentInputMutationState::Applied)
    {
        return Err(Error::Storage("invalid original Input mutation state"));
    }
    let result: serde_json::Value = serde_json::from_str(&receipt.result_json)
        .map_err(|_| Error::Storage("invalid original Input mutation result"))?;
    let ids = match operation {
        AgentInputMutationOperation::Add | AgentInputMutationOperation::Delete => result
            .get("ids")
            .and_then(serde_json::Value::as_array)
            .ok_or(Error::Storage("Input mutation result lacks IDs"))?
            .iter()
            .map(|value| value.as_str())
            .collect::<Vec<_>>(),
        AgentInputMutationOperation::Edit => {
            vec![result.get("id").and_then(serde_json::Value::as_str)]
        }
        AgentInputMutationOperation::Send => result
            .get("sent")
            .and_then(serde_json::Value::as_array)
            .ok_or(Error::Storage("Input Send result lacks selected IDs"))?
            .iter()
            .map(|value| value.get("id").and_then(serde_json::Value::as_str))
            .collect::<Vec<_>>(),
    };
    if ids.is_empty() || ids.len() > MAX_ITEMS {
        return Err(Error::Storage(
            "original Input mutation ID count exceeds bound",
        ));
    }
    let input_ids = ids
        .into_iter()
        .map(|id| {
            id.filter(|id| {
                id.len() == 66
                    && id.starts_with("q:")
                    && id[2..]
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            })
            .map(str::to_owned)
            .ok_or(Error::Storage("invalid original Input ID"))
        })
        .collect::<Result<Vec<_>>>()?;
    if input_ids.iter().collect::<BTreeSet<_>>().len() != input_ids.len() {
        return Err(Error::Storage("duplicate original Input mutation ID"));
    }
    Ok((
        AgentInputMutationReceipt {
            agent_ref: canonical_ref.to_owned(),
            request_id: receipt.request_id,
            operation,
            state: receipt.state,
            resulting_revision: receipt.resulting_inputs_rev,
            input_ids,
        },
        result,
    ))
}

fn validate_replay(
    receipt: &MutationReceipt,
    operation: &str,
    fingerprint: &str,
    session: &str,
    branch: &str,
) -> Result<()> {
    if receipt.operation != operation
        || receipt.fingerprint != fingerprint
        || receipt.session != session
        || receipt.branch != branch
    {
        return Err(Error::Conflict(
            "staged Agent input request identity was reused with changed semantics",
        ));
    }
    Ok(())
}

fn replay_state_in(
    connection: &Connection,
    actor_user: &str,
    request_id: &str,
    operation: &str,
    fingerprint: &str,
    session: &str,
    branch: &str,
) -> Result<Option<AgentInputMutationState>> {
    let Some(receipt) = receipt_in(connection, actor_user, request_id)? else {
        return Ok(None);
    };
    validate_replay(&receipt, operation, fingerprint, session, branch)?;
    Ok(Some(receipt.state))
}

fn insert_receipt_in(
    connection: &Connection,
    receipt: &MutationReceipt,
    note: Option<&str>,
) -> Result<()> {
    let when = now();
    db(connection.execute(
        "INSERT INTO agent_input_mutation_replay(\n             actor_user_id,request_id,operation,fingerprint,session_id,branch_id,state,\n             resulting_inputs_rev,result_json,note,created_at,updated_at\n         ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11)",
        params![
            receipt.actor_user,
            receipt.request_id,
            receipt.operation,
            receipt.fingerprint,
            receipt.session,
            receipt.branch,
            receipt.state.as_str(),
            receipt.resulting_inputs_rev,
            receipt.result_json,
            note,
            when
        ],
    ))?;
    Ok(())
}

fn transition_receipt_in(
    connection: &Connection,
    expected: &MutationReceipt,
    state: AgentInputMutationState,
    resulting_inputs_rev: Option<u64>,
    note: Option<&str>,
) -> Result<()> {
    let changed = db(connection.execute(
        "UPDATE agent_input_mutation_replay
         SET state=?1,resulting_inputs_rev=?2,note=?3,updated_at=?4
         WHERE actor_user_id=?5 AND request_id=?6 AND operation=?7 AND fingerprint=?8
           AND session_id=?9 AND branch_id=?10 AND state=?11 AND result_json=?12",
        params![
            state.as_str(),
            resulting_inputs_rev,
            note,
            now(),
            expected.actor_user,
            expected.request_id,
            expected.operation,
            expected.fingerprint,
            expected.session,
            expected.branch,
            expected.state.as_str(),
            expected.result_json,
        ],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict(
            "staged Agent input mutation receipt changed concurrently",
        ));
    }
    Ok(())
}

fn mint_id() -> Result<String> {
    let mut entropy = [0u8; 32];
    fill(&mut entropy).map_err(|_| Error::Storage("OS randomness unavailable for staged input"))?;
    Ok(format!("q:{:x}", Sha256::digest(entropy)))
}

fn canonical_principal(domain: &str, user: &str) -> String {
    format!("/d:{domain}/i:{user}")
}

fn require_open(connection: &Connection, session: &str, branch: &str) -> Result<()> {
    let (lifecycle, _) =
        agent_owner::lifecycle(connection, agent_owner::AgentKey::new(session, branch))?;
    if lifecycle != "open" {
        return Err(Error::Conflict(
            "staged Agent input plan is frozen after close begins",
        ));
    }
    Ok(())
}

struct PlanTurns {
    next: u64,
    active: Option<u64>,
}

impl PlanTurns {
    fn read(connection: &Connection, session: &str, branch: &str) -> Result<Self> {
        let next = session_in(connection, session)?.next_turn;
        let active: Option<u64> = db(connection
            .query_row(
                "SELECT r.turn_id
                 FROM branches b JOIN runs r ON r.id=b.active_run
                 WHERE b.session_id=?1 AND b.id=?2
                   AND r.session_id=?1 AND r.branch_id=?2 AND r.status='running'",
                params![session, branch],
                |row| row.get(0),
            )
            .optional())?;
        Ok(Self { next, active })
    }

    fn validate(&self, intent: &AgentInputIntent) -> Result<()> {
        match intent {
            AgentInputIntent::Followup { after: None } => Ok(()),
            AgentInputIntent::Followup { after: Some(turn) } if *turn > 0 && *turn < self.next => {
                Ok(())
            }
            AgentInputIntent::Steer { turn } | AgentInputIntent::Interrupt { turn }
                if self.active == Some(*turn) =>
            {
                Ok(())
            }
            AgentInputIntent::Followup { .. } => {
                Err(Error::Conflict("followup target Turn is not yet known"))
            }
            AgentInputIntent::Steer { .. } | AgentInputIntent::Interrupt { .. } => Err(
                Error::Conflict("steer/interrupt target is not the exact active Turn"),
            ),
        }
    }
}

fn plan_rev(connection: &Connection, session: &str, branch: &str) -> Result<u64> {
    db(connection.query_row(
        "SELECT inputs_rev FROM agent_input_plans WHERE session_id=?1 AND branch_id=?2",
        params![session, branch],
        |row| row.get(0),
    ))
}

/// Staged drafts, not Inputs already transferred to runtime custody.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct AgentInputPlanSummary {
    pub inputs_rev: u64,
    pub staged: usize,
}

/// Same origin and target View gates as plan_view_in; no payloads or item metadata.
pub(crate) fn summary_in(
    connection: &Connection,
    authority: &crate::turn_observation::ReadAuthority,
) -> Result<AgentInputPlanSummary> {
    let (session, branch) = (&authority.session, &authority.branch);
    let inputs_rev = plan_rev(connection, session, branch)?;
    let staged = db(connection.query_row(
        "SELECT count(*) FROM (
             SELECT 1 FROM agent_input_plan_items
             WHERE session_id=?1 AND branch_id=?2 LIMIT ?3
         )",
        params![session, branch, MAX_ITEMS + 1],
        |row| row.get(0),
    ))?;
    check_plan_size(staged)?;
    Ok(AgentInputPlanSummary { inputs_rev, staged })
}

fn check_plan_size(count: usize) -> Result<()> {
    if count > MAX_ITEMS {
        return Err(Error::Limit("staged Agent input plan exceeds bound"));
    }
    Ok(())
}

fn load_items(connection: &Connection, session: &str, branch: &str) -> Result<Vec<StoredItem>> {
    let mut query = db(connection.prepare(
        "SELECT input_id,intent_kind,target_turn,order_key,creator_handle,last_editor_handle,
                payload_ref,payload_sha256,created_at,updated_at
         FROM agent_input_plan_items
         WHERE session_id=?1 AND branch_id=?2
         ORDER BY order_key,input_id LIMIT ?3",
    ))?;
    let rows = db(
        query.query_map(params![session, branch, (MAX_ITEMS + 1) as u64], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<u64>>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, i64>(8)?,
                row.get::<_, i64>(9)?,
            ))
        }),
    )?;
    let rows = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
    check_plan_size(rows.len())?;
    rows.into_iter()
        .map(
            |(
                id,
                kind,
                turn,
                order,
                creator,
                editor,
                payload_ref,
                payload_sha256,
                created,
                updated,
            )| {
                Ok(StoredItem {
                    id,
                    intent: AgentInputIntent::from_stored(&kind, turn)?,
                    order,
                    creator,
                    last_editor: editor,
                    payload_ref,
                    payload_sha256,
                    created_at: created,
                    updated_at: updated,
                })
            },
        )
        .collect()
}

fn require_rev(current: u64, expected: Option<u64>) -> Result<()> {
    if expected.is_some_and(|expected| expected != current) {
        return Err(Error::Conflict("stale Agent input-plan revision"));
    }
    Ok(())
}

impl StoredItem {
    fn require_permission(
        &self,
        permissions: AgentPermissions,
        actor_user: &str,
        operation: AgentInputMutationOperation,
    ) -> Result<()> {
        permissions.require(self.intent.permission(operation))?;
        if self.creator != actor_user {
            permissions.require(AgentPermission::Manage)?;
        }
        Ok(())
    }

    fn require_send(
        &self,
        permissions: AgentPermissions,
        actor_user: &str,
        turns: &PlanTurns,
    ) -> Result<()> {
        self.require_permission(permissions, actor_user, AgentInputMutationOperation::Send)?;
        turns.validate(&self.intent)
    }
}

fn selected_items(mut items: Vec<StoredItem>, ids: Option<&[String]>) -> Result<Vec<StoredItem>> {
    let Some(ids) = ids else {
        if items.is_empty() {
            return Err(Error::Denied("Agent input Send selected no staged items"));
        }
        return Ok(items);
    };
    if ids.is_empty() || ids.len() > MAX_ITEMS {
        return Err(Error::Limit("invalid staged Agent input Send count"));
    }
    let wanted = ids.iter().collect::<BTreeSet<_>>();
    if wanted.len() != ids.len() {
        return Err(Error::Denied("duplicate staged Agent input Send id"));
    }
    items.retain(|item| wanted.contains(&item.id));
    if items.len() != wanted.len() {
        return Err(Error::Denied("staged Agent input Send item does not exist"));
    }
    Ok(items)
}

pub(crate) fn runtime_request_id(
    request_id: &str,
    canonical_ref: &str,
    input_id: &str,
    kind: &str,
) -> String {
    let mut hash = Sha256::new();
    hash.update(b"aw-agent-input-runtime-v1\0");
    for part in [
        request_id.as_bytes(),
        canonical_ref.as_bytes(),
        input_id.as_bytes(),
        kind.as_bytes(),
    ] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    format!("hi_{:x}", hash.finalize())
}

pub(crate) fn sender_token(actor_user: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"aw-agent-input-host-sender-v1\0");
    hash.update(actor_user.as_bytes());
    format!("host:{:x}", hash.finalize())
}

fn send_result_json(selected: &[StoredItem]) -> Result<String> {
    let items = selected
        .iter()
        .map(|item| {
            serde_json::json!({
                "id":item.id,
                "intent":item.intent,
                "creator":item.creator,
                "last_editor":item.last_editor,
            })
        })
        .collect::<Vec<_>>();
    serde_json::to_string(&serde_json::json!({"sent":items}))
        .map_err(|_| Error::Storage("cannot encode staged Agent input Send result"))
}

fn advance_plan(
    connection: &Connection,
    actor: &PrincipalId,
    agent: agent_owner::AgentKey<'_>,
    current: u64,
) -> Result<u64> {
    let next = current
        .checked_add(1)
        .ok_or(Error::Limit("Agent input-plan revision exhausted"))?;
    let changed = db(connection.execute(
        "UPDATE agent_input_plans SET inputs_rev=?1
         WHERE session_id=?2 AND branch_id=?3 AND inputs_rev=?4",
        params![next, agent.session, agent.branch, current],
    ))?;
    if changed != 1 {
        return Err(Error::Conflict("Agent input plan changed concurrently"));
    }
    agent.emit_change(connection, actor, agent_owner::Change::Inputs(next))?;
    Ok(next)
}

fn rebalance(connection: &Connection, session: &str, branch: &str) -> Result<()> {
    let items = load_items(connection, session, branch)?;
    db(connection.execute(
        "UPDATE agent_input_plan_items SET order_key=order_key+?1
         WHERE session_id=?2 AND branch_id=?3",
        params![REBALANCE_SHIFT, session, branch],
    ))?;
    for (index, item) in items.iter().enumerate() {
        let order = i64::try_from(index + 1)
            .map_err(|_| Error::Limit("staged input order overflow"))?
            .checked_mul(ORDER_STEP)
            .ok_or(Error::Limit("staged input order overflow"))?;
        db(connection.execute(
            "UPDATE agent_input_plan_items SET order_key=?1
             WHERE session_id=?2 AND branch_id=?3 AND input_id=?4",
            params![order, session, branch, item.id],
        ))?;
    }
    Ok(())
}

fn insertion_order(
    connection: &Connection,
    session: &str,
    branch: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> Result<i64> {
    let Some(anchor) = before.or(after) else {
        let mut statement = db(connection.prepare_cached(
            "SELECT COALESCE(MAX(order_key),0) FROM agent_input_plan_items
             WHERE session_id=?1 AND branch_id=?2",
        ))?;
        let last: i64 = db(statement.query_row(params![session, branch], |row| row.get(0)))?;
        return last
            .checked_add(ORDER_STEP)
            .ok_or(Error::Limit("staged input order exhausted"));
    };
    let items = load_items(connection, session, branch)?;
    let index = items
        .iter()
        .position(|item| item.id == anchor)
        .ok_or(Error::Denied("staged input position anchor does not exist"))?;
    let (left, right) = if before.is_some() {
        (
            index.checked_sub(1).map(|i| items[i].order).unwrap_or(0),
            items[index].order,
        )
    } else {
        (
            items[index].order,
            items
                .get(index + 1)
                .map(|item| item.order)
                .unwrap_or_else(|| items[index].order.saturating_add(ORDER_STEP * 2)),
        )
    };
    if right - left > 1 {
        return Ok(left + (right - left) / 2);
    }
    rebalance(connection, session, branch)?;
    insertion_order(connection, session, branch, before, after)
}

impl SessionStore {
    pub fn agent_inputs_list<'a>(
        &self,
        actor: &PrincipalId,
        target: impl Into<AgentInputTarget<'a>>,
    ) -> Result<AgentInputPlanSnapshot> {
        let target = target.into();
        let mut guard = self.connection()?;
        let connection = db(guard.transaction())?;
        let (session, branch, _) = target.view_in(&connection, actor)?;
        let rev = plan_rev(&connection, &session, &branch)?;
        let items = load_items(&connection, &session, &branch)?;
        let canonical_ref = target.canonical();
        let mut snapshot = AgentInputPlanSnapshot {
            agent_ref: canonical_ref.to_owned(),
            inputs_rev: rev,
            items: Vec::with_capacity(items.len()),
        };
        if items.is_empty() {
            return Ok(snapshot);
        }
        let domain: String = db(connection.query_row(
            "SELECT domain_handle FROM agent_state_current
             WHERE session_id=?1 AND branch_id=?2",
            params![session, branch],
            |row| row.get(0),
        ))?;
        let vault = self.existing_local_secret_store()?;
        for item in items {
            let bytes = vault.get(&item.payload_ref)?;
            let text = staged_text(&bytes, &item.payload_sha256)?.to_owned();
            snapshot.items.push(AgentInputPlanItem {
                id: item.id,
                text,
                intent: item.intent,
                creator: canonical_principal(&domain, &item.creator),
                source: "host".into(),
                last_editor: canonical_principal(&domain, &item.last_editor),
                created_at: item.created_at,
                updated_at: item.updated_at,
            });
        }
        Ok(snapshot)
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_host_input_operation(
        &self,
        actor: &PrincipalId,
        origin_ref: &str,
        canonical_ref: &str,
        operation_key: &str,
        operation: AgentInputMutationOperation,
        semantic: serde_json::Value,
    ) -> Result<HostInputOperation> {
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let operation = HostInputOperation::prepare(
            self,
            &transaction,
            actor,
            origin_ref,
            canonical_ref,
            operation_key,
            operation,
            mutation_fingerprint(operation.as_str(), canonical_ref.into(), semantic)?,
        )?;
        db(transaction.commit())?;
        Ok(operation)
    }

    pub fn agent_inputs_prepare_send<'a>(
        &self,
        actor: &PrincipalId,
        target: impl Into<AgentInputTarget<'a>>,
        request_id: &str,
        ids: Option<&[String]>,
        expected_rev: u64,
    ) -> Result<AgentInputSendStart> {
        match self.agent_inputs_prepare_send_inner::<PlanProjection>(
            actor,
            target.into(),
            request_id,
            ids,
            expected_rev,
            None,
        )? {
            InputSendPreparation::Replay(value) => Ok(AgentInputSendStart::Replay(value)),
            InputSendPreparation::Prepared(value) => Ok(AgentInputSendStart::Prepared(value)),
        }
    }

    pub fn host_inputs_prepare_send<'a>(
        &self,
        actor: &PrincipalId,
        origin: impl Into<crate::AgentStateOrigin<'a>>,
        canonical_ref: &str,
        operation_key: &str,
        ids: Option<&[String]>,
        expected_rev: u64,
    ) -> Result<HostAgentInputSendStart> {
        if let Some(ids) = ids {
            if ids.is_empty() || ids.len() > MAX_ITEMS {
                return Err(Error::Limit("invalid staged Agent input Send count"));
            }
            for id in ids {
                validate_request_id(id)?;
            }
            if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
                return Err(Error::Denied("duplicate staged Agent input Send id"));
            }
        }
        let semantic_ids = ids.map(|ids| {
            let mut normalized = ids.to_vec();
            normalized.sort();
            normalized
        });
        let origin = origin.into();
        let host = self.prepare_host_input_operation(
            actor,
            origin.reference,
            canonical_ref,
            operation_key,
            AgentInputMutationOperation::Send,
            serde_json::json!({"ids":semantic_ids,"rev":expected_rev}),
        )?;
        let request_id = host.request_id().to_owned();
        match self.agent_inputs_prepare_send_inner::<ReceiptProjection>(
            actor,
            AgentInputTarget::bound(origin, canonical_ref),
            &request_id,
            ids,
            expected_rev,
            Some(host),
        )? {
            InputSendPreparation::Replay(value) => Ok(HostAgentInputSendStart::Replay(value)),
            InputSendPreparation::Prepared(value) => Ok(HostAgentInputSendStart::Prepared(value)),
        }
    }

    fn agent_inputs_prepare_send_inner<P: MutationProjection>(
        &self,
        actor: &PrincipalId,
        target: AgentInputTarget<'_>,
        request_id: &str,
        ids: Option<&[String]>,
        expected_rev: u64,
        host: Option<HostInputOperation>,
    ) -> Result<InputSendPreparation<P::Output>> {
        validate_request_id(request_id)?;
        let canonical_ref = target.canonical();
        let fingerprint = match &host {
            Some(host) => host.fingerprint().to_owned(),
            None => {
                let semantic_ids = ids.map(|ids| {
                    let mut normalized: Vec<_> = ids.iter().collect();
                    normalized.sort_unstable();
                    normalized
                });
                mutation_fingerprint(
                    "send",
                    target,
                    serde_json::json!({"ids":semantic_ids,"rev":expected_rev}),
                )?
            }
        };

        let (session, branch, selected, control_index, actor_user, writers) = {
            let mut guard = self.connection()?;
            let connection = db(guard.transaction())?;
            if let Some(host) = &host {
                host.check_in(self, actor, &connection)?;
            }
            let (session, branch, permissions) = target.view_in(&connection, actor)?;
            let actor_user = crate::user_for_principal(&connection, actor)?
                .ok_or(Error::Denied("Input Send caller unavailable"))?;
            if let Some(receipt) = receipt_in(&connection, &actor_user, request_id)? {
                validate_replay(&receipt, "send", &fingerprint, &session, &branch)?;
                return match receipt.state {
                    AgentInputMutationState::Applied => {
                        let captured = P::capture(&connection, self, actor, host.as_ref())?;
                        drop(connection);
                        drop(guard);
                        Ok(InputSendPreparation::Replay(P::finish(
                            self, actor, target, captured,
                        )?))
                    }
                    AgentInputMutationState::Prepared
                    | AgentInputMutationState::Unknown
                    | AgentInputMutationState::Rejected => Err(Error::Conflict(
                        "Agent input Send request is non-retryable; inspect its mutation receipt",
                    )),
                };
            }
            require_open(&connection, &session, &branch)?;
            let writers = target.writers_in(&connection, &session)?;
            let current = plan_rev(&connection, &session, &branch)?;
            require_rev(current, Some(expected_rev))?;
            let items = load_items(&connection, &session, &branch)?;
            let selected = selected_items(items, ids)?;
            let turns = PlanTurns::read(&connection, &session, &branch)?;
            let mut control_index = None;
            for (index, item) in selected.iter().enumerate() {
                item.require_send(permissions, &actor_user, &turns)?;
                if !matches!(item.intent, AgentInputIntent::Followup { .. })
                    && control_index.replace(index).is_some()
                {
                    return Err(Error::Conflict(
                        "one Agent input Send may contain at most one steer or interrupt",
                    ));
                }
            }
            (
                session,
                branch,
                selected,
                control_index,
                actor_user,
                writers,
            )
        };

        let vault = self.existing_local_secret_store()?;
        let mut control = None;
        for (index, item) in selected.iter().enumerate() {
            let bytes = vault.get(&item.payload_ref)?;
            if format!("{:x}", Sha256::digest(bytes.as_slice())) != item.payload_sha256 {
                return Err(Error::Storage(
                    "staged Agent input payload digest no longer matches",
                ));
            }
            if control_index == Some(index) {
                let text = String::from_utf8(bytes.to_vec())
                    .map_err(|_| Error::Storage("staged Agent input payload is not UTF-8"))?;
                let (turn, boundary) = item.intent.control_target()?;
                control = Some(AgentInputSendControl {
                    request_id: runtime_request_id(
                        request_id,
                        canonical_ref,
                        &item.id,
                        item.intent.stored().0,
                    ),
                    turn,
                    boundary,
                    text: Zeroizing::new(text),
                });
            }
        }

        Ok(InputSendPreparation::Prepared(Box::new(
            PreparedAgentInputSend {
                source: Default::default(),
                web_receipt: None,
                store: self.clone(),
                caller: actor.clone(),
                host,
                canonical_ref: canonical_ref.to_owned(),
                session,
                branch,
                actor_user,
                bound_origin: target.origin_ref().map(str::to_owned),
                request_id: request_id.to_owned(),
                fingerprint,
                expected_rev,
                selected,
                control,
                runtime_owner: None,
                recipient_site: None,
                writers,
                prepared_control: None,
            },
        )))
    }

    pub fn agent_inputs_bind_send_runtime(
        &self,
        actor: &PrincipalId,
        mut prepared: PreparedAgentInputSend,
        runtime_owner: PrincipalId,
        recipient_site: &str,
        writer_epoch: u64,
    ) -> Result<PreparedAgentInputSend> {
        if recipient_site.is_empty()
            || recipient_site.len() > 128
            || !recipient_site.is_ascii()
            || recipient_site.chars().any(char::is_control)
            || writer_epoch == 0
        {
            return Err(Error::Denied("invalid live Agent input owner binding"));
        }
        {
            let mut connection = self.connection()?;
            let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
            let (session, branch) =
                prepared.require_live_in(self, actor, &tx, &runtime_owner, writer_epoch)?;
            if prepared.control.is_some() {
                if receipt_in(&tx, &prepared.actor_user, &prepared.request_id)?.is_some() {
                    return Err(Error::Conflict(
                        "Agent input Send mutation identity was claimed concurrently",
                    ));
                }
                if let Some(host) = &prepared.host {
                    host.record_in(self, actor, &tx)?;
                }
                insert_receipt_in(
                    &tx,
                    &MutationReceipt {
                        actor_user: prepared.actor_user.clone(),
                        request_id: prepared.request_id.clone(),
                        operation: "send".into(),
                        fingerprint: prepared.fingerprint.clone(),
                        session: session.clone(),
                        branch: branch.clone(),
                        state: AgentInputMutationState::Prepared,
                        resulting_inputs_rev: None,
                        result_json: send_result_json(&prepared.selected)?,
                    },
                    None,
                )?;
            }
            db(tx.commit())?;
        }

        prepared.runtime_owner = Some(runtime_owner.clone());
        prepared.recipient_site = Some(recipient_site.to_owned());
        if let Some(control) = &prepared.control {
            let result = self.authority_steer_prepare_checked(
                &runtime_owner,
                crate::AuthoritySteerRequest {
                    request_id: control.request_id.clone(),
                    session_id: prepared.session.clone(),
                    branch_id: prepared.branch.clone(),
                    writer_epoch,
                    turn_id: control.turn,
                    canonical_target: format!("{}/t:{}", prepared.canonical_ref, control.turn),
                    participant: None,
                },
                control.text(),
                |tx| {
                    // The plan receipt and encrypted steer use separate transactions.
                    prepared.require_live_in(self, actor, tx, &runtime_owner, writer_epoch)?;
                    if prepared.control_receipt_in(tx)?.state != AgentInputMutationState::Prepared {
                        return Err(Error::Conflict("Agent input Send is no longer Prepared"));
                    }
                    Ok(())
                },
            );
            match result {
                Ok(fact) => prepared.prepared_control = Some(fact),
                Err(error) => {
                    let note = error.to_string().chars().take(1024).collect::<String>();
                    let mut connection = self.connection()?;
                    let tx =
                        db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
                    let receipt = prepared.control_receipt_in(&tx)?;
                    transition_receipt_in(
                        &tx,
                        &receipt,
                        AgentInputMutationState::Rejected,
                        None,
                        Some(&note),
                    )?;
                    db(tx.commit())?;
                    return Err(error);
                }
            }
        }
        Ok(prepared)
    }

    pub fn agent_inputs_commit_send(
        &self,
        actor: &PrincipalId,
        prepared: &PreparedAgentInputSend,
        control_segment: Option<&aw_agent_core::AuthoritySegment>,
    ) -> Result<AgentInputPlanSnapshot> {
        self.agent_inputs_publish_send(actor, prepared, control_segment)?;
        self.agent_inputs_list(
            actor,
            AgentInputTarget {
                origin: prepared.bound_origin.as_deref().map(Into::into),
                reference: &prepared.canonical_ref,
            },
        )
    }

    /// Publish without rereading the remaining private drafts. A later plan
    /// read failure cannot undo publication or authorize live withdrawal.
    pub fn agent_inputs_publish_send(
        &self,
        actor: &PrincipalId,
        prepared: &PreparedAgentInputSend,
        control_segment: Option<&aw_agent_core::AuthoritySegment>,
    ) -> Result<()> {
        self.agent_inputs_commit_send_inner::<PlanProjection>(actor, prepared, control_segment)
    }

    pub fn host_inputs_commit_send(
        &self,
        actor: &PrincipalId,
        prepared: &PreparedAgentInputSend,
        control_segment: Option<&aw_agent_core::AuthoritySegment>,
    ) -> Result<AgentInputMutationReceipt> {
        if prepared.host.is_none() {
            return Err(Error::Protocol(
                "shared Input Send requires its original host preparation",
            ));
        }
        self.agent_inputs_commit_send_inner::<ReceiptProjection>(actor, prepared, control_segment)
    }

    fn agent_inputs_commit_send_inner<P: MutationProjection>(
        &self,
        actor: &PrincipalId,
        prepared: &PreparedAgentInputSend,
        control_segment: Option<&aw_agent_core::AuthoritySegment>,
    ) -> Result<P::Captured> {
        let runtime_owner = prepared.runtime_owner.as_ref().ok_or(Error::Conflict(
            "Agent input Send lacks live runtime owner binding",
        ))?;
        let recipient_site = prepared.recipient_site.as_deref().ok_or(Error::Conflict(
            "Agent input Send lacks live recipient site",
        ))?;
        let writer_epoch = prepared.writers.recipient;
        if prepared.control.is_some() != control_segment.is_some()
            || prepared.control.is_some() != prepared.prepared_control.is_some()
        {
            return Err(Error::Conflict(
                "Agent input Send control preparation is incomplete",
            ));
        }

        if let (Some(control), Some(segment)) = (&prepared.control, control_segment) {
            if control.boundary != segment.boundary || segment.evidence.is_some() {
                return Err(Error::Denied(
                    "staged Input control does not match the requested boundary",
                ));
            }
        }

        let mut control_staged_custody = None;
        let captured = {
            let mut connection = self.connection()?;
            let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
            let (session, branch) =
                prepared.require_live_in(self, actor, &tx, runtime_owner, writer_epoch)?;
            let agent = agent_owner::AgentKey::new(&session, &branch);

            let receipt = if let (Some(fact), Some(segment)) =
                (prepared.prepared_control.as_ref(), control_segment)
            {
                let receipt = prepared.control_receipt_in(&tx)?;
                if receipt.state != AgentInputMutationState::Prepared {
                    return Err(Error::Conflict(
                        "Agent input Send mutation receipt is not Prepared",
                    ));
                }
                self.authority_steer_accept_in(&tx, runtime_owner, fact, segment)?;
                Some(receipt)
            } else {
                if has_mutation_receipt_in(&tx, &prepared.actor_user, &prepared.request_id)? {
                    return Err(Error::Conflict(
                        "follow-up Agent input Send mutation identity was claimed concurrently",
                    ));
                }
                None
            };

            let sender = sender_token(&prepared.actor_user);
            let mut message_id = actor_queue::next_message_id_in(&tx, &session, &sender)?;
            let mut vault = None;
            for item in &prepared.selected {
                let custody = actor_queue::PreparedQueueCustody {
                    payload_ref: item.payload_ref.clone(),
                    payload_sha256: item.payload_sha256.clone(),
                };
                if !matches!(item.intent, AgentInputIntent::Followup { .. }) {
                    control_staged_custody = Some(custody);
                    continue;
                }
                let queue_id = runtime_request_id(
                    &prepared.request_id,
                    &prepared.canonical_ref,
                    &item.id,
                    "followup",
                );
                if prepared.self_authored_input().is_some() {
                    db(tx.execute(
                        "INSERT INTO self_followups(
                            queue_id,actor_user_id,send_id,payload_ref,origin,tags_json,web_receipt
                         ) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                        params![
                            queue_id,
                            prepared.actor_user,
                            prepared.request_id,
                            item.payload_ref,
                            prepared.source.origin().as_str(),
                            crate::json(&prepared.source.tags())?,
                            prepared.web_receipt,
                        ],
                    ))?;
                }
                actor_queue::publish_prepared_queue_in(
                    &tx,
                    runtime_owner,
                    crate::ActorQueueRequest {
                        request_id: queue_id,
                        session_id: session.clone(),
                        branch_id: branch.clone(),
                        recipient_site: recipient_site.to_owned(),
                        sender: sender.clone(),
                        message_id,
                        writer_epoch,
                        target: crate::QueueTarget::Auto,
                        priority: 0,
                    },
                    &custody,
                )?;
                // The selected file may have disappeared since preparation.
                let opened = match &vault {
                    Some(vault) => vault,
                    None => vault.insert(self.existing_local_secret_store()?),
                };
                custody.verify(opened)?;
                message_id = message_id
                    .checked_add(1)
                    .ok_or(Error::Limit("Actor queue sender sequence exhausted"))?;
            }

            for item in &prepared.selected {
                db(tx.execute(
                    "DELETE FROM agent_input_plan_items
                     WHERE session_id=?1 AND branch_id=?2 AND input_id=?3",
                    params![session, branch, item.id],
                ))?;
            }
            let next = advance_plan(&tx, actor, agent, prepared.expected_rev)?;
            agent_owner::changed(&tx, agent)?;
            if let Some(receipt) = receipt {
                transition_receipt_in(
                    &tx,
                    &receipt,
                    AgentInputMutationState::Applied,
                    Some(next),
                    None,
                )?;
            } else {
                if let Some(host) = &prepared.host {
                    host.record_in(self, actor, &tx)?;
                }
                insert_receipt_in(
                    &tx,
                    &MutationReceipt {
                        actor_user: prepared.actor_user.clone(),
                        request_id: prepared.request_id.clone(),
                        operation: "send".into(),
                        fingerprint: prepared.fingerprint.clone(),
                        session: session.clone(),
                        branch: branch.clone(),
                        state: AgentInputMutationState::Applied,
                        resulting_inputs_rev: Some(next),
                        result_json: send_result_json(&prepared.selected)?,
                    },
                    None,
                )?;
            }
            let captured = P::capture(&tx, self, actor, prepared.host.as_ref())?;
            db(tx.commit())?;
            captured
        };

        self.signal_event_wake();
        if let Some(custody) = control_staged_custody {
            let _ = self.discard_prepared_queue_custody(&custody);
        }
        Ok(captured)
    }

    pub fn agent_inputs_abort_send(
        &self,
        prepared: &PreparedAgentInputSend,
        uncertain: bool,
        note: &str,
    ) -> Result<()> {
        let fact = self.read_agent_snapshot(|tx| {
            prepared.require_scope(self, &prepared.caller, tx)?;
            let Some(fact) = prepared.prepared_control.as_ref() else {
                return Ok(None);
            };
            let receipt = prepared.control_receipt_in(tx)?;
            Ok((receipt.state == AgentInputMutationState::Prepared).then_some(fact))
        })?;
        let Some(fact) = fact else {
            return Ok(());
        };
        if note.trim().is_empty() {
            return Err(Error::Denied("Agent input Send abort note is empty"));
        }
        let runtime_owner = prepared.runtime_owner.as_ref().ok_or(Error::Conflict(
            "Agent input Send abort lacks runtime owner",
        ))?;
        let bounded = note.chars().take(1024).collect::<String>();
        let authority = if uncertain {
            self.authority_steer_mark_unknown(runtime_owner, fact, &bounded)
        } else {
            self.authority_steer_reject_prepared(runtime_owner, fact, &bounded)
        };
        let state = if uncertain || authority.is_err() {
            AgentInputMutationState::Unknown
        } else {
            AgentInputMutationState::Rejected
        };
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        prepared.require_scope(self, &prepared.caller, &tx)?;
        let receipt = prepared.control_receipt_in(&tx)?;
        if receipt.state == AgentInputMutationState::Prepared {
            transition_receipt_in(&tx, &receipt, state, None, Some(&bounded))?;
        }
        db(tx.commit())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_store_api::{SessionBackend, SessionBinding};
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    struct PrivateTemp(PathBuf);

    impl PrivateTemp {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "aw-agent-input-plan-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            aw_platform::ensure_private_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for PrivateTemp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn binding(root: &std::path::Path) -> SessionBinding {
        SessionBinding {
            working_directory: root.to_owned(),
            tool_root: root.to_owned(),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    #[tokio::test]
    async fn staged_input_plan_is_revisioned_encrypted_replay_safe_and_frozen_on_close() {
        use crate::{event_read::tests::agent_changes, EventReadAfter};
        let temp = PrivateTemp::new();
        let store = SessionStore::open(&temp.0).unwrap();
        let actor = PrincipalId::new("internal:fixture:input-plan").unwrap();
        let (session, branch) = store
            .create(&actor, "input plan", binding(&temp.0))
            .unwrap();
        let agent = store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap();
        let canonical = format!(
            "/d:{}/i:{}/p:{}/a:{}",
            agent.domain_handle, agent.identity_handle, agent.project_handle, agent.agent_handle
        );

        let changes = |target: &str, after| agent_changes(&store, &actor, target, after);
        let cursor = changes(&canonical, EventReadAfter::Now).next;
        let initial_agent_rev = store.agent_get(&actor, &canonical).unwrap().rev;
        let empty = store.agent_inputs_list(&actor, &canonical).unwrap();
        assert_eq!(empty.inputs_rev, 1);
        assert!(empty.items.is_empty());

        let first_item = AgentInputAdd {
            text: "first".into(),
            intent: AgentInputIntent::Followup { after: None },
            before: None,
            after: None,
        };
        // Refuse the entire batch before initializing private custody.
        let misplaced = AgentInputAdd {
            before: Some("q:missing".into()),
            ..first_item.clone()
        };
        assert!(matches!(
            store.agent_inputs_add_host(
                &actor,
                &canonical,
                "input-add-1",
                &[first_item.clone(), misplaced],
                Some(1)
            ),
            Err(Error::Denied("staged input position anchor does not exist"))
        ));
        assert!(!temp.0.join("secrets/master.key").exists());
        let mut wake = store.event_wake_receiver();
        let first = store
            .agent_inputs_add_host(
                &actor,
                &canonical,
                "input-add-1",
                std::slice::from_ref(&first_item),
                None,
            )
            .unwrap();
        assert!(wake.has_changed().unwrap());
        let _ = wake.borrow_and_update();
        let first_replay = store
            .agent_inputs_add_host(
                &actor,
                &canonical,
                "input-add-1",
                std::slice::from_ref(&first_item),
                None,
            )
            .unwrap();
        assert!(!wake.has_changed().unwrap());
        assert_eq!(first_replay.inputs_rev, first.inputs_rev);
        assert_eq!(first_replay.items.len(), 1);
        let mut changed_first = first_item.clone();
        changed_first.text = "changed replay".into();
        assert!(matches!(
            store.agent_inputs_add_host(&actor, &canonical, "input-add-1", &[changed_first], None,),
            Err(Error::Conflict(_))
        ));
        assert_eq!(first.inputs_rev, 2);
        assert_eq!(first.items.len(), 1);
        assert!(first.items[0].id.starts_with("q:"));
        assert_eq!(first.items[0].text, "first");
        let first_id = first.items[0].id.clone();

        let second = store
            .agent_inputs_add(
                &actor,
                &canonical,
                &[AgentInputAdd {
                    text: "second".into(),
                    intent: AgentInputIntent::Followup { after: None },
                    before: Some(first_id.clone()),
                    after: None,
                }],
                Some(first.inputs_rev),
            )
            .unwrap();
        assert_eq!(second.inputs_rev, 3);
        assert_eq!(
            second
                .items
                .iter()
                .map(|item| item.text.as_str())
                .collect::<Vec<_>>(),
            vec!["second", "first"]
        );
        let second_id = second.items[0].id.clone();

        assert!(matches!(
            store.agent_inputs_add(
                &actor,
                &canonical,
                &[AgentInputAdd {
                    text: "stale".into(),
                    intent: AgentInputIntent::Followup { after: None },
                    before: Some(first_id.clone()),
                    after: None,
                }],
                Some(first.inputs_rev),
            ),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.agent_inputs_add(
                &actor,
                &canonical,
                &[AgentInputAdd {
                    text: "no active turn".into(),
                    intent: AgentInputIntent::Steer { turn: 1 },
                    before: None,
                    after: None,
                }],
                Some(second.inputs_rev),
            ),
            Err(Error::Conflict(_))
        ));

        let edit = AgentInputEdit {
            text: Some("first edited".into()),
            intent: None,
            before: Some(second_id.clone()),
            after: None,
        };
        let edited = store
            .agent_inputs_edit_host(
                &actor,
                &canonical,
                "input-edit-1",
                &first_id,
                edit.clone(),
                second.inputs_rev,
            )
            .unwrap();
        let edited_replay = store
            .agent_inputs_edit_host(
                &actor,
                &canonical,
                "input-edit-1",
                &first_id,
                edit,
                second.inputs_rev,
            )
            .unwrap();
        assert_eq!(edited_replay.inputs_rev, edited.inputs_rev);
        assert_eq!(edited.inputs_rev, 4);
        assert_eq!(
            edited
                .items
                .iter()
                .map(|item| item.text.as_str())
                .collect::<Vec<_>>(),
            vec!["first edited", "second"]
        );

        let deleted = store
            .agent_inputs_delete_host(
                &actor,
                &canonical,
                "input-delete-1",
                std::slice::from_ref(&second_id),
                edited.inputs_rev,
            )
            .unwrap();
        let deleted_replay = store
            .agent_inputs_delete_host(
                &actor,
                &canonical,
                "input-delete-1",
                std::slice::from_ref(&second_id),
                edited.inputs_rev,
            )
            .unwrap();
        assert_eq!(deleted_replay.inputs_rev, deleted.inputs_rev);
        assert_eq!(deleted.inputs_rev, 5);
        assert_eq!(deleted.items.len(), 1);
        assert_eq!(deleted.items[0].id, first_id);
        assert_eq!(
            store.agent_get(&actor, &canonical).unwrap().rev,
            initial_agent_rev,
            "staged plan mutations must not advance Agent rev"
        );

        let current_agent_rev = store.agent_get(&actor, &canonical).unwrap().rev;
        store
            .agent_request_close(&actor, &canonical, Some(current_agent_rev))
            .unwrap();
        let frozen = store.agent_inputs_list(&actor, &canonical).unwrap();
        assert_eq!(frozen.inputs_rev, deleted.inputs_rev);
        let detail = store.agent_get_with_summaries(&actor, &canonical).unwrap();
        assert_eq!(detail.inputs.inputs_rev, frozen.inputs_rev);
        assert_eq!(detail.inputs.staged, frozen.items.len());
        assert!(matches!(
            store.agent_inputs_add(
                &actor,
                &canonical,
                &[AgentInputAdd {
                    text: "too late".into(),
                    intent: AgentInputIntent::Followup { after: None },
                    before: None,
                    after: None,
                }],
                Some(frozen.inputs_rev),
            ),
            Err(Error::Conflict(_))
        ));

        {
            let connection = store.connection().unwrap();
            let audit: String = connection
                .query_row(
                    "SELECT group_concat(data_json,'\n') FROM audit WHERE session_id=?1",
                    [&session.id],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(!audit.contains("first edited"));
            assert!(!audit.contains("second"));
            let facts: u64 = connection
                .query_row(
                    "SELECT count(*) FROM commit_log WHERE kind='agent.changed' AND entity_id=?1",
                    [&canonical],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(facts, 4);
        }
        let drafts = changes(&canonical, EventReadAfter::Checkpoint(cursor));
        assert_eq!(drafts.events.len(), 5);
        let (closing, drafts) = drafts.events.split_last().unwrap();
        assert_eq!(
            closing.data,
            Some(serde_json::json!({"aspect":"lifecycle"}))
        );
        assert_eq!(closing.event_rev, 5);
        for (event, rev) in drafts.iter().zip(2..=5) {
            assert_eq!(
                event.data,
                Some(serde_json::json!({"aspect":"inputs","inputs_rev":rev}))
            );
            assert_eq!(event.event_rev, rev - 1);
            assert_eq!(event.turn, None);
        }

        // Shared mutation identity reuses original custody, independently of
        // subsequent mutable plan state and across every host method.
        let (shared_session, shared_branch) = store
            .create(&actor, "shared input plan", binding(&temp.0))
            .unwrap();
        let bound = store
            .agent_binding(&actor, &shared_session.id, &shared_branch.id)
            .unwrap();
        let target = format!(
            "/d:{}/i:{}/p:{}/a:{}",
            bound.domain_handle, bound.identity_handle, bound.project_handle, bound.agent_handle
        );
        let send_cursor = changes(&target, EventReadAfter::Now).next;
        let additions =
            ["shared first", "shared second", "shared third"].map(|text| AgentInputAdd {
                text: text.into(),
                intent: AgentInputIntent::Followup { after: None },
                before: None,
                after: None,
            });
        let add = || {
            store
                .host_inputs_add_with_status(&actor, &target, &target, "shared-add", &additions, 1)
                .unwrap()
        };
        let (added, fresh) = add();
        assert!(fresh);
        assert_eq!(added.operation, AgentInputMutationOperation::Add);
        assert_eq!(added.state, AgentInputMutationState::Applied);
        assert_eq!(added.resulting_revision, Some(2));
        assert_eq!(added.input_ids.len(), 3);
        assert_eq!(
            store
                .host_operation_get(&actor, &target, "shared-add")
                .unwrap(),
            Some(crate::HostOperationReceipt::Inputs(added.clone()))
        );
        assert!(matches!(
            store.agent_send_prepare(
                &actor,
                &target,
                &target,
                "shared-add",
                "different method",
                None
            ),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.host_inputs_add(&actor, &target, &canonical, "shared-add", &additions, 1),
            Err(Error::Conflict(_))
        ));
        let edit = AgentInputEdit {
            text: Some("shared first edited".into()),
            intent: None,
            before: None,
            after: None,
        };
        assert!(matches!(
            store.host_inputs_edit(
                &actor,
                &target,
                &target,
                "shared-add",
                &added.input_ids[0],
                edit.clone(),
                2
            ),
            Err(Error::Conflict(_))
        ));
        let edited = store
            .host_inputs_edit(
                &actor,
                &target,
                &target,
                "shared-edit",
                &added.input_ids[0],
                edit,
                2,
            )
            .unwrap();
        assert_eq!(edited.input_ids, vec![added.input_ids[0].clone()]);
        assert_eq!(edited.resulting_revision, Some(3));
        let remove = vec![added.input_ids[2].clone(), added.input_ids[1].clone()];
        let removed = store
            .host_inputs_delete(&actor, &target, &target, "shared-delete", &remove, 3)
            .unwrap();
        let mut reversed = remove.clone();
        reversed.reverse();
        assert_eq!(
            store
                .host_inputs_delete(&actor, &target, &target, "shared-delete", &reversed, 3)
                .unwrap(),
            removed
        );
        for (id, text) in [
            (&added.input_ids[0], "shared first edited"),
            (&added.input_ids[1], "shared second"),
        ] {
            assert!(matches!(
                store.host_inputs_pristine_revision(
                    &actor,
                    &target,
                    &target,
                    id,
                    &additions[0].intent,
                    text
                ),
                Err(Error::Conflict(_))
            ));
        }
        // Old add facts survive edits/deletes and their removed encrypted payloads.
        let (replay, fresh) = add();
        assert!(!fresh);
        assert_eq!(replay, added);

        let epoch = store
            .workspace_writer(&actor, None, &shared_session.workspace_id)
            .unwrap()
            .writer_epoch;
        let stale = crate::AgentStateOrigin::new(&target, Some(epoch + 1));
        assert_eq!(
            store
                .host_inputs_add(&actor, stale, &target, "shared-add", &additions, 1)
                .unwrap(),
            added
        );
        assert!(matches!(
            store.host_inputs_add(&actor, stale, &target, "stale-writer", &additions, 4),
            Err(Error::Conflict(_))
        ));
        let prepare = || match store
            .host_inputs_prepare_send(&actor, &target, &target, "shared-send", None, 4)
            .unwrap()
        {
            HostAgentInputSendStart::Prepared(value) => *value,
            HostAgentInputSendStart::Replay(_) => panic!("expected fresh Send preparation"),
        };
        let wrong = InputOwnerBinding::new(&store, &actor, &session.id, &branch.id, "local", epoch);
        assert!(matches!(
            wrong.bind(&actor, prepare()),
            Err(Error::Denied("live Input owner belongs to another Agent"))
        ));
        let first = store
            .agent_inputs_bind_send_runtime(&actor, prepare(), actor.clone(), "local", epoch)
            .unwrap();
        let second = store
            .agent_inputs_bind_send_runtime(&actor, prepare(), actor.clone(), "local", epoch)
            .unwrap();
        let other = PrincipalId::new("internal:fixture:other-input-caller").unwrap();
        {
            let connection = store.connection().unwrap();
            crate::ensure_user_for_principal(&connection, &other).unwrap();
        }
        assert!(matches!(
            store.host_inputs_commit_send(&other, &first, None),
            Err(Error::Denied("prepared Input Send caller identity changed"))
        ));
        let other_store = SessionStore::in_memory().unwrap();
        assert!(matches!(
            other_store.host_inputs_commit_send(&actor, &first, None),
            Err(Error::Denied(
                "prepared Input Send belongs to another live Store owner"
            ))
        ));
        assert!(matches!(
            other_store.agent_inputs_abort_send(&first, true, "wrong owner"),
            Err(Error::Denied(
                "prepared Input Send belongs to another live Store owner"
            ))
        ));
        // A good preflight does not prove the payload is still present at transfer.
        let path = temp
            .0
            .join("secrets/items")
            .join(format!("{}.bin", first.selected[0].payload_ref));
        let offline = temp.0.join("held-draft");
        std::fs::rename(&path, &offline).unwrap();
        // Counting drafts does not read even the selected Send's missing body.
        let inspect = |caller: &PrincipalId| store.agent_get_with_summaries(caller, &target);
        let staged = inspect(&actor).unwrap();
        assert_eq!(
            staged.inputs,
            AgentInputPlanSummary {
                inputs_rev: 4,
                staged: 1
            }
        );
        assert!(store
            .host_inputs_commit_send(&actor, &second, None)
            .is_err());
        assert!(store
            .host_operation_get(&actor, &target, "shared-send")
            .unwrap()
            .is_none());
        std::fs::rename(&offline, &path).unwrap();

        // A bound draft is not queued. The original status watch must wake on
        // Send publication, without a runtime starting the next Turn.
        use crate::{ObservationOutcome, ObservationValue, SnapshotContent};
        let ObservationOutcome::Snapshot {
            cursor,
            value:
                ObservationValue::Agent {
                    agent: before,
                    activity: Some(activity),
                    ..
                },
        } = store
            .observation_read(SnapshotContent::Status, &actor, &target, &target, None)
            .unwrap()
        else {
            panic!("expected the owner's Agent status");
        };
        assert_eq!(activity.queued.get(), 0);
        assert_eq!(staged.agent, before);
        assert_eq!(staged.work, Some(activity));
        let (changed, sent) = tokio::join!(biased;
            tokio::time::timeout(std::time::Duration::from_secs(3), store.observation_watch(
                SnapshotContent::Status, &actor, &target, &target, &cursor, crate::MAX_OBSERVATION_WAIT_MS,
            )),
            async { store.host_inputs_commit_send(&actor, &first, None) },
        );
        let sent = sent.unwrap();
        let changed = changed
            .expect("committed Input Send must wake the parked status reader")
            .unwrap();
        assert!(matches!(changed, ObservationOutcome::Snapshot {
            value: ObservationValue::Agent { agent, activity: Some(state), .. }, ..
        } if agent.rev == before.rev + 1 && state.queued.get() == 1 && agent.active_turn.is_none()));
        assert_eq!(sent.operation, AgentInputMutationOperation::Send);
        assert_eq!(sent.input_ids, vec![added.input_ids[0].clone()]);
        assert_eq!(sent.resulting_revision, Some(5));
        let queued = inspect(&actor).unwrap();
        assert_eq!(
            queued.inputs,
            AgentInputPlanSummary {
                inputs_rev: 5,
                staged: 0
            }
        );
        assert_eq!(queued.agent.rev, before.rev + 1);
        assert_eq!(queued.work.unwrap().queued.get(), 1);
        assert!(matches!(
            store.host_inputs_commit_send(&actor, &second, None),
            Err(Error::Conflict(_))
        ));
        assert_eq!(
            store
                .actor_queue_list(&actor, &shared_session.id)
                .unwrap()
                .len(),
            1
        );
        assert!(matches!(
            store.host_inputs_prepare_send(&actor, &target, &target, "shared-send", None, 4).unwrap(),
            HostAgentInputSendStart::Replay(receipt) if receipt == sent
        ));
        assert_eq!(
            store
                .host_operation_get(&actor, &target, "shared-send")
                .unwrap(),
            Some(crate::HostOperationReceipt::Inputs(sent))
        );

        let published = changes(&target, EventReadAfter::Checkpoint(send_cursor.clone()));
        assert_eq!(
            published.events.len(),
            4,
            "one change per batch, including Send"
        );
        assert_eq!(
            published.events.last().unwrap().data,
            Some(serde_json::json!({"aspect":"inputs","inputs_rev":5}))
        );
        assert_eq!(
            changes(&target, EventReadAfter::Checkpoint(send_cursor)).events,
            published.events
        );

        // A real admitted Turn lets the original control owner retain an
        // uncertain staged Send without a fabricated success or replay.
        use aw_agent_core::{
            AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity, Outcome,
            TurnJournal, TurnRecord as Turn, TurnStart,
        };
        let (_, journal) = store
            .activate(&actor, &shared_session.id, &shared_branch.id)
            .unwrap();
        let identity = InvocationIdentity {
            actor: actor.clone(),
            account_id: "fixture".into(),
            account_owner: AccountOwner::User(actor.clone()),
            payer: BillingOwner::User(actor.clone()),
            credential_custody: CredentialCustody::UserDevice("fixture".into()),
            credential_version: None,
            inference_executor: "local".into(),
            model: "model".into(),
            grant_revision: 1,
        };
        journal
            .begin(
                TurnStart {
                    turn_id: 1,
                    prompt: "active".into(),
                    identity,
                }
                .into(),
            )
            .await
            .unwrap();
        let control_item = AgentInputAdd {
            text: "change course".into(),
            intent: AgentInputIntent::Steer { turn: 1 },
            before: None,
            after: None,
        };
        let staged = store
            .host_inputs_add(
                &actor,
                &target,
                &target,
                "control-add",
                std::slice::from_ref(&control_item),
                5,
            )
            .unwrap();
        // Between Add and Send, a separate operation stages an independent Input.
        let independent = store
            .host_inputs_add(
                &actor,
                &target,
                &target,
                "unrelated-add",
                &additions[..1],
                6,
            )
            .unwrap();
        let original = &staged.input_ids[0];
        let revision = store
            .host_inputs_pristine_revision(
                &actor,
                &target,
                &target,
                original,
                &control_item.intent,
                &control_item.text,
            )
            .unwrap();
        assert_eq!(Some(revision), independent.resulting_revision);
        assert!(store
            .host_inputs_pristine_revision(
                &actor,
                &target,
                &target,
                original,
                &control_item.intent,
                "changed course"
            )
            .is_err());
        // Turn over only the origin between the committed plan claim and
        // the separate encrypted steer preparation. No live segment exists.
        let workspace = store
            .create_workspace(&actor, None, "steer-origin")
            .unwrap();
        let (parent, root) = store
            .create_in_workspace(
                &actor,
                "steer origin",
                binding(&temp.0),
                None,
                Some(&workspace.id),
                None,
            )
            .unwrap();
        let source = store
            .agent_binding(&actor, &parent.id, &root.id)
            .unwrap()
            .canonical_ref();
        let original = store
            .workspace_writer(&actor, None, &workspace.id)
            .unwrap()
            .writer_epoch;
        let prepare_control = || {
            store.host_inputs_prepare_send(
                &actor,
                crate::AgentStateOrigin::new(&source, Some(original)),
                &target,
                "interrupted-steer",
                Some(&staged.input_ids),
                revision,
            )
        };
        let HostAgentInputSendStart::Prepared(send) = prepare_control().unwrap() else {
            panic!("expected a fresh steer")
        };
        store.connection().unwrap().execute_batch(&format!(
            "CREATE TEMP TRIGGER handoff AFTER INSERT ON agent_input_mutation_replay
             WHEN NEW.operation='send' AND NEW.state='prepared'
             BEGIN UPDATE workspace_writer_state SET writer_epoch=writer_epoch+1 WHERE workspace_id='{}'; END;",
            workspace.id
        )).unwrap();
        let refused =
            store.agent_inputs_bind_send_runtime(&actor, *send, actor.clone(), "local", epoch);
        store
            .connection()
            .unwrap()
            .execute_batch("DROP TRIGGER temp.handoff")
            .unwrap();
        assert!(
            matches!(refused, Err(Error::Conflict(message)) if message.starts_with("Workspace writer epoch changed"))
        );
        assert!(crate::actor_authority_steer::events(
            &store.connection().unwrap(),
            &shared_session.id
        )
        .unwrap()
        .is_empty());
        let Some(crate::HostOperationReceipt::Inputs(rejected)) = store
            .host_operation_get(&actor, &source, "interrupted-steer")
            .unwrap()
        else {
            panic!("lost original Input claim")
        };
        assert_eq!(rejected.state, AgentInputMutationState::Rejected);
        assert_eq!(rejected.resulting_revision, None);
        assert!(
            matches!(prepare_control(), Err(Error::Conflict(message)) if message.contains("non-retryable"))
        );

        // A collaborator loses View after a live owner takes control custody.
        let group = store
            .create_principal_group(
                &actor,
                Some(&bound.domain_handle),
                "Input managers",
                std::slice::from_ref(&other),
            )
            .unwrap();
        let access = |principal: &str, permissions| {
            let rev = store.agent_get(&actor, &target).unwrap().rev;
            store
                .agent_access_set_ref(&actor, &target, principal, permissions, rev)
                .unwrap();
        };
        // Manage comes from the group. Control alone cannot send the
        // second (follow-up) item in a mixed selection.
        let user = canonical_principal(&bound.domain_handle, &group.members[0]);
        access(
            &group.reference,
            Some(AgentPermissions {
                manage: true,
                ..AgentPermissions::VIEW_ONLY
            }),
        );
        let mut direct = AgentPermissions {
            control: true,
            contribute: true,
            ..AgentPermissions::VIEW_ONLY
        };
        access(&user, Some(direct));
        assert!(matches!(
            store.host_inputs_prepare_send(&other, &target, &target, "mixed", None, revision),
            Err(Error::Denied("Agent permission is not granted"))
        ));
        direct.submit = true;
        access(&user, Some(direct));
        let bind = |key, ids: &[String]| {
            let HostAgentInputSendStart::Prepared(send) = store
                .host_inputs_prepare_send(&other, &target, &target, key, Some(ids), revision)
                .unwrap()
            else {
                panic!("expected fresh preparation")
            };
            store
                .agent_inputs_bind_send_runtime(&other, *send, actor.clone(), "local", epoch)
                .unwrap()
        };
        let before_failure = changes(&target, EventReadAfter::Now).next;
        let followup = bind("pending-followup", &independent.input_ids);
        let control = bind("control-send", &staged.input_ids);
        let receipt = || store.host_operation_get(&other, &target, "control-send");
        let Some(crate::HostOperationReceipt::Inputs(prepared)) = receipt().unwrap() else {
            panic!("missing original prepared receipt")
        };
        assert_eq!(prepared.state, AgentInputMutationState::Prepared);
        assert_eq!(prepared.resulting_revision, None);
        assert_eq!(prepared.input_ids, staged.input_ids);
        let plan = store.agent_inputs_list(&actor, &target).unwrap();
        // Losing Manage while retaining direct View/Contribute/Submit
        // blocks both deletion and publication of someone else's draft.
        access(&group.reference, None);
        assert_eq!(store.agent_inputs_list(&other, &target).unwrap(), plan);
        let shared = inspect(&other).unwrap();
        assert_eq!(shared.inputs.inputs_rev, plan.inputs_rev);
        assert_eq!(shared.inputs.staged, plan.items.len());
        assert_eq!(shared.work, None, "plan View is not private Queue access");
        assert!(matches!(
            store.agent_inputs_delete(&other, &target, &independent.input_ids, revision),
            Err(Error::Denied("Agent permission is not granted"))
        ));
        assert!(matches!(
            store.host_inputs_commit_send(&other, &followup, None),
            Err(Error::Denied("Agent permission is not granted"))
        ));
        access(&user, None);
        assert!(matches!(inspect(&other), Err(Error::Denied(_))));
        assert!(matches!(receipt(), Err(Error::Denied(_))));
        assert!(matches!(
            store.host_inputs_commit_send(&other, &followup, None),
            Err(Error::Denied(_))
        ));
        store
            .agent_inputs_abort_send(&control, true, "fixture uncertain delivery")
            .unwrap();
        assert!(matches!(receipt(), Err(Error::Denied(_))));
        access(&group.reference, Some(AgentPermissions::ALL));
        let Some(crate::HostOperationReceipt::Inputs(unknown)) = receipt().unwrap() else {
            panic!("missing original unknown receipt")
        };
        let failed = changes(&target, EventReadAfter::Checkpoint(before_failure));
        assert_eq!(failed.events.len(), 3);
        let access_change = Some(serde_json::json!({"aspect":"access"}));
        assert!(failed
            .events
            .iter()
            .all(|event| event.data == access_change));
        assert_eq!(unknown.state, AgentInputMutationState::Unknown);
        assert_eq!(unknown.input_ids, prepared.input_ids);
        assert!(matches!(
            store.host_inputs_prepare_send(
                &other,
                &target,
                &target,
                "control-send",
                Some(&staged.input_ids),
                revision
            ),
            Err(Error::Conflict(_))
        ));

        // Closing also fences an already bound followup; neither failure consumes a draft.
        store.agent_request_close(&actor, &target, None).unwrap();
        assert!(matches!(
            store.host_inputs_commit_send(&other, &followup, None),
            Err(Error::Conflict(
                "staged Agent input plan is frozen after close begins"
            ))
        ));
        assert_eq!(store.agent_inputs_list(&actor, &target).unwrap(), plan);
        assert_eq!(
            store
                .actor_queue_list(&actor, &shared_session.id)
                .unwrap()
                .len(),
            1
        );
        journal
            .finish(
                Turn {
                    id: 1,
                    prompt: "active".into(),
                    answer: String::new(),
                    model: "model".into(),
                    profile: "fixture".into(),
                    outcome: Outcome::Cancelled,
                    meta: None,
                    error: None,
                    actor: Some(actor.clone()),
                    tool_records: Vec::new(),
                    invocations: Vec::new(),
                    context_messages: Vec::new(),
                    needs_reconciliation: false,
                }
                .into(),
            )
            .await
            .unwrap();
    }
}
