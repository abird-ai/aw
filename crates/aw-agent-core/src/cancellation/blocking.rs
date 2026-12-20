//! Bound the caller's wait without treating a lost reply as a failed commit.

use super::CancellationToken;
use crate::{Error, Result};
use tokio::{sync::oneshot, time::Instant};

/// Cooperative deadline, cancellation and caller-lifetime check for blocking work.
#[derive(Clone, Copy)]
pub struct Window<'a> {
    deadline: Option<Instant>,
    cancel: Option<&'a CancellationToken>,
    abandoned: Option<&'a dyn Fn() -> bool>,
}

impl<'a> Window<'a> {
    /// A synchronous window with no async caller lifetime to observe.
    pub fn new(deadline: Option<Instant>, cancel: Option<&'a CancellationToken>) -> Self {
        Self {
            deadline,
            cancel,
            abandoned: None,
        }
    }

    pub fn check(self) -> Result<()> {
        if self.cancel.is_some_and(CancellationToken::is_cancelled)
            || self.abandoned.is_some_and(|abandoned| abandoned())
        {
            return Err(Error::Cancelled);
        }
        if self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return Err(Error::Timeout);
        }
        Ok(())
    }
}

/// A dropped wait closes the window but cannot interrupt an in-progress worker.
/// Recheck it at the operation's original commit or disclosure fence.
pub async fn run<R: Send + 'static>(
    deadline: Instant,
    cancel: &CancellationToken,
    lost: Error,
    run: impl FnOnce(Window<'_>) -> Result<R> + Send + 'static,
) -> Result<R> {
    Window::new(Some(deadline), Some(cancel)).check()?;
    let worker_cancel = cancel.clone();
    let (sender, receiver) = oneshot::channel();
    tokio::task::spawn_blocking(move || {
        let window = Window {
            deadline: Some(deadline),
            cancel: Some(&worker_cancel),
            abandoned: Some(&|| sender.is_closed()),
        };
        let result = window.check().and_then(|()| run(window));
        let _ = sender.send(result);
    });
    tokio::select! { biased;
        _ = cancel.cancelled() => Err(Error::Cancelled),
        result = tokio::time::timeout_at(deadline, receiver) => {
            result.map_err(|_| Error::Timeout)?.map_err(|_| lost)?
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn dropping_the_wait_closes_the_running_workers_window() {
        let cancel = CancellationToken::new();
        let (started, starting) = oneshot::channel();
        let (resume, parked) = std::sync::mpsc::channel();
        let (report, checked) = oneshot::channel();
        let mut wait = Box::pin(run(
            Instant::now() + std::time::Duration::from_secs(10),
            &cancel,
            Error::Unavailable("test worker lost"),
            move |window| {
                started.send(()).unwrap();
                parked.recv().unwrap();
                report.send(window.check()).unwrap();
                Ok(())
            },
        ));
        tokio::select! {
            started = starting => started.unwrap(),
            result = &mut wait => panic!("worker wait ended before the fence: {result:?}"),
        }
        drop(wait);
        resume.send(()).unwrap();
        assert!(matches!(checked.await.unwrap(), Err(Error::Cancelled)));
        assert!(!cancel.is_cancelled());
    }
}
