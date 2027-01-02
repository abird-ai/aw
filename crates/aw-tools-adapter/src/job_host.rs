//! AW binding for the shared canonical live-session JobManager.
//! The existing outer AW ToolStarted journal intent authorizes the Graph before
//! this host runs. Node lifecycle/results stay in the shared live manager; AW
//! creates no second workflow database and never resurrects Jobs after restart.
use crate::{
    agent_jobs::{AgentJobRouter, FiniteExposureOwner, FiniteProcessLayout, RoutedHandoff},
    exposure::{
        AgentTreeCursors, ExposureCursor, ExposureCursors, ExposureIndex, ExposureItem,
        FiniteOrigin, TurnTreeCursors,
    },
    native_filesystem::{
        ambient::AmbientRoot, direct_error, direct_limits, graph_output, parse_request, FileNode,
        FileObserver,
    },
    process, shell, Error, Result,
};
use aw_agent_core::tool::{ToolBindingAuthority, ToolBindingSnapshot, ToolCapabilitySnapshot};
#[cfg(test)]
use aw_agent_core::Tool as AgentTool;
use aw_agent_core::{
    CancellationToken, ExecutionOwnershipScope, PrincipalId, ToolContext, ToolOutput,
};
use aw_tools::{
    execution_ref::{
        AgentRef, ExecutionRef, ExecutionSegment, Handle, JobRef, NodeCoordinate,
        ResolvedExecutionRef,
    },
    execution_stop::StopReason,
    filesystem::{
        batch::{Graph, NodeTool, Status},
        job::NodeState,
        job_manager::{
            plan_graph, semantic_hash, Error as JobManagerError, FiniteJobKind, JobManager, Limits,
            NodePlan, NodePolicy, OutputAck, OutputOwner, OutputPage, OutputStream,
            ProcessSettlement, ReplayDecision, ReplayPersist, SemanticBudget, Snapshot,
            StartRequest, TaskAdmission,
        },
        runner::ProcessReleaseEvidence,
        schema::Tool as CoreTool,
        status::Primary,
    },
    job_event::{
        EventRuleSet, JobEventDelivery, JobEventKind, JobWakeMode, SourceEventBook,
        SubscriptionUpdate,
    },
    task_fence::TaskIdentity,
    ToolEffect as CoreEffect,
};
#[cfg(test)]
use base64::Engine as _;
use futures_util::{stream::FuturesUnordered, StreamExt};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    future::Future,
    ops::ControlFlow,
    pin::Pin,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
};

const NODE_WORK_BYTES: u64 = 64 * 1024 * 1024;
pub(crate) const SHELL_RESULT_BYTES: usize = 4 * 1024;

/// A node's causal scope follows its work, not the number of outstanding leases.
/// Only separately admitted work with no inherited scope may construct a Graph.
pub(crate) fn require_graph_constructor(ctx: &ToolContext) -> Result<()> {
    if ctx.execution_scope.is_some() {
        return Err(Error::Denied(
            "batch cannot start while this work is owned by an active Graph node",
        ));
    }
    Ok(())
}

/// Only a closed policy shares custody between the lane and the runner.
/// Taking the claim for settlement bars a late launch.
struct ProcessClaim(Mutex<Option<Box<dyn FiniteProcessLayout>>>);

impl ProcessClaim {
    fn claim(&self) -> Result<std::sync::MutexGuard<'_, Option<Box<dyn FiniteProcessLayout>>>> {
        self.0
            .lock()
            .map_err(|_| Error::Protocol("Process layout handoff poisoned"))
    }
}

enum ProcessAdmission {
    Local(crate::agent_jobs::FiniteProcessLaunch),
    Closed(Arc<ProcessClaim>),
}

type ProcessHandoff = RoutedHandoff<ProcessAdmission>;

impl ProcessHandoff {
    fn launch(self, launch: &mut dyn FnMut()) -> Result<()> {
        let _route = self.slot.try_registration_guard(self.epoch, &self.router)?;
        match self.admission {
            ProcessAdmission::Local(admit) => admit(launch),
            ProcessAdmission::Closed(claim) => {
                let mut guard = claim.claim()?;
                guard
                    .as_mut()
                    .ok_or(Error::Conflict("Process layout already settled"))?
                    .arm_with(launch)
            }
        }
    }
}

fn spawn_with_tool_binding(
    spawn: process::SpawnOnce<'_>,
    authority: &ToolBindingAuthority,
    actor: &PrincipalId,
    binding: &ToolBindingSnapshot,
    mut layout: Option<Box<dyn Send>>,
    handoff: Option<ProcessHandoff>,
) {
    // Refusal leaves the token unconsumed. Drop any untransferred pin outside
    // the Tool authority lock; its destructor takes the Store connection.
    let _ = authority.with_revalidated_binding(actor, binding, || {
        if let Some(handoff) = handoff {
            let mut token = Some(spawn);
            handoff.launch(&mut || {
                if let Some(spawn) = token.take() {
                    spawn.spawn_retaining(&mut layout);
                }
            })
        } else {
            spawn.spawn_retaining(&mut layout);
            Ok(())
        }
    });
}

/// Stop polling a partial initial write when the original Process needs to stop.
/// The managed wait still owns stop, reap and all physical release evidence.
async fn write_shell_input_until(
    write: impl Future<Output = Result<()>>,
    stop: Pin<&mut impl Future<Output = ()>>,
    deadline: tokio::time::Instant,
) -> ControlFlow<StopReason, Result<()>> {
    tokio::select! {
        biased;
        _ = stop => ControlFlow::Break(StopReason::Cancelled),
        _ = tokio::time::sleep_until(deadline) => ControlFlow::Break(StopReason::Timeout),
        result = write => ControlFlow::Continue(result),
    }
}

fn settle_process_layout(
    handoff: Option<Arc<ProcessClaim>>,
    evidence: Option<ProcessReleaseEvidence>,
) -> Result<()> {
    if let Some(handoff) = handoff {
        let claim = handoff
            .claim()?
            .take()
            .ok_or(Error::Conflict("Process layout already settled"))?;
        claim.settle(evidence)?;
    }
    Ok(())
}

struct ShellNodeResult {
    content: String,
    terminal: Option<aw_tools::filesystem::runner::ProcessTerminal>,
    status: Status,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FiniteJobProvenance {
    pub canonical_job_ref: String,
    pub original_agent_ref: String,
    pub original_turn: u64,
    pub initiating_actor: String,
}

pub(crate) struct FiniteJobListItem {
    /// A published position remains consumable after its status is retired.
    pub snapshot: Option<Snapshot>,
    pub after_cursor: String,
}

pub(crate) struct FiniteJobListPage {
    pub items: Vec<FiniteJobListItem>,
    pub next_cursor: Option<String>,
}

pub(crate) type FiniteProjection<T> =
    fn(&JobManager, &str) -> std::result::Result<T, JobManagerError>;

enum JobLookup {
    Direct,
    ListAnchor,
    PublishedPage,
}

struct ProjectedJob<T> {
    id: String,
    node: Option<usize>,
    value: T,
}

// A caller-selected anchor must not distinguish hidden from missing.
fn listed_owner<T>(lookup: std::result::Result<T, JobManagerError>) -> Result<Option<T>> {
    match lookup {
        Ok(value) => Ok(Some(value)),
        Err(JobManagerError::NotFound | JobManagerError::NotExposed) => Ok(None),
        Err(_) => Err(Error::Protocol("published finite Job owner is unavailable")),
    }
}

fn job_admission_error(error: JobManagerError) -> Error {
    match error {
        JobManagerError::Capacity => Error::Limit("live Job capacity exhausted"),
        JobManagerError::Busy => Error::Conflict("live Job admission is busy"),
        _ => Error::Protocol("live Job admission failed"),
    }
}

fn replay_state_error(error: JobManagerError) -> Error {
    match error {
        JobManagerError::Capacity => Error::Limit("live replay identity capacity exhausted"),
        JobManagerError::Busy => Error::Conflict("live replay identity is being claimed"),
        JobManagerError::ReplayMismatch => {
            Error::Denied("replay identity reused with different semantics")
        }
        JobManagerError::ReplayRejected => {
            Error::Conflict("replay identity rejected before execution")
        }
        JobManagerError::ReplayUnknown => {
            Error::Protocol("replay identity outcome unknown; do not retry automatically")
        }
        _ => Error::Protocol("live replay state failed"),
    }
}

pub(crate) struct GraphParallelism {
    max_width: usize,
    max_reads: AtomicUsize,
    allow_shell: AtomicBool,
    max_shell: AtomicUsize,
}
impl GraphParallelism {
    pub(crate) fn new(value: crate::LocalToolConcurrency) -> Result<Self> {
        let value = value.validate()?;
        Ok(Self {
            max_width: value.graph_width,
            max_reads: AtomicUsize::new(value.parallelism.max_parallel_reads),
            allow_shell: AtomicBool::new(value.parallelism.allow_parallel_shell),
            max_shell: AtomicUsize::new(value.parallelism.max_parallel_shell),
        })
    }

    pub(crate) fn max_width(&self) -> usize {
        self.max_width
    }

    pub(crate) fn apply(&self, value: aw_agent_core::ToolParallelism) {
        self.max_reads
            .store(value.max_parallel_reads, Ordering::Release);
        self.max_shell
            .store(value.max_parallel_shell, Ordering::Release);
        self.allow_shell
            .store(value.allow_parallel_shell, Ordering::Release);
    }

    fn width(&self, graph: &Graph) -> usize {
        let has_read = graph.steps().iter().any(|step| {
            step.tool
                .native()
                .is_some_and(|tool| tool.action() == aw_tools::filesystem::access::Action::Read)
        });
        let has_shell = graph.steps().iter().any(|step| step.tool.is_shell());
        let mut width = self.max_width;
        if has_read {
            width = width.min(self.max_reads.load(Ordering::Acquire));
        }
        if has_shell {
            width = width.min(if self.allow_shell.load(Ordering::Acquire) {
                self.max_shell.load(Ordering::Acquire)
            } else {
                1
            });
        }
        width.max(1)
    }
}

#[derive(Clone, Debug)]
pub struct PreparedJob {
    kind: FiniteJobKind,
    graph: Graph,
    plans: Vec<NodePlan>,
    task: TaskIdentity,
    semantic_hash: [u8; 32],
    width: usize,
}
impl PreparedJob {
    pub fn semantic_hash(&self) -> [u8; 32] {
        self.semantic_hash
    }

    fn replay_semantic_hash(&self, initial_wake: Option<(&str, &str, &EventRuleSet)>) -> [u8; 32] {
        let Some((recipient, authority_ref, rules)) = initial_wake else {
            return self.semantic_hash;
        };
        let mut hash = Sha256::new();
        hash.update(b"aw-job-constructor-semantic-v2\0");
        hash.update(self.semantic_hash);
        hash.update((recipient.len() as u64).to_le_bytes());
        hash.update(recipient.as_bytes());
        hash.update((authority_ref.len() as u64).to_le_bytes());
        hash.update(authority_ref.as_bytes());
        for rule in rules.as_slice() {
            let event = rule.event.as_str();
            let mode = rule.mode.as_str();
            hash.update((event.len() as u64).to_le_bytes());
            hash.update(event.as_bytes());
            hash.update((mode.len() as u64).to_le_bytes());
            hash.update(mode.as_bytes());
        }
        hash.finalize().into()
    }

    pub(crate) fn node_count(&self) -> usize {
        self.graph.steps().len()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct GraphAdmissionReservation {
    id: String,
    task: TaskIdentity,
    exposure_owner: crate::agent_jobs::FiniteExposureOwner,
    exposure_ref: String,
    exposed: bool,
}

impl GraphAdmissionReservation {
    pub(crate) fn id(&self) -> &str {
        &self.id
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdmissionDecision {
    New(String),
    Existing(String),
    Unknown,
}

#[derive(Default)]
struct JobEventState {
    sources: HashMap<String, SourceEventBook>,
    terminal_committed: HashSet<String>,
}

pub struct JobHost {
    manager: Arc<JobManager>,
    exposure: Arc<ExposureIndex>,
    agent_jobs: Arc<crate::agent_jobs::AgentJobRouterSlot>,
    graph_policy: Arc<crate::operation_router::GraphPolicyRouterSlot>,
    graph_host_tools: Arc<crate::operation_router::GraphHostToolSlot>,
    authority: ToolBindingAuthority,
    root: Option<AmbientRoot>,
    source_graph: Option<std::sync::Weak<dyn crate::native_filesystem::SourceGraphExecutor>>,
    session: String,
    branch: String,
    root_binding: [u8; 32],
    list_cursor_key: [u8; 32],
    agent_ref: Mutex<Option<AgentRef>>,
    transition_gate: Mutex<()>,
    control_gate: tokio::sync::Mutex<()>,
    events: Mutex<JobEventState>,
    process_inputs: Mutex<HashMap<(String, usize), process::ProcessInput>>,
    shells: shell::ShellRegistry,
    native_tools: Arc<Vec<CoreTool>>,
    parallelism: Arc<GraphParallelism>,
    tool_limits: crate::LocalToolLimits,
    max_graph_nodes: usize,
}

/// Retains the original async control queue outside authority commit guards.
pub(crate) struct PreparedCancelControl<'a> {
    host: &'a JobHost,
    _control: tokio::sync::MutexGuard<'a, ()>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CancelOutcome {
    Recorded { changed: bool, revision: u64 },
    CommittedWithoutSnapshot,
}

impl PreparedCancelControl<'_> {
    pub(crate) fn commit(
        self,
        id: &str,
        expected_revision: Option<u64>,
        committed: impl FnOnce(),
    ) -> Result<CancelOutcome> {
        // Subscription holds transition_gate before checking authority. Never
        // wait for it while an outer Tool/Actor authority fence is held.
        let _transition = self.host.try_transition()?;
        match self
            .host
            .commit_cancel_intent(id, expected_revision, committed)?
        {
            CancelIntentOutcome::Unchanged(before) => Ok(CancelOutcome::Recorded {
                changed: false,
                revision: before.sequence,
            }),
            CancelIntentOutcome::Accepted => Ok(match self.host.manager.get(id) {
                Ok(after) => CancelOutcome::Recorded {
                    changed: true,
                    revision: after.sequence,
                },
                Err(_) => CancelOutcome::CommittedWithoutSnapshot,
            }),
        }
    }
}

enum CancelIntentOutcome {
    Unchanged(Snapshot),
    Accepted,
}

/// One synchronous, original-manager cancellation. Only available inside the
/// registration and control fences held by the attached host.
pub struct FiniteCancelIntent<'a> {
    host: &'a JobHost,
    id: &'a str,
    runner: Option<&'a aw_agent_core::CancellationToken>,
}

impl FiniteCancelIntent<'_> {
    pub fn apply(self, expected_revision: Option<u64>) -> Result<bool> {
        let outcome = self
            .host
            .commit_cancel_intent(self.id, expected_revision, || {
                if let Some(runner) = self.runner {
                    runner.cancel();
                }
            })?;
        Ok(matches!(outcome, CancelIntentOutcome::Accepted))
    }
}

impl JobHost {
    pub(crate) fn with_cancel_intent<T>(
        &self,
        id: &str,
        runner: Option<&aw_agent_core::CancellationToken>,
        apply: impl FnOnce(FiniteCancelIntent<'_>) -> Result<T>,
    ) -> Result<T> {
        // Contention precedes the caller's durable claim, so the same key can retry.
        let _control = self
            .control_gate
            .try_lock()
            .map_err(|_| Error::Conflict("Job control is busy; retry cancellation"))?;
        let _transition = self.try_transition()?;
        apply(FiniteCancelIntent {
            host: self,
            id,
            runner,
        })
    }

    /// Called only under the original control and transition guards.
    fn commit_cancel_intent(
        &self,
        id: &str,
        expected_revision: Option<u64>,
        committed: impl FnOnce(),
    ) -> Result<CancelIntentOutcome> {
        let before = self
            .manager
            .get(id)
            .map_err(|_| Error::Denied("Job is not exposed or missing"))?;
        if expected_revision.is_some_and(|expected| expected != before.sequence) {
            return Err(Error::Conflict("stale Job revision"));
        }
        if before.journal_unknown {
            return Err(Error::Conflict(
                "Job effect is unknown; reconcile before cancellation",
            ));
        }
        if before.lifecycle != aw_tools::filesystem::job::Lifecycle::Running {
            return Ok(CancelIntentOutcome::Unchanged(before));
        }
        self.manager
            .compare_and_bump_revision(id, expected_revision)
            .map_err(|_| Error::Conflict("stale Job revision"))?;
        // The public revision is already reserved. Every later failure must
        // preserve uncertainty rather than claim a proven no-effect refusal.
        let sequence = self.transition_sequence(id).map_err(|_| {
            Error::Transport("Job cancellation outcome uncertain; inspect before retry")
        })?;
        self.manager
            .cancel(id, sequence, |_, _| Ok(()))
            .map_err(|_| {
                Error::Transport("Job cancellation outcome uncertain; inspect before retry")
            })?;
        committed();
        Ok(CancelIntentOutcome::Accepted)
    }
}

/// The hidden stdin capability is independent of model and transport tool grants.
pub(crate) fn input_capability(
    authority: &ToolBindingAuthority,
    actor: &PrincipalId,
) -> Result<ToolCapabilitySnapshot> {
    authority
        .permitted_capability_binding(
            actor,
            "process.input",
            &aw_agent_core::ToolSource::trusted_host(),
            &aw_agent_core::ToolEffect::Control,
        )
        .map_err(|_| Error::Denied("process.input authority is not live"))
}

/// One original stdin endpoint and queue reservation, prepared outside the
/// synchronous authority fences. The original control queue orders its reply.
pub(crate) struct PreparedSendControl<'a> {
    host: &'a JobHost,
    id: String,
    coordinate: usize,
    input: process::ProcessInput,
    pub(crate) binding: ToolBindingSnapshot,
    prepared: process::PreparedProcessInput,
    control: tokio::sync::MutexGuard<'a, ()>,
}

pub(crate) struct CommittedSendControl<'a> {
    completion: FiniteSendCompletion,
    _control: tokio::sync::MutexGuard<'a, ()>,
}

impl CommittedSendControl<'_> {
    pub(crate) async fn wait(self) -> Result<u64> {
        self.completion.wait().await
    }
}

/// After enqueue, only the original Process writer can confirm the write or EOF.
/// Its native revision and receiver outlive the live Job registration and grants.
pub struct FiniteSendCompletion {
    receipt: process::ProcessInputReceipt,
    revision: u64,
    executor: tokio::runtime::Handle,
}

impl FiniteSendCompletion {
    async fn wait(self) -> Result<u64> {
        self.receipt.wait().await?;
        Ok(self.revision)
    }

    /// Retain the original writer reply on its own executor even if a connection-local
    /// runtime stops. Runtime loss or a partial write leaves the existing claim uncertain.
    pub fn observe<T: Send + 'static>(
        self,
        finish: impl FnOnce(Option<u64>) -> T + Send + 'static,
    ) -> tokio::task::JoinHandle<T> {
        let owner = self.executor.clone();
        owner.spawn(async move { finish(self.wait().await.ok()) })
    }
}

/// A reserved slot in one original Process input queue, scoped to its commit fences.
pub struct FiniteSendIntent<'a> {
    host: &'a JobHost,
    id: &'a str,
    prepared: process::PreparedProcessInput,
    executor: tokio::runtime::Handle,
}

impl<'a> PreparedSendControl<'a> {
    pub(crate) fn check(&self, actor: &PrincipalId) -> Result<()> {
        let current = self.host.input_binding(actor, &self.id, self.coordinate)?;
        if current != self.binding {
            return Err(Error::Denied("Process input node authority changed"));
        }
        Ok(())
    }

    pub(crate) fn commit(self, expected_revision: Option<u64>) -> Result<CommittedSendControl<'a>> {
        let (completion, control) = self.with_intent(|intent| intent.commit(expected_revision))?;
        Ok(CommittedSendControl {
            completion,
            _control: control,
        })
    }

    pub(crate) fn with_intent<T>(
        self,
        record: impl FnOnce(FiniteSendIntent<'_>) -> Result<T>,
    ) -> Result<(T, tokio::sync::MutexGuard<'a, ()>)> {
        let _transition = self.host.try_transition()?;
        let inputs = self
            .host
            .process_inputs
            .try_lock()
            .map_err(|error| match error {
                std::sync::TryLockError::WouldBlock => {
                    Error::Conflict("Process input registry is busy")
                }
                std::sync::TryLockError::Poisoned(_) => {
                    Error::Protocol("Process input registry poisoned")
                }
            })?;
        if !inputs
            .get(&(self.id.clone(), self.coordinate))
            .is_some_and(|input| input.same_channel(&self.input))
        {
            return Err(Error::Denied("Original Process stdin is no longer open"));
        }
        let value = record(FiniteSendIntent {
            host: self.host,
            id: &self.id,
            prepared: self.prepared,
            executor: self.input.executor,
        })?;
        Ok((value, self.control))
    }
}

impl FiniteSendIntent<'_> {
    pub fn commit(self, expected_revision: Option<u64>) -> Result<FiniteSendCompletion> {
        let before = self
            .host
            .manager
            .get(self.id)
            .map_err(|_| Error::Denied("Process Job is not exposed or missing"))?;
        if expected_revision.is_some_and(|expected| expected != before.sequence) {
            return Err(Error::Conflict("stale Job revision"));
        }
        if before.journal_unknown {
            return Err(Error::Conflict(
                "Job effect is unknown; reconcile before input",
            ));
        }
        if before.lifecycle != aw_tools::filesystem::job::Lifecycle::Running {
            return Err(Error::Denied("Process Job is not running"));
        }
        let revision = self
            .host
            .manager
            .compare_and_bump_revision(self.id, expected_revision)
            .map_err(|_| Error::Conflict("Job input revision could not be reserved"))?;
        // From here the existing Process queue owns the request. A missing or
        // failed reply cannot prove that no bytes reached the child.
        Ok(FiniteSendCompletion {
            receipt: self.prepared.commit(),
            revision,
            executor: self.executor,
        })
    }
}

struct PreparedGraphNodeExecutor {
    host: Arc<JobHost>,
    ctx: ToolContext,
    id: String,
    coordinate: usize,
    cancellation: CancellationToken,
    files: FileObserver,
}

impl crate::operation_router::GraphNodeOriginalExecutor for PreparedGraphNodeExecutor {
    fn execute<'a>(&'a self) -> crate::operation_router::GraphNodeExecutionFuture<'a> {
        Box::pin(async move {
            self.host
                .execute_node_local(
                    &self.ctx,
                    &self.id,
                    self.coordinate,
                    self.cancellation.clone(),
                    &self.files,
                )
                .await
        })
    }
}

fn core_effect(effect: &aw_agent_core::ToolEffect) -> CoreEffect {
    match effect {
        aw_agent_core::ToolEffect::Read => CoreEffect::Read,
        aw_agent_core::ToolEffect::Write => CoreEffect::Write,
        aw_agent_core::ToolEffect::Process => CoreEffect::Process,
        aw_agent_core::ToolEffect::Control => CoreEffect::Control,
        aw_agent_core::ToolEffect::Unknown => CoreEffect::Unknown,
    }
}

pub(crate) fn binding_hash(actor: &PrincipalId, binding: &ToolBindingSnapshot) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(b"aw-tools-adapter-job-authority-v1\0");
    for part in [
        actor.as_str(),
        binding.name.as_str(),
        binding.source.kind_label(),
        binding.source.id.as_str(),
        binding.execution_site.as_str(),
    ] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part.as_bytes());
    }
    hash.update(binding.registry_revision.to_le_bytes());
    hash.update(binding.authority_revision.to_le_bytes());
    hash.update(binding.source.epoch.to_le_bytes());
    hash.update([match binding.effect {
        aw_agent_core::ToolEffect::Read => 0,
        aw_agent_core::ToolEffect::Write => 1,
        aw_agent_core::ToolEffect::Process => 2,
        aw_agent_core::ToolEffect::Control => 3,
        aw_agent_core::ToolEffect::Unknown => 4,
    }]);
    hash.finalize().into()
}

fn source_graph_authority_hash(
    actor: &PrincipalId,
    constructor: &ToolBindingSnapshot,
    peer: [u8; 32],
) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(b"aw-source-graph-node-authority-v1\0");
    hash.update(binding_hash(actor, constructor));
    hash.update(peer);
    hash.finalize().into()
}

fn new_job_id() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| Error::Config("OS randomness unavailable".into()))?;
    Ok(format!(
        "j{}",
        bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    ))
}

fn graph_arguments_are_semantic(arguments: &Value) -> bool {
    // `parallel` is an AW top-level scheduler hint. Graph dependency syntax
    // already owns concurrency, so accepting it here would create ignored
    // input that changes replay fingerprints without changing execution.
    arguments.get("parallel").is_none()
}

fn error_result(tool: CoreTool, error: Error) -> (ToolOutput, Status) {
    let detail = aw_tools::task::bounded_task_error(error.to_string());
    let ambiguous = tool.action() != aw_tools::filesystem::access::Action::Read
        && matches!(
            error,
            Error::Io(_) | Error::Protocol(_) | Error::Cancelled | Error::Timeout
        );
    let primary = if ambiguous {
        Primary::Unknown
    } else {
        Primary::Fail
    };
    (
        ToolOutput::error(format!("{} {detail}", primary.as_str())),
        Status {
            primary,
            more: false,
            incomplete: false,
        },
    )
}

fn direct_error_result(
    error: aw_tools::filesystem::direct::Error<aw_platform::scoped_fs::ScopedError>,
) -> (ToolOutput, Status) {
    let status = aw_tools::filesystem::direct::graph_error_status(&error);
    let detail = aw_tools::task::bounded_task_error(direct_error(error).to_string());
    (
        ToolOutput::error(format!("{} {detail}", status.primary.as_str())),
        status,
    )
}

struct ConstructorWake<'a> {
    actor: &'a PrincipalId,
    id: &'a str,
    recipient_ref: &'a str,
    recipient_authority_ref: &'a str,
    rules: EventRuleSet,
}

pub(crate) struct InitialWakeAdmissionRequest<'a> {
    pub(crate) prepared: PreparedJob,
    pub(crate) namespace: &'a str,
    pub(crate) request_id: &'a str,
    pub(crate) reserve_exposed: bool,
    pub(crate) actor: &'a PrincipalId,
    pub(crate) recipient_ref: &'a str,
    pub(crate) recipient_authority_ref: &'a str,
    pub(crate) rules: EventRuleSet,
}

pub(crate) struct JobHostConfig {
    pub session: String,
    pub branch: String,
    pub tool_limits: crate::LocalToolLimits,
    pub shells: shell::ShellRegistry,
    pub native_tools: Arc<Vec<CoreTool>>,
    pub parallelism: Arc<GraphParallelism>,
    pub exposure: Arc<ExposureIndex>,
    pub agent_jobs: Arc<crate::agent_jobs::AgentJobRouterSlot>,
    pub graph_policy: Arc<crate::operation_router::GraphPolicyRouterSlot>,
    pub graph_host_tools: Arc<crate::operation_router::GraphHostToolSlot>,
    pub max_graph_nodes: usize,
}

impl JobHost {
    pub fn new(
        root: Arc<aw_platform::scoped_fs::Root>,
        authority: ToolBindingAuthority,
        session: impl Into<String>,
        branch: impl Into<String>,
        limits: Limits,
    ) -> Result<Self> {
        Self::new_with_config(
            root,
            authority,
            JobHostConfig {
                session: session.into(),
                branch: branch.into(),
                tool_limits: crate::LocalToolLimits {
                    jobs: limits,
                    ..Default::default()
                },
                shells: shell::ShellRegistry::default(),
                native_tools: Arc::new(CoreTool::GRAPH_NATIVE.to_vec()),
                parallelism: Arc::new(GraphParallelism::new(
                    crate::LocalToolConcurrency::default(),
                )?),
                exposure: Arc::new(ExposureIndex::new(limits.max_retained_jobs)?),
                agent_jobs: Arc::new(crate::agent_jobs::AgentJobRouterSlot::default()),
                graph_policy: Arc::new(crate::operation_router::GraphPolicyRouterSlot::default()),
                graph_host_tools: Arc::new(crate::operation_router::GraphHostToolSlot::default()),
                max_graph_nodes: aw_tools::filesystem::batch::MAX_OPS,
            },
        )
    }

    pub(crate) fn new_with_config(
        root: Arc<aw_platform::scoped_fs::Root>,
        authority: ToolBindingAuthority,
        config: JobHostConfig,
    ) -> Result<Self> {
        Self::new_with_optional_root(Some(root.into()), None, authority, config)
    }

    pub(crate) fn new_with_optional_root(
        root: Option<AmbientRoot>,
        source_graph: Option<std::sync::Weak<dyn crate::native_filesystem::SourceGraphExecutor>>,
        authority: ToolBindingAuthority,
        config: JobHostConfig,
    ) -> Result<Self> {
        let JobHostConfig {
            session,
            branch,
            tool_limits,
            shells,
            native_tools,
            parallelism,
            exposure,
            agent_jobs,
            graph_policy,
            graph_host_tools,
            max_graph_nodes,
        } = config;
        for value in [&session, &branch] {
            if value.is_empty() || value.len() > 256 || value.chars().any(char::is_control) {
                return Err(Error::Config("invalid Job Session/branch identity".into()));
            }
        }
        if !(1..=aw_tools::filesystem::batch::MAX_OPS).contains(&max_graph_nodes) {
            return Err(Error::Config(
                "Job Graph node ceiling exceeds the shared safety maximum".into(),
            ));
        }
        if (root.is_none() && source_graph.is_none() && !native_tools.is_empty())
            || (source_graph.is_some() && (root.is_some() || native_tools.is_empty()))
            || native_tools.iter().any(|tool| !tool.graph_eligible())
        {
            return Err(Error::Config(
                "Job native registry contains a direct-only filesystem tool".into(),
            ));
        }
        let mut hash = Sha256::new();
        hash.update(b"aw-tools-adapter-native-runtime-v1\0");
        hash.update((session.len() as u64).to_le_bytes());
        hash.update(session.as_bytes());
        hash.update((branch.len() as u64).to_le_bytes());
        hash.update(branch.as_bytes());
        let root_binding = hash.finalize().into();
        let mut list_cursor_key = [0; 32];
        getrandom::fill(&mut list_cursor_key)
            .map_err(|_| Error::Config("OS randomness unavailable".into()))?;
        Ok(Self {
            manager: Arc::new(
                JobManager::new(tool_limits.jobs)
                    .map_err(|_| Error::Config("invalid shared JobManager limits".into()))?,
            ),
            exposure,
            agent_jobs,
            graph_policy,
            graph_host_tools,
            authority,
            root,
            source_graph,
            session,
            branch,
            root_binding,
            list_cursor_key,
            agent_ref: Mutex::new(None),
            transition_gate: Mutex::new(()),
            control_gate: tokio::sync::Mutex::new(()),
            events: Mutex::new(JobEventState::default()),
            process_inputs: Mutex::new(HashMap::new()),
            shells,
            native_tools,
            parallelism,
            tool_limits,
            max_graph_nodes,
        })
    }

    fn try_transition(&self) -> Result<std::sync::MutexGuard<'_, ()>> {
        self.transition_gate
            .try_lock()
            .map_err(|error| match error {
                std::sync::TryLockError::WouldBlock => {
                    Error::Conflict("Job transition is in progress")
                }
                std::sync::TryLockError::Poisoned(_) => {
                    Error::Protocol("Job transition gate poisoned")
                }
            })
    }

    pub fn manager(&self) -> &Arc<JobManager> {
        &self.manager
    }

    fn finite_terminal_mode(mode: JobWakeMode) -> Result<JobWakeMode> {
        match mode {
            JobWakeMode::Auto | JobWakeMode::Queue => Ok(JobWakeMode::Queue),
            JobWakeMode::Steer | JobWakeMode::Interrupt => Err(Error::Denied(
                "finite result/settled wake supports only auto or queue until attention-capable control is captured",
            )),
        }
    }

    fn install_constructor_wake(&self, request: ConstructorWake<'_>) -> Result<SubscriptionUpdate> {
        let _transition = self
            .transition_gate
            .lock()
            .map_err(|_| Error::Protocol("Job transition gate poisoned"))?;
        let ConstructorWake {
            actor,
            id,
            recipient_ref,
            recipient_authority_ref,
            rules,
        } = request;
        if !self.payload_authorized(actor, id) {
            return Err(Error::Denied("Job subscription source is not authorized"));
        }
        for rule in rules.as_slice() {
            match rule.event {
                JobEventKind::Result | JobEventKind::Settled => {
                    Self::finite_terminal_mode(rule.mode)?;
                }
                JobEventKind::Attention => {
                    return Err(Error::Denied(
                        "finite Job source does not expose attention events",
                    ))
                }
            }
        }
        if let (Some(result), Some(settled)) = (
            rules.get(JobEventKind::Result),
            rules.get(JobEventKind::Settled),
        ) {
            if Self::finite_terminal_mode(result)? != Self::finite_terminal_mode(settled)? {
                return Err(Error::Denied(
                    "same terminal checkpoint cannot request incompatible wake modes",
                ));
            }
        }
        let canonical = self.execution_ref(id, None)?.canonical();
        let mut events = self
            .events
            .lock()
            .map_err(|_| Error::Protocol("Job event source state poisoned"))?;
        events
            .sources
            .entry(canonical)
            .or_default()
            .replace(recipient_ref, recipient_authority_ref, rules)
            .map_err(Error::Denied)
    }

    pub(crate) fn commit_finite_terminal_events(&self, id: &str) -> Result<Vec<JobEventDelivery>> {
        let _transition = self
            .transition_gate
            .lock()
            .map_err(|_| Error::Protocol("Job transition gate poisoned"))?;
        let snapshot = self
            .manager
            .runtime_snapshot(id)
            .map_err(|_| Error::Denied("Job event source is unavailable"))?;
        if !snapshot.is_known_terminal() {
            return Ok(Vec::new());
        }
        let canonical = self.execution_ref(id, None)?.canonical();
        let mut events = self
            .events
            .lock()
            .map_err(|_| Error::Protocol("Job event source state poisoned"))?;
        if !events.terminal_committed.insert(canonical.clone()) {
            return Ok(Vec::new());
        }
        let deliveries = events
            .sources
            .entry(canonical.clone())
            .or_default()
            .commit(&canonical, &[JobEventKind::Result, JobEventKind::Settled])
            .map_err(Error::Denied)?;
        events.sources.remove(&canonical);
        Ok(deliveries)
    }

    /// Exposure and settlement may arrive in either order (foreground timeout
    /// promotion can race a fast exit). Check the original host on both paths.
    fn publish_settled_if_exposed(&self, id: &str) -> Result<()> {
        let (epoch, router) = self.agent_jobs.capture_finite()?;
        let Some(router) = router else { return Ok(()) };
        let snapshot = self
            .manager
            .runtime_snapshot(id)
            .map_err(|_| Error::Denied("finite Event source is unavailable"))?;
        if !snapshot.is_known_terminal() {
            return Ok(());
        }
        let (owner, reference) = self.finite_exposure_for_id(id)?;
        if self
            .exposure
            .is_list_publication(id, self.finite_origin(&reference, Some(epoch)))?
        {
            router.settle_finite(&owner, &reference)?;
        }
        Ok(())
    }

    pub(crate) async fn deliver_finite_terminal_events(&self, id: &str) -> Result<()> {
        // Creator continuations keep their own bounded wake authority, even if
        // the Store is temporarily unavailable for system Event publication.
        let publication = self.publish_settled_if_exposed(id);
        let deliveries = match self.commit_finite_terminal_events(id) {
            Ok(deliveries) => deliveries,
            Err(error) => return Err(error),
        };
        if deliveries.is_empty() {
            return publication;
        }
        let Ok(Some(router)) = self.agent_jobs.current() else {
            return publication;
        };
        for delivery in deliveries {
            // Source commitment is already factual. Receiver revocation or
            // admission failure suppresses future work without rewriting it.
            let _ = router.admit_event(delivery).await;
        }
        publication
    }

    pub(crate) fn bind_execution_owner(&self, ctx: &ToolContext) -> Result<AgentRef> {
        let binding = ctx
            .execution_owner
            .as_ref()
            .ok_or(Error::Denied("Job execution requires a bound Agent owner"))?;
        if ctx.scope.is_some()
            && (binding.session_id() != self.session || binding.branch_id() != self.branch)
        {
            return Err(Error::Denied(
                "Job execution owner differs from the bound Session/branch",
            ));
        }
        self.bind_agent_ref(binding)
    }

    pub(crate) fn bind_agent_ref(
        &self,
        binding: &aw_agent_core::AgentExecutionBinding,
    ) -> Result<AgentRef> {
        let parsed = ExecutionRef::parse(binding.canonical_ref())
            .map_err(|_| Error::Denied("invalid canonical Agent execution owner"))?;
        let resolved = parsed
            .resolve(None, None)
            .map_err(|_| Error::Denied("invalid canonical Agent execution owner"))?;
        if !resolved.suffix().is_empty() || resolved.canonical() != binding.canonical_ref() {
            return Err(Error::Denied("Job execution owner must be an Agent root"));
        }
        let owner = resolved.agent_ref().clone();
        let mut current = self
            .agent_ref
            .lock()
            .map_err(|_| Error::Protocol("Job Agent owner binding poisoned"))?;
        match current.as_ref() {
            None => *current = Some(owner.clone()),
            Some(bound) if bound == &owner => {}
            Some(_) => {
                return Err(Error::Conflict(
                    "live Job namespace cannot be rebound to another Agent",
                ))
            }
        }
        Ok(owner)
    }

    fn bound_agent_ref(&self) -> Result<AgentRef> {
        self.agent_ref
            .lock()
            .map_err(|_| Error::Protocol("Job Agent owner binding poisoned"))?
            .clone()
            .ok_or(Error::Denied("Job namespace has no bound Agent owner"))
    }

    fn finite_exposure_identity(
        &self,
        id: &str,
        task: &TaskIdentity,
    ) -> Result<(crate::agent_jobs::FiniteExposureOwner, String)> {
        let agent = self.bound_agent_ref()?;
        if task.session != self.session || task.branch != self.branch {
            return Err(Error::Denied(
                "finite Job exposure task differs from bound Session",
            ));
        }
        let owner = crate::agent_jobs::FiniteExposureOwner {
            canonical_agent_ref: agent.canonical(),
            actor: task.actor.clone(),
            session_id: task.session.clone(),
            branch_id: task.branch.clone(),
        };
        let reference = ResolvedExecutionRef::new(
            agent,
            vec![
                ExecutionSegment::Turn(
                    Handle::new(task.turn_id.to_string())
                        .map_err(|_| Error::Protocol("invalid Job Turn handle"))?,
                ),
                ExecutionSegment::Job(
                    Handle::new(id.to_owned())
                        .map_err(|_| Error::Protocol("invalid Job handle"))?,
                ),
            ],
        )
        .map_err(|_| Error::Protocol("cannot construct finite Job exposure ref"))?
        .canonical();
        Ok((owner, reference))
    }

    fn finite_exposure_for_id(
        &self,
        id: &str,
    ) -> Result<(crate::agent_jobs::FiniteExposureOwner, String)> {
        let task = self
            .manager
            .task_binding(id)
            .map_err(|_| Error::Denied("Job routing identity is unavailable"))?;
        self.finite_exposure_identity(id, &task)
    }

    fn with_finite_layout_owner<T>(
        &self,
        id: &str,
        apply: impl FnOnce(u64, &Arc<dyn AgentJobRouter>, &FiniteExposureOwner, &str) -> Result<T>,
    ) -> Result<Option<T>> {
        let (epoch, router) = self.agent_jobs.capture_finite()?;
        if epoch == 0 {
            return Ok(None);
        }
        let (owner, reference) = self.finite_exposure_for_id(id)?;
        self.check_finite_origin(id, &reference, router.as_ref().map(|_| epoch))?;
        match router {
            Some(router) => self.agent_jobs.with_registration(epoch, &router, || {
                apply(epoch, &router, &owner, &reference).map(Some)
            }),
            None => Ok(None),
        }
    }

    fn reserve_finite_exposure(
        &self,
        id: &str,
        task: &TaskIdentity,
    ) -> Result<(crate::agent_jobs::FiniteExposureOwner, String)> {
        let identity = self.finite_exposure_identity(id, task)?;
        let (epoch, router) = self.agent_jobs.capture_finite()?;
        let origin = self.finite_origin(&identity.1, router.as_ref().map(|_| epoch));
        self.exposure.reserve_finite(id, origin)?;
        if let Some(router) = router {
            if let Err(error) = router.reserve_finite(
                &identity.0,
                &identity.1,
                self.tool_limits.jobs.max_retained_jobs,
            ) {
                let _ = self.exposure.release_unpublished_finite(id, origin);
                return Err(error);
            }
        }
        Ok(identity)
    }

    fn publish_finite_exposure(&self, id: &str) -> Result<()> {
        let (owner, reference) = self.finite_exposure_for_id(id)?;
        let (epoch, router) = self.agent_jobs.capture_finite()?;
        let origin = self.finite_origin(&reference, router.as_ref().map(|_| epoch));
        // Never send a reservation to a different Store (including slot ABA).
        self.exposure.check_reservation(id, origin)?;
        if let Some(router) = router {
            router.publish_finite(&owner, &reference)?;
        }
        self.exposure.publish_finite(id, origin)?;
        self.publish_settled_if_exposed(id)
    }

    fn release_unpublished_finite_exposure(
        &self,
        id: &str,
        owner: &crate::agent_jobs::FiniteExposureOwner,
        reference: &str,
    ) -> Result<()> {
        let Some(original_epoch) = self
            .exposure
            .release_unpublished_finite(id, self.finite_origin(reference, None))?
        else {
            return Ok(());
        };
        let (epoch, router) = self.agent_jobs.capture_finite()?;
        let router = router
            .filter(|_| epoch == original_epoch)
            .ok_or(Error::Denied("finite Job reservation router changed"))?;
        router.release_unpublished_finite(owner, reference)
    }

    fn discard_unstarted_with_exposure(&self, id: &str) -> Result<()> {
        let (owner, reference) = self.finite_exposure_for_id(id)?;
        self.manager
            .discard_unstarted(id)
            .map_err(|_| Error::Protocol("provisional Job cleanup failed"))?;
        if let Ok(mut events) = self.events.lock() {
            events.sources.remove(&reference);
            events.terminal_committed.remove(&reference);
        }
        self.release_unpublished_finite_exposure(id, &owner, &reference)
    }

    fn finite_origin(&self, reference: &str, route: Option<u64>) -> FiniteOrigin {
        FiniteOrigin::new(&self.list_cursor_key, reference, route)
    }

    pub(crate) fn check_finite_origin(
        &self,
        id: &str,
        canonical: &str,
        epoch: Option<u64>,
    ) -> Result<()> {
        self.exposure
            .check_reservation(id, self.finite_origin(canonical, epoch))
    }

    pub(crate) fn is_list_publication(
        &self,
        owner: &aw_agent_core::AgentExecutionBinding,
        epoch: u64,
        reference: &str,
    ) -> Result<bool> {
        const UNAVAILABLE: Error = Error::Denied("target finite Job publication unavailable");
        let resolved = ExecutionRef::parse(reference)
            .and_then(|r| r.resolve(None, None))
            .map_err(|_| UNAVAILABLE)?;
        let [ExecutionSegment::Turn(_), ExecutionSegment::Job(job)] = resolved.suffix() else {
            return Err(UNAVAILABLE);
        };
        if resolved.agent_ref().canonical() != owner.canonical_ref()
            || resolved.canonical() != reference
        {
            return Err(UNAVAILABLE);
        }
        self.exposure
            .is_list_publication(job.as_str(), self.finite_origin(reference, Some(epoch)))
    }

    /// A missing manager row means retirement only on the host that published
    /// this exact Store ref. Foreign routes also require their original epoch.
    pub(crate) fn require_list_publication<'a>(
        &self,
        reference: &'a str,
        epoch: Option<u64>,
    ) -> Result<&'a str> {
        let (_, id) = reference
            .rsplit_once("/j:")
            .ok_or(Error::Denied("invalid finite publication"))?;
        if !self
            .exposure
            .is_list_publication(id, self.finite_origin(reference, epoch))?
        {
            return Err(Error::Conflict(
                "finite Job publication pending; retry page",
            ));
        }
        Ok(id)
    }

    pub(crate) fn check_list_lookahead(&self, reference: &str, epoch: Option<u64>) -> Result<()> {
        let id = self.require_list_publication(reference, epoch)?;
        match self.manager.check_exposed(id) {
            Ok(()) | Err(JobManagerError::NotFound) => Ok(()),
            Err(JobManagerError::NotExposed) => Err(Error::Conflict(
                "published finite Job is not yet exposed; retry page",
            )),
            Err(_) => Err(Error::Protocol("published finite Job owner is unavailable")),
        }
    }

    /// Bind foreign-list continuations to this observing host and router slot.
    pub(crate) fn routed_list_fingerprint(&self, grant: [u8; 32], epoch: u64) -> [u8; 32] {
        let mut hash = Sha256::new();
        hash.update(b"aw-routed-list-observer-v1\0");
        hash.update(self.list_cursor_key);
        hash.update(grant);
        hash.update(epoch.to_le_bytes());
        hash.finalize().into()
    }

    pub fn jobs_list_authority_fingerprint(&self, actor: &PrincipalId) -> Result<[u8; 32]> {
        let binding = self
            .authority
            .permitted_binding(actor, "jobs_list")
            .map_err(|_| Error::Denied("jobs_list authority is not live"))?;
        Ok(binding_hash(actor, &binding))
    }

    pub fn job_ref(&self, id: &str, node: Option<usize>) -> Result<JobRef> {
        let job = Handle::new(id.to_owned()).map_err(|_| Error::Protocol("invalid Job handle"))?;
        let node = match node {
            Some(node) => Some(
                u32::try_from(node)
                    .ok()
                    .and_then(|value| NodeCoordinate::new(value).ok())
                    .ok_or(Error::Denied("Job node coordinate is invalid"))?,
            ),
            None => None,
        };
        Ok(JobRef::new(job, node))
    }

    pub fn execution_ref(&self, id: &str, node: Option<usize>) -> Result<ResolvedExecutionRef> {
        let task = self
            .manager
            .task_binding(id)
            .map_err(|_| Error::Denied("Job routing identity is unavailable"))?;
        let mut suffix = vec![
            ExecutionSegment::Turn(
                Handle::new(task.turn_id.to_string())
                    .map_err(|_| Error::Protocol("invalid Job Turn handle"))?,
            ),
            ExecutionSegment::Job(
                Handle::new(id.to_owned()).map_err(|_| Error::Protocol("invalid Job handle"))?,
            ),
        ];
        if let Some(node) = node {
            let node = u32::try_from(node)
                .ok()
                .and_then(|value| NodeCoordinate::new(value).ok())
                .ok_or(Error::Denied("Job node coordinate is invalid"))?;
            suffix.push(ExecutionSegment::Node(node));
        }
        ResolvedExecutionRef::new(self.bound_agent_ref()?, suffix)
            .map_err(|_| Error::Protocol("cannot construct canonical Job ref"))
    }

    pub fn finite_job_provenance(&self, id: &str) -> Result<FiniteJobProvenance> {
        let task = self
            .manager
            .task_binding(id)
            .map_err(|_| Error::Denied("Job routing identity is unavailable"))?;
        self.provenance_for_task(id, &task)
    }

    pub(crate) fn list_job_provenance(&self, id: &str) -> Result<Option<FiniteJobProvenance>> {
        listed_owner(self.manager.task_binding(id))?
            .map(|task| self.provenance_for_task(id, &task))
            .transpose()
    }

    pub(crate) fn provenance_for_task(
        &self,
        id: &str,
        task: &TaskIdentity,
    ) -> Result<FiniteJobProvenance> {
        if task.turn_id == 0 {
            return Err(Error::Denied(
                "finite Job provenance differs from bound Agent task identity",
            ));
        }
        let (owner, canonical_job_ref) = self.finite_exposure_identity(id, task)?;
        Ok(FiniteJobProvenance {
            canonical_job_ref,
            original_agent_ref: owner.canonical_agent_ref,
            original_turn: task.turn_id,
            initiating_actor: owner.actor,
        })
    }

    pub fn resolve_job_ref(&self, requested: &str) -> Result<(String, Option<usize>)> {
        let job = self
            .project_job(requested, JobLookup::Direct, JobManager::check_exposed)?
            .ok_or(Error::Denied("Job is not exposed or missing"))?;
        Ok((job.id, job.node))
    }

    /// Resolve a caller-selected finite anchor. A hidden Job appears missing.
    pub(crate) fn list_job_snapshot(&self, requested: &str) -> Result<Option<Snapshot>> {
        Ok(self
            .project_job(requested, JobLookup::ListAnchor, JobManager::get)?
            .map(|job| job.value))
    }

    /// Only for a finite row from an authorized Store page, never a caller's anchor.
    /// Publication can precede manager exposure; retry without consuming that row.
    pub(crate) fn list_published_job_snapshot(&self, reference: &str) -> Result<Option<Snapshot>> {
        Ok(self
            .project_job(reference, JobLookup::PublishedPage, JobManager::get)?
            .map(|job| job.value))
    }

    /// Recover the original Task provenance for either an identity row or a status row.
    pub(crate) fn list_published_finite<T>(
        &self,
        reference: &str,
        project: FiniteProjection<T>,
    ) -> Result<Option<(T, FiniteJobProvenance)>> {
        let Some(job) = self.project_job(reference, JobLookup::PublishedPage, project)? else {
            return Ok(None);
        };
        Ok(self
            .list_job_provenance(&job.id)?
            .map(|provenance| (job.value, provenance)))
    }

    // Flat handles are local. Qualified refs must also match the original
    // Agent and Turn, but a hidden Task must never disclose a Turn mismatch.
    fn project_job<T>(
        &self,
        requested: &str,
        source: JobLookup,
        project: impl FnOnce(&JobManager, &str) -> std::result::Result<T, JobManagerError>,
    ) -> Result<Option<ProjectedJob<T>>> {
        let resolved;
        let (id, node, expected_turn) = if let Ok((id, node)) = JobRef::parse_parts(requested) {
            (id, node, None)
        } else {
            let parsed = ExecutionRef::parse(requested)
                .map_err(|_| Error::Denied("invalid execution ref"))?;
            let owner = self.bound_agent_ref()?;
            resolved = parsed
                .resolve(Some(&owner), None)
                .map_err(|_| Error::Denied("execution ref needs unavailable context"))?;
            if resolved.agent_ref() != &owner {
                return Err(Error::Denied("Job ref is outside the current Agent"));
            }
            match resolved.suffix() {
                [ExecutionSegment::Turn(turn), ExecutionSegment::Job(job)] => {
                    (job.as_str(), None, Some(turn.as_str()))
                }
                [ExecutionSegment::Turn(turn), ExecutionSegment::Job(job), ExecutionSegment::Node(node)] => {
                    (job.as_str(), Some(*node), Some(turn.as_str()))
                }
                _ => {
                    return Err(Error::Denied(
                        "finite Job ref must be j:<job>[/n:<coordinate>]",
                    ))
                }
            }
        };
        if node.is_some() && !matches!(source, JobLookup::Direct) {
            return Err(Error::Protocol(
                "jobs_list durable index contains descendant ref",
            ));
        }
        let projection = match (source, project(&self.manager, id)) {
            (_, Ok(value)) => Ok(value),
            (JobLookup::PublishedPage, Err(JobManagerError::NotExposed)) => Err(Error::Conflict(
                "published finite Job is not yet exposed; retry page",
            )),
            (JobLookup::Direct, Err(_)) => {
                return Err(Error::Denied("Job is not exposed or missing"))
            }
            (_, Err(error)) => return listed_owner(Err(error)),
        };
        // Verify even a pending Store publication belongs to the referenced Turn.
        if let Some(expected_turn) = expected_turn {
            let Some(task) = listed_owner(self.manager.task_binding(id))? else {
                return Ok(None);
            };
            if expected_turn != task.turn_id.to_string() {
                return Err(Error::Denied("Job ref Turn does not match retained Job"));
            }
        }
        Ok(Some(ProjectedJob {
            id: id.to_owned(),
            node: node.map(|n| n.get() as usize),
            value: projection?,
        }))
    }

    pub(crate) fn agent_tree_cursors(
        &self,
        canonical_agent: &str,
        grant: &[u8; 32],
    ) -> AgentTreeCursors {
        AgentTreeCursors::new(&self.list_cursor_key, canonical_agent, grant)
    }

    pub(crate) fn turn_tree_cursors(
        &self,
        canonical_turn: &str,
        grant: &[u8; 32],
    ) -> TurnTreeCursors {
        TurnTreeCursors::new(&self.list_cursor_key, canonical_turn, grant)
    }

    pub(crate) fn finite_list_cursors(
        &self,
        traversal: crate::jobs_list::FiniteTraversal,
        id: &str,
        canonical: &str,
        grant: &[u8; 32],
        durable: Option<[u8; 32]>,
    ) -> Result<ExposureCursors> {
        Ok(ExposureCursors::new(&self.list_cursor_key, grant).finite(
            traversal,
            canonical,
            self.exposure.finite_publication(id, durable.is_some())?,
            durable,
        ))
    }

    fn with_list_page<T>(
        &self,
        actor: &PrincipalId,
        cursor: Option<&str>,
        limit: usize,
        project: impl FnOnce(&ExposureCursors, Vec<ExposureItem>, Option<ExposureCursor>) -> Result<T>,
    ) -> Result<T> {
        let grant = self.jobs_list_authority_fingerprint(actor)?;
        let scope = ExposureCursors::new(&self.list_cursor_key, &grant);
        let cursor = cursor.map(|encoded| scope.decode(encoded)).transpose()?;
        let (items, next) = self.exposure.list(cursor.as_ref(), limit)?;
        let result = project(&scope, items, next);
        if self.jobs_list_authority_fingerprint(actor)? != grant {
            return Err(Error::Denied(
                "jobs_list authority changed during projection",
            ));
        }
        result
    }

    pub fn list_jobs(
        &self,
        actor: &PrincipalId,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<(Vec<Snapshot>, Option<String>)> {
        self.with_list_page(actor, cursor, limit, |scope, items, next| {
            let mut jobs = Vec::with_capacity(items.len());
            for item in items {
                let snapshot = listed_owner(self.manager.get(&item.id))?
                    .ok_or(Error::Protocol("published finite Job owner is unavailable"))?;
                jobs.push(snapshot);
            }
            Ok((jobs, next.map(|c| scope.encode(c))))
        })
    }

    /// Preserve each original exposure position so a bounded renderer can stop
    /// before an unconsumed row without skipping the rest of the fetched page.
    pub(crate) fn list_jobs_page(
        &self,
        actor: &PrincipalId,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<FiniteJobListPage> {
        self.with_list_page(actor, cursor, limit, |scope, exposures, next| {
            let mut items = Vec::with_capacity(exposures.len());
            for exposure in exposures {
                items.push(FiniteJobListItem {
                    snapshot: listed_owner(self.manager.get(&exposure.id))?,
                    after_cursor: scope.encode(exposure.cursor),
                });
            }
            let next_cursor = items
                .last()
                .filter(|_| next.is_some())
                .map(|row| row.after_cursor.clone());
            Ok(FiniteJobListPage { items, next_cursor })
        })
    }

    fn input_binding(
        &self,
        actor: &PrincipalId,
        id: &str,
        coordinate: usize,
    ) -> Result<ToolBindingSnapshot> {
        const UNAVAILABLE: Error =
            Error::Denied("Process input authority is not live for this shell node");
        let plans = self.manager.shared_plans(id).map_err(|_| UNAVAILABLE)?;
        let plan = coordinate
            .checked_sub(1)
            .and_then(|index| plans.get(index))
            .filter(|plan| plan.tool().is_shell())
            .ok_or(UNAVAILABLE)?;
        self.current_binding(actor, id, plan).ok_or(UNAVAILABLE)
    }

    pub(crate) async fn prepare_send_control_with(
        &self,
        actor: &PrincipalId,
        id: &str,
        coordinate: usize,
        bytes: Option<Vec<u8>>,
        verify: impl FnOnce(&ToolBindingSnapshot) -> Result<()>,
    ) -> Result<PreparedSendControl<'_>> {
        let binding = self.input_binding(actor, id, coordinate)?;
        verify(&binding)?;
        let input = self
            .process_inputs
            .lock()
            .map_err(|_| Error::Protocol("Process input registry poisoned"))?
            .get(&(id.to_owned(), coordinate))
            .cloned()
            .ok_or(Error::Denied("Process stdin is not open"))?;
        // A full stdin queue must not monopolize the host's cancellation gate.
        let prepared = input.prepare(bytes).await?;
        let control = self.control_gate.lock().await;
        Ok(PreparedSendControl {
            host: self,
            id: id.to_owned(),
            coordinate,
            input,
            binding,
            prepared,
            control,
        })
    }

    fn task_identity(&self, ctx: &ToolContext) -> Result<TaskIdentity> {
        self.bind_execution_owner(ctx)?;
        let binding = ctx
            .execution_owner
            .as_ref()
            .ok_or(Error::Denied("Job execution requires a bound Agent owner"))?;
        let (session, branch) = if let Some(scope) = ctx.scope.as_ref() {
            if scope.session_id != self.session || scope.branch_id != self.branch {
                return Err(Error::Denied(
                    "Job invocation scope differs from bound Session",
                ));
            }
            (scope.session_id.clone(), scope.branch_id.clone())
        } else {
            // Contextless SDK/host calls must explicitly select an existing
            // authorized Agent owner; the parser/runtime never creates a:0.
            (
                binding.session_id().to_owned(),
                binding.branch_id().to_owned(),
            )
        };
        let task = TaskIdentity {
            actor: ctx.actor.as_str().to_owned(),
            source_kind: ctx.source.kind_label().into(),
            source_id: ctx.source.id.clone(),
            source_epoch: ctx.source.epoch,
            execution_site: ctx.execution_site.clone(),
            session,
            branch,
            turn_id: ctx.turn_id,
            call_id: ctx.call_id.clone(),
            effect: core_effect(&ctx.effect),
        };
        task.validate()
            .map_err(|_| Error::Denied("invalid durable Job invocation identity"))?;
        Ok(task)
    }

    fn resolve_node(&self, name: &str, kind: FiniteJobKind) -> Option<NodeTool> {
        let operation = aw_tools::OperationId::from_model_name(name)?;
        if operation == aw_tools::OperationId::Agent {
            return self
                .graph_host_tools
                .binding(operation)
                .ok()
                .flatten()
                .map(|_| NodeTool::Agent);
        }
        let node = NodeTool::from_operation(operation)?;
        if let Some(native) = node.native() {
            return self
                .native_tools
                .contains(&native)
                .then_some(NodeTool::Native(native));
        }
        self.shells.resolve(operation.model_name(), kind)
    }

    fn validate_node(&self, node: NodeTool, arguments: &Value) -> bool {
        if !graph_arguments_are_semantic(arguments) {
            return false;
        }
        if let Some(native) = node.native() {
            return parse_request(native, arguments, self.tool_limits).is_ok();
        }
        if node.is_shell() {
            return self
                .shells
                .get(node)
                .is_some_and(|shell| shell.validate(arguments).is_ok());
        }
        if node.is_agent() {
            return self
                .graph_host_tools
                .binding(aw_tools::OperationId::Agent)
                .ok()
                .flatten()
                .is_some_and(|binding| {
                    let tool = binding.tool();
                    tool.is_available() && tool.validate(arguments).is_ok()
                });
        }
        false
    }

    fn graph_constructor(&self, actor: &PrincipalId) -> Result<ToolBindingSnapshot> {
        let binding = self.authority.permitted_binding(actor, "batch")?;
        if binding.effect != aw_agent_core::ToolEffect::Control
            || binding.source != aw_agent_core::ToolSource::trusted_host()
            || binding.execution_site != "local"
            || !binding
                .claim_route
                .is_some_and(aw_agent_core::tool::ToolClaimRoute::is_source_graph)
        {
            return Err(Error::Denied(
                "source Graph requires exact original constructor",
            ));
        }
        Ok(binding)
    }

    fn node_authority_hash(
        &self,
        actor: &PrincipalId,
        binding: &ToolBindingSnapshot,
        source_graph: bool,
    ) -> Result<[u8; 32]> {
        let peer = binding_hash(actor, binding);
        if !source_graph {
            return Ok(peer);
        }
        let constructor = self.graph_constructor(actor)?;
        if !constructor
            .claim_route
            .zip(binding.claim_route)
            .is_some_and(|(constructor, peer)| constructor.permits_graph_peer(peer))
        {
            return Err(Error::Denied("source Graph requires fixed peer"));
        }
        Ok(source_graph_authority_hash(actor, &constructor, peer))
    }

    fn plans_for_graph(&self, ctx: &ToolContext, graph: &Graph) -> Result<Vec<NodePlan>> {
        self.plans_for_graph_with_overrides(ctx, graph, &BTreeMap::new())
    }

    fn plans_for_graph_with_overrides(
        &self,
        ctx: &ToolContext,
        graph: &Graph,
        overrides: &BTreeMap<u32, aw_tools::filesystem::footprint::Footprint>,
    ) -> Result<Vec<NodePlan>> {
        let one = graph.steps().len() == 1;
        let source_graph =
            self.source_graph.is_some() && ctx.effect == aw_agent_core::ToolEffect::Control;
        if self.source_graph.is_some()
            && ((!source_graph
                && (ctx.effect != aw_agent_core::ToolEffect::Process
                    || !one
                    || !graph.steps()[0].tool.is_shell()))
                || ctx.source != aw_agent_core::ToolSource::trusted_host()
                || ctx.execution_scope.is_some()
                || ctx.execution_owner.is_none()
                || ctx.scope.is_none()
                || ctx.execution_site != "local")
        {
            return Err(Error::Denied(
                "source Graph requires original direct Agent constructor",
            ));
        }
        // Footprints can read filesystem topology. Pin once for the plan,
        // then recheck under the original finite owner before each worker.
        let root = self.root.as_ref().filter(|_| {
            graph
                .steps()
                .iter()
                .any(|step| step.tool.native().is_some())
        });
        let _layout = root.map(|root| root.hold_layout(ctx)).transpose()?;
        const PREPARATION_FAILED: Error = Error::Denied("Job node preparation failed");
        plan_graph(graph, |coordinate, step| {
            if !graph_arguments_are_semantic(&step.arguments) {
                return Err(PREPARATION_FAILED);
            }
            let binding = self
                .authority
                .permitted_binding(&ctx.actor, step.tool.name())
                .map_err(|_| PREPARATION_FAILED)?;
            let (footprint, runtime_binding, task_result_eligible, result_bytes) =
                if let Some(native) = step.tool.native() {
                    let request = parse_request(native, &step.arguments, self.tool_limits)
                        .map_err(|_| PREPARATION_FAILED)?;
                    let footprint = if self.source_graph.is_some() {
                        if native == CoreTool::Remove
                            || binding.claim_route
                                != Some(aw_agent_core::tool::ToolClaimRoute::NativeSourceV1)
                        {
                            return Err(PREPARATION_FAILED);
                        }
                        // Source claims cover the full approved binding set,
                        // never narrow custody using advisory footprints.
                        aw_tools::filesystem::footprint::Footprint::unknown(true, true)
                    } else {
                        request
                            .footprint(root.ok_or(PREPARATION_FAILED)?.as_ref())
                            .map_err(|_| PREPARATION_FAILED)?
                    };
                    (
                        footprint,
                        self.root_binding,
                        one,
                        self.tool_limits.native_result_bytes(native),
                    )
                } else if step.tool.is_shell() {
                    let shell = self.shells.get(step.tool).ok_or(PREPARATION_FAILED)?;
                    if shell.source_backed()
                        && ((!source_graph
                            && (!one || ctx.effect != aw_agent_core::ToolEffect::Process))
                            || ctx.execution_scope.is_some()
                            || ctx.source != aw_agent_core::ToolSource::trusted_host()
                            || binding.claim_route
                                != Some(aw_agent_core::tool::ToolClaimRoute::ProcessSourceV1))
                    {
                        return Err(PREPARATION_FAILED);
                    }
                    // Local shell preparation can resolve a cwd or a sandbox
                    // profile. Pin before probing, not just before spawn.
                    let _layout = match shell.ambient_layout_root() {
                        Some(root) => self.agent_jobs.hold_native_tool_layout(ctx, Some(root))?,
                        None => None,
                    };
                    let prepared = shell
                        .prepare(&step.arguments)
                        .map_err(|_| PREPARATION_FAILED)?;
                    (
                        shell.footprint(&prepared),
                        shell.runtime_binding().map_err(|_| PREPARATION_FAILED)?,
                        false,
                        SHELL_RESULT_BYTES,
                    )
                } else if step.tool.is_agent() {
                    let host = self
                        .graph_host_tools
                        .binding(aw_tools::OperationId::Agent)
                        .map_err(|_| PREPARATION_FAILED)?
                        .ok_or(PREPARATION_FAILED)?;
                    let tool = host.tool();
                    if !tool.is_available() || tool.validate(&step.arguments).is_err() {
                        return Err(PREPARATION_FAILED);
                    }
                    (
                        aw_tools::filesystem::footprint::Footprint::unknown(true, true),
                        host.runtime_binding(),
                        one,
                        self.tool_limits.result_bytes,
                    )
                } else {
                    return Err(PREPARATION_FAILED);
                };
            let footprint = if let Some(override_footprint) = overrides.get(&(coordinate as u32)) {
                footprint
                    .union(override_footprint)
                    .map_err(|_| PREPARATION_FAILED)?
            } else {
                footprint
            };
            Ok(NodePolicy {
                budget: SemanticBudget {
                    work_bytes: NODE_WORK_BYTES,
                    result_bytes,
                },
                footprint,
                registry_generation: binding.registry_revision,
                authority_binding: self
                    .node_authority_hash(&ctx.actor, &binding, source_graph)
                    .map_err(|_| PREPARATION_FAILED)?,
                runtime_binding,
                task_result_eligible,
            })
        })
        .map_err(|error| match error {
            aw_tools::filesystem::job_manager::PlanError::Host(error) => error,
            _ => PREPARATION_FAILED,
        })
    }

    fn compile_graph(&self, graph_input: &Value, kind: FiniteJobKind) -> Result<Graph> {
        let graph = Graph::compile_with(
            graph_input,
            |name| self.resolve_node(name, kind),
            |node, arguments| self.validate_node(node, arguments),
        )
        .map_err(|_| Error::Denied("invalid canonical Job graph"))?;
        if graph.steps().len() > self.max_graph_nodes {
            return Err(Error::Limit(
                "Job Graph exceeds the configured node ceiling",
            ));
        }
        Ok(graph)
    }

    pub fn validate_graph(&self, graph_input: &Value) -> Result<()> {
        self.compile_graph(graph_input, FiniteJobKind::Graph)
            .map(|_| ())
    }

    /// Prepare a Graph, including when it contains only one shell node.
    pub fn prepare(&self, ctx: &ToolContext, graph_input: &Value) -> Result<PreparedJob> {
        self.prepare_finite(ctx, graph_input, FiniteJobKind::Graph)
    }

    pub(crate) fn prepare_finite(
        &self,
        ctx: &ToolContext,
        graph_input: &Value,
        kind: FiniteJobKind,
    ) -> Result<PreparedJob> {
        self.prepare_with_footprints(ctx, graph_input, &BTreeMap::new(), kind)
    }

    pub(crate) fn prepare_with_footprints(
        &self,
        ctx: &ToolContext,
        graph_input: &Value,
        overrides: &BTreeMap<u32, aw_tools::filesystem::footprint::Footprint>,
        kind: FiniteJobKind,
    ) -> Result<PreparedJob> {
        if kind == FiniteJobKind::Graph {
            require_graph_constructor(ctx)?;
        }
        let task = self.task_identity(ctx)?;
        let graph = self.compile_graph(graph_input, kind)?;
        let plans = self.plans_for_graph_with_overrides(ctx, &graph, overrides)?;
        let semantic_hash = semantic_hash(&graph, &plans)
            .map_err(|_| Error::Denied("Job semantic identity failed"))?;
        let width = self.parallelism.width(&graph);
        Ok(PreparedJob {
            kind,
            graph,
            plans,
            task,
            semantic_hash,
            width,
        })
    }

    fn admit_with_id(&self, id: &str, prepared: PreparedJob, exposed: bool) -> Result<()> {
        self.manager
            .admit_pending_finite_task(
                prepared.graph,
                prepared.plans,
                TaskAdmission {
                    id,
                    task: &prepared.task,
                    admission_sequence: 1,
                    width: prepared.width,
                    exposed,
                },
                prepared.kind,
                None,
            )
            .map_err(job_admission_error)
    }

    pub(crate) fn reserve_graph_admission(
        &self,
        ctx: &ToolContext,
        exposed: bool,
    ) -> Result<GraphAdmissionReservation> {
        let task = self.task_identity(ctx)?;
        let id = new_job_id()?;
        self.manager
            .reserve_task_admission(&id, exposed)
            .map_err(job_admission_error)?;
        let (exposure_owner, exposure_ref) = match self.reserve_finite_exposure(&id, &task) {
            Ok(value) => value,
            Err(error) => {
                let _ = self.manager.release_task_admission(&id);
                return Err(error);
            }
        };
        Ok(GraphAdmissionReservation {
            id,
            task,
            exposure_owner,
            exposure_ref,
            exposed,
        })
    }

    pub(crate) fn release_graph_admission(
        &self,
        reservation: &GraphAdmissionReservation,
    ) -> Result<()> {
        let manager = self.manager.release_task_admission(&reservation.id);
        let exposure = self.release_unpublished_finite_exposure(
            &reservation.id,
            &reservation.exposure_owner,
            &reservation.exposure_ref,
        );
        manager.map_err(job_admission_error)?;
        exposure
    }

    pub(crate) fn admit_graph_reservation(
        &self,
        reservation: GraphAdmissionReservation,
        prepared: PreparedJob,
    ) -> Result<String> {
        self.admit_graph_reservation_with_wake(reservation, prepared, None, None)
    }

    pub(crate) fn admit_graph_reservation_with_wake(
        &self,
        reservation: GraphAdmissionReservation,
        prepared: PreparedJob,
        actor: Option<&PrincipalId>,
        initial_wake: Option<(&str, &str, EventRuleSet)>,
    ) -> Result<String> {
        if prepared.task != reservation.task {
            let _ = self.release_graph_admission(&reservation);
            return Err(Error::Denied(
                "pre-seal Graph policy changed the owning Task identity",
            ));
        }
        let admission = self.manager.admit_pre_reserved_task_with_kind(
            prepared.graph,
            prepared.plans,
            TaskAdmission {
                id: &reservation.id,
                task: &reservation.task,
                admission_sequence: 1,
                width: prepared.width,
                exposed: reservation.exposed,
            },
            Some(prepared.kind),
        );
        if let Err(error) = admission {
            let _ = self.manager.release_task_admission(&reservation.id);
            let _ = self.release_unpublished_finite_exposure(
                &reservation.id,
                &reservation.exposure_owner,
                &reservation.exposure_ref,
            );
            return Err(job_admission_error(error));
        }
        if let Some((recipient, authority_ref, rules)) = initial_wake {
            let actor = actor.ok_or(Error::Protocol(
                "initial Graph wake registration lacks authenticated actor",
            ))?;
            if let Err(error) = self.install_constructor_wake(ConstructorWake {
                actor,
                id: &reservation.id,
                recipient_ref: recipient,
                recipient_authority_ref: authority_ref,
                rules,
            }) {
                let _ = self.discard_unstarted_with_exposure(&reservation.id);
                return Err(error);
            }
        }
        if reservation.exposed {
            if let Err(error) = self.publish_finite_exposure(&reservation.id) {
                let _ = self.discard_unstarted_with_exposure(&reservation.id);
                return Err(error);
            }
            self.manager
                .expose(&reservation.id)
                .map_err(|_| Error::Protocol("reserved Graph exposure invariant failed"))?;
        }
        Ok(reservation.id)
    }

    pub fn admit(&self, prepared: PreparedJob) -> Result<String> {
        let id = new_job_id()?;
        let (owner, reference) = self.reserve_finite_exposure(&id, &prepared.task)?;
        if let Err(error) = self.admit_with_id(&id, prepared, false) {
            let _ = self.release_unpublished_finite_exposure(&id, &owner, &reference);
            return Err(error);
        }
        Ok(id)
    }

    pub fn admit_exposed(&self, prepared: PreparedJob) -> Result<String> {
        let id = new_job_id()?;
        let (owner, reference) = self.reserve_finite_exposure(&id, &prepared.task)?;
        if let Err(error) = self.admit_with_id(&id, prepared, true) {
            let _ = self.release_unpublished_finite_exposure(&id, &owner, &reference);
            return Err(error);
        }
        if let Err(error) = self.publish_finite_exposure(&id) {
            let _ = self.discard_unstarted_with_exposure(&id);
            return Err(error);
        }
        self.manager
            .expose(&id)
            .map_err(|_| Error::Protocol("reserved Job exposure invariant failed"))?;
        Ok(id)
    }

    /// Live-session replay dedupe. Cross-process safety is provided by AW's
    /// existing unresolved outer ToolStarted intent; AW never redispatches that
    /// effect after restart, so no persistent Graph/tombstone database is added.
    pub fn admit_replay(
        &self,
        prepared: PreparedJob,
        namespace: &str,
        request_id: &str,
    ) -> Result<AdmissionDecision> {
        self.admit_replay_with_visibility(prepared, namespace, request_id, false, None, None)
    }

    pub fn admit_replay_exposed(
        &self,
        prepared: PreparedJob,
        namespace: &str,
        request_id: &str,
    ) -> Result<AdmissionDecision> {
        self.admit_replay_with_visibility(prepared, namespace, request_id, true, None, None)
    }

    pub(crate) fn admit_replay_with_initial_wake(
        &self,
        request: InitialWakeAdmissionRequest<'_>,
    ) -> Result<AdmissionDecision> {
        self.admit_replay_with_visibility(
            request.prepared,
            request.namespace,
            request.request_id,
            request.reserve_exposed,
            Some(request.actor),
            Some((
                request.recipient_ref,
                request.recipient_authority_ref,
                request.rules,
            )),
        )
    }

    fn existing_replay(
        &self,
        id: String,
        kind: FiniteJobKind,
        expose: bool,
    ) -> Result<AdmissionDecision> {
        // Keep the original replay fingerprint; check the retained constructor
        // before promoting even a matching single-node Graph or Process.
        match self.manager.finite_kind(&id) {
            Ok(original) if original == kind => {}
            Ok(_) => return Err(Error::Denied("replayed Job kind changed")),
            Err(JobManagerError::InvalidPlans) => {
                return Err(Error::Protocol("replayed Job kind unavailable"))
            }
            Err(_) => return Ok(AdmissionDecision::Unknown),
        }
        if expose {
            self.expose(&id)?;
        }
        Ok(AdmissionDecision::Existing(id))
    }

    fn admit_replay_with_visibility(
        &self,
        prepared: PreparedJob,
        namespace: &str,
        request_id: &str,
        reserve_exposed: bool,
        actor: Option<&PrincipalId>,
        initial_wake: Option<(&str, &str, EventRuleSet)>,
    ) -> Result<AdmissionDecision> {
        let kind = prepared.kind;
        let semantics = prepared.replay_semantic_hash(
            initial_wake
                .as_ref()
                .map(|(recipient, authority_ref, rules)| (*recipient, *authority_ref, rules)),
        );
        if let Some(existing) = self
            .manager
            .lookup_replay(namespace, request_id, semantics)
            .map_err(replay_state_error)?
        {
            return match existing {
                ReplayDecision::Existing { job_id } => {
                    self.existing_replay(job_id, kind, reserve_exposed)
                }
                ReplayDecision::Unknown => Ok(AdmissionDecision::Unknown),
                ReplayDecision::New { .. } => unreachable!("lookup never creates replay work"),
            };
        }

        let proposed = new_job_id()?;
        // Reserve both finite-owner metadata and the host/project exposure slot
        // before committing replay identity or starting any root.
        let (exposure_owner, exposure_ref) =
            self.reserve_finite_exposure(&proposed, &prepared.task)?;
        let admission = self.admit_with_id(&proposed, prepared, reserve_exposed);
        if let Err(error) = admission {
            let _ =
                self.release_unpublished_finite_exposure(&proposed, &exposure_owner, &exposure_ref);
            return Err(error);
        }
        let decision =
            match self
                .manager
                .claim_replay(namespace, request_id, semantics, &proposed, |_| {
                    Ok(ReplayPersist::Created)
                }) {
                Ok(decision) => decision,
                Err(error) => {
                    self.discard_unstarted_with_exposure(&proposed)?;
                    return Err(replay_state_error(error));
                }
            };
        match decision {
            ReplayDecision::Existing { job_id } => {
                self.discard_unstarted_with_exposure(&proposed)?;
                self.existing_replay(job_id, kind, reserve_exposed)
            }
            ReplayDecision::Unknown => {
                self.discard_unstarted_with_exposure(&proposed)?;
                Ok(AdmissionDecision::Unknown)
            }
            ReplayDecision::New { key, job_id } => {
                if job_id != proposed {
                    self.discard_unstarted_with_exposure(&proposed)?;
                    return Err(Error::Protocol(
                        "replay claim returned a different proposed Job",
                    ));
                }
                if let Some((recipient, authority_ref, rules)) = initial_wake.as_ref() {
                    let actor = actor.ok_or(Error::Protocol(
                        "initial replay wake registration lacks authenticated actor",
                    ))?;
                    if let Err(error) = self.install_constructor_wake(ConstructorWake {
                        actor,
                        id: &job_id,
                        recipient_ref: recipient,
                        recipient_authority_ref: authority_ref,
                        rules: rules.clone(),
                    }) {
                        self.discard_unstarted_with_exposure(&job_id)?;
                        return Err(error);
                    }
                }
                if let Err(error) = self.manager.mark_replay_ready(key, &job_id, |_| Ok(())) {
                    self.discard_unstarted_with_exposure(&job_id)?;
                    return Err(replay_state_error(error));
                }
                if reserve_exposed {
                    self.expose(&job_id)?;
                }
                Ok(AdmissionDecision::New(job_id))
            }
        }
    }

    pub fn expose(&self, id: &str) -> Result<()> {
        self.manager
            .reserve_exposed(id)
            .map_err(job_admission_error)?;
        self.publish_finite_exposure(id)?;
        self.manager
            .expose(id)
            .map_err(|_| Error::Protocol("reserved Job exposure invariant failed"))?;
        Ok(())
    }

    pub fn discard_unexposed_terminal(&self, id: &str) -> Result<()> {
        let (owner, reference) = self.finite_exposure_for_id(id)?;
        self.manager
            .discard_unexposed_terminal(id)
            .map_err(|_| Error::Protocol("cannot retire completed hidden Job"))?;
        if let Ok(mut events) = self.events.lock() {
            events.sources.remove(&reference);
            events.terminal_committed.remove(&reference);
        }
        self.release_unpublished_finite_exposure(id, &owner, &reference)
    }

    /// Revalidate and create a fresh execution from one retained terminal Graph.
    /// The source Job is preserved. Duplicate delivery of this exact restart
    /// call returns the same new Job through the live replay ledger.
    pub fn restart(&self, ctx: &ToolContext, source_id: &str) -> Result<AdmissionDecision> {
        let source = self
            .manager
            .get(source_id)
            .map_err(|_| Error::Denied("restart source Job is not exposed or missing"))?;
        if source.journal_unknown {
            return Err(Error::Protocol(
                "restart source journal outcome unknown; reconcile before retry",
            ));
        }
        if source.lifecycle != aw_tools::filesystem::job::Lifecycle::Terminal {
            return Err(Error::Denied("running Job cannot restart; cancel first"));
        }
        let graph = self
            .manager
            .graph(source_id)
            .map_err(|_| Error::Protocol("restart source Graph unavailable"))?;
        if graph.steps().len() > self.max_graph_nodes {
            return Err(Error::Limit(
                "restart source Graph exceeds the configured node ceiling",
            ));
        }
        if graph.steps().iter().any(|step| {
            self.resolve_node(step.tool.name(), FiniteJobKind::Graph)
                .is_none()
        }) {
            return Err(Error::Denied(
                "restart requires currently eligible Graph nodes",
            ));
        }
        let plans = self.plans_for_graph(ctx, &graph)?;
        let task = self.task_identity(ctx)?;
        let semantics = semantic_hash(&graph, &plans)
            .map_err(|_| Error::Denied("restart semantic identity failed"))?;
        let width = self.parallelism.width(&graph);
        let kind = self
            .manager
            .finite_kind(source_id)
            .map_err(|_| Error::Denied("restart source Job kind unavailable"))?;
        let namespace = format!("restart:{}:{source_id}", self.session);
        if let Some(existing) = self
            .manager
            .lookup_replay(&namespace, &ctx.call_id, semantics)
            .map_err(replay_state_error)?
        {
            return match existing {
                ReplayDecision::Existing { job_id } => self.existing_replay(job_id, kind, false),
                ReplayDecision::Unknown => Ok(AdmissionDecision::Unknown),
                ReplayDecision::New { .. } => unreachable!("lookup never creates replay work"),
            };
        }

        let proposed = new_job_id()?;
        self.manager
            .admit_pending_finite_task(
                graph,
                plans,
                TaskAdmission {
                    id: &proposed,
                    task: &task,
                    admission_sequence: 1,
                    width,
                    exposed: true,
                },
                kind,
                Some(source_id),
            )
            .map_err(job_admission_error)?;
        let decision =
            match self
                .manager
                .claim_replay(&namespace, &ctx.call_id, semantics, &proposed, |_| {
                    Ok(ReplayPersist::Created)
                }) {
                Ok(decision) => decision,
                Err(error) => {
                    self.manager
                        .discard_unstarted(&proposed)
                        .map_err(|_| Error::Protocol("restart provisional cleanup failed"))?;
                    return Err(replay_state_error(error));
                }
            };
        match decision {
            ReplayDecision::Existing { job_id } => {
                self.manager
                    .discard_unstarted(&proposed)
                    .map_err(|_| Error::Protocol("duplicate restart provisional cleanup failed"))?;
                self.existing_replay(job_id, kind, false)
            }
            ReplayDecision::Unknown => {
                self.manager
                    .discard_unstarted(&proposed)
                    .map_err(|_| Error::Protocol("unknown restart provisional cleanup failed"))?;
                Ok(AdmissionDecision::Unknown)
            }
            ReplayDecision::New { key, job_id } => {
                if job_id != proposed {
                    self.manager
                        .discard_unstarted(&proposed)
                        .map_err(|_| Error::Protocol("mismatched restart cleanup failed"))?;
                    return Err(Error::Protocol(
                        "restart replay claim changed proposed Job ID",
                    ));
                }
                if let Err(error) = self.manager.mark_replay_ready(key, &job_id, |_| Ok(())) {
                    self.manager.discard_unstarted(&job_id).map_err(|_| {
                        Error::Protocol("unready restart provisional cleanup failed")
                    })?;
                    return Err(replay_state_error(error));
                }
                self.manager
                    .expose(&job_id)
                    .map_err(|_| Error::Protocol("reserved restart exposure invariant failed"))?;
                Ok(AdmissionDecision::New(job_id))
            }
        }
    }

    fn current_binding(
        &self,
        actor: &PrincipalId,
        id: &str,
        plan: &NodePlan,
    ) -> Option<ToolBindingSnapshot> {
        let source_graph = self.source_graph.is_some()
            && self.manager.task_binding(id).ok()?.effect == aw_tools::ToolEffect::Control;
        let binding = self
            .authority
            .permitted_binding(actor, plan.tool().name())
            .ok()?;
        let runtime_live = if plan.tool().native().is_some() {
            (self.root.is_some()
                || self
                    .source_graph
                    .as_ref()
                    .is_some_and(|route| route.strong_count() != 0))
                && plan.runtime_binding() == self.root_binding
        } else if plan.tool().is_shell() {
            self.shells.get(plan.tool()).is_some_and(|shell| {
                shell
                    .runtime_binding()
                    .is_ok_and(|runtime| runtime == plan.runtime_binding())
                    && shell.revalidate().is_ok()
            })
        } else if plan.tool().is_agent() {
            self.graph_host_tools
                .binding(aw_tools::OperationId::Agent)
                .ok()
                .flatten()
                .is_some_and(|host| {
                    host.runtime_binding() == plan.runtime_binding() && host.tool().is_available()
                })
        } else {
            false
        };
        (binding.registry_revision == plan.registry_generation()
            && self
                .node_authority_hash(actor, &binding, source_graph)
                .is_ok_and(|hash| hash == plan.authority_binding())
            && runtime_live)
            .then_some(binding)
    }

    fn execution_plans(&self, id: &str) -> Result<Arc<[NodePlan]>> {
        self.manager
            .shared_plans(id)
            .map_err(|_| Error::Denied("Job plan is unavailable"))
    }

    fn node_plan(plans: &[NodePlan], coordinate: usize) -> Result<&NodePlan> {
        coordinate
            .checked_sub(1)
            .and_then(|index| plans.get(index))
            .ok_or(Error::Denied("Job coordinate is invalid"))
    }

    fn node_live(&self, actor: &PrincipalId, id: &str, coordinate: usize) -> bool {
        let Ok(plans) = self.execution_plans(id) else {
            return false;
        };
        Self::node_plan(&plans, coordinate)
            .is_ok_and(|plan| self.current_binding(actor, id, plan).is_some())
    }

    /// Revalidate a node after Claim but before Start. Any authority/runtime
    /// loss in this narrow window is still a proven no-launch outcome, so close
    /// the Claim instead of returning with a live permit stranded.
    fn claimed_binding(
        &self,
        actor: &PrincipalId,
        id: &str,
        coordinate: usize,
        claimed_sequence: u64,
        plan: &NodePlan,
    ) -> Result<ToolBindingSnapshot> {
        if let Some(binding) = self.current_binding(actor, id, plan) {
            return Ok(binding);
        }
        self.settle_unlaunched(id, coordinate, claimed_sequence)?;
        Err(Error::Denied(
            "Job node binding changed or was revoked before execution",
        ))
    }

    /// Payload authority is stricter than status/control authority: every
    /// retained node plan must still match the current host-minted authority
    /// generation. Revocation/regrant never reopens old result bytes.
    pub fn payload_authorized(&self, actor: &PrincipalId, id: &str) -> bool {
        let Ok(plans) = self.manager.shared_plans(id) else {
            return false;
        };
        plans
            .iter()
            .all(|plan| self.current_binding(actor, id, plan).is_some())
    }

    /// Capture the exact grants sealed into every producing plan. The portable
    /// output commit fences each distinct original tool alongside its read/ACK grants.
    pub(crate) fn capture_payload_bindings(
        &self,
        actor: &PrincipalId,
        id: &str,
    ) -> Result<Vec<ToolBindingSnapshot>> {
        let plans = self
            .manager
            .shared_plans(id)
            .map_err(|_| Error::Denied("Job producer is unavailable"))?;
        let mut bindings = BTreeMap::new();
        if self.source_graph.is_some()
            && self
                .manager
                .task_binding(id)
                .map_err(|_| Error::Denied("Job producer is unavailable"))?
                .effect
                == aw_tools::ToolEffect::Control
        {
            // A source Graph seals the constructor together with every peer.
            // Capture it before checking those seals and keep it through commit.
            bindings.insert("batch", self.graph_constructor(actor)?);
        }
        for plan in plans.iter() {
            let current = self
                .current_binding(actor, id, plan)
                .ok_or(Error::Denied("Original Job producer is unavailable"))?;
            use std::collections::btree_map::Entry;
            match bindings.entry(plan.tool().name()) {
                Entry::Vacant(entry) => {
                    entry.insert(current);
                }
                Entry::Occupied(entry) if entry.get() != &current => {
                    return Err(Error::Denied("Original Job producer changed"))
                }
                Entry::Occupied(_) => {}
            }
        }
        Ok(bindings.into_values().collect())
    }

    fn transition_sequence(&self, id: &str) -> Result<u64> {
        self.manager
            .current_sequence(id)
            .map_err(|_| Error::Denied("Job is missing or unavailable"))?
            .checked_add(1)
            .ok_or(Error::Limit("Job transition sequence exhausted"))
    }

    fn claim_exact(
        &self,
        actor: &PrincipalId,
        id: &str,
        coordinate: usize,
    ) -> Result<([u8; 32], u64)> {
        let _gate = self
            .transition_gate
            .lock()
            .map_err(|_| Error::Protocol("Job transition gate poisoned"))?;
        let sequence = self.transition_sequence(id)?;
        let live = self.node_live(actor, id, coordinate);
        let key = self
            .manager
            .claim(id, coordinate, live, sequence, |_, _| Ok(()))
            .map_err(|_| Error::Denied("Job node claim refused"))?;
        Ok((key, sequence))
    }

    pub fn claim(&self, actor: &PrincipalId, id: &str, coordinate: usize) -> Result<[u8; 32]> {
        self.claim_exact(actor, id, coordinate).map(|(key, _)| key)
    }

    fn start_exact(
        &self,
        actor: &PrincipalId,
        id: &str,
        coordinate: usize,
        claimed_sequence: u64,
        launch_authorized: bool,
    ) -> Result<u64> {
        let _gate = self
            .transition_gate
            .lock()
            .map_err(|_| Error::Protocol("Job transition gate poisoned"))?;
        let sequence = self.transition_sequence(id)?;
        let live = self.node_live(actor, id, coordinate);
        self.manager
            .start(
                id,
                StartRequest {
                    coordinate,
                    claimed_sequence,
                    source_live: live,
                    launch_authorized,
                    sequence,
                },
                |_, _| Ok(()),
            )
            .map_err(|_| Error::Denied("Job node start refused"))?;
        Ok(sequence)
    }

    pub fn start(
        &self,
        actor: &PrincipalId,
        id: &str,
        coordinate: usize,
        claimed_sequence: u64,
        launch_authorized: bool,
    ) -> Result<()> {
        self.start_exact(actor, id, coordinate, claimed_sequence, launch_authorized)
            .map(|_| ())
    }

    pub fn settle(
        &self,
        id: &str,
        coordinate: usize,
        expected: NodeState,
        result: Status,
    ) -> Result<()> {
        let _gate = self
            .transition_gate
            .lock()
            .map_err(|_| Error::Protocol("Job transition gate poisoned"))?;
        let sequence = self.transition_sequence(id)?;
        self.manager
            .settle(id, coordinate, expected, result, sequence, |_, _| Ok(()))
            .map_err(|_| Error::Protocol("Job node settlement failed"))
    }

    fn settle_unlaunched(&self, id: &str, coordinate: usize, claimed_sequence: u64) -> Result<()> {
        self.settle_proven_unlaunched(
            id,
            coordinate,
            NodeState::Claimed {
                sequence: claimed_sequence,
            },
        )
    }

    fn settle_proven_unlaunched(
        &self,
        id: &str,
        coordinate: usize,
        expected: NodeState,
    ) -> Result<()> {
        let expected_sequence = match expected {
            NodeState::Claimed { sequence } | NodeState::Running { sequence } => sequence,
            NodeState::Pending | NodeState::Terminal { .. } => {
                return Err(Error::Protocol("Job no-launch settlement state is invalid"));
            }
        };
        let _gate = self
            .transition_gate
            .lock()
            .map_err(|_| Error::Protocol("Job transition gate poisoned"))?;
        let sequence = self.transition_sequence(id)?;
        self.manager
            .settle_unlaunched(
                id,
                coordinate,
                expected,
                sequence,
                |_node, observed_sequence| {
                    if observed_sequence == expected_sequence {
                        Ok(())
                    } else {
                        Err(aw_tools::filesystem::job::Error::StaleGeneration)
                    }
                },
                |_, _| Ok(()),
            )
            .map_err(|_| Error::Protocol("claimed Job no-launch settlement failed"))
    }

    fn attach_exact_result(&self, id: &str, coordinate: usize, capacity: usize) -> Result<()> {
        let owners = [self
            .manager
            .job_output_owner(id)
            .map_err(|_| Error::Protocol("Job output owner unavailable"))?];
        self.manager
            .attach_output_reserved(
                id,
                coordinate,
                OutputStream::Result,
                owners,
                capacity as u64,
            )
            .map_err(|error| match error {
                aw_tools::filesystem::job_manager::Error::Capacity => {
                    Error::Limit("Job retained-result quota exhausted")
                }
                _ => Error::Protocol("Job retained-result attachment failed"),
            })
    }

    pub fn result_page(
        &self,
        id: &str,
        coordinate: usize,
        offset: u64,
        limit: usize,
    ) -> Result<OutputPage> {
        self.manager
            .output_page(id, coordinate, OutputStream::Result, offset, limit)
            .map_err(|_| Error::Denied("Job result output is unavailable"))
    }

    pub fn job_result_owner(&self, id: &str) -> Result<OutputOwner> {
        self.manager
            .job_output_owner(id)
            .map_err(|_| Error::Denied("Job result owner is unavailable"))
    }

    pub fn task_result_owner(&self, id: &str, coordinate: usize) -> Result<OutputOwner> {
        self.manager
            .task_result_owner(id, coordinate)
            .map_err(|_| Error::Denied("Task result owner is unavailable"))
    }

    pub fn acknowledge_result(
        &self,
        id: &str,
        coordinate: usize,
        owner: OutputOwner,
        through: u64,
    ) -> Result<OutputAck> {
        self.manager
            .acknowledge_output(id, coordinate, OutputStream::Result, owner, through)
            .map_err(|_| Error::Denied("Job result acknowledgement refused"))
    }

    fn finish_shell_streams(&self, id: &str, coordinate: usize) {
        let _ = self
            .manager
            .finish_output(id, coordinate, OutputStream::Stdout);
        let _ = self
            .manager
            .finish_output(id, coordinate, OutputStream::Stderr);
    }

    fn settle_shell_status_with(
        &self,
        id: &str,
        coordinate: usize,
        running_sequence: u64,
        terminal: Option<aw_tools::filesystem::runner::ProcessTerminal>,
        status: Status,
        persist: impl FnOnce(
            &str,
            aw_tools::filesystem::job::Transition,
        )
            -> std::result::Result<(), aw_tools::filesystem::job::JournalError>,
    ) -> Result<Status> {
        let _gate = self
            .transition_gate
            .lock()
            .map_err(|_| Error::Protocol("Job transition gate poisoned"))?;
        let sequence = self.transition_sequence(id)?;
        if let Some(terminal) = terminal {
            self.manager
                .settle_process_with_status(
                    id,
                    ProcessSettlement {
                        coordinate,
                        expected: NodeState::Running {
                            sequence: running_sequence,
                        },
                        terminal,
                        status,
                        sequence,
                    },
                    persist,
                )
                .map_err(|_| Error::Protocol("ShellNode terminal settlement failed"))
        } else {
            self.manager
                .settle(
                    id,
                    coordinate,
                    NodeState::Running {
                        sequence: running_sequence,
                    },
                    status,
                    sequence,
                    persist,
                )
                .map_err(|_| Error::Protocol("ShellNode terminal settlement failed"))?;
            Ok(status)
        }
    }

    fn settle_shell_result(
        &self,
        id: &str,
        coordinate: usize,
        running_sequence: u64,
        content: String,
        terminal: Option<aw_tools::filesystem::runner::ProcessTerminal>,
        status: Status,
    ) -> Result<Status> {
        self.settle_shell_result_with(
            id,
            coordinate,
            running_sequence,
            ShellNodeResult {
                content,
                terminal,
                status,
            },
            |_, _| Ok(()),
        )
    }

    fn settle_shell_result_with(
        &self,
        id: &str,
        coordinate: usize,
        running_sequence: u64,
        result: ShellNodeResult,
        persist: impl FnOnce(
            &str,
            aw_tools::filesystem::job::Transition,
        )
            -> std::result::Result<(), aw_tools::filesystem::job::JournalError>,
    ) -> Result<Status> {
        let ShellNodeResult {
            content,
            terminal,
            status,
        } = result;
        if content.len() > SHELL_RESULT_BYTES {
            let unknown = Status {
                primary: Primary::Unknown,
                more: false,
                incomplete: false,
            };
            self.settle_shell_status_with(
                id,
                coordinate,
                running_sequence,
                terminal,
                unknown,
                persist,
            )?;
            return Err(Error::Limit(
                "ShellNode terminal metadata exceeds compact result ceiling",
            ));
        }
        let retained = self
            .manager
            .append_output(id, coordinate, OutputStream::Result, content.as_bytes())
            .map_err(|_| Error::Protocol("ShellNode result retention failed"))?;
        if retained != content.len()
            || self
                .manager
                .finish_output(id, coordinate, OutputStream::Result)
                .is_err()
        {
            let unknown = Status {
                primary: Primary::Unknown,
                more: false,
                incomplete: false,
            };
            self.settle_shell_status_with(
                id,
                coordinate,
                running_sequence,
                terminal,
                unknown,
                persist,
            )?;
            return Err(Error::Protocol(
                "ShellNode compact result could not be retained exactly",
            ));
        }
        self.settle_shell_status_with(id, coordinate, running_sequence, terminal, status, persist)
    }

    fn retained_process_terminal(
        &self,
        id: &str,
        coordinate: usize,
        terminal: aw_tools::filesystem::runner::ProcessTerminal,
    ) -> Result<aw_tools::filesystem::runner::ProcessTerminal> {
        use aw_tools::filesystem::{job_manager::OutputStream, runner::SinkState};
        let mut terminal = terminal;
        for (stream, capture) in [
            (OutputStream::Stdout, &mut terminal.output.stdout),
            (OutputStream::Stderr, &mut terminal.output.stderr),
        ] {
            let (summary, finished) = self
                .manager
                .output_summary(id, coordinate, stream)
                .map_err(|_| Error::Protocol("ShellNode output summary unavailable"))?;
            capture.truncated = summary.truncated;
            if (!finished || summary.total_bytes != capture.observed_bytes)
                && capture.sink != SinkState::Failed
            {
                capture.sink = SinkState::Unknown;
            }
        }
        Ok(terminal)
    }

    async fn execute_shell_node(
        &self,
        ctx: &ToolContext,
        id: &str,
        plan: &NodePlan,
        cancellation: CancellationToken,
    ) -> Result<Status> {
        let coordinate = plan.coordinate();
        let shell = self
            .shells
            .get(plan.tool())
            .ok_or(Error::Denied("prepared shell interpreter is unavailable"))?;
        let (_node_key, claimed_sequence) = self.claim_exact(&ctx.actor, id, coordinate)?;
        if cancellation.is_cancelled() {
            self.settle_unlaunched(id, coordinate, claimed_sequence)?;
            return Err(Error::Cancelled);
        }
        let preparation_layout = if let Some(root) = shell.ambient_layout_root() {
            match self.with_finite_layout_owner(id, |_, router, owner, reference| {
                router.hold_native_finite_layout(owner, reference, root)
            }) {
                Ok(layout) => layout,
                Err(error) => {
                    self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                    return Err(error);
                }
            }
        } else {
            None
        };
        let binding = self.claimed_binding(&ctx.actor, id, coordinate, claimed_sequence, plan)?;
        let constructor = if shell.source_backed()
            && self.source_graph.is_some()
            && ctx.effect == aw_agent_core::ToolEffect::Control
        {
            match self.graph_constructor(&ctx.actor) {
                Ok(constructor)
                    if source_graph_authority_hash(
                        &ctx.actor,
                        &constructor,
                        binding_hash(&ctx.actor, &binding),
                    ) == plan.authority_binding() =>
                {
                    Some(constructor)
                }
                _ => {
                    self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                    return Err(Error::Denied(
                        "original source Graph Process authority changed",
                    ));
                }
            }
        } else {
            None
        };
        // Finish every fallible, side-effect-free launch preparation while the
        // node is still only Claimed. `Start` is the final canonical checkpoint
        // immediately before handing the prepared spec to the OS process host.
        let prepared = match shell.prepare(plan.arguments()) {
            Ok(prepared) => prepared,
            Err(error) => {
                self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                return Err(error);
            }
        };
        let stream_capacity = prepared.max_output_bytes as u64;
        let owner = match self.manager.job_output_owner(id) {
            Ok(owner) => owner,
            Err(_) => {
                self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                return Err(Error::Protocol("ShellNode output owner unavailable"));
            }
        };
        let (stdout, stderr) = match self.manager.attach_shell_outputs(
            id,
            coordinate,
            owner,
            SHELL_RESULT_BYTES as u64,
            stream_capacity,
        ) {
            Ok(writers) => writers,
            Err(aw_tools::filesystem::job_manager::Error::Capacity) => {
                self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                return Err(Error::Limit("ShellNode retained-output quota exhausted"));
            }
            Err(_) => {
                self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                return Err(Error::Protocol("ShellNode output attachment failed"));
            }
        };
        if cancellation.is_cancelled() {
            self.settle_unlaunched(id, coordinate, claimed_sequence)?;
            return Err(Error::Cancelled);
        }
        let running_sequence =
            match self.start_exact(&ctx.actor, id, coordinate, claimed_sequence, true) {
                Ok(sequence) => sequence,
                Err(error) => {
                    self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                    return Err(error);
                }
            };
        // Running is the execution-budget boundary: prior Job admission and
        // preparation age do not consume this timeout; Spawn Facility queueing does.
        let execution_deadline = tokio::time::Instant::now() + prepared.timeout;

        let launch = match prepared.launch {
            shell::ShellLaunch::Local(launch) => *launch,
            shell::ShellLaunch::Source(executor) => {
                // The original sealed node owns these streams and this
                // deadline. The trusted source driver owns source custody,
                // not Job identity, scheduling or terminal classification.
                let node = if constructor.is_some() {
                    Some(
                        self.manager
                            .running_node(id, coordinate, running_sequence)
                            .map_err(|_| {
                                Error::Protocol("original Running Process node unavailable")
                            })?,
                    )
                } else {
                    None
                };
                let graph = node
                    .as_ref()
                    .zip(constructor.as_ref())
                    .map(|(node, constructor)| process::SourceProcessGraphNode {
                        node,
                        constructor,
                        binding: &binding,
                    });
                let completion = executor
                    .execute(process::SourceJobProcessRequest {
                        context: ctx,
                        graph,
                        operation: plan.tool().operation(),
                        arguments: plan.arguments(),
                        outputs: (stdout, stderr),
                        deadline: execution_deadline,
                        cancellation,
                    })
                    .await;
                return self.settle_source_shell_completion(
                    id,
                    coordinate,
                    running_sequence,
                    completion,
                    |_, transition| match &node {
                        Some(node) => executor
                            .settle_node(ctx, node, transition)
                            .map_err(|_| aw_tools::filesystem::job::JournalError::OutcomeUnknown),
                        None => Ok(()),
                    },
                );
            }
        };
        // Best-effort ambient shells cannot certify layout release. Only the
        // separately selected closed policy participates in this durable path.
        let closed = launch.containment() == process::ContainmentRequirement::ClosedDescendants;
        let launch = launch.require_supported().and_then(|launch| {
            launch
                .inherit_resources(ctx)
                .map_err(process::PipeLaunchFailure::NotStarted)
        });
        let handoff = self.with_finite_layout_owner(id, |epoch, router, owner, reference| {
            let admission = if closed {
                let coordinate = u32::try_from(coordinate)
                    .map_err(|_| Error::Protocol("Process node coordinate overflow"))?;
                let claim = router.claim_finite_process_layout(
                    owner,
                    reference,
                    coordinate,
                    shell.root(),
                )?;
                ProcessAdmission::Closed(Arc::new(ProcessClaim(Mutex::new(Some(claim)))))
            } else {
                ProcessAdmission::Local(router.prepare_finite_process_launch(owner, reference)?)
            };
            Ok(ProcessHandoff {
                slot: self.agent_jobs.clone(),
                epoch,
                router: router.clone(),
                admission,
            })
        });
        let handoff = match handoff {
            Ok(handoff) => handoff,
            Err(error) => {
                self.settle_proven_unlaunched(
                    id,
                    coordinate,
                    NodeState::Running {
                        sequence: running_sequence,
                    },
                )?;
                return Err(error);
            }
        };
        let layout = match handoff.as_ref().map(|h| &h.admission) {
            Some(ProcessAdmission::Closed(claim)) => Some(claim.clone()),
            _ => None,
        };
        let started = match launch {
            Ok(launch) => {
                // Transfer the local pin only at the original Process handoff.
                let spawn_cancel = cancellation.clone();
                let spawn_cancel_signal = cancellation.clone();
                let spawn_authority = self.authority.clone();
                let spawn_actor = ctx.actor.clone();
                let spawn_binding = binding.clone();
                process::PipeProcess::spawn_prepared_owned_fenced_until(
                    launch.with_custody(preparation_layout),
                    Some((stdout, stderr)),
                    execution_deadline,
                    move || spawn_cancel.is_cancelled(),
                    async move { spawn_cancel_signal.cancelled().await },
                    move |spawn, ((), pin)| {
                        spawn_with_tool_binding(
                            spawn,
                            &spawn_authority,
                            &spawn_actor,
                            &spawn_binding,
                            pin,
                            handoff,
                        );
                    },
                )
                .await
            }
            Err(failure) => {
                drop((stdout, stderr, preparation_layout));
                Err(failure)
            }
        };
        let mut process = match started {
            Ok(process) => process,
            Err(process::PipeLaunchFailure::NotStarted(Error::Cancelled)) => {
                let released =
                    settle_process_layout(layout, Some(ProcessReleaseEvidence::NotStarted));
                self.cancel(id)?;
                self.settle_proven_unlaunched(
                    id,
                    coordinate,
                    NodeState::Running {
                        sequence: running_sequence,
                    },
                )?;
                return released.map(|()| Status {
                    primary: Primary::Skip,
                    more: false,
                    incomplete: false,
                });
            }
            Err(failure) => {
                let released = settle_process_layout(
                    layout,
                    matches!(failure, process::PipeLaunchFailure::NotStarted(_))
                        .then_some(ProcessReleaseEvidence::NotStarted),
                );
                self.finish_shell_streams(id, coordinate);
                let primary = match &failure {
                    process::PipeLaunchFailure::NotStarted(_) => Primary::Fail,
                    process::PipeLaunchFailure::Unknown(_) => Primary::Unknown,
                };
                let detail = aw_tools::task::bounded_task_error(failure.into_error().to_string());
                return self
                    .settle_shell_result(
                        id,
                        coordinate,
                        running_sequence,
                        format!("{} launch={detail}", primary.as_str()),
                        None,
                        Status {
                            primary,
                            more: false,
                            incomplete: false,
                        },
                    )
                    .and_then(|status| released.map(|()| status));
            }
        };
        let stop_signal = async {
            tokio::select! {
                _ = cancellation.cancelled() => {},
                _ = async {
                    self.authority.wait_until_not_live(&ctx.actor, &binding).await;
                    let _ = self.revoke(id);
                } => {},
            }
        };
        tokio::pin!(stop_signal);
        let input = if let Some(stdin) = &prepared.stdin {
            write_shell_input_until(
                process.write(stdin),
                stop_signal.as_mut(),
                execution_deadline,
            )
            .await
        } else {
            ControlFlow::Continue(Ok(()))
        };
        let receipt = if prepared.interactive && matches!(input, ControlFlow::Continue(Ok(()))) {
            let (input, receiver) = process::process_input_channel();
            let key = (id.to_owned(), coordinate);
            let replaced = self
                .process_inputs
                .lock()
                .map_err(|_| Error::Protocol("Process input registry poisoned"))?
                .insert(key.clone(), input);
            if replaced.is_some() {
                return Err(Error::Protocol("duplicate Process input owner"));
            }
            let receipt = process
                .wait_interactive(stop_signal, prepared.timeout, receiver)
                .await;
            self.process_inputs
                .lock()
                .map_err(|_| Error::Protocol("Process input registry poisoned"))?
                .remove(&key);
            receipt
        } else {
            process.close_stdin();
            // Never poll a completed stop signal or replay a partial write.
            let stop = async {
                match &input {
                    ControlFlow::Break(reason) => *reason,
                    ControlFlow::Continue(Err(_)) => StopReason::RuntimeError,
                    ControlFlow::Continue(Ok(())) => {
                        stop_signal.await;
                        StopReason::Cancelled
                    }
                }
            };
            process.wait_with_stop(stop, prepared.timeout).await
        };
        let released = settle_process_layout(
            layout,
            receipt
                .closed_scope_quiescent()
                .then_some(ProcessReleaseEvidence::ClosedScopeEmpty),
        );
        let terminal = self.retained_process_terminal(id, coordinate, receipt.runner_terminal())?;
        let mut status = terminal.shell_status();
        let content = if let ControlFlow::Continue(Err(error)) = input {
            // The Job failed to deliver stdin even if the command exited zero.
            if status.primary == Primary::Ok {
                status.primary = Primary::Fail;
            }
            let detail = aw_tools::task::bounded_task_error(error.to_string());
            format!(
                "{} stdin={} {}",
                status.primary.as_str(),
                detail,
                terminal.compact_result()
            )
        } else {
            terminal.compact_result()
        };
        self.settle_shell_result(
            id,
            coordinate,
            running_sequence,
            content,
            Some(terminal),
            status,
        )
        .and_then(|status| released.map(|()| status))
    }

    fn settle_source_shell_completion(
        &self,
        id: &str,
        coordinate: usize,
        running_sequence: u64,
        completion: process::SourceJobProcessCompletion,
        persist: impl FnOnce(
            &str,
            aw_tools::filesystem::job::Transition,
        )
            -> std::result::Result<(), aw_tools::filesystem::job::JournalError>,
    ) -> Result<Status> {
        let (terminal, mut status, mut content) = match completion.receipt {
            Ok(receipt) => {
                let terminal =
                    self.retained_process_terminal(id, coordinate, receipt.runner_terminal())?;
                (
                    Some(terminal),
                    terminal.shell_status(),
                    terminal.compact_result(),
                )
            }
            Err(failure) => {
                self.finish_shell_streams(id, coordinate);
                let primary = match &failure {
                    process::PipeLaunchFailure::NotStarted(_) => Primary::Fail,
                    process::PipeLaunchFailure::Unknown(_) => Primary::Unknown,
                };
                let detail = aw_tools::task::bounded_task_error(failure.into_error().to_string());
                (
                    None,
                    Status {
                        primary,
                        more: false,
                        incomplete: false,
                    },
                    format!("{} launch={detail}", primary.as_str()),
                )
            }
        };
        if !completion.source_settled {
            status.primary = Primary::Unknown;
            status.incomplete = true;
            content.push_str(" source=unresolved");
        }
        self.settle_shell_result_with(
            id,
            coordinate,
            running_sequence,
            ShellNodeResult {
                content,
                terminal,
                status,
            },
            persist,
        )
    }

    pub(crate) fn graph_preseal_request(
        &self,
        id: &str,
        original_graph: &Value,
        prepared: &PreparedJob,
    ) -> Result<crate::operation_router::GraphPresealRequest> {
        if prepared.plans.len() != prepared.graph.steps().len() {
            return Err(Error::Protocol(
                "Graph pre-seal plan/topology length changed",
            ));
        }
        let mut nodes = Vec::with_capacity(prepared.plans.len());
        for (step, plan) in prepared.graph.steps().iter().zip(prepared.plans.iter()) {
            let coordinate = u32::try_from(plan.coordinate())
                .map_err(|_| Error::Protocol("Graph pre-seal coordinate overflow"))?;
            let dependencies = step
                .when
                .dependencies()
                .into_iter()
                .map(|dependency| {
                    u32::try_from(dependency)
                        .map_err(|_| Error::Protocol("Graph dependency coordinate overflow"))
                })
                .collect::<Result<Vec<_>>>()?;
            nodes.push(crate::operation_router::GraphPresealNode {
                coordinate,
                operation: plan.tool().operation(),
                arguments: step.arguments.clone(),
                replay_identity: plan.replay_identity(),
                footprint: plan.footprint().clone(),
                dependencies,
            });
        }
        Ok(crate::operation_router::GraphPresealRequest {
            job_id: id.to_owned(),
            original_graph: original_graph.clone(),
            graph_fingerprint: prepared.graph.fingerprint(),
            nodes,
        })
    }

    fn graph_policy_request(
        &self,
        id: &str,
    ) -> Result<crate::operation_router::GraphPolicyRequest> {
        let graph = self
            .manager
            .graph(id)
            .map_err(|_| Error::Denied("Graph policy cannot read sealed Graph"))?;
        let plans = self
            .manager
            .shared_plans(id)
            .map_err(|_| Error::Denied("Graph policy cannot read sealed NodePlans"))?;
        if plans.len() != graph.steps().len() {
            return Err(Error::Protocol("Graph policy plan/topology length changed"));
        }
        let mut nodes = Vec::with_capacity(plans.len());
        for (step, plan) in graph.steps().iter().zip(plans.iter()) {
            let coordinate = u32::try_from(plan.coordinate())
                .map_err(|_| Error::Protocol("Graph policy coordinate overflow"))?;
            let dependencies = step
                .when
                .dependencies()
                .into_iter()
                .map(|dependency| {
                    u32::try_from(dependency)
                        .map_err(|_| Error::Protocol("Graph dependency coordinate overflow"))
                })
                .collect::<Result<Vec<_>>>()?;
            nodes.push(crate::operation_router::GraphPolicyNode {
                coordinate,
                operation: plan.tool().operation(),
                replay_identity: plan.replay_identity(),
                footprint_fingerprint: plan.footprint().fingerprint(),
                dependencies,
            });
        }
        Ok(crate::operation_router::GraphPolicyRequest {
            job_id: id.to_owned(),
            graph_fingerprint: graph.fingerprint(),
            nodes,
        })
    }

    pub(crate) async fn before_graph_run(&self, ctx: &ToolContext, id: &str) -> Result<()> {
        let Some(router) = self.graph_policy.current()? else {
            return Ok(());
        };
        router.before_run(ctx, self.graph_policy_request(id)?).await
    }

    fn graph_node_policy_request(
        &self,
        id: &str,
        coordinate: usize,
    ) -> Result<crate::operation_router::GraphNodePolicyRequest> {
        let graph = self
            .manager
            .graph(id)
            .map_err(|_| Error::Denied("Graph activation cannot read sealed Graph"))?;
        let plans = self
            .manager
            .shared_plans(id)
            .map_err(|_| Error::Denied("Graph activation cannot read NodePlans"))?;
        let index = coordinate
            .checked_sub(1)
            .ok_or(Error::Denied("Graph activation coordinate is invalid"))?;
        let step = graph
            .steps()
            .get(index)
            .ok_or(Error::Denied("Graph activation coordinate is invalid"))?;
        let plan = plans
            .get(index)
            .ok_or(Error::Denied("Graph activation NodePlan is unavailable"))?;
        let node_coordinate = NodeCoordinate::new(
            u32::try_from(coordinate)
                .map_err(|_| Error::Protocol("Graph activation coordinate overflow"))?,
        )
        .map_err(|_| Error::Protocol("Graph activation coordinate is invalid"))?;
        let graph_fingerprint = graph.fingerprint();
        let mut dependency_receipts = Vec::new();
        let mut activation_receipts = Vec::new();
        for dependency in step.when.dependencies() {
            let status = self
                .manager
                .node_state(id, dependency)
                .map_err(|_| Error::Protocol("Graph dependency state is unavailable"))?
                .result()
                .ok_or(Error::Protocol(
                    "Graph policy activation requires settled declared dependencies",
                ))?;
            let coordinate = NodeCoordinate::new(
                u32::try_from(dependency)
                    .map_err(|_| Error::Protocol("Graph dependency coordinate overflow"))?,
            )
            .map_err(|_| Error::Protocol("Graph dependency coordinate is invalid"))?;
            dependency_receipts.push(crate::operation_router::GraphDependencyReceipt {
                coordinate: coordinate.get(),
                status,
            });
            activation_receipts.push(aw_tools::coordination::ActivationReceipt {
                coordinate,
                outcome: status.primary,
                public_result: None,
            });
        }
        aw_tools::coordination::GraphActivationContext::new(
            &graph_fingerprint,
            node_coordinate,
            &activation_receipts,
        )
        .map_err(|_| Error::Protocol("Graph activation context is not dependency-closed"))?;
        Ok(crate::operation_router::GraphNodePolicyRequest {
            job_id: id.to_owned(),
            graph_fingerprint,
            coordinate: node_coordinate.get(),
            operation: plan.tool().operation(),
            replay_identity: plan.replay_identity(),
            dependency_receipts,
        })
    }

    async fn execute_node(
        self: &Arc<Self>,
        ctx: &ToolContext,
        id: &str,
        coordinate: usize,
        cancellation: CancellationToken,
        files: &FileObserver,
    ) -> Result<Status> {
        let Some(router) = self.graph_policy.current()? else {
            return self
                .execute_node_local(ctx, id, coordinate, cancellation, files)
                .await;
        };
        let request = self.graph_node_policy_request(id, coordinate)?;
        let original: Arc<dyn crate::operation_router::GraphNodeOriginalExecutor> =
            Arc::new(PreparedGraphNodeExecutor {
                host: self.clone(),
                ctx: ctx.clone(),
                id: id.to_owned(),
                coordinate,
                cancellation,
                files: files.clone(),
            });
        router.execute_node(ctx, request, original).await
    }

    async fn execute_node_local(
        &self,
        ctx: &ToolContext,
        id: &str,
        coordinate: usize,
        cancellation: CancellationToken,
        files: &FileObserver,
    ) -> Result<Status> {
        let plans = self.execution_plans(id)?;
        let plan = Self::node_plan(&plans, coordinate)?;
        if plan.tool().is_shell() {
            self.execute_shell_node(ctx, id, plan, cancellation).await
        } else if cancellation.is_cancelled() {
            Err(Error::Cancelled)
        } else if plan.tool().is_agent() {
            self.execute_host_tool_node(ctx, id, plan, cancellation)
                .await
        } else {
            self.execute_native_plan(ctx, id, &plans, coordinate, cancellation, files)
                .await
        }
    }

    async fn execute_host_tool_node(
        &self,
        ctx: &ToolContext,
        id: &str,
        plan: &NodePlan,
        cancellation: CancellationToken,
    ) -> Result<Status> {
        let coordinate = plan.coordinate();
        let (_node_key, claimed_sequence) = self.claim_exact(&ctx.actor, id, coordinate)?;
        if cancellation.is_cancelled() {
            self.settle_unlaunched(id, coordinate, claimed_sequence)?;
            return Err(Error::Cancelled);
        }
        let binding = self.claimed_binding(&ctx.actor, id, coordinate, claimed_sequence, plan)?;
        // Keep all fallible preparation on the Claimed side of Start.
        // The executor slot can disappear after the live binding check.
        let start = || {
            let host = self
                .graph_host_tools
                .binding(aw_tools::OperationId::Agent)?
                .ok_or(Error::Denied(
                    "prepared Agent Graph executor is unavailable",
                ))?;
            if host.runtime_binding() != plan.runtime_binding() {
                return Err(Error::Denied(
                    "prepared Agent Graph executor generation changed before execution",
                ));
            }
            let tool = host.tool();
            if !tool.is_available() || tool.validate(plan.arguments()).is_err() {
                return Err(Error::Denied(
                    "prepared Agent Graph arguments/executor are no longer valid",
                ));
            }
            let ownership = ExecutionOwnershipScope::from_trusted_host(
                self.execution_ref(id, Some(coordinate))?.canonical(),
                cancellation.clone(),
            )?;
            self.attach_exact_result(id, coordinate, plan.budget().result_bytes)?;
            let sequence = self.start_exact(&ctx.actor, id, coordinate, claimed_sequence, true)?;
            Ok((tool, ownership, sequence))
        };
        let (tool, ownership, running_sequence) = match start() {
            Ok(started) => started,
            Err(error) => {
                self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                return Err(error);
            }
        };

        let mut hash = Sha256::new();
        hash.update(b"aw-graph-host-node-call-v1\0");
        for part in [ctx.call_id.as_bytes(), id.as_bytes()] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        }
        hash.update((coordinate as u64).to_be_bytes());
        hash.update(plan.replay_identity());
        let call_id = format!("gn_{:x}", hash.finalize());
        let node_ctx = ToolContext {
            actor: ctx.actor.clone(),
            turn_id: ctx.turn_id,
            call_id,
            source: binding.source.clone(),
            effect: binding.effect.clone(),
            execution_site: binding.execution_site.clone(),
            cancellation: cancellation.clone(),
            result_budget_bytes: plan.budget().result_bytes,
            identity: ctx.identity.clone(),
            scope: ctx.scope.clone(),
            execution_owner: ctx.execution_owner.clone(),
            resource_domain: ctx.resource_domain.clone(),
            execution_scope: Some(ownership.clone()),
            live_step_gate: None,
        };

        let output = tool.execute(node_ctx, plan.arguments()).await;
        ownership.wait_quiescent().await;
        let output = match output {
            Ok(output) => output,
            Err(error) => {
                let _ = self
                    .manager
                    .finish_output(id, coordinate, OutputStream::Result);
                let unknown = Status {
                    primary: Primary::Unknown,
                    more: false,
                    incomplete: ownership.is_unresolved(),
                };
                self.settle(
                    id,
                    coordinate,
                    NodeState::Running {
                        sequence: running_sequence,
                    },
                    unknown,
                )?;
                return Err(error);
            }
        };
        output.validate()?;
        if output.content.len() > plan.budget().result_bytes {
            let _ = self
                .manager
                .finish_output(id, coordinate, OutputStream::Result);
            let unknown = Status {
                primary: Primary::Unknown,
                more: false,
                incomplete: false,
            };
            self.settle(
                id,
                coordinate,
                NodeState::Running {
                    sequence: running_sequence,
                },
                unknown,
            )?;
            return Err(Error::Limit(
                "Agent Graph node result exceeds captured semantic ceiling",
            ));
        }
        let retained = self
            .manager
            .append_output(
                id,
                coordinate,
                OutputStream::Result,
                output.content.as_bytes(),
            )
            .map_err(|_| Error::Protocol("Agent Graph node result retention failed"))?;
        if retained != output.content.len()
            || self
                .manager
                .finish_output(id, coordinate, OutputStream::Result)
                .is_err()
        {
            let unknown = Status {
                primary: Primary::Unknown,
                more: false,
                incomplete: false,
            };
            self.settle(
                id,
                coordinate,
                NodeState::Running {
                    sequence: running_sequence,
                },
                unknown,
            )?;
            return Err(Error::Protocol(
                "Agent Graph node result could not be retained exactly",
            ));
        }
        let status = if ownership.is_unresolved() {
            Status {
                primary: Primary::Unknown,
                more: false,
                incomplete: true,
            }
        } else {
            Status {
                primary: if output.is_error {
                    Primary::Fail
                } else {
                    Primary::Ok
                },
                more: false,
                incomplete: false,
            }
        };
        self.settle(
            id,
            coordinate,
            NodeState::Running {
                sequence: running_sequence,
            },
            status,
        )?;
        Ok(status)
    }

    /// Execute one V1 native node. Result capacity is reserved while Claimed,
    /// before durable-live Start releases the node into a filesystem effect.
    pub async fn execute_native_node(
        &self,
        ctx: &ToolContext,
        id: &str,
        coordinate: usize,
        cancellation: CancellationToken,
    ) -> Result<Status> {
        if cancellation.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let plans = self.execution_plans(id)?;
        self.execute_native_plan(
            ctx,
            id,
            &plans,
            coordinate,
            cancellation,
            &FileObserver::default(),
        )
        .await
    }

    async fn execute_native_plan(
        &self,
        ctx: &ToolContext,
        id: &str,
        plans: &Arc<[NodePlan]>,
        coordinate: usize,
        cancellation: CancellationToken,
        files: &FileObserver,
    ) -> Result<Status> {
        let plan = Self::node_plan(plans, coordinate)?;
        let native = plan
            .tool()
            .native()
            .ok_or(Error::Denied("Job node is not a native filesystem node"))?;
        let (_node_key, claimed_sequence) = self.claim_exact(&ctx.actor, id, coordinate)?;
        if cancellation.is_cancelled() {
            self.settle_unlaunched(id, coordinate, claimed_sequence)?;
            return Err(Error::Cancelled);
        }
        let binding = self.claimed_binding(&ctx.actor, id, coordinate, claimed_sequence, plan)?;
        if let Err(error) = self.attach_exact_result(id, coordinate, plan.budget().result_bytes) {
            self.settle_unlaunched(id, coordinate, claimed_sequence)?;
            return Err(error);
        }
        // Construct every fallible semantic input while the node is still only
        // Claimed. Once Start commits, execution goes through the canonical
        // shared direct engine; AW contributes only authority and projection.
        if self.manager.task_binding(id).is_err() {
            self.settle_unlaunched(id, coordinate, claimed_sequence)?;
            return Err(Error::Protocol("Job Task binding unavailable"));
        }
        let request = match parse_request(native, plan.arguments(), self.tool_limits) {
            Ok(request) => request,
            Err(error) => {
                self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                return Err(error);
            }
        };
        if let Some(route) = &self.source_graph {
            let Some(route) = route.upgrade() else {
                self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                return Err(Error::Denied("original source Graph owner is gone"));
            };
            let constructor = match self.graph_constructor(&ctx.actor) {
                Ok(constructor) => constructor,
                Err(error) => {
                    self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                    return Err(error);
                }
            };
            // Compare the exact constructor captured by the sealed plan;
            // the route atomically revalidates both actual snapshots.
            if source_graph_authority_hash(
                &ctx.actor,
                &constructor,
                binding_hash(&ctx.actor, &binding),
            ) != plan.authority_binding()
            {
                self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                return Err(Error::Denied("original source Graph authority changed"));
            }
            let running_sequence =
                match self.start_exact(&ctx.actor, id, coordinate, claimed_sequence, true) {
                    Ok(sequence) => sequence,
                    Err(error) => {
                        self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                        return Err(error);
                    }
                };
            let node = self
                .manager
                .running_node(id, coordinate, running_sequence)
                .map_err(|_| Error::Protocol("original Running Graph node unavailable"))?;
            let result = route
                .execute_node(crate::native_filesystem::SourceGraphNodeRequest {
                    context: ctx,
                    node: &node,
                    constructor: &constructor,
                    binding: &binding,
                    cancellation,
                })
                .await;
            let (output, status) = match result {
                Ok(result) => (result.output, result.status),
                Err(error) => {
                    // A rejected/uncertain source admission never falls back
                    // to the local native engine.
                    (
                        ToolOutput::error(aw_tools::task::bounded_task_error(error.to_string())),
                        Status {
                            primary: Primary::Unknown,
                            more: false,
                            incomplete: true,
                        },
                    )
                }
            };
            return self.settle_native_result(
                id,
                plan,
                running_sequence,
                output,
                status,
                |_, transition| {
                    route
                        .settle_node(ctx, &node, transition)
                        .map_err(|_| aw_tools::filesystem::job::JournalError::OutcomeUnknown)
                },
            );
        }
        let Some(root) = &self.root else {
            self.settle_unlaunched(id, coordinate, claimed_sequence)?;
            return Err(Error::Denied("Job has no native filesystem authority"));
        };
        let mut root = match root.finite_worker(|path| {
            self.with_finite_layout_owner(id, |epoch, router, owner, reference| {
                let path = path.ok_or(Error::Denied(
                    "routed finite Job requires a configured root",
                ))?;
                Ok(RoutedHandoff {
                    slot: self.agent_jobs.clone(),
                    epoch,
                    router: router.clone(),
                    admission: router.prepare_finite_native_worker(owner, reference, path)?,
                })
            })
        }) {
            Ok(root) => root,
            Err(error) => {
                self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                return Err(error);
            }
        };
        let direct_limits = direct_limits(self.tool_limits, plan.budget().result_bytes, &request);
        let running_sequence =
            match self.start_exact(&ctx.actor, id, coordinate, claimed_sequence, true) {
                Ok(sequence) => sequence,
                Err(error) => {
                    self.settle_unlaunched(id, coordinate, claimed_sequence)?;
                    return Err(error);
                }
            };
        let call = files.call(ctx, root.as_ref()).filter(|_| {
            binding.source == ctx.source
                && binding.execution_site == ctx.execution_site
                && binding.claim_route.is_none()
        });
        let observe = call.is_some();
        // Start can precede a wait for the blocking pool. Check the original
        // grant and the sealed paths on the worker, before entering the engine.
        let plans = Arc::clone(plans);
        let authority = self.authority.clone();
        let actor = ctx.actor.clone();
        let executed = aw_tools::asynchronous::run_blocking(move || {
            if cancellation.is_cancelled() {
                return ControlFlow::Break(Error::Cancelled);
            }
            if let Err(error) =
                authority.with_revalidated_binding(&actor, &binding, || root.recheck())
            {
                return ControlFlow::Break(error);
            }
            let sealed = plans[coordinate - 1].footprint();
            if !request
                .footprint(root.as_ref())
                .is_ok_and(|current| current.is_subset_of(sealed))
            {
                return ControlFlow::Break(Error::Denied(
                    "filesystem topology changed after Job preflight; restart the Graph",
                ));
            }
            let mut fact = None;
            let result = aw_tools::filesystem::direct::execute_observed(
                root.as_ref(),
                request,
                direct_limits,
                None,
                &|| cancellation.is_cancelled(),
                observe.then_some(&mut fact),
            );
            ControlFlow::Continue(result.map(|output| (output, fact)))
        })
        .await;
        let mut observation = None;
        let (output, status) = match executed {
            Ok(ControlFlow::Break(error)) => {
                self.settle_proven_unlaunched(
                    id,
                    coordinate,
                    NodeState::Running {
                        sequence: running_sequence,
                    },
                )?;
                return Err(error);
            }
            Ok(ControlFlow::Continue(Ok((output, fact)))) => match graph_output(output) {
                Ok(result) => {
                    if !result.output.is_error {
                        observation = call.zip(fact);
                    }
                    (result.output, result.status)
                }
                Err(error) => error_result(native, error),
            },
            Ok(ControlFlow::Continue(Err(error))) => direct_error_result(error),
            Err(_) => error_result(
                native,
                Error::Protocol(
                    "canonical filesystem worker failed; inspect workspace before retrying",
                ),
            ),
        };
        let status =
            self.settle_native_result(id, plan, running_sequence, output, status, |_, _| Ok(()))?;
        // Only the original manager's successful terminal transition is evidence.
        if let Some((mut call, fact)) =
            observation.filter(|_| matches!(status.primary, Primary::Ok | Primary::Unchanged))
        {
            call.node = Some(FileNode {
                job: id.to_owned(),
                coordinate,
            });
            files.emit(call, fact);
        }
        Ok(status)
    }

    fn settle_native_result(
        &self,
        id: &str,
        plan: &NodePlan,
        running_sequence: u64,
        output: ToolOutput,
        status: Status,
        persist: impl FnOnce(
            &str,
            aw_tools::filesystem::job::Transition,
        )
            -> std::result::Result<(), aw_tools::filesystem::job::JournalError>,
    ) -> Result<Status> {
        let coordinate = plan.coordinate();
        let settle = |result| {
            let _gate = self
                .transition_gate
                .lock()
                .map_err(|_| Error::Protocol("Job transition gate poisoned"))?;
            let sequence = self.transition_sequence(id)?;
            self.manager
                .settle(
                    id,
                    coordinate,
                    NodeState::Running {
                        sequence: running_sequence,
                    },
                    result,
                    sequence,
                    persist,
                )
                .map_err(|_| Error::Protocol("Job node settlement failed"))
        };
        if output.content.len() > plan.budget().result_bytes {
            let _ = self
                .manager
                .finish_output(id, coordinate, OutputStream::Result);
            let unknown = Status {
                primary: Primary::Unknown,
                more: false,
                incomplete: false,
            };
            settle(unknown)?;
            return Err(Error::Limit("Job result exceeds captured semantic ceiling"));
        }
        let retained = self
            .manager
            .append_output(
                id,
                coordinate,
                OutputStream::Result,
                output.content.as_bytes(),
            )
            .map_err(|_| Error::Protocol("Job result spool write failed"))?;
        if retained != output.content.len()
            || self
                .manager
                .finish_output(id, coordinate, OutputStream::Result)
                .is_err()
        {
            let unknown = Status {
                primary: Primary::Unknown,
                more: false,
                incomplete: false,
            };
            settle(unknown)?;
            return Err(Error::Protocol(
                "Job result retention failed after execution",
            ));
        }
        settle(status)?;
        Ok(status)
    }

    fn skip(&self, id: &str, coordinate: usize) -> Result<()> {
        let _gate = self
            .transition_gate
            .lock()
            .map_err(|_| Error::Protocol("Job transition gate poisoned"))?;
        let sequence = self.transition_sequence(id)?;
        self.manager
            .skip(id, coordinate, sequence, |_, _| Ok(()))
            .map_err(|_| Error::Protocol("Job conditional/cancellation skip failed"))
    }

    /// Graph-runner panic/fatal-host fallback. No node effect is
    /// re-executed: pending nodes skip, Claimed nodes are proven unlaunched,
    /// and Running nodes become unknown because their effect may have happened.
    pub fn settle_runner_abort(&self, id: &str) -> Result<()> {
        let snapshot = self
            .manager
            .runtime_snapshot(id)
            .map_err(|_| Error::Denied("Job is unavailable"))?;
        if snapshot.lifecycle == aw_tools::filesystem::job::Lifecycle::Terminal {
            return Ok(());
        }
        let _ = self.revoke(id);
        loop {
            let mut progressed = false;
            for coordinate in self
                .manager
                .skippable(id)
                .map_err(|_| Error::Protocol("Job abort skip projection failed"))?
            {
                self.skip(id, coordinate)?;
                progressed = true;
            }
            for (coordinate, state) in self
                .manager
                .pending_reattach(id)
                .map_err(|_| Error::Protocol("Job abort in-flight projection failed"))?
            {
                match state {
                    NodeState::Claimed { sequence } => {
                        self.settle_unlaunched(id, coordinate, sequence)?;
                        progressed = true;
                    }
                    NodeState::Running { sequence } => {
                        self.settle(
                            id,
                            coordinate,
                            NodeState::Running { sequence },
                            Status {
                                primary: Primary::Unknown,
                                more: false,
                                incomplete: false,
                            },
                        )?;
                        progressed = true;
                    }
                    NodeState::Pending | NodeState::Terminal { .. } => {}
                }
            }
            if self
                .manager
                .runtime_snapshot(id)
                .map_err(|_| Error::Protocol("Job disappeared during abort settlement"))?
                .lifecycle
                == aw_tools::filesystem::job::Lifecycle::Terminal
            {
                return Ok(());
            }
            if !progressed {
                return Err(Error::Protocol(
                    "native Job runner aborted without a safely settleable state",
                ));
            }
        }
    }

    /// Drive one prepared Graph to terminal state. Runnable waves are selected
    /// by the shared manager (conditions, width, global permits and conflict
    /// order); effects inside one wave run concurrently without detached tasks.
    pub async fn run_graph(
        self: &Arc<Self>,
        ctx: &ToolContext,
        id: &str,
        cancellation: CancellationToken,
    ) -> Result<aw_tools::filesystem::job_manager::Snapshot> {
        self.run_graph_observed(ctx, id, cancellation, &FileObserver::default())
            .await
    }

    pub(crate) async fn run_graph_observed(
        self: &Arc<Self>,
        ctx: &ToolContext,
        id: &str,
        cancellation: CancellationToken,
        files: &FileObserver,
    ) -> Result<Snapshot> {
        loop {
            let snapshot = self
                .manager
                .runtime_snapshot(id)
                .map_err(|_| Error::Denied("Job is unavailable"))?;
            if snapshot.lifecycle == aw_tools::filesystem::job::Lifecycle::Terminal {
                return Ok(snapshot);
            }
            if cancellation.is_cancelled()
                && snapshot.lifecycle == aw_tools::filesystem::job::Lifecycle::Running
            {
                self.cancel(id)?;
            }

            for coordinate in self
                .manager
                .skippable(id)
                .map_err(|_| Error::Protocol("Job skip projection failed"))?
            {
                self.skip(id, coordinate)?;
            }
            let runnable = self
                .manager
                .runnable(id)
                .map_err(|_| Error::Protocol("Job runnable projection failed"))?;
            if runnable.is_empty() {
                // Use the pre-skip revision: a skipped node may unblock more
                // skips, which must not wait for another Job's permit.
                match self
                    .manager
                    .runner_wait(id, snapshot.sequence)
                    .map_err(|_| Error::Protocol("Job runner state is unavailable"))?
                {
                    Some(mut wait) => tokio::select! {
                        _ = cancellation.cancelled() => {},
                        _ = wait.job.changed() => {},
                        _ = wait.capacity => {},
                    },
                    None => tokio::task::yield_now().await,
                }
                continue;
            }

            let mut wave = FuturesUnordered::new();
            for coordinate in runnable {
                let token = cancellation.clone();
                wave.push(async move {
                    (
                        coordinate,
                        self.execute_node(ctx, id, coordinate, token, files).await,
                    )
                });
            }
            let mut fatal = None;
            while let Some((coordinate, outcome)) = wave.next().await {
                if let Err(error) = outcome {
                    let state = self
                        .manager
                        .node_state(id, coordinate)
                        .map_err(|_| Error::Protocol("Job node disappeared during execution"))?;
                    if matches!(state, NodeState::Terminal { .. }) {
                        continue;
                    }
                    if cancellation.is_cancelled() {
                        continue;
                    }
                    if matches!(state, NodeState::Pending)
                        && self.node_live(&ctx.actor, id, coordinate)
                    {
                        // Transient global admission contention: retry on the
                        // next scheduler turn without duplicating an effect.
                        tokio::task::yield_now().await;
                        continue;
                    }
                    // Internal runner failure is not an ordinary Graph result.
                    // Stop admitting/effecting new work, but keep polling every
                    // already-started sibling until its process/output custody
                    // has quiesced before authoritative abort settlement.
                    fatal = Some(error);
                    cancellation.cancel();
                    let _ = self.revoke(id);
                }
            }
            if let Some(error) = fatal {
                self.settle_runner_abort(id)?;
                return Err(error);
            }
        }
    }

    pub(crate) fn cancel(&self, id: &str) -> Result<()> {
        let _gate = self
            .transition_gate
            .lock()
            .map_err(|_| Error::Protocol("Job transition gate poisoned"))?;
        let sequence = self.transition_sequence(id)?;
        self.manager
            .cancel(id, sequence, |_, _| Ok(()))
            .map_err(|_| Error::Protocol("Job cancellation intent failed"))
    }

    pub(crate) async fn prepare_cancel_control(&self) -> PreparedCancelControl<'_> {
        PreparedCancelControl {
            host: self,
            _control: self.control_gate.lock().await,
        }
    }

    #[cfg(test)]
    pub(crate) async fn test_control_lock(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.control_gate.lock().await
    }

    pub fn revoke(&self, id: &str) -> Result<()> {
        let _gate = self
            .transition_gate
            .lock()
            .map_err(|_| Error::Protocol("Job transition gate poisoned"))?;
        let sequence = self.transition_sequence(id)?;
        self.manager
            .revoke(id, sequence, |_, _| Ok(()))
            .map_err(|_| Error::Protocol("Job revocation intent failed"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{configure, LocalToolOptions, ToolMode};
    use aw_agent_core::{
        Agent, AgentOptions, ModelCall, ModelFuture, ModelOutput, Provider, ToolEffect, ToolSource,
    };
    use std::{
        fs,
        path::{Path, PathBuf},
        sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        },
    };

    struct ExistingTool;
    impl AgentTool for ExistingTool {
        fn spec(&self) -> aw_agent_core::ToolSpec {
            aw_agent_core::ToolSpec {
                name: "existing".into(),
                description: "fixture".into(),
                parameters: serde_json::json!({"type":"object","additionalProperties":false}),
                effect: ToolEffect::Read,
            }
        }
        fn validate(&self, value: &Value) -> aw_agent_core::Result<()> {
            if value.as_object().is_some_and(serde_json::Map::is_empty) {
                Ok(())
            } else {
                Err(aw_agent_core::Error::Denied("fixture args"))
            }
        }
        fn execute<'a>(
            &'a self,
            _ctx: ToolContext,
            _arguments: &'a Value,
        ) -> aw_agent_core::ToolFuture<'a> {
            Box::pin(async { Ok(ToolOutput::text("ok")) })
        }
    }

    struct FakeAgentTool {
        calls: Arc<AtomicUsize>,
        receipt: &'static str,
    }
    impl AgentTool for FakeAgentTool {
        fn spec(&self) -> aw_agent_core::ToolSpec {
            aw_agent_core::ToolSpec {
                name: "agent".into(),
                description: "fixture Agent constructor".into(),
                parameters: serde_json::json!({
                    "type":"object",
                    "properties":{"task":{"type":"string"}},
                    "required":["task"],
                    "additionalProperties":false
                }),
                effect: ToolEffect::Process,
            }
        }
        fn validate(&self, value: &Value) -> aw_agent_core::Result<()> {
            value
                .get("task")
                .and_then(Value::as_str)
                .filter(|task| !task.is_empty())
                .map(|_| ())
                .ok_or(aw_agent_core::Error::Denied("fixture Agent needs task"))
        }
        fn execute<'a>(
            &'a self,
            _ctx: ToolContext,
            _arguments: &'a Value,
        ) -> aw_agent_core::ToolFuture<'a> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let receipt = self.receipt;
            Box::pin(async move { Ok(ToolOutput::text(receipt)) })
        }
    }

    struct LeaseHoldingAgentTool {
        calls: Arc<AtomicUsize>,
        entered: Arc<tokio::sync::Notify>,
        release: Arc<tokio::sync::Notify>,
        node_context: Arc<std::sync::Mutex<Option<ToolContext>>>,
    }

    impl AgentTool for LeaseHoldingAgentTool {
        fn spec(&self) -> aw_agent_core::ToolSpec {
            aw_agent_core::ToolSpec {
                name: "agent".into(),
                description: "fixture Agent constructor with owned descendant".into(),
                parameters: serde_json::json!({
                    "type":"object",
                    "properties":{"task":{"type":"string"}},
                    "required":["task"],
                    "additionalProperties":false
                }),
                effect: ToolEffect::Process,
            }
        }

        fn validate(&self, value: &Value) -> aw_agent_core::Result<()> {
            value
                .get("task")
                .and_then(Value::as_str)
                .filter(|task| !task.is_empty())
                .map(|_| ())
                .ok_or(aw_agent_core::Error::Denied("fixture Agent needs task"))
        }

        fn execute<'a>(
            &'a self,
            ctx: ToolContext,
            _arguments: &'a Value,
        ) -> aw_agent_core::ToolFuture<'a> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let entered = self.entered.clone();
            let release = self.release.clone();
            let node_context = self.node_context.clone();
            Box::pin(async move {
                let scope = ctx
                    .execution_scope
                    .as_ref()
                    .ok_or(aw_agent_core::Error::Protocol(
                        "Graph Agent node lost execution ownership scope",
                    ))?;
                let lease = scope.acquire()?;
                *node_context.lock().unwrap() = Some(ctx);
                tokio::spawn(async move {
                    release.notified().await;
                    drop(lease);
                });
                entered.notify_one();
                Ok(ToolOutput::text(
                    "/d:0/i:0/p:0/a:child agent idle rev=7 turn=t:1 outcome=ok",
                ))
            })
        }
    }

    struct UnusedProvider;
    impl Provider for UnusedProvider {
        fn invoke<'a>(&'a self, _: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async {
                Err(aw_agent_core::Error::Protocol(
                    "provider must not be called by JobHost fixture",
                ))
            })
        }
    }

    struct Temp {
        root: PathBuf,
        workspace: PathBuf,
    }
    impl Temp {
        fn new() -> Self {
            let mut random = [0u8; 8];
            getrandom::fill(&mut random).unwrap();
            let root = std::env::temp_dir().join(format!(
                "aw-job-host-{}-{}",
                std::process::id(),
                random
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>()
            ));
            let workspace = root.join("workspace");
            fs::create_dir_all(&workspace).unwrap();
            Self { root, workspace }
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn agent(root: &Path, actor: PrincipalId, mode: ToolMode) -> Agent {
        let builder = Agent::builder().model(
            Arc::new(UnusedProvider),
            AgentOptions::new("fixture", "model"),
        );
        let tools = LocalToolOptions {
            root: root.to_owned(),
            mode,
            execution_site: "local".into(),
            bash: None,
            process_input: false,
            local_process_containment: Default::default(),
            agent_jobs: Default::default(),
            events: Default::default(),
            operation_router: Default::default(),
            graph_policy_router: Default::default(),
            graph_host_tools: Default::default(),
            allow_agent_graph: false,
            allow_wake: false,
            durable_jobs: false,
            private_state_dir: None,
            selected_tools: Vec::new(),
            require_write_approval: false,
            require_bash_approval: false,
            concurrency: crate::LocalToolConcurrency::default(),
            limits: crate::LocalToolLimits::default(),
        };
        configure(builder, actor, &tools).unwrap().build().unwrap()
    }

    fn context(agent: &Agent, actor: PrincipalId, call_id: &str) -> ToolContext {
        ToolContext {
            actor,
            turn_id: 1,
            call_id: call_id.into(),
            source: ToolSource::trusted_host(),
            effect: ToolEffect::Unknown,
            execution_site: "local".into(),
            cancellation: aw_agent_core::CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: agent.default_identity().unwrap(),
            scope: Some(aw_agent_core::InvocationScope {
                session_id: "session-a".into(),
                branch_id: "main".into(),
            }),
            execution_owner: Some(
                aw_agent_core::AgentExecutionBinding::from_trusted_host(
                    "/d:0/i:0/p:0/a:0",
                    "session-a",
                    "main",
                )
                .unwrap(),
            ),
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        }
    }

    fn host(temp: &Temp, agent: &Agent, limits: Limits) -> Arc<JobHost> {
        Arc::new(
            JobHost::new(
                Arc::new(aw_platform::scoped_fs::Root::open(&temp.workspace).unwrap()),
                agent.tool_binding_authority(),
                "session-a",
                "main",
                limits,
            )
            .unwrap(),
        )
    }

    fn host_with_graph_agent(
        temp: &Temp,
        agent: &Agent,
        graph_host_tools: Arc<crate::operation_router::GraphHostToolSlot>,
    ) -> Arc<JobHost> {
        Arc::new(
            JobHost::new_with_config(
                Arc::new(aw_platform::scoped_fs::Root::open(&temp.workspace).unwrap()),
                agent.tool_binding_authority(),
                JobHostConfig {
                    session: "session-a".into(),
                    branch: "main".into(),
                    tool_limits: crate::LocalToolLimits::default(),
                    shells: shell::ShellRegistry::default(),
                    native_tools: Arc::new(Vec::new()),
                    parallelism: Arc::new(
                        GraphParallelism::new(crate::LocalToolConcurrency::default()).unwrap(),
                    ),
                    exposure: Arc::new(
                        ExposureIndex::new(
                            crate::LocalToolLimits::default().jobs.max_retained_jobs,
                        )
                        .unwrap(),
                    ),
                    agent_jobs: Default::default(),
                    graph_policy: Default::default(),
                    graph_host_tools,
                    max_graph_nodes: aw_tools::filesystem::batch::MAX_OPS,
                },
            )
            .unwrap(),
        )
    }

    #[test]
    fn turn_tree_cursor_cannot_move_to_an_identically_configured_host() {
        let temp = Temp::new();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let original = host(&temp, &agent, Limits::default());
        let replacement = host(&temp, &agent, Limits::default());
        let grant = original.jobs_list_authority_fingerprint(&actor).unwrap();
        assert_eq!(
            grant,
            replacement.jobs_list_authority_fingerprint(&actor).unwrap()
        );
        let turn = "/d:0/i:0/p:0/a:0/t:1";
        let token = original
            .turn_tree_cursors(turn, &grant)
            .encode("sealed", None, "")
            .unwrap();
        assert!(original
            .turn_tree_cursors(turn, &grant)
            .decode(&token)
            .is_ok());
        assert!(replacement
            .turn_tree_cursors(turn, &grant)
            .decode(&token)
            .is_err());
    }

    #[test]
    fn fallback_list_projection_cannot_rebind_a_cursor_to_a_replacement_grant() {
        let temp = Temp::new();
        let actor = PrincipalId::new("local").unwrap();
        let mut agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(&temp, &agent, Limits::default());
        for id in ["first", "second"] {
            let origin = host.finite_origin(id, None);
            host.exposure.reserve_finite(id, origin).unwrap();
            host.exposure.publish_finite(id, origin).unwrap();
        }
        let page = host.with_list_page(&actor, None, 1, |scope, _, next| {
            agent
                .revoke_registered_source_tool(&actor, "jobs_list", &ToolSource::trusted_host())
                .unwrap();
            agent
                .permit_registered_host_tool(actor.clone(), "jobs_list")
                .unwrap();
            Ok(scope.encode(next.unwrap()))
        });
        assert!(matches!(
            page,
            Err(Error::Denied(
                "jobs_list authority changed during projection"
            ))
        ));
    }

    #[test]
    fn fallback_list_cut_excludes_delayed_publication_on_page_and_row_resume() {
        let temp = Temp::new();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(&temp, &agent, Limits::default());
        fs::write(temp.workspace.join("a.txt"), "page cut\n").unwrap();
        let mut ctx = context(&agent, actor.clone(), "page-cut");
        let ids = (0..4)
            .map(|i| {
                ctx.call_id = format!("page-cut-{i}");
                let job = host
                    .prepare(
                        &ctx,
                        &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
                    )
                    .unwrap();
                let id = host.admit(job).unwrap();
                if i != 1 {
                    host.expose(&id).unwrap();
                }
                id
            })
            .collect::<Vec<_>>();
        let (_, next) = host.list_jobs(&actor, None, 2).unwrap();
        let next = next.unwrap();
        let mut corrupt = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(&next)
            .unwrap();
        corrupt[0] ^= 1;
        let corrupt = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(corrupt);
        assert!(host.list_jobs(&actor, Some(&corrupt), 2).is_err());
        let replacement = self::host(&temp, &agent, Limits::default());
        assert!(matches!(
            replacement.list_jobs(&actor, Some(&next), 2),
            Err(Error::Denied("jobs_list cursor is stale or unauthorized"))
        ));
        let full = host.list_jobs_page(&actor, None, 4).unwrap();
        host.expose(&ids[1]).unwrap();

        let (tail, end) = host.list_jobs(&actor, Some(&next), 4).unwrap();
        assert_eq!(
            tail.iter().map(|row| &row.id).collect::<Vec<_>>(),
            [&ids[0]]
        );
        assert!(end.is_none());
        let rows = host
            .list_jobs_page(&actor, Some(&full.items[0].after_cursor), 4)
            .unwrap();
        assert_eq!(
            rows.items
                .iter()
                .map(|row| &row.snapshot.as_ref().unwrap().id)
                .collect::<Vec<_>>(),
            [&ids[2], &ids[0]]
        );
        let (fresh, _) = host.list_jobs(&actor, None, 4).unwrap();
        assert_eq!(
            fresh.iter().map(|row| &row.id).collect::<Vec<_>>(),
            ids.iter().rev().collect::<Vec<_>>()
        );
    }

    // Single-row Store stand-in: the router makes only the exact reserved ref
    // observable on publication. Job admission, exposure and lookup are real.
    #[derive(Default)]
    struct PublicationProbe {
        reserved: std::sync::OnceLock<(crate::agent_jobs::FiniteExposureOwner, String)>,
        published: std::sync::OnceLock<String>,
        labels: AtomicUsize,
    }

    impl crate::agent_jobs::AgentJobRouter for PublicationProbe {
        fn hold_native_tool_layout(
            &self,
            _: &ToolContext,
            _: &std::path::Path,
        ) -> Result<Box<dyn Send>> {
            Ok(Box::new(())) // Publication fixture has no Store-owned root.
        }

        fn list_namespace(&self) -> Option<&str> {
            self.labels.fetch_add(1, Ordering::Relaxed);
            Some("fixture-store")
        }

        fn reserve_finite(
            &self,
            owner: &crate::agent_jobs::FiniteExposureOwner,
            reference: &str,
            _: usize,
        ) -> Result<()> {
            self.reserved
                .set((owner.clone(), reference.into()))
                .unwrap();
            Ok(())
        }

        fn publish_finite(
            &self,
            owner: &crate::agent_jobs::FiniteExposureOwner,
            reference: &str,
        ) -> Result<()> {
            let (reserved_owner, reserved_ref) = self.reserved.get().unwrap();
            assert_eq!((owner, reference), (reserved_owner, reserved_ref.as_str()));
            self.published.set(reserved_ref.clone()).unwrap();
            Ok(())
        }

        fn get<'a>(
            &'a self,
            _: &'a ToolContext,
            _: crate::agent_jobs::AgentJobGet,
        ) -> crate::agent_jobs::AgentJobFuture<'a> {
            unreachable!()
        }
        fn read<'a>(
            &'a self,
            _: &'a ToolContext,
            _: crate::agent_jobs::AgentJobRead,
        ) -> crate::agent_jobs::AgentJobFuture<'a> {
            unreachable!()
        }
        fn send<'a>(
            &'a self,
            _: &'a ToolContext,
            _: crate::agent_jobs::AgentJobSend,
        ) -> crate::agent_jobs::AgentJobFuture<'a> {
            unreachable!()
        }
        fn cancel<'a>(
            &'a self,
            _: &'a ToolContext,
            _: crate::agent_jobs::AgentJobCancel,
        ) -> crate::agent_jobs::AgentJobFuture<'a> {
            unreachable!()
        }
    }

    fn list_runtime(temp: &Temp, agent: &Agent) -> Arc<crate::job_runtime::JobRuntime> {
        crate::job_runtime::JobRuntime::new_with_native_tools_bounded(
            Arc::new(aw_platform::scoped_fs::Root::open(&temp.workspace).unwrap()),
            agent.tool_binding_authority(),
            Default::default(),
            Default::default(),
            crate::job_runtime::JobRuntimeOptions {
                root_path: Some(temp.workspace.clone()),
                ..Default::default()
            },
            CoreTool::GRAPH_NATIVE.to_vec(),
        )
        .unwrap()
    }

    #[test]
    fn agent_list_host_pins_trusted_registration_not_a_context_or_grant() {
        use aw_agent_core::{AgentExecutionBinding, InvocationScopeLifecycle};
        let temp = Temp::new();
        let actor = PrincipalId::new("local").unwrap();
        let agent_a = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let agent_b = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let runtime = list_runtime(&temp, &agent_a);
        let other = list_runtime(&temp, &agent_b);
        assert!(runtime.belongs_to_tools(&agent_a.tool_binding_authority()));
        assert!(!runtime.belongs_to_tools(&agent_b.tool_binding_authority()));
        let ctx = context(&agent_a, actor, "unused");
        let owner = ctx.execution_owner.as_ref().unwrap();
        let capture = || runtime.capture_list_host(owner, "fixture-store");
        let slot = runtime.list_router_slot();
        let store = Arc::new(PublicationProbe::default());
        slot.replace(store.clone()).unwrap();
        assert!(capture().is_err()); // memory, not Journal
        runtime.replace_scope(None, ctx.scope.as_ref()).unwrap();
        for (session, branch) in [("other", "main"), ("session-a", "other")] {
            let wrong =
                AgentExecutionBinding::from_trusted_host(owner.canonical_ref(), session, branch)
                    .unwrap();
            assert!(runtime.capture_list_host(&wrong, "fixture-store").is_err());
        }
        assert!(runtime.capture_list_host(owner, "wrong-store").is_err());
        let first = capture().unwrap(); // no tool invocation has bound this host
        assert_eq!(first.binding(), owner);
        assert_ne!(first.id(), [0; 32]);
        assert_eq!(first.id(), first.clone().id());
        assert!(first.matches_runtime(&runtime));
        assert!(!first.matches_runtime(&other));
        let wrong = AgentExecutionBinding::from_trusted_host(
            "/d:0/i:0/p:0/a:other",
            owner.session_id(),
            owner.branch_id(),
        )
        .unwrap();
        assert!(runtime.capture_list_host(&wrong, "fixture-store").is_err());
        let labels = store.labels.load(Ordering::Relaxed);
        first.check().unwrap();
        let host = first.host().unwrap();
        assert_eq!(labels, store.labels.load(Ordering::Relaxed));
        let epoch = slot.capture().unwrap().0;
        let fingerprint = host.routed_list_fingerprint([1; 32], epoch);
        assert_ne!(fingerprint, host.routed_list_fingerprint([2; 32], epoch));
        slot.clear().unwrap();
        assert!(first.check().is_err());
        assert!(capture().is_err());
        slot.replace(store.clone()).unwrap();
        assert!(first.check().is_err()); // identical Arc, new slot epoch
        let reattached = capture().unwrap();
        assert_ne!(first.id(), reattached.id());
        assert_ne!(
            fingerprint,
            host.routed_list_fingerprint([1; 32], slot.capture().unwrap().0)
        );
        slot.replace(Arc::new(PublicationProbe::default())).unwrap();
        assert!(reattached.check().is_err()); // different router, same namespace label
        let replaced = capture().unwrap();
        assert_ne!(reattached.id(), replaced.id());
        runtime.replace_scope(ctx.scope.as_ref(), None).unwrap();
        runtime.replace_scope(None, ctx.scope.as_ref()).unwrap();
        assert!(replaced.check().is_err()); // same Journal and slot, new manager
        let fresh = capture().unwrap();
        assert!(!Arc::ptr_eq(&host, &fresh.host().unwrap()));
        assert_ne!(
            fingerprint,
            fresh
                .host()
                .unwrap()
                .routed_list_fingerprint([1; 32], epoch)
        );
        let weak = Arc::downgrade(&fresh.host().unwrap());
        drop(runtime);
        assert!(weak.upgrade().is_none());
        assert!(fresh.check().is_err());
    }

    #[test]
    fn agent_list_host_denies_source_native_graph_before_router_callbacks() {
        use crate::native_filesystem::{
            SourceGraphExecutor, SourceGraphNodeFuture, SourceGraphNodeRequest,
        };
        use aw_agent_core::InvocationScopeLifecycle;
        struct UnusedSource;
        impl crate::operation_router::OperationRouter for UnusedSource {
            fn execute<'a>(
                &'a self,
                _: aw_tools::OperationId,
                _: ToolContext,
                _: &'a Value,
                _: Arc<dyn AgentTool>,
            ) -> aw_agent_core::ToolFuture<'a> {
                unreachable!()
            }
        }
        impl SourceGraphExecutor for UnusedSource {
            fn execute_node<'a>(
                &'a self,
                _: SourceGraphNodeRequest<'a>,
            ) -> SourceGraphNodeFuture<'a> {
                unreachable!()
            }
            fn settle_node(
                &self,
                _: &ToolContext,
                _: &aw_tools::filesystem::job_manager::RunningNode,
                _: aw_tools::filesystem::job::Transition,
            ) -> Result<()> {
                unreachable!()
            }
        }
        let temp = Temp::new();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let ctx = context(&agent, actor, "unused");
        let runtime = crate::job_runtime::JobRuntime::new_source_graph(
            agent.tool_binding_authority(),
            Default::default(),
            Default::default(),
            vec![CoreTool::Read],
            Arc::new(UnusedSource),
        )
        .unwrap();
        runtime.replace_scope(None, ctx.scope.as_ref()).unwrap();
        let store = Arc::new(PublicationProbe::default());
        runtime.list_router_slot().replace(store.clone()).unwrap();
        assert!(matches!(
            runtime.capture_list_host(ctx.execution_owner.as_ref().unwrap(), "fixture-store"),
            Err(Error::Denied(_))
        ));
        assert_eq!(store.labels.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn agent_list_host_rejects_local_rows_and_changed_reservation_router() {
        use aw_agent_core::InvocationScopeLifecycle;
        let temp = Temp::new();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        fs::write(temp.workspace.join("a.txt"), "fixture").unwrap();
        let ctx = context(&agent, actor, "local-admission");
        let owner = ctx.execution_owner.as_ref().unwrap();
        let runtime = list_runtime(&temp, &agent);
        runtime.replace_scope(None, ctx.scope.as_ref()).unwrap();
        let host = runtime.host_for(&ctx).unwrap();
        let prepare = || {
            host.prepare(
                &ctx,
                &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .unwrap()
        };
        let local = host.admit_exposed(prepare()).unwrap();
        let local_ref = host.execution_ref(&local, None).unwrap().canonical();
        let first = Arc::new(PublicationProbe::default());
        let slot = runtime.list_router_slot();
        slot.replace(first.clone()).unwrap();
        let capture = || runtime.capture_list_host(owner, "fixture-store").unwrap();
        let handle = capture();
        assert!(host
            .list_published_job_snapshot(&local_ref)
            .unwrap()
            .is_some());
        assert!(handle.check_publication(&local_ref).is_err());
        assert!(host.expose(&local).is_err()); // cannot republish a local row as routed
        let pending = host.admit(prepare()).unwrap();
        let pending_ref = host.execution_ref(&pending, None).unwrap().canonical();
        let replacement = Arc::new(PublicationProbe::default());
        slot.replace(replacement.clone()).unwrap();
        assert!(host.expose(&pending).is_err());
        assert!(replacement.published.get().is_none());
        assert!(capture().check_publication(&pending_ref).is_err());
        slot.replace(first.clone()).unwrap();
        assert!(host.expose(&pending).is_err());
        assert!(first.published.get().is_none());
    }

    #[test]
    fn published_finite_lookup_retries_without_disclosing_a_hidden_anchor() {
        use aw_agent_core::InvocationScopeLifecycle;
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "fixture").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let mut agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let mut ctx = context(&agent, actor, "publish-before-expose");
        let runtime = list_runtime(&temp, &agent);
        runtime.replace_scope(None, ctx.scope.as_ref()).unwrap();
        let host = runtime.host_for(&ctx).unwrap();
        let store = Arc::new(PublicationProbe::default());
        host.agent_jobs.replace(store.clone()).unwrap();
        let owner = ctx.execution_owner.as_ref().unwrap().clone();
        let route = runtime.capture_list_host(&owner, "fixture-store").unwrap();
        let prepared = host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .unwrap();
        let id = host.admit(prepared).unwrap();
        // Stop between the production publish and expose steps; no sleeps or runner.
        host.manager.reserve_exposed(&id).unwrap();
        assert!(store.published.get().is_none());
        let reserved = &store.reserved.get().unwrap().1;
        assert!(matches!(
            route.check_publication(reserved),
            Err(Error::Conflict(_))
        ));
        host.publish_finite_exposure(&id).unwrap();
        let row = store.published.get().unwrap();
        route.check_publication(row).unwrap();
        assert!(matches!(
            host.check_list_lookahead(row, None),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            route.check_lookahead(row),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            host.list_published_job_snapshot(row),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            host.list_published_job_snapshot(&row.replace("/t:1/", "/t:2/")),
            Err(Error::Denied(_))
        ));

        ctx.effect = ToolEffect::Read;
        let flat = host.job_ref(&id, None).unwrap().to_string();
        let other_turn = row.replace("/t:1/", "/t:2/");
        for reference in [row.as_str(), &flat, &other_turn, "j:missing"] {
            assert!(matches!(
                host.resolve_job_ref(reference),
                Err(Error::Denied("Job is not exposed or missing"))
            ));
            assert!(host.list_job_snapshot(reference).unwrap().is_none());
            assert!(matches!(
                runtime.list_finite_children(&ctx, reference, Default::default()),
                Err(Error::Denied("finite child anchor unavailable"))
            ));
        }
        host.manager.expose(&id).unwrap();
        assert!(matches!(
            host.resolve_job_ref(&other_turn),
            Err(Error::Denied("Job ref Turn does not match retained Job"))
        ));
        route.check_lookahead(row).unwrap();
        assert_eq!(
            host.list_published_job_snapshot(row).unwrap().unwrap().id,
            id
        );

        agent
            .revoke_registered_source_tool(&ctx.actor, "jobs_list", &ToolSource::trusted_host())
            .unwrap();
        for reference in [row.as_str(), "j:missing"] {
            assert!(matches!(
                runtime.list_finite_children(&ctx, reference, Default::default()),
                Err(Error::Denied("Job list authority is not live"))
            ));
        }

        let other = list_runtime(&temp, &agent);
        other.replace_scope(None, ctx.scope.as_ref()).unwrap();
        other.list_router_slot().replace(store.clone()).unwrap();
        let unrelated = other.capture_list_host(&owner, "fixture-store").unwrap();
        assert!(unrelated
            .host()
            .unwrap()
            .list_published_job_snapshot(row)
            .unwrap()
            .is_none());
        assert!(unrelated.check_publication(row).is_err()); // not this manager's retired row
        host.cancel(&id).unwrap();
        let sequence = host.manager.current_sequence(&id).unwrap() + 1;
        host.manager.skip(&id, 1, sequence, |_, _| Ok(())).unwrap();
        host.manager.expire_terminal(&id).unwrap();
        assert!(host.list_published_job_snapshot(row).unwrap().is_none());
        route.check_lookahead(row).unwrap(); // genuine retirement
        for wrong in [
            &flat,
            &format!("{row}/n:1"),
            &row.replace("/t:1/", "/t:2/"),
            &row.replace("/a:0/", "/a:1/"),
        ] {
            assert!(route.check_publication(wrong).is_err());
        }
        // The shared index survives Journal ABA, not the host that published this row.
        runtime.replace_scope(ctx.scope.as_ref(), None).unwrap();
        runtime.replace_scope(None, ctx.scope.as_ref()).unwrap();
        let replacement = runtime.capture_list_host(&owner, "fixture-store").unwrap();
        assert!(route.check_publication(row).is_err());
        assert!(replacement.check_publication(row).is_err());
    }

    #[test]
    fn typed_jobs_list_host_preserves_every_position_across_retirement() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "list fixture\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(&temp, &agent, Limits::default());
        let mut ctx = context(&agent, actor.clone(), "list-root");
        let mut ids = Vec::new();
        for index in 0..3 {
            ctx.call_id = format!("list-root-{index}");
            let prepared = host
                .prepare(
                    &ctx,
                    &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
                )
                .unwrap();
            let id = host.admit(prepared).unwrap();
            host.expose(&id).unwrap();
            ids.push(id);
        }
        let full = host.list_jobs_page(&actor, None, 3).unwrap();
        assert!(full.next_cursor.is_none());
        assert_eq!(
            full.items
                .iter()
                .map(|item| item.snapshot.as_ref().unwrap().id.clone())
                .collect::<Vec<_>>(),
            ids.iter().rev().cloned().collect::<Vec<_>>()
        );
        // Even the final fetched page can be cut at any rendered row. Resume
        // from that row, never from the end of the larger fetched page.
        let remaining = host
            .list_jobs_page(&actor, Some(&full.items[0].after_cursor), 3)
            .unwrap();
        assert_eq!(remaining.items.len(), 2);
        assert_eq!(remaining.items[0].snapshot.as_ref().unwrap().id, ids[1]);
        assert_eq!(remaining.items[1].snapshot.as_ref().unwrap().id, ids[0]);

        let flat = host.job_ref(&ids[1], None).unwrap().to_string();
        let canonical = host.execution_ref(&ids[1], None).unwrap().canonical();
        for reference in [&flat, &canonical] {
            assert_eq!(
                host.list_job_snapshot(reference).unwrap().unwrap().id,
                ids[1]
            );
        }
        assert!(matches!(
            host.list_job_snapshot(&format!("{flat}/n:1")),
            Err(Error::Protocol(
                "jobs_list durable index contains descendant ref"
            ))
        ));
        assert!(matches!(
            host.list_job_snapshot(&canonical.replace("/t:1/", "/t:2/")),
            Err(Error::Denied("Job ref Turn does not match retained Job"))
        ));
        assert!(matches!(
            host.list_job_snapshot(&canonical.replace("/a:0/", "/a:other/")),
            Err(Error::Denied("Job ref is outside the current Agent"))
        ));
        host.cancel(&ids[1]).unwrap();
        let sequence = host.manager.current_sequence(&ids[1]).unwrap() + 1;
        host.manager
            .skip(&ids[1], 1, sequence, |_, _| Ok(()))
            .unwrap();
        host.manager.expire_terminal(&ids[1]).unwrap();
        assert!(host.list_job_snapshot(&flat).unwrap().is_none());
        assert!(host.list_job_snapshot(&canonical).unwrap().is_none());
        assert!(host
            .list_published_job_snapshot(&canonical)
            .unwrap()
            .is_none());
        let first = host.list_jobs_page(&actor, None, 1).unwrap();
        assert_eq!(first.items[0].snapshot.as_ref().unwrap().id, ids[2]);
        assert_eq!(
            first.next_cursor.as_ref(),
            Some(&first.items[0].after_cursor)
        );
        let retired = host
            .list_jobs_page(&actor, first.next_cursor.as_deref(), 1)
            .unwrap();
        assert!(retired.items[0].snapshot.is_none());
        assert_eq!(retired.items[0].after_cursor, full.items[1].after_cursor);
        assert_eq!(
            retired.next_cursor.as_ref(),
            Some(&retired.items[0].after_cursor)
        );
        let last = host
            .list_jobs_page(&actor, retired.next_cursor.as_deref(), 1)
            .unwrap();
        assert_eq!(last.items[0].snapshot.as_ref().unwrap().id, ids[0]);
        assert!(last.next_cursor.is_none());
        assert!(host
            .list_jobs_page(&actor, Some(&last.items[0].after_cursor), 1)
            .unwrap()
            .items
            .is_empty());
        assert!(
            matches!(
                host.list_jobs(&actor, None, 3),
                Err(Error::Protocol("published finite Job owner is unavailable"))
            ),
            "strict listing still refuses an unavailable published Job"
        );
    }

    #[tokio::test]
    async fn finite_process_initial_input_yields_to_cancel_and_deadline() {
        use std::future::{pending, ready};

        let deadline = tokio::time::Instant::now();
        let cancelled = write_shell_input_until(
            async { panic!("cancelled Process must not start writing stdin") },
            Pin::new(&mut ready(())),
            deadline,
        )
        .await;
        assert!(matches!(
            cancelled,
            ControlFlow::Break(StopReason::Cancelled)
        ));

        let timed_out = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            write_shell_input_until(pending(), Pin::new(&mut pending()), deadline),
        )
        .await
        .expect("stalled write must yield to the execution deadline");
        assert!(matches!(timed_out, ControlFlow::Break(StopReason::Timeout)));
    }

    #[tokio::test]
    async fn finite_process_handoff_refuses_revoked_original_tool_binding() {
        struct Unarmed;
        impl FiniteProcessLayout for Unarmed {
            fn arm(&mut self) -> Result<()> {
                panic!("revoked Tool must not arm Process custody")
            }
            fn settle(self: Box<Self>, evidence: Option<ProcessReleaseEvidence>) -> Result<()> {
                assert_eq!(evidence, Some(ProcessReleaseEvidence::NotStarted));
                Ok(())
            }
        }

        let slot = Arc::new(crate::agent_jobs::AgentJobRouterSlot::default());
        slot.replace(Arc::new(PublicationProbe::default())).unwrap();
        let (epoch, router) = slot.capture().unwrap();
        let layout = Arc::new(ProcessClaim(Mutex::new(Some(Box::new(Unarmed)))));
        let handoff = ProcessHandoff {
            slot,
            epoch,
            router: router.unwrap(),
            admission: ProcessAdmission::Closed(layout.clone()),
        };
        let temp = Temp::new();
        let actor = PrincipalId::new("local").unwrap();
        let mut agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let authority = agent.tool_binding_authority();
        let original = authority.permitted_binding(&actor, "read").unwrap();
        let command = std::process::Command::new(temp.workspace.join("not-an-executable"));
        let launch = process::PreparedPipeLaunch::from_trusted_command(command, false, ());
        agent
            .revoke_registered_source_tool(&actor, "read", &ToolSource::trusted_host())
            .unwrap();
        let result = process::PipeProcess::spawn_prepared_fenced_until(
            launch,
            tokio::time::Instant::now() + std::time::Duration::from_secs(5),
            || false,
            std::future::pending(),
            move |spawn, _| {
                spawn_with_tool_binding(spawn, &authority, &actor, &original, None, Some(handoff))
            },
        )
        .await;
        // An attempted spawn would produce an ambiguous OS I/O error.
        assert!(matches!(
            result,
            Err(process::PipeLaunchFailure::NotStarted(Error::Denied(_)))
        ));
        settle_process_layout(Some(layout), Some(ProcessReleaseEvidence::NotStarted)).unwrap();
    }

    fn pending_cancel_fixture(temp: &Temp) -> (Arc<JobHost>, String) {
        fs::write(temp.workspace.join("a.txt"), "retained\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(temp, &agent, Limits::default());
        let ctx = context(&agent, actor, "pending-cancel");
        let prepared = host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .unwrap();
        let id = host.admit(prepared).unwrap();
        host.expose(&id).unwrap();
        (host, id)
    }

    #[tokio::test]
    async fn finite_cancel_host_contention_and_stale_revision_are_pre_effect() {
        let temp = Temp::new();
        let (host, id) = pending_cancel_fixture(&temp);
        let before = host.manager.get(&id).unwrap();
        let prepared = host.prepare_cancel_control().await;
        let transition = host.transition_gate.lock().unwrap();
        let signalled = AtomicBool::new(false);
        assert!(matches!(
            prepared.commit(&id, Some(before.sequence), || signalled
                .store(true, Ordering::SeqCst)),
            Err(Error::Conflict("Job transition is in progress"))
        ));
        assert_eq!(host.manager.get(&id).unwrap().sequence, before.sequence);
        assert!(!signalled.load(Ordering::SeqCst));
        drop(transition);
        assert!(matches!(
            host.prepare_cancel_control()
                .await
                .commit(&id, Some(before.sequence + 1), || signalled
                    .store(true, Ordering::SeqCst)),
            Err(Error::Conflict("stale Job revision"))
        ));
        assert_eq!(host.manager.get(&id).unwrap().sequence, before.sequence);
        let outcome = host
            .prepare_cancel_control()
            .await
            .commit(&id, Some(before.sequence), || {
                assert!(host.manager.get(&id).unwrap().sequence > before.sequence);
                signalled.store(true, Ordering::SeqCst);
            })
            .unwrap();
        let revision = host.manager.get(&id).unwrap().sequence;
        assert_eq!(
            outcome,
            CancelOutcome::Recorded {
                changed: true,
                revision
            }
        );
        assert!(signalled.load(Ordering::SeqCst));
        let repeated = host
            .prepare_cancel_control()
            .await
            .commit(&id, Some(revision), || {
                panic!("idempotent cancellation must not signal again")
            })
            .unwrap();
        assert_eq!(
            repeated,
            CancelOutcome::Recorded {
                changed: false,
                revision
            }
        );
    }

    #[tokio::test]
    async fn finite_cancel_host_retains_committed_fact_when_snapshot_disappears() {
        let temp = Temp::new();
        let (host, id) = pending_cancel_fixture(&temp);
        let token = CancellationToken::new();
        let result = host.prepare_cancel_control().await.commit(&id, None, || {
            token.cancel();
            // Original owner settles and expires the pending node after intent.
            let sequence = host.manager.current_sequence(&id).unwrap() + 1;
            host.manager.skip(&id, 1, sequence, |_, _| Ok(())).unwrap();
            host.manager.expire_terminal(&id).unwrap();
        });
        assert!(token.is_cancelled());
        assert_eq!(result.unwrap(), CancelOutcome::CommittedWithoutSnapshot);
    }

    #[tokio::test]
    async fn finite_cancel_host_revision_reservation_failure_is_uncertain() {
        let temp = Temp::new();
        let (host, id) = pending_cancel_fixture(&temp);
        let before = host.manager.get(&id).unwrap();
        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let manager = host.manager.clone();
        let original_id = id.clone();
        let original = std::thread::spawn(move || {
            let sequence = manager.current_sequence(&original_id).unwrap() + 1;
            manager.cancel(&original_id, sequence, |_, _| {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                Ok(())
            })
        });
        entered_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        let signalled = AtomicBool::new(false);
        let result = host
            .prepare_cancel_control()
            .await
            .commit(&id, Some(before.sequence), || {
                signalled.store(true, Ordering::SeqCst)
            });
        release_tx.send(()).unwrap();
        original.join().unwrap().unwrap();
        assert!(matches!(
            result,
            Err(Error::Transport(
                "Job cancellation outcome uncertain; inspect before retry"
            ))
        ));
        assert!(host.manager.get(&id).unwrap().sequence > before.sequence);
        assert!(!signalled.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn host_qualified_agent_graph_node_uses_same_job_and_retains_factual_receipt() {
        let temp = Temp::new();
        let actor = PrincipalId::new("local").unwrap();
        let mut agent = agent(&temp.workspace, actor.clone(), ToolMode::Off);
        let calls = Arc::new(AtomicUsize::new(0));
        let tool: Arc<dyn AgentTool> = Arc::new(FakeAgentTool {
            calls: calls.clone(),
            receipt: "/d:0/i:0/p:0/a:child agent idle rev=7 turn=t:1 outcome=ok",
        });
        agent.register_host_tool(tool.clone()).unwrap();
        let graph_tools = Arc::new(crate::operation_router::GraphHostToolSlot::default());
        graph_tools
            .install(aw_tools::OperationId::Agent, tool)
            .unwrap();
        let host = host_with_graph_agent(&temp, &agent, graph_tools);
        let mut ctx = context(&agent, actor, "agent-graph-success");
        let graph = serde_json::json!({"ops":[["agent",{"task":"child task"}]]});
        let id = host.admit(host.prepare(&ctx, &graph).unwrap()).unwrap();
        let snapshot = host
            .run_graph(&ctx, &id, CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(snapshot.finished, 1);
        assert_eq!(snapshot.summary.unwrap().0, Primary::Ok);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let page = host.result_page(&id, 1, 0, 4096).unwrap();
        assert!(page.writer_finished);
        assert_eq!(
            String::from_utf8(page.bytes).unwrap(),
            "/d:0/i:0/p:0/a:child agent idle rev=7 turn=t:1 outcome=ok"
        );

        // Losing the owner after admission must not strand a Running node.
        ctx.call_id = "agent-graph-missing-owner".into();
        let id = host.admit(host.prepare(&ctx, &graph).unwrap()).unwrap();
        *host.agent_ref.lock().unwrap() = None;
        assert!(host
            .execute_node_local(
                &ctx,
                &id,
                1,
                CancellationToken::new(),
                &FileObserver::default()
            )
            .await
            .is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(host.manager().runner_load(&id).unwrap().global_active, 0);
        let state = host.manager().node_state(&id, 1).unwrap();
        assert_eq!(state.result().unwrap().primary, Primary::Skip);
    }

    #[tokio::test]
    async fn agent_graph_node_waits_for_owned_descendant_lease_before_settlement() {
        let temp = Temp::new();
        let actor = PrincipalId::new("local").unwrap();
        let mut agent = agent(&temp.workspace, actor.clone(), ToolMode::Off);
        let calls = Arc::new(AtomicUsize::new(0));
        let entered = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        let node_context = Arc::new(std::sync::Mutex::new(None));
        let tool: Arc<dyn AgentTool> = Arc::new(LeaseHoldingAgentTool {
            calls: calls.clone(),
            entered: entered.clone(),
            release: release.clone(),
            node_context: node_context.clone(),
        });
        agent.register_host_tool(tool.clone()).unwrap();
        let graph_tools = Arc::new(crate::operation_router::GraphHostToolSlot::default());
        graph_tools
            .install(aw_tools::OperationId::Agent, tool)
            .unwrap();
        let host = host_with_graph_agent(&temp, &agent, graph_tools);
        let ctx = context(&agent, actor, "agent-graph-owned-descendant");
        let prepared = host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["agent",{"task":"child task"}]]}),
            )
            .unwrap();
        let id = host.admit(prepared).unwrap();

        let run_host = host.clone();
        let run_ctx = ctx.clone();
        let run_id = id.clone();
        let run = tokio::spawn(async move {
            run_host
                .run_graph(&run_ctx, &run_id, CancellationToken::new())
                .await
        });
        tokio::time::timeout(std::time::Duration::from_secs(2), entered.notified())
            .await
            .unwrap();
        tokio::task::yield_now().await;
        assert!(
            !run.is_finished(),
            "Agent node must remain running while an owned descendant lease exists"
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let expected = host.execution_ref(&id, Some(1)).unwrap().canonical();
        let descendant = node_context.lock().unwrap().take().unwrap();
        let scope = descendant.execution_scope.as_ref().unwrap();
        assert_eq!(scope.owner_ref(), expected);
        let graph = serde_json::json!({"ops":[["agent",{"task":"child task"}]]});
        let refused = || {
            matches!(
                host.prepare(&descendant, &graph),
                Err(Error::Denied(
                    "batch cannot start while this work is owned by an active Graph node"
                ))
            )
        };
        assert!(refused());

        release.notify_one();
        let snapshot = tokio::time::timeout(std::time::Duration::from_secs(2), run)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(snapshot.finished, 1);
        assert_eq!(snapshot.summary.unwrap().0, Primary::Ok);
        assert_eq!(scope.active(), 0);
        assert!(
            refused(),
            "settlement must not promote a retained node context"
        );
    }

    #[tokio::test]
    async fn prepared_agent_graph_node_rejects_removed_host_generation_before_constructor() {
        let temp = Temp::new();
        let actor = PrincipalId::new("local").unwrap();
        let mut agent = agent(&temp.workspace, actor.clone(), ToolMode::Off);
        let calls = Arc::new(AtomicUsize::new(0));
        let tool: Arc<dyn AgentTool> = Arc::new(FakeAgentTool {
            calls: calls.clone(),
            receipt: "must-not-run",
        });
        agent.register_host_tool(tool.clone()).unwrap();
        let graph_tools = Arc::new(crate::operation_router::GraphHostToolSlot::default());
        graph_tools
            .install(aw_tools::OperationId::Agent, tool)
            .unwrap();
        let host = host_with_graph_agent(&temp, &agent, graph_tools.clone());
        let ctx = context(&agent, actor, "agent-graph-revoked");
        let prepared = host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["agent",{"task":"child task"}]]}),
            )
            .unwrap();
        let id = host.admit(prepared).unwrap();
        graph_tools.remove(aw_tools::OperationId::Agent).unwrap();

        assert!(host
            .execute_node_local(
                &ctx,
                &id,
                1,
                CancellationToken::new(),
                &FileObserver::default()
            )
            .await
            .is_err());
        assert_eq!(
            calls.load(Ordering::SeqCst),
            0,
            "host Agent adapter revocation must fence before constructor entry"
        );
        assert!(matches!(
            host.manager().node_state(&id, 1).unwrap(),
            NodeState::Pending
        ));
    }

    #[test]
    fn contextless_job_constructor_requires_explicit_existing_agent_owner_before_admission() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "hello\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(&temp, &agent, Limits::default());
        let arguments = serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]});

        let mut missing = context(&agent, actor.clone(), "contextless-missing-owner");
        missing.scope = None;
        missing.execution_owner = None;
        assert!(matches!(
            host.prepare(&missing, &arguments),
            Err(Error::Denied("Job execution requires a bound Agent owner"))
        ));
        assert!(
            host.manager().list(0, 8).unwrap().jobs.is_empty(),
            "missing owner must deny before creating any finite Job"
        );
        assert!(
            host.exposure.list(None, 8).unwrap().0.is_empty(),
            "missing owner must deny before reserving any exposure position"
        );

        let mut explicit = context(&agent, actor, "contextless-explicit-owner");
        explicit.scope = None;
        let prepared = host.prepare(&explicit, &arguments).unwrap();
        let id = host.admit_exposed(prepared).unwrap();
        assert_eq!(host.manager().list(0, 8).unwrap().jobs.len(), 1);
        let provenance = host.finite_job_provenance(&id).unwrap();
        assert_eq!(
            provenance.canonical_job_ref,
            host.execution_ref(&id, None).unwrap().canonical()
        );
        assert_eq!(provenance.original_agent_ref, "/d:0/i:0/p:0/a:0");
        assert_eq!(provenance.original_turn, explicit.turn_id);
        assert_eq!(provenance.initiating_actor, explicit.actor.as_str());
        assert_eq!(
            host.execution_ref(&id, None)
                .unwrap()
                .agent_ref()
                .canonical(),
            "/d:0/i:0/p:0/a:0",
            "contextless success uses only the explicitly supplied existing owner"
        );
    }

    #[test]
    fn adapter_composition_preserves_existing_tool_policy_and_site_grants() {
        let temp = Temp::new();
        let actor = PrincipalId::new("local").unwrap();
        let mut policy = aw_agent_core::ToolPolicy {
            max_model_rounds: 3,
            max_parallel_reads: 1,
            allow_parallel_bash: false,
            max_parallel_bash: 2,
            ..Default::default()
        };
        policy
            .permit_host(actor.clone(), "existing", &ToolEffect::Read)
            .unwrap();
        let builder = Agent::builder()
            .model(
                Arc::new(UnusedProvider),
                AgentOptions::new("fixture", "model"),
            )
            .tool(ExistingTool)
            .tool_policy(policy.clone());
        let options = LocalToolOptions::new(&temp.workspace, ToolMode::Off);
        let agent = configure(builder, actor.clone(), &options)
            .unwrap()
            .build()
            .unwrap();
        assert!(agent
            .tool_specs()
            .iter()
            .any(|spec| spec.name == "existing"));
        assert_eq!(agent.tool_execution_site(), "local");
        assert_eq!(
            agent.tool_parallelism(),
            aw_agent_core::ToolParallelism {
                max_parallel_reads: 1,
                allow_parallel_shell: false,
                max_parallel_shell: 2,
            },
            "LocalToolOptions defaults must not widen pre-existing host scheduler ceilings"
        );

        let deliberate_site = aw_agent_core::ToolPolicy {
            execution_site: "other-site".into(),
            max_model_rounds: 3,
            ..Default::default()
        };
        let builder = Agent::builder()
            .model(
                Arc::new(UnusedProvider),
                AgentOptions::new("fixture", "model"),
            )
            .tool_policy(deliberate_site.clone());
        let preserved = configure(builder, actor.clone(), &options)
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(preserved.tool_execution_site(), "other-site");
        assert!(preserved.tool_specs().is_empty());

        let builder = Agent::builder()
            .model(
                Arc::new(UnusedProvider),
                AgentOptions::new("fixture", "model"),
            )
            .tool_policy(deliberate_site);
        let enabled = LocalToolOptions::new(&temp.workspace, ToolMode::ReadOnly);
        assert!(
            configure(builder, actor.clone(), &enabled).is_err(),
            "enabled local tools must not retarget a deliberate non-default host site"
        );

        let mut moved = aw_agent_core::ToolPolicy {
            execution_site: "other-site".into(),
            max_model_rounds: 3,
            ..Default::default()
        };
        // Mint the grant at the changed site so the policy is internally valid;
        // composing it with LocalToolOptions(local) must still refuse a site move.
        moved
            .permit_host(actor.clone(), "existing", &ToolEffect::Read)
            .unwrap();
        let builder = Agent::builder()
            .model(
                Arc::new(UnusedProvider),
                AgentOptions::new("fixture", "model"),
            )
            .tool(ExistingTool)
            .tool_policy(moved.clone());
        let preserved = configure(builder, actor.clone(), &options)
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(preserved.tool_execution_site(), "other-site");
        assert!(preserved
            .tool_specs()
            .iter()
            .any(|spec| spec.name == "existing"));

        let builder = Agent::builder()
            .model(
                Arc::new(UnusedProvider),
                AgentOptions::new("fixture", "model"),
            )
            .tool(ExistingTool)
            .tool_policy(moved);
        assert!(configure(builder, actor, &enabled).is_err());
    }

    #[cfg(feature = "conformance")]
    #[test]
    fn aw_direct_adapter_accepts_every_shared_canonical_request_vector() {
        let temp = Temp::new();
        let root = Arc::new(aw_platform::scoped_fs::Root::open(&temp.workspace).unwrap());
        let limits = crate::LocalToolLimits::default();
        aw_tools::conformance::validate_with_limits(limits.request_limits()).unwrap();
        for vector in aw_tools::conformance::requests() {
            let native = CoreTool::from_name(&vector.tool)
                .unwrap_or_else(|| panic!("unknown shared tool {}", vector.tool));
            assert!(
                parse_request(native, &vector.arguments, limits).is_ok(),
                "shared parser rejected {}",
                vector.id
            );
            let adapter = crate::native_filesystem::FilesystemTool::local(
                root.clone().into(),
                native,
                limits,
            );
            assert!(
                adapter.validate(&vector.arguments).is_ok(),
                "AW adapter rejected canonical request {} ({})",
                vector.id,
                vector.tool
            );
        }
    }

    #[test]
    fn graph_rejects_top_level_parallel_scheduler_hint() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "hello\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(&temp, &agent, Limits::default());
        let ctx = context(&agent, actor, "graph-parallel-hint");
        assert!(host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["read",{
                    "path":"a.txt","numbered":false,"parallel":true
                }]]}),
            )
            .is_err());
        assert!(host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["read",{
                    "path":"a.txt","numbered":false
                }]]}),
            )
            .is_ok());
    }

    #[test]
    fn graph_width_never_bypasses_host_read_or_shell_parallel_policy() {
        let graph = |ops: serde_json::Value| {
            Graph::compile_with(
                &serde_json::json!({"ops": ops}),
                |name| match name {
                    "read" => Some(NodeTool::Native(CoreTool::Read)),
                    "write" => Some(NodeTool::Native(CoreTool::Write)),
                    "bash" => Some(NodeTool::Bash),
                    _ => None,
                },
                |_, arguments| arguments.is_object(),
            )
            .unwrap()
        };
        let policy = GraphParallelism::new(crate::LocalToolConcurrency {
            graph_width: 8,
            parallelism: aw_agent_core::ToolParallelism {
                max_parallel_reads: 2,
                allow_parallel_shell: true,
                max_parallel_shell: 3,
            },
        })
        .unwrap();
        let reads = graph(serde_json::json!([
            ["read", {"path":"a"}, "*"],
            ["read", {"path":"b"}, "*"]
        ]));
        let shell = graph(serde_json::json!([
            ["bash", {"command":"true"}, "*"],
            ["bash", {"command":"true"}, "*"]
        ]));
        let writes = graph(serde_json::json!([
            ["write", {"path":"a","content":"a"}, "*"],
            ["write", {"path":"b","content":"b"}, "*"]
        ]));
        assert_eq!(policy.width(&reads), 2);
        assert_eq!(policy.width(&shell), 3);
        assert_eq!(policy.width(&writes), 8);

        policy.apply(aw_agent_core::ToolParallelism {
            max_parallel_reads: 1,
            allow_parallel_shell: false,
            max_parallel_shell: 3,
        });
        assert_eq!(policy.width(&reads), 1);
        assert_eq!(policy.width(&shell), 1);
        assert_eq!(policy.width(&writes), 8);
    }

    #[test]
    fn bounded_job_host_rejects_graph_above_exposed_node_ceiling() {
        let temp = Temp::new();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = JobHost::new_with_config(
            Arc::new(aw_platform::scoped_fs::Root::open(&temp.workspace).unwrap()),
            agent.tool_binding_authority(),
            JobHostConfig {
                session: "session-a".into(),
                branch: "main".into(),
                tool_limits: crate::LocalToolLimits::default(),
                shells: shell::ShellRegistry::default(),
                native_tools: Arc::new(vec![CoreTool::Read]),
                parallelism: Arc::new(
                    GraphParallelism::new(crate::LocalToolConcurrency::default()).unwrap(),
                ),
                exposure: Arc::new(
                    ExposureIndex::new(crate::LocalToolLimits::default().jobs.max_retained_jobs)
                        .unwrap(),
                ),
                agent_jobs: Default::default(),
                graph_policy: Default::default(),
                graph_host_tools: Default::default(),
                max_graph_nodes: 1,
            },
        )
        .unwrap();
        let ctx = context(&agent, actor, "bounded-graph");
        assert!(host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[
                    ["read",{"path":"a.txt"},"*"],
                    ["read",{"path":"b.txt"},"*"]
                ]}),
            )
            .is_err());
    }

    #[test]
    fn job_host_rejects_direct_only_native_registry_entries() {
        let temp = Temp::new();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor, ToolMode::ReadOnly);
        let result = JobHost::new_with_config(
            Arc::new(aw_platform::scoped_fs::Root::open(&temp.workspace).unwrap()),
            agent.tool_binding_authority(),
            JobHostConfig {
                session: "session-a".into(),
                branch: "main".into(),
                tool_limits: crate::LocalToolLimits::default(),
                shells: shell::ShellRegistry::default(),
                native_tools: Arc::new(vec![CoreTool::Bread]),
                parallelism: Arc::new(
                    GraphParallelism::new(crate::LocalToolConcurrency::default()).unwrap(),
                ),
                exposure: Arc::new(
                    ExposureIndex::new(crate::LocalToolLimits::default().jobs.max_retained_jobs)
                        .unwrap(),
                ),
                agent_jobs: Default::default(),
                graph_policy: Default::default(),
                graph_host_tools: Default::default(),
                max_graph_nodes: aw_tools::filesystem::batch::MAX_OPS,
            },
        );
        assert!(matches!(result, Err(Error::Config(message)) if message.contains("direct-only")));
    }

    #[tokio::test]
    async fn graph_validation_uses_same_narrowed_native_tool_limits_as_direct_calls() {
        let temp = Temp::new();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::Workspace);
        let schema = aw_tools::filesystem::schema::SchemaCaps {
            text_write_bytes: 4,
            ..crate::LocalToolLimits::default().schema
        };
        let mut limits = crate::LocalToolLimits {
            schema,
            result_bytes: 8192,
            ..Default::default()
        };
        limits.pages.find.max = 1;
        limits.grep_work.output_bytes = 512;
        let host = JobHost::new_with_config(
            Arc::new(aw_platform::scoped_fs::Root::open(&temp.workspace).unwrap()),
            agent.tool_binding_authority(),
            JobHostConfig {
                session: "session-a".into(),
                branch: "main".into(),
                tool_limits: limits.validate().unwrap(),
                shells: shell::ShellRegistry::default(),
                native_tools: Arc::new(CoreTool::GRAPH_NATIVE.to_vec()),
                parallelism: Arc::new(
                    GraphParallelism::new(crate::LocalToolConcurrency::default()).unwrap(),
                ),
                exposure: Arc::new(
                    ExposureIndex::new(crate::LocalToolLimits::default().jobs.max_retained_jobs)
                        .unwrap(),
                ),
                agent_jobs: Default::default(),
                graph_policy: Default::default(),
                graph_host_tools: Default::default(),
                max_graph_nodes: aw_tools::filesystem::batch::MAX_OPS,
            },
        )
        .unwrap();
        let ctx = context(&agent, actor, "narrow-write");
        assert!(host
            .prepare(&ctx, &serde_json::json!({"ops":[["find",{"limit":2}]]}))
            .is_err());
        assert!(host
            .prepare(&ctx, &serde_json::json!({"ops":[["find",{}]]}))
            .is_ok());
        assert!(host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["write",{"path":"a.txt","content":"12345"}]]}),
            )
            .is_err());
        assert!(host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["write",{"path":"a.txt","content":"1234"}]]}),
            )
            .is_ok());
        fs::write(temp.workspace.join("a.txt"), "fixture\n".repeat(80)).unwrap();
        let read = host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .unwrap();
        assert_eq!(
            read.plans[0].budget().result_bytes,
            aw_tools::filesystem::job_manager::MAX_COMPACT_JOB_STATUS_BYTES
        );

        let grep = host
            .prepare(
                &ctx,
                &serde_json::json!({
                    "ops":[["grep",{"pattern":"fixture","path":"a.txt"}]]
                }),
            )
            .unwrap();
        assert_eq!(grep.plans[0].budget().result_bytes, 512);
        let id = host.admit_exposed(grep).unwrap();
        let status = host
            .execute_native_node(&ctx, &id, 1, aw_agent_core::CancellationToken::new())
            .await
            .unwrap();
        assert!(status.more);
        let page = host.result_page(&id, 1, 0, 8192).unwrap();
        assert!(page.writer_finished && !page.truncated && page.bytes.len() <= 512);
        assert!(std::str::from_utf8(&page.bytes)
            .unwrap()
            .contains("more offset="));
    }

    #[test]
    fn direct_graph_error_classification_preserves_mixed_vs_unknown() {
        use aw_tools::filesystem::direct::Error as DirectError;
        use aw_tools::filesystem::status::Primary;
        let (_, partial) = direct_error_result(DirectError::PartialCommit(None));
        let (_, unknown) = direct_error_result(DirectError::UnknownCommit(
            aw_platform::scoped_fs::ScopedError::Denied("fixture"),
        ));
        assert_eq!(partial.primary, Primary::Mixed);
        assert_eq!(unknown.primary, Primary::Unknown);
    }

    #[test]
    fn generated_job_ids_are_opaque_and_unique() {
        let a = new_job_id().unwrap();
        let b = new_job_id().unwrap();
        assert!(a.starts_with('j') && a.len() == 33);
        assert_ne!(a, b);
    }

    #[test]
    fn exposed_replay_capacity_failure_happens_before_identity_claim() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "hello\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(
            &temp,
            &agent,
            Limits {
                max_retained_jobs: 2,
                max_exposed_jobs: 1,
                max_hidden_jobs: 1,
                max_active_nodes: 2,
                max_hidden_replays: 2,
                max_spool_bytes: 1024 * 1024,
            },
        );
        let occupied_ctx = context(&agent, actor.clone(), "occupied-visible");
        let occupied = host
            .prepare(
                &occupied_ctx,
                &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .unwrap();
        let occupied_id = host.admit_exposed(occupied).unwrap();
        assert!(host.manager().get(&occupied_id).is_ok());

        let ctx = context(&agent, actor, "capacity-visible-replay");
        let prepared = host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .unwrap();
        let semantics = prepared.semantic_hash();
        assert!(matches!(
            host.admit_replay_exposed(prepared, "session-a", &ctx.call_id),
            Err(Error::Limit("live Job capacity exhausted"))
        ));
        assert_eq!(
            host.manager()
                .lookup_replay("session-a", &ctx.call_id, semantics)
                .unwrap(),
            None,
            "visible-capacity failure must happen before replay identity"
        );
        assert_eq!(host.manager().list(0, 1).unwrap().jobs.len(), 1);
    }

    #[test]
    fn replay_capacity_failure_happens_before_identity_claim() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "hello\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(
            &temp,
            &agent,
            Limits {
                max_retained_jobs: 1,
                max_exposed_jobs: 1,
                max_hidden_jobs: 1,
                max_active_nodes: 1,
                max_hidden_replays: 2,
                max_spool_bytes: 1024 * 1024,
            },
        );
        let occupied_ctx = context(&agent, actor.clone(), "occupied");
        let occupied = host
            .prepare(
                &occupied_ctx,
                &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .unwrap();
        let _occupied_id = host.admit(occupied).unwrap();

        let ctx = context(&agent, actor, "capacity-replay");
        let prepared = host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .unwrap();
        let semantics = prepared.semantic_hash();
        assert!(matches!(
            host.admit_replay(prepared, "session-a", &ctx.call_id),
            Err(Error::Limit(
                "Job exposure recoverability capacity exhausted"
            ))
        ));
        assert_eq!(
            host.manager()
                .lookup_replay("session-a", &ctx.call_id, semantics)
                .unwrap(),
            None,
            "known pre-effect capacity failure must not consume replay identity"
        );
    }

    #[test]
    fn exposed_duplicate_promotes_existing_hidden_replay_job() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "hello\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(&temp, &agent, Limits::default());
        let ctx = context(&agent, actor, "shared-replay");
        let graph = serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]});
        let first = host.prepare(&ctx, &graph).unwrap();
        let id = match host.admit_replay(first, "session-a", &ctx.call_id).unwrap() {
            AdmissionDecision::New(id) => id,
            other => panic!("unexpected initial hidden replay: {other:?}"),
        };
        assert!(matches!(
            host.manager().get(&id),
            Err(aw_tools::filesystem::job_manager::Error::NotExposed)
        ));
        let mismatch = host
            .prepare_finite(&ctx, &graph, FiniteJobKind::Process)
            .unwrap();
        assert!(matches!(
            host.admit_replay_exposed(mismatch, "session-a", &ctx.call_id),
            Err(Error::Denied("replayed Job kind changed"))
        ));
        assert!(matches!(
            host.manager().get(&id),
            Err(JobManagerError::NotExposed)
        ));
        let duplicate = host.prepare(&ctx, &graph).unwrap();
        assert_eq!(
            host.admit_replay_exposed(duplicate, "session-a", &ctx.call_id)
                .unwrap(),
            AdmissionDecision::Existing(id.clone())
        );
        assert_eq!(host.manager().get(&id).unwrap().id, id);
    }

    #[test]
    fn duplicate_replay_resolves_existing_even_when_job_capacity_is_full() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "hello\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(
            &temp,
            &agent,
            Limits {
                max_retained_jobs: 1,
                max_exposed_jobs: 1,
                max_hidden_jobs: 1,
                max_active_nodes: 1,
                max_hidden_replays: 2,
                max_spool_bytes: 1024 * 1024,
            },
        );
        let ctx = context(&agent, actor, "duplicate-replay");
        let graph = serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]});
        let first = match host
            .admit_replay(
                host.prepare(&ctx, &graph).unwrap(),
                "session-a",
                &ctx.call_id,
            )
            .unwrap()
        {
            AdmissionDecision::New(id) => id,
            other => panic!("unexpected initial replay admission: {other:?}"),
        };
        let duplicate = host
            .admit_replay(
                host.prepare(&ctx, &graph).unwrap(),
                "session-a",
                &ctx.call_id,
            )
            .unwrap();
        assert_eq!(duplicate, AdmissionDecision::Existing(first.clone()));
        assert!(host.manager().runtime_snapshot(&first).is_ok());
    }

    #[tokio::test]
    async fn restart_capacity_failure_preserves_source_and_does_not_claim_replay() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "hello\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(
            &temp,
            &agent,
            Limits {
                max_retained_jobs: 1,
                max_exposed_jobs: 1,
                max_hidden_jobs: 1,
                max_active_nodes: 1,
                max_hidden_replays: 2,
                max_spool_bytes: 1024 * 1024,
            },
        );
        let source_ctx = context(&agent, actor.clone(), "source-call");
        let source = host
            .prepare(
                &source_ctx,
                &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .unwrap();
        let source_id = host.admit(source).unwrap();
        host.expose(&source_id).unwrap();
        host.execute_native_node(
            &source_ctx,
            &source_id,
            1,
            aw_agent_core::CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(
            host.manager().get(&source_id).unwrap().lifecycle,
            aw_tools::filesystem::job::Lifecycle::Terminal
        );

        let restart_ctx = context(&agent, actor, "restart-capacity");
        let graph = host.manager().graph(&source_id).unwrap();
        let plans = host.plans_for_graph(&restart_ctx, &graph).unwrap();
        let semantics = semantic_hash(&graph, &plans).unwrap();
        let namespace = format!("restart:session-a:{source_id}");
        assert!(matches!(
            host.restart(&restart_ctx, &source_id),
            Err(Error::Limit("live Job capacity exhausted"))
        ));
        assert!(host.manager().get(&source_id).is_ok());
        assert_eq!(
            host.manager()
                .lookup_replay(&namespace, &restart_ctx.call_id, semantics)
                .unwrap(),
            None
        );
    }

    #[test]
    fn live_replay_returns_same_job_and_mismatch_fails_closed() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "hello\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(&temp, &agent, Limits::default());
        let ctx = context(&agent, actor, "batch-call");
        let graph = serde_json::json!({"ops":[["read",{"path":"a.txt"}]]});
        let prepared = host.prepare(&ctx, &graph).unwrap();
        let semantics = prepared.semantic_hash();
        let id = match host
            .admit_replay(prepared, "session-a", &ctx.call_id)
            .unwrap()
        {
            AdmissionDecision::New(id) => id,
            other => panic!("unexpected initial admission: {other:?}"),
        };
        assert!(matches!(
            host.manager().get(&id),
            Err(aw_tools::filesystem::job_manager::Error::NotExposed)
        ));
        host.expose(&id).unwrap();
        let replayed = host
            .manager()
            .claim_replay("session-a", &ctx.call_id, semantics, "ignored", |_| {
                panic!("live replay must not call persistence callback")
            })
            .unwrap();
        assert_eq!(replayed, ReplayDecision::Existing { job_id: id });
        let mut changed = semantics;
        changed[0] ^= 1;
        assert!(host
            .manager()
            .claim_replay("session-a", &ctx.call_id, changed, "other", |_| {
                Ok(ReplayPersist::Created)
            })
            .is_err());
    }

    #[tokio::test]
    async fn restart_visible_capacity_failure_precedes_replay_claim_and_leaves_no_job() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "hello\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(
            &temp,
            &agent,
            Limits {
                max_retained_jobs: 2,
                max_exposed_jobs: 1,
                max_hidden_jobs: 1,
                max_active_nodes: 2,
                max_hidden_replays: 2,
                max_spool_bytes: 1024 * 1024,
            },
        );
        let source_ctx = context(&agent, actor.clone(), "source");
        let prepared = host
            .prepare(
                &source_ctx,
                &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .unwrap();
        let source = host.admit_exposed(prepared).unwrap();
        host.run_graph(
            &source_ctx,
            &source,
            aw_agent_core::CancellationToken::new(),
        )
        .await
        .unwrap();

        let restart_ctx = context(&agent, actor, "restart-capacity");
        let graph = host.manager().graph(&source).unwrap();
        let plans = host.plans_for_graph(&restart_ctx, &graph).unwrap();
        let semantics = semantic_hash(&graph, &plans).unwrap();
        assert!(matches!(
            host.restart(&restart_ctx, &source),
            Err(Error::Limit("live Job capacity exhausted"))
        ));
        let namespace = format!("restart:session-a:{source}");
        assert_eq!(
            host.manager()
                .lookup_replay(&namespace, &restart_ctx.call_id, semantics)
                .unwrap(),
            None,
            "restart capacity failure must not consume replay identity"
        );
        assert_eq!(host.manager().list(0, 1).unwrap().jobs[0].id, source);
        assert!(!host.manager().has_nonterminal_jobs().unwrap());
    }

    #[tokio::test]
    async fn native_read_result_uses_shared_output_and_multi_owner_ack() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "hello\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(&temp, &agent, Limits::default());
        let ctx = context(&agent, actor.clone(), "read-job");
        let prepared = host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .unwrap();
        let id = match host
            .admit_replay(prepared, "session-a", &ctx.call_id)
            .unwrap()
        {
            AdmissionDecision::New(id) => id,
            other => panic!("unexpected native admission: {other:?}"),
        };
        host.expose(&id).unwrap();
        let status = host
            .execute_native_node(&ctx, &id, 1, aw_agent_core::CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(status.primary, Primary::Ok);
        assert_eq!(
            host.manager().get(&id).unwrap().summary,
            Some((Primary::Ok, false, false))
        );
        let page = host.result_page(&id, 1, 0, 64).unwrap();
        assert_eq!(page.bytes, b"hello\n");
        assert!(page.writer_finished);
        assert!(!page.truncated);
        assert_eq!(host.manager().spool_usage().unwrap().0, 6);
        let job_owner = host.job_result_owner(&id).unwrap();
        assert!(
            host.acknowledge_result(&id, 1, job_owner, 6)
                .unwrap()
                .released
        );
        assert_eq!(host.manager().spool_usage().unwrap().0, 0);
    }

    #[test]
    fn exact_transition_receipts_survive_sibling_sequence_advances() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "a\n").unwrap();
        fs::write(temp.workspace.join("b.txt"), "b\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(&temp, &agent, Limits::default());
        let ctx = context(&agent, actor.clone(), "exact-transition-receipts");
        let prepared = host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[
                    ["read",{"path":"a.txt","numbered":false},"*"],
                    ["read",{"path":"b.txt","numbered":false},"*"]
                ]}),
            )
            .unwrap();
        let id = host.admit_exposed(prepared).unwrap();

        let (_, claimed_one) = host.claim_exact(&actor, &id, 1).unwrap();
        let (_, claimed_two) = host.claim_exact(&actor, &id, 2).unwrap();
        assert!(claimed_two > claimed_one);

        let running_one = host.start_exact(&actor, &id, 1, claimed_one, true).unwrap();
        let running_two = host.start_exact(&actor, &id, 2, claimed_two, true).unwrap();
        assert!(running_two > running_one);

        let ok = Status {
            primary: Primary::Ok,
            more: false,
            incomplete: false,
        };
        host.settle(
            &id,
            1,
            NodeState::Running {
                sequence: running_one,
            },
            ok,
        )
        .unwrap();
        host.settle(
            &id,
            2,
            NodeState::Running {
                sequence: running_two,
            },
            ok,
        )
        .unwrap();
        assert!(matches!(
            host.manager().runtime_snapshot(&id).unwrap().lifecycle,
            aw_tools::filesystem::job::Lifecycle::Terminal
        ));
    }

    #[tokio::test]
    async fn authority_loss_after_claim_settles_proven_unlaunched_node() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "hello\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let mut agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(&temp, &agent, Limits::default());
        let ctx = context(&agent, actor.clone(), "claim-revocation");
        let prepared = host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]}),
            )
            .unwrap();
        let id = host.admit_exposed(prepared).unwrap();
        let plan = host.manager().plans(&id).unwrap()[0].clone();

        let (_, claimed_sequence) = host.claim_exact(&actor, &id, 1).unwrap();
        assert_eq!(host.manager().runner_load(&id).unwrap().job_active, 1);

        agent
            .revoke_registered_source_tool(&actor, "read", &ToolSource::trusted_host())
            .unwrap();

        assert!(host
            .claimed_binding(&actor, &id, 1, claimed_sequence, &plan)
            .is_err());
        assert!(matches!(
            host.manager().node_state(&id, 1).unwrap(),
            NodeState::Terminal {
                status: Status {
                    primary: Primary::Skip,
                    ..
                },
                ..
            }
        ));
        let load = host.manager().runner_load(&id).unwrap();
        assert_eq!(load.job_active, 0);
        assert_eq!(load.global_active, 0);
        assert!(!host.manager().has_nonterminal_jobs().unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn native_graph_rejects_final_symlink_retarget_before_effect() {
        use std::os::unix::fs::symlink;

        let temp = Temp::new();
        let first = temp.workspace.join("first.txt");
        let second = temp.workspace.join("second.txt");
        let alias = temp.workspace.join("alias.txt");
        fs::write(&first, "first").unwrap();
        fs::write(&second, "second").unwrap();
        symlink("first.txt", &alias).unwrap();

        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::Workspace);
        let host = host(&temp, &agent, Limits::default());
        let ctx = context(&agent, actor, "retarget-before-effect");
        let prepared = host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["write",{
                    "path":"alias.txt","content":"changed"
                }]]}),
            )
            .unwrap();
        let id = host.admit(prepared).unwrap();
        host.expose(&id).unwrap();

        // The current-thread runtime starts its first blocking worker only
        // after the node has queued its write. Retarget before that worker runs.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .on_thread_start(move || {
                fs::remove_file(&alias).unwrap();
                symlink("second.txt", &alias).unwrap();
            })
            .build()
            .unwrap();
        let result =
            runtime.block_on(host.execute_native_node(&ctx, &id, 1, CancellationToken::new()));
        assert_eq!(
            fs::read_link(temp.workspace.join("alias.txt")).unwrap(),
            std::path::Path::new("second.txt")
        );
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&first).unwrap(), "first");
        assert_eq!(fs::read_to_string(&second).unwrap(), "second");
        assert!(matches!(
            host.manager().node_state(&id, 1).unwrap(),
            NodeState::Terminal {
                status: Status {
                    primary: Primary::Skip,
                    ..
                },
                ..
            }
        ));
    }

    #[tokio::test]
    async fn result_capacity_failure_is_proven_unlaunched_before_write_effect() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "old").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::Workspace);
        let host = host(
            &temp,
            &agent,
            Limits {
                max_retained_jobs: 4,
                max_exposed_jobs: 4,
                max_hidden_jobs: 4,
                max_active_nodes: 2,
                max_hidden_replays: 4,
                max_spool_bytes: 4,
            },
        );
        let ctx = context(&agent, actor.clone(), "write-job");
        let prepared = host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[["write",{"path":"a.txt","content":"new"}]]}),
            )
            .unwrap();
        let id = host.admit(prepared).unwrap();
        host.expose(&id).unwrap();
        assert!(host
            .execute_native_node(&ctx, &id, 1, aw_agent_core::CancellationToken::new(),)
            .await
            .is_err());
        assert_eq!(
            fs::read_to_string(temp.workspace.join("a.txt")).unwrap(),
            "old"
        );
        assert_eq!(
            host.manager().get(&id).unwrap().summary,
            Some((Primary::Skip, false, false))
        );
        assert_eq!(host.manager().spool_usage().unwrap().0, 0);
    }

    #[tokio::test]
    async fn graph_scheduler_settles_dependency_before_successor_and_skips_false_branch() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "a\n").unwrap();
        fs::write(temp.workspace.join("b.txt"), "b\n").unwrap();
        fs::write(temp.workspace.join("c.txt"), "c\n").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::ReadOnly);
        let host = host(&temp, &agent, Limits::default());
        let ctx = context(&agent, actor.clone(), "graph-conditions");
        let prepared = host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[
                    ["read",{"path":"a.txt","numbered":false}],
                    ["read",{"path":"b.txt","numbered":false},"1.ok"],
                    ["read",{"path":"c.txt","numbered":false},"1.fail"]
                ]}),
            )
            .unwrap();
        let id = host.admit(prepared).unwrap();
        host.expose(&id).unwrap();
        let terminal = host
            .run_graph(&ctx, &id, aw_agent_core::CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(terminal.finished, 3);
        assert_eq!(terminal.total, 3);
        assert_eq!(terminal.summary, Some((Primary::Ok, false, false)));
        let first = host.manager().node_state(&id, 1).unwrap();
        let second = host.manager().node_state(&id, 2).unwrap();
        let third = host.manager().node_state(&id, 3).unwrap();
        let (first_sequence, second_sequence) = match (first, second) {
            (
                NodeState::Terminal {
                    sequence: first,
                    status: first_status,
                },
                NodeState::Terminal {
                    sequence: second,
                    status: second_status,
                },
            ) => {
                assert_eq!(first_status.primary, Primary::Ok);
                assert_eq!(second_status.primary, Primary::Ok);
                (first, second)
            }
            other => panic!("unexpected dependency states: {other:?}"),
        };
        assert!(
            second_sequence > first_sequence,
            "dependent node must checkpoint terminal only after predecessor"
        );
        assert!(matches!(
            third,
            NodeState::Terminal {
                status: Status {
                    primary: Primary::Skip,
                    ..
                },
                ..
            }
        ));
        assert_eq!(host.result_page(&id, 1, 0, 8).unwrap().bytes, b"a\n");
        assert_eq!(host.result_page(&id, 2, 0, 8).unwrap().bytes, b"b\n");
    }

    #[tokio::test]
    async fn graph_scheduler_cancellation_freezes_all_pending_nodes_before_effect() {
        let temp = Temp::new();
        fs::write(temp.workspace.join("a.txt"), "old-a").unwrap();
        fs::write(temp.workspace.join("b.txt"), "old-b").unwrap();
        let actor = PrincipalId::new("local").unwrap();
        let agent = agent(&temp.workspace, actor.clone(), ToolMode::Workspace);
        let host = host(
            &temp,
            &agent,
            Limits {
                max_active_nodes: 1,
                ..Limits::default()
            },
        );
        let read = serde_json::json!({"ops":[["read",{"path":"a.txt","numbered":false}]]});
        let holder = context(&agent, actor.clone(), "graph-holder");
        let occupied = host.admit(host.prepare(&holder, &read).unwrap()).unwrap();
        let (_, claim) = host.claim_exact(&actor, &occupied, 1).unwrap();

        let ctx = context(&agent, actor.clone(), "graph-cancel");
        let prepared = host
            .prepare(
                &ctx,
                &serde_json::json!({"ops":[
                    ["write",{"path":"a.txt","content":"new-a"},"*"],
                    ["write",{"path":"b.txt","content":"new-b"},"*"]
                ]}),
            )
            .unwrap();
        let id = host.admit(prepared).unwrap();
        host.expose(&id).unwrap();
        let token = CancellationToken::new();
        let mut writes = std::pin::pin!(host.run_graph(&ctx, &id, token.clone()));
        let reader = context(&agent, actor, "graph-reader");
        let next = host.admit(host.prepare(&reader, &read).unwrap()).unwrap();
        let mut reads = std::pin::pin!(host.run_graph(&reader, &next, CancellationToken::new()));
        assert!(futures_util::poll!(&mut writes).is_pending());
        assert!(futures_util::poll!(&mut reads).is_pending());

        // Cancellation must settle even while the only permit is held.
        let bound = std::time::Duration::from_secs(2);
        token.cancel();
        let terminal = tokio::time::timeout(bound, writes).await.unwrap().unwrap();
        assert_eq!(terminal.finished, 2);
        assert_eq!(terminal.summary, Some((Primary::Skip, false, false)));
        assert_eq!(
            fs::read_to_string(temp.workspace.join("a.txt")).unwrap(),
            "old-a"
        );
        assert_eq!(
            fs::read_to_string(temp.workspace.join("b.txt")).unwrap(),
            "old-b"
        );
        assert_eq!(host.manager().spool_usage().unwrap().0, 0);

        host.settle_unlaunched(&occupied, 1, claim).unwrap();
        let terminal = tokio::time::timeout(bound, reads).await.unwrap().unwrap();
        assert_eq!(terminal.summary, Some((Primary::Ok, false, false)));
        assert_eq!(host.manager().runner_load(&next).unwrap().global_active, 0);
    }
}
