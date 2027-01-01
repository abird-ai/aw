//! Exclusive, length-framed duplex communication with one Process.
//! The caller prepares the command and owns scheduling and payload semantics.
use crate::{
    ChildChanges, Cleanup, ContainmentRequirement, Process, ProcessExit, ProtocolStdout,
    MAX_STDIN_WRITE,
};
use std::{
    io::{self, Read, Write},
    time::Duration,
};
use tokio::{io::AsyncReadExt, process::Command, runtime::Handle, sync::Mutex, task::JoinHandle};

pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

fn prefix(frame: &[u8]) -> io::Result<[u8; 4]> {
    if frame.len() > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "worker frame too large",
        ));
    }
    Ok((frame.len() as u32).to_be_bytes())
}

fn length(prefix: [u8; 4]) -> io::Result<usize> {
    let len = u32::from_be_bytes(prefix) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "worker frame too large",
        ));
    }
    Ok(len)
}

pub fn read_frame(input: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut prefix = [0; 4];
    input.read_exact(&mut prefix)?;
    let mut body = vec![0; length(prefix)?];
    input.read_exact(&mut body)?;
    Ok(body)
}

pub fn write_frame(output: &mut impl Write, frame: &[u8]) -> io::Result<()> {
    output.write_all(&prefix(frame)?)?;
    for chunk in frame.chunks(MAX_STDIN_WRITE) {
        output.write_all(chunk)?;
    }
    output.flush()
}

/// Worker transport mapping. Check launch evidence before converting.
pub fn process_error(error: crate::Error) -> io::Error {
    match error {
        crate::Error::Io(error) => error,
        crate::Error::Timeout => io::ErrorKind::TimedOut.into(),
        crate::Error::InputClosed(_) | crate::Error::OwnerGone(_) => {
            io::ErrorKind::BrokenPipe.into()
        }
        other => io::Error::other(other),
    }
}

#[derive(Default)]
struct Incoming {
    prefix: [u8; 4],
    prefix_read: usize,
    body: Vec<u8>,
    body_read: usize,
}

impl Incoming {
    async fn read(&mut self, stream: &mut ProtocolStdout) -> io::Result<Vec<u8>> {
        // read_exact loses its offset when cancelled. Commit each successful
        // read to the owner before yielding, including a partial length word.
        async fn fill(
            stream: &mut ProtocolStdout,
            dst: &mut [u8],
            pos: &mut usize,
        ) -> io::Result<()> {
            while *pos < dst.len() {
                let n = stream.read(&mut dst[*pos..]).await?;
                if n == 0 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                *pos += n;
            }
            Ok(())
        }
        fill(stream, &mut self.prefix, &mut self.prefix_read).await?;
        self.body.resize(length(self.prefix)?, 0);
        fill(stream, &mut self.body, &mut self.body_read).await?;
        Ok(std::mem::take(self).body)
    }
}

pub struct Worker {
    pid: u32,
    // Process can retain Send-only custody. Exclusive access via get_mut keeps
    // Worker Sync without a shared process handle or a lock across I/O.
    process: Mutex<Option<Process>>,
    output: Option<ProtocolStdout>,
    incoming: Incoming,
    changes: ChildChanges,
    runtime: Handle,
    reaping: Option<JoinHandle<io::Result<()>>>,
}

impl Worker {
    pub async fn spawn(command: Command) -> io::Result<Self> {
        Self::spawn_in(command, None).await
    }

    pub async fn spawn_in(
        command: Command,
        domain: Option<&aw_resources::ResourceDomain>,
    ) -> io::Result<Self> {
        Self::launch(command, domain).await.map_err(process_error)
    }

    /// Preserve Process errors for supervisors that must distinguish a
    /// proven rejection before spawn from an uncertain launch.
    pub async fn launch(
        command: Command,
        domain: Option<&aw_resources::ResourceDomain>,
    ) -> crate::Result<Self> {
        let changes = ChildChanges::subscribe().map_err(crate::Error::ResourceSetup)?;
        let (process, output) =
            Process::spawn_protocol_in(command, ContainmentRequirement::BestAvailable, domain)
                .await?;
        Ok(Self {
            pid: process.pid(),
            process: Mutex::new(Some(process)),
            output: Some(output),
            incoming: Incoming::default(),
            changes,
            runtime: Handle::current(),
            reaping: None,
        })
    }

    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// A failed or cancelled write may be partial. Never reuse that stream.
    pub async fn send(&mut self, frame: &[u8]) -> io::Result<()> {
        let prefix = prefix(frame)?;
        let mut write = Sending {
            worker: self,
            complete: false,
        };
        let process = write
            .worker
            .process
            .get_mut()
            .as_mut()
            .ok_or(io::ErrorKind::BrokenPipe)?;
        if !process.termination_available().map_err(process_error)? {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        process.write(&prefix).await.map_err(process_error)?;
        for chunk in frame.chunks(MAX_STDIN_WRITE) {
            process.write(chunk).await.map_err(process_error)?;
        }
        write.complete = true;
        Ok(())
    }

    /// Cancellation-safe, including when selected against unrelated owner work.
    pub async fn recv(&mut self) -> io::Result<Vec<u8>> {
        loop {
            if let Some(process) = self.process.get_mut() {
                if !process.termination_available().map_err(process_error)? {
                    // An inherited stdout can outlive the leader. Start bounded
                    // Scope settlement while still consuming its final frames.
                    self.retire();
                }
            }
            let watching = self.process.get_mut().is_some();
            let stream = self.output.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
            let result = tokio::select! {
                changed = self.changes.changed(), if watching => {
                    changed?;
                    continue; // SIGCHLD is only a hint; recheck this leader.
                }
                frame = self.incoming.read(stream) => frame,
            };
            if result.is_err() {
                self.close();
            }
            return result;
        }
    }

    // Transfer ownership once. Dropping the owner or cancelling stop cannot
    // cancel the Process's bounded stop, descendant sweep and reap.
    fn retire(&mut self) {
        if let Some(process) = self.process.get_mut().take() {
            self.reaping = Some(self.runtime.spawn(async move {
                let result = process.wait(std::future::ready(()), Duration::ZERO).await;
                if result.terminal.exit == ProcessExit::Unknown
                    || matches!(
                        result.terminal.cleanup,
                        Some(Cleanup::Failed | Cleanup::Unknown)
                    )
                {
                    return Err(io::Error::other("worker cleanup unconfirmed"));
                }
                Ok(())
            }));
        }
    }

    fn close(&mut self) {
        self.output.take();
        self.incoming = Incoming::default();
        self.retire();
    }

    pub async fn stop(&mut self) -> io::Result<()> {
        self.close();
        if let Some(task) = &mut self.reaping {
            let result = task.await;
            self.reaping = None;
            result.map_err(|_| io::Error::other("worker reaper unavailable"))??;
        }
        Ok(())
    }
}

struct Sending<'a> {
    worker: &'a mut Worker,
    complete: bool,
}

impl Drop for Sending<'_> {
    fn drop(&mut self) {
        if !self.complete {
            self.worker.close();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.retire();
    }
}
