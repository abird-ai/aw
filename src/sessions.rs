//! Application-owned durable session composition. Neither view nor stored data
//! constructs credentials, grants or provider clients. The current host does so.
pub mod branch_view;
use crate::{
    config::{Profile, Settings},
    context::ExecutionContext,
    LocalToolOptions,
};
use aw_agent_core::{Agent, Error, PrincipalId, Result};
use aw_store::{
    BranchInfo, ContextInfo, SessionBinding, SessionHandle, SessionInfo, SessionStore, SessionView,
};
use aw_store_api::SessionBackend;
#[cfg(feature = "jsonl")]
use aw_store_api::SessionCursor;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// Host-resolved bounds for new SQLite operations, never replay permission.
pub fn scheduled_retry_policy(config: &crate::config::FileConfig) -> Result<aw_store::RetryPolicy> {
    Ok(operation_policy(config.scheduled_retry_settings()?))
}

fn operation_policy(retry: crate::config::ScheduledRetrySettings) -> aw_store::RetryPolicy {
    aw_store::RetryPolicy {
        mode: if retry.autonomous {
            aw_store::RetryMode::Autonomous
        } else {
            aw_store::RetryMode::Interactive
        },
        restart: retry.restart,
        retry_unknown: false,
        max_attempts: retry.max_attempts,
        max_elapsed_ms: retry.max_elapsed_ms,
        initial_backoff_ms: retry.backoff.initial_ms,
        max_backoff_ms: retry.backoff.maximum_ms,
        periodic_ms: retry.backoff.periodic_ms,
    }
}

pub fn default_directory() -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("AW_STATE_DIR") {
        return Ok(PathBuf::from(p));
    }
    let base = if let Some(p) = std::env::var_os("XDG_STATE_HOME") {
        PathBuf::from(p)
    } else {
        PathBuf::from(std::env::var_os("HOME").ok_or_else(|| {
            Error::Config(
                "HOME/XDG_STATE_HOME missing; set --state-dir or --state-memory-only".into(),
            )
        })?)
        .join(".local/state")
    };
    Ok(base.join("abird/aw"))
}

/// Open the product's exclusive SQLite owner with its installed definitions.
/// Only trusted host executable configuration is consulted; no repository
/// discovery, materialization, grant issuance, or activation occurs here.
pub fn open_sqlite_owner(directory: &Path) -> Result<SessionStore> {
    open_sqlite_owner_with_definitions(directory).map(|(store, _)| store)
}

/// A trusted opening host may compose additional native definitions on this
/// same root. Existing Store readers never receive a registry publisher.
pub fn open_sqlite_owner_with_definitions(
    directory: &Path,
) -> Result<(SessionStore, aw_agent_core::ExtensionRegistry)> {
    #[cfg(feature = "workspace")]
    {
        let git = std::env::var_os("AW_GIT")
            .map(PathBuf::from)
            .or_else(|| option_env!("AW_DEFAULT_GIT").map(PathBuf::from));
        open_sqlite_owner_with_git(directory, git.as_deref())
    }
    #[cfg(not(feature = "workspace"))]
    open_owner(directory, aw_agent_core::ExtensionRegistry::new())
}

#[cfg(feature = "workspace")]
fn open_sqlite_owner_with_git(
    directory: &Path,
    git: Option<&Path>,
) -> Result<(SessionStore, aw_agent_core::ExtensionRegistry)> {
    let definitions = aw_agent_core::ExtensionRegistry::new();
    if let Some(executable) = git {
        aw_git::source_driver::GitSourceDriver::new(executable)?
            .register(&definitions.source_drivers())?;
    }
    open_owner(directory, definitions)
}

fn open_owner(
    directory: &Path,
    definitions: aw_agent_core::ExtensionRegistry,
) -> Result<(SessionStore, aw_agent_core::ExtensionRegistry)> {
    let store = SessionStore::open_with_sources(
        directory,
        definitions.source_drivers(),
        Default::default(),
    )?;
    Ok((store, definitions))
}

pub fn actor(_context: &ExecutionContext, web: bool) -> Result<PrincipalId> {
    if web {
        PrincipalId::new("browser:paired")
    } else {
        PrincipalId::new(aw_platform::local_principal()?)
    }
}

#[cfg(feature = "jsonl")]
pub fn jsonl_store(directory: &Path) -> Result<aw_store_jsonl::JsonlStore> {
    if aw_platform::secure_private_files_supported() {
        aw_platform::ensure_private_dir(directory)
            .map_err(|_| Error::Denied("JSONL state directory is not private"))?;
    } else if !directory.exists() {
        std::fs::create_dir_all(directory)?;
    }
    aw_store_jsonl::JsonlStore::open(directory.join("sessions-jsonl"))
}

pub fn destination_fingerprint(profile: &Profile) -> Result<String> {
    crate::config::destination_fingerprint(profile)
}

/// Initial display label for a Session. Keep the prompt itself intact for admission.
pub fn prompt_title(prompt: &str) -> &str {
    use unicode_segmentation::UnicodeSegmentation;
    let text = prompt.trim_start();
    let mut end = 0;
    for (offset, grapheme) in text.grapheme_indices(true).take(100) {
        let next = offset + grapheme.len();
        if next > 160 || grapheme.chars().any(char::is_control) {
            break;
        }
        end = next;
    }
    let title = text[..end].trim_end();
    if title.is_empty() {
        "New agent"
    } else {
        title
    }
}

pub fn binding(
    settings: &Settings,
    context: &ExecutionContext,
    tools: &LocalToolOptions,
) -> Result<SessionBinding> {
    let profile = &settings.profile;
    let fingerprint = destination_fingerprint(profile)?;
    Ok(SessionBinding {
        working_directory: context.working_directory.clone(),
        tool_root: tools.root.canonicalize()?,
        system_prompt: settings.system_prompt.clone(),
        profile_hint: settings.profile_name.clone(),
        model_hint: profile
            .model
            .clone()
            .ok_or_else(|| Error::Config("model required before creating a session".into()))?,
        destination_fingerprint: fingerprint,
    })
}

#[derive(Clone)]
pub struct PersistentSession {
    pub store: SessionStore,
    pub actor: PrincipalId,
    pub handle: SessionHandle,
    pub binding: SessionBinding,
    pub allow_transfer: bool,
}
impl PersistentSession {
    /// Bind retry settings to the selected owner, never to the viewer or launch directory.
    pub fn bind_scoped_retries(
        &mut self,
        policy: &crate::config::ModelPolicies,
    ) -> Result<crate::retry::RetryPolicy> {
        let mut scope = crate::config::ModelScope {
            user: Some(self.actor.clone()),
            project: Some(self.binding.working_directory.clone()),
            ..Default::default()
        };
        if policy.needs_workspace() {
            let info = self.store.session(&self.actor, self.handle.session_id())?;
            let workspace = self
                .store
                .workspace(&self.actor, None, &info.workspace_id)?;
            if workspace.id != info.workspace_id {
                return Err(Error::Denied("Session Workspace identity changed"));
            }
            scope.organization = Some(workspace.domain_id);
            scope.workspace = Some(workspace.id);
        }
        let config = crate::config::FileConfig {
            model_policy: policy.clone(),
            model_scope: scope,
            ..Default::default()
        };
        let pre_dispatch = config.retry_settings(None)?.policy;
        self.handle = self.retry_handle(&config)?;
        Ok(pre_dispatch)
    }

    /// Preferences only govern new operations. Only explicit limits can
    /// further constrain a previously authorized retry.
    pub fn retry_handle(&self, config: &crate::config::FileConfig) -> Result<SessionHandle> {
        let retry = config.scheduled_retry_settings()?;
        let limits = retry.limits;
        self.handle
            .clone()
            .with_retry_policy(operation_policy(retry))?
            .with_retry_ceilings(aw_store::RetryCeilings {
                max_attempts: limits.max_attempts,
                max_elapsed_ms: limits.max_elapsed_ms,
                autonomous: limits.autonomous,
                restart: limits.restart,
            })
    }

    pub fn create(
        store: SessionStore,
        actor: PrincipalId,
        binding: SessionBinding,
        title: &str,
    ) -> Result<Self> {
        let (s, b) = store.create(&actor, title, binding.clone())?;
        let (_, handle) = store.activate(&actor, &s.id, &b.id)?;
        Ok(Self {
            store,
            actor,
            handle,
            binding,
            allow_transfer: false,
        })
    }
    pub fn create_in_workspace(
        store: SessionStore,
        actor: PrincipalId,
        binding: SessionBinding,
        title: &str,
        domain: Option<&str>,
        workspace: Option<&str>,
        target: Option<aw_store::SessionExecutionTarget>,
    ) -> Result<Self> {
        let (s, b) =
            store.create_in_workspace(&actor, title, binding.clone(), domain, workspace, target)?;
        let (_, handle) = store.activate(&actor, &s.id, &b.id)?;
        Ok(Self {
            store,
            actor,
            handle,
            binding,
            allow_transfer: false,
        })
    }
    /// Canonical startup never permits a binding transfer or a branch-name fallback.
    pub fn open_local_agent(
        store: SessionStore,
        actor: PrincipalId,
        binding: SessionBinding,
        startup: &aw_store::LocalAgentStartup,
    ) -> Result<Self> {
        let (view, handle) = store.activate_local_agent(&actor, startup)?;
        check_binding(&binding, &view.session.binding, false)?;
        Ok(Self {
            store,
            actor,
            handle,
            binding,
            allow_transfer: false,
        })
    }

    pub fn open(
        store: SessionStore,
        actor: PrincipalId,
        binding: SessionBinding,
        session: &str,
        branch: &str,
        allow_transfer: bool,
    ) -> Result<Self> {
        let (view, handle) = store.activate(&actor, session, branch)?;
        check_binding(&binding, &view.session.binding, allow_transfer)?;
        if !matches!(
            store.session_target(&actor, session)?,
            aw_store::SessionExecutionTarget::Local { .. }
        ) {
            return Err(Error::Denied("this Session targets a remote Machine/Fleet; Phase 13 has no QUIC execution dispatcher yet"));
        }
        Ok(Self {
            store,
            actor,
            handle,
            binding,
            allow_transfer,
        })
    }
    pub fn view(&self) -> Result<SessionView> {
        self.handle.view()
    }
    pub fn apply(&self, agent: &mut Agent) -> Result<()> {
        self.apply_with_journal(agent, self.handle.clone())
    }

    /// Scope comes from the execution host, never the saved Session transcript.
    pub fn apply_with_retry(
        &self,
        agent: &mut Agent,
        config: &crate::config::FileConfig,
    ) -> Result<()> {
        self.apply_with_journal(agent, self.retry_handle(config)?)
    }

    fn apply_with_journal(&self, agent: &mut Agent, journal: SessionHandle) -> Result<()> {
        let view = self.view()?;
        let binding = self
            .store
            .agent_binding(&self.actor, &view.session.id, &view.branch.id)?;
        let target = binding.into_execution_binding()?;
        if agent
            .execution_binding()
            .is_some_and(|current| current != &target)
        {
            *agent = agent.fresh_execution_identity()?;
        }
        agent.load_history(view.history, Some(Arc::new(journal)))?;
        agent.bind_execution_owner(target)
    }
    pub fn new_session(&self, title: &str) -> Result<Self> {
        let info = self.store.session(&self.actor, self.handle.session_id())?;
        let target = self
            .store
            .session_target(&self.actor, self.handle.session_id())?;
        let (s, b) = self.store.create_in_workspace(
            &self.actor,
            title,
            self.binding.clone(),
            None,
            Some(&info.workspace_id),
            Some(target),
        )?;
        let (_, handle) = self.store.activate(&self.actor, &s.id, &b.id)?;
        Ok(Self {
            store: self.store.clone(),
            actor: self.actor.clone(),
            handle,
            binding: self.binding.clone(),
            allow_transfer: false,
        })
    }
    pub fn open_session(&self, session: &str, branch: &str) -> Result<Self> {
        Self::open(
            self.store.clone(),
            self.actor.clone(),
            self.binding.clone(),
            session,
            branch,
            self.allow_transfer && session == self.handle.session_id(),
        )
    }
    /// Reactivate an already-saved Session using its own durable binding.
    ///
    /// This is intentionally separate from `open_session`, which validates that
    /// the caller is not trying to move a Session into the caller's current
    /// directory/tool root/destination. Native workspace selection uses this
    /// method and then reconstructs the Host from the returned saved binding.
    pub fn open_saved(
        store: SessionStore,
        actor: PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<Self> {
        let (view, handle) = store.activate(&actor, session, branch)?;
        if !matches!(
            store.session_target(&actor, session)?,
            aw_store::SessionExecutionTarget::Local { .. }
        ) {
            return Err(Error::Denied(
                "this Session targets a remote Machine/Fleet; local workspace selection cannot dispatch it",
            ));
        }
        Ok(Self {
            store,
            actor,
            handle,
            binding: view.session.binding,
            allow_transfer: false,
        })
    }

    pub fn open_saved_session(&self, session: &str, branch: &str) -> Result<Self> {
        Self::open_saved(self.store.clone(), self.actor.clone(), session, branch)
    }

    /// Explicit disclosure transition used by reviewed shared-Session flows.
    ///
    /// This preserves root/system-instruction equality while allowing the
    /// destination/account fingerprint to differ. Calling this method is the
    /// explicit context-transfer decision; ordinary Session open never gains
    /// this behavior implicitly.
    pub fn open_session_with_context_transfer(&self, session: &str, branch: &str) -> Result<Self> {
        Self::open(
            self.store.clone(),
            self.actor.clone(),
            self.binding.clone(),
            session,
            branch,
            true,
        )
    }
    pub fn switch_branch(&self, branch: &str) -> Result<Self> {
        self.open_session(self.handle.session_id(), branch)
    }
    pub fn fork(&self, name: &str, at: Option<&str>) -> Result<Self> {
        let b = self.handle.branch()?;
        let next = self.store.fork(
            &self.actor,
            self.handle.session_id(),
            name,
            at.unwrap_or(&b.head),
        )?;
        self.switch_branch(&next.id)
    }
    pub fn checkpoint(&self, summary: &str) -> Result<Self> {
        let b = self.handle.branch()?;
        let next = self.store.checkpoint(
            &self.actor,
            self.handle.session_id(),
            &b.id,
            b.revision,
            summary,
        )?;
        self.switch_branch(&next.id)
    }
    pub fn list(&self) -> Result<Vec<SessionInfo>> {
        self.store.list(&self.actor)
    }
    /// Selected Agent presentation, not the shared backing history label.
    pub fn agent_snapshot(&self) -> Result<aw_store::AgentSnapshot> {
        self.store.branch_agent_snapshot(
            &self.actor,
            self.handle.session_id(),
            &self.handle.branch()?.id,
        )
    }
    pub fn branches(&self) -> Result<Vec<BranchInfo>> {
        self.store.branches(&self.actor, self.handle.session_id())
    }
    pub fn context(&self) -> Result<ContextInfo> {
        self.store.context_info(
            &self.actor,
            self.handle.session_id(),
            &self.handle.branch()?.id,
        )
    }
    pub fn export(&self, path: &Path) -> Result<()> {
        self.store
            .export_file(&self.actor, self.handle.session_id(), path)
    }
}
#[cfg(feature = "jsonl")]
#[derive(Clone)]
pub struct JsonlPersistentSession {
    pub store: aw_store_jsonl::JsonlStore,
    pub actor: PrincipalId,
    pub cursor: Arc<dyn SessionCursor>,
    pub binding: SessionBinding,
    pub allow_transfer: bool,
}

#[cfg(feature = "jsonl")]
pub fn open_jsonl_store(state_dir: &Path) -> Result<aw_store_jsonl::JsonlStore> {
    if aw_platform::secure_private_files_supported() {
        aw_platform::ensure_private_dir(state_dir)
            .map_err(|_| Error::Denied("JSONL state directory is not private"))?;
    } else if !state_dir.exists() {
        std::fs::create_dir_all(state_dir)?;
    }
    aw_store_jsonl::JsonlStore::open(state_dir.join("sessions-jsonl"))
}

#[cfg(feature = "jsonl")]
impl JsonlPersistentSession {
    pub fn create(
        store: aw_store_jsonl::JsonlStore,
        actor: PrincipalId,
        binding: SessionBinding,
        title: &str,
    ) -> Result<Self> {
        store.check_new_session(&actor, &binding.tool_root)?;
        let (_, _, cursor) = store.create(&actor, title, binding.clone())?;
        Ok(Self {
            store,
            actor,
            cursor,
            binding,
            allow_transfer: false,
        })
    }

    pub fn open(
        store: aw_store_jsonl::JsonlStore,
        actor: PrincipalId,
        binding: SessionBinding,
        session: &str,
        branch: &str,
        allow_transfer: bool,
    ) -> Result<Self> {
        let cursor = store.open(&actor, session, branch)?;
        let view = cursor.view()?;
        check_binding(&binding, &view.session.binding, allow_transfer)?;
        Ok(Self {
            store,
            actor,
            cursor,
            binding,
            allow_transfer,
        })
    }

    pub fn view(&self) -> Result<SessionView> {
        self.cursor.view()
    }

    pub fn apply(&self, agent: &mut Agent) -> Result<()> {
        let view = self.view()?;
        let binding =
            self.store
                .activation_binding(&self.actor, &view.session.id, &view.branch.id)?;
        agent.load_history(view.history, Some(self.cursor.journal()))?;
        agent.bind_execution_owner(binding.into_execution_binding()?)
    }

    pub fn session_id(&self) -> &str {
        self.cursor.session_id()
    }

    pub fn branch(&self) -> Result<BranchInfo> {
        self.cursor.branch()
    }

    pub fn new_session(&self, title: &str) -> Result<Self> {
        Self::create(
            self.store.clone(),
            self.actor.clone(),
            self.binding.clone(),
            title,
        )
    }

    pub fn open_session(&self, session: &str, branch: &str) -> Result<Self> {
        Self::open(
            self.store.clone(),
            self.actor.clone(),
            self.binding.clone(),
            session,
            branch,
            self.allow_transfer && session == self.session_id(),
        )
    }

    pub fn fork(&self, name: &str, at: Option<&str>) -> Result<Self> {
        if at.is_some() {
            return Err(Error::Denied(
                "JSONL forks snapshot the current Session file; --at/NODE_ID requires SQLite",
            ));
        }
        self.store
            .check_new_session(&self.actor, &self.binding.tool_root)?;
        let cursor = self
            .store
            .fork(&self.actor, self.session_id(), "main", name)?;
        Ok(Self {
            store: self.store.clone(),
            actor: self.actor.clone(),
            cursor,
            binding: self.binding.clone(),
            allow_transfer: false,
        })
    }

    pub fn list(&self) -> Result<Vec<SessionInfo>> {
        self.store.list(&self.actor)
    }

    pub fn set_title(&self, title: &str) -> Result<SessionInfo> {
        self.store.set_title(&self.actor, self.session_id(), title)
    }

    pub fn branches(&self) -> Result<Vec<BranchInfo>> {
        self.store.branches(&self.actor, self.session_id())
    }
}

pub fn check_binding(
    current: &SessionBinding,
    saved: &SessionBinding,
    allow_transfer: bool,
) -> Result<()> {
    if current.working_directory != saved.working_directory || current.tool_root != saved.tool_root
    {
        return Err(Error::Denied("resume cannot move execution directories; explicitly use the saved -C/tool root or import into a new session"));
    }
    if current.system_prompt != saved.system_prompt {
        return Err(Error::Denied(
            "saved system instructions differ; start a new session to change them",
        ));
    }
    if current.destination_fingerprint != saved.destination_fingerprint && !allow_transfer {
        return Err(Error::Denied("destination/auth binding changed; review context disclosure then explicitly use --allow-context-transfer"));
    }
    Ok(())
}

#[cfg(test)]
mod phase48_tests {
    use super::*;
    use std::fs;

    fn temp_root(label: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("aw-phase48-{label}-{}-{nonce}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path.canonicalize().unwrap()
    }

    fn binding(root: &Path, profile: &str) -> SessionBinding {
        SessionBinding {
            working_directory: root.to_owned(),
            tool_root: root.to_owned(),
            system_prompt: "same system".into(),
            profile_hint: profile.into(),
            model_hint: "fixture-model".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }

    struct NoopProvider;
    impl aw_agent_core::Provider for NoopProvider {
        fn invoke<'a>(
            &'a self,
            _: aw_agent_core::ModelCall<'a>,
            _: &'a mut aw_agent_core::ModelOutput<'_>,
        ) -> aw_agent_core::ModelFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }

    #[cfg(all(unix, feature = "workspace"))]
    #[test]
    fn configured_owner_installs_git_before_revalidating_source_dependencies() {
        use aw_agent_core::{CheckpointPolicy, DriverKey, SourceAccess, SourceName};
        use aw_git::source_driver::GitSourceDriver;
        use aw_store::{
            AgentCreateContext, AgentCreateRequest, AgentSandboxSelection, SourceCompatibility,
        };

        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let temp = Temp(temp_root("source-owner"));
        let root = &temp.0;
        let state = root.join("state");
        let repo = root.join("repo");
        let initial = root.join("initial");
        fs::create_dir(&repo).unwrap();
        fs::create_dir(&initial).unwrap();
        let git = std::env::var_os("AW_GIT")
            .map(PathBuf::from)
            .or_else(|| option_env!("AW_DEFAULT_GIT").map(PathBuf::from))
            .expect("real Git fixture requires AW_GIT or AW_DEFAULT_GIT");
        let output = std::process::Command::new(&git)
            .current_dir(&repo)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(["init", "--initial-branch=main"])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let key = DriverKey::builtin("git").unwrap();
        let actor = PrincipalId::new("internal:fixture:source-owner").unwrap();
        assert!(open_sqlite_owner_with_git(&state, Some(Path::new("git"))).is_err());
        assert!(
            !state.exists(),
            "invalid explicit executable must fail before owner open"
        );

        let (store, definitions) = open_sqlite_owner_with_git(&state, Some(&git)).unwrap();
        let original_handle = store.source_driver_handle::<GitSourceDriver>(&key).unwrap();
        let prior = definitions.snapshot().unwrap();
        let sandbox = aw_host::source_filesystem::NativeFilesystemDriver
            .register(&definitions.sandbox_drivers())
            .unwrap();
        let current = definitions.snapshot().unwrap();
        assert!(prior.sandbox_driver(&sandbox).is_err());
        assert!(current.sandbox_driver(&sandbox).is_ok());
        assert!(std::sync::Arc::ptr_eq(
            &current.source_driver(&original_handle).unwrap(),
            &store.source_driver(&original_handle).unwrap()
        ));
        drop((prior, current, definitions));
        let driver = store.source_driver(&original_handle).unwrap();
        let (session, branch) = store
            .create(&actor, "source-free", binding(&initial, "fixture"))
            .unwrap();
        let owner = store
            .agent_binding(&actor, &session.id, &branch.id)
            .unwrap();
        let project = format!(
            "/d:{}/i:{}/p:{}",
            owner.domain_handle, owner.identity_handle, owner.project_handle
        );
        let source = driver
            .binding(
                &repo,
                SourceName::new("code").unwrap(),
                SourceAccess::ReadWrite,
                CheckpointPolicy::Required,
            )
            .unwrap();
        let layout = binding(&repo, "fixture");
        let original = store
            .sandbox_create_fresh_with_sources(&actor, &project, &layout, &[source])
            .unwrap();
        assert_eq!(
            original.sources[0].compatibility,
            SourceCompatibility::Compatible
        );
        drop(store);

        // With no definition, metadata remains visible but degraded. Reinstalling
        // only the definition restores schema compatibility, not materialization
        // or execution authority. A missing checkout must not be probed on open.
        fs::rename(&repo, root.join("offline-repo")).unwrap();
        let (store, _) = open_sqlite_owner_with_git(&state, None).unwrap();
        let mut degraded = original.clone();
        degraded.sources[0].compatibility = SourceCompatibility::RecoveryRequired;
        assert_eq!(
            store.sandbox_get(&actor, &original.canonical_ref).unwrap(),
            degraded
        );
        assert!(store.source_driver_handle::<GitSourceDriver>(&key).is_err());
        drop(store);

        let (store, _) = open_sqlite_owner_with_git(&state, Some(&git)).unwrap();
        let handle = store.source_driver_handle::<GitSourceDriver>(&key).unwrap();
        assert!(store.source_driver(&original_handle).is_err());
        assert!(store.source_driver(&handle).is_ok());
        assert!(store.source_driver_handle::<()>(&key).is_err());
        assert_eq!(
            store.sandbox_get(&actor, &original.canonical_ref).unwrap(),
            original
        );
        assert!(!repo.exists());
        fs::rename(root.join("offline-repo"), &repo).unwrap();
        assert!(matches!(
            store.agent_create(
                &actor,
                &AgentCreateContext {
                    current_project_ref: project,
                    current_agent_ref: None,
                    binding: layout,
                    auto_sandbox_ref: None,
                    request_id: None,
                    execution_site: "local".into(),
                },
                AgentCreateRequest {
                    sandbox: AgentSandboxSelection::Existing(original.canonical_ref),
                    ..Default::default()
                }
            ),
            Err(Error::Denied(
                "source-bearing Agent Sandbox realization is unavailable"
            ))
        ));
        assert!(store.activate(&actor, &session.id, &branch.id).is_ok());
    }

    #[test]
    fn durable_session_and_branch_change_allocate_fresh_agent_identity() {
        let root = temp_root("fresh-agent");
        let actor = PrincipalId::new("local:fresh-agent").unwrap();
        let store = SessionStore::in_memory().unwrap();
        let current =
            PersistentSession::create(store, actor.clone(), binding(&root, "profile-a"), "A")
                .unwrap();
        let mut agent = Agent::builder()
            .model(
                Arc::new(NoopProvider),
                aw_agent_core::AgentOptions::new("profile-a", "fixture-model"),
            )
            .account(
                aw_agent_core::AccountDescriptor::personal(
                    "profile-a",
                    actor.clone(),
                    "local",
                    ["fixture-model".to_owned()],
                ),
                actor,
                "local",
            )
            .build()
            .unwrap();
        current.apply(&mut agent).unwrap();
        let first = agent.execution_binding().unwrap().clone();

        let next = current.new_session("B").unwrap();
        next.apply(&mut agent).unwrap();
        let second = agent.execution_binding().unwrap().clone();
        assert_ne!(first, second);

        let fork = next.fork("alternative", None).unwrap();
        fork.apply(&mut agent).unwrap();
        let third = agent.execution_binding().unwrap().clone();
        assert_ne!(second, third);
        assert_eq!(third.session_id(), next.handle.session_id());

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn saved_session_selection_uses_target_binding_without_weakening_move_guard() {
        let root_a = temp_root("a");
        let root_b = temp_root("b");
        let actor = PrincipalId::new("local:phase48-session-switch").unwrap();
        let store = SessionStore::in_memory().unwrap();
        let current = PersistentSession::create(
            store.clone(),
            actor.clone(),
            binding(&root_a, "profile-a"),
            "A",
        )
        .unwrap();
        let target =
            PersistentSession::create(store, actor, binding(&root_b, "profile-b"), "B").unwrap();

        let denied = current.open_session(target.handle.session_id(), "main");
        assert!(
            matches!(denied, Err(Error::Denied(message)) if message.contains("resume cannot move execution directories"))
        );

        let reopened = current
            .open_saved_session(target.handle.session_id(), "main")
            .unwrap();
        assert_eq!(reopened.binding.working_directory, root_b);
        assert_eq!(reopened.binding.tool_root, root_b);
        assert_eq!(reopened.binding.profile_hint, "profile-b");

        let _ = fs::remove_dir_all(root_a);
        let _ = fs::remove_dir_all(root_b);
    }
}
