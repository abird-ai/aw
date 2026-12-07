//! Explicit model projections of typed Control methods. The host binds each tool
//! to one origin. Arguments cannot select the principal or the method.

use super::{AgentExecutionOwner, Control, InputRuntime};
use aw_agent_core::{
    Error, Result, Tool, ToolContext, ToolEffect, ToolFuture, ToolOutput, ToolSource, ToolSpec,
};
use aw_control::{
    tool_arguments, Call, ControlError, DescribeRequest, EffectState, ErrorCode, Method, Outcome,
    Request, RequestId, ResultValue,
};
use serde_json::Value;
use std::sync::Arc;

const METHODS: &[(&str, Method)] = &[
    ("harness", Method::HarnessesPrepare),
    ("alarm", Method::Alarm),
    ("fs_watch", Method::FsWatch),
    ("operations_get", Method::OperationsGet),
    ("events_read", Method::EventsRead),
    ("harnesses_get", Method::HarnessesGet),
    ("harnesses_list", Method::HarnessesList),
    ("harnesses_diff", Method::HarnessesDiff),
    ("harnesses_activate", Method::HarnessesActivate),
];

/// These names require explicit model selection, independently of file/shell mode.
pub fn selectable(name: &str) -> bool {
    METHODS.iter().any(|(tool, _)| *tool == name)
}

fn correlation() -> RequestId {
    RequestId::new("model").expect("valid fixed correlation ID")
}

impl<R> Control<R>
where
    R: InputRuntime + Send + Sync + ?Sized + 'static,
    R::Owner: AgentExecutionOwner,
{
    /// Project the named capabilities for registration with the original Agent.
    /// Empty selection exposes nothing. A requested unsupported method fails setup.
    pub fn model_tools(self: &Arc<Self>, names: &[&str]) -> Result<Vec<Arc<dyn Tool>>> {
        self.project_model_tools(names, &[])
    }

    /// Register tools while assembling the native driver that will own this Agent.
    /// Dispatch rechecks the installed source driver at the invocation boundary.
    pub fn model_tools_for_driver(self: &Arc<Self>, names: &[&str]) -> Result<Vec<Arc<dyn Tool>>> {
        self.project_model_tools(names, &[Method::Alarm])
    }

    /// Build selected tools before a native owner captures its immutable Actor Envelope.
    /// Only the native source constructors may await owner registration. Their drivers
    /// and grants are checked at dispatch.
    pub fn model_tools_for_owner_start(
        self: &Arc<Self>,
        names: &[&str],
    ) -> Result<Vec<Arc<dyn Tool>>> {
        self.project_model_tools(names, &[Method::Alarm, Method::FsWatch])
    }

    fn project_model_tools(
        self: &Arc<Self>,
        names: &[&str],
        pending_sources: &[Method],
    ) -> Result<Vec<Arc<dyn Tool>>> {
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let request = Request::new(
            correlation(),
            Call::SystemDescribe(DescribeRequest {}),
            None,
        )
        .expect("valid capability discovery");
        let Outcome::Result(ResultValue::SystemDescribe(description)) =
            self.dispatch(request).outcome
        else {
            return Err(Error::Denied("cannot discover model Control capabilities"));
        };
        let mut tools = Vec::with_capacity(names.len());
        for (index, name) in names.iter().enumerate() {
            let &(name, method) = METHODS
                .iter()
                .find(|(tool, _)| tool == name)
                .ok_or(Error::Denied("unknown model Control tool"))?;
            let driver_tool = pending_sources.contains(&method)
                && self.has_persistent_store()
                && self.runtime.source_runtime().is_some();
            if names[..index].contains(&name)
                || (!driver_tool && !description.capabilities.supports(method))
            {
                return Err(Error::Denied("duplicate or unsupported model Control tool"));
            }
            let mut schema = tool_arguments::schema_for(method, &description.capabilities)
                .map_err(|_| Error::Protocol("invalid model Control schema"))?;
            if matches!(method, Method::Alarm | Method::FsWatch) {
                if let Some(fields) = schema.get_mut("properties").and_then(Value::as_object_mut) {
                    fields.remove("turn");
                }
                if let Some(fields) = schema.get_mut("required").and_then(Value::as_array_mut) {
                    fields.retain(|field| field != "turn");
                }
            }
            if method.requires_operation_key() {
                if let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut) {
                    required.retain(|field| field.as_str() != Some("operation_key"));
                }
            }
            let spec = ToolSpec {
                name: name.into(),
                description: if method.requires_operation_key() {
                    format!(
                        "{} Omit operation_key to use this journaled call's stable key.",
                        tool_arguments::description(method)
                    )
                } else {
                    tool_arguments::description(method).into()
                },
                parameters: Value::Object(schema),
                effect: if method.is_mutating() {
                    ToolEffect::Control
                } else {
                    ToolEffect::Read
                },
            };
            tools.push(Arc::new(ControlTool {
                control: self.clone(),
                method,
                spec,
            }) as Arc<dyn Tool>);
        }
        Ok(tools)
    }
}

struct ControlTool<R: ?Sized> {
    control: Arc<Control<R>>,
    method: Method,
    spec: ToolSpec,
}

impl<R: ?Sized> ControlTool<R> {
    fn request(
        &self,
        args: &Value,
        origin: &str,
        turn: u64,
        fallback_key: impl FnOnce() -> String,
    ) -> Result<Request> {
        let mut args = args
            .as_object()
            .ok_or(Error::Denied("Control arguments must be an object"))?
            .clone();
        if matches!(self.method, Method::Alarm | Method::FsWatch) {
            if args.contains_key("turn") {
                return Err(Error::Denied("source parent is bound to this invocation"));
            }
            args.insert("turn".into(), format!("{origin}/t:{turn}").into());
        }
        if self.method.requires_operation_key() && !args.contains_key("operation_key") {
            args.insert("operation_key".into(), Value::String(fallback_key()));
        }
        tool_arguments::decode(correlation(), self.method, args)
            .map_err(|error| Error::Config(error.to_string()))
    }
}

impl<R> Tool for ControlTool<R>
where
    R: InputRuntime + Send + Sync + ?Sized + 'static,
    R::Owner: AgentExecutionOwner,
{
    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }

    fn validate(&self, args: &Value) -> Result<()> {
        self.request(args, self.control.origin_agent_ref(), 1, || {
            "model-validation".into()
        })
        .map(drop)
    }

    fn execute<'a>(&'a self, ctx: ToolContext, args: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            ctx.check_cancellation()?;
            let owner = ctx
                .execution_owner
                .as_ref()
                .ok_or(Error::Denied("Control needs a bound Agent"))?;
            let scope = ctx
                .scope
                .as_ref()
                .ok_or(Error::Denied("Control needs a journaled Turn"))?;
            if ctx.actor != self.control.caller
                || ctx.identity.actor != ctx.actor
                || ctx.source != ToolSource::trusted_host()
                || ctx.effect != self.spec.effect
                || owner.canonical_ref() != self.control.origin_agent_ref()
                || owner.session_id() != scope.session_id
                || owner.branch_id() != scope.branch_id
                || ctx.call_id.is_empty()
            {
                return Err(Error::Denied(
                    "model Control invocation differs from its trusted binding",
                ));
            }
            let mut request = self.request(args, owner.canonical_ref(), ctx.turn_id, || {
                tool_arguments::invocation_key(self.method, ctx.turn_id, &ctx.call_id)
                    .as_str()
                    .to_owned()
            })?;
            if let Call::EventsRead(read) = &mut request.call {
                read.limit_for_budget(ctx.result_budget_bytes)
                    .map_err(|_| Error::Limit("insufficient Event read budget"))?;
            }
            let key = request.operation_key.clone();
            let response = if let (Call::FsWatch(_), Ok(runtime)) =
                (&request.call, tokio::runtime::Handle::try_current())
            {
                // Arming can walk a directory tree or hash a file. Keep this work
                // off the model executor and preserve the admitted keyed outcome.
                let control = self.control.clone();
                let id = request.id.clone();
                runtime.spawn_blocking(move || control.dispatch(request)).await.unwrap_or_else(|_| {
                    aw_control::Response::error(id, ControlError {
                        code: ErrorCode::Unavailable,
                        message: "The file watch reply was lost. Recover the original operation key.".into(),
                        effect_state: EffectState::Unknown,
                    })
                })
            } else if self.method.requires_operation_key() {
                // Supported keyed mutations are synchronous once admitted.
                // Keep the owner's actual outcome even if the caller disconnects.
                self.control.dispatch(request)
            } else {
                tokio::select! {
                    biased;
                    _ = ctx.cancelled() => return Err(Error::Cancelled),
                    reply = self.control.dispatch_async(request) => reply,
                }
            };
            let (value, failed, effect) = match response.outcome {
                Outcome::Result(value) => (
                    tool_arguments::result_value(value),
                    false,
                    if key.is_some() {
                        EffectState::Accepted
                    } else {
                        EffectState::NotStarted
                    },
                ),
                Outcome::Error(error) => (serde_json::to_value(&error), true, error.effect_state),
            };
            if key.is_none() {
                ctx.check_cancellation()?;
            }
            let mut value = value.map_err(|_| Error::Protocol("invalid Control result"))?;
            if let Some(key) = &key {
                value["operation_key"] = Value::String(key.as_str().into());
            }
            let mut content = serde_json::to_string(&value)
                .map_err(|_| Error::Protocol("cannot encode Control result"))?;
            if content.len() > ctx.result_budget_bytes {
                let error = ControlError {
                    code: ErrorCode::LimitExceeded,
                    message: "Control result exceeds this tool call's byte budget.".into(),
                    effect_state: effect,
                };
                let mut value = serde_json::to_value(error)
                    .map_err(|_| Error::Protocol("invalid Control error"))?;
                if let Some(key) = key {
                    value["operation_key"] = Value::String(key.as_str().into());
                }
                content = value.to_string();
                if content.len() > ctx.result_budget_bytes {
                    return Err(Error::Limit("Control result exceeds tool budget"));
                }
                return Ok(ToolOutput::error(content));
            }
            Ok(if failed {
                ToolOutput::error(content)
            } else {
                ToolOutput::text(content)
            })
        })
    }
}
