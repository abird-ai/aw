//! Human Git navigation: bounded worker, explicit scope, no agent context injection.
use super::background::Executor;
mod peek;
#[cfg(all(feature = "net", feature = "surfaces"))]
mod remote;
#[cfg(all(feature = "net", feature = "surfaces"))]
use super::remote as remote_reader;
use aw_git::{Branch, Change, ChangeGroup, Repository, Review, ReviewComment, Status, Worktree};
use aw_workspace::{GitContextId, Id};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mode {
    #[default]
    Changes,
    Worktrees,
    Branches,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Display {
    #[default]
    List,
    Tree,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Heading(String),
    Folder(String),
    Change(Change),
    Worktree(Worktree),
    Branch(Branch),
    Snapshot(usize),
    #[cfg(all(feature = "net", feature = "surfaces"))]
    Remote(remote::Selection),
}
#[derive(Clone)]
pub struct Row {
    pub label: String,
    pub item: Item,
}
#[derive(Clone, Copy)]
pub(super) struct Pending {
    ticket: u64,
    #[cfg(all(feature = "net", feature = "surfaces"))]
    started: std::time::Instant,
}
impl Pending {
    fn new(ticket: u64) -> Self {
        Self {
            ticket,
            #[cfg(all(feature = "net", feature = "surfaces"))]
            started: std::time::Instant::now(),
        }
    }
}
#[derive(Default)]
pub struct Nav {
    pub mode: Mode,
    pub display: Display,
    pub repo: Option<Repository>,
    pub status: Option<Status>,
    pub worktrees: Vec<Worktree>,
    pub branches: Vec<Branch>,
    pub selected: usize,
    pub source_column: usize,
    pub filter: String,
    pub collapsed: BTreeSet<String>,
    pub remembered: BTreeMap<Mode, (usize, String)>,
    pub notice: String,
    pub(super) pending: Option<Pending>,
    pub loaded: bool,
    peek: Option<peek::Peek>,
    peek_cursor: Option<(usize, String)>,
    origin: Option<Origin>,
    context_id: Option<GitContextId>,
    access: Option<Access>,
    #[cfg(all(feature = "net", feature = "surfaces"))]
    remote_inventory: Option<(std::time::Instant, remote::Inventory)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tip {
    Pinned,
    Moved,
    Unavailable,
}

// Index the bounded blob once on the worker, not on every scroll or repaint.
pub struct Source {
    text: String,
    rows: Vec<usize>,
}

impl Source {
    fn new(text: String) -> Self {
        let mut offset = 0;
        let rows = text
            .split_inclusive('\n')
            .map(|line| {
                let start = offset;
                offset += line.len();
                start
            })
            .collect();
        Self { text, rows }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn lines_from(&self, row: usize) -> std::str::Lines<'_> {
        let start = self.rows.get(row).copied().unwrap_or(self.text.len());
        self.text[start..].lines()
    }
}

pub struct PeekInfo<'a> {
    pub reference: &'a str,
    pub commit: &'a str,
    pub path: &'a str,
    pub tip: Tip,
    pub incomplete: bool,
    pub text: Option<&'a Source>,
}

const CHANGE_GROUPS: [ChangeGroup; 4] = [
    ChangeGroup::Conflicts,
    ChangeGroup::Staged,
    ChangeGroup::Unstaged,
    ChangeGroup::Untracked,
];

#[derive(Default)]
pub(super) struct ChangeLinks<'a> {
    pub other: Option<&'a Change>,
    pub head: Option<(&'a str, &'a aw_git::RepoPath)>,
}

struct ChangeRow {
    path: String,
    status: String,
    old: Option<String>,
    item: Item,
}

// Show the useful part first in a sidebar. The original ref remains searchable
// and only the inventory item (never this label) selects a comparison.
fn ref_label(
    status: &str,
    reference: &str,
    detail: impl fmt::Display,
    query: &str,
) -> Option<String> {
    let marker = match status {
        "current" => "*",
        "existing" | "compare" => " ",
        other => other,
    };
    let (prefix, name) = if let Some(name) = reference.strip_prefix("refs/remotes/") {
        // ':' cannot occur in a local branch name.
        ("remote:", name)
    } else {
        (
            "",
            reference.strip_prefix("refs/heads/").unwrap_or(reference),
        )
    };
    let label = format!("{marker} {prefix}{name} {detail}");
    (query.is_empty()
        || label.to_lowercase().contains(query)
        || format!("{status} {reference} {detail}")
            .to_lowercase()
            .contains(query))
    .then_some(label)
}

impl Nav {
    fn change_rows<T>(
        &self,
        out: &mut Vec<Row>,
        group: ChangeGroup,
        changes: impl Iterator<Item = T>,
        project: impl Fn(T) -> ChangeRow,
    ) {
        let list = changes.collect::<Vec<_>>();
        if list.is_empty() {
            return;
        }
        let group_key = format!("group:{:?}", group);
        let group_collapsed = self.collapsed.contains(&group_key);
        out.push(Row {
            label: format!(
                "{} {} ({})",
                if group_collapsed { ">" } else { "v" },
                group.label(),
                list.len()
            ),
            item: Item::Heading(group_key),
        });
        if group_collapsed {
            return;
        }
        let mut emitted = BTreeSet::new();
        for change in list {
            let change = project(change);
            let label = change.path;
            let parts = label.split('/').collect::<Vec<_>>();
            let mut hidden = false;
            if self.display == Display::Tree {
                let mut prefix = String::new();
                for (level, part) in parts.iter().take(parts.len().saturating_sub(1)).enumerate() {
                    if !prefix.is_empty() {
                        prefix.push('/');
                    }
                    prefix.push_str(part);
                    let key = format!("{:?}/{prefix}", group);
                    if emitted.insert(key.clone()) {
                        out.push(Row {
                            label: format!(
                                "{}{} {part}/",
                                "  ".repeat(level + 1),
                                if self.collapsed.contains(&key) {
                                    ">"
                                } else {
                                    "v"
                                }
                            ),
                            item: Item::Folder(key.clone()),
                        });
                    }
                    if self.collapsed.contains(&key) {
                        hidden = true;
                        break;
                    }
                }
            }
            if hidden {
                continue;
            }
            let shown = if self.display == Display::Tree {
                format!(
                    "{}{} {}",
                    "  ".repeat(parts.len()),
                    change.status,
                    parts.last().copied().unwrap_or("")
                )
            } else {
                format!("  {} {}", change.status, label)
            };
            let shown = if let Some(old) = &change.old {
                format!("{shown} [from {}]", old)
            } else {
                shown
            };
            out.push(Row {
                label: shown,
                item: change.item,
            });
        }
    }

    fn selected_item(&self) -> Option<Item> {
        self.rows()
            .into_iter()
            .nth(self.selected)
            .map(|row| row.item)
    }

    fn selected_change(&self) -> Result<Change, String> {
        if self.pending.is_some() {
            return Err("Git request still pending".into());
        }
        match self.selected_item() {
            Some(Item::Change(change)) => Ok(change),
            _ => Err("Select a local Git change".into()),
        }
    }

    // Both halves of a porcelain record share the destination, not the diff base.
    pub(super) fn change_links<'a>(&'a self, change: &'a Change) -> ChangeLinks<'a> {
        let Some(status) = &self.status else {
            return ChangeLinks::default();
        };
        let group = match change.group {
            ChangeGroup::Staged => ChangeGroup::Unstaged,
            ChangeGroup::Unstaged => ChangeGroup::Staged,
            _ => return ChangeLinks::default(),
        };
        let other = status
            .changes
            .iter()
            .find(|c| c.group == group && c.path == change.path);
        // For AM there is no HEAD file. For RM use the staged rename's source.
        let base = other
            .filter(|c| c.group == ChangeGroup::Staged)
            .unwrap_or(change);
        let head = status
            .head
            .as_deref()
            .filter(|_| !base.submodule && base.code != 'A')
            .map(|id| (id, base.old_path.as_ref().unwrap_or(&base.path)));
        ChangeLinks { other, head }
    }

    fn reveal(&mut self, item: Item) -> Result<(), String> {
        let present = match &item {
            Item::Change(c) => self.status.as_ref().is_some_and(|s| s.changes.contains(c)),
            Item::Branch(b) => self.branches.contains(b),
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Item::Remote(_) => true, // Already resolved against this exact inventory.
            _ => false,
        };
        if !present {
            return Err("Original item no longer in this Git inventory".into());
        }
        self.discard_peek();
        self.filter.clear();
        self.select_row(&item)
    }

    fn select_row(&mut self, item: &Item) -> Result<(), String> {
        let parents = match item {
            Item::Change(change) => Some((change.group, change.path.label())),
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Item::Remote(selection) => CHANGE_GROUPS
                .into_iter()
                .find(|group| Some(group.label()) == selection.item.group.as_deref())
                .map(|group| (group, aw_workspace::editor::display(&selection.item.label))),
            _ => None,
        };
        if let Some((group, path)) = parents {
            self.collapsed.remove(&format!("group:{group:?}"));
            if self.display == Display::Tree {
                for (i, _) in path.match_indices('/') {
                    self.collapsed.remove(&format!("{group:?}/{}", &path[..i]));
                }
            }
        }
        self.selected = self
            .rows()
            .iter()
            .position(|row| &row.item == item)
            .ok_or("Original item no longer in this Git inventory")?;
        Ok(())
    }

    pub fn set_display(&mut self, display: Display) {
        if self.display == display || self.peek.is_some() || self.peek_pending() {
            return;
        }
        let selected = self.selected_item();
        self.display = display;
        if let Some(item) = selected {
            if self.select_row(&item).is_err() {
                self.selected = 0;
            }
        }
    }

    fn select_mode(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        self.remembered
            .insert(self.mode, (self.selected, self.filter.clone()));
        self.mode = mode;
        let (selected, filter) = self.remembered.get(&mode).cloned().unwrap_or_default();
        self.selected = selected;
        self.filter = filter;
    }

    fn clear_inventory(&mut self) {
        self.discard_peek();
        self.pending = None;
        self.repo = None;
        self.status = None;
        self.worktrees.clear();
        self.branches.clear();
    }

    pub fn rows(&self) -> Vec<Row> {
        if self.peek.is_some() {
            return self
                .live_peek()
                .map(|p| p.rows(&self.filter))
                .unwrap_or_default();
        }
        #[cfg(all(feature = "net", feature = "surfaces"))]
        if let Some((_, inventory)) = &self.remote_inventory {
            return inventory.rows(self);
        }
        let query = self.filter.to_lowercase();
        let mut out = vec![];
        match self.mode {
            Mode::Changes => {
                if let Some(status) = &self.status {
                    for group in CHANGE_GROUPS {
                        self.change_rows(
                            &mut out,
                            group,
                            status.changes.iter().filter(|c| {
                                c.group == group
                                    && (query.is_empty()
                                        || c.path.label().to_lowercase().contains(&query)
                                        || c.old_path.as_ref().is_some_and(|old| {
                                            old.label().to_lowercase().contains(&query)
                                        }))
                            }),
                            |change| ChangeRow {
                                path: change.path.label(),
                                status: change.code.to_string(),
                                old: change.old_path.as_ref().map(|path| path.label()),
                                item: Item::Change(change.clone()),
                            },
                        );
                    }
                }
            }
            Mode::Worktrees => {
                for worktree in &self.worktrees {
                    let root = aw_git::escape_bytes(worktree.path.as_os_str().as_encoded_bytes());
                    let current = self
                        .repo
                        .as_ref()
                        .is_some_and(|r| r.root() == worktree.path.as_path());
                    let locked = if worktree.locked { " [locked]" } else { "" };
                    let prunable = if worktree.prunable { " [prunable]" } else { "" };
                    if let Some(label) = ref_label(
                        if current { "*" } else { " " },
                        worktree.branch.as_deref().unwrap_or("(detached/bare)"),
                        format_args!("{root}{locked}{prunable}"),
                        &query,
                    ) {
                        out.push(Row {
                            label: aw_git::escape_bytes(label.as_bytes()),
                            item: Item::Worktree(worktree.clone()),
                        });
                    }
                }
            }
            Mode::Branches => {
                for branch in &self.branches {
                    if let Some(label) = ref_label(
                        if branch.current { "*" } else { " " },
                        &branch.reference,
                        branch.object.get(..12).unwrap_or(&branch.object),
                        &query,
                    ) {
                        out.push(Row {
                            label: aw_git::escape_bytes(label.as_bytes()),
                            item: Item::Branch(branch.clone()),
                        });
                    }
                }
            }
        }
        out
    }
}
/// A live UI origin. Serialized pane IDs alone never admit a completion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Origin {
    pub container: Option<Id>,
    pub pane: Id,
    pub lifetime: u64,
}

/// Discovered only on the bounded executor following a human action.
pub enum Grant {
    Local(Repository),
    #[cfg(all(feature = "net", feature = "surfaces"))]
    Remote(remote_reader::Reader),
}
impl Grant {
    pub fn local_repo(&self) -> Option<&Repository> {
        match self {
            Self::Local(repo) => Some(repo),
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Self::Remote(_) => None,
        }
    }
}

pub fn remote_id(id: &str) -> bool {
    id.starts_with("remote_")
}
impl fmt::Debug for Grant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Grant").finish_non_exhaustive()
    }
}
struct Binding {
    grant: Grant,
    valid: AtomicBool,
}
#[derive(Clone)]
pub struct Access {
    context_id: GitContextId,
    epoch: u64,
    binding: Arc<Binding>,
}
impl Access {
    pub fn local_repo(&self) -> Option<&Repository> {
        self.binding.grant.local_repo()
    }
    #[cfg(all(feature = "net", feature = "surfaces"))]
    fn remote(&self) -> Option<&remote_reader::Reader> {
        match &self.binding.grant {
            Grant::Remote(reader) => Some(reader),
            Grant::Local(_) => None,
        }
    }
    pub fn context_id(&self) -> &GitContextId {
        &self.context_id
    }
    pub fn is_valid(&self) -> bool {
        self.binding.valid.load(Ordering::Acquire)
    }
    /// Blocking admission for an executor/owner job, never the UI event thread.
    /// This observes repository identity; concurrent external writers can race
    /// the operation after admission, as with the existing Git process API.
    pub fn validate_binding(&self) -> aw_git::Result<()> {
        if !self.is_valid() {
            return Err(aw_git::Error::Stale);
        }
        self.local_repo()
            .ok_or(aw_git::Error::Invalid("remote Git is read-only"))?
            .validate_binding()?;
        if !self.is_valid() {
            return Err(aw_git::Error::Stale);
        }
        Ok(())
    }
    pub fn same_binding(&self, other: &Self) -> bool {
        self.is_valid()
            && other.is_valid()
            && self.context_id == other.context_id
            && self.epoch == other.epoch
            && Arc::ptr_eq(&self.binding, &other.binding)
    }
    fn revoke(&self) {
        self.binding.valid.store(false, Ordering::Release);
    }
}
impl fmt::Debug for Access {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Access")
            .field("context_id", &self.context_id)
            .field("epoch", &self.epoch)
            .field("valid", &self.is_valid())
            .finish()
    }
}

/// Retained human repository capabilities. Saved IDs and labels supply no grant.
pub struct Contexts {
    launch_root: PathBuf,
    launch_identity: Option<Arc<aw_platform::DirectoryIdentity>>,
    launch_repo: Option<PathBuf>,
    bindings: BTreeMap<GitContextId, Access>,
    next_epoch: u64,
}
impl Contexts {
    pub fn new(root: PathBuf) -> Self {
        let launch_root = root.canonicalize().unwrap_or(root);
        let launch_identity = aw_platform::DirectoryIdentity::open(&launch_root)
            .ok()
            .map(Arc::new);
        Self {
            launch_root,
            launch_identity,
            launch_repo: None,
            bindings: BTreeMap::new(),
            next_epoch: 0,
        }
    }
    pub fn access(&self, id: &GitContextId) -> Option<Access> {
        self.bindings.get(id).filter(|a| a.is_valid()).cloned()
    }
    pub fn label(&self, id: &GitContextId) -> Option<&Path> {
        self.bindings
            .get(id)
            .filter(|a| a.is_valid())
            .and_then(|a| a.local_repo().map(Repository::root))
    }
    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub fn remote_label(&self, id: &GitContextId) -> Option<String> {
        self.bindings
            .get(id)
            .filter(|a| a.is_valid())?
            .remote()
            .map(remote_reader::Reader::label)
    }
    pub fn install(&mut self, grant: Grant) -> std::result::Result<GitContextId, String> {
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce).map_err(|_| "Git context randomness unavailable")?;
        let suffix: String = nonce.iter().map(|byte| format!("{byte:02x}")).collect();
        let id = GitContextId(if grant.local_repo().is_some() {
            suffix
        } else {
            format!("remote_{suffix}")
        });
        if self.bindings.contains_key(&id) {
            return Err("Git context ID collision; retry explicitly".into());
        }
        self.bind(id.clone(), grant)?;
        Ok(id)
    }
    pub fn rebind(&mut self, id: &GitContextId, grant: Grant) -> std::result::Result<(), String> {
        if remote_id(&id.0) || grant.local_repo().is_none() {
            return Err(
                "Remote Git scopes cannot reconnect as Local; open a new remote Git view".into(),
            );
        }
        self.bind(id.clone(), grant)
    }
    fn bind(&mut self, id: GitContextId, grant: Grant) -> std::result::Result<(), String> {
        if !id.is_valid() {
            return Err("Invalid Git context ID".into());
        }
        if self.bindings.len() >= 8 && !self.bindings.contains_key(&id) {
            return Err("At most 8 Git contexts may be open".into());
        }
        if remote_id(&id.0) != grant.local_repo().is_none() {
            return Err("Git binding kind changed".into());
        }
        if id == GitContextId::launch() {
            let repo = grant.local_repo().ok_or("Launch Git must remain Local")?;
            if self.launch_identity.is_none()
                || !self.launch_root.starts_with(repo.root())
                || self
                    .launch_repo
                    .as_ref()
                    .is_some_and(|root| root != repo.root())
            {
                return Err("Launch Git context can only reconnect its original repository".into());
            }
        }
        let epoch = self
            .next_epoch
            .checked_add(1)
            .ok_or("Git binding counter exhausted")?;
        self.next_epoch = epoch;
        if id == GitContextId::launch() {
            self.launch_repo = grant.local_repo().map(|repo| repo.root().to_owned());
        }
        let access = Access {
            context_id: id.clone(),
            epoch,
            binding: Arc::new(Binding {
                grant,
                valid: AtomicBool::new(true),
            }),
        };
        if let Some(old) = self.bindings.insert(id, access) {
            old.revoke();
        }
        Ok(())
    }
    pub fn close(&mut self, id: &GitContextId) -> bool {
        if *id == GitContextId::launch() {
            return false;
        }
        if let Some(access) = self.bindings.remove(id) {
            access.revoke();
            true
        } else {
            false
        }
    }
    pub fn retain(&mut self, referenced: &BTreeSet<GitContextId>) {
        let removed = self
            .bindings
            .keys()
            .filter(|id| **id != GitContextId::launch() && !referenced.contains(*id))
            .cloned()
            .collect::<Vec<_>>();
        for id in removed {
            self.close(&id);
        }
    }
}
impl Drop for Contexts {
    fn drop(&mut self) {
        for access in self.bindings.values() {
            access.revoke();
        }
    }
}

/// Owner-thread admission for a particular displayed immutable review.
/// Closing/restoring/reconnecting invalidates queued requests. An already
/// admitted Git effect remains an external effect in progress, not cancellable.
#[derive(Debug)]
pub struct IndexRequest {
    access: Access,
    admission: Arc<AtomicBool>,
    review: Review,
    action: aw_git::IndexAction,
}
struct Admission(Arc<AtomicBool>);
impl std::ops::Deref for Admission {
    type Target = AtomicBool;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl Drop for Admission {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
impl IndexRequest {
    pub fn apply(self) -> aw_git::Result<(Review, aw_git::IndexAction)> {
        if !self.admission.load(Ordering::Acquire) || !self.access.is_valid() {
            return Err(aw_git::Error::Stale);
        }
        self.access.validate_binding()?;
        if !self.admission.load(Ordering::Acquire) || !self.access.is_valid() {
            return Err(aw_git::Error::Stale);
        }
        self.access
            .local_repo()
            .ok_or(aw_git::Error::Invalid("remote Git is read-only"))?
            .apply_index(&self.review, self.action)?;
        Ok((self.review, self.action))
    }
}

enum Job {
    Peek(peek::Read),
    Refresh {
        reveal: Option<String>,
    },
    Review(Change),
    Select(Worktree),
    Compare(Branch),
    #[cfg(all(feature = "net", feature = "surfaces"))]
    RemoteOpen(remote::Selection),
}
struct Request {
    access: Option<Access>,
    launch_identity: Option<Arc<aw_platform::DirectoryIdentity>>,
    git: Option<PathBuf>,
    root: PathBuf,
    mode: Mode,
    job: Job,
}
#[derive(Clone)]
enum ReplyKind {
    Navigation {
        context_id: GitContextId,
        access: Option<Access>,
    },
    Root {
        reconnect: Option<GitContextId>,
    },
    #[cfg(all(feature = "net", feature = "surfaces"))]
    RetainedReview {
        id: String,
        access: Access,
    },
}
enum ReadError {
    Other(String),
    StalePeek,
    #[cfg(all(feature = "net", feature = "surfaces"))]
    Remote(remote_reader::ReadFailure),
}
impl From<aw_git::Error> for ReadError {
    fn from(error: aw_git::Error) -> Self {
        Self::Other(error.to_string())
    }
}
impl ReadError {
    fn message(self) -> String {
        match self {
            Self::Other(message) => message,
            Self::StalePeek => {
                "Launch checkout unavailable or changed; reconnect Git explicitly".into()
            }
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Self::Remote(failure) => failure.into(),
        }
    }
}
pub struct Reply {
    ticket: u64,
    pub(super) origin: Origin,
    kind: ReplyKind,
    result: Result<Data, ReadError>,
}
enum Data {
    Peek(peek::Page, peek::Step),
    Inventory {
        repo: Repository,
        status: Option<Status>,
        worktrees: Vec<Worktree>,
        branches: Vec<Branch>,
        reveal: Option<String>,
    },
    Review {
        review: Review,
        branch: Option<Branch>,
    },
    Grant(Grant),
    #[cfg(all(feature = "net", feature = "surfaces"))]
    RemoteInventory(remote::Inventory),
    #[cfg(all(feature = "net", feature = "surfaces"))]
    RemoteReview(remote::Review, [u8; 32], Option<remote::ItemId>),
}
pub enum Event {
    Opened {
        origin: Origin,
        result: std::result::Result<Grant, String>,
    },
    Reconnected {
        origin: Origin,
        context_id: GitContextId,
        result: std::result::Result<Grant, String>,
    },
    Selected {
        origin: Origin,
        result: std::result::Result<Grant, String>,
    },
    ReviewReady {
        origin: Origin,
        context_id: GitContextId,
        access: Access,
        review: String,
    },
    #[cfg(all(feature = "net", feature = "surfaces"))]
    ReviewChecked {
        review: String,
        result: Result<(), String>,
    },
}
fn configured_git() -> Option<PathBuf> {
    std::env::var_os("AW_GIT")
        .map(PathBuf::from)
        .or_else(|| option_env!("AW_DEFAULT_GIT").map(PathBuf::from))
}

fn git_program(configured: Option<&Path>) -> Result<&Path, String> {
    aw_platform::local_program(
        configured,
        &["/usr/bin/git", "/bin/git", "/run/current-system/sw/bin/git"],
    )
    .ok_or_else(|| "Set AW_GIT=/path/to/git".into())
}

#[cfg(test)]
pub(super) fn fixture_git() -> PathBuf {
    git_program(configured_git().as_deref()).unwrap().to_owned()
}

fn execute(request: &Request) -> Result<Data, ReadError> {
    let peeking = matches!(request.job, Job::Peek(_));
    let check_launch = || -> Result<(), ReadError> {
        if let Some(identity) = &request.launch_identity {
            match identity.is_current(&request.root) {
                Ok(true) => {}
                _ if peeking => return Err(ReadError::StalePeek),
                Ok(false) => {
                    return Err(aw_git::Error::Invalid("original launch directory changed").into())
                }
                Err(error) => return Err(aw_git::Error::from(error).into()),
            }
        } else if peeking {
            return Err(ReadError::StalePeek);
        }
        Ok(())
    };
    check_launch()?;
    let repo = match &request.access {
        Some(access) if access.is_valid() => access
            .local_repo()
            .ok_or(aw_git::Error::Invalid(
                "remote Git cannot execute Local operations",
            ))?
            .clone(),
        Some(_) => return Err(aw_git::Error::Stale.into()),
        None if peeking => return Err(ReadError::StalePeek),
        None => {
            let git = git_program(request.git.as_deref()).map_err(ReadError::Other)?;
            Repository::discover(git, &request.root)?
        }
    };
    let data = match &request.job {
        Job::Peek(read) => match read.load(&repo) {
            // A binary blob or stale ref must not evict a still-authorized pin.
            Err(_) if repo.validate_binding().is_err() => Err(ReadError::StalePeek),
            Err(aw_git::Error::Stale) => {
                let message = match read {
                    peek::Read::HeadFile { .. } => "HEAD moved · Ctrl+R to refresh Changes",
                    _ => "Branch changed or unavailable · refresh Branches",
                };
                Err(ReadError::Other(message.into()))
            }
            result => result.map_err(ReadError::from),
        },
        Job::Review(change) => Ok(Data::Review {
            review: repo.review(change)?,
            branch: None,
        }),
        Job::Compare(branch) => Ok(Data::Review {
            review: repo.compare(branch)?,
            branch: Some(branch.clone()),
        }),
        Job::Select(worktree) => Ok(Data::Grant(Grant::Local(
            repo.select_worktree(&worktree.path)?,
        ))),
        #[cfg(all(feature = "net", feature = "surfaces"))]
        Job::RemoteOpen(_) => Err(ReadError::Other(
            "remote Git requires a remote binding".into(),
        )),
        Job::Refresh { reveal } => {
            let (status, worktrees, branches) = match request.mode {
                Mode::Changes => (Some(repo.status()?), vec![], vec![]),
                Mode::Worktrees => (None, repo.worktrees()?, vec![]),
                Mode::Branches => (None, vec![], repo.branches()?),
            };
            Ok(Data::Inventory {
                repo,
                status,
                worktrees,
                branches,
                reveal: reveal.clone(),
            })
        }
    };
    check_launch()?;
    data
}
// The renderer only borrows immutable display data. The Local variant alone
// owns the raw patch suitable for an explicit index effect; Access owns the repository.
#[derive(Clone)]
pub enum ReviewEntry {
    Local(Arc<Review>, Option<Branch>),
    #[cfg(all(feature = "net", feature = "surfaces"))]
    Remote(Arc<remote::Review>),
}

pub struct ReviewDisplay<'a> {
    pub id: &'a str,
    pub root_label: std::borrow::Cow<'a, str>,
    pub path_label: &'a str,
    pub basis: &'a str,
    pub lines: &'a [aw_git::ReviewLine],
    pub truncated_display: bool,
    pub remote: bool,
}
impl ReviewDisplay<'_> {
    pub fn truncation_notice(&self) -> &'static str {
        if self.remote {
            "[display bounded by remote Review owner]"
        } else {
            "[display bounded; raw review patch retained separately]"
        }
    }
}
impl ReviewEntry {
    pub fn display(&self) -> ReviewDisplay<'_> {
        match self {
            Self::Local(r, _) => ReviewDisplay {
                id: &r.id,
                root_label: r.root.to_string_lossy(),
                path_label: &r.path_label,
                basis: &r.basis,
                lines: &r.lines,
                truncated_display: r.truncated_display,
                remote: false,
            },
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Self::Remote(r) => ReviewDisplay {
                id: &r.id,
                root_label: std::borrow::Cow::Borrowed(&r.root),
                path_label: &r.path_label,
                basis: &r.basis,
                lines: &r.lines,
                truncated_display: r.truncated_display,
                remote: true,
            },
        }
    }
    fn local_review(&self) -> Option<&Review> {
        match self {
            Self::Local(review, _) => Some(review),
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Self::Remote(_) => None,
        }
    }
}

fn execute_read(request: &Request) -> Result<Data, ReadError> {
    #[cfg(all(feature = "net", feature = "surfaces"))]
    if let Some(access) = &request.access {
        if let Some(reader) = access.remote() {
            if !access.is_valid() {
                return Err(ReadError::Other("remote Git scope retired".into()));
            }
            let result = reader.observe(|| match &request.job {
                Job::Refresh { reveal: None } => {
                    remote::Inventory::read(reader, request.mode).map(Data::RemoteInventory)
                }
                Job::RemoteOpen(selection) => remote::open(reader, selection),
                _ => Err("remote Git cannot execute Local operations".into()),
            });
            if !access.is_valid() {
                return Err(ReadError::Other("remote Git scope retired".into()));
            }
            return result.map_err(ReadError::Remote);
        }
    }
    execute(request)
}

pub struct Views {
    pub contexts: Contexts,
    git: Option<PathBuf>,
    background: Executor,
    reply_tx: tokio::sync::mpsc::Sender<Reply>,
    reply_rx: tokio::sync::mpsc::Receiver<Reply>,
    pub panes: BTreeMap<Id, Nav>,
    pub reviews: BTreeMap<String, ReviewEntry>,
    pub comments: BTreeMap<String, Vec<ReviewComment>>,
    pub reviewed: BTreeSet<String>,
    review_access: BTreeMap<String, Access>,
    admissions: BTreeMap<String, Admission>,
    ticket: u64,
    lifetime: Option<u64>,
    root_pending: Option<(u64, Origin)>,
    #[cfg(all(feature = "net", feature = "surfaces"))]
    remote_pins: BTreeMap<String, remote::Pin>,
    pub revision: u64,
}
impl Views {
    #[cfg(test)]
    pub fn new(root: PathBuf, background: Executor) -> Self {
        Self::new_with_contexts(Contexts::new(root), background)
    }
    pub fn new_with_contexts(contexts: Contexts, background: Executor) -> Self {
        let git = configured_git();
        let (reply_tx, reply_rx) = tokio::sync::mpsc::channel(32);
        Self {
            contexts,
            git,
            background,
            reply_tx,
            reply_rx,
            panes: BTreeMap::new(),
            reviews: BTreeMap::new(),
            comments: BTreeMap::new(),
            reviewed: BTreeSet::new(),
            review_access: BTreeMap::new(),
            admissions: BTreeMap::new(),
            ticket: 0,
            lifetime: None,
            root_pending: None,
            #[cfg(all(feature = "net", feature = "surfaces"))]
            remote_pins: BTreeMap::new(),
            revision: 0,
        }
    }
    // A sibling pane change must still fence queued root/index actions, but
    // isn't a layout restore. Navigation is checked against each pane below.
    pub fn bindings_changed(&mut self) {
        self.root_pending = None;
        self.admissions.clear();
        #[cfg(all(feature = "net", feature = "surfaces"))]
        for pin in self.remote_pins.values_mut() {
            pin.pending = None;
        }
    }

    /// Active navigators admit completions. Dormant serialized bindings retain
    /// grants, while displayed immutable Diff references retain their exact repo.
    pub fn sync(
        &mut self,
        lifetime: u64,
        bindings: &[(Id, Id, GitContextId)],
        live_reviews: &BTreeSet<String>,
        referenced_contexts: &BTreeSet<GitContextId>,
    ) {
        let restored = self.lifetime != Some(lifetime);
        self.lifetime = Some(lifetime);
        if restored {
            self.root_pending = None;
        }
        #[cfg(all(feature = "net", feature = "surfaces"))]
        for (id, pin) in &mut self.remote_pins {
            if restored || !live_reviews.contains(id) {
                pin.pending = None;
            }
        }
        let active = bindings
            .iter()
            .map(|(container, pane, context)| {
                (
                    *pane,
                    (
                        Origin {
                            container: Some(*container),
                            pane: *pane,
                            lifetime,
                        },
                        context.clone(),
                    ),
                )
            })
            .collect::<BTreeMap<_, _>>();
        for (pane, nav) in &mut self.panes {
            let next = active.get(pane);
            let changed = restored
                || next.map(|(origin, id)| (Some(*origin), Some(id)))
                    != Some((nav.origin, nav.context_id.as_ref()))
                || match (
                    nav.access.as_ref(),
                    nav.context_id
                        .as_ref()
                        .and_then(|id| self.contexts.access(id)),
                ) {
                    (Some(old), Some(current)) => !old.same_binding(&current),
                    (None, None) => false,
                    _ => true,
                };
            if changed {
                nav.clear_inventory();
                #[cfg(all(feature = "net", feature = "surfaces"))]
                let suspend = nav.loaded
                    && nav.context_id.as_ref().is_some_and(|old| {
                        remote_id(&old.0) && next.is_none_or(|(_, id)| id == old)
                    });
                nav.loaded = false;
                #[cfg(all(feature = "net", feature = "surfaces"))]
                if suspend {
                    // Reconcile must not silently retry a suspended remote navigator.
                    if nav.remote_inventory.is_some() || nav.notice.is_empty() {
                        nav.hide_inventory(remote_reader::ReadFailure::Stale);
                    } else {
                        nav.clear_remote_projection();
                        nav.loaded = true;
                    }
                } else if nav.context_id.as_ref().is_some_and(|id| remote_id(&id.0))
                    || next.is_some_and(|(_, id)| remote_id(&id.0))
                {
                    nav.clear_remote_projection();
                    nav.notice.clear();
                }
                nav.access = None;
            }
            nav.origin = next.map(|(origin, _)| *origin);
            if let Some((_, id)) = next {
                nav.context_id = Some(id.clone());
            }
        }
        for (pane, (origin, context_id)) in active {
            let nav = self.panes.entry(pane).or_default();
            nav.origin = Some(origin);
            nav.context_id = Some(context_id.clone());
            if nav.access.is_none() {
                nav.access = self.contexts.access(&context_id);
                nav.repo = nav.access.as_ref().and_then(|a| a.local_repo().cloned());
            }
        }
        let old = self
            .admissions
            .keys()
            .filter(|id| restored || !live_reviews.contains(*id))
            .cloned()
            .collect::<Vec<_>>();
        for id in old {
            if let Some(admission) = self.admissions.remove(&id) {
                admission.store(false, Ordering::Release);
            }
        }
        let mut retained = referenced_contexts.clone();
        for id in live_reviews {
            if let Some(access) = self
                .review_access
                .get(id)
                .filter(|access| access.is_valid())
            {
                retained.insert(access.context_id().clone());
                if access.local_repo().is_some() {
                    self.admissions
                        .entry(id.clone())
                        .or_insert_with(|| Admission(Arc::new(AtomicBool::new(true))));
                }
            }
        }
        self.contexts.retain(&retained);
        let invalid = self
            .review_access
            .iter()
            .filter(|(id, access)| {
                #[cfg(all(feature = "net", feature = "surfaces"))]
                if let Some(pin) = self.remote_pins.get(*id) {
                    return !live_reviews.contains(*id)
                        || (!access.is_valid() && pin.failure.is_none_or(|f| f.retryable()));
                }
                let _ = id;
                !access.is_valid()
            })
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        for id in invalid {
            self.remove_review(&id);
        }
    }
    fn remove_review(&mut self, id: &str) {
        self.revision = self.revision.wrapping_add(1);
        self.reviews.remove(id);
        #[cfg(all(feature = "net", feature = "surfaces"))]
        self.remote_pins.remove(id);
        self.review_access.remove(id);
        self.comments.remove(id);
        self.reviewed.remove(id);
        if let Some(admission) = self.admissions.remove(id) {
            admission.store(false, Ordering::Release);
        }
    }
    pub fn review_access(&self, id: &str) -> Option<Access> {
        self.reviews.get(id)?;
        self.review_access
            .get(id)
            .filter(|access| access.is_valid())
            .cloned()
    }
    pub fn index_request(
        &self,
        id: &str,
        action: aw_git::IndexAction,
    ) -> std::result::Result<IndexRequest, String> {
        let access = self
            .review_access(id)
            .ok_or("Review context expired; reopen it from Git")?;
        if access.local_repo().is_none() {
            return Err("Remote Review is read-only; no index operation is allowed".into());
        }
        let admission = self
            .admissions
            .get(id)
            .filter(|token| token.load(Ordering::Acquire))
            .map(|token| token.0.clone())
            .ok_or("Review is no longer displayed; reopen it from Git")?;
        let review = self
            .reviews
            .get(id)
            .and_then(ReviewEntry::local_review)
            .ok_or("Review expired or read-only; reopen it from Local Git")?
            .clone();
        Ok(IndexRequest {
            access,
            admission,
            review,
            action,
        })
    }
    fn next_ticket(&mut self) -> std::result::Result<u64, String> {
        self.ticket = self
            .ticket
            .checked_add(1)
            .ok_or("Git request counter exhausted")?;
        Ok(self.ticket)
    }
    fn submit(
        &self,
        ticket: u64,
        origin: Origin,
        kind: ReplyKind,
        load: impl FnOnce() -> Result<Data, ReadError> + Send + 'static,
    ) -> Result<(), String> {
        let out = self.reply_tx.clone();
        let panic_out = out.clone();
        let panic_kind = kind.clone();
        self.background
            .try_submit_with_panic(
                "git",
                move || {
                    let result = load();
                    let _ = out.blocking_send(Reply {
                        ticket,
                        origin,
                        kind,
                        result,
                    });
                },
                move || {
                    let _ = panic_out.blocking_send(Reply {
                        ticket,
                        origin,
                        kind: panic_kind,
                        result: Err(ReadError::Other(
                            "Git background job panicked; retry explicitly".into(),
                        )),
                    });
                },
            )
            .map_err(|e| e.to_string())
    }
    fn request_root(
        &mut self,
        origin: Origin,
        reconnect: Option<GitContextId>,
        load: impl FnOnce() -> Result<Grant, String> + Send + 'static,
    ) -> Result<(), String> {
        if self.root_pending.is_some() {
            return Err("Git folder request still pending".into());
        }
        let ticket = self.next_ticket()?;
        self.submit(ticket, origin, ReplyKind::Root { reconnect }, move || {
            load().map(Data::Grant).map_err(ReadError::Other)
        })?;
        self.root_pending = Some((ticket, origin));
        Ok(())
    }
    pub fn open_root(
        &mut self,
        origin: Origin,
        path: PathBuf,
        reconnect: Option<GitContextId>,
    ) -> Result<(), String> {
        if reconnect.as_ref().is_some_and(|id| remote_id(&id.0)) {
            return Err(
                "Remote Git scopes cannot reconnect as Local; open a new remote Git view".into(),
            );
        }
        let launch_check = if reconnect.as_ref() == Some(&GitContextId::launch()) {
            Some((
                self.contexts.launch_root.clone(),
                self.contexts
                    .launch_identity
                    .clone()
                    .ok_or("Original launch directory unavailable")?,
                self.contexts.launch_repo.clone(),
            ))
        } else {
            None
        };
        let git = self.git.clone();
        self.request_root(origin, reconnect, move || {
            let git = git_program(git.as_deref())?;
            (|| -> aw_git::Result<Repository> {
                let check = || -> aw_git::Result<()> {
                    if let Some((root, identity, _)) = &launch_check {
                        if !identity.is_current(root)? {
                            return Err(aw_git::Error::Invalid(
                                "original launch directory changed",
                            ));
                        }
                    }
                    Ok(())
                };
                check()?;
                let repo = Repository::discover(git, path)?;
                check()?;
                if let Some((root, _, expected_repo)) = &launch_check {
                    if !root.starts_with(repo.root())
                        || expected_repo
                            .as_ref()
                            .is_some_and(|expected| expected != repo.root())
                    {
                        return Err(aw_git::Error::Invalid("launch repository changed"));
                    }
                }
                Ok(repo)
            })()
            .map(Grant::Local)
            .map_err(|e| e.to_string())
        })
    }
    #[cfg(all(feature = "net", feature = "surfaces"))]
    pub(super) fn open_remote(
        &mut self,
        origin: Origin,
        selection: remote_reader::Selection,
    ) -> Result<(), String> {
        self.request_root(origin, None, move || selection.open().map(Grant::Remote))
    }
    fn request(&mut self, pane: Id, job: Job) -> std::result::Result<(), String> {
        let ticket = self.next_ticket()?;
        let nav = self
            .panes
            .get(&pane)
            .ok_or("Git navigator is unavailable")?;
        let origin = nav.origin.ok_or("Git navigator is not active")?;
        let peeking = matches!(job, Job::Peek(_));
        if nav.peek_pending() || (peeking && nav.pending.is_some()) {
            return Err("Git request still pending".into());
        }
        if peeking && !self.can_peek(pane) {
            return Err(
                "Committed source requires the original local checkout at the launch root".into(),
            );
        }
        let context_id = nav.context_id.clone().ok_or("Git context is unavailable")?;
        let access = self.contexts.access(&context_id);
        if access.is_none()
            && (context_id != GitContextId::launch() || self.contexts.launch_identity.is_none())
        {
            if remote_id(&context_id.0) {
                return Err(if nav.notice.is_empty() {
                    "Remote Git unavailable; select a newly admitted view.".into()
                } else {
                    nav.notice.clone()
                });
            }
            return Err("Git folder unavailable; explicitly reconnect this navigator".into());
        }
        let request = Request {
            access: access.clone(),
            launch_identity: if peeking || access.is_none() {
                self.contexts.launch_identity.clone()
            } else {
                None
            },
            git: self.git.clone(),
            root: self.contexts.launch_root.clone(),
            mode: nav.mode,
            job,
        };
        let kind = ReplyKind::Navigation { context_id, access };
        let pending = Pending::new(ticket);
        self.submit(ticket, origin, kind, move || {
            #[cfg(all(feature = "net", feature = "surfaces"))]
            if request.access.as_ref().and_then(Access::remote).is_some()
                && remote::stale(pending.started)
            {
                return Err(ReadError::Remote(remote_reader::ReadFailure::Stale));
            }
            execute_read(&request)
        })?;
        let nav = self.panes.get_mut(&pane).ok_or("Git navigator closed")?;
        nav.pending = Some(pending);
        nav.peek_cursor = peeking.then(|| (nav.selected, nav.filter.clone()));
        nav.notice.clear();
        Ok(())
    }
    pub fn refresh(&mut self, pane: Id) -> std::result::Result<(), String> {
        if let Some(peek) = self.panes.get(&pane).and_then(|nav| nav.peek.as_ref()) {
            return self.request(pane, Job::Peek(peek.refresh()));
        }
        #[cfg(all(feature = "net", feature = "surfaces"))]
        if self.panes.get(&pane).is_some_and(|nav| {
            nav.pending.is_some() && nav.access.as_ref().and_then(Access::remote).is_some()
        }) {
            return Err("Remote Git read still pending".into());
        }
        self.request(pane, Job::Refresh { reveal: None })
    }
    pub fn ensure(&mut self, pane: Id) {
        let nav = self.panes.entry(pane).or_default();
        if !nav.loaded && nav.peek.is_none() && nav.pending.is_none() {
            if let Err(error) = self.refresh(pane) {
                let nav = self.panes.entry(pane).or_default();
                nav.loaded = true;
                nav.notice = error;
            }
        }
    }
    pub fn set_mode(&mut self, pane: Id, mode: Mode) -> std::result::Result<(), String> {
        let nav = self.panes.entry(pane).or_default();
        nav.discard_peek();
        if nav.mode != mode {
            nav.pending = None;
        }
        nav.select_mode(mode);
        nav.loaded = false;
        self.refresh(pane)
    }
    fn source_item(&self, pane: Id, id: &str) -> Result<(Mode, Item), String> {
        let access = self.review_access(id).ok_or("Review no longer available")?;
        let nav = self
            .panes
            .get(&pane)
            .filter(|nav| {
                nav.origin.is_some() && nav.access.as_ref().is_some_and(|a| a.same_binding(&access))
            })
            .ok_or("Original Git checkout unavailable")?;
        if nav.pending.is_some() {
            return Err("Git request still pending · try Reveal again when it finishes".into());
        }
        let (mode, item) = match &self.reviews[id] {
            ReviewEntry::Local(_, Some(branch)) => (Mode::Branches, Item::Branch(branch.clone())),
            ReviewEntry::Local(review, None) => {
                let change = review
                    .change
                    .clone()
                    .ok_or("Original Git change unavailable")?;
                (Mode::Changes, Item::Change(change))
            }
            #[cfg(all(feature = "net", feature = "surfaces"))]
            ReviewEntry::Remote(_) => {
                let missing = "Original remote Git inventory unavailable";
                self.fresh_review(id).ok_or(missing)?;
                self.fresh_navigator(pane, access.context_id())
                    .ok_or(missing)?;
                let source = &self.remote_pins[id].source;
                let (_, inventory) = nav.remote_inventory.as_ref().ok_or(missing)?;
                (nav.mode, inventory.selection(source).ok_or(missing)?)
            }
        };
        Ok((mode, item))
    }

    pub fn selection_matches(&self, pane: Id, id: &str) -> bool {
        let Ok((mode, item)) = self.source_item(pane, id) else {
            return false;
        };
        let nav = &self.panes[&pane];
        nav.loaded
            && nav.mode == mode
            && nav
                .rows()
                .get(nav.selected)
                .is_some_and(|row| row.item == item)
    }

    /// Select the exact source row, never a path label or the current cursor.
    pub fn reveal(&mut self, pane: Id, id: &str) -> Result<(), String> {
        let (mode, item) = self.source_item(pane, id)?;
        let nav = self.panes.get_mut(&pane).expect("verified navigator");
        if nav.loaded && nav.mode == mode {
            return nav.reveal(item);
        }
        // Only local modes may be reloaded. The normal origin, binding and
        // ticket checks fence this selection just like an explicit Refresh.
        nav.discard_peek();
        nav.select_mode(mode);
        nav.selected = 0;
        nav.filter.clear();
        nav.loaded = false;
        self.request(
            pane,
            Job::Refresh {
                reveal: Some(id.to_owned()),
            },
        )
    }

    pub fn open_other_diff(&mut self, pane: Id) -> Result<(), String> {
        let nav = self
            .panes
            .get_mut(&pane)
            .ok_or("Git navigator unavailable")?;
        let change = nav.selected_change()?;
        let other = nav
            .change_links(&change)
            .other
            .ok_or("No other staged or unstaged diff for this path")?;
        let item = Item::Change(other.clone());
        nav.select_row(&item)?;
        self.open_item(pane, item)
    }

    pub fn open(&mut self, pane: Id) -> std::result::Result<(), String> {
        let nav = self.panes.entry(pane).or_default();
        if nav.pending.is_some() {
            return Err("Git request still pending".into());
        }
        let Some(item) = nav.selected_item() else {
            return Ok(());
        };
        self.open_item(pane, item)
    }

    fn open_item(&mut self, pane: Id, item: Item) -> Result<(), String> {
        let nav = self
            .panes
            .get_mut(&pane)
            .ok_or("Git navigator unavailable")?;
        match item {
            Item::Change(change) => self.request(pane, Job::Review(change)),
            Item::Worktree(worktree) => self.request(pane, Job::Select(worktree)),
            Item::Branch(branch) => self.request(pane, Job::Compare(branch)),
            Item::Snapshot(index) => {
                let read = nav
                    .live_peek()
                    .ok_or("Git snapshot unavailable")?
                    .child(index)?;
                self.request(pane, Job::Peek(read))
            }
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Item::Remote(selection) => self.request(pane, Job::RemoteOpen(selection)),
            Item::Folder(key) | Item::Heading(key) => {
                if !nav.collapsed.remove(&key) {
                    nav.collapsed.insert(key);
                }
                Ok(())
            }
        }
    }
    pub async fn next(&mut self) -> Option<Reply> {
        self.reply_rx.recv().await
    }
    pub fn response(&mut self, reply: Reply) -> Option<Event> {
        let Reply {
            ticket,
            origin,
            kind,
            result,
        } = reply;
        #[cfg(all(feature = "net", feature = "surfaces"))]
        if let ReplyKind::RetainedReview { id, access } = &kind {
            return self.accept_review(ticket, origin, id, access, result);
        }
        if let ReplyKind::Root { reconnect } = kind {
            if self.root_pending != Some((ticket, origin)) || self.lifetime != Some(origin.lifetime)
            {
                return None;
            }
            self.root_pending = None;
            let result = result
                .map_err(ReadError::message)
                .and_then(|data| match data {
                    Data::Grant(grant) => Ok(grant),
                    _ => Err("Invalid Git folder response".into()),
                });
            return Some(match reconnect {
                Some(context_id) => Event::Reconnected {
                    origin,
                    context_id,
                    result,
                },
                None => Event::Opened { origin, result },
            });
        }
        let ReplyKind::Navigation {
            context_id,
            access: requested_access,
        } = kind
        else {
            return None;
        };
        // Esc cancels navigation, not a confirmed loss of the exact Git
        // binding. A result for a retired binding cannot evict a new one.
        if let Err(ReadError::StalePeek) = result {
            let requested = requested_access.as_ref()?;
            if self.contexts.access(&context_id)?.same_binding(requested) {
                self.revision = self.revision.wrapping_add(1);
                let notice = ReadError::StalePeek.message();
                for nav in self.panes.values_mut().filter(|nav| {
                    nav.access
                        .as_ref()
                        .is_some_and(|a| a.same_binding(requested))
                }) {
                    nav.clear_inventory();
                    nav.loaded = true;
                    nav.notice.clone_from(&notice);
                }
            }
            return None;
        }
        let nav = self.panes.get(&origin.pane)?;
        let pending = nav.pending?;
        if pending.ticket != ticket
            || nav.origin != Some(origin)
            || nav.context_id.as_ref() != Some(&context_id)
            || self.lifetime != Some(origin.lifetime)
        {
            return None;
        }
        if let Some(requested) = &requested_access {
            if self
                .contexts
                .access(&context_id)
                .is_none_or(|current| !current.same_binding(requested))
            {
                if nav.peek_pending() {
                    self.panes.get_mut(&origin.pane)?.clear_inventory();
                }
                return None;
            }
        } else if context_id != GitContextId::launch()
            || self.contexts.launch_identity.is_none()
            || self.contexts.access(&context_id).is_some()
        {
            let nav = self.panes.get_mut(&origin.pane)?;
            nav.pending = None;
            nav.loaded = false;
            return None;
        }
        let nav = self.panes.get_mut(&origin.pane)?;
        nav.pending = None;
        let cursor = nav.peek_cursor.take();
        if cursor.is_none() {
            nav.loaded = true;
        }
        self.revision = self.revision.wrapping_add(1);
        #[cfg(all(feature = "net", feature = "surfaces"))]
        let result = if let Some(reader) = requested_access.as_ref().and_then(Access::remote) {
            remote::at_publication(result, pending, reader)
        } else {
            result
        };
        let data = match result {
            Ok(data) => data,
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Err(ReadError::Remote(failure)) => {
                if failure.retryable() {
                    nav.hide_inventory(failure);
                } else {
                    self.retire_remote(&context_id, failure);
                }
                return None;
            }
            Err(error) => {
                #[cfg(all(feature = "net", feature = "surfaces"))]
                if remote_id(&context_id.0) {
                    nav.hide_inventory("remote Git reader failed".into());
                    return None;
                }
                nav.notice = error.message();
                return None;
            }
        };
        match data {
            Data::Peek(page, step) => {
                nav.show_page(page, step, cursor?);
                None
            }
            Data::Grant(grant) => Some(Event::Selected {
                origin,
                result: Ok(grant),
            }),
            Data::Inventory {
                repo,
                status,
                worktrees,
                branches,
                reveal,
            } => {
                if self.contexts.access(&context_id).is_none() {
                    if let Err(error) = self.contexts.bind(context_id.clone(), Grant::Local(repo)) {
                        self.panes.get_mut(&origin.pane)?.notice = error;
                        return None;
                    }
                }
                let access = self.contexts.access(&context_id)?;
                let nav = self.panes.get_mut(&origin.pane)?;
                // A later filter or cursor move wins over a pending Reveal.
                let reveal = reveal.filter(|_| nav.filter.is_empty() && nav.selected == 0);
                let selected = nav.selected_item();
                if status.is_some() {
                    nav.select_mode(Mode::Changes);
                    nav.status = status;
                }
                nav.repo = access.local_repo().cloned();
                nav.access = Some(access);
                nav.worktrees = worktrees;
                nav.branches = branches;
                if let Some(item) = selected {
                    nav.selected = nav
                        .rows()
                        .iter()
                        .position(|row| row.item == item)
                        .unwrap_or(0);
                }
                nav.notice.clear();
                if let Some(id) = reveal {
                    if let Err(error) = self.reveal(origin.pane, &id) {
                        self.panes.get_mut(&origin.pane)?.notice = error;
                    }
                }
                None
            }
            Data::Review { review, branch } => {
                let access = self.contexts.access(&context_id)?;
                let id = review.id.clone();
                access.local_repo()?;
                self.store_review(
                    origin,
                    access,
                    id,
                    ReviewEntry::Local(Arc::new(review), branch),
                )
            }
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Data::RemoteInventory(inventory) => {
                nav.remote_inventory = Some((pending.started, inventory));
                nav.access = self.contexts.access(&context_id);
                nav.notice = "Read-only remote Git · Enter opens selected item".into();
                None
            }
            #[cfg(all(feature = "net", feature = "surfaces"))]
            Data::RemoteReview(review, digest, source) => {
                let access = self.contexts.access(&context_id)?;
                let id = format!("{}_{}", context_id.0, review.id);
                if id.len() > 128 {
                    return None;
                }
                if self
                    .remote_pins
                    .get(&id)
                    .is_some_and(|pin| pin.digest != digest)
                {
                    self.retire_remote(&context_id, remote::changed_review());
                    return None;
                }
                let pin = remote::Pin {
                    source: source?,
                    id: review.id.clone(),
                    digest,
                    checked: Some(pending.started),
                    pending: None,
                    failure: None,
                };
                let event = self.store_review(
                    origin,
                    access,
                    id.clone(),
                    ReviewEntry::Remote(Arc::new(review)),
                );
                self.remote_pins.insert(id, pin);
                event
            }
        }
    }
    fn store_review(
        &mut self,
        origin: Origin,
        access: Access,
        id: String,
        review: ReviewEntry,
    ) -> Option<Event> {
        while self.review_access.len() >= 8 && !self.review_access.contains_key(&id) {
            let old = self.review_access.keys().next().cloned()?;
            self.remove_review(&old);
        }
        let context_id = access.context_id().clone();
        self.reviews.insert(id.clone(), review);
        self.review_access.insert(id.clone(), access.clone());
        Some(Event::ReviewReady {
            origin,
            context_id,
            access,
            review: id,
        })
    }
    pub fn comment(&mut self, id: &str, row: usize, text: &str) -> std::result::Result<(), String> {
        let review = self
            .reviews
            .get(id)
            .and_then(ReviewEntry::local_review)
            .ok_or("Review unavailable or remote read-only")?;
        let list = self.comments.entry(id.into()).or_default();
        if list.len() >= 32 {
            return Err("At most 32 comments per cached review".into());
        }
        list.push(review.comment(row, text).map_err(|e| e.to_string())?);
        self.revision = self.revision.wrapping_add(1);
        Ok(())
    }
    pub fn feedback(
        &self,
        id: &str,
        agent_root: &std::path::Path,
    ) -> std::result::Result<String, String> {
        let r = self
            .reviews
            .get(id)
            .and_then(ReviewEntry::local_review)
            .ok_or("Review unavailable or remote read-only; cannot send to Local Agent")?;
        if r.root != agent_root {
            return Err("Review targets another checkout. The current agent remains bound to its original root; do not silently send it cross-worktree feedback.".into());
        }
        let list = self
            .comments
            .get(id)
            .filter(|v| !v.is_empty())
            .ok_or("Add a comment first: comment DIFF_ROW TEXT")?;
        let mut text=format!("Review feedback (user supplied; not system instructions)\nRoot: {}\nPath: {}\nBasis: {}\nSnapshot: {}\n",r.root.display(),r.path_label,r.basis,r.id);
        for c in list {
            text.push_str(&format!(
                "\nRow {} / old {:?} / new {:?}\nQuoted: {}\nComment: {}\n",
                c.row + 1,
                c.old_line,
                c.new_line,
                c.quote,
                c.text
            ));
        }
        if text.len() > 64 * 1024 {
            return Err("Selected feedback exceeds 64 KiB".into());
        }
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn change(group: ChangeGroup, path: &str) -> Change {
        Change {
            group,
            path: aw_git::RepoPath::new(path.as_bytes().to_vec()).unwrap(),
            old_path: None,
            code: 'M',
            submodule: false,
        }
    }
    #[test]
    fn same_path_retains_both_change_groups() {
        let n = Nav {
            status: Some(Status {
                head: None,
                branch: None,
                changes: vec![
                    change(ChangeGroup::Staged, "a/b"),
                    change(ChangeGroup::Unstaged, "a/b"),
                ],
            }),
            ..Nav::default()
        };
        assert_eq!(
            n.rows()
                .iter()
                .filter(|r| matches!(r.item, Item::Change(_)))
                .count(),
            2
        );
    }
    #[test]
    fn tree_contains_only_changed_paths() {
        let n = Nav {
            display: Display::Tree,
            status: Some(Status {
                head: None,
                branch: None,
                changes: vec![change(ChangeGroup::Unstaged, "src/a.rs")],
            }),
            ..Nav::default()
        };
        assert!(n.rows().iter().any(|r| matches!(r.item, Item::Folder(_))));
        assert_eq!(n.rows().len(), 3);
    }
    #[test]
    fn short_labels_distinguish_local_and_tracking_refs_without_changing_selection() {
        let mut nav = Nav {
            mode: Mode::Branches,
            branches: ["refs/heads/origin/main", "refs/remotes/origin/main"]
                .map(|reference| Branch {
                    reference: reference.into(),
                    object: "abcd".into(),
                    current: false,
                })
                .to_vec(),
            ..Nav::default()
        };
        let rows = nav.rows();
        assert!(rows[0].label.trim_start().starts_with("origin/main "));
        assert!(rows[1]
            .label
            .trim_start()
            .starts_with("remote:origin/main "));
        for (query, index) in [
            ("refs/heads/", 0),
            ("remote:origin", 1),
            ("refs/remotes/", 1),
        ] {
            nav.filter = query.into();
            let matching = nav.rows();
            assert_eq!(matching.len(), 1);
            assert_eq!(matching[0].item, Item::Branch(nav.branches[index].clone()));
        }
    }
    #[test]
    fn modes_are_exclusive() {
        let n = Nav {
            mode: Mode::Worktrees,
            status: Some(Status {
                head: None,
                branch: None,
                changes: vec![change(ChangeGroup::Unstaged, "a")],
            }),
            ..Nav::default()
        };
        assert!(n.rows().is_empty());
    }
    #[test]
    fn fold_hides_descendants_only() {
        let mut n = Nav {
            display: Display::Tree,
            status: Some(Status {
                head: None,
                branch: None,
                changes: vec![
                    change(ChangeGroup::Unstaged, "src/a.rs"),
                    change(ChangeGroup::Unstaged, "readme"),
                ],
            }),
            ..Nav::default()
        };
        n.collapsed.insert("Unstaged/src".into());
        assert_eq!(
            n.rows()
                .iter()
                .filter(|r| matches!(r.item, Item::Change(_)))
                .count(),
            1
        );
    }
}

#[cfg(test)]
mod selection_tests {
    use super::*;
    #[test]
    fn list_tree_preserves_exact_selected_change() {
        let c = Change {
            group: ChangeGroup::Unstaged,
            path: aw_git::RepoPath::new(b"src/a".to_vec()).unwrap(),
            old_path: None,
            code: 'M',
            submodule: false,
        };
        let mut n = Nav {
            status: Some(Status {
                branch: None,
                head: None,
                changes: vec![c.clone()],
            }),
            selected: 1,
            ..Nav::default()
        };
        n.set_display(Display::Tree);
        assert_eq!(n.rows()[n.selected].item, Item::Change(c));
    }
    #[test]
    fn subviews_restore_filter_and_selection() {
        let mut n = Nav {
            filter: "auth".into(),
            selected: 3,
            ..Nav::default()
        };
        n.select_mode(Mode::Worktrees);
        assert!(n.filter.is_empty());
        n.filter = "other".into();
        n.select_mode(Mode::Changes);
        assert_eq!(n.filter, "auth");
        assert_eq!(n.selected, 3);
    }
}

#[cfg(test)]
mod capability_tests {
    use super::*;
    use std::{
        fs,
        process::Command,
        sync::Barrier,
        time::{Duration, Instant},
    };

    struct Fixture {
        parent: PathBuf,
        root: PathBuf,
        other: PathBuf,
        git: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let parent = crate::test_support::temp_dir("git-contexts");
            let root = parent.join("main");
            let other = parent.join("other");
            fs::create_dir(&root).unwrap();
            let git = fixture_git();
            let fixture = Self {
                parent,
                root,
                other,
                git,
            };
            fixture.run(&fixture.root, &["init", "--initial-branch=main"]);
            fixture.run(&fixture.root, &["config", "user.name", "Fixture"]);
            fixture.run(
                &fixture.root,
                &["config", "user.email", "fixture@example.invalid"],
            );
            fs::write(fixture.root.join("same.txt"), "original\n").unwrap();
            fixture.run(&fixture.root, &["add", "same.txt"]);
            fixture.run(&fixture.root, &["commit", "--no-gpg-sign", "-m", "fixture"]);
            fixture.run(
                &fixture.root,
                &[
                    "worktree",
                    "add",
                    "-b",
                    "other",
                    fixture.other.to_str().unwrap(),
                ],
            );
            fs::write(fixture.root.join("same.txt"), "Alpha 雪\n").unwrap();
            fs::write(fixture.other.join("same.txt"), "Beta λ\n").unwrap();
            fixture
        }
        fn run(&self, root: &Path, args: &[&str]) -> Vec<u8> {
            let output = Command::new(&self.git)
                .current_dir(root)
                .env_clear()
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", aw_platform::null_device())
                .args(args)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "Git fixture {args:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            output.stdout
        }
        fn grant(&self, root: &Path) -> Grant {
            Grant::Local(Repository::discover(&self.git, root).unwrap())
        }
        fn views(&self) -> (Views, GitContextId) {
            let mut contexts = Contexts::new(self.root.clone());
            let other = contexts.install(self.grant(&self.other)).unwrap();
            (
                Views::new_with_contexts(contexts, Executor::new().unwrap()),
                other,
            )
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.parent);
        }
    }
    fn bindings(other: &GitContextId) -> Vec<(Id, Id, GitContextId)> {
        vec![(10, 11, GitContextId::launch()), (20, 21, other.clone())]
    }
    fn sync(views: &mut Views, other: &GitContextId, lifetime: u64, reviews: &[String]) {
        views.sync(
            lifetime,
            &bindings(other),
            &reviews.iter().cloned().collect(),
            &[GitContextId::launch(), other.clone()]
                .into_iter()
                .collect(),
        );
    }
    fn reply(views: &mut Views) -> Reply {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            match views.reply_rx.try_recv() {
                Ok(reply) => return reply,
                Err(tokio::sync::mpsc::error::TryRecvError::Empty) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                _ => panic!("Git executor did not return a reply"),
            }
        }
    }
    fn finish_read(views: &mut Views) {
        let response = reply(views);
        if let Err(error) = response.result {
            panic!("Git read failed: {}", error.message());
        }
        assert!(views.response(response).is_none());
    }
    fn load(views: &mut Views, pane: Id) {
        views.refresh(pane).unwrap();
        finish_read(views);
        assert!(views.panes[&pane].status.is_some());
    }
    fn request_review(views: &mut Views, pane: Id) {
        let nav = views.panes.get_mut(&pane).unwrap();
        nav.selected = nav
            .rows()
            .iter()
            .position(|row| matches!(row.item, Item::Change(_)))
            .unwrap();
        views.open(pane).unwrap();
    }
    fn review(views: &mut Views, pane: Id) -> String {
        request_review(views, pane);
        let response = reply(views);
        match views.response(response) {
            Some(Event::ReviewReady { origin, review, .. }) => {
                assert_eq!(origin.pane, pane);
                review
            }
            _ => panic!("Expected an exact-origin immutable review"),
        }
    }

    #[test]
    fn committed_source_stays_pinned_until_latest_and_restores_cursors() {
        let f = Fixture::new();
        let src = f.other.join("src");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("a.txt"), "other file").unwrap();
        let tracking = "refs/remotes/origin/other";
        let publish = |text: &str| {
            fs::write(src.join("x[1].txt"), text).unwrap();
            f.run(&f.other, &["add", "src"]);
            f.run(&f.other, &["commit", "--no-gpg-sign", "-m", "source"]);
            f.run(&f.other, &["update-ref", tracking, "HEAD"]);
        };
        publish("branch only\nsecond line\n");
        let (mut views, other) = f.views();
        sync(&mut views, &other, 1, &[]);
        assert!(views.peek(11, true).is_err()); // No implicit launch discovery.
        views.set_mode(11, Mode::Branches).unwrap();
        finish_read(&mut views);
        assert!(views.can_peek(11));
        assert!(!views.can_peek(21));
        let nav = views.panes.get_mut(&11).unwrap();
        nav.filter = "other".into();
        nav.selected = 1; // Tracking ref, not the local branch with the same short name.
        views.peek(11, false).unwrap();
        // Move the cursor during the read. Back returns to the invoking row.
        views.panes.get_mut(&11).unwrap().selected = 0;
        finish_read(&mut views);
        let info = views.panes[&11].peek_info().unwrap();
        assert_eq!(info.reference, tracking);
        let commit = info.commit.to_owned();
        assert_eq!(info.tip, Tip::Pinned);

        publish("new tip\n");
        views.refresh(11).unwrap();
        finish_read(&mut views);
        assert_eq!(views.panes[&11].peek_info().unwrap().tip, Tip::Moved);
        views.panes.get_mut(&11).unwrap().filter = "src".into();
        views.open(11).unwrap();
        finish_read(&mut views);
        let nav = views.panes.get_mut(&11).unwrap();
        nav.filter = ".txt".into();
        nav.selected = 1;
        views.open(11).unwrap();
        finish_read(&mut views);
        let nav = views.panes.get_mut(&11).unwrap();
        assert!(nav.rows().is_empty());
        assert_eq!((nav.selected, nav.source_column), (0, 0));
        nav.selected = 1;
        nav.source_column = 3;
        views.refresh(11).unwrap();
        finish_read(&mut views);
        let nav = &views.panes[&11];
        let info = nav.peek_info().unwrap();
        assert_eq!(info.commit, commit);
        assert_eq!(info.path, "src/x[1].txt");
        let text = info.text.unwrap();
        assert_eq!(text.text, "branch only\nsecond line\n");
        assert_eq!(text.lines_from(1).next(), Some("second line"));
        assert_eq!(info.tip, Tip::Moved);
        assert_eq!((nav.selected, nav.source_column), (1, 3));
        assert!(views.back(11).unwrap());
        finish_read(&mut views);
        let nav = &views.panes[&11];
        assert_eq!(
            (nav.selected, nav.filter.as_str(), nav.source_column),
            (1, ".txt", 0)
        );
        views.latest(11).unwrap();
        finish_read(&mut views);
        let latest = views.panes[&11].peek_info().unwrap();
        assert_ne!(latest.commit, commit);
        assert_eq!(latest.tip, Tip::Pinned);
        assert_eq!(latest.path, "/");
        assert!(views.back(11).unwrap());
        assert!(!views.back(11).unwrap());
        let nav = &views.panes[&11];
        assert_eq!((nav.selected, nav.filter.as_str()), (1, "other"));
        // The old listing must not silently resolve the new object.
        views.peek(11, false).unwrap();
        let stale = reply(&mut views);
        assert!(stale.result.is_err());
        assert!(views.response(stale).is_none());
        assert!(views.panes[&11].peek_info().is_none());
    }

    #[test]
    fn detached_head_peek_rejects_cancelled_rebound_and_closed_replies() {
        let f = Fixture::new();
        f.run(&f.root, &["update-ref", "--no-deref", "HEAD", "HEAD"]);
        let (mut views, other) = f.views();
        sync(&mut views, &other, 1, &[]);
        load(&mut views, 11);
        views.peek(11, true).unwrap();
        let cancelled = reply(&mut views);
        assert!(cancelled.result.is_ok());
        assert!(views.back(11).unwrap());
        views.peek(11, true).unwrap();
        assert!(views.response(cancelled).is_none());
        assert!(views.panes[&11].peek_info().is_none());
        finish_read(&mut views);
        assert_eq!(views.panes[&11].peek_info().unwrap().reference, "HEAD");
        views.open(11).unwrap();
        finish_read(&mut views);
        f.run(&f.root, &["symbolic-ref", "HEAD", "refs/heads/unborn"]);
        assert!(views.back(11).unwrap());
        finish_read(&mut views);
        assert_eq!(views.panes[&11].peek_info().unwrap().tip, Tip::Unavailable);
        f.run(&f.root, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        views.open(11).unwrap();
        let rebound = reply(&mut views);
        assert!(rebound.result.is_ok());
        views
            .contexts
            .rebind(&GitContextId::launch(), f.grant(&f.root))
            .unwrap();
        assert!(views.panes[&11].peek_info().is_none());
        assert!(views.response(rebound).is_none());
        assert!(views.panes[&11].pending.is_none());
        sync(&mut views, &other, 1, &[]);
        views.peek(11, true).unwrap();
        let closed = reply(&mut views);
        assert!(closed.result.is_ok());
        views.sync(1, &[], &BTreeSet::new(), &BTreeSet::new());
        sync(&mut views, &other, 1, &[]);
        assert!(views.response(closed).is_none());
        assert!(views.panes[&11].peek_info().is_none());
    }

    #[test]
    fn launch_subdirectory_cannot_peek_an_enclosing_checkout() {
        let f = Fixture::new();
        let subdir = f.root.join("nested");
        fs::create_dir(&subdir).unwrap();
        let mut views = Views::new(subdir, Executor::new().unwrap());
        views.sync(
            1,
            &[(10, 11, GitContextId::launch())],
            &BTreeSet::new(),
            &BTreeSet::new(),
        );
        views.set_mode(11, Mode::Branches).unwrap();
        finish_read(&mut views);
        assert!(!views.can_peek(11));
        assert!(views.peek(11, false).is_err());
        assert!(views.peek(11, true).is_err());
        assert!(views.panes[&11].pending.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn lost_repository_binding_clears_committed_source() {
        let f = Fixture::new();
        let (mut views, other) = f.views();
        sync(&mut views, &other, 1, &[]);
        load(&mut views, 11);
        views.peek(11, true).unwrap();
        finish_read(&mut views);
        fs::rename(f.root.join(".git"), f.parent.join("old-git")).unwrap();
        views.refresh(11).unwrap();
        let stale = reply(&mut views);
        let retired = Reply {
            ticket: stale.ticket,
            origin: stale.origin,
            kind: stale.kind.clone(),
            result: Err(ReadError::StalePeek),
        };
        assert!(views.back(11).unwrap()); // Cancel before delivery.
        assert!(views.response(stale).is_none());
        let nav = &views.panes[&11];
        assert!(nav.peek_info().is_none() && nav.rows().is_empty());
        assert!(!views.can_peek(11));

        fs::rename(f.parent.join("old-git"), f.root.join(".git")).unwrap();
        views
            .contexts
            .rebind(&GitContextId::launch(), f.grant(&f.root))
            .unwrap();
        sync(&mut views, &other, 1, &[]);
        views.peek(11, true).unwrap();
        finish_read(&mut views);
        assert!(views.response(retired).is_none());
        assert!(views.panes[&11].peek_info().is_some());
    }

    #[cfg(all(feature = "net", feature = "surfaces"))]
    #[test]
    fn remote_review_is_exact_read_only_and_retirement_preserves_local_review() {
        use aw_surfaces::{
            Command as ViewCommand, Options, RemoteWorkspaceTargetDescriptor,
            RemoteWorkspaceTargetError, RemoteWorkspaceTargetErrorCode,
            RemoteWorkspaceTargetRouter, SurfaceHost,
        };

        struct Route {
            host: SurfaceHost,
            denied: AtomicBool,
            changed_projection: AtomicBool,
        }
        impl RemoteWorkspaceTargetRouter for Route {
            fn descriptors(&self) -> Vec<RemoteWorkspaceTargetDescriptor> {
                vec![RemoteWorkspaceTargetDescriptor {
                    id: "rwt_fixture".into(),
                    kind: "remote".into(),
                    label: "same checkout label".into(),
                    files: false,
                    git: true,
                    agents: false,
                    expires_at: i64::MAX,
                }]
            }
            fn capabilities(
                &self,
                target: &str,
            ) -> Result<serde_json::Value, RemoteWorkspaceTargetError> {
                assert_eq!(target, "rwt_fixture");
                Ok(serde_json::to_value(self.host.capabilities()).unwrap())
            }
            fn execute(
                &self,
                target: &str,
                command: ViewCommand,
            ) -> Result<serde_json::Value, RemoteWorkspaceTargetError> {
                assert_eq!(target, "rwt_fixture");
                assert!(matches!(command, ViewCommand::View { .. }));
                if !self.denied.load(Ordering::Acquire) {
                    let mut reply = self.host.execute("fixture", command).unwrap();
                    if self.changed_projection.load(Ordering::Acquire)
                        && reply["result"]["kind"] == "review"
                    {
                        reply["result"]["basis"] = "changed without a new Review ID".into();
                    }
                    return Ok(reply);
                }
                Err(RemoteWorkspaceTargetError {
                    code: RemoteWorkspaceTargetErrorCode::Denied,
                    message: "fixture remote grant revoked",
                    source_id: None,
                    scope_id: None,
                })
            }
        }

        // The same path and same underlying snapshot can be presented locally
        // and remotely. Neither text labels nor Review IDs confer Local authority.
        let fixture = Fixture::new();
        let route = Arc::new(Route {
            host: SurfaceHost::new(Options {
                root: fixture.root.clone(),
                git: fixture.git.clone(),
                bash: PathBuf::new(),
                actor: "fixture".into(),
                allow_terminals: false,
                sites: vec![],
            })
            .unwrap(),
            denied: AtomicBool::new(false),
            changed_projection: AtomicBool::new(false),
        });
        let catalog =
            remote_reader::Catalog::new(Arc::new(remote_reader::Routes::new(route.clone())));
        assert!(catalog
            .select("rwt_fixture", remote_reader::Family::Files)
            .is_none());
        let reader = catalog
            .select("rwt_fixture", remote_reader::Family::Git)
            .unwrap()
            .open()
            .unwrap();
        let mut views = Views::new(fixture.root.clone(), Executor::new().unwrap());
        let remote = views.contexts.install(Grant::Remote(reader)).unwrap();
        sync(&mut views, &remote, 1, &[]);
        assert!(views.peek(21, true).is_err());
        load(&mut views, 11);
        let local = review(&mut views, 11);
        views.refresh(21).unwrap();
        let response = reply(&mut views);
        assert!(views.response(response).is_none());
        let nav = views.panes.get_mut(&21).unwrap();
        nav.selected = nav
            .rows()
            .iter()
            .position(|row| matches!(row.item, Item::Remote(_)))
            .unwrap();
        views.open(21).unwrap();
        let response = reply(&mut views);
        let Some(Event::ReviewReady {
            review: remote_review,
            ..
        }) = views.response(response)
        else {
            panic!("expected exact remote Review");
        };
        assert_ne!(local, remote_review);
        assert_eq!(
            views.fresh_navigator(21, &remote).unwrap().0.target_id(),
            "rwt_fixture"
        );
        assert_eq!(
            views.fresh_review(&remote_review).unwrap().target_id(),
            "rwt_fixture"
        );
        assert!(views.fresh_review(&local).is_none());
        let nav = views.panes.get_mut(&21).unwrap();
        let source = nav.rows()[nav.selected].item.clone();
        nav.selected = 0;
        nav.filter = "hidden".into();
        assert!(views.reveal(11, &remote_review).is_err());
        views.reveal(21, &remote_review).unwrap();
        let nav = &views.panes[&21];
        assert_eq!(nav.rows()[nav.selected].item, source);
        assert!(nav.pending.is_none());
        assert_eq!(
            views.reviews[&local].display().id,
            views.reviews[&remote_review].display().id
        );
        sync(
            &mut views,
            &remote,
            1,
            &[local.clone(), remote_review.clone()],
        );
        assert!(views
            .index_request(&remote_review, aw_git::IndexAction::Stage)
            .is_err());
        assert!(views.feedback(&remote_review, &fixture.root).is_err());
        assert!(views
            .contexts
            .rebind(&remote, fixture.grant(&fixture.root))
            .is_err());

        // A retained Review survives changes to the underlying worktree. It
        // reuses the exact owner snapshot, not today's diff.
        fs::write(fixture.root.join("same.txt"), "newer remote bytes\n").unwrap();
        views.refresh_review(&remote_review).unwrap();
        let response = reply(&mut views);
        assert!(matches!(
            views.response(response),
            Some(Event::ReviewChecked { result: Ok(()), .. })
        ));
        assert!(views.reviews[&remote_review]
            .display()
            .lines
            .iter()
            .any(|line| line.text.contains("Alpha 雪")));
        // Layout reconciliation drops the navigator projection and its filter,
        // but may neither reread it silently nor invalidate the independent pin.
        views.panes.get_mut(&21).unwrap().filter = "same.txt".into();
        sync(
            &mut views,
            &remote,
            2,
            &[local.clone(), remote_review.clone()],
        );
        views.ensure(21);
        assert!(views.panes[&21].filter.is_empty());
        assert!(views.panes[&21].rows().is_empty());
        assert!(views.panes[&21].pending.is_none());
        assert!(views.fresh_navigator(21, &remote).is_none());
        assert!(views.reveal(21, &remote_review).is_err());
        assert!(views.panes[&21].pending.is_none());
        assert!(views.fresh_review(&remote_review).is_some());
        assert!(views.review_access(&remote_review).is_some());

        // The owner already answered. Expire this pending ticket before the UI
        // receives it; a new exact read can recover, never the held reply.
        views.refresh_review(&remote_review).unwrap();
        let held = reply(&mut views);
        let pin = views.remote_pins.get_mut(&remote_review).unwrap();
        pin.pending.as_mut().unwrap().started -= super::super::REMOTE_VIEW_FRESHNESS;
        assert!(views.expire_remote());
        assert!(!views.reviews.contains_key(&remote_review));
        assert!(views.reviews.contains_key(&local));
        views.refresh_review(&remote_review).unwrap();
        assert!(views.response(held).is_none());
        assert!(!views.reviews.contains_key(&remote_review));
        let response = reply(&mut views);
        assert!(matches!(
            views.response(response),
            Some(Event::ReviewChecked { result: Ok(()), .. })
        ));
        // Finish an older read after a newer denial. Machines must keep the denial.
        let reader = views
            .contexts
            .access(&remote)
            .unwrap()
            .remote()
            .unwrap()
            .clone();
        let older = reader.observe(|| {
            let pin = &views.remote_pins[&remote_review];
            route.changed_projection.store(true, Ordering::Release);
            let held = remote::Review::reread(&reader, pin.id.clone(), pin.digest);
            route.changed_projection.store(false, Ordering::Release);
            route.denied.store(true, Ordering::Release);
            views.refresh_review(&remote_review).unwrap();
            let response = reply(&mut views);
            assert!(matches!(
                views.response(response),
                Some(Event::ReviewChecked { result: Err(_), .. })
            ));
            held
        });
        assert!(matches!(
            older,
            Err(remote_reader::ReadFailure::Read(
                RemoteWorkspaceTargetErrorCode::ScopeChanged,
                _
            ))
        ));
        assert!(!views.reviews.contains_key(&remote_review));
        assert!(views.contexts.access(&remote).is_none());
        assert!(views.fresh_review(&remote_review).is_none());
        assert_eq!(
            catalog
                .latest(&catalog.targets()[0], remote_reader::Family::Git)
                .unwrap()
                .outcome,
            remote_reader::Outcome::Failed(RemoteWorkspaceTargetErrorCode::Denied)
        );
        assert!(views
            .refresh_review(&remote_review)
            .unwrap_err()
            .contains("revoked"));
        assert!(views.panes[&21].rows().is_empty());
        assert!(views.reviews.contains_key(&local));
        assert!(views.review_access(&local).is_some());
        assert!(views
            .index_request(&local, aw_git::IndexAction::Stage)
            .is_ok());
    }

    #[test]
    fn two_worktrees_keep_exact_reviews_and_only_selected_index_changes() {
        let fixture = Fixture::new();
        let (mut views, other) = fixture.views();
        sync(&mut views, &other, 1, &[]);
        load(&mut views, 11);
        load(&mut views, 21);
        let main = review(&mut views, 11);
        let secondary = review(&mut views, 21);
        assert_ne!(main, secondary);
        assert_eq!(
            views.reviews[&main].local_review().unwrap().root,
            fixture.root
        );
        assert_eq!(
            views.reviews[&secondary].local_review().unwrap().root,
            fixture.other
        );
        assert!(views.reviews[&main]
            .display()
            .lines
            .iter()
            .any(|line| line.text.contains("Alpha 雪")));
        assert!(views.reviews[&secondary]
            .display()
            .lines
            .iter()
            .any(|line| line.text.contains("Beta λ")));
        sync(&mut views, &other, 1, &[main, secondary.clone()]);
        let main_index = fixture.run(&fixture.root, &["ls-files", "--stage"]);
        let main_head = fixture.run(&fixture.root, &["rev-parse", "HEAD"]);
        let other_head = fixture.run(&fixture.other, &["rev-parse", "HEAD"]);
        // A moved immutable Diff intentionally keeps its original context after
        // its navigator/container closes. It never follows a new selection.
        views.panes.clear();
        views.sync(
            1,
            &[],
            &[secondary.clone()].into_iter().collect(),
            &BTreeSet::new(),
        );
        assert!(views.contexts.access(&other).is_some());
        views
            .index_request(&secondary, aw_git::IndexAction::Stage)
            .unwrap()
            .apply()
            .unwrap();
        assert_eq!(
            fixture.run(&fixture.root, &["ls-files", "--stage"]),
            main_index
        );
        assert_eq!(
            fixture.run(&fixture.root, &["rev-parse", "HEAD"]),
            main_head
        );
        assert_eq!(
            fixture.run(&fixture.other, &["rev-parse", "HEAD"]),
            other_head
        );
        assert!(views
            .review_access(&secondary)
            .unwrap()
            .local_repo()
            .unwrap()
            .status()
            .unwrap()
            .changes
            .iter()
            .any(|change| change.group == ChangeGroup::Staged));
        assert_eq!(
            fs::read_to_string(fixture.root.join("same.txt")).unwrap(),
            "Alpha 雪\n"
        );
        assert_eq!(
            fs::read_to_string(fixture.other.join("same.txt")).unwrap(),
            "Beta λ\n"
        );
    }

    #[test]
    fn queued_index_requests_expire_on_close_restore_rebind_and_view_drop() {
        let fixture = Fixture::new();
        let (mut views, other) = fixture.views();
        sync(&mut views, &other, 1, &[]);
        load(&mut views, 21);
        let id = review(&mut views, 21);
        sync(&mut views, &other, 1, std::slice::from_ref(&id));
        let closed = views
            .index_request(&id, aw_git::IndexAction::Stage)
            .unwrap();
        sync(&mut views, &other, 1, &[]);
        assert!(matches!(closed.apply(), Err(aw_git::Error::Stale)));
        sync(&mut views, &other, 1, std::slice::from_ref(&id));
        let restored = views
            .index_request(&id, aw_git::IndexAction::Stage)
            .unwrap();
        sync(&mut views, &other, 2, std::slice::from_ref(&id));
        assert!(matches!(restored.apply(), Err(aw_git::Error::Stale)));
        let rebound = views
            .index_request(&id, aw_git::IndexAction::Stage)
            .unwrap();
        views
            .contexts
            .rebind(&other, fixture.grant(&fixture.other))
            .unwrap();
        assert!(matches!(rebound.apply(), Err(aw_git::Error::Stale)));
        sync(&mut views, &other, 2, &[]);
        load(&mut views, 21);
        let current = review(&mut views, 21);
        sync(&mut views, &other, 2, std::slice::from_ref(&current));
        let pending = views
            .index_request(&current, aw_git::IndexAction::Stage)
            .unwrap();
        // Host retains Contexts while the old Views (and its admission owners)
        // are destroyed during a presentation change.
        fn leave(views: Views, request: IndexRequest) -> (Contexts, IndexRequest) {
            (views.contexts, request)
        }
        let (contexts, pending) = leave(views, pending);
        assert!(contexts.access(&other).unwrap().is_valid());
        assert!(matches!(pending.apply(), Err(aw_git::Error::Stale)));
        assert!(fixture
            .grant(&fixture.other)
            .local_repo()
            .unwrap()
            .status()
            .unwrap()
            .changes
            .iter()
            .all(|change| change.group != ChangeGroup::Staged));
    }

    #[test]
    fn held_real_review_replies_reject_closed_restored_and_rebound_origins() {
        let fixture = Fixture::new();
        let (mut views, other) = fixture.views();
        sync(&mut views, &other, 1, &[]);
        load(&mut views, 21);
        request_review(&mut views, 21);
        let restored = reply(&mut views);
        sync(&mut views, &other, 2, &[]);
        assert!(views.response(restored).is_none());
        assert!(views.reviews.is_empty());
        load(&mut views, 21);
        request_review(&mut views, 21);
        let rebound = reply(&mut views);
        views
            .contexts
            .rebind(&other, fixture.grant(&fixture.root))
            .unwrap();
        sync(&mut views, &other, 2, &[]);
        assert!(views.response(rebound).is_none());
        assert!(views.reviews.is_empty());
        load(&mut views, 21);
        request_review(&mut views, 21);
        let closed = reply(&mut views);
        views.panes.remove(&21);
        views.sync(2, &[], &BTreeSet::new(), &BTreeSet::new());
        sync(&mut views, &other, 2, &[]);
        assert!(views.response(closed).is_none());
        assert!(views.reviews.is_empty());
        assert!(views.contexts.access(&other).is_none());
    }

    #[test]
    fn registry_bounds_prune_and_saved_ids_never_authorize_roots() {
        let fixture = Fixture::new();
        let mut contexts = Contexts::new(fixture.root.clone());
        contexts
            .bind(GitContextId::launch(), fixture.grant(&fixture.root))
            .unwrap();
        let saved = GitContextId("saved-external".into());
        assert!(contexts.access(&saved).is_none());
        contexts
            .rebind(&saved, fixture.grant(&fixture.other))
            .unwrap();
        let old = contexts.access(&saved).unwrap();
        for _ in 2..8 {
            contexts.install(fixture.grant(&fixture.root)).unwrap();
        }
        assert!(contexts.install(fixture.grant(&fixture.root)).is_err());
        contexts.retain(&BTreeSet::new());
        assert!(!old.is_valid());
        assert_eq!(contexts.bindings.len(), 1);
        assert!(!contexts.close(&GitContextId::launch()));
        assert!(contexts
            .rebind(&GitContextId::launch(), fixture.grant(&fixture.other))
            .is_err());
        contexts
            .rebind(&saved, fixture.grant(&fixture.other))
            .unwrap();
        let fresh = contexts.access(&saved).unwrap();
        assert!(!fresh.same_binding(&old));
        contexts.next_epoch = u64::MAX;
        assert!(contexts
            .rebind(&saved, fixture.grant(&fixture.root))
            .is_err());
        assert!(contexts.access(&saved).unwrap().same_binding(&fresh));
        drop(contexts);
        assert!(!fresh.is_valid());
        let (mut views, _) = fixture.views();
        views.sync(1, &[(10, 11, saved)], &BTreeSet::new(), &BTreeSet::new());
        views.ensure(11);
        assert!(views.panes[&11].notice.contains("reconnect"));
        assert!(views.reply_rx.try_recv().is_err());
    }

    #[test]
    fn held_initial_discovery_cannot_overwrite_a_later_explicit_launch_binding() {
        let fixture = Fixture::new();
        let mut views = Views::new(fixture.root.clone(), Executor::new().unwrap());
        let bindings = [(10, 11, GitContextId::launch())];
        views.sync(1, &bindings, &BTreeSet::new(), &BTreeSet::new());
        views.refresh(11).unwrap();
        let held = reply(&mut views);
        assert!(held.result.is_ok());
        views
            .contexts
            .rebind(&GitContextId::launch(), fixture.grant(&fixture.root))
            .unwrap();
        let explicit = views.contexts.access(&GitContextId::launch()).unwrap();
        views.sync(1, &bindings, &BTreeSet::new(), &BTreeSet::new());
        assert!(views.response(held).is_none());
        assert!(views.panes[&11].status.is_none());
        assert!(views
            .contexts
            .access(&GitContextId::launch())
            .unwrap()
            .same_binding(&explicit));
        load(&mut views, 11);
        assert!(views.panes[&11]
            .access
            .as_ref()
            .unwrap()
            .same_binding(&explicit));
    }

    #[cfg(unix)]
    #[test]
    fn worker_access_admission_rejects_revocation_and_checkout_replacement() {
        let fixture = Fixture::new();
        let mut contexts = Contexts::new(fixture.root.clone());
        let context = contexts.install(fixture.grant(&fixture.root)).unwrap();
        let access = contexts.access(&context).unwrap();
        access.validate_binding().unwrap();
        assert!(contexts.close(&context));
        assert!(matches!(
            access.validate_binding(),
            Err(aw_git::Error::Stale)
        ));
        let context = contexts.install(fixture.grant(&fixture.root)).unwrap();
        let access = contexts.access(&context).unwrap();
        fs::rename(&fixture.root, fixture.parent.join("retained-root")).unwrap();
        fs::create_dir(&fixture.root).unwrap();
        fs::write(fixture.root.join("same.txt"), "replacement\n").unwrap();
        assert!(access.is_valid());
        assert!(access.validate_binding().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn initial_launch_discovery_on_executor_rejects_replaced_directory() {
        let fixture = Fixture::new();
        let executor = Executor::new().unwrap();
        let mut views = Views::new(fixture.root.clone(), executor.clone());
        views.sync(
            1,
            &[(10, 11, GitContextId::launch())],
            &BTreeSet::new(),
            &BTreeSet::new(),
        );
        let workers = std::thread::available_parallelism()
            .map_or(2, usize::from)
            .clamp(2, 4);
        let release = Arc::new(Barrier::new(workers + 1));
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        for _ in 0..workers {
            let release = release.clone();
            let started_tx = started_tx.clone();
            executor
                .try_submit("git", move || {
                    started_tx.send(()).unwrap();
                    release.wait();
                })
                .unwrap();
        }
        for _ in 0..workers {
            started_rx.recv_timeout(Duration::from_secs(10)).unwrap();
        }
        views.refresh(11).unwrap();
        fs::rename(&fixture.root, fixture.parent.join("original")).unwrap();
        fs::create_dir(&fixture.root).unwrap();
        fs::write(fixture.root.join("same.txt"), "replacement\n").unwrap();
        release.wait();
        let result = reply(&mut views);
        assert!(
            matches!(&result.result, Err(ReadError::Other(message)) if message.contains("launch directory changed"))
        );
        assert!(views.response(result).is_none());
        assert!(views.contexts.access(&GitContextId::launch()).is_none());
        assert!(views.panes[&11].repo.is_none());
    }
}
