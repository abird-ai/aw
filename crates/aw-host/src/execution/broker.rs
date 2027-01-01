//! One bounded transport runtime independent of listener and Agent runtimes.
//! The owner of the spawn also owns the reap, even on abandoned startup.
use aw_agent_core::{Error, Result};
use aw_process::worker::Worker;
use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, LazyLock, OnceLock},
    time::Duration,
};
use tokio::{
    process::Command,
    runtime::{Builder, Runtime},
    sync::{oneshot, OwnedSemaphorePermit, Semaphore},
    task::JoinHandle,
    time::timeout,
};

// Each lane has bounded queue depth and a hard per-frame byte ceiling.
static PROCESSES: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(32)));
static LANES: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(128)));

pub(super) fn reserve(lanes: usize) -> Result<OwnedSemaphorePermit> {
    LANES
        .clone()
        .try_acquire_many_owned(lanes as u32)
        .map_err(|_| Error::Unavailable("worker lanes exhausted"))
}

pub(super) enum Bootstrap {
    Session(OwnedSemaphorePermit, &'static [u8]),
    Team(usize, Vec<u8>),
}

// An uncertain launch or reap cannot fund a replacement generation.
fn forfeit(process: OwnedSemaphorePermit, lanes: OwnedSemaphorePermit, bootstrap: Bootstrap) {
    process.forget();
    lanes.forget();
    if let Bootstrap::Session(permit, _) = bootstrap {
        permit.forget();
    }
}

type Drive<'a> = Pin<Box<dyn Future<Output = ()> + Send + 'a>>;

pub(super) async fn start(
    command: Command,
    domain: Option<super::ResourceDomain>,
    bootstrap: Bootstrap,
    drive: impl for<'a> FnOnce(&'a mut Worker) -> Drive<'a> + Send + 'static,
) -> Result<JoinHandle<Result<()>>> {
    static IO: OnceLock<std::io::Result<Runtime>> = OnceLock::new();
    let process = PROCESSES
        .clone()
        .try_acquire_owned()
        .map_err(|_| Error::Unavailable("worker process capacity exhausted"))?;
    let lanes = reserve(match &bootstrap {
        Bootstrap::Session(..) => 1,
        Bootstrap::Team(count, _) => *count,
    })?;
    let runtime = IO
        .get_or_init(|| {
            Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("aw-worker-io")
                .enable_all()
                .build()
        })
        .as_ref()
        .map_err(|_| Error::Unavailable("worker IO unavailable"))?;
    let (started, ready) = oneshot::channel();
    let task = runtime.spawn(async move {
        let mut worker = match Worker::launch(command, domain.as_ref()).await {
            Ok(worker) => worker,
            Err(error) => {
                if error.proves_no_start() {
                    drop((process, lanes, bootstrap));
                } else {
                    forfeit(process, lanes, bootstrap);
                }
                let error = aw_process::worker::process_error(error);
                let _ = started.send(Err(Error::Io(error)));
                return Ok(());
            }
        };
        let handshake = async {
            let expected = match &bootstrap {
                Bootstrap::Session(_, ready) => *ready,
                Bootstrap::Team(count, ready) => {
                    worker.send(&[*count as u8]).await?;
                    ready.as_slice()
                }
            };
            if worker.recv().await? != expected {
                return Err(Error::Protocol("invalid worker handshake"));
            }
            Ok(())
        };
        let status = timeout(Duration::from_secs(5), handshake)
            .await
            .unwrap_or(Err(Error::Timeout));
        let accepted = status.is_ok();
        if started.send(status).is_ok() && accepted {
            drive(&mut worker).await;
        }
        if let Err(error) = worker.stop().await {
            forfeit(process, lanes, bootstrap);
            return Err(error.into());
        }
        Ok(())
    });
    timeout(Duration::from_secs(10), ready)
        .await
        .map_err(|_| Error::Timeout)?
        .map_err(|_| Error::Unavailable("worker startup lost"))??;
    Ok(task)
}
