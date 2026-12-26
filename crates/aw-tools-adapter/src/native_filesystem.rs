//! Native filesystem tools over an explicit ambient or source capability.
//! No ambient-root fallback, policy decisions or additional tool registry.
use super::{platform_error, LocalToolLimits};
use aw_agent_core::{Error, Result, ToolContext, ToolFuture, ToolOutput, ToolSpec};
use aw_platform::scoped_fs::ScopedError;
use aw_tools::filesystem::{
    access::Action,
    backend::{ExplicitPathBackend, SecuredFilesystem},
    direct,
    request::Request,
    schema::Tool,
};
use serde_json::Value;
use std::sync::{Arc, Mutex, Weak};

pub(crate) mod ambient;

/// Identity only: the observer never receives an execution capability.
pub struct FileCall {
    pub actor: aw_agent_core::PrincipalId,
    pub scope: Option<aw_agent_core::InvocationScope>,
    pub turn_id: u64,
    pub call_id: String,
    pub node: Option<FileNode>,
    pub root_id: (u64, u64),
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct FileNode {
    pub job: String,
    /// One-based coordinate in the sealed Graph.
    pub coordinate: usize,
}

type Observer = Arc<dyn Fn(FileCall, direct::FileFact) + Send + Sync>;

#[cfg(target_os = "linux")]
struct Drive(Arc<Mutex<Option<Observer>>>);

#[cfg(target_os = "linux")]
impl Drop for Drive {
    fn drop(&mut self) {
        // Serialize closure with a runner already entering the callback.
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

#[cfg(target_os = "linux")]
tokio::task_local! {
    static OBSERVER: Drive;
}

/// Opt in for one host drive, including local Graph nodes settled during it.
/// Callbacks must be short and synchronous. Closing the drive waits for an
/// in-flight observation, not for the Job. Not a durable execution receipt.
#[cfg(target_os = "linux")]
pub async fn observe_files<F: std::future::Future>(observer: Observer, drive: F) -> F::Output {
    OBSERVER
        .scope(Drive(Arc::new(Mutex::new(Some(observer)))), drive)
        .await
}

#[derive(Clone, Default)]
pub(crate) struct FileObserver(Weak<Mutex<Option<Observer>>>);

impl FileObserver {
    pub(crate) fn current() -> Self {
        #[cfg(target_os = "linux")]
        if let Ok(observer) = OBSERVER.try_with(|drive| Arc::downgrade(&drive.0)) {
            return Self(observer);
        }
        Self::default()
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn call(
        &self,
        ctx: &ToolContext,
        root: &aw_platform::scoped_fs::Root,
    ) -> Option<FileCall> {
        if self.0.strong_count() == 0
            || ctx.source != aw_agent_core::ToolSource::trusted_host()
            || ctx.execution_site != "local"
        {
            return None;
        }
        Some(FileCall {
            actor: ctx.actor.clone(),
            scope: ctx.scope.clone(),
            turn_id: ctx.turn_id,
            call_id: ctx.call_id.clone(),
            node: None,
            root_id: root.watch_root_identity().ok()?,
        })
    }

    #[cfg(not(target_os = "linux"))]
    pub(crate) fn call(
        &self,
        _: &ToolContext,
        _: &aw_platform::scoped_fs::Root,
    ) -> Option<FileCall> {
        None
    }

    pub(crate) fn emit(&self, call: FileCall, fact: direct::FileFact) {
        let Some(drive) = self.0.upgrade() else {
            return;
        };
        let Ok(slot) = drive.lock() else { return };
        if let Some(sink) = slot.as_ref() {
            sink(call, fact);
        }
    }
}

/// Transport-neutral canonical DL-150 schemas come from aw-tools;
/// AW maps their access requirement into the original Agent effect type.
fn core_spec(tool: Tool, limits: LocalToolLimits) -> ToolSpec {
    let core = aw_tools::toolset::Toolset::describe_filesystem_with_pages(
        tool,
        limits.schema,
        limits.pages,
    );
    ToolSpec {
        name: core.name.into(),
        description: core.description,
        parameters: core.parameters,
        effect: crate::agent_effect(core.effect),
    }
}

pub(crate) fn parse_request(tool: Tool, value: &Value, limits: LocalToolLimits) -> Result<Request> {
    use aw_tools::filesystem::request::Error as RequestError;
    aw_tools::filesystem::request::parse_with_pages(
        tool,
        value,
        limits.request_limits(),
        limits.pages,
    )
    .map_err(|error| match error {
        RequestError::Shape(reason) | RequestError::Invalid(reason) => Error::Denied(reason),
        RequestError::Detail(_) => Error::Denied("invalid canonical filesystem request"),
    })
}

// Only direct reads carry an AW scheduler hint. Graph arguments go straight
// to the shared parser; no metadata is stripped from a sealed node.
fn direct_request(tool: Tool, value: &Value, limits: LocalToolLimits) -> Result<Request> {
    if let (true, Value::Object(args)) = (limits.schema.allows_parallel_hint(tool), value) {
        if let Some(hint) = args.get("parallel") {
            if !hint.is_boolean() {
                return Err(Error::Denied("parallel must be a boolean"));
            }
            let mut args = args.clone();
            args.remove("parallel");
            return parse_request(tool, &Value::Object(args), limits);
        }
    }
    parse_request(tool, value, limits)
}

pub(crate) fn direct_limits(
    limits: LocalToolLimits,
    result_bytes: usize,
    request: &Request,
) -> direct::Limits {
    let read_data_bytes = match request.kind() {
        aw_tools::filesystem::request::RequestKind::Read(read) if read.numbered => {
            result_bytes.saturating_sub(256)
        }
        aw_tools::filesystem::request::RequestKind::Read(_) => result_bytes / 2,
        _ => result_bytes,
    };
    direct::Limits {
        request: limits.request_limits(),
        result_bytes,
        read_data_bytes,
        binary_result_bytes: result_bytes,
        text_read_bytes: 1024 * 1024,
        text_write_bytes: 1024 * 1024,
        binary_file_bytes: aw_tools::MAX_READ_WINDOW_BYTES,
        binary_default_window: limits.binary_default_window,
        grep: limits.grep_work,
    }
}

fn media_resource_uri(path: &str) -> Result<String> {
    let mut uri = url::Url::parse("abird://file/")
        .map_err(|_| Error::Protocol("invalid binary resource URI base"))?;
    uri.path_segments_mut()
        .map_err(|_| Error::Protocol("invalid binary resource URI path"))?
        .pop_if_empty()
        .extend(path.split('/'));
    Ok(uri.into())
}

fn text_output(output: direct::Output) -> Result<ToolOutput> {
    Ok(ToolOutput {
        content: output.body.into_text().ok_or(Error::Protocol(
            "direct-only media result reached native Graph",
        ))?,
        is_error: output.is_error,
        truncated: output.truncated,
    })
}

fn direct_output(output: direct::Output, result_bytes: usize) -> Result<ToolOutput> {
    use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
    let direct::Body::Media { path, packet } = output.body else {
        let result = text_output(output)?;
        if result.content.len() > result_bytes {
            return Err(Error::Limit(
                "canonical direct result exceeds configured result ceiling",
            ));
        }
        return Ok(result);
    };
    let descriptor = packet.descriptor();
    let kind = descriptor.kind.as_str();
    let content = serde_json::json!({
        "type": kind,
        "mime_type": descriptor.mime,
        "format": "mcp",
        "path": path,
        "data": BASE64.encode(packet.bytes()),
        "uri": if kind == "resource" { Some(media_resource_uri(&path)?) } else { None },
        "bytes": packet.bytes().len(),
        "sha256": descriptor.sha256_hex(),
        "mime_source": if descriptor.signature_identified { "signature" } else { "fallback" },
        "transport": "encoded_json"
    })
    .to_string();
    if content.len() > result_bytes {
        return Err(Error::Limit("format=mcp complete object exceeds configured result ceiling; use base64/hex byte windows"));
    }
    Ok(ToolOutput {
        content,
        is_error: output.is_error,
        truncated: output.truncated,
    })
}

pub(crate) fn direct_error(error: direct::Error<ScopedError>) -> Error {
    use direct::Error as E;
    match error {
        E::Invalid(_) => Error::Denied("invalid canonical filesystem operation"),
        E::Limit(reason) => Error::Limit(reason),
        E::Cancelled => Error::Cancelled,
        E::Backend(error) => platform_error(error),
        E::UnknownCommit(_) => {
            Error::Protocol("unknown filesystem commit; do not retry; inspect workspace")
        }
        E::PartialCommit(_) => Error::Protocol(
            "filesystem mutation partially/uncertainly committed; inspect workspace before retrying",
        ),
    }
}

/// Translate a bounded, known user error to an ordinary tool result. An
/// interrupted/uncertain mutator remains a journal-visible execution failure.
fn tool_failure(outcome: Result<ToolOutput>, mutating: bool) -> Result<ToolOutput> {
    match outcome {
        Err(Error::Denied(reason)) | Err(Error::Limit(reason)) => {
            Ok(ToolOutput::error(format!("fail {reason}")))
        }
        Err(Error::Io(_)) if mutating => Err(Error::Protocol(
            "unknown commit; do not retry; inspect workspace",
        )),
        Err(Error::Io(_)) => Ok(ToolOutput::error(
            "fail file unavailable under the granted root",
        )),
        other => other,
    }
}

/// A routed declaration has no ambient capability. Only its OperationRouter
/// can execute it; missing routes never fall back to a local filesystem.
pub(crate) struct FilesystemTool {
    root: Option<ambient::AmbientRoot>,
    tool: Tool,
    limits: LocalToolLimits,
}

impl FilesystemTool {
    pub(crate) fn local(root: ambient::AmbientRoot, tool: Tool, limits: LocalToolLimits) -> Self {
        Self {
            root: Some(root),
            tool,
            limits,
        }
    }

    pub(crate) fn routed(tool: Tool, limits: LocalToolLimits) -> Self {
        Self {
            root: None,
            tool,
            limits,
        }
    }
}

impl aw_agent_core::Tool for FilesystemTool {
    fn spec(&self) -> ToolSpec {
        core_spec(self.tool, self.limits)
    }

    fn validate(&self, arguments: &Value) -> Result<()> {
        direct_request(self.tool, arguments, self.limits).map(drop)
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        self.execute_with_base(ctx, arguments, None)
    }
}

impl FilesystemTool {
    pub(super) fn execute_with_base<'a>(
        &'a self,
        ctx: ToolContext,
        arguments: &'a Value,
        reviewed: Option<(u64, [u8; 32])>,
    ) -> ToolFuture<'a> {
        Box::pin(async move {
            let root = self.root.as_ref().ok_or(Error::Denied(
                "native tool requires its installed host route",
            ))?;
            let prepared = PreparedNativeRequest::new(self.tool, arguments, self.limits, &ctx)?;
            let observer = FileObserver::current();
            let call = observer.call(&ctx, root.as_ref());
            let observe = call.is_some();
            let (output, fact) = root
                .worker(&ctx)?
                .run_blocking(ctx, move |root, cancelled| {
                    let mut fact = None;
                    let output = prepared.execute_with_base(
                        root.as_ref(),
                        reviewed,
                        cancelled,
                        observe.then_some(&mut fact),
                    )?;
                    Ok((output, fact))
                })
                .await
                .map_err(|_| {
                    Error::Protocol("canonical filesystem worker failed; inspect workspace")
                })??;
            if let (Some(call), Some(fact)) = (call, fact.filter(|_| !output.is_error)) {
                observer.emit(call, fact);
            }
            Ok(output)
        })
    }
}

pub use crate::private_artifacts::{
    open_source_artifacts, reopen_source_artifacts, validate_source_artifact_state,
};
pub use aw_platform::scoped_fs::capability::{
    CapabilitySet, ExclusionSpec, GrantIdentity, GrantSpec, PreparedGrant,
};
pub use aw_tools::filesystem::private_artifact::Registry as PrivateArtifactRegistry;

/// Fixed host route for the original sealed foreground Graph's native
/// nodes. Preparation and actual source claims remain with the source owner;
/// the existing JobManager owns the node lifecycle and retained result.
pub struct SourceGraphNodeRequest<'a> {
    pub context: &'a ToolContext,
    pub node: &'a aw_tools::filesystem::job_manager::RunningNode,
    pub constructor: &'a aw_agent_core::tool::ToolBindingSnapshot,
    pub binding: &'a aw_agent_core::tool::ToolBindingSnapshot,
    pub cancellation: aw_agent_core::CancellationToken,
}
pub struct NativeNodeResult {
    pub output: ToolOutput,
    pub status: aw_tools::filesystem::batch::Status,
}

pub(crate) fn graph_output(tool: Tool, output: direct::Output) -> Result<NativeNodeResult> {
    let status = direct::graph_status(tool, &output);
    Ok(NativeNodeResult {
        output: text_output(output)?,
        status,
    })
}

pub type SourceGraphNodeFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<NativeNodeResult>> + Send + 'a>>;

pub trait SourceGraphExecutor: crate::operation_router::OperationRouter {
    fn execute_node<'a>(&'a self, request: SourceGraphNodeRequest<'a>)
        -> SourceGraphNodeFuture<'a>;
    /// The original JobManager invokes this inside its exact terminal
    /// transition persist callback, before projecting the terminal.
    fn settle_node(
        &self,
        context: &ToolContext,
        node: &aw_tools::filesystem::job_manager::RunningNode,
        transition: aw_tools::filesystem::job::Transition,
    ) -> Result<()>;
}

/// Parse once before effect admission. Both the original single-root adapter
/// and a source-aware capability backend use the same limits and projection.
pub struct PreparedNativeRequest {
    request: Request,
    limits: direct::Limits,
}

impl PreparedNativeRequest {
    pub fn new(
        tool: Tool,
        arguments: &Value,
        limits: LocalToolLimits,
        ctx: &ToolContext,
    ) -> Result<Self> {
        let request = direct_request(tool, arguments, limits)?;
        let result_bytes = ctx.result_budget(limits.native_result_bytes(tool))?;
        let limits = direct_limits(limits, result_bytes, &request);
        Ok(Self { request, limits })
    }

    /// The original Job's sealed semantic result budget, not its outer
    /// constructor projection budget.
    pub fn for_graph_node(
        tool: Tool,
        arguments: &Value,
        limits: LocalToolLimits,
        result_bytes: usize,
    ) -> Result<Self> {
        if !tool.graph_eligible()
            || tool == Tool::Remove
            || result_bytes == 0
            || result_bytes > limits.native_result_bytes(tool)
        {
            return Err(Error::Denied("invalid source Graph native request"));
        }
        let request = parse_request(tool, arguments, limits)?;
        let limits = direct_limits(limits, result_bytes, &request);
        Ok(Self { request, limits })
    }

    /// Same native engine and canonical Graph result projection as the
    /// ordinary local Job node. No alternate filesystem execution.
    pub fn execute_graph<B>(
        self,
        backend: &B,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<NativeNodeResult>
    where
        B: SecuredFilesystem<Error = ScopedError> + ExplicitPathBackend,
    {
        let tool = self.request.tool();
        let output = match direct::execute(backend, self.request, self.limits, cancelled) {
            Ok(output) => output,
            Err(error) => {
                // Only known Tool failures can return a settled node. Propagate
                // cancellation and uncertain publication to the custody owner.
                let status = direct::graph_error_status(&error);
                let output = tool_failure(Err(direct_error(error)), tool.action() != Action::Read)?;
                return Ok(NativeNodeResult { output, status });
            }
        };
        graph_output(tool, output)
    }

    /// Blocking, no detached work. The original caller owns the worker and
    /// must retain effect custody until this returns or preserve uncertainty.
    pub fn execute<B>(self, backend: &B, cancelled: &dyn Fn() -> bool) -> Result<ToolOutput>
    where
        B: SecuredFilesystem<Error = ScopedError> + ExplicitPathBackend,
    {
        self.execute_with_base(backend, None, cancelled, None)
    }

    fn execute_with_base<B>(
        self,
        backend: &B,
        reviewed: Option<(u64, [u8; 32])>,
        cancelled: &dyn Fn() -> bool,
        observed: Option<&mut Option<direct::FileFact>>,
    ) -> Result<ToolOutput>
    where
        B: SecuredFilesystem<Error = ScopedError> + ExplicitPathBackend,
    {
        let mutating = self.request.tool().action() != Action::Read;
        let result = direct::execute_observed(
            backend,
            self.request,
            self.limits,
            reviewed,
            cancelled,
            observed,
        );
        let projected = match result {
            Ok(output) => direct_output(output, self.limits.result_bytes),
            Err(error) => Err(direct_error(error)),
        };
        tool_failure(projected, mutating)
    }
}
