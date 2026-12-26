//! Only validated, readable directory pins leave this module. A host may narrow
//! access or reject a grant, never grant a requested read-only mount writes.

use super::open_no_symlinks;
use crate::sandbox::{
    MountAccess, MountError, MountErrorKind, MountLayout, MountRequirement, SandboxMountSpec,
};
use sha2::{Digest as _, Sha256};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs::File,
    io,
    ops::Deref,
    os::{fd::AsRawFd, unix::fs::MetadataExt},
    path::PathBuf,
    sync::Arc,
};

#[derive(Debug)]
pub struct PreparedMount {
    spec: SandboxMountSpec,
    original: PathBuf,
    index: usize,
    file: File,
}

impl PreparedMount {
    pub fn spec(&self) -> &SandboxMountSpec {
        &self.spec
    }

    pub fn file(&self) -> &File {
        &self.file
    }

    /// Optional live guard. A successful check never replaces the original pin.
    pub fn source_matches(&self) -> io::Result<bool> {
        let path = &self.spec.source;
        if self.original.canonicalize()? != *path {
            return Ok(false);
        }
        let current = std::fs::metadata(path)?;
        let pinned = self.file.metadata()?;
        Ok((current.dev(), current.ino()) == (pinned.dev(), pinned.ino()))
    }
}

#[derive(Clone, Debug, Default)]
pub struct PreparedMounts(Arc<[PreparedMount]>);

impl Deref for PreparedMounts {
    type Target = [PreparedMount];
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl MountLayout<'_> {
    /// Pin each winner, then check conflicts between survivors. The host sees
    /// the canonical source and exact file; it may reject or narrow the grant.
    /// A missing winner never restores an earlier declaration.
    pub fn prepare(
        &self,
        specs: Vec<SandboxMountSpec>,
        mut authorize: impl FnMut(&SandboxMountSpec, &File) -> Option<MountAccess>,
        mut skipped: impl FnMut(&SandboxMountSpec, &MountError),
    ) -> Result<PreparedMounts, MountError> {
        let mut ready = Vec::with_capacity(specs.len());
        for (index, mut spec) in specs.into_iter().enumerate() {
            self.check_spec(index, &spec)?;
            let mut pin = || -> Result<_, MountError> {
                let unavailable = |error: io::Error| {
                    let path = spec.source.display();
                    if error.kind() == io::ErrorKind::NotADirectory {
                        MountError::classified(
                            MountErrorKind::NotDirectory,
                            index,
                            format!("mount source {path} is not a directory"),
                        )
                    } else {
                        MountError::classified(
                            MountErrorKind::Unavailable,
                            index,
                            format!("mount source {path} cannot be prepared: {error}"),
                        )
                    }
                };
                let source = spec.source.canonicalize().map_err(unavailable)?;
                let file = open_no_symlinks(&source, libc::O_RDONLY | libc::O_DIRECTORY)
                    .map_err(unavailable)?;
                let original = std::mem::replace(&mut spec.source, source);
                self.check_spec(index, &spec)?;
                match authorize(&spec, &file) {
                    None => {
                        return Err(MountError::classified(
                            MountErrorKind::Denied,
                            index,
                            format!(
                                "mount {} -> {} is denied by host policy",
                                spec.source.display(),
                                spec.target.display()
                            ),
                        ))
                    }
                    Some(MountAccess::ReadOnly) => spec.access = MountAccess::ReadOnly,
                    Some(MountAccess::ReadWrite) => {}
                }
                Ok((original, file))
            };
            match pin() {
                Ok((original, file)) => ready.push(PreparedMount {
                    spec,
                    original,
                    index,
                    file,
                }),
                Err(error)
                    if spec.requirement == MountRequirement::Optional
                        && matches!(
                            error.kind,
                            MountErrorKind::Unavailable
                                | MountErrorKind::NotDirectory
                                | MountErrorKind::Denied
                        ) =>
                {
                    skipped(&spec, &error)
                }
                Err(error) => return Err(error),
            }
        }
        self.check_set(ready.iter().map(|m| (m.index, &m.spec)))?;
        Ok(PreparedMounts(ready.into()))
    }
}

impl PreparedMounts {
    /// Stable binding for hosts with their own launchers. No lossy path
    /// conversion, pathname metadata, or process-local descriptor numbers.
    pub fn runtime_binding(&self) -> io::Result<[u8; 32]> {
        let mut hash = Sha256::new();
        let mut add_bytes = |bytes: &[u8]| {
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        };
        add_bytes(b"aw-mounts-v1");
        add_bytes(&(self.len() as u64).to_le_bytes());
        for mount in self.iter() {
            let spec = mount.spec();
            add_bytes(spec.source.as_os_str().as_encoded_bytes());
            add_bytes(spec.target.as_os_str().as_encoded_bytes());
            add_bytes(&[
                u8::from(spec.access == MountAccess::ReadWrite),
                u8::from(spec.requirement == MountRequirement::Required),
            ]);
            add_bytes(&(spec.env.len() as u64).to_le_bytes());
            for (name, value) in &spec.env {
                add_bytes(name.as_bytes());
                add_bytes(value.as_bytes());
            }
            let metadata = mount.file.metadata()?;
            for field in [metadata.dev(), metadata.ino(), metadata.rdev()] {
                add_bytes(&field.to_le_bytes());
            }
        }
        Ok(hash.finalize().into())
    }

    /// Supply to the guest after --clearenv. Never export into the launcher.
    pub fn environment(&self) -> impl Iterator<Item = (&str, &str)> {
        self.iter()
            .flat_map(|m| m.spec.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
    }

    /// Append descriptor binds to a host's existing Bubblewrap launch plan.
    /// The command must retain `held` and inherit these FDs only in the child.
    pub fn append_bwrap(&self, args: &mut Vec<OsString>, held: &mut Vec<File>) -> io::Result<()> {
        let dirs: BTreeSet<_> = self
            .iter()
            .flat_map(|m| {
                m.spec
                    .target
                    .ancestors()
                    .take_while(|p| p.parent().is_some())
            })
            .collect();
        for dir in dirs {
            args.extend(["--dir".into(), dir.into()]);
        }
        for mount in self.iter() {
            let flag = match mount.spec.access {
                MountAccess::ReadOnly => "--ro-bind-fd",
                MountAccess::ReadWrite => "--bind-fd",
            };
            let file = mount.file.try_clone()?;
            args.extend([
                flag.into(),
                file.as_raw_fd().to_string().into(),
                mount.spec.target.clone().into(),
            ]);
            held.push(file);
        }
        Ok(())
    }
}
