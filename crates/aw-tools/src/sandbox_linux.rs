//! Host-only Linux Bubblewrap launch preparation over pinned filesystem
//! capabilities. No model ToolSpec, implicit shell grant, or fallback to
//! unsandboxed execution. The host must journal Process intent first.

mod mounts;
pub use mounts::{PreparedMount, PreparedMounts};

use crate::sandbox::{overlaps, MountAccess, ValidatedSandboxPolicy};
use sha2::{Digest as _, Sha256};
use std::{
    collections::BTreeSet,
    ffi::{CString, OsString},
    fs::File,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::ffi::OsStrExt,
        unix::fs::{MetadataExt, PermissionsExt},
    },
    path::{Component, Path, PathBuf},
    process::{Child, Command},
    sync::Arc,
};
#[derive(Debug)]
pub enum BwrapError {
    InvalidPath,
    InvalidLauncher,
    InvalidRuntime,
    ConflictingMounts,
    ProgramNotMounted,
    TooManyArguments,
    SandboxExited(Option<i32>),
    Io(std::io::Error),
}
impl From<std::io::Error> for BwrapError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}
pub struct RuntimeDirectory<'a> {
    pub source: &'a Path,
    pub destination: &'a Path,
}
/// RAII child owner; a host may wait, inspect or terminate it, but dropping
/// a still-running sandbox does not silently detach a process.
pub struct BwrapChild {
    child: Option<Child>,
    finished: bool,
}
impl BwrapChild {
    pub fn id(&self) -> u32 {
        self.child.as_ref().expect("child owned").id()
    }
    pub fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
        let status = self.child.as_mut().expect("child owned").wait()?;
        self.finished = true;
        Ok(status)
    }
    pub fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        let status = self.child.as_mut().expect("child owned").try_wait()?;
        if status.is_some() {
            self.finished = true;
        }
        Ok(status)
    }
    /// Unlike spawn(), this observes the actual launcher/command outcome.
    /// A nonzero exit is not proof that an isolated payload ran; the host
    /// records its factual status and must never retry effects implicitly.
    pub fn wait_success(&mut self) -> Result<(), BwrapError> {
        let status = self.wait()?;
        if status.success() {
            Ok(())
        } else {
            Err(BwrapError::SandboxExited(status.code()))
        }
    }
    pub fn terminate(&mut self) -> std::io::Result<()> {
        if self.finished {
            return Ok(());
        }
        self.child.as_mut().expect("child owned").kill()?;
        self.wait().map(|_| ())
    }
}
impl Drop for BwrapChild {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        let Some(mut child) = self.child.take() else {
            return;
        };
        let _ = child.kill();
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        // SIGKILL is asynchronous. One try_wait can return None and leave a
        // zombie; a detached reaper owns the Child until waitpid completes.
        // No model/background process authority is created by this thread.
        let pending = std::sync::Arc::new(std::sync::Mutex::new(Some(child)));
        let background = pending.clone();
        if std::thread::Builder::new()
            .name("aw-bwrap-reap".into())
            .spawn(move || {
                let mut child = background.lock().unwrap_or_else(|e| e.into_inner()).take();
                if let Some(ref mut child) = child {
                    let _ = child.wait();
                }
            })
            .is_err()
        {
            // Extremely rare thread creation failure: prefer bounded
            // task cleanup correctness to silently orphaning a zombie.
            if let Some(mut child) = pending.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let _ = child.wait();
            }
        }
    }
}
#[derive(Debug)]
pub struct BwrapPlan {
    // Opened by openat2(NO_SYMLINKS); kernel file identity is retained even
    // when another actor renames the original pathname.
    held: Arc<[File]>,
    args: Vec<OsString>,
    binding: [u8; 32],
    command_start: usize,
    env_start: usize,
}
impl BwrapPlan {
    /// Pin the native Bubblewrap executable and the approved mounts.
    pub fn prepare(
        launcher: &Path,
        workspace: &ValidatedSandboxPolicy,
        runtime: &[RuntimeDirectory<'_>],
        executable: &Path,
        arguments: &[OsString],
    ) -> Result<Self, BwrapError> {
        Self::prepare_with_mounts(
            launcher,
            workspace,
            runtime,
            executable,
            arguments,
            &PreparedMounts::default(),
        )
    }

    /// Add explicit directory capabilities, never as a runtime or workspace
    /// override. The stock layout reserves all of /tmp for private state.
    pub fn prepare_with_mounts(
        launcher: &Path,
        workspace: &ValidatedSandboxPolicy,
        runtime: &[RuntimeDirectory<'_>],
        executable: &Path,
        arguments: &[OsString],
        mounts: &PreparedMounts,
    ) -> Result<Self, BwrapError> {
        if runtime.len() > 16
            || arguments.len() > 32
            || arguments
                .iter()
                .any(|s| s.as_bytes().len() > 16_384 || s.as_bytes().contains(&0))
        {
            return Err(BwrapError::TooManyArguments);
        }
        if !absolute_components(executable) || executable == Path::new("/") {
            return Err(BwrapError::InvalidPath);
        }
        let pinned_launcher = pin(launcher, false).map_err(|_| BwrapError::InvalidLauncher)?;
        let mut held = vec![pinned_launcher];
        let workspace_fd = workspace.pinned_root().try_clone()?;
        let root_fd = workspace_fd.as_raw_fd();
        held.push(workspace_fd);
        let mut destinations = Vec::new();
        let mut sources = Vec::new();
        for mapping in runtime {
            let dest = mapping.destination;
            // Never allow a runtime convenience mount to expose the entire
            // host root; it is not a system-runtime directory.
            if mapping.source == Path::new("/") {
                return Err(BwrapError::InvalidRuntime);
            }
            if !absolute_components(dest)
                || dest == Path::new("/")
                || dest.starts_with("/workspace")
                || dest.starts_with("/proc")
                || dest.starts_with("/dev")
                || dest.starts_with("/tmp")
            {
                return Err(BwrapError::InvalidRuntime);
            }
            if destinations
                .iter()
                .any(|old: &PathBuf| old.starts_with(dest) || dest.starts_with(old))
            {
                return Err(BwrapError::ConflictingMounts);
            }
            let file = pin(mapping.source, true).map_err(|_| BwrapError::InvalidRuntime)?;
            destinations.push(dest.to_owned());
            sources.push(file);
        }
        for mount in mounts.iter().map(PreparedMount::spec) {
            if ["/workspace", "/proc", "/dev", "/tmp"]
                .iter()
                .any(|p| overlaps(Path::new(p), &mount.target))
                || runtime
                    .iter()
                    .any(|dir| overlaps(dir.destination, &mount.target))
                || (mount.access == MountAccess::ReadWrite
                    && (overlaps(workspace.root(), &mount.source)
                        || overlaps(launcher, &mount.source)
                        || runtime
                            .iter()
                            .any(|dir| overlaps(dir.source, &mount.source))))
                || [
                    "HOME",
                    "PATH",
                    "TMPDIR",
                    "USER",
                    "LANG",
                    "LC_ALL",
                    "TERM",
                    "COLORTERM",
                ]
                .iter()
                .any(|key| mount.env.contains_key(*key))
            {
                return Err(BwrapError::ConflictingMounts);
            }
        }
        let Some((runtime_index, runtime_dest)) = destinations
            .iter()
            .enumerate()
            .find(|(_, dest)| executable.starts_with(dest) && executable != dest.as_path())
        else {
            return Err(BwrapError::ProgramNotMounted);
        };
        let relative = executable
            .strip_prefix(runtime_dest)
            .map_err(|_| BwrapError::ProgramNotMounted)?;
        // Pin the host-selected executable itself. Runtime mount pathnames
        // may be renamed after preparation; program identity is not inferred
        // from a writable directory or an untrusted symlink.
        let command_file = pin_runtime_executable(&sources[runtime_index], relative)?;

        let mut args = vec![
            "--die-with-parent".into(),
            "--new-session".into(),
            "--unshare-all".into(),
            "--unshare-user".into(), // Required by --disable-userns.
            "--clearenv".into(),
            "--cap-drop".into(),
            "ALL".into(),
            // Nested user namespaces could reopen mount/permission behavior
            // after the host constructed an explicit sandbox scope.
            "--disable-userns".into(),
            "--hostname".into(),
            "aw-sandbox".into(),
            "--proc".into(),
            "/proc".into(),
            "--dev".into(),
            "/dev".into(),
            "--tmpfs".into(),
            "/tmp".into(),
            "--dir".into(),
            "/workspace".into(),
        ];
        if workspace.network() {
            args.push("--share-net".into());
        }
        args.extend([
            "--ro-bind-fd".into(),
            root_fd.to_string().into(),
            "/workspace".into(),
        ]);
        // Create mount parents outside /workspace before binding runtimes.
        let mut parents = BTreeSet::<PathBuf>::new();
        for target in &destinations {
            let mut parent = target.as_path();
            while let Some(next) = parent.parent() {
                if next == Path::new("/") {
                    break;
                }
                parents.insert(next.to_owned());
                parent = next;
            }
            parents.insert(target.clone());
        }
        for path in parents {
            args.push("--dir".into());
            args.push(path.into_os_string());
        }
        for (dir, file) in destinations.iter().zip(&sources) {
            args.push("--ro-bind-fd".into());
            args.push(file.as_raw_fd().to_string().into());
            args.push(dir.as_os_str().to_owned());
        }
        held.extend(sources);
        args.extend([
            "--ro-bind-fd".into(),
            command_file.as_raw_fd().to_string().into(),
            executable.as_os_str().to_owned(),
        ]);
        held.push(command_file);
        for (root, pinned) in workspace
            .writable_roots()
            .iter()
            .zip(workspace.pinned_writes())
        {
            let source = pinned.try_clone()?;
            let relative = root
                .strip_prefix(workspace.root())
                .map_err(|_| BwrapError::InvalidPath)?;
            let target = Path::new("/workspace").join(relative);
            args.extend([
                "--bind-fd".into(),
                source.as_raw_fd().to_string().into(),
                target.into_os_string(),
            ]);
            held.push(source);
        }
        let fixed_pins = held.len();
        mounts.append_bwrap(&mut args, &mut held)?;
        args.extend(["--chdir".into(), "/workspace".into()]);
        let env_start = args.len();
        for (key, value) in [
            ("HOME", "/workspace"),
            ("PATH", "/usr/bin:/bin"),
            ("LANG", "C.UTF-8"),
        ] {
            args.extend(["--setenv".into(), key.into(), value.into()]);
        }
        for (name, value) in mounts.environment() {
            args.extend(["--setenv".into(), name.into(), value.into()]);
        }
        args.push("--".into());
        let command_start = args.len();
        args.push(executable.as_os_str().to_owned());
        args.extend(arguments.iter().cloned());
        // Bind the host selection and the opened objects. Per-process FD numbers
        // are intentionally absent so a fresh owner can verify a sealed Job.
        let mut hash = Sha256::new();
        hash.update(b"aw-bwrap-plan-v1\0");
        hash.update([u8::from(workspace.network())]);
        let mut add_bytes = |bytes: &[u8]| {
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        };
        add_bytes(launcher.as_os_str().as_bytes());
        add_bytes(workspace.root().as_os_str().as_bytes());
        add_bytes(executable.as_os_str().as_bytes());
        add_bytes(&(runtime.len() as u64).to_le_bytes());
        for dir in runtime {
            add_bytes(dir.source.as_os_str().as_bytes());
            add_bytes(dir.destination.as_os_str().as_bytes());
        }
        add_bytes(&(workspace.writable_roots().len() as u64).to_le_bytes());
        for dir in workspace.writable_roots() {
            add_bytes(dir.as_os_str().as_bytes());
        }
        add_bytes(&(arguments.len() as u64).to_le_bytes());
        for arg in arguments {
            add_bytes(arg.as_bytes());
        }
        // Preserve the original binding for launchers without extra mounts.
        if !mounts.is_empty() {
            add_bytes(&mounts.runtime_binding()?);
        }
        for file in &held[..fixed_pins] {
            let metadata = file.metadata()?;
            hash.update(metadata.dev().to_le_bytes());
            hash.update(metadata.ino().to_le_bytes());
        }
        Ok(Self {
            held: held.into(),
            args,
            binding: hash.finalize().into(),
            command_start,
            env_start,
        })
    }
    /// Compare a current workspace directory with this plan's open workspace.
    pub fn matches_workspace(&self, path: &Path) -> Result<bool, BwrapError> {
        let current = pin(path, true)?.metadata()?;
        let captured = self.held[1].metadata()?;
        Ok(current.dev() == captured.dev() && current.ino() == captured.ino())
    }

    /// Stable selection and filesystem identities for a host-sealed Process.
    pub fn runtime_binding(&self) -> [u8; 32] {
        self.binding
    }

    pub fn arguments(&self) -> &[OsString] {
        &self.args
    }
    /// Build a command for the host's Process owner. It keeps every mount
    /// and executable descriptor pinned even if the plan is dropped before spawn.
    pub fn command(&self) -> Command {
        let mut command = self.launcher(false);
        command.args(&self.args);
        command
    }

    /// Pinned prefix, guest environment and argv. Keep guest variables out
    /// of the observer's loader; never parse a user argument as an option.
    pub fn command_parts(
        &self,
    ) -> (
        Command,
        impl Iterator<Item = (&OsString, &OsString)>,
        &[OsString],
    ) {
        let mut command = self.launcher(false);
        command.args(&self.args[..self.env_start]);
        let env = self.args[self.env_start..self.command_start - 1]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|triple| (&triple[1], &triple[2]));
        (command, env, &self.args[self.command_start..])
    }

    /// Only for a newly allocated human PTY with its own setsid + controlling
    /// slave. A second setsid inside Bubblewrap would discard job control.
    pub fn private_pty_command(&self) -> Command {
        let mut command = self.launcher(true);
        // Skip the launcher's --new-session, not identically spelled env values.
        let (options, args) = self.args.split_at(self.command_start);
        debug_assert_eq!(options[1], "--new-session");
        command
            .arg(&options[0])
            .args(&options[2..options.len() - 1]);
        // HOME must not turn a workspace .bashrc into an implicit command.
        command.args([
            "--dir",
            "/tmp/home",
            "--setenv",
            "HOME",
            "/tmp/home",
            "--setenv",
            "TERM",
            "xterm-256color",
            "--setenv",
            "COLORTERM",
            "truecolor",
            "--",
        ]);
        command.args(args);
        command
    }

    fn launcher(&self, private_pty: bool) -> Command {
        use std::os::unix::process::CommandExt;
        let pinned_exe = format!("/proc/self/fd/{}", self.held[0].as_raw_fd());
        let mut command = Command::new(pinned_exe);
        command.env_clear();
        let held = Arc::clone(&self.held);
        // The kernel resolves the native launcher before CLOEXEC closes its FD.
        // Only bind-fd operands must reach Bubblewrap. fcntl is async-signal-safe.
        unsafe {
            command.pre_exec(move || {
                // The portable PTY backend normally closes unrelated descriptors.
                // Here mark them CLOEXEC first, then expose only the pinned operands.
                if private_pty
                    && libc::syscall(
                        libc::SYS_close_range,
                        3u32,
                        u32::MAX,
                        libc::CLOSE_RANGE_CLOEXEC,
                    ) < 0
                {
                    return Err(std::io::Error::last_os_error());
                }
                for file in held.iter().skip(1) {
                    let fd = file.as_raw_fd();
                    let flags = libc::fcntl(fd, libc::F_GETFD);
                    if flags < 0 || libc::fcntl(fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        command
    }

    /// Spawn only after the original AW host journals Process ToolStarted and
    /// verifies the exact source/site/effect grant.
    pub fn spawn(&self) -> Result<BwrapChild, BwrapError> {
        let child = self.command().spawn()?;
        Ok(BwrapChild {
            child: Some(child),
            finished: false,
        })
    }
}

fn absolute_components(path: &Path) -> bool {
    path.is_absolute()
        && !path
            .components()
            .any(|component| matches!(component, Component::CurDir | Component::ParentDir))
}
pub(crate) fn pin(path: &Path, directory: bool) -> Result<File, BwrapError> {
    if !absolute_components(path) {
        return Err(BwrapError::InvalidPath);
    }
    let file = open_no_symlinks(
        path,
        libc::O_PATH | if directory { libc::O_DIRECTORY } else { 0 },
    )?;
    let metadata = file.metadata()?;
    if !(if directory {
        metadata.is_dir()
    } else {
        metadata.is_file()
    }) {
        return Err(BwrapError::InvalidPath);
    }
    Ok(file)
}

fn open_no_symlinks(path: &Path, flags: i32) -> std::io::Result<File> {
    let name = CString::new(path.as_os_str().as_bytes())?;
    #[repr(C)]
    struct OpenHow {
        flags: u64,
        mode: u64,
        resolve: u64,
    }
    // openat2 forbids symlinks anywhere in the path, not only the leaf.
    const RESOLVE_NO_SYMLINKS: u64 = 0x04;
    let how = OpenHow {
        flags: (libc::O_CLOEXEC | flags) as u64,
        mode: 0,
        resolve: RESOLVE_NO_SYMLINKS,
    };
    // SAFETY: valid NUL path and fixed-layout kernel input; returned FD is
    // checked and becomes an owned File exactly once.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            libc::AT_FDCWD,
            name.as_ptr(),
            &how as *const OpenHow,
            std::mem::size_of::<OpenHow>(),
        ) as i32
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(unsafe { File::from_raw_fd(fd) })
}
/// Descriptor-relative no-follow/openat2 below the approved runtime root.
fn pin_runtime_executable(runtime: &File, relative: &Path) -> Result<File, BwrapError> {
    if relative.as_os_str().is_empty()
        || relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                Component::CurDir | Component::ParentDir | Component::RootDir
            )
        })
    {
        return Err(BwrapError::InvalidRuntime);
    }
    let name =
        CString::new(relative.as_os_str().as_bytes()).map_err(|_| BwrapError::InvalidRuntime)?;
    #[repr(C)]
    struct OpenHow {
        flags: u64,
        mode: u64,
        resolve: u64,
    }
    const RESOLVE_BENEATH: u64 = 0x08;
    const RESOLVE_NO_SYMLINKS: u64 = 0x04;
    let how = OpenHow {
        flags: (libc::O_CLOEXEC | libc::O_PATH) as u64,
        mode: 0,
        resolve: RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS,
    };
    // SAFETY: pinned directory, NUL-terminated relative file name, and
    // fixed-layout kernel input. No fallback to unsafe path resolution.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            runtime.as_raw_fd(),
            name.as_ptr(),
            &how as *const OpenHow,
            std::mem::size_of::<OpenHow>(),
        ) as i32
    };
    if fd < 0 {
        return Err(BwrapError::InvalidRuntime);
    }
    let file = unsafe { File::from_raw_fd(fd) };
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
        return Err(BwrapError::InvalidRuntime);
    }
    Ok(file)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::SandboxPolicy;
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        sync::atomic::{AtomicU64, Ordering},
    };
    static SEQ: AtomicU64 = AtomicU64::new(1);
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!(
                "abird-bwrap-plan-{}-{}",
                std::process::id(),
                SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn dir(&self, name: &str) -> PathBuf {
            let p = self.0.join(name);
            fs::create_dir_all(&p).unwrap();
            p
        }
        fn launcher(&self) -> PathBuf {
            let p = self.0.join("bwrap");
            fs::write(&p, b"binary").unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o700)).unwrap();
            p
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn checked_wait_does_not_invent_success_on_launcher_failure() {
        let child = Command::new("sh").args(["-c", "exit 42"]).spawn().unwrap();
        let mut owned = BwrapChild {
            child: Some(child),
            finished: false,
        };
        assert!(matches!(
            owned.wait_success(),
            Err(BwrapError::SandboxExited(Some(42)))
        ));
        assert!(owned.finished);
    }
    #[test]
    fn dropping_child_reaps_after_asynchronous_kill() {
        use std::{process::Command, time::Duration};
        let child = Command::new("sh")
            .args(["-c", "exec sleep 30"])
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        drop(BwrapChild {
            child: Some(child),
            finished: false,
        });
        let mut reaped = false;
        for _ in 0..200 {
            // SAFETY: probing a PID does not consume its exit status or race
            // the detached reaper's waitpid.
            let rc = unsafe { libc::kill(pid, 0) };
            if rc == -1 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) {
                reaped = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(reaped, "child must disappear after the reaper's wait");
    }
    #[test]
    fn extra_directories_bind_the_effective_grant_and_original_object() {
        use crate::sandbox::{MountAccess::*, MountLayout, MountRequirement::*, SandboxMountSpec};
        let temp = Temp::new();
        let root = temp.dir("workspace");
        let runtime = temp.dir("runtime");
        let launcher = temp.launcher();
        fs::copy("/bin/sh", runtime.join("program")).unwrap();
        let policy = SandboxPolicy {
            root: &root,
            network: false,
            writable_roots: &[],
            allow_root_write: false,
        }
        .validate()
        .unwrap();
        let plan = |mounts: &PreparedMounts| {
            BwrapPlan::prepare_with_mounts(
                &launcher,
                &policy,
                &[RuntimeDirectory {
                    source: &runtime,
                    destination: Path::new("/bin"),
                }],
                Path::new("/bin/program"),
                &[],
                mounts,
            )
        };
        let layout = MountLayout::new(Path::new("/"));
        let mut spec = SandboxMountSpec {
            source: temp.0.join("cache"),
            target: "/data/a/b".into(),
            access: ReadWrite,
            requirement: Required,
            env: [("VALUE".into(), "--".into())].into(),
        };
        let prepare = |s: &SandboxMountSpec| {
            layout
                .prepare(vec![s.clone()], |m, _| Some(m.access), |_, _| panic!())
                .unwrap()
        };
        assert_eq!(
            layout
                .prepare(vec![spec.clone()], |_, _| Some(ReadWrite), |_, _| panic!())
                .unwrap_err()
                .kind,
            crate::sandbox::MountErrorKind::Unavailable
        );
        let absent = SandboxMountSpec {
            requirement: Optional,
            target: "/data/a".into(),
            ..spec.clone()
        };
        let mut skipped = 0;
        let empty = layout
            .prepare(
                vec![absent.clone()],
                |_, _| Some(ReadOnly),
                |_, _| skipped += 1,
            )
            .unwrap();
        assert!(empty.environment().next().is_none());
        assert_eq!(skipped, 1);
        let path = temp.dir("actual");
        spec.source = path.clone();
        let duplicate = layout
            .prepare(
                vec![absent.clone(), spec.clone(), spec.clone()],
                |m, _| Some(m.access),
                |_, _| {},
            )
            .unwrap_err();
        assert_eq!(
            duplicate.kind,
            crate::sandbox::MountErrorKind::DuplicateTarget
        );
        assert_eq!(duplicate.indices().collect::<Vec<_>>(), [2, 1]);
        let ro = layout
            .prepare(
                vec![absent, spec.clone()],
                |_, _| Some(ReadOnly),
                |_, _| skipped += 1,
            )
            .unwrap();
        assert_eq!(skipped, 2);
        assert_eq!(ro[0].spec().access, ReadOnly);
        let before = plan(&ro).unwrap();
        assert_ne!(
            before.runtime_binding(),
            plan(&prepare(&spec)).unwrap().runtime_binding()
        );
        spec.access = ReadOnly;
        assert_eq!(
            before.runtime_binding(),
            plan(&prepare(&spec)).unwrap().runtime_binding()
        );
        spec.env.insert("VALUE".into(), "--new-session".into());
        let changed = plan(&prepare(&spec)).unwrap();
        assert_ne!(before.runtime_binding(), changed.runtime_binding());
        for (prepared, value) in [(&before, "--"), (&changed, "--new-session")] {
            let command = prepared.private_pty_command();
            assert!(command
                .get_args()
                .collect::<Vec<_>>()
                .windows(3)
                .any(|args| args == ["--setenv", "VALUE", value]));
        }
        for path in [
            "/workspace/x",
            "/bin/child",
            "/tmp/a",
            "/proc/mount",
            "/dev/x",
        ] {
            let bad = SandboxMountSpec {
                target: path.into(),
                ..spec.clone()
            };
            assert!(matches!(
                plan(&prepare(&bad)),
                Err(BwrapError::ConflictingMounts)
            ));
        }
        fs::rename(&path, temp.0.join("old")).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(!ro[0].source_matches().unwrap());
        let after = plan(&ro).unwrap();
        assert_eq!(before.runtime_binding(), after.runtime_binding());
        assert_eq!(
            after.held.last().unwrap().metadata().unwrap().ino(),
            fs::metadata(temp.0.join("old")).unwrap().ino()
        );
        spec.env.insert("VALUE".into(), "--".into());
        assert_ne!(
            before.runtime_binding(),
            plan(&prepare(&spec)).unwrap().runtime_binding()
        );
    }

    #[test]
    fn bwrap_plan_has_no_ambient_root_mount_or_network_grant() {
        let temp = Temp::new();
        let root = temp.dir("workspace");
        let write = temp.dir("workspace/src");
        let runtime = temp.dir("runtime");
        fs::create_dir_all(runtime.join("bin")).unwrap();
        let executable_file = runtime.join("bin/echo");
        fs::write(&executable_file, b"trusted-host-executable").unwrap();
        fs::set_permissions(&executable_file, fs::Permissions::from_mode(0o700)).unwrap();
        let executable = Path::new("/usr/bin/echo");
        let checked = SandboxPolicy {
            root: &root,
            network: false,
            writable_roots: &[write.as_path()],
            allow_root_write: false,
        }
        .validate()
        .unwrap();
        let args = [OsString::from("--model-controlled-argument")];
        let plan = BwrapPlan::prepare(
            &temp.launcher(),
            &checked,
            &[RuntimeDirectory {
                source: &runtime,
                destination: Path::new("/usr"),
            }],
            executable,
            &args,
        )
        .unwrap();
        let argv = plan
            .arguments()
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert!(argv.contains(&"--unshare-all".into()));
        assert!(argv.contains(&"--disable-userns".into()));
        assert!(!argv.contains(&"--share-net".into()));
        assert!(argv.contains(&"--ro-bind-fd".into()));
        assert!(argv.contains(&"--bind-fd".into()));
        assert!(!argv
            .windows(2)
            .any(|pair| pair[0] == "--ro-bind" && pair[1] == "/"));
        let separator = argv.iter().position(|s| s == "--").unwrap();
        assert_eq!(argv[separator + 1], "/usr/bin/echo");
        assert_eq!(argv[separator + 2], "--model-controlled-argument");
        assert!(plan.matches_workspace(&root).unwrap());
        fs::rename(&root, temp.0.join("original-workspace")).unwrap();
        fs::create_dir(&root).unwrap();
        assert!(!plan.matches_workspace(&root).unwrap());
    }
    #[test]
    fn prepared_command_keeps_original_descriptors_after_plan_drop() {
        use std::os::unix::{fs::MetadataExt, process::CommandExt};
        let temp = Temp::new();
        let root = temp.dir("workspace");
        let write = temp.dir("workspace/src");
        let original = fs::metadata(&write).unwrap().ino();
        let checked = SandboxPolicy {
            root: &root,
            network: false,
            writable_roots: &[write.as_path()],
            allow_root_write: false,
        }
        .validate()
        .unwrap();
        fs::rename(&write, root.join("old_src")).unwrap();
        fs::create_dir(&write).unwrap();
        assert_ne!(original, fs::metadata(&write).unwrap().ino());
        let runtime = temp.dir("runtime");
        fs::create_dir_all(runtime.join("bin")).unwrap();
        let executable_file = runtime.join("bin/hello");
        fs::write(&executable_file, b"trusted").unwrap();
        fs::set_permissions(&executable_file, fs::Permissions::from_mode(0o700)).unwrap();
        // A native launcher lets us inspect the actual exec boundary without namespaces.
        let launcher = temp.0.join("launcher");
        fs::copy("/bin/sh", &launcher).unwrap();
        let mut plan = BwrapPlan::prepare(
            &launcher,
            &checked,
            &[RuntimeDirectory {
                source: &runtime,
                destination: Path::new("/runtime"),
            }],
            Path::new("/runtime/bin/hello"),
            &[],
        )
        .unwrap();
        let args = plan
            .arguments()
            .iter()
            .map(|value| value.to_string_lossy())
            .collect::<Vec<_>>();
        assert!(args.iter().any(|arg| arg == "--unshare-user"));
        let fd = args
            .windows(3)
            .find(|parts| parts[0] == "--bind-fd" && parts[2] == "/workspace/src")
            .unwrap()[1]
            .parse::<i32>()
            .unwrap();
        let launcher_fd = plan.held[0].as_raw_fd();
        plan.args = vec![
            "-c".into(),
            format!(
                r#"[ /proc/self/fd/{fd} -ef "$1" ] && [ ! /proc/self/fd/{launcher_fd} -ef /proc/self/exe ] && exit 42
exit 1"#
            )
            .into(),
            "sh".into(),
            root.join("old_src").into_os_string(),
        ];
        let mut command = plan.command();
        command.arg0("sh");
        drop(plan);
        drop(checked);
        fs::remove_file(launcher).unwrap();
        assert_eq!(command.status().unwrap().code(), Some(42));
    }
    #[test]
    fn runtime_executable_must_exist_and_not_be_a_symlink() {
        use std::os::unix::fs::symlink;
        let temp = Temp::new();
        let root = temp.dir("workspace");
        let runtime = temp.dir("runtime");
        fs::create_dir_all(runtime.join("bin")).unwrap();
        fs::write(runtime.join("bin/original"), b"original").unwrap();
        fs::set_permissions(
            runtime.join("bin/original"),
            fs::Permissions::from_mode(0o700),
        )
        .unwrap();
        symlink("original", runtime.join("bin/alias")).unwrap();
        let checked = SandboxPolicy {
            root: &root,
            network: false,
            writable_roots: &[],
            allow_root_write: false,
        }
        .validate()
        .unwrap();
        for executable in ["/runtime/bin/missing", "/runtime/bin/alias"] {
            let result = BwrapPlan::prepare(
                &temp.launcher(),
                &checked,
                &[RuntimeDirectory {
                    source: &runtime,
                    destination: Path::new("/runtime"),
                }],
                Path::new(executable),
                &[],
            );
            assert!(matches!(result, Err(BwrapError::InvalidRuntime)));
        }
    }
    #[test]
    fn host_root_cannot_be_aliased_as_a_runtime_mount() {
        let temp = Temp::new();
        let root = temp.dir("workspace");
        let checked = SandboxPolicy {
            root: &root,
            network: false,
            writable_roots: &[],
            allow_root_write: false,
        }
        .validate()
        .unwrap();
        let launcher = temp.launcher();
        let bad = BwrapPlan::prepare(
            &launcher,
            &checked,
            &[RuntimeDirectory {
                source: Path::new("/"),
                destination: Path::new("/runtime"),
            }],
            Path::new("/runtime/bin/sh"),
            &[],
        );
        assert!(matches!(bad, Err(BwrapError::InvalidRuntime)));
    }
    #[test]
    fn refuses_unmounted_program_and_overlapping_runtime_mounts() {
        let temp = Temp::new();
        let root = temp.dir("workspace");
        let runtime = temp.dir("runtime");
        let checked = SandboxPolicy {
            root: &root,
            network: false,
            writable_roots: &[],
            allow_root_write: false,
        }
        .validate()
        .unwrap();
        let launcher = temp.launcher();
        let denied = BwrapPlan::prepare(
            &launcher,
            &checked,
            &[RuntimeDirectory {
                source: &runtime,
                destination: Path::new("/usr"),
            }],
            Path::new("/etc/passwd"),
            &[],
        );
        assert!(matches!(denied, Err(BwrapError::ProgramNotMounted)));
        let runtime2 = temp.dir("runtime2");
        let overlapping = BwrapPlan::prepare(
            &launcher,
            &checked,
            &[
                RuntimeDirectory {
                    source: &runtime,
                    destination: Path::new("/usr"),
                },
                RuntimeDirectory {
                    source: &runtime2,
                    destination: Path::new("/usr/bin"),
                },
            ],
            Path::new("/usr/bin/echo"),
            &[],
        );
        assert!(matches!(overlapping, Err(BwrapError::ConflictingMounts)));
    }
}
