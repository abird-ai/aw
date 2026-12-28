//! Private Bubblewrap command witness. PID 1 still owns namespace teardown.
//! Adapted from Dotlink v0.17.9 support/observe_shell.rs.
mod process_observation;
use std::os::unix::process::ExitStatusExt;
use std::{
    env,
    ffi::OsStr,
    io,
    os::{
        fd::{FromRawFd, OwnedFd},
        unix::net::UnixDatagram,
    },
    process::Command,
};

fn fd(arg: Option<&OsStr>) -> io::Result<i32> {
    arg.and_then(OsStr::to_str)
        .and_then(|s| s.parse().ok())
        .filter(|&n| n > 2)
        .ok_or(io::ErrorKind::InvalidInput.into())
}

fn run() -> io::Result<u8> {
    let mut args = env::args_os().skip(1);
    let image = fd(args.next().as_deref())?;
    let channel = fd(args.next().as_deref())?;
    if image == channel {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // SAFETY: the launcher passes these two distinct, owned descriptors. Close
    // the image and retain only a CLOEXEC duplicate of the private report socket.
    unsafe {
        drop(OwnedFd::from_raw_fd(image));
    }
    // SAFETY: channel is the inherited endpoint of the launcher's socket pair.
    let report = unsafe { UnixDatagram::from_raw_fd(channel) }.try_clone()?;
    // Don't allow the inner shell to reopen our report descriptor through /proc.
    unsafe extern "C" {
        fn prctl(option: i32, ...) -> i32;
    }
    const PR_SET_DUMPABLE: i32 = 4;
    if unsafe { prctl(PR_SET_DUMPABLE, 0usize, 0usize, 0usize, 0usize) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut vars = Vec::new();
    loop {
        let flag = args.next().ok_or(io::ErrorKind::InvalidInput)?;
        if flag == "--" {
            break;
        }
        if flag != "--setenv" {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        vars.push((
            args.next().ok_or(io::ErrorKind::InvalidInput)?,
            args.next().ok_or(io::ErrorKind::InvalidInput)?,
        ));
    }
    let shell = args.next().ok_or(io::ErrorKind::InvalidInput)?;
    let status = Command::new(shell)
        .env_clear()
        .envs(vars)
        .args(args)
        .status()?;
    // Publish the command's ending before scanning /proc. A deadline may
    // terminate the launcher at either point; neither send changes its exit code.
    let (kind, value, code) = match status.code() {
        Some(code) => (b'E', code as u8, code as u8),
        None => {
            let signal = status.signal().ok_or(io::ErrorKind::InvalidData)? as u8;
            (b'S', signal, 128 + signal)
        }
    };
    if report.send(&[kind, value]).is_ok() {
        let tree = match process_observation::has_live_member(None) {
            Ok(true) => b"L",
            Ok(false) => b"N",
            Err(_) => b"?",
        };
        let _ = report.send(tree);
    }
    Ok(code)
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(code) => code.into(),
        Err(error) => {
            eprintln!("sandbox command observation failed: {error}");
            125.into()
        }
    }
}
