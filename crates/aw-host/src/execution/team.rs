//! Private compute transport beneath typed component adapters. No host ports,
//! resource handles or grants cross this boundary.

use super::{SandboxProfile, Worker, WorkerKind};
use aw_agent_core::{Error, Result};
use aw_process::worker::{read_frame, write_frame, Worker as Process, MAX_FRAME_BYTES};
use std::{
    collections::HashMap,
    io,
    panic::{catch_unwind, AssertUnwindSafe},
    path::Path,
    sync::{Arc, Mutex},
    thread,
};
use tokio::{
    process::Command,
    sync::{mpsc, oneshot},
};

/// Trusted, finite compute only. Install the implementation in the worker image;
/// process placement never calls the copy supplied to the host.
pub trait Handler: Send + Sync + 'static {
    fn call(&self, request: &[u8]) -> Result<Vec<u8>>;
}

// Append the status (replies only) and big-endian call ID to avoid moving bodies.
const MAX_BODY: usize = MAX_FRAME_BYTES - 9;
const LOST: Error = Error::Unavailable("component worker stopped");
const INVALID: Error = Error::Protocol("invalid component worker frame");
type Reply = oneshot::Sender<Result<Vec<u8>>>;

type Admission = Box<dyn FnOnce() -> Result<()> + Send>;

struct Call {
    admission: Option<Admission>,
    request: Vec<u8>,
    reply: Reply,
}

impl Call {
    // Queue admission is not dispatch authority. A cancelled or revoked call
    // must not reveal its arguments after waiting for another Agent's lane.
    fn admit(mut self) -> Option<Self> {
        if self.reply.is_closed() {
            return None;
        }
        if let Some(check) = self.admission.take() {
            if let Err(error) = check() {
                let _ = self.reply.send(Err(error));
                return None;
            }
        }
        Some(self)
    }
}

/// One generation. Clones share its lanes, bounded admission queue and lifetime.
#[derive(Clone)]
pub struct Team {
    domain: Option<super::ResourceDomain>,
    queue: mpsc::Sender<Call>,
    // Wake the owner even if every lane is busy or a pipe write is stalled.
    _shutdown: Option<Arc<oneshot::Sender<()>>>,
}

impl Team {
    pub fn resource_domain(&self) -> Option<&super::ResourceDomain> {
        self.domain.as_ref()
    }

    /// `executable` is a trusted absolute path, unused for threaded placement.
    pub async fn start(
        worker: &Worker,
        executable: &Path,
        handler: Arc<dyn Handler>,
    ) -> Result<Self> {
        Self::start_in(worker, executable, handler, None).await
    }

    pub(super) async fn start_in(
        worker: &Worker,
        executable: &Path,
        handler: Arc<dyn Handler>,
        domain: Option<&super::ResourceDomain>,
    ) -> Result<Self> {
        let lanes = worker.thread_count();
        let sandboxed = match worker.kind() {
            WorkerKind::Threaded => {
                if domain.is_some() {
                    return Err(Error::Denied("threaded team cannot join a resource domain"));
                }
                let permit = super::broker::reserve(lanes)?;
                let queue = threads(lanes, move |call: Call| {
                    let _capacity = &permit;
                    if let Some(call) = call.admit() {
                        let _ = call.reply.send(compute(&*handler, &call.request));
                    }
                })?;
                return Ok(Self {
                    queue,
                    domain: None,
                    _shutdown: None,
                });
            }
            WorkerKind::Process => false,
            WorkerKind::SandboxedProcess if worker.profile() == Some(&SandboxProfile::Compute) => {
                true
            }
            WorkerKind::SandboxedProcess => {
                return Err(Error::Denied("unsupported component sandbox profile"));
            }
        };

        if !executable.is_absolute() {
            return Err(Error::Denied("component worker requires an absolute path"));
        }
        let mut cmd = Command::new(executable);
        cmd.env_clear().current_dir("/").arg(if sandboxed {
            "__aw-component-worker-v1-sandboxed"
        } else {
            "__aw-component-worker-v1"
        });
        #[cfg(target_os = "linux")]
        aw_platform::prepare_session_worker(cmd.as_std_mut());
        #[cfg(not(target_os = "linux"))]
        if sandboxed {
            return Err(Error::Unavailable("component sandbox requires Linux"));
        }

        let (queue, calls) = mpsc::channel(lanes);
        let (shutdown, closed) = oneshot::channel();
        let bootstrap = super::broker::Bootstrap::Team(lanes, ready(lanes, sandboxed).into());
        let domain = worker.domain(domain);
        super::broker::start(cmd, domain.clone(), bootstrap, move |child| {
            Box::pin(async move {
                tokio::select! {
                    _ = closed => {}
                    _ = drive(child, calls, lanes) => {}
                }
            })
        })
        .await?;
        Ok(Self {
            queue,
            domain,
            _shutdown: Some(Arc::new(shutdown)),
        })
    }

    /// Dropping this future abandons only its reply. Already dispatched work
    /// occupies its lane until completion, even without a waiter.
    pub async fn call(&self, request: &[u8]) -> Result<Vec<u8>> {
        self.submit(request, None).await
    }

    pub(super) async fn submit(
        &self,
        request: &[u8],
        admission: Option<Admission>,
    ) -> Result<Vec<u8>> {
        if request.len() > MAX_BODY {
            return Err(Error::Limit("component request too large"));
        }
        let slot = self.queue.reserve().await.map_err(|_| LOST)?;
        let (reply, result) = oneshot::channel();
        let mut body = Vec::with_capacity(request.len() + 8);
        body.extend_from_slice(request);
        slot.send(Call {
            admission,
            request: body,
            reply,
        });
        result.await.map_err(|_| LOST)?
    }
}

fn ready(lanes: usize, sandboxed: bool) -> [u8; 4] {
    [b'R', 2, sandboxed as u8, lanes as u8]
}

fn take_id(frame: &mut Vec<u8>) -> Result<u64> {
    let (_, id) = frame.split_last_chunk::<8>().ok_or(INVALID)?;
    let id = u64::from_be_bytes(*id);
    frame.truncate(frame.len() - 8);
    Ok(id)
}

async fn drive(child: &mut Process, mut calls: mpsc::Receiver<Call>, lanes: usize) -> Result<()> {
    let mut pending = HashMap::<u64, Reply>::with_capacity(lanes);
    let mut id = 0u64;
    loop {
        tokio::select! {
            frame = child.recv() => {
                let mut frame = frame?;
                let reply = pending.remove(&take_id(&mut frame)?).ok_or(INVALID)?;
                let result = match frame.pop() {
                    Some(0) => Ok(frame),
                    Some(1) if frame.is_empty() => Err(Error::Unavailable("component call failed")),
                    _ => return Err(INVALID),
                };
                let _ = reply.send(result);
            }
            call = calls.recv(), if pending.len() < lanes => {
                let Some(call) = call else { return Ok(()) };
                let Some(mut call) = call.admit() else { continue };
                id = id.checked_add(1).ok_or(Error::Limit("component call IDs exhausted"))?;
                call.request.extend_from_slice(&id.to_be_bytes());
                child.send(&call.request).await?;
                pending.insert(id, call.reply);
            }
        }
    }
}

fn compute(handler: &dyn Handler, request: &[u8]) -> Result<Vec<u8>> {
    let body = catch_unwind(AssertUnwindSafe(|| handler.call(request)))
        .map_err(|_| Error::Unavailable("component handler panicked"))??;
    if body.len() > MAX_BODY {
        return Err(Error::Limit("component reply too large"));
    }
    Ok(body)
}

// The only receiver lock is released before entering a callback or writing a
// reply. A partial startup drops the sender and releases all started lanes.
fn threads<T: Send + 'static>(
    lanes: usize,
    run: impl Fn(T) + Send + Sync + 'static,
) -> Result<mpsc::Sender<T>> {
    let (queue, jobs) = mpsc::channel(lanes);
    let jobs = Arc::new(Mutex::new(jobs));
    let run = Arc::new(run);
    let (started, ready) = std::sync::mpsc::channel();
    for _ in 0..lanes {
        let (jobs, run, started) = (jobs.clone(), run.clone(), started.clone());
        let lane = thread::Builder::new().name("aw-component".into());
        lane.spawn(move || {
            let _ = started.send(());
            drop(started);
            loop {
                let next = jobs.lock().unwrap().blocking_recv();
                let Some(job) = next else { break };
                run(job);
            }
        })?;
    }
    drop(started);
    for _ in 0..lanes {
        ready.recv().map_err(|_| LOST)?;
    }
    Ok(queue)
}

/// Dedicated synchronous child entry, before starting any application services.
/// Reserve stdin/stdout for the protocol and exit on return, including failure.
pub fn serve(sandboxed: bool, handler: Arc<dyn Handler>) -> Result<()> {
    let mut input = io::stdin().lock();
    // Only trusted bootstrap metadata precedes confinement. No call bytes are
    // sent until the host verifies the version, mode and complete team size.
    let [count]: [u8; 1] = read_frame(&mut input)?.try_into().map_err(|_| INVALID)?;
    let lanes = Worker::threaded(count.into())?.thread_count();
    let queue = threads(lanes, move |(id, request): (u64, Vec<u8>)| {
        let mut frame = match compute(&*handler, &request) {
            Ok(mut body) => {
                body.reserve_exact(9);
                body.push(0);
                body
            }
            Err(_) => vec![1], // No arbitrary error text on the wire.
        };
        frame.extend_from_slice(&id.to_be_bytes());
        if write_frame(&mut io::stdout().lock(), &frame).is_err() {
            // A partial reply poisons the stream. The reader may be blocked.
            std::process::exit(1);
        }
    })?;
    if sandboxed {
        #[cfg(target_os = "linux")]
        aw_platform::confine_session_worker()?;
        #[cfg(not(target_os = "linux"))]
        return Err(Error::Unavailable("component sandbox requires Linux"));
    }
    write_frame(&mut io::stdout().lock(), &ready(lanes, sandboxed))?;
    let mut last_id = 0;
    loop {
        let mut request = read_frame(&mut input)?;
        let id = take_id(&mut request)?;
        if request.len() > MAX_BODY || id <= last_id {
            return Err(INVALID);
        }
        last_id = id;
        queue.try_send((id, request)).map_err(|_| INVALID)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        sync::Notify,
        time::{timeout, Duration},
    };

    struct Gate {
        entered: Notify,
        release: Mutex<std::sync::mpsc::Receiver<()>>,
    }

    impl Handler for Gate {
        fn call(&self, request: &[u8]) -> Result<Vec<u8>> {
            if request == b"hold" {
                self.entered.notify_one();
                let _ = self.release.lock().unwrap().recv();
            }
            Ok(request.to_vec())
        }
    }

    #[tokio::test]
    async fn abandoned_call_does_not_stop_another_lane() {
        let (release, wait) = std::sync::mpsc::channel();
        let gate = Arc::new(Gate {
            entered: Notify::new(),
            release: Mutex::new(wait),
        });
        let team = Team::start(&Worker::threaded(2).unwrap(), Path::new(""), gate.clone())
            .await
            .unwrap();
        let other = team.clone();
        tokio::select! {
            _ = team.call(b"hold") => panic!("call returned before release"),
            _ = gate.entered.notified() => {}
            _ = tokio::time::sleep(Duration::from_secs(5)) => panic!("lane did not start"),
        }
        drop(team);
        let reply = timeout(Duration::from_secs(5), other.call(b"peer"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(reply, b"peer");
        release.send(()).unwrap();
    }
}
