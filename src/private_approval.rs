//! Shared bounded, private local host policy input and live advisory lease.
use aw::{Error, Result};
use fs2::FileExt;
use serde::de::DeserializeOwned;
use std::{fs::File, io::Read, path::Path};

pub(crate) fn overlaps(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

pub(crate) fn canonical_private_directory(path: &Path) -> Result<()> {
    if !path.is_absolute() || path.canonicalize()? != path {
        return Err(Error::Denied(
            "host approval requires canonical private directories",
        ));
    }
    aw_platform::validate_private_dir(path)?;
    Ok(())
}

/// Do not initialize a missing Store through an offline read or maintenance command.
pub(crate) fn require_existing_store(path: &Path) -> Result<()> {
    canonical_private_directory(path)?;
    aw_platform::open_private_existing(&path.join("sessions.sqlite3"), false)?;
    Ok(())
}

/// Own the lock, not just one descriptor for the locked file.
pub(crate) struct ApprovalLease(File);

impl Drop for ApprovalLease {
    fn drop(&mut self) {
        // A concurrent fork can retain the open file description until exec.
        // End our lease now, even on parse failure or unwind.
        let _ = FileExt::unlock(&self.0);
    }
}

/// Cooperating host policy writers lock this same inode before
/// editing/withdrawing. No replacement while leased; this is not a
/// physical isolation or external-writer guarantee.
pub(crate) fn lock_private_approval(path: &Path) -> Result<ApprovalLease> {
    let parent = path
        .parent()
        .ok_or(Error::Denied("host approval directory required"))?;
    canonical_private_directory(parent)?;
    if !path.is_absolute() || path.canonicalize()? != path {
        return Err(Error::Denied("host approval requires a canonical file"));
    }
    let file = aw_platform::open_private_existing(path, true)?;
    FileExt::try_lock_exclusive(&file).map_err(|_| Error::Conflict("host approval is busy"))?;
    Ok(ApprovalLease(file))
}

/// One bounded, strict typed approval document under the same live lease.
pub(crate) fn open_private_approval<T: DeserializeOwned>(
    path: &Path,
) -> Result<(ApprovalLease, T)> {
    const MAX_APPROVAL_BYTES: usize = 1024 * 1024;
    let lease = lock_private_approval(path)?;
    let mut bytes = Vec::new();
    (&lease.0)
        .take(MAX_APPROVAL_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_APPROVAL_BYTES {
        return Err(Error::Limit("host approval exceeds 1 MiB"));
    }
    let config = serde_json::from_slice(&bytes)
        .map_err(|_| Error::Config("invalid host approval".into()))?;
    Ok((lease, config))
}

#[cfg(all(test, unix))]
#[test]
fn approval_excludes_other_openers_only_for_its_own_lifetime() {
    let dir = crate::test_support::temp_dir("approval-lease");
    let path = dir.join("approval");
    drop(aw_platform::open_private_new(&path).unwrap());
    let lease = lock_private_approval(&path).unwrap();
    let inherited = lease.0.try_clone().unwrap();
    assert!(matches!(
        lock_private_approval(&path),
        Err(Error::Conflict(_))
    ));
    drop(lease);
    let next = lock_private_approval(&path).unwrap();
    drop(inherited);
    assert!(matches!(
        lock_private_approval(&path),
        Err(Error::Conflict(_))
    ));
    drop(next);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
