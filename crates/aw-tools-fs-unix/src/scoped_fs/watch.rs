//! A kernel wake hint for a single level-triggered predicate. The caller must
//! inspect the scoped path again after every wake, including a queue overflow.
use super::*;

impl Root {
    pub fn watch_root_identity(&self) -> Result<(u64, u64)> {
        let meta = self.directory.metadata()?;
        Ok((meta.dev(), meta.ino()))
    }

    /// Arm on pinned directory descriptors from the root down to the closest
    /// existing ancestor. A renamed parent or a newly created intermediate
    /// directory wakes the caller to rebuild the watches and recheck the path.
    pub fn watch_path(&self, path: &str) -> Result<File> {
        validate_path(path)?;
        self.ensure_public_path(path)?;
        let events = self.watch_root()?;
        let mut parent = self.directory.try_clone()?;
        let mut components = path.split('/').peekable();
        while let Some(part) = components.next() {
            let flags = if components.peek().is_some() {
                libc::O_PATH | libc::O_DIRECTORY
            } else {
                libc::O_PATH
            };
            match at(&parent, part, flags, 0) {
                Ok(child) => {
                    let meta = child.metadata()?;
                    if !meta.is_dir() && !meta.is_file() {
                        return Err(ScopedError::Denied(
                            "file watch refuses links and special files",
                        ));
                    }
                    self.require_single_link(meta.is_dir(), meta.nlink())?;
                    arm(&events, &child)?;
                    parent = child;
                }
                Err(ScopedError::Io(err)) if err.kind() == io::ErrorKind::NotFound => break,
                Err(err) => return Err(err),
            }
        }
        Ok(events)
    }
    /// Probe the actual kernel and pinned root before offering the constructor.
    pub fn watch_root(&self) -> Result<File> {
        let events = new_queue()?;
        arm(&events, &self.directory)?;
        Ok(events)
    }
}

pub(super) fn new_queue() -> Result<File> {
    // SAFETY: no pointer arguments; transfer the new descriptor exactly once.
    let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(unsafe { File::from_raw_fd(fd) })
}

pub(super) fn arm(events: &File, object: &File) -> Result<i32> {
    // The proc link refers exclusively to the locally pinned descriptor.
    let name = cstring(&format!("/proc/self/fd/{}", object.as_raw_fd()))?;
    let mask = libc::IN_ATTRIB
        | libc::IN_CLOSE_WRITE
        | libc::IN_CREATE
        | libc::IN_DELETE
        | libc::IN_DELETE_SELF
        | libc::IN_MODIFY
        | libc::IN_MOVE
        | libc::IN_MOVE_SELF;
    // SAFETY: both descriptors and the NUL-terminated name live through the call.
    let wd = unsafe { libc::inotify_add_watch(events.as_raw_fd(), name.as_ptr(), mask) };
    if wd < 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(wd)
}
