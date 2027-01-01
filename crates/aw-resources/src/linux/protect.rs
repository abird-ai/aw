//! Keep delegated control files out of reach after exec. This is not a
//! sandbox: in particular, same-user brokers are still a host trust boundary.
use super::*;
use std::os::fd::FromRawFd;

const WRITE: u64 = 1 << 1;
const TRUNCATE: u64 = 1 << 14;
const MAKE_DIR: u64 = 1 << 7;
const REMOVE_DIR: u64 = 1 << 4;
const RIGHTS: u64 = WRITE | TRUNCATE | MAKE_DIR | REMOVE_DIR;

#[repr(C, packed)]
struct PathBeneath {
    allowed_access: u64,
    parent_fd: i32,
}

pub(super) fn rules() -> io::Result<File> {
    let mounts = fs::read_to_string("/proc/self/mountinfo")?;
    let mut unified = mounts.lines().filter(|line| line.contains(" - cgroup2 "));
    if unified
        .next()
        .and_then(|line| line.split_whitespace().nth(4))
        != Some(ROOT)
        || unified.next().is_some()
    {
        return Err(invalid("expected one unified cgroup mount under /sys"));
    }
    // Linux Landlock ABI 3+. Grant ordinary writes outside /sys, not a
    // path-prefix check on the target of an individual write.
    // SAFETY: one initialized u64 is the v1 layout; no flags.
    let fd = unsafe { libc::syscall(libc::SYS_landlock_create_ruleset, &RIGHTS, 8usize, 0u32) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful create_ruleset returns a fresh CLOEXEC descriptor.
    let rules = unsafe { File::from_raw_fd(fd as i32) };
    for entry in fs::read_dir("/")? {
        let item = entry?;
        if item.file_name() == "sys" || !item.file_type()?.is_dir() {
            continue;
        }
        let dir = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_PATH | libc::O_NOFOLLOW | libc::O_DIRECTORY)
            .open(item.path())?;
        let rule = PathBeneath {
            allowed_access: RIGHTS,
            parent_fd: dir.as_raw_fd(),
        };
        // SAFETY: initialized packed path-beneath rule, both descriptors live.
        if unsafe {
            libc::syscall(
                libc::SYS_landlock_add_rule,
                rules.as_raw_fd(),
                1u32,
                &rule,
                0u32,
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(rules)
}

pub(super) fn apply(rules: &File) -> io::Result<()> {
    // SAFETY: fork child; scalar arguments and a pre-opened ruleset only.
    if unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } != 0
        || unsafe { libc::syscall(libc::SYS_landlock_restrict_self, rules.as_raw_fd(), 0u32) } != 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
