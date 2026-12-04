//! Explicit MCP tools over an existing, authenticated AW control endpoint.
//! Transport IDs correlate replies; caller-supplied operation keys retain
//! original construction, Queue and Control custody. No execution owner lives here.

use aw_agent_core::{tool::MAX_TOOL_RESULT_BYTES, Error, Result};
use aw_control::{
    Call, ControlError, DescribeRequest, EffectState, ErrorCode, Method, OperationKey, Outcome,
    Request, RequestId, Response, ResultValue,
};
use aw_host::{
    service::{AgentExecutionOwner, InputRuntime},
    Control,
};
use aw_tools::budget::{json_len, SerializedResultBytes};
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData,
        Implementation, ListToolsResult, PaginatedRequestParams, ProtocolVersion,
        ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
    },
    service::{QuitReason, RequestContext},
    RoleServer, ServerHandler, ServiceExt,
};
use serde_json::{Map, Value};
use std::{
    borrow::Cow,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::Semaphore,
};
use tokio_util::sync::CancellationToken;

mod framing;

#[cfg(test)]
mod bounds_tests;
#[cfg(test)]
mod tests;

const MAX_CONCURRENT_CALLS: u32 = 16;
// Leave connection capacity for reads and explicit work control during watches.
const MAX_CONCURRENT_WATCHES: u32 = 8;
/// Allow MCP routing metadata around the existing bounded AW arguments.
const MAX_MCP_REQUEST_BYTES: usize = aw_control::MAX_REQUEST_BYTES + 8 * 1024;
const PROTOCOLS: [ProtocolVersion; 2] =
    [ProtocolVersion::V_2026_07_28, ProtocolVersion::V_2025_11_25];

/// Optional stdio/local adapter over the original bound control service.
///
/// Constructing this adapter verifies discovery and starts no transport or
/// Agent. Each tool call still passes through current Store authorization.
/// Normal transport shutdown waits for entered dispatches; dropping the serving
/// future or killing the process cannot promise delivery of their responses.
pub struct ControlServer<R: ?Sized> {
    control: Arc<Control<R>>,
    tools: Vec<Tool>,
    permits: Arc<Semaphore>,
    watches: Arc<Semaphore>,
    watch_closing: CancellationToken,
    closing: AtomicBool,
}

impl<R> ControlServer<R>
where
    R: InputRuntime + Send + Sync + 'static + ?Sized,
    R::Owner: AgentExecutionOwner,
{
    pub fn new(control: Arc<Control<R>>) -> Result<Self> {
        let request = Request::new(
            internal_id(),
            Call::SystemDescribe(DescribeRequest {}),
            None,
        )
        .expect("the internal discovery request is valid");
        let description = match control.dispatch(request).outcome {
            Outcome::Result(ResultValue::SystemDescribe(description)) => description,
            _ => return Err(Error::Denied("MCP control discovery is not authorized")),
        };
        let tools = Method::ALL
            .into_iter()
            .filter(|method| description.capabilities.supports(*method))
            .map(tool_definition)
            .collect::<Result<Vec<_>>>()?;
        if json_len(&tools)
            .map_err(|_| Error::Protocol("MCP tool definitions cannot be encoded"))?
            > MAX_TOOL_RESULT_BYTES
        {
            return Err(Error::Limit("MCP tool definitions exceed their byte limit"));
        }
        Ok(Self {
            control,
            tools,
            permits: Arc::new(Semaphore::new(MAX_CONCURRENT_CALLS as usize)),
            watches: Arc::new(Semaphore::new(MAX_CONCURRENT_WATCHES as usize)),
            watch_closing: CancellationToken::new(),
            closing: AtomicBool::new(false),
        })
    }

    /// Serve one explicit connection using the official bounded JSON-RPC codec.
    ///
    /// At most 16 requests may await replies on one connection, including
    /// cancelled IDs retained until disconnect. Reconnect after exhausting that
    /// window; overflow or reuse of a pending/cancelled ID closes the connection.
    /// A disconnect ends response delivery, never
    /// accepted AW work. No implicit
    /// retry or AW cancellation is attached to MCP request cancellation.
    pub async fn serve<Read, Write>(self, reader: Read, writer: Write) -> Result<()>
    where
        Read: AsyncRead + Send + Unpin + 'static,
        Write: AsyncWrite + Send + Unpin + 'static,
    {
        let (transport, invalid_frame) = framing::bounded(reader, writer);
        let server = Arc::new(self);
        let _watch_cancellation = server.watch_closing.clone().drop_guard();
        let result = match ServiceExt::serve(server.clone(), transport).await {
            Ok(running) => match running.waiting().await {
                Ok(QuitReason::Closed | QuitReason::Cancelled) => Ok(()),
                _ => Err(Error::Transport("MCP serving task failed")),
            },
            Err(_) => Err(Error::Protocol("MCP connection initialization failed")),
        };
        // Late SDK handler futures cannot enter after the drain starts. Permits
        // stay with entered dispatch work even when its response waiter is lost.
        server.closing.store(true, Ordering::Release);
        server.watch_closing.cancel();
        let _watches_drained = server
            .watches
            .clone()
            .acquire_many_owned(MAX_CONCURRENT_WATCHES)
            .await
            .map_err(|_| Error::Transport("MCP observation drain failed"))?;
        let _drained = server
            .permits
            .clone()
            .acquire_many_owned(MAX_CONCURRENT_CALLS)
            .await
            .map_err(|_| Error::Transport("MCP dispatch drain failed"))?;
        if invalid_frame.load(Ordering::Acquire) {
            return Err(Error::Protocol(
                "MCP input is malformed, oversized, reuses a pending/cancelled ID, or exceeds the 16-request connection window",
            ));
        }
        result
    }
}

/// Serve the explicitly selected process stdio; stdout is reserved for MCP.
pub async fn serve_stdio<R>(control: Arc<Control<R>>) -> Result<()>
where
    R: InputRuntime + Send + Sync + 'static + ?Sized,
    R::Owner: AgentExecutionOwner,
{
    ControlServer::new(control)?
        .serve(tokio::io::stdin(), tokio::io::stdout())
        .await
}

impl<R> ServerHandler for ControlServer<R>
where
    R: InputRuntime + Send + Sync + 'static + ?Sized,
    R::Owner: AgentExecutionOwner,
{
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("aw", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "AW tools use the configured caller and Agent origin. Reuse an operation_key \
                 only for the same keyed mutation intent. After a lost reply, inspect \
                 aw_operations_get with that key. CAS writes use expected_revision; inspect \
                 current state after an uncertain reply. MCP cancellation does not cancel an AW Turn.",
            )
    }

    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(&PROTOCOLS)
    }

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> std::result::Result<ListToolsResult, ErrorData> {
        if request.is_some_and(|request| request.cursor.is_some()) {
            return Err(ErrorData::invalid_params(
                "AW tool catalog has no cursor",
                None,
            ));
        }
        Ok(ListToolsResult::with_all_items(self.tools.clone()))
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.tools.iter().find(|tool| tool.name == name).cloned()
    }

    async fn call_tool(
        &self,
        params: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<CallToolResponse, ErrorData> {
        let Some(method) = Method::ALL
            .into_iter()
            .find(|method| tool_name(*method) == params.name)
            .filter(|_| self.tools.iter().any(|tool| tool.name == params.name))
        else {
            return Err(ErrorData::invalid_params("Unknown AW tool", None));
        };
        if params.input_responses.is_some() || params.request_state.is_some() {
            return Ok(tool_error(control_error(
                ErrorCode::Unsupported,
                "AW control tools do not accept interactive continuation state.",
                EffectState::NotStarted,
            )));
        }
        let request = match decode_arguments(method, params.arguments.unwrap_or_default()) {
            Ok(request) => request,
            Err(error) => return Ok(tool_error(error)),
        };
        if context.ct.is_cancelled() || self.closing.load(Ordering::Acquire) {
            return Ok(tool_error(control_error(
                ErrorCode::Unavailable,
                "The MCP request ended before AW dispatch.",
                EffectState::NotStarted,
            )));
        }
        if method == Method::ObservationsWatch {
            let Ok(_permit) = self.watches.clone().try_acquire_owned() else {
                return Ok(tool_error(control_error(
                    ErrorCode::Unavailable,
                    "AW MCP observation capacity is full.",
                    EffectState::NotStarted,
                )));
            };
            // Dropping this read future releases only observation capacity.
            // It never signals the original Agent or changes accepted work.
            let cancelled = || {
                tool_error(control_error(
                    ErrorCode::Unavailable,
                    "The MCP observation ended without a snapshot.",
                    EffectState::NotStarted,
                ))
            };
            return Ok(tokio::select! {
                biased;
                _ = context.ct.cancelled() => cancelled(),
                _ = self.watch_closing.cancelled() => cancelled(),
                response = self.control.dispatch_async(request) => project_response(method, response),
            });
        }
        let Ok(permit) = self.permits.clone().try_acquire_owned() else {
            return Ok(tool_error(control_error(
                ErrorCode::Unavailable,
                "AW MCP dispatch capacity is full.",
                EffectState::NotStarted,
            )));
        };
        if self.closing.load(Ordering::Acquire) {
            return Ok(tool_error(control_error(
                ErrorCode::Unavailable,
                "The MCP connection ended before AW dispatch.",
                EffectState::NotStarted,
            )));
        }
        let control = self.control.clone();
        let dispatched = if method == Method::AgentsClose {
            // Close retains original lifecycle work through response loss.
            // Dropping the JoinHandle detaches only this waiter; its owned task
            // keeps the dispatch permit until the original close future ends.
            tokio::spawn(async move {
                let _permit = permit;
                control.dispatch_async(request).await
            })
            .await
        } else {
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                control.dispatch(request)
            })
            .await
        };
        Ok(match dispatched {
            Ok(response) => project_response(method, response),
            Err(_) => tool_error(control_error(
                ErrorCode::Internal,
                "AW dispatch ended without a reliable response; inspect original state.",
                if method.is_mutating() {
                    EffectState::Unknown
                } else {
                    EffectState::NotStarted
                },
            )),
        })
    }
}

fn internal_id() -> RequestId {
    RequestId::new("mcp").expect("the internal correlation ID is valid")
}

fn decode_arguments(
    method: Method,
    mut arguments: Map<String, Value>,
) -> std::result::Result<Request, ControlError> {
    let invalid = || {
        control_error(
            ErrorCode::InvalidArgument,
            "Arguments do not match the closed AW tool contract.",
            EffectState::NotStarted,
        )
    };
    let operation_key = if method.requires_operation_key() {
        Some(
            serde_json::from_value::<OperationKey>(
                arguments.remove("operation_key").ok_or_else(invalid)?,
            )
            .map_err(|_| invalid())?,
        )
    } else {
        // operations.get owns its lookup key inside the original parameters.
        None
    };
    let raw = serde_json::value::to_raw_value(&arguments).map_err(|_| invalid())?;
    if raw.get().len() > aw_control::MAX_REQUEST_BYTES {
        return Err(control_error(
            ErrorCode::LimitExceeded,
            "AW tool arguments exceed their byte limit.",
            EffectState::NotStarted,
        ));
    }
    let call = Call::decode_params(method, &raw).map_err(|_| invalid())?;
    let request = Request::new(internal_id(), call, operation_key).map_err(|_| invalid())?;
    if json_len(&request).map_err(|_| invalid())? > aw_control::MAX_REQUEST_BYTES {
        return Err(control_error(
            ErrorCode::LimitExceeded,
            "AW control request exceeds its byte limit.",
            EffectState::NotStarted,
        ));
    }
    Ok(request)
}

fn project_response(method: Method, response: Response) -> CallToolResponse {
    let effect_state = match &response.outcome {
        Outcome::Error(error) => error.effect_state,
        Outcome::Result(_) if method.is_mutating() => EffectState::Accepted,
        Outcome::Result(_) => EffectState::NotStarted,
    };
    let mut result = match response.outcome {
        Outcome::Error(error) => return tool_error(error),
        Outcome::Result(value) => match result_value(value)
            .and_then(|value| serde_json::to_string(&value).map(|text| (value, text)))
        {
            Ok((value, text)) => {
                let mut result = CallToolResult::success(vec![ContentBlock::text(text)]);
                result.structured_content = Some(value);
                result
            }
            Err(_) => {
                return tool_error(control_error(
                    ErrorCode::Internal,
                    "The original AW result cannot be encoded; inspect original state.",
                    effect_state,
                ))
            }
        },
    };
    if aw_mcp_protocol::serialized_result_len(&result)
        .is_ok_and(|bytes| bytes > MAX_TOOL_RESULT_BYTES)
    {
        // Never fit by truncating the JSON copy into an invalid document.
        result.content = vec![ContentBlock::text(
            "The complete result is in structuredContent. Its JSON text copy was omitted to fit the MCP result limit.",
        )];
    }
    match aw_mcp_protocol::fit_complete_result(
        result,
        SerializedResultBytes::new(MAX_TOOL_RESULT_BYTES)
            .expect("the MCP result byte ceiling is positive"),
    ) {
        Ok(result) => result.into(),
        Err(_) => tool_error(control_error(
            ErrorCode::LimitExceeded,
            "The complete AW result exceeds the MCP limit; inspect through the original control API.",
            effect_state,
        )),
    }
}

fn result_value(value: ResultValue) -> serde_json::Result<Value> {
    match value {
        ResultValue::SystemDescribe(value) => serde_json::to_value(value),
        ResultValue::AgentsGet(value)
        | ResultValue::AgentsCreate(value)
        | ResultValue::AgentsClose(value)
        | ResultValue::AgentsEdit(value)
        | ResultValue::AgentsAdmission(value)
        | ResultValue::AgentsAccessSet(value) => serde_json::to_value(value),
        ResultValue::AgentsList(value) => serde_json::to_value(value),
        ResultValue::SandboxesList(value) => serde_json::to_value(value),
        ResultValue::AgentsAccessList(value) => serde_json::to_value(value),
        ResultValue::AgentsSend(value) => serde_json::to_value(value),
        ResultValue::InputsList(value) => serde_json::to_value(value),
        ResultValue::InputsRead(value) => serde_json::to_value(value),
        ResultValue::InputsAdd(value)
        | ResultValue::InputsEdit(value)
        | ResultValue::InputsDelete(value)
        | ResultValue::InputsSend(value) => serde_json::to_value(value),
        ResultValue::HarnessesPrepare(value) => serde_json::to_value(value),
        ResultValue::HarnessesList(value) => serde_json::to_value(value),
        ResultValue::HarnessesGet(value) => serde_json::to_value(value),
        ResultValue::HarnessesFork(value) => serde_json::to_value(value),
        ResultValue::HarnessesDiff(value) => serde_json::to_value(value),
        ResultValue::HarnessesBinding(value) => serde_json::to_value(value),
        ResultValue::HarnessesForTurn(value) => serde_json::to_value(value),
        ResultValue::HarnessesActivate(value) => serde_json::to_value(value),
        ResultValue::JobsGet(value) => serde_json::to_value(value),
        ResultValue::JobsCancel(value) => serde_json::to_value(value),
        ResultValue::OperationsGet(value) => serde_json::to_value(value),
        ResultValue::ObservationsRead(value) | ResultValue::ObservationsWatch(value) => {
            serde_json::to_value(value)
        }
    }
}

fn control_error(
    code: ErrorCode,
    message: &'static str,
    effect_state: EffectState,
) -> ControlError {
    ControlError {
        code,
        message: message.into(),
        effect_state,
    }
}

fn tool_error(error: ControlError) -> CallToolResponse {
    let value = serde_json::to_value(&error).unwrap_or_else(|_| {
        let effect_state = match error.effect_state {
            EffectState::NotStarted => "not_started",
            EffectState::Accepted => "accepted",
            EffectState::Unknown => "unknown",
        };
        serde_json::json!({
            "code": "internal",
            "message": "The AW error could not be encoded; inspect original state.",
            "effect_state": effect_state,
        })
    });
    CallToolResult::structured_error(value).into()
}

fn tool_name(method: Method) -> &'static str {
    match method {
        Method::SystemDescribe => "aw_system_describe",
        Method::AgentsGet => "aw_agents_get",
        Method::AgentsList => "aw_agents_list",
        Method::SandboxesList => "aw_sandboxes_list",
        Method::AgentsCreate => "aw_agents_create",
        Method::AgentsClose => "aw_agents_close",
        Method::AgentsEdit => "aw_agents_edit",
        Method::AgentsAdmission => "aw_agents_admission",
        Method::AgentsAccessList => "aw_agents_access_list",
        Method::AgentsAccessSet => "aw_agents_access_set",
        Method::AgentsSend => "aw_agents_send",
        Method::InputsList => "aw_inputs_list",
        Method::InputsRead => "aw_inputs_read",
        Method::InputsAdd => "aw_inputs_add",
        Method::InputsEdit => "aw_inputs_edit",
        Method::InputsDelete => "aw_inputs_delete",
        Method::InputsSend => "aw_inputs_send",
        Method::HarnessesPrepare => "aw_harnesses_prepare",
        Method::HarnessesList => "aw_harnesses_list",
        Method::HarnessesGet => "aw_harnesses_get",
        Method::HarnessesFork => "aw_harnesses_fork",
        Method::HarnessesDiff => "aw_harnesses_diff",
        Method::HarnessesBinding => "aw_harnesses_binding",
        Method::HarnessesForTurn => "aw_harnesses_for_turn",
        Method::HarnessesActivate => "aw_harnesses_activate",
        Method::JobsGet => "aw_jobs_get",
        Method::JobsCancel => "aw_jobs_cancel",
        Method::OperationsGet => "aw_operations_get",
        Method::ObservationsRead => "aw_observations_read",
        Method::ObservationsWatch => "aw_observations_watch",
    }
}

fn tool_definition(method: Method) -> Result<Tool> {
    let mut schema = method.params_schema();
    let schema = schema
        .as_object_mut()
        .ok_or(Error::Protocol("AW parameter schema must be an object"))?;
    if method.requires_operation_key() {
        schema
            .entry("properties")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or(Error::Protocol("AW schema properties must be an object"))?
            .insert("operation_key".into(), OperationKey::schema());
        schema
            .entry("required")
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or(Error::Protocol("AW required properties must be an array"))?
            .push(Value::String("operation_key".into()));
    }
    let description = match method {
        Method::SystemDescribe => "Describe the bound AW origin, control capabilities and limits.",
        Method::AgentsGet => "Read current Agent state with current authorization.",
        Method::AgentsList => "List a bounded page of currently visible Agents in a Project.",
        Method::SandboxesList => "List logical Sandbox metadata in the bound Project. Use next_cursor for the next page; request a smaller limit if the complete result exceeds the MCP byte limit.",
        Method::AgentsCreate => "Create and activate an Agent through the configured host. Keep operation_key for this exact intent; inspect aw_operations_get after uncertainty.",
        Method::AgentsClose => "Close an Agent using expected_revision through its original lifecycle owner. Closing may precede terminal settlement; inspect current state after response loss. MCP cancellation does not cancel an entered close.",
        Method::AgentsEdit => "Set an Agent title using expected_revision. Inspect current state after an uncertain reply.",
        Method::AgentsAdmission => "Open or hold Agent admission using expected_revision; this does not cancel an active Turn.",
        Method::AgentsAccessList => "Read the Agent owner, explicit access grants and current permissions.",
        Method::AgentsAccessSet => "Set an Agent access grant using expected_revision. Explicit permissions:null revokes the grant.",
        Method::AgentsSend => "Commit input through the original Agent Queue. Keep operation_key for this exact intent; acceptance is not Turn completion.",
        Method::InputsList => "Read the complete bounded order and intent of staged inputs without loading their text.",
        Method::InputsRead => "Read a bounded UTF-8 text chunk from one staged input at an exact plan revision. Offsets and limits count bytes.",
        Method::InputsAdd => "Add staged input drafts using expected_revision and operation_key. Keep the key and exact arguments after response loss.",
        Method::InputsEdit => "Edit or reorder one staged input using expected_revision and operation_key. Keep the key and exact arguments after response loss.",
        Method::InputsDelete => "Delete selected staged input drafts using expected_revision and operation_key. Keep the key and exact arguments after response loss.",
        Method::InputsSend => "Commit staged inputs through their original Queue or Control owners using expected_revision and operation_key. Acceptance is not Turn completion.",
        Method::HarnessesPrepare => "Persist a private immutable harness candidate. Keep operation_key and inspect aw_operations_get after uncertainty. This does not resolve executable code or activate an Agent.",
        Method::HarnessesList => "List the caller's private harness revisions and digests for one Agent (default: the bound origin), including inactive candidates. Continue with next_after; use aw_harnesses_get for a definition.",
        Method::HarnessesGet => "Read an authorized exact harness candidate and its normalized definition.",
        Method::HarnessesFork => "Read a harness candidate as an editable local definition, optionally with a proposed name. This creates no persistent draft.",
        Method::HarnessesDiff => "Compare two authorized exact harness candidates by semantic fields, settings and component dependencies.",
        Method::HarnessesBinding => "Read the authorized exact native harness binding of an Agent, or explicit null for an unbound Agent. This does not activate or resolve code.",
        Method::HarnessesForTurn => "Read the harness binding recorded when one exact local Turn was admitted. Null means no recorded binding; it does not assert the Turn ran or name the current selection.",
        Method::HarnessesActivate => "Activate a compatible prepared candidate through this host's original native Agent owner before the next Turn. Requires idle original execution, the current expected_binding and a stable operation_key. After uncertainty inspect aw_operations_get; do not choose a new key or infer that old work changed.",
        Method::JobsGet => "Observe one exact Turn and its original result, including unresolved or unattached outcomes.",
        Method::JobsCancel => "Request cancellation through the original owner. Keep operation_key; applied delivery is not settled completion.",
        Method::OperationsGet => "Look up original operation custody using the operation_key of an earlier intent.",
        Method::ObservationsRead => "Read a repeatable, currently authorized Agent or Turn snapshot. Reuse its cursor to detect changes; this is not event history.",
        Method::ObservationsWatch => "Wait a bounded time for an Agent or Turn snapshot to change. Cancelling this observation never cancels accepted AW work.",
    };
    Ok(Tool::new(tool_name(method), description, schema.clone())
        .with_annotations(ToolAnnotations::new().read_only(!method.is_mutating())))
}
