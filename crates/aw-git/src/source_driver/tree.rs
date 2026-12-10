//! Read-only Git-relevant tree observation and private-index construction.
//! The same observation is used for planning, capture and final revalidation.
use super::{git_error, hash_part, head, is_oid, run, run_os};
use crate::{ChangeGroup, RepoPath, Repository, MAX_WIRE_BYTES};
use aw_agent_core::{Error, Result};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs::{self, Metadata},
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    File,
    Executable,
    Symlink,
    Gitlink,
}
impl Mode {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "100644" => Ok(Self::File),
            "100755" => Ok(Self::Executable),
            "120000" => Ok(Self::Symlink),
            "160000" => Ok(Self::Gitlink),
            _ => Err(Error::Denied("unsupported Git tree mode")),
        }
    }
    fn as_str(self) -> &'static str {
        match self {
            Self::File => "100644",
            Self::Executable => "100755",
            Self::Symlink => "120000",
            Self::Gitlink => "160000",
        }
    }
    fn regular(self) -> bool {
        matches!(self, Self::File | Self::Executable)
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    mode: Mode,
    oid: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Tree(BTreeMap<RepoPath, Entry>);

impl Tree {
    pub(super) fn fingerprint(&self) -> String {
        let mut hash = Sha256::new();
        hash.update(b"aw-git-flat-tree-v1\0");
        for (path, entry) in &self.0 {
            hash_part(&mut hash, path.bytes());
            hash_part(&mut hash, entry.mode.as_str().as_bytes());
            hash_part(&mut hash, entry.oid.as_bytes());
        }
        format!("{:x}", hash.finalize())
    }

    fn changed_paths<'a>(&'a self, next: &'a Self) -> impl Iterator<Item = &'a RepoPath> {
        self.0
            .iter()
            .filter(|(path, entry)| next.0.get(*path) != Some(*entry))
            .map(|(path, _)| path)
            .chain(next.0.keys().filter(|path| !self.0.contains_key(*path)))
    }

    fn has_descendants(&self, path: &RepoPath) -> bool {
        use std::ops::Bound::{Included, Unbounded};
        let mut prefix = path.bytes().to_vec();
        prefix.push(b'/');
        self.0
            .range::<[u8], _>((Included(prefix.as_slice()), Unbounded))
            .next()
            .is_some_and(|(candidate, _)| candidate.bytes().starts_with(&prefix))
    }

    fn insert(&mut self, path: RepoPath, mode: Mode, oid: String) -> Result<()> {
        if !is_oid(&oid) || self.0.insert(path, Entry { mode, oid }).is_some() {
            return Err(Error::Storage("invalid or duplicate Git tree entry"));
        }
        Ok(())
    }
}

fn records(bytes: &[u8]) -> Result<impl Iterator<Item = &[u8]>> {
    let (body, limit) = if bytes.is_empty() {
        (bytes, 0)
    } else {
        (
            bytes
                .strip_suffix(&[0])
                .ok_or(Error::Storage("unterminated Git paths"))?,
            usize::MAX,
        )
    };
    Ok(body.split(|&b| b == 0).take(limit))
}

fn entry_parts(record: &[u8]) -> Result<(&str, RepoPath)> {
    let tab = record
        .iter()
        .position(|&b| b == b'\t')
        .ok_or(Error::Storage("invalid Git tree record"))?;
    let metadata = std::str::from_utf8(&record[..tab])
        .map_err(|_| Error::Storage("invalid Git tree metadata"))?;
    let path = RepoPath::new(record[tab + 1..].to_vec()).map_err(git_error)?;
    Ok((metadata, path))
}

pub(super) fn committed_tree(repo: &Repository, revision: &str) -> Result<Tree> {
    let bytes = run(repo, &["ls-tree", "-r", "-z", revision])?;
    let mut tree = Tree::default();
    for record in records(&bytes)? {
        let (metadata, path) = entry_parts(record)?;
        let mut fields = metadata.split(' ');
        let mode = Mode::parse(fields.next().unwrap_or_default())?;
        let kind = if mode == Mode::Gitlink {
            "commit"
        } else {
            "blob"
        };
        if fields.next() != Some(kind) {
            return Err(Error::Storage("invalid Git tree object kind"));
        }
        let oid = fields.next().unwrap_or_default();
        if fields.next().is_some() {
            return Err(Error::Storage("invalid Git tree metadata"));
        }
        tree.insert(path, mode, oid.into())?;
    }
    Ok(tree)
}

fn real_index(repo: &Repository) -> Result<Tree> {
    let bytes = run(repo, &["ls-files", "-v", "--stage", "-z"])?;
    let mut tree = Tree::default();
    for record in records(&bytes)? {
        let (metadata, path) = entry_parts(record)?;
        let mut fields = metadata.split(' ');
        if fields.next() != Some("H") {
            return Err(Error::Denied("Git capture refuses hidden index entries"));
        }
        let mode = Mode::parse(fields.next().unwrap_or_default())?;
        let oid = fields.next().unwrap_or_default();
        if fields.next() != Some("0") || fields.next().is_some() {
            return Err(Error::Denied(
                "Git capture refuses conflicted index entries",
            ));
        }
        tree.insert(path, mode, oid.into())?;
    }
    Ok(tree)
}

fn config_bool(repo: &Repository, key: &str, default: bool) -> Result<bool> {
    match repo
        .run(&["config", "--bool", "--get", key], None, true)
        .map_err(git_error)?
        .as_slice()
    {
        b"" => Ok(default),
        b"true\n" => Ok(true),
        b"false\n" => Ok(false),
        _ => Err(Error::Storage("invalid Git boolean configuration")),
    }
}

// Never traverse a symlink/reparse parent, including when a tracked directory
// has become a symlink. A missing descendant is then a deletion.
fn path_metadata(root: &Path, relative: &RepoPath) -> Result<Option<(PathBuf, Metadata)>> {
    let mut path = root.to_owned();
    let mut parts = relative.bytes().split(|&b| b == b'/').peekable();
    while let Some(part) = parts.next() {
        let part = aw_platform::os_string_from_bytes(part.to_vec())?;
        let mut components = Path::new(&part).components();
        if !matches!(components.next(), Some(Component::Normal(_))) || components.next().is_some() {
            return Err(Error::Denied("unsafe Git worktree path component"));
        }
        path.push(part);
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        if parts.peek().is_none() {
            return Ok(Some((path, meta)));
        }
        if !meta.is_dir() || link_like(&path, &meta)? {
            return Ok(None);
        }
    }
    Err(Error::Storage("empty Git worktree path"))
}

fn link_like(path: &Path, meta: &Metadata) -> Result<bool> {
    #[cfg(unix)]
    {
        let _ = path;
        Ok(meta.file_type().is_symlink())
    }
    #[cfg(not(unix))]
    {
        Ok(meta.file_type().is_symlink() || aw_platform::path_is_link_like(path)?)
    }
}

fn executable(meta: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o100 != 0
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        false
    }
}

pub(super) fn object_id(bytes: &[u8]) -> Result<String> {
    let value = std::str::from_utf8(bytes)
        .ok()
        .and_then(|s| s.strip_suffix('\n'))
        .filter(|s| is_oid(s))
        .ok_or(Error::Storage("invalid Git object identity"))?;
    Ok(value.to_owned())
}

#[cfg(unix)]
fn hash_bytes(repo: &Repository, bytes: &[u8], write: bool) -> Result<String> {
    let mut args = vec![
        OsString::from("hash-object"),
        "--no-filters".into(),
        "--stdin".into(),
    ];
    if write {
        args.push("-w".into());
    }
    object_id(&run_os(repo, &args, Some(bytes), None)?)
}

// Batch regular path hashing; no per-file Git process or file-content buffer.
// Without -w Git computes the normalized blob OIDs without writing objects.
fn hash_regular(
    repo: &Repository,
    files: Vec<(RepoPath, Mode)>,
    write: bool,
    raw: bool,
    tree: &mut Tree,
) -> Result<()> {
    let mut files = files.into_iter().peekable();
    while files.peek().is_some() {
        let mut args = vec![OsString::from("hash-object")];
        if write {
            args.push("-w".into());
        }
        if raw {
            args.push("--no-filters".into());
        }
        args.push("--".into());
        let mut batch = Vec::new();
        let mut size = 0;
        while let Some((path, _)) = files.peek() {
            let next = path.bytes().len() + 4;
            if !batch.is_empty() && size + next > 16 * 1024 {
                break;
            }
            size += next;
            let (path, mode) = files.next().expect("peeked path");
            args.push(path.os().map_err(git_error)?);
            batch.push((path, mode));
        }
        let output = run_os(repo, &args, None, None)?;
        let mut lines = std::str::from_utf8(&output)
            .map_err(|_| Error::Storage("invalid Git hash response"))?
            .lines();
        for (path, mode) in batch {
            tree.insert(
                path,
                mode,
                lines
                    .next()
                    .ok_or(Error::Storage("missing Git blob identity"))?
                    .into(),
            )?;
        }
        if lines.next().is_some() {
            return Err(Error::Storage("extra Git blob identity"));
        }
    }
    Ok(())
}

pub(super) struct Snapshot {
    pub(super) base: String,
    base_tree: Tree,
    pub(super) tree: Tree,
    pub(super) status: String,
    clean_index: bool,
}
impl Snapshot {
    pub(super) fn read(repo: &Repository, write: bool) -> Result<Self> {
        Self::observe(repo, write, 0)
    }

    fn observe(repo: &Repository, write: bool, depth: usize) -> Result<Self> {
        if depth > 16 {
            return Err(Error::Limit("nested Git source depth"));
        }
        repo.guard_managed_checkout().map_err(git_error)?;
        let base = head(repo)?;
        let base_tree = committed_tree(repo, &base)?;
        let index = real_index(repo)?;
        let untracked = run(repo, &["ls-files", "--others", "--exclude-standard", "-z"])?;
        let clean_index = index == base_tree && untracked.is_empty();
        let mut status = Sha256::new();
        status.update(b"aw-git-capture-status-v1\0");
        hash_part(&mut status, index.fingerprint().as_bytes());
        hash_part(&mut status, &untracked);
        let status = format!("{:x}", status.finalize());

        let tree = observe_tree(repo, &base_tree, &index, &untracked, write, depth)?;
        if head(repo)? != base {
            return Err(Error::Conflict("Git HEAD changed during capture"));
        }
        repo.validate_binding().map_err(git_error)?;
        Ok(Self {
            base,
            base_tree,
            tree,
            status,
            clean_index,
        })
    }

    pub(super) fn clean(&self) -> bool {
        self.tree == self.base_tree
    }

    // Seed from committed HEAD and apply the exact final tree, not the user's
    // staged contents.
    pub(super) fn write_tree(&self, repo: &Repository, index: &Path) -> Result<String> {
        self.tree
            .write_index(repo, &self.base, &self.base_tree, index)?;
        let tree = object_id(&run_os(repo, &["write-tree".into()], None, Some(index))?)?;
        if committed_tree(repo, &tree)? != self.tree {
            return Err(Error::Conflict(
                "Git private index differs from observed tree",
            ));
        }
        Ok(tree)
    }
}

impl Tree {
    // Remove paths first to handle directory/file transitions.
    pub(super) fn write_index(
        &self,
        repo: &Repository,
        base: &str,
        base_tree: &Tree,
        index: &Path,
    ) -> Result<()> {
        let args = ["read-tree", "--no-sparse-checkout", base].map(OsString::from);
        run_os(repo, &args, None, Some(index))?;
        let mut input = Vec::new();
        let zero = "0".repeat(base.len());
        for path in base_tree.0.keys() {
            if !self.0.contains_key(path) {
                index_line(&mut input, "0", &zero, path);
            }
        }
        for (path, entry) in &self.0 {
            if base_tree.0.get(path) != Some(entry) {
                index_line(&mut input, entry.mode.as_str(), &entry.oid, path);
            }
        }
        if input.len() > 3 * MAX_WIRE_BYTES {
            return Err(Error::Limit("Git private index input"));
        }
        if !input.is_empty() {
            let args = ["update-index", "-z", "--index-info"].map(OsString::from);
            run_os(repo, &args, Some(&input), Some(index))?;
        }
        Ok(())
    }
}

/// Distinct stage-0 index and Git-normalized working tree for explicit handoff.
/// Unlike checkpoint capture, paths removed from the index are untracked if
/// still present, and only caller-selected untracked regular files are added.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct HandoffTrees {
    pub(super) base: String,
    pub(super) base_tree: Tree,
    pub(super) staged: Tree,
    pub(super) working: Tree,
}

impl HandoffTrees {
    // Review must cover the actual observed tree delta, not merely the
    // stat-cache-derived status listing. No rename pairing is needed here.
    pub(super) fn changed_paths(&self) -> BTreeSet<(ChangeGroup, &RepoPath)> {
        self.base_tree
            .changed_paths(&self.staged)
            .map(|p| (ChangeGroup::Staged, p))
            .chain(self.staged.changed_paths(&self.working).map(|p| {
                (
                    if self.staged.0.contains_key(p) {
                        ChangeGroup::Unstaged
                    } else {
                        ChangeGroup::Untracked
                    },
                    p,
                )
            }))
            .collect()
    }

    pub(super) fn read(repo: &Repository, selected: &[RepoPath], write: bool) -> Result<Self> {
        repo.guard_managed_checkout().map_err(git_error)?;
        let listed = Self::list_untracked(repo)?;
        Self::read_listed(repo, selected, write, &listed)
    }

    /// Cold inspection has no selection authority of its own. Read the
    /// actual child selection; the retained digest must match exactly.
    pub(super) fn read_materialized(repo: &Repository) -> Result<(Self, Vec<RepoPath>)> {
        repo.guard_managed_checkout().map_err(git_error)?;
        let listed = Self::list_untracked(repo)?;
        let mut selected = records(&listed)?
            .map(|path| RepoPath::new(path.to_vec()).map_err(git_error))
            .collect::<Result<Vec<_>>>()?;
        selected.sort_unstable();
        super::handoff::validate_selection(&selected)?;
        let trees = Self::read_listed(repo, &selected, false, &listed)?;
        Ok((trees, selected))
    }

    fn list_untracked(repo: &Repository) -> Result<Vec<u8>> {
        run(repo, &["ls-files", "--others", "--exclude-standard", "-z"])
    }

    fn read_listed(
        repo: &Repository,
        selected: &[RepoPath],
        write: bool,
        listed: &[u8],
    ) -> Result<Self> {
        let base = head(repo)?;
        let base_tree = committed_tree(repo, &base)?;
        let staged = real_index(repo)?;
        if base_tree
            .0
            .values()
            .chain(staged.0.values())
            .any(|entry| entry.mode == Mode::Gitlink)
        {
            return Err(Error::Denied(
                "Git handoff requires separately managed submodules",
            ));
        }
        // Intent-to-add is not an ordinary staged blob; real_index alone
        // cannot distinguish the placeholder empty blob from a staged file.
        let staged_diff = |mode| {
            run(
                repo,
                &[
                    "diff",
                    "--cached",
                    "--raw",
                    "-z",
                    "--no-renames",
                    "--no-ext-diff",
                    "--no-textconv",
                    mode,
                ],
            )
        };
        if staged_diff("--ita-visible-in-index")? != staged_diff("--ita-invisible-in-index")? {
            return Err(Error::Denied(
                "Git handoff refuses intent-to-add index entries",
            ));
        }

        // Base objects are verified by the planner. Check changed staged
        // blobs in one bounded batch, including staged-only content.
        let objects: BTreeSet<_> = staged
            .0
            .iter()
            .filter(|(path, entry)| base_tree.0.get(*path) != Some(*entry))
            .map(|(_, entry)| entry.oid.as_str())
            .collect();
        if !objects.is_empty() {
            let mut input = Vec::new();
            for oid in &objects {
                input.extend_from_slice(oid.as_bytes());
                input.push(b'\n');
            }
            let args = ["cat-file", "--batch-check=%(objecttype)"].map(OsString::from);
            let types = run_os(repo, &args, Some(&input), None)?;
            if types.len() != objects.len() * 5
                || types.chunks_exact(5).any(|kind| kind != b"blob\n")
            {
                return Err(Error::Conflict(
                    "Git handoff staged blob is missing or invalid",
                ));
            }
        }

        let untracked: BTreeSet<_> = records(listed)?.collect();
        let mut included = Vec::new();
        for path in selected {
            if !untracked.contains(path.bytes()) {
                return Err(Error::Conflict(
                    "selected Git path is no longer untracked and eligible",
                ));
            }
            repo.guard_untracked(path).map_err(git_error)?;
            repo.guard_attributes(path, true).map_err(git_error)?;
            included.extend_from_slice(path.bytes());
            included.push(0);
        }
        let working = observe_tree(repo, &staged, &staged, &included, write, 0)?;
        // A disappearing or replaced selected file cannot silently vanish.
        if selected.iter().any(|path| {
            !working
                .0
                .get(path)
                .is_some_and(|entry| entry.mode.regular())
        }) {
            return Err(Error::Conflict(
                "selected untracked Git file changed during handoff",
            ));
        }
        if head(repo)? != base || real_index(repo)? != staged {
            return Err(Error::Conflict(
                "Git base or staged tree changed during handoff",
            ));
        }
        repo.validate_binding().map_err(git_error)?;
        Ok(Self {
            base,
            base_tree,
            staged,
            working,
        })
    }
}

// Capture includes the final tracked and allowed untracked content, not
// the user's staged contents. Restore has a stricter physical namespace check.
fn observe_tree(
    repo: &Repository,
    base_tree: &Tree,
    index: &Tree,
    untracked: &[u8],
    write: bool,
    depth: usize,
) -> Result<Tree> {
    let mut paths: BTreeSet<RepoPath> = base_tree.0.keys().chain(index.0.keys()).cloned().collect();
    for record in records(untracked)? {
        let nested = record.ends_with(b"/");
        let path = RepoPath::new(record.strip_suffix(b"/").unwrap_or(record).to_vec())
            .map_err(git_error)?;
        if nested
            && !base_tree
                .0
                .get(&path)
                .into_iter()
                .chain(index.0.get(&path))
                .any(|entry| entry.mode == Mode::Gitlink)
        {
            return Err(Error::Denied(
                "untracked nested Git repository is not a regular-file source",
            ));
        }
        paths.insert(path);
    }

    let filemode = config_bool(repo, "core.filemode", true)?;
    let symlinks = config_bool(repo, "core.symlinks", true)?;
    let mut tree = Tree::default();
    let mut regular = Vec::new();
    let mut raw = Vec::new();
    for path in paths {
        let original = index.0.get(&path).or_else(|| base_tree.0.get(&path));
        let tracked = original.is_some();
        let Some((full, meta)) = path_metadata(repo.root(), &path)? else {
            continue; // tracked deletion
        };
        if link_like(&full, &meta)? {
            if !tracked {
                continue; // untracked links are never captured or followed
            }
            if !meta.file_type().is_symlink() {
                return Err(Error::Denied("tracked reparse point is not a Git symlink"));
            }
            #[cfg(not(unix))]
            return Err(Error::Denied(
                "native Git symlink capture is unavailable on this platform",
            ));
            #[cfg(unix)]
            {
                let target = fs::read_link(&full)?;
                tree.insert(
                    path,
                    Mode::Symlink,
                    hash_bytes(repo, target.as_os_str().as_encoded_bytes(), write)?,
                )?;
            }
        } else if meta.is_file() {
            let original_mode = original.map(|entry| entry.mode);
            if !symlinks && original_mode == Some(Mode::Symlink) {
                raw.push((path, Mode::Symlink));
            } else {
                let mode = if filemode {
                    if executable(&meta) {
                        Mode::Executable
                    } else {
                        Mode::File
                    }
                } else {
                    original_mode
                        .filter(|mode| mode.regular())
                        .unwrap_or(Mode::File)
                };
                regular.push((path, mode));
            }
        } else if meta.is_dir() {
            let known_link = base_tree
                .0
                .get(&path)
                .into_iter()
                .chain(index.0.get(&path))
                .any(|entry| entry.mode == Mode::Gitlink);
            if known_link {
                if let Some(oid) = gitlink(repo, &full, index.0.get(&path), depth)? {
                    if original.is_some_and(|entry| entry.oid.len() != oid.len()) {
                        return Err(Error::Denied(
                            "Gitlink object format differs from its superproject",
                        ));
                    }
                    tree.insert(path, Mode::Gitlink, oid)?;
                }
            }
            // Ordinary directories are represented by their file entries.
        } else if tracked {
            return Err(Error::Denied("unsupported Git worktree file type"));
        }
    }
    hash_regular(repo, regular, write, false, &mut tree)?;
    hash_regular(repo, raw, write, true, &mut tree)?;
    Ok(tree)
}

/// A restore preserves the base index. Therefore a new or changed gitlink
/// cannot be materialized as an empty directory: doing so would silently use
/// the old OID. Such links require separately authorized nested material.
pub(super) fn check_restore_gitlinks(base: &Tree, captured: &Tree) -> Result<()> {
    for (path, entry) in &captured.0 {
        if entry.mode == Mode::Gitlink && base.0.get(path) != Some(entry) {
            return Err(Error::Denied(
                "Git restore requires separate materialization for changed or added gitlinks",
            ));
        }
    }
    // Replacing a base gitlink with a directory of ordinary files is also
    // ambiguous to Git's base-index untracked enumeration.
    for (path, entry) in &base.0 {
        if entry.mode != Mode::Gitlink || captured.0.contains_key(path) {
            continue;
        }
        let mut prefix = path.bytes().to_vec();
        prefix.push(b'/');
        if captured
            .0
            .range(path.clone()..)
            .take_while(|(candidate, _)| candidate.bytes().starts_with(path.bytes()))
            .any(|(candidate, _)| candidate.bytes().starts_with(&prefix))
        {
            return Err(Error::Denied(
                "Git restore cannot replace a base gitlink with a directory",
            ));
        }
    }
    Ok(())
}

pub(super) fn verify_committed_checkout(repo: &Repository, commit: &str) -> Result<()> {
    let base = committed_tree(repo, commit)?;
    if base.0.values().any(|entry| entry.mode == Mode::Gitlink) {
        return Err(Error::Denied(
            "pinned checkout requires separately managed submodules",
        ));
    }
    verify_restored(repo, &base, &base)
}

pub(super) fn verify_restored(repo: &Repository, base: &Tree, captured: &Tree) -> Result<()> {
    verify_restore_tree(repo, base, captured, false)
}

/// Abandon only a never-published, independently protected candidate.
/// Missing expected entries/ancestor directories are allowed, but every
/// remaining leaf of a partial checkout must match the intended blob
/// exactly. Neither this nor the complete check is authority to delete.
pub(super) fn verify_partial_restore(
    repo: &Repository,
    base: &Tree,
    captured: &Tree,
) -> Result<()> {
    verify_restore_tree(repo, base, captured, true)
}

fn verify_restore_tree(
    repo: &Repository,
    base: &Tree,
    captured: &Tree,
    allow_partial: bool,
) -> Result<()> {
    repo.guard_managed_checkout().map_err(git_error)?;
    let index_path = repo.git_dir.join("index");
    let index_meta = fs::symlink_metadata(&index_path)?;
    if !index_meta.is_file()
        || link_like(&index_path, &index_meta)?
        || !path_absent(&repo.git_dir.join("index.lock"))?
        || &real_index(repo)? != base
    {
        return Err(Error::Conflict("restored Git index differs from base"));
    }
    check_restore_gitlinks(base, captured)?;
    let filemode = config_bool(repo, "core.filemode", true)?;
    let symlinks = config_bool(repo, "core.symlinks", true)?;
    let mut actual = Tree::default();
    let mut regular = Vec::new();
    let mut raw = Vec::new();
    // Enumerate the physical namespace, not Git's untracked view: ignored
    // files, foreign empty directories and nonempty gitlinks all matter.
    // Only descend through expected directory prefixes; never follow links.
    let mut directories = vec![(repo.root().to_owned(), Vec::<u8>::new())];
    let mut budget = MAX_WIRE_BYTES;
    while let Some((directory, prefix)) = directories.pop() {
        for entry in fs::read_dir(&directory)? {
            let entry = entry?;
            let name = entry.file_name();
            if prefix.is_empty() && name == ".git" {
                continue; // exact linked-worktree pointer checked by restore owner
            }
            let mut bytes = prefix.clone();
            if !bytes.is_empty() {
                bytes.push(b'/');
            }
            bytes.extend_from_slice(name.as_encoded_bytes());
            budget = budget
                .checked_sub(bytes.len() + 1)
                .ok_or(Error::Limit("Git restored namespace exceeds bound"))?;
            let path = RepoPath::new(bytes).map_err(git_error)?;
            let expected = captured.0.get(&path);
            let full = entry.path();
            let meta = fs::symlink_metadata(&full)?;
            if meta.is_dir() && !link_like(&full, &meta)? {
                match expected {
                    Some(expected) if expected.mode == Mode::Gitlink => {
                        if fs::read_dir(&full)?.next().transpose()?.is_some() {
                            return Err(Error::Conflict("restored Gitlink is not empty"));
                        }
                        actual.insert(path, Mode::Gitlink, expected.oid.clone())?;
                    }
                    None if captured.has_descendants(&path) => {
                        directories.push((full, path.bytes().to_vec()));
                    }
                    _ => {
                        return Err(Error::Conflict(
                            "unexpected directory in restored Git worktree",
                        ))
                    }
                }
                continue;
            }
            let expected =
                expected.ok_or(Error::Conflict("unexpected leaf in restored Git worktree"))?;
            if link_like(&full, &meta)? {
                if expected.mode != Mode::Symlink || !meta.file_type().is_symlink() {
                    return Err(Error::Conflict("unexpected link in restored Git worktree"));
                }
                #[cfg(not(unix))]
                return Err(Error::Denied("native Git symlink verification unavailable"));
                #[cfg(unix)]
                {
                    let target = fs::read_link(&full)?;
                    actual.insert(
                        path,
                        Mode::Symlink,
                        hash_bytes(repo, target.as_os_str().as_encoded_bytes(), false)?,
                    )?;
                }
            } else if meta.is_file() {
                if !symlinks && expected.mode == Mode::Symlink {
                    raw.push((path, Mode::Symlink));
                } else if expected.mode.regular() {
                    let mode = if !filemode {
                        expected.mode
                    } else if executable(&meta) {
                        Mode::Executable
                    } else {
                        Mode::File
                    };
                    regular.push((path, mode));
                } else {
                    return Err(Error::Conflict(
                        "unexpected file mode in restored Git worktree",
                    ));
                }
            } else {
                return Err(Error::Conflict(
                    "unexpected object in restored Git worktree",
                ));
            }
        }
    }
    let complete = actual.0.len() + regular.len() + raw.len() == captured.0.len();
    if !complete && !allow_partial {
        return Err(Error::Conflict("restored Git worktree is incomplete"));
    }
    // Preserve the original normalized Git semantics for complete versions.
    // For partial checkout disposal, require raw bytes instead of assuming
    // a conversion with missing attributes produces the intended content.
    hash_regular(repo, regular, false, !complete, &mut actual)?;
    hash_regular(repo, raw, false, true, &mut actual)?;
    if actual
        .0
        .iter()
        .any(|(path, entry)| captured.0.get(path) != Some(entry))
    {
        return Err(Error::Conflict(
            "restored Git worktree differs from captured tree",
        ));
    }
    repo.validate_binding().map_err(git_error)?;
    Ok(())
}

fn index_line(input: &mut Vec<u8>, mode: &str, oid: &str, path: &RepoPath) {
    input.extend_from_slice(mode.as_bytes());
    input.push(b' ');
    input.extend_from_slice(oid.as_bytes());
    input.push(b'\t');
    input.extend_from_slice(path.bytes());
    input.push(0);
}

fn gitlink(
    repo: &Repository,
    path: &Path,
    indexed: Option<&Entry>,
    depth: usize,
) -> Result<Option<String>> {
    match fs::symlink_metadata(path.join(".git")) {
        Ok(meta) => {
            if link_like(&path.join(".git"), &meta)? {
                return Err(Error::Denied("Gitlink administration cannot be a symlink"));
            }
            let nested = Repository::discover(repo.git(), path).map_err(git_error)?;
            if nested.root() != path.canonicalize()? {
                return Err(Error::Denied(
                    "Gitlink does not identify its own repository",
                ));
            }
            let snapshot = Snapshot::observe(&nested, false, depth + 1)?;
            if !snapshot.clean() || !snapshot.clean_index {
                return Err(Error::Conflict("initialized Git submodule is dirty"));
            }
            Ok(Some(snapshot.base))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // An uninitialized empty worktree retains the indexed gitlink.
            // A missing path (handled above) or removed index entry is deletion.
            if let Some(entry) = indexed.filter(|entry| entry.mode == Mode::Gitlink) {
                if fs::read_dir(path)?.next().transpose()?.is_some() {
                    return Err(Error::Denied(
                        "uninitialized Gitlink contains unexpected files",
                    ));
                }
                Ok(Some(entry.oid.clone()))
            } else {
                Ok(None)
            }
        }
        Err(error) => Err(error.into()),
    }
}

// Private physical artifact custody only. The original Prepared operation
// still owns recovery; the marker is not permission, completion or a second
// operation receipt. The host must exclude other Git/admin writers, including
// surviving Git workers, before inspection or cleanup. Restart recovery
// requires the reserved artifact namespace to have remained protected;
// directory IDs are not cryptographic proof against hostile same-UID writers.
#[derive(PartialEq, Eq)]
struct IndexOwner {
    prepared: String,
    parent: (u64, u64),
    directory: (u64, u64),
}

impl IndexOwner {
    const MAX_BYTES: u64 = 256;

    fn encode(&self) -> String {
        format!(
            "aw-git-index-v1\n{}\n{} {}\n{} {}\n",
            self.prepared, self.parent.0, self.parent.1, self.directory.0, self.directory.1
        )
    }

    fn read(path: &Path) -> Result<Self> {
        use std::io::Read;
        let metadata = fs::symlink_metadata(path)?;
        if !metadata.is_file() || aw_platform::path_is_link_like(path)? {
            return Err(Error::Conflict(
                "invalid Git private index ownership marker",
            ));
        }
        let mut bytes = Vec::new();
        aw_platform::open_private_existing(path, false)?
            .take(Self::MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > Self::MAX_BYTES {
            return Err(Error::Conflict(
                "oversized Git private index ownership marker",
            ));
        }
        let invalid = || Error::Conflict("invalid Git private index ownership marker");
        let raw = std::str::from_utf8(&bytes).map_err(|_| invalid())?;
        let mut fields = raw.split_ascii_whitespace();
        if fields.next() != Some("aw-git-index-v1") {
            return Err(invalid());
        }
        let prepared = fields
            .next()
            .filter(|id| super::is_digest(id))
            .ok_or_else(invalid)?
            .to_owned();
        let mut number = || {
            fields
                .next()
                .and_then(|field| field.parse::<u64>().ok())
                .ok_or_else(invalid)
        };
        let owner = Self {
            prepared,
            parent: (number()?, number()?),
            directory: (number()?, number()?),
        };
        if owner.encode() != raw {
            return Err(invalid());
        }
        Ok(owner)
    }
}

fn path_absent(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error.into()),
    }
}

pub(super) struct PrivateIndexes<'a> {
    repo: &'a Repository,
    prepared: &'a str,
    path: PathBuf,
    identity: aw_platform::DirectoryIdentity,
}

impl<'a> PrivateIndexes<'a> {
    fn paths(repo: &Repository, prepared: &str) -> (PathBuf, PathBuf) {
        let name = format!("aw-capture-{prepared}");
        (
            repo.git_dir.join(&name),
            repo.git_dir.join(format!("{name}.owner")),
        )
    }

    pub(super) fn require_absent(repo: &Repository, prepared: &str) -> Result<()> {
        let (path, marker) = Self::paths(repo, prepared);
        if path_absent(&path)? && path_absent(&marker)? {
            Ok(())
        } else {
            Err(Error::Conflict(
                "original Git private indexes require reconciliation",
            ))
        }
    }

    fn parent(repo: &Repository) -> Result<&aw_platform::DirectoryIdentity> {
        repo.validate_directories().map_err(git_error)?;
        Ok(&repo
            .identity
            .as_ref()
            .ok_or(Error::Storage("Git directory identity unavailable"))?
            .git_dir)
    }

    pub(super) fn create(repo: &'a Repository, prepared: &'a str) -> Result<Self> {
        Self::require_absent(repo, prepared)?;
        let parent = Self::parent(repo)?;
        let (path, marker) = Self::paths(repo, prepared);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().mode(0o700).create(&path)?;
        }
        #[cfg(not(unix))]
        fs::create_dir(&path)?;
        let identity = aw_platform::DirectoryIdentity::open(&path)?;
        if aw_platform::secure_private_files_supported() {
            use std::io::Write;
            aw_platform::validate_private_dir(&path)?;
            let owner = IndexOwner {
                prepared: prepared.into(),
                parent: parent.identity()?,
                directory: identity.identity()?,
            };
            // Create only; publish and sync physical identity before the
            // first Git index write. A crash before this leaves Unknown.
            let mut file = aw_platform::open_private_new(&marker)?;
            file.write_all(owner.encode().as_bytes())?;
            file.sync_all()?;
            aw_platform::sync_parent(&marker)?;
        }
        Ok(Self {
            repo,
            prepared,
            path,
            identity,
        })
    }

    pub(super) fn index(&self, pass: usize) -> PathBuf {
        self.path.join(format!("index-{pass}"))
    }

    /// No recursive delete or traversal into unknown entries. Check the
    /// complete small namespace before removing any of its known files.
    fn remove_indexes(path: &Path, identity: &aw_platform::DirectoryIdentity) -> Result<()> {
        if !identity.is_current(path)? {
            return Err(Error::Conflict("Git private index directory changed"));
        }
        #[cfg(unix)]
        let uid = {
            use std::os::unix::fs::MetadataExt;
            fs::metadata(path)?.uid()
        };
        let mut entries = Vec::with_capacity(4);
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let name = entry.file_name();
            if !["index-1", "index-2", "index-1.lock", "index-2.lock"]
                .iter()
                .any(|expected| name == *expected)
                || !entry.file_type()?.is_file()
                || aw_platform::path_is_link_like(&entry.path())?
            {
                return Err(Error::Conflict("unexpected Git private index entry"));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                let meta = entry.metadata()?;
                if meta.nlink() != 1 || meta.uid() != uid {
                    return Err(Error::Conflict(
                        "Git private index is not exclusively owned",
                    ));
                }
            }
            entries.push(entry.path());
        }
        for entry in entries {
            fs::remove_file(entry)?;
        }
        fs::remove_dir(path)?;
        Ok(())
    }

    /// Exact cleanup for a durable Prepared operation. Missing markers,
    /// mismatched physical identity and unexpected content stay Unknown.
    /// A sibling marker survives removal of its directory, so a crash
    /// between the two removals is recoverable without inventing identity.
    pub(super) fn reconcile(repo: &Repository, prepared: &str) -> Result<()> {
        let parent = Self::parent(repo)?;
        let (path, marker) = Self::paths(repo, prepared);
        if path_absent(&marker)? {
            return Self::require_absent(repo, prepared);
        }
        let owner = IndexOwner::read(&marker)?;
        if owner.prepared != prepared || owner.parent != parent.identity()? {
            return Err(Error::Conflict("Git private index ownership changed"));
        }
        if !path_absent(&path)? {
            aw_platform::validate_private_dir(&path)?;
            let identity = aw_platform::DirectoryIdentity::open(&path)?;
            if owner.directory != identity.identity()? {
                return Err(Error::Conflict(
                    "Git private index directory identity changed",
                ));
            }
            Self::remove_indexes(&path, &identity)?;
        }
        // Persist directory removal before retiring its only durable pin.
        aw_platform::sync_parent(&path)?;
        repo.validate_directories().map_err(git_error)?;
        if !path_absent(&path)? || IndexOwner::read(&marker)? != owner {
            return Err(Error::Conflict(
                "Git private index cleanup boundary changed",
            ));
        }
        fs::remove_file(&marker)?;
        aw_platform::sync_parent(&marker)?;
        Self::require_absent(repo, prepared)
    }

    /// Success requires known cleanup. Errors leave artifacts for explicit
    /// recovery; Drop cannot infer that a failed Git subprocess is quiescent.
    pub(super) fn finish(self) -> Result<()> {
        Self::parent(self.repo)?;
        if !self.identity.is_current(&self.path)? {
            return Err(Error::Conflict("Git private index directory changed"));
        }
        if aw_platform::secure_private_files_supported() {
            Self::reconcile(self.repo, self.prepared)
        } else {
            // No restart-time deletion authority on platforms without
            // verified private custody. The live pin suffices for success.
            Self::remove_indexes(&self.path, &self.identity)?;
            Self::require_absent(self.repo, self.prepared)
        }
    }
}
