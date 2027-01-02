//! AW-P6-9A: host-only, SQLite-writer-fenced admission of one real Actor Input.
//!
//! One owner, one original Agent, one original durable Session/TurnJournal.
//! The SQLite audit is immutable *admission evidence*, not a replayable queue,
//! provider receipt, new model loop, authority grant or an RPC endpoint.
//! Future multi-message queues and external RPC need a separately tested CAS.
use aw_agent_core::{
    control::{AgentSessionController, WriterEpochFence},
    input_history::{Origin, Source},
    runtime::{Delivery, HostRuntime},
    tool::{ToolBindingAuthority, WeakToolBindingAuthority},
    Agent, AgentEvent, AuthoritySegmentEvidence, Error, PrincipalId, ProviderAccounts,
    ProviderSelection, Result, TurnRecord as Turn,
};
use aw_agent_kernel::{
    actor::ActorKey,
    message::{ActorMessage, ControlKind, Kind, Scope, TurnTarget},
};
use aw_store::{
    queued_input_request_id, ActorControlAction, ActorControlAdmission, ActorControlFact,
    ActorControlState, ActorInputAdmission, ActorInputFact, ActorNoticeFact, ActorNoticeRequest,
    ActorNoticeState, ActorNoticeView, ActorQueueFact, ActorQueueRequest, ActorQueueView,
    AuthoritySteerFact, AuthoritySteerRequest, AuthoritySteerState, CustodySweep, EventReadyInput,
    InputAdmissionState, ModelAgentPauseFact, ModelProcessFact, ParticipantInputAdmission,
    QueueTarget, SessionParticipationAction, SessionStore,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    num::NonZeroU64,
    sync::{Arc, Mutex},
};

mod process;
pub use process::{AgentProcess, ProcessOwners};

/// Typed host operations. Deserializing a request grants nothing:
/// the bound Service must independently verify owner, epoch, Session, active
/// Turn and actual Runtime source before any Control effect.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum ActorOperation {
    QueryInput {
        request_id: String,
    },
    QueryControl {
        request_id: String,
    },
    ListControls,
    Control {
        request_id: String,
        message_id: u64,
        action: ActorControlAction,
    },
    InspectInput {
        request_id: String,
        note: String,
    },
    InspectControl {
        request_id: String,
        note: String,
    },
    QueryQueue {
        request_id: String,
    },
    ListQueue,
    DeleteQueue {
        request_id: String,
    },
    InspectQueue {
        request_id: String,
        note: String,
    },
    QueryNotice {
        request_id: String,
    },
    ListNotices,
    AckNotice {
        request_id: String,
        revision: u64,
    },
    InspectNotice {
        request_id: String,
        note: String,
    },
}
impl ActorOperation {
    /// Strictly parse untrusted R12 operations including unit enum variants:
    /// serde's derived internally tagged enum does not reject extra fields
    /// for unit cases even with deny_unknown_fields. A client may NEVER pass
    /// an ActorKey, owner, source, writer epoch, site or arbitrary grant.
    pub fn from_rpc_value(value: serde_json::Value) -> Result<Self> {
        Self::parse_rpc(&value)
    }

    fn parse_rpc(value: &serde_json::Value) -> Result<Self> {
        let object = value.as_object().ok_or(Error::Protocol(
            "Actor RPC operation must be a typed object",
        ))?;
        let action = object
            .get("op")
            .and_then(serde_json::Value::as_str)
            .ok_or(Error::Protocol("Actor RPC operation type missing"))?;
        let fields: &[&str] = match action {
            "query_input" | "query_control" | "query_queue" | "delete_queue" | "query_notice" => {
                &["op", "request_id"]
            }
            "list_controls" | "list_queue" | "list_notices" => &["op"],
            "inspect_input" | "inspect_control" | "inspect_queue" | "inspect_notice" => {
                &["op", "request_id", "note"]
            }
            "ack_notice" => &["op", "request_id", "revision"],
            "control" => &["op", "request_id", "message_id", "action"],
            _ => return Err(Error::Protocol("unknown Actor RPC operation")),
        };
        if object.len() != fields.len() || fields.iter().any(|field| !object.contains_key(*field)) {
            return Err(Error::Protocol(
                "Actor RPC operation contains unknown or missing fields",
            ));
        }
        Self::deserialize(value).map_err(|_| Error::Protocol("invalid typed Actor RPC operation"))
    }
}

/// Only the operation family is checked here. The transport authenticates its
/// own grant, and the live owner checks the selected branch/site at execution.
pub struct ActorMetadata(ActorOperation);

impl ActorMetadata {
    pub fn query(value: &serde_json::Value) -> Result<Self> {
        match ActorOperation::parse_rpc(value)? {
            op @ (ActorOperation::QueryInput { .. }
            | ActorOperation::QueryControl { .. }
            | ActorOperation::ListControls
            | ActorOperation::QueryQueue { .. }
            | ActorOperation::ListQueue
            | ActorOperation::QueryNotice { .. }
            | ActorOperation::ListNotices) => Ok(Self(op)),
            _ => Err(Error::Denied("Actor query requires a metadata read")),
        }
    }

    pub fn disposition(value: &serde_json::Value) -> Result<Self> {
        match ActorOperation::parse_rpc(value)? {
            op @ (ActorOperation::InspectInput { .. }
            | ActorOperation::InspectControl { .. }
            | ActorOperation::DeleteQueue { .. }
            | ActorOperation::InspectQueue { .. }
            | ActorOperation::AckNotice { .. }
            | ActorOperation::InspectNotice { .. }) => Ok(Self(op)),
            _ => Err(Error::Denied(
                "Actor operation requires an explicit disposition",
            )),
        }
    }

    pub fn apply(self, owner: &Service) -> Result<serde_json::Value> {
        owner.operate_bound(self.0).map(public_operation)
    }
}

/// Native facts stay available to the trusted owner. Only the public
/// projection serializes; it cannot reconstruct private admission evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActorOperationResult {
    Input { fact: Box<ActorInputFact> },
    Control { fact: ActorControlFact },
    Controls { facts: Vec<ActorControlFact> },
    Queue { fact: ActorQueueView },
    Queued { facts: Vec<ActorQueueView> },
    Notice { fact: ActorNoticeView },
    Notices { facts: Vec<ActorNoticeView> },
}
/// Explicit bounded white-listed public Actor facts; never serialize raw
/// Input digests, ciphertext refs, process identity or issuer credentials.
pub fn public_operation(result: ActorOperationResult) -> serde_json::Value {
    result.public_value()
}

impl Serialize for ActorOperationResult {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.public_value().serialize(serializer)
    }
}

impl ActorOperationResult {
    fn public_value(&self) -> serde_json::Value {
        match self {
            ActorOperationResult::Input { fact } => serde_json::json!({
                "kind":"input","request_id":fact.admission.request_id,
                "state":fact.state,"turn_id":fact.admission.turn_id,"note":fact.note,
            }),
            ActorOperationResult::Control { fact } => serde_json::json!({
                "kind":"control","request_id":fact.admission.request_id,
                "state":fact.state,"action":fact.admission.action,
                "turn_id":fact.admission.turn_id,"note":fact.note,
            }),
            ActorOperationResult::Controls { facts } => serde_json::json!({
                "kind":"controls","facts":facts.iter().map(|fact|serde_json::json!({
                    "request_id":fact.admission.request_id,"state":fact.state,
                    "action":fact.admission.action,"turn_id":fact.admission.turn_id,
                    "note":fact.note,
                })).collect::<Vec<_>>(),
            }),
            ActorOperationResult::Queue { fact } => serde_json::json!({"kind":"queue","fact":fact}),
            ActorOperationResult::Queued { facts } => {
                serde_json::json!({"kind":"queued","facts":facts})
            }
            ActorOperationResult::Notice { fact } => {
                serde_json::json!({"kind":"notice","fact":fact})
            }
            ActorOperationResult::Notices { facts } => {
                serde_json::json!({"kind":"notices","facts":facts})
            }
        }
    }
}

#[derive(Clone, Copy)]
enum ReceiptScope<'a> {
    Owner,
    Bound(&'a Service),
}

impl ReceiptScope<'_> {
    fn includes(self, branch: &str, site: Option<&str>) -> bool {
        match self {
            Self::Owner => true,
            Self::Bound(owner) => branch == owner.branch && site.is_none_or(|s| s == owner.site),
        }
    }

    fn require(self, branch: &str, site: Option<&str>) -> Result<()> {
        self.includes(branch, site)
            .then_some(())
            .ok_or(Error::Denied(
                "Actor operation targets another branch or site",
            ))
    }

    /// Count only the selected rows. Overflow is never a truncated success.
    fn collect<T>(self, rows: impl Iterator<Item = T>) -> Result<Vec<T>> {
        const MAX_RPC_FACTS: usize = 128;
        if matches!(self, Self::Owner) {
            return Ok(rows.collect());
        }
        let facts: Vec<_> = rows.take(MAX_RPC_FACTS + 1).collect();
        if facts.len() > MAX_RPC_FACTS {
            return Err(Error::Limit(
                "Actor RPC list exceeds 128 entries; use exact query",
            ));
        }
        Ok(facts)
    }
}

/// Existing host-only current-Turn `Service::control` is the only mutable
/// signal path. R12's independent reader may invoke it on an *already*
/// journal-dispatching Actor while the owning Agent is awaiting a provider.
impl crate::headless::LiveControlPort for Service {
    fn apply(&self, operation: serde_json::Value) -> Result<serde_json::Value> {
        let (id, message_id, action) = match ActorOperation::from_rpc_value(operation)? {
            ActorOperation::Control {
                request_id,
                message_id,
                action,
            } => (request_id, message_id, action),
            _ => {
                return Err(Error::Denied(
                    "live Actor port accepts only exact typed Control",
                ))
            }
        };
        self.controller.verify_current_binding()?;
        let fact = self.control(id, action, message_id)?;
        Ok(public_operation(ActorOperationResult::Control { fact }))
    }
}

struct DurableFence {
    store: SessionStore,
    owner: PrincipalId,
    session: String,
    epoch: u64,
}
impl WriterEpochFence for DurableFence {
    fn verify(&self) -> Result<()> {
        self.store
            .actor_input_writer_fence(&self.owner, &self.session, self.epoch)
    }
}

pub(crate) const RESTART_REQUIRED: &str = "Execution blocked: restart the Actor owner, then \
    recheck the original Input and any outstanding effects. Do not replay.";

#[derive(Default)]
struct State {
    input: Option<ActorInputAdmission>,
    input_sender: Option<ActorKey>,
    source: Source,
    busy: bool,
    poisoned: bool,
    claiming: bool,
}
enum Submission<'a> {
    Direct(Source),
    Queue(&'a mut ActorQueueFact, Source),
}

enum Continuation<'a> {
    Parent(&'a aw_agent_core::AgentExecutionBinding, u64),
    JobEvent(&'a str),
}

// Only this live receiver witnessed the authenticated projection. Neither a
// shared jc_ ID nor an audit sender string proves which path submitted it.
type ContinuationOrigins = std::collections::BTreeMap<String, (String, Origin)>;

#[derive(Clone)]
pub struct ParticipantControlAuthority {
    provider_accounts: ProviderAccounts,
    tool_authority: ToolBindingAuthority,
    session_id: String,
    branch_id: String,
    agent_ref: String,
}

struct ParticipantAuthorityAdmission<'a> {
    provider_accounts: &'a ProviderAccounts,
    tool_authority: &'a ToolBindingAuthority,
    participant: &'a PrincipalId,
    selected: &'a ProviderSelection,
    participation: &'a aw_store::SessionParticipationEvidence,
    action: SessionParticipationAction,
    request_id: &'a str,
    branch: &'a aw_store::BranchInfo,
    turn_id: u64,
}

// Keep this separate from State: the Runtime holds its admission lock while
// committing a control; other paths enter Runtime while holding State.
type UpdateSources = Arc<Mutex<std::collections::BTreeMap<(u64, [u8; 32]), Source>>>;

/// Host-owned first-party durable admission adapter. Construct only from a
/// real current SQLite Session writer and a Session-bound Runtime Actor.
#[derive(Clone)]
pub struct Service {
    store: SessionStore,
    owner: PrincipalId,
    actor: ActorKey,
    epoch: NonZeroU64,
    session: String,
    branch: String,
    site: String,
    controller: AgentSessionController,
    control_source: Source,
    update_sources: UpdateSources,
    agent_tools: Option<WeakToolBindingAuthority>,
    worker_journal: Option<Arc<aw_store::SessionHandle>>,
    source_execution: Option<aw_store::SandboxExecution>,
    // Queue append and claim/ACK share this gate: a normal in-flight claim
    // must finish before send checks the original uncertainty flags.
    queue_admission: Arc<Mutex<ContinuationOrigins>>,
    state: Arc<Mutex<State>>,
    change: Arc<tokio::sync::Notify>,
}
struct RunGuard {
    state: Arc<Mutex<State>>,
    change: Arc<tokio::sync::Notify>,
    finished: bool,
}
impl RunGuard {
    fn done(&mut self) -> Result<()> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::Storage("Actor owner state lock poisoned"))?;
        state.busy = false;
        state.input = None;
        state.input_sender = None;
        state.source = Source::default();
        drop(state);
        self.change.notify_waiters();
        self.finished = true;
        Ok(())
    }
}
impl Drop for RunGuard {
    fn drop(&mut self) {
        if !self.finished {
            if let Ok(mut state) = self.state.lock() {
                state.poisoned = true;
                state.busy = false;
            }
            self.change.notify_waiters();
        }
    }
}
fn label(key: ActorKey) -> String {
    key.to_string()
}
/// Stage against the attached Actor without waking a background driver.
/// The foreground host must explicitly claim the exact published Input.
pub struct ForegroundReceiver<'a> {
    canonical: &'a str,
    owner: &'a Service,
    source: Source,
}
impl<'a> ForegroundReceiver<'a> {
    /// Attribute the original Add, never a client replaying prior staging.
    pub fn new(
        canonical: &'a str,
        owner: &'a Service,
        disposition: aw_host::service::inputs::AddDisposition,
        source: Source,
    ) -> Self {
        use aw_host::service::inputs::AddDisposition;
        Self {
            canonical,
            owner,
            source: match disposition {
                AddDisposition::Added => source,
                AddDisposition::Replayed => Source::default(),
            },
        }
    }

    pub fn inputs<'b>(
        &'b self,
        service: &'b aw_host::Service,
    ) -> aw_host::service::Inputs<'b, Self> {
        service
            .inputs(self)
            .with_followup_source(self.source.clone())
    }
}
impl aw_host::service::InputRuntime for ForegroundReceiver<'_> {
    type Owner = Service;

    fn owner(&self, canonical: &str) -> Result<Service> {
        if canonical != self.canonical {
            return Err(Error::Conflict("foreground receiver changed"));
        }
        Ok(self.owner.clone().with_control_source(self.source.clone()))
    }

    fn wake(&self, _: &str) -> Result<()> {
        Ok(())
    }
}

impl aw_host::service::InputOwner for Service {
    fn binding(&self) -> aw_host::service::InputOwnerBinding<'_> {
        let (owner, session, branch, site, epoch) = self.bound_peer_scope();
        aw_host::service::InputOwnerBinding::new(&self.store, owner, session, branch, site, epoch)
    }

    fn stage(
        &self,
        control: &aw_store::AgentInputSendControl,
    ) -> Result<aw_agent_core::AuthoritySegment> {
        self.stage_host_authority_update(
            control.turn,
            &control.request_id,
            control.boundary,
            control.text(),
        )
    }

    fn publish_control<T>(
        &self,
        control: &aw_store::AgentInputSendControl,
        commit: impl FnOnce(&aw_agent_core::AuthoritySegment) -> Result<T>,
    ) -> std::result::Result<T, (Error, Option<aw_agent_core::AuthoritySegment>)> {
        self.commit_host_authority_update(
            control.turn,
            &control.request_id,
            control.boundary,
            control.text(),
            |segment| {
                let result = commit(segment)?;
                if self.control_source != Source::default() {
                    if let Ok(mut labels) = self.update_sources.lock() {
                        labels.retain(|(turn, _), _| *turn == control.turn);
                        labels.insert(
                            (control.turn, segment.fingerprint),
                            self.control_source.clone().native_control(),
                        );
                    }
                }
                Ok(result)
            },
        )
        .map_err(|error| (error, None))
    }

    fn withdraw(
        &self,
        control: &aw_store::AgentInputSendControl,
        segment: &aw_agent_core::AuthoritySegment,
    ) -> Result<()> {
        self.withdraw_host_authority_update(control.turn, &control.request_id, segment.fingerprint)
    }
}

// A plain Queue driver cannot replace a delegation's budget journal. A
// history-only fork is not the child lifecycle branch.
pub(crate) fn require_ordinary_driver(
    store: &SessionStore,
    actor: &PrincipalId,
    session: &str,
    branch: &str,
) -> Result<()> {
    let Some(child) = store.subagent_for_child_session(actor, session)? else {
        return Ok(());
    };
    if matches!(child.state.as_str(), "admitted" | "running" | "interrupted") {
        let (binding, _) = store.agent_constructor_child(actor, &child.id)?;
        if binding.branch_id == branch {
            return Err(Error::Conflict(
                "delegated Agent requires its original live worker; inspect interrupted work",
            ));
        }
    }
    Ok(())
}

impl Service {
    /// Attribute only controls committed through this host's clone.
    /// The Runtime must still accept the exact original Turn and segment.
    fn with_control_source(mut self, source: Source) -> Self {
        self.control_source = source;
        self
    }

    /// Clones share one original live owner; equal binding fields are insufficient.
    pub(crate) fn same_instance(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.state, &other.state)
    }

    pub fn new(
        store: SessionStore,
        runtime: Arc<Mutex<HostRuntime>>,
        owner: PrincipalId,
        actor: ActorKey,
        epoch: NonZeroU64,
        session: impl Into<String>,
        branch: impl Into<String>,
    ) -> Result<Self> {
        let session = session.into();
        let branch = branch.into();
        store.actor_input_writer_fence(&owner, &session, epoch.get())?;
        let stored = store.session(&owner, &session)?;
        if stored.owner != owner {
            return Err(Error::Denied(
                "durable Actor owner must own the actual Session",
            ));
        }
        let branch_row = store
            .branches(&owner, &session)?
            .into_iter()
            .find(|row| row.id == branch)
            .ok_or(Error::Denied("Actor owner branch unavailable"))?;
        if branch_row.active_run.is_some() {
            return Err(Error::Conflict("Actor owner cannot attach to busy branch"));
        }
        let site = {
            let runtime = runtime
                .lock()
                .map_err(|_| Error::Storage("Actor Runtime lock poisoned"))?;
            let binding = runtime.session_binding(&owner, actor, Some(epoch))?;
            if binding.session_id() != session {
                return Err(Error::Denied(
                    "Actor Runtime binding differs from durable Session",
                ));
            }
            if runtime.pending(&owner, actor, Some(epoch))? != 0 {
                return Err(Error::Conflict(
                    "Actor owner attaches only to empty in-memory mailbox",
                ));
            }
            runtime
                .envelope(&owner, actor, Some(epoch))?
                .site()
                .to_owned()
        };
        let fence = Arc::new(DurableFence {
            store: store.clone(),
            owner: owner.clone(),
            session: session.clone(),
            epoch: epoch.get(),
        });
        let state = Arc::new(Mutex::new(State::default()));
        let inputs = state.clone();
        let update_sources = UpdateSources::default();
        let updates = update_sources.clone();
        let controller = AgentSessionController::new(runtime, owner.clone(), actor, Some(epoch))?
            .with_writer_fence(fence)?
            .with_input_sources(move |turn, segment| {
                // A same-Turn control never inherits its opening Input's source.
                if segment.boundary != aw_agent_core::AuthorityBoundaryKind::Input {
                    return updates
                        .lock()
                        .ok()
                        .and_then(|mut labels| labels.remove(&(turn, segment.fingerprint)))
                        .unwrap_or_default();
                }
                inputs
                    .lock()
                    .ok()
                    .filter(|s| s.busy && s.input.as_ref().is_some_and(|i| i.turn_id == turn))
                    .map(|s| s.source.clone())
                    .unwrap_or_default()
            });
        let change = Arc::new(tokio::sync::Notify::new());
        Ok(Self {
            store,
            owner,
            actor,
            epoch,
            session,
            branch,
            site,
            controller,
            control_source: Source::default(),
            update_sources,
            agent_tools: None,
            worker_journal: None,
            source_execution: None,
            queue_admission: Arc::default(),
            state,
            change,
        })
    }

    /// Attach the existing durable Agent to one first-party Actor owner using
    /// only current SessionStore writer evidence and the Agent's exact current
    /// tool envelope. No caller supplies an Actor key, grant, site or epoch.
    pub fn attach_for_agent(
        store: SessionStore,
        session: &str,
        branch: &str,
        agent: &Agent,
    ) -> Result<Self> {
        use aw_agent_core::runtime::SessionBinding;
        use aw_agent_kernel::{
            actor::{ActorState, RuntimeKey},
            capability::Effect,
            envelope::{Access, Budget, EnvelopeSpec, Network},
        };

        let owner = agent.actor().clone();
        let binding = agent.execution_binding().ok_or(Error::Denied(
            "Actor owner attachment requires a Session-derived Agent identity",
        ))?;
        if binding.session_id() != session || binding.branch_id() != branch {
            return Err(Error::Denied(
                "Actor owner attachment Session differs from Agent identity",
            ));
        }
        let stored = store.session(&owner, session)?;
        let writer = store.workspace_writer(&owner, None, &stored.workspace_id)?;
        let epoch = NonZeroU64::new(writer.writer_epoch)
            .ok_or(Error::Denied("Agent writer epoch is unavailable"))?;
        if writer.state != "active" {
            return Err(Error::Denied("Agent Workspace writer is not active"));
        }
        store.actor_input_writer_fence(&owner, session, epoch.get())?;

        let grants = agent.requested_tool_envelope_grants()?;
        let access = if grants
            .iter()
            .any(|grant| matches!(grant.effect, Effect::Write | Effect::Unknown))
        {
            Access::ReadWrite
        } else {
            Access::ReadOnly
        };
        let process = grants
            .iter()
            .any(|grant| matches!(grant.effect, Effect::Process | Effect::Unknown));
        let site = agent.tool_execution_site().to_owned();

        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce)
            .map_err(|_| Error::Storage("Actor Runtime nonce unavailable"))?;
        let runtime_key = RuntimeKey {
            id: NonZeroU64::new(u64::from_le_bytes(
                nonce[..8]
                    .try_into()
                    .map_err(|_| Error::Storage("Actor Runtime nonce malformed"))?,
            ))
            .ok_or(Error::Storage("Actor Runtime ID was zero"))?,
            generation: NonZeroU64::new(u64::from_le_bytes(
                nonce[8..]
                    .try_into()
                    .map_err(|_| Error::Storage("Actor Runtime generation malformed"))?,
            ))
            .ok_or(Error::Storage("Actor Runtime generation was zero"))?,
        };
        let mut runtime = HostRuntime::new(owner.clone(), site.clone(), runtime_key, 64, 32)?;
        let actor = runtime.bind_agent(
            &owner,
            SessionBinding::from_trusted_host(session, Some(epoch))?,
            None,
            EnvelopeSpec {
                actor: owner.as_str().to_owned(),
                site,
                revision: 1,
                access,
                network: Network::Deny,
                process,
                tty: false,
                microphone: false,
                speaker: false,
                budget: Budget {
                    max_model_rounds: 32,
                    max_tool_calls: 128,
                    max_children: 64,
                    max_depth: 8,
                    max_output_bytes: agent.options().max_output_bytes.min(1024 * 1024),
                },
                grants,
            },
            "agent-session",
        )?;
        runtime.record_state(&owner, actor, Some(epoch), ActorState::Running)?;
        let mut service = Self::new(
            store,
            Arc::new(Mutex::new(runtime)),
            owner,
            actor,
            epoch,
            session,
            branch,
        )?;
        service.verify_rpc_agent(agent)?;
        service.agent_tools = Some(agent.tool_binding_authority().downgrade());
        Ok(service)
    }

    /// Supply the same Arc installed by Agent::load_history before publishing
    /// the Service. The scoped journal begin checks the original cursor by identity.
    pub fn with_worker_journal(mut self, journal: Arc<aw_store::SessionHandle>) -> Result<Self> {
        if !self.shares_store(&journal.store())
            || journal.session_id() != self.session
            || journal.branch()?.id != self.branch
        {
            return Err(Error::Denied("worker journal differs from Actor owner"));
        }
        self.worker_journal = Some(journal);
        Ok(self)
    }

    /// Attach the exact native source scope to the same original Actor
    /// and journaled Agent. All other constructors remain source-unaware.
    pub fn attach_for_agent_with_source(
        store: SessionStore,
        agent: &Agent,
        source: aw_store::SandboxExecution,
    ) -> Result<Self> {
        if agent.execution_binding() != Some(source.agent())
            || agent.actor() != source.actor()
            || !source.matches_tools(&agent.tool_binding_authority())
        {
            return Err(Error::Denied(
                "source execution belongs to another original Agent/tool authority",
            ));
        }
        let mut service = Self::attach_for_agent(
            store,
            source.agent().session_id(),
            source.agent().branch_id(),
            agent,
        )?;
        if service.epoch.get() != source.writer_epoch() {
            return Err(Error::Denied("source execution writer epoch changed"));
        }
        service.source_execution = Some(source);
        Ok(service)
    }

    fn prepare_input(&self, admission: ActorInputAdmission) -> Result<ActorInputFact> {
        match &self.source_execution {
            Some(source) => self
                .store
                .actor_input_prepare_with_source(source, admission),
            None => self.store.actor_input_prepare(&self.owner, admission),
        }
    }

    fn transition_input(
        &self,
        admission: &ActorInputAdmission,
        expect: InputAdmissionState,
        next: InputAdmissionState,
    ) -> Result<ActorInputFact> {
        match &self.source_execution {
            Some(source) => self
                .store
                .actor_input_transition_with_source(source, admission, expect, next),
            None => self
                .store
                .actor_input_transition(&self.owner, admission, expect, next),
        }
    }

    /// One accepted Input per current branch view. We never persist prompt
    /// text in audit; the original Agent's TurnJournal records user text ONLY
    /// after a guarded claim and factual TurnStart. A repeated request ID
    /// cannot re-enter even after process restart.
    fn participant_tool_envelope_ref(
        authority: &ToolBindingAuthority,
        actor: &PrincipalId,
    ) -> Result<String> {
        let bindings = authority.permitted_bindings(actor)?;
        let mut hash = Sha256::new();
        hash.update(b"aw-shared-session-tool-envelope-v1\0");
        hash.update((actor.as_str().len() as u64).to_be_bytes());
        hash.update(actor.as_str().as_bytes());
        for binding in bindings {
            for part in [
                binding.name.as_str(),
                binding.source.kind_label(),
                binding.source.id.as_str(),
                binding.execution_site.as_str(),
            ] {
                hash.update((part.len() as u64).to_be_bytes());
                hash.update(part.as_bytes());
            }
            hash.update(binding.registry_revision.to_be_bytes());
            hash.update(binding.authority_revision.to_be_bytes());
            hash.update(binding.source.epoch.to_be_bytes());
            hash.update([match binding.effect {
                aw_agent_core::ToolEffect::Read => 0,
                aw_agent_core::ToolEffect::Write => 1,
                aw_agent_core::ToolEffect::Process => 2,
                aw_agent_core::ToolEffect::Control => 3,
                aw_agent_core::ToolEffect::Unknown => 4,
            }]);
        }
        Ok(format!("tools:{:x}", hash.finalize()))
    }

    fn participant_authority_admission(
        &self,
        request: ParticipantAuthorityAdmission<'_>,
    ) -> Result<ParticipantInputAdmission> {
        let ParticipantAuthorityAdmission {
            provider_accounts,
            tool_authority,
            participant,
            selected,
            participation,
            action,
            request_id,
            branch,
            turn_id,
        } = request;
        provider_accounts.select_exact(participant, selected.identity())?;
        if participation.actor != *participant
            || participation.session_id != self.session
            || participation.owner
            || !participation.permissions.allows(action)
        {
            return Err(Error::Denied(
                "participant action requires exact current collaboration/provider authority",
            ));
        }
        let access_generation = self.store.authorize_participant_model_context(
            participant,
            &self.session,
            &branch.id,
            selected.identity(),
            action,
        )?;

        let payer_ref = AuthoritySegmentEvidence::payer_ref(selected.identity())?;
        let provider_model_ceiling_ref =
            AuthoritySegmentEvidence::provider_model_ceiling_ref(selected.identity())?;
        let tool_envelope_ref = Self::participant_tool_envelope_ref(tool_authority, participant)?;
        let disclosure_projection_ref = format!(
            "full-session:{}:audience:{}",
            self.session, participation.audience_epoch
        );

        let identity_json = serde_json::to_vec(selected.identity())
            .map_err(|_| Error::Protocol("cannot fingerprint participant provider identity"))?;
        let mut context = Sha256::new();
        context.update(b"aw-shared-session-context-v2\0");
        for part in [
            self.session.as_bytes(),
            self.branch.as_bytes(),
            branch.head.as_bytes(),
            request_id.as_bytes(),
            participant.as_str().as_bytes(),
            payer_ref.as_bytes(),
            provider_model_ceiling_ref.as_bytes(),
            tool_envelope_ref.as_bytes(),
            disclosure_projection_ref.as_bytes(),
            identity_json.as_slice(),
        ] {
            context.update((part.len() as u64).to_be_bytes());
            context.update(part);
        }
        context.update(branch.revision.to_be_bytes());
        context.update(turn_id.to_be_bytes());
        context.update(participation.membership_epoch.to_be_bytes());
        context.update(participation.audience_epoch.to_be_bytes());
        context.update(access_generation);
        let context_fingerprint: [u8; 32] = context.finalize().into();

        let mut causal = Sha256::new();
        causal.update(match action {
            SessionParticipationAction::Submit => {
                b"aw-shared-session-input-causal-root-v1\0".as_slice()
            }
            SessionParticipationAction::Control => {
                b"aw-shared-session-control-causal-root-v1\0".as_slice()
            }
            SessionParticipationAction::View
            | SessionParticipationAction::Contribute
            | SessionParticipationAction::Manage => {
                b"aw-shared-session-other-causal-root-v1\0".as_slice()
            }
        });
        for part in [
            self.session.as_bytes(),
            request_id.as_bytes(),
            participant.as_str().as_bytes(),
        ] {
            causal.update((part.len() as u64).to_be_bytes());
            causal.update(part);
        }
        let causal_root = format!(
            "{}:{:x}",
            if action == SessionParticipationAction::Submit {
                "input"
            } else {
                "control"
            },
            causal.finalize()
        );

        let admission = ParticipantInputAdmission {
            actor: participant.clone(),
            identity: selected.identity().clone(),
            membership_epoch: participation.membership_epoch,
            audience_epoch: participation.audience_epoch,
            access_generation: Some(access_generation),
            causal_root,
            payer_ref,
            provider_model_ceiling_ref,
            tool_envelope_ref,
            disclosure_projection_ref,
            context_fingerprint,
        };
        admission.validate()?;
        Ok(admission)
    }

    /// Submit one shared participant Input into this same Agent/Session queue.
    /// The participant supplies no ActorKey, writer, tool grant or payer token:
    /// all authority is resolved from current host stores before admission.
    pub fn submit_participant_text(
        &self,
        agent: &Agent,
        participant: &PrincipalId,
        selected: &ProviderSelection,
        text: &str,
    ) -> Result<ActorInputFact> {
        self.submit_participant_text_from(self.actor, agent, participant, selected, text)
    }

    /// Host-only child Input. Runtime verifies the immediate parent before
    /// accepting the message; the dispatch receipt retains its original sender.
    pub fn submit_participant_child_text(
        &self,
        parent: ActorKey,
        agent: &Agent,
        participant: &PrincipalId,
        selected: &ProviderSelection,
        text: &str,
    ) -> Result<ActorInputFact> {
        if parent == self.actor {
            return Err(Error::Denied("child Input requires its parent Actor"));
        }
        self.submit_participant_text_from(parent, agent, participant, selected, text)
    }

    fn submit_participant_text_from(
        &self,
        sender: ActorKey,
        agent: &Agent,
        participant: &PrincipalId,
        selected: &ProviderSelection,
        text: &str,
    ) -> Result<ActorInputFact> {
        if self.source_execution.is_some() {
            return Err(Error::Denied(
                "native source Actor does not admit participant Inputs",
            ));
        }
        if text.is_empty() || text.len() > crate::config::MAX_PROMPT_BYTES || text.contains('\0') {
            return Err(Error::Denied(
                "participant Agent Input text is invalid or too large",
            ));
        }
        self.verify_rpc_agent(agent)?;
        let participation = self.store.authorize_session_participation(
            participant,
            &self.session,
            SessionParticipationAction::Submit,
        )?;
        let turn = agent.next_turn_id();
        let branch = self
            .store
            .branches(&self.owner, &self.session)?
            .into_iter()
            .find(|row| row.id == self.branch)
            .ok_or(Error::Denied("Actor owner branch disappeared"))?;

        let mut request_hash = Sha256::new();
        request_hash.update(b"aw-shared-session-input-v1\0");
        for part in [
            self.session.as_bytes(),
            self.branch.as_bytes(),
            participant.as_str().as_bytes(),
            &turn.to_be_bytes(),
            text.as_bytes(),
        ] {
            request_hash.update((part.len() as u64).to_be_bytes());
            request_hash.update(part);
        }
        let request_id = format!("pi_{:x}", request_hash.finalize());
        if let Ok(existing) = self.fact(&request_id) {
            return Err(match existing.state {
                InputAdmissionState::Settled => {
                    Error::Conflict("participant Agent Input already settled; do not replay")
                }
                _ => Error::Conflict(
                    "participant Agent Input already exists or is uncertain; inspect before retry",
                ),
            });
        }
        let provider_accounts = agent.provider_accounts();
        let tool_authority = agent.tool_binding_authority();
        let participant_admission =
            self.participant_authority_admission(ParticipantAuthorityAdmission {
                provider_accounts: &provider_accounts,
                tool_authority: &tool_authority,
                participant,
                selected,
                participation: &participation,
                action: SessionParticipationAction::Submit,
                request_id: &request_id,
                branch: &branch,
                turn_id: turn,
            })?;
        self.submit_inner_with_participant(
            agent,
            request_id,
            self.immediate_text_input(sender, turn, text)?,
            Some(participant_admission),
        )
    }

    pub fn participant_control_authority(
        &self,
        agent: &Agent,
    ) -> Result<ParticipantControlAuthority> {
        if self.source_execution.is_some() {
            return Err(Error::Denied(
                "native source Actor does not admit participant Control",
            ));
        }
        self.verify_rpc_agent(agent)?;
        let scope = agent.journal_scope()?.ok_or(Error::Denied(
            "participant Control requires a journaled Agent",
        ))?;
        let execution = agent.execution_binding().ok_or(Error::Denied(
            "participant Control requires a bound Agent identity",
        ))?;
        if scope.session_id != self.session
            || scope.branch_id != self.branch
            || execution.session_id() != self.session
            || execution.branch_id() != self.branch
        {
            return Err(Error::Denied(
                "participant Control authority differs from owning Session/branch",
            ));
        }
        Ok(ParticipantControlAuthority {
            provider_accounts: agent.provider_accounts(),
            tool_authority: agent.tool_binding_authority(),
            session_id: self.session.clone(),
            branch_id: self.branch.clone(),
            agent_ref: execution.canonical_ref().to_owned(),
        })
    }

    pub fn prepare_participant_control(
        &self,
        agent: &Agent,
        participant: &PrincipalId,
        selected: &ProviderSelection,
        turn_id: u64,
        request_id: &str,
    ) -> Result<ParticipantInputAdmission> {
        let authority = self.participant_control_authority(agent)?;
        self.prepare_participant_control_live(
            &authority,
            participant,
            selected,
            turn_id,
            request_id,
        )
    }

    pub fn prepare_participant_control_live(
        &self,
        authority: &ParticipantControlAuthority,
        participant: &PrincipalId,
        selected: &ProviderSelection,
        turn_id: u64,
        request_id: &str,
    ) -> Result<ParticipantInputAdmission> {
        if self.source_execution.is_some() {
            return Err(Error::Denied(
                "native source Actor does not admit steering or shared authority changes",
            ));
        }
        if authority.session_id != self.session
            || authority.branch_id != self.branch
            || authority.agent_ref.is_empty()
        {
            return Err(Error::Denied(
                "participant Control coordinator snapshot is stale or foreign",
            ));
        }
        if turn_id == 0
            || request_id.is_empty()
            || request_id.len() > 128
            || !request_id.is_ascii()
            || request_id.chars().any(char::is_control)
        {
            return Err(Error::Denied("participant Control identity is invalid"));
        }
        self.verify_rpc_state()?;
        let participation = self.store.authorize_session_participation(
            participant,
            &self.session,
            SessionParticipationAction::Control,
        )?;
        let branch = self
            .store
            .branches(&self.owner, &self.session)?
            .into_iter()
            .find(|row| row.id == self.branch)
            .ok_or(Error::Denied("Actor owner branch disappeared"))?;
        self.participant_authority_admission(ParticipantAuthorityAdmission {
            provider_accounts: &authority.provider_accounts,
            tool_authority: &authority.tool_authority,
            participant,
            selected,
            participation: &participation,
            action: SessionParticipationAction::Control,
            request_id,
            branch: &branch,
            turn_id,
        })
    }

    pub fn submit_participant_control(
        &self,
        participant: ParticipantInputAdmission,
        boundary: aw_agent_core::AuthorityBoundaryKind,
        turn_id: u64,
        request_id: &str,
        canonical_target: &str,
        text: &str,
    ) -> Result<AuthoritySteerFact> {
        if self.source_execution.is_some() {
            return Err(Error::Denied(
                "native source Actor does not admit steering or shared authority changes",
            ));
        }
        if !matches!(
            boundary,
            aw_agent_core::AuthorityBoundaryKind::Steer
                | aw_agent_core::AuthorityBoundaryKind::Interrupt
        ) {
            return Err(Error::Denied(
                "participant Control must be steer or interrupt",
            ));
        }
        participant.validate()?;
        if participant.actor == self.owner
            || turn_id == 0
            || request_id.is_empty()
            || request_id.len() > 128
            || !request_id.is_ascii()
            || request_id.chars().any(char::is_control)
            || canonical_target.is_empty()
            || canonical_target.len() > 1024
            || !canonical_target.is_ascii()
            || canonical_target.chars().any(char::is_control)
            || text.is_empty()
            || text.len() > 64 * 1024
            || text.contains('\0')
        {
            return Err(Error::Denied("participant Control request is invalid"));
        }
        self.verify_rpc_state()?;
        let evidence = participant.authority_segment_evidence()?;
        let request = AuthoritySteerRequest {
            request_id: request_id.to_owned(),
            session_id: self.session.clone(),
            branch_id: self.branch.clone(),
            writer_epoch: self.epoch.get(),
            turn_id,
            canonical_target: canonical_target.to_owned(),
            participant: Some(participant),
        };
        if let Some(fact) =
            self.store
                .participant_control_replay(&self.owner, &request, boundary, text)?
        {
            return Ok(fact);
        }
        let prepared = self
            .store
            .authority_steer_prepare(&self.owner, request, text)?;
        match self.controller.admit_committed_authority_update(
            turn_id,
            boundary,
            request_id,
            text,
            evidence,
            |segment| {
                self.store
                    .authority_steer_accept(&self.owner, &prepared, segment)
            },
        ) {
            Ok(accepted) => Ok(accepted),
            Err(error) => {
                // The Runtime did not publish this update. If the original
                // acceptance transaction itself had an ambiguous outcome,
                // keep the factual receipt for explicit inspection.
                if self
                    .store
                    .authority_steer_reject_prepared(
                        &self.owner,
                        &prepared,
                        "participant Control failed before Runtime publication",
                    )
                    .is_err()
                {
                    if let Ok(current) =
                        self.store
                            .authority_steer_fact(&self.owner, &self.session, request_id)
                    {
                        if current.state == AuthoritySteerState::Accepted {
                            let _ = self.store.authority_steer_mark_unknown(
                                &self.owner, &current,
                                "participant Control acceptance outcome uncertain; Runtime update not published",
                            );
                        }
                    }
                }
                Err(error)
            }
        }
    }

    /// Split staging requires external Step exclusion through publication.
    /// The stock Host uses committed admission instead.
    pub fn stage_host_authority_update(
        &self,
        turn_id: u64,
        request_id: &str,
        boundary: aw_agent_core::AuthorityBoundaryKind,
        text: &str,
    ) -> Result<aw_agent_core::AuthoritySegment> {
        self.commit_host_authority_update(turn_id, request_id, boundary, text, |segment| {
            Ok(segment.clone())
        })
    }

    fn commit_host_authority_update<T>(
        &self,
        turn_id: u64,
        request_id: &str,
        boundary: aw_agent_core::AuthorityBoundaryKind,
        text: &str,
        commit: impl FnOnce(&aw_agent_core::AuthoritySegment) -> Result<T>,
    ) -> Result<T> {
        if self.source_execution.is_some() {
            return Err(Error::Denied(
                "native source Actor does not admit steering or shared authority changes",
            ));
        }
        self.verify_rpc_state()?;
        self.controller
            .admit_committed_authority_update(turn_id, boundary, request_id, text, None, commit)
    }

    pub fn withdraw_host_authority_update(
        &self,
        turn_id: u64,
        request_id: &str,
        fingerprint: [u8; 32],
    ) -> Result<()> {
        self.verify_rpc_state()?;
        self.controller
            .discard_authority_steer(turn_id, request_id, fingerprint)
    }

    pub fn submit(
        &self,
        agent: &Agent,
        request_id: impl Into<String>,
        message: ActorMessage,
    ) -> Result<ActorInputFact> {
        self.submit_inner_with_participant(agent, request_id, message, None)
    }

    fn submit_inner_with_participant(
        &self,
        agent: &Agent,
        request_id: impl Into<String>,
        message: ActorMessage,
        participant: Option<ParticipantInputAdmission>,
    ) -> Result<ActorInputFact> {
        let delegated = participant.is_some() && message.from != self.actor;
        self.submit_prepared(
            agent,
            request_id.into(),
            message,
            Submission::Direct(if delegated {
                Source::new(Origin::Agent)
            } else {
                Source::default()
            }),
            participant,
            |admission| self.prepare_input(admission).map(|_| ()),
        )
        .map(|(fact, ())| fact)
    }

    fn submit_prepared<T>(
        &self,
        agent: &Agent,
        request_id: String,
        message: ActorMessage,
        submission: Submission<'_>,
        participant: Option<ParticipantInputAdmission>,
        prepare: impl FnOnce(ActorInputAdmission) -> Result<T>,
    ) -> Result<(ActorInputFact, T)> {
        let (queue, source) = match submission {
            Submission::Direct(source) => (None, source),
            Submission::Queue(fact, source) => (Some(fact), source),
        };
        let from_queue = queue.is_some();
        let input_sender = message.from;
        if !from_queue && request_id.starts_with("qi_") {
            return Err(Error::Denied(
                "queue-derived Input IDs are reserved for owning Runtime",
            ));
        }
        let mut state = self.input_state()?;
        if state.busy || state.input.is_some() || (state.claiming && !from_queue) {
            return Err(Error::Conflict("Actor owner has unsettled accepted Input"));
        }
        self.verify_rpc_agent(agent)?;
        let scope = agent.journal_scope()?.ok_or(Error::Denied(
            "durable Actor owner needs an actual Session/branch journal",
        ))?;
        if scope.session_id != self.session || scope.branch_id != self.branch {
            return Err(Error::Denied(
                "Actor input Agent journal branch differs from owner binding",
            ));
        }
        if !agent.is_journaled()
            || (participant.is_none() && agent.default_identity()?.actor != self.owner)
            || message.kind != Kind::Input
            || message.to != self.actor
            || message.id != message.source_sequence
            || !matches!(message.turn, TurnTarget::Exact(id) if id == agent.next_turn_id())
        {
            return Err(Error::Denied(
                "Actor owner requires journaled exact-Turn Input",
            ));
        }
        self.store
            .actor_input_writer_fence(&self.owner, &self.session, self.epoch.get())?;
        let session = self.store.session(&self.owner, &self.session)?;
        let branch = self
            .store
            .branches(&self.owner, &self.session)?
            .into_iter()
            .find(|row| row.id == self.branch)
            .ok_or(Error::Denied("Actor owner branch disappeared"))?;
        if branch.active_run.is_some() || session.next_turn != agent.next_turn_id() {
            return Err(Error::Conflict(
                "Actor Input branch already advanced or occupied",
            ));
        }
        let admission = ActorInputAdmission {
            request_id,
            session_id: self.session.clone(),
            branch_id: self.branch.clone(),
            branch_head: branch.head,
            branch_revision: branch.revision,
            writer_epoch: self.epoch.get(),
            turn_id: session.next_turn,
            sender: label(message.from),
            target: label(message.to),
            message_id: message.id,
            payload_sha256: format!("{:x}", Sha256::digest(message.payload.as_bytes())),
            priority: message.priority,
            participant,
        };
        let receipt = prepare(admission.clone())?;
        let delivered = if let Some(participant) = &admission.participant {
            self.controller.send_with_authority(
                message,
                admission.turn_id,
                participant.authority_segment_evidence()?,
            )
        } else {
            self.controller.send(message, admission.turn_id)
        };
        match delivered {
            Ok(Delivery::Queued(_)) => {
                // The in-memory queue now contains the message. Until this
                // immutable acceptance ACK commits, it MUST NOT dispatch.
                state.input = Some(admission.clone());
                state.input_sender = Some(input_sender);
                state.source = source;
                let accepted = match queue {
                    Some(claim) => self
                        .store
                        .actor_queue_accept_input(
                            &self.owner,
                            self.source_execution.as_ref(),
                            claim,
                            &admission,
                        )
                        .map(|(fact, ack)| {
                            *claim = ack;
                            fact
                        }),
                    None => self.transition_input(
                        &admission,
                        InputAdmissionState::Prepared,
                        InputAdmissionState::Accepted,
                    ),
                };
                match accepted {
                    Ok(fact) => Ok((fact, receipt)),
                    Err(error) => {
                        state.poisoned = true;
                        self.change.notify_waiters();
                        Err(error)
                    }
                }
            }
            Ok(Delivery::Consumed) | Err(_) => {
                if self
                    .transition_input(
                        &admission,
                        InputAdmissionState::Prepared,
                        InputAdmissionState::Rejected,
                    )
                    .is_err()
                {
                    state.poisoned = true;
                }
                Err(Error::Denied(
                    "Actor Input was rejected/consumed before durable acceptance",
                ))
            }
            Ok(Delivery::Deferred(_)) | Ok(Delivery::Applied(_)) => {
                // A deferred admission lacks a durable payload/continuation;
                // an Accepted record would falsely imply a dispatchable Input.
                state.poisoned = true;
                let _ = self.transition_input(
                    &admission,
                    InputAdmissionState::Prepared,
                    InputAdmissionState::Unknown,
                );
                Err(Error::Denied(
                    "deferred Actor Input requires inspection; never replay",
                ))
            }
        }
    }
    /// Trusted, Session-wide owner API. Transports use the bound scope.
    pub fn operate(&self, op: ActorOperation) -> Result<ActorOperationResult> {
        self.operate_in(op, ReceiptScope::Owner)
    }

    /// Check the current Actor and writer on entry and again before disclosure.
    /// A refusal after a disposition is not permission to repeat it.
    pub fn operate_bound(&self, op: ActorOperation) -> Result<ActorOperationResult> {
        self.verify_rpc_state()?;
        let result = self.operate_in(op, ReceiptScope::Bound(self))?;
        self.verify_rpc_state()?;
        Ok(result)
    }

    fn operate_in(
        &self,
        op: ActorOperation,
        scope: ReceiptScope<'_>,
    ) -> Result<ActorOperationResult> {
        let input = |id: &str| -> Result<_> {
            let fact = self.fact(id)?;
            scope.require(&fact.admission.branch_id, None)?;
            Ok(fact)
        };
        let control = |id: &str| -> Result<_> {
            let fact = self.control_fact(id)?;
            scope.require(&fact.admission.branch_id, None)?;
            Ok(fact)
        };
        let queue = |id: &str| -> Result<_> {
            let fact = self.queue_fact(id)?;
            scope.require(&fact.request.branch_id, Some(&fact.request.recipient_site))?;
            Ok(fact)
        };
        let notice = |id: &str| -> Result<_> {
            let fact = self.notice_fact(id)?;
            scope.require(&fact.request.branch_id, Some(&fact.request.recipient_site))?;
            Ok(fact)
        };
        // Dispositions must check the original target before entering its
        // writer. Queries project the very fact that passed the scope check.
        let bound = matches!(scope, ReceiptScope::Bound(_));
        match op {
            ActorOperation::QueryInput { request_id } => Ok(ActorOperationResult::Input {
                fact: Box::new(input(&request_id)?),
            }),
            ActorOperation::QueryControl { request_id } => Ok(ActorOperationResult::Control {
                fact: control(&request_id)?,
            }),
            ActorOperation::ListControls => Ok(ActorOperationResult::Controls {
                facts: scope.collect(
                    self.controls()?
                        .into_iter()
                        .filter(|f| scope.includes(&f.admission.branch_id, None)),
                )?,
            }),
            ActorOperation::Control {
                request_id,
                message_id,
                action,
            } => {
                if bound {
                    return Err(Error::Denied(
                        "external Actor Control requires an independently authenticated live-turn driver",
                    ));
                }
                Ok(ActorOperationResult::Control {
                    fact: self.control(request_id, action, message_id)?,
                })
            }
            ActorOperation::InspectInput { request_id, note } => {
                if bound {
                    input(&request_id)?;
                }
                Ok(ActorOperationResult::Input {
                    fact: Box::new(self.store.actor_input_inspect(
                        &self.owner,
                        &self.session,
                        &request_id,
                        self.epoch.get(),
                        &note,
                    )?),
                })
            }
            ActorOperation::InspectControl { request_id, note } => {
                if bound {
                    control(&request_id)?;
                }
                Ok(ActorOperationResult::Control {
                    fact: self.inspect_control(&request_id, &note)?,
                })
            }
            ActorOperation::QueryQueue { request_id } => Ok(ActorOperationResult::Queue {
                fact: (&queue(&request_id)?).into(),
            }),
            ActorOperation::ListQueue => Ok(ActorOperationResult::Queued {
                facts: scope.collect(
                    self.queue_list()?
                        .iter()
                        .filter(|f| {
                            scope.includes(&f.request.branch_id, Some(&f.request.recipient_site))
                        })
                        .map(ActorQueueView::from),
                )?,
            }),
            ActorOperation::DeleteQueue { request_id } => {
                if bound {
                    queue(&request_id)?;
                }
                let deleted = self.store.actor_queue_delete(
                    &self.owner,
                    &self.session,
                    &request_id,
                    self.epoch.get(),
                )?;
                Ok(ActorOperationResult::Queue {
                    fact: (&deleted).into(),
                })
            }
            ActorOperation::InspectQueue { request_id, note } => {
                if bound {
                    queue(&request_id)?;
                }
                Ok(ActorOperationResult::Queue {
                    fact: (&self.store.actor_queue_inspect(
                        &self.owner,
                        &self.session,
                        &request_id,
                        self.epoch.get(),
                        &note,
                    )?)
                        .into(),
                })
            }
            ActorOperation::QueryNotice { request_id } => Ok(ActorOperationResult::Notice {
                fact: (&notice(&request_id)?).into(),
            }),
            ActorOperation::ListNotices => Ok(ActorOperationResult::Notices {
                facts: scope.collect(
                    self.notices()?
                        .iter()
                        .filter(|f| {
                            scope.includes(&f.request.branch_id, Some(&f.request.recipient_site))
                        })
                        .map(ActorNoticeView::from),
                )?,
            }),
            ActorOperation::AckNotice {
                request_id,
                revision,
            } => {
                if bound {
                    notice(&request_id)?;
                }
                Ok(ActorOperationResult::Notice {
                    fact: (&self.store.actor_notice_ack_read(
                        &self.owner,
                        &self.session,
                        &request_id,
                        self.epoch.get(),
                        revision,
                    )?)
                        .into(),
                })
            }
            ActorOperation::InspectNotice { request_id, note } => {
                if bound {
                    notice(&request_id)?;
                }
                Ok(ActorOperationResult::Notice {
                    fact: (&self.store.actor_notice_inspect(
                        &self.owner,
                        &self.session,
                        &request_id,
                        self.epoch.get(),
                        &note,
                    )?)
                        .into(),
                })
            }
        }
    }
    /// Preserve a child/Process's observational Notify before sending it
    /// through the SAME original Runtime mailbox. The original Actor check
    /// proves current generation, owner, child-parent relation and site;
    /// store Prepared alone never implies Runtime delivery.
    pub fn record_notice(
        &self,
        request_id: impl Into<String>,
        message: ActorMessage,
    ) -> Result<ActorNoticeFact> {
        if message.kind != Kind::Notify
            || message.from == self.actor
            || message.to != self.actor
            || message.id == 0
            || message.id != message.source_sequence
        {
            return Err(Error::Denied(
                "Notify requires a distinct child source and this bound parent",
            ));
        }
        let active_turn = {
            let state = self
                .state
                .lock()
                .map_err(|_| Error::Storage("Actor owner lock poisoned"))?;
            if state.poisoned || state.claiming {
                return Err(Error::Conflict("Notify owner is uncertain"));
            }
            state.input.as_ref().map(|input| input.turn_id)
        };
        self.store
            .actor_input_writer_fence(&self.owner, &self.session, self.epoch.get())?;
        let current_turn =
            active_turn.unwrap_or(self.store.session(&self.owner, &self.session)?.next_turn);
        if matches!(message.turn, TurnTarget::Exact(t) if t < current_turn || t == 0) {
            return Err(Error::Denied("Notify exact target is already settled"));
        }
        let fact = self.store.actor_notice_prepare(
            &self.owner,
            ActorNoticeRequest {
                request_id: request_id.into(),
                session_id: self.session.clone(),
                branch_id: self.branch.clone(),
                recipient_site: self.site.clone(),
                sender: label(message.from),
                recipient: label(message.to),
                message_id: message.id,
                writer_epoch: self.epoch.get(),
                turn: match message.turn {
                    TurnTarget::Auto => QueueTarget::Auto,
                    TurnTarget::Exact(t) => QueueTarget::Exact(t),
                },
                priority: message.priority,
            },
            &message.payload,
        )?;
        let outcome = match self.controller.send(message, current_turn) {
            Ok(Delivery::Queued(_)) => ActorNoticeState::Accepted,
            Ok(Delivery::Consumed) => ActorNoticeState::Rejected,
            Ok(Delivery::Deferred(_) | Delivery::Applied(_)) | Err(_) => ActorNoticeState::Unknown,
        };
        let result = self
            .store
            .actor_notice_transition(&self.owner, &fact, outcome);
        if outcome == ActorNoticeState::Unknown || result.is_err() {
            if let Ok(mut state) = self.state.lock() {
                state.poisoned = true;
            }
        }
        let fact = result?;
        if outcome == ActorNoticeState::Unknown {
            return Err(Error::Conflict(
                "Notify delivery uncertain; inspect and never resend",
            ));
        }
        Ok(fact)
    }

    pub fn notices(&self) -> Result<Vec<ActorNoticeFact>> {
        self.store.actor_notice_list(&self.owner, &self.session)
    }
    pub fn notice_fact(&self, request_id: &str) -> Result<ActorNoticeFact> {
        self.store
            .actor_notice_fact(&self.owner, &self.session, request_id)
    }
    /// Current authenticated host may read the private observation AFTER
    /// actual mailbox acceptance, including following a Runtime restart.
    /// This neither polls nor re-injects the old Actor Message.
    pub fn notice_private(&self, id: &str) -> Result<zeroize::Zeroizing<String>> {
        self.controller.verify_current_binding()?;
        let fact = self.notice_fact(id)?;
        // A fresh Actor generation may view the current owner's old
        // observation without reminting the old child Actor or mailbox.
        if fact.request.branch_id != self.branch || fact.request.recipient_site != self.site {
            return Err(Error::Denied(
                "Notify private read is for a different recipient",
            ));
        }
        self.store
            .actor_notice_read(&self.owner, &self.session, id, self.epoch.get())
    }

    /// Consume one *original* volatile Runtime Notify without conflating it
    /// with durable user acknowledgment. Each consumed message must match a
    /// previously Accepted encrypted receipt exactly (including generation
    /// labels, sequence, priority and SHA), or the owner is poisoned and the
    /// caller must inspect. Private text remains available for the current
    /// owner even if this in-memory poll was interrupted or Runtime restarted.
    pub fn poll_notice_inbox(&self) -> Result<Option<ActorNoticeView>> {
        self.store
            .actor_input_writer_fence(&self.owner, &self.session, self.epoch.get())?;
        let active = {
            let state = self
                .state
                .lock()
                .map_err(|_| Error::Storage("Actor owner lock poisoned"))?;
            if state.poisoned || state.claiming {
                return Err(Error::Conflict("Notify owner needs inspection"));
            }
            state.input.as_ref().map(|admission| admission.turn_id)
        };
        let turn = active.unwrap_or(self.store.session(&self.owner, &self.session)?.next_turn);
        let Some(message) = self.controller.poll_notification(turn)? else {
            return Ok(None);
        };
        let notices = self.notices()?;
        let found = notices.iter().find(|notice| {
            notice.state == ActorNoticeState::Accepted
                && notice.request.sender == label(message.from)
                && notice.request.recipient == label(message.to)
                && notice.request.recipient_site == self.site
                && notice.request.branch_id == self.branch
                && notice.request.message_id == message.id
                && message.id == message.source_sequence
                && notice.request.turn
                    == match message.turn {
                        TurnTarget::Auto => QueueTarget::Auto,
                        TurnTarget::Exact(t) => QueueTarget::Exact(t),
                    }
                && notice.request.priority == message.priority
                && notice.payload_sha256
                    == format!("{:x}", Sha256::digest(message.payload.as_bytes()))
        });
        match found {
            Some(fact) => Ok(Some(fact.into())),
            None => {
                if let Ok(mut state) = self.state.lock() {
                    state.poisoned = true;
                }
                Err(Error::Denied(
                    "Runtime Notify lacks exact immutable acceptance; inspect",
                ))
            }
        }
    }

    /// Explicit owner-only maintenance; cannot sweep unknown/unlogged
    /// ciphertext, credential refs, live Input, or unacknowledged notices.
    pub fn reclaim_retired_custody(&self, limit: usize) -> Result<CustodySweep> {
        self.store.actor_reclaim_retired_custody(
            &self.owner,
            &self.session,
            self.epoch.get(),
            limit,
        )
    }

    /// Metadata-only binding for signed-MachineLink peer guard. Remote peers
    /// never choose or mutate these values. Actual Agent authority remains
    /// the one host-created Runtime Actor and the current SQLite writer.
    pub fn verify_rpc_state(&self) -> Result<()> {
        self.store
            .actor_input_writer_fence(&self.owner, &self.session, self.epoch.get())?;
        self.controller.verify_current_binding()
    }

    /// Exact current Hook custody for this original live owner, including a
    /// terminal Actor awaiting cleanup. The configured durable writer fence
    /// remains authoritative; these counts do not grant release or retirement.
    pub fn hook_custody(&self) -> Result<aw_agent_core::runtime::HookCustody> {
        self.controller.hook_custody()
    }

    /// Complete a native Hook reservation through its original trusted owner.
    /// The current SQLite writer and Runtime binding remain authoritative;
    /// this host-only method does not expose a controller or RPC operation.
    pub fn resolve_hook(
        &self,
        token: aw_agent_kernel::hook_contract::Continuation,
        flow: aw_agent_core::HookFlow<aw_agent_core::HookEvent>,
    ) -> Result<()> {
        self.verify_rpc_state()?;
        self.controller.resolve_hook(token, flow)
    }

    /// AW-P6-9D1: an already installed trusted, READ-ONLY model management
    /// tool may inspect ONLY its exact currently journal-dispatching original
    /// Agent Turn. Source grants are checked again independently by the
    /// original ToolPolicy and AgentStepGate at advertisement / execution /
    /// post-output. This is not a prompt-originated capability grant.
    pub fn verify_model_observation(&self, ctx: &aw_agent_core::ToolContext) -> Result<()> {
        self.verify_rpc_state()?;
        if ctx.cancellation.is_cancelled()
            || ctx.turn_id == 0
            || ctx.actor != self.owner
            || ctx.identity.actor != self.owner
            || ctx.execution_site != self.site
            || ctx.scope.as_ref().is_none_or(|scope| {
                scope.session_id != self.session || scope.branch_id != self.branch
            })
        {
            return Err(Error::Denied(
                "model management source, principal, site or Session differs from bound owner",
            ));
        }
        let accepted = {
            let state = self
                .state
                .lock()
                .map_err(|_| Error::Storage("model management owner state poisoned"))?;
            if state.poisoned || state.claiming || !state.busy {
                return Err(Error::Denied(
                    "model management requires the active original Agent Turn",
                ));
            }
            state
                .input
                .as_ref()
                .filter(|input| input.turn_id == ctx.turn_id)
                .cloned()
                .ok_or(Error::Denied(
                    "model management has no matching admitted input",
                ))?
        };
        let running = self.controller.active()?.ok_or(Error::Denied(
            "model management original Runtime has no active Input",
        ))?;
        if running.id != accepted.message_id
            || running.to != self.actor
            || !matches!(running.turn, TurnTarget::Exact(t) if t==ctx.turn_id)
        {
            return Err(Error::Denied(
                "model management Runtime claim differs from admitted Agent Turn",
            ));
        }
        let fact = self
            .store
            .actor_input_fact(&self.owner, &self.session, &accepted.request_id)?;
        if fact.admission != accepted || fact.state != InputAdmissionState::Dispatching {
            return Err(Error::Denied(
                "model management Input is not durably Dispatching",
            ));
        }
        self.verify_rpc_state()
    }

    /// An opt-in model-visible read tool needs the *existing* exact Host
    /// source/epoch/name/Read Envelope grant IN ADDITION TO ToolPolicy. The
    /// grant must have been explicitly minted before Actor binding; neither
    /// a model tool name nor a project manifest can widen the Envelope.
    pub fn require_model_observer_grant(&self, name: &str) -> Result<()> {
        self.require_model_tool_grant(name, &aw_agent_core::ToolEffect::Read)
    }
    /// The read observer never implies a write permission. A model-origin
    /// effect needs its OWN exact original Host name + effect=Write grant,
    /// present in the Actor Envelope BEFORE the owning Agent was bound.
    pub fn require_model_tool_grant(
        &self,
        name: &str,
        effect: &aw_agent_core::ToolEffect,
    ) -> Result<()> {
        use aw_agent_core::control::AgentStepGate;
        self.verify_rpc_state()?;
        self.controller
            .allow_tool(name, &aw_agent_core::ToolSource::trusted_host(), effect)
    }

    /// Borrow this owner's original Actor Envelope for a synchronous ToolPolicy-fenced commit.
    pub(crate) fn bound_tool_controller(&self) -> &AgentSessionController {
        &self.controller
    }

    /// Stable identity-only gate for replay lookup of an already committed
    /// jobs_* control receipt. It deliberately does not require an active Turn:
    /// new effects call verify_model_observation afterwards, while exact replay
    /// can recover a factual receipt after settlement without re-execution.
    fn verify_jobs_context_identity<'a>(
        &self,
        ctx: &'a aw_agent_core::ToolContext,
    ) -> Result<&'a aw_agent_core::AgentExecutionBinding> {
        self.verify_rpc_state()?;
        let binding = ctx
            .execution_owner
            .as_ref()
            .ok_or(Error::Denied("jobs control lacks bound Agent identity"))?;
        if ctx.turn_id == 0
            || ctx.call_id.is_empty()
            || ctx.call_id.len() > 256
            || ctx.actor != self.owner
            || ctx.identity.actor != self.owner
            || ctx.execution_site != self.site
            || ctx.source != aw_agent_core::ToolSource::trusted_host()
            || ctx.effect != aw_agent_core::ToolEffect::Control
            || ctx.scope.as_ref().is_none_or(|scope| {
                scope.session_id != self.session || scope.branch_id != self.branch
            })
            || binding.session_id() != self.session
            || binding.branch_id() != self.branch
        {
            return Err(Error::Denied(
                "jobs control identity/source/site/Session differs from bound owner",
            ));
        }
        Ok(binding)
    }

    /// Parent/child Agent continuation uses a separate gate from self-control:
    /// the caller must be the exact active direct-parent Session/branch/Turn
    /// recorded on this child relation. The target queue remains owned by this
    /// child Service and continuation capacity is reserved before custody.
    pub fn jobs_queue_text_from_parent(
        &self,
        ctx: &aw_agent_core::ToolContext,
        canonical_target: &str,
        expected_revision: Option<u64>,
        text: &str,
    ) -> Result<ActorQueueView> {
        self.verify_rpc_state()?;
        let scope = ctx.scope.as_ref().ok_or(Error::Denied(
            "cross-Agent jobs_send requires a durable caller scope",
        ))?;
        let caller = ctx.execution_owner.as_ref().ok_or(Error::Denied(
            "cross-Agent jobs_send lacks caller Agent identity",
        ))?;
        if ctx.cancellation.is_cancelled()
            || ctx.turn_id == 0
            || ctx.call_id.is_empty()
            || ctx.call_id.len() > 256
            || ctx.actor != self.owner
            || ctx.identity.actor != self.owner
            || ctx.source != aw_agent_core::ToolSource::trusted_host()
            || ctx.effect != aw_agent_core::ToolEffect::Control
            || caller.session_id() != scope.session_id
            || caller.branch_id() != scope.branch_id
            || self
                .store
                .agent_execution_binding(&self.owner, caller.canonical_ref())?
                != *caller
        {
            return Err(Error::Denied(
                "cross-Agent jobs_send caller identity/source/scope is invalid",
            ));
        }
        let relation = self
            .store
            .subagent_for_child_branch(&self.owner, &self.session, &self.branch)?
            .ok_or(Error::Denied(
                "cross-Agent jobs_send target is not a durable delegated Agent",
            ))?;
        if relation.state != "running"
            || relation.parent_session_id != scope.session_id
            || relation.parent_branch_id != scope.branch_id
            || self.store.active_turn_for_branch(
                &self.owner,
                &scope.session_id,
                &scope.branch_id,
            )? != Some(ctx.turn_id)
        {
            return Err(Error::Denied(
                "cross-Agent jobs_send caller is not the active direct parent",
            ));
        }
        if text.is_empty()
            || text.len() > 64 * 1024
            || text.contains('\0')
            || text
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            return Err(Error::Denied(
                "Agent jobs_send text must be bounded 1..65536 safe bytes",
            ));
        }
        if canonical_target.is_empty()
            || canonical_target.len() > 1024
            || !canonical_target.is_ascii()
            || canonical_target.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid cross-Agent jobs_send target"));
        }

        let mut id_hash = Sha256::new();
        id_hash.update(b"aw-jobs-send-related-agent-queue-v1\0");
        for part in [
            scope.session_id.as_bytes(),
            scope.branch_id.as_bytes(),
            &ctx.turn_id.to_be_bytes(),
            ctx.call_id.as_bytes(),
            self.session.as_bytes(),
            self.branch.as_bytes(),
            canonical_target.as_bytes(),
        ] {
            id_hash.update((part.len() as u64).to_be_bytes());
            id_hash.update(part);
        }
        let request_id = format!("jc_{:x}", id_hash.finalize());
        self.admit_continuation(
            request_id,
            canonical_target,
            Continuation::Parent(caller, ctx.turn_id),
            text,
            expected_revision,
        )
        .map(|(view, _)| view)
    }

    pub fn admit_ready_event_input(
        &self,
        input: &EventReadyInput,
    ) -> Result<(ActorQueueView, bool)> {
        self.verify_rpc_state()?;
        let (fact, newly_admitted) = self.store.actor_queue_admit_event_input(
            &self.owner,
            self.projected_queue_request(input.delivery_id.clone(), input.queue_sender()),
            &input.payload,
        )?;
        Ok(((&fact).into(), newly_admitted))
    }

    pub fn admit_job_event(
        &self,
        delivery: &aw_tools::job_event::JobEventDelivery,
    ) -> Result<(ActorQueueView, bool)> {
        delivery
            .validate()
            .map_err(|_| Error::Denied("invalid Job wake delivery identity"))?;
        match delivery.mode {
            aw_tools::job_event::JobWakeMode::Auto | aw_tools::job_event::JobWakeMode::Queue => {}
            aw_tools::job_event::JobWakeMode::Steer
            | aw_tools::job_event::JobWakeMode::Interrupt => {
                return Err(Error::Denied(
                    "result/settled wake currently admits only queue delivery",
                ))
            }
        };
        self.verify_rpc_state()?;
        if delivery.source_ref == delivery.recipient_ref {
            return Err(Error::Denied("Job event source cannot wake itself"));
        }

        let request_id = aw_store::job_event_queue_id(
            &delivery.source_ref,
            delivery.event_rev,
            &delivery.recipient_ref,
            delivery.subscription_generation,
        );
        let payload = format!(
            "job event source={} rev={}",
            delivery.source_ref, delivery.event_rev
        );
        self.admit_continuation(
            request_id,
            &delivery.recipient_ref,
            Continuation::JobEvent(&delivery.source_ref),
            &payload,
            None,
        )
    }

    fn admit_continuation(
        &self,
        request_id: String,
        recipient: &str,
        source: Continuation<'_>,
        payload: &str,
        expected_revision: Option<u64>,
    ) -> Result<(ActorQueueView, bool)> {
        let target = self.store.agent_execution_binding(&self.owner, recipient)?;
        if target.session_id() != self.session || target.branch_id() != self.branch {
            return Err(Error::Denied("continuation targets another Agent"));
        }
        let (kind, reference, origin) = match source {
            Continuation::Parent(caller, _) => ("agent", caller.canonical_ref(), Origin::Agent),
            Continuation::JobEvent(job) => ("job-event", job, Origin::Automation),
        };
        let sender = format!("{kind}:{:x}", Sha256::digest(reference.as_bytes()));
        let mut origins = self
            .queue_admission
            .lock()
            .map_err(|_| Error::Storage("Actor owner Queue admission lock poisoned"))?;
        let (fact, fresh) = self.store.actor_queue_admit_continuation(
            &self.owner,
            self.projected_queue_request(request_id, sender),
            payload,
            expected_revision,
        )?;
        let view = ActorQueueView::from(&fact);
        if !fresh {
            return Ok((view, false));
        }
        if let Continuation::Parent(caller, turn) = source {
            let active = self.store.active_turn_for_branch(
                &self.owner,
                caller.session_id(),
                caller.branch_id(),
            )?;
            if active != Some(turn) {
                return Err(Error::Conflict(
                    "cross-Agent jobs_send caller changed after factual queue custody; inspect receipt",
                ));
            }
        }
        // Publish under the claim gate. A replay must never label older custody.
        origins.insert(fact.request.request_id, (fact.payload_ref, origin));
        Ok((view, true))
    }

    fn projected_queue_request(&self, request_id: String, sender: String) -> ActorQueueRequest {
        ActorQueueRequest {
            request_id,
            session_id: self.session.clone(),
            branch_id: self.branch.clone(),
            recipient_site: self.site.clone(),
            sender,
            message_id: 0,
            writer_epoch: self.epoch.get(),
            target: QueueTarget::Auto,
            priority: 0,
        }
    }

    /// Unified jobs.send Agent-root queue path. This reuses the same encrypted
    /// Actor queue and current writer/Runtime owner. The stable request identity
    /// is derived from the original ToolCall, so duplicate delivery returns the
    /// original durable custody fact without enqueuing or paying again.
    pub fn jobs_queue_text(
        &self,
        ctx: &aw_agent_core::ToolContext,
        canonical_target: &str,
        expected_revision: Option<u64>,
        text: &str,
    ) -> Result<ActorQueueView> {
        self.verify_jobs_context_identity(ctx)?;
        if text.is_empty()
            || text.len() > 64 * 1024
            || text.contains('\0')
            || text
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            return Err(Error::Denied(
                "Agent jobs_send text must be bounded 1..65536 safe bytes",
            ));
        }
        if canonical_target.is_empty()
            || canonical_target.len() > 1024
            || !canonical_target.is_ascii()
            || canonical_target.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid Agent jobs_send target"));
        }

        let mut id_hash = Sha256::new();
        id_hash.update(b"aw-jobs-send-agent-queue-v1\0");
        for part in [
            self.session.as_bytes(),
            self.branch.as_bytes(),
            ctx.actor.as_str().as_bytes(),
            &ctx.turn_id.to_be_bytes(),
            ctx.call_id.as_bytes(),
            canonical_target.as_bytes(),
        ] {
            id_hash.update((part.len() as u64).to_be_bytes());
            id_hash.update(part);
        }
        let request_id = format!("jq_{:x}", id_hash.finalize());

        let payload_sha256 = format!("{:x}", Sha256::digest(text.as_bytes()));
        if let Ok(existing) = self
            .store
            .actor_queue_fact(&self.owner, &self.session, &request_id)
        {
            if existing.request.branch_id != self.branch
                || existing.payload_sha256 != payload_sha256
            {
                return Err(Error::Denied(
                    "jobs_send replay identity reused with changed queue semantics",
                ));
            }
            return Ok((&existing).into());
        }

        self.verify_model_observation(ctx)?;
        self.require_model_tool_grant("jobs_send", &aw_agent_core::ToolEffect::Control)?;
        let fact = self.store.actor_queue_enqueue_minted_at_revision(
            &self.owner,
            ActorQueueRequest {
                request_id,
                session_id: self.session.clone(),
                branch_id: self.branch.clone(),
                recipient_site: self.site.clone(),
                sender: label(self.actor),
                message_id: 0,
                writer_epoch: self.epoch.get(),
                target: QueueTarget::Auto,
                priority: 0,
            },
            text,
            expected_revision,
        )?;
        // The queue commit is already factual at this point. If the owner is
        // revoked now, the Tool attempt is uncertain and must never enqueue a
        // second item under another identity.
        self.verify_model_observation(ctx)?;
        Ok((&fact).into())
    }

    /// Inspect only: cannot resend Process I/O or fabricate Applied. Original
    /// paid Tool/Turn hazard remains a separate human review obligation.
    pub fn inspect_model_process(&self, id: &str, note: &str) -> Result<ModelProcessFact> {
        self.verify_rpc_state()?;
        self.store
            .model_process_inspect(&self.owner, &self.session, id, self.epoch.get(), note)
    }
    pub fn model_process_fact(&self, id: &str) -> Result<ModelProcessFact> {
        self.store
            .model_process_fact(&self.owner, &self.session, id)
    }

    /// Redacted factual owner-only view; a model never receives permission
    /// to release this guard or inspect private paid/model continuation.
    pub fn current_future_pause(&self) -> Result<Option<ModelAgentPauseFact>> {
        self.verify_rpc_state()?;
        self.store.model_agent_pause_current(
            &self.owner,
            &self.session,
            &self.branch,
            self.epoch.get(),
        )
    }
    /// An explicitly authenticated original owning HOST, NEVER a model
    /// Tool, may release an Armed future-admission pause only after the
    /// original source Input FACTUALLY Settled and there is no outstanding
    /// Actor Input hazard. A resumed next Turn still obeys all original
    /// queue, ToolPolicy, WriterEpoch and paid receipt gates.
    pub fn release_future_pause(
        &self,
        agent: &Agent,
        intent_id: &str,
        note: &str,
    ) -> Result<ModelAgentPauseFact> {
        let state = self
            .state
            .lock()
            .map_err(|_| Error::Storage("Agent future pause state poisoned"))?;
        if state.poisoned || state.claiming || state.busy || state.input.is_some() {
            return Err(Error::Conflict(
                "Agent future pause release requires original owner to be completely idle and reconciled"));
        }
        self.verify_rpc_state()?;
        self.verify_rpc_agent(agent)?;
        let fact = self.store.model_agent_pause_release(
            &self.owner,
            &self.session,
            &self.branch,
            self.epoch.get(),
            intent_id,
            note,
        )?;
        self.verify_rpc_state()?;
        Ok(fact)
    }

    /// Read-only bound identity for derived first-party host services. The
    /// raw key is NEVER authority without current owner/Envelope/writer checks.
    #[cfg(test)]
    pub(crate) fn bound_actor_key(&self) -> ActorKey {
        self.actor
    }

    /// A native source route would also need its original disclosure authority.
    pub(crate) fn supports_list_tools(&self, tools: &ToolBindingAuthority) -> bool {
        self.source_execution.is_none()
            && self
                .agent_tools
                .as_ref()
                .is_some_and(|original| original.belongs_to(tools))
    }

    pub(crate) fn shares_store(&self, store: &SessionStore) -> bool {
        self.store.shares_owner(store)
    }

    pub fn bound_peer_scope(&self) -> (&PrincipalId, &str, &str, &str, u64) {
        (
            &self.owner,
            &self.session,
            &self.branch,
            &self.site,
            self.epoch.get(),
        )
    }

    /// Select the same already-journaled Agent and narrowed Envelope at the
    /// external transport entry; cannot create or select another provider.
    pub fn verify_rpc_agent(&self, agent: &Agent) -> Result<()> {
        if let Some(source) = &self.source_execution {
            if agent.execution_binding() != Some(source.agent())
                || agent.actor() != source.actor()
                || !source.matches_tools(&agent.tool_binding_authority())
            {
                return Err(Error::Denied(
                    "native source Actor requires its original Agent and registry",
                ));
            }
        }
        self.controller.validate_agent_binding(agent)
    }

    // Durable inspection cannot repair this Runtime's interrupted claim.
    // Keep the check off metadata reads and inspection dispositions.
    fn input_state(&self) -> Result<std::sync::MutexGuard<'_, State>> {
        let state = self
            .state
            .lock()
            .map_err(|_| Error::Storage(RESTART_REQUIRED))?;
        if state.poisoned {
            return Err(Error::Conflict(RESTART_REQUIRED));
        }
        Ok(state)
    }

    pub(crate) fn require_live_input_owner(&self) -> Result<()> {
        self.input_state().map(drop)
    }

    /// Refuse preparatory work for a new Input while any branch still
    /// holds an unsettled one. Submission rechecks in the writer transaction.
    pub fn preflight_bound_input(&self, agent: &Agent) -> Result<()> {
        self.require_live_input_owner()?;
        self.verify_rpc_agent(agent)?;
        self.store
            .require_settled_actor_inputs(&self.owner, &self.session, self.epoch.get())
    }

    /// Stable identity of the same-user direct Input, including the exact Turn.
    pub fn bound_text_request_id(session: &str, branch: &str, turn: u64, text: &str) -> String {
        let mut hash = Sha256::new();
        hash.update(b"aw-agent-input-fast-path-v1\0");
        for part in [
            session.as_bytes(),
            branch.as_bytes(),
            &turn.to_be_bytes(),
            text.as_bytes(),
        ] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        }
        format!("ui_{:x}", hash.finalize())
    }

    fn checked_text_id(&self, agent: &Agent, text: &str) -> Result<String> {
        if text.is_empty() || text.len() > crate::config::MAX_PROMPT_BYTES || text.contains('\0') {
            return Err(Error::Denied("Agent Input text is invalid or too large"));
        }
        self.verify_rpc_agent(agent)?;
        Ok(Self::bound_text_request_id(
            &self.session,
            &self.branch,
            agent.next_turn_id(),
            text,
        ))
    }

    fn duplicate_text_input(state: InputAdmissionState) -> Error {
        match state {
            InputAdmissionState::Settled => {
                Error::Conflict("Agent Input already settled; do not replay")
            }
            _ => {
                Error::Conflict("Agent Input already exists or is uncertain; inspect before retry")
            }
        }
    }

    /// Check a fresh prompt on the current Agent before routing. Unlike
    /// a retry fork, this requires admission on the current branch.
    pub fn preflight_bound_text(&self, agent: &Agent, text: &str) -> Result<()> {
        self.require_live_input_owner()?;
        let id = self.checked_text_id(agent, text)?;
        if let Some(state) = self.store.preflight_actor_input_slot(
            &self.owner,
            &self.session,
            &self.branch,
            self.epoch.get(),
            &id,
        )? {
            return Err(Self::duplicate_text_input(state));
        }
        Ok(())
    }

    /// Same-user fast-path admission for the bound Agent's exact next Turn.
    /// No queue hop or caller-supplied Actor metadata.
    pub fn submit_bound_text(&self, agent: &Agent, text: &str) -> Result<ActorInputFact> {
        self.submit_bound_text_from(agent, text, Source::default())
    }

    /// Trusted live submission only. The label grants no authority and is
    /// neither included in the Input receipt nor inferred on reattachment.
    pub fn submit_bound_text_from(
        &self,
        agent: &Agent,
        text: &str,
        source: Source,
    ) -> Result<ActorInputFact> {
        let request_id = self.checked_text_id(agent, text)?;
        if let Ok(existing) = self.fact(&request_id) {
            return Err(Self::duplicate_text_input(existing.state));
        }
        self.submit_prepared(
            agent,
            request_id,
            self.immediate_text_input(self.actor, agent.next_turn_id(), text)?,
            Submission::Direct(source),
            None,
            |admission| self.prepare_input(admission).map(|_| ()),
        )
        .map(|(fact, ())| fact)
    }

    /// Atomically record the browser receipt and exact immediate Input before Runtime delivery.
    #[cfg(any(feature = "web", test))]
    pub(crate) fn submit_web_text(
        &self,
        agent: &Agent,
        selected: &ProviderSelection,
        text: &str,
        web: &aw_store::WebInputRequest<'_>,
        source: Source,
    ) -> Result<aw_store::WebReceipt> {
        self.submit_web_input(
            agent,
            selected,
            text,
            source,
            web.input_id(&self.owner),
            |admission| {
                self.store
                    .prepare_web_input(&self.owner, admission, selected.identity(), web)
            },
        )
    }

    #[cfg(any(feature = "web", test))]
    pub(crate) fn resume_web_text(
        &self,
        agent: &Agent,
        selected: &ProviderSelection,
        text: &str,
        web: &aw_store::WebInputRequest<'_>,
    ) -> Result<aw_store::WebReceipt> {
        self.submit_web_input(
            agent,
            selected,
            text,
            // An unstarted web receipt has no proof of its original publisher.
            Source::default(),
            web.resume_input_id(&self.owner),
            |admission| {
                self.store
                    .prepare_web_resume_text(&self.owner, admission, selected.identity(), web)
            },
        )
    }

    #[cfg(all(
        feature = "web",
        any(feature = "prompt-media", feature = "structured-output")
    ))]
    pub(crate) fn submit_web_options(
        &self,
        agent: &Agent,
        selected: &ProviderSelection,
        text: &str,
        web: &aw_store::WebInputRequest<'_>,
        options: &aw_agent_core::TurnOptions,
        source: Source,
    ) -> Result<aw_store::WebReceipt> {
        self.submit_web_input(
            agent,
            selected,
            text,
            source,
            web.input_id(&self.owner),
            |admission| {
                self.store.prepare_web_input_with_options(
                    &self.owner,
                    admission,
                    selected.identity(),
                    web,
                    options,
                )
            },
        )
    }

    #[cfg(any(feature = "web", test))]
    fn submit_web_input(
        &self,
        agent: &Agent,
        selected: &ProviderSelection,
        text: &str,
        source: Source,
        request_id: String,
        prepare: impl FnOnce(ActorInputAdmission) -> Result<aw_store::WebReceipt>,
    ) -> Result<aw_store::WebReceipt> {
        if !self.supports_list_tools(&agent.tool_binding_authority()) {
            return Err(Error::Denied(
                "web Input requires its original ordinary Agent owner",
            ));
        }
        selected.revalidate()?;
        let bound = agent.default_selection()?;
        if !selected.same_selection(&bound) {
            return Err(Error::Denied(
                "web Actor Input requires the bound provider identity",
            ));
        }
        if text.trim().is_empty()
            || text.len() > aw_agent_kernel::message::MAX_PAYLOAD_BYTES
            || text.contains('\0')
        {
            return Err(Error::Denied("invalid Actor Input text"));
        }
        self.submit_prepared(
            agent,
            request_id,
            self.immediate_text_input(self.actor, agent.next_turn_id(), text)?,
            Submission::Direct(source),
            None,
            prepare,
        )
        .map(|(_, receipt)| receipt)
    }

    /// Controls and withdrawn Inputs also consume sender sequence numbers between Turns.
    fn immediate_text_input(
        &self,
        sender: ActorKey,
        turn: u64,
        text: &str,
    ) -> Result<ActorMessage> {
        let next = self.store.actor_control_next_message_id(
            &self.owner,
            &self.session,
            self.epoch.get(),
            &label(sender),
        )?;
        let id = next.max(turn);
        Ok(ActorMessage {
            id,
            source_sequence: id,
            from: sender,
            to: self.actor,
            kind: Kind::Input,
            turn: TurnTarget::Exact(turn),
            priority: 0,
            payload: text.to_owned(),
            content_type: aw_agent_kernel::message::ContentType::Text,
        })
    }

    pub fn enqueue_bound_text(
        &self,
        agent: &Agent,
        request_id: &str,
        source_sequence: u64,
        target: QueueTarget,
        priority: i8,
        text: &str,
    ) -> Result<ActorQueueView> {
        self.store
            .actor_input_writer_fence(&self.owner, &self.session, self.epoch.get())?;
        self.controller.verify_current_binding()?;
        let message = ActorMessage {
            id: source_sequence,
            source_sequence,
            from: self.actor,
            to: self.actor,
            kind: Kind::Input,
            turn: match target {
                QueueTarget::Auto => TurnTarget::Auto,
                QueueTarget::Exact(t) => TurnTarget::Exact(t),
            },
            priority,
            payload: text.to_owned(),
            content_type: aw_agent_kernel::message::ContentType::Text,
        };
        Ok((&self.enqueue(agent, request_id, message)?).into())
    }

    /// Queue *more than one* bounded private Input without forwarding a
    /// provider request or consuming Runtime inbox capacity. A queue item is
    /// journaled via immutable SQLite metadata; its body is encrypted only
    /// in the owner's private SecretStore. Auto may rebind to the same
    /// logical Session+site after a safe restart; Exact never silently moves.
    pub fn enqueue(
        &self,
        agent: &Agent,
        request_id: impl Into<String>,
        message: ActorMessage,
    ) -> Result<ActorQueueFact> {
        {
            let state = self
                .state
                .lock()
                .map_err(|_| Error::Storage("Actor owner lock poisoned"))?;
            if state.poisoned || state.claiming {
                return Err(Error::Conflict(
                    "Actor owner cannot enqueue while uncertain",
                ));
            }
        }
        self.verify_rpc_agent(agent)?;
        let scope = agent
            .journal_scope()?
            .ok_or(Error::Denied("queue requires real Agent journal"))?;
        if scope.session_id != self.session
            || scope.branch_id != self.branch
            || agent.default_identity()?.actor != self.owner
            || !agent.is_journaled()
            || message.kind != Kind::Input
            || message.from != self.actor
            || message.to != self.actor
            || message.id != message.source_sequence
        {
            return Err(Error::Denied(
                "queue Input requires exact owned Actor/Agent/Session",
            ));
        }
        self.store
            .actor_input_writer_fence(&self.owner, &self.session, self.epoch.get())?;
        let current = self.store.session(&self.owner, &self.session)?;
        let target = match message.turn {
            TurnTarget::Auto => QueueTarget::Auto,
            TurnTarget::Exact(t) if t >= current.next_turn && t >= agent.next_turn_id() => {
                QueueTarget::Exact(t)
            }
            _ => return Err(Error::Denied("queued exact target Turn is already settled")),
        };
        self.store.actor_queue_enqueue(
            &self.owner,
            ActorQueueRequest {
                request_id: request_id.into(),
                session_id: self.session.clone(),
                branch_id: self.branch.clone(),
                recipient_site: self.site.clone(),
                sender: label(message.from),
                message_id: message.id,
                writer_epoch: self.epoch.get(),
                target,
                priority: message.priority,
            },
            &message.payload,
        )
    }

    pub fn queue_list(&self) -> Result<Vec<ActorQueueFact>> {
        self.store.actor_queue_list(&self.owner, &self.session)
    }
    pub fn queue_fact(&self, id: &str) -> Result<ActorQueueFact> {
        self.store.actor_queue_fact(&self.owner, &self.session, id)
    }

    /// Pending-only immutable revision edit; it never mutates the Runtime
    /// mailbox or an already claimed provider/Agent Turn.
    pub fn update_queued(
        &self,
        id: &str,
        revision: u64,
        payload: &str,
        priority: i8,
    ) -> Result<ActorQueueFact> {
        {
            let state = self
                .state
                .lock()
                .map_err(|_| Error::Storage("Actor owner lock poisoned"))?;
            if state.poisoned || state.claiming {
                return Err(Error::Conflict("Actor queue owner is uncertain"));
            }
        }
        let current = self.queue_fact(id)?;
        if current.request.branch_id != self.branch || current.request.recipient_site != self.site {
            return Err(Error::Denied(
                "queued message is bound to a different recipient",
            ));
        }
        self.store.actor_queue_update(
            &self.owner,
            &self.session,
            id,
            self.epoch.get(),
            revision,
            payload,
            priority,
        )
    }

    /// One current writer claims and decrypts the next safely pending item,
    /// then uses precisely the existing 9A Input admission + original Runtime
    /// mailbox. SQLite ACK is written only after actual Runtime Queued. A
    /// crash anywhere after the claim leaves it non-replayable, even if the
    /// original Agent's paid attempt has not yet written a completion receipt.
    pub fn admit_next_queued(&self, agent: &Agent) -> Result<Option<ActorQueueFact>> {
        use aw_store::QueueAdmission;
        let admitted = self.admit_queued_with(agent, |scope| {
            Ok(
                match self.store.actor_queue_claim_next_for_agent(
                    agent,
                    scope,
                    &self.site,
                    &label(self.actor),
                    self.epoch.get(),
                    self.source_execution.as_ref(),
                )? {
                    Some(claim) => QueueAdmission::Claimed((claim, ())),
                    None => QueueAdmission::Idle,
                },
            )
        })?;
        match admitted {
            QueueAdmission::Claimed((fact, ())) => Ok(Some(fact)),
            QueueAdmission::Idle => Ok(None),
            QueueAdmission::StoreBusy(error) => Err(error),
            QueueAdmission::Deferred(_) => {
                Err(Error::Storage("unreserved queue admission deferred"))
            }
        }
    }

    /// Claim an accepted direct send for the caller's bound Agent. The original
    /// mailbox chooses its next Input; a different head or an edited Input
    /// remains Pending. Run a claimed Turn inside the returned execution permit.
    pub fn admit_bound_send(
        &self,
        agent: &Agent,
        identity: &aw_agent_core::InvocationIdentity,
        send: &aw_store::PreparedAgentSend,
    ) -> Result<aw_store::QueueAdmission<aw_store::QueueExecutionPermit>> {
        self.admit_for_driver(agent, identity, aw_store::QueueDriverInput::Direct(send))
    }

    /// Claim only the authorized publication or explicit revision at the mailbox head.
    /// The permit must cover the complete run, including journal admission.
    pub fn admit_followup(
        &self,
        agent: &Agent,
        selection: &ProviderSelection,
        sent: &aw_store::PublishedFollowup,
    ) -> Result<aw_store::QueueAdmission<aw_store::QueueExecutionPermit>> {
        selection.revalidate()?;
        if !selection.same_selection(&agent.default_selection()?)
            || !agent.execution_binding().is_some_and(|binding| {
                binding.canonical_ref() == sent.agent_ref()
                    && binding.session_id() == self.session
                    && binding.branch_id() == self.branch
            })
            || self
                .agent_tools
                .as_ref()
                .is_some_and(|tools| !tools.belongs_to(&agent.tool_binding_authority()))
        {
            return Err(Error::Denied(
                "Followup requires the bound Agent and current model",
            ));
        }
        self.admit_for_driver(
            agent,
            selection.identity(),
            aw_store::QueueDriverInput::Followup(sent),
        )
    }

    pub(crate) fn require_ordinary_driver(&self) -> Result<()> {
        require_ordinary_driver(&self.store, &self.owner, &self.session, &self.branch)
    }

    pub(crate) fn verify_queue_driver(
        &self,
        agent: &Agent,
        identity: &aw_agent_core::InvocationIdentity,
    ) -> Result<()> {
        if identity.actor != self.owner
            || self
                .agent_tools
                .as_ref()
                .is_some_and(|tools| !tools.belongs_to(&agent.tool_binding_authority()))
        {
            return Err(Error::Denied("Queue driver is not the original Agent"));
        }
        Ok(())
    }

    pub(crate) fn admit_for_driver(
        &self,
        agent: &Agent,
        identity: &aw_agent_core::InvocationIdentity,
        input: aw_store::QueueDriverInput<'_>,
    ) -> Result<aw_store::QueueAdmission<aw_store::QueueExecutionPermit>> {
        self.admit_queued_with(agent, |scope| {
            self.store.actor_queue_claim_selected_for_driver(
                agent,
                scope,
                &self.site,
                &label(self.actor),
                self.epoch.get(),
                self.source_execution.as_ref(),
                identity,
                input,
            )
        })?
        .try_map(|(_, permit)| Ok(permit))
    }

    fn admit_queued_with<R>(
        &self,
        agent: &Agent,
        claim: impl FnOnce(
            &aw_agent_core::InvocationScope,
        )
            -> Result<aw_store::QueueAdmission<(aw_store::ClaimedQueueInput, R)>>,
    ) -> Result<aw_store::QueueAdmission<(ActorQueueFact, R)>> {
        let mut origins = self
            .queue_admission
            .lock()
            .map_err(|_| Error::Storage("Actor owner Queue admission lock poisoned"))?;
        {
            let mut state = self.input_state()?;
            if state.busy || state.input.is_some() || state.claiming {
                return Err(Error::Conflict(
                    "another accepted Input or uncertain queue claim exists",
                ));
            }
            state.claiming = true;
        }
        let scope = (|| {
            self.verify_rpc_agent(agent)?;
            let scope = agent
                .journal_scope()?
                .ok_or(Error::Denied("queue requires journal"))?;
            if scope.session_id != self.session
                || scope.branch_id != self.branch
                || self.controller.pending()? != 0
            {
                return Err(Error::Conflict(
                    "queue receiver branch/Turn/mailbox is not ready",
                ));
            }
            Ok(scope)
        })();
        let result = match scope {
            Err(error) => aw_store::QueueAdmission::preclaim_error(error),
            Ok(scope) => claim(&scope).and_then(|claim| {
                claim.try_map(|(claimed, reservation)| {
                    let accepted = self.accept_queue_claim(agent, claimed, &mut origins);
                    if accepted.is_err() {
                        self.state
                            .lock()
                            .map_err(|_| Error::Storage("Actor owner lock poisoned"))?
                            .poisoned = true;
                    }
                    accepted.map(|fact| (fact, reservation))
                })
            }),
        };
        self.state
            .lock()
            .map_err(|_| Error::Storage("Actor owner lock poisoned"))?
            .claiming = false;
        result
    }

    fn accept_queue_claim(
        &self,
        agent: &Agent,
        claimed: aw_store::ClaimedQueueInput,
        origins: &mut ContinuationOrigins,
    ) -> Result<ActorQueueFact> {
        let mut fact = claimed.fact;
        let receipt = fact
            .claim
            .as_ref()
            .ok_or(Error::Storage("queue lost claim identity"))?;
        let event = fact.request.request_id.starts_with("edi_");
        let mut source = claimed.source;
        if event {
            // Store claim rechecks the exact unconsumed EventInput, sender and payload.
            agent.bind_event_input(&fact.request.request_id)?;
            if fact.revision == 2 {
                source = Source::new(Origin::Automation);
            }
        } else if let Some((original, origin)) = origins.remove(&fact.request.request_id) {
            // An edit (even to identical bytes) replaces the write-once payload.
            if fact.revision == 2 && fact.payload_ref == original {
                source = Source::new(origin);
            }
        }
        let result = self.submit_prepared(
            agent,
            queued_input_request_id(&self.session, &fact.request.request_id),
            ActorMessage {
                id: receipt.message_id,
                source_sequence: receipt.message_id,
                from: self.actor,
                to: self.actor,
                kind: Kind::Input,
                turn: TurnTarget::Exact(receipt.turn_id),
                priority: fact.request.priority,
                payload: claimed.payload.to_string(),
                content_type: aw_agent_kernel::message::ContentType::Text,
            },
            Submission::Queue(&mut fact, source),
            None,
            |admission| self.prepare_input(admission).map(|_| ()),
        );
        if result.is_err() && event {
            let _ = agent.clear_event_input(&fact.request.request_id);
        }
        result.map(|_| fact)
    }

    /// Direct host text admission through this original encrypted Actor queue.
    pub fn host_send(&self, request: aw_store::PreparedAgentSend) -> Result<ActorQueueView> {
        self.accept_host_send(&request)
    }

    /// Accept while retaining the preparation for a later exact queue claim.
    pub fn accept_host_send(
        &self,
        request: &aw_store::PreparedAgentSend,
    ) -> Result<ActorQueueView> {
        self.accept_host_send_for_turn(request, None)
            .map(|admission| admission.receipt)
    }

    /// Accept for an idle foreground Agent only if this Input is eligible to run next.
    pub fn accept_bound_send(
        &self,
        request: &aw_store::PreparedAgentSend,
        next_turn: u64,
    ) -> Result<ActorQueueView> {
        self.accept_host_send_for_turn(request, Some(next_turn))
            .map(|admission| admission.receipt)
    }

    pub(crate) fn accept_host_send_for_turn(
        &self,
        request: &aw_store::PreparedAgentSend,
        next_turn: Option<u64>,
    ) -> Result<aw_store::AgentSendAdmission> {
        if request.session_id() != self.session || request.branch_id() != self.branch {
            return Err(Error::Denied(
                "host submission resolved a different Agent owner",
            ));
        }
        let _queue_admission = self
            .queue_admission
            .lock()
            .map_err(|_| Error::Storage("Actor owner Queue admission lock poisoned"))?;
        let state = self
            .state
            .lock()
            .map_err(|_| Error::Storage("Actor owner state lock poisoned"))?;
        if let Some(receipt) = self.store.agent_send_replay(request)? {
            return Ok(aw_store::AgentSendAdmission {
                receipt,
                newly_accepted: false,
            });
        }
        self.verify_rpc_state()?;
        if state.poisoned
            || state.claiming
            || (next_turn.is_some() && (state.busy || state.input.is_some()))
        {
            return Err(Error::Conflict("Actor owner is unavailable for this Input"));
        }
        self.store.agent_send_admit_for_turn(
            &self.owner,
            request,
            ActorQueueRequest {
                request_id: request.request_id().to_owned(),
                session_id: self.session.clone(),
                branch_id: self.branch.clone(),
                recipient_site: self.site.clone(),
                sender: label(self.actor),
                message_id: 0,
                writer_epoch: self.epoch.get(),
                target: QueueTarget::Auto,
                priority: 0,
            },
            next_turn,
        )
    }

    /// Exact host cancellation; target selection and delivery share the owner lock.
    pub fn host_cancel(
        &self,
        request: aw_store::PreparedAgentCancel,
    ) -> Result<aw_store::AgentCancelReceipt> {
        if request.session_id() != self.session || request.branch_id() != self.branch {
            return Err(Error::Denied(
                "host cancellation resolved a different Agent owner",
            ));
        }
        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::Storage("Actor owner state lock poisoned"))?;
        // A concurrent same-key caller may have completed while we waited.
        // Recover its original receipt before requiring a still-active Turn.
        if let Some(receipt) = self.store.agent_cancel_replay(&request)? {
            return Ok(receipt);
        }
        self.verify_rpc_state()?;
        let admission = self.control_admission(
            &state,
            request.request_id().to_owned(),
            ActorControlAction::CancelTurn,
            None,
            Some(request.turn_id()),
        )?;
        match self
            .store
            .actor_control_prepare_host(&self.owner, &request, admission)?
        {
            aw_store::HostControlStart::Replay(receipt) => Ok(receipt),
            aw_store::HostControlStart::Prepared(prepared) => {
                // The key already owns a durable control. A delivery or outcome-write
                // failure cannot be reported as a pre-effect refusal.
                let fact = self.deliver_control(&mut state, prepared).map_err(|_| {
                    Error::Transport(
                        "Actor cancellation outcome uncertain; inspect the original key",
                    )
                })?;
                Ok(aw_store::AgentCancelReceipt::from(&fact))
            }
        }
    }

    /// Unified jobs.cancel for the exact currently active Turn. The request
    /// identity is stable per original ToolCall; duplicate delivery returns the
    /// immutable Control fact and never emits a second Runtime cancellation.
    pub fn jobs_cancel_turn(
        &self,
        ctx: &aw_agent_core::ToolContext,
        canonical_target: &str,
        target_turn: u64,
        expected_revision: Option<u64>,
    ) -> Result<ActorControlFact> {
        let binding = self.verify_jobs_context_identity(ctx)?;
        if target_turn != ctx.turn_id
            || canonical_target.len() > 1024
            || canonical_target != format!("{}/t:{target_turn}", binding.canonical_ref())
            || self
                .store
                .agent_execution_binding(&self.owner, binding.canonical_ref())?
                != *binding
        {
            return Err(Error::Denied(
                "jobs_cancel requires this owner's exact active Turn",
            ));
        }

        let mut id_hash = Sha256::new();
        id_hash.update(b"aw-jobs-cancel-turn-v1\0");
        for part in [
            self.session.as_bytes(),
            self.branch.as_bytes(),
            ctx.actor.as_str().as_bytes(),
            &ctx.turn_id.to_be_bytes(),
            ctx.call_id.as_bytes(),
        ] {
            id_hash.update((part.len() as u64).to_be_bytes());
            id_hash.update(part);
        }
        let request_id = format!("jc_{:x}", id_hash.finalize());

        if let Ok(existing) = self.control_fact(&request_id) {
            if existing.admission.action != ActorControlAction::CancelTurn
                || existing.admission.turn_id != target_turn
                || existing.admission.session_id != self.session
                || existing.admission.branch_id != self.branch
            {
                return Err(Error::Denied(
                    "jobs_cancel replay identity reused with changed semantics",
                ));
            }
            return match existing.state {
                ActorControlState::Applied | ActorControlState::Rejected => Ok(existing),
                ActorControlState::Prepared | ActorControlState::Unknown => Err(Error::Conflict(
                    "jobs_cancel outcome is unresolved; inspect, do not replay",
                )),
                ActorControlState::Inspected => Err(Error::Conflict(
                    "jobs_cancel was inspected after uncertainty and cannot be replayed",
                )),
            };
        }

        self.verify_model_observation(ctx)?;
        self.require_model_tool_grant("jobs_cancel", &aw_agent_core::ToolEffect::Control)?;
        if let Some(gate) = &ctx.live_step_gate {
            gate.allow_tool("jobs_cancel", &ctx.source, &ctx.effect)?;
        }
        let sender = label(self.actor);
        let message_id = self.store.actor_control_next_message_id(
            &self.owner,
            &self.session,
            self.epoch.get(),
            &sender,
        )?;
        self.control_at_turn(
            request_id,
            ActorControlAction::CancelTurn,
            message_id,
            Some(target_turn),
            expected_revision,
        )
    }

    /// Withdraw only the original accepted Input before its controller begins dispatch.
    #[cfg(any(feature = "web", test))]
    pub(crate) fn withdraw_unstarted_input(&self, request_id: &str) -> Result<bool> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::Storage("Actor owner state lock poisoned"))?;
        if state.poisoned || state.claiming {
            return Err(Error::Conflict("Actor Input requires inspection"));
        }
        let Some(input) = state
            .input
            .clone()
            .filter(|input| input.request_id == request_id && !state.busy)
        else {
            return Ok(false);
        };
        self.withdraw_pending_input(&mut state, &input)?;
        Ok(true)
    }

    fn withdraw_pending_input(&self, state: &mut State, input: &ActorInputAdmission) -> Result<()> {
        let withdraw = || {
            let sender = state.input_sender.ok_or(Error::Conflict(
                "accepted Agent Input has no retained Runtime sender",
            ))?;
            let removed = self.controller.delete_pending(sender, input.message_id)?;
            if removed.kind != Kind::Input
                || removed.from != sender
                || removed.to != self.actor
                || removed.id != input.message_id
                || removed.source_sequence != input.message_id
                || removed.priority != input.priority
                || removed.turn != TurnTarget::Exact(input.turn_id)
                || format!("{:x}", Sha256::digest(removed.payload.as_bytes()))
                    != input.payload_sha256
            {
                return Err(Error::Conflict(
                    "withdrawn Agent Input differs from durable acceptance",
                ));
            }
            self.transition_input(
                input,
                InputAdmissionState::Accepted,
                InputAdmissionState::Rejected,
            )?;
            Ok(())
        };
        let result = withdraw();
        if result.is_ok() {
            state.input = None;
            state.input_sender = None;
            state.source = Source::default();
        } else {
            state.poisoned = true;
        }
        self.change.notify_waiters();
        result
    }

    /// Retire only this closing Agent's unclaimed Queue entries. The owner
    /// list spans every branch; claimed and accepted work keeps its custody.
    pub fn retire_pending_inputs_for_close(&self) -> Result<()> {
        if self
            .store
            .branch_agent_snapshot(&self.owner, &self.session, &self.branch)?
            .lifecycle
            != aw_store::AgentLifecycle::Closing
        {
            return Err(Error::Conflict("Agent close has not been admitted"));
        }
        for fact in self.queue_list()? {
            if fact.state != aw_store::QueueState::Pending
                || !fact.outstanding_on(&self.session, &self.branch)
            {
                continue;
            }
            self.store.actor_queue_delete(
                &self.owner,
                &self.session,
                &fact.request.request_id,
                self.epoch.get(),
            )?;
        }
        Ok(())
    }

    /// Trusted host lifecycle cancellation for the exact current Turn.
    ///
    /// This is deliberately not a model Tool path and therefore does not
    /// synthesize a ToolContext or require a jobs_cancel grant. The durable
    /// Agent close revision supplies the stable host mutation identity; the
    /// existing Actor Control owner still owns Prepared/Applied/Unknown.
    pub fn cancel_active_turn_for_agent_close(
        &self,
        close_revision: u64,
    ) -> Result<Option<ActorControlFact>> {
        if close_revision == 0 {
            return Err(Error::Denied("invalid Agent close revision"));
        }
        let input = {
            let mut state = self
                .state
                .lock()
                .map_err(|_| Error::Storage("Actor owner state lock poisoned"))?;
            if state.poisoned || state.claiming {
                return Err(Error::Conflict(
                    "Agent close current-Turn owner requires inspection",
                ));
            }
            if !state.busy {
                if let Some(input) = state.input.clone() {
                    self.withdraw_pending_input(&mut state, &input)?;
                    return Ok(None);
                }
                drop(state);
                if self
                    .store
                    .active_turn_for_branch(&self.owner, &self.session, &self.branch)?
                    .is_some()
                {
                    return Err(Error::Conflict(
                        "Agent has an active journaled Turn without a live cancellation owner",
                    ));
                }
                return Ok(None);
            }
            state
                .input
                .clone()
                .ok_or(Error::Conflict("active Agent Turn has no admitted Input"))?
        };

        let mut hash = Sha256::new();
        hash.update(b"aw-agent-close-current-turn-v1\0");
        for part in [
            self.session.as_bytes(),
            self.branch.as_bytes(),
            &self.epoch.get().to_be_bytes(),
            &close_revision.to_be_bytes(),
            &input.turn_id.to_be_bytes(),
            input.request_id.as_bytes(),
        ] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        }
        let request_id = format!("ac_{:x}", hash.finalize());
        if let Ok(existing) = self.control_fact(&request_id) {
            if existing.admission.action != ActorControlAction::CancelTurn
                || existing.admission.turn_id != input.turn_id
                || existing.admission.input_request_id != input.request_id
                || existing.admission.session_id != self.session
                || existing.admission.branch_id != self.branch
            {
                return Err(Error::Denied(
                    "Agent close Control replay identity changed semantics",
                ));
            }
            return match existing.state {
                ActorControlState::Applied | ActorControlState::Rejected => Ok(Some(existing)),
                ActorControlState::Prepared | ActorControlState::Unknown => Err(Error::Conflict(
                    "Agent close current-Turn cancellation is unresolved; inspect, do not replay",
                )),
                ActorControlState::Inspected => Err(Error::Conflict(
                    "Agent close current-Turn cancellation was inspected and cannot be replayed",
                )),
            };
        }

        let sender = label(self.actor);
        let message_id = self.store.actor_control_next_message_id(
            &self.owner,
            &self.session,
            self.epoch.get(),
            &sender,
        )?;
        self.control_at_turn(
            request_id,
            ActorControlAction::CancelTurn,
            message_id,
            Some(input.turn_id),
            None,
        )
        .map(Some)
    }

    /// Wait for this exact live owner to have no accepted or active Turn.
    /// Poisoned/claiming state and residual Hook custody require inspection.
    /// Idle Hook custody cannot wait on this service's Turn-change notifier;
    /// its original owner must settle it before the caller retries close.
    pub async fn wait_turn_quiescent(&self) -> Result<()> {
        loop {
            let notified = self.change.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let state = self
                    .state
                    .lock()
                    .map_err(|_| Error::Storage("Actor owner state lock poisoned"))?;
                if state.poisoned || state.claiming {
                    return Err(Error::Conflict(
                        "Agent Turn owner requires inspection before close",
                    ));
                }
                if !state.busy && state.input.is_none() {
                    drop(state);
                    if self
                        .store
                        .active_turn_for_branch(&self.owner, &self.session, &self.branch)?
                        .is_some()
                    {
                        return Err(Error::Conflict(
                            "Agent journal still reports an active Turn after live quiescence",
                        ));
                    }
                    if self.hook_custody()? != aw_agent_core::runtime::HookCustody::default() {
                        return Err(Error::Conflict(
                            "Agent Hook custody remains; inspect hook_custody before close",
                        ));
                    }
                    return Ok(());
                }
            }
            notified.await;
        }
    }

    /// Typed, strictly owner-originated synchronous Control on an already
    /// active exact Turn. Control facts are immutable audit evidence only.
    /// Prepared is durable BEFORE the Runtime mutation, Applied only after
    /// the actual bounded mailbox/Control receipt is returned. No queued
    /// payload, replay token, OS signal or background Control worker exists.
    pub fn control(
        &self,
        request_id: impl Into<String>,
        action: ActorControlAction,
        message_id: u64,
    ) -> Result<ActorControlFact> {
        self.control_at_turn(request_id.into(), action, message_id, None, None)
    }

    fn control_at_turn(
        &self,
        request_id: String,
        action: ActorControlAction,
        message_id: u64,
        target_turn: Option<u64>,
        expected_revision: Option<u64>,
    ) -> Result<ActorControlFact> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| Error::Storage("Actor owner state lock poisoned"))?;
        let admission =
            self.control_admission(&state, request_id, action, Some(message_id), target_turn)?;
        let prepared = self.store.actor_control_prepare_at_revision(
            &self.owner,
            admission,
            expected_revision,
        )?;
        self.deliver_control(&mut state, prepared)
    }

    /// Build against the exact retained Input while the caller holds the owner lock.
    fn control_admission(
        &self,
        state: &State,
        request_id: String,
        action: ActorControlAction,
        message_id: Option<u64>,
        target_turn: Option<u64>,
    ) -> Result<ActorControlAdmission> {
        if self.source_execution.is_some() && action != ActorControlAction::CancelTurn {
            return Err(Error::Denied(
                "native source Actor admits cancellation only",
            ));
        }
        if state.poisoned || !state.busy {
            return Err(Error::Conflict("Control requires this owner's active Turn"));
        }
        let input = state
            .input
            .as_ref()
            .ok_or(Error::Conflict("Control has no current admitted Input"))?;
        if target_turn.is_some_and(|turn| turn != input.turn_id) {
            return Err(Error::Conflict("Control target Turn is no longer active"));
        }
        let active = self
            .controller
            .active()?
            .ok_or(Error::Conflict("Control has no actual active Actor Turn"))?;
        if active.id != input.message_id
            || active.to != self.actor
            || !matches!(active.turn,TurnTarget::Exact(t) if t==input.turn_id)
        {
            return Err(Error::Denied(
                "Control could not prove current exact Actor claim",
            ));
        }
        let sender = label(self.actor);
        let message_id = match message_id {
            Some(id) => id,
            None => self.store.actor_control_next_message_id(
                &self.owner,
                &self.session,
                self.epoch.get(),
                &sender,
            )?,
        };
        if message_id <= input.message_id {
            return Err(Error::Denied("Control source sequence precedes its Input"));
        }
        Ok(ActorControlAdmission {
            request_id,
            input_request_id: input.request_id.clone(),
            session_id: self.session.clone(),
            branch_id: self.branch.clone(),
            writer_epoch: self.epoch.get(),
            turn_id: input.turn_id,
            sender: sender.clone(),
            target: sender,
            message_id,
            action,
        })
    }

    /// Only a freshly prepared original Control may reach Runtime delivery.
    fn deliver_control(
        &self,
        state: &mut State,
        prepared: ActorControlFact,
    ) -> Result<ActorControlFact> {
        if prepared.state != ActorControlState::Prepared {
            return Err(Error::Conflict("Control is not freshly prepared"));
        }
        let admission = prepared.admission;
        let kind = match admission.action {
            ActorControlAction::CancelTurn => ControlKind::Cancel(Scope::Turn),
            ActorControlAction::FreezeTurn => ControlKind::Freeze(Scope::Turn),
            ActorControlAction::ResumeTurn => ControlKind::Resume(Scope::Turn),
            ActorControlAction::FreezeActor => ControlKind::Freeze(Scope::Actor),
            ActorControlAction::ResumeActor => ControlKind::Resume(Scope::Actor),
        };
        let delivered = self.controller.send(
            ActorMessage {
                from: self.actor,
                to: self.actor,
                id: admission.message_id,
                source_sequence: admission.message_id,
                kind: Kind::Control(kind),
                turn: TurnTarget::Exact(admission.turn_id),
                priority: 0,
                payload: String::new(),
                content_type: aw_agent_kernel::message::ContentType::Text,
            },
            admission.turn_id,
        );
        let transition = match delivered {
            Ok(Delivery::Applied(_)) => ActorControlState::Applied,
            Ok(Delivery::Consumed) => ActorControlState::Rejected,
            // Deferred/failed delivery retains uncertainty; never replay this ID.
            Ok(Delivery::Deferred(_) | Delivery::Queued(_)) | Err(_) => ActorControlState::Unknown,
        };
        let outcome = self.store.actor_control_transition(
            &self.owner,
            &admission,
            ActorControlState::Prepared,
            transition,
        );
        if outcome.is_err() || transition == ActorControlState::Unknown {
            state.poisoned = true;
        }
        let fact = outcome?;
        if transition == ActorControlState::Unknown {
            return Err(Error::Conflict(
                "Actor Control outcome uncertain; inspect, do not replay",
            ));
        }
        Ok(fact)
    }

    pub fn control_fact(&self, request_id: &str) -> Result<ActorControlFact> {
        self.store
            .actor_control_fact(&self.owner, &self.session, request_id)
    }
    pub fn controls(&self) -> Result<Vec<ActorControlFact>> {
        self.store.actor_control_list(&self.owner, &self.session)
    }
    /// Inspect after crash/restart; never replays a control or changes a
    /// separate paid/tool hazard. Only the current SQLite writer can inspect.
    pub fn inspect_control(&self, request_id: &str, note: &str) -> Result<ActorControlFact> {
        self.store.actor_control_inspect(
            &self.owner,
            &self.session,
            request_id,
            self.epoch.get(),
            note,
        )
    }
    pub fn fact(&self, request_id: &str) -> Result<ActorInputFact> {
        self.store
            .actor_input_fact(&self.owner, &self.session, request_id)
    }
    /// The original Agent journal is still the sole factual provider/effect
    /// source. This uses the exact claimed Input as a second proof; a different
    /// same-Actor message or stale branch cannot be laundered into dispatch.
    pub async fn run_once<F>(&self, agent: &mut Agent, on_event: F) -> Result<Option<Turn>>
    where
        F: FnMut(&AgentEvent) -> Result<()> + Send,
    {
        self.run_once_inner(agent, None, None, None, on_event).await
    }

    /// Cooperatively stop the admitted Input without changing its provider
    /// selection or dropping its journal/queue settlement.
    pub async fn run_once_with_cancel<F>(
        &self,
        agent: &mut Agent,
        cancel: aw_agent_core::CancellationToken,
        on_event: F,
    ) -> Result<Option<Turn>>
    where
        F: FnMut(&AgentEvent) -> Result<()> + Send,
    {
        self.run_once_inner(agent, None, Some(cancel), None, on_event)
            .await
    }

    pub async fn run_once_selected_with_cancel<F>(
        &self,
        agent: &mut Agent,
        selected: &aw_agent_core::ProviderSelection,
        parent_cancel: aw_agent_core::CancellationToken,
        on_event: F,
    ) -> Result<Option<Turn>>
    where
        F: FnMut(&AgentEvent) -> Result<()> + Send,
    {
        self.run_once_inner(agent, Some(selected), Some(parent_cancel), None, on_event)
            .await
    }

    /// Drive only the Input accepted for this browser receipt on the original controller.
    #[cfg(any(feature = "web", test))]
    pub(crate) async fn run_web_input<F>(
        &self,
        agent: &mut Agent,
        selected: &ProviderSelection,
        run_id: u64,
        cancel: aw_agent_core::CancellationToken,
        on_event: F,
    ) -> Result<Option<Turn>>
    where
        F: FnMut(&AgentEvent) -> Result<()> + Send,
    {
        self.run_once_inner(agent, Some(selected), Some(cancel), Some(run_id), on_event)
            .await
    }

    async fn run_once_inner<F>(
        &self,
        agent: &mut Agent,
        selected: Option<&aw_agent_core::ProviderSelection>,
        parent_cancel: Option<aw_agent_core::CancellationToken>,
        web_run: Option<u64>,
        on_event: F,
    ) -> Result<Option<Turn>>
    where
        F: FnMut(&AgentEvent) -> Result<()> + Send,
    {
        self.verify_rpc_agent(agent)?;
        let mut web_has_options = false;
        let admission = {
            let mut state = self.input_state()?;
            if state.busy || state.claiming {
                return Err(Error::Conflict(
                    "Actor owner needs inspection or is already running",
                ));
            }
            let Some(admission) = &state.input else {
                return Ok(None);
            };
            if admission.request_id.starts_with("wi_") || web_run.is_some() {
                let fact = self.fact(&admission.request_id)?;
                if let Some(web) = fact.web {
                    let (run_id, selected) = web_run.zip(selected).ok_or(Error::Conflict(
                        "web Actor Input requires its original receipt and provider",
                    ))?;
                    let bound = agent.default_selection()?;
                    if !self.supports_list_tools(&agent.tool_binding_authority())
                        || fact.state != InputAdmissionState::Accepted
                        || fact.admission != *admission
                        || web.run_id != run_id
                        || &web.identity != selected.identity()
                        || !selected.same_selection(&bound)
                    {
                        return Err(Error::Conflict(
                            "original web Actor Input or provider changed",
                        ));
                    }
                    web_has_options = web.has_turn_options();
                } else if web_run.is_some() {
                    return Err(Error::Conflict("web receipt does not own this Actor Input"));
                }
            }
            if parent_cancel
                .as_ref()
                .is_some_and(|token| token.is_cancelled())
            {
                return Err(Error::Cancelled);
            }
            let admission = admission.clone();
            state.busy = true;
            admission
        };
        let prepared = (|| -> Result<_> {
            self.store
                .preflight_actor_input_claim(&self.owner, &admission)?;
            let participant_selected = if let Some(participant) = &admission.participant {
                if selected.is_some() {
                    return Err(Error::Denied(
                        "participant Input provider is fixed by its durable admission",
                    ));
                }
                Some(
                    agent
                        .provider_accounts()
                        .select_exact(&participant.actor, &participant.identity)?,
                )
            } else {
                None
            };
            let worker = if agent.session_executor().is_some() {
                let journal = self.worker_journal.as_ref().ok_or(Error::Denied(
                    "Session worker requires the original Agent journal",
                ))?;
                Some(journal.worker_turn(admission.turn_id, Some(&admission))?)
            } else {
                None
            };
            Ok((participant_selected, worker))
        })();
        let (participant_selected, worker) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                self.state
                    .lock()
                    .map_err(|_| Error::Storage("Actor owner state lock poisoned"))?
                    .busy = false;
                return Err(error);
            }
        };
        let effective_selected = participant_selected.as_ref().or(selected);

        let mut guard = RunGuard {
            state: self.state.clone(),
            change: self.change.clone(),
            finished: false,
        };
        let track_harness = agent.harness_execution_pin().is_some()
            && admission.request_id.starts_with("qi_")
            && admission.participant.is_none()
            && self.source_execution.is_none();
        let dispatch = std::sync::OnceLock::new();
        let proof = |message: &ActorMessage, turn: u64| -> Result<()> {
            if message.kind != Kind::Input
                || message.to != self.actor
                || message.id != admission.message_id
                || message.source_sequence != admission.message_id
                || label(message.to) != admission.target
                || label(message.from) != admission.sender
                || message.priority != admission.priority
                || !matches!(message.turn,TurnTarget::Exact(id) if id==admission.turn_id)
                || turn != admission.turn_id
                || format!("{:x}", Sha256::digest(message.payload.as_bytes()))
                    != admission.payload_sha256
            {
                return Err(Error::Denied(
                    "claimed Actor Input differs from durable acceptance",
                ));
            }
            let current = self.store.actor_input_fact(
                &self.owner,
                &admission.session_id,
                &admission.request_id,
            )?;
            if current.admission != admission || current.state != InputAdmissionState::Accepted {
                return Err(Error::Denied(
                    "Actor Input has no exact SQLite acceptance receipt",
                ));
            }
            if track_harness {
                use aw_agent_core::control::AgentStepGate;
                let segment = self
                    .controller
                    .authority_segment(turn)?
                    .ok_or(Error::Conflict(
                        "verified Actor Input missing its authority segment",
                    ))?;
                dispatch
                    .set(
                        self.store
                            .dispatch_harness_input(&self.owner, &admission, segment)?,
                    )
                    .map_err(|_| Error::Conflict("Actor Input dispatched twice"))?;
            } else {
                self.transition_input(
                    &admission,
                    InputAdmissionState::Accepted,
                    InputAdmissionState::Dispatching,
                )?;
            }
            Ok(())
        };
        let drive = self
            .controller
            .drive(agent, effective_selected, &proof)
            .on_output(on_event);
        let drive = async {
            let drive = match parent_cancel.as_ref() {
                Some(cancel) => drive.cancel_on(cancel),
                None => drive,
            };
            drive
                .run_next()
                .await
                .map(|result| result.map(aw_agent_core::Turn::into_record))
        };
        // Keep the original controller, Queue permit and web receipt scopes.
        let drive = async {
            let drive = std::pin::pin!(drive);
            match &worker {
                Some(ticket) => ticket.scope(drive).await,
                None => drive.await,
            }
        };
        let result = if let Some(run_id) = web_run {
            self.store
                .run_web_input_with_options(
                    &self.session,
                    &self.branch,
                    run_id,
                    web_has_options,
                    drive,
                )
                .await
        } else {
            drive.await
        };
        drop(dispatch);
        if let Some(ticket) = worker.filter(|_| agent.residence_lost()) {
            let settlement = (|| -> Result<()> {
                // ClaimGuard fences the exact active claim. Cover loss just after
                // release too, without ever substituting another active Turn.
                if self.controller.active()?.is_none() {
                    self.controller.fence_lost_residence(None)?;
                }
                ticket.settle_after_loss()?;
                Ok(())
            })();
            let unknown = self.transition_input(
                &admission,
                InputAdmissionState::Dispatching,
                InputAdmissionState::Unknown,
            );
            // Leave RunGuard armed and Queue custody intact even if a durable
            // write failed. A paid result is not permission to advance the queue.
            return match result {
                Ok(Some(mut turn)) if turn.id == admission.turn_id => {
                    turn.needs_reconciliation = true;
                    Ok(Some(turn))
                }
                other => {
                    settlement?;
                    unknown?;
                    Err(other.err().unwrap_or(Error::Conflict(RESTART_REQUIRED)))
                }
            };
        }
        let turn = match result {
            Ok(Some(turn)) if turn.id == admission.turn_id => turn,
            Ok(_) => {
                return Err(Error::Conflict(
                    "exact Actor claim never produced one settled Turn",
                ))
            }
            Err(error) => {
                if web_run.is_some()
                    && self.fact(&admission.request_id).is_ok_and(|fact| {
                        fact.admission == admission && fact.state == InputAdmissionState::Accepted
                    })
                {
                    // A provider or Agent preflight can fail while the exact Input is still queued.
                    let mut state = self
                        .state
                        .lock()
                        .map_err(|_| Error::Storage("Actor owner state lock poisoned"))?;
                    self.withdraw_pending_input(&mut state, &admission)?;
                    drop(state);
                    guard.done()?;
                } else {
                    let _ = self.transition_input(
                        &admission,
                        InputAdmissionState::Dispatching,
                        InputAdmissionState::Unknown,
                    );
                }
                return Err(error);
            }
        };
        if let Err(error) = self.store.authority_steer_finalize_turn(
            &self.owner,
            &self.session,
            &self.branch,
            self.epoch.get(),
            admission.turn_id,
        ) {
            let _ = self.transition_input(
                &admission,
                InputAdmissionState::Dispatching,
                InputAdmissionState::Unknown,
            );
            return Err(error);
        }
        if admission.request_id.starts_with("qi_") {
            self.store.actor_queue_settle_input(
                &self.owner,
                self.source_execution.as_ref(),
                &admission,
            )?;
        } else {
            self.transition_input(
                &admission,
                InputAdmissionState::Dispatching,
                InputAdmissionState::Settled,
            )?;
        }
        guard.done()?;
        Ok(Some(turn))
    }
}

#[cfg(test)]
pub(crate) fn fixture_harness_definition() -> aw_control::HarnessDefinition {
    use aw_control::{
        ComponentBinding, ComponentRef, ComponentRole, HarnessDefinition, HarnessLimits,
    };
    let components = [
        ComponentRole::Context,
        ComponentRole::Strategy,
        ComponentRole::Route,
        ComponentRole::Toolset,
    ]
    .map(|role| ComponentRef {
        role,
        owner: "fixture.driver".into(),
        id: "original".into(),
        revision: "native-v1".into(),
        contract_version: 1,
    });
    HarnessDefinition {
        definition_schema: 2,
        tools: None,
        hooks: Some(vec![]),
        name: "native root driver".into(),
        instructions: vec!["Original driver instructions.".into()],
        context: components[0].clone(),
        strategy: components[1].clone(),
        route: components[2].clone(),
        toolset: components[3].clone(),
        limits: HarnessLimits {
            max_model_rounds: 32,
            max_tool_calls: 128,
            max_children: 64,
            max_depth: 8,
            max_output_bytes: 32 * 1024,
        },
        settings: Default::default(),
        components: components
            .into_iter()
            .map(|component| ComponentBinding {
                component,
                dependencies: vec![],
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_agent_core::{
        AccountDescriptor, AgentOptions, ModelCall, ModelFuture, ModelIntent, ModelOutput,
        ModelReply, Provider, RequestSupport, Role, Tool, ToolCall, ToolContext, ToolEffect,
        ToolFuture, ToolOutput, ToolSpec, Usage,
    };
    use aw_agent_kernel::{
        actor::{ActorState, RuntimeKey},
        envelope::{Access, Budget, EnvelopeSpec, Network},
    };
    use aw_store::{SecretStore, SessionBinding as StoredSessionBinding};
    use aw_store_api::SessionBackend;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };
    struct SharedParticipantProvider {
        calls: Arc<AtomicUsize>,
        saw_owner_history: Arc<std::sync::atomic::AtomicBool>,
    }
    impl Provider for SharedParticipantProvider {
        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            let model = call.request().model();
            Box::pin(async move {
                assert_eq!(model, "model");
                assert!(messages
                    .iter()
                    .any(|message| message.role == Role::User
                        && message.content == "bob shared turn"));
                let saw_owner = messages.iter().any(|message| {
                    message.role == Role::User && message.content == "alice public turn"
                }) && messages.iter().any(|message| {
                    message.role == Role::Assistant && message.content == "exact Agent reply"
                });
                self.saw_owner_history.store(saw_owner, Ordering::SeqCst);
                self.calls.fetch_add(1, Ordering::SeqCst);
                out.text("bob shared answer")?;
                Ok(ModelReply::answer(Usage {
                    input_tokens: Some(5),
                    output_tokens: Some(3),
                }))
            })
        }
    }

    #[tokio::test]
    async fn revoked_participant_after_acceptance_cannot_claim_or_pay_and_receipt_remains_factual()
    {
        let store = SessionStore::in_memory().unwrap();
        let alice = PrincipalId::new("local").unwrap();
        let (session, branch) = store
            .create(
                &alice,
                "Revoked shared input",
                StoredSessionBinding {
                    working_directory: PathBuf::from("/tmp"),
                    tool_root: PathBuf::from("/tmp"),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let session_id = session.id.clone();
        let mut f = setup_bound(None, store, session, branch, 2);
        let bob = PrincipalId::new("internal:fixture:revoked-bob").unwrap();
        f.store
            .set_session_participation(
                &alice,
                &session_id,
                &bob,
                aw_store::SessionParticipationPermissions {
                    view: true,
                    submit: true,
                    ..Default::default()
                },
            )
            .unwrap();

        let bob_calls = Arc::new(AtomicUsize::new(0));
        f.agent
            .register_provider_account(
                AccountDescriptor::personal(
                    "revoked-bob-account",
                    bob.clone(),
                    "local",
                    ["model".into()],
                ),
                Arc::new(EchoProvider {
                    calls: bob_calls.clone(),
                    wait: None,
                }),
            )
            .unwrap();
        let selected = f
            .agent
            .provider_accounts()
            .select(&bob, "revoked-bob-account", "model")
            .unwrap();

        assert!(f
            .owner
            .submit_participant_text(&f.agent, &bob, &selected, "legacy Session permission alone")
            .is_err());
        let permissions = aw_store::SessionParticipationPermissions {
            view: true,
            submit: true,
            ..Default::default()
        };
        let branch = f.owner.branch.clone();
        let group = f
            .store
            .create_principal_group(
                &alice,
                None,
                "Participant reviewers",
                std::slice::from_ref(&bob),
            )
            .unwrap();
        let rev = f
            .store
            .agent_public_revision(&alice, &session_id, &branch)
            .unwrap();
        f.store
            .set_agent_group_collaboration_access(
                &alice,
                &session_id,
                &branch,
                &group.principal_handle,
                permissions,
                rev,
            )
            .unwrap();
        let accepted = f
            .owner
            .submit_participant_text(&f.agent, &bob, &selected, "accepted then revoked")
            .unwrap();
        assert_eq!(accepted.state, InputAdmissionState::Accepted);
        let request_id = accepted.admission.request_id.clone();
        let generation = accepted
            .admission
            .participant
            .as_ref()
            .unwrap()
            .access_generation
            .unwrap();
        assert_eq!(
            generation,
            f.store
                .authorize_agent_access(
                    &bob,
                    &session_id,
                    &branch,
                    SessionParticipationAction::Submit,
                )
                .unwrap()
                .access_generation
        );
        let legacy = f.store.session_participation(&bob, &session_id).unwrap();
        let rev = f
            .store
            .agent_public_revision(&alice, &session_id, &branch)
            .unwrap();
        let group = f
            .store
            .edit_principal_group(
                &alice,
                None,
                &group.principal_handle,
                None,
                Some(&[]),
                group.rev,
            )
            .unwrap();
        assert!(f.owner.run_once(&mut f.agent, |_| Ok(())).await.is_err());
        let _group = f
            .store
            .edit_principal_group(
                &alice,
                None,
                &group.principal_handle,
                None,
                Some(std::slice::from_ref(&bob)),
                group.rev,
            )
            .unwrap();
        assert_eq!(
            rev,
            f.store
                .agent_public_revision(&alice, &session_id, &branch)
                .unwrap()
        );
        assert_eq!(
            legacy,
            f.store.session_participation(&bob, &session_id).unwrap()
        );
        assert_ne!(
            generation,
            f.store
                .authorize_agent_access(
                    &bob,
                    &session_id,
                    &branch,
                    SessionParticipationAction::Submit,
                )
                .unwrap()
                .access_generation
        );
        assert!(f.owner.run_once(&mut f.agent, |_| Ok(())).await.is_err());
        // Original receipt is not re-pinned by a new matching group grant.
        assert_eq!(f.owner.fact(&request_id).unwrap(), accepted);
        assert_eq!(bob_calls.load(Ordering::SeqCst), 0);
        // Historical facts still decode but cannot dispatch under a new grant.
        let mut historical = accepted.admission.clone();
        historical.participant.as_mut().unwrap().access_generation = None;
        let encoded = serde_json::to_string(&historical).unwrap();
        assert!(!encoded.contains("access_generation"));
        let historical: ActorInputAdmission = serde_json::from_str(&encoded).unwrap();
        assert!(f.store.revalidate_participant_input(&historical).is_err());

        f.store
            .revoke_session_participation(&alice, &session_id, &bob)
            .unwrap();

        assert!(f.owner.run_once(&mut f.agent, |_| Ok(())).await.is_err());
        assert_eq!(
            bob_calls.load(Ordering::SeqCst),
            0,
            "revocation after inbox acceptance must fence before paid provider dispatch"
        );
        let factual = f.owner.fact(&request_id).unwrap();
        assert_eq!(
            factual.state,
            InputAdmissionState::Accepted,
            "revocation must not rewrite the original factual acceptance receipt"
        );
        {
            let state = f.owner.state.lock().unwrap();
            assert!(!state.busy);
            assert!(
                !state.poisoned,
                "expected current-authority denial before Runtime claim is not an uncertain effect"
            );
        }

        // Re-granting creates a new membership/audience epoch. The old accepted
        // receipt still cannot be claimed under that later authority.
        f.store
            .set_session_participation(
                &alice,
                &session_id,
                &bob,
                aw_store::SessionParticipationPermissions {
                    view: true,
                    submit: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(f.owner.run_once(&mut f.agent, |_| Ok(())).await.is_err());
        assert_eq!(bob_calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            f.owner.fact(&request_id).unwrap().state,
            InputAdmissionState::Accepted
        );
    }

    struct OwnerOnlyTool;
    impl Tool for OwnerOnlyTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "owner_only".into(),
                description: "owner-only fixture".into(),
                parameters: serde_json::json!({
                    "type":"object",
                    "additionalProperties":false
                }),
                effect: ToolEffect::Read,
            }
        }

        fn validate(&self, arguments: &serde_json::Value) -> Result<()> {
            if arguments.as_object().is_some_and(serde_json::Map::is_empty) {
                Ok(())
            } else {
                Err(Error::Denied("owner-only fixture args"))
            }
        }

        fn execute<'a>(
            &'a self,
            _ctx: ToolContext,
            _arguments: &'a serde_json::Value,
        ) -> ToolFuture<'a> {
            Box::pin(async { Ok(ToolOutput::text("owner-only")) })
        }
    }

    struct ParticipantPhaseTool {
        calls: Arc<AtomicUsize>,
        actors: Arc<Mutex<Vec<PrincipalId>>>,
    }
    impl Tool for ParticipantPhaseTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "phase_tool".into(),
                description: "shared-control phase fixture".into(),
                parameters: serde_json::json!({
                    "type":"object",
                    "additionalProperties":false
                }),
                effect: ToolEffect::Read,
            }
        }
        fn validate(&self, arguments: &serde_json::Value) -> Result<()> {
            if arguments.as_object().is_some_and(serde_json::Map::is_empty) {
                Ok(())
            } else {
                Err(Error::Denied("phase fixture requires empty object"))
            }
        }
        fn execute<'a>(
            &'a self,
            ctx: ToolContext,
            _arguments: &'a serde_json::Value,
        ) -> ToolFuture<'a> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.actors.lock().unwrap().push(ctx.actor);
            Box::pin(async { Ok(ToolOutput::text("phase tool factual receipt")) })
        }
    }

    struct SelectedControlContext {
        discarded_artifact: String,
        calls: Arc<AtomicUsize>,
    }
    impl aw_agent_core::ContextProgram for SelectedControlContext {
        fn project<'a>(
            &'a self,
            input: aw_agent_core::ContextInput<'a>,
        ) -> aw_agent_core::ContextFuture<'a> {
            Box::pin(async move {
                self.calls.fetch_add(1, Ordering::SeqCst);
                let selected = input
                    .blocks()
                    .iter()
                    .rev()
                    .filter(|block| block.artifact_id != self.discarded_artifact)
                    .collect::<Vec<_>>();
                let discarded = input
                    .blocks()
                    .iter()
                    .filter(|block| block.artifact_id == self.discarded_artifact)
                    .map(|block| block.node_id.clone())
                    .collect();
                let mut projection = aw_agent_core::ContextProjection::with_discarded(
                    selected.iter().map(|block| block.node_id.clone()).collect(),
                    discarded,
                )?;
                for (index, block) in selected.iter().enumerate() {
                    projection = projection.with_prefix(
                        &block.node_id,
                        aw_agent_core::ContextPrefix::new(5 + index)?,
                    )?;
                }
                Ok(projection)
            })
        }
    }

    struct AliceControlProvider {
        seen: Arc<Mutex<Vec<Vec<aw_agent_core::Message>>>>,
        calls: Arc<AtomicUsize>,
        entered: Arc<tokio::sync::Notify>,
        release: Arc<tokio::sync::Notify>,
    }
    impl Provider for AliceControlProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            _: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let history = call.request().messages();
            Box::pin(async move {
                self.seen.lock().unwrap().push(history.to_vec());
                let call = self.calls.fetch_add(1, Ordering::SeqCst);
                if call != 0
                    || history
                        .iter()
                        .rev()
                        .find(|message| message.role == Role::User)
                        .is_none_or(|message| message.content != "alice start")
                {
                    return Err(Error::Protocol("unexpected Alice shared-control round"));
                }
                self.entered.notify_one();
                self.release.notified().await;
                ModelReply::calls(
                    vec![ToolCall {
                        id: "alice-superseded-tool".into(),
                        name: "phase_tool".into(),
                        arguments: serde_json::json!({}),
                    }],
                    Usage {
                        input_tokens: Some(2),
                        output_tokens: Some(1),
                    },
                )
            })
        }
    }

    struct BobControlProvider {
        seen: Arc<Mutex<Vec<Vec<aw_agent_core::Message>>>>,
        calls: Arc<AtomicUsize>,
        second_entered: Arc<tokio::sync::Notify>,
        second_release: Arc<tokio::sync::Notify>,
    }
    impl Provider for BobControlProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            _: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let history = call.request().messages();
            Box::pin(async move {
                self.seen.lock().unwrap().push(history.to_vec());
                let call = self.calls.fetch_add(1, Ordering::SeqCst);
                let latest_user = history
                    .iter()
                    .rev()
                    .find(|message| message.role == Role::User)
                    .ok_or(Error::Protocol("Bob control fixture user message missing"))?;
                if latest_user.content != "bob steer" {
                    return Err(Error::Protocol("Bob control segment text changed"));
                }
                match call {
                    0 => ModelReply::calls(
                        vec![ToolCall {
                            id: "bob-factual-tool".into(),
                            name: "phase_tool".into(),
                            arguments: serde_json::json!({}),
                        }],
                        Usage {
                            input_tokens: Some(3),
                            output_tokens: Some(1),
                        },
                    ),
                    1 => {
                        if !history.iter().any(|message| {
                            message.role == Role::Tool
                                && message.tool_call_id.as_deref() == Some("bob-factual-tool")
                        }) {
                            return Err(Error::Protocol(
                                "Bob second Step must causally follow his factual tool receipt",
                            ));
                        }
                        self.second_entered.notify_one();
                        self.second_release.notified().await;
                        ModelReply::calls(
                            vec![ToolCall {
                                id: "bob-superseded-tool".into(),
                                name: "phase_tool".into(),
                                arguments: serde_json::json!({}),
                            }],
                            Usage {
                                input_tokens: Some(4),
                                output_tokens: Some(1),
                            },
                        )
                    }
                    _ => Err(Error::Protocol("unexpected extra Bob shared-control round")),
                }
            })
        }
    }

    struct CarolControlProvider {
        seen: Arc<Mutex<Vec<Vec<aw_agent_core::Message>>>>,
        calls: Arc<AtomicUsize>,
    }
    impl Provider for CarolControlProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let history = call.request().messages();
            Box::pin(async move {
                self.seen.lock().unwrap().push(history.to_vec());
                let call = self.calls.fetch_add(1, Ordering::SeqCst);
                if call != 0
                    || history
                        .iter()
                        .rev()
                        .find(|message| message.role == Role::User)
                        .is_none_or(|message| message.content != "carol steer")
                {
                    return Err(Error::Protocol("unexpected Carol shared-control round"));
                }
                out.text("carol final")?;
                Ok(ModelReply::answer(Usage {
                    input_tokens: Some(3),
                    output_tokens: Some(2),
                }))
            })
        }
    }

    struct EchoProvider {
        calls: Arc<AtomicUsize>,
        wait: Option<Arc<tokio::sync::Notify>>,
    }
    impl Provider for EchoProvider {
        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            Box::pin(async move {
                assert!(messages.iter().any(|m| m.role == Role::User));
                self.calls.fetch_add(1, Ordering::SeqCst);
                if let Some(notify) = &self.wait {
                    notify.notify_one();
                    std::future::pending::<()>().await;
                }
                out.text("exact Agent reply")?;
                Ok(ModelReply::answer(Usage {
                    input_tokens: Some(3),
                    output_tokens: Some(2),
                }))
            })
        }
    }
    struct Fixture {
        store: SessionStore,
        owner: Service,
        agent: Agent,
        calls: Arc<AtomicUsize>,
        _runtime: Arc<Mutex<HostRuntime>>,
    }
    fn setup(wait: Option<Arc<tokio::sync::Notify>>) -> Fixture {
        setup_with_store(wait, SessionStore::in_memory().unwrap())
    }
    fn create_session(store: &SessionStore) -> (aw_store::SessionInfo, aw_store::BranchInfo) {
        let principal = PrincipalId::new("local").unwrap();
        store
            .create(
                &principal,
                "Durable Actor",
                StoredSessionBinding {
                    working_directory: PathBuf::from("/tmp"),
                    tool_root: PathBuf::from("/tmp"),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap()
    }
    fn setup_with_store(wait: Option<Arc<tokio::sync::Notify>>, store: SessionStore) -> Fixture {
        let (session, branch) = create_session(&store);
        setup_bound(wait, store, session, branch, 2)
    }
    fn setup_bound(
        wait: Option<Arc<tokio::sync::Notify>>,
        store: SessionStore,
        session: aw_store::SessionInfo,
        branch: aw_store::BranchInfo,
        runtime_generation: u64,
    ) -> Fixture {
        setup_bound_with_tools(
            wait,
            store,
            session,
            branch,
            runtime_generation,
            Vec::new(),
            None,
        )
    }
    /// Same original Session/Agent, optionally seeded with exactly reviewed
    /// P6-9D1 Host-Read Envelope grants before the current Actor binds. It
    /// does NOT mint grants in ToolPolicy or register any tools implicitly.
    fn setup_bound_with_tools(
        wait: Option<Arc<tokio::sync::Notify>>,
        store: SessionStore,
        session: aw_store::SessionInfo,
        branch: aw_store::BranchInfo,
        runtime_generation: u64,
        grants: Vec<aw_agent_kernel::envelope::ExactGrant>,
        selected_provider: Option<Arc<dyn Provider>>,
    ) -> Fixture {
        setup_bound_with_components(
            wait,
            store,
            session,
            branch,
            runtime_generation,
            grants,
            (selected_provider, None),
        )
    }
    type FixturePrograms = (
        Option<Arc<dyn Provider>>,
        Option<Arc<dyn aw_agent_core::ContextProgram>>,
    );

    fn setup_bound_with_components(
        wait: Option<Arc<tokio::sync::Notify>>,
        store: SessionStore,
        session: aw_store::SessionInfo,
        branch: aw_store::BranchInfo,
        runtime_generation: u64,
        grants: Vec<aw_agent_kernel::envelope::ExactGrant>,
        (selected_provider, context_program): FixturePrograms,
    ) -> Fixture {
        let principal = PrincipalId::new("local").unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let provider = selected_provider.unwrap_or_else(|| {
            Arc::new(EchoProvider {
                calls: calls.clone(),
                wait,
            }) as Arc<dyn Provider>
        });
        let builder = Agent::builder().model(provider, AgentOptions::new("fixture", "model"));
        let builder = match context_program {
            Some(program) => builder.shared_context_program(program),
            None => builder,
        };
        let mut agent = builder.build().unwrap();
        assert_eq!(agent.default_identity().unwrap().actor, principal);
        let (view, journal) = store.activate(&principal, &session.id, &branch.id).unwrap();
        agent
            .load_history(view.history, Some(Arc::new(journal)))
            .unwrap();
        let execution = store
            .agent_binding(&principal, &session.id, &branch.id)
            .unwrap();
        agent
            .bind_execution_owner(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    format!(
                        "/d:{}/i:{}/p:{}/a:{}",
                        execution.domain_handle,
                        execution.identity_handle,
                        execution.project_handle,
                        execution.agent_handle,
                    ),
                    execution.session_id,
                    execution.branch_id,
                )
                .unwrap(),
            )
            .unwrap();
        let epoch = NonZeroU64::new(
            store
                .workspace_writer(&principal, None, &session.workspace_id)
                .unwrap()
                .writer_epoch,
        )
        .unwrap();
        let mut runtime = HostRuntime::new(
            principal.clone(),
            "local",
            RuntimeKey {
                id: NonZeroU64::new(9).unwrap(),
                generation: NonZeroU64::new(runtime_generation).unwrap(),
            },
            8,
            4,
        )
        .unwrap();
        let actor = runtime
            .bind_agent(
                &principal,
                aw_agent_core::runtime::SessionBinding::from_trusted_host(
                    session.id.clone(),
                    Some(epoch),
                )
                .unwrap(),
                None,
                EnvelopeSpec {
                    actor: principal.as_str().into(),
                    site: "local".into(),
                    revision: 1,
                    access: Access::ReadWrite,
                    network: Network::Deny,
                    process: false,
                    tty: false,
                    microphone: false,
                    speaker: false,
                    budget: Budget {
                        max_model_rounds: 8,
                        max_tool_calls: 128,
                        max_children: 2,
                        max_depth: 2,
                        max_output_bytes: 1024 * 1024,
                    },
                    grants,
                },
                "root",
            )
            .unwrap();
        runtime
            .record_state(&principal, actor, Some(epoch), ActorState::Running)
            .unwrap();
        let runtime = Arc::new(Mutex::new(runtime));
        let owner = Service::new(
            store.clone(),
            runtime.clone(),
            principal,
            actor,
            epoch,
            session.id,
            branch.id,
        )
        .unwrap();
        Fixture {
            store,
            owner,
            agent,
            calls,
            _runtime: runtime,
        }
    }
    fn input(owner: &Service, id: u64, turn: u64, payload: &str) -> ActorMessage {
        ActorMessage {
            id,
            source_sequence: id,
            from: owner.actor,
            to: owner.actor,
            kind: Kind::Input,
            turn: TurnTarget::Exact(turn),
            priority: 0,
            payload: payload.into(),
            content_type: aw_agent_kernel::message::ContentType::Text,
        }
    }

    #[test]
    fn process_maintenance_holds_both_admissions_and_one_shared_runtime() -> Result<()> {
        use aw_extensions::ProcessWorkOwner;

        let f = setup(None);
        let first = &f.owner;
        assert!(ProcessOwners::new(&[]).is_err());
        assert!(ProcessOwners::new(&[first, &first.clone()]).is_err());
        assert!(matches!(
            ProcessOwners::new(&[first, &setup(None).owner]),
            Err(Error::Denied("Process owners must share one live Store"))
        ));

        let (session, branch) = create_session(&f.store);
        let actor = &first.owner;
        let epoch = NonZeroU64::new(
            f.store
                .workspace_writer(actor, None, &session.workspace_id)?
                .writer_epoch,
        )
        .unwrap();
        let key = {
            let mut runtime = f._runtime.lock().unwrap();
            let spec = runtime
                .envelope(actor, first.actor, Some(first.epoch))?
                .spec()
                .clone();
            let binding = aw_agent_core::runtime::SessionBinding::from_trusted_host(
                session.id.clone(),
                Some(epoch),
            )?;
            let key = runtime.bind_agent(actor, binding, None, spec, "second")?;
            runtime.record_state(actor, key, Some(epoch), ActorState::Running)?;
            key
        };
        let second = Service::new(
            f.store.clone(),
            f._runtime.clone(),
            actor.clone(),
            key,
            epoch,
            session.id,
            branch.id,
        )?;
        let owners = ProcessOwners::new(&[first, &second])?;
        owners.with_idle_work(|| {
            assert!(first.state.try_lock().is_err());
            assert!(second.state.try_lock().is_err());
            assert!(f._runtime.try_lock().is_err());
            Ok(())
        })?;
        // Runtime-only custody: no admission flag or durable Input on either Service.
        second.controller.send(input(&second, 1, 1, "pending"), 1)?;
        assert!(matches!(
            owners.with_idle_work::<()>(|| panic!("second Actor still owns Input")),
            Err(Error::Conflict("Actor still owns Input or Hook custody"))
        ));
        Ok(())
    }

    #[tokio::test]
    async fn web_input_requires_its_original_driver_receipt_and_live_account() {
        let mut f = setup(None);
        let owner =
            Service::attach_for_agent(f.store.clone(), &f.owner.session, &f.owner.branch, &f.agent)
                .unwrap();
        let selected = f.agent.default_selection().unwrap();
        let digest = "a".repeat(64);
        let web = aw_store::WebInputRequest {
            request_id: "web-original",
            fingerprint: &digest,
            view_revision: 1,
        };
        let accepted = owner
            .submit_web_text(&f.agent, &selected, "first prompt", &web, Source::default())
            .unwrap();
        let input = accepted.input_id.as_deref().unwrap();
        assert_eq!(input, web.input_id(&owner.owner));
        assert!(accepted.turn_id.is_none());
        assert_eq!(
            owner.fact(input).unwrap().admission.turn_id,
            f.agent.next_turn_id()
        );
        assert!(owner.run_once(&mut f.agent, |_| Ok(())).await.is_err());
        assert!(owner
            .run_web_input(
                &mut f.agent,
                &selected,
                accepted.run_id + 1,
                Default::default(),
                |_| Ok(()),
            )
            .await
            .is_err());
        assert!(!owner.withdraw_unstarted_input("unrelated").unwrap());
        assert_eq!(
            owner.fact(input).unwrap().state,
            InputAdmissionState::Accepted
        );
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);

        let turn = owner
            .run_web_input(
                &mut f.agent,
                &selected,
                accepted.run_id,
                Default::default(),
                |_| Ok(()),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(turn.outcome, crate::conversation::Outcome::Completed);
        assert_eq!(turn.prompt, "first prompt");
        assert_eq!(
            owner.fact(input).unwrap().state,
            InputAdmissionState::Settled
        );
        let (settled, journaled) = f
            .store
            .web_result(&owner.owner, web.request_id, &digest)
            .unwrap()
            .unwrap();
        assert_eq!(settled.state, "settled");
        assert!(settled.native_run_id.is_some());
        assert_eq!(settled.turn_id, Some(turn.id));
        assert_eq!(journaled.unwrap().id, turn.id);
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);

        let cancelled = aw_store::WebInputRequest {
            request_id: "web-cancelled",
            fingerprint: &digest,
            view_revision: 2,
        };
        let accepted = owner
            .submit_web_text(
                &f.agent,
                &selected,
                "cancel before start",
                &cancelled,
                Source::default(),
            )
            .unwrap();
        let token = aw_agent_core::CancellationToken::new();
        token.cancel();
        assert!(matches!(
            owner
                .run_web_input(&mut f.agent, &selected, accepted.run_id, token, |_| Ok(()),)
                .await,
            Err(Error::Cancelled)
        ));
        let abandoned_id = accepted.input_id.as_deref().unwrap();
        let (mut view, journal) = f
            .store
            .activate(&owner.owner, &owner.session, &owner.branch)
            .unwrap();
        view.history.needs_reconciliation = true;
        f.agent
            .load_history(view.history, Some(Arc::new(journal)))
            .unwrap();
        assert!(owner
            .run_web_input(
                &mut f.agent,
                &selected,
                accepted.run_id,
                Default::default(),
                |_| Ok(())
            )
            .await
            .is_err());
        assert_eq!(
            owner.fact(abandoned_id).unwrap().state,
            InputAdmissionState::Rejected
        );
        assert!(!owner.withdraw_unstarted_input(abandoned_id).unwrap());
        assert!(f.agent.needs_reconciliation());
        f.agent
            .acknowledge_reconciliation("inspected fixture after cancelled admission")
            .await
            .unwrap();
        let replacement = owner
            .submit_bound_text_from(&f.agent, "native continuation", Source::new(Origin::Human))
            .unwrap();
        assert_eq!(
            replacement.admission.turn_id,
            owner.fact(abandoned_id).unwrap().admission.turn_id
        );
        assert!(
            replacement.admission.message_id
                > owner.fact(abandoned_id).unwrap().admission.message_id
        );
        assert!(owner
            .run_once(&mut f.agent, |_| Ok(()))
            .await
            .unwrap()
            .is_some());

        assert_eq!(
            f.agent.input_history().recall(
                f.agent.turns(),
                aw_agent_core::input_history::View::UserMessages,
                4
            ),
            ["native continuation"]
        );
        let next = aw_store::WebInputRequest {
            request_id: "web-revoked",
            fingerprint: &digest,
            view_revision: 2,
        };
        let revoked = owner
            .submit_web_text(
                &f.agent,
                &selected,
                "second prompt",
                &next,
                Source::default(),
            )
            .unwrap();
        let revoked_input = revoked.input_id.as_deref().unwrap();
        f.agent
            .provider_accounts()
            .revoke(&selected.identity().account_id)
            .unwrap();
        assert!(owner
            .run_web_input(
                &mut f.agent,
                &selected,
                revoked.run_id,
                Default::default(),
                |_| Ok(()),
            )
            .await
            .is_err());
        assert!(owner.withdraw_unstarted_input(revoked_input).unwrap());
        assert_eq!(
            owner.fact(revoked_input).unwrap().state,
            InputAdmissionState::Rejected
        );
        let (interrupted, journaled) = f
            .store
            .web_result(&owner.owner, next.request_id, &digest)
            .unwrap()
            .unwrap();
        assert_eq!(interrupted.state, "interrupted");
        assert!(interrupted.native_run_id.is_none());
        assert!(journaled.is_none());
        assert_eq!(f.calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn participant_control_rejects_after_private_source_release_is_revoked_before_provider() {
        let store = SessionStore::in_memory().unwrap();
        let alice = PrincipalId::new("local").unwrap();
        let bob = PrincipalId::new("internal:fixture:disclosure-bob").unwrap();

        let (source_session, source_branch) = store
            .create(
                &alice,
                "Private source",
                StoredSessionBinding {
                    working_directory: PathBuf::from("/tmp"),
                    tool_root: PathBuf::from("/tmp"),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let mut source = setup_bound(
            None,
            store.clone(),
            source_session.clone(),
            source_branch,
            21,
        );
        source
            .owner
            .submit(
                &source.agent,
                "private-source-input",
                input(&source.owner, 1, 1, "private source fact"),
            )
            .unwrap();
        source
            .owner
            .run_once(&mut source.agent, |_| Ok(()))
            .await
            .unwrap()
            .unwrap();
        let source_branch = store
            .branches(&alice, &source_session.id)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();

        let (target_session, target_branch) = store
            .create(
                &alice,
                "Shared target",
                StoredSessionBinding {
                    working_directory: PathBuf::from("/tmp"),
                    tool_root: PathBuf::from("/tmp"),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();

        let plan = store
            .context_prepare(
                &alice,
                aw_store::PrepareContext {
                    target: aw_store::TargetHead::from(&target_branch),
                    sources: vec![aw_store::SourceSelection {
                        session_id: source_session.id.clone(),
                        branch: source_branch.id.clone(),
                        head: None,
                        selection: aw_store::Selection::Standalone,
                    }],
                    kind: aw_store::PlanKind::Import,
                    focus: "vetted private source".into(),
                    max_input_bytes: 512 * 1024,
                    max_output_bytes: 32 * 1024,
                    timeout_seconds: 10,
                },
            )
            .unwrap();
        let artifact = store
            .context_manual(
                &alice,
                &plan.id,
                "private-source-artifact",
                "authorized source observation",
                None,
            )
            .unwrap();
        let applied = store
            .context_apply(
                &alice,
                aw_store::ApplyContext {
                    artifact_id: artifact.id,
                    target: aw_store::TargetHead::from(&target_branch),
                    mode: aw_store::ApplyMode::Append,
                    request_id: "private-source-apply".into(),
                    confirmed_disclosure: true,
                },
            )
            .unwrap();

        store
            .context_grant_read(
                &alice,
                &source_session.id,
                &bob,
                true,
                vec!["bob-disclosure-account".into()],
            )
            .unwrap();
        store
            .set_session_participation(
                &alice,
                &target_session.id,
                &bob,
                aw_store::SessionParticipationPermissions {
                    view: true,
                    control: true,
                    submit: false,
                    ..Default::default()
                },
            )
            .unwrap();

        let rev = store
            .agent_public_revision(&alice, &target_session.id, &applied.branch.id)
            .unwrap();
        store
            .set_agent_collaboration_access(
                &alice,
                &target_session.id,
                &applied.branch.id,
                &bob,
                aw_store::SessionParticipationPermissions {
                    view: true,
                    control: true,
                    ..Default::default()
                },
                rev,
            )
            .unwrap();
        let target = setup_bound(
            None,
            store.clone(),
            target_session.clone(),
            applied.branch,
            22,
        );
        let bob_calls = Arc::new(AtomicUsize::new(0));
        target
            .agent
            .register_provider_account(
                AccountDescriptor::personal(
                    "bob-disclosure-account",
                    bob.clone(),
                    "local",
                    ["model".into()],
                ),
                Arc::new(EchoProvider {
                    calls: bob_calls.clone(),
                    wait: None,
                }),
            )
            .unwrap();
        let selected = target
            .agent
            .provider_accounts()
            .select(&bob, "bob-disclosure-account", "model")
            .unwrap();

        // Prove the initial ACL/provider/context combination is actually
        // admitted, so a later denial cannot pass merely for missing ACL.
        target
            .owner
            .prepare_participant_control(&target.agent, &bob, &selected, 1, "safe-bob-control")
            .unwrap();
        store
            .context_grant_read(&alice, &source_session.id, &bob, false, vec![])
            .unwrap();

        assert!(
            target
                .owner
                .prepare_participant_control(
                    &target.agent,
                    &bob,
                    &selected,
                    1,
                    "unsafe-bob-control",
                )
                .is_err(),
            "cross-user Control must stop before provider dispatch when required source context is no longer disclosable"
        );
        assert_eq!(
            bob_calls.load(Ordering::SeqCst),
            0,
            "unsafe disclosure must reject before any Bob provider call"
        );
        assert!(store
            .authority_steer_fact(&alice, &target_session.id, "unsafe-bob-control")
            .is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn participant_control_segments_persist_across_steps_and_change_actor_on_later_steer() {
        exercise_participant_control(false, false).await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn participant_control_acl_revocation_preserves_paid_receipts_and_fences_next_effect() {
        exercise_participant_control(true, false).await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn participant_control_context_source_revocation_fences_rebuilt_projection() {
        exercise_participant_control(false, true).await;
    }

    #[cfg(unix)]
    async fn exercise_participant_control(revoke: bool, revoke_source: bool) {
        let temp = PrivateTemp::new();
        let store = SessionStore::open(&temp.0).unwrap();
        let alice = PrincipalId::new("local").unwrap();
        let (session, branch) = store
            .create(
                &alice,
                "Shared Control Agent",
                StoredSessionBinding {
                    working_directory: PathBuf::from("/tmp"),
                    tool_root: PathBuf::from("/tmp"),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let session_id = session.id.clone();
        let bob = PrincipalId::new("internal:fixture:control-bob").unwrap();
        let carol = PrincipalId::new("internal:fixture:control-carol").unwrap();
        let context_calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let mut source = setup_with_store(None, store.clone());
        source
            .owner
            .submit(
                &source.agent,
                "segment-source",
                input(&source.owner, 1, 1, "source evidence"),
            )
            .unwrap();
        source
            .owner
            .run_once(&mut source.agent, |_| Ok(()))
            .await
            .unwrap()
            .unwrap();
        let source_session = source.owner.session.clone();
        let source_branch = source.owner.branch.clone();
        for (participant, account) in [
            (&bob, "control-bob-account"),
            (&carol, "control-carol-account"),
        ] {
            store
                .context_grant_read(
                    &alice,
                    &source_session,
                    participant,
                    true,
                    vec![account.into()],
                )
                .unwrap();
        }
        let context_request = aw_store::PrepareContext {
            target: aw_store::TargetHead::from(&branch),
            sources: vec![aw_store::SourceSelection {
                session_id: source_session.clone(),
                branch: source_branch,
                head: None,
                selection: aw_store::Selection::Standalone,
            }],
            kind: aw_store::PlanKind::Import,
            focus: "Exact admitted context across participant changes".into(),
            max_input_bytes: 32 * 1024,
            max_output_bytes: 1024,
            timeout_seconds: 10,
        };
        let plan = store
            .context_prepare(&alice, context_request.clone())
            .unwrap();
        let mut artifacts = Vec::new();
        for (key, text) in [
            ("segment-a", "Alpha retained context."),
            ("segment-b", "Discarded original context."),
            ("segment-c", "Gamma retained context."),
        ] {
            artifacts.push(
                store
                    .context_manual(&alice, &plan.id, key, text, None)
                    .unwrap(),
            );
        }
        drop(source);

        let alice_calls = Arc::new(AtomicUsize::new(0));
        let alice_entered = Arc::new(tokio::sync::Notify::new());
        let alice_release = Arc::new(tokio::sync::Notify::new());
        let bob_calls = Arc::new(AtomicUsize::new(0));
        let bob_second_entered = Arc::new(tokio::sync::Notify::new());
        let bob_second_release = Arc::new(tokio::sync::Notify::new());
        let carol_calls = Arc::new(AtomicUsize::new(0));

        let mut f = setup_bound_with_components(
            None,
            store,
            session,
            branch,
            12,
            vec![aw_agent_kernel::envelope::ExactGrant {
                name: "phase_tool".into(),
                kind: aw_agent_kernel::capability::SourceKind::Host,
                source: "trusted-host".into(),
                source_epoch: 1,
                effect: aw_agent_kernel::capability::Effect::Read,
            }],
            (
                Some(Arc::new(AliceControlProvider {
                    seen: seen.clone(),
                    calls: alice_calls.clone(),
                    entered: alice_entered.clone(),
                    release: alice_release.clone(),
                })),
                Some(Arc::new(SelectedControlContext {
                    discarded_artifact: artifacts[1].id.clone(),
                    calls: context_calls.clone(),
                })),
            ),
        );
        for participant in [&bob, &carol] {
            let granted = f
                .store
                .set_session_participation(
                    &alice,
                    &session_id,
                    participant,
                    aw_store::SessionParticipationPermissions {
                        view: true,
                        control: true,
                        submit: false,
                        ..Default::default()
                    },
                )
                .unwrap();
            assert!(granted.permissions.control);
            assert!(
                !granted.permissions.submit,
                "Control must remain independent from Submit"
            );
            let rev = f
                .store
                .agent_public_revision(&alice, &session_id, &f.owner.branch)
                .unwrap();
            f.store
                .set_agent_collaboration_access(
                    &alice,
                    &session_id,
                    &f.owner.branch,
                    participant,
                    granted.permissions,
                    rev,
                )
                .unwrap();
        }

        let target = f
            .store
            .context_target(&alice, &session_id, &f.owner.branch)
            .unwrap();
        for (index, artifact) in [&artifacts[0], &artifacts[1], &artifacts[0], &artifacts[2]]
            .into_iter()
            .enumerate()
        {
            f.store
                .context_apply(
                    &alice,
                    aw_store::ApplyContext {
                        artifact_id: artifact.id.clone(),
                        target: target.clone(),
                        mode: aw_store::ApplyMode::NextPrompt,
                        request_id: format!("segment-pending-{index}"),
                        confirmed_disclosure: true,
                    },
                )
                .unwrap();
        }
        // Bob's separate future attachment is not part of Alice's admitted set.
        // Downgrade setup-only append to read; live Control remains separately required.
        f.store
            .grant(&alice, &session_id, &bob, Some(true))
            .unwrap();
        let bob_plan = f.store.context_prepare(
            &bob,
            aw_store::PrepareContext {
                target: target.clone(),
                ..context_request.clone()
            },
        );
        let bob_plan = bob_plan.unwrap();
        let future_artifact = f
            .store
            .context_manual(
                &bob,
                &bob_plan.id,
                "bob-future-context",
                "Future Bob context must remain pending.",
                None,
            )
            .unwrap();
        let future_pending = f
            .store
            .context_apply(
                &bob,
                aw_store::ApplyContext {
                    artifact_id: future_artifact.id.clone(),
                    target,
                    mode: aw_store::ApplyMode::NextPrompt,
                    request_id: "bob-future-pending".into(),
                    confirmed_disclosure: true,
                },
            )
            .unwrap()
            .pending_id
            .unwrap();
        f.store
            .grant(&alice, &session_id, &bob, Some(false))
            .unwrap();

        let phase_calls = Arc::new(AtomicUsize::new(0));
        let phase_actors = Arc::new(Mutex::new(Vec::new()));
        f.agent
            .register_host_tool(Arc::new(ParticipantPhaseTool {
                calls: phase_calls.clone(),
                actors: phase_actors.clone(),
            }))
            .unwrap();
        f.agent
            .permit_registered_host_tool(bob.clone(), "phase_tool")
            .unwrap();
        f.agent
            .permit_registered_host_tool(carol.clone(), "phase_tool")
            .unwrap();

        f.agent
            .register_provider_account(
                AccountDescriptor::personal(
                    "control-bob-account",
                    bob.clone(),
                    "local",
                    ["model".into()],
                ),
                Arc::new(BobControlProvider {
                    seen: seen.clone(),
                    calls: bob_calls.clone(),
                    second_entered: bob_second_entered.clone(),
                    second_release: bob_second_release.clone(),
                }),
            )
            .unwrap();
        f.agent
            .register_provider_account(
                AccountDescriptor::personal(
                    "control-carol-account",
                    carol.clone(),
                    "local",
                    ["model".into()],
                ),
                Arc::new(CarolControlProvider {
                    seen: seen.clone(),
                    calls: carol_calls.clone(),
                }),
            )
            .unwrap();

        let accounts = f.agent.provider_accounts();
        let bob_selected = accounts
            .select(&bob, "control-bob-account", "model")
            .unwrap();
        let carol_selected = accounts
            .select(&carol, "control-carol-account", "model")
            .unwrap();
        let live_control = f.owner.participant_control_authority(&f.agent).unwrap();
        let canonical_turn = format!(
            "{}/t:1",
            f.agent
                .execution_binding()
                .expect("shared Control fixture Agent binding")
                .canonical_ref()
        );
        let assert_context = || {
            assert_eq!(
                context_calls.load(Ordering::SeqCst),
                1,
                "initial Context selection runs once per Turn"
            );
            let mut admitted = None;
            for messages in seen.lock().unwrap().iter() {
                let projected = messages
                    .iter()
                    .filter(|message| {
                        artifacts
                            .iter()
                            .any(|artifact| message.content.contains(&artifact.id))
                    })
                    .map(|message| (message.id, message.content.clone()))
                    .collect::<Vec<_>>();
                assert_eq!(projected.len(), 3);
                match &admitted {
                    Some(expected) => assert_eq!(
                        &projected, expected,
                        "admitted wrappers and IDs survive authority rebuild"
                    ),
                    None => admitted = Some(projected.clone()),
                }
                for ((_, message), (artifact, prefix)) in projected.iter().zip([
                    (&artifacts[2], "Gamma"),
                    (&artifacts[0], "Alpha "),
                    (&artifacts[0], "Alpha r"),
                ]) {
                    assert!(message.contains(&artifact.id));
                    assert_eq!(message.split_once('\n').unwrap().1, prefix);
                }
                assert!(messages
                    .iter()
                    .all(|message| !message.content.contains(&artifacts[1].id)
                        && !message.content.contains(&future_artifact.id)));
            }
        };

        f.owner
            .submit(
                &f.agent,
                "shared-control-owner-input",
                input(&f.owner, 1, 1, "alice start"),
            )
            .unwrap();

        let store = f.store.clone();
        let owner = f.owner.clone();
        let running_owner = owner.clone();
        let mut agent = f.agent;
        let mut task =
            tokio::spawn(async move { running_owner.run_once(&mut agent, |_| Ok(())).await });

        tokio::time::timeout(Duration::from_secs(3), alice_entered.notified())
            .await
            .unwrap();
        assert_context();
        if !revoke {
            // Exercise the real Prepared -> Accepted boundary, not just a
            // stale preflight. No pending Runtime segment may be published
            // when the original Store acceptance rejects its generation.
            let request_id = "stale-prepared-bob-control";
            let stale = owner
                .prepare_participant_control_live(&live_control, &bob, &bob_selected, 1, request_id)
                .unwrap();
            let prepared = store
                .authority_steer_prepare(
                    &alice,
                    AuthoritySteerRequest {
                        request_id: request_id.into(),
                        session_id: session_id.clone(),
                        branch_id: owner.branch.clone(),
                        writer_epoch: owner.epoch.get(),
                        turn_id: 1,
                        canonical_target: canonical_turn.clone(),
                        participant: Some(stale.clone()),
                    },
                    "stale control",
                )
                .unwrap();
            let old = store.session_participation(&bob, &session_id).unwrap();
            let rev = store
                .agent_public_revision(&alice, &session_id, &owner.branch)
                .unwrap();
            store
                .set_agent_collaboration_access(
                    &alice,
                    &session_id,
                    &owner.branch,
                    &bob,
                    aw_store::SessionParticipationPermissions::VIEW_ONLY,
                    rev,
                )
                .unwrap();
            let rev = store
                .agent_public_revision(&alice, &session_id, &owner.branch)
                .unwrap();
            store
                .set_agent_collaboration_access(
                    &alice,
                    &session_id,
                    &owner.branch,
                    &bob,
                    old.permissions,
                    rev,
                )
                .unwrap();
            assert!(owner
                .controller
                .admit_committed_authority_update(
                    1,
                    aw_agent_core::AuthorityBoundaryKind::Steer,
                    request_id,
                    "stale control",
                    stale.authority_segment_evidence().unwrap(),
                    |segment| store.authority_steer_accept(&alice, &prepared, segment),
                )
                .is_err());
            let rejected = store
                .authority_steer_reject_prepared(
                    &alice,
                    &prepared,
                    "Agent access changed before acceptance",
                )
                .unwrap();
            assert_eq!(rejected.state, AuthoritySteerState::Rejected);
            assert_eq!(rejected.segment_ordinal, None);
            // The following valid Control must still take ordinal 2.
        }
        let bob_evidence = owner
            .prepare_participant_control_live(
                &live_control,
                &bob,
                &bob_selected,
                1,
                "bob-control-1",
            )
            .unwrap();
        let submit_bob = |boundary| {
            owner.submit_participant_control(
                bob_evidence.clone(),
                boundary,
                1,
                "bob-control-1",
                &canonical_turn,
                "bob steer",
            )
        };
        let bob_accepted = submit_bob(aw_agent_core::AuthorityBoundaryKind::Steer).unwrap();
        // The encrypted acceptance alone cannot establish which verb ran.
        assert!(matches!(
            submit_bob(aw_agent_core::AuthorityBoundaryKind::Interrupt),
            Err(Error::Conflict(_))
        ));
        assert_eq!(bob_accepted.state, AuthoritySteerState::Accepted);
        assert_eq!(bob_accepted.segment_ordinal, Some(2));
        assert_eq!(
            bob_accepted
                .request
                .participant
                .as_ref()
                .expect("Bob Control participant evidence")
                .actor,
            bob
        );
        if revoke_source {
            store
                .context_grant_read(&alice, &source_session, &bob, false, vec![])
                .unwrap();
            alice_release.notify_waiters();
            let result = tokio::time::timeout(Duration::from_secs(5), task)
                .await
                .unwrap()
                .unwrap();
            assert!(
                result.is_err()
                    || result.as_ref().is_ok_and(|turn| turn
                        .as_ref()
                        .is_some_and(|turn| turn.outcome != aw_agent_core::Outcome::Completed))
            );
            assert_eq!(alice_calls.load(Ordering::SeqCst), 1);
            assert_eq!(
                bob_calls.load(Ordering::SeqCst),
                0,
                "revoked selected-source authority refuses rebuilt provider dispatch"
            );
            assert_eq!(carol_calls.load(Ordering::SeqCst), 0);
            assert_eq!(phase_calls.load(Ordering::SeqCst), 0);
            assert_eq!(store.usage(&alice, &session_id).unwrap().model_calls, 1);
            assert_context();
            return;
        }
        alice_release.notify_waiters();

        tokio::select! {
            result = &mut task => panic!("original Turn stopped before Bob's second invocation: {result:?}"),
            ready = tokio::time::timeout(Duration::from_secs(3), bob_second_entered.notified()) => ready.unwrap(),
        }
        assert_eq!(
            phase_calls.load(Ordering::SeqCst),
            1,
            "Bob's first tool effect must factually settle before Carol redirects"
        );
        assert_eq!(
            phase_actors.lock().unwrap().as_slice(),
            std::slice::from_ref(&bob)
        );
        assert_context();
        assert_eq!(seen.lock().unwrap().len(), 3);

        if revoke {
            let rev = store
                .agent_public_revision(&alice, &session_id, &owner.branch)
                .unwrap();
            let old = store.session_participation(&bob, &session_id).unwrap();
            store
                .set_agent_collaboration_access(
                    &alice,
                    &session_id,
                    &owner.branch,
                    &bob,
                    aw_store::SessionParticipationPermissions::VIEW_ONLY,
                    rev,
                )
                .unwrap();
            assert_eq!(store.session_participation(&bob, &session_id).unwrap(), old);
            bob_second_release.notify_waiters();
            let result = tokio::time::timeout(Duration::from_secs(10), task)
                .await
                .unwrap()
                .unwrap();
            // The original paid second invocation must be recorded even
            // though its proposed next Tool cannot start.
            let paid = store.usage(&bob, &session_id).unwrap();
            assert_eq!(paid.model_calls, 2);
            assert_eq!(paid.input_tokens, Some(7));
            assert_eq!(paid.output_tokens, Some(2));
            let turn = store
                .read_branch_view(&alice, &session_id, &owner.branch)
                .unwrap_or_else(|error| {
                    panic!("factual Turn unavailable: {error}; dispatch result: {result:?}")
                })
                .history
                .turns
                .into_iter()
                .last()
                .expect("factual settled Turn");
            assert_ne!(turn.outcome, aw_agent_core::Outcome::Completed);
            assert_eq!(turn.invocations.len(), 3);
            assert_eq!(turn.invocations[2].identity.actor, bob);
            assert!(turn.invocations[2].meta.is_some());
            assert_eq!(bob_calls.load(Ordering::SeqCst), 2);
            assert_eq!(phase_calls.load(Ordering::SeqCst), 1);
            assert_eq!(carol_calls.load(Ordering::SeqCst), 0);
            assert!(!turn.tool_records.iter().any(|record| {
                record.call.id == "bob-superseded-tool"
                    && record.status == aw_agent_core::ToolStatus::Succeeded
            }));
            // Runtime/receipt may conservatively report a failure, but
            // never pretend the paid effect did not happen.
            if let Ok(Some(actual)) = result {
                assert_eq!(actual.id, turn.id);
            }
            return;
        }

        let stale = owner
            .prepare_participant_control_live(
                &live_control,
                &carol,
                &carol_selected,
                1,
                "stale-carol-control",
            )
            .unwrap();
        let old = store.session_participation(&carol, &session_id).unwrap();
        let rev = store
            .agent_public_revision(&alice, &session_id, &owner.branch)
            .unwrap();
        store
            .set_agent_collaboration_access(
                &alice,
                &session_id,
                &owner.branch,
                &carol,
                aw_store::SessionParticipationPermissions::VIEW_ONLY,
                rev,
            )
            .unwrap();
        let rev = store
            .agent_public_revision(&alice, &session_id, &owner.branch)
            .unwrap();
        store
            .set_agent_collaboration_access(
                &alice,
                &session_id,
                &owner.branch,
                &carol,
                old.permissions,
                rev,
            )
            .unwrap();
        assert_eq!(
            store.session_participation(&carol, &session_id).unwrap(),
            old
        );
        assert!(owner
            .submit_participant_control(
                stale,
                aw_agent_core::AuthorityBoundaryKind::Steer,
                1,
                "stale-carol-control",
                &canonical_turn,
                "stale control",
            )
            .is_err());
        assert!(store
            .authority_steer_fact(&alice, &session_id, "stale-carol-control")
            .is_err());
        let carol_evidence = owner
            .prepare_participant_control_live(
                &live_control,
                &carol,
                &carol_selected,
                1,
                "carol-control-1",
            )
            .unwrap();
        let carol_accepted = owner
            .submit_participant_control(
                carol_evidence,
                aw_agent_core::AuthorityBoundaryKind::Steer,
                1,
                "carol-control-1",
                &canonical_turn,
                "carol steer",
            )
            .unwrap();
        assert_eq!(carol_accepted.state, AuthoritySteerState::Accepted);
        assert_eq!(carol_accepted.segment_ordinal, Some(3));
        assert_eq!(
            carol_accepted
                .request
                .participant
                .as_ref()
                .expect("Carol Control participant evidence")
                .actor,
            carol
        );
        bob_second_release.notify_waiters();

        let turn = tokio::time::timeout(Duration::from_secs(5), task)
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(turn.outcome, aw_agent_core::Outcome::Completed);
        assert_eq!(turn.answer, "carol final");
        assert_eq!(alice_calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            bob_calls.load(Ordering::SeqCst),
            2,
            "Bob AuthoritySegment must persist across tool receipt into the next model Step"
        );
        assert_eq!(carol_calls.load(Ordering::SeqCst), 1);
        assert_context();
        assert_eq!(seen.lock().unwrap().len(), 4);
        // Pending inspection itself requires append; grant it only after settlement.
        store.grant(&alice, &session_id, &bob, Some(true)).unwrap();
        assert_eq!(
            store
                .context_pending(&bob, &session_id, &owner.branch)
                .unwrap(),
            vec![(future_pending, future_artifact.id.clone())]
        );
        store.grant(&alice, &session_id, &bob, Some(false)).unwrap();
        assert!(store
            .context_pending(&alice, &session_id, &owner.branch)
            .unwrap()
            .is_empty());
        let readback = store
            .context_prepare(
                &alice,
                aw_store::PrepareContext {
                    target: store
                        .context_target(&alice, &session_id, &owner.branch)
                        .unwrap(),
                    sources: vec![aw_store::SourceSelection {
                        session_id: session_id.clone(),
                        branch: owner.branch.clone(),
                        head: None,
                        selection: aw_store::Selection::Standalone,
                    }],
                    ..context_request
                },
            )
            .unwrap();
        let projection = &readback
            .evidence
            .iter()
            .find(|item| item.content["prompt"] == "alice start")
            .unwrap()
            .content["one_prompt_context"];
        let selected = projection.as_array().unwrap();
        assert_eq!(selected.len(), 3);
        for (index, artifact) in [&artifacts[2], &artifacts[0], &artifacts[0]]
            .into_iter()
            .enumerate()
        {
            assert_eq!(selected[index]["artifact_id"], artifact.id);
            assert_eq!(selected[index]["prefix_bytes"], 5 + index);
            assert_eq!(selected[index]["text"], &artifact.text[..5 + index]);
        }
        assert_eq!(
            phase_calls.load(Ordering::SeqCst),
            1,
            "Alice and Bob's superseded unstarted proposals must never execute"
        );

        let actors = turn
            .invocations
            .iter()
            .map(|invocation| invocation.identity.actor.clone())
            .collect::<Vec<_>>();
        assert_eq!(
            actors,
            vec![alice.clone(), bob.clone(), bob.clone(), carol.clone()]
        );
        assert!(turn.tool_records.iter().any(|record| {
            record.call.id == "bob-factual-tool"
                && record.status == aw_agent_core::ToolStatus::Succeeded
        }));
        assert!(turn.tool_records.iter().any(|record| {
            record.call.id == "alice-superseded-tool"
                && record.status == aw_agent_core::ToolStatus::Denied
        }));
        assert!(turn.tool_records.iter().any(|record| {
            record.call.id == "bob-superseded-tool"
                && record.status == aw_agent_core::ToolStatus::Denied
        }));

        let bob_applied = store
            .authority_steer_fact(&alice, &session_id, "bob-control-1")
            .unwrap();
        let carol_applied = store
            .authority_steer_fact(&alice, &session_id, "carol-control-1")
            .unwrap();
        assert_eq!(bob_applied.state, AuthoritySteerState::Applied);
        assert_eq!(
            submit_bob(aw_agent_core::AuthorityBoundaryKind::Steer).unwrap(),
            bob_applied
        );
        assert!(matches!(
            submit_bob(aw_agent_core::AuthorityBoundaryKind::Interrupt),
            Err(Error::Denied(_))
        ));
        assert_eq!(carol_applied.state, AuthoritySteerState::Applied);
        assert_eq!(bob_applied.segment_ordinal, Some(2));
        assert_eq!(carol_applied.segment_ordinal, Some(3));
    }

    #[tokio::test]
    async fn shared_session_submit_keeps_one_agent_branch_and_uses_participant_provider_authority()
    {
        let store = SessionStore::in_memory().unwrap();
        let alice = PrincipalId::new("local").unwrap();
        let (session, branch) = store
            .create(
                &alice,
                "Shared Agent",
                StoredSessionBinding {
                    working_directory: PathBuf::from("/tmp"),
                    tool_root: PathBuf::from("/tmp"),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let session_id = session.id.clone();
        let branch_id = branch.id.clone();
        let mut f = setup_bound_with_tools(
            None,
            store,
            session,
            branch,
            2,
            vec![aw_agent_kernel::envelope::ExactGrant {
                name: "owner_only".into(),
                kind: aw_agent_kernel::capability::SourceKind::Host,
                source: "trusted-host".into(),
                source_epoch: 1,
                effect: aw_agent_kernel::capability::Effect::Read,
            }],
            None,
        );
        let canonical_before = f
            .agent
            .execution_binding()
            .unwrap()
            .canonical_ref()
            .to_owned();

        f.owner
            .submit_bound_text(&f.agent, "alice public turn")
            .unwrap();
        let alice_turn = f
            .owner
            .run_once(&mut f.agent, |_| Ok(()))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(alice_turn.id, 1);
        assert_eq!(alice_turn.answer, "exact Agent reply");
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);

        f.agent.register_host_tool(Arc::new(OwnerOnlyTool)).unwrap();
        assert!(f.agent.permitted_tool_binding(&alice, "owner_only").is_ok());

        let bob = PrincipalId::new("internal:fixture:shared-bob").unwrap();
        let grant = f
            .store
            .set_session_participation(
                &alice,
                &session_id,
                &bob,
                aw_store::SessionParticipationPermissions {
                    view: true,
                    submit: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(!grant.owner);
        assert!(grant.permissions.view && grant.permissions.submit);
        assert!(!grant.permissions.control);

        let shared = f.store.session(&bob, &session_id).unwrap();
        assert_eq!(
            shared.owner, alice,
            "sharing must not change the Session resource owner"
        );
        // Legacy Session participation is backing authority, not a
        // live grant to the authoritative Agent ACL.
        assert!(f
            .store
            .agent_binding(&bob, &session_id, &branch_id)
            .is_err());
        let rev = f
            .store
            .agent_public_revision(&alice, &session_id, &branch_id)
            .unwrap();
        f.store
            .set_agent_collaboration_access(
                &alice,
                &session_id,
                &branch_id,
                &bob,
                aw_store::SessionParticipationPermissions {
                    view: true,
                    submit: true,
                    ..Default::default()
                },
                rev,
            )
            .unwrap();
        let bob_binding = f
            .store
            .agent_binding(&bob, &session_id, &branch_id)
            .unwrap();
        assert_eq!(
            format!(
                "/d:{}/i:{}/p:{}/a:{}",
                bob_binding.domain_handle,
                bob_binding.identity_handle,
                bob_binding.project_handle,
                bob_binding.agent_handle
            ),
            canonical_before,
            "participant sees the same resource-owned Agent identity"
        );

        let bob_calls = Arc::new(AtomicUsize::new(0));
        let saw_owner_history = Arc::new(std::sync::atomic::AtomicBool::new(false));
        f.agent
            .register_provider_account(
                AccountDescriptor::personal("bob-account", bob.clone(), "local", ["model".into()]),
                Arc::new(SharedParticipantProvider {
                    calls: bob_calls.clone(),
                    saw_owner_history: saw_owner_history.clone(),
                }),
            )
            .unwrap();
        let selected = f
            .agent
            .provider_accounts()
            .select(&bob, "bob-account", "model")
            .unwrap();
        assert!(f.agent.permitted_tool_binding(&bob, "owner_only").is_err());

        let accepted = f
            .owner
            .submit_participant_text(&f.agent, &bob, &selected, "bob shared turn")
            .unwrap();
        assert_eq!(accepted.state, InputAdmissionState::Accepted);
        let participant = accepted
            .admission
            .participant
            .as_ref()
            .expect("shared Input must persist participant authority");
        assert_eq!(participant.actor, bob);
        assert_eq!(participant.identity, *selected.identity());
        assert_eq!(participant.membership_epoch, grant.membership_epoch);
        assert_eq!(participant.audience_epoch, grant.audience_epoch);
        assert!(participant
            .disclosure_projection_ref
            .starts_with("full-session:"));

        let stopped = aw_agent_core::CancellationToken::new();
        stopped.cancel();
        assert!(matches!(
            f.owner
                .run_once_with_cancel(&mut f.agent, stopped, |_| Ok(()))
                .await,
            Err(Error::Cancelled)
        ));
        assert_eq!(
            f.owner.fact(&accepted.admission.request_id).unwrap(),
            accepted
        );
        assert_eq!(bob_calls.load(Ordering::SeqCst), 0);

        let bob_turn = f
            .owner
            .run_once_with_cancel(
                &mut f.agent,
                aw_agent_core::CancellationToken::new(),
                |_| Ok(()),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(bob_turn.id, 2);
        assert_eq!(bob_turn.prompt, "bob shared turn");
        assert_eq!(
            bob_turn.outcome,
            crate::conversation::Outcome::Completed,
            "participant Turn error={:?} owner_calls={} bob_calls={}",
            bob_turn.error,
            f.calls.load(Ordering::SeqCst),
            bob_calls.load(Ordering::SeqCst),
        );
        assert_eq!(
            bob_turn.answer,
            "bob shared answer",
            "participant Turn error={:?} owner_calls={} bob_calls={}",
            bob_turn.error,
            f.calls.load(Ordering::SeqCst),
            bob_calls.load(Ordering::SeqCst),
        );
        assert_eq!(
            f.calls.load(Ordering::SeqCst),
            1,
            "Bob's Turn must not fall back to Alice's provider/payer"
        );
        assert_eq!(bob_calls.load(Ordering::SeqCst), 1);
        assert!(saw_owner_history.load(Ordering::SeqCst));

        assert_eq!(
            f.agent.execution_binding().unwrap().canonical_ref(),
            canonical_before,
            "participant Submit must not rebind the Agent"
        );
        let branches = f.store.branches(&bob, &session_id).unwrap();
        assert_eq!(branches.len(), 1);
        assert_eq!(branches[0].id, branch_id);
        assert!(branches[0].active_run.is_none());
        let history = f
            .store
            .open(&bob, &session_id, &branch_id)
            .unwrap()
            .view()
            .unwrap()
            .history;
        assert_eq!(history.turns.len(), 2);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn aw_p6_9b2b_child_notify_uses_original_runtime_and_persistent_private_receipts() {
        let temp = PrivateTemp::new();
        let f = setup_with_store(None, SessionStore::open(&temp.0).unwrap());
        let (child_session, _) = f
            .store
            .create(
                &f.owner.owner,
                "real child Session",
                StoredSessionBinding {
                    working_directory: PathBuf::from("/tmp"),
                    tool_root: PathBuf::from("/tmp"),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let child = {
            let mut rt = f._runtime.lock().unwrap();
            let key = rt
                .bind_child_agent(
                    &f.owner.owner,
                    f.owner.actor,
                    Some(f.owner.epoch),
                    aw_agent_core::runtime::SessionBinding::from_trusted_host(
                        child_session.id,
                        Some(f.owner.epoch),
                    )
                    .unwrap(),
                    EnvelopeSpec {
                        actor: "local".into(),
                        site: "local".into(),
                        revision: 2,
                        access: Access::ReadOnly,
                        network: Network::Deny,
                        process: false,
                        tty: false,
                        microphone: false,
                        speaker: false,
                        budget: Budget {
                            max_model_rounds: 4,
                            max_tool_calls: 8,
                            max_children: 0,
                            max_depth: 1,
                            max_output_bytes: 32768,
                        },
                        grants: vec![],
                    },
                    "notice-child",
                )
                .unwrap();
            rt.record_state(
                &f.owner.owner,
                key,
                Some(f.owner.epoch),
                ActorState::Running,
            )
            .unwrap();
            key
        };
        // A terminal child can still emit exactly its data-only final notice.
        f._runtime
            .lock()
            .unwrap()
            .record_state(
                &f.owner.owner,
                child,
                Some(f.owner.epoch),
                ActorState::Settled,
            )
            .unwrap();
        let msg = ActorMessage {
            from: child,
            to: f.owner.actor,
            id: 1,
            source_sequence: 1,
            kind: Kind::Notify,
            turn: TurnTarget::Auto,
            priority: 0,
            payload: "terminal child data-only secret".into(),
            content_type: aw_agent_kernel::message::ContentType::Text,
        };
        let notice = f
            .owner
            .record_notice("child_notice_1", msg.clone())
            .unwrap();
        assert_eq!(notice.state, ActorNoticeState::Accepted);
        assert_eq!(
            f.calls.load(Ordering::SeqCst),
            0,
            "Notify does not execute Agent/model"
        );
        assert!(
            matches!(f.owner.operate_bound(ActorOperation::ListNotices).unwrap(),
            ActorOperationResult::Notices { facts } if facts.len()==1 && facts[0].state==ActorNoticeState::Accepted)
        );
        let public = serde_json::to_string(
            &f.owner
                .operate_bound(ActorOperation::QueryNotice {
                    request_id: "child_notice_1".into(),
                })
                .unwrap(),
        )
        .unwrap();
        for secret in [
            "terminal child",
            "sec_",
            "payload_sha256",
            "payload_ref",
            "process_id",
            "store_generation",
        ] {
            assert!(!public.contains(secret), "Notify view leaked {secret}");
        }
        assert_eq!(
            f.owner.poll_notice_inbox().unwrap().unwrap().request_id,
            "child_notice_1"
        );
        assert!(f.owner.poll_notice_inbox().unwrap().is_none());
        assert_eq!(
            f.owner.notice_private("child_notice_1").unwrap().as_str(),
            msg.payload
        );
        assert!(f
            .owner
            .record_notice("child_notice_1", msg.clone())
            .is_err());
        assert!(f
            .owner
            .record_notice(
                "self_notice",
                ActorMessage {
                    from: f.owner.actor,
                    ..msg.clone()
                }
            )
            .is_err());
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);
        let ack = f
            .owner
            .operate(ActorOperation::AckNotice {
                request_id: "child_notice_1".into(),
                revision: notice.revision,
            })
            .unwrap();
        assert!(
            matches!(ack, ActorOperationResult::Notice { fact } if fact.state==ActorNoticeState::Read)
        );
        assert!(f.owner.notice_private("child_notice_1").is_err());
        assert_eq!(f.owner.reclaim_retired_custody(16).unwrap().unlinked, 0);
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn aw_p6_9b2b_wrong_sender_cannot_forge_accepted_notify_and_requires_inspection() {
        let temp = PrivateTemp::new();
        let f = setup_with_store(None, SessionStore::open(&temp.0).unwrap());
        let forged = ActorMessage {
            id: 1,
            source_sequence: 1,
            from: ActorKey {
                runtime: f.owner.actor.runtime,
                id: NonZeroU64::new(99).unwrap(),
                generation: NonZeroU64::new(1).unwrap(),
            },
            to: f.owner.actor,
            kind: Kind::Notify,
            turn: TurnTarget::Auto,
            priority: 0,
            payload: "forged final child event".into(),
            content_type: aw_agent_kernel::message::ContentType::Text,
        };
        assert!(f.owner.record_notice("forged_notice", forged).is_err());
        let stored = f.owner.notice_fact("forged_notice").unwrap();
        assert_eq!(stored.state, ActorNoticeState::Unknown);
        assert!(f.owner.notice_private("forged_notice").is_err());
        assert!(f.owner.poll_notice_inbox().is_err());
        assert!(f
            .owner
            .record_notice(
                "later_notice",
                ActorMessage {
                    id: 2,
                    source_sequence: 2,
                    from: f.owner.actor,
                    to: f.owner.actor,
                    kind: Kind::Notify,
                    turn: TurnTarget::Auto,
                    priority: 0,
                    payload: "not child".into(),
                    content_type: aw_agent_kernel::message::ContentType::Text,
                }
            )
            .is_err());
        assert!(matches!(f.owner.operate(ActorOperation::InspectNotice {
            request_id: "forged_notice".into(), note: "stale nonexistent Actor refused by Runtime".into(),
        }).unwrap(), ActorOperationResult::Notice { fact } if fact.state==ActorNoticeState::Inspected));
        assert!(f.owner.notice_private("forged_notice").is_err());
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn exact_sqlite_accepted_input_drives_one_original_agent_turn_and_receipt() {
        let mut f = setup(None);
        let accepted = f
            .owner
            .submit(&f.agent, "req_1", input(&f.owner, 1, 1, "hello"))
            .unwrap();
        assert_eq!(accepted.state, InputAdmissionState::Accepted);
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            f.owner.fact("req_1").unwrap().state,
            InputAdmissionState::Accepted
        );
        assert!(f
            .owner
            .submit(&f.agent, "req_1", input(&f.owner, 1, 1, "hello"))
            .is_err());
        let reference = f
            .agent
            .execution_binding()
            .unwrap()
            .canonical_ref()
            .to_owned();
        let set_admission = |state| {
            let actor = &f.owner.owner;
            let rev = f.store.agent_get(actor, &reference).unwrap().rev;
            f.store
                .host_agent_admission(actor, &reference, &reference, state, Some(rev))
                .unwrap()
        };
        let held = set_admission(aw_store::AgentAdmission::Held);
        assert!(matches!(
            f.owner.run_once(&mut f.agent, |_| Ok(())).await,
            Err(Error::Denied("Agent admission is held"))
        ));
        assert_eq!(f.owner.fact("req_1").unwrap(), accepted);
        assert_eq!(f.store.agent_get(&f.owner.owner, &reference).unwrap(), held);
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);
        set_admission(aw_store::AgentAdmission::Open);
        // Explicit drive of the same accepted Runtime message; no second submit.
        let turn = f
            .owner
            .run_once(&mut f.agent, |_| Ok(()))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(turn.answer, "exact Agent reply");
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            f.owner.fact("req_1").unwrap().state,
            InputAdmissionState::Settled
        );
        assert!(!f.owner.fact("req_1").unwrap().state.needs_inspection());
        assert!(f
            .owner
            .submit(&f.agent, "req_1", input(&f.owner, 2, 2, "second"))
            .is_err());
        let accepted = f
            .owner
            .submit(&f.agent, "req_2", input(&f.owner, 2, 2, "second"))
            .unwrap();
        assert_eq!(accepted.state, InputAdmissionState::Accepted);
        let second = f
            .owner
            .run_once(&mut f.agent, |_| Ok(()))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(second.id, 2);
        assert_eq!(f.calls.load(Ordering::SeqCst), 2);
        assert_eq!(
            f.owner.fact("req_2").unwrap().state,
            InputAdmissionState::Settled
        );
    }
    #[tokio::test]
    async fn cancelled_owner_future_retains_dispatching_fact_and_never_replays() {
        let notify = Arc::new(tokio::sync::Notify::new());
        let mut f = setup(Some(notify.clone()));
        f.owner
            .submit(&f.agent, "paid_1", input(&f.owner, 1, 1, "billable"))
            .unwrap();
        let owner = &f.owner;
        let running = owner.run_once(&mut f.agent, |_| Ok(()));
        let result = tokio::time::timeout(Duration::from_secs(3), async {
            tokio::pin!(running);
            tokio::select! {
                r=&mut running=>Some(r),
                _=notify.notified()=>None,
            }
        })
        .await
        .expect("fixture provider must enter the paid dispatch");
        assert!(result.is_none());
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            f.owner.fact("paid_1").unwrap().state,
            InputAdmissionState::Dispatching
        );
        assert!(f
            .owner
            .submit(&f.agent, "paid_2", input(&f.owner, 2, 1, "retry"))
            .is_err());
        assert!(f.owner.run_once(&mut f.agent, |_| Ok(())).await.is_err());
        // Inspection is an explicit durable *disposition*, not a replayed Turn,
        // and does not erase independent incomplete provider/OS hazard.
        let fact = f
            .store
            .actor_input_inspect(
                &f.owner.owner,
                &f.owner.session,
                "paid_1",
                f.owner.epoch.get(),
                "manual review: do not replay",
            )
            .unwrap();
        assert_eq!(fact.state, InputAdmissionState::Inspected);
        assert_eq!(f.owner.fact("paid_1").unwrap(), fact);
        for check in [
            f.owner.preflight_bound_input(&f.agent),
            f.owner.preflight_bound_text(&f.agent, "new prompt"),
        ] {
            assert!(matches!(check, Err(Error::Conflict(RESTART_REQUIRED))));
        }
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);
        assert!(f.owner.run_once(&mut f.agent, |_| Ok(())).await.is_err());
    }
    #[tokio::test]
    async fn pending_actor_payload_tampering_is_caught_before_model_and_poisoned() {
        let mut f = setup(None);
        f.owner
            .submit(
                &f.agent,
                "tamper_1",
                input(&f.owner, 1, 1, "immutable original text"),
            )
            .unwrap();
        // A separate privileged control can edit a volatile *pending*
        // Message, but cannot rewrite the already durable SHA/identity.
        f.owner
            .controller
            .update_pending(f.owner.actor, 1, "mutated pending text".into(), 0, 1)
            .unwrap();
        assert!(f.owner.run_once(&mut f.agent, |_| Ok(())).await.is_err());
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            f.owner.fact("tamper_1").unwrap().state,
            InputAdmissionState::Accepted
        );
        assert!(f
            .owner
            .submit(
                &f.agent,
                "tamper_2",
                input(&f.owner, 2, 1, "attempt replay")
            )
            .is_err());
        assert_eq!(
            f.owner.hook_custody().unwrap(),
            aw_agent_core::runtime::HookCustody::default()
        );
        assert!(matches!(
            f.owner.wait_turn_quiescent().await,
            Err(Error::Conflict(
                "Agent Turn owner requires inspection before close"
            ))
        ));
        f.store
            .actor_input_inspect(
                &f.owner.owner,
                &f.owner.session,
                "tamper_1",
                f.owner.epoch.get(),
                "verified: volatile payload changed; nothing may replay",
            )
            .unwrap();
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn immutable_controls_cancel_only_current_turn_without_replaying_provider() {
        let entered = Arc::new(tokio::sync::Notify::new());
        let mut f = setup(Some(entered.clone()));
        f.owner
            .submit(
                &f.agent,
                "paid_ctrl_1",
                input(&f.owner, 1, 1, "long-running attempt"),
            )
            .unwrap();
        let owner = &f.owner;
        let action = async {
            entered.notified().await;
            let frozen = owner
                .control("freeze_2", ActorControlAction::FreezeTurn, 2)
                .unwrap();
            assert_eq!(frozen.state, ActorControlState::Applied);
            assert_eq!(frozen.admission.turn_id, 1);
            assert!(owner
                .control("duplicate", ActorControlAction::FreezeTurn, 2)
                .is_err());
            assert!(owner
                .control("too-old", ActorControlAction::ResumeTurn, 1)
                .is_err());
            let resumed = owner
                .control("resume_3", ActorControlAction::ResumeTurn, 3)
                .unwrap();
            assert_eq!(resumed.state, ActorControlState::Applied);
            let cancelled = owner
                .control("cancel_4", ActorControlAction::CancelTurn, 4)
                .unwrap();
            assert_eq!(cancelled.state, ActorControlState::Applied);
            assert!(owner
                .control("cancel_4", ActorControlAction::CancelTurn, 5)
                .is_err());
            let rows = owner.controls().unwrap();
            assert_eq!(rows.len(), 3);
            assert_eq!(rows[0].admission.request_id, "cancel_4");
            assert_eq!(rows[1].admission.request_id, "freeze_2");
            assert_eq!(rows[2].admission.request_id, "resume_3");
            let controls = owner.operate_bound(ActorOperation::ListControls).unwrap();
            let public = serde_json::to_value(&controls).unwrap();
            assert_eq!(public, public_operation(controls));
            assert_eq!(
                public["facts"][0],
                serde_json::json!({
                    "request_id":"cancel_4", "action":"cancel_turn", "turn_id":1,
                    "state":"applied", "note":cancelled.note,
                })
            );
            assert!(rows
                .iter()
                .all(|fact| fact.state == ActorControlState::Applied));
            assert_eq!(
                owner.control_fact("freeze_2").unwrap().state,
                ActorControlState::Applied
            );
            assert!(owner
                .inspect_control("freeze_2", "should never overwrite Applied")
                .is_err());
        };
        let (completed, ()) = tokio::time::timeout(Duration::from_secs(3), async {
            tokio::join!(owner.run_once(&mut f.agent, |_| Ok(())), action)
        })
        .await
        .unwrap();
        let turn = completed.unwrap().unwrap();
        assert_eq!(turn.outcome, aw_agent_core::Outcome::Cancelled);
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            f.owner.fact("paid_ctrl_1").unwrap().state,
            InputAdmissionState::Settled
        );
        assert!(f
            .owner
            .control("frozen_5", ActorControlAction::FreezeActor, 5)
            .is_err());
        assert!(
            f.owner
                .run_once(&mut f.agent, |_| Ok(()))
                .await
                .unwrap()
                .is_none(),
            "completed cancellation never restarts a paid provider"
        );
        // Request IDs are unique across Input and Control classes, not
        // merely within their own tables/stages.
        let current = f.store.session(&f.owner.owner, &f.owner.session).unwrap();
        let branch = f
            .store
            .branches(&f.owner.owner, &f.owner.session)
            .unwrap()
            .into_iter()
            .find(|b| b.id == f.owner.branch)
            .unwrap();
        let forged = ActorInputAdmission {
            request_id: "cancel_4".into(),
            session_id: current.id,
            branch_id: branch.id,
            branch_head: branch.head,
            branch_revision: branch.revision,
            writer_epoch: f.owner.epoch.get(),
            turn_id: current.next_turn,
            sender: label(f.owner.actor),
            target: label(f.owner.actor),
            message_id: 5,
            payload_sha256: "f".repeat(64),
            priority: 0,
            participant: None,
        };
        assert!(matches!(
            f.store.actor_input_prepare(&f.owner.owner,forged),
            Err(Error::Conflict(text)) if text.contains("request ID already used")
        ));
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);
    }
    #[tokio::test]
    async fn strict_typed_operations_never_turn_query_into_control_or_replay() {
        assert!(serde_json::from_value::<ActorOperation>(serde_json::json!({
            "op":"control","request_id":"ctrl2","message_id":2,
            "action":"cancel_turn","admin":true
        }))
        .is_err());
        assert!(serde_json::from_value::<ActorOperation>(serde_json::json!({
            "op":"process_write","pid":1,"shell":"bash"
        }))
        .is_err());
        assert!(serde_json::from_value::<ActorOperation>(serde_json::json!({
            "op":"control","request_id":"ctrl2","message_id":2,
            "action":"cancel_subtree"
        }))
        .is_err());
        let mut f = setup(None);
        assert!(f
            .owner
            .operate(ActorOperation::QueryControl {
                request_id: "missing".into()
            })
            .is_err());
        f.owner
            .submit(&f.agent, "op1", input(&f.owner, 1, 1, "once"))
            .unwrap();
        let query = f
            .owner
            .operate(ActorOperation::QueryInput {
                request_id: "op1".into(),
            })
            .unwrap();
        assert!(matches!(query,ActorOperationResult::Input{ref fact}
            if fact.state==InputAdmissionState::Accepted));
        assert!(
            matches!(f.owner.operate(ActorOperation::ListControls).unwrap(),
            ActorOperationResult::Controls{facts} if facts.is_empty())
        );
        assert!(
            f.owner
                .operate(ActorOperation::Control {
                    request_id: "early_ctrl".into(),
                    message_id: 2,
                    action: ActorControlAction::CancelTurn
                })
                .is_err(),
            "cannot send an Actor Control before a real active Turn"
        );
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);
        assert!(f
            .owner
            .run_once(&mut f.agent, |_| Ok(()))
            .await
            .unwrap()
            .is_some());
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);
        let query = f
            .owner
            .operate(ActorOperation::QueryInput {
                request_id: "op1".into(),
            })
            .unwrap();
        assert!(matches!(query,ActorOperationResult::Input{ref fact}
            if fact.state==InputAdmissionState::Settled));
        assert!(f
            .owner
            .operate(ActorOperation::Control {
                request_id: "late_ctrl".into(),
                message_id: 2,
                action: ActorControlAction::CancelTurn
            })
            .is_err());
        let public = serde_json::to_value(&query).unwrap();
        assert_eq!(
            public,
            serde_json::json!({
                "kind":"input", "request_id":"op1", "turn_id":1,
                "state":"settled", "note":f.owner.fact("op1").unwrap().note,
            })
        );
        let request = serde_json::json!({"op":"query_input","request_id":"op1"});
        assert!(ActorMetadata::disposition(&request).is_err());
        assert_eq!(
            ActorMetadata::query(&request)
                .unwrap()
                .apply(&f.owner)
                .unwrap(),
            public
        );
    }

    #[cfg(unix)]
    struct PrivateTemp(std::path::PathBuf);
    #[cfg(unix)]
    impl PrivateTemp {
        fn new() -> Self {
            use std::os::unix::fs::DirBuilderExt;
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "aw-queue-e2e-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            ));
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&path)
                .unwrap();
            Self(path)
        }
    }
    #[cfg(unix)]
    impl Drop for PrivateTemp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn cancelled_child_turn_retires_old_wakes_not_the_pending_input() -> Result<()> {
        use crate::agent_jobs::LiveAgentWake;
        use crate::agent_lifecycle::{live_agent_channel, LiveAgentSignals};
        let temp = PrivateTemp::new();
        let entered = Arc::new(tokio::sync::Notify::new());
        let mut f = setup_with_store(Some(entered.clone()), SessionStore::open(&temp.0)?);
        let (wake, receiver, control) = live_agent_channel();
        let mut signals = LiveAgentSignals::from(receiver);
        let (_, reader) = f
            .store
            .activate(f.agent.actor(), &f.owner.session, &f.owner.branch)?;
        let selected = f.agent.default_selection()?;
        for (seq, id) in [(1, "first"), (2, "second")] {
            let mut message = input(&f.owner, seq, 1, id);
            message.turn = TurnTarget::Auto;
            f.owner.enqueue(&f.agent, id, message)?;
            wake.wake()?;
        }
        let permit = signals
            .claim(&control, &f.owner, &f.agent, &selected)?
            .unwrap();
        let stop = aw_agent_core::CancellationToken::new();
        let run = f.owner.run_once_selected_with_cancel(
            &mut f.agent,
            &selected,
            stop.clone(),
            |_| Ok(()),
        );
        let (turn, ()) = tokio::join!(permit.run(run), async {
            entered.notified().await;
            stop.cancel();
        });
        let turn = turn?.unwrap();
        assert_eq!(turn.outcome, aw_agent_core::Outcome::Cancelled);
        signals.settled(&Ok(turn));
        drop(wake);
        assert!(matches!(
            signals.claim(&control, &f.owner, &f.agent, &selected),
            Err(Error::Conflict("stable Agent wake channel disconnected"))
        ));
        let activity = reader.input_activity()?;
        assert_eq!(activity.outstanding.len(), 1);
        assert_eq!(activity.outstanding[0].request_id, "second");
        assert_eq!(activity.outstanding[0].state, aw_store::QueueState::Pending);
        assert_eq!(activity.recent.len(), 1);
        let first = &activity.recent[0];
        assert_eq!(first.request_id, "first");
        assert_eq!(first.state, aw_store::QueueState::Settled);
        assert_eq!(
            first.execution.unwrap().status,
            aw_store::TurnStatus::Cancelled
        );
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);
        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn queued_private_messages_use_same_original_agent_and_cas_receipts_in_priority_order() {
        let temp = PrivateTemp::new();
        let mut f = setup_with_store(None, SessionStore::open(&temp.0).unwrap());
        for (id, seq, text, priority) in [
            ("queue_normal", 1, "queued normal private text", 0),
            ("queue_urgent", 2, "queued urgent private text", -3),
            ("queue_later", 3, "queued later private text", -1),
        ] {
            let mut message = input(&f.owner, seq, 1, text);
            message.turn = TurnTarget::Auto;
            message.priority = priority;
            let fact = f.owner.enqueue(&f.agent, id, message).unwrap();
            assert_eq!(fact.state, aw_store::QueueState::Pending);
            assert_eq!(f.calls.load(Ordering::SeqCst), 0);
            assert!(!serde_json::to_string(&fact).unwrap().contains(text));
        }
        assert!(
            matches!(f.owner.operate(ActorOperation::ListQueue).unwrap(),
            ActorOperationResult::Queued{facts} if facts.len()==3)
        );
        let wrong = PrincipalId::new("other").unwrap();
        assert!(f.store.actor_queue_list(&wrong, &f.owner.session).is_err());
        let public =
            serde_json::to_string(&f.owner.operate(ActorOperation::ListQueue).unwrap()).unwrap();
        for forbidden in [
            "sec_",
            "payload_sha256",
            "payload_ref",
            "owner_process_id",
            "queued normal private",
            "queued urgent private",
        ] {
            assert!(
                !public.contains(forbidden),
                "ActorOperation leaked {forbidden}"
            );
        }
        for (expected, turn_id, private_prompt) in [
            ("queue_urgent", 1, "queued urgent private text"),
            ("queue_later", 2, "queued later private text"),
            ("queue_normal", 3, "queued normal private text"),
        ] {
            let queue_ack = f.owner.admit_next_queued(&f.agent).unwrap().unwrap();
            assert_eq!(queue_ack.state, aw_store::QueueState::Accepted);
            assert_eq!(queue_ack.request.request_id, expected);
            assert_eq!(queue_ack.claim.as_ref().unwrap().turn_id, turn_id);
            assert_eq!(f.calls.load(Ordering::SeqCst), turn_id as usize - 1);
            let input_req = queued_input_request_id(&f.owner.session, expected);
            assert_eq!(
                f.owner.fact(&input_req).unwrap().state,
                InputAdmissionState::Accepted
            );
            let turn = f
                .owner
                .run_once(&mut f.agent, |_| Ok(()))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(turn.id, turn_id);
            assert_eq!(turn.prompt, private_prompt);
            assert_eq!(f.calls.load(Ordering::SeqCst), turn_id as usize);
            assert_eq!(
                f.owner.fact(&input_req).unwrap().state,
                InputAdmissionState::Settled
            );
        }
        assert!(f.owner.admit_next_queued(&f.agent).unwrap().is_none());
        let from_audit = f.owner.queue_list().unwrap();
        assert!(from_audit
            .iter()
            .all(|f| f.state == aw_store::QueueState::Settled));
        assert_eq!(from_audit.len(), 3);
        assert!(
            f.owner
                .operate(ActorOperation::DeleteQueue {
                    request_id: "queue_urgent".into()
                })
                .is_err(),
            "claimed queue item cannot be erased retroactively"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn close_retires_only_its_branch_and_preserves_accepted_custody() {
        use aw_store::{AgentLifecycle, QueueState};
        let temp = PrivateTemp::new();
        let f = setup_with_store(None, SessionStore::open(&temp.0).unwrap());
        let owner = &f.owner;
        let actor = &owner.owner;
        let before = f
            .store
            .branch_agent_snapshot(actor, &owner.session, &owner.branch)
            .unwrap();
        let sibling = f
            .store
            .fork(actor, &owner.session, "sibling", &before.history_head)
            .unwrap();
        let enqueue = |id, message_id| {
            let mut message = input(owner, message_id, 1, "do not dispatch");
            message.turn = TurnTarget::Auto;
            owner.enqueue(&f.agent, id, message).unwrap()
        };
        enqueue("accepted", 1);
        owner.admit_next_queued(&f.agent).unwrap().unwrap();
        let pending = enqueue("pending", 3);
        let other = f
            .store
            .actor_queue_enqueue_minted(
                actor,
                ActorQueueRequest {
                    request_id: "sibling".into(),
                    branch_id: sibling.id,
                    message_id: 0,
                    ..pending.request
                },
                "keep the sibling",
            )
            .unwrap();
        let target = &before.canonical_ref;
        let finish = || f.store.agent_finish_close(actor, target);
        let closing = f.store.agent_request_close(actor, target, None).unwrap();
        owner.retire_pending_inputs_for_close().unwrap();
        assert_eq!(
            owner.queue_fact("pending").unwrap().state,
            QueueState::Deleted
        );
        assert_eq!(owner.queue_fact("sibling").unwrap(), other);
        assert_eq!(
            owner.queue_fact("accepted").unwrap().state,
            QueueState::Accepted
        );
        assert!(matches!(finish(), Err(Error::Conflict(_))));
        let inspect = || {
            f.store.actor_queue_inspect(
                actor,
                &owner.session,
                "accepted",
                owner.epoch.get(),
                "checked original withdrawal",
            )
        };
        assert!(inspect().is_err());
        owner
            .cancel_active_turn_for_agent_close(closing.rev)
            .unwrap();
        assert_eq!(
            owner
                .fact(&queued_input_request_id(&owner.session, "accepted"))
                .unwrap()
                .state,
            InputAdmissionState::Rejected
        );
        assert!(matches!(finish(), Err(Error::Conflict(_))));
        assert_eq!(inspect().unwrap().state, QueueState::Inspected);
        assert_eq!(finish().unwrap().lifecycle, AgentLifecycle::Closed);
        assert_eq!(owner.queue_fact("sibling").unwrap(), other);
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn pending_queue_edits_are_cas_fenced_and_private_delete_unlinks_payload() {
        let temp = PrivateTemp::new();
        let f = setup_with_store(None, SessionStore::open(&temp.0).unwrap());
        let mut one = input(&f.owner, 1, 1, "superseded private body");
        one.turn = TurnTarget::Auto;
        let pending = f.owner.enqueue(&f.agent, "editable_one", one).unwrap();
        let previous_ref = pending.payload_ref.clone();
        assert!(f
            .owner
            .update_queued("editable_one", pending.revision, "bad\0body", 0)
            .is_err());
        assert!(f
            .owner
            .update_queued("editable_one", pending.revision + 1, "forged edit", -3)
            .is_err());
        let updated = f
            .owner
            .update_queued("editable_one", pending.revision, "the new private body", -1)
            .unwrap();
        assert_eq!(updated.revision, pending.revision + 1);
        assert_eq!(updated.request.message_id, pending.request.message_id);
        assert_eq!(updated.request.priority, -1);
        assert_ne!(updated.payload_ref, previous_ref);
        assert!(!f
            .store
            .local_secret_store()
            .unwrap()
            .exists(&previous_ref)
            .unwrap());
        assert!(!f
            .owner
            .queue_list()
            .unwrap()
            .iter()
            .any(|q| serde_json::to_string(q).unwrap().contains("private body")));
        assert!(f
            .owner
            .update_queued("editable_one", pending.revision, "stale", 2)
            .is_err());
        let claimed = f.owner.admit_next_queued(&f.agent).unwrap().unwrap();
        assert_eq!(
            claimed.payload_sha256,
            format!("{:x}", Sha256::digest(b"the new private body"))
        );
        assert!(f
            .owner
            .update_queued("editable_one", updated.revision, "too late", 0)
            .is_err());
        assert_eq!(
            f.owner
                .fact(&queued_input_request_id(&f.owner.session, "editable_one"))
                .unwrap()
                .state,
            InputAdmissionState::Accepted
        );
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);
        let mut other = input(&f.owner, 3, 1, "private pending deletion");
        other.turn = TurnTarget::Auto;
        let pending = f.owner.enqueue(&f.agent, "to_delete", other).unwrap();
        // Same Session and branch, different recipient. The trusted owner
        // retains the fact, but neither bound observation nor deletion can use it.
        let other = f
            .store
            .actor_queue_enqueue_minted(
                &f.owner.owner,
                ActorQueueRequest {
                    request_id: "elsewhere".into(),
                    recipient_site: "other-site".into(),
                    message_id: 0,
                    ..pending.request.clone()
                },
                "private sibling",
            )
            .unwrap();
        let list = ActorMetadata::query(&serde_json::json!({"op":"list_queue"}))
            .unwrap()
            .apply(&f.owner)
            .unwrap();
        assert_eq!(list["facts"].as_array().unwrap().len(), 2);
        assert!(!list.to_string().contains("elsewhere"));
        let delete = |id| serde_json::json!({"op":"delete_queue","request_id":id});
        assert!(ActorMetadata::query(&delete("to_delete")).is_err());
        assert!(ActorMetadata::disposition(&delete("elsewhere"))
            .unwrap()
            .apply(&f.owner)
            .is_err());
        assert!(f
            .owner
            .operate_bound(ActorOperation::QueryQueue {
                request_id: "elsewhere".into(),
            })
            .is_err());
        assert_eq!(f.owner.queue_fact("elsewhere").unwrap(), other);
        let deleted = ActorMetadata::disposition(&delete("to_delete"))
            .unwrap()
            .apply(&f.owner)
            .unwrap();
        assert_eq!(deleted["fact"]["state"], "deleted");
        assert!(!f
            .store
            .local_secret_store()
            .unwrap()
            .exists(&pending.payload_ref)
            .unwrap());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn published_followup_after_reopen_claims_only_its_original_mailbox_entry() {
        use aw_store::{
            AgentInputAdd, AgentInputIntent, HostAgentInputSendStart, QueueAdmission,
            QueueDriverInput, QueueState,
        };

        let temp = PrivateTemp::new();
        let principal = PrincipalId::new("local").unwrap();
        let (session, branch, canonical) = {
            let f = setup_with_store(None, SessionStore::open(&temp.0).unwrap());
            let canonical = f
                .agent
                .execution_binding()
                .unwrap()
                .canonical_ref()
                .to_owned();
            for (add, send, text) in [
                ("add-first", "send-first", "original first"),
                ("add-second", "send-second", "original second"),
                ("add-third", "send-third", "original third"),
            ] {
                let rev = f
                    .store
                    .host_inputs_list(&principal, &canonical, &canonical)
                    .unwrap()
                    .revision;
                let item = AgentInputAdd {
                    text: text.into(),
                    intent: AgentInputIntent::Followup { after: None },
                    before: None,
                    after: None,
                };
                let added = f
                    .store
                    .host_inputs_add(&principal, &canonical, &canonical, add, &[item], rev)
                    .unwrap();
                let HostAgentInputSendStart::Prepared(prepared) = f
                    .store
                    .host_inputs_prepare_send(
                        &principal,
                        &canonical,
                        &canonical,
                        send,
                        Some(&added.input_ids),
                        added.resulting_revision.unwrap(),
                    )
                    .unwrap()
                else {
                    panic!("fresh staged Send");
                };
                let bound = f
                    .store
                    .agent_inputs_bind_send_runtime(
                        &principal,
                        (*prepared).with_followup_source(Source::new(Origin::Human)),
                        principal.clone(),
                        &f.owner.site,
                        f.owner.epoch.get(),
                    )
                    .unwrap();
                f.store
                    .host_inputs_commit_send(&principal, &bound, None)
                    .unwrap();
            }
            assert_eq!(f.calls.load(Ordering::SeqCst), 0);
            (f.owner.session.clone(), f.owner.branch.clone(), canonical)
        };
        let store = SessionStore::open(&temp.0).unwrap();
        let session = store.session(&principal, &session).unwrap();
        let branch = store
            .branches(&principal, &session.id)
            .unwrap()
            .into_iter()
            .find(|b| b.id == branch)
            .unwrap();
        let mut f = setup_bound(None, store.clone(), session, branch, 9);
        let read = |key| {
            store
                .published_followup(&principal, &canonical, key)
                .unwrap()
                .unwrap()
        };
        let selection = f.agent.default_selection().unwrap();
        let identity = selection.identity().clone();
        let second = read("send-second");
        let id = &second.queue().request_id;
        let activate = || {
            store
                .activate(&principal, &f.owner.session, &f.owner.branch)
                .unwrap()
                .1
        };
        let later = activate().pending_followup_revision(id, 1).unwrap();
        assert!(matches!(
            f.owner
                .admit_followup(&f.agent, &selection, &later)
                .unwrap(),
            QueueAdmission::Idle
        ));
        assert!(
            matches!(
                f.owner
                    .admit_for_driver(&f.agent, &identity, QueueDriverInput::Followup(&second))
                    .unwrap(),
                QueueAdmission::Idle
            ),
            "earlier ordinary mailbox work keeps its place"
        );
        let first = read("send-first");
        assert_eq!(first.queue().state, QueueState::Pending);
        let QueueAdmission::Claimed(permit) = f
            .owner
            .admit_for_driver(&f.agent, &identity, QueueDriverInput::Followup(&first))
            .unwrap()
        else {
            panic!("original head is claimable");
        };
        let accepted = read("send-first");
        assert_eq!(accepted.queue().state, QueueState::Accepted);
        assert_eq!(accepted.execution(), None);
        assert_eq!(
            accepted.queue().turn_id,
            None,
            "queue claim precedes native admission"
        );
        let turn = permit
            .run(f.owner.run_once(&mut f.agent, |_| Ok(())))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(turn.prompt, "original first");
        let settled = read("send-first");
        assert_eq!(settled.queue().state, QueueState::Settled);
        assert_eq!(settled.queue().turn_id, Some(turn.id));
        assert_eq!(
            settled.execution(),
            Some((
                aw_store::TurnStatus::Completed,
                aw_store::TurnAttachment::Attached
            ))
        );
        // This revision is still pending and now first, but the branch advanced.
        assert!(f
            .owner
            .admit_followup(&f.agent, &selection, &later)
            .is_err());
        let handle = activate();
        let epoch = f.owner.epoch.get();
        let third = read("send-third");
        let moved_id = &third.queue().request_id;
        handle
            .move_pending_input(moved_id, 1, epoch, id, 1, true)
            .unwrap();
        assert!(f
            .owner
            .admit_followup(&f.agent, &selection, &third)
            .is_err());
        // The observation key follows content, never an execution permit.
        let observer = handle.inputs(epoch).unwrap();
        let original = observer.receipt("send-third").await.unwrap();
        assert!(observer.read_pending(&original).await.is_err());
        let moved = handle.pending_followup_revision(moved_id, 2).unwrap();
        let QueueAdmission::Claimed(permit) = f
            .owner
            .admit_followup(&f.agent, &selection, &moved)
            .unwrap()
        else {
            panic!("moved revision is the new head");
        };
        // Detaching the observer at admission must not cancel the original
        // driver. Reconnect below by key, after this exact Turn settles.
        let leave = aw_agent_core::CancellationToken::new();
        let (detached, run) = tokio::join!(biased;
            async { observer.wait_keyed("send-third").cancel_on(&leave).await },
            permit.run(f.owner.run_once(&mut f.agent, |event| {
                if matches!(event, aw_agent_core::AgentEvent::Started { .. }) {
                    leave.cancel();
                }
                Ok(())
            })),
        );
        assert!(matches!(detached, Err(Error::Cancelled)));
        let turn = run.unwrap().unwrap();
        assert_eq!(turn.prompt, "original third");
        assert_eq!(
            f.agent
                .input_history()
                .select(f.agent.turns(), aw_agent_core::input_history::View::All)
                .next_back()
                .unwrap()
                .source
                .origin(),
            Origin::Human
        );
        assert_eq!(
            read("send-third").queue().turn_id,
            None,
            "a move kept the bytes, not the original revision"
        );

        use aw_store::inputs::Status;
        let observed = observer.status(&original).await.unwrap();
        assert!(matches!(observed, Status::Settled(run) if run.turn == turn.id));
        assert_eq!(observer.wait_keyed("send-third").await.unwrap(), observed);
        assert_eq!(
            handle
                .followup_delivery("add-third", "send-third", epoch)
                .unwrap(),
            observed
        );
        assert!(handle
            .followup_delivery("add-second", "send-third", epoch)
            .is_err());
        let handle = activate();
        let stale = handle.pending_followup_revision(id, 1).unwrap();
        // An independent edit must not inherit the publication label.
        store
            .actor_queue_update(
                &principal,
                &f.owner.session,
                id,
                epoch,
                1,
                "edited second",
                0,
            )
            .unwrap();
        assert!(handle.pending_followup_revision(id, 1).is_err());
        assert!(f
            .owner
            .admit_followup(&f.agent, &selection, &stale)
            .is_err());
        let edited = read("send-second");
        assert!(f
            .owner
            .admit_for_driver(&f.agent, &identity, QueueDriverInput::Followup(&edited))
            .is_err());
        assert_eq!(edited.queue().state, QueueState::Pending);
        assert_eq!(edited.queue().turn_id, None);
        let current = handle.pending_followup_revision(id, 2).unwrap();
        let duplicate = handle.pending_followup_revision(id, 2).unwrap();
        let QueueAdmission::Claimed(permit) = f
            .owner
            .admit_followup(&f.agent, &selection, &current)
            .unwrap()
        else {
            panic!("exact edited revision is claimable");
        };
        let turn = permit
            .run(f.owner.run_once(&mut f.agent, |_| Ok(())))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            observer.status_keyed("send-second").await.unwrap(),
            Status::Superseded
        );
        assert_eq!(turn.prompt, "edited second");
        assert_eq!(
            f.agent
                .input_history()
                .select(f.agent.turns(), aw_agent_core::input_history::View::All)
                .next_back()
                .unwrap()
                .source
                .origin(),
            Origin::Unknown
        );
        assert!(f
            .owner
            .admit_followup(&f.agent, &selection, &duplicate)
            .is_err());
        assert_eq!(read("send-second").execution(), None);
        assert_eq!(f.calls.load(Ordering::SeqCst), 3);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn unclaimed_private_queue_rehydrates_into_new_owner_runtime_after_restart() {
        let temp = PrivateTemp::new();
        let (session_id, branch_id, old_label) = {
            let f = setup_with_store(None, SessionStore::open(&temp.0).unwrap());
            for (req, seq) in [("restart_a", 1), ("restart_b", 2)] {
                let mut m = input(&f.owner, seq, 1, req);
                m.turn = TurnTarget::Auto;
                f.owner.enqueue(&f.agent, req, m).unwrap();
            }
            assert_eq!(f.calls.load(Ordering::SeqCst), 0);
            (
                f.owner.session.clone(),
                f.owner.branch.clone(),
                label(f.owner.actor),
            )
        };
        let reopened = SessionStore::open(&temp.0).unwrap();
        let principal = PrincipalId::new("local").unwrap();
        let session = reopened.session(&principal, &session_id).unwrap();
        let branch = reopened
            .branches(&principal, &session_id)
            .unwrap()
            .into_iter()
            .find(|b| b.id == branch_id)
            .unwrap();
        let mut f = setup_bound(None, reopened, session, branch, 9);
        assert_ne!(label(f.owner.actor), old_label);
        for (expected, turn) in [("restart_a", 1), ("restart_b", 2)] {
            let ack = f.owner.admit_next_queued(&f.agent).unwrap().unwrap();
            assert_eq!(ack.request.request_id, expected);
            let result = f
                .owner
                .run_once(&mut f.agent, |_| Ok(()))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(result.id, turn);
            assert_eq!(result.prompt, expected);
            assert_eq!(
                f.owner.queue_fact(expected).unwrap().state,
                aw_store::QueueState::Settled
            );
            assert!(!f
                .store
                .local_secret_store()
                .unwrap()
                .exists(&ack.payload_ref)
                .unwrap());
        }
        assert_eq!(f.calls.load(Ordering::SeqCst), 2);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn queue_priority_has_durable_four_urgent_fairness_bound() {
        let temp = PrivateTemp::new();
        let mut f = setup_with_store(None, SessionStore::open(&temp.0).unwrap());
        for i in 1..=6 {
            let text = format!("fair_{i}");
            let mut m = input(&f.owner, i, 1, &text);
            m.turn = TurnTarget::Auto;
            m.priority = if i == 1 || i == 6 { 0 } else { -3 };
            f.owner.enqueue(&f.agent, &text, m).unwrap();
        }
        // An edit changes priority, not the first Input's FIFO position.
        f.owner.update_queued("fair_1", 1, "fair_1", -3).unwrap();
        for (turn, expected) in [
            (1, "fair_1"),
            (2, "fair_2"),
            (3, "fair_3"),
            (4, "fair_4"),
            (5, "fair_6"),
            (6, "fair_5"),
        ] {
            let a = f.owner.admit_next_queued(&f.agent).unwrap().unwrap();
            assert_eq!(a.request.request_id, expected);
            let result = f
                .owner
                .run_once(&mut f.agent, |_| Ok(()))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(result.prompt, expected);
            assert_eq!(result.id, turn);
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn queue_cannot_reissue_a_paid_attempt_after_a_dropped_agent_future() {
        let temp = PrivateTemp::new();
        let entered = Arc::new(tokio::sync::Notify::new());
        let mut f = setup_with_store(Some(entered.clone()), SessionStore::open(&temp.0).unwrap());
        let owner = f.agent.actor().clone();
        let target = f
            .agent
            .execution_binding()
            .unwrap()
            .canonical_ref()
            .to_owned();
        let mut definition = fixture_harness_definition();
        definition.limits.max_model_rounds = 8;
        let limits = definition.limits.try_into().unwrap();
        let instructions = definition.instructions.join("\n\n");
        let revision = f
            .store
            .host_harness_prepare(&owner, &target, "initial", definition)
            .unwrap();
        let binding = f
            .store
            .host_harness_bind_native(
                &owner,
                &target,
                &target,
                revision.revision.as_str(),
                &revision.digest,
            )
            .unwrap();
        f.agent
            .prepare_frozen_harness(
                aw_agent_core::HarnessExecutionPin {
                    revision: binding.revision,
                    digest: binding.digest,
                    binding_revision: binding.binding_revision,
                },
                instructions,
                limits,
                (),
            )
            .unwrap()
            .install();
        let request = aw_control::ActivateHarnessRequest {
            agent_ref: aw_control::AgentRef::new(target.clone()).unwrap(),
            revision: revision.revision,
            expected_binding: 1.into(),
            boundary: aw_control::HarnessActivationBoundary::NextTurn,
        };
        for (id, seq) in [("uncertain_a", 1), ("safe_pending_b", 2)] {
            let mut m = input(&f.owner, seq, 1, id);
            m.turn = TurnTarget::Auto;
            f.owner.enqueue(&f.agent, id, m).unwrap();
        }
        f.owner.admit_next_queued(&f.agent).unwrap().unwrap();
        let change = {
            let running = f.owner.run_once(&mut f.agent, |_| Ok(()));
            tokio::pin!(running);
            tokio::time::timeout(Duration::from_secs(3), async {
                tokio::select! {
                    _ = entered.notified() => (),
                    result = &mut running => panic!("paid provider unexpectedly finished: {result:?}"),
                }
            }).await.unwrap();
            let aw_store::HarnessActivationStart::Prepared(change) = f
                .store
                .host_harness_activate_prepare(&owner, &target, "while-running", &request)
                .unwrap()
            else {
                panic!("expected fresh publication")
            };
            change
            // The future drops here. Its durable receipt still says started.
        };
        assert!(matches!(change.commit(), Err(Error::Conflict(_))));
        assert!(f
            .store
            .host_operation_get(&owner, &target, "while-running")
            .unwrap()
            .is_none());
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);
        assert!(f.owner.admit_next_queued(&f.agent).is_err());
        assert_eq!(
            f.owner.queue_fact("uncertain_a").unwrap().state,
            aw_store::QueueState::Accepted
        );
        assert_eq!(
            f.owner.queue_fact("safe_pending_b").unwrap().state,
            aw_store::QueueState::Pending
        );
        assert_eq!(f.calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn aw_p6_9c_bound_operations_reject_revoked_actor_and_transport_control() {
        let f = setup(None);
        assert!(matches!(f.owner.operate_bound(ActorOperation::ListQueue),
            Ok(ActorOperationResult::Queued { facts }) if facts.is_empty()));
        assert!(f
            .owner
            .operate_bound(ActorOperation::Control {
                request_id: "forged_rpc_control".into(),
                message_id: 1,
                action: ActorControlAction::CancelTurn,
            })
            .is_err());
        assert!(ActorOperation::from_rpc_value(serde_json::json!({
            "op":"list_queue","actor_key":"r1g1a1g1","writer_epoch":100
        }))
        .is_err());
        f._runtime
            .lock()
            .unwrap()
            .record_state(
                &f.owner.owner,
                f.owner.actor,
                Some(f.owner.epoch),
                ActorState::Settled,
            )
            .unwrap();
        assert!(
            f.owner.operate_bound(ActorOperation::ListQueue).is_err(),
            "terminal Actor cannot retain transport authority while writer stays active"
        );
        assert!(f
            .owner
            .enqueue_bound_text(
                &f.agent,
                "after_retire",
                1,
                QueueTarget::Auto,
                0,
                "never executed"
            )
            .is_err());
        f._runtime
            .lock()
            .unwrap()
            .release(&f.owner.owner, f.owner.actor, Some(f.owner.epoch))
            .unwrap();
        assert!(
            f.owner.operate_bound(ActorOperation::ListQueue).is_err(),
            "retired Actor generation cannot be used by RPC even with same Session key"
        );
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn forged_owner_epoch_and_unjournaled_context_fail_before_any_actor_admission() {
        let f = setup(None);
        let wrong_epoch = NonZeroU64::new(f.owner.epoch.get() + 1).unwrap();
        assert!(Service::new(
            f.store.clone(),
            f._runtime.clone(),
            f.owner.owner.clone(),
            f.owner.actor,
            wrong_epoch,
            f.owner.session.clone(),
            f.owner.branch.clone()
        )
        .is_err());
        let wrong = PrincipalId::new("local:other").unwrap();
        assert!(Service::new(
            f.store.clone(),
            f._runtime.clone(),
            wrong,
            f.owner.actor,
            f.owner.epoch,
            f.owner.session.clone(),
            f.owner.branch.clone()
        )
        .is_err());
        assert!(f
            .owner
            .submit(&f.agent, "bad_id", input(&f.owner, 1, 2, "wrong turn"))
            .is_err());
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);
    }
    struct ModelObserverFixtureProvider {
        calls: Arc<AtomicUsize>,
        seen: Arc<Mutex<Vec<String>>>,
    }
    impl Provider for ModelObserverFixtureProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            let specs = call.request().tools();
            Box::pin(async move {
                self.calls.fetch_add(1, Ordering::SeqCst);
                self.seen.lock().unwrap().push(format!("{}", specs.len()));
                if messages.last().is_some_and(|m| m.role == Role::Tool) {
                    out.text("observed and done")?;
                    Ok(ModelReply::answer(Usage {
                        input_tokens: Some(3),
                        output_tokens: Some(2),
                    }))
                } else {
                    ModelReply::calls(
                        vec![
                            aw_agent_core::ToolCall {
                                id: "agent1".into(),
                                name: "agent".into(),
                                arguments: serde_json::json!({"op":"status"}),
                            },
                            aw_agent_core::ToolCall {
                                id: "queue1".into(),
                                name: "queue".into(),
                                arguments: serde_json::json!({"op":"list"}),
                            },
                            aw_agent_core::ToolCall {
                                id: "process1".into(),
                                name: "process".into(),
                                arguments: serde_json::json!({"op":"status","handle":"owned_proc"}),
                            },
                        ],
                        Default::default(),
                    )
                }
            })
        }
    }
    #[cfg(unix)]
    fn native_cat_path() -> PathBuf {
        std::env::var_os("PATH")
            .into_iter()
            .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
            .map(|part| part.join("cat"))
            .find(|p| p.is_file())
            .expect("test environment requires native cat fixture")
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn aw_p6_10b_rebound_actor_cannot_inherit_host_registered_process_handles() {
        use crate::model_management::ProcessRegistry;
        use aw_tools_adapter::process::{PipeProcess, PipeSpec};
        use std::collections::BTreeMap;

        let temp = PrivateTemp::new();
        let store = SessionStore::open(&temp.0).unwrap();
        let principal = PrincipalId::new("local").unwrap();
        let (session, branch) = store
            .create(
                &principal,
                "model Process Actor-generation fence",
                StoredSessionBinding {
                    working_directory: PathBuf::from("/tmp"),
                    tool_root: PathBuf::from("/tmp"),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let old = setup_bound(None, store.clone(), session.clone(), branch.clone(), 2);
        let rebound = setup_bound(None, store, session, branch, 3);
        assert_ne!(old.owner.actor, rebound.owner.actor);
        assert_eq!(
            old.owner.bound_peer_scope(),
            rebound.owner.bound_peer_scope()
        );
        old.owner.verify_rpc_state().unwrap();
        rebound.owner.verify_rpc_state().unwrap();

        let process = Arc::new(tokio::sync::Mutex::new(
            PipeProcess::spawn(PipeSpec {
                program: native_cat_path(),
                root: std::env::temp_dir(),
                args: Vec::new(),
                env: BTreeMap::new(),
                stdin_open: true,
            })
            .await
            .unwrap(),
        ));
        let registry = ProcessRegistry::default();
        registry
            .register_terminable_owned(
                &old.owner,
                &old.agent,
                "prior_actor_process",
                process.clone(),
            )
            .unwrap();
        assert!(registry.resolve(&old.owner, "prior_actor_process").is_ok());
        assert!(registry
            .resolve_terminable(&old.owner, "prior_actor_process")
            .is_ok());
        assert!(
            registry
                .resolve(&rebound.owner, "prior_actor_process")
                .is_err(),
            "new Actor generation cannot inherit prior Actor Process observation"
        );
        assert!(
            registry
                .resolve_terminable(&rebound.owner, "prior_actor_process")
                .is_err(),
            "new Actor generation cannot inherit destructive termination grant"
        );
        assert!(
            registry
                .unregister_owned(&rebound.owner, "prior_actor_process")
                .is_err(),
            "new Actor generation cannot steal old Process registry custody"
        );
        registry
            .unregister_owned(&old.owner, "prior_actor_process")
            .unwrap();
        // Even the correct generation loses the resource on retirement.
        // An opaque handle is NEVER durable or a permission after revocation.
        let second_registry = ProcessRegistry::default();
        second_registry
            .register_terminable_owned(
                &rebound.owner,
                &rebound.agent,
                "rebound_owned_process",
                process.clone(),
            )
            .unwrap();
        assert!(second_registry
            .resolve_terminable(&rebound.owner, "rebound_owned_process")
            .is_ok());
        rebound
            ._runtime
            .lock()
            .unwrap()
            .record_state(
                &rebound.owner.owner,
                rebound.owner.actor,
                Some(rebound.owner.epoch),
                ActorState::Settled,
            )
            .unwrap();
        assert!(
            second_registry
                .resolve(&rebound.owner, "rebound_owned_process")
                .is_err(),
            "retired Process owner can no longer observe its own handle"
        );
        assert!(
            second_registry
                .resolve_terminable(&rebound.owner, "rebound_owned_process")
                .is_err(),
            "retired Process owner can no longer terminate its old child"
        );
        drop(second_registry);
        let mut process = Arc::try_unwrap(process)
            .unwrap_or_else(|_| panic!("test Process registry leaked original resource"))
            .into_inner();
        process.close_stdin();
        assert!(process
            .wait(std::future::pending(), Duration::from_secs(3))
            .await
            .finished());
    }

    fn jobs_cancel_control_grant() -> aw_agent_kernel::envelope::ExactGrant {
        aw_agent_kernel::envelope::ExactGrant {
            name: "jobs_cancel".into(),
            kind: aw_agent_kernel::capability::SourceKind::Host,
            source: "trusted-host".into(),
            source_epoch: 1,
            effect: aw_agent_kernel::capability::Effect::Control,
        }
    }

    fn jobs_send_control_grant() -> aw_agent_kernel::envelope::ExactGrant {
        aw_agent_kernel::envelope::ExactGrant {
            name: "jobs_send".into(),
            kind: aw_agent_kernel::capability::SourceKind::Host,
            source: "trusted-host".into(),
            source_epoch: 1,
            effect: aw_agent_kernel::capability::Effect::Control,
        }
    }
    fn model_host_grants(names: &[&str]) -> Vec<aw_agent_kernel::envelope::ExactGrant> {
        names
            .iter()
            .map(|name| aw_agent_kernel::envelope::ExactGrant {
                name: (*name).into(),
                kind: aw_agent_kernel::capability::SourceKind::Host,
                source: "trusted-host".into(),
                source_epoch: 1,
                effect: aw_agent_kernel::capability::Effect::Read,
            })
            .collect()
    }
    #[test]
    fn aw_p6_9d1_model_management_fails_closed_without_exact_envelope_or_owner_scope() {
        use crate::model_management::{self, Observer, ProcessRegistry};
        let mut f = setup(None);
        assert!(model_management::install(
            &f.owner,
            &mut f.agent,
            &[Observer::Agent, Observer::Queue].into_iter().collect(),
            None
        )
        .is_err());
        assert!(
            f.agent.tool_specs().is_empty(),
            "absence of Envelope permission installs NOTHING"
        );
        assert!(
            model_management::install(
                &f.owner,
                &mut f.agent,
                &[Observer::Process].into_iter().collect(),
                None
            )
            .is_err(),
            "a model Process status tool cannot appear without original Process registry"
        );
        let registry = ProcessRegistry::default();
        assert!(registry.unregister_owned(&f.owner, "forged_pid").is_err());
        assert_eq!(f.calls.load(Ordering::SeqCst), 0);
        // Preflight every name BEFORE any Agent ToolRegistry/ToolPolicy mutation.
        // Agent has one exact Host Read grant but Queue does not; installing
        // both must not leave a partially advertised `agent` tool behind.
        let store = SessionStore::in_memory().unwrap();
        let (session, branch) = store
            .create(
                &PrincipalId::new("local").unwrap(),
                "partial grant denial",
                StoredSessionBinding {
                    working_directory: PathBuf::from("/tmp"),
                    tool_root: PathBuf::from("/tmp"),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let mut partially_granted = setup_bound_with_tools(
            None,
            store,
            session,
            branch,
            3,
            model_host_grants(&["agent"]),
            None,
        );
        assert!(model_management::install(
            &partially_granted.owner,
            &mut partially_granted.agent,
            &[Observer::Agent, Observer::Queue].into_iter().collect(),
            None
        )
        .is_err());
        assert!(
            partially_granted.agent.tool_specs().is_empty(),
            "all-or-nothing Host/Read Envelope preflight must leave no visible Tool"
        );
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn aw_p6_9d1_model_management_uses_original_journal_and_read_only_tool_grants() {
        use crate::model_management::{self, Observer, ProcessRegistry};
        use aw_tools_adapter::process::PipeSpec;
        use std::collections::{BTreeMap, BTreeSet};
        let principal = PrincipalId::new("local").unwrap();
        let temp = PrivateTemp::new();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch) = store
            .create(
                &principal,
                "real model management",
                StoredSessionBinding {
                    working_directory: PathBuf::from("/tmp"),
                    tool_root: PathBuf::from("/tmp"),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let counts = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(ModelObserverFixtureProvider {
            calls: counts.clone(),
            seen: seen.clone(),
        });
        let mut f = setup_bound_with_tools(
            None,
            store,
            session,
            branch,
            2,
            model_host_grants(&["agent", "queue", "process"]),
            Some(provider),
        );
        assert!(
            f.agent.tool_specs().is_empty(),
            "Envelope is a ceiling, not a model tool install"
        );
        let process_name = std::env::var_os("PATH")
            .into_iter()
            .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
            .map(|path| path.join("cat"))
            .find(|path| path.is_file())
            .expect("test environment needs a cat fixture in PATH");
        let process = Arc::new(tokio::sync::Mutex::new(
            aw_tools_adapter::process::PipeProcess::spawn(PipeSpec {
                program: process_name,
                root: std::env::temp_dir(),
                args: vec![],
                env: BTreeMap::new(),
                stdin_open: true,
            })
            .await
            .unwrap(),
        ));
        let registry = ProcessRegistry::default();
        registry
            .register_owned(&f.owner, &f.agent, "owned_proc", process.clone())
            .unwrap();
        assert!(registry
            .register_owned(&f.owner, &f.agent, "owned_proc", process.clone())
            .is_err());
        assert!(registry
            .register_owned(&f.owner, &f.agent, "../../proc", process.clone())
            .is_err());
        let requested = BTreeSet::from([Observer::Agent, Observer::Queue, Observer::Process]);
        model_management::install(&f.owner, &mut f.agent, &requested, Some(registry.clone()))
            .unwrap();
        let tools = f.agent.tool_specs();
        assert_eq!(tools.len(), 3);
        assert!(tools
            .iter()
            .all(|t| t.effect == aw_agent_core::ToolEffect::Read));
        assert!(tools
            .iter()
            .all(|t| matches!(t.name.as_str(), "agent" | "queue" | "process")));
        let accepted = f
            .owner
            .submit(
                &f.agent,
                "owned_user_1",
                input(&f.owner, 1, 1, "model inspect status"),
            )
            .unwrap();
        assert_eq!(accepted.state, InputAdmissionState::Accepted);
        f.owner
            .enqueue(
                &f.agent,
                "future_private",
                ActorMessage {
                    id: 2,
                    source_sequence: 2,
                    from: f.owner.actor,
                    to: f.owner.actor,
                    kind: Kind::Input,
                    turn: TurnTarget::Auto,
                    priority: 0,
                    payload: "PRIVATE_UNEXECUTED_QUEUE_BODY".into(),
                    content_type: aw_agent_kernel::message::ContentType::Text,
                },
            )
            .unwrap();
        let executed = f
            .owner
            .run_once(&mut f.agent, |_| Ok(()))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(executed.id, 1);
        assert_eq!(
            counts.load(Ordering::SeqCst),
            2,
            "one original Agent tool round and one original completion"
        );
        assert_eq!(executed.tool_records.len(), 3);
        assert!(executed
            .tool_records
            .iter()
            .all(|record| record.status == aw_agent_core::ToolStatus::Succeeded));
        assert_eq!(executed.invocations.len(), 2);
        assert_eq!(seen.lock().unwrap().as_slice(), ["3", "3"]);
        let agent_reply = executed
            .tool_records
            .iter()
            .find(|r| r.call.name == "agent")
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .content
            .clone();
        assert!(agent_reply.contains("active_turn"));
        assert!(agent_reply.contains(r#""turn_id":1"#));
        let queue_reply = executed
            .tool_records
            .iter()
            .find(|r| r.call.name == "queue")
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .content
            .clone();
        assert!(queue_reply.contains("future_private"));
        assert!(!queue_reply.contains("PRIVATE_UNEXECUTED_QUEUE_BODY"));
        assert!(!queue_reply.contains("sec_"));
        assert!(!queue_reply.contains("payload_ref"));
        let process_reply = executed
            .tool_records
            .iter()
            .find(|r| r.call.name == "process")
            .unwrap()
            .output
            .as_ref()
            .unwrap()
            .content
            .clone();
        assert!(process_reply.contains("captured_bytes_only"));
        for forbidden in ["pid", "head", "tail", "command", "program", "shell"] {
            assert!(
                !process_reply.contains(&format!(r#""{forbidden}""#)),
                "Process projection may never disclose {forbidden}"
            );
        }
        assert_eq!(
            f.owner.queue_fact("future_private").unwrap().state,
            aw_store::QueueState::Pending,
            "observation does NOT dispatch or delete a queued next Turn"
        );
        assert!(
            model_management::install(&f.owner, &mut f.agent, &requested, Some(registry.clone()))
                .is_err(),
            "tools cannot be registered twice"
        );
        registry.unregister_owned(&f.owner, "owned_proc").unwrap();
        let mut original = Arc::try_unwrap(process)
            .unwrap_or_else(|_| {
                panic!("Process registry must not retain a handle after explicit unregister")
            })
            .into_inner();
        original.close_stdin();
        assert!(original
            .wait(std::future::pending(), Duration::from_secs(3))
            .await
            .finished());
        let context = aw_agent_core::ToolContext {
            actor: f.owner.owner.clone(),
            turn_id: 1,
            call_id: "host-direct".into(),
            source: aw_agent_core::ToolSource::trusted_host(),
            effect: aw_agent_core::ToolEffect::Unknown,
            execution_site: "local".into(),
            cancellation: aw_agent_core::CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: f.agent.default_identity().unwrap(),
            scope: f.agent.journal_scope().unwrap(),
            execution_owner: None,
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        assert!(
            f.owner.verify_model_observation(&context).is_err(),
            "already settled Turn cannot inspect via cached ToolContext"
        );
        f._runtime
            .lock()
            .unwrap()
            .record_state(
                &f.owner.owner,
                f.owner.actor,
                Some(f.owner.epoch),
                ActorState::Settled,
            )
            .unwrap();
        assert!(
            f.agent.tool_specs().is_empty(),
            "retired original Actor generation cannot advertise cached management Tools"
        );
    }

    struct DurableSteerProvider {
        calls: Arc<AtomicUsize>,
    }
    impl Provider for DurableSteerProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let history = call.request().messages();
            Box::pin(async move {
                let call = self.calls.fetch_add(1, Ordering::SeqCst);
                if call == 0 {
                    return ModelReply::calls(
                        vec![ToolCall {
                            id: "read-1".into(),
                            name: "owner_only".into(),
                            arguments: serde_json::json!({}),
                        }],
                        Usage {
                            input_tokens: Some(3),
                            output_tokens: Some(2),
                        },
                    );
                }
                let steering = history
                    .iter()
                    .rev()
                    .find(|message| message.role == Role::User)
                    .ok_or(Error::Protocol("same-Turn steer user message missing"))?;
                if steering.content != "replace" {
                    return Err(Error::Protocol("same-Turn steer text changed"));
                }
                out.text(&steering.content)?;
                Ok(ModelReply::answer(Usage {
                    input_tokens: Some(4),
                    output_tokens: Some(1),
                }))
            })
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn continuation_origin_requires_the_original_authenticated_projection() -> Result<()> {
        use aw_agent_core::{input_history::View, TurnJournal, TurnStart};
        use aw_tools::job_event::{JobEventDelivery, JobEventKind, JobWakeMode};

        let temp = PrivateTemp::new();
        let store = SessionStore::open(&temp.0)?;
        let parent = setup_with_store(None, store.clone());
        let (actor, session, branch, _, _) = parent.owner.bound_peer_scope();
        let identity = parent.agent.default_identity()?;
        let (_, parent_journal) = store.activate(actor, session, branch)?;
        parent_journal
            .begin(
                TurnStart {
                    turn_id: 1,
                    prompt: "delegate".into(),
                    identity: identity.clone(),
                }
                .into(),
            )
            .await?;
        let (root, allocation) = store.reserve_delegation_child(
            actor,
            session,
            branch,
            1,
            aw_store::DelegationLimits {
                max_children_created: 1,
                max_active_children: 1,
                max_model_attempts: 5,
                max_depth: 1,
                deadline_seconds: 60,
            },
            None,
            1,
        )?;
        let (relation, child, main) = store.create_subagent_session(
            actor,
            session,
            branch,
            1,
            "receiver",
            &format!("{:x}", Sha256::digest(b"initial")),
            &identity,
            &root.id,
            &allocation.id,
            1,
            "off",
            None,
            aw_store::SubagentMode::Background,
        )?;
        store.mark_subagent_running(actor, &relation.id)?;
        let mut f = setup_bound(None, store.clone(), child, main, 3);
        let (view, journal) = store.activate(actor, &f.owner.session, &f.owner.branch)?;
        f.agent.load_history(
            view.history,
            Some(Arc::new(journal.with_delegation_budget(root.id))),
        )?;
        let target = f.agent.execution_binding().unwrap().canonical_ref();
        let caller = parent.agent.execution_binding().unwrap();
        let mut ctx = ToolContext {
            actor: actor.clone(),
            turn_id: 1,
            call_id: "send".into(),
            source: aw_agent_core::ToolSource::trusted_host(),
            effect: ToolEffect::Control,
            execution_site: "local".into(),
            cancellation: Default::default(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity,
            scope: parent.agent.journal_scope()?,
            execution_owner: Some(aw_agent_core::AgentExecutionBinding::from_trusted_host(
                target, session, branch,
            )?),
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        let wake = JobEventDelivery {
            source_ref: format!("{}/t:1/j:fixture", caller.canonical_ref()),
            event: JobEventKind::Settled,
            event_rev: 1,
            recipient_ref: target.into(),
            recipient_authority_ref: "fixture".into(),
            subscription_generation: 1,
            mode: JobWakeMode::Queue,
        };
        // Identical text, including a copy of the real wake body, is not evidence.
        let text = format!("job event source={} rev=1", wake.source_ref);
        let send = |ctx: &ToolContext| {
            f.owner
                .jobs_queue_text_from_parent(ctx, target, None, &text)
        };
        assert!(send(&ctx).is_err(), "wrong canonical parent");
        ctx.execution_owner = Some(caller.clone());
        assert!(f
            .owner
            .jobs_queue_text_from_parent(&ctx, caller.canonical_ref(), None, &text)
            .is_err());
        let sent = send(&ctx)?;
        assert_eq!(send(&ctx)?, sent);
        assert!(f.owner.admit_job_event(&wake)?.1);
        ctx.call_id = "edit".into();
        let edited = send(&ctx)?;
        f.owner.update_queued(&edited.request_id, 1, &text, 0)?;
        assert_eq!(send(&ctx)?.revision, 2);
        let mut copy = f.owner.queue_fact(&sent.request_id)?.request;
        copy.request_id = format!("jc_{}", "a".repeat(64));
        copy.message_id = 0;
        store.actor_queue_admit_continuation(actor, copy, &text, None)?;

        for _ in 0..4 {
            f.owner.admit_next_queued(&f.agent)?.unwrap();
            let turn = f.owner.run_once(&mut f.agent, |_| Ok(())).await?.unwrap();
            assert_eq!(turn.prompt, text);
            assert_eq!(turn.actor.as_ref(), Some(actor));
        }
        let origins: Vec<_> = f
            .agent
            .input_history()
            .select(f.agent.turns(), View::All)
            .map(|input| input.source.origin())
            .collect();
        assert_eq!(
            origins,
            [
                Origin::Agent,
                Origin::Automation,
                Origin::Unknown,
                Origin::Unknown,
            ]
        );
        let (pending, fresh) = f.owner.admit_job_event(&JobEventDelivery {
            event_rev: 2,
            ..wake
        })?;
        assert!(fresh);
        let actor = actor.clone();
        let branch = f.owner.branch.clone();
        drop(f);
        drop(parent_journal);
        drop(parent);
        drop(store);

        let cold = SessionStore::open(&temp.0)?;
        let child = cold.subagent(&actor, &relation.id)?;
        assert_eq!(child.state, "interrupted");
        assert!(matches!(
            require_ordinary_driver(&cold, &actor, &child.child_session_id, &branch),
            Err(Error::Conflict(_))
        ));
        let kept = cold.actor_queue_fact(&actor, &child.child_session_id, &pending.request_id)?;
        assert_eq!(ActorQueueView::from(&kept), pending);
        assert!(kept.claim.is_none());
        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn jobs_send_agent_queue_is_replay_safe_and_revision_fenced() {
        let temp = PrivateTemp::new();
        let started = Arc::new(tokio::sync::Notify::new());
        let principal = PrincipalId::new("local").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch) = store
            .create(
                &principal,
                "jobs send queue fixture",
                StoredSessionBinding {
                    working_directory: PathBuf::from("/tmp"),
                    tool_root: PathBuf::from("/tmp"),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let fixture = setup_bound_with_tools(
            Some(started.clone()),
            store,
            session,
            branch,
            7,
            vec![jobs_send_control_grant()],
            None,
        );
        let owner = fixture.owner.clone();
        let store = fixture.store.clone();
        let canonical = fixture
            .agent
            .execution_binding()
            .unwrap()
            .canonical_ref()
            .to_owned();
        owner
            .submit(
                &fixture.agent,
                "jobs_send_source",
                input(&owner, 1, 1, "run while queueing continuation"),
            )
            .unwrap();

        let mut context = aw_agent_core::ToolContext {
            actor: owner.owner.clone(),
            turn_id: 1,
            call_id: "jobs-send-1".into(),
            source: aw_agent_core::ToolSource::trusted_host(),
            effect: aw_agent_core::ToolEffect::Control,
            execution_site: "local".into(),
            cancellation: aw_agent_core::CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: fixture.agent.default_identity().unwrap(),
            scope: fixture.agent.journal_scope().unwrap(),
            execution_owner: fixture.agent.execution_binding().cloned(),
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };

        let mut agent = fixture.agent;
        let running = owner.clone();
        let task = tokio::spawn(async move { running.run_once(&mut agent, |_| Ok(())).await });
        tokio::time::timeout(Duration::from_secs(3), started.notified())
            .await
            .unwrap();
        let before = store
            .agent_public_revision(&owner.owner, &owner.session, &owner.branch)
            .unwrap();

        let first = owner
            .jobs_queue_text(&context, &canonical, Some(before), "continue once")
            .unwrap();
        assert!(first.request_id.starts_with("jq_"));
        assert_eq!(first.state, aw_store::QueueState::Pending);
        let after = store
            .agent_public_revision(&owner.owner, &owner.session, &owner.branch)
            .unwrap();
        assert_eq!(after, before + 1);
        let duplicate = owner
            .jobs_queue_text(&context, &canonical, Some(before), "continue once")
            .unwrap();
        assert_eq!(duplicate.request_id, first.request_id);
        assert_eq!(owner.queue_list().unwrap().len(), 1);
        assert_eq!(
            store
                .agent_public_revision(&owner.owner, &owner.session, &owner.branch)
                .unwrap(),
            after
        );

        assert!(owner
            .jobs_queue_text(&context, &canonical, Some(before), "changed replay body")
            .is_err());
        context.call_id = "jobs-send-2".into();
        assert!(matches!(
            owner.jobs_queue_text(&context, &canonical, Some(before), "second request"),
            Err(Error::Conflict("stale Agent revision"))
        ));
        assert_eq!(owner.queue_list().unwrap().len(), 1);
        assert_eq!(
            store
                .agent_public_revision(&owner.owner, &owner.session, &owner.branch)
                .unwrap(),
            after
        );
        let public = serde_json::to_string(&owner.queue_list().unwrap()).unwrap();
        assert!(!public.contains("continue once"));

        task.abort();
        let _ = task.await;
    }

    #[tokio::test]
    async fn jobs_cancel_turn_is_revision_fenced_and_replay_recovers_after_settlement() {
        let entered = Arc::new(tokio::sync::Notify::new());
        let principal = PrincipalId::new("local").unwrap();
        let store = SessionStore::in_memory().unwrap();
        let (session, branch) = store
            .create(
                &principal,
                "jobs cancel fixture",
                StoredSessionBinding {
                    working_directory: PathBuf::from("/tmp"),
                    tool_root: PathBuf::from("/tmp"),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let fixture = setup_bound_with_tools(
            Some(entered.clone()),
            store,
            session,
            branch,
            9,
            vec![jobs_cancel_control_grant()],
            None,
        );
        fixture
            .owner
            .submit(
                &fixture.agent,
                "jobs_cancel_source",
                input(&fixture.owner, 1, 1, "cancel this exact turn"),
            )
            .unwrap();

        let owner = fixture.owner.clone();
        let mut agent = fixture.agent;
        let identity = agent.default_identity().unwrap();
        let scope = agent.journal_scope().unwrap();
        let execution_owner = agent.execution_binding().cloned();
        let canonical = format!("{}/t:1", execution_owner.as_ref().unwrap().canonical_ref());
        let context = aw_agent_core::ToolContext {
            actor: owner.owner.clone(),
            turn_id: 1,
            call_id: "jobs-cancel-call-1".into(),
            source: aw_agent_core::ToolSource::trusted_host(),
            effect: aw_agent_core::ToolEffect::Control,
            execution_site: "local".into(),
            cancellation: aw_agent_core::CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity,
            scope,
            execution_owner,
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };

        let running = owner.clone();
        let task = tokio::spawn(async move { running.run_once(&mut agent, |_| Ok(())).await });
        tokio::time::timeout(Duration::from_secs(3), entered.notified())
            .await
            .unwrap();
        let revision = owner
            .store
            .agent_public_revision(&owner.owner, &owner.session, &owner.branch)
            .unwrap();

        let other = canonical.replace("/t:1", "/t:2");
        assert!(matches!(
            owner.jobs_cancel_turn(&context, &other, 1, Some(revision)),
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            owner.jobs_cancel_turn(&context, &canonical, 1, Some(revision + 1)),
            Err(Error::Conflict("stale Agent revision"))
        ));
        assert!(owner.controls().unwrap().is_empty());
        assert!(!task.is_finished());
        let cancelled = owner
            .jobs_cancel_turn(&context, &canonical, 1, Some(revision))
            .unwrap();
        assert_eq!(cancelled.state, ActorControlState::Applied);
        assert_eq!(cancelled.admission.action, ActorControlAction::CancelTurn);
        assert_eq!(cancelled.admission.turn_id, 1);

        let router =
            crate::agent_jobs::Router::new(owner.store.clone(), owner.owner.clone(), 8).unwrap();
        let mut observe = context.clone();
        observe.effect = aw_agent_core::ToolEffect::Read;
        let projected = aw_tools_adapter::agent_jobs::AgentJobRouter::get(
            &router,
            &observe,
            aw_tools_adapter::agent_jobs::AgentJobGet {
                reference: canonical.clone(),
                revision: None,
                wait_ms: 0,
            },
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            projected.content.contains(" turn cancelling "),
            "applied cancel must project public Turn cancelling before settlement: {}",
            projected.content
        );
        assert!(!projected.content.contains("blocked"));

        let turn = tokio::time::timeout(Duration::from_secs(3), task)
            .await
            .unwrap()
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(turn.id, 1);
        assert_eq!(turn.outcome, aw_agent_core::Outcome::Cancelled);

        assert!(matches!(
            owner.jobs_cancel_turn(&context, &other, 1, Some(revision)),
            Err(Error::Denied(_))
        ));
        let duplicate = owner
            .jobs_cancel_turn(&context, &canonical, 1, Some(revision))
            .unwrap();
        assert_eq!(duplicate, cancelled);
        assert_eq!(owner.controls().unwrap().len(), 1);

        let mut changed = context.clone();
        changed.call_id = "jobs-cancel-call-2".into();
        assert!(owner
            .jobs_cancel_turn(&changed, &canonical, 1, Some(revision))
            .is_err());
        assert_eq!(owner.controls().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn host_agent_close_observes_native_custody_until_original_abandonment() {
        use aw_agent_core::{hooks::HookContinuationPort, runtime::HookCustody, HookFlow};
        use aw_agent_kernel::hook_contract::Stage;

        for resolved in [false, true] {
            let entered = Arc::new(tokio::sync::Notify::new());
            let fixture = setup(Some(entered.clone()));
            let owner = &fixture.owner;
            assert_eq!(owner.hook_custody().unwrap(), HookCustody::default());
            // Empty Hook custody cannot release an otherwise live Actor.
            assert!(fixture
                ._runtime
                .lock()
                .unwrap()
                .release(&owner.owner, owner.actor, Some(owner.epoch))
                .is_err());
            owner
                .submit(
                    &fixture.agent,
                    "native_close_custody",
                    input(owner, 1, 1, "native reservation custody"),
                )
                .unwrap();
            let canonical = fixture
                .agent
                .execution_binding()
                .unwrap()
                .canonical_ref()
                .to_owned();
            let mut agent = fixture.agent;
            let run_owner = owner.clone();
            let task = tokio::spawn(async move {
                run_owner
                    .run_once(&mut agent, |_| Ok(()))
                    .await
                    .unwrap()
                    .unwrap()
            });
            tokio::time::timeout(Duration::from_secs(3), entered.notified())
                .await
                .expect("original provider must enter before reserving native custody");
            // A trusted native reservation retains the original Turn identity
            // even after that Turn's normal close cancellation has settled.
            let (token, receiver) = owner.controller.reserve(1, Stage::Context).unwrap();
            if resolved {
                owner.resolve_hook(token, HookFlow::Next(None)).unwrap();
            }
            owner
                .cancel_active_turn_for_agent_close(17)
                .unwrap()
                .expect("original active Turn requires close cancellation");
            let turn = tokio::time::timeout(Duration::from_secs(3), task)
                .await
                .expect("original Turn must settle before terminal inspection")
                .unwrap();
            assert_eq!(turn.outcome, aw_agent_core::Outcome::Cancelled);
            // No Agent, active Turn or native implementation pin remains.
            // Even a sent resolution still belongs to the original guard.
            assert!(matches!(
                aw_extensions::ProcessWorkOwner::with_idle_work(owner, || Ok(())),
                Err(Error::Conflict("Actor still owns Input or Hook custody"))
            ));
            fixture
                ._runtime
                .lock()
                .unwrap()
                .record_state(
                    &owner.owner,
                    owner.actor,
                    Some(owner.epoch),
                    ActorState::Settled,
                )
                .unwrap();
            let closing = fixture
                .store
                .agent_request_close(&owner.owner, &canonical, None)
                .unwrap();
            assert_eq!(closing.lifecycle, aw_store::AgentLifecycle::Closing);
            assert!(owner.verify_rpc_state().is_err());
            let retained = HookCustody {
                unresolved_agent_hooks: usize::from(!resolved),
                resolved_agent_hooks: usize::from(resolved),
                ..HookCustody::default()
            };
            assert_eq!(owner.hook_custody().unwrap(), retained);
            assert!(matches!(
                tokio::time::timeout(Duration::from_secs(1), owner.wait_turn_quiescent())
                    .await
                    .expect("idle custody must refuse instead of waiting for a Turn notification"),
                Err(Error::Conflict(
                    "Agent Hook custody remains; inspect hook_custody before close"
                ))
            ));
            assert_eq!(owner.hook_custody().unwrap(), retained);
            assert_eq!(fixture.calls.load(Ordering::SeqCst), 1);

            owner.controller.abandon(token);
            drop(receiver);
            assert_eq!(owner.hook_custody().unwrap(), HookCustody::default());
            owner.wait_turn_quiescent().await.unwrap();
            fixture
                ._runtime
                .lock()
                .unwrap()
                .release(&owner.owner, owner.actor, Some(owner.epoch))
                .unwrap();
            assert!(owner.hook_custody().is_err());
        }
    }

    #[tokio::test]
    async fn host_agent_close_cancels_exact_active_turn_without_model_control_grant() {
        let pending = setup(None);
        pending
            .owner
            .submit(
                &pending.agent,
                "host_close_preclaim",
                input(&pending.owner, 1, 1, "never dispatch this"),
            )
            .unwrap();
        assert!(pending
            .owner
            .cancel_active_turn_for_agent_close(16)
            .unwrap()
            .is_none());
        assert_eq!(
            pending.owner.fact("host_close_preclaim").unwrap().state,
            InputAdmissionState::Rejected
        );
        pending.owner.wait_turn_quiescent().await.unwrap();

        let entered = Arc::new(tokio::sync::Notify::new());
        let fixture = setup(Some(entered.clone()));
        fixture
            .owner
            .submit(
                &fixture.agent,
                "host_close_source",
                input(&fixture.owner, 1, 1, "close this exact turn"),
            )
            .unwrap();

        let run_owner = fixture.owner.clone();
        let mut agent = fixture.agent;
        let task = tokio::spawn(async move {
            run_owner
                .run_once(&mut agent, |_| Ok(()))
                .await
                .unwrap()
                .unwrap()
        });
        tokio::time::timeout(Duration::from_secs(3), entered.notified())
            .await
            .expect("provider must enter before host close");

        let control = fixture
            .owner
            .cancel_active_turn_for_agent_close(17)
            .unwrap()
            .expect("active Turn needs one host close Control");
        assert_eq!(control.state, ActorControlState::Applied);
        assert_eq!(control.admission.action, ActorControlAction::CancelTurn);
        assert_eq!(control.admission.turn_id, 1);

        let turn = tokio::time::timeout(Duration::from_secs(3), task)
            .await
            .expect("host close cancellation must settle the active Turn")
            .unwrap();
        assert_eq!(turn.id, 1);
        assert_eq!(turn.outcome, aw_agent_core::Outcome::Cancelled);
        assert_eq!(fixture.owner.controls().unwrap().len(), 1);
        assert!(fixture
            .owner
            .cancel_active_turn_for_agent_close(17)
            .unwrap()
            .is_none());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn host_inputs_apply_same_turn_control_once_without_a_jobs_send_grant() -> Result<()> {
        use crate::prompts::Prompts;
        use aw_agent_core::input_history::View;
        use aw_store::{AgentInputAdd, AgentInputIntent};

        const MIXED: u64 = 3;
        for intent in [
            AgentInputIntent::Steer { turn: MIXED },
            AgentInputIntent::Interrupt { turn: MIXED },
        ] {
            let temp = PrivateTemp::new();
            let principal = PrincipalId::new("local")?;
            let store = SessionStore::open(&temp.0)?;
            let (session, branch) = store.create(
                &principal,
                "host control",
                StoredSessionBinding {
                    working_directory: temp.0.clone(),
                    tool_root: temp.0.clone(),
                    system_prompt: "system".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )?;
            // Newest-first dedup before filtering would erase the human prompt.
            let human = Source::new(Origin::Human);
            let automation = Source::new(Origin::Automation);
            let mut f = setup_bound(None, store.clone(), session.clone(), branch.clone(), 7);
            for source in [human.clone(), automation.clone()] {
                f.owner
                    .submit_bound_text_from(&f.agent, "continue", source)?;
                f.owner.run_once(&mut f.agent, |_| Ok(())).await?.unwrap();
            }
            drop(f);

            let calls = Arc::new(AtomicUsize::new(0));
            let mut f = setup_bound_with_tools(
                None,
                store,
                session,
                branch,
                8,
                model_host_grants(&["owner_only"]),
                Some(Arc::new(DurableSteerProvider {
                    calls: calls.clone(),
                })),
            );
            f.agent.register_host_tool(Arc::new(OwnerOnlyTool))?;
            let canonical = f
                .agent
                .execution_binding()
                .unwrap()
                .canonical_ref()
                .to_owned();
            let project = f.store.agent_get(&principal, &canonical)?.project_ref;
            let router = crate::agent_jobs::Router::new(f.store.clone(), principal.clone(), 8)?;
            router.register_live_owner(
                &canonical,
                f.owner.clone().with_control_source(human),
                f.agent.tool_binding_authority(),
            )?;
            let service = aw_host::Service::from_store(f.store.clone());
            let inputs = service.inputs(&router);
            let context =
                aw_host::CallContext::from_trusted_host(&principal, &canonical, &project)?;
            let (_, handle) = f
                .store
                .activate(&principal, &f.owner.session, &f.owner.branch)?;
            let client = handle.inputs(f.owner.epoch.get())?;
            f.owner
                .submit_bound_text_from(&f.agent, "start", automation)?;

            // Only a Read is granted. The host supplies control independently
            // while the original Tool intent is journaled.
            let mut published = None;
            let turn = f
                .owner
                .run_once(&mut f.agent, |event| {
                    if let AgentEvent::ToolStarted { turn_id: MIXED, .. } = event {
                        let added = inputs.add_keyed(
                            &context,
                            "stage",
                            ".",
                            &[AgentInputAdd {
                                text: "replace".into(),
                                intent: intent.clone(),
                                before: None,
                                after: None,
                            }],
                            inputs.plan(&context, ".")?.revision,
                        )?;
                        let rev = added.resulting_revision.unwrap();
                        // Reject publication at the last boundary. The real Step
                        // must still have its only pending slot and ordinal 2.
                        use aw_host::service::InputOwner;
                        let aw_store::HostAgentInputSendStart::Prepared(attempt) =
                            f.store.host_inputs_prepare_send(
                                &principal, &canonical, &canonical, "reject", None, rev,
                            )?
                        else {
                            panic!("unexpected replay")
                        };
                        let attempt = f.owner.binding().bind(&principal, *attempt)?;
                        let refused =
                            f.owner
                                .publish_control(attempt.control().unwrap(), |segment| {
                                    assert_eq!(segment.ordinal, 2);
                                    Err::<(), _>(Error::Conflict("fixture publication refused"))
                                });
                        assert!(matches!(
                            refused,
                            Err((Error::Conflict("fixture publication refused"), None))
                        ));
                        f.store.agent_inputs_abort_send(
                            &attempt,
                            false,
                            "fixture publication refused",
                        )?;
                        let sent = inputs.send_keyed(&context, "publish", ".", None, rev)?;
                        let accepted =
                            sent.control_fact(&f.store, &principal, &f.owner.session, &intent)?;
                        assert_eq!(accepted.state, AuthoritySteerState::Accepted);
                        assert_eq!(accepted.segment_ordinal, Some(2));
                        assert!(!serde_json::to_string(&accepted)
                            .unwrap()
                            .contains("replace"));
                        assert!(handle
                            .control_delivery("stage", "publish", &intent)?
                            .is_pending());
                        published = Some((rev, sent, accepted));
                    }
                    Ok(())
                })
                .await?
                .unwrap();
            assert_eq!(turn.id, MIXED);
            assert_eq!(turn.outcome, aw_agent_core::Outcome::Completed);
            assert_eq!(turn.answer, "replace");
            assert_eq!(turn.invocations.len(), 2);
            assert_eq!(calls.load(Ordering::SeqCst), 2);
            assert_eq!(turn.tool_records.len(), 1);
            assert_eq!(turn.tool_records[0].call.name, "owner_only");
            assert_eq!(
                turn.tool_records[0].status,
                aw_agent_core::ToolStatus::Succeeded
            );
            assert!(turn
                .context_messages
                .iter()
                .any(|m| m.role == Role::User && m.content == "replace"));

            let (rev, sent, accepted) = published.unwrap();
            let replay = inputs.send_keyed(&context, "publish", ".", None, rev)?;
            assert_eq!(replay, sent);
            let applied = replay.control_fact(&f.store, &principal, &f.owner.session, &intent)?;
            assert_eq!(applied.request, accepted.request);
            assert_eq!(applied.state, AuthoritySteerState::Applied);
            assert_eq!(applied.segment_ordinal, Some(2));
            assert_eq!(applied.segment_fingerprint, accepted.segment_fingerprint);
            assert!(!serde_json::to_string(&applied).unwrap().contains("replace"));
            assert!(inputs.plan(&context, ".")?.items.is_empty());
            let delivery = client
                .wait_control(
                    "stage",
                    "publish",
                    &intent,
                    &aw_agent_core::CancellationToken::new(),
                )
                .await?;
            assert_eq!(delivery.state, applied.state);
            assert_eq!(delivery.progress.unwrap().responses, 1);
            assert!(client
                .control_delivery("stage", "reject", &intent)
                .await
                .is_err());
            let follow = client
                .stage(aw_agent_core::Input::follow_up("later"), "later-add")
                .await?;
            let writer = context.with_agent_state_writer_epoch(f.owner.epoch.get());
            assert!(inputs
                .send_draft(&context, &client, &follow, "later-send")
                .is_err());
            let queued = inputs.send_draft(&writer, &client, &follow, "later-send")?;
            assert_eq!(
                queued,
                inputs.send_draft(&writer, &client, &follow, "later-send")?
            );
            drop((client, handle));
            let view = f
                .store
                .open(&principal, &f.owner.session, &f.owner.branch)?
                .view()?;
            drop((f, router, service));
            let store = SessionStore::open(&temp.0)?;
            let (_, handle) = store.activate(&principal, &view.session.id, &view.branch.id)?;
            let (history, sources) = handle.read_owned_input_history()?;
            let turns = &history.turns;
            assert_eq!(turns.len(), 3);
            assert_eq!(turns[2].id, MIXED);
            assert_eq!(turns[2].answer, "replace");

            let mine = View::Mine(principal.as_str());
            assert_eq!(sources.recall(turns, mine, 2), ["continue", "replace"]);
            assert!(sources.recall(turns, View::Mine("other"), 2).is_empty());
            assert_eq!(sources.recall(turns, View::UserTurns, 2), ["continue"]);
            let (recent, more) = Prompts::Mine.recent(&sources, turns, principal.as_str(), "");
            assert!(!more);
            assert_eq!(
                recent
                    .iter()
                    .map(|input| (input.turn.id, input.text))
                    .collect::<Vec<_>>(),
                [(MIXED, "replace"), (1, "continue")]
            );
            assert_eq!(
                sources
                    .select(turns, View::All)
                    .map(|input| (input.turn.id, input.text, input.source.origin()))
                    .collect::<Vec<_>>(),
                [
                    (1, "continue", Origin::Human),
                    (2, "continue", Origin::Automation),
                    (MIXED, "start", Origin::Automation),
                    (MIXED, "replace", Origin::Human),
                ]
            );
            assert_eq!(
                serde_json::to_value(turns).unwrap(),
                serde_json::to_value(&view.history.turns).unwrap()
            );

            // A fresh native Agent searches the incorporated update, not the
            // automated opening. Search narrows the preview, not recall.
            let cold = setup_bound(None, store, view.session, view.branch, 9);
            let agent = &cold.agent;
            let (filter, search) = Prompts::query("human replace").unwrap();
            let (preview, _) = filter.recent(
                agent.input_history(),
                agent.turns(),
                agent.actor().as_str(),
                search,
            );
            assert_eq!(preview.len(), 1);
            assert_eq!((preview[0].turn.id, preview[0].text), (MIXED, "replace"));
            assert_eq!(filter.recall(Some(agent)), ["continue", "replace"]);
            assert_eq!(cold.calls.load(Ordering::SeqCst), 0);
        }
        Ok(())
    }

    #[tokio::test]
    async fn aw_p6_9d1_exact_original_running_turn_fences_forged_model_context() {
        let started = Arc::new(tokio::sync::Notify::new());
        let fixture = setup(Some(started.clone()));
        fixture
            .owner
            .submit(
                &fixture.agent,
                "auth_current",
                input(&fixture.owner, 1, 1, "current"),
            )
            .unwrap();
        let owner = fixture.owner.clone();
        let ctx = aw_agent_core::ToolContext {
            actor: owner.owner.clone(),
            turn_id: 1,
            call_id: "host-direct".into(),
            source: aw_agent_core::ToolSource::trusted_host(),
            effect: aw_agent_core::ToolEffect::Unknown,
            execution_site: "local".into(),
            cancellation: aw_agent_core::CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: fixture.agent.default_identity().unwrap(),
            scope: fixture.agent.journal_scope().unwrap(),
            execution_owner: None,
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        assert!(
            owner.verify_model_observation(&ctx).is_err(),
            "Accepted but undispatched Input is not an active model Tool context"
        );
        let mut agent = fixture.agent;
        let active = owner.clone();
        let task = tokio::spawn(async move { active.run_once(&mut agent, |_| Ok(())).await });
        tokio::time::timeout(Duration::from_secs(3), started.notified())
            .await
            .unwrap();
        assert!(
            owner.verify_model_observation(&ctx).is_ok(),
            "original immutable Dispatching Input and actual active Runtime must match"
        );
        let mut forged = ctx.clone();
        forged.turn_id = 2;
        assert!(owner.verify_model_observation(&forged).is_err());
        forged = ctx.clone();
        forged.execution_site = "untrusted:other".into();
        assert!(owner.verify_model_observation(&forged).is_err());
        forged = ctx.clone();
        forged.scope = Some(aw_agent_core::InvocationScope {
            session_id: "s_foreign".into(),
            branch_id: owner.branch.clone(),
        });
        assert!(owner.verify_model_observation(&forged).is_err());
        forged = ctx.clone();
        forged.actor = PrincipalId::new("forged").unwrap();
        assert!(owner.verify_model_observation(&forged).is_err());
        forged = ctx.clone();
        forged.identity.actor = PrincipalId::new("forged").unwrap();
        assert!(owner.verify_model_observation(&forged).is_err());
        forged = ctx.clone();
        forged.cancellation.cancel();
        assert!(owner.verify_model_observation(&forged).is_err());
        task.abort();
        let _ = task.await;
        assert!(
            owner.verify_model_observation(&ctx).is_err(),
            "abandoned paid attempt cannot be observed after original Unknown"
        );
    }

    #[cfg(unix)]
    #[test]
    fn aw_p6_8b_host_secret_service_requires_live_generation_and_trusted_manifest() {
        use aw_ui_extension::settings::{
            SettingDefinition, SettingKind, SettingValue, SettingsRegistry,
        };
        use std::os::unix::fs::DirBuilderExt;
        let root = std::env::temp_dir().join(format!(
            "aw-p6-8b-host-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .unwrap();
        let fixture = setup_with_store(None, SessionStore::open(&root).unwrap());
        let registry = SettingsRegistry::new([
            SettingDefinition {
                extension: "trusted.vault".into(),
                name: "credential".into(),
                kind: SettingKind::Secret { max_bytes: 64 },
                default: None,
                description: String::new(),
            },
            SettingDefinition {
                extension: "trusted.vault".into(),
                name: "display".into(),
                kind: SettingKind::Boolean,
                default: Some(SettingValue::Boolean(false)),
                description: String::new(),
            },
        ])
        .unwrap();
        assert!(crate::extension_secrets::set(
            &fixture.store,
            &fixture.owner,
            &registry,
            "trusted.vault",
            "display",
            None,
            b"not-a-secret"
        )
        .is_err());
        assert!(crate::extension_secrets::set(
            &fixture.store,
            &fixture.owner,
            &registry,
            "forged",
            "credential",
            None,
            b"unregistered"
        )
        .is_err());
        let placed = crate::extension_secrets::set(
            &fixture.store,
            &fixture.owner,
            &registry,
            "trusted.vault",
            "credential",
            None,
            b"bound_owner_private",
        )
        .unwrap();
        assert_eq!(placed.revision, 1);
        assert!(placed.configured);
        let other_store = SessionStore::in_memory().unwrap();
        assert!(matches!(
            crate::extension_secrets::read(
                &other_store,
                &fixture.owner,
                &registry,
                "trusted.vault",
                "credential"
            ),
            Err(Error::Denied("live Agent Service belongs to another Store"))
        ));
        assert_eq!(
            crate::extension_secrets::read(
                &fixture.store,
                &fixture.owner,
                &registry,
                "trusted.vault",
                "credential"
            )
            .unwrap()
            .as_slice(),
            b"bound_owner_private"
        );
        assert_eq!(
            crate::extension_secrets::list(&fixture.store, &fixture.owner, &registry)
                .unwrap()
                .len(),
            1
        );
        assert!(!serde_json::to_string(&placed)
            .unwrap()
            .contains("bound_owner_private"));
        assert!(!serde_json::to_string(&placed).unwrap().contains("sec_"));
        fixture
            ._runtime
            .lock()
            .unwrap()
            .record_state(
                &fixture.owner.owner,
                fixture.owner.actor,
                Some(fixture.owner.epoch),
                ActorState::Settled,
            )
            .unwrap();
        assert!(
            crate::extension_secrets::read(
                &fixture.store,
                &fixture.owner,
                &registry,
                "trusted.vault",
                "credential"
            )
            .is_err(),
            "terminal Actor cannot retain secret access"
        );
        assert!(crate::extension_secrets::set(
            &fixture.store,
            &fixture.owner,
            &registry,
            "trusted.vault",
            "credential",
            Some(1),
            b"forbidden"
        )
        .is_err());
        drop(fixture);
        std::fs::remove_dir_all(root).unwrap();
    }
}
