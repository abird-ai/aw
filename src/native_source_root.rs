//! Explicit, local stdio startup of one existing native Git-backed Actor.
//! The original Store, Git host and Actor own all effects; no ambient tool
//! configuration and no implicit source grant or Agent opening.
use crate::git_maintenance::{canonical_private_directory, overlaps};
use aw::{
    config::Settings,
    sessions::{self, PersistentSession},
    Agent, Error, PrincipalId, Result,
};
use aw_agent_core::{DriverKey, SandboxDriverRegistry, SourceAccess};
use aw_git::source_driver::GitSourceDriver;
use aw_host::{
    source_filesystem::NativeFilesystemDriver,
    source_git::{GitNativeSourceHost, GitNativeSourceResolver},
};
use aw_store::{AgentAdmission, AgentLifecycle, SessionBinding, SessionInfo, SessionStore};
use aw_store_api::SessionBackend;
use aw_tools::filesystem::{access::Action, schema::Tool};
use aw_tools_adapter::{LocalToolOptions, ToolMode};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Debug)]
pub(crate) struct Selection {
    pub root: PathBuf,
    pub grant_rev: u64,
    pub open_rev: Option<u64>,
}

pub(crate) struct Activation<'a> {
    pub sandbox_definitions: SandboxDriverRegistry,
    pub manager: &'a PrincipalId,
    pub session: &'a SessionInfo,
    pub branch: &'a str,
    pub startup: Option<&'a aw_store::LocalAgentStartup>,
    pub binding: SessionBinding,
    pub settings: &'a Settings,
    pub tools: &'a LocalToolOptions,
    pub account: Option<&'a str>,
    pub retry: aw::retry::RetryPolicy,
    pub scheduled_retry: aw_store::RetryPolicy,
}

pub(crate) struct Activated {
    pub persistent: PersistentSession,
    pub agent: Agent,
    pub owner: aw::actor_owner::Service,
    pub jobs: Option<Arc<aw_tools_adapter::job_runtime::JobRuntime>>,
    pub withdrawal: Arc<Withdrawal>,
}

/// The same live approval used by the native route and journal. Stdio
/// authenticates the bound local host; it cannot name another authority.
pub(crate) struct Withdrawal(GitNativeSourceHost);

impl aw::headless::LiveSourceWithdrawalPort for Withdrawal {
    fn request_withdrawal(&self) -> bool {
        self.0.request_withdrawal()
    }
}

/// A foreground Graph requires both the constructor and an eligible peer.
pub(crate) fn require_native_tools(mode: ToolMode, names: &[String]) -> Result<bool> {
    let graph = names.iter().any(|name| name == "batch");
    if !matches!(mode, ToolMode::ReadOnly | ToolMode::Workspace)
        || names.is_empty()
        || names.iter().collect::<BTreeSet<_>>().len() != names.len()
        || (graph
            && !names
                .iter()
                .any(|name| Tool::from_name(name).is_some_and(|tool| tool.graph_eligible())))
        || names.iter().any(|name| {
            name != "batch"
                && Tool::from_name(name).is_none_or(|tool| {
                    tool == Tool::Remove
                        || (mode == ToolMode::ReadOnly && tool.action() != Action::Read)
                })
        })
    {
        return Err(Error::Denied(
            "native source RPC requires an explicit non-Remove native filesystem tool set",
        ));
    }
    Ok(graph)
}

fn require_disjoint(a: &Path, b: &Path) -> Result<()> {
    if overlaps(a, b)
        || aw_platform::DirectoryIdentity::open(a)?.identity()?
            == aw_platform::DirectoryIdentity::open(b)?.identity()?
    {
        return Err(Error::Denied(
            "native source execution overlaps private host state",
        ));
    }
    Ok(())
}

impl Selection {
    /// The two CAS decisions are explicit operator inputs. Reopening a
    /// Store creates a new independent live policy, never restores a grant.
    pub(crate) fn activate(&self, store: SessionStore, input: Activation<'_>) -> Result<Activated> {
        let Activation {
            sandbox_definitions,
            manager,
            session,
            branch,
            startup,
            binding,
            settings,
            tools,
            account,
            retry,
            scheduled_retry,
        } = input;
        if self.grant_rev > i64::MAX as u64
            || self
                .open_rev
                .is_some_and(|rev| rev == 0 || rev > i64::MAX as u64)
        {
            return Err(Error::Denied(
                "native source startup requires valid exact revisions",
            ));
        }
        let graph = require_native_tools(tools.mode, &tools.selected_tools)?;
        sessions::check_binding(&binding, &session.binding, false)?;
        if tools.root != binding.tool_root
            || tools.execution_site != "local"
            || tools.process_input
            || (tools.require_write_approval
                && tools.selected_tools.iter().any(|name| name == "write"))
            || tools.allow_agent_graph
            || tools.allow_wake
            || tools.operation_router.is_installed()?
        {
            return Err(Error::Denied(
                "native source startup cannot use another execution route",
            ));
        }
        let state = store
            .directory()
            .ok_or(Error::Denied("native source startup needs a private Store"))?;
        canonical_private_directory(state)?;
        canonical_private_directory(&self.root)?;
        require_disjoint(state, &self.root)?;
        if !matches!(
            store.session_target(manager, &session.id)?,
            aw_store::SessionExecutionTarget::Local { .. }
        ) {
            return Err(Error::Denied(
                "native source startup requires the existing local Session",
            ));
        }
        let info = store.agent_binding(manager, &session.id, branch)?;
        if info.session_id != session.id {
            return Err(Error::Denied(
                "native source startup requires the exact Session",
            ));
        }
        let reference = info.canonical_ref();
        let execution = store.agent_execution_binding(manager, &reference)?;
        let writer = store.workspace_writer(manager, None, &session.workspace_id)?;
        if startup.is_some_and(|pin| {
            pin.binding() != &execution || pin.writer_epoch() != writer.writer_epoch
        }) {
            return Err(Error::Conflict(
                "native source startup owner or writer changed",
            ));
        }
        store.actor_input_writer_fence(manager, &session.id, writer.writer_epoch)?;
        if writer.state != "active" {
            return Err(Error::Denied(
                "native source startup needs its active original writer",
            ));
        }
        let snapshot = store.agent_get(manager, &reference)?;
        if snapshot.lifecycle != AgentLifecycle::Open
            || self.open_rev.is_some() && !snapshot.caller_permissions.manage
            || self.open_rev.is_some_and(|rev| rev != snapshot.rev)
            || (snapshot.admission == AgentAdmission::Held && self.open_rev.is_none())
        {
            return Err(Error::Denied(
                "native source startup needs open admission or its explicit current open revision",
            ));
        }
        if store.sandbox_grant_status(manager, &reference)?.revision != self.grant_rev {
            return Err(Error::Conflict("stale Sandbox grant revision"));
        }
        let view = store.read_agent_branch_view(manager, &session.id, execution.branch_id())?;
        if view.branch.active_run.is_some() || view.history.needs_reconciliation {
            return Err(Error::Denied(
                "native source startup cannot bypass unresolved original execution",
            ));
        }

        let git = store.source_driver_handle::<GitSourceDriver>(&DriverKey::builtin("git")?)?;
        let resolver = GitNativeSourceResolver::new(store.clone(), git.clone())?;
        let user = store.current_user(manager)?.user_id;
        let (approval, actor) = resolver.provision_configured_approval_with(
            manager,
            &self.root,
            |sandbox, spec, sources| {
                if spec.agent_ref != reference
                    || snapshot.sandbox_ref.as_deref() != Some(sandbox.canonical_ref.as_str())
                    || sandbox.tool_root != binding.tool_root
                    || sandbox.working_directory != binding.working_directory
                    || spec.base != binding.tool_root
                    || sources.len() != sandbox.sources.len()
                    || (spec.actor != *manager && spec.actor != session.owner)
                    || store.current_user(&spec.actor)?.user_id != user
                {
                    return Err(Error::Denied(
                        "native approval differs from its exact local Actor and complete layout",
                    ));
                }
                store.actor_input_writer_fence(&spec.actor, &session.id, writer.writer_epoch)?;
                require_disjoint(state, &spec.base)?;
                require_disjoint(&self.root, &spec.base)?;
                if tools.selected_tools.iter().any(|name| {
                    Tool::from_name(name).is_some_and(|tool| tool.action() != Action::Read)
                }) && !spec
                    .directories
                    .iter()
                    .any(|directory| directory.access == SourceAccess::ReadWrite)
                {
                    return Err(Error::Denied(
                        "native source tool selection exceeds independent approval",
                    ));
                }
                Ok(spec.actor.clone())
            },
        )?;
        let selected = aw::configured_provider_selection_for_actor(
            settings,
            actor.clone(),
            store.clone(),
            account,
        )?;
        let native = NativeFilesystemDriver.register(&sandbox_definitions)?;
        let host = GitNativeSourceHost::new(approval, git, sandbox_definitions, native)?;

        // Fresh live authority cannot match a previous process's grant.
        // Only the explicit CAS requested at startup can publish it.
        host.publish_grant(manager, self.grant_rev)?;
        let builder = Agent::builder_from_selection(selected.selection, selected.options);
        let (mut agent, source, jobs) = if graph {
            // Never pass an ambient or packaged shell to the native Graph.
            let mut fixed = tools.clone();
            fixed.bash = None;
            let (agent, source, jobs) =
                host.build_execution_with_graph(&store, actor.clone(), execution, builder, &fixed)?;
            (agent, source, Some(jobs))
        } else {
            let (agent, source) =
                host.build_execution(&store, actor.clone(), execution, builder, tools)?;
            (agent, source, None)
        };
        agent.set_pre_dispatch_policy(retry)?;
        if let Some(rev) = self.open_rev {
            store.agent_open_with_source(manager, rev, &source)?;
        }
        let (view, handle) = store.activate_with_source(&source)?;
        let journal = handle.clone().with_retry_policy(scheduled_retry)?;
        agent.load_history(view.history, Some(Arc::new(journal)))?;
        let owner =
            aw::actor_owner::Service::attach_for_agent_with_source(store.clone(), &agent, source)?;
        let persistent = PersistentSession {
            store,
            actor,
            handle,
            binding,
            allow_transfer: false,
        };
        Ok(Activated {
            persistent,
            agent,
            owner,
            jobs,
            withdrawal: Arc::new(Withdrawal(host)),
        })
    }
}
