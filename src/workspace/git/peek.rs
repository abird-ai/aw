//! One committed page per navigator. Retain cursors, not ancestor listings.
use super::{Data, Item, Job, Nav, PeekInfo, Row, Source, Tip, Views};
use aw_git::{
    snapshot::{EntryKind, Snapshot},
    Branch, RepoPath, Repository,
};
use aw_workspace::{GitContextId, Id};
use std::sync::Arc;

pub(super) struct Peek {
    page: Page,
    // Inventory cursor first, then one cursor per descent in the bounded RepoPath.
    trail: Vec<(usize, String)>,
}

pub(super) struct Page {
    snapshot: Arc<Snapshot>,
    path: Option<RepoPath>,
    label: String,
    entries: Vec<Entry>,
    text: Option<Source>,
    tip: Tip,
    incomplete: bool,
}

struct Entry {
    name: RepoPath,
    kind: EntryKind,
    label: String,
}

#[derive(Clone, Copy)]
pub(super) enum Step {
    Root,
    Child,
    Parent,
    Refresh,
}

pub(super) enum Read {
    Start(Option<Branch>),
    HeadFile { head: String, path: RepoPath },
    Latest(Arc<Snapshot>),
    Directory(Arc<Snapshot>, Option<RepoPath>, Step),
    Text(Arc<Snapshot>, RepoPath, Step),
}

impl Read {
    pub(super) fn load(&self, repo: &Repository) -> aw_git::Result<Data> {
        let (snapshot, path, step, text) = match self {
            Self::Start(branch) => (
                Arc::new(repo.snapshot(branch.as_ref())?),
                None,
                Step::Root,
                None,
            ),
            Self::HeadFile { head, path } => {
                let pin = repo.snapshot(None)?;
                if pin.commit() != head.as_str() {
                    return Err(aw_git::Error::Stale);
                }
                let text = Source::new(pin.text(path)?);
                (Arc::new(pin), Some(path), Step::Root, Some(text))
            }
            Self::Latest(pin) => (Arc::new(pin.latest()?), None, Step::Root, None),
            Self::Directory(pin, path, step) => (pin.clone(), path.as_ref(), *step, None),
            Self::Text(pin, path, step) => (
                pin.clone(),
                Some(path),
                *step,
                Some(Source::new(pin.text(path)?)),
            ),
        };
        let (entries, incomplete) = if text.is_some() {
            (Vec::new(), false)
        } else {
            let dir = snapshot.directory(path)?;
            let entries = dir
                .entries
                .into_iter()
                .map(|entry| {
                    let mut label = entry.path.label();
                    label.push_str(match entry.kind {
                        EntryKind::Directory => "/",
                        EntryKind::File => "",
                        EntryKind::Symlink => " [symlink]",
                        EntryKind::Submodule => " [submodule]",
                    });
                    Entry {
                        name: entry.path,
                        kind: entry.kind,
                        label,
                    }
                })
                .collect();
            (entries, dir.incomplete)
        };
        let tip = match snapshot.tip_moved() {
            Ok(false) => Tip::Pinned,
            Ok(true) | Err(aw_git::Error::Stale) => Tip::Moved,
            Err(_) => {
                // A live ref (e.g. newly unborn HEAD) isn't needed to
                // inspect the pinned tree. Repository identity still is.
                repo.validate_binding()?;
                Tip::Unavailable
            }
        };
        let label = path.map_or_else(|| "/".into(), RepoPath::label);
        Ok(Data::Peek(
            Page {
                snapshot,
                path: path.cloned(),
                label,
                entries,
                text,
                tip,
                incomplete,
            },
            step,
        ))
    }
}

impl Peek {
    pub(super) fn rows(&self, filter: &str) -> Vec<Row> {
        let query = filter.to_lowercase();
        self.page
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| query.is_empty() || entry.label.to_lowercase().contains(&query))
            .map(|(index, entry)| Row {
                label: entry.label.clone(),
                item: Item::Snapshot(index),
            })
            .collect()
    }

    pub(super) fn child(&self, index: usize) -> Result<Read, String> {
        let entry = self
            .page
            .entries
            .get(index)
            .ok_or("Git entry unavailable")?;
        let mut bytes = Vec::new();
        if let Some(parent) = &self.page.path {
            bytes.extend_from_slice(parent.bytes());
            bytes.push(b'/');
        }
        bytes.extend_from_slice(entry.name.bytes());
        let path = RepoPath::new(bytes).map_err(|e| e.to_string())?;
        let pin = self.page.snapshot.clone();
        match entry.kind {
            EntryKind::Directory => Ok(Read::Directory(pin, Some(path), Step::Child)),
            EntryKind::File => Ok(Read::Text(pin, path, Step::Child)),
            _ => Err("Committed symlinks and submodules cannot be opened".into()),
        }
    }

    pub(super) fn refresh(&self) -> Read {
        let pin = self.page.snapshot.clone();
        match &self.page.path {
            Some(path) if self.page.text.is_some() => Read::Text(pin, path.clone(), Step::Refresh),
            path => Read::Directory(pin, path.clone(), Step::Refresh),
        }
    }
}

impl Nav {
    pub fn peek_info(&self) -> Option<PeekInfo<'_>> {
        let page = &self.live_peek()?.page;
        Some(PeekInfo {
            reference: page.snapshot.reference(),
            commit: page.snapshot.commit(),
            path: &page.label,
            tip: page.tip,
            incomplete: page.incomplete,
            text: page.text.as_ref(),
        })
    }

    pub(super) fn live_peek(&self) -> Option<&Peek> {
        self.peek
            .as_ref()
            .filter(|_| self.access.as_ref().is_some_and(super::Access::is_valid))
    }

    pub fn peek_pending(&self) -> bool {
        self.peek_cursor.is_some()
    }

    pub(super) fn discard_peek(&mut self) {
        if self.peek_cursor.take().is_some() {
            self.pending = None;
        }
        if let Some(peek) = self.peek.take() {
            (self.selected, self.filter) = peek.trail.into_iter().next().expect("inventory cursor");
            self.source_column = 0;
            self.notice.clear();
        }
    }

    pub(super) fn show_page(&mut self, page: Page, step: Step, cursor: (usize, String)) {
        if !matches!(step, Step::Refresh) {
            self.source_column = 0;
        }
        let mut trail = self.peek.take().map(|p| p.trail).unwrap_or_default();
        match step {
            Step::Root | Step::Child => {
                if matches!(step, Step::Root) && !trail.is_empty() {
                    // Latest keeps the inventory cursor, not a path in the old tree.
                    trail.truncate(1);
                } else {
                    trail.push(cursor);
                }
                self.selected = 0;
                self.filter.clear();
            }
            Step::Parent => (self.selected, self.filter) = trail.pop().expect("parent cursor"),
            Step::Refresh => {}
        }
        self.peek = Some(Peek { page, trail });
    }
}

impl Views {
    /// No discovery or I/O. The worker checks physical identity on every read.
    pub fn can_peek(&self, pane: Id) -> bool {
        let Some(nav) = self.panes.get(&pane) else {
            return false;
        };
        let launch = GitContextId::launch();
        nav.origin
            .is_some_and(|origin| origin.pane == pane && Some(origin.lifetime) == self.lifetime)
            && nav.context_id.as_ref() == Some(&launch)
            && self.contexts.launch_identity.is_some()
            && nav.repo.is_some()
            && self.contexts.bindings.get(&launch).is_some_and(|current| {
                nav.access.as_ref().is_some_and(|a| a.same_binding(current))
                    && current
                        .local_repo()
                        .is_some_and(|repo| repo.root() == self.contexts.launch_root.as_path())
            })
    }

    pub fn peek(&mut self, pane: Id, head: bool) -> Result<(), String> {
        let nav = self.panes.get(&pane).ok_or("Git navigator unavailable")?;
        if nav.peek.is_some() {
            return Err("Return to Git before choosing another snapshot".into());
        }
        let branch = if head {
            None
        } else {
            let Some(Item::Branch(branch)) = nav.selected_item() else {
                return Err("Select a listed Git branch".into());
            };
            Some(branch)
        };
        self.request(pane, Job::Peek(Read::Start(branch)))
    }

    pub fn peek_head_file(&mut self, pane: Id) -> Result<(), String> {
        let nav = self.panes.get(&pane).ok_or("Git navigator unavailable")?;
        let change = nav.selected_change()?;
        let (head, path) = nav
            .change_links(&change)
            .head
            .ok_or("No HEAD source for this change")?;
        let read = Read::HeadFile {
            head: head.to_owned(),
            path: path.clone(),
        };
        self.request(pane, Job::Peek(read))
    }

    pub fn latest(&mut self, pane: Id) -> Result<(), String> {
        let peek = self
            .panes
            .get(&pane)
            .and_then(Nav::live_peek)
            .ok_or("No Git snapshot open")?;
        self.request(pane, Job::Peek(Read::Latest(peek.page.snapshot.clone())))
    }

    pub fn back(&mut self, pane: Id) -> Result<bool, String> {
        let Some(nav) = self.panes.get_mut(&pane) else {
            return Ok(false);
        };
        if nav.peek_cursor.take().is_some() {
            nav.pending = None;
            return Ok(true);
        }
        let Some(peek) = &nav.peek else {
            return Ok(false);
        };
        // A direct Changes → HEAD file has no directory cursor to pop.
        if peek.trail.len() == 1 {
            nav.discard_peek();
            return Ok(true);
        }
        let bytes = peek.page.path.as_ref().expect("committed child").bytes();
        let parent = bytes
            .iter()
            .rposition(|&b| b == b'/')
            .map(|i| RepoPath::new(bytes[..i].to_vec()))
            .transpose()
            .map_err(|e| e.to_string())?;
        let read = Read::Directory(peek.page.snapshot.clone(), parent, Step::Parent);
        self.request(pane, Job::Peek(read))?;
        Ok(true)
    }
}
