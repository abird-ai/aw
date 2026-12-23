//! Human-invoked Git services. No model calls, credentials, checkout, network
//! fetch, recursive watchers, or implicit index updates. Blocking API: use a worker.
//! View selection never supplies an agent's tool grant or provider account.
mod parse;
mod process;
mod review;
pub mod snapshot;
#[cfg(feature = "source-driver")]
pub mod source_driver;

pub use parse::{parse_branches, parse_status, parse_worktrees};
pub use review::{parse_diff_lines, LineKind, ReviewComment, ReviewLine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

pub type Result<T> = std::result::Result<T, Error>;
pub const MAX_WIRE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_PATCH_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_ROWS: usize = 4096;
const PRIVATE_INDEX_PREFIX: &str = "aw-capture-";
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Git I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid Git data: {0}")]
    Invalid(&'static str),
    #[error("Git limit: {0}")]
    Limit(&'static str),
    #[error("Git operation failed (exit {0}); inspect the repository with trusted Git if needed")]
    Exit(i32),
    #[error("Git command timed out; no automatic retry")]
    Timeout,
    #[error("review is stale; refresh and inspect the new diff before changing the index")]
    Stale,
    #[error("Git operation unavailable: {0}")]
    Unsupported(&'static str),
    #[error("Git mutation outcome is uncertain; inspect the repository before a new action")]
    MutationUnknown,
}

fn overlaps(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// A dangling link still occupies the path. An I/O failure is not absence.
fn path_absent(path: &Path) -> std::io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error),
    }
}

/// Exact Git path bytes, separate from an escaped human label. Never a pathspec.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RepoPath(Vec<u8>);
impl std::borrow::Borrow<[u8]> for RepoPath {
    fn borrow(&self) -> &[u8] {
        self.bytes()
    }
}
impl RepoPath {
    pub fn new(bytes: Vec<u8>) -> Result<Self> {
        Self::validate_bytes(&bytes)?;
        Ok(Self(bytes))
    }
    fn validate_bytes(bytes: &[u8]) -> Result<()> {
        if bytes.is_empty()
            || bytes.len() > 16 * 1024
            || bytes.contains(&0)
            || bytes.starts_with(b"/")
            || bytes
                .split(|b| *b == b'/')
                .any(|p| p.is_empty() || p == b"." || p == b".." || p.eq_ignore_ascii_case(b".git"))
        {
            return Err(Error::Invalid("unsafe repository-relative path"));
        }
        Ok(())
    }
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
    pub fn os(&self) -> Result<OsString> {
        aw_platform::os_string_from_bytes(self.0.clone()).map_err(Error::Io)
    }
    pub fn label(&self) -> String {
        match std::str::from_utf8(&self.0) {
            Ok(s) => s
                .chars()
                .map(|c| {
                    if c == '\\' {
                        "\\\\".into()
                    } else {
                        escape_bytes(c.to_string().as_bytes())
                    }
                })
                .collect(),
            Err(_) => escape_bytes(&self.0),
        }
    }
}
pub fn escape_bytes(bytes: &[u8]) -> String {
    let mut out = String::new();
    // Invalid UTF-8 stays distinguishable (not a replacement-character identity).
    match std::str::from_utf8(bytes) {
        Ok(s) => {
            for c in s.chars() {
                if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                {
                    out.extend(c.escape_default());
                } else {
                    out.push(c);
                }
            }
        }
        Err(_) => {
            for &b in bytes {
                if (b' '..=b'~').contains(&b) && b != b'\\' {
                    out.push(char::from(b));
                } else {
                    out.push_str(&format!("\\x{b:02x}"));
                }
            }
        }
    }
    out
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeGroup {
    Conflicts,
    Staged,
    Unstaged,
    Untracked,
}
impl ChangeGroup {
    pub fn label(self) -> &'static str {
        match self {
            Self::Conflicts => "Conflicts",
            Self::Staged => "Staged",
            Self::Unstaged => "Unstaged",
            Self::Untracked => "Untracked",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub group: ChangeGroup,
    pub path: RepoPath,
    pub old_path: Option<RepoPath>,
    pub code: char,
    pub submodule: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Status {
    pub branch: Option<String>,
    pub head: Option<String>,
    pub changes: Vec<Change>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worktree {
    pub path: PathBuf,
    pub head: Option<String>,
    pub branch: Option<String>,
    pub detached: bool,
    pub bare: bool,
    pub locked: bool,
    pub prunable: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Branch {
    pub reference: String,
    pub object: String,
    pub current: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndexAction {
    Stage,
    Unstage,
}
#[derive(Clone, Debug)]
pub struct Repository {
    git: PathBuf,
    root: PathBuf,
    common: PathBuf,
    git_dir: PathBuf,
    identity: Option<Arc<RepositoryIdentity>>,
    timeout: Duration,
}
#[derive(Debug)]
struct RepositoryIdentity {
    root: aw_platform::DirectoryIdentity,
    git_dir: aw_platform::DirectoryIdentity,
    common: aw_platform::DirectoryIdentity,
}
#[derive(Clone, Debug)]
pub struct Review {
    pub id: String,
    pub root: PathBuf,
    pub basis: String,
    pub path_label: String,
    pub lines: Vec<ReviewLine>,
    pub truncated_display: bool,
    pub binary: bool,
    pub change: Option<Change>,
    patch: Vec<u8>,
    head: Option<String>,
}
impl Review {
    pub fn patch(&self) -> &[u8] {
        &self.patch
    }
    pub fn can_apply(&self, action: IndexAction) -> bool {
        self.change.as_ref().is_some_and(|c| {
            !c.submodule
                && match action {
                    IndexAction::Stage => {
                        matches!(c.group, ChangeGroup::Unstaged | ChangeGroup::Untracked)
                    }
                    IndexAction::Unstage => c.group == ChangeGroup::Staged,
                }
        }) && !self.patch.is_empty()
    }
    pub fn comment(&self, row: usize, text: &str) -> Result<ReviewComment> {
        if text.trim().is_empty() || text.len() > 8192 {
            return Err(Error::Limit("comment must be 1–8192 bytes"));
        }
        let line = self.lines.get(row).ok_or(Error::Invalid("diff row"))?;
        Ok(ReviewComment {
            review_id: self.id.clone(),
            row,
            old_line: line.old,
            new_line: line.new,
            quote: line.text.chars().take(1024).collect(),
            text: text.to_owned(),
        })
    }
}
impl Repository {
    pub fn discover(git: impl AsRef<Path>, directory: impl AsRef<Path>) -> Result<Self> {
        if !git.as_ref().is_absolute() {
            return Err(Error::Invalid("absolute trusted Git executable required"));
        }
        let git = git.as_ref().canonicalize()?;
        if !git.is_file() || !git.is_absolute() {
            return Err(Error::Invalid("absolute trusted Git executable required"));
        }
        let mut repo = Self {
            git,
            root: directory.as_ref().canonicalize()?,
            common: PathBuf::new(),
            git_dir: PathBuf::new(),
            identity: None,
            timeout: Duration::from_secs(10),
        };
        let top = repo.run(
            &["rev-parse", "--path-format=absolute", "--show-toplevel"],
            None,
            false,
        )?;
        repo.root = output_path(&top)?.canonicalize()?;
        let common = repo.run(
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            None,
            false,
        )?;
        repo.common = output_path(&common)?.canonicalize()?;
        let git_dir = repo.run(&["rev-parse", "--absolute-git-dir"], None, false)?;
        repo.git_dir = output_path(&git_dir)?.canonicalize()?;
        repo.identity = Some(Arc::new(RepositoryIdentity {
            root: aw_platform::DirectoryIdentity::open(&repo.root)?,
            git_dir: aw_platform::DirectoryIdentity::open(&repo.git_dir)?,
            common: aw_platform::DirectoryIdentity::open(&repo.common)?,
        }));
        repo.validate_binding()?;
        Ok(repo)
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn common_dir(&self) -> &Path {
        &self.common
    }
    pub fn git_dir(&self) -> &Path {
        &self.git_dir
    }

    /// Physical identity of the retained checkout directory, not a grant.
    pub fn root_identity(&self) -> Result<(u64, u64)> {
        let identity = self
            .identity
            .as_ref()
            .ok_or(Error::Invalid("repository directory identity unavailable"))?;
        Ok(identity.root.identity()?)
    }

    pub fn git(&self) -> &Path {
        &self.git
    }
    /// Reject an observed checkout/admin-directory replacement or changed Git
    /// mapping. These retained identities are observations, not filesystem locks:
    /// non-cooperating external writers can still race a subsequent Git process.
    pub fn validate_binding(&self) -> Result<()> {
        self.validate_directories()?;
        for (args, expected) in [
            (
                &["rev-parse", "--path-format=absolute", "--show-toplevel"][..],
                &self.root,
            ),
            (&["rev-parse", "--absolute-git-dir"][..], &self.git_dir),
            (
                &["rev-parse", "--path-format=absolute", "--git-common-dir"][..],
                &self.common,
            ),
        ] {
            let actual = output_path(&self.run(args, None, false)?)?.canonicalize()?;
            if &actual != expected {
                return Err(Error::Invalid(
                    "repository mapping changed; reopen explicitly",
                ));
            }
        }
        self.validate_directories()
    }

    fn validate_directories(&self) -> Result<()> {
        if let Some(identity) = &self.identity {
            if !identity.root.is_current(&self.root)?
                || !identity.git_dir.is_current(&self.git_dir)?
                || !identity.common.is_current(&self.common)?
            {
                return Err(Error::Invalid(
                    "repository directory changed; reopen explicitly",
                ));
            }
        }
        Ok(())
    }
    pub fn status(&self) -> Result<Status> {
        self.guard_local_content()?;
        self.status_with_renames(true)
    }

    fn status_with_renames(&self, renames: bool) -> Result<Status> {
        let args = [
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--untracked-files=all",
            "--ignore-submodules=all",
            "--no-renames",
        ];
        let count = args.len() - usize::from(renames);
        parse_status(&self.run(&args[..count], None, false)?)
    }
    pub fn worktrees(&self) -> Result<Vec<Worktree>> {
        self.validate_binding()?;
        parse_worktrees(&self.run(&["worktree", "list", "--porcelain", "-z"], None, false)?)
    }

    // A registration can outlive its directory. Compare its recorded path
    // as well as any live alias. Only one exact occupant may be returned.
    fn isolated_worktree(&self, target: &Path) -> Result<Option<Worktree>> {
        if overlaps(target, &self.common) || overlaps(target, &self.git_dir) {
            return Err(Error::Unsupported("worktree overlaps Git administration"));
        }
        let admin = self.common.join("worktrees");
        match std::fs::symlink_metadata(&admin) {
            Ok(meta) if !meta.is_dir() || aw_platform::path_is_link_like(&admin)? => {
                return Err(Error::Unsupported(
                    "Git worktree administration is not a real directory",
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        let conflict = || Error::Unsupported("destination overlaps a registered Git worktree");
        let mut exact = None;
        for entry in self.worktrees()? {
            if entry.path == target && exact.is_none() {
                exact = Some(entry);
                continue;
            }
            if overlaps(target, &entry.path) {
                return Err(conflict());
            }
            match entry.path.canonicalize() {
                Ok(path) if overlaps(target, &path) => return Err(conflict()),
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(exact)
    }

    /// Resolve the exact committed HEAD that is safe to use as the base of a
    /// host-managed child worktree. Phase-42 callers deliberately refuse dirty
    /// parents rather than silently omitting staged/unstaged/untracked state.
    pub fn clean_head_for_managed_worktree(&self) -> Result<String> {
        self.guard_managed_checkout()?;
        let status = self.status()?;
        if !status.changes.is_empty() {
            return Err(Error::Unsupported(
                "managed child worktree requires a clean parent checkout",
            ));
        }
        status
            .head
            .filter(|head| valid_object_id(head))
            .ok_or(Error::Unsupported(
                "managed child worktree requires a committed HEAD",
            ))
    }

    /// Create exactly one detached worktree at an already-reviewed object ID.
    /// The target path is supplied by the trusted host, never by model input.
    /// Any failure after Git process entry is treated by the caller as an
    /// uncertain external effect; this function never retries.
    pub fn create_managed_worktree(&self, path: &Path, expected_head: &str) -> Result<Worktree> {
        if !path.is_absolute() || !valid_object_id(expected_head) || !path_absent(path)? {
            return Err(Error::Invalid("invalid managed worktree target or object"));
        }
        let parent = path
            .parent()
            .ok_or(Error::Invalid("managed worktree target has no parent"))?;
        if parent.canonicalize()? != parent || !parent.is_dir() {
            return Err(Error::Invalid(
                "managed worktree requires a canonical parent directory",
            ));
        }
        if self.isolated_worktree(path)?.is_some() {
            return Err(Error::Stale);
        }
        let current = self.clean_head_for_managed_worktree()?;
        if current != expected_head {
            return Err(Error::Stale);
        }
        let args = vec![
            OsString::from("worktree"),
            OsString::from("add"),
            OsString::from("--detach"),
            path.as_os_str().to_owned(),
            OsString::from(expected_head),
        ];
        if self.run_os(&args, None, false).is_err() {
            return Err(Error::MutationUnknown);
        }
        let created = path.canonicalize().map_err(|_| Error::MutationUnknown)?;
        if created != path {
            return Err(Error::MutationUnknown);
        }
        let child = Self::discover(&self.git, &created).map_err(|_| Error::MutationUnknown)?;
        if child.common != self.common {
            return Err(Error::MutationUnknown);
        }
        let child_status = child.status().map_err(|_| Error::MutationUnknown)?;
        if child_status.head.as_deref() != Some(expected_head) || !child_status.changes.is_empty() {
            return Err(Error::MutationUnknown);
        }
        self.isolated_worktree(&created)
            .map_err(|_| Error::MutationUnknown)?
            .filter(|worktree| {
                !worktree.bare
                    && !worktree.prunable
                    && worktree.detached
                    && worktree.head.as_deref() == Some(expected_head)
            })
            .ok_or(Error::MutationUnknown)
    }

    // Git removes the entire worktree admin directory. Even explicit
    // discard does not settle an index writer or another capture.
    fn guard_worktree_removal(&self) -> Result<()> {
        for (i, entry) in std::fs::read_dir(&self.git_dir)?.enumerate() {
            if i >= MAX_ROWS {
                return Err(Error::Limit("Git worktree administration entries"));
            }
            let name = entry?.file_name();
            let bytes = name.as_encoded_bytes();
            if bytes.eq_ignore_ascii_case(b"index.lock")
                || bytes
                    .get(..PRIVATE_INDEX_PREFIX.len())
                    .is_some_and(|prefix| {
                        prefix.eq_ignore_ascii_case(PRIVATE_INDEX_PREFIX.as_bytes())
                    })
            {
                return Err(Error::Unsupported(
                    "Git worktree has an index lock or private index artifacts",
                ));
            }
        }
        Ok(())
    }

    /// Explicit host cleanup at the original canonical checkout path.
    /// Without `discard`, dirty content is retained for human inspection.
    pub fn remove_managed_worktree(&self, path: &Path, discard: bool) -> Result<()> {
        if path.canonicalize()? != path {
            return Err(Error::Stale);
        }
        let entry = self.isolated_worktree(path)?.ok_or(Error::Stale)?;
        if entry.bare || entry.prunable || entry.locked {
            return Err(Error::Stale);
        }
        let child = self.open_registered_worktree(path)?;
        if child.root != path {
            return Err(Error::Stale);
        }
        let status = child.status()?;
        if !discard && !status.changes.is_empty() {
            return Err(Error::Stale);
        }
        child.guard_worktree_removal()?;
        let mut args = vec![OsString::from("worktree"), OsString::from("remove")];
        if discard {
            args.push(OsString::from("--force"));
        }
        args.push(path.as_os_str().to_owned());
        if self.run_os(&args, None, false).is_err() {
            return Err(Error::MutationUnknown);
        }
        // A failed inspection cannot cancel the caller's cleanup intent.
        // A stale registration may name a path that no longer resolves.
        if self
            .isolated_worktree(path)
            .map_err(|_| Error::MutationUnknown)?
            .is_some()
            || !path_absent(path).unwrap_or(false)
            || !path_absent(&child.git_dir).unwrap_or(false)
        {
            return Err(Error::MutationUnknown);
        }
        Ok(())
    }
    /// Select only an existing discovered checkout in the same repository.
    /// This changes no files, branch refs, model bindings, or process-global cwd.
    pub fn select_worktree(&self, path: &Path) -> Result<Self> {
        let target = path.canonicalize()?;
        let found = self.worktrees()?.into_iter().any(|w| {
            !w.bare && !w.prunable && w.path.canonicalize().ok().as_ref() == Some(&target)
        });
        if !found {
            return Err(Error::Invalid(
                "checkout was not discovered in this repository",
            ));
        }
        self.open_registered_worktree(&target)
    }

    fn open_registered_worktree(&self, target: &Path) -> Result<Self> {
        let next = Self::discover(&self.git, target)?;
        if next.common != self.common {
            return Err(Error::Invalid("repository changed during selection"));
        }
        Ok(next)
    }
    pub fn branches(&self) -> Result<Vec<Branch>> {
        self.validate_binding()?;
        parse_branches(&self.run(
            &[
                "for-each-ref",
                "--count=1025",
                "--format=%(refname)%00%(objectname)%00%(HEAD)%00",
                "refs/heads",
                "refs/remotes",
            ],
            None,
            false,
        )?)
    }
    /// Review a current exact status entry. External diff/textconv and clean
    /// filters cannot execute; unsupported filter/partial-clone repos fail closed.
    pub fn review(&self, change: &Change) -> Result<Review> {
        self.guard_local_content()?;
        let status = self.status()?;
        if !status.changes.contains(change) {
            return Err(Error::Stale);
        }
        self.review_change(change, status.head)
    }

    // Caller already checked repository content authority and current change.
    fn review_change(&self, change: &Change, head: Option<String>) -> Result<Review> {
        self.guard_attributes(&change.path, change.group == ChangeGroup::Untracked)?;
        if let Some(old) = &change.old_path {
            self.guard_attributes(old, false)?;
        }
        let mut args: Vec<OsString> = [
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--binary",
            "--full-index",
            "--no-color",
            "--no-renames",
            "--src-prefix=a/",
            "--dst-prefix=b/",
        ]
        .iter()
        .map(OsString::from)
        .collect();
        let basis = match change.group {
            ChangeGroup::Staged => {
                args.push("--cached".into());
                "HEAD → index"
            }
            ChangeGroup::Unstaged => "index → working tree",
            ChangeGroup::Conflicts => {
                args.push("--cc".into());
                "unmerged / combined working diff (read only)"
            }
            ChangeGroup::Untracked => {
                args.push("--no-index".into());
                "new untracked file → index (raw bytes)"
            }
        };
        args.push("--".into());
        if change.group == ChangeGroup::Untracked {
            // Prevent no-index from traversing directories or following links.
            self.guard_untracked(&change.path)?;
            args.push(aw_platform::null_device().into());
        }
        args.push(change.path.os()?);
        if change.group != ChangeGroup::Untracked {
            if let Some(old) = &change.old_path {
                args.push(old.os()?);
            }
        }
        let patch = self.run_os(&args, None, change.group == ChangeGroup::Untracked)?;
        self.finish_review(
            basis,
            change.path.label(),
            Some(change.clone()),
            patch,
            head,
        )
    }
    /// Branch selection is a read-only comparison, never an implicit checkout.
    pub fn compare(&self, branch: &Branch) -> Result<Review> {
        self.guard_local_content()?;
        if !self.branches()?.contains(branch) {
            return Err(Error::Stale);
        }
        let status = self.status()?;
        let head = status
            .head
            .clone()
            .ok_or(Error::Unsupported("no commit yet for branch comparison"))?;
        let patch = self.run(
            &[
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--binary",
                "--full-index",
                "--no-color",
                &head,
                &branch.object,
                "--",
            ],
            None,
            false,
        )?;
        self.finish_review(
            &format!("{head} → {} (read only)", branch.object),
            branch.reference.clone(),
            None,
            patch,
            Some(head),
        )
    }
    fn finish_review(
        &self,
        basis: &str,
        path_label: String,
        change: Option<Change>,
        patch: Vec<u8>,
        head: Option<String>,
    ) -> Result<Review> {
        if patch.len() > MAX_PATCH_BYTES {
            return Err(Error::Limit("patch exceeds 2 MiB; use external review"));
        }
        let mut hash = Sha256::new();
        let root_bytes = aw_platform::os_str_bytes(self.root.as_os_str()).map_err(Error::Io)?;
        for part in [
            root_bytes.as_ref(),
            basis.as_bytes(),
            path_label.as_bytes(),
            head.as_deref().unwrap_or("").as_bytes(),
            &patch,
        ] {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        }
        let id = format!("{:x}", hash.finalize());
        let binary = std::str::from_utf8(&patch).is_err()
            || patch.windows(16).any(|w| w == b"GIT binary patch");
        let (lines, truncated_display) = parse_diff_lines(&patch, MAX_ROWS);
        Ok(Review {
            id,
            root: self.root.clone(),
            basis: basis.into(),
            path_label,
            lines,
            truncated_display,
            binary,
            change,
            patch,
            head,
        })
    }
    /// Whole-file snapshot staging/unstaging only. Check a freshly obtained
    /// review, then apply precisely those reviewed bytes to the index, never the
    /// worktree. External writers can race; Git's cached preimage check is final.
    pub fn apply_index(&self, review: &Review, action: IndexAction) -> Result<()> {
        self.validate_binding()?;
        if review.root != self.root || !review.can_apply(action) {
            return Err(Error::Unsupported("this review cannot be staged/unstaged"));
        }
        let change = review
            .change
            .as_ref()
            .ok_or(Error::Invalid("missing change"))?;
        let fresh = self.review(change)?;
        if fresh.id != review.id || fresh.head != review.head {
            return Err(Error::Stale);
        }
        let mut args = vec!["apply", "--cached", "--binary", "--whitespace=nowarn"];
        if action == IndexAction::Unstage {
            args.push("--reverse");
        }
        let mut check = args.clone();
        check.push("--check");
        check.push("-");
        self.run(&check, Some(&review.patch), false)?;
        args.push("-");
        self.validate_binding()?;
        match self.run(&args, Some(&review.patch), false) {
            Ok(_) => Ok(()),
            Err(Error::Exit(code)) => Err(Error::Exit(code)),
            Err(_) => Err(Error::MutationUnknown),
        }
    }
    fn guard_local_content(&self) -> Result<()> {
        self.validate_binding()?;
        // Git diff may invoke clean/process filters even with --no-textconv.
        // Refuse rather than changing the repository's conversion semantics.
        let filters = self.run(
            &[
                "config",
                "--null",
                "--get-regexp",
                "^filter\\..*\\.(clean|process)$",
            ],
            None,
            true,
        )?;
        if !filters.is_empty() {
            return Err(Error::Unsupported(
                "configured clean/process filters; use trusted external Git",
            ));
        }
        let partial = self.run(
            &[
                "config",
                "--null",
                "--get-regexp",
                "^(extensions\\.partialclone|remote\\..*\\.promisor)$",
            ],
            None,
            true,
        )?;
        if !partial.is_empty() {
            return Err(Error::Unsupported(
                "partial-clone/promisor repositories require explicit external handling",
            ));
        }
        Ok(())
    }
    fn guard_managed_checkout(&self) -> Result<()> {
        self.guard_local_content()?;
        let filters = self.run(
            &[
                "config",
                "--null",
                "--get-regexp",
                "^filter\\..*\\.(clean|smudge|process)$",
            ],
            None,
            true,
        )?;
        if !filters.is_empty() {
            return Err(Error::Unsupported(
                "managed worktrees refuse executable Git clean/smudge/process filters",
            ));
        }
        Ok(())
    }

    fn guard_attributes(&self, path: &RepoPath, untracked: bool) -> Result<()> {
        let mut args = vec![OsString::from("check-attr"), "-z".into(), "filter".into()];
        if untracked {
            args.extend(["text".into(), "eol".into(), "working-tree-encoding".into()]);
        }
        args.push("--".into());
        args.push(path.os()?);
        let result = self.run_os(&args, None, false)?;
        let fields = result.split(|b| *b == 0).collect::<Vec<_>>();
        if fields.is_empty()
            || (fields.len() - 1) % 3 != 0
            || !fields.last().is_some_and(|value| value.is_empty())
        {
            return Err(Error::Invalid("attribute reply"));
        }
        for triple in fields[..fields.len() - 1].as_chunks::<3>().0 {
            if ![b"unspecified".as_slice(), b"unset".as_slice()].contains(&triple[2]) {
                return Err(Error::Unsupported(
                    "active filter or untracked conversion attribute; use trusted external Git",
                ));
            }
        }
        if untracked {
            let crlf = self.run(&["config", "--get", "core.autocrlf"], None, true)?;
            if !crlf.is_empty() && crlf != b"false\n" {
                return Err(Error::Unsupported(
                    "untracked autocrlf conversion; use trusted external Git",
                ));
            }
        }
        Ok(())
    }
    fn guard_untracked(&self, path: &RepoPath) -> Result<()> {
        let mut current = self.root.clone();
        for part in path.bytes().split(|b| *b == b'/') {
            current.push(aw_platform::os_string_from_bytes(part.to_vec()).map_err(Error::Io)?);
            if aw_platform::path_is_link_like(&current).map_err(Error::Io)? {
                return Err(Error::Unsupported("untracked symlink/reparse preview"));
            }
        }
        let file = aw_platform::open_nofollow_read(&current).map_err(Error::Io)?;
        let meta = file.metadata()?;
        if !meta.is_file()
            || aw_platform::file_link_count(&file).map_err(Error::Io)? != 1
            || meta.len() > MAX_PATCH_BYTES as u64
        {
            return Err(Error::Unsupported("untracked file type, links or size"));
        }
        // Git subsequently reads the name. This is a trusted local repo workflow,
        // not confinement against racing same-user writers; cached apply stages
        // only the exact resulting reviewed snapshot.
        Ok(())
    }
    fn run(&self, args: &[&str], input: Option<&[u8]>, allow_one: bool) -> Result<Vec<u8>> {
        self.run_os(
            &args.iter().map(OsString::from).collect::<Vec<_>>(),
            input,
            allow_one,
        )
    }
    fn run_os(&self, args: &[OsString], input: Option<&[u8]>, allow_one: bool) -> Result<Vec<u8>> {
        self.validate_directories()?;
        process::run(
            &self.git,
            &self.root,
            args,
            input,
            self.timeout,
            allow_one,
            None,
        )
    }
}
fn valid_object_id(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn output_path(bytes: &[u8]) -> Result<PathBuf> {
    let path = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    if path.is_empty() || path.contains(&0) {
        return Err(Error::Invalid("Git path output"));
    }
    Ok(PathBuf::from(
        aw_platform::os_string_from_bytes(path.to_vec()).map_err(Error::Io)?,
    ))
}
