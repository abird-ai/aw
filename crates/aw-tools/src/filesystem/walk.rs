//! Descriptor-backed traversal, hidden/ignore semantics, and bounded work.
//! Consumers provide opened-capability access; the walker never opens paths
//! through the ambient OS namespace.
use crate::filesystem::{path, Kind};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

pub const MAX_ENTRY_RESULTS: usize = 16_384;
pub const MAX_IGNORE_BYTES: usize = 64 * 1024;
pub const MAX_IGNORE_LINES: usize = 1024;
const MAX_IGNORE_TOTAL_BYTES: usize = 4 * 1024 * 1024;
const MAX_IGNORE_FILES: usize = 256;
#[derive(Clone, Debug)]
pub struct WalkEntry {
    pub name: String,
    pub path: String,
    pub kind: Kind,
    pub hidden: bool,
}
pub struct Listing {
    pub entries: Vec<WalkEntry>,
    pub incomplete: bool,
    pub path_encoding: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendErrorKind {
    Missing,
    Unavailable,
    Limit,
    Other,
}
pub trait Backend {
    type Error;
    fn list(&self, path: &str, max: usize) -> Result<Listing, Self::Error>;
    fn read_bytes(&self, path: &str, max: usize) -> Result<Vec<u8>, Self::Error>;
    fn classify(&self, error: &Self::Error) -> BackendErrorKind;
    /// True only when the current no-follow namespace object is exactly owned
    /// by the host's private-artifact registry. Filename shape is irrelevant.
    fn private_entry(&self, _path: &str) -> Result<bool, Self::Error> {
        Ok(false)
    }
}
#[derive(Debug)]
pub enum WalkError<E> {
    Source(E),
    Cancelled,
    IgnoreLimit,
    InvalidIgnore,
}
#[derive(Default, Clone, Copy, Debug)]
pub struct Progress {
    pub directory_budget: bool,
    pub traversal_error: bool,
    pub ignore_rules: bool,
    pub path_encoding: bool,
}
impl Progress {
    pub fn incomplete(self) -> bool {
        self.directory_budget || self.traversal_error || self.ignore_rules || self.path_encoding
    }
    pub fn reason(self) -> Option<&'static str> {
        if self.directory_budget {
            Some("directory_budget")
        } else if self.traversal_error {
            Some("traversal_error")
        } else if self.ignore_rules {
            Some("ignore_rules")
        } else {
            None
        }
    }
}
#[derive(Default)]
struct IgnoreWork {
    bytes: usize,
    files: usize,
    unavailable: bool,
}
impl IgnoreWork {
    fn capacity(&self) -> usize {
        if self.files >= MAX_IGNORE_FILES {
            return 0;
        }
        (MAX_IGNORE_BYTES + 1).min(MAX_IGNORE_TOTAL_BYTES.saturating_sub(self.bytes))
    }
    fn charge(&mut self, bytes: usize) {
        self.files += 1;
        self.bytes = self.bytes.saturating_add(bytes);
    }
}
struct IgnoreLevel {
    rules: Gitignore,
    parent: Option<Arc<IgnoreLevel>>,
}
impl IgnoreLevel {
    fn ignored(&self, path: &str, is_dir: bool) -> bool {
        let mut level = Some(self);
        while let Some(value) = level {
            match value.rules.matched(Path::new(path), is_dir) {
                ignore::Match::Ignore(_) => return true,
                ignore::Match::Whitelist(_) => return false,
                ignore::Match::None => {}
            }
            level = value.parent.as_deref();
        }
        false
    }
}
fn parse_ignore(dir: &str, bytes: &[u8]) -> Option<Gitignore> {
    let contents = std::str::from_utf8(bytes).ok()?;
    if contents.lines().count() > MAX_IGNORE_LINES {
        return None;
    }
    let mut builder = GitignoreBuilder::new(dir);
    for line in contents.lines() {
        builder.add_line(None, line).ok()?;
    }
    builder.build().ok()
}
fn ignore_file<B: Backend>(
    backend: &B,
    dir: &str,
    parent: Option<Arc<IgnoreLevel>>,
    work: &mut IgnoreWork,
) -> Result<Option<Arc<IgnoreLevel>>, WalkError<B::Error>> {
    let max = work.capacity();
    if max == 0 {
        work.unavailable = true;
        return Ok(parent);
    }
    let Ok(path) = path::join_relative(dir, ".gitignore") else {
        work.unavailable = true;
        return Ok(parent);
    };
    // Ignore files are optional filters, not authority. Keep inherited rules
    // on failure, but never apply a partial file or retry in another namespace.
    let rules = match backend.read_bytes(&path, max) {
        Ok(bytes) => {
            work.charge(bytes.len());
            if bytes.len() > MAX_IGNORE_BYTES || bytes.len() > max {
                None
            } else {
                parse_ignore(dir, &bytes)
            }
        }
        Err(error) => match backend.classify(&error) {
            BackendErrorKind::Missing => return Ok(parent),
            BackendErrorKind::Limit => {
                // No actual byte count; reserve the full request.
                work.charge(max);
                None
            }
            BackendErrorKind::Unavailable => None,
            BackendErrorKind::Other => return Err(WalkError::Source(error)),
        },
    };
    let Some(rules) = rules else {
        work.unavailable = true;
        return Ok(parent);
    };
    Ok(Some(Arc::new(IgnoreLevel { rules, parent })))
}
struct Level {
    path: String,
    depth: usize,
    rules: Option<Arc<IgnoreLevel>>,
}
pub fn walk<B: Backend>(
    backend: &B,
    start: &str,
    depth: usize,
    hidden: bool,
    gitignore: bool,
    cancelled: &dyn Fn() -> bool,
    mut visit: impl FnMut(&WalkEntry) -> Result<bool, WalkError<B::Error>>,
) -> Result<Progress, WalkError<B::Error>> {
    let mut work = IgnoreWork::default();
    // The named directory is the traversal root, not its ancestors.
    // No parent or global ignore config is imported into this search.
    let mut stack = vec![Level {
        path: start.into(),
        depth: 0,
        rules: None,
    }];
    let mut progress = Progress::default();
    let mut visited = 0usize;
    let deadline = Instant::now() + Duration::from_secs(15);
    while let Some(level) = stack.pop() {
        if cancelled() {
            return Err(WalkError::Cancelled);
        }
        if Instant::now() >= deadline
            || visited >= super::MAX_WALK_VISITS
            || level.depth >= super::MAX_WALK_DEPTH
        {
            progress.directory_budget = true;
            break;
        }
        let listing = match backend.list(&level.path, MAX_ENTRY_RESULTS) {
            Ok(listing) => listing,
            Err(e) if level.depth == 0 => return Err(WalkError::Source(e)),
            Err(_) => {
                progress.traversal_error = true;
                continue;
            }
        };
        let rules = if gitignore {
            ignore_file(backend, &level.path, level.rules, &mut work)?
        } else {
            None
        };
        let mut entries = listing.entries;
        entries.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        let mut children = Vec::new();
        for entry in entries {
            if cancelled() {
                return Err(WalkError::Cancelled);
            }
            visited += 1;
            if visited > super::MAX_WALK_VISITS || Instant::now() >= deadline {
                progress.directory_budget = true;
                progress.ignore_rules = work.unavailable;
                return Ok(progress);
            }
            let private = match backend.private_entry(&entry.path) {
                Ok(value) => value,
                Err(_) => {
                    progress.traversal_error = true;
                    continue;
                }
            };
            if private
                || (!hidden && entry.hidden)
                || rules
                    .as_ref()
                    .is_some_and(|r| r.ignored(&entry.path, entry.kind == Kind::Dir))
            {
                continue;
            }
            if visit(&entry)? {
                progress.ignore_rules = work.unavailable;
                return Ok(progress);
            }
            if entry.kind == Kind::Dir && level.depth + 1 < depth {
                children.push(entry.path);
            }
        }
        progress.directory_budget |= listing.incomplete;
        progress.path_encoding |= listing.path_encoding;
        for path in children.into_iter().rev() {
            stack.push(Level {
                path,
                depth: level.depth + 1,
                rules: rules.clone(),
            });
        }
    }
    progress.ignore_rules = work.unavailable;
    Ok(progress)
}
pub fn explicitly_ignored<B: Backend>(
    backend: &B,
    exact_path: &str,
    is_dir: bool,
) -> Result<(bool, bool), WalkError<B::Error>> {
    if path::validate(exact_path).is_err() {
        return Ok((false, true));
    }
    let root = path::root_prefix(exact_path);
    if exact_path == root || exact_path == "." {
        return Ok((false, false));
    }
    let mut work = IgnoreWork::default();
    let mut parent = root;
    let mut rules = None;
    // As in a walk, an excluded directory is pruned before its rules are read.
    let directories = exact_path
        .match_indices('/')
        .filter(|(end, _)| *end > root.len())
        .map(|(end, _)| &exact_path[..end]);
    for child in directories.chain(std::iter::once(exact_path)) {
        rules = ignore_file(backend, parent, rules, &mut work)?;
        let directory = is_dir || child != exact_path;
        if rules.as_ref().is_some_and(|r| r.ignored(child, directory)) {
            return Ok((true, work.unavailable));
        }
        parent = child;
    }
    Ok((false, work.unavailable))
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    struct Fake {
        dirs: BTreeMap<String, Vec<WalkEntry>>,
        ignore: BTreeMap<String, Vec<u8>>,
    }
    impl Backend for Fake {
        type Error = &'static str;
        fn list(&self, path: &str, _: usize) -> Result<Listing, Self::Error> {
            Ok(Listing {
                entries: self.dirs.get(path).cloned().ok_or("missing")?,
                incomplete: false,
                path_encoding: false,
            })
        }
        fn read_bytes(&self, path: &str, max: usize) -> Result<Vec<u8>, Self::Error> {
            let bytes = self.ignore.get(path).ok_or("missing")?;
            if bytes.len() > max {
                return Err("limit");
            }
            Ok(bytes.clone())
        }
        fn classify(&self, error: &&'static str) -> BackendErrorKind {
            match *error {
                "missing" => BackendErrorKind::Missing,
                "limit" => BackendErrorKind::Limit,
                _ => BackendErrorKind::Other,
            }
        }
    }
    #[test]
    fn oversized_ignore_reads_consume_the_remaining_budget() {
        let fake = Fake {
            dirs: BTreeMap::new(),
            ignore: BTreeMap::from([
                (".gitignore".into(), vec![b'x'; MAX_IGNORE_BYTES + 1]),
                ("last/.gitignore".into(), b"*".to_vec()),
            ]),
        };
        let mut work = IgnoreWork {
            bytes: MAX_IGNORE_TOTAL_BYTES - MAX_IGNORE_BYTES - 2,
            ..Default::default()
        };
        // Missing is free, then an oversized success leaves a one-byte request.
        for dir in ["missing", "", "", "last"] {
            assert!(ignore_file(&fake, dir, None, &mut work).unwrap().is_none());
        }
        assert_eq!((work.files, work.bytes), (2, MAX_IGNORE_TOTAL_BYTES));
        assert!(work.unavailable);
    }
    #[test]
    fn absolute_ignore_lookups_stay_in_their_namespace() {
        let fake = Fake {
            dirs: BTreeMap::new(),
            ignore: BTreeMap::from([
                (".gitignore".into(), vec![0xff]),
                ("/.gitignore".into(), b"/src/\n".to_vec()),
                ("/src/.gitignore".into(), vec![0xff]),
                ("C:/.gitignore".into(), b"/code.rs\n".to_vec()),
                ("//server/.gitignore".into(), vec![0xff]),
                ("//server/share/.gitignore".into(), b"/code.rs\n".to_vec()),
            ]),
        };
        for path in ["/src/code.rs", "C:/code.rs", "//server/share/code.rs"] {
            assert_eq!(
                explicitly_ignored(&fake, path, false).unwrap(),
                (true, false)
            );
        }
    }
    #[test]
    fn requested_root_does_not_read_parent_ignore_files() {
        let fake = Fake {
            dirs: BTreeMap::from([(
                "src".into(),
                vec![WalkEntry {
                    name: "visible.rs".into(),
                    path: "src/visible.rs".into(),
                    kind: Kind::File,
                    hidden: false,
                }],
            )]),
            ignore: BTreeMap::from([(".gitignore".into(), b"src/visible.rs\n".to_vec())]),
        };
        let mut output = Vec::new();
        let progress = walk(&fake, "src", 1, false, true, &|| false, |entry| {
            output.push(entry.path.clone());
            Ok(false)
        })
        .unwrap();
        assert_eq!(output, ["src/visible.rs"]);
        assert!(!progress.ignore_rules);
    }
    #[test]
    fn invalid_or_oversized_ignore_is_incomplete_not_a_hard_error() {
        for bad in [vec![0xff], vec![b'x'; MAX_IGNORE_BYTES + 1]] {
            let fake = Fake {
                dirs: BTreeMap::from([(
                    "".into(),
                    vec![WalkEntry {
                        name: "safe.rs".into(),
                        path: "safe.rs".into(),
                        kind: Kind::File,
                        hidden: false,
                    }],
                )]),
                ignore: BTreeMap::from([(".gitignore".into(), bad)]),
            };
            let mut output = Vec::new();
            let progress = walk(&fake, "", 1, false, true, &|| false, |entry| {
                output.push(entry.path.clone());
                Ok(false)
            })
            .unwrap();
            assert_eq!(output, ["safe.rs"]);
            assert!(progress.ignore_rules);
        }
    }
    #[test]
    fn depth_and_hidden_are_shared_across_consumers() {
        let entries = vec![
            WalkEntry {
                name: ".secret".into(),
                path: ".secret".into(),
                kind: Kind::File,
                hidden: true,
            },
            WalkEntry {
                name: "src".into(),
                path: "src".into(),
                kind: Kind::Dir,
                hidden: false,
            },
        ];
        let fake = Fake {
            dirs: BTreeMap::from([
                ("".into(), entries),
                (
                    "src".into(),
                    vec![WalkEntry {
                        name: "hello.rs".into(),
                        path: "src/hello.rs".into(),
                        kind: Kind::File,
                        hidden: false,
                    }],
                ),
            ]),
            ignore: BTreeMap::new(),
        };
        let mut seen = Vec::new();
        walk(&fake, "", 1, false, false, &|| false, |e| {
            seen.push(e.path.clone());
            Ok(false)
        })
        .unwrap();
        assert_eq!(seen, ["src"]);
        seen.clear();
        walk(&fake, "", 2, true, false, &|| false, |e| {
            seen.push(e.path.clone());
            Ok(false)
        })
        .unwrap();
        assert_eq!(seen, [".secret", "src", "src/hello.rs"]);
    }
}
