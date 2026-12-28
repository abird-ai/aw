//! Explicit human-initiated, read-only workspace browsing. This is NOT an
//! advertised model tool or a permission grant. Nothing is added to context.
use aw_agent_core::{Error, Result};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, VecDeque},
    path::Path,
};

pub const MAX_OBSERVED_PATHS: usize = 128;

#[derive(Default)]
pub struct InspectedPaths {
    /// Visible paths only. A missing version never proves absence or deletion.
    pub paths: BTreeMap<String, Option<[u8; 32]>>,
    pub incomplete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Directory,
    File,
    Unsupported,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub kind: EntryKind,
}
#[derive(Clone, Debug)]
pub struct Listing {
    pub path: String,
    pub entries: Vec<Entry>,
    pub incomplete: bool,
}

/// Retains a platform-scoped local root. Unix uses descriptor-relative no-follow
/// traversal; Windows uses reparse-point-aware component checks.
pub struct WorkspaceFiles {
    root: aw_platform::scoped_fs::Root,
}

fn listing(value: aw_platform::scoped_fs::Listing) -> Listing {
    Listing {
        path: value.path,
        incomplete: value.incomplete,
        entries: value
            .entries
            .into_iter()
            .map(|entry| Entry {
                name: entry.name,
                path: entry.path,
                kind: match entry.kind {
                    aw_platform::scoped_fs::EntryKind::Directory => EntryKind::Directory,
                    aw_platform::scoped_fs::EntryKind::File => EntryKind::File,
                    aw_platform::scoped_fs::EntryKind::Symlink
                    | aw_platform::scoped_fs::EntryKind::Unsupported => EntryKind::Unsupported,
                },
            })
            .collect(),
    }
}

impl WorkspaceFiles {
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self {
            root: crate::platform_fs(aw_platform::scoped_fs::Root::open(path))?,
        })
    }

    pub fn root_identity(&self) -> Result<(u64, u64)> {
        crate::platform_fs(self.root.root_identity())
    }

    pub fn public_path(&self, path: &str) -> bool {
        path.is_empty() || matches!(self.root.is_private_path(path), Ok(false))
    }

    pub fn read(&self, path: &str) -> Result<String> {
        crate::platform_fs(aw_platform::scoped_fs::validate_path(path))?;
        let _guard = crate::platform_fs(self.root.lock())?;
        crate::platform_fs(self.root.read(path))
    }

    /// Version the exact preview bytes without a second path lookup.
    pub fn read_versioned(&self, path: &str) -> Result<(String, [u8; 32])> {
        let text = self.read(path)?;
        let version = Sha256::digest(text.as_bytes()).into();
        Ok((text, version))
    }

    /// Inspect a bounded set of observed paths, reading only those marked
    /// for verification. Callers fence the complete result at publication.
    pub fn inspect_paths<'a>(
        &self,
        paths: impl Iterator<Item = (&'a str, bool)>,
        authorize: impl Fn() -> bool,
    ) -> InspectedPaths {
        let mut result = InspectedPaths::default();
        let mut budget = 32;
        for (path, verify) in paths.take(MAX_OBSERVED_PATHS) {
            if !self.public_path(path) {
                result.incomplete = true;
                continue;
            }
            let version = if verify && budget > 0 && authorize() {
                budget -= 1;
                self.read_versioned(path).ok().map(|(_, version)| version)
            } else {
                // Keep visible but unchecked edits distinct from a complete check.
                result.incomplete |= verify;
                None
            };
            result.paths.insert(path.to_owned(), version);
        }
        result
    }

    pub fn list(&self, path: &str) -> Result<Listing> {
        if !path.is_empty() {
            crate::platform_fs(aw_platform::scoped_fs::validate_path(path))?;
        }
        let _guard = crate::platform_fs(self.root.lock())?;
        let mut result = crate::platform_fs(self.root.list(path)).map(listing)?;
        result
            .entries
            .retain(|entry| !self.root.is_private_path(&entry.path).unwrap_or(true));
        Ok(result)
    }

    /// Bounded filename/path search for the human workspace navigator. This is
    /// not model context and never follows unsupported/symlink/reparse entries.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Entry>> {
        self.search_with_cancel(query, limit, || false)
    }

    pub fn search_with_cancel(
        &self,
        query: &str,
        limit: usize,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<Vec<Entry>> {
        if query.trim().is_empty()
            || query.len() > 256
            || query.chars().any(char::is_control)
            || !(1..=200).contains(&limit)
        {
            return Err(Error::Config(
                "file search needs a 1..256 byte query and limit 1..200".into(),
            ));
        }
        let needle = query.to_lowercase();
        let mut queue = VecDeque::from([String::new()]);
        let mut matches = Vec::new();
        let mut directories = 0usize;
        let mut entries_seen = 0usize;

        while let Some(path) = queue.pop_front() {
            if cancelled() {
                return Ok(matches);
            }
            directories = directories.saturating_add(1);
            if directories > 2048 || entries_seen > 50_000 {
                break;
            }
            let listing = match self.list(&path) {
                Ok(listing) => listing,
                Err(_) if !path.is_empty() => continue,
                Err(error) => return Err(error),
            };
            for entry in listing.entries {
                if cancelled() {
                    return Ok(matches);
                }
                entries_seen = entries_seen.saturating_add(1);
                if entry.path.to_lowercase().contains(&needle)
                    || entry.name.to_lowercase().contains(&needle)
                {
                    matches.push(entry.clone());
                    if matches.len() >= limit {
                        return Ok(matches);
                    }
                }
                if entry.kind == EntryKind::Directory && !is_search_noise(&entry.path) {
                    queue.push_back(entry.path);
                }
                if entries_seen > 50_000 {
                    break;
                }
            }
        }
        Ok(matches)
    }
}

fn is_search_noise(path: &str) -> bool {
    path.split('/').any(|part| {
        matches!(
            part,
            ".git" | "node_modules" | "target" | ".direnv" | ".next" | ".cache" | "__pycache__"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicUsize, Ordering},
    };

    #[test]
    fn human_browse_does_not_hide_unowned_private_looking_names() {
        let root = std::env::temp_dir().join(format!(
            "aw-browse-private-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(".aw-stage-42-0123456789abcdef.tmp"), "secret").unwrap();
        fs::write(root.join("ordinary.txt"), "public").unwrap();
        let browser = WorkspaceFiles::open(&root).unwrap();
        let listed = browser.list("").unwrap();
        assert!(listed.entries.iter().any(|e| e.name == "ordinary.txt"));
        assert!(listed
            .entries
            .iter()
            .any(|e| e.name == ".aw-stage-42-0123456789abcdef.tmp"));
        assert_eq!(
            browser.read(".aw-stage-42-0123456789abcdef.tmp").unwrap(),
            "secret"
        );
        let observed = [
            ("ordinary.txt", false),
            (".aw-stage-42-0123456789abcdef.tmp", true),
        ];
        let checked = browser.inspect_paths(observed.into_iter(), || true);
        assert!(!checked.incomplete);
        assert_eq!(checked.paths["ordinary.txt"], None);
        assert_eq!(
            checked.paths[observed[1].0],
            Some(Sha256::digest(b"secret").into())
        );
        let denied = browser.inspect_paths(observed.into_iter(), || false);
        assert!(denied.incomplete);
        assert!(denied.paths.values().all(Option::is_none));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn cancellable_search_stops_before_traversing_more_directories() {
        let root = std::env::temp_dir().join(format!("aw-browse-cancel-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir(&root).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        }
        for index in 0..8 {
            let dir = root.join(format!("d{index}"));
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("needle.txt"), b"x").unwrap();
        }
        let files = WorkspaceFiles::open(&root).unwrap();
        let polls = AtomicUsize::new(0);
        let found = files
            .search_with_cancel("needle", 80, || polls.fetch_add(1, Ordering::SeqCst) >= 1)
            .unwrap();
        assert!(found.is_empty());
        assert!(polls.load(Ordering::SeqCst) <= 3);
        fs::remove_dir_all(root).unwrap();
    }
}
