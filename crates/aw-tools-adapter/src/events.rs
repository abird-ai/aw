//! Model-facing DL-200 Event tools.
//!
//! This adapter owns only schemas/argument validation and one host-injected
//! routing slot. The router slot is composition state, never Event authority;
//! every invocation still arrives through the exact ToolPolicy + Actor Envelope
//! binding of the registered tool and the host router revalidates the concrete
//! Agent/source at the authoritative Store.

use crate::{Error, Result};
use aw_agent_core::{
    resident::{EffectPort, WorkerBinding, WorkerTool},
    JournalFuture, Tool, ToolContext, ToolEffect, ToolFuture, ToolOutput, ToolSource, ToolSpec,
};
use aw_control::OperationKey;
use serde_json::{json, Value};
use std::sync::{Arc, OnceLock, RwLock, Weak};

pub const EVENTS_PUBLISH: &str = aw_tools::OperationId::EventsPublish.model_name();
pub const EVENTS_SUBSCRIBE: &str = aw_tools::OperationId::EventsSubscribe.model_name();
pub const EVENT_TOOL_NAMES: &[&str] = &[EVENTS_PUBLISH, EVENTS_SUBSCRIBE];
pub(crate) const WORKER: &str = "aw.events.v1";

pub trait EventRouter: Send + Sync {
    fn publish(
        &self,
        ctx: &ToolContext,
        event: &str,
        data: Option<&Value>,
        key: Option<&OperationKey>,
    ) -> Result<Value>;
    fn subscribe(
        &self,
        ctx: &ToolContext,
        subject: &str,
        enabled: bool,
        once: bool,
        key: Option<&OperationKey>,
    ) -> Result<Value>;
}

/// Stable host-composition slot. Installing/replacing the router grants
/// nothing; model visibility still requires the exact registered Tool grant.
pub struct EventRouterSlot {
    inner: RwLock<Option<Arc<RouterGeneration>>>,
}

// A reinstall of the very same router is still a new owner-side binding.
struct RouterGeneration {
    router: Arc<dyn EventRouter>,
}

impl Default for EventRouterSlot {
    fn default() -> Self {
        Self {
            inner: RwLock::new(None),
        }
    }
}

impl std::fmt::Debug for EventRouterSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let installed = self
            .inner
            .read()
            .map(|guard| guard.is_some())
            .unwrap_or(true);
        f.debug_struct("EventRouterSlot")
            .field("installed", &installed)
            .finish()
    }
}

impl EventRouterSlot {
    pub fn replace(&self, router: Arc<dyn EventRouter>) -> Result<()> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| Error::Protocol("Event router slot poisoned"))?;
        *guard = Some(Arc::new(RouterGeneration { router }));
        Ok(())
    }

    pub fn clear(&self) -> Result<()> {
        let mut guard = self
            .inner
            .write()
            .map_err(|_| Error::Protocol("Event router slot poisoned"))?;
        *guard = None;
        Ok(())
    }

    pub fn is_installed(&self) -> Result<bool> {
        Ok(self
            .inner
            .read()
            .map_err(|_| Error::Protocol("Event router slot poisoned"))?
            .is_some())
    }

    fn current(&self) -> Result<Arc<RouterGeneration>> {
        self.inner
            .read()
            .map_err(|_| Error::Protocol("Event router slot poisoned"))?
            .clone()
            .ok_or(Error::Denied("Event host router is unavailable"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EventToolKind {
    Publish,
    Subscribe,
}

impl EventToolKind {
    pub(super) const ALL: [Self; 2] = [Self::Publish, Self::Subscribe];

    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Publish => EVENTS_PUBLISH,
            Self::Subscribe => EVENTS_SUBSCRIBE,
        }
    }

    fn object(arguments: &Value, allowed: &[&str]) -> Result<()> {
        let object = arguments
            .as_object()
            .ok_or(Error::Denied("events_* arguments must be an object"))?;
        if object.keys().any(|key| !allowed.contains(&key.as_str())) {
            return Err(Error::Denied("unknown events_* argument"));
        }
        Ok(())
    }

    fn operation_key(arguments: &Value) -> Result<Option<OperationKey>> {
        arguments
            .get("operation_key")
            .map(|value| {
                value
                    .as_str()
                    .and_then(|key| OperationKey::new(key).ok())
                    .ok_or(Error::Denied("invalid Event operation key"))
            })
            .transpose()
    }

    fn event(arguments: &Value) -> Result<&str> {
        arguments
            .get("event")
            .and_then(Value::as_str)
            .filter(|event| {
                let Some(custom) = event.strip_prefix('#') else {
                    return false;
                };
                let bytes = custom.as_bytes();
                !bytes.is_empty()
                    && event.len() <= aw_tools::event_subject::MAX_EVENT_NAME_BYTES
                    && bytes[0].is_ascii_lowercase()
                    && bytes[1..].iter().all(|byte| {
                        byte.is_ascii_lowercase()
                            || byte.is_ascii_digit()
                            || matches!(*byte, b'_' | b'-')
                    })
            })
            .ok_or(Error::Denied(
                "events_publish requires a bounded canonical custom #event name",
            ))
    }

    fn data(arguments: &Value) -> Result<Option<&Value>> {
        match arguments.get("data") {
            None | Some(Value::Null) => Ok(None),
            Some(value) if value.is_object() => Ok(Some(value)),
            Some(_) => Err(Error::Denied("events_publish data must be a JSON object")),
        }
    }

    fn subject(arguments: &Value) -> Result<&str> {
        arguments
            .get("subject")
            .and_then(Value::as_str)
            .filter(|subject| {
                !subject.is_empty()
                    && subject.len() <= aw_tools::event_subject::MAX_EVENT_SUBJECT_BYTES
                    && subject.is_ascii()
                    && !subject.chars().any(char::is_control)
            })
            .ok_or(Error::Denied(
                "events_subscribe requires a bounded Event subject pattern",
            ))
    }

    fn flag(arguments: &Value, name: &str, default: bool) -> Result<bool> {
        match arguments.get(name) {
            None => Ok(default),
            Some(value) => value
                .as_bool()
                .ok_or(Error::Denied("events_subscribe flags must be boolean")),
        }
    }

    fn parse(self, arguments: &Value) -> Result<EventRequest<'_>> {
        let key = Self::operation_key(arguments)?;
        match self {
            Self::Publish => {
                Self::object(arguments, &["event", "data", "operation_key"])?;
                Ok(EventRequest::Publish {
                    event: Self::event(arguments)?,
                    data: Self::data(arguments)?,
                    key,
                })
            }
            Self::Subscribe => {
                Self::object(arguments, &["subject", "enabled", "once", "operation_key"])?;
                Ok(EventRequest::Subscribe {
                    subject: Self::subject(arguments)?,
                    enabled: Self::flag(arguments, "enabled", true)?,
                    once: Self::flag(arguments, "once", false)?,
                    key,
                })
            }
        }
    }

    fn authorize(self, ctx: &ToolContext) -> Result<()> {
        ctx.check_cancellation()?;
        if ctx.actor != ctx.identity.actor
            || ctx.source != ToolSource::trusted_host()
            || ctx.effect != ToolEffect::Control
        {
            return Err(Error::Denied("Event requires its native host grant"));
        }
        if let Some(gate) = &ctx.live_step_gate {
            gate.allow_tool(self.name(), &ctx.source, &ctx.effect)?;
            ctx.check_cancellation()?;
        }
        Ok(())
    }

    fn spec(self) -> ToolSpec {
        match self {
            Self::Publish => ToolSpec {
                name: self.name().into(),
                description:
                    "Publish one bounded custom #event from the current Agent. Source/actor/Turn are host-derived."
                        .into(),
                parameters: json!({
                    "type":"object",
                    "properties":{
                        "operation_key":{"type":"string","minLength":1,"maxLength":aw_control::MAX_OPERATION_KEY_BYTES,"pattern":"^[A-Za-z0-9._:-]+$","description":"Omit to use the journaled call key"},
                        "event":{"type":"string","description":"Custom event token beginning with #"},
                        "data":{"type":"object","description":"Optional small JSON metadata"}
                    },
                    "required":["event"],
                    "additionalProperties":false
                }),
                effect: ToolEffect::Control,
            },
            Self::Subscribe => ToolSpec {
                name: self.name().into(),
                description:
                    "Enable or disable one durable Event subscription for the current Agent."
                        .into(),
                parameters: json!({
                    "type":"object",
                    "properties":{
                        "operation_key":{"type":"string","minLength":1,"maxLength":aw_control::MAX_OPERATION_KEY_BYTES,"pattern":"^[A-Za-z0-9._:-]+$","description":"Omit to use the journaled call key"},
                        "subject":{"type":"string","description":"Current-Agent or current-Project Event pattern"},
                        "enabled":{"type":"boolean","default":true},
                        "once":{"type":"boolean","default":false,"description":"Finish after the first durable input admission"}
                    },
                    "required":["subject"],
                    "additionalProperties":false
                }),
                effect: ToolEffect::Control,
            },
        }
    }
}

enum EventRequest<'a> {
    Publish {
        event: &'a str,
        data: Option<&'a Value>,
        key: Option<OperationKey>,
    },
    Subscribe {
        subject: &'a str,
        enabled: bool,
        once: bool,
        key: Option<OperationKey>,
    },
}

impl RouterGeneration {
    fn route(&self, ctx: &ToolContext, request: EventRequest<'_>) -> Result<Value> {
        match request {
            EventRequest::Publish { event, data, key } => {
                self.router.publish(ctx, event, data, key.as_ref())
            }
            EventRequest::Subscribe {
                subject,
                enabled,
                once,
                key,
            } => self
                .router
                .subscribe(ctx, subject, enabled, once, key.as_ref()),
        }
    }
}

fn render(value: &Value) -> Result<ToolOutput> {
    let encoded = serde_json::to_string(value)
        .map_err(|_| Error::Protocol("cannot encode Event tool result"))?;
    Ok(ToolOutput::text(encoded))
}

pub fn model_tools(router: Arc<EventRouterSlot>) -> [Arc<dyn Tool>; 2] {
    EventToolKind::ALL.map(|kind| Arc::new(EventTool::new(router.clone(), kind)) as Arc<dyn Tool>)
}

pub(super) struct EventTool {
    router: Arc<EventRouterSlot>,
    kind: EventToolKind,
    worker_generation: OnceLock<Weak<RouterGeneration>>,
}

impl EventTool {
    pub(super) fn new(router: Arc<EventRouterSlot>, kind: EventToolKind) -> Self {
        Self {
            router,
            kind,
            worker_generation: OnceLock::new(),
        }
    }
}

impl Tool for EventTool {
    fn worker_binding(&self) -> Option<WorkerBinding> {
        // Pin at worker installation, not during direct host composition.
        let current = Arc::downgrade(&self.router.current().ok()?);
        let bound = self.worker_generation.get_or_init(|| current.clone());
        if !bound.ptr_eq(&current) {
            return None;
        }
        Some(WorkerBinding {
            implementation: WORKER.into(),
            config: Value::String(self.kind.name().into()),
        })
    }

    fn worker_effect<'a>(
        &'a self,
        ctx: ToolContext,
        arguments: &'a Value,
        request: &'a Value,
    ) -> JournalFuture<'a, Value> {
        Box::pin(async move {
            if request != arguments {
                return Err(Error::Denied("Event request differs from admitted call"));
            }
            let operation = self.kind.parse(arguments)?;
            self.kind.authorize(&ctx)?;
            let current = self.router.current()?;
            if self
                .worker_generation
                .get()
                .is_none_or(|bound| !bound.ptr_eq(&Arc::downgrade(&current)))
            {
                return Err(Error::Denied("Event worker router changed"));
            }
            current.route(&ctx, operation)
        })
    }

    fn spec(&self) -> ToolSpec {
        self.kind.spec()
    }

    fn is_available(&self) -> bool {
        self.router.is_installed().unwrap_or(false)
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        self.kind.parse(arguments).map(drop)
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            let operation = self.kind.parse(arguments)?;
            render(&self.router.current()?.route(&ctx, operation)?)
        })
    }
}

pub(crate) fn worker(definition: &WorkerTool, port: Arc<dyn EffectPort>) -> Result<Arc<dyn Tool>> {
    let kind = EventToolKind::ALL
        .into_iter()
        .find(|kind| definition.config.as_str() == Some(kind.name()))
        .ok_or(Error::Denied("unknown Event worker operation"))?;
    let tool = WorkerEvent { kind, port };
    if definition.implementation != WORKER
        || definition.spec.name != kind.name()
        || definition.spec.effect != ToolEffect::Control
        || definition.ceiling != tool.result_ceiling_bytes()
    {
        return Err(Error::Denied("invalid Event worker binding"));
    }
    Ok(Arc::new(tool))
}

struct WorkerEvent {
    kind: EventToolKind,
    port: Arc<dyn EffectPort>,
}

impl Tool for WorkerEvent {
    fn spec(&self) -> ToolSpec {
        self.kind.spec()
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        self.kind.parse(arguments).map(drop)
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            self.kind.parse(arguments)?;
            self.kind.authorize(&ctx)?;
            render(&self.port.call(&ctx.call_id, arguments)?)
        })
    }
}
