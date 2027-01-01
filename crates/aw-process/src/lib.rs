//! Agent-neutral owner for one asynchronous Process execution lifetime.
//!
//! Hosts prepare an authorized command and transfer it by value. This crate
//! finalizes containment/stdin/stdout/stderr, spawns exactly once, owns the
//! child + Process Scope, and settles wait/stop/reap/output into one
//! ProcessTerminal. Policy, durable output storage, product transport and
//! Agent/Job authority remain at the host edge.

use aw_tools::{
    execution_stop::{ExecutionLifecycleEvent, StopEvidence, StopRecord, StopTracker},
    filesystem::runner::{
        Cleanup, Drain, Occupancy, ProcessExit, ProcessOutputMeta, ProcessTerminal, SinkState,
        StreamCapture,
    },
};
use std::{
    collections::VecDeque,
    future::Future,
    io,
    pin::Pin,
    process::{ExitStatus, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
use thiserror::Error;
#[cfg(target_os = "linux")]
mod linux_spawn;
#[cfg(target_os = "linux")]
mod request_socket;

use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt, DuplexStream},
    process::{Child, ChildStdin, Command},
    sync::{mpsc, oneshot, Notify},
    task::JoinHandle,
    time::{sleep_until, timeout, Instant},
};

mod capture;
pub use aw_tools::execution_stop::{ExecutionEventSink, StopReason};
pub use capture::{Capture, CaptureError, CaptureLimits, CapturedProcess, CapturingProcess};
#[cfg(feature = "job-output")]
mod job_output;
#[cfg(feature = "job-output")]
pub use job_output::job_sink;
mod launch;
pub use launch::Launch;
pub mod worker;

pub const CAPTURE_HEAD: usize = 48 * 1024;
pub const CAPTURE_TAIL: usize = 64 * 1024;
pub const MAX_PROCESS_PAGE_BYTES: usize = 48 * 1024;
pub const MAX_STDIN_WRITE: usize = 64 * 1024;

const REAP_DEADLINE: Duration = Duration::from_secs(2);
const READER_DRAIN_DEADLINE: Duration = Duration::from_millis(600);
const GRACEFUL_TERM: Duration = Duration::from_millis(350);
#[cfg(windows)]
const WINDOWS_OCCUPANCY_SETTLE: Duration = Duration::from_secs(2);
#[cfg(windows)]
const WINDOWS_OCCUPANCY_POLL: Duration = Duration::from_millis(10);
const PROCESS_INPUT_QUEUE: usize = 16;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("process I/O: {0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    SetupUncertain(&'static str),
    #[error("{0}")]
    Limit(&'static str),
    #[error("{0}")]
    InputClosed(&'static str),
    #[error("{0}")]
    OwnerGone(&'static str),
    #[error("{0}")]
    Conflict(&'static str),
    #[error("resource setup before spawn: {0}")]
    ResourceSetup(io::Error),
    #[error("required closed descendant containment is unavailable")]
    ContainmentUnavailable,
    #[error("process launch authority denied before spawn")]
    DeniedBeforeSpawn,
    #[error("process launch cancelled before spawn")]
    CancelledBeforeSpawn,
    #[error("process launch deadline expired before spawn")]
    TimedOutBeforeSpawn,
    #[error("process input deadline exceeded")]
    Timeout,
}

impl Error {
    /// Positive no-start evidence from a launch rejection. Tokio's spawn
    /// I/O covers child creation and later pipe/reaper setup; it cannot prove
    /// that the command never started.
    pub const fn proves_no_start(&self) -> bool {
        matches!(
            self,
            Self::ContainmentUnavailable
                | Self::ResourceSetup(_)
                | Self::DeniedBeforeSpawn
                | Self::CancelledBeforeSpawn
                | Self::TimedOutBeforeSpawn
        )
    }
}

/// Host-owned retained-output adapter.
///
/// This deliberately models only the operations the pipe reader needs.
/// Implementations may retain, truncate or account bytes however they choose;
/// they must not block forever. A sink failure is preserved as incomplete
/// output while the runtime continues draining the OS pipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SinkError;

pub trait OutputSink: Send + 'static {
    fn discard_if_full(&mut self, seen: u64) -> std::result::Result<bool, SinkError>;
    fn append(&mut self, bytes: &[u8]) -> std::result::Result<usize, SinkError>;
    fn observe_after_failure(&mut self, seen: u64) -> std::result::Result<(), SinkError>;
    fn mark_failed(&mut self);
    fn finish(&mut self) -> std::result::Result<(), SinkError>;
}

// Scope first: containment Drop precedes the child's kill-on-drop.
struct Spawned {
    platform: aw_platform::DirectScope,
    child: Child,
    pid: u32,
    #[cfg(target_os = "linux")]
    request_socket: Option<Box<request_socket::RequestSocket>>,
    // Also retain custody when an undelivered spawn result is dropped.
    custody: Option<Box<dyn Send>>,
    lifecycle: Lifecycle,
}

#[derive(Default)]
struct Lifecycle {
    sink: Option<Arc<dyn ExecutionEventSink>>,
    cleanup: Option<Cleanup>,
}
impl Drop for Lifecycle {
    fn drop(&mut self) {
        if let Some(sink) = self.sink.take() {
            sink.record(ExecutionLifecycleEvent::ProcessAbandoned {
                cleanup: self.cleanup,
            });
        }
    }
}

fn spawn_attached(command: &mut Command) -> Result<Spawned> {
    let mut child = command.spawn()?;
    let Some(pid) = child.id() else {
        let _ = child.start_kill();
        return Err(Error::SetupUncertain(
            "process launched but PID/setup outcome is uncertain",
        ));
    };
    #[cfg(unix)]
    let scope = aw_platform::DirectScope::attach(pid);
    #[cfg(windows)]
    let scope = {
        let Some(handle) = child.raw_handle() else {
            let _ = child.start_kill();
            return Err(Error::SetupUncertain(
                "process launched but Windows handle/setup outcome is uncertain",
            ));
        };
        aw_platform::DirectScope::attach(pid, handle)
    };
    let platform = match scope {
        Ok(scope) => scope,
        Err(_) => {
            let _ = child.start_kill();
            return Err(Error::SetupUncertain(
                "process launched but Process scope setup is uncertain",
            ));
        }
    };
    Ok(Spawned {
        platform,
        child,
        pid,
        #[cfg(target_os = "linux")]
        request_socket: None,
        custody: None,
        lifecycle: Lifecycle::default(),
    })
}

type LaunchFence = Box<dyn FnOnce(SpawnOnce<'_>) + Send + 'static>;

/// Trusted synchronous authority boundary on the actual spawn lane.
/// Consuming this token is the only way to authorize the original spawn.
/// The runtime retains its result, including OS failure; returning without
/// consumption denies launch. No second executor or result can be supplied.
pub struct SpawnOnce<'a> {
    command: &'a mut Command,
    check: &'a mut dyn FnMut() -> Result<()>,
    outcome: &'a mut Option<Result<Spawned>>,
}

impl SpawnOnce<'_> {
    /// Reserve only a trusted integration point; never overwrite command
    /// or ambient environment. Also used before creating capabilities.
    pub fn require_reserved_env(&self, name: &str) -> Result<()> {
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            || std::env::var_os(name).is_some()
            || self
                .command
                .as_std()
                .get_envs()
                .any(|(key, _)| key.to_string_lossy().eq_ignore_ascii_case(name))
        {
            return Err(Error::DeniedBeforeSpawn);
        }
        Ok(())
    }

    /// Insert a trusted provider-reserved environment value without
    /// exposing command, stdio, containment or a second spawn surface.
    pub fn insert_reserved_env(&mut self, name: &str, value: &str) -> Result<()> {
        self.require_reserved_env(name)?;
        if value.contains('\0') {
            return Err(Error::DeniedBeforeSpawn);
        }
        self.command.env(name, value);
        Ok(())
    }

    /// Anonymous sealed file, located via a child-local procfs descriptor
    /// path in the reserved environment variable. No named file is created.
    pub fn insert_reserved_file(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        self.require_reserved_env(name)?;
        #[cfg(target_os = "linux")]
        {
            let locator = aw_platform::install_child_read_capability(
                self.command.as_std_mut(),
                aw_platform::ReadCapabilityKind::SealedFile,
                bytes,
            )
            .map_err(|_| Error::DeniedBeforeSpawn)?;
            self.command.env(name, locator);
            Ok(())
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = bytes;
            Err(Error::DeniedBeforeSpawn)
        }
    }

    /// Already-connected read-only socket capability, with a bounded
    /// payload then EOF. No listening path or surviving producer.
    /// The reserved variable names the inherited descriptor.
    pub fn insert_reserved_socket(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        self.require_reserved_env(name)?;
        #[cfg(target_os = "linux")]
        {
            let locator = aw_platform::install_child_read_capability(
                self.command.as_std_mut(),
                aw_platform::ReadCapabilityKind::OneShotSocket,
                bytes,
            )
            .map_err(|_| Error::DeniedBeforeSpawn)?;
            self.command.env(name, locator);
            Ok(())
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = bytes;
            Err(Error::DeniedBeforeSpawn)
        }
    }

    /// Explicit bounded request/reply capability. No listener or task is
    /// started here. Only a successful original spawn transfers the host
    /// socket and handler into the Process owner.
    #[cfg(target_os = "linux")]
    pub fn spawn_with_request_socket(
        self,
        name: &str,
        handler: impl FnMut(u8, &mut request_socket::Reply<'_>) -> io::Result<()> + Send + 'static,
    ) -> Result<()> {
        self.require_reserved_env(name)?;
        let (locator, socket) =
            aw_platform::install_child_request_socket(self.command.as_std_mut())
                .map_err(|_| Error::DeniedBeforeSpawn)?;
        let socket = request_socket::RequestSocket::new(socket, handler)
            .map_err(|_| Error::DeniedBeforeSpawn)?;
        self.command.env(name, locator);
        *self.outcome = Some(
            (self.check)()
                .and_then(|()| spawn_attached(self.command))
                .map(|mut spawned| {
                    spawned.request_socket = Some(Box::new(socket));
                    spawned
                }),
        );
        Ok(())
    }

    pub fn spawn(self) {
        self.spawn_retaining(&mut None);
    }

    /// Move a live capability into the original Process on successful spawn.
    /// Refusal or launch failure leaves it with the caller. Scope teardown
    /// precedes its drop; this is not evidence of descendant quiescence.
    pub fn spawn_retaining(self, custody: &mut Option<Box<dyn Send>>) {
        *self.outcome = Some((self.check)().and_then(|()| {
            let mut spawned = spawn_attached(self.command)?;
            spawned.custody = custody.take();
            Ok(spawned)
        }));
    }
}

fn spawn_fenced(
    command: &mut Command,
    fence: Option<LaunchFence>,
    mut check: impl FnMut() -> Result<()>,
) -> Result<Spawned> {
    // Even without an external authority fence, the lane owns the final
    // cancellation, deadline and caller-liveness check before OS spawn.
    check()?;
    match fence {
        None => spawn_attached(command),
        Some(fence) => {
            let mut outcome = None;
            fence(SpawnOnce {
                command,
                check: &mut check,
                outcome: &mut outcome,
            });
            outcome.unwrap_or(Err(Error::DeniedBeforeSpawn))
        }
    }
}

pub struct SpawnControl {
    deadline: Instant,
    cancelled: Box<dyn Fn() -> bool + Send + 'static>,
    cancelled_signal: Pin<Box<dyn Future<Output = ()> + Send + 'static>>,
    launch_fence: Option<LaunchFence>,
}

impl SpawnControl {
    pub fn new(
        deadline: Instant,
        cancelled: impl Fn() -> bool + Send + 'static,
        cancelled_signal: impl Future<Output = ()> + Send + 'static,
    ) -> Self {
        Self {
            deadline,
            cancelled: Box::new(cancelled),
            cancelled_signal: Box::pin(cancelled_signal),
            launch_fence: None,
        }
    }

    /// Hold synchronous authority across actual spawn, not across await.
    /// The bounded callback must consume the token only while authorized.
    /// A cancellation/deadline recheck runs immediately before OS spawn.
    pub fn new_fenced(
        deadline: Instant,
        cancelled: impl Fn() -> bool + Send + 'static,
        cancelled_signal: impl Future<Output = ()> + Send + 'static,
        fence: impl FnOnce(SpawnOnce<'_>) + Send + 'static,
    ) -> Self {
        let mut control = Self::new(deadline, cancelled, cancelled_signal);
        control.launch_fence = Some(Box::new(fence));
        control
    }

    #[cfg(not(target_os = "linux"))]
    fn launch(mut self, command: &mut Command) -> Result<Spawned> {
        let fence = self.launch_fence.take();
        spawn_fenced(command, fence, || self.check())
    }

    pub const fn deadline(&self) -> Instant {
        self.deadline
    }

    fn check(&self) -> Result<()> {
        if (self.cancelled)() {
            return Err(Error::CancelledBeforeSpawn);
        }
        if Instant::now() >= self.deadline {
            return Err(Error::TimedOutBeforeSpawn);
        }
        Ok(())
    }
}

/// Trusted minimum Process-scope guarantee, not a backend selector.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContainmentRequirement {
    #[default]
    BestAvailable,
    ClosedDescendants,
}

impl ContainmentRequirement {
    /// Combine independently imposed minima without a downgrade.
    #[inline]
    pub const fn intersect(self, other: Self) -> Self {
        match (self, other) {
            (Self::BestAvailable, Self::BestAvailable) => Self::BestAvailable,
            _ => Self::ClosedDescendants,
        }
    }

    /// Reject an unsupported minimum before arming external launch custody.
    /// Success is not containment proof; the Process rechecks at launch.
    pub fn require_supported(self) -> Result<()> {
        // Current DirectScope: Unix process groups cannot exclude setsid;
        // Windows attaches a private Job before resuming the suspended child.
        // Selection/setup failure is never a reason to fall back.
        if self == Self::ClosedDescendants && !cfg!(windows) {
            return Err(Error::ContainmentUnavailable);
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct SpawnOptions {
    pub stdin_open: bool,
    pub stdout: Option<Box<dyn OutputSink>>,
    pub stderr: Option<Box<dyn OutputSink>>,
    pub event_sink: Option<Arc<dyn ExecutionEventSink>>,
    pub control: Option<SpawnControl>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamSnapshot {
    pub head: Vec<u8>,
    pub tail: Vec<u8>,
    pub total_bytes: u64,
    pub truncated: bool,
    pub closed: bool,
    pub read_failed: bool,
}

#[derive(Default)]
struct CaptureState {
    head: Vec<u8>,
    tail: VecDeque<u8>,
    total: u64,
    closed: bool,
    capture: StreamCapture,
}

impl CaptureState {
    fn append(&mut self, bytes: &[u8]) {
        self.total = self.total.saturating_add(bytes.len() as u64);
        let take = bytes
            .len()
            .min(CAPTURE_HEAD.saturating_sub(self.head.len()));
        self.head.extend_from_slice(&bytes[..take]);

        if bytes.len() >= CAPTURE_TAIL {
            self.tail.clear();
            self.tail
                .extend(bytes[bytes.len() - CAPTURE_TAIL..].iter().copied());
        } else {
            let excess = self
                .tail
                .len()
                .saturating_add(bytes.len())
                .saturating_sub(CAPTURE_TAIL);
            self.tail.drain(..excess);
            self.tail.extend(bytes.iter().copied());
        }
    }

    fn snapshot(&self) -> StreamSnapshot {
        StreamSnapshot {
            head: self.head.clone(),
            tail: self.tail.iter().copied().collect(),
            total_bytes: self.total,
            truncated: self.total > self.head.len() as u64,
            closed: self.closed,
            read_failed: self.closed && !self.capture.complete(),
        }
    }
}

#[derive(Clone)]
struct Reader {
    state: Arc<Mutex<CaptureState>>,
    stop: Arc<Notify>,
}

impl Reader {
    fn snapshot(&self) -> StreamSnapshot {
        self.state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .snapshot()
    }

    fn capture(&self) -> StreamCapture {
        let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        StreamCapture {
            observed_bytes: state.total,
            truncated: match state.capture.sink {
                SinkState::NotAttached => state.total > state.head.len() as u64,
                _ => state.capture.truncated,
            },
            ..state.capture
        }
    }

    fn stop(&self) {
        self.stop.notify_one();
    }

    fn start<R: AsyncRead + Unpin + Send + 'static>(
        input: R,
        sink: Option<Box<dyn OutputSink>>,
    ) -> (Self, JoinHandle<()>) {
        Self::start_forwarding(input, sink, None)
    }

    fn start_forwarding<R: AsyncRead + Unpin + Send + 'static>(
        input: R,
        sink: Option<Box<dyn OutputSink>>,
        mut forward: Option<DuplexStream>,
    ) -> (Self, JoinHandle<()>) {
        const PIPE_BUFFER: usize = 16 * 1024;
        const SINK_BATCH: usize = 64 * 1024;
        const SINK_FLUSH_DELAY: Duration = Duration::from_millis(20);
        const SINK_QUEUE: usize = 4;

        let state = Arc::new(Mutex::new(CaptureState::default()));
        let shared = state.clone();
        let stop = Arc::new(Notify::new());
        let reader_stop = stop.clone();
        let task = tokio::spawn(async move {
            let mut input = input;
            let (mut sender, writer) = if let Some(mut sink) = sink {
                // One fixed blocking writer per stream and bounded in-flight
                // storage. The no-sink foreground path allocates no batches.
                let (tx, mut rx) = mpsc::channel::<Vec<u8>>(SINK_QUEUE);
                let worker = tokio::task::spawn_blocking(move || {
                    let mut truncated = false;
                    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let mut failed = false;
                        while let Some(chunk) = rx.blocking_recv() {
                            let result = if failed {
                                sink.observe_after_failure(chunk.len() as u64).map(|_| 0)
                            } else {
                                match sink.discard_if_full(chunk.len() as u64) {
                                    Ok(true) => Ok(0),
                                    Ok(false) => sink.append(&chunk),
                                    Err(error) => Err(error),
                                }
                            };
                            match result {
                                Err(_) => failed = true,
                                Ok(retained) if !failed => truncated |= retained < chunk.len(),
                                _ => {}
                            }
                        }
                        failed
                    }));
                    let failed = outcome.unwrap_or(true);
                    if failed {
                        sink.mark_failed();
                    }
                    // Finish is mandatory even after a write/accounting
                    // failure: it releases the host sink's writer custody.
                    // Do not short-circuit this call on the failure flag.
                    let finish_failed = sink.finish().is_err();
                    (failed || finish_failed, truncated)
                });
                (Some(tx), Some(worker))
            } else {
                (None, None)
            };

            let mut batch = if sender.is_some() {
                Vec::with_capacity(SINK_BATCH)
            } else {
                Vec::new()
            };
            let protocol = forward.is_some();
            let mut consumer_lost = false;
            let mut buffer = [0u8; PIPE_BUFFER];
            let flush = sleep_until(Instant::now());
            tokio::pin!(flush);
            let drain = loop {
                // A quiet, open pipe must publish small logs too. Start the
                // deadline on the first byte, not on every read. Empty
                // batches never arm/poll a periodic timer.
                let flush_batch = tokio::select! {
                    biased;
                    _ = reader_stop.notified() => break Drain::CutShort,
                    _ = &mut flush, if !batch.is_empty() => true,
                    read = input.read(&mut buffer) => match read {
                        Ok(0) => break Drain::Eof,
                        Ok(n) => {
                            if protocol {
                                // A protocol owns framing, not the OS pipe or a second
                                // stdout log. Backpressure must not block Scope drain.
                                {
                                    let mut state = shared.lock().unwrap_or_else(|e| e.into_inner());
                                    state.total = state.total.saturating_add(n as u64);
                                }
                                if let Some(output) = &mut forward {
                                    tokio::select! {
                                        biased;
                                        _ = reader_stop.notified() => break Drain::CutShort,
                                        written = output.write_all(&buffer[..n]) => if written.is_err() {
                                            // Keep draining without retaining discarded protocol data.
                                            forward = None;
                                            consumer_lost = true;
                                        },
                                    }
                                }
                            } else {
                                shared.lock().unwrap_or_else(|error| error.into_inner()).append(&buffer[..n]);
                            }
                            if sender.is_some() {
                                if batch.is_empty() {
                                    flush.as_mut().reset(Instant::now() + SINK_FLUSH_DELAY);
                                }
                                batch.extend_from_slice(&buffer[..n]);
                            }
                            batch.len() >= SINK_BATCH
                        }
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break Drain::ReadError,
                    }
                };
                if flush_batch {
                    let Some(ref tx) = sender else { continue };
                    let full = std::mem::replace(&mut batch, Vec::with_capacity(SINK_BATCH));
                    if tx.send(full).await.is_err() {
                        sender = None;
                        consumer_lost = true;
                    }
                }
            };

            // EOF remains known even when the sink stalls on its final flush.
            shared
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .capture
                .drain = drain;
            if let Some(tx) = sender {
                if !batch.is_empty() && tx.send(batch).await.is_err() {
                    consumer_lost = true;
                }
            }
            let (sink, truncated) = match writer {
                Some(worker) => {
                    let (failed, truncated) = worker.await.unwrap_or((true, false));
                    (
                        if failed || consumer_lost {
                            SinkState::Failed
                        } else {
                            SinkState::Finished
                        },
                        truncated,
                    )
                }
                None if consumer_lost => (SinkState::Failed, false),
                None => (SinkState::NotAttached, false),
            };
            let mut state = shared.lock().unwrap_or_else(|error| error.into_inner());
            state.closed = true;
            state.capture.sink = sink;
            state.capture.truncated = truncated;
        });

        (Self { state, stop }, task)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputStream {
    Stdout,
    Stderr,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessOutputPage {
    pub offset: u64,
    pub next_offset: u64,
    pub total_bytes: u64,
    pub data: Vec<u8>,
    pub missing_range: Option<(u64, u64)>,
    pub stream_closed: bool,
    pub read_failed: bool,
    pub at_eof: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputPageError {
    InvalidLimit,
    PastEnd,
    Gap { start: u64, end: u64 },
}

impl StreamSnapshot {
    fn retained_gap(&self) -> Option<(u64, u64)> {
        let head = self.head.len() as u64;
        let start = self.total_bytes.saturating_sub(self.tail.len() as u64);
        (head < start).then_some((head, start))
    }

    pub fn page(
        &self,
        offset: u64,
        limit: usize,
    ) -> std::result::Result<ProcessOutputPage, OutputPageError> {
        if limit == 0 || limit > MAX_PROCESS_PAGE_BYTES {
            return Err(OutputPageError::InvalidLimit);
        }
        if offset > self.total_bytes {
            return Err(OutputPageError::PastEnd);
        }
        let gap = self.retained_gap();
        if let Some((start, end)) = gap {
            if (start..end).contains(&offset) {
                return Err(OutputPageError::Gap { start, end });
            }
        }

        let max_end = offset.saturating_add(limit as u64).min(self.total_bytes);
        let end = match gap {
            Some((start, _)) if offset < start => max_end.min(start),
            _ => max_end,
        };
        let mut data = Vec::with_capacity((end - offset) as usize);

        let head_len = self.head.len() as u64;
        if offset < head_len {
            let head_end = end.min(head_len);
            data.extend_from_slice(&self.head[offset as usize..head_end as usize]);
        }
        if end > head_len {
            let tail_start = self.total_bytes.saturating_sub(self.tail.len() as u64);
            if offset < tail_start {
                if let Some((start, stop)) = gap {
                    return Err(OutputPageError::Gap {
                        start: start.max(offset),
                        end: stop.min(end),
                    });
                }
            }
            let begin = offset.max(tail_start).saturating_sub(tail_start) as usize;
            let len = end.saturating_sub(offset.max(tail_start)) as usize;
            data.extend_from_slice(&self.tail[begin..begin + len]);
        }

        debug_assert_eq!(data.len(), (end - offset) as usize);
        Ok(ProcessOutputPage {
            offset,
            next_offset: end,
            total_bytes: self.total_bytes,
            data,
            missing_range: gap,
            stream_closed: self.closed,
            read_failed: self.read_failed,
            at_eof: end == self.total_bytes,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessSnapshot {
    pub pid: u32,
    pub stdout: StreamSnapshot,
    pub stderr: StreamSnapshot,
}

impl ProcessSnapshot {
    pub fn output(&self, stream: OutputStream) -> &StreamSnapshot {
        match stream {
            OutputStream::Stdout => &self.stdout,
            OutputStream::Stderr => &self.stderr,
        }
    }

    pub fn page(
        &self,
        stream: OutputStream,
        offset: u64,
        limit: usize,
    ) -> std::result::Result<ProcessOutputPage, OutputPageError> {
        self.output(stream).page(offset, limit)
    }
}

#[derive(Debug)]
enum InputCommand {
    Write {
        bytes: Vec<u8>,
        reply: oneshot::Sender<Result<()>>,
    },
    Close {
        reply: oneshot::Sender<Result<()>>,
    },
}

#[derive(Clone)]
pub struct ProcessInput {
    tx: mpsc::Sender<InputCommand>,
}

impl ProcessInput {
    pub fn same_channel(&self, other: &Self) -> bool {
        self.tx.same_channel(&other.tx)
    }

    /// Reserve capacity in the original owner's queue without submitting input.
    /// Some bytes is a write (including empty bytes); None is stdin EOF.
    pub async fn prepare(&self, bytes: Option<Vec<u8>>) -> Result<PreparedProcessInput> {
        if bytes
            .as_ref()
            .is_some_and(|bytes| bytes.len() > MAX_STDIN_WRITE)
        {
            return Err(Error::Limit("process input exceeds 64KiB"));
        }
        let permit = self
            .tx
            .clone()
            .reserve_owned()
            .await
            .map_err(|_| Error::InputClosed("process input is closed"))?;
        Ok(PreparedProcessInput { permit, bytes })
    }

    pub async fn write(&self, bytes: Vec<u8>) -> Result<()> {
        self.prepare(Some(bytes)).await?.commit().wait().await
    }

    pub async fn close(&self) -> Result<()> {
        self.prepare(None).await?.commit().wait().await
    }
}

/// Unsubmitted input and one reservation in the original Process queue.
/// Dropping it releases capacity without sending bytes or EOF.
#[must_use = "prepared input has no effect until committed"]
pub struct PreparedProcessInput {
    permit: mpsc::OwnedPermit<InputCommand>,
    bytes: Option<Vec<u8>>,
}

impl PreparedProcessInput {
    /// Hand input to its original Process owner synchronously. Completion of
    /// the later OS write or EOF belongs to the returned original-owner reply.
    pub fn commit(self) -> ProcessInputReceipt {
        let (reply, result) = oneshot::channel();
        let command = match self.bytes {
            Some(bytes) => InputCommand::Write { bytes, reply },
            None => InputCommand::Close { reply },
        };
        let owner = self.permit.send(command);
        ProcessInputReceipt { result, owner }
    }
}

/// Completion from the original Process owner after input handoff. Dropping
/// this receipt does not retract the command; errors may follow partial writes.
#[must_use = "the Process input completion has not been observed"]
pub struct ProcessInputReceipt {
    result: oneshot::Receiver<Result<()>>,
    owner: mpsc::Sender<InputCommand>,
}

impl ProcessInputReceipt {
    pub async fn wait(self) -> Result<()> {
        let Self { mut result, owner } = self;
        // An owned permit can enqueue after receiver drop, leaving the reply
        // buffered behind a surviving sender. Observe original owner loss too;
        // an already available factual response takes priority over closure.
        tokio::select! {
            biased;
            response = &mut result => response
                .map_err(|_| Error::OwnerGone("process input owner disappeared"))?,
            _ = owner.closed() => Err(Error::OwnerGone("process input owner disappeared")),
        }
    }
}

pub struct ProcessInputReceiver {
    rx: mpsc::Receiver<InputCommand>,
}

pub fn process_input_channel() -> (ProcessInput, ProcessInputReceiver) {
    let (tx, rx) = mpsc::channel(PROCESS_INPUT_QUEUE);
    (ProcessInput { tx }, ProcessInputReceiver { rx })
}

fn stop_evidence(result: io::Result<bool>) -> StopEvidence {
    match result {
        Ok(true) => StopEvidence::Stopped,
        Ok(false) => StopEvidence::NoTarget,
        Err(_) => StopEvidence::Unknown,
    }
}

fn occupancy(result: io::Result<bool>) -> Occupancy {
    match result {
        Ok(true) => Occupancy::Live,
        #[cfg(windows)]
        Ok(false) => Occupancy::Empty,
        // Direct Unix observes only the owned process group. A negative group
        // scan cannot prove the semantic Process scope empty because a child
        // may have escaped with setsid(2).
        #[cfg(unix)]
        Ok(false) => Occupancy::Unknown,
        Err(_) => Occupancy::Unknown,
    }
}

/// Wake hints for an owner that cannot borrow a Process while awaiting exit
/// (e.g. concurrent protocol I/O). Subscribe before checking the exact leader.
/// A wake alone is never evidence of exit, stop or descendant settlement.
pub struct ChildChanges {
    #[cfg(unix)]
    changes: tokio::signal::unix::Signal,
}

impl ChildChanges {
    pub fn subscribe() -> io::Result<Self> {
        Ok(Self {
            #[cfg(unix)]
            changes: tokio::signal::unix::signal(tokio::signal::unix::SignalKind::child())?,
        })
    }

    pub async fn changed(&mut self) -> io::Result<()> {
        #[cfg(unix)]
        self.changes
            .recv()
            .await
            .ok_or_else(|| io::Error::new(io::ErrorKind::BrokenPipe, "SIGCHLD stream closed"))?;
        // No shared SIGCHLD stream. Recheck the original handle on a timer.
        #[cfg(not(unix))]
        tokio::time::sleep(Duration::from_secs(1)).await;
        Ok(())
    }
}

struct Scope {
    platform: aw_platform::DirectScope,
    child: Child,
    pid: u32,
}

impl Scope {
    fn new(platform: aw_platform::DirectScope, child: Child, pid: u32) -> Self {
        Self {
            platform,
            child,
            pid,
        }
    }

    fn pid(&self) -> u32 {
        self.pid
    }

    fn ready(&self) -> io::Result<bool> {
        self.platform.ready()
    }

    #[cfg(unix)]
    async fn wait_ready(&self) -> io::Result<()> {
        let mut changes = ChildChanges::subscribe()?;
        while !self.platform.ready()? {
            changes.changed().await?;
        }
        Ok(())
    }

    fn observe(&self) -> Occupancy {
        occupancy(self.platform.observe())
    }

    fn graceful(&self) -> StopEvidence {
        stop_evidence(self.platform.graceful())
    }

    fn terminate(&mut self) -> StopEvidence {
        stop_evidence(self.platform.terminate())
    }

    fn kill_main(&mut self) -> StopEvidence {
        #[cfg(unix)]
        let result = self.child.start_kill();
        #[cfg(windows)]
        let result = self.platform.kill_leader();
        match result {
            Ok(()) => StopEvidence::Stopped,
            Err(_) => StopEvidence::Unknown,
        }
    }

    async fn reap(&mut self) -> io::Result<ExitStatus> {
        self.child.wait().await
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        let _ = self.terminate();
        self.kill_main();
    }
}

pub struct ProcessResult {
    /// Final leaf counters when available. Not an attribution of stop cause.
    pub resources: Option<Box<aw_resources::Usage>>,
    pub terminal: ProcessTerminal,
    pub output: ProcessSnapshot,
    closed_scope_empty: bool,
}

impl ProcessResult {
    /// The original closed descendant scope can no longer run work. This
    /// does not establish output completeness or quiescence outside it.
    pub fn closed_scope_empty(&self) -> bool {
        self.closed_scope_empty
    }
}

/// Backpressured, read-only protocol bytes. Not a child handle or a Process grant.
pub type ProtocolStdout = tokio::io::ReadHalf<DuplexStream>;

/// Sole asynchronous owner of one Process/Job execution lifetime.
pub struct Process {
    leaf: Option<aw_resources::ProcessLeaf>,
    #[cfg(all(target_os = "linux", feature = "bubblewrap"))]
    witness: Option<launch::Witness>,
    #[cfg(target_os = "linux")]
    request_socket: Option<Box<request_socket::RequestSocket>>,
    scope: Scope,
    stdin: Option<ChildStdin>,
    stdout: Reader,
    stderr: Reader,
    readers: [Option<JoinHandle<()>>; 2],
    execution_deadline: Option<Instant>,
    known_exit: Option<ProcessExit>,
    known_occupancy: Option<Occupancy>,
    termination_attempted: bool,
    stop_state: StopTracker,
    lifecycle: Lifecycle,
    // Drop after the managed scope, not on waiter detachment or return from spawn.
    _custody: Option<Box<dyn Send>>,
}

impl Process {
    /// Finalize and spawn one already-authorized command.
    ///
    /// The caller must not preconfigure process containment or stdio ownership;
    /// those are lifetime-sensitive and are owned here.
    pub async fn spawn(command: Command, options: SpawnOptions) -> Result<Self> {
        Self::spawn_with_containment(command, options, ContainmentRequirement::BestAvailable).await
    }

    /// Serialized protocol traffic: the host frames the byte stream and uses
    /// ordinary bounded Process writes. No stderr or second stdout transcript.
    /// Dropping the consumer cannot release the Scope or claim a clean exit.
    pub async fn spawn_protocol(
        command: Command,
        requirement: ContainmentRequirement,
    ) -> Result<(Self, ProtocolStdout)> {
        Self::spawn_protocol_in(command, requirement, None).await
    }

    pub async fn spawn_protocol_in(
        command: Command,
        requirement: ContainmentRequirement,
        domain: Option<&aw_resources::ResourceDomain>,
    ) -> Result<(Self, ProtocolStdout)> {
        let mut launch = Launch::direct(command);
        if let Some(domain) = domain {
            launch = launch.in_domain(domain)?;
        }
        let (reader, writer) = tokio::io::duplex(16 * 1024);
        let options = SpawnOptions {
            stdin_open: true,
            ..Default::default()
        };
        let process = Self::spawn_inner(launch, options, requirement, Some(writer)).await?;
        Ok((process, tokio::io::split(reader).0))
    }

    /// Finalize only a Scope satisfying the trusted minimum. Reject an
    /// unsupported requirement before entering any external launch fence,
    /// spawn lane, or command execution. No weaker retry.
    pub async fn spawn_with_containment(
        command: Command,
        options: SpawnOptions,
        requirement: ContainmentRequirement,
    ) -> Result<Self> {
        Self::spawn_prepared(Launch::direct(command), options, requirement).await
    }

    pub async fn spawn_prepared(
        launch: Launch,
        options: SpawnOptions,
        minimum: ContainmentRequirement,
    ) -> Result<Self> {
        Self::spawn_inner(launch, options, minimum, None).await
    }

    async fn spawn_inner(
        launch: Launch,
        options: SpawnOptions,
        requirement: ContainmentRequirement,
        forward: Option<DuplexStream>,
    ) -> Result<Self> {
        requirement.require_supported()?;
        let mut command = launch.command;
        let leaf = launch
            .resources
            .as_ref()
            .map(|domain| domain.bind(command.as_std_mut()))
            .transpose()
            .map_err(Error::ResourceSetup)?;
        let SpawnOptions {
            stdin_open,
            stdout,
            stderr,
            event_sink,
            control,
        } = options;
        let execution_deadline = control.as_ref().map(SpawnControl::deadline);

        command
            .stdin(if stdin_open {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(if forward.is_some() {
                Stdio::null()
            } else {
                Stdio::piped()
            })
            .kill_on_drop(true);

        #[cfg(unix)]
        aw_platform::configure_child_group(command.as_std_mut());
        #[cfg(windows)]
        aw_platform::configure_managed_process(command.as_std_mut());

        #[cfg(target_os = "linux")]
        let mut spawned = linux_spawn::spawn(command, control, event_sink).await?;
        #[cfg(not(target_os = "linux"))]
        let mut spawned = match control {
            Some(control) => control.launch(&mut command)?,
            None => spawn_attached(&mut command)?,
        };

        #[cfg(not(target_os = "linux"))]
        {
            spawned.lifecycle.sink = event_sink;
        }
        let Some(stdout_pipe) = spawned.child.stdout.take() else {
            let _ = spawned.platform.terminate();
            let _ = spawned.child.start_kill();
            return Err(Error::SetupUncertain(
                "process launched but stdout setup outcome is uncertain",
            ));
        };
        let (stderr_reader, stderr_task) = if forward.is_some() {
            (
                Reader {
                    state: Arc::new(Mutex::new(CaptureState {
                        closed: true,
                        capture: StreamCapture {
                            drain: Drain::Eof,
                            sink: SinkState::NotAttached,
                            ..Default::default()
                        },
                        ..Default::default()
                    })),
                    stop: Arc::new(Notify::new()),
                },
                None,
            )
        } else {
            let Some(stderr_pipe) = spawned.child.stderr.take() else {
                let _ = spawned.platform.terminate();
                let _ = spawned.child.start_kill();
                return Err(Error::SetupUncertain(
                    "process launched but stderr setup outcome is uncertain",
                ));
            };
            let (reader, task) = Reader::start(stderr_pipe, stderr);
            (reader, Some(task))
        };
        let stdin = spawned.child.stdin.take();
        let (stdout_reader, stdout_task) = Reader::start_forwarding(stdout_pipe, stdout, forward);
        let Spawned {
            platform,
            child,
            pid,
            #[cfg(target_os = "linux")]
            request_socket,
            custody,
            lifecycle,
        } = spawned;
        Ok(Self {
            #[cfg(target_os = "linux")]
            request_socket,
            #[cfg(all(target_os = "linux", feature = "bubblewrap"))]
            witness: launch.witness,
            leaf,
            scope: Scope::new(platform, child, pid),
            stdin,
            stdout: stdout_reader,
            stderr: stderr_reader,
            readers: [Some(stdout_task), stderr_task],
            execution_deadline,
            known_exit: None,
            known_occupancy: None,
            termination_attempted: false,
            stop_state: StopTracker::default(),
            lifecycle,
            _custody: custody,
        })
    }

    pub fn pid(&self) -> u32 {
        self.scope.pid()
    }

    pub fn resource_usage(&self) -> io::Result<Option<aw_resources::Usage>> {
        self.leaf
            .as_ref()
            .map(aw_resources::ProcessLeaf::usage)
            .transpose()
    }

    pub fn snapshot(&self) -> ProcessSnapshot {
        ProcessSnapshot {
            pid: self.pid(),
            stdout: self.stdout.snapshot(),
            stderr: self.stderr.snapshot(),
        }
    }

    fn wait_deadline(&self, fallback: Duration) -> Instant {
        self.execution_deadline.unwrap_or_else(|| {
            Instant::now()
                .checked_add(fallback)
                .unwrap_or_else(Instant::now)
        })
    }

    pub async fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.write_until(bytes, Instant::now() + Duration::from_secs(2))
            .await
    }

    /// One bounded write under the caller's original deadline. Timeout may
    /// follow a partial write; the caller must not replay uncertain input.
    pub async fn write_until(&mut self, bytes: &[u8], deadline: Instant) -> Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        if bytes.len() > MAX_STDIN_WRITE {
            return Err(Error::Limit("process input too large"));
        }
        let stdin = self
            .stdin
            .as_mut()
            .ok_or(Error::InputClosed("stdin not open"))?;
        tokio::time::timeout_at(deadline, async {
            stdin.write_all(bytes).await?;
            stdin.flush().await
        })
        .await
        .map_err(|_| Error::Timeout)??;
        Ok(())
    }

    pub fn stdin_open(&self) -> bool {
        self.stdin.is_some()
    }

    pub fn close_stdin(&mut self) {
        self.stdin.take();
    }

    pub fn termination_available(&self) -> Result<bool> {
        if self.termination_attempted {
            return Ok(false);
        }
        self.scope.ready().map(|ready| !ready).map_err(Error::Io)
    }

    pub async fn terminate(&mut self) -> Result<ProcessResult> {
        self.stop_with(StopReason::Cancelled).await
    }

    /// Host-requested semantic stop before wait ownership is consumed.
    /// The shared runtime remains the only owner that signals/reaps the Process.
    pub async fn stop_with(&mut self, reason: StopReason) -> Result<ProcessResult> {
        if !self.termination_available()? {
            return Err(Error::Conflict(
                "Process already exited or had a termination attempt; inspect original receipt",
            ));
        }
        let (stop, exit, occupancy) = self.stop(reason).await;
        Ok(self.finish(exit, Some(stop), occupancy).await)
    }

    pub async fn wait<C: Future<Output = ()>>(
        self,
        cancellation: C,
        deadline: Duration,
    ) -> ProcessResult {
        self.wait_with_stop(
            async move {
                cancellation.await;
                StopReason::Cancelled
            },
            deadline,
        )
        .await
    }

    /// Wait for natural exit or a semantic stop request. A ready request
    /// still settles an already exited leader without attributing its exit.
    pub async fn wait_with_stop(
        mut self,
        stop: impl Future<Output = StopReason>,
        deadline: Duration,
    ) -> ProcessResult {
        let absolute = self.wait_deadline(deadline);
        #[cfg(target_os = "linux")]
        if let Some(socket) = self.request_socket.take() {
            return self.wait_with_request_socket(socket, stop, absolute).await;
        }
        tokio::pin!(stop);
        let (exit, stop, occupancy) = tokio::select! {
            biased;
            reason = &mut stop => {
                let (record, exit, occupancy) = self.stop(reason).await;
                (exit, Some(record), occupancy)
            },
            _ = sleep_until(absolute) => {
                let (record, exit, occupancy) = self.stop(StopReason::Timeout).await;
                (exit, Some(record), occupancy)
            },
            result = self.settle_natural_exit() => match result {
                Ok(settled) => settled,
                Err(_) => {
                    let (record, exit, occupancy) = self.stop(StopReason::RuntimeError).await;
                    (exit, Some(record), occupancy)
                }
            },
        };
        self.finish(exit, stop, occupancy).await
    }

    #[cfg(target_os = "linux")]
    async fn wait_with_request_socket(
        mut self,
        socket: Box<request_socket::RequestSocket>,
        stop: impl Future<Output = StopReason>,
        absolute: Instant,
    ) -> ProcessResult {
        // The socket future belongs to this wait, not a detached task.
        // Drop it before any stop/reap/drain or source settlement.
        enum End {
            Ready(io::Result<()>),
            Stop(StopReason),
        }
        let end = {
            let service = async {
                socket.serve(absolute, || self.scope.ready()).await;
                // EOF/refusal retires the socket, not the Process.
                std::future::pending::<()>().await;
            };
            tokio::select! {
                biased;
                reason = stop => End::Stop(reason),
                _ = sleep_until(absolute) => End::Stop(StopReason::Timeout),
                ready = self.scope.wait_ready() => End::Ready(ready),
                _ = service => unreachable!("request service cannot resolve the Process"),
            }
        };
        let (exit, stop, occupancy) = match end {
            End::Ready(Ok(())) => match self.settle_natural_exit().await {
                Ok(settled) => settled,
                Err(_) => {
                    let (record, exit, occupancy) = self.stop(StopReason::RuntimeError).await;
                    (exit, Some(record), occupancy)
                }
            },
            End::Ready(Err(_)) => {
                let (record, exit, occupancy) = self.stop(StopReason::RuntimeError).await;
                (exit, Some(record), occupancy)
            }
            End::Stop(reason) => {
                let (record, exit, occupancy) = self.stop(reason).await;
                (exit, Some(record), occupancy)
            }
        };
        self.finish(exit, stop, occupancy).await
    }

    pub async fn wait_interactive<C: core::future::Future<Output = ()>>(
        mut self,
        cancellation: C,
        deadline: Duration,
        mut input: ProcessInputReceiver,
    ) -> ProcessResult {
        // Request sockets are qualified only for finite wait. Never retain
        // a live but unserviced broker in an interactive wait.
        #[cfg(target_os = "linux")]
        self.request_socket.take();
        let cancellation = cancellation;
        tokio::pin!(cancellation);
        let deadline = sleep_until(self.wait_deadline(deadline));
        tokio::pin!(deadline);
        let mut receiving = true;

        let (exit, stop, occupancy) = loop {
            tokio::select! {
                biased;
                _ = &mut cancellation => {
                    let (record, exit, occupancy) = self.stop(StopReason::Cancelled).await;
                    break (exit, Some(record), occupancy);
                }
                _ = &mut deadline => {
                    let (record, exit, occupancy) = self.stop(StopReason::Timeout).await;
                    break (exit, Some(record), occupancy);
                }
                command = input.rx.recv(), if receiving => {
                    let Some(command) = command else {
                        // EOF is not Process exit. Stop polling the always-ready
                        // closed channel, and let the same owner reap or stop.
                        receiving = false;
                        self.close_stdin();
                        continue;
                    };
                    match command {
                        InputCommand::Write { bytes, reply } => {
                            enum WriteOutcome {
                                Complete(Result<()>),
                                Cancelled,
                                Timeout,
                            }
                            let outcome = {
                                let write = self.write(&bytes);
                                tokio::pin!(write);
                                tokio::select! {
                                    biased;
                                    _ = &mut cancellation => WriteOutcome::Cancelled,
                                    _ = &mut deadline => WriteOutcome::Timeout,
                                    result = &mut write => WriteOutcome::Complete(result),
                                }
                            };
                            match outcome {
                                WriteOutcome::Complete(result) => {
                                    let _ = reply.send(result);
                                }
                                WriteOutcome::Cancelled => {
                                    let _ = reply.send(Err(Error::InputClosed("process input is closed")));
                                    let (record, exit, occupancy) =
                                        self.stop(StopReason::Cancelled).await;
                                    break (exit, Some(record), occupancy);
                                }
                                WriteOutcome::Timeout => {
                                    let _ = reply.send(Err(Error::Timeout));
                                    let (record, exit, occupancy) =
                                        self.stop(StopReason::Timeout).await;
                                    break (exit, Some(record), occupancy);
                                }
                            }
                        }
                        InputCommand::Close { reply } => {
                            if self.stdin_open() {
                                self.close_stdin();
                                let _ = reply.send(Ok(()));
                            } else {
                                let _ = reply.send(Err(Error::InputClosed("process input is closed")));
                            }
                        }
                    }
                }
                result = self.settle_natural_exit() => {
                    break match result {
                        Ok(settled) => settled,
                        Err(_) => {
                            let (record, exit, occupancy) =
                                self.stop(StopReason::RuntimeError).await;
                            (exit, Some(record), occupancy)
                        }
                    };
                }
            }
        };

        input.rx.close();
        while let Ok(command) = input.rx.try_recv() {
            match command {
                InputCommand::Write { reply, .. } | InputCommand::Close { reply } => {
                    let _ = reply.send(Err(Error::InputClosed("process input is closed")));
                }
            }
        }
        self.close_stdin();
        self.finish(exit, stop, occupancy).await
    }

    async fn finish(
        &mut self,
        exit: ProcessExit,
        stop: Option<StopRecord>,
        occupancy: Occupancy,
    ) -> ProcessResult {
        #[cfg(all(target_os = "linux", feature = "bubblewrap"))]
        let (exit, stop, occupancy) = match self.witness.take() {
            Some(witness) => witness.settle(exit, stop),
            None => (exit, stop, occupancy),
        };
        if let Some(leaf) = &self.leaf {
            // Sweep this launch even if a descendant left the process group.
            // Never upgrade independent containment or stop evidence.
            let empty = async {
                if leaf.populated()? {
                    leaf.terminate()?;
                    while leaf.populated()? {
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                }
                Ok::<_, io::Error>(())
            };
            if !matches!(timeout(REAP_DEADLINE, empty).await, Ok(Ok(()))) {
                self.lifecycle.cleanup = Some(Cleanup::Unknown);
            }
        }
        self.drain_output().await;
        self.lifecycle.sink = None;
        let output = self.snapshot();
        #[cfg(windows)]
        let closed_scope_empty = self.scope.platform.permanently_quiescent();
        #[cfg(unix)]
        let closed_scope_empty = false;
        ProcessResult {
            resources: self.resource_usage().ok().flatten().map(Box::new),
            closed_scope_empty,
            terminal: ProcessTerminal {
                exit,
                stop: stop.filter(|record| record.reason.is_some()),
                cleanup: self.lifecycle.cleanup,
                occupancy,
                output: ProcessOutputMeta {
                    stdout: self.stdout.capture(),
                    stderr: self.stderr.capture(),
                },
            },
            output,
        }
    }

    async fn drain_output(&mut self) {
        // One Process drain deadline covers both streams together. Sequential
        // per-stream deadlines would let two inherited FDs double the bounded
        // settlement window even though they belong to one Process lifetime.
        let drained = timeout(READER_DRAIN_DEADLINE, async {
            for task in self.readers.iter_mut().flatten() {
                if !task.is_finished() {
                    let _ = task.await;
                }
            }
        })
        .await
        .is_ok();
        if !drained {
            // The pipe is still open (commonly an inherited descendant FD).
            // Ask both readers to stop at the same Process boundary so each can
            // flush any bytes already captured in its partial sink batch.
            self.stdout.stop();
            self.stderr.stop();
            let quiesced = timeout(READER_DRAIN_DEADLINE, async {
                for task in self.readers.iter_mut().flatten() {
                    if !task.is_finished() {
                        let _ = task.await;
                    }
                }
            })
            .await
            .is_ok();
            if !quiesced {
                for task in self.readers.iter().flatten() {
                    if !task.is_finished() {
                        task.abort();
                    }
                }
                // Sink failure must never hold containment cleanup forever.
                let _ = timeout(READER_DRAIN_DEADLINE, async {
                    for task in self.readers.iter_mut().flatten() {
                        if !task.is_finished() {
                            let _ = task.await;
                        }
                    }
                })
                .await;
            }
        }
    }

    fn record_stop(&mut self, reason: Option<StopReason>, evidence: StopEvidence) -> StopRecord {
        let record = self.stop_state.record(reason, evidence);
        if let Some(sink) = &self.lifecycle.sink {
            sink.record(ExecutionLifecycleEvent::ProcessStop { record });
        }
        record
    }

    fn stop_scope(&mut self, reason: Option<StopReason>) -> StopRecord {
        use aw_platform::ScopeTermination;
        let (cleanup, evidence) = match aw_platform::terminate_observed(&mut self.scope.platform) {
            ScopeTermination::Signalled => (Cleanup::Signalled, StopEvidence::Stopped),
            ScopeTermination::NoTarget => (Cleanup::NoTarget, StopEvidence::NoTarget),
            ScopeTermination::Failed => (Cleanup::Failed, StopEvidence::Unknown),
            ScopeTermination::Unconfirmed => (Cleanup::Unknown, StopEvidence::Unknown),
        };
        self.lifecycle.cleanup.get_or_insert(cleanup);
        self.record_stop(reason, evidence)
    }

    fn remember_exit(&mut self, status: ExitStatus) -> ProcessExit {
        let exit = exit_fact(status);
        self.known_exit = Some(exit);
        exit
    }

    #[cfg(unix)]
    async fn settle_natural_exit(
        &mut self,
    ) -> Result<(ProcessExit, Option<StopRecord>, Occupancy)> {
        self.scope.wait_ready().await?;
        let occupancy = self.scope.observe();
        self.known_occupancy = Some(occupancy);
        let cleanup = self.stop_scope(None);
        let status = self.scope.reap().await?;
        let exit = self.remember_exit(status);
        Ok((exit, Some(cleanup), occupancy))
    }

    #[cfg(windows)]
    async fn settle_windows_occupancy(&mut self) -> Occupancy {
        let until = Instant::now() + WINDOWS_OCCUPANCY_SETTLE;
        loop {
            match self.scope.observe() {
                Occupancy::Empty => {
                    self.known_occupancy = Some(Occupancy::Empty);
                    return Occupancy::Empty;
                }
                Occupancy::Unknown => {
                    self.known_occupancy = Some(Occupancy::Unknown);
                    return Occupancy::Unknown;
                }
                Occupancy::Live if Instant::now() >= until => {
                    self.known_occupancy = Some(Occupancy::Live);
                    return Occupancy::Live;
                }
                Occupancy::Live => {
                    let next = (Instant::now() + WINDOWS_OCCUPANCY_POLL).min(until);
                    sleep_until(next).await;
                }
            }
        }
    }

    #[cfg(windows)]
    async fn settle_natural_exit(
        &mut self,
    ) -> Result<(ProcessExit, Option<StopRecord>, Occupancy)> {
        let status = self.scope.reap().await?;
        let exit = self.remember_exit(status);
        let occupancy = self.settle_windows_occupancy().await;
        let cleanup = self.stop_scope(None);
        Ok((exit, Some(cleanup), occupancy))
    }

    async fn settle_preexisting_exit(
        &mut self,
        reason: StopReason,
    ) -> (StopRecord, ProcessExit, Occupancy) {
        #[cfg(unix)]
        let occupancy = self.known_occupancy.unwrap_or_else(|| self.scope.observe());

        #[cfg(windows)]
        let occupancy = self
            .known_occupancy
            .unwrap_or_else(|| match self.scope.observe() {
                Occupancy::Empty => Occupancy::Empty,
                Occupancy::Live | Occupancy::Unknown => Occupancy::Unknown,
            });

        self.known_occupancy = Some(occupancy);
        self.stop_scope(None);
        let exit = if let Some(exit) = self.known_exit {
            exit
        } else {
            match timeout(REAP_DEADLINE, self.scope.reap()).await {
                Ok(Ok(status)) => self.remember_exit(status),
                _ => ProcessExit::Unknown,
            }
        };
        // The command already ended. A sweep may have hit descendants only.
        (StopRecord::no_target(reason), exit, occupancy)
    }

    async fn stop(&mut self, reason: StopReason) -> (StopRecord, ProcessExit, Occupancy) {
        self.termination_attempted = true;
        #[cfg(target_os = "linux")]
        self.request_socket.take();
        self.stdin.take();

        if self.known_exit.is_some() || matches!(self.scope.ready(), Ok(true)) {
            return self.settle_preexisting_exit(reason).await;
        }

        #[cfg(all(target_os = "linux", feature = "bubblewrap"))]
        if let Some(witness) = &mut self.witness {
            witness.before_stop();
        }
        let graceful = self.scope.graceful();
        let graceful_record = self.record_stop(Some(reason), graceful);

        #[cfg(unix)]
        if graceful != StopEvidence::Unknown
            && matches!(
                timeout(GRACEFUL_TERM, self.scope.wait_ready()).await,
                Ok(Ok(()))
            )
        {
            let occupancy = self.scope.observe();
            self.known_occupancy = Some(occupancy);
            self.stop_scope(None);
            let status = match timeout(REAP_DEADLINE, self.scope.reap()).await {
                Ok(Ok(status)) => Some(status),
                _ => None,
            };
            let exit = status
                .as_ref()
                .map_or(ProcessExit::Unknown, |status| exit_fact(*status));
            self.known_exit = Some(exit);
            let record = reconcile_stop(graceful_record, status.as_ref(), false);
            return (record, exit, occupancy);
        }

        #[cfg(windows)]
        let _ = graceful;

        // The leader may have become terminal while graceful settlement was
        // pending. Physical status established before the force stop wins.
        if matches!(self.scope.ready(), Ok(true)) {
            return self.settle_preexisting_exit(reason).await;
        }

        let mut record = self.stop_scope(Some(reason));
        if record.evidence != StopEvidence::Stopped {
            let fallback = self.scope.kill_main();
            record = self.record_stop(Some(reason), fallback);
        }
        let status = match timeout(REAP_DEADLINE, self.scope.reap()).await {
            Ok(Ok(status)) => Some(status),
            _ => None,
        };
        let exit = status
            .as_ref()
            .map_or(ProcessExit::Unknown, |status| exit_fact(*status));
        self.known_exit = Some(exit);
        record = reconcile_stop(record, status.as_ref(), true);
        (record, exit, Occupancy::Unknown)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        #[cfg(target_os = "linux")]
        self.request_socket.take();
        for reader in self.readers.iter().flatten() {
            reader.abort();
        }
        // Scope drops after this body and performs the final fail-safe
        // containment stop + main-child kill if settlement did not finish.
    }
}

fn exit_fact(status: ExitStatus) -> ProcessExit {
    if let Some(code) = status.code() {
        return ProcessExit::Code(code);
    }
    if let Some(signal) = aw_platform::exit_signal(&status) {
        return ProcessExit::Signal(signal);
    }
    ProcessExit::Unknown
}

fn reconcile_stop(mut record: StopRecord, status: Option<&ExitStatus>, force: bool) -> StopRecord {
    if record.reason.is_some()
        && record.evidence == StopEvidence::Stopped
        && status.is_some_and(|status| !aw_platform::stop_exit_matches(status, force))
    {
        // The stop operation reached live containment, but this physical main
        // exit is incompatible with our signal/marker. Retain operation evidence
        // without falsely attributing the command ending to timeout/cancel.
        record.evidence = StopEvidence::NoTarget;
    }
    record
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn prepared_process_input_publishes_only_at_commit() {
        let (input, mut receiver) = process_input_channel();
        assert!(input.same_channel(&input.clone()));
        assert!(!input.same_channel(&process_input_channel().0));
        for bytes in [Some(vec![1, 2, 3]), Some(Vec::new()), None] {
            let expected = bytes.clone();
            let prepared = input.prepare(bytes).await.unwrap();
            assert!(matches!(
                receiver.rx.try_recv(),
                Err(mpsc::error::TryRecvError::Empty)
            ));
            let receipt = prepared.commit();
            match (expected, receiver.rx.recv().await.unwrap()) {
                (Some(expected), InputCommand::Write { bytes, reply }) => {
                    assert_eq!(bytes, expected);
                    reply.send(Ok(())).unwrap();
                }
                (None, InputCommand::Close { reply }) => reply.send(Ok(())).unwrap(),
                _ => panic!("input preparation changed write versus EOF semantics"),
            }
            receipt.wait().await.unwrap();
        }
    }

    #[tokio::test]
    async fn prepared_process_input_drop_releases_capacity_without_handoff() {
        let (input, mut receiver) = process_input_channel();
        let mut reservations = Vec::new();
        for _ in 0..PROCESS_INPUT_QUEUE {
            reservations.push(input.prepare(None).await.unwrap());
        }
        assert!(matches!(
            receiver.rx.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        drop(reservations.pop());
        let replacement = timeout(Duration::from_secs(1), input.prepare(Some(vec![7])))
            .await
            .expect("dropping uncommitted input must return original queue capacity")
            .unwrap();
        assert!(matches!(
            receiver.rx.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        drop(replacement);
        drop(reservations);
        assert!(matches!(
            receiver.rx.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
    }

    #[tokio::test]
    async fn prepared_process_input_waits_on_original_queue_and_validates_before_wait() {
        let (input, mut receiver) = process_input_channel();
        let mut receipts = Vec::new();
        for index in 0..PROCESS_INPUT_QUEUE {
            receipts.push(
                input
                    .prepare(Some(vec![index as u8]))
                    .await
                    .unwrap()
                    .commit(),
            );
        }
        let pending = input.prepare(Some(vec![255]));
        tokio::pin!(pending);
        tokio::select! {
            biased;
            _ = &mut pending => panic!("full original queue must block preparation"),
            _ = tokio::task::yield_now() => {}
        }
        assert!(matches!(
            timeout(
                Duration::from_secs(1),
                input.prepare(Some(vec![0; MAX_STDIN_WRITE + 1]))
            )
            .await
            .expect("oversized input must fail before waiting for capacity"),
            Err(Error::Limit(_))
        ));
        let InputCommand::Write { bytes, reply } = receiver.rx.recv().await.unwrap() else {
            panic!("expected first queued write")
        };
        assert_eq!(bytes, [0]);
        reply.send(Ok(())).unwrap();
        let prepared = timeout(Duration::from_secs(1), &mut pending)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(receiver.rx.len(), PROCESS_INPUT_QUEUE - 1);
        receipts.push(prepared.commit());
        for expected in (1..PROCESS_INPUT_QUEUE)
            .map(|index| index as u8)
            .chain([255])
        {
            let InputCommand::Write { bytes, reply } = receiver.rx.recv().await.unwrap() else {
                panic!("expected queued write")
            };
            assert_eq!(bytes, [expected]);
            reply.send(Ok(())).unwrap();
        }
        for receipt in receipts {
            receipt.wait().await.unwrap();
        }
    }

    #[tokio::test]
    async fn prepared_process_input_preserves_closed_owner_boundaries() {
        let (input, receiver) = process_input_channel();
        drop(receiver);
        assert!(matches!(
            input.prepare(Some(vec![1])).await,
            Err(Error::InputClosed(_))
        ));
        assert!(matches!(
            input.prepare(None).await,
            Err(Error::InputClosed(_))
        ));

        let (input, receiver) = process_input_channel();
        let prepared = input.prepare(None).await.unwrap();
        drop(receiver);
        assert!(matches!(
            timeout(Duration::from_secs(1), prepared.commit().wait())
                .await
                .expect("receiver loss must settle the committed input receipt"),
            Err(Error::OwnerGone(_))
        ));

        let (input, mut receiver) = process_input_channel();
        let receipt = input.prepare(Some(vec![1])).await.unwrap().commit();
        let InputCommand::Write { reply, .. } = receiver.rx.recv().await.unwrap() else {
            panic!("expected queued write")
        };
        reply
            .send(Err(Error::InputClosed("interrupted owner write")))
            .unwrap();
        assert!(matches!(
            receipt.wait().await,
            Err(Error::InputClosed("interrupted owner write"))
        ));

        let (input, mut receiver) = process_input_channel();
        let receipt = input.prepare(None).await.unwrap().commit();
        let InputCommand::Close { reply } = receiver.rx.recv().await.unwrap() else {
            panic!("expected queued EOF")
        };
        reply.send(Ok(())).unwrap();
        drop(receiver);
        timeout(Duration::from_secs(1), receipt.wait())
            .await
            .expect("available factual response wins over subsequent owner closure")
            .unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn weak_direct_unix_negative_is_unknown() {
        assert_eq!(occupancy(Ok(false)), Occupancy::Unknown);
        assert_eq!(occupancy(Ok(true)), Occupancy::Live);
        assert_eq!(
            occupancy(Err(io::Error::other("unavailable"))),
            Occupancy::Unknown
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn interactive_sender_drop_drains_queued_input_and_reaps_at_eof() {
        let mut cmd = Command::new("/bin/sh");
        cmd.args([
            "-c",
            "IFS= read -r line || exit 2; if IFS= read -r extra; then exit 3; fi; printf '%s' \"$line\"",
        ]);
        let process = Process::spawn(
            cmd,
            SpawnOptions {
                stdin_open: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let (input, receiver) = process_input_channel();
        let receipt = input
            .prepare(Some(b"hello\n".to_vec()))
            .await
            .unwrap()
            .commit();
        drop(input);
        // The outstanding receipt also holds a sender. Observing the write
        // drops it so the receiver can see EOF after draining the command.
        let (result, written) = timeout(Duration::from_secs(5), async {
            tokio::join!(
                process.wait_interactive(std::future::pending(), Duration::from_secs(15), receiver),
                receipt.wait(),
            )
        })
        .await
        .expect("EOF must not leave the Process waiting for its deadline");
        written.unwrap();
        assert_eq!(result.terminal.exit, ProcessExit::Code(0));
        assert_eq!(result.terminal.stop_reason(), None);
        assert_eq!(result.output.stdout.head, b"hello");
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    #[ignore = "requires a disposable delegated aw-owner unit and AW_BASH"]
    async fn delegated_oom_keeps_stop_provenance() {
        let domain = aw_resources::ResourceDomain::new(
            "memory-max=32MiB,swap-max=0,cpu-quota=20%,tasks-max=4"
                .parse()
                .unwrap(),
        );
        let mut cmd = Command::new(std::env::var_os("AW_BASH").unwrap());
        cmd.env_clear().arg("-c").arg(
            r#"
            set -eu
            IFS=: read -r id controllers group < /proc/self/cgroup
            test "$(<"/sys/fs/cgroup$group/../memory.max")" = 33554432
            for ((i=0;i<40000;i++)); do :; done
            printf -v bounded '%67108864s' ''
        "#,
        );
        let launch = Launch::direct(cmd).in_domain(&domain).unwrap();
        let process = Process::spawn_prepared(
            launch,
            SpawnOptions::default(),
            ContainmentRequirement::BestAvailable,
        )
        .await
        .unwrap();
        let result = process
            .wait(std::future::pending(), Duration::from_secs(10))
            .await;
        assert_eq!(result.terminal.exit, ProcessExit::Signal(9));
        assert_eq!(result.terminal.stop_reason(), None);
        let usage = result.resources.unwrap();
        assert_eq!(usage.oom_kills, Some(1));
        assert_eq!(domain.usage().unwrap().tasks, Some(0));
        assert!(domain.usage().unwrap().throttled_usec.unwrap() > 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn failed_stdin_after_exit_preserves_the_original_terminal_and_output() {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "printf done; exit 9"]);
        let mut process = Process::spawn(
            cmd,
            SpawnOptions {
                stdin_open: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        timeout(Duration::from_secs(5), process.scope.wait_ready())
            .await
            .unwrap()
            .unwrap();
        assert!(process.write(b"late").await.is_err());
        let result = process
            .wait_with_stop(
                std::future::ready(StopReason::RuntimeError),
                Duration::from_secs(5),
            )
            .await;
        assert_eq!(result.terminal.exit, ProcessExit::Code(9));
        assert_eq!(result.terminal.stop_reason(), None);
        assert_eq!(result.output.stdout.head, b"done");
        assert!(result.terminal.output.complete());
        assert!(!result.closed_scope_empty());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn lost_protocol_reader_drains_without_a_transcript() {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "printf '%131072s' x; printf diagnostic >&2"]);
        let (process, reader) = Process::spawn_protocol(cmd, ContainmentRequirement::BestAvailable)
            .await
            .unwrap();
        drop(reader);
        let result = process
            .wait(std::future::pending(), Duration::from_secs(5))
            .await;
        assert_eq!(result.terminal.exit, ProcessExit::Code(0));
        assert_eq!(result.output.stdout.total_bytes, 131072);
        assert!(result.output.stdout.head.is_empty() && result.output.stdout.tail.is_empty());
        assert!(!result.terminal.output.stdout.complete());
        assert!(result.terminal.output.stderr.complete());
        assert_eq!(result.output.stderr.total_bytes, 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn required_closed_scope_refuses_direct_unix_before_launch() {
        // Even an invalid program must be rejected by containment,
        // before the OS spawn or a provider launch fence can run.
        let command = Command::new("/definitely/not/an/aw-process-command");
        let control = SpawnControl::new_fenced(
            Instant::now() + Duration::from_secs(3),
            || false,
            std::future::pending(),
            |_| panic!("unsupported containment must not enter launch fence"),
        );
        let requirement = ContainmentRequirement::ClosedDescendants
            .intersect(ContainmentRequirement::BestAvailable);
        assert!(matches!(
            Process::spawn_with_containment(
                command,
                SpawnOptions {
                    control: Some(control),
                    ..Default::default()
                },
                requirement,
            )
            .await,
            Err(error @ Error::ContainmentUnavailable) if error.proves_no_start()
        ));
        // Even a likely missing executable is not a typed pre-launch refusal.
        let control = SpawnControl::new(
            Instant::now() + Duration::from_secs(3),
            || false,
            std::future::pending(),
        );
        let launch = Launch::direct(Command::new("/definitely/not/an/aw-process-command"));
        assert!(matches!(
            launch.capture(CaptureLimits::per_stream(0)).spawn(control).await,
            Err(error @ Error::Io(_)) if !error.proves_no_start()
        ));
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn spawn_lane_rechecks_cancellation_before_exec() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let probes = AtomicUsize::new(0);
        let control = SpawnControl::new(
            Instant::now() + Duration::from_secs(3),
            // Queue admission and lane entry pass; the final check must
            // still run when there is no external authority fence.
            move || probes.fetch_add(1, Ordering::Relaxed) >= 2,
            std::future::pending(),
        );
        let command = Command::new("/definitely/not/an/aw-process-command");
        let error = match Process::spawn(
            command,
            SpawnOptions {
                control: Some(control),
                ..Default::default()
            },
        )
        .await
        {
            Ok(_) => panic!("lane-side recheck must suppress exec"),
            Err(error) => error,
        };
        assert!(matches!(error, Error::CancelledBeforeSpawn));

        // Once the synchronous authority fence is entered, cancellation
        // still wins before the real OS call (an invalid program would
        // otherwise give Io). No authority callback fabricates a result.
        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let probe = cancelled.clone();
        let control = SpawnControl::new_fenced(
            Instant::now() + Duration::from_secs(3),
            move || probe.load(Ordering::Acquire),
            std::future::pending(),
            move |spawn| {
                cancelled.store(true, Ordering::Release);
                spawn.spawn();
            },
        );
        let error = match Process::spawn(
            Command::new("/definitely/not/an/aw-process-command"),
            SpawnOptions {
                control: Some(control),
                ..Default::default()
            },
        )
        .await
        {
            Ok(_) => panic!("fenced cancellation must suppress exec"),
            Err(error) => error,
        };
        assert!(matches!(error, Error::CancelledBeforeSpawn));
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn anonymous_capabilities_follow_the_original_spawn_lifetime() {
        use std::{
            os::unix::fs::MetadataExt as _,
            sync::atomic::{AtomicBool, Ordering},
        };
        let bash = std::env::var_os("AW_BASH")
            .or_else(|| option_env!("AW_DEFAULT_BASH").map(Into::into))
            .or_else(|| {
                ["/bin/bash", "/usr/bin/bash"]
                    .into_iter()
                    .find(|path| std::path::Path::new(path).is_file())
                    .map(Into::into)
            })
            .expect("host-approved test Bash");
        // Actual OS spawn, no named artifact; verify exact parent object is
        // retired on success, refusal and late cancellation. Compare identity
        // rather than FD number (other tests can reuse the number).
        for file in [true, false] {
            for (cancel, refuse) in [(false, false), (true, false), (false, true)] {
                let cancelled = Arc::new(AtomicBool::new(false));
                let probe = cancelled.clone();
                let observed = Arc::new(Mutex::new(None));
                let inspect = observed.clone();
                let mut command = Command::new(&bash);
                command.env_clear().args(["--noprofile", "--norc", "-c", if file {
                    r#"IFS= read -r payload < "$AW_TEST_FILE" && [[ $payload == reviewed && ! -x "$AW_TEST_FILE" ]] || exit 40
                    if { printf changed > "$AW_TEST_FILE"; } 2>/dev/null; then exit 41; fi
                    printf ok"#
                } else {
                    r#"IFS= read -r -u "$AW_TEST_SOCKET" payload && [[ $payload == reviewed ]] || exit 40
                    if IFS= read -r -u "$AW_TEST_SOCKET" extra; then exit 41; fi
                    printf ok"#
                }]);
                let control = SpawnControl::new_fenced(
                    Instant::now() + Duration::from_secs(5),
                    move || probe.load(Ordering::Acquire),
                    std::future::pending(),
                    move |mut spawn| {
                        let name = if file {
                            "AW_TEST_FILE"
                        } else {
                            "AW_TEST_SOCKET"
                        };
                        let result = if file {
                            spawn.insert_reserved_file(
                                name,
                                b"reviewed
",
                            )
                        } else {
                            spawn.insert_reserved_socket(
                                name,
                                b"reviewed
",
                            )
                        };
                        if result.is_err() {
                            return;
                        }
                        let locator = spawn
                            .command
                            .as_std()
                            .get_envs()
                            .find_map(|(key, value)| (key == name).then_some(value).flatten())
                            .and_then(|value| value.to_str())
                            .unwrap();
                        let fd: i32 = locator.rsplit('/').next().unwrap().parse().unwrap();
                        let path = format!("/proc/self/fd/{fd}");
                        let meta = std::fs::metadata(&path).unwrap();
                        // SAFETY: this descriptor is owned by the current
                        // spawn command; querying its flags does not mutate it.
                        let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
                        *inspect.lock().unwrap() = Some((path, meta.dev(), meta.ino(), flags));
                        if cancel {
                            cancelled.store(true, Ordering::Release);
                        }
                        if !refuse {
                            spawn.spawn();
                        }
                    },
                );
                let result = Process::spawn(
                    command,
                    SpawnOptions {
                        control: Some(control),
                        ..Default::default()
                    },
                )
                .await;
                let (path, device, inode, flags) = observed
                    .lock()
                    .unwrap()
                    .take()
                    .expect("real anonymous projection");
                assert!(flags >= 0 && flags & libc::FD_CLOEXEC != 0);
                assert!(!std::fs::metadata(path)
                    .is_ok_and(|meta| meta.dev() == device && meta.ino() == inode));
                if cancel {
                    assert!(matches!(result, Err(Error::CancelledBeforeSpawn)));
                } else if refuse {
                    assert!(matches!(result, Err(Error::DeniedBeforeSpawn)));
                } else {
                    let result = result
                        .unwrap()
                        .wait(std::future::pending::<()>(), Duration::from_secs(3))
                        .await;
                    assert_eq!(
                        result.terminal.exit,
                        ProcessExit::Code(0),
                        "{:?}",
                        result.output.stderr
                    );
                    assert_eq!(result.output.stdout.head, b"ok");
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn request_socket_retires_with_original_process_and_rechecks_cancel_before_reply() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        struct Retired(Arc<AtomicBool>);
        impl Drop for Retired {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
            }
        }

        let bash = std::env::var_os("AW_BASH")
            .or_else(|| option_env!("AW_DEFAULT_BASH").map(Into::into))
            .or_else(|| {
                ["/bin/bash", "/usr/bin/bash"]
                    .into_iter()
                    .find(|path| std::path::Path::new(path).is_file())
                    .map(Into::into)
            })
            .expect("host-approved test Bash");
        for (cancel_before_spawn, cancel_before_reply) in
            [(false, false), (true, false), (false, true)]
        {
            let retired = Arc::new(AtomicBool::new(false));
            let cancelled = Arc::new(AtomicBool::new(false));
            let signal = Arc::new(Notify::new());
            let replies = Arc::new(AtomicUsize::new(0));
            let mut command = Command::new(&bash);
            command.env_clear().args(["--noprofile", "--norc", "-c", if cancel_before_reply {
                r#"fd=$AW_TEST_REQUEST; printf S >&"$fd"; IFS= read -r -u "$fd" unexpected; while :; do :; done"#
            } else {
                r#"fd=$AW_TEST_REQUEST
                   printf S >&"$fd" && IFS= read -r -u "$fd" first && [[ $first == ok ]] || exit 30
                   printf S >&"$fd" && IFS= read -r -u "$fd" second && [[ $second == ok ]] || exit 31
                   printf X >&"$fd" || exit 32
                   if IFS= read -r -u "$fd" unexpected; then exit 33; fi
                   printf done"#
            }]);
            let witness = Retired(retired.clone());
            let probe = cancelled.clone();
            let handler_cancel = cancelled.clone();
            let handler_signal = signal.clone();
            let handler_replies = replies.clone();
            let control = SpawnControl::new_fenced(
                Instant::now() + Duration::from_secs(5),
                move || probe.load(Ordering::Acquire),
                std::future::pending(),
                move |spawn| {
                    if cancel_before_spawn {
                        handler_cancel.store(true, Ordering::Release);
                    }
                    let _ = spawn.spawn_with_request_socket(
                        "AW_TEST_REQUEST",
                        move |request, reply| {
                            let _held = &witness;
                            if request != b'S' {
                                return Err(io::Error::other("refused"));
                            }
                            if cancel_before_reply {
                                handler_cancel.store(true, Ordering::Release);
                                handler_signal.notify_one();
                            }
                            reply(b"ok\n")?;
                            handler_replies.fetch_add(1, Ordering::Relaxed);
                            Ok(())
                        },
                    );
                },
            );
            let result = Process::spawn(
                command,
                SpawnOptions {
                    control: Some(control),
                    ..Default::default()
                },
            )
            .await;
            if cancel_before_spawn {
                assert!(matches!(result, Err(Error::CancelledBeforeSpawn)));
                assert_eq!(replies.load(Ordering::Relaxed), 0);
            } else {
                let result = result
                    .unwrap()
                    .wait(signal.notified(), Duration::from_secs(5))
                    .await;
                if cancel_before_reply {
                    assert_eq!(result.terminal.stop_reason(), Some(StopReason::Cancelled));
                    assert_eq!(replies.load(Ordering::Relaxed), 0);
                } else {
                    assert_eq!(
                        result.terminal.exit,
                        ProcessExit::Code(0),
                        "{:?}",
                        result.output.stderr
                    );
                    assert_eq!(result.output.stdout.head, b"done");
                    assert_eq!(replies.load(Ordering::Relaxed), 2);
                }
            }
            assert!(
                retired.load(Ordering::Acquire),
                "request handler outlived original Process"
            );
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn bounded_capture_never_returns_a_truncated_success() {
        let mut command = Command::new("/bin/sh");
        command
            .env_clear()
            .current_dir("/")
            .args(["-c", r"printf '\377\000x'; printf 'abcd' >&2; exit 7"]);
        let control = SpawnControl::new(
            Instant::now() + Duration::from_secs(5),
            || false,
            std::future::pending(),
        );
        let running = Launch::direct(command)
            .capture(CaptureLimits::per_stream(3))
            .spawn(control)
            .await
            .unwrap();
        assert_ne!(running.pid(), 0);
        let result = running.wait(std::future::pending()).await;
        assert_eq!(result.stdout.unwrap(), b"\xff\0x");
        assert_eq!(result.stderr, Err(CaptureError::Overflow));
        assert_eq!(result.process.terminal.exit, ProcessExit::Code(7));
        assert_eq!(result.process.terminal.output.stderr.exact_total(), Some(4));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn controlled_spawn_reuses_one_absolute_deadline() {
        let deadline = Instant::now() + Duration::from_millis(120);
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "sleep 5"]);
        let process = Process::spawn(
            command,
            SpawnOptions {
                control: Some(SpawnControl::new(
                    deadline,
                    || false,
                    std::future::pending(),
                )),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let started = Instant::now();
        let result = process
            .wait(std::future::pending::<()>(), Duration::from_secs(5))
            .await;
        assert_eq!(result.terminal.stop_reason(), Some(StopReason::Timeout));
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "wait restarted the full fallback timeout"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn process_lifetime_spawn_parent_survives_submitting_thread_exit() {
        use std::{
            os::unix::process::CommandExt as _,
            path::PathBuf,
            sync::mpsc,
            thread,
            time::{SystemTime, UNIX_EPOCH},
        };

        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let marker: PathBuf =
            std::env::temp_dir().join(format!("aw-process-parent-{}-{suffix}", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        let script = format!(
            "sleep 0.15; printf survived > '{}'; sleep 5",
            marker.display()
        );
        let (tx, rx) = mpsc::sync_channel(1);
        thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let process = runtime.block_on(async move {
                let mut command = Command::new("/bin/sh");
                command.args(["-c", &script]);
                // SAFETY: prctl is async-signal-safe and this callback performs
                // no allocation or lock acquisition in the child.
                unsafe {
                    command.as_std_mut().pre_exec(|| {
                        if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                            return Err(io::Error::last_os_error());
                        }
                        Ok(())
                    });
                }
                Process::spawn(command, SpawnOptions::default())
                    .await
                    .unwrap()
            });
            tx.send(process).unwrap();
            // Dropping this runtime and ending this OS thread would kill the
            // child if the request thread itself were still the fork parent.
        })
        .join()
        .unwrap();

        let process = rx.recv().unwrap();
        thread::sleep(Duration::from_millis(350));
        assert_eq!(std::fs::read(&marker).unwrap(), b"survived");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async move {
            let mut process = process;
            let _ = process.terminate().await;
        });
        let _ = std::fs::remove_file(marker);
    }

    #[cfg(unix)]
    #[test]
    fn incompatible_exit_does_not_acquire_stop_cause() {
        use std::os::unix::process::ExitStatusExt as _;

        let status = ExitStatus::from_raw(0);
        let record = reconcile_stop(
            StopRecord::stopped(StopReason::Cancelled),
            Some(&status),
            true,
        );
        assert_eq!(record.reason, Some(StopReason::Cancelled));
        assert_eq!(record.terminal_reason(), None);
    }

    #[derive(Clone)]
    struct RecordingSink(Arc<Mutex<Vec<u8>>>);

    impl OutputSink for RecordingSink {
        fn discard_if_full(&mut self, _seen: u64) -> std::result::Result<bool, SinkError> {
            Ok(false)
        }

        fn append(&mut self, bytes: &[u8]) -> std::result::Result<usize, SinkError> {
            self.0
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn observe_after_failure(&mut self, _seen: u64) -> std::result::Result<(), SinkError> {
            Ok(())
        }

        fn mark_failed(&mut self) {}

        fn finish(&mut self) -> std::result::Result<(), SinkError> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn reader_publishes_small_sink_batches_while_pipe_is_open() {
        let retained = Arc::new(Mutex::new(Vec::new()));
        let (mut producer, input) = tokio::io::duplex(64);
        let (reader, task) = Reader::start(input, Some(Box::new(RecordingSink(retained.clone()))));

        for (chunk, expected) in [
            (b"one".as_slice(), b"one".as_slice()),
            (b"two".as_slice(), b"onetwo".as_slice()),
        ] {
            producer.write_all(chunk).await.unwrap();
            timeout(Duration::from_secs(2), async {
                loop {
                    if retained.lock().unwrap().as_slice() == expected {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .expect("small batch must be retained before EOF");
            assert!(!reader.snapshot().closed);
        }

        producer.write_all(b"end").await.unwrap();
        drop(producer);
        task.await.unwrap();
        assert_eq!(retained.lock().unwrap().as_slice(), b"onetwoend");
        let snapshot = reader.snapshot();
        assert!(snapshot.closed);
        assert!(!snapshot.read_failed);
        assert_eq!(snapshot.total_bytes, 9);
    }

    #[tokio::test]
    async fn reader_stop_flushes_partial_sink_batch_before_incomplete() {
        let retained = Arc::new(Mutex::new(Vec::new()));
        let (mut producer, input) = tokio::io::duplex(64);
        let (reader, task) = Reader::start(input, Some(Box::new(RecordingSink(retained.clone()))));

        producer.write_all(b"done").await.unwrap();
        for _ in 0..32 {
            if reader.snapshot().total_bytes == 4 {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert_eq!(reader.snapshot().total_bytes, 4);

        // Keep the producer open: this models an inherited descendant FD that
        // prevents EOF after the main command has already exited.
        reader.stop();
        task.await.unwrap();

        assert_eq!(
            retained
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .as_slice(),
            b"done"
        );
        let snapshot = reader.snapshot();
        assert!(snapshot.closed);
        assert!(snapshot.read_failed, "forced bounded drain is incomplete");
    }

    #[test]
    fn capture_page_never_crosses_missing_middle() {
        let mut capture = CaptureState::default();
        capture.append(&vec![b'a'; CAPTURE_HEAD + CAPTURE_TAIL + 1024]);
        capture.closed = true;
        let snapshot = capture.snapshot();
        let gap = snapshot.retained_gap().expect("capture should have a gap");
        assert!(matches!(
            snapshot.page(gap.0, 1),
            Err(OutputPageError::Gap { .. })
        ));
        assert!(snapshot.page(0, 1024).is_ok());
        assert!(snapshot.page(gap.1, 1024).is_ok());
    }
}
