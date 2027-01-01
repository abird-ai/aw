//! ABI 3 host selections. Only Process owns the child and protocol pipes.
use super::{Command, Error, Options, Result, DEFINITION_ABI};

/// Explicit host policy for discovery, installation or restart. Passing
/// `&Options` selects trusted-host execution, never a sandbox fallback.
#[derive(Clone, Copy)]
pub enum ProcessLaunch<'a> {
    TrustedHost(&'a Options),
    /// Apply one installation budget to describe, invocation and replacement.
    Scoped(&'a ProcessLaunch<'a>, &'a aw_agent_core::ResourceDomain),
    #[cfg(all(target_os = "linux", feature = "linux-sandbox"))]
    Sandboxed(&'a SandboxedExtension),
}

impl<'a> From<&'a Options> for ProcessLaunch<'a> {
    fn from(options: &'a Options) -> Self {
        Self::TrustedHost(options)
    }
}

pub(super) struct DefinitionSpec {
    pub(super) id: String,
    pub(super) required_revision: Option<String>,
    pub(super) command: Command,
    pub(super) domain: Option<aw_agent_core::ResourceDomain>,
}

impl<'a> ProcessLaunch<'a> {
    pub fn resource_domain(self) -> Option<&'a aw_agent_core::ResourceDomain> {
        match self {
            Self::Scoped(_, domain) => Some(domain),
            _ => None,
        }
    }
    pub(super) fn sandboxed(self) -> bool {
        let launch = match self {
            Self::Scoped(launch, _) => *launch,
            _ => self,
        };
        !matches!(launch, Self::TrustedHost(_))
    }

    pub(super) fn specs(self) -> Result<Vec<DefinitionSpec>> {
        match self {
            Self::Scoped(launch, domain) => {
                if launch.resource_domain().is_some() {
                    return Err(Error::Denied("duplicate extension resource domain"));
                }
                let mut specs = launch.specs()?;
                for spec in &mut specs {
                    spec.domain = Some(domain.clone());
                }
                Ok(specs)
            }
            Self::TrustedHost(options) => {
                let (specs, tools, hooks) = options.parsed_for(DEFINITION_ABI)?;
                if !tools.is_empty() || !hooks.is_empty() {
                    return Err(Error::Denied(
                        "extension discovery cannot grant tools or hooks",
                    ));
                }
                Ok(specs
                    .into_iter()
                    .map(|spec| DefinitionSpec {
                        command: spec.command(),
                        domain: None,
                        id: spec.id,
                        required_revision: spec.required_revision,
                    })
                    .collect())
            }
            #[cfg(all(target_os = "linux", feature = "linux-sandbox"))]
            Self::Sandboxed(peer) => Ok(vec![DefinitionSpec {
                id: peer.id.clone(),
                required_revision: Some(peer.revision.as_str().to_owned()),
                command: peer.plan.command().into(),
                domain: None,
            }]),
        }
    }
}

#[cfg(all(target_os = "linux", feature = "linux-sandbox"))]
pub use linux::SandboxedExtension;

#[cfg(all(target_os = "linux", feature = "linux-sandbox"))]
mod linux {
    use super::{Error, ProcessLaunch, Result};
    use aw_control::process_extension::Token;
    use aw_tools::{
        sandbox::ValidatedSandboxPolicy,
        sandbox_linux::{BwrapPlan, RuntimeDirectory},
    };
    use std::{ffi::OsString, path::Path};

    /// One host-approved ABI 3 package. Every launch gets a fresh sandbox.
    /// Supply trusted Bubblewrap and runtime files, and a dedicated package
    /// directory without secrets, host sockets, or mutable source state.
    pub struct SandboxedExtension {
        pub(super) id: String,
        pub(super) revision: Token,
        pub(super) plan: BwrapPlan,
    }

    impl SandboxedExtension {
        /// Pin the read-only package at /workspace and the executable inside
        /// the runtime mounts. This does not launch code or grant any ports.
        pub fn prepare(
            id: &str,
            revision: &str,
            launcher: &Path,
            package: &ValidatedSandboxPolicy,
            runtime: &[RuntimeDirectory<'_>],
            executable: &Path,
            arguments: &[OsString],
        ) -> Result<Self> {
            aw_agent_core::extension_registry::validate_extension_id(id)?;
            let revision = Token::new(revision)
                .map_err(|_| Error::Denied("invalid extension manifest pin"))?;
            if package.network()
                || !package.writable_roots().is_empty()
                || package.root() == Path::new("/")
            {
                return Err(Error::Denied(
                    "extension needs a private read-only package without network",
                ));
            }
            let plan = BwrapPlan::prepare(launcher, package, runtime, executable, arguments)
                .map_err(|_| Error::Denied("cannot prepare extension sandbox"))?;
            Ok(Self {
                id: id.to_owned(),
                revision,
                plan,
            })
        }
    }

    impl<'a> From<&'a SandboxedExtension> for ProcessLaunch<'a> {
        fn from(peer: &'a SandboxedExtension) -> Self {
            Self::Sandboxed(peer)
        }
    }
}
