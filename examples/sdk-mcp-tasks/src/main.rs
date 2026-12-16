//! External client only: the selected AW process owns the Store, Queue and Turn.
mod submission;

use aw_control::{AgentRef, OperationKey};
use clap::{Parser, Subcommand};
use rmcp::{
    model::{ClientCapabilities, ClientConfig, Implementation, ProtocolVersion},
    ClientLifecycleMode, ClientServiceExt,
};
use std::{path::PathBuf, process::Stdio, time::Duration};
use tokio::{
    process::{Child, Command},
    time::timeout,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const CONNECT: Duration = Duration::from_secs(15);
const WINDOW: Duration = Duration::from_secs(45);

#[derive(Parser)]
#[command(about = "Submit once or observe an existing AW submission over local MCP stdio")]
struct Args {
    /// Absolute path to the trusted AW executable, launched without a shell.
    #[arg(long)]
    aw: PathBuf,
    /// Use the same durable Store and origin on every invocation.
    #[arg(long)]
    state_dir: PathBuf,
    /// Original canonical Agent. Independent of the send or recovery target.
    #[arg(long, conflicts_with_all = ["session_id", "branch_id"])]
    agent_ref: Option<AgentRef>,
    /// Private recovery alternative: retain both original IDs.
    #[arg(long, required_unless_present = "agent_ref")]
    session_id: Option<String>,
    #[arg(long, required_unless_present = "agent_ref")]
    branch_id: Option<String>,
    #[arg(long)]
    provider_profile: Option<String>,
    #[arg(long)]
    model_id: Option<String>,
    #[arg(long)]
    provider_base_url: Option<String>,
    /// Maximum tasks/get requests on send or poll. Recover always does one lookup.
    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u8).range(0..=16))]
    max_polls: u8,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Submit real input. Retain the key before calling; never generate a new key to recover.
    Send {
        #[arg(long)]
        agent: AgentRef,
        #[arg(long)]
        key: OperationKey,
        #[arg(long)]
        text: String,
    },
    /// Reconnect and observe an opaque handle without resubmission.
    Poll {
        #[arg(long)]
        task_id: String,
    },
    /// Lost send reply: read the original operation by key. Never calls send.
    Recover {
        #[arg(long)]
        agent: AgentRef,
        #[arg(long)]
        key: OperationKey,
    },
}

impl Args {
    fn inspect_only(&self) -> bool {
        self.agent_ref.is_some() && matches!(self.action, Action::Recover { .. })
    }

    fn spawn(&self) -> Result<Child> {
        if !self.aw.is_absolute() || !self.state_dir.is_absolute() {
            return Err("--aw and --state-dir must be absolute paths".into());
        }
        let mut cmd = Command::new(&self.aw);
        cmd.args([
            "mcp",
            "serve",
            "--stdio",
            "--mcp-profile",
            if self.inspect_only() {
                "inspect"
            } else {
                "tasks"
            },
            "--state-dir",
        ])
        .arg(&self.state_dir);
        if let Some(origin) = &self.agent_ref {
            cmd.arg("--agent-ref").arg(origin.as_str());
        } else if let (Some(session), Some(branch)) = (&self.session_id, &self.branch_id) {
            cmd.arg("--session-id")
                .arg(session)
                .arg("--session-branch")
                .arg(branch);
        } else {
            return Err("missing exact MCP origin".into());
        }
        for (flag, value) in [
            ("--provider-profile", &self.provider_profile),
            ("--model-id", &self.model_id),
            ("--provider-base-url", &self.provider_base_url),
        ] {
            if let Some(value) = value {
                cmd.arg(flag).arg(value);
            }
        }
        // In a Unix terminal Ctrl-C is sent to the whole foreground process group.
        #[cfg(unix)]
        cmd.process_group(0);
        Ok(cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(false)
            .spawn()?)
    }
}

async fn exchange(child: &mut Child, args: &Args) -> Result<()> {
    let pipes = (
        child.stdout.take().ok_or("missing stdout")?,
        child.stdin.take().ok_or("missing stdin")?,
    );
    let version = ProtocolVersion::V_2026_07_28;
    // Discover only. rmcp includes these capabilities on each modern request.
    let mut caps = ClientCapabilities::default();
    if !args.inspect_only() {
        caps.extensions = Some(
            [(
                rmcp::model::TASKS_EXTENSION_ID.to_owned(),
                Default::default(),
            )]
            .into(),
        );
    }
    let client = ClientConfig::new(
        caps,
        Implementation::new("aw-mcp-tasks-example", env!("CARGO_PKG_VERSION")),
    )
    .with_protocol_version(version.clone());
    let peer = timeout(
        CONNECT,
        client.serve_with_lifecycle(
            pipes,
            ClientLifecycleMode::Discover {
                preferred_versions: vec![version.clone()],
            },
        ),
    )
    .await??;
    let info = peer.peer_info().ok_or("missing MCP discovery")?;
    if info.protocol_version != version || info.capabilities.tools.is_none() {
        return Err("server does not advertise 2026 tools".into());
    }
    if !args.inspect_only()
        && !info
            .capabilities
            .extensions
            .as_ref()
            .and_then(|ext| ext.get(rmcp::model::TASKS_EXTENSION_ID))
            .is_some_and(|options| options.is_empty())
    {
        return Err("server does not advertise submission Tasks".into());
    }
    let action = timeout(WINDOW, submission::run(&peer, &args.action, args.max_polls)).await;
    // Transport close, NOT tasks/cancel or jobs.cancel. Dropping the client also closes its pipes.
    drop(peer);
    action.map_err(|_| "client observation/request deadline expired")?
}

async fn run(args: Args) -> Result<()> {
    if let Action::Poll { task_id } = &args.action {
        submission::check_id(task_id)?;
        if args.max_polls == 0 {
            return timeout(WINDOW, submission::poll_limit(task_id, 0)).await?;
        }
    }
    let mut child = args.spawn()?;
    let outcome = tokio::select! {
        result = exchange(&mut child, &args) => result,
        interrupt = tokio::signal::ctrl_c() => interrupt.map_err(Into::into).and_then(|()| Err("client interrupted".into())),
    };
    if outcome.is_err() {
        if let Action::Send { key, .. } = &args.action {
            eprintln!(
                "Do not resend. Reconnect with recover using the original key {key} and target."
            );
        }
    }
    // AW may still be draining an accepted Turn. Never kill it or start a competing writer.
    let exit = timeout(Duration::from_secs(10), child.wait()).await;
    if exit.is_err() {
        eprintln!("AW has not exited; let the original owner drain before reconnecting.");
    }
    outcome?;
    if !exit.map_err(|_| "AW shutdown still pending")??.success() {
        return Err("AW exited unsuccessfully".into());
    }
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if let Err(error) = run(Args::parse()).await {
        eprintln!("AW Tasks client: {error}");
        std::process::exit(1);
    }
}
