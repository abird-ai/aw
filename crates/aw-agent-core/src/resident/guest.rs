//! Blocking, single-flight owner ports for the isolated worker's Agent.
use super::{Channel, EffectPort, Request, Response, Start, WorkerImage};
use crate::{
    Agent, AgentEvent, AgentOptions, CancellationToken, Error, Generate, ModelCall, ModelFuture,
    ModelIntent, ModelOutput, ModelReply, Provider, RequestSupport, Result, Tool, ToolContext,
    ToolEffect, ToolFuture, ToolPolicy, ToolSpec, ToolStatus, Turn,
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
    usize,
) {
    (
        start.max_output_bytes,
        start.max_rounds,
        start.max_calls,
        start.request_timeout,
        start.tool_timeout,
        start.max_parallel_reads,
    )
}

struct Intent {
    id: String,
    name: String,
    used: bool,
}

struct Wire {
    channel: Arc<dyn Channel>,
    running: Option<Intent>,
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
        let mut agent = self.bind(&mut start, image)?;
        let bound = limits(&start);
        start.tools = Vec::new();
        loop {
            let turn = self.generate(&mut agent, &start).await?;
            let reusable = turn.can_advance_queue() && !agent.needs_reconciliation();
            self.exchange(|wire| {
                if wire.running.is_some() || turn.id != start.turn_id {
                    return Err(CLOSED);
                }
                wire.send(Request::Done {
                    outcome: turn.outcome,
                    answer: turn.answer,
                })
            })?;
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
        if start.max_parallel_reads != 1 || history.needs_reconciliation {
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
            max_parallel_reads: start.max_parallel_reads,
            allow_parallel_bash: false,
            timeout: start.tool_timeout,
            ..ToolPolicy::default()
        };
        let mut agent = Agent::builder(self.clone(), options)
            .tool_policy(policy)
            .build()?;
        agent.load_history(history, None)?;
        if start.turn_id != agent.next_turn_id() {
            return Err(RETARGET);
        }
        for definition in &start.tools {
            if !matches!(
                definition.spec.effect,
                ToolEffect::Read | ToolEffect::Control
            ) {
                return Err(Error::Denied("unsupported resident Tool effect"));
            }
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
            agent.register_host_tool(Arc::new(Installed {
                tool,
                spec,
                ceiling: definition.ceiling,
            }))?;
        }
        Ok(agent)
    }

    async fn generate(&self, agent: &mut Agent, start: &Start) -> Result<Turn> {
        self.exchange(|wire| wire.acknowledge(Request::Ready))?;
        let mut callback = |event: &AgentEvent| match event {
            AgentEvent::ToolStarted { record, .. } => self.exchange(|wire| {
                if wire.running.is_some() {
                    return Err(CLOSED);
                }
                wire.acknowledge(Request::Started(record.clone()))?;
                wire.running = Some(Intent {
                    id: record.call.id.clone(),
                    name: record.call.name.clone(),
                    used: false,
                });
                Ok(())
            }),
            AgentEvent::ToolFinished { record, .. } => self.exchange(|wire| {
                match wire.running.take() {
                    None if record.status == ToolStatus::Denied => (),
                    Some(intent)
                        if intent.id == record.call.id
                            && intent.name == record.call.name
                            && matches!(
                                record.status,
                                ToolStatus::Succeeded
                                    | ToolStatus::Failed
                                    | ToolStatus::Interrupted
                            ) => {}
                    _ => return Err(CLOSED),
                }
                wire.acknowledge(Request::Finished(record.clone()))
            }),
            _ => Ok(()),
        };
        let request = Generate::text(&start.prompt).deliver(&mut callback);
        Ok(agent
            .generate(request, self.failed.cancelled(), |_| {})
            .await?
            .into_turn())
    }
}

impl Provider for Guest {
    fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
        intent.text(true)
    }

    fn invoke<'a>(
        &'a self,
        call: ModelCall<'a>,
        output: &'a mut ModelOutput<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            call.revalidate()?;
            self.exchange(|wire| {
                let Response::Model { text, meta, calls } = wire.request(Request::Model)? else {
                    return Err(UNEXPECTED);
                };
                let reply = ModelReply::from_parts(meta, calls, None)?;
                output.text(&text)?;
                Ok(reply)
            })
        })
    }
}

struct Port {
    guest: Weak<Guest>,
    name: String,
}

impl EffectPort for Port {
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
