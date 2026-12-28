//! Anonymous Linux child capabilities and sealed executable images.
use std::{
    fs::File,
    io::{self, Seek, Write},
    net::Shutdown,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::{net::UnixStream, process::CommandExt},
    },
    process::Command,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadCapabilityKind {
    SealedFile,
    OneShotSocket,
}

fn memfd(name: &std::ffi::CStr, mode: libc::c_uint) -> io::Result<File> {
    let flags = libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING | mode;
    // SAFETY: name is NUL-terminated. Success returns a fresh owned fd.
    let fd = unsafe { libc::memfd_create(name.as_ptr(), flags) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful memfd_create returned a fresh owned fd.
    Ok(unsafe { File::from_raw_fd(fd) })
}

/// Create an anonymous executable image. Populate and seal before use.
/// Only kernels predating MFD_EXEC need the legacy flag set; policy errors
/// propagate. Projected data always requires MFD_NOEXEC_SEAL instead.
pub fn executable_memfd() -> io::Result<File> {
    use std::os::unix::fs::PermissionsExt;
    let name = c"aw-executable";
    let file = match memfd(name, libc::MFD_EXEC) {
        Err(e) if e.raw_os_error() == Some(libc::EINVAL) => memfd(name, 0)?,
        other => other?,
    };
    file.set_permissions(std::fs::Permissions::from_mode(0o500))?;
    Ok(file)
}

/// Rewind and permanently seal the file's contents and length.
pub fn seal_memfd(file: &mut File) -> io::Result<()> {
    file.rewind()?;
    let seals = libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;
    // SAFETY: fcntl operates on a live descriptor with an integer argument.
    if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_ADD_SEALS, seals) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn sealed_file(mut file: File, bytes: &[u8]) -> io::Result<OwnedFd> {
    file.write_all(bytes)?;
    seal_memfd(&mut file)?;
    Ok(file.into())
}

fn one_shot_socket(bytes: &[u8]) -> io::Result<OwnedFd> {
    let (mut producer, consumer) = UnixStream::pair()?;
    // Never block the shared spawn lane waiting for an unlaunched reader.
    producer.set_nonblocking(true)?;
    consumer.shutdown(Shutdown::Write)?;
    producer.write_all(bytes)?;
    producer.shutdown(Shutdown::Write)?;
    // No live host endpoint survives preparation. Read queued bytes then
    // EOF; this is not a general request/response signing service.
    drop(producer);
    Ok(consumer.into())
}

/// Install one anonymous capability in the actual child at exec. The
/// returned locator is either /proc/self/fd/N (file) or decimal N (socket),
/// not an arbitrary mount or filesystem path. The caller must use a
/// reviewed consumer, provide the required procfs view for files, exclude
/// unauthorized readers, and prove permanent descendant quiescence.
/// The Command owns its parent descriptor until it is dropped; the parent
/// descriptor always remains close-on-exec, including concurrent spawns.
/// Only the exact child copy becomes inheritable in pre_exec.
pub fn install_child_read_capability(
    command: &mut Command,
    kind: ReadCapabilityKind,
    bytes: &[u8],
) -> io::Result<String> {
    if bytes.is_empty() || bytes.len() > 64 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid Process capability size",
        ));
    }
    let original = match kind {
        ReadCapabilityKind::SealedFile => {
            sealed_file(memfd(c"aw-process-input", libc::MFD_NOEXEC_SEAL)?, bytes)?
        }
        ReadCapabilityKind::OneShotSocket => one_shot_socket(bytes)?,
    };
    let fd = install_child_fd(command, original)?;
    Ok(match kind {
        ReadCapabilityKind::SealedFile => format!("/proc/self/fd/{fd}"),
        ReadCapabilityKind::OneShotSocket => fd.to_string(),
    })
}

/// Connected anonymous request/reply socket. Only the exact child gets
/// the peer descriptor; the host endpoint is nonblocking and CLOEXEC.
pub fn install_child_request_socket(command: &mut Command) -> io::Result<(String, UnixStream)> {
    let (host, child) = UnixStream::pair()?;
    host.set_nonblocking(true)?;
    let fd = install_child_fd(command, child.into())?;
    Ok((fd.to_string(), host))
}

fn install_child_fd(command: &mut Command, original: OwnedFd) -> io::Result<i32> {
    // Ensure it cannot collide with stdin/out/err even in a host with
    // closed standard descriptors. The kernel selects an unoccupied fd.
    // SAFETY: original is a live owned descriptor, dup creates a new one.
    let fd = unsafe { libc::fcntl(original.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 3) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful dup returned a fresh owned descriptor.
    let owned = unsafe { OwnedFd::from_raw_fd(fd) };
    drop(original);
    // SAFETY: capture the actual owned descriptor for the command's
    // lifetime. Only async-signal-safe fcntl calls in the forked child;
    // no allocation, locks, environment mutation, or parent FD mutation.
    unsafe {
        command.pre_exec(move || {
            let fd = owned.as_raw_fd();
            let flags = libc::fcntl(fd, libc::F_GETFD);
            if flags < 0 || libc::fcntl(fd, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok(fd)
}

#[cfg(feature = "bubblewrap")]
const OBSERVER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/observe-shell"));

#[cfg(feature = "bubblewrap")]
pub fn observer_binding() -> [u8; 32] {
    use sha2::{Digest, Sha256};
    static BINDING: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    *BINDING.get_or_init(|| Sha256::digest(OBSERVER).into())
}

/// Place the sealed witness at the end of a trusted Bubblewrap option prefix.
/// The command owns both child FDs, with no ambient inheritance.
#[cfg(feature = "bubblewrap")]
pub fn install_command_observer(
    command: &mut Command,
) -> io::Result<std::os::unix::net::UnixDatagram> {
    use std::{os::unix::net::UnixDatagram, sync::OnceLock};
    static IMAGE: OnceLock<OwnedFd> = OnceLock::new();
    if IMAGE.get().is_none() {
        let _ = IMAGE.set(sealed_file(executable_memfd()?, OBSERVER)?);
    }
    let image = install_child_fd(
        command,
        IMAGE.get().expect("observer initialized").try_clone()?,
    )?;
    let (host, witness) = UnixDatagram::pair()?;
    host.set_nonblocking(true)?;
    let report = install_child_fd(command, witness.into())?;
    command
        .args(["--clearenv", "--"])
        .arg(format!("/proc/self/fd/{image}"))
        .arg(image.to_string())
        .arg(report.to_string());
    Ok(host)
}
