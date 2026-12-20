//! Host-injected Agent/Turn routing for the unified jobs_* surface.
//!
//! The adapter owns finite Process/Graph Jobs. AW may inject one authoritative
//! Session/Actor/Turn router for Agent refs. The slot is only composition state:
//! it carries no authority and every request must revalidate the supplied
//! ToolContext at the authoritative owner.

use crate::{job_runtime::AgentListHost, Error, Result};
use aw_agent_core::{ToolContext, ToolOutput};
use aw_tools::job_event::JobEventDelivery;
use serde_json::Value;
use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, RwLock},
};

/// Host-only continuation for work started with a constructor wake.
pub const CONSTRUCTOR_WAKE_CAPABILITY: &str = "constructor_wake";

pub type AgentJobFuture<'a> = Pin<Box<dyn Future<Output = Result<Option<ToolOutput>>> + Send + 'a>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FiniteExposureOwner {
    pub canonical_agent_ref: String,
    pub actor: String,
    pub session_id: String,
    pub branch_id: String,
}

pub use crate::exposure::HistoryCursors;
pub use aw_tools::jobs_list::{
    JobListItem as AgentJobListItem, JobListPage as AgentJobListPage,
    JobListRequest as AgentJobListRequest,
};

pub use aw_tools::jobs_list::{AgentChildLifecycle, AgentChildStatus, AgentChildrenPage};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentJobGet {
    pub reference: String,
    pub revision: Option<u64>,
    pub wait_ms: u64,
}

/// Projected Agent/Turn history rows, not raw Tool output or trace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryView {
    Messages,
    ToolCalls,
}

/// One page through the registered `jobs_read` Tool. An omitted limit uses
/// the host default; only Agent-root history accepts a continuation cursor.
#[derive(Clone, Copy, Debug)]
pub struct JobsHistoryRead<'a> {
    pub reference: &'a str,
    pub view: HistoryView,
    pub cursor: Option<&'a str>,
    pub limit: Option<usize>,
}

impl<'a> JobsHistoryRead<'a> {
    pub fn new(reference: &'a str, view: HistoryView) -> Self {
        Self {
            reference,
            view,
            cursor: None,
            limit: None,
        }
    }
}

impl aw_agent_core::AuthoredReadRequest for JobsHistoryRead<'_> {
    const TOOL_NAME: &'static str = "jobs_read";

    fn into_arguments(self) -> Result<Value> {
        let view = match self.view {
            HistoryView::Messages => "messages",
            HistoryView::ToolCalls => "tool_calls",
        };
        let mut args = serde_json::json!({
            "ref": crate::jobs_tools::job_reference(self.reference)?,
            "view": view,
        });
        if let Some(cursor) = self.cursor {
            args["cursor"] = cursor.into();
        }
        if let Some(limit) = self.limit {
            args["limit"] = limit.into();
        }
        Ok(args)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgentJobRead {
    pub reference: String,
    pub view: Option<String>,
    pub filter: Option<Value>,
    pub cursor: Option<String>,
    pub limit: usize,
    pub wait_ms: u64,
}

/// Ordinary new Agent input. Scheduling and same-Turn redirects are host policy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentJobSend {
    pub reference: String,
    pub revision: Option<u64>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentJobCancel {
    pub reference: String,
    pub revision: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentWakeRecipient {
    pub canonical_ref: String,
    /// Opaque host-issued admission identity bound to the original
    /// participant, membership/audience epoch and exact wake authority.
    pub authority_ref: String,
}

pub type AgentEventFuture<'a> = Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

/// Host-private draft. Rows are for byte measurement only; finish consumes
/// the original Store plan. No callback or plan belongs in a wire cursor.
pub trait TurnListDraft: Send {
    fn row_count(&self) -> usize;
    fn has_more(&self) -> bool;
    fn row(&self, index: usize) -> Result<(String, &str)>;
    /// Success authorizes the specified boundary (including zero fit), not
    /// release without the caller's remaining callback-free host fences.
    fn finish(
        self: Box<Self>,
        ctx: &ToolContext,
        decision: aw_tools::jobs_list::TurnPageDecision,
    ) -> Result<()>;
}

/// Owner of durable project-wide listings. Without this port, root listing
/// shows only the local finite Job manager's own publications.
pub trait MixedRootReader {
    fn prepare(
        &self,
        ctx: &ToolContext,
        request: AgentJobListRequest,
        writer: Option<u64>,
    ) -> Result<Box<dyn MixedRootDraft>>;
}

/// Private bounded preview, consumed by the final Store check.
pub trait MixedRootDraft: Send {
    fn row(&self, index: usize) -> Option<aw_tools::jobs_list::MixedRoot<'_>>;
    fn agent_status(&self, ctx: &ToolContext, index: usize) -> Result<String>;
    fn finish(
        self: Box<Self>,
        ctx: &ToolContext,
        examined: usize,
        hosts: &[AgentListHost],
    ) -> Result<()>;
}

/// Keep the pin through worker exit. Mutable hosts also supply a short
/// worker-entry check; it must not reenter the router slot or Tool authority.
pub struct NativeWorkerAdmission {
    pub layout: Box<dyn Send>,
    pub recheck: Option<Box<dyn FnOnce() -> Result<()> + Send>>,
}

pub(crate) struct RoutedHandoff<A> {
    pub(crate) slot: Arc<AgentJobRouterSlot>,
    pub(crate) epoch: u64,
    pub(crate) router: Arc<dyn AgentJobRouter>,
    pub(crate) admission: A,
}

/// One synchronous authorization on the actual spawn lane. The supplied
/// callback can consume only the original command.
pub type FiniteProcessLaunch = Box<dyn FnOnce(&mut dyn FnMut()) -> Result<()> + Send>;

/// Trusted custody of an admitted closed-descendant Process. Dropping this
/// handle is not a release, including after an interrupted spawn await.
pub trait FiniteProcessLayout: Send {
    /// Commit before handing the Process capability to the launcher.
    fn arm(&mut self) -> Result<()>;

    /// Final synchronous handoff. Hosts with mutable admission can keep
    /// their writer fence through the one-shot launch.
    fn arm_with(&mut self, launch: &mut dyn FnMut()) -> Result<()> {
        self.arm()?;
        launch();
        Ok(())
    }

    fn settle(
        self: Box<Self>,
        evidence: Option<aw_tools::filesystem::runner::ProcessReleaseEvidence>,
    ) -> Result<()>;
}

/// AW-hosted authoritative Agent/Turn router. Returning Ok(None) means the
/// reference is not an Agent/Turn resource owned by this router and the adapter
/// may continue with finite-Job resolution.
pub trait AgentJobRouter: Send + Sync {
    /// Pin the configured root for a native Tool or Graph preflight.
    /// Installed routes without a layout owner cannot authorize ambient access.
    fn hold_native_tool_layout(
        &self,
        _ctx: &ToolContext,
        _tool_root: &std::path::Path,
    ) -> Result<Box<dyn Send>> {
        Err(Error::Denied(
            "routed native Tool layout custody unavailable",
        ))
    }

    /// A mutable host must capture the original authority with the pin.
    /// The default is for static layout grants only.
    fn prepare_native_tool_worker(
        &self,
        ctx: &ToolContext,
        tool_root: &std::path::Path,
    ) -> Result<NativeWorkerAdmission> {
        Ok(NativeWorkerAdmission {
            layout: self.hold_native_tool_layout(ctx, tool_root)?,
            recheck: None,
        })
    }

    /// Pin the configured root against the original finite Job's layout.
    /// The guard follows the worker even if the runner stops awaiting it.
    fn hold_native_finite_layout(
        &self,
        _owner: &FiniteExposureOwner,
        _job: &str,
        _tool_root: &std::path::Path,
    ) -> Result<Box<dyn Send>> {
        Err(Error::Denied(
            "routed finite Job layout custody unavailable",
        ))
    }

    /// A static layout grant needs only its pin. Mutable admission must
    /// capture the original authority here, not reacquire a new grant later.
    fn prepare_finite_native_worker(
        &self,
        owner: &FiniteExposureOwner,
        job: &str,
        tool_root: &std::path::Path,
    ) -> Result<NativeWorkerAdmission> {
        Ok(NativeWorkerAdmission {
            layout: self.hold_native_finite_layout(owner, job, tool_root)?,
            recheck: None,
        })
    }

    /// Capture the original local Process authority before queueing and
    /// recheck it when the spawn lane supplies its one-shot launch.
    fn prepare_finite_process_launch(
        &self,
        _owner: &FiniteExposureOwner,
        _job: &str,
    ) -> Result<FiniteProcessLaunch> {
        Err(Error::Denied("routed Process launch authority unavailable"))
    }

    /// Closed policy requires custody from the original route. A router
    /// without this capability cannot delegate the launch to an ambient host.
    fn claim_finite_process_layout(
        &self,
        _owner: &FiniteExposureOwner,
        _job: &str,
        _coordinate: u32,
        _tool_root: &std::path::Path,
    ) -> Result<Box<dyn FiniteProcessLayout>> {
        Err(Error::Denied(
            "routed closed Process layout custody unavailable",
        ))
    }

    fn reserve_finite(
        &self,
        _owner: &FiniteExposureOwner,
        _canonical_ref: &str,
        _capacity: usize,
    ) -> Result<()> {
        Ok(())
    }
    fn publish_finite(&self, _owner: &FiniteExposureOwner, _canonical_ref: &str) -> Result<()> {
        Ok(())
    }
    /// The original finite owner observed a known-terminal, published root.
    fn settle_finite(&self, _owner: &FiniteExposureOwner, _canonical_ref: &str) -> Result<()> {
        Ok(())
    }
    fn release_unpublished_finite(
        &self,
        _owner: &FiniteExposureOwner,
        _canonical_ref: &str,
    ) -> Result<()> {
        Ok(())
    }
    fn mixed_root_reader(&self) -> Option<&dyn MixedRootReader> {
        None
    }

    /// Original exposure generation shared by authenticated facades of this Store pager.
    /// Navigation identity only: knowing it never authorizes a read.
    fn list_namespace(&self) -> Option<&str> {
        None
    }

    /// Only an explicitly registered target can supply its finite metadata host.
    /// Retire its AgentListHost witness before replacing/removing the registration.
    fn foreign_list_host(&self, _ctx: &ToolContext, _target: &str) -> Result<AgentListHost> {
        Err(Error::Denied("foreign Agent child anchor unavailable"))
    }

    fn prepare_turn_list(
        &self,
        _ctx: &ToolContext,
        _target: Option<&AgentListHost>,
        _request: AgentJobListRequest,
        _caller_writer: Option<u64>,
    ) -> Result<Box<dyn TurnListDraft>> {
        Err(Error::Denied(
            "Turn timeline requires its original Store owner",
        ))
    }

    /// One Store cut across delegation admissions and finite publications.
    fn agent_tree_page(
        &self,
        _ctx: &ToolContext,
        _target: Option<&AgentListHost>,
        _request: AgentJobListRequest,
        _caller_writer: Option<u64>,
        _inclusive: bool,
    ) -> Result<aw_tools::jobs_list::AgentTreePage> {
        Err(Error::Denied(
            "Agent tree requires its original Store owner",
        ))
    }

    /// Last disclosure fence: every returned/continuation path and every
    /// participating finite host's original writer, including on empty pages.
    fn agent_tree_scope(
        &self,
        _ctx: &ToolContext,
        _target: Option<&AgentListHost>,
        _grant: [u8; 32],
        _caller_writer: Option<u64>,
        _paths: &[Vec<String>],
        _hosts: &[AgentListHost],
    ) -> Result<[u8; 32]> {
        Err(Error::Denied(
            "Agent tree requires its original Store owner",
        ))
    }

    /// One Turn's original publications at a fixed cut. Inclusive resume starts
    /// at the position authenticated by the cursor (inside a Graph).
    fn turn_tree_page(
        &self,
        _ctx: &ToolContext,
        _target: Option<&AgentListHost>,
        _turn: u64,
        _request: AgentJobListRequest,
        _caller_writer: Option<u64>,
        _inclusive: bool,
    ) -> Result<AgentChildrenPage> {
        Err(Error::Denied("Turn tree requires its original Store owner"))
    }

    /// Last authoritative Turn check; if routed, verify the original registration
    /// and target writer across this read. No router callbacks follow this proof.
    fn turn_tree_scope(
        &self,
        _ctx: &ToolContext,
        _target: Option<&AgentListHost>,
        _turn: u64,
        _grant: [u8; 32],
        _caller_writer: Option<u64>,
    ) -> Result<[u8; 32]> {
        Err(Error::Denied("Turn tree requires its original Store owner"))
    }

    fn foreign_turn_children_page(
        &self,
        _ctx: &ToolContext,
        _target: &AgentListHost,
        _turn: u64,
        _request: AgentJobListRequest,
        _caller_writer_epoch: Option<u64>,
    ) -> Result<AgentChildrenPage> {
        Err(Error::Denied("foreign Turn child anchor unavailable"))
    }

    fn foreign_turn_children_scope(
        &self,
        _ctx: &ToolContext,
        _target: &AgentListHost,
        _turn: u64,
        _grant: [u8; 32],
        _caller_writer_epoch: Option<u64>,
    ) -> Result<[u8; 32]> {
        Err(Error::Denied("foreign Turn child anchor unavailable"))
    }

    fn foreign_finite_scope(
        &self,
        _ctx: &ToolContext,
        _target: &AgentListHost,
        _provenance: &crate::job_host::FiniteJobProvenance,
        _grant: [u8; 32],
    ) -> Result<()> {
        Err(Error::Denied("foreign Agent child anchor unavailable"))
    }

    /// One atomic proof for a caller-selected foreign Job, including both Views,
    /// the live target writer and the immutable original finite publication.
    fn foreign_finite_children_scope(
        &self,
        _ctx: &ToolContext,
        _target: &AgentListHost,
        _provenance: &crate::job_host::FiniteJobProvenance,
        _grant: [u8; 32],
        _caller_writer_epoch: Option<u64>,
    ) -> Result<[u8; 32]> {
        Err(Error::Denied("foreign finite Job children unavailable"))
    }

    /// Final live registration check. No Store waits or user callbacks.
    fn check_foreign_list_host(&self, _ctx: &ToolContext, _target: &AgentListHost) -> Result<()> {
        Err(Error::Denied("foreign Agent child anchor unavailable"))
    }

    /// Direct creator/delegation edges and published finite roots under the
    /// original observer and optional admitted writer. A foreign target
    /// carries its registered host; no target selects the caller's Agent.
    fn observed_agent_children_page(
        &self,
        _ctx: &ToolContext,
        _target: Option<&AgentListHost>,
        _request: AgentJobListRequest,
        _writer: Option<u64>,
    ) -> Result<AgentChildrenPage> {
        Err(Error::Denied("Agent children require a Store owner"))
    }

    /// Recheck the same writer, parent and every listed child Agent under current View.
    fn observed_agent_children_scope(
        &self,
        _ctx: &ToolContext,
        _target: Option<&AgentListHost>,
        _grant: [u8; 32],
        _agents: &[&str],
        _writer: Option<u64>,
    ) -> Result<[u8; 32]> {
        Err(Error::Denied("Agent children require a Store owner"))
    }

    /// A continuation needs its original finite lookahead; a ref-only page
    /// cannot supply that witness or attest an inherited empty result.
    fn observed_turn_children_page(
        &self,
        _ctx: &ToolContext,
        _turn: u64,
        _request: AgentJobListRequest,
        _writer: Option<u64>,
    ) -> Result<AgentChildrenPage> {
        Err(Error::Denied(
            "Turn children require observed Store membership",
        ))
    }

    /// Recheck the page's Turn visibility, origin and writer after status projection.
    fn observed_turn_children_scope(
        &self,
        _ctx: &ToolContext,
        _turn: u64,
        _grant: [u8; 32],
        _writer: Option<u64>,
    ) -> Result<[u8; 32]> {
        Err(Error::Denied("Turn children require a history owner"))
    }

    /// Proof for this exact local finite Job in a page or as an anchor.
    /// Check the original writer alongside View and publication.
    fn finite_list_scope(
        &self,
        _ctx: &ToolContext,
        _provenance: &crate::job_host::FiniteJobProvenance,
        _grant: [u8; 32],
        _caller_writer_epoch: Option<u64>,
    ) -> Result<[u8; 32]> {
        Err(Error::Denied(
            "finite child listing unavailable for this router",
        ))
    }

    /// Resolve one control target exactly once on first admission. Returning
    /// None means the ref belongs to the finite Job owner instead.
    fn resolve_control_ref(&self, _ctx: &ToolContext, _reference: &str) -> Result<Option<String>> {
        Ok(None)
    }

    fn wake_recipient(&self, _ctx: &ToolContext) -> Result<Option<AgentWakeRecipient>> {
        Ok(None)
    }

    fn revalidate_wake_recipient(
        &self,
        _ctx: &ToolContext,
        _recipient: &AgentWakeRecipient,
    ) -> Result<()> {
        Err(Error::Denied("Agent wake recipient is unavailable"))
    }

    /// Route cancellation to a durable source before live finite-Job resolution.
    /// Equality proof for an exact, currently visible durable source leaf.
    fn source_leaf_version(&self, _ctx: &ToolContext, _reference: &str) -> Result<String> {
        Err(Error::Denied("finite source unavailable"))
    }

    fn cancel_source<'a>(
        &'a self,
        _ctx: &'a ToolContext,
        _reference: &'a str,
        _revision: Option<u64>,
    ) -> AgentJobFuture<'a> {
        Box::pin(async { Ok(None) })
    }
    /// Read a strong snapshot through the original durable owner.
    fn get_snapshot<'a>(
        &'a self,
        _ctx: &'a ToolContext,
        _reference: &'a str,
        _after: Option<&'a str>,
        _wait_ms: u64,
    ) -> AgentJobFuture<'a> {
        Box::pin(async { Ok(None) })
    }

    fn get<'a>(&'a self, ctx: &'a ToolContext, request: AgentJobGet) -> AgentJobFuture<'a>;
    fn read<'a>(&'a self, ctx: &'a ToolContext, request: AgentJobRead) -> AgentJobFuture<'a>;
    fn send<'a>(&'a self, ctx: &'a ToolContext, request: AgentJobSend) -> AgentJobFuture<'a>;
    fn cancel<'a>(&'a self, ctx: &'a ToolContext, request: AgentJobCancel) -> AgentJobFuture<'a>;

    /// Recipient-side admission for a source-owned factual event. The source
    /// commit already happened; rejection here must never rewrite it.
    fn admit_event<'a>(&'a self, _delivery: JobEventDelivery) -> AgentEventFuture<'a> {
        Box::pin(async { Err(Error::Denied("Agent wake recipient is unavailable")) })
    }

    /// Host-only drain of already-committed source events. This performs no
    /// source transition and grants no recipient authority.
    fn deliver_source_events<'a>(&'a self, _canonical_agent_ref: &'a str) -> AgentEventFuture<'a> {
        Box::pin(async { Ok(()) })
    }
}

/// Stable host composition slot shared across Agent rebuilds. Replacing the
/// router does not authorize anything: the newly installed router still has to
/// authenticate/authorize every ToolContext and target itself.
#[derive(Default)]
pub struct AgentJobRouterSlot {
    inner: RwLock<RouterRegistration>,
    finite_only: bool,
}

#[derive(Default)]
struct RouterRegistration {
    epoch: u64,
    current: Option<Arc<dyn AgentJobRouter>>,
}

impl RouterRegistration {
    fn matches(&self, epoch: u64, router: &Arc<dyn AgentJobRouter>) -> bool {
        self.epoch == epoch
            && self
                .current
                .as_ref()
                .is_some_and(|r| Arc::ptr_eq(r, router))
    }

    fn check(&self, epoch: u64, router: &Arc<dyn AgentJobRouter>) -> Result<()> {
        if self.matches(epoch, router) {
            Ok(())
        } else {
            Err(Error::Denied("Agent Job router registration changed"))
        }
    }
}

impl std::fmt::Debug for AgentJobRouterSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let installed = self
            .inner
            .read()
            .map(|guard| guard.current.is_some())
            .unwrap_or(true);
        f.debug_struct("AgentJobRouterSlot")
            .field("installed", &installed)
            .field("finite_only", &self.finite_only)
            .finish()
    }
}

impl AgentJobRouterSlot {
    /// Retain native layout and local finite Job custody without routing
    /// Agent/Turn requests, foreign Jobs or wakes. Replacement keeps this limit.
    pub fn finite_only(router: Arc<dyn AgentJobRouter>) -> Self {
        Self {
            inner: RwLock::new(RouterRegistration {
                epoch: 1,
                current: Some(router),
            }),
            finite_only: true,
        }
    }

    pub fn replace(&self, router: Arc<dyn AgentJobRouter>) -> Result<()> {
        self.install(Some(router))
    }

    pub fn clear(&self) -> Result<()> {
        self.install(None)
    }

    fn install(&self, router: Option<Arc<dyn AgentJobRouter>>) -> Result<()> {
        let mut state = self
            .inner
            .write()
            .map_err(|_| Error::Protocol("Agent Job router slot poisoned"))?;
        state.epoch = state
            .epoch
            .checked_add(1)
            .ok_or(Error::Limit("Agent Job router epochs exhausted"))?;
        let old = std::mem::replace(&mut state.current, router);
        drop(state);
        drop(old);
        Ok(())
    }

    fn registration(&self) -> Result<std::sync::RwLockReadGuard<'_, RouterRegistration>> {
        self.inner
            .read()
            .map_err(|_| Error::Protocol("Agent Job router slot poisoned"))
    }

    /// Whether Agent/Turn routing is enabled, not just local finite custody.
    pub fn is_installed(&self) -> Result<bool> {
        Ok(!self.finite_only && self.registration()?.current.is_some())
    }

    pub(crate) fn capture(&self) -> Result<(u64, Option<Arc<dyn AgentJobRouter>>)> {
        if self.finite_only {
            return Ok((self.registration()?.epoch, None));
        }
        self.capture_finite()
    }

    /// Only for native layout, finite publication and same-owner finite proofs.
    pub(crate) fn capture_finite(&self) -> Result<(u64, Option<Arc<dyn AgentJobRouter>>)> {
        let state = self.registration()?;
        Ok((state.epoch, state.current.clone()))
    }

    pub(crate) fn matches(&self, epoch: u64, router: &Arc<dyn AgentJobRouter>) -> Result<bool> {
        Ok(self.registration()?.matches(epoch, router))
    }

    pub(crate) fn hold_native_tool_layout(
        &self,
        ctx: &ToolContext,
        tool_root: Option<&std::path::Path>,
    ) -> Result<Option<Box<dyn Send>>> {
        self.with_native_tool_root(tool_root, |_, router, path| {
            router.hold_native_tool_layout(ctx, path)
        })
    }

    pub(crate) fn with_native_tool_root<T>(
        &self,
        tool_root: Option<&std::path::Path>,
        apply: impl FnOnce(u64, &Arc<dyn AgentJobRouter>, &std::path::Path) -> Result<T>,
    ) -> Result<Option<T>> {
        let (epoch, router) = self.capture_finite()?;
        match router {
            Some(router) => self.with_registration(epoch, &router, || {
                let tool_root = tool_root.ok_or(Error::Denied(
                    "routed native Tool requires a configured root",
                ))?;
                apply(epoch, &router, tool_root).map(Some)
            }),
            None if epoch == 0 => Ok(None),
            None => Err(Error::Denied("native Tool layout owner was removed")),
        }
    }

    /// Short native operation protected against clearing/replacing the router.
    /// The callback must not re-enter this slot.
    pub(crate) fn with_registration<T>(
        &self,
        epoch: u64,
        router: &Arc<dyn AgentJobRouter>,
        apply: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let state = self.registration()?;
        state.check(epoch, router)?;
        apply()
    }

    /// Fence a short native commit against clearing/replacing the router.
    /// Never wait behind a publisher while holding another authority fence.
    pub(crate) fn try_registration_guard(
        &self,
        epoch: u64,
        router: &Arc<dyn AgentJobRouter>,
    ) -> Result<impl Drop + '_> {
        let state = self.inner.try_read().map_err(|err| match err {
            std::sync::TryLockError::WouldBlock => Error::Conflict("Agent Job router is changing"),
            std::sync::TryLockError::Poisoned(_) => {
                Error::Protocol("Agent Job router slot poisoned")
            }
        })?;
        state.check(epoch, router)?;
        Ok(state)
    }

    pub(crate) fn current(&self) -> Result<Option<Arc<dyn AgentJobRouter>>> {
        Ok(self.capture()?.1)
    }

    pub fn deliver_source_events<'a>(
        &'a self,
        canonical_agent_ref: &'a str,
    ) -> AgentEventFuture<'a> {
        Box::pin(async move {
            if let Some(router) = self.current()? {
                router.deliver_source_events(canonical_agent_ref).await?;
            }
            Ok(())
        })
    }
}
