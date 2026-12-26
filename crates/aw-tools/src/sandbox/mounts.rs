//! Host-selected directory remaps. Resolution is independent of host availability;
//! only the directories retained by the launcher may contribute environment.

use std::{
    collections::BTreeMap,
    fmt,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MountAccess {
    ReadOnly,
    ReadWrite,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MountRequirement {
    Required,
    Optional,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SandboxMountSpec {
    pub source: PathBuf,
    pub target: PathBuf,
    pub access: MountAccess,
    pub requirement: MountRequirement,
    pub env: BTreeMap<String, String>,
}

/// Supply records in increasing precedence. Keep the first position but replace
/// the entire grant, including its environment and optionality.
pub fn merge_mounts(mounts: impl IntoIterator<Item = SandboxMountSpec>) -> Vec<SandboxMountSpec> {
    let mut positions = BTreeMap::new();
    let mut result = Vec::new();
    for spec in mounts {
        if let Some(&i) = positions.get(&spec.target) {
            result[i] = spec;
        } else {
            positions.insert(spec.target.clone(), result.len());
            result.push(spec);
        }
    }
    result
}

/// Layout of the *guest*. The host supplies its fixed integrations separately
/// from user mounts. A guest target is a clean POSIX path on every config host.
#[derive(Clone, Copy, Debug)]
pub struct MountLayout<'a> {
    pub root: &'a Path,
    pub reserved_targets: &'a [&'a Path],
    pub reserved_env: &'a [&'a str],
    pub fixed_env: &'a [(&'a str, &'a str)],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MountErrorKind {
    Invalid,
    DuplicateTarget,
    Denied,
    NotDirectory,
    Unavailable,
}

#[derive(Debug)]
pub struct MountError {
    pub kind: MountErrorKind,
    first: usize,
    second: Option<usize>,
    message: String,
}

impl MountError {
    fn new(index: usize, message: impl Into<String>) -> Self {
        Self::classified(MountErrorKind::Invalid, index, message)
    }

    pub(crate) fn classified(
        kind: MountErrorKind,
        index: usize,
        message: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            first: index,
            second: None,
            message: message.into(),
        }
    }

    /// Positions in the supplied slice, for attaching product-level diagnostics.
    pub fn indices(&self) -> impl Iterator<Item = usize> {
        std::iter::once(self.first).chain(self.second)
    }
}

impl fmt::Display for MountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for MountError {}

fn clean_target(path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    bytes.starts_with(b"/")
        && !bytes.iter().any(u8::is_ascii_control)
        && !(cfg!(windows) && bytes.contains(&b'\\'))
        && (bytes == b"/"
            || bytes[1..]
                .split(|&b| b == b'/')
                .all(|p| !matches!(p, b"" | b"." | b"..")))
}

pub(crate) fn overlaps(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

impl<'a> MountLayout<'a> {
    pub fn new(root: &'a Path) -> Self {
        Self {
            root,
            reserved_targets: &[],
            reserved_env: &[],
            fixed_env: &[],
        }
    }

    /// Validate individual declarations without opening files, even when a later
    /// layer may replace them. Cross-record rules apply to the winners only.
    pub fn validate_spec(&self, spec: &SandboxMountSpec) -> Result<(), MountError> {
        self.check_spec(0, spec)
    }

    pub(crate) fn check_spec(&self, i: usize, spec: &SandboxMountSpec) -> Result<(), MountError> {
        if !spec.source.is_absolute() || spec.source.parent().is_none() {
            return Err(MountError::new(
                i,
                "source must be an absolute host path other than the filesystem root",
            ));
        }
        if spec
            .source
            .as_os_str()
            .as_encoded_bytes()
            .iter()
            .any(u8::is_ascii_control)
        {
            return Err(MountError::new(
                i,
                "mount source must not contain a NUL byte or control character",
            ));
        }
        if !clean_target(self.root)
            || !clean_target(&spec.target)
            || spec.target == self.root
            || !spec.target.starts_with(self.root)
        {
            return Err(MountError::new(i, format!("sandbox mount target must be a clean absolute path below {} without NUL or control characters", self.root.display())));
        }
        for (name, value) in &spec.env {
            let mut bytes = name.bytes();
            if !matches!(bytes.next(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_'))
                || !bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return Err(MountError::new(
                    i,
                    "mount environment name must be a shell identifier",
                ));
            }
            if value.contains('\0') {
                return Err(MountError::new(
                    i,
                    format!("mount environment value for {name} contains a NUL byte"),
                ));
            }
        }
        Ok(())
    }

    pub fn validate(&self, mounts: &[SandboxMountSpec]) -> Result<(), MountError> {
        for (i, spec) in mounts.iter().enumerate() {
            self.check_spec(i, spec)?;
        }
        self.check_set(mounts.iter().enumerate())
    }

    pub(crate) fn check_set<'s>(
        &self,
        mounts: impl Iterator<Item = (usize, &'s SandboxMountSpec)> + Clone,
    ) -> Result<(), MountError> {
        let mut targets = BTreeMap::new();
        for (i, spec) in mounts.clone() {
            let target = spec.target.as_path();
            if let Some(j) = targets.insert(target, i) {
                return Err(MountError {
                    kind: MountErrorKind::DuplicateTarget,
                    second: Some(j),
                    ..MountError::new(
                        i,
                        format!("duplicate sandbox mount target: {}", target.display()),
                    )
                });
            }
            if let Some(host) = self.reserved_targets.iter().find(|p| overlaps(target, p)) {
                return Err(MountError::new(
                    i,
                    format!(
                        "mount {} conflicts with the host integration target {}",
                        target.display(),
                        host.display()
                    ),
                ));
            }
        }
        // Path ordering groups every subtree immediately after its root.
        let mut previous: Option<(&Path, usize)> = None;
        for (path, i) in targets {
            if let Some((parent, j)) = previous {
                if path.starts_with(parent) {
                    return Err(MountError {
                        second: Some(i),
                        ..MountError::new(
                            j,
                            format!(
                                "mount targets must not nest: {} and {}",
                                parent.display(),
                                path.display()
                            ),
                        )
                    });
                }
            }
            previous = Some((path, i));
        }
        // Report a layout error before a conflicting variable derived from it.
        let mut env = BTreeMap::new();
        for (i, spec) in mounts {
            for (name, value) in &spec.env {
                if self.reserved_env.contains(&name.as_str()) {
                    return Err(MountError::new(
                        i,
                        format!("mount must not set {name}: the sandbox owns that variable"),
                    ));
                }
                if self.fixed_env.iter().any(|&(k, v)| k == name && v != value) {
                    return Err(MountError::new(
                        i,
                        format!(
                            "mount conflicts with the value the host integration sets for {name}"
                        ),
                    ));
                }
                if let Some((old, j)) = env.insert(name, (value, i)) {
                    if old != value {
                        return Err(MountError {
                            second: Some(i),
                            ..MountError::new(
                                j,
                                format!("{name} is set to different values by two mounts"),
                            )
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_whole_grants_then_validate_the_guest_layout() {
        let source = if cfg!(windows) { r"C:\src" } else { "/src" };
        let layout = MountLayout {
            reserved_targets: &[Path::new("/data/config/git")],
            reserved_env: &["HOME"],
            fixed_env: &[("CACHE", "/data")],
            ..MountLayout::new(Path::new("/data"))
        };
        let mut a = SandboxMountSpec {
            source: source.into(),
            target: "/data/a".into(),
            access: MountAccess::ReadWrite,
            requirement: MountRequirement::Optional,
            env: [("OLD".into(), "old".into())].into(),
        };
        let b = SandboxMountSpec {
            target: "/data/b".into(),
            access: MountAccess::ReadOnly,
            requirement: MountRequirement::Required,
            env: [("CACHE".into(), "/data".into())].into(),
            ..a.clone()
        };
        let replacement = SandboxMountSpec {
            target: a.target.clone(),
            ..b.clone()
        };
        let merged = merge_mounts([a.clone(), b.clone(), replacement.clone()]);
        assert_eq!(merged, [replacement, b.clone()]);
        layout.validate(&merged).unwrap();
        for invalid in [
            "/data",
            "/database/x",
            "/data/x/../b",
            "/data/./x",
            "/data/a\nb",
            "/data/config",
            "/data/config/git/hook",
            "/data/b/child",
        ] {
            a.target = invalid.into();
            assert!(
                layout.validate(&[a.clone(), b.clone()]).is_err(),
                "{invalid}"
            );
        }
        a.target = "/data/a".into();
        for key in ["HOME", "CACHE", "BAD-NAME"] {
            a.env = [(key.into(), "different".into())].into();
            assert!(layout.validate(std::slice::from_ref(&a)).is_err());
        }
        let layout = MountLayout {
            fixed_env: &[],
            ..layout
        };
        a.env = [("CACHE".into(), "different".into())].into();
        let error = layout.validate(&[b.clone(), a.clone()]).unwrap_err();
        assert!(error.to_string().contains("CACHE"));
        a.target = "/data/b/child".into();
        let error = layout.validate(&[b, a]).unwrap_err();
        assert!(error.to_string().contains("must not nest"));
        assert_eq!(error.indices().collect::<Vec<_>>(), [0, 1]);
    }
}
