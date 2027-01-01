//! Exact command bytes over the normal supervised Process lifetime.
use super::*;
use tokio::sync::oneshot;

/// Raw bytes. Zero accepts only an empty stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaptureLimits {
    pub stdout: usize,
    pub stderr: usize,
}

impl CaptureLimits {
    pub const fn per_stream(bytes: usize) -> Self {
        Self {
            stdout: bytes,
            stderr: bytes,
        }
    }
}

#[must_use]
pub struct Capture {
    launch: Launch,
    limits: CaptureLimits,
    minimum: ContainmentRequirement,
    events: Option<Arc<dyn ExecutionEventSink>>,
}

impl Launch {
    /// Closed stdin, bounded streams, no new supervisor or runtime.
    pub fn capture(self, limits: CaptureLimits) -> Capture {
        Capture {
            launch: self,
            limits,
            minimum: ContainmentRequirement::BestAvailable,
            events: None,
        }
    }
}

impl Capture {
    pub fn require(mut self, minimum: ContainmentRequirement) -> Self {
        self.minimum = self.minimum.intersect(minimum);
        self
    }
    pub fn events(mut self, sink: Arc<dyn ExecutionEventSink>) -> Self {
        self.events = Some(sink);
        self
    }
    /// Retain the handle through registration and settlement. Only
    /// Error::proves_no_start certifies that a failed launch never started.
    pub async fn spawn(self, control: SpawnControl) -> Result<CapturingProcess> {
        let (out, stdout) = Buffer::channel(self.limits.stdout);
        let (err, stderr) = Buffer::channel(self.limits.stderr);
        let process = Process::spawn_prepared(
            self.launch,
            SpawnOptions {
                stdout: Some(Box::new(out)),
                stderr: Some(Box::new(err)),
                event_sink: self.events,
                control: Some(control),
                stdin_open: false,
            },
            self.minimum,
        )
        .await?;
        Ok(CapturingProcess {
            process,
            stdout,
            stderr,
        })
    }
}

#[must_use = "wait or stop to obtain Process settlement evidence"]
pub struct CapturingProcess {
    process: Process,
    stdout: Pending,
    stderr: Pending,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureError {
    Overflow,
    Incomplete,
}

type Bytes = std::result::Result<Vec<u8>, CaptureError>;

/// Exit, containment, resource and drain facts survive a stream failure.
pub struct CapturedProcess {
    pub process: ProcessResult,
    pub stdout: Bytes,
    pub stderr: Bytes,
}

impl CapturingProcess {
    pub fn pid(&self) -> u32 {
        self.process.pid()
    }

    pub async fn wait(self, cancelled: impl Future<Output = ()>) -> CapturedProcess {
        self.settle(async {
            cancelled.await;
            StopReason::Cancelled
        })
        .await
    }
    pub async fn stop(self, reason: StopReason) -> CapturedProcess {
        self.settle(std::future::ready(reason)).await
    }
    async fn settle(self, stop: impl Future<Output = StopReason>) -> CapturedProcess {
        // SpawnControl always supplied the absolute deadline. No second timeout.
        let process = self.process.wait_with_stop(stop, Duration::ZERO).await;
        CapturedProcess {
            stdout: self.stdout.finish(process.terminal.output.stdout),
            stderr: self.stderr.finish(process.terminal.output.stderr),
            process,
        }
    }
}

struct Pending {
    limit: usize,
    bytes: oneshot::Receiver<Vec<u8>>,
}
impl Pending {
    fn finish(mut self, capture: StreamCapture) -> Bytes {
        if capture.observed_bytes > self.limit as u64 {
            return Err(CaptureError::Overflow);
        }
        // Never wait on a writer after the supervisor's drain deadline.
        if !capture.complete() || capture.sink != SinkState::Finished || capture.truncated {
            return Err(CaptureError::Incomplete);
        }
        let bytes = self
            .bytes
            .try_recv()
            .map_err(|_| CaptureError::Incomplete)?;
        if bytes.len() as u64 != capture.observed_bytes {
            return Err(CaptureError::Incomplete);
        }
        Ok(bytes)
    }
}

struct Buffer {
    limit: usize,
    bytes: Vec<u8>,
    tx: Option<oneshot::Sender<Vec<u8>>>,
}
impl Buffer {
    fn channel(limit: usize) -> (Self, Pending) {
        let (tx, bytes) = oneshot::channel();
        (
            Self {
                limit,
                bytes: Vec::new(),
                tx: Some(tx),
            },
            Pending { limit, bytes },
        )
    }
}
impl OutputSink for Buffer {
    fn discard_if_full(&mut self, _: u64) -> std::result::Result<bool, SinkError> {
        Ok(self.bytes.len() == self.limit)
    }
    fn append(&mut self, bytes: &[u8]) -> std::result::Result<usize, SinkError> {
        let n = bytes.len().min(self.limit - self.bytes.len());
        let required = self.bytes.len() + n;
        if required > self.bytes.capacity() {
            let target = required
                .max(self.bytes.capacity().saturating_mul(2))
                .min(self.limit);
            self.bytes
                .try_reserve_exact(target - self.bytes.len())
                .map_err(|_| SinkError)?;
        }
        self.bytes.extend_from_slice(&bytes[..n]);
        Ok(n)
    }
    fn observe_after_failure(&mut self, _: u64) -> std::result::Result<(), SinkError> {
        Ok(())
    }
    fn mark_failed(&mut self) {
        self.tx = None;
    }
    fn finish(&mut self) -> std::result::Result<(), SinkError> {
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(std::mem::take(&mut self.bytes));
        }
        Ok(())
    }
}
