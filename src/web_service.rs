//! Linux user-service controls. The unit re-enters the ordinary standalone
//! web launcher; no copied environment, provider configuration or credentials.
use super::{config, run_agent, runtime, terminal, Error, Result, WebCommandCliArgs};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process,
};

const UNIT: &str = "aw-web.service";
const HEADER: &str = "# Managed by aw web service install\n";

#[derive(Debug, clap::Subcommand)]
pub(super) enum Command {
    /// Manage the standalone web server as a systemd user service.
    Service {
        #[command(subcommand)]
        action: Action,
    },
}

#[derive(Debug, clap::Args)]
pub(super) struct Paths {
    /// Use this configuration instead of the user manager's default.
    #[arg(long)]
    config: Option<PathBuf>,
    /// Use this private state directory instead of the default.
    #[arg(long)]
    state_dir: Option<PathBuf>,
}

#[derive(Debug, clap::Subcommand)]
pub(super) enum Action {
    /// Install for this user, without starting or enabling the listener.
    Install {
        /// Working directory for all launches (default: current directory).
        #[arg(short = 'C', long)]
        directory: Option<PathBuf>,
        #[command(flatten)]
        paths: Paths,
    },
    /// Start now and wait for the web listener to be ready.
    Start,
    /// Stop the running service gracefully.
    Stop,
    /// Restart with the latest saved web defaults.
    Restart,
    /// Show startup policy, user lingering, service state and actual serving URL.
    Status,
    /// Start with the user manager (normally at login). Leave lingering unchanged.
    Enable,
    /// Enable at boot and after logout, not now. Turns on lingering for ALL this user's services.
    EnableBoot,
    /// Disable automatic startup for aw only. Leave the running service and lingering unchanged.
    Disable,
    /// Request a new five-minute code for the first browser, invalidating any earlier code.
    Pair,
    /// Stop, disable and remove the managed unit. Keep config, trust and history.
    Uninstall,
    /// Supervised entry point used only by the user unit.
    #[command(hide = true)]
    Run(Paths),
}

pub(super) fn dispatch(mut args: WebCommandCliArgs) -> Result<u8> {
    let Some(Command::Service { action }) = args.command.take() else {
        return run_agent(args.into_run());
    };
    if args.resources.session_resources.is_some() && !matches!(action, Action::Run(_)) {
        return Err(Error::Denied(
            "Session limits belong on the service launch, not service management",
        ));
    }
    match action {
        Action::Run(paths) => {
            let mut run = args.into_run();
            run.web_launch = aw::web::WebLaunch::systemd()?;
            run.config = paths.config;
            if paths.state_dir.is_some() {
                run.state_dir = paths.state_dir;
            }
            run_agent(run)
        }
        Action::Pair => {
            let (url, code) = runtime()?.block_on(aw::web::service::pairing_code())?;
            println!("aw web: {}", terminal::safe_text(&url));
            println!("Pairing code (one use, expires in 5 minutes): {code}");
            Ok(0)
        }
        Action::Install { directory, paths } => install(directory, paths),
        Action::Uninstall => uninstall(),
        Action::Status => status(),
        Action::Start => systemctl(&["start", UNIT]),
        Action::Restart => systemctl(&["restart", UNIT]),
        Action::Stop => systemctl(&["stop", UNIT]),
        Action::Enable => systemctl(&["enable", UNIT]),
        Action::EnableBoot => enable_boot(),
        Action::Disable => systemctl(&["disable", UNIT]),
    }
}

pub(super) fn require_defaults(cfg: &config::FileConfig) -> Result<()> {
    if cfg.web.is_none() {
        return Err(Error::Config("web service needs saved [web] settings; run aw web --web-save-defaults with your preferred web options first".into()));
    }
    Ok(())
}

fn user_manager() -> Result<process::Command> {
    let program = aw_platform::local_program(
        None,
        &[
            "/usr/bin/systemctl",
            "/run/current-system/sw/bin/systemctl",
            "/bin/systemctl",
        ],
    )
    .ok_or(Error::Unavailable(
        "systemctl is required for aw web service",
    ))?;
    let mut command = process::Command::new(program);
    command.args(["--user", "--no-pager", "--no-ask-password"]);
    Ok(command)
}

fn systemctl(args: &[&str]) -> Result<u8> {
    let status = user_manager()?.args(args).status()?;
    Ok(status.code().and_then(|n| n.try_into().ok()).unwrap_or(1))
}

fn loginctl(action: &str) -> Result<process::Command> {
    let program = aw_platform::local_program(
        None,
        &[
            "/usr/bin/loginctl",
            "/run/current-system/sw/bin/loginctl",
            "/bin/loginctl",
        ],
    )
    .ok_or(Error::Unavailable(
        "loginctl is required to manage user lingering",
    ))?;
    let uid =
        aw_platform::effective_uid().ok_or(Error::Denied("cannot determine web service owner"))?;
    let mut command = process::Command::new(program);
    command
        .args(["--no-pager", "--no-ask-password", action])
        .arg(uid.to_string());
    Ok(command)
}

fn property(command: &mut process::Command) -> Option<Vec<u8>> {
    let output = command.output().ok()?;
    output.status.success().then_some(output.stdout)
}

// enabled-runtime does not survive reboot. Don't infer a policy from a failed read.
fn enabled() -> Option<bool> {
    let mut command = user_manager().ok()?;
    command.args(["show", "--property=UnitFileState", "--value", UNIT]);
    match property(&mut command)?.trim_ascii() {
        b"enabled" => Some(true),
        b"disabled" | b"enabled-runtime" | b"masked" => Some(false),
        _ => None,
    }
}

fn lingering() -> Option<bool> {
    let mut command = loginctl("show-user").ok()?;
    command.args(["--property=Linger", "--value"]);
    match property(&mut command)?.trim_ascii() {
        b"yes" => Some(true),
        b"no" => Some(false),
        _ => None,
    }
}

fn startup_policy(enabled: Option<bool>, linger: Option<bool>) -> &'static str {
    match (enabled, linger) {
        (Some(true), Some(true)) => "at boot",
        (Some(true), Some(false)) => "at login",
        (Some(true), None) => "enabled, boot policy unknown",
        (Some(false), _) => "not enabled persistently",
        (None, _) => "unknown",
    }
}

fn status() -> Result<u8> {
    let code = systemctl(&["status", "--lines=0", UNIT])?;
    let linger = lingering();
    println!("Automatic startup: {}", startup_policy(enabled(), linger));
    println!(
        "User lingering (all services): {}",
        match linger {
            Some(true) => "yes",
            Some(false) => "no",
            None => "unknown",
        }
    );
    Ok(code)
}

#[test]
fn web_service_boot_requires_both_unit_and_user_policy() {
    assert_eq!(startup_policy(Some(true), Some(true)), "at boot");
    assert_eq!(startup_policy(Some(true), Some(false)), "at login");
    assert_eq!(
        startup_policy(Some(true), None),
        "enabled, boot policy unknown"
    );
    assert_eq!(
        startup_policy(Some(false), Some(true)),
        "not enabled persistently"
    );
}

fn enable_boot() -> Result<u8> {
    managed_unit(&unit_path()?)?;
    let already_lingering = lingering().ok_or(Error::Unavailable(
        "cannot read user lingering; check loginctl and systemd-logind before enabling boot startup",
    ))?;
    // Never change an account-wide setting for a missing or unusable unit.
    let code = systemctl(&["enable", UNIT])?;
    if code != 0 {
        return Ok(code);
    }
    if enabled() != Some(true) {
        return Err(Error::Unavailable(
            "cannot confirm persistent unit enablement; user lingering unchanged",
        ));
    }
    if !already_lingering {
        eprintln!("Enabling lingering for all user services, not just aw web.");
        let result = loginctl("enable-linger")?.status();
        if !result.is_ok_and(|status| status.success()) || lingering() != Some(true) {
            return Err(Error::Unavailable("aw-web.service enabled, but user lingering was not confirmed; check host policy and aw web service status"));
        }
    }
    println!("Enabled aw-web.service at boot. User lingering is on. Use aw web service start to run now.");
    Ok(0)
}

fn unit_path() -> Result<PathBuf> {
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".config"))
        })
        .ok_or(Error::Denied("set an absolute XDG_CONFIG_HOME or HOME"))?;
    Ok(config.join("systemd/user").join(UNIT))
}

fn literal(path: &Path) -> Result<String> {
    let value = path
        .to_str()
        .filter(|v| !v.chars().any(char::is_control))
        .ok_or(Error::Denied("service paths must be printable UTF-8"))?;
    Ok(value.replace('%', "%%"))
}

fn argument(path: &Path) -> Result<String> {
    let value = literal(&std::path::absolute(path)?)?;
    Ok(format!(
        "\"{}\"",
        value.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

fn unit(executable: &Path, directory: &Path, paths: &Paths) -> Result<String> {
    let directory = literal(directory)?;
    if directory.ends_with([' ', '\\']) {
        return Err(Error::Denied(
            "service working directory cannot end with space or backslash",
        ));
    }
    // ':' disables systemd environment expansion. No shell or forwarded argv.
    let mut command = format!("{} web service run", argument(executable)?);
    for (flag, path) in [
        ("--config-file", &paths.config),
        ("--state-dir", &paths.state_dir),
    ] {
        if let Some(path) = path {
            command.push_str(&format!(" {flag} {}", argument(path)?));
        }
    }
    let runtime = aw::web::service::RUNTIME_DIR;
    // Allow both node discovery and the 90-second certificate request before readiness.
    Ok(format!(
        "{HEADER}[Unit]
Description=aw web
StartLimitIntervalSec=120
StartLimitBurst=5

[Service]
Type=notify
NotifyAccess=main
WorkingDirectory={directory}
ExecStart=:{command}
RuntimeDirectory={runtime}
RuntimeDirectoryMode=0700
UMask=0077
KillSignal=SIGINT
KillMode=mixed
TimeoutStartSec=120
TimeoutStopSec=30
Restart=on-failure
RestartSec=10

[Install]
WantedBy=default.target
"
    ))
}

#[test]
fn web_service_unit_keeps_paths_literal_and_rejects_extra_directives() {
    let paths = Paths {
        config: Some("/tmp/a \"quote\" $HOME %i".into()),
        state_dir: None,
    };
    let exe = Path::new("/opt/aw/bin/aw");
    let text = unit(exe, Path::new("/work/100% ready"), &paths).unwrap();
    assert!(text.contains("WorkingDirectory=/work/100%% ready\n"));
    assert!(text.contains(
        r#"ExecStart=:"/opt/aw/bin/aw" web service run --config-file "/tmp/a \"quote\" $HOME %%i""#
    ));
    assert!(unit(exe, Path::new("/work\nExecStart=/bin/false"), &paths).is_err());
}

fn managed_unit(path: &Path) -> Result<String> {
    let file = aw_platform::open_nofollow_read(path)?;
    aw_platform::validate_private_file(&file)?;
    let mut contents = String::new();
    file.take(65536).read_to_string(&mut contents)?;
    if !contents.starts_with(HEADER) || contents.len() == 65536 {
        return Err(Error::Denied(
            "refusing to modify an unmanaged aw-web.service",
        ));
    }
    Ok(contents)
}

fn install(directory: Option<PathBuf>, paths: Paths) -> Result<u8> {
    require_defaults(&config::load(paths.config.as_deref())?)?;
    let directory = directory
        .as_deref()
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    if !directory.is_dir() {
        return Err(Error::Denied(
            "service working directory must be a directory",
        ));
    }
    let contents = unit(&env::current_exe()?, &directory, &paths)?;
    let path = unit_path()?;
    fs::create_dir_all(path.parent().unwrap())?;
    match aw_platform::open_private_new(&path) {
        Ok(mut file) => {
            file.write_all(contents.as_bytes())?;
            file.sync_all()?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if managed_unit(&path)? != contents {
                return Err(Error::Denied("unit differs; inspect it and uninstall before changing the executable or paths"));
            }
        }
        Err(e) => return Err(e.into()),
    }
    eprintln!("Installed {} for {}", path.display(), directory.display());
    let status = systemctl(&["daemon-reload"])?;
    if status == 0 {
        eprintln!(
            "Use aw web service start to run now, or aw web service enable for automatic startup."
        );
    }
    Ok(status)
}

fn uninstall() -> Result<u8> {
    let path = unit_path()?;
    let before = managed_unit(&path)?;
    let status = systemctl(&["disable", "--now", UNIT])?;
    if status != 0 {
        return Ok(status);
    }
    if managed_unit(&path)? != before {
        return Err(Error::Denied(
            "unit changed during uninstall; inspect it before retrying",
        ));
    }
    fs::remove_file(path)?;
    systemctl(&["daemon-reload"])
}
