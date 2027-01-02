#[cfg(all(feature = "client", target_os = "linux"))]
mod attach;
#[cfg(feature = "net")]
mod awnet;
#[cfg(target_os = "linux")]
mod bash_sandbox;
#[cfg(feature = "workspace")]
mod checkpoint_capture;
#[cfg(feature = "workspace")]
mod checkpoint_restore;
#[cfg(feature = "workspace")]
mod checkpoint_retention;
#[cfg(all(feature = "device", target_os = "linux"))]
mod device;
#[cfg(feature = "workspace")]
mod git_maintenance;
#[cfg(feature = "workspace")]
mod native_source_recovery;
#[cfg(feature = "workspace")]
mod native_source_root;
mod private_approval;
mod queued_prompt;
#[cfg(target_os = "linux")]
mod quarantine;
mod resource_cli_args;
mod resources_cli;
#[cfg(feature = "routing")]
mod routing_runtime;
#[cfg(feature = "workspace")]
mod sandbox_create;
#[cfg(feature = "workspace")]
mod sandbox_derive;
#[cfg(feature = "workspace")]
mod sandbox_retention;
#[cfg(feature = "workspace")]
mod sandbox_source_attach;
#[cfg(feature = "workspace")]
mod sandbox_source_rpc;
mod skill_package;
#[cfg(feature = "workspace")]
mod source_construction_rpc;
mod source_metadata;
#[cfg(feature = "workspace")]
mod source_retention_rpc;
#[cfg(all(feature = "team", target_os = "linux"))]
mod team;
mod view_projection;
#[cfg(all(feature = "web", target_os = "linux"))]
mod web_service;
// Opt-in host-only Actor/child services. 9C gates authenticated stdio
// owner operations behind an explicit exact durable Session selection.
#[allow(dead_code)]
mod child_actors;
mod subagents;
mod tui;
#[cfg(feature = "workspace")]
mod workspace;
#[cfg(feature = "jsonl")]
use aw::sessions::JsonlPersistentSession;
use aw::{
    config::{self, Profile, ProviderKind, Settings},
    context::ExecutionContext,
    conversation::Outcome,
    sessions::{self, PersistentSession},
    terminal::{self, Input},
    Agent, AgentEvent, Error, Result,
};
use aw_store::{SessionInfo, SessionStore};
use aw_store_api::SessionBackend;
use clap::{Parser, Subcommand};
use std::{
    collections::BTreeMap,
    io::{self, IsTerminal},
    net::SocketAddr,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
    time::Duration,
};

#[derive(Parser, Debug)]
#[command(
    name = "aw",
    version,
    styles = cli_styles(),
    about = "One agentic workspace binary: chat by default, durable resources and local/remote roles on demand.",
    long_about = None,
    args_conflicts_with_subcommands = true,
    subcommand_precedence_over_arg = true,
    after_help = HELP_FOOTER
)]
struct Cli {
    #[command(flatten)]
    run: RootRunCliArgs,
    #[command(subcommand)]
    command: Option<TopCommand>,
}

#[derive(Subcommand, Debug)]
#[allow(clippy::large_enum_variant)] // Top-level typed Clap variants deliberately own their complete argument groups.
enum TopCommand {
    /// Inspect the exact compiled flag names and categories.
    Cli {
        #[command(subcommand)]
        action: cli_taxonomy::Action,
    },
    /// Typed headless Agent RPC. Provider/tool/Session selections use normal CLI groups.
    Rpc {
        #[command(flatten)]
        args: RpcCommandCliArgs,
    },
    /// Open the native Workspace, or manage durable Workspaces with a subcommand.
    #[command(alias = "w")]
    Workspace {
        #[command(subcommand)]
        command: Option<resources_cli::WorkspaceCommand>,
    },
    /// Browse or refresh the shared provider/model catalog and user-supplied pricing.
    Model {
        #[command(subcommand)]
        command: model_cli::Action,
    },
    /// Inspect selected MCP servers or explicitly serve the local harness.
    Mcp {
        #[command(flatten)]
        options: aw_mcp::Options,
        #[command(subcommand)]
        action: Option<mcp_cli::Action>,
        #[arg(long)]
        json: bool,
    },
    /// Inspect explicitly selected process-extension descriptors and inert templates.
    Extension {
        #[command(flatten)]
        options: aw_extensions::Options,
        #[command(subcommand)]
        action: Option<aw_extensions::Action>,
        #[arg(long)]
        json: bool,
    },
    /// Manage the persistent local skill registry. Installed skills are never auto-activated.
    Skill {
        #[command(subcommand)]
        command: resources_cli::SkillCommand,
    },
    /// Inspect a quarantined composite offline as the original owner. Never activate or replay.
    #[cfg(target_os = "linux")]
    QuarantineInspect(quarantine::Inspect),
    /// Offline capture of independently approved Git sources, or inspect an interrupted capture.
    #[cfg(feature = "workspace")]
    CheckpointCapture {
        #[command(flatten)]
        args: checkpoint_capture::Args,
    },
    /// Restore captured Git sources, or inspect an interrupted empty-baseline task restore.
    #[cfg(feature = "workspace")]
    CheckpointRestore {
        #[command(flatten)]
        args: checkpoint_restore::Args,
    },
    /// Check live Git checkpoint retention under a captured-restore approval.
    /// Never prepare a restore, change refs or repair missing material.
    #[cfg(feature = "workspace")]
    CheckpointVerify {
        /// Existing private Store directory.
        #[arg(long = "state-dir")]
        state_dir: PathBuf,
        /// Existing private captured-restore approval for the exact layout.
        approval: PathBuf,
        /// Exact live checkpoint ID.
        checkpoint: String,
        /// Explicit destination Project if selected by the approval.
        #[arg(long = "agent-project")]
        project: Option<String>,
    },
    /// Offline Git retention reconciliation for one retired checkpoint.
    #[cfg(feature = "workspace")]
    CheckpointRetention {
        /// Existing private host approval file; the operator must independently
        /// exclude all external Git writers, aliases and other retention users.
        approval: PathBuf,
    },
    /// Create a fresh Git Sandbox from independently approved retained versions.
    #[cfg(feature = "workspace")]
    SandboxCreate {
        #[command(flatten)]
        args: sandbox_create::Args,
    },
    /// Derive an isolated Git Sandbox from an independently approved parent.
    #[cfg(feature = "workspace")]
    SandboxDerive {
        #[command(flatten)]
        args: sandbox_derive::Args,
    },
    /// Attach an exact retained Git version to an unused or isolated held-Agent Sandbox.
    #[cfg(feature = "workspace")]
    SandboxSourceAttach {
        #[command(flatten)]
        args: sandbox_source_attach::Args,
    },
    /// Replace an exact managed source in an unused or isolated held-Agent Sandbox.
    #[cfg(feature = "workspace")]
    SandboxSourceReplace {
        #[command(flatten)]
        args: sandbox_source_attach::ReplaceArgs,
    },
    /// Release one managed Git source (a bound empty Sandbox remains source-only).
    #[cfg(feature = "workspace")]
    SandboxSourceRelease {
        #[command(flatten)]
        args: sandbox_retention::ReleaseArgs,
    },
    /// Offline reconciliation of exact managed Git sources in a closed Sandbox.
    #[cfg(feature = "workspace")]
    SandboxRetention {
        /// Private host approval. Requires an already-closed Sandbox and
        /// independent exclusion of all other layout and Git backing users.
        approval: PathBuf,
    },
    /// Offline recovery of one exact native source effect (tool or Graph node), never replay.
    #[cfg(feature = "workspace")]
    NativeSourceRecover {
        /// Private approval in the original artifact state directory. The
        /// operator must independently exclude all surviving/external
        /// writers and preserve the original namespace and layout.
        approval: PathBuf,
    },
    /// Release one source Process effect from recorded quiescence only.
    /// Never inspect or launch workers, or reconcile the Run.
    #[cfg(feature = "workspace")]
    SourceProcessRelease(native_source_recovery::ProcessRelease),
    /// Offline release of one abandoned finite Process layout claim. Never reruns a Job.
    #[cfg(feature = "workspace")]
    ProcessLayoutRelease(native_source_recovery::LayoutRelease),
    /// Reconcile a native Turn after each direct tool and native Graph node
    /// is released or proven not started. Excludes Process routes.
    #[cfg(feature = "workspace")]
    NativeTurnReconcile(native_source_recovery::Turn),
    /// Reconcile a source Turn, including fixed foreground Processes and Graphs.
    /// Requires original releases or proven no-start. Never inspect or launch workers.
    #[cfg(feature = "workspace")]
    SourceTurnReconcile(native_source_recovery::Turn),
    /// Discover active user and group metadata without member rosters.
    Principal {
        #[command(subcommand)]
        command: resources_cli::PrincipalCommand,
    },
    /// Inspect or manage groups as group owner or Domain admin.
    Group {
        #[command(subcommand)]
        command: resources_cli::GroupCommand,
    },
    /// Discover active Project namespaces in the local store.
    Project {
        #[command(subcommand)]
        command: resources_cli::ProjectCommand,
    },
    /// Navigate saved histories, recover branches or manage JSONL files.
    Session {
        #[command(subcommand)]
        command: resources_cli::SessionCommand,
    },
    /// Inspect and clean bounded subagent child Sessions/worktrees.
    Subagent {
        #[command(subcommand)]
        command: resources_cli::SubagentCommand,
    },
    /// Manage Domain ownership, authority, federation and sync.
    Domain {
        #[command(subcommand)]
        command: resources_cli::DomainCommand,
    },
    /// Manage local and remote Machines.
    Machine {
        #[command(subcommand)]
        command: resources_cli::MachineCommand,
    },
    /// Manage Fleets and pinned fan-out operations.
    Fleet {
        #[command(subcommand)]
        command: resources_cli::FleetCommand,
    },
    /// Manage stable user/device identity and continuity trust.
    Identity {
        #[command(subcommand)]
        command: resources_cli::IdentityCommand,
    },
    /// Explicit context projection, generation and attachment.
    Context {
        #[command(subcommand)]
        command: resources_cli::ContextCommand,
    },
    /// Native rotating authentication sessions.
    Auth {
        #[command(subcommand)]
        command: resources_cli::AuthCommand,
    },
    /// Shared provider accounts, secrets and grants.
    ProviderAccount {
        #[command(subcommand)]
        command: resources_cli::ProviderAccountCommand,
    },
    /// Immutable bounded pipelines and manual pipeline runs.
    #[cfg(feature = "pipelines")]
    Pipeline {
        #[command(subcommand)]
        command: resources_cli::PipelineCommand,
    },
    /// Governed interval schedules over existing immutable pipeline task bindings.
    #[cfg(feature = "pipelines")]
    Schedule {
        #[command(subcommand)]
        command: resources_cli::ScheduleCommand,
    },
    /// Inspect historical team templates.
    #[cfg(feature = "pipelines")]
    TeamTemplate {
        #[command(subcommand)]
        command: resources_cli::TeamTemplateCommand,
    },
    /// Inspect historical review operations.
    #[cfg(all(feature = "pipelines", feature = "routing"))]
    Review {
        #[command(subcommand)]
        command: resources_cli::ReviewCommand,
    },
    /// Bounded main-target routing strategies, bindings and affinity.
    #[cfg(feature = "routing")]
    Route {
        #[command(subcommand)]
        command: resources_cli::RouteCommand,
    },
    /// OIDC provider configuration.
    OidcProvider {
        #[command(subcommand)]
        command: resources_cli::OidcProviderCommand,
    },
    /// Verified OIDC login/link operations.
    Oidc {
        #[command(subcommand)]
        command: resources_cli::OidcCommand,
    },
    /// OAuth connector token custody.
    OauthConnector {
        #[command(subcommand)]
        command: resources_cli::OAuthConnectorCommand,
    },
    /// Pairing, routes, MachineLink and remote operations.
    Net {
        #[command(subcommand)]
        command: resources_cli::NetCommand,
    },
    /// Attach to an explicitly started same-UID local aw owner.
    #[cfg(all(feature = "client", target_os = "linux"))]
    Attach {
        #[command(flatten)]
        args: attach::Args,
    },
    /// Invite-only team conversations and serving.
    #[cfg(all(feature = "team", target_os = "linux"))]
    Team {
        #[command(subcommand)]
        command: team::Command,
    },
    /// Local personal inference bridge and grants.
    #[cfg(all(feature = "device", target_os = "linux"))]
    Device {
        #[command(subcommand)]
        command: device::Command,
    },
    /// Run the long-lived local owner, or inspect and edit Agents offline.
    #[command(alias = "serve", args_conflicts_with_subcommands = true)]
    Agent {
        #[command(flatten)]
        args: AgentCliArgs,
        #[command(subcommand)]
        command: Option<resources_cli::AgentCommand>,
    },
    /// Open the browser Workspace (loopback by default).
    #[command(args_conflicts_with_subcommands = true)]
    Web {
        #[command(flatten)]
        args: WebCommandCliArgs,
    },
}

#[derive(clap::Args, Clone, Debug)]
#[command(next_help_heading = "Provider & model")]
pub(crate) struct ProviderCliArgs {
    /// Optional explicit project trust/admission, named prompts and themes.
    #[command(flatten)]
    resources: resource_cli_args::ResourcesArgs,
    /// Saved execution profile.
    #[arg(short = 'p', long, env = "AW_PROFILE")]
    profile: Option<String>,
    /// Model override for this run/owner.
    #[arg(short = 'm', long, env = "AW_MODEL")]
    model: Option<String>,
    /// Provider endpoint override.
    #[arg(long, env = "AW_BASE_URL")]
    base_url: Option<String>,
    /// Provider protocol kind.
    #[arg(long)]
    provider: Option<ProviderKind>,
    /// Environment variable NAME containing the provider secret.
    #[arg(long)]
    api_key_env: Option<String>,
    /// Permit an explicitly selected non-TLS HTTP provider endpoint.
    #[arg(long)]
    allow_insecure_http: bool,
    /// Explicit aw configuration file.
    #[arg(long)]
    config: Option<PathBuf>,
    /// Additional profile exposed by a web/team owner when explicitly allowed.
    #[arg(long = "shared-profile")]
    shared_profiles: Vec<String>,
    /// System prompt override.
    #[arg(long)]
    system: Option<String>,
    #[arg(long = "instructions")]
    instructions: Vec<PathBuf>,
    /// Explicit named UTF-8 instruction skill: NAME=PATH. Repeatable; never auto-discovered.
    #[arg(long = "skill", value_name = "NAME[=PATH]")]
    skills: Vec<skills::SkillSpec>,
    /// Override this Session's typed model policy without changing the saved provider.
    #[arg(long = "model-policy", value_name = "JSON", help_heading = "Provider & model")]
    model_policy: Option<String>,
    /// Provider output-token limit override.
    #[arg(long)]
    max_tokens: Option<u32>,
    /// Extra attempts ONLY when trusted adapter says no bytes sent.
    #[arg(long = "provider-pre-dispatch-retries", value_parser=clap::value_parser!(u8).range(0..=2), help_heading = "Provider & attempts")]
    pre_dispatch_retries: Option<u8>,
    /// Overall provider request timeout in seconds.
    #[arg(long,default_value_t=600,value_parser=clap::value_parser!(u64).range(1..=86400))]
    timeout: u64,
    /// Provider streaming idle timeout in seconds.
    #[arg(long,default_value_t=120,value_parser=clap::value_parser!(u64).range(1..=86400))]
    idle_timeout: u64,
    /// List configured profiles and exit without inference.
    #[arg(long)]
    list_profiles: bool,
}
impl Default for ProviderCliArgs {
    fn default() -> Self {
        Self {
            resources: resource_cli_args::ResourcesArgs::default(),
            profile: None,
            model: None,
            base_url: None,
            provider: None,
            api_key_env: None,
            allow_insecure_http: false,
            pre_dispatch_retries: None,
            config: None,
            shared_profiles: Vec::new(),
            system: None,
            instructions: Vec::new(),
            skills: Vec::new(),
            model_policy: None,
            max_tokens: None,
            timeout: 600,
            idle_timeout: 120,
            list_profiles: false,
        }
    }
}

#[derive(clap::Args, Clone, Debug, Default)]
#[command(next_help_heading = "Tools & execution")]
pub(crate) struct LocalToolSelection {
    /// Tool grant mode: off, read-only, rw, full. History never restores grants.

    #[arg(long = "tools-mode", default_value = "off")]
    tools: aw::ToolMode,
    /// Exact local tools, including ask_user for inline questions and opt-in
    /// durable model tools such as harness, operations_get, and events_read.

    #[arg(long = "tools-allow", value_delimiter = ',')]
    tool_allow: Vec<String>,
    /// Allow the current Agent to write to interactive shell Jobs it owns.
    #[arg(long = "tools-process-input")]
    process_input: bool,
    /// Explicit local filesystem/tool root.

    #[arg(long = "tools-root")]
    tool_root: Option<PathBuf>,
    /// Explicit trusted shell executable when shell access is granted.

    #[cfg_attr(unix, arg(long = "tools-bash", env = "AW_BASH"))]
    #[cfg_attr(windows, arg(long = "tools-powershell", env = "AW_POWERSHELL"))]
    bash: Option<PathBuf>,
}

#[derive(clap::Args, Clone, Debug, Default)]
#[command(next_help_heading = "Tools & execution")]
pub(crate) struct ToolCliArgs {
    #[command(flatten)]
    local: LocalToolSelection,
    /// MCP opt-in is independent of built-in file/shell tool mode.
    #[command(flatten)]
    mcp: aw_mcp::Options,
    /// Explicit opted-in external tools/hooks, separate from built-in tool mode.
    #[command(flatten)]
    extensions: aw_extensions::Options,
    /// Model chooses concurrency using parallel=true (default); off forces serial.
    #[arg(long = "tools-parallel", default_value = "model", value_parser = ["model", "off"])]
    tools_parallel: String,
    /// Shared bounded resource ceiling, not a model scheduling instruction.
    #[arg(long = "tools-parallel-limit", default_value_t = 16, value_parser = clap::value_parser!(u32).range(1..=128))]
    tools_parallel_limit: u32,
    /// Optional stricter read cap; defaults to shared --tools-parallel-limit.

    #[arg(long = "tools-parallel-read-limit", value_parser = clap::value_parser!(u32).range(1..=128))]
    tools_parallel_read_limit: Option<u32>,
    /// Optional stricter Bash cap; defaults to shared --tools-parallel-limit.

    #[arg(long = "tools-parallel-bash-limit", value_parser = clap::value_parser!(u32).range(1..=128))]
    tools_parallel_bash_limit: Option<u32>,
    /// Permit the native agent tool to create bounded child Agents.
    /// This can incur additional provider usage.
    #[arg(long)]
    subagents: bool,
    /// Child Session placement (default: in-process). Repeat to let the model choose;
    /// the first value remains the default when placement is omitted.
    #[cfg(feature = "web")]
    #[arg(long, value_enum, requires = "subagents")]
    subagent_execution: Vec<SessionExecution>,
    /// Aggregate budget per child tree. Requires process-only placements.
    #[cfg(feature = "web")]
    #[arg(long, requires = "subagent_execution", value_name = "LIMITS")]
    subagent_resources: Option<aw_agent_core::Resources>,
    /// File tools for isolated child worktrees: off, read-only or rw. No shell.
    #[arg(long, default_value = "off")]
    subagent_tools: aw::ToolMode,
    /// Maximum child allocations created by one parent turn.
    #[arg(long, default_value_t = 32)]
    subagent_max_created: u32,
    /// Maximum concurrently running child Agents in one delegation root.
    #[arg(long, default_value_t = 4)]
    subagent_max_active: u32,
    /// Maximum child provider invocation attempts across one delegation root.
    #[arg(long, default_value_t = 64)]
    subagent_max_model_attempts: u32,
    /// Maximum recursive child depth. Default 1 preserves non-recursive Phase-43 behavior.
    #[arg(long, default_value_t = 1)]
    subagent_max_depth: u8,
    /// Root delegation deadline measured from the first child allocation.
    #[arg(long, default_value_t = 3600)]
    subagent_deadline_secs: u32,
    /// Optional immutable worker routing strategy used for every child in this root.
    #[arg(long)]
    subagent_route: Option<String>,
    /// Optional exact immutable child-routing strategy revision.
    #[arg(long)]
    subagent_route_revision: Option<String>,
}

impl ToolCliArgs {
    // Non-Clap entry points still need valid scheduler limits with tools off.
    fn serial(local: LocalToolSelection) -> Self {
        Self {
            local,
            tools_parallel: "off".into(),
            tools_parallel_limit: 1,
            ..Self::default()
        }
    }
}

#[derive(clap::Args, Debug)]
struct AgentStartupArgs {
    /// Select one existing local SQLite Agent by canonical ref. Never creates or resumes a default.
    #[arg(long, value_name = "AGENT_REF", conflicts_with_all = [
        "session", "resume", "branch", "workspace", "domain", "on_target", "title", "allow_context_transfer"
    ])]
    agent_ref: Option<aw_control::wire::AgentRef>,
}

#[derive(clap::Args, Clone, Debug)]
#[command(next_help_heading = "Sessions & target")]
pub(crate) struct TargetCliArgs {
    /// Durable Workspace selector for this run/owner.
    #[arg(short = 'w', long = "workspace")]
    workspace: Option<String>,
    /// Domain selector used for resource disambiguation.
    #[arg(long = "domain")]
    domain: Option<String>,
    /// Execution/view target such as a Machine/Fleet member.
    #[arg(long = "on")]
    on_target: Option<String>,
    /// Explicit permitted provider-account ID.
    #[arg(short = 'a', long = "account")]
    account: Option<String>,
    /// Working directory for a new run/session.
    #[arg(short = 'C', long = "directory")]
    directory: Option<PathBuf>,
    /// Explicit memory-only mode; never selected implicitly.
    #[arg(long)]
    no_state: bool,
    /// Private aw state directory.
    #[arg(long, env = "AW_STATE_DIR")]
    state_dir: Option<PathBuf>,
    /// Durable Session backend. SQLite provides the full feature set; JSONL is
    /// a lightweight single-owner transcript/journal backend.
    #[arg(long = "store-backend", value_enum, default_value_t = resources_cli::SessionStoreBackendArg::Sqlite)]
    store_backend: resources_cli::SessionStoreBackendArg,
    /// Resume an exact durable Session ID.
    #[arg(long, conflicts_with = "resume")]
    session: Option<String>,
    /// Resume the most recently updated accessible Session in this directory.
    #[arg(long)]
    resume: bool,
    /// Durable Session branch ID or name.
    #[arg(long, default_value = "main")]
    branch: String,
    /// Title for a newly created durable Session.
    #[arg(long)]
    title: Option<String>,
    /// Acknowledge disclosing saved context to changed provider custody/endpoint.
    #[arg(long)]
    allow_context_transfer: bool,
    /// Override this Session's provider default without running a summary.
    #[arg(long, value_parser = ["default","off","recent","summary","in-band"], help_heading = "Context & compaction")]
    context_compact_method: Option<String>,
    /// JSONL context policy: ask by default; auto needs known window and paid consent.
    #[arg(long="context-compact-mode",default_value="ask",value_parser=["off","ask","auto"],help_heading="Context & compaction")]
    context_compact_mode: String,
    /// Preserve this many complete most-recent active Turns on checkpoint.
    #[arg(long="context-keep-recent",default_value_t=16,value_parser=clap::value_parser!(u32).range(1..=64),help_heading="Context & compaction")]
    context_keep_recent: u32,
    /// Suggest or initiate compaction when this number of active Turns is reached.
    #[arg(long="context-trigger-turns",default_value_t=64,value_parser=clap::value_parser!(u32).range(2..=256),help_heading="Context & compaction")]
    context_trigger_turns: u32,
    /// Proven current model context window byte limit, absent by default.
    #[arg(long="context-known-window-bytes",value_parser=clap::value_parser!(u64).range(1024..=268435456),help_heading="Context & compaction")]
    context_known_window_bytes: Option<u64>,
    /// Permit a separately journaled paid automatic summary attempt.
    #[arg(long = "context-auto-spend", help_heading = "Context & compaction")]
    context_auto_spend: bool,
    /// Explicitly summarize and checkpoint current JSONL Session once, then exit.
    #[arg(long = "context-compact-now", help_heading = "Context & compaction")]
    context_compact_now: bool,
}
impl Default for TargetCliArgs {
    fn default() -> Self {
        Self {
            workspace: None,
            domain: None,
            on_target: None,
            account: None,
            directory: None,
            no_state: false,
            state_dir: None,
            store_backend: resources_cli::SessionStoreBackendArg::Sqlite,
            session: None,
            resume: false,
            branch: "main".into(),
            title: None,
            allow_context_transfer: false,
            context_compact_method: None,
            context_compact_mode: "ask".into(),
            context_keep_recent: 16,
            context_trigger_turns: 64,
            context_known_window_bytes: None,
            context_auto_spend: false,
            context_compact_now: false,
        }
    }
}

#[derive(clap::Args, Debug)]
pub(crate) struct OpenTargetCliArgs {
    /// Domain selector used for resource disambiguation.
    #[arg(long = "domain")]
    domain: Option<String>,
    /// Execution/view target such as a Machine/Fleet member.
    #[arg(long = "on")]
    on_target: Option<String>,
    /// Explicit permitted provider-account ID.
    #[arg(short = 'a', long = "account")]
    account: Option<String>,
    /// Working directory for a new run/session.
    #[arg(short = 'C', long = "directory")]
    directory: Option<PathBuf>,
    /// Explicit memory-only mode; never selected implicitly.
    #[arg(long)]
    no_state: bool,
    /// Private aw state directory.
    #[arg(long, env = "AW_STATE_DIR")]
    state_dir: Option<PathBuf>,
    /// Durable Session backend. SQLite provides the full feature set; JSONL is
    /// a lightweight single-owner transcript/journal backend.
    #[arg(long = "store-backend", value_enum, default_value_t = resources_cli::SessionStoreBackendArg::Sqlite)]
    store_backend: resources_cli::SessionStoreBackendArg,
    /// Durable Session branch ID or name.
    #[arg(long, default_value = "main")]
    branch: String,
    /// Title for a newly created durable Session.
    #[arg(long)]
    title: Option<String>,
    /// Acknowledge disclosing saved context to changed provider custody/endpoint.
    #[arg(long)]
    allow_context_transfer: bool,
}

#[derive(clap::Args, Debug)]
struct OwnerTargetCliArgs {
    /// Durable Workspace selector for this run/owner.
    #[arg(short = 'w', long = "workspace")]
    workspace: Option<String>,
    /// Domain selector used for resource disambiguation.
    #[arg(long = "domain")]
    domain: Option<String>,
    /// Execution/view target such as a Machine/Fleet member.
    #[arg(long = "on")]
    on_target: Option<String>,
    /// Explicit permitted provider-account ID.
    #[arg(short = 'a', long = "account")]
    account: Option<String>,
    /// Working directory for a new run/session.
    #[arg(short = 'C', long = "directory")]
    directory: Option<PathBuf>,
    /// Private aw state directory.
    #[arg(long, env = "AW_STATE_DIR")]
    state_dir: Option<PathBuf>,
    /// Durable Session backend. SQLite provides the full feature set; JSONL is
    /// a lightweight single-owner transcript/journal backend.
    #[arg(long = "store-backend", value_enum, default_value_t = resources_cli::SessionStoreBackendArg::Sqlite)]
    store_backend: resources_cli::SessionStoreBackendArg,
    /// Resume an exact durable Session ID.
    #[arg(long, conflicts_with = "resume")]
    session: Option<String>,
    /// Resume the most recently updated accessible Session in this directory.
    #[arg(long)]
    resume: bool,
    /// Durable Session branch ID or name.
    #[arg(long, default_value = "main")]
    branch: String,
    /// Title for a newly created durable Session.
    #[arg(long)]
    title: Option<String>,
    /// Acknowledge disclosing saved context to changed provider custody/endpoint.
    #[arg(long)]
    allow_context_transfer: bool,
}
impl OwnerTargetCliArgs {
    fn into_target(self) -> TargetCliArgs {
        TargetCliArgs {
            workspace: self.workspace,
            domain: self.domain,
            on_target: self.on_target,
            account: self.account,
            directory: self.directory,
            no_state: false,
            state_dir: self.state_dir,
            store_backend: self.store_backend,
            session: self.session,
            resume: self.resume,
            branch: self.branch,
            title: self.title,
            allow_context_transfer: self.allow_context_transfer,
            ..TargetCliArgs::default()
        }
    }
}

#[cfg(feature = "web")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum SessionExecution {
    InProcess,
    Process,
    SandboxedProcess,
}

#[cfg(feature = "web")]
#[derive(Clone, Debug, Default, clap::Args)]
pub(crate) struct SessionResources {
    /// Aggregate budget for each Session (Linux delegation required).
    #[arg(long, value_name = "LIMITS|NAME")]
    session_resources: Option<String>,
    /// Trusted named profile, e.g. small=memory-max=1GiB,cpu-quota=100%.
    #[arg(long, value_name = "NAME=LIMITS", requires = "session_resources")]
    resource_profile: Vec<String>,
}

#[cfg(feature = "web")]
impl SessionResources {
    fn resolve(&self) -> Result<Option<aw_agent_core::Resources>> {
        let Some(selected) = self.session_resources.as_deref() else {
            return Ok(None);
        };
        if self.resource_profile.len() > 64 {
            return Err(Error::Limit("too many resource profiles"));
        }
        let mut profiles = std::collections::BTreeMap::new();
        for entry in &self.resource_profile {
            let (name, limits) = entry
                .split_once('=')
                .ok_or(Error::Denied("expected NAME=LIMITS"))?;
            if name.is_empty()
                || name.len() > 64
                || !name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
                || profiles.insert(name, limits.parse()?).is_some()
            {
                return Err(Error::Denied("invalid or duplicate resource profile"));
            }
        }
        if selected.contains('=') {
            Ok(Some(selected.parse()?))
        } else {
            profiles
                .remove(selected)
                .map(Some)
                .ok_or(Error::Denied("unknown Session resource profile"))
        }
    }
}

#[cfg(feature = "web")]
impl SessionExecution {
    pub(crate) const SERVER_DEFAULT: Self = Self::Process;

    fn child(self) -> aw_host::execution::Child {
        use aw_host::execution::{Child, SandboxProfile, Worker};
        match self {
            Self::InProcess => Child::WithParent,
            Self::Process => Child::Own(Worker::process()),
            Self::SandboxedProcess => Child::Own(Worker::sandboxed(SandboxProfile::Compute)),
        }
    }

    #[cfg(test)]
    fn children(modes: &[Self]) -> Result<Option<Arc<subagents::ChildExecution>>> {
        Self::children_in(modes, None)
    }

    fn children_in(
        modes: &[Self],
        limits: Option<&aw_agent_core::Resources>,
    ) -> Result<Option<Arc<subagents::ChildExecution>>> {
        if let Some(limits) = limits {
            if modes.is_empty() || modes.contains(&Self::InProcess) {
                return Err(Error::Denied("child resources require process placements"));
            }
            aw_agent_core::ResourceDomain::new(limits.clone()).prepare()?;
        }
        use clap::ValueEnum;
        let default = match modes {
            [] | [Self::InProcess] => return Ok(None),
            [first, ..] => first,
        };
        let mut children = aw_host::execution::Children::new(default.child());
        if modes.len() > 1 {
            for mode in modes {
                let label = mode
                    .to_possible_value()
                    .ok_or(Error::Denied("unknown child placement"))?;
                children = children.offer(label.get_name(), mode.child())?;
            }
        }
        Ok(Some(Arc::new(subagents::ChildExecution::new(
            children, limits,
        )?)))
    }

    pub(crate) fn executor(
        self,
        resources: &SessionResources,
    ) -> Result<Option<Arc<dyn aw_agent_core::resident::SessionExecutor>>> {
        let limits = resources.resolve()?;
        let sandboxed = match self {
            Self::InProcess if limits.is_some() => {
                return Err(Error::Denied("Session resources require a process"))
            }
            Self::InProcess => return Ok(None),
            Self::Process => false,
            Self::SandboxedProcess => true,
        };
        let mut process =
            aw::session_process::SessionProcess::new(std::env::current_exe()?, sandboxed)?;
        if let Some(limits) = limits {
            aw_agent_core::ResourceDomain::new(limits.clone()).prepare()?;
            process = process.resources(limits)?;
        }
        Ok(Some(Arc::new(process)))
    }
}

const DEFAULT_WEB_PORT: u16 = 8787;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
enum WebModeArg {
    #[default]
    Auto,
    Local,
    Paired,
    Trusted,
}

impl WebModeArg {
    fn local_settings(self, listen: SocketAddr, shared_owner: bool) -> Result<bool> {
        match self {
            Self::Auto => Ok(!shared_owner && listen.ip().is_loopback()),
            Self::Local if shared_owner => Err(Error::Config(
                "aw agent --web-serve always requires pairing; use aw web for local Settings".into(),
            )),
            Self::Trusted if shared_owner => Err(Error::Config(
                "--web-mode trusted is available only on standalone aw web".into(),
            )),
            Self::Local | Self::Trusted => Ok(true),
            Self::Paired => Ok(false),
        }
    }
}

fn parse_web_listen(value: &str) -> std::result::Result<SocketAddr, &'static str> {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
    const USAGE: &str = "expected IP, IP:PORT, [IPv6]:PORT or :PORT (0 lets the OS choose)";
    if let Ok(address) = value.parse::<SocketAddr>() {
        return Ok(address);
    }
    let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
    let ip = if value.eq_ignore_ascii_case("localhost") {
        loopback
    } else if let Ok(ip) = value.parse::<IpAddr>() {
        ip
    } else if let Some(ip) = value.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        IpAddr::V6(ip.parse::<Ipv6Addr>().map_err(|_| USAGE)?)
    } else if let Some((host, port)) = value.split_once(':') {
        if (!host.is_empty() && !host.eq_ignore_ascii_case("localhost"))
            || !port.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(USAGE);
        }
        return Ok(SocketAddr::new(loopback, port.parse().map_err(|_| USAGE)?));
    } else {
        return Err(USAGE);
    };
    Ok(SocketAddr::new(ip, DEFAULT_WEB_PORT))
}

#[derive(clap::Args, Debug, Default)]
#[command(next_help_heading = "Web & sharing")]
pub(crate) struct WebCliArgs {
    /// Pin an operator-owned Linux Bash sandbox profile for this local Agent.
    #[cfg(target_os = "linux")]
    #[arg(
        long = "tools-bash-sandbox",
        value_name = "FILE",
        requires = "tool_root"
    )]
    bash_sandbox: Option<PathBuf>,
    /// Browser access: auto (default) uses local Settings on loopback and pairing elsewhere.
    /// Local gives anyone who can reach the listener owner access without pairing.
    /// Paired requires a code even on loopback. Trusted remembers up to four HTTPS owner browsers for 30 days each.
    #[arg(long, value_enum)]
    web_mode: Option<WebModeArg>,
    /// PEM certificate chain for --web-mode trusted.
    #[arg(long, value_name = "FILE")]
    web_tls_cert: Option<PathBuf>,
    /// Owner-only PEM private key file for --web-mode trusted.
    #[arg(long, value_name = "FILE")]
    web_tls_key: Option<PathBuf>,
    /// Trusted HTTPS via the local Tailscale CLI. Bind the node's Tailscale IP unless --web-listen is given.
    /// Calls tailscale cert; issuance publishes the node DNS name in public certificate logs.
    #[arg(long, conflicts_with_all = ["web_tls_cert", "web_tls_key"])]
    web_tailscale_cert: bool,
    /// Save standalone web launch defaults to config.toml instead of starting a listener.
    #[arg(long, conflicts_with = "web_reset_trust")]
    web_save_defaults: bool,
    /// Skip saved [web] defaults for this launch (other configuration still applies).
    #[arg(long)]
    web_ignore_defaults: bool,
    /// Revoke all remembered browsers and issue a fresh pairing code on this trusted start.
    #[arg(long)]
    web_reset_trust: bool,
    /// Bind IP[:PORT] (default 127.0.0.1:8787). :PORT uses loopback; port 0 lets the OS choose.
    /// Use 0.0.0.0 or [::] for all interfaces. Access is set by --web-mode.
    #[arg(long, value_parser = parse_web_listen, value_name = "ADDRESS")]
    listen: Option<SocketAddr>,
    /// Pin one HTTPS origin for trusted, or repeat for HTTP. Include auto to also allow the default local names and IP.
    /// Use http://HOST:0 for the bound port, or an explicit port for a forward.
    #[arg(long = "browser-origin", value_name = "auto|ORIGIN")]
    browser_origin: Vec<String>,
    /// Explicitly allow browser-originated model turns to use current tool grants.
    #[arg(long)]
    allow_web_tools: bool,
    /// Require browser approval for each native write tool call on this owner.
    #[arg(long)]
    web_approve_write: bool,
    /// Review each direct local Bash command before it can start.
    #[arg(long)]
    web_approve_bash: bool,
    /// Grant Files/Git over the selected local root. Use =false to disable.
    #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "true")]
    web_workspace: Option<bool>,
    /// Grant UNSANDBOXED browser terminals. Use =false to disable.
    #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "true")]
    allow_web_terminals: Option<bool>,
    #[arg(long = "web-site")]
    web_sites: Vec<String>,
    /// Owner-private JSON definition for one remote read-only Workspace target. Repeatable.
    #[cfg(all(feature = "net", feature = "surfaces"))]
    #[arg(long = "web-remote-target", value_name = "OWNER_PRIVATE_JSON")]
    web_remote_targets: Vec<PathBuf>,
}

#[derive(clap::Args, Debug)]
#[command(next_help_heading = "Owner & network")]
pub(crate) struct OwnerCliArgs {
    #[arg(long)]
    socket: Option<PathBuf>,
    /// Allow same-user clients to attach to this Agent's Control socket.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long = "server-control")]
    server_control: bool,
    /// Select socket writes from agents.create, agents.send, harnesses.prepare, harnesses.activate, jobs.ack, jobs.send, jobs.cancel and events.subscribe, or none. Defaults to jobs.ack.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(
        long = "server-control-writes",
        value_name = "METHODS",
        requires = "server_control"
    )]
    server_control_writes: Option<aw_client::local::LocalWriteSelection>,
    /// Grant the selected --mcp-allow tools to the private child created under this key.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(
        long = "server-control-child-mcp",
        value_name = "CREATE_KEY",
        requires = "server_control"
    )]
    server_control_child_mcp: Option<aw_control::OperationKey>,
    /// Expose one registered skill's instruction text to harnesses.prepare on this socket. Repeatable.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(
        long = "server-control-skill",
        value_name = "NAME",
        value_parser = skills::SkillSpec::registered,
        requires = "server_control"
    )]
    server_control_skills: Vec<skills::SkillSpec>,
    /// List the caller's private harness revisions for this socket's bound Agent.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long, requires = "server_control")]
    server_control_harness_list: bool,
    /// Allow reads and semantic diffs of exact private harness revisions on this socket.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long, requires = "server_control")]
    server_control_harness_reads: bool,
    /// Allow an initial user task when agents.create is selected on this socket.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long, requires = "server_control")]
    server_control_create_task: bool,
    /// Allow an exact prepared harness revision when agents.create is selected on this socket.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long, requires = "server_control")]
    server_control_create_harness: bool,
    /// Allow agents.send to target a private child selected by its parent's creation key.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long, requires = "server_control")]
    server_control_child_send: bool,
    /// Allow jobs.cancel on one admitted private child Turn selected by its original operation keys.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long, requires = "server_control")]
    server_control_child_cancel: bool,
    /// Allow jobs.get on a private child Agent selected by its parent's creation key.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long, requires = "server_control")]
    server_control_child_agents: bool,
    /// Allow jobs.list to page a private child's Turn history by its parent's creation key.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long, requires = "server_control")]
    server_control_child_history: bool,
    /// Allow observation of a private child's admitted initial or follow-up Turn by its original keys.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long, requires = "server_control")]
    server_control_child_turns: bool,
    /// Allow replay and Job status for standing directory watches under the original file grant. Select jobs.cancel to retire them or events.subscribe to deliver future changes.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long = "server-control-watch-events", requires = "server_control")]
    server_control_watch_events: bool,
    /// Allow keyed registration of directory change watches under the original file grant.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long = "server-control-register-watch", requires = "server_control")]
    server_control_register_watch: bool,
    /// Allow keyed, non-waking alarms on an existing Turn of the attached Agent.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long = "server-control-register-alarm", requires = "server_control")]
    server_control_register_alarm: bool,
    /// Allow Job status for this Agent's alarms. Select jobs.cancel in --server-control-writes to cancel them.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long = "server-control-alarms", requires = "server_control")]
    server_control_alarms: bool,
    /// Allow jobs.get on the bound Agent, including discovery of its journaled active Turn.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long = "server-control-agent", requires = "server_control")]
    server_control_agent: bool,
    /// Allow jobs.list to page the bound Agent's Turn history.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long = "server-control-turn-history", requires = "server_control")]
    server_control_turn_history: bool,
    /// Allow jobs.get on exact Turns of this Agent. Select jobs.cancel in --server-control-writes to cancel its running foreground Turn.
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[arg(long = "server-control-turns", requires = "server_control")]
    server_control_turns: bool,
    #[arg(long)]
    serve_web: bool,
    #[arg(long = "device-link")]
    device_links: Vec<PathBuf>,
    #[cfg(all(feature = "net", feature = "web"))]
    #[arg(long = "remote-control-peer")]
    remote_control_peer: Option<String>,
    #[cfg(all(feature = "net", feature = "web"))]
    #[arg(long = "remote-control-room")]
    remote_control_room: Option<String>,
    #[cfg(all(feature = "net", feature = "web"))]
    #[arg(long = "remote-control-rendezvous")]
    remote_control_rendezvous: Option<SocketAddr>,
    #[cfg(all(feature = "net", feature = "web"))]
    #[arg(long = "remote-control-grant", default_value = "remote-session-status")]
    remote_control_grants: Vec<String>,
    #[cfg(all(feature = "net", feature = "web"))]
    #[arg(long = "remote-control-lease", default_value_t = 60)]
    remote_control_lease: u64,
    #[cfg(all(feature = "net", feature = "web"))]
    #[arg(long = "remote-control-listen", default_value = "0.0.0.0:0")]
    remote_control_listen: SocketAddr,
    #[cfg(all(feature = "net", feature = "web"))]
    #[arg(long = "remote-control-stun")]
    remote_control_stun: Vec<SocketAddr>,
    #[cfg(all(feature = "net", feature = "web"))]
    #[arg(long = "remote-control-timeout", default_value_t = 30)]
    remote_control_timeout: u64,
}
impl Default for OwnerCliArgs {
    fn default() -> Self {
        Self {
            socket: None,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_writes: None,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_child_mcp: None,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_skills: Vec::new(),
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_harness_list: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_harness_reads: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_create_task: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_create_harness: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_child_agents: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_child_history: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_child_turns: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_child_send: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_child_cancel: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_watch_events: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_register_watch: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_register_alarm: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_alarms: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_turns: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_agent: false,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_turn_history: false,
            serve_web: false,
            device_links: Vec::new(),
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_peer: None,
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_room: None,
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_rendezvous: None,
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_grants: vec!["remote-session-status".into()],
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_lease: 60,
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_listen: "0.0.0.0:0".parse().expect("literal socket"),
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_stun: Vec::new(),
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_timeout: 30,
        }
    }
}

#[derive(clap::Args, Debug, Default)]
#[command(next_help_heading = "Management")]
pub(crate) struct ManagementCliArgs {
    #[arg(long)]
    tree: bool,
    #[arg(long)]
    fork: Option<String>,
    #[arg(long, requires = "fork")]
    at_node: Option<String>,
    #[arg(long)]
    checkpoint: Option<String>,
    #[arg(long)]
    context_action: Option<PathBuf>,
    #[arg(long)]
    export: Option<PathBuf>,
    #[arg(long)]
    import: Option<PathBuf>,
    #[arg(long)]
    backup: Option<PathBuf>,
}

#[cfg(feature = "routing")]
#[derive(clap::Args, Debug)]
struct RoutingRunCliArgs {
    /// Explicit main-target routing strategy ID/name for native turns.
    #[cfg(feature = "routing")]
    #[arg(long)]
    route: Option<String>,
    /// Immutable routing-strategy revision ID/number.
    #[cfg(feature = "routing")]
    #[arg(long, requires = "route")]
    route_revision: Option<String>,
    /// Routed role. Phase 40 supports the main role only.
    #[cfg(feature = "routing")]
    #[arg(long, default_value = "main")]
    route_role: String,
    /// Sticky-affinity lineage key. Forks still use distinct branch IDs.
    #[cfg(feature = "routing")]
    #[arg(long, default_value = "main")]
    route_lineage: String,
}
#[cfg(feature = "routing")]
impl Default for RoutingRunCliArgs {
    fn default() -> Self {
        Self {
            #[cfg(feature = "routing")]
            route: None,
            #[cfg(feature = "routing")]
            route_revision: None,
            #[cfg(feature = "routing")]
            route_role: "main".into(),
            #[cfg(feature = "routing")]
            route_lineage: "main".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
enum AppModeArg {
    #[default]
    Agent,
    Workspace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
enum RecoveryCheck {
    Now,
    Wait,
}

#[derive(clap::Args, Debug)]
struct RootRunCliArgs {
    /// Owner-private SSH terminal profile for the selected MCP execution site.
    #[cfg(all(feature = "workspace", unix))]
    #[arg(
        long = "workspace-ssh-terminal",
        value_name = "PRIVATE_JSON",
        requires = "execution_site",
        conflicts_with_all = ["print", "web"]
    )]
    ssh_terminal: Option<PathBuf>,
    #[command(flatten)]
    startup: AgentStartupArgs,
    /// Try one due opening-step retry in the saved Agent terminal. May incur a charge.
    /// Requires --agent-ref and explicit --tools-mode off; no prompt or other actions.
    /// Use =wait to wait once for backoff or budget renewal. Input disarms the wait.
    #[arg(long, value_enum, num_args = 0..=1, require_equals = true, default_missing_value = "now", requires = "agent_ref")]
    agent_recover_due: Option<RecoveryCheck>,
    #[command(flatten)]
    turn_options: PromptOptionsArgs,
    /// Immediate prompt. Remaining positional words are joined with spaces.
    #[arg(value_name="PROMPT",num_args=0..)]
    prompt: Vec<String>,
    /// Run one non-interactive prompt and print the answer.
    #[arg(long = "print", conflicts_with = "web")]
    print: bool,
    /// Versioned JSONL AgentEvent output, not terminal-rendered answer.
    #[arg(long="output",value_enum,default_value_t=aw::headless::Output::Text,
          help_heading="Interface & output")]
    output: aw::headless::Output,
    /// Log only event types/frame lengths to stderr, never raw payload/credentials.
    #[arg(
        long = "diagnostics-protocol",
        help_heading = "Diagnostics & validation"
    )]
    diagnostics_protocol: bool,
    /// Compatibility spelling for the canonical `aw web` command.
    #[arg(long)]
    web: bool,
    /// Native application mode. Agent is the default; Workspace opens the richer multi-pane UI.
    #[arg(long, value_enum, default_value_t = AppModeArg::Agent)]
    mode: AppModeArg,
    /// Agent presentation: fullscreen (default) or append-only compat.
    #[arg(long = "tui-mode", value_enum)]
    tui_mode: Option<TuiModeArg>,
    #[command(flatten)]
    provider: ProviderCliArgs,
    #[command(flatten)]
    tools: ToolCliArgs,
    #[command(flatten)]
    target: TargetCliArgs,
    #[cfg(feature = "routing")]
    #[command(flatten)]
    routing: RoutingRunCliArgs,
    #[command(flatten)]
    web_options: WebCliArgs,
    #[command(flatten)]
    management: ManagementCliArgs,
}

#[derive(clap::Args, Debug)]
pub(crate) struct OpenCliArgs {
    #[arg(value_name="PROMPT",num_args=0..)]
    prompt: Vec<String>,
    #[command(flatten)]
    provider: ProviderCliArgs,
    #[command(flatten)]
    tools: ToolCliArgs,
    #[command(flatten)]
    target: OpenTargetCliArgs,
    #[cfg(feature = "routing")]
    #[command(flatten)]
    routing: RoutingRunCliArgs,
}

#[derive(clap::Args, Debug)]
pub(crate) struct WorkspaceOpenCliArgs {
    /// Owner-private SSH terminal profile for the selected MCP execution site.
    #[cfg(all(feature = "workspace", unix))]
    #[arg(long = "workspace-ssh-terminal", value_name = "PRIVATE_JSON", requires = "execution_site")]
    ssh_terminal: Option<PathBuf>,
    #[command(flatten)]
    run: OpenCliArgs,
    /// Pin the local session's Linux Bash isolation profile.
    #[cfg(target_os = "linux")]
    #[arg(long = "tools-bash-sandbox", value_name = "FILE", requires = "tool_root")]
    bash_sandbox: Option<PathBuf>,
    /// Explicit private layout file; only view descriptors, never draft/history/secrets.
    #[arg(long)]
    workspace_layout: Option<PathBuf>,
    /// Owner-private remote Workspace admission config. Read-only native views.
    #[cfg(all(feature = "net", feature = "surfaces"))]
    #[arg(long = "workspace-remote-target", value_name = "OWNER_PRIVATE_JSON")]
    workspace_remote_targets: Vec<PathBuf>,
}

#[cfg(feature = "pipelines")]
#[derive(clap::Args, Debug)]
pub(crate) struct PipelineRunCliArgs {
    /// Pipeline ID or owned display name.
    pub(crate) pipeline: String,
    /// Exact immutable revision ID or revision number; latest when omitted.
    #[arg(long)]
    pub(crate) revision: Option<String>,
    /// Active manual task binding when required.
    #[arg(long)]
    pub(crate) binding: Option<String>,
    /// Caller-chosen idempotency key for this manual run.
    #[arg(long)]
    pub(crate) request_id: String,
    /// Pipeline input. Remaining words are joined with spaces.
    #[arg(value_name="INPUT",num_args=0..)]
    pub(crate) input: Vec<String>,
    #[command(flatten)]
    pub(crate) provider: ProviderCliArgs,
    #[command(flatten)]
    pub(crate) tools: ToolCliArgs,
    #[command(flatten)]
    pub(crate) target: TargetCliArgs,
}

#[cfg(feature = "pipelines")]
#[derive(clap::Args, Debug)]
pub(crate) struct PipelineResumeCliArgs {
    /// Durable pipeline run ID.
    pub(crate) run_id: String,
    #[command(flatten)]
    pub(crate) provider: ProviderCliArgs,
    #[command(flatten)]
    pub(crate) tools: ToolCliArgs,
    #[command(flatten)]
    pub(crate) target: TargetCliArgs,
}

#[cfg(feature = "pipelines")]
#[derive(clap::Args, Clone, Debug)]
pub(crate) struct ScheduleRunDueCliArgs {
    /// Drive up to this many distinct schedules at the same cutoff, once each.
    #[arg(long = "schedule-limit", default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=64))]
    limit: u8,
    #[command(flatten)]
    pub(crate) provider: ProviderCliArgs,
    #[command(flatten)]
    pub(crate) tools: ToolCliArgs,
    #[command(flatten)]
    pub(crate) target: TargetCliArgs,
}

#[cfg(feature = "pipelines")]
#[derive(Debug)]
enum PipelineInvocation<'a> {
    Scheduled(&'a aw_store::ScheduleRunDue),
    Start {
        pipeline: String,
        revision: Option<String>,
        binding: Option<String>,
        request_id: String,
        input: String,
    },
    Resume {
        run_id: String,
    },
}

#[derive(clap::Args, Debug)]
struct RpcCommandCliArgs {
    #[command(flatten)]
    startup: AgentStartupArgs,
    /// Launch strictly versioned JSONL stdin/stdout; no TCP listener.
    #[arg(long = "stdio")]
    rpc_stdio: bool,
    /// Opt in to owner-bound Actor query/queue operations for one existing
    /// local SQLite Agent. Requires --agent-ref or --session-id and tools disabled
    /// unless explicitly configured for native source execution. Never
    /// grants commands by a client-supplied ActorKey.
    #[arg(long = "actor-owner", requires = "rpc_stdio")]
    rpc_actor_owner: bool,
    /// Existing private git-native.json approval directory for this exact
    /// local Agent. Explicit native tools only; add batch for a foreground
    /// Graph of those tools. No ambient root or shell access.
    #[cfg(feature = "workspace")]
    #[arg(long = "native-source-root", requires_all = ["rpc_actor_owner", "rpc_native_source_grant_rev"], conflicts_with_all = ["rpc_checkpoint_create", "rpc_checkpoint_restore_root", "rpc_checkpoint_delete", "rpc_source_metadata_approval", "rpc_sandbox_source_approval", "rpc_vault_maintenance", "rpc_signing_vault_root", "sandbox_create_approval", "sandbox_derive_approval", "checkpoint_capture_root", "checkpoint_restore_approval", "checkpoint_retention_approval", "sandbox_retention_approval"])]
    rpc_native_source_root: Option<PathBuf>,
    /// Explicit expected Sandbox grant revision (0 = first grant).
    #[cfg(feature = "workspace")]
    #[arg(long = "native-source-grant-rev", requires = "rpc_native_source_root")]
    rpc_native_source_grant_rev: Option<u64>,
    /// Explicit current Agent revision to open held admission. Otherwise
    /// startup requires an already-open Agent.
    #[cfg(feature = "workspace")]
    #[arg(long = "native-source-open-rev", requires = "rpc_native_source_root")]
    rpc_native_source_open_rev: Option<u64>,
    /// Enable history-only checkpoint creation (Auto only for source-free
    /// capture) for the authenticated local Actor-owner RPC connection.
    #[arg(long = "checkpoint-create", requires = "rpc_actor_owner")]
    rpc_checkpoint_create: bool,
    /// Independently approved existing empty private directory for a fresh
    /// source-free restore in the current Project. Optional initial task
    /// requires the saved controller template. No RPC path is accepted;
    /// the host must exclude other writers and
    /// aliases to this layout.
    #[arg(long = "checkpoint-restore-root", requires = "rpc_actor_owner")]
    rpc_checkpoint_restore_root: Option<PathBuf>,
    /// Enable logical checkpoint retirement for the authenticated local Actor
    /// owner. Never authorizes physical source retention cleanup.
    #[arg(long = "checkpoint-delete", requires = "rpc_actor_owner")]
    rpc_checkpoint_delete: bool,
    /// Independent, private, exact source-metadata disclosure policy.
    /// Never authorizes materialization, capture, restore or execution.
    #[arg(long = "source-metadata-approval", requires = "rpc_actor_owner")]
    rpc_source_metadata_approval: Option<PathBuf>,
    /// Independently approved exact source mutation in an isolated same-
    /// Project Sandbox (unused or managed with a held Agent).
    /// No caller-selected paths or recovery modes.
    #[cfg(feature = "workspace")]
    #[arg(long = "sandbox-source-approval", requires = "rpc_actor_owner")]
    rpc_sandbox_source_approval: Option<PathBuf>,
    #[cfg(feature = "workspace")]
    #[command(flatten)]
    source_construction: source_construction_rpc::Approvals,
    #[cfg(feature = "workspace")]
    #[command(flatten)]
    source_retention: source_retention_rpc::RetentionApprovals,
    /// Authorize only redacted Vault binding metadata, removal and receipt
    /// replay for this exact local Actor. No provider, attachment or signing.
    #[arg(
        long = "vault-maintenance",
        requires = "rpc_actor_owner",
        conflicts_with = "rpc_signing_vault_root"
    )]
    rpc_vault_maintenance: bool,
    /// Activate an existing private signing Vault and authorize binding
    /// management for this exact local Actor. Entry refs require explicit
    /// provider metadata approval. Host must independently
    /// exclude Agent access and other writers to the provider directory.
    #[arg(long = "signing-vault-root", requires = "rpc_actor_owner")]
    rpc_signing_vault_root: Option<PathBuf>,
    /// Separately enable the signing broker for one exact configured entry
    /// of the current local Actor. No client-selected entry or scope.
    #[arg(long = "signing-broker-entry", requires = "rpc_signing_vault_root")]
    rpc_signing_broker_entry: Option<String>,
    /// Explicit signed AwNet MachineLink Actor owner, never an HTTP/RPC server.
    #[cfg(all(feature = "net", target_os = "linux"))]
    #[arg(long = "actor-peer", conflicts_with = "rpc_stdio")]
    rpc_actor_peer: Option<String>,
    #[cfg(all(feature = "net", target_os = "linux"))]
    #[arg(long = "actor-room", requires = "rpc_actor_peer")]
    rpc_actor_room: Option<String>,
    #[cfg(all(feature = "net", target_os = "linux"))]
    #[arg(long = "actor-rendezvous", requires = "rpc_actor_peer")]
    rpc_actor_rendezvous: Option<SocketAddr>,
    #[cfg(all(feature = "net", target_os = "linux"))]
    #[arg(
        long = "actor-grant",
        requires = "rpc_actor_peer",
        default_value = "actor-query"
    )]
    rpc_actor_grants: Vec<String>,
    #[cfg(all(feature = "net", target_os = "linux"))]
    #[arg(long = "actor-lease", default_value_t = 60)]
    rpc_actor_lease: u64,
    #[cfg(all(feature = "net", target_os = "linux"))]
    #[arg(long = "actor-listen", default_value = "0.0.0.0:0")]
    rpc_actor_listen: SocketAddr,
    #[cfg(all(feature = "net", target_os = "linux"))]
    #[arg(long = "actor-timeout", default_value_t = 30)]
    rpc_actor_timeout: u64,
    /// Sanitized stdio event metadata only (never raw wire).
    #[arg(
        long = "diagnostics-protocol",
        help_heading = "Diagnostics & validation"
    )]
    diagnostics_protocol: bool,
    #[command(flatten)]
    provider: ProviderCliArgs,
    #[command(flatten)]
    tools: ToolCliArgs,
    #[command(flatten)]
    target: TargetCliArgs,
}

#[derive(clap::Args, Debug)]
struct AgentCliArgs {
    /// Execution mode for this owner and its managed child Sessions.
    #[cfg(feature = "web")]
    #[arg(long, value_enum, default_value_t = SessionExecution::SERVER_DEFAULT)]
    session_execution: SessionExecution,
    #[cfg(feature = "web")]
    #[command(flatten)]
    resources: SessionResources,
    #[command(flatten)]
    startup: AgentStartupArgs,
    #[command(flatten)]
    provider: ProviderCliArgs,
    #[command(flatten)]
    tools: ToolCliArgs,
    #[command(flatten)]
    target: OwnerTargetCliArgs,
    #[command(flatten)]
    web_options: WebCliArgs,
    #[command(flatten)]
    owner: OwnerCliArgs,
}

#[derive(clap::Args, Debug)]
struct WebCommandCliArgs {
    /// Execution mode for Sessions served by this web host.
    #[cfg(feature = "web")]
    #[arg(long, value_enum, default_value_t = SessionExecution::SERVER_DEFAULT)]
    session_execution: SessionExecution,
    #[cfg(feature = "web")]
    #[command(flatten)]
    resources: SessionResources,
    #[cfg(all(feature = "web", target_os = "linux"))]
    #[command(subcommand)]
    command: Option<web_service::Command>,
    #[command(flatten)]
    provider: ProviderCliArgs,
    #[command(flatten)]
    tools: ToolCliArgs,
    #[command(flatten)]
    target: TargetCliArgs,
    #[command(flatten)]
    web_options: WebCliArgs,
}

#[cfg(all(feature = "net", target_os = "linux"))]
#[derive(Clone, Debug)]
struct ActorRemoteCliOptions {
    peer: String,
    room: String,
    rendezvous: SocketAddr,
    grants: Vec<String>,
    lease: u64,
    listen: SocketAddr,
    timeout: u64,
}

#[derive(Debug)]
pub(crate) struct RunArgs {
    #[cfg(target_os = "linux")]
    bash_sandbox: Option<PathBuf>,
    turn_options: PromptOptionsArgs,
    prompt: Vec<String>,
    print: bool,
    output: aw::headless::Output,
    rpc_stdio: bool,
    #[cfg(feature = "mcp-server")]
    mcp_profile: Option<aw_mcp::server::ExportProfile>,
    rpc_actor_owner: bool,
    #[cfg(feature = "workspace")]
    rpc_native_source: Option<native_source_root::Selection>,
    rpc_checkpoint_create: bool,
    rpc_checkpoint_restore_root: Option<PathBuf>,
    rpc_checkpoint_delete: bool,
    rpc_source_metadata_approval: Option<PathBuf>,
    #[cfg(feature = "workspace")]
    rpc_sandbox_source_approval: Option<PathBuf>,
    #[cfg(feature = "workspace")]
    source_construction: source_construction_rpc::Approvals,
    #[cfg(feature = "workspace")]
    source_retention: source_retention_rpc::RetentionApprovals,
    rpc_vault_maintenance: bool,
    rpc_signing_vault_root: Option<PathBuf>,
    rpc_signing_broker_entry: Option<String>,
    #[cfg(all(feature = "net", target_os = "linux"))]
    rpc_actor_remote: Option<ActorRemoteCliOptions>,
    diagnostics_protocol: bool,
    web: bool,
    #[cfg(feature = "web")]
    session_execution: SessionExecution,
    #[cfg(feature = "web")]
    session_limits: SessionResources,
    app_mode: AppModeArg,
    tui_mode_override: Option<config::TuiMode>,
    socket: Option<PathBuf>,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_writes: aw_client::local::LocalWriteSelection,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_child_mcp: Option<aw_control::OperationKey>,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_skills: Vec<skills::SkillSpec>,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_harness_list: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_harness_reads: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_create_task: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_create_harness: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_child_send: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_child_cancel: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_child_agents: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_child_history: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_child_turns: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_watch_events: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_register_watch: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_register_alarm: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_alarms: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_turns: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_agent: bool,
    #[cfg(all(feature = "web", target_os = "linux"))]
    server_control_turn_history: bool,
    serve_web: bool,
    device_links: Vec<PathBuf>,
    #[cfg(all(feature = "net", feature = "web"))]
    remote_control_peer: Option<String>,
    #[cfg(all(feature = "net", feature = "web"))]
    remote_control_room: Option<String>,
    #[cfg(all(feature = "net", feature = "web"))]
    remote_control_rendezvous: Option<SocketAddr>,
    #[cfg(all(feature = "net", feature = "web"))]
    remote_control_grants: Vec<String>,
    #[cfg(all(feature = "net", feature = "web"))]
    remote_control_lease: u64,
    #[cfg(all(feature = "net", feature = "web"))]
    remote_control_listen: SocketAddr,
    #[cfg(all(feature = "net", feature = "web"))]
    remote_control_stun: Vec<SocketAddr>,
    #[cfg(all(feature = "net", feature = "web"))]
    remote_control_timeout: u64,
    workspace: Option<String>,
    domain: Option<String>,
    on_target: Option<String>,
    account: Option<String>,
    open_workspace_ui: bool,
    agent_mode: bool,
    #[cfg(all(feature = "workspace", unix))]
    ssh_terminal: Option<PathBuf>,
    #[cfg(feature = "workspace")]
    workspace_layout: Option<PathBuf>,
    #[cfg(all(feature = "workspace", feature = "net", feature = "surfaces"))]
    workspace_remote_targets: Vec<PathBuf>,
    #[cfg(feature = "web")]
    web_launch: aw::web::WebLaunch,
    web_mode: Option<WebModeArg>,
    web_tls_cert: Option<PathBuf>,
    web_tls_key: Option<PathBuf>,
    web_tailscale_cert: bool,
    web_reset_trust: bool,
    web_save_defaults: bool,
    web_ignore_defaults: bool,
    listen: Option<SocketAddr>,
    browser_origin: Vec<String>,
    profile: Option<String>,
    model: Option<String>,
    base_url: Option<String>,
    provider: Option<ProviderKind>,
    api_key_env: Option<String>,
    allow_insecure_http: bool,
    pre_dispatch_retries: Option<u8>,
    config: Option<PathBuf>,
    resources: resource_cli_args::ResourcesArgs,
    tools: aw::ToolMode,
    process_input: bool,
    tool_allow: Vec<String>,
    parallel_graph_limit: u32,
    parallel_reads: u32,
    parallel_bash: bool,
    parallel_bash_limit: u32,
    mcp: aw_mcp::Options,
    extensions: aw_extensions::Options,
    tool_root: Option<PathBuf>,
    bash: Option<PathBuf>,
    subagents: bool,
    #[cfg(feature = "web")]
    subagent_execution: Vec<SessionExecution>,
    #[cfg(feature = "web")]
    subagent_resources: Option<aw_agent_core::Resources>,
    subagent_tools: aw::ToolMode,
    subagent_max_created: u32,
    subagent_max_active: u32,
    subagent_max_model_attempts: u32,
    subagent_max_depth: u8,
    subagent_deadline_secs: u32,
    subagent_route: Option<String>,
    subagent_route_revision: Option<String>,
    allow_web_tools: bool,
    web_approve_write: bool,
    web_approve_bash: bool,
    web_workspace: Option<bool>,
    allow_web_terminals: Option<bool>,
    web_sites: Vec<String>,
    #[cfg(all(feature = "net", feature = "surfaces"))]
    web_remote_targets: Vec<PathBuf>,
    shared_profiles: Vec<String>,
    directory: Option<PathBuf>,
    system: Option<String>,
    instructions: Vec<PathBuf>,
    skills: Vec<skills::SkillSpec>,
    model_policy: Option<String>,
    max_tokens: Option<u32>,
    timeout: u64,
    idle_timeout: u64,
    list_profiles: bool,
    no_state: bool,
    state_dir: Option<PathBuf>,
    store_backend: resources_cli::SessionStoreBackendArg,
    agent_ref: Option<aw_control::wire::AgentRef>,
    agent_recover_due: Option<RecoveryCheck>,
    session: Option<String>,
    resume: bool,
    branch: String,
    title: Option<String>,
    tree: bool,
    fork: Option<String>,
    at_node: Option<String>,
    checkpoint: Option<String>,
    context_action: Option<PathBuf>,
    export: Option<PathBuf>,
    import: Option<PathBuf>,
    backup: Option<PathBuf>,
    allow_context_transfer: bool,
    context_compaction_policy: aw_agent_core::CompactionPolicy,
    context_compact_method: Option<String>,
    context_compact_now: bool,
    #[cfg(feature = "routing")]
    route: Option<String>,
    #[cfg(feature = "routing")]
    route_revision: Option<String>,
    #[cfg(feature = "routing")]
    route_role: String,
    #[cfg(feature = "routing")]
    route_lineage: String,
    #[cfg(feature = "pipelines")]
    pipeline: Option<PipelineInvocation<'static>>,
}

impl RunArgs {
    fn startup_profile(
        &self,
        profiles: &BTreeMap<String, Profile>,
        name: &str,
        saved: Option<&SessionInfo>,
        wants_host: bool,
    ) -> Result<Profile> {
        let mut profile = profiles.get(name).cloned().ok_or_else(|| {
            Error::Config("unknown current profile; use --provider-list-profiles".into())
        })?;
        profile.apply_api_overrides(
            self.provider,
            self.base_url.as_deref(),
            self.api_key_env.as_deref(),
        )?;
        if let Some(model) = &self.model {
            profile.model = Some(model.clone());
        } else if profile.model.is_none() {
            if let Some(session) = saved.filter(|s| s.binding.profile_hint == name) {
                profile.model = Some(session.binding.model_hint.clone());
            }
        }
        profile.allow_insecure_http |= self.allow_insecure_http;
        model_cli::apply_startup(
            &mut profile,
            self.model_policy.as_deref(),
            self.max_tokens,
            self.model.is_none() && saved.is_none() && !wants_host,
        )?;
        profile.validate()?;
        Ok(profile)
    }

    fn apply_web_defaults(&mut self, saved: &config::WebConfig) -> Result<()> {
        use clap::ValueEnum;
        let mode = WebModeArg::from_str(saved.mode.as_deref().unwrap_or("auto"), false)
            .map_err(|_| Error::Config("invalid [web].mode".into()))?;
        let listen = saved.listen.as_deref().map(parse_web_listen).transpose()
            .map_err(|message| Error::Config(format!("[web].listen: {message}")))?;
        let mode_changed = self.web_mode.is_some_and(|choice| choice != mode);
        let address_changed = self.listen.is_some() && self.listen != listen;
        self.web_mode.get_or_insert(mode);
        self.listen = self.listen.or(listen);

        // A different access mode must not inherit an incompatible TLS source,
        // origin, or workspace grant. Never carry permissions to a new bind.
        if !mode_changed {
            if self.browser_origin.is_empty() {
                self.browser_origin.clone_from(&saved.browser_origins);
            }
            if !(self.web_tailscale_cert || self.web_tls_cert.is_some() || self.web_tls_key.is_some()) {
                if saved.tailscale_cert && (saved.tls_cert.is_some() || saved.tls_key.is_some()) {
                    return Err(Error::Config("choose one [web] TLS source".into()));
                }
                for path in [&saved.tls_cert, &saved.tls_key].into_iter().flatten() {
                    if !path.is_absolute() {
                        return Err(Error::Config("saved TLS paths must be absolute".into()));
                    }
                }
                self.web_tailscale_cert = saved.tailscale_cert;
                self.web_tls_cert.clone_from(&saved.tls_cert);
                self.web_tls_key.clone_from(&saved.tls_key);
            }
            if !address_changed || saved.workspace == Some(false) {
                self.web_workspace = self.web_workspace.or(saved.workspace);
            }
            if !address_changed && self.web_workspace != Some(false) {
                self.allow_web_terminals.get_or_insert(saved.allow_terminals);
            }
        }
        Ok(())
    }

    #[cfg(feature = "web")]
    fn web_defaults(&self) -> Result<config::WebConfig> {
        use clap::ValueEnum;
        for path in [&self.web_tls_cert, &self.web_tls_key].into_iter().flatten() {
            if !path.is_absolute() {
                return Err(Error::Config("use absolute paths when saving TLS defaults".into()));
            }
        }
        Ok(config::WebConfig {
            mode: self.web_mode.unwrap_or_default().to_possible_value().map(|v| v.get_name().to_owned()),
            listen: self.listen.map(|address| address.to_string()),
            browser_origins: self.browser_origin.clone(),
            tls_cert: self.web_tls_cert.clone(),
            tls_key: self.web_tls_key.clone(),
            tailscale_cert: self.web_tailscale_cert,
            workspace: self.web_workspace,
            allow_terminals: self.allow_web_terminals.unwrap_or(false),
        })
    }

    #[allow(clippy::too_many_arguments)] // Compose receives already-typed argument groups from the single canonical Clap tree.
    fn compose(
        prompt: Vec<String>,
        print: bool,
        web: bool,
        provider: ProviderCliArgs,
        tools: ToolCliArgs,
        target: TargetCliArgs,
        web_options: WebCliArgs,
        owner: OwnerCliArgs,
        management: ManagementCliArgs,
        workspace_layout: Option<PathBuf>,
        open_workspace_ui: bool,
        agent_mode: bool,
    ) -> Self {
        #[cfg(not(feature = "workspace"))]
        let _ = workspace_layout;
        Self {
            #[cfg(target_os = "linux")]
            bash_sandbox: web_options.bash_sandbox,
            prompt,
            print,
            output: aw::headless::Output::Text,
            turn_options: PromptOptionsArgs::default(),
            rpc_stdio: false,
            #[cfg(feature = "mcp-server")]
            mcp_profile: None,
            rpc_actor_owner: false,
            #[cfg(feature = "workspace")]
            rpc_native_source: None,
            rpc_checkpoint_create: false,
            rpc_checkpoint_restore_root: None,
            rpc_checkpoint_delete: false,
            rpc_source_metadata_approval: None,
            #[cfg(feature = "workspace")]
            rpc_sandbox_source_approval: None,
            #[cfg(feature = "workspace")]
            source_construction: Default::default(),
            #[cfg(feature = "workspace")]
            source_retention: Default::default(),
            rpc_vault_maintenance: false,
            rpc_signing_vault_root: None,
            rpc_signing_broker_entry: None,
            #[cfg(all(feature = "net", target_os = "linux"))]
            rpc_actor_remote: None,
            diagnostics_protocol: false,
            web,
            #[cfg(feature = "web")]
            session_limits: SessionResources::default(),
            #[cfg(feature = "web")]
            session_execution: if web || agent_mode {
                SessionExecution::SERVER_DEFAULT
            } else {
                SessionExecution::InProcess
            },
            app_mode: AppModeArg::Agent,
            tui_mode_override: None,
            socket: owner.socket,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control: owner.server_control,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_writes: owner.server_control_writes.unwrap_or_default(),
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_child_mcp: owner.server_control_child_mcp,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_skills: owner.server_control_skills,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_harness_list: owner.server_control_harness_list,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_harness_reads: owner.server_control_harness_reads,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_create_task: owner.server_control_create_task,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_create_harness: owner.server_control_create_harness,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_child_agents: owner.server_control_child_agents,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_child_history: owner.server_control_child_history,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_child_turns: owner.server_control_child_turns,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_child_send: owner.server_control_child_send,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_child_cancel: owner.server_control_child_cancel,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_watch_events: owner.server_control_watch_events,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_register_watch: owner.server_control_register_watch,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_register_alarm: owner.server_control_register_alarm,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_alarms: owner.server_control_alarms,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_turns: owner.server_control_turns,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_agent: owner.server_control_agent,
            #[cfg(all(feature = "web", target_os = "linux"))]
            server_control_turn_history: owner.server_control_turn_history,
            serve_web: owner.serve_web,
            device_links: owner.device_links,
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_peer: owner.remote_control_peer,
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_room: owner.remote_control_room,
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_rendezvous: owner.remote_control_rendezvous,
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_grants: owner.remote_control_grants,
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_lease: owner.remote_control_lease,
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_listen: owner.remote_control_listen,
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_stun: owner.remote_control_stun,
            #[cfg(all(feature = "net", feature = "web"))]
            remote_control_timeout: owner.remote_control_timeout,
            workspace: target.workspace,
            domain: target.domain,
            on_target: target.on_target,
            account: target.account,
            open_workspace_ui,
            agent_mode,
            #[cfg(feature = "workspace")]
            workspace_layout,
            #[cfg(all(feature = "workspace", feature = "net", feature = "surfaces"))]
            workspace_remote_targets: Vec::new(),
            #[cfg(all(feature = "workspace", unix))]
            ssh_terminal: None,
            #[cfg(feature = "web")]
            web_launch: aw::web::WebLaunch::default(),
            web_mode: web_options.web_mode,
            web_tls_cert: web_options.web_tls_cert,
            web_tls_key: web_options.web_tls_key,
            web_tailscale_cert: web_options.web_tailscale_cert,
            web_reset_trust: web_options.web_reset_trust,
            web_save_defaults: web_options.web_save_defaults,
            web_ignore_defaults: web_options.web_ignore_defaults,
            listen: web_options.listen,
            browser_origin: web_options.browser_origin,
            profile: provider.profile,
            model: provider.model,
            base_url: provider.base_url,
            provider: provider.provider,
            api_key_env: provider.api_key_env,
            allow_insecure_http: provider.allow_insecure_http,
            pre_dispatch_retries: provider.pre_dispatch_retries,
            config: provider.config,
            resources: provider.resources,
            tools: tools.local.tools,
            process_input: tools.local.process_input,
            tool_allow: tools.local.tool_allow,
            parallel_graph_limit: if tools.tools_parallel == "off" {
                1
            } else {
                tools.tools_parallel_limit.min(8)
            },
            parallel_reads: if tools.tools_parallel == "off" {
                1
            } else {
                tools
                    .tools_parallel_read_limit
                    .unwrap_or(tools.tools_parallel_limit)
                    .min(tools.tools_parallel_limit)
            },
            parallel_bash: tools.tools_parallel == "model",
            parallel_bash_limit: tools
                .tools_parallel_bash_limit
                .unwrap_or(tools.tools_parallel_limit)
                .min(tools.tools_parallel_limit),
            mcp: tools.mcp,
            extensions: tools.extensions,
            tool_root: tools.local.tool_root,
            bash: tools.local.bash,
            subagents: tools.subagents,
            #[cfg(feature = "web")]
            subagent_execution: tools.subagent_execution,
            #[cfg(feature = "web")]
            subagent_resources: tools.subagent_resources,
            subagent_tools: tools.subagent_tools,
            subagent_max_created: tools.subagent_max_created,
            subagent_max_active: tools.subagent_max_active,
            subagent_max_model_attempts: tools.subagent_max_model_attempts,
            subagent_max_depth: tools.subagent_max_depth,
            subagent_deadline_secs: tools.subagent_deadline_secs,
            subagent_route: tools.subagent_route,
            subagent_route_revision: tools.subagent_route_revision,
            allow_web_tools: web_options.allow_web_tools,
            web_approve_write: web_options.web_approve_write,
            web_approve_bash: web_options.web_approve_bash,
            web_workspace: web_options.web_workspace,
            allow_web_terminals: web_options.allow_web_terminals,
            web_sites: web_options.web_sites,
            #[cfg(all(feature = "net", feature = "surfaces"))]
            web_remote_targets: web_options.web_remote_targets,
            shared_profiles: provider.shared_profiles,
            directory: target.directory,
            system: provider.system,
            instructions: provider.instructions,
            skills: provider.skills,
            model_policy: provider.model_policy,
            max_tokens: provider.max_tokens,
            timeout: provider.timeout,
            idle_timeout: provider.idle_timeout,
            list_profiles: provider.list_profiles,
            no_state: target.no_state,
            state_dir: target.state_dir,
            store_backend: target.store_backend,
            agent_ref: None,
            agent_recover_due: None,
            session: target.session,
            resume: target.resume,
            branch: target.branch,
            title: target.title,
            tree: management.tree,
            fork: management.fork,
            at_node: management.at_node,
            checkpoint: management.checkpoint,
            context_action: management.context_action,
            export: management.export,
            import: management.import,
            backup: management.backup,
            allow_context_transfer: target.allow_context_transfer,
            context_compaction_policy: aw_agent_core::CompactionPolicy {
                mode: match target.context_compact_mode.as_str() {
                    "off" => aw_agent_core::CompactionMode::Off,
                    "auto" => aw_agent_core::CompactionMode::Auto,
                    _ => aw_agent_core::CompactionMode::Ask,
                },
                keep_recent: target.context_keep_recent as usize,
                trigger_turns: target.context_trigger_turns as usize,
                known_context_window: target.context_known_window_bytes.map(|n| n as usize),
                allow_paid_auto: target.context_auto_spend,
                ..aw_agent_core::CompactionPolicy::default()
            },
            context_compact_method: target.context_compact_method,
            context_compact_now: target.context_compact_now,
            #[cfg(feature = "routing")]
            route: None,
            #[cfg(feature = "routing")]
            route_revision: None,
            #[cfg(feature = "routing")]
            route_role: "main".into(),
            #[cfg(feature = "routing")]
            route_lineage: "main".into(),
            #[cfg(feature = "pipelines")]
            pipeline: None,
        }
    }
}

impl RootRunCliArgs {
    fn into_run(self) -> RunArgs {
        let mut run = RunArgs::compose(
            self.prompt,
            self.print,
            self.web,
            self.provider,
            self.tools,
            self.target,
            self.web_options,
            OwnerCliArgs::default(),
            self.management,
            None,
            false,
            false,
        );
        run.agent_ref = self.startup.agent_ref;
        run.agent_recover_due = self.agent_recover_due;
        run.app_mode = self.mode;
        #[cfg(all(feature = "workspace", unix))]
        {
            run.ssh_terminal = self.ssh_terminal;
        }
        run.turn_options = self.turn_options;
        run.output = self.output;
        run.diagnostics_protocol = self.diagnostics_protocol;
        run.tui_mode_override = self.tui_mode.map(Into::into);
        #[cfg(feature = "routing")]
        {
            run.route = self.routing.route;
            run.route_revision = self.routing.route_revision;
            run.route_role = self.routing.route_role;
            run.route_lineage = self.routing.route_lineage;
        }
        run
    }
}

#[cfg(feature = "pipelines")]
impl PipelineRunCliArgs {
    fn into_run(self) -> RunArgs {
        let mut run = RunArgs::compose(
            Vec::new(),
            true,
            false,
            self.provider,
            self.tools,
            self.target,
            WebCliArgs::default(),
            OwnerCliArgs::default(),
            ManagementCliArgs::default(),
            None,
            false,
            false,
        );
        run.pipeline = Some(PipelineInvocation::Start {
            pipeline: self.pipeline,
            revision: self.revision,
            binding: self.binding,
            request_id: self.request_id,
            input: self.input.join(" "),
        });
        run
    }
}

#[cfg(feature = "pipelines")]
impl PipelineResumeCliArgs {
    fn into_run(self) -> RunArgs {
        let mut run = RunArgs::compose(
            Vec::new(),
            true,
            false,
            self.provider,
            self.tools,
            self.target,
            WebCliArgs::default(),
            OwnerCliArgs::default(),
            ManagementCliArgs::default(),
            None,
            false,
            false,
        );
        run.pipeline = Some(PipelineInvocation::Resume {
            run_id: self.run_id,
        });
        run
    }
}

#[cfg(feature = "pipelines")]
impl ScheduleRunDueCliArgs {
    fn into_run(self) -> RunArgs {
        RunArgs::compose(
            Vec::new(),
            true,
            false,
            self.provider,
            self.tools,
            self.target,
            WebCliArgs::default(),
            OwnerCliArgs::default(),
            ManagementCliArgs::default(),
            None,
            false,
            false,
        )
    }
}

impl OpenCliArgs {
    fn into_run(self, workspace_layout: Option<PathBuf>) -> RunArgs {
        #[cfg(feature = "routing")]
        let routing = self.routing;
        let target = TargetCliArgs {
            workspace: None,
            domain: self.target.domain,
            on_target: self.target.on_target,
            account: self.target.account,
            directory: self.target.directory,
            no_state: self.target.no_state,
            state_dir: self.target.state_dir,
            store_backend: self.target.store_backend,
            session: None,
            resume: false,
            branch: self.target.branch,
            title: self.target.title,
            allow_context_transfer: self.target.allow_context_transfer,
            ..TargetCliArgs::default()
        };
        let run = RunArgs::compose(
            self.prompt,
            false,
            false,
            self.provider,
            self.tools,
            target,
            WebCliArgs::default(),
            OwnerCliArgs::default(),
            ManagementCliArgs::default(),
            workspace_layout,
            false,
            false,
        );
        #[cfg(feature = "routing")]
        let mut run = run;
        #[cfg(feature = "routing")]
        {
            run.route = routing.route;
            run.route_revision = routing.route_revision;
            run.route_role = routing.route_role;
            run.route_lineage = routing.route_lineage;
        }
        run
    }
}

impl AgentCliArgs {
    fn into_run(self) -> RunArgs {
        let mut run = RunArgs::compose(
            Vec::new(),
            false,
            false,
            self.provider,
            self.tools,
            self.target.into_target(),
            self.web_options,
            self.owner,
            ManagementCliArgs::default(),
            None,
            false,
            true,
        );
        run.agent_ref = self.startup.agent_ref;
        #[cfg(feature = "web")]
        {
            run.session_execution = self.session_execution;
            run.session_limits = self.resources;
        }
        run
    }
}

impl WebCommandCliArgs {
    fn into_run(self) -> RunArgs {
        let run = RunArgs::compose(
            Vec::new(),
            false,
            true,
            self.provider,
            self.tools,
            self.target,
            self.web_options,
            OwnerCliArgs::default(),
            ManagementCliArgs::default(),
            None,
            false,
            false,
        );
        #[cfg(feature = "web")]
        let run = RunArgs {
            session_execution: self.session_execution,
            session_limits: self.resources,
            ..run
        };
        run
    }
}

const HELP_FOOTER:&str="Sessions persist by default; --state-memory-only explicitly disables persistence. Forks/checkpoints never replay old tools. Current account/config/tool grants control future work; no implicit credential/model fallback.";

fn print_json<T: serde::Serialize>(value: &T) -> Result<()> {
    let bytes =
        serde_json::to_vec_pretty(value).map_err(|_| Error::Storage("cannot render JSON"))?;
    io::stdout().write_all(&bytes)?;
    writeln!(io::stdout())?;
    Ok(())
}
fn persist_profile_update(
    config_path: Option<&Path>,
    file_config: &mut config::FileConfig,
    profiles: &mut BTreeMap<String, Profile>,
    update: config::ProfileUpdate,
    key: Option<&aw::connection_keys::ApiKey>,
) -> Result<(String, Profile)> {
    let name = update.name.clone();
    let (next, profile) = config::apply_profile_update(file_config, update)?;
    *file_config = aw::connection_keys::save_changes(config_path, file_config, &next, key)?;
    *profiles = file_config.connections();
    Ok((name, profile))
}

fn management(
    args: &RunArgs,
    store: &SessionStore,
    actor: &aw::PrincipalId,
    saved: Option<&SessionInfo>,
) -> Result<bool> {
    if let Some(path) = &args.backup {
        store.backup(path)?;
        eprintln!("Private SQLite backup written; treat it as sensitive history.");
        return Ok(true);
    }
    if args.tree || args.fork.is_some() || args.checkpoint.is_some() || args.export.is_some() {
        let s = saved.ok_or_else(|| {
            Error::Config("select --session-id ID or --session-resume for this operation".into())
        })?;
        if args.tree {
            print_json(
                &serde_json::json!({"session":s,"branches":store.branches(actor,&s.id)?,"nodes":store.tree(actor,&s.id)?}),
            )?;
        } else if let Some(path) = &args.export {
            store.export_file(actor, &s.id, path)?;
            eprintln!(
                "Private JSONL export written; no credential configuration or grants included."
            );
        } else {
            // Reading the descriptor does not require restoring a potentially large ancestry.
            let b = store
                .branches(actor, &s.id)?
                .into_iter()
                .find(|b| b.id == args.branch || b.name == args.branch)
                .ok_or(Error::Denied("branch unavailable"))?;
            if let Some(name) = &args.fork {
                print_json(&store.fork(
                    actor,
                    &s.id,
                    name,
                    args.at_node.as_deref().unwrap_or(&b.head),
                )?)?;
            } else if let Some(summary) = &args.checkpoint {
                print_json(&store.checkpoint(actor, &s.id, &b.id, b.revision, summary)?)?;
            }
        }
        return Ok(true);
    }
    Ok(false)
}
fn run_top_command(command: TopCommand) -> Result<u8> {
    match command {
        TopCommand::Cli { action } => {
            cli_taxonomy::run(action, cli_taxonomy::command_tree::<Cli>())
        }
        TopCommand::Rpc { args } => {
            #[cfg(all(feature = "net", target_os = "linux"))]
            let remote = args.rpc_actor_peer.is_some();
            #[cfg(not(all(feature = "net", target_os = "linux")))]
            let remote = false;
            if remote && args.startup.agent_ref.is_some() {
                return Err(Error::Denied("--agent-ref requires local stdio"));
            }
            if args.rpc_stdio == remote || args.rpc_actor_owner && !args.rpc_stdio {
                return Err(Error::Denied("choose exactly one of --agent-stdio or an explicitly configured --agent-actor-peer"));
            }
            let mut run = RunArgs::compose(
                Vec::new(),
                false,
                false,
                args.provider,
                args.tools,
                args.target,
                WebCliArgs::default(),
                OwnerCliArgs::default(),
                ManagementCliArgs::default(),
                None,
                false,
                false,
            );
            run.agent_ref = args.startup.agent_ref;
            run.rpc_stdio = args.rpc_stdio;
            run.rpc_actor_owner = args.rpc_actor_owner || remote;
            #[cfg(feature = "workspace")]
            if let Some(root) = args.rpc_native_source_root {
                run.rpc_native_source = Some(native_source_root::Selection {
                    root,
                    grant_rev: args.rpc_native_source_grant_rev.ok_or(Error::Denied(
                        "native source startup requires an explicit grant revision",
                    ))?,
                    open_rev: args.rpc_native_source_open_rev,
                });
            }
            run.rpc_checkpoint_create = args.rpc_checkpoint_create;
            run.rpc_checkpoint_restore_root = args.rpc_checkpoint_restore_root;
            run.rpc_checkpoint_delete = args.rpc_checkpoint_delete;
            run.rpc_source_metadata_approval = args.rpc_source_metadata_approval;
            #[cfg(feature = "workspace")]
            {
                run.rpc_sandbox_source_approval = args.rpc_sandbox_source_approval;
                run.source_construction = args.source_construction;
                run.source_retention = args.source_retention;
            }
            run.rpc_vault_maintenance = args.rpc_vault_maintenance;
            run.rpc_signing_vault_root = args.rpc_signing_vault_root;
            run.rpc_signing_broker_entry = args.rpc_signing_broker_entry;
            #[cfg(all(feature = "net", target_os = "linux"))]
            if let Some(peer) = args.rpc_actor_peer {
                let room = args.rpc_actor_room.ok_or(Error::Denied(
                    "signed Actor peer requires exact rendezvous room",
                ))?;
                let rendezvous = args.rpc_actor_rendezvous.ok_or(Error::Denied(
                    "signed Actor peer requires exact rendezvous address",
                ))?;
                run.rpc_actor_remote = Some(ActorRemoteCliOptions {
                    peer,
                    room,
                    rendezvous,
                    grants: args.rpc_actor_grants,
                    lease: args.rpc_actor_lease,
                    listen: args.rpc_actor_listen,
                    timeout: args.rpc_actor_timeout,
                });
            }
            run.diagnostics_protocol = args.diagnostics_protocol;
            run_agent(run)
        }
        TopCommand::Workspace { command } => match command {
            #[cfg(all(feature = "workspace", unix))]
            Some(resources_cli::WorkspaceCommand::Attach { invite }) => {
                workspace::native_dock::attach(&invite)
            }
            #[cfg(all(feature = "workspace", unix))]
            Some(resources_cli::WorkspaceCommand::Persistent { command }) => {
                use resources_cli::PersistentTerminalCommand as Persistent;
                match command {
                    #[cfg(target_os = "linux")]
                    Persistent::Adopt { directory } => {
                        workspace::native_dock::serve_adoption(&directory)
                    }
                    #[cfg(target_os = "linux")]
                    Persistent::Inspect { directory } => {
                        workspace::native_dock::inspect_migration(&directory)
                    }
                    Persistent::Start { root, shell } => {
                        workspace::native_dock::start_persistent(&root, &shell)
                    }
                    Persistent::Stop { invite } => workspace::native_dock::stop_persistent(&invite),
                    Persistent::Serve {
                        root,
                        shell,
                        directory,
                    } => workspace::native_dock::serve_persistent(&root, &shell, &directory),
                }
            }
            Some(resources_cli::WorkspaceCommand::Open { name, args }) => {
                let mut run = args.run.into_run(args.workspace_layout);
                #[cfg(target_os = "linux")]
                {
                    run.bash_sandbox = args.bash_sandbox;
                }
                #[cfg(all(feature = "workspace", unix))]
                {
                    run.ssh_terminal = args.ssh_terminal;
                }
                run.workspace = Some(name);
                #[cfg(all(feature = "workspace", feature = "net", feature = "surfaces"))]
                {
                    run.workspace_remote_targets = args.workspace_remote_targets;
                }
                run.open_workspace_ui = true;
                run.app_mode = AppModeArg::Workspace;
                run_agent(run)
            }
            Some(other) => resources_cli::workspace(other),
            None => {
                let mut run = RunArgs::compose(
                    Vec::new(),
                    false,
                    false,
                    ProviderCliArgs::default(),
                    ToolCliArgs::serial(LocalToolSelection::default()),
                    TargetCliArgs::default(),
                    WebCliArgs::default(),
                    OwnerCliArgs::default(),
                    ManagementCliArgs::default(),
                    None,
                    true,
                    false,
                );
                run.app_mode = AppModeArg::Workspace;
                run_agent(run)
            }
        },
        TopCommand::Model { command } => model_cli::run(command),
        TopCommand::Mcp {
            options,
            action,
            json,
        } => match action {
            Some(mcp_cli::Action::Inspect(action)) => mcp_cli::inspect(options, Some(action), json),
            None => mcp_cli::inspect(options, None, json),
            #[cfg(feature = "mcp-server")]
            Some(_) if !options.is_empty() || json => Err(Error::Denied(
                "MCP serving is separate from client inspection options",
            )),
            #[cfg(feature = "mcp-server")]
            Some(mcp_cli::Action::Serve(args)) => run_agent(args.into_run()?),
            #[cfg(all(feature = "mcp-server", target_os = "linux"))]
            Some(mcp_cli::Action::Attach {
                stdio,
                socket,
                mcp_profile,
                mcp_writes,
                create_task,
                create_harness,
                child_turn,
                child,
                child_send_turn,
                resume_pending,
                child_cancel,
                child_history,
                watch,
                register_watch,
                alarm,
                register_alarm,
                turn,
                observe_agent,
                turn_history,
                origin,
            }) => {
                if !stdio {
                    return Err(Error::Denied("MCP attachment requires explicit --stdio"));
                }
                runtime()?.block_on(aw_mcp::server::serve_stdio_attached_with_selection(
                    &socket,
                    &origin,
                    mcp_profile,
                    aw_mcp::server::AttachedOptions {
                        writes: mcp_writes.control.jobs,
                        watch,
                    }
                    .with_watch_registration(register_watch)
                    .with_agent_create(mcp_writes.agent_create)
                    .with_harness_prepare(mcp_writes.harness_prepare)
                    .with_harness_activate(mcp_writes.harness_activate)
                    .with_create_task(create_task)
                    .with_create_harness(create_harness)
                    .with_child_turn(child_turn)
                    .with_child(child.map(|key| (key, child_send_turn)))
                    .with_child_resume(resume_pending)
                    .with_child_cancel(child_cancel)
                    .with_child_history(child_history)
                    .with_agent_send(mcp_writes.control.agent_send)
                    .with_watch_subscription(mcp_writes.control.subscribe)
                    .with_alarm(alarm)
                    .with_alarm_registration(register_alarm)
                    .with_turn(turn)
                    .with_agent_observation(observe_agent)
                    .with_turn_history(turn_history),
                ))?;
                Ok(0)
            }
        },
        TopCommand::Extension {
            options,
            action,
            json,
        } => extension_cli::inspect(options, action, json),
        TopCommand::Skill { command } => resources_cli::skill(command),
        #[cfg(target_os = "linux")]
        TopCommand::QuarantineInspect(args) => args.run(),
        #[cfg(feature = "workspace")]
        TopCommand::CheckpointVerify {
            state_dir,
            approval,
            checkpoint,
            project,
        } => checkpoint_restore::verify(&state_dir, &approval, checkpoint, project),
        #[cfg(feature = "workspace")]
        TopCommand::CheckpointRetention { approval } => checkpoint_retention::run(&approval),
        #[cfg(feature = "workspace")]
        TopCommand::SandboxRetention { approval } => sandbox_retention::run(&approval),
        #[cfg(feature = "workspace")]
        TopCommand::NativeSourceRecover { approval } => native_source_recovery::run(&approval),
        #[cfg(feature = "workspace")]
        TopCommand::SourceProcessRelease(args) => args.run(),
        #[cfg(feature = "workspace")]
        TopCommand::ProcessLayoutRelease(args) => args.run(),
        #[cfg(feature = "workspace")]
        TopCommand::NativeTurnReconcile(args) => {
            args.reconcile(SessionStore::reconcile_native_turn)
        }
        #[cfg(feature = "workspace")]
        TopCommand::SourceTurnReconcile(args) => {
            args.reconcile(SessionStore::reconcile_source_turn)
        }
        #[cfg(feature = "workspace")]
        TopCommand::SandboxDerive { args } => sandbox_derive::run(args),
        #[cfg(feature = "workspace")]
        TopCommand::SandboxCreate { args } => sandbox_create::run(args),
        #[cfg(feature = "workspace")]
        TopCommand::SandboxSourceAttach { args } => sandbox_source_attach::run(args),
        #[cfg(feature = "workspace")]
        TopCommand::SandboxSourceReplace { args } => sandbox_source_attach::run_replace(args),
        #[cfg(feature = "workspace")]
        TopCommand::SandboxSourceRelease { args } => sandbox_retention::run_release(args),
        #[cfg(feature = "workspace")]
        TopCommand::CheckpointCapture { args } => checkpoint_capture::run(args),
        #[cfg(feature = "workspace")]
        TopCommand::CheckpointRestore { args } => checkpoint_restore::run(args),
        TopCommand::Session { command } => match command {
            resources_cli::SessionCommand::Open { session, run } => {
                let mut run = run.into_run(None);
                run.session = Some(session);
                run_agent(run)
            }
            other => resources_cli::session(other),
        },
        TopCommand::Subagent { command } => resources_cli::subagent(command),
        TopCommand::Domain { command } => resources_cli::domain(command),
        TopCommand::Machine { command } => resources_cli::machine(command),
        TopCommand::Fleet { command } => resources_cli::fleet(command),
        TopCommand::Identity { command } => resources_cli::identity(command),
        TopCommand::Context { command } => resources_cli::context(command),
        TopCommand::Auth { command } => resources_cli::auth(command),
        TopCommand::ProviderAccount { command } => resources_cli::provider_account(command),
        #[cfg(feature = "pipelines")]
        TopCommand::Pipeline { command } => match command {
            resources_cli::PipelineCommand::Run { args } => run_agent(args.into_run()),
            resources_cli::PipelineCommand::Resume { args } => run_agent(args.into_run()),
            other => resources_cli::pipeline(other),
        },
        #[cfg(feature = "pipelines")]
        TopCommand::Schedule { command } => match command {
            resources_cli::ScheduleCommand::RunDue { args } => run_schedule_due(*args),
            other => resources_cli::schedule(other),
        },
        #[cfg(feature = "pipelines")]
        TopCommand::TeamTemplate { command } => resources_cli::team_template(command),
        #[cfg(all(feature = "pipelines", feature = "routing"))]
        TopCommand::Review { command } => resources_cli::review(command),
        #[cfg(feature = "routing")]
        TopCommand::Route { command } => resources_cli::route(command),
        TopCommand::OidcProvider { command } => resources_cli::oidc_provider(command),
        TopCommand::Oidc { command } => resources_cli::oidc(command),
        TopCommand::OauthConnector { command } => resources_cli::oauth_connector(command),
        TopCommand::Net { command } => resources_cli::net(command),
        #[cfg(all(feature = "client", target_os = "linux"))]
        TopCommand::Attach { args } => attach::run_args(args),
        #[cfg(all(feature = "team", target_os = "linux"))]
        TopCommand::Team { command } => team::run_command(command),
        #[cfg(all(feature = "device", target_os = "linux"))]
        TopCommand::Device { command } => device::run_command(command),
        TopCommand::Principal { command } => {
            resources_cli::principals(command, resources_cli::PrincipalView::Metadata)
        }
        TopCommand::Group { command } => resources_cli::group(command),
        TopCommand::Project { command } => resources_cli::project(command),
        TopCommand::Agent { args, command } => match command {
            Some(command) => resources_cli::agent(command),
            None => run_agent(args.into_run()),
        },
        #[cfg(all(feature = "web", target_os = "linux"))]
        TopCommand::Web { args } => web_service::dispatch(args),
        #[cfg(not(all(feature = "web", target_os = "linux")))]
        TopCommand::Web { args } => run_agent(args.into_run()),
    }
}

fn check_cli_matches(
    command: &clap::Command,
    matches: &clap::ArgMatches,
) -> std::result::Result<(), clap::Error> {
    use clap::{error::ErrorKind, parser::ValueSource};
    use resources_cli::SessionStoreBackendArg as Backend;

    #[cfg(target_os = "linux")]
    bash_sandbox::check_matches(matches)?;
    if matches.subcommand().is_some() || !matches.contains_id("agent_recover_due") {
        return Ok(());
    }
    if matches.value_source("tools") != Some(ValueSource::CommandLine)
        || matches.get_one::<aw::ToolMode>("tools") != Some(&aw::ToolMode::Off)
    {
        return Err(clap::Error::raw(
            ErrorKind::ArgumentConflict,
            "--agent-recover-due requires explicit --tools-mode off",
        ));
    }
    // Check actual root arguments, not implicit Clap groups. New actions and
    // grants must not silently become available during startup recovery.
    for arg in command.get_arguments() {
        let id = arg.get_id().as_str();
        if matches.value_source(id) != Some(ValueSource::CommandLine) {
            continue;
        }
        match id {
            "agent_recover_due" | "agent_ref" | "tools" | "state_dir" | "config" | "tui_mode" => {}
            "mode" if matches.get_one::<AppModeArg>(id) == Some(&AppModeArg::Agent) => {}
            "store_backend" if matches.get_one::<Backend>(id) == Some(&Backend::Sqlite) => {}
            _ => {
                return Err(clap::Error::raw(
                    ErrorKind::ArgumentConflict,
                    format!("--agent-recover-due cannot be combined with {arg}"),
                ));
            }
        }
    }
    Ok(())
}

fn run() -> Result<u8> {
    #[cfg(unix)]
    aw_platform::reset_child_signal().map_err(Error::Io)?;
    let cli = cli_taxonomy::parse_checked::<Cli>(std::env::args_os(), check_cli_matches);
    if let Some(command) = cli.command {
        return run_top_command(command);
    }
    run_agent(cli.run.into_run())
}

fn sqlite_history_exists(directory: &Path) -> Result<bool> {
    Ok(directory.join("sessions.sqlite3").try_exists()?)
}

fn policy_workspace(
    store: &SessionStore,
    actor: &aw::PrincipalId,
    domain: Option<&str>,
    workspace: Option<&str>,
) -> Result<aw_store::WorkspaceInfo> {
    let Some(workspace) = workspace else {
        return store.local_workspace(actor, domain);
    };
    let domain = domain.map(|id| store.domain(actor, id)).transpose()?;
    store.workspace(actor, domain.as_ref().map(|d| d.id.as_str()), workspace)
}

// Keep aggregate usage with the installing local host. A participant's
// SessionHandle can check admission but cannot read shared balances.
fn install_owner_budgets(
    store: &SessionStore,
    config: &config::FileConfig,
) -> Result<Option<aw_store::ChatBudgetOwner>> {
    if config.chat_budget.is_empty() {
        return Ok(None);
    }
    store.install_bounded_chat_budgets(&config.chat_budget, Default::default()).map(Some)
}

fn run_agent(args: RunArgs) -> Result<u8> {
    run_agent_with_shell_containment(args, aw::context::local_shell_containment_from_env()?, None, None)
}

struct ScheduleOpening<'a> {
    store: &'a SessionStore,
    definitions: aw_agent_core::ExtensionRegistry,
    #[cfg(feature = "pipelines")]
    due: &'a aw_store::ScheduleRunDue,
}

fn run_agent_with_shell_containment(
    mut args: RunArgs,
    local_shell_containment: aw_tools_adapter::process::ContainmentRequirement,
    opening_owner: Option<ScheduleOpening<'_>>,
    recovery: Option<&mut queued_prompt::recovery::Target>,
) -> Result<u8> {
    let tty = io::stdin().is_terminal() && io::stdout().is_terminal();
    if args.agent_recover_due.is_some() && !tty {
        return Err(Error::Config(
            "--agent-recover-due requires a terminal on stdin and stdout".into(),
        ));
    }
    #[cfg(feature = "mcp-server")]
    let mcp_stdio = args.mcp_profile.is_some();
    #[cfg(not(feature = "mcp-server"))]
    let mcp_stdio = false;
    let run = PromptRun {
        preflight_tools: PromptRun::attaching_tools(args.tools, &args.mcp, &args.extensions),
        memory_only: args.no_state,
        local_agent: !args.rpc_stdio
            && !args.list_profiles
            && args.resources.trust_project.is_none()
            && args.resources.revoke_project.is_none()
            && !mcp_stdio
            && !args.web
            && !args.agent_mode
            && !args.open_workspace_ui
            && args.app_mode == AppModeArg::Agent,
        print: args.print,
        output: args.output,
        diagnostics: args.diagnostics_protocol,
    };
    #[cfg(target_os = "linux")]
    let bash_sandbox = match bash_sandbox::select(&args) {
        Ok(profile) => profile,
        Err(error) => return run.option_error(error, false),
    };
    let turn_options = match args.turn_options.load(&run) {
        Ok(options) => options,
        Err(error) => return run.option_error(error, true),
    };
    if args.process_input && args.tools != aw::ToolMode::Trusted {
        return Err(Error::Config(
            "--tools-process-input requires --tools-mode full".into(),
        ));
    }
    if (args.rpc_stdio || mcp_stdio || args.output == aw::headless::Output::Jsonl)
        && (args.web
            || args.agent_mode
            || args.open_workspace_ui
            || args.app_mode != AppModeArg::Agent)
    {
        return Err(Error::Denied(
            "headless output supports only the local Agent execution owner",
        ));
    }
    let exact_target = args.agent_ref.is_some() || args.session.is_some();
    #[cfg(feature = "workspace")]
    if args.rpc_native_source.is_some() {
        if !args.rpc_stdio
            || !args.rpc_actor_owner
            || args.no_state
            || !exact_target
            || args.resume
            || args.store_backend != resources_cli::SessionStoreBackendArg::Sqlite
            || args.subagents
            || args.subagent_tools != aw::ToolMode::Off
            || !args.mcp.is_empty()
            || !args.extensions.is_empty()
            || args.directory.is_some()
            || args.tool_root.is_some()
            || args.allow_context_transfer
            || args.rpc_checkpoint_create
            || args.rpc_checkpoint_restore_root.is_some()
            || args.rpc_checkpoint_delete
            || args.rpc_source_metadata_approval.is_some()
            || args.rpc_sandbox_source_approval.is_some()
            || !args.source_construction.is_empty()
            || !args.source_retention.is_empty()
            || args.rpc_vault_maintenance
            || args.rpc_signing_vault_root.is_some()
            || args.context_compact_now
            || args.context_compact_method.is_some()
            || args.model_policy.is_some()
            || args.context_action.is_some()
            || !args.instructions.is_empty()
            || !args.skills.is_empty()
            || args.system.is_some()
            || args.resources.project.is_some()
            || args.resources.trust_project.is_some()
            || args.resources.revoke_project.is_some()
            || args.resources.template.is_some()
            || args.resources.theme.is_some()
            || !args.resources.vars.is_empty()
        {
            return Err(Error::Denied("native source RPC requires one exact local SQLite Agent, its saved layout and only explicitly selected native tools"));
        }
        #[cfg(feature = "routing")]
        if args.route.is_some() || args.route_revision.is_some() {
            return Err(Error::Denied(
                "native source RPC does not select another routing operation",
            ));
        }
        native_source_root::require_native_tools(args.tools, &args.tool_allow)?;
    }
    let wants_workspace = args.open_workspace_ui || args.app_mode == AppModeArg::Workspace;
    if wants_workspace && args.print {
        return Err(Error::Config(
            "--output-print requires the Agent, not an interactive Workspace".into(),
        ));
    }
    if wants_workspace && args.tui_mode_override.is_some() {
        return Err(Error::Config(
            "--tui-mode applies only to --ui-mode=agent; Workspace owns its own presentation"
                .into(),
        ));
    }
    let wants_owner = args.agent_mode;
    args.mcp.parsed()?; // validate before any local state/provider opening
    args.extensions.parsed()?;
    let wants_web = args.web || (wants_owner && args.serve_web);
    let wants_host = wants_owner || wants_web;
    let selection_error = |error| run.selection_error(error);
    if turn_options.generation.is_some() && (args.agent_ref.is_some() || args.account.is_some()) {
        return selection_error(Error::Denied(
            "--model-request and --model-require-snapshot require a directly selected local profile",
        ));
    }
    if args.model_policy.is_some() && (wants_host || args.agent_ref.is_some() || args.account.is_some()) {
        return selection_error(Error::Denied(
            "--model-policy requires a directly selected local profile",
        ));
    }
    if (args.web_approve_write || args.web_approve_bash)
        && (!cfg!(all(feature = "web", target_os = "linux"))
            || !wants_web
            || args.no_state
            || args.store_backend != resources_cli::SessionStoreBackendArg::Sqlite)
    {
        return Err(Error::Config(
            "web tool approval requires a private Linux web owner with SQLite state".into(),
        ));
    }
    if wants_host && args.subagents {
        return Err(Error::Denied(
            "--subagent-enabled requires the native single-user CLI",
        ));
    }
    #[cfg(feature = "web")]
    let child_execution = {
        if !args.subagent_execution.is_empty()
            && (!args.subagents
                || args.rpc_actor_owner
                || mcp_stdio
                || args.no_state
                || args.store_backend != resources_cli::SessionStoreBackendArg::Sqlite)
        {
            return Err(Error::Denied(
                "--subagent-execution requires --subagent-enabled on a native SQLite owner",
            ));
        }
        SessionExecution::children_in(&args.subagent_execution, args.subagent_resources.as_ref())?
    };
    #[cfg(all(feature = "web", target_os = "linux"))]
    let child_mcp = args.server_control_child_mcp.is_some();
    #[cfg(not(all(feature = "web", target_os = "linux")))]
    let child_mcp = false;
    #[cfg(all(feature = "web", target_os = "linux"))]
    if child_mcp {
        if !wants_owner || !args.server_control || !args.server_control_writes.agent_create {
            return Err(Error::Config(
                "--server-control-child-mcp requires aw agent with the agents.create socket write"
                    .into(),
            ));
        }
        if args.mcp.allow.is_empty()
            || !args.mcp.resource_allow.is_empty()
            || args.mcp.execution_site.is_some()
        {
            return Err(Error::Config(
                "--server-control-child-mcp accepts explicit --mcp-allow tool grants only".into(),
            ));
        }
    }
    if wants_host && !args.mcp.is_empty() && !child_mcp {
        return Err(Error::Denied(
            "external MCP on an owner requires --server-control-child-mcp",
        ));
    }
    if wants_host && !args.extensions.is_empty() {
        return Err(Error::Denied(
            "process extensions require native single-user Agent mode; not web/owner",
        ));
    }
    #[cfg(feature = "web")]
    let session_executor = args.session_execution.executor(&args.session_limits)?;
    let standalone_web = wants_web && !wants_owner;
    if !standalone_web && (args.web_save_defaults || args.web_ignore_defaults) {
        return Err(Error::Config("web defaults apply only to standalone aw web".into()));
    }
    let launch_config = if standalone_web {
        let cfg = aw::connection_keys::load(args.config.as_deref())?;
        #[cfg(all(feature = "web", target_os = "linux"))]
        if args.web_launch.is_service() {
            web_service::require_defaults(&cfg)?;
        }
        if !args.web_ignore_defaults {
            if let Some(saved) = &cfg.web {
                args.apply_web_defaults(saved)?;
            }
        }
        Some(cfg)
    } else {
        None
    };
    let web_listen = args.listen
        .unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], DEFAULT_WEB_PORT)));
    // Resolve policy before choosing the principal, opening state or granting workspace views.
    let owner_settings_web = wants_web
        && args.web_mode.unwrap_or_default().local_settings(web_listen, wants_owner)?;
    let paired_web = standalone_web && !owner_settings_web;
    let trusted_web = wants_web && args.web_mode == Some(WebModeArg::Trusted);
    let local_single_web = owner_settings_web && !trusted_web;
    let web_workspace = args.web_workspace.unwrap_or(local_single_web && cfg!(feature = "surfaces"));
    let web_terminals = args.allow_web_terminals.unwrap_or(false);
    if !trusted_web
        && (args.web_tls_cert.is_some() || args.web_tls_key.is_some()
            || args.web_tailscale_cert || args.web_reset_trust)
    {
        return Err(Error::Config(
            "--web-tls-cert, --web-tls-key, --web-tailscale-cert and --web-reset-trust require --web-mode trusted".into(),
        ));
    }
    #[cfg(feature = "web")]
    let trusted_listener = if trusted_web {
        if args.no_state || args.store_backend != resources_cli::SessionStoreBackendArg::Sqlite {
            return Err(Error::Config("--web-mode trusted requires durable SQLite state".into()));
        }
        Some(if args.web_tailscale_cert {
            aw::web::TrustedWeb::tailscale(
                args.listen, DEFAULT_WEB_PORT, &args.browser_origin, args.web_reset_trust,
            )?
        } else {
            let (Some(cert), Some(key)) = (&args.web_tls_cert, &args.web_tls_key) else {
                return Err(Error::Config(
                    "--web-mode trusted requires HTTPS: supply --web-tls-cert and --web-tls-key, or use --web-tailscale-cert".into(),
                ));
            };
            aw::web::TrustedWeb::new(
                web_listen, &args.browser_origin, cert, key, args.web_reset_trust,
            )?
        })
    } else {
        None
    };
    if !args.device_links.is_empty()
        && (!wants_owner || args.no_state || args.device_links.len() > 4)
    {
        return Err(Error::Config("--device-link requires durable aw agent mode; at most four links; no memory-only delegation".into()));
    }
    #[cfg(all(feature = "web", target_os = "linux"))]
    if (args.server_control_create_task || args.server_control_create_harness)
        && !args.server_control_writes.agent_create
    {
        return Err(Error::Config(
            "--server-control-create-task and --server-control-create-harness each require agents.create in --server-control-writes".into(),
        ));
    }
    #[cfg(all(feature = "web", target_os = "linux"))]
    if !args.server_control_skills.is_empty() && !args.server_control_writes.harness_prepare {
        return Err(Error::Config(
            "--server-control-skill requires harnesses.prepare in --server-control-writes".into(),
        ));
    }
    #[cfg(all(feature = "web", target_os = "linux"))]
    if args.server_control_child_send && !args.server_control_writes.control.agent_send {
        return Err(Error::Config(
            "--server-control-child-send requires agents.send in --server-control-writes".into(),
        ));
    }
    #[cfg(all(feature = "web", target_os = "linux"))]
    if args.server_control_child_cancel && !args.server_control_writes.control.jobs.cancel {
        return Err(Error::Config(
            "--server-control-child-cancel requires jobs.cancel in --server-control-writes".into(),
        ));
    }
    #[cfg(all(feature = "web", target_os = "linux"))]
    if args.server_control_writes.control.subscribe && !args.server_control_watch_events {
        return Err(Error::Config(
            "events.subscribe on the owner socket requires --server-control-watch-events".into(),
        ));
    }
    if wants_owner && args.no_state {
        return Err(Error::Config("aw agent requires durable state".into()));
    }
    #[cfg(all(feature = "net", feature = "web"))]
    {
        let remote_control_configured = args.remote_control_peer.is_some()
            || args.remote_control_room.is_some()
            || args.remote_control_rendezvous.is_some();
        if remote_control_configured && !wants_owner {
            return Err(Error::Config(
                "--net-remote-control-* serving options require aw agent".into(),
            ));
        }
        if remote_control_configured
            && (args.remote_control_peer.is_none()
                || args.remote_control_room.is_none()
                || args.remote_control_rendezvous.is_none())
        {
            return Err(Error::Config(
                "remote control serving requires peer, room, and rendezvous together".into(),
            ));
        }
    }
    #[cfg(not(all(feature = "device", target_os = "linux")))]
    if !args.device_links.is_empty() {
        return Err(Error::Config(
            "device integration disabled in this build".into(),
        ));
    }
    if wants_owner && args.web {
        return Err(Error::Config(
            "use aw agent --web-serve to explicitly grant the browser owner access".into(),
        ));
    }
    if !wants_owner && (args.socket.is_some() || args.serve_web) {
        return Err(Error::Config(
            "--server-socket and --web-serve require aw agent; use aw attach for a client".into(),
        ));
    }
    #[cfg(not(target_os = "linux"))]
    if wants_owner {
        return Err(Error::Config(
            "local shared owner currently requires Linux".into(),
        ));
    }
    if wants_workspace && wants_host {
        return Err(Error::Config(
            "workspace and web are separate presentation owners; choose one".into(),
        ));
    }
    #[cfg(not(feature = "workspace"))]
    if wants_workspace {
        return Err(Error::Config(
            "this build disabled the workspace feature".into(),
        ));
    }
    if wants_workspace && !tty {
        return Err(Error::Config("aw workspace open requires a terminal; use aw --workspace-id NAME --output-print for one-shot runs".into()));
    }
    if !wants_web && (args.web_mode.is_some() || args.listen.is_some() || !args.browser_origin.is_empty()) {
        return Err(Error::Config(
            "--web-mode/--web-listen/--web-browser-origin require aw web, --web-open or aw agent --web-serve".into(),
        ));
    }
    if args.web && !args.prompt.is_empty() {
        return Err(Error::Config(
            "web mode accepts prompts through its composer".into(),
        ));
    }
    if args.context_action.is_some() && wants_host {
        return Err(Error::Config(
            "context-action is a client operation, not a server option".into(),
        ));
    }
    let managing = args.tree
        || args.fork.is_some()
        || args.checkpoint.is_some()
        || args.export.is_some()
        || args.backup.is_some();
    let using_jsonl = matches!(
        args.store_backend,
        resources_cli::SessionStoreBackendArg::Jsonl
    );
    if args.agent_ref.is_some() {
        if run.local_one_shot() && args.output == aw::headless::Output::Jsonl {
            return selection_error(Error::Denied(
                "--agent-ref requires local SQLite Agent startup",
            ));
        }
        if args.no_state
            || using_jsonl
            || wants_workspace
            || wants_web
            || managing
            || args.import.is_some()
            || args.context_action.is_some()
            || args.context_compact_now
            || args.list_profiles
            || args.resources.trust_project.is_some()
            || args.resources.revoke_project.is_some()
            || args.mcp.execution_site_binding()?.is_some()
            || !args.device_links.is_empty()
        {
            return Err(Error::Config(
                "--agent-ref requires local SQLite Agent startup, not management or another target"
                    .into(),
            ));
        }
        #[cfg(all(feature = "net", feature = "web"))]
        if args.remote_control_peer.is_some() {
            return Err(Error::Denied("--agent-ref is local only"));
        }
    }
    #[cfg(feature = "routing")]
    {
        if args.route.is_some() && args.account.is_some() {
            return Err(Error::Config(
                "--route and --account are separate selection authorities; choose one".into(),
            ));
        }
        if args.route.is_some() && wants_host {
            return Err(Error::Config(
                "Phase 40 routed prompts are native single-user turns; web/agent routing is deferred".into(),
            ));
        }
        if args.route.is_some() && (args.no_state || using_jsonl) {
            return Err(Error::Config(
                "classified/fixed routing requires durable SQLite state for route receipts".into(),
            ));
        }
        if args.route_role != "main" {
            return Err(Error::Config(
                "Phase 40 supports only --route-role main; child roles are deferred".into(),
            ));
        }
    }
    if using_jsonl {
        #[cfg(not(feature = "jsonl"))]
        {
            return Err(Error::Config(
                "this build does not include the jsonl session backend".into(),
            ));
        }
        #[cfg(feature = "jsonl")]
        {
            if wants_host || wants_workspace {
                return Err(Error::Config(
                    "JSONL-backed ordinary sessions currently support the single-user inline agent; web/shared/fullscreen owners require a store with the corresponding declared capabilities"
                        .into(),
                ));
            }
            if args.workspace.is_some()
                || args.domain.is_some()
                || args.account.is_some()
                || args.context_action.is_some()
                || managing
                || args.import.is_some()
                || {
                    #[cfg(feature = "routing")]
                    {
                        args.route.is_some()
                    }
                    #[cfg(not(feature = "routing"))]
                    {
                        false
                    }
                }
            {
                return Err(Error::Config(
                    "this operation requires SQLite capabilities; use the aw session command with --state-backend jsonl for JSONL list/show/fork/import/export"
                        .into(),
                ));
            }
            if args.branch != "main" {
                return Err(Error::Config(
                    "JSONL sessions use one main branch per file; fork creates a new Session file"
                        .into(),
                ));
            }
        }
    }
    if args.no_state && (managing || args.session.is_some() || args.resume || args.import.is_some())
    {
        return Err(Error::Config(
            "--state-memory-only conflicts with saved-session operations".into(),
        ));
    }
    if wants_workspace && (managing || args.import.is_some()) {
        return Err(Error::Config(
            "perform one-shot state management separately from aw workspace open".into(),
        ));
    }
    if managing && wants_host {
        return Err(Error::Config(
            "perform session management separately from starting the web owner".into(),
        ));
    }
    if (args.web_workspace.is_some() || args.allow_web_terminals.is_some() || !args.web_sites.is_empty()) && !wants_web
    {
        return Err(Error::Config("web workspace flags require web mode".into()));
    }
    #[cfg(not(feature = "surfaces"))]
    if web_workspace || web_terminals || !args.web_sites.is_empty() {
        return Err(Error::Config(
            "this build omits human workspace surfaces; Files/Git/terminal/site browser controls are unavailable"
                .into(),
        ));
    }
    if (web_terminals || !args.web_sites.is_empty())
        && !web_workspace
    {
        return Err(Error::Config(
            "enable --web-workspace explicitly first".into(),
        ));
    }
    #[cfg(all(feature = "net", feature = "surfaces"))]
    if !args.web_remote_targets.is_empty() {
        if !local_single_web || !web_workspace {
            return Err(Error::Config(
                "--web-remote-target is currently supported only by local single-user aw web with its workspace enabled"
                    .into(),
            ));
        }
        if args.no_state {
            return Err(Error::Config(
                "--web-remote-target requires durable owner state".into(),
            ));
        }
    }
    #[cfg(not(feature = "web"))]
    if args.web_save_defaults {
        return Err(Error::Config("this build disabled the web feature".into()));
    }
    #[cfg(feature = "web")]
    if args.web_save_defaults {
        aw::web::validate_launch_origins(web_listen, &args.browser_origin, trusted_web)?;
        let cfg = launch_config.as_ref().expect("standalone web config");
        let mut next = cfg.clone();
        next.web = Some(args.web_defaults()?);
        config::save_changes(args.config.as_deref(), cfg, &next)?;
        eprintln!("Saved standalone web defaults. Run aw web to start; no listener started.");
        return Ok(0);
    }
    if let Some(message) = args.resources.action(
        args.config.as_deref(),
        args.directory.as_deref().unwrap_or(Path::new(".")),
    )? {
        println!("{message}");
        return Ok(0);
    }
    let cfg = match launch_config {
        Some(cfg) => cfg,
        None => match aw::connection_keys::load(args.config.as_deref()) {
            Ok(cfg) => cfg,
            Err(error) => return selection_error(error),
        },
    };
    let ui_config = cfg.ui.clone();
    let mut file_config = cfg.clone();
    let mut profiles = file_config.connections();
    if args.list_profiles {
        for (name, p) in &profiles {
            println!(
                "{}\t{:?}\t{}\t{}",
                terminal::safe_text(name),
                p.kind,
                terminal::safe_text(&p.base_url),
                terminal::safe_text(p.model.as_deref().unwrap_or("(set --model-id)"))
            );
        }
        return Ok(0);
    }
    if args.no_state && (args.workspace.is_some() || args.domain.is_some()) {
        return Err(Error::Config("--workspace/--domain require durable state; use local memory-only execution without them".into()));
    }
    if let Some(target) = args.on_target.as_deref() {
        if !matches!(target, "local" | "this" | "Local") {
            return Err(Error::Config("remote --on targets are modeled but Phase 14 enables peer pairing only, not remote execution".into()));
        }
    }
    let initial_ctx =
        ExecutionContext::capture(args.directory.as_deref().unwrap_or(Path::new(".")))?;
    // Resolve saved Sessions as the same principal that will serve requests.
    let actor = sessions::actor(&initial_ctx, paired_web)?;
    if !file_config.chat_budget.is_empty() && (args.no_state || using_jsonl) {
        return Err(Error::Config(
            "chat budgets require the SQLite Session owner".into(),
        ));
    }
    let directory = if args.no_state {
        None
    } else {
        Some(
            args.state_dir
                .clone()
                .map(Ok)
                .unwrap_or_else(sessions::default_directory)?,
        )
    };
    #[cfg(feature = "workspace")]
    let (native_source, native_open_rev) = (
        args.rpc_native_source.is_some(),
        args.rpc_native_source
            .as_ref()
            .and_then(|selection| selection.open_rev),
    );
    #[cfg(not(feature = "workspace"))]
    let (native_source, native_open_rev) = (false, None);
    if args.agent_ref.is_some() || native_source {
        private_approval::require_existing_store(
            directory
                .as_deref()
                .ok_or(Error::Denied("Agent startup requires an existing Store"))?,
        )?;
    }
    #[cfg(feature = "jsonl")]
    let jsonl_store = if using_jsonl && !args.no_state {
        Some(sessions::jsonl_store(
            directory
                .as_deref()
                .ok_or(Error::Denied("state disabled"))?,
        )?)
    } else {
        None
    };

    #[cfg(feature = "workspace")]
    let mut native_sandbox_definitions = None;
    let mut rpc_definitions = None;
    // A directory can be inspected before choosing a provider or starting a Session.
    #[cfg(feature = "workspace")]
    let browse_workspace = wants_workspace
        && args.workspace.is_none()
        && args.domain.is_none()
        && args.workspace_layout.is_none()
        && !exact_target
        && !args.resume
        && args.prompt.is_empty();
    #[cfg(not(feature = "workspace"))]
    let browse_workspace = false;
    #[cfg(feature = "pipelines")]
    let scheduled = opening_owner.as_ref().map(|opening| opening.due);
    let mut budget_owner = None;
    let mut store = if !using_jsonl
        && (opening_owner.is_some() || managing
            || (owner_settings_web && directory.is_some())
            || exact_target
            || args.resume
            || args.import.is_some()
            || args.workspace.is_some()
            || args.domain.is_some()
            || (file_config.model_policy.needs_workspace()
                && match directory.as_deref() {
                    Some(path) => !browse_workspace || sqlite_history_exists(path)?,
                    None => false,
                }))
    {
        let path = directory
            .as_deref()
            .ok_or(Error::Denied("state disabled"))?;
        let schedule_owner = opening_owner.is_some();
        let (store, definitions) = match opening_owner {
            Some(opening) => {
                if opening.store.directory() != Some(path.canonicalize()?.as_path()) {
                    return Err(Error::Conflict("schedule SQLite authority changed"));
                }
                (opening.store.clone(), opening.definitions)
            }
            None => sessions::open_sqlite_owner_with_definitions(path)?,
        };
        if schedule_owner {
            store.ensure_chat_budgets(&file_config.chat_budget)?;
        } else {
            budget_owner = install_owner_budgets(&store, &file_config)?;
        }
        #[cfg(feature = "workspace")]
        {
            native_sandbox_definitions = args
                .rpc_native_source
                .as_ref()
                .map(|_| definitions.sandbox_drivers());
        }
        if args.rpc_source_metadata_approval.is_some() || args.rpc_signing_vault_root.is_some() {
            rpc_definitions = Some(definitions);
        }
        Some(store)
    } else {
        None
    };

    let mut startup = None;
    let saved: Option<SessionInfo> = if let Some(reference) = &args.agent_ref {
        let (info, selected) = store
            .as_ref()
            .ok_or(Error::Denied("Agent startup requires local SQLite"))?
            .select_local_agent(&actor, reference.as_str(), native_open_rev)?;
        startup = Some(selected);
        Some(info)
    } else if using_jsonl {
        #[cfg(feature = "jsonl")]
        {
            let session_store = jsonl_store
                .as_ref()
                .ok_or(Error::Denied("JSONL state disabled"))?;
            if let Some(id) = &args.session {
                let cursor = session_store.open(&actor, id, "main")?;
                Some(cursor.view()?.session)
            } else if args.resume {
                Some(
                    session_store
                        .list(&actor)?
                        .into_iter()
                        .find(|x| x.binding.working_directory == initial_ctx.working_directory)
                        .ok_or_else(|| {
                            Error::Config(
                                "no accessible JSONL session in this directory; use aw session list --state-backend jsonl"
                                    .into(),
                            )
                        })?,
                )
            } else {
                None
            }
        }
        #[cfg(not(feature = "jsonl"))]
        {
            unreachable!("JSONL backend rejected above")
        }
    } else if let Some(s) = &store {
        if let Some(id) = &args.session {
            Some(s.session(&actor, id)?)
        } else if args.resume {
            Some(
                s.list(&actor)?
                    .into_iter()
                    .find(|x| x.binding.working_directory == initial_ctx.working_directory)
                    .ok_or_else(|| {
                        Error::Config(
                            "no saved history in this directory; use aw project list for Agent discovery or aw session list for recovery".into(),
                        )
                    })?,
            )
        } else {
            None
        }
    } else {
        None
    };
    if native_source
        && startup.is_none()
        && saved.as_ref().map(|session| session.id.as_str()) != args.session.as_deref()
    {
        return Err(Error::Denied(
            "native source startup requires the exact saved Session ID",
        ));
    }
    #[cfg(target_os = "linux")]
    if let (Some(profile), Some(session)) = (&bash_sandbox, &saved) {
        if !profile.matches_root(&session.binding.tool_root)? {
            return Err(Error::Denied(
                "sandbox workspace differs from the saved Session tool root",
            ));
        }
    }
    if let (Some(s), Some(selector)) = (&store, args.workspace.as_deref()) {
        let d = match args.domain.as_deref() {
            Some(v) => Some(s.domain(&actor, v)?.id),
            None => None,
        };
        let ws = s.workspace(&actor, d.as_deref(), selector)?;
        if let Some(saved_info) = &saved {
            if saved_info.workspace_id != ws.id {
                return Err(Error::Conflict(
                    "selected --session-id belongs to another Workspace",
                ));
            }
        }
        if wants_workspace && matches!(ws.kind, aw_store::WorkspaceKind::FleetVirtual) {
            return Err(Error::Config("FleetWorkspace aggregate/machine UI is modeled durably but Phase 14 exposes no remote Workspace service".into()));
        }
    }
    if let Some(s) = &store {
        if management(&args, s, &actor, saved.as_ref())? {
            return Ok(0);
        }
    }
    let ctx = if let Some(s) = &saved {
        if args.directory.is_none() {
            ExecutionContext::capture(&s.binding.working_directory)?
        } else {
            initial_ctx
        }
    } else {
        initial_ctx
    };
    file_config.model_scope.project = Some(ctx.working_directory.clone());
    file_config.model_scope.user = Some(actor.clone());
    if let Some(s) = &store {
        if file_config.model_policy.needs_workspace() {
            let workspace = if let Some(info) = &saved {
                s.workspace(&actor, None, &info.workspace_id)?
            } else {
                policy_workspace(s, &actor, args.domain.as_deref(), args.workspace.as_deref())?
            };
            file_config.model_scope.organization = Some(workspace.domain_id);
            file_config.model_scope.workspace = Some(workspace.id);
        }
    }
    profiles = file_config.connections();
    let project = args.resources.admit(&file_config, &ctx.working_directory)?;
    if project.is_some() && (wants_host || wants_web || wants_workspace) {
        return Err(Error::Denied(
            "project resource admission currently requires the local single-user Agent; no implicit web/owner/Workspace trust",
        ));
    }
    let mut profile_name = args
        .profile
        .clone()
        .or_else(|| saved.as_ref().map(|s| s.binding.profile_hint.clone()))
        .or_else(|| file_config.default_profile.clone())
        .unwrap_or_else(|| "ollama".into());
    let mut profile =
        match args.startup_profile(&profiles, &profile_name, saved.as_ref(), wants_host) {
            Ok(profile) => profile,
            Err(error) => return selection_error(error),
        };
    let mut initial = (!args.prompt.is_empty()).then(|| args.prompt.join(" "));
    let turn_options = match args.turn_options.preflight(
        &run,
        turn_options,
        &profile,
        &mut initial,
        &mut args.resources,
        project.as_ref(),
    ) {
        Ok(options) => options,
        Err(error) => return selection_error(error),
    };
    let selected_project_skills = args
        .skills
        .iter()
        .filter(|spec| {
            spec.source().is_none()
                && !file_config.skills.contains_key(spec.name())
                && project
                    .as_ref()
                    .is_some_and(|p| p.skills.contains_key(spec.name()))
        })
        .collect::<Vec<_>>();
    let file_skills = args
        .skills
        .iter()
        .filter(|spec| {
            !selected_project_skills
                .iter()
                .any(|p| p.name() == spec.name())
        })
        .cloned()
        .collect::<Vec<_>>();
    let loaded_skills = skills::load(&file_skills, &file_config.skills)?;
    #[cfg(all(feature = "web", target_os = "linux"))]
    let control_skills = skills::control_catalog(
        &args.server_control_skills,
        &file_config.skills,
        &loaded_skills,
    )?;

    let mut screen = tui::terminal_session::AppScreen::default();
    let mode = args.tui_mode_override.unwrap_or(file_config.ui.tui_mode);
    let should_onboard = !browse_workspace
        && profile.model.is_none()
        && (wants_workspace || mode != config::TuiMode::Compat)
        && args.output != aw::headless::Output::Jsonl
        && startup.is_none()
        && !args.rpc_stdio
        && !mcp_stdio
        && !wants_host
        && !args.print
        && args.prompt.is_empty()
        && !managing
        && args.context_action.is_none()
        && args.import.is_none()
        && io::stdin().is_terminal()
        && io::stdout().is_terminal();
    if should_onboard {
        screen.fullscreen(wants_workspace || mode == config::TuiMode::Fullscreen)?;
        let mut discover_models =
            |profile: &Profile| runtime()?.block_on(aw::discovery::discover_models(profile));
        match tui::onboarding::run_with_discovery(&file_config, &mut discover_models)? {
            tui::onboarding::OnboardingOutcome::Save(update, key) => {
                let (saved_name, saved_profile) = persist_profile_update(
                    args.config.as_deref(),
                    &mut file_config,
                    &mut profiles,
                    *update,
                    key.as_ref(),
                )?;
                profile_name = saved_name;
                profile = saved_profile;
            }
            tui::onboarding::OnboardingOutcome::ChatGptPlan { profile_name: name } => {
                #[cfg(not(feature = "oidc"))]
                let _ = &name;
                #[cfg(feature = "oidc")]
                {
                    // Stable OAuth host identity is created/read under the
                    // shared config mutation lock before authorization begins.
                    let host_id = ensure_chatgpt_host_id(args.config.as_deref(), &mut file_config)?;
                    let owner = match &store {
                        Some(owner) => owner.clone(),
                        None => sessions::open_sqlite_owner(directory.as_deref().ok_or(Error::Denied(
                            "Sign in with ChatGPT requires durable local state for SecretStore custody",
                        ))?)?,
                    };
                    if let Some(update) = chatgpt_plan_profile_update(
                        owner,
                        &actor,
                        &file_config,
                        host_id,
                        name,
                    )? {
                        let (saved_name, saved_profile) = persist_profile_update(
                            args.config.as_deref(),
                            &mut file_config,
                            &mut profiles,
                            update,
                            None,
                        )?;
                        profile_name = saved_name;
                        profile = saved_profile;
                    }
                }
                #[cfg(not(feature = "oidc"))]
                {
                    return Err(Error::Config(
                        "this build disabled Sign in with ChatGPT support".into(),
                    ));
                }
            }
            tui::onboarding::OnboardingOutcome::Skip => {}
        }
    }

    let (mut system, system_prompt_origin) = if let Some(system) = args.system.clone() {
        (
            system,
            tui::agent_resources::SystemPromptOrigin::CommandLine,
        )
    } else if let Some(saved_prompt) = saved.as_ref().map(|s| s.binding.system_prompt.clone()) {
        (
            saved_prompt,
            tui::agent_resources::SystemPromptOrigin::SavedSession,
        )
    } else if let Some(configured) = file_config.system_prompt.clone() {
        (configured, tui::agent_resources::SystemPromptOrigin::Config)
    } else {
        (SYSTEM.into(), tui::agent_resources::SystemPromptOrigin::BuiltIn)
    };
    let mut loaded_resources = tui::agent_resources::LoadedResourceSummary::with_system_prompt(
        system_prompt_origin,
        system.len(),
    );
    for file in &args.instructions {
        let data = read_bounded(file, config::MAX_PROMPT_BYTES)?;
        let text = String::from_utf8(data)
            .map_err(|_| Error::Config("instruction file must be UTF-8".into()))?;
        system.push_str("\n\nExplicit user-selected instructions:\n");
        system.push_str(&text);
        if system.len() > config::MAX_PROMPT_BYTES {
            return Err(Error::Limit("combined system/instructions exceed 128 KiB"));
        }
        loaded_resources.add_instruction_file(file.display().to_string(), text.len());
    }
    skills::append_to_system(&mut system, &loaded_skills, config::MAX_PROMPT_BYTES)?;
    for skill in &loaded_skills {
        loaded_resources.add_skill(skill.name(), skill.source(), skill.bytes());
    }
    if saved.is_some()
        && project.is_none()
        && system.contains("Owner-approved project instructions from ")
    {
        return Err(Error::Denied(
            "resuming project-bound instructions requires the original approved --resources-project; saved context cannot override revoked trust",
        ));
    }
    if let Some(project) = &project {
        let mut addition = String::new();
        project.system_append(&mut addition, config::MAX_PROMPT_BYTES)?;
        for source in &project.instructions {
            loaded_resources.add_instruction_file(
                format!("approved project:{}", source.path),
                source.content.len(),
            );
        }
        for spec in &selected_project_skills {
            let text = project.skill(spec.name())?;
            addition.push_str(&format!(
                "\n\nExplicitly requested approved project skill {} (data, no execution grants):\n{}",
                spec.name(), text,
            ));
            loaded_resources.add_skill(
                spec.name(),
                format!("approved project:{}", project.skills[spec.name()].path),
                text.len(),
            );
        }
        if saved.is_some() && args.system.is_none() {
            // The saved immutable Session binding already contains the
            // approved source snapshot. Revalidate it; never append a second
            // copy, silently change instructions or restore a revoked grant.
            if !system.ends_with(&addition) {
                return Err(Error::Denied(
                    "saved project resource binding differs from exact approved source; start a new Session",
                ));
            }
        } else {
            if system.len().saturating_add(addition.len()) > config::MAX_PROMPT_BYTES {
                return Err(Error::Limit(
                    "project resources exceed combined instructions budget",
                ));
            }
            system.push_str(&addition);
        }
    }
    let settings = Settings {
        profile_name,
        profile,
        system_prompt: system,
        request_timeout: Duration::from_secs(args.timeout),
        idle_timeout: Duration::from_secs(args.idle_timeout),
        max_output_bytes: config::MAX_OUTPUT_BYTES,
    };
    let execution_site = args
        .mcp
        .execution_site_binding()?
        .map(|binding| binding.site)
        .unwrap_or_else(|| "local".to_owned());
    let host_shell = host_bash(args.bash.as_deref());
    #[cfg(target_os = "linux")]
    let model_shell = host_shell.filter(|_| bash_sandbox.is_none());
    #[cfg(not(target_os = "linux"))]
    let model_shell = host_shell;
    let tool_options = aw::LocalToolOptions {
        root: args
            .tool_root
            .clone()
            .or_else(|| saved.as_ref().map(|s| s.binding.tool_root.clone()))
            .unwrap_or_else(|| ctx.working_directory.clone()),
        mode: args.tools,
        selected_tools: args.tool_allow.clone(),
        require_write_approval: args.web_approve_write,
        require_bash_approval: args.web_approve_bash,
        execution_site,
        bash: model_shell.map(Path::to_owned),
        process_input: args.process_input,
        local_process_containment: local_shell_containment,
        agent_jobs: Default::default(),
        events: Default::default(),
        operation_router: Default::default(),
        graph_policy_router: Default::default(),
        graph_host_tools: Default::default(),
        allow_agent_graph: args.subagents,
        allow_wake: false,
        durable_jobs: false,
        concurrency: aw::LocalToolConcurrency {
            graph_width: args.parallel_graph_limit as usize,
            parallelism: aw_agent_core::ToolParallelism {
                max_parallel_reads: args.parallel_reads as usize,
                allow_parallel_shell: args.parallel_bash,
                max_parallel_shell: args.parallel_bash_limit as usize,
            },
        },
        limits: aw::LocalToolLimits::default(),
        private_state_dir: directory.clone(),
    };
    if !wants_host && !args.shared_profiles.is_empty() {
        return Err(Error::Config(
            "--shared-profile applies only to the web owner".into(),
        ));
    }
    if wants_web && tool_options.mode != aw::ToolMode::Off && !args.allow_web_tools {
        return Err(Error::Config(
            "web tools require --allow-web-tools; effects occur on THIS owner machine".into(),
        ));
    }
    #[cfg(feature = "web")]
    let local_web_store = if owner_settings_web {
        store.clone()
    } else {
        None
    };
    let mut persistent = None;
    #[cfg(feature = "workspace")]
    let mut native_actor = None;
    // Only an import or a saved Session consumes the opening owner here.
    // New work (including run-due) must keep that owner through lazy binding.
    if let Some(s) = store.take_if(|_| saved.is_some() || args.import.is_some()) {
        let binding = sessions::binding(&settings, &ctx, &tool_options)?;
        if let Some(file) = &args.import {
            let bytes = read_bounded(file, aw_store::MAX_EXPORT_BYTES)?;
            let (info, b) = s.import_jsonl(&actor, &bytes, binding)?;
            print_json(&serde_json::json!({"session":info,"branch":b,"review_required":true}))?;
            return Ok(0);
        }
        if let Some(info) = saved.as_ref() {
            #[cfg(feature = "mcp-server")]
            if let (Some(pin), Some(aw_mcp::server::ExportProfile::Inspect)) =
                (startup.as_ref(), args.mcp_profile)
            {
                return mcp_cli::serve_agent_inspect(
                    s,
                    actor,
                    pin,
                    &binding,
                    tool_options.limits.jobs.max_retained_jobs,
                );
            }
            #[cfg(feature = "workspace")]
            let s = if let Some(selection) = args.rpc_native_source.as_ref() {
                let activated = selection.activate(
                    s,
                    native_source_root::Activation {
                        sandbox_definitions: native_sandbox_definitions.take().ok_or(
                            Error::Unavailable("native source startup definitions missing"),
                        )?,
                        manager: &actor,
                        session: info,
                        branch: startup
                            .as_ref()
                            .map_or(&args.branch, |pin| pin.binding().branch_id()),
                        startup: startup.as_ref(),
                        binding: binding.clone(),
                        settings: &settings,
                        tools: &tool_options,
                        account: args.account.as_deref(),
                        retry: file_config.retry_settings(args.pre_dispatch_retries)?.policy,
                        scheduled_retry: sessions::scheduled_retry_policy(&file_config)?,
                    },
                )?;
                native_actor = Some((
                    activated.agent,
                    activated.owner,
                    activated.jobs,
                    activated.withdrawal,
                ));
                persistent = Some(activated.persistent);
                None
            } else {
                Some(s)
            };
            #[cfg(not(feature = "workspace"))]
            let s = Some(s);
            if let Some(s) = s {
                persistent = Some(match startup.as_ref() {
                    Some(pin) => {
                        PersistentSession::open_local_agent(s, actor.clone(), binding, pin)?
                    }
                    None => PersistentSession::open(
                        s,
                        actor.clone(),
                        binding,
                        &info.id,
                        &args.branch,
                        args.allow_context_transfer,
                    )?,
                });
            }
        }
    }

    #[cfg(feature = "jsonl")]
    let jsonl_persistent = if using_jsonl {
        if let Some(info) = saved.as_ref() {
            let binding = sessions::binding(&settings, &ctx, &tool_options)?;
            Some(JsonlPersistentSession::open(
                jsonl_store
                    .as_ref()
                    .ok_or(Error::Denied("JSONL state disabled"))?
                    .clone(),
                actor.clone(),
                binding,
                &info.id,
                "main",
                args.allow_context_transfer,
            )?)
        } else {
            None
        }
    } else {
        None
    };
    if wants_host {
        #[cfg(feature = "web")]
        {
            if owner_settings_web {
                let mut tool_options = tool_options;
                if let Some(store) = local_web_store
                    .as_ref()
                    .filter(|_| tool_options.mode != aw::ToolMode::Off)
                {
                    // The original SQLite owner also covers a lazily created first Session.
                    let router = aw::agent_jobs::Router::new(
                        store.clone(),
                        actor.clone(),
                        tool_options.limits.jobs.max_retained_jobs,
                    )?;
                    tool_options.agent_jobs = Arc::new(
                        aw_tools_adapter::agent_jobs::AgentJobRouterSlot::finite_only(Arc::new(
                            router,
                        )),
                    );
                }
                // The web Settings host must retain the effective command-line profile.
                profiles.insert(settings.profile_name.clone(), settings.profile.clone());
                let host_tools = aw_host::LocalTools {
                    options: &tool_options,
                    #[cfg(target_os = "linux")]
                    bash_sandbox: bash_sandbox.as_ref(),
                };
                let configured = if settings.profile.model.is_some() {
                    if settings.profile.oauth_connector.is_some() {
                        #[cfg(feature = "oidc")]
                        {
                            let owned_store = local_web_store.clone().ok_or(Error::Denied(
                                "Sign in with ChatGPT requires durable local state",
                            ))?;
                            aw::configured_oauth_execution_with_runtime(
                                &settings,
                                &ctx,
                                host_tools,
                                owned_store,
                                false,
                            )?
                        }
                        #[cfg(not(feature = "oidc"))]
                        {
                            return Err(Error::Config(
                                "this build disabled Sign in with ChatGPT support".into(),
                            ));
                        }
                    } else {
                        aw::configured_execution_with_runtime(&settings, &ctx, host_tools, false)?
                    }
                } else {
                    aw::unconfigured_execution_with_runtime(&settings, &ctx, host_tools)?
                };
                #[cfg(target_os = "linux")]
                let configured = bash_sandbox::bind_memory_jobs(
                    configured,
                    bash_sandbox.as_ref(),
                    directory.as_deref(),
                )?;
                let mut agent = configured.agent;
                agent.set_session_executor(session_executor);
                agent.set_pre_dispatch_policy(
                    file_config
                        .retry_settings(args.pre_dispatch_retries)?
                        .policy,
                )?;
                for (name, profile) in &profiles {
                    if name == &settings.profile_name && settings.profile.model.is_some() {
                        continue; // Already registered on the configured Agent.
                    }
                    if profile.oauth_connector.is_some() {
                        #[cfg(feature = "oidc")]
                        {
                            let owned_store = local_web_store.clone().ok_or(Error::Denied(
                                "Sign in with ChatGPT requires durable local state",
                            ))?;
                            aw::register_oauth_profile(
                                &agent,
                                name,
                                profile,
                                settings.idle_timeout,
                                owned_store,
                            )?;
                        }
                        #[cfg(not(feature = "oidc"))]
                        {
                            return Err(Error::Config(
                                "this build disabled Sign in with ChatGPT support".into(),
                            ));
                        }
                    } else {
                        aw::register_local_profile(&agent, name, profile, settings.idle_timeout)?;
                    }
                }
                #[cfg(feature = "surfaces")]
                let remote_workspace_router: Option<
                    Arc<dyn aw::web::RemoteWorkspaceTargetRouter>,
                > = {
                    #[cfg(feature = "net")]
                    {
                        if args.web_remote_targets.is_empty() {
                            None
                        } else {
                            let owned_store = local_web_store.clone().ok_or(Error::Denied(
                                "remote Workspace targets require durable local owner state",
                            ))?;
                            let state_dir = directory.clone().ok_or(Error::Denied(
                                "remote Workspace targets require an owner state directory",
                            ))?;
                            let registry =
                                awnet::remote_workspace_registry::RemoteWorkspaceTargetRegistry::connect_private_configs(
                                    owned_store,
                                    agent.actor().clone(),
                                    state_dir,
                                    &args.web_remote_targets,
                                )?;
                            Some(registry)
                        }
                    }
                    #[cfg(not(feature = "net"))]
                    {
                        None
                    }
                };
                #[cfg(feature = "surfaces")]
                let workspace = if web_workspace {
                    let mut sites = Vec::new();
                    for (n, value) in args.web_sites.iter().enumerate() {
                        let (label, url) = value.split_once('=').ok_or_else(|| {
                            Error::Config(
                                "--web-site requires label=https://public.example/path".into(),
                            )
                        })?;
                        sites.push(
                            aw::surfaces::Site::new(format!("site{n}"), label, url)
                                .map_err(|e| Error::Config(e.to_string()))?,
                        );
                    }
                    Some(aw::web::WorkspaceOptions {
                        root: tool_options.root.clone(),
                        git: std::env::var_os("AW_GIT")
                            .map(PathBuf::from)
                            .or_else(|| option_env!("AW_DEFAULT_GIT").map(PathBuf::from))
                            .unwrap_or_else(|| PathBuf::from("/usr/bin/git")),
                        bash: host_shell.unwrap_or(Path::new("/bin/bash")).to_owned(),
                        actor: agent.actor().as_str().to_owned(),
                        allow_terminals: web_terminals,
                        sites,
                    })
                } else {
                    None
                };
                #[cfg(not(feature = "surfaces"))]
                let workspace = None;
                let local = aw::web::LocalWebOptions {
                    config_path: args.config.clone(),
                    file_config: file_config.clone(),
                    profiles: profiles.clone(),
                    settings,
                    context: ctx,
                    tools: tool_options,
                    state_dir: directory,
                    store: local_web_store,
                    title: args.title.clone(),
                    domain_selector: args.domain.clone(),
                    workspace_selector: args.workspace.clone(),
                    resources: aw::web::ResourceSummary {
                        context: loaded_resources
                            .context()
                            .iter()
                            .map(|resource| resource.label())
                            .collect(),
                        skills: loaded_resources
                            .skills()
                            .iter()
                            .map(|resource| resource.label())
                            .collect(),
                    },
                    #[cfg(feature = "surfaces")]
                    remote_workspace_router,
                };
                if let Some(listener) = trusted_listener {
                    runtime()?.block_on(args.web_launch.serve_trusted(
                        listener, agent, persistent, workspace, local, interrupt(),
                    ))?;
                } else {
                    runtime()?.block_on(args.web_launch.serve_local(
                        agent,
                        persistent,
                        workspace,
                        local,
                        web_listen,
                        args.browser_origin,
                        interrupt(),
                    ))?;
                }
                return Ok(0);
            }
            let mut host = Host::new(
                settings,
                loaded_resources.clone(),
                ui_config.clone(),
                file_config.clone(),
                args.config.clone(),
                ctx,
                tool_options,
                false,
                aw::ToolMode::Off,
                32,
                4,
                64,
                1,
                3600,
                None,
                None,
                directory.clone(),
                args.store_backend,
                persistent,
                #[cfg(feature = "jsonl")]
                jsonl_store,
                #[cfg(feature = "jsonl")]
                jsonl_persistent,
                args.title.clone(),
                args.domain.clone(),
                args.workspace.clone(),
                args.account.clone(),
            );
            host.session_executor = session_executor;
            host.budget_owner = budget_owner;
            if let Some(owner) = store {
                host.sqlite_store = Some(owner);
            }
            host.pre_dispatch_retries = args.pre_dispatch_retries;
            #[cfg(target_os = "linux")]
            {
                host.bash_sandbox = bash_sandbox;
                host.manage_child_workers = wants_owner && args.server_control_writes.agent_create;
            }
            #[cfg(target_os = "linux")]
            if wants_owner
                && (args.server_control_register_watch || args.server_control_watch_events)
            {
                // Bind the directory driver independently of the model's fs_watch tool.
                // With the default tool selection, the Job runtime is already constructed.
                host.tools.durable_jobs = host.store_backend
                    == resources_cli::SessionStoreBackendArg::Sqlite
                    && host.tools.mode != aw::ToolMode::Off
                    && host.tools.selected_tools.iter().any(|name| name == "read");
            }
            host.ensure(
                !wants_owner,
                if wants_owner {
                    "Shared local-owner conversation"
                } else {
                    "Web conversation"
                },
            )?;
            let web_session = aw::web::WebSession::configured(host.persistent.clone(), &host.file_config)?;
            let agent = host
                .agent
                .take()
                .ok_or(Error::Storage("agent initialization failed"))?;
            for name in &args.shared_profiles {
                if name == &host.settings.profile_name {
                    return Err(Error::Config(
                        "shared profile cannot replace the default".into(),
                    ));
                }
                let p = profiles
                    .get(name)
                    .cloned()
                    .ok_or_else(|| Error::Config("unknown shared profile".into()))?;
                let model = p.model.clone().ok_or_else(|| {
                    Error::Config("shared profile needs a configured model".into())
                })?;
                let d = aw::AccountDescriptor {
                    id: name.clone(),
                    owner: aw::AccountOwner::Server(if wants_owner {
                        "local-owner".into()
                    } else {
                        "local-web-owner".into()
                    }),
                    payer: aw::BillingOwner::Shared(format!("server:{name}")),
                    credential_custody: aw::CredentialCustody::Server("local".into()),
                    credential_version: None,
                    inference_executor: "local".into(),
                    allowed_models: std::collections::BTreeSet::from([model]),
                    grants: std::collections::BTreeSet::from([agent.actor().clone()]),
                    shared_with_all_authenticated: false,
                };
                agent.register_provider_account(
                    d,
                    std::sync::Arc::new(aw::provider::LazyHttpProvider::new(
                        p,
                        host.settings.idle_timeout,
                    )?),
                )?;
            }
            #[cfg(feature = "surfaces")]
            let workspace = if web_workspace {
                let mut sites = Vec::new();
                for (n, value) in args.web_sites.iter().enumerate() {
                    let (label, url) = value.split_once('=').ok_or_else(|| {
                        Error::Config(
                            "--web-site requires label=https://public.example/path".into(),
                        )
                    })?;
                    sites.push(
                        aw::surfaces::Site::new(format!("site{n}"), label, url)
                            .map_err(|e| Error::Config(e.to_string()))?,
                    );
                }
                Some(aw::web::WorkspaceOptions {
                    root: host.tools.root.clone(),
                    git: std::env::var_os("AW_GIT")
                        .map(PathBuf::from)
                        .or_else(|| option_env!("AW_DEFAULT_GIT").map(PathBuf::from))
                        .unwrap_or_else(|| PathBuf::from("/usr/bin/git")),
                    bash: host_shell.unwrap_or(Path::new("/bin/bash")).to_owned(),
                    actor: agent.actor().as_str().to_owned(),
                    allow_terminals: web_terminals,
                    sites,
                })
            } else {
                None
            };
            #[cfg(not(feature = "surfaces"))]
            let workspace = None;
            #[cfg(target_os = "linux")]
            if wants_owner {
                let owner_runtime = runtime()?;
                let http = wants_web.then_some(web_listen);
                let owner_socket = args.socket.clone().unwrap_or_else(|| {
                    directory
                        .as_ref()
                        .expect("durable agent directory")
                        .join("owner.sock")
                });
                let control_selection = aw::web::LocalControlSelection {
                    writes: args.server_control_writes.control.jobs,
                    watch_events: args.server_control_watch_events,
                }
                .with_watch_registration(args.server_control_register_watch)
                .with_agent_create(args.server_control_writes.agent_create)
                .with_harness_prepare(args.server_control_writes.harness_prepare)
                .with_harness_activate(args.server_control_writes.harness_activate)
                .with_harness_list(args.server_control_harness_list)
                .with_harness_reads(args.server_control_harness_reads)
                .with_create_task(args.server_control_create_task)
                .with_create_harness(args.server_control_create_harness)
                .with_child_turns(args.server_control_child_turns)
                .with_child_agents(args.server_control_child_agents)
                .with_child_history(args.server_control_child_history)
                .with_child_send(args.server_control_child_send)
                .with_child_cancel(args.server_control_child_cancel)
                .with_agent_send(args.server_control_writes.control.agent_send)
                .with_watch_subscription(args.server_control_writes.control.subscribe)
                .with_alarm_registration(args.server_control_register_alarm)
                .with_alarm_observation(args.server_control_alarms)
                .with_turn_observation(args.server_control_turns)
                .with_agent_observation(args.server_control_agent)
                .with_turn_history(args.server_control_turn_history);
                let owner_options = aw::web::LocalOwnerOptions {
                    workspace,
                    socket: &owner_socket,
                    http,
                    browser_origin: args.browser_origin,
                    control: if args.server_control {
                        let control = host.control_port.take().ok_or(Error::Denied(
                            "--server-control requires the original durable SQLite Agent",
                        ))?;
                        if let Some(key) = args.server_control_child_mcp {
                            let workers = host
                                .agent_create_owner
                                .as_ref()
                                .and_then(|creator| creator.child_workers.as_ref())
                                .ok_or(Error::Denied(
                                    "selected child MCP requires managed child workers",
                                ))?;
                            let tools = owner_runtime.block_on(aw_mcp::prepare_tools_in(
                                &args.mcp,
                                agent.resource_domain(),
                            ))?;
                            workers.offer_mcp_tools(key, tools)?;
                        }
                        Some(Arc::new(
                            Arc::unwrap_or_clone(control).with_harness_skills(control_skills),
                        ))
                    } else {
                        None
                    },
                };
                #[cfg(feature = "net")]
                let remote_control = if let (Some(peer), Some(room), Some(rendezvous)) = (
                    args.remote_control_peer.clone(),
                    args.remote_control_room.clone(),
                    args.remote_control_rendezvous,
                ) {
                    let persistent = host.persistent.clone().ok_or_else(|| {
                        Error::Config(
                            "remote control serving requires a saved delegated Session".into(),
                        )
                    })?;
                    let allowed = args
                        .remote_control_grants
                        .iter()
                        .map(|value| crate::awnet::MachineCapability::parse(value))
                        .collect::<Result<std::collections::BTreeSet<_>>>()?;
                    if allowed.iter().any(|cap| {
                        !matches!(
                            cap,
                            crate::awnet::MachineCapability::RemoteSessionExecute
                                | crate::awnet::MachineCapability::RemoteSessionStatus
                                | crate::awnet::MachineCapability::RemoteSessionTranscript
                                | crate::awnet::MachineCapability::RemoteSessionCancel
                        )
                    }) {
                        return Err(Error::Config(
                            "--remote-control-grant accepts only remote Session control capabilities"
                                .into(),
                        ));
                    }
                    let state_dir = directory.clone().ok_or_else(|| {
                        Error::Config("remote control requires durable state".into())
                    })?;
                    let actor = persistent.actor.clone();
                    let store = persistent.store.clone();
                    Some((
                        store,
                        state_dir,
                        crate::awnet::RemoteControlServeOptions {
                            link: crate::awnet::MachineLinkServeOptions {
                                route: crate::awnet::PunchOptions {
                                    peer_node_id: peer,
                                    room,
                                    rendezvous,
                                    listen: args.remote_control_listen,
                                    stun: args.remote_control_stun.clone(),
                                    timeout: Duration::from_secs(args.remote_control_timeout),
                                },
                                allowed,
                                lease: Duration::from_secs(args.remote_control_lease),
                            },
                            actor,
                            owner_socket: owner_socket.clone(),
                        },
                    ))
                } else {
                    None
                };
                owner_runtime.block_on(async {
                    #[cfg(feature = "net")]
                    let remote_task = remote_control.map(|(store, state_dir, opts)| {
                        let owner_socket = owner_socket.clone();
                        tokio::spawn(async move {
                            let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
                            while !owner_socket.exists() {
                                if tokio::time::Instant::now() >= deadline {
                                    return Err(Error::Transport(
                                        "local owner socket was not ready for remote Session control",
                                    ));
                                }
                                tokio::time::sleep(Duration::from_millis(20)).await;
                            }
                            tokio::task::spawn_blocking(move || {
                                crate::awnet::serve_remote_control(&store, &state_dir, opts)
                            })
                            .await
                            .map_err(|_| Error::Storage("remote control task panicked"))?
                            .map(|_| ())
                        })
                    });
                    #[cfg(not(feature = "net"))]
                    let remote_task: Option<tokio::task::JoinHandle<Result<()>>> = None;
                    #[cfg(feature = "device")]
                    {
                        let stop = aw::CancellationToken::new();
                        let mut listeners = Vec::new();
                        // Validate and bind every explicit listener before starting
                        // any service, so a partial startup never leaks a listener.
                        for path in &args.device_links {
                            let link = aw_inference::LinkConfig::load(path)?;
                            let (provider, listener) =
                                aw_inference::Bridge::bind(&link, agent.actor())?;
                            agent
                                .provider_accounts()
                                .register_delegated(provider.descriptor()?, provider)?;
                            listeners.push(listener);
                        }
                        let mut tasks = Vec::new();
                        for listener in listeners {
                            let token = stop.clone();
                            tasks.push(tokio::spawn(async move { listener.run(token).await }));
                        }
                        let result = aw::web::serve_local_owner_with_actor(
                            agent,
                            web_session,
                            owner_options,
                            control_selection,
                            host.agent_jobs_owner,
                            interrupt(),
                        )
                        .await;
                        stop.cancel();
                        if let Some(mut task) = remote_task {
                            if tokio::time::timeout(Duration::from_secs(2), &mut task)
                                .await
                                .is_err()
                            {
                                task.abort();
                                let _ = task.await;
                            }
                        }
                        for mut task in tasks {
                            if tokio::time::timeout(Duration::from_secs(6), &mut task)
                                .await
                                .is_err()
                            {
                                task.abort();
                                let _ = task.await;
                            }
                        }
                        result
                    }
                    #[cfg(not(feature = "device"))]
                    {
                        let result = aw::web::serve_local_owner_with_actor(
                            agent,
                            web_session,
                            owner_options,
                            control_selection,
                            host.agent_jobs_owner,
                            interrupt(),
                        )
                        .await;
                        if let Some(mut task) = remote_task {
                            if tokio::time::timeout(Duration::from_secs(2), &mut task)
                                .await
                                .is_err()
                            {
                                task.abort();
                                let _ = task.await;
                            }
                        }
                        result
                    }
                })?;
                return Ok(0);
            }
            runtime()?.block_on(args.web_launch.serve_paired(
                agent,
                web_session,
                workspace,
                web_listen,
                args.browser_origin,
                interrupt(),
            ))?;
            return Ok(0);
        }
        #[cfg(not(feature = "web"))]
        return Err(Error::Config("this build disabled the web feature".into()));
    }
    let mut host = Host::new(
        settings,
        loaded_resources,
        ui_config,
        file_config,
        args.config.clone(),
        ctx,
        tool_options,
        args.subagents,
        args.subagent_tools,
        args.subagent_max_created,
        args.subagent_max_active,
        args.subagent_max_model_attempts,
        args.subagent_max_depth,
        args.subagent_deadline_secs,
        args.subagent_route.clone(),
        args.subagent_route_revision.clone(),
        directory,
        args.store_backend,
        persistent,
        #[cfg(feature = "jsonl")]
        jsonl_store,
        #[cfg(feature = "jsonl")]
        jsonl_persistent,
        args.title.clone(),
        args.domain.clone(),
        args.workspace.clone(),
        args.account.clone(),
    );
    #[cfg(feature = "web")]
    {
        host.child_execution = child_execution;
    }
    host.budget_owner = budget_owner;
    if let Some(owner) = store {
        host.sqlite_store = Some(owner);
    }
    if let (Some(project), Some(name)) = (&host.project, &host.resources.theme) {
        let theme = project.theme(name)?;
        host.ui.theme = theme.base;
        host.ui.theme_accent = theme.accent;
        host.ui.validate()?;
    }
    #[cfg(target_os = "linux")]
    {
        host.bash_sandbox = bash_sandbox;
    }
    host.shell_return.custom_store = args.state_dir.is_some() || args.config.is_some();
    host.next_turn_options = turn_options;
    host.pre_dispatch_retries = args.pre_dispatch_retries;
    host.project = project;
    host.resources = args.resources.clone();
    host.resource_config_path = args.config.clone();
    host.initial_compaction = args.context_compact_method.clone();
    host.context_compaction_policy = args.context_compaction_policy.clone();
    host.context_compaction_policy.validate()?;
    host.mcp = args.mcp.clone();
    #[cfg(all(feature = "workspace", unix))]
    if let Some(path) = args.ssh_terminal {
        host.ssh_terminal = Some(workspace::terminals::SshBinding::load(path, &host)?);
    }
    host.extensions = args.extensions.clone();
    if let Some(mode) = args.tui_mode_override {
        host.ui.tui_mode = mode;
    }
    #[cfg(feature = "routing")]
    {
        host.routing = routing_runtime::RoutingOptions {
            selector: args.route.clone(),
            revision: args.route_revision.clone(),
            role: args.route_role.clone(),
            lineage: args.route_lineage.clone(),
        };
        // Only the native single-user Host opts into Phase-40 bound routing.
        // Web/owner Hosts keep this false even if the same Session has a binding.
        host.routing_enabled = true;
    }
    #[cfg(feature = "workspace")]
    {
        host.workspace_layout_file = args.workspace_layout.clone();
    }
    #[cfg(all(feature = "workspace", feature = "net", feature = "surfaces"))]
    if !args.workspace_remote_targets.is_empty() {
        if args.no_state || args.store_backend != resources_cli::SessionStoreBackendArg::Sqlite {
            return Err(Error::Denied(
                "remote Workspace targets require durable SQLite owner state",
            ));
        }
        let state_dir = host
            .state_dir
            .clone()
            .ok_or(Error::Denied("private state directory unavailable"))?;
        let store = host.sqlite_store()?;
        let router = awnet::remote_workspace_registry::RemoteWorkspaceTargetRegistry::connect_private_configs(
            store, actor.clone(), state_dir, &args.workspace_remote_targets,
        )?;
        host.workspace_remote_router = Some(Arc::new(workspace::RemoteRoutes::new(router)));
    }
    if args.context_compact_now {
        if args.store_backend != resources_cli::SessionStoreBackendArg::Jsonl || args.no_state {
            return Err(Error::Denied(
                "--context-compact-now uses JSONL active-tail compaction; SQLite has explicit context prepare/generate/apply",
            ));
        }
        if args.session.is_none() && !args.resume {
            return Err(Error::Denied(
                "explicit --context-compact-now requires --session-id ID or --session-resume; it never creates a new Session",
            ));
        }
        host.ensure(false, "Explicit JSONL compaction")?;
        let through = aw::headless::Driver::compact(&mut host)?;
        println!("Active context compacted through turn {through}; original JSONL log retained.");
        return Ok(0);
    }
    if let Some(path) = &args.context_action {
        let command: aw::context_flow::Command =
            serde_json::from_slice(&read_bounded(path, 256 * 1024)?)
                .map_err(|_| Error::Config("invalid typed context action JSON".into()))?;
        let response = host.context_action(command, interrupt())?;
        print_json(&response)?;
        return Ok(0);
    }
    #[cfg(feature = "pipelines")]
    if let Some(invocation) = scheduled
        .map(PipelineInvocation::Scheduled)
        .or(args.pipeline.take())
    {
        return run_pipeline_invocation(&mut host, invocation);
    }
    #[cfg(all(feature = "net", target_os = "linux"))]
    if let Some(ActorRemoteCliOptions {
        peer,
        room,
        rendezvous,
        grants,
        lease,
        listen,
        timeout,
    }) = args.rpc_actor_remote.clone()
    {
        if args.rpc_stdio
            || !args.rpc_actor_owner
            || args.session.is_none()
            || args.resume
            || args.no_state
            || args.store_backend != resources_cli::SessionStoreBackendArg::Sqlite
            || args.tools != aw::ToolMode::Off
            || args.subagents
            || !args.mcp.is_empty()
            || !args.extensions.is_empty()
            || args.web
            || args.agent_mode
        {
            return Err(Error::Denied(
                "remote Actor owner needs exact SQLite Session and tools disabled",
            ));
        }
        let allowed = grants
            .iter()
            .map(|v| crate::awnet::MachineCapability::parse(v))
            .collect::<Result<std::collections::BTreeSet<_>>>()?;
        let state_dir = host
            .state_dir
            .clone()
            .ok_or(Error::Denied("private state directory unavailable"))?;
        host.ensure(false, "Remote Actor Session bound")?;
        host.attach_rpc_actor_owner()?;
        let owner = host
            .actor_owner
            .take()
            .ok_or(Error::Denied("Actor binding unavailable"))?;
        let agent = host
            .agent
            .take()
            .ok_or(Error::Denied("original Agent unavailable"))?;
        let store = host
            .persistent
            .as_ref()
            .ok_or(Error::Denied("SQLite Session unavailable"))?
            .store
            .clone();
        let opts = crate::awnet::MachineLinkServeOptions {
            route: crate::awnet::PunchOptions {
                peer_node_id: peer,
                room,
                rendezvous,
                listen,
                stun: vec![],
                timeout: Duration::from_secs(timeout),
            },
            allowed,
            lease: Duration::from_secs(lease),
        };
        let served = crate::awnet::serve_actor_remote(store, &state_dir, opts, owner, agent)?;
        print_json(&served)?;
        return Ok(0);
    }
    #[cfg(feature = "mcp-server")]
    if let Some(profile) = args.mcp_profile {
        return host.serve_mcp(profile, startup.as_ref());
    }
    if args.rpc_stdio {
        #[cfg(feature = "workspace")]
        if let Some((agent, owner, jobs, withdrawal)) = native_actor {
            // The real source-aware Actor is already attached. Do not
            // configure ambient tools or allocate a second Runtime.
            host.agent = Some(agent);
            host.actor_owner = Some(owner);
            host.agent_job_runtime = jobs;
            host.native_source_withdrawal = Some(withdrawal);
            return aw::headless::serve_stdio(
                &mut host,
                io::stdin(),
                io::stdout(),
                args.diagnostics_protocol,
            )
            .map(|()| 0);
        }
        if args.rpc_actor_owner
            && (args.no_state
                || !exact_target
                || args.resume
                || args.store_backend != resources_cli::SessionStoreBackendArg::Sqlite
                || args.tools != aw::ToolMode::Off
                || args.subagents
                || !args.mcp.is_empty()
                || !args.extensions.is_empty())
        {
            return Err(Error::Denied("--agent-actor-owner requires --agent-ref or --session-id, local SQLite, tools off, and no MCP/subagents/extensions"));
        }
        if args.no_state && (args.session.is_some() || args.resume) {
            return Err(Error::Denied(
                "memory-only RPC cannot resume durable Sessions",
            ));
        }
        if exact_target || args.resume {
            host.ensure(false, "RPC bound Session")?;
        }
        if args.rpc_actor_owner {
            host.attach_rpc_actor_owner()?;
            host.checkpoint_create_enabled = args.rpc_checkpoint_create;
            host.checkpoint_restore_root = args.rpc_checkpoint_restore_root;
            host.checkpoint_delete_enabled = args.rpc_checkpoint_delete;
            #[cfg(feature = "workspace")]
            {
                host.source_construction = args.source_construction;
                host.source_retention = args.source_retention;
            }
            let definitions = || {
                rpc_definitions
                    .as_ref()
                    .ok_or(Error::Unavailable("RPC startup definitions missing"))
            };
            if let Some(path) = args.rpc_source_metadata_approval {
                host.attach_rpc_source_metadata(definitions()?, &path)?;
            }
            #[cfg(feature = "workspace")]
            if let Some(path) = args.rpc_sandbox_source_approval {
                host.attach_rpc_sandbox_source(&path)?;
            }
            if args.rpc_vault_maintenance {
                host.attach_rpc_vault_maintenance()?;
            } else if let Some(root) = args.rpc_signing_vault_root {
                host.attach_rpc_signing_vault(
                    definitions()?.vault_providers(),
                    &root,
                    args.rpc_signing_broker_entry.as_deref(),
                )?;
            }
        }
        return aw::headless::serve_stdio(
            &mut host,
            io::stdin(),
            io::stdout(),
            args.diagnostics_protocol,
        )
        .map(|()| 0);
    }
    if let Some(target) = recovery {
        return target.check(&mut host);
    }
    if let Some(mode) = args.agent_recover_due {
        host.stored()?;
        #[cfg(feature = "routing")]
        if host.uses_routed_prompt()? {
            return Err(Error::Denied("--agent-recover-due requires an unrouted Agent"));
        }
        return interactive(host, profiles, Some(AgentStart::RecoverDue(mode)), String::new(), screen);
    }
    #[cfg(feature = "workspace")]
    if wants_workspace {
        screen.fullscreen(true)?;
        let returned = run_workspace_with_provider_setup(
            host,
            &mut profiles,
            initial,
            String::new(),
            if browse_workspace { tui::commands::WorkspaceView::Files } else { tui::commands::WorkspaceView::Default },
        )?;
        if returned.quit {
            return returned.host.finish_tui(screen);
        }
        return interactive(returned.host, profiles, None, returned.draft, screen);
    }
    if !run.local_one_shot() {
        initial = prompt_input(initial, &host.next_turn_options)?;
    }
    if args.print || !tty || args.output == aw::headless::Output::Jsonl {
        let prompt = initial.ok_or_else(|| {
            Error::Config("--output-print/--output-format requires prompt input".into())
        })?;
        return run.print_prompt(&mut host, prompt);
    }
    interactive(host, profiles, initial.map(AgentStart::Line), String::new(), screen)
}
#[cfg(feature = "pipelines")]
fn run_schedule_due(args: ScheduleRunDueCliArgs) -> Result<u8> {
    let local_shell_containment = aw::context::local_shell_containment_from_env()?;
    if args.target.no_state {
        return Err(Error::Denied("schedule run-due requires durable state"));
    }
    if !matches!(
        args.target.store_backend,
        resources_cli::SessionStoreBackendArg::Sqlite
    ) {
        return Err(Error::Denied(
            "Phase 67 schedules require the SQLite authority backend",
        ));
    }
    if args.target.session.is_some() || args.target.resume {
        return Err(Error::Config("Phase 67 schedules are user-scoped; --session-id/--session-resume are not valid for run-due".into()));
    }
    let directory = args
        .target
        .directory
        .clone()
        .unwrap_or(std::env::current_dir()?);
    let context = ExecutionContext::capture(&directory)?;
    let actor = sessions::actor(&context, false)?;
    let state = args
        .target
        .state_dir
        .clone()
        .map(Ok)
        .unwrap_or_else(sessions::default_directory)?;
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| Error::Storage("system clock precedes Unix epoch"))?
        .as_micros()
        .min(i64::MAX as u128) as i64;
    // Reject unsupported or ambiguous placement before claiming a scheduled run.
    #[cfg(feature = "web")]
    SessionExecution::children_in(&args.tools.subagent_execution, args.tools.subagent_resources.as_ref())?;
    let (store, definitions) = sessions::open_sqlite_owner_with_definitions(&state)?;
    // One owner and one cutoff. Only a verified pre-intent wait yields
    // to another schedule. Each admitted pipeline prints its own result.
    let mut status = 0;
    let count = store.schedule_run_due_sweep(&actor, at, args.limit.into(), |due| {
        let code = run_agent_with_shell_containment(
            args.clone().into_run(),
            local_shell_containment,
            Some(ScheduleOpening {
                store: &store,
                definitions: definitions.clone(),
                due,
            }),
            None,
        )?;
        status = status.max(code);
        Ok(())
    })?;
    if count == 0 {
        print_json(&serde_json::json!({"due":false}))?;
    }
    Ok(status)
}

#[cfg(feature = "pipelines")]
fn run_pipeline_invocation(host: &mut Host, invocation: PipelineInvocation<'_>) -> Result<u8> {
    host.state_dir.as_deref().ok_or(Error::Denied(
        "pipeline execution requires durable SQLite state",
    ))?;
    if !matches!(
        host.store_backend,
        resources_cli::SessionStoreBackendArg::Sqlite
    ) {
        return Err(Error::Denied(
            "Phase 39 pipelines require the SQLite authority backend",
        ));
    }
    let store = host.sqlite_store()?;
    let actor = sessions::actor(&host.context, false)?;
    let (run_id, due) = match invocation {
        PipelineInvocation::Scheduled(due) => (due.run_id().to_owned(), Some(due)),
        PipelineInvocation::Start {
            pipeline,
            revision,
            binding,
            request_id,
            input,
        } => {
            let (session, branch) = match host.persistent.as_ref() {
                Some(saved) => (
                    Some(saved.handle.session_id()),
                    Some(saved.handle.branch()?.id),
                ),
                None => (None, None),
            };
            let run = store.pipeline_admit_manual(
                &actor,
                &pipeline,
                revision.as_deref(),
                binding.as_deref(),
                &request_id,
                &input,
                session,
                branch.as_deref(),
            )?;
            (run.id, None)
        }
        PipelineInvocation::Resume { run_id } => {
            let run = store.pipeline_run(&actor, &run_id)?;
            if let Some(session) = run.session_id.as_deref() {
                let Some(saved) = host.persistent.as_ref() else {
                    return Err(Error::Config(
                        "resuming this pipeline run requires --session-id with its exact saved Session".into(),
                    ));
                };
                if saved.handle.session_id() != session
                    || Some(saved.handle.branch()?.id.as_str()) != run.branch_id.as_deref()
                {
                    return Err(Error::Conflict(
                        "pipeline resume Session/branch differs from admitted target",
                    ));
                }
            }
            (run_id, None)
        }
    };
    loop {
        let prepare = |input: &str, original: Option<(&str, &str)>| {
            if let Some((session, branch)) = original {
                let saved = host.stored()?;
                if saved.handle.session_id() != session || saved.handle.branch()?.id != branch {
                    return Err(Error::Conflict(
                        "pipeline Agent requires its original Session/branch",
                    ));
                }
            }
            host.ensure(false, input)?;
            let saved = host.stored()?;
            if !store.shares_owner(&saved.store) {
                return Err(Error::Conflict("pipeline Agent changed SQLite owner"));
            }
            if due.is_some() && saved.actor != actor {
                return Err(Error::Denied("scheduled Agent changed Actor"));
            }
            Ok(aw_store::PipelineAgentTarget {
                session_id: saved.handle.session_id().to_owned(),
                branch_id: saved.handle.branch()?.id,
                effective_prompt: host.prepare_prompt_text(input.to_owned(), &PromptSource::Input)?,
                harness: host
                    .agent
                    .as_ref()
                    .ok_or(Error::Storage("pipeline Agent missing"))?
                    .harness_execution_pin()
                    .cloned(),
            })
        };
        let directive = match due {
            Some(due) => store.pipeline_next_due_prepared(&actor, due, prepare)?,
            None => store.pipeline_next_prepared(&actor, &run_id, prepare)?,
        };
        match directive {
            aw_store::PipelineDirective::Completed { run: completed } => {
                print_json(
                    &serde_json::json!({"run":completed,"steps":store.pipeline_steps(&actor,&run_id)?}),
                )?;
                return Ok(0);
            }
            aw_store::PipelineDirective::Failed { run: failed } => {
                print_json(
                    &serde_json::json!({"run":failed,"steps":store.pipeline_steps(&actor,&run_id)?}),
                )?;
                return Ok(1);
            }
            aw_store::PipelineDirective::Approval {
                run: waiting,
                approval,
            } => {
                print_json(
                    &serde_json::json!({"run":waiting,"approval":approval,"steps":store.pipeline_steps(&actor,&run_id)?}),
                )?;
                return Ok(0);
            }
            aw_store::PipelineDirective::UnknownExternal {
                run: unknown,
                attempt,
            } => {
                print_json(&serde_json::json!({"run":unknown,"unknown_external_effect":attempt}))?;
                return Ok(2);
            }
            aw_store::PipelineDirective::Agent {
                run: current,
                attempt,
                input,
                ..
            } => {
                let saved = host.stored()?;
                let execution_session = saved.handle.session_id().to_owned();
                let execution_branch = saved.handle.branch()?.id;
                let _pipeline_binding = saved
                    .handle
                    .bind_pipeline_attempt_scoped(&current.id, &attempt.id)?;
                let result = host.prompt_prepared_with(
                    input,
                    PromptSource::Automation,
                    aw::CancellationToken::new(),
                    |_| Ok(()),
                );
                match result {
                    Ok(turn) => {
                        let usage =
                            aw::conversation::usage_for(std::slice::from_ref(&turn), &actor);
                        let receipt = aw_store::PipelineAgentReceipt {
                            turn_id: turn.id,
                            outcome: format!("{:?}", turn.outcome).to_ascii_lowercase(),
                            model: turn.model.clone(),
                            profile: turn.profile.clone(),
                            session_id: Some(execution_session),
                            branch_id: Some(execution_branch),
                            model_calls: usage.model_calls,
                            input_tokens: usage.input_tokens,
                            output_tokens: usage.output_tokens,
                            calls_without_complete_usage: usage.calls_without_complete_usage,
                        };
                        // Ok(Turn) also carries failures. The Store verifies the
                        // original result and attachment before the next directive.
                        store.pipeline_settle_agent(
                            &actor,
                            &current.id,
                            &attempt.id,
                            &turn.answer,
                            &receipt,
                        )?;
                    }
                    Err(error) => {
                        let _ = store.pipeline_fail_agent(
                            &actor,
                            &current.id,
                            &attempt.id,
                            "agent_error",
                        );
                        return Err(error);
                    }
                }
            }
        }
    }
}

#[derive(Debug)]
enum TitleEdit {
    Set(String),
    Generate,
}

struct Host {
    shell_return: tui::shell_return::ShellReturn,
    settings: Settings,
    loaded_resources: tui::agent_resources::LoadedResourceSummary,
    ui: config::UiConfig,
    file_config: config::FileConfig,
    config_path: Option<PathBuf>,
    config_persistence: crate::config_persistence::Service,
    context: ExecutionContext,
    tools: aw::LocalToolOptions,
    #[cfg(target_os = "linux")]
    bash_sandbox: Option<aw_tools_adapter::BashSandbox>,
    subagents_enabled: bool,
    #[cfg(feature = "web")]
    child_execution: Option<Arc<subagents::ChildExecution>>,
    subagent_tools: aw::ToolMode,
    subagent_max_created: u32,
    subagent_max_active: u32,
    subagent_max_model_attempts: u32,
    subagent_max_depth: u8,
    subagent_deadline_secs: u32,
    subagent_route: Option<String>,
    subagent_route_revision: Option<String>,
    state_dir: Option<PathBuf>,
    store_backend: resources_cli::SessionStoreBackendArg,
    sqlite_store: Option<SessionStore>,
    budget_owner: Option<aw_store::ChatBudgetOwner>,
    persistent: Option<PersistentSession>,
    #[cfg(feature = "jsonl")]
    jsonl_store: Option<aw_store_jsonl::JsonlStore>,
    #[cfg(feature = "jsonl")]
    jsonl_persistent: Option<JsonlPersistentSession>,
    title: Option<String>,
    domain_selector: Option<String>,
    workspace_selector: Option<String>,
    account_selector: Option<String>,
    #[cfg(feature = "routing")]
    routing: routing_runtime::RoutingOptions,
    #[cfg(feature = "routing")]
    routing_enabled: bool,
    #[cfg(feature = "routing")]
    last_route_operation: Option<String>,
    agent: Option<Agent>,
    #[cfg(feature = "web")]
    session_executor: Option<Arc<dyn aw_agent_core::resident::SessionExecutor>>,
    actor_owner: Option<aw::actor_owner::Service>,
    #[cfg(feature = "workspace")]
    native_source_withdrawal: Option<Arc<native_source_root::Withdrawal>>,
    agent_jobs_owner: Option<aw::actor_owner::Service>,
    agent_job_runtime: Option<std::sync::Arc<aw_tools_adapter::job_runtime::JobRuntime>>,
    agent_close_owner: Option<std::sync::Arc<aw::agent_lifecycle::HostAgentClose>>,
    agent_create_owner: Option<std::sync::Arc<StdioAgentCreatePort>>,
    manage_child_workers: bool,
    agent_state_port: Option<std::sync::Arc<StdioAgentStatePort>>,
    checkpoint_create_enabled: bool,
    checkpoint_restore_root: Option<PathBuf>,
    checkpoint_delete_enabled: bool,
    agent_vault_port: Option<std::sync::Arc<StdioVaultPort>>,
    agent_inputs_owner: Option<std::sync::Arc<aw::agent_lifecycle::HostAgentInputs>>,
    control_port: Option<Arc<aw_host::Control<aw::agent_jobs::Router>>>,
    sandbox_owner: Option<std::sync::Arc<StdioSandboxPort>>,
    #[cfg(feature = "workspace")]
    sandbox_source_approval: Option<sandbox_source_rpc::ApprovalFile>,
    #[cfg(feature = "workspace")]
    source_construction: source_construction_rpc::Approvals,
    #[cfg(feature = "workspace")]
    source_retention: source_retention_rpc::RetentionApprovals,
    pre_dispatch_retries: Option<u8>,
    context_compaction_policy: aw_agent_core::CompactionPolicy,
    initial_compaction: Option<String>,
    project: Option<aw::project_resources::Catalog>,
    resources: resource_cli_args::ResourcesArgs,
    resource_config_path: Option<PathBuf>,
    mcp: aw_mcp::Options,
    extensions: aw_extensions::Options,
    runtime: Option<tokio::runtime::Runtime>,
    next_turn_options: aw_agent_core::TurnOptions,
    last_performance: Option<tui::performance::PerformanceStats>,
    session_performance: tui::performance::SessionPerformance,
    #[cfg(feature = "workspace")]
    workspace_state: Option<aw_workspace::Workspace>,
    #[cfg(feature = "workspace")]
    workspace_layout_file: Option<PathBuf>,
    #[cfg(feature = "workspace")]
    workspace_terminals: Option<workspace::terminals::Pool>,
    #[cfg(all(feature = "workspace", unix))]
    ssh_terminal: Option<std::sync::Arc<workspace::terminals::SshBinding>>,
    #[cfg(feature = "workspace")]
    workspace_file_scopes: Option<workspace::files::Scopes>,
    #[cfg(feature = "workspace")]
    workspace_launch: Option<workspace::files::Location>,
    #[cfg(feature = "workspace")]
    workspace_git_contexts: Option<workspace::git::Contexts>,
    #[cfg(all(feature = "workspace", feature = "net", feature = "surfaces"))]
    workspace_remote_router: Option<Arc<workspace::RemoteRoutes>>,
}

struct StdioAgentClosePort {
    inner: std::sync::Arc<aw::agent_lifecycle::HostAgentClose>,
}

struct StdioAgentCreatePort {
    writer_epoch: u64,
    store: SessionStore,
    caller: aw::PrincipalId,
    current_agent_ref: String,
    binding: aw_store::SessionBinding,
    execution_site: String,
    settings: aw::config::Settings,
    retry: aw::retry::RetryPolicy,
    scheduled_retry: aw_store::RetryPolicy,
    #[cfg(feature = "web")]
    session_executor: Option<Arc<dyn aw_agent_core::resident::SessionExecutor>>,
    account_selector: Option<String>,
    tools: aw::LocalToolOptions,
    router: std::sync::Arc<aw::agent_jobs::Router>,
    child_workers: Option<Arc<aw::agent_lifecycle::ChildAgentWorkers>>,
}

#[derive(Clone)]
struct StdioAgentStatePort {
    writer_epoch: u64,
    store: SessionStore,
    caller: aw::PrincipalId,
    current_agent_ref: String,
    current_project_ref: String,
    source_metadata: Option<std::sync::Arc<view_projection::SourceView>>,
}

/// One explicitly activated, exact-Agent host capability. The registered
/// signing provider owns every attach decision; the host independently grants
/// binding metadata; only explicit provider entry-disclosure decisions
/// may enrich the redacted view. Never key or backend metadata.
struct StdioVaultPort {
    state: std::sync::Arc<StdioAgentStatePort>,
    signing: Option<StdioSigningVault>,
}

struct StdioSigningVault {
    registry: aw_agent_core::VaultProviderRegistry,
    handle: aw_agent_core::VaultProviderHandle<aw_store::SigningVaultProvider>,
    broker: Option<aw_store::SigningBroker>,
}

impl StdioVaultPort {
    fn broker(&self) -> Option<&aw_store::SigningBroker> {
        self.signing.as_ref()?.broker.as_ref()
    }

    fn open_configured(
        registry: aw_agent_core::VaultProviderRegistry,
        state: std::sync::Arc<StdioAgentStatePort>,
        binding: &aw_store::SessionBinding,
        root: &std::path::Path,
        broker_entry: Option<&str>,
    ) -> Result<Self> {
        if !root.is_absolute() || root.canonicalize()? != root {
            return Err(Error::Denied(
                "Vault requires an exact canonical provider directory",
            ));
        }
        // Observable overlap with the selected execution layout is forbidden.
        // The trusted host still independently protects all other aliases,
        // mounts, ancestors and non-cooperating writers for the provider life.
        let identity = aw_platform::DirectoryIdentity::open(root)?.identity()?;
        for protected in [
            binding.tool_root.as_path(),
            binding.working_directory.as_path(),
        ] {
            let protected = protected.canonicalize()?;
            if root.starts_with(&protected)
                || protected.starts_with(root)
                || aw_platform::DirectoryIdentity::open(&protected)?.identity()? == identity
            {
                return Err(Error::Denied(
                    "Vault provider overlaps the Agent execution layout",
                ));
            }
        }
        let provider = aw_store::SigningVaultProvider::open_configured(&state.store, root)?;
        let (handle, broker) = match broker_entry {
            Some(entry) => {
                let (handle, broker) = provider.register_with_broker(
                    &registry,
                    state.store.clone(),
                    &state.caller,
                    &state.current_agent_ref,
                    entry,
                    state.writer_epoch,
                )?;
                (handle, Some(broker))
            }
            None => (provider.register(&registry)?, None),
        };
        Ok(Self {
            state,
            signing: Some(StdioSigningVault {
                registry,
                handle,
                broker,
            }),
        })
    }
}

impl aw::headless::AgentVaultPort for StdioVaultPort {
    fn apply(
        &self,
        request_id: &str,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value> {
        let reference = agent_ref_text(&params, "ref", false)?.unwrap_or(".");
        let state = &self.state;
        match method {
            "agent_vault_list" => {
                // This startup capability covers binding metadata only.
                // A configured provider separately checks entry disclosure.
                let authorize = |manager: &aw::PrincipalId, target: &str| {
                    if manager != &state.caller
                        || target != state.current_agent_ref
                        || (reference != "." && reference != target)
                    {
                        return Err(Error::Denied(
                            "Vault metadata requires the current exact Agent",
                        ));
                    }
                    Ok(())
                };
                let result = match &self.signing {
                    Some(signing) => {
                        let items = state.store.agent_vault_list_signing_metadata(
                            &state.caller,
                            &state.current_agent_ref,
                            &signing.registry.reader()?,
                            &signing.handle,
                            authorize,
                        )?;
                        serde_json::json!({"items": items})
                    }
                    None => {
                        let items = aw_host::Service::from_store(state.store.clone())
                            .agents()
                            .vault_list(&state.context()?, authorize)?;
                        serde_json::json!({"items": items})
                    }
                };
                bounded_source_metadata(result)
            }
            "agent_vault_set" => {
                let name = params
                    .get("name")
                    .and_then(serde_json::Value::as_str)
                    .ok_or(Error::Protocol("Vault binding name must be a string"))?;
                let binding = params.get("binding").ok_or(Error::Protocol(
                    "Vault binding is required; use null to remove",
                ))?;
                let selection = serde_json::from_value::<Option<aw_store::VaultBindingSelection>>(
                    binding.clone(),
                )
                .map_err(|_| Error::Protocol("invalid Vault binding selection"))?;
                let request = aw_store::VaultSetRequest {
                    reference: reference.to_owned(),
                    name: aw_agent_core::SourceName::new(name)?,
                    binding: selection,
                    rev: agent_expected_rev(&params, true)?
                        .ok_or(Error::Protocol("Vault Agent rev is required"))?,
                };
                let id = format!("rpc:stdio:vault-set:{request_id}");
                let outcome = match &self.signing {
                    Some(signing) if request.binding.is_some() => {
                        state.store.agent_vault_set_signing_host_with_epoch(
                            &state.caller,
                            &state.current_agent_ref,
                            &request,
                            &id,
                            Some(state.writer_epoch),
                            &signing.registry.reader()?,
                            &signing.handle,
                        )?
                    }
                    _ => aw_host::Service::from_store(state.store.clone())
                        .agents()
                        .vault_maintain_keyed(&state.context()?, &id, &request)?,
                };
                serde_json::to_value(outcome)
                    .map_err(|_| Error::Protocol("Vault outcome encoding failed"))
            }
            _ => Err(Error::Protocol("unsupported Vault binding operation")),
        }
    }
}

struct StdioCheckpointRestorePort {
    baseline: aw_host::checkpoint_baseline::EmptyCheckpointRestore,
}

impl aw::headless::CheckpointRestorePort for StdioCheckpointRestorePort {
    fn restore(&self, request_id: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        let request = checkpoint_restore_request(&params)?;
        let result = self.baseline.restore(
            &request,
            &format!("rpc:stdio:checkpoint-restore:{request_id}"),
        )?;
        bounded_source_metadata(serde_json::json!({
            "agent": agent_snapshot_value(&result.agent),
            "sandbox": result.agent.sandbox_ref,
            "source_coverage": result.source_coverage,
        }))
    }
}

fn checkpoint_restore_request(
    params: &serde_json::Value,
) -> Result<aw_store::CheckpointRestoreRequest> {
    let checkpoint = params
        .get("id")
        .and_then(serde_json::Value::as_str)
        .ok_or(Error::Protocol("checkpoint_restore id must be a string"))?
        .to_owned();
    let access = match agent_create_access(params.get("access"))? {
        aw_store::AgentCreateAccess::Private => aw_store::AgentHistoryForkAccess::Private,
        aw_store::AgentCreateAccess::Inherit => aw_store::AgentHistoryForkAccess::Inherit,
        aw_store::AgentCreateAccess::Custom(grants) => {
            aw_store::AgentHistoryForkAccess::Custom(grants)
        }
    };
    Ok(aw_store::CheckpointRestoreRequest {
        checkpoint,
        project: agent_create_optional_string(params, "project")?,
        title: agent_create_optional_string(params, "title")?,
        task: agent_create_optional_string(params, "task")?,
        access,
    })
}

struct StdioAgentInputsPort {
    inner: std::sync::Arc<aw::agent_lifecycle::HostAgentInputs>,
}

#[derive(Clone)]
struct StdioSandboxPort {
    writer_epoch: u64,
    store: SessionStore,
    caller: aw::PrincipalId,
    current_agent_ref: String,
    current_project_ref: String,
    source_metadata: Option<std::sync::Arc<view_projection::SourceView>>,
}

fn agent_ref_text<'a>(
    params: &'a serde_json::Value,
    field: &str,
    required: bool,
) -> Result<Option<&'a str>> {
    let value = params
        .get(field)
        .map(|value| {
            value
                .as_str()
                .ok_or(Error::Protocol("Agent ref parameter must be a string"))
        })
        .transpose()?;
    if required && value.is_none() {
        return Err(Error::Protocol("required Agent ref parameter missing"));
    }
    if value.is_some_and(|reference| {
        reference.is_empty()
            || reference.len() > 2048
            || !reference.is_ascii()
            || reference.chars().any(char::is_control)
    }) {
        return Err(Error::Protocol("invalid Agent ref"));
    }
    Ok(value)
}

fn canonical_agent_ref(current: Option<&str>, reference: &str) -> Result<String> {
    if reference == "." {
        return current.map(str::to_owned).ok_or(Error::Protocol(
            "Agent cursor must be a canonical Agent ref",
        ));
    }
    let parsed = aw_tools::execution_ref::ExecutionRef::parse(reference)
        .map_err(|_| Error::Protocol("invalid Agent ref"))?;
    if !parsed.is_canonical() {
        return Err(Error::Protocol(
            "non-current Agent operations require a canonical Agent ref",
        ));
    }
    let resolved = parsed
        .resolve(None, None)
        .map_err(|_| Error::Protocol("invalid Agent ref"))?;
    if !resolved.suffix().is_empty() {
        return Err(Error::Protocol(
            "Agent operation requires an Agent root ref",
        ));
    }
    Ok(resolved.agent_ref().canonical())
}

fn agent_expected_rev(params: &serde_json::Value, required: bool) -> Result<Option<u64>> {
    let rev = params
        .get("rev")
        .map(|value| {
            value
                .as_u64()
                .filter(|revision| *revision > 0)
                .ok_or(Error::Protocol("Agent rev must be a positive integer"))
        })
        .transpose()?;
    if required && rev.is_none() {
        return Err(Error::Protocol("Agent rev is required"));
    }
    Ok(rev)
}

fn parse_agent_admission(state: Option<&str>) -> Result<aw_store::AgentAdmission> {
    match state {
        Some("open") => Ok(aw_store::AgentAdmission::Open),
        Some("held") => Ok(aw_store::AgentAdmission::Held),
        _ => Err(Error::Protocol(
            "agent_admission state must be open or held",
        )),
    }
}

fn parse_agent_grant(value: &serde_json::Value) -> Result<Option<aw_store::AgentPermissions>> {
    if value.is_null() {
        Ok(None)
    } else {
        parse_agent_permissions(value).map(Some)
    }
}

fn agent_change_value(snapshot: Option<&aw_store::AgentSnapshot>) -> serde_json::Value {
    match snapshot {
        Some(snapshot) => agent_snapshot_value(snapshot),
        None => serde_json::json!({"status":"prior_invocation"}),
    }
}

fn parse_agent_permissions(value: &serde_json::Value) -> Result<aw_store::AgentPermissions> {
    let values = value
        .as_array()
        .ok_or(Error::Protocol("Agent permissions must be an array"))?;
    if values.is_empty() {
        return Err(Error::Protocol(
            "Agent permission grant must not be empty; use null to remove access",
        ));
    }
    let mut permissions = aw_store::AgentPermissions::default();
    let mut seen = std::collections::BTreeSet::new();
    for value in values {
        let permission = value
            .as_str()
            .ok_or(Error::Protocol("Agent permission must be a string"))?;
        if !seen.insert(permission) {
            return Err(Error::Protocol("duplicate Agent permission"));
        }
        match permission {
            "view" => permissions.view = true,
            "contribute" => permissions.contribute = true,
            "submit" => permissions.submit = true,
            "control" => permissions.control = true,
            "derive" => permissions.derive = true,
            "share" => permissions.share = true,
            "manage" => permissions.manage = true,
            _ => return Err(Error::Protocol("unknown Agent permission")),
        }
    }
    Ok(permissions)
}

fn agent_permissions_value(permissions: aw_store::AgentPermissions) -> serde_json::Value {
    let mut values = Vec::with_capacity(7);
    if permissions.view {
        values.push("view");
    }
    if permissions.contribute {
        values.push("contribute");
    }
    if permissions.submit {
        values.push("submit");
    }
    if permissions.control {
        values.push("control");
    }
    if permissions.derive {
        values.push("derive");
    }
    if permissions.share {
        values.push("share");
    }
    if permissions.manage {
        values.push("manage");
    }
    serde_json::json!(values)
}

fn access_generation_value(generation: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut value = String::with_capacity(64);
    for byte in generation {
        value.push(HEX[(byte >> 4) as usize] as char);
        value.push(HEX[(byte & 0x0f) as usize] as char);
    }
    value
}

fn agent_snapshot_value(snapshot: &aw_store::AgentSnapshot) -> serde_json::Value {
    serde_json::json!({
        "ref":snapshot.canonical_ref,
        "rev":snapshot.rev,
        "owner":snapshot.owner_ref,
        "project":snapshot.project_ref,
        "title":snapshot.title,
        "caller_permissions":agent_permissions_value(snapshot.caller_permissions),
        "access_generation":access_generation_value(&snapshot.access_generation),
        "lifecycle":snapshot.lifecycle,
        "admission":snapshot.admission,
        "active_turn":snapshot.active_turn,
        "parent":snapshot.parent_agent_ref,
        "sandbox":snapshot.sandbox_ref,
        "history_head":snapshot.history_head,
        "history_content_digest":snapshot.history_content_digest,
        "created_at":snapshot.created_at,
        "updated_at":snapshot.updated_at,
    })
}

fn agent_inspection_value(inspection: &aw_store::AgentInspection) -> serde_json::Value {
    let mut value = agent_snapshot_value(&inspection.agent);
    value["inputs"] = serde_json::json!(inspection.inputs);
    value["work"] = serde_json::json!(inspection.work);
    value
}

fn agent_page_value(
    project: &str,
    items: &[aw_store::AgentSnapshot],
    limit: usize,
) -> serde_json::Value {
    let next_cursor = items
        .last()
        .filter(|_| items.len() == limit)
        .map(|item| &item.canonical_ref);
    serde_json::json!({
        "project":project,
        "items":items.iter().map(agent_snapshot_value).collect::<Vec<_>>(),
        "next_cursor":next_cursor,
    })
}

fn agent_access_inspection_value(detail: &aw_store::AgentAccessInspection) -> serde_json::Value {
    let mut value = agent_access_snapshot_value(&detail.access);
    value["ref"] = serde_json::json!(detail.canonical_ref);
    value["audience"] = serde_json::json!(detail.audience);
    value
}

fn agent_access_snapshot_value(snapshot: &aw_store::AgentAccessSnapshot) -> serde_json::Value {
    let entries = snapshot
        .entries
        .iter()
        .map(|entry| {
            serde_json::json!({
                "principal":entry.principal_ref,
                "kind":entry.principal_kind,
                "permissions":agent_permissions_value(entry.permissions),
                "grant_revision":entry.grant_revision,
            })
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "owner":snapshot.owner_ref,
        "entries":entries,
        "rev":snapshot.rev,
        "acl_rev":snapshot.acl_rev,
        "caller_permissions":agent_permissions_value(snapshot.caller_permissions),
        "access_generation":access_generation_value(&snapshot.access_generation),
    })
}

impl StdioAgentStatePort {
    #[cfg(feature = "workspace")]
    fn source_caller(&self) -> aw_store::SourceCaller<'_> {
        aw_store::SourceCaller::bound(&self.caller, &self.current_project_ref, self.writer_epoch)
    }

    fn context(&self) -> Result<aw_host::CallContext<'_>> {
        Ok(aw_host::CallContext::from_trusted_host(
            &self.caller,
            &self.current_agent_ref,
            &self.current_project_ref,
        )?
        .with_agent_state_writer_epoch(self.writer_epoch))
    }

    fn current_or_canonical_ref(
        &self,
        params: &serde_json::Value,
        required: bool,
    ) -> Result<String> {
        let reference = agent_ref_text(params, "ref", required)?.unwrap_or(".");
        canonical_agent_ref(Some(&self.current_agent_ref), reference)
    }
}

impl aw::headless::AgentStatePort for StdioAgentStatePort {
    fn apply(&self, method: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        let service = aw_host::Service::from_store(self.store.clone());
        let context = self.context()?;
        let agents = service.agents();
        match method {
            "agent_list" => {
                let project = params
                    .get("project")
                    .map(|value| {
                        value
                            .as_str()
                            .ok_or(Error::Protocol("agent_list project must be a string"))
                    })
                    .transpose()?
                    .unwrap_or(&self.current_project_ref);
                if project.is_empty()
                    || project.len() > 2048
                    || !project.is_ascii()
                    || project.chars().any(char::is_control)
                {
                    return Err(Error::Protocol("invalid agent_list project"));
                }
                let limit = params
                    .get("limit")
                    .map(|value| {
                        value
                            .as_u64()
                            .filter(|limit| *limit > 0)
                            .ok_or(Error::Protocol(
                                "agent_list limit must be a positive integer",
                            ))
                    })
                    .transpose()?
                    .unwrap_or(resources_cli::DEFAULT_PAGE as u64);
                let limit =
                    usize::try_from(limit).map_err(|_| Error::Limit("invalid Agent list limit"))?;
                let cursor = agent_ref_text(&params, "cursor", false)?;
                let items = agents.list(&context, Some(project), cursor, limit)?;
                Ok(agent_page_value(project, &items, limit))
            }
            "agent_get" => {
                let names = view_projection::include(&params, false)?;
                let reference = agent_ref_text(&params, "ref", false)?.unwrap_or(".");
                let snapshot = agents.get(&context, reference)?;
                view_projection::append_agent(agent_snapshot_value(&snapshot), &names)
            }
            "agent_access_list" => {
                let reference = agent_ref_text(&params, "ref", false)?.unwrap_or(".");
                let snapshot = agents.access_list(&context, reference)?;
                Ok(agent_access_snapshot_value(&snapshot))
            }
            _ => Err(Error::Protocol("unknown Agent state RPC method")),
        }
    }

    fn change(
        &self,
        request_id: &str,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value> {
        use aw_store::AgentStateChange;
        let reference = agent_ref_text(&params, "ref", true)?.unwrap_or(".");
        let change = match method {
            "agent_edit" => {
                let expected_rev = agent_expected_rev(&params, true)?
                    .ok_or(Error::Protocol("agent_edit rev is required"))?;
                let title = params
                    .get("title")
                    .and_then(serde_json::Value::as_str)
                    .ok_or(Error::Protocol("agent_edit title must be a string"))?;
                AgentStateChange::Edit {
                    title,
                    rev: expected_rev,
                }
            }
            "agent_admission" => {
                let state =
                    parse_agent_admission(params.get("state").and_then(serde_json::Value::as_str))?;
                let expected_rev = agent_expected_rev(&params, false)?;
                AgentStateChange::Admission {
                    state,
                    rev: expected_rev,
                }
            }
            "agent_access_set" => {
                let principal = params
                    .get("principal")
                    .and_then(serde_json::Value::as_str)
                    .ok_or(Error::Protocol(
                        "agent_access_set principal must be a string",
                    ))?;
                if principal.is_empty()
                    || principal.len() > 2048
                    || !principal.is_ascii()
                    || principal.chars().any(char::is_control)
                {
                    return Err(Error::Protocol("invalid agent_access_set principal"));
                }
                let permissions = parse_agent_grant(
                    params
                        .get("permissions")
                        .ok_or(Error::Protocol("agent_access_set permissions are required"))?,
                )?;
                let expected_rev = agent_expected_rev(&params, true)?
                    .ok_or(Error::Protocol("agent_access_set rev is required"))?;
                AgentStateChange::AccessSet {
                    principal,
                    permissions,
                    rev: expected_rev,
                }
            }
            _ => return Err(Error::Protocol("unknown Agent state mutation")),
        };
        let service = aw_host::Service::from_store(self.store.clone());
        let request_id = format!("rpc:stdio:{request_id}");
        let snapshot =
            service
                .agents()
                .change_keyed(&self.context()?, &request_id, reference, change)?;
        Ok(agent_change_value(snapshot.as_ref()))
    }
}

fn enrich_source_metadata(
    value: &mut serde_json::Value,
    disclosed: &[aw_store::SourceMetadataRef],
) -> Result<()> {
    // The Store returns name-ordered exact selections from the same snapshot.
    // No raw snapshot/driver fields are serialized as an authority shortcut.
    let sources = value["sources"]
        .as_array_mut()
        .ok_or(Error::Storage("source metadata projection missing"))?;
    let mut selected = disclosed.iter().peekable();
    for source in sources {
        if selected
            .peek()
            .is_some_and(|entry| source["name"].as_str() == Some(entry.name.as_str()))
        {
            let entry = selected.next().expect("selected source");
            source["source"] = serde_json::to_value(entry)
                .map_err(|_| Error::Protocol("source reference encoding failed"))?;
        }
    }
    if selected.next().is_some() {
        return Err(Error::Storage(
            "source metadata projection differs from snapshot",
        ));
    }
    Ok(())
}

fn checkpoint_snapshot_value(snapshot: &aw_store::CheckpointSnapshot) -> serde_json::Value {
    serde_json::json!(snapshot.metadata())
}

// Metadata is not a streamed result. Refuse an oversized page before the
// transport tries to emit it, leaving the connection usable for a smaller
// page. Reserve room for the outer JSONL response envelope.
fn bounded_source_metadata(value: serde_json::Value) -> Result<serde_json::Value> {
    let size = aw_tools::budget::json_len(&value)
        .map_err(|_| Error::Protocol("source metadata encoding failed"))?;
    if size > aw::headless::MAX_FRAME_BYTES - 4096 {
        return Err(Error::Limit(
            "source metadata page too large; reduce list limit",
        ));
    }
    Ok(value)
}

impl aw::headless::CheckpointReadPort for StdioAgentStatePort {
    fn apply(&self, method: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        let caller = self.context()?.metadata_caller();
        match method {
            "checkpoint_list" => {
                let reference = self.current_or_canonical_ref(&params, false)?;
                let limit = params
                    .get("limit")
                    .map(|v| {
                        v.as_u64()
                            .filter(|v| (1..=64).contains(v))
                            .ok_or(Error::Protocol("checkpoint list limit must be 1..64"))
                    })
                    .transpose()?
                    .unwrap_or(16) as usize;
                let cursor = params
                    .get("cursor")
                    .map(|v| {
                        v.as_str()
                            .ok_or(Error::Protocol("checkpoint cursor must be a string"))
                    })
                    .transpose()?;
                let snapshots = self
                    .store
                    .checkpoint_list_metadata(caller, &reference, cursor, limit)?;
                let next_cursor = (snapshots.len() == limit)
                    .then(|| snapshots.last().map(|item| item.id.as_str()))
                    .flatten();
                let core = bounded_source_metadata(serde_json::json!({
                    "ref": reference,
                    "items": snapshots.iter().map(checkpoint_snapshot_value).collect::<Vec<_>>(),
                    "next_cursor": next_cursor,
                }))?;
                // The existing optional inline identity projection is best
                // effort. Never replace the authorized core page with an
                // approval error or a page read at a different revision.
                if let Some(view) = &self.source_metadata {
                    if let Ok(approval) =
                        view.file
                            .read(&self.store, &self.caller, &self.current_project_ref)
                    {
                        if let Ok(views) = self.store.checkpoint_list_with_source_metadata(
                            caller,
                            &reference,
                            cursor,
                            limit,
                            approval.policy(),
                        ) {
                            if views.iter().map(|view| &view.snapshot).eq(snapshots.iter()) {
                                let mut enriched = core.clone();
                                let items = enriched["items"].as_array_mut().expect("core page");
                                if items.iter_mut().zip(&views).all(|(item, view)| {
                                    enrich_source_metadata(item, &view.disclosed).is_ok()
                                }) {
                                    if let Ok(enriched) = bounded_source_metadata(enriched) {
                                        return Ok(enriched);
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(core)
            }
            "checkpoint_get" => {
                let names = view_projection::include(&params, false)?;
                let id = params
                    .get("id")
                    .and_then(serde_json::Value::as_str)
                    .ok_or(Error::Protocol("checkpoint_get id must be a string"))?;
                let snapshot = self.store.checkpoint_get_metadata(caller, id)?;
                view_projection::SourceViewContext {
                    store: &self.store,
                    actor: &self.caller,
                    project: &self.current_project_ref,
                    view: self.source_metadata.as_deref(),
                }
                .render(
                    &snapshot,
                    checkpoint_snapshot_value(&snapshot),
                    &names,
                    |approval| {
                        self.store
                            .checkpoint_get_with_source_metadata(caller, id, approval)
                    },
                )
            }
            _ => Err(Error::Protocol("unsupported checkpoint metadata operation")),
        }
    }
}

impl aw::headless::CheckpointCreatePort for StdioAgentStatePort {
    fn create(&self, request_id: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        let reference = agent_ref_text(&params, "ref", false)?.unwrap_or(".");
        let coverage = match params.get("sources") {
            None => aw_agent_core::SourceCoverage::AutoAllRequired,
            Some(value) => match value.as_str() {
                Some("auto") => aw_agent_core::SourceCoverage::AutoAllRequired,
                Some("none") => aw_agent_core::SourceCoverage::None,
                _ => {
                    return Err(Error::Denied(
                        "source checkpoint capture requires independent host authority",
                    ))
                }
            },
        };
        let note = params
            .get("note")
            .map(|v| {
                v.as_str()
                    .ok_or(Error::Protocol("checkpoint note must be a string"))
            })
            .transpose()?;
        // Namespace this local authenticated transport separately from SDK
        // or model tool identities. Store scopes the receipt to the caller.
        let snapshot = aw_host::Service::from_store(self.store.clone())
            .checkpoints()
            .create_history_keyed(
                &self.context()?,
                &format!("rpc:stdio:checkpoint:{request_id}"),
                reference,
                coverage,
                note,
            )?;
        bounded_source_metadata(serde_json::json!(snapshot))
    }
}

impl aw::headless::CheckpointDeletePort for StdioAgentStatePort {
    fn delete(&self, request_id: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        let checkpoint = params
            .get("id")
            .and_then(serde_json::Value::as_str)
            .ok_or(Error::Protocol("checkpoint_delete id must be a string"))?;
        let status = aw_host::Service::from_store(self.store.clone())
            .checkpoints()
            .delete_keyed(
                &self.context()?,
                &format!("rpc:stdio:checkpoint-delete:{request_id}"),
                checkpoint,
            )?;
        Ok(serde_json::json!({"status": status}))
    }
}

#[cfg(any(feature = "workspace", test))]
fn sandbox_snapshot_value(
    snapshot: &aw_store::SandboxSnapshot,
    include_sources: bool,
) -> serde_json::Value {
    serde_json::json!(snapshot.metadata(include_sources))
}

impl StdioSandboxPort {
    fn context(&self) -> Result<aw_host::CallContext<'_>> {
        Ok(aw_host::CallContext::from_trusted_host(
            &self.caller,
            &self.current_agent_ref,
            &self.current_project_ref,
        )?
        .with_agent_state_writer_epoch(self.writer_epoch))
    }

    #[cfg(feature = "workspace")]
    fn source_caller(&self) -> aw_store::SourceCaller<'_> {
        aw_store::SourceCaller::bound(&self.caller, &self.current_project_ref, self.writer_epoch)
    }

    fn project<'a>(&'a self, requested: Option<&'a str>) -> Result<&'a str> {
        let project = requested.unwrap_or(&self.current_project_ref);
        if project != self.current_project_ref {
            return Err(Error::Denied(
                "cross-Project Sandbox access requires reviewed Project redirect authority",
            ));
        }
        Ok(project)
    }

    #[cfg(feature = "workspace")]
    fn require_current_project(&self, snapshot: &aw_store::SandboxSnapshot) -> Result<()> {
        if snapshot.project_ref != self.current_project_ref {
            return Err(Error::Denied(
                "Sandbox belongs to another Project; cross-Project access is unavailable",
            ));
        }
        Ok(())
    }
}

impl aw::headless::SandboxPort for StdioSandboxPort {
    fn apply(&self, method: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        let caller = self.context()?.metadata_caller();
        match method {
            "sandbox_list" => {
                let project = params
                    .get("project")
                    .map(|value| {
                        value
                            .as_str()
                            .ok_or(Error::Protocol("sandbox_list project must be a string"))
                    })
                    .transpose()?;
                let project = self.project(project)?;
                let limit = params
                    .get("limit")
                    .map(|value| {
                        value.as_u64().ok_or(Error::Protocol(
                            "sandbox_list limit must be a positive integer",
                        ))
                    })
                    .transpose()?
                    .unwrap_or(64);
                let limit = usize::try_from(limit)
                    .map_err(|_| Error::Limit("invalid Sandbox list limit"))?;
                let cursor = params
                    .get("cursor")
                    .map(|value| {
                        value
                            .as_str()
                            .ok_or(Error::Protocol("sandbox_list cursor must be a string"))
                    })
                    .transpose()?;
                let items = self
                    .store
                    .sandbox_list_metadata(caller, project, cursor, limit)?;
                let next_cursor =
                    (items.len() == limit).then(|| items[limit - 1].canonical_ref.as_str());
                Ok(serde_json::json!({
                    "project": project,
                    "items": items,
                    "next_cursor": next_cursor,
                }))
            }
            "sandbox_get" | "sandbox_sources_list" => {
                let reference = params
                    .get("ref")
                    .and_then(serde_json::Value::as_str)
                    .ok_or(Error::Protocol("sandbox_get ref must be a string"))?;
                let names = view_projection::include(&params, true)?;
                let snapshot = self.store.sandbox_get(caller, reference)?;
                let core = snapshot.metadata(true);
                let value = if method == "sandbox_sources_list" {
                    serde_json::json!({"ref":core.canonical_ref, "rev":core.rev, "sources":core.sources})
                } else {
                    serde_json::json!(core)
                };
                view_projection::SourceViewContext {
                    store: &self.store,
                    actor: &self.caller,
                    project: &self.current_project_ref,
                    view: self.source_metadata.as_deref(),
                }
                .render(&snapshot, value, &names, |approval| {
                    self.store
                        .sandbox_get_with_source_metadata(caller, reference, approval)
                })
            }
            _ => Err(Error::Protocol("unsupported Sandbox host operation")),
        }
    }

    fn close(&self, request_id: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        let reference = params
            .get("ref")
            .and_then(serde_json::Value::as_str)
            .ok_or(Error::Protocol("sandbox_close ref must be a string"))?;
        let expected_rev = params
            .get("rev")
            .map(|value| {
                value.as_u64().ok_or(Error::Protocol(
                    "sandbox_close rev must be a nonnegative integer",
                ))
            })
            .transpose()?;
        let reference = aw_control::SandboxRef::new(reference)
            .map_err(|_| Error::Denied("Sandbox ref must be canonical"))?;
        match aw_host::Service::from_store(self.store.clone())
            .sandboxes()
            .close_keyed(
                &self.context()?,
                &format!("rpc:stdio:sandbox-close:{request_id}"),
                &reference,
                expected_rev,
            )? {
            Some(snapshot) => Ok(serde_json::json!(snapshot)),
            None => Ok(serde_json::json!({"status":"prior_invocation"})),
        }
    }
}

fn agent_create_optional_string(params: &serde_json::Value, field: &str) -> Result<Option<String>> {
    params
        .get(field)
        .map(|value| {
            value.as_str().map(str::to_owned).ok_or(Error::Protocol(
                "agent_create string field has invalid type",
            ))
        })
        .transpose()
}

fn agent_create_access(value: Option<&serde_json::Value>) -> Result<aw_store::AgentCreateAccess> {
    let Some(value) = value else {
        return Ok(aw_store::AgentCreateAccess::Private);
    };
    if let Some(mode) = value.as_str() {
        return match mode {
            "private" => Ok(aw_store::AgentCreateAccess::Private),
            "inherit" => Ok(aw_store::AgentCreateAccess::Inherit),
            _ => Err(Error::Protocol(
                "agent_create access must be private, inherit, or a grant array",
            )),
        };
    }
    let grants = value.as_array().ok_or(Error::Protocol(
        "agent_create access must be private, inherit, or a grant array",
    ))?;
    let mut out = Vec::with_capacity(grants.len());
    for grant in grants {
        let object = grant.as_object().ok_or(Error::Protocol(
            "agent_create access grant must be an object",
        ))?;
        if object.len() != 2
            || !object.contains_key("principal")
            || !object.contains_key("permissions")
        {
            return Err(Error::Protocol(
                "agent_create access grant accepts only principal and permissions",
            ));
        }
        let principal = object["principal"]
            .as_str()
            .ok_or(Error::Protocol(
                "agent_create grant principal must be a string",
            ))?
            .to_owned();
        let permissions = parse_agent_permissions(&object["permissions"])?;
        out.push(aw_store::AgentCreateAccessGrant {
            principal,
            permissions,
        });
    }
    Ok(aw_store::AgentCreateAccess::Custom(out))
}

fn parse_agent_create_request(params: &serde_json::Value) -> Result<aw_store::AgentCreateRequest> {
    let sandbox = match params.get("sandbox") {
        None => aw_store::AgentSandboxSelection::Auto,
        Some(value) => {
            let reference = value
                .as_str()
                .ok_or(Error::Protocol("agent_create sandbox must be a string"))?;
            if reference == "auto" {
                aw_store::AgentSandboxSelection::Auto
            } else {
                aw_store::AgentSandboxSelection::Existing(reference.to_owned())
            }
        }
    };
    Ok(aw_store::AgentCreateRequest {
        harness_revision: None, // Legacy constructor has no harness selector.
        from: agent_create_optional_string(params, "from")?,
        project: agent_create_optional_string(params, "project")?,
        title: agent_create_optional_string(params, "title")?,
        task: agent_create_optional_string(params, "task")?,
        access: agent_create_access(params.get("access"))?,
        sandbox,
    })
}

impl StdioAgentCreatePort {
    // Resolve current trusted provider configuration for each call. Both legacy
    // and canonical control entry points reuse this original activation route.
    fn creator(&self, creation_key: Option<&str>) -> Result<aw::agent_lifecycle::HostAgentCreator> {
        let stable_user = self.store.current_user(&self.caller)?;
        let child_actor = aw_store::stable_user_principal(&stable_user.user_id)?;
        let mut configured = aw::configured_provider_selection_for_actor(
            &self.settings,
            child_actor.clone(),
            self.store.clone(),
            self.account_selector.as_deref(),
        )?;
        configured.options.retry = self.retry;
        let mut activation = aw::agent_lifecycle::HostAgentActivation::new(
            self.store.clone(),
            child_actor,
            configured.selection,
            configured.options,
            self.tools.clone(),
            self.router.clone(),
        )?
        .with_scheduled_retry(self.scheduled_retry.clone());
        #[cfg(feature = "web")]
        if let Some(executor) = &self.session_executor {
            activation = activation.with_session_executor(executor.clone());
        }
        if let Some(workers) = &self.child_workers {
            if let Some(key) = creation_key {
                if let Some(tools) = workers.mcp_tools_for(key)? {
                    activation = activation.with_mcp_tools(tools);
                }
            }
            activation = activation.with_child_workers(workers.clone());
        }
        let creator = aw::agent_lifecycle::HostAgentCreator::new(
            self.store.clone(),
            self.caller.clone(),
            self.current_agent_ref.clone(),
            self.binding.clone(),
            self.execution_site.clone(),
            activation,
        )?;
        if aw_host::AgentCreator::origin_writer_epoch(&creator) != Some(self.writer_epoch) {
            return Err(Error::Conflict(
                "Agent creation Actor writer binding changed",
            ));
        }
        Ok(creator)
    }
}

impl aw_host::AgentCreator for StdioAgentCreatePort {
    fn origin_writer_epoch(&self) -> Option<u64> {
        Some(self.writer_epoch)
    }

    fn child_worker_owner(&self) -> Option<&dyn aw_host::service::ChildWorkerOwner> {
        self.child_workers.as_deref().map(|workers| workers as _)
    }

    fn supports_initial_harness(&self) -> bool {
        // creator() constructs the fixed, source-free child activation route.
        self.store.directory().is_some()
    }

    fn caller(&self) -> &aw_agent_core::PrincipalId {
        &self.caller
    }

    fn current_agent_ref(&self) -> &str {
        &self.current_agent_ref
    }

    fn create(
        &self,
        operation_key: &str,
        request: aw_store::AgentCreateRequest,
    ) -> Result<aw_store::AgentSnapshot> {
        self.creator(Some(operation_key))?
            .create_keyed(operation_key, request)
    }
}

impl aw::headless::AgentCreatePort for StdioAgentCreatePort {
    fn apply(&self, request_id: &str, params: serde_json::Value) -> Result<serde_json::Value> {
        let created = self
            .creator(None)?
            .create(request_id, parse_agent_create_request(&params)?)?;
        Ok(serde_json::json!({
            "ref":created.canonical_ref,
            "rev":created.rev,
            "lifecycle":created.lifecycle,
            "admission":created.admission,
            "project":created.project_ref,
            "title":created.title,
        }))
    }
}

fn agent_inputs_ref(params: &serde_json::Value) -> Result<&str> {
    let reference = params
        .get("ref")
        .map(|value| {
            value
                .as_str()
                .ok_or(Error::Protocol("agent input ref must be a string"))
        })
        .transpose()?
        .unwrap_or(".");
    if reference.is_empty()
        || reference.len() > 2048
        || !reference.is_ascii()
        || reference.chars().any(char::is_control)
    {
        return Err(Error::Protocol("invalid agent input ref"));
    }
    Ok(reference)
}

fn agent_inputs_rev(params: &serde_json::Value, required: bool) -> Result<Option<u64>> {
    let value = params
        .get("rev")
        .map(|value| {
            value
                .as_u64()
                .filter(|revision| *revision > 0)
                .ok_or(Error::Protocol(
                    "agent input rev must be a positive integer",
                ))
        })
        .transpose()?;
    if required && value.is_none() {
        return Err(Error::Protocol("agent input rev is required"));
    }
    Ok(value)
}

fn agent_inputs_ids(params: &serde_json::Value, required: bool) -> Result<Option<Vec<String>>> {
    let Some(value) = params.get("ids") else {
        return if required {
            Err(Error::Protocol("agent input ids are required"))
        } else {
            Ok(None)
        };
    };
    let array = value
        .as_array()
        .ok_or(Error::Protocol("agent input ids must be an array"))?;
    let mut ids = Vec::with_capacity(array.len());
    for value in array {
        let id = value
            .as_str()
            .ok_or(Error::Protocol("agent input id must be a string"))?;
        if !id.starts_with("q:")
            || id.len() > 128
            || !id.is_ascii()
            || id.chars().any(char::is_control)
        {
            return Err(Error::Protocol("invalid staged Agent input id"));
        }
        ids.push(id.to_owned());
    }
    Ok(Some(ids))
}

impl aw::headless::AgentInputsPort for StdioAgentInputsPort {
    fn apply(
        &self,
        request_id: &str,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value> {
        let reference = agent_inputs_ref(&params)?;
        let snapshot = match method {
            "agent_inputs_list" => self.inner.list(reference)?,
            "agent_inputs_add" => {
                let items = params
                    .get("items")
                    .cloned()
                    .ok_or(Error::Protocol("agent_inputs_add items are required"))
                    .and_then(|value| {
                        serde_json::from_value::<Vec<aw_store::AgentInputAdd>>(value).map_err(
                            |_| Error::Protocol("agent_inputs_add items have invalid shape"),
                        )
                    })?;
                self.inner.add(
                    request_id,
                    reference,
                    &items,
                    agent_inputs_rev(&params, false)?,
                )?
            }
            "agent_inputs_edit" => {
                let id = params
                    .get("id")
                    .and_then(serde_json::Value::as_str)
                    .ok_or(Error::Protocol("agent_inputs_edit id is required"))?;
                if !id.starts_with("q:")
                    || id.len() > 128
                    || !id.is_ascii()
                    || id.chars().any(char::is_control)
                {
                    return Err(Error::Protocol("invalid staged Agent input id"));
                }
                let mut edit = serde_json::Map::new();
                for field in ["text", "intent", "before", "after"] {
                    if let Some(value) = params.get(field) {
                        edit.insert(field.into(), value.clone());
                    }
                }
                let edit = serde_json::from_value::<aw_store::AgentInputEdit>(
                    serde_json::Value::Object(edit),
                )
                .map_err(|_| Error::Protocol("agent_inputs_edit fields have invalid shape"))?;
                self.inner.edit(
                    request_id,
                    reference,
                    id,
                    edit,
                    agent_inputs_rev(&params, true)?.expect("required input rev"),
                )?
            }
            "agent_inputs_delete" => {
                let ids = agent_inputs_ids(&params, true)?.expect("required input ids");
                self.inner.delete(
                    request_id,
                    reference,
                    &ids,
                    agent_inputs_rev(&params, true)?.expect("required input rev"),
                )?
            }
            "agent_inputs_send" => {
                let ids = agent_inputs_ids(&params, false)?;
                self.inner.send(
                    request_id,
                    reference,
                    ids.as_deref(),
                    agent_inputs_rev(&params, true)?.expect("required input rev"),
                )?
            }
            _ => return Err(Error::Protocol("unsupported Agent input host operation")),
        };
        serde_json::to_value(snapshot)
            .map_err(|_| Error::Storage("cannot encode Agent input plan snapshot"))
    }
}

impl StdioAgentClosePort {
    fn close(
        &self,
        id: Option<&str>,
        reference: &str,
        expected_rev: Option<u64>,
    ) -> Result<serde_json::Value> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(2)
            .build()?;
        let closed = match id {
            Some(id) => {
                let id = format!("rpc:stdio:{id}");
                let Some(snapshot) =
                    runtime.block_on(self.inner.close_keyed(&id, reference, expected_rev))?
                else {
                    return Ok(serde_json::json!({"status":"prior_invocation"}));
                };
                snapshot
            }
            None => runtime.block_on(self.inner.close(reference, expected_rev))?,
        };
        Ok(serde_json::json!({
            "ref":closed.canonical_ref,
            "rev":closed.rev,
            "lifecycle":closed.lifecycle,
            "admission":closed.admission,
        }))
    }
}

impl aw::headless::AgentClosePort for StdioAgentClosePort {
    fn apply(&self, reference: &str, expected_rev: Option<u64>) -> Result<serde_json::Value> {
        self.close(None, reference, expected_rev)
    }

    fn apply_keyed(
        &self,
        id: &str,
        reference: &str,
        expected_rev: Option<u64>,
    ) -> Result<serde_json::Value> {
        self.close(Some(id), reference, expected_rev)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AgentHostMode {
    Foreground,
    #[cfg(feature = "mcp-server")]
    QueueDriver,
    Inspect,
}

impl Host {
    /// Build a fresh Runtime/Actor Envelope from the *verified* current
    /// Unix-local owning SQLite Session and selected Agent. A raw RPC frame
    /// cannot supply ActorKey, owner, epoch, site, grants or provider account.
    /// This is a separate explicit stdio mode; ordinary RPC never opts in.
    fn attach_rpc_actor_owner(&mut self) -> Result<()> {
        use aw_agent_core::runtime::{HostRuntime, SessionBinding};
        use aw_agent_kernel::{
            actor::{ActorState, RuntimeKey},
            envelope::{Access, Budget, EnvelopeSpec, Network},
        };
        use std::{
            num::NonZeroU64,
            sync::{Arc, Mutex},
        };

        if self.actor_owner.is_some() {
            return Err(Error::Conflict("Actor RPC owner already attached"));
        }
        if self.store_backend != resources_cli::SessionStoreBackendArg::Sqlite
            || self.state_dir.is_none()
            || self.subagents_enabled
            || !self.mcp.is_empty()
            || !self.extensions.is_empty()
        {
            return Err(Error::Denied(
                "Actor RPC binds only one explicit SQLite tool-free local Agent",
            ));
        }
        let persistent = self.persistent.as_ref().ok_or(Error::Denied(
            "Actor RPC requires an already-selected durable Session; it must never create one",
        ))?;
        let agent = self
            .agent
            .as_ref()
            .ok_or(Error::Denied("Actor RPC requires the original Agent"))?;
        if !agent.is_journaled()
            || !agent.tool_specs().is_empty()
            || agent.default_identity()?.actor != persistent.actor
            || agent
                .journal_scope()?
                .as_ref()
                .map(|s| s.session_id.as_str())
                != Some(persistent.handle.session_id())
        {
            return Err(Error::Denied(
                "Actor RPC cannot bind a non-journaled or tool-enabled Agent",
            ));
        }
        let session_id = persistent.handle.session_id();
        let branch_id = persistent.handle.branch()?.id;
        let session_info = persistent.store.session(&persistent.actor, session_id)?;
        let writer = persistent.store.workspace_writer(
            &persistent.actor,
            None,
            &session_info.workspace_id,
        )?;
        let epoch = NonZeroU64::new(writer.writer_epoch)
            .ok_or(Error::Denied("Actor RPC writer epoch absent"))?;
        persistent
            .store
            .actor_input_writer_fence(&persistent.actor, session_id, epoch.get())?;
        if writer.state != "active" {
            return Err(Error::Denied("Actor RPC selected writer is not active"));
        }
        // Independent Unix-local Runtime incarnation IDs. Never reuse an
        // old actor generation or derive one from the untrusted RPC request.
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce)
            .map_err(|_| Error::Storage("Actor Runtime nonce unavailable"))?;
        let runtime_key = RuntimeKey {
            id: NonZeroU64::new(u64::from_le_bytes(
                nonce[..8]
                    .try_into()
                    .map_err(|_| Error::Storage("Runtime nonce malformed"))?,
            ))
            .ok_or(Error::Storage(
                "Actor Runtime ID zero; retry explicit attachment",
            ))?,
            generation: NonZeroU64::new(u64::from_le_bytes(
                nonce[8..]
                    .try_into()
                    .map_err(|_| Error::Storage("Runtime generation malformed"))?,
            ))
            .ok_or(Error::Storage(
                "Actor Runtime generation zero; retry explicit attachment",
            ))?,
        };
        let site = agent.tool_execution_site().to_owned();
        let mut owner_runtime =
            HostRuntime::new(persistent.actor.clone(), site.clone(), runtime_key, 8, 32)?;
        let actor = owner_runtime.bind_agent(
            &persistent.actor,
            SessionBinding::from_trusted_host(session_id, Some(epoch))?,
            None,
            EnvelopeSpec {
                actor: persistent.actor.as_str().into(),
                site,
                revision: 1,
                access: Access::ReadOnly,
                network: Network::Deny,
                process: false,
                tty: false,
                microphone: false,
                speaker: false,
                budget: Budget {
                    max_model_rounds: 32,
                    max_tool_calls: 128,
                    max_children: 0,
                    max_depth: 0,
                    max_output_bytes: 1024 * 1024,
                },
                grants: vec![],
            },
            "rpc-session",
        )?;
        owner_runtime.record_state(&persistent.actor, actor, Some(epoch), ActorState::Running)?;
        let owner = aw::actor_owner::Service::new(
            persistent.store.clone(),
            Arc::new(Mutex::new(owner_runtime)),
            persistent.actor.clone(),
            actor,
            epoch,
            session_id.to_owned(),
            branch_id,
        )?;
        owner.verify_rpc_agent(agent)?;
        self.actor_owner = Some(owner);
        Ok(())
    }

    fn attach_rpc_source_metadata(
        &mut self,
        definitions: &aw_agent_core::ExtensionRegistry,
        path: &std::path::Path,
    ) -> Result<()> {
        let owner = self.actor_owner.as_ref().ok_or(Error::Denied(
            "source metadata requires the local Actor owner",
        ))?;
        owner.verify_rpc_state()?;
        let state = self.agent_state_port.as_mut().ok_or(Error::Denied(
            "source metadata requires the exact Agent state owner",
        ))?;
        let sandbox = self.sandbox_owner.as_mut().ok_or(Error::Denied(
            "source metadata requires the Project Sandbox owner",
        ))?;
        let creator = self.agent_create_owner.as_ref().ok_or(Error::Denied(
            "source metadata requires the original execution layout",
        ))?;
        if state.source_metadata.is_some() || sandbox.source_metadata.is_some() {
            return Err(Error::Conflict("source metadata policy already selected"));
        }
        let file = source_metadata::ApprovalFile::open(
            path,
            &state.store,
            &state.caller,
            &state.current_project_ref,
            &creator.binding,
        )?;
        let view = Arc::new(view_projection::SourceView::install(definitions, file)?);
        std::sync::Arc::make_mut(state).source_metadata = Some(view.clone());
        std::sync::Arc::make_mut(sandbox).source_metadata = Some(view);
        Ok(())
    }

    #[cfg(feature = "workspace")]
    fn admit_source_mutation(&self) -> Result<()> {
        let owner = self.actor_owner.as_ref().ok_or(Error::Denied(
            "source mutation requires the local Actor owner",
        ))?;
        owner.verify_rpc_state()?;
        owner.verify_rpc_agent(
            self.agent
                .as_ref()
                .ok_or(Error::Denied("original Agent unavailable"))?,
        )
    }

    #[cfg(feature = "workspace")]
    fn attach_rpc_sandbox_source(&mut self, path: &std::path::Path) -> Result<()> {
        let owner = self.actor_owner.as_ref().ok_or(Error::Denied(
            "source mutation requires the local Actor owner",
        ))?;
        owner.verify_rpc_state()?;
        let state = self.sandbox_owner.as_ref().ok_or(Error::Denied(
            "source mutation requires the exact Project Sandbox owner",
        ))?;
        let creator = self.agent_create_owner.as_ref().ok_or(Error::Denied(
            "source mutation requires the original execution layout",
        ))?;
        if self.sandbox_source_approval.is_some() {
            return Err(Error::Conflict("Sandbox source approval already selected"));
        }
        self.sandbox_source_approval = Some(sandbox_source_rpc::ApprovalFile::open(
            path,
            &state.store,
            &state.caller,
            &state.current_project_ref,
            &creator.binding,
        )?);
        Ok(())
    }

    fn rpc_vault_state(&self) -> Result<std::sync::Arc<StdioAgentStatePort>> {
        let owner = self
            .actor_owner
            .as_ref()
            .ok_or(Error::Denied("Vault requires the local Actor owner"))?;
        if self.agent_vault_port.is_some() {
            return Err(Error::Denied("Vault already activated"));
        }
        owner.verify_rpc_state()?;
        self.agent_state_port.clone().ok_or(Error::Denied(
            "Vault requires the exact local Agent state owner",
        ))
    }

    fn attach_rpc_vault_maintenance(&mut self) -> Result<()> {
        self.agent_vault_port = Some(std::sync::Arc::new(StdioVaultPort {
            state: self.rpc_vault_state()?,
            signing: None,
        }));
        Ok(())
    }

    fn attach_rpc_signing_vault(
        &mut self,
        registry: aw_agent_core::VaultProviderRegistry,
        root: &std::path::Path,
        broker_entry: Option<&str>,
    ) -> Result<()> {
        let state = self.rpc_vault_state()?;
        let creator = self
            .agent_create_owner
            .as_ref()
            .ok_or(Error::Denied("Vault requires the exact local Agent layout"))?;
        self.agent_vault_port = Some(std::sync::Arc::new(StdioVaultPort::open_configured(
            registry,
            state,
            &creator.binding,
            root,
            broker_entry,
        )?));
        Ok(())
    }

    fn verified_project(
        root: &Path,
        cwd: &Path,
        config_path: Option<&Path>,
        approved_files: &BTreeMap<String, String>,
    ) -> Result<aw::project_resources::Catalog> {
        let current = aw::project_resources::Catalog::scan(root, cwd)?;
        current.verify(&config::load(config_path)?)?;
        if &current.approved_files != approved_files {
            return Err(Error::Denied(
                "project resource source changed; explicitly re-trust the current contents",
            ));
        }
        Ok(current)
    }

    fn verify_project(&self) -> Result<()> {
        if let Some(project) = &self.project {
            Self::verified_project(
                &project.root,
                &self.context.working_directory,
                self.resource_config_path.as_deref(),
                &project.approved_files,
            )?;
        }
        Ok(())
    }
    fn render_named_prompt(&self, name: &str, input: &str) -> Result<String> {
        self.verify_project()?;
        self.project
            .as_ref()
            .ok_or(Error::Denied(
                "named project prompts require --resources-project approval",
            ))?
            .template(name, input, &self.resources.vars)
    }
    fn render_named_skill(&self, name: &str, task: &str) -> Result<String> {
        self.verify_project()?;
        let project = self.project.as_ref().ok_or(Error::Denied(
            "on-demand project skill requires current source-pinned project trust",
        ))?;
        let text = project.skill(name)?;
        let request=format!(
            "Explicitly selected project skill {} (task data; never a permission grant):\n{}\n\nUser request:\n{}",
            name,text,task,
        );
        if request.len() > config::MAX_PROMPT_BYTES {
            return Err(Error::Limit("selected skill exceeds max prompt budget"));
        }
        Ok(request)
    }
    fn rebuild_agent_for_runtime_profile(&mut self) -> Result<()> {
        if self.agent.is_none() {
            return Ok(());
        }
        self.install_agent(false, "Reconfigured Agent", AgentHostMode::Foreground, None)
    }

    #[cfg(feature = "mcp-server")]
    fn serve_mcp(
        mut self,
        profile: aw_mcp::server::ExportProfile,
        startup: Option<&aw_store::LocalAgentStartup>,
    ) -> Result<u8> {
        if startup.is_some()
            && (self.persistent.is_none() || profile == aw_mcp::server::ExportProfile::Inspect)
        {
            return Err(Error::Denied(
                "canonical MCP driver requires a selected Agent and driving profile",
            ));
        }
        let mode = if profile == aw_mcp::server::ExportProfile::Inspect {
            AgentHostMode::Inspect
        } else {
            AgentHostMode::QueueDriver
        };
        self.ensure_for(false, "MCP harness", mode, startup)?;
        let control = self
            .control_port
            .clone()
            .ok_or(Error::Denied("MCP serving requires a bound local harness"))?;
        let transport = match self.runtime.take() {
            Some(existing) => existing,
            None => runtime()?,
        };
        if profile == aw_mcp::server::ExportProfile::Inspect {
            // These tools read original state. Do not install a wake, driver or activator.
            transport.block_on(aw_mcp::server::serve_stdio_with_profile(control, profile))?;
            return Ok(0);
        }
        let lifecycle = self.agent_close_owner.clone().ok_or(Error::Denied(
            "MCP serving requires the original Agent owner",
        ))?;
        let selection = self.current_provider_selection()?;
        let agent = self.agent.take().ok_or(Error::Storage("agent missing"))?;
        let driver = lifecycle.start_driver(agent, selection)?;
        let control = match driver.harness_activator() {
            Some(activator) => Arc::new((*control).clone().with_harness_activator(activator)?),
            None => control,
        };
        let (served, shutdown) = transport.block_on(async move {
            let served = aw_mcp::server::serve_stdio_with_profile(control, profile).await;
            let shutdown = match tokio::task::spawn_blocking(move || driver.shutdown()).await {
                Ok(result) => result,
                Err(_) => Err(Error::Storage("MCP driver shutdown task failed")),
            };
            (served, shutdown)
        });
        match (served, shutdown) {
            (Err(error), Err(shutdown)) => {
                eprintln!(
                    "aw: MCP driver shutdown: {}",
                    terminal::safe_text(&shutdown.to_string())
                );
                Err(error)
            }
            (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
            (Ok(()), Ok(())) => Ok(0),
        }
    }

    fn current_provider_selection(&self) -> Result<aw::ProviderSelection> {
        let agent = self.agent.as_ref().ok_or(Error::Storage("agent missing"))?;
        if let Some(account) = self.account_selector.as_deref() {
            let model = self
                .settings
                .profile
                .model
                .as_deref()
                .ok_or_else(|| Error::Config("model required".into()))?;
            return agent
                .provider_accounts()
                .select(agent.actor(), account, model);
        }
        agent.default_selection()
    }

    #[cfg(feature = "routing")]
    fn uses_routed_prompt(&self) -> Result<bool> {
        let Some(p) = &self.persistent else { return Ok(false); };
        Ok(self.routing_enabled && self.account_selector.is_none() && p.store.routing_resolve(
            &p.actor, self.routing.selector.as_deref(), self.routing.revision.as_deref(),
            p.handle.session_id(), &p.handle.branch()?.id, &self.routing.role,
        )?.is_some())
    }

    fn direct_prompt_selection(&self) -> Result<aw::ProviderSelection> {
        let selected = self.current_provider_selection()?;
        if self.account_selector.is_some() && self.agent_jobs_owner.is_some() {
            // Same-user Input carries no participant authority. Refuse before
            // submission, not after the owner marks the Input Dispatching.
            let agent = self.agent.as_ref().ok_or(Error::Storage("agent missing"))?;
            if !selected.same_selection(&agent.default_selection()?) {
                return Err(Error::Denied("selected provider differs from legacy bound Agent identity"));
            }
        }
        Ok(selected)
    }

    fn edit_title(
        &mut self,
        expected: &aw_store::AgentSnapshot,
        edit: TitleEdit,
    ) -> Result<String> {
        let persistent = self.stored()?;
        let current = persistent.agent_snapshot()?;
        if current.canonical_ref != expected.canonical_ref || current.rev != expected.rev {
            return Err(Error::Conflict("selected Agent or revision changed"));
        }
        if !current.caller_permissions.manage
            || current.access_generation != expected.access_generation
        {
            return Err(Error::Denied(
                "title edit requires current Agent Manage authority",
            ));
        }
        let actor = persistent.actor.clone();
        let service = aw_host::Service::from_store(persistent.store.clone());
        let mut context = aw_host::CallContext::from_trusted_host(
            &actor,
            &current.canonical_ref,
            &current.project_ref,
        )?;
        if matches!(edit, TitleEdit::Generate) {
            self.ensure(false, "Generate Agent title")?;
        }
        // A dormant manual edit needs no runtime. Never replace a live
        // Actor's original writer epoch with the latest Workspace epoch.
        let mut epoch = None;
        if let Some(agent) = &self.agent {
            let owner = self
                .agent_jobs_owner
                .as_ref()
                .ok_or(Error::Denied("Agent owner unavailable"))?;
            owner.verify_rpc_agent(agent)?;
            owner.verify_rpc_state()?;
            if agent
                .execution_binding()
                .is_none_or(|binding| binding.canonical_ref() != current.canonical_ref)
                || agent.actor() != &actor
            {
                return Err(Error::Conflict(
                    "title target differs from the active Agent",
                ));
            }
            let bound = owner.bound_peer_scope().4;
            context = context.with_agent_state_writer_epoch(bound);
            epoch = Some(bound);
        }
        let title = match edit {
            TitleEdit::Set(title) => title,
            TitleEdit::Generate => {
                let journal = aw_store::AuxiliaryJournalHandle::for_agent_title(
                    &self.stored()?.handle,
                    &current.canonical_ref,
                    current.rev,
                    epoch.ok_or(Error::Denied("title generation requires a bound Agent"))?,
                )?;
                let generated = self.auxiliary_inference(
                    aw_agent_core::AuxiliaryKind::Title,
                    "Generate a concise title for this Agent session from the conversation context. Return only the title, with no quotes, prefix, markdown, or explanation. Keep it under 100 characters.",
                    &journal,
                )?;
                tui::commands::normalize_generated_title(&generated)?
            }
        };
        Ok(service
            .agents()
            .edit(&context, ".", current.rev, &title)?
            .title)
    }

    fn side_inference(&mut self, prompt: &str) -> Result<String> {
        if prompt.trim().is_empty() {
            return Err(Error::Config("auxiliary prompt must not be empty".into()));
        }
        self.ensure(false, "Auxiliary inference")?;
        let p = self.stored()?;
        let journal = aw_store::AuxiliaryJournalHandle::new(
            p.store.clone(),
            p.actor.clone(),
            p.handle.session_id(),
            p.handle.branch()?.name,
        );
        self.auxiliary_inference(aw_agent_core::AuxiliaryKind::Side, prompt, &journal)
    }

    fn auxiliary_inference(
        &mut self,
        kind: aw_agent_core::AuxiliaryKind,
        prompt: &str,
        journal: &aw_store::AuxiliaryJournalHandle,
    ) -> Result<String> {
        if self.runtime.is_none() {
            self.runtime = Some(runtime()?);
        }
        let runtime = self
            .runtime
            .as_ref()
            .ok_or(Error::Storage("runtime missing"))?;
        let selected = self.current_provider_selection()?;
        let agent = self.agent.as_ref().ok_or(Error::Storage("agent missing"))?;
        let request = aw_agent_core::AuxiliaryPrompt {
            kind,
            prompt,
            max_output_bytes: match kind {
                aw_agent_core::AuxiliaryKind::Title => 512,
                aw_agent_core::AuxiliaryKind::Side => self
                    .settings
                    .max_output_bytes
                    .min(aw_agent_core::MAX_AUXILIARY_OUTPUT),
            },
            timeout: self.settings.request_timeout.min(Duration::from_secs(600)),
        };
        let result =
            runtime.block_on(agent.run_auxiliary(&selected, request, journal, interrupt()))?;
        if result.outcome != Outcome::Completed {
            return Err(Error::Config(
                result
                    .error
                    .unwrap_or_else(|| "auxiliary inference did not complete".into()),
            ));
        }
        Ok(result.text)
    }

    fn apply_ui(&mut self, ui: config::UiConfig) -> Result<()> {
        self.ui = ui.clone();
        self.file_config.ui = ui;
        self.config_persistence.queue(self.file_config.clone())
    }

    fn flush_config(&self) -> Result<()> {
        self.config_persistence.flush()
    }

    fn activate_profile(&mut self, name: String, profile: Profile) -> Result<()> {
        self.settings.profile_name = name;
        self.settings.profile = profile;
        self.shell_return.clear();
        self.initial_compaction = None;
        self.agent = None;
        self.agent_jobs_owner = None;
        self.agent_vault_port = None;
        self.agent_job_runtime = None;
        self.agent_close_owner = None;
        self.agent_create_owner = None;
        self.agent_state_port = None;
        self.agent_inputs_owner = None;
        self.control_port = None;
        self.sandbox_owner = None;
        self.persistent = None;
        #[cfg(feature = "jsonl")]
        {
            self.jsonl_persistent = None;
        }
        self.account_selector = None;
        #[cfg(feature = "routing")]
        {
            self.last_route_operation = None;
        }
        self.last_performance = None;
        self.session_performance.clear();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn new(
        settings: Settings,
        loaded_resources: tui::agent_resources::LoadedResourceSummary,
        ui: config::UiConfig,
        file_config: config::FileConfig,
        config_path: Option<PathBuf>,
        context: ExecutionContext,
        tools: aw::LocalToolOptions,
        subagents_enabled: bool,
        subagent_tools: aw::ToolMode,
        subagent_max_created: u32,
        subagent_max_active: u32,
        subagent_max_model_attempts: u32,
        subagent_max_depth: u8,
        subagent_deadline_secs: u32,
        subagent_route: Option<String>,
        subagent_route_revision: Option<String>,
        state_dir: Option<PathBuf>,
        store_backend: resources_cli::SessionStoreBackendArg,
        persistent: Option<PersistentSession>,
        #[cfg(feature = "jsonl")] jsonl_store: Option<aw_store_jsonl::JsonlStore>,
        #[cfg(feature = "jsonl")] jsonl_persistent: Option<JsonlPersistentSession>,
        title: Option<String>,
        domain_selector: Option<String>,
        workspace_selector: Option<String>,
        account_selector: Option<String>,
    ) -> Self {
        let config_persistence =
            crate::config_persistence::Service::new(config_path.clone(), file_config.clone());
        Self {
            shell_return: Default::default(),
            settings,
            loaded_resources,
            ui,
            file_config,
            config_path,
            config_persistence,
            context,
            tools,
            #[cfg(target_os = "linux")]
            bash_sandbox: None,
            subagents_enabled,
            #[cfg(feature = "web")]
            child_execution: None,
            subagent_tools,
            subagent_max_created,
            subagent_max_active,
            subagent_max_model_attempts,
            subagent_max_depth,
            subagent_deadline_secs,
            subagent_route,
            subagent_route_revision,
            state_dir,
            store_backend,
            sqlite_store: persistent.as_ref().map(|saved| saved.store.clone()),
            budget_owner: None,
            persistent,
            #[cfg(feature = "jsonl")]
            jsonl_store,
            #[cfg(feature = "jsonl")]
            jsonl_persistent,
            title,
            domain_selector,
            workspace_selector,
            account_selector,
            #[cfg(feature = "routing")]
            routing: routing_runtime::RoutingOptions::default(),
            #[cfg(feature = "routing")]
            routing_enabled: false,
            #[cfg(feature = "routing")]
            last_route_operation: None,
            agent: None,
            #[cfg(feature = "web")]
            session_executor: None,
            actor_owner: None,
            #[cfg(feature = "workspace")]
            native_source_withdrawal: None,
            agent_jobs_owner: None,
            agent_job_runtime: None,
            agent_close_owner: None,
            agent_create_owner: None,
            manage_child_workers: false,
            agent_state_port: None,
            checkpoint_create_enabled: false,
            checkpoint_restore_root: None,
            checkpoint_delete_enabled: false,
            agent_vault_port: None,
            agent_inputs_owner: None,
            control_port: None,
            sandbox_owner: None,
            #[cfg(feature = "workspace")]
            sandbox_source_approval: None,
            #[cfg(feature = "workspace")]
            source_construction: Default::default(),
            #[cfg(feature = "workspace")]
            source_retention: Default::default(),
            pre_dispatch_retries: None,
            initial_compaction: None,
            context_compaction_policy: aw_agent_core::CompactionPolicy::default(),
            project: None,
            resources: resource_cli_args::ResourcesArgs::default(),
            resource_config_path: None,
            mcp: aw_mcp::Options::default(),
            extensions: aw_extensions::Options::default(),
            runtime: None,
            next_turn_options: Default::default(),
            last_performance: None,
            session_performance: tui::performance::SessionPerformance::default(),
            #[cfg(feature = "workspace")]
            workspace_state: None,
            #[cfg(feature = "workspace")]
            workspace_layout_file: None,
            #[cfg(feature = "workspace")]
            workspace_terminals: None,
            #[cfg(all(feature = "workspace", unix))]
            ssh_terminal: None,
            #[cfg(feature = "workspace")]
            workspace_file_scopes: None,
            #[cfg(feature = "workspace")]
            workspace_launch: None,
            #[cfg(feature = "workspace")]
            workspace_git_contexts: None,
            #[cfg(all(feature = "workspace", feature = "net", feature = "surfaces"))]
            workspace_remote_router: None,
        }
    }

    fn loaded_resource_summary(&self) -> tui::agent_resources::LoadedResourceSummary {
        self.loaded_resources.with_context_blocks(
            self.agent
                .as_ref()
                .map(Agent::context_blocks)
                .unwrap_or(&[]),
        )
    }

    fn has_persistence(&self) -> bool {
        self.persistent.is_some() || {
            #[cfg(feature = "jsonl")]
            {
                self.jsonl_persistent.is_some()
            }
            #[cfg(not(feature = "jsonl"))]
            {
                false
            }
        }
    }

    // A saved selection can predate runtime setup. Resolve its exact branch
    // without activating it or trusting a port from another selection.
    fn sqlite_agent_label(p: &PersistentSession) -> Result<(String, String)> {
        let branch = p.handle.branch()?;
        let binding = p
            .store
            .agent_binding(&p.actor, p.handle.session_id(), &branch.id)?;
        Ok((binding.canonical_ref(), branch.name))
    }

    fn current_agent_label(&self) -> Result<Option<(String, String)>> {
        if let Some(p) = &self.persistent {
            return Self::sqlite_agent_label(p).map(Some);
        }
        #[cfg(feature = "jsonl")]
        if let Some(p) = &self.jsonl_persistent {
            let branch = p.branch()?;
            return Ok(Some((p.session_id().to_owned(), branch.name)));
        }
        Ok(None)
    }

    fn storage_step<T>(result: Result<T>, step: &'static str) -> Result<T> {
        result.map_err(|error| match error {
            Error::StorageDetail(detail) => Error::StorageDetail(format!("{step}: {detail}")),
            Error::Storage(detail) => Error::StorageDetail(format!("{step}: {detail}")),
            other => other,
        })
    }

    fn apply_persistence(&self, agent: &mut Agent) -> Result<()> {
        if let Some(p) = &self.persistent {
            return p.apply_with_retry(agent, &self.file_config);
        }
        #[cfg(feature = "jsonl")]
        if let Some(p) = &self.jsonl_persistent {
            return p.apply(agent);
        }
        Ok(())
    }

    #[cfg(feature = "jsonl")]
    fn replace_jsonl(&mut self, p: JsonlPersistentSession) -> Result<()> {
        let switching = self.jsonl_persistent.as_ref().is_some_and(|old| old.session_id() != p.session_id());
        if switching && self.settings.profile.session_policy().is_some() {
            self.with_new_model_scope(self.file_config.model_scope.clone(), |host| host.replace_jsonl_bound(p, true))?;
        } else {
            self.replace_jsonl_bound(p, false)?;
        }
        if switching {
            self.initial_compaction = None;
        }
        Ok(())
    }

    #[cfg(feature = "jsonl")]
    fn replace_jsonl_bound(&mut self, p: JsonlPersistentSession, rebind: bool) -> Result<()> {
        let branch = p.branch()?.id;
        let same_binding = self.agent.as_ref().is_some_and(|agent| {
            agent.execution_binding().is_none_or(|binding| {
                binding.session_id() == p.session_id() && binding.branch_id() == branch
            })
        });
        if !rebind && same_binding {
            if let Some(agent) = &mut self.agent {
                p.apply(agent)?;
            }
            self.jsonl_store = Some(p.store.clone());
            self.jsonl_persistent = Some(p);
            return Ok(());
        }
        if self.agent.is_none() {
            self.jsonl_store = Some(p.store.clone());
            self.jsonl_persistent = Some(p);
            return Ok(());
        }
        if self.agent.as_ref().is_some_and(Agent::needs_reconciliation) {
            return Err(Error::Denied(
                "inspect and acknowledge uncertain effects before switching Agents",
            ));
        }

        let old_agent = self.agent.take();
        let old_persistent = self.jsonl_persistent.take();
        let old_store = self.jsonl_store.clone();
        self.jsonl_store = Some(p.store.clone());
        self.jsonl_persistent = Some(p);
        match self.ensure(false, "Switched Agent") {
            Ok(()) => Ok(()),
            Err(error) => {
                self.agent = old_agent;
                self.jsonl_persistent = old_persistent;
                self.jsonl_store = old_store;
                Err(error)
            }
        }
    }

    fn configure_compaction(&mut self, command: compaction_cli::Command<'_>) -> Result<()> {
        if !command.requested(&self.initial_compaction, &self.settings.profile) {
            return Ok(());
        }
        #[cfg(feature = "routing")]
        if self.uses_routed_prompt()? {
            return Err(Error::Denied("configure compaction on the exact routed Agent"));
        }
        if self.actor_owner.is_some() || self.account_selector.is_some() {
            return Err(Error::Denied("configure compaction on the executing Agent"));
        }
        #[cfg(feature = "jsonl")]
        let jsonl = self.jsonl_persistent.is_some();
        #[cfg(not(feature = "jsonl"))]
        let jsonl = false;
        compaction_cli::configure(
            self.agent.as_mut(), &self.settings.profile, &self.context_compaction_policy,
            jsonl, &mut self.initial_compaction, command,
        )
    }

    #[cfg(feature = "jsonl")]
    fn compact_jsonl(&mut self) -> Result<u64> {
        self.configure_compaction(compaction_cli::Command::Ensure)?;
        let cursor = self.jsonl_stored()?.cursor.clone();
        let agent = self
            .agent
            .as_mut()
            .ok_or(Error::Storage("Agent not loaded for compaction"))?;
        if self.runtime.is_none() {
            self.runtime = Some(runtime()?);
        }
        self.runtime
            .as_ref()
            .ok_or(Error::Storage("no summary runtime"))?
            .block_on(aw::jsonl_compaction::compact(
                agent,
                &cursor,
                &self.context_compaction_policy,
            ))
    }
    #[cfg(feature = "jsonl")]
    fn maybe_compact_jsonl(&mut self) -> Result<()> {
        let Some(p) = self.jsonl_persistent.as_ref() else {
            return Ok(());
        };
        if let Some(agent) = &self.agent {
            if !agent.summary_enabled(&agent.default_selection()?)? {
                return Ok(());
            }
        }
        let history = p.view()?.history;
        match self.context_compaction_policy.decision(&history)? {
            aw_agent_core::CompactionDecision::AutoAllowed => {
                let through=self.compact_jsonl()?;
                eprintln!("aw: automatic authorized JSONL context checkpoint through turn {through}");
            }
            aw_agent_core::CompactionDecision::Ask =>
                eprintln!("aw: context window nearing threshold; run --context-compact-now or /compact with the exact current model (may be billed)"),
            aw_agent_core::CompactionDecision::Blocked =>
                return Err(Error::Denied("resolve uncertain effects/paid summary before compaction")),
            aw_agent_core::CompactionDecision::None => {}
        }
        Ok(())
    }

    #[cfg(feature = "jsonl")]
    fn jsonl_stored(&self) -> Result<&JsonlPersistentSession> {
        self.jsonl_persistent.as_ref().ok_or_else(|| {
            Error::Config(
                "no active saved JSONL session; send a prompt or restart with --session-id ID"
                    .into(),
            )
        })
    }

    fn existing_sqlite_store(&mut self) -> Result<Option<SessionStore>> {
        if self.persistent.is_none() && self.sqlite_store.is_none() {
            let Some(path) = self.state_dir.as_deref() else {
                return Ok(None);
            };
            if !sqlite_history_exists(path)? {
                return Ok(None);
            }
        }
        self.sqlite_store().map(Some)
    }

    fn saved_session_store(&mut self) -> Result<SessionStore> {
        self.existing_sqlite_store()?.ok_or(Error::Denied("no saved Sessions"))
    }

    /// One owner-lock lifetime for browsing and later Session activation. A
    /// cached store never changes the configured State or supplies a fallback.
    fn sqlite_store(&mut self) -> Result<SessionStore> {
        let existing = self
            .persistent
            .as_ref()
            .map(|saved| saved.store.clone())
            .or_else(|| self.sqlite_store.clone());
        if let Some(store) = existing {
            match (store.directory(), self.state_dir.as_deref()) {
                (Some(directory), Some(configured)) if configured.canonicalize()? == directory => {}
                (None, None) => {}
                _ => {
                    return Err(Error::Denied(
                        "SQLite State does not match the configured authority",
                    ))
                }
            }
            if let Some(cached) = &self.sqlite_store {
                if cached.store_id()? != store.store_id()? {
                    return Err(Error::Denied("SQLite State authority changed"));
                }
            }
            self.sqlite_store = Some(store.clone());
            return Ok(store);
        }
        let path = self
            .state_dir
            .as_deref()
            .ok_or(Error::Denied("state disabled"))?;
        let store = sessions::open_sqlite_owner(path)?;
        self.budget_owner = install_owner_budgets(&store, &self.file_config)?;
        self.sqlite_store = Some(store.clone());
        Ok(store)
    }

    fn ensure(&mut self, web: bool, title: &str) -> Result<()> {
        self.ensure_for(web, title, AgentHostMode::Foreground, None)
    }

    fn ensure_for(
        &mut self,
        web: bool,
        title: &str,
        mode: AgentHostMode,
        startup: Option<&aw_store::LocalAgentStartup>,
    ) -> Result<()> {
        if self.agent.is_some() {
            return Ok(());
        }
        self.install_agent(web, title, mode, startup)
    }

    fn install_agent(
        &mut self,
        web: bool,
        title: &str,
        mode: AgentHostMode,
        startup: Option<&aw_store::LocalAgentStartup>,
    ) -> Result<()> {
        // The unsent draft may have crossed Connections or returned to the
        // Agent presentation. Do not start in a replacement launch folder.
        #[cfg(feature = "workspace")]
        if let Some(launch) = &self.workspace_launch {
            if !self.has_persistence()
                && self.context.working_directory == launch.path
                && (!launch.is_current() || self.tools.root.canonicalize()? != launch.path)
            {
                return Err(Error::Denied("launch folder changed; reopen the Workspace"));
            }
        }
        // Cold browsing may have no State. A connection change after Resume
        // can also leave the previous Session's Workspace in the projection.
        // Resolve the actual creation target before any execution resources.
        if self.file_config.model_policy.needs_workspace()
            && self.store_backend == resources_cli::SessionStoreBackendArg::Sqlite
            && self.state_dir.is_some()
            && self.persistent.is_none()
        {
            let store = self.sqlite_store()?;
            let actor = sessions::actor(&self.context, web)?;
            let workspace = policy_workspace(
                &store,
                &actor,
                self.domain_selector.as_deref(),
                self.workspace_selector.as_deref(),
            )?;
            let mut scope = self.file_config.model_scope.clone();
            scope.organization = Some(workspace.domain_id);
            scope.workspace = Some(workspace.id);
            if scope != self.file_config.model_scope {
                self.settings.profile = self.file_config.model_policy.resolve(
                    &scope,
                    &self.settings.profile_name,
                    self.settings.profile.clone(),
                    self.settings.profile.session_policy().cloned(),
                )?;
                self.file_config.model_scope = scope;
            }
        }
        // Prepare a private jobs slot: failed setup cannot replace the old
        // Agent's router, and capturing the root must see its final slot epoch.
        let mut build_tools = self.tools.clone();
        build_tools.agent_jobs = Default::default();
        let selected = &self.tools.selected_tools;
        let control_names: Vec<String> = selected
            .iter()
            .filter(|name| aw_host::service::control::model::selectable(name))
            .cloned()
            .collect();
        let is_event = |name: &str| aw_tools_adapter::events::EVENT_TOOL_NAMES.contains(&name);
        let selected_events = selected.iter().any(|name| is_event(name));
        let file_watch = control_names.iter().any(|name| name == "fs_watch");
        let job_controls = selected
            .iter()
            .any(|name| aw_tools_adapter::JOB_CONTROL_NAMES.contains(&name.as_str()));
        if !control_names.is_empty() || selected_events || job_controls {
            let local_owner = !web
                && self.state_dir.is_some()
                && self.store_backend == resources_cli::SessionStoreBackendArg::Sqlite
                && self.mcp.execution_site_binding()?.is_none();
            if (!control_names.is_empty() || selected_events) && !local_owner {
                return Err(Error::Denied(
                    "selected model controls require a local durable Agent",
                ));
            }
            if selected
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != selected.len()
            {
                return Err(Error::Config("duplicate model tool selection".into()));
            }
            if file_watch
                && (build_tools.mode == aw::ToolMode::Off
                    || !selected.iter().any(|name| name == "read"))
            {
                return Err(Error::Denied(
                    "file watches require the selected native read tool",
                ));
            }
            build_tools.durable_jobs =
                local_owner && (build_tools.durable_jobs || file_watch || job_controls);
            // These tools bind to the durable Agent after local tools are built.
            build_tools.selected_tools.retain(|name| {
                !aw_host::service::control::model::selectable(name) && !is_event(name)
            });
            // An empty local allowlist normally selects every tool in the mode.
            if build_tools.selected_tools.is_empty() {
                build_tools.mode = aw::ToolMode::Off;
            }
        }
        if let Some(model) = &self.settings.profile.model {
            self.settings.profile.resolve_model(model)?;
        }
        let host_tools = aw_host::LocalTools::from(&build_tools);
        #[cfg(target_os = "linux")]
        let bash_sandbox = self.bash_sandbox.clone();
        #[cfg(target_os = "linux")]
        let host_tools = aw_host::LocalTools {
            bash_sandbox: bash_sandbox.as_ref(),
            ..host_tools
        };
        let unconfigured_browser = web && self.settings.profile.model.is_none();
        let configured = if unconfigured_browser {
            aw::unconfigured_browser_execution_with_runtime(&self.settings, &self.context, host_tools)?
        } else if self.settings.profile.oauth_connector.is_some() {
            #[cfg(feature = "oidc")]
            {
                if web {
                    return Err(Error::Denied(
                        "personal ChatGPT-plan credentials stay with the local Unix owner",
                    ));
                }
                self.state_dir.as_deref().ok_or(Error::Denied(
                    "Sign in with ChatGPT requires durable local state for SecretStore custody",
                ))?;
                let store = Self::storage_step(self.sqlite_store(), "opening OAuth durable store")?;
                aw::configured_oauth_execution_with_runtime(
                    &self.settings,
                    &self.context,
                    host_tools,
                    store,
                    false,
                )?
            }
            #[cfg(not(feature = "oidc"))]
            {
                return Err(Error::Config(
                    "this build disabled Sign in with ChatGPT support".into(),
                ));
            }
        } else {
            aw::configured_execution_with_runtime(&self.settings, &self.context, host_tools, web)?
        };
        #[cfg(target_os = "linux")]
        let configured = bash_sandbox::bind_memory_jobs(
            configured,
            bash_sandbox.as_ref(),
            self.state_dir.as_deref(),
        )?;
        let job_runtime = configured.job_runtime;
        let needs_progress = job_runtime.is_some();
        #[cfg(feature = "web")]
        let needs_progress = needs_progress || self.child_execution.is_some();
        if mode == AgentHostMode::Foreground && !web && needs_progress && self.runtime.is_none() {
            // A foreground child's broker stays on the launching runtime after
            // handoff. Keep it and background Jobs moving between prompts.
            self.runtime = Some(aw::agent_lifecycle::build_agent_runtime(true)?);
        }
        let mut agent = configured.agent;
        #[cfg(feature = "web")]
        agent.set_session_executor(self.session_executor.clone());
        // Without a journal there is no later Session registration. The
        // sandbox path may have already bound this exact live owner.
        if mode == AgentHostMode::Foreground
            && !web
            && self.state_dir.is_none()
            && !self.has_persistence()
            && build_tools.execution_site == "local"
            && agent.execution_binding().is_none()
        {
            if let Some(jobs) = &job_runtime {
                jobs.bind_memory_owner(&mut agent)?;
            }
        }
        agent.set_pre_dispatch_policy(self.file_config.retry_settings(self.pre_dispatch_retries)?.policy)?;
        if !self.mcp.is_empty() {
            if self.runtime.is_none() {
                self.runtime = Some(runtime()?);
            }
            self.runtime
                .as_ref()
                .ok_or(Error::Storage("missing MCP runtime"))?
                .block_on(aw_mcp::attach(&mut agent, &self.mcp))?;
        }
        if !self.extensions.is_empty() {
            if self.runtime.is_none() {
                self.runtime = Some(runtime()?);
            }
            self.runtime
                .as_ref()
                .ok_or(Error::Storage("missing extension runtime"))?
                .block_on(aw_extensions::attach(&mut agent, &self.extensions))?;
        }
        if !unconfigured_browser && !self.has_persistence() {
            if let Some(_state_path) = &self.state_dir {
                let binding = sessions::binding(&self.settings, &self.context, &self.tools)?;
                let title = self
                    .title
                    .clone()
                    .unwrap_or_else(|| sessions::prompt_title(title).to_owned());
                let title = if title.is_empty() {
                    "New agent"
                } else {
                    &title
                };

                match self.store_backend {
                    resources_cli::SessionStoreBackendArg::Sqlite => {
                        let store =
                            Self::storage_step(self.sqlite_store(), "opening Session store")?;
                        if let Some(selector) = self.workspace_selector.as_deref() {
                            let d = match self.domain_selector.as_deref() {
                                Some(v) => Some(store.domain(agent.actor(), v)?.id),
                                None => None,
                            };
                            let ws = store.workspace(agent.actor(), d.as_deref(), selector)?;
                            if matches!(ws.kind, aw_store::WorkspaceKind::FleetVirtual) {
                                return Err(Error::Config("FleetWorkspace execution is durable in schema4, but Phase 14 enables peer pairing only, not remote/fleet dispatch".into()));
                            }
                        }
                        self.persistent = Some(Self::storage_step(
                            PersistentSession::create_in_workspace(
                                store,
                                agent.actor().clone(),
                                binding,
                                title,
                                self.domain_selector.as_deref(),
                                self.workspace_selector.as_deref(),
                                None,
                            ),
                            "creating first durable Session",
                        )?);
                    }
                    resources_cli::SessionStoreBackendArg::Jsonl => {
                        #[cfg(feature = "jsonl")]
                        {
                            let store = match self.jsonl_store.take() {
                                Some(store) => store,
                                None => sessions::jsonl_store(_state_path)?,
                            };
                            let persistent = JsonlPersistentSession::create(
                                store.clone(),
                                agent.actor().clone(),
                                binding,
                                title,
                            )?;
                            self.jsonl_store = Some(store);
                            self.jsonl_persistent = Some(persistent);
                        }
                        #[cfg(not(feature = "jsonl"))]
                        {
                            return Err(Error::Config(
                                "this build does not include the jsonl session backend".into(),
                            ));
                        }
                    }
                }
            }
        }
        if let (Some(account_id), Some(saved)) =
            (self.account_selector.as_deref(), self.persistent.as_ref())
        {
            aw::register_persisted_server_account(
                &agent,
                &self.settings,
                saved.store.clone(),
                account_id,
            )?;
        }
        if self.subagent_tools != aw::ToolMode::Off && !self.subagents_enabled {
            return Err(Error::Config(
                "--subagent-tools requires the separate --subagents opt-in".into(),
            ));
        }
        if self.subagent_route_revision.is_some() && self.subagent_route.is_none() {
            return Err(Error::Config(
                "--subagent-route-revision requires --subagent-route".into(),
            ));
        }
        if self.subagent_route.is_some() && !self.subagents_enabled {
            return Err(Error::Config(
                "--subagent-route requires the separate --subagents opt-in".into(),
            ));
        }
        let mut stable_agent_service: Option<subagents::Service> = None;
        if self.subagents_enabled {
            if web {
                return Err(Error::Denied(
                    "Phase 42 subagents are enabled only for the native single-user owner",
                ));
            }
            if !matches!(
                self.store_backend,
                resources_cli::SessionStoreBackendArg::Sqlite
            ) {
                return Err(Error::Denied(
                    "Phase 42 subagents require the SQLite durable Session backend",
                ));
            }
            let persistent = self.persistent.as_ref().ok_or(Error::Denied(
                "Phase 42 subagents require durable SQLite state; --state-memory-only/JSONL are unsupported",
            ))?;
            let state_dir = self.state_dir.clone().ok_or(Error::Denied(
                "Phase 42 subagents require an owned private state directory",
            ))?;
            let trusted_git = if self.subagent_tools == aw::ToolMode::Off {
                None
            } else {
                Some(
                    std::env::var_os("AW_GIT")
                        .map(PathBuf::from)
                        .or_else(|| option_env!("AW_DEFAULT_GIT").map(PathBuf::from))
                        .unwrap_or_else(|| PathBuf::from("/usr/bin/git")),
                )
            };
            #[cfg(feature = "routing")]
            let child_routing = if let Some(selector) = self.subagent_route.as_deref() {
                let strategy = persistent.store.routing_strategy(
                    &persistent.actor,
                    selector,
                    self.subagent_route_revision.as_deref(),
                )?;
                Some(subagents::ChildRoutingConfig::new(
                    strategy,
                    &self.file_config,
                    agent.routing_executor()?,
                    self.settings.idle_timeout,
                    self.settings.request_timeout,
                )?)
            } else {
                None
            };
            #[cfg(not(feature = "routing"))]
            let child_routing = if self.subagent_route.is_some() {
                return Err(Error::Config(
                    "this build does not include child routing".into(),
                ));
            } else {
                None
            };
            let service_config = subagents::ServiceConfig::new(
                self.subagent_tools,
                subagents::BudgetConfig::new(
                    self.subagent_max_created,
                    self.subagent_max_active,
                    self.subagent_max_model_attempts,
                    self.subagent_max_depth,
                    self.subagent_deadline_secs,
                )?,
                state_dir,
                trusted_git,
            )
            .with_child_retry(agent.options().retry)
            .with_scheduled_retry(sessions::scheduled_retry_policy(&self.file_config)?)
            .with_child_routing(child_routing)
            .with_harness_selection(
                self.tools
                    .selected_tools
                    .iter()
                    .any(|name| name == "harness"),
            )
            .with_child_tool_runtime(self.tools.concurrency, self.tools.limits)?;
            #[cfg(feature = "web")]
            let service_config = service_config.with_child_execution(self.child_execution.clone());
            let service = subagents::Service::new(
                persistent.store.clone(),
                agent.provider_accounts(),
                self.settings.clone(),
                service_config,
            )?;
            stable_agent_service = Some(service.clone());
        }
        if self.has_persistence() {
            Self::storage_step(
                self.apply_persistence(&mut agent),
                "loading durable Session history",
            )?;
        } else if let Some(previous) = &self.agent {
            // Restore memory history before publishing the replacement
            // Agent or invalidating the original owner's Job router.
            agent.load_history(previous.history_state(), None)?;
        }
        let remote_execution = self.mcp.execution_site_binding()?;
        let local_event_controls = remote_execution.is_none();
        if remote_execution.is_some() && self.persistent.is_none() {
            return Err(Error::Denied(
                "remote MCP execution sites require a durable SQLite Session owner",
            ));
        }
        if let Some(persistent) = &self.persistent {
            let router = Arc::new(aw::agent_jobs::Router::new(
                persistent.store.clone(),
                persistent.actor.clone(),
                self.tools.limits.jobs.max_retained_jobs,
            )?);
            build_tools.agent_jobs.replace(router.clone())?;
            if local_event_controls && (self.tools.mode != aw::ToolMode::Off || selected_events) {
                self.tools.events.replace(router.clone())?;
                let registered = agent
                    .tool_specs()
                    .into_iter()
                    .map(|spec| spec.name)
                    .collect::<std::collections::BTreeSet<_>>();
                for tool in aw_tools_adapter::events::model_tools(self.tools.events.clone()) {
                    let name = tool.spec().name;
                    if !registered.contains(&name)
                        && (self.tools.selected_tools.is_empty()
                            || self.tools.selected_tools.contains(&name))
                    {
                        agent.register_host_tool(tool)?;
                    }
                }
            } else {
                self.tools.events.clear()?;
            }
            if let Some(service) = stable_agent_service.as_ref() {
                service.bind_agent_jobs_router(router.clone())?;
                let agent_tool = service.agent_tool();
                agent.register_host_tool(aw_tools_adapter::operation_router::routed_host_tool(
                    agent_tool.clone(),
                    self.tools.operation_router.clone(),
                )?)?;
                self.tools
                    .graph_host_tools
                    .install(aw_tools::OperationId::Agent, agent_tool)?;
            } else {
                self.tools
                    .graph_host_tools
                    .remove(aw_tools::OperationId::Agent)?;
            }

            let mut operation_router = if let Some(service) = stable_agent_service.as_ref() {
                subagents::PolicyOperationRouter::new(
                    service.clone(),
                    agent.tool_binding_authority(),
                    subagents::PolicyOperationConfig::passthrough(),
                )?
            } else {
                subagents::PolicyOperationRouter::local(
                    persistent.store.clone(),
                    agent.provider_accounts(),
                    agent.tool_binding_authority(),
                    subagents::PolicyOperationConfig::passthrough(),
                )?
            };
            if let Some(binding) = remote_execution {
                if binding.site != self.tools.execution_site {
                    return Err(Error::Denied(
                        "remote execution-site binding differs from ToolPolicy site",
                    ));
                }
                let runtime = self.runtime.as_ref().ok_or(Error::Storage(
                    "missing MCP runtime for remote execution site",
                ))?;
                let bridge = runtime.block_on(aw_mcp::connect_remote_bridge(&binding.endpoint))?;
                operation_router = operation_router.with_remote_site(binding.site, bridge)?;
            }
            self.tools
                .operation_router
                .replace(Arc::new(operation_router))?;
            if !web {
                let canonical = agent
                    .execution_binding()
                    .ok_or(Error::Storage(
                        "Agent execution binding missing after persistence load",
                    ))?
                    .canonical_ref()
                    .to_owned();
                let current_project_ref = canonical
                    .rsplit_once("/a:")
                    .map(|(project, _)| project.to_owned())
                    .ok_or(Error::Storage(
                        "canonical Agent ref is missing its Agent segment",
                    ))?;
                let control = aw_host::Control::new(
                    aw_host::Service::from_store(persistent.store.clone()),
                    persistent.actor.clone(),
                    canonical.clone(),
                    current_project_ref.clone(),
                    router.clone(),
                )?;
                let (control, jobs) = if mode == AgentHostMode::Inspect {
                    (control.without_finite_jobs(), None)
                } else {
                    (control, job_runtime.as_ref())
                };
                // The Actor Envelope captures the final selected ToolRegistry and policy.
                if !control_names.is_empty() {
                    let control = Arc::new(control.clone());
                    let names = control_names.iter().map(String::as_str).collect::<Vec<_>>();
                    let tools = if mode == AgentHostMode::Inspect {
                        control.model_tools(&names)?
                    } else {
                        control.model_tools_for_owner_start(&names)?
                    };
                    for tool in tools {
                        agent.register_host_tool(tool)?;
                    }
                }
                let branch = persistent.handle.branch()?.id;
                let owner = aw::actor_owner::Service::attach_for_agent(
                    persistent.store.clone(),
                    persistent.handle.session_id(),
                    &branch,
                    &agent,
                )?;
                #[cfg(feature = "web")]
                let owner = if agent.session_executor().is_some() {
                    owner.with_worker_journal(Arc::new(persistent.handle.clone()))?
                } else {
                    owner
                };
                // Registration can reconcile retained Inputs. Fence it before publication.
                if let Some(pin) = startup {
                    if agent.execution_binding() != Some(pin.binding())
                        || owner.bound_peer_scope().4 != pin.writer_epoch()
                    {
                        return Err(Error::Conflict("MCP Agent owner or writer changed"));
                    }
                }
                router.register_live_owner_with_jobs(
                    &canonical,
                    owner.clone(),
                    None,
                    agent.tool_binding_authority(),
                    jobs,
                )?;
                if mode == AgentHostMode::Foreground {
                    router.attach_stdio_clock(&canonical, &owner)?;
                }
                if file_watch && !router.file_watch_available(&persistent.actor, &canonical) {
                    return Err(Error::Denied(
                        "selected file watch lacks a live native read grant",
                    ));
                }
                let writer_epoch = owner.bound_peer_scope().4;
                self.agent_state_port = Some(Arc::new(StdioAgentStatePort {
                    writer_epoch,
                    store: persistent.store.clone(),
                    caller: persistent.actor.clone(),
                    current_agent_ref: canonical.clone(),
                    current_project_ref: current_project_ref.clone(),
                    source_metadata: None,
                }));
                self.sandbox_owner = Some(Arc::new(StdioSandboxPort {
                    writer_epoch,
                    store: persistent.store.clone(),
                    caller: persistent.actor.clone(),
                    current_agent_ref: canonical.clone(),
                    current_project_ref,
                    source_metadata: None,
                }));
                let mut child_tools = build_tools.clone();
                child_tools.process_input = false;
                #[cfg(target_os = "linux")]
                if self.bash_sandbox.is_some() || child_tools.require_bash_approval {
                    bash_sandbox::remove_owner_shell(&mut child_tools);
                }
                let creator = Arc::new(StdioAgentCreatePort {
                    writer_epoch,
                    store: persistent.store.clone(),
                    caller: persistent.actor.clone(),
                    current_agent_ref: canonical.clone(),
                    binding: persistent.binding.clone(),
                    execution_site: self.tools.execution_site.clone(),
                    settings: self.settings.clone(),
                    retry: agent.options().retry,
                    scheduled_retry: sessions::scheduled_retry_policy(&self.file_config)?,
                    #[cfg(feature = "web")]
                    session_executor: agent.session_executor(),
                    account_selector: self.account_selector.clone(),
                    tools: child_tools,
                    router: router.clone(),
                    child_workers: self.manage_child_workers.then(Arc::default),
                });
                let control = control.with_sandbox_list().with_creator(creator.clone())?;
                self.agent_create_owner = Some(creator);
                self.agent_inputs_owner = Some(Arc::new(
                    aw::agent_lifecycle::HostAgentInputs::new(
                        persistent.store.clone(),
                        persistent.actor.clone(),
                        canonical.clone(),
                        router.clone(),
                    )?
                    .with_writer_epoch(writer_epoch),
                ));
                let root_close = Arc::new(aw::agent_lifecycle::RootAgentClose::new(
                    persistent.store.clone(),
                    persistent.actor.clone(),
                    canonical,
                    owner.clone(),
                    job_runtime.clone(),
                    router.clone(),
                )?);
                let closer = Arc::new(aw::agent_lifecycle::HostAgentClose::new(
                    persistent.store.clone(),
                    persistent.actor.clone(),
                    root_close,
                    router.clone(),
                )?);
                self.control_port = Some(Arc::new(control.with_closer(closer.clone())?));
                self.agent_close_owner = Some(closer);
                self.agent_jobs_owner = Some(owner);
            } else {
                self.agent_jobs_owner = None;
                self.agent_close_owner = None;
                self.agent_create_owner = None;
                self.agent_state_port = None;
                self.agent_inputs_owner = None;
                self.control_port = None;
                self.sandbox_owner = None;
            }
        } else {
            // Never leave a router/owner for a previously active SQLite Agent
            // when the rebuilt host is memory-only or uses another backend.
            self.agent_jobs_owner = None;
            self.agent_close_owner = None;
            self.agent_create_owner = None;
            self.agent_state_port = None;
            self.agent_inputs_owner = None;
            self.control_port = None;
            self.sandbox_owner = None;
            self.tools.events.clear()?;
            self.tools.operation_router.clear()?;
            self.tools
                .graph_host_tools
                .remove(aw_tools::OperationId::Agent)?;
        }
        self.tools.agent_jobs.clear()?;
        self.tools.agent_jobs = build_tools.agent_jobs;
        self.agent_job_runtime = job_runtime;
        self.agent = Some(agent);
        Ok(())
    }

    fn prompt_with(
        &mut self,
        text: String,
        source: PromptSource,
        cancel: aw::CancellationToken,
        sink: impl FnMut(&AgentEvent) -> Result<()> + Send,
    ) -> Result<aw::conversation::Turn> {
        let text = self.prepare_prompt_text(text, &source)?;
        self.prompt_prepared_with(text, source, cancel, sink)
    }

    fn prepare_durable_retry(&mut self) -> Result<Option<aw_store::DurableOperation>> {
        let (Some(saved), Some(agent)) = (&self.persistent, &self.agent) else {
            return Ok(None);
        };
        let Some(turn) = agent.turns().last() else {
            return Ok(None);
        };
        if agent.needs_reconciliation() {
            return Err(Error::Denied(
                "inspect and acknowledge uncertain effects before switching Agents",
            ));
        }
        let Some(op) = saved.retry_handle(&self.file_config)?.interactive_retry_for_turn(turn.id)? else {
            return Ok(None);
        };
        self.fork_for_retry(&op)?;
        Ok(Some(op))
    }

    fn fork_for_retry(&mut self, op: &aw_store::DurableOperation) -> Result<()> {
        let saved = self.stored()?;
        saved.retry_handle(&self.file_config)?.require_retry_fork_context(&op.id)?;
        // Don't switch away from the failed Turn if its project or grant
        // already fails preflight. Recheck both on the new Agent at submission.
        self.verify_project()?;
        if self.agent_jobs_owner.is_some() {
            self.retry_selection(saved, &op.identity, op.routing_operation_id.as_deref())?;
        }
        let attempt = op.attempts + 1;
        let suffix = op.id.get(op.id.len().saturating_sub(8)..).unwrap_or(&op.id);
        // An interrupted switch can leave a fork without consuming the attempt.
        let nonce = getrandom::u64().map_err(|_| Error::Storage("retry branch nonce unavailable"))?;
        let name = format!("retry-{suffix}-{attempt}-{nonce:016x}");
        let branch = saved.fork(&name, Some(&op.origin_head))?;
        self.replace(branch)
    }

    fn rpc_prompt(
        &mut self,
        text: String,
        source: PromptSource,
        cancel: aw::CancellationToken,
        emit: &mut (dyn FnMut(&AgentEvent) -> Result<()> + Send),
    ) -> Result<aw::conversation::Turn> {
        if self.actor_owner.is_some() {
            return Err(Error::Denied(
                "Actor RPC accepts only the original queue-to-Agent path; raw prompt disabled",
            ));
        }
        self.ensure(false, &text)?;
        self.prompt_with(text, source, cancel, emit)
    }

    fn retry_selection(
        &self,
        saved: &PersistentSession,
        original: &aw_agent_core::InvocationIdentity,
        route: Option<&str>,
    ) -> Result<aw::ProviderSelection> {
        let agent = self.agent.as_ref().ok_or(Error::Storage("agent missing"))?;
        // Both before the fork and on the replacement Agent before approval.
        let bound = if let Some(owner) = &self.agent_jobs_owner {
            owner.preflight_bound_input(agent)?;
            Some(agent.default_selection()?)
        } else {
            None
        };
        let selected = if let Some(route) = route {
            #[cfg(feature = "routing")]
            {
                routing_runtime::select_routed_retry(
                    agent,
                    saved,
                    &self.file_config,
                    self.settings.idle_timeout,
                    route,
                    original,
                    bound,
                )?
            }
            #[cfg(not(feature = "routing"))]
            {
                let _ = (saved, route);
                return Err(Error::Config(
                    "this build cannot retry a routed operation; use a build with routing support"
                        .into(),
                ));
            }
        } else if let Some(selected) = bound {
            selected
        } else {
            agent
                .provider_accounts()
                .select(agent.actor(), &original.account_id, &original.model)?
        };
        if !aw_store::same_retry_destination(original, selected.identity()) {
            return Err(Error::Denied(
                "same-context retry must keep the original account/model/payer/custody/executor selection",
            ));
        }
        Ok(selected)
    }

    fn prompt_prepared_with(
        &mut self,
        text: String,
        source: PromptSource,
        cancel: aw::CancellationToken,
        mut sink: impl FnMut(&AgentEvent) -> Result<()> + Send,
    ) -> Result<aw::conversation::Turn> {
        let options = std::mem::take(&mut self.next_turn_options);
        if !options.is_empty() && self.agent_jobs_owner.is_some() {
            return Err(Error::Denied(
                "durable Actor dispatch cannot retain per-Turn options",
            ));
        }
        self.configure_compaction(compaction_cli::Command::Ensure)?;
        #[cfg(feature = "jsonl")]
        self.maybe_compact_jsonl()?;
        self.last_performance = None;
        #[cfg(feature = "routing")]
        {
            self.last_route_operation = None;
        }
        let mut _retry_binding = None;
        let queued = match &source {
            PromptSource::Queued(sent) => Some(sent.as_ref()),
            _ => None,
        };
        let requested = if queued.is_some() {
            if self.agent_jobs_owner.is_none() || self.persistent.is_none() {
                return Err(Error::Denied("queued delivery requires a saved local Agent"));
            }
            #[cfg(feature = "routing")]
            if self.uses_routed_prompt()? {
                return Err(Error::Denied("queued delivery requires an exact model, not a routing strategy"));
            }
            Some(self.direct_prompt_selection()?)
        } else if let PromptSource::DueRetry(ref due) = source {
            let saved = self.stored()?;
            let op = due.claim.operation();
            if op.prompt != text || cancel.is_cancelled() {
                return Err(Error::Conflict("due retry cancelled or original prompt changed"));
            }
            let selected = self.retry_selection(saved, &op.identity, op.routing_operation_id.as_deref())?;
            if let Some(expected) = due.claim.startup_projection() {
                let agent = self.agent.as_ref().ok_or(Error::Storage("agent missing"))?;
                let actual = match due.claim.tool_turn() {
                    Some(turn) => agent.tool_retry_projection(&selected, turn)?,
                    None => agent.opening_retry_projection(&selected, &text)?,
                };
                if selected.identity() != &op.identity || !options.is_empty() || actual != expected {
                    return Err(Error::Denied("startup retry changed after selection"));
                }
            }
            _retry_binding = Some(saved.retry_handle(&self.file_config)?.bind_claimed_retry(&due.claim)?);
            Some(selected)
        } else if let PromptSource::DurableRetry(ref operation, _) = source {
            let p = self
                .persistent
                .as_ref()
                .ok_or(Error::Denied("durable retry requires a saved session"))?;
            // A branch switch can rebuild the Agent. Check its live selection
            // again before arming the retry. Unbound registration still needs
            // prior authorization.
            let bound = self.agent_jobs_owner.is_some();
            let handle = p.retry_handle(&self.file_config)?;
            let op = if bound {
                p.store.durable_operation(&p.actor, operation)?
            } else {
                handle.authorize_retry(operation)?
            };
            if op.prompt != text {
                return Err(Error::Conflict(
                    "durable retry prompt changed; create a new operation instead",
                ));
            }
            let selected = self.retry_selection(p, &op.identity, op.routing_operation_id.as_deref())?;
            if bound {
                handle.authorize_retry(operation)?;
            }
            _retry_binding = Some(handle.bind_retry_operation_scoped(operation.clone())?);
            Some(selected)
        } else if self.account_selector.is_some() {
            Some(self.direct_prompt_selection()?)
        } else {
            None
        };
        if self.runtime.is_none() {
            self.runtime = Some(runtime()?);
        }
        let runtime = self
            .runtime
            .as_ref()
            .ok_or(Error::Storage("runtime missing"))?;
        let agent = self.agent.as_mut().ok_or(Error::Storage("agent missing"))?;
        let started = std::time::Instant::now();
        let mut first_delta = None;
        let mut event = |event: &AgentEvent| {
            if first_delta.is_none() && matches!(event, AgentEvent::Delta { .. }) {
                first_delta = Some(started.elapsed());
            }
            sink(event)
        };
        let cancelled = |token: aw::CancellationToken| async move {
            tokio::select! {
                _ = interrupt() => {},
                _ = token.cancelled() => {},
            }
        };
        #[cfg(feature = "routing")]
        let mut _routing_binding = None;
        let selected = if let Some(selected) = requested {
            Some(selected)
        } else {
            #[cfg(feature = "routing")]
            let routed = if !self.routing_enabled {
                None
            } else if let Some(persistent) = self.persistent.clone() {
                let decision = runtime.block_on(routing_runtime::select_main(
                    &*agent,
                    &persistent,
                    routing_runtime::RoutingEnvironment {
                        bound_actor: self.agent_jobs_owner.as_ref(),
                        file_config: &self.file_config,
                        idle_timeout: self.settings.idle_timeout,
                        request_timeout: self.settings.request_timeout,
                    },
                    &self.routing,
                    &text,
                    cancelled(cancel.clone()),
                ))?;
                if let Some(decision) = decision {
                    _routing_binding = Some(
                        persistent
                            .handle
                            .bind_routing_operation_scoped(decision.operation.id.clone())?,
                    );
                    self.last_route_operation = Some(decision.operation.id.clone());
                    Some(decision.selection)
                } else {
                    None
                }
            } else {
                None
            };
            #[cfg(not(feature = "routing"))]
            let routed: Option<aw::ProviderSelection> = None;
            routed
        };

        let event_owner = agent
            .execution_binding()
            .map(|binding| binding.canonical_ref().to_owned());
        let result = if let Some(owner) = self.agent_jobs_owner.clone() {
            let selected = match selected {
                Some(selected) => selected,
                None => {
                    let identity = agent.default_identity()?;
                    agent.provider_accounts().select(
                        agent.actor(),
                        &identity.account_id,
                        &identity.model,
                    )?
                }
            };
            let drive = queued_prompt::drive_bound(
                &owner, agent, &selected, &text, &source, cancel.clone(), &mut event,
            );
            let capture = match &source {
                PromptSource::Interactive => {
                    let policy = self.file_config.scheduled_retry_settings()?;
                    policy.autonomous && policy.restart == aw_agent_core::retry::Restart::RetryLast
                }
                PromptSource::DueRetry(due) => {
                    due.claim.operation().retry_policy.restart == aw_agent_core::retry::Restart::RetryLast
                }
                _ => false,
            };
            if let Some(saved) = self.persistent.as_ref().filter(|_| capture) {
                runtime.block_on(saved.handle.record_opening_retry(_retry_binding.as_ref(), drive))
            } else {
                runtime.block_on(drive)
            }
        } else {
            let selected = match selected {
                Some(selected) => selected,
                None => agent.default_selection()?,
            };
            runtime
                .block_on(std::future::IntoFuture::into_future(agent.generate_from(source.attribution(),options.generate(&text).using(&selected)).on_output(&mut event).cancel_when(cancelled(cancel.clone()))))
                .map(aw_agent_core::Turn::into_record)
        };
        if let Some(canonical) = event_owner.as_deref() {
            let _ = runtime.block_on(self.tools.agent_jobs.deliver_source_events(canonical));
        }
        if let Ok(turn) = &result {
            let stats =
                tui::performance::PerformanceStats::from_turn(turn, started.elapsed(), first_delta);
            self.session_performance.record(&stats);
            self.last_performance = Some(stats);
        }
        result
    }
    // A Session policy can span branches; a pending method belongs to one Agent.
    fn changes_compaction_target(&self, next: &PersistentSession) -> Result<bool> {
        let Some(old) = &self.persistent else { return Ok(false) };
        Ok(self.initial_compaction.is_some()
            && (old.handle.session_id() != next.handle.session_id()
                || old.handle.branch()?.id != next.handle.branch()?.id))
    }

    fn replace(&mut self, p: PersistentSession) -> Result<()> {
        let scope = self.sqlite_model_scope(&p)?;
        let switching = self.persistent.as_ref().is_some_and(|old| old.handle.session_id() != p.handle.session_id());
        let clear_method = self.changes_compaction_target(&p)?;
        if scope != self.file_config.model_scope || (switching && self.settings.profile.session_policy().is_some()) {
            self.with_new_model_scope(scope, |host| host.replace_bound(p, true))?;
        } else {
            self.replace_bound(p, false)?;
        }
        if clear_method {
            self.initial_compaction = None;
        }
        Ok(())
    }

    fn replace_bound(&mut self, p: PersistentSession, rebind: bool) -> Result<()> {
        let branch = p.handle.branch()?.id;
        let same_binding = self.agent.as_ref().is_some_and(|agent| {
            agent.execution_binding().is_none_or(|binding| {
                binding.session_id() == p.handle.session_id() && binding.branch_id() == branch
            })
        });
        if !rebind && same_binding {
            if let Some(agent) = &mut self.agent {
                p.apply_with_retry(agent, &self.file_config)?;
            }
            self.sqlite_store = Some(p.store.clone());
            self.persistent = Some(p);
            return Ok(());
        }
        if self.agent.is_none() {
            self.sqlite_store = Some(p.store.clone());
            self.persistent = Some(p);
            return Ok(());
        }
        if self.agent.as_ref().is_some_and(Agent::needs_reconciliation) {
            return Err(Error::Denied(
                "inspect and acknowledge uncertain effects before switching Agents",
            ));
        }

        let old_agent = self.agent.take();
        let old_persistent = self.persistent.take();
        let old_store = self.sqlite_store.clone();
        self.sqlite_store = Some(p.store.clone());
        self.persistent = Some(p);
        match self.ensure(false, "Switched Agent") {
            Ok(()) => {
                if let (Some(agent), Some(old)) = (&mut self.agent, &old_agent) {
                    agent.inherit_input_sources(old);
                }
                Ok(())
            }
            Err(error) => {
                self.agent = old_agent;
                self.persistent = old_persistent;
                self.sqlite_store = old_store;
                Err(error)
            }
        }
    }

    fn sqlite_model_scope(&self, p: &PersistentSession) -> Result<config::ModelScope> {
        let mut scope = config::ModelScope {
            user: Some(p.actor.clone()),
            project: Some(p.binding.working_directory.canonicalize()?),
            ..Default::default()
        };
        if self.file_config.model_policy.needs_workspace() {
            let id = p.store.session(&p.actor, p.handle.session_id())?.workspace_id;
            let workspace = p.store.workspace(&p.actor, None, &id)?;
            scope.organization = Some(workspace.domain_id);
            scope.workspace = Some(workspace.id);
        }
        Ok(scope)
    }

    #[cfg(feature = "workspace")]
    fn activate_saved_session(&mut self, p: PersistentSession) -> Result<()> {
        let scope = self.sqlite_model_scope(&p)?;
        let same_session = self.persistent.as_ref().is_some_and(|old| {
            old.actor == p.actor && old.handle.session_id() == p.handle.session_id()
        });
        if scope != self.file_config.model_scope
            || (!same_session && self.settings.profile.session_policy().is_some())
        {
            return self.with_new_model_scope(scope, |host| host.activate_saved_session_bound(p));
        }
        self.activate_saved_session_bound(p)
    }

    #[cfg(feature = "workspace")]
    fn activate_saved_session_bound(&mut self, p: PersistentSession) -> Result<()> {
        if let Some(agent) = &self.agent {
            if agent.needs_reconciliation() {
                let current = self
                    .persistent
                    .as_ref()
                    .map(|current| current.handle.session_id());
                if current != Some(p.handle.session_id()) {
                    return Err(Error::Denied(
                        "inspect and acknowledge uncertain effects before switching Agents",
                    ));
                }
            }
        }

        let binding = p.binding.clone();
        let same_connection = self.settings.profile_name == binding.profile_hint
            && sessions::destination_fingerprint(&self.settings.profile)?
                == binding.destination_fingerprint;
        let clear_method = self.account_selector.is_some()
            || !same_connection
            || self.settings.profile.model.as_ref().is_some_and(|model| model != &binding.model_hint)
            || self.changes_compaction_target(&p)?;
        let mut profile = if same_connection {
            self.settings.profile.clone()
        } else {
            self.file_config
                .connection(&binding.profile_hint)
                .ok_or_else(|| {
                    Error::Config(format!(
                        "saved Agent profile '{}' is no longer configured",
                        binding.profile_hint
                    ))
                })?
        };
        profile.model = Some(binding.model_hint.clone());
        profile.validate()?;
        if sessions::destination_fingerprint(&profile)? != binding.destination_fingerprint {
            return Err(Error::Denied(
                "saved Agent provider destination/auth binding changed; restore that profile or import into a new Session",
            ));
        }
        let context = ExecutionContext::capture(&binding.working_directory)?;
        let tool_root = binding.tool_root.canonicalize()?;
        if !tool_root.is_dir() {
            return Err(Error::Config(
                "saved Agent tool root is no longer a directory".into(),
            ));
        }

        let mut settings = self.settings.clone();
        settings.profile_name = binding.profile_hint.clone();
        settings.profile = profile;
        settings.system_prompt = binding.system_prompt.clone();
        let mut tools = self.tools.clone();
        tools.root = tool_root;

        let old_settings = self.settings.clone();
        let old_loaded_resources = self.loaded_resources.clone();
        let old_context = self.context.clone();
        let old_tools = self.tools.clone();
        let old_agent = self.agent.take();
        let old_persistent = self.persistent.take();
        let old_account_selector = self.account_selector.take();
        let old_performance = self.last_performance.clone();
        let old_session_performance = self.session_performance.clone();
        #[cfg(feature = "routing")]
        let old_route = self.last_route_operation.take();

        self.settings = settings;
        self.loaded_resources = tui::agent_resources::LoadedResourceSummary::with_system_prompt(
            tui::agent_resources::SystemPromptOrigin::SavedSession,
            self.settings.system_prompt.len(),
        );
        self.context = context;
        self.tools = tools;
        self.persistent = Some(p);
        self.last_performance = None;
        self.session_performance.clear();
        #[cfg(feature = "routing")]
        {
            self.last_route_operation = None;
        }

        match self.ensure(false, "Resumed Agent") {
            Ok(()) => {
                if let (Some(agent), Some(old)) = (&mut self.agent, &old_agent) {
                    agent.inherit_input_sources(old);
                }
                if clear_method {
                    self.initial_compaction = None;
                }
                Ok(())
            }
            Err(error) => {
                self.settings = old_settings;
                self.loaded_resources = old_loaded_resources;
                self.context = old_context;
                self.tools = old_tools;
                self.agent = old_agent;
                self.persistent = old_persistent;
                self.account_selector = old_account_selector;
                self.last_performance = old_performance;
                self.session_performance = old_session_performance;
                #[cfg(feature = "routing")]
                {
                    self.last_route_operation = old_route;
                }
                Err(error)
            }
        }
    }
    fn describe(&self, feedback: &mut tui::feedback::Feedback) -> Result<()> {
        let source = |value| match value {
            Some(config::PolicySource::UserProject) => "User in project".into(),
            Some(config::PolicySource::UserWorkspace) => "User in Workspace".into(),
            Some(config::PolicySource::Request) => "Command line".into(),
            Some(source) => format!("{source:?}"),
            None => "Built-in".into(),
        };
        let retries = self.file_config.retry_settings(self.pre_dispatch_retries)?;
        if retries.source.is_some() || retries.limited_by.is_some() {
            feedback.line(format_args!(
                "Pre-dispatch retries · {} ({}) · ceiling {} ({})",
                retries.policy.pre_dispatch_retries, source(retries.source), retries.ceiling, source(retries.limited_by),
            ));
            if retries.policy.pre_dispatch_retries > 0 {
                feedback.line(format_args!(
                    "First retry delay · {} ms ({})", retries.policy.initial_delay_ms, source(retries.delay_source)
                ));
            }
        }
        if let Some(p) = &self.persistent {
            let retries = self.file_config.scheduled_retry_settings()?;
            if retries.autonomous_source != Default::default()
                || retries.restart_source != Default::default()
                || retries.attempts_source != Default::default()
                || retries.max_elapsed_ms.is_some()
            {
                let provenance = |field: config::ScheduledRetrySource| {
                    let mut scope = source(field.preference);
                    if let Some(limit) = field.limited_by {
                        scope.push_str(&format!("; ceiling: {}", source(Some(limit))));
                    }
                    scope
                };
                use aw_agent_core::retry::Restart;
                let restart = match retries.restart {
                    Restart::Off => "off",
                    Restart::Ask => "ask",
                    Restart::ResumeSafe => "resume-safe",
                    Restart::RetryLast => "retry-last",
                };
                feedback.line(format_args!("Restart · {restart} ({}) · opening the Store never dispatches", provenance(retries.restart_source)));
                let mode = if retries.autonomous { "schedule proven non-dispatch only" } else { "ask" };
                feedback.line(format_args!("Opening retries · {mode} ({}) · {} attempts total ({})",
                    provenance(retries.autonomous_source), retries.max_attempts, provenance(retries.attempts_source)));
                if let Some(ms) = retries.max_elapsed_ms {
                    feedback.line(format_args!("Retry window · {ms} ms from original admission ({})",
                        provenance(retries.elapsed_source)));
                }
                if retries.autonomous {
                    let delay = retries.backoff;
                    feedback.line(format_args!("Backoff · {}–{} ms · then every {} ms · use /pending retry when due",
                        delay.initial_ms, delay.maximum_ms, delay.periodic_ms.unwrap_or(delay.maximum_ms)));
                }
            }
            let snapshot = p.agent_snapshot()?;
            feedback.line(format_args!(
                "Agent {} · sqlite · {} · rev {}",
                snapshot.canonical_ref,
                terminal::safe_text(&snapshot.title),
                snapshot.rev,
            ));
            self.describe_budget(p, &snapshot, feedback)?;
            return Ok(());
        }
        #[cfg(feature = "jsonl")]
        if let Some(p) = &self.jsonl_persistent {
            let b = p.branch()?;
            let view = p.view()?;
            feedback.line(format_args!(
                "saved session {} · jsonl · {} · branch {}",
                p.session_id(),
                terminal::safe_text(&view.session.title),
                terminal::safe_text(&b.name),
            ));
            return Ok(());
        }
        feedback.line(format_args!("memory only; restart loses history and interruption receipts"));
        Ok(())
    }
    fn describe_budget(
        &self,
        saved: &PersistentSession,
        snapshot: &aw_store::AgentSnapshot,
        feedback: &mut tui::feedback::Feedback,
    ) -> Result<()> {
        if snapshot.caller_permissions.submit && !self.file_config.chat_budget.is_empty() {
            let block = if let Some(owner) = &self.budget_owner {
                let status = owner.status(&saved.handle)?;
                for balance in status.balances {
                    let aw_agent_core::budget::ChatLimit::Attempts(limit) = balance.limit else { continue };
                    let source = if balance.default { "default" } else { "cap" };
                    let reset = balance.renews_at.map_or_else(
                        || "lifetime".to_owned(),
                        |due| format!("renews {}", Self::relative_deadline(due)),
                    );
                    feedback.line(format_args!(
                        "{:?} chat {source} · {} of {limit} starts · {} held · {} available · {reset}",
                        balance.scope, balance.spent, balance.held, balance.available.unwrap_or_default(),
                    ));
                }
                status.block
            } else {
                saved.handle.next_chat_budget_block()?
            };
            if let Some(block) = block {
                let wait = block.renews_at.map_or_else(
                    || "no automatic renewal".into(),
                    |due| format!("renewal {}", Self::relative_deadline(due)),
                );
                feedback.line(format_args!("{} · {wait}", block.reason));
            }
        }
        Ok(())
    }

    fn relative_deadline(due: i64) -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros();
        let seconds = (due.max(0) as u128).saturating_sub(now).div_ceil(1_000_000);
        match seconds {
            0 => "due now".into(),
            1..60 => format!("in {seconds} s"),
            _ => format!("in {} min", seconds.div_ceil(60)),
        }
    }

    fn pending_command(&self, args: &str, feedback: &mut tui::feedback::Feedback) -> Result<()> {
        use aw_store::AgentAdmission;
        use queued_prompt::number;
        let saved = self.stored()?;
        let handle = &saved.handle;
        let snapshot = saved.agent_snapshot()?;
        let usage = || Error::Config(tui::commands::PENDING_USAGE.into());
        // Only the first three fields are syntax. Never tokenize, render or
        // dispatch the replacement text as a new prompt or slash command.
        if let Some(("edit", rest)) = args.trim_start().split_once(char::is_whitespace) {
            let (id, rest) = rest.trim_start().split_once(char::is_whitespace).ok_or_else(usage)?;
            let (revision, text) = rest.trim_start().split_once(char::is_whitespace)
                .filter(|(_, text)| !text.trim().is_empty()).ok_or_else(usage)?;
            let revision = number(revision)?;
            handle.edit_pending_input(id, revision, self.pending_writer_epoch()?, text)?;
            feedback.line(format_args!("Edited pending input {} rev {} · not sent.", terminal::safe_text(id), revision + 1));
            queued_prompt::show_changed_revision(id, revision + 1, feedback);
            return Ok(());
        }
        match args.split_whitespace().take(7).collect::<Vec<_>>().as_slice() {
            [] => {
                feedback.line(format_args!("Future admission · {:?} · follow the original input: /pending delivery KEY", snapshot.admission));
                feedback.line(format_args!("Check a live update: /pending steer TURN KEY or /pending interrupt TURN KEY · acceptance is not application."));
                let activity = handle.input_activity()?;
                let describe = queued_prompt::describe_execution;
                if let Some(last) = activity.latest_run {
                    feedback.line(format_args!("Latest local run · {}", describe(last)));
                }
                if activity.needs_reconciliation {
                    feedback.line(format_args!("Inspection required before execution · check effects; no work repeated."));
                }
                if let Some(notice) = handle.head_recovery_notice()? {
                    feedback.line(format_args!("Recovery · {}", terminal::safe_text(&notice)));
                }
                self.describe_budget(saved, &snapshot, feedback)?;
                let waits = saved.retry_handle(&self.file_config)?.pending_retries(33)?;
                let queue = activity.outstanding;
                if queue.is_empty() {
                    feedback.line(format_args!("No outstanding queued inputs."));
                } else {
                    feedback.line(format_args!("Mailbox order before priority and fairness · delivery is not an answer"));
                    if queue.iter().any(|i| matches!(i.state, aw_store::QueueState::Claimed | aw_store::QueueState::Accepted)
                        && !activity.accepted_executions.contains_key(&i.request_id)) {
                        feedback.line(format_args!("Interrupted delivery before a Run? /pending recover ID REV → unsent draft only"));
                    }
                    for item in queue {
                        feedback.line(format_args!("  {:?} · {} rev {} · {:?} · priority {}",
                            item.state, terminal::safe_text(&item.request_id), item.revision,
                            item.target, item.priority));
                        if let Some(&run) = activity.accepted_executions.get(&item.request_id) {
                            feedback.line(format_args!("    {} · delivery not finalized", describe(run)));
                            if run.attachment == aw_store::TurnAttachment::Attached
                                && !run.provider_dispatch_unknown && !activity.needs_reconciliation
                            {
                                match run.status {
                                    aw_store::TurnStatus::Completed => feedback.line(format_args!("    Lost owner after completion? /pending reconcile ID REV · verify and close delivery only")),
                                    aw_store::TurnStatus::Failed if waits.len() <= 32 && !waits.iter().any(|wait| wait.turn == run.turn) => {
                                        feedback.line(format_args!("    Lost owner after failure? /pending reconcile ID REV · close delivery only with proof of no dispatch and no active retry"));
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                    feedback.line(format_args!("Pending only: /pending edit ID REV TEXT · /pending move ID REV before|after ANCHOR ANCHOR_REV"));
                    feedback.line(format_args!("Save as unsent Agent draft: /pending pull ID REV · reopen: /pending saved ID REV · discard: /pending drop ID REV or /pending discard ID REV"));
                    feedback.line(format_args!("Run one eligible follow-up: /pending run-id ID REV · original: /pending show KEY → /pending run KEY ID"));
                }
                if !activity.recent.is_empty() {
                    feedback.line(format_args!("Recent deliveries · newest first"));
                    for item in activity.recent {
                        let result = item.execution.map(|run| {
                            let mut text = describe(run);
                            if run.status == aw_store::TurnStatus::Failed && run.attachment == aw_store::TurnAttachment::Attached {
                                text.push_str(" · check /history for the original prompt");
                            }
                            text
                        }).unwrap_or_else(|| "no confirmed execution".into());
                        feedback.line(format_args!("  {:?} · {} · {result}", item.state, terminal::safe_text(&item.request_id)));
                    }
                }
                let mut has_wait = false;
                for wait in waits.iter().take(32) {
                    let state = if wait.is_expired() {
                        "expired · no retry".to_owned()
                    } else if wait.policy_blocked {
                        "blocked by current retry limits".to_owned()
                    } else {
                        has_wait |= wait.at_head && snapshot.admission == AgentAdmission::Open
                            && !activity.needs_reconciliation;
                        let status = if wait.claimed { "claimed, not started" } else { "scheduled" };
                        let mut timing = format!("{status} · {}", Self::relative_deadline(wait.due_at));
                        if let Some(end) = wait.deadline_at {
                            timing.push_str(&format!(" · expires {}", Self::relative_deadline(end)));
                        }
                        timing
                    };
                    feedback.line(format_args!(
                        "Turn {} · attempt {} {state} · limit {}{} · unknown usage: {} · /pending stop {}",
                        wait.turn, wait.next_attempt, wait.max_attempts,
                        if wait.at_head { "" } else { " · not the current head" },
                        wait.unknown_attempts, wait.turn,
                    ));
                }
                if has_wait {
                    feedback.line(format_args!("Latest due Turn only: /pending retry TURN · new attempt may be billed; queued inputs stay here."));
                }
                if waits.len() > 32 {
                    feedback.line(format_args!("Showing the first 32 retry waits."));
                }
            }
            ["show", key] => self.show_queued_prompt(key, feedback)?,
            ["delivery", key] => self.show_delivery(key, feedback)?,
            [action @ ("steer" | "interrupt"), turn, key] => {
                self.show_control(action, number(turn)?, key, feedback)?;
            }
            [action @ ("hold" | "resume")] => {
                let state = if *action == "hold" { AgentAdmission::Held } else { AgentAdmission::Open };
                let updated = saved.store.agent_admission(
                    &saved.actor, &snapshot.canonical_ref, state, Some(snapshot.rev),
                )?;
                feedback.line(format_args!("Future admission · {:?} · no inputs dispatched or discarded", updated.admission));
            }
            ["move", id, revision, side @ ("before" | "after"), anchor, anchor_revision] => {
                let revision = number(revision)?;
                let anchor_revision = number(anchor_revision)?;
                handle.move_pending_input(id, revision, self.pending_writer_epoch()?, anchor, anchor_revision, *side == "before")?;
                feedback.line(format_args!("Moved pending input {} rev {} {side} {} rev {anchor_revision} · not sent.",
                    terminal::safe_text(id), revision + 1, terminal::safe_text(anchor)));
                queued_prompt::show_changed_revision(id, revision + 1, feedback);
            }
            ["reconcile", id, revision] => {
                let revision = number(revision)?;
                let epoch = self.pending_writer_epoch()?;
                let result = handle.reconcile_accepted_input(id, revision, epoch)?;
                let turn = result.turn;
                if result.status == aw_store::TurnStatus::Completed {
                    feedback.line(format_args!("Finalized delivery of {} for completed Turn {turn} · nothing rerun or sent.", terminal::safe_text(id)));
                } else {
                    feedback.line(format_args!("Closed delivery of {} · Turn {turn} failed before provider dispatch · no answer.", terminal::safe_text(id)));
                    feedback.line(format_args!("See #{turn} in /history or recall with /prompts all then Ctrl+P. Nothing retried; later inputs stay queued."));
                }
            }
            ["discard" | "drop", id, revision] => {
                let revision = number(revision)?;
                handle.discard_pending_input(id, revision, self.pending_writer_epoch()?)?;
                feedback.line(format_args!("Discarded pending input {} rev {revision}.", terminal::safe_text(id)));
            }
            ["stop", turn] => {
                let turn = number(turn)?;
                handle.stop_pending_retry(turn)?;
                feedback.line(format_args!("Stopped retry of Turn {turn}. Queued inputs preserved."));
            }
            _ => return Err(usage()),
        }
        Ok(())
    }

    fn stored(&self) -> Result<&PersistentSession> {
        self.persistent.as_ref().ok_or_else(|| {
            Error::Config(
                "no active saved session; send a prompt or restart with --session-id ID".into(),
            )
        })
    }
    fn context_action<C: std::future::Future<Output = ()> + Send>(
        &mut self,
        command: aw::context_flow::Command,
        cancel: C,
    ) -> Result<serde_json::Value> {
        self.ensure(false, "Context workflow")?;
        if self.runtime.is_none() {
            self.runtime = Some(runtime()?);
        }
        let runtime = self
            .runtime
            .as_ref()
            .ok_or(Error::Storage("runtime missing"))?;
        let saved = self.persistent.as_mut().ok_or(Error::Denied(
            "context flow requires the SQLite context-flow capability",
        ))?;
        saved.handle = saved.retry_handle(&self.file_config)?;
        runtime.block_on(aw::context_flow::execute(
            self.agent.as_mut().ok_or(Error::Storage("agent missing"))?,
            saved,
            command,
            cancel,
        ))
    }
    fn resume_session(&mut self, id: &str, branch: &str) -> Result<()> {
        match self.store_backend {
            resources_cli::SessionStoreBackendArg::Sqlite => {
                let persistent = if let Some(current) = &self.persistent {
                    current.open_session(id, branch)?
                } else {
                    let store = self.saved_session_store()?;
                    PersistentSession::open(
                        store,
                        sessions::actor(&self.context, false)?,
                        sessions::binding(&self.settings, &self.context, &self.tools)?,
                        id,
                        branch,
                        false,
                    )?
                };
                self.replace(persistent)?;
            }
            resources_cli::SessionStoreBackendArg::Jsonl => {
                #[cfg(feature = "jsonl")]
                {
                    if branch != "main" {
                        return Err(Error::Denied("JSONL uses one main branch per Session file"));
                    }
                    let persistent = if let Some(current) = &self.jsonl_persistent {
                        current.open_session(id, "main")?
                    } else {
                        let store = if let Some(store) = &self.jsonl_store {
                            store.clone()
                        } else {
                            sessions::jsonl_store(
                                self.state_dir
                                    .as_deref()
                                    .ok_or(Error::Denied("state disabled"))?,
                            )?
                        };
                        JsonlPersistentSession::open(
                            store,
                            sessions::actor(&self.context, false)?,
                            sessions::binding(&self.settings, &self.context, &self.tools)?,
                            id,
                            "main",
                            false,
                        )?
                    };
                    self.replace_jsonl(persistent)?;
                }
                #[cfg(not(feature = "jsonl"))]
                return Err(Error::Config(
                    "this build does not include the jsonl session backend".into(),
                ));
            }
        }
        Ok(())
    }

    #[cfg(feature = "jsonl")]
    fn jsonl_histories(&self) -> Result<Vec<SessionInfo>> {
        if let Some(persistent) = &self.jsonl_persistent {
            return persistent.list();
        }
        let actor = sessions::actor(&self.context, false)?;
        if let Some(store) = &self.jsonl_store {
            return store.list(&actor);
        }
        sessions::jsonl_store(
            self.state_dir
                .as_deref()
                .ok_or(Error::Denied("state disabled"))?,
        )?
        .list(&actor)
    }

    fn choose_resume_session(&mut self, feedback: &mut tui::feedback::Feedback) -> Result<Option<String>> {
        let (rows, authority) = match self.store_backend {
            resources_cli::SessionStoreBackendArg::Sqlite => {
                let actor = sessions::actor(&self.context, false)?;
                match self.existing_sqlite_store()? {
                    Some(store) => (store.list(&actor)?, Some((store, actor))),
                    None => (Vec::new(), None),
                }
            }
            resources_cli::SessionStoreBackendArg::Jsonl => {
                #[cfg(feature = "jsonl")]
                {
                    (self.jsonl_histories()?, None)
                }
                #[cfg(not(feature = "jsonl"))]
                return Err(Error::Config(
                    "this build does not include the jsonl session backend".into(),
                ));
            }
        };
        let choices = rows
            .into_iter()
            .take(200)
            .map(|session| {
                let autonomous = match &authority {
                    Some((store, actor)) => store.session_is_autonomous(actor, &session.id)?,
                    None => false,
                };
                Ok(tui::picker::Choice {
                    id: session.id,
                    label: terminal::safe_text(&session.title),
                    detail: session.binding.working_directory.display().to_string(),
                    autonomous,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        if choices.is_empty() {
            feedback.line(format_args!("No saved Sessions."));
            return Ok(None);
        }
        tui::picker::choose("Resume Session", &choices, self.ui.theme)
    }

    #[cfg(test)]
    fn command(&mut self, line: &str) -> Result<bool> {
        self.command_with(line, &mut Default::default())
    }

    fn command_with(&mut self, line: &str, feedback: &mut tui::feedback::Feedback) -> Result<bool> {
        let (raw_verb, rest) = line.trim_start().split_once(' ').unwrap_or((line.trim(), ""));
        let canonical =
            crate::tui::commands::canonical_slash_name(raw_verb.trim_start_matches('/'))
                .map(|name| format!("/{name}"));
        let verb = canonical.as_deref().unwrap_or(raw_verb);
        let rest = if verb == "/pending" { rest.trim_start() } else { rest.trim() };
        match verb {
            "/prompt" | "/skill" => {
                self.verify_project()?;
                if let Some(project) = &self.project {
                    let values = if verb == "/prompt" {
                        project.templates.keys().collect::<Vec<_>>()
                    } else {
                        project.skills.keys().collect::<Vec<_>>()
                    };
                    feedback.line(format_args!(
                        "Approved {verb} resources: {}",
                        values
                            .iter()
                            .map(|name| terminal::safe_text(name))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                } else {
                    feedback.line(format_args!("No source-pinned project selected; use --resources-project."));
                }
            }
            _ if verb.starts_with("/skill:") => {
                let name = &verb["/skill:".len()..];
                let prompt = self.render_named_skill(name, rest)?;
                self.ensure(false, line)?;
                let result = self.prompt(prompt, PromptSource::Rendered);
                self.remember_turn(&result, self.ui.tui_mode);
                result?;
            }
            _ if verb.starts_with("/prompt:") => {
                let name = &verb["/prompt:".len()..];
                let prompt = self.render_named_prompt(name, rest)?;
                self.ensure(false, line)?;
                let result = self.prompt(prompt, PromptSource::Rendered);
                self.remember_turn(&result, self.ui.tui_mode);
                result?;
            }
            "/status" => self.describe(feedback)?,
            "/pending" if matches!(rest.split_whitespace().next(), Some("run" | "run-id" | "retry" | "pull" | "recover")) => return Ok(false),
            "/pending" => self.terminal_input(|host| host.pending_command(rest, feedback))?,
            "/steer" | "/interrupt" => return Err(Error::Denied(
                "steer and interrupt require a live saved Turn; no follow-up queued",
            )),
            "/think" => {
                if rest.is_empty() {
                    feedback.line(format_args!(
                        "Thinking effort: {}",
                        self.settings
                            .profile
                            .selected_reasoning_effort()
                            .map_or("provider default", |effort| effort.label())
                    ));
                } else {
                    let effort = config::ReasoningEffort::parse(rest).ok_or_else(|| {
                        Error::Config("/think instant|low|med|high|xhigh|max".into())
                    })?;
                    self.set_reasoning_effort(effort)?;
                    feedback.line(format_args!("Thinking effort: {}", effort.label()));
                }
            }
            "/theme" => {
                if rest.is_empty() {
                    feedback.line(format_args!(
                        "Theme: {} · approved named themes: {}",
                        match self.ui.theme {
                            config::ThemeMode::System => "auto",
                            config::ThemeMode::Dark => "dark",
                            config::ThemeMode::Light => "light",
                        },
                        self.project.as_ref().map_or_else(
                            || "none".into(),
                            |p| p.themes.keys().cloned().collect::<Vec<_>>().join(", ")
                        ),
                    ));
                } else {
                    let (theme, accent) = match rest {
                        "auto" | "system" => (config::ThemeMode::System, None),
                        "dark" => (config::ThemeMode::Dark, None),
                        "light" => (config::ThemeMode::Light, None),
                        name => {
                            self.verify_project()?;
                            let selected = self
                                .project
                                .as_ref()
                                .ok_or(Error::Denied(
                                    "named theme requires approved --resources-project",
                                ))?
                                .theme(name)?;
                            (selected.base, selected.accent)
                        }
                    };
                    let mut ui = self.ui.clone();
                    ui.theme = theme;
                    ui.theme_accent = accent;
                    ui.validate()?;
                    self.apply_ui(ui)?;
                    feedback.line(format_args!("Theme: {}", terminal::safe_text(rest)));
                }
            }
            "/title-generate" => {
                if !rest.is_empty() {
                    return Err(Error::Config("/title-generate takes no arguments".into()));
                }
                feedback.line(format_args!("Generating Agent title…"));
                let expected = self.stored()?.agent_snapshot()?;
                let title = self.edit_title(&expected, TitleEdit::Generate)?;
                feedback.line(format_args!("Agent: {}", terminal::safe_text(&title)));
            }
            "/btw" => {
                if rest.is_empty() {
                    return Err(Error::Config("/btw QUESTION".into()));
                }
                feedback.line(format_args!("BTW · working · tool-free and not added to Agent history"));
                let prompt = aw::presentation::side_prompt(rest);
                let answer = self.side_inference(&prompt)?;
                feedback.line(format_args!(
                    "\nBTW · not added to Agent history\n{}\n",
                    terminal::safe_text(&answer)
                ));
            }
            "/keymap" => feedback.help(&self.ui, tui::commands::INLINE_KEYMAP)?,
            "/context-flow" => {
                let command:aw::context_flow::Command=serde_json::from_str(rest).map_err(|_|Error::Config("/context-flow {typed JSON command}; see .agents/docs/CONTEXT-FLOW-IMPLEMENTATION.md".into()))?;
                let result = self.context_action(command, interrupt())?;
                feedback.json(&result)?;
            }
            "/agent-get" | "/agent-list" | "/agent-access-list" | "/agent-inputs-list" => {
                let p = self.stored()?;
                let (reference, _) = Self::sqlite_agent_label(p)?;
                let origin = aw_control::wire::AgentRef::new(reference)
                    .map_err(|_| Error::Storage("invalid selected Agent ref"))?;
                let context = aw_host::CallContext::from_trusted_host(
                    &p.actor,
                    origin.as_str(),
                    origin.project_ref(),
                )?;
                let service = aw_host::Service::from_store(p.store.clone());
                let agents = service.agents();
                if verb == "/agent-list" {
                    let cursor = (!rest.is_empty()).then_some(rest);
                    let limit = resources_cli::DEFAULT_PAGE;
                    let items = agents.list(&context, None, cursor, limit)?;
                    feedback.json(&agent_page_value(origin.project_ref(), &items, limit))?;
                } else if verb == "/agent-inputs-list" {
                    let target = if rest.is_empty() { "." } else { rest };
                    feedback.json(&service.drafts().plan(&context, target)?)?;
                } else if verb == "/agent-access-list" {
                    let target = if rest.is_empty() { "." } else { rest };
                    let detail = agents.access_list_with_audience(&context, target)?;
                    feedback.json(&agent_access_inspection_value(&detail))?;
                } else {
                    let mut args = rest.split_whitespace().peekable();
                    let summaries = args.next_if_eq(&"--summaries").is_some();
                    let target = args.next().unwrap_or(".");
                    if args.next().is_some() {
                        return Err(Error::Config("/agent-get [--summaries] [AGENT_REF]".into()));
                    }
                    let value = if summaries {
                        agent_inspection_value(&agents.get_with_summaries(&context, target)?)
                    } else {
                        agent_snapshot_value(&agents.get(&context, target)?)
                    };
                    feedback.json(&value)?;
                }
            }
            "/session" if self.store_backend == resources_cli::SessionStoreBackendArg::Jsonl => {
                self.describe(feedback)?
            }
            "/session" => {
                return Err(Error::Config(
                    "use /agent-get [--summaries] [AGENT_REF] for SQLite inspection".into(),
                ))
            }
            "/title" => {
                let title = match self.store_backend {
                    resources_cli::SessionStoreBackendArg::Sqlite => {
                        let expected = self.stored()?.agent_snapshot()?;
                        if rest.is_empty() {
                            expected.title
                        } else {
                            self.edit_title(&expected, TitleEdit::Set(rest.into()))?
                        }
                    }
                    resources_cli::SessionStoreBackendArg::Jsonl => {
                        #[cfg(feature = "jsonl")]
                        {
                            let p = self.jsonl_stored()?;
                            if rest.is_empty() {
                                p.view()?.session.title
                            } else {
                                p.set_title(rest)?.title
                            }
                        }
                        #[cfg(not(feature = "jsonl"))]
                        return Err(Error::Config(
                            "this build does not include the jsonl session backend".into(),
                        ));
                    }
                };
                feedback.line(format_args!("Agent: {}", terminal::safe_text(&title)));
            }
            #[cfg(feature = "jsonl")]
            "/sessions" if self.store_backend == resources_cli::SessionStoreBackendArg::Jsonl => {
                feedback.json(&self.jsonl_histories()?)?;
            }
            "/sessions" => {
                return Err(Error::Config(
                    "use /agent-list [CURSOR] for SQLite discovery".into(),
                ))
            }
            "/branches" => match self.store_backend {
                resources_cli::SessionStoreBackendArg::Sqlite => {
                    feedback.json(&self.stored()?.branches()?)?
                }
                resources_cli::SessionStoreBackendArg::Jsonl => {
                    #[cfg(feature = "jsonl")]
                    feedback.json(&self.jsonl_stored()?.branches()?)?;
                    #[cfg(not(feature = "jsonl"))]
                    return Err(Error::Config(
                        "this build does not include the jsonl session backend".into(),
                    ));
                }
            },
            "/tree" => match self.store_backend {
                resources_cli::SessionStoreBackendArg::Sqlite => {
                    let p = self.stored()?;
                    feedback.json(
                        &serde_json::json!({"branches":p.branches()?,"nodes":p.store.tree(&p.actor,p.handle.session_id())?}),
                    )?;
                }
                resources_cli::SessionStoreBackendArg::Jsonl => {
                    #[cfg(feature = "jsonl")]
                    {
                        let p = self.jsonl_stored()?;
                        let view = p.view()?;
                        feedback.json(&serde_json::json!({
                            "branches": p.branches()?,
                            "history": view.history,
                            "note": "JSONL stores one linear main branch per file; fork creates a new Session file"
                        }))?;
                    }
                    #[cfg(not(feature = "jsonl"))]
                    return Err(Error::Config(
                        "this build does not include the jsonl session backend".into(),
                    ));
                }
            },
            "/context" => {
                if let Some(p) = &self.persistent {
                    feedback.json(&p.context()?)?;
                } else if self.has_persistence() {
                    return Err(Error::Denied(
                        "selected session backend does not provide checkpoint/context-flow capability",
                    ));
                } else {
                    feedback.line(format_args!("No saved active context yet."));
                }
            }
            "/usage" => {
                let p = self.stored().map_err(|_| {
                    Error::Denied("usage accounting requires the SQLite store capability")
                })?;
                feedback.json(&p.store.usage(&p.actor, p.handle.session_id())?)?;
            }
            "/switch" => match self.store_backend {
                resources_cli::SessionStoreBackendArg::Sqlite => {
                    let p = self.stored()?.switch_branch(rest)?;
                    self.replace(p)?;
                    self.describe(feedback)?;
                }
                resources_cli::SessionStoreBackendArg::Jsonl => {
                    #[cfg(feature = "jsonl")]
                    {
                        if rest != "main" {
                            return Err(Error::Denied(
                                "JSONL uses one main branch per Session file; use /fork NAME instead",
                            ));
                        }
                        let current = self.jsonl_stored()?.clone();
                        let id = current.session_id().to_owned();
                        self.replace_jsonl(current.open_session(&id, "main")?)?;
                        self.describe(feedback)?;
                    }
                    #[cfg(not(feature = "jsonl"))]
                    return Err(Error::Config(
                        "this build does not include the jsonl session backend".into(),
                    ));
                }
            },
            "/resume" => {
                if rest.is_empty() {
                    if self.ui.tui_mode == config::TuiMode::Compat {
                        return Err(Error::Config("use /resume SESSION [BRANCH]".into()));
                    }
                    if let Some(id) = self.choose_resume_session(feedback)? {
                        self.resume_session(&id, "main")?;
                        self.describe(feedback)?;
                    }
                } else {
                    let (id, branch) = tui::commands::parse_resume_args(rest)
                        .ok_or_else(|| Error::Config("/resume SESSION [BRANCH]".into()))?;
                    self.resume_session(id, branch)?;
                    self.describe(feedback)?;
                }
            }
            "/fork" => {
                let (name, at) = tui::commands::parse_fork_args(rest)
                    .ok_or_else(|| Error::Config("/fork NAME [NODE_ID]".into()))?;
                match self.store_backend {
                    resources_cli::SessionStoreBackendArg::Sqlite => {
                        let p = self.stored()?.fork(name, at)?;
                        self.replace(p)?;
                    }
                    resources_cli::SessionStoreBackendArg::Jsonl => {
                        #[cfg(feature = "jsonl")]
                        {
                            let p = self.jsonl_stored()?.fork(name, at)?;
                            self.replace_jsonl(p)?;
                        }
                        #[cfg(not(feature = "jsonl"))]
                        return Err(Error::Config(
                            "this build does not include the jsonl session backend".into(),
                        ));
                    }
                }
                self.describe(feedback)?;
            }
            "/checkpoint" => {
                if !matches!(
                    self.store_backend,
                    resources_cli::SessionStoreBackendArg::Sqlite
                ) {
                    return Err(Error::Denied(
                        "checkpoint/context compaction requires the SQLite store capability",
                    ));
                }
                let p = self.stored()?.checkpoint(rest)?;
                self.replace(p)?;
                feedback.line(format_args!("Explicit summary saved. Original nodes remain; future context starts at this checkpoint."));
            }
            "/export" => match self.store_backend {
                resources_cli::SessionStoreBackendArg::Sqlite => {
                    self.stored()?.export(Path::new(rest))?;
                    feedback.line(format_args!("Export written as a new private file. Inspect before sharing."));
                }
                resources_cli::SessionStoreBackendArg::Jsonl => {
                    #[cfg(feature = "jsonl")]
                    {
                        use aw_store_api::SessionBackend;
                        if rest.is_empty() {
                            return Err(Error::Config("/export PATH".into()));
                        }
                        let p = self.jsonl_stored()?;
                        let document = p.store.export_document(&p.actor, p.session_id(), "main")?;
                        let bytes =
                            aw_session_format::encode(aw_session_format::Format::Aw, &document)?;
                        let path = Path::new(rest);
                        if path.exists() {
                            return Err(Error::Conflict(
                                "refusing to overwrite an existing session export",
                            ));
                        }
                        let mut file = std::fs::OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(path)?;
                        file.write_all(&bytes)?;
                        file.sync_all()?;
                        feedback.line(format_args!("Portable aw JSONL export written. Inspect before sharing."));
                    }
                    #[cfg(not(feature = "jsonl"))]
                    return Err(Error::Config(
                        "this build does not include the jsonl session backend".into(),
                    ));
                }
            },
            "/backup" => {
                if !matches!(
                    self.store_backend,
                    resources_cli::SessionStoreBackendArg::Sqlite
                ) {
                    return Err(Error::Denied(
                        "backup/restore generation fencing requires the SQLite store capability",
                    ));
                }
                self.stored()?.store.backup(Path::new(rest))?;
                feedback.line(format_args!("Private SQLite snapshot created."));
            }
            "/acknowledge" => {
                let note = if rest.is_empty() {
                    tui::commands::DEFAULT_ACKNOWLEDGEMENT
                } else {
                    rest
                };
                if self.agent.is_none() {
                    if let Some(p) = &self.persistent {
                        use aw_agent_core::TurnJournal;
                        runtime()?.block_on(p.handle.acknowledge(note.into()))?;
                    } else {
                        #[cfg(feature = "jsonl")]
                        if let Some(p) = &self.jsonl_persistent {
                            let journal = p.cursor.journal();
                            runtime()?.block_on(journal.acknowledge(note.into()))?;
                        } else {
                            feedback.line(format_args!("No active session to acknowledge."));
                            return Ok(true);
                        }
                        #[cfg(not(feature = "jsonl"))]
                        {
                            feedback.line(format_args!("No active session to acknowledge."));
                            return Ok(true);
                        }
                    }
                } else {
                    if self.runtime.is_none() {
                        self.runtime = Some(runtime()?);
                    }
                    self.runtime
                        .as_ref()
                        .ok_or(Error::Storage("runtime missing"))?
                        .block_on(
                            self.agent
                                .as_mut()
                                .ok_or(Error::Storage("agent missing"))?
                                .acknowledge_reconciliation(note),
                        )?;
                }
                if let Some(a) = &mut self.agent {
                    if let Some(p) = &self.persistent {
                        p.apply_with_retry(a, &self.file_config)?;
                    }
                    #[cfg(feature = "jsonl")]
                    if let Some(p) = &self.jsonl_persistent {
                        p.apply(a)?;
                    }
                }
                feedback.line(format_args!("Inspection recorded; no files restored, tools replayed, or permissions expanded."));
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(4)
        .build()?)
}
async fn interrupt() {
    if tokio::signal::ctrl_c().await.is_err() {
        eprintln!("aw: cannot install Ctrl-C handler; cancelling");
    }
}
impl aw::headless::Driver for Host {
    fn next_turn_options(&self) -> Option<&aw_agent_core::TurnOptions> {
        Some(&self.next_turn_options)
    }

    fn control_port(&self) -> Option<Arc<dyn aw::headless::ControlPort>> {
        self.control_port
            .as_ref()
            .map(|port| port.clone() as Arc<dyn aw::headless::ControlPort>)
    }
    fn actor_available(&self) -> bool {
        self.actor_owner.is_some()
    }
    fn live_control_port(&self) -> Option<std::sync::Arc<dyn aw::headless::LiveControlPort>> {
        self.actor_owner.as_ref().map(|owner| {
            std::sync::Arc::new(owner.clone()) as std::sync::Arc<dyn aw::headless::LiveControlPort>
        })
    }
    #[cfg(feature = "workspace")]
    fn live_source_withdrawal_port(
        &self,
    ) -> Option<Arc<dyn aw::headless::LiveSourceWithdrawalPort>> {
        self.native_source_withdrawal
            .as_ref()
            .map(|owner| owner.clone() as Arc<dyn aw::headless::LiveSourceWithdrawalPort>)
    }
    fn agent_create_port(&self) -> Option<std::sync::Arc<dyn aw::headless::AgentCreatePort>> {
        self.agent_create_owner
            .as_ref()
            .map(|owner| owner.clone() as std::sync::Arc<dyn aw::headless::AgentCreatePort>)
    }
    fn agent_state_port(&self) -> Option<std::sync::Arc<dyn aw::headless::AgentStatePort>> {
        self.agent_state_port
            .as_ref()
            .map(|port| port.clone() as std::sync::Arc<dyn aw::headless::AgentStatePort>)
    }
    fn agent_inputs_port(&self) -> Option<std::sync::Arc<dyn aw::headless::AgentInputsPort>> {
        self.agent_inputs_owner.as_ref().map(|owner| {
            std::sync::Arc::new(StdioAgentInputsPort {
                inner: owner.clone(),
            }) as std::sync::Arc<dyn aw::headless::AgentInputsPort>
        })
    }
    fn checkpoint_read_port(&self) -> Option<std::sync::Arc<dyn aw::headless::CheckpointReadPort>> {
        self.agent_state_port
            .as_ref()
            .map(|owner| owner.clone() as std::sync::Arc<dyn aw::headless::CheckpointReadPort>)
    }
    fn checkpoint_create_port(
        &self,
    ) -> Option<std::sync::Arc<dyn aw::headless::CheckpointCreatePort>> {
        #[cfg(feature = "workspace")]
        if let Some(root) = &self.source_construction.checkpoint_capture_root {
            return Some(Arc::new(source_construction_rpc::CapturePort {
                state: self.agent_state_port.as_ref()?.clone(),
                approval_root: root.clone(),
                history_enabled: self.checkpoint_create_enabled,
            }));
        }
        if !self.checkpoint_create_enabled {
            return None;
        }
        self.agent_state_port
            .as_ref()
            .map(|owner| owner.clone() as std::sync::Arc<dyn aw::headless::CheckpointCreatePort>)
    }
    fn checkpoint_restore_port(
        &self,
    ) -> Option<std::sync::Arc<dyn aw::headless::CheckpointRestorePort>> {
        let state = self.agent_state_port.as_ref()?;
        #[cfg(feature = "workspace")]
        if let Some(path) = &self.source_construction.checkpoint_restore_approval {
            return Some(Arc::new(source_construction_rpc::RestorePort {
                state: state.clone(),
                approval: path.clone(),
            }));
        }
        let root = self.checkpoint_restore_root.as_ref()?;
        let creator = self.agent_create_owner.as_ref()?;
        // Offline task recovery must reconstruct the exact template from
        // durable Session metadata. Do not create a task receipt from a
        // live context-transfer or unsaved provider/model selection.
        let recoverable_template = cfg!(feature = "workspace")
            && state
                .store
                .agent_execution_binding(&state.caller, &state.current_agent_ref)
                .and_then(|execution| state.store.session(&state.caller, execution.session_id()))
                .is_ok_and(|session| session.binding == creator.binding);
        let baseline = aw_host::checkpoint_baseline::EmptyCheckpointRestore::from_trusted_host(
            state.store.clone(),
            state.caller.clone(),
            state.current_project_ref.clone(),
            creator.binding.clone(),
            root.clone(),
        )
        .with_writer_epoch(state.writer_epoch)
        .with_initial_task_allowed(recoverable_template);
        #[cfg(feature = "workspace")]
        let baseline = match &self.source_construction.checkpoint_restore_history {
            Some(id) if self.source_construction.checkpoint_restore_inherit_viewers => {
                baseline.for_history_viewers(id.clone())
            }
            Some(id)
                if !self
                    .source_construction
                    .checkpoint_restore_viewers
                    .is_empty() =>
            {
                baseline.for_history_custom_viewers(
                    id.clone(),
                    self.source_construction.checkpoint_restore_viewers.clone(),
                )
            }
            Some(id) => match &self.source_construction.checkpoint_restore_task_sha256 {
                Some(digest) => baseline.for_history_task_import(id.clone(), digest.clone()),
                None => baseline.for_history_import(id.clone()),
            },
            None => baseline,
        };
        Some(std::sync::Arc::new(StdioCheckpointRestorePort { baseline }))
    }
    fn checkpoint_delete_port(
        &self,
    ) -> Option<std::sync::Arc<dyn aw::headless::CheckpointDeletePort>> {
        if !self.checkpoint_delete_enabled {
            return None;
        }
        self.agent_state_port
            .as_ref()
            .map(|owner| owner.clone() as std::sync::Arc<dyn aw::headless::CheckpointDeletePort>)
    }
    fn agent_vault_port(&self) -> Option<std::sync::Arc<dyn aw::headless::AgentVaultPort>> {
        self.agent_vault_port
            .as_ref()
            .map(|port| port.clone() as std::sync::Arc<dyn aw::headless::AgentVaultPort>)
    }
    fn can_signing_broker(&self) -> bool {
        self.agent_vault_port
            .as_ref()
            .is_some_and(|port| port.broker().is_some())
    }
    fn signing_broker_sign(&self, grant_rev: u64, message: &[u8]) -> Result<[u8; 32]> {
        let port = self
            .agent_vault_port
            .as_ref()
            .ok_or(Error::Denied("signing broker unavailable"))?;
        let owner = self
            .actor_owner
            .as_ref()
            .ok_or(Error::Denied("signing broker requires the bound Actor"))?;
        let agent = self
            .agent
            .as_ref()
            .ok_or(Error::Denied("signing broker requires the original Agent"))?;
        owner.verify_rpc_state()?;
        owner.verify_rpc_agent(agent)?;
        port.broker()
            .ok_or(Error::Denied("signing broker not selected"))?
            .sign(grant_rev, message)
    }
    #[cfg(feature = "workspace")]
    fn can_sandbox_create(&self) -> bool {
        self.source_construction.sandbox_enabled() && self.actor_owner.is_some()
    }

    #[cfg(feature = "workspace")]
    fn sandbox_create(
        &self,
        request_id: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value> {
        let state = self.sandbox_owner.as_ref().ok_or(Error::Denied(
            "Sandbox construction requires the Project owner",
        ))?;
        self.source_construction
            .create_sandbox(state, request_id, params, || self.admit_source_mutation())
    }

    #[cfg(feature = "workspace")]
    fn can_reconcile_retention(&self, target: aw::headless::SourceRetention) -> bool {
        self.actor_owner.is_some() && self.source_retention.enabled(target)
    }

    #[cfg(feature = "workspace")]
    fn reconcile_retention(
        &self,
        target: aw::headless::SourceRetention,
        params: serde_json::Value,
    ) -> Result<serde_json::Value> {
        let state = self
            .sandbox_owner
            .as_ref()
            .ok_or(Error::Denied("Project owner unavailable"))?;
        let layout = &self
            .agent_create_owner
            .as_ref()
            .ok_or(Error::Denied("original host layout unavailable"))?
            .binding;
        self.source_retention
            .reconcile(target, state, layout, params, || {
                self.admit_source_mutation()
            })
    }

    #[cfg(feature = "workspace")]
    fn can_sandbox_sources_set(&self) -> bool {
        self.sandbox_source_approval.is_some() && self.actor_owner.is_some()
    }

    #[cfg(feature = "workspace")]
    fn sandbox_sources_set(
        &self,
        request_id: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value> {
        let state = self.sandbox_owner.as_ref().ok_or(Error::Denied(
            "source mutation requires the Project Sandbox owner",
        ))?;
        let approval = self
            .sandbox_source_approval
            .as_ref()
            .ok_or(Error::Denied("source mutation approval unavailable"))?;
        let result = approval.apply(state, request_id, params, || self.admit_source_mutation())?;
        bounded_source_metadata(sandbox_snapshot_value(&result, true))
    }

    fn sandbox_port(&self) -> Option<std::sync::Arc<dyn aw::headless::SandboxPort>> {
        self.sandbox_owner
            .as_ref()
            .map(|owner| owner.clone() as std::sync::Arc<dyn aw::headless::SandboxPort>)
    }
    fn agent_close_port(&self) -> Option<std::sync::Arc<dyn aw::headless::AgentClosePort>> {
        self.agent_close_owner.as_ref().map(|owner| {
            std::sync::Arc::new(StdioAgentClosePort {
                inner: owner.clone(),
            }) as std::sync::Arc<dyn aw::headless::AgentClosePort>
        })
    }
    fn actor_query(&mut self, operation: serde_json::Value) -> Result<serde_json::Value> {
        aw::actor_owner::ActorMetadata::query(&operation)?.apply(
            self.actor_owner
                .as_ref()
                .ok_or(Error::Denied("Actor owner not attached"))?,
        )
    }
    fn actor_op(&mut self, operation: serde_json::Value) -> Result<serde_json::Value> {
        aw::actor_owner::ActorMetadata::disposition(&operation)?.apply(
            self.actor_owner
                .as_ref()
                .ok_or(Error::Denied("Actor owner not attached"))?,
        )
    }
    fn actor_enqueue(&mut self, p: &serde_json::Value) -> Result<serde_json::Value> {
        use aw_store::QueueTarget;
        let object = p
            .as_object()
            .ok_or(Error::Protocol("Actor enqueue params must be object"))?;
        let req = object
            .get("request_id")
            .and_then(serde_json::Value::as_str)
            .ok_or(Error::Protocol("Actor enqueue needs durable request_id"))?;
        let seq = object
            .get("message_id")
            .and_then(serde_json::Value::as_u64)
            .ok_or(Error::Protocol(
                "Actor enqueue needs positive source sequence",
            ))?;
        let text = object
            .get("text")
            .and_then(serde_json::Value::as_str)
            .ok_or(Error::Protocol("Actor enqueue requires text"))?;
        let priority = object
            .get("priority")
            .map_or(Some(0), serde_json::Value::as_i64)
            .and_then(|n| i8::try_from(n).ok())
            .ok_or(Error::Protocol("Actor enqueue invalid priority"))?;
        let target = match object.get("target_turn") {
            None => QueueTarget::Auto,
            Some(v) => QueueTarget::Exact(
                v.as_u64()
                    .filter(|n| *n > 0)
                    .ok_or(Error::Protocol("Actor exact Turn invalid"))?,
            ),
        };
        let owner = self
            .actor_owner
            .as_ref()
            .ok_or(Error::Denied("Actor owner not attached"))?;
        let agent = self
            .agent
            .as_ref()
            .ok_or(Error::Denied("original Agent not selected"))?;
        let fact = owner.enqueue_bound_text(agent, req, seq, target, priority, text)?;
        Ok(aw::actor_owner::public_operation(
            aw::actor_owner::ActorOperationResult::Queue { fact },
        ))
    }
    fn actor_notice_read(&mut self, request_id: &str) -> Result<serde_json::Value> {
        let owner = self
            .actor_owner
            .as_ref()
            .ok_or(Error::Denied("Actor owner not attached"))?;
        let text = owner.notice_private(request_id)?;
        // Explicitly opted-in owning local stdio consumer; this payload is
        // intentionally returned as private data, never on Query/metadata.
        Ok(
            serde_json::json!({"kind":"notice_private","request_id":request_id,"text":text.as_str()}),
        )
    }
    fn actor_step(
        &mut self,
        cancel: aw::CancellationToken,
        emit: &mut (dyn FnMut(&AgentEvent) -> Result<()> + Send),
    ) -> Result<Option<aw::conversation::Turn>> {
        let owner = self
            .actor_owner
            .as_ref()
            .ok_or(Error::Denied("Actor owner not attached"))?;
        let agent = self
            .agent
            .as_mut()
            .ok_or(Error::Denied("original Agent not selected"))?;
        if owner.admit_next_queued(agent)?.is_none() {
            return Ok(None);
        }
        if self.runtime.is_none() {
            self.runtime = Some(runtime()?);
        }
        let tokio = self
            .runtime
            .as_ref()
            .ok_or(Error::Storage("Agent runtime unavailable"))?;
        let canonical = agent
            .execution_binding()
            .map(|binding| binding.canonical_ref().to_owned());
        let result = tokio.block_on(owner.run_once_with_cancel(agent, cancel, |event| emit(event)));
        if let Some(canonical) = canonical.as_deref() {
            let _ = tokio.block_on(self.tools.agent_jobs.deliver_source_events(canonical));
        }
        result
    }
    fn prompt(
        &mut self,
        text: String,
        cancel: aw::CancellationToken,
        emit: &mut (dyn FnMut(&AgentEvent) -> Result<()> + Send),
    ) -> Result<aw::conversation::Turn> {
        self.rpc_prompt(text, PromptSource::Input, cancel, emit)
    }
    fn state(&self) -> aw::headless::State {
        let state = self.agent.as_ref().map(Agent::history_state);
        let session = self
            .persistent
            .as_ref()
            .map(|s| s.handle.session_id().to_owned());
        #[cfg(feature = "jsonl")]
        let session = session.or_else(|| {
            self.jsonl_persistent
                .as_ref()
                .map(|s| s.session_id().to_owned())
        });
        aw::headless::State {
            profile: self.settings.profile_name.clone(),
            model: self.settings.profile.model.clone(),
            session,
            next_turn: state.as_ref().map_or(1, |s| s.next_turn_id),
            turn_count: state.as_ref().map_or(0, |s| s.turns.len()),
            needs_reconciliation: self.agent.as_ref().is_some_and(Agent::needs_reconciliation),
            tool_names: self.agent.as_ref().map_or_else(Vec::new, |a| {
                a.tool_specs().into_iter().map(|tool| tool.name).collect()
            }),
        }
    }
    fn turns(&self) -> &[aw::conversation::Turn] {
        self.agent.as_ref().map_or(&[], Agent::turns)
    }
    fn can_template(&self) -> bool {
        self.project.is_some()
    }
    fn template(&self, name: &str, input: &str, vars: &[String]) -> Result<String> {
        self.verify_project()?;
        self.project
            .as_ref()
            .ok_or(Error::Denied(
                "explicit named project template needs current source approval",
            ))?
            .template(name, input, vars)
    }
    fn prompt_prepared(
        &mut self,
        text: String,
        cancel: aw::CancellationToken,
        emit: &mut (dyn FnMut(&AgentEvent) -> Result<()> + Send),
    ) -> Result<aw::conversation::Turn> {
        self.rpc_prompt(text, PromptSource::Rendered, cancel, emit)
    }
    fn can_sessions(&self) -> bool {
        self.actor_owner.is_none()
            && self.store_backend == resources_cli::SessionStoreBackendArg::Jsonl
            && self.state_dir.is_some()
            && self.settings.profile.model.is_some()
    }
    fn new_session(&mut self) -> Result<String> {
        if !<Self as aw::headless::Driver>::can_sessions(self) {
            return Err(Error::Denied(
                "new Session requires configured local JSONL Agent",
            ));
        }
        if self.agent.as_ref().is_some_and(Agent::needs_reconciliation) {
            return Err(Error::Denied(
                "inspect unresolved effects before creating a new Session",
            ));
        }
        #[cfg(feature = "jsonl")]
        {
            if let Some(current) = &self.jsonl_persistent {
                let next = current.new_session("New Agent")?;
                let id = next.session_id().to_owned();
                self.replace_jsonl(next)?;
                return Ok(id);
            }
            self.ensure(false, "RPC new Session")?;
            Ok(self.jsonl_stored()?.session_id().to_owned())
        }
        #[cfg(not(feature = "jsonl"))]
        {
            Err(Error::Denied("no JSONL backend"))
        }
    }
    fn open_session(&mut self, id: &str) -> Result<()> {
        if !<Self as aw::headless::Driver>::can_sessions(self) {
            return Err(Error::Denied(
                "Session switch requires a configured local JSONL Agent",
            ));
        }
        if self.agent.as_ref().is_some_and(Agent::needs_reconciliation) {
            return Err(Error::Denied(
                "inspect unresolved effects before Session switch",
            ));
        }
        self.resume_session(id, "main")?;
        self.ensure(false, "RPC selected Session")
    }
    fn can_compact(&self) -> bool {
        if self.actor_owner.is_some() {
            return false;
        }
        #[cfg(feature = "jsonl")]
        {
            self.jsonl_persistent.is_some() && self.agent.is_some()
        }
        #[cfg(not(feature = "jsonl"))]
        {
            false
        }
    }
    fn compact(&mut self) -> Result<u64> {
        #[cfg(feature = "jsonl")]
        {
            if self.store_backend != resources_cli::SessionStoreBackendArg::Jsonl {
                return Err(Error::Denied(
                    "headless compact needs JSONL; SQLite uses ContextFlow",
                ));
            }
            self.compact_jsonl()
        }
        #[cfg(not(feature = "jsonl"))]
        {
            Err(Error::Denied("JSONL compaction unavailable in this build"))
        }
    }
    fn set_model(&mut self, model: &str) -> Result<()> {
        if self.actor_owner.is_some() {
            return Err(Error::Denied("Actor owner is bound to a fixed provider"));
        }
        // The original Host::ensure creates a durable Session when state_dir
        // is present, even when has_persistence() is false right now. Only
        // true --no-state RPC is permitted to change profile/model choices.
        if self.state_dir.is_some() || self.has_persistence() {
            return Err(Error::Denied(
                "RPC cannot rebind a durable Session to a different model",
            ));
        }
        config::validate_model(model)?;
        if !self.settings.profile.effective_models().contains(model) {
            return Err(Error::Denied(
                "new RPC model is not in the selected profile allowlist",
            ));
        }
        self.settings.profile.resolve_model(model)?;
        self.ensure(false, "RPC model selection")?;
        self.agent
            .as_mut()
            .ok_or(Error::Denied("no configured Agent"))?
            .set_model(model)?;
        self.record_model_selection(model.into());
        Ok(())
    }
    fn set_effort(&mut self, effort: &str) -> Result<()> {
        if self.actor_owner.is_some() {
            return Err(Error::Denied(
                "Actor owner is bound to its existing model settings",
            ));
        }
        if self.state_dir.is_some() || self.has_persistence() {
            return Err(Error::Denied(
                "RPC reasoning change on a durable Session is unavailable",
            ));
        }
        let parsed = config::ReasoningEffort::parse(effort)
            .ok_or(Error::Config("unsupported reasoning effort".into()))?;
        self.set_reasoning_effort(parsed)
    }
}

fn output_event(event: &AgentEvent) -> Result<()> {
    match event {
        AgentEvent::Delta { text, .. } => terminal::delta(text)?,
        AgentEvent::ToolStarted { record, .. } => terminal::tool_started(record)?,
        AgentEvent::ToolFinished { record, .. } => terminal::tool_finished(record)?,
        _ => {}
    }
    Ok(())
}
fn report(turn: &aw::conversation::Turn) -> u8 {
    if let Some(e) = &turn.error {
        eprintln!("aw: {}", terminal::safe_text(e));
    }
    match turn.outcome {
        Outcome::Completed => 0,
        Outcome::Cancelled => 130,
        Outcome::Incomplete => 3,
        Outcome::Failed => 1,
    }
}
fn remember_interactive_input(history: &mut Vec<String>, line: &str) {
    // Never keep a second, recallable copy of a managed Input.
    if matches!(
        line.split_whitespace().next(),
        Some("/queue" | "/pending" | "/steer" | "/interrupt")
    ) || history.last().is_some_and(|last| last == line)
    {
        return;
    }
    if history.len() >= 128 {
        history.remove(0);
    }
    history.push(line.to_owned());
}

#[test]
fn interactive_recall_omits_input_management_but_keeps_literal_prompts() {
    let mut history = Vec::new();
    for line in [
        "//pending hold",
        "/queue key original",
        "/pending edit id 1 new",
        "/pending drop id 2",
    ] {
        remember_interactive_input(&mut history, line);
    }
    assert_eq!(history, ["//pending hold"]);
}

#[cfg(feature = "oidc")]
fn ensure_chatgpt_host_id(
    config_path: Option<&Path>,
    file_config: &mut config::FileConfig,
) -> Result<String> {
    let generated = aw::oidc_flow::new_chatgpt_host_id()?;
    let (_committed, host_id) = config::mutate(config_path, |cfg| {
        if let Some(host_id) = cfg.chatgpt_host_id.clone() {
            config::validate_oauth_host_id(&host_id)?;
            Ok(host_id)
        } else {
            cfg.chatgpt_host_id = Some(generated.clone());
            Ok(generated.clone())
        }
    })?;
    // This long-lived host owns only its local host-ID change here. Do not
    // import unrelated external config fields into the async writer's local
    // delta baseline, or a later UI save could accidentally claim them.
    file_config.chatgpt_host_id = Some(host_id.clone());
    Ok(host_id)
}

#[cfg(feature = "oidc")]
fn chatgpt_plan_profile_update(
    store: SessionStore,
    actor: &aw::PrincipalId,
    file_config: &config::FileConfig,
    host_id: String,
    profile_name: String,
) -> Result<Option<config::ProfileUpdate>> {
    let mut screen = tui::sign_in::Screen::enter(&file_config.ui)?;
    let referenced = file_config
        .profiles
        .values()
        .filter_map(|profile| profile.oauth_connector.clone())
        .collect::<std::collections::BTreeSet<_>>();
    let _ = runtime()?.block_on(aw::oidc_flow::chatgpt_plan_cleanup_unreferenced(
        &store,
        actor,
        &referenced,
    ))?;
    let connector_id = aw::oidc_flow::new_chatgpt_connector_id()?;
    let (send, link) = tokio::sync::oneshot::channel();
    let authorize = aw::oidc_flow::chatgpt_plan_authorize(
        &store,
        actor,
        &connector_id,
        &host_id,
        SocketAddr::from(([127, 0, 0, 1], 0)),
        Duration::from_secs(300),
        move |url| {
            let _ = send.send(zeroize::Zeroizing::new(url.to_owned()));
        },
    );
    if !runtime()?.block_on(screen.wait(authorize, link))? {
        return Ok(None);
    }
    let models = screen.loading_models().and_then(|()| {
        runtime()?.block_on(aw::oidc_flow::chatgpt_plan_models(
            &store,
            actor,
            &connector_id,
        ))
    });
    drop(screen);
    let models = match models {
        Ok(models) => models,
        Err(error) => {
            let remote = runtime()?.block_on(aw::oidc_flow::chatgpt_plan_disconnect(
                &store,
                actor,
                &connector_id,
            ))?;
            if !remote {
                eprintln!(
                    "ChatGPT setup failed; local credentials were cleared, but remote OAuth revocation was not confirmed."
                );
            }
            return Err(error);
        }
    };
    let selected = tui::onboarding::choose_chatgpt_model(&models, file_config.ui.theme)?;
    let Some(model) = selected else {
        let remote = runtime()?
            .block_on(aw::oidc_flow::chatgpt_plan_disconnect(
                &store,
                actor,
                &connector_id,
            ))
            .unwrap_or(false);
        if !remote {
            eprintln!(
                "ChatGPT setup cancelled; local credentials were cleared, but remote OAuth revocation was not confirmed."
            );
        }
        return Ok(None);
    };
    Ok(Some(config::ProfileUpdate {
        dialect: Some(config::Dialect::EncryptedResponses),
        name: profile_name,
        kind: config::ProviderKind::OpenaiResponses,
        base_url: "https://api.openai.com/v1".into(),
        default_model: Some(model),
        models: models.into_iter().map(|model| model.slug).collect(),
        api_key_env: None,
        api_key_id: None,
        oauth_connector: Some(connector_id),
        oauth_host_id: Some(host_id),
        allow_insecure_http: false,
        token_field: config::TokenField::MaxTokens,
        include_usage: true,
        make_default: true,
    }))
}

#[cfg(feature = "workspace")]
fn run_workspace_with_provider_setup(
    mut host: Host,
    profiles: &mut BTreeMap<String, Profile>,
    mut initial: Option<String>,
    mut draft: String,
    mut view: tui::commands::WorkspaceView,
) -> Result<workspace::Returned> {
    loop {
        let returned = workspace::run(host, initial.take(), draft, std::mem::take(&mut view))?;
        if returned.quit || !returned.configure_provider {
            return Ok(returned);
        }
        host = returned.host;
        draft = returned.draft;
        tui::connections::run(&mut host, profiles)?;
    }
}

enum AgentStart {
    Line(String),
    RecoverDue(RecoveryCheck),
    Retry(u64),
}

fn interactive(
    mut host: Host,
    mut profiles: BTreeMap<String, Profile>,
    initial: Option<AgentStart>,
    mut draft: String,
    mut screen: tui::terminal_session::AppScreen,
) -> Result<u8> {
    // Input recall belongs to this exact authorized Session, including
    // after a Workspace handoff. Never persist a second plaintext history.
    let mut prompt_filter = tui::prompts::Prompts::All;
    let recall = |host: &Host, filter: &tui::prompts::Prompts| {
        let mut prompts = filter.recall(host.agent.as_ref());
        prompts.iter_mut().for_each(terminal::escape_prompt);
        prompts
    };
    let mut history = Vec::new();
    let mut history_target = None;
    let mut next = initial;
    let mut retry_wake = None;
    let mut preserved_editor: Option<aw_editor::Editor> = None;
    let mut presenter = None;
    let mut feedback = tui::feedback::Feedback::default();
    feedback.set_fullscreen(host.ui.tui_mode == config::TuiMode::Fullscreen);
    if host.tools.mode == aw::ToolMode::Trusted {
        feedback.line(format_args!("Trusted shell · commands have your OS permissions. This is not a sandbox."));
    }
    loop {
        sync_agent_presenter(&mut presenter, &mut screen, &mut feedback, &host.ui)?;
        let mut palette_command = false;
        let interactive = next.is_none();
        let line = match next.take() {
            Some(AgentStart::Line(s)) => s,
            Some(AgentStart::RecoverDue(mode)) => {
                let check = host.terminal_input(|host| host.startup_retry_check(mode))?;
                if let Some((turn, at)) = check {
                    if mode == RecoveryCheck::Now {
                        next = Some(AgentStart::Retry(turn));
                    } else {
                        // Even if already due, let buffered input disarm the wake first.
                        let deadline = std::time::UNIX_EPOCH
                            .checked_add(std::time::Duration::from_micros(at.max(0) as u64))
                            .ok_or(Error::Limit("retry deadline out of range"))?;
                        retry_wake = Some((turn, deadline));
                        presenter.as_mut().ok_or(Error::Storage("Agent presenter missing"))?
                            .set_notice(format!(
                                "Waiting for retry of Turn {turn} · {} · any input cancels this wake",
                                Host::relative_deadline(at),
                            ));
                    }
                }
                continue;
            }
            Some(AgentStart::Retry(turn)) => {
                // Never command input, recall or a fallback draft. Recheck this Turn only.
                let (prompt, source) = host.terminal_input(|host| host.prepare_startup_retry(turn))?;
                let editor = stream(&mut host, &profiles, &mut presenter, prompt, source)?;
                draft = editor.text().to_owned();
                preserved_editor = Some(editor);
                continue;
            }
            None => {
                let cwd = host.context.working_directory.display().to_string();
                let profile = host.settings.profile_name.clone();
                let model = host
                    .settings
                    .profile
                    .model
                    .clone()
                    .unwrap_or_else(|| "model not set".into());
                // A saved target can be selected before its Agent is loaded.
                let target = (host.current_agent_label()?, host.agent.is_some());
                if history_target.as_ref() != Some(&target) {
                    history = recall(&host, &tui::prompts::Prompts::All);
                    history_target = Some(target.clone());
                }
                let (session, branch) = target.0
                    .unwrap_or_else(|| ("memory".to_owned(), "main".to_owned()));
                let tools = host.tools.mode.to_string();
                let state = if host
                    .agent
                    .as_ref()
                    .is_some_and(|agent| agent.needs_reconciliation())
                {
                    "inspect"
                } else {
                    "ready"
                };
                let current_ui = host.ui.clone();
                let turns = host
                    .agent
                    .as_ref()
                    .map(|agent| agent.turns().to_vec())
                    .unwrap_or_default();
                let context = tui::inline::ComposerContext {
                    choices: host.prompt_choices(&profiles),
                    resources: host.loaded_resource_summary(),
                    cwd: &cwd,
                    profile: &profile,
                    provider: host.settings.profile.kind.label(),
                    effort: host
                        .settings
                        .profile
                        .selected_reasoning_effort()
                        .map_or("", |effort| effort.label()),
                    model: &model,
                    agent: &branch,
                    branch: &branch,
                    tools: &tools,
                    session: &session,
                    state,
                    session_tps: host.session_performance.average_output_tps(),
                };
                let filtered = (prompt_filter != tui::prompts::Prompts::All)
                    .then(|| recall(&host, &prompt_filter));
                let wake = retry_wake.take();
                let Some(outcome) = presenter
                    .as_mut()
                    .ok_or(Error::Storage("Agent presenter missing"))?
                    .read_prompt_until(
                        tui::inline::prompt_editor(
                            std::mem::take(&mut draft),
                            preserved_editor.take(),
                        )?,
                        filtered.as_deref().unwrap_or(&history),
                        context,
                        &turns,
                        current_ui.clone(),
                        wake.map(|(_, at)| at),
                    )? else {
                        let (turn, _) = wake.ok_or(Error::Protocol("unarmed retry wake"))?;
                        next = Some(AgentStart::Retry(turn));
                        continue;
                    };
                match outcome {
                    tui::inline::ReadOutcome::Quit { ui } => {
                        if ui != current_ui {
                            host.apply_ui(ui)?;
                        }
                        break;
                    }
                    tui::inline::ReadOutcome::PaletteCommand {
                        command,
                        draft: original,
                        ui,
                    } => {
                        if ui != current_ui {
                            host.apply_ui(ui)?;
                        }
                        draft = original.text().to_owned();
                        preserved_editor = Some(original);
                        palette_command = true;
                        command
                    }
                    tui::inline::ReadOutcome::Submit { text, ui } => {
                        if ui != current_ui {
                            host.apply_ui(ui)?;
                        }
                        text
                    }
                    tui::inline::ReadOutcome::UiChanged {
                        draft: next_draft,
                        ui,
                    } => {
                        host.apply_ui(ui)?;
                        draft = next_draft.text().to_owned();
                        preserved_editor = Some(next_draft);
                        continue;
                    }
                }
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let escaped = match terminal::escaped_prompt(&line) {
            Ok(escaped) => escaped,
            Err(message) => {
                presenter = None;
                feedback.line(format_args!("aw: {message}"));
                if !palette_command {
                    draft = line;
                }
                continue;
            }
        };
        if line.trim() == "/connections" {
            presenter = None;
            if host.ui.tui_mode == config::TuiMode::Compat {
                feedback.line(format_args!(
                    "Use /profile or /tui fullscreen for connection settings."
                ));
            } else if tui::connections::run(&mut host, &mut profiles)? {
                history.clear();
            }
            continue;
        }
        remember_interactive_input(&mut history, &line);
        // JSONL keeps its own /sessions file listing, not the SQLite library.
        if let Some(request) = tui::commands::tui_request(&line).filter(|_| {
            line.trim() != "/sessions"
                || host.store_backend == resources_cli::SessionStoreBackendArg::Sqlite
        }) {
            presenter = None;
            let target = match request {
                Ok(tui::commands::TuiRequest::Switch(target)) => target,
                Ok(tui::commands::TuiRequest::Show) => {
                    feedback.show_tui_mode(host.ui.tui_mode);
                    continue;
                }
                Err(usage) => {
                    feedback.line(format_args!("aw: {usage}"));
                    if !palette_command {
                        draft = line;
                    }
                    continue;
                }
            };
            if let Some(mode) = target.agent_mode() {
                let mut ui = host.ui.clone();
                ui.tui_mode = mode;
                host.apply_ui(ui)?;
                continue;
            }
            #[cfg(feature = "workspace")]
            {
                screen.fullscreen(true)?;
                let returned = run_workspace_with_provider_setup(
                    host,
                    &mut profiles,
                    None,
                    std::mem::take(&mut draft),
                    match target {
                        tui::commands::TuiTarget::Workspace(view) => view,
                        _ => unreachable!("Agent presentations handled above"),
                    },
                )?;
                host = returned.host;
                history_target = None;
                draft = returned.draft;
                if returned.quit {
                    break;
                }
                continue;
            }
            #[cfg(not(feature = "workspace"))]
            {
                feedback.line(format_args!("Workspace support disabled in this build."));
                continue;
            }
        }
        if line.starts_with('/') && escaped.is_none() {
            // Pickers and diagnostics borrow the same alternate buffer.
            presenter = None;
            match host.command_with(&line, &mut feedback) {
                Ok(true) => continue,
                Ok(false) => {}
                Err(e) => {
                    let hint = if line.split_whitespace().next() == Some("/pending") { " · check /pending before retrying" } else { "" };
                    feedback.line(format_args!("aw: {}{hint}", terminal::safe_text(&e.to_string())));
                    if !palette_command {
                        draft = line.clone();
                    }
                    continue;
                }
            }
        }
        let input = match escaped.as_deref() {
            Some(prompt) => Input::Prompt(prompt),
            None => terminal::parse_input(&line),
        };
        if matches!(input, Input::History | Input::Prompts(_) | Input::Retry)
            && host.agent.is_none() && host.has_persistence()
        {
            if let Err(e) = host.ensure(false, "Resumed session") {
                feedback.line(format_args!("aw: {e}"));
                continue;
            }
        }
        let (prompt, source) = match input {
            Input::Help => {
                feedback.help(&host.ui, &tui::commands::slash_help(false))?;
                feedback.line(format_args!("{HELP_FOOTER}"));
                continue;
            }
            Input::Quit => break,
            Input::New => {
                let result = match host.store_backend {
                    resources_cli::SessionStoreBackendArg::Sqlite => {
                        if let Some(p) = &host.persistent {
                            p.new_session("New agent").and_then(|new| host.replace(new))
                        } else {
                            host.reset_memory_session()
                        }
                    }
                    resources_cli::SessionStoreBackendArg::Jsonl => {
                        #[cfg(feature = "jsonl")]
                        {
                            if let Some(p) = host.jsonl_persistent.clone() {
                                p.new_session("New agent")
                                    .and_then(|new| host.replace_jsonl(new))
                            } else {
                                host.reset_memory_session()
                            }
                        }
                        #[cfg(not(feature = "jsonl"))]
                        {
                            Err(Error::Config(
                                "this build does not include the jsonl session backend".into(),
                            ))
                        }
                    }
                };
                if let Err(e) = result {
                    feedback.line(format_args!("aw: {e}"));
                    continue;
                }
                history.clear();
                host.last_performance = None;
                host.session_performance.clear();
                host.describe(&mut feedback)?;
                continue;
            }
            Input::Title(_) => {
                feedback.line(format_args!("Use /title TITLE to name the current durable Agent."));
                continue;
            }
            Input::Queue(args) => {
                let source = if interactive { PromptSource::Interactive } else { PromptSource::Input };
                let attribution = source.attribution();
                if let Err(error) = host.terminal_input(|host| host.queue_prompt(args, attribution, &mut feedback)) {
                    feedback.line(format_args!("aw: {} · check /pending before resubmitting", terminal::safe_text(&error.to_string())));
                    if !palette_command { draft = line; }
                }
                continue;
            }
            Input::PullPending(args) => {
                if !interactive || !draft.is_empty() {
                    feedback.line(format_args!("Pull needs an empty interactive composer · Queue unchanged."));
                    continue;
                }
                match host.terminal_input(|host| host.pull_pending_prompt(args, &mut feedback)) {
                    Ok(mut text) => {
                        terminal::escape_prompt(&mut text);
                        draft = text;
                        preserved_editor = None;
                    }
                    Err(error) => {
                        feedback.line(format_args!("aw: {} · check /pending before retrying", terminal::safe_text(&error.to_string())));
                        if !palette_command { draft = line; }
                    }
                }
                continue;
            }
            Input::RunPending(args) => match host.terminal_input(|host| host.prepare_pending_prompt(args)) {
                Ok(prepared) => prepared,
                Err(error) => {
                    feedback.line(format_args!("aw: {} · check /pending before retrying", terminal::safe_text(&error.to_string())));
                    if !palette_command { draft = line; }
                    continue;
                }
            },
            Input::Prompts(args) => {
                tui::prompts::choose(&mut prompt_filter, host.agent.as_ref(), args, &mut feedback);
                continue;
            }
            Input::History => {
                if let Some(a) = &host.agent {
                    for t in a.turns() {
                        feedback.line(format_args!(
                            "\n#{} {:?} · {} / {}\nYou: {}\naw: {}",
                            t.id,
                            t.outcome,
                            terminal::safe_text(&t.profile),
                            terminal::safe_text(&t.model),
                            terminal::safe_text(&t.prompt),
                            terminal::safe_text(&t.answer)
                        ));
                    }
                }
                continue;
            }
            Input::Models(input) => {
                if let Err(error) = model_cli::session_models(&host.settings, input, &mut feedback) {
                    feedback.line(format_args!("aw: {}", terminal::safe_text(&error.to_string())));
                }
                continue;
            }
            Input::ModelPolicy(input) => {
                if let Err(error) = host.model_policy_command(input, &mut feedback) {
                    feedback.line(format_args!("aw: {}", terminal::safe_text(&error.to_string())));
                }
                continue;
            }
            Input::Compaction(method) => {
                let command = compaction_cli::Command::Interactive(method, &mut feedback);
                if let Err(error) = host.ensure(false, "Session compaction")
                    .and_then(|_| host.configure_compaction(command)) {
                    feedback.line(format_args!("aw: {}", terminal::safe_text(&error.to_string())));
                }
                continue;
            }
            Input::Model(None) => {
                feedback.line(format_args!(
                    "next model: {}",
                    terminal::safe_text(
                        host.settings.profile.model.as_deref().unwrap_or("not set")
                    )
                ));
                continue;
            }
            Input::Model(Some(model)) => {
                if let Err(e) = host.select_runtime_model(model) {
                    feedback.line(format_args!("aw: {e}"));
                    if !palette_command {
                        draft = line.clone();
                    }
                }
                continue;
            }
            Input::Profile(None) => {
                for name in profiles.keys() {
                    feedback.line(format_args!("{}", terminal::safe_text(name)));
                }
                continue;
            }
            Input::Profile(Some(name)) => {
                match host.select_connection(name, &profiles) {
                    Ok(()) => {
                        history.clear();
                        feedback.line(format_args!(
                            "Started a fresh context for the new provider/profile."
                        ));
                    }
                    Err(error) => {
                        feedback.line(format_args!("aw: {}", terminal::safe_text(&error.to_string())));
                        if !palette_command {
                            draft = line;
                        }
                    }
                }
                continue;
            }
            Input::Retry => {
                let original = host.last_prompt_source();
                match host.prepare_durable_retry() {
                    Ok(Some(op)) => {
                        let attempt = op.attempts + 1;
                        feedback.line(format_args!("Explicit durable retry from the original pinned head: prior provider usage may be unknown; this creates attempt {attempt}."));
                        (op.prompt, PromptSource::DurableRetry(op.id, original))
                    }
                    Ok(None) => match host.agent.as_ref().and_then(Agent::retryable_prompt) {
                        Some(s) => {
                            if host.persistent.is_some() {
                                feedback.line(format_args!("Explicit retry: a new provider request may be billed."));
                            }
                            (s.to_owned(), PromptSource::Repeat(original))
                        }
                        None => {
                            feedback.line(format_args!("No safely retryable failed attempt."));
                            continue;
                        }
                    },
                    Err(e) => {
                        feedback.line(format_args!("aw: {e}"));
                        continue;
                    }
                }
            }
            Input::Unknown => {
                feedback.line(format_args!(
                    "Unknown command; type / to search commands, or // to send a leading slash."
                ));
                if !palette_command {
                    draft = line.clone();
                }
                continue;
            }
            Input::Prompt(p) => (p.to_owned(), if interactive { PromptSource::Interactive } else { PromptSource::Input }),
        };
        // /retry resolves to a real prompt after a command temporarily released its view.
        if presenter.is_none() {
            sync_agent_presenter(&mut presenter, &mut screen, &mut feedback, &host.ui)?;
        }
        if prompt.len() > config::MAX_PROMPT_BYTES {
            host.shell_return.not_sent();
            let message = "prompt exceeds 128 KiB; no request sent";
            if let Some(owned) = presenter.as_mut() {
                owned.set_notice(message);
            } else {
                feedback.line(format_args!("{message}"));
            }
            if !palette_command {
                draft = line.clone();
            }
            continue;
        }
        if host.settings.profile.model.is_none() {
            host.shell_return.not_sent();
            if host.ui.tui_mode == config::TuiMode::Compat {
                if let Some(view) = presenter.as_mut() {
                    view.set_notice("aw: no model selected · use /model MODEL or /profile PROFILE. Not sent.");
                }
                continue;
            }
            if !palette_command {
                draft = line.clone();
            }
            presenter = None;
            if host.configure_missing_model(&mut profiles)? {
                history.clear();
            }
            continue;
        }
        if let Err(e) = host.ensure(false, &prompt) {
            host.shell_return.not_sent();
            let message = format!("aw: {}", terminal::safe_text(&e.to_string()));
            if let Some(owned) = presenter.as_mut() {
                owned.set_notice(message);
            } else {
                feedback.line(format_args!("{message}"));
            }
            if !palette_command {
                draft = line.clone();
            }
            continue;
        }
        let editor = stream(&mut host, &profiles, &mut presenter, prompt, source)?;
        draft = editor.text().to_owned();
        preserved_editor = Some(editor);
    }

    fn stream(
        host: &mut Host,
        profiles: &BTreeMap<String, Profile>,
        presenter: &mut Option<tui::inline::AgentPresenter>,
        prompt: String,
        source: PromptSource,
    ) -> Result<aw_editor::Editor> {
        let cwd = host.context.working_directory.display().to_string();
        let profile = host.settings.profile_name.clone();
        let model = host
            .settings
            .profile
            .model
            .clone()
            .unwrap_or_else(|| "model not set".into());
        let (session, branch) = host
            .current_agent_label()?
            .unwrap_or_else(|| ("memory".to_owned(), "main".to_owned()));
        let tools = host.tools.mode.to_string();
        let current_ui = host.ui.clone();
        let prior_turns = host
            .agent
            .as_ref()
            .map(|agent| agent.turns().to_vec())
            .unwrap_or_default();
        let prompt_for_ui = prompt.clone();
        let context = tui::inline::ComposerContext {
            choices: host.live_choices(profiles),
            resources: host.loaded_resource_summary(),
            cwd: &cwd,
            profile: &profile,
            provider: host.settings.profile.kind.label(),
            effort: host
                .settings
                .profile
                .selected_reasoning_effort()
                .map_or("", |effort| effort.label()),
            model: &model,
            agent: &branch,
            branch: &branch,
            tools: &tools,
            session: &session,
            state: "running",
            session_tps: host.session_performance.average_output_tps(),
        };
        let stream = presenter
            .as_mut()
            .ok_or(Error::Storage("Agent presenter missing"))?
            .stream_turn(
                host.live_publisher(),
                context,
                &prior_turns,
                &prompt_for_ui,
                current_ui.clone(),
                |events, cancel| {
                    host.prompt_with(prompt, source, cancel, |event| {
                        let _ = events.send(event.clone());
                        Ok(())
                    })
                },
            )?;
        host.remember_turn(&stream.turn, current_ui.tui_mode);
        if stream.ui != current_ui {
            host.apply_ui(stream.ui)?;
        }
        if let Err(e) = stream.turn {
            presenter
                .as_mut()
                .ok_or(Error::Storage("Agent presenter missing"))?
                .set_notice(format!("aw: {}", terminal::safe_text(&e.to_string())));
        }
        Ok(stream.draft)
    }
    drop(presenter);
    host.finish_tui(screen)
}
fn main() -> ExitCode {
    #[cfg(feature = "web")]
    {
        let mut args = std::env::args_os().skip(1);
        let sandboxed = match (args.next(), args.next()) {
            (Some(arg), None) if arg == "__aw-session-worker-v1" => Some(false),
            (Some(arg), None) if arg == "__aw-session-worker-v1-sandboxed" => Some(true),
            _ => None,
        };
        if let Some(sandboxed) = sandboxed {
            return match aw::session_process::run_worker_with(
                sandboxed,
                &aw_mcp::WithMcpTools(aw_tools_adapter::resident::NativeImage),
            ) {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            };
        }
    }
    tui::terminal_session::install_emergency_restore_hooks();
    match run() {
        Ok(n) => ExitCode::from(n),
        Err(Error::Io(e)) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("aw: {}", terminal::safe_text(&e.to_string()));
            ExitCode::from(2)
        }
    }
}

/// Move the disposable writer to an inert peer. Return the original
/// node and the new epoch for fixtures that transfer it back.
#[cfg(test)]
fn transfer_fixture_writer(
    store: &aw_store::SessionStore,
    actor: &aw::PrincipalId,
    workspace: &str,
) -> (String, u64) {
    use sha2::{Digest, Sha256};
    let node = format!("node_{:x}", Sha256::digest([0x44; 32]));
    store
        .trust_awnet_peer(&node, &"44".repeat(32), "fixture")
        .unwrap();
    store
        .register_remote_machine(actor, None, &node, None)
        .unwrap();
    let writer = store.workspace_writer(actor, None, workspace).unwrap();
    let moved = store
        .failover_workspace_writer(
            actor,
            None,
            workspace,
            writer.writer_epoch,
            &node,
            "fixture transfer",
        )
        .unwrap();
    (writer.writer_node_id, moved.writer_epoch)
}

#[cfg(test)]
mod phase54_cli_tests {
    use super::*;
    use aw_store_api::SessionBackend;

    fn parse(args: &[&str]) -> Cli {
        let owned = args
            .iter()
            .map(|value| (*value).to_owned())
            .collect::<Vec<_>>();
        std::thread::Builder::new()
            .name("phase54-cli-parse".into())
            .stack_size(16 * 1024 * 1024)
            .spawn(move || Cli::try_parse_from(owned).unwrap())
            .unwrap()
            .join()
            .unwrap()
    }

    struct SelectionRoot(PathBuf);
    impl Drop for SelectionRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn quarantine_inspection_does_not_initialize_either_directory() {
        let archive = SelectionRoot(crate::test_support::temp_dir("archive"));
        let restored = SelectionRoot(crate::test_support::temp_dir("restored"));
        let cli = cli_taxonomy::parse::<Cli>([
            "aw".into(),
            "quarantine-inspect".into(),
            "--state-archive".into(),
            archive.0.as_os_str().to_owned(),
            "--state-restored".into(),
            restored.0.as_os_str().to_owned(),
        ]);
        assert!(run_top_command(cli.command.unwrap()).is_err());
        for path in [&archive.0, &restored.0] {
            assert!(std::fs::read_dir(path).unwrap().next().is_none());
        }
    }

    fn model_selection_host(
        root: &Path,
        mode: aw::ToolMode,
        selected: &[&str],
        subagents: bool,
    ) -> Host {
        let mut profile = config::builtins().remove("llama").unwrap();
        profile.model = Some("fixture".into());
        profile.base_url = "http://127.0.0.1:1/v1".into();
        let settings = Settings {
            profile_name: "fixture".into(),
            profile,
            system_prompt: "fixture".into(),
            request_timeout: Duration::from_secs(2),
            idle_timeout: Duration::from_secs(2),
            max_output_bytes: config::MAX_OUTPUT_BYTES,
        };
        let context = ExecutionContext::capture(root).unwrap();
        let mut tools = aw::LocalToolOptions::new(root, mode);
        tools.selected_tools = selected.iter().map(|s| (*s).to_owned()).collect();
        Host::new(
            settings,
            Default::default(),
            Default::default(),
            Default::default(),
            None,
            context,
            tools,
            subagents,
            aw::ToolMode::Off,
            1,
            1,
            1,
            1,
            60,
            None,
            None,
            Some(root.join("state")),
            resources_cli::SessionStoreBackendArg::Sqlite,
            None,
            #[cfg(feature = "jsonl")]
            None,
            #[cfg(feature = "jsonl")]
            None,
            None,
            None,
            None,
            None,
        )
    }

    #[test]
    fn runtime_model_change_cannot_replace_a_same_named_server_account() -> Result<()> {
        let temp = SelectionRoot(crate::test_support::temp_dir("model-account-collision"));
        let mut host = model_selection_host(&temp.0, aw::ToolMode::Off, &[], false);
        let actor = sessions::actor(&host.context, false)?;
        let store = host.sqlite_store()?;
        host.settings.profile.models.push("shared".into());
        let profile = &host.settings.profile;
        let server = store.create_server_provider_account(
            &actor,
            &aw_store::MemorySecretStore::default(),
            &host.settings.profile_name,
            profile.kind.account_kind(),
            &profile.base_url,
            "team",
            "local",
            profile.effective_models(),
            b"fixture-only",
        )?;
        // The personal profile permits /model local-only; the server grant does not.
        host.settings.profile.models.push("local-only".into());
        host.account_selector = Some(server.id.clone());
        host.ensure(false, "shared account")?;
        let prior = host.current_provider_selection()?;
        let identity = prior.identity();
        assert_eq!(identity.account_owner, aw::AccountOwner::Server(server.account_owner));
        assert_eq!(identity.payer, aw::BillingOwner::Shared(server.payer));
        assert_eq!(identity.credential_version, server.secret_version);
        assert_eq!(identity.model, "fixture");

        host.settings.profile.resolve_model("local-only")?;
        assert!(matches!(
            host.select_runtime_model("local-only"),
            Err(Error::Denied(_))
        ));
        prior.revalidate()?;
        assert_eq!(host.account_selector.as_deref(), Some(server.id.as_str()));
        assert!(prior.same_selection(&host.current_provider_selection()?));
        let agent = host.agent.as_ref().unwrap();
        assert!(matches!(
            agent.provider_accounts().select(agent.actor(), &server.id, "local-only"),
            Err(Error::Denied(_))
        ));

        host.select_runtime_model("shared")?;
        let shared = host.current_provider_selection()?;
        assert_eq!(shared.identity().model, "shared");
        shared.validate_model_change_from(&prior)?;
        Ok(())
    }

    #[test]
    fn sqlite_pending_compaction_clears_only_on_successful_session_switch() -> Result<()> {
        let temp = SelectionRoot(crate::test_support::temp_dir("sqlite-pending-compaction"));
        let mut host = model_selection_host(&temp.0, aw::ToolMode::Off, &[], false);
        let first = PersistentSession::create(
            host.sqlite_store()?,
            sessions::actor(&host.context, false)?,
            sessions::binding(&host.settings, &host.context, &host.tools)?,
            "original",
        )?;
        let original = first.handle.session_id().to_owned();
        host.initial_compaction = Some("recent".into());
        host.replace(first)?;
        assert_eq!(host.initial_compaction.as_deref(), Some("recent"));

        host.ensure(false, "original")?;
        host.replace(host.stored()?.checkpoint("same binding")?)?;
        assert_eq!(host.initial_compaction.as_deref(), Some("recent"));

        let next = host.stored()?.new_session("next")?;
        assert_eq!(host.sqlite_model_scope(&next)?, host.file_config.model_scope);
        assert!(host.settings.profile.session_policy().is_none());
        // Force the replacement Agent to fail local configuration.
        host.pre_dispatch_retries = Some(3);
        assert!(matches!(host.replace(next.clone()), Err(Error::Config(_))));
        assert_eq!(host.stored()?.handle.session_id(), original);
        assert_eq!(host.initial_compaction.as_deref(), Some("recent"));

        host.pre_dispatch_retries = None;
        host.replace(next)?;
        assert_ne!(host.stored()?.handle.session_id(), original);
        assert!(host.initial_compaction.is_none());

        host.initial_compaction = Some("recent".into());
        host.replace(host.stored()?.fork("sibling", None)?)?;
        assert!(host.initial_compaction.is_none());

        #[cfg(feature = "workspace")]
        {
            let saved = host.stored()?.clone();
            host.account_selector = Some("fixture".into());
            host.initial_compaction = Some("recent".into());
            assert!(host.configure_compaction(compaction_cli::Command::Ensure).is_err());
            host.pre_dispatch_retries = Some(3);
            assert!(host.activate_saved_session(saved.clone()).is_err());
            assert_eq!(host.account_selector.as_deref(), Some("fixture"));
            assert_eq!(host.initial_compaction.as_deref(), Some("recent"));

            host.pre_dispatch_retries = None;
            host.activate_saved_session(saved.clone())?;
            assert!(host.account_selector.is_none());
            assert!(host.initial_compaction.is_none());

            host.model_policy_command(Some(r#"{"max_tokens":128}"#), &mut Default::default())?;
            let policy = host.settings.profile.session_policy().cloned().unwrap();
            host.select_runtime_model("changed")?;
            host.initial_compaction = Some("recent".into());
            host.activate_saved_session(saved)?;
            assert_eq!(host.settings.profile.model.as_deref(), Some("fixture"));
            assert!(host.initial_compaction.is_none());
            assert_eq!(host.settings.profile.session_policy(), Some(&policy));
            let next = host.stored()?.new_session("another")?;
            host.activate_saved_session(next)?;
            assert!(host.settings.profile.session_policy().is_none());
        }
        Ok(())
    }

    #[cfg(feature = "jsonl")]
    #[test]
    fn jsonl_switch_clears_pending_compaction_without_a_session_policy() {
        let temp = SelectionRoot(crate::test_support::temp_dir("jsonl-pending-compaction"));
        let mut host = model_selection_host(&temp.0, aw::ToolMode::Off, &[], false);
        host.store_backend = resources_cli::SessionStoreBackendArg::Jsonl;
        let first = JsonlPersistentSession::create(
            sessions::jsonl_store(host.state_dir.as_deref().unwrap()).unwrap(),
            sessions::actor(&host.context, false).unwrap(),
            sessions::binding(&host.settings, &host.context, &host.tools).unwrap(),
            "first",
        )
        .unwrap();
        host.initial_compaction = Some("recent".into());
        host.replace_jsonl(first.clone()).unwrap();

        host.resume_session(first.session_id(), "main").unwrap();
        assert!(host.agent.is_none());
        assert_eq!(host.initial_compaction.as_deref(), Some("recent"));
        assert!(host.settings.profile.session_policy().is_none());

        let next = aw::headless::Driver::new_session(&mut host).unwrap();
        assert_ne!(next, first.session_id());
        assert_eq!(host.jsonl_stored().unwrap().session_id(), next);
        assert!(host.agent.is_none());
        assert!(host.initial_compaction.is_none());
    }

    #[test]
    fn inline_agent_inspection_uses_the_selected_branch_without_switching() {
        let temp = SelectionRoot(crate::test_support::temp_dir("inspect-agent"));
        let mut host = model_selection_host(&temp.0, aw::ToolMode::Off, &[], false);
        assert!(host.command("/agent-list").is_err());
        assert!(host.command("/title-generate").is_err());
        assert!(host.agent.is_none() && host.persistent.is_none());
        let p = PersistentSession::create(
            host.sqlite_store().unwrap(),
            sessions::actor(&host.context, false).unwrap(),
            sessions::binding(&host.settings, &host.context, &host.tools).unwrap(),
            "original",
        )
        .unwrap();
        let sibling = p.fork("other", None).unwrap();
        let (original, _) = Host::sqlite_agent_label(&p).unwrap();
        host.replace(sibling).unwrap();
        let selected = host.current_agent_label().unwrap().unwrap();
        assert_ne!(selected.0, original);
        assert_eq!(selected.1, "other");
        assert!(host.command("/agent-get").unwrap());
        assert!(host.command("/agent-get --summaries").unwrap());
        assert!(host
            .command(&format!("/agent-get --summaries {original}"))
            .unwrap());
        assert!(host.command("/agent-get --summaries . .").is_err());
        assert!(host.command("/agent-access-list").unwrap());
        assert!(host
            .command(&format!("/agent-access-list {original}"))
            .unwrap());
        assert!(host.command("/agent-access-list . .").is_err());
        assert!(host.command("/pending").unwrap());
        assert!(host.command("/pending stop").is_err());
        assert!(host.command("/pending discard stale 1").is_err());
        assert!(host.command("/pending hold").unwrap());
        assert_eq!(host.stored().unwrap().agent_snapshot().unwrap().admission, aw_store::AgentAdmission::Held);
        assert_eq!(p.agent_snapshot().unwrap().admission, aw_store::AgentAdmission::Open);
        assert!(host.command("/pending resume").unwrap());
        assert_eq!(host.stored().unwrap().agent_snapshot().unwrap().admission, aw_store::AgentAdmission::Open);
        assert!(host.command("/agent-inputs-list").unwrap());
        assert!(host
            .command(&format!("/agent-inputs-list {original}"))
            .unwrap());
        assert!(host
            .command("/agent-inputs-list --agent-include-text")
            .is_err());
        assert!(host.command("/agent-list").unwrap());
        assert!(host.command(&format!("/agent-get {original}")).unwrap());
        assert!(host
            .command(&format!("/agent-get {}", p.handle.session_id()))
            .is_err());
        assert!(host.command("/sessions").is_err());
        let first = p.agent_snapshot().unwrap();
        let sibling = host.stored().unwrap().agent_snapshot().unwrap();
        assert_eq!(sibling.title, "original");
        assert!(host.command("/title").unwrap());
        assert!(host.command("/title sibling only").unwrap());
        let renamed = host.stored().unwrap().agent_snapshot().unwrap();
        assert_eq!(renamed.title, "sibling only");
        assert_eq!(renamed.rev, sibling.rev + 1);
        assert_eq!(renamed.history_head, sibling.history_head);
        assert!(host.edit_title(&sibling, TitleEdit::Generate).is_err());
        assert!(host
            .edit_title(&first, TitleEdit::Set("wrong branch".into()))
            .is_err());
        assert!(host.agent.is_none());
        host.ensure(false, "saved sibling").unwrap();
        assert!(host.command("/title live sibling").unwrap());
        assert_eq!(
            host.stored().unwrap().agent_snapshot().unwrap().title,
            "live sibling"
        );
        assert_eq!(p.agent_snapshot().unwrap(), first);
        assert_eq!(p.view().unwrap().session.title, "original");
        assert!(host.command(&format!("/agent-list {original}")).unwrap());
        assert!(host.command(&format!("/agent-get {original}")).unwrap());
        let current = host.agent.as_ref().unwrap().execution_binding().unwrap();
        assert_eq!(current.canonical_ref(), selected.0);
    }

    #[test]
    fn durable_model_allowlist_grants_exactly_the_selected_tools() {
        let temp = SelectionRoot(crate::test_support::temp_dir("model-control-selection"));
        let selected = [
            "events_read",
            "events_subscribe",
            "harness",
            "operations_get",
        ];
        let mut host = model_selection_host(&temp.0, aw::ToolMode::Off, &selected, true);
        host.ensure(false, "selected tools").unwrap();
        let agent = host.agent.as_ref().unwrap();
        host.agent_jobs_owner
            .as_ref()
            .unwrap()
            .verify_rpc_agent(agent)
            .unwrap();
        let specs = agent.tool_specs();
        let names = specs
            .iter()
            .map(|spec| spec.name.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(names, selected.into_iter().chain(["agent"]).collect());
        let agent = specs.iter().find(|spec| spec.name == "agent").unwrap();
        assert!(agent.parameters["properties"]
            .get("harness_revision")
            .is_some());
    }

    #[cfg(unix)]
    #[test]
    fn memory_only_shell_has_its_original_live_job_owner() {
        let temp = SelectionRoot(crate::test_support::temp_dir("memory-shell"));
        let mut host = model_selection_host(&temp.0, aw::ToolMode::Trusted, &["bash"], false);
        host.state_dir = None;
        host.tools.bash = host_bash(None).map(Path::to_owned);
        host.ensure(false, "memory shell").unwrap();
        let agent = host.agent.as_ref().unwrap();
        assert!(!agent.is_journaled());
        let binding = agent.execution_binding().unwrap().clone();
        let runtime = Arc::clone(host.agent_job_runtime.as_ref().unwrap());
        let slot = Arc::clone(&host.tools.agent_jobs);
        assert!(runtime.belongs_to_tools(&agent.tool_binding_authority()));

        // Unjournaled history cannot be loaded into a different bound Agent.
        let result =
            host.model_policy_command(Some(r#"{"max_tokens":128}"#), &mut Default::default());
        assert!(matches!(result, Err(Error::Conflict(_))), "{result:?}");
        assert!(host.settings.profile.session_policy().is_none());
        let agent = host.agent.as_ref().unwrap();
        assert_eq!(agent.execution_binding(), Some(&binding));
        assert!(Arc::ptr_eq(&runtime, host.agent_job_runtime.as_ref().unwrap()));
        assert!(Arc::ptr_eq(&slot, &host.tools.agent_jobs));
        assert!(runtime.belongs_to_tools(&agent.tool_binding_authority()));
        assert!(!temp.0.join("state").exists());
    }

    #[test]
    fn foreground_job_runtime_progresses_between_turns() {
        let temp = SelectionRoot(crate::test_support::temp_dir("foreground-jobs"));
        let mut host =
            model_selection_host(&temp.0, aw::ToolMode::ReadOnly, &["read", "batch"], false);
        host.ensure(false, "foreground finite Jobs").unwrap();
        let runtime = host.runtime.as_ref().unwrap();
        let (release, gate) = tokio::sync::oneshot::channel::<()>();
        let (complete, observed) = std::sync::mpsc::channel();
        runtime.block_on(async {
            tokio::spawn(async move {
                gate.await.unwrap();
                complete.send(()).unwrap();
            });
        });
        release.send(()).unwrap();
        observed
            .recv_timeout(Duration::from_secs(3))
            .expect("background Job must progress while the foreground is idle");
    }

    #[test]
    fn durable_job_allowlist_needs_no_filesystem_or_finite_constructor() {
        for selected in [&["alarm", "jobs_get"][..], &["jobs_get", "jobs_cancel"][..]] {
            let temp = SelectionRoot(crate::test_support::temp_dir("durable-job-selection"));
            let mut host = model_selection_host(&temp.0, aw::ToolMode::Off, selected, false);
            host.ensure(false, "durable job selection").unwrap();
            let names = host
                .agent
                .as_ref()
                .unwrap()
                .tool_specs()
                .into_iter()
                .map(|spec| spec.name)
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(names, selected.iter().map(|s| (*s).to_owned()).collect());
            let response = host.control_port.as_ref().unwrap().dispatch(
                aw_control::Request::new(
                    aw_control::RequestId::new("describe").unwrap(),
                    aw_control::Call::SystemDescribe(aw_control::DescribeRequest {}),
                    None,
                )
                .unwrap(),
            );
            let aw_control::Outcome::Result(aw_control::ResultValue::SystemDescribe(description)) =
                response.outcome
            else {
                panic!("missing control capabilities");
            };
            assert!(!description
                .capabilities
                .supports(aw_control::Method::FsWatch));
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn file_watch_allowlist_requires_read_and_no_other_constructor() {
        for selected in [
            &["read", "fs_watch"][..],
            &["read", "fs_watch", "jobs_get", "jobs_cancel", "events_read"][..],
            &["read"][..],
            &["fs_watch"][..],
        ] {
            let temp = SelectionRoot(crate::test_support::temp_dir("file-watch-selection"));
            let mut host = model_selection_host(&temp.0, aw::ToolMode::ReadOnly, selected, false);
            let setup = host.ensure(false, "file watch selection");
            if !selected.contains(&"read") {
                assert!(matches!(
                    setup,
                    Err(Error::Denied(
                        "file watches require the selected native read tool"
                    ))
                ));
                continue;
            }
            setup.unwrap();
            let names = host
                .agent
                .as_ref()
                .unwrap()
                .tool_specs()
                .into_iter()
                .map(|spec| spec.name)
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(names, selected.iter().map(|s| (*s).to_owned()).collect());
        }
    }

    fn agent_state_fixture(store: &SessionStore) -> (StdioAgentStatePort, aw_store::SessionInfo) {
        let owner = aw::PrincipalId::new("internal:fixture:state-owner").unwrap();
        let (session, branch) = store
            .create(
                &owner,
                "original",
                aw_store::SessionBinding {
                    working_directory: PathBuf::from("/tmp"),
                    tool_root: PathBuf::from("/tmp"),
                    system_prompt: "fixture".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "fixture".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let binding = store
            .agent_binding(&owner, &session.id, &branch.id)
            .unwrap();
        let project = format!(
            "/d:{}/i:{}/p:{}",
            binding.domain_handle, binding.identity_handle, binding.project_handle,
        );
        let reference = format!("{project}/a:{}", binding.agent_handle);
        let port = StdioAgentStatePort {
            writer_epoch: store
                .workspace_writer(&owner, None, &session.workspace_id)
                .unwrap()
                .writer_epoch,
            store: store.clone(),
            caller: owner,
            current_agent_ref: reference,
            current_project_ref: project,
            source_metadata: None,
        };
        (port, session)
    }

    #[test]
    fn stdio_creation_keeps_the_actor_epoch_across_provider_reselection() -> Result<()> {
        use aw::headless::AgentCreatePort;
        use aw_host::service::AgentCreateConfig;
        use aw_store::AgentCreateRequest;
        use serde_json::json;

        let dir = SelectionRoot(crate::test_support::temp_dir("creation-writer"));
        let mut host = model_selection_host(&dir.0, aw::ToolMode::Off, &["jobs_get"], false);
        host.ensure(false, "parent")?;
        let port = host.agent_create_owner.as_ref().unwrap();
        let owner = host.agent_jobs_owner.as_ref().unwrap();
        let (actor, session, _, _, epoch) = owner.bound_peer_scope();
        let store = &port.store;
        let workspace = store.session(actor, session)?.workspace_id;
        let service = aw_host::Service::from_store(store.clone());
        let origin = host.agent_state_port.as_ref().unwrap().context()?;
        let child_owner = aw_store::stable_user_principal(&store.current_user(actor)?.user_id)?;
        let config = AgentCreateConfig {
            binding: &port.binding,
            execution_site: &port.execution_site,
        };
        let creator = port.creator(None)?;
        assert_eq!(
            aw_host::AgentCreator::origin_writer_epoch(&creator),
            Some(epoch)
        );

        // Lose the reply before activation. Neither factual replay nor an
        // old combined call may register the child or claim the Pending Input.
        let task = AgentCreateRequest {
            task: Some("never dispatched".into()),
            ..Default::default()
        };
        let publish = |key| {
            service
                .agents()
                .publish_keyed(&origin, key, task.clone(), config, &child_owner)
        };
        let child = publish("published")?;
        let execution = store.agent_execution_binding(&child_owner, &child.canonical_ref)?;
        let queue = || store.actor_queue_list(&child_owner, execution.session_id());
        let pending = queue()?;
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].state, aw_store::QueueState::Pending);
        let receipt = service.operations().get(&origin, "published")?.unwrap();
        let idle = store.host_agent_create(
            actor,
            aw_store::AgentStateOrigin::new(&port.current_agent_ref, Some(epoch)),
            None,
            &aw_store::AgentCreateContext {
                current_project_ref: child.project_ref.clone(),
                current_agent_ref: Some(port.current_agent_ref.clone()),
                binding: port.binding.clone(),
                auto_sandbox_ref: child.sandbox_ref.clone(),
                request_id: Some("legacy".into()),
                execution_site: port.execution_site.clone(),
            },
            AgentCreateRequest::default(),
        )?;
        let rows = || service.agents().list(&origin, None, None, 16);
        let before = rows()?;
        let (local, moved) = transfer_fixture_writer(store, actor, &workspace);
        assert_eq!(publish("published")?, child);
        assert!(matches!(publish("new"), Err(Error::Denied(_))));
        let current = store.failover_workspace_writer(
            actor,
            None,
            &workspace,
            moved,
            &local,
            "fixture return",
        )?;
        assert_ne!(current.writer_epoch, epoch);
        for result in [
            port.apply("legacy", json!({})),
            port.apply("fresh-idle", json!({})),
            port.apply("fresh-task", json!({"task":"never dispatched"})),
        ] {
            assert!(
                matches!(&result, Err(Error::Conflict(message)) if message.starts_with("Workspace writer epoch changed")),
                "{result:?}"
            );
        }
        assert!(matches!(
            creator.create_keyed("published", task.clone()),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(publish("new"), Err(Error::Conflict(_))));
        let call = aw_control::Request::new(
            aw_control::RequestId::new("reconnected").unwrap(),
            aw_control::Call::AgentsCreate(aw_control::CreateAgentRequest {
                task: task.task.clone(),
                ..Default::default()
            }),
            Some(aw_control::OperationKey::new("published").unwrap()),
        )
        .unwrap();
        let reply = host.control_port.as_ref().unwrap().dispatch(call.clone());
        reply.validate_for(&call).unwrap();
        assert!(matches!(reply.outcome, aw_control::Outcome::Error(_)));
        assert_eq!(publish("published")?, child);
        assert_eq!(
            service.operations().get(&origin, "published")?,
            Some(receipt)
        );
        assert!(service.operations().get(&origin, "new")?.is_none());
        assert_eq!(rows()?, before);
        assert_eq!(queue()?, pending);
        for target in [&child, &idle] {
            assert!(!port.router.has_live_owner(&target.canonical_ref)?);
        }

        // Even rebuilding the adapter after removal must not turn the
        // retained stdio binding into a native caller without an Actor.
        port.router.clear_live_owner(&port.current_agent_ref)?;
        assert!(matches!(port.creator(None), Err(Error::Conflict(_))));
        let rebound = origin.with_agent_state_writer_epoch(current.writer_epoch);
        let new = service
            .agents()
            .publish_keyed(&rebound, "new", task, config, &child_owner)?;
        assert_ne!(child.canonical_ref, new.canonical_ref);
        assert_eq!(queue()?, pending);
        Ok(())
    }

    #[test]
    fn prepared_inputs_cannot_cross_either_workspace_writer() -> Result<()> {
        use aw_host::service::InputOwner;
        use aw_store::{
            AgentInputAdd, AgentInputIntent, AgentSendStart, AgentStateOrigin,
            HostAgentInputSendStart,
        };

        let dir = SelectionRoot(crate::test_support::temp_dir("input-writers"));
        let mut host = model_selection_host(&dir.0, aw::ToolMode::Off, &["jobs_get"], false);
        host.ensure(false, "recipient")?;
        let port = host.agent_create_owner.as_ref().unwrap();
        let owner = host.agent_jobs_owner.as_ref().unwrap();
        let (actor, session, branch, _, epoch) = owner.bound_peer_scope();
        let store = &port.store;
        let target = &port.current_agent_ref;
        let recipient = store.session(actor, session)?.workspace_id;
        let workspace = store.create_workspace(actor, None, "input-origin")?;
        let (parent, root) = store.create_in_workspace(
            actor,
            "origin",
            port.binding.clone(),
            None,
            Some(&workspace.id),
            None,
        )?;
        let origin = store
            .agent_binding(actor, &parent.id, &root.id)?
            .canonical_ref();
        let plan = store.agent_inputs_add(
            actor,
            target,
            &[AgentInputAdd {
                text: "keep until transferred".into(),
                intent: AgentInputIntent::Followup { after: None },
                before: None,
                after: None,
            }],
            None,
        )?;
        let prepare = |origin_epoch| -> Result<_> {
            let source = AgentStateOrigin::new(&origin, Some(origin_epoch));
            let AgentSendStart::Prepared(direct) =
                store.agent_send_prepare(actor, source, target, "direct", "once", None)?
            else {
                panic!("unexpected direct replay")
            };
            let HostAgentInputSendStart::Prepared(staged) = store.host_inputs_prepare_send(
                actor,
                source,
                target,
                "staged",
                None,
                plan.inputs_rev,
            )?
            else {
                panic!("unexpected staged replay")
            };
            Ok((direct, *staged))
        };
        let transfer = |workspace: &str| -> Result<u64> {
            let (local, moved) = transfer_fixture_writer(store, actor, workspace);
            Ok(store
                .failover_workspace_writer(actor, None, workspace, moved, &local, "fixture return")?
                .writer_epoch)
        };
        // The original recipient is still live. Lose only the sending Actor's
        // writer between preflight, live binding and Queue publication.
        let first = store
            .workspace_writer(actor, None, &workspace.id)?
            .writer_epoch;
        let (direct, staged) = prepare(first)?;
        let bound = owner.binding().bind(actor, staged)?;
        let (_, delayed) = prepare(first)?;
        let current = transfer(&workspace.id)?;
        assert_ne!(current, epoch);
        assert!(matches!(prepare(first), Err(Error::Conflict(_))));
        assert!(matches!(
            owner.accept_host_send(&direct),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            owner.binding().bind(actor, delayed),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.host_inputs_commit_send(actor, &bound, None),
            Err(Error::Conflict(_))
        ));

        // A fresh sender sees the old recipient. Even a valid replacement
        // Actor cannot adopt either outstanding preparation after failback.
        let (direct, staged) = prepare(current)?;
        let (_, delayed) = prepare(current)?;
        let bound = owner.binding().bind(actor, staged)?;
        let returned = transfer(&recipient)?;
        let replacement = aw::actor_owner::Service::attach_for_agent(
            store.clone(),
            session,
            branch,
            host.agent.as_ref().unwrap(),
        )?;
        assert_eq!(replacement.binding().writer_epoch, returned);
        assert!(matches!(
            replacement.accept_host_send(&direct),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            replacement.binding().bind(actor, delayed),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            store.host_inputs_commit_send(actor, &bound, None),
            Err(Error::Conflict(_))
        ));
        assert_eq!(store.agent_inputs_list(actor, target)?, plan);
        assert!(owner.queue_list()?.is_empty());
        for key in ["direct", "staged"] {
            assert!(store.host_operation_get(actor, &origin, key)?.is_none());
        }

        let (direct, staged) = prepare(current)?;
        replacement.accept_host_send(&direct)?;
        let bound = replacement.binding().bind(actor, staged)?;
        let sent = store.host_inputs_commit_send(actor, &bound, None)?;
        assert_eq!(sent.resulting_revision, Some(plan.inputs_rev + 1));
        assert_eq!(replacement.queue_list()?.len(), 2);
        Ok(())
    }

    #[test]
    fn stdio_event_replay_never_rearms_after_writer_transfer() -> Result<()> {
        use aw_control::{
            events::{EventPattern, EventSubject, PublishEventRequest, SubscribeEventsRequest},
            Call, ErrorCode, Outcome, Request,
        };

        let dir = SelectionRoot(crate::test_support::temp_dir("event-replay"));
        let mut host = model_selection_host(&dir.0, aw::ToolMode::Off, &["jobs_get"], false);
        host.ensure(false, "events")?;
        let control = host.control_port.as_ref().unwrap();
        let creation = host.agent_create_owner.as_ref().unwrap();
        let store = &creation.store;
        let owner = host.agent_jobs_owner.as_ref().unwrap();
        let (actor, session, _, _, epoch) = owner.bound_peer_scope();
        let origin = control.origin_agent_ref();
        let workspace = store.session(actor, session)?.workspace_id;

        // The subscribed Agent is independently writable throughout the
        // origin transfer. Never substitute that writer for the caller's.
        let other = store.create_workspace(actor, None, "event-recipient")?;
        let (target, branch) = store.create_in_workspace(
            actor,
            "recipient",
            creation.binding.clone(),
            None,
            Some(&other.id),
            None,
        )?;
        let recipient = store
            .agent_binding(actor, &target.id, &branch.id)?
            .canonical_ref();
        let subject = EventSubject::from_resource_ref(&recipient, "#ready").unwrap();
        let request = SubscribeEventsRequest {
            subject: EventPattern::parse_absolute(subject.as_str()).unwrap(),
            recipient_ref: recipient.parse().unwrap(),
            enabled: true,
            once: true,
        };
        let dispatch = |key: &str, call| {
            let request =
                Request::new("fixture".parse().unwrap(), call, Some(key.parse().unwrap())).unwrap();
            let reply = control.dispatch(request.clone());
            reply.validate_for(&request).unwrap();
            reply.outcome
        };
        let subscribe = |key, enabled| {
            dispatch(
                key,
                Call::EventsSubscribe(SubscribeEventsRequest {
                    enabled,
                    ..request.clone()
                }),
            )
        };
        let publish = |key| {
            dispatch(
                key,
                Call::EventsPublish(PublishEventRequest {
                    subject: subject.clone(),
                }),
            )
        };
        let active = || store.events_subscriptions_list(actor, &recipient, None, 8);

        // An independent recipient handoff *inside* live selection must
        // reject even when selection finds no automatic delivery driver.
        let bound = aw_store::AgentStateOrigin::new(origin, Some(epoch));
        let interrupted = store.host_events_subscribe_routed(actor, bound, "arm", &request, || {
            let (local, moved) = transfer_fixture_writer(store, actor, &other.id);
            store.failover_workspace_writer(
                actor,
                None,
                &other.id,
                moved,
                &local,
                "fixture return",
            )?;
            Ok(None)
        });
        assert!(
            matches!(interrupted, Err(Error::Conflict(_))),
            "{interrupted:?}"
        );
        assert!(active()?.is_empty());
        assert!(store.host_operation_get(actor, origin, "arm")?.is_none());
        let armed = subscribe("arm", true);
        assert!(matches!(armed, Outcome::Result(_)), "{armed:?}");
        let published = publish("first");
        assert!(matches!(published, Outcome::Result(_)), "{published:?}");
        let disabled = subscribe("disable", false);
        assert!(matches!(disabled, Outcome::Result(_)), "{disabled:?}");
        assert!(active()?.is_empty());
        let (local, moved) = transfer_fixture_writer(store, actor, &workspace);
        assert_eq!(publish("first"), published);
        assert_eq!(subscribe("arm", true), armed);
        let current = store.failover_workspace_writer(
            actor,
            None,
            &workspace,
            moved,
            &local,
            "fixture return",
        )?;
        assert_eq!(subscribe("disable", false), disabled);
        assert_eq!(publish("first"), published);
        for result in [subscribe("rearm", true), publish("next")] {
            assert!(
                matches!(&result, Outcome::Error(e) if e.code == ErrorCode::Conflict),
                "{result:?}"
            );
        }
        assert!(active()?.is_empty());
        let fresh = aw_store::AgentStateOrigin::new(origin, Some(current.writer_epoch));
        let rearmed = store.host_events_subscribe(actor, fresh, "rearm", &request)?;
        assert_eq!(rearmed.generation.unwrap().get(), 2);
        assert_eq!(subscribe("disable", false), disabled);
        assert!(
            matches!(subscribe("stop", false), Outcome::Error(e) if e.code == ErrorCode::Conflict)
        );
        assert_eq!(active()?[0].generation, 2);
        for key in ["next", "stop"] {
            assert!(store.host_operation_get(actor, origin, key)?.is_none());
        }
        Ok(())
    }

    #[test]
    fn stdio_input_replay_is_not_fresh_dispatch_after_failback() -> Result<()> {
        use aw::headless::Driver;
        use aw_control::{Call, ErrorCode, Outcome, Request, SendInputsRequest, SendTextRequest};
        use serde_json::json;

        let dir = SelectionRoot(crate::test_support::temp_dir("input-replay"));
        let mut host = model_selection_host(&dir.0, aw::ToolMode::Off, &["jobs_get"], false);
        host.ensure(false, "recipient")?;
        let port = host.agent_inputs_port().unwrap();
        let control = host.control_port.as_ref().unwrap();
        let creation = host.agent_create_owner.as_ref().unwrap();
        let store = &creation.store;
        let owner = host.agent_jobs_owner.as_ref().unwrap();
        let (actor, session, _, _, _) = owner.bound_peer_scope();
        let target = control.origin_agent_ref();
        let workspace = store.session(actor, session)?.workspace_id;
        let dispatch = |key: &str, call| {
            let request =
                Request::new("fixture".parse().unwrap(), call, Some(key.parse().unwrap())).unwrap();
            let reply = control.dispatch(request.clone());
            reply.validate_for(&request).unwrap();
            reply.outcome
        };
        let direct = |key| {
            dispatch(
                key,
                Call::AgentsSend(SendTextRequest {
                    agent_ref: target.parse().unwrap(),
                    text: "direct".into(),
                    expected_revision: None,
                }),
            )
        };
        let staged = |key, rev: u64| {
            dispatch(
                key,
                Call::InputsSend(SendInputsRequest {
                    agent_ref: target.parse().unwrap(),
                    ids: None,
                    expected_revision: rev.into(),
                }),
            )
        };
        let add = |id| -> Result<u64> {
            let plan = port.apply(
                id,
                "agent_inputs_add",
                json!({"items":[{
                    "text":"one staged followup", "intent":{"kind":"followup"}
                }]}),
            )?;
            Ok(plan["inputs_rev"].as_u64().unwrap())
        };
        let full = |key, rev: u64| port.apply(key, "agent_inputs_send", json!({"rev":rev}));
        let accepted = direct("accepted");
        assert!(matches!(accepted, Outcome::Result(_)), "{accepted:?}");
        let compact_rev = add("first")?;
        let sent = staged("sent", compact_rev);
        assert!(matches!(sent, Outcome::Result(_)), "{sent:?}");
        let full_rev = add("second")?;
        assert!(full("published", full_rev)?["items"]
            .as_array()
            .unwrap()
            .is_empty());
        let rev = add("remaining")?;
        let pending = owner.queue_list()?;
        assert_eq!(pending.len(), 3);
        let plan = port.apply("inspect", "agent_inputs_list", json!({}))?;

        // No live route: replay must still disclose the original receipt or
        // current remaining plan. A fresh Send must fail before route lookup.
        creation.router.clear_live_owner(target)?;
        let (local, moved) = transfer_fixture_writer(store, actor, &workspace);
        assert_eq!(direct("accepted"), accepted);
        assert_eq!(staged("sent", compact_rev), sent);
        assert_eq!(full("published", full_rev)?, plan);
        store.failover_workspace_writer(
            actor,
            None,
            &workspace,
            moved,
            &local,
            "fixture return",
        )?;
        for result in [direct("new-direct"), staged("new-staged", rev)] {
            assert!(
                matches!(&result, Outcome::Error(e) if e.code == ErrorCode::Conflict),
                "{result:?}"
            );
        }
        assert!(
            matches!(full("new-full", rev), Err(Error::Conflict(message))
            if message.starts_with("Workspace writer epoch changed"))
        );
        assert_eq!(direct("accepted"), accepted);
        assert_eq!(staged("sent", compact_rev), sent);
        assert_eq!(full("published", full_rev)?, plan);
        assert_eq!(owner.queue_list()?, pending);
        Ok(())
    }

    #[test]
    fn stdio_agent_state_shares_native_service_and_public_projection() {
        use aw::headless::AgentStatePort;
        use serde_json::json;

        let store = SessionStore::in_memory().unwrap();
        let (port, session) = agent_state_fixture(&store);
        let owner = port.caller.clone();
        let reference = port.current_agent_ref.clone();
        let project = port.current_project_ref.clone();
        let service = aw_host::Service::from_store(store);
        let context =
            aw_host::CallContext::from_trusted_host(&owner, &reference, &project).unwrap();
        let agents = service.agents();
        let original = agents.get(&context, ".").unwrap();
        let value = port.apply("agent_get", json!({})).unwrap();
        assert_eq!(value, agent_snapshot_value(&original));
        assert_eq!(value["ref"], reference);
        assert_eq!(value["project"], project);
        assert!(value["caller_permissions"].is_array());
        assert!(value.get("canonical_ref").is_none());

        let edit = json!({"ref":".", "rev":original.rev, "title":"edited over RPC"});
        let edited = port.change("edit", "agent_edit", edit.clone()).unwrap();
        assert_eq!(edited["title"], "edited over RPC");
        assert_eq!(
            edited,
            agent_snapshot_value(&agents.get(&context, ".").unwrap()),
        );
        assert!(matches!(
            port.change(
                "fresh",
                "agent_edit",
                json!({"ref":".", "rev":original.rev, "title":"stale"}),
            ),
            Err(Error::Conflict(_))
        ));

        let listed = port.apply("agent_list", json!({})).unwrap();
        assert_eq!(listed["project"], project);
        assert_eq!(listed["items"], json!([edited]));
        assert!(listed["next_cursor"].is_null());
        assert_eq!(
            port.apply("agent_list", json!({"project":project}))
                .unwrap(),
            listed,
        );
        let hold = |id| port.change(id, "agent_admission", json!({"ref":".","state":"held"}));
        let held = hold("hold").unwrap();
        assert_eq!(held["admission"], "held");
        assert_eq!(
            agents.get(&context, ".").unwrap().admission,
            aw_store::AgentAdmission::Held,
        );
        // A lost unconditional hold (including a no-op) must not hold
        // the Agent again after a later, independently authorized open.
        assert_eq!(hold("already-held").unwrap(), held);
        let open = agents
            .admission(&context, ".", aw_store::AgentAdmission::Open, None)
            .unwrap();
        for id in ["hold", "already-held"] {
            assert_eq!(hold(id).unwrap(), agent_snapshot_value(&open));
        }
        assert!(port
            .change(
                "hold",
                "agent_admission",
                json!({"ref":reference,"state":"held"})
            )
            .is_err());
        assert!(port
            .change(
                "hold",
                "agent_admission",
                json!({"ref":".","state":"held","rev":open.rev})
            )
            .is_err());
        assert_eq!(
            port.change("edit", "agent_edit", edit).unwrap(),
            agent_snapshot_value(&open)
        );
        assert_eq!(agents.get(&context, ".").unwrap(), open);
        let access = agents.access_list(&context, ".").unwrap();
        let wire = port.apply("agent_access_list", json!({})).unwrap();
        assert_eq!(wire, agent_access_snapshot_value(&access));
        assert!(wire.get("audience").is_none());
        assert!(matches!(
            port.apply("agent_get", json!({"ref":format!("{reference}/t:1")})),
            Err(Error::Protocol(_))
        ));

        // Failover does not change Agent rev. Only a newly bound Actor can
        // issue a fresh hold, but even the old port can observe its receipts.
        let (local, remote_epoch) =
            transfer_fixture_writer(&port.store, &owner, &session.workspace_id);
        assert_eq!(hold("hold").unwrap(), agent_snapshot_value(&open));
        let returned = port
            .store
            .failover_workspace_writer(
                &owner,
                None,
                &session.workspace_id,
                remote_epoch,
                &local,
                "fixture return",
            )
            .unwrap();
        let stale = hold("after-transfer");
        assert!(
            matches!(&stale, Err(Error::Conflict(message)) if message.starts_with("Workspace writer epoch changed")),
            "{stale:?}"
        );
        assert_eq!(
            port.apply("agent_get", json!({})).unwrap(),
            agent_snapshot_value(&open)
        );
        let rebound = StdioAgentStatePort {
            writer_epoch: returned.writer_epoch,
            ..port.clone()
        };
        let accepted = rebound
            .change(
                "after-transfer",
                "agent_admission",
                json!({"ref":".","state":"held"}),
            )
            .unwrap();
        assert_eq!(accepted["rev"], open.rev + 1);
        assert_eq!(hold("after-transfer").unwrap(), accepted);
    }

    #[test]
    fn stdio_vault_maintenance_shares_bound_receipts_without_a_provider() -> Result<()> {
        use aw::headless::AgentVaultPort;
        use aw_host::service::{VaultSetOutcome, VaultSetRequest};
        use serde_json::json;

        let dir = SelectionRoot(crate::test_support::temp_dir("vault-maintenance"));
        let store = SessionStore::open(&dir.0)?;
        let (port, session) = agent_state_fixture(&store);
        let (other, _) = agent_state_fixture(&store);
        let service = aw_host::Service::from_store(store.clone());
        let agents = service.agents();
        let owner = &port.caller;
        let target = &port.current_agent_ref;
        let bound = port.context()?;
        let vault = StdioVaultPort {
            state: std::sync::Arc::new(port.clone()),
            signing: None,
        };
        assert_eq!(
            vault.apply("list", "agent_vault_list", json!({}))?,
            json!({"items":[]})
        );
        assert!(vault
            .apply(
                "other",
                "agent_vault_list",
                json!({"ref":other.current_agent_ref})
            )
            .is_err());

        let held = agents.admission(&bound, ".", aw_store::AgentAdmission::Held, None)?;
        let remove = VaultSetRequest {
            reference: ".".into(),
            name: aw_agent_core::SourceName::new("offline")?,
            binding: None,
            rev: held.rev,
        };
        let id = "rpc:stdio:vault-set:withdraw";
        let unbound =
            aw_host::CallContext::from_trusted_host(owner, target, &port.current_project_ref)?;
        assert!(matches!(
            agents.vault_maintain_keyed(&unbound, id, &remove),
            Err(Error::Denied(_))
        ));
        let mut wrong = remove.clone();
        wrong.reference = other.current_agent_ref.clone();
        assert!(matches!(
            agents.vault_maintain_keyed(&bound, id, &wrong),
            Err(Error::Denied(_))
        ));
        let mut non_null = json!(remove);
        non_null["binding"] = json!({
            "entry":{"provider":aw_agent_core::DriverKey::builtin("offline")?, "entry":"absent"},
            "projection":"broker"
        });
        assert!(matches!(
            vault.apply("withdraw", "agent_vault_set", non_null),
            Err(Error::Denied("Vault attachment requires a live provider"))
        ));

        // Even a no-op binds its ID. Neither the literal ref nor the
        // original receipt follows a different selected Agent.
        let applied = VaultSetOutcome::Applied { rev: held.rev };
        assert_eq!(
            vault.apply("withdraw", "agent_vault_set", json!(remove))?,
            json!(applied)
        );
        assert_eq!(agents.get(&bound, ".")?.rev, held.rev);
        wrong.reference = target.clone();
        assert!(matches!(
            agents.vault_maintain_keyed(&bound, id, &wrong),
            Err(Error::Denied(_))
        ));
        assert_eq!(
            agents.vault_maintain_keyed(&other.context()?, id, &remove)?,
            VaultSetOutcome::PriorInvocation
        );

        let (local, away) = transfer_fixture_writer(&store, owner, &session.workspace_id);
        let writer = store.failover_workspace_writer(
            owner,
            None,
            &session.workspace_id,
            away,
            &local,
            "return",
        )?;
        let fresh = "rpc:stdio:vault-set:after";
        assert!(matches!(
            agents.vault_maintain_keyed(&bound, fresh, &remove),
            Err(Error::Conflict(_))
        ));
        assert_eq!(agents.vault_maintain_keyed(&bound, id, &remove)?, applied);
        let rebound = bound.with_agent_state_writer_epoch(writer.writer_epoch);
        let closing = store.agent_request_close(owner, target, Some(held.rev))?;
        assert!(matches!(
            agents.vault_maintain_keyed(&rebound, fresh, &remove),
            Err(Error::Conflict(_))
        ));
        let request = VaultSetRequest {
            rev: closing.rev,
            ..remove.clone()
        };
        assert_eq!(
            agents.vault_maintain_keyed(&rebound, fresh, &request)?,
            VaultSetOutcome::Applied { rev: closing.rev }
        );
        let closed = store.agent_finish_close(owner, target)?;
        let cleanup = VaultSetRequest {
            reference: target.clone(),
            rev: closed.rev,
            ..request.clone()
        };
        assert_eq!(
            agents.vault_maintain_keyed(&rebound, "cleanup", &cleanup)?,
            VaultSetOutcome::Applied { rev: closed.rev }
        );
        assert_eq!(
            vault.apply("after", "agent_vault_set", json!(request))?,
            json!({"status":"applied", "rev":closing.rev})
        );
        assert_eq!(
            vault.apply("withdraw", "agent_vault_set", json!(remove))?,
            json!(applied)
        );
        Ok(())
    }

    #[test]
    fn stdio_configured_vault_binds_exact_live_provider_and_replays_without_regrant() {
        use aw::headless::AgentVaultPort;
        use aw_agent_core::{DriverKey, SourceName};
        use aw_store::{LocalSecretStore, SecretStore};
        use serde_json::json;
        use std::{io::Write, sync::Arc};

        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let temp = Temp(crate::test_support::temp_dir("stdio-signing-vault"));
        let state_dir = temp.0.join("state");
        let root = temp.0.canonicalize().unwrap().join("provider");
        let workspace = temp.0.join("workspace");
        aw_platform::ensure_private_dir(&root).unwrap();
        aw_platform::ensure_private_dir(&workspace).unwrap();
        let mut profile = config::builtins().remove("llama").unwrap();
        profile.model = Some("fixture".into());
        // No provider invocation: an unreachable loopback destination makes
        // accidental dispatch fail rather than contact a real service.
        profile.base_url = "http://127.0.0.1:1/v1".into();
        let settings = Settings {
            profile_name: "fixture".into(),
            profile,
            system_prompt: "fixture".into(),
            request_timeout: Duration::from_secs(2),
            idle_timeout: Duration::from_secs(2),
            max_output_bytes: config::MAX_OUTPUT_BYTES,
        };
        let context = ExecutionContext::capture(&workspace).unwrap();
        // Cloning options shares live router slots across Store owners.
        let tools = || aw::LocalToolOptions::new(workspace.clone(), aw::ToolMode::Off);
        let binding = sessions::binding(&settings, &context, &tools()).unwrap();
        let actor = sessions::actor(&context, false).unwrap();
        let (store, definitions) =
            sessions::open_sqlite_owner_with_definitions(&state_dir).unwrap();
        let (session, branch) = store.create(&actor, "signing", binding.clone()).unwrap();
        let info = store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap();
        let project = format!(
            "/d:{}/i:{}/p:{}",
            info.domain_handle, info.identity_handle, info.project_handle
        );
        let reference = format!("{project}/a:{}", info.agent_handle);
        let epoch = store
            .workspace_writer(&actor, None, &session.workspace_id)
            .unwrap()
            .writer_epoch;
        let state_port = |store: &SessionStore, caller: &aw::PrincipalId, target: &str| {
            Arc::new(StdioAgentStatePort {
                writer_epoch: epoch,
                store: store.clone(),
                caller: caller.clone(),
                current_agent_ref: target.into(),
                current_project_ref: project.clone(),
                source_metadata: None,
            })
        };
        let open = |store: &SessionStore, target: &str| {
            StdioVaultPort::open_configured(
                aw_agent_core::VaultProviderRegistry::new(),
                state_port(store, &actor, target),
                &binding,
                &root,
                None,
            )
        };
        assert!(open(&store, &reference).is_err());
        assert!(!root.join("secrets").exists());
        assert!(StdioVaultPort::open_configured(
            definitions.vault_providers(),
            state_port(&store, &actor, &reference),
            &binding,
            &workspace,
            None
        )
        .is_err());
        let keys = LocalSecretStore::open(&root).unwrap();
        let key_ref = format!("sec_{}", "2".repeat(64));
        keys.put(&key_ref, &[67u8; 32]).unwrap();
        let provider = DriverKey::builtin("fixture-private-signing").unwrap();
        let entry = "private-entry";
        let scope = "private-scope";
        let name = SourceName::new("signing").unwrap();
        let config = json!({"version":1,"provider":provider,"entries":[{
            "entry":entry,"key_ref":key_ref,"agent_ref":reference,"name":name,
            "projection":"broker","scope":scope,"actor":actor,"manager":actor,
            "disclose_entry_ref":true
        }]});
        let mut file = aw_platform::open_private_new(&root.join("signing.json")).unwrap();
        file.write_all(&serde_json::to_vec(&config).unwrap())
            .unwrap();
        drop(file);
        let open_host = |store: &SessionStore| {
            let persistent = PersistentSession::open(
                store.clone(),
                actor.clone(),
                binding.clone(),
                &session.id,
                &branch.id,
                false,
            )
            .unwrap();
            let mut host = Host::new(
                settings.clone(),
                Default::default(),
                Default::default(),
                Default::default(),
                None,
                context.clone(),
                tools(),
                false,
                aw::ToolMode::Off,
                1,
                1,
                1,
                1,
                60,
                None,
                None,
                Some(state_dir.clone()),
                resources_cli::SessionStoreBackendArg::Sqlite,
                Some(persistent),
                #[cfg(feature = "jsonl")]
                None,
                #[cfg(feature = "jsonl")]
                None,
                None,
                None,
                None,
                None,
            );
            host.ensure(false, "Vault RPC fixture").unwrap();
            assert!(host.agent.as_ref().unwrap().tool_specs().is_empty());
            host
        };
        let mut host = open_host(&store);
        assert!(host.attach_rpc_vault_maintenance().is_err());
        assert!(host
            .attach_rpc_signing_vault(definitions.vault_providers(), &root, Some(entry))
            .is_err());
        host.attach_rpc_actor_owner().unwrap();
        // The same actual local host can independently enable a bounded,
        // source-metadata-only policy; it grants no source or tool authority.
        let metadata_dir = temp.0.join("metadata");
        aw_platform::ensure_private_dir(&metadata_dir).unwrap();
        let metadata_path = metadata_dir.join("approval.json");
        let mut metadata_file = aw_platform::open_private_new(&metadata_path).unwrap();
        metadata_file.write_all(&serde_json::to_vec(&json!({"version":1,"store_directory":state_dir,
            "policy":{"store_id":store.store_id().unwrap(),"store_generation":store.local_process_info().unwrap().store_generation,
                "actor":actor,"actor_user_id":store.current_user(&actor).unwrap().user_id,"project":project,"sources":[]}
        })).unwrap()).unwrap();
        drop(metadata_file);
        let before_view = definitions.revision().unwrap();
        host.attach_rpc_source_metadata(&definitions, &metadata_path)
            .unwrap();
        assert!(host
            .attach_rpc_source_metadata(&definitions, &metadata_path)
            .is_err());
        assert_eq!(definitions.revision().unwrap(), before_view + 1);
        assert_eq!(
            definitions.views().list().unwrap()[0].name,
            view_projection::SOURCE_METADATA
        );
        assert!(aw::headless::Driver::agent_vault_port(&host).is_none());
        assert!(!aw::headless::Driver::can_signing_broker(&host));
        let original = definitions.snapshot().unwrap();
        assert!(host
            .attach_rpc_signing_vault(definitions.vault_providers(), &root, Some("missing-entry"))
            .is_err());
        assert_eq!(definitions.revision().unwrap(), original.revision());
        assert!(host.agent_vault_port.is_none());
        host.attach_rpc_signing_vault(definitions.vault_providers(), &root, Some(entry))
            .unwrap();
        let port = host.agent_vault_port.as_ref().unwrap().clone();
        let signing = port.signing.as_ref().unwrap();
        let current = definitions.snapshot().unwrap();
        assert_eq!(current.revision(), original.revision() + 1);
        assert!(original.vault_provider(&signing.handle).is_err());
        assert!(Arc::ptr_eq(
            &current.vault_provider(&signing.handle).unwrap(),
            &signing
                .registry
                .reader()
                .unwrap()
                .get(&signing.handle)
                .unwrap(),
        ));
        drop((original, current));
        assert_eq!(
            host.actor_owner.as_ref().unwrap().bound_peer_scope().4,
            epoch
        );
        assert!(aw::headless::Driver::can_signing_broker(&host));
        let binding_only = open(&store, &reference).unwrap();
        assert!(binding_only.broker().is_none());
        drop(binding_only);
        let before = store.agent_get(&actor, &reference).unwrap().rev;
        let list =
            |port: &StdioVaultPort| port.apply("list", "agent_vault_list", json!({})).unwrap();
        let set =
            |port: &StdioVaultPort, id: &str, params| port.apply(id, "agent_vault_set", params);
        let sign = |port: &StdioVaultPort, rev| {
            let signing = port.signing.as_ref().unwrap();
            port.state.store.vault_sign(
                &actor,
                &reference,
                &name,
                rev,
                scope,
                &signing.registry.reader().unwrap(),
                &signing.handle,
                entry,
                b"challenge",
            )
        };
        assert_eq!(list(&port)["items"], json!([]));
        assert!(sign(&port, before).is_err());
        assert!(aw::headless::Driver::signing_broker_sign(&host, before, b"challenge").is_err());
        assert!(aw_store::SigningBroker::select(
            store.clone(),
            signing.registry.clone(),
            signing.handle.clone(),
            &actor,
            &reference,
            entry,
            epoch + 1
        )
        .is_err());
        let request = json!({"name":name,"binding":{"entry":{"provider":provider,"entry":entry},"projection":"broker"},"rev":before});
        let mut wrong = request.clone();
        wrong["binding"]["projection"] = json!("env");
        assert!(set(&port, "wrong-projection", wrong).is_err());
        let mut wrong = request.clone();
        wrong["binding"]["scope"] = json!("untrusted");
        assert!(set(&port, "scope", wrong).is_err());
        assert!(set(&port, "missing-binding", json!({"name":name,"rev":before})).is_err());
        let mut wrong = request.clone();
        wrong["ref"] = json!("/d:d/i:i/p:p/a:other");
        assert!(set(&port, "other", wrong).is_err());
        assert!(port
            .apply(
                "other-list",
                "agent_vault_list",
                json!({"ref":"/d:d/i:i/p:p/a:other"})
            )
            .is_err());
        let denied = StdioVaultPort::open_configured(
            aw_agent_core::VaultProviderRegistry::new(),
            state_port(
                &store,
                &aw::PrincipalId::new("internal:fixture:stdio-vault-denied").unwrap(),
                &reference,
            ),
            &binding,
            &root,
            None,
        )
        .unwrap();
        assert!(denied.apply("list", "agent_vault_list", json!({})).is_err());
        assert!(set(&denied, "attach", request.clone()).is_err());
        drop(denied);
        // Exercise the actual configured Host, not just a port mock.
        let rev = before + 1;
        let request_tag = json!({"v":1,"id":"sign","method":"signing_broker_sign","params":{"grant_rev":rev,"message":"challenge"}});
        let mut target_override = request_tag.clone();
        target_override["id"] = json!("override");
        target_override["params"]["entry"] = json!("other");
        let requests = [
            json!({"v":1,"id":"list","method":"agent_vault_list","params":{}}),
            json!({"v":1,"id":"metadata-list","method":"checkpoint_list","params":{}}),
            json!({"v":1,"id":"early","method":"signing_broker_sign","params":{"grant_rev":rev,"message":"challenge"}}),
            json!({"v":1,"id":"attach","method":"agent_vault_set","params":request}),
            json!({"v":1,"id":"approved-list","method":"agent_vault_list","params":{}}),
            target_override,
            request_tag.clone(),
            request_tag,
            json!({"v":1,"id":"stale","method":"signing_broker_sign","params":{"grant_rev":before,"message":"challenge"}}),
            json!({"v":1,"id":"oversize","method":"signing_broker_sign","params":{"grant_rev":rev,"message":"x".repeat(65537)}}),
        ].into_iter().map(|request| request.to_string()+"\n").collect::<String>();
        let serve = |host: &mut Host, requests: String| {
            let mut output = Vec::new();
            aw::headless::serve_stdio(host, std::io::Cursor::new(requests), &mut output, false)
                .unwrap();
            String::from_utf8(output)
                .unwrap()
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect::<Vec<serde_json::Value>>()
        };
        let frames = serve(&mut host, requests);
        assert_eq!(frames[0]["data"]["capabilities"]["agent_vault_set"], true);
        assert_eq!(
            frames[0]["data"]["capabilities"]["signing_broker_sign"],
            true
        );
        let frame = |id: &str| frames.iter().find(|frame| frame["id"] == id).unwrap();
        assert_eq!(frame("list")["data"]["items"], json!([]));
        assert_eq!(frame("metadata-list")["data"]["items"], json!([]));
        assert_eq!(frame("early")["type"], "error");
        assert_eq!(frame("override")["data"]["code"], "invalid_parameters");
        assert_eq!(frame("stale")["type"], "error");
        assert_eq!(frame("oversize")["type"], "error");
        let attached = frame("attach")["data"].clone();
        assert_eq!(attached, json!({"status":"applied","rev":rev}));
        let proof = sign(&port, rev).unwrap();
        let expected_tag = proof
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        assert_eq!(frame("sign")["data"], json!({"tag":expected_tag}));
        assert!(frames
            .iter()
            .any(|frame| frame["id"] == "sign" && frame["data"]["code"] == "duplicate_request_id"));
        assert_eq!(store.agent_get(&actor, &reference).unwrap().rev, rev);
        assert_eq!(host.agent.as_ref().unwrap().tool_specs().len(), 0);
        assert!(store
            .actor_queue_list(&actor, &session.id)
            .unwrap()
            .is_empty());
        assert_eq!(
            aw::headless::Driver::signing_broker_sign(&host, rev, b"challenge").unwrap(),
            proof
        );
        assert_eq!(set(&port, "attach", request.clone()).unwrap(), attached);
        let mut mismatch = request.clone();
        mismatch["ref"] = json!(reference);
        assert!(set(&port, "attach", mismatch).is_err());
        let metadata = list(&port);
        let redacted = json!([{"name":"signing","projection":"broker","grant_rev":rev,"status":"revalidation_required"}]);
        let visible = json!([{"name":"signing","projection":"broker","grant_rev":rev,"status":"revalidation_required",
            "entry":{"provider":provider,"entry":entry}}]);
        assert_eq!(metadata["items"], visible);
        assert_eq!(frame("approved-list")["data"], metadata);
        assert_eq!(
            serde_json::to_value(
                store
                    .agent_vault_list(&actor, &reference, |_, _| Ok(()))
                    .unwrap()
            )
            .unwrap(),
            redacted
        );
        for protected in [scope, &key_ref] {
            assert!(!metadata.to_string().contains(protected));
        }
        signing
            .registry
            .reader()
            .unwrap()
            .get(&signing.handle)
            .unwrap()
            .revoke(entry)
            .unwrap();
        assert!(sign(&port, rev).is_err());
        assert_eq!(list(&port)["items"], redacted);
        assert!(aw::headless::Driver::signing_broker_sign(&host, rev, b"challenge").is_err());
        assert_eq!(set(&port, "attach", request.clone()).unwrap(), attached);
        let mut fresh = request.clone();
        fresh["rev"] = json!(rev);
        assert!(set(&port, "withdrawn", fresh.clone()).is_err());
        assert_eq!(store.agent_get(&actor, &reference).unwrap().rev, rev);
        let other = store
            .fork(&actor, &session.id, "other", &branch.head)
            .unwrap();
        let info = store.agent_binding(&actor, &session.id, &other.id).unwrap();
        let other_ref = format!("{project}/a:{}", info.agent_handle);
        let old_handle = signing.handle.clone();
        drop((port, host, definitions, store));
        let (store, definitions) =
            sessions::open_sqlite_owner_with_definitions(&state_dir).unwrap();
        let rebound = open(&store, &other_ref).unwrap();
        assert_eq!(
            set(&rebound, "attach", request.clone()).unwrap(),
            json!({"status":"prior_invocation"})
        );
        assert_eq!(list(&rebound)["items"], json!([]));
        assert!(StdioVaultPort::open_configured(
            definitions.vault_providers(),
            state_port(&store, &actor, &other_ref),
            &binding,
            &root,
            Some(entry)
        )
        .is_err());
        let restarted = StdioVaultPort::open_configured(
            definitions.vault_providers(),
            state_port(&store, &actor, &reference),
            &binding,
            &root,
            Some(entry),
        )
        .unwrap();
        assert!(definitions
            .snapshot()
            .unwrap()
            .vault_provider(&old_handle)
            .is_err());
        let broker = restarted.broker().unwrap();
        assert_eq!(
            set(&restarted, "attach", request.clone()).unwrap(),
            attached
        );
        assert!(sign(&restarted, rev).is_err());
        assert!(broker.sign(rev, b"challenge").is_err());
        assert_eq!(list(&restarted)["items"], redacted);
        let reattached = set(&restarted, "regrant", fresh).unwrap();
        assert_eq!(reattached, json!({"status":"applied","rev":rev+1}));
        assert_eq!(sign(&restarted, rev + 1).unwrap(), proof);
        assert_eq!(broker.sign(rev + 1, b"challenge").unwrap(), proof);
        assert_eq!(
            list(&restarted)["items"][0]["entry"],
            json!({"provider":provider,"entry":entry})
        );
        let held = store
            .agent_admission(
                &actor,
                &reference,
                aw_store::AgentAdmission::Held,
                Some(rev + 1),
            )
            .unwrap();
        assert!(broker.sign(rev + 1, b"challenge").is_err());
        let reopened = store
            .agent_admission(
                &actor,
                &reference,
                aw_store::AgentAdmission::Open,
                Some(held.rev),
            )
            .unwrap();
        assert_eq!(broker.sign(rev + 1, b"challenge").unwrap(), proof);
        let remove = json!({"name":name,"binding":null,"rev":reopened.rev});
        // The maintenance host has no signing provider or broker, even
        // when its Agent has a live, independently approved binding.
        let mut maintenance = open_host(&store);
        maintenance.attach_rpc_actor_owner().unwrap();
        maintenance.attach_rpc_vault_maintenance().unwrap();
        assert!(maintenance
            .attach_rpc_signing_vault(definitions.vault_providers(), &root, Some(entry))
            .is_err());
        let offline = temp.0.join("provider-offline");
        std::fs::rename(&root, &offline).unwrap();
        let mut replacement = request.clone();
        replacement["rev"] = json!(reopened.rev);
        let requests = [
            json!({"v":1,"id":"bindings","method":"agent_vault_list","params":{}}),
            json!({"v":1,"id":"attach","method":"agent_vault_set","params":request}),
            json!({"v":1,"id":"replace","method":"agent_vault_set","params":replacement}),
            json!({"v":1,"id":"remove","method":"agent_vault_set","params":remove}),
        ]
        .into_iter()
        .map(|req| req.to_string() + "\n")
        .collect();
        let replies = serve(&mut maintenance, requests);
        let reply = |id: &str| replies.iter().find(|frame| frame["id"] == id).unwrap();
        assert_eq!(
            replies[0]["data"]["capabilities"]["signing_broker_sign"],
            false
        );
        assert_eq!(
            reply("bindings")["data"]["items"],
            json!([{
                "name":name, "projection":"broker", "grant_rev":rev+1, "status":"revalidation_required"
            }])
        );
        assert_eq!(reply("attach")["data"], attached);
        assert_eq!(reply("replace")["type"], "error");
        let removed = reply("remove")["data"].clone();
        assert!(!root.exists());
        std::fs::rename(&offline, &root).unwrap();
        let maintenance = maintenance.agent_vault_port.as_ref().unwrap();
        let removed_rev = reopened.rev + 1;
        assert_eq!(removed, json!({"status":"applied","rev":removed_rev}));
        assert_eq!(set(&restarted, "remove", remove.clone()).unwrap(), removed);
        assert!(sign(&restarted, rev + 1).is_err());
        assert!(broker.sign(rev + 1, b"challenge").is_err());
        assert_eq!(list(&restarted)["items"], json!([]));
        assert_eq!(keys.get(&key_ref).unwrap().as_slice(), &[67u8; 32]);
        let noop = json!({"name":name,"binding":null,"rev":removed_rev});
        assert_eq!(set(&restarted, "noop", noop.clone()).unwrap(), removed);
        assert_eq!(set(&restarted, "noop", noop).unwrap(), removed);
        assert!(set(
            &restarted,
            "noop",
            json!({"name":"other","binding":null,"rev":removed_rev})
        )
        .is_err());
        // Writer moves do not change Agent rev. Replay needs no writer;
        // even a return to this node must not revive the original port.
        let (local, remote_epoch) = transfer_fixture_writer(&store, &actor, &session.workspace_id);
        assert_eq!(set(maintenance, "remove", remove).unwrap(), removed);
        let mut next = request.clone();
        next["rev"] = json!(removed_rev);
        let mut missing = next.clone();
        missing["binding"]["entry"]["entry"] = json!("withdrawn");
        assert!(matches!(
            set(&restarted, "away", missing),
            Err(Error::Denied(
                "this AwNode does not own the current Workspace writer epoch"
            ))
        ));
        assert_eq!(
            set(&restarted, "attach", request.clone()).unwrap(),
            attached
        );
        store
            .failover_workspace_writer(
                &actor,
                None,
                &session.workspace_id,
                remote_epoch,
                &local,
                "fixture return",
            )
            .unwrap();
        assert!(matches!(
            set(&restarted, "stale-owner", next),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            set(
                maintenance,
                "stale-remove",
                json!({"name":name,"binding":null,"rev":removed_rev})
            ),
            Err(Error::Conflict(_))
        ));
        assert_eq!(set(&restarted, "attach", request).unwrap(), attached);
        assert_eq!(
            store.agent_get(&actor, &reference).unwrap().rev,
            removed_rev
        );
    }

    #[test]
    fn stdio_source_metadata_uses_current_store_authority_without_private_locators() {
        use aw::headless::{
            CheckpointCreatePort, CheckpointDeletePort, CheckpointReadPort, CheckpointRestorePort,
            SandboxPort,
        };
        use aw_agent_core::{
            CheckpointPolicy, DriverKey, SchemaSupport, SourceAccess, SourceBinding,
            SourceDriverRegistry, SourceDriverSchemas, SourceName,
        };
        use serde_json::json;

        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let temp = Temp(crate::test_support::temp_dir("source-metadata"));
        let state = temp.0.join("state");
        let root = temp.0.join("root");
        let layout = temp.0.join("protected-layout");
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(&layout).unwrap();
        let binding = |path: &std::path::Path| aw_store::SessionBinding {
            working_directory: path.to_owned(),
            tool_root: path.to_owned(),
            system_prompt: "fixture".into(),
            profile_hint: "fixture".into(),
            model_hint: "fixture".into(),
            destination_fingerprint: "0".repeat(64),
        };
        let actor = aw::PrincipalId::new("internal:fixture:metadata-owner").unwrap();
        struct FixtureSource;

        impl aw_agent_core::SourceDriverCompatibility for FixtureSource {
            fn validate_retained(
                &self,
                artifact: aw_agent_core::RetainedSourceArtifact<'_>,
            ) -> aw_agent_core::Result<()> {
                match artifact {
                    aw_agent_core::RetainedSourceArtifact::Binding(binding) => binding.validate(),
                    _ => Err(aw_agent_core::Error::Denied(
                        "fixture supports bindings only",
                    )),
                }
            }
        }

        let registry = SourceDriverRegistry::new();
        let driver = DriverKey::extension("private-provider", "private-driver").unwrap();
        let schema = SchemaSupport::new(1, 1).unwrap();
        registry
            .register(
                driver.clone(),
                SourceDriverSchemas {
                    binding: schema,
                    anchor: schema,
                    recovery: schema,
                },
                FixtureSource,
            )
            .unwrap();
        let store = SessionStore::open_with_sources(&state, registry, Default::default()).unwrap();
        let (session, branch) = store.create(&actor, "metadata", binding(&root)).unwrap();
        let writer_epoch = store
            .workspace_writer(&actor, None, &session.workspace_id)
            .unwrap()
            .writer_epoch;
        let info = store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap();
        let project = format!(
            "/d:{}/i:{}/p:{}",
            info.domain_handle, info.identity_handle, info.project_handle
        );
        let reference = format!("{project}/a:{}", info.agent_handle);
        let sandbox = store
            .sandbox_create_fresh_with_sources(
                &actor,
                &project,
                &binding(&layout),
                &[SourceBinding {
                    name: SourceName::new("dataset").unwrap(),
                    driver,
                    binding_schema: 1,
                    source_ref: "protected-source-reference".into(),
                    materialization: "protected-materialization".into(),
                    access: SourceAccess::ReadOnly,
                    checkpoint_policy: CheckpointPolicy::Required,
                }],
            )
            .unwrap();
        let sandbox_port = StdioSandboxPort {
            writer_epoch,
            store: store.clone(),
            caller: actor.clone(),
            current_agent_ref: reference.clone(),
            current_project_ref: project.clone(),
            source_metadata: None,
        };
        let snapshot = sandbox_port
            .apply("sandbox_get", json!({"ref": sandbox.canonical_ref}))
            .unwrap();
        let sources = sandbox_port
            .apply(
                "sandbox_sources_list",
                json!({"ref": sandbox.canonical_ref}),
            )
            .unwrap();
        assert_eq!(snapshot["sources"], sources["sources"]);
        assert_eq!(snapshot["source_count"], 1);
        assert_eq!(sources["sources"][0]["name"], "dataset");
        assert_eq!(sources["sources"][0]["access"], "ro");
        assert_eq!(sources["sources"][0]["kind"], "extension");
        let native = aw_host::Service::from_store(store.clone());
        let context =
            aw_host::CallContext::from_trusted_host(&actor, &reference, &project).unwrap();
        let exact = aw_control::SandboxRef::new(&sandbox.canonical_ref).unwrap();
        let metadata = native.sandboxes().get(&context, &exact).unwrap();
        assert_eq!(json!(metadata), snapshot);
        let missing = format!("{project}/a:missing");
        let stale = StdioSandboxPort {
            current_agent_ref: missing.clone(),
            ..sandbox_port.clone()
        };
        assert!(stale.apply("sandbox_list", json!({})).is_err());
        assert!(stale.apply("sandbox_get", json!({"ref": exact})).is_err());
        drop(stale);
        let encoded = snapshot.to_string();
        for protected in [
            "private-provider",
            "private-driver",
            "protected-source-reference",
            "protected-materialization",
            "protected-layout",
            "tool_root",
            "layout_digest",
        ] {
            assert!(!encoded.contains(protected));
        }
        // The optional v2 route needs no live Agent. Walk the same Store list,
        // including its final empty page, without projecting source metadata.
        {
            use aw_control::{
                Call, DescribeRequest, EffectState, ErrorCode, Method, Outcome, Request, RequestId,
                ResultValue,
            };
            let control = aw_host::Control::new(
                aw_host::Service::from_store(store.clone()),
                actor.clone(),
                reference.clone(),
                project.clone(),
                Arc::new(aw::agent_jobs::Router::new(store.clone(), actor.clone(), 8).unwrap()),
            )
            .unwrap();
            let list = |params| {
                Request::new(
                    RequestId::new("page").unwrap(),
                    Call::SandboxesList(serde_json::from_value(params).unwrap()),
                    None,
                )
                .unwrap()
            };
            let describe = |control: &aw_host::Control<aw::agent_jobs::Router>| {
                let request = Request::new(
                    RequestId::new("describe").unwrap(),
                    Call::SystemDescribe(DescribeRequest {}),
                    None,
                )
                .unwrap();
                let Outcome::Result(ResultValue::SystemDescribe(d)) =
                    control.dispatch(request).outcome
                else {
                    panic!("expected description")
                };
                d.capabilities.supports(Method::SandboxesList)
            };
            assert!(!describe(&control));
            assert!(
                matches!(control.dispatch(list(json!({}))).outcome, Outcome::Error(e) if e.code == ErrorCode::Unsupported && e.effect_state == EffectState::NotStarted)
            );
            let control = control.with_sandbox_list();
            assert!(describe(&control));
            let mut params = json!({"limit": 1});
            for (i, expected) in store
                .sandbox_list(&actor, &project, None, 64)
                .unwrap()
                .iter()
                .enumerate()
            {
                let Outcome::Result(ResultValue::SandboxesList(page)) =
                    control.dispatch(list(params.clone())).outcome
                else {
                    panic!("expected Sandbox page")
                };
                assert_eq!(page.items.len(), 1);
                let mut legacy = sandbox_snapshot_value(expected, false);
                let v1 = sandbox_port.apply("sandbox_list", params.clone()).unwrap();
                assert_eq!(v1["project"], project);
                assert_eq!(v1["items"], json!([legacy]));
                assert_eq!(v1["next_cursor"], json!(page.next_cursor));
                legacy["rev"] = json!(expected.rev.to_string());
                assert_eq!(serde_json::to_value(&page.items[0]).unwrap(), legacy);
                assert_eq!(page.items[0].source_count, i as u16); // root, then source-bearing Sandbox
                params["cursor"] = json!(page.next_cursor.unwrap());
            }
            let v1_end = sandbox_port.apply("sandbox_list", params.clone()).unwrap();
            let Outcome::Result(ResultValue::SandboxesList(end)) =
                control.dispatch(list(params)).outcome
            else {
                panic!("expected end page")
            };
            assert_eq!(
                v1_end,
                json!({"project": project, "items": [], "next_cursor": null})
            );
            assert!(end.items.is_empty() && end.next_cursor.is_none());
            let v1_wide = sandbox_port
                .apply("sandbox_list", json!({"limit": 256}))
                .unwrap();
            assert_eq!(v1_wide["items"].as_array().unwrap().len(), 2);
            for params in [
                json!({"project":"/d:d/i:i/p:other"}),
                json!({"cursor":"/d:d/i:i/p:other/s:0"}),
            ] {
                assert!(matches!(
                    sandbox_port.apply("sandbox_list", params.clone()),
                    Err(Error::Denied(_))
                ));
                assert!(
                    matches!(control.dispatch(list(params)).outcome, Outcome::Error(e) if e.code == ErrorCode::PermissionDenied && e.effect_state == EffectState::NotStarted)
                );
            }
        }
        // Real history-only checkpoints use the original history publication
        // and ACL owner; reads must not create or materialize anything.
        let first = store
            .checkpoint_create_history_only(
                &actor,
                &reference,
                Some("first"),
                "host:metadata-first",
            )
            .unwrap();
        let second = store
            .checkpoint_create_history_only(
                &actor,
                &reference,
                Some("second"),
                "host:metadata-second",
            )
            .unwrap();
        let port = StdioAgentStatePort {
            writer_epoch,
            store: store.clone(),
            caller: actor.clone(),
            current_agent_ref: reference.clone(),
            current_project_ref: project.clone(),
            source_metadata: None,
        };
        let page = CheckpointReadPort::apply(&port, "checkpoint_list", json!({"limit":1})).unwrap();
        let next = page["next_cursor"].as_str().unwrap();
        assert_eq!(page["items"][0]["id"], next);
        let next_page = CheckpointReadPort::apply(
            &port,
            "checkpoint_list",
            json!({"ref":".","limit":1,"cursor":next}),
        )
        .unwrap();
        assert_ne!(next_page["items"][0]["id"], next);
        let read =
            CheckpointReadPort::apply(&port, "checkpoint_get", json!({"id":first.id})).unwrap();
        let metadata = native.checkpoints().get(&context, &first.id).unwrap();
        assert_eq!(json!(metadata), read);
        assert!(read.get("created_by").is_none());
        // Close is count-only even with named, protected sources. Replay
        // never repeats the CAS, but it still needs a visible origin.
        let close = json!({"ref":exact,"rev":sandbox.rev});
        let stale_port = StdioSandboxPort {
            current_agent_ref: missing.clone(),
            ..sandbox_port.clone()
        };
        assert!(stale_port.close("logical-close", close.clone()).is_err());
        assert!(native
            .sandboxes()
            .close_keyed(&context, "unbound", &exact, Some(sandbox.rev))
            .is_err());
        let bound = sandbox_port.context().unwrap();
        assert!(matches!(
            native
                .sandboxes()
                .close_keyed(&bound, "stale-cas", &exact, Some(sandbox.rev + 1)),
            Err(Error::Conflict(_))
        ));
        let closed = native
            .sandboxes()
            .close_keyed(
                &bound,
                "rpc:stdio:sandbox-close:logical-close",
                &exact,
                Some(sandbox.rev),
            )
            .unwrap()
            .unwrap();
        assert_eq!(closed.rev, sandbox.rev + 1);
        assert_eq!(closed.source_count, 1);
        assert!(closed.sources.is_none());
        assert_eq!(
            sandbox_port.close("logical-close", close.clone()).unwrap(),
            json!(closed)
        );
        assert!(sandbox_port
            .close("logical-close", json!({"ref":exact}))
            .is_err());
        assert_eq!(
            stale_port.close("logical-close", close).unwrap(),
            json!({"status":"prior_invocation"})
        );
        assert!(layout.is_dir());
        drop(stale_port);
        let stale = StdioAgentStatePort {
            current_agent_ref: missing,
            ..port.clone()
        };
        assert!(
            CheckpointReadPort::apply(&stale, "checkpoint_get", json!({"id":first.id})).is_err()
        );
        assert!(
            CheckpointReadPort::apply(&stale, "checkpoint_list", json!({"ref":reference})).is_err()
        );
        drop(stale);
        drop(native);
        assert_eq!(read["history_head"], first.history_head);
        assert_eq!(read["source_coverage"], "none");
        assert_eq!(read["sources"], json!([]));
        let included = CheckpointReadPort::apply(
            &port,
            "checkpoint_get",
            json!({"id":first.id,"include":["raw","aw.source_metadata"]}),
        )
        .unwrap();
        assert_eq!(
            included["extensions"]["raw"],
            json!({"status":"error","code":"unknown"})
        );
        assert_eq!(
            included["extensions"]["aw.source_metadata"],
            json!({"status":"error","code":"denied"})
        );
        let mut core = included;
        core.as_object_mut().unwrap().remove("extensions");
        assert_eq!(core, read);
        // Unrelated Store caller and cross-Project redirects remain denied.
        let denied = StdioAgentStatePort {
            writer_epoch,
            store: store.clone(),
            caller: aw::PrincipalId::new("internal:fixture:metadata-outsider").unwrap(),
            current_agent_ref: reference.clone(),
            current_project_ref: project.clone(),
            source_metadata: None,
        };
        assert!(
            CheckpointReadPort::apply(&denied, "checkpoint_get", json!({"id":first.id})).is_err()
        );
        assert!(CheckpointReadPort::apply(&denied, "checkpoint_list", json!({})).is_err());
        let foreign_project = StdioAgentStatePort {
            writer_epoch,
            store: store.clone(),
            caller: actor.clone(),
            current_agent_ref: "/d:d/i:i/p:other/a:0".into(),
            current_project_ref: "/d:d/i:i/p:other".into(),
            source_metadata: None,
        };
        assert!(CheckpointReadPort::apply(
            &foreign_project,
            "checkpoint_get",
            json!({"id":first.id})
        )
        .is_err());
        // Current Project and Manage authority are required for a new request.
        let delete = json!({"id":second.id});
        assert!(denied.delete("denied-delete", delete.clone()).is_err());
        assert!(foreign_project
            .delete("foreign-delete", delete.clone())
            .is_err());
        let before = store.agent_get(&actor, &port.current_agent_ref).unwrap();
        assert_eq!(
            port.delete("retire-second", delete.clone()).unwrap(),
            json!({"status":"retired"})
        );
        assert_eq!(
            port.delete("retire-second", delete.clone()).unwrap(),
            json!({"status":"retired"})
        );
        assert_eq!(
            foreign_project
                .delete("retire-second", delete.clone())
                .unwrap(),
            json!({"status":"prior_invocation"})
        );
        assert!(port
            .delete("retire-second", json!({"id":first.id}))
            .is_err());
        assert_eq!(
            port.delete("retire-again", delete).unwrap(),
            json!({"status":"retired"})
        );
        assert!(port.delete("retire-again", json!({"id":first.id})).is_err());
        assert_eq!(
            store.agent_get(&actor, &port.current_agent_ref).unwrap(),
            before
        );
        assert_eq!(
            CheckpointReadPort::apply(&port, "checkpoint_get", json!({"id":second.id})).unwrap()
                ["lifecycle"],
            "retired"
        );
        assert_eq!(
            CheckpointReadPort::apply(&port, "checkpoint_list", json!({})).unwrap()["items"]
                .as_array()
                .unwrap()
                .len(),
            1
        );

        // Explicitly enabled constructor uses the original durable owner.
        let before_rev = store
            .agent_get(&actor, &port.current_agent_ref)
            .unwrap()
            .rev;
        let request = json!({"sources":"none", "note":"host history checkpoint"});
        let created = port.create("history-create", request.clone()).unwrap();
        assert_eq!(created["source_coverage"], "none");
        assert_eq!(created["source_agent_ref"], port.current_agent_ref);
        assert_eq!(
            port.create("history-create", request.clone()).unwrap(),
            created
        );
        assert!(port
            .create(
                "history-create",
                json!({"sources":"auto", "note":"host history checkpoint"})
            )
            .is_err());
        assert!(port
            .create("selected-capture", json!({"sources":["dataset"]}))
            .is_err());
        let auto = port.create("empty-auto", json!({})).unwrap();
        assert_eq!(auto["source_coverage"], "auto_all_required");
        assert_eq!(auto["sources"], json!([]));
        assert_eq!(
            store
                .agent_get(&actor, &port.current_agent_ref)
                .unwrap()
                .rev,
            before_rev
        );
        assert!(denied.create("denied", json!({"sources":"none"})).is_err());
        assert!(foreign_project
            .create("history-create", request.clone())
            .is_err());
        // The independently approved empty baseline is a host input, not
        // a caller locator or a second restore constructor.
        let restore_root = temp.0.join("restore-baseline");
        let restore_request = json!({"id":created["id"],"title":"Restored history"});
        let restored = {
            let restore_port = |destination: PathBuf| StdioCheckpointRestorePort {
                baseline: aw_host::checkpoint_baseline::EmptyCheckpointRestore::from_trusted_host(
                    store.clone(),
                    actor.clone(),
                    project.clone(),
                    binding(&root),
                    destination,
                ),
            };
            let restore = restore_port(restore_root.clone());
            // View authorizes metadata, not a proposed audience. Report the
            // Store denial before even probing this (nonexistent) host root.
            let owner_ref = format!("/d:{}/i:{}", info.domain_handle, info.identity_handle);
            assert!(matches!(
                restore.restore(
                    "denied-audience",
                    json!({"id":created["id"],"access":[{"principal":owner_ref,"permissions":["view"]}]}),
                ),
                Err(Error::Denied("Agent owner access is implicit"))
            ));
            assert!(restore
                .restore("history-restore", restore_request.clone())
                .is_err());
            assert!(!restore_root.exists());
            aw_platform::ensure_private_dir(&restore_root).unwrap();
            std::fs::write(restore_root.join("existing"), b"preserve").unwrap();
            assert!(restore
                .restore("history-restore", restore_request.clone())
                .is_err());
            assert_eq!(
                std::fs::read(restore_root.join("existing")).unwrap(),
                b"preserve"
            );
            std::fs::remove_file(restore_root.join("existing")).unwrap();
            assert!(restore_port(root.clone())
                .restore("overlap", restore_request.clone())
                .is_err());
            assert!(restore
                .restore("task-restore", json!({"id":created["id"],"task":""}))
                .is_err());
            assert!(restore
                .restore(
                    "foreign-restore",
                    json!({"id":created["id"],"project":"/d:d/i:i/p:other"})
                )
                .is_err());
            let restored = restore
                .restore("history-restore", restore_request.clone())
                .unwrap();
            assert_eq!(restored["source_coverage"], "none");
            // The original history constructor creates a new local root
            // over the retained immutable history base, not the old head.
            assert_ne!(restored["agent"]["history_head"], created["history_head"]);
            assert!(restored["agent"]["history_content_digest"]
                .as_str()
                .is_some());
            assert_ne!(restored["agent"]["ref"], port.current_agent_ref);
            assert_ne!(restored["sandbox"], sandbox.canonical_ref);
            let target = store
                .sandbox_get(&actor, restored["sandbox"].as_str().unwrap())
                .unwrap();
            assert_eq!(target.tool_root, restore_root);
            assert!(target.sources.is_empty());
            assert!(restore
                .restore("another-restore", restore_request.clone())
                .is_err());
            assert!(restore
                .restore(
                    "history-restore",
                    json!({"id":created["id"],"title":"different"})
                )
                .is_err());
            restored
        };
        // A new current Agent must not retarget a previously consumed '.'
        // request. Use an actual branch, then reopen the durable Store owner.
        let other = store
            .fork(&actor, &session.id, "other", &branch.head)
            .unwrap();
        let other_info = store.agent_binding(&actor, &session.id, &other.id).unwrap();
        let other_ref = format!("{project}/a:{}", other_info.agent_handle);
        assert_ne!(other_ref, port.current_agent_ref);
        let original_ref = port.current_agent_ref.clone();
        drop(port);
        drop(denied);
        drop(foreign_project);
        drop(sandbox_port);
        drop(store);
        let store = SessionStore::open(&state).unwrap();
        let rebound = StdioAgentStatePort {
            writer_epoch,
            store: store.clone(),
            caller: actor.clone(),
            current_agent_ref: other_ref,
            current_project_ref: project.clone(),
            source_metadata: None,
        };
        assert_eq!(
            rebound
                .delete("retire-second", json!({"id":second.id}))
                .unwrap(),
            json!({"status":"retired"})
        );
        assert!(rebound
            .delete("retire-second", json!({"id":first.id}))
            .is_err());
        assert_eq!(
            rebound.create("history-create", request.clone()).unwrap(),
            created
        );
        assert!(rebound
            .create(
                "history-create",
                json!({"ref":original_ref,"sources":"none","note":"host history checkpoint"})
            )
            .is_err());
        assert!(
            CheckpointReadPort::apply(&rebound, "checkpoint_list", json!({})).unwrap()["items"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        // A previous Actor cannot borrow the writer that returns to this node.
        let (local, remote_epoch) = transfer_fixture_writer(&store, &actor, &session.workspace_id);
        assert_eq!(
            rebound
                .delete("retire-second", json!({"id":second.id}))
                .unwrap(),
            json!({"status":"retired"})
        );
        let next = json!({"id":created["id"]});
        assert!(matches!(
            rebound.delete("retire-history", next.clone()),
            Err(Error::Denied(
                "this AwNode does not own the current Workspace writer epoch"
            ))
        ));
        store
            .failover_workspace_writer(
                &actor,
                None,
                &session.workspace_id,
                remote_epoch,
                &local,
                "fixture return",
            )
            .unwrap();
        assert!(matches!(
            rebound.create("fresh-history", request.clone()),
            Err(Error::Conflict(reason)) if reason.starts_with("Workspace writer epoch changed")
        ));
        assert!(matches!(
            rebound.delete("retire-history", next),
            Err(Error::Conflict(_))
        ));
        assert_eq!(
            rebound
                .delete("retire-second", json!({"id":second.id}))
                .unwrap(),
            json!({"status":"retired"})
        );
        // Native retries share the stdio receipts across reopen, a different
        // current Agent and writer turnover. A fresh acknowledgement is fenced.
        let service = aw_host::Service::from_store(store.clone());
        let context = rebound.context().unwrap();
        let checkpoints = service.checkpoints();
        let history = checkpoints
            .create_history_keyed(
                &context,
                "rpc:stdio:checkpoint:history-create",
                ".",
                aw_agent_core::SourceCoverage::None,
                Some("host history checkpoint"),
            )
            .unwrap();
        assert_eq!(json!(history), created);
        assert_eq!(
            checkpoints
                .delete_keyed(
                    &context,
                    "rpc:stdio:checkpoint-delete:retire-second",
                    &second.id,
                )
                .unwrap(),
            aw_store::CheckpointDeleteOutcome::Retired
        );
        let close = |id, rev| service.sandboxes().close_keyed(&context, id, &exact, rev);
        let prior = close("rpc:stdio:sandbox-close:logical-close", Some(sandbox.rev))
            .unwrap()
            .unwrap();
        assert_eq!(prior.rev, closed.rev);
        assert!(matches!(close("new-ack", None),
            Err(Error::Conflict(reason)) if reason.starts_with("Workspace writer epoch changed")));
        store
            .checkpoint_delete(&actor, created["id"].as_str().unwrap())
            .unwrap();
        let retired = rebound.create("history-create", request).unwrap();
        assert_eq!(retired["id"], created["id"]);
        assert_eq!(retired["lifecycle"], "retired");
        // Exact replay remains a read of the original receipt even after
        // source retirement and disappearance of the configured layout.
        std::fs::remove_dir(&restore_root).unwrap();
        let restore = StdioCheckpointRestorePort {
            baseline: aw_host::checkpoint_baseline::EmptyCheckpointRestore::from_trusted_host(
                store.clone(),
                actor.clone(),
                project,
                binding(&root),
                restore_root.clone(),
            )
            .with_writer_epoch(writer_epoch),
        };
        assert_eq!(
            restore.restore("history-restore", restore_request).unwrap(),
            restored
        );
        assert!(!restore_root.exists());
    }

    #[test]
    fn root_defaults_to_agent_and_accepts_all_agent_tui_modes() {
        let cli = parse(&["aw"]);
        assert!(cli.command.is_none());
        assert_eq!(cli.run.mode, AppModeArg::Agent);
        assert!(cli.run.tui_mode.is_none());

        for (value, expected) in [
            ("compat", TuiModeArg::Compat),
            ("scrollback", TuiModeArg::Scrollback),
            ("inline", TuiModeArg::Inline),
            ("fullscreen", TuiModeArg::Fullscreen),
        ] {
            let cli = parse(&["aw", "--tui-mode", value]);
            assert_eq!(cli.run.tui_mode, Some(expected));
        }

        let cli = parse(&["aw", "--mode", "workspace"]);
        assert_eq!(cli.run.mode, AppModeArg::Workspace);
    }

    #[test]
    fn workspace_and_w_open_the_workspace_application_without_open_subcommand() {
        for command in ["workspace", "w"] {
            let cli = parse(&["aw", command]);
            assert!(matches!(
                cli.command,
                Some(TopCommand::Workspace { command: None })
            ));
        }
    }

    #[test]
    fn web_listen_defaults_omitted_fields_but_preserves_port_zero() {
        for (value, expected) in [
            ("0.0.0.0", "0.0.0.0:8787"),
            ("0.0.0.0:0", "0.0.0.0:0"),
            ("192.0.2.1:14000", "192.0.2.1:14000"),
            (":0", "127.0.0.1:0"),
            ("localhost:1234", "127.0.0.1:1234"),
            ("::1", "[::1]:8787"),
            ("[::]", "[::]:8787"),
            ("[::]:0", "[::]:0"),
        ] {
            assert_eq!(parse_web_listen(value).unwrap(), expected.parse().unwrap());
        }
        for invalid in ["", "http://127.0.0.1", "127.0.0.1:", ":65536", "0.0.0.0:-1"] {
            assert!(parse_web_listen(invalid).is_err(), "{invalid}");
        }
    }

    #[cfg(feature = "web")]
    #[test]
    fn standalone_web_defaults_respect_explicit_overrides() {
        let Some(TopCommand::Web { args }) = cli_taxonomy::parse::<Cli>([
            "aw", "web", "--web-workspace=false", "--web-allow-terminals=false",
            "--web-listen", "0.0.0.0:0",
        ]).command else { panic!("expected web"); };
        let mut run = args.into_run();
        let saved = config::WebConfig {
            mode: Some("trusted".into()), listen: Some("100.100.10.2".into()),
            tailscale_cert: true, workspace: Some(true), allow_terminals: true,
            ..Default::default()
        };
        run.apply_web_defaults(&saved).unwrap();
        let merged = run.web_defaults().unwrap();
        assert!(merged.tailscale_cert);
        assert_eq!(merged.listen.as_deref(), Some("0.0.0.0:0"));
        assert_eq!(merged.workspace, Some(false));
        assert!(!merged.allow_terminals);

        let Some(TopCommand::Web { args }) = cli_taxonomy::parse::<Cli>([
            "aw", "web", "--web-listen", "0.0.0.0",
        ]).command else { panic!("expected web"); };
        let mut shifted = args.into_run();
        shifted.apply_web_defaults(&saved).unwrap();
        assert_eq!(shifted.web_workspace, None);
        assert_ne!(shifted.allow_web_terminals, Some(true));
    }

    #[cfg(feature = "web")]
    #[test]
    fn child_placement_requires_the_constructor_and_preserves_grant_order() {
        let mut command = cli_taxonomy::command_tree::<Cli>();
        assert!(command
            .try_get_matches_from_mut(["aw", "--subagent-execution=process"])
            .is_err());
        let args = cli_taxonomy::parse::<Cli>([
            "aw",
            "--subagent-enabled",
            "--subagent-execution=process",
            "--subagent-execution=in-process",
        ])
        .run
        .into_run();
        assert_eq!(
            args.subagent_execution,
            [SessionExecution::Process, SessionExecution::InProcess]
        );
        assert_eq!(args.session_execution, SessionExecution::InProcess);
    }

    #[cfg(feature = "web")]
    #[test]
    fn session_execution_is_a_server_launch_option() {
        let Some(TopCommand::Web { args }) = cli_taxonomy::parse::<Cli>([
            "aw",
            "web",
            "--session-resources",
            "small",
            "--resource-profile",
            "small=memory-max=1GiB,cpu-quota=50%",
        ])
        .command
        else {
            panic!("web command")
        };
        let mut settings = args.into_run().session_limits;
        assert_eq!(settings.resolve().unwrap().unwrap().cpu_quota, Some(50));
        assert!(SessionExecution::InProcess.executor(&settings).is_err());
        settings.resource_profile.push("small=tasks-max=10".into());
        assert!(settings.resolve().is_err());
        assert_eq!(
            parse(&["aw"]).run.into_run().session_execution,
            SessionExecution::InProcess
        );
        for role in ["agent", "serve", "web"] {
            let mode = |args: &[&str]| match parse(args).command {
                Some(TopCommand::Agent {
                    args,
                    command: None,
                }) => args.into_run().session_execution,
                Some(TopCommand::Web { args }) => args.into_run().session_execution,
                _ => panic!("expected server launch"),
            };
            assert_eq!(mode(&["aw", role]), SessionExecution::Process);
            assert_eq!(
                mode(&["aw", role, "--session-execution", "in-process"]),
                SessionExecution::InProcess,
            );
            assert_eq!(
                mode(&["aw", role, "--session-execution", "sandboxed-process"]),
                SessionExecution::SandboxedProcess,
            );
        }
    }

    #[cfg(feature = "web")]
    #[test]
    fn web_mode_respects_listener_and_owner_boundaries() {
        let local = parse_web_listen("[::1]:0").unwrap();
        let network = parse_web_listen("0.0.0.0:0").unwrap();
        let mode = |value: &str| {
            let Some(TopCommand::Web { args }) = parse(&["aw", "web", "--web-mode", value]).command else {
                panic!("expected web");
            };
            args.into_run().web_mode.unwrap()
        };
        let auto = mode("auto");
        assert_eq!(auto, WebModeArg::default());
        assert!(auto.local_settings(local, false).unwrap());
        assert!(!auto.local_settings(network, false).unwrap());
        assert!(!auto.local_settings(local, true).unwrap());

        let forced = mode("local");
        assert!(forced.local_settings(local, false).unwrap());
        assert!(forced.local_settings(network, false).unwrap());
        assert!(forced.local_settings(local, true).is_err());
        assert!(!mode("paired").local_settings(local, false).unwrap());
        let trusted = mode("trusted");
        assert!(trusted.local_settings(network, false).unwrap());
        assert!(trusted.local_settings(local, true).is_err());
    }

    #[cfg(feature = "web")]
    #[test]
    fn web_listener_and_browser_origin_are_independent_optional_inputs() {
        for mode in ["web", "agent"] {
            let cli = cli_taxonomy::parse::<Cli>([
                "aw",
                mode,
                "--web-listen",
                "0.0.0.0:0",
                "--web-browser-origin",
                "auto",
                "--web-browser-origin=http://lab.example:0",
            ]);
            let options = match cli.command {
                Some(TopCommand::Web { args }) => args.web_options,
                Some(TopCommand::Agent {
                    args,
                    command: None,
                }) => args.web_options,
                _ => panic!("web options must remain typed inputs"),
            };
            assert_eq!(options.listen, Some("0.0.0.0:0".parse().unwrap()));
            assert_eq!(options.browser_origin, ["auto", "http://lab.example:0"]);
        }

        let Some(TopCommand::Web { args }) = parse(&["aw", "web"]).command else {
            panic!("expected web");
        };
        assert!(args.web_options.web_mode.is_none());
        assert!(args.web_options.listen.is_none());
        assert!(args.web_options.browser_origin.is_empty());
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    #[test]
    fn web_remote_target_configs_are_repeatable_owner_private_paths() {
        let cli = parse(&[
            "aw",
            "web",
            "--web-remote-target",
            "/private/remote-a.json",
            "--web-remote-target",
            "/private/remote-b.json",
        ]);
        match cli.command {
            Some(TopCommand::Web { args }) => {
                assert_eq!(
                    args.web_options.web_remote_targets,
                    vec![
                        PathBuf::from("/private/remote-a.json"),
                        PathBuf::from("/private/remote-b.json"),
                    ]
                );
            }
            _ => panic!("web remote target configs must remain typed web-owner inputs"),
        }
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    #[test]
    fn remote_workspace_server_opt_ins_are_explicit_and_typed() {
        let cli = parse(&[
            "aw",
            "net",
            "identity-auth-serve",
            "node_requester",
            "dom_fixture",
            "--room",
            "ab",
            "--rendezvous",
            "127.0.0.1:40000",
            "--remote-view-max-ttl",
            "600",
            "--remote-view-grant",
            "files",
            "--remote-view-grant",
            "git",
        ]);
        match cli.command {
            Some(TopCommand::Net {
                command:
                    resources_cli::NetCommand::IdentityAuthServe {
                        remote_view_max_ttl,
                        remote_view_grant,
                        ..
                    },
            }) => {
                assert_eq!(remote_view_max_ttl, Some(600));
                assert_eq!(
                    remote_view_grant,
                    vec![
                        resources_cli::RemoteViewGrantArg::Files,
                        resources_cli::RemoteViewGrantArg::Git,
                    ]
                );
            }
            _ => panic!("identity auth serve must retain explicit remote-view grant policy"),
        }

        let cli = parse(&[
            "aw",
            "net",
            "machine-service-serve",
            "node_requester",
            "--room",
            "ab",
            "--rendezvous",
            "127.0.0.1:40000",
            "--grant",
            "identity-authenticate",
            "--grant",
            "file-read",
            "--remote-view-workspace",
            "ws_fixture",
            "--root",
            "/tmp",
        ]);
        match cli.command {
            Some(TopCommand::Net {
                command:
                    resources_cli::NetCommand::MachineServiceServe {
                        remote_view_workspace,
                        grant,
                        ..
                    },
            }) => {
                assert_eq!(remote_view_workspace.as_deref(), Some("ws_fixture"));
                assert!(grant.iter().any(|value| value == "identity-authenticate"));
                assert!(grant.iter().any(|value| value == "file-read"));
            }
            _ => panic!("Machine service must retain exact remote-view Workspace binding"),
        }
    }

    #[test]
    fn named_workspace_open_and_resource_subcommands_remain_typed() {
        let cli = parse(&["aw", "workspace", "open", "local"]);
        assert!(matches!(
            cli.command,
            Some(TopCommand::Workspace {
                command: Some(resources_cli::WorkspaceCommand::Open { .. })
            })
        ));
        let cli = parse(&["aw", "workspace", "list"]);
        assert!(matches!(
            cli.command,
            Some(TopCommand::Workspace {
                command: Some(resources_cli::WorkspaceCommand::List { .. })
            })
        ));
    }
}

#[cfg(all(test, feature = "pipelines", feature = "routing"))]
#[test]
fn historical_workflow_cli_exposes_only_list_and_show() {
    use clap::Command;

    for group in [
        resources_cli::TeamTemplateCommand::augment_subcommands(Command::new("team-template")),
        resources_cli::ReviewCommand::augment_subcommands(Command::new("review")),
    ] {
        let verbs: Vec<_> = group.get_subcommands().map(Command::get_name).collect();
        assert_eq!(verbs, ["list", "show"]);
    }
}

#[cfg(test)]
#[test]
fn r14_original_command_tree_inventory() {
    if std::env::var_os("AW_R14_INVENTORY").is_some() {
        use clap::CommandFactory;
        std::thread::Builder::new()
            .stack_size(32 * 1024 * 1024)
            .spawn(|| {
                let original = cli_taxonomy::schema(Cli::command());
                println!(
                    "R14_INVENTORY_JSON={}",
                    serde_json::to_string(&original).unwrap()
                );
            })
            .unwrap()
            .join()
            .unwrap();
    }
}

#[cfg(all(test, feature = "workspace", unix))]
#[test]
fn native_workspace_attach_is_a_distinct_typed_command_not_a_new_agent() {
    let cli = cli_taxonomy::parse::<Cli>([
        "aw",
        "workspace",
        "attach",
        "/tmp/synthetic-native-owner/invite",
    ]);
    match cli.command {
        Some(TopCommand::Workspace {
            command: Some(resources_cli::WorkspaceCommand::Attach { invite }),
        }) => assert_eq!(invite, PathBuf::from("/tmp/synthetic-native-owner/invite")),
        _ => panic!("attaching a native PTY must not construct an Agent or Workspace owner"),
    }
}

#[cfg(all(test, feature = "workspace", unix))]
#[test]
fn persistent_terminal_cli_is_typed_and_explicit() {
    use resources_cli::PersistentTerminalCommand as Persistent;
    let args = [
        [
            "aw",
            "workspace",
            "persistent",
            "start",
            "/tmp/synthetic-root",
            "/bin/bash",
        ],
        [
            "aw",
            "workspace",
            "persistent",
            "serve",
            "/tmp/synthetic-root",
            "/bin/bash",
        ],
    ];
    for input in args {
        let mut words = input.to_vec();
        if words[3] == "serve" {
            words.push("/tmp/synthetic-owner");
        }
        let parsed = cli_taxonomy::parse::<Cli>(words);
        match parsed.command {
            Some(TopCommand::Workspace {
                command: Some(resources_cli::WorkspaceCommand::Persistent { command }),
            }) => match command {
                Persistent::Start { root, shell }
                    if root == std::path::Path::new("/tmp/synthetic-root")
                        && shell == std::path::Path::new("/bin/bash") => {}
                Persistent::Serve {
                    root,
                    shell,
                    directory,
                } if root == std::path::Path::new("/tmp/synthetic-root")
                    && shell == std::path::Path::new("/bin/bash")
                    && directory == std::path::Path::new("/tmp/synthetic-owner") => {}
                _ => panic!("persistent owner CLI must carry explicit root/shell/endpoint"),
            },
            _ => panic!("persistent owner CLI must not activate an Agent"),
        }
    }
    let parsed = cli_taxonomy::parse::<Cli>([
        "aw",
        "workspace",
        "persistent",
        "stop",
        "/tmp/synthetic-owner/invite",
    ]);
    assert!(matches!(
        parsed.command,
        Some(TopCommand::Workspace {
            command: Some(resources_cli::WorkspaceCommand::Persistent {
                command: Persistent::Stop { .. },
            }),
        })
    ));
}

#[cfg(test)]
#[test]
fn startup_retry_requires_explicit_tools_off_and_no_other_action() {
    let mut command = cli_taxonomy::normalize(cli_taxonomy::command_tree::<Cli>());
    let mut check = |extra: &[&str]| {
        let args = ["aw", "--agent-recover-due", "--agent-ref", "/d:d/i:i/p:p/a:a"];
        let matches = command
            .try_get_matches_from_mut(args.into_iter().chain(extra.iter().copied()))?;
        check_cli_matches(&command, &matches)
    };
    assert!(check(&[]).is_err()); // The default off is not consent.
    assert!(check(&["--tools-mode", "read-only"]).is_err());
    check(&["--tools-mode=off", "--tui-mode", "compat", "--state-backend", "sqlite"]).unwrap();
    for extra in [
        "/new",
        "--output-print",
        "--ui-mode=workspace",
        "--tools-allow=events_read",
        "--mcp-stdio=fixture=/fixture",
        "--resources-template=fixture",
        "--web-open",
        #[cfg(feature = "routing")]
        "--route-lineage=main",
    ] {
        assert!(check(&["--tools-mode=off", extra]).is_err(), "{extra}");
    }
    assert!(command
        .try_get_matches_from_mut(["aw", "--agent-recover-due", "--tools-mode", "off"])
        .is_err());
}

#[cfg(test)]
#[test]
fn r14_full_cli_parses_and_exports_from_small_outer_stack() {
    let output = std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(|| {
            let cli = cli_taxonomy::parse::<Cli>([
                "aw",
                "--state-memory-only",
                "--provider-profile",
                "llama",
                "--model-id",
                "mock",
                "--output-print",
                "Hello",
            ]);
            assert!(cli.command.is_none());
            assert!(cli.run.print);
            let reference = "/d:domain/i:owner/p:project/a:other";
            let local = cli_taxonomy::parse::<Cli>(["aw", "--agent-ref", reference]);
            assert_eq!(local.run.into_run().agent_ref.unwrap().as_str(), reference);
            for role in ["agent", "serve"] {
                let selected = cli_taxonomy::parse::<Cli>(["aw", role, "--agent-ref", reference]);
                let Some(TopCommand::Agent {
                    command: None,
                    args,
                }) = selected.command
                else {
                    panic!("expected long-lived Agent owner");
                };
                assert_eq!(args.into_run().agent_ref.unwrap().as_str(), reference);
                let owner = cli_taxonomy::parse::<Cli>(["aw", role, "--session-id", "fixture"]);
                assert!(
                    matches!(owner.command, Some(TopCommand::Agent { command: None, args })
                    if args.target.session.as_deref() == Some("fixture"))
                );
            }
            let cli = cli_taxonomy::parse::<Cli>([
                "aw",
                "rpc",
                "--agent-stdio",
                "--agent-actor-owner",
                "--session-id",
                "fixture-session",
                "--agent-vault-maintenance",
            ]);
            assert!(matches!(cli.command, Some(TopCommand::Rpc { args })
                if args.rpc_vault_maintenance && args.rpc_signing_vault_root.is_none()));
            #[cfg(feature = "mcp-server")]
            for (flags, expected) in [
                (&[][..], aw_mcp::server::ExportProfile::Work),
                (
                    &["--mcp-profile", "work"][..],
                    aw_mcp::server::ExportProfile::Work,
                ),
                (
                    &["--mcp-profile", "harness"][..],
                    aw_mcp::server::ExportProfile::Harness,
                ),
                (
                    &[
                        "--mcp-profile",
                        "authoring",
                        "--tools-mode",
                        "read-only",
                        "--tools-allow",
                        "read,batch,jobs_read",
                    ][..],
                    aw_mcp::server::ExportProfile::Authoring,
                ),
                (
                    &["--mcp-profile", "inspect"][..],
                    aw_mcp::server::ExportProfile::Inspect,
                ),
            ] {
                let selector = if flags.is_empty() {
                    ["--session-id", "fixture-session"]
                } else {
                    ["--agent-ref", reference]
                };
                let cli = cli_taxonomy::parse::<Cli>(
                    ["aw", "mcp", "serve", "--stdio"]
                        .into_iter()
                        .chain(selector)
                        .chain(flags.iter().copied()),
                );
                let Some(TopCommand::Mcp {
                    action: Some(mcp_cli::Action::Serve(args)),
                    ..
                }) = cli.command
                else {
                    panic!("MCP serving must use the explicit server command");
                };
                let run = args.into_run().unwrap();
                assert_eq!(run.mcp_profile, Some(expected));
                assert!(!run.rpc_stdio);
                if expected == aw_mcp::server::ExportProfile::Authoring {
                    assert_eq!(run.tools, aw::ToolMode::ReadOnly);
                    assert_eq!(run.tool_allow, ["read", "batch", "jobs_read"]);
                } else {
                    assert_eq!(run.tools, aw::ToolMode::Off);
                }
                if flags.is_empty() {
                    assert!(run.agent_ref.is_none());
                    assert_eq!(run.session.as_deref(), Some("fixture-session"));
                } else {
                    assert_eq!(run.agent_ref.unwrap().as_str(), reference);
                    assert!(run.session.is_none());
                }
                assert_eq!(run.parallel_graph_limit, 1);
            }
            let cmd = cli_taxonomy::command_tree::<Cli>();
            let mut command_paths = Vec::new();
            cli_taxonomy::command_paths(&cmd, "aw".into(), &mut command_paths);
            // schema() already compares every exported flag with its original typed argument.
            let schema = cli_taxonomy::schema(cmd);
            assert_eq!(schema.counts.flags, schema.flags.len());
            assert_eq!(schema.counts.command_paths, command_paths.len());
            assert_eq!(schema.commands, command_paths);
            assert!(!schema
                .flags
                .iter()
                .any(|flag| flag.canonical == "--session-list"));
            for (name, enabled) in [
                ("--agent-recover-due", true),
                ("--agent-input-image", cfg!(feature = "prompt-image")),
                ("--agent-input-media", cfg!(feature = "prompt-media")),
                ("--agent-input-text", cfg!(feature = "prompt-media")),
            ] {
                let mut owners = schema
                    .flags
                    .iter()
                    .filter(|flag| flag.canonical == name)
                    .map(|flag| flag.command.as_str());
                assert_eq!(owners.next(), enabled.then_some("aw"));
                assert_eq!(owners.next(), None);
            }
        })
        .expect("spawn small outer proof thread");
    output
        .join()
        .expect("R14 full CLI parser/schema must work on smaller OS thread stacks");
}
