//! Single hosted Agent control service over Runtime/Actor/Message/Envelope.
//! No independent model/tool loop, remote actor daemon or unjournaled steering.
//! The caller owns the one Agent; only the established TurnJournal can persist
//! an accepted/settled model or external effect.
use crate::{
    agent::{Agent, AgentEvent},
    journal::JournalFuture,
    runtime::{BoundaryDecision, Delivery, HostRuntime, PendingInputEdit},
    tool::ToolBindingSnapshot,
    AgentExecutionBinding, CancellationToken, Error, PrincipalId, Result, ToolContext, Turn,
};
use aw_agent_kernel::{
    actor::{ActorKey, ActorState},
    message::ActorMessage,
};
use sha2::{Digest, Sha256};
use std::{
    num::NonZeroU64,
    sync::{Arc, Mutex, TryLockError},
};
use tokio::sync::watch;

/// Called at the only safe boundaries: pre-model dispatch, and after a
/// provider result has been journaled but before a new tool batch intent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorityUpdate {
    pub segment: crate::AuthoritySegment,
    pub input: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentGatePoint {
    BeforeModel,
    BeforeToolBatch,
}
pub trait AgentStepGate: Send + Sync {
    /// Prove child/depth ceilings through the original live Actor Envelope.
    /// Custom gates must opt in; a successful ordinary checkpoint is not proof.
    fn validate_harness_budget(&self, _limits: aw_agent_kernel::envelope::Budget) -> Result<()> {
        Err(Error::Denied(
            "Actor gate does not support frozen harness limits",
        ))
    }

    /// Opt in only if this gate's peer authority is exactly the delegated
    /// controller. A gate with independent revocation cannot delegate it.
    fn peer_tool_observation_source(&self) -> Result<PeerToolObservationSource<'_>> {
        Err(Error::Denied(
            "Actor gate cannot capture peer tool evidence",
        ))
    }

    /// Share this *live* host-owned gate with the in-flight ToolContext.
    /// Custom gates must explicitly opt in; no cached allow list or grant.
    /// A gated tool dispatch fails closed if it cannot clone its gate.
    fn shared_gate(&self) -> Result<Arc<dyn AgentStepGate>> {
        Err(Error::Denied(
            "Actor tool gate cannot be safely shared with tool dispatch",
        ))
    }

    /// Current authenticated authority boundary for this exact Turn. This is
    /// evidence only; ToolPolicy/Envelope/Session checks remain authoritative.
    fn authority_segment(&self, _turn_id: u64) -> Result<Option<crate::AuthoritySegment>> {
        Ok(None)
    }

    /// Private attribution for the exact admitted boundary. Not a grant or
    /// evidence of consent. Unattributed boundaries stay unknown.
    fn input_source(
        &self,
        _turn: u64,
        _segment: &crate::AuthoritySegment,
    ) -> crate::input_history::Source {
        crate::input_history::Source::default()
    }

    /// Consume at most one already-authenticated, host-custodied same-Turn
    /// steering boundary at a safe Agent Step boundary.
    fn take_authority_update(
        &self,
        _turn_id: u64,
        _round: u32,
        _point: AgentGatePoint,
    ) -> Result<Option<AuthorityUpdate>> {
        Ok(None)
    }

    fn checkpoint<'a>(
        &'a self,
        turn_id: u64,
        round: u32,
        point: AgentGatePoint,
    ) -> JournalFuture<'a, ()>;
    /// Exact source/effect Envelope enforcement at EVERY model-visible tool
    /// advertisement, actual dispatch and post-effect disclosure.
    fn hook_continuation_port(&self) -> Option<&dyn crate::hooks::HookContinuationPort> {
        None
    }
    fn allow_tool(
        &self,
        name: &str,
        source: &crate::ToolSource,
        effect: &crate::ToolEffect,
    ) -> Result<()>;

    /// Synchronous effect commit under the current Actor's authority lock.
    /// Default fails closed: a check-then-commit fallback would race revocation.
    /// No awaiting or cross-service callbacks may occur inside this closure.
    fn with_authorized_tool_commit(
        &self,
        _name: &str,
        _source: &crate::ToolSource,
        _effect: &crate::ToolEffect,
        _commit: &mut dyn FnMut() -> Result<()>,
    ) -> Result<()> {
        Err(Error::Denied(
            "Actor gate cannot serialize this effect with revocation",
        ))
    }

    /// Multiple exact grants must be observed at the same authority commit.
    /// Existing custom gates continue to support their original single-tool
    /// path; they must opt in to atomic constructor/peer conjunction.
    fn with_authorized_tool_commits(
        &self,
        bindings: &[&crate::tool::ToolBindingSnapshot],
        commit: &mut dyn FnMut() -> Result<()>,
    ) -> Result<()> {
        match bindings {
            [binding] => self.with_authorized_tool_commit(
                &binding.name,
                &binding.source,
                &binding.effect,
                commit,
            ),
            _ => Err(Error::Denied(
                "Actor gate cannot serialize combined tool authority",
            )),
        }
    }
}

/// Optional host-only live owner epoch fence. The implementation must query
/// the current authoritative *durable* Workspace writer state, not cached
/// ActorKey or an RPC-supplied generation. It is independent of hooks and
/// never disables mandatory ToolPolicy, Session journal or paid receipts.
pub trait WriterEpochFence: Send + Sync {
    fn verify(&self) -> Result<()>;
}
#[cfg(feature = "realtime")]
pub mod realtime;
mod session;
pub mod watcher;

enum Claim<'a> {
    Next(Option<&'a crate::TurnOptions>),
    Resume(&'a crate::Checkpoint, &'a str),
    Immediate(NonZeroU64, String, &'a crate::TurnOptions),
}
pub use session::{
    ApprovalDecision, BoundApprovals, BoundInputs, HookedController, Session, SessionAccess,
    SessionApprovals, SessionInputs, SessionJournal, TurnDrive,
};

pub type ClaimedInputVerification<'a> = dyn Fn(&ActorMessage, u64) -> Result<()> + Send + Sync + 'a;

/// Capture-only borrow. A delegating gate cannot expose the controller's
/// control methods, return cached evidence, or substitute the requested tool.
pub struct PeerToolObservationSource<'a>(&'a AgentSessionController);

impl PeerToolObservationSource<'_> {
    pub(crate) fn capture(
        self,
        ctx: &ToolContext,
        binding: &ToolBindingSnapshot,
    ) -> Result<PeerToolObservation> {
        let controller = self.0;
        let owner = ctx.execution_owner.as_ref().ok_or(Error::Denied(
            "Actor observation needs an exact Agent execution binding",
        ))?;
        if ctx.actor != controller.principal
            || ctx.identity.actor != ctx.actor
            || ctx.scope.as_ref().is_some_and(|scope| {
                scope.session_id != owner.session_id() || scope.branch_id != owner.branch_id()
            })
            || (controller.writer_epoch.is_some()
                && (controller.writer_fence.is_none() || ctx.scope.is_none()))
        {
            return Err(Error::Denied(
                "peer tool invocation does not match Actor binding",
            ));
        }
        // May enter the Store; never retain this callback or call it under the runtime lock.
        controller.verify_writer_fence()?;
        controller.with_runtime(|runtime| {
            let revision = runtime
                .envelope(
                    &controller.principal,
                    controller.actor,
                    controller.writer_epoch,
                )?
                .revision();
            let observation = PeerToolObservation {
                runtime: controller.runtime.clone(),
                incarnation: controller.runtime_incarnation,
                actor: controller.actor,
                principal: controller.principal.clone(),
                epoch: controller.writer_epoch,
                owner: owner.clone(),
                binding: binding.clone(),
                revision,
            };
            observation.check_runtime(runtime)?;
            Ok(observation)
        })
    }
}

/// Read-only, process-local Actor/Envelope evidence. Not a ToolPolicy grant,
/// durable writer proof, or serialization boundary for an effect.
pub struct PeerToolObservation {
    runtime: Arc<Mutex<HostRuntime>>,
    incarnation: u64,
    actor: ActorKey,
    principal: PrincipalId,
    epoch: Option<NonZeroU64>,
    owner: AgentExecutionBinding,
    binding: ToolBindingSnapshot,
    revision: u64,
}

impl PeerToolObservation {
    /// Process-local cursor discriminator only. No addresses or transferable proof.
    pub fn fingerprint(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"aw-peer-tool-observation-v1\0");
        let actor = self.actor;
        for n in [
            self.incarnation,
            actor.runtime.id.get(),
            actor.runtime.generation.get(),
            actor.id.get(),
            actor.generation.get(),
            self.revision,
            self.writer_epoch().unwrap_or(0),
            self.binding.registry_revision,
            self.binding.authority_revision,
            self.binding.source.epoch,
        ] {
            hash.update(n.to_be_bytes());
        }
        for s in [
            self.principal.as_str(),
            self.owner.session_id(),
            self.owner.branch_id(),
            self.owner.canonical_ref(),
            &self.binding.execution_site,
            &self.binding.name,
            self.binding.source.kind_label(),
            &self.binding.source.id,
        ] {
            hash.update((s.len() as u64).to_be_bytes());
            hash.update(s.as_bytes());
        }
        hash.update([
            self.binding.effect.clone() as u8,
            self.binding.claim_route.map_or(0, |route| 1 + route as u8),
        ]);
        hash.finalize().into()
    }

    /// When present the caller must check this epoch in the Store page proof.
    pub fn writer_epoch(&self) -> Option<u64> {
        self.epoch.map(NonZeroU64::get)
    }

    /// After the Store proof: no writer fence, custom gate, or blocking lock.
    pub fn check_current(&self) -> Result<()> {
        let runtime = self.runtime.try_lock().map_err(|e| match e {
            TryLockError::WouldBlock => Error::Conflict("Actor runtime busy"),
            TryLockError::Poisoned(_) => Error::Storage("Actor runtime lock poisoned"),
        })?;
        self.check_runtime(&runtime)
    }

    // The runtime binds the Session; the immutable host execution binding
    // identifies its branch. Registry/policy checks stay with the caller.
    fn check_runtime(&self, runtime: &HostRuntime) -> Result<()> {
        if self.incarnation != runtime.incarnation() {
            return Err(Error::Denied("observed Actor runtime was replaced"));
        }
        let actor = runtime.actor(&self.principal, self.actor, self.epoch)?;
        let env = runtime.envelope(&self.principal, self.actor, self.epoch)?;
        let session = runtime.session_binding(&self.principal, self.actor, self.epoch)?;
        let binding = &self.binding;
        if !matches!(actor.state, ActorState::Running | ActorState::Waiting)
            || actor.envelope_revision.get() != self.revision
            || env.revision() != self.revision
            || env.actor() != self.principal.as_str()
            || env.site() != binding.execution_site
            || session.session_id() != self.owner.session_id()
            || !crate::tool::envelope_permits_tool(
                env,
                &binding.name,
                &binding.source,
                &binding.effect,
            )
        {
            return Err(Error::Denied(
                "observed Actor lacks exact active peer tool binding",
            ));
        }
        Ok(())
    }
}

type InputSources =
    dyn Fn(u64, &crate::AuthoritySegment) -> crate::input_history::Source + Send + Sync;

/// Explicitly authenticated local owner binding; caller must still own the
/// existing Agent and a current Session writer lease. Other hosts/clients
/// cannot deserialize or invent this controller from a display label.
#[derive(Clone)]
pub struct AgentSessionController {
    runtime: Arc<Mutex<HostRuntime>>,
    principal: PrincipalId,
    actor: ActorKey,
    writer_epoch: Option<NonZeroU64>,
    writer_fence: Option<Arc<dyn WriterEpochFence>>,
    input_sources: Option<Arc<InputSources>>,
    wake: watch::Sender<u64>,
    runtime_incarnation: u64,
}
impl AgentSessionController {
    pub fn new(
        runtime: Arc<Mutex<HostRuntime>>,
        principal: PrincipalId,
        actor: ActorKey,
        writer_epoch: Option<NonZeroU64>,
    ) -> Result<Self> {
        let guard = runtime
            .lock()
            .map_err(|_| Error::Storage("Actor runtime lock poisoned"))?;
        guard.actor(&principal, actor, writer_epoch)?;
        let runtime_incarnation = guard.incarnation();
        drop(guard);
        let (wake, _) = watch::channel(0);
        Ok(Self {
            runtime,
            principal,
            actor,
            writer_epoch,
            writer_fence: None,
            input_sources: None,
            wake,
            runtime_incarnation,
        })
    }
    /// Resolve private attribution from this host's already verified submissions.
    /// Unknown or missing evidence must return the default source.
    pub fn with_input_sources(
        mut self,
        resolve: impl Fn(u64, &crate::AuthoritySegment) -> crate::input_history::Source
            + Send
            + Sync
            + 'static,
    ) -> Self {
        self.input_sources = Some(Arc::new(resolve));
        self
    }

    /// Attach an authenticated durable writer epoch fence to an otherwise
    /// Session-bound Actor. Never derived from the tool/model/client request.
    pub fn with_writer_fence(mut self, fence: Arc<dyn WriterEpochFence>) -> Result<Self> {
        fence.verify()?;
        if self.writer_epoch.is_none() {
            return Err(Error::Denied(
                "durable writer fence needs a nonzero Actor writer epoch",
            ));
        }
        self.writer_fence = Some(fence);
        Ok(self)
    }
    fn verify_writer_fence(&self) -> Result<()> {
        if let Some(fence) = &self.writer_fence {
            fence.verify()?;
        }
        Ok(())
    }
    fn with_runtime<T>(&self, f: impl FnOnce(&mut HostRuntime) -> Result<T>) -> Result<T> {
        let mut guard = self
            .runtime
            .lock()
            .map_err(|_| Error::Storage("Actor runtime lock poisoned"))?;
        // A replacement Runtime can reuse every public key, including a claimed Turn ID.
        self.require_incarnation(&guard)?;
        f(&mut guard)
    }
    fn changed(&self) {
        self.wake.send_modify(|n| *n = n.wrapping_add(1));
    }
    /// Current ActorKey generation/Envelope and Session writer remain valid.
    /// Host-only; no permission is derived from a deserialized string.
    pub fn verify_current_binding(&self) -> Result<()> {
        self.verify_writer_fence()?;
        self.with_runtime(|runtime| {
            self.active_envelope(runtime)?;
            runtime.session_binding(&self.principal, self.actor, self.writer_epoch)?;
            Ok(())
        })
    }

    /// Owner only: this Actor's own residence was lost, not an external callback.
    /// Pass the exact claimed Turn, or None only when idle. Revocation is local:
    /// never wait for a durable writer or turn uncertainty into a receipt.
    pub fn fence_lost_residence(&self, claimed_turn: Option<u64>) -> Result<()> {
        self.with_runtime(|runtime| {
            if let Some(turn) = claimed_turn {
                let state = runtime
                    .actor(&self.principal, self.actor, self.writer_epoch)?
                    .state;
                if state.terminal() && state != ActorState::Unknown {
                    return Err(Error::Conflict("Actor already terminated"));
                }
                // Validate the exact claim before fencing; a dropped driver may
                // already have marked it uncertain. Never remove or requeue it.
                runtime.finish_claim(
                    &self.principal,
                    self.actor,
                    self.writer_epoch,
                    turn,
                    false,
                )?;
            } else if runtime
                .active_input(&self.principal, self.actor, self.writer_epoch)?
                .is_some()
            {
                return Err(Error::Conflict("residence loss requires the claimed Turn"));
            }
            runtime.record_state(
                &self.principal,
                self.actor,
                self.writer_epoch,
                ActorState::Unknown,
            )
        })?;
        self.changed();
        Ok(())
    }

    fn active_envelope<'r>(
        &self,
        runtime: &'r HostRuntime,
    ) -> Result<&'r aw_agent_kernel::envelope::Envelope> {
        let actor = runtime.actor(&self.principal, self.actor, self.writer_epoch)?;
        if !matches!(actor.state, ActorState::Running | ActorState::Waiting) {
            return Err(Error::Denied("RPC Actor generation is not an active owner"));
        }
        runtime.envelope(&self.principal, self.actor, self.writer_epoch)
    }

    fn try_runtime(&self) -> Result<std::sync::MutexGuard<'_, HostRuntime>> {
        self.runtime.try_lock().map_err(|err| match err {
            TryLockError::WouldBlock => Error::Conflict("Actor runtime busy"),
            TryLockError::Poisoned(_) => Error::Storage("Actor runtime lock poisoned"),
        })
    }

    fn require_incarnation(&self, runtime: &HostRuntime) -> Result<()> {
        if runtime.incarnation() != self.runtime_incarnation {
            return Err(Error::Denied("Actor runtime was replaced"));
        }
        Ok(())
    }

    /// Hold all live Actors idle through one synchronous host publication.
    /// Includes deferred messages and resolved but unconsumed continuations.
    /// The caller must fence the durable writers and not re-enter any Runtime.
    pub fn with_idle_actors<T>(actors: &[&Self], publish: impl FnOnce() -> Result<T>) -> Result<T> {
        use std::collections::{btree_map::Entry, BTreeMap};

        if actors.is_empty() {
            return Err(Error::Denied("expected a live Actor"));
        }
        // Writer callbacks can enter the Store. Run them before taking any Runtime.
        for actor in actors {
            actor.verify_writer_fence()?;
        }
        let mut runtimes = BTreeMap::new();
        for actor in actors {
            // Different Actors can share the same Runtime mutex.
            let runtime = match runtimes.entry(Arc::as_ptr(&actor.runtime)) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(actor.try_runtime()?),
            };
            actor.require_incarnation(runtime)?;
            actor.active_envelope(runtime)?;
            if runtime.has_work(&actor.principal, actor.actor, actor.writer_epoch)? {
                return Err(Error::Conflict("Actor still owns Input or Hook custody"));
            }
        }
        publish()
    }

    /// Serialize one attached host effect with replacement or revocation of
    /// its original Actor. The caller fences ToolPolicy and the durable writer
    /// through the synchronous commit, which must not re-enter this controller.
    pub fn with_bound_tool_commit<T>(
        &self,
        principal: &PrincipalId,
        owner: &AgentExecutionBinding,
        binding: &ToolBindingSnapshot,
        commit: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        self.with_bound_tool_commits(principal, owner, &[binding], commit)
    }

    /// Conjoin visible controls and producer grants in one immutable Actor Envelope.
    pub fn with_bound_tool_commits<T>(
        &self,
        principal: &PrincipalId,
        owner: &AgentExecutionBinding,
        bindings: &[&ToolBindingSnapshot],
        commit: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        if principal != &self.principal
            || self.writer_epoch.is_none()
            || self.writer_fence.is_none()
        {
            return Err(Error::Denied(
                "attached tool control requires its original writer and principal",
            ));
        }
        self.verify_writer_fence()?;
        let runtime = self.try_runtime()?;
        self.require_incarnation(&runtime)?;
        let envelope = self.active_envelope(&runtime)?;
        let session = runtime.session_binding(principal, self.actor, self.writer_epoch)?;
        if session.session_id() != owner.session_id()
            || envelope.actor() != principal.as_str()
            || bindings.is_empty()
            || bindings.iter().any(|binding| {
                envelope.site() != binding.execution_site
                    || !crate::tool::envelope_permits_tool(
                        envelope,
                        &binding.name,
                        &binding.source,
                        &binding.effect,
                    )
            })
        {
            return Err(Error::Denied(
                "attached Actor lacks the bound tool authority",
            ));
        }
        commit()
    }

    /// Host-only pre-admission validation. This checks current exact Actor
    /// Envelope and real Agent journal; it never mints a Session/tool grant.
    pub fn validate_agent_binding(&self, agent: &Agent) -> Result<()> {
        self.check_agent_binding(agent)
    }
    fn check_agent_binding(&self, agent: &Agent) -> Result<()> {
        self.verify_writer_fence()?;
        if agent.reviews_answer() {
            return Err(Error::Unavailable(
                "finish review requires direct text execution",
            ));
        }
        if agent.actor() != &self.principal
            || (agent.has_default_account() && agent.default_identity()?.actor != self.principal)
        {
            return Err(Error::Denied(
                "Agent provider account owner differs from controller",
            ));
        }
        let env = self.with_runtime(|r| {
            Ok(r.envelope(&self.principal, self.actor, self.writer_epoch)?
                .clone())
        })?;
        // A site transfer creates a new Actor with a new, explicit Envelope;
        // the Runtime's root site is not this child's execution-site grant.
        if agent.tool_execution_site() != env.site() {
            return Err(Error::Denied(
                "Agent tool site differs from child's authenticated Envelope",
            ));
        }
        agent.validate_runtime_envelope(&env)?;
        let journal = agent.journal_scope()?;
        let session = self
            .with_runtime(|r| r.session_binding(&self.principal, self.actor, self.writer_epoch))?;
        if agent.is_journaled() {
            match journal {
                Some(ref scope) if scope.session_id == session.session_id() => {}
                _ => {
                    return Err(Error::Denied(
                        "journaled Agent must match exact bound Session",
                    ))
                }
            }
        } else if self.writer_epoch.is_some() {
            return Err(Error::Denied(
                "durable writer-bound Actor requires a real Agent journal",
            ));
        }
        Ok(())
    }
    /// Host-only same-Turn steer admission. Durable hosts must custody the
    /// steering input before calling this method; this only stages it in the
    /// current Runtime until the next safe Agent Step boundary.
    pub fn admit_authority_steer(
        &self,
        turn_id: u64,
        boundary_id: &str,
        input: &str,
    ) -> Result<crate::AuthoritySegment> {
        self.verify_writer_fence()?;
        let segment = self.with_runtime(|runtime| {
            runtime.admit_authority_steer(
                &self.principal,
                self.actor,
                self.writer_epoch,
                turn_id,
                boundary_id,
                input,
            )
        })?;
        self.changed();
        Ok(segment)
    }

    /// Host Control: prepare durable custody before this call. Pass
    /// participant evidence for a transition; None retains current authority.
    /// Commit the exact staged segment under the original Runtime lock,
    /// then expose it to the next Step. The callback may perform only the
    /// original short durable acceptance, never reenter the Runtime.
    pub fn admit_committed_authority_update<R>(
        &self,
        turn_id: u64,
        boundary: crate::AuthorityBoundaryKind,
        boundary_id: &str,
        input: &str,
        evidence: impl Into<Option<crate::AuthoritySegmentEvidence>>,
        commit: impl FnOnce(&crate::AuthoritySegment) -> Result<R>,
    ) -> Result<R> {
        let evidence = evidence.into();
        self.verify_writer_fence()?;
        let result = self.with_runtime(|runtime| {
            self.active_envelope(runtime)?;
            runtime.admit_authority_update_committed(
                crate::runtime::AuthorityUpdateRequest {
                    principal: &self.principal,
                    key: self.actor,
                    epoch: self.writer_epoch,
                    turn: turn_id,
                    boundary_kind: boundary,
                    boundary_id,
                    input,
                    replacement_evidence: evidence,
                },
                commit,
            )
        })?;
        self.changed();
        Ok(result)
    }

    pub fn admit_authority_steer_with_evidence(
        &self,
        turn_id: u64,
        boundary_id: &str,
        input: &str,
        evidence: crate::AuthoritySegmentEvidence,
    ) -> Result<crate::AuthoritySegment> {
        self.verify_writer_fence()?;
        let segment = self.with_runtime(|runtime| {
            runtime.admit_authority_update(crate::runtime::AuthorityUpdateRequest {
                principal: &self.principal,
                key: self.actor,
                epoch: self.writer_epoch,
                turn: turn_id,
                boundary_kind: crate::AuthorityBoundaryKind::Steer,
                boundary_id,
                input,
                replacement_evidence: Some(evidence),
            })
        })?;
        self.changed();
        Ok(segment)
    }

    pub fn admit_authority_interrupt(
        &self,
        turn_id: u64,
        boundary_id: &str,
        input: &str,
    ) -> Result<crate::AuthoritySegment> {
        self.verify_writer_fence()?;
        let segment = self.with_runtime(|runtime| {
            runtime.admit_authority_interrupt(
                &self.principal,
                self.actor,
                self.writer_epoch,
                turn_id,
                boundary_id,
                input,
            )
        })?;
        self.changed();
        Ok(segment)
    }

    pub fn admit_authority_interrupt_with_evidence(
        &self,
        turn_id: u64,
        boundary_id: &str,
        input: &str,
        evidence: crate::AuthoritySegmentEvidence,
    ) -> Result<crate::AuthoritySegment> {
        self.verify_writer_fence()?;
        let segment = self.with_runtime(|runtime| {
            runtime.admit_authority_update(crate::runtime::AuthorityUpdateRequest {
                principal: &self.principal,
                key: self.actor,
                epoch: self.writer_epoch,
                turn: turn_id,
                boundary_kind: crate::AuthorityBoundaryKind::Interrupt,
                boundary_id,
                input,
                replacement_evidence: Some(evidence),
            })
        })?;
        self.changed();
        Ok(segment)
    }

    pub fn discard_authority_steer(
        &self,
        turn_id: u64,
        boundary_id: &str,
        fingerprint: [u8; 32],
    ) -> Result<()> {
        self.verify_writer_fence()?;
        self.with_runtime(|runtime| {
            runtime.discard_authority_steer(
                &self.principal,
                self.actor,
                self.writer_epoch,
                turn_id,
                boundary_id,
                fingerprint,
            )
        })?;
        self.changed();
        Ok(())
    }

    pub fn send(&self, message: ActorMessage, current_turn: u64) -> Result<Delivery> {
        // A stale SQLite Workspace owner may retain a valid in-memory
        // ActorKey. It must not be able to send even a synchronous Control.
        self.verify_writer_fence()?;
        let result = self
            .with_runtime(|r| r.send(&self.principal, self.writer_epoch, message, current_turn))?;
        self.changed();
        Ok(result)
    }

    pub fn send_with_authority(
        &self,
        message: ActorMessage,
        current_turn: u64,
        evidence: crate::AuthoritySegmentEvidence,
    ) -> Result<Delivery> {
        self.verify_writer_fence()?;
        let result = self.with_runtime(|runtime| {
            runtime.send_with_authority(
                &self.principal,
                self.writer_epoch,
                message,
                current_turn,
                evidence,
            )
        })?;
        self.changed();
        Ok(result)
    }
    pub fn pending(&self) -> Result<usize> {
        self.with_runtime(|r| r.pending(&self.principal, self.actor, self.writer_epoch))
    }
    /// Current owner-only Hook custody; no callback data, tokens or cleanup.
    /// Counts are observations, not permission to retire native implementations.
    pub fn hook_custody(&self) -> Result<crate::runtime::HookCustody> {
        self.verify_writer_fence()?;
        self.with_runtime(|r| r.hook_custody(&self.principal, self.actor, self.writer_epoch))
    }
    pub fn reject_stale_senders(&self) -> Result<Vec<ActorMessage>> {
        let refused = self.with_runtime(|r| {
            r.reject_stale_senders(&self.principal, self.actor, self.writer_epoch)
        })?;
        if !refused.is_empty() {
            self.changed();
        }
        Ok(refused)
    }
    /// Explicitly reject expired exact-Turn Inputs and return their complete
    /// source-labeled text to the host for a visible rejection notice. A
    /// cancelled/missed message is NEVER shifted to a later Turn or executed.
    pub fn reject_expired(&self, current_turn: u64) -> Result<Vec<ActorMessage>> {
        let rejected = self.with_runtime(|r| {
            r.reject_settled_inputs(&self.principal, self.actor, self.writer_epoch, current_turn)
        })?;
        if !rejected.is_empty() {
            self.changed();
        }
        Ok(rejected)
    }
    pub fn update_pending(
        &self,
        sender: ActorKey,
        id: u64,
        payload: String,
        priority: i8,
        current_turn: u64,
    ) -> Result<()> {
        self.with_runtime(|r| {
            r.update_pending_input(
                &self.principal,
                self.actor,
                self.writer_epoch,
                PendingInputEdit {
                    sender,
                    id,
                    payload,
                    priority,
                    current_turn,
                },
            )
        })?;
        self.changed();
        Ok(())
    }
    pub fn delete_pending(&self, sender: ActorKey, id: u64) -> Result<ActorMessage> {
        let message = self.with_runtime(|r| {
            r.delete_pending_input(&self.principal, self.actor, self.writer_epoch, sender, id)
        })?;
        self.changed();
        Ok(message)
    }
    pub fn active(&self) -> Result<Option<ActorMessage>> {
        self.with_runtime(|r| r.active_input(&self.principal, self.actor, self.writer_epoch))
    }
    pub fn poll_notification(&self, current_turn: u64) -> Result<Option<ActorMessage>> {
        self.with_runtime(|r| {
            r.poll_notification(&self.principal, self.actor, self.writer_epoch, current_turn)
        })
    }
    async fn run_claim<F>(
        &self,
        agent: &mut Agent,
        selected: Option<&crate::ProviderSelection>,
        parent_cancel: impl std::future::Future<Output = ()> + Send,
        verification: &ClaimedInputVerification<'_>,
        claim: Claim<'_>,
        callbacks: (F, bool),
    ) -> Result<Option<Turn>>
    where
        F: FnMut(&AgentEvent) -> Result<()> + Send,
    {
        self.check_agent_binding(agent)?;
        if let Some(selected) = selected {
            selected.revalidate()?;
        }
        if agent.needs_reconciliation() {
            return Err(Error::Denied(
                "Agent needs factual effect inspection before new Turn",
            ));
        }
        let turn_id = agent.next_turn_id();
        let checkpoints = agent.uses_read_checkpoints();
        let read_owner = checkpoints
            .then(|| crate::runtime::ReadOwner::capture(agent))
            .transpose()?;
        let (resume, options) = match &claim {
            Claim::Next(options) => (None, *options),
            Claim::Resume(checkpoint, operation) => (Some((*checkpoint, *operation)), None),
            Claim::Immediate(_, _, options) => {
                agent.check_immediate(
                    selected.ok_or(Error::Unavailable("missing provider selection"))?,
                )?;
                (None, Some(*options))
            }
        };
        if let Some(options) = options {
            if agent.is_journaled() {
                return Err(Error::Unavailable(
                    "managed journal requires original Turn options",
                ));
            }
            let provider = selected.ok_or(Error::Unavailable("missing provider selection"))?;
            provider.validate_turn_options(options)?;
            #[cfg(feature = "realtime")]
            if let Some(timeline) = options.generation::<realtime::Timeline>()? {
                timeline.check(provider)?;
            }
        }
        let claimed = self.with_runtime(|r| match claim {
            Claim::Immediate(sequence, payload, _) => r
                .claim_immediate(&self.principal, self.actor, turn_id, sequence, payload)
                .map(Some),
            Claim::Resume(checkpoint, _)
                if checkpoints && checkpoint.turn == turn_id && selected.is_some() =>
            {
                r.recover_claim(
                    &self.principal,
                    self.actor,
                    self.writer_epoch,
                    turn_id,
                    read_owner.as_ref().expect("checked enrollment"),
                )
                .map(Some)
            }
            Claim::Resume(..) => Err(Error::Conflict("checkpoint does not match a selected Turn")),
            Claim::Next(_) => r.claim_next_input(
                &self.principal,
                self.actor,
                self.writer_epoch,
                turn_id,
                checkpoints,
            ),
        })?;
        let Some(claimed) = claimed else {
            return Ok(None);
        };
        let mut guard = ClaimGuard {
            controller: self,
            agent,
            turn_id,
            armed: true,
        };
        if resume.is_none() {
            verification(&claimed.message, turn_id)?;
        }
        match (selected, claimed.authority_segment.evidence.as_ref()) {
            (Some(selected), Some(evidence)) => {
                evidence.validate_identity(selected.identity())?;
            }
            (Some(selected), None) => {
                let binding = guard.agent.default_identity()?;
                if selected.identity() != &binding {
                    return Err(Error::Denied(
                        "selected provider differs from legacy bound Agent identity",
                    ));
                }
            }
            (None, Some(_)) => {
                return Err(Error::Denied(
                    "participant AuthoritySegment requires an explicit participant provider selection",
                ));
            }
            (None, None) => {}
        }
        self.verify_writer_fence()?;
        // The first checkpoint can already consume a steer. Bind the original
        // Input to the claim, never to whichever segment is current later.
        let source = self.input_source(turn_id, &claimed.authority_segment);
        self.with_runtime(|runtime| {
            guard.require_current(runtime)?;
            if let (None, Some(owner)) = (resume, read_owner) {
                runtime.verify_read_owner(self.actor, turn_id, owner)?;
            }
            Ok(())
        })?;
        // No Runtime mutex is held during provider, tools, hooks or journal
        // awaits. Concurrent authenticated send/cancel/freeze/resume can run.
        let combined_cancel = async {
            tokio::select! {
                _ = claimed.cancellation.cancelled() => (),
                _ = parent_cancel => (),
            }
        };
        let result = match resume {
            None => {
                guard
                    .agent
                    .prompt_with_step_gate(
                        selected,
                        (claimed.message.payload, source, options),
                        combined_cancel,
                        callbacks,
                        self,
                    )
                    .await
            }
            Some((checkpoint, operation)) => {
                guard
                    .agent
                    .resume_reads(
                        checkpoint,
                        operation,
                        selected.ok_or(Error::Conflict("missing recovery selection"))?,
                        combined_cancel,
                        callbacks,
                        Some((self, &claimed.message.payload, &source)),
                    )
                    .await
            }
        };
        let lost = guard.fence_if_lost()?;
        match result {
            Ok(mut turn) if turn.record().id == turn_id => {
                self.verify_writer_fence()?;
                if lost {
                    // Preserve the settled result and usage, not permission to
                    // advance the queue or settle the uncertain Actor claim.
                    turn.record.needs_reconciliation = true;
                    return Ok(Some(turn));
                }
                self.with_runtime(|r| {
                    guard.require_current(r)?;
                    r.finish_claim(
                        &self.principal,
                        self.actor,
                        self.writer_epoch,
                        turn_id,
                        true,
                    )
                })?;
                guard.armed = false;
                self.changed();
                Ok(Some(turn))
            }
            Ok(_) => Err(Error::Conflict(
                "Agent settled a different Turn than the claimed Input",
            )),
            Err(error) => Err(error),
        }
    }
    /// Host-authenticated completion only; no model/tool source receives
    /// a raw Runtime handle or can create/approve its own continuation.
    pub fn resolve_hook(
        &self,
        token: aw_agent_kernel::hook_contract::Continuation,
        flow: aw_agent_kernel::hook_contract::HookFlow<crate::HookEvent>,
    ) -> Result<()> {
        self.verify_writer_fence()?;
        self.with_runtime(|r| {
            r.resolve_agent_hook(&self.principal, self.actor, self.writer_epoch, token, flow)
        })
    }
    /// Human-inspected disposition of an UNKNOWN in-memory claim. It NEVER
    /// runs the previous message again, reuses a paid attempt or clears
    /// independent journal hazards without their own explicit acknowledgement.
    pub async fn discard_after_inspection(&self, agent: &mut Agent, note: &str) -> Result<()> {
        self.check_agent_binding(agent)?;
        if note.trim().is_empty() || note.len() > 4096 {
            return Err(Error::Config(
                "inspection reason must contain 1..4096 bytes".into(),
            ));
        }
        if agent.needs_reconciliation() {
            agent.acknowledge_reconciliation(note).await?;
        }
        self.with_runtime(|r| r.discard_uncertain(&self.principal, self.actor, self.writer_epoch))?;
        self.changed();
        Ok(())
    }
}
impl crate::hooks::HookContinuationPort for AgentSessionController {
    fn reserve(
        &self,
        turn_id: u64,
        stage: aw_agent_kernel::hook_contract::Stage,
    ) -> Result<(
        aw_agent_kernel::hook_contract::Continuation,
        tokio::sync::oneshot::Receiver<aw_agent_kernel::hook_contract::HookFlow<crate::HookEvent>>,
    )> {
        self.verify_writer_fence()?;
        self.with_runtime(|r| {
            r.reserve_agent_hook(
                &self.principal,
                self.actor,
                self.writer_epoch,
                turn_id,
                stage,
            )
        })
    }
    fn abandon(&self, token: aw_agent_kernel::hook_contract::Continuation) {
        let _ = self.with_runtime(|r| {
            r.abandon_agent_hook(token);
            Ok(())
        });
    }
    fn verify(&self, token: aw_agent_kernel::hook_contract::Continuation) -> Result<()> {
        self.verify_writer_fence()?;
        self.with_runtime(|r| {
            r.verify_agent_hook(&self.principal, self.actor, self.writer_epoch, token)
        })
    }
}
impl AgentStepGate for AgentSessionController {
    fn input_source(
        &self,
        turn: u64,
        segment: &crate::AuthoritySegment,
    ) -> crate::input_history::Source {
        self.input_sources
            .as_ref()
            .map_or_else(Default::default, |resolve| resolve(turn, segment))
    }

    fn peer_tool_observation_source(&self) -> Result<PeerToolObservationSource<'_>> {
        Ok(PeerToolObservationSource(self))
    }

    fn validate_harness_budget(&self, limits: aw_agent_kernel::envelope::Budget) -> Result<()> {
        if !limits.valid() {
            return Err(Error::Denied("invalid frozen harness limits"));
        }
        self.verify_writer_fence()?;
        self.with_runtime(|runtime| {
            let budget = self.active_envelope(runtime)?.budget();
            if budget.max_children > limits.max_children || budget.max_depth > limits.max_depth {
                return Err(Error::Denied(
                    "Actor Envelope exceeds frozen harness child/depth ceilings",
                ));
            }
            Ok(())
        })
    }

    fn shared_gate(&self) -> Result<Arc<dyn AgentStepGate>> {
        Ok(Arc::new(self.clone()))
    }

    fn authority_segment(&self, turn_id: u64) -> Result<Option<crate::AuthoritySegment>> {
        self.verify_writer_fence()?;
        self.with_runtime(|runtime| {
            runtime
                .active_authority_segment(&self.principal, self.actor, self.writer_epoch, turn_id)
                .map(Some)
        })
    }

    fn take_authority_update(
        &self,
        turn_id: u64,
        _round: u32,
        _point: AgentGatePoint,
    ) -> Result<Option<AuthorityUpdate>> {
        self.verify_writer_fence()?;
        self.with_runtime(|runtime| {
            runtime.take_authority_update(&self.principal, self.actor, self.writer_epoch, turn_id)
        })
    }

    fn hook_continuation_port(&self) -> Option<&dyn crate::hooks::HookContinuationPort> {
        Some(self)
    }
    fn allow_tool(
        &self,
        name: &str,
        source: &crate::ToolSource,
        effect: &crate::ToolEffect,
    ) -> Result<()> {
        self.with_authorized_tool_commit(name, source, effect, &mut || Ok(()))
    }
    fn with_authorized_tool_commit(
        &self,
        name: &str,
        source: &crate::ToolSource,
        effect: &crate::ToolEffect,
        commit: &mut dyn FnMut() -> Result<()>,
    ) -> Result<()> {
        self.verify_writer_fence()?;
        // The same Actor runtime mutex guards Envelope updates and Actor
        // release. Commit is synchronous and must not re-enter this controller.
        self.with_runtime(|runtime| {
            let env = self.active_envelope(runtime)?;
            if !crate::tool::envelope_permits_tool(env, name, source, effect) {
                return Err(Error::Denied(
                    "Actor Envelope revoked or lacks exact tool authority",
                ));
            }
            commit()
        })
    }

    fn with_authorized_tool_commits(
        &self,
        bindings: &[&crate::tool::ToolBindingSnapshot],
        commit: &mut dyn FnMut() -> Result<()>,
    ) -> Result<()> {
        self.verify_writer_fence()?;
        self.with_runtime(|runtime| {
            let env = self.active_envelope(runtime)?;
            if bindings.is_empty()
                || bindings.iter().any(|binding| {
                    env.site() != binding.execution_site
                        || !crate::tool::envelope_permits_tool(
                            env,
                            &binding.name,
                            &binding.source,
                            &binding.effect,
                        )
                })
            {
                return Err(Error::Denied(
                    "Actor Envelope revoked or lacks combined tool authority",
                ));
            }
            commit()
        })
    }

    fn checkpoint<'a>(
        &'a self,
        turn_id: u64,
        round: u32,
        point: AgentGatePoint,
    ) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            let mut updates = self.wake.subscribe();
            loop {
                // Mark observed version before checking state. A sender waking
                // between the check and changed() cannot be missed.
                let _ = *updates.borrow_and_update();
                self.verify_writer_fence()?;
                let state = self.with_runtime(|r| {
                    r.boundary_decision(
                        &self.principal,
                        self.actor,
                        self.writer_epoch,
                        turn_id,
                        round,
                        point == AgentGatePoint::BeforeToolBatch,
                    )
                })?;
                match state {
                    BoundaryDecision::Proceed => return Ok(()),
                    BoundaryDecision::Interrupt => return Err(Error::Cancelled),
                    BoundaryDecision::Paused => {
                        updates.changed().await.map_err(|_| {
                            Error::Conflict("Actor controller disconnected while frozen")
                        })?;
                    }
                }
            }
        })
    }
}
struct ClaimGuard<'a> {
    controller: &'a AgentSessionController,
    agent: &'a mut Agent,
    turn_id: u64,
    armed: bool,
}
impl ClaimGuard<'_> {
    fn fence_if_lost(&mut self) -> Result<bool> {
        if !self.agent.residence_lost() {
            return Ok(false);
        }
        self.controller.fence_lost_residence(Some(self.turn_id))?;
        self.armed = false; // The exact claim is already retained as uncertain.
        Ok(true)
    }

    // Check after host verification and again under the completion lock. A
    // late factual Turn cannot settle a claim fenced during generation.
    fn require_current(&self, runtime: &HostRuntime) -> Result<()> {
        let c = self.controller;
        if !runtime.has_active_turn(&c.principal, c.actor, c.writer_epoch, self.turn_id)?
            || runtime
                .actor(&c.principal, c.actor, c.writer_epoch)?
                .state
                .terminal()
        {
            return Err(Error::Conflict("Actor lost its current Turn claim"));
        }
        Ok(())
    }
}
impl Drop for ClaimGuard<'_> {
    fn drop(&mut self) {
        if self.armed && !matches!(self.fence_if_lost(), Ok(true)) {
            // The future may have been dropped during an in-flight paid call.
            // No receipt can be invented in Drop; retain Unknown for inspection.
            let _ = self.controller.with_runtime(|r| {
                r.finish_claim(
                    &self.controller.principal,
                    self.controller.actor,
                    self.controller.writer_epoch,
                    self.turn_id,
                    false,
                )
            });
            self.controller.changed();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    impl AgentSessionController {
        async fn next(&self, agent: &mut Agent) -> Result<Option<crate::TurnRecord>> {
            self.drive(agent, None, &|_, _| Ok(()))
                .run_next()
                .await
                .map(|turn| turn.map(Turn::into_record))
        }
    }
    use crate::{
        AdmittedInputSource, HistoryState, InvocationScope, InvocationStart, JournalAppend,
        JournalEntry, JournalFuture, ModelCall, ModelFuture, ModelIntent, ModelOutput, ModelReply,
        Outcome, Provider, RequestSupport, Role, Tool, ToolCall, ToolContext, ToolEffect,
        ToolFuture, ToolOutput, ToolSpec, ToolStatus, TurnAdmission, TurnJournal, TurnSettlement,
        Usage,
    };
    use aw_agent_kernel::{
        actor::RuntimeKey,
        envelope::{Access, Budget, EnvelopeSpec, Network},
        message::{ControlKind, Kind, Scope, TurnTarget},
    };
    use serde_json::{json, Value};
    use std::{
        future::pending,
        sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    };
    use tokio::{
        sync::Notify,
        time::{sleep, timeout, Duration},
    };
    fn nz(n: u64) -> NonZeroU64 {
        NonZeroU64::new(n).unwrap()
    }
    fn principal() -> PrincipalId {
        PrincipalId::new("local").unwrap()
    }
    fn runtime_with_scope(persisted: bool) -> (AgentSessionController, ActorKey) {
        runtime_with_audio(persisted, false, false)
    }
    fn runtime_with_audio(
        persisted: bool,
        microphone: bool,
        speaker: bool,
    ) -> (AgentSessionController, ActorKey) {
        let key = RuntimeKey {
            id: nz(77),
            generation: nz(1),
        };
        let mut runtime = HostRuntime::new(principal(), "local", key, 5, 3).unwrap();
        let spec = EnvelopeSpec {
            actor: "local".into(),
            site: "local".into(),
            revision: 1,
            access: Access::ReadWrite,
            network: Network::Deny,
            process: false,
            tty: false,
            microphone,
            speaker,
            budget: Budget {
                max_model_rounds: 8,
                max_tool_calls: 128,
                max_children: 2,
                max_depth: 2,
                max_output_bytes: 524288,
            },
            // Explicit root ceiling does not automatically register/admit any
            // Tool. The existing Agent ToolPolicy is a second narrowing bound.
            grants: vec![
                aw_agent_kernel::envelope::ExactGrant {
                    name: "count".into(),
                    kind: aw_agent_kernel::capability::SourceKind::Host,
                    source: "trusted-host".into(),
                    source_epoch: 1,
                    effect: aw_agent_kernel::capability::Effect::Read,
                },
                #[cfg(feature = "realtime")]
                aw_agent_kernel::envelope::ExactGrant {
                    name: "highlight".into(),
                    kind: aw_agent_kernel::capability::SourceKind::Host,
                    source: "trusted-host".into(),
                    source_epoch: 1,
                    effect: aw_agent_kernel::capability::Effect::Write,
                },
                aw_agent_kernel::envelope::ExactGrant {
                    name: "slow_write".into(),
                    kind: aw_agent_kernel::capability::SourceKind::Host,
                    source: "trusted-host".into(),
                    source_epoch: 1,
                    effect: aw_agent_kernel::capability::Effect::Write,
                },
                aw_agent_kernel::envelope::ExactGrant {
                    name: "interrupt_request".into(),
                    kind: aw_agent_kernel::capability::SourceKind::Host,
                    source: "trusted-host".into(),
                    source_epoch: 1,
                    effect: aw_agent_kernel::capability::Effect::Control,
                },
            ],
        };
        let epoch = persisted.then_some(nz(9));
        let binding =
            crate::runtime::SessionBinding::from_trusted_host("test-session", epoch).unwrap();
        let actor = runtime
            .bind_agent(&principal(), binding, None, spec, "root")
            .unwrap();
        runtime
            .record_state(&principal(), actor, epoch, ActorState::Running)
            .unwrap();
        let shared = Arc::new(Mutex::new(runtime));
        (
            AgentSessionController::new(shared, principal(), actor, epoch).unwrap(),
            actor,
        )
    }
    #[cfg(feature = "realtime")]
    mod capture;

    #[test]
    fn shared_step_gate_rechecks_exact_live_actor_envelope() {
        let (controller, _) = runtime_with_scope(false);
        let gate = AgentStepGate::shared_gate(&controller).unwrap();
        let limits = Budget {
            max_model_rounds: 1,
            max_tool_calls: 0,
            max_children: 2,
            max_depth: 2,
            max_output_bytes: 128,
        };
        assert!(gate.validate_harness_budget(limits).is_ok());
        assert!(gate
            .validate_harness_budget(Budget {
                max_children: 1,
                ..limits
            })
            .is_err());
        assert!(gate
            .validate_harness_budget(Budget {
                max_depth: 1,
                ..limits
            })
            .is_err());
        let source = crate::ToolSource::trusted_host();
        assert!(gate
            .allow_tool("count", &source, &crate::ToolEffect::Read)
            .is_ok());
        assert!(gate
            .allow_tool("count", &source, &crate::ToolEffect::Control)
            .is_err());
        assert!(gate
            .allow_tool("jobs_read", &source, &crate::ToolEffect::Read)
            .is_err());
        assert!(gate
            .allow_tool("jobs_ack", &source, &crate::ToolEffect::Control)
            .is_err());
    }

    #[test]
    fn lost_or_replaced_actor_cannot_launch_or_commit_with_a_matching_envelope() {
        let (controller, actor) = runtime_with_scope(false);
        let gate = controller.shared_gate().unwrap();
        let binding = ToolBindingSnapshot {
            name: "count".into(),
            registry_revision: 1,
            authority_revision: 1,
            source: crate::ToolSource::trusted_host(),
            effect: ToolEffect::Read,
            claim_route: None,
            execution_site: "local".into(),
        };
        let denied = |gate: &dyn AgentStepGate| {
            let mut illegal = || panic!("inactive Actor committed an effect");
            assert!(gate
                .allow_tool(&binding.name, &binding.source, &binding.effect)
                .is_err());
            assert!(gate
                .with_authorized_tool_commit(
                    &binding.name,
                    &binding.source,
                    &binding.effect,
                    &mut illegal,
                )
                .is_err());
            assert!(gate
                .with_authorized_tool_commits(&[&binding], &mut illegal)
                .is_err());
        };
        gate.with_authorized_tool_commits(&[&binding], &mut || Ok(()))
            .unwrap();
        controller.fence_lost_residence(None).unwrap();
        denied(gate.as_ref());

        let (replacement, same_key) = runtime_with_scope(false);
        assert_eq!(actor, same_key);
        std::mem::swap(
            &mut *controller.runtime.lock().unwrap(),
            &mut *replacement.runtime.lock().unwrap(),
        );
        denied(gate.as_ref());
        assert!(controller.fence_lost_residence(None).is_err());
        let current =
            AgentSessionController::new(controller.runtime.clone(), principal(), actor, None)
                .unwrap();
        current.verify_current_binding().unwrap();
        current
            .with_runtime(|r| r.record_state(&principal(), actor, None, ActorState::Settled))
            .unwrap();
        denied(&current);
    }

    #[test]
    fn actor_runtime_release_serializes_with_exact_control_commit() {
        use aw_agent_kernel::actor::ActorState;
        use std::sync::mpsc;

        let (controller, actor) = runtime_with_scope(false);
        let gate = AgentStepGate::shared_gate(&controller).unwrap();
        let source = crate::ToolSource::trusted_host();
        let committed = Arc::new(AtomicBool::new(false));
        let released = Arc::new(AtomicBool::new(false));
        let (started_tx, started_rx) = mpsc::channel();
        let (attempt_tx, attempt_rx) = mpsc::channel();
        let controller_for_release = controller.clone();
        let committed_for_release = committed.clone();
        let released_for_release = released.clone();
        let release = std::thread::spawn(move || {
            started_rx.recv().unwrap();
            attempt_tx.send(()).unwrap();
            controller_for_release
                .with_runtime(|runtime| {
                    assert!(
                        committed_for_release.load(Ordering::SeqCst),
                        "Actor release cannot enter the runtime before authorized commit"
                    );
                    runtime.record_state(&principal(), actor, None, ActorState::Settled)?;
                    runtime.release(&principal(), actor, None)?;
                    released_for_release.store(true, Ordering::SeqCst);
                    Ok(())
                })
                .unwrap();
        });
        let mut action = || {
            started_tx.send(()).unwrap();
            attempt_rx.recv().unwrap();
            assert!(!released.load(Ordering::SeqCst));
            committed.store(true, Ordering::SeqCst);
            Ok(())
        };
        gate.with_authorized_tool_commit(
            "interrupt_request",
            &source,
            &ToolEffect::Control,
            &mut action,
        )
        .unwrap();
        release.join().unwrap();
        assert!(released.load(Ordering::SeqCst));

        let mut illegal = || panic!("revoked Actor cannot commit another effect");
        assert!(gate
            .with_authorized_tool_commit(
                "interrupt_request",
                &source,
                &ToolEffect::Control,
                &mut illegal,
            )
            .is_err());
    }

    #[test]
    fn exact_control_commit_denies_ungranted_effect_before_callback() {
        let (controller, _) = runtime_with_scope(false);
        let gate = AgentStepGate::shared_gate(&controller).unwrap();
        let source = crate::ToolSource::trusted_host();
        let count = std::cell::Cell::new(0usize);
        let mut action = || {
            count.set(count.get() + 1);
            Ok(())
        };
        assert!(gate
            .with_authorized_tool_commit(
                "interrupt_request",
                &source,
                &ToolEffect::Read,
                &mut action,
            )
            .is_err());
        assert!(gate
            .with_authorized_tool_commit("missing", &source, &ToolEffect::Control, &mut action,)
            .is_err());
        assert_eq!(count.get(), 0);
        gate.with_authorized_tool_commit(
            "interrupt_request",
            &source,
            &ToolEffect::Control,
            &mut action,
        )
        .unwrap();
        assert_eq!(count.get(), 1);
    }

    fn input(actor: ActorKey, id: u64, priority: i8, text: &str) -> ActorMessage {
        ActorMessage {
            id,
            from: actor,
            to: actor,
            kind: Kind::Input,
            priority,
            turn: TurnTarget::Auto,
            source_sequence: id,
            payload: text.into(),
            content_type: aw_agent_kernel::message::ContentType::Text,
        }
    }
    fn control(actor: ActorKey, id: u64, kind: ControlKind) -> ActorMessage {
        ActorMessage {
            id,
            from: actor,
            to: actor,
            kind: Kind::Control(kind),
            priority: 0,
            turn: TurnTarget::Auto,
            source_sequence: id,
            payload: String::new(),
            content_type: aw_agent_kernel::message::ContentType::Text,
        }
    }
    struct EchoProvider(Arc<AtomicUsize>);
    impl Provider for EchoProvider {
        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            Box::pin(async move {
                self.0.fetch_add(1, Ordering::SeqCst);
                out.text(&messages.last().expect("prompt").content)?;
                Ok(ModelReply::answer(Usage {
                    input_tokens: Some(3),
                    output_tokens: Some(1),
                }))
            })
        }
    }
    #[tokio::test]
    async fn one_hosted_agent_runs_priority_queue_as_distinct_turns() {
        let (ctrl, actor) = runtime_with_scope(false);
        let calls = Arc::new(AtomicUsize::new(0));
        let agent = Agent::builder()
            .model(
                Arc::new(EchoProvider(calls.clone())),
                crate::AgentOptions::new("p", "m"),
            )
            .build()
            .unwrap();
        assert!(matches!(
            ctrl.send(input(actor, 1, 0, "ordinary"), 1).unwrap(),
            Delivery::Queued(_)
        ));
        ctrl.send(input(actor, 2, -2, "urgent"), 1).unwrap();
        assert_eq!(ctrl.pending().unwrap(), 2);
        let selected = agent.default_selection().unwrap();
        let mut verified = Vec::new();
        let mut session = ctrl
            .attach(agent, SessionJournal::Memory, |message, id| {
                assert_eq!(
                    message.payload,
                    match id {
                        1 => "urgent",
                        2 => "ordinary",
                        _ => "inline",
                    }
                );
                Ok(())
            })
            .unwrap();
        let immediate = || crate::Input::follow_up("inline");
        assert!(session
            .turn(&selected)
            .input(nz(3), immediate())
            .unwrap()
            .run_next()
            .await
            .is_err());
        assert!(session
            .turn(&selected)
            .input(nz(3), crate::Input::steer(1, "not a prompt"))
            .is_err());
        for (id, text) in [(1, "urgent"), (2, "ordinary")] {
            let mut preview = String::new();
            let turn = session
                .turn(&selected)
                .on_preview(|delta| {
                    preview.push_str(delta);
                    Ok(())
                })
                .on_event(|event| {
                    assert!(!matches!(event, AgentEvent::Delta { .. }));
                    if let AgentEvent::Started { turn_id, .. } = event {
                        verified.push(*turn_id);
                    }
                    Ok(())
                })
                .run_next()
                .await
                .unwrap()
                .unwrap();
            assert_eq!(turn.answer().unwrap().text(), Some(text));
            assert_eq!(preview, text);
            assert_eq!(turn.record().id, id);
        }
        assert_eq!(verified, [1, 2]);
        let turn = session
            .turn(&selected)
            .input(nz(3), immediate())
            .unwrap()
            .run_next()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(turn.answer().unwrap().text(), Some("inline"));
        assert!(session
            .turn(&selected)
            .input(nz(3), immediate())
            .unwrap()
            .run_next()
            .await
            .is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert!(session.turn(&selected).run_next().await.unwrap().is_none());
        assert_eq!(ctrl.pending().unwrap(), 0);
    }
    #[tokio::test]
    async fn paused_queue_and_pending_edit_delete_never_replay_claimed_input() {
        let (ctrl, actor) = runtime_with_scope(false);
        let mut agent = Agent::builder()
            .model(
                Arc::new(EchoProvider(Arc::new(AtomicUsize::new(0)))),
                crate::AgentOptions::new("p", "m"),
            )
            .build()
            .unwrap();
        assert!(matches!(
            ctrl.send(control(actor, 1, ControlKind::Freeze(Scope::Actor)), 1)
                .unwrap(),
            Delivery::Applied(_)
        ));
        ctrl.send(input(actor, 2, 0, "delete-me"), 1).unwrap();
        ctrl.send(input(actor, 3, 0, "pre-edit"), 1).unwrap();
        assert!(ctrl.next(&mut agent).await.unwrap().is_none());
        ctrl.update_pending(actor, 3, "edited".into(), -2, 1)
            .unwrap();
        assert_eq!(ctrl.delete_pending(actor, 2).unwrap().payload, "delete-me");
        assert!(ctrl.delete_pending(actor, 2).is_err());
        assert!(ctrl.send(input(actor, 2, 0, "replay"), 1).is_err());
        assert!(matches!(
            ctrl.send(control(actor, 4, ControlKind::Resume(Scope::Actor)), 1)
                .unwrap(),
            Delivery::Applied(_)
        ));
        let turn = ctrl.next(&mut agent).await.unwrap().unwrap();
        assert_eq!(turn.answer, "edited");
        assert!(ctrl.update_pending(actor, 3, "late".into(), -1, 2).is_err());
    }
    struct SlowProvider {
        entered: Arc<Notify>,
        calls: Arc<AtomicUsize>,
    }
    impl Provider for SlowProvider {
        fn invoke<'a>(&'a self, _: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async move {
                self.calls.fetch_add(1, Ordering::SeqCst);
                self.entered.notify_one();
                pending().await
            })
        }
    }
    #[tokio::test]
    async fn cancel_in_flight_provider_records_cancelled_paid_attempt_once() {
        let (ctrl, actor) = runtime_with_scope(false);
        let calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(SlowProvider {
            entered: Arc::new(Notify::new()),
            calls: calls.clone(),
        });
        let entered = provider.entered.clone();
        let mut agent = Agent::builder()
            .model(provider, crate::AgentOptions::new("p", "m"))
            .build()
            .unwrap();
        ctrl.send(input(actor, 1, 0, "long"), 1).unwrap();
        let issuing = ctrl.clone();
        let sender = async move {
            entered.notified().await;
            assert!(matches!(
                issuing.send(control(actor, 2, ControlKind::Cancel(Scope::Turn)), 1),
                Ok(Delivery::Applied(_))
            ));
        };
        let (turn, ()) = timeout(Duration::from_secs(3), async {
            tokio::join!(ctrl.next(&mut agent), sender)
        })
        .await
        .unwrap();
        let turn = turn.unwrap().unwrap();
        assert_eq!(turn.outcome, Outcome::Cancelled);
        assert_eq!(turn.invocations.len(), 1);
        assert_eq!(turn.invocations[0].outcome, "failed_or_cancelled");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(ctrl.next(&mut agent).await.unwrap().is_none());
    }
    struct CallProvider {
        ctrl: AgentSessionController,
        actor: ActorKey,
        triggered: Arc<AtomicBool>,
        kind: CallAction,
    }
    #[derive(Clone, Copy)]
    enum CallAction {
        Interrupt,
        Freeze,
        SameTurnSteer,
        SameTurnInterruptMidBatch,
    }
    impl Provider for CallProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> crate::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let history = call.request().messages();
            Box::pin(async move {
                if !self.triggered.swap(true, Ordering::SeqCst) {
                    match self.kind {
                        CallAction::Interrupt => {
                            self.ctrl.send(input(self.actor, 2, -5, "replace"), 1)?;
                        }
                        CallAction::Freeze => {
                            self.ctrl.send(
                                control(self.actor, 2, ControlKind::Freeze(Scope::Turn)),
                                1,
                            )?;
                        }
                        CallAction::SameTurnSteer => {
                            self.ctrl
                                .admit_authority_steer(1, "steer:test:2", "replace")?;
                        }
                        CallAction::SameTurnInterruptMidBatch => {}
                    }
                    let tool_calls = if matches!(self.kind, CallAction::SameTurnInterruptMidBatch) {
                        vec![
                            ToolCall {
                                id: "interrupt-call-1".into(),
                                name: "interrupt_request".into(),
                                arguments: json!({}),
                            },
                            ToolCall {
                                id: "tool-call-2".into(),
                                name: "count".into(),
                                arguments: json!({}),
                            },
                        ]
                    } else {
                        vec![ToolCall {
                            id: "tool-call-1".into(),
                            name: "count".into(),
                            arguments: json!({}),
                        }]
                    };
                    ModelReply::calls(
                        tool_calls,
                        Usage {
                            input_tokens: Some(2),
                            output_tokens: Some(2),
                        },
                    )
                } else {
                    out.text(&history.last().expect("history").content)?;
                    Ok(ModelReply::answer(Usage {
                        input_tokens: Some(2),
                        output_tokens: Some(1),
                    }))
                }
            })
        }
    }
    struct InterruptRequestTool {
        ctrl: AgentSessionController,
    }
    impl Tool for InterruptRequestTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "interrupt_request".into(),
                description: "test-only same-Turn interrupt request".into(),
                parameters: json!({"type":"object","additionalProperties":false}),
                effect: ToolEffect::Control,
            }
        }
        fn validate(&self, v: &Value) -> Result<()> {
            if v.as_object().is_some_and(|object| object.is_empty()) {
                Ok(())
            } else {
                Err(Error::Denied("expected empty"))
            }
        }
        fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
            Box::pin(async move {
                let segment =
                    self.ctrl
                        .admit_authority_interrupt(1, "interrupt:test:2", "replace")?;
                Ok(ToolOutput::text(format!(
                    "interrupt-custodied boundary={:?} segment={}",
                    segment.boundary, segment.ordinal
                )))
            })
        }
    }

    struct CountTool(Arc<AtomicUsize>);
    impl Tool for CountTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "count".into(),
                description: "fake read".into(),
                parameters: json!({"type":"object","additionalProperties":false}),
                effect: ToolEffect::Read,
            }
        }
        fn validate(&self, v: &Value) -> Result<()> {
            if v.as_object().is_some_and(|o| o.is_empty()) {
                Ok(())
            } else {
                Err(Error::Denied("expected empty"))
            }
        }
        fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
            Box::pin(async move {
                self.0.fetch_add(1, Ordering::SeqCst);
                Ok(ToolOutput::text("effect-complete"))
            })
        }
    }
    #[tokio::test]
    async fn same_turn_steer_advances_segment_and_denies_old_tool_proposal() {
        use crate::input_history::{Origin, Source, View};
        let (ctrl, actor) = runtime_with_scope(false);
        let ctrl = ctrl.with_input_sources(|_, segment| {
            Source::new(match segment.boundary {
                crate::AuthorityBoundaryKind::Input => Origin::Automation,
                crate::AuthorityBoundaryKind::Steer if segment.boundary_id == "steer:test:2" => {
                    Origin::Human
                }
                _ => Origin::Unknown,
            })
        });
        let tool_calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(CallProvider {
            ctrl: ctrl.clone(),
            actor,
            triggered: Arc::new(AtomicBool::new(false)),
            kind: CallAction::SameTurnSteer,
        });
        let mut agent = Agent::builder()
            .model(provider, crate::AgentOptions::new("p", "m"))
            .build()
            .unwrap();
        agent
            .register_host_tool(Arc::new(CountTool(tool_calls.clone())))
            .unwrap();
        ctrl.send(input(actor, 1, 0, "first"), 1).unwrap();

        let turn = ctrl.next(&mut agent).await.unwrap().unwrap();
        assert_eq!(turn.id, 1);
        assert_eq!(turn.outcome, Outcome::Completed);
        assert_eq!(turn.answer, "replace");
        assert_eq!(turn.invocations.len(), 2);
        assert_eq!(tool_calls.load(Ordering::SeqCst), 0);
        assert_eq!(turn.tool_records.len(), 1);
        assert_eq!(turn.tool_records[0].call.id, "tool-call-1");
        assert_eq!(turn.tool_records[0].status, ToolStatus::Denied);
        assert!(turn.tool_records[0]
            .output
            .as_ref()
            .unwrap()
            .content
            .contains("same-Turn authority update"));
        assert!(turn
            .context_messages
            .iter()
            .any(|message| { message.role == Role::User && message.content == "replace" }));
        let history = agent.input_history();
        assert_eq!(
            history.recall(agent.turns(), View::UserMessages, 8),
            ["replace"]
        );
        // The controller principal and a human steer label do not name the editor.
        assert!(history
            .select(agent.turns(), View::Mine(agent.actor().as_str()))
            .next()
            .is_none());
        assert_eq!(
            history.recall(agent.turns(), View::Origin(Origin::Automation), 8),
            ["first"]
        );
        assert!(history
            .select(agent.turns(), View::UserTurns)
            .next()
            .is_none());
    }

    #[tokio::test]
    async fn same_turn_interrupt_after_factual_effect_denies_only_unstarted_suffix() {
        let (ctrl, actor) = runtime_with_scope(false);
        let count_calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(CallProvider {
            ctrl: ctrl.clone(),
            actor,
            triggered: Arc::new(AtomicBool::new(false)),
            kind: CallAction::SameTurnInterruptMidBatch,
        });
        let mut agent = Agent::builder()
            .model(provider, crate::AgentOptions::new("p", "m"))
            .build()
            .unwrap();
        agent
            .register_host_tool(Arc::new(InterruptRequestTool { ctrl: ctrl.clone() }))
            .unwrap();
        agent
            .register_host_tool(Arc::new(CountTool(count_calls.clone())))
            .unwrap();
        ctrl.send(input(actor, 1, 0, "first"), 1).unwrap();

        let turn = ctrl.next(&mut agent).await.unwrap().unwrap();
        assert_eq!(turn.id, 1);
        assert_eq!(turn.outcome, Outcome::Completed);
        assert_eq!(turn.answer, "replace");
        assert_eq!(turn.invocations.len(), 2);
        assert_eq!(count_calls.load(Ordering::SeqCst), 0);
        assert_eq!(turn.tool_records.len(), 2);
        assert_eq!(turn.tool_records[0].call.name, "interrupt_request");
        assert_eq!(turn.tool_records[0].status, ToolStatus::Succeeded);
        assert_eq!(turn.tool_records[1].call.name, "count");
        assert_eq!(turn.tool_records[1].status, ToolStatus::Denied);
        assert!(turn.tool_records[1]
            .output
            .as_ref()
            .unwrap()
            .content
            .contains("same-Turn interrupt"));
        assert!(turn
            .context_messages
            .iter()
            .any(|message| { message.role == Role::User && message.content == "replace" }));
        assert!(turn.tool_records[0]
            .output
            .as_ref()
            .unwrap()
            .content
            .contains("boundary=Interrupt segment=2"));
    }

    #[tokio::test]
    async fn urgent_steer_prevents_tool_intent_then_becomes_distinct_turn() {
        let (ctrl, actor) = runtime_with_scope(false);
        let tool_calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(CallProvider {
            ctrl: ctrl.clone(),
            actor,
            triggered: Arc::new(AtomicBool::new(false)),
            kind: CallAction::Interrupt,
        });
        let mut agent = Agent::builder()
            .model(provider, crate::AgentOptions::new("p", "m"))
            .build()
            .unwrap();
        agent
            .register_host_tool(Arc::new(CountTool(tool_calls.clone())))
            .unwrap();
        ctrl.send(input(actor, 1, 0, "first"), 1).unwrap();
        let interrupted = ctrl.next(&mut agent).await.unwrap().unwrap();
        assert_eq!(interrupted.outcome, Outcome::Cancelled);
        assert_eq!(interrupted.invocations.len(), 1);
        assert!(
            interrupted.tool_records.is_empty(),
            "no tool intent was admitted"
        );
        assert_eq!(tool_calls.load(Ordering::SeqCst), 0);
        assert_eq!(ctrl.pending().unwrap(), 1);
        let next = ctrl.next(&mut agent).await.unwrap().unwrap();
        assert_eq!(next.id, 2);
        assert_eq!(next.answer, "replace");
        assert_eq!(next.outcome, Outcome::Completed);
        assert_eq!(tool_calls.load(Ordering::SeqCst), 0);
    }
    #[tokio::test]
    async fn safe_point_freeze_does_not_execute_tools_until_explicit_resume() {
        let (ctrl, actor) = runtime_with_scope(false);
        let tool_calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(CallProvider {
            ctrl: ctrl.clone(),
            actor,
            triggered: Arc::new(AtomicBool::new(false)),
            kind: CallAction::Freeze,
        });
        let mut agent = Agent::builder()
            .model(provider, crate::AgentOptions::new("p", "m"))
            .build()
            .unwrap();
        agent
            .register_host_tool(Arc::new(CountTool(tool_calls.clone())))
            .unwrap();
        ctrl.send(input(actor, 1, 0, "first"), 1).unwrap();
        let sender = ctrl.clone();
        let free = tool_calls.clone();
        let resume = async move {
            sleep(Duration::from_millis(45)).await;
            assert_eq!(
                free.load(Ordering::SeqCst),
                0,
                "tool cannot enter before the frozen safe point resumes"
            );
            assert!(matches!(
                sender.send(control(actor, 3, ControlKind::Resume(Scope::Turn)), 1),
                Ok(Delivery::Applied(_))
            ));
        };
        let (turn, ()) = timeout(Duration::from_secs(3), async {
            tokio::join!(ctrl.next(&mut agent), resume)
        })
        .await
        .unwrap();
        let turn = turn.unwrap().unwrap();
        assert_eq!(turn.outcome, Outcome::Completed);
        assert_eq!(turn.tool_records.len(), 1);
        assert_eq!(tool_calls.load(Ordering::SeqCst), 1);
    }
    #[derive(Clone)]
    struct Recorder {
        events: Arc<Mutex<Vec<String>>>,
    }
    impl crate::RequestJournal for Recorder {
        fn start_planned_invocation<'a>(
            &'a self,
            plan: crate::InvocationPlan<'a>,
        ) -> JournalFuture<'a, JournalAppend> {
            let id = plan.context().turn_id;
            assert_eq!(plan.context().scope, self.invocation_scope().unwrap());
            let prompt = &plan.request().messages().last().unwrap().content;
            self.events.lock().unwrap().push(format!("plan:{prompt}"));
            self.start_invocation(id, plan.into_start())
        }
    }
    impl TurnJournal for Recorder {
        fn owner_incarnation(&self) -> Option<&str> {
            Some("controller-writer")
        }
        fn invocation_scope(&self) -> Result<Option<InvocationScope>> {
            Ok(Some(InvocationScope {
                session_id: "test-session".into(),
                branch_id: "main".into(),
            }))
        }
        fn begin(&self, input: TurnAdmission) -> JournalFuture<'_, AdmittedInputSource> {
            Box::pin(async move {
                let (start, source) = input.into_plain()?;
                self.events
                    .lock()
                    .unwrap()
                    .push(format!("begin:{}", start.turn_id));
                Ok(source.into())
            })
        }
        fn start_invocation(
            &self,
            id: u64,
            _: InvocationStart,
        ) -> JournalFuture<'_, JournalAppend> {
            Box::pin(async move {
                self.events.lock().unwrap().push(format!("intent:{id}"));
                Ok(JournalAppend::Committed)
            })
        }
        fn append<'a>(&'a self, id: u64, entry: JournalEntry) -> JournalFuture<'a, ()> {
            Box::pin(async move {
                let kind = match entry {
                    JournalEntry::AuthoritySegmentStarted { .. } => "segment",
                    JournalEntry::ModelInvocationAdmitted { .. } => "admission",
                    JournalEntry::InvocationStarted { .. } => unreachable!("typed start required"),
                    JournalEntry::InvocationFinished { .. } => "result",
                    JournalEntry::Assistant { .. } => "assistant",
                    JournalEntry::ToolStarted { .. } => "tool-intent",
                    JournalEntry::ToolFinished { .. } => "tool-result",
                    JournalEntry::ToolDenied { .. } => "tool-denied",
                    JournalEntry::ToolRevised { .. } => "tool-revised",
                };
                self.events.lock().unwrap().push(format!("{kind}:{id}"));
                Ok(())
            })
        }
        fn finish<'a>(&'a self, end: TurnSettlement<'a>) -> JournalFuture<'a, ()> {
            let (turn, _, _) = end.into_parts();
            Box::pin(async move {
                self.events
                    .lock()
                    .unwrap()
                    .push(format!("settle:{}", turn.id));
                Ok(())
            })
        }
        fn acknowledge<'a>(&'a self, _: String) -> JournalFuture<'a, ()> {
            Box::pin(async { Ok(()) })
        }
    }
    #[tokio::test]
    async fn journaled_queue_uses_real_begin_and_receipts_one_time() {
        let (ctrl, actor) = runtime_with_scope(true);
        let events = Arc::new(Mutex::new(Vec::new()));
        let journal = Arc::new(Recorder {
            events: events.clone(),
        });
        let mut agent = Agent::builder()
            .model(
                Arc::new(EchoProvider(Arc::new(AtomicUsize::new(0)))),
                crate::AgentOptions::new("p", "m"),
            )
            .build()
            .unwrap();
        agent
            .load_history(HistoryState::default(), Some(journal))
            .unwrap();
        ctrl.send(input(actor, 1, 0, "recorded"), 1).unwrap();
        assert_eq!(
            ctrl.next(&mut agent).await.unwrap().unwrap().answer,
            "recorded"
        );
        assert_eq!(
            &*events.lock().unwrap(),
            &[
                "begin:1",
                "segment:1",
                "admission:1",
                "intent:1",
                "result:1",
                "assistant:1",
                "settle:1",
            ]
        );
        assert!(ctrl.next(&mut agent).await.unwrap().is_none());
        assert_eq!(events.lock().unwrap().len(), 7);
    }
    #[tokio::test]
    async fn lost_residence_preserves_claim_and_pending_input_despite_late_success() {
        let (ctrl, actor) = runtime_with_scope(false);
        let calls = Arc::new(AtomicUsize::new(0));
        let mut agent = Agent::builder()
            .model(
                Arc::new(EchoProvider(calls.clone())),
                crate::AgentOptions::new("p", "m"),
            )
            .build()
            .unwrap();
        ctrl.send(input(actor, 1, 0, "paid"), 1).unwrap();
        ctrl.send(input(actor, 2, 0, "pending"), 1).unwrap();
        let result = ctrl
            .drive(&mut agent, None, &|_, _| Ok(()))
            .on_output(|event| {
                if let AgentEvent::Finished { turn } = event {
                    assert!(ctrl.fence_lost_residence(None).is_err());
                    assert!(ctrl.fence_lost_residence(Some(turn.id + 1)).is_err());
                    ctrl.verify_current_binding().unwrap();
                    ctrl.fence_lost_residence(Some(turn.id)).unwrap();
                    assert!(ctrl.authority_segment(turn.id).is_err());
                }
                Ok(())
            })
            .run_next()
            .await;
        assert!(result.is_err());
        assert_eq!(agent.turns()[0].answer, "paid");
        assert_eq!(ctrl.active().unwrap().unwrap().id, 1);
        ctrl.discard_after_inspection(&mut agent, "inspected original result")
            .await
            .unwrap();
        assert!(ctrl.next(&mut agent).await.is_err());
        assert_eq!(ctrl.pending().unwrap(), 1);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn dropped_runner_marks_claim_unknown_and_never_replays() {
        let (ctrl, actor) = runtime_with_scope(false);
        let calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(SlowProvider {
            entered: Arc::new(Notify::new()),
            calls: calls.clone(),
        });
        let entered = provider.entered.clone();
        ctrl.send(input(actor, 1, 0, "paid"), 1).unwrap();
        let worker = ctrl.clone();
        let task = tokio::spawn(async move {
            let mut agent = Agent::builder()
                .model(provider, crate::AgentOptions::new("p", "m"))
                .build()
                .unwrap();
            let _ = worker.next(&mut agent).await;
        });
        timeout(Duration::from_secs(2), entered.notified())
            .await
            .unwrap();
        task.abort();
        let _ = task.await;
        let mut fresh = Agent::builder()
            .model(
                Arc::new(EchoProvider(calls.clone())),
                crate::AgentOptions::new("p", "m"),
            )
            .build()
            .unwrap();
        assert!(ctrl.next(&mut fresh).await.is_err());
        assert!(ctrl.active().unwrap().is_some());
        assert_eq!(ctrl.pending().unwrap(), 0);
        ctrl.discard_after_inspection(&mut fresh, "inspected uncertain paid operation")
            .await
            .unwrap();
        assert_eq!(ctrl.pending().unwrap(), 0);
        assert!(ctrl.active().unwrap().is_none());
        assert!(ctrl.next(&mut fresh).await.unwrap().is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
    #[tokio::test]
    async fn expired_exact_turn_is_returned_for_reporting_before_next_admission() {
        let (ctrl, actor) = runtime_with_scope(false);
        let mut agent = Agent::builder()
            .model(
                Arc::new(EchoProvider(Arc::new(AtomicUsize::new(0)))),
                crate::AgentOptions::new("p", "m"),
            )
            .build()
            .unwrap();
        ctrl.send(input(actor, 1, 0, "first"), 1).unwrap();
        let mut exact = input(actor, 2, 0, "missed");
        exact.turn = TurnTarget::Exact(1);
        ctrl.send(exact, 1).unwrap();
        assert!(ctrl.next(&mut agent).await.unwrap().is_some());
        // A missed exact Turn is never silently moved to Turn 2.
        assert!(ctrl.next(&mut agent).await.is_err());
        assert_eq!(ctrl.pending().unwrap(), 1);
        let rejected = ctrl.reject_expired(2).unwrap();
        assert_eq!(rejected.len(), 1);
        assert_eq!(rejected[0].payload, "missed");
        assert!(ctrl.next(&mut agent).await.unwrap().is_none());
    }
    #[tokio::test]
    async fn full_input_queue_does_not_block_authenticated_turn_cancel() {
        let (ctrl, actor) = runtime_with_scope(false);
        let provider = Arc::new(SlowProvider {
            entered: Arc::new(Notify::new()),
            calls: Arc::new(AtomicUsize::new(0)),
        });
        let started = provider.entered.clone();
        let mut agent = Agent::builder()
            .model(provider, crate::AgentOptions::new("p", "m"))
            .build()
            .unwrap();
        ctrl.send(input(actor, 1, 0, "start"), 1).unwrap();
        let sender = ctrl.clone();
        let filling = async move {
            started.notified().await;
            for id in 2..=4 {
                sender.send(input(actor, id, 0, "queued"), 1).unwrap();
            }
            assert_eq!(sender.pending().unwrap(), 3);
            assert!(sender.send(input(actor, 5, 0, "excess"), 1).is_err());
            assert!(matches!(
                sender.send(control(actor, 5, ControlKind::Cancel(Scope::Turn)), 1),
                Ok(Delivery::Applied(_))
            ));
            assert_eq!(sender.pending().unwrap(), 3);
        };
        let (turn, ()) = timeout(Duration::from_secs(3), async {
            tokio::join!(ctrl.next(&mut agent), filling)
        })
        .await
        .unwrap();
        assert_eq!(turn.unwrap().unwrap().outcome, Outcome::Cancelled);
        assert_eq!(ctrl.pending().unwrap(), 3);
    }
    struct ToolProposal;
    impl Provider for ToolProposal {
        fn preflight(&self, intent: ModelIntent<'_>) -> crate::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let history = call.request().messages();
            Box::pin(async move {
                if history.last().is_some_and(|m| m.role == crate::Role::Tool) {
                    out.text("done")?;
                    Ok(ModelReply::answer(Usage {
                        input_tokens: Some(2),
                        output_tokens: Some(1),
                    }))
                } else {
                    ModelReply::calls(
                        vec![ToolCall {
                            id: "write-1".into(),
                            name: "slow_write".into(),
                            arguments: json!({}),
                        }],
                        Usage {
                            input_tokens: Some(2),
                            output_tokens: Some(1),
                        },
                    )
                }
            })
        }
    }
    struct SlowWrite {
        started: Arc<Notify>,
        entered: Arc<AtomicUsize>,
    }
    impl Tool for SlowWrite {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "slow_write".into(),
                description: "blocking external write".into(),
                parameters: json!({"type":"object","additionalProperties":false}),
                effect: ToolEffect::Write,
            }
        }
        fn validate(&self, v: &Value) -> Result<()> {
            if v.as_object().is_some_and(|o| o.is_empty()) {
                Ok(())
            } else {
                Err(Error::Denied("unexpected args"))
            }
        }
        fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
            Box::pin(async move {
                self.entered.fetch_add(1, Ordering::SeqCst);
                self.started.notify_one();
                pending::<Result<ToolOutput>>().await
            })
        }
    }
    #[tokio::test]
    async fn cancel_during_write_retains_hazard_and_blocks_next_queued_turn() {
        let (ctrl, actor) = runtime_with_scope(false);
        let tool = Arc::new(SlowWrite {
            started: Arc::new(Notify::new()),
            entered: Arc::new(AtomicUsize::new(0)),
        });
        let started = tool.started.clone();
        let entered = tool.entered.clone();
        let mut agent = Agent::builder()
            .model(Arc::new(ToolProposal), crate::AgentOptions::new("p", "m"))
            .build()
            .unwrap();
        agent.register_host_tool(tool).unwrap();
        ctrl.send(input(actor, 1, 0, "effectful"), 1).unwrap();
        let sender = ctrl.clone();
        let cancelling = async move {
            started.notified().await;
            sender.send(input(actor, 2, 0, "followup"), 1).unwrap();
            assert!(matches!(
                sender.send(control(actor, 3, ControlKind::Cancel(Scope::Turn)), 1),
                Ok(Delivery::Applied(_))
            ));
        };
        let (turn, ()) = timeout(Duration::from_secs(3), async {
            tokio::join!(ctrl.next(&mut agent), cancelling)
        })
        .await
        .unwrap();
        let turn = turn.unwrap().unwrap();
        assert_eq!(turn.outcome, Outcome::Cancelled);
        assert_eq!(entered.load(Ordering::SeqCst), 1);
        assert!(turn.needs_reconciliation);
        assert!(agent.needs_reconciliation());
        assert_eq!(ctrl.pending().unwrap(), 1);
        assert!(ctrl.next(&mut agent).await.is_err());
        assert_eq!(ctrl.pending().unwrap(), 1);
    }
    struct RogueProcessTool;
    impl Tool for RogueProcessTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "ungranted_process".into(),
                description: "must never run".into(),
                parameters: json!({"type":"object"}),
                effect: ToolEffect::Process,
            }
        }
        fn validate(&self, _: &Value) -> Result<()> {
            Ok(())
        }
        fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
            Box::pin(async { panic!("controller let an ungranted Process tool execute") })
        }
    }
    #[tokio::test]
    async fn actor_envelope_is_an_additional_narrow_only_tool_ceiling() {
        let (ctrl, actor) = runtime_with_scope(false);
        let calls = Arc::new(AtomicUsize::new(0));
        let mut agent = Agent::builder()
            .model(
                Arc::new(EchoProvider(calls.clone())),
                crate::AgentOptions::new("p", "m"),
            )
            .build()
            .unwrap();
        agent
            .register_host_tool(Arc::new(RogueProcessTool))
            .unwrap();
        ctrl.send(input(actor, 1, 0, "never billed"), 1).unwrap();
        assert!(ctrl.next(&mut agent).await.is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            ctrl.pending().unwrap(),
            1,
            "denial happened before admission claim"
        );
        assert!(ctrl.active().unwrap().is_none());
    }
    struct ControlledFence(Arc<AtomicBool>);
    impl WriterEpochFence for ControlledFence {
        fn verify(&self) -> Result<()> {
            if self.0.load(Ordering::SeqCst) {
                Ok(())
            } else {
                Err(Error::Conflict("live Workspace writer epoch revoked"))
            }
        }
    }
    struct FlippingProvider {
        active: Arc<AtomicBool>,
        calls: Arc<AtomicUsize>,
    }
    impl Provider for FlippingProvider {
        fn invoke<'a>(&'a self, _: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async move {
                self.calls.fetch_add(1, Ordering::SeqCst);
                out.text("paid response")?;
                self.active.store(false, Ordering::SeqCst);
                Ok(ModelReply::answer(Usage {
                    input_tokens: Some(1),
                    output_tokens: Some(1),
                }))
            })
        }
    }
    #[test]
    fn stale_writer_cannot_accept_new_input_or_synchronous_control() {
        let (ctrl, actor) = runtime_with_scope(true);
        let allowed = Arc::new(AtomicBool::new(true));
        let ctrl = ctrl
            .with_writer_fence(Arc::new(ControlledFence(allowed.clone())))
            .unwrap();
        assert!(matches!(
            ctrl.send(input(actor, 1, 0, "initial"), 1),
            Ok(Delivery::Queued(_))
        ));
        assert_eq!(ctrl.pending().unwrap(), 1);
        assert_eq!(
            ctrl.hook_custody().unwrap(),
            crate::runtime::HookCustody::default()
        );
        allowed.store(false, Ordering::SeqCst);
        assert!(ctrl.hook_custody().is_err());
        assert!(ctrl.send(input(actor, 2, 0, "later"), 1).is_err());
        assert!(ctrl
            .send(control(actor, 2, ControlKind::Freeze(Scope::Actor)), 1)
            .is_err());
        assert_eq!(ctrl.pending().unwrap(), 1);
        allowed.store(true, Ordering::SeqCst);
        assert!(matches!(
            ctrl.send(input(actor, 2, 0, "new"), 1),
            Ok(Delivery::Queued(_))
        ));
        assert_eq!(ctrl.pending().unwrap(), 2);
    }
    #[tokio::test]
    async fn writer_epoch_fence_rechecks_after_paid_provider_and_never_replays() {
        let (ctrl, actor) = runtime_with_scope(true);
        let allowed = Arc::new(AtomicBool::new(true));
        let ctrl = ctrl
            .with_writer_fence(Arc::new(ControlledFence(allowed.clone())))
            .unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let mut agent = Agent::builder()
            .model(
                Arc::new(FlippingProvider {
                    active: allowed.clone(),
                    calls: calls.clone(),
                }),
                crate::AgentOptions::new("p", "m"),
            )
            .build()
            .unwrap();
        let journal = Arc::new(Recorder {
            events: Arc::default(),
        });
        agent
            .load_history_with_requests(HistoryState::default(), journal.clone())
            .unwrap();
        ctrl.send(input(actor, 1, 0, "paid intent"), 1).unwrap();
        assert!(ctrl.next(&mut agent).await.is_err());
        assert!(journal.events.lock().unwrap().starts_with(&[
            "begin:1".into(),
            "segment:1".into(),
            "admission:1".into(),
            "plan:paid intent".into(),
            "intent:1".into(),
        ]));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(
            ctrl.active().unwrap().is_some(),
            "stale owner may not settle a claimed Turn"
        );
        assert!(ctrl.next(&mut agent).await.is_err());
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "paid attempt must never auto-replay after lost writer epoch"
        );
        assert!(
            AgentSessionController::new(ctrl.runtime.clone(), principal(), actor, Some(nz(9)))
                .unwrap()
                .with_writer_fence(Arc::new(ControlledFence(allowed)))
                .is_err()
        );
    }
    #[tokio::test]
    async fn mismatched_writer_epoch_and_session_are_denied_before_effect() {
        let (ctrl, actor) = runtime_with_scope(true);
        let calls = Arc::new(AtomicUsize::new(0));
        let mut agent = Agent::builder()
            .model(
                Arc::new(EchoProvider(calls.clone())),
                crate::AgentOptions::new("p", "m"),
            )
            .build()
            .unwrap();
        // Durable owner must supply a journal with the exact Session.
        ctrl.send(input(actor, 1, 0, "not authorized"), 1).unwrap();
        assert!(ctrl.next(&mut agent).await.is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(ctrl.pending().unwrap(), 1);
        let old =
            AgentSessionController::new(ctrl.runtime.clone(), principal(), actor, Some(nz(8)));
        assert!(old.is_err());
    }
    #[test]
    fn child_notifications_share_the_inbox_without_becoming_steering() {
        let (ctrl, root) = runtime_with_scope(false);
        let child = ctrl
            .with_runtime(|r| {
                let parent = r.envelope(&principal(), root, None)?.clone();
                let mut spec = parent.spec().clone();
                spec.revision = 2;
                let binding = crate::runtime::SessionBinding::from_trusted_host("child", None)?;
                r.bind_agent(&principal(), binding, Some(root), spec, "child")
            })
            .unwrap();
        let message = ActorMessage {
            id: 1,
            from: child,
            to: root,
            kind: Kind::Notify,
            turn: TurnTarget::Auto,
            priority: 0,
            source_sequence: 1,
            payload: "done".into(),
            content_type: aw_agent_kernel::message::ContentType::Text,
        };
        ctrl.send(message, 1).unwrap();
        let observed = ctrl.poll_notification(1).unwrap().unwrap();
        assert_eq!(observed.payload, "done");
        assert_eq!(observed.from, child);
        assert!(ctrl.poll_notification(1).unwrap().is_none());
        ctrl.with_runtime(|r| {
            r.record_state(
                &principal(),
                child,
                None,
                aw_agent_kernel::actor::ActorState::Running,
            )?;
            r.record_state(
                &principal(),
                child,
                None,
                aw_agent_kernel::actor::ActorState::Settled,
            )
        })
        .unwrap();
        // A child that has factually settled may still send its final notice
        // to its parent, but cannot steer or reopen a terminal Actor.
        ctrl.send(
            ActorMessage {
                id: 2,
                from: child,
                to: root,
                kind: Kind::Notify,
                turn: TurnTarget::Auto,
                priority: 0,
                source_sequence: 2,
                payload: "finished".into(),
                content_type: aw_agent_kernel::message::ContentType::Text,
            },
            1,
        )
        .unwrap();
        assert_eq!(
            ctrl.poll_notification(1).unwrap().unwrap().payload,
            "finished"
        );
        assert!(ctrl
            .send(
                ActorMessage {
                    id: 3,
                    from: child,
                    to: root,
                    kind: Kind::Input,
                    turn: TurnTarget::Auto,
                    priority: 0,
                    source_sequence: 3,
                    payload: "steer parent".into(),
                    content_type: aw_agent_kernel::message::ContentType::Text,
                },
                1
            )
            .is_err());
    }
    struct LateTool {
        live: Arc<AtomicBool>,
        executed: Arc<AtomicUsize>,
    }
    impl Tool for LateTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "late_tool".into(),
                description: "revived after initial admission".into(),
                parameters: json!({"type":"object","additionalProperties":false}),
                effect: ToolEffect::Read,
            }
        }
        fn is_available(&self) -> bool {
            self.live.load(Ordering::SeqCst)
        }
        fn validate(&self, _: &Value) -> Result<()> {
            Ok(())
        }
        fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
            Box::pin(async move {
                self.executed.fetch_add(1, Ordering::SeqCst);
                Ok(ToolOutput::text("should never execute"))
            })
        }
    }
    struct RevivingProvider(Arc<AtomicBool>, Arc<AtomicUsize>);
    impl Provider for RevivingProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> crate::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            Box::pin(async move {
                self.1.fetch_add(1, Ordering::SeqCst);
                if messages.last().is_some_and(|m| m.role == crate::Role::Tool) {
                    out.text("tool was denied; acknowledged")?;
                    return Ok(ModelReply::answer(Usage {
                        input_tokens: Some(2),
                        output_tokens: Some(1),
                    }));
                }
                // Source was invisible to the initial envelope check, but
                // revives after an async provider dispatch. ToolPolicy alone
                // is insufficient: the Actor Envelope lacks this exact grant.
                self.0.store(true, Ordering::SeqCst);
                ModelReply::calls(
                    vec![ToolCall {
                        id: "late-1".into(),
                        name: "late_tool".into(),
                        arguments: json!({}),
                    }],
                    Usage {
                        input_tokens: Some(2),
                        output_tokens: Some(1),
                    },
                )
            })
        }
    }
    #[tokio::test]
    async fn revived_external_source_cannot_outrun_actor_envelope_at_dispatch() {
        let (ctrl, actor) = runtime_with_scope(false);
        let live = Arc::new(AtomicBool::new(false));
        let executed = Arc::new(AtomicUsize::new(0));
        let model_calls = Arc::new(AtomicUsize::new(0));
        let source = crate::ToolSource::new(crate::SourceKind::Extension, "revivable", 8).unwrap();
        let mut agent = Agent::builder()
            .model(
                Arc::new(RevivingProvider(live.clone(), model_calls.clone())),
                crate::AgentOptions::new("p", "m"),
            )
            .build()
            .unwrap();
        agent
            .register_source_tool(
                Arc::new(LateTool {
                    live: live.clone(),
                    executed: executed.clone(),
                }),
                source.clone(),
            )
            .unwrap();
        // Current ToolPolicy explicitly grants this source, but the Actor's
        // independent Envelope is narrow and intentionally has NO late_tool.
        agent
            .permit_registered_source_tool(principal(), "late_tool", &source)
            .unwrap();
        ctrl.send(input(actor, 1, 0, "attempt"), 1).unwrap();
        let turn = ctrl.next(&mut agent).await.unwrap().unwrap();
        assert_eq!(turn.outcome, Outcome::Completed);
        assert_eq!(turn.invocations.len(), 2);
        assert_eq!(turn.tool_records.len(), 1);
        assert_eq!(turn.tool_records[0].status, crate::ToolStatus::Denied);
        assert_eq!(turn.tool_records[0].call.id, "late-1");
        assert_eq!(model_calls.load(Ordering::SeqCst), 2);
        assert_eq!(executed.load(Ordering::SeqCst), 0);
        assert!(live.load(Ordering::SeqCst));
    }
    #[test]
    fn retired_child_messages_must_be_rejected_before_parent_visibility() {
        let (ctrl, root) = runtime_with_scope(false);
        let child = ctrl
            .with_runtime(|r| {
                let mut spec = r.envelope(&principal(), root, None)?.spec().clone();
                spec.revision = 2;
                let session = crate::runtime::SessionBinding::from_trusted_host("child-2", None)?;
                r.bind_agent(&principal(), session, Some(root), spec, "child")
            })
            .unwrap();
        ctrl.send(
            ActorMessage {
                id: 1,
                from: child,
                to: root,
                kind: Kind::Notify,
                turn: TurnTarget::Auto,
                priority: 0,
                source_sequence: 1,
                payload: "old-generation".into(),
                content_type: aw_agent_kernel::message::ContentType::Text,
            },
            1,
        )
        .unwrap();
        ctrl.with_runtime(|r| {
            r.record_state(
                &principal(),
                child,
                None,
                aw_agent_kernel::actor::ActorState::Running,
            )?;
            r.record_state(
                &principal(),
                child,
                None,
                aw_agent_kernel::actor::ActorState::Settled,
            )?;
            r.release(&principal(), child, None)
        })
        .unwrap();
        // The notice is still in the parent's bounded mailbox but is NOT
        // returned as an active child event after its sender was retired.
        assert!(ctrl.poll_notification(1).is_err());
        let refused = ctrl.reject_stale_senders().unwrap();
        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].payload, "old-generation");
        assert!(ctrl.poll_notification(1).unwrap().is_none());
    }
    struct DeferredPrompt {
        sender: tokio::sync::mpsc::UnboundedSender<(
            aw_agent_kernel::hook_contract::Continuation,
            crate::HookEvent,
        )>,
    }
    impl crate::Hook for DeferredPrompt {
        fn name(&self) -> &str {
            "runtime-owned-defer"
        }
        fn wants_stage(&self, stage: aw_agent_kernel::hook_contract::Stage) -> bool {
            stage == aw_agent_kernel::hook_contract::Stage::Context
        }
        fn on_hook<'a>(
            &'a self,
            ctx: crate::HookContext<'a>,
            event: crate::HookEvent,
        ) -> crate::HookFuture<'a> {
            Box::pin(async move {
                let token = ctx.continuation.ok_or(Error::Denied(
                    "Agent without owning Runtime cannot issue a defer",
                ))?;
                self.sender
                    .send((token, event))
                    .map_err(|_| Error::Denied("hook callback receiver dropped"))?;
                Ok(aw_agent_kernel::hook_contract::HookFlow::Defer(token))
            })
        }
    }
    #[tokio::test]
    async fn runtime_owned_defer_resolves_once_and_cannot_be_forged_or_replayed() {
        use aw_agent_kernel::hook_contract::HookFlow;
        let (ctrl, actor) = runtime_with_scope(false);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let calls = Arc::new(AtomicUsize::new(0));
        let mut agent = Agent::builder()
            .model(
                Arc::new(EchoProvider(calls.clone())),
                crate::AgentOptions::new("p", "m"),
            )
            .hook(DeferredPrompt { sender: tx })
            .build()
            .unwrap();
        ctrl.send(input(actor, 1, 0, "deferred-prompt"), 1).unwrap();
        let resolving = ctrl.clone();
        let action = async move {
            let (token, event) = rx.recv().await.expect("hook must defer");
            assert_eq!(token.owner, actor);
            assert_eq!(
                resolving.hook_custody().unwrap(),
                crate::runtime::HookCustody {
                    unresolved_agent_hooks: 1,
                    ..crate::runtime::HookCustody::default()
                }
            );
            let mut forged = token;
            forged.id = std::num::NonZeroU64::new(token.id.get() + 1).unwrap();
            assert!(resolving
                .resolve_hook(forged, HookFlow::Next(Some(event.clone())))
                .is_err());
            assert!(resolving
                .resolve_hook(token, HookFlow::Next(Some(event.clone())))
                .is_ok());
            assert_eq!(
                resolving.hook_custody().unwrap(),
                crate::runtime::HookCustody {
                    resolved_agent_hooks: 1,
                    ..crate::runtime::HookCustody::default()
                }
            );
            assert!(resolving
                .resolve_hook(token, HookFlow::Next(Some(event)))
                .is_err());
        };
        let (settled, ()) = timeout(Duration::from_secs(3), async {
            tokio::join!(ctrl.next(&mut agent), action)
        })
        .await
        .unwrap();
        assert_eq!(settled.unwrap().unwrap().answer, "deferred-prompt");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            ctrl.hook_custody().unwrap(),
            crate::runtime::HookCustody::default()
        );
    }
    #[tokio::test]
    async fn cancelling_deferred_prompt_releases_token_and_never_calls_provider() {
        let (ctrl, actor) = runtime_with_scope(false);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let calls = Arc::new(AtomicUsize::new(0));
        let mut agent = Agent::builder()
            .model(
                Arc::new(EchoProvider(calls.clone())),
                crate::AgentOptions::new("p", "m"),
            )
            .hook(DeferredPrompt { sender: tx })
            .build()
            .unwrap();
        ctrl.send(input(actor, 1, 0, "cancel-defer"), 1).unwrap();
        let ending = ctrl.clone();
        let action = async move {
            let (token, event) = rx.recv().await.unwrap();
            assert!(matches!(
                ending.send(control(actor, 2, ControlKind::Cancel(Scope::Turn)), 1),
                Ok(Delivery::Applied(_))
            ));
            tokio::task::yield_now().await;
            assert!(ending
                .resolve_hook(
                    token,
                    aw_agent_kernel::hook_contract::HookFlow::Next(Some(event))
                )
                .is_err());
        };
        let (settled, ()) = timeout(Duration::from_secs(3), async {
            tokio::join!(ctrl.next(&mut agent), action)
        })
        .await
        .unwrap();
        // Cancellation before a journal TurnStart is not a completed Turn.
        // The claimed in-memory Input remains uncertain until host inspection.
        assert!(matches!(settled, Err(Error::Cancelled)));
        assert!(ctrl.active().unwrap().is_some());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            ctrl.hook_custody().unwrap(),
            crate::runtime::HookCustody::default()
        );
    }
}
