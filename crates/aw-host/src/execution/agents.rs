//! One private process generation, one lane per bound Session. Only the broker
//! sees stream IDs; the resident protocol and its owner ports stay single-flight.
use super::{AgentKey, Child, GroupKey, Prepared, SandboxProfile, Worker, WorkerKind};
use aw_agent_core::{
    resident::{self, Channel, SessionExecutor, SessionWorker, WorkerImage},
    Agent, AgentExecutionBinding, CancellationToken, Error, JournalFuture, Result,
};
use aw_process::worker::{read_frame, write_frame, Worker as Process, MAX_FRAME_BYTES};
use std::{
    collections::HashMap,
    future::poll_fn,
    io,
    path::Path,
    sync::{mpsc as blocking, Arc, Mutex, Weak},
    task::Poll,
    thread,
    time::Duration,
};
use tokio::{
    process::Command,
    sync::{mpsc, oneshot, Mutex as Gate, OwnedMutexGuard},
    time::timeout,
};

const LOST: Error = Error::Unavailable("Agent group stopped");
const INVALID: Error = Error::Protocol("invalid Agent group frame");
const IO_TIMEOUT: Duration = Duration::from_secs(10);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(120);

// Trailer, not a prefix: the receiver can hand off the original allocation.
const OPEN: u8 = 1;
const DATA: u8 = 2;
const CLOSE: u8 = 3;
const CLOSED: u8 = 4;
const FAILED: u8 = 5;

fn frame(body: &[u8], kind: u8, id: u64) -> Result<Vec<u8>> {
    if body.len() > MAX_FRAME_BYTES - 9 {
        return Err(Error::Limit("Agent group frame too large"));
    }
    let mut bytes = Vec::with_capacity(body.len() + 9);
    bytes.extend_from_slice(body);
    bytes.push(kind);
    bytes.extend_from_slice(&id.to_be_bytes());
    Ok(bytes)
}

fn unpack(bytes: &mut Vec<u8>) -> Result<(u8, u64)> {
    let (_, tail) = bytes.split_last_chunk::<8>().ok_or(INVALID)?;
    let id = u64::from_be_bytes(*tail);
    bytes.truncate(bytes.len() - 8);
    let kind = bytes.pop().ok_or(INVALID)?;
    if id == 0 || (kind != DATA && !bytes.is_empty()) {
        return Err(INVALID);
    }
    Ok((kind, id))
}

fn ready(count: u8, sandboxed: bool) -> [u8; 5] {
    [b'A', b'G', 2, count, sandboxed as u8]
}

fn specification<'a>(prepared: &Prepared<'a>) -> Result<&'a Worker> {
    prepared
        .worker()
        .ok_or(Error::Denied("missing Agent group worker"))
}

/// Start once for the selected group. Bound Agents keep the generation alive.
pub struct Group {
    worker_domain: Option<super::ResourceDomain>,
    domain: Option<super::ResourceDomain>,
    key: GroupKey,
    worker: Worker,
    members: Mutex<Vec<Member>>,
    opens: mpsc::Sender<Stream>,
}

struct Member {
    binding: Arc<AgentExecutionBinding>,
    agent: AgentKey,
    // The executor, its leases and the broker's retirement guard pin this slot.
    slot: Weak<Gate<()>>,
    executor: Weak<dyn SessionExecutor>,
}

impl Group {
    pub fn resource_domain(&self) -> Option<&super::ResourceDomain> {
        self.worker_domain.as_ref()
    }

    pub async fn start(prepared: &Prepared<'_>, executable: &Path) -> Result<Self> {
        let worker = specification(prepared)?;
        if prepared
            .child_grant()
            .is_some_and(|g| matches!(g.offer().child(), Child::WithParent))
        {
            return Err(Error::Denied(
                "inherited residence requires the parent group",
            ));
        }
        let sandboxed = match (worker.kind(), worker.profile()) {
            (WorkerKind::Process, None) => false,
            (WorkerKind::SandboxedProcess, Some(SandboxProfile::Compute))
                if cfg!(target_os = "linux") =>
            {
                true
            }
            _ => return Err(Error::Unavailable("unsupported Agent group worker")),
        };
        if !executable.is_absolute() {
            return Err(Error::Denied("Agent group requires an absolute executable"));
        }
        let mut command = Command::new(executable);
        command.env_clear().current_dir("/").arg(if sandboxed {
            "__aw-agent-group-v1-sandboxed"
        } else {
            "__aw-agent-group-v1"
        });
        #[cfg(target_os = "linux")]
        aw_platform::prepare_session_worker(command.as_std_mut());
        let lanes = worker.thread_count();
        let (opens, streams) = mpsc::channel(lanes);
        let bootstrap = super::broker::Bootstrap::Team(lanes, ready(lanes as u8, sandboxed).into());
        let worker_domain = worker.domain(prepared.resource_domain());
        super::broker::start(command, worker_domain.clone(), bootstrap, move |child| {
            Box::pin(async move {
                let _ = drive(child, streams, lanes).await;
            })
        })
        .await?;
        Ok(Self {
            domain: prepared.domain.clone(),
            worker_domain,
            key: prepared.group().clone(),
            worker: worker.clone(),
            members: Mutex::new(Vec::with_capacity(lanes)),
            opens,
        })
    }

    pub fn bind(&self, prepared: &Prepared<'_>, agent: &mut Agent) -> Result<()> {
        if agent.session_executor().is_some() {
            return Err(Error::Conflict("Agent already has a Session executor"));
        }
        prepared.require_components(agent)?;
        let executor = self.reserve(prepared)?;
        agent.bind_execution_owner(prepared.session().binding().clone())?;
        agent.set_session_executor(Some(executor));
        Ok(())
    }

    /// Bind a plain specialist to an already selected worker. Reserve a
    /// separate lane before disclosure: a parent must never wait on itself.
    /// Pass the returned offer to `place` again to reserve the next call.
    pub fn place(
        &self,
        parent: &Agent,
        child: &Prepared<'_>,
        target: &Group,
        specialist: aw_agent_core::Specialist,
        current_generation: impl Fn() -> Result<u64> + Send + Sync + 'static,
    ) -> Result<aw_agent_core::Specialist> {
        let check = self.check_placement(parent, child, target, current_generation)?;
        specialist.in_worker(
            parent,
            child.session().binding().clone(),
            target.reserve(child)?,
            check,
        )
    }

    /// Keep one authorized parent/shared group and refill a model-only leaf
    /// on demand. Reserve the first Session now. The host supplies
    /// fresh private identities, not persistent Sessions or launch requests.
    /// `next` runs synchronously at batch preflight; never block or reuse an
    /// identity, including after an abandoned or denied batch.
    pub fn place_each(
        &self,
        parent: &Agent,
        first: &Prepared<'_>,
        target: &Arc<Group>,
        specialist: aw_agent_core::Specialist,
        current_generation: impl Fn() -> Result<u64> + Send + Sync + 'static,
        next: impl Fn() -> Result<super::Session> + Send + Sync + 'static,
    ) -> Result<aw_agent_core::Specialist> {
        if !first.child_grant().is_some_and(|grant| {
            matches!(grant.offer().child(), Child::WithParent | Child::Shared(_))
        }) {
            return Err(Error::Denied("replenishment requires a persistent group"));
        }
        let check = self.check_placement(parent, first, target, current_generation)?;
        let cohort = first.session().cohort().clone();
        let group = target.clone();
        specialist.in_workers(
            parent,
            first.session().binding().clone(),
            target.reserve(first)?,
            check,
            move || {
                let session = next()?;
                if session.cohort() != &cohort {
                    return Err(Error::Denied("wrong specialist cohort"));
                }
                let executor = group.reserve_member(session.binding(), AgentKey::fresh())?;
                Ok((session.binding, executor))
            },
        )
    }

    /// Consume a fresh worker with its own placed specialists. `branch` must
    /// already occupy this exact child Session in `target`, never a sibling.
    pub fn place_nested(
        &self,
        parent: &Agent,
        child: &Prepared<'_>,
        target: &Group,
        branch: Agent,
        tool: (&str, &str),
        current_generation: impl Fn() -> Result<u64> + Send + Sync + 'static,
    ) -> Result<aw_agent_core::Specialist> {
        let check = self.check_placement(parent, child, target, current_generation)?;
        target.require_group(child)?;
        target.require_member(&branch, child.agent())?;
        if branch.execution_binding() != Some(child.session().binding()) {
            return Err(Error::Denied("wrong specialist Session"));
        }
        branch.into_worker_tool(parent, tool.0, tool.1, check)
    }

    fn require_member(&self, agent: &Agent, key: &AgentKey) -> Result<()> {
        let executor = agent.session_executor().ok_or(LOST)?;
        let bound = self.members.lock().map_err(|_| LOST)?.iter().any(|member| {
            &member.agent == key
                && member
                    .executor
                    .upgrade()
                    .is_some_and(|e| Arc::ptr_eq(&e, &executor))
        });
        if !bound || self.opens.is_closed() {
            return Err(Error::Denied("wrong specialist group member"));
        }
        Ok(())
    }

    fn check_placement(
        &self,
        parent: &Agent,
        child: &Prepared<'_>,
        target: &Group,
        current_generation: impl Fn() -> Result<u64> + Send + Sync + 'static,
    ) -> Result<impl Fn() -> Result<()> + Send + Sync + 'static> {
        let grant = child
            .child_grant()
            .ok_or(Error::Denied("missing specialist placement grant"))?;
        let offer = grant.offer();
        if grant.harness().is_some()
            || !child.routes().is_empty()
            || (matches!(offer.child(), Child::WithParent) && !std::ptr::eq(self, target))
            || (matches!(offer.child(), Child::Own(_)) && std::ptr::eq(self, target))
        {
            return Err(Error::Denied("incompatible specialist placement"));
        }
        self.require_member(parent, offer.parent())?;
        let generation = grant.generation();
        let origin = self.opens.clone();
        let opens = target.opens.clone();
        let check = move || {
            if origin.is_closed() || opens.is_closed() || current_generation()? != generation {
                return Err(Error::Denied("specialist placement changed"));
            }
            Ok(())
        };
        check()?;
        Ok(check)
    }

    fn require_group(&self, prepared: &Prepared<'_>) -> Result<()> {
        if prepared.domain != self.domain
            || prepared.group() != &self.key
            || specification(prepared)? != &self.worker
        {
            return Err(Error::Denied("wrong Agent group"));
        }
        Ok(())
    }

    fn reserve(&self, prepared: &Prepared<'_>) -> Result<Arc<dyn SessionExecutor>> {
        self.require_group(prepared)?;
        self.reserve_member(prepared.session().binding(), prepared.agent().clone())
    }

    fn reserve_member(
        &self,
        binding: &AgentExecutionBinding,
        agent: AgentKey,
    ) -> Result<Arc<dyn SessionExecutor>> {
        let mut members = self.members.lock().map_err(|_| LOST)?;
        if self.opens.is_closed() {
            return Err(LOST);
        }
        members.retain(|member| member.slot.strong_count() != 0);
        if members
            .iter()
            .any(|member| member.binding.conflicts_with(binding) || member.agent == agent)
        {
            return Err(Error::Conflict("Session already bound to Agent group"));
        }
        if members.len() >= self.worker.thread_count() {
            return Err(Error::Limit("Agent group full"));
        }
        let binding = Arc::new(binding.clone());
        let slot = Arc::new(Gate::new(()));
        let executor: Arc<dyn SessionExecutor> = Arc::new(Executor {
            domain: self.domain.clone(),
            binding: binding.clone(),
            opens: self.opens.clone(),
            slot: slot.clone(),
            live: Arc::new(Gate::new(())),
        });
        members.push(Member {
            binding,
            agent,
            slot: Arc::downgrade(&slot),
            executor: Arc::downgrade(&executor),
        });
        Ok(executor)
    }
}

struct Executor {
    domain: Option<super::ResourceDomain>,
    binding: Arc<AgentExecutionBinding>,
    opens: mpsc::Sender<Stream>,
    slot: Arc<Gate<()>>,
    live: Arc<Gate<()>>,
}

impl SessionExecutor for Executor {
    fn resource_domain(&self) -> Option<&super::ResourceDomain> {
        self.domain.as_ref()
    }
    fn check_binding(&self, binding: Option<&AgentExecutionBinding>) -> Result<()> {
        if binding != Some(&self.binding) {
            return Err(Error::Denied("Agent group Session binding mismatch"));
        }
        Ok(())
    }

    fn open(&self) -> Box<dyn SessionWorker> {
        Box::new(Lease {
            opens: self.opens.clone(),
            slot: self.slot.clone(),
            // One live lease, even while waiting for its predecessor's CLOSED.
            live: self.live.clone().try_lock_owned().ok(),
            stopped: CancellationToken::new(),
            pipe: None,
        })
    }
}

struct Lease {
    opens: mpsc::Sender<Stream>,
    slot: Arc<Gate<()>>,
    live: Option<OwnedMutexGuard<()>>,
    stopped: CancellationToken,
    pipe: Option<Pipe>,
}

struct Pipe {
    writes: mpsc::Sender<Write>,
    reply: Option<oneshot::Receiver<Vec<u8>>>,
}

struct Write {
    bytes: Vec<u8>,
    complete: oneshot::Sender<()>,
    reply: oneshot::Sender<Vec<u8>>,
}

struct Stream {
    _slot: OwnedMutexGuard<()>,
    stopped: CancellationToken,
    writes: Option<mpsc::Receiver<Write>>,
    reply: Option<oneshot::Sender<Vec<u8>>>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stopped.cancel();
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.stopped.cancel();
        // Dropping the only writes sender reliably queues EOF even when full.
    }
}

impl SessionWorker for Lease {
    fn start(&mut self) -> JournalFuture<'_, ()> {
        Box::pin(async move {
            if self.live.is_none() {
                return Err(Error::Conflict("Agent already has a live lease"));
            }
            if self.stopped.is_cancelled() || self.opens.is_closed() {
                return Err(LOST);
            }
            if self.pipe.is_some() {
                return Ok(());
            }
            let slot = timeout(IO_TIMEOUT, self.slot.clone().lock_owned())
                .await
                .map_err(|_| Error::Timeout)?;
            let (writes, requests) = mpsc::channel(1);
            self.opens
                .try_send(Stream {
                    _slot: slot,
                    stopped: self.stopped.clone(),
                    writes: Some(requests),
                    reply: None,
                })
                .map_err(|_| LOST)?;
            self.pipe = Some(Pipe {
                writes,
                reply: None,
            });
            Ok(())
        })
    }

    fn send<'a>(&'a mut self, body: &'a [u8]) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            let pipe = self.pipe.as_mut().ok_or(LOST)?;
            if self.stopped.is_cancelled() || pipe.reply.is_some() {
                return Err(LOST);
            }
            let (complete, written) = oneshot::channel();
            let (reply, response) = oneshot::channel();
            // The broker stamps the ID in wire order, never the caller.
            let bytes = frame(body, DATA, 0)?;
            pipe.writes
                .try_send(Write {
                    bytes,
                    complete,
                    reply,
                })
                .map_err(|_| LOST)?;
            pipe.reply = Some(response);
            match timeout(IO_TIMEOUT, written).await {
                Ok(Ok(())) => Ok(()),
                result => {
                    self.stopped.cancel();
                    Err(if result.is_err() {
                        Error::Timeout
                    } else {
                        LOST
                    })
                }
            }
        })
    }

    fn recv(&mut self) -> JournalFuture<'_, Vec<u8>> {
        Box::pin(async move {
            let pipe = self.pipe.as_mut().ok_or(LOST)?;
            let reply = pipe.reply.as_mut().ok_or(INVALID)?;
            tokio::select! {
                biased;
                _ = self.stopped.cancelled() => Err(LOST),
                result = timeout(RESPONSE_TIMEOUT, reply) => {
                    pipe.reply = None;
                    match result {
                        Ok(Ok(bytes)) => Ok(bytes),
                        Ok(Err(_)) => Err(LOST),
                        Err(_) => {
                            self.stopped.cancel();
                            Err(Error::Timeout)
                        }
                    }
                }
            }
        })
    }

    fn retire(&mut self) -> JournalFuture<'_, ()> {
        Box::pin(async move {
            self.stopped.cancel();
            if self.pipe.take().is_some() {
                // The broker retains this slot through the member's CLOSED.
                let _closed = timeout(IO_TIMEOUT, self.slot.lock())
                    .await
                    .map_err(|_| Error::Timeout)?;
                if self.opens.is_closed() {
                    return Err(LOST);
                }
            }
            Ok(())
        })
    }

    fn stopped(&self) -> CancellationToken {
        self.stopped.clone()
    }
}

// At most 128 single-flight streams. Poll their bounded mailboxes directly;
// no forwarding tasks, shared data queue or fallible close-on-drop enqueue.
async fn next_write(streams: &mut [(u64, Stream)]) -> (usize, Option<Write>) {
    poll_fn(|cx| {
        for (i, (_, stream)) in streams.iter_mut().enumerate() {
            if let Some(writes) = &mut stream.writes {
                if let Poll::Ready(write) = writes.poll_recv(cx) {
                    return Poll::Ready((i, write));
                }
            }
        }
        Poll::Pending
    })
    .await
}

async fn send(child: &mut Process, bytes: &[u8]) -> Result<()> {
    timeout(IO_TIMEOUT, child.send(bytes))
        .await
        .map_err(|_| Error::Timeout)??;
    Ok(())
}

async fn drive(child: &mut Process, mut opens: mpsc::Receiver<Stream>, lanes: usize) -> Result<()> {
    let mut streams = Vec::<(u64, Stream)>::with_capacity(lanes);
    let mut last = 0u64;
    loop {
        tokio::select! {
            opened = opens.recv() => {
                let Some(stream) = opened else { return Ok(()) };
                if stream.stopped.is_cancelled() {
                    continue;
                }
                if streams.len() >= lanes {
                    return Err(INVALID);
                }
                last = last.checked_add(1).ok_or(INVALID)?;
                send(child, &frame(&[], OPEN, last)?).await?;
                streams.push((last, stream));
            }
            (index, write) = next_write(&mut streams) => {
                let (id, stream) = &mut streams[index];
                if let Some(mut write) = write.filter(|w| {
                    !stream.stopped.is_cancelled() && !w.complete.is_closed()
                }) {
                    let n = write.bytes.len();
                    write.bytes[n - 8..].copy_from_slice(&id.to_be_bytes());
                    send(child, &write.bytes).await?;
                    stream.reply = Some(write.reply);
                    if write.complete.send(()).is_err() {
                        stream.stopped.cancel();
                    }
                } else {
                    stream.stopped.cancel();
                    stream.writes = None;
                    send(child, &frame(&[], CLOSE, *id)?).await?;
                }
            }
            incoming = child.recv() => {
                let mut bytes = incoming?;
                let (kind, id) = unpack(&mut bytes)?;
                let index = streams.iter().position(|s| s.0 == id).ok_or(INVALID)?;
                let stream = &mut streams[index].1;
                match kind {
                    CLOSED if stream.writes.is_none() => { streams.swap_remove(index); }
                    FAILED => stream.stopped.cancel(),
                    // A reply can cross CLOSE; it still belongs to this stream.
                    DATA if stream.stopped.is_cancelled() => (),
                    DATA => {
                        let _ = stream.reply.take().ok_or(INVALID)?.send(bytes);
                    }
                    _ => return Err(INVALID),
                }
            }
        }
    }
}

struct Mailbox {
    id: u64,
    input: Mutex<blocking::Receiver<Vec<u8>>>,
    killed: CancellationToken,
    retired: CancellationToken,
}

impl Drop for Mailbox {
    fn drop(&mut self) {
        self.retired.cancel();
    }
}

fn emit(id: u64, kind: u8, body: &[u8]) -> Result<()> {
    let bytes = frame(body, kind, id)?;
    if write_frame(&mut io::stdout().lock(), &bytes).is_err() {
        // A partial reply poisons the whole pipe. Stdin may be blocked.
        std::process::exit(1);
    }
    Ok(())
}

impl Channel for Mailbox {
    fn read(&self) -> Result<Vec<u8>> {
        let bytes = self
            .input
            .lock()
            .map_err(|_| LOST)?
            .recv()
            .map_err(|_| LOST)?;
        if self.killed.is_cancelled() {
            Err(LOST)
        } else {
            Ok(bytes)
        }
    }

    fn write(&self, body: &[u8]) -> Result<()> {
        if self.killed.is_cancelled() {
            return Err(LOST);
        }
        emit(self.id, DATA, body)
    }
}

struct Feed {
    input: blocking::SyncSender<Vec<u8>>,
    killed: CancellationToken,
}

impl Drop for Feed {
    fn drop(&mut self) {
        // Wake async work, then disconnect the sender to unblock Channel::read.
        self.killed.cancel();
    }
}

async fn run(mailbox: Arc<Mailbox>, image: &dyn WorkerImage) -> Result<()> {
    let id = mailbox.id;
    tokio::select! {
        biased;
        _ = mailbox.killed.cancelled() => (),
        _ = resident::serve(mailbox.clone(), image) => {
            if !mailbox.killed.is_cancelled() {
                emit(id, FAILED, &[])?;
                mailbox.killed.cancelled().await;
            }
        }
    }
    // CLOSE alone isn't quiescence. A port may still be unwinding a read.
    let retired = mailbox.retired.clone();
    drop(mailbox);
    retired.cancelled().await;
    emit(id, CLOSED, &[])
}

fn lanes(count: usize, image: Arc<dyn WorkerImage>) -> Result<blocking::SyncSender<Arc<Mailbox>>> {
    let (queue, work) = blocking::sync_channel::<Arc<Mailbox>>(count);
    let work = Arc::new(Mutex::new(work));
    let (started, ready) = blocking::sync_channel(count);
    for _ in 0..count {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .max_blocking_threads(1)
            .build()?;
        let (started, work, image) = (started.clone(), work.clone(), image.clone());
        thread::Builder::new()
            .name("aw-agent".into())
            .spawn(move || {
                let lane = || {
                    runtime.block_on(async move {
                        let _ = started.send(());
                        drop(started);
                        loop {
                            let next = work.lock().map_err(|_| LOST)?.recv();
                            let Ok(mailbox) = next else {
                                return Ok::<_, Error>(());
                            };
                            run(mailbox, image.as_ref()).await?;
                        }
                    })
                };
                if !matches!(
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(lane)),
                    Ok(Ok(()))
                ) {
                    std::process::exit(1);
                }
            })?;
    }
    drop(started);
    for _ in 0..count {
        ready.recv().map_err(|_| LOST)?;
    }
    Ok(queue)
}

/// Dedicated synchronous re-exec entry. Reserve stdio for this protocol and
/// exit on return. Only the trusted lane count precedes TSYNC and readiness.
pub fn serve(sandboxed: bool, image: Arc<dyn WorkerImage>) -> Result<()> {
    let mut input = io::stdin().lock();
    let [count]: [u8; 1] = read_frame(&mut input)?.try_into().map_err(|_| INVALID)?;
    let size = Worker::threaded(count.into())?.thread_count();
    let queue = lanes(size, image)?;
    if sandboxed {
        #[cfg(target_os = "linux")]
        aw_platform::confine_session_worker()?;
        #[cfg(not(target_os = "linux"))]
        return Err(Error::Unavailable("Agent group sandbox requires Linux"));
    }
    write_frame(&mut io::stdout().lock(), &ready(count, sandboxed))?;
    let mut feeds = HashMap::<u64, Feed>::with_capacity(size);
    let mut last = 0;
    loop {
        let mut bytes = read_frame(&mut input)?;
        let (kind, id) = unpack(&mut bytes)?;
        match kind {
            OPEN if id > last && feeds.len() < size => {
                last = id;
                let (sender, receiver) = blocking::sync_channel(1);
                let killed = CancellationToken::new();
                queue
                    .try_send(Arc::new(Mailbox {
                        id,
                        input: Mutex::new(receiver),
                        killed: killed.clone(),
                        retired: CancellationToken::new(),
                    }))
                    .map_err(|_| INVALID)?;
                feeds.insert(
                    id,
                    Feed {
                        input: sender,
                        killed,
                    },
                );
            }
            DATA => feeds
                .get(&id)
                .ok_or(INVALID)?
                .input
                .try_send(bytes)
                .map_err(|_| INVALID)?,
            CLOSE => drop(feeds.remove(&id).ok_or(INVALID)?),
            _ => return Err(INVALID),
        }
    }
}
