//! Blocking, single-flight owner ports for the isolated worker's Agent.
use super::{Channel, Command, EffectPort, Request, Response, Start, Step, WorkerImage};
use crate::{
    Agent, AgentOptions, CancellationToken, Error, ModelCall, ModelFuture, ModelOutput, Provider,
    Result, Tool, ToolContext, ToolFuture, ToolPolicy, ToolSpec,
};
use serde_json::Value;
use std::sync::{Arc, Mutex, Weak};

/// One initialized Agent and Tool set per private stream. Only the first Start
/// may supply history; a different binding requires a new stream.
pub async fn serve(channel: Arc<dyn Channel>, image: &dyn WorkerImage) -> Result<()> {
    let guest = Arc::new(Guest {
        wire: Mutex::new(Wire {
            channel,
            running: None,
            agent: Weak::new(),
            fault: None,
        }),
        failed: CancellationToken::new(),
    });
    let result = guest.run(image).await;
    // The Agent has dropped. Invalidate its weak ports and preserve the first
    // wire failure even if generation reported an ordinary failed Turn.
    let guest = Arc::try_unwrap(guest).map_err(|_| Error::Protocol("resident port busy"))?;
    let wire = guest.wire.into_inner().map_err(|_| CLOSED)?;
    if let Some(error) = wire.fault {
        return Err(error);
    }
    if guest.failed.is_cancelled() {
        return Err(CLOSED);
    }
    result
}

const RETARGET: Error = Error::Conflict("resident binding or Turn changed");
const CLOSED: Error = Error::Protocol("resident exchange failed");
const UNEXPECTED: Error = Error::Protocol("unexpected resident response");

// A reused stream is never an installation or policy update.
fn limits(
    start: &Start,
) -> (
    usize,
    u32,
    u32,
    std::time::Duration,
    std::time::Duration,
    String,
) {
    (
        start.max_output_bytes,
        start.max_rounds,
        start.max_calls,
        start.request_timeout,
        start.tool_timeout,
        start.execution_site.clone(),
    )
}

struct Intent {
    id: String,
    name: String,
    used: bool,
    wave: Option<tokio::sync::oneshot::Sender<Operation>>,
}

struct Operation {
    arguments: Value,
    resume: tokio::sync::oneshot::Sender<Value>,
}

struct Wire {
    channel: Arc<dyn Channel>,
    running: Option<Intent>,
    agent: Weak<Agent>,
    fault: Option<Error>,
}

impl Wire {
    fn start(&mut self) -> Result<Start> {
        let start: Start = serde_json::from_slice(&self.channel.read()?)
            .map_err(|_| Error::Protocol("invalid resident Start"))?;
        if start.prompt.trim().is_empty() || start.prompt.len() > crate::limits::MAX_PROMPT_BYTES {
            return Err(Error::Protocol("invalid resident prompt"));
        }
        Ok(start)
    }

    fn send(&self, request: Request) -> Result<()> {
        let frame = serde_json::to_vec(&request)
            .map_err(|_| Error::Protocol("invalid resident request"))?;
        self.channel.write(&frame)
    }

    fn request(&self, request: Request) -> Result<Response> {
        self.send(request)?;
        serde_json::from_slice(&self.channel.read()?).map_err(|_| UNEXPECTED)
    }

    fn acknowledge(&self, request: Request) -> Result<()> {
        match self.request(request)? {
            Response::Continue => Ok(()),
            _ => Err(UNEXPECTED),
        }
    }
}

struct Guest {
    wire: Mutex<Wire>,
    failed: CancellationToken,
}

impl Guest {
    // Neither a Tool nor a best-effort event callback can swallow a port fault.
    // Never hold this guard across an await or wait on another guest callback.
    fn exchange<T>(&self, operation: impl FnOnce(&mut Wire) -> Result<T>) -> Result<T> {
        let Ok(mut wire) = self.wire.try_lock() else {
            self.failed.cancel();
            return Err(CLOSED);
        };
        if self.failed.is_cancelled() {
            return Err(CLOSED);
        }
        operation(&mut wire).map_err(|error| {
            wire.fault = Some(error);
            self.failed.cancel();
            CLOSED
        })
    }

    async fn run(self: &Arc<Self>, image: &dyn WorkerImage) -> Result<()> {
        let mut start = self.exchange(Wire::start)?;
        let mut agent = Arc::new(self.bind(&mut start, image)?);
        let bound = limits(&start);
        start.tools = Vec::new();
        loop {
            self.exchange(|wire| {
                wire.agent = Arc::downgrade(&agent);
                wire.acknowledge(Request::Ready)
            })?;
            let mut driver = crate::agent::Driver::default();
            let mut step = None;
            let turn = loop {
                match driver.advance(&agent, step.take()) {
                    Ok(Some(command)) => match self.service(&agent, command).await? {
                        Step::Terminal { turn: Some(turn) }
                            if turn.id == start.turn_id && turn.prompt == start.prompt =>
                        {
                            break *turn
                        }
                        reply => step = Some(reply),
                    },
                    Ok(None) => return Err(RETARGET),
                    Err(Error::Limit(_)) => {
                        self.exchange(|wire| wire.send(Request::Exhausted))?;
                        self.exchange(Wire::start)?;
                        return Err(RETARGET);
                    }
                    Err(error) => return Err(error),
                }
            };
            let reusable = turn.can_advance_queue();
            self.exchange(|wire| {
                wire.agent = Weak::new();
                Ok(())
            })?;
            Arc::get_mut(&mut agent)
                .ok_or(CLOSED)?
                .accept_worker_result(turn)?;
            self.exchange(|wire| wire.send(Request::Done))?;
            // The owner retires a non-reusable stream. Exiting here would
            // race the final Done frame with EOF (or FAILED in a shared group).
            start = self.exchange(Wire::start)?;
            if !reusable
                || start.history.is_some()
                || start.turn_id != agent.next_turn_id()
                || !start.tools.is_empty()
                || limits(&start) != bound
            {
                return Err(RETARGET);
            }
        }
    }

    fn bind(self: &Arc<Self>, start: &mut Start, image: &dyn WorkerImage) -> Result<Agent> {
        let history = start.history.take().ok_or(RETARGET)?;
        if history.needs_reconciliation {
            return Err(Error::Denied("unsupported resident Session state"));
        }
        let options = AgentOptions {
            max_output_bytes: start.max_output_bytes,
            request_timeout: start.request_timeout,
            ..AgentOptions::new("resident", "owner")
        };
        let policy = ToolPolicy {
            max_model_rounds: start.max_rounds,
            max_tool_calls: start.max_calls,
            execution_site: start.execution_site.clone(),
            allow_parallel_bash: false,
            timeout: start.tool_timeout,
            ..ToolPolicy::default()
        };
        let mut agent = Agent::builder()
            .model(self.clone(), options)
            .tool_policy(policy)
            .build()?;
        agent.load_history(history, None)?;
        if start.turn_id != agent.next_turn_id() {
            return Err(RETARGET);
        }
        for definition in &start.tools {
            let port = Arc::new(Port {
                guest: Arc::downgrade(self),
                name: definition.spec.name.clone(),
            });
            let tool = image.tool(definition, port)?;
            let spec = tool.spec();
            if spec.name != definition.spec.name
                || spec.description != definition.spec.description
                || spec.parameters != definition.spec.parameters
                || spec.effect != definition.spec.effect
                || tool.result_ceiling_bytes() != definition.ceiling
                || !tool.is_available()
            {
                return Err(Error::Denied("resident Tool binding mismatch"));
            }
            if tool.native_approval().is_some()
                || tool.authored_read_scope().is_some()
                || tool.claim_route().is_some()
            {
                return Err(Error::Denied("unsupported resident Tool dispatch"));
            }
            let installed = Arc::new(Installed {
                tool,
                spec,
                ceiling: definition.ceiling,
            });
            match &definition.mcp_source {
                None => agent.register_host_tool(installed)?,
                Some((id, epoch)) => agent.register_source_tool(
                    installed,
                    crate::ToolSource::new(
                        aw_agent_kernel::capability::SourceKind::Mcp,
                        id,
                        *epoch,
                    )?,
                )?,
            }
        }
        Ok(agent)
    }

    // The driver calls the exact same services as local generation. A Tool
    // receives no authority until the owner returns Enter for this one call.
    async fn service(&self, agent: &Agent, command: Command) -> Result<Step> {
        match self.exchange_call(agent, Request::Service(command)).await? {
            Response::Step(step) => Ok(step),
            _ => Err(UNEXPECTED),
        }
    }

    // While an authored parent is suspended the same lane can validate
    // and execute a selected child. No lock, second lane or ambient grant.
    async fn exchange_call(&self, agent: &Agent, mut request: Request) -> Result<Response> {
        // Suspended projections own no thread and receive exactly one
        // correlated result. Abandoning the stream drops them all.
        let mut suspended = std::collections::BTreeMap::new();
        loop {
            request = match self.exchange(|wire| wire.request(request))? {
                reply @ (Response::Step(_) | Response::Read(_)) if suspended.is_empty() => {
                    return Ok(reply)
                }
                Response::Check(call) => Request::Valid(agent.valid_call(&call)?),
                Response::Resume { id, result } => {
                    let (operation, task): (Operation, crate::ToolFuture<'_>) =
                        suspended.remove(&id).ok_or(UNEXPECTED)?;
                    operation.resume.send(result).map_err(|_| CLOSED)?;
                    Request::Result(task.await.ok())
                }
                Response::Enter {
                    parallel,
                    call,
                    identity,
                    budget,
                } => {
                    if !parallel && !suspended.is_empty()
                        || suspended.len() >= aw_agent_kernel::turn::MAX_READ_WAVE
                    {
                        return Err(UNEXPECTED);
                    }
                    let mut receiver = None;
                    self.exchange(|wire| {
                        if wire.running.is_some() {
                            return Err(CLOSED);
                        }
                        wire.running = Some(Intent {
                            id: call.id.clone(),
                            name: call.name.clone(),
                            used: false,
                            wave: parallel.then(|| {
                                let (send, recv) = tokio::sync::oneshot::channel();
                                receiver = Some(recv);
                                send
                            }),
                        });
                        Ok(())
                    })?;
                    if let Some(receiver) = receiver {
                        let call_id = call.id.clone();
                        let mut task: crate::ToolFuture<'_> =
                            Box::pin(agent.invoke_installed(call, *identity, budget));
                        let mut operation = tokio::select! {
                            biased;
                            _ = &mut task => return Err(UNEXPECTED),
                            yielded = receiver => yielded.map_err(|_| CLOSED)?,
                        };
                        self.exchange(|wire| wire.running.take().ok_or(CLOSED))?;
                        let arguments = operation.arguments.take();
                        if suspended
                            .insert(call_id.clone(), (operation, task))
                            .is_some()
                        {
                            return Err(UNEXPECTED);
                        }
                        Request::Effect { call_id, arguments }
                    } else {
                        let result = agent.invoke_installed(call, *identity, budget).await;
                        self.exchange(|wire| wire.running.take().ok_or(CLOSED))?;
                        Request::Result(result.ok())
                    }
                }
                _ => return Err(UNEXPECTED),
            }
        }
    }
}

// There is no ambient account in a worker. Only the admitted generation
// driver can request a model round through its private service.
impl Provider for Guest {
    fn invoke<'a>(&'a self, _: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
        Box::pin(async { Err(Error::Denied("no local provider in a Session worker")) })
    }
}

struct Port {
    guest: Weak<Guest>,
    name: String,
}

impl EffectPort for Port {
    fn read<'a>(
        &'a self,
        call_id: &'a str,
        name: &'a str,
        arguments: Value,
    ) -> crate::JournalFuture<'a, crate::ToolOutput> {
        Box::pin(async move {
            let guest = self.guest.upgrade().ok_or(CLOSED)?;
            let (agent, intent) = guest.exchange(|wire| {
                let intent = wire.running.take().ok_or(CLOSED)?;
                if intent.used || intent.id != call_id || intent.name != self.name {
                    return Err(CLOSED);
                }
                Ok((wire.agent.upgrade().ok_or(CLOSED)?, intent))
            })?;
            let reply = guest
                .exchange_call(
                    &agent,
                    Request::Read {
                        parent: call_id.to_owned(),
                        name: name.to_owned(),
                        arguments,
                    },
                )
                .await?;
            guest.exchange(|wire| match reply {
                Response::Read(output) if wire.running.is_none() => {
                    wire.running = Some(intent);
                    Ok(output)
                }
                _ => Err(UNEXPECTED),
            })
        })
    }

    fn request<'a>(
        &'a self,
        call_id: &'a str,
        arguments: &'a Value,
    ) -> crate::JournalFuture<'a, Value> {
        Box::pin(async move {
            let guest = self.guest.upgrade().ok_or(CLOSED)?;
            let wave = guest.exchange(|wire| {
                let intent = wire.running.as_mut().ok_or(CLOSED)?;
                if intent.used || intent.id != call_id || intent.name != self.name {
                    return Err(CLOSED);
                }
                let wave = intent.wave.take();
                intent.used = wave.is_some();
                Ok(wave)
            })?;
            let Some(wave) = wave else {
                return self.call(call_id, arguments);
            };
            let (resume, reply) = tokio::sync::oneshot::channel();
            wave.send(Operation {
                arguments: arguments.clone(),
                resume,
            })
            .map_err(|_| CLOSED)?;
            reply.await.map_err(|_| CLOSED)
        })
    }

    fn call(&self, call_id: &str, arguments: &Value) -> Result<Value> {
        let guest = self.guest.upgrade().ok_or(CLOSED)?;
        guest.exchange(|wire| {
            let intent = wire.running.as_mut().ok_or(CLOSED)?;
            if intent.used || intent.id != call_id || intent.name != self.name {
                return Err(Error::Denied(
                    "resident effect outside acknowledged Tool call",
                ));
            }
            intent.used = true;
            match wire.request(Request::Effect {
                call_id: call_id.to_owned(),
                arguments: arguments.clone(),
            })? {
                Response::Effect(value) => Ok(value),
                _ => Err(UNEXPECTED),
            }
        })
    }
}

// Freeze the exact checked contract. Registration must not sample a stateful
// implementation's spec or result ceiling a second time.
struct Installed {
    tool: Arc<dyn Tool>,
    spec: ToolSpec,
    ceiling: usize,
}

impl Tool for Installed {
    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn result_ceiling_bytes(&self) -> usize {
        self.ceiling
    }

    fn is_available(&self) -> bool {
        self.tool.is_available()
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        self.tool.validate(arguments)
    }

    fn can_run_parallel(&self, first: &Value, second: &Value) -> bool {
        self.tool.can_run_parallel(first, second)
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        self.tool.execute(ctx, arguments)
    }
}
