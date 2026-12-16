//! Explicit MCP client inspection and opt-in local control serving.
use aw::{terminal, Error, Result};
use std::time::Duration;

#[cfg(all(test, feature = "mcp-server"))]
mod inspect_tests;

#[cfg(feature = "durable")]
#[derive(clap::Subcommand, Debug)]
#[allow(clippy::large_enum_variant)] // Typed CLI variants own their complete argument groups.
pub(crate) enum Action {
    #[command(flatten)]
    Inspect(aw_mcp::DataAction),
    /// Serve this local harness to an MCP client.
    #[cfg(feature = "mcp-server")]
    Serve(ServeArgs),
    /// Serve selected tools for an Agent on its running Linux owner.
    #[cfg(all(feature = "mcp-server", target_os = "linux"))]
    Attach {
        /// Serve MCP over stdin/stdout.
        #[arg(long, required = true)]
        stdio: bool,
        /// Private socket of the owner started with --server-control.
        #[arg(long, value_name = "PATH")]
        socket: std::path::PathBuf,
        /// Select Inspect for reads, Work for owner operations, Harness for candidate operations or Tasks for submissions.
        #[arg(long = "mcp-profile", value_enum, default_value_t = aw_mcp::server::AttachedProfile::default())]
        mcp_profile: aw_mcp::server::AttachedProfile,
        /// Export agents.create, agents.send, jobs.ack, jobs.send, jobs.cancel, events.subscribe, or none to Work.
        /// Harness selects harnesses.prepare at the parent or harnesses.activate with --mcp-child. Tasks selects agents.send,jobs.cancel. Selecting events.subscribe requires --mcp-watch.
        #[arg(
            long = "mcp-writes",
            value_name = "METHODS",
            default_value = "jobs.ack"
        )]
        mcp_writes: aw_mcp::server::LocalWriteSelection,
        /// Allow Work's agents.create to submit an initial task when the owner permits it.
        #[arg(long = "mcp-create-task")]
        create_task: bool,
        /// Allow Work's agents.create to select a prepared harness revision when the owner permits it.
        #[arg(long = "mcp-create-harness")]
        create_harness: bool,
        /// Observe one child's admitted initial Turn by its parent-bound creation key.
        #[arg(
            long = "mcp-child-turn",
            value_name = "CREATE_KEY",
            conflicts_with = "turn"
        )]
        child_turn: Option<aw_control::OperationKey>,
        /// Select a private child by creation key for Inspect observation, Work sending or Harness activation.
        #[arg(long = "mcp-child", value_name = "CREATE_KEY", conflicts_with_all = ["turn", "child_turn"])]
        child: Option<aw_control::OperationKey>,
        /// Read that child's admitted follow-up Turn by the original send key.
        #[arg(
            long = "mcp-child-send-turn",
            value_name = "SEND_KEY",
            requires = "child"
        )]
        child_send_turn: Option<aw_control::OperationKey>,
        /// Restrict Work's agents.send to explicitly driving this child's original accepted Input.
        #[arg(long = "mcp-resume-pending", value_name = "SEND_KEY", requires = "child", conflicts_with_all = ["child_send_turn", "child_cancel"])]
        resume_pending: Option<aw_control::OperationKey>,
        /// Page one private child's Turn history on Inspect by its parent-bound creation key.
        #[arg(long = "mcp-child-history", value_name = "CREATE_KEY", conflicts_with_all = ["turn", "turn_history", "child", "child_turn", "child_cancel"])]
        child_history: Option<aw_control::OperationKey>,
        /// Select cancellation of the exact initial or follow-up child Turn on Work with jobs.cancel.
        #[arg(long = "mcp-child-cancel")]
        child_cancel: bool,
        /// Allow jobs.get on the bound Agent to discover its running Turn.
        #[arg(long = "mcp-observe-agent")]
        observe_agent: bool,
        /// List Turn history for this exact bound Agent.
        #[arg(long = "mcp-turn-history")]
        turn_history: bool,
        /// Select one existing Turn for jobs.get and, with the jobs.cancel Work write, cancellation.
        #[arg(long = "mcp-turn", value_name = "TURN_REF")]
        turn: Option<aw_control::TurnRef>,
        /// Select a registered directory watch by key for replay, status, cancellation and future delivery.
        #[arg(long = "mcp-watch", value_name = "OPERATION_KEY")]
        watch: Option<aw_control::OperationKey>,
        /// Allow Work to register a directory change watch under an existing Turn.
        #[arg(long = "mcp-register-watch")]
        register_watch: bool,
        /// Select an alarm by its registration key for status and, with the jobs.cancel Work write, cancellation.
        #[arg(long = "mcp-alarm", value_name = "OPERATION_KEY")]
        alarm: Option<aw_control::OperationKey>,
        /// Allow Work to register a non-waking alarm under an existing Turn.
        #[arg(long = "mcp-register-alarm")]
        register_alarm: bool,
        /// Exact Agent ref from aw attach --attach-control-origin.
        origin: aw_control::AgentRef,
    },
}

#[cfg(feature = "mcp-server")]
use aw_mcp::server::ExportProfile;

#[cfg(feature = "mcp-server")]
#[derive(clap::Args, Debug)]
#[command(
    after_help = "A fresh submission wakes the selected Agent. Disconnect lets the current Turn finish and preserves pending inputs and Agent admission. Standalone inspect starts without a root Queue driver and rejects local tool grants."
)]
pub(crate) struct ServeArgs {
    /// Serve MCP over stdin/stdout; diagnostics use stderr.
    #[arg(long, required = true)]
    stdio: bool,
    /// Required with --agent-ref. Otherwise defaults to work.
    #[arg(long = "mcp-profile", value_enum)]
    mcp_profile: Option<ExportProfile>,
    #[command(flatten)]
    provider: crate::ProviderCliArgs,
    #[command(flatten)]
    local: crate::LocalToolSelection,
    #[command(flatten)]
    target: crate::TargetCliArgs,
    #[command(flatten)]
    startup: crate::AgentStartupArgs,
}

#[cfg(feature = "mcp-server")]
impl ServeArgs {
    pub(crate) fn into_run(self) -> Result<crate::RunArgs> {
        if !self.stdio {
            return Err(Error::Denied("MCP serving requires explicit --stdio"));
        }
        if self.provider.list_profiles
            || self.provider.resources.trust_project.is_some()
            || self.provider.resources.revoke_project.is_some()
            || self.target.context_compact_now
        {
            return Err(Error::Denied(
                "perform profile listing, resource trust changes, and compaction separately from MCP serving",
            ));
        }
        if self.target.no_state
            || self.target.store_backend != crate::resources_cli::SessionStoreBackendArg::Sqlite
        {
            return Err(Error::Denied("MCP serving requires durable SQLite state"));
        }
        let profile = match self.mcp_profile {
            Some(profile) => profile,
            None if self.startup.agent_ref.is_some() => {
                return Err(Error::Denied(
                    "--agent-ref requires an explicit --mcp-profile",
                ));
            }
            None => ExportProfile::default(),
        };
        if profile == ExportProfile::Inspect
            && self.startup.agent_ref.is_some()
            && self.target.account.is_some()
        {
            return Err(Error::Denied(
                "Agent inspection cannot bind a provider account",
            ));
        }
        if profile == ExportProfile::Inspect
            && (self.local.tools != aw::ToolMode::Off
                || !self.local.tool_allow.is_empty()
                || self.local.process_input)
        {
            return Err(Error::Denied(
                "standalone MCP inspect has no executing Agent for local tool grants",
            ));
        }
        let tools = crate::ToolCliArgs {
            local: self.local,
            tools_parallel: "off".into(),
            tools_parallel_limit: 1,
            ..Default::default()
        };
        let mut run = crate::RunArgs::compose(
            Vec::new(),
            false,
            false,
            self.provider,
            tools,
            self.target,
            crate::WebCliArgs::default(),
            crate::OwnerCliArgs::default(),
            crate::ManagementCliArgs::default(),
            None,
            false,
            false,
        );
        run.agent_ref = self.startup.agent_ref;
        run.mcp_profile = Some(profile);
        Ok(run)
    }
}

/// Bind only the existing Store read routes. A live Actor registration can
/// reconcile retained inputs even without installing a Queue driver.
#[cfg(feature = "mcp-server")]
pub(crate) fn serve_agent_inspect(
    store: aw_store::SessionStore,
    actor: aw::PrincipalId,
    startup: &aw_store::LocalAgentStartup,
    binding: &aw_store::SessionBinding,
    capacity: usize,
) -> Result<u8> {
    use std::sync::Arc;
    let saved = store.local_agent_startup_binding(&actor, startup)?;
    aw::sessions::check_binding(binding, &saved, false)?;
    let origin = aw_control::AgentRef::new(startup.binding().canonical_ref())
        .map_err(|_| Error::Denied("invalid MCP Agent origin"))?;
    let project = origin.project_ref().to_owned();
    let router = aw::agent_jobs::Router::new(store.clone(), actor.clone(), capacity)?;
    let control = aw_host::Control::new(
        aw_host::Service::from_store(store),
        actor,
        origin.into_string(),
        project,
        Arc::new(router),
    )?
    .without_finite_jobs()
    .with_sandbox_list();
    crate::runtime()?.block_on(aw_mcp::server::serve_stdio_with_profile(
        Arc::new(control),
        ExportProfile::Inspect,
    ))?;
    Ok(0)
}

pub(crate) fn inspect(
    options: aw_mcp::Options,
    action: Option<aw_mcp::DataAction>,
    json: bool,
) -> Result<u8> {
    if options.is_empty() {
        return Err(Error::Config(
            "choose --mcp-stdio SERVER=/ABS/EXEC, --mcp-http SERVER=URL or --mcp-sse SERVER=URL"
                .into(),
        ));
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| Error::Storage("cannot initialize MCP inspection runtime"))?;
    if let Some(action) = action {
        let rows = runtime.block_on(async {
            // Watch uses a user-specified bounded duration; all other actions
            // share a 45s outer deadline. Neither creates a model Agent.
            tokio::time::timeout(
                Duration::from_secs(65),
                aw_mcp::inspect_data(&options, &action),
            )
            .await
            .map_err(|_| Error::Timeout)?
        })?;
        if json {
            println!(
                "{}",
                serde_json::to_string(&rows)
                    .map_err(|_| Error::Protocol("MCP output serialization failed"))?
            );
        } else {
            for row in rows {
                let variables = row
                    .arguments
                    .as_ref()
                    .map(|arguments| {
                        arguments
                            .iter()
                            .map(|a| {
                                let suffix = if a.required { "*" } else { "" };
                                format!("{}{}", terminal::safe_text(&a.name), suffix)
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .map(|names| format!("\targs={names}"))
                    .unwrap_or_default();
                println!(
                    "{}\t{}\t{}{}{}{}",
                    terminal::safe_text(&row.server),
                    terminal::safe_text(&row.kind),
                    terminal::safe_text(&row.name),
                    variables,
                    row.uri
                        .as_deref()
                        .map(|u| format!("\t{}", terminal::safe_text(u)))
                        .unwrap_or_default(),
                    row.text
                        .as_deref()
                        .map(|t| format!("\n{}", terminal::safe_text(t)))
                        .unwrap_or_default(),
                );
            }
        }
        return Ok(0);
    }
    let discovered = runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(45), aw_mcp::inspect(&options))
            .await
            .map_err(|_| Error::Timeout)?
    })?;
    if json {
        println!(
            "{}",
            serde_json::to_string(&discovered)
                .map_err(|_| Error::Protocol("MCP output serialization failed"))?
        );
    } else {
        for item in discovered {
            println!(
                "{}\tunknown effect\t{}",
                terminal::safe_text(&item.name),
                terminal::safe_text(&item.description)
            );
        }
    }
    Ok(0)
}
