//! Private, single-flight Session ports. A stream belongs to one incarnation.
//! No provider continuation, live grant, journal handle or credential crosses it.
use crate::tool::{CapturedToolGrant, ToolBindingAuthority};
use crate::{
    Agent, CancellationToken, Error, HistoryState, JournalFuture, Result, Tool, ToolCall,
    ToolContext, ToolOutput, ToolSpec, TurnRecord as Turn,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{sync::Arc, time::Duration};

mod guest;
pub use crate::agent::specialist::WithSpecialists;
pub use guest::serve;

/// Trusted launch policy. Each open must allocate a private lease, not a
/// reference to another Session's channel.
pub trait SessionExecutor: Send + Sync {
    /// Optional specialization of a reusable host policy for a new Agent.
    /// No lease or process is shared by this operation.
    fn for_agent(&self) -> Option<Arc<dyn SessionExecutor>> {
        None
    }

    /// Aggregate owner for private work, not the worker's own narrower limits.
    fn resource_domain(&self) -> Option<&crate::ResourceDomain> {
        None
    }

    /// Group handles restrict lease creation to their original bound Session.
    fn check_binding(&self, _binding: Option<&crate::AgentExecutionBinding>) -> Result<()> {
        Ok(())
    }

    fn open(&self) -> Box<dyn SessionWorker>;
}

/// Dropping an outstanding lease revokes that generation and initiates reap.
pub trait SessionWorker: Send + Sync {
    fn start(&mut self) -> JournalFuture<'_, ()>;
    fn send<'a>(&'a mut self, frame: &'a [u8]) -> JournalFuture<'a, ()>;
    fn recv(&mut self) -> JournalFuture<'_, Vec<u8>>;
    fn stopped(&self) -> CancellationToken;
    /// Stop the generation and wait for confirmed retirement.
    fn retire(&mut self) -> JournalFuture<'_, ()>;
}

pub trait Channel: Send + Sync {
    fn read(&self) -> Result<Vec<u8>>;
    fn write(&self, frame: &[u8]) -> Result<()>;
}

/// An independently placed Read retains one prepared instance across both
/// argument checks, approval and effect. No invocation port during validation.
pub trait ReadComponent: Send + Sync {
    fn prepare(&self, check: Disclosure) -> JournalFuture<'_, Arc<dyn PreparedRead>>;
}

pub trait PreparedRead: Send + Sync {
    fn validate<'a>(&'a self, arguments: &'a Value) -> JournalFuture<'a, bool>;
    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> crate::ToolFuture<'a>;
}

/// Issuer-only liveness check, including after waiting for a component lane.
#[derive(Clone)]
pub struct Disclosure {
    grant: CapturedToolGrant,
    authority: ToolBindingAuthority,
    gate: Option<Arc<dyn crate::control::AgentStepGate>>,
}

impl Disclosure {
    pub fn revalidate(&self) -> Result<()> {
        let binding = self.grant.binding();
        if let Some(gate) = &self.gate {
            gate.allow_tool(&binding.name, &binding.source, &binding.effect)?;
        }
        self.grant
            .with_revalidated_binding(&self.authority, self.grant.actor(), || Ok(()))
    }
}

pub trait WorkerImage: Send + Sync {
    fn tool(&self, definition: &WorkerTool, port: Arc<dyn EffectPort>) -> Result<Arc<dyn Tool>>;
}

pub trait EffectPort: Send + Sync {
    /// An enrolled authored parent can request only selected, bounded Reads.
    /// The original child journal ACK precedes entry into the installed Tool.
    fn read<'a>(
        &'a self,
        _call_id: &'a str,
        _name: &'a str,
        _arguments: Value,
    ) -> JournalFuture<'a, ToolOutput> {
        Box::pin(async { Err(Error::Denied("no authored Read port")) })
    }

    fn call(&self, call_id: &str, arguments: &Value) -> Result<Value>;

    /// Yield the worker lane while the owner services this one operation.
    fn request<'a>(&'a self, call_id: &'a str, arguments: &'a Value) -> JournalFuture<'a, Value> {
        Box::pin(async move { self.call(call_id, arguments) })
    }
}

pub struct WorkerBinding {
    pub implementation: String,
    pub config: Value,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerTool {
    /// Exact third-party source, never a grant.
    pub mcp_source: Option<(String, u64)>,
    pub spec: ToolSpec,
    pub ceiling: usize,
    pub implementation: String,
    pub config: Value,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    turn_id: u64,
    history: Option<HistoryState>,
    prompt: String,
    tools: Vec<WorkerTool>,
    max_output_bytes: usize,
    max_rounds: u32,
    max_calls: u32,
    request_timeout: Duration,
    tool_timeout: Duration,
    execution_site: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) enum Command {
    Model { id: u64, round: u32 },
    Admit { invalid: Vec<usize> },
    Tool { cursor: usize },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) enum Step {
    Proposal { validate: Vec<Option<ToolCall>> },
    Denied,
    Granted { count: usize },
    Receipted { width: usize },
    Superseded,
    Terminal { turn: Option<Box<Turn>> },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Request {
    Ready,
    Service(Command),
    Valid(bool),
    Read {
        parent: String,
        name: String,
        arguments: Value,
    },
    Effect {
        call_id: String,
        arguments: Value,
    },
    Result(Option<ToolOutput>),
    Done,
    Exhausted,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Response {
    Continue,
    Step(Step),
    Check(ToolCall),
    Resume {
        id: String,
        result: Value,
    },
    Enter {
        parallel: bool,
        call: ToolCall,
        identity: Box<crate::InvocationIdentity>,
        budget: usize,
    },
    Effect(Value),
    Read(ToolOutput),
}

pub(crate) const EXHAUSTED: Error =
    Error::Limit("model/tool loop limit reached; no automatic continuation");
pub(crate) const UNEXPECTED: Error = Error::Protocol("unexpected Session worker operation");

/// The worker is checked out only while generating. Direct Agents never
/// carry a frame buffer or a grant vector inline.
#[derive(Default)]
pub(crate) enum Slot {
    #[default]
    Idle,
    Ready(Box<Residence>),
    // Also the fail-closed state while the exclusive driver holds the lease.
    Fenced,
}

impl Slot {
    pub fn lost(&self) -> bool {
        match self {
            Self::Idle => false,
            Self::Ready(worker) => worker.stopped().is_cancelled(),
            Self::Fenced => true,
        }
    }

    // A history replacement is not an explicit reactivation.
    pub fn retire(&mut self) {
        *self = if self.lost() {
            Self::Fenced
        } else {
            Self::Idle
        };
    }

    pub async fn shutdown(&mut self) -> Result<()> {
        let lost = self.lost();
        if let Self::Ready(mut worker) = std::mem::replace(self, Self::Fenced) {
            worker.lease.retire().await?;
        }
        if !lost {
            *self = Self::Idle;
        }
        Ok(())
    }

    pub fn check(&self) -> Result<()> {
        if self.lost() {
            return Err(Error::Unavailable(
                "Session worker lost; reactivation required",
            ));
        }
        Ok(())
    }

    pub fn take(&mut self) -> Result<Option<Box<Residence>>> {
        self.check()?;
        Ok(match std::mem::take(self) {
            Self::Ready(worker) => Some(worker),
            _ => None,
        })
    }

    pub fn settle(&mut self, worker: Box<Residence>, reusable: bool) {
        *self = if worker.stopped().is_cancelled() {
            Self::Fenced
        } else if reusable {
            Self::Ready(worker)
        } else {
            Self::Idle
        };
    }
}

/// Owned by generate's future, not a detached supervisor task. Only a fully
/// settled Turn returns its stream for reuse.
pub(crate) struct Residence {
    lease: Box<dyn SessionWorker>,
    grants: Vec<CapturedToolGrant>,
}

/// These borrows are constructed after intent ACK and never leave the owner.
pub(crate) enum Dispatch<'call, 'turn> {
    Ordinary,
    Specialist(crate::ToolFuture<'call>),
    Write(Box<crate::NativeToolCall<'call>>),
    Authored(&'call mut crate::NativeReadPort<'turn>),
}

impl Residence {
    pub fn new(executor: &dyn SessionExecutor, grants: Vec<CapturedToolGrant>) -> Box<Self> {
        Box::new(Self {
            lease: executor.open(),
            grants,
        })
    }

    pub(crate) async fn prepare_read(
        &self,
        component: &dyn ReadComponent,
        authority: &ToolBindingAuthority,
        actor: &crate::PrincipalId,
        call: &ToolCall,
        gate: Option<&dyn crate::control::AgentStepGate>,
    ) -> Result<Option<Arc<dyn PreparedRead>>> {
        let grant = self
            .grants
            .iter()
            .find(|g| g.actor() == actor && g.binding().name == call.name)
            .ok_or(Error::Denied("unbound Read component"))?;
        let check = Disclosure {
            grant: grant.clone(),
            authority: authority.clone(),
            gate: gate.map(|g| g.shared_gate()).transpose()?,
        };
        check.revalidate()?;
        let prepared = component.prepare(check).await?;
        Ok(prepared
            .validate(&call.arguments)
            .await?
            .then_some(prepared))
    }

    pub fn grants(&self) -> &[CapturedToolGrant] {
        &self.grants
    }

    pub fn stopped(&self) -> CancellationToken {
        self.lease.stopped()
    }

    async fn send(&mut self, value: &impl Serialize) -> Result<()> {
        let body = serde_json::to_vec(value).map_err(|_| UNEXPECTED)?;
        self.lease.send(&body).await
    }

    async fn next(&mut self) -> Result<Request> {
        serde_json::from_slice(&self.lease.recv().await?).map_err(|_| UNEXPECTED)
    }

    pub async fn prepare(
        &mut self,
        agent: &Agent,
        prompt: &str,
        specs: &[ToolSpec],
        fresh: bool,
        policy: &crate::ToolPolicy,
    ) -> Result<()> {
        let options = agent.options();
        // Warm Turns already revalidated the pinned authority generation.
        // The guest retains its registry: never resend schemas or history.
        let tools = if fresh {
            let mut tools = Vec::with_capacity(specs.len());
            for spec in specs {
                if let Some(tool) = agent.worker_tool(spec)? {
                    tools.push(tool);
                }
            }
            tools
        } else {
            Vec::new()
        };
        let start = Start {
            turn_id: agent.next_turn_id(),
            history: fresh.then(|| agent.history_state()),
            prompt: prompt.to_owned(),
            tools,
            max_output_bytes: options.max_output_bytes,
            max_rounds: policy.max_model_rounds,
            max_calls: policy.max_tool_calls,
            request_timeout: options.request_timeout,
            tool_timeout: policy.timeout,
            execution_site: policy.execution_site.clone(),
        };
        self.lease.start().await?;
        self.send(&start).await?;
        match self.next().await? {
            Request::Ready => self.send(&Response::Continue).await,
            _ => Err(UNEXPECTED),
        }
    }

    pub async fn command(&mut self, reply: Option<Step>) -> Result<Option<Command>> {
        let terminal = matches!(reply, Some(Step::Terminal { .. }));
        if let Some(step) = reply {
            self.send(&Response::Step(step)).await?;
        }
        match self.next().await? {
            Request::Service(command) if !terminal => Ok(Some(command)),
            Request::Done if terminal => Ok(None),
            Request::Exhausted if !terminal => Err(EXHAUSTED),
            _ => Err(UNEXPECTED),
        }
    }

    pub async fn validate(&mut self, call: &ToolCall) -> Result<bool> {
        self.send(&Response::Check(call.clone())).await?;
        match self.next().await? {
            Request::Valid(valid) => Ok(valid),
            _ => Err(UNEXPECTED),
        }
    }

    fn grant(
        &self,
        call: &ToolCall,
        ctx: &ToolContext,
    ) -> Result<crate::tool::ToolBindingSnapshot> {
        self.grants
            .iter()
            .find(|g| g.binding().name == call.name && g.actor() == &ctx.actor)
            .map(|grant| grant.binding().clone())
            .ok_or(Error::Denied("resident Tool has no captured grant"))
    }

    pub async fn execute(
        &mut self,
        authority: &ToolBindingAuthority,
        tool: &dyn Tool,
        ctx: ToolContext,
        call: &ToolCall,
        mut port: Dispatch<'_, '_>,
    ) -> Result<ToolOutput> {
        let grant = self.grant(call, &ctx)?;
        let recheck = |ctx: &ToolContext| recheck(authority, ctx, &grant);
        recheck(&ctx)?;
        self.send(&Response::Enter {
            parallel: false,
            call: call.clone(),
            identity: Box::new(ctx.identity.clone()),
            budget: ctx.result_budget_bytes,
        })
        .await?;
        let mut request = self.next().await?;
        while let Request::Read {
            parent,
            name,
            arguments,
        } = request
        {
            let Dispatch::Authored(read) = &mut port else {
                return Err(UNEXPECTED);
            };
            if parent != call.id || self.stopped().is_cancelled() {
                return Err(UNEXPECTED);
            }
            recheck(&ctx)?;
            let output = read.call_worker(self, &name, arguments).await?;
            self.send(&Response::Read(output)).await?;
            request = self.next().await?;
        }
        if let Request::Effect { call_id, arguments } = request {
            if call_id != call.id || ctx.call_id != call_id || self.stopped().is_cancelled() {
                return Err(UNEXPECTED);
            }
            recheck(&ctx)?;
            let value = match port {
                Dispatch::Specialist(child) => {
                    if !arguments.is_null() {
                        return Err(UNEXPECTED);
                    }
                    // Only the prepared owner call may produce the factual
                    // result. The guest acknowledges it, never replaces it.
                    let output = child.await?;
                    self.send(&Response::Effect(Value::Null)).await?;
                    return match self.next().await? {
                        Request::Result(Some(ack)) if ack == ToolOutput::text("received") => {
                            Ok(output)
                        }
                        _ => Err(UNEXPECTED),
                    };
                }
                Dispatch::Write(write) => {
                    tool.worker_write(*write, &call.arguments, &arguments)
                        .await?
                }
                Dispatch::Ordinary => tool.worker_effect(ctx, &call.arguments, &arguments).await?,
                Dispatch::Authored(_) => return Err(UNEXPECTED),
            };
            self.send(&Response::Effect(value)).await?;
            request = self.next().await?;
        } else if ctx.effect != crate::ToolEffect::Read {
            return Err(Error::Denied("missing owner operation for effectful Tool"));
        }
        match request {
            Request::Result(Some(output)) => Ok(output),
            Request::Result(None) => Err(Error::Unavailable("resident Tool interrupted")),
            _ => Err(UNEXPECTED),
        }
    }
}

/// One ordered exchange at a time, never a lock across an owner operation.
/// The caller has already committed every intent in the original wave.
pub(crate) struct Wave<'a>(tokio::sync::Mutex<&'a mut Residence>);
impl<'a> Wave<'a> {
    pub fn new(worker: &'a mut Residence) -> Self {
        Self(tokio::sync::Mutex::new(worker))
    }

    pub async fn execute(
        &self,
        authority: &ToolBindingAuthority,
        tool: &dyn Tool,
        context: ToolContext,
        call: &ToolCall,
    ) -> Result<ToolOutput> {
        let mut lane = self.0.lock().await;
        let grant = lane.grant(call, &context)?;
        recheck(authority, &context, &grant)?;
        lane.send(&Response::Enter {
            parallel: true,
            call: call.clone(),
            identity: Box::new(context.identity.clone()),
            budget: context.result_budget_bytes,
        })
        .await?;
        let Request::Effect { call_id, arguments } = lane.next().await? else {
            return Err(UNEXPECTED);
        };
        if call_id != call.id || lane.stopped().is_cancelled() {
            return Err(UNEXPECTED);
        }
        drop(lane);
        recheck(authority, &context, &grant)?;
        let result = tool
            .worker_effect(context, &call.arguments, &arguments)
            .await?;
        let mut lane = self.0.lock().await;
        lane.send(&Response::Resume {
            id: call_id,
            result,
        })
        .await?;
        match lane.next().await? {
            Request::Result(Some(output)) => Ok(output),
            _ => Err(UNEXPECTED),
        }
    }
}

fn recheck(
    authority: &ToolBindingAuthority,
    ctx: &ToolContext,
    grant: &crate::tool::ToolBindingSnapshot,
) -> Result<()> {
    ctx.check_cancellation()?;
    ctx.authorize_peer_tool(grant)?;
    authority.revalidate(&ctx.actor, grant)
}
