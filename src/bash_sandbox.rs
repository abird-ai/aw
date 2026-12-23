//! Operator-selected Bash profile for a local execution owner.
use aw::{Error, Result};
use aw_tools::{sandbox::SandboxPolicy, sandbox_linux::RuntimeDirectory};
use aw_tools_adapter::BashSandbox;
use serde::Deserialize;
use std::{
    io::Read,
    path::{Component, Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    launcher: PathBuf,
    bash: PathBuf,
    runtime: Vec<Mount>,
    #[serde(default)]
    writable: Vec<PathBuf>,
    /// Optional initial, independently provisioned Git checkout.
    /// A dirty result can later be inspected without this startup profile.
    initial_git_base: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Mount {
    source: PathBuf,
    destination: PathBuf,
}

// Clap's env source is a trusted-shell default. Only a second explicit
// interpreter selection conflicts with the host's sandbox profile.
pub(super) fn check_matches(matches: &clap::ArgMatches) -> std::result::Result<(), clap::Error> {
    let matches = match matches.subcommand() {
        Some(("agent" | "web", owner)) => owner,
        Some(("workspace", workspace)) => match workspace.subcommand() {
            Some(("open", open)) => open,
            _ => return Ok(()),
        },
        Some(_) => return Ok(()),
        None => matches,
    };
    if matches.contains_id("bash_sandbox")
        && matches.value_source("bash") == Some(clap::parser::ValueSource::CommandLine)
    {
        return Err(clap::Error::raw(
            clap::error::ErrorKind::ArgumentConflict,
            "--tools-bash-sandbox cannot be used with an explicit --tools-bash",
        ));
    }
    Ok(())
}

pub(super) fn select(args: &super::RunArgs) -> Result<Option<BashSandbox>> {
    let Some(path) = args.bash_sandbox.as_deref() else {
        return Ok(None);
    };
    if args.subagents || args.mcp.execution_site_binding()?.is_some() {
        return Err(Error::Config(
            "--tools-bash-sandbox requires a local Agent without delegated execution".into(),
        ));
    }
    if args.tools != aw::ToolMode::Trusted || !args.tool_allow.iter().any(|name| name == "bash") {
        return Err(Error::Config(
            "--tools-bash-sandbox requires --tools-mode full and explicit --tools-allow bash"
                .into(),
        ));
    }
    let root = args
        .tool_root
        .as_deref()
        .ok_or(Error::Denied("sandbox requires an explicit --tools-root"))?;
    load(path, root).map(Some)
}

/// An unjournaled owner uses the live Session already held by its Job runtime.
pub(super) fn bind_memory_jobs(
    mut execution: aw::ConfiguredExecution,
    profile: Option<&BashSandbox>,
    state: Option<&Path>,
) -> Result<aw::ConfiguredExecution> {
    if profile.is_some() && state.is_none() {
        execution
            .job_runtime
            .as_ref()
            .ok_or(Error::Protocol(
                "sandboxed Bash requires its original Job runtime",
            ))?
            .bind_memory_owner(&mut execution.agent)?;
    }
    Ok(execution)
}

/// The pinned shell or browser approval belongs to the invoking Agent.
pub(super) fn remove_owner_shell(tools: &mut aw::LocalToolOptions) {
    use aw_tools::filesystem::schema::Tool;

    tools.bash = None;
    tools.require_bash_approval = false;
    if tools.mode != aw::ToolMode::Trusted {
        return;
    }
    tools.mode = aw::ToolMode::Workspace;
    if tools.selected_tools.is_empty() {
        return; // Inherit all tools in the narrower mode.
    }
    let has_graph_node = tools
        .selected_tools
        .iter()
        .filter_map(|name| Tool::from_name(name))
        .any(|tool| {
            tool.graph_eligible() && !(tool == Tool::Write && tools.require_write_approval)
        });
    tools
        .selected_tools
        .retain(|name| name != "bash" && (name != "batch" || has_graph_node));
    // An empty allowlist would otherwise expose every tool in the mode.
    if tools.selected_tools.is_empty() {
        tools.mode = aw::ToolMode::Off;
    }
}

fn load(path: &Path, root: &Path) -> Result<BashSandbox> {
    const MAX_BYTES: usize = 256 * 1024;
    let root = std::path::absolute(root)?;
    let parent = path.parent().ok_or(Error::Denied(
        "sandbox profile requires a private directory",
    ))?;
    super::private_approval::canonical_private_directory(parent)?;
    if path.canonicalize()? != path || path.starts_with(&root) || !path.is_file() {
        return Err(Error::Denied(
            "sandbox profile requires a canonical private file outside the workspace",
        ));
    }
    let file = aw_platform::open_private_existing(path, false)?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_BYTES {
        return Err(Error::Limit("sandbox profile exceeds 256 KiB"));
    }
    let profile: Profile = serde_json::from_slice(&bytes)
        .map_err(|err| Error::Config(format!("invalid Bash sandbox profile: {err}")))?;
    let mut writes = Vec::with_capacity(profile.writable.len());
    for dir in &profile.writable {
        if dir == Path::new(".") {
            writes.push(root.clone());
        } else if !dir.as_os_str().is_empty()
            && dir
                .components()
                .all(|item| matches!(item, Component::Normal(_)))
        {
            writes.push(root.join(dir));
        } else {
            return Err(Error::Config(
                "sandbox writable paths must be workspace-relative directories or .".into(),
            ));
        }
    }
    let writes: Vec<_> = writes.iter().map(PathBuf::as_path).collect();
    let policy = SandboxPolicy {
        root: &root,
        writable_roots: &writes,
        network: false,
        allow_root_write: profile.writable.iter().any(|dir| dir == Path::new(".")),
    }
    .validate()
    .map_err(|err| Error::Config(format!("invalid Bash sandbox workspace: {err:?}")))?;
    if profile
        .runtime
        .iter()
        .any(|mount| path.starts_with(&mount.source))
    {
        return Err(Error::Denied(
            "sandbox profile must be outside the mounted runtimes",
        ));
    }
    let runtime: Vec<_> = profile
        .runtime
        .iter()
        .map(|mount| RuntimeDirectory {
            source: &mount.source,
            destination: &mount.destination,
        })
        .collect();
    let sandbox = BashSandbox::prepare(&profile.launcher, &policy, &runtime, &profile.bash)?;
    if let Some(base) = &profile.initial_git_base {
        verify_initial_checkout(&sandbox, base, &writes)?;
    }
    Ok(sandbox)
}

#[cfg(feature = "workspace")]
fn verify_initial_checkout(sandbox: &BashSandbox, base: &str, writes: &[&Path]) -> Result<()> {
    let root = sandbox.root();
    super::private_approval::canonical_private_directory(root)?;
    let git = std::env::var_os("AW_GIT")
        .map(PathBuf::from)
        .or_else(|| option_env!("AW_DEFAULT_GIT").map(PathBuf::from))
        .ok_or(Error::Denied(
            "pinned Git checkout requires a trusted Git executable",
        ))?;
    let repo = aw_git::Repository::discover(git, root)
        .map_err(|_| Error::Denied("pinned Git checkout unavailable"))?;
    if repo.root() != root
        || writes
            .iter()
            .any(|path| repo.git_dir().starts_with(path) || path.starts_with(repo.git_dir()))
    {
        return Err(Error::Denied(
            "pinned Git checkout requires its own root and read-only Git metadata",
        ));
    }
    aw_git::source_driver::verify_pinned_checkout(&repo, base)?;
    if !sandbox.matches_root(repo.root())? {
        return Err(Error::Denied("pinned checkout workspace changed"));
    }
    Ok(())
}

#[cfg(not(feature = "workspace"))]
fn verify_initial_checkout(_: &BashSandbox, _: &str, _: &[&Path]) -> Result<()> {
    Err(Error::Denied(
        "pinned Git checkout requires the workspace feature",
    ))
}
