//! An explicit human route, never an interpretation of a read grant or MCP URL.
use super::{launch::startup_args, Options, Terminal};
use aw::config::{ShellStartup, TerminalPreferences, TerminalTarget};
use aw::{Error, Result};
use serde::Deserialize;
use std::{
    num::NonZeroU16,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Profile {
    execution_site: String,
    endpoint: String,
    user: String,
    host: String,
    port: Option<NonZeroU16>,
    session: Session,
    host_shell: Option<HostShell>,
}

#[derive(Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum Session {
    Host {},
    // Only a named server-side subsystem. No remote command fallback.
    Sandbox {
        subsystem: String,
        login_subsystem: Option<String>,
        clean_subsystem: Option<String>,
        shell: String,
        directory: String,
    },
    Unavailable {},
}

#[derive(Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct HostShell {
    program: String,
    directory: String,
}

pub(crate) struct Binding {
    path: PathBuf,
    profile: Profile,
    root: PathBuf,
    directory: PathBuf,
}

fn name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && !value.starts_with('-')
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

fn absolute(value: &str) -> bool {
    value.starts_with('/')
        && value.len() <= 2048
        && !value.split('/').any(|part| matches!(part, "." | ".."))
        && !value.chars().any(|c| {
            c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

impl Profile {
    fn validate(&self, binding: &aw_mcp::RemoteExecutionSite) -> Result<()> {
        let aw_mcp::Endpoint::Http { id, url, .. } = &binding.endpoint else {
            return Err(Error::Denied(
                "SSH terminal requires an exact remote execution site",
            ));
        };
        if self.execution_site != format!("{}={id}", binding.site) || &self.endpoint != url {
            return Err(Error::Denied(
                "SSH terminal profile does not match this execution site and endpoint",
            ));
        }
        let valid_session = match &self.session {
            Session::Host {} | Session::Unavailable {} => self.host_shell.is_some(),
            Session::Sandbox {
                subsystem,
                login_subsystem,
                clean_subsystem,
                shell,
                directory,
            } => {
                name(subsystem)
                    && name(shell)
                    && absolute(directory)
                    && login_subsystem.as_deref().is_none_or(name)
                    && clean_subsystem.as_deref().is_none_or(name)
            }
        };
        if !valid_session
            || !name(&self.user)
            || !(name(&self.host) || self.host.parse::<std::net::Ipv6Addr>().is_ok())
            || self.host_shell.as_ref().is_some_and(|h| {
                !absolute(&h.directory)
                    || !absolute(&h.program)
                    || !Path::new(&h.program)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .is_some_and(name)
            })
        {
            return Err(Error::Config(
                "Invalid SSH terminal destination, shell or subsystem".into(),
            ));
        }
        Ok(())
    }

    fn destination(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        format!(
            "{}@{host}:{}",
            self.user,
            self.port.map_or(22, NonZeroU16::get)
        )
    }
}

impl Binding {
    pub(crate) fn load(path: PathBuf, host: &crate::Host) -> Result<Arc<Self>> {
        let binding = host
            .mcp
            .execution_site_binding()?
            .ok_or(Error::Denied("SSH terminal requires --mcp-execution-site"))?;
        let root = host.tools.root.canonicalize()?;
        let directory = host.context.working_directory.clone();
        if binding.site != host.tools.execution_site
            || path.starts_with(&directory)
            || path.starts_with(&root)
        {
            return Err(Error::Denied("SSH terminal requires its exact execution site and a private profile outside the workspace"));
        }
        let (_lease, profile) = crate::private_approval::open_private_approval::<Profile>(&path)?;
        profile.validate(&binding)?;
        Ok(Arc::new(Self {
            path,
            profile,
            root,
            directory,
        }))
    }

    pub(in crate::workspace) fn select(
        self: &Arc<Self>,
        prefs: TerminalPreferences,
        root: Option<&Path>,
        directory: &Path,
    ) -> Result<Launch> {
        if root != Some(self.root.as_path()) || directory != self.directory {
            return Err(Error::Denied(
                "Session directory changed. Reopen with its own SSH terminal profile.",
            ));
        }
        let profile = &self.profile;
        let (boundary, shell, directory, request) = match (&profile.session, prefs.target) {
            (Session::Unavailable {}, TerminalTarget::Session) => {
                return Err(Error::Denied(
                    "Remote session has no authorized PTY. No host shell opened.",
                ))
            }
            (
                Session::Sandbox {
                    subsystem,
                    login_subsystem,
                    clean_subsystem,
                    shell,
                    directory,
                },
                TerminalTarget::Session,
            ) => {
                let subsystem = match prefs.startup {
                    ShellStartup::User => subsystem,
                    ShellStartup::Login => login_subsystem.as_ref().ok_or(Error::Denied(
                        "No login subsystem authorized for this remote sandbox",
                    ))?,
                    ShellStartup::Clean => clean_subsystem.as_ref().ok_or(Error::Denied(
                        "No clean subsystem authorized for this remote sandbox",
                    ))?,
                };
                (
                    "Sandbox",
                    shell.as_str(),
                    directory,
                    Request::Subsystem(subsystem.clone()),
                )
            }
            (Session::Host {}, TerminalTarget::Session) | (_, TerminalTarget::Host) => {
                let host = profile.host_shell.as_ref().ok_or(Error::Denied(
                    "No independent SSH host shell is authorized for this session",
                ))?;
                let shell = Path::new(&host.program)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or(Error::Denied("Invalid remote shell"))?;
                let flags = startup_args(shell, prefs.startup)?;
                // sshd passes a command string to the account shell. Only the
                // owner-approved paths and built-in startup flags enter it.
                let quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
                let command = format!(
                    "test -t 0 && cd {} && exec {} {}",
                    quote(&host.directory),
                    quote(&host.program),
                    flags.join(" ")
                );
                ("Host", shell, &host.directory, Request::Command(command))
            }
        };
        let site = format!("SSH · {boundary} · {shell} · {}", profile.destination());
        if site.len() > 128 {
            return Err(Error::Limit(
                "SSH terminal identity exceeds the terminal label limit",
            ));
        }
        Ok(Launch {
            binding: self.clone(),
            site,
            directory: directory.into(),
            request,
        })
    }
}

enum Request {
    Subsystem(String),
    Command(String),
}

pub(in crate::workspace) struct Launch {
    binding: Arc<Binding>,
    site: String,
    directory: PathBuf,
    request: Request,
}

impl Launch {
    pub(in crate::workspace) fn label(&self) -> String {
        format!("{} · {}", self.site, self.directory.display())
    }

    pub(in crate::workspace) fn confirmation(&self) -> String {
        let detail = match &self.request {
            Request::Subsystem(name) => format!("Server-managed sandbox subsystem: {name}"),
            Request::Command(_) => {
                "Outside the sandbox, with the SSH account's host permissions.".into()
            }
        };
        format!(
            "Open an SSH terminal?\n\n{}\nSite: {}\nDirectory: {:?}\n{detail}\n\
             Agent tools are unchanged.\n\nY  Connect     Esc  Cancel",
            self.site, self.binding.profile.execution_site, self.directory
        )
    }

    pub(super) fn spawn(
        self,
        owner: String,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> Result<Terminal> {
        // Check for withdrawal or replacement after the user confirmed. Keep
        // the short policy lease through spawn, not for the life of the shell.
        let (_lease, current) = crate::private_approval::open_private_approval::<Profile>(
            &self.binding.path,
        )
        .map_err(|_| Error::Denied("SSH terminal profile unavailable. No connection attempted."))?;
        if current != self.binding.profile {
            return Err(Error::Denied(
                "SSH terminal profile changed. Reopen the Workspace before connecting.",
            ));
        }
        let ssh = aw_platform::local_program(
            None,
            &["/usr/bin/ssh", "/bin/ssh", "/run/current-system/sw/bin/ssh"],
        )
        .ok_or(Error::Denied(
            "OpenSSH client unavailable. No local shell opened.",
        ))?;
        // Never open a remote pathname on this machine. SSH owns host-key
        // verification and key authentication; no prompts, local escapes,
        // client config hooks, multiplexing, forwarded credentials or sockets.
        let mut options = Options::new("/", ssh, owner);
        options.site = self.site;
        options.args = [
            "-F",
            "none",
            "-tt",
            "-e",
            "none",
            "-oBatchMode=yes",
            "-oStrictHostKeyChecking=yes",
            "-oUpdateHostKeys=no",
            "-oClearAllForwardings=yes",
            "-oIdentityAgent=none",
            "-oConnectTimeout=10",
            "-oServerAliveInterval=15",
            "-oServerAliveCountMax=3",
            "-l",
            &current.user,
            "-p",
            &current.port.map_or(22, NonZeroU16::get).to_string(),
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let request = match self.request {
            Request::Subsystem(name) => {
                options.args.push("-s".into());
                name
            }
            Request::Command(command) => command,
        };
        options.args.extend(["--".into(), current.host, request]);
        let mut terminal =
            Terminal::spawn(options, notify).map_err(|err| Error::Config(err.to_string()))?;
        terminal.root = self.directory;
        Ok(terminal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_route_never_substitutes_for_a_missing_session_pty() {
        let mut profile: Profile = serde_json::from_value(serde_json::json!({
            "execution_site":"builder=tools", "endpoint":"https://example.invalid/mcp",
            "host":"builder.test", "user":"dev", "session":{"kind":"unavailable"},
            "host_shell":{"program":"/bin/bash","directory":"/work/engineer's files"}
        }))
        .unwrap();
        let site = aw_mcp::RemoteExecutionSite {
            site: "builder".into(),
            endpoint: aw_mcp::Endpoint::Http {
                id: "tools".into(),
                url: profile.endpoint.clone(),
                bearer_env: Some("TOOL_KEY".into()),
                ca_file: None,
            },
        };
        profile.validate(&site).unwrap();
        let original = std::mem::replace(&mut profile.endpoint, "https://other.invalid/mcp".into());
        assert!(profile.validate(&site).is_err());
        profile.endpoint = original;
        let binding = Arc::new(Binding {
            path: "/not-opened".into(),
            profile,
            root: "/project".into(),
            directory: "/session".into(),
        });
        let root = Some(binding.root.as_path());
        let mut prefs = TerminalPreferences::default();
        assert!(binding.select(prefs, root, &binding.directory).is_err());
        prefs.target = TerminalTarget::Host;
        assert!(binding.select(prefs, root, Path::new("/other")).is_err());
        let launch = binding.select(prefs, root, &binding.directory).unwrap();
        assert!(launch.confirmation().contains("dev@builder.test:22"));
        let Request::Command(command) = launch.request else {
            panic!("expected explicit host shell")
        };
        assert_eq!(
            command,
            r"test -t 0 && cd '/work/engineer'\''s files' && exec '/bin/bash' -i"
        );
    }
}
