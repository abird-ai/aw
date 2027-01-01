//! Inert resource policy, a live accounting tree and one leaf per OS launch.
//! No implicit domain for a local call. A clone shares accounting; child()
//! narrows it. Neither limits nor a domain grant execution authority.
use std::{fmt, io, process::Command, sync::Arc};

#[cfg(target_os = "linux")]
mod linux;
mod parse;

/// Byte limits, whole percentages of one CPU and relative weights (1..=10000).
/// Omitted controls inherit the outer envelope. Zero is valid only for swap.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resources {
    pub memory_high: Option<u64>,
    pub memory_max: Option<u64>,
    pub swap_max: Option<u64>,
    pub cpu_quota: Option<u32>,
    pub cpu_weight: Option<u32>,
    pub io_weight: Option<u32>,
    pub tasks_max: Option<u32>,
    pub devices: Vec<DeviceLimits>,
}

/// One host-selected block device. Not a filesystem path or disk space quota.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceLimits {
    pub major: u32,
    pub minor: u32,
    pub read_bps: Option<u64>,
    pub write_bps: Option<u64>,
    pub read_iops: Option<u32>,
    pub write_iops: Option<u32>,
}

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}

impl Resources {
    pub fn validate(&self) -> io::Result<()> {
        if self == &Self::default() {
            return Err(invalid("empty resource policy"));
        }
        if self.memory_high == Some(0)
            || self.memory_max == Some(0)
            || self
                .memory_high
                .zip(self.memory_max)
                .is_some_and(|(h, m)| h > m)
            || [self.memory_high, self.memory_max, self.swap_max]
                .into_iter()
                .flatten()
                .any(|n| n > i64::MAX as u64)
        {
            return Err(invalid("invalid memory limits"));
        }
        if self.cpu_quota == Some(0)
            || self.tasks_max == Some(0)
            || [self.cpu_weight, self.io_weight]
                .into_iter()
                .flatten()
                .any(|n| !(1..=10000).contains(&n))
        {
            return Err(invalid("invalid CPU quota, weight or task limit"));
        }
        if self.devices.len() > 32 {
            return Err(invalid("too many I/O devices"));
        }
        for (i, d) in self.devices.iter().enumerate() {
            let rates = [
                d.read_bps,
                d.write_bps,
                d.read_iops.map(u64::from),
                d.write_iops.map(u64::from),
            ];
            // Linux dev_t: 12 major and 20 minor bits. Never alias an
            // out-of-range device to a different disk.
            if !(1..4096).contains(&d.major)
                || d.minor >= (1 << 20)
                || rates.iter().all(Option::is_none)
                || rates.contains(&Some(0))
                || rates.contains(&Some(u64::MAX))
                || [d.read_iops, d.write_iops].contains(&Some(u32::MAX))
                || self.devices[..i]
                    .iter()
                    .any(|other| (other.major, other.minor) == (d.major, d.minor))
            {
                return Err(invalid("invalid or duplicate device limit"));
            }
        }
        Ok(())
    }
}

/// Live cumulative facts, not a diagnosis of any particular Process exit.
/// None means the corresponding controller is not available for this group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub memory_bytes: Option<u64>,
    pub memory_peak_bytes: Option<u64>,
    pub oom_kills: Option<u64>,
    pub memory_high_events: Option<u64>,
    pub cpu_usec: u64,
    pub throttled_usec: Option<u64>,
    pub tasks: Option<u64>,
    pub task_limit_events: Option<u64>,
    pub read_bytes: Option<u64>,
    pub written_bytes: Option<u64>,
    pub read_ops: Option<u64>,
    pub write_ops: Option<u64>,
}

#[derive(Clone)]
pub struct ResourceDomain(Arc<Node>);
struct Node {
    #[cfg(target_os = "linux")]
    group: std::sync::OnceLock<io::Result<linux::Group>>,
    parent: Option<ResourceDomain>,
    limits: Resources,
}

impl fmt::Debug for ResourceDomain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResourceDomain")
            .field("limits", self.limits())
            .finish_non_exhaustive()
    }
}

impl PartialEq for ResourceDomain {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for ResourceDomain {}

#[cfg(not(target_os = "linux"))]
fn unsupported() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "resource domains require Linux cgroup v2",
    )
}

impl ResourceDomain {
    /// A fresh root under the host's delegated service. No OS work until
    /// prepare or the first launch; never locate a parent from a Session ID.
    pub fn new(limits: Resources) -> Self {
        Self::branch(None, limits)
    }
    pub fn child(&self, limits: Resources) -> Self {
        Self::branch(Some(self.clone()), limits)
    }
    fn branch(parent: Option<Self>, limits: Resources) -> Self {
        Self(Arc::new(Node {
            parent,
            limits,
            #[cfg(target_os = "linux")]
            group: Default::default(),
        }))
    }
    pub fn limits(&self) -> &Resources {
        &self.0.limits
    }
    pub fn parent(&self) -> Option<&Self> {
        self.0.parent.as_ref()
    }

    /// Realize once, before exposing arguments or making paid requests.
    pub fn prepare(&self) -> io::Result<()> {
        #[cfg(target_os = "linux")]
        {
            self.group().map(|_| ())
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(unsupported())
        }
    }
    pub fn usage(&self) -> io::Result<Usage> {
        #[cfg(target_os = "linux")]
        {
            self.group()?.usage()
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(unsupported())
        }
    }

    /// Arm one trusted launch. Keep this guard with the original process
    /// through settlement. Never use a PID lookup to assign a running task.
    pub fn bind(&self, command: &mut Command) -> io::Result<ProcessLeaf> {
        #[cfg(target_os = "linux")]
        {
            self.bind_linux(command)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = command;
            Err(unsupported())
        }
    }
}

// The last group reference must retire before its parent.
pub struct ProcessLeaf {
    #[cfg(target_os = "linux")]
    leaf: Arc<linux::Group>,
    domain: ResourceDomain,
}
impl ProcessLeaf {
    pub fn domain(&self) -> &ResourceDomain {
        &self.domain
    }
    /// This launch and its descendants only, not siblings in the domain.
    pub fn usage(&self) -> io::Result<Usage> {
        #[cfg(target_os = "linux")]
        {
            self.leaf.usage()
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(unsupported())
        }
    }

    pub fn populated(&self) -> io::Result<bool> {
        #[cfg(target_os = "linux")]
        {
            self.leaf.populated()
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(unsupported())
        }
    }
    /// Only this launch, never the aggregate Session or its sibling Jobs.
    pub fn terminate(&self) -> io::Result<()> {
        #[cfg(target_os = "linux")]
        {
            self.leaf.terminate()
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(unsupported())
        }
    }
}
