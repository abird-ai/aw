//! Private, single-flight Session ports. A stream belongs to one incarnation.
//! No provider continuation, live grant, journal handle or credential crosses it.
use crate::tool::{CapturedToolGrant, ToolBindingAuthority};
use crate::{
    Agent, CancellationToken, CompletionMeta, Error, HistoryState, JournalFuture, Outcome, Result,
    Tool, ToolCall, ToolContext, ToolOutput, ToolRecord, ToolSpec, ToolStatus, Turn,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{sync::Arc, time::Duration};

mod guest;
pub use guest::serve;

/// Trusted launch policy. Each open must allocate a private lease, not a
/// reference to another Session's channel.
pub trait SessionExecutor: Send + Sync {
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
}

pub trait Channel: Send + Sync {
    fn read(&self) -> Result<Vec<u8>>;
    fn write(&self, frame: &[u8]) -> Result<()>;
}

pub trait WorkerImage: Send + Sync {
    fn tool(&self, definition: &WorkerTool, port: Arc<dyn EffectPort>) -> Result<Arc<dyn Tool>>;
}

pub trait EffectPort: Send + Sync {
    fn call(&self, call_id: &str, arguments: &Value) -> Result<Value>;
}

pub struct WorkerBinding {
    pub implementation: String,
    pub config: Value,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerTool {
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
    max_parallel_reads: usize,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Request {
    Ready,
    Model,
    Started(ToolRecord),
    Finished(ToolRecord),
    Effect { call_id: String, arguments: Value },
    Done { outcome: Outcome, answer: String },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Response {
    Continue,
    Model {
        text: String,
        meta: CompletionMeta,
        calls: Vec<ToolCall>,
    },
    Effect(Value),
}

const UNEXPECTED: Error = Error::Protocol("unexpected Session worker operation");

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
    pending: Option<Request>,
    grants: Vec<CapturedToolGrant>,
}

impl Residence {
    pub fn new(executor: &dyn SessionExecutor, grants: Vec<CapturedToolGrant>) -> Box<Self> {
        Box::new(Self {
            lease: executor.open(),
            pending: None,
            grants,
        })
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
        if let Some(request) = self.pending.take() {
            return Ok(request);
        }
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
            specs
                .iter()
                .map(|spec| agent.worker_tool(spec))
                .collect::<Result<Vec<_>>>()?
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
            // This transport owns exactly one live capability slot.
            max_parallel_reads: 1,
        };
        self.lease.start().await?;
        self.send(&start).await?;
        match self.next().await? {
            Request::Ready => self.send(&Response::Continue).await,
            _ => Err(UNEXPECTED),
        }
    }

    pub async fn model(&mut self) -> Result<()> {
        match self.next().await? {
            Request::Model => Ok(()),
            _ => Err(UNEXPECTED),
        }
    }

    pub async fn reply(&mut self, assistant: &crate::Message, meta: CompletionMeta) -> Result<()> {
        self.send(&Response::Model {
            text: assistant.content.clone(),
            meta,
            calls: assistant.tool_calls.clone(),
        })
        .await
    }

    /// A guest cannot enter even the first Tool until the entire batch passed
    /// its semantic validation AND the owner has durably acknowledged intent.
    pub async fn preflight(&mut self, first: &ToolCall) -> Result<bool> {
        let request = self.next().await?;
        let accepted = match &request {
            Request::Started(record)
                if record.call == *first && record.status == ToolStatus::Running =>
            {
                true
            }
            Request::Finished(record)
                if record.call == *first && record.status == ToolStatus::Denied =>
            {
                false
            }
            _ => return Err(UNEXPECTED),
        };
        self.pending = Some(request);
        Ok(accepted)
    }

    pub async fn denial(&mut self, call: &ToolCall) -> Result<ToolOutput> {
        match self.next().await? {
            Request::Finished(record)
                if record.call == *call
                    && record.status == ToolStatus::Denied
                    && record.authored.is_none() =>
            {
                record.output.ok_or(UNEXPECTED)
            }
            _ => Err(UNEXPECTED),
        }
    }

    pub async fn execute(
        &mut self,
        authority: &ToolBindingAuthority,
        tool: &dyn Tool,
        ctx: ToolContext,
        call: &ToolCall,
    ) -> Result<ToolOutput> {
        let effect = ctx.effect.clone();
        let matches = |record: &ToolRecord| {
            record.call == *call && record.effect == effect && record.authored.is_none()
        };
        match self.next().await? {
            Request::Started(record)
                if matches(&record)
                    && record.status == ToolStatus::Running
                    && record.output.is_none() => {}
            _ => return Err(UNEXPECTED),
        }
        let grant = self
            .grants
            .iter()
            .find(|g| g.binding().name == call.name && g.actor() == &ctx.actor)
            .ok_or(Error::Denied("resident Tool has no captured grant"))?
            .binding()
            .clone();
        let recheck = |ctx: &ToolContext| {
            ctx.authorize_peer_tool(&grant)?;
            authority.revalidate(&ctx.actor, &grant)
        };
        recheck(&ctx)?;
        self.send(&Response::Continue).await?;
        let mut request = self.next().await?;
        if effect == crate::ToolEffect::Control && !matches!(request, Request::Effect { .. }) {
            return Err(Error::Denied("missing owner operation for Control Tool"));
        }
        if let Request::Effect { call_id, arguments } = request {
            if call_id != call.id || ctx.call_id != call_id || self.stopped().is_cancelled() {
                return Err(UNEXPECTED);
            }
            recheck(&ctx)?;
            let value = tool.worker_effect(ctx, &call.arguments, &arguments).await?;
            self.send(&Response::Effect(value)).await?;
            request = self.next().await?;
        }
        let Request::Finished(record) = request else {
            return Err(UNEXPECTED);
        };
        if !matches(&record) {
            return Err(UNEXPECTED);
        }
        if record.status == ToolStatus::Interrupted && record.output.is_none() {
            return Err(Error::Unavailable("resident Tool interrupted"));
        }
        let output = record.output.ok_or(UNEXPECTED)?;
        if record.status
            != (if output.is_error {
                ToolStatus::Failed
            } else {
                ToolStatus::Succeeded
            })
        {
            return Err(UNEXPECTED);
        }
        Ok(output)
    }

    pub async fn receipted(&mut self) -> Result<()> {
        self.send(&Response::Continue).await
    }

    pub async fn finish(&mut self, turn: &Turn) -> Result<()> {
        match self.next().await? {
            Request::Done { outcome, answer }
                if outcome == turn.outcome && answer == turn.answer =>
            {
                Ok(())
            }
            _ => Err(UNEXPECTED),
        }
    }
}
