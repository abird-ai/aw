//! Durable AW Agent/Turn projection for the unified jobs_* surface.
//!
//! SessionStore remains the only Agent/history owner and actor_owner::Service
//! remains the only live queue/control owner. This router is a thin resolver and
//! sanitizer; it stores no duplicate Agent lifecycle or transcript state.

#[cfg(all(test, target_os = "linux"))]
mod file_change_tests;
mod file_watches;
mod history;
mod mixed_roots;
mod turn_timeline;

use crate::{actor_owner, Error, Result};
use aw_agent_core::{
    tool::{ToolBindingAuthority, ToolBindingSnapshot, ToolCapabilitySnapshot},
    AgentExecutionBinding, Outcome, PrincipalId, ToolContext, ToolEffect, ToolOutput, ToolSource,
};
use aw_store::SessionStore;
use aw_store_api::{AgentBindingInfo, SessionView};
use aw_tools::{
    execution_ref::{AgentRef, ExecutionRef, ExecutionSegment, ResolvedExecutionRef},
    job_event::JobEventDelivery,
};
use aw_tools_adapter::agent_jobs::{
    AgentChildrenPage, AgentEventFuture, AgentJobCancel, AgentJobFuture, AgentJobGet,
    AgentJobListRequest, AgentJobRead, AgentJobRouter, AgentJobSend, AgentWakeRecipient,
    FiniteExposureOwner, FiniteProcessLayout, HistoryCursors, NativeWorkerAdmission,
    CONSTRUCTOR_WAKE_CAPABILITY,
};
use aw_tools_adapter::job_host::FiniteJobProvenance;
use aw_tools_adapter::job_runtime::{AgentListHost, JobRuntime};
use sha2::{Digest as _, Sha256};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

const MAX_HISTORY_TURNS: usize = 200;
const REGISTRY_POISONED: Error = Error::Storage("Agent jobs owner registry poisoned");
const FINITE_UNAVAILABLE: Error = Error::Denied("finite Job is unavailable");
const FOREIGN_UNAVAILABLE: Error = Error::Denied("foreign Agent child anchor unavailable");

fn private_finite_host(error: Error) -> Error {
    match error {
        Error::Cancelled => error,
        _ => FINITE_UNAVAILABLE,
    }
}

/// Resolve navigation only; reading or acting on the result still needs its own authority.
/// Only `^` consults the Store, using the same parent visibility as an Agent snapshot.
pub fn resolve_agent_reference(
    store: &SessionStore,
    actor: &PrincipalId,
    current: &AgentRef,
    reference: &str,
) -> Result<ResolvedExecutionRef> {
    let unavailable = || Error::Denied("Agent execution ref needs unavailable parent/context");
    if reference == "^" {
        let parent = store
            .agent_get(actor, &current.canonical())?
            .parent_agent_ref
            .ok_or_else(unavailable)?;
        let resolved = ExecutionRef::parse(&parent)
            .and_then(|r| r.resolve(None, None))
            .map_err(|_| Error::Storage("invalid stored parent Agent ref"))?;
        if !resolved.suffix().is_empty() || resolved.canonical() != parent {
            return Err(Error::Storage("invalid stored parent Agent ref"));
        }
        return Ok(resolved);
    }
    ExecutionRef::parse(reference)
        .map_err(|_| Error::Denied("invalid Agent execution ref"))?
        .resolve(Some(current), None)
        .map_err(|_| unavailable())
}

pub trait LiveAgentWake: Send + Sync {
    fn drives_source_jobs(&self) -> bool {
        false
    }
    fn source_job_changed(&self) {}
    fn wake(&self) -> Result<()>;
    fn close(&self) -> Result<()> {
        Err(Error::Denied(
            "this live Agent owner does not support host close",
        ))
    }
    fn is_closing(&self) -> bool {
        false
    }
}

#[derive(Clone)]
struct LiveOwner {
    owner: actor_owner::Service,
    wake: Option<Arc<dyn LiveAgentWake>>,
    wake_authority: ToolBindingAuthority,
    // The nonce binds portable continuations to one live registration. Retirement
    // clears it under the same guard used by driver clock writes.
    registration: Arc<Mutex<Option<[u8; 32]>>>,
    list_host: Option<AgentListHost>,
    #[cfg(target_os = "linux")]
    file_watches: Arc<file_watches::FileWatchWorkers>,
    native_sources: Arc<native_sources::NativeSources>,
}

impl LiveOwner {
    fn source_origin<'a>(&self, origin: &'a str) -> aw_store::AgentStateOrigin<'a> {
        aw_store::AgentStateOrigin::new(origin, Some(self.owner.bound_peer_scope().4))
    }

    fn registration_id(&self) -> Result<[u8; 32]> {
        self.registration
            .lock()
            .map_err(|_| REGISTRY_POISONED)?
            .ok_or(Error::Denied("original Agent registration unavailable"))
    }

    fn retire_clocks(&self) {
        *self.registration.lock().unwrap_or_else(|p| p.into_inner()) = None;
        self.native_sources.retire_clock();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum WakeAuthority {
    Visible(ToolBindingSnapshot),
    Hidden(ToolCapabilitySnapshot),
}

impl WakeAuthority {
    fn name(&self) -> &str {
        match self {
            Self::Visible(binding) => &binding.name,
            Self::Hidden(binding) => &binding.name,
        }
    }

    fn source(&self) -> &ToolSource {
        match self {
            Self::Visible(binding) => &binding.source,
            Self::Hidden(binding) => &binding.source,
        }
    }

    fn effect(&self) -> &ToolEffect {
        match self {
            Self::Visible(binding) => &binding.effect,
            Self::Hidden(binding) => &binding.effect,
        }
    }

    fn execution_site(&self) -> &str {
        match self {
            Self::Visible(binding) => &binding.execution_site,
            Self::Hidden(binding) => &binding.execution_site,
        }
    }

    fn authority_revision(&self) -> u64 {
        match self {
            Self::Visible(binding) => binding.authority_revision,
            Self::Hidden(binding) => binding.authority_revision,
        }
    }

    fn registry_revision(&self) -> u64 {
        match self {
            Self::Visible(binding) => binding.registry_revision,
            Self::Hidden(_) => 0,
        }
    }

    fn visible(&self) -> bool {
        matches!(self, Self::Visible(_))
    }

    fn effect_label(&self) -> &'static str {
        match self.effect() {
            ToolEffect::Read => "read",
            ToolEffect::Write => "write",
            ToolEffect::Process => "process",
            ToolEffect::Control => "control",
            ToolEffect::Unknown => "unknown",
        }
    }

    fn matches_receipt(&self, receipt: &aw_store::AgentJobWakeAdmission) -> bool {
        let source = self.source();
        receipt.tool_name == self.name()
            && receipt.source_kind == source.kind_label()
            && receipt.source_id == source.id
            && receipt.source_epoch == source.epoch
            && receipt.execution_site == self.execution_site()
            && receipt.visible == self.visible()
            && receipt.registry_revision == self.visible().then(|| self.registry_revision())
            && receipt.authority_revision == self.authority_revision()
            && receipt.effect == self.effect_label()
    }
}

#[derive(Clone)]
struct WakeAdmission {
    recipient_ref: String,
    actor: PrincipalId,
    membership_epoch: u64,
    audience_epoch: u64,
    owner: bool,
    access_generation: [u8; 32],
    authority: WakeAuthority,
}

mod event_wakes;
mod native_sources;
mod process_stop;
pub use process_stop::PreparedProcessStop;

#[derive(Clone)]
pub struct Router {
    store: SessionStore,
    actor: PrincipalId,
    cursor_key: [u8; 32],
    root_pages: Arc<aw_store::JobRootPager>,
    finite_capacity: usize,
    owners: Arc<Mutex<HashMap<String, LiveOwner>>>,
    wake_admissions: Arc<Mutex<HashMap<String, WakeAdmission>>>,
    revision_watchers: Arc<Mutex<HashMap<String, tokio::sync::watch::Sender<u64>>>>,
}

/// Original registered finite owner and its Store publication proof.
struct FinitePublication<'a> {
    pager: &'a aw_store::JobRootPager,
    store: &'a SessionStore,
    context: aw_host::service::CallContext<'a>,
    turn: &'a aw_control::TurnRef,
    stop: &'a aw_agent_core::CancellationToken,
    host: AgentListHost,
    owner: actor_owner::Service,
    authority: ToolBindingAuthority,
    proof: [u8; 32],
}

impl FinitePublication<'_> {
    fn listing<'a>(
        origin: &'a str,
        host: &'a AgentListHost,
        owner: &actor_owner::Service,
    ) -> aw_store::HostTurnListing<'a> {
        aw_store::HostTurnListing {
            origin_ref: origin,
            target: host.binding(),
            route: host.id(),
            writer_epoch: owner.bound_peer_scope().4,
        }
    }

    /// Never adopt a replacement writer for a bound mutation. Read-only
    /// pages and exact receipt lookups do not enter this gate.
    fn control_scope(&self) -> Result<(&str, u64)> {
        let (_, _, _, site, epoch) = self.owner.bound_peer_scope();
        if !self.context.matches_agent_writer(epoch) {
            return Err(Error::Conflict("finite Job origin writer changed"));
        }
        Ok((site, epoch))
    }

    fn verify(&self, provenance: &FiniteJobProvenance) -> Result<()> {
        Router::check_finite_parent(self.host.binding(), provenance)?;
        if provenance.original_turn != self.turn.turn_id() {
            return Err(FINITE_UNAVAILABLE);
        }
        self.owner.verify_rpc_state()?;
        self.pager.verify_host_turn_children(
            self.store,
            self.context.caller(),
            Self::listing(self.context.current_agent_ref(), &self.host, &self.owner),
            self.turn,
            self.proof,
            [(
                provenance.canonical_job_ref.as_str(),
                provenance.initiating_actor.as_str(),
            )],
            self.stop,
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnerInstall {
    Replace,
    IfAbsent,
    /// Driver startup decides whether the original creation task warrants a wake.
    DriverIfAbsent,
}

#[derive(Clone)]
enum Target {
    Agent {
        canonical: String,
        binding: AgentBindingInfo,
    },
    Turn {
        canonical: String,
        binding: AgentBindingInfo,
        turn: u64,
    },
}

impl Router {
    pub fn new(store: SessionStore, actor: PrincipalId, finite_capacity: usize) -> Result<Self> {
        if finite_capacity == 0 || finite_capacity > 8_192 {
            return Err(Error::Limit("invalid Agent jobs finite exposure capacity"));
        }
        let mut cursor_key = [0u8; 32];
        getrandom::fill(&mut cursor_key)
            .map_err(|_| Error::Storage("OS randomness unavailable for Agent history cursors"))?;
        // The public namespace is not key material for a history cursor.
        let mut namespace = Sha256::new();
        namespace.update(b"aw-agent-job-list-namespace-v1\0");
        namespace.update(cursor_key);
        let exposure_generation = format!(
            "jxg_{}",
            namespace.finalize()[..16]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        Ok(Self {
            store,
            actor,
            cursor_key,
            root_pages: Arc::new(aw_store::JobRootPager::new(exposure_generation)?),
            finite_capacity,
            owners: Arc::new(Mutex::new(HashMap::new())),
            wake_admissions: Arc::new(Mutex::new(HashMap::new())),
            revision_watchers: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    /// Exact-actor facade over the same live Agent registry/cursors. This is
    /// the identity-preserving way for one authenticated stable-user alias and
    /// its current host alias to address the same Agent graph without copying
    /// live owners or weakening exact ToolContext actor checks.
    pub fn for_actor(&self, actor: PrincipalId) -> Self {
        Self {
            store: self.store.clone(),
            actor,
            cursor_key: self.cursor_key,
            root_pages: self.root_pages.clone(),
            finite_capacity: self.finite_capacity,
            owners: self.owners.clone(),
            wake_admissions: self.wake_admissions.clone(),
            revision_watchers: self.revision_watchers.clone(),
        }
    }

    pub(crate) fn event_store(&self) -> &SessionStore {
        &self.store
    }

    pub(crate) fn current_event_agent(
        &self,
        ctx: &ToolContext,
    ) -> Result<(String, String, String)> {
        if ctx.actor != self.actor
            || ctx.identity.actor != self.actor
            || ctx.source != ToolSource::trusted_host()
            || ctx.effect != ToolEffect::Control
        {
            return Err(Error::Denied(
                "Event tool provenance differs from its exact Host/Control grant",
            ));
        }
        let execution = ctx.execution_owner.as_ref().ok_or(Error::Denied(
            "Event tool requires a bound Agent execution owner",
        ))?;
        let current = Self::current_agent(ctx)?;
        let binding = self.binding_for_agent_ref(&current)?;
        let canonical = Self::canonical(&binding);
        let scope = ctx.scope.as_ref().ok_or(Error::Denied(
            "Event tool requires the current journaled Agent Turn scope",
        ))?;
        if execution.canonical_ref() != canonical
            || execution.session_id() != binding.session_id
            || execution.branch_id() != binding.branch_id
            || scope.session_id != binding.session_id
            || scope.branch_id != binding.branch_id
        {
            return Err(Error::Denied(
                "Event tool execution scope disagrees with authoritative Agent binding",
            ));
        }
        Ok((canonical, binding.session_id, binding.branch_id))
    }

    pub fn has_live_owner(&self, canonical_agent_ref: &str) -> Result<bool> {
        let parsed = ExecutionRef::parse(canonical_agent_ref)
            .map_err(|_| Error::Denied("invalid canonical Agent owner ref"))?;
        let resolved = parsed
            .resolve(None, None)
            .map_err(|_| Error::Denied("invalid canonical Agent owner ref"))?;
        if !resolved.suffix().is_empty() {
            return Err(Error::Denied(
                "live Agent owner lookup needs an Agent root ref",
            ));
        }
        Ok(self
            .owners
            .lock()
            .map_err(|_| Error::Storage("Agent jobs owner registry poisoned"))?
            .contains_key(&resolved.agent_ref().canonical()))
    }

    /// Capture the registered Actor's immutable writer, not a fresh Store epoch.
    pub(crate) fn live_writer_epoch(&self, canonical: &str) -> Result<Option<u64>> {
        Ok(self
            .owners
            .lock()
            .map_err(|_| REGISTRY_POISONED)?
            .get(canonical)
            .map(|live| live.owner.bound_peer_scope().4))
    }

    pub fn host_live_owner(&self, canonical_agent_ref: &str) -> Result<actor_owner::Service> {
        let parsed = ExecutionRef::parse(canonical_agent_ref)
            .map_err(|_| Error::Denied("invalid canonical Agent owner ref"))?;
        let resolved = parsed
            .resolve(None, None)
            .map_err(|_| Error::Denied("invalid canonical Agent owner ref"))?;
        if !resolved.suffix().is_empty() {
            return Err(Error::Denied(
                "live Agent owner lookup needs an Agent root ref",
            ));
        }
        Ok(self.live_owner(&resolved.agent_ref().canonical())?.owner)
    }

    pub fn wake_live_if_supported(&self, canonical_agent_ref: &str) -> Result<()> {
        let parsed = ExecutionRef::parse(canonical_agent_ref)
            .map_err(|_| Error::Denied("invalid canonical Agent owner ref"))?;
        let resolved = parsed
            .resolve(None, None)
            .map_err(|_| Error::Denied("invalid canonical Agent owner ref"))?;
        if !resolved.suffix().is_empty() {
            return Err(Error::Denied(
                "live Agent wake lookup needs an Agent root ref",
            ));
        }
        let live = self.live_owner(&resolved.agent_ref().canonical())?;
        if let Some(wake) = live.wake {
            wake.wake()?;
        }
        Ok(())
    }

    pub(crate) fn select_live_close(
        &self,
        reference: &str,
    ) -> Result<impl FnOnce() -> Result<()> + Send + 'static> {
        let live = self.live_owner(&Self::canonical_owner_ref(reference)?)?;
        let wake = live.wake.clone().ok_or(Error::Conflict(
            "non-current Agent has no live close controller",
        ))?;
        live.owner.verify_rpc_state()?;
        let registration = live.registration_id()?;
        Ok(move || {
            live.owner.verify_rpc_state()?;
            if live.registration_id()? != registration {
                return Err(Error::Conflict("Agent close controller changed"));
            }
            wake.close()
        })
    }

    pub fn request_live_close(&self, canonical_agent_ref: &str) -> Result<()> {
        self.select_live_close(canonical_agent_ref)?()
    }

    pub fn has_live_close_controller(&self, canonical_agent_ref: &str) -> Result<bool> {
        let canonical = Self::canonical_owner_ref(canonical_agent_ref)?;
        Ok(self
            .live_owner_optional(&canonical)?
            .is_some_and(|live| live.wake.is_some()))
    }

    pub fn register_live_owner(
        &self,
        canonical_agent_ref: &str,
        owner: actor_owner::Service,
        wake_authority: ToolBindingAuthority,
    ) -> Result<()> {
        self.register_live_owner_with_wake(canonical_agent_ref, owner, None, wake_authority)
    }

    pub fn register_live_owner_with_wake(
        &self,
        canonical_agent_ref: &str,
        owner: actor_owner::Service,
        wake: Option<Arc<dyn LiveAgentWake>>,
        wake_authority: ToolBindingAuthority,
    ) -> Result<()> {
        self.register_live_owner_with_jobs(canonical_agent_ref, owner, wake, wake_authority, None)
    }

    /// Capture any original finite metadata host before replacing a registration.
    pub fn register_live_owner_with_jobs(
        &self,
        canonical: &str,
        owner: actor_owner::Service,
        wake: Option<Arc<dyn LiveAgentWake>>,
        wake_authority: ToolBindingAuthority,
        jobs: Option<&Arc<JobRuntime>>,
    ) -> Result<()> {
        self.install_live_owner(
            canonical,
            owner,
            wake,
            wake_authority,
            jobs,
            OwnerInstall::Replace,
        )
        .map(|_| ())
    }

    /// Reconstructible host/runtime activation may race exact replay. Install
    /// one live owner only when the canonical Agent root has no current owner;
    /// callers that lose this race must reuse the already-live runtime rather
    /// than replace it and spawn a duplicate worker.
    pub fn register_live_owner_with_wake_if_absent(
        &self,
        canonical_agent_ref: &str,
        owner: actor_owner::Service,
        wake: Option<Arc<dyn LiveAgentWake>>,
        wake_authority: ToolBindingAuthority,
    ) -> Result<bool> {
        self.install_live_owner(
            canonical_agent_ref,
            owner,
            wake,
            wake_authority,
            None,
            OwnerInstall::IfAbsent,
        )
    }

    fn service_binding(
        &self,
        canonical: &str,
        owner: &actor_owner::Service,
    ) -> Result<AgentExecutionBinding> {
        if Self::canonical_owner_ref(canonical)? != canonical {
            return Err(Error::Denied(
                "live Agent Service requires a canonical root",
            ));
        }
        let (actor, session, branch, _, _) = owner.bound_peer_scope();
        if !owner.shares_store(&self.store) {
            return Err(Error::Denied("live Agent Service belongs to another Store"));
        }
        let binding = self.store.agent_execution_binding(actor, canonical)?;
        if binding.session_id() != session || binding.branch_id() != branch {
            return Err(Error::Denied("live Agent Service binding mismatch"));
        }
        Ok(binding)
    }

    fn check_job_owner(
        jobs: &JobRuntime,
        tools: &ToolBindingAuthority,
        owner: &actor_owner::Service,
    ) -> Result<()> {
        if !owner.supports_list_tools(tools) || !jobs.belongs_to_tools(tools) {
            return Err(Error::Denied(
                "finite list attachment requires the original source-free Agent tools",
            ));
        }
        owner.verify_rpc_state()
    }

    pub(crate) fn install_live_owner(
        &self,
        canonical: &str,
        owner: actor_owner::Service,
        wake: Option<Arc<dyn LiveAgentWake>>,
        wake_authority: ToolBindingAuthority,
        jobs: Option<&Arc<JobRuntime>>,
        mode: OwnerInstall,
    ) -> Result<bool> {
        let if_absent = mode != OwnerInstall::Replace;
        let binding = self.service_binding(canonical, &owner)?;
        if if_absent && self.has_live_owner(canonical)? {
            return Ok(false);
        }
        let list_host = if let Some(jobs) = jobs {
            Self::check_job_owner(jobs, &wake_authority, &owner)?;
            Some(jobs.capture_list_host(&binding, self.root_pages.generation())?)
        } else {
            None
        };
        let registration_id = if let Some(host) = &list_host {
            host.id()
        } else {
            let mut id = [0; 32];
            getrandom::fill(&mut id)
                .map_err(|_| Error::Storage("Agent registration entropy unavailable"))?;
            if id == [0; 32] {
                return Err(Error::Conflict("invalid Agent registration identity"));
            }
            id
        };
        let registration = Arc::new(Mutex::new(Some(registration_id)));
        let live = LiveOwner {
            owner,
            wake,
            wake_authority,
            registration,
            list_host,
            #[cfg(target_os = "linux")]
            file_watches: Default::default(),
            native_sources: Default::default(),
        };
        let mut owners = self.owners.lock().map_err(|_| REGISTRY_POISONED)?;
        if if_absent && owners.contains_key(canonical) {
            return Ok(false);
        }
        // Fence captured handles before the replacement can be observed.
        if let Some(host) = owners.get(canonical).and_then(|l| l.list_host.as_ref()) {
            host.retire_registration();
        }
        if let Some(prior) = owners.get(canonical) {
            prior.retire_clocks();
        }
        let replaced = owners.insert(canonical.into(), live.clone());
        drop(owners);
        drop(replaced);
        if live.wake.is_some() {
            // An explicit native driver attachment owns startup scheduling.
            let _ = self.reconcile_model_event_subscriptions(
                canonical,
                &live,
                mode != OwnerInstall::DriverIfAbsent,
            );
        }
        #[cfg(target_os = "linux")]
        self.restore_file_watches(canonical, &live);
        Ok(true)
    }

    /// Attach metadata to this exact registration. Never invokes its wake or
    /// acquires the runtime/Store under the owner registry lock.
    pub fn attach_finite_list_host(
        &self,
        canonical: &str,
        owner: &actor_owner::Service,
        jobs: &Arc<JobRuntime>,
    ) -> Result<()> {
        self.attach_capabilities(canonical, owner, None, Some(jobs))
    }

    /// Attach a driver to the already-registered owner without replacing it.
    pub fn attach_live_wake(
        &self,
        canonical: &str,
        owner: &actor_owner::Service,
        wake: Arc<dyn LiveAgentWake>,
    ) -> Result<()> {
        self.attach_capabilities(canonical, owner, Some(wake), None)
    }

    pub(crate) fn attach_capabilities(
        &self,
        canonical: &str,
        owner: &actor_owner::Service,
        wake: Option<Arc<dyn LiveAgentWake>>,
        jobs: Option<&Arc<JobRuntime>>,
    ) -> Result<()> {
        let original = self.live_owner(canonical)?;
        if !original.owner.same_instance(owner) {
            return Err(Error::Conflict(
                "Agent live owner changed before attachment",
            ));
        }
        if wake.is_some() && original.wake.is_some() {
            return Err(Error::Conflict("Agent live owner already has a driver"));
        }
        let candidate = if let Some(jobs) = jobs {
            let binding = self.service_binding(canonical, owner)?;
            Self::check_job_owner(jobs, &original.wake_authority, owner)?;
            match &original.list_host {
                Some(current) => {
                    if !current.matches_runtime(jobs) {
                        return Err(Error::Conflict(
                            "Agent registration has another finite host",
                        ));
                    }
                    current.check()?;
                    None
                }
                None => Some(jobs.capture_list_host(&binding, self.root_pages.generation())?),
            }
        } else {
            None
        };
        let mut owners = self.owners.lock().map_err(|_| REGISTRY_POISONED)?;
        let live = owners
            .get_mut(canonical)
            .filter(|l| Arc::ptr_eq(&l.registration, &original.registration))
            .ok_or(Error::Conflict(
                "Agent registration changed before attachment",
            ))?;
        if (wake.is_some() && live.wake.is_some())
            || (candidate.is_some() && live.list_host.is_some())
        {
            return Err(Error::Conflict(
                "Agent capabilities changed before attachment",
            ));
        }
        if let Some(host) = candidate {
            live.list_host = Some(host);
        }
        if let Some(wake) = wake {
            if wake.drives_source_jobs() {
                live.native_sources.retire_clock();
            }
            live.wake = Some(wake);
        }
        let attached = live.clone();
        drop(owners);
        if attached.wake.is_some() {
            // The driver is already the published recipient. A blocked prior
            // generation is retried independently and cannot undo attachment.
            let _ = self.reconcile_model_event_subscriptions(canonical, &attached, false);
        }
        #[cfg(target_os = "linux")]
        self.restore_file_watches(canonical, &attached);
        Ok(())
    }

    /// Retire only this original owner, preserving any replacement registration.
    pub fn clear_live_owner_if(
        &self,
        canonical_agent_ref: &str,
        owner: &actor_owner::Service,
    ) -> Result<bool> {
        let canonical = Self::canonical_owner_ref(canonical_agent_ref)?;
        self.clear_registration(&canonical, |live| {
            live.is_some_and(|l| l.owner.same_instance(owner))
        })
    }

    fn clear_registration(
        &self,
        canonical: &str,
        matches: impl FnOnce(Option<&LiveOwner>) -> bool,
    ) -> Result<bool> {
        let mut owners = self.owners.lock().map_err(|_| REGISTRY_POISONED)?;
        let current = owners.get(canonical);
        if !matches(current) {
            return Ok(false);
        }
        // Keep registration excluded through related cleanup. Acquire every lock
        // before removal, so a poisoned auxiliary registry leaves the owner intact.
        let mut admissions = self
            .wake_admissions
            .lock()
            .map_err(|_| Error::Storage("Agent wake admission registry poisoned"))?;
        let mut watchers = self
            .revision_watchers
            .lock()
            .map_err(|_| Error::Storage("Agent revision watcher registry poisoned"))?;
        if let Some(host) = current.and_then(|l| l.list_host.as_ref()) {
            host.retire_registration();
        }
        if let Some(live) = current {
            live.retire_clocks();
        }
        let removed = owners.remove(canonical);
        admissions.retain(|_, admission| admission.recipient_ref != canonical);
        let sender = watchers.remove(canonical);
        drop(watchers);
        drop(admissions);
        drop(owners);
        // Dropping a watch sender or wake implementation can wake other work.
        drop(sender);
        drop(removed);
        Ok(true)
    }

    fn canonical_owner_ref(value: &str) -> Result<String> {
        let parsed = ExecutionRef::parse(value)
            .map_err(|_| Error::Denied("invalid canonical Agent owner ref"))?;
        let resolved = parsed
            .resolve(None, None)
            .map_err(|_| Error::Denied("invalid canonical Agent owner ref"))?;
        if !resolved.suffix().is_empty() {
            return Err(Error::Denied(
                "live Agent owner operation needs an Agent root ref",
            ));
        }
        Ok(resolved.agent_ref().canonical())
    }

    /// Install the source-only clock pump for an original stdio host that owns its model loop.
    pub fn attach_stdio_clock(&self, origin: &str, owner: &actor_owner::Service) -> Result<()> {
        let owners = self.owners.lock().map_err(|_| REGISTRY_POISONED)?;
        let live = owners
            .get(origin)
            .filter(|live| live.owner.same_instance(owner))
            .ok_or(Error::Conflict(
                "stdio clock requires the registered original owner",
            ))?;
        if live.wake.is_some() {
            return Err(Error::Conflict(
                "stdio clock requires its own original owner",
            ));
        }
        live.native_sources.install_clock(
            &self.store,
            &self.actor,
            origin,
            owner.bound_peer_scope().4,
        )
    }

    pub(crate) fn clock_available(&self, caller: &PrincipalId, origin: &str) -> bool {
        self.actor == *caller
            && self
                .live_owner_optional(origin)
                .ok()
                .flatten()
                .is_some_and(|live| {
                    live.wake
                        .as_ref()
                        .is_some_and(|wake| wake.drives_source_jobs() && !wake.is_closing())
                        || live.native_sources.clock_attached()
                })
    }

    fn source_owner(
        &self,
        store: &SessionStore,
        context: aw_host::CallContext<'_>,
    ) -> Result<LiveOwner> {
        if !self.store.shares_owner(store) {
            return Err(Error::Denied("source driver belongs to another Store"));
        }
        let live = self.live_owner(context.current_agent_ref())?;
        if !context.matches_agent_writer(live.owner.bound_peer_scope().4) {
            return Err(Error::Conflict("source driver writer changed"));
        }
        Ok(live)
    }

    pub(crate) fn register_source(
        &self,
        store: &SessionStore,
        context: aw_host::CallContext<'_>,
        key: &str,
        turn: &str,
        condition: &aw_store::SourceCondition,
        wake: bool,
    ) -> Result<aw_store::SourceJobRegistration> {
        let caller = context.caller();
        let origin = context.current_agent_ref();
        let live = self.source_owner(store, context)?;
        let selected = if wake {
            Some(
                self.select_routed_wake(caller, origin, &live, true)?
                    .ok_or(Error::Denied(
                        "creator wake requires a current bounded wake capability",
                    ))?,
            )
        } else {
            None
        }
        .map(|wake| aw_store::EventWake::Selected(Box::new(wake)));
        match condition {
            aw_store::SourceCondition::Alarm { .. } => {
                self.change_clock(caller, origin, &live, true, || {
                    store.host_source_job_register(
                        caller,
                        live.source_origin(origin),
                        key,
                        turn,
                        condition,
                        selected,
                        None,
                    )
                })
            }
            _ => self.register_file_source(&live, caller, origin, key, turn, condition, selected),
        }
    }

    pub(crate) fn cancel_clock(
        &self,
        store: &SessionStore,
        context: aw_host::CallContext<'_>,
        key: &aw_control::OperationKey,
        job: &aw_control::SourceJobRef,
        revision: Option<u64>,
    ) -> Result<aw_control::CancelReceipt> {
        let live = self.source_owner(store, context)?;
        let caller = context.caller();
        let origin = context.current_agent_ref();
        self.change_clock(caller, origin, &live, false, || {
            store
                .cancel_alarm(
                    caller,
                    live.source_origin(origin),
                    job,
                    key.as_str(),
                    revision,
                )
                .map(|receipt| (receipt, false))
        })
    }

    fn change_clock<T>(
        &self,
        caller: &PrincipalId,
        origin: &str,
        live: &LiveOwner,
        start_timer: bool,
        change: impl FnOnce() -> Result<(T, bool)>,
    ) -> Result<T> {
        if self.actor != *caller {
            return Err(Error::Denied(
                "clock source caller differs from bound router",
            ));
        }
        if let Some(driver) = live.wake.as_ref().filter(|wake| wake.drives_source_jobs()) {
            let active = live.registration.lock().map_err(|_| REGISTRY_POISONED)?;
            if active.is_none() || driver.is_closing() {
                return Err(Error::Denied("original clock driver unavailable"));
            }
            let (result, registered) = change()?;
            drop(active);
            if registered {
                driver.source_job_changed();
            }
            return Ok(result);
        }
        live.native_sources
            .change_clock(&self.store, caller, origin, start_timer, change)
    }

    fn live_owner_optional(&self, canonical_agent_ref: &str) -> Result<Option<LiveOwner>> {
        Ok(self
            .owners
            .lock()
            .map_err(|_| Error::Storage("Agent jobs owner registry poisoned"))?
            .get(canonical_agent_ref)
            .cloned())
    }

    pub fn clear_live_owner(&self, canonical_agent_ref: &str) -> Result<()> {
        self.clear_registration(canonical_agent_ref, |_| true)
            .map(|_| ())
    }

    fn retire_wake_recipient(&self, canonical_agent_ref: &str) -> Result<()> {
        self.wake_admissions
            .lock()
            .map_err(|_| Error::Storage("Agent wake admission registry poisoned"))?
            .retain(|_, admission| admission.recipient_ref != canonical_agent_ref);
        Ok(())
    }

    fn canonical(info: &AgentBindingInfo) -> String {
        info.canonical_ref()
    }

    fn binding_for_agent_ref(&self, agent: &AgentRef) -> Result<AgentBindingInfo> {
        self.store.agent_binding_by_handles(
            &self.actor,
            agent.domain.as_str(),
            agent.identity.as_str(),
            agent.project.as_str(),
            agent.agent.as_str(),
        )
    }

    fn status_origin<'a>(&self, ctx: &'a ToolContext) -> Result<&'a AgentExecutionBinding> {
        let owner = ctx
            .execution_owner
            .as_ref()
            .ok_or(Error::Denied("missing Job origin"))?;
        let scope = ctx
            .scope
            .as_ref()
            .ok_or(Error::Denied("missing Job invocation scope"))?;
        if ctx.actor != self.actor
            || ctx.identity.actor != ctx.actor
            || scope.session_id != owner.session_id()
            || scope.branch_id != owner.branch_id()
            || ctx.source != ToolSource::trusted_host()
            || ctx.effect != ToolEffect::Read
        {
            return Err(Error::Denied(
                "Job snapshot differs from its trusted binding",
            ));
        }
        Ok(owner)
    }

    fn current_agent(ctx: &ToolContext) -> Result<AgentRef> {
        let binding = ctx.execution_owner.as_ref().ok_or(Error::Denied(
            "Agent jobs routing requires a bound execution owner",
        ))?;
        let parsed = ExecutionRef::parse(binding.canonical_ref())
            .map_err(|_| Error::Denied("invalid current Agent execution owner"))?;
        let resolved = parsed
            .resolve(None, None)
            .map_err(|_| Error::Denied("invalid current Agent execution owner"))?;
        if !resolved.suffix().is_empty() {
            return Err(Error::Denied(
                "current execution owner is not an Agent root",
            ));
        }
        Ok(resolved.agent_ref().clone())
    }

    fn resolve(&self, ctx: &ToolContext, reference: &str) -> Result<Option<Target>> {
        if ctx.identity.actor != ctx.actor {
            return Err(Error::Denied(
                "Agent jobs request identity differs from authenticated caller",
            ));
        }
        let current = Self::current_agent(ctx)?;
        let resolved = resolve_agent_reference(&self.store, &ctx.actor, &current, reference)?;

        // Finite Job refs remain authoritative in JobHost/JobManager.
        if matches!(
            resolved.suffix(),
            [ExecutionSegment::Turn(_), ExecutionSegment::Job(_)]
                | [
                    ExecutionSegment::Turn(_),
                    ExecutionSegment::Job(_),
                    ExecutionSegment::Node(_)
                ]
        ) {
            return Ok(None);
        }

        let binding = self.binding_for_agent_ref(resolved.agent_ref())?;
        self.store.authorize_agent_access(
            &ctx.actor,
            &binding.session_id,
            &binding.branch_id,
            aw_store::SessionParticipationAction::View,
        )?;

        match resolved.suffix() {
            [] => Ok(Some(Target::Agent {
                canonical: resolved.agent_ref().canonical(),
                binding,
            })),
            [ExecutionSegment::Turn(turn)] => {
                let turn_id = turn
                    .as_str()
                    .parse::<u64>()
                    .ok()
                    .filter(|value| *value != 0 && value.to_string() == turn.as_str())
                    .ok_or(Error::Denied("Turn handle is not canonical decimal"))?;
                Ok(Some(Target::Turn {
                    canonical: resolved.canonical(),
                    binding,
                    turn: turn_id,
                }))
            }
            _ => Ok(None),
        }
    }

    fn view(&self, viewer: &PrincipalId, binding: &AgentBindingInfo) -> Result<SessionView> {
        self.store
            .read_agent_branch_view(viewer, &binding.session_id, &binding.branch_id)
    }

    fn revision(&self, binding: &AgentBindingInfo) -> Result<u64> {
        self.store
            .agent_public_revision(&self.actor, &binding.session_id, &binding.branch_id)
    }

    // Compact rendering only. The same Store read as versioned Jobs owns
    // origin/target View, Turn disclosure, Queue activity and harness access.
    fn snapshot(
        &self,
        ctx: &ToolContext,
        target: &Target,
    ) -> Result<(u64, String, aw_control::HarnessSelection)> {
        use aw_control::{AgentJobState, SettledTurnOutcome, TurnJobActivity};
        use aw_store::{AgentLifecycle, ObservationValue};
        let (Target::Agent { canonical, .. } | Target::Turn { canonical, .. }) = target;
        let origin = ctx
            .execution_owner
            .as_ref()
            .ok_or(Error::Denied("missing Jobs origin"))?;
        ctx.check_cancellation()?;
        let (revision, value) =
            self.store
                .agent_job_status(&ctx.actor, origin.canonical_ref(), canonical)?;
        let (status, harness) = match value {
            ObservationValue::Agent {
                agent,
                activity,
                selected_harness,
            } => {
                let row = if let Some(activity) = activity {
                    let state = match activity.state {
                        AgentJobState::Idle => "idle",
                        AgentJobState::Running => "running",
                        AgentJobState::Blocked => "blocked",
                        AgentJobState::Closing => "closing",
                        AgentJobState::Closed => "closed",
                    };
                    format!(
                        "{canonical} agent {state} rev={revision} current_turn=t:{} queued={}",
                        activity.current_turn, activity.queued
                    )
                } else {
                    let lifecycle = match agent.lifecycle {
                        AgentLifecycle::Open => "open",
                        AgentLifecycle::Closing => "closing",
                        AgentLifecycle::Closed => "closed",
                    };
                    format!("{canonical} agent {lifecycle} rev={revision}")
                };
                (row, selected_harness)
            }
            ObservationValue::Turn {
                activity,
                admitted_harness,
                ..
            } => {
                let row = match activity
                    .ok_or(Error::Denied("Turn is unavailable or not yet admitted"))?
                {
                    TurnJobActivity::Waiting => format!("{canonical} turn waiting rev={revision}"),
                    TurnJobActivity::Running => format!("{canonical} turn running rev={revision}"),
                    TurnJobActivity::Cancelling => {
                        format!("{canonical} turn cancelling rev={revision}")
                    }
                    TurnJobActivity::Settled { outcome } => {
                        let outcome = match outcome {
                            SettledTurnOutcome::Completed => "ok",
                            SettledTurnOutcome::Cancelled => "cancelled",
                            SettledTurnOutcome::Incomplete => "unknown",
                            SettledTurnOutcome::Failed => "fail",
                        };
                        format!("{canonical} turn settled rev={revision} outcome={outcome}")
                    }
                };
                (row, admitted_harness)
            }
            ObservationValue::Source(_) => {
                return Err(Error::Protocol("expected Agent or Turn status"))
            }
        };
        Ok((revision, status, harness))
    }

    fn normalized_selection(request: &AgentJobRead) -> Result<String> {
        if let Some(view) = &request.view {
            return Ok(format!("view:{view}"));
        }
        if let Some(filter) = &request.filter {
            return serde_json::to_string(filter)
                .map(|encoded| format!("filter:{encoded}"))
                .map_err(|_| Error::Protocol("cannot encode Agent history filter"));
        }
        Ok("filter:default".into())
    }

    fn disclosure_fingerprint(
        viewer: &PrincipalId,
        binding: &AgentBindingInfo,
        access_generation: [u8; 32],
    ) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"aw-agent-history-disclosure-v2\0");
        for part in [
            viewer.as_str().as_bytes(),
            binding.session_id.as_bytes(),
            binding.branch_id.as_bytes(),
        ] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        }
        hash.update(access_generation);
        hash.finalize().into()
    }

    fn bounded_text(&self, ctx: &ToolContext, value: &str) -> Result<ToolOutput> {
        let budget = ctx
            .result_budget_bytes
            .min(aw_agent_core::tool::MAX_TOOL_RESULT_BYTES);
        ToolOutput::bounded_text(value, budget)
    }

    fn turn_records<'a>(
        target: &Target,
        view: &'a SessionView,
    ) -> Result<&'a [aw_agent_core::TurnRecord]> {
        match target {
            Target::Agent { .. } => Ok(&view.history.turns),
            Target::Turn { turn, .. } => view
                .history
                .turns
                .iter()
                .find(|record| record.id == *turn)
                .map(std::slice::from_ref)
                .ok_or(Error::Denied(
                    "active/uncommitted Turn history is not readable; use jobs_get",
                )),
        }
    }

    fn render_history(
        &self,
        ctx: &ToolContext,
        target: &Target,
        request: &AgentJobRead,
    ) -> Result<ToolOutput> {
        if request.wait_ms != 0 || request.cursor.is_some() && matches!(target, Target::Turn { .. })
        {
            return Err(Error::Denied(
                "Agent history wait/cursor is valid only for root historical paging",
            ));
        }
        let (canonical, binding) = match target {
            Target::Agent { canonical, binding }
            | Target::Turn {
                canonical, binding, ..
            } => (canonical, binding),
        };
        let latest = match (request.view.as_deref(), request.filter.as_ref()) {
            (None | Some("result"), None) => true,
            (None, Some(filter)) => filter == "default",
            (Some(_), Some(_)) => {
                return Err(Error::Denied(
                    "jobs_read view and filter are mutually exclusive",
                ))
            }
            _ => false,
        };
        let (view, provenance) = if latest {
            (self.view(&ctx.actor, binding)?, Default::default())
        } else {
            self.store.read_agent_branch_view_with_provenance(
                &ctx.actor,
                &binding.session_id,
                &binding.branch_id,
            )?
        };
        if view.history.needs_reconciliation {
            return Err(Error::Denied(
                "unreconciled Agent history is not disclosed; inspect the original owner",
            ));
        }
        let access = self.store.authorize_agent_access(
            &ctx.actor,
            &binding.session_id,
            &binding.branch_id,
            aw_store::SessionParticipationAction::View,
        )?;
        let turns = Self::turn_records(target, &view)?;
        if latest {
            if request.cursor.is_some() {
                return Err(Error::Denied("latest Agent result has no history cursor"));
            }
            return self.bounded_text(ctx, turns.last().map_or("", |turn| turn.answer.as_str()));
        }

        let selection = Self::normalized_selection(request)?;
        let disclosure =
            Self::disclosure_fingerprint(&ctx.actor, binding, access.access_generation);
        let cursors = HistoryCursors::new(&self.cursor_key, &disclosure, canonical, &selection);
        let start = request
            .cursor
            .as_deref()
            .map(|cursor| cursors.decode(cursor))
            .transpose()?
            .unwrap_or(0);
        let mut records = history::rows(turns, request)?.peekable();
        if records.by_ref().take(start).count() != start {
            return Err(Error::Denied(
                "Agent history cursor is past retained projection",
            ));
        }
        let record_limit = request.limit.clamp(1, MAX_HISTORY_TURNS);
        let budget = ctx
            .result_budget_bytes
            .min(aw_agent_core::tool::MAX_TOOL_RESULT_BYTES);
        let mut content = String::new();
        let mut end = start;
        while end - start < record_limit {
            let Some(record) = records.peek() else { break };
            let line = serde_json::to_string(&record.json(&provenance)?)
                .map_err(|_| Error::Protocol("cannot encode Agent history record"))?;
            if content.len() + usize::from(!content.is_empty()) + line.len() > budget {
                break;
            }
            if content.is_empty() {
                content = line;
            } else {
                content.push('\n');
                content.push_str(&line);
            }
            records.next();
            end += 1;
        }
        if records.peek().is_none() {
            return Ok(ToolOutput::text(content));
        }
        if end == start {
            return Err(Error::Limit(
                "one Agent history record cannot fit Tool result budget",
            ));
        }
        if matches!(target, Target::Turn { .. }) {
            return Err(Error::Limit("exact Turn history does not fit one page"));
        }

        // Compact JSON escapes embedded newlines: each LF starts one whole record.
        const MORE: &str = "\nmore cursor=";
        loop {
            let cursor = cursors.encode(end)?;
            if content.len() + MORE.len() + cursor.len() <= budget {
                content.push_str(MORE);
                content.push_str(&cursor);
                return Ok(ToolOutput::text(content));
            }
            let last = content.rfind('\n').ok_or(Error::Limit(
                "Agent history continuation cannot fit Tool result budget",
            ))?;
            content.truncate(last);
            end -= 1;
        }
    }

    fn execution_owner<'a>(&self, ctx: &'a ToolContext) -> Result<&'a AgentExecutionBinding> {
        if ctx.actor != self.actor || ctx.identity.actor != self.actor {
            return Err(Error::Denied("caller differs from router principal"));
        }
        let owner = ctx
            .execution_owner
            .as_ref()
            .ok_or(Error::Denied("invocation requires an execution owner"))?;
        if ctx.scope.as_ref().is_some_and(|scope| {
            scope.session_id != owner.session_id() || scope.branch_id != owner.branch_id()
        }) {
            return Err(Error::Denied(
                "invocation scope differs from execution owner",
            ));
        }
        Ok(owner)
    }

    fn native_tool_owner<'a>(&self, ctx: &'a ToolContext) -> Result<&'a AgentExecutionBinding> {
        ctx.check_cancellation()?;
        if ctx.source != ToolSource::trusted_host() {
            return Err(Error::Denied(
                "native Tool differs from its trusted binding",
            ));
        }
        self.execution_owner(ctx)
    }

    fn foreign_children_owner<'a>(
        &self,
        ctx: &'a ToolContext,
        target: &str,
    ) -> Result<&'a AgentExecutionBinding> {
        let owner = self.execution_owner(ctx)?;
        if ctx.scope.is_none() || owner.canonical_ref() == target {
            return Err(FOREIGN_UNAVAILABLE);
        }
        Ok(owner)
    }

    /// Exact Store owner and Actor facade. This check grants no operation.
    pub fn matches_owner(&self, store: &SessionStore, caller: &PrincipalId) -> bool {
        self.store.shares_owner(store) && caller == &self.actor
    }

    fn finite_host_for(
        &self,
        store: &SessionStore,
        caller: &PrincipalId,
        target_agent: &str,
    ) -> Result<(AgentListHost, actor_owner::Service, ToolBindingAuthority)> {
        if !self.matches_owner(store, caller) {
            return Err(FOREIGN_UNAVAILABLE);
        }
        let (host, owner, authority) = self
            .owners
            .lock()
            .map_err(|_| REGISTRY_POISONED)?
            .get(target_agent)
            .and_then(|entry| {
                Some((
                    entry.list_host.clone()?,
                    entry.owner.clone(),
                    entry.wake_authority.clone(),
                ))
            })
            .ok_or(FOREIGN_UNAVAILABLE)?;
        host.check().map_err(private_finite_host)?;
        owner.verify_rpc_state().map_err(private_finite_host)?;
        Ok((host, owner, authority))
    }

    fn finite_publication<'a>(
        &'a self,
        store: &'a SessionStore,
        context: aw_host::service::CallContext<'a>,
        turn: &'a aw_control::TurnRef,
        stop: &'a aw_agent_core::CancellationToken,
    ) -> Result<FinitePublication<'a>> {
        let (host, owner, authority) = self
            .finite_host_for(store, context.caller(), turn.agent_ref())
            .map_err(private_finite_host)?;
        let listing = FinitePublication::listing(context.current_agent_ref(), &host, &owner);
        let proof = self
            .root_pages
            .host_turn_children_scope(store, context.caller(), listing, turn, stop)
            .map_err(private_finite_host)?;
        Ok(FinitePublication {
            pager: &self.root_pages,
            store,
            context,
            turn,
            stop,
            host,
            owner,
            authority,
            proof,
        })
    }

    /// Resolve the origin's own live publisher for attached stream and control calls.
    fn own_finite_publication<'a>(
        &'a self,
        store: &'a SessionStore,
        context: aw_host::service::CallContext<'a>,
        turn: &'a aw_control::TurnRef,
        stop: &'a aw_agent_core::CancellationToken,
    ) -> Result<FinitePublication<'a>> {
        if turn.agent_ref() != context.current_agent_ref() {
            return Err(FINITE_UNAVAILABLE);
        }
        let publication = self.finite_publication(store, context, turn, stop)?;
        if publication.owner.bound_peer_scope().0 != context.caller() {
            return Err(FINITE_UNAVAILABLE);
        }
        Ok(publication)
    }

    /// Immediate status on the issuing local Actor only, under the same
    /// publication and final disclosure proof as a portable finite get.
    #[cfg(feature = "workspace")]
    pub fn inspect_own_finite(
        &self,
        owner: &actor_owner::Service,
        origin: &aw_control::AgentRef,
        target: &aw_control::FiniteRef,
        deadline: tokio::time::Instant,
    ) -> Result<aw_tools_adapter::finite_job_get::InspectedJob> {
        self.inspect_owned_job(owner, origin, target, deadline, |publication, scope| {
            publication
                .host
                .inspect_finite_job(&publication.authority, target, scope, |job| {
                    publication.verify(job)
                })
        })
    }

    #[doc(hidden)]
    #[cfg(feature = "workspace")]
    pub fn inspect_workspace_job(
        &self,
        owner: &actor_owner::Service,
        origin: &aw_control::AgentRef,
        target: &aw_control::FiniteRef,
        deadline: tokio::time::Instant,
    ) -> Result<aw_tools_adapter::finite_job_get::WorkspaceJob> {
        self.inspect_owned_job(owner, origin, target, deadline, |publication, scope| {
            publication
                .host
                .inspect_workspace_job(&publication.authority, target, scope, |job| {
                    publication.verify(job)
                })
        })
    }

    #[cfg(feature = "workspace")]
    fn inspect_owned_job<T>(
        &self,
        owner: &actor_owner::Service,
        origin: &aw_control::AgentRef,
        target: &aw_control::FiniteRef,
        deadline: tokio::time::Instant,
        inspect: impl FnOnce(&FinitePublication<'_>, (&str, &str)) -> Result<T>,
    ) -> Result<T> {
        let (actor, _, _, site, _) = owner.bound_peer_scope();
        if site != "local" || actor != &self.actor || target.is_node() {
            return Err(FINITE_UNAVAILABLE);
        }
        let ctx =
            aw_host::CallContext::from_trusted_host(actor, origin.as_str(), origin.project_ref())?;
        let stop = aw_agent_core::CancellationToken::new();
        ctx.for_request(&stop, deadline, &|| Ok(())).read_port(|| {
            let turn = aw_control::TurnRef::new(target.parent_turn_ref())
                .map_err(|_| FINITE_UNAVAILABLE)?;
            let publication = self.own_finite_publication(&self.store, ctx, &turn, &stop)?;
            if !publication.owner.same_instance(owner) {
                return Err(FINITE_UNAVAILABLE);
            }
            inspect(&publication, (actor.as_str(), site))
        })
    }

    fn supports_finite_control(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
        permitted: impl FnOnce(&AgentListHost, &actor_owner::Service, &ToolBindingAuthority) -> bool,
    ) -> bool {
        let origin = context.current_agent_ref();
        let caller = context.caller();
        let Ok((host, owner, authority)) = self.finite_host_for(store, caller, origin) else {
            return false;
        };
        let (actor, _, _, _, epoch) = owner.bound_peer_scope();
        actor == caller
            && context.matches_agent_writer(epoch)
            && store
                .authorize_agent_access_ref(
                    caller,
                    origin,
                    aw_store::SessionParticipationAction::Control,
                )
                .is_ok()
            && permitted(&host, &owner, &authority)
    }

    fn registered_list_host(&self, canonical: &str) -> Result<AgentListHost> {
        self.owners
            .lock()
            .map_err(|_| REGISTRY_POISONED)?
            .get(canonical)
            .and_then(|live| live.list_host.clone())
            .ok_or(FOREIGN_UNAVAILABLE)
    }

    /// Pin the Service from this registration, not just one at the same coordinates.
    /// Release the registry lock before checking the Store writer and Runtime Actor.
    fn verify_foreign_writer(&self, ctx: &ToolContext, target: &AgentListHost) -> Result<u64> {
        let canonical = target.binding().canonical_ref();
        self.foreign_children_owner(ctx, canonical)?;
        let owner = self
            .owners
            .lock()
            .map_err(|_| REGISTRY_POISONED)?
            .get(canonical)
            .filter(|live| {
                live.list_host
                    .as_ref()
                    .is_some_and(|h| h.id() == target.id())
            })
            .map(|live| live.owner.clone())
            .ok_or(FOREIGN_UNAVAILABLE)?;
        target.check()?;
        owner.verify_rpc_state()?;
        Ok(owner.bound_peer_scope().4)
    }

    /// Never hold the live registry over Store I/O. The Store repeats the writer
    /// check inside its read transaction; a replacement registration cannot return it.
    fn foreign_list_read<T>(
        &self,
        ctx: &ToolContext,
        target: &AgentListHost,
        read: impl FnOnce(&AgentExecutionBinding, u64) -> Result<T>,
    ) -> Result<T> {
        if ctx.cancellation.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let caller = self.foreign_children_owner(ctx, target.binding().canonical_ref())?;
        let writer = self.verify_foreign_writer(ctx, target)?;
        if ctx.cancellation.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let result = read(caller, writer)?;
        target.check()?;
        Ok(result)
    }

    fn tree_read<T>(
        &self,
        ctx: &ToolContext,
        target: Option<&AgentListHost>,
        read: impl FnOnce(
            &AgentExecutionBinding,
            Option<(&AgentExecutionBinding, [u8; 32], u64)>,
        ) -> Result<T>,
    ) -> Result<T> {
        if ctx.scope.is_none() {
            return Err(Error::Denied("tree listing requires a journaled caller"));
        }
        self.children_read(ctx, target, read)
    }

    fn children_read<T>(
        &self,
        ctx: &ToolContext,
        target: Option<&AgentListHost>,
        read: impl FnOnce(
            &AgentExecutionBinding,
            Option<(&AgentExecutionBinding, [u8; 32], u64)>,
        ) -> Result<T>,
    ) -> Result<T> {
        if let Some(target) = target {
            return self.foreign_list_read(ctx, target, |caller, writer| {
                read(caller, Some((target.binding(), target.id(), writer)))
            });
        }
        read(self.execution_owner(ctx)?, None)
    }

    fn check_finite_parent(
        owner: &AgentExecutionBinding,
        provenance: &FiniteJobProvenance,
    ) -> Result<()> {
        // The Store validates the full canonical ref. Also reject disagreement
        // between that route and the host's explicit original Agent/Turn.
        if provenance.original_agent_ref != owner.canonical_ref()
            || !provenance.canonical_job_ref.starts_with(&format!(
                "{}/t:{}/j:",
                owner.canonical_ref(),
                provenance.original_turn
            ))
        {
            return Err(Error::Denied(
                "finite Job provenance differs from execution owner route",
            ));
        }
        Ok(())
    }

    fn finite_scope_for(
        &self,
        ctx: &ToolContext,
        owner: &AgentExecutionBinding,
        provenance: &FiniteJobProvenance,
        grant: [u8; 32],
        writer: Option<u64>,
    ) -> Result<[u8; 32]> {
        Self::check_finite_parent(owner, provenance)?;
        self.root_pages.finite_list_scope(
            &self.store,
            &ctx.actor,
            owner,
            &provenance.canonical_job_ref,
            &provenance.initiating_actor,
            grant,
            writer,
            &ctx.cancellation,
            ctx.execution_scope
                .as_ref()
                .map(|s| s.cancellation())
                .as_ref(),
        )
    }

    fn finite_binding(&self, owner: &FiniteExposureOwner) -> Result<AgentBindingInfo> {
        if owner.actor != self.actor.as_str() {
            return Err(Error::Denied(
                "finite Job exposure principal differs from router owner",
            ));
        }
        let parsed = ExecutionRef::parse(&owner.canonical_agent_ref)
            .map_err(|_| Error::Denied("invalid finite Job exposure owner"))?;
        let resolved = parsed
            .resolve(None, None)
            .map_err(|_| Error::Denied("invalid finite Job exposure owner"))?;
        if !resolved.suffix().is_empty() {
            return Err(Error::Denied(
                "finite Job exposure owner is not an Agent root",
            ));
        }
        let binding = self.binding_for_agent_ref(resolved.agent_ref())?;
        if binding.session_id != owner.session_id || binding.branch_id != owner.branch_id {
            return Err(Error::Denied(
                "finite Job exposure owner is unavailable or unauthorized",
            ));
        }
        Ok(binding)
    }

    fn authorize_parent_agent_control(
        &self,
        ctx: &ToolContext,
        relation: &aw_store::SubagentInfo,
    ) -> Result<()> {
        let scope = ctx
            .scope
            .as_ref()
            .ok_or(Error::Denied("Agent control requires durable caller scope"))?;
        let caller = ctx
            .execution_owner
            .as_ref()
            .ok_or(Error::Denied("Agent control lacks caller identity"))?;
        if ctx.cancellation.is_cancelled()
            || ctx.turn_id == 0
            || ctx.call_id.is_empty()
            || ctx.call_id.len() > 256
            || ctx.actor != self.actor
            || ctx.identity.actor != self.actor
            || ctx.source != aw_agent_core::ToolSource::trusted_host()
            || ctx.effect != aw_agent_core::ToolEffect::Control
            || caller.session_id() != scope.session_id
            || caller.branch_id() != scope.branch_id
        {
            return Err(Error::Denied("invalid parent Agent control context"));
        }
        if relation.parent_session_id != scope.session_id
            || relation.parent_branch_id != scope.branch_id
            || self.store.active_turn_for_branch(
                &self.actor,
                &scope.session_id,
                &scope.branch_id,
            )? != Some(ctx.turn_id)
        {
            return Err(Error::Denied(
                "Agent control caller is not the active direct parent",
            ));
        }
        Ok(())
    }

    fn wake_authority_ref(
        recipient_ref: &str,
        actor: &PrincipalId,
        session_id: &str,
        access: &aw_store::AgentAccessEvidence,
        authority: &WakeAuthority,
    ) -> String {
        let source = authority.source();
        let mut hash = Sha256::new();
        hash.update(b"aw-agent-wake-recipient-admission-v3\0");
        for part in [
            recipient_ref.as_bytes(),
            actor.as_str().as_bytes(),
            session_id.as_bytes(),
            // Preserve the v3 digest of issued constructor grants across the
            // private capability rename in migration 73. No tool uses this label.
            if authority.visible() {
                authority.name().as_bytes()
            } else {
                b"jobs_subscribe"
            },
            source.kind_label().as_bytes(),
            source.id.as_bytes(),
            authority.execution_site().as_bytes(),
        ] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        }
        hash.update(access.grant_revision.to_be_bytes());
        hash.update(access.acl_revision.to_be_bytes());
        hash.update([u8::from(access.owner)]);
        hash.update(access.access_generation);
        hash.update(authority.registry_revision().to_be_bytes());
        hash.update(authority.authority_revision().to_be_bytes());
        hash.update(source.epoch.to_be_bytes());
        hash.update([match authority.effect() {
            ToolEffect::Read => 0,
            ToolEffect::Write => 1,
            ToolEffect::Process => 2,
            ToolEffect::Control => 3,
            ToolEffect::Unknown => 4,
        }]);
        format!("jwa_{:x}", hash.finalize())
    }

    pub(crate) fn mint_wake_recipient(
        &self,
        ctx: &ToolContext,
    ) -> Result<Option<AgentWakeRecipient>> {
        if ctx.identity.actor != ctx.actor {
            return Err(Error::Denied(
                "wake recipient identity differs from authenticated caller",
            ));
        }
        let execution = ctx
            .execution_owner
            .as_ref()
            .ok_or(Error::Denied("wake recipient requires a bound Agent"))?;
        let canonical = Self::current_agent(ctx)?.canonical();
        let Some(live) = self.live_owner_optional(&canonical)? else {
            return Ok(None);
        };
        let (_, session, branch, _, _) = live.owner.bound_peer_scope();
        if session != execution.session_id() || branch != execution.branch_id() {
            return Err(Error::Denied("wake recipient changed"));
        }
        let Some((admission, receipt)) = self.select_wake(&ctx.actor, &canonical, &live, true)?
        else {
            return Ok(None);
        };
        let authority_ref = receipt.authority_ref.clone();
        self.store.store_agent_job_wake_admission(receipt)?;
        let mut admissions = self
            .wake_admissions
            .lock()
            .map_err(|_| Error::Storage("Agent wake admission registry poisoned"))?;
        if !admissions.contains_key(&authority_ref)
            && admissions.len() >= self.finite_capacity.clamp(64, 8_192)
        {
            return Err(Error::Limit("Agent wake admission registry is full"));
        }
        admissions.insert(authority_ref.clone(), admission);
        Ok(Some(AgentWakeRecipient {
            canonical_ref: canonical,
            authority_ref,
        }))
    }

    /// Resolve automatic work for a model or portable Event subscription from
    /// the same live recipient, principal and currently granted visible tool.
    fn source_reference(
        ctx: &ToolContext,
        requested: &str,
    ) -> Result<Option<aw_control::SourceJobRef>> {
        if !requested
            .rsplit('/')
            .next()
            .and_then(|segment| segment.strip_prefix("j:"))
            .is_some_and(aw_control::SourceJobRef::is_source_handle)
        {
            return Ok(None);
        }
        let reference = if requested.starts_with("j:") {
            format!(
                "{}/t:{}/{}",
                Self::current_agent(ctx)?.canonical(),
                ctx.turn_id,
                requested
            )
        } else if requested.starts_with('/') {
            requested.to_owned()
        } else {
            let current = Self::current_agent(ctx)?;
            ExecutionRef::parse(requested)
                .and_then(|r| r.resolve(Some(&current), None))
                .map_err(|_| Error::Denied("invalid source Job reference"))?
                .canonical()
        };
        Ok(Some(aw_control::SourceJobRef::new(reference).map_err(
            |_| Error::Denied("invalid source Job reference"),
        )?))
    }

    /// Capture only: the original Store installs the grant with the rule.
    pub(crate) fn select_event_wake(
        &self,
        actor: &PrincipalId,
        canonical: &str,
    ) -> Result<Option<aw_store::EventWakeSelection>> {
        let Some(live) = self.live_owner_optional(canonical)? else {
            return Ok(None);
        };
        self.select_routed_wake(actor, canonical, &live, false)
    }

    fn select_routed_wake(
        &self,
        actor: &PrincipalId,
        canonical: &str,
        live: &LiveOwner,
        constructor: bool,
    ) -> Result<Option<aw_store::EventWakeSelection>> {
        let receipt = match self.select_wake(actor, canonical, live, constructor) {
            Ok(Some((_, receipt))) => receipt,
            Ok(None) => return Ok(None),
            Err(Error::Denied(_)) if !constructor => return Ok(None),
            Err(error) => return Err(error),
        };
        self.require_event_recipient(canonical, live)?;
        let admissions = self.wake_admissions.lock().map_err(|_| REGISTRY_POISONED)?;
        if !admissions.contains_key(&receipt.authority_ref)
            && admissions.len() >= self.finite_capacity.clamp(64, 8_192)
        {
            return Err(Error::Limit("Agent wake admission registry is full"));
        }
        Ok(Some(aw_store::EventWakeSelection {
            admission: receipt,
            writer_epoch: live.owner.bound_peer_scope().4,
        }))
    }

    fn select_wake(
        &self,
        actor: &PrincipalId,
        canonical: &str,
        live: &LiveOwner,
        constructor: bool,
    ) -> Result<Option<(WakeAdmission, aw_store::AgentJobWakeAdmission)>> {
        let (_, session, branch, _, _) = live.owner.bound_peer_scope();
        if live.wake.is_none() {
            return Ok(None);
        }
        let access = self.store.authorize_agent_access(
            actor,
            session,
            branch,
            aw_store::SessionParticipationAction::Control,
        )?;
        let authority = match live
            .wake_authority
            .permitted_binding(actor, aw_tools_adapter::events::EVENTS_SUBSCRIBE)
        {
            Ok(binding) => WakeAuthority::Visible(binding),
            Err(_) if !constructor => return Ok(None),
            Err(_) => WakeAuthority::Hidden(live.wake_authority.permitted_capability_binding(
                actor,
                CONSTRUCTOR_WAKE_CAPABILITY,
                &ToolSource::trusted_host(),
                &ToolEffect::Control,
            )?),
        };
        if authority.effect() != &ToolEffect::Control {
            return Err(Error::Denied("event wake authority is not Control"));
        }
        let authority_ref =
            Self::wake_authority_ref(canonical, actor, session, &access, &authority);
        let admission = WakeAdmission {
            recipient_ref: canonical.to_owned(),
            actor: actor.clone(),
            membership_epoch: access.grant_revision,
            audience_epoch: access.acl_revision,
            owner: access.owner,
            access_generation: access.access_generation,
            authority,
        };
        let source = admission.authority.source();
        let receipt = aw_store::AgentJobWakeAdmission {
            recipient_ref: canonical.to_owned(),
            actor: actor.as_str().to_owned(),
            authority_ref: authority_ref.clone(),
            session_id: session.to_owned(),
            membership_epoch: access.grant_revision,
            audience_epoch: access.acl_revision,
            owner: access.owner,
            access_generation: access.access_generation,
            tool_name: admission.authority.name().to_owned(),
            source_kind: source.kind_label().to_owned(),
            source_id: source.id.clone(),
            source_epoch: source.epoch,
            execution_site: admission.authority.execution_site().to_owned(),
            visible: admission.authority.visible(),
            registry_revision: admission
                .authority
                .visible()
                .then(|| admission.authority.registry_revision()),
            authority_revision: admission.authority.authority_revision(),
            effect: admission.authority.effect_label().to_owned(),
        };
        Ok(Some((admission, receipt)))
    }

    fn revalidate_wake_admission(
        &self,
        recipient: &AgentWakeRecipient,
        expected_actor: Option<&PrincipalId>,
    ) -> Result<WakeAdmission> {
        let cached = self
            .wake_admissions
            .lock()
            .map_err(|_| Error::Storage("Agent wake admission registry poisoned"))?
            .get(&recipient.authority_ref)
            .cloned();

        let admission = if let Some(admission) = cached {
            admission
        } else {
            let receipt = self
                .store
                .agent_job_wake_admission(&recipient.authority_ref)?
                .ok_or(Error::Denied(
                    "wake recipient admission is stale or unknown",
                ))?;
            if receipt.recipient_ref != recipient.canonical_ref {
                return Err(Error::Denied("wake recipient admission identity changed"));
            }
            let actor = PrincipalId::new(receipt.actor.clone())?;
            if expected_actor.is_some_and(|expected| expected != &actor) {
                return Err(Error::Denied("wake recipient admission actor changed"));
            }
            let access = self.store.authorize_agent_access_ref(
                &actor,
                &receipt.recipient_ref,
                aw_store::SessionParticipationAction::Control,
            )?;
            if access.grant_revision != receipt.membership_epoch
                || access.acl_revision != receipt.audience_epoch
                || access.owner != receipt.owner
                || access.access_generation != receipt.access_generation
            {
                return Err(Error::Denied(
                    "wake participant membership/audience changed after registration",
                ));
            }
            let live = self
                .owners
                .lock()
                .map_err(|_| Error::Storage("Agent jobs owner registry poisoned"))?
                .get(&receipt.recipient_ref)
                .cloned()
                .ok_or(Error::Denied("wake recipient is no longer live"))?;
            if live.wake.is_none() {
                return Err(Error::Denied(
                    "wake recipient no longer owns bounded automatic work",
                ));
            }
            let authority = if receipt.visible {
                WakeAuthority::Visible(
                    live.wake_authority
                        .permitted_binding(&actor, &receipt.tool_name)?,
                )
            } else {
                if receipt.tool_name != CONSTRUCTOR_WAKE_CAPABILITY
                    || receipt.source_kind != "host"
                    || receipt.source_id != ToolSource::trusted_host().id
                    || receipt.source_epoch != ToolSource::trusted_host().epoch
                    || receipt.effect != "control"
                {
                    return Err(Error::Denied("hidden wake admission source/effect changed"));
                }
                WakeAuthority::Hidden(live.wake_authority.permitted_capability_binding(
                    &actor,
                    &receipt.tool_name,
                    &ToolSource::trusted_host(),
                    &ToolEffect::Control,
                )?)
            };
            if !authority.matches_receipt(&receipt) {
                return Err(Error::Denied("event grant changed after wake registration"));
            }
            let expected_ref = Self::wake_authority_ref(
                &receipt.recipient_ref,
                &actor,
                &receipt.session_id,
                &access,
                &authority,
            );
            if expected_ref != recipient.authority_ref {
                return Err(Error::Denied(
                    "wake recipient admission digest no longer matches",
                ));
            }
            let admission = WakeAdmission {
                recipient_ref: receipt.recipient_ref,
                actor,
                membership_epoch: receipt.membership_epoch,
                audience_epoch: receipt.audience_epoch,
                owner: receipt.owner,
                access_generation: access.access_generation,
                authority,
            };
            let mut admissions = self
                .wake_admissions
                .lock()
                .map_err(|_| Error::Storage("Agent wake admission registry poisoned"))?;
            if admissions.len() >= self.finite_capacity.clamp(64, 8_192) {
                return Err(Error::Limit("Agent wake admission registry is full"));
            }
            admissions.insert(recipient.authority_ref.clone(), admission.clone());
            admission
        };

        if admission.recipient_ref != recipient.canonical_ref
            || expected_actor.is_some_and(|actor| actor != &admission.actor)
        {
            return Err(Error::Denied("wake recipient admission identity changed"));
        }
        let access = self.store.authorize_agent_access_ref(
            &admission.actor,
            &admission.recipient_ref,
            aw_store::SessionParticipationAction::Control,
        )?;
        if access.grant_revision != admission.membership_epoch
            || access.acl_revision != admission.audience_epoch
            || access.owner != admission.owner
            || access.access_generation != admission.access_generation
        {
            return Err(Error::Denied(
                "wake participant membership/audience changed after registration",
            ));
        }
        let live = self
            .owners
            .lock()
            .map_err(|_| Error::Storage("Agent jobs owner registry poisoned"))?
            .get(&admission.recipient_ref)
            .cloned()
            .ok_or(Error::Denied("wake recipient is no longer live"))?;
        if live.wake.is_none() {
            return Err(Error::Denied(
                "wake recipient no longer owns bounded automatic work",
            ));
        }
        match &admission.authority {
            WakeAuthority::Visible(binding) => {
                let current = live
                    .wake_authority
                    .permitted_binding(&admission.actor, admission.authority.name())?;
                if &current != binding {
                    return Err(Error::Denied("event grant changed after wake registration"));
                }
            }
            WakeAuthority::Hidden(binding) => live
                .wake_authority
                .revalidate_capability(&admission.actor, binding)?,
        }
        Ok(admission)
    }

    fn observe_revision(
        &self,
        binding: &AgentBindingInfo,
        current: u64,
        wait: bool,
    ) -> Result<Option<tokio::sync::watch::Receiver<u64>>> {
        let canonical = Self::canonical(binding);
        let mut watchers = self
            .revision_watchers
            .lock()
            .map_err(|_| Error::Storage("Agent revision watcher registry poisoned"))?;
        if let Some(sender) = watchers.get(&canonical) {
            if *sender.borrow() != current {
                sender.send_replace(current);
            }
            return Ok(wait.then(|| sender.subscribe()));
        }
        if !wait {
            return Ok(None);
        }
        let capacity = self.finite_capacity.clamp(64, 8_192);
        if watchers.len() >= capacity {
            watchers.retain(|_, sender| sender.receiver_count() != 0);
            if watchers.len() >= capacity {
                return Err(Error::Limit("Agent revision watcher capacity exhausted"));
            }
        }
        let (sender, receiver) = tokio::sync::watch::channel(current);
        watchers.insert(canonical, sender);
        Ok(Some(receiver))
    }

    fn publish_revision(&self, binding: &AgentBindingInfo) -> Result<()> {
        self.observe_revision(binding, self.revision(binding)?, false)?;
        Ok(())
    }

    fn live_owner(&self, canonical: &str) -> Result<LiveOwner> {
        self.owners
            .lock()
            .map_err(|_| Error::Storage("Agent jobs owner registry poisoned"))?
            .get(canonical)
            .cloned()
            .ok_or(Error::Conflict(
                "Agent is not attached to a live queue/control owner",
            ))
    }
}

impl aw_host::service::execution::FiniteJobsRuntime for Router {
    fn supports_finite_list(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
    ) -> bool {
        let caller = context.caller();
        let origin = context.current_agent_ref();
        let view = aw_store::SessionParticipationAction::View;
        if !self.matches_owner(store, caller)
            || store
                .authorize_agent_access_ref(caller, origin, view)
                .is_err()
        {
            return false;
        }
        if self.finite_host_for(store, caller, origin).is_ok() {
            return true;
        }
        // A visible foreign Turn can have an original finite publisher even
        // when the origin has no manager. Release the registry before Store I/O.
        let Ok(owners) = self.owners.lock() else {
            return false;
        };
        let targets: Vec<_> = owners
            .iter()
            .filter(|(target, live)| target.as_str() != origin && live.list_host.is_some())
            .map(|(target, _)| target.clone())
            .collect();
        drop(owners);
        targets.iter().any(|target| {
            store
                .authorize_agent_access_ref(caller, target, view)
                .is_ok()
                && self.finite_host_for(store, caller, target).is_ok()
        })
    }

    fn supports_turn_timeline(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
    ) -> bool {
        turn_timeline::bound_owner(self, store, context).is_ok()
    }

    fn list_agent_turns(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
        request: &aw_control::ListTurnsRequest,
        stop: &aw_agent_core::CancellationToken,
    ) -> Result<aw_control::AgentTurns> {
        turn_timeline::list(self, store, context, None, request, stop)
    }

    fn supports_child_turn_timeline(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
        child: &aw_control::AgentRef,
    ) -> bool {
        turn_timeline::bound_owner(self, store, context).is_ok()
            && turn_timeline::registered_owner(self, child.as_str()).is_ok()
    }

    fn list_child_turns(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
        creation_key: &aw_control::OperationKey,
        request: &aw_control::ListTurnsRequest,
        stop: &aw_agent_core::CancellationToken,
    ) -> Result<aw_control::AgentTurns> {
        turn_timeline::list(self, store, context, Some(creation_key), request, stop)
    }

    fn list_turn_children(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
        request: &aw_control::ListChildrenRequest,
        stop: &aw_agent_core::CancellationToken,
    ) -> Result<aw_control::TurnChildren> {
        let (host, owner, authority) =
            self.finite_host_for(store, context.caller(), request.turn.agent_ref())?;
        let listing = aw_store::HostTurnListing {
            origin_ref: context.current_agent_ref(),
            target: host.binding(),
            route: host.id(),
            writer_epoch: owner.bound_peer_scope().4,
        };
        let page = self
            .root_pages
            .host_turn_children_page(store, context.caller(), listing, request, stop)
            .map_err(private_finite_host)?;
        host.project_turn_children_page(&authority, request, &page, stop, |jobs| {
            for job in jobs {
                Self::check_finite_parent(host.binding(), job)?;
                if job.original_turn != request.turn.turn_id() {
                    return Err(FOREIGN_UNAVAILABLE);
                }
            }
            owner.verify_rpc_state()?;
            self.root_pages.verify_host_turn_children(
                store,
                context.caller(),
                listing,
                &request.turn,
                page.proof,
                jobs.iter().map(|job| {
                    (
                        job.canonical_job_ref.as_str(),
                        job.initiating_actor.as_str(),
                    )
                }),
                stop,
            )
        })
    }

    fn get_finite_job(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
        reference: &aw_control::FiniteRef,
        after: Option<&aw_control::JobVersion>,
        subscribe: bool,
        stop: &aw_agent_core::CancellationToken,
    ) -> Result<(
        aw_control::JobSnapshot,
        Option<tokio::sync::watch::Receiver<u64>>,
    )> {
        let turn = aw_control::TurnRef::new(reference.parent_turn_ref())
            .map_err(|_| FOREIGN_UNAVAILABLE)?;
        let publication = self.finite_publication(store, context, &turn, stop)?;
        let (job, wake) = publication
            .host
            .finite_job_status(&publication.authority, reference, subscribe, |provenance| {
                publication.verify(provenance)
            })
            .map_err(private_finite_host)?;
        Ok((
            aw_store::finite_job_snapshot(publication.proof, job, after)?,
            wake,
        ))
    }

    fn supports_finite_cancel(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
    ) -> bool {
        self.supports_finite_control(store, context, |host, owner, authority| {
            let (actor, _, _, site, _) = owner.bound_peer_scope();
            host.finite_cancel_grant(authority, actor, site).is_ok()
                && owner
                    .require_model_tool_grant("jobs_cancel", &ToolEffect::Control)
                    .is_ok()
        })
    }

    fn cancel_finite_job(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
        reference: &aw_control::FiniteRef,
        expected_revision: Option<u64>,
        operation_key: &str,
        stop: &aw_agent_core::CancellationToken,
    ) -> Result<aw_control::CancelReceipt> {
        let turn = aw_control::TurnRef::new(reference.parent_turn_ref())
            .map_err(|_| FINITE_UNAVAILABLE)?;
        if reference.is_node() {
            return Err(FINITE_UNAVAILABLE);
        }
        let publication = self.own_finite_publication(store, context, &turn, stop)?;
        publication.cancel(reference, expected_revision, operation_key, None, || {
            if stop.is_cancelled() {
                return Err(Error::Cancelled);
            }
            Ok(())
        })
    }

    fn supports_finite_send(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
    ) -> bool {
        self.supports_finite_control(store, context, |host, owner, authority| {
            let (actor, _, _, site, _) = owner.bound_peer_scope();
            host.finite_send_grant(authority, actor, site)
                .is_ok_and(|grant| grant.has_interactive_producer(owner.bound_tool_controller()))
        })
    }

    fn send_finite_job<'a>(
        &'a self,
        store: &'a SessionStore,
        context: aw_host::service::CallContext<'a>,
        reference: &'a aw_control::FiniteRef,
        input: &'a aw_control::ProcessInput,
        expected_revision: Option<u64>,
        key: &'a aw_control::OperationKey,
        stop: &'a aw_agent_core::CancellationToken,
    ) -> aw_host::service::execution::FiniteSendFuture<'a> {
        Box::pin(async move {
            let origin = context.current_agent_ref();
            let caller = context.caller();
            let turn = aw_control::TurnRef::new(reference.parent_turn_ref())
                .map_err(|_| FINITE_UNAVAILABLE)?;
            let publication = self.own_finite_publication(store, context, &turn, stop)?;
            let (site, epoch) = publication.control_scope()?;
            let authority = store.finite_send_authority(caller, origin, reference)?;
            publication
                .owner
                .require_model_tool_grant("jobs_send", &ToolEffect::Control)?;
            let grant = publication
                .host
                .finite_send_grant(&publication.authority, caller, site)?;
            let enqueue = grant
                .send(
                    reference,
                    input,
                    publication.owner.bound_tool_controller(),
                    stop,
                    |provenance| publication.verify(provenance).map_err(private_finite_host),
                    |intent| {
                        if stop.is_cancelled() {
                            return Err(Error::Cancelled);
                        }
                        match store.finite_send_claim(
                            caller,
                            origin,
                            key,
                            reference,
                            input,
                            expected_revision,
                            epoch,
                            self.root_pages.generation(),
                            authority,
                        )? {
                            aw_store::FiniteSendClaim::Replay(receipt) => {
                                Ok(aw_store::FiniteSendEnqueue::Finished(receipt))
                            }
                            aw_store::FiniteSendClaim::Fresh(claim) => claim.enqueue(|| {
                                if stop.is_cancelled() {
                                    return Err(Error::Cancelled);
                                }
                                intent.commit(expected_revision)
                            }),
                        }
                    },
                )
                .await?;
            match enqueue {
                aw_store::FiniteSendEnqueue::Finished(receipt) => Ok(receipt),
                aw_store::FiniteSendEnqueue::Enqueued {
                    completion,
                    outcome,
                } => {
                    // Once enqueued, the original writer can still reply after transport loss.
                    // Keep that one observation alive independently of the client's future.
                    let observed = completion.observe(move |revision| outcome.finish(revision));
                    tokio::select! {
                        biased;
                        receipt = observed => receipt.map_err(|_| Error::Transport("Process input observer stopped; recover the original operation"))?,
                        _ = stop.cancelled() => Err(Error::Transport("Process input pending; recover the original operation")),
                    }
                }
            }
        })
    }

    fn supports_finite_ack(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
    ) -> bool {
        self.supports_finite_control(store, context, |host, owner, authority| {
            let (actor, _, _, site, _) = owner.bound_peer_scope();
            host.finite_ack_grant(authority, actor, site).is_ok()
                && owner
                    .require_model_tool_grant("jobs_ack", &ToolEffect::Control)
                    .is_ok()
        })
    }

    fn ack_finite_job(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
        request: &aw_control::job_contracts::payload::AckNodeRequest,
        key: &aw_control::OperationKey,
        stop: &aw_agent_core::CancellationToken,
    ) -> Result<aw_control::OperationReceipt<aw_control::job_contracts::payload::AckReceipt>> {
        let caller = context.caller();
        let origin = context.current_agent_ref();
        let turn = aw_control::TurnRef::new(request.node.parent_turn_ref())
            .map_err(|_| FINITE_UNAVAILABLE)?;
        let publication = self.own_finite_publication(store, context, &turn, stop)?;
        let (site, epoch) = publication.control_scope()?;
        let authority = store.finite_output_authority(caller, origin, &request.node)?;
        let grant = publication
            .host
            .finite_ack_grant(&publication.authority, caller, site)?;
        grant.ack(
            request,
            publication.owner.bound_tool_controller(),
            |provenance| publication.verify(provenance).map_err(private_finite_host),
            |intent| {
                if stop.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                match store.finite_ack_claim(
                    caller,
                    origin,
                    key,
                    request,
                    epoch,
                    self.root_pages.generation(),
                    authority,
                )? {
                    aw_store::FiniteAckClaim::Replay(receipt) => Ok(receipt),
                    aw_store::FiniteAckClaim::Fresh(claim) => claim.apply(|scope| {
                        if stop.is_cancelled() {
                            return Err(Error::Cancelled);
                        }
                        intent.commit(scope)
                    }),
                }
            },
        )
    }

    fn deliver_finite_stream(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
        request: &aw_control::ReadStreamRequest,
        stop: &aw_agent_core::CancellationToken,
    ) -> Result<aw_control::StreamPage> {
        self.read_finite_page(
            store,
            context,
            request,
            aw_control::StreamEncoding::Text,
            true,
            stop,
        )?
        .into_text()
        .map_err(|_| Error::Protocol("expected finite text page"))
    }

    fn supports_finite_stream_read(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
    ) -> bool {
        let origin = context.current_agent_ref();
        let caller = context.caller();
        let Ok((host, owner, authority)) = self.finite_host_for(store, caller, origin) else {
            return false;
        };
        owner.bound_peer_scope().0 == caller
            && store
                .authorize_agent_access_ref(
                    caller,
                    origin,
                    aw_store::SessionParticipationAction::View,
                )
                .is_ok()
            && host
                .finite_stream_grant(&authority, caller)
                .is_ok_and(|grant| grant.execution_site == owner.bound_peer_scope().3)
            && owner.require_model_observer_grant("jobs_read").is_ok()
    }

    fn supports_finite_binary_read(&self) -> bool {
        true
    }

    fn read_finite_stream(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
        request: &aw_control::ReadStreamRequest,
        stop: &aw_agent_core::CancellationToken,
    ) -> Result<aw_control::StreamPage> {
        self.read_finite_page(
            store,
            context,
            request,
            aw_control::StreamEncoding::Text,
            false,
            stop,
        )?
        .into_text()
        .map_err(|_| Error::Protocol("expected finite text page"))
    }

    fn read_finite_page(
        &self,
        store: &SessionStore,
        context: aw_host::service::CallContext<'_>,
        request: &aw_control::ReadStreamRequest,
        encoding: aw_control::StreamEncoding,
        for_ack: bool,
        stop: &aw_agent_core::CancellationToken,
    ) -> Result<aw_control::StreamReadPage> {
        let caller = context.caller();
        let turn = aw_control::TurnRef::new(request.target.parent_turn_ref())
            .map_err(|_| FINITE_UNAVAILABLE)?;
        let publication = self.own_finite_publication(store, context, &turn, stop)?;
        if !for_ack {
            let site = publication.owner.bound_peer_scope().3;
            return publication.host.read_finite_page(
                &publication.authority,
                caller,
                site,
                request,
                encoding,
                |provenance| {
                    publication
                        .owner
                        .require_model_observer_grant("jobs_read")?;
                    publication.verify(provenance)
                },
            );
        }

        let (site, epoch) = publication.control_scope()?;
        let origin = context.current_agent_ref();
        let authority = store.finite_output_authority(caller, origin, &request.target)?;
        let grant = publication
            .host
            .finite_ack_grant(&publication.authority, caller, site)?;
        grant.deliver_page(
            request,
            encoding,
            publication.owner.bound_tool_controller(),
            |provenance| publication.verify(provenance).map_err(private_finite_host),
            |intent| {
                store.with_finite_output_consumer(
                    caller,
                    origin,
                    &request.target,
                    epoch,
                    self.root_pages.generation(),
                    authority,
                    |scope| {
                        if stop.is_cancelled() {
                            return Err(Error::Cancelled);
                        }
                        intent.deliver_page(scope)
                    },
                )
            },
        )
    }
}

struct RoutedProcessLayout(aw_store::FiniteProcessLayoutUse);

impl FiniteProcessLayout for RoutedProcessLayout {
    fn arm(&mut self) -> Result<()> {
        self.0.arm()
    }

    fn arm_with(&mut self, launch: &mut dyn FnMut()) -> Result<()> {
        self.0.arm_with(launch)
    }

    fn settle(
        self: Box<Self>,
        evidence: Option<aw_tools::filesystem::runner::ProcessReleaseEvidence>,
    ) -> Result<()> {
        self.0.settle(evidence)
    }
}

impl AgentJobRouter for Router {
    fn resolve_control_ref(&self, ctx: &ToolContext, reference: &str) -> Result<Option<String>> {
        Ok(self.resolve(ctx, reference)?.map(|target| match target {
            Target::Agent { canonical, .. } | Target::Turn { canonical, .. } => canonical,
        }))
    }

    fn wake_recipient(&self, ctx: &ToolContext) -> Result<Option<AgentWakeRecipient>> {
        self.mint_wake_recipient(ctx)
    }

    fn revalidate_wake_recipient(
        &self,
        ctx: &ToolContext,
        recipient: &AgentWakeRecipient,
    ) -> Result<()> {
        let canonical = Self::current_agent(ctx)?.canonical();
        if canonical != recipient.canonical_ref {
            return Err(Error::Denied("event wake recipient changed"));
        }
        self.revalidate_wake_admission(recipient, Some(&ctx.actor))
            .map(|_| ())
    }

    fn hold_native_tool_layout(
        &self,
        ctx: &ToolContext,
        tool_root: &std::path::Path,
    ) -> Result<Box<dyn Send>> {
        let binding = self.native_tool_owner(ctx)?;
        Ok(Box::new(self.store.hold_native_tool_layout(
            &self.actor,
            binding,
            tool_root,
        )?))
    }

    fn prepare_native_tool_worker(
        &self,
        ctx: &ToolContext,
        tool_root: &std::path::Path,
    ) -> Result<NativeWorkerAdmission> {
        let binding = self.native_tool_owner(ctx)?;
        let (pin, recheck) =
            self.store
                .prepare_native_tool_worker(&self.actor, binding, tool_root)?;
        Ok(NativeWorkerAdmission {
            layout: Box::new(pin),
            recheck: Some(Box::new(recheck)),
        })
    }

    fn hold_native_finite_layout(
        &self,
        owner: &FiniteExposureOwner,
        job: &str,
        tool_root: &std::path::Path,
    ) -> Result<Box<dyn Send>> {
        let binding = self.finite_binding(owner)?;
        let pin = self.store.hold_finite_native_layout(
            &self.actor,
            &binding,
            self.root_pages.generation(),
            job,
            tool_root,
        )?;
        Ok(Box::new(pin))
    }

    fn prepare_finite_native_worker(
        &self,
        owner: &FiniteExposureOwner,
        job: &str,
        tool_root: &std::path::Path,
    ) -> Result<NativeWorkerAdmission> {
        let binding = self.finite_binding(owner)?;
        let (pin, recheck) = self.store.prepare_finite_native_worker(
            &self.actor,
            &binding,
            self.root_pages.generation(),
            job,
            tool_root,
        )?;
        Ok(NativeWorkerAdmission {
            layout: Box::new(pin),
            recheck: Some(Box::new(recheck)),
        })
    }

    fn prepare_finite_process_launch(
        &self,
        owner: &FiniteExposureOwner,
        job: &str,
    ) -> Result<aw_tools_adapter::agent_jobs::FiniteProcessLaunch> {
        let binding = self.finite_binding(owner)?;
        let admission = self.store.prepare_finite_process_launch(
            &self.actor,
            &binding,
            self.root_pages.generation(),
            job,
        )?;
        Ok(Box::new(move |launch| admission.with_admission(launch)))
    }

    fn claim_finite_process_layout(
        &self,
        owner: &FiniteExposureOwner,
        job: &str,
        coordinate: u32,
        tool_root: &std::path::Path,
    ) -> Result<Box<dyn FiniteProcessLayout>> {
        let binding = self.finite_binding(owner)?;
        let claim = self.store.claim_finite_process_layout(
            &self.actor,
            &binding,
            self.root_pages.generation(),
            job,
            coordinate,
            tool_root,
        )?;
        Ok(Box::new(RoutedProcessLayout(claim)))
    }

    fn reserve_finite(
        &self,
        owner: &FiniteExposureOwner,
        canonical_ref: &str,
        capacity: usize,
    ) -> Result<()> {
        let binding = self.finite_binding(owner)?;
        self.store.finite_job_exposure_reserve_new(
            &self.actor,
            &binding,
            self.root_pages.generation(),
            canonical_ref,
            capacity.min(self.finite_capacity),
        )?;
        Ok(())
    }

    fn publish_finite(&self, owner: &FiniteExposureOwner, canonical_ref: &str) -> Result<()> {
        let binding = self.finite_binding(owner)?;
        self.store.finite_job_exposure_publish(
            &self.actor,
            &binding,
            self.root_pages.generation(),
            canonical_ref,
        )?;
        Ok(())
    }

    fn settle_finite(&self, owner: &FiniteExposureOwner, canonical_ref: &str) -> Result<()> {
        let binding = self.finite_binding(owner)?;
        self.store.finite_job_events_settled(
            &self.actor,
            &binding,
            self.root_pages.generation(),
            canonical_ref,
        )?;
        self.notify_event_subscribers();
        Ok(())
    }

    fn mixed_root_reader(&self) -> Option<&dyn aw_tools_adapter::agent_jobs::MixedRootReader> {
        Some(self)
    }

    fn list_namespace(&self) -> Option<&str> {
        Some(self.root_pages.generation())
    }

    fn foreign_list_host(&self, ctx: &ToolContext, target: &str) -> Result<AgentListHost> {
        let caller = self.foreign_children_owner(ctx, target)?;
        if self
            .store
            .agent_execution_binding(&ctx.actor, caller.canonical_ref())?
            != *caller
        {
            return Err(FOREIGN_UNAVAILABLE);
        }
        // Authorize both exact Views before looking in the live registry. No
        // resumption, fallback to our own finite host, or target wake.
        let binding = self.store.agent_execution_binding(&ctx.actor, target)?;
        let host = self.registered_list_host(target)?;
        if host.binding() != &binding {
            return Err(FOREIGN_UNAVAILABLE);
        }
        self.verify_foreign_writer(ctx, &host)?;
        self.check_foreign_list_host(ctx, &host)?;
        Ok(host)
    }

    fn check_foreign_list_host(&self, ctx: &ToolContext, target: &AgentListHost) -> Result<()> {
        let canonical = target.binding().canonical_ref();
        self.foreign_children_owner(ctx, canonical)?;
        target.check()?;
        if self.registered_list_host(canonical)?.id() != target.id() {
            return Err(FOREIGN_UNAVAILABLE);
        }
        Ok(())
    }

    fn prepare_turn_list(
        &self,
        ctx: &ToolContext,
        target: Option<&AgentListHost>,
        request: AgentJobListRequest,
        caller_writer: Option<u64>,
    ) -> Result<Box<dyn aw_tools_adapter::agent_jobs::TurnListDraft>> {
        turn_timeline::prepare(self, ctx, target, request, caller_writer)
    }

    fn agent_tree_page(
        &self,
        ctx: &ToolContext,
        target: Option<&AgentListHost>,
        request: AgentJobListRequest,
        caller_writer: Option<u64>,
        inclusive: bool,
    ) -> Result<aw_tools::jobs_list::AgentTreePage> {
        self.tree_read(ctx, target, |caller, foreign| {
            self.root_pages.agent_tree_page(
                &self.store,
                &ctx.actor,
                caller,
                foreign,
                request,
                caller_writer,
                inclusive,
                &ctx.cancellation,
            )
        })
    }

    fn agent_tree_scope(
        &self,
        ctx: &ToolContext,
        target: Option<&AgentListHost>,
        grant: [u8; 32],
        caller_writer: Option<u64>,
        paths: &[Vec<String>],
        hosts: &[AgentListHost],
    ) -> Result<[u8; 32]> {
        if hosts.len() > aw_tools::filesystem::job_manager::MAX_JOB_LIST_PAGE + 1 {
            return Err(Error::Limit("invalid Agent tree host count"));
        }
        self.tree_read(ctx, target, |caller, foreign| {
            let mut writers = Vec::with_capacity(hosts.len());
            for host in hosts {
                if ctx.cancellation.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                let writer = self.verify_foreign_writer(ctx, host)?;
                writers.push((host.binding(), writer));
            }
            let proof = self.root_pages.agent_tree_scope(
                &self.store,
                &ctx.actor,
                caller,
                foreign,
                grant,
                caller_writer,
                paths,
                &writers,
                &ctx.cancellation,
            )?;
            // Retirement fences are local; never recapture a host after the Store proof.
            for host in hosts {
                host.check()?;
            }
            Ok(proof)
        })
    }

    fn turn_tree_page(
        &self,
        ctx: &ToolContext,
        target: Option<&AgentListHost>,
        turn: u64,
        request: AgentJobListRequest,
        caller_writer: Option<u64>,
        inclusive: bool,
    ) -> Result<AgentChildrenPage> {
        self.tree_read(ctx, target, |caller, foreign| {
            self.root_pages.turn_tree_page(
                &self.store,
                &ctx.actor,
                caller,
                foreign,
                turn,
                request,
                caller_writer,
                inclusive,
                &ctx.cancellation,
            )
        })
    }

    fn turn_tree_scope(
        &self,
        ctx: &ToolContext,
        target: Option<&AgentListHost>,
        turn: u64,
        grant: [u8; 32],
        caller_writer: Option<u64>,
    ) -> Result<[u8; 32]> {
        self.tree_read(ctx, target, |caller, foreign| {
            self.root_pages.turn_tree_scope(
                &self.store,
                &ctx.actor,
                caller,
                foreign,
                turn,
                grant,
                caller_writer,
                &ctx.cancellation,
            )
        })
    }

    fn foreign_turn_children_page(
        &self,
        ctx: &ToolContext,
        target: &AgentListHost,
        turn: u64,
        request: AgentJobListRequest,
        caller_writer_epoch: Option<u64>,
    ) -> Result<AgentChildrenPage> {
        self.foreign_list_read(ctx, target, |caller, writer| {
            self.root_pages.routed_turn_children_page(
                &self.store,
                &ctx.actor,
                caller,
                target.binding(),
                target.id(),
                writer,
                turn,
                request,
                caller_writer_epoch,
                &ctx.cancellation,
            )
        })
    }

    fn foreign_turn_children_scope(
        &self,
        ctx: &ToolContext,
        target: &AgentListHost,
        turn: u64,
        grant: [u8; 32],
        caller_writer_epoch: Option<u64>,
    ) -> Result<[u8; 32]> {
        self.foreign_list_read(ctx, target, |caller, writer| {
            self.root_pages.routed_turn_children_scope(
                &self.store,
                &ctx.actor,
                caller,
                target.binding(),
                target.id(),
                writer,
                turn,
                grant,
                caller_writer_epoch,
                &ctx.cancellation,
            )
        })
    }

    fn foreign_finite_children_scope(
        &self,
        ctx: &ToolContext,
        target: &AgentListHost,
        provenance: &FiniteJobProvenance,
        grant: [u8; 32],
        caller_writer_epoch: Option<u64>,
    ) -> Result<[u8; 32]> {
        let owner = target.binding();
        Self::check_finite_parent(owner, provenance)?;
        self.foreign_list_read(ctx, target, |caller, writer| {
            self.root_pages.routed_finite_children_scope(
                &self.store,
                &ctx.actor,
                caller,
                owner,
                target.id(),
                writer,
                &provenance.canonical_job_ref,
                &provenance.initiating_actor,
                grant,
                caller_writer_epoch,
                &ctx.cancellation,
            )
        })
    }

    fn foreign_finite_scope(
        &self,
        ctx: &ToolContext,
        target: &AgentListHost,
        provenance: &FiniteJobProvenance,
        grant: [u8; 32],
    ) -> Result<()> {
        // Per-row proof of the original producer/publication; the final page
        // proof reauthorizes both Views and the writer in one Store snapshot.
        self.check_foreign_list_host(ctx, target)?;
        self.finite_scope_for(ctx, target.binding(), provenance, grant, None)?;
        self.check_foreign_list_host(ctx, target)
    }

    fn observed_agent_children_page(
        &self,
        ctx: &ToolContext,
        target: Option<&AgentListHost>,
        request: AgentJobListRequest,
        writer: Option<u64>,
    ) -> Result<AgentChildrenPage> {
        self.children_read(ctx, target, |caller, foreign| {
            self.root_pages.observed_agent_children_page(
                &self.store,
                &ctx.actor,
                caller,
                foreign,
                writer,
                request,
                &ctx.cancellation,
                ctx.execution_scope
                    .as_ref()
                    .map(|s| s.cancellation())
                    .as_ref(),
            )
        })
    }

    fn observed_agent_children_scope(
        &self,
        ctx: &ToolContext,
        target: Option<&AgentListHost>,
        grant: [u8; 32],
        agents: &[&str],
        writer: Option<u64>,
    ) -> Result<[u8; 32]> {
        self.children_read(ctx, target, |caller, foreign| {
            self.root_pages.observed_agent_children_scope(
                &self.store,
                &ctx.actor,
                caller,
                foreign,
                writer,
                grant,
                agents,
                &ctx.cancellation,
            )
        })
    }

    fn observed_turn_children_page(
        &self,
        ctx: &ToolContext,
        turn: u64,
        request: AgentJobListRequest,
        writer: Option<u64>,
    ) -> Result<AgentChildrenPage> {
        self.root_pages.observed_turn_children_page(
            &self.store,
            &ctx.actor,
            self.execution_owner(ctx)?,
            turn,
            request,
            writer,
            &ctx.cancellation,
        )
    }

    fn observed_turn_children_scope(
        &self,
        ctx: &ToolContext,
        turn: u64,
        grant: [u8; 32],
        writer: Option<u64>,
    ) -> Result<[u8; 32]> {
        self.root_pages.observed_turn_children_scope(
            &self.store,
            &ctx.actor,
            self.execution_owner(ctx)?,
            turn,
            grant,
            writer,
            &ctx.cancellation,
        )
    }

    fn finite_list_scope(
        &self,
        ctx: &ToolContext,
        provenance: &FiniteJobProvenance,
        grant: [u8; 32],
        caller_writer_epoch: Option<u64>,
    ) -> Result<[u8; 32]> {
        self.finite_scope_for(
            ctx,
            self.execution_owner(ctx)?,
            provenance,
            grant,
            caller_writer_epoch,
        )
    }

    fn release_unpublished_finite(
        &self,
        owner: &FiniteExposureOwner,
        canonical_ref: &str,
    ) -> Result<()> {
        let binding = self.finite_binding(owner)?;
        self.store.finite_job_exposure_release_unpublished(
            &self.actor,
            &binding,
            self.root_pages.generation(),
            canonical_ref,
        )
    }

    fn source_leaf_version(&self, ctx: &ToolContext, reference: &str) -> Result<String> {
        let owner = self.status_origin(ctx)?;
        let source = Self::source_reference(ctx, reference)?
            .ok_or(Error::Denied("invalid source Job ref"))?;
        let outcome = self.store.observation_read(
            aw_store::SnapshotContent::Status,
            &ctx.actor,
            owner.canonical_ref(),
            source.as_str(),
            None,
        )?;
        match outcome {
            aw_store::ObservationOutcome::Snapshot {
                cursor,
                value:
                    aw_store::ObservationValue::Source(aw_control::SourceJobView {
                        observation: Some(_),
                        ..
                    }),
            } => Ok(cursor),
            _ => Err(Error::Denied("source Job is unavailable")),
        }
    }

    fn get_snapshot<'a>(
        &'a self,
        ctx: &'a ToolContext,
        reference: &'a str,
        after: Option<&'a str>,
        wait_ms: u64,
    ) -> AgentJobFuture<'a> {
        Box::pin(async move {
            self.status_origin(ctx)?;
            let target = if let Some(source) = Self::source_reference(ctx, reference)? {
                aw_control::JobTarget::Source(source)
            } else {
                match self.resolve(ctx, reference)? {
                    Some(Target::Agent { canonical, .. }) => {
                        aw_control::AgentRef::new(canonical).map(aw_control::JobTarget::Agent)
                    }
                    Some(Target::Turn { canonical, .. }) => {
                        aw_control::TurnRef::new(canonical).map(aw_control::JobTarget::Turn)
                    }
                    None => return Ok(None),
                }
                .map_err(|_| Error::Protocol("invalid resolved Job reference"))?
            };
            let origin = Self::current_agent(ctx)?.canonical();
            let origin = aw_control::AgentRef::new(origin)
                .map_err(|_| Error::Denied("invalid Job origin"))?;
            let context = aw_host::CallContext::from_trusted_host(
                &ctx.actor,
                origin.as_str(),
                origin.project_ref(),
            )?;
            let request = aw_control::GetJobRequest {
                target,
                after: after
                    .map(aw_control::JobVersion::new)
                    .transpose()
                    .map_err(|_| Error::Denied("invalid Job version"))?,
                wait_ms: u32::try_from(wait_ms).map_err(|_| Error::Limit("invalid Job wait"))?,
            };
            let service = aw_host::Service::from_store(self.store.clone());
            let jobs = service.jobs();
            let snapshot = tokio::select! {
                biased;
                _ = ctx.cancelled() => return Err(Error::Cancelled),
                result = aw_tools_adapter::wait::Wait::Snapshot.during(ctx, jobs.status_snapshot(&context, &request)) => result?,
            };
            // The status grant covers metadata. Reading a Turn answer requires jobs_read.
            let mut value = serde_json::to_value(snapshot)
                .map_err(|_| Error::Protocol("cannot render Job snapshot"))?;
            if let Some(status) = value
                .pointer_mut("/value/job/observation")
                .and_then(|v| v.as_object_mut())
            {
                status.remove("result");
            }
            ctx.check_cancellation()?;
            let content = value.to_string();
            if content.len()
                > ctx
                    .result_budget_bytes
                    .min(aw_agent_core::tool::MAX_TOOL_RESULT_BYTES)
            {
                return Err(Error::Limit("Job snapshot exceeds Tool result budget"));
            }
            Ok(Some(ToolOutput::text(content)))
        })
    }

    fn get<'a>(&'a self, ctx: &'a ToolContext, request: AgentJobGet) -> AgentJobFuture<'a> {
        Box::pin(async move {
            let origin = self.status_origin(ctx)?;
            let Some(target) = self.resolve(ctx, &request.reference)? else {
                return Ok(None);
            };
            let binding = match &target {
                Target::Agent { binding, .. } | Target::Turn { binding, .. } => binding,
            };
            let mut snapshot = self.snapshot(ctx, &target)?;
            let baseline = request.revision.unwrap_or(snapshot.0);
            let should_wait = snapshot.0 == baseline && request.wait_ms != 0;
            if let Some(mut revision) = self.observe_revision(binding, snapshot.0, should_wait)? {
                // Store commits include authority changes without an Agent rev.
                // The original router also signals live transitions and retirement.
                let agent_ref = binding.canonical_ref();
                let store = self.store.agent_revision_watch(
                    &ctx.actor,
                    origin.canonical_ref(),
                    &agent_ref,
                    baseline,
                    request.wait_ms,
                );
                let store = aw_tools_adapter::wait::Wait::Revision.during(ctx, store);
                tokio::pin!(store);
                loop {
                    tokio::select! {
                        biased;
                        _ = ctx.cancelled() => return Err(Error::Cancelled),
                        result = &mut store => { result?; break; }
                        changed = revision.changed() => {
                            if changed.is_err() || self.revision(binding)? != baseline {
                                break;
                            }
                        }
                    }
                }
                snapshot = self.snapshot(ctx, &target)?;
            }
            let (_, mut row, harness) = snapshot;
            if let aw_control::HarnessSelection::Bound(binding) = harness {
                use std::fmt::Write;
                write!(
                    row,
                    " harness_revision={} binding_revision={}",
                    binding.revision, binding.binding_revision
                )
                .expect("writing to String");
            }
            Ok(Some(self.bounded_text(ctx, &row)?))
        })
    }

    fn read<'a>(&'a self, ctx: &'a ToolContext, request: AgentJobRead) -> AgentJobFuture<'a> {
        Box::pin(async move {
            if Self::source_reference(ctx, &request.reference)?.is_some() {
                return Err(Error::Denied(
                    "durable clock and file jobs have no output stream; use jobs_get for state",
                ));
            }
            let Some(target) = self.resolve(ctx, &request.reference)? else {
                return Ok(None);
            };
            Ok(Some(self.render_history(ctx, &target, &request)?))
        })
    }

    fn send<'a>(&'a self, ctx: &'a ToolContext, request: AgentJobSend) -> AgentJobFuture<'a> {
        Box::pin(async move {
            let Some(target) = self.resolve(ctx, &request.reference)? else {
                return Ok(None);
            };
            let Target::Agent { canonical, binding } = target else {
                return Err(Error::Denied(
                    "jobs_send requires an Agent root, not a Turn",
                ));
            };
            self.store.authorize_agent_access(
                &ctx.actor,
                &binding.session_id,
                &binding.branch_id,
                aw_store::SessionParticipationAction::Submit,
            )?;
            let live = self.live_owner(&canonical)?;
            if live.wake.as_ref().is_some_and(|wake| wake.is_closing()) {
                return Err(Error::Conflict(
                    "Agent is closing and accepts no future input",
                ));
            }
            let caller = Self::current_agent(ctx)?.canonical();
            if caller == canonical {
                live.owner
                    .jobs_queue_text(ctx, &canonical, request.revision, &request.text)?;
            } else {
                live.owner.jobs_queue_text_from_parent(
                    ctx,
                    &canonical,
                    request.revision,
                    &request.text,
                )?;
            }
            if let Some(wake) = &live.wake {
                wake.wake()?;
            }
            self.publish_revision(&binding)?;
            // Submission proves neither a waiting Agent nor a particular queue depth.
            Ok(Some(ToolOutput::text(format!(
                "{canonical} agent input=submitted"
            ))))
        })
    }

    fn admit_event<'a>(&'a self, delivery: JobEventDelivery) -> AgentEventFuture<'a> {
        Box::pin(async move {
            delivery
                .validate()
                .map_err(|_| Error::Denied("invalid Job event delivery"))?;
            let recipient = AgentWakeRecipient {
                canonical_ref: delivery.recipient_ref.clone(),
                authority_ref: delivery.recipient_authority_ref.clone(),
            };
            let admission = self.revalidate_wake_admission(&recipient, None)?;
            let live = self
                .owners
                .lock()
                .map_err(|_| Error::Storage("Agent jobs owner registry poisoned"))?
                .get(&admission.recipient_ref)
                .cloned()
                .ok_or(Error::Denied("Job wake recipient is not live"))?;
            let wake = live
                .wake
                .as_ref()
                .ok_or(Error::Denied(
                    "recipient Agent has no bounded automatic-work wake owner",
                ))?
                .clone();
            let (_fact, newly_admitted) = live.owner.admit_job_event(&delivery)?;
            if newly_admitted {
                wake.wake()?;
            }
            let recipient_ref = ExecutionRef::parse(&admission.recipient_ref)
                .map_err(|_| Error::Denied("invalid canonical Agent wake recipient"))?
                .resolve(None, None)
                .map_err(|_| Error::Denied("invalid canonical Agent wake recipient"))?;
            if recipient_ref.suffix().is_empty() {
                let binding = self.binding_for_agent_ref(recipient_ref.agent_ref())?;
                self.publish_revision(&binding)?;
            }
            Ok(())
        })
    }

    fn deliver_source_events<'a>(&'a self, canonical_agent_ref: &'a str) -> AgentEventFuture<'a> {
        Box::pin(async move {
            let parsed = ExecutionRef::parse(canonical_agent_ref)
                .map_err(|_| Error::Denied("invalid canonical Agent event owner ref"))?;
            let resolved = parsed
                .resolve(None, None)
                .map_err(|_| Error::Denied("invalid canonical Agent event owner ref"))?;
            if !resolved.suffix().is_empty() {
                return Err(Error::Denied(
                    "Agent event delivery owner must be an Agent root",
                ));
            }
            let binding = self.binding_for_agent_ref(resolved.agent_ref())?;
            self.reconcile_source_events(canonical_agent_ref, &binding)
        })
    }

    fn cancel_source<'a>(
        &'a self,
        ctx: &'a ToolContext,
        reference: &'a str,
        rev: Option<u64>,
    ) -> AgentJobFuture<'a> {
        Box::pin(async move {
            let Some(source) = Self::source_reference(ctx, reference)? else {
                return Ok(None);
            };
            let owner = ctx
                .execution_owner
                .as_ref()
                .ok_or(Error::Denied("missing Job origin"))?;
            let scope = ctx
                .scope
                .as_ref()
                .ok_or(Error::Denied("missing Job invocation scope"))?;
            if ctx.actor != self.actor
                || scope.session_id != owner.session_id()
                || scope.branch_id != owner.branch_id()
                || ctx.actor != ctx.identity.actor
                || ctx.source != ToolSource::trusted_host()
                || ctx.effect != ToolEffect::Control
                || ctx.call_id.is_empty()
            {
                return Err(Error::Denied(
                    "Job cancellation differs from its trusted binding",
                ));
            }
            let key = aw_control::tool_arguments::invocation_key(
                aw_control::Method::JobsCancel,
                ctx.turn_id,
                &ctx.call_id,
            );
            ctx.check_cancellation()?;
            let receipt = self.store.model_source_job_cancel(
                &ctx.actor,
                owner,
                ctx.turn_id,
                &source,
                &key,
                rev,
            )?;
            let mut value = serde_json::to_value(receipt)
                .map_err(|_| Error::Protocol("invalid cancellation receipt"))?;
            value["operation_key"] = key.as_str().into();
            let content = value.to_string();
            if content.len() > ctx.result_budget_bytes {
                return Err(Error::Limit("source cancellation receipt exceeds budget"));
            }
            Ok(Some(ToolOutput::text(content)))
        })
    }

    fn cancel<'a>(&'a self, ctx: &'a ToolContext, request: AgentJobCancel) -> AgentJobFuture<'a> {
        Box::pin(async move {
            let Some(target) = self.resolve(ctx, &request.reference)? else {
                return Ok(None);
            };
            match target {
                Target::Agent { canonical, binding } => {
                    let relation = match self.store.subagent_for_child_branch(
                        &ctx.actor,
                        &binding.session_id,
                        &binding.branch_id,
                    )? {
                        Some(relation) => relation,
                        None => {
                            return Err(Error::Denied(
                                "root/default Agent close is a host lifecycle operation",
                            ))
                        }
                    };
                    if relation.state != "running" {
                        let snapshot = self.store.agent_get(&ctx.actor, &canonical)?;
                        let state = match snapshot.lifecycle {
                            aw_store::AgentLifecycle::Closed => "closed",
                            aw_store::AgentLifecycle::Closing => "closing",
                            aw_store::AgentLifecycle::Open => {
                                return Err(Error::Conflict("Agent delegation is not running"))
                            }
                        };
                        return Ok(Some(ToolOutput::text(format!(
                            "{canonical} agent {state} rev={} unchanged",
                            snapshot.rev
                        ))));
                    }
                    self.authorize_parent_agent_control(ctx, &relation)?;
                    let scope = ctx.scope.as_ref().expect("authorized parent scope");
                    let mut hash = Sha256::new();
                    hash.update(b"aw-jobs-close-related-agent-v1\0");
                    for part in [
                        scope.session_id.as_bytes(),
                        scope.branch_id.as_bytes(),
                        &ctx.turn_id.to_be_bytes(),
                        ctx.call_id.as_bytes(),
                        canonical.as_bytes(),
                    ] {
                        hash.update((part.len() as u64).to_be_bytes());
                        hash.update(part);
                    }
                    let request_id = format!("ac_{:x}", hash.finalize());
                    let signal = self.select_live_close(&canonical);
                    if self.store.admit_subagent_close_for_turn(
                        &self.actor,
                        &binding.session_id,
                        &binding.branch_id,
                        &request_id,
                        ctx.turn_id,
                        request.revision,
                    )? {
                        self.retire_wake_recipient(&canonical)?;
                        signal?()?;
                        self.publish_revision(&binding)?;
                    }
                    let revision = self.revision(&binding)?;
                    Ok(Some(ToolOutput::text(format!(
                        "{canonical} agent closing rev={revision} control={request_id}"
                    ))))
                }
                Target::Turn {
                    canonical,
                    binding,
                    turn,
                } => {
                    let agent_ref = Self::canonical(&binding);
                    let live = self.live_owner(&agent_ref)?;
                    let fact =
                        live.owner
                            .jobs_cancel_turn(ctx, &canonical, turn, request.revision)?;
                    self.publish_revision(&binding)?;
                    let revision = self.revision(&binding)?;
                    let state = match fact.state {
                        aw_store::ActorControlState::Applied => "cancelling",
                        aw_store::ActorControlState::Rejected => "unchanged",
                        aw_store::ActorControlState::Prepared
                        | aw_store::ActorControlState::Unknown
                        | aw_store::ActorControlState::Inspected => {
                            return Err(Error::Conflict(
                                "jobs_cancel control outcome is unresolved",
                            ))
                        }
                    };
                    Ok(Some(ToolOutput::text(format!(
                        "{canonical} turn {state} rev={revision} control={}",
                        fact.admission.request_id
                    ))))
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    mod event_delivery;
    use aw_agent_core::{
        AccountOwner, Agent, AgentOptions, BillingOwner, CredentialCustody, InvocationIdentity,
        InvocationScope, ModelCall, ModelFuture, ModelOutput, ModelReply, Provider, Tool,
        ToolEffect, ToolFuture, ToolSource, ToolSpec, Usage,
    };
    use aw_store::SessionBinding;
    use aw_store_api::SessionBackend;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    use serde_json::{json, Value};
    use std::{
        path::PathBuf,
        sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        },
    };

    struct HistoryProvider;
    impl Provider for HistoryProvider {
        fn invoke<'a>(&'a self, _: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async move {
                out.text(&"history-result-".repeat(24))?;
                Ok(ModelReply::answer(Usage {
                    input_tokens: Some(3),
                    output_tokens: Some(5),
                }))
            })
        }
    }

    fn binding() -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from("/tmp"),
            tool_root: PathBuf::from("/tmp"),
            system_prompt: "system".into(),
            profile_hint: "fixture".into(),
            model_hint: "model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    fn context(
        actor: &PrincipalId,
        binding: &AgentBindingInfo,
        authority_effect: ToolEffect,
    ) -> ToolContext {
        let owner = aw_agent_core::AgentExecutionBinding::from_trusted_host(
            Router::canonical(binding),
            binding.session_id.clone(),
            binding.branch_id.clone(),
        )
        .unwrap();
        ToolContext {
            actor: actor.clone(),
            turn_id: 1,
            call_id: "list-call".into(),
            source: ToolSource::trusted_host(),
            effect: authority_effect,
            execution_site: "local".into(),
            cancellation: aw_agent_core::CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: InvocationIdentity {
                actor: actor.clone(),
                account_id: "fixture".into(),
                account_owner: AccountOwner::User(actor.clone()),
                payer: BillingOwner::User(actor.clone()),
                credential_custody: CredentialCustody::UserDevice("fixture".into()),
                credential_version: None,
                inference_executor: "fixture".into(),
                model: "fixture".into(),
                grant_revision: 1,
            },
            scope: Some(InvocationScope {
                session_id: binding.session_id.clone(),
                branch_id: binding.branch_id.clone(),
            }),
            execution_owner: Some(owner),
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        }
    }

    #[tokio::test]
    async fn durable_source_navigation_requires_the_bound_caller_and_has_no_stream() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let (s, b) = store
            .create(&actor, "source navigation", binding())
            .unwrap();
        let agent = store.agent_binding(&actor, &s.id, &b.id).unwrap();
        let origin = Router::canonical(&agent);
        let router = Arc::new(Router::new(store.clone(), actor.clone(), 8).unwrap());
        let ctx = context(&actor, &agent, ToolEffect::Read);
        let (view, journal) = store.activate(&actor, &s.id, &b.id).unwrap();
        let journal = Arc::new(journal);
        aw_agent_core::TurnJournal::begin(
            &*journal,
            aw_agent_core::TurnStart {
                turn_id: 1,
                prompt: "issuing turn".into(),
                identity: ctx.identity.clone(),
            }
            .into(),
        )
        .await
        .unwrap();
        let job = store
            .source_job_register(
                &actor,
                &origin,
                "watch",
                &format!("{origin}/t:1"),
                &aw_control::sources::SourceCondition::Alarm {
                    at: 4_102_444_800_000,
                },
                None,
                None,
            )
            .unwrap()
            .job_ref;
        let leaf = router.source_leaf_version(&ctx, &job).unwrap();
        let relative = job.rsplit('/').next().unwrap();
        assert_eq!(router.source_leaf_version(&ctx, relative).unwrap(), leaf);
        let mut options = aw_tools_adapter::LocalToolOptions::new(
            std::env::temp_dir(),
            aw_tools_adapter::ToolMode::ReadOnly,
        );
        options.selected_tools = vec!["read".into(), "batch".into(), "jobs_list".into()];
        options.agent_jobs.replace(router.clone()).unwrap();
        let configured = aw_tools_adapter::configure_with_runtime(
            Agent::builder().model(
                Arc::new(HistoryProvider),
                AgentOptions::new("fixture", "model"),
            ),
            actor.clone(),
            &options,
        )
        .unwrap();
        let jobs = configured.job_runtime.unwrap();
        let mut live_agent = configured.builder.build().unwrap();
        live_agent
            .load_history(view.history, Some(journal.clone()))
            .unwrap();
        live_agent
            .bind_execution_owner(store.agent_execution_binding(&actor, &origin).unwrap())
            .unwrap();
        let children = jobs
            .list_finite_children_routed(&ctx, &job, Default::default())
            .await
            .unwrap();
        assert!(children.content.is_empty());
        let tree = jobs
            .list_finite_tree(&ctx, relative, Default::default())
            .await
            .unwrap();
        assert!(tree.content.is_empty());
        let cursor = aw_tools_adapter::jobs_list::JobsList {
            cursor: Some("foreign"),
            limit: Some(1),
        };
        assert!(jobs.list_finite_tree(&ctx, &job, cursor).await.is_err());
        let read = AgentJobRead {
            reference: job.clone(),
            view: None,
            filter: None,
            cursor: None,
            limit: 1,
            wait_ms: 0,
        };
        assert!(
            matches!(router.read(&ctx,read).await,Err(Error::Denied(reason)) if reason.contains("no output stream"))
        );
        let mut forged = ctx.clone();
        forged.actor = PrincipalId::new("other").unwrap();
        forged.identity.actor = forged.actor.clone();
        assert!(router.source_leaf_version(&forged, &job).is_err());
        assert!(router.get_snapshot(&forged, &job, None, 0).await.is_err());
        forged.effect = ToolEffect::Control;
        assert!(router.cancel_source(&forged, &job, None).await.is_err());
        assert_eq!(
            store
                .source_job_get(&actor, &origin, &job)
                .unwrap()
                .unwrap()
                .state,
            aw_store::SourceJobState::Waiting
        );
        let mut cancel = ctx.clone();
        cancel.effect = ToolEffect::Control;
        cancel.turn_id = 2;
        assert!(router.cancel_source(&cancel, &job, None).await.is_err());
        cancel.turn_id = 1;
        let reply = router
            .cancel_source(&cancel, &job, Some(1))
            .await
            .unwrap()
            .unwrap();
        store.agent_request_close(&actor, &origin, None).unwrap();
        let replay = router
            .cancel_source(&cancel, &job, Some(1))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(reply.content, replay.content);
        cancel.call_id = "late".into();
        assert!(router.cancel_source(&cancel, &job, None).await.is_err());
    }

    struct SubscribeTool;
    impl Tool for SubscribeTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: aw_tools_adapter::events::EVENTS_SUBSCRIBE.into(),
                description: "fixture subscription control".into(),
                parameters: json!({
                    "type":"object",
                    "properties":{},
                    "additionalProperties":false
                }),
                effect: ToolEffect::Control,
            }
        }

        fn validate(&self, arguments: &Value) -> Result<()> {
            if arguments
                .as_object()
                .is_some_and(|object| object.is_empty())
            {
                Ok(())
            } else {
                Err(Error::Denied(
                    "fixture subscription tool takes no arguments",
                ))
            }
        }

        fn execute<'a>(&'a self, _ctx: ToolContext, _arguments: &'a Value) -> ToolFuture<'a> {
            Box::pin(async {
                Err(Error::Protocol(
                    "fixture events_subscribe executor must not be called directly",
                ))
            })
        }
    }

    #[derive(Default)]
    struct CountingWake {
        calls: AtomicUsize,
    }
    impl LiveAgentWake for CountingWake {
        fn wake(&self) -> Result<()> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    async fn assert_waiting(wait: &mut AgentJobFuture<'_>) {
        tokio::select! {
            biased;
            result = wait => panic!("expected a pending revision wait: {result:?}"),
            () = std::future::ready(()) => {}
        }
    }

    #[tokio::test]
    async fn jobs_get_reserves_watcher_capacity_only_for_live_waits() {
        let actor = PrincipalId::new("internal:fixture:wait-capacity").unwrap();
        let store = SessionStore::in_memory().unwrap();
        let router = Router::new(store.clone(), actor.clone(), 64).unwrap();
        let (session, branch) = store.create(&actor, "observer", binding()).unwrap();
        let origin = store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap();
        let ctx = context(&actor, &origin, ToolEffect::Read);
        let get = |reference, revision, wait_ms| {
            router.get(
                &ctx,
                AgentJobGet {
                    reference,
                    revision,
                    wait_ms,
                },
            )
        };
        let baseline = router.revision(&origin).unwrap();
        let current = store
            .set_agent_title(&actor, &session.id, &branch.id, baseline, "changed")
            .unwrap();

        let mut held = Vec::new();
        for _ in 0..64 {
            let (s, b) = store.create(&actor, "wait target", binding()).unwrap();
            let target = store.agent_binding(&actor, &s.id, &b.id).unwrap();
            let mut wait = get(Router::canonical(&target), None, 5_000);
            assert_waiting(&mut wait).await;
            held.push(wait);
        }
        assert!(matches!(
            get(".".into(), Some(current), 5_000).await,
            Err(Error::Limit("Agent revision watcher capacity exhausted"))
        ));
        for (rev, wait_ms) in [(Some(current), 0), (Some(baseline), 5_000)] {
            let status = get(".".into(), rev, wait_ms).await.unwrap().unwrap();
            assert!(status.content.contains(&format!("rev={current}")));
        }

        // Abandon one wait without retiring its Agent. Only its slot may be reused.
        drop(held.pop().unwrap());
        let mut wait = get(".".into(), Some(current), 5_000);
        assert_waiting(&mut wait).await;
        let watchers = router.revision_watchers.lock().unwrap();
        assert_eq!(watchers.len(), 64);
        assert!(watchers.values().all(|sender| sender.receiver_count() == 1));
    }

    #[tokio::test]
    async fn jobs_get_wait_wakes_on_authoritative_agent_revision_without_polling() {
        let actor = PrincipalId::new("internal:fixture:wait-owner").unwrap();
        let store = SessionStore::in_memory().unwrap();
        let (session, branch) = store.create(&actor, "wait Agent", binding()).unwrap();
        let binding_info = store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap();
        let router = Router::new(store.clone(), actor.clone(), 8).unwrap();

        let baseline = store
            .agent_public_revision(&actor, &session.id, &branch.id)
            .unwrap();
        let wait_ctx = context(&actor, &binding_info, ToolEffect::Read);
        let mut waiter = router.get(
            &wait_ctx,
            AgentJobGet {
                reference: ".".into(),
                revision: Some(baseline),
                wait_ms: 5_000,
            },
        );
        assert_waiting(&mut waiter).await;

        let (other, sibling) = store.create(&actor, "unrelated", binding()).unwrap();
        let rev = store
            .agent_public_revision(&actor, &other.id, &sibling.id)
            .unwrap();
        store
            .set_agent_title(&actor, &other.id, &sibling.id, rev, "other change")
            .unwrap();
        assert_waiting(&mut waiter).await;
        store
            .set_agent_title(
                &actor,
                &session.id,
                &branch.id,
                baseline,
                "wait Agent changed",
            )
            .unwrap();
        // The Store commit alone must wake a router wait.
        let current = store
            .agent_public_revision(&actor, &session.id, &branch.id)
            .unwrap();
        assert!(current > baseline);
        let observed = tokio::time::timeout(Duration::from_secs(1), waiter)
            .await
            .expect("revision signal must wake jobs_get without polling")
            .unwrap()
            .unwrap();
        assert!(observed.content.contains(&format!("rev={current}")));
    }

    #[test]
    fn fulfilled_subscription_restarts_with_one_queue_input_and_its_original_grant() {
        use aw_control::events::{
            EventPattern, EventSubject, PublishEventRequest, SubscribeEventsRequest,
        };
        let actor = PrincipalId::new("local").unwrap();
        let dir = std::env::temp_dir().join(format!("aw-durable-input-{}", std::process::id()));
        aw_platform::ensure_private_dir(&dir).unwrap();
        let store = SessionStore::open(&dir).unwrap();
        let (source_s, source_b) = store.create(&actor, "source", binding()).unwrap();
        let source = Router::canonical(
            &store
                .agent_binding(&actor, &source_s.id, &source_b.id)
                .unwrap(),
        );
        let (s, b) = store.create(&actor, "recipient", binding()).unwrap();
        let recipient = Router::canonical(&store.agent_binding(&actor, &s.id, &b.id).unwrap());
        let (view, journal) = store.activate(&actor, &s.id, &b.id).unwrap();
        let mut agent = Agent::builder()
            .model(
                Arc::new(HistoryProvider),
                AgentOptions::new("fixture", "model"),
            )
            .build()
            .unwrap();
        agent
            .load_history(view.history, Some(Arc::new(journal)))
            .unwrap();
        agent
            .bind_execution_owner(store.agent_execution_binding(&actor, &recipient).unwrap())
            .unwrap();
        agent.register_host_tool(Arc::new(SubscribeTool)).unwrap();
        agent
            .permit_registered_host_tool(actor.clone(), aw_tools_adapter::events::EVENTS_SUBSCRIBE)
            .unwrap();
        let service =
            actor_owner::Service::attach_for_agent(store.clone(), &s.id, &b.id, &agent).unwrap();
        let wake = Arc::new(CountingWake::default());
        let attach = || {
            let router = Router::new(store.clone(), actor.clone(), 8).unwrap();
            router
                .register_live_owner_with_wake(
                    &recipient,
                    service.clone(),
                    Some(wake.clone()),
                    agent.tool_binding_authority(),
                )
                .unwrap();
            router
        };
        let router = attach();
        let subject = EventSubject::from_resource_ref(&source, "#ready").unwrap();
        let req = SubscribeEventsRequest {
            recipient_ref: aw_control::AgentRef::new(&recipient).unwrap(),
            subject: EventPattern::parse_absolute(subject.as_str()).unwrap(),
            enabled: true,
            once: true,
        };
        let select = || router.select_event_wake(&actor, &recipient);
        let mut selected = select().unwrap().expect("missing automatic recipient");
        let grant = selected.admission.authority_ref.clone();
        let routed = |key, wake| {
            store.host_events_subscribe_routed(&actor, recipient.as_str().into(), key, &req, || {
                Ok(wake)
            })
        };
        assert!(store.agent_job_wake_admission(&grant).unwrap().is_none());
        // A late rejection rolls back the new rule, automatic grant and key.
        selected.admission.membership_epoch += 1;
        assert!(matches!(
            routed("first", Some(selected)),
            Err(Error::Denied(_))
        ));
        assert!(store.agent_job_wake_admission(&grant).unwrap().is_none());
        assert!(store
            .events_subscriptions_list(&actor, &recipient, None, 8)
            .unwrap()
            .is_empty());
        assert!(routed("first", select().unwrap()).unwrap().changed);
        assert!(store.agent_job_wake_admission(&grant).unwrap().is_some());
        let mut selected = select().unwrap().expect("missing automatic recipient");
        // An active no-op must not replace the original wake grant.
        selected.admission.authority_ref = "jwa_not_installed".into();
        assert!(!routed("unchanged", Some(selected)).unwrap().changed);
        assert!(store.agent_job_wake_admission(&grant).unwrap().is_some());
        assert!(store
            .agent_job_wake_admission("jwa_not_installed")
            .unwrap()
            .is_none());
        drop(router);
        for key in ["ready-1", "ready-2"] {
            store
                .host_events_publish(
                    &actor,
                    &source,
                    key,
                    &PublishEventRequest {
                        subject: subject.clone(),
                    },
                )
                .unwrap();
        }
        let rule = store
            .event_wake_rules(&actor, &recipient, None, 8)
            .unwrap()
            .remove(0);
        let accepted = store
            .deliver_event_wake_window(&rule, 32, service.bound_peer_scope().4)
            .unwrap();
        assert_eq!(accepted.accepted, 1);
        // A native delivery ID and sender do not authorize translated bytes.
        assert!(matches!(
            service.admit_ready_event_input(&aw_store::EventReadyInput {
                delivery_id: accepted.ready_inputs[0].clone(),
                source_ref: source.clone(),
                payload: format!("job event source={source} rev=1"),
            }),
            Err(Error::Denied(
                "Queue projection differs from original EventInput"
            ))
        ));
        assert!(store.actor_queue_list(&actor, &s.id).unwrap().is_empty());
        let restarted = attach();
        let select_restarted = || restarted.select_event_wake(&actor, &recipient);
        assert!(
            store
                .host_events_subscribe_routed(
                    &actor,
                    recipient.as_str().into(),
                    "rearm",
                    &req,
                    select_restarted
                )
                .unwrap()
                .changed
        );
        restarted
            .reconcile_model_event_subscriptions(
                &recipient,
                &restarted.live_owner(&recipient).unwrap(),
                true,
            )
            .unwrap();
        assert!(wake.calls.load(Ordering::SeqCst) > 0);
        restarted.notify_event_subscribers();
        let queued = store.actor_queue_list(&actor, &s.id).unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].request.request_id, accepted.ready_inputs[0]);

        // One full 32-candidate scan yields only one Input: self-delivery
        // is suppressed. Its partial recovery page must not signal again
        // while scanning the final candidate of this same wake.
        let repeating = SubscribeEventsRequest {
            subject: EventPattern::parse_absolute("d:*.i:*.p:*.a:*.e:#partial").unwrap(),
            once: false,
            ..req
        };
        store
            .host_events_subscribe_routed(
                &actor,
                recipient.as_str().into(),
                "repeat",
                &repeating,
                select_restarted,
            )
            .unwrap();
        store
            .events_publish(&actor, &source, "#partial", None)
            .unwrap();
        for _ in 0..31 {
            store
                .events_publish(&actor, &recipient, "#partial", None)
                .unwrap();
        }
        store
            .events_publish(&actor, &source, "#partial", None)
            .unwrap();
        for _ in 0..2 {
            let before = wake.calls.load(Ordering::SeqCst);
            restarted.reconcile_recipient_events(&recipient).unwrap();
            // A later reconciliation may retry all three Pending signals:
            // the original fulfilled one-shot and two ordinary Inputs.
            assert_eq!(wake.calls.load(Ordering::SeqCst) - before, 3);
            assert_eq!(store.actor_queue_list(&actor, &s.id).unwrap().len(), 3);
        }
        drop(restarted);
        drop(service);
        drop(agent);
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn group_membership_change_fences_wake_and_history_without_agent_rev_fanout() {
        use aw_tools::job_event::{
            EventRule, EventRuleSet, JobEventKind, JobWakeMode, SourceEventBook,
        };

        let alice = PrincipalId::new("internal:fixture:e9-alice").unwrap();
        let bob = PrincipalId::new("internal:fixture:e9-bob").unwrap();
        let store = SessionStore::in_memory().unwrap();
        let (session, branch) = store.create(&alice, "E9 shared Agent", binding()).unwrap();
        let domain = store.default_domain(&alice).unwrap();
        let group = store
            .create_principal_group(
                &alice,
                Some(&domain.id),
                "E9 reviewers",
                std::slice::from_ref(&bob),
            )
            .unwrap();
        let initial_rev = store
            .agent_public_revision(&alice, &session.id, &branch.id)
            .unwrap();
        let group_grant_rev = store
            .set_agent_group_collaboration_access(
                &alice,
                &session.id,
                &branch.id,
                &group.principal_handle,
                aw_store::SessionParticipationPermissions {
                    view: true,
                    control: true,
                    ..Default::default()
                },
                initial_rev,
            )
            .unwrap();
        assert!(group_grant_rev > initial_rev);
        let (view, handle) = store.activate(&alice, &session.id, &branch.id).unwrap();
        let mut agent = Agent::builder()
            .model(
                Arc::new(HistoryProvider),
                AgentOptions::new("fixture", "model"),
            )
            .account(
                aw_agent_core::AccountDescriptor::personal(
                    "fixture",
                    alice.clone(),
                    "local",
                    ["model".into()],
                ),
                alice.clone(),
                "local",
            )
            .build()
            .unwrap();
        agent
            .load_history(view.history, Some(Arc::new(handle)))
            .unwrap();
        let binding_info = store
            .agent_binding(&alice, &session.id, &branch.id)
            .unwrap();
        agent
            .bind_execution_owner(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    Router::canonical(&binding_info),
                    binding_info.session_id.clone(),
                    binding_info.branch_id.clone(),
                )
                .unwrap(),
            )
            .unwrap();
        agent
            .prompt("first private-ish prompt")
            .await
            .unwrap()
            .into_record();
        agent
            .prompt("second public prompt")
            .await
            .unwrap()
            .into_record();

        agent.register_host_tool(Arc::new(SubscribeTool)).unwrap();
        agent
            .permit_registered_host_tool(bob.clone(), aw_tools_adapter::events::EVENTS_SUBSCRIBE)
            .unwrap();

        let owner = crate::actor_owner::Service::attach_for_agent(
            store.clone(),
            &session.id,
            &branch.id,
            &agent,
        )
        .unwrap();
        let wake = Arc::new(CountingWake::default());
        let wake_authority = agent.tool_binding_authority();
        let router = Router::new(store.clone(), alice.clone(), 8).unwrap();
        router
            .register_live_owner_with_wake(
                &Router::canonical(&binding_info),
                owner.clone(),
                Some(wake.clone()),
                wake_authority.clone(),
            )
            .unwrap();

        let read_ctx = context(&bob, &binding_info, ToolEffect::Read);
        let filter = json!({"messages":true});
        let first_page = router
            .read(
                &read_ctx,
                AgentJobRead {
                    reference: ".".into(),
                    view: None,
                    filter: Some(filter.clone()),
                    cursor: None,
                    limit: 1,
                    wait_ms: 0,
                },
            )
            .await
            .unwrap()
            .unwrap();
        let cursor = first_page
            .content
            .lines()
            .find_map(|line| line.strip_prefix("more cursor="))
            .expect("shared transcript page must expose an opaque continuation")
            .to_owned();

        let subscribe_ctx = context(&bob, &binding_info, ToolEffect::Control);
        let recipient = router
            .wake_recipient(&subscribe_ctx)
            .unwrap()
            .expect("shared participant has explicit bounded wake authority");
        assert_eq!(recipient.canonical_ref, Router::canonical(&binding_info));

        let restarted = Router::new(store.clone(), alice.clone(), 8).unwrap();
        restarted
            .register_live_owner_with_wake(
                &Router::canonical(&binding_info),
                owner,
                Some(wake.clone()),
                wake_authority,
            )
            .unwrap();
        restarted
            .revalidate_wake_recipient(&subscribe_ctx, &recipient)
            .expect("fresh Router must recover and revalidate durable wake admission");

        let mut source = SourceEventBook::default();
        let rules =
            EventRuleSet::new([EventRule::new(JobEventKind::Result, JobWakeMode::Queue)]).unwrap();
        let update = source
            .replace(&recipient.canonical_ref, &recipient.authority_ref, rules)
            .unwrap();
        let delivery = source
            .commit(
                "/d:0/i:0/p:0/a:source/t:1/j:factual",
                &[JobEventKind::Result],
            )
            .unwrap()
            .into_iter()
            .next()
            .expect("source event must be factually committed");
        assert_eq!(delivery.event_rev, 1);
        assert_eq!(delivery.subscription_generation, update.generation);

        let agent_rev_before_membership = store
            .agent_public_revision(&alice, &session.id, &branch.id)
            .unwrap();
        // The versioned reader and the native revision reader both depend
        // on Bob's group. Neither may borrow Alice's Queue disclosure.
        let reader = router.for_actor(bob.clone());
        let root = binding().tool_root;
        let preflight = || reader.hold_native_tool_layout(&read_ctx, &root);
        drop(preflight().unwrap());
        let status = reader
            .get_snapshot(&read_ctx, ".", None, 0)
            .await
            .unwrap()
            .unwrap();
        let status: serde_json::Value = serde_json::from_str(&status.content).unwrap();
        let version = status["version"].as_str().unwrap();
        let mut visible = reader.get_snapshot(&read_ctx, ".", Some(version), 5_000);
        assert_waiting(&mut visible).await;
        let get = |wait_ms| {
            reader.get(
                &read_ctx,
                AgentJobGet {
                    reference: ".".into(),
                    revision: Some(agent_rev_before_membership),
                    wait_ms,
                },
            )
        };
        let row = get(0).await.unwrap().unwrap();
        assert_eq!(
            row.content,
            format!(
                "{} agent open rev={agent_rev_before_membership}",
                binding_info.canonical_ref()
            )
        );
        let mut revision = get(5_000);
        assert_waiting(&mut revision).await;

        let removed = store
            .edit_principal_group(
                &alice,
                Some(&domain.id),
                &group.principal_handle,
                None,
                Some(&[]),
                group.rev,
            )
            .unwrap();
        assert_eq!(removed.rev, group.rev + 1);
        assert!(matches!(preflight(), Err(Error::Denied(_))));
        for pending in [visible, revision] {
            let observed = tokio::time::timeout(Duration::from_secs(1), pending)
                .await
                .expect("group revocation must wake the pending Job read");
            assert!(matches!(observed, Err(Error::Denied(_))), "{observed:?}");
        }
        assert_eq!(
            store
                .agent_public_revision(&alice, &session.id, &branch.id)
                .unwrap(),
            agent_rev_before_membership,
            "group membership change cannot fan out Agent revision"
        );

        assert!(
            router.admit_event(delivery.clone()).await.is_err(),
            "revoked participant cannot admit future wake Input"
        );
        assert_eq!(wake.calls.load(Ordering::SeqCst), 0);
        assert!(
            store
                .actor_queue_list(&alice, &session.id)
                .unwrap()
                .is_empty(),
            "receiver rejection must happen before queue custody"
        );
        assert!(
            router
                .read(
                    &read_ctx,
                    AgentJobRead {
                        reference: ".".into(),
                        view: None,
                        filter: Some(filter.clone()),
                        cursor: Some(cursor.clone()),
                        limit: 1,
                        wait_ms: 0,
                    },
                )
                .await
                .is_err(),
            "revoked participant cannot disclose transcript history"
        );

        let readded = store
            .edit_principal_group(
                &alice,
                Some(&domain.id),
                &group.principal_handle,
                None,
                Some(std::slice::from_ref(&bob)),
                removed.rev,
            )
            .unwrap();
        assert_eq!(readded.rev, removed.rev + 1);
        assert_eq!(
            store
                .agent_public_revision(&alice, &session.id, &branch.id)
                .unwrap(),
            agent_rev_before_membership,
            "group re-add cannot manufacture an Agent revision"
        );
        assert!(
            router.admit_event(delivery.clone()).await.is_err(),
            "group re-add must not revive an old wake admission generation"
        );
        assert!(
            router
                .read(
                    &read_ctx,
                    AgentJobRead {
                        reference: ".".into(),
                        view: None,
                        filter: Some(filter),
                        cursor: Some(cursor),
                        limit: 1,
                        wait_ms: 0,
                    },
                )
                .await
                .is_err(),
            "group re-add must not revive a pre-removal transcript cursor"
        );
        assert_eq!(
            delivery.event_rev, 1,
            "receiver revocation must never rewrite the factual source event"
        );
        assert_eq!(
            source.generation_for(&recipient.canonical_ref),
            Some(update.generation),
            "source-owned subscription record remains factual even when delivery is denied"
        );
    }

    #[test]
    fn stdio_clock_settles_while_the_callers_runtime_is_parked() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let (s, b) = store.create(&actor, "stdio clock", binding()).unwrap();
        let origin = Router::canonical(&store.agent_binding(&actor, &s.id, &b.id).unwrap());
        let router = Router::new(store.clone(), actor.clone(), 8).unwrap();
        let mut agent = Agent::builder()
            .model(
                Arc::new(HistoryProvider),
                AgentOptions::new("fixture", "model"),
            )
            .build()
            .unwrap();
        let (view, journal) = store.activate(&actor, &s.id, &b.id).unwrap();
        let journal = Arc::new(journal);
        agent
            .load_history(view.history, Some(journal.clone()))
            .unwrap();
        agent
            .bind_execution_owner(store.agent_execution_binding(&actor, &origin).unwrap())
            .unwrap();
        let owner =
            actor_owner::Service::attach_for_agent(store.clone(), &s.id, &b.id, &agent).unwrap();
        let setup = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        setup
            .block_on(aw_agent_core::TurnJournal::begin(
                &*journal,
                aw_agent_core::TurnStart {
                    turn_id: 1,
                    prompt: "issuing turn".into(),
                    identity: agent.default_identity().unwrap(),
                }
                .into(),
            ))
            .unwrap();
        drop(setup);
        let attach = || {
            router
                .register_live_owner(&origin, owner.clone(), agent.tool_binding_authority())
                .unwrap();
            assert!(!router.clock_available(&actor, &origin));
            router.attach_stdio_clock(&origin, &owner).unwrap();
            assert!(router.clock_available(&actor, &origin));
        };
        attach();
        let parent = format!("{origin}/t:1");
        let state = |reference: &str| {
            store
                .source_job_get(&actor, &origin, reference)
                .unwrap()
                .unwrap()
                .state
        };
        let wait = |reference: &str| {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while state(reference) == aw_store::SourceJobState::Waiting {
                assert!(
                    std::time::Instant::now() < deadline,
                    "parked stdio clock did not settle its Job"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(state(reference), aw_store::SourceJobState::Completed);
        };
        let context = aw_host::CallContext::from_trusted_host(
            &actor,
            &origin,
            origin.rsplit_once("/a:").unwrap().0,
        )
        .unwrap()
        .with_agent_state_writer_epoch(owner.bound_peer_scope().4);
        let register = |context, key, at| {
            router.register_source(
                &store,
                context,
                key,
                &parent,
                &aw_store::SourceCondition::Alarm { at },
                false,
            )
        };
        let stale = context.with_agent_state_writer_epoch(owner.bound_peer_scope().4 + 1);
        assert!(matches!(
            register(stale, "stdio-timer", 0),
            Err(Error::Conflict(_))
        ));
        assert!(store
            .host_operation_get(&actor, &origin, "stdio-timer")
            .unwrap()
            .is_none());
        let receipt = register(context, "stdio-timer", 0).unwrap();
        wait(&receipt.job_ref);
        let later = register(context, "future", 4_000_000_000_000).unwrap();
        let target = aw_control::SourceJobRef::new(&later.job_ref).unwrap();
        let stop = aw_control::OperationKey::new("stop-future").unwrap();
        assert!(matches!(
            router.cancel_clock(&store, stale, &stop, &target, Some(1)),
            Err(Error::Conflict(_))
        ));
        router.clear_live_owner_if(&origin, &owner).unwrap();
        assert!(!router.clock_available(&actor, &origin));
        assert!(router
            .cancel_clock(&store, context, &stop, &target, Some(1))
            .is_err());
        assert!(store
            .host_operation_get(&actor, &origin, stop.as_str())
            .unwrap()
            .is_none());
        // Simulate a previously accepted alarm found overdue at the next attachment.
        let pending = store
            .source_job_register(
                &actor,
                &origin,
                "overdue",
                &parent,
                &aw_store::SourceCondition::Alarm { at: 0 },
                None,
                None,
            )
            .unwrap();
        assert_eq!(state(&pending.job_ref), aw_store::SourceJobState::Waiting);
        attach();
        assert_eq!(
            router
                .cancel_clock(&store, context, &stop, &target, Some(1))
                .unwrap()
                .state,
            aw_control::ControlState::Applied
        );
        assert_eq!(state(&later.job_ref), aw_store::SourceJobState::Cancelled);
        wait(&pending.job_ref);
        let waiting = register(context, "on-close", 4_000_000_000_000).unwrap();
        store.agent_request_close(&actor, &origin, None).unwrap();
        assert_eq!(state(&waiting.job_ref), aw_store::SourceJobState::Cancelled);
        assert_eq!(
            register(context, "on-close", 4_000_000_000_000).unwrap(),
            waiting
        );
        assert!(store.source_clock_delay(&actor, &origin).unwrap().is_none());
        assert!(tokio::runtime::Handle::try_current().is_err());
        router.clear_live_owner_if(&origin, &owner).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn file_source_watches_real_changes_and_rearms_on_attachment() {
        use aw_control::sources::{FileCondition, FileWatch};
        let base = crate::test_support::temp_dir("scoped-file-watch");
        let dir = base.join("files");
        std::fs::create_dir(&dir).unwrap();
        let store = SessionStore::open(&base.join("state")).unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let layout = SessionBinding {
            working_directory: dir.clone(),
            tool_root: dir.clone(),
            ..binding()
        };
        let (s, b) = store.create(&actor, "fs source", layout.clone()).unwrap();
        let origin = Router::canonical(&store.agent_binding(&actor, &s.id, &b.id).unwrap());
        let router = Arc::new(Router::new(store.clone(), actor.clone(), 8).unwrap());
        let (view, journal) = store.activate(&actor, &s.id, &b.id).unwrap();
        let journal = Arc::new(journal);
        let configure = |root: &std::path::Path| {
            let mut opts =
                aw_tools_adapter::LocalToolOptions::new(root, aw_tools_adapter::ToolMode::ReadOnly);
            opts.selected_tools = vec!["read".into()];
            opts.durable_jobs = true;
            opts.agent_jobs.replace(router.clone()).unwrap();
            let cfg = aw_tools_adapter::configure_with_runtime(
                Agent::builder().model(
                    Arc::new(HistoryProvider),
                    AgentOptions::new("fixture", "model"),
                ),
                actor.clone(),
                &opts,
            )
            .unwrap();
            let mut agent = cfg.builder.build().unwrap();
            agent
                .load_history(view.history.clone(), Some(journal.clone()))
                .unwrap();
            agent
                .bind_execution_owner(store.agent_execution_binding(&actor, &origin).unwrap())
                .unwrap();
            let service =
                actor_owner::Service::attach_for_agent(store.clone(), &s.id, &b.id, &agent)
                    .unwrap();
            (agent, cfg.job_runtime.unwrap(), service)
        };
        let other = base.join("other");
        std::fs::create_dir(&other).unwrap();
        let (other_agent, other_jobs, other_service) = configure(&other);
        let (agent, jobs, service) = configure(&dir);
        assert!(tokio::runtime::Handle::try_current().is_err());
        let attach_jobs =
            |agent: &Agent, jobs: &Arc<JobRuntime>, service: &actor_owner::Service| {
                router
                    .register_live_owner_with_jobs(
                        &origin,
                        service.clone(),
                        None,
                        agent.tool_binding_authority(),
                        Some(jobs),
                    )
                    .unwrap()
            };
        let attach = || attach_jobs(&agent, &jobs, &service);
        attach();
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(aw_agent_core::TurnJournal::begin(
                &*journal,
                aw_agent_core::TurnStart {
                    turn_id: 1,
                    prompt: "issuing turn".into(),
                    identity: agent.default_identity().unwrap(),
                }
                .into(),
            ))
            .unwrap();
        assert!(router.file_watch_available(&actor, &origin));
        let parent = format!("{origin}/t:1");
        let path = "nested/status.txt";
        let register = |key, condition| {
            router
                .register_file_watch(
                    &actor,
                    &origin,
                    key,
                    &parent,
                    &FileWatch {
                        path: path.into(),
                        until: condition,
                    },
                    None,
                )
                .unwrap()
                .job_ref
        };
        let finished = |job: String| {
            let until = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                let current = store
                    .source_job_get(&actor, &origin, &job)
                    .unwrap()
                    .unwrap();
                if current.state == aw_store::SourceJobState::Completed {
                    break;
                }
                assert!(
                    std::time::Instant::now() < until,
                    "file change did not settle {job}"
                );
                std::thread::sleep(Duration::from_millis(15));
            }
        };
        let appeared = register("appears", FileCondition::Present);
        let subject =
            aw_control::events::EventSubject::from_resource_ref(&appeared, "settled").unwrap();
        let page = |after| {
            let aw_store::EventReadOutcome::Page(page) = store
                .events_read_page(&actor, subject.as_str(), after, 1)
                .unwrap()
            else {
                panic!("expected the issuing Agent's file Job Event page");
            };
            page
        };
        let before = page(aw_store::EventReadAfter::Now).next;
        std::thread::sleep(Duration::from_millis(25));
        std::fs::create_dir_all(dir.join("nested")).unwrap();
        std::fs::write(dir.join(path), "one").unwrap();
        finished(appeared);
        let settled = page(aw_store::EventReadAfter::Checkpoint(before.clone()));
        assert_eq!(settled.events.len(), 1);
        assert_eq!(settled.events[0].subject, subject.as_str());
        assert_eq!(
            page(aw_store::EventReadAfter::Checkpoint(before)).events,
            settled.events
        );
        finished(register("already-present", FileCondition::Present));
        let changed = register(
            "differs",
            FileCondition::DiffersFrom(format!("{:x}", Sha256::digest(b"one")).try_into().unwrap()),
        );
        std::thread::sleep(Duration::from_millis(25));
        std::fs::write(dir.join(path), "two").unwrap();
        finished(changed);
        let removed = register("absent", FileCondition::Absent);
        router.clear_live_owner(&origin).unwrap();
        std::fs::remove_file(dir.join(path)).unwrap();
        attach_jobs(&other_agent, &other_jobs, &other_service);
        assert!(!router.file_watch_available(&actor, &origin));
        assert!(matches!(
            router.register_file_watch(
                &actor,
                &origin,
                "wrong-root",
                &parent,
                &FileWatch {
                    path: path.into(),
                    until: FileCondition::Absent
                },
                None,
            ),
            Err(Error::Denied(
                "native Tool root differs from its Store layout"
            ))
        ));
        assert!(store
            .host_operation_get(&actor, &origin, "wrong-root")
            .unwrap()
            .is_none());
        assert_eq!(
            store
                .source_job_get(&actor, &origin, &removed)
                .unwrap()
                .unwrap()
                .state,
            aw_store::SourceJobState::Waiting
        );
        attach();
        finished(removed);
        // The issuing Turn must exist before the predicate inspects a directory.
        assert!(matches!(
            router.register_file_watch(
                &actor,
                &origin,
                "missing-turn",
                &format!("{origin}/t:2"),
                &FileWatch {
                    path: "nested".into(),
                    until: FileCondition::Present
                },
                None,
            ),
            Err(Error::Denied("source parent Turn is unavailable"))
        ));
        let rejected = FileWatch {
            path: "../outside".into(),
            until: FileCondition::Present,
        };
        assert!(router
            .register_file_watch(&actor, &origin, "outside", &parent, &rejected, None)
            .is_err());
        let model_context = context(
            &actor,
            &store.agent_binding(&actor, &s.id, &b.id).unwrap(),
            ToolEffect::Control,
        );
        let alias = store
            .sandbox_create_fresh(&actor, origin.rsplit_once("/a:").unwrap().0, &layout)
            .unwrap();
        super::file_change_tests::exercise(
            &dir,
            model_context,
            &store,
            &router,
            &alias.canonical_ref,
            attach,
        );
        router.clear_live_owner(&origin).unwrap();
        std::fs::remove_dir_all(base).unwrap();
    }

    #[tokio::test]
    async fn finite_route_requires_exact_store_service_tools_and_registration() {
        use aw_host::service::execution::FiniteJobsRuntime as _;
        let actor = PrincipalId::new("local").unwrap();
        let store = SessionStore::in_memory().unwrap();
        let (caller, caller_branch) = store.create(&actor, "caller", binding()).unwrap();
        let caller = store
            .agent_binding(&actor, &caller.id, &caller_branch.id)
            .unwrap();
        let ctx = context(&actor, &caller, ToolEffect::Read);
        let (session, branch) = store.create(&actor, "target", binding()).unwrap();
        let target = Router::canonical(
            &store
                .agent_binding(&actor, &session.id, &branch.id)
                .unwrap(),
        );
        let router = Arc::new(Router::new(store.clone(), actor.clone(), 8).unwrap());
        let mut tools = aw_tools_adapter::LocalToolOptions::new(
            std::env::temp_dir(),
            aw_tools_adapter::ToolMode::ReadOnly,
        );
        tools.selected_tools = vec!["read".into(), "batch".into()];
        tools.agent_jobs.replace(router.clone()).unwrap();
        let configure = || {
            aw_tools_adapter::configure_with_runtime(
                Agent::builder().model(
                    Arc::new(HistoryProvider),
                    AgentOptions::new("fixture", "model"),
                ),
                actor.clone(),
                &tools,
            )
            .unwrap()
        };
        let configured = configure();
        let jobs = configured.job_runtime.unwrap();
        let mut agent = configured.builder.build().unwrap();
        let (view, journal) = store.activate(&actor, &session.id, &branch.id).unwrap();
        agent
            .load_history(view.history, Some(Arc::new(journal)))
            .unwrap();
        agent
            .bind_execution_owner(store.agent_execution_binding(&actor, &target).unwrap())
            .unwrap();
        let owner = || {
            actor_owner::Service::attach_for_agent(store.clone(), &session.id, &branch.id, &agent)
                .unwrap()
        };
        let original = owner();
        let other_service = owner(); // same Store/session/branch, different live Actor
        let authority = agent.tool_binding_authority();
        let wake = Arc::new(CountingWake::default());
        let capture = || router.foreign_list_host(&ctx, &target);
        let origin = aw_control::AgentRef::new(Router::canonical(&caller)).unwrap();
        let attached =
            aw_host::CallContext::from_trusted_host(&actor, origin.as_str(), origin.project_ref())
                .unwrap();
        let target_ref = aw_control::AgentRef::new(target.clone()).unwrap();
        let bound = aw_host::CallContext::from_trusted_host(
            &actor,
            target_ref.as_str(),
            target_ref.project_ref(),
        )
        .unwrap();
        router
            .register_live_owner_with_wake(
                &target,
                original.clone(),
                Some(wake.clone()),
                authority.clone(),
            )
            .unwrap();
        assert!(
            capture().is_err(),
            "bare live owner cannot expose even an empty page"
        );
        assert!(!router.supports_finite_list(&store, attached));
        assert!(!router.supports_turn_timeline(&store, attached));
        assert!(router.supports_turn_timeline(&store, bound));
        assert!(router
            .attach_finite_list_host(&target, &other_service, &jobs)
            .is_err());
        let independent = configure();
        let other_tools = independent.builder.tool_binding_authority();
        let other_jobs = independent.job_runtime.unwrap();
        aw_agent_core::InvocationScopeLifecycle::replace_scope(
            other_jobs.as_ref(),
            None,
            Some(&InvocationScope {
                session_id: session.id.clone(),
                branch_id: branch.id.clone(),
            }),
        )
        .unwrap();
        assert!(router
            .attach_finite_list_host(&target, &original, &other_jobs)
            .is_err());
        assert!(capture().is_err());
        router
            .attach_finite_list_host(&target, &original, &jobs)
            .unwrap();
        let first = capture().unwrap();
        let retained_first = first.clone();
        assert!(router.supports_finite_list(&store, attached));
        let outsider = PrincipalId::new("outside").unwrap();
        let (s, b) = store
            .create(&outsider, "separate origin", binding())
            .unwrap();
        let separate = aw_control::AgentRef::new(Router::canonical(
            &store.agent_binding(&outsider, &s.id, &b.id).unwrap(),
        ))
        .unwrap();
        let private = aw_host::CallContext::from_trusted_host(
            &outsider,
            separate.as_str(),
            separate.project_ref(),
        )
        .unwrap();
        assert!(!router
            .for_actor(outsider.clone())
            .supports_finite_list(&store, private));
        // An authorized empty Turn timeline is still a disclosure. Pin the
        // caller writer and this registration across the two Store reads.
        let timeline = |writer| {
            router.prepare_turn_list(
                &ctx,
                Some(&first),
                AgentJobListRequest {
                    cursor: None,
                    limit: 1,
                    authority_fingerprint: [8; 32],
                },
                Some(writer),
            )
        };
        let writer = original.bound_peer_scope().4; // same workspace, same writer
        assert!(timeline(writer + 1).is_err());
        let empty = timeline(writer).unwrap();
        assert_eq!(empty.row_count(), 0);
        assert!(!empty.has_more());
        empty
            .finish(&ctx, aw_store::TurnPageDecision::Full)
            .unwrap();
        let stale_empty = timeline(writer).unwrap();
        router
            .attach_finite_list_host(&target, &original, &jobs)
            .unwrap();
        assert_eq!(capture().unwrap().id(), first.id());
        assert!(!router
            .register_live_owner_with_wake_if_absent(
                &target,
                other_service.clone(),
                None,
                authority.clone()
            )
            .unwrap());
        assert!(!router.clear_live_owner_if(&target, &other_service).unwrap());
        assert!(router
            .attach_finite_list_host(&target, &other_service, &jobs)
            .is_err());
        // A failed replacement cannot drop the existing registration or briefly
        // install the independent registry's runtime at these coordinates.
        assert!(router
            .register_live_owner_with_jobs(
                &target,
                other_service.clone(),
                None,
                authority.clone(),
                Some(&other_jobs)
            )
            .is_err());
        assert!(router
            .register_live_owner_with_jobs(
                &target,
                original.clone(),
                None,
                other_tools,
                Some(&other_jobs)
            )
            .is_err());
        assert_eq!(capture().unwrap().id(), first.id());
        for invalid in [
            ".",
            "a:target",
            &Router::canonical(&caller),
            &format!("{target}/t:1"),
        ] {
            assert!(router
                .register_live_owner(invalid, original.clone(), authority.clone())
                .is_err());
        }
        let other_store =
            Router::new(SessionStore::in_memory().unwrap(), actor.clone(), 8).unwrap();
        assert!(other_store
            .register_live_owner(&target, original.clone(), authority.clone())
            .is_err());
        assert!(router
            .foreign_list_host(
                &context(&actor, &caller, ToolEffect::Read),
                &Router::canonical(&caller)
            )
            .is_err());
        let mut unjournaled = ctx.clone();
        unjournaled.scope = None;
        assert!(router.foreign_list_host(&unjournaled, &target).is_err());
        assert!(router
            .check_foreign_list_host(&unjournaled, &first)
            .is_err());
        let mut impostor = ctx.clone();
        impostor.execution_owner = Some(
            AgentExecutionBinding::from_trusted_host(
                Router::canonical(&caller),
                session.id.clone(),
                branch.id.clone(),
            )
            .unwrap(),
        );
        impostor.scope = Some(InvocationScope {
            session_id: session.id.clone(),
            branch_id: branch.id.clone(),
        });
        assert!(router.foreign_list_host(&impostor, &target).is_err());
        retained_first.check().unwrap(); // rejected mutations did not retire the handle
        let install_same = || {
            router
                .register_live_owner_with_jobs(
                    &target,
                    original.clone(),
                    None,
                    authority.clone(),
                    Some(&jobs),
                )
                .unwrap();
        };
        install_same();
        let second = capture().unwrap();
        assert!(stale_empty
            .finish(&ctx, aw_store::TurnPageDecision::Full)
            .is_err());
        let retained_second = second.clone();
        assert_ne!(first.id(), second.id());
        assert!(router.check_foreign_list_host(&ctx, &first).is_err());
        assert!(matches!(retained_first.check(), Err(Error::Denied(_))));
        retained_second.check().unwrap();
        agent
            .revoke_registered_source_tools(
                &actor,
                agent.registered_tool_names(),
                &ToolSource::trusted_host(),
            )
            .unwrap();
        for prompt in ["one", "two"] {
            agent.prompt(prompt).await.unwrap().into_record();
        }
        let list = |cursor| {
            let mut request = aw_control::ListTurnsRequest::new(target_ref.clone(), 1);
            request.cursor = cursor;
            router.list_agent_turns(
                &store,
                bound,
                &request,
                &aw_agent_core::CancellationToken::new(),
            )
        };
        let cursor = list(None).unwrap().next_cursor.unwrap();
        assert_eq!(list(Some(cursor.clone())).unwrap().turns[0].turn_id(), 1);
        assert!(router.clear_live_owner_if(&target, &original).unwrap());
        assert!(matches!(retained_second.check(), Err(Error::Denied(_))));
        assert!(router.check_foreign_list_host(&ctx, &second).is_err());
        assert!(capture().is_err());
        install_same();
        assert!(list(Some(cursor)).is_err());
        assert_eq!(list(None).unwrap().turns[0].turn_id(), 2);
        capture().unwrap().check().unwrap();
        for retired in [retained_first, retained_second] {
            assert!(matches!(retired.check(), Err(Error::Denied(_))));
        }
        assert_eq!(wake.calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn finite_list_scope_requires_exact_caller_and_execution_binding() {
        let actor = PrincipalId::new("local").unwrap();
        let store = SessionStore::in_memory().unwrap();
        let (session, branch) = store.create(&actor, "caller", binding()).unwrap();
        let binding = store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap();
        let owner = FiniteExposureOwner {
            canonical_agent_ref: Router::canonical(&binding),
            actor: actor.as_str().into(),
            session_id: session.id,
            branch_id: branch.id,
        };
        let root = format!("{}/t:1/j:graph", owner.canonical_agent_ref);
        let router = Router::new(store, actor.clone(), 8).unwrap();
        router.reserve_finite(&owner, &root, 8).unwrap();
        assert!(matches!(
            router.reserve_finite(&owner, &root, 8),
            Err(Error::Conflict(_))
        ));
        router.publish_finite(&owner, &root).unwrap();
        assert!(matches!(
            router.reserve_finite(&owner, &root, 8),
            Err(Error::Conflict(_))
        ));
        let mut ctx = context(&actor, &binding, ToolEffect::Read);
        let provenance = FiniteJobProvenance {
            canonical_job_ref: root,
            original_agent_ref: owner.canonical_agent_ref.clone(),
            original_turn: 1,
            initiating_actor: actor.as_str().into(),
        };
        let check = |ctx: &ToolContext| router.finite_list_scope(ctx, &provenance, [1; 32], None);
        let proof = check(&ctx).unwrap();
        let list_scope = |epoch| router.finite_list_scope(&ctx, &provenance, [1; 32], Some(epoch));
        let epoch = router
            .store
            .workspace_writer(&actor, None, &session.workspace_id)
            .unwrap()
            .writer_epoch;
        assert_ne!(list_scope(epoch).unwrap(), proof);
        assert!(matches!(list_scope(epoch + 1), Err(Error::Conflict(_))));
        for mismatch in [
            FiniteJobProvenance {
                initiating_actor: "internal:fixture:other".into(),
                ..provenance.clone()
            },
            FiniteJobProvenance {
                original_turn: 2,
                ..provenance.clone()
            },
            FiniteJobProvenance {
                original_agent_ref: "/d:0/i:0/p:0/a:other".into(),
                ..provenance.clone()
            },
        ] {
            assert!(matches!(
                router.finite_list_scope(&ctx, &mismatch, [1; 32], Some(epoch)),
                Err(Error::Denied(_))
            ));
        }
        ctx.scope.as_mut().unwrap().session_id = "other-session".into();
        assert!(matches!(check(&ctx), Err(Error::Denied(_))));
        ctx.scope = None;
        assert_eq!(check(&ctx).unwrap(), proof); // Exact explicit owner is still required.
        ctx.execution_owner = None;
        assert!(matches!(check(&ctx), Err(Error::Denied(_))));
        for (canonical, session, branch) in [
            (
                "/d:0/i:0/p:0/a:other",
                owner.session_id.as_str(),
                owner.branch_id.as_str(),
            ),
            (
                &owner.canonical_agent_ref,
                "other-session",
                owner.branch_id.as_str(),
            ),
            (
                &owner.canonical_agent_ref,
                owner.session_id.as_str(),
                "main",
            ), // name is not ID
        ] {
            ctx.execution_owner = Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(canonical, session, branch)
                    .unwrap(),
            );
            assert!(matches!(check(&ctx), Err(Error::Denied(_))));
        }
        let other = PrincipalId::new("internal:fixture:other").unwrap();
        ctx = context(&actor, &binding, ToolEffect::Read);
        ctx.identity.actor = other.clone();
        assert!(matches!(check(&ctx), Err(Error::Denied(_))));
        ctx = context(&other, &binding, ToolEffect::Read);
        assert!(matches!(check(&ctx), Err(Error::Denied(_))));
        let path = std::path::Path::new("/tmp");
        assert!(matches!(
            router.hold_native_tool_layout(&ctx, path),
            Err(Error::Denied(_))
        ));

        let ctx = context(&actor, &binding, ToolEffect::Read);
        let queued = router.prepare_native_tool_worker(&ctx, path).unwrap();
        router
            .store
            .agent_admission(
                &actor,
                &owner.canonical_agent_ref,
                aw_store::AgentAdmission::Held,
                None,
            )
            .unwrap();
        assert!(matches!(
            queued.recheck.unwrap()(),
            Err(Error::Denied("Agent admission is held"))
        ));
    }

    #[test]
    fn mixed_list_pages_interleave_agent_and_finite_positions_and_fence_cursor_authority() {
        use aw_tools_adapter::agent_jobs::MixedRootReader;

        let actor = PrincipalId::new("local").unwrap();
        let store = SessionStore::in_memory().unwrap();
        let (first_session, first_branch) = store.create(&actor, "first Agent", binding()).unwrap();
        let first = store
            .agent_binding(&actor, &first_session.id, &first_branch.id)
            .unwrap();
        let router = Router::new(store.clone(), actor.clone(), 8).unwrap();
        let finite_ref = format!("{}/t:1/j:finite-one", Router::canonical(&first));
        let finite_owner = FiniteExposureOwner {
            canonical_agent_ref: Router::canonical(&first),
            actor: actor.as_str().to_owned(),
            session_id: first.session_id.clone(),
            branch_id: first.branch_id.clone(),
        };
        let late = format!("{}/t:1/j:late", Router::canonical(&first));
        router.reserve_finite(&finite_owner, &late, 8).unwrap();
        router
            .reserve_finite(&finite_owner, &finite_ref, 8)
            .unwrap();

        // A history-only import is listed, but its Agent status stays blocked pending review.
        let export = store.export_jsonl(&actor, &first_session.id).unwrap();
        let (second_session, second_branch) =
            store.import_jsonl(&actor, &export, binding()).unwrap();
        let second = store
            .agent_binding(&actor, &second_session.id, &second_branch.id)
            .unwrap();
        router.publish_finite(&finite_owner, &finite_ref).unwrap();

        let ctx = context(&actor, &first, ToolEffect::Read);
        let authority = [7; 32];
        let request = |cursor, limit| AgentJobListRequest {
            cursor,
            limit,
            authority_fingerprint: authority,
        };
        let first_page = router.prepare(&ctx, request(None, 2), None).unwrap();
        assert_eq!(
            first_page.row(0).unwrap().reference,
            finite_ref,
            "finite publication after import must sort above the imported Agent"
        );
        let imported = first_page.row(1).unwrap();
        let reference = imported.reference;
        assert_eq!(reference, Router::canonical(&second));
        assert_eq!(first_page.row(2).unwrap().after_cursor, None);
        assert!(first_page.row(3).is_none());
        let revision = store
            .agent_public_revision(&actor, &second_session.id, &second_branch.id)
            .unwrap();
        assert_eq!(
            first_page.agent_status(&ctx, 1).unwrap(),
            format!(
                "{reference} agent blocked rev={revision} current_turn=t:{} queued=0",
                second_session.next_turn
            )
        );
        let cursor = imported.after_cursor.unwrap().to_owned();
        first_page.finish(&ctx, 3, &[]).unwrap();

        // Older reservation, newer publication: only a fresh list may see it.
        router.publish_finite(&finite_owner, &late).unwrap();
        let fresh = router.prepare(&ctx, request(None, 8), None).unwrap();
        assert_eq!(fresh.row(0).unwrap().reference, late);
        assert_eq!(fresh.row(1).unwrap().reference, finite_ref);
        let second_page = router
            .prepare(&ctx, request(Some(cursor.clone()), 2), None)
            .unwrap();
        assert_eq!(
            second_page.row(0).unwrap().reference,
            Router::canonical(&first)
        );
        assert!(second_page.row(1).is_none());
        second_page.finish(&ctx, 1, &[]).unwrap();

        assert!(
            router
                .prepare(
                    &ctx,
                    AgentJobListRequest {
                        authority_fingerprint: [8; 32],
                        ..request(Some(cursor.clone()), 2)
                    },
                    None,
                )
                .is_err(),
            "jobs_list authority rotation must invalidate old cursor"
        );
        assert!(
            router
                .prepare(
                    &context(&actor, &second, ToolEffect::Read),
                    request(Some(cursor.clone()), 2),
                    None,
                )
                .is_err(),
            "same Project and grant do not retarget a cursor to another Agent"
        );
        let mut tampered = URL_SAFE_NO_PAD.decode(cursor).unwrap();
        *tampered.last_mut().unwrap() ^= 1;
        let tampered = URL_SAFE_NO_PAD.encode(tampered);
        assert!(
            router
                .prepare(&ctx, request(Some(tampered), 2), None)
                .is_err(),
            "cursor tampering must fail closed"
        );
    }

    #[tokio::test]
    async fn agent_history_default_filter_cursor_and_disclosure_are_bounded() {
        let actor = PrincipalId::new("local").unwrap();
        let store = SessionStore::in_memory().unwrap();
        let (session, branch) = store.create(&actor, "history Agent", binding()).unwrap();
        let (view, handle) = store.activate(&actor, &session.id, &branch.id).unwrap();
        let mut agent = Agent::builder()
            .model(
                Arc::new(HistoryProvider),
                AgentOptions::new("fixture", "model"),
            )
            .build()
            .unwrap();
        agent
            .load_history(view.history, Some(Arc::new(handle)))
            .unwrap();
        let binding = store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap();
        agent
            .bind_execution_owner(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    Router::canonical(&binding),
                    binding.session_id.clone(),
                    binding.branch_id.clone(),
                )
                .unwrap(),
            )
            .unwrap();

        agent.prompt("first prompt").await.unwrap().into_record();
        agent.prompt("second prompt").await.unwrap().into_record();

        let router = Router::new(store.clone(), actor.clone(), 8).unwrap();
        let mut ctx = context(&actor, &binding, ToolEffect::Read);
        ctx.result_budget_bytes = 64;

        let default = router
            .read(
                &ctx,
                AgentJobRead {
                    reference: ".".into(),
                    view: None,
                    filter: None,
                    cursor: None,
                    limit: 20,
                    wait_ms: 0,
                },
            )
            .await
            .unwrap()
            .unwrap();
        assert!(default.truncated);
        assert!(!default.content.ends_with("[truncated]"));
        let projected = default.model_content();
        assert_eq!(
            projected,
            format!("{}\n[output truncated]", default.content)
        );
        assert!(projected.len() <= ctx.result_budget_bytes);
        assert!(
            !default.content.contains("first prompt"),
            "default read is latest public result, not transcript history"
        );

        ctx.result_budget_bytes = aw_agent_core::tool::MAX_TOOL_RESULT_BYTES;
        let page = |limit, cursor| AgentJobRead {
            reference: ".".into(),
            view: None,
            // Valid selectors can exceed the wire cursor limit; bind them, don't echo them.
            filter: Some(json!({"messages":true,"tool_calls":true,
                "tools":["a".repeat(128),"b".repeat(128),"c".repeat(128),"d".repeat(128)]})),
            cursor,
            limit,
            wait_ms: 0,
        };
        let first_page = router.read(&ctx, page(1, None)).await.unwrap().unwrap();
        let mut lines = first_page.content.lines();
        let first_line = lines.next().expect("one history record");
        let first_record: Value = serde_json::from_str(first_line).unwrap();
        assert_eq!(first_record["kind"], "message");
        assert_eq!(
            first_record["provenance"]["original_agent"],
            Router::canonical(&binding)
        );
        assert_eq!(first_record["provenance"]["original_turn"], 1);
        assert_eq!(
            first_record["provenance"]["actor"],
            serde_json::Value::String(actor.as_str().to_owned())
        );
        assert!(first_record["provenance"]["created_at"].as_i64().is_some());
        let marker = lines.next().expect("history continuation marker");
        let cursor = marker
            .strip_prefix("more cursor=")
            .expect("opaque history cursor")
            .to_owned();

        let next_page = router
            .read(&ctx, page(1, Some(cursor.clone())))
            .await
            .unwrap()
            .unwrap();
        let second = next_page.content.lines().next().unwrap();
        assert!(second.contains(r#""role":"assistant""#));

        // One byte short of two rows plus the marker: return the resumable first row.
        ctx.result_budget_bytes = first_page.content.len() + second.len();
        assert_eq!(
            router.read(&ctx, page(2, None)).await.unwrap().unwrap(),
            first_page
        );

        // Exact Turns do not accept cursors. Return all records at exact fit, or a limit.
        let turn_page = |limit| AgentJobRead {
            reference: format!("{}/t:1", Router::canonical(&binding)),
            ..page(limit, None)
        };
        let expected = format!("{first_line}\n{second}");
        ctx.result_budget_bytes = expected.len();
        let whole = router.read(&ctx, turn_page(2)).await.unwrap().unwrap();
        assert_eq!(whole.content, expected);
        assert!(matches!(
            router.read(&ctx, turn_page(1)).await,
            Err(Error::Limit(_))
        ));

        for view in [Some("messages"), Some("result"), None] {
            let changed = AgentJobRead {
                view: view.map(str::to_owned),
                filter: None,
                ..page(1, Some(cursor.clone()))
            };
            assert!(
                matches!(router.read(&ctx, changed).await, Err(Error::Denied(_))),
                "history cursor must not resume as {view:?}"
            );
        }

        assert!(
            router
                .read(
                    &ctx,
                    AgentJobRead {
                        reference: ".".into(),
                        view: Some("tool_outputs".into()),
                        filter: None,
                        cursor: None,
                        limit: 20,
                        wait_ms: 0,
                    },
                )
                .await
                .is_err(),
            "historical tool outputs stay denied until current resource disclosure is revalidated"
        );
    }
}
