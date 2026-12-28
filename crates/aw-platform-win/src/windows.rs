use std::{
    borrow::Cow,
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::Path,
    process::{Child, Command, ExitStatus},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, DuplicateHandle, LocalFree, DUPLICATE_SAME_ACCESS, HANDLE},
    Security::{
        Authorization::ConvertSidToStringSidW, GetTokenInformation, TokenUser, TOKEN_QUERY,
        TOKEN_USER,
    },
    Storage::FileSystem::{
        GetFileInformationByHandle, MoveFileExW, BY_HANDLE_FILE_INFORMATION,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, MOVEFILE_REPLACE_EXISTING,
        MOVEFILE_WRITE_THROUGH,
    },
    System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, TerminateProcess, PROCESS_TERMINATE,
    },
};

pub use aw_tools_fs_win::scoped_fs;

pub const FAMILY: &str = "windows";

pub fn local_hostname() -> Option<OsString> {
    use windows_sys::Win32::System::SystemInformation::{
        ComputerNameDnsHostname, GetComputerNameExW,
    };
    let mut name = [0u16; 256];
    let mut len = name.len() as u32;
    // SAFETY: len is the buffer capacity in UTF-16 units; success excludes the terminator.
    if unsafe { GetComputerNameExW(ComputerNameDnsHostname, name.as_mut_ptr(), &mut len) } == 0 {
        return None;
    }
    Some(OsString::from_wide(&name[..len as usize]))
}

/// Windows process exits have no Unix signal termination field.
pub fn exit_signal(_status: &ExitStatus) -> Option<i32> {
    None
}

/// Windows process exits have no Unix signal-name namespace.
pub const fn signal_name(_number: i32) -> Option<&'static str> {
    None
}

/// An observed directory identity, retained without denying external renames.
/// Identity validation does not lock a later pathname-based operation.
#[derive(Debug)]
pub struct DirectoryIdentity(File);
impl DirectoryIdentity {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .access_mode(0)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let metadata = file.metadata()?;
        if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "directory identity requires a directory without a reparse point",
            ));
        }
        Ok(Self(file))
    }

    /// Local filesystem identity, not a cross-machine resource identifier.
    pub fn identity(&self) -> io::Result<(u64, u64)> {
        file_identity(&self.0)
    }

    pub fn is_current(&self, path: &Path) -> io::Result<bool> {
        let current = Self::open(path)?;
        Ok(self.identity()? == current.identity()?)
    }
}

/// An observed regular-file identity, retained without locking its pathname.
/// Reparse points are refused so a configured interpreter cannot silently
/// change object identity behind an alias.
#[derive(Debug)]
pub struct FileIdentity(File);
impl FileIdentity {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .access_mode(0)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "file identity requires a regular file without a reparse point",
            ));
        }
        Ok(Self(file))
    }

    pub fn identity(&self) -> io::Result<(u64, u64)> {
        file_identity(&self.0)
    }

    pub fn is_current(&self, path: &Path) -> io::Result<bool> {
        let current = Self::open(path)?;
        Ok(self.identity()? == current.identity()?)
    }
}

fn file_identity(file: &File) -> io::Result<(u64, u64)> {
    // SAFETY: file owns a valid handle and info is writable.
    unsafe {
        let mut info = std::mem::zeroed::<BY_HANDLE_FILE_INFORMATION>();
        if GetFileInformationByHandle(file.as_raw_handle() as HANDLE, &mut info) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((
            u64::from(info.dwVolumeSerialNumber),
            (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        ))
    }
}

fn win_error() -> io::Error {
    io::Error::last_os_error()
}

pub fn local_principal() -> io::Result<String> {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(win_error());
        }
        struct Token(HANDLE);
        impl Drop for Token {
            fn drop(&mut self) {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
        let token = Token(token);
        let mut needed = 0u32;
        let _ = GetTokenInformation(token.0, TokenUser, std::ptr::null_mut(), 0, &mut needed);
        if needed == 0 || needed > 64 * 1024 {
            return Err(win_error());
        }
        let mut buffer = vec![0u8; needed as usize];
        if GetTokenInformation(
            token.0,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        ) == 0
        {
            return Err(win_error());
        }
        let user = &*(buffer.as_ptr().cast::<TOKEN_USER>());
        let mut wide = std::ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut wide) == 0 || wide.is_null() {
            return Err(win_error());
        }
        struct Local(*mut u16);
        impl Drop for Local {
            fn drop(&mut self) {
                unsafe {
                    LocalFree(self.0.cast());
                }
            }
        }
        let wide = Local(wide);
        let mut len = 0usize;
        while *wide.0.add(len) != 0 {
            len += 1;
            if len > 256 {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "SID too long"));
            }
        }
        let sid = String::from_utf16(std::slice::from_raw_parts(wide.0, len))
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid SID"))?;
        Ok(format!("windows:{sid}"))
    }
}

pub fn effective_uid() -> Option<u32> {
    None
}

pub fn null_device() -> &'static str {
    "NUL"
}

pub fn os_string_from_bytes(bytes: Vec<u8>) -> io::Result<OsString> {
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Git path is not UTF-8"))?;
    Ok(OsString::from(text))
}

pub fn os_str_bytes(value: &OsStr) -> io::Result<Cow<'_, [u8]>> {
    let text = value
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "path is not Unicode"))?;
    Ok(Cow::Owned(text.as_bytes().to_vec()))
}

pub fn configure_child_group(_command: &mut Command) {
    // Higher-level process wrappers own timeout/kill semantics. Windows job
    // object ownership can be added here without changing callers.
}

/// Managed native-tool processes differ from Git/helper processes: the
/// caller will attach an OS Job Object before allowing any command to run.
pub const MANAGED_TERMINATION_EXIT_CODE: u32 = 0xD071_1A7E;

pub fn configure_managed_process(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;
    use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};
    command.creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW);
}

/// Whether a waited Windows exit carries the private marker used by the owned
/// Job Object termination path. Ordinary command exits remain independent.
pub fn stop_exit_matches(status: &ExitStatus, _force: bool) -> bool {
    status.code() == Some(MANAGED_TERMINATION_EXIT_CODE as i32)
}

/// Resume only the suspended primary thread after the child is job-bound.
fn resume_managed_process(pid: u32) -> io::Result<()> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
        },
        Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME},
    };
    // SAFETY: TH32CS_SNAPTHREAD requests a read-only kernel snapshot.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot.is_null() || snapshot as isize == -1 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the returned snapshot is owned until this function exits.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry = THREADENTRY32 {
        dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
        // SAFETY: Windows defines remaining fields as zero-initialized.
        ..unsafe { std::mem::zeroed() }
    };
    // SAFETY: a live snapshot and a correctly sized writable entry.
    let mut found = unsafe { Thread32First(snapshot.as_raw_handle(), &mut entry) } != 0;
    while found {
        if entry.th32OwnerProcessID == pid {
            // SAFETY: the ID comes from the system thread snapshot.
            let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
            if thread.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: OpenThread returned an owned handle.
            let thread = unsafe { OwnedHandle::from_raw_handle(thread) };
            // SAFETY: no child user code has run yet; resume its primary thread.
            if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
                return Err(io::Error::last_os_error());
            }
            return Ok(());
        }
        // SAFETY: the snapshot and entry remain valid.
        found = unsafe { Thread32Next(snapshot.as_raw_handle(), &mut entry) } != 0;
    }
    Err(io::Error::other(
        "cannot find suspended child primary thread",
    ))
}

/// Own the entire descendant Job Object of one specific child process.
/// Dropping/terminating it cannot signal an unrelated reused PID.
pub struct DirectScope {
    job: std::os::windows::io::OwnedHandle,
    leader: std::os::windows::io::OwnedHandle,
    active: bool,
}
impl DirectScope {
    pub fn attach(pid: u32, child_handle: std::os::windows::io::RawHandle) -> io::Result<Self> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};

        let current = unsafe { GetCurrentProcess() };
        let mut leader = std::ptr::null_mut();
        // SAFETY: duplicate the live child process handle into this process so
        // readiness remains bound to the exact leader independently of Child.
        if unsafe {
            DuplicateHandle(
                current,
                child_handle,
                current,
                &mut leader,
                0,
                0,
                DUPLICATE_SAME_ACCESS,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: DuplicateHandle returned a fresh owned process handle.
        let leader = unsafe { OwnedHandle::from_raw_handle(leader) };

        // SAFETY: null security/name create a fresh private unnamed job.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: ownership of a successfully created Windows handle.
        let job = unsafe { OwnedHandle::from_raw_handle(handle) };
        // SAFETY: both job and child process handles remain valid.
        if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child_handle) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let scope = Self {
            job,
            leader,
            active: true,
        };
        // On failure, the direct scope kills the still-suspended process group.
        resume_managed_process(pid)?;
        Ok(scope)
    }

    /// Has the exact main command become terminal without consuming Child wait state?
    pub fn ready(&self) -> io::Result<bool> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::{WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT};
        use windows_sys::Win32::System::Threading::WaitForSingleObject;
        // SAFETY: leader is an owned duplicate of the exact child process handle.
        match unsafe { WaitForSingleObject(self.leader.as_raw_handle(), 0) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            WAIT_FAILED => Err(io::Error::last_os_error()),
            _ => Err(io::Error::other("unexpected child wait result")),
        }
    }

    /// Observe whether live work remains in the owned Job Object after the
    /// waited command is terminal.
    ///
    /// `Ok(true)` proves at least one active remaining member, `Ok(false)` proves
    /// none remains, and `Err` leaves the result unknown.
    pub fn observe(&self) -> io::Result<bool> {
        if !self.active {
            return Ok(false);
        }
        self.has_active_members()
    }

    /// An empty private Job (no breakaway or external admissions) cannot
    /// become occupied again. Query the kernel even after a stop attempt.
    pub fn permanently_quiescent(&self) -> bool {
        matches!(self.has_active_members(), Ok(false))
    }

    fn has_active_members(&self) -> io::Result<bool> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::{
            JobObjectBasicAccountingInformation, QueryInformationJobObject,
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        };
        let mut accounting = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: the Job Object is owned by this scope and the output struct
        // matches the requested information class.
        if unsafe {
            QueryInformationJobObject(
                self.job.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                (&raw mut accounting).cast(),
                std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(accounting.ActiveProcesses != 0)
    }

    /// Final leader fallback using the same private marker as Job termination.
    pub fn kill_leader(&self) -> io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: leader is our owned duplicate of the exact managed child.
        if unsafe { TerminateProcess(self.leader.as_raw_handle(), MANAGED_TERMINATION_EXIT_CODE) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Windows has no portable graceful Job-wide stop primitive.
    pub fn graceful(&self) -> io::Result<bool> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Windows process-scope grace unsupported",
        ))
    }

    /// Final bounded force-stop of the owned Job Object.
    ///
    /// `Ok(true)` proves a live member was terminated, `Ok(false)` proves the
    /// Job was already empty, and `Err` leaves the factual result unknown. A
    /// failed first termination is retried once immediately; afterward the
    /// scope is inert so no later retry can target a different lifetime.
    pub fn terminate(&mut self) -> io::Result<bool> {
        self.terminate_observed()?
    }

    /// Outer failure: termination failed. Inner failure: membership unknown.
    pub fn terminate_observed(&mut self) -> io::Result<io::Result<bool>> {
        if !self.active {
            return Ok(Ok(false));
        }
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::TerminateJobObject;

        let observed = self.observe();
        if matches!(observed, Ok(false)) {
            self.active = false;
            return Ok(Ok(false));
        }

        // Keep cleanup fail-safe even when membership observation is unknown.
        // Retry one failed Job termination immediately while the owned Job
        // handle is still exact, then finalize this scope regardless.
        let terminate = || {
            // SAFETY: the Job Object belongs exclusively to this invocation.
            if unsafe {
                TerminateJobObject(self.job.as_raw_handle(), MANAGED_TERMINATION_EXIT_CODE)
            } == 0
            {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        };
        let first = terminate();
        let terminated = if first.is_err() { terminate() } else { first };
        self.active = false;
        terminated?;
        Ok(observed.map(|_| true))
    }
}
impl Drop for DirectScope {
    fn drop(&mut self) {
        if self.active {
            let _ = self.terminate();
        }
    }
}

#[cfg(test)]
mod direct_scope_tests {
    use super::*;
    use std::os::windows::io::AsRawHandle;

    #[test]
    fn suspended_child_can_only_run_after_job_attachment() {
        let system_root =
            std::env::var_os("SystemRoot").expect("Windows runner must have a SystemRoot");
        let program = Path::new(&system_root).join("System32").join("cmd.exe");
        let mut command = Command::new(program);
        configure_managed_process(&mut command);
        command.arg("/C").arg("exit /B 0");
        let mut child = command.spawn().expect("suspended child");
        let job = DirectScope::attach(child.id(), child.as_raw_handle())
            .expect("attach and resume only after Job Object membership");
        let status = child.wait().expect("child wait");
        assert!(status.success());
        assert_eq!(exit_signal(&status), None);
        drop(job);
    }

    #[test]
    fn managed_job_distinguishes_live_and_empty_membership() {
        let system_root =
            std::env::var_os("SystemRoot").expect("Windows runner must have a SystemRoot");
        let program = Path::new(&system_root).join("System32").join("cmd.exe");

        let mut live = Command::new(&program);
        configure_managed_process(&mut live);
        live.arg("/C").arg("ping -n 30 127.0.0.1 >NUL");
        let mut child = live.spawn().expect("suspended live child");
        let mut scope =
            DirectScope::attach(child.id(), child.as_raw_handle()).expect("attach live child");
        assert!(!scope.permanently_quiescent());
        assert!(scope.terminate().expect("terminate live job"));
        assert!(!scope.terminate().expect("scope already finalized"));
        let _ = child.wait().expect("reap terminated child");

        let mut short = Command::new(program);
        configure_managed_process(&mut short);
        short.arg("/C").arg("exit /B 0");
        let mut child = short.spawn().expect("suspended short child");
        let mut scope =
            DirectScope::attach(child.id(), child.as_raw_handle()).expect("attach short child");
        assert!(child.wait().expect("reap short child").success());
        assert!(!scope.terminate().expect("empty job"));
        assert!(!scope.terminate().expect("scope already finalized"));
        assert!(scope.permanently_quiescent());
    }
}

pub fn kill_process_group(pid: u32) {
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !handle.is_null() {
            let _ = TerminateProcess(handle, 1);
            CloseHandle(handle);
        }
    }
}

pub fn terminate_child_tree(child: &mut Child) -> io::Result<()> {
    unsafe {
        if TerminateProcess(child.as_raw_handle() as HANDLE, 1) == 0 {
            return child.kill();
        }
    }
    Ok(())
}

/// Owner-only ACL validation is intentionally not approximated with readonly or
/// hidden attributes. Authority-bearing durable stores remain disabled until the
/// Windows backend installs and validates a current-user-only DACL.
pub fn validate_private_dir(_path: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "secure private directory ACL validation is not implemented on Windows",
    ))
}

pub fn ensure_private_dir(_path: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "secure private directory ACL validation is not implemented on Windows",
    ))
}
pub fn open_private_new(_path: &Path) -> io::Result<File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "secure private file ACL validation is not implemented on Windows",
    ))
}
pub fn open_private_existing(_path: &Path, _write: bool) -> io::Result<File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "secure private file ACL validation is not implemented on Windows",
    ))
}
pub fn open_private_rw_create(_path: &Path) -> io::Result<File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "secure private file ACL validation is not implemented on Windows",
    ))
}
pub fn validate_private_file(_file: &File) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "secure private file ACL validation is not implemented on Windows",
    ))
}
pub fn sync_parent(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// Open/create a stable advisory-lock file for non-secret user metadata.
pub fn open_user_metadata_lock(path: &Path) -> io::Result<File> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing parent"))?;
    fs::create_dir_all(parent)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    if file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "metadata lock may not be a reparse point",
        ));
    }
    Ok(file)
}

/// Atomically publish non-secret user metadata next to its destination.
/// This intentionally does not claim SecretStore-grade owner-only ACL custody;
/// provider config contains references/metadata, never credential values.
pub fn atomic_write_user_metadata(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static NONCE: AtomicU64 = AtomicU64::new(1);
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing parent"))?;
    fs::create_dir_all(parent)?;

    let mut opened = None;
    for _ in 0..16 {
        let nonce = NONCE.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("tmp-{}-{nonce}", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => {
                opened = Some((tmp, file));
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    let (tmp, mut file) = opened.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::AlreadyExists,
            "cannot allocate temporary metadata file",
        )
    })?;

    let result = (|| -> io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        let source: Vec<u16> = tmp.as_os_str().encode_wide().chain(Some(0)).collect();
        let destination: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: both UTF-16 buffers are NUL-terminated and remain alive for
        // the duration of MoveFileExW.
        if unsafe {
            MoveFileExW(
                source.as_ptr(),
                destination.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            return Err(win_error());
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

pub fn path_is_link_like(path: &Path) -> io::Result<bool> {
    Ok(std::fs::symlink_metadata(path)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
}

pub fn open_nofollow_read(path: &Path) -> io::Result<File> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    if file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "reparse-point file refused",
        ));
    }
    Ok(file)
}

pub fn file_link_count(file: &File) -> io::Result<u64> {
    unsafe {
        let mut info = std::mem::zeroed::<BY_HANDLE_FILE_INFORMATION>();
        if GetFileInformationByHandle(file.as_raw_handle() as HANDLE, &mut info) == 0 {
            return Err(win_error());
        }
        Ok(u64::from(info.nNumberOfLinks))
    }
}

pub fn trusted_direct_filesystem_supported(_path: &Path) -> io::Result<bool> {
    Ok(false)
}

pub fn secure_private_files_supported() -> bool {
    false
}

#[cfg(test)]
mod directory_identity_tests {
    use super::*;
    use std::path::PathBuf;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let nonce = NEXT.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "aw-directory-identity-{}-{stamp}-{nonce}",
                std::process::id()
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn opened_directory_identity_survives_ordinary_child_changes() {
        let fixture = Fixture::new();
        let directory = fixture.0.join("directory");
        fs::create_dir(&directory).unwrap();
        let identity = DirectoryIdentity::open(&directory).unwrap();
        assert!(identity.is_current(&directory).unwrap());
        fs::write(directory.join("child"), b"first").unwrap();
        fs::write(directory.join("child"), b"second").unwrap();
        assert!(identity.is_current(&directory).unwrap());
        assert!(DirectoryIdentity::open(&directory.join("child")).is_err());
    }

    #[test]
    fn observed_identity_allows_rename_and_rejects_same_path_replacement() {
        let fixture = Fixture::new();
        let original = fixture.0.join("directory");
        let moved = fixture.0.join("retained");
        fs::create_dir(&original).unwrap();
        let identity = DirectoryIdentity::open(&original).unwrap();
        fs::rename(&original, &moved).unwrap();
        fs::create_dir(&original).unwrap();
        assert!(!identity.is_current(&original).unwrap());
        assert!(identity.is_current(&moved).unwrap());
        assert!(DirectoryIdentity::open(&original)
            .unwrap()
            .is_current(&original)
            .unwrap());
    }
}
