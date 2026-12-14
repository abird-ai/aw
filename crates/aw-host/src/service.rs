//! Typed native access to the host's original Agent, Input and execution owners.
//!
//! This facade shares a `SessionStore`; it does not create another Agent,
//! lifecycle owner, runtime or mutation ledger. Keyed creation, send and cancel
//! use operation identity in original construction, Queue and Control custody. Other methods
//! retain their existing native mutation semantics. `Control` projects the same
//! APIs into the bounded v2 contract without owning an attached transport.
//!
//! [`CallContext::for_request`] borrows trusted limits for Agent lifecycle/state,
//! Inputs, exact Turns, harnesses, Sandbox listing, operation lookup and observations.
//! Each public call spends one owner admission, not one per internal Store read
//! or wake. [`ScopedCall::narrow_deadline`] preserves the same cancellation and
//! budget. Reads can withhold a late result; an entered mutation returns the
//! original owner's factual result, not a synthetic timeout or a retry permit.
//! This request window does not set the execution deadline of accepted work.
//! For an optional raw port, the trusted host supplies the same window via
//! [`ScopedCall::read_port`] for synchronous inspection (e.g. selected provider
//! facts) or [`ScopedCall::admit_port`] immediately before original effect
//! entry. The port's exact authority and settlement are still required.

use aw_agent_core::{Error, PrincipalId, Result};
use aw_store::SessionStore;
use aw_tools::execution_ref::ExecutionRef;

pub mod control;
pub mod events;
pub mod execution;
pub mod harnesses;
pub mod inputs;
pub mod lifecycle;
pub mod operations;
mod request;
pub mod sources;
pub use request::ScopedCall;

pub use aw_store::{
    ActorControlState, ActorQueueView, AgentAccessEntry, AgentAccessSnapshot, AgentAdmission,
    AgentCancelReceipt, AgentCreateAccess, AgentCreateAccessGrant, AgentCreateRequest,
    AgentInputAdd, AgentInputEdit, AgentInputIntent, AgentInputPlanItem, AgentInputPlanSnapshot,
    AgentInputSendControl, AgentLifecycle, AgentPermissions, AgentSandboxSelection, AgentSnapshot,
    AgentStateChange, PreparedAgentCancel, PreparedAgentSend, QueueState, QueueTarget,
    SendReceiptMetadata, SessionBinding,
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
pub use execution::{AgentExecutionOwner, Jobs};
pub use harnesses::{HarnessResolver, Harnesses, NativeHarnessPreparation};
pub use inputs::{InputOwner, InputOwnerBinding, InputRuntime, Inputs};
pub use lifecycle::{
    AgentActivator, AgentCloseRuntime, AgentCreateConfig, AgentCreator, ChildWorkerOwner,
};
pub use operations::Operations;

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
        })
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
            context.current_agent_ref,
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
            context.current_agent_ref,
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
            context.current_agent_ref,
            context.resolve_agent(reference)?,
            state,
            expected_rev,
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
            context.current_agent_ref,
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
