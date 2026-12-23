//! Human launch selection. Agent policy is an input, never a grant to a PTY.
use super::*;
use aw::config::{HostConfirmation, ShellStartup, TerminalPreferences, TerminalTarget, UiConfig};
use aw::{Error, Result};
use std::path::Path;

#[derive(Clone, Default)]
pub(in crate::workspace) enum Execution {
    #[default]
    Local,
    #[cfg(target_os = "linux")]
    Sandbox(aw_tools_adapter::BashSandbox),
    Remote,
    #[cfg(unix)]
    Ssh(Arc<SshBinding>),
}

impl Execution {
    pub(in crate::workspace) fn capture(host: &crate::Host) -> Result<Self> {
        #[cfg(unix)]
        if let Some(binding) = &host.ssh_terminal {
            return Ok(Self::Ssh(binding.clone()));
        }
        if host.tools.execution_site != "local" || host.mcp.execution_site_binding()?.is_some() {
            return Ok(Self::Remote);
        }
        #[cfg(target_os = "linux")]
        if let Some(profile) = &host.bash_sandbox {
            return Ok(Self::Sandbox(profile.clone()));
        }
        Ok(Self::Local)
    }

    pub(in crate::workspace) fn select(
        &self,
        prefs: TerminalPreferences,
        ui: &UiConfig,
        root: Option<&Path>,
        directory: &Path,
    ) -> Result<Shell> {
        #[cfg(not(unix))]
        let _ = (root, directory);
        match self {
            #[cfg(unix)]
            Self::Ssh(binding) => return binding.select(prefs, root, directory).map(Shell::Ssh),
            Self::Remote => return Err(Error::Denied(
                "Remote execution has no authorized interactive PTY. Check --workspace-ssh-terminal. No local shell opened.",
            )),
            #[cfg(target_os = "linux")]
            Self::Sandbox(profile) if prefs.target == TerminalTarget::Session => {
                if root != Some(profile.root()) {
                    return Err(Error::Denied(
                        "Session root does not match its Bash sandbox. No shell opened.",
                    ));
                }
                return Ok(Shell::Sandbox {
                    profile: profile.clone(),
                    startup: prefs.startup,
                });
            }
            _ => (),
        }
        Ok(Shell::Local {
            path: ui.terminal_shell.as_deref().map(PathBuf::from),
            startup: prefs.startup,
            confirm: !matches!(self, Self::Local) || prefs.confirm_host == HostConfirmation::Always,
        })
    }
}

pub(in crate::workspace) enum Shell {
    #[cfg(unix)]
    Ssh(ssh::Launch),
    Local {
        path: Option<PathBuf>,
        startup: ShellStartup,
        confirm: bool,
    },
    #[cfg(target_os = "linux")]
    Sandbox {
        profile: aw_tools_adapter::BashSandbox,
        startup: ShellStartup,
    },
}

impl Shell {
    pub(in crate::workspace) fn needs_confirmation(&self) -> bool {
        match self {
            #[cfg(unix)]
            Self::Ssh(_) => true,
            Self::Local { confirm, .. } => *confirm,
            #[cfg(target_os = "linux")]
            Self::Sandbox { .. } => false,
        }
    }

    pub(in crate::workspace) fn uses_local_directory(&self) -> bool {
        matches!(self, Self::Local { .. })
    }

    fn spawn(
        self,
        root: PathBuf,
        owner: String,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> Result<Terminal> {
        match self {
            #[cfg(unix)]
            Self::Ssh(launch) => return launch.spawn(owner, notify),
            Self::Local { path, startup, .. } => {
                let (program, identity) = local_shell(path)?;
                let name = program
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("shell");
                let args = startup_args(name, startup)?;
                let label = site("Host", name, &identity);
                let mut options = Options::new(root, program, owner);
                options.site = label;
                options.args = args;
                if startup == ShellStartup::Clean {
                    Terminal::spawn(options, notify)
                } else {
                    Terminal::spawn_user_shell(options, notify)
                }
            }
            #[cfg(target_os = "linux")]
            Self::Sandbox { profile, startup } => {
                let mut command = profile.interactive_bash()?;
                command.args(startup_args("bash", startup)?);
                Terminal::spawn_prepared(
                    command,
                    "/workspace".into(),
                    owner,
                    site(
                        "Sandbox",
                        "bash",
                        &format!(
                            "{}@aw-sandbox",
                            aw_platform::local_principal().unwrap_or_default()
                        ),
                    ),
                    notify,
                )
            }
        }
        .map_err(|e| Error::Config(e.to_string()))
    }
}

fn site(boundary: &str, shell: &str, identity: &str) -> String {
    let mut label = aw::presentation::safe_text(&format!("{boundary} · {shell} · {identity}"))
        .replace(['\n', '\r', '\t'], " ");
    while label.len() > 128 {
        label.pop();
    }
    label
}

fn local_shell(configured: Option<PathBuf>) -> Result<(PathBuf, String)> {
    #[cfg(unix)]
    let (path, identity) = {
        let account = aw_platform::login_account();
        let user = account
            .as_ref()
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| aw_platform::local_principal().unwrap_or_default());
        let host = aw_platform::local_hostname().unwrap_or_else(|| "local".into());
        let path = configured
            .or_else(|| {
                std::env::var_os("SHELL")
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
            })
            .or_else(|| {
                account
                    .map(|(_, shell)| shell)
                    .filter(|s| !s.as_os_str().is_empty())
            })
            .or_else(|| {
                let pin = std::env::var_os("AW_BASH").map(PathBuf::from);
                crate::host_bash(pin.as_deref()).map(Path::to_owned)
            });
        (path, format!("{user}@{}", host.to_string_lossy()))
    };
    #[cfg(windows)]
    let (path, identity) = (
        configured.or_else(|| std::env::var_os("COMSPEC").map(PathBuf::from)),
        String::from("local"),
    );
    let path = path
        .filter(|p| aw_platform::local_program(Some(p), &[]).is_some())
        .ok_or_else(|| {
            Error::Config(
                "Shell unavailable. Choose an absolute executable in Settings → Terminal shell."
                    .into(),
            )
        })?;
    Ok((path, identity))
}

pub(super) fn startup_args(name: &str, startup: ShellStartup) -> Result<Vec<String>> {
    use ShellStartup::*;
    let args: &[&str] = match (name.trim_end_matches(".exe"), startup) {
        ("bash", Clean) => &["--noprofile", "--norc", "-i"],
        ("fish", Clean) => &["--no-config", "-i"],
        ("zsh", Clean) => &["-f", "-i"],
        ("bash" | "fish" | "zsh" | "sh" | "dash" | "ksh", Login) => &["-l", "-i"],
        ("bash" | "fish" | "zsh" | "sh" | "dash" | "ksh", _) => &["-i"],
        ("pwsh" | "powershell", Clean) => &["-NoProfile"],
        ("cmd", Clean) => &["/D"],
        (_, User) => &[],
        _ => return Err(Error::Config("This shell has no known login or clean startup flags. Choose User configuration or a supported shell.".into())),
    };
    Ok(args.iter().map(|s| (*s).to_owned()).collect())
}

impl Pool {
    pub(in crate::workspace) fn launch_shell(
        &self,
        root: PathBuf,
        shell: Shell,
        owner: String,
    ) -> Result<String> {
        self.launch_with(|tick| {
            shell.spawn(root, owner, move || {
                tick.send_modify(|n| *n = n.wrapping_add(1))
            })
        })
    }
}
