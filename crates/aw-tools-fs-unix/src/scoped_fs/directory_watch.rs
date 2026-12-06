//! Linux directory notifications on pinned, no-follow scoped directories.
use super::*;
use std::collections::{HashMap, HashSet};
use std::os::fd::{AsFd, BorrowedFd, RawFd};

const MAX_DIRECTORIES: usize = 1024;
const MAX_ENTRIES: usize = 65_536;
const DIRECTORY_ENTRY_LIMIT: usize = 16_384;
const NAMESPACE: u32 = libc::IN_CREATE | libc::IN_DELETE | libc::IN_MOVE;
const LOST: u32 = libc::IN_IGNORED | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF | libc::IN_UNMOUNT;

#[derive(Debug, PartialEq, Eq)]
pub enum DirectoryChange {
    Create(String),
    Modify(String),
    Remove(String),
    Rename { from: String, to: String },
}

#[derive(Default, Debug)]
pub struct DirectoryBatch {
    pub changes: Vec<DirectoryChange>,
    pub rescan: bool,
    pub rearm: bool,
}

struct Directory {
    path: String,
    relative: String,
    identity: (u64, u64),
    // A removed path can only be named if it was previously visible here.
    public: HashSet<String>,
}

pub struct DirectoryWatch {
    events: File,
    directories: HashMap<i32, Directory>,
    // An ancestor can move the whole watched tree, even when its root inode stays live.
    ancestors: HashMap<i32, String>,
    // Pin the live Store directory so its WAL cannot feed this stream, even if renamed.
    excluded: Option<File>,
    excluded_id: Option<(u64, u64)>,
    recursive: bool,
    entries: usize,
}

impl AsRawFd for DirectoryWatch {
    fn as_raw_fd(&self) -> RawFd {
        self.events.as_raw_fd()
    }
}

impl AsFd for DirectoryWatch {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.events.as_fd()
    }
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

fn identity(file: &File) -> Result<(u64, u64)> {
    let m = file.metadata()?;
    Ok((m.dev(), m.ino()))
}

impl Root {
    fn watch_dir_child(&self, parent: &File, name: &str) -> Result<File> {
        let child = at(parent, name, libc::O_RDONLY | libc::O_DIRECTORY, 0)?;
        let owned = self
            .private
            .owns(
                Self::artifact_identity(&parent.metadata()?),
                name,
                Self::artifact_identity(&child.metadata()?),
            )
            .map_err(|_| ScopedError::Denied("private filesystem registry unavailable"))?;
        if owned {
            return Err(ScopedError::Denied("private directory is unavailable"));
        }
        Ok(child)
    }

    fn watch_entry(
        &self,
        parent: &File,
        name: &str,
        excluded: Option<(u64, u64)>,
    ) -> Result<Option<EntryKind>> {
        let entry = match at(parent, name, libc::O_PATH, 0) {
            Ok(file) => file.metadata()?,
            Err(ScopedError::Io(e))
                if matches!(
                    e.raw_os_error(),
                    Some(libc::ENOENT | libc::EXDEV | libc::ELOOP)
                ) =>
            {
                return Ok(None)
            }
            Err(e) => return Err(e),
        };
        if excluded == Some((entry.dev(), entry.ino())) {
            return Ok(None);
        }
        let kind = if entry.is_dir() {
            EntryKind::Directory
        } else if entry.is_file() {
            EntryKind::File
        } else {
            return Ok(None);
        };
        if self
            .private
            .owns(
                Self::artifact_identity(&parent.metadata()?),
                name,
                Self::artifact_identity(&entry),
            )
            .map_err(|_| ScopedError::Denied("private filesystem registry unavailable"))?
        {
            return Ok(None);
        }
        self.require_single_link(entry.is_dir(), entry.nlink())?;
        Ok(Some(kind))
    }

    fn watch_dir_at(&self, path: &str) -> Result<File> {
        let mut dir = self.directory.try_clone()?;
        for component in path.split('/').filter(|part| !part.is_empty()) {
            dir = self.watch_dir_child(&dir, component)?;
        }
        Ok(dir)
    }

    /// Watch an existing directory. `.` is the granted root. Symlinks, special
    /// files and private mutation artifacts are outside the reported namespace.
    pub fn watch_directory(
        &self,
        path: &str,
        recursive: bool,
        excluded: Option<File>,
    ) -> Result<DirectoryWatch> {
        let path = if path == "." {
            ""
        } else {
            validate_path(path)?;
            path
        };
        let mut watch = DirectoryWatch {
            events: watch::new_queue()?,
            directories: HashMap::new(),
            ancestors: HashMap::new(),
            excluded_id: excluded.as_ref().map(identity).transpose()?,
            excluded,
            recursive,
            entries: 0,
        };
        let mut dir = self.directory.try_clone()?;
        for part in path.split('/').filter(|part| !part.is_empty()) {
            if watch.ancestors.len() + 1 >= MAX_DIRECTORIES {
                return Err(ScopedError::Limit("watched path exceeds directory limit"));
            }
            let wd = watch::arm(&watch.events, &dir)?;
            watch.ancestors.insert(wd, part.to_owned());
            dir = self.watch_dir_child(&dir, part)?;
        }
        self.add_watch_tree(&mut watch, path.to_owned(), String::new())?;
        Ok(watch)
    }

    fn add_watch_tree(
        &self,
        watch: &mut DirectoryWatch,
        path: String,
        relative: String,
    ) -> Result<()> {
        let mut pending = vec![(path, relative)];
        while let Some((path, relative)) = pending.pop() {
            let _read = self.lock()?;
            let dir = match self.watch_dir_at(&path) {
                Ok(dir) => dir,
                // Its watched parent will report the concurrent removal or replacement.
                Err(ScopedError::Io(e))
                    if !relative.is_empty()
                        && matches!(
                            e.raw_os_error(),
                            Some(libc::ENOENT | libc::ENOTDIR | libc::ELOOP)
                        ) =>
                {
                    continue
                }
                Err(e) => return Err(e),
            };
            if watch.inside_state(&dir)? {
                // Topology changed while scanning. The state subtree stays hidden.
                if !relative.is_empty() {
                    continue;
                }
                return Err(ScopedError::Denied(
                    "file watches exclude the live state directory",
                ));
            }
            let pinned = identity(&dir)?;
            let wd = watch::arm(&watch.events, &dir)?;
            if let Some(existing) = watch.directories.get(&wd) {
                if existing.identity == pinned && existing.path == path {
                    continue;
                }
                return Err(
                    io::Error::new(io::ErrorKind::Interrupted, "watched directory moved").into(),
                );
            }
            if watch.directories.len() + watch.ancestors.len() >= MAX_DIRECTORIES {
                return Err(ScopedError::Limit("watched tree exceeds directory limit"));
            }
            let mut watched = Directory {
                identity: pinned,
                path: path.clone(),
                relative: relative.clone(),
                public: HashSet::new(),
            };
            let listing = match self.list_directory(&path, DIRECTORY_ENTRY_LIMIT, true) {
                Ok(listing) => listing,
                Err(ScopedError::Io(e))
                    if !relative.is_empty()
                        && matches!(
                            e.raw_os_error(),
                            Some(libc::ENOENT | libc::ENOTDIR | libc::ELOOP)
                        ) =>
                {
                    return Err(io::Error::new(
                        io::ErrorKind::Interrupted,
                        "watched directory moved",
                    )
                    .into())
                }
                Err(e) => return Err(e),
            };
            if listing.path_encoding
                || (listing.incomplete && listing.entries.len() >= DIRECTORY_ENTRY_LIMIT)
            {
                return Err(ScopedError::Limit(
                    "cannot cover the complete watched directory",
                ));
            }
            if listing.incomplete {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "directory changed during watch setup",
                )
                .into());
            }
            for entry in listing.entries {
                let Some(kind) = self.watch_entry(&dir, &entry.name, watch.excluded_id)? else {
                    continue;
                };
                watch.entries += 1;
                if watch.entries > MAX_ENTRIES {
                    return Err(ScopedError::Limit("watched tree exceeds entry limit"));
                }
                if watch.recursive && kind == EntryKind::Directory {
                    if pending.len() + watch.directories.len() + watch.ancestors.len() + 1
                        >= MAX_DIRECTORIES
                    {
                        return Err(ScopedError::Limit("watched tree exceeds directory limit"));
                    }
                    pending.push((entry.path, join(&relative, &entry.name)));
                }
                watched.public.insert(entry.name);
            }
            if !self
                .watch_dir_at(&path)
                .and_then(|f| identity(&f))
                .is_ok_and(|current| current == pinned)
            {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "directory changed while arming watch",
                )
                .into());
            }
            watch.directories.insert(wd, watched);
        }
        Ok(())
    }
}

struct Raw<'a> {
    wd: i32,
    mask: u32,
    cookie: u32,
    named: bool,
    name: Option<&'a str>,
}

fn records(mut bytes: &[u8]) -> Result<Vec<Raw<'_>>> {
    let mut events = Vec::new();
    while !bytes.is_empty() {
        let size = std::mem::size_of::<libc::inotify_event>();
        if bytes.len() < size {
            return Err(ScopedError::Denied("short filesystem notification"));
        }
        // SAFETY: the checked header may be unaligned. Its fields are integers;
        // the optional inline filename is bounded separately below.
        let header = unsafe {
            bytes
                .as_ptr()
                .cast::<libc::inotify_event>()
                .read_unaligned()
        };
        let end = size + header.len as usize;
        let field = bytes
            .get(size..end)
            .ok_or(ScopedError::Denied("short filesystem notification name"))?;
        let name = field
            .iter()
            .position(|c| *c == 0)
            .and_then(|n| std::str::from_utf8(&field[..n]).ok())
            .filter(|n| !n.contains('/') && validate_path(n).is_ok());
        events.push(Raw {
            wd: header.wd,
            mask: header.mask,
            cookie: header.cookie,
            named: header.len != 0,
            name,
        });
        bytes = &bytes[end..];
    }
    Ok(events)
}

impl DirectoryWatch {
    fn inside_state(&self, directory: &File) -> Result<bool> {
        match &self.excluded {
            Some(state) => Ok(descriptor_path(directory)?.starts_with(descriptor_path(state)?)),
            None => Ok(false),
        }
    }

    /// Read a bounded kernel batch. On a coverage break the caller must arm
    /// a fresh tree before publishing the rescan marker.
    pub fn read_changes(&mut self, root: &Root) -> Result<DirectoryBatch> {
        let mut bytes = [0u8; 4096];
        let n = self.events.read(&mut bytes)?;
        if n == 0 {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
        }
        self.apply_records(root, records(&bytes[..n])?)
    }

    fn apply_records(&mut self, root: &Root, events: Vec<Raw<'_>>) -> Result<DirectoryBatch> {
        let read = root.lock()?;
        let excluded_path = self.excluded.as_ref().map(descriptor_path).transpose()?;
        let mut batch = DirectoryBatch::default();
        let mut changed_dirs = HashSet::new();
        for e in &events {
            if e.mask & libc::IN_Q_OVERFLOW != 0
                || self.ancestors.get(&e.wd).is_some_and(|next| {
                    e.mask & LOST != 0 || (e.mask & NAMESPACE != 0 && Some(next.as_str()) == e.name)
                })
            {
                return Ok(DirectoryBatch {
                    rescan: true,
                    rearm: true,
                    ..batch
                });
            }
            let Some(dir) = self.directories.get(&e.wd) else {
                continue;
            };
            if e.mask & LOST != 0 {
                batch.rearm = true;
                changed_dirs.insert(dir.relative.clone());
            }
            if self.recursive && e.mask & libc::IN_ISDIR != 0 && e.mask & NAMESPACE != 0 {
                batch.rearm |= e.mask & libc::IN_CREATE == 0 || e.name.is_none();
                changed_dirs.insert(
                    e.name
                        .map_or_else(|| dir.relative.clone(), |name| join(&dir.relative, name)),
                );
            }
        }
        batch.rescan = !changed_dirs.is_empty();
        let mut additions = Vec::new();

        let mut moves = HashMap::new();
        for e in events {
            let Some(dir) = self.directories.get_mut(&e.wd) else {
                continue;
            };
            // Never disclose child names collected on a directory that moved out of scope.
            if changed_dirs.contains("")
                || std::path::Path::new(&dir.relative)
                    .ancestors()
                    .filter_map(Path::to_str)
                    .any(|p| changed_dirs.contains(p))
            {
                continue;
            }
            if e.mask & LOST != 0 {
                continue;
            }
            let Some(name) = e.name else {
                // An event on the watched directory itself has no leaf name.
                if e.named {
                    batch.rescan = true;
                }
                continue;
            };
            let parent = match root.watch_dir_at(&dir.path) {
                Ok(parent)
                    if identity(&parent)? == dir.identity
                        && match &excluded_path {
                            Some(state) => !descriptor_path(&parent)?.starts_with(state),
                            None => true,
                        } =>
                {
                    parent
                }
                _ => {
                    return Ok(DirectoryBatch {
                        rescan: true,
                        rearm: true,
                        ..Default::default()
                    })
                }
            };
            // The read grant bounds the complete scoped path, including the
            // constructor directory. Never emit a name its reader cannot address.
            if dir.path.len() + usize::from(!dir.path.is_empty()) + name.len() > 4096 {
                if self.recursive && e.mask & libc::IN_ISDIR != 0 {
                    return Err(ScopedError::Limit(
                        "watched subtree exceeds the scoped path limit",
                    ));
                }
                batch.rescan = true;
                continue;
            }
            let path = join(&dir.relative, name);
            let removed = e.mask & (libc::IN_DELETE | libc::IN_MOVED_FROM) != 0;
            if removed {
                if !dir.public.remove(name) {
                    batch.rescan = true;
                    continue;
                }
                self.entries -= 1;
                if e.mask & libc::IN_MOVED_FROM != 0 {
                    moves.insert(e.cookie, batch.changes.len());
                }
                batch.changes.push(DirectoryChange::Remove(path));
                continue;
            }
            let Some(kind) = root.watch_entry(&parent, name, self.excluded_id)? else {
                batch.rescan = true;
                continue;
            };
            if self.recursive
                && !batch.rearm
                && e.mask & libc::IN_CREATE != 0
                && kind == EntryKind::Directory
            {
                additions.push((join(&dir.path, name), path.clone()));
            }
            if dir.public.insert(name.to_owned()) {
                if dir.public.len() >= DIRECTORY_ENTRY_LIMIT {
                    return Err(ScopedError::Limit("watched directory exceeds entry limit"));
                }
                self.entries += 1;
                if self.entries > MAX_ENTRIES {
                    return Err(ScopedError::Limit("watched tree exceeds entry limit"));
                }
            }
            if e.mask & libc::IN_MOVED_TO != 0 {
                if let Some(index) = moves.remove(&e.cookie) {
                    let Some(DirectoryChange::Remove(from)) = batch.changes.get_mut(index) else {
                        continue;
                    };
                    let from = std::mem::take(from);
                    batch.changes[index] = DirectoryChange::Rename { from, to: path };
                    continue;
                }
                batch.rescan = true; // Split or outside-source rename.
            }
            let change = if e.mask & (libc::IN_CREATE | libc::IN_MOVED_TO) != 0 {
                DirectoryChange::Create(path)
            } else {
                DirectoryChange::Modify(path)
            };
            if batch.changes.last() != Some(&change) {
                batch.changes.push(change);
            }
        }
        batch.rescan |= !moves.is_empty();
        drop(read);
        for (path, relative) in additions {
            root.add_watch_tree(self, path, relative)?;
        }
        Ok(batch)
    }
}

#[cfg(test)]
mod tests;
