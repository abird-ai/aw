//! Private process transport for one resident Agent. The owner retains the
//! lease across Turns; a failed lease never creates a replacement process.
use super::{Child, Prepared, SandboxProfile, WorkerKind};
use aw_agent_core::{
    resident::{self, Channel, SessionExecutor, SessionWorker, WorkerImage},
    CancellationToken, Error, JournalFuture, Result,
};
use aw_process::worker::{read_frame, write_frame, Worker, MAX_FRAME_BYTES};
use std::{io, path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    process::Command,
    sync::{mpsc, oneshot, Semaphore},
    task::JoinHandle,
    time::timeout,
};

const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(120);
const LOST: Error = Error::Unavailable("Session worker unavailable");

// A plain worker must not satisfy a sandboxed launch, even with a miswired entry.
fn protocol(sandboxed: bool) -> Result<(&'static str, &'static [u8])> {
    if !sandboxed {
        return Ok(("__aw-session-worker-v1", b"aw-session-ready-v2"));
    }
    if !cfg!(target_os = "linux") {
        return Err(Error::Unavailable(
            "sandboxed Session workers require Linux",
        ));
    }
    Ok((
        "__aw-session-worker-v1-sandboxed",
        b"aw-session-ready-v2-sandboxed",
    ))
}

/// Trusted re-exec configuration. Opening a lease does not launch the image.
#[derive(Clone)]
pub struct SessionProcess {
    executable: PathBuf,
    argument: &'static str,
    ready: &'static [u8],
    slots: Arc<Semaphore>,
    policy: Option<Arc<super::Resources>>,
    domain: Option<super::ResourceDomain>,
    worker: super::Worker,
}

impl Prepared<'_> {
    /// Activate a private or direct Session after binding its component routes.
    /// Shared and inherited process residences require their actual Group handle.
    /// No executable is opened on the direct path.
    pub fn activate(
        self,
        mut agent: aw_agent_core::Agent,
        executable: &std::path::Path,
    ) -> Result<aw_agent_core::Agent> {
        if agent.session_executor().is_some() {
            return Err(Error::Conflict("Agent already has a Session executor"));
        }
        let executor = if let Some(worker) = self.worker() {
            if self.child_grant().is_some_and(|grant| {
                matches!(grant.offer().child(), Child::Shared(_) | Child::WithParent)
            }) {
                return Err(Error::Denied("an existing Agent group is required"));
            }
            self.require_components(&agent)?;
            let mut process = SessionProcess::for_worker(executable.into(), worker)?;
            process.domain = self.domain.clone();
            Some(Arc::new(process) as Arc<dyn SessionExecutor>)
        } else {
            None
        };
        agent.bind_execution_owner(self.session().binding().clone())?;
        agent.set_session_executor(executor);
        Ok(agent)
    }
}

impl SessionProcess {
    pub fn for_worker(executable: PathBuf, worker: &super::Worker) -> Result<Self> {
        let mut process = match (worker.kind(), worker.thread_count(), worker.profile()) {
            (WorkerKind::Process, 1, None) => Self::new(executable, false),
            (WorkerKind::SandboxedProcess, 1, Some(SandboxProfile::Compute)) => {
                Self::new(executable, true)
            }
            _ => Err(Error::Unavailable("unsupported private Session worker")),
        }?;
        process.worker = worker.clone();
        Ok(process)
    }

    /// Reusable listener policy: instantiate a fresh aggregate for each Agent.
    pub fn resources(mut self, limits: super::Resources) -> Result<Self> {
        limits.validate()?;
        self.policy = Some(Arc::new(limits));
        Ok(self)
    }

    /// Bind the exact live parent, including a delegated subagent or its Jobs.
    pub fn in_domain(mut self, domain: super::ResourceDomain) -> Self {
        self.domain = Some(domain);
        self
    }

    pub fn new(executable: PathBuf, sandboxed: bool) -> Result<Self> {
        if !executable.is_absolute() {
            return Err(Error::Config(
                "Session worker executable must be an absolute path".into(),
            ));
        }
        let (argument, ready) = protocol(sandboxed)?;
        Ok(Self {
            executable,
            argument,
            ready,
            slots: Arc::new(Semaphore::new(32)),
            policy: None,
            domain: None,
            worker: if sandboxed {
                super::Worker::sandboxed(SandboxProfile::Compute)
            } else {
                super::Worker::process()
            },
        })
    }

    /// Share one capacity ceiling across listeners, controllers and detached
    /// work. Acquire before launch; never queue a child behind its own parent.
    pub fn with_capacity(mut self, slots: Arc<Semaphore>) -> Self {
        self.slots = slots;
        self
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.executable);
        command.arg(self.argument).env_clear().current_dir("/");
        #[cfg(target_os = "linux")]
        aw_platform::prepare_session_worker(command.as_std_mut());
        command
    }
}

impl SessionExecutor for SessionProcess {
    fn for_agent(&self) -> Option<Arc<dyn SessionExecutor>> {
        let limits = self.policy.as_deref()?;
        let mut bound = self.clone();
        bound.domain = super::budget(self.domain.as_ref(), Some(limits));
        bound.policy = None;
        Some(Arc::new(bound))
    }

    fn resource_domain(&self) -> Option<&super::ResourceDomain> {
        self.domain.as_ref()
    }

    fn open(&self) -> Box<dyn SessionWorker> {
        if let Some(bound) = self.for_agent() {
            return bound.open();
        }
        Box::new(Lease {
            process: self.clone(),
            stopped: CancellationToken::new(),
            broker: None,
        })
    }
}

struct Lease {
    process: SessionProcess,
    stopped: CancellationToken,
    broker: Option<Broker>,
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.stopped.cancel();
    }
}

struct Broker {
    writes: mpsc::Sender<Write>,
    responses: mpsc::Receiver<Vec<u8>>,
    // Signal shutdown rather than aborting the task during reap.
    task: JoinHandle<Result<()>>,
}

struct Write {
    frame: Vec<u8>,
    complete: oneshot::Sender<()>,
}

// Covers abandoned startup, task loss and writes cancelled before acknowledgement.
struct StopOnDrop {
    token: CancellationToken,
    armed: bool,
}

impl StopOnDrop {
    fn new(token: &CancellationToken) -> Self {
        Self {
            token: token.clone(),
            armed: true,
        }
    }
}

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        if self.armed {
            self.token.cancel();
        }
    }
}

impl SessionWorker for Lease {
    fn start(&mut self) -> JournalFuture<'_, ()> {
        Box::pin(async move {
            if self.stopped.is_cancelled() {
                return Err(LOST);
            }
            if self.broker.is_some() {
                return Ok(());
            }
            let permit = self
                .process
                .slots
                .clone()
                .try_acquire_owned()
                .map_err(|_| Error::Unavailable("Session worker capacity exhausted"))?;
            let exit = StopOnDrop::new(&self.stopped);
            let (writes, requests) = mpsc::channel(1);
            let (frames, responses) = mpsc::channel(1);
            let bootstrap = super::broker::Bootstrap::Session(permit, self.process.ready);
            let task = super::broker::start(
                self.process.command(),
                self.process.worker.domain(self.process.domain.as_ref()),
                bootstrap,
                move |worker| Box::pin(supervise(worker, requests, frames, exit)),
            )
            .await?;
            self.broker = Some(Broker {
                writes,
                responses,
                task,
            });
            Ok(())
        })
    }

    fn send<'a>(&'a mut self, frame: &'a [u8]) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            let broker = self.broker.as_ref().ok_or(LOST)?;
            if self.stopped.is_cancelled() {
                return Err(LOST);
            }
            let mut pending = StopOnDrop::new(&self.stopped);
            if frame.len() > MAX_FRAME_BYTES {
                return Err(Error::Limit("Session worker frame too large"));
            }
            let (complete, written) = oneshot::channel();
            broker
                .writes
                .try_send(Write {
                    frame: frame.to_vec(),
                    complete,
                })
                .map_err(|_| LOST)?;
            timeout(WRITE_TIMEOUT, written)
                .await
                .map_err(|_| Error::Timeout)?
                .map_err(|_| LOST)?;
            pending.armed = false;
            Ok(())
        })
    }

    fn recv(&mut self) -> JournalFuture<'_, Vec<u8>> {
        Box::pin(async move {
            let broker = self.broker.as_mut().ok_or(LOST)?;
            // Time only a requested response, never idle time or provider work.
            tokio::select! {
                biased;
                _ = self.stopped.cancelled() => Err(LOST),
                result = timeout(RESPONSE_TIMEOUT, broker.responses.recv()) => match result {
                    Ok(Some(frame)) => Ok(frame),
                    Ok(None) => Err(LOST),
                    Err(_) => {
                        self.stopped.cancel();
                        Err(Error::Timeout)
                    }
                },
            }
        })
    }

    fn retire(&mut self) -> JournalFuture<'_, ()> {
        Box::pin(async move {
            self.stopped.cancel();
            if let Some(broker) = self.broker.take() {
                broker
                    .task
                    .await
                    .map_err(|_| Error::Unavailable("Session worker reaper lost"))??;
            }
            Ok(())
        })
    }

    fn stopped(&self) -> CancellationToken {
        self.stopped.clone()
    }
}

async fn supervise(
    worker: &mut Worker,
    mut requests: mpsc::Receiver<Write>,
    frames: mpsc::Sender<Vec<u8>>,
    exit: StopOnDrop,
) {
    loop {
        // Worker::recv retains partial framing across a competing write. Never
        // wait for response capacity: keep watching EOF while the owner is busy.
        tokio::select! {
            biased;
            _ = exit.token.cancelled() => break,
            incoming = worker.recv() => {
                let Ok(frame) = incoming else { break };
                if frames.try_send(frame).is_err() {
                    break;
                }
            }
            request = requests.recv() => {
                let Some(request) = request else { break };
                let result = tokio::select! {
                    biased;
                    _ = exit.token.cancelled() => break,
                    result = worker.send(&request.frame) => result,
                };
                if result.is_err() || request.complete.send(()).is_err() {
                    break;
                }
            }
        }
    }
}

struct Stdio;

impl Channel for Stdio {
    fn read(&self) -> Result<Vec<u8>> {
        read_frame(&mut io::stdin().lock()).map_err(Into::into)
    }

    fn write(&self, frame: &[u8]) -> Result<()> {
        write_frame(&mut io::stdout().lock(), frame).map_err(Into::into)
    }
}

/// Blocking private entry point, before starting any host runtime or services.
pub fn run_worker(sandboxed: bool) -> Result<()> {
    run_worker_with(sandboxed, &aw_tools_adapter::resident::NativeImage)
}

/// SDK re-exec entry for a trusted, linked worker image. Reserve stdio for IPC.
pub fn run_worker_with(sandboxed: bool, image: &dyn WorkerImage) -> Result<()> {
    let (_, ready) = protocol(sandboxed)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .max_blocking_threads(1)
        .build()?;
    #[cfg(target_os = "linux")]
    if sandboxed {
        aw_platform::confine_session_worker()?;
    }
    let channel = Arc::new(Stdio);
    channel.write(ready)?;
    runtime.block_on(resident::serve(channel, image))
}
