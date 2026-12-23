//! Commit-only human reads. References select a tip once; all content reads
//! use exact object IDs reached through that tree, never the worktree or index.
use super::*;

const MAX_TEXT: usize = 1024 * 1024;
const MAX_ENTRIES: usize = 1024;
const HISTORY_PAGE: usize = 40;
const FILE_SEARCH_PAGE: usize = 40;
pub const OVERVIEW_PAGE: usize = 100;
const RAW: &str = "--no-replace-objects";

#[derive(Clone, Debug)]
pub struct Snapshot {
    repo: Repository,
    reference: Option<String>,
    tip: String,
    commit: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum EntryKind {
    Directory,
    File,
    Symlink,
    Submodule,
}

#[derive(Debug)]
pub struct TreeEntry {
    pub path: RepoPath,
    pub kind: EntryKind,
    object: String,
    executable: bool,
}

#[derive(Debug)]
pub struct Directory {
    pub entries: Vec<TreeEntry>,
    pub incomplete: bool,
}

#[derive(Debug)]
pub struct FileMatches {
    pub paths: Vec<RepoPath>,
    pub more: bool,
    pub incomplete: bool,
}

#[derive(Debug)]
pub struct HistoryPage<T> {
    pub entries: Vec<T>,
    pub more: bool,
}

pub type FileHistory = HistoryPage<FileChange>;

enum Log<'a> {
    File(&'a RepoPath),
    Messages(&'a str),
    IdsOnly(&'a str, &'a [String]),
}

fn history_offset(page: u32) -> Result<u32> {
    page.checked_mul(HISTORY_PAGE as u32)
        .filter(|n| *n <= i32::MAX as u32)
        .ok_or(Error::Limit("history page"))
}

#[derive(Debug)]
pub struct CommitSummary {
    pub commit: String,
    pub subject: String,
    pub date: String,
}

#[derive(Debug)]
pub struct FileChange {
    pub commit: String,
    pub subject: String,
    pub date: String,
    pub status: char,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct CommitIdentity {
    pub name: String,
    pub email: String,
    pub timestamp: i64,
    pub offset: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct CommitDetails {
    pub author: Option<CommitIdentity>,
    pub committer: Option<CommitIdentity>,
    pub message: Option<String>,
}

struct Comparison {
    id: String,
    parent: Option<String>,
    merge: bool,
    raw: Vec<u8>,
}

#[derive(Debug)]
pub struct CommitOverview {
    pub details: CommitDetails,
    pub parent: Option<String>,
    pub merge: bool,
    pub total: usize,
    pub entries: Vec<ChangedPath>,
}

#[derive(Debug)]
pub struct ChangedPath {
    pub path: RepoPath,
    pub status: char,
    pub regular: bool,
}

#[derive(Debug)]
pub struct FileDiff {
    pub parent: Option<String>,
    pub merge: bool,
    pub before: Option<FileVersion>,
    pub after: Option<FileVersion>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct FileVersion {
    pub text: String,
    pub executable: bool,
}

// Git records "name <email> seconds ±HHMM". Keep both the instant and
// the original offset, without consulting a working-tree mailmap.
fn commit_identity(line: &[u8]) -> Option<CommitIdentity> {
    if line.len() > 1024 {
        return None;
    }
    let mut fields = line.rsplitn(3, |&b| b == b' ');
    let offset = std::str::from_utf8(fields.next()?).ok()?;
    let timestamp = std::str::from_utf8(fields.next()?).ok()?.parse().ok()?;
    let person = fields.next()?.strip_suffix(b">")?;
    let split = person.iter().rposition(|&b| b == b'<')?;
    if offset.len() != 5
        || !offset.starts_with(['+', '-'])
        || !offset.as_bytes()[1..].iter().all(u8::is_ascii_digit)
        || &offset[1..3] > "23"
        || &offset[3..] > "59"
        // Four-digit display years even at the extremes of the UTC offset.
        || !(-62_135_510_400..=253_402_214_399).contains(&timestamp)
    {
        return None;
    }
    let name = escape_bytes(person[..split].trim_ascii_end());
    let email = escape_bytes(&person[split + 1..]);
    (name.len() <= 1024 && email.len() <= 1024).then(|| CommitIdentity {
        name,
        email,
        timestamp,
        offset: offset.to_owned(),
    })
}

fn commit_details(raw: &[u8]) -> CommitDetails {
    let end = raw.windows(2).position(|pair| pair == b"\n\n");
    let headers = raw[..end.unwrap_or(raw.len())].split(|&b| b == b'\n');
    let identity = |prefix: &[u8]| {
        headers
            .clone()
            .find_map(|line| line.strip_prefix(prefix))
            .and_then(commit_identity)
    };
    // Leave room for JSON escaping and a full page of paths. Never pass
    // off a clipped or lossy message as the complete commit text.
    let message = end
        .map(|i| &raw[i + 2..])
        .filter(|bytes| bytes.len() <= 512 * 1024 && !bytes.contains(&0))
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .map(str::to_owned);
    CommitDetails {
        author: identity(b"author "),
        committer: identity(b"committer "),
        message,
    }
}

// Keep paths and object IDs borrowed while scanning a whole tree.
fn tree_record(record: &[u8]) -> Result<(EntryKind, bool, &str, &[u8])> {
    let tab = record
        .iter()
        .position(|&b| b == b'\t')
        .ok_or(Error::Invalid("tree entry"))?;
    let meta = std::str::from_utf8(&record[..tab]).map_err(|_| Error::Invalid("tree metadata"))?;
    let (mode, object) = meta.rsplit_once(' ').ok_or(Error::Invalid("tree object"))?;
    let kind = match mode {
        "040000 tree" => EntryKind::Directory,
        "100644 blob" | "100755 blob" => EntryKind::File,
        "120000 blob" => EntryKind::Symlink,
        "160000 commit" => EntryKind::Submodule,
        _ => return Err(Error::Unsupported("Git tree entry kind")),
    };
    if !valid_object_id(object) {
        return Err(Error::Invalid("tree object ID"));
    }
    Ok((kind, mode == "100755 blob", object, &record[tab + 1..]))
}

fn parse_entry(record: &[u8]) -> Result<TreeEntry> {
    let (kind, executable, object, name) = tree_record(record)?;
    Ok(TreeEntry {
        path: RepoPath::new(name.to_vec())?,
        kind,
        object: object.to_owned(),
        executable,
    })
}

fn log_fields(bytes: &[u8]) -> Result<impl Iterator<Item = &[u8]>> {
    Ok(bytes
        .strip_suffix(&[0])
        .ok_or(Error::Invalid("commit list"))?
        .split(|&b| b == 0))
}

fn commit_summary<'a>(
    id: &[u8],
    fields: &mut impl Iterator<Item = &'a [u8]>,
) -> Result<CommitSummary> {
    let id = std::str::from_utf8(id).map_err(|_| Error::Invalid("commit ID"))?;
    if !valid_object_id(id) {
        return Err(Error::Invalid("commit ID"));
    }
    let subject = fields.next().ok_or(Error::Invalid("commit subject"))?;
    let date = fields.next().ok_or(Error::Invalid("commit date"))?;
    if date.len() != 10 || !date.iter().all(|b| b.is_ascii_digit() || *b == b'-') {
        return Err(Error::Invalid("commit date"));
    }
    Ok(CommitSummary {
        commit: id.to_owned(),
        subject: escape_bytes(subject).chars().take(160).collect(),
        date: String::from_utf8_lossy(date).into_owned(),
    })
}

impl Repository {
    fn snapshot_tip(&self, reference: Option<&str>) -> Result<String> {
        if let Some(name) = reference {
            return self
                .branches()?
                .into_iter()
                .find(|branch| branch.reference == name)
                .map(|branch| branch.object)
                .ok_or(Error::Stale);
        }
        let bytes = self.run(
            &[RAW, "rev-parse", "--verify", "HEAD^{commit}"],
            None,
            false,
        )?;
        let head = std::str::from_utf8(&bytes)
            .map_err(|_| Error::Invalid("HEAD"))?
            .trim_end();
        if !valid_object_id(head) {
            return Err(Error::Invalid("HEAD object"));
        }
        Ok(head.to_owned())
    }

    /// None selects HEAD (including detached HEAD). A stale inventory cannot
    /// silently select a different commit under the same branch name.
    pub fn snapshot(&self, branch: Option<&Branch>) -> Result<Snapshot> {
        self.open_snapshot(
            branch.map(|b| b.reference.as_str()),
            branch.map(|b| b.object.as_str()),
        )
    }

    fn open_snapshot(&self, reference: Option<&str>, expected: Option<&str>) -> Result<Snapshot> {
        self.guard_local_content()?;
        let tip = self.snapshot_tip(reference)?;
        if expected.is_some_and(|id| id != tip) {
            return Err(Error::Stale);
        }
        if self.run(&[RAW, "cat-file", "-t", &tip], None, false)? != b"commit\n" {
            return Err(Error::Unsupported("not a commit"));
        }
        self.validate_binding()?;
        Ok(Snapshot {
            repo: self.clone(),
            reference: reference.map(str::to_owned),
            commit: tip.clone(),
            tip,
        })
    }
}

impl Snapshot {
    pub fn commit(&self) -> &str {
        &self.commit
    }
    pub fn tip(&self) -> &str {
        &self.tip
    }
    pub fn reference(&self) -> &str {
        self.reference.as_deref().unwrap_or("HEAD")
    }

    pub fn tip_moved(&self) -> Result<bool> {
        self.repo.validate_binding()?;
        Ok(self.repo.snapshot_tip(self.reference.as_deref())? != self.tip)
    }

    pub fn latest(&self) -> Result<Self> {
        self.repo.open_snapshot(self.reference.as_deref(), None)
    }

    /// Only a complete commit ID reachable from this observed tip. No refs,
    /// path expressions, abbreviated IDs or unrelated local objects.
    pub fn at_commit(&self, commit: &str) -> Result<Self> {
        let commit = self.ancestor(commit, &self.tip)?;
        self.repo.validate_binding()?;
        Ok(Self {
            commit,
            ..self.clone()
        })
    }

    fn ancestor(&self, commit: &str, tip: &str) -> Result<String> {
        if commit.len() != tip.len() || !valid_object_id(commit) {
            return Err(Error::Invalid("expected a full Git commit ID"));
        }
        let commit = commit.to_ascii_lowercase();
        self.repo.guard_local_content()?;
        if !self.contains_commit(&commit, tip)? {
            return Err(Error::Unsupported("commit not in snapshot history"));
        }
        Ok(commit)
    }

    fn contains_commit(&self, commit: &str, tip: &str) -> Result<bool> {
        if self
            .repo
            .run(&[RAW, "cat-file", "-t", commit], None, false)?
            != b"commit\n"
        {
            return Ok(false);
        }
        match self.repo.run(
            &[RAW, "merge-base", "--is-ancestor", commit, tip],
            None,
            false,
        ) {
            Ok(_) => Ok(true),
            Err(Error::Exit(1)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    fn matching_ids(&self, query: &str) -> Result<Vec<String>> {
        let mut ids = Vec::new();
        if !(7..=self.commit().len()).contains(&query.len())
            || !query.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Ok(ids);
        }
        // Enumerate objects, never resolve a user string as a revision or ref.
        let prefix = query.to_ascii_lowercase();
        let bytes = self.repo.run(
            &[RAW, "rev-parse", &format!("--disambiguate={prefix}")],
            None,
            false,
        )?;
        let candidates = std::str::from_utf8(&bytes).map_err(|_| Error::Invalid("commit list"))?;
        for (i, id) in candidates.lines().enumerate() {
            if i >= 8 {
                return Err(Error::Limit(
                    "too many matching objects; use a longer commit ID",
                ));
            }
            if id.len() != self.commit().len() || !valid_object_id(id) || !id.starts_with(&prefix) {
                return Err(Error::Invalid("commit ID"));
            }
            if self.contains_commit(id, self.commit())? {
                ids.push(id.to_owned());
            }
        }
        Ok(ids)
    }

    fn log(&self, filter: Log<'_>, skip: u32) -> Result<Vec<u8>> {
        let mut args = [
            RAW,
            "log",
            "--no-notes",
            "--no-decorate",
            "--no-show-signature",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "-z",
        ]
        .map(OsString::from)
        .to_vec();
        match filter {
            Log::File(path) => {
                self.lookup(path, EntryKind::File)?;
                args.extend(
                    [
                        "--root",
                        "--no-follow",
                        "--no-renames",
                        "--diff-merges=first-parent",
                        "--name-status",
                    ]
                    .map(OsString::from),
                );
            }
            Log::Messages(query) | Log::IdsOnly(query, _) => {
                args.push("--no-patch".into());
                if !query.is_empty() {
                    args.extend(["--fixed-strings", "--regexp-ignore-case"].map(OsString::from));
                    args.push(format!("--grep={query}").into());
                }
            }
        }
        args.push(format!("--skip={skip}").into());
        args.push(format!("--max-count={}", HISTORY_PAGE + 1).into());
        args.push("--format=tformat:%H%x00%s%x00%cs".into());
        if let Log::IdsOnly(_, ids) = filter {
            args.extend(["--no-walk", "--invert-grep"].map(OsString::from));
            args.extend(ids.iter().map(OsString::from));
        } else {
            args.push(self.commit().into());
        }
        args.push("--".into());
        if let Log::File(path) = filter {
            args.push(path.os()?);
        }
        let bytes = self.repo.run_os(&args, None, false)?;
        self.repo.validate_binding()?;
        Ok(bytes)
    }

    /// A short picker, not an authority source. An exact older commit can
    /// still be selected with at_commit.
    pub fn recent(&self) -> Result<Vec<(String, String)>> {
        Ok(self
            .branch_history(0)?
            .entries
            .into_iter()
            .map(|row| (row.commit, row.subject))
            .collect())
    }

    /// All reachable commits through this pin, including merges and empty commits.
    pub fn branch_history(&self, page: u32) -> Result<HistoryPage<CommitSummary>> {
        self.search_commits("", page)
    }

    /// Literal message search plus hexadecimal ID prefixes through this pin.
    /// An empty query selects the unfiltered log.
    pub fn search_commits(&self, query: &str, page: u32) -> Result<HistoryPage<CommitSummary>> {
        if query.len() > 256
            || query.chars().any(char::is_control)
            || (!query.is_empty() && query.trim().is_empty())
        {
            return Err(Error::Invalid("commit search query"));
        }
        let mut skip = history_offset(page)?;
        self.repo.guard_local_content()?;
        let mut entries = Vec::new();
        let ids = self.matching_ids(query)?;
        if !ids.is_empty() {
            // Prepend only IDs not already in the message log. This bounded
            // group fits on page zero; later pages offset the message walk.
            self.summaries(Log::IdsOnly(query, &ids), 0, &mut entries)?;
            if entries.len() > ids.len() {
                return Err(Error::Invalid("commit list"));
            }
            if skip != 0 {
                skip -= entries.len() as u32;
                entries.clear();
            }
        }
        self.summaries(Log::Messages(query), skip, &mut entries)?;
        let more = entries.len() > HISTORY_PAGE;
        entries.truncate(HISTORY_PAGE);
        Ok(HistoryPage { entries, more })
    }

    fn summaries(
        &self,
        filter: Log<'_>,
        skip: u32,
        entries: &mut Vec<CommitSummary>,
    ) -> Result<()> {
        let bytes = self.log(filter, skip)?;
        if !bytes.is_empty() {
            let mut fields = log_fields(&bytes)?;
            while let Some(id) = fields.next() {
                entries.push(commit_summary(id, &mut fields)?);
            }
        }
        Ok(())
    }

    /// Git's path history through this pin, not through the current branch.
    /// Pages count Git records before excluding historical directory children.
    pub fn file_history(&self, path: &RepoPath, page: u32) -> Result<FileHistory> {
        let skip = history_offset(page)?;
        self.repo.guard_local_content()?;
        let bytes = self.log(Log::File(path), skip)?;
        if bytes.is_empty() {
            return Ok(FileHistory {
                entries: vec![],
                more: false,
            });
        }
        let mut fields = log_fields(&bytes)?.peekable();
        let mut entries = Vec::new();
        for _ in 0..HISTORY_PAGE {
            let Some(id) = fields.next() else { break };
            let CommitSummary {
                commit,
                subject,
                date,
            } = commit_summary(id, &mut fields)?;
            // Even a literal Git pathspec recurses if the path used to
            // name a directory. Only keep the exact NUL-delimited name.
            let mut status = None;
            while let Some(raw) = fields.next_if(|s| s.len() <= 2) {
                let [kind @ (b'A' | b'M' | b'D' | b'T')] = raw.strip_prefix(b"\n").unwrap_or(raw)
                else {
                    return Err(Error::Invalid("file history status"));
                };
                let name = fields.next().ok_or(Error::Invalid("file history path"))?;
                if name == path.bytes() {
                    status = Some(char::from(*kind));
                }
            }
            if let Some(status) = status {
                entries.push(FileChange {
                    commit,
                    subject,
                    date,
                    status,
                });
            }
        }
        Ok(FileHistory {
            entries,
            more: fields.peek().is_some(),
        })
    }

    fn comparison(&self, commit: &str) -> Result<Comparison> {
        let commit = self.ancestor(commit, self.commit())?;
        // The raw header distinguishes a root from a shallow boundary. Never
        // expose a parent that the local history walk cannot actually reach.
        let raw = self
            .repo
            .run(&[RAW, "cat-file", "commit", &commit], None, false)?;
        let mut lines = raw.split(|&b| b == b'\n').skip(1);
        let header = lines.next().ok_or(Error::Invalid("commit header"))?;
        let parent = if let Some(id) = header.strip_prefix(b"parent ") {
            let id = std::str::from_utf8(id).map_err(|_| Error::Invalid("parent ID"))?;
            Some(self.ancestor(id, &commit)?)
        } else if header.starts_with(b"author ") {
            None
        } else {
            return Err(Error::Invalid("commit header"));
        };
        let merge = parent.is_some()
            && lines
                .next()
                .is_some_and(|line| line.starts_with(b"parent "));
        Ok(Comparison {
            id: commit,
            parent,
            merge,
            raw,
        })
    }

    /// Page the same first-parent delta used by file_diff.
    pub fn commit_overview(&self, commit: &str, page: u32) -> Result<CommitOverview> {
        let comparison = self.comparison(commit)?;
        let (total, entries) =
            self.changed_paths(comparison.parent.as_deref(), &comparison.id, page)?;
        Ok(CommitOverview {
            details: commit_details(&comparison.raw),
            parent: comparison.parent,
            merge: comparison.merge,
            total,
            entries,
        })
    }

    fn check_base(&self, base: &Snapshot) -> Result<()> {
        // Both pins must come from the same retained Repository (or a clone).
        let (Some(a), Some(b)) = (&self.repo.identity, &base.repo.identity) else {
            return Err(Error::Invalid("missing repository identity"));
        };
        if !Arc::ptr_eq(a, b) {
            return Err(Error::Unsupported(
                "snapshots belong to different checkouts",
            ));
        }
        if self.commit == base.commit {
            return Err(Error::Invalid("choose two different commits"));
        }
        self.repo.guard_local_content()
    }

    /// Direct base → self tree delta, including across branches. No merge base.
    pub fn changes_from(&self, base: &Snapshot, page: u32) -> Result<(usize, Vec<ChangedPath>)> {
        self.check_base(base)?;
        self.changed_paths(Some(base.commit()), self.commit(), page)
    }

    // Moves are a deletion and an addition, so each row names one literal path.
    fn changed_paths(
        &self,
        base: Option<&str>,
        commit: &str,
        page: u32,
    ) -> Result<(usize, Vec<ChangedPath>)> {
        let start = (page as usize)
            .checked_mul(OVERVIEW_PAGE)
            .ok_or(Error::Limit("overview page"))?;
        let mut args = vec![
            RAW,
            "diff-tree",
            "--no-commit-id",
            "--root",
            "-r",
            "-z",
            "--raw",
            "--no-abbrev",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--ignore-submodules=none",
        ];
        args.extend(base);
        args.extend([commit, "--"]);
        let bytes = self.repo.run(&args, None, false)?;
        self.repo.validate_binding()?;
        let mut entries = Vec::new();
        let mut total = 0;
        let mut fields = bytes.split(|&b| b == 0);
        while let Some(header) = fields.next().filter(|field| !field.is_empty()) {
            let name = fields.next().ok_or(Error::Invalid("changed path"))?;
            if total >= start && entries.len() < OVERVIEW_PAGE {
                // :old-mode new-mode old-id new-id status NUL name NUL
                let mut meta = header
                    .strip_prefix(b":")
                    .ok_or(Error::Invalid("raw change"))?
                    .split(|&b| b == b' ');
                let regular =
                    |mode: Option<&[u8]>| matches!(mode, Some(b"000000" | b"100644" | b"100755"));
                let old = meta.next();
                let new = meta.next();
                let Some([status @ (b'A' | b'M' | b'D' | b'T')]) = meta.nth(2) else {
                    return Err(Error::Invalid("change status"));
                };
                entries.push(ChangedPath {
                    path: RepoPath::new(name.to_vec())?,
                    status: char::from(*status),
                    regular: regular(old) && regular(new),
                });
            }
            total += 1;
        }
        Ok((total, entries))
    }

    /// Compare this exact path with its first parent, not the next path-log
    /// row (which may skip commits or belong to another side of a merge).
    pub fn file_diff(&self, path: &RepoPath, commit: &str) -> Result<FileDiff> {
        let Comparison {
            id, parent, merge, ..
        } = self.comparison(commit)?;
        let (before, after) = self.file_versions(parent.as_deref(), &id, path)?;
        Ok(FileDiff {
            parent,
            merge,
            before,
            after,
        })
    }

    /// Read the two versions in the same direction as changes_from.
    pub fn file_diff_from(
        &self,
        base: &Snapshot,
        path: &RepoPath,
    ) -> Result<(Option<FileVersion>, Option<FileVersion>)> {
        self.check_base(base)?;
        self.file_versions(Some(base.commit()), self.commit(), path)
    }

    fn file_versions(
        &self,
        base: Option<&str>,
        commit: &str,
        path: &RepoPath,
    ) -> Result<(Option<FileVersion>, Option<FileVersion>)> {
        let before = match base {
            Some(id) => self.file_version(id, path)?,
            None => None,
        };
        let after = self.file_version(commit, path)?;
        self.repo.validate_binding()?;
        if before == after {
            return Err(Error::Unsupported("no file change between these revisions"));
        }
        Ok((before, after))
    }

    fn file_version(&self, commit: &str, path: &RepoPath) -> Result<Option<FileVersion>> {
        let Some(entry) = self.entry_at(commit, path)? else {
            return Ok(None);
        };
        match entry.kind {
            EntryKind::File => Ok(Some(FileVersion {
                text: self.blob_text(&entry.object)?,
                executable: entry.executable,
            })),
            // A former directory contributes no file at this exact path.
            EntryKind::Directory => Ok(None),
            _ => Err(Error::Unsupported("cannot compare symlinks or submodules")),
        }
    }

    fn lookup(&self, path: &RepoPath, kind: EntryKind) -> Result<String> {
        let entry = self
            .entry_at(self.commit(), path)?
            .ok_or(Error::Unsupported("path is absent at this commit"))?;
        if entry.kind != kind {
            return Err(Error::Unsupported("not an exact regular file or directory"));
        }
        Ok(entry.object)
    }

    fn entry_at(&self, commit: &str, path: &RepoPath) -> Result<Option<TreeEntry>> {
        RepoPath::validate_bytes(path.bytes())?;
        let mut args = [RAW, "ls-tree", "-z", "--full-tree", commit, "--"]
            .map(OsString::from)
            .to_vec();
        args.push(path.os()?);
        let bytes = self.repo.run_os(&args, None, false)?;
        if bytes.is_empty() {
            return Ok(None);
        }
        let record = bytes
            .strip_suffix(&[0])
            .ok_or(Error::Invalid("unterminated tree entry"))?;
        let entry = parse_entry(record)?;
        if &entry.path != path {
            return Err(Error::Invalid("inexact tree entry"));
        }
        Ok(Some(entry))
    }

    /// Immediate children only. Returned names are relative to this directory.
    pub fn directory(&self, path: Option<&RepoPath>) -> Result<Directory> {
        self.repo.guard_local_content()?;
        let tree = path
            .map(|p| self.lookup(p, EntryKind::Directory))
            .transpose()?;
        let bytes = self.repo.run(
            &[
                RAW,
                "ls-tree",
                "-z",
                "--full-tree",
                tree.as_deref().unwrap_or(self.commit()),
                "--",
            ],
            None,
            false,
        )?;
        let mut entries = Vec::new();
        let mut incomplete = false;
        for record in bytes.split(|&b| b == 0).filter(|record| !record.is_empty()) {
            if entries.len() == MAX_ENTRIES {
                incomplete = true;
                break;
            }
            let entry = parse_entry(record)?;
            if entry.path.bytes().contains(&b'/') {
                return Err(Error::Invalid("nested tree entry"));
            }
            entries.push(entry);
        }
        self.repo.validate_binding()?;
        Ok(Directory {
            entries,
            incomplete,
        })
    }

    /// Literal UTF-8 path search over regular files, independent of the open directory.
    /// Use native -z records: a custom %(path) format can still quote names.
    pub fn search_files(&self, query: &str, page: u32) -> Result<FileMatches> {
        if query.trim().is_empty() || query.len() > 256 || query.chars().any(char::is_control) {
            return Err(Error::Invalid("file search query"));
        }
        let mut skip = (page as usize)
            .checked_mul(FILE_SEARCH_PAGE)
            .ok_or(Error::Limit("file search page"))?;
        self.repo.guard_local_content()?;
        let bytes = self.repo.run(
            &[
                RAW,
                "ls-tree",
                "-r",
                "-z",
                "--full-tree",
                self.commit(),
                "--",
            ],
            None,
            false,
        )?;
        self.repo.validate_binding()?;
        let needle = query.to_lowercase();
        let mut matches = FileMatches {
            paths: Vec::new(),
            more: false,
            incomplete: false,
        };
        for record in bytes.split(|&b| b == 0).filter(|row| !row.is_empty()) {
            let (EntryKind::File, _, _, name) = tree_record(record)? else {
                continue;
            };
            let Ok(path) = std::str::from_utf8(name) else {
                matches.incomplete = true;
                continue;
            };
            if !path.to_lowercase().contains(&needle) {
                continue;
            }
            if skip > 0 {
                skip -= 1;
            } else if matches.paths.len() == FILE_SEARCH_PAGE {
                matches.more = true;
                break;
            } else {
                matches.paths.push(RepoPath::new(name.to_vec())?);
            }
        }
        Ok(matches)
    }

    pub fn text(&self, path: &RepoPath) -> Result<String> {
        self.repo.guard_local_content()?;
        let object = self.lookup(path, EntryKind::File)?;
        let text = self.blob_text(&object)?;
        self.repo.validate_binding()?;
        Ok(text)
    }

    fn blob_text(&self, object: &str) -> Result<String> {
        let bytes = self
            .repo
            .run(&[RAW, "cat-file", "-s", object], None, false)?;
        let size: usize = std::str::from_utf8(&bytes)
            .ok()
            .and_then(|s| s.trim_end().parse().ok())
            .ok_or(Error::Invalid("blob length"))?;
        if size > MAX_TEXT {
            return Err(Error::Limit("committed file exceeds 1 MiB"));
        }
        let bytes = self
            .repo
            .run(&[RAW, "cat-file", "blob", object], None, false)?;
        if bytes.len() != size || bytes.contains(&0) {
            return Err(Error::Unsupported("binary or unavailable Git blob"));
        }
        String::from_utf8(bytes).map_err(|_| Error::Unsupported("committed file is not UTF-8"))
    }
}
