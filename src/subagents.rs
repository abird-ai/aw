use aw::{
    agent_lifecycle::{live_agent_channel, LiveAgentControl, LiveAgentSignals},
    config::Settings,
    Agent, AgentOptions, CancellationToken, Error, LocalToolConcurrency, LocalToolLimits,
    LocalToolOptions, Result, ToolMode,
};
use aw_agent_core::{
    ExecutionOwnershipLease, PrincipalId, ProviderAccounts, ProviderSelection, Tool, ToolContext,
    ToolEffect, ToolFuture, ToolOutput, ToolSpec,
};
#[cfg(feature = "routing")]
use aw_agent_core::{RoutingExecutor, RoutingInput};
#[cfg(feature = "web")]
use aw_host::execution::{Child, Children, Execution, Supervisor, Worker};
use aw_host::{
    execute_with_strategy, AuthenticatedToolGrantEvidence, DelegateAdmissionAuthority,
    DelegateAgentPort, DelegateExecution, DelegatedExecutionGate, DelegationRequest,
    HostExecutionFuture, OriginalOperationExecutor,
};
#[cfg(feature = "routing")]
use aw_routing::{target as routing_target, RoutingMode};
use aw_store::{
    DelegationLimits, PolicyAdmissionRequest, PolicyAdmissionState, SessionParticipationAction,
    SessionStore, SubagentInfo, SubagentMode,
};
#[cfg(feature = "routing")]
use aw_store::{RoutingSelectionSource, RoutingStrategyRevisionInfo};
use aw_store_api::SessionBackend;
use aw_tools::{
    execution_ref::{ExecutionRef, ExecutionSegment, Handle, ResolvedExecutionRef},
    filesystem::schema::Tool as FsTool,
    operation::OperationId,
    remote_start::{
        arguments_sha256 as remote_arguments_sha256, RemoteSessionAction, RemoteStartAuthorization,
        RemoteStartIntent, REMOTE_START_VERSION,
    },
};
use aw_tools_adapter::operation_router::OperationRouter;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc, OnceLock,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const MAX_ACTIVE_BACKGROUND: usize = 4;
const MAX_TOOL_ANSWER_BYTES: usize = 96 * 1024;

#[derive(Clone)]
pub struct Service {
    inner: Arc<Inner>,
    lineage: Option<Lineage>,
}

#[derive(Clone, Debug)]
struct Lineage {
    root_id: String,
    allocation_id: String,
    depth: u8,
    #[cfg(feature = "web")]
    execution: Option<Execution>,
}

/// Immutable native launch grants. A factory can be shared, never its open lease.
#[cfg(feature = "web")]
pub(crate) struct ChildExecution {
    supervisor: Supervisor,
    root: Execution,
    workers: Vec<(Worker, Arc<aw::session_process::SessionProcess>)>,
}

#[cfg(feature = "web")]
struct ChildPlacement {
    executor: Option<Arc<aw::session_process::SessionProcess>>,
    descendants: Execution,
}

#[cfg(feature = "web")]
impl ChildExecution {
    pub(crate) fn new(
        children: Children,
        limits: Option<&aw_agent_core::Resources>,
    ) -> Result<Self> {
        let executable = std::env::current_exe()?;
        let mut supervisor = Supervisor::new();
        let mut workers = Vec::new();
        for (_, child) in children.offers() {
            let worker = match child {
                Child::WithParent => continue,
                Child::Own(worker) => worker,
                Child::Shared(_) => {
                    return Err(Error::Denied("CLI cannot join a child worker group"))
                }
            };
            if workers.iter().any(|(known, _)| known == worker) {
                continue;
            }
            let process =
                aw::session_process::SessionProcess::for_worker(executable.clone(), worker)?;
            let process = match limits {
                Some(limits) => process.resources(limits.clone())?,
                None => process,
            };
            supervisor = supervisor.support(worker.clone());
            workers.push((worker.clone(), Arc::new(process)));
        }
        Ok(Self {
            supervisor,
            root: Execution::local().children(children),
            workers,
        })
    }

    fn select(
        &self,
        plan: &Execution,
        owner: &aw_agent_core::AgentExecutionBinding,
        harness: Option<&aw_agent_core::HarnessExecutionPin>,
        label: Option<&str>,
    ) -> Result<ChildPlacement> {
        // One immutable policy generation per Service; grants are parent-incarnation scoped.
        const GENERATION: u64 = 1;
        let session = self.supervisor.cohort().session(owner.clone());
        let parent = self.supervisor.prepare(plan, &[], &session)?;
        let offer = parent
            .child_offers()
            .find(|offer| offer.label() == label)
            .ok_or(Error::Denied("child placement not granted"))?;
        let grant = offer.grant(harness, GENERATION)?;
        let selected = parent.resolve_child(harness, label, GENERATION, &[grant])?;
        let Some(worker) = selected.worker() else {
            return Ok(ChildPlacement {
                executor: None,
                descendants: plan.clone(),
            });
        };
        if !matches!(offer.child(), Child::Own(_)) {
            return Err(Error::Denied("CLI cannot share a resident parent worker"));
        }
        let (_, executor) = self
            .workers
            .iter()
            .find(|(known, _)| known == worker)
            .ok_or(Error::Unavailable("child worker is not installed"))?;

        // Never send a resident's child back to the listener. Keep a stricter
        // configured default; a sandboxed child inherits its exact profile.
        let mut descendants = Execution::per_session(worker.clone());
        if worker.profile().is_none()
            && plan.child_options().offers().any(|(key, child)| {
                key.is_some() && matches!(child, Child::Own(other) if other != worker)
            })
        {
            let default = match plan.child_options().offers().next() {
                Some((None, Child::Own(default))) => default,
                _ => worker,
            };
            let mut options = Children::new(Child::Own(default.clone()));
            for (key, child) in plan.child_options().offers() {
                if let (Some(key), Child::Own(_)) = (key, child) {
                    options = options.offer(key, child.clone())?;
                }
            }
            descendants = descendants.children(options);
        }
        Ok(ChildPlacement {
            executor: Some(executor.clone()),
            descendants,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BudgetConfig {
    limits: DelegationLimits,
}
impl BudgetConfig {
    pub fn new(
        max_children_created: u32,
        max_active_children: u32,
        max_model_attempts: u32,
        max_depth: u8,
        deadline_seconds: u32,
    ) -> Result<Self> {
        Ok(Self {
            limits: DelegationLimits {
                max_children_created,
                max_active_children,
                max_model_attempts,
                max_depth,
                deadline_seconds,
            }
            .validate()?,
        })
    }
}
impl Default for BudgetConfig {
    fn default() -> Self {
        Self::new(32, 4, 64, 1, 3600).expect("default delegation budget is valid")
    }
}

#[cfg(feature = "routing")]
#[derive(Clone)]
pub struct ChildRoutingConfig {
    strategy: RoutingStrategyRevisionInfo,
    profiles: std::collections::BTreeMap<String, aw::config::Profile>,
    executor: RoutingExecutor,
    idle_timeout: Duration,
    request_timeout: Duration,
}
#[cfg(feature = "routing")]
impl ChildRoutingConfig {
    pub fn new(
        strategy: RoutingStrategyRevisionInfo,
        file_config: &aw::config::FileConfig,
        executor: RoutingExecutor,
        idle_timeout: Duration,
        request_timeout: Duration,
    ) -> Result<Self> {
        if strategy.definition.role != "worker" {
            return Err(Error::Config(
                "subagent routing strategy must have role=worker".into(),
            ));
        }
        let profiles =
            crate::routing_runtime::preflight_strategy(file_config, &strategy.definition)?;
        Ok(Self {
            strategy,
            profiles,
            executor,
            idle_timeout,
            request_timeout,
        })
    }
}
#[cfg(not(feature = "routing"))]
#[derive(Clone)]
pub struct ChildRoutingConfig;

#[derive(Clone)]
pub struct ServiceConfig {
    #[cfg(feature = "web")]
    child_execution: Option<Arc<ChildExecution>>,
    retry: aw::retry::RetryPolicy,
    scheduled_retry: aw_store::RetryPolicy,
    child_tool_mode: ToolMode,
    child_tool_concurrency: LocalToolConcurrency,
    child_tool_limits: LocalToolLimits,
    budget: BudgetConfig,
    child_routing: Option<ChildRoutingConfig>,
    select_harness: bool,
    state_dir: PathBuf,
    trusted_git: Option<PathBuf>,
    child_actors: Option<crate::child_actors::Service>,
}
impl ServiceConfig {
    pub fn new(
        child_tool_mode: ToolMode,
        budget: BudgetConfig,
        state_dir: PathBuf,
        trusted_git: Option<PathBuf>,
    ) -> Self {
        Self {
            #[cfg(feature = "web")]
            child_execution: None,
            retry: Default::default(),
            scheduled_retry: Default::default(),
            child_tool_mode,
            child_tool_concurrency: LocalToolConcurrency::default(),
            child_tool_limits: LocalToolLimits::default(),
            budget,
            child_routing: None,
            select_harness: false,
            state_dir,
            trusted_git,
            child_actors: None,
        }
    }

    #[cfg(feature = "web")]
    pub(crate) fn with_child_execution(mut self, execution: Option<Arc<ChildExecution>>) -> Self {
        self.child_execution = execution;
        self
    }

    pub fn with_child_retry(mut self, retry: aw::retry::RetryPolicy) -> Self {
        self.retry = retry;
        self
    }

    /// Host-resolved policy for new durable operations across all descendants.
    pub fn with_scheduled_retry(mut self, policy: aw_store::RetryPolicy) -> Self {
        self.scheduled_retry = policy;
        self
    }

    pub fn with_harness_selection(mut self, enabled: bool) -> Self {
        self.select_harness = enabled;
        self
    }

    pub fn with_child_routing(mut self, child_routing: Option<ChildRoutingConfig>) -> Self {
        self.child_routing = child_routing;
        self
    }
    /// Host-only resource ceilings inherited by every tool-enabled child.
    /// These are never parsed from model subagent arguments.
    pub fn with_child_tool_runtime(
        mut self,
        concurrency: LocalToolConcurrency,
        limits: LocalToolLimits,
    ) -> Result<Self> {
        if self.child_tool_mode == ToolMode::Off {
            self.child_tool_concurrency = concurrency;
            self.child_tool_limits = limits;
            return Ok(self);
        }
        self.child_tool_concurrency = concurrency.validate()?;
        let names: &[&str] = match self.child_tool_mode {
            ToolMode::ReadOnly => &["read"],
            ToolMode::Workspace => &["read", "write", "edit"],
            ToolMode::Off => unreachable!("handled above"),
            ToolMode::Trusted => &["read", "write", "edit"],
        };
        self.child_tool_limits = limits.validate_for_names(names, false, false)?;
        Ok(self)
    }
    /// Explicit host-only opt-in to Actor metadata/control for existing
    /// durable child Sessions; the ordinary child path remains unchanged.
    #[allow(dead_code)] // AW-P6-7 hosted opt-in until AW-P6-9 root Session owner wiring
    pub fn with_child_actors(mut self, service: crate::child_actors::Service) -> Self {
        self.child_actors = Some(service);
        self
    }
}

struct Inner {
    #[cfg(feature = "web")]
    child_execution: Option<Arc<ChildExecution>>,
    store: SessionStore,
    accounts: ProviderAccounts,
    settings: Settings,
    retry: aw::retry::RetryPolicy,
    scheduled_retry: aw_store::RetryPolicy,
    select_harness: bool,
    child_tool_mode: ToolMode,
    child_tool_concurrency: LocalToolConcurrency,
    child_tool_limits: LocalToolLimits,
    budget: BudgetConfig,
    #[cfg(feature = "routing")]
    child_routing: Option<ChildRoutingConfig>,
    #[cfg(feature = "workspace")]
    state_dir: PathBuf,
    #[cfg(feature = "workspace")]
    git: Option<PathBuf>,
    active_background: AtomicUsize,
    child_actors: Option<crate::child_actors::Service>,
    agent_jobs: OnceLock<Arc<aw::agent_jobs::Router>>,
}

fn unix_micros() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros()
        .min(i64::MAX as u128) as i64
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AgentSpawnArgs {
    task: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    background: bool,
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    harness_revision: Option<aw_control::HarnessRevisionRef>,
    #[cfg(feature = "web")]
    #[serde(default)]
    placement: Option<String>,
}

#[derive(Clone)]
struct AgentConstructor {
    service: Service,
}

enum ChildRole<'a> {
    Agent {
        mode: SubagentMode,
        fingerprint: &'a str,
        #[cfg(feature = "web")]
        placement: Option<&'a str>,
        selection: aw_store::DelegatedAgentSelection<'a>,
    },
    Policy(Arc<DelegatedOriginalTool>),
}

struct DelegatedOriginalTool {
    gate: Arc<DelegatedExecutionGate>,
    name: &'static str,
    effect: ToolEffect,
}

impl Tool for DelegatedOriginalTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.name.to_owned(),
            description: "Execute exactly the prepared original trusted operation once. This tool takes no arguments; its factual ToolOutput is owned by the original executor, not by this delegate Agent.".into(),
            parameters: json!({
                "type":"object",
                "properties":{},
                "additionalProperties":false
            }),
            effect: self.effect.clone(),
        }
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        if arguments
            .as_object()
            .is_none_or(|object| !object.is_empty())
        {
            return Err(Error::Denied(
                "delegated original execution tool accepts no model-controlled arguments",
            ));
        }
        Ok(())
    }

    fn execute<'a>(&'a self, _ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            self.validate(arguments)?;
            self.gate.execute_original().await
        })
    }
}

fn delegated_operation_effect(operation: OperationId) -> Result<ToolEffect> {
    Ok(match operation {
        OperationId::Fs(
            FsTool::Ls | FsTool::Find | FsTool::Grep | FsTool::Read | FsTool::Bread,
        ) => ToolEffect::Read,
        OperationId::Fs(
            FsTool::Write
            | FsTool::Edit
            | FsTool::Patch
            | FsTool::Copy
            | FsTool::Move
            | FsTool::Remove
            | FsTool::Bwrite
            | FsTool::Bedit,
        ) => ToolEffect::Write,
        OperationId::Bash | OperationId::Pwsh | OperationId::Powershell | OperationId::Agent => {
            ToolEffect::Process
        }
        // Whole-Graph delegation coordinates the already-prepared Batch as
        // one opaque original executor. The existing Batch/JobManager remains
        // the sole Graph owner; the delegate receives no node arguments here.
        OperationId::Batch => ToolEffect::Control,
        OperationId::JobsList
        | OperationId::JobsGet
        | OperationId::JobsRead
        | OperationId::JobsAck
        | OperationId::JobsSend
        | OperationId::JobsCancel
        | OperationId::EventsSubscribe
        | OperationId::EventsPublish => ToolEffect::Control,
    })
}

fn kernel_effect(effect: &ToolEffect) -> aw_agent_kernel::capability::Effect {
    match effect {
        ToolEffect::Read => aw_agent_kernel::capability::Effect::Read,
        ToolEffect::Write => aw_agent_kernel::capability::Effect::Write,
        ToolEffect::Process => aw_agent_kernel::capability::Effect::Process,
        ToolEffect::Control => aw_agent_kernel::capability::Effect::Control,
        ToolEffect::Unknown => aw_agent_kernel::capability::Effect::Unknown,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PolicyOperationConfig {
    policy: aw_policy::Policy,
    revision: u64,
    enabled: bool,
}

impl PolicyOperationConfig {
    pub const fn passthrough() -> Self {
        Self {
            policy: aw_policy::Policy {
                deny: false,
                routes: aw_policy::Routes::LOCAL,
                prefer: Some(aw_policy::Strategy::Local),
                require_preferred: true,
                max_model_rounds: None,
            },
            revision: 1,
            enabled: false,
        }
    }

    pub fn deterministic(policy: aw_policy::Policy, revision: u64) -> Result<Self> {
        if revision == 0 {
            return Err(Error::Denied("policy operation revision must be nonzero"));
        }
        aw_policy::resolve_scoped(&[aw_policy::PolicyLayer {
            scope: aw_policy::PolicyScope::ToolCall,
            revision,
            policy: &policy,
        }])
        .map_err(|_| Error::Denied("invalid deterministic operation policy"))?;
        Ok(Self {
            policy,
            revision,
            enabled: true,
        })
    }
}

struct PreparedOriginalOperation {
    original: Arc<dyn Tool>,
    ctx: ToolContext,
    arguments: Value,
}

impl OriginalOperationExecutor for PreparedOriginalOperation {
    fn execute<'a>(&'a self) -> HostExecutionFuture<'a, ToolOutput> {
        Box::pin(async {
            self.ctx.check_cancellation()?;
            self.original.validate(&self.arguments)?;
            self.ctx.check_cancellation()?;
            self.original
                .execute(self.ctx.clone(), &self.arguments)
                .await
        })
    }
}

#[derive(Clone)]
pub struct PolicyOperationRouter {
    store: SessionStore,
    service: Option<Service>,
    accounts: ProviderAccounts,
    authority: aw_agent_core::tool::ToolBindingAuthority,
    config: PolicyOperationConfig,
    remote_sites: BTreeMap<String, aw_mcp::RemoteBridge>,
}

impl PolicyOperationRouter {
    pub fn new(
        service: Service,
        authority: aw_agent_core::tool::ToolBindingAuthority,
        config: PolicyOperationConfig,
    ) -> Result<Self> {
        if config.enabled {
            PolicyOperationConfig::deterministic(config.policy, config.revision)?;
        }
        Ok(Self {
            store: service.inner.store.clone(),
            accounts: service.inner.accounts.clone(),
            service: Some(service),
            authority,
            config,
            remote_sites: BTreeMap::new(),
        })
    }

    pub fn local(
        store: SessionStore,
        accounts: ProviderAccounts,
        authority: aw_agent_core::tool::ToolBindingAuthority,
        config: PolicyOperationConfig,
    ) -> Result<Self> {
        if config.enabled {
            PolicyOperationConfig::deterministic(config.policy, config.revision)?;
        }
        Ok(Self {
            store,
            service: None,
            accounts,
            authority,
            config,
            remote_sites: BTreeMap::new(),
        })
    }

    fn delegation_service(&self) -> Result<&Service> {
        self.service.as_ref().ok_or(Error::Denied(
            "operation route requires unavailable Agent delegation service",
        ))
    }

    pub fn with_remote_site(
        mut self,
        site: impl Into<String>,
        bridge: aw_mcp::RemoteBridge,
    ) -> Result<Self> {
        let site = site.into();
        if site.is_empty()
            || site.len() > 128
            || site.chars().any(char::is_control)
            || site == "local"
            || self.remote_sites.insert(site, bridge).is_some()
        {
            return Err(Error::Denied("invalid or duplicate remote execution site"));
        }
        Ok(self)
    }

    fn current_agent_ref(ctx: &ToolContext) -> Result<ResolvedExecutionRef> {
        let owner = ctx.execution_owner.as_ref().ok_or(Error::Denied(
            "policy operation routing requires a bound Agent owner",
        ))?;
        ExecutionRef::parse(owner.canonical_ref())
            .map_err(|_| Error::Denied("invalid bound Agent execution ref"))?
            .resolve(None, None)
            .map_err(|_| Error::Denied("invalid bound Agent execution ref"))
    }

    fn project_scope(agent: &ResolvedExecutionRef) -> String {
        let a = agent.agent_ref();
        format!("/d:{}/i:{}/p:{}", a.domain, a.identity, a.project)
    }

    fn target_domain(agent: &ResolvedExecutionRef) -> String {
        format!("d:{}", agent.agent_ref().domain)
    }

    fn canonical_target(
        operation: OperationId,
        ctx: &ToolContext,
        arguments: &Value,
    ) -> Result<String> {
        let current = Self::current_agent_ref(ctx)?;
        let ref_value = match operation {
            OperationId::JobsGet | OperationId::JobsRead | OperationId::JobsSend => {
                arguments.get("ref").and_then(Value::as_str).or(Some("."))
            }
            OperationId::JobsAck | OperationId::JobsCancel => {
                arguments.get("ref").and_then(Value::as_str)
            }
            _ => None,
        };
        if let Some(reference) = ref_value {
            return ExecutionRef::parse(reference)
                .map_err(|_| Error::Denied("invalid policy-routed execution ref"))?
                .resolve(Some(current.agent_ref()), None)
                .map(|resolved| resolved.canonical())
                .map_err(|_| Error::Denied("policy-routed ref needs unavailable context"));
        }
        Ok(current.canonical())
    }

    fn canonical_json_hash(value: &Value) -> [u8; 32] {
        fn write_value(hash: &mut Sha256, value: &Value) {
            match value {
                Value::Null => hash.update([0]),
                Value::Bool(value) => {
                    hash.update([1, u8::from(*value)]);
                }
                Value::Number(value) => {
                    hash.update([2]);
                    hash.update(value.to_string().as_bytes());
                }
                Value::String(value) => {
                    hash.update([3]);
                    hash.update((value.len() as u64).to_be_bytes());
                    hash.update(value.as_bytes());
                }
                Value::Array(values) => {
                    hash.update([4]);
                    hash.update((values.len() as u64).to_be_bytes());
                    for value in values {
                        write_value(hash, value);
                    }
                }
                Value::Object(values) => {
                    hash.update([5]);
                    hash.update((values.len() as u64).to_be_bytes());
                    let mut keys = values.keys().collect::<Vec<_>>();
                    keys.sort_unstable();
                    for key in keys {
                        hash.update((key.len() as u64).to_be_bytes());
                        hash.update(key.as_bytes());
                        write_value(hash, &values[key]);
                    }
                }
            }
        }
        let mut hash = Sha256::new();
        hash.update(b"aw-policy-operation-request-v1\0");
        write_value(&mut hash, value);
        hash.finalize().into()
    }

    fn request_digest(operation: OperationId, arguments: &Value) -> sha2::digest::Output<Sha256> {
        let mut hash = Sha256::new();
        hash.update(b"aw-policy-operation-semantic-request-v1\0");
        hash.update(operation.semantic_name().as_bytes());
        hash.update(Self::canonical_json_hash(arguments));
        hash.finalize()
    }

    fn remote_wire_ref(canonical: &str) -> Result<String> {
        let resolved = ExecutionRef::parse(canonical)
            .map_err(|_| Error::Denied("invalid canonical remote Job ref"))?
            .resolve(None, None)
            .map_err(|_| Error::Denied("remote Job ref must already be canonical"))?;
        match resolved.suffix() {
            [ExecutionSegment::Job(job)] => Ok(format!("j:{}", job.as_str())),
            [ExecutionSegment::Job(job), ExecutionSegment::Node(node)] => {
                Ok(format!("j:{}/n:{}", job.as_str(), node.get()))
            }
            _ => Err(Error::Denied(
                "remote dotlink control/read requires an exact finite Job or node ref",
            )),
        }
    }

    fn remote_arguments(
        operation: OperationId,
        canonical_target: &str,
        arguments: &Value,
    ) -> Result<Value> {
        let mut remote = arguments.as_object().cloned().ok_or(Error::Denied(
            "remote operation arguments must be an object",
        ))?;
        match operation {
            OperationId::JobsGet
            | OperationId::JobsRead
            | OperationId::JobsAck
            | OperationId::JobsSend
            | OperationId::JobsCancel => {
                remote.insert(
                    "ref".into(),
                    Value::String(Self::remote_wire_ref(canonical_target)?),
                );
            }
            OperationId::JobsList
            | OperationId::Fs(_)
            | OperationId::Bash
            | OperationId::Pwsh
            | OperationId::Powershell
            | OperationId::Batch => {}
            _ => {
                return Err(Error::Denied(
                    "operation has no initial dotlink bridge mapping",
                ))
            }
        }
        Ok(Value::Object(remote))
    }

    fn remote_read(operation: OperationId) -> bool {
        match operation {
            OperationId::Fs(tool) => tool.action() == aw_tools::filesystem::access::Action::Read,
            OperationId::JobsList | OperationId::JobsGet | OperationId::JobsRead => true,
            _ => false,
        }
    }

    fn remote_effect(operation: OperationId) -> bool {
        match operation {
            OperationId::Fs(tool) => tool.action() != aw_tools::filesystem::access::Action::Read,
            OperationId::Bash
            | OperationId::Pwsh
            | OperationId::Powershell
            | OperationId::Batch
            | OperationId::JobsAck
            | OperationId::JobsSend
            | OperationId::JobsCancel => true,
            _ => false,
        }
    }

    fn remote_session_action(operation: OperationId) -> Result<RemoteSessionAction> {
        if matches!(
            operation,
            OperationId::JobsAck | OperationId::JobsSend | OperationId::JobsCancel
        ) {
            Ok(RemoteSessionAction::Control)
        } else if matches!(
            operation,
            OperationId::Fs(_)
                | OperationId::Bash
                | OperationId::Pwsh
                | OperationId::Powershell
                | OperationId::Batch
        ) {
            Ok(RemoteSessionAction::Submit)
        } else {
            Err(Error::Denied("operation does not require remote Start"))
        }
    }

    /// Upstream disclosure check for an immutable committed remote effect.
    /// This never authorizes/retries the effect. The remote owner independently
    /// revalidates its concrete filesystem/Job/shell resource before releasing
    /// the retained receipt.
    fn remote_replay_payload_disclosed(
        &self,
        ctx: &ToolContext,
        operation: OperationId,
        authorization: &RemoteStartAuthorization,
    ) -> Result<bool> {
        authorization
            .validate()
            .map_err(|_| Error::Storage("persisted remote Start authorization is invalid"))?;
        let scope = ctx.scope.as_ref().ok_or(Error::Denied(
            "remote replay disclosure requires a durable Session/branch",
        ))?;
        if authorization.provenance.actor != ctx.actor.as_str()
            || authorization.provenance.session_id != scope.session_id
            || authorization.provenance.branch_id != scope.branch_id
            || authorization.intent.operation != operation.semantic_name()
            || authorization.intent.canonical_ref != authorization.provenance.source.resource_scope
        {
            return Ok(false);
        }

        match self.store.authorize_session_participation(
            &ctx.actor,
            &scope.session_id,
            SessionParticipationAction::View,
        ) {
            Ok(_) => {}
            Err(Error::Denied(_)) => return Ok(false),
            Err(error) => return Err(error),
        }

        let current = Self::current_agent_ref(ctx)?;
        let evidence = match AuthenticatedToolGrantEvidence::capture(
            &self.authority,
            &ctx.actor,
            operation.model_name(),
            operation.semantic_name(),
            Self::target_domain(&current),
            authorization.intent.canonical_ref.clone(),
            Self::project_scope(&current),
        ) {
            Ok(evidence) => evidence,
            Err(Error::Denied(_)) => return Ok(false),
            Err(error) => return Err(error),
        };
        let binding = evidence.binding();
        if ctx.authorize_peer_tool(binding).is_err() {
            return Ok(false);
        }
        let current_source = evidence.operation_context();
        let source = &authorization.provenance.source;
        let source_kind = current_source.source_kind.as_str();
        Ok(binding.source == ctx.source
            && binding.effect == ctx.effect
            && binding.execution_site == ctx.execution_site
            && current_source.operation == authorization.intent.operation
            && source_kind == source.source_kind
            && current_source.source_id == source.source_id
            && current_source.source_epoch == source.source_epoch
            && current_source.site == source.site
            && current_source.resource_scope == source.resource_scope)
    }

    fn withheld_remote_replay() -> ToolOutput {
        ToolOutput::text(
            "request identity is already consumed; protected replay content is unavailable under current disclosure; do not retry",
        )
    }

    fn policy_sha256(&self) -> String {
        let policy = self.config.policy;
        let mut hash = Sha256::new();
        hash.update(b"aw-policy-operation-config-v1\0");
        hash.update(self.config.revision.to_be_bytes());
        hash.update([
            u8::from(policy.deny),
            u8::from(policy.routes.contains(aw_policy::Strategy::Local)),
            u8::from(policy.routes.contains(aw_policy::Strategy::DelegateAgent)),
            match policy.prefer {
                None => 0,
                Some(aw_policy::Strategy::Local) => 1,
                Some(aw_policy::Strategy::DelegateAgent) => 2,
            },
            u8::from(policy.require_preferred),
            0, // Reserved byte in the v1 deterministic policy digest.
        ]);
        hash.update(policy.max_model_rounds.unwrap_or(0).to_be_bytes());
        format!("{:x}", hash.finalize())
    }

    fn decision_digest(revision: u64, route: aw_policy::Strategy, label: &str) -> String {
        let mut hash = Sha256::new();
        hash.update(b"aw-policy-operation-decision-v1\0");
        hash.update(revision.to_be_bytes());
        hash.update([match route {
            aw_policy::Strategy::Local => 1,
            aw_policy::Strategy::DelegateAgent => 2,
        }]);
        hash.update(label.as_bytes());
        format!("{:x}", hash.finalize())
    }

    fn selected_route(
        fact: &aw_store::PolicyAdmissionFact,
        fallback: aw_policy::Strategy,
    ) -> Result<aw_policy::Strategy> {
        match fact.decision_route.as_deref() {
            None => Ok(fallback),
            Some("local") => Ok(aw_policy::Strategy::Local),
            Some("delegate_agent") => Ok(aw_policy::Strategy::DelegateAgent),
            Some(_) => Err(Error::Protocol("invalid persisted policy route")),
        }
    }

    fn delegation_request(
        operation: OperationId,
        ctx: &ToolContext,
        target: &str,
    ) -> Result<DelegationRequest> {
        let mut request = DelegationRequest::transient(operation);
        let is_control = matches!(
            operation,
            OperationId::JobsAck | OperationId::JobsSend | OperationId::JobsCancel
        );
        let waits = matches!(operation, OperationId::JobsGet | OperationId::JobsRead);
        if !is_control && !waits {
            return Ok(request);
        }
        let current = Self::current_agent_ref(ctx)?;
        let current_turn = ResolvedExecutionRef::new(
            current.agent_ref().clone(),
            vec![ExecutionSegment::Turn(
                Handle::new(ctx.turn_id.to_string())
                    .map_err(|_| Error::Denied("invalid current Turn handle"))?,
            )],
        )
        .map_err(|_| Error::Denied("invalid current Turn ref"))?;
        let target = ExecutionRef::parse(target)
            .map_err(|_| Error::Denied("invalid delegated control target"))?
            .resolve(Some(current.agent_ref()), None)
            .map_err(|_| Error::Denied("delegated control target needs context"))?;
        request = request.with_control_target(target, current_turn, vec![current], Vec::new())?;
        Ok(request)
    }

    async fn route(
        &self,
        operation: OperationId,
        ctx: ToolContext,
        arguments: &Value,
        original: Arc<dyn Tool>,
    ) -> Result<ToolOutput> {
        let passthrough = self.is_local_passthrough(operation, &ctx.execution_site);
        let Some(scope) = ctx.scope.as_ref() else {
            if passthrough {
                ctx.check_cancellation()?;
                return original.execute(ctx, arguments).await;
            }
            return Err(Error::Denied(
                "policy operation routing requires a durable Session/branch",
            ));
        };
        // An accepted ToolCall is located before contextual refs or new-policy
        // preflight are evaluated. The original source/operation/arguments
        // fingerprint is stable even when `^` or a relative target has moved.
        let request_digest = Self::request_digest(operation, arguments);
        let request_sha256 = format!("{request_digest:x}");
        let prior_admission = self.store.policy_admission_replay(
            &ctx.actor,
            &scope.session_id,
            &scope.branch_id,
            ctx.turn_id,
            &ctx.call_id,
            &request_sha256,
        )?;
        if let Some(prior) = &prior_admission {
            prior.request.require_current_policy()?;
        }
        let invocation = format!("turn:{}/call:{}", ctx.turn_id, ctx.call_id);
        let committed_start = if Self::remote_effect(operation) {
            self.store.remote_start_lookup_attempt(
                &ctx.actor,
                &scope.session_id,
                &invocation,
                &ctx.call_id,
            )?
        } else {
            None
        };
        // Disabling routing cannot turn a previously admitted ToolCall into
        // an untracked local operation. Its original policy still owns replay.
        if passthrough && prior_admission.is_none() && committed_start.is_none() {
            ctx.check_cancellation()?;
            return original.execute(ctx, arguments).await;
        }
        let owner = ctx.execution_owner.as_ref().ok_or(Error::Denied(
            "policy operation routing requires an immutable Agent binding",
        ))?;
        if owner.session_id() != scope.session_id || owner.branch_id() != scope.branch_id {
            return Err(Error::Denied(
                "policy operation scope differs from bound Agent identity",
            ));
        }

        if ctx.actor != ctx.identity.actor
            || ctx.source != aw_agent_core::ToolSource::trusted_host()
        {
            return Err(Error::Denied(
                "policy operation source/actor is not an authenticated Host invocation",
            ));
        }
        if let Some(existing) = committed_start {
            if !prior_admission.as_ref().is_some_and(|prior| {
                prior.id == existing.provenance.policy_admission_id
                    && existing.provenance.branch_id == scope.branch_id
            }) {
                return Err(Error::Denied(
                    "remote Start lost its original policy admission or branch",
                ));
            }
            if existing.intent.original_request_sha256[..] != request_digest[..] {
                return Err(Error::Conflict(
                    "remote Start replay identity was reused with a changed original request",
                ));
            }
            let remote_arguments =
                Self::remote_arguments(operation, &existing.intent.canonical_ref, arguments)?;
            if !self.remote_replay_payload_disclosed(&ctx, operation, &existing)? {
                return Ok(Self::withheld_remote_replay());
            }
            let bridge = self
                .remote_sites
                .get(&existing.provenance.source.site)
                .ok_or(Error::Conflict(
                "committed remote Start site is no longer connected; preserve the original attempt",
            ))?;
            return bridge
                .call_effect(&ctx, operation, &remote_arguments, &existing)
                .await;
        }

        if let Some(prior) = prior_admission.as_ref() {
            match prior.state {
                PolicyAdmissionState::Consumed => {
                    return Err(Error::Conflict(
                        "policy ToolCall is already consumed; recover its original effect receipt",
                    ));
                }
                PolicyAdmissionState::Denied
                | PolicyAdmissionState::AskDenied
                | PolicyAdmissionState::AskExpired => {
                    return Err(Error::Denied(
                        "operation denied by original policy admission",
                    ));
                }
                PolicyAdmissionState::AskPending
                | PolicyAdmissionState::GuardianStarted
                | PolicyAdmissionState::GuardianUnknown
                | PolicyAdmissionState::GuardianSettled => {
                    return Err(Error::Conflict(
                        "original policy ToolCall is waiting/unknown; do not dispatch another attempt",
                    ));
                }
                PolicyAdmissionState::Claimed
                | PolicyAdmissionState::Allowed
                | PolicyAdmissionState::AskApproved
                | PolicyAdmissionState::Narrowed => {}
            }
        }

        self.accounts.select_exact(&ctx.actor, &ctx.identity)?;
        original.validate(arguments)?;
        if ctx.execution_site.is_empty() {
            return Err(Error::Denied(
                "policy operation execution site is not an authenticated Host invocation",
            ));
        }

        let current = Self::current_agent_ref(&ctx)?;
        let project_scope = Self::project_scope(&current);
        let target_domain = Self::target_domain(&current);
        let target = match &prior_admission {
            Some(prior) => prior.request.canonical_target.clone(),
            None => Self::canonical_target(operation, &ctx, arguments)?,
        };
        let evidence = AuthenticatedToolGrantEvidence::capture(
            &self.authority,
            &ctx.actor,
            operation.model_name(),
            operation.semantic_name(),
            target_domain.clone(),
            target.clone(),
            project_scope.clone(),
        )?;
        let binding = evidence.binding();
        if binding.source != ctx.source
            || binding.effect != ctx.effect
            || binding.execution_site != ctx.execution_site
        {
            return Err(Error::Denied(
                "policy operation context differs from exact live ToolBinding",
            ));
        }

        let operation_context = evidence.operation_context();
        let policy_context = aw_policy::PolicyContext {
            actor: ctx.actor.as_str(),
            domain: &target_domain,
            active_team: None,
            workspace: &project_scope,
            session: Some(owner.canonical_ref()),
            graph: None,
            node: None,
            invocation: &invocation,
            operation: operation_context,
        };
        let layer = aw_policy::PolicyLayer {
            scope: aw_policy::PolicyScope::ToolCall,
            revision: self.config.revision,
            policy: &self.config.policy,
        };
        let grant = evidence.as_policy_path();
        let authorized = aw_policy::resolve_authorized(&policy_context, &[grant], &[layer])
            .map_err(|_| Error::Denied("effective operation policy denied"))?;
        let effective = authorized.effective();

        let (subject, writer_epoch) =
            self.store
                .policy_admission_context(&ctx.actor, &scope.session_id, &scope.branch_id)?;
        let policy_sha = self.policy_sha256();
        let authority_sha = evidence.authority_sha256();
        let request = PolicyAdmissionRequest {
            session_id: scope.session_id.clone(),
            branch_id: scope.branch_id.clone(),
            writer_epoch,
            turn_id: ctx.turn_id,
            call_id: ctx.call_id.clone(),
            canonical_target: target.clone(),
            request_sha256,
            subject,
            policy_revision_sha256: policy_sha.clone(),
            authority_sha256: authority_sha.clone(),
            candidate_local: effective.routes().contains(aw_policy::Strategy::Local),
            candidate_delegate_agent: effective
                .routes()
                .contains(aw_policy::Strategy::DelegateAgent),
            guardian_required: false,
            guardian_identity: None,
            guardian_site: None,
            approval_scope: None,
            authorized_approvers: Vec::new(),
            approval_expires_at: None,
        };
        let claimed = self.store.policy_admission_claim(request)?;

        let decided = match claimed.state {
            PolicyAdmissionState::Claimed => {
                let route = effective.strategy();
                let digest = Self::decision_digest(self.config.revision, route, "allow");
                self.store.policy_admission_record_decision(
                    &scope.session_id,
                    &claimed.id,
                    aw_policy::PolicyDecision {
                        decision: aw_policy::Decision::Allow,
                        revision: self.config.revision,
                        route: Some(route),
                        approval_scope: None,
                        narrow_ref: None,
                    },
                    &digest,
                )?
            }
            _ => claimed,
        };

        if decided.state == PolicyAdmissionState::Consumed {
            if Self::remote_effect(operation)
                && Self::selected_route(&decided, effective.strategy())?
                    == aw_policy::Strategy::Local
            {
                if let Some(bridge) = self.remote_sites.get(&ctx.execution_site) {
                    let wire_arguments = Self::remote_arguments(operation, &target, arguments)?;
                    if let Some(authorization) = aw::policy_runtime::recover_remote_start(
                        aw::policy_runtime::RemoteStartReplayRequest {
                            store: &self.store,
                            actor: &ctx.actor,
                            session: &scope.session_id,
                            policy_admission_id: &decided.id,
                            original_invocation_id: &invocation,
                            effect_attempt_id: &ctx.call_id,
                            turn_id: ctx.turn_id,
                            call_id: &ctx.call_id,
                            operation: operation.semantic_name(),
                            canonical_ref: &target,
                            arguments_sha256: remote_arguments_sha256(&wire_arguments),
                            original_request_sha256: request_digest.into(),
                            session_action: Self::remote_session_action(operation)?,
                        },
                    )? {
                        if !self.remote_replay_payload_disclosed(&ctx, operation, &authorization)? {
                            return Ok(Self::withheld_remote_replay());
                        }
                        return bridge
                            .call_effect(&ctx, operation, &wire_arguments, &authorization)
                            .await;
                    }
                }
            }
            return Err(Error::Conflict(
                "policy admission already consumed; recover the original factual receipt",
            ));
        }
        match decided.state {
            PolicyAdmissionState::Denied
            | PolicyAdmissionState::AskDenied
            | PolicyAdmissionState::AskExpired => {
                return Err(Error::Denied("operation denied by admitted host policy"));
            }
            PolicyAdmissionState::AskPending => {
                return Err(Error::Conflict(
                    "operation awaits explicit policy approval before execution",
                ));
            }
            PolicyAdmissionState::Narrowed => {
                return Err(Error::Denied(
                    "direct Tool narrowing requires the pre-effect revision admission path",
                ));
            }
            PolicyAdmissionState::GuardianStarted
            | PolicyAdmissionState::GuardianUnknown
            | PolicyAdmissionState::GuardianSettled
            | PolicyAdmissionState::Claimed => {
                return Err(Error::Conflict(
                    "policy admission is unresolved and cannot execute",
                ));
            }
            PolicyAdmissionState::Allowed | PolicyAdmissionState::AskApproved => {}
            PolicyAdmissionState::Consumed => unreachable!("handled above"),
        }

        let strategy = Self::selected_route(&decided, effective.strategy())?;
        let consume_once = || {
            ctx.check_cancellation()?;
            evidence.with_revalidated_binding(&self.authority, &ctx.actor, || {
                self.store.policy_admission_consume_once(
                    &decided,
                    &policy_sha,
                    &authority_sha,
                    strategy,
                    None,
                )
            })
        };
        let remote_bridge = if strategy == aw_policy::Strategy::Local {
            self.remote_sites.get(&ctx.execution_site)
        } else {
            None
        };
        if let Some(bridge) = remote_bridge {
            let wire_arguments = Self::remote_arguments(operation, &target, arguments)?;
            if Self::remote_read(operation) {
                consume_once()?;
                let result = bridge.call_read(&ctx, operation, &wire_arguments).await;
                let _ = self
                    .store
                    .policy_admission_compact_consumed(&scope.session_id, &decided.id);
                return result;
            }
            if !Self::remote_effect(operation) {
                return Err(Error::Denied(
                    "operation is not supported by the initial dotlink bridge",
                ));
            }
            // A remote effect consumes the decision atomically with its Start.
            let lease = bridge.lease().await?;
            ctx.check_cancellation()?;
            evidence.revalidate(&self.authority)?;
            let intent = RemoteStartIntent {
                version: REMOTE_START_VERSION,
                original_invocation_id: invocation,
                turn_id: ctx.turn_id,
                call_id: ctx.call_id.clone(),
                effect_attempt_id: ctx.call_id.clone(),
                operation: operation.semantic_name().into(),
                canonical_ref: target,
                arguments_sha256: remote_arguments_sha256(&wire_arguments),
                original_request_sha256: request_digest.into(),
                session_action: Self::remote_session_action(operation)?,
                target: lease.target,
            };
            let authorization = aw::policy_runtime::authorize_remote_start(
                aw::policy_runtime::RemoteStartAdmissionRequest {
                    store: &self.store,
                    authority: &self.authority,
                    actor: &ctx.actor,
                    evidence: &evidence,
                    session: &scope.session_id,
                    policy_admission_id: &decided.id,
                    current_policy_revision_sha256: &policy_sha,
                    current_authority_sha256: &authority_sha,
                    selected_route: strategy,
                    authorized_narrow_ref: None,
                    intent,
                    issuer: lease.issuer,
                },
            )?;
            return bridge
                .call_effect(&ctx, operation, &wire_arguments, &authorization)
                .await;
        }

        consume_once()?;

        let original_executor = Arc::new(PreparedOriginalOperation {
            original,
            ctx: ctx.clone(),
            arguments: arguments.clone(),
        });
        let delegated = if strategy == aw_policy::Strategy::DelegateAgent {
            let request = Self::delegation_request(operation, &ctx, &target)?;
            let service = self.delegation_service()?;
            Some(DelegateExecution {
                request,
                port: service.policy_delegate_port(&ctx),
                delegate_binding: None,
                delegate_admission: service.policy_delegate_admission(&ctx),
            })
        } else {
            None
        };
        let result = execute_with_strategy(
            strategy,
            operation,
            original_executor,
            evidence,
            self.authority.clone(),
            delegated,
        )
        .await;
        // Detail compaction is post-effect maintenance. A failed compaction
        // leaves the full consumed replay row intact and must not replace the
        // executor's factual result.
        let _ = self
            .store
            .policy_admission_compact_consumed(&scope.session_id, &decided.id);
        result
    }
}

impl OperationRouter for PolicyOperationRouter {
    fn is_local_passthrough(&self, _operation: OperationId, execution_site: &str) -> bool {
        !self.config.enabled && !self.remote_sites.contains_key(execution_site)
    }

    fn execute<'a>(
        &'a self,
        operation: OperationId,
        ctx: ToolContext,
        arguments: &'a Value,
        original: Arc<dyn Tool>,
    ) -> ToolFuture<'a> {
        Box::pin(self.route(operation, ctx, arguments, original))
    }
}

#[derive(Clone)]
pub struct PolicyDelegateAdmission {
    service: Service,
    parent_context: ToolContext,
}

impl DelegateAdmissionAuthority for PolicyDelegateAdmission {
    fn revalidate(&self, request: &DelegationRequest) -> Result<()> {
        self.parent_context.check_cancellation()?;
        if request.delegate_agent().is_some() {
            return Err(Error::Denied(
                "transient AW policy delegate admission cannot retarget an existing Agent",
            ));
        }
        let scope = self.parent_context.scope.as_ref().ok_or(Error::Denied(
            "policy delegation requires a durable parent Session/branch",
        ))?;
        let owner = self
            .parent_context
            .execution_owner
            .as_ref()
            .ok_or(Error::Denied(
                "policy delegation requires a bound parent Agent identity",
            ))?;
        if owner.session_id() != scope.session_id
            || owner.branch_id() != scope.branch_id
            || self.parent_context.actor != self.parent_context.identity.actor
        {
            return Err(Error::Denied(
                "policy delegate parent identity differs from durable execution owner",
            ));
        }
        self.service.exact_selection(&self.parent_context)?;
        let branch = self
            .service
            .inner
            .store
            .branches(&self.parent_context.actor, &scope.session_id)?
            .into_iter()
            .find(|branch| branch.id == scope.branch_id)
            .ok_or(Error::Denied(
                "policy delegate parent branch is unavailable",
            ))?;
        if branch.active_run.is_none() {
            return Err(Error::Conflict(
                "policy delegation requires the original active parent Turn",
            ));
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct PolicyDelegatePort {
    service: Service,
    parent_context: ToolContext,
}

impl DelegateAgentPort for PolicyDelegatePort {
    fn drive<'a>(
        &'a self,
        request: &'a DelegationRequest,
        gate: Arc<DelegatedExecutionGate>,
    ) -> HostExecutionFuture<'a, ()> {
        Box::pin(async move {
            if request.delegate_agent().is_some() {
                return Err(Error::Denied(
                    "transient AW policy delegate port cannot retarget an existing Agent",
                ));
            }
            self.parent_context.check_cancellation()?;
            let operation = request.operation();
            let effect = delegated_operation_effect(operation)?;
            // Preserve the original capability identity even for Batch.
            // The delegate tool still accepts no arguments and routes only to
            // the already-prepared original executor, so Graph arguments stay
            // opaque without inventing a new child capability name.
            let name = operation.model_name();
            let tool = Arc::new(DelegatedOriginalTool {
                gate: gate.clone(),
                name,
                effect,
            });
            let task = format!(
                "You are the operation-scoped execution delegate for {}. You have exactly one tool named {}. Decide whether to execute the already-prepared operation, and if executing, invoke that tool exactly once. Do not invent arguments, do not call unrelated tools, and do not treat your prose as the operation result. The parent receives only the factual ToolOutput produced by that tool.",
                operation.semantic_name(),
                name,
            );
            let mut prepared = self
                .service
                .prepare(
                    &self.parent_context,
                    task,
                    Some(format!("Delegate: {}", operation.semantic_name())),
                    ChildRole::Policy(tool),
                )
                .await?;
            let lease = prepared.actor_lease.as_ref().ok_or(Error::Denied(
                "policy delegation requires the authenticated child Actor runtime",
            ))?;
            let authority = prepared.agent.tool_binding_authority();
            gate.bind_delegate_tool(&authority, &self.parent_context.actor, name)?;

            // The original gate owns the only operation receipt. Child prose
            // and internal Session locators never form a second ToolOutput.
            let store = &self.service.inner.store;
            let owner = &prepared.resource_owner;
            let id = &prepared.info.id;
            match lease
                .run_once(
                    &mut prepared.agent,
                    &prepared.selection,
                    self.parent_context.cancellation.clone(),
                )
                .await
            {
                Ok(turn) => {
                    use aw::conversation::Outcome;
                    let failure = Some(
                        turn.error
                            .as_deref()
                            .unwrap_or("subagent did not complete successfully"),
                    );
                    let (state, detail) = match turn.outcome {
                        Outcome::Completed => ("completed", None),
                        Outcome::Cancelled => ("cancelled", failure),
                        Outcome::Incomplete | Outcome::Failed => ("failed", failure),
                    };
                    store.settle_subagent(owner, id, state, detail)?;
                    lease.observe_settled(turn.needs_reconciliation)
                }
                Err(error) => {
                    let state = if matches!(error, Error::Cancelled) {
                        "cancelled"
                    } else {
                        "failed"
                    };
                    let detail: String = error.to_string().chars().take(2048).collect();
                    if store
                        .settle_subagent(owner, id, state, Some(&detail))
                        .is_ok()
                    {
                        // A lost provider/effect outcome still needs inspection.
                        let _ = lease.observe_settled(true);
                    }
                    Err(error)
                }
            }
        })
    }
}

struct ActiveBackground {
    counter: Arc<Inner>,
}
impl Drop for ActiveBackground {
    fn drop(&mut self) {
        self.counter
            .active_background
            .fetch_sub(1, Ordering::AcqRel);
    }
}

struct Prepared {
    info: SubagentInfo,
    resource_owner: PrincipalId,
    agent: Agent,
    journal: Arc<aw_store::SessionHandle>,
    selection: ProviderSelection,
    task: String,
    actor_lease: Option<crate::child_actors::ChildLease>,
    execution_lease: Option<ExecutionOwnershipLease>,
    job_runtime: Option<Arc<aw_tools_adapter::job_runtime::JobRuntime>>,
    _slot: Option<ActiveBackground>,
}

impl Prepared {
    fn needs_progress(&self, _inner: &Inner) -> bool {
        // A foreground descendant can hand off its lease but not its broker task.
        #[cfg(feature = "web")]
        if _inner.child_execution.is_some()
            && self
                .info
                .depth
                .is_some_and(|depth| depth < _inner.budget.limits.max_depth)
        {
            return true;
        }
        self.job_runtime.is_some()
    }
}

struct StableAgentRuntime {
    router: Arc<aw::agent_jobs::Router>,
    canonical_ref: String,
    owner: aw::actor_owner::Service,
    receiver: LiveAgentSignals,
    control: Arc<LiveAgentControl>,
}

impl Service {
    pub fn new(
        store: SessionStore,
        accounts: ProviderAccounts,
        settings: Settings,
        config: ServiceConfig,
    ) -> Result<Self> {
        let ServiceConfig {
            #[cfg(feature = "web")]
            child_execution,
            retry,
            scheduled_retry,
            child_tool_mode,
            child_tool_concurrency,
            child_tool_limits,
            budget,
            child_routing,
            select_harness,
            state_dir: _state_dir,
            trusted_git: _trusted_git,
            child_actors,
        } = config;
        if child_tool_mode == ToolMode::Trusted {
            return Err(Error::Denied(
                "child Agents do not support full mode or shell tools",
            ));
        }
        if let Some(actors) = child_actors.as_ref() {
            // Fail before private state/Git worktree provisioning when the
            // opted-in Runtime owner has not delegated exact target tool grants.
            actors.preflight_child_tool_mode(child_tool_mode)?;
        }
        #[cfg(not(feature = "routing"))]
        if child_routing.is_some() {
            return Err(Error::Denied("this build does not include child routing"));
        }
        #[cfg(not(feature = "workspace"))]
        if child_tool_mode != ToolMode::Off {
            return Err(Error::Denied(
                "this build needs the workspace/Git feature for tool-enabled subagents",
            ));
        }
        #[cfg(feature = "workspace")]
        let git = if child_tool_mode == ToolMode::Off {
            None
        } else {
            let git = _trusted_git.ok_or_else(|| {
                Error::Config(
                    "tool-enabled subagents require an explicit trusted Git executable".into(),
                )
            })?;
            if !git.is_absolute() || !git.is_file() {
                return Err(Error::Config(
                    "tool-enabled subagents require an absolute trusted AW_GIT executable".into(),
                ));
            }
            aw_platform::ensure_private_dir(&_state_dir)
                .map_err(|_| Error::Denied("subagent state directory is not private"))?;
            let subagents = _state_dir.join("subagents");
            aw_platform::ensure_private_dir(&subagents)
                .map_err(|_| Error::Denied("subagent state directory is not private"))?;
            let worktrees = subagents.join("worktrees");
            aw_platform::ensure_private_dir(&worktrees)
                .map_err(|_| Error::Denied("subagent worktree directory is not private"))?;
            Some(git.canonicalize()?)
        };
        Ok(Self {
            inner: Arc::new(Inner {
                #[cfg(feature = "web")]
                child_execution,
                store,
                accounts,
                settings,
                retry,
                scheduled_retry,
                select_harness,
                child_tool_mode,
                child_tool_concurrency,
                child_tool_limits,
                budget,
                #[cfg(feature = "routing")]
                child_routing,
                #[cfg(feature = "workspace")]
                state_dir: _state_dir,
                #[cfg(feature = "workspace")]
                git,
                active_background: AtomicUsize::new(0),
                child_actors,
                agent_jobs: OnceLock::new(),
            }),
            lineage: None,
        })
    }

    fn for_child(
        &self,
        root_id: String,
        allocation_id: String,
        depth: u8,
        #[cfg(feature = "web")] execution: Option<Execution>,
    ) -> Self {
        Self {
            inner: self.inner.clone(),
            lineage: Some(Lineage {
                root_id,
                allocation_id,
                depth,
                #[cfg(feature = "web")]
                execution,
            }),
        }
    }

    #[cfg(feature = "web")]
    fn execution_plan(&self) -> Option<&Execution> {
        match &self.lineage {
            Some(parent) => parent.execution.as_ref(),
            None => self
                .inner
                .child_execution
                .as_ref()
                .map(|config| &config.root),
        }
    }

    #[cfg(feature = "web")]
    fn placement_labels(&self) -> impl Iterator<Item = &str> {
        self.execution_plan()
            .into_iter()
            .flat_map(|plan| plan.child_options().offers().filter_map(|(key, _)| key))
    }

    pub fn policy_delegate_port(&self, parent_context: &ToolContext) -> Arc<dyn DelegateAgentPort> {
        Arc::new(PolicyDelegatePort {
            service: self.clone(),
            parent_context: parent_context.clone(),
        })
    }

    pub fn policy_delegate_admission(
        &self,
        parent_context: &ToolContext,
    ) -> Arc<dyn DelegateAdmissionAuthority> {
        Arc::new(PolicyDelegateAdmission {
            service: self.clone(),
            parent_context: parent_context.clone(),
        })
    }

    pub fn bind_agent_jobs_router(&self, router: Arc<aw::agent_jobs::Router>) -> Result<()> {
        let original = self.inner.agent_jobs.get_or_init(|| router.clone());
        if !Arc::ptr_eq(original, &router) {
            return Err(Error::Conflict(
                "subagent Service cannot be rebound to another Agent jobs router",
            ));
        }
        Ok(())
    }

    fn agent_jobs_router(&self) -> Result<&Arc<aw::agent_jobs::Router>> {
        self.inner.agent_jobs.get().ok_or(Error::Denied(
            "stable agent constructor requires the live Agent jobs router",
        ))
    }

    pub fn agent_tool(&self) -> Arc<dyn Tool> {
        Arc::new(AgentConstructor {
            service: self.clone(),
        })
    }
    pub fn authorize_decision(
        &self,
        ctx: &ToolContext,
        kind: aw_agent_core::DecisionKind,
        selected: &ProviderSelection,
    ) -> Result<()> {
        match &self.inner.child_actors {
            Some(actors) => actors.authorize_decision_step(ctx, kind, selected),
            None => ctx.check_cancellation(),
        }
    }
    fn exact_selection(&self, ctx: &ToolContext) -> Result<ProviderSelection> {
        self.inner.accounts.select_exact(&ctx.actor, &ctx.identity)
    }

    fn child_routing_revision_id(&self) -> Option<&str> {
        #[cfg(feature = "routing")]
        {
            self.inner
                .child_routing
                .as_ref()
                .map(|routing| routing.strategy.revision_id.as_str())
        }
        #[cfg(not(feature = "routing"))]
        {
            None
        }
    }

    async fn select_child_target(
        &self,
        ctx: &ToolContext,
        root: &aw_store::DelegationRootInfo,
        allocation: &aw_store::DelegationChildAllocationInfo,
        parent_selection: ProviderSelection,
        task: &str,
    ) -> Result<ProviderSelection> {
        #[cfg(feature = "routing")]
        {
            let Some(config) = self.inner.child_routing.as_ref() else {
                return Ok(parent_selection);
            };
            if root.child_routing_revision_id.as_deref()
                != Some(config.strategy.revision_id.as_str())
            {
                return Err(Error::Conflict(
                    "delegation root child routing revision differs from host configuration",
                ));
            }
            let scope = ctx.scope.as_ref().ok_or(Error::Denied(
                "routed subagents require a durable direct parent Session/branch",
            ))?;
            let scratch = Agent::builder_from_selection(
                parent_selection.clone(),
                AgentOptions::new(
                    parent_selection.identity().account_id.clone(),
                    parent_selection.identity().model.clone(),
                ),
            )
            .build()?;
            let remaining_micros = root.deadline_at.saturating_sub(unix_micros());
            if remaining_micros <= 0 {
                return Err(Error::Limit("delegation root deadline is exhausted"));
            }
            let input = crate::routing_runtime::routing_input(
                &config.strategy.revision_id,
                &config.strategy.definition,
                "worker",
                "subagents",
                task,
                config
                    .request_timeout
                    .min(Duration::from_micros(remaining_micros as u64)),
            )?;
            let strategy = &config.strategy.definition;
            let affinity = if strategy.mode == RoutingMode::RouteOnce {
                self.inner.store.routing_affinity(
                    &ctx.actor,
                    &scope.session_id,
                    &scope.branch_id,
                    &input.evidence.role,
                    &input.evidence.lineage,
                )?
            } else {
                None
            };
            let resolved = match strategy.mode {
                RoutingMode::Fixed => Some((
                    RoutingSelectionSource::Fixed,
                    strategy
                        .fixed_target
                        .as_deref()
                        .ok_or(Error::Storage("fixed child route lost its target"))?,
                )),
                RoutingMode::RouteOnce => affinity
                    .as_ref()
                    .filter(|value| value.strategy_revision_id == config.strategy.revision_id)
                    .map(|value| (RoutingSelectionSource::Affinity, value.target_id.as_str())),
                RoutingMode::RouteEachPrompt => None,
            };
            let (selection, operation_id) = if let Some((source, target_id)) = resolved {
                let target = routing_target(strategy, target_id)
                    .map_err(|error| Error::Config(error.to_string()))?;
                let selection = crate::routing_runtime::register_child_target(
                    &scratch,
                    &self.inner.store,
                    &config.profiles,
                    target,
                    config.idle_timeout,
                    &parent_selection,
                )?;
                selection.revalidate()?;
                let (input_sha256, candidate_ids_sha256) = input.digests()?;
                let operation = self.inner.store.routing_admit_resolved(
                    &ctx.actor,
                    &config.strategy.revision_id,
                    &scope.session_id,
                    &scope.branch_id,
                    &input.evidence.role,
                    &input.evidence.lineage,
                    &input_sha256,
                    &candidate_ids_sha256,
                    source,
                    target_id,
                )?;
                (selection, operation.id)
            } else {
                self.classify_child_target(
                    ctx,
                    root,
                    allocation,
                    &scratch,
                    &parent_selection,
                    config,
                    input,
                    affinity.map(|value| value.revision),
                )
                .await?
            };
            ctx.check_cancellation()?;
            self.inner.store.routing_consume_for_delegation(
                &ctx.actor,
                &operation_id,
                &allocation.id,
                selection.identity(),
            )?;
            Ok(selection)
        }
        #[cfg(not(feature = "routing"))]
        {
            let _ = (ctx, root, allocation, task);
            Ok(parent_selection)
        }
    }

    #[cfg(feature = "routing")]
    #[allow(clippy::too_many_arguments)]
    async fn classify_child_target(
        &self,
        ctx: &ToolContext,
        root: &aw_store::DelegationRootInfo,
        allocation: &aw_store::DelegationChildAllocationInfo,
        scratch: &Agent,
        parent_selection: &ProviderSelection,
        config: &ChildRoutingConfig,
        input: RoutingInput,
        affinity_expected_revision: Option<u64>,
    ) -> Result<(ProviderSelection, String)> {
        let strategy = &config.strategy.definition;
        let classifier = strategy
            .classifier
            .as_ref()
            .ok_or(Error::Storage("classified child route lost its classifier"))?;
        let classifier_selection = crate::routing_runtime::register_child_target(
            scratch,
            &self.inner.store,
            &config.profiles,
            classifier,
            config.idle_timeout,
            parent_selection,
        )?;
        self.authorize_decision(
            ctx,
            aw_agent_core::DecisionKind::Routing,
            &classifier_selection,
        )?;
        let scope = ctx.scope.as_ref().ok_or(Error::Denied(
            "classified child routing requires direct parent Session/branch",
        ))?;
        let (input_sha256, candidate_ids_sha256) = input.digests()?;
        let operation = self.inner.store.routing_admit_classifier(
            &ctx.actor,
            &config.strategy.revision_id,
            &scope.session_id,
            &scope.branch_id,
            &input.evidence.role,
            &input.evidence.lineage,
            &input_sha256,
            &candidate_ids_sha256,
        )?;
        let inner_journal = match self
            .inner
            .store
            .routing_classifier_journal(ctx.actor.clone(), &operation.id)
        {
            Ok(journal) => journal,
            Err(error) => {
                self.inner.store.routing_settle_unstarted(
                    &ctx.actor,
                    &operation.id,
                    matches!(error, Error::Cancelled),
                    &error.to_string(),
                )?;
                return Err(error);
            }
        };
        let journal =
            inner_journal.for_delegation(&root.id, &allocation.id, classifier_selection.identity());
        let result = match config
            .executor
            .execute(&classifier_selection, &input, &journal, ctx.cancelled())
            .await
        {
            Ok(result) => result,
            Err(error) => {
                self.inner.store.routing_settle_unstarted(
                    &ctx.actor,
                    &operation.id,
                    matches!(error, Error::Cancelled),
                    &error.to_string(),
                )?;
                return Err(error);
            }
        };
        if result.outcome != aw::conversation::Outcome::Completed {
            return Err(Error::Protocol(
                "child routing classifier did not produce one valid completed candidate; inspect `aw route status` before retrying",
            ));
        }
        ctx.check_cancellation()?;
        let target_id = result
            .proposal
            .ok_or(Error::Protocol(
                "completed child routing decision has no candidate",
            ))?
            .candidate_id;
        let target = routing_target(strategy, &target_id)
            .map_err(|error| Error::Config(error.to_string()))?;
        let selection = crate::routing_runtime::register_child_target(
            scratch,
            &self.inner.store,
            &config.profiles,
            target,
            config.idle_timeout,
            parent_selection,
        )?;
        selection.revalidate()?;
        if strategy.mode == RoutingMode::RouteOnce {
            ctx.check_cancellation()?;
            self.inner.store.routing_affinity_establish(
                &ctx.actor,
                &operation.id,
                affinity_expected_revision,
            )?;
        }
        Ok((selection, operation.id))
    }

    fn resolve_agent_history_from(&self, ctx: &ToolContext, reference: &str) -> Result<String> {
        let owner = ctx.execution_owner.as_ref().ok_or(Error::Denied(
            "agent history fork requires a bound current Agent",
        ))?;
        let current = ExecutionRef::parse(owner.canonical_ref())
            .map_err(|_| Error::Denied("invalid bound current Agent ref"))?
            .resolve(None, None)
            .map_err(|_| Error::Denied("invalid bound current Agent ref"))?;
        if !current.suffix().is_empty() {
            return Err(Error::Denied(
                "current execution owner is not an Agent root",
            ));
        }
        let resolved = aw::agent_jobs::resolve_agent_reference(
            &self.inner.store,
            &ctx.actor,
            current.agent_ref(),
            reference,
        )?;
        if !matches!(resolved.suffix(), [] | [ExecutionSegment::Turn(_)]) {
            return Err(Error::Denied(
                "agent from accepts only an Agent ref or settled Turn ref",
            ));
        }
        let source = resolved.agent_ref();
        let here = current.agent_ref();
        if source.domain != here.domain
            || source.identity != here.identity
            || source.project != here.project
        {
            return Err(Error::Denied(
                "model agent from source must stay in the current Project",
            ));
        }
        Ok(resolved.canonical())
    }

    fn default_title(task: &str) -> String {
        let mut title = String::from("Subagent: ");
        for ch in task.trim().chars().take(72) {
            title.push(ch);
        }
        if title == "Subagent: " {
            "Subagent".into()
        } else {
            title
        }
    }

    fn permits_harness_selection(&self) -> bool {
        self.inner.select_harness && self.lineage.is_none()
    }

    fn validate_agent_args(&self, arguments: &Value) -> Result<AgentSpawnArgs> {
        if arguments.get("harness_revision").is_some() && !self.permits_harness_selection() {
            return Err(Error::Denied(
                "Agent creation with a selected harness is not enabled",
            ));
        }
        #[cfg(feature = "web")]
        if let Some(value) = arguments.get("placement") {
            if !self
                .placement_labels()
                .any(|label| Some(label) == value.as_str())
            {
                return Err(Error::Denied("child placement not granted"));
            }
        }
        let args: AgentSpawnArgs = serde_json::from_value(arguments.clone())
            .map_err(|_| Error::Denied("invalid agent constructor arguments"))?;
        if args.task.trim().is_empty()
            || args.task.len() > aw::config::MAX_PROMPT_BYTES
            || args.task.contains('\0')
        {
            return Err(Error::Config(
                "agent task needs 1..131072 bounded UTF-8 bytes".into(),
            ));
        }
        if let Some(title) = &args.title {
            if title.trim().is_empty() || title.len() > 160 || title.chars().any(char::is_control) {
                return Err(Error::Config(
                    "agent title needs 1..160 printable bytes".into(),
                ));
            }
        }
        if let Some(reference) = &args.from {
            if reference.is_empty() || reference.contains('\0') {
                return Err(Error::Config("agent from ref is invalid".into()));
            }
        }
        Ok(args)
    }

    fn agent_constructor_fingerprint(
        &self,
        ctx: &ToolContext,
        args: &AgentSpawnArgs,
    ) -> Result<String> {
        let owner = ctx.execution_owner.as_ref().ok_or(Error::Denied(
            "agent constructor requires a bound parent Agent",
        ))?;
        let scope = ctx.scope.as_ref().ok_or(Error::Denied(
            "agent constructor requires a durable parent scope",
        ))?;
        if ctx.identity.actor != ctx.actor
            || ctx.source != aw_agent_core::ToolSource::trusted_host()
            || ctx.effect != ToolEffect::Process
            || owner.session_id() != scope.session_id
            || owner.branch_id() != scope.branch_id
            || self
                .inner
                .store
                .agent_execution_binding(&ctx.actor, owner.canonical_ref())?
                != *owner
        {
            return Err(Error::Denied(
                "Agent constructor caller or parent binding changed",
            ));
        }

        // Keep the original no-fork shape. Historical resolved "from" hashes
        // cannot prove which selector the caller actually supplied.
        let mut request = json!({
            "task": args.task,
            "title": args.title,
            "background": args.background,
            "parent_agent": owner.canonical_ref(),
            "session": scope.session_id,
            "branch": scope.branch_id,
            "turn": ctx.turn_id,
            "source_kind": ctx.source.kind_label(),
            "source_id": ctx.source.id,
            "source_epoch": ctx.source.epoch,
            "execution_site": ctx.execution_site,
            "identity": ctx.identity,
        });
        if let Some(reference) = &args.from {
            request["requested_from"] = json!(reference);
        }
        if let Some(revision) = &args.harness_revision {
            request["harness_revision"] = json!(revision);
        }
        #[cfg(feature = "web")]
        if let Some(label) = &args.placement {
            request["placement"] = json!(label);
        }
        let mut hash = Sha256::new();
        hash.update(b"aw-agent-constructor-request-v1\0");
        serde_json::to_writer(&mut hash, &request)
            .map_err(|_| Error::Protocol("cannot encode Agent constructor fingerprint"))?;
        Ok(format!("{:x}", hash.finalize()))
    }

    fn reserve_background(inner: &Arc<Inner>) -> Result<ActiveBackground> {
        loop {
            let current = inner.active_background.load(Ordering::Acquire);
            if current >= MAX_ACTIVE_BACKGROUND {
                return Err(Error::Limit(
                    "at most four background subagents may run at once",
                ));
            }
            if inner
                .active_background
                .compare_exchange(current, current + 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                return Ok(ActiveBackground {
                    counter: inner.clone(),
                });
            }
        }
    }

    #[cfg(feature = "workspace")]
    fn provision_execution_binding(
        &self,
        ctx: &ToolContext,
        child_tool_mode: ToolMode,
        delegation_root_id: &str,
        delegation_allocation_id: &str,
    ) -> Result<Option<String>> {
        let inner = &self.inner;
        if child_tool_mode == ToolMode::Off {
            return Ok(None);
        }
        ctx.check_cancellation()?;
        let owner = ctx.execution_owner.as_ref().ok_or(Error::Denied(
            "managed worktree requires a bound parent Agent",
        ))?;
        let parent = inner.store.session(&ctx.actor, owner.session_id())?;
        let git = inner.git.as_ref().ok_or(Error::Denied(
            "tool-enabled subagents require a trusted Git executable",
        ))?;
        let _layout = inner.store.hold_subagent_parent_layout(
            &ctx.actor,
            owner,
            ctx.turn_id,
            &parent.binding.tool_root,
        )?;
        let repo =
            aw_git::Repository::discover(git, &parent.binding.tool_root).map_err(|error| {
                Error::Config(format!("cannot prepare isolated child worktree: {error}"))
            })?;
        let repo_root = repo.root().canonicalize()?;
        let parent_cwd = parent.binding.working_directory.canonicalize()?;
        let parent_tool_root = parent.binding.tool_root.canonicalize()?;
        if parent_cwd.strip_prefix(&repo_root).is_err()
            || parent_tool_root.strip_prefix(&repo_root).is_err()
        {
            return Err(Error::Denied(
                "parent cwd/tool root must stay inside one Git worktree for Phase 42",
            ));
        }
        let base_revision = repo
            .clean_head_for_managed_worktree()
            .map_err(|error| Error::Config(format!("cannot snapshot parent worktree: {error}")))?;
        let managed_parent = inner.state_dir.join("subagents").join("worktrees");
        let managed_parent = managed_parent.canonicalize()?;
        if managed_parent.starts_with(&repo_root) {
            return Err(Error::Denied(
                "aw managed-worktree directory cannot live inside the parent repository",
            ));
        }
        if let Some(lineage) = &self.lineage {
            let parent_execution = inner
                .store
                .subagent_execution_binding_for_child_session(&ctx.actor, owner.session_id())?
                .ok_or(Error::Denied(
                    "recursive tool-enabled delegation requires the direct parent managed binding",
                ))?;
            if parent_execution.state != "bound"
                || parent_execution.delegation_root_id.as_deref() != Some(&lineage.root_id)
                || parent_execution.delegation_allocation_id.as_deref()
                    != Some(&lineage.allocation_id)
                || parent_execution.execution_root.canonicalize()? != repo_root
            {
                return Err(Error::Denied(
                    "recursive tool-enabled delegation parent binding does not match lineage",
                ));
            }
        } else if repo_root.starts_with(&managed_parent) {
            return Err(Error::Denied(
                "top-level parent repository cannot already be an aw managed subagent worktree",
            ));
        }
        ctx.check_cancellation()?;
        let binding_id = aw_store::new_subagent_execution_binding_id()?;
        let execution_root = managed_parent.join(&binding_id);
        inner.store.plan_subagent_execution_binding(
            &ctx.actor,
            &binding_id,
            owner.session_id(),
            owner.branch_id(),
            ctx.turn_id,
            delegation_root_id,
            delegation_allocation_id,
            child_tool_mode.storage_label(),
            &repo_root,
            &execution_root,
            &base_revision,
        )?;
        match repo.create_managed_worktree(&execution_root, &base_revision) {
            Ok(worktree) => {
                if !worktree
                    .path
                    .canonicalize()
                    .is_ok_and(|actual| actual == execution_root)
                    || worktree.head.as_deref() != Some(&base_revision)
                {
                    let _ = inner.store.mark_subagent_execution_unknown(
                        &ctx.actor,
                        &binding_id,
                        "managed worktree verification differed from the planned path/revision",
                    );
                    return Err(Error::Storage(
                        "managed worktree outcome requires inspection; no automatic retry",
                    ));
                }
                inner
                    .store
                    .mark_subagent_execution_ready(&ctx.actor, &binding_id)?;
                Ok(Some(binding_id))
            }
            Err(error) => {
                let detail = format!("managed worktree creation outcome unknown: {error}");
                let _ =
                    inner
                        .store
                        .mark_subagent_execution_unknown(&ctx.actor, &binding_id, &detail);
                Err(Error::Storage(
                    "managed worktree creation outcome requires inspection; no automatic retry",
                ))
            }
        }
    }

    #[cfg(not(feature = "workspace"))]
    fn provision_execution_binding(
        &self,
        _ctx: &ToolContext,
        child_tool_mode: ToolMode,
        _delegation_root_id: &str,
        _delegation_allocation_id: &str,
    ) -> Result<Option<String>> {
        if child_tool_mode == ToolMode::Off {
            Ok(None)
        } else {
            Err(Error::Denied(
                "this build does not include managed Git worktrees",
            ))
        }
    }

    /// The stock image cannot host mutation or delegation callbacks.
    /// Do not remove registrations to make an unsupported placement appear viable.
    #[cfg(feature = "web")]
    fn require_resident_child(
        &self,
        role: &ChildRole<'_>,
        harness: Option<&aw_control::HarnessDefinition>,
    ) -> Result<()> {
        if matches!(role, ChildRole::Policy(_)) {
            return Err(Error::Unavailable(
                "policy delegate has no resident Tool factory",
            ));
        }
        // Only the fixed host Toolset can expose non-read callbacks. Its explicit
        // allowlist is a ceiling, not authority to manufacture a missing Tool.
        let visible = |name: &str| {
            harness.is_none_or(|definition| {
                definition.toolset.revision == "fixed-v1"
                    && definition
                        .tools
                        .as_ref()
                        .is_none_or(|names| names.iter().any(|n| n == name))
            })
        };
        let depth = self
            .lineage
            .as_ref()
            .map_or(1, |parent| parent.depth.saturating_add(1));
        if (depth < self.inner.budget.limits.max_depth && visible("agent"))
            || (self.inner.child_tool_mode == ToolMode::Workspace
                && (visible("write") || visible("edit")))
        {
            return Err(Error::Unavailable(
                "child Toolset requires a resident implementation",
            ));
        }
        Ok(())
    }

    async fn prepare(
        &self,
        ctx: &ToolContext,
        task: String,
        title: Option<String>,
        role: ChildRole<'_>,
    ) -> Result<Prepared> {
        let inner = &self.inner;
        let (mode, policy_gate, harness_revision) = match &role {
            ChildRole::Agent {
                mode, selection, ..
            } => (*mode, None, selection.harness_revision),
            ChildRole::Policy(gate) => (SubagentMode::Foreground, Some(gate), None),
        };
        let stable_agent = policy_gate.is_none();
        let check_parent = || -> Result<()> {
            ctx.check_cancellation()?;
            if let (true, Some(gate)) = (stable_agent, &ctx.live_step_gate) {
                gate.allow_tool("agent", &ctx.source, &ctx.effect)?;
            }
            Ok(())
        };
        check_parent()?;
        // The fixed creation host rejects unknown settings and component or budget
        // changes. Pin the very revision that passed before any child allocation.
        let candidate = if let Some(revision) = harness_revision {
            let owner = ctx.execution_owner.as_ref().ok_or(Error::Denied(
                "selected harness requires a bound parent Agent",
            ))?;
            Some(inner.store.host_harness_get(
                &ctx.actor,
                owner.canonical_ref(),
                revision.as_str(),
            )?)
        } else {
            None
        };
        let pin = candidate
            .as_ref()
            .map(|candidate| aw_agent_core::HarnessExecutionPin {
                revision: candidate.revision.as_str().to_owned(),
                digest: candidate.digest.clone(),
                binding_revision: 1,
            });
        let parent_selection = inner.accounts.select_exact(&ctx.actor, &ctx.identity)?;
        #[cfg(feature = "web")]
        let placement = {
            let label = match &role {
                ChildRole::Agent { placement, .. } => *placement,
                ChildRole::Policy(_) => None,
            };
            match (&inner.child_execution, self.execution_plan()) {
                (None, None) if label.is_none() => None,
                (Some(config), Some(plan)) => {
                    let owner = ctx.execution_owner.as_ref().ok_or(Error::Denied(
                        "child placement requires a bound parent Agent",
                    ))?;
                    let selected = config.select(plan, owner, pin.as_ref(), label)?;
                    if selected.executor.is_some() {
                        self.require_resident_child(
                            &role,
                            candidate.as_ref().map(|c| &c.definition),
                        )?;
                    }
                    Some(selected)
                }
                _ => return Err(Error::Denied("missing child execution plan")),
            }
        };
        #[cfg(feature = "web")]
        if ctx.resource_domain.is_some() && placement.as_ref().is_none_or(|p| p.executor.is_none())
        {
            return Err(Error::Denied("child cannot leave parent resource domain"));
        }
        #[cfg(not(feature = "web"))]
        if ctx.resource_domain.is_some() {
            return Err(Error::Denied("child resource domains unavailable"));
        }
        if let Some(candidate) = candidate {
            aw::agent_lifecycle::validate_creation_harness(
                candidate.definition,
                &aw_agent_core::ToolPolicy::default(),
                inner.settings.max_output_bytes,
            )?;
        }
        let child_tool_mode = if stable_agent {
            inner.child_tool_mode
        } else {
            ToolMode::Off
        };
        let scope = ctx.scope.as_ref().ok_or(Error::Denied(
            "subagents require a durable parent Session/branch",
        ))?;
        let resource_owner = if policy_gate.is_some() {
            inner.store.authorize_session_participation(
                &ctx.actor,
                &scope.session_id,
                SessionParticipationAction::Submit,
            )?;
            inner.store.session(&ctx.actor, &scope.session_id)?.owner
        } else {
            ctx.actor.clone()
        };
        let participant_policy_delegate = policy_gate.is_some() && resource_owner != ctx.actor;
        if participant_policy_delegate && self.lineage.is_some() {
            return Err(Error::Denied(
                "participant policy delegation requires the root Agent Session",
            ));
        }
        let child_routing_revision_id = if policy_gate.is_some() {
            None
        } else {
            self.child_routing_revision_id()
        };
        let execution_scope = ctx.execution_scope.clone();
        let execution_lease = execution_scope
            .as_ref()
            .map(|scope| scope.acquire())
            .transpose()?;

        // Reserve only after admission; keep the slot across the first Turn and handoff.
        check_parent()?;
        let slot = stable_agent
            .then(|| Self::reserve_background(inner))
            .transpose()?;
        let title = title.unwrap_or_else(|| Self::default_title(&task));
        let task_sha256 = format!("{:x}", Sha256::digest(task.as_bytes()));
        let (root, allocation) = if let Some(lineage) = &self.lineage {
            if lineage.depth >= inner.budget.limits.max_depth {
                return Err(Error::Limit("delegation recursive depth limit reached"));
            }
            inner.store.reserve_delegation_descendant(
                &resource_owner,
                &lineage.root_id,
                &lineage.allocation_id,
                &scope.session_id,
                &scope.branch_id,
                ctx.turn_id,
                inner.budget.limits,
                child_routing_revision_id,
                &ctx.identity,
            )?
        } else {
            inner.store.reserve_delegation_child(
                &resource_owner,
                &scope.session_id,
                &scope.branch_id,
                ctx.turn_id,
                inner.budget.limits,
                child_routing_revision_id,
                1,
            )?
        };
        let selected_result = if policy_gate.is_some() {
            Ok(parent_selection)
        } else {
            self.select_child_target(ctx, &root, &allocation, parent_selection, &task)
                .await
        };
        // Routing can suspend. Recheck before any worktree or child creation.
        let selected = match selected_result.and_then(|selection| {
            check_parent()?;
            Ok(selection)
        }) {
            Ok(selection) => selection,
            Err(error) => {
                let detail = error.to_string();
                let bounded = detail.chars().take(2048).collect::<String>();
                let _ = inner.store.fail_delegation_child_allocation(
                    &resource_owner,
                    &allocation.id,
                    &bounded,
                );
                return Err(error);
            }
        };
        let execution_binding_id = match self.provision_execution_binding(
            ctx,
            child_tool_mode,
            &root.id,
            &allocation.id,
        ) {
            Ok(value) => value,
            Err(error) => {
                let detail = error.to_string();
                let bounded = detail.chars().take(2048).collect::<String>();
                let _ = inner.store.fail_delegation_child_allocation(
                    &resource_owner,
                    &allocation.id,
                    &bounded,
                );
                return Err(error);
            }
        };
        let tool_mode = child_tool_mode.storage_label().to_owned();
        let creation = if let ChildRole::Agent {
            fingerprint,
            selection,
            ..
        } = &role
        {
            inner.store.create_agent_job_session(
                &resource_owner,
                &scope.session_id,
                &scope.branch_id,
                ctx.turn_id,
                &title,
                &task_sha256,
                selected.identity(),
                &root.id,
                &allocation.id,
                allocation.depth,
                &tool_mode,
                execution_binding_id.as_deref(),
                mode,
                &ctx.call_id,
                fingerprint,
                *selection,
            )
        } else if participant_policy_delegate {
            inner.store.create_participant_policy_delegate_session(
                &resource_owner,
                &scope.session_id,
                &scope.branch_id,
                ctx.turn_id,
                &title,
                &task_sha256,
                selected.identity(),
                &root.id,
                &allocation.id,
                allocation.depth,
                &tool_mode,
                execution_binding_id.as_deref(),
                mode,
            )
        } else {
            inner.store.create_subagent_session(
                &resource_owner,
                &scope.session_id,
                &scope.branch_id,
                ctx.turn_id,
                &title,
                &task_sha256,
                selected.identity(),
                &root.id,
                &allocation.id,
                allocation.depth,
                &tool_mode,
                execution_binding_id.as_deref(),
                mode,
            )
        };
        let (info, child, child_branch) = match creation {
            Ok(value) => value,
            Err(error) => {
                let detail = error.to_string();
                let bounded = detail.chars().take(2048).collect::<String>();
                let _ = inner.store.fail_delegation_child_allocation(
                    &resource_owner,
                    &allocation.id,
                    &bounded,
                );
                return Err(error);
            }
        };

        let mut options = AgentOptions::new(
            selected.identity().account_id.clone(),
            selected.identity().model.clone(),
        );
        options.retry = inner.retry;
        let child_scope = match child_tool_mode {
            ToolMode::Off => "You have no local file or shell tools.",
            ToolMode::ReadOnly => {
                "You may read bounded files only inside your isolated managed Git worktree."
            }
            ToolMode::Workspace => {
                "You may read/write/edit bounded files only inside your isolated managed Git worktree."
            }
            ToolMode::Trusted => unreachable!("constructor rejects trusted child tools"),
        };
        let recursive_scope = if !stable_agent {
            "You cannot create or delegate to another Agent in this operation-scoped child."
                .to_owned()
        } else if allocation.depth < root.limits.max_depth {
            format!(
                "You may delegate bounded sub-tasks through the agent tool. Descendants share this root's limits and you cannot choose their provider/model/root/tool authority. Current depth {}/{}.",
                allocation.depth, root.limits.max_depth
            )
        } else {
            format!(
                "You are at the delegation depth limit {}/{} and cannot create child Agents.",
                allocation.depth, root.limits.max_depth
            )
        };
        options.system_prompt = format!(
            "{}

You are a bounded child Agent. Complete only the delegated task. Return a concise result for the parent Agent. Do not assume access to the parent transcript. {child_scope} {recursive_scope} You have no shell/Git/network management authority.",
            inner.settings.system_prompt
        );
        let remaining_micros = root.deadline_at.saturating_sub(unix_micros());
        if remaining_micros <= 0 {
            let detail = "delegation root deadline expired before child start";
            let _ = inner
                .store
                .fail_admitted_subagent(&resource_owner, &info.id, detail);
            return Err(Error::Limit("delegation root deadline is exhausted"));
        }
        options.request_timeout = inner
            .settings
            .request_timeout
            .min(Duration::from_micros(remaining_micros as u64));
        options.max_output_bytes = inner.settings.max_output_bytes;

        let started = if participant_policy_delegate {
            inner
                .child_actors
                .as_ref()
                .ok_or(Error::Denied(
                    "participant policy delegate requires the child Actor owner",
                ))
                .and_then(|actors| actors.start_participant_child(&info))
        } else {
            inner
                .store
                .mark_subagent_running(&resource_owner, &info.id)
                .map(|_| ())
        };
        if let Err(error) = started {
            let detail = error.to_string();
            let bounded = detail.chars().take(2048).collect::<String>();
            let _ = inner
                .store
                .fail_admitted_subagent(&resource_owner, &info.id, &bounded);
            return Err(error);
        }
        let setup = (|| -> Result<_> {
            let mut builder = if participant_policy_delegate {
                Agent::builder_for_explicit_selection(
                    resource_owner.clone(),
                    selected.clone(),
                    options,
                )
            } else {
                Agent::builder_from_selection(selected.clone(), options)
            };
            let mut job_runtime = None;
            let visible_subscribe = stable_agent && selected.supports_tools()?;
            if child_tool_mode != ToolMode::Off || visible_subscribe {
                let mut child_tools =
                    LocalToolOptions::new(child.binding.tool_root.clone(), child_tool_mode);
                // Preserve the Phase-42 exact filesystem child set. A stable
                // Agent additionally receives only the Agent-plane subscription
                // control, even when filesystem ToolMode is Off.
                child_tools.selected_tools = match child_tool_mode {
                    ToolMode::ReadOnly => vec!["read".into()],
                    ToolMode::Workspace => vec!["read".into(), "write".into(), "edit".into()],
                    ToolMode::Off => Vec::new(),
                    ToolMode::Trusted => unreachable!("child mode validated"),
                };
                let router = self.agent_jobs_router()?;
                if child_tool_mode != ToolMode::Off {
                    // Pin the managed checkout through actual worker exit, not just Turn exit.
                    child_tools.agent_jobs.replace(router.clone())?;
                }
                if visible_subscribe {
                    child_tools.events.replace(router.clone())?;
                    for name in [
                        aw_tools_adapter::events::EVENTS_PUBLISH,
                        aw_tools_adapter::events::EVENTS_SUBSCRIBE,
                    ] {
                        child_tools.selected_tools.push(name.into());
                    }
                }
                child_tools.execution_site = format!("subagent:{}", info.id);
                child_tools.concurrency = inner.child_tool_concurrency;
                child_tools.limits = inner.child_tool_limits;
                #[cfg(feature = "workspace")]
                if child_tool_mode != ToolMode::Off {
                    child_tools.private_state_dir = Some(inner.state_dir.clone());
                }
                let configured = aw_tools_adapter::configure_with_runtime(
                    builder,
                    ctx.actor.clone(),
                    &child_tools,
                )?;
                builder = configured.builder;
                job_runtime = configured.job_runtime;
            }
            let ceiling = builder.tool_policy_snapshot();
            let mut agent = builder.build()?;
            #[cfg(feature = "web")]
            if let Some(selected) = &placement {
                if let Some(process) = &selected.executor {
                    let executor = match &ctx.resource_domain {
                        Some(parent) => Arc::new(process.as_ref().clone().in_domain(parent.clone())),
                        None => process.clone(),
                    };
                    agent.set_session_executor(Some(executor));
                }
            }
            if let Some(scope) = execution_scope.as_ref() {
                agent.bind_execution_scope(scope.clone())?;
            }
            if stable_agent {
                // Wake authority is host-owned and does not require the model
                // provider to support ToolCalls. The private grant is scoped to
                // constructor continuations for this stable Agent.
                agent.permit_host_capability(
                    ctx.actor.clone(),
                    aw_tools_adapter::agent_jobs::CONSTRUCTOR_WAKE_CAPABILITY,
                    &ToolEffect::Control,
                )?;
            }
            if let Some(gate) = policy_gate {
                agent.register_host_tool(gate.clone())?;
                if participant_policy_delegate {
                    agent.permit_registered_host_tool(ctx.actor.clone(), gate.name)?;
                }
            }
            if stable_agent && allocation.depth < root.limits.max_depth {
                let descendant_service = self.for_child(
                    root.id.clone(),
                    allocation.id.clone(),
                    allocation.depth,
                    #[cfg(feature = "web")]
                    placement.map(|selected| selected.descendants),
                );
                agent.register_host_tool(descendant_service.agent_tool())?;
            }
            let (view, handle) =
                inner
                    .store
                    .activate(&resource_owner, &child.id, &child_branch.id)?;
            let journal = Arc::new(
                handle
                    .with_retry_policy(inner.scheduled_retry.clone())?
                    .with_delegation_budget(root.id.clone()),
            );
            agent.load_history(view.history, Some(journal.clone()))?;
            let execution =
                inner
                    .store
                    .agent_binding(&resource_owner, &child.id, &child_branch.id)?;
            agent.bind_execution_owner(execution.into_execution_binding()?)?;
            if harness_revision.is_some() {
                aw::agent_lifecycle::install_creation_harness(
                    &inner.store,
                    &resource_owner,
                    &selected,
                    harness_revision,
                    &ceiling,
                    &mut agent,
                )?;
            }
            if agent.harness_execution_pin() != pin.as_ref() {
                return Err(Error::Conflict(
                    "child placement harness changed during creation",
                ));
            }
            check_parent()?;
            Ok((agent, journal, job_runtime))
        })();
        let (agent, journal, job_runtime) = match setup {
            Ok(prepared) => prepared,
            Err(error) => {
                let detail = error.to_string();
                let bounded = detail.chars().take(2048).collect::<String>();
                let _ = inner.store.settle_subagent(
                    &resource_owner,
                    &info.id,
                    "failed",
                    Some(&bounded),
                );
                return Err(error);
            }
        };

        let actor_lease = if let Some(gate) = policy_gate {
            let attached = inner
                .child_actors
                .as_ref()
                .ok_or(Error::Denied(
                    "policy delegation requires the authenticated child Actor runtime",
                ))
                .and_then(|service| {
                    service.attach_delegated(crate::child_actors::DelegatedAttachRequest {
                        durable: &info,
                        agent: &agent,
                        selected: &selected,
                        task: &task,
                        next_turn: agent.next_turn_id(),
                        gate_name: gate.name,
                        gate_effect: kernel_effect(&gate.effect),
                    })
                });
            match attached {
                Ok(lease) => Some(lease),
                Err(error) => {
                    let bounded: String = error.to_string().chars().take(2048).collect();
                    let _ = inner.store.settle_subagent(
                        &resource_owner,
                        &info.id,
                        "failed",
                        Some(&bounded),
                    );
                    return Err(error);
                }
            }
        } else {
            None
        };
        Ok(Prepared {
            info,
            resource_owner,
            agent,
            journal,
            selection: selected,
            task,
            actor_lease,
            execution_lease,
            job_runtime,
            _slot: slot,
        })
    }

    fn initial_turn_output(mut text: String, answer: &str, truncated: bool) -> ToolOutput {
        let mut end = answer.len().min(MAX_TOOL_ANSWER_BYTES);
        while !answer.is_char_boundary(end) {
            end -= 1;
        }
        if end != 0 {
            text.push('\n');
            text.push_str(&answer[..end]);
        }
        if truncated || end < answer.len() {
            text.push_str("\n[answer truncated]");
        }
        ToolOutput::text(text)
    }

    fn replay_agent_constructor(
        &self,
        ctx: &ToolContext,
        args: &AgentSpawnArgs,
        fingerprint: &str,
    ) -> Result<Option<ToolOutput>> {
        let scope = ctx.scope.as_ref().ok_or(Error::Denied(
            "Agent constructor replay requires durable parent scope",
        ))?;
        let Some((relation, stored_fingerprint)) = self.inner.store.agent_constructor_replay(
            &ctx.actor,
            &scope.session_id,
            &scope.branch_id,
            ctx.turn_id,
            &ctx.call_id,
        )?
        else {
            return Ok(None);
        };
        if stored_fingerprint != fingerprint {
            return Err(Error::Denied(
                "Agent constructor call identity was reused with changed semantics",
            ));
        }
        let store = &self.inner.store;
        let (binding, initial) = match store.agent_constructor_child(&ctx.actor, &relation.id) {
            Ok(child) => child,
            Err(Error::Denied(_)) => return Ok(Some(ToolOutput::text("prior_invocation"))),
            Err(error) => return Err(error),
        };
        let canonical = binding.canonical_ref();
        let snapshot = store.agent_get(&ctx.actor, &canonical)?;
        let revision = snapshot.rev;
        let interrupted = relation.state == "interrupted";
        let state = match snapshot.lifecycle {
            aw_store::AgentLifecycle::Closed => "closed",
            aw_store::AgentLifecycle::Closing => "closing",
            aw_store::AgentLifecycle::Open if interrupted => "blocked",
            aw_store::AgentLifecycle::Open => {
                if relation.state != "running" {
                    return Err(Error::Conflict(
                        "Agent constructor has no running delegation",
                    ));
                }
                let activity = store.agent_branch_activity(
                    &ctx.actor,
                    &binding.session_id,
                    &binding.branch_id,
                )?;
                if activity.has_active_run {
                    "running"
                } else if store.idle_agent_needs_reconciliation(
                    &ctx.actor,
                    &binding.session_id,
                    &binding.branch_id,
                )? {
                    "blocked"
                } else if activity.next_turn == 1 {
                    "waiting"
                } else {
                    "idle"
                }
            }
        };
        let mut receipt = format!("{canonical} agent {state} rev={revision}");
        if interrupted {
            receipt.push_str(" delegation=interrupted inspect=original_turn_and_inputs no_replay");
        }
        let status = || Some(ToolOutput::text(format!("{receipt} unchanged")));
        if args.background
            || snapshot.lifecycle == aw_store::AgentLifecycle::Closed
            || (!interrupted && snapshot.lifecycle == aw_store::AgentLifecycle::Closing)
        {
            return Ok(status());
        }
        let Some(fact) = initial.filter(|fact| {
            let input = &fact.admission;
            fact.state == aw_store::InputAdmissionState::Settled
                && input.payload_sha256 == relation.task_sha256
                && input.request_id
                    == aw::actor_owner::Service::bound_text_request_id(
                        &binding.session_id,
                        &binding.branch_id,
                        input.turn_id,
                        &args.task,
                    )
        }) else {
            return Ok(status());
        };
        let id = fact.admission.turn_id;
        let parent = ctx.execution_owner.as_ref().ok_or(Error::Denied(
            "constructor replay requires a bound parent Agent",
        ))?;
        // A later continuation may have settled (or been interrupted) too.
        // Only the original budgeted Input can answer this constructor.
        let reference = format!("{canonical}/t:{id}");
        let retained = if interrupted {
            let held = match store.inspect_interrupted_subagent(&ctx.actor, &relation.id) {
                Ok(held) => held,
                Err(Error::Denied(_)) => return Ok(Some(ToolOutput::text("prior_invocation"))),
                Err(error) => return Err(error),
            };
            if held.unsettled_attempts.iter().any(|(turn, _)| *turn == id) {
                return Ok(status());
            }
            held.last_turn
                .filter(|turn| turn.execution_ref == reference)
        } else {
            None
        };
        let observed = match retained {
            Some(turn) => Some(turn),
            None => store.agent_turn_get(&ctx.actor, parent.canonical_ref(), &reference)?,
        };
        let Some(turn) = observed else {
            return Ok(status());
        };
        let Some(result) = turn.result else {
            return Ok(status());
        };
        if interrupted {
            if turn.status != aw_store::TurnStatus::Completed
                || turn.provider_dispatch_unknown
                || result.needs_reconciliation
            {
                return Ok(status());
            }
            match turn.attachment {
                aw_store::TurnAttachment::Conflict => receipt.push_str(" attachment=conflict"),
                aw_store::TurnAttachment::Pending => receipt.push_str(" attachment=pending"),
                aw_store::TurnAttachment::Attached => {}
            }
        }
        let outcome = match turn.status {
            aw_store::TurnStatus::Completed => "ok",
            aw_store::TurnStatus::Cancelled => "cancelled",
            aw_store::TurnStatus::Failed => "fail",
            aw_store::TurnStatus::Running
            | aw_store::TurnStatus::Incomplete
            | aw_store::TurnStatus::Interrupted => "unknown",
        };
        Ok(Some(Self::initial_turn_output(
            format!("{receipt} turn=t:{id} outcome={outcome} unchanged"),
            &result.answer,
            result.answer_truncated,
        )))
    }

    fn attach_stable_agent_runtime(&self, prepared: &Prepared) -> Result<StableAgentRuntime> {
        if prepared.actor_lease.is_some() {
            return Err(Error::Conflict(
                "stable Agent must not share the legacy one-shot child Actor owner",
            ));
        }
        let binding = prepared.agent.execution_binding().ok_or(Error::Storage(
            "stable Agent is missing its immutable Session-derived identity",
        ))?;
        if binding.session_id() != prepared.info.child_session_id {
            return Err(Error::Denied(
                "stable Agent relation and execution identity differ",
            ));
        }
        let owner = aw::actor_owner::Service::attach_for_agent(
            self.inner.store.clone(),
            binding.session_id(),
            binding.branch_id(),
            &prepared.agent,
        )?
        .with_worker_journal(prepared.journal.clone())?;
        let router = self.agent_jobs_router()?.clone();
        let (wake_handle, receiver, control) = live_agent_channel();
        let receiver = LiveAgentSignals::for_delegation(
            receiver,
            router.clone(),
            &prepared.agent,
            &prepared.info,
        )?;
        let wake: Arc<dyn aw::agent_jobs::LiveAgentWake> = Arc::new(wake_handle);
        let canonical_ref = binding.canonical_ref().to_owned();
        router.register_live_owner_with_jobs(
            &canonical_ref,
            owner.clone(),
            Some(wake),
            prepared.agent.tool_binding_authority(),
            prepared.job_runtime.as_ref(),
        )?;
        Ok(StableAgentRuntime {
            router,
            canonical_ref,
            owner,
            receiver,
            control,
        })
    }

    async fn deliver_stable_agent_events(router: &aw::agent_jobs::Router, canonical_ref: &str) {
        let _ = aw_tools_adapter::agent_jobs::AgentJobRouter::deliver_source_events(
            router,
            canonical_ref,
        )
        .await;
    }

    async fn run_stable_claimed_turn(
        prepared: &mut Prepared,
        owner: &aw::actor_owner::Service,
        cancellation: CancellationToken,
    ) -> Result<aw_agent_core::Turn> {
        owner
            .run_once_selected_with_cancel(
                &mut prepared.agent,
                &prepared.selection,
                cancellation,
                |_| Ok(()),
            )
            .await?
            .ok_or(Error::Conflict(
                "accepted stable Agent Input produced no claimed Turn",
            ))
    }

    fn finish_scoped_initial_turn(prepared: &mut Prepared, result: &Result<aw_agent_core::Turn>) {
        if let Some(scope) = prepared.agent.execution_scope().cloned() {
            let unresolved = match result {
                Ok(turn) => turn.needs_reconciliation,
                Err(Error::Cancelled) => false,
                Err(_) => true,
            };
            if unresolved {
                scope.mark_unresolved();
            }
            prepared.agent.clear_execution_scope();
        }
        prepared.execution_lease.take();
    }

    /// Both constructor modes hand off to the same original mailbox.
    fn drive_stable_agent(
        inner: &Arc<Inner>,
        prepared: &mut Prepared,
        runtime_state: &mut StableAgentRuntime,
        runtime: &tokio::runtime::Runtime,
    ) {
        loop {
            match runtime_state.receiver.claim(
                &runtime_state.control,
                &runtime_state.owner,
                &prepared.agent,
                &prepared.selection,
            ) {
                Ok(Some(permit)) => {
                    let cancellation = CancellationToken::new();
                    let active = runtime_state.control.begin_turn(cancellation.clone());
                    let result = match &active {
                        Ok(_) => runtime.block_on(permit.run(Self::run_stable_claimed_turn(
                            prepared,
                            &runtime_state.owner,
                            cancellation,
                        ))),
                        Err(_) => Err(Error::Conflict("cannot arm claimed child Turn")),
                    };
                    runtime_state.receiver.settled(&result);
                    drop(active);
                    runtime.block_on(Self::deliver_stable_agent_events(
                        runtime_state.router.as_ref(),
                        &runtime_state.canonical_ref,
                    ));
                }
                Ok(None) => {
                    let closed = runtime.block_on(Self::close_stable_agent(
                        inner,
                        prepared,
                        runtime_state,
                        "Agent closed by jobs_cancel",
                    ));
                    runtime.block_on(Self::deliver_stable_agent_events(
                        runtime_state.router.as_ref(),
                        &runtime_state.canonical_ref,
                    ));
                    if closed.is_ok() {
                        break;
                    }
                    runtime_state.control.finish_close_attempt();
                }
                Err(_) => {
                    Self::fail_stable_worker_creation(
                        inner,
                        prepared,
                        runtime_state,
                        "stable Agent wake channel disconnected",
                    );
                    break;
                }
            }
        }
    }

    async fn close_stable_agent(
        inner: &Arc<Inner>,
        prepared: &Prepared,
        runtime: &StableAgentRuntime,
        reason: &str,
    ) -> Result<()> {
        runtime.control.request_close()?;
        let (_, session, branch, _, epoch) = runtime.owner.bound_peer_scope();
        let pending = runtime.owner.retire_pending_inputs_for_close();
        if let Some(job_runtime) = &prepared.job_runtime {
            job_runtime
                .close_owner(Some(&aw_agent_core::InvocationScope {
                    session_id: session.to_owned(),
                    branch_id: branch.to_owned(),
                }))
                .await?;
        }
        pending?;
        runtime.owner.wait_turn_quiescent().await?;
        inner.store.settle_agent_job_at_epoch(
            &prepared.resource_owner,
            &prepared.info.id,
            branch,
            epoch,
            "cancelled",
            Some(reason),
        )?;
        runtime
            .router
            .clear_live_owner_if(&runtime.canonical_ref, &runtime.owner)?;
        Ok(())
    }

    fn fail_stable_worker_creation(
        inner: &Arc<Inner>,
        prepared: &Prepared,
        runtime: &StableAgentRuntime,
        detail: &str,
    ) {
        let bounded = detail.chars().take(2048).collect::<String>();
        let (_, _, branch, _, epoch) = runtime.owner.bound_peer_scope();
        let _ = inner.store.settle_agent_job_at_epoch(
            &prepared.resource_owner,
            &prepared.info.id,
            branch,
            epoch,
            "failed",
            Some(&bounded),
        );
        let _ = runtime
            .router
            .clear_live_owner_if(&runtime.canonical_ref, &runtime.owner);
    }

    fn spawn_stable_idle_worker(
        inner: Arc<Inner>,
        mut prepared: Prepared,
        mut runtime_state: StableAgentRuntime,
    ) -> Result<()> {
        let name = format!(
            "aw-agent-{}",
            prepared.info.id.chars().rev().take(8).collect::<String>()
        );
        let spawn = thread::Builder::new().name(name).spawn(move || {
            let runtime =
                match aw::agent_lifecycle::build_agent_runtime(prepared.needs_progress(&inner)) {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        Self::fail_stable_worker_creation(
                            &inner,
                            &prepared,
                            &runtime_state,
                            &format!("cannot start stable Agent runtime: {error}"),
                        );
                        return;
                    }
                };

            Self::drive_stable_agent(&inner, &mut prepared, &mut runtime_state, &runtime);
        });
        spawn.map(|_| ()).map_err(Error::Io)
    }

    fn spawn_stable_background_worker(
        inner: Arc<Inner>,
        mut prepared: Prepared,
        mut runtime_state: StableAgentRuntime,
    ) -> Result<()> {
        let (ready_tx, ready_rx) = mpsc::sync_channel::<std::result::Result<(), String>>(1);
        let name = format!(
            "aw-agent-{}",
            prepared.info.id.chars().rev().take(8).collect::<String>()
        );
        let cleanup_inner = inner.clone();
        let cleanup_actor = prepared.resource_owner.clone();
        let cleanup_id = prepared.info.id.clone();
        let cleanup_router = runtime_state.router.clone();
        let cleanup_ref = runtime_state.canonical_ref.clone();
        let cleanup_owner = runtime_state.owner.clone();
        let (_principal, _session, cleanup_branch, _site, _epoch) =
            runtime_state.owner.bound_peer_scope();
        let cleanup_branch = cleanup_branch.to_owned();
        let spawn = thread::Builder::new().name(name).spawn(move || {
            let runtime =
                match aw::agent_lifecycle::build_agent_runtime(prepared.needs_progress(&inner)) {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let detail = format!("cannot start stable Agent runtime: {error}");
                        let _ = ready_tx.send(Err(detail.clone()));
                        Self::fail_stable_worker_creation(
                            &inner,
                            &prepared,
                            &runtime_state,
                            &detail,
                        );
                        return;
                    }
                };
            if let Err(error) = runtime_state.owner.submit_bound_text_from(
                &prepared.agent,
                &prepared.task,
                aw_agent_core::input_history::Source::new(
                    aw_agent_core::input_history::Origin::Agent,
                ),
            ) {
                let detail = format!("cannot admit stable Agent initial Turn: {error}");
                let _ = ready_tx.send(Err(detail.clone()));
                Self::fail_stable_worker_creation(&inner, &prepared, &runtime_state, &detail);
                return;
            }
            let first_cancel = prepared
                .agent
                .execution_scope()
                .map(|scope| scope.cancellation())
                .unwrap_or_default();
            let _active = match runtime_state.control.begin_turn(first_cancel.clone()) {
                Ok(active) => active,
                Err(error) => {
                    let detail = format!("cannot arm stable Agent cancellation: {error}");
                    let _ = ready_tx.send(Err(detail.clone()));
                    Self::fail_stable_worker_creation(&inner, &prepared, &runtime_state, &detail);
                    return;
                }
            };
            // The handoff caller cannot return before this exact durable Input
            // admission and cancellation owner exist. Paid inference may begin
            // only afterwards.
            if ready_tx.send(Ok(())).is_err() {
                Self::fail_stable_worker_creation(
                    &inner,
                    &prepared,
                    &runtime_state,
                    "stable Agent constructor disappeared before handoff",
                );
                return;
            }
            let first = runtime.block_on(Self::run_stable_claimed_turn(
                &mut prepared,
                &runtime_state.owner,
                first_cancel,
            ));
            runtime_state.receiver.settled(&first);
            drop(_active);
            Self::finish_scoped_initial_turn(&mut prepared, &first);
            runtime.block_on(Self::deliver_stable_agent_events(
                runtime_state.router.as_ref(),
                &runtime_state.canonical_ref,
            ));

            Self::drive_stable_agent(&inner, &mut prepared, &mut runtime_state, &runtime);
        });
        if let Err(error) = spawn {
            let detail = format!("cannot spawn stable Agent worker: {error}");
            let bounded = detail.chars().take(2048).collect::<String>();
            let _ = cleanup_inner.store.settle_agent_job_at_epoch(
                &cleanup_actor,
                &cleanup_id,
                &cleanup_branch,
                cleanup_owner.bound_peer_scope().4,
                "failed",
                Some(&bounded),
            );
            let _ = cleanup_router.clear_live_owner_if(&cleanup_ref, &cleanup_owner);
            return Err(Error::Io(error));
        }
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(()),
            Ok(Err(detail)) => Err(Error::StorageDetail(detail)),
            Err(_) => Err(Error::Storage(
                "stable Agent worker ended before first-Turn admission",
            )),
        }
    }
}

impl Tool for AgentConstructor {
    fn spec(&self) -> ToolSpec {
        let mut spec = ToolSpec {
            name: "agent".into(),
            description: "Create one long-lived bounded Agent with an initial Turn. Optional from forks the exact committed history of a visible Agent or settled Turn; mutable runtime/Sandbox state is never inherited. The Agent remains addressable after that Turn and continues only through jobs_send. background changes only response disposition; it never creates a second Agent.".into(),
            parameters: json!({
                "type":"object",
                "properties":{
                    "task":{"type":"string","minLength":1,"maxLength":aw::config::MAX_PROMPT_BYTES},
                    "title":{"type":["string","null"],"minLength":1,"maxLength":160},
                    "background":{"type":["boolean","null"]},
                    "from":{"type":["string","null"],"minLength":1,"maxLength":512}
                },
                "required":["task"],
                "additionalProperties":false
            }),
            effect: ToolEffect::Process,
        };
        #[cfg(feature = "web")]
        {
            let labels: Vec<_> = self.service.placement_labels().collect();
            if !labels.is_empty() {
                spec.parameters["properties"]["placement"] = json!({
                    "type":"string", "enum":labels,
                    "description":"Optional child placement. Omit to use the host default."
                });
            }
        }
        if self.service.permits_harness_selection() {
            spec.parameters["properties"]["harness_revision"] = json!({
                "type":["string","null"], "minLength":1, "maxLength":128, "pattern":"^[A-Za-z0-9._:-]+$",
                "description":"Exact authorized harness revision to install before the first Turn."
            });
        }
        spec
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        self.service.validate_agent_args(arguments).map(|_| ())
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            let args = self.service.validate_agent_args(arguments)?;
            let fingerprint = self.service.agent_constructor_fingerprint(&ctx, &args)?;
            if let Some(replay) =
                self.service
                    .replay_agent_constructor(&ctx, &args, &fingerprint)?
            {
                return Ok(replay);
            }

            // A fresh child needs its original live owner before allocation or Git work.
            if !self
                .service
                .agent_jobs_router()?
                .matches_owner(&self.service.inner.store, &ctx.actor)
            {
                return Err(Error::Denied(
                    "child router belongs to another Store or Actor",
                ));
            }
            self.service.exact_selection(&ctx)?;
            let canonical_from = args
                .from
                .as_deref()
                .map(|reference| self.service.resolve_agent_history_from(&ctx, reference))
                .transpose()?;
            let background = args.background;
            let role = ChildRole::Agent {
                mode: if background {
                    SubagentMode::Background
                } else {
                    SubagentMode::Foreground
                },
                fingerprint: &fingerprint,
                #[cfg(feature = "web")]
                placement: args.placement.as_deref(),
                selection: aw_store::DelegatedAgentSelection {
                    history_from: canonical_from.as_deref(),
                    harness_revision: args.harness_revision.as_ref(),
                },
            };
            let mut prepared = self
                .service
                .prepare(&ctx, args.task, args.title, role)
                .await?;
            let mut runtime_state = match self.service.attach_stable_agent_runtime(&prepared) {
                Ok(runtime) => runtime,
                Err(error) => {
                    let detail = error.to_string();
                    let bounded = detail.chars().take(2048).collect::<String>();
                    let _ = self.service.inner.store.settle_subagent(
                        &prepared.resource_owner,
                        &prepared.info.id,
                        "failed",
                        Some(&bounded),
                    );
                    return Err(error);
                }
            };
            let canonical = runtime_state.canonical_ref.clone();
            let binding = prepared
                .agent
                .execution_binding()
                .ok_or(Error::Storage("stable Agent lost execution identity"))?
                .clone();

            if background {
                Service::spawn_stable_background_worker(
                    self.service.inner.clone(),
                    prepared,
                    runtime_state,
                )?;
                let revision = self.service.inner.store.agent_public_revision(
                    &ctx.actor,
                    binding.session_id(),
                    binding.branch_id(),
                )?;
                return Ok(ToolOutput::text(format!(
                    "{canonical} agent input=submitted rev={revision}"
                )));
            }

            if let Err(error) = runtime_state.owner.submit_bound_text_from(
                &prepared.agent,
                &prepared.task,
                aw_agent_core::input_history::Source::new(
                    aw_agent_core::input_history::Origin::Agent,
                ),
            ) {
                Service::fail_stable_worker_creation(
                    &self.service.inner,
                    &prepared,
                    &runtime_state,
                    &format!("stable Agent initial admission failed: {error}"),
                );
                return Err(error);
            }

            let first = {
                let cancellation = ctx.cancellation.clone();
                let _active = runtime_state.control.begin_turn(cancellation.clone())?;
                let result = aw_tools_adapter::wait::Wait::ChildTurn
                    .during(
                        &ctx,
                        Service::run_stable_claimed_turn(
                            &mut prepared,
                            &runtime_state.owner,
                            cancellation,
                        ),
                    )
                    .await;
                runtime_state.receiver.settled(&result);
                result
            };
            Service::finish_scoped_initial_turn(&mut prepared, &first);
            Service::deliver_stable_agent_events(
                runtime_state.router.as_ref(),
                &runtime_state.canonical_ref,
            )
            .await;
            let revision = self.service.inner.store.agent_public_revision(
                &ctx.actor,
                binding.session_id(),
                binding.branch_id(),
            )?;

            let response = match first {
                Ok(turn) => {
                    let state = if turn.needs_reconciliation {
                        "blocked"
                    } else {
                        "idle"
                    };
                    let outcome = match turn.outcome {
                        aw::conversation::Outcome::Completed => "ok",
                        aw::conversation::Outcome::Cancelled => "cancelled",
                        aw::conversation::Outcome::Incomplete => "unknown",
                        aw::conversation::Outcome::Failed => "fail",
                    };
                    Service::initial_turn_output(
                        format!(
                            "{canonical} agent {state} rev={revision} turn=t:{} outcome={outcome}",
                            turn.id
                        ),
                        &turn.answer,
                        false,
                    )
                }
                Err(error) => ToolOutput::error(format!(
                    "{canonical} agent blocked rev={revision} initial_turn_error={error}"
                )),
            };

            Service::spawn_stable_idle_worker(self.service.inner.clone(), prepared, runtime_state)?;
            Ok(response)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw::config;
    use aw_agent_core::{
        AccountDescriptor, AgentExecutionBinding, DeltaSink, InvocationScope,
        JournalEntry, ModelCall, ModelIntent, ModelOutput, Outcome, PrincipalId, Provider,
        RequestSupport, ToolCall, ToolContext, ToolEffect, ToolRecord, ToolStatus, Turn,
        TurnJournal, TurnStart, Usage,
    };
    use aw_agent_core::{Message, ModelFuture, ModelReply, Role};
    #[cfg(feature = "workspace")]
    use std::process::Command;
    use std::{
        path::PathBuf,
        sync::{
            atomic::{AtomicBool, AtomicUsize, Ordering},
            Mutex,
        },
        time::Duration,
    };

    async fn execute_agent_fixture(
        service: &Service,
        mut ctx: ToolContext,
        arguments: &Value,
    ) -> Result<ToolOutput> {
        if service.agent_jobs_router().is_err() {
            service.bind_agent_jobs_router(Arc::new(aw::agent_jobs::Router::new(
                service.inner.store.clone(),
                ctx.actor.clone(),
                LocalToolLimits::default().jobs.max_retained_jobs,
            )?))?;
        }
        if ctx.execution_owner.is_none() {
            let scope = ctx.scope.as_ref().ok_or(Error::Denied(
                "Agent fixture requires a durable parent scope",
            ))?;
            ctx.execution_owner = Some(
                service
                    .inner
                    .store
                    .agent_binding(&ctx.actor, &scope.session_id, &scope.branch_id)?
                    .into_execution_binding()?,
            );
        }
        service.agent_tool().execute(ctx, arguments).await
    }

    #[derive(Clone, Copy, Debug)]
    enum ModelFirstWorkflow {
        Read,
        Graph,
        BashHandoff,
    }

    impl ModelFirstWorkflow {
        fn label(self) -> &'static str {
            match self {
                Self::Read => "read",
                Self::Graph => "graph3",
                Self::BashHandoff => "bash_handoff_jobs",
            }
        }
    }

    struct ModelFirstProvider {
        workflow: ModelFirstWorkflow,
        calls: Arc<AtomicUsize>,
        first_tool: Arc<Mutex<Option<String>>>,
        job_ref: Arc<Mutex<Option<String>>>,
    }

    impl ModelFirstProvider {
        fn tool_reply(call_id: &str, name: &str, arguments: Value) -> ModelReply {
            ModelReply::calls(vec![ToolCall {
                id: call_id.into(),
                name: name.into(),
                arguments,
            }], Usage { input_tokens: Some(8), output_tokens: Some(4) }).unwrap()
        }

        fn final_reply(sink: &mut DeltaSink<'_>, answer: &str) -> Result<ModelReply> {
            sink(answer)?;
            Ok(ModelReply::answer(Usage { input_tokens: Some(8), output_tokens: Some(4) }))
        }

        fn last_tool_content(messages: &[Message]) -> Result<&str> {
            messages
                .iter()
                .rev()
                .find(|message| message.role == Role::Tool)
                .map(|message| message.content.as_str())
                .ok_or(Error::Protocol(
                    "model-first fixture expected factual tool result",
                ))
        }

        fn capture_job_ref(&self, messages: &[Message]) -> Result<String> {
            let content = Self::last_tool_content(messages)?;
            let reference = content
                .split_whitespace()
                .next()
                .filter(|reference| {
                    reference.starts_with("j:")
                        || (reference.starts_with("/d:") && reference.contains("/j:"))
                })
                .ok_or(Error::Protocol(
                    "Bash handoff did not return compact/canonical Job ref",
                ))?
                .to_owned();
            *self.job_ref.lock().unwrap() = Some(reference.clone());
            Ok(reference)
        }
    }

    impl Provider for ModelFirstProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            let tools = call.request().tools();
            Box::pin(async move {
                let round = self.calls.fetch_add(1, Ordering::SeqCst);
                let names = tools
                    .iter()
                    .map(|tool| tool.name.as_str())
                    .collect::<std::collections::BTreeSet<_>>();
                for removed in [
                    "job_start",
                    "job_restart",
                    "subagent",
                    "team",
                    "plan",
                    "review_release",
                ] {
                    assert!(
                        !names.contains(removed),
                        "removed route leaked into provider catalog: {removed}"
                    );
                }
                let reply = match (self.workflow, round) {
                    (ModelFirstWorkflow::Read, 0) => {
                        assert!(names.contains("read"));
                        *self.first_tool.lock().unwrap() = Some("read".into());
                        Self::tool_reply(
                            "mf-read",
                            "read",
                            json!({"path":"read.txt","numbered":false}),
                        )
                    }
                    (ModelFirstWorkflow::Read, 1) => {
                        return Self::final_reply(&mut |s| out.text(s), "read workflow complete")
                    }
                    (ModelFirstWorkflow::Graph, 0) => {
                        assert!(names.contains("batch"));
                        *self.first_tool.lock().unwrap() = Some("batch".into());
                        Self::tool_reply(
                            "mf-graph",
                            "batch",
                            json!({"ops":[
                                ["read",{"path":"a.txt","numbered":false},"*"],
                                ["read",{"path":"b.txt","numbered":false},"*"],
                                ["read",{"path":"c.txt","numbered":false},"*"]
                            ]}),
                        )
                    }
                    (ModelFirstWorkflow::Graph, 1) => {
                        return Self::final_reply(&mut |s| out.text(s), "graph workflow complete")
                    }
                    (ModelFirstWorkflow::BashHandoff, 0) => {
                        assert!(names.contains("bash"));
                        *self.first_tool.lock().unwrap() = Some("bash".into());
                        Self::tool_reply(
                            "mf-bash",
                            "bash",
                            json!({"command":"printf 0123456789","background":true}),
                        )
                    }
                    (ModelFirstWorkflow::BashHandoff, 1) => {
                        assert!(names.contains("jobs_get"));
                        let reference = self.capture_job_ref(messages)?;
                        Self::tool_reply(
                            "mf-jobs-get",
                            "jobs_get",
                            json!({"ref":reference,"wait_ms":3000}),
                        )
                    }
                    (ModelFirstWorkflow::BashHandoff, 2) => {
                        assert!(names.contains("jobs_read"));
                        let reference = self
                            .job_ref
                            .lock()
                            .unwrap()
                            .clone()
                            .ok_or(Error::Protocol("model-first fixture lost Job ref"))?;
                        Self::tool_reply(
                            "mf-jobs-read",
                            "jobs_read",
                            json!({
                                "ref":reference,"view":"stdout","offset":0,"limit":4,"encoding":"text"
                            }),
                        )
                    }
                    (ModelFirstWorkflow::BashHandoff, 3) => {
                        assert!(names.contains("jobs_ack"));
                        let content = Self::last_tool_content(messages)?;
                        assert!(content.contains("0123"), "{content}");
                        let offset = content
                            .split_whitespace()
                            .find_map(|part| part.strip_prefix("offset="))
                            .and_then(|value| value.parse::<u64>().ok())
                            .ok_or(Error::Protocol(
                                "jobs_read did not expose continuation offset",
                            ))?;
                        assert_eq!(offset, 4);
                        let reference = self
                            .job_ref
                            .lock()
                            .unwrap()
                            .clone()
                            .ok_or(Error::Protocol("model-first fixture lost Job ref"))?;
                        Self::tool_reply(
                            "mf-jobs-ack",
                            "jobs_ack",
                            json!({"ref":reference,"view":"stdout","offset":offset}),
                        )
                    }
                    (ModelFirstWorkflow::BashHandoff, 4) => {
                        return Self::final_reply(
                            &mut |s| out.text(s),
                            "bash handoff workflow complete",
                        )
                    }
                    _ => return Err(Error::Protocol("unexpected model-first provider round")),
                };
                Ok(reply)
            })
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn model_first_local_workflows_measure_first_valid_call_rounds_and_result_bytes() {
        let bash = std::env::var_os("AW_BASH")
            .map(PathBuf::from)
            .expect("model-first Bash workflow requires pinned AW_BASH");
        let mut first_valid = 0usize;
        let workflows = [
            (ModelFirstWorkflow::Read, "read", 2usize, vec!["read"]),
            (ModelFirstWorkflow::Graph, "batch", 2usize, vec!["batch"]),
            (
                ModelFirstWorkflow::BashHandoff,
                "bash",
                5usize,
                vec!["bash", "jobs_get", "jobs_read", "jobs_ack"],
            ),
        ];

        let workflow_count = workflows.len();
        for (workflow, expected_first, expected_rounds, expected_tools) in workflows {
            let root = std::env::temp_dir().join(format!(
                "aw-model-first-{}-{}-{}",
                workflow.label(),
                std::process::id(),
                unix_micros()
            ));
            std::fs::create_dir_all(&root).unwrap();
            std::fs::write(root.join("read.txt"), "read-value\n").unwrap();
            std::fs::write(root.join("a.txt"), "a\n").unwrap();
            std::fs::write(root.join("b.txt"), "b\n").unwrap();
            std::fs::write(root.join("c.txt"), "c\n").unwrap();

            let calls = Arc::new(AtomicUsize::new(0));
            let first_tool = Arc::new(Mutex::new(None));
            let provider = Arc::new(ModelFirstProvider {
                workflow,
                calls: calls.clone(),
                first_tool: first_tool.clone(),
                job_ref: Arc::new(Mutex::new(None)),
            });
            let actor = PrincipalId::new("local").unwrap();
            let builder = Agent::builder(
                provider,
                AgentOptions::new("fixture-account", "fixture-model"),
            );
            let mut options = LocalToolOptions::new(&root, ToolMode::Trusted);
            options.bash = Some(bash.clone());
            options.selected_tools = vec!["read".into(), "bash".into(), "batch".into()];
            let mut agent = aw_tools_adapter::configure(builder, actor.clone(), &options)
                .unwrap()
                .build()
                .unwrap();
            let store = SessionStore::in_memory().unwrap();
            let (session, branch) = store
                .create(
                    &actor,
                    &format!("model-first {}", workflow.label()),
                    aw_store::SessionBinding {
                        working_directory: root.clone(),
                        tool_root: root.clone(),
                        system_prompt: "model-first fixture".into(),
                        profile_hint: "fixture-account".into(),
                        model_hint: "fixture-model".into(),
                        destination_fingerprint: "0".repeat(64),
                    },
                )
                .unwrap();
            let (view, handle) = store.activate(&actor, &session.id, &branch.id).unwrap();
            agent
                .load_history(view.history, Some(Arc::new(handle)))
                .unwrap();
            let binding = store
                .agent_binding(&actor, &session.id, &branch.id)
                .unwrap();
            agent
                .bind_execution_owner(
                    AgentExecutionBinding::from_trusted_host(
                        format!(
                            "/d:{}/i:{}/p:{}/a:{}",
                            binding.domain_handle,
                            binding.identity_handle,
                            binding.project_handle,
                            binding.agent_handle,
                        ),
                        binding.session_id,
                        binding.branch_id,
                    )
                    .unwrap(),
                )
                .unwrap();
            let turn = tokio::time::timeout(
                Duration::from_secs(8),
                agent.prompt(
                    &format!("model-first workflow {}", workflow.label()),
                    std::future::pending::<()>(),
                    |_| Ok(()),
                ),
            )
            .await
            .expect("model-first workflow timed out")
            .unwrap();
            assert_eq!(
                turn.outcome,
                aw::conversation::Outcome::Completed,
                "workflow={} answer={} tools={:?}",
                workflow.label(),
                turn.answer,
                turn.tool_records
                    .iter()
                    .map(|record| (
                        record.call.name.as_str(),
                        record.status.clone(),
                        record.output.as_ref().map(|output| output.content.as_str())
                    ))
                    .collect::<Vec<_>>()
            );
            let actual_tools = turn
                .tool_records
                .iter()
                .map(|record| record.call.name.as_str())
                .collect::<Vec<_>>();
            assert_eq!(actual_tools, expected_tools);
            assert_eq!(calls.load(Ordering::SeqCst), expected_rounds);
            if first_tool.lock().unwrap().as_deref() == Some(expected_first) {
                first_valid += 1;
            }
            let result_bytes = turn
                .tool_records
                .iter()
                .filter_map(|record| record.output.as_ref())
                .map(|output| output.content.len())
                .sum::<usize>();
            println!(
                "model-first workflow={} first={} provider_rounds={} tool_calls={} result_bytes={} approx_result_tokens={}",
                workflow.label(),
                expected_first,
                expected_rounds,
                turn.tool_records.len(),
                result_bytes,
                result_bytes.div_ceil(4),
            );
            let _ = std::fs::remove_dir_all(root);
        }
        assert_eq!(first_valid, workflow_count);
        println!(
            "model-first first_valid_call_rate={}/{} deterministic_schema_valid=100%",
            first_valid, workflow_count
        );
    }

    struct ModelFirstAgentProvider {
        parent_calls: Arc<AtomicUsize>,
        child_calls: Arc<AtomicUsize>,
        first_tool: Arc<Mutex<Option<String>>>,
    }

    impl ModelFirstAgentProvider {
        fn is_child(messages: &[Message]) -> bool {
            messages.iter().any(|message| {
                message.role == Role::User && message.content == "model-first child task"
            })
        }
    }

    impl Provider for ModelFirstAgentProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            let tools = call.request().tools();
            Box::pin(async move {
                if Self::is_child(messages) {
                    self.child_calls.fetch_add(1, Ordering::SeqCst);
                    assert_eq!(
                        tools
                            .iter()
                            .map(|tool| tool.name.as_str())
                            .collect::<Vec<_>>(),
                        vec!["events_publish", "events_subscribe"],
                        "stable model-only child exposes only bounded Agent/Event controls"
                    );
                    out.text("model-first child answer")?;
                    return Ok(ModelReply::answer(Usage {
                        input_tokens: Some(6),
                        output_tokens: Some(4),
                    }));
                }

                let round = self.parent_calls.fetch_add(1, Ordering::SeqCst);
                let names = tools
                    .iter()
                    .map(|tool| tool.name.as_str())
                    .collect::<std::collections::BTreeSet<_>>();
                assert!(names.contains("agent"));
                for removed in ["subagent", "team", "plan", "review_release"] {
                    assert!(!names.contains(removed));
                }
                match round {
                    0 => {
                        *self.first_tool.lock().unwrap() = Some("agent".into());
                        ModelReply::calls(
                            vec![ToolCall {
                                id: "mf-agent".into(),
                                name: "agent".into(),
                                arguments: json!({
                                    "task":"model-first child task",
                                    "background":false
                                }),
                            }],
                            Usage {
                                input_tokens: Some(8),
                                output_tokens: Some(4),
                            },
                        )
                    }
                    1 => {
                        let result = messages
                            .iter()
                            .rev()
                            .find(|message| message.role == Role::Tool)
                            .ok_or(Error::Protocol(
                                "parent Agent workflow missing child result",
                            ))?;
                        assert!(result.content.contains("model-first child answer"));
                        out.text("parent Agent workflow complete")?;
                        Ok(ModelReply::answer(Usage {
                            input_tokens: Some(8),
                            output_tokens: Some(4),
                        }))
                    }
                    _ => Err(Error::Protocol("unexpected parent Agent workflow round")),
                }
            })
        }
    }

    #[tokio::test]
    async fn model_first_agent_constructor_measures_parent_and_child_rounds() {
        let actor = PrincipalId::new("local:model-first-agent").unwrap();
        let parent_calls = Arc::new(AtomicUsize::new(0));
        let child_calls = Arc::new(AtomicUsize::new(0));
        let first_tool = Arc::new(Mutex::new(None));
        let provider = Arc::new(ModelFirstAgentProvider {
            parent_calls: parent_calls.clone(),
            child_calls: child_calls.clone(),
            first_tool: first_tool.clone(),
        });
        let accounts = ProviderAccounts::new("local").unwrap();
        accounts
            .register(
                AccountDescriptor::personal(
                    "fixture-account",
                    actor.clone(),
                    "local",
                    ["fixture-model".into()],
                ),
                provider,
            )
            .unwrap();
        let selected = accounts
            .select(&actor, "fixture-account", "fixture-model")
            .unwrap();

        let store = SessionStore::in_memory().unwrap();
        let (parent, branch) = store
            .create(&actor, "model-first Agent parent", binding())
            .unwrap();
        let (view, handle) = store.activate(&actor, &parent.id, &branch.id).unwrap();
        let mut agent = Agent::builder_from_selection(
            selected,
            AgentOptions::new("fixture-account", "fixture-model"),
        )
        .build()
        .unwrap();
        agent
            .load_history(view.history, Some(Arc::new(handle)))
            .unwrap();
        let binding_info = store.agent_binding(&actor, &parent.id, &branch.id).unwrap();
        agent
            .bind_execution_owner(
                AgentExecutionBinding::from_trusted_host(
                    format!(
                        "/d:{}/i:{}/p:{}/a:{}",
                        binding_info.domain_handle,
                        binding_info.identity_handle,
                        binding_info.project_handle,
                        binding_info.agent_handle,
                    ),
                    binding_info.session_id,
                    binding_info.branch_id,
                )
                .unwrap(),
            )
            .unwrap();

        let service = Service::new(
            store.clone(),
            accounts,
            settings(),
            ServiceConfig::new(
                ToolMode::Off,
                BudgetConfig::default(),
                PathBuf::from("/tmp"),
                None,
            ),
        )
        .unwrap();
        let router = Arc::new(
            aw::agent_jobs::Router::new(
                store.clone(),
                actor.clone(),
                LocalToolLimits::default().jobs.max_retained_jobs,
            )
            .unwrap(),
        );
        service.bind_agent_jobs_router(router.clone()).unwrap();
        agent.register_host_tool(service.agent_tool()).unwrap();

        let turn = tokio::time::timeout(
            Duration::from_secs(8),
            agent.prompt(
                "model-first Agent workflow",
                std::future::pending::<()>(),
                |_| Ok(()),
            ),
        )
        .await
        .expect("model-first Agent workflow timed out")
        .unwrap();
        assert_eq!(turn.outcome, aw::conversation::Outcome::Completed);
        assert_eq!(turn.answer, "parent Agent workflow complete");
        assert_eq!(turn.tool_records.len(), 1);
        assert_eq!(turn.tool_records[0].call.name, "agent");
        assert_eq!(first_tool.lock().unwrap().as_deref(), Some("agent"));
        assert_eq!(parent_calls.load(Ordering::SeqCst), 2);
        assert_eq!(child_calls.load(Ordering::SeqCst), 1);
        let result_bytes = turn.tool_records[0]
            .output
            .as_ref()
            .map_or(0, |output| output.content.len());
        println!(
            "model-first workflow=agent first=agent parent_provider_rounds=2 child_provider_rounds=1 total_provider_rounds=3 tool_calls=1 result_bytes={} approx_result_tokens={}",
            result_bytes,
            result_bytes.div_ceil(4),
        );
        drop(router);
    }

    #[test]
    fn final_agent_constructor_schema_footprint_is_measured() {
        let actor = PrincipalId::new("local:schema-agent").unwrap();
        let accounts = ProviderAccounts::new("local").unwrap();
        struct ProviderFixture;
        impl Provider for ProviderFixture {
            fn invoke<'a>(
                &'a self,
                _: ModelCall<'a>,
                _: &'a mut ModelOutput<'_>,
            ) -> ModelFuture<'a> {
                Box::pin(async { Err(Error::Protocol("provider unused")) })
            }
        }
        accounts
            .register(
                AccountDescriptor::personal(
                    "fixture-account",
                    actor,
                    "local",
                    ["fixture-model".into()],
                ),
                Arc::new(ProviderFixture),
            )
            .unwrap();
        let service = Service::new(
            SessionStore::in_memory().unwrap(),
            accounts,
            settings(),
            ServiceConfig::new(
                ToolMode::Off,
                BudgetConfig::default(),
                PathBuf::from("/tmp"),
                None,
            ),
        )
        .unwrap();
        let constructor = service.agent_tool();
        let spec = constructor.spec();
        assert!(spec.parameters["properties"]
            .get("harness_revision")
            .is_none());
        assert!(constructor
            .validate(&json!({"task":"review","harness_revision":"private"}))
            .is_err());
        let bytes = serde_json::to_vec(&spec).unwrap().len();
        println!(
            "final-agent-schema tools=1 bytes={} approx_tokens={} name={}",
            bytes,
            bytes.div_ceil(4),
            spec.name
        );
        assert_eq!(spec.name, "agent");
        assert_eq!(spec.parameters["required"], json!(["task"]));
        assert!(spec.parameters["properties"].get("mode").is_none());
        assert!(spec.parameters["properties"].get("placement").is_none());
        assert!(constructor
            .validate(&json!({"task":"review","placement":"process"}))
            .is_err());
    }

    #[cfg(feature = "web")]
    #[test]
    fn child_worker_grants_do_not_reopen_the_owner() -> Result<()> {
        use crate::SessionExecution::{self, InProcess, Process};
        let owner = AgentExecutionBinding::from_trusted_host("/d:d/i:i/p:p/a:a", "parent", "main")?;
        let fixed = SessionExecution::children(&[Process])?.unwrap();
        assert!(fixed
            .select(&fixed.root, &owner, None, None)?
            .executor
            .is_some());
        assert!(fixed
            .select(&fixed.root, &owner, None, Some("process"))
            .is_err());
        let choices = SessionExecution::children(&[InProcess, Process])?.unwrap();
        assert!(choices
            .select(&choices.root, &owner, None, None)?
            .executor
            .is_none());
        let child = choices.select(&choices.root, &owner, None, Some("process"))?;
        assert!(child.executor.is_some());
        assert!(choices
            .select(&child.descendants, &owner, None, Some("in-process"))
            .is_err());
        assert!(choices
            .select(&child.descendants, &owner, None, None)?
            .executor
            .is_some());
        #[cfg(target_os = "linux")]
        {
            let grants =
                SessionExecution::children(&[SessionExecution::SandboxedProcess, Process])?
                    .unwrap();
            let plain = grants.select(&grants.root, &owner, None, Some("process"))?;
            let default = grants.select(&plain.descendants, &owner, None, None)?;
            assert_eq!(
                default.descendants.session_worker().unwrap().profile(),
                Some(&aw_host::execution::SandboxProfile::Compute)
            );
            let locked = grants.select(&grants.root, &owner, None, Some("sandboxed-process"))?;
            assert!(grants
                .select(&locked.descendants, &owner, None, Some("process"))
                .is_err());
            assert_eq!(
                locked.descendants.session_worker().unwrap().profile(),
                Some(&aw_host::execution::SandboxProfile::Compute)
            );
        }
        Ok(())
    }

    #[test]
    fn remote_dotlink_projection_keeps_only_finite_job_refs_and_exact_fs_arguments() {
        let canonical_job = "/d:local/i:owner/p:repo/a:0/j:job-1";
        let canonical_node = "/d:local/i:owner/p:repo/a:0/j:job-1/n:3";
        assert_eq!(
            PolicyOperationRouter::remote_wire_ref(canonical_job).unwrap(),
            "j:job-1"
        );
        assert_eq!(
            PolicyOperationRouter::remote_wire_ref(canonical_node).unwrap(),
            "j:job-1/n:3"
        );
        let projected = PolicyOperationRouter::remote_arguments(
            OperationId::JobsRead,
            canonical_node,
            &json!({"ref":".","view":"stdout","offset":0,"limit":128}),
        )
        .unwrap();
        assert_eq!(projected["ref"], "j:job-1/n:3");
        let fs = json!({"path":"src/lib.rs","line":1,"lines":10,"numbered":false});
        assert_eq!(
            PolicyOperationRouter::remote_arguments(
                OperationId::Fs(FsTool::Read),
                "/d:local/i:owner/p:repo/a:0/t:1",
                &fs,
            )
            .unwrap(),
            fs
        );
    }

    struct WholeGraphDelegateProvider {
        parent_calls: Arc<AtomicUsize>,
        delegate_calls: Arc<AtomicUsize>,
    }

    impl Provider for WholeGraphDelegateProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            let model = call.request().model();
            let tools = call.request().tools();
            Box::pin(async move {
                assert_eq!(model, "fixture-model");
                let is_delegate = messages.iter().any(|message| {
                    message
                        .content
                        .contains("operation-scoped execution delegate for batch")
                });
                if is_delegate {
                    self.delegate_calls.fetch_add(1, Ordering::SeqCst);
                    assert_eq!(
                        tools
                            .iter()
                            .map(|tool| tool.name.as_str())
                            .collect::<Vec<_>>(),
                        vec!["batch"],
                        "whole-Graph coordinator gets exactly one opaque original-execution gate"
                    );
                    if messages
                        .last()
                        .is_some_and(|message| message.role == Role::Tool)
                    {
                        let tool_result = messages.last().unwrap();
                        assert_eq!(
                            tool_result.tool_call_id.as_deref(),
                            Some("delegate-whole-graph")
                        );
                        assert!(
                            !tool_result.content.is_empty(),
                            "delegate receives one factual original Batch receipt"
                        );
                        out.text("delegate prose must never replace the Graph receipt")?;
                        return Ok(ModelReply::answer(Usage {
                            input_tokens: Some(4),
                            output_tokens: Some(2),
                        }));
                    }
                    return ModelReply::calls(
                        vec![ToolCall {
                            id: "delegate-whole-graph".into(),
                            name: "batch".into(),
                            arguments: json!({}),
                        }],
                        Usage {
                            input_tokens: Some(4),
                            output_tokens: Some(1),
                        },
                    );
                }

                self.parent_calls.fetch_add(1, Ordering::SeqCst);
                assert!(tools.iter().any(|tool| tool.name == "batch"));
                if messages
                    .last()
                    .is_some_and(|message| message.role == Role::Tool)
                {
                    let result = messages.last().unwrap();
                    assert_eq!(result.tool_call_id.as_deref(), Some("whole-graph-batch"));
                    assert!(!result.content.is_empty());
                    assert!(!result
                        .content
                        .contains("delegate prose must never replace the Graph receipt"));
                    out.text("whole graph parent done")?;
                    return Ok(ModelReply::answer(Usage {
                        input_tokens: Some(4),
                        output_tokens: Some(2),
                    }));
                }

                ModelReply::calls(
                    vec![ToolCall {
                        id: "whole-graph-batch".into(),
                        name: "batch".into(),
                        arguments: json!({
                            "ops":[[
                                "write",
                                {"path":"whole-graph.txt","content":"one-job"},
                                "*"
                            ]]
                        }),
                    }],
                    Usage {
                        input_tokens: Some(4),
                        output_tokens: Some(1),
                    },
                )
            })
        }
    }

    struct PolicyDelegateProvider {
        calls: Arc<AtomicUsize>,
    }
    impl Provider for PolicyDelegateProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            let tools = call.request().tools();
            Box::pin(async move {
                self.calls.fetch_add(1, Ordering::SeqCst);
                assert!(messages.iter().any(|message| {
                    message
                        .content
                        .contains("operation-scoped execution delegate")
                }));
                assert_eq!(
                    tools
                        .iter()
                        .map(|tool| tool.name.as_str())
                        .collect::<Vec<_>>(),
                    vec!["read"]
                );
                if messages
                    .last()
                    .is_some_and(|message| message.role == Role::Tool)
                {
                    assert_eq!(
                        messages.last().unwrap().tool_call_id.as_deref(),
                        Some("delegate-original")
                    );
                    out.text("delegate prose must not replace the native receipt")?;
                    Ok(ModelReply::answer(Usage {
                        input_tokens: Some(4),
                        output_tokens: Some(2),
                    }))
                } else {
                    ModelReply::calls(
                        vec![ToolCall {
                            id: "delegate-original".into(),
                            name: "read".into(),
                            arguments: json!({}),
                        }],
                        Usage {
                            input_tokens: Some(4),
                            output_tokens: Some(1),
                        },
                    )
                }
            })
        }
    }

    #[derive(Default)]
    struct FactualReadTool {
        calls: Arc<AtomicUsize>,
        cancel_on_validate: Option<CancellationToken>,
    }
    impl Tool for FactualReadTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: "read".into(),
                description: "fixture native read".into(),
                parameters: json!({
                    "type":"object",
                    "properties":{"path":{"type":"string"}},
                    "required":["path"],
                    "additionalProperties":false
                }),
                effect: ToolEffect::Read,
            }
        }

        fn validate(&self, arguments: &Value) -> Result<()> {
            if let Some(token) = &self.cancel_on_validate {
                token.cancel();
            }
            arguments
                .get("path")
                .and_then(Value::as_str)
                .filter(|path| !path.is_empty())
                .map(|_| ())
                .ok_or(Error::Denied("fixture read needs path"))
        }

        fn execute<'a>(&'a self, _ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Box::pin(async move {
                Ok(ToolOutput::text(format!(
                    "native:{}",
                    arguments["path"].as_str().unwrap_or_default()
                )))
            })
        }
    }

    struct EchoProvider {
        calls: Arc<AtomicUsize>,
    }
    impl Provider for EchoProvider {
        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            let model = call.request().model();
            Box::pin(async move {
                assert_eq!(model, "fixture-model");
                assert!(messages
                    .iter()
                    .any(|message| message.content == "research task"));
                assert!(!messages
                    .iter()
                    .any(|message| message.content == "parent secret text"));
                self.calls.fetch_add(1, Ordering::SeqCst);
                out.text("child answer")?;
                Ok(ModelReply::answer(Usage {
                    input_tokens: Some(3),
                    output_tokens: Some(2),
                }))
            })
        }
    }

    struct ForkHistoryProvider {
        calls: Arc<AtomicUsize>,
        finish_successor: Arc<tokio::sync::Notify>,
    }
    impl Provider for ForkHistoryProvider {
        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            let model = call.request().model();
            Box::pin(async move {
                assert_eq!(model, "fixture-model");
                assert!(messages
                    .iter()
                    .any(|message| message.content == "parent seed"));
                assert!(messages
                    .iter()
                    .any(|message| message.content == "parent answer"));
                assert!(messages
                    .iter()
                    .any(|message| message.content == "fork child task"));
                assert!(messages
                    .iter()
                    .any(|message| message.content.contains("Selected child instructions")));
                assert!(!messages
                    .iter()
                    .any(|message| message.content == "active parent turn"));
                if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                    out.text("fork child answer")?;
                } else {
                    self.finish_successor.notified().await;
                    out.text("successor answer")?;
                }
                Ok(ModelReply::answer(Usage {
                    input_tokens: Some(5),
                    output_tokens: Some(2),
                }))
            })
        }
    }

    struct GraphAgentProvider {
        parent_calls: Arc<AtomicUsize>,
        child_calls: Arc<AtomicUsize>,
        grandchild_calls: Arc<AtomicUsize>,
    }
    impl Provider for GraphAgentProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            let model = call.request().model();
            let tools = call.request().tools();
            Box::pin(async move {
                assert_eq!(model, "fixture-model");
                if messages
                    .iter()
                    .any(|message| message.content == "level2 graph child")
                {
                    assert!(!tools.iter().any(|tool| tool.name == "batch"));
                    self.grandchild_calls.fetch_add(1, Ordering::SeqCst);
                    out.text("level2 graph answer")?;
                    return Ok(ModelReply::answer(Usage {
                        input_tokens: Some(2),
                        output_tokens: Some(1),
                    }));
                }

                if messages
                    .iter()
                    .any(|message| message.content == "level1 graph child")
                {
                    self.child_calls.fetch_add(1, Ordering::SeqCst);
                    assert!(!tools.iter().any(|tool| tool.name == "batch"));
                    assert!(
                        tools.iter().any(|tool| tool.name == "agent"),
                        "depth-1 child must inherit the same bounded Agent constructor"
                    );
                    if messages
                        .last()
                        .is_some_and(|message| message.role == Role::Tool)
                    {
                        let result = messages.last().unwrap();
                        assert_eq!(result.tool_call_id.as_deref(), Some("nested-agent"));
                        assert!(result.content.contains("level2 graph answer"));
                        out.text("level1 graph answer")?;
                        return Ok(ModelReply::answer(Usage {
                            input_tokens: Some(4),
                            output_tokens: Some(2),
                        }));
                    }
                    return ModelReply::calls(
                        vec![ToolCall {
                            id: "nested-agent".into(),
                            name: "agent".into(),
                            arguments: json!({
                                "task":"level2 graph child",
                                "title":"Nested graph child",
                                "background":false
                            }),
                        }],
                        Usage {
                            input_tokens: Some(3),
                            output_tokens: Some(1),
                        },
                    );
                }

                self.parent_calls.fetch_add(1, Ordering::SeqCst);
                if messages
                    .iter()
                    .any(|m| m.role == Role::User && m.content == "independent graph")
                {
                    if messages.last().is_some_and(|m| m.role == Role::Tool) {
                        out.text("independent answer")?;
                        return Ok(ModelReply::answer(Default::default()));
                    }
                    return ModelReply::calls(
                        vec![ToolCall {
                            id: "independent-read".into(),
                            name: "batch".into(),
                            arguments: json!({"ops":[["read",{"path":"marker","numbered":false}]]}),
                        }],
                        Default::default(),
                    );
                }
                let batch = tools
                    .iter()
                    .find(|tool| tool.name == "batch")
                    .expect("parent must expose Batch");
                let node_names = batch.parameters["properties"]["ops"]["items"]["prefixItems"][0]
                    ["enum"]
                    .as_array()
                    .expect("Batch node enum");
                assert!(
                    node_names.iter().any(|name| name == "agent"),
                    "Batch schema must advertise Agent only for the qualified host"
                );
                assert!(
                    !node_names.iter().any(|name| name == "batch"),
                    "nested batch must stay absent"
                );
                if messages
                    .last()
                    .is_some_and(|message| message.role == Role::Tool)
                {
                    let result = messages.last().unwrap();
                    assert_eq!(result.tool_call_id.as_deref(), Some("graph-agent-batch"));
                    assert!(result.content.contains("level1 graph answer"));
                    out.text("parent graph answer")?;
                    return Ok(ModelReply::answer(Usage {
                        input_tokens: Some(4),
                        output_tokens: Some(2),
                    }));
                }

                ModelReply::calls(
                    vec![ToolCall {
                        id: "graph-agent-batch".into(),
                        name: "batch".into(),
                        arguments: json!({
                            "ops":[[
                                "agent",
                                {
                                    "task":"level1 graph child",
                                    "title":"Graph child",
                                    "background":false
                                },
                                "*"
                            ]]
                        }),
                    }],
                    Usage {
                        input_tokens: Some(4),
                        output_tokens: Some(1),
                    },
                )
            })
        }
    }

    /// Never completes on its own; only an authenticated Actor Turn cancel
    /// can finish this real background Agent provider attempt.
    struct RecursiveProvider {
        calls: Arc<AtomicUsize>,
    }
    impl Provider for RecursiveProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            let model = call.request().model();
            let tools = call.request().tools();
            Box::pin(async move {
                assert_eq!(model, "fixture-model");
                let names = tools
                    .iter()
                    .map(|tool| tool.name.as_str())
                    .collect::<Vec<_>>();
                if messages
                    .iter()
                    .any(|message| message.content == "level2 task")
                {
                    assert_eq!(names, vec!["events_publish", "events_subscribe"]);
                    self.calls.fetch_add(1, Ordering::SeqCst);
                    out.text("level2 answer")?;
                    return Ok(ModelReply::answer(Usage {
                        input_tokens: Some(2),
                        output_tokens: Some(1),
                    }));
                }
                assert_eq!(names, vec!["agent", "events_publish", "events_subscribe"]);
                assert!(messages
                    .iter()
                    .any(|message| message.content == "level1 task"));
                self.calls.fetch_add(1, Ordering::SeqCst);
                if messages
                    .last()
                    .is_some_and(|message| message.role == Role::Tool)
                {
                    let result = messages.last().unwrap();
                    assert_eq!(result.tool_call_id.as_deref(), Some("recursive-leaf"));
                    assert!(
                        result.content.contains(" agent idle "),
                        "{}",
                        result.content
                    );
                    assert!(
                        result.content.contains("level2 answer"),
                        "{}",
                        result.content
                    );
                    out.text("level1 answer")?;
                    Ok(ModelReply::answer(Usage {
                        input_tokens: Some(4),
                        output_tokens: Some(2),
                    }))
                } else {
                    ModelReply::calls(
                        vec![ToolCall {
                            id: "recursive-leaf".into(),
                            name: "agent".into(),
                            arguments: json!({
                                "task": "level2 task",
                                "title": "Leaf child",
                                "background": false
                            }),
                        }],
                        Usage {
                            input_tokens: Some(3),
                            output_tokens: Some(1),
                        },
                    )
                }
            })
        }
    }

    #[cfg(feature = "workspace")]
    struct WorkspaceToolProvider {
        calls: Arc<AtomicUsize>,
    }
    #[cfg(feature = "workspace")]
    impl Provider for WorkspaceToolProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            let model = call.request().model();
            let tools = call.request().tools();
            Box::pin(async move {
                assert_eq!(model, "fixture-model");
                let names = tools
                    .iter()
                    .map(|tool| tool.name.as_str())
                    .collect::<Vec<_>>();
                assert_eq!(
                    names,
                    vec![
                        "edit",
                        "events_publish",
                        "events_subscribe",
                        "read",
                        "write"
                    ]
                );
                assert!(!names.contains(&"agent"));
                assert!(!names.contains(&"bash"));
                self.calls.fetch_add(1, Ordering::SeqCst);
                if messages
                    .last()
                    .is_some_and(|message| message.role == Role::Tool)
                {
                    let result = messages.last().unwrap();
                    assert_eq!(result.tool_call_id.as_deref(), Some("child-write"));
                    assert!(!result.content.starts_with("ERROR:"));
                    out.text("child workspace answer")?;
                    Ok(ModelReply::answer(Usage {
                        input_tokens: Some(4),
                        output_tokens: Some(2),
                    }))
                } else {
                    assert!(messages
                        .iter()
                        .any(|message| message.content == "workspace task"));
                    ModelReply::calls(
                        vec![ToolCall {
                            id: "child-write".into(),
                            name: "write".into(),
                            arguments: json!({
                                "path": "child-created.txt",
                                "content": "created only in child worktree\\n"
                            }),
                        }],
                        Default::default(),
                    )
                }
            })
        }
    }

    #[cfg(feature = "workspace")]
    struct ReadOnlyToolProvider;
    #[cfg(feature = "workspace")]
    impl Provider for ReadOnlyToolProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> aw_agent_core::Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(
            &'a self,
            call: ModelCall<'a>,
            out: &'a mut ModelOutput<'_>,
        ) -> ModelFuture<'a> {
            let messages = call.request().messages();
            let tools = call.request().tools();
            Box::pin(async move {
                let names = tools
                    .iter()
                    .map(|tool| tool.name.as_str())
                    .collect::<Vec<_>>();
                assert_eq!(names, vec!["events_publish", "events_subscribe", "read"]);
                if messages
                    .last()
                    .is_some_and(|message| message.role == Role::Tool)
                {
                    assert!(messages.last().unwrap().content.contains("parent bytes"));
                    out.text("read-only child answer")?;
                    Ok(ModelReply::answer(Default::default()))
                } else {
                    ModelReply::calls(
                        vec![ToolCall {
                            id: "child-read".into(),
                            name: "read".into(),
                            arguments: json!({"path":"base.txt","line":1,"lines":20}),
                        }],
                        Default::default(),
                    )
                }
            })
        }
    }

    #[cfg(all(unix, feature = "workspace"))]
    struct GitFixture {
        root: PathBuf,
        repo: PathBuf,
        state: PathBuf,
        git: PathBuf,
    }
    #[cfg(all(unix, feature = "workspace"))]
    impl GitFixture {
        fn new() -> Self {
            use std::os::unix::fs::PermissionsExt;
            static SERIAL: AtomicUsize = AtomicUsize::new(0);
            let root = std::env::temp_dir().join(format!(
                "aw-subagent-worktree-{}-{}",
                std::process::id(),
                SERIAL.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&root).unwrap();
            std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
            let repo = root.join("repo");
            std::fs::create_dir(&repo).unwrap();
            let state = root.join("state");
            let git = std::env::var_os("AW_GIT")
                .map(PathBuf::from)
                .or_else(|| option_env!("AW_DEFAULT_GIT").map(PathBuf::from))
                .unwrap_or_else(|| PathBuf::from("/usr/bin/git"));
            let run = |args: &[&str]| {
                let output = Command::new(&git)
                    .current_dir(&repo)
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .env("GIT_CONFIG_GLOBAL", "/dev/null")
                    .args(args)
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "git {args:?}: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            };
            run(&["init", "--initial-branch=main"]);
            run(&["config", "user.name", "Fixture"]);
            run(&["config", "user.email", "fixture@example.invalid"]);
            std::fs::write(repo.join("base.txt"), b"parent bytes\\n").unwrap();
            run(&["add", "base.txt"]);
            run(&["commit", "-m", "fixture", "--no-gpg-sign"]);
            Self {
                root,
                repo: repo.canonicalize().unwrap(),
                state,
                git: git.canonicalize().unwrap(),
            }
        }
    }
    #[cfg(all(unix, feature = "workspace"))]
    impl Drop for GitFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn binding() -> aw_store::SessionBinding {
        aw_store::SessionBinding {
            working_directory: PathBuf::from("/tmp"),
            tool_root: PathBuf::from("/tmp"),
            system_prompt: "parent instructions".into(),
            profile_hint: "fixture-account".into(),
            model_hint: "fixture-model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    /// Opt-in host Actor test bridge. The original SQLite parent Session is
    /// still authoritative; the root Runtime adds no provider or tool grant.
    fn actor_owner(
        store: &SessionStore,
        owner: &PrincipalId,
        root_session: &str,
        max_depth: u8,
    ) -> crate::child_actors::Service {
        actor_owner_for_mode(store, owner, root_session, max_depth, ToolMode::Off)
    }
    fn actor_owner_for_mode(
        store: &SessionStore,
        owner: &PrincipalId,
        root_session: &str,
        max_depth: u8,
        mode: ToolMode,
    ) -> crate::child_actors::Service {
        actor_owner_for_mode_with_extra(store, owner, root_session, max_depth, mode, &[])
    }

    fn actor_owner_for_mode_with_extra(
        store: &SessionStore,
        owner: &PrincipalId,
        root_session: &str,
        max_depth: u8,
        mode: ToolMode,
        extra_grants: &[(&str, aw_agent_kernel::capability::Effect)],
    ) -> crate::child_actors::Service {
        use aw_agent_core::runtime::{HostRuntime, SessionBinding};
        use aw_agent_kernel::{
            actor::{ActorState, RuntimeKey},
            capability::{Effect, SourceKind},
            envelope::{Access, Budget, EnvelopeSpec, ExactGrant, Network},
        };
        use std::{num::NonZeroU64, sync::Mutex};
        let mut grants = vec![ExactGrant {
            name: "agent".into(),
            kind: SourceKind::Host,
            source: "trusted-host".into(),
            source_epoch: 1,
            effect: Effect::Process,
        }];
        let extra: &[(&str, Effect)] = match mode {
            ToolMode::Off => &[],
            ToolMode::ReadOnly => &[("read", Effect::Read)],
            ToolMode::Workspace => &[
                ("read", Effect::Read),
                ("write", Effect::Write),
                ("edit", Effect::Write),
            ],
            ToolMode::Trusted => panic!("fixture never issues trusted Bash"),
        };
        for (name, effect) in extra.iter().chain(extra_grants.iter()) {
            grants.push(ExactGrant {
                name: (*name).into(),
                kind: SourceKind::Host,
                source: "trusted-host".into(),
                source_epoch: 1,
                effect: *effect,
            });
        }
        let nz = |value| NonZeroU64::new(value).unwrap();
        let mut runtime = HostRuntime::new(
            owner.clone(),
            "local",
            RuntimeKey {
                id: nz(81),
                generation: nz(1),
            },
            16,
            16,
        )
        .unwrap();
        let root = runtime
            .bind_agent(
                owner,
                SessionBinding::from_trusted_host(root_session, None).unwrap(),
                None,
                EnvelopeSpec {
                    actor: owner.as_str().into(),
                    site: "local".into(),
                    revision: 1,
                    access: Access::ReadWrite,
                    network: Network::Deny,
                    process: true,
                    tty: false,
                    microphone: false,
                    speaker: false,
                    budget: Budget {
                        max_model_rounds: 8,
                        max_tool_calls: 128,
                        max_children: 4,
                        max_depth,
                        max_output_bytes: 1024 * 1024,
                    },
                    grants,
                },
                "root Agent",
            )
            .unwrap();
        runtime
            .record_state(owner, root, None, ActorState::Running)
            .unwrap();
        crate::child_actors::Service::new(
            store.clone(),
            Arc::new(Mutex::new(runtime)),
            owner.clone(),
            root,
            None,
            root_session,
        )
        .unwrap()
    }

    #[test]
    fn child_tool_runtime_is_host_owned_and_narrowing() {
        let mut limits = LocalToolLimits::default();
        limits.schema.text_write_bytes = 1024;
        limits.jobs.max_active_nodes = 2;
        let concurrency = LocalToolConcurrency {
            graph_width: 2,
            parallelism: aw_agent_core::ToolParallelism {
                max_parallel_reads: 1,
                allow_parallel_shell: false,
                max_parallel_shell: 1,
            },
        };
        let config = ServiceConfig::new(
            ToolMode::ReadOnly,
            BudgetConfig::default(),
            PathBuf::from("/tmp"),
            None,
        )
        .with_child_tool_runtime(concurrency, limits)
        .unwrap();
        assert_eq!(config.child_tool_concurrency, concurrency);
        assert_eq!(config.child_tool_limits, limits);

        let mut widened = LocalToolLimits::default();
        widened.schema.text_write_bytes += 1;
        assert!(
            ServiceConfig::new(
                ToolMode::ReadOnly,
                BudgetConfig::default(),
                PathBuf::from("/tmp"),
                None,
            )
            .with_child_tool_runtime(concurrency, widened)
            .is_ok(),
            "read-only child must ignore dormant write limits"
        );
        assert!(
            ServiceConfig::new(
                ToolMode::Workspace,
                BudgetConfig::default(),
                PathBuf::from("/tmp"),
                None,
            )
            .with_child_tool_runtime(concurrency, widened)
            .is_err(),
            "workspace child exposes write and must reject widening"
        );
    }

    fn settings() -> Settings {
        let mut profile = config::builtins().remove("openai").unwrap();
        profile.model = Some("fixture-model".into());
        Settings {
            profile_name: "fixture-account".into(),
            profile,
            system_prompt: "parent instructions".into(),
            request_timeout: Duration::from_secs(5),
            idle_timeout: Duration::from_secs(5),
            max_output_bytes: aw::config::MAX_OUTPUT_BYTES,
        }
    }

    #[tokio::test]
    async fn routing_and_summary_step_gates_use_same_parent_actor() {
        let owner = PrincipalId::new("local:decision-owner").unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let accounts = ProviderAccounts::new("local").unwrap();
        accounts
            .register(
                AccountDescriptor::personal(
                    "fixture-account",
                    owner.clone(),
                    "local",
                    ["fixture-model".into()],
                ),
                Arc::new(EchoProvider {
                    calls: calls.clone(),
                }),
            )
            .unwrap();
        let selected = accounts
            .select(&owner, "fixture-account", "fixture-model")
            .unwrap();
        let store = SessionStore::in_memory().unwrap();
        #[cfg(feature = "routing")]
        {
            let mut profile = settings().profile;
            profile.models.push("fixture-not-granted".into());
            let mut target = aw_routing::RoutingTargetRef {
                id: "parent-account".into(),
                account_id: "fixture-account".into(),
                model: "fixture-model".into(),
                destination_fingerprint: crate::sessions::destination_fingerprint(&profile)
                    .unwrap(),
                description: String::new(),
            };
            let profiles = std::collections::BTreeMap::from([("fixture-account".into(), profile)]);
            let scratch = Agent::builder_from_selection(
                selected.clone(),
                AgentOptions::new("fixture-account", "fixture-model"),
            )
            .build()
            .unwrap();
            let child = crate::routing_runtime::register_child_target(
                &scratch,
                &store,
                &profiles,
                &target,
                Duration::from_secs(5),
                &selected,
            )
            .unwrap();
            assert_eq!(child.identity(), selected.identity());
            selected.revalidate().unwrap();
            target.model = "fixture-not-granted".into();
            assert!(crate::routing_runtime::register_child_target(
                &scratch,
                &store,
                &profiles,
                &target,
                Duration::from_secs(5),
                &selected,
            )
            .is_err());
            selected.revalidate().unwrap();
        }
        let (root, branch) = store.create(&owner, "Root", binding()).unwrap();
        let bridge = actor_owner(&store, &owner, &root.id, 2);
        let context = ToolContext {
            actor: owner.clone(),
            turn_id: 1,
            call_id: "host-direct".into(),
            source: aw_agent_core::ToolSource::trusted_host(),
            effect: aw_agent_core::ToolEffect::Unknown,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: selected.identity().clone(),
            scope: Some(InvocationScope {
                session_id: root.id.clone(),
                branch_id: branch.id.clone(),
            }),
            execution_owner: None,
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        // Host Step authorization never starts a paid decision, and requires
        // a real existing SQLite active parent Turn.
        for kind in [
            aw_agent_core::DecisionKind::Summary,
            aw_agent_core::DecisionKind::Routing,
        ] {
            assert!(bridge
                .authorize_decision_step(&context, kind, &selected)
                .is_err());
        }
        let (_, journal) = store.activate(&owner, &root.id, &branch.id).unwrap();
        journal
            .begin(TurnStart {
                turn_id: 1,
                prompt: "parent paid attempt".into(),
                identity: selected.identity().clone(),
            }.into())
            .await
            .unwrap();
        for kind in [
            aw_agent_core::DecisionKind::Summary,
            aw_agent_core::DecisionKind::Routing,
        ] {
            bridge
                .authorize_decision_step(&context, kind, &selected)
                .unwrap();
        }
        let mut forged = context.clone();
        forged.execution_site = "subagent:forged".into();
        assert!(bridge
            .authorize_decision_step(&forged, aw_agent_core::DecisionKind::Routing, &selected)
            .is_err());
        forged = context.clone();
        forged.scope.as_mut().unwrap().branch_id = "b_nonexistent".into();
        assert!(bridge
            .authorize_decision_step(&forged, aw_agent_core::DecisionKind::Summary, &selected)
            .is_err());
        forged = context.clone();
        forged.actor = PrincipalId::new("local:other").unwrap();
        assert!(bridge
            .authorize_decision_step(&forged, aw_agent_core::DecisionKind::Routing, &selected)
            .is_err());
        let causal = CancellationToken::new();
        forged = context.clone();
        forged.execution_scope = Some(
            aw_agent_core::ExecutionOwnershipScope::from_trusted_host("/decision", causal.clone())
                .unwrap(),
        );
        causal.cancel();
        assert!(matches!(
            bridge.authorize_decision_step(
                &forged,
                aw_agent_core::DecisionKind::Routing,
                &selected
            ),
            Err(Error::Cancelled)
        ));
        forged = context.clone();
        forged.cancellation.cancel();
        assert!(bridge
            .authorize_decision_step(&forged, aw_agent_core::DecisionKind::Routing, &selected)
            .is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn explicit_actor_bridge_rejects_cross_site_worktree_before_side_effects() {
        let actor = PrincipalId::new("local:no-site-bridge").unwrap();
        let store = SessionStore::in_memory().unwrap();
        let (root, _) = store.create(&actor, "Parent", binding()).unwrap();
        let bridge = actor_owner(&store, &actor, &root.id, 2);
        let state =
            std::env::temp_dir().join(format!("aw-p6-cross-site-refusal-{}", std::process::id()));
        assert!(!state.exists());
        let accounts = ProviderAccounts::new("local").unwrap();
        let request = Service::new(
            store.clone(),
            accounts,
            settings(),
            ServiceConfig::new(
                ToolMode::Workspace,
                BudgetConfig::default(),
                state.clone(),
                Some(PathBuf::from("/not/approved/git")),
            )
            .with_child_actors(bridge),
        );
        assert!(matches!(request, Err(Error::Denied(_))));
        assert!(
            !state.exists(),
            "invalid cross-site Actor binding must fail before Git side effects"
        );
        let partial = actor_owner_for_mode(&store, &actor, &root.id, 2, ToolMode::ReadOnly);
        let partial_request = Service::new(
            store,
            ProviderAccounts::new("local").unwrap(),
            settings(),
            ServiceConfig::new(
                ToolMode::Workspace,
                BudgetConfig::default(),
                state.clone(),
                Some(PathBuf::from("/not/approved/git")),
            )
            .with_child_actors(partial),
        );
        assert!(matches!(partial_request, Err(Error::Denied(_))));
        assert!(
            !state.exists(),
            "read-only ceiling cannot create writable child worktree"
        );
    }

    fn policy_read_context(identity: aw_agent_core::InvocationIdentity) -> ToolContext {
        ToolContext {
            actor: identity.actor.clone(),
            turn_id: 1,
            call_id: "policy-local".into(),
            source: aw_agent_core::ToolSource::trusted_host(),
            effect: ToolEffect::Read,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity,
            scope: None,
            execution_owner: None,
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        }
    }

    #[tokio::test]
    async fn prepared_read_cancelled_inside_validation_never_enters_native_tool() {
        let calls = Arc::new(AtomicUsize::new(0));
        let agent = Agent::builder(
            Arc::new(EchoProvider {
                calls: calls.clone(),
            }),
            AgentOptions::new("fixture-account", "fixture-model"),
        )
        .build()
        .unwrap();
        let token = CancellationToken::new();
        let op = PreparedOriginalOperation {
            original: Arc::new(FactualReadTool {
                calls: calls.clone(),
                cancel_on_validate: Some(token.clone()),
            }),
            ctx: ToolContext {
                execution_scope: Some(
                    aw_agent_core::ExecutionOwnershipScope::from_trusted_host("/read", token)
                        .unwrap(),
                ),
                ..policy_read_context(agent.default_identity().unwrap())
            },
            arguments: json!({"path":"local.txt"}),
        };
        assert!(matches!(op.execute().await, Err(Error::Cancelled)));
        let passthrough = PolicyOperationRouter::local(
            SessionStore::in_memory().unwrap(),
            agent.provider_accounts(),
            agent.tool_binding_authority(),
            PolicyOperationConfig::passthrough(),
        )
        .unwrap();
        let read = OperationId::Fs(FsTool::Read);
        assert!(matches!(
            passthrough
                .execute(read, op.ctx, &op.arguments, op.original)
                .await,
            Err(Error::Cancelled)
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn policy_operation_router_local_and_delegate_share_one_factual_executor() {
        let actor = PrincipalId::new("local:policy-operation").unwrap();
        let provider_calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(PolicyDelegateProvider {
            calls: provider_calls.clone(),
        });
        let accounts = ProviderAccounts::new("local").unwrap();
        accounts
            .register(
                AccountDescriptor::personal(
                    "fixture-account",
                    actor.clone(),
                    "local",
                    ["fixture-model".into()],
                ),
                provider,
            )
            .unwrap();
        let selected = accounts
            .select(&actor, "fixture-account", "fixture-model")
            .unwrap();
        let identity = selected.identity().clone();

        let store = SessionStore::in_memory().unwrap();
        let (parent, branch) = store.create(&actor, "Policy parent", binding()).unwrap();
        let (view, handle) = store.activate(&actor, &parent.id, &branch.id).unwrap();
        let mut parent_agent = Agent::builder_from_selection(
            selected.clone(),
            AgentOptions::new("fixture-account", "fixture-model"),
        )
        .build()
        .unwrap();
        parent_agent
            .load_history(view.history, Some(Arc::new(handle.clone())))
            .unwrap();
        let binding_info = store.agent_binding(&actor, &parent.id, &branch.id).unwrap();
        let execution_owner = AgentExecutionBinding::from_trusted_host(
            format!(
                "/d:{}/i:{}/p:{}/a:{}",
                binding_info.domain_handle,
                binding_info.identity_handle,
                binding_info.project_handle,
                binding_info.agent_handle,
            ),
            binding_info.session_id,
            binding_info.branch_id,
        )
        .unwrap();
        parent_agent
            .bind_execution_owner(execution_owner.clone())
            .unwrap();

        let native_calls = Arc::new(AtomicUsize::new(0));
        let native: Arc<dyn Tool> = Arc::new(FactualReadTool {
            calls: native_calls.clone(),
            ..Default::default()
        });
        parent_agent.register_host_tool(native.clone()).unwrap();
        let participant = PrincipalId::new("local:policy-participant").unwrap();
        let participant_provider_calls = Arc::new(AtomicUsize::new(0));
        let participant_provider = Arc::new(PolicyDelegateProvider {
            calls: participant_provider_calls.clone(),
        });
        let participant_descriptor = AccountDescriptor::personal(
            "participant-account",
            participant.clone(),
            "local",
            ["fixture-model".into()],
        );
        accounts
            .register(participant_descriptor.clone(), participant_provider.clone())
            .unwrap();
        let participant_selected = accounts
            .select(&participant, "participant-account", "fixture-model")
            .unwrap();
        assert_eq!(
            participant_selected.identity().payer,
            aw_agent_core::BillingOwner::User(participant.clone())
        );
        assert_ne!(participant_selected.identity().payer, identity.payer);
        store
            .set_session_participation(
                &actor,
                &parent.id,
                &participant,
                aw_store::SessionParticipationPermissions {
                    view: true,
                    contribute: false,
                    submit: true,
                    control: false,
                    manage: false,
                },
            )
            .unwrap();
        parent_agent
            .permit_registered_host_tool(participant.clone(), "read")
            .unwrap();
        let authority = parent_agent.tool_binding_authority();

        handle
            .begin(TurnStart {
                turn_id: 1,
                prompt: "parent policy turn".into(),
                identity: identity.clone(),
            }.into())
            .await
            .unwrap();

        let domain = store
            .workspace(&actor, None, &parent.workspace_id)
            .unwrap()
            .domain_id;
        let child_runtime = actor_owner_for_mode(&store, &actor, &parent.id, 2, ToolMode::ReadOnly)
            .with_self_pay_in_domain(domain);
        let service = Service::new(
            store.clone(),
            accounts.clone(),
            settings(),
            ServiceConfig::new(
                ToolMode::Off,
                BudgetConfig::default(),
                PathBuf::from("/tmp"),
                None,
            )
            .with_child_actors(child_runtime),
        )
        .unwrap();

        let base_context = ToolContext {
            scope: Some(InvocationScope {
                session_id: parent.id.clone(),
                branch_id: branch.id.clone(),
            }),
            execution_owner: Some(execution_owner),
            ..policy_read_context(identity)
        };

        let local_policy = aw_policy::Policy {
            deny: false,
            routes: aw_policy::Routes::LOCAL,
            prefer: Some(aw_policy::Strategy::Local),
            require_preferred: true,
            max_model_rounds: None,
        };
        let local_config = PolicyOperationConfig::deterministic(local_policy, 11).unwrap();
        assert_eq!(local_config.policy, local_policy);
        assert_eq!(local_config.revision, 11);
        let local_router =
            PolicyOperationRouter::new(service.clone(), authority.clone(), local_config).unwrap();
        let local_args = json!({"path":"local.txt"});
        let local = local_router
            .execute(
                OperationId::Fs(FsTool::Read),
                base_context.clone(),
                &local_args,
                native.clone(),
            )
            .await
            .unwrap();
        assert_eq!(local.content, "native:local.txt");
        assert_eq!(native_calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            provider_calls.load(Ordering::SeqCst),
            0,
            "deterministic Local policy must perform zero auxiliary/delegate model calls"
        );

        // Even with routing turned off, replay cannot dispatch a consumed
        // ToolCall a second time through the local passthrough.
        let passthrough = PolicyOperationRouter::local(
            store.clone(),
            accounts.clone(),
            authority.clone(),
            PolicyOperationConfig::passthrough(),
        )
        .unwrap();
        assert!(matches!(
            passthrough
                .execute(
                    OperationId::Fs(FsTool::Read),
                    base_context.clone(),
                    &local_args,
                    native.clone(),
                )
                .await,
            Err(Error::Conflict(_))
        ));
        assert_eq!(native_calls.load(Ordering::SeqCst), 1);

        let mut participant_context = base_context.clone();
        participant_context.actor = participant.clone();
        participant_context.identity = participant_selected.identity().clone();
        participant_context.call_id = "policy-participant".into();
        let participant_result = local_router
            .execute(
                OperationId::Fs(FsTool::Read),
                participant_context.clone(),
                &json!({"path":"participant.txt"}),
                native.clone(),
            )
            .await
            .unwrap();
        assert_eq!(participant_result.content, "native:participant.txt");
        assert_eq!(native_calls.load(Ordering::SeqCst), 2);
        assert_eq!(provider_calls.load(Ordering::SeqCst), 0);
        assert_eq!(participant_provider_calls.load(Ordering::SeqCst), 0);

        accounts.revoke("participant-account").unwrap();
        participant_context.call_id = "policy-participant-no-provider".into();
        assert!(
            local_router
                .execute(
                    OperationId::Fs(FsTool::Read),
                    participant_context.clone(),
                    &json!({"path":"must-not-run-with-revoked-provider.txt"}),
                    native.clone(),
                )
                .await
                .is_err(),
            "fresh participant effect requires that participant's exact provider/payer identity"
        );
        assert_eq!(native_calls.load(Ordering::SeqCst), 2);
        assert_eq!(provider_calls.load(Ordering::SeqCst), 0);
        assert_eq!(participant_provider_calls.load(Ordering::SeqCst), 0);

        accounts
            .register(participant_descriptor, participant_provider)
            .unwrap();
        participant_context.identity = accounts
            .select(&participant, "participant-account", "fixture-model")
            .unwrap()
            .identity()
            .clone();

        parent_agent
            .revoke_registered_source_tool(
                &participant,
                "read",
                &aw_agent_core::ToolSource::trusted_host(),
            )
            .unwrap();
        participant_context.call_id = "policy-participant-no-tool".into();
        assert!(
            local_router
                .execute(
                    OperationId::Fs(FsTool::Read),
                    participant_context.clone(),
                    &json!({"path":"must-not-run.txt"}),
                    native.clone(),
                )
                .await
                .is_err(),
            "Session owner tool authority must never be unioned into participant authority"
        );
        assert_eq!(native_calls.load(Ordering::SeqCst), 2);

        parent_agent
            .permit_registered_host_tool(participant.clone(), "read")
            .unwrap();
        store
            .revoke_session_participation(&actor, &parent.id, &participant)
            .unwrap();
        participant_context.call_id = "policy-participant-revoked".into();
        assert!(
            local_router
                .execute(
                    OperationId::Fs(FsTool::Read),
                    participant_context.clone(),
                    &json!({"path":"must-not-run-after-revoke.txt"}),
                    native.clone(),
                )
                .await
                .is_err(),
            "current participant Submit authority is independently required"
        );
        assert_eq!(native_calls.load(Ordering::SeqCst), 2);

        let delegate_policy = aw_policy::Policy {
            deny: false,
            routes: aw_policy::Routes::BOTH,
            prefer: Some(aw_policy::Strategy::DelegateAgent),
            require_preferred: true,
            max_model_rounds: Some(2),
        };
        store
            .set_session_participation(
                &actor,
                &parent.id,
                &participant,
                aw_store::SessionParticipationPermissions {
                    view: true,
                    contribute: false,
                    submit: true,
                    control: false,
                    manage: false,
                },
            )
            .unwrap();
        let rev = store
            .agent_public_revision(&actor, &parent.id, &branch.id)
            .unwrap();
        store
            .set_agent_collaboration_access(
                &actor,
                &parent.id,
                &branch.id,
                &participant,
                aw_store::SessionParticipationPermissions {
                    view: true,
                    submit: true,
                    ..Default::default()
                },
                rev,
            )
            .unwrap();
        let delegate_router = PolicyOperationRouter::new(
            service,
            authority,
            PolicyOperationConfig::deterministic(delegate_policy, 12).unwrap(),
        )
        .unwrap();
        participant_context.call_id = "policy-participant-delegate".into();
        let participant_delegate_args = json!({"path":"participant-delegated.txt"});
        let participant_delegated = delegate_router
            .execute(
                OperationId::Fs(FsTool::Read),
                participant_context.clone(),
                &participant_delegate_args,
                native.clone(),
            )
            .await
            .unwrap();
        assert_eq!(
            participant_delegated.content,
            "native:participant-delegated.txt"
        );
        assert_eq!(native_calls.load(Ordering::SeqCst), 3);
        assert_eq!(provider_calls.load(Ordering::SeqCst), 0);
        assert_eq!(
            participant_provider_calls.load(Ordering::SeqCst),
            2,
            "participant delegate must use the participant's provider/payer, never the Session owner's"
        );
        let children = store.visible_subagents(&actor).unwrap();
        let child = children
            .iter()
            .find(|child| child.identity == participant_context.identity)
            .unwrap();
        assert_eq!(child.state, "completed");
        let budget = store
            .delegation_root(&actor, child.delegation_root_id.as_deref().unwrap())
            .unwrap();
        assert_eq!(
            (
                budget.model_attempts_started,
                budget.model_attempts_finished
            ),
            (2, 2)
        );
        assert!(
            delegate_router
                .execute(
                    OperationId::Fs(FsTool::Read),
                    participant_context,
                    &participant_delegate_args,
                    native.clone(),
                )
                .await
                .is_err(),
            "participant consumed admission must not repeat the native effect or paid delegate"
        );
        assert_eq!(native_calls.load(Ordering::SeqCst), 3);
        assert_eq!(participant_provider_calls.load(Ordering::SeqCst), 2);

        let mut delegate_context = base_context.clone();
        delegate_context.call_id = "policy-delegate".into();
        let delegate_args = json!({"path":"sealed-parent-argument.txt"});
        let delegated = delegate_router
            .execute(
                OperationId::Fs(FsTool::Read),
                delegate_context.clone(),
                &delegate_args,
                native.clone(),
            )
            .await
            .unwrap();
        assert_eq!(delegated.content, "native:sealed-parent-argument.txt");
        assert_eq!(
            native_calls.load(Ordering::SeqCst),
            4,
            "delegate must execute the original factual operation exactly once"
        );
        assert_eq!(
            provider_calls.load(Ordering::SeqCst),
            2,
            "delegate Agent gets one tool proposal round and one post-result round"
        );
        assert!(
            delegate_router
                .execute(
                    OperationId::Fs(FsTool::Read),
                    delegate_context,
                    &delegate_args,
                    native.clone(),
                )
                .await
                .is_err(),
            "consumed admission replay must not repeat the native effect"
        );
        assert_eq!(native_calls.load(Ordering::SeqCst), 4);
        assert_eq!(provider_calls.load(Ordering::SeqCst), 2);
        assert_eq!(participant_provider_calls.load(Ordering::SeqCst), 2);

        let mut fresh = base_context;
        fresh.call_id = "fresh-passthrough".into();
        let output = passthrough
            .execute(OperationId::Fs(FsTool::Read), fresh, &local_args, native)
            .await
            .unwrap();
        assert_eq!(output.content, "native:local.txt");
        assert_eq!(native_calls.load(Ordering::SeqCst), 5);
        assert_eq!(provider_calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn whole_graph_delegate_uses_one_jobmanager_and_parent_receives_exact_batch_receipt() {
        let state_dir = std::env::temp_dir().join(format!(
            "aw-whole-graph-delegate-{}-{}",
            std::process::id(),
            unix_micros()
        ));
        aw_platform::ensure_private_dir(&state_dir).unwrap();
        let workspace = state_dir.join("workspace");
        std::fs::create_dir_all(&workspace).unwrap();

        let actor = PrincipalId::new("local:whole-graph-delegate").unwrap();
        let parent_calls = Arc::new(AtomicUsize::new(0));
        let delegate_calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(WholeGraphDelegateProvider {
            parent_calls: parent_calls.clone(),
            delegate_calls: delegate_calls.clone(),
        });
        let accounts = ProviderAccounts::new("local").unwrap();
        accounts
            .register(
                AccountDescriptor::personal(
                    "fixture-account",
                    actor.clone(),
                    "local",
                    ["fixture-model".into()],
                ),
                provider,
            )
            .unwrap();
        let selected = accounts
            .select(&actor, "fixture-account", "fixture-model")
            .unwrap();

        let store = SessionStore::open(&state_dir).unwrap();
        let (parent, branch) = store
            .create(
                &actor,
                "Whole Graph delegate parent",
                aw_store::SessionBinding {
                    working_directory: workspace.clone(),
                    tool_root: workspace.clone(),
                    system_prompt: "system".into(),
                    profile_hint: "fixture-account".into(),
                    model_hint: "fixture-model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();

        let mut tools = LocalToolOptions::new(&workspace, ToolMode::Workspace);
        tools.selected_tools = vec!["write".into(), "batch".into()];
        let mut agent = aw_tools_adapter::configure(
            Agent::builder_from_selection(
                selected,
                AgentOptions::new("fixture-account", "fixture-model"),
            ),
            actor.clone(),
            &tools,
        )
        .unwrap()
        .build()
        .unwrap();
        let (view, handle) = store.activate(&actor, &parent.id, &branch.id).unwrap();
        agent
            .load_history(view.history, Some(Arc::new(handle)))
            .unwrap();
        let binding_info = store.agent_binding(&actor, &parent.id, &branch.id).unwrap();
        agent
            .bind_execution_owner(
                AgentExecutionBinding::from_trusted_host(
                    format!(
                        "/d:{}/i:{}/p:{}/a:{}",
                        binding_info.domain_handle,
                        binding_info.identity_handle,
                        binding_info.project_handle,
                        binding_info.agent_handle,
                    ),
                    binding_info.session_id,
                    binding_info.branch_id,
                )
                .unwrap(),
            )
            .unwrap();

        let child_runtime = actor_owner_for_mode_with_extra(
            &store,
            &actor,
            &parent.id,
            2,
            ToolMode::Off,
            &[("batch", aw_agent_kernel::capability::Effect::Control)],
        );
        let service = Service::new(
            store.clone(),
            agent.provider_accounts(),
            settings(),
            ServiceConfig::new(
                ToolMode::Off,
                BudgetConfig::default(),
                state_dir.clone(),
                None,
            )
            .with_child_actors(child_runtime),
        )
        .unwrap();

        let delegate_policy = aw_policy::Policy {
            deny: false,
            routes: aw_policy::Routes::BOTH,
            prefer: Some(aw_policy::Strategy::DelegateAgent),
            require_preferred: true,
            max_model_rounds: Some(2),
        };
        let router = PolicyOperationRouter::new(
            service,
            agent.tool_binding_authority(),
            PolicyOperationConfig::deterministic(delegate_policy, 77).unwrap(),
        )
        .unwrap();
        tools.operation_router.replace(Arc::new(router)).unwrap();

        let turn = tokio::time::timeout(
            Duration::from_secs(8),
            agent.prompt(
                "run one delegated whole graph",
                std::future::pending::<()>(),
                |_| Ok(()),
            ),
        )
        .await
        .expect("whole-Graph delegate must not deadlock")
        .unwrap();
        assert_eq!(turn.outcome, aw::conversation::Outcome::Completed);
        assert_eq!(turn.answer, "whole graph parent done");
        assert_eq!(parent_calls.load(Ordering::SeqCst), 2);
        assert_eq!(delegate_calls.load(Ordering::SeqCst), 2);
        assert_eq!(
            std::fs::read_to_string(workspace.join("whole-graph.txt")).unwrap(),
            "one-job"
        );
        assert_eq!(turn.tool_records.len(), 1);
        assert_eq!(turn.tool_records[0].call.name, "batch");
        let parent_receipt = turn.tool_records[0]
            .output
            .as_ref()
            .expect("parent Batch factual receipt")
            .content
            .clone();
        assert!(!parent_receipt.is_empty());
        assert!(!parent_receipt.contains("delegate prose must never replace"));

        let relations = store.subagents_for_parent(&actor, &parent.id).unwrap();
        assert_eq!(relations.len(), 1);
        assert_eq!(relations[0].state, "completed");
        let child_session = relations[0].child_session_id.clone();
        let child_binding = store
            .agent_bindings(&actor)
            .unwrap()
            .into_iter()
            .find(|binding| binding.session_id == child_session)
            .expect("delegate child Agent binding");
        let child_view = store
            .open(&actor, &child_session, &child_binding.branch_id)
            .unwrap()
            .view()
            .unwrap();
        assert_eq!(child_view.history.turns.len(), 1);
        let child_turn = &child_view.history.turns[0];
        assert_eq!(child_turn.tool_records.len(), 1);
        assert_eq!(child_turn.tool_records[0].call.name, "batch");
        let child_receipt = &child_turn.tool_records[0]
            .output
            .as_ref()
            .expect("delegate gate factual receipt")
            .content;
        assert_eq!(
            child_receipt, &parent_receipt,
            "whole-Graph delegate and parent must observe the same original Batch receipt"
        );
        assert!(
            !child_turn.answer.contains("whole-graph.txt"),
            "delegate prose is not proof of Graph execution"
        );

        let _ = std::fs::remove_dir_all(state_dir);
    }

    #[tokio::test]
    async fn graph_agent_node_spawns_nested_agent_under_one_inherited_delegation_budget() {
        let state_dir = std::env::temp_dir().join(format!(
            "aw-graph-agent-node-{}-{}",
            std::process::id(),
            unix_micros()
        ));
        aw_platform::ensure_private_dir(&state_dir).unwrap();
        let workspace = state_dir.join("workspace");
        std::fs::create_dir_all(&workspace).unwrap();

        let actor = PrincipalId::new("local:graph-agent-node").unwrap();
        let parent_calls = Arc::new(AtomicUsize::new(0));
        let child_calls = Arc::new(AtomicUsize::new(0));
        let grandchild_calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(GraphAgentProvider {
            parent_calls: parent_calls.clone(),
            child_calls: child_calls.clone(),
            grandchild_calls: grandchild_calls.clone(),
        });
        let accounts = ProviderAccounts::new("local").unwrap();
        accounts
            .register(
                AccountDescriptor::personal(
                    "fixture-account",
                    actor.clone(),
                    "local",
                    ["fixture-model".into()],
                ),
                provider,
            )
            .unwrap();
        let selected = accounts
            .select(&actor, "fixture-account", "fixture-model")
            .unwrap();

        let store = SessionStore::open(&state_dir).unwrap();
        let (parent, branch) = store
            .create(
                &actor,
                "Graph Agent parent",
                aw_store::SessionBinding {
                    working_directory: workspace.clone(),
                    tool_root: workspace.clone(),
                    system_prompt: "system".into(),
                    profile_hint: "fixture-account".into(),
                    model_hint: "fixture-model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let service = Service::new(
            store.clone(),
            accounts,
            settings(),
            ServiceConfig::new(
                ToolMode::Off,
                BudgetConfig::new(4, 3, 8, 2, 3600).unwrap(),
                state_dir.clone(),
                None,
            ),
        )
        .unwrap();
        let router = Arc::new(
            aw::agent_jobs::Router::new(
                store.clone(),
                actor.clone(),
                LocalToolLimits::default().jobs.max_retained_jobs,
            )
            .unwrap(),
        );
        service.bind_agent_jobs_router(router.clone()).unwrap();

        let graph_host_tools =
            Arc::new(aw_tools_adapter::operation_router::GraphHostToolSlot::default());
        let mut tools = LocalToolOptions::new(&workspace, ToolMode::ReadOnly);
        tools.allow_agent_graph = true;
        tools.graph_host_tools = graph_host_tools.clone();
        let mut agent = aw_tools_adapter::configure(
            Agent::builder_from_selection(
                selected,
                AgentOptions::new("fixture-account", "fixture-model"),
            ),
            actor.clone(),
            &tools,
        )
        .unwrap()
        .build()
        .unwrap();
        let (view, handle) = store.activate(&actor, &parent.id, &branch.id).unwrap();
        agent
            .load_history(view.history, Some(Arc::new(handle)))
            .unwrap();
        let binding_info = store.agent_binding(&actor, &parent.id, &branch.id).unwrap();
        agent
            .bind_execution_owner(
                AgentExecutionBinding::from_trusted_host(
                    format!(
                        "/d:{}/i:{}/p:{}/a:{}",
                        binding_info.domain_handle,
                        binding_info.identity_handle,
                        binding_info.project_handle,
                        binding_info.agent_handle,
                    ),
                    binding_info.session_id,
                    binding_info.branch_id,
                )
                .unwrap(),
            )
            .unwrap();

        let agent_tool = service.agent_tool();
        agent.register_host_tool(agent_tool.clone()).unwrap();
        graph_host_tools
            .install(OperationId::Agent, agent_tool)
            .unwrap();

        let turn = tokio::time::timeout(
            Duration::from_secs(8),
            agent.prompt("parent graph agent", std::future::pending::<()>(), |_| {
                Ok(())
            }),
        )
        .await
        .expect("nested Agent Graph must not deadlock on the parent controller")
        .unwrap();
        assert_eq!(turn.outcome, aw::conversation::Outcome::Completed);
        assert_eq!(turn.answer, "parent graph answer");
        assert_eq!(parent_calls.load(Ordering::SeqCst), 2);
        assert_eq!(child_calls.load(Ordering::SeqCst), 2);
        assert_eq!(grandchild_calls.load(Ordering::SeqCst), 1);
        assert_eq!(turn.tool_records.len(), 1);
        assert_eq!(turn.tool_records[0].call.name, "batch");
        let batch = &turn.tool_records[0].output.as_ref().unwrap().content;
        assert!(batch.contains("level1 graph answer"), "{batch}");
        assert!(batch.contains(" agent idle "), "{batch}");

        let mut relations = store.visible_subagents(&actor).unwrap();
        relations.sort_by_key(|relation| relation.depth);
        assert_eq!(relations.len(), 2);
        assert_eq!(relations[0].depth, Some(1));
        assert_eq!(relations[1].depth, Some(2));
        assert_eq!(relations[0].state, "running");
        assert_eq!(relations[1].state, "running");
        let root_id = relations[0]
            .delegation_root_id
            .clone()
            .expect("Graph child must have one delegation root");
        assert_eq!(
            relations[1].delegation_root_id.as_deref(),
            Some(root_id.as_str())
        );
        assert_eq!(
            relations[1].parent_session_id, relations[0].child_session_id,
            "nested Agent must be owned by the depth-1 Graph Agent"
        );
        let root = store.delegation_root(&actor, &root_id).unwrap();
        assert_eq!(root.children_created, 2);
        assert_eq!(root.active_children, 2);
        assert_eq!(
            root.model_attempts_started, 3,
            "depth-1 tool-call/final plus depth-2 final share one causal budget"
        );
        assert_eq!(root.model_attempts_finished, 3);

        // A new parent Turn after the original node settled, not a retry under
        // the old node context. Neither child acquired the parent's batch grant.
        std::fs::write(workspace.join("marker"), "independent read").unwrap();
        let later = agent
            .prompt("independent graph", std::future::pending(), |_| Ok(()))
            .await
            .unwrap();
        assert_eq!(later.id, turn.id + 1);
        assert_eq!(later.outcome, Outcome::Completed);
        let [record] = later.tool_records.as_slice() else {
            panic!("expected one independent batch")
        };
        assert_eq!(record.call.id, "independent-read");
        let output = record.output.as_ref().unwrap();
        assert!(
            !output.is_error && output.content.contains("independent read"),
            "{output:?}"
        );
        assert_eq!(store.visible_subagents(&actor).unwrap().len(), 2);

        // Both stable workers are intentionally still addressable. Dropping the
        // router at test end disconnects their wake handles; no second scheduler
        // or hidden child runtime is introduced by Graph execution.
        drop(router);
        let _ = std::fs::remove_dir_all(state_dir);
    }

    #[tokio::test]
    async fn model_agent_replays_the_original_selector_and_committed_history() {
        let directory = crate::test_support::temp_dir("aw-fork-harness");
        let actor = PrincipalId::new("local:fork-model-agent").unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let finish_successor = Arc::new(tokio::sync::Notify::new());
        let accounts = ProviderAccounts::new("local").unwrap();
        accounts
            .register(
                AccountDescriptor::personal(
                    "fixture-account",
                    actor.clone(),
                    "local",
                    ["fixture-model".into()],
                ),
                Arc::new(ForkHistoryProvider {
                    calls: calls.clone(),
                    finish_successor: finish_successor.clone(),
                }),
            )
            .unwrap();
        let identity = accounts
            .select(&actor, "fixture-account", "fixture-model")
            .unwrap()
            .identity()
            .clone();
        let store = SessionStore::open(&directory).unwrap();
        let (parent, branch) = store.create(&actor, "Parent", binding()).unwrap();
        let (_, parent_handle) = store.activate(&actor, &parent.id, &branch.id).unwrap();
        parent_handle
            .begin(TurnStart {
                turn_id: 1,
                prompt: "parent seed".into(),
                identity: identity.clone(),
            }.into())
            .await
            .unwrap();
        parent_handle
            .finish(Turn {
                id: 1,
                prompt: "parent seed".into(),
                answer: "parent answer".into(),
                model: identity.model.clone(),
                profile: identity.account_id.clone(),
                outcome: Outcome::Completed,
                meta: None,
                error: None,
                actor: Some(actor.clone()),
                tool_records: Vec::new(),
                invocations: Vec::new(),
                context_messages: Vec::new(),
                needs_reconciliation: false,
            }.into())
            .await
            .unwrap();
        parent_handle
            .begin(TurnStart {
                turn_id: 2,
                prompt: "active parent turn".into(),
                identity: identity.clone(),
            }.into())
            .await
            .unwrap();

        let parent_binding = store.agent_binding(&actor, &parent.id, &branch.id).unwrap();
        let parent_canonical = parent_binding.canonical_ref();
        let parent_owner = parent_binding.into_execution_binding().unwrap();
        let mut components = aw::agent_lifecycle::fixed_creation_components();
        components[3].component.revision = "none-v1".into();
        let candidate = store
            .host_harness_prepare(
                &actor,
                &parent_canonical,
                "fork-revision",
                aw_control::HarnessDefinition {
                    definition_schema: 1,
                    tools: None,
                    name: "fork".into(),
                    instructions: vec!["Selected child instructions".into()],
                    context: components[0].component.clone(),
                    strategy: components[1].component.clone(),
                    route: components[2].component.clone(),
                    toolset: components[3].component.clone(),
                    components: components.into(),
                    hooks: None,
                    settings: Default::default(),
                    limits: aw_control::HarnessLimits {
                        max_model_rounds: 1,
                        max_tool_calls: 0,
                        max_children: 64,
                        max_depth: 8,
                        max_output_bytes: 4096,
                    },
                },
            )
            .unwrap();
        let config = ServiceConfig::new(
            ToolMode::Off,
            BudgetConfig::default(),
            PathBuf::from("/tmp"),
            None,
        )
        .with_harness_selection(true);
        #[cfg(feature = "web")]
        let config = config.with_child_execution(
            crate::SessionExecution::children(&[
                crate::SessionExecution::InProcess,
                crate::SessionExecution::Process,
            ])
            .unwrap(),
        );
        let service = Service::new(store.clone(), accounts, settings(), config).unwrap();
        service
            .bind_agent_jobs_router(Arc::new(
                aw::agent_jobs::Router::new(
                    store.clone(),
                    actor.clone(),
                    LocalToolLimits::default().jobs.max_retained_jobs,
                )
                .unwrap(),
            ))
            .unwrap();
        let constructor = service.agent_tool();
        assert!(constructor.spec().parameters["properties"]
            .get("harness_revision")
            .is_some());
        #[cfg(feature = "web")]
        {
            assert_eq!(
                constructor.spec().parameters["properties"]["placement"]["enum"],
                json!(["in-process", "process"])
            );
            assert!(constructor
                .validate(&json!({"task":"review","placement":null}))
                .is_err());
        }
        let ctx = ToolContext {
            actor: actor.clone(),
            turn_id: 2,
            call_id: "fork-model-agent-call".into(),
            source: aw_agent_core::ToolSource::trusted_host(),
            effect: ToolEffect::Process,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: identity.clone(),
            scope: Some(InvocationScope {
                session_id: parent.id.clone(),
                branch_id: branch.id.clone(),
            }),
            execution_owner: Some(parent_owner),
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        let args = json!({
            "task":"fork child task",
            "title":"Forked child",
            "background":false,
            "harness_revision":candidate.revision,
            "from":"."
        });
        let definition = store
            .host_harness_get(&actor, &parent_canonical, candidate.revision.as_str())
            .unwrap()
            .definition;
        assert!(aw::agent_lifecycle::prepare_fixed_creation_harness(
            definition.clone(),
            &aw_agent_core::ToolPolicy::default(),
            4096,
            (),
        )
        .is_err());
        for (key, owner, revision) in [
            ("unknown-toolset", "aw.cli", "unavailable-v1"),
            ("foreign-toolset", "other", "read-only-v1"),
        ] {
            let mut invalid = definition.clone();
            let binding = invalid
                .components
                .iter_mut()
                .find(|binding| binding.component == invalid.toolset)
                .unwrap();
            binding.component.owner = owner.into();
            binding.component.revision = revision.into();
            invalid.toolset = binding.component.clone();
            let bad = store
                .host_harness_prepare(&actor, &parent_canonical, key, invalid)
                .unwrap();
            let mut rejected_args = args.clone();
            rejected_args["harness_revision"] = json!(bad.revision);
            #[cfg(feature = "web")]
            {
                rejected_args["placement"] = json!("process");
            }
            assert!(matches!(
                constructor.execute(ctx.clone(), &rejected_args).await,
                Err(Error::Unavailable(_))
            ));
        }
        assert!(store
            .subagents_for_parent(&actor, &parent.id)
            .unwrap()
            .is_empty());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let mut wrong_parent = ctx.clone();
        wrong_parent
            .scope
            .as_mut()
            .unwrap()
            .branch_id
            .push_str("-other");
        assert!(matches!(
            constructor.execute(wrong_parent, &args).await,
            Err(Error::Denied(
                "Agent constructor caller or parent binding changed"
            ))
        ));
        let output = constructor.execute(ctx.clone(), &args).await.unwrap();
        assert!(!output.is_error, "{}", output.content);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let child = store
            .subagents_for_parent(&actor, &parent.id)
            .unwrap()
            .into_iter()
            .next()
            .expect("forked Agent relation");
        let child_binding = store
            .agent_bindings(&actor)
            .unwrap()
            .into_iter()
            .find(|binding| binding.session_id == child.child_session_id)
            .expect("forked Agent binding");
        let child_view = store
            .read_agent_branch_view(&actor, &child_binding.session_id, &child_binding.branch_id)
            .unwrap();
        assert_eq!(child_view.history.turns.len(), 2);
        assert_eq!(child_view.history.turns[0].id, 1);
        assert_eq!(child_view.history.turns[0].prompt, "parent seed");
        assert_eq!(child_view.history.turns[1].id, 2);
        assert_eq!(child_view.history.turns[1].prompt, "fork child task");
        assert_eq!(child_view.history.next_turn_id, 3);
        let root_id = child.delegation_root_id.as_deref().unwrap();
        let allocation = store
            .delegation_child_allocation(&actor, child.delegation_allocation_id.as_deref().unwrap())
            .unwrap();
        assert_eq!(allocation.parent_session_id, parent.id);
        assert_eq!(allocation.parent_branch_id, branch.id);
        assert_eq!(allocation.parent_turn_id, ctx.turn_id);
        assert_eq!(
            allocation.child_session_id.as_deref(),
            Some(child.child_session_id.as_str())
        );
        assert_eq!(allocation.root_id, root_id);
        assert_eq!(allocation.selected_identity.as_ref(), Some(&identity));
        assert_eq!(
            identity.payer,
            aw_agent_core::BillingOwner::User(actor.clone())
        );
        assert_eq!(identity.inference_executor, "local");
        assert_eq!(child.identity, identity);
        assert_eq!(
            child_view.history.turns[1].invocations[0].identity,
            identity
        );
        let root = store.delegation_root(&actor, root_id).unwrap();
        assert_eq!(
            (root.model_attempts_started, root.model_attempts_finished),
            (1, 1)
        );
        assert_eq!((root.input_tokens_known, root.output_tokens_known), (5, 2));

        let mut changed = args.clone();
        changed["from"] = json!(parent_canonical);
        assert!(matches!(
            constructor.execute(ctx.clone(), &changed).await,
            Err(Error::Denied(
                "Agent constructor call identity was reused with changed semantics"
            ))
        ));
        #[cfg(feature = "web")]
        {
            let mut changed = args.clone();
            changed["placement"] = json!("sandboxed-process");
            assert!(matches!(
                constructor.execute(ctx.clone(), &changed).await,
                Err(Error::Denied("child placement not granted"))
            ));
            // Even an explicit choice of the default differs from omission.
            changed["placement"] = json!("in-process");
            assert!(matches!(
                constructor.execute(ctx.clone(), &changed).await,
                Err(Error::Denied(
                    "Agent constructor call identity was reused with changed semantics"
                ))
            ));
        }
        let replay_args = args;
        let turn_ref = format!("{}/t:2", child_binding.canonical_ref());
        assert_eq!(
            store
                .host_harness_for_turn(&actor, &parent_canonical, &turn_ref)
                .unwrap()
                .unwrap()
                .revision,
            candidate.revision.as_str()
        );
        let mut wrong = replay_args.clone();
        wrong["harness_revision"] = json!("different");
        assert!(matches!(
            constructor.execute(ctx.clone(), &wrong).await,
            Err(Error::Denied(_))
        ));
        let replay = constructor
            .execute(ctx.clone(), &replay_args)
            .await
            .unwrap();
        assert!(
            replay
                .content
                .contains("turn=t:2 outcome=ok unchanged\nfork child answer"),
            "{}",
            replay.content
        );
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        // Identical text on a later Input must never change the original constructor result.
        let router = service.agent_jobs_router().unwrap();
        let continuation = aw_tools_adapter::agent_jobs::AgentJobRouter::send(
            router.as_ref(),
            &ToolContext {
                call_id: "continue-fork".into(),
                effect: ToolEffect::Control,
                ..ctx.clone()
            },
            aw_tools_adapter::agent_jobs::AgentJobSend {
                reference: turn_ref.strip_suffix("/t:2").unwrap().to_owned(),
                revision: None,
                text: "fork child task".into(),
            },
        )
        .await
        .unwrap()
        .unwrap();
        assert!(!continuation.is_error, "{}", continuation.content);
        tokio::time::timeout(Duration::from_secs(5), async {
            while calls.load(Ordering::SeqCst) != 2 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let busy = constructor
            .execute(ctx.clone(), &replay_args)
            .await
            .unwrap();
        assert!(busy.content.contains(" agent running "), "{}", busy.content);
        assert!(
            busy.content
                .contains("turn=t:2 outcome=ok unchanged\nfork child answer"),
            "{}",
            busy.content
        );
        finish_successor.notify_one();
        tokio::time::timeout(Duration::from_secs(5), async {
            while store
                .agent_branch_activity(&actor, &child_binding.session_id, &child_binding.branch_id)
                .unwrap()
                .has_active_run
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        // A new call needs the account. Observing the original result does not.
        service.inner.accounts.revoke("fixture-account").unwrap();
        let mut fresh = ctx.clone();
        fresh.call_id = "another-fork".into();
        assert!(matches!(
            constructor.execute(fresh, &replay_args).await,
            Err(Error::Denied(
                "provider account or model not permitted; no fallback was used"
            ))
        ));
        let idle = constructor.execute(ctx, &replay_args).await.unwrap();
        assert!(idle.content.contains(" agent idle "), "{}", idle.content);
        assert!(
            idle.content
                .contains("turn=t:2 outcome=ok unchanged\nfork child answer"),
            "{}",
            idle.content
        );
        let root = store.delegation_root(&actor, root_id).unwrap();
        assert_eq!(
            (
                root.children_created,
                root.model_attempts_started,
                root.model_attempts_finished
            ),
            (1, 2, 2)
        );
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        drop(service);
        drop(store);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[tokio::test]
    async fn lost_child_observer_recovers_only_the_original_answer_after_restart() -> Result<()> {
        let directory = crate::test_support::temp_dir("child-recovery");
        let actor = PrincipalId::new("local:child-recovery")?;
        let calls = Arc::new(AtomicUsize::new(0));
        let config = || {
            ServiceConfig::new(
                ToolMode::Off,
                BudgetConfig::default(),
                directory.clone(),
                None,
            )
        };
        let args = json!({"task":"research task"});
        let (ctx, child, pending) = {
            let accounts = ProviderAccounts::new("local")?;
            accounts.register(
                AccountDescriptor::personal(
                    "fixture-account",
                    actor.clone(),
                    "local",
                    ["fixture-model".into()],
                ),
                Arc::new(EchoProvider {
                    calls: calls.clone(),
                }),
            )?;
            let identity = accounts
                .select(&actor, "fixture-account", "fixture-model")?
                .identity()
                .clone();
            let store = SessionStore::open(&directory)?;
            let (parent, branch) = store.create(&actor, "parent", binding())?;
            let (_, journal) = store.activate(&actor, &parent.id, &branch.id)?;
            journal
                .begin(TurnStart {
                    turn_id: 1,
                    prompt: "delegate".into(),
                    identity: identity.clone(),
                }.into())
                .await?;
            let ctx = ToolContext {
                effect: ToolEffect::Process,
                execution_owner: Some(
                    store
                        .agent_binding(&actor, &parent.id, &branch.id)?
                        .into_execution_binding()?,
                ),
                scope: journal.invocation_scope()?,
                ..policy_read_context(identity.clone())
            };
            let service = Service::new(store.clone(), accounts, settings(), config())?;
            service.bind_agent_jobs_router(Arc::new(aw::agent_jobs::Router::new(
                store.clone(),
                actor.clone(),
                8,
            )?))?;
            let args = service.validate_agent_args(&args)?;
            let fingerprint = service.agent_constructor_fingerprint(&ctx, &args)?;
            let mut child = service
                .prepare(
                    &ctx,
                    args.task,
                    None,
                    ChildRole::Agent {
                        mode: SubagentMode::Foreground,
                        fingerprint: &fingerprint,
                        #[cfg(feature = "web")]
                        placement: args.placement.as_deref(),
                        selection: Default::default(),
                    },
                )
                .await?;
            let live = service.attach_stable_agent_runtime(&child)?;
            live.owner.submit_bound_text_from(
                &child.agent,
                &child.task,
                aw_agent_core::input_history::Source::new(
                    aw_agent_core::input_history::Origin::Agent,
                ),
            )?;
            Service::run_stable_claimed_turn(&mut child, &live.owner, CancellationToken::new())
                .await?;

            // Lose the worker with a later provider intent and an unclaimed
            // continuation. Neither can substitute for the constructor Turn.
            let input = live.owner.submit_bound_text(&child.agent, "unfinished")?;
            store.actor_input_transition(
                &actor,
                &input.admission,
                aw_store::InputAdmissionState::Accepted,
                aw_store::InputAdmissionState::Dispatching,
            )?;
            let (_, session, branch, _, _) = live.owner.bound_peer_scope();
            let (_, next) = store.activate(&actor, session, branch)?;
            next.begin(TurnStart {
                turn_id: 2,
                prompt: "unfinished".into(),
                identity: identity.clone(),
            }.into())
            .await?;
            next.with_delegation_budget(child.info.delegation_root_id.clone().unwrap())
                .start_invocation(2, aw_agent_core::InvocationStart::new(1, identity, None)?)
                .await?
                .require_commit()?;
            let pending = live.owner.jobs_queue_text_from_parent(
                &ToolContext {
                    call_id: "later".into(),
                    effect: ToolEffect::Control,
                    ..ctx.clone()
                },
                &live.canonical_ref,
                None,
                "wait for inspection",
            )?;
            live.router
                .clear_live_owner_if(&live.canonical_ref, &live.owner)?;
            (ctx, child.info, pending)
        };
        for _ in 0..2 {
            let store = SessionStore::open(&directory)?;
            let other = PrincipalId::new("local:other")?;
            assert!(store
                .inspect_interrupted_subagent(&other, &child.id)
                .is_err());
            let held = store.inspect_interrupted_subagent(&actor, &child.id)?;
            assert!(matches!(
                held.unsettled_input,
                Some((_, 2, aw_store::InputAdmissionState::Dispatching))
            ));
            assert_eq!(held.outstanding.as_slice(), std::slice::from_ref(&pending));
            assert_eq!(held.unsettled_attempts, [(2, 1)]);
            let last = held.last_turn.unwrap();
            assert_eq!(last.status, aw_store::TurnStatus::Interrupted);
            assert!(last.provider_dispatch_unknown);
            assert_eq!(
                Some(&held.allocation_id),
                child.delegation_allocation_id.as_ref()
            );
            let root = store.delegation_root(&actor, &held.root_id)?;
            assert_eq!(root.active_children, 0);
            assert_eq!(root.model_attempts_started, 2);
            assert_eq!(root.model_attempts_finished, 1);
            let (binding, _) = store.agent_constructor_child(&actor, &child.id)?;
            assert!(store
                .live_delegation(&actor, &binding.session_id, &binding.branch_id)
                .is_err());
            assert!(store.mark_subagent_running(&actor, &child.id).is_err());
            // No provider registration or router exists in the new owner.
            let service =
                Service::new(store, ProviderAccounts::new("local")?, settings(), config())?;
            let replay = service.agent_tool().execute(ctx.clone(), &args).await?;
            assert!(replay.content.contains("delegation=interrupted"));
            assert!(replay
                .content
                .contains("turn=t:1 outcome=ok unchanged\nchild answer"));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[tokio::test]
    async fn stable_agent_survives_initial_turn_continues_and_closes_without_reallocation() {
        let state_dir = std::env::temp_dir().join(format!(
            "aw-stable-agent-{}-{}",
            std::process::id(),
            unix_micros()
        ));
        aw_platform::ensure_private_dir(&state_dir).unwrap();
        use aw_agent_core::budget::{ChatBudget, ChatLimit, ChatScope, Period};

        let actor = PrincipalId::new("local:stable-agent").unwrap();
        let participant = PrincipalId::new("local:child-participant").unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(EchoProvider {
            calls: calls.clone(),
        });
        let accounts = ProviderAccounts::new("local").unwrap();
        for (id, owner) in [("fixture-account", &actor), ("participant", &participant)] {
            accounts
                .register(
                    AccountDescriptor::personal(
                        id,
                        owner.clone(),
                        "local",
                        ["fixture-model".into()],
                    ),
                    provider.clone(),
                )
                .unwrap();
        }
        let selection = accounts
            .select(&actor, "fixture-account", "fixture-model")
            .unwrap();
        let identity = selection.identity().clone();

        let store = SessionStore::open(&state_dir).unwrap();
        let mut rules = [ChatBudget {
            scope: ChatScope::Session,
            id: None,
            workspace: None,
            default: false,
            limit: ChatLimit::Attempts(16),
            period: Period::Total,
        }];
        let budget = store
            .install_bounded_chat_budgets(&rules, Default::default())
            .unwrap();
        let (parent, branch) = store.create(&actor, "Parent", binding()).unwrap();
        let (_, handle) = store.activate(&actor, &parent.id, &branch.id).unwrap();
        handle
            .begin(TurnStart {
                turn_id: 1,
                prompt: "parent secret text".into(),
                identity: identity.clone(),
            }.into())
            .await
            .unwrap();

        let parent_binding = store.agent_binding(&actor, &parent.id, &branch.id).unwrap();
        let parent_owner = parent_binding.into_execution_binding().unwrap();

        let service = Service::new(
            store.clone(),
            accounts,
            settings(),
            ServiceConfig::new(
                ToolMode::Off,
                BudgetConfig::new(32, 4, 4, 1, 3600).unwrap(),
                PathBuf::from("/tmp"),
                None,
            ),
        )
        .unwrap();
        let router = Arc::new(
            aw::agent_jobs::Router::new(
                store.clone(),
                actor.clone(),
                LocalToolLimits::default().jobs.max_retained_jobs,
            )
            .unwrap(),
        );
        let constructor = service.agent_tool();

        let constructor_ctx = ToolContext {
            actor: actor.clone(),
            turn_id: 1,
            call_id: "create-stable-agent".into(),
            source: aw_agent_core::ToolSource::trusted_host(),
            effect: ToolEffect::Process,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: identity.clone(),
            scope: Some(InvocationScope {
                session_id: parent.id.clone(),
                branch_id: branch.id.clone(),
            }),
            execution_owner: Some(parent_owner.clone()),
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        let args = json!({"task":"research task","title":"Stable child","background":false});
        assert!(matches!(
            constructor.execute(constructor_ctx.clone(), &args).await,
            Err(Error::Denied(
                "stable agent constructor requires the live Agent jobs router"
            ))
        ));
        assert!(store
            .subagents_for_parent(&actor, &parent.id)
            .unwrap()
            .is_empty());
        service.bind_agent_jobs_router(router.clone()).unwrap();
        let output = constructor
            .execute(constructor_ctx.clone(), &args)
            .await
            .unwrap();
        assert!(!output.is_error, "{}", output.content);
        let canonical = output
            .content
            .split_whitespace()
            .next()
            .expect("compact Agent receipt")
            .to_owned();
        assert!(canonical.starts_with("/d:"));
        assert!(output.content.contains(" agent idle "));
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let replay = constructor
            .execute(
                constructor_ctx.clone(),
                &json!({
                    "task":"research task",
                    "title":"Stable child",
                    "background":false
                }),
            )
            .await
            .unwrap();
        assert!(!replay.is_error, "{}", replay.content);
        assert!(replay.content.starts_with(&canonical));
        assert!(replay.content.contains(" unchanged"));
        assert!(replay.content.contains("child answer"));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "constructor replay must not pay for another child Turn"
        );
        assert!(constructor
            .execute(
                constructor_ctx,
                &json!({
                    "task":"changed task under same call id",
                    "title":"Stable child",
                    "background":false
                }),
            )
            .await
            .is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let relations = store.subagents_for_parent(&actor, &parent.id).unwrap();
        assert_eq!(relations.len(), 1);
        assert_eq!(relations[0].state, "running");
        let child_session = relations[0].child_session_id.clone();
        let child_binding = store
            .agent_bindings(&actor)
            .unwrap()
            .into_iter()
            .find(|binding| binding.session_id == child_session)
            .unwrap();
        assert_eq!(
            format!(
                "/d:{}/i:{}/p:{}/a:{}",
                child_binding.domain_handle,
                child_binding.identity_handle,
                child_binding.project_handle,
                child_binding.agent_handle,
            ),
            canonical
        );
        assert_eq!(
            store
                .open(&actor, &child_session, &child_binding.branch_id)
                .unwrap()
                .view()
                .unwrap()
                .history
                .turns
                .len(),
            1
        );

        // The budget wrapper preserves the original child's harness authority
        // gate before any context projection or model attempt reservation.
        let child_journal = store
            .activate(&actor, &child_session, &child_binding.branch_id)
            .unwrap()
            .1
            .with_delegation_budget(relations[0].delegation_root_id.clone().unwrap());
        child_journal
            .validate_context(aw_agent_core::ContextCheck::Proposed { identity: &identity, prompt: "child continuation", harness: None })
            .await
            .unwrap();
        // Session Submit alone must not release child context without its admitted segment.
        let selected = service
            .inner
            .accounts
            .select(&participant, "participant", "fixture-model")
            .unwrap();
        store
            .set_session_participation(
                &actor,
                &child_session,
                &participant,
                aw_store::SessionParticipationPermissions {
                    view: true,
                    submit: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(matches!(
            child_journal
                .validate_context(aw_agent_core::ContextCheck::Segment(selected.identity(), None))
                .await,
            Err(Error::Denied(_))
        ));
        assert!(matches!(
            child_journal
                .prepare_context(aw_agent_core::ContextRead::Segment(selected.identity(), None))
                .await,
            Err(Error::Denied(_))
        ));
        let prepared_context = child_journal
            .prepare_context(aw_agent_core::ContextRead::Segment(&identity, None))
            .await
            .unwrap();
        assert!(prepared_context.blocks.is_empty());
        assert!(prepared_context.capture.is_some());
        let inherited_pin = aw_agent_core::HarnessExecutionPin {
            revision: "hrev_parent".into(),
            digest: "0".repeat(64),
            binding_revision: 1,
        };
        assert!(matches!(
            child_journal
                .validate_context(aw_agent_core::ContextCheck::Proposed { identity: &identity, prompt: "child continuation", harness: Some(&inherited_pin) })
                .await,
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            child_journal
                .begin(aw_agent_core::TurnAdmission::from(TurnStart {
                        turn_id: 2,
                        prompt: "child continuation".into(),
                        identity: identity.clone(),
                    }).with_harness(Some(inherited_pin)).with_context(prepared_context.capture, Some(aw_agent_core::ContextProjection::new(Vec::new()).unwrap())).unwrap())
                .await,
            Err(Error::Conflict(_))
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 1);

        let child_wake_ctx = ToolContext {
            actor: actor.clone(),
            turn_id: 1,
            call_id: "event-wake-recipient".into(),
            source: aw_agent_core::ToolSource::trusted_host(),
            effect: ToolEffect::Control,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: identity.clone(),
            scope: Some(InvocationScope {
                session_id: child_session.clone(),
                branch_id: child_binding.branch_id.clone(),
            }),
            execution_owner: Some(
                AgentExecutionBinding::from_trusted_host(
                    canonical.clone(),
                    child_session.clone(),
                    child_binding.branch_id.clone(),
                )
                .unwrap(),
            ),
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        let event_recipient = aw_tools_adapter::agent_jobs::AgentJobRouter::wake_recipient(
            router.as_ref(),
            &child_wake_ctx,
        )
        .unwrap()
        .expect("stable child must expose bounded creator wake authority");
        assert_eq!(event_recipient.canonical_ref, canonical);
        fn race<T: Send>(run: impl Fn(usize) -> T + Sync) -> (T, T) {
            let barrier = std::sync::Barrier::new(2);
            let attempt = |i| {
                barrier.wait();
                run(i)
            };
            std::thread::scope(|scope| {
                let first = scope.spawn(|| attempt(0));
                let second = scope.spawn(|| attempt(1));
                (first.join().unwrap(), second.join().unwrap())
            })
        }

        let event_source = format!("{}/t:1/j:event-source", parent_owner.canonical_ref());
        let runtime = tokio::runtime::Handle::current();
        let events = [
            (
                aw_tools::job_event::JobEventKind::Result,
                aw_tools::job_event::JobWakeMode::Auto,
            ),
            (
                aw_tools::job_event::JobEventKind::Settled,
                aw_tools::job_event::JobWakeMode::Queue,
            ),
        ];
        let (result, settled) = race(|i| {
            let (event, mode) = events[i];
            runtime.block_on(aw_tools_adapter::agent_jobs::AgentJobRouter::admit_event(
                router.as_ref(),
                aw_tools::job_event::JobEventDelivery {
                    source_ref: event_source.clone(),
                    event,
                    event_rev: 11,
                    recipient_ref: canonical.clone(),
                    recipient_authority_ref: event_recipient.authority_ref.clone(),
                    subscription_generation: 7,
                    mode,
                },
            ))
        });
        result.unwrap();
        settled.unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let settled = store
                    .branches(&actor, &child_session)
                    .unwrap()
                    .into_iter()
                    .find(|branch| branch.id == child_binding.branch_id)
                    .is_some_and(|branch| branch.active_run.is_none());
                if settled && calls.load(Ordering::SeqCst) == 2 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            store
                .open(&actor, &child_session, &child_binding.branch_id)
                .unwrap()
                .view()
                .unwrap()
                .history
                .turns
                .len(),
            2
        );
        let event_queue = store.actor_queue_list(&actor, &child_session).unwrap();
        assert_eq!(
            event_queue
                .iter()
                .filter(|fact| fact.request.request_id.starts_with("jc_"))
                .count(),
            1,
            "same-checkpoint result+settled with one effective queue mode must coalesce to one continuation"
        );
        let after_event_root = store
            .delegation_root(
                &actor,
                relations[0]
                    .delegation_root_id
                    .as_deref()
                    .expect("stable Agent delegation root"),
            )
            .unwrap();
        assert_eq!(after_event_root.model_attempts_started, 2);
        assert_eq!(after_event_root.model_attempts_finished, 2);

        // A post-cutover accepted EventInput must reach the original
        // child Turn through its BudgetJournal, preserving causality and
        // the same delegation attempt budget.
        let subject = aw_tools::event_subject::EventSubject::from_resource_ref(
            parent_owner.canonical_ref(),
            "#fixture_wake",
        )
        .unwrap()
        .into_string();
        let child_result =
            aw_tools::event_subject::EventSubject::from_resource_ref(&canonical, "result")
                .unwrap()
                .into_string();
        let aw_store::EventReadOutcome::Page(before) = store
            .events_read_page(&actor, &child_result, aw_store::EventReadAfter::Now, 16)
            .unwrap()
        else {
            panic!("expected current child Event cursor")
        };
        let aw_store::EventReadOutcome::Page(source_before) = store
            .events_read_page(&actor, &subject, aw_store::EventReadAfter::Now, 16)
            .unwrap()
        else {
            panic!("expected current source Event cursor")
        };
        store
            .events_subscribe(&actor, &subject, &canonical, true)
            .unwrap();
        let aw_store::EventPublishOutcome::Published(published) = store
            .events_publish(&actor, parent_owner.canonical_ref(), "#fixture_wake", None)
            .unwrap()
        else {
            panic!("expected source Event")
        };
        let aw_store::EventReadOutcome::Page(source) = store
            .events_read_page(
                &actor,
                &subject,
                aw_store::EventReadAfter::Checkpoint(source_before.next),
                16,
            )
            .unwrap()
        else {
            panic!("expected factual source Event")
        };
        let [source_event] = source.events.as_slice() else {
            panic!("expected one source Event")
        };
        assert_eq!(source_event.event_rev, published.event_rev);
        assert_eq!(source_event.causal_root, None);
        let rule = store
            .event_wake_rules(&actor, &canonical, None, 16)
            .unwrap()
            .into_iter()
            .find(|rule| rule.subject == subject)
            .unwrap();
        let live = router.host_live_owner(&canonical).unwrap();
        let epoch = live.bound_peer_scope().4;
        let delivered = store.deliver_event_wake_window(&rule, 16, epoch).unwrap();
        assert_eq!(delivered.accepted, 1);
        let [delivery_id] = delivered.ready_inputs.as_slice() else {
            panic!("expected one accepted EventInput")
        };
        let mut ready = Vec::new();
        store
            .reconcile_event_wake(
                &actor,
                &rule,
                16,
                epoch,
                || Ok(()),
                |input| {
                    ready.push(input.clone());
                    Ok(())
                },
            )
            .unwrap();
        let [wake] = ready.as_slice() else {
            panic!("expected one native Queue projection")
        };
        assert_eq!(&wake.delivery_id, delivery_id);
        let changed = aw_store::EventReadyInput {
            payload: "changed payload".into(),
            ..wake.clone()
        };
        assert!(matches!(
            live.admit_ready_event_input(&changed),
            Err(Error::Denied(
                "Queue projection differs from original EventInput"
            ))
        ));
        let wrong_source = aw_store::EventReadyInput {
            source_ref: canonical.clone(),
            ..wake.clone()
        };
        assert!(matches!(
            live.admit_ready_event_input(&wrong_source),
            Err(Error::Denied(
                "Queue projection differs from original EventInput"
            ))
        ));
        let (first, second) = race(|_| live.admit_ready_event_input(wake).unwrap());
        assert_eq!(first.0, second.0);
        assert_ne!(first.1, second.1);
        let fact = store
            .actor_queue_fact(&actor, &child_session, delivery_id)
            .unwrap();
        assert!(matches!(
            store.actor_queue_update(
                &actor,
                &child_session,
                delivery_id,
                fact.request.writer_epoch,
                fact.revision,
                &changed.payload,
                0,
            ),
            Err(Error::Denied("accepted EventInput cannot be edited"))
        ));
        assert!(matches!(
            live.admit_ready_event_input(&changed),
            Err(Error::Denied(
                "EventInput queue identity reused with changed semantics"
            ))
        ));
        router.wake_live_if_supported(&canonical).unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let settled = store
                    .actor_queue_fact(&actor, &child_session, &first.0.request_id)
                    .unwrap()
                    .state
                    == aw_store::QueueState::Settled;
                if settled && calls.load(Ordering::SeqCst) == 3 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let aw_store::EventReadOutcome::Page(after) = store
            .events_read_page(
                &actor,
                &child_result,
                aw_store::EventReadAfter::Checkpoint(before.next),
                16,
            )
            .unwrap()
        else {
            panic!("expected child result Event")
        };
        assert_eq!(after.events.len(), 1);
        let result = &after.events[0];
        assert_eq!(result.turn, Some(3));
        assert_eq!(result.causal_hop, published.causal_hop + 1);
        // Fresh publication has its own root; read the factual source
        // Event ID rather than deriving a different opaque identity.
        assert_eq!(
            result.causal_root.as_deref(),
            Some(source_event.id.as_str())
        );
        assert_eq!(
            store
                .open(&actor, &child_session, &child_binding.branch_id)
                .unwrap()
                .view()
                .unwrap()
                .history
                .turns
                .len(),
            3
        );
        let after_typed_event = store
            .delegation_root(&actor, relations[0].delegation_root_id.as_deref().unwrap())
            .unwrap();
        assert_eq!(after_typed_event.model_attempts_started, 3);
        assert_eq!(after_typed_event.model_attempts_finished, 3);

        let discarded = aw_store::ActorQueueRequest {
            request_id: format!("jc_{}", "a".repeat(64)),
            message_id: 0,
            ..event_queue
                .into_iter()
                .find(|fact| fact.request.request_id.starts_with("jc_"))
                .unwrap()
                .request
        };
        let body = "discard before dispatch";
        // A plain Queue write must not squat on the ID or skip its reservation.
        assert!(matches!(
            store.actor_queue_enqueue_minted(&actor, discarded.clone(), body),
            Err(Error::Denied(
                "continuation Queue identity requires original projection"
            ))
        ));
        // The original projection can still take this exact ID. The
        // direct-parent send below must be able to reuse the final slot.
        assert!(
            store
                .actor_queue_admit_continuation(&actor, discarded.clone(), body, None)
                .unwrap()
                .1
        );
        let deleted = store
            .actor_queue_delete(
                &actor,
                &child_session,
                &discarded.request_id,
                discarded.writer_epoch,
            )
            .unwrap();
        assert_eq!(deleted.state, aw_store::QueueState::Deleted);
        assert_eq!(
            store
                .actor_queue_admit_continuation(&actor, discarded, body, None)
                .unwrap(),
            (deleted, false)
        );

        let send_ctx = ToolContext {
            actor: actor.clone(),
            turn_id: 1,
            call_id: "continue-stable-agent".into(),
            source: aw_agent_core::ToolSource::trusted_host(),
            effect: ToolEffect::Control,
            execution_site: "local".into(),
            cancellation: CancellationToken::new(),
            result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
            identity: identity.clone(),
            scope: Some(InvocationScope {
                session_id: parent.id.clone(),
                branch_id: branch.id.clone(),
            }),
            execution_owner: Some(parent_owner.clone()),
            resource_domain: None,
            execution_scope: None,
            live_step_gate: None,
        };
        let rejected = aw_tools_adapter::agent_jobs::AgentJobRouter::send(
            router.as_ref(),
            &send_ctx,
            aw_tools_adapter::agent_jobs::AgentJobSend {
                reference: format!("{canonical}/t:1"),
                revision: None,
                text: "not a steer".into(),
            },
        )
        .await;
        assert!(matches!(
            rejected,
            Err(Error::Denied(
                "jobs_send requires an Agent root, not a Turn"
            ))
        ));
        let allowed = budget.rules().unwrap();
        rules[0].limit = ChatLimit::Attempts(0);
        let blocked = budget.update_limits(&allowed, &rules).unwrap();
        let send = aw_tools_adapter::agent_jobs::AgentJobRouter::send(
            router.as_ref(),
            &send_ctx,
            aw_tools_adapter::agent_jobs::AgentJobSend {
                reference: canonical.clone(),
                revision: None,
                text: "continue child".into(),
            },
        )
        .await
        .unwrap()
        .unwrap();
        assert!(!send.is_error, "{}", send.content);
        assert_eq!(send.content, format!("{canonical} agent input=submitted"));
        // The original allocation has one slot, but the Session has none.
        // Restore the allowance without another parent send or constructor.
        let pending = live
            .queue_list()
            .unwrap()
            .into_iter()
            .find(|fact| fact.state == aw_store::QueueState::Pending)
            .unwrap();
        assert!(pending.request.request_id.starts_with("jc_"));
        assert!(pending.claim.is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        budget.update_limits(&blocked, &allowed).unwrap();

        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let settled = store
                    .branches(&actor, &child_session)
                    .unwrap()
                    .into_iter()
                    .find(|branch| branch.id == child_binding.branch_id)
                    .is_some_and(|branch| branch.active_run.is_none());
                if settled
                    && calls.load(Ordering::SeqCst) == 4
                    && live.queue_fact(&pending.request.request_id).unwrap().state
                        == aw_store::QueueState::Settled
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 4);
        assert_eq!(
            store
                .open(&actor, &child_session, &child_binding.branch_id)
                .unwrap()
                .view()
                .unwrap()
                .history
                .turns
                .len(),
            4
        );
        let aw_store::EventReadOutcome::Page(manual) = store
            .events_read_page(
                &actor,
                &child_result,
                aw_store::EventReadAfter::Checkpoint(after.next),
                16,
            )
            .unwrap()
        else {
            panic!("expected manual child result Event")
        };
        assert_eq!(manual.events.len(), 1);
        assert_eq!(manual.events[0].turn, Some(4));
        assert_eq!(manual.events[0].causal_root, None);
        assert_eq!(manual.events[0].causal_hop, 0);
        let relations_after = store.subagents_for_parent(&actor, &parent.id).unwrap();
        assert_eq!(relations_after.len(), 1);
        assert_eq!(relations_after[0].child_session_id, child_session);
        assert_eq!(relations_after[0].state, "running");
        let root_id = relations_after[0]
            .delegation_root_id
            .as_deref()
            .expect("stable Agent must remain inside one delegation root")
            .to_owned();
        let root = store.delegation_root(&actor, &root_id).unwrap();
        assert_eq!(
            root.active_children, 1,
            "idle long-lived Agent still owns one bounded active-child slot"
        );
        assert_eq!(
            root.model_attempts_started, 4,
            "initial Turn, legacy wake, typed EventInput and manual continuation each consume one paid-attempt slot"
        );
        assert_eq!(root.model_attempts_finished, 4);
        assert_eq!(
            root.calls_without_complete_usage, 0,
            "fixture provider reports complete usage for every child Turn"
        );

        let fork = store
            .fork(
                &actor,
                &child_session,
                "history-only",
                &store.agent_get(&actor, &canonical).unwrap().history_head,
            )
            .unwrap();
        let fork_binding = store
            .agent_binding(&actor, &child_session, &fork.id)
            .unwrap();
        let fork_ref = format!(
            "/d:{}/i:{}/p:{}/a:{}",
            fork_binding.domain_handle,
            fork_binding.identity_handle,
            fork_binding.project_handle,
            fork_binding.agent_handle
        );
        let fork_before = store.agent_get(&actor, &fork_ref).unwrap();
        assert!(matches!(
            store.subagent_for_child_branch(&actor, &child_session, &fork.id),
            Err(Error::Denied(_))
        ));
        let cancel_ctx = ToolContext {
            call_id: "close-stable-agent".into(),
            ..send_ctx
        };
        let close = aw_tools_adapter::agent_jobs::AgentJobRouter::cancel(
            router.as_ref(),
            &cancel_ctx,
            aw_tools_adapter::agent_jobs::AgentJobCancel {
                reference: canonical.clone(),
                revision: None,
            },
        )
        .await
        .unwrap()
        .unwrap();
        assert!(close.content.contains(" agent closing "));

        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let relation = store
                    .subagent_for_child_session(&actor, &child_session)
                    .unwrap()
                    .unwrap();
                if relation.state != "running" {
                    assert_eq!(relation.state, "cancelled");
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();

        let get = aw_tools_adapter::agent_jobs::AgentJobRouter::get(
            router.as_ref(),
            &ToolContext {
                actor: actor.clone(),
                turn_id: 1,
                call_id: "observe-closed-agent".into(),
                source: aw_agent_core::ToolSource::trusted_host(),
                effect: ToolEffect::Read,
                execution_site: "local".into(),
                cancellation: CancellationToken::new(),
                result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
                identity,
                scope: Some(InvocationScope {
                    session_id: parent.id,
                    branch_id: branch.id,
                }),
                execution_owner: Some(parent_owner),
                resource_domain: None,
                execution_scope: None,
                live_step_gate: None,
            },
            aw_tools_adapter::agent_jobs::AgentJobGet {
                reference: canonical,
                revision: None,
                wait_ms: 0,
            },
        )
        .await
        .unwrap()
        .unwrap();
        assert!(get.content.contains(" agent closed "));
        // The terminal no-op belongs to the original child, not every Agent in its Session.
        let unchanged = aw_tools_adapter::agent_jobs::AgentJobRouter::cancel(
            router.as_ref(),
            &cancel_ctx,
            aw_tools_adapter::agent_jobs::AgentJobCancel {
                reference: format!("a:{}", child_binding.agent_handle),
                revision: None,
            },
        )
        .await;
        let fork_close = aw_tools_adapter::agent_jobs::AgentJobRouter::cancel(
            router.as_ref(),
            &cancel_ctx,
            aw_tools_adapter::agent_jobs::AgentJobCancel {
                reference: fork_ref.clone(),
                revision: None,
            },
        )
        .await;
        assert!(unchanged.unwrap().unwrap().content.ends_with(" unchanged"));
        assert!(matches!(fork_close, Err(Error::Denied(_))));
        assert_eq!(store.agent_get(&actor, &fork_ref).unwrap(), fork_before);
        let closed_root = store.delegation_root(&actor, &root_id).unwrap();
        assert_eq!(
            closed_root.active_children, 0,
            "whole-Agent close releases exactly the retained child slot"
        );
        assert_eq!(closed_root.model_attempts_started, 4);
        assert_eq!(closed_root.model_attempts_finished, 4);
    }

    #[tokio::test]
    async fn stable_agent_close_cancels_an_active_turn_before_worker_settlement() {
        struct BlockingProvider {
            started: Arc<AtomicBool>,
        }
        impl Provider for BlockingProvider {
            fn invoke<'a>(
                &'a self,
                call: ModelCall<'a>,
                _: &'a mut ModelOutput<'_>,
            ) -> ModelFuture<'a> {
                let messages = call.request().messages();
                let model = call.request().model();
                Box::pin(async move {
                    assert_eq!(model, "fixture-model");
                    assert!(messages
                        .iter()
                        .any(|message| message.content == "blocking task"));
                    self.started.store(true, Ordering::SeqCst);
                    std::future::pending().await
                })
            }
        }

        let state_dir = std::env::temp_dir().join(format!(
            "aw-stable-agent-close-{}-{}",
            std::process::id(),
            unix_micros()
        ));
        aw_platform::ensure_private_dir(&state_dir).unwrap();
        let actor = PrincipalId::new("local:stable-agent-close").unwrap();
        let started = Arc::new(AtomicBool::new(false));
        let accounts = ProviderAccounts::new("local").unwrap();
        accounts
            .register(
                AccountDescriptor::personal(
                    "fixture-account",
                    actor.clone(),
                    "local",
                    ["fixture-model".into()],
                ),
                Arc::new(BlockingProvider {
                    started: started.clone(),
                }),
            )
            .unwrap();
        let identity = accounts
            .select(&actor, "fixture-account", "fixture-model")
            .unwrap()
            .identity()
            .clone();

        let store = SessionStore::open(&state_dir).unwrap();
        let (parent, branch) = store.create(&actor, "Parent", binding()).unwrap();
        let (_, handle) = store.activate(&actor, &parent.id, &branch.id).unwrap();
        handle
            .begin(TurnStart {
                turn_id: 1,
                prompt: "parent secret text".into(),
                identity: identity.clone(),
            }.into())
            .await
            .unwrap();
        let parent_binding = store.agent_binding(&actor, &parent.id, &branch.id).unwrap();
        let parent_owner = parent_binding.into_execution_binding().unwrap();

        let service = Service::new(
            store.clone(),
            accounts,
            settings(),
            ServiceConfig::new(
                ToolMode::Off,
                BudgetConfig::default(),
                PathBuf::from("/tmp"),
                None,
            ),
        )
        .unwrap();
        let router = Arc::new(
            aw::agent_jobs::Router::new(
                store.clone(),
                actor.clone(),
                LocalToolLimits::default().jobs.max_retained_jobs,
            )
            .unwrap(),
        );
        service.bind_agent_jobs_router(router.clone()).unwrap();
        let output = service
            .agent_tool()
            .execute(
                ToolContext {
                    actor: actor.clone(),
                    turn_id: 1,
                    call_id: "create-blocking-stable-agent".into(),
                    source: aw_agent_core::ToolSource::trusted_host(),
                    effect: ToolEffect::Process,
                    execution_site: "local".into(),
                    cancellation: CancellationToken::new(),
                    result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
                    identity: identity.clone(),
                    scope: Some(InvocationScope {
                        session_id: parent.id.clone(),
                        branch_id: branch.id.clone(),
                    }),
                    execution_owner: Some(parent_owner.clone()),
                    resource_domain: None,
                    execution_scope: None,
                    live_step_gate: None,
                },
                &json!({
                    "task":"blocking task",
                    "title":"Blocking child",
                    "background":true
                }),
            )
            .await
            .unwrap();
        assert!(!output.is_error, "{}", output.content);
        let canonical = output
            .content
            .split_whitespace()
            .next()
            .expect("background Agent receipt")
            .to_owned();
        let child_session = store
            .subagents_for_parent(&actor, &parent.id)
            .unwrap()
            .into_iter()
            .next()
            .expect("blocking child relation")
            .child_session_id;

        tokio::time::timeout(Duration::from_secs(2), async {
            while !started.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("blocking provider must start");

        let close = aw_tools_adapter::agent_jobs::AgentJobRouter::cancel(
            router.as_ref(),
            &ToolContext {
                actor: actor.clone(),
                turn_id: 1,
                call_id: "close-active-stable-agent".into(),
                source: aw_agent_core::ToolSource::trusted_host(),
                effect: ToolEffect::Control,
                execution_site: "local".into(),
                cancellation: CancellationToken::new(),
                result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
                identity,
                scope: Some(InvocationScope {
                    session_id: parent.id,
                    branch_id: branch.id,
                }),
                execution_owner: Some(parent_owner),
                resource_domain: None,
                execution_scope: None,
                live_step_gate: None,
            },
            aw_tools_adapter::agent_jobs::AgentJobCancel {
                reference: canonical,
                revision: None,
            },
        )
        .await
        .unwrap()
        .unwrap();
        assert!(close.content.contains(" agent closing "));

        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let relation = store
                    .subagent_for_child_session(&actor, &child_session)
                    .unwrap()
                    .unwrap();
                if relation.state != "running" {
                    assert_eq!(relation.state, "cancelled");
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("close must cancel the active Turn rather than wait for provider completion");
    }

    #[tokio::test]
    async fn recursive_model_only_child_delegates_to_depth_two_under_same_root() {
        let actor = PrincipalId::new("local:recursive-off").unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let accounts = ProviderAccounts::new("local").unwrap();
        accounts
            .register(
                AccountDescriptor::personal(
                    "fixture-account",
                    actor.clone(),
                    "local",
                    ["fixture-model".into()],
                ),
                Arc::new(RecursiveProvider {
                    calls: calls.clone(),
                }),
            )
            .unwrap();
        let identity = accounts
            .select(&actor, "fixture-account", "fixture-model")
            .unwrap()
            .identity()
            .clone();
        let store = SessionStore::in_memory().unwrap();
        let (parent, branch) = store.create(&actor, "Parent", binding()).unwrap();
        let (_, handle) = store.activate(&actor, &parent.id, &branch.id).unwrap();
        handle
            .begin(TurnStart {
                turn_id: 1,
                prompt: "parent secret text".into(),
                identity: identity.clone(),
            }.into())
            .await
            .unwrap();
        // The real Agent journals its Assistant proposal before the Process
        // tool intent; interrupted-parent fixtures preserve that ordering.
        let mut assistant = Message::text(2, Role::Assistant, "");
        assistant.tool_calls = vec![ToolCall {
            id: "call-recursive-root".into(),
            name: "agent".into(),
            arguments: json!({"task":"level1 task"}),
        }];
        handle
            .append(1, JournalEntry::Assistant { message: assistant })
            .await
            .unwrap();
        handle
            .append(
                1,
                JournalEntry::ToolStarted {
                    record: ToolRecord {
                        authored: None,
                        call: ToolCall {
                            id: "call-recursive-root".into(),
                            name: "agent".into(),
                            arguments: json!({"task":"level1 task"}),
                        },
                        effect: ToolEffect::Process,
                        execution_site: "local".into(),
                        status: ToolStatus::Running,
                        output: None,
                    },
                    source: None,
                },
            )
            .await
            .unwrap();
        let actor_service = actor_owner(&store, &actor, &parent.id, 2);
        let scheduled_retry = aw_store::RetryPolicy {
            max_attempts: 3,
            max_elapsed_ms: Some(60_000),
            ..Default::default()
        };
        let service = Service::new(
            store.clone(),
            accounts,
            settings(),
            ServiceConfig::new(
                ToolMode::Off,
                BudgetConfig::new(4, 2, 8, 2, 3600).unwrap(),
                PathBuf::from("/tmp"),
                None,
            )
            .with_scheduled_retry(scheduled_retry.clone())
            .with_child_actors(actor_service.clone()),
        )
        .unwrap();
        let output = execute_agent_fixture(
            &service,
            ToolContext {
                actor: actor.clone(),
                turn_id: 1,
                call_id: "host-direct".into(),
                source: aw_agent_core::ToolSource::trusted_host(),
                effect: ToolEffect::Process,
                execution_site: "local".into(),
                cancellation: CancellationToken::new(),
                result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
                identity,
                scope: Some(InvocationScope {
                    session_id: parent.id.clone(),
                    branch_id: branch.id.clone(),
                }),
                execution_owner: None,
                resource_domain: None,
                execution_scope: None,
                live_step_gate: None,
            },
            &json!({"task":"level1 task","title":"First child","background":false}),
        )
        .await
        .unwrap();
        assert!(!output.is_error);
        assert!(
            output.content.contains(" agent idle "),
            "{}",
            output.content
        );
        assert!(
            output.content.contains("level1 answer"),
            "{}",
            output.content
        );
        assert_eq!(calls.load(Ordering::SeqCst), 3);

        let first = store
            .subagents_for_parent(&actor, &parent.id)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        assert_eq!(first.depth, Some(1));
        assert_eq!(first.state, "running");
        let second = store
            .subagents_for_parent(&actor, &first.child_session_id)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        assert_eq!(second.depth, Some(2));
        assert_eq!(second.state, "running");
        assert_eq!(second.parent_session_id, first.child_session_id);
        let events = store.commit_events_after(&actor, 0, 512).unwrap();
        for child in [&first, &second] {
            let admission = events
                .iter()
                .find(|event| {
                    event.kind == "llm.attempt_admitted"
                        && event.payload["session_id"] == child.child_session_id
                })
                .unwrap();
            let operation = store
                .durable_operation(&actor, &admission.entity_id)
                .unwrap();
            assert_eq!(operation.retry_policy, scheduled_retry);
        }
        assert_eq!(store.subagent(&actor, &first.id).unwrap().state, "running");
        assert_eq!(store.subagent(&actor, &second.id).unwrap().state, "running");

        assert_eq!(second.delegation_root_id, first.delegation_root_id);
        let root = store
            .delegation_root(&actor, first.delegation_root_id.as_deref().unwrap())
            .unwrap();
        assert_eq!(root.children_created, 2);
        assert_eq!(root.active_children, 2);
        assert_eq!(root.model_attempts_started, 3);
        assert_eq!(root.model_attempts_finished, 3);
        assert_eq!(root.limits.max_depth, 2);
    }

    #[cfg(all(unix, feature = "workspace"))]
    #[tokio::test]
    async fn workspace_child_edits_only_managed_worktree_and_retains_it_for_review() {
        let fixture = GitFixture::new();
        let actor = PrincipalId::new("local:workspace-child").unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let accounts = ProviderAccounts::new("local").unwrap();
        accounts
            .register(
                AccountDescriptor::personal(
                    "fixture-account",
                    actor.clone(),
                    "local",
                    ["fixture-model".into()],
                ),
                Arc::new(WorkspaceToolProvider {
                    calls: calls.clone(),
                }),
            )
            .unwrap();
        let identity = accounts
            .select(&actor, "fixture-account", "fixture-model")
            .unwrap()
            .identity()
            .clone();
        let store = SessionStore::in_memory().unwrap();
        let parent_binding = aw_store::SessionBinding {
            working_directory: fixture.repo.clone(),
            tool_root: fixture.repo.clone(),
            system_prompt: "parent instructions".into(),
            profile_hint: "fixture-account".into(),
            model_hint: "fixture-model".into(),
            destination_fingerprint: "0".repeat(64),
        };
        let (parent, branch) = store.create(&actor, "Parent", parent_binding).unwrap();
        let (_, handle) = store.activate(&actor, &parent.id, &branch.id).unwrap();
        handle
            .begin(TurnStart {
                turn_id: 1,
                prompt: "parent secret text".into(),
                identity: identity.clone(),
            }.into())
            .await
            .unwrap();
        // The real Agent journals its Assistant proposal before the Process
        // tool intent; interrupted-parent fixtures preserve that ordering.
        let mut assistant = Message::text(2, Role::Assistant, "");
        assistant.tool_calls = vec![ToolCall {
            id: "call-subagent-workspace".into(),
            name: "agent".into(),
            arguments: json!({"task":"workspace task"}),
        }];
        handle
            .append(1, JournalEntry::Assistant { message: assistant })
            .await
            .unwrap();
        handle
            .append(
                1,
                JournalEntry::ToolStarted {
                    record: ToolRecord {
                        authored: None,
                        call: ToolCall {
                            id: "call-subagent-workspace".into(),
                            name: "agent".into(),
                            arguments: json!({"task":"workspace task"}),
                        },
                        effect: ToolEffect::Process,
                        execution_site: "local".into(),
                        status: ToolStatus::Running,
                        output: None,
                    },
                    source: None,
                },
            )
            .await
            .unwrap();

        let actor_service =
            actor_owner_for_mode(&store, &actor, &parent.id, 1, ToolMode::Workspace);
        let service = Service::new(
            store.clone(),
            accounts,
            settings(),
            ServiceConfig::new(
                ToolMode::Workspace,
                BudgetConfig::default(),
                fixture.state.clone(),
                Some(fixture.git.clone()),
            )
            .with_child_actors(actor_service.clone()),
        )
        .unwrap();
        let output = execute_agent_fixture(
            &service,
            ToolContext {
                actor: actor.clone(),
                turn_id: 1,
                call_id: "host-direct".into(),
                source: aw_agent_core::ToolSource::trusted_host(),
                effect: ToolEffect::Process,
                execution_site: "local".into(),
                cancellation: CancellationToken::new(),
                result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
                identity,
                scope: Some(InvocationScope {
                    session_id: parent.id.clone(),
                    branch_id: branch.id.clone(),
                }),
                execution_owner: None,
                resource_domain: None,
                execution_scope: None,
                live_step_gate: None,
            },
            &json!({
                "task":"workspace task",
                "title":"Editing child",
                "background":false
            }),
        )
        .await
        .unwrap();
        assert!(!output.is_error);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(!fixture.repo.join("child-created.txt").exists());
        assert_eq!(
            std::fs::read(fixture.repo.join("base.txt")).unwrap(),
            b"parent bytes\\n"
        );

        let relation = store
            .subagents_for_parent(&actor, &parent.id)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        assert_eq!(relation.state, "running");
        assert_eq!(relation.tool_mode, "workspace");
        let execution = store
            .subagent_execution_binding_for_subagent(&actor, &relation.id)
            .unwrap()
            .unwrap();
        assert_eq!(execution.state, "bound");
        assert!(execution.execution_root.starts_with(&fixture.state));
        assert_eq!(
            std::fs::read(execution.execution_root.join("child-created.txt")).unwrap(),
            b"created only in child worktree\\n"
        );
        let (view, _) = store
            .activate(&actor, &relation.child_session_id, "main")
            .unwrap();
        assert_eq!(view.session.binding.tool_root, execution.execution_root);
        assert_eq!(view.history.turns.len(), 1);
        assert_eq!(view.history.turns[0].tool_records.len(), 1);
        assert_eq!(view.history.turns[0].tool_records[0].call.name, "write");
        assert!(view.history.turns[0]
            .tool_records
            .iter()
            .all(|record| record.call.name != "agent" && record.call.name != "bash"));
        assert_eq!(execution.state, "bound");
        assert_eq!(
            store
                .session(&actor, &relation.child_session_id)
                .unwrap()
                .id,
            relation.child_session_id
        );
    }

    #[cfg(all(unix, feature = "workspace"))]
    #[tokio::test]
    async fn read_only_child_advertises_only_read_and_cleans_without_discard() {
        let fixture = GitFixture::new();
        let actor = PrincipalId::new("local:read-only-child").unwrap();
        let accounts = ProviderAccounts::new("local").unwrap();
        accounts
            .register(
                AccountDescriptor::personal(
                    "fixture-account",
                    actor.clone(),
                    "local",
                    ["fixture-model".into()],
                ),
                Arc::new(ReadOnlyToolProvider),
            )
            .unwrap();
        let identity = accounts
            .select(&actor, "fixture-account", "fixture-model")
            .unwrap()
            .identity()
            .clone();
        let store = SessionStore::in_memory().unwrap();
        let parent_binding = aw_store::SessionBinding {
            working_directory: fixture.repo.clone(),
            tool_root: fixture.repo.clone(),
            system_prompt: "parent instructions".into(),
            profile_hint: "fixture-account".into(),
            model_hint: "fixture-model".into(),
            destination_fingerprint: "0".repeat(64),
        };
        let (parent, branch) = store.create(&actor, "Parent", parent_binding).unwrap();
        let (_, handle) = store.activate(&actor, &parent.id, &branch.id).unwrap();
        handle
            .begin(TurnStart {
                turn_id: 1,
                prompt: "delegate".into(),
                identity: identity.clone(),
            }.into())
            .await
            .unwrap();
        // The real Agent journals its Assistant proposal before the Process
        // tool intent; interrupted-parent fixtures preserve that ordering.
        let mut assistant = Message::text(2, Role::Assistant, "");
        assistant.tool_calls = vec![ToolCall {
            id: "call-subagent-read-only".into(),
            name: "agent".into(),
            arguments: json!({"task":"read task"}),
        }];
        handle
            .append(1, JournalEntry::Assistant { message: assistant })
            .await
            .unwrap();
        handle
            .append(
                1,
                JournalEntry::ToolStarted {
                    record: ToolRecord {
                        authored: None,
                        call: ToolCall {
                            id: "call-subagent-read-only".into(),
                            name: "agent".into(),
                            arguments: json!({"task":"read task"}),
                        },
                        effect: ToolEffect::Process,
                        execution_site: "local".into(),
                        status: ToolStatus::Running,
                        output: None,
                    },
                    source: None,
                },
            )
            .await
            .unwrap();
        let service = Service::new(
            store.clone(),
            accounts,
            settings(),
            ServiceConfig::new(
                ToolMode::ReadOnly,
                BudgetConfig::default(),
                fixture.state.clone(),
                Some(fixture.git.clone()),
            ),
        )
        .unwrap();
        let output = execute_agent_fixture(
            &service,
            ToolContext {
                actor: actor.clone(),
                turn_id: 1,
                call_id: "host-direct".into(),
                source: aw_agent_core::ToolSource::trusted_host(),
                effect: ToolEffect::Process,
                execution_site: "local".into(),
                cancellation: CancellationToken::new(),
                result_budget_bytes: aw_agent_core::tool::MAX_TOOL_RESULT_BYTES,
                identity,
                scope: Some(InvocationScope {
                    session_id: parent.id.clone(),
                    branch_id: branch.id.clone(),
                }),
                execution_owner: None,
                resource_domain: None,
                execution_scope: None,
                live_step_gate: None,
            },
            &json!({"task":"read task","background":false}),
        )
        .await
        .unwrap();
        assert!(
            output.content.contains(" agent idle "),
            "{}",
            output.content
        );
        assert!(
            output.content.contains("read-only child answer"),
            "{}",
            output.content
        );
        let relation = store
            .subagents_for_parent(&actor, &parent.id)
            .unwrap()
            .into_iter()
            .next()
            .unwrap();
        assert_eq!(relation.state, "running");
        assert_eq!(relation.tool_mode, "read-only");
        let execution = store
            .subagent_execution_binding_for_subagent(&actor, &relation.id)
            .unwrap()
            .unwrap();
        assert_eq!(execution.state, "bound");
        assert!(execution.execution_root.join("base.txt").exists());
        assert!(store.session(&actor, &relation.child_session_id).is_ok());
    }
}
