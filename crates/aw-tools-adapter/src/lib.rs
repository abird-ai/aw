//! Explicit native host tools. AW owns authorization, journal, execution and
//! model-directed scheduling. This crate supplies only bounded tool adapters.
use aw_agent_core::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};

pub mod agent_jobs;
pub mod approval;
mod binary;
mod edit;
pub mod events;
mod exposure;
pub mod finite_job_ack;
pub mod finite_job_cancel;
pub mod finite_job_get;
pub use finite_job_get::JobsGet;
pub mod finite_job_read;
pub mod finite_job_send;
mod job_control;
pub mod job_host;
pub mod job_payloads;
pub mod job_runtime;
pub mod job_tools;
pub mod jobs_list;
mod jobs_tools;
mod lifecycle;
mod mutate;
pub mod operation_router;
mod patch;
mod private_artifacts;
mod search;
mod text;
mod text_class;

pub mod browse;
pub mod media_port;
pub mod native_filesystem;
pub mod process;
pub mod question;
mod shell;
#[cfg(target_os = "linux")]
pub use shell::BashSandbox;

/// Transport-neutral canonical DL-150 schemas come from aw-tools;
/// AW maps their access requirement into the original Agent effect type.
fn core_spec(
    tool: aw_tools::filesystem::schema::Tool,
    caps: aw_tools::filesystem::schema::SchemaCaps,
) -> ToolSpec {
    // Registered tools were already validated at host admission. Describe
    // dormant tools without forcing their intentionally disabled caps valid.
    let core = aw_tools::toolset::Toolset::describe_filesystem(tool, caps);
    let effect = match core.effect {
        aw_tools::ToolEffect::Read => ToolEffect::Read,
        aw_tools::ToolEffect::Process => ToolEffect::Process,
        _ => ToolEffect::Write,
    };
    ToolSpec {
        name: core.name.into(),
        description: core.description,
        parameters: core.parameters,
        effect,
    }
}
fn canonical_semantic_value(
    tool: aw_tools::filesystem::schema::Tool,
    value: &serde_json::Value,
) -> serde_json::Value {
    let mut semantic = value.clone();
    if tool.action() == aw_tools::filesystem::access::Action::Read {
        if let Some(object) = semantic.as_object_mut() {
            object.remove("parallel");
        }
    }
    semantic
}

fn canonical_request(
    tool: aw_tools::filesystem::schema::Tool,
    value: &serde_json::Value,
    limits: LocalToolLimits,
) -> Result<aw_tools::filesystem::request::Request> {
    aw_tools::filesystem::request::parse(
        tool,
        &canonical_semantic_value(tool, value),
        limits.request_limits(),
    )
    .map_err(|_| Error::Denied("invalid canonical filesystem request"))
}

fn canonical_direct_limits(
    limits: LocalToolLimits,
    result_bytes: usize,
    request: &aw_tools::filesystem::request::Request,
) -> aw_tools::filesystem::direct::Limits {
    let read_data_bytes = match request.kind() {
        aw_tools::filesystem::request::RequestKind::Read(read) if read.numbered => {
            result_bytes.saturating_sub(256)
        }
        aw_tools::filesystem::request::RequestKind::Read(_) => result_bytes / 2,
        _ => result_bytes,
    };
    aw_tools::filesystem::direct::Limits {
        request: limits.request_limits(),
        result_bytes,
        read_data_bytes,
        binary_result_bytes: result_bytes,
        text_read_bytes: 1024 * 1024,
        text_write_bytes: 1024 * 1024,
        binary_file_bytes: aw_tools::MAX_READ_WINDOW_BYTES,
        binary_default_window: 24 * 1024,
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

fn canonical_direct_output(
    output: aw_tools::filesystem::direct::Output,
    result_bytes: usize,
) -> Result<ToolOutput> {
    use aw_tools::filesystem::direct::Body;
    use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
    let mut projected = match output.body {
        Body::Text(content) => ToolOutput {
            content,
            is_error: output.is_error,
            truncated: output.truncated,
        },
        Body::Read {
            data,
            status,
            next,
            numbered,
        } => ToolOutput {
            content: aw_tools::filesystem::direct::project_read_text(
                data,
                status.as_deref(),
                next,
                numbered,
            ),
            is_error: output.is_error,
            truncated: output.truncated,
        },
        Body::Media { path, packet } => {
            let descriptor = packet.descriptor();
            let kind = descriptor.kind.as_str();
            ToolOutput::text(
                serde_json::json!({
                    "type":kind,
                    "mime_type":descriptor.mime,
                    "format":"mcp",
                    "path":path,
                    "data":BASE64.encode(packet.bytes()),
                    "uri":if kind=="resource"{Some(media_resource_uri(&path)?)}else{None},
                    "bytes":packet.bytes().len(),
                    "sha256":descriptor.sha256_hex(),
                    "mime_source":if descriptor.signature_identified{"signature"}else{"fallback"},
                    "transport":"encoded_json"
                })
                .to_string(),
            )
        }
    };
    if projected.content.len() > result_bytes {
        return Err(Error::Limit(
            "canonical direct result exceeds configured result ceiling",
        ));
    }
    projected.truncated |= output.truncated;
    Ok(projected)
}

fn canonical_direct_error(
    error: aw_tools::filesystem::direct::Error<aw_platform::scoped_fs::ScopedError>,
) -> Error {
    use aw_tools::filesystem::direct::Error as E;
    match error {
        E::Invalid(_) => Error::Denied("invalid canonical filesystem operation"),
        E::Limit(reason) => Error::Limit(reason),
        E::Cancelled => Error::Cancelled,
        E::Backend(error) => platform_fs::<()>(Err(error)).unwrap_err(),
        E::UnknownCommit(_) => {
            Error::Protocol("unknown filesystem commit; do not retry; inspect workspace")
        }
        E::PartialCommit(_) => Error::Protocol(
            "filesystem mutation partially/uncertainly committed; inspect workspace before retrying",
        ),
    }
}

fn legacy_filesystem_request(
    tool: aw_tools::filesystem::schema::Tool,
    value: &serde_json::Value,
) -> bool {
    use aw_tools::filesystem::schema::Tool as T;
    let has = |key: &str| value.get(key).is_some();
    match tool {
        T::Read => has("offset") || has("limit"),
        T::Write | T::Bwrite => has("create_only") || has("expected_sha256"),
        T::Edit => {
            let canonical = value
                .get("edits")
                .and_then(serde_json::Value::as_array)
                .and_then(|edits| edits.first())
                .is_some_and(serde_json::Value::is_array);
            !canonical
                && (has("edits")
                    || has("old")
                    || has("new")
                    || has("all")
                    || has("old_text")
                    || has("new_text")
                    || has("replace_all"))
        }
        T::Patch => has("dir") || has("best_effort"),
        T::Grep => has("before") || has("after") || has("output_mode"),
        T::Copy => has("recursive"),
        T::Ls | T::Find | T::Move | T::Remove | T::Bread | T::Bedit => false,
    }
}

fn compatibility_filesystem_tool(
    root: native_filesystem::ambient::AmbientRoot,
    tool: aw_tools::filesystem::schema::Tool,
    limits: LocalToolLimits,
) -> Arc<dyn Tool> {
    use aw_tools::filesystem::schema::Tool as T;
    match tool {
        T::Ls => Arc::new(search::Search::with_limits(
            root,
            search::Operation::Ls,
            limits,
        )),
        T::Find => Arc::new(search::Search::with_limits(
            root,
            search::Operation::Find,
            limits,
        )),
        T::Grep => Arc::new(search::Search::with_limits(
            root,
            search::Operation::Grep,
            limits,
        )),
        T::Read => Arc::new(text::Text::with_limits(root, text::Operation::Read, limits)),
        T::Write => Arc::new(text::Text::with_limits(
            root,
            text::Operation::Write,
            limits,
        )),
        T::Edit => Arc::new(edit::Edit::with_limits(root, limits)),
        T::Patch => Arc::new(patch::Patch::with_limits(root, limits)),
        T::Copy => Arc::new(lifecycle::Lifecycle::with_limits(
            root,
            lifecycle::Operation::Copy,
            limits,
        )),
        T::Move => Arc::new(lifecycle::Lifecycle::with_limits(
            root,
            lifecycle::Operation::Move,
            limits,
        )),
        T::Remove => Arc::new(lifecycle::Lifecycle::with_limits(
            root,
            lifecycle::Operation::Remove,
            limits,
        )),
        T::Bread => Arc::new(binary::Binary::with_limits(
            root,
            binary::Operation::Read,
            limits,
        )),
        T::Bwrite => Arc::new(binary::Binary::with_limits(
            root,
            binary::Operation::Write,
            limits,
        )),
        T::Bedit => Arc::new(binary::Binary::with_limits(
            root,
            binary::Operation::Edit,
            limits,
        )),
    }
}

/// Schema/validation only. The original OperationRouter owns execution;
/// an absent route cannot fall back to an ambient filesystem backend.
struct RoutedNativeTool {
    tool: aw_tools::filesystem::schema::Tool,
    limits: LocalToolLimits,
}

impl Tool for RoutedNativeTool {
    fn spec(&self) -> ToolSpec {
        core_spec(self.tool, self.limits.schema)
    }

    fn validate(&self, arguments: &serde_json::Value) -> Result<()> {
        if legacy_filesystem_request(self.tool, arguments) {
            return Err(Error::Denied(
                "source-aware native execution requires canonical arguments",
            ));
        }
        canonical_request(self.tool, arguments, self.limits).map(|_| ())
    }

    fn execute<'a>(&'a self, _: ToolContext, _: &'a serde_json::Value) -> ToolFuture<'a> {
        Box::pin(async {
            Err(Error::Denied(
                "native tool requires its installed host route",
            ))
        })
    }
}

struct CanonicalFilesystemTool {
    root: native_filesystem::ambient::AmbientRoot,
    tool: aw_tools::filesystem::schema::Tool,
    limits: LocalToolLimits,
    compatibility: Arc<dyn Tool>,
}
impl CanonicalFilesystemTool {
    fn new(
        root: native_filesystem::ambient::AmbientRoot,
        tool: aw_tools::filesystem::schema::Tool,
        limits: LocalToolLimits,
    ) -> Self {
        let compatibility = compatibility_filesystem_tool(root.clone(), tool, limits);
        Self {
            root,
            tool,
            limits,
            compatibility,
        }
    }
}
impl Tool for CanonicalFilesystemTool {
    fn spec(&self) -> ToolSpec {
        core_spec(self.tool, self.limits.schema)
    }

    fn validate(&self, arguments: &serde_json::Value) -> Result<()> {
        if legacy_filesystem_request(self.tool, arguments) {
            self.compatibility.validate(arguments)
        } else {
            canonical_request(self.tool, arguments, self.limits).map(|_| ())
        }
    }

    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a serde_json::Value) -> ToolFuture<'a> {
        if legacy_filesystem_request(self.tool, arguments) {
            return self.compatibility.execute(ctx, arguments);
        }
        Box::pin(async move {
            let prepared = native_filesystem::PreparedNativeRequest::from_canonical(
                self.tool,
                arguments,
                self.limits,
                &ctx,
            )?;
            let root = self.root.worker(&ctx)?;
            let cancellation = ctx.cancellation;
            aw_tools::asynchronous::run_blocking(move || {
                prepared.execute(root.as_ref(), &|| cancellation.is_cancelled())
            })
            .await
            .map_err(|_| Error::Protocol("canonical filesystem worker failed; inspect workspace"))?
        })
    }
}

/// Map shared-operation failures without creating a second tool-policy path.
fn file_operation_error(
    error: aw_tools::filesystem::operations::Error<aw_platform::scoped_fs::ScopedError>,
) -> Error {
    use aw_tools::filesystem::operations::Error as E;
    match error {
        E::InvalidPath(_) => Error::Denied("expected exact clean relative path"),
        E::TooLarge => Error::Limit("file exceeds bounded write size"),
        E::InvalidText => Error::Denied("binary or control-containing content; use binary tools"),
        E::Edit(_) => Error::Denied("invalid or ambiguous exact replacement"),
        E::BinaryPlan(_) => Error::Denied("invalid binary edit plan"),
        E::BinaryPrecondition => Error::Denied("binary precondition mismatch"),
        E::BinarySourceChanged => {
            Error::Denied("binary source changed during edit; re-read before retrying")
        }
        E::Patch(_) => Error::Denied("invalid canonical patch"),
        E::DestinationExists => Error::Denied("destination already exists"),
        E::Cancelled => Error::Cancelled,
        E::PartialCancelled { .. } => Error::Protocol(
            "filesystem mutation partially committed before cancellation; inspect workspace",
        ),
        E::PatchCommitUnknown { .. } => {
            Error::Protocol("patch publication outcome unknown; inspect workspace before retrying")
        }
        E::PartialCommit { .. } => Error::Protocol(
            "filesystem mutation partially committed; inspect workspace before retrying",
        ),
        E::Backend(error) => platform_fs::<()>(Err(error)).unwrap_err(),
        E::UnknownCommit(_) => {
            Error::Protocol("unknown filesystem commit; do not retry; inspect workspace")
        }
    }
}
/// One model-path admission rule for every filesystem adapter, including
/// read/binary/edit/patch (not only the exact lifecycle tools).
fn model_path(path: &str) -> Result<()> {
    platform_fs(aw_platform::scoped_fs::validate_path(path))
}

fn exact_model_path(root: &aw_platform::scoped_fs::Root, path: &str) -> Result<()> {
    model_path(path)?;
    if platform_fs(root.is_private_path(path))? {
        return Err(Error::Denied(
            "private mutation artifact is not model-addressable",
        ));
    }
    Ok(())
}
fn content_path(
    root: &aw_platform::scoped_fs::Root,
    path: &str,
    allow_missing: bool,
) -> Result<String> {
    exact_model_path(root, path)?;
    let resolved = platform_fs(root.resolve_content_path(path, allow_missing))?;
    exact_model_path(root, &resolved)?;
    Ok(resolved)
}
fn directory_path(root: &aw_platform::scoped_fs::Root, path: &str) -> Result<String> {
    exact_model_path(root, path)?;
    let resolved = platform_fs(root.resolve_directory_path(path))?;
    exact_model_path(root, &resolved)?;
    Ok(resolved)
}
fn platform_fs<T>(result: aw_platform::scoped_fs::Result<T>) -> Result<T> {
    result.map_err(|error| match error {
        aw_platform::scoped_fs::ScopedError::Io(error) => Error::Io(error),
        aw_platform::scoped_fs::ScopedError::Denied(reason) => Error::Denied(reason),
        aw_platform::scoped_fs::ScopedError::Limit(reason) => Error::Limit(reason),
        aw_platform::scoped_fs::ScopedError::Cancelled => Error::Cancelled,
    })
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ToolMode {
    #[default]
    Off,
    ReadOnly,
    #[serde(rename = "rw", alias = "workspace")]
    Workspace,
    #[serde(rename = "full", alias = "trusted")]
    Trusted,
}
impl ToolMode {
    /// Existing constrained SQLite child-mode representation.
    pub fn storage_label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::ReadOnly => "read-only",
            Self::Workspace => "workspace",
            Self::Trusted => "trusted",
        }
    }
    fn access(self) -> aw_tools::filesystem::access::Access {
        use aw_tools::filesystem::access::Access;
        match self {
            Self::Off => Access::Off,
            Self::ReadOnly => Access::ReadOnly,
            Self::Workspace => Access::ReadWrite,
            Self::Trusted => Access::Full,
        }
    }
}
impl std::str::FromStr for ToolMode {
    type Err = String;
    fn from_str(s: &str) -> std::result::Result<Self, String> {
        match s {
            "off" => Ok(Self::Off),
            "read-only" => Ok(Self::ReadOnly),
            "rw" | "workspace" => Ok(Self::Workspace),
            "full" | "trusted" => Ok(Self::Trusted),
            _ => Err("use off, read-only, rw or full".into()),
        }
    }
}
impl std::fmt::Display for ToolMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Off => "off",
            Self::ReadOnly => "read-only",
            Self::Workspace => "rw",
            Self::Trusted => "full",
        })
    }
}
const MIN_LOCAL_RESULT_BYTES: usize = 512;
const MIN_JOB_RESULT_BYTES: usize = aw_tools::filesystem::job_manager::MAX_COMPACT_JOB_STATUS_BYTES;
const DEFAULT_LOCAL_RESULT_BYTES: usize = 96 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalToolLimits {
    pub schema: aw_tools::filesystem::schema::SchemaCaps,
    /// Shared configured grep work budget, consistent with schema context.
    pub grep_work: aw_tools::search::GrepLimits,
    /// Shared model-facing Job defaults and ceilings, independent of JobManager quota.
    pub job_profile: aw_tools::toolset::JobProfile,
    /// Semantic native-tool result ceiling. Direct paged tools and retained
    /// native Job results share this bound; outer Agent presentation may be tighter.
    pub result_bytes: usize,
    /// Per-stream retained/truncated shell output ceiling. This is independent
    /// from compact ShellNode terminal metadata and may only narrow the default.
    pub shell_stream_bytes: usize,
    /// Aggregate old+new text admitted by one edit request. Per-file and total
    /// mutation work remain fixed shared safety bounds below this adapter.
    pub edit_text_bytes: usize,
    /// Aggregate decoded bytes admitted by one bwrite/bedit request. This is
    /// independent from `schema.binary_data_bytes`, which bounds each encoded
    /// JSON string before decoding.
    pub binary_decoded_bytes: usize,
    pub jobs: aw_tools::filesystem::job_manager::Limits,
}
impl Default for LocalToolLimits {
    fn default() -> Self {
        Self {
            schema: aw_tools::filesystem::schema::SchemaCaps {
                parallel_reads: true,
                ..Default::default()
            },
            grep_work: aw_tools::search::GrepLimits::default(),
            job_profile: aw_tools::toolset::JobProfile::default(),
            result_bytes: DEFAULT_LOCAL_RESULT_BYTES,
            shell_stream_bytes: 48 * 1024,
            edit_text_bytes: 48 * 1024,
            binary_decoded_bytes: 48 * 1024,
            jobs: aw_tools::filesystem::job_manager::Limits::default(),
        }
    }
}
impl LocalToolLimits {
    /// Compose a validated shared factory with AW-specific resource ceilings.
    /// This never issues ToolPolicy/Envelope authority and cannot widen AW's
    /// built-in safety defaults; normal host validation still runs at configure.
    pub fn with_toolset(mut self, set: &aw_tools::toolset::Toolset) -> Self {
        self.schema = set.schema_caps();
        self.grep_work = set.grep_limits();
        self.job_profile = set.jobs_profile();
        self
    }

    pub(crate) fn validate_job_runtime_capacity(
        self,
        graph_width: usize,
        max_graph_nodes: usize,
        native_nodes: bool,
        shell_nodes: bool,
    ) -> Result<()> {
        if graph_width == 0 || graph_width > self.jobs.max_active_nodes {
            return Err(Error::Config(
                "Graph parallel ceiling exceeds configured Job active-node ceiling".into(),
            ));
        }
        if self.result_bytes < MIN_JOB_RESULT_BYTES {
            return Err(Error::Config(
                "Job controls require enough result budget for one complete compact Job status"
                    .into(),
            ));
        }
        if !(1..=aw_tools::filesystem::batch::MAX_OPS).contains(&max_graph_nodes) {
            return Err(Error::Config(
                "Job Graph node ceiling exceeds the shared safety maximum".into(),
            ));
        }
        let native_reservation = if native_nodes {
            self.result_bytes as u64
        } else {
            0
        };
        let shell_reservation = if shell_nodes {
            (job_host::SHELL_RESULT_BYTES as u64)
                .checked_add(2 * self.shell_stream_bytes as u64)
                .ok_or_else(|| Error::Config("ShellNode spool reservation overflow".into()))?
        } else {
            0
        };
        let per_node = native_reservation.max(shell_reservation);
        let minimum_graph_spool = per_node
            .checked_mul(max_graph_nodes as u64)
            .ok_or_else(|| Error::Config("Job Graph spool reservation overflow".into()))?;
        if minimum_graph_spool > 0 && self.jobs.max_spool_bytes < minimum_graph_spool {
            return Err(Error::Config(
                "Job spool ceiling cannot retain one maximum constructible Graph's exact node results"
                    .into(),
            ));
        }
        Ok(())
    }

    pub(crate) fn request_limits(self) -> aw_tools::filesystem::request::Limits {
        aw_tools::filesystem::request::Limits {
            schema: self.schema,
            edit_text_bytes: self.edit_text_bytes,
            binary_decoded_bytes: self.binary_decoded_bytes,
        }
    }

    fn validate_for_core_tools(
        self,
        tools: &[aw_tools::filesystem::schema::Tool],
        shell: bool,
        jobs: bool,
    ) -> Result<Self> {
        use aw_tools::filesystem::schema::Tool as T;
        let defaults = Self::default();
        let request_limits = self.request_limits();
        for tool in tools {
            request_limits
                .validate_for(*tool)
                .map_err(|error| Error::Config(error.to_string()))?;
            let widened = match tool {
                T::Read => self.schema.read_line_limit > defaults.schema.read_line_limit,
                T::Write => self.schema.text_write_bytes > defaults.schema.text_write_bytes,
                T::Patch => self.schema.patch_bytes > defaults.schema.patch_bytes,
                T::Bread => {
                    self.schema.binary_read_bytes > defaults.schema.binary_read_bytes
                        || self.schema.binary_encoded_read_bytes
                            > defaults.schema.binary_encoded_read_bytes
                        || self.schema.typed_media
                }
                T::Bwrite => self.schema.binary_data_bytes > defaults.schema.binary_data_bytes,
                T::Bedit => {
                    self.schema.binary_data_bytes > defaults.schema.binary_data_bytes
                        || self.schema.binary_edit_ranges > defaults.schema.binary_edit_ranges
                }
                T::Ls | T::Find | T::Grep | T::Edit | T::Copy | T::Move | T::Remove => false,
            };
            if widened {
                return Err(Error::Config(
                    "enabled local-tool schema limits may only narrow AW built-in defaults; typed media is host-owned"
                        .into(),
                ));
            }
        }

        if (!tools.is_empty() || shell || jobs)
            && !(MIN_LOCAL_RESULT_BYTES..=defaults.result_bytes).contains(&self.result_bytes)
        {
            return Err(Error::Config(
                "enabled local-tool result limit must stay within AW built-in bounds".into(),
            ));
        }
        if shell && !(1..=defaults.shell_stream_bytes).contains(&self.shell_stream_bytes) {
            return Err(Error::Config(
                "enabled shell stream limit must stay within AW built-in bounds".into(),
            ));
        }
        if tools.contains(&T::Edit)
            && !(1..=defaults.edit_text_bytes).contains(&self.edit_text_bytes)
        {
            return Err(Error::Config(
                "enabled edit text limit must stay within AW built-in bounds".into(),
            ));
        }
        if tools
            .iter()
            .any(|tool| matches!(tool, T::Bwrite | T::Bedit))
            && !(1..=defaults.binary_decoded_bytes).contains(&self.binary_decoded_bytes)
        {
            return Err(Error::Config(
                "enabled decoded binary limit must stay within AW built-in bounds".into(),
            ));
        }
        if tools.contains(&T::Grep)
            && (self.grep_work.context_max != self.schema.grep_context_max
                || self.grep_work.scan_bytes > aw_tools::search::GrepLimits::default().scan_bytes
                || self.grep_work.scan_files > aw_tools::search::GrepLimits::default().scan_files
                || self.grep_work.candidates > aw_tools::search::GrepLimits::default().candidates
                || self.grep_work.text_file_bytes
                    > aw_tools::search::GrepLimits::default().text_file_bytes
                || self.grep_work.duration > aw_tools::search::GrepLimits::default().duration
                || self.grep_work.output_bytes
                    > aw_tools::search::GrepLimits::default().output_bytes)
        {
            return Err(Error::Config(
                "grep host limits must narrow shared defaults".into(),
            ));
        }
        if jobs {
            let factory = aw_tools::toolset::Toolset::builder()
                .filesystem(self.schema)
                .grep(aw_tools::toolset::GrepProfile {
                    max_context: self.schema.grep_context_max,
                    default_context: self.schema.grep_context_default,
                    limits: self.grep_work,
                })
                .jobs(self.job_profile)
                .only(tools.iter().copied())
                .build()
                .map_err(|error| Error::Config(error.to_string()))?;
            let _ = factory;
            if self.job_profile.get_tail_max > defaults.job_profile.get_tail_max
                || self.job_profile.get_wait_max_ms > defaults.job_profile.get_wait_max_ms
                || self.job_profile.read_wait_max_ms > defaults.job_profile.read_wait_max_ms
                || self.job_profile.list_page_max > defaults.job_profile.list_page_max
            {
                return Err(Error::Config(
                    "AW Job profile must narrow its built-in ceilings".into(),
                ));
            }
            self.jobs
                .validate()
                .map_err(|_| Error::Config("invalid shared JobManager limits".into()))?;
            if self.jobs.max_retained_jobs > defaults.jobs.max_retained_jobs
                || self.jobs.max_exposed_jobs > defaults.jobs.max_exposed_jobs
                || self.jobs.max_hidden_jobs > defaults.jobs.max_hidden_jobs
                || self.jobs.max_active_nodes > defaults.jobs.max_active_nodes
                || self.jobs.max_hidden_replays > defaults.jobs.max_hidden_replays
                || self.jobs.max_spool_bytes > defaults.jobs.max_spool_bytes
            {
                return Err(Error::Config(
                    "enabled local AW Job limits may only narrow built-in numeric defaults".into(),
                ));
            }
        }
        Ok(self)
    }

    /// Host-facing validation for a named enabled filesystem subset. Unknown
    /// names are rejected; shell and Job surfaces are explicit orthogonal flags.
    pub fn validate_for_names(self, names: &[&str], shell: bool, jobs: bool) -> Result<Self> {
        let mut tools = Vec::with_capacity(names.len());
        for name in names {
            let tool = aw_tools::filesystem::schema::Tool::from_name(name).ok_or_else(|| {
                Error::Config("unknown local filesystem tool in limits profile".into())
            })?;
            if !tools.contains(&tool) {
                tools.push(tool);
            }
        }
        self.validate_for_core_tools(&tools, shell, jobs)
    }

    /// Validate the complete direct local surface, including shell but excluding
    /// JobManager quotas.
    pub fn validate_direct(self) -> Result<Self> {
        self.validate_for_core_tools(&aw_tools::filesystem::schema::Tool::ALL, true, false)
    }

    /// Validate the complete built-in local surface including Jobs.
    pub fn validate(self) -> Result<Self> {
        self.validate_for_core_tools(&aw_tools::filesystem::schema::Tool::ALL, true, true)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalToolConcurrency {
    /// Graph-internal global ceiling. The default preserves the historical
    /// shared Job width; hosts may narrow it for a configured Agent.
    pub graph_width: usize,
    /// The same host-owned read/shell ceilings used by the Agent scheduler.
    pub parallelism: aw_agent_core::ToolParallelism,
}
impl Default for LocalToolConcurrency {
    fn default() -> Self {
        Self {
            graph_width: 8,
            parallelism: aw_agent_core::ToolParallelism::default(),
        }
    }
}
impl LocalToolConcurrency {
    pub fn validate(self) -> Result<Self> {
        if !(1..=8).contains(&self.graph_width) {
            return Err(Error::Config("Graph parallel ceiling must be 1..=8".into()));
        }
        self.parallelism.validate()?;
        Ok(self)
    }
}

#[derive(Clone, Debug)]
pub struct LocalToolOptions {
    pub root: PathBuf,
    /// Require owner approval before every original native text `write`. Graph writes are unavailable.
    pub require_write_approval: bool,
    /// Ask before dispatching a direct native Bash call on this owner.
    pub require_bash_approval: bool,
    pub mode: ToolMode,
    pub execution_site: String,
    pub bash: Option<PathBuf>,
    /// Independent host grant for live Process stdin. This is not a model tool
    /// and does not follow automatically from shell or jobs_send authority.
    pub process_input: bool,
    /// Trusted minimum for this configured native shell's Process scope,
    /// including finite and Graph execution. Not filesystem isolation, a
    /// backend selector, or authority over externally routed tools.
    pub local_process_containment: process::ContainmentRequirement,
    /// Host-injected Agent/Turn jobs_* router. The slot itself is not authority
    /// and finite-only/standalone hosts leave it empty.
    pub agent_jobs: Arc<agent_jobs::AgentJobRouterSlot>,
    /// Host-injected DL-200 Events router. The slot itself grants nothing;
    /// model visibility still comes only from exact ToolPolicy registration.
    pub events: Arc<events::EventRouterSlot>,
    /// Optional host-owned semantic execution router. Empty preserves the exact
    /// existing Local executor with no auxiliary model/delegate work.
    pub operation_router: Arc<operation_router::OperationRouterSlot>,
    /// Host policy around sealed Graph admission and activation. Empty preserves
    /// the existing JobManager scheduler exactly.
    pub graph_policy_router: Arc<operation_router::GraphPolicyRouterSlot>,
    /// Late-bound host-owned Graph executors such as the real AW Agent
    /// constructor. Empty keeps the provider/standalone Graph vocabulary
    /// conservative and cannot grant a tool by itself.
    pub graph_host_tools: Arc<operation_router::GraphHostToolSlot>,
    /// Static host intent to expose the real AW Agent constructor in the cached
    /// Batch schema. Execution still requires a live host-tool binding + grant.
    pub allow_agent_graph: bool,
    /// Advertise constructor wake metadata only when this exact Agent has a
    /// bounded live wake owner and an installed Agent jobs router.
    pub allow_wake: bool,
    /// Attach the Job runtime to the durable Agent owner, independently of any
    /// model-facing finite constructor. Tool grants still follow the allowlist.
    pub durable_jobs: bool,
    /// Existing AW private state root used only for crash-safe internal tool
    /// records. None preserves explicit memory-only/direct SDK semantics.
    pub private_state_dir: Option<PathBuf>,
    pub selected_tools: Vec<String>,
    pub concurrency: LocalToolConcurrency,
    pub limits: LocalToolLimits,
}
impl LocalToolOptions {
    pub fn with_toolset(mut self, toolset: &aw_tools::toolset::Toolset) -> Self {
        self.limits = self.limits.with_toolset(toolset);
        self
    }

    pub fn new(root: impl Into<PathBuf>, mode: ToolMode) -> Self {
        Self {
            root: root.into(),
            require_write_approval: false,
            require_bash_approval: false,
            mode,
            execution_site: "local".into(),
            bash: None,
            process_input: false,
            local_process_containment: Default::default(),
            agent_jobs: Arc::new(agent_jobs::AgentJobRouterSlot::default()),
            events: Arc::new(events::EventRouterSlot::default()),
            operation_router: Arc::new(operation_router::OperationRouterSlot::default()),
            graph_policy_router: Arc::new(operation_router::GraphPolicyRouterSlot::default()),
            graph_host_tools: Arc::new(operation_router::GraphHostToolSlot::default()),
            allow_agent_graph: false,
            allow_wake: false,
            durable_jobs: false,
            private_state_dir: None,
            selected_tools: Vec::new(),
            concurrency: LocalToolConcurrency::default(),
            limits: LocalToolLimits::default(),
        }
    }
}
struct ParallelismCeiling {
    ceiling: aw_agent_core::ToolParallelism,
}
impl ToolPolicyLifecycle for ParallelismCeiling {
    fn validate_parallelism(&self, next: aw_agent_core::ToolParallelism) -> Result<()> {
        let ceiling = self.ceiling;
        if next.max_parallel_reads > ceiling.max_parallel_reads
            || next.max_parallel_shell > ceiling.max_parallel_shell
            || (next.allow_parallel_shell && !ceiling.allow_parallel_shell)
        {
            return Err(Error::Config(
                "tool parallel policy may only narrow the configured local-tool ceiling".into(),
            ));
        }
        Ok(())
    }
}

/// Adapter-only metadata projection. The original Tool retains all
/// authority checks, argument validation, scheduling and execution.
struct DescribedTool {
    tool: Arc<dyn Tool>,
    spec: ToolSpec,
}
impl Tool for DescribedTool {
    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }
    fn is_available(&self) -> bool {
        self.tool.is_available()
    }
    fn validate(&self, arguments: &serde_json::Value) -> Result<()> {
        self.tool.validate(arguments)
    }
    fn can_run_parallel(&self, first: &serde_json::Value, second: &serde_json::Value) -> bool {
        self.tool.can_run_parallel(first, second)
    }
    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a serde_json::Value) -> ToolFuture<'a> {
        self.tool.execute(ctx, arguments)
    }
}

fn routed_tool(
    tool: Arc<dyn Tool>,
    router: &Arc<operation_router::OperationRouterSlot>,
    catalog: Option<&aw_tools::toolset::Toolset>,
) -> Result<Arc<dyn Tool>> {
    let tool = described_tool(tool, catalog)?;
    Ok(Arc::new(operation_router::RoutedTool::new(
        tool,
        router.clone(),
    )?))
}

fn described_tool(
    tool: Arc<dyn Tool>,
    catalog: Option<&aw_tools::toolset::Toolset>,
) -> Result<Arc<dyn Tool>> {
    Ok(match catalog {
        Some(catalog) => {
            let mut spec = tool.spec();
            let operation = aw_tools::OperationId::from_model_name(&spec.name)
                .ok_or_else(|| Error::Config("unknown canonical tool metadata target".into()))?;
            if !catalog.has_text_override(operation) {
                tool
            } else {
                let mut title = aw_tools::toolset::operation_title(operation).to_owned();
                catalog
                    .override_descriptions(
                        operation,
                        &mut title,
                        &mut spec.description,
                        &mut spec.parameters,
                    )
                    .map_err(|err| Error::Config(err.to_string()))?;
                Arc::new(DescribedTool { tool, spec })
            }
        }
        None => tool,
    })
}

struct OfferContext<'a, 'b> {
    selected: &'a BTreeSet<&'b str>,
    available: &'a mut BTreeSet<String>,
    policy: &'a mut ToolPolicy,
    actor: &'a PrincipalId,
    router: &'a Arc<operation_router::OperationRouterSlot>,
    catalog: Option<&'a aw_tools::toolset::Toolset>,
}
fn offer<T: Tool + 'static>(
    builder: AgentBuilder,
    tool: T,
    context: &mut OfferContext<'_, '_>,
) -> Result<AgentBuilder> {
    offer_shared(builder, Arc::new(tool), context)
}
fn offer_shared(
    builder: AgentBuilder,
    tool: Arc<dyn Tool>,
    context: &mut OfferContext<'_, '_>,
) -> Result<AgentBuilder> {
    let spec = tool.spec();
    context.available.insert(spec.name.clone());
    if context.selected.is_empty() || context.selected.contains(spec.name.as_str()) {
        context
            .policy
            .permit_host(context.actor.clone(), &spec.name, &spec.effect)?;
        Ok(builder.shared_tool(routed_tool(tool, context.router, context.catalog)?))
    } else {
        Ok(builder)
    }
}
fn offer_unrouted_shared(
    builder: AgentBuilder,
    tool: Arc<dyn Tool>,
    context: &mut OfferContext<'_, '_>,
) -> Result<AgentBuilder> {
    let spec = tool.spec();
    context.available.insert(spec.name.clone());
    if context.selected.is_empty() || context.selected.contains(spec.name.as_str()) {
        context
            .policy
            .permit_host(context.actor.clone(), &spec.name, &spec.effect)?;
        Ok(builder.shared_tool(tool))
    } else {
        Ok(builder)
    }
}

fn offer_job(
    builder: AgentBuilder,
    tool: jobs_tools::JobsTool,
    required: bool,
    context: &mut OfferContext<'_, '_>,
) -> Result<AgentBuilder> {
    let spec = tool.spec();
    context.available.insert(spec.name.clone());
    if required || context.selected.is_empty() || context.selected.contains(spec.name.as_str()) {
        context
            .policy
            .permit_host(context.actor.clone(), &spec.name, &spec.effect)?;
        let version = tool.version()?;
        let tool = routed_tool(Arc::new(tool), context.router, context.catalog)?;
        Ok(builder.versioned_tool(tool, version))
    } else {
        Ok(builder)
    }
}
/// Existing host composition remains unchanged when no toolset is supplied.
pub fn configure(
    builder: AgentBuilder,
    actor: PrincipalId,
    options: &LocalToolOptions,
) -> Result<AgentBuilder> {
    Ok(configure_inner(builder, actor, options, None, configured_shell)?.builder)
}

pub struct ConfiguredLocalTools {
    pub builder: AgentBuilder,
    pub job_runtime: Option<Arc<job_runtime::JobRuntime>>,
}

/// Host-facing variant of `configure` that returns the exact finite-work
/// runtime installed into the Agent builder. No second runtime is constructed:
/// lifecycle owners can retain this handle to fence/cancel/wait on the same
/// Job namespace used by the model-facing tools.
pub fn configure_with_runtime(
    builder: AgentBuilder,
    actor: PrincipalId,
    options: &LocalToolOptions,
) -> Result<ConfiguredLocalTools> {
    configure_inner(builder, actor, options, None, configured_shell)
}

/// Install the same pinned, network-denied Bash for direct calls, finite Jobs
/// and Graph nodes. The caller explicitly selects `bash` and can grant other
/// tools independently. Operation and Graph dispatch are bound locally at
/// configuration time. Private host state must be outside every mounted tree.
#[cfg(target_os = "linux")]
pub fn configure_with_sandboxed_bash(
    builder: AgentBuilder,
    actor: PrincipalId,
    options: &LocalToolOptions,
    profile: &BashSandbox,
) -> Result<ConfiguredLocalTools> {
    if options.execution_site != "local"
        || !options
            .mode
            .access()
            .permits(aw_tools::filesystem::access::Action::Shell)
        || !options.selected_tools.iter().any(|name| name == "bash")
        || options.bash.is_some()
    {
        return Err(Error::Config(
            "sandboxed Bash requires an explicit local bash grant using the prepared interpreter"
                .into(),
        ));
    }
    if !profile.matches_root(&options.root.canonicalize()?)? {
        return Err(Error::Config(
            "sandbox workspace differs from the local tool root".into(),
        ));
    }
    if let Some(state) = &options.private_state_dir {
        aw_platform::ensure_private_dir(state)?;
        let mounts = std::iter::once(profile.root())
            .chain(profile.runtime_sources().iter().map(PathBuf::as_path));
        private_artifacts::validate_source_artifact_state(&state.canonicalize()?, mounts)?;
    }
    if options.operation_router.is_installed()? || options.graph_policy_router.current()?.is_some()
    {
        return Err(Error::Config(
            "sandboxed Bash requires local operation and Graph dispatch".into(),
        ));
    }
    // A later router installation on the caller's slots must not substitute an
    // external executor for a command admitted under this profile.
    let fixed = LocalToolOptions {
        operation_router: Default::default(),
        graph_policy_router: Default::default(),
        ..options.clone()
    };
    configure_inner(builder, actor, &fixed, None, |_, _, limit| {
        shell::NativeShell::sandboxed(profile, limit)
    })
}

/// Apply metadata hooks and configured limits through the original AW Agent
/// tool registry. Catalog metadata never grants tools or changes effects.
pub fn configure_with_toolset(
    builder: AgentBuilder,
    actor: PrincipalId,
    options: &LocalToolOptions,
    toolset: &aw_tools::toolset::Toolset,
) -> Result<AgentBuilder> {
    let mut configured = options.clone();
    configured.limits = options.limits.with_toolset(toolset);
    Ok(configure_inner(builder, actor, &configured, Some(toolset), configured_shell)?.builder)
}
/// Register only explicit canonical native tools. No ambient root, shell,
/// Job or mutable router fallback.
pub fn configure_routed_native(
    builder: AgentBuilder,
    actor: PrincipalId,
    options: &LocalToolOptions,
    route: Arc<dyn operation_router::OperationRouter>,
) -> Result<AgentBuilder> {
    Ok(configure_fixed_sources(builder, actor, options, Some(route), None, None)?.builder)
}

/// Explicit host-selected foreground Process Job. The embedding host
/// retains the actual executor owner; the shell registry holds it weakly.
pub fn configure_source_process(
    builder: AgentBuilder,
    actor: PrincipalId,
    options: &LocalToolOptions,
    operation: aw_tools::OperationId,
    executor: Arc<dyn process::SourceJobProcessExecutor>,
) -> Result<ConfiguredLocalTools> {
    configure_fixed_sources(
        builder,
        actor,
        options,
        None,
        Some((operation, executor)),
        None,
    )
}

/// Compose the original fixed native tools and one fixed foreground
/// Process Job in the same Agent registry. No ambient root, Graph or
/// additional tool/control grants are constructed. The embedding host
/// supplies the actual authority and retains both route owners.
pub fn configure_source_tools(
    builder: AgentBuilder,
    actor: PrincipalId,
    options: &LocalToolOptions,
    native: Arc<dyn operation_router::OperationRouter>,
    operation: aw_tools::OperationId,
    executor: Arc<dyn process::SourceJobProcessExecutor>,
) -> Result<ConfiguredLocalTools> {
    configure_fixed_sources(
        builder,
        actor,
        options,
        Some(native),
        Some((operation, executor)),
        None,
    )
}

/// Explicit fixed foreground native Graph. Only the selected native peer
/// tools and constructor are offered; the same route owns both. No shell,
/// mutable router, nested/interactive/background Job or control fallback.
pub fn configure_source_graph<R>(
    builder: AgentBuilder,
    actor: PrincipalId,
    options: &LocalToolOptions,
    route: Arc<R>,
) -> Result<ConfiguredLocalTools>
where
    R: operation_router::OperationRouter + native_filesystem::SourceGraphExecutor + 'static,
{
    configure_fixed_sources(
        builder,
        actor,
        options,
        Some(route.clone()),
        None,
        Some(route),
    )
}

/// Fixed native/Process foreground Graph using the same peer registry,
/// source route and original finite Job runtime.
pub fn configure_source_graph_with_process(
    builder: AgentBuilder,
    actor: PrincipalId,
    options: &LocalToolOptions,
    route: Arc<dyn native_filesystem::SourceGraphExecutor>,
    operation: aw_tools::OperationId,
    executor: Arc<dyn process::SourceJobProcessExecutor>,
) -> Result<ConfiguredLocalTools> {
    configure_fixed_sources(
        builder,
        actor,
        options,
        Some(route.clone()),
        Some((operation, executor)),
        Some(route),
    )
}

fn configure_fixed_sources(
    mut builder: AgentBuilder,
    actor: PrincipalId,
    options: &LocalToolOptions,
    native: Option<Arc<dyn operation_router::OperationRouter>>,
    process: Option<(
        aw_tools::OperationId,
        Arc<dyn process::SourceJobProcessExecutor>,
    )>,
    graph: Option<Arc<dyn native_filesystem::SourceGraphExecutor>>,
) -> Result<ConfiguredLocalTools> {
    use aw_tools::{filesystem::schema::Tool as FsTool, OperationId};
    let selected = options
        .selected_tools
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    if selected.is_empty()
        || selected.len() != options.selected_tools.len()
        || options.process_input
        || (options.require_write_approval && selected.contains("write"))
        || (options.require_bash_approval && selected.contains("bash"))
        || options.allow_agent_graph
        || options.allow_wake
        || builder.tool_policy_snapshot().has_grants()
        || options.operation_router.is_installed()?
    {
        return Err(Error::Denied(
            "fixed source tools require an explicit host selection",
        ));
    }
    let mut native_tools = Vec::new();
    let mut process_selected = false;
    for name in &selected {
        if let Some(tool) = FsTool::from_name(name) {
            if native.is_none()
                || tool == FsTool::Remove
                || !options.mode.access().permits(tool.action())
            {
                return Err(Error::Denied(
                    "source native tool selection exceeds host capability",
                ));
            }
            native_tools.push(tool);
        } else if *name == "batch" && graph.is_some() {
            continue;
        } else if process.as_ref().is_some_and(|(operation, _)| {
            matches!(
                operation,
                OperationId::Bash | OperationId::Pwsh | OperationId::Powershell
            ) && operation.model_name() == *name
        }) {
            process_selected = true;
        } else {
            return Err(Error::Denied("unsupported fixed source tool selection"));
        }
    }
    let graph_selected = graph.is_some();
    if native.is_some() == native_tools.is_empty()
        || graph_selected != selected.contains("batch")
        || (graph_selected
            && (options.execution_site != "local"
                || options.bash.is_some()
                || native_tools.iter().all(|tool| !tool.graph_eligible())))
        || process.is_some() != process_selected
        || (process_selected
            && (!options
                .mode
                .access()
                .permits(aw_tools::filesystem::access::Action::Shell)
                || options.execution_site != "local"
                || options.bash.is_some()))
    {
        return Err(Error::Denied(
            "source selection differs from registered driver routes",
        ));
    }
    let limits = options.limits.validate_for_core_tools(
        &native_tools,
        process_selected,
        process_selected || graph_selected,
    )?;
    let concurrency = options.concurrency.validate()?;
    let mut policy = builder.tool_policy_snapshot();
    if policy.execution_site != options.execution_site {
        if process_selected
            || graph_selected
            || policy.execution_site != ToolPolicy::default().execution_site
        {
            return Err(Error::Config(
                "fixed source tools cannot retarget host authority".into(),
            ));
        }
        policy.execution_site = options.execution_site.clone();
    }
    policy.max_parallel_reads = policy
        .max_parallel_reads
        .min(concurrency.parallelism.max_parallel_reads);
    policy.allow_parallel_bash &= concurrency.parallelism.allow_parallel_shell;
    policy.max_parallel_bash = policy
        .max_parallel_bash
        .min(concurrency.parallelism.max_parallel_shell);
    if process_selected || graph_selected {
        // Complete source custody is exclusive, including reads. A mixed
        // direct tool set never starts two source effects in a wave.
        policy.max_parallel_reads = 1;
        policy.allow_parallel_bash = false;
        policy.max_parallel_bash = 1;
    }
    let effective = LocalToolConcurrency {
        graph_width: if process_selected || graph_selected {
            1
        } else {
            concurrency.graph_width
        },
        parallelism: policy.parallelism(),
    };
    builder = builder.tool_policy_lifecycle(Arc::new(ParallelismCeiling {
        ceiling: effective.parallelism,
    }));
    if let Some(native) = native {
        for &tool in &native_tools {
            let fixed = operation_router::RoutedTool::fixed(
                Arc::new(RoutedNativeTool { tool, limits }),
                native.clone(),
            )?;
            if (process_selected || graph_selected)
                && fixed.claim_route() != Some(aw_agent_core::tool::ToolClaimRoute::NativeSourceV1)
            {
                return Err(Error::Denied(
                    "mixed source tools require exact fixed native claim gate",
                ));
            }
            let spec = fixed.spec();
            policy.permit_host(actor.clone(), &spec.name, &spec.effect)?;
            builder = builder.shared_tool(Arc::new(fixed));
        }
    }
    let job_runtime = if graph_selected || process_selected {
        let runtime = if let Some(route) = graph {
            let graph_tools = native_tools
                .into_iter()
                .filter(|tool| tool.graph_eligible())
                .collect();
            job_runtime::JobRuntime::new_source_graph(
                builder.tool_binding_authority(),
                limits,
                effective,
                graph_tools,
                route,
            )?
        } else {
            job_runtime::JobRuntime::new_source_process(
                builder.tool_binding_authority(),
                limits,
                effective,
            )?
        };
        if let Some((operation, executor)) = process {
            let shell = Arc::new(shell::NativeShell::source(
                options.root.clone(),
                operation,
                limits.shell_stream_bytes,
                executor,
            )?);
            runtime.register_shell(shell.clone())?;
            policy.permit_host(actor.clone(), operation.model_name(), &ToolEffect::Process)?;
            builder =
                builder.shared_tool(Arc::new(job_tools::JobShell::new(runtime.clone(), shell)));
        }
        if graph_selected {
            policy.permit_host(actor, "batch", &ToolEffect::Control)?;
            builder = builder.shared_tool(Arc::new(job_tools::Batch::source(
                runtime.clone(),
                process_selected,
            )));
        }
        builder = builder
            .scope_lifecycle(runtime.clone())
            .tool_policy_lifecycle(runtime.clone());
        Some(runtime)
    } else {
        None
    };
    Ok(ConfiguredLocalTools {
        builder: builder.tool_policy(policy),
        job_runtime,
    })
}

/// Job controls selectable independently when a durable Agent owner is attached.
pub const JOB_CONTROL_NAMES: &[&str] = &[
    "jobs_list",
    "jobs_get",
    "jobs_read",
    "jobs_ack",
    "jobs_send",
    "jobs_cancel",
];

fn configured_shell(
    options: &LocalToolOptions,
    root: &Path,
    max_output_bytes: usize,
) -> Result<shell::NativeShell> {
    #[cfg(unix)]
    use shell::Bash as LocalShell;
    #[cfg(windows)]
    use shell::PowerShell as LocalShell;
    #[cfg(unix)]
    let (missing, invalid) = (
        "trusted mode needs an absolute --tools-bash executable",
        "bash must be an absolute executable file",
    );
    #[cfg(windows)]
    let (missing, invalid) = (
        "trusted mode needs an absolute --tools-powershell executable",
        "powershell executable must be absolute",
    );
    let executable = options
        .bash
        .as_ref()
        .ok_or_else(|| Error::Config(missing.into()))?;
    if !executable.is_absolute() || !executable.is_file() {
        return Err(Error::Config(invalid.into()));
    }
    LocalShell::with_output_limit(root.to_owned(), executable.clone(), max_output_bytes)
}

fn configure_inner(
    mut builder: AgentBuilder,
    actor: PrincipalId,
    options: &LocalToolOptions,
    catalog: Option<&aw_tools::toolset::Toolset>,
    make_shell: impl FnOnce(&LocalToolOptions, &Path, usize) -> Result<shell::NativeShell>,
) -> Result<ConfiguredLocalTools> {
    if options.mode == ToolMode::Off {
        if options.selected_tools.is_empty() {
            return Ok(ConfiguredLocalTools {
                builder,
                job_runtime: None,
            });
        }
        let events_installed = options.events.is_installed()?;
        let host_controls = options.selected_tools.iter().all(|name| {
            (events_installed && events::EVENT_TOOL_NAMES.contains(&name.as_str()))
                || (options.durable_jobs && JOB_CONTROL_NAMES.contains(&name.as_str()))
        });
        if !host_controls {
            return Err(Error::Denied(
                "ToolMode::Off permits only host-backed Event and Job controls",
            ));
        }
    }
    if options.require_bash_approval && options.execution_site != "local" {
        return Err(Error::Config(
            "Bash approval requires local execution".into(),
        ));
    }
    let concurrency = options.concurrency.validate()?;
    let selected = options
        .selected_tools
        .iter()
        // Input-only legacy selection alias. The registered model tool
        // advertises the sealed DL-150 pwsh identity on Windows.
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let constructor_selected = selected
        .iter()
        .any(|name| matches!(*name, "batch" | "bash" | "pwsh" | "powershell"));
    let control_selected = selected.iter().any(|name| JOB_CONTROL_NAMES.contains(name));
    let wants_jobs =
        selected.is_empty() || constructor_selected || control_selected || options.durable_jobs;
    let active_tools = aw_tools::filesystem::schema::Tool::ALL
        .into_iter()
        .filter(|tool| catalog.is_none_or(|catalog| catalog.tools().contains(tool)))
        .filter(|tool| options.mode.access().permits(tool.action()))
        .filter(|tool| selected.is_empty() || selected.contains(tool.name()))
        .collect::<Vec<_>>();
    let shell_enabled = options
        .mode
        .access()
        .permits(aw_tools::filesystem::access::Action::Shell)
        && (selected.is_empty()
            || selected.iter().any(|name| {
                #[cfg(unix)]
                {
                    *name == "bash"
                }
                #[cfg(windows)]
                {
                    matches!(*name, "pwsh" | "powershell")
                }
            }));
    let limits =
        options
            .limits
            .validate_for_core_tools(&active_tools, shell_enabled, wants_jobs)?;
    let mut policy = builder.tool_policy_snapshot();
    if options.process_input {
        policy.permit_host(actor.clone(), "process.input", &ToolEffect::Control)?;
    }
    if policy.execution_site != options.execution_site {
        let default_site = ToolPolicy::default().execution_site;
        if policy.execution_site == default_site && !policy.has_grants() {
            policy.execution_site = options.execution_site.clone();
        } else {
            return Err(Error::Config(
                "local tools cannot retarget an existing host tool execution site".into(),
            ));
        }
    }
    // Adapter composition is narrow-only for host resource policy. Existing
    // builder ceilings are authoritative; LocalToolOptions may tighten them but
    // must never silently widen an embedding host's scheduler policy.
    policy.max_parallel_reads = policy
        .max_parallel_reads
        .min(concurrency.parallelism.max_parallel_reads);
    policy.allow_parallel_bash &= concurrency.parallelism.allow_parallel_shell;
    policy.max_parallel_bash = policy
        .max_parallel_bash
        .min(concurrency.parallelism.max_parallel_shell);
    let effective_concurrency = LocalToolConcurrency {
        graph_width: concurrency.graph_width,
        parallelism: policy.parallelism(),
    };
    builder = builder.tool_policy_lifecycle(Arc::new(ParallelismCeiling {
        ceiling: effective_concurrency.parallelism,
    }));
    let (root, root_path) = if options.mode == ToolMode::Off {
        (None, PathBuf::new())
    } else {
        let (root, path) =
            private_artifacts::open_root(&options.root, options.private_state_dir.as_deref())?;
        (Some(Arc::new(root)), path)
    };
    let durable_remove = root
        .as_ref()
        .is_some_and(|root| root.private_artifacts().is_durable());
    let mut available = BTreeSet::new();
    let multi_node_constructor = selected.is_empty() || selected.contains("batch");
    let max_graph_nodes = if multi_node_constructor {
        aw_tools::filesystem::batch::MAX_OPS
    } else {
        1
    };
    let graph_native_tools = aw_tools::filesystem::schema::Tool::GRAPH_NATIVE
        .into_iter()
        .filter(|tool| catalog.is_none_or(|catalog| catalog.tools().contains(tool)))
        .filter(|tool| options.mode.access().permits(tool.action()))
        .filter(|tool| *tool != aw_tools::filesystem::schema::Tool::Remove || durable_remove)
        .filter(|tool| {
            *tool != aw_tools::filesystem::schema::Tool::Write || !options.require_write_approval
        })
        .filter(|tool| selected.is_empty() || selected.contains(tool.name()))
        .collect::<Vec<_>>();
    let graph_available = !graph_native_tools.is_empty()
        || (shell_enabled && !options.require_bash_approval)
        || options.allow_agent_graph;
    if control_selected && !constructor_selected && !options.durable_jobs {
        return Err(Error::Denied(
            "selected finite Job controls require batch/shell",
        ));
    }
    if selected.contains("batch") && !graph_available {
        return Err(Error::Denied(
            "batch requires a selected node that can execute without individual approval",
        ));
    }
    // Exact node results reserve their captured semantic capacity before an
    // effect starts and remain retained until ACK/expiry. Every constructor uses
    // the same capacity preflight so valid Graphs never degrade into quota-driven
    // skips merely because the host chose an internally inconsistent limit set.
    if wants_jobs {
        limits.validate_job_runtime_capacity(
            concurrency.graph_width.min(max_graph_nodes),
            max_graph_nodes,
            !graph_native_tools.is_empty(),
            shell_enabled,
        )?;
    }
    let mut offered = OfferContext {
        selected: &selected,
        available: &mut available,
        policy: &mut policy,
        actor: &actor,
        router: &options.operation_router,
        catalog,
    };
    if selected.contains(question::ASK_USER) {
        builder = offer_unrouted_shared(builder, Arc::new(question::AskUser), &mut offered)?;
    }
    if options.events.is_installed()? {
        for tool in events::model_tools(options.events.clone()) {
            builder = offer_unrouted_shared(builder, tool, &mut offered)?;
        }
    }

    let job_runtime = if wants_jobs {
        let runtime = job_runtime::JobRuntime::new_with_native_tools_bounded(
            root.clone(),
            builder.tool_binding_authority(),
            limits,
            effective_concurrency,
            job_runtime::JobRuntimeOptions {
                root_path: root.as_ref().map(|_| root_path.clone()),
                agent_jobs: options.agent_jobs.clone(),
                graph_policy: options.graph_policy_router.clone(),
                graph_host_tools: options.graph_host_tools.clone(),
                allow_agent_graph: options.allow_agent_graph,
                allow_wake: options.allow_wake,
                max_graph_nodes,
            },
            graph_native_tools,
        )?;
        builder = builder
            .scope_lifecycle(runtime.clone())
            .tool_policy_lifecycle(runtime.clone());
        for kind in [
            jobs_tools::JobsKind::List,
            jobs_tools::JobsKind::Get,
            jobs_tools::JobsKind::Read,
            jobs_tools::JobsKind::Ack,
            jobs_tools::JobsKind::Send,
            jobs_tools::JobsKind::Cancel,
        ] {
            builder = offer_job(
                builder,
                jobs_tools::JobsTool::new(runtime.clone(), kind),
                constructor_selected,
                &mut offered,
            )?;
        }
        Some(runtime)
    } else {
        offered.available.insert("batch".into());
        offered
            .available
            .extend(JOB_CONTROL_NAMES.iter().map(|name| (*name).to_owned()));
        None
    };
    if let Some(root) = &root {
        let ambient = native_filesystem::ambient::AmbientRoot::new(
            root.clone(),
            Some(root_path.clone()),
            options.agent_jobs.clone(),
        );
        for core in aw_tools::filesystem::schema::Tool::ALL {
            if catalog.is_some_and(|catalog| !catalog.tools().contains(&core))
                || !options.mode.access().permits(core.action())
            {
                continue;
            }
            if core == aw_tools::filesystem::schema::Tool::Remove && !durable_remove {
                continue;
            }
            let tool = Arc::new(CanonicalFilesystemTool::new(ambient.clone(), core, limits));
            builder = if options.require_write_approval
                && core == aw_tools::filesystem::schema::Tool::Write
            {
                // The approved operation executes only on the original local root.
                let reviewed = approval::ReviewedTool {
                    shell: None,
                    tool: described_tool(tool, catalog)?,
                    root: root_path.clone(),
                    router: options.operation_router.clone(),
                };
                offer_unrouted_shared(builder, Arc::new(reviewed), &mut offered)?
            } else {
                offer_shared(builder, tool, &mut offered)?
            };
        }
    }
    if shell_enabled {
        let runtime = job_runtime.as_ref().ok_or(Error::Protocol(
            "selected shell requires its original Job runtime",
        ))?;
        let mut shell = make_shell(options, &root_path, limits.shell_stream_bytes)?
            .requiring_containment(options.local_process_containment);
        let review = if options.require_bash_approval {
            Some(shell.require_approval()?)
        } else {
            None
        };
        let shell = Arc::new(shell);
        runtime.register_shell(shell.clone())?;
        let direct = Arc::new(job_tools::JobShell::new(runtime.clone(), shell));
        builder = if let Some(shell) = review {
            let reviewed = approval::ReviewedTool {
                tool: described_tool(direct, catalog)?,
                root: root_path.clone(),
                router: options.operation_router.clone(),
                shell: Some(shell),
            };
            offer_unrouted_shared(builder, Arc::new(reviewed), &mut offered)?
        } else {
            offer_shared(builder, direct, &mut offered)?
        };
    } else {
        #[cfg(unix)]
        if options
            .mode
            .access()
            .permits(aw_tools::filesystem::access::Action::Shell)
        {
            offered.available.insert("bash".into());
        }
    }
    // Seal the model-facing Graph schema only after every prepared interpreter
    // has been attached to the shared runtime. Registering Batch earlier would
    // capture a native-only schema even though the direct shell constructor was
    // live on the same runtime.
    if let Some(runtime) = job_runtime.as_ref().filter(|_| graph_available) {
        builder = offer(
            builder,
            job_tools::Batch::new(runtime.clone()),
            &mut offered,
        )?;
    }
    if selected
        .iter()
        .any(|name| !offered.available.contains(*name))
    {
        return Err(Error::Denied(
            "selected tool is unavailable under the current tool mode",
        ));
    }
    Ok(ConfiguredLocalTools {
        builder: builder.tool_policy(policy),
        job_runtime,
    })
}
pub fn validate_root(path: &Path) -> Result<PathBuf> {
    let path = path.canonicalize()?;
    if !path.is_dir() {
        return Err(Error::Config("tool root must be a directory".into()));
    }
    Ok(path)
}

#[cfg(test)]
mod tool_tests;
