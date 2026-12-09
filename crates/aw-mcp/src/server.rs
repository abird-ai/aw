//! Explicit MCP tools and origin resources over an existing, authenticated AW control endpoint.
//! Transport IDs correlate replies; caller-supplied operation keys retain
//! original construction, Queue and Control custody. No execution owner lives here.

use aw_agent_core::{tool::MAX_TOOL_RESULT_BYTES, Error, Result};
use aw_control::{
    Call, Capabilities, ControlError, DescribeRequest, EffectState, ErrorCode, Method,
    OperationKey, Outcome, Request, RequestId, Response, ResultValue,
};
use aw_host::{
    service::{AgentExecutionOwner, InputRuntime},
    Control,
};
use aw_tools::budget::{json_len, SerializedResultBytes};
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData,
        Implementation, ListResourceTemplatesResult, ListResourcesResult, ListToolsResult,
        PaginatedRequestParams, ProtocolVersion, ReadResourceRequestMethod,
        ReadResourceRequestParams, ReadResourceResponse, ServerCapabilities, ServerConfig, Tool,
        ToolAnnotations,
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

#[cfg(target_os = "linux")]
mod attached;
#[cfg(target_os = "linux")]
pub use attached::{
    serve_stdio_attached, serve_stdio_attached_inspect, serve_stdio_attached_with_options,
    serve_stdio_attached_with_selection, serve_stdio_attached_with_writes, AttachedOptions,
    AttachedProfile, AttachedSelection,
};
#[cfg(target_os = "linux")]
pub use aw_client::local::{ControlWrites, FiniteJobWrites, JobWrites, LocalWriteSelection};
mod endpoint;
pub use endpoint::Endpoint;
mod framing;
mod origin;
mod tasks;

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

/// Select which of the bound Control's capabilities this connection exports.
/// Profiles never grant permission to use a method or select a different owner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum ExportProfile {
    /// Daily Agent work, Job status and Event delivery.
    #[default]
    Work,
    /// Daily work plus harness preparation, inspection and activation.
    Harness,
    /// Export the host's supported authoring and execution tools.
    Authoring,
    /// Export only snapshot and lookup tools and bound-origin read resources.
    Inspect,
    /// Export submission Tasks and their original operation and exact-Turn controls (2026 only).
    Tasks,
}

impl ExportProfile {
    fn exports(self, method: Method) -> bool {
        match self {
            Self::Work => matches!(
                method,
                Method::SystemDescribe
                    | Method::AgentsGet
                    | Method::AgentsSend
                    | Method::JobsList
                    | Method::JobsGet
                    | Method::JobsRead
                    | Method::JobsAck
                    | Method::JobsSend
                    | Method::JobsCancel
                    | Method::OperationsGet
                    | Method::EventsRead
                    | Method::EventsSubscribe
                    | Method::EventsPublish
            ),
            Self::Harness => {
                Self::Work.exports(method)
                    || matches!(
                        method,
                        Method::HarnessesPrepare
                            | Method::HarnessesGet
                            | Method::HarnessesList
                            | Method::HarnessesDiff
                            | Method::HarnessesActivate
                    )
            }
            Self::Authoring => true,
            Self::Tasks => tasks::METHODS.contains(&method),
            // Positive selection: a new Control operation never becomes an
            // inspection tool merely because it has no keyed mutation receipt.
            Self::Inspect => matches!(
                method,
                Method::SystemDescribe
                    | Method::AgentsGet
                    | Method::AgentsList
                    | Method::AgentsAccessList
                    | Method::SandboxesList
                    | Method::InputsList
                    | Method::InputsRead
                    | Method::JobsList
                    | Method::JobsGet
                    | Method::JobsRead
                    | Method::OperationsGet
                    | Method::HarnessesList
                    | Method::HarnessesGet
                    | Method::EventsRead
                    | Method::HarnessesDiff
            ),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct FiniteExports {
    /// Attached sockets select finite roots independently of exact Turn and source refs.
    attached: bool,
    list: bool,
    get: bool,
    cancel: bool,
    binary_read: bool,
}

#[derive(Clone, Copy, Default)]
struct AttachedExports<'a> {
    create_agent: bool,
    create_task: bool,
    create_harness: bool,
    harness_list_scope: Option<&'a aw_control::AgentRef>,
    activate_agent: Option<&'a aw_control::AgentRef>,
    send_agent: Option<&'a aw_control::AgentRef>,
    resume_key: Option<&'a OperationKey>,
    turn_agent: Option<&'a aw_control::AgentRef>,
    history_agent: Option<&'a aw_control::AgentRef>,
    agent: Option<&'a aw_control::AgentRef>,
    turn: Option<&'a aw_control::TurnRef>,
    cancel_turn: Option<&'a aw_control::TurnRef>,
    watch_subject: Option<&'a aw_control::events::EventSubject>,
    watch_job: Option<&'a aw_control::SourceJobRef>,
    alarm_job: Option<&'a aw_control::SourceJobRef>,
    cancel_alarm: bool,
    watch_origin: Option<&'a aw_control::AgentRef>,
    alarm_origin: Option<&'a aw_control::AgentRef>,
    watch_recipient: Option<&'a aw_control::AgentRef>,
}

/// Optional stdio/local adapter over the original bound control service.
///
/// Constructing this adapter verifies discovery and starts no transport or
/// Agent. Each tool call still passes through current Store authorization.
/// Normal transport shutdown waits for entered dispatches; dropping the serving
/// future or killing the process cannot promise delivery of their responses.
pub type ControlServer<R> = ProjectedServer<Control<R>>;

/// MCP projection over a host-supplied, already authenticated endpoint.
pub struct ProjectedServer<E> {
    control: Arc<E>,
    profile: ExportProfile,
    finite: FiniteExports,
    tools: Vec<Tool>,
    resources: Vec<origin::Projection>,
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
        Self::with_profile(control, ExportProfile::default())
    }

    pub fn with_profile(control: Arc<Control<R>>, profile: ExportProfile) -> Result<Self> {
        if profile == ExportProfile::Tasks && !control.has_persistent_store() {
            return Err(Error::Denied("MCP Tasks require persistent Queue custody"));
        }
        let request = Request::new(
            internal_id(),
            Call::SystemDescribe(DescribeRequest {}),
            None,
        )
        .expect("the internal discovery request is valid");
        let mut description = match control.dispatch(request).outcome {
            Outcome::Result(ResultValue::SystemDescribe(description)) => description,
            _ => return Err(Error::Denied("MCP control discovery is not authorized")),
        };
        let finite_list = control.supports_finite_list();
        if !finite_list {
            description
                .capabilities
                .methods
                .retain(|name| name != Method::JobsList.as_str());
        }
        let finite = FiniteExports {
            attached: false,
            list: finite_list,
            get: finite_list,
            cancel: matches!(
                profile,
                ExportProfile::Work | ExportProfile::Harness | ExportProfile::Authoring
            ) && control.supports_finite_cancel(),
            binary_read: profile.exports(Method::JobsRead)
                && description.capabilities.supports(Method::JobsRead)
                && control.supports_finite_binary_read(),
        };
        Self::project(
            control,
            profile,
            description,
            finite,
            AttachedExports::default(),
        )
    }
}

impl<E: Endpoint> ProjectedServer<E> {
    /// Project submission Tasks for the foreground Agent on a verified attachment.
    /// The endpoint must pin the origin, enforce the advertised targets and current
    /// authority on every call, and use the original persistent submission custody.
    pub fn bound_tasks(
        control: Arc<E>,
        description: aw_control::SystemDescription,
    ) -> Result<Self> {
        let origin = description.origin_agent_ref.clone();
        Self::project(
            control,
            ExportProfile::Tasks,
            description,
            FiniteExports {
                attached: true,
                ..Default::default()
            },
            AttachedExports {
                send_agent: Some(&origin),
                turn_agent: Some(&origin),
                ..Default::default()
            },
        )
    }

    fn project(
        control: Arc<E>,
        profile: ExportProfile,
        description: aw_control::SystemDescription,
        finite: FiniteExports,
        attached: AttachedExports<'_>,
    ) -> Result<Self> {
        // Bound parameter schemas and dispatch use the same positive method list.
        let mut capabilities = description.capabilities;
        if !profile.exports(Method::JobsAck) {
            capabilities
                .methods
                .retain(|name| name != Method::JobsAck.as_str());
        }
        let tools = Method::ALL
            .into_iter()
            .filter(|method| {
                let constructor = profile == ExportProfile::Work
                    && match method {
                        Method::AgentsCreate => attached.create_agent,
                        Method::FsWatch => attached.watch_origin.is_some(),
                        Method::Alarm => attached.alarm_origin.is_some(),
                        _ => false,
                    };
                (profile.exports(*method) || constructor) && capabilities.supports(*method)
            })
            .map(|method| tool_definition(method, &capabilities, finite, attached))
            .collect::<Result<Vec<_>>>()?;
        if profile == ExportProfile::Tasks && tools.len() != tasks::METHODS.len() {
            return Err(Error::Denied(
                "MCP Tasks require send, receipt and exact-Turn control",
            ));
        }
        if json_len(&tools)
            .map_err(|_| Error::Protocol("MCP tool definitions cannot be encoded"))?
            > MAX_TOOL_RESULT_BYTES
        {
            return Err(Error::Limit("MCP tool definitions exceed their byte limit"));
        }
        // An attached Inspect resource requires the same exact Agent selection as its tool.
        let resources = if finite.attached && attached.agent != Some(&description.origin_agent_ref)
        {
            Vec::new()
        } else {
            origin::Projection::catalog(profile, description.origin_agent_ref, &tools)
        };
        Ok(Self {
            control,
            profile,
            finite,
            tools,
            resources,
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
        Self: ServerHandler + 'static,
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
    serve_stdio_with_profile(control, ExportProfile::default()).await
}

/// Serve process stdio with an explicit tool export profile.
pub async fn serve_stdio_with_profile<R>(
    control: Arc<Control<R>>,
    profile: ExportProfile,
) -> Result<()>
where
    R: InputRuntime + Send + Sync + 'static + ?Sized,
    R::Owner: AgentExecutionOwner,
{
    ControlServer::with_profile(control, profile)?
        .serve(tokio::io::stdin(), tokio::io::stdout())
        .await
}

impl<E: Endpoint> ServerHandler for ProjectedServer<E> {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder().enable_tools();
        let capabilities = if self.profile == ExportProfile::Tasks {
            capabilities.enable_tasks().build()
        } else if self.resources.is_empty() {
            capabilities.build()
        } else {
            capabilities.enable_resources().build()
        };
        ServerConfig::new(capabilities)
            .with_server_info(Implementation::new("aw", env!("CARGO_PKG_VERSION")))
            .with_instructions(match self.profile {
                ExportProfile::Work if self.finite.attached => "Use tools/list for this connection. Save the operation_key before each write and recover a lost reply with aw_operations_get. Observe cancellation settlement with aw_jobs_get. Where ACK is available, read with for_ack before acknowledging the processed prefix.",
                ExportProfile::Work => "Use aw_jobs_get for a snapshot or bounded wait, aw_events_read for replay, and aw_operations_get to recover a keyed receipt.",
                ExportProfile::Harness if self.finite.attached => "Recover a candidate by operation_key with aw_operations_get. When aw_harnesses_prepare is listed, save the key before preparing a definition or deriving from a revision.",
                ExportProfile::Harness => "Use aw_harnesses_prepare with a definition or with from and changes. Inspect selected and admitted revisions with aw_jobs_get.",
                ExportProfile::Authoring => "AW tools use the configured caller and Agent origin. Reuse an operation_key \
                 only for the same keyed mutation intent. After a lost reply, inspect \
                 aw_operations_get with that key. CAS writes use expected_revision; inspect \
                 current state after an uncertain reply. MCP cancellation does not cancel an AW Turn.",
                ExportProfile::Tasks => "aw_agents_send returns a Task when this request declares the Tasks extension; otherwise it returns the ordinary submission receipt. Tasks track Queue disposition, not inference success. Poll tasks/get; inspect the original key with aw_operations_get after a lost reply. tasks/cancel can signal only the allocated Turn, not pending input.",
                ExportProfile::Inspect => "Read-only tools and resources use the configured caller and Agent origin. \
                 Use tools/list and resources/list for this connection; aw_system_describe reports the underlying Control capabilities.",
            })
    }

    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        if self.profile == ExportProfile::Tasks {
            Cow::Borrowed(&PROTOCOLS[..1])
        } else {
            Cow::Borrowed(&PROTOCOLS)
        }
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

    async fn list_resources(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<ListResourcesResult, ErrorData> {
        if self.resources.is_empty() {
            return Ok(ListResourcesResult::default());
        }
        origin::only_page(request)?;
        let mut page = ListResourcesResult::with_all_items(
            self.resources
                .iter()
                .map(|r| r.descriptor.clone())
                .collect(),
        );
        (page.ttl_ms, page.cache_scope) = origin::cache_policy(&context);
        Ok(page)
    }

    async fn list_resource_templates(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<ListResourceTemplatesResult, ErrorData> {
        let mut page = ListResourceTemplatesResult::default();
        if !self.resources.is_empty() {
            origin::only_page(request)?;
            (page.ttl_ms, page.cache_scope) = origin::cache_policy(&context);
        }
        Ok(page)
    }

    async fn read_resource(
        &self,
        params: ReadResourceRequestParams,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<ReadResourceResponse, ErrorData> {
        if self.resources.is_empty() {
            return Err(ErrorData::method_not_found::<ReadResourceRequestMethod>());
        }
        let projection = self
            .resources
            .iter()
            .find(|r| r.descriptor.uri == params.uri)
            .ok_or_else(origin::missing)?;
        if params.input_responses.is_some() || params.request_state.is_some() {
            return Err(ErrorData::invalid_params(
                "AW resource reads do not accept continuation state",
                None,
            ));
        }
        let response = self
            .dispatch_owned(projection.request(), &context.ct)
            .await
            .map_err(origin::read_error)?;
        Ok(projection.project(response, &context)?.into())
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.tools.iter().find(|tool| tool.name == name).cloned()
    }

    async fn call_tool(
        &self,
        params: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<CallToolResponse, ErrorData> {
        // A known Control method is not enough: admit only tools in this
        // connection's filtered catalog, before decoding any AW arguments.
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
        let return_task = self.profile == ExportProfile::Tasks
            && method == Method::AgentsSend
            && tasks::negotiated(&context)?;
        let mut request = match decode_arguments(method, params.arguments.unwrap_or_default()) {
            Ok(request) => request,
            Err(error) => return Ok(tool_error(error)),
        };
        if let Some((_, encoding, for_ack)) = request.call.stream_read() {
            if encoding == aw_control::StreamEncoding::Base64 && !self.finite.binary_read {
                return Ok(tool_error(control_error(
                    ErrorCode::Unsupported,
                    "This MCP connection does not export binary Job output.",
                    EffectState::NotStarted,
                )));
            }
            if for_ack
                && !self
                    .tools
                    .iter()
                    .any(|tool| tool.name == tool_name(Method::JobsAck))
            {
                return Ok(tool_error(control_error(
                    ErrorCode::Unsupported,
                    "This MCP connection does not export acknowledged output delivery.",
                    EffectState::NotStarted,
                )));
            }
        }
        if !self.finite.attached && matches!(request.call, Call::JobsListTurns(_)) {
            return Ok(tool_error(control_error(
                ErrorCode::Unsupported,
                "This MCP connection does not export Agent Turn history.",
                EffectState::NotStarted,
            )));
        }
        if !self.finite.cancel
            && matches!(&request.call, Call::JobsCancel(p) if matches!(p.target, aw_control::CancellableJobRef::Finite(_)))
        {
            return Ok(tool_error(control_error(
                ErrorCode::Unsupported,
                "This MCP connection does not export finite Job cancellation.",
                EffectState::NotStarted,
            )));
        }
        if context.ct.is_cancelled() || self.closing.load(Ordering::Acquire) {
            return Ok(tool_error(control_error(
                ErrorCode::Unavailable,
                "The MCP request ended before AW dispatch.",
                EffectState::NotStarted,
            )));
        }
        if let Call::EventsRead(read) = &mut request.call {
            if read.limit_for_budget(MAX_TOOL_RESULT_BYTES).is_err() {
                return Ok(tool_error(control_error(
                    ErrorCode::LimitExceeded,
                    "Insufficient result space for an Event page.",
                    EffectState::NotStarted,
                )));
            }
        }
        if matches!(&request.call, Call::JobsGet(read) if read.wait_ms > 0)
            || matches!(&request.call, Call::EventsRead(read) if read.waits())
        {
            let Ok(_permit) = self.watches.clone().try_acquire_owned() else {
                return Ok(tool_error(control_error(
                    ErrorCode::Unavailable,
                    "AW MCP wait capacity is full.",
                    EffectState::NotStarted,
                )));
            };
            // Both bounded waits leave progress with the caller.
            let cancelled = || {
                tool_error(control_error(
                    ErrorCode::Unavailable,
                    "The wait ended before a result was returned.",
                    EffectState::NotStarted,
                ))
            };
            return Ok(tokio::select! {
                biased;
                _ = context.ct.cancelled() => cancelled(),
                _ = self.watch_closing.cancelled() => cancelled(),
                response = self.control.watch(request) => project_response(false, response),
            });
        }
        let mutating = request.call.is_mutating();
        let task_key = request
            .operation_key
            .as_ref()
            .filter(|_| return_task)
            .cloned();
        Ok(
            match (self.dispatch_owned(request, &context.ct).await, task_key) {
                (Ok(response), Some(key)) => self.seed_task(response, key, &context.ct).await,
                (Ok(response), None) => project_response(mutating, response),
                (Err(error), _) => tool_error(error),
            },
        )
    }

    async fn get_task(
        &self,
        params: rmcp::model::GetTaskParams,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<rmcp::model::GetTaskResult, ErrorData> {
        let snapshot = self.lookup_task(&params.task_id, &context).await?;
        snapshot.detail()
    }

    async fn update_task(
        &self,
        params: rmcp::model::UpdateTaskParams,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<(), ErrorData> {
        // No outstanding inputRequests; ignore unmatched keys, never submit new Input.
        self.lookup_task(&params.task_id, &context).await?;
        Ok(())
    }

    async fn cancel_task(
        &self,
        params: rmcp::model::CancelTaskParams,
        context: RequestContext<RoleServer>,
    ) -> std::result::Result<(), ErrorData> {
        let snapshot = self.lookup_task(&params.task_id, &context).await?;
        self.signal_task(snapshot, &context.ct).await
    }
}

impl<E: Endpoint> ProjectedServer<E> {
    // Keep the permit with entered native work, even if the transport waiter detaches.
    fn dispatch_permit(
        &self,
        stop: &CancellationToken,
    ) -> std::result::Result<tokio::sync::OwnedSemaphorePermit, ControlError> {
        let Ok(permit) = self.permits.clone().try_acquire_owned() else {
            return Err(control_error(
                ErrorCode::Unavailable,
                "AW MCP dispatch capacity is full.",
                EffectState::NotStarted,
            ));
        };
        if stop.is_cancelled() || self.closing.load(Ordering::Acquire) {
            return Err(control_error(
                ErrorCode::Unavailable,
                "The MCP connection ended before AW dispatch.",
                EffectState::NotStarted,
            ));
        }
        Ok(permit)
    }

    async fn dispatch_owned(
        &self,
        request: Request,
        stop: &CancellationToken,
    ) -> std::result::Result<Response, ControlError> {
        let permit = self.dispatch_permit(stop)?;
        self.control.clone().dispatch_entered(request, permit).await
    }
}

fn internal_id() -> RequestId {
    RequestId::new("mcp").expect("the internal correlation ID is valid")
}

fn decode_arguments(
    method: Method,
    arguments: Map<String, Value>,
) -> std::result::Result<Request, ControlError> {
    aw_control::tool_arguments::decode(internal_id(), method, arguments)
}

fn project_response(mutating: bool, response: Response) -> CallToolResponse {
    let effect_state = match &response.outcome {
        Outcome::Error(error) => error.effect_state,
        Outcome::Result(_) if mutating => EffectState::Accepted,
        Outcome::Result(_) => EffectState::NotStarted,
    };
    let mut result = match response.outcome {
        Outcome::Error(error) => return tool_error(error),
        Outcome::Result(value) => match aw_control::tool_arguments::result_value(value)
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
        Method::HarnessesDiff => "aw_harnesses_diff",
        Method::HarnessesActivate => "aw_harnesses_activate",
        Method::JobsList => "aw_jobs_list",
        Method::JobsGet => "aw_jobs_get",
        Method::JobsAck => "aw_jobs_ack",
        Method::JobsSend => "aw_jobs_send",
        Method::JobsRead => "aw_jobs_read",
        Method::JobsCancel => "aw_jobs_cancel",
        Method::Alarm => "aw_alarm",
        Method::FsWatch => "aw_fs_watch",
        Method::EventsRead => "aw_events_read",
        Method::EventsSubscribe => "aw_events_subscribe",
        Method::EventsPublish => "aw_events_publish",
        Method::OperationsGet => "aw_operations_get",
    }
}

fn tool_definition(
    method: Method,
    capabilities: &Capabilities,
    finite: FiniteExports,
    attached: AttachedExports<'_>,
) -> Result<Tool> {
    let mut schema = match method {
        Method::AgentsCreate if attached.create_agent => {
            aw_control::tool_arguments::selected_private_create_schema(
                attached.create_task,
                attached.create_harness,
            )
        }
        Method::HarnessesList => match attached.harness_list_scope {
            Some(origin) => aw_control::tool_arguments::bound_harness_list_schema(origin),
            None => aw_control::tool_arguments::schema_for(method, capabilities),
        },
        Method::HarnessesActivate => match attached.activate_agent {
            Some(agent) => aw_control::tool_arguments::bound_agent_write_schema(method, agent),
            None => aw_control::tool_arguments::schema_for(method, capabilities),
        },
        Method::AgentsSend => match attached.send_agent {
            Some(origin) => aw_control::tool_arguments::bound_agent_send_schema(origin),
            None => aw_control::tool_arguments::schema_for(method, capabilities),
        },
        Method::Alarm => match attached.alarm_origin {
            Some(origin) => aw_control::tool_arguments::alarm_schema(origin),
            None => aw_control::tool_arguments::schema_for(method, capabilities),
        },
        Method::FsWatch => match attached.watch_origin {
            Some(origin) => aw_control::tool_arguments::directory_watch_schema(origin),
            None => aw_control::tool_arguments::schema_for(method, capabilities),
        },
        Method::EventsRead => match attached.watch_subject {
            Some(subject) => aw_control::tool_arguments::events_read_subject_schema(subject),
            None => aw_control::tool_arguments::schema_for(method, capabilities),
        },
        Method::EventsSubscribe => match attached.watch_subject.zip(attached.watch_recipient) {
            Some((subject, recipient)) => {
                aw_control::tool_arguments::events_subscribe_subject_schema(subject, recipient)
            }
            None => aw_control::tool_arguments::schema_for(method, capabilities),
        },
        Method::JobsGet | Method::JobsCancel if attached.turn_agent.is_some() => {
            aw_control::tool_arguments::bound_turn_jobs_schema(
                method,
                attached.turn_agent.expect("bound Task Agent"),
            )
        }
        Method::JobsList if finite.attached => {
            aw_control::tool_arguments::selected_jobs_list_schema(
                finite.list,
                attached.history_agent,
            )
        }
        Method::JobsGet if finite.attached => {
            aw_control::tool_arguments::selected_jobs_get_schema_with_agent(
                finite.get,
                attached.watch_job.into_iter().chain(attached.alarm_job),
                attached.turn,
                attached.agent,
            )
        }
        Method::JobsRead => aw_control::tool_arguments::read_schema(
            capabilities.supports(Method::JobsAck),
            finite.binary_read,
        ),
        Method::JobsCancel if finite.attached => {
            aw_control::tool_arguments::selected_jobs_cancel_schema(
                finite.cancel,
                attached
                    .watch_job
                    .into_iter()
                    .chain(attached.alarm_job.filter(|_| attached.cancel_alarm)),
                attached.cancel_turn,
            )
        }
        Method::JobsCancel if finite.cancel => aw_control::tool_arguments::schema(method),
        _ => aw_control::tool_arguments::schema_for(method, capabilities),
    }
    .map_err(|_| Error::Protocol("AW tool arguments require an object schema"))?;
    let description = if let Some(key) =
        attached.resume_key.filter(|_| method == Method::AgentsSend)
    {
        let operation_key = schema
            .get_mut("properties")
            .and_then(|properties| properties.get_mut("operation_key"))
            .ok_or(Error::Protocol("agents.send requires an operation key"))?;
        operation_key["const"] = serde_json::json!(key);
        "Request execution of this child's original accepted Input. Supply its saved text, revision precondition and operation key. Read the original receipt with aw_operations_get."
    } else if method == Method::JobsList {
        match (attached.history_agent, finite.list) {
            (None, _) => "List the direct published finite Jobs of an exact Turn. Pass next_cursor as cursor to continue, including after an empty page.",
            (Some(_), false) => "Page the selected Agent's Turn refs newest first with scope=turns. Pass next_cursor as cursor to continue the same listing.",
            (Some(_), true) => "List finite children of a Turn, or use scope=turns to page the bound Agent's Turn refs newest first. Pass next_cursor as cursor to continue the same listing.",
        }
    } else if method == Method::AgentsCreate && attached.create_harness {
        "Create a private child in the bound Agent's Project. Pass harness_revision to select its prepared initial harness. Save operation_key and recover the original publication with aw_operations_get."
    } else if method == Method::AgentsCreate && attached.create_task {
        "Create a private child in the bound Agent's Project. An optional task submits its initial Input. Save operation_key before calling and recover the original child and Input with aw_operations_get."
    } else if method == Method::AgentsCreate && attached.create_agent {
        "Create a private child in the bound Agent's Project with an optional title. Save operation_key before calling. Recover the child's publication receipt with aw_operations_get."
    } else if method == Method::HarnessesList && attached.harness_list_scope.is_some() {
        "List the caller's private harness revisions and digests for the bound Agent. Pass next_after as after to continue in digest order."
    } else if method == Method::Alarm && attached.alarm_origin.is_some() {
        "Register a non-waking alarm under an existing Turn of this Agent. at is UTC Unix milliseconds as a decimal string. Save operation_key to recover the original Job with aw_operations_get."
    } else if method == Method::FsWatch && attached.watch_origin.is_some() {
        "Register a directory change stream under an existing Turn of this Agent. Save operation_key before calling. Recover the original Job, subject and starting checkpoint with aw_operations_get."
    } else {
        aw_control::tool_arguments::description(method)
    };
    let delivers_output = method == Method::JobsRead && capabilities.supports(Method::JobsAck);
    let tool = Tool::new(tool_name(method), description, schema).with_annotations(
        ToolAnnotations::new().read_only(!method.is_mutating() && !delivers_output),
    );
    if method == Method::JobsList {
        let Value::Object(output) = aw_control::tool_arguments::selected_jobs_list_result_schema(
            finite.list,
            attached.history_agent.is_some(),
        ) else {
            return Err(Error::Protocol(
                "AW jobs.list requires a selected result scope",
            ));
        };
        return Ok(tool.with_raw_output_schema(Arc::new(output)));
    }
    Ok(tool)
}
