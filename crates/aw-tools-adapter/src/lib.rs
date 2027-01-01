//! Explicit native host tools. AW owns authorization, journal, execution and
//! model-directed scheduling. This crate supplies only bounded tool adapters.
use aw_agent_core::*;
use aw_tools::filesystem::schema::Tool as FsTool;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};

pub mod agent_jobs;
pub mod approval;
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
pub use jobs_tools::JOB_CONTROL_NAMES;
pub mod operation_router;
mod private_artifacts;

pub mod browse;
pub mod media_port;
pub mod native_filesystem;
pub mod process;
pub mod question;
pub mod resident;
mod shell;
pub mod wait;
#[cfg(target_os = "linux")]
pub use shell::BashSandbox;

fn agent_effect(effect: aw_tools::ToolEffect) -> ToolEffect {
    match effect {
        aw_tools::ToolEffect::Read => ToolEffect::Read,
        aw_tools::ToolEffect::Write => ToolEffect::Write,
        aw_tools::ToolEffect::Process => ToolEffect::Process,
        aw_tools::ToolEffect::Control => ToolEffect::Control,
        aw_tools::ToolEffect::Unknown => ToolEffect::Unknown,
    }
}

fn platform_fs<T>(result: aw_platform::scoped_fs::Result<T>) -> Result<T> {
    result.map_err(platform_error)
}

fn platform_error(error: aw_platform::scoped_fs::ScopedError) -> Error {
    use aw_platform::scoped_fs::ScopedError;
    match error {
        ScopedError::Io(error) => Error::Io(error),
        ScopedError::Denied(reason) => Error::Denied(reason),
        ScopedError::Limit(reason) => Error::Limit(reason),
        ScopedError::Cancelled => Error::Cancelled,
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
            "rw" => Ok(Self::Workspace),
            "full" => Ok(Self::Trusted),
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
    pub pages: aw_tools::filesystem::schema::PageLimits,
    /// Preferred omitted `bread` window. Each format's byte cap still applies.
    pub binary_default_window: usize,
    /// Grep work and page bytes. The general result budget can further narrow the page.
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
            pages: aw_tools::filesystem::schema::PageLimits::default(),
            binary_default_window: aw_tools::filesystem::direct::Limits::default()
                .binary_default_window,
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
        self.grep_work = set.grep_limits().constrained_by(self.grep_work);
        self.schema.grep_context_max = self.schema.grep_context_max.min(self.grep_work.context_max);
        self.schema = set.schema_caps().constrained_by(self.schema);
        self.grep_work.context_max = self.schema.grep_context_max;
        self.pages = set.page_limits().constrained_by(self.pages);
        self.job_profile = set.jobs_profile().constrained_by(self.job_profile);
        self
    }

    fn effective_job_profile(&self) -> aw_tools::toolset::JobProfile {
        let mut profile = self.job_profile;
        profile.list_page_max = profile
            .list_page_max
            .min(self.jobs.max_exposed_jobs)
            .min(aw_tools::filesystem::job_manager::MAX_JOB_LIST_PAGE);
        profile
    }

    // The same semantic ceiling drives admission, retained Graph output and direct paging.
    fn native_result_bytes(&self, tool: FsTool) -> usize {
        match tool {
            FsTool::Grep => self.result_bytes.min(self.grep_work.output_bytes),
            _ => self.result_bytes,
        }
    }

    pub(crate) fn validate_job_runtime_capacity(
        self,
        graph_width: usize,
        max_graph_nodes: usize,
        native_tools: &[FsTool],
        agent_nodes: bool,
        shell: Option<&shell::NativeShell>,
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
        let result_reservation = if agent_nodes {
            self.result_bytes
        } else {
            native_tools
                .iter()
                .map(|&tool| self.native_result_bytes(tool))
                .max()
                .unwrap_or(0)
        };
        let mut minimum_spool = (result_reservation as u64)
            .checked_mul(max_graph_nodes as u64)
            .ok_or_else(|| Error::Config("Job Graph spool reservation overflow".into()))?;
        if let Some(shell) = shell {
            // Reviewed Bash can produce a single Process, never a Graph node.
            let nodes = if shell.graph_eligible() {
                max_graph_nodes
            } else {
                1
            };
            let shell_spool = (job_host::SHELL_RESULT_BYTES as u64)
                .checked_add(2 * self.shell_stream_bytes as u64)
                .and_then(|bytes| bytes.checked_mul(nodes as u64))
                .ok_or_else(|| Error::Config("ShellNode spool reservation overflow".into()))?;
            minimum_spool = minimum_spool.max(shell_spool);
        }
        if self.jobs.max_spool_bytes < minimum_spool {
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

    fn validate_for_core_tools(self, tools: &[FsTool], shell: bool, jobs: bool) -> Result<Self> {
        let defaults = Self::default();
        let request_limits = self.request_limits();
        for tool in tools {
            request_limits
                .validate_for(*tool)
                .map_err(|error| Error::Config(error.to_string()))?;
            self.pages
                .validate_for(*tool)
                .map_err(|reason| Error::Config(reason.into()))?;
            let widened = match tool {
                FsTool::Ls => self.pages.ls.max > defaults.pages.ls.max,
                FsTool::Find => self.pages.find.max > defaults.pages.find.max,
                FsTool::Grep => self.pages.grep.max > defaults.pages.grep.max,
                FsTool::Read => {
                    self.schema.read_line_limit > defaults.schema.read_line_limit
                        || self.pages.read_lines > defaults.pages.read_lines
                }
                FsTool::Write => self.schema.text_write_bytes > defaults.schema.text_write_bytes,
                FsTool::Patch => self.schema.patch_bytes > defaults.schema.patch_bytes,
                FsTool::Bread => {
                    !(1..=defaults.binary_default_window).contains(&self.binary_default_window)
                        || self.schema.binary_read_bytes > defaults.schema.binary_read_bytes
                        || self.schema.binary_encoded_read_bytes
                            > defaults.schema.binary_encoded_read_bytes
                        || self.schema.typed_media
                }
                FsTool::Bwrite => self.schema.binary_data_bytes > defaults.schema.binary_data_bytes,
                FsTool::Bedit => {
                    self.schema.binary_data_bytes > defaults.schema.binary_data_bytes
                        || self.schema.binary_edit_ranges > defaults.schema.binary_edit_ranges
                }
                FsTool::Edit | FsTool::Copy | FsTool::Move | FsTool::Remove => false,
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
        if tools.contains(&FsTool::Edit)
            && !(1..=defaults.edit_text_bytes).contains(&self.edit_text_bytes)
        {
            return Err(Error::Config(
                "enabled edit text limit must stay within AW built-in bounds".into(),
            ));
        }
        if tools
            .iter()
            .any(|tool| matches!(tool, FsTool::Bwrite | FsTool::Bedit))
            && !(1..=defaults.binary_decoded_bytes).contains(&self.binary_decoded_bytes)
        {
            return Err(Error::Config(
                "enabled decoded binary limit must stay within AW built-in bounds".into(),
            ));
        }
        if tools.contains(&FsTool::Grep) {
            if self.grep_work.output_bytes < MIN_LOCAL_RESULT_BYTES {
                return Err(Error::Config(format!(
                    "grep output ceiling must be at least {MIN_LOCAL_RESULT_BYTES} bytes"
                )));
            }
            if !self.grep_work.has_work_budget()
                || self.grep_work.context_max != self.schema.grep_context_max
                || self.grep_work.scan_bytes > defaults.grep_work.scan_bytes
                || self.grep_work.scan_files > defaults.grep_work.scan_files
                || self.grep_work.candidates > defaults.grep_work.candidates
                || self.grep_work.text_file_bytes > defaults.grep_work.text_file_bytes
                || self.grep_work.duration > defaults.grep_work.duration
                || self.grep_work.output_bytes > defaults.grep_work.output_bytes
            {
                return Err(Error::Config(
                    "grep host limits must be positive and within shared defaults".into(),
                ));
            }
        }
        if jobs {
            self.job_profile
                .validate()
                .map_err(|error| Error::Config(error.to_string()))?;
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
            let tool = FsTool::from_name(name).ok_or_else(|| {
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
        self.validate_for_core_tools(&FsTool::ALL, true, false)
    }

    /// Validate the complete built-in local surface including Jobs.
    pub fn validate(self) -> Result<Self> {
        self.validate_for_core_tools(&FsTool::ALL, true, true)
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

    // An adapter can tighten but never widen the embedding host's policy.
    fn constrain(self, policy: &mut ToolPolicy) -> Self {
        policy.max_parallel_reads = policy
            .max_parallel_reads
            .min(self.parallelism.max_parallel_reads);
        policy.allow_parallel_bash &= self.parallelism.allow_parallel_shell;
        policy.max_parallel_bash = policy
            .max_parallel_bash
            .min(self.parallelism.max_parallel_shell);
        Self {
            parallelism: policy.parallelism(),
            ..self
        }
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
    /// Host-injected jobs_* router. Use AgentJobRouterSlot::finite_only for
    /// Store-backed local custody without Agent/Turn routing. Not a grant.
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

#[derive(Clone, Copy)]
struct ConfiguredCatalog<'a> {
    set: &'a aw_tools::toolset::Toolset,
    limits: &'a LocalToolLimits,
}

impl ConfiguredCatalog<'_> {
    fn apply(self, operation: aw_tools::OperationId, spec: &mut ToolSpec) -> Result<()> {
        // ToolSpec has no title. The overlay already handles absent overrides.
        self.set
            .override_descriptions_with_limits(
                operation,
                &mut String::new(),
                &mut spec.description,
                &mut spec.parameters,
                self.limits.schema,
                self.limits.effective_job_profile(),
            )
            .map_err(|err| Error::Config(err.to_string()))
    }
}

fn routed_tool(
    tool: Arc<dyn Tool>,
    router: &Arc<operation_router::OperationRouterSlot>,
    catalog: Option<ConfiguredCatalog<'_>>,
) -> Result<operation_router::RoutedTool> {
    let mut routed = operation_router::RoutedTool::new(tool, router.clone())?;
    if let Some(catalog) = catalog {
        routed.apply_catalog(catalog)?;
    }
    Ok(routed)
}

struct OfferContext<'a, 'b> {
    all: bool,
    remaining: BTreeSet<&'b str>,
    policy: &'a mut ToolPolicy,
    actor: &'a PrincipalId,
    router: &'a Arc<operation_router::OperationRouterSlot>,
    catalog: Option<ConfiguredCatalog<'a>>,
}
impl OfferContext<'_, '_> {
    fn permit(&mut self, name: &str, effect: &ToolEffect, required: bool) -> Result<bool> {
        let selected = self.remaining.remove(name);
        if !self.all && !selected && !required {
            return Ok(false);
        }
        self.policy.permit_host(self.actor.clone(), name, effect)?;
        Ok(true)
    }
}

fn offer_shared(
    builder: AgentBuilder,
    tool: Arc<dyn Tool>,
    context: &mut OfferContext<'_, '_>,
) -> Result<AgentBuilder> {
    let routed = routed_tool(tool, context.router, context.catalog)?;
    let spec = routed.declaration();
    if context.permit(&spec.name, &spec.effect, false)? {
        Ok(builder.tool(routed))
    } else {
        Ok(builder)
    }
}

fn offer_reviewed(
    builder: AgentBuilder,
    tool: approval::Reviewed,
    root: &Path,
    context: &mut OfferContext<'_, '_>,
) -> Result<AgentBuilder> {
    let reviewed =
        approval::ReviewedTool::new(tool, root, context.router.clone(), context.catalog)?;
    let spec = reviewed.declaration();
    if context.permit(&spec.name, &spec.effect, false)? {
        Ok(builder.tool(reviewed))
    } else {
        Ok(builder)
    }
}

fn offer_jobs(
    mut builder: AgentBuilder,
    runtime: &Arc<job_runtime::JobRuntime>,
    required: bool,
    context: &mut OfferContext<'_, '_>,
) -> Result<AgentBuilder> {
    for kind in jobs_tools::CONTROLS {
        let (operation, _) = jobs_tools::metadata(kind);
        if !context.permit(
            operation.model_name(),
            &agent_effect(operation.effect()),
            required,
        )? {
            continue;
        }
        let tool = jobs_tools::JobsTool::new(runtime.clone(), kind);
        let version = tool.version()?;
        let tool = routed_tool(Arc::new(tool), context.router, context.catalog)?;
        builder = builder.versioned_tool(Arc::new(tool), version);
    }
    Ok(builder)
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
    Ok(configure_inner(builder, actor, options, Some(toolset), configured_shell)?.builder)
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
    use aw_tools::OperationId;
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
    let effective = if process_selected || graph_selected {
        // Complete source custody is exclusive, including reads.
        LocalToolConcurrency {
            graph_width: 1,
            parallelism: aw_agent_core::ToolParallelism {
                max_parallel_reads: 1,
                allow_parallel_shell: false,
                max_parallel_shell: 1,
            },
        }
    } else {
        concurrency
    }
    .constrain(&mut policy);
    builder = builder.tool_policy_lifecycle(Arc::new(ParallelismCeiling {
        ceiling: effective.parallelism,
    }));
    if let Some(native) = native {
        for &tool in &native_tools {
            let fixed = operation_router::RoutedTool::fixed(
                Arc::new(native_filesystem::FilesystemTool::routed(tool, limits)),
                native.clone(),
            )?;
            if (process_selected || graph_selected)
                && fixed.claim_route() != Some(aw_agent_core::tool::ToolClaimRoute::NativeSourceV1)
            {
                return Err(Error::Denied(
                    "mixed source tools require exact fixed native claim gate",
                ));
            }
            let spec = fixed.declaration();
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
        "Bash not found for full mode; set --tools-bash or AW_BASH to an absolute executable",
        "--tools-bash / AW_BASH must name an absolute executable file",
    );
    #[cfg(windows)]
    let (missing, invalid) = (
        "full mode needs an absolute --tools-powershell executable",
        "powershell executable must be absolute",
    );
    let executable = options
        .bash
        .as_ref()
        .ok_or_else(|| Error::Config(missing.into()))?;
    if aw_platform::local_program(Some(executable), &[]).is_none() {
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
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let all = selected.is_empty();
    #[cfg(unix)]
    let shell_requested = selected.contains("bash");
    #[cfg(windows)]
    let shell_requested = selected.contains("pwsh") || selected.contains("powershell");
    let shell_enabled = (all || shell_requested)
        && options
            .mode
            .access()
            .permits(aw_tools::filesystem::access::Action::Shell);
    let mut active_tools = FsTool::ALL
        .into_iter()
        .filter(|tool| catalog.is_none_or(|catalog| catalog.tools().contains(tool)))
        .filter(|tool| options.mode.access().permits(tool.action()))
        .filter(|tool| all || selected.contains(tool.name()))
        .collect::<Vec<_>>();
    // Direct limits precede root preparation. JobRuntime validates the Job
    // profile and capacity for the actual nodes once the root is known.
    let limits = catalog
        .map_or(options.limits, |set| options.limits.with_toolset(set))
        .validate_for_core_tools(&active_tools, shell_enabled, false)?;
    let catalog = catalog.map(|set| ConfiguredCatalog {
        set,
        limits: &limits,
    });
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
    let effective_concurrency = concurrency.constrain(&mut policy);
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
    if !durable_remove {
        active_tools.retain(|tool| *tool != FsTool::Remove);
    }
    let batch_requested = selected.contains("batch");
    let graph_native_tools = active_tools
        .iter()
        .copied()
        .filter(|tool| tool.graph_eligible())
        .filter(|tool| *tool != FsTool::Write || !options.require_write_approval)
        .collect::<Vec<_>>();
    let batch_enabled = (all || batch_requested)
        && (!graph_native_tools.is_empty()
            || (shell_enabled && !options.require_bash_approval)
            || options.allow_agent_graph);
    if batch_requested && !batch_enabled {
        return Err(Error::Denied(
            "batch requires a selected node that can execute without individual approval",
        ));
    }
    let has_constructor = batch_enabled || shell_enabled;
    let needs_runtime = has_constructor || options.durable_jobs;
    if !needs_runtime && selected.iter().any(|name| JOB_CONTROL_NAMES.contains(name)) {
        return Err(Error::Denied(
            "selected finite Job controls require batch/shell",
        ));
    }
    let ask_user = selected.contains(question::ASK_USER);
    let mut offered = OfferContext {
        all,
        remaining: selected,
        policy: &mut policy,
        actor: &actor,
        router: &options.operation_router,
        catalog,
    };
    if ask_user && offered.permit(question::ASK_USER, &ToolEffect::Control, false)? {
        builder = builder.tool(question::AskUser);
    }
    if options.events.is_installed()? {
        for kind in events::EventToolKind::ALL {
            if offered.permit(kind.name(), &ToolEffect::Control, false)? {
                builder = builder.tool(events::EventTool::new(options.events.clone(), kind));
            }
        }
    }

    let job_runtime = if needs_runtime {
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
                max_graph_nodes: if batch_enabled {
                    aw_tools::filesystem::batch::MAX_OPS
                } else {
                    1
                },
            },
            graph_native_tools,
        )?;
        builder = builder
            .scope_lifecycle(runtime.clone())
            .tool_policy_lifecycle(runtime.clone());
        builder = offer_jobs(builder, &runtime, has_constructor, &mut offered)?;
        Some(runtime)
    } else {
        None
    };
    if let Some(root) = &root {
        let authority = builder.tool_binding_authority();
        let ambient = native_filesystem::ambient::AmbientRoot::new(
            root.clone(),
            Some(root_path.clone()),
            options.agent_jobs.clone(),
        );
        for core in active_tools {
            let tool = Arc::new(native_filesystem::FilesystemTool::local(
                ambient.clone().for_tool(&authority, core),
                core,
                limits,
            ));
            builder = if options.require_write_approval && core == FsTool::Write {
                offer_reviewed(
                    builder,
                    approval::Reviewed::Write(tool),
                    &root_path,
                    &mut offered,
                )?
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
            offer_reviewed(
                builder,
                approval::Reviewed::Bash(direct, shell),
                &root_path,
                &mut offered,
            )?
        } else {
            offer_shared(builder, direct, &mut offered)?
        };
    }
    // Seal the Batch schema only after attaching every prepared interpreter.
    if let Some(runtime) = job_runtime.as_ref().filter(|_| batch_enabled) {
        builder = offer_shared(
            builder,
            Arc::new(job_tools::Batch::new(runtime.clone())),
            &mut offered,
        )?;
    }
    if !offered.remaining.is_empty() {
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
