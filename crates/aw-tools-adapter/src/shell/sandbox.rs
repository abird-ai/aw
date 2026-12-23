//! A host-selected Bash environment for the native shell and its Jobs.
use aw_agent_core::{Error, Result};
use aw_tools::{
    sandbox::ValidatedSandboxPolicy,
    sandbox_linux::{BwrapPlan, RuntimeDirectory},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Debug)]
struct Profile {
    root: PathBuf,
    runtime_sources: Vec<PathBuf>,
    plan: BwrapPlan,
}

/// Pinned Linux Bash, workspace and read-only runtimes. The host owns the grant.
#[derive(Clone, Debug)]
pub struct BashSandbox(Arc<Profile>);

impl BashSandbox {
    /// Pin the host's Bubblewrap executable, workspace and runtime directories.
    /// `bash` names the interpreter inside one of the guest runtime mounts.
    /// The host must control the launcher and runtime contents, including any
    /// bind mounts or hard links, for the lifetime of the profile. The workspace
    /// and private host state must be disjoint from those runtimes.
    pub fn prepare(
        launcher: &Path,
        policy: &ValidatedSandboxPolicy,
        runtime: &[RuntimeDirectory<'_>],
        bash: &Path,
    ) -> Result<Self> {
        let root = policy.root();
        if root == Path::new("/") || policy.network() {
            return Err(Error::Config(
                "isolated Bash requires a scoped workspace and disabled networking".into(),
            ));
        }
        if launcher.starts_with(root)
            || runtime
                .iter()
                .any(|dir| dir.source.starts_with(root) || root.starts_with(dir.source))
        {
            return Err(Error::Config(
                "isolated Bash requires a launcher and runtimes outside its workspace".into(),
            ));
        }
        let plan = BwrapPlan::prepare(launcher, policy, runtime, bash, &[])
            .map_err(|error| Error::Config(format!("invalid isolated Bash profile: {error:?}")))?;
        Ok(Self(Arc::new(Profile {
            root: root.to_owned(),
            runtime_sources: runtime.iter().map(|dir| dir.source.to_owned()).collect(),
            plan,
        })))
    }

    pub fn root(&self) -> &Path {
        &self.0.root
    }

    pub fn runtime_sources(&self) -> &[PathBuf] {
        &self.0.runtime_sources
    }

    /// Check both the configured workspace path and its current filesystem identity.
    pub fn matches_root(&self, root: &Path) -> Result<bool> {
        if root != self.root() {
            return Ok(false);
        }
        self.0
            .plan
            .matches_workspace(root)
            .map_err(|_| Error::Denied("isolated Bash workspace cannot be revalidated"))
    }

    /// Use only with a dedicated human PTY, not as a model command.
    pub fn interactive_bash(&self) -> Result<std::process::Command> {
        if !self.matches_root(self.root())? {
            return Err(Error::Denied(
                "sandbox workspace changed; cannot open terminal",
            ));
        }
        Ok(self.0.plan.private_pty_command())
    }

    pub(super) fn plan(&self) -> &BwrapPlan {
        &self.0.plan
    }
}
