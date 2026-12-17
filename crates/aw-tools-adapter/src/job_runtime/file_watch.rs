use super::*;
use crate::native_filesystem::ambient::AmbientRoot;
use aw_agent_core::{tool::CapturedToolGrant, PrincipalId, ToolEffect, ToolSource};
use aw_control::sources::{FileChange, FileChanges, FileCondition, FileWatch};
use aw_platform::scoped_fs::{DirectoryChange, DirectoryWatch};

/// A native read capability selected from the actual live runtime. Its immutable
/// digest can be recomputed on restart; the live handle fences every disclosure.
pub struct FileWatchGrant {
    host: AgentListHost,
    root: AmbientRoot,
    state_directory: Option<std::fs::File>,
    authority: ToolBindingAuthority,
    grant: CapturedToolGrant,
    digest: [u8; 32],
}

impl AgentListHost {
    pub fn file_watch_grant(
        &self,
        actor: &PrincipalId,
        access: &[u8; 32],
        state_directory: Option<std::fs::File>,
    ) -> Result<FileWatchGrant> {
        self.with_file_owner(|| Ok(()))?;
        let runtime = self.runtime.upgrade().ok_or(Self::STALE)?;
        let root = runtime
            .root
            .as_ref()
            .ok_or(Error::Denied("no scoped filesystem on this Agent"))?
            .clone();
        let grant = CapturedToolGrant::capture(&runtime.authority, actor, "read")?;
        let binding = grant.binding();
        if binding.claim_route.is_some()
            || binding.effect != ToolEffect::Read
            || binding.source != ToolSource::trusted_host()
            || !runtime
                .native_tools
                .contains(&aw_tools::filesystem::schema::Tool::Read)
        {
            return Err(Error::Denied(
                "file watches require the native scoped read grant",
            ));
        }
        let (device, inode) = crate::platform_fs(root.as_ref().watch_root_identity())?;
        let mut hash = Sha256::new();
        hash.update(b"aw-native-file-watch-grant-v1\0");
        for part in [
            actor.as_str(),
            self.binding.canonical_ref(),
            self.binding.session_id(),
            self.binding.branch_id(),
            binding.name.as_str(),
            binding.source.id.as_str(),
            binding.execution_site.as_str(),
        ] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part.as_bytes());
        }
        for value in [
            device,
            inode,
            binding.registry_revision,
            binding.authority_revision,
            binding.source.epoch,
        ] {
            hash.update(value.to_be_bytes());
        }
        hash.update(access);
        Ok(FileWatchGrant {
            host: self.clone(),
            root,
            state_directory,
            authority: runtime.authority.clone(),
            grant,
            digest: hash.finalize().into(),
        })
    }

    /// Hold the configured native root under the original registration.
    /// The host callback owns the layout pin; this grants no file access.
    pub fn with_file_layout<T>(
        &self,
        hold: impl FnOnce(&AgentExecutionBinding, &std::path::Path) -> Result<T>,
    ) -> Result<T> {
        self.with_file_runtime(|runtime| {
            let root = runtime
                .root
                .as_ref()
                .and_then(AmbientRoot::configured_path)
                .ok_or(Error::Denied(
                    "file watch requires a configured native root",
                ))?;
            hold(&self.binding, root)
        })
    }

    /// Fence a pending native commit against replacing or retiring its exact host.
    pub fn with_file_owner<T>(&self, apply: impl FnOnce() -> Result<T>) -> Result<T> {
        self.with_file_runtime(|_| apply())
    }

    fn with_file_runtime<T>(&self, apply: impl FnOnce(&JobRuntime) -> Result<T>) -> Result<T> {
        let runtime = self.runtime.upgrade().ok_or(Self::STALE)?;
        let router = self.router.upgrade().ok_or(Self::STALE)?;
        // Copying these witnesses at attachment avoids taking the Job manager's
        // exclusive namespace mutex while reading events or writing a receipt.
        self.registration.while_current(|| {
            self.file_scope.while_current(|| {
                runtime
                    .agent_jobs
                    .with_registration(self.epoch, &router, || apply(&runtime))
            })
        })
    }

    pub async fn notify_file_events(&self) -> Result<()> {
        let router = self.router.upgrade().ok_or(Self::STALE)?;
        router
            .deliver_source_events(self.binding.canonical_ref())
            .await
    }
}

impl FileWatchGrant {
    pub fn probe(&self) -> Result<()> {
        self.scoped_read(|| crate::platform_fs(self.root.as_ref().watch_root()).map(drop))
    }

    pub fn digest(&self) -> &[u8; 32] {
        &self.digest
    }

    pub fn with_authority<T>(&self, apply: impl FnOnce() -> Result<T>) -> Result<T> {
        self.host.with_file_owner(|| {
            self.grant
                .with_revalidated_binding(&self.authority, self.grant.actor(), apply)
        })
    }

    // Tree traversal and file hashing may take time. Check the live grant on
    // both sides of the read and hold the grant fence only during durable publication.
    fn scoped_read<T>(&self, read: impl FnOnce() -> Result<T>) -> Result<T> {
        self.with_authority(|| Ok(()))?;
        let value = read()?;
        self.with_authority(|| Ok(value))
    }

    pub fn arm_changes(&self, watch: &FileChanges) -> Result<DirectoryWatch> {
        watch
            .validate()
            .map_err(|_| Error::Denied("invalid directory watch"))?;
        self.scoped_read(|| {
            let state = self
                .state_directory
                .as_ref()
                .map(std::fs::File::try_clone)
                .transpose()?;
            crate::platform_fs(self.root.as_ref().watch_directory(
                &watch.path,
                watch.recursive,
                state,
            ))
        })
    }

    /// Map one bounded kernel read to the portable contract. A filtered watch
    /// always receives uncertainty markers, independently of its selected kinds.
    pub fn read_changes(
        &self,
        watch: &FileChanges,
        native: &mut DirectoryWatch,
    ) -> Result<(Vec<FileChange>, bool)> {
        self.scoped_read(|| {
            let batch = crate::platform_fs(native.read_changes(self.root.as_ref()))?;
            let mut changes = Vec::new();
            let mut gap = batch.rescan;
            for item in batch.changes {
                let change = match item {
                    DirectoryChange::Create(path) => FileChange::Create { path },
                    DirectoryChange::Modify(path) => FileChange::Modify { path },
                    DirectoryChange::Remove(path) => FileChange::Remove { path },
                    DirectoryChange::Rename { from, to } => FileChange::Rename { from, to },
                };
                if change.validate().is_err() {
                    gap = true;
                } else if watch.includes(&change) {
                    changes.push(change);
                }
            }
            if gap {
                changes.push(FileChange::RescanRequired {});
            }
            Ok((changes, batch.rearm))
        })
    }

    pub fn arm(&self, watch: &FileWatch) -> Result<std::fs::File> {
        watch
            .validate()
            .map_err(|_| Error::Denied("invalid scoped file watch"))?;
        self.scoped_read(|| crate::platform_fs(self.root.as_ref().watch_path(&watch.path)))
    }

    pub fn satisfied(&self, watch: &FileWatch) -> Result<bool> {
        use aw_tools::filesystem::Kind;
        self.scoped_read(|| {
            let meta = match crate::platform_fs(self.root.as_ref().entry_meta(&watch.path)) {
                Ok(meta) => meta,
                Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(matches!(watch.until, FileCondition::Absent))
                }
                Err(err) => return Err(err),
            };
            if meta.kind != Kind::File {
                return Err(Error::Denied("file watch requires a regular file"));
            }
            match &watch.until {
                FileCondition::Present => Ok(true),
                FileCondition::Absent => Ok(false),
                FileCondition::DiffersFrom(sha256) => {
                    // The installed read capability exposes bounded UTF-8 content.
                    let content = crate::platform_fs(self.root.as_ref().read(&watch.path))?;
                    Ok(format!("{:x}", Sha256::digest(content.as_bytes())) != sha256.as_str())
                }
            }
        })
    }
}
