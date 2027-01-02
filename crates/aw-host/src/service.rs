//! Typed native access to the host's original Agent, Input and execution owners.
//!
//! This facade shares a `SessionStore`; it does not create another Agent,
//! lifecycle owner, runtime or mutation ledger. Keyed creation, send and cancel
//! use operation identity in original construction, Queue and Control custody. Other methods
//! retain their existing native mutation semantics. `Control` projects the same
//! APIs into the bounded v2 contract without owning an attached transport.
//!
//! [`CallContext::for_request`] borrows trusted limits for Agent lifecycle/state,
//! Inputs, exact Turns, harnesses, metadata, logical Sandbox and Checkpoint operations,
//! Vault inspection and withdrawal, operation lookup and observations.
//! Each public call spends one owner admission, not one per internal Store read
//! or wake. [`ScopedCall::narrow_deadline`] preserves the same cancellation and
//! budget. Reads can withhold a late result; an entered mutation returns the
//! original owner's factual result, not a synthetic timeout or a retry permit.
//! This request window does not set the execution deadline of accepted work.
//! For an optional raw port, the trusted host supplies the same window via
//! [`ScopedCall::read_port`] for synchronous inspection (e.g. selected provider
//! facts) or [`ScopedCall::admit_port`] immediately before original effect
//! entry. The port's exact authority and settlement are still required.

pub use aw_agent_core::view::{TextViews, WithView, WithViews};
use aw_agent_core::{AsyncView, Error, ExtensionRegistry, PrincipalId, Result, ViewHandle};
#[cfg(feature = "process-views")]
use aw_extensions::{ProcessAgentView, ProcessViewRequest};
use aw_store::SessionStore;
use aw_tools::execution_ref::ExecutionRef;

mod collaborator;
pub use aw_store::ChildDelivery;
pub use collaborator::Collaborator;
pub mod control;
pub mod erasure;
pub mod events;
pub mod execution;
pub mod harnesses;
pub mod inputs;
pub mod lifecycle;
pub mod metadata;
pub mod operations;
mod request;
pub mod sources;
pub use request::ScopedCall;

pub use aw_store::{
    ActorControlState, ActorQueueView, AgentAccessEntry, AgentAccessInspection,
    AgentAccessSnapshot, AgentAdmission, AgentAudienceSummary, AgentCancelReceipt,
    AgentCreateAccess, AgentCreateAccessGrant, AgentCreateRequest, AgentInputAdd, AgentInputEdit,
    AgentInputIntent, AgentInputPlanItem, AgentInputPlanSnapshot, AgentInputPlanSummary,
    AgentInputSendControl, AgentInspection, AgentLifecycle, AgentPermissions,
    AgentSandboxSelection, AgentSnapshot, AgentStateChange, GroupChange, GroupRevision,
    PreparedAgentCancel, PreparedAgentSend, QueueState, QueueTarget, SendReceiptMetadata,
    SessionBinding, VaultGrantStatus, VaultGrantSummary, VaultSetOutcome, VaultSetRequest,
};
pub use aw_store::{
    AgentCreateReceipt, AgentCreateState, AgentTurnResult, AgentTurnView, HostOperationReceipt,
    TurnAttachment, TurnStatus, MAX_TURN_ANSWER_BYTES,
};
pub use aw_store::{
    AgentInputMutationOperation, AgentInputMutationReceipt, AgentInputMutationState,
    AgentInputPlanView, AgentInputSummary, AgentInputText,
};
pub use control::{Control, HarnessActivator};
pub use execution::{ActionInput, ActionSendStart, AgentExecutionOwner, Jobs, PreparedActionSend};
pub use harnesses::{HarnessResolver, Harnesses, NativeHarnessPreparation};
pub use inputs::{InputOwner, InputOwnerBinding, InputRuntime, Inputs};
pub use lifecycle::{
    AgentActivator, AgentCloseRuntime, AgentCreateConfig, AgentCreator, ChildWorkerOwner,
};
pub use metadata::{
    CheckpointDeleteOutcome, CheckpointMetadata, Checkpoints, Metadata, SandboxMetadata,
    SourceCoverage, SourceDescription,
};
pub use operations::Operations;

fn check_view(call: ScopedCall<'_>, require_disclosure: impl FnOnce() -> Result<()>) -> Result<()> {
    call.check()?;
    require_disclosure()?;
    call.check()
}

async fn read_typed_view<V: AsyncView>(
    call: ScopedCall<'_>,
    core: V::Resource,
    registry: &ExtensionRegistry,
    approved: &[ViewHandle<V>],
    name: &str,
    query: V::Query,
    require_disclosure: impl Fn(&V::Resource) -> Result<()>,
) -> Result<WithView<V::Resource, V::Output>> {
    check_view(call, || require_disclosure(&core))?;
    let view = call
        .watch(async {
            Ok(registry
                .read_included_view(approved, name, &core, query)
                .await)
        })
        .await?;
    check_view(call, || require_disclosure(&core))?;
    Ok(WithView { core, view })
}

/// Reusable native service over the host's existing durable Store.
///
/// Clones share the same Store. No background task or second lifecycle owner
/// is started by constructing this service.
#[derive(Clone)]
pub struct Service {
    store: SessionStore,
}

impl Service {
    pub fn from_store(store: SessionStore) -> Self {
        Self { store }
    }

    /// Borrow the Agent facade without allocating or cloning the Store.
    #[inline]
    pub fn agents(&self) -> Agents<'_> {
        Agents { store: &self.store }
    }

    /// One admitted group mutation. Bind the trusted origin, not a client-selected
    /// actor or epoch. The receipt discloses only the original group ref and revision.
    pub fn change_group_keyed<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request_id: &str,
        change: GroupChange<'_>,
    ) -> Result<Option<GroupRevision>> {
        let context = context.into().enter()?.origin;
        self.store.group_change_keyed(
            context.caller,
            Some(context.state_origin()),
            request_id,
            change,
        )
    }

    pub fn sandboxes(&self) -> Sandboxes<'_> {
        Sandboxes { store: &self.store }
    }
}

/// Logical metadata inspection only; no physical source or execution authority.
#[derive(Clone, Copy)]
pub struct Sandboxes<'a> {
    store: &'a SessionStore,
}

impl Sandboxes<'_> {
    pub fn list<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request: &aw_control::ListSandboxesRequest,
    ) -> Result<aw_control::SandboxPage> {
        context.into().read(|context| {
            let origin = aw_control::AgentRef::new(context.current_agent_ref)
                .map_err(|_| Error::Protocol("invalid Sandbox list origin"))?;
            self.store
                .host_sandbox_list(context.caller, &origin, request)
        })
    }
}

/// Caller and relative-reference scope bound by a trusted host.
///
/// This is deliberately not serializable. The host must authenticate
/// `caller` and choose the current Agent and Project from its own session
/// configuration, never from request-supplied identity or authority fields.
/// Construction validates the scope's structure, not authentication or a
/// permission grant. Every operation authorizes against the current Store
/// state, so a retained context cannot preserve revoked access.
#[derive(Clone, Copy, Debug)]
pub struct CallContext<'a> {
    caller: &'a PrincipalId,
    current_agent_ref: &'a str,
    current_project_ref: &'a str,
    state_writer_epoch: Option<u64>,
}

impl<'a> CallContext<'a> {
    /// Bind host-authenticated identity and scope without cloning their strings.
    ///
    /// The current Agent must be an exact canonical Agent root in the supplied
    /// Project. A host must not expose this constructor as a wire operation.
    pub fn from_trusted_host(
        caller: &'a PrincipalId,
        current_agent_ref: &'a str,
        current_project_ref: &'a str,
    ) -> Result<Self> {
        canonical_agent_ref(current_agent_ref)?;
        let project = current_agent_ref
            .rsplit_once("/a:")
            .map(|(project, _)| project)
            .ok_or(Error::Denied(
                "host context requires a canonical Agent root",
            ))?;
        if project != current_project_ref {
            return Err(Error::Denied(
                "host context Agent belongs to another Project",
            ));
        }
        Ok(Self {
            caller,
            current_agent_ref,
            current_project_ref,
            state_writer_epoch: None,
        })
    }

    /// Fence Agent creation and activation, state, group, Input (including
    /// Send), exact Turn and finite Job controls, Event publication/subscription, Vault,
    /// Checkpoint and Sandbox changes against the origin Actor's epoch, never
    /// a client-supplied value. Vault maintenance and logical Checkpoint
    /// and Sandbox mutations require this binding even to request replay.
    /// This does not grant execution or change reads and receipt identity.
    #[must_use]
    pub fn with_agent_state_writer_epoch(mut self, epoch: u64) -> Self {
        self.state_writer_epoch = Some(epoch);
        self
    }

    /// Compare the selected live Actor with the optional trusted origin fence.
    /// This is not a Store writer check or permission to dispatch.
    pub fn matches_agent_writer(&self, epoch: u64) -> bool {
        epoch != 0
            && self
                .state_writer_epoch
                .is_none_or(|expected| expected == epoch)
    }

    fn state_origin(&self) -> aw_store::AgentStateOrigin<'a> {
        aw_store::AgentStateOrigin::new(self.current_agent_ref, self.state_writer_epoch)
    }

    pub fn caller(&self) -> &PrincipalId {
        self.caller
    }

    pub fn current_agent_ref(&self) -> &str {
        self.current_agent_ref
    }

    pub fn current_project_ref(&self) -> &str {
        self.current_project_ref
    }

    fn resolve_agent<'b>(&'b self, reference: &'b str) -> Result<&'b str> {
        if reference == "." {
            Ok(self.current_agent_ref)
        } else {
            canonical_agent_ref(reference)
        }
    }
}

/// Cheap borrowed Agent operations using the original Store and host owners.
///
/// `"."` selects the context's current Agent; other targets must be complete
/// canonical Agent roots. An explicit target may be in another Project when
/// the caller has access. Reads and state changes recheck current-origin View in
/// the same Store transaction as target authority. The context supplies defaults,
/// not extra authority.
#[derive(Clone, Copy)]
pub struct Agents<'a> {
    store: &'a SessionStore,
}

impl Agents<'_> {
    /// Enumerate visible Agents in the selected Project (current by default).
    ///
    /// `after` must be a canonical Agent root returned by a previous page in
    /// that Project. Bounds and visibility are enforced by the original Store.
    pub fn list<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        project: Option<&str>,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<AgentSnapshot>> {
        context.into().read(|context| {
            self.store.host_agent_list(
                context.caller,
                context.current_agent_ref,
                project.unwrap_or(context.current_project_ref),
                after.map(canonical_agent_ref).transpose()?,
                limit,
            )
        })
    }

    pub fn get<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
    ) -> Result<AgentSnapshot> {
        context.into().read(|context| {
            self.store.host_agent_get(
                context.caller,
                context.current_agent_ref,
                context.resolve_agent(reference)?,
            )
        })
    }

    /// Read the exact Agent, staged plan summary and caller-visible Job activity
    /// in one request. No draft text, Turn result, Queue entries or execution.
    pub fn get_with_summaries<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
    ) -> Result<AgentInspection> {
        context.into().read(|context| {
            self.store.host_agent_get_with_summaries(
                context.caller,
                context.current_agent_ref,
                context.resolve_agent(reference)?,
            )
        })
    }

    /// Present the exact caller-visible Agent, without reading Queue or draft summaries.
    pub fn get_with_views<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
        views: TextViews<'_, AgentSnapshot>,
    ) -> Result<WithViews<AgentSnapshot>> {
        let call = context.into();
        views.read_from_guarded(
            self.get(call, reference)?,
            |agent| Some(agent),
            |agent| check_view(call, || self.require_snapshot_view(call.origin, agent)),
        )
    }

    /// Include one typed native presentation result, without a wire codec.
    /// The trusted Host selects exact handles for this caller and target.
    /// Registration or callback failure leaves the core intact; loss of the
    /// original read authority or request window withholds the entire result.
    pub async fn get_with_view<'c, V: AsyncView<Resource = AgentSnapshot>>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
        registry: &ExtensionRegistry,
        approved: &[ViewHandle<V>],
        name: &str,
        query: V::Query,
    ) -> Result<WithView<AgentSnapshot, V::Output>> {
        let call = context.into().enter()?;
        read_typed_view(
            call,
            self.get(call, reference)?,
            registry,
            approved,
            name,
            query,
            |agent| self.require_snapshot_view(call.origin, agent),
        )
        .await
    }

    fn require_snapshot_view(&self, origin: CallContext<'_>, agent: &AgentSnapshot) -> Result<()> {
        self.store.require_host_agent_view(
            origin.caller,
            origin.current_agent_ref,
            &agent.canonical_ref,
            agent.active_turn,
        )
    }

    /// Read the same public Agent projection as Control, then ask the trusted
    /// host which exact Process handles may see this snapshot's presentation
    /// fields. An include name alone never selects a recipient.
    ///
    /// The shared View deadline may expire without losing the core. The
    /// outer request window still governs the whole read, including release.
    #[cfg(feature = "process-views")]
    pub async fn get_with_process_views<'c, 'v>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
        registry: &aw_agent_core::ExtensionRegistry,
        names: &[&str],
        view_deadline: tokio::time::Instant,
        approve: impl FnOnce(&aw_control::AgentView) -> &'v [ViewHandle<ProcessAgentView>],
    ) -> Result<WithViews<aw_control::AgentView>> {
        aw_agent_core::view::validate_included_names(names)?;
        let call = context.into();
        let core = control::agent_view(self.get(call, reference)?)?;
        let mut extensions = std::collections::BTreeMap::new();
        if !names.is_empty() {
            let approved = approve(&core);
            let deadline = call
                .deadline()
                .map_or(view_deadline, |d| d.min(view_deadline));
            let cancellation = call.cancellation().cloned().unwrap_or_default();
            let require_view = |visible_turn| {
                self.store.require_host_agent_view(
                    call.origin.caller,
                    call.origin.current_agent_ref,
                    core.agent_ref.as_str(),
                    visible_turn,
                )
            };
            for &name in names {
                call.check()?;
                if !approved.is_empty() {
                    // Approval is not a lasting release. The peer gets no Turn.
                    require_view(None)?;
                }
                let query = ProcessViewRequest {
                    deadline,
                    cancellation: cancellation.clone(),
                };
                // Resolve the approved handle immediately before each release.
                // The ABI owner enforces its encoded text limit and sole dispatch.
                let value = registry
                    .read_included_view(approved, name, &core, query)
                    .await
                    .map(String::into_boxed_str);
                extensions.insert(name.to_owned(), value);
            }
            call.check()?;
            // No rebase: the caller may also see a Turn from the original cut.
            require_view(core.active_turn.map(|turn| turn.get()))?;
        }
        call.check()?;
        Ok(WithViews { core, extensions })
    }

    /// Approve distinct handles for the richer inspection, including any visible work.
    pub fn inspect_with_views<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
        views: TextViews<'_, AgentInspection>,
    ) -> Result<WithViews<AgentInspection>> {
        let call = context.into();
        views.read_from_guarded(
            self.get_with_summaries(call, reference)?,
            |inspection| Some(inspection),
            |inspection| {
                call.check()?;
                self.store.require_host_agent_inspection(
                    call.origin.caller,
                    call.origin.current_agent_ref,
                    inspection,
                )?;
                call.check()
            },
        )
    }

    /// Replay-safe state change for a host with stable authenticated IDs.
    /// None acknowledges a settled change without disclosing protected state.
    /// The ordinary methods and Control CAS requests remain unkeyed.
    pub fn change_keyed<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request_id: &str,
        reference: &str,
        change: AgentStateChange<'_>,
    ) -> Result<Option<AgentSnapshot>> {
        let context = context.into().enter()?.origin;
        if reference != "." {
            canonical_agent_ref(reference)?;
        }
        self.store.host_agent_change_keyed(
            context.caller,
            context.state_origin(),
            reference,
            change,
            request_id,
        )
    }

    /// Edit a title using the original Agent revision comparison.
    pub fn edit<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
        expected_rev: u64,
        title: &str,
    ) -> Result<AgentSnapshot> {
        let context = context.into().enter()?.origin;
        self.store.host_agent_edit(
            context.caller,
            context.state_origin(),
            context.resolve_agent(reference)?,
            expected_rev,
            title,
        )
    }

    /// Change admission using the Store's existing optional revision guard.
    ///
    /// This does not start, stop or replace the live Agent runtime.
    pub fn admission<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
        state: AgentAdmission,
        expected_rev: Option<u64>,
    ) -> Result<AgentSnapshot> {
        let context = context.into().enter()?.origin;
        self.store.host_agent_admission(
            context.caller,
            context.state_origin(),
            context.resolve_agent(reference)?,
            state,
            expected_rev,
        )
    }

    /// Redacted bindings of the trusted current Agent only. The Host must
    /// independently authorize this exact caller and Agent and return a
    /// guard covering the complete read. The Store separately checks Manage.
    pub fn vault_list<'c, G>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        authorize_metadata: impl FnOnce(&PrincipalId, &str) -> Result<G>,
    ) -> Result<Vec<VaultGrantSummary>> {
        context.into().read(|origin| {
            self.store
                .agent_vault_list(origin.caller, origin.current_agent_ref, authorize_metadata)
        })
    }

    /// Withdraw future access or inspect an exact prior set. Supply the
    /// original authenticated request ID, literal ref and Actor writer epoch.
    /// No provider: a non-null binding can only recover a receipt.
    pub fn vault_maintain_keyed<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        request_id: &str,
        request: &VaultSetRequest,
    ) -> Result<VaultSetOutcome> {
        let origin = context.into().enter()?.origin;
        let epoch = origin
            .state_writer_epoch
            .filter(|epoch| *epoch != 0)
            .ok_or(Error::Denied(
                "Vault maintenance requires the bound Actor writer epoch",
            ))?;
        self.store.agent_vault_maintain_host(
            origin.caller,
            origin.current_agent_ref,
            request,
            request_id,
            epoch,
        )
    }

    pub fn access_list<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
    ) -> Result<AgentAccessSnapshot> {
        context.into().read(|context| {
            self.store.host_agent_access_list(
                context.caller,
                context.current_agent_ref,
                context.resolve_agent(reference)?,
            )
        })
    }

    /// Include the current audience without disclosing member identities or
    /// counting private groups. Requires origin View and target Manage.
    pub fn access_list_with_audience<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
    ) -> Result<AgentAccessInspection> {
        context.into().read(|context| {
            self.store.agent_access_with_audience(
                aw_store::MetadataCaller::bound(context.caller, context.current_agent_ref),
                context.resolve_agent(reference)?,
            )
        })
    }

    /// Set or revoke a grant using the original Agent revision comparison.
    pub fn access_set<'c>(
        &self,
        context: impl Into<ScopedCall<'c>>,
        reference: &str,
        principal: &str,
        permissions: Option<AgentPermissions>,
        expected_rev: u64,
    ) -> Result<AgentSnapshot> {
        let context = context.into().enter()?.origin;
        self.store.host_agent_access_set(
            context.caller,
            context.state_origin(),
            context.resolve_agent(reference)?,
            principal,
            permissions,
            expected_rev,
        )
    }
}

fn canonical_agent_ref(reference: &str) -> Result<&str> {
    let parsed =
        ExecutionRef::parse(reference).map_err(|_| Error::Protocol("invalid Agent ref"))?;
    if !parsed.is_canonical() {
        return Err(Error::Protocol(
            "non-current Agent operations require a canonical Agent ref",
        ));
    }
    let resolved = parsed
        .resolve(None, None)
        .map_err(|_| Error::Protocol("invalid Agent ref"))?;
    if !resolved.suffix().is_empty() {
        return Err(Error::Protocol(
            "Agent operation requires an Agent root ref",
        ));
    }
    Ok(reference)
}
