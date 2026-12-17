//! Restore an empty checkpoint into an explicitly selected, existing private
//! source-free baseline. The Store owns history, Agent/Sandbox publication
//! and replay. No directory creation, source materialization or activation.
use aw_agent_core::{Error, PrincipalId, Result};
use aw_store::{
    AgentHistoryForkAccess, CheckpointRestoreRequest, CheckpointRestoreResult, EmptyBaselineScope,
    SessionBinding, SessionStore,
};
use std::path::PathBuf;

/// Trusted host policy for one Project's empty baseline. The host must
/// independently exclude all other access to the destination and its
/// ancestors (including physical aliases, mounts and non-cooperating
/// writers) throughout publication. Path selection, permissions and pins
/// are observations, not physical isolation or a new source grant.
pub struct EmptyCheckpointRestore {
    store: SessionStore,
    actor: PrincipalId,
    project: String,
    writer_epoch: Option<u64>,
    template: SessionBinding,
    root: PathBuf,
    initial_task_allowed: bool,
    history_import: Option<(String, HistoryAccess)>,
}

enum HistoryAccess {
    Private { task_sha256: Option<String> },
    InheritViewers,
    CustomViewers(Vec<String>),
}

impl EmptyCheckpointRestore {
    /// Explicit host selection, never a model-supplied path or a layout
    /// reconstructed from the checkpoint. Do not inspect the directory
    /// here: an exact replay must work even after the layout is consumed.
    pub fn from_trusted_host(
        store: SessionStore,
        actor: PrincipalId,
        project: String,
        template: SessionBinding,
        root: PathBuf,
    ) -> Self {
        Self {
            store,
            actor,
            project,
            writer_epoch: None,
            template,
            root,
            initial_task_allowed: true,
            history_import: None,
        }
    }

    /// Bind fresh admission to the controller, not to a later local writer.
    pub fn with_writer_epoch(mut self, epoch: u64) -> Self {
        self.writer_epoch = Some(epoch);
        self
    }

    fn caller(&self) -> aw_store::SourceCaller<'_> {
        match self.writer_epoch {
            Some(epoch) => aw_store::SourceCaller::bound(&self.actor, &self.project, epoch),
            None => (&self.actor).into(),
        }
    }

    /// A configured controller may narrow fresh task admission when its
    /// current template cannot be reconstructed for offline recovery.
    /// Applied replay remains independent of this new-effect gate.
    pub fn with_initial_task_allowed(mut self, allowed: bool) -> Self {
        self.initial_task_allowed = allowed;
        self
    }

    /// Independently selected checkpoint, not an RPC argument. Narrows this
    /// port to private taskless import into its explicitly named Project.
    pub fn for_history_import(mut self, checkpoint: String) -> Self {
        self.history_import = Some((checkpoint, HistoryAccess::Private { task_sha256: None }));
        self
    }

    /// Restrict a trusted history import to these exact initial task bytes.
    pub fn for_history_task_import(mut self, checkpoint: String, task_sha256: String) -> Self {
        self.history_import = Some((
            checkpoint,
            HistoryAccess::Private {
                task_sha256: Some(task_sha256),
            },
        ));
        self
    }

    /// Select taskless history only, for the same owner in the same Domain.
    /// Reject rather than trim a direct ACL with permissions beyond View.
    pub fn for_history_viewers(mut self, checkpoint: String) -> Self {
        self.history_import = Some((checkpoint, HistoryAccess::InheritViewers));
        self
    }

    /// Approve the ordered direct View grants for one taskless history
    /// import. The Store still authorizes each viewer's history access.
    pub fn for_history_custom_viewers(
        mut self,
        checkpoint: String,
        principals: Vec<String>,
    ) -> Self {
        self.history_import = Some((checkpoint, HistoryAccess::CustomViewers(principals)));
        self
    }

    fn scope(&self) -> EmptyBaselineScope<'_> {
        match &self.history_import {
            Some((checkpoint, HistoryAccess::Private { task_sha256 })) => {
                EmptyBaselineScope::HistoryImport {
                    destination: &self.project,
                    checkpoint,
                    task_sha256: task_sha256.as_deref(),
                }
            }
            Some((checkpoint, HistoryAccess::InheritViewers)) => {
                EmptyBaselineScope::InheritViewers {
                    destination: &self.project,
                    checkpoint,
                }
            }
            Some((checkpoint, HistoryAccess::CustomViewers(principals))) => {
                EmptyBaselineScope::CustomViewers {
                    destination: &self.project,
                    checkpoint,
                    principals,
                }
            }
            None => EmptyBaselineScope::Project(&self.project),
        }
    }

    fn require_project(&self, project: &str) -> Result<()> {
        if project != self.project {
            return Err(Error::Denied(
                "cross-Project checkpoint restore unavailable",
            ));
        }
        Ok(())
    }

    fn pin_empty_root(&self) -> Result<aw_platform::DirectoryIdentity> {
        let root = &self.root;
        if !aw_platform::secure_private_files_supported()
            || !root.is_absolute()
            || root.parent().is_none()
            || root.canonicalize()? != *root
        {
            return Err(Error::Denied(
                "restore requires a canonical private baseline directory",
            ));
        }
        aw_platform::validate_private_dir(root)?;
        let pin = aw_platform::DirectoryIdentity::open(root)?;
        let identity = pin.identity()?;
        let store_directory = self
            .store
            .directory()
            .ok_or(Error::Denied("restore requires durable Store state"))?;
        // Do not let this explicit baseline selection overlap the current
        // host's own state or execution layout. The Store also denies known
        // occupied layouts in the publication transaction. Other physical
        // aliases and external writers remain the trusted host's boundary.
        for protected in [
            store_directory,
            self.template.tool_root.as_path(),
            self.template.working_directory.as_path(),
        ] {
            let protected = protected.canonicalize()?;
            if root.starts_with(&protected)
                || protected.starts_with(root)
                || aw_platform::DirectoryIdentity::open(&protected)?.identity()? == identity
            {
                return Err(Error::Denied(
                    "restore baseline overlaps protected host layout",
                ));
            }
        }
        if std::fs::read_dir(root)?.next().transpose()?.is_some() || !pin.is_current(root)? {
            return Err(Error::Conflict("restore baseline is not empty or changed"));
        }
        Ok(pin)
    }

    fn require_task_request(&self, request: &CheckpointRestoreRequest) -> Result<()> {
        if request.task.is_none() || request.access != AgentHistoryForkAccess::Private {
            return Err(Error::Denied(
                "empty-baseline task restore requires private access and the original task",
            ));
        }
        if let Some(project) = request.project.as_deref() {
            self.require_project(project)?;
        }
        Ok(())
    }

    fn empty_layout(&self) -> SessionBinding {
        let mut binding = self.template.clone();
        binding.tool_root.clone_from(&self.root);
        binding.working_directory.clone_from(&self.root);
        binding
    }

    /// The original baseline constructor, optionally with one encrypted
    /// initial Pending Input. No model call or Agent activation. Replay
    /// before current layout inspection or fresh effect admission.
    pub fn restore(
        &self,
        request: &CheckpointRestoreRequest,
        request_id: &str,
    ) -> Result<CheckpointRestoreResult> {
        self.store.checkpoint_restore_empty_baseline(
            self.caller(),
            request,
            &self.empty_layout(),
            self.scope(),
            request_id,
            "local",
            || {
                if request.task.is_some() {
                    self.require_task_request(request)?;
                    if !self.initial_task_allowed {
                        return Err(Error::Denied(
                            "empty-baseline task restore requires the saved controller template",
                        ));
                    }
                }
                self.pin_empty_root()
            },
        )
    }

    /// Explicit inspection only: never recreate the task or layout.
    pub fn resume(
        &self,
        request: &CheckpointRestoreRequest,
        request_id: &str,
    ) -> Result<CheckpointRestoreResult> {
        self.require_task_request(request)?;
        self.scope().require_request(request)?;
        if let Some(result) = self.store.checkpoint_replay_empty_baseline_task(
            &self.actor,
            request,
            self.scope(),
            request_id,
        )? {
            return Ok(result);
        }
        let binding = self.empty_layout();
        self.store
            .checkpoint_preflight_empty_baseline(self.caller(), request, &binding)?;
        let pin = self.pin_empty_root()?;
        let result = self.store.checkpoint_resume_empty_baseline_task(
            &self.actor,
            request,
            self.scope(),
            request_id,
            &binding,
        );
        drop(pin);
        result
    }

    /// Discard only the original unpublished encrypted task. No layout
    /// or directory was owned by the operation; never inspect/remove it.
    pub fn abandon(&self, request: &CheckpointRestoreRequest, request_id: &str) -> Result<()> {
        self.require_task_request(request)?;
        self.scope().require_request(request)?;
        self.store.checkpoint_abandon_empty_baseline_task(
            &self.actor,
            request,
            self.scope(),
            request_id,
        )
    }
}
