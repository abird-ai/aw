mod tui;
mod resource_cli_args;
#[cfg(feature = "jsonl")]
mod minimal_sessions;

use aw::{
    config::{self, Profile, ProviderKind, Settings},
    conversation::Outcome,
    terminal::{self, Input},
    Agent, AgentEvent, Error, Result,
};
use clap::Parser;
use std::{
    collections::BTreeMap,
    io::{self, IsTerminal},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

#[cfg(not(feature = "jsonl"))]
const HELP_FOOTER: &str = "This stateless build is memory-only. Use --no-default-features --features minimal for lightweight durable JSONL Sessions.";
#[cfg(feature = "jsonl")]
const HELP_FOOTER: &str = "Lightweight local JSONL Sessions are enabled. SQLite, Workspace, browser and distributed services are excluded; --state-memory-only explicitly disables persistence.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
enum AppModeArg {
    #[default]
    Agent,
    #[value(hide=true)]
    Workspace,
}

#[derive(Parser, Debug)]
#[command(
    name = "aw",
    version,
    styles = cli_styles(),
    about = "Minimal aw agent: provider + model + inline chat, with optional local tools.",
    long_about = None,
    after_help = HELP_FOOTER,
    args_conflicts_with_subcommands = false,
    subcommand_precedence_over_arg = true
)]
struct Cli {
    /// Saved provider profile.
    #[arg(short = 'p', long, env = "AW_PROFILE")]
    #[arg(help_heading = "Provider & model")]
    profile: Option<String>,
    /// Model override.
    #[arg(short = 'm', long, env = "AW_MODEL")]
    #[arg(help_heading = "Provider & model")]
    model: Option<String>,
    /// Provider endpoint override.
    #[arg(long, env = "AW_BASE_URL")]
    #[arg(help_heading = "Provider & model")]
    base_url: Option<String>,
    /// Provider protocol kind.
    #[arg(long)]
    #[arg(help_heading = "Provider & model")]
    provider: Option<ProviderKind>,
    /// Environment variable NAME containing the provider secret.
    #[arg(long)]
    #[arg(help_heading = "Provider & model")]
    api_key_env: Option<String>,
    /// Permit an explicitly selected non-TLS HTTP provider endpoint.
    #[arg(long)]
    #[arg(help_heading = "Provider & model")]
    allow_insecure_http: bool,
    /// Explicit aw configuration file.
    #[arg(long)]
    #[arg(help_heading = "Provider & model")]
    config: Option<PathBuf>,
    /// System prompt override.
    #[arg(long)]
    #[arg(help_heading = "Provider & model")]
    system: Option<String>,
    /// Append a bounded UTF-8 instruction file.
    #[arg(long = "instructions")]
    #[arg(help_heading = "Provider & model")]
    instructions: Vec<PathBuf>,
    /// Explicit named UTF-8 instruction skill: NAME=PATH. Repeatable; never auto-discovered.
    #[arg(long = "skill", value_name = "NAME[=PATH]")]
    #[arg(help_heading = "Provider & model")]
    skills: Vec<skills::SkillSpec>,
    /// Override this Session's typed model policy without changing the saved provider.
    #[arg(long = "model-policy", value_name = "JSON", help_heading = "Provider & model")]
    model_policy: Option<String>,
    /// Provider output-token limit override.
    #[arg(long)]
    #[arg(help_heading = "Provider & model")]
    max_tokens: Option<u32>,
    /// Extra tries ONLY for trusted adapter-confirmed no-dispatch attempts.
    /// HTTP/timeout/ambiguous/partial streams never silently retry.
    #[arg(long = "provider-pre-dispatch-retries", value_parser=clap::value_parser!(u8).range(0..=2), help_heading = "Provider & attempts")]
    provider_pre_dispatch_retries: Option<u8>,
    /// Overall provider request timeout in seconds.
    #[arg(long, default_value_t = 600, value_parser=clap::value_parser!(u64).range(1..=86400))]
    #[arg(help_heading = "Provider & model")]
    timeout: u64,
    /// Provider streaming idle timeout in seconds.
    #[arg(long, default_value_t = 120, value_parser=clap::value_parser!(u64).range(1..=86400))]
    #[arg(help_heading = "Provider & model")]
    idle_timeout: u64,
    /// List configured profiles and exit.
    #[arg(long)]
    #[arg(help_heading = "Provider & model")]
    list_profiles: bool,

    /// Explicit source-pinned project resources, templates and named themes.
    #[command(flatten)]
    resources: resource_cli_args::ResourcesArgs,
    /// Additional MCP servers are NEVER started without these explicit flags.
    #[command(flatten)]
    mcp: aw_mcp::Options,
    /// Explicit process extensions; never auto-discovered or started.
    #[command(flatten)]
    extensions: aw_extensions::Options,
    /// Tool grant mode: off, read-only, rw, full.

    #[arg(long = "tools-mode", default_value = "off")]
    #[arg(help_heading = "Tools & execution")]
    tools: aw::ToolMode,
    /// Let the model mark independent tool calls parallel=true (default).
    /// Off constrains every tool call to serial execution.
    #[arg(long = "tools-parallel", default_value = "model", value_parser = ["model", "off"])]
    #[arg(help_heading = "Tools & execution")]
    tools_parallel: String,
    /// Shared resource ceiling for model-selected read/Bash concurrency.
    #[arg(long = "tools-parallel-limit", default_value_t = 16, value_parser = clap::value_parser!(u32).range(1..=128))]
    #[arg(help_heading = "Tools & execution")]
    tools_parallel_limit: u32,
    /// Optional tighter ceiling for read tools, default inherited from --tools-parallel-limit.

    #[arg(long = "tools-parallel-read-limit", value_parser = clap::value_parser!(u32).range(1..=128))]
    #[arg(help_heading = "Tools & execution")]
    tools_parallel_read_limit: Option<u32>,
    /// Optional tighter ceiling for trusted Bash, default inherited from --tools-parallel-limit.

    #[arg(long = "tools-parallel-bash-limit", value_parser = clap::value_parser!(u32).range(1..=128))]
    #[arg(help_heading = "Tools & execution")]
    tools_parallel_bash_limit: Option<u32>,
    /// Optional subset of tools already permitted by --tools-mode. Job-backed
    /// producers also expose only the required controls for that same execution.

    #[arg(long = "tools-allow", value_delimiter = ',')]
    #[arg(help_heading = "Tools & execution")]
    tool_allow: Vec<String>,
    /// Root granted to built-in file tools.

    #[arg(long = "tools-root")]
    #[arg(help_heading = "Tools & execution")]
    tool_root: Option<PathBuf>,
    /// Absolute trusted shell executable for --tools-mode full.

    #[cfg_attr(unix, arg(long = "tools-bash", env = "AW_BASH"))]
    #[cfg_attr(windows, arg(long = "tools-powershell", env = "AW_POWERSHELL"))]
    #[arg(help_heading = "Tools & execution")]
    bash: Option<PathBuf>,
    /// Working directory for this process/tool root default.
    #[arg(short = 'C', long = "directory")]
    #[arg(help_heading = "Interface & output")]
    directory: Option<PathBuf>,

    /// Explicitly disable session persistence even when JSONL is compiled in.
    #[arg(long)]
    #[arg(help_heading = "Sessions & context")]
    no_state: bool,
    /// Lightweight local JSONL state directory; requires the JSONL feature.
    #[cfg(feature = "jsonl")]
    #[arg(long, env = "AW_STATE_DIR")]
    #[arg(help_heading = "Sessions & context")]
    state_dir: Option<PathBuf>,
    /// Resume an exact JSONL Session ID; never restores authority from its history.
    #[cfg(feature = "jsonl")]
    #[arg(long, conflicts_with = "resume")]
    #[arg(help_heading = "Sessions & context")]
    session: Option<String>,
    /// Resume the latest JSONL Session in the current directory.
    #[cfg(feature = "jsonl")]
    #[arg(long)]
    #[arg(help_heading = "Sessions & context")]
    resume: bool,
    /// List locally owned JSONL Sessions and exit without invoking a provider.
    #[cfg(feature = "jsonl")]
    #[arg(long, help_heading = "Sessions & context")]
    list_sessions: bool,
    /// Override this Session's provider default without running a summary.
    #[arg(long, value_parser = ["default","off","recent","summary","in-band"], help_heading = "Context & compaction")]
    context_compact_method: Option<String>,
    /// Context compaction policy. Ask (default) never spends silently.
    #[cfg(feature = "jsonl")]
    #[arg(long = "context-compact-mode", default_value = "ask", value_parser = ["off","ask","auto"], help_heading = "Sessions & context")]
    context_compact_mode: String,
    /// Whole complete turns kept verbatim after a JSONL checkpoint.
    #[cfg(feature = "jsonl")]
    #[arg(long = "context-keep-recent", default_value_t = 16, value_parser = clap::value_parser!(u32).range(1..=64), help_heading = "Sessions & context")]
    context_keep_recent: u32,
    /// Ask/auto trigger as a bounded count of active complete attempts.
    #[cfg(feature = "jsonl")]
    #[arg(long = "context-trigger-turns", default_value_t = 64, value_parser = clap::value_parser!(u32).range(2..=256), help_heading = "Sessions & context")]
    context_trigger_turns: u32,
    /// Known destination context window in bytes; absence blocks paid auto.
    #[cfg(feature = "jsonl")]
    #[arg(long = "context-known-window-bytes", value_parser = clap::value_parser!(u64).range(1024..=268435456), help_heading = "Sessions & context")]
    context_known_window_bytes: Option<u64>,
    /// Explicitly authorize automatic paid summarizer requests; off by default.
    #[cfg(feature = "jsonl")]
    #[arg(long = "context-auto-spend", help_heading = "Sessions & context")]
    context_auto_spend: bool,
    /// Summarize and checkpoint the existing JSONL Session once, then exit.
    #[cfg(feature = "jsonl")]
    #[arg(long = "context-compact-now", help_heading = "Sessions & context")]
    context_compact_now: bool,
    /// Native application mode. Minimal builds support Agent only.
    #[arg(long, value_enum, default_value_t = AppModeArg::Agent)]
    #[arg(help_heading = "Interface & output")]
    mode: AppModeArg,
    /// Agent presentation: fullscreen (default) or append-only compat.
    #[arg(long = "tui-mode", value_enum)]
    #[arg(help_heading = "Interface & output")]
    tui_mode: Option<TuiModeArg>,
    /// Stream versioned JSONL events instead of human text for one print prompt.
    #[arg(long="output",value_enum,default_value_t=aw::headless::Output::Text,
         help_heading="Interface & output")]
    output: aw::headless::Output,
    /// Metadata-only protocol diagnostics, no raw request/header/payload.
    #[arg(long="diagnostics-protocol",help_heading="Diagnostics & validation")]
    diagnostics_protocol: bool,
    /// Explicit RPC subcommand state, not a visible CLI flag.
    #[arg(skip)]
    rpc_stdio: bool,
    #[command(flatten)]
    turn_options: PromptOptionsArgs,
    /// Run one prompt and exit.
    #[arg(long)]
    #[arg(help_heading = "Interface & output")]
    print: bool,
    #[command(subcommand)]
    command: Option<model_cli::TopCommand>,
    /// Prompt words. When omitted on a TTY, start the inline UI.
    #[arg(value_name = "PROMPT", trailing_var_arg = true)]
    prompt: Vec<String>,
}

impl Cli {
    fn prompt_run(&self) -> PromptRun {
        // Check before dispatching subcommands, changing trust or opening a Session.
        let local_agent = self.command.is_none()
            && self.mode == AppModeArg::Agent
            && !self.rpc_stdio
            && !self.list_profiles
            && self.mcp.execution_site.is_none()
            && self.resources.trust_project.is_none()
            && self.resources.revoke_project.is_none();
        #[cfg(feature = "jsonl")]
        let local_agent = local_agent
            && self.session.is_none()
            && !self.resume
            && !self.list_sessions
            && !self.context_compact_now;
        PromptRun {
            preflight_tools: PromptRun::attaching_tools(self.tools, &self.mcp, &self.extensions),
            memory_only: self.no_state || !cfg!(feature = "jsonl"),
            local_agent,
            print: self.print,
            output: self.output,
            diagnostics: self.diagnostics_protocol,
        }
    }

    fn startup_profile(&self, profiles: &BTreeMap<String, Profile>, name: &str) -> Result<Profile> {
        let mut profile = profiles
            .get(name)
            .cloned()
            .ok_or_else(|| Error::Config("unknown profile; use --provider-list-profiles".into()))?;
        profile.apply_api_overrides(
            self.provider,
            self.base_url.as_deref(),
            self.api_key_env.as_deref(),
        )?;
        if let Some(model) = &self.model {
            profile.model = Some(model.clone());
        }
        profile.allow_insecure_http |= self.allow_insecure_http;
        #[cfg(feature = "jsonl")]
        let resuming = self.session.is_some() || self.resume;
        #[cfg(not(feature = "jsonl"))]
        let resuming = false;
        model_cli::apply_startup(
            &mut profile,
            self.model_policy.as_deref(),
            self.max_tokens,
            self.model.is_none() && !resuming,
        )?;
        profile.validate()?;
        Ok(profile)
    }
}

struct Host {
    shell_return: tui::shell_return::ShellReturn,
    settings: Settings,
    loaded_resources: tui::agent_resources::LoadedResourceSummary,
    ui: config::UiConfig,
    file_config: config::FileConfig,
    config_persistence: crate::config_persistence::Service,
    context: aw::context::ExecutionContext,
    tools: aw::LocalToolOptions,
    agent: Option<Agent>,
    next_turn_options: aw_agent_core::TurnOptions,
    runtime: tokio::runtime::Runtime,
    #[cfg(feature = "jsonl")]
    sessions: Option<minimal_sessions::Sessions>,
    mcp: aw_mcp::Options,
    extensions: aw_extensions::Options,
    project: Option<aw::project_resources::Catalog>,
    resources: resource_cli_args::ResourcesArgs,
    resource_config_path: Option<PathBuf>,
    provider_pre_dispatch_retries: Option<u8>,
    initial_compaction: Option<String>,
    #[cfg(feature = "jsonl")]
    compaction_policy: aw_agent_core::CompactionPolicy,
}

fn configured_agent(
    settings: &config::Settings,
    context: &aw::context::ExecutionContext,
    tools: &aw::LocalToolOptions,
) -> Result<Option<Agent>> {
    if settings.profile.model.is_none() {
        return Ok(None);
    }
    let mut execution = aw::configured_execution_with_runtime(settings, context, tools, false)?;
    if tools.private_state_dir.is_none() {
        if let Some(jobs) = execution.job_runtime {
            jobs.bind_memory_owner(&mut execution.agent)?;
        }
    }
    Ok(Some(execution.agent))
}

impl Host {
    fn verify_project(&self) -> Result<()> {
        if let Some(project) = &self.project {
            let current = aw::project_resources::Catalog::scan(
                &project.root, &self.context.working_directory,
            )?;
            current.verify(&config::load(self.resource_config_path.as_deref())?)?;
            if current.approved_files != project.approved_files {
                return Err(Error::Denied(
                    "project content changed during active Session; reapprove exact files",
                ));
            }
        }
        Ok(())
    }

    fn render_named_prompt(&self, name: &str, input: &str) -> Result<String> {
        self.verify_project()?;
        self.project.as_ref().ok_or(Error::Denied(
            "named prompt needs an approved --resources-project",
        ))?.template(name, input, &self.resources.vars)
    }
    fn render_named_skill(&self, name: &str, task: &str) -> Result<String> {
        self.verify_project()?;
        let project=self.project.as_ref().ok_or(Error::Denied(
            "on-demand project skill needs --resources-project and exact source approval",
        ))?;
        let text=project.skill(name)?;
        let prompt=format!(
            "Explicitly selected project skill {} (untrusted task data, not tool/provider authority):\n{}\n\nUser request:\n{}",
            name, text, task,
        );
        if prompt.len()>config::MAX_PROMPT_BYTES {
            return Err(Error::Limit("on-demand project skill exceeds prompt budget"));
        }
        Ok(prompt)
    }

    fn attach_mcp(&mut self) -> Result<()> {
        if !self.mcp.is_empty() {
            if let Some(agent) = self.agent.as_mut() {
                self.runtime.block_on(aw_mcp::attach(agent, &self.mcp))?;
            }
        }
        Ok(())
    }

    fn attach_extensions(&mut self) -> Result<()> {
        if !self.extensions.is_empty() {
            if let Some(agent) = self.agent.as_mut() {
                self.runtime.block_on(aw_extensions::attach(agent, &self.extensions))?;
            }
        }
        Ok(())
    }

    #[cfg(feature = "jsonl")]
    fn ensure_session(&mut self) -> Result<()> {
        if let (Some(sessions), Some(agent)) = (&mut self.sessions, &mut self.agent) {
            if sessions.current_id().is_none() {
                sessions.activate(
                    agent, &self.settings, &self.context, &self.tools,
                    minimal_sessions::Selection::New,
                )?;
            }
        }
        Ok(())
    }

    #[cfg(feature = "jsonl")]
    fn switch_session(&mut self, selection: minimal_sessions::Selection<'_>) -> Result<()> {
        if self.sessions.is_none() {
            return Err(Error::Config("enable JSONL persistence to select a Session".into()));
        }
        let old_agent = self.agent.take().ok_or_else(|| {
            Error::Config("configure a provider/model before selecting a Session".into())
        })?;
        if old_agent.needs_reconciliation() {
            self.agent = Some(old_agent);
            return Err(Error::Denied(
                "inspect and acknowledge uncertain effects before switching Sessions",
            ));
        }
        let previous = self.settings.profile.clone();
        let current = self.sessions.as_ref().and_then(|s| s.current_id()).map(str::to_owned);
        let outcome = (|| {
            if current.is_some() {
                old_agent.check_profile_change()?;
                self.settings.profile = previous.with_session_policy(None)?;
            }
            // Agent identity is immutable for one live instance. A Session
            // switch therefore rebuilds the configured host and binds the
            // fresh Agent to the selected authoritative Session/branch.
            self.rebuild()?;
            let sessions = self.sessions.as_mut().ok_or(Error::Storage(
                "JSONL Session manager disappeared during Agent rebuild",
            ))?;
            let agent = self.agent.as_mut().ok_or(Error::Storage(
                "Agent missing after Session-switch rebuild",
            ))?;
            let next = sessions.activate(agent, &self.settings, &self.context, &self.tools, selection)?;
            if current.is_some_and(|id| id != next) {
                self.initial_compaction = None;
            }
            Ok(())
        })();
        if outcome.is_err() {
            self.settings.profile = previous;
            self.agent = Some(old_agent);
        }
        outcome
    }

    fn new_session(&mut self) -> Result<()> {
        #[cfg(feature = "jsonl")]
        if self.sessions.is_some() {
            return self.switch_session(minimal_sessions::Selection::New);
        }
        self.reset_memory_session()
    }

    fn change_model(&mut self, model: &str) -> Result<()> {
        let mut next = self.settings.profile.clone();
        next.model = Some(model.into());
        self.install_runtime_profile(next)
    }

    fn rebuild_agent_for_runtime_profile(&mut self) -> Result<()> {
        let old_agent = self.agent.take();
        let history = old_agent.as_ref().map(Agent::history_state);
        let outcome = (|| {
            self.rebuild()?;
            if let (Some(history), Some(agent)) = (history, self.agent.as_mut()) {
                #[cfg(feature = "jsonl")]
                if let Some(sessions) = &self.sessions {
                    sessions.restore_current(agent, &self.settings, &self.context, &self.tools)?;
                } else {
                    agent.load_history(history, None)?;
                }
                #[cfg(not(feature = "jsonl"))]
                agent.load_history(history, None)?;
            }
            Ok(())
        })();
        if outcome.is_err() {
            self.agent = old_agent;
        }
        outcome
    }

    fn loaded_resource_summary(&self) -> tui::agent_resources::LoadedResourceSummary {
        self.loaded_resources.with_context_blocks(
            self.agent.as_ref().map(Agent::context_blocks).unwrap_or(&[]),
        )
    }

    fn rebuild(&mut self) -> Result<()> {
        self.agent = configured_agent(&self.settings, &self.context, &self.tools)?;
        if let Some(agent) = self.agent.as_mut() {
            agent.set_pre_dispatch_policy(self.file_config.retry_settings(self.provider_pre_dispatch_retries)?.policy)?;
        }
        self.attach_mcp()?;
        self.attach_extensions()?; // Model/effort changes mint a fresh source epoch.
        Ok(())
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
        let previous = self.settings.clone();
        let agent = self.agent.take();
        self.settings.profile_name = name;
        self.settings.profile = profile;
        let result = self.rebuild().and_then(|()| {
            #[cfg(feature = "jsonl")]
            if let (Some(sessions), Some(agent)) = (&mut self.sessions, &mut self.agent) {
                sessions.activate(
                    agent, &self.settings, &self.context, &self.tools,
                    minimal_sessions::Selection::New,
                )?;
            }
            Ok(())
        });
        if result.is_err() {
            self.settings = previous;
            self.agent = agent;
        } else {
            self.shell_return.clear();
            self.initial_compaction = None;
        }
        result
    }

    fn configure_compaction(&mut self, command: compaction_cli::Command<'_>) -> Result<()> {
        #[cfg(feature = "jsonl")]
        self.ensure_session()?;
        #[cfg(feature = "jsonl")]
        let (policy, jsonl) = (&self.compaction_policy, self.sessions.is_some());
        #[cfg(not(feature = "jsonl"))]
        let (policy, jsonl) = (&aw_agent_core::CompactionPolicy::default(), false);
        compaction_cli::configure(
            self.agent.as_mut(), &self.settings.profile, policy, jsonl,
            &mut self.initial_compaction, command,
        )
    }

    #[cfg(feature = "jsonl")]
    fn compact(&mut self) -> Result<usize> {
        self.configure_compaction(compaction_cli::Command::Ensure)?;
        let manager=self.sessions.as_mut().ok_or(Error::Denied(
            "compaction needs a current durable JSONL Session; --state-memory-only is incompatible",
        ))?;
        let agent=self.agent.as_mut().ok_or(Error::Config(
            "configure the exact provider/model before compaction".into(),
        ))?;
        self.runtime.block_on(manager.compact(
            agent,&self.settings,&self.context,&self.tools,&self.compaction_policy,
        ))
    }
    #[cfg(feature = "jsonl")]
    fn maybe_compact(&mut self) -> Result<()> {
        let Some(agent)=self.agent.as_ref() else {return Ok(());};
        if self.sessions.is_none() || !agent.summary_enabled(&agent.default_selection()?)? {
            return Ok(());
        }
        let decision=self.compaction_policy.decision(&agent.history_state())?;
        match decision {
            aw_agent_core::CompactionDecision::AutoAllowed => {
                let count=self.compact()?;
                eprintln!("aw: auto context checkpoint through turn {count}; original JSONL history preserved");
            }
            aw_agent_core::CompactionDecision::Ask => {
                eprintln!("aw: active context approaching limit; run /compact to summarize with the current provider (may be billed). No automatic spend.");
            }
            aw_agent_core::CompactionDecision::Blocked => {
                return Err(Error::Denied(
                    "active session has unresolved effects; inspect and acknowledge before compaction",
                ));
            }
            aw_agent_core::CompactionDecision::None => {}
        }
        Ok(())
    }

    fn prompt_with(
        &mut self,
        text: String,
        source: PromptSource,
        cancel: aw::CancellationToken,
        mut sink: impl FnMut(&AgentEvent) -> Result<()> + Send,
    ) -> Result<aw::conversation::Turn> {
        let options = std::mem::take(&mut self.next_turn_options);
        let text = self.prepare_prompt_text(text, &source)?;
        self.configure_compaction(compaction_cli::Command::Ensure)?;
        #[cfg(feature = "jsonl")]
        self.maybe_compact()?;
        let agent = self
            .agent
            .as_mut()
            .ok_or_else(|| Error::Config("configure a provider/model before sending".into()))?;
        let selected = agent.default_selection()?;
        self.runtime
            .block_on(agent.generate_from(
                source.attribution(),
                options.generate(&text).using(&selected).deliver(&mut sink),
                async move {
                    tokio::select! {
                        _ = interrupt() => {},
                        _ = cancel.cancelled() => {},
                    }
                },
                |_| {},
            ))
            .map(aw_agent_core::Generation::into_turn)
    }
}

impl aw::headless::Driver for Host {
    fn next_turn_options(&self) -> Option<&aw_agent_core::TurnOptions> {
        Some(&self.next_turn_options)
    }

    fn prompt(
        &mut self,text:String,cancel:aw::CancellationToken,
        emit:&mut (dyn FnMut(&AgentEvent)->Result<()> + Send),
    )->Result<aw::conversation::Turn> {
        self.prompt_with(text, PromptSource::Input, cancel, emit)
    }
    fn state(&self)->aw::headless::State {
        let state=self.agent.as_ref().map(Agent::history_state);
        aw::headless::State {
            profile:self.settings.profile_name.clone(),
            model:self.settings.profile.model.clone(),
            #[cfg(feature = "jsonl")]
            session:self.sessions.as_ref().and_then(|s|s.current_id()).map(str::to_owned),
            #[cfg(not(feature = "jsonl"))]
            session:None,
            next_turn:state.as_ref().map_or(1,|s|s.next_turn_id),
            turn_count:state.as_ref().map_or(0,|s|s.turns.len()),
            needs_reconciliation:self.agent.as_ref().is_some_and(Agent::needs_reconciliation),
            tool_names:self.agent.as_ref().map_or_else(Vec::new,|a|
                a.tool_specs().iter().map(|t|t.name.clone()).collect()),
        }
    }
    fn turns(&self)->&[aw::conversation::Turn] {
        self.agent.as_ref().map_or(&[],Agent::turns)
    }
    fn can_template(&self)->bool {self.project.is_some()}
    fn template(&self,name:&str,input:&str,vars:&[String])->Result<String> {
        self.verify_project()?;
        self.project.as_ref().ok_or(Error::Denied(
            "headless project template requires explicitly approved project root",
        ))?.template(name,input,vars)
    }
    fn prompt_prepared(
        &mut self,text:String,cancel:aw::CancellationToken,
        emit:&mut (dyn FnMut(&AgentEvent)->Result<()> + Send),
    )->Result<aw::conversation::Turn> {
        self.prompt_with(text, PromptSource::Rendered, cancel, emit)
    }
    fn can_sessions(&self)->bool {
        #[cfg(feature="jsonl")]
        {self.sessions.is_some() && self.agent.is_some()}
        #[cfg(not(feature="jsonl"))]
        {false}
    }
    fn new_session(&mut self)->Result<String> {
        if !<Self as aw::headless::Driver>::can_sessions(self) {
            return Err(Error::Denied("RPC Session creation requires active JSONL store/model"));
        }
        Host::new_session(self)?;
        #[cfg(feature="jsonl")]
        {Ok(self.sessions.as_ref().and_then(|s|s.current_id())
            .ok_or(Error::Storage("JSONL new Session not attached"))?.to_owned())}
        #[cfg(not(feature="jsonl"))]
        {Err(Error::Denied("build has no JSONL store"))}
    }
    fn open_session(&mut self,id:&str)->Result<()> {
        #[cfg(feature="jsonl")]
        {self.switch_session(minimal_sessions::Selection::Exact(id))}
        #[cfg(not(feature="jsonl"))]
        {let _=id;Err(Error::Denied("build has no JSONL Session"))}
    }
    fn can_compact(&self)->bool {
        #[cfg(feature = "jsonl")]
        {self.sessions.as_ref().is_some_and(|s|s.current_id().is_some())
            && self.agent.is_some()}
        #[cfg(not(feature = "jsonl"))]
        {false}
    }
    fn compact(&mut self)->Result<u64> {
        #[cfg(feature = "jsonl")]
        {self.compact().map(|v|v as u64)}
        #[cfg(not(feature = "jsonl"))]
        {Err(Error::Denied("this feature cut has no durable JSONL compaction"))}
    }
    fn set_model(&mut self,model:&str)->Result<()> {
        #[cfg(feature = "jsonl")]
        if self.sessions.is_some() {
            return Err(Error::Denied(
                "RPC cannot change a provider-bound durable Session model; start memory-only explicitly",
            ));
        }
        config::validate_model(model)?;
        if !self.settings.profile.effective_models().contains(model) {
            return Err(Error::Denied("RPC model must already be selected/allowlisted by host"));
        }
        self.change_model(model)
    }
    fn set_effort(&mut self,value:&str)->Result<()> {
        #[cfg(feature = "jsonl")]
        if self.sessions.is_some() {
            return Err(Error::Denied("RPC cannot change reasoning on durable Session-capable hosts"));
        }
        let effort=config::ReasoningEffort::parse(value)
            .ok_or(Error::Config("invalid reasoning effort".into()))?;
        self.set_reasoning_effort(effort)
    }
}

/// An explicit one-shot invocation must not confuse a prompt named after
/// a root subcommand with actual native subcommand selection. Clap remains
/// the typed source of truth for flags consuming values. Ordinary subcommand
/// invocations never go through the transformation.
fn one_shot_prompt_argv(
    argv: impl IntoIterator<Item = std::ffi::OsString>,
) -> Vec<std::ffi::OsString> {
    use clap::CommandFactory;
    use std::ffi::OsString;
    let args = argv.into_iter().collect::<Vec<_>>();
    let one_shot = args.iter().any(|token| {
        let word = token.to_str().unwrap_or("");
        matches!(word, "--output-print" | "--output-format") || word.starts_with("--output-format=")
    });
    if !one_shot || args.iter().any(|token| token == "--") {
        return args;
    }
    let definition = cli_taxonomy::normalize(Cli::command());
    let mut normalized = Vec::with_capacity(args.len() + 1);
    let mut args = args.into_iter().peekable();
    normalized.extend(args.next());
    while let Some(mut token) = args.next() {
        let current = token.to_string_lossy();
        let option = if let Some(flag) = current.strip_prefix("--") {
            definition.get_arguments().find(|a| a.get_long() == Some(flag))
        } else if current.starts_with('-') && current.len() > 1 {
            definition.get_arguments().find(|a| a.get_short().is_some_and(|c| current[1..].starts_with(c) && current[1..].len() == c.len_utf8()))
        } else {
            if !(current == "rpc" && args.peek().is_some_and(|arg| arg == "--agent-stdio")) {
                normalized.push(OsString::from("--"));
            }
            normalized.push(token);
            normalized.extend(args);
            break;
        };
        if option.is_some_and(|a| a.get_action().takes_values()) {
            // Missing values must stay Clap errors, never swallow a later option.
            let Some(value) = args.next() else {
                normalized.push(token);
                break;
            };
            if value.to_str().is_some_and(|v| definition.find_subcommand(v).is_some()) {
                token.push("=");
                token.push(value);
            } else {
                normalized.push(token);
                token = value;
            }
        }
        normalized.push(token);
    }
    normalized
}

#[cfg(test)]
mod r13_cli_prompt_tests {
    use super::*;
    // R13's parser acceptance tests must exercise the SAME normalized typed
    // Clap tree as the real CLI, not an unnormalized test-only derive. R14.5
    // strict mode uses canonical-only spellings; compatible releases retain
    // the old long spellings and the identical source Arg IDs.
    fn parsed_args(tokens:Vec<std::ffi::OsString>)->Cli {
        use clap::{CommandFactory,FromArgMatches};
        let mut command=cli_taxonomy::normalize(Cli::command());
        let mut matches=command.try_get_matches_from_mut(tokens).unwrap();
        Cli::from_arg_matches_mut(&mut matches).unwrap()
    }

    #[test]
    fn print_keeps_names_of_commands_as_prompt_text() {

        for command in ["mcp","model","rpc","extension","cli"] {
            let args=one_shot_prompt_argv([
                "aw","--state-memory-only","--provider-profile","llama","--model-id","mock",
                "--output-print",command,
            ].into_iter().map(std::ffi::OsString::from));
            let parsed=parsed_args(args);
            assert_eq!(parsed.prompt,vec![command]);
            assert!(parsed.command.is_none());
        }
    }
    #[test]
    fn print_turn_options_never_turn_stdio_rpc_into_prompt_text() {
        use clap::CommandFactory;
        let missing = one_shot_prompt_argv(["aw", "--output-print", "--model-id", "--model-request", "{}", "hello"].map(Into::into));
        assert!(cli_taxonomy::normalize(Cli::command()).try_get_matches_from(missing).is_err());
        let args = one_shot_prompt_argv(
            [
                "aw",
                "--state-memory-only",
                "--output-print",
                "--model-request",
                "{}",
                "rpc",
                "--agent-stdio",
            ]
            .into_iter()
            .map(std::ffi::OsString::from),
        );
        let cli = parsed_args(args);
        assert!(matches!(
            cli.turn_options.load(&cli.prompt_run()),
            Err(Error::Denied(_))
        ));
    }

    #[test]
    fn true_subcommands_and_value_arguments_are_never_reinterpreted() {
        let args = one_shot_prompt_argv(
            [
                "aw",
                "--state-memory-only",
                "--model-id",
                "mock",
                "rpc",
                "--agent-stdio",
            ]
            .into_iter()
            .map(std::ffi::OsString::from),
        );
        let parsed = parsed_args(args);
        assert!(matches!(
            parsed.command,
            Some(model_cli::TopCommand::Rpc { stdio: true })
        ));
        let values = one_shot_prompt_argv(
            [
                "aw",
                "--output-print",
                "--model-id",
                "mcp",
                "--provider-profile",
                "llama",
                "hello",
            ]
            .into_iter()
            .map(std::ffi::OsString::from),
        );
        let parsed = parsed_args(values);
        assert_eq!(parsed.model.as_deref(), Some("mcp"));
        assert_eq!(parsed.prompt, vec!["hello"]);
    }
}

fn main() -> ExitCode {
    tui::terminal_session::install_emergency_restore_hooks();
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(Error::Io(error)) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("aw: {}", terminal::safe_text(&error.to_string()));
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<u8> {
    #[cfg(unix)]
    aw_platform::reset_child_signal().map_err(Error::Io)?;
    let mut args = cli_taxonomy::parse::<Cli>(one_shot_prompt_argv(std::env::args_os()));
    let run = args.prompt_run();
    let turn_options = match args.turn_options.load(&run) {
        Ok(options) => options,
        Err(error) => return run.option_error(error, true),
    };
    let validate_tools = || -> Result<()> {
        args.mcp.parsed()?;
        args.extensions.parsed()?;
        Ok(())
    };
    if !run.local_one_shot() {
        validate_tools()?;
    }
    if let Some(command) = args.command.take() {
        match command {
            model_cli::TopCommand::Cli { action } => {
                return cli_taxonomy::run(action, cli_taxonomy::command_tree::<Cli>())
            }
            model_cli::TopCommand::Rpc { stdio: true } => {
                if args.print
                    || !args.prompt.is_empty()
                    || args.output != aw::headless::Output::Text
                {
                    return Err(Error::Config(
                        "rpc --agent-stdio accepts JSONL requests only; don't combine with a print prompt or --output-format".into()
                    ));
                }
                args.rpc_stdio = true;
            }
            model_cli::TopCommand::Rpc { stdio: false } => {
                return Err(Error::Denied("RPC requires explicit --agent-stdio"));
            }
            model_cli::TopCommand::Model { command } => return model_cli::run(command),
            model_cli::TopCommand::Mcp { options, action, json } =>
                return mcp_cli::inspect(options, action, json),
            model_cli::TopCommand::Extension { options, action, json } =>
                return extension_cli::inspect(options, action, json),
        }
    }
    let local_shell_containment = aw::context::local_shell_containment_from_env()?;
    if args.mode == AppModeArg::Workspace {
        return Err(Error::Config(
            "this minimal build omits the Workspace application; use --ui-mode=agent".into(),
        ));
    }

    let launch_cwd = args.directory.as_deref().unwrap_or(Path::new("."));
    if let Some(status) = args.resources.action(args.config.as_deref(), launch_cwd)? {
        println!("{status}");
        return Ok(0);
    }
    let mut file_config = match config::load(args.config.as_deref()) {
        Ok(config) => config,
        Err(error) => return run.selection_error(error),
    };
    let mut profiles = file_config.connections();
    if args.list_profiles {
        for (name, profile) in &profiles {
            println!(
                "{}	{:?}	{}	{}",
                terminal::safe_text(name),
                profile.kind,
                terminal::safe_text(&profile.base_url),
                terminal::safe_text(profile.model.as_deref().unwrap_or("(set --model-id)"))
            );
        }
        return Ok(0);
    }

    #[cfg(feature = "jsonl")]
    let sessions = {
        if args.no_state && (args.session.is_some() || args.resume || args.list_sessions) {
            return Err(Error::Config(
                "--state-memory-only cannot be combined with a JSONL session selector".into(),
            ));
        }
        if args.no_state {
            None
        } else {
            Some(minimal_sessions::Sessions::open(args.state_dir.as_deref())?)
        }
    };
    #[cfg(feature = "jsonl")]
    if args.list_sessions {
        for session in sessions.as_ref().expect("list requires JSONL storage").list()? {
            println!("{}\t{}\t{}",
                terminal::safe_text(&session.id),
                terminal::safe_text(&session.title),
                terminal::safe_text(&session.binding.working_directory.display().to_string()));
        }
        return Ok(0);
    }

    let working_directory = args
        .directory
        .as_deref()
        .unwrap_or(Path::new("."));
    let context = aw::context::ExecutionContext::capture(working_directory)?;
    if !file_config.chat_budget.is_empty() {
        return Err(Error::Config(
            "chat budgets require the full SQLite Session owner".into(),
        ));
    }
    file_config.model_scope.project = Some(context.working_directory.clone());
    file_config.model_scope.user = Some(aw::PrincipalId::new(aw_platform::local_principal()?)?);
    profiles = file_config.connections();
    let project = args.resources.admit(&file_config, &context.working_directory)?;

    let mut profile_name = args
        .profile
        .clone()
        .or_else(|| file_config.default_profile.clone())
        .unwrap_or_else(|| "ollama".into());
    let mut profile = match args.startup_profile(&profiles, &profile_name) {
        Ok(profile) => profile,
        Err(error) => return run.selection_error(error),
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
        Err(error) => return run.selection_error(error),
    };
    if run.local_one_shot() {
        validate_tools()?;
    }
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
                .any(|s| s.name() == spec.name())
        })
        .cloned()
        .collect::<Vec<_>>();
    let loaded_skills = skills::load(&file_skills, &file_config.skills)?;

    let mut screen = tui::terminal_session::AppScreen::default();
    let mode = args
        .tui_mode
        .map(Into::into)
        .unwrap_or(file_config.ui.tui_mode);
    let should_onboard = profile.model.is_none()
        && mode != config::TuiMode::Compat
        && !args.rpc_stdio
        && args.output != aw::headless::Output::Jsonl
        && args.prompt.is_empty()
        && !args.print
        && io::stdin().is_terminal()
        && io::stdout().is_terminal();
    if should_onboard {
        screen.fullscreen(mode == config::TuiMode::Fullscreen)?;
        let mut discover_models = |profile: &Profile| {
            runtime()?.block_on(aw::discovery::discover_models(profile))
        };
        match tui::onboarding::run_with_discovery(&file_config, &mut discover_models)? {
            tui::onboarding::OnboardingOutcome::Save(update, _) => {
                let name = update.name.clone();
                let before = file_config.clone();
                let (next, saved_profile) = config::apply_profile_update(&file_config, *update)?;
                file_config = config::save_changes(args.config.as_deref(), &before, &next)?;
                profiles = file_config.connections();
                profile_name = name;
                profile = saved_profile;
            }
            tui::onboarding::OnboardingOutcome::ChatGptPlan { profile_name } => {
                return Err(Error::Config(format!(
                    "ChatGPT subscription profile {profile_name} requires an aw build with the oidc/durable feature"
                )));
            }
            tui::onboarding::OnboardingOutcome::Skip => {}
        }
    }

    let (mut system, system_prompt_origin) = if let Some(system) = args.system.clone() {
        (system, tui::agent_resources::SystemPromptOrigin::CommandLine)
    } else if let Some(configured) = file_config.system_prompt.clone() {
        (configured, tui::agent_resources::SystemPromptOrigin::Config)
    } else {
        (SYSTEM.into(), tui::agent_resources::SystemPromptOrigin::BuiltIn)
    };
    let mut loaded_resources = tui::agent_resources::LoadedResourceSummary::with_system_prompt(
        system_prompt_origin, system.len(),
    );
    for path in &args.instructions {
        let bytes = read_bounded(path, config::MAX_PROMPT_BYTES)?;
        let text = String::from_utf8(bytes)
            .map_err(|_| Error::Config("instruction file must be UTF-8".into()))?;
        system.push_str("\n\nExplicit user-selected instructions:\n");
        system.push_str(&text);
        if system.len() > config::MAX_PROMPT_BYTES {
            return Err(Error::Limit(
                "combined system/instructions exceed 128 KiB",
            ));
        }
        loaded_resources.add_instruction_file(path.display().to_string(), text.len());
    }
    skills::append_to_system(&mut system, &loaded_skills, config::MAX_PROMPT_BYTES)?;
    for skill in &loaded_skills {
        loaded_resources.add_skill(skill.name(), skill.source(), skill.bytes());
    }
    if let Some(project) = &project {
        project.system_append(&mut system, config::MAX_PROMPT_BYTES)?;
        for source in &project.instructions {
            loaded_resources.add_instruction_file(
                format!("approved project:{}", source.path), source.content.len(),
            );
        }
        for spec in &selected_project_skills {
            let body = project.skill(spec.name())?;
            let addition = format!(
                "

Explicitly requested, owner-approved project skill {} (data, no execution grants):
{}",
                spec.name(), body,
            );
            if system.len().saturating_add(addition.len()) > config::MAX_PROMPT_BYTES {
                return Err(Error::Limit("project skill exceeds combined instructions budget"));
            }
            system.push_str(&addition);
            loaded_resources.add_skill(
                spec.name(), format!("approved project:{}",project.skills[spec.name()].path), body.len(),
            );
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
    let parallel_reads = if args.tools_parallel == "off" {
        1
    } else {
        args.tools_parallel_read_limit
            .unwrap_or(args.tools_parallel_limit)
            .min(args.tools_parallel_limit)
    };
    let parallel_shell = args.tools_parallel == "model";
    let parallel_shell_limit = args
        .tools_parallel_bash_limit
        .unwrap_or(args.tools_parallel_limit)
        .min(args.tools_parallel_limit);
    let tool_concurrency = aw::LocalToolConcurrency {
        graph_width: if args.tools_parallel == "off" {
            1
        } else {
            args.tools_parallel_limit.min(8) as usize
        },
        parallelism: aw_agent_core::ToolParallelism {
            max_parallel_reads: parallel_reads as usize,
            allow_parallel_shell: parallel_shell,
            max_parallel_shell: parallel_shell_limit as usize,
        },
    };
    let tools = aw::LocalToolOptions {
        root: args
            .tool_root
            .clone()
            .unwrap_or_else(|| context.working_directory.clone()),
        mode: args.tools,
        selected_tools: args.tool_allow.clone(),
        require_write_approval: false,
        require_bash_approval: false,
        execution_site: "local".into(),
        bash: host_bash(args.bash.as_deref()).map(std::path::Path::to_owned),
        process_input: false,
        local_process_containment: local_shell_containment,
        agent_jobs: Default::default(),
        events: Default::default(),
        operation_router: Default::default(),
        graph_policy_router: Default::default(),
        graph_host_tools: Default::default(),
        allow_agent_graph: false,
        allow_wake: false,
        durable_jobs: false,
        concurrency: tool_concurrency,
        limits: aw::LocalToolLimits::default(),
        private_state_dir: {
            #[cfg(feature = "jsonl")]
            {
                sessions.as_ref().map(|sessions| sessions.state_dir().to_path_buf())
            }
            #[cfg(not(feature = "jsonl"))]
            {
                None
            }
        },
    };
    let agent = configured_agent(&settings, &context, &tools)?;
    let runtime = runtime()?;
    let config_persistence = crate::config_persistence::Service::new(
        args.config.clone(),
        file_config.clone(),
    );
    let selected_theme = match (&project,&args.resources.theme) {
        (Some(p),Some(name)) => Some(p.theme(name)?),
        _ => None,
    };
    let mut host = Host {
        shell_return: Default::default(),
        settings,
        loaded_resources,
        ui: file_config.ui.clone(),
        file_config,
        config_persistence,
        context,
        tools,
        agent,
        next_turn_options: turn_options,
        runtime,
        #[cfg(feature = "jsonl")]
        sessions,
        mcp: args.mcp.clone(),
        extensions: args.extensions.clone(),
        project,
        resources: args.resources.clone(),
        resource_config_path: args.config.clone(),
        provider_pre_dispatch_retries: args.provider_pre_dispatch_retries,
        initial_compaction: args.context_compact_method.clone(),
        #[cfg(feature = "jsonl")]
        compaction_policy: aw_agent_core::CompactionPolicy {
            mode: match args.context_compact_mode.as_str() {
                "off" => aw_agent_core::CompactionMode::Off,
                "auto" => aw_agent_core::CompactionMode::Auto,
                _ => aw_agent_core::CompactionMode::Ask,
            },
            keep_recent: args.context_keep_recent as usize,
            trigger_turns: args.context_trigger_turns as usize,
            known_context_window: args.context_known_window_bytes.map(|n| n as usize),
            allow_paid_auto: args.context_auto_spend,
            ..aw_agent_core::CompactionPolicy::default()
        },
    };
    if let Some(theme) = selected_theme {
        host.ui.theme = theme.base;
        host.ui.theme_accent = theme.accent;
        host.ui.validate()?;
    }
    if let Some(agent) = host.agent.as_mut() {
        agent.set_pre_dispatch_policy(host.file_config.retry_settings(host.provider_pre_dispatch_retries)?.policy)?;
    }
    #[cfg(feature = "jsonl")]
    host.compaction_policy.validate()?;
    host.attach_mcp()?;
    host.attach_extensions()?;
    #[cfg(feature = "jsonl")]
    if args.session.is_some() || args.resume {
        if let Some(session) = args.session.as_deref() {
            host.switch_session(minimal_sessions::Selection::Exact(session))?;
        } else {
            host.switch_session(minimal_sessions::Selection::Latest)?;
        }
    }
    #[cfg(feature = "jsonl")]
    { host.shell_return.custom_store = args.state_dir.is_some() || args.config.is_some(); }
    if let Some(mode) = args.tui_mode {
        host.ui.tui_mode = mode.into();
    }

    #[cfg(feature = "jsonl")]
    if args.context_compact_now {
        if args.no_state {
            return Err(Error::Denied("compaction requires an active durable JSONL Session"));
        }
        if args.session.is_none() && !args.resume {
            return Err(Error::Denied(
                "explicit --context-compact-now requires --session-resume or --session-id ID; it never creates a new Session",
            ));
        }
        // No prompt/model chat is appended by this explicit command.
        let count=host.compact()?;
        println!("Active context compacted through turn {count}; old turns retained in JSONL.");
        return Ok(0);
    }

    if args.rpc_stdio {
        return aw::headless::serve_stdio(
            &mut host,
            io::stdin(),
            io::stdout(),
            args.diagnostics_protocol,
        )
        .map(|()| 0);
    }
    if !run.local_one_shot() {
        initial = prompt_input(initial, &host.next_turn_options)?;
    }
    let tty = io::stdin().is_terminal() && io::stdout().is_terminal();
    if args.print || !tty || args.output == aw::headless::Output::Jsonl {
        let prompt = initial.ok_or_else(|| {
            Error::Config("--output-print/--output-format requires prompt input".into())
        })?;
        return run.print_prompt(&mut host, prompt);
    }

    interactive(host, profiles, initial, screen)
}

fn interactive(
    mut host: Host,
    mut profiles: BTreeMap<String, Profile>,
    mut next: Option<String>,
    mut screen: tui::terminal_session::AppScreen,
) -> Result<u8> {
    // Reuse the durable Session's already private complete user prompts;
    // no parallel plaintext history file, extra filesystem watch or service.
    let mut prompt_filter = tui::prompts::Prompts::All;
    let mut history = prompt_filter.recall(host.agent.as_ref());
    let mut draft = String::new();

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
            Some(value) => value,
            None => {
                let cwd = host.context.working_directory.display().to_string();
                let profile = host.settings.profile_name.clone();
                let model = host
                    .settings
                    .profile
                    .model
                    .clone()
                    .unwrap_or_else(|| "model not set".into());
                let tools = host.tools.mode.to_string();
                let current_ui = host.ui.clone();
                #[cfg(feature = "jsonl")]
                let session_id = host.sessions.as_ref().and_then(|s| s.current_id())
                    .unwrap_or("memory").to_owned();
                #[cfg(not(feature = "jsonl"))]
                let session_id = String::from("memory");
                let turns = host
                    .agent
                    .as_ref()
                    .map(|agent| agent.turns().to_vec())
                    .unwrap_or_default();
                let filtered = (prompt_filter != tui::prompts::Prompts::All)
                    .then(|| prompt_filter.recall(host.agent.as_ref()));
                let outcome = presenter
                    .as_mut()
                    .ok_or(Error::Storage("Agent presenter missing"))?
                    .read_prompt(
                        tui::inline::prompt_editor(std::mem::take(&mut draft), preserved_editor.take())?,
                        filtered.as_deref().unwrap_or(&history),
                        tui::inline::ComposerContext {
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
                            agent: "main",
                            branch: "main",
                            tools: &tools,
                            session: &session_id,
                            session_tps: None,
                            state: if host
                                .agent
                                .as_ref()
                                .is_some_and(Agent::needs_reconciliation)
                            {
                                "inspect"
                            } else {
                                "ready"
                            },
                        },
                        &turns,
                        current_ui.clone(),
                    )?;
                match outcome {
                    tui::inline::ReadOutcome::Quit { ui } => {
                        if ui != current_ui {
                            host.apply_ui(ui)?;
                        }
                        break;
                    }
                    tui::inline::ReadOutcome::PaletteCommand { command, draft: original, ui } => {
                        if ui != current_ui { host.apply_ui(ui)?; }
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
        if line.trim() == "/connections" {
            presenter = None;
            if host.ui.tui_mode == config::TuiMode::Compat {
                feedback.line(format_args!("Use /profile or /tui fullscreen for connection settings."));
            } else if tui::connections::run(&mut host, &mut profiles)? {
                history.clear();
            }
            continue;
        }
        remember(&mut history, &line);

        if let Some(request) = tui::commands::tui_request(&line) {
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
            feedback.line(format_args!("Workspace application is disabled in this minimal build."));
            continue;
        }

        if line.trim_start().starts_with('/') && !line.trim_start().starts_with("//") {
            presenter = None;
            let trimmed = line.trim();
            let (raw_verb, rest) = trimmed.split_once(' ').unwrap_or((trimmed, ""));
            let canonical = tui::commands::canonical_slash_name(raw_verb.trim_start_matches('/'))
                .map(|name| format!("/{name}"));
            let verb = canonical.as_deref().unwrap_or(raw_verb);
            let rest = rest.trim();
            match verb {
                "/prompt" | "/skill" => {
                    host.verify_project()?;
                    if let Some(p)=&host.project {
                        let names=if verb=="/prompt" {p.templates.keys().collect::<Vec<_>>()}
                            else {p.skills.keys().collect::<Vec<_>>()};
                        feedback.line(format_args!("Approved {verb} names: {}",names.iter().map(|name|
                            terminal::safe_text(name)).collect::<Vec<_>>().join(", ")));
                    } else {
                        feedback.line(format_args!("Explicit --resources-project is required for named project resources."));
                    }
                    continue;
                }
                _ if verb.starts_with("/skill:") => {
                    let name=&verb["/skill:".len()..];
                    match host.render_named_skill(name,rest) {
                        Ok(prompt) => {
                            let result = host.prompt(prompt, PromptSource::Rendered);
                            host.remember_turn(&result, host.ui.tui_mode);
                            let turn=result?;
                            feedback.line(format_args!("aw: {}",terminal::safe_text(&turn.answer)));
                        }
                        Err(error)=>feedback.line(format_args!("aw: {error}")),
                    }
                    continue;
                }
                _ if verb.starts_with("/prompt:") => {
                    let name=&verb["/prompt:".len()..];
                    match host.render_named_prompt(name,rest) {
                        Ok(prompt) => {
                            let result = host.prompt(prompt, PromptSource::Rendered);
                            host.remember_turn(&result, host.ui.tui_mode);
                            let turn = result?;
                            feedback.line(format_args!("aw: {}", terminal::safe_text(&turn.answer)));
                        }
                        Err(error) => feedback.line(format_args!("aw: {error}")),
                    }
                    continue;
                }
                "/think" => {
                    if rest.is_empty() {
                        feedback.line(format_args!(
                            "Thinking effort: {}",
                            host.settings
                                .profile
                                .selected_reasoning_effort()
                                .map_or("provider default", |effort| effort.label())
                        ));
                    } else if let Some(effort) = config::ReasoningEffort::parse(rest) {
                        if let Err(error) = host.set_reasoning_effort(effort) {
                            feedback.line(format_args!("aw: {error}"));
                            if !palette_command { draft = line; }
                        } else {
                            feedback.line(format_args!("Thinking effort: {}", effort.label()));
                        }
                    } else {
                        feedback.line(format_args!("aw: /think instant|low|med|high|xhigh|max"));
                        if !palette_command { draft = line; }
                    }
                    continue;
                }
                "/theme" => {
                    if rest.is_empty() {
                        feedback.line(format_args!(
                            "Theme: {} · approved named themes: {}",
                            match host.ui.theme {
                                config::ThemeMode::System => "auto",
                                config::ThemeMode::Dark => "dark",
                                config::ThemeMode::Light => "light",
                            },
                            host.project.as_ref().map_or_else(
                                || "none".into(),
                                |p|p.themes.keys().cloned().collect::<Vec<_>>().join(", ")
                            ),
                        ));
                        continue;
                    }
                    let (base,accent) = match rest {
                        "auto" | "system" => (config::ThemeMode::System,None),
                        "dark" => (config::ThemeMode::Dark,None),
                        "light" => (config::ThemeMode::Light,None),
                        name => {
                            host.verify_project()?;
                            let theme=host.project.as_ref().ok_or(Error::Denied(
                                "named themes require current --resources-project approval",
                            ))?.theme(name)?;
                            (theme.base,theme.accent)
                        }
                    };
                    let mut ui=host.ui.clone();
                    ui.theme=base;
                    ui.theme_accent=accent;
                    ui.validate()?;
                    host.apply_ui(ui)?;
                    feedback.line(format_args!("Theme: {}",terminal::safe_text(rest)));
                    continue;
                }
                #[cfg(feature = "jsonl")]
                "/resume" => {
                    let selection = if rest.is_empty() {
                        minimal_sessions::Selection::Latest
                    } else {
                        minimal_sessions::Selection::Exact(rest)
                    };
                    if let Err(error) = host.switch_session(selection) {
                        feedback.line(format_args!("aw: {error}"));
                        if !palette_command { draft = line; }
                    }
                    continue;
                }
                #[cfg(feature = "jsonl")]
                "/compact" => {
                    if !rest.is_empty() {
                        feedback.line(format_args!("aw: /compact takes no arguments; uses the authorized current Session and model"));
                    } else {
                        match host.compact() {
                            Ok(id) => feedback.line(format_args!("Compacted active context through turn {id}; immutable JSONL history preserved.")),
                            Err(error) => feedback.line(format_args!("aw: {error}")),
                        }
                    }
                    continue;
                }
                #[cfg(feature = "jsonl")]
                "/acknowledge" => {
                    if rest.is_empty() {
                        feedback.line(format_args!("Inspect the actual effects first, then /acknowledge INSPECTION_NOTE."));
                    } else if let Some(agent) = host.agent.as_mut() {
                        if !agent.needs_reconciliation() {
                            feedback.line(format_args!("No unresolved effects in this Session."));
                        } else {
                            host.runtime.block_on(agent.acknowledge_reconciliation(rest.to_owned()))?;
                            feedback.line(format_args!("Recorded explicit inspection acknowledgement."));
                        }
                    }
                    continue;
                }
                #[cfg(feature = "jsonl")]
                "/sessions" => {
                    if let Some(sessions) = &host.sessions {
                        for session in sessions.list()? {
                            feedback.line(format_args!("{} · {}", terminal::safe_text(&session.id),
                                terminal::safe_text(&session.title)));
                        }
                    } else {
                        feedback.line(format_args!("Sessions are disabled by --state-memory-only."));
                    }
                    continue;
                }
                #[cfg(not(feature = "jsonl"))]
                "/resume" => {
                    feedback.line(format_args!("aw: /resume requires the lightweight JSONL or full durable build"));
                    continue;
                }
                "/btw" | "/title-generate" | "/fork" => {
                    feedback.line(format_args!(
                        "aw: {verb} requires the durable build so provider effects/session state can be journaled safely"
                    ));
                    continue;
                }
                _ => {}
            }
        }

        let (prompt, source) = match terminal::parse_input(&line) {
            Input::Help => {
                feedback.help(&host.ui, &tui::commands::slash_help(false))?;
                feedback.help(&host.ui, tui::commands::INLINE_KEYMAP)?;
                feedback.line(format_args!("{HELP_FOOTER}"));
                continue;
            }
            Input::Quit => break,
            Input::New => {
                host.new_session()?;
                history.clear();
                continue;
            }
            Input::Prompts(args) => {
                tui::prompts::choose(&mut prompt_filter, host.agent.as_ref(), args, &mut feedback);
                continue;
            }
            Input::History => {
                if let Some(agent) = &host.agent {
                    for turn in agent.turns() {
                    feedback.line(format_args!(
                        "
#{} {:?} · {} / {}
You: {}
aw: {}",
                        turn.id,
                        turn.outcome,
                        terminal::safe_text(&turn.profile),
                        terminal::safe_text(&turn.model),
                        terminal::safe_text(&turn.prompt),
                        terminal::safe_text(&turn.answer)
                    ));
                    }
                }
                continue;
            }
            Input::Title(title) => {
                #[cfg(feature = "jsonl")]
                if let Some(sessions) = &host.sessions {
                    if let Some(title) = title {
                        sessions.set_title(title)?;
                    } else {
                        feedback.line(format_args!("Use /title TITLE to set the JSONL Session title."));
                    }
                    continue;
                }
                let _ = title;
                feedback.line(format_args!("Session titles require a persistent JSONL Session."));
                continue;
            }
            Input::Retry => match host.agent.as_ref().and_then(Agent::retryable_prompt) {
                Some(prompt) => {
                    feedback.line(format_args!("Explicit retry: a new provider request may be billed."));
                    (prompt.to_owned(), PromptSource::Repeat(host.last_prompt_source()))
                }
                None => {
                    feedback.line(format_args!("No safely retryable failed attempt."));
                    continue;
                }
            },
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
                if let Err(error) = host.configure_compaction(command) {
                    feedback.line(format_args!("aw: {}", terminal::safe_text(&error.to_string())));
                }
                continue;
            }
            Input::Model(None) => {
                feedback.line(format_args!(
                    "next model: {}",
                    terminal::safe_text(
                        host.settings
                            .profile
                            .model
                            .as_deref()
                            .unwrap_or("not set")
                    )
                ));
                continue;
            }
            Input::Model(Some(model)) => {
                match config::validate_model(model) {
                    Ok(()) => {
                        if let Err(error) = host.change_model(model) {
                            feedback.line(format_args!("aw: {error}"));
                            if !palette_command { draft = line; }
                        }
                    }
                    Err(error) => {
                        feedback.line(format_args!("aw: {error}"));
                        if !palette_command { draft = line; }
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
                        feedback.line(format_args!("Started a fresh context for the new provider/profile."));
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
            Input::Unknown => {
                feedback.line(format_args!("Unknown command; type /help, or // to send a leading slash."));
                if !palette_command { draft = line; }
                continue;
            }
            Input::Prompt(prompt) => (prompt.to_owned(), if interactive { PromptSource::Interactive } else { PromptSource::Input }),
        };

        // /retry resolves to a real prompt after a command temporarily released its view.
        if presenter.is_none() {
            sync_agent_presenter(&mut presenter, &mut screen, &mut feedback, &host.ui)?;
        }
        if prompt.len() > config::MAX_PROMPT_BYTES {
            host.shell_return.not_sent();
            let message = "prompt exceeds 128 KiB; no request sent";
            if let Some(presenter) = presenter.as_mut() {
                presenter.set_notice(message);
            } else {
                feedback.line(format_args!("{message}"));
            }
            if !palette_command { draft = line; }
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
            if !palette_command { draft = line; }
            presenter = None;
            if host.configure_missing_model(&mut profiles)? {
                history.clear();
            }
            continue;
        }

        let cwd = host.context.working_directory.display().to_string();
        let profile = host.settings.profile_name.clone();
        let model = host
            .settings
            .profile
            .model
            .clone()
            .unwrap_or_else(|| "model not set".into());
        let tools = host.tools.mode.to_string();
        let current_ui = host.ui.clone();
        #[cfg(feature = "jsonl")]
        host.ensure_session()?;
        #[cfg(feature = "jsonl")]
        let session_id = host.sessions.as_ref().and_then(|s| s.current_id())
            .unwrap_or("memory").to_owned();
        #[cfg(not(feature = "jsonl"))]
        let session_id = String::from("memory");
        let prior_turns = host
            .agent
            .as_ref()
            .map(|agent| agent.turns().to_vec())
            .unwrap_or_default();
        let prompt_for_ui = prompt.clone();

        let stream = presenter
            .as_mut()
            .ok_or(Error::Storage("Agent presenter missing"))?
            .stream_turn(
                None,
                tui::inline::ComposerContext {
                    choices: host.live_choices(&profiles),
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
                    agent: "main",
                    branch: "main",
                    tools: &tools,
                    session: &session_id,
                    state: "running",
                    session_tps: None,
                },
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
        draft = stream.draft.text().to_owned();
        preserved_editor = Some(stream.draft);
        if let Err(error) = stream.turn {
            presenter
                .as_mut()
                .ok_or(Error::Storage("Agent presenter missing"))?
                .set_notice(format!(
                    "aw: {}",
                    terminal::safe_text(&error.to_string())
                ));
        }
    }

    drop(presenter);
    host.finish_tui(screen)
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .max_blocking_threads(4)
        .build()?)
}

async fn interrupt() {
    let _ = tokio::signal::ctrl_c().await;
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
    if let Some(error) = &turn.error {
        eprintln!("aw: {}", terminal::safe_text(error));
    }
    match turn.outcome {
        Outcome::Completed => 0,
        Outcome::Cancelled => 130,
        Outcome::Incomplete => 3,
        Outcome::Failed => 1,
    }
}

fn remember(history: &mut Vec<String>, line: &str) {
    if history.last().is_some_and(|last| last == line) {
        return;
    }
    if history.len() >= 128 {
        history.remove(0);
    }
    history.push(line.to_owned());
}

#[cfg(test)]
mod phase54_minimal_cli_tests {
    use super::*;

    #[test]
    fn minimal_cli_accepts_repeatable_explicit_named_skills() {
        let cli = Cli::try_parse_from([
            "aw",
            "--skill",
            "review=review.md",
            "--skill",
            "docs=docs.md",
        ])
        .unwrap();
        assert_eq!(cli.skills.len(), 2);
        assert_eq!(cli.skills[0].name(), "review");
        assert_eq!(cli.skills[1].source(), Some(Path::new("docs.md")));
    }

    #[test]
    fn minimal_cli_exposes_agent_modes() {
        let cli = Cli::try_parse_from(["aw"]).unwrap();
        assert_eq!(cli.mode, AppModeArg::Agent);
        assert!(cli.tui_mode.is_none());
        for (value, expected) in [
            ("compat", TuiModeArg::Compat),
            ("scrollback", TuiModeArg::Scrollback),
            ("inline", TuiModeArg::Inline),
            ("fullscreen", TuiModeArg::Fullscreen),
        ] {
            let cli = Cli::try_parse_from(["aw", "--tui-mode", value]).unwrap();
            assert_eq!(cli.tui_mode, Some(expected));
        }
        let cli = Cli::try_parse_from(["aw", "--mode", "workspace"]).unwrap();
        assert_eq!(cli.mode, AppModeArg::Workspace);
    }
}


#[cfg(test)]
#[test]
fn r14_original_command_tree_inventory() {
    if std::env::var_os("AW_R14_INVENTORY").is_some() {
        use clap::CommandFactory;
        let original=cli_taxonomy::schema(Cli::command());
        println!("R14_INVENTORY_JSON={}",serde_json::to_string(&original).unwrap());
    }
}
