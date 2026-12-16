//! Trusted ABI 3 Agent callbacks. Registration is inert; Agent binding selects
//! Hook disclosures. A Tool still needs its exact independent source grant.
use super::{callback::Callback, scoped_tool_name, ProcessInvocation};
use aw_agent_core::{
    extension::{Hook, HookContext, HookEvent, HookFuture},
    extension_registry::authoring::PreparedExtensionTool,
    tool::{ToolContext, ToolEffect, ToolFuture, ToolOutput, ToolSpec},
    Agent, AsyncView, CancellationToken, ComponentVersion, Error, PrincipalId, Result, Tool,
    ToolSelection, ToolVisibilityScope, ViewFailure,
};
use aw_agent_kernel::hook_contract::{HookFlow, Stage};
use aw_control::process_extension::{
    Body, Declaration, DefinitionRef, Fault, Port, Role, ToolView,
};
use serde_json::{json, Value};
use std::{num::NonZeroU64, sync::Arc};
use tokio::time::Instant;

pub struct ProcessTool {
    callback: Callback,
    name: String,
}

pub struct ProcessAgentHook {
    callback: Callback,
    name: String,
}

/// Host presentation only. A validated, already-authorized Agent snapshot
/// releases title, lifecycle and admission, not identity, ACLs or Turn data.
pub struct ProcessAgentView(Callback);

pub struct ProcessViewRequest {
    pub deadline: Instant,
    pub cancellation: CancellationToken,
}

fn object_to_text_without_ports(decl: &Declaration) -> bool {
    decl.requested_ports.is_empty()
        && decl.input_schema.get()["type"] == "object"
        && decl.result_schema.get() == &json!({"type":"string"})
}

impl ProcessAgentView {
    pub(super) fn new(callback: Callback) -> Result<Self> {
        if !object_to_text_without_ports(callback.declaration()) {
            return Err(Error::Denied(
                "Agent View requires object input, text output and no ports",
            ));
        }
        Ok(Self(callback))
    }
}

impl AsyncView for ProcessAgentView {
    type Resource = aw_control::AgentView;
    type Query = ProcessViewRequest;
    type Output = String;

    async fn read_async(
        &self,
        resource: &Self::Resource,
        query: Self::Query,
    ) -> std::result::Result<String, ViewFailure> {
        if !resource.permissions.view {
            return Err(ViewFailure::Denied);
        }
        resource.validate().map_err(|_| ViewFailure::StaleSchema)?;
        let input = Body::new(json!({
            "title": resource.title,
            "lifecycle": resource.lifecycle,
            "admission": resource.admission,
        }))
        .map_err(|_| ViewFailure::StaleSchema)?;
        let call = invocation(query.deadline, &query.cancellation);
        match self.0.invoke(call.into(), input).await {
            Ok(Ok(body)) => match body.into_value() {
                Value::String(value) => Ok(value),
                _ => Err(ViewFailure::ExecutionFailed),
            },
            Ok(Err(Fault::PermissionDenied)) => Err(ViewFailure::Denied),
            Ok(Err(Fault::InvalidArgument)) => Err(ViewFailure::StaleSchema),
            Ok(Err(Fault::Unavailable | Fault::Conflict))
            | Err(Error::Unavailable(_) | Error::Conflict(_) | Error::Timeout | Error::Cancelled) => {
                Err(ViewFailure::Unavailable)
            }
            Err(Error::Denied(_)) if !self.0.available() => Err(ViewFailure::Unavailable),
            Err(Error::Denied(_)) => Err(ViewFailure::StaleSchema),
            _ => Err(ViewFailure::ExecutionFailed),
        }
    }
}

#[cfg(feature = "native-ui")]
mod status {
    use super::*;
    use aw_agent_core::extension_registry::authoring::ui::{
        AsyncStatus, Line, RegistryError, Slot, Tone, MAX_TEXT_BYTES,
    };

    pub struct ProcessStatus(Callback);
    pub struct ProcessStatusRequest {
        /// Explicit public text, not a UI Context or a State read.
        pub status: String,
        pub deadline: Instant,
        pub cancellation: CancellationToken,
    }

    impl ProcessStatus {
        pub(crate) fn validate(decl: &Declaration) -> Result<()> {
            if !object_to_text_without_ports(decl) {
                return Err(Error::Denied(
                    "UI status requires object input, text output and no ports",
                ));
            }
            Ok(())
        }
        pub(crate) fn new(callback: Callback) -> Result<Self> {
            Self::validate(callback.declaration())?;
            Ok(Self(callback))
        }
    }

    impl AsyncStatus for ProcessStatus {
        type Input = ProcessStatusRequest;
        async fn project(
            &self,
            slot: Slot,
            input: Self::Input,
        ) -> std::result::Result<Line, RegistryError> {
            if input.status.len() > MAX_TEXT_BYTES {
                return Err(RegistryError::InvalidContribution);
            }
            let body = Body::new(json!({"slot":slot, "status":input.status}))
                .map_err(|_| RegistryError::InvalidContribution)?;
            let call = invocation(input.deadline, &input.cancellation);
            let text = self
                .0
                .invoke(call.into(), body)
                .await
                .map_err(|_| RegistryError::HostRejected)?
                .map_err(|_| RegistryError::HostRejected)?;
            let Value::String(text) = text.into_value() else {
                return Err(RegistryError::InvalidHostResponse);
            };
            Ok(Line::plain(text, Tone::Normal))
        }
    }
}

#[cfg(feature = "native-ui")]
pub use status::{ProcessStatus, ProcessStatusRequest};

pub(super) fn model_name(pin: &DefinitionRef) -> Result<String> {
    // The separator must identify one owner, even when local IDs contain it.
    if pin.owner.as_str().contains("__") {
        return Err(Error::Denied("ambiguous Extension Tool namespace"));
    }
    scoped_tool_name(pin.owner.as_str(), pin.id.as_str())
}

fn agent_deadline() -> Result<Instant> {
    aw_agent_core::cancellation::current_deadline().ok_or(Error::Denied(
        "Process Agent callback requires a dispatch deadline",
    ))
}

fn invocation(deadline: Instant, cancellation: &CancellationToken) -> ProcessInvocation<'_> {
    ProcessInvocation {
        deadline,
        cancellation,
        nested_calls: 0,
        setting: None,
    }
}

fn fault(error: Fault) -> Error {
    match error {
        Fault::UnknownOutcome => {
            Error::Unavailable("unknown Process callback outcome; inspect before retry")
        }
        Fault::Conflict => Error::Conflict("Process callback conflict"),
        Fault::Unavailable => Error::Unavailable("Process callback unavailable"),
        Fault::LimitExceeded => Error::Limit("Process callback limit exceeded"),
        Fault::InvalidArgument | Fault::PermissionDenied => {
            Error::Denied("Process callback refused")
        }
    }
}

impl ProcessTool {
    pub(super) fn prepare(
        callback: Callback,
        epoch: NonZeroU64,
    ) -> Result<PreparedExtensionTool<Self>> {
        if !object_to_text_without_ports(callback.declaration()) {
            return Err(Error::Denied(
                "Agent Tool requires object input, text output and no ports",
            ));
        }
        let pin = callback.definition().clone();
        let name = model_name(&pin)?;
        PreparedExtensionTool::new(
            pin.owner.as_str(),
            epoch.get(),
            ComponentVersion::new(pin.revision.as_str(), pin.contract_version.get())?,
            Arc::new(Self { callback, name }),
        )?
        .with_local_id(pin.id.as_str())
    }
}

impl Tool for ProcessTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: self.name.clone(),
            description: format!("Extension Tool {}", self.name),
            parameters: self.callback.declaration().input_schema.get().clone(),
            effect: ToolEffect::Unknown,
        }
    }
    fn is_available(&self) -> bool {
        self.callback.available()
    }
    fn validate(&self, args: &Value) -> Result<()> {
        self.callback.require_available()?;
        if !args.is_object() || Body::validate_input(args).is_err() || !self.callback.accepts(args)
        {
            return Err(Error::Denied("invalid Process Tool arguments"));
        }
        Ok(())
    }
    fn execute<'a>(&'a self, ctx: ToolContext, args: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            ctx.check_cancellation()?;
            let input =
                Body::new(args.clone()).map_err(|_| Error::Limit("invalid Process Tool input"))?;
            let call = invocation(agent_deadline()?, &ctx.cancellation);
            let output = tokio::select! {
                biased;
                _ = ctx.cancelled() => return Err(Error::Cancelled),
                result = self.callback.invoke(call.into(), input) => result?.map_err(fault)?,
            };
            ctx.check_cancellation()?;
            match output.into_value() {
                Value::String(text) => Ok(ToolOutput::text(text)),
                _ => Err(Error::Protocol("invalid Process Tool result")),
            }
        })
    }
}

impl ProcessAgentHook {
    pub(super) fn new(callback: Callback) -> Result<Self> {
        let decl = callback.declaration();
        let valid = match decl.requested_ports.as_slice() {
            [] | [Port::ToolsInspect] => true,
            [Port::ToolsInspect, Port::ToolsSetVisible]
            | [Port::ToolsSetVisible, Port::ToolsInspect] => {
                decl.definition.role == Role::PromptHook
            }
            _ => false,
        };
        if !valid || decl.result_schema.get() != &json!({"enum":["allow","veto"]}) {
            return Err(Error::Denied("unsupported Process Agent gate contract"));
        }
        let pin = &decl.definition;
        let name = format!("ext.{}.{}", pin.owner.as_str(), pin.id.as_str());
        Ok(Self { callback, name })
    }

    /// Activate this exact gate for the Agent's Actor. Authorize disclosure
    /// of one Tool view on each matching callback. Only a Prompt gate may
    /// also receive a matching, independently authorized visibility scope.
    pub fn bind_tools(
        self: &Arc<Self>,
        agent: &mut Agent,
        scope: ToolSelection,
        view: ToolView,
        visibility: Option<ToolVisibilityScope>,
    ) -> Result<()> {
        let ports = &self.callback.declaration().requested_ports;
        if !ports.contains(&Port::ToolsInspect)
            || ports.contains(&Port::ToolsSetVisible) != visibility.is_some()
            || visibility.as_ref().is_some_and(|permit| {
                view != ToolView::Visible || !permit.matches_selection(&scope)
            })
        {
            return Err(Error::Denied(
                "Process gate requires matching Tool releases",
            ));
        }
        let pins = super::tool_inspect::pins(&scope, scope.names())?;
        agent.register_host_hook(Arc::new(ToolGate {
            gate: self.clone(),
            actor: agent.actor().clone(),
            scope,
            pins,
            view,
            visibility,
        }))
    }

    fn dispatch<'a>(
        &'a self,
        event: HookEvent,
        release: Option<(&'a ToolGate, HookContext<'a>)>,
    ) -> HookFuture<'a> {
        Box::pin(async move {
            // No transcript, account, signed evidence, arguments or result body.
            let data = match (self.callback.definition().role, &event) {
                (Role::PromptHook, HookEvent::Prompt { input, .. }) => json!({"prompt":input}),
                (Role::ToolCallHook, HookEvent::ToolCall { call, .. }) => {
                    json!({"tool":call.name,"id":call.id})
                }
                (Role::ToolResultHook, HookEvent::ToolResult { call, receipt, .. }) => {
                    json!({"tool":call.name,"id":call.id,"is_error":receipt.is_error,"truncated":receipt.truncated})
                }
                _ => return Ok(HookFlow::Next(Some(event))),
            };
            let input = Body::new(data).map_err(|_| Error::Limit("invalid Process Hook input"))?;
            let cancellation = CancellationToken::new();
            let mut call =
                super::ScopedProcessInvocation::from(invocation(agent_deadline()?, &cancellation));
            if let Some((binding, ctx)) = release {
                let inspection = ctx
                    .tools
                    .ok_or(Error::Denied("Process gate requires live Tool inspection"))?;
                if inspection.actor() != &binding.actor
                    || !std::ptr::eq(inspection.selection(), &binding.scope)
                    || ctx.tool_visibility.is_some() != binding.visibility.is_some()
                {
                    return Err(Error::Denied("Process gate Tool scope changed"));
                }
                call.bind_caller(inspection.actor())?;
                call.base.nested_calls = if binding.visibility.is_some() { 2 } else { 1 };
                call.tools = Some(super::tool_inspect::ToolRead::from_pins(
                    inspection,
                    binding.view,
                    ctx.tool_visibility,
                    binding.pins.as_slice().into(),
                )?);
            } else if !self.callback.declaration().requested_ports.is_empty() {
                return Err(Error::Denied("Process gate requires explicit Tool binding"));
            }
            let verdict = self.callback.invoke(call, input).await?.map_err(fault)?;
            if verdict.get() != "allow" {
                return Err(Error::Denied("Process Agent Hook veto"));
            }
            Ok(HookFlow::Next(Some(event)))
        })
    }
}

impl Hook for ProcessAgentHook {
    fn name(&self) -> &str {
        &self.name
    }
    fn wants_stage(&self, stage: Stage) -> bool {
        matches!(
            (self.callback.definition().role, stage),
            (Role::PromptHook, Stage::Context)
                | (Role::ToolCallHook | Role::ToolResultHook, Stage::Tool)
        )
    }
    fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        self.dispatch(event, None)
    }
}

// Pin the registered implementation, never the registry or a live grant.
struct ToolGate {
    gate: Arc<ProcessAgentHook>,
    actor: PrincipalId,
    scope: ToolSelection,
    pins: Vec<DefinitionRef>,
    view: ToolView,
    visibility: Option<ToolVisibilityScope>,
}

impl Hook for ToolGate {
    fn name(&self) -> &str {
        self.gate.name()
    }
    fn wants_stage(&self, stage: Stage) -> bool {
        self.gate.wants_stage(stage)
    }
    fn tool_scope(&self) -> Option<&ToolSelection> {
        Some(&self.scope)
    }
    fn tool_visibility_scope(&self) -> Option<&ToolVisibilityScope> {
        self.visibility.as_ref()
    }
    fn on_hook<'a>(&'a self, ctx: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        self.gate.dispatch(event, Some((self, ctx)))
    }
}
