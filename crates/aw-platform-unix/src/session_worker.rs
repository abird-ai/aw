//! Linux confinement for a trusted AW bootstrap and a fixed compute team.
use std::{fs, io, os::unix::process::CommandExt, path::Path, process::Command};

/// Prepare an absolute AW executable for `aw_process::Process::spawn_protocol`.
/// Use its process-lifetime spawn lane: Linux ties PDEATHSIG to the spawning
/// thread, not the submitting task. The Process owner supplies stdio and reaps.
pub fn prepare_session_worker(cmd: &mut Command) {
    let parent = std::process::id();
    cmd.env_clear().current_dir("/");
    // SAFETY: only Linux syscalls, stack storage and errno in the forked child.
    // CLOEXEC preserves the spawn error pipe until exec, unlike closing it here.
    unsafe {
        cmd.pre_exec(move || {
            set_flag(libc::PR_SET_PDEATHSIG, libc::SIGKILL as usize)?;
            if libc::getppid() as u32 != parent {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            if libc::syscall(
                libc::SYS_close_range,
                3u32,
                u32::MAX,
                libc::CLOSE_RANGE_CLOEXEC,
            ) != 0
            {
                return Err(io::Error::last_os_error());
            }
            set_flag(libc::PR_SET_NO_NEW_PRIVS, 1)?;
            limit(libc::RLIMIT_CORE as _, 0)
        });
    }
}

fn set_flag(option: libc::c_int, value: usize) -> io::Result<()> {
    // SAFETY: the three prctl operations used here take scalar arguments only.
    if unsafe { libc::syscall(libc::SYS_prctl, option, value, 0usize, 0usize, 0usize) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

// Never raise either inherited limit. Linux prlimit64 uses two u64s on every ABI.
fn limit(resource: u32, ceiling: u64) -> io::Result<()> {
    let mut limits = [0u64; 2];
    // SAFETY: pid 0 selects self. The kernel copies the soft/hard pair to or
    // from live stack storage synchronously. No libc locks after fork.
    unsafe {
        if libc::syscall(
            libc::SYS_prlimit64,
            0u32,
            resource,
            std::ptr::null::<u64>(),
            limits.as_mut_ptr(),
        ) != 0
        {
            return Err(io::Error::last_os_error());
        }
        limits[0] = limits[0].min(ceiling);
        limits[1] = limits[1].min(ceiling);
        if libc::syscall(
            libc::SYS_prlimit64,
            0u32,
            resource,
            limits.as_ptr(),
            std::ptr::null_mut::<u64>(),
        ) != 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Irreversible. Finish trusted runtime setup and park all lanes with a stable,
/// shared descriptor table. No input, callbacks or in-flight I/O except idle
/// reactor waits until success. On any error exit the whole worker immediately.
pub fn confine_session_worker() -> io::Result<()> {
    // Exec resets dumpability; RLIMIT_CORE alone does not cover piped dumps.
    set_flag(libc::PR_SET_DUMPABLE, 0)?;
    set_flag(libc::PR_SET_NO_NEW_PRIVS, 1)?;
    // Eight glibc arenas can reserve ~512 MiB before stacks and the AW image.
    // Backstop for a stuck Compute image, in addition to per-call deadlines.
    limit(libc::RLIMIT_CPU as _, 3600)?;
    limit(libc::RLIMIT_AS as _, 1024 * 1024 * 1024)?;
    install_filter()
}

#[cfg(not(all(
    target_pointer_width = "64",
    target_endian = "little",
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
fn install_filter() -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(all(
    target_pointer_width = "64",
    target_endian = "little",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn install_filter() -> io::Result<()> {
    #[cfg(target_arch = "x86_64")]
    const AUDIT_ARCH: u32 = 0xc000_003e;
    #[cfg(target_arch = "aarch64")]
    const AUDIT_ARCH: u32 = 0xc000_00b7;

    // Trusted procfs snapshot before TSYNC. No descriptor creation, duplication
    // or receipt afterwards, so closing a waker cannot repurpose its allowance.
    for path in ["/proc/self/fd/0", "/proc/self/fd/1"] {
        let target = fs::read_link(path)?;
        if !target.as_os_str().as_encoded_bytes().starts_with(b"pipe:[") {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
    }
    let mut wakers = Vec::new();
    for entry in fs::read_dir("/proc/self/fd")? {
        let entry = entry?;
        if fs::read_link(entry.path())? == Path::new("anon_inode:[eventfd]") {
            let fd = entry
                .file_name()
                .to_str()
                .and_then(|s| s.parse::<u32>().ok())
                .ok_or(io::ErrorKind::InvalidData)?;
            wakers.push(fd);
        }
    }

    // Linux seccomp_data: nr, arch, instruction pointer, six u64 arguments.
    // LD W reads the low word of a little-endian fd, prot or flags argument.
    const NR: u32 = 0;
    const ARCH: u32 = 4;
    const ARG0: u32 = 16;
    let insn = |code: u32, k, jt, jf| libc::sock_filter {
        code: code as u16,
        jt,
        jf,
        k,
    };
    let load = |offset| insn(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, offset, 0, 0);
    let eq = |n, yes, no| insn(libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K, n, yes, no);
    let has = |bits, yes, no| insn(libc::BPF_JMP | libc::BPF_JSET | libc::BPF_K, bits, yes, no);
    let ret = |action| insn(libc::BPF_RET | libc::BPF_K, action, 0, 0);
    let allow = ret(libc::SECCOMP_RET_ALLOW);
    let deny = ret(libc::SECCOMP_RET_ERRNO | libc::EPERM as u32);
    let mut filter = vec![
        load(ARCH),
        eq(AUDIT_ARCH, 1, 0),
        ret(libc::SECCOMP_RET_KILL_PROCESS),
        load(NR),
    ];
    // Exact native numbers only; never mask off the x32 syscall bit. Existing
    // lanes and reactor waits only: no clone, eventfd creation or epoll_ctl.
    for nr in [
        libc::SYS_brk,
        libc::SYS_munmap,
        libc::SYS_mremap,
        libc::SYS_madvise,
        libc::SYS_futex,
        libc::SYS_rseq,
        libc::SYS_set_robust_list,
        libc::SYS_set_tid_address,
        libc::SYS_sched_yield,
        libc::SYS_clock_gettime,
        libc::SYS_clock_getres,
        libc::SYS_clock_nanosleep,
        libc::SYS_nanosleep,
        libc::SYS_gettimeofday,
        libc::SYS_getrandom,
        libc::SYS_getpid,
        libc::SYS_gettid,
        libc::SYS_rt_sigprocmask,
        libc::SYS_rt_sigreturn,
        libc::SYS_sigaltstack,
        #[cfg(target_arch = "x86_64")]
        libc::SYS_epoll_wait,
        libc::SYS_epoll_pwait,
        libc::SYS_epoll_pwait2,
        libc::SYS_close,
        libc::SYS_exit,
        libc::SYS_exit_group,
    ] {
        filter.extend([eq(nr as u32, 0, 1), allow]);
    }
    // Each I/O branch loads fd, tests the protocol endpoint and each waker
    // (two instructions apiece), then rejects all other descriptors.
    let skip = u8::try_from(4 + 2 * wakers.len()).map_err(|_| io::ErrorKind::InvalidData)?;
    for (nr, pipe) in [
        (libc::SYS_read, 0),
        (libc::SYS_readv, 0),
        (libc::SYS_write, 1),
        (libc::SYS_writev, 1),
    ] {
        filter.extend([eq(nr as u32, 0, skip), load(ARG0), eq(pipe, 0, 1), allow]);
        for &fd in &wakers {
            filter.extend([eq(fd, 0, 1), allow]);
        }
        filter.push(deny);
    }
    // Anonymous mmap and mprotect share the non-executable protection check.
    filter.extend([
        eq(libc::SYS_mmap as u32, 0, 3),
        load(ARG0 + 3 * 8),
        has(libc::MAP_ANONYMOUS as u32, 2, 0),
        deny,
        eq(libc::SYS_mprotect as u32, 0, 3),
        load(ARG0 + 2 * 8),
        has(libc::PROT_EXEC as u32, 1, 0),
        allow,
        deny,
    ]);
    let program = libc::sock_fprog {
        len: filter
            .len()
            .try_into()
            .map_err(|_| io::ErrorKind::InvalidInput)?,
        filter: filter.as_mut_ptr(),
    };
    // SAFETY: the kernel validates and copies the program synchronously. Both
    // the descriptor and its backing array remain live throughout the syscall.
    let result = unsafe {
        libc::syscall(
            libc::SYS_seccomp,
            libc::SECCOMP_SET_MODE_FILTER,
            libc::SECCOMP_FILTER_FLAG_TSYNC,
            &program as *const libc::sock_fprog,
        )
    };
    match result {
        0 => Ok(()),
        -1 => Err(io::Error::last_os_error()),
        // TSYNC can return the positive TID of an incompatible thread.
        _ => Err(io::ErrorKind::PermissionDenied.into()),
    }
}
