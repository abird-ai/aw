//! Only an explicitly delegated unit with DelegateSubgroup=aw-owner.
//! The host owns the delegation; no user paths, PID moves or global changes.
use super::*;
use std::{
    fs::{self, File, OpenOptions},
    os::{
        fd::AsRawFd,
        unix::{
            fs::{MetadataExt, OpenOptionsExt},
            process::CommandExt,
        },
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

mod protect;

const ROOT: &str = "/sys/fs/cgroup";
fn delegation() -> io::Result<PathBuf> {
    let membership = fs::read_to_string("/proc/self/cgroup")?;
    let path = membership
        .trim_end()
        .strip_prefix("0::/")
        .filter(|s| {
            !s.contains('\n')
                && s.ends_with("/aw-owner")
                && s.split('/').all(|part| !matches!(part, "" | "." | ".."))
        })
        .ok_or_else(|| invalid("expected cgroup v2 DelegateSubgroup=aw-owner"))?;
    let owner = Path::new(ROOT).join(path);
    let unit = owner.parent().unwrap();
    // SAFETY: geteuid takes no arguments.
    let uid = unsafe { libc::geteuid() };
    if uid == 0
        || owner.canonicalize()? != owner
        || unit.metadata()?.uid() != uid
        || unit.join("cgroup.procs").metadata()?.uid() != uid
        || !fs::read_to_string(unit.join("cgroup.procs"))?.is_empty()
        || fs::read_to_string(unit.join("cgroup.type"))?.trim() != "domain"
    {
        return Err(invalid("expected an unprivileged delegated service"));
    }
    Ok(unit.to_owned())
}

fn enable(parent: &Path, policy: &Resources) -> io::Result<()> {
    let pending = [
        (
            "+memory",
            policy.memory_max.is_some()
                || policy.memory_high.is_some()
                || policy.swap_max.is_some(),
        ),
        (
            "+cpu",
            policy.cpu_quota.is_some() || policy.cpu_weight.is_some(),
        ),
        (
            "+io",
            !policy.devices.is_empty() || policy.io_weight.is_some(),
        ),
        ("+pids", policy.tasks_max.is_some()),
    ];
    let enabled = fs::read_to_string(parent.join("cgroup.subtree_control"))?;
    let add: Vec<_> = pending
        .iter()
        .filter_map(|&(name, needed)| {
            (needed && !enabled.split_whitespace().any(|c| c == &name[1..])).then_some(name)
        })
        .collect();
    if !add.is_empty() {
        fs::write(parent.join("cgroup.subtree_control"), add.join(" "))?;
    }
    Ok(())
}

impl ResourceDomain {
    pub(super) fn group(&self) -> io::Result<&Group> {
        self.0
            .group
            .get_or_init(|| {
                let limits = self.limits();
                limits.validate()?;
                let unit = delegation()?;
                enable(&unit, limits)?;
                let mut chain = Vec::new();
                let mut cursor = self.parent();
                while let Some(node) = cursor {
                    if chain.len() >= 32 {
                        return Err(invalid("resource tree too deep"));
                    }
                    chain.push(node);
                    cursor = node.parent();
                }
                let mut base = unit.as_path();
                for node in chain.into_iter().rev() {
                    let ancestor = node.group()?;
                    if ancestor.path.parent() != Some(base) {
                        return Err(invalid("resource delegation changed"));
                    }
                    base = &ancestor.path;
                    enable(base, limits)?;
                }
                let rules = match self.parent() {
                    Some(node) => node.group()?.rules.clone(),
                    None => Arc::new(protect::rules()?),
                };
                let group = Group::create(base, None, rules)?;
                group.configure(limits)?;
                // Provide accounting at the actual launch leaf as well as
                // enforcing limits on the enclosing branches.
                enable(&group.path, limits)?;
                let mut cursor = self.parent();
                while let Some(ancestor) = cursor {
                    enable(&group.path, ancestor.limits())?;
                    cursor = ancestor.parent();
                }
                Ok(group)
            })
            .as_ref()
            .map_err(|e| io::Error::new(e.kind(), format!("cannot prepare resource domain: {e}")))
    }

    pub(super) fn bind_linux(&self, cmd: &mut Command) -> io::Result<ProcessLeaf> {
        let parent = self.group()?;
        let leaf = Arc::new(Group::create(
            &parent.path,
            Some(self.clone()),
            parent.rules.clone(),
        )?);
        let target = OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(leaf.path.join("cgroup.procs"))?;
        // Migration (unlike fork) can exceed pids.max. Check every affected
        // aggregate after joining it and before the executable can run.
        let mut tasks = Vec::new();
        let mut branch = Some(self);
        while let Some(node) = branch {
            if let Some(max) = node.limits().tasks_max {
                let current = File::open(node.group()?.path.join("pids.current"))?;
                if current.as_raw_fd() < 3 {
                    return Err(invalid("resource setup requires standard file descriptors"));
                }
                tasks.push((current, max));
            }
            branch = node.parent();
        }
        OpenOptions::new()
            .write(true)
            .open(leaf.path.join("cgroup.kill"))?;
        if target.as_raw_fd() < 3 || leaf.rules.as_raw_fd() < 3 {
            return Err(invalid("resource setup requires standard file descriptors"));
        }
        // The command can outlive the spawn future in the Linux launch lane.
        // Pin the hierarchy in the command as well as in the Process.
        let custody = leaf.clone();
        // SAFETY: pre-opened CLOEXEC fds, static bytes and syscalls only;
        // 0 moves this child (not the launching thread) before exec.
        unsafe {
            cmd.pre_exec(move || {
                if libc::write(target.as_raw_fd(), b"0".as_ptr().cast(), 1) != 1 {
                    return Err(io::Error::last_os_error());
                }
                for (current, max) in &tasks {
                    check_tasks(current, *max)?;
                }
                protect::apply(&custody.rules)
            });
        }
        Ok(ProcessLeaf {
            leaf,
            domain: self.clone(),
        })
    }
}

fn check_tasks(current: &File, max: u32) -> io::Result<()> {
    let mut buf = [0u8; 32];
    // SAFETY: pre-opened controller, initialized writable stack storage.
    let len = unsafe { libc::pread(current.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), 0) };
    if len < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut count = 0u64;
    for &b in buf.iter().take(len as usize) {
        if b == b'\n' && count > 0 && count <= u64::from(max) {
            return Ok(());
        }
        if !b.is_ascii_digit() {
            break;
        }
        count = count.saturating_mul(10).saturating_add(u64::from(b - b'0'));
    }
    Err(io::Error::from_raw_os_error(libc::EAGAIN))
}

pub(super) struct Group {
    path: PathBuf,
    // A leaf can outlive its submitting task.
    owner: Option<ResourceDomain>,
    rules: Arc<File>,
}

impl Group {
    fn create(parent: &Path, owner: Option<ResourceDomain>, rules: Arc<File>) -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = parent.join(format!(
            "aw-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path)?;
        Ok(Self { path, owner, rules })
    }

    fn configure(&self, r: &Resources) -> io::Result<()> {
        for (file, value) in [
            ("memory.high", r.memory_high),
            ("memory.max", r.memory_max),
            ("memory.swap.max", r.swap_max),
            ("cpu.weight", r.cpu_weight.map(u64::from)),
            ("io.weight", r.io_weight.map(u64::from)),
            ("pids.max", r.tasks_max.map(u64::from)),
        ] {
            if let Some(v) = value {
                fs::write(self.path.join(file), v.to_string())?;
            }
        }
        if let Some(percent) = r.cpu_quota {
            fs::write(
                self.path.join("cpu.max"),
                format!("{} 100000", u64::from(percent) * 1000),
            )?;
        }
        for device in &r.devices {
            let mut line = format!("{}:{}", device.major, device.minor);
            for (key, value) in [
                ("rbps", device.read_bps),
                ("wbps", device.write_bps),
                ("riops", device.read_iops.map(u64::from)),
                ("wiops", device.write_iops.map(u64::from)),
            ] {
                if let Some(n) = value {
                    line.push_str(&format!(" {key}={n}"));
                }
            }
            fs::write(self.path.join("io.max"), line)?;
        }
        Ok(())
    }

    fn read(&self, file: &str) -> io::Result<Option<String>> {
        match fs::read_to_string(self.path.join(file)) {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
    pub(super) fn populated(&self) -> io::Result<bool> {
        let events = fs::read_to_string(self.path.join("cgroup.events"))?;
        match counter(&events, "populated")? {
            Some(0) => Ok(false),
            Some(1) => Ok(true),
            _ => Err(invalid("unknown cgroup occupancy")),
        }
    }
    pub(super) fn terminate(&self) -> io::Result<()> {
        fs::write(self.path.join("cgroup.kill"), "1")
    }
    pub(super) fn usage(&self) -> io::Result<Usage> {
        let cpu = fs::read_to_string(self.path.join("cpu.stat"))?;
        let memory = self.read("memory.events")?.unwrap_or_default();
        let number = |name| self.read(name)?.map(|n| parse(n.trim())).transpose();
        let mut out = Usage {
            memory_bytes: number("memory.current")?,
            memory_peak_bytes: number("memory.peak")?,
            oom_kills: counter(&memory, "oom_kill")?,
            memory_high_events: counter(&memory, "high")?,
            task_limit_events: counter(&self.read("pids.events")?.unwrap_or_default(), "max")?,
            cpu_usec: counter(&cpu, "usage_usec")?
                .ok_or_else(|| invalid("missing CPU accounting"))?,
            throttled_usec: counter(&cpu, "throttled_usec")?,
            tasks: number("pids.current")?,
            ..Default::default()
        };
        if let Some(io) = self.read("io.stat")? {
            for (key, field) in [
                ("rbytes", &mut out.read_bytes),
                ("wbytes", &mut out.written_bytes),
                ("rios", &mut out.read_ops),
                ("wios", &mut out.write_ops),
            ] {
                let mut total = 0u64;
                for pair in io.split_whitespace() {
                    if let Some((name, n)) = pair.split_once('=') {
                        if name == key {
                            total = total.saturating_add(parse(n)?);
                        }
                    }
                }
                *field = Some(total);
            }
        }
        Ok(out)
    }
}

fn parse(s: &str) -> io::Result<u64> {
    s.parse().map_err(|_| invalid("invalid cgroup counter"))
}
fn counter(s: &str, key: &str) -> io::Result<Option<u64>> {
    s.lines()
        .filter_map(|line| line.split_once(' '))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| parse(v))
        .transpose()
}

impl Drop for Group {
    fn drop(&mut self) {
        if self.owner.is_some() && self.populated().unwrap_or(true) {
            let _ = self.terminate();
        }
        // A cancelled spawn or a dropped stdio peer may still be dying.
        // Do not block the async owner; keep the parent until removal.
        if fs::remove_dir(&self.path).is_err_and(|e| e.raw_os_error() == Some(libc::EBUSY)) {
            if let Some(owner) = self.owner.take() {
                defer_removal(self.path.clone(), owner);
            }
        }
    }
}

// Exceptional path only. Bounded backlog; even if the host cannot reap,
// the kernel retains a populated group under the outer delegation.
fn defer_removal(path: PathBuf, owner: ResourceDomain) {
    use std::sync::{mpsc, OnceLock};
    type Pending = (PathBuf, ResourceDomain);
    static REAPER: OnceLock<mpsc::SyncSender<Pending>> = OnceLock::new();
    let queue = REAPER.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Pending>(64);
        let _ = std::thread::Builder::new()
            .name("aw-resource-reap".into())
            .spawn(move || {
                for (path, _owner) in rx {
                    use std::io::Read;
                    let Ok(mut events) = File::open(path.join("cgroup.events")) else {
                        continue;
                    };
                    let mut buf = String::new();
                    if events.read_to_string(&mut buf).is_ok()
                        && buf.lines().any(|line| line == "populated 1")
                    {
                        let mut fd = libc::pollfd {
                            fd: events.as_raw_fd(),
                            events: libc::POLLPRI,
                            revents: 0,
                        };
                        // SAFETY: one live cgroup.events fd and one pollfd.
                        unsafe {
                            libc::poll(&mut fd, 1, 2000);
                        }
                    }
                    // Nonrecursive; EBUSY still protects any surviving process.
                    let _ = fs::remove_dir(path);
                }
            });
        tx
    });
    let _ = queue.try_send((path, owner));
}
