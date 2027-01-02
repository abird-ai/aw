//! Cooperative local cancellation with a clonable signal; no task is spawned.
use std::future::Future;
use tokio::time::Instant;

pub mod blocking;

tokio::task_local! {
    static DEADLINE: Instant;
}

/// Earliest Agent limit while polling inline work. Not a grant, a timer
/// for detached work, or a substitute for the owner's cancellation.
pub fn current_deadline() -> Option<Instant> {
    DEADLINE.try_with(|deadline| *deadline).ok()
}

fn within<F: Future>(deadline: Instant, work: F) -> impl Future<Output = F::Output> {
    let limit = current_deadline().map_or(deadline, |outer| outer.min(deadline));
    DEADLINE.scope(limit, work)
}

/// Keep the caller's timer and expose its absolute bound to inline callbacks.
pub(crate) fn timeout_at<F: Future>(
    deadline: Instant,
    work: F,
) -> impl Future<Output = Result<F::Output, tokio::time::error::Elapsed>> {
    tokio::time::timeout_at(deadline, within(deadline, work))
}

#[derive(Debug, Clone)]
pub struct CancellationToken {
    signal: tokio::sync::watch::Sender<bool>,
}
impl Default for CancellationToken {
    fn default() -> Self {
        Self::new()
    }
}
impl CancellationToken {
    pub fn new() -> Self {
        let (signal, _) = tokio::sync::watch::channel(false);
        Self { signal }
    }
    #[cfg(feature = "realtime")]
    pub(crate) fn same_signal(&self, other: &Self) -> bool {
        self.signal.same_channel(&other.signal)
    }
    pub fn cancel(&self) {
        self.signal.send_replace(true);
    }
    pub fn is_cancelled(&self) -> bool {
        *self.signal.borrow()
    }
    pub async fn cancelled(&self) {
        let mut receiver = self.signal.subscribe();
        loop {
            if *receiver.borrow_and_update() {
                return;
            }
            if receiver.changed().await.is_err() {
                return;
            }
        }
    }
}
/// Poll the two existing cancellation sources by reference. Keep their state
/// pinned once, rather than embedding another copy in each controlled future.
pub(crate) fn cancelled_with<'a, C, O>(
    mut invocation: std::pin::Pin<&'a mut C>,
    mut causal: Option<std::pin::Pin<&'a mut O>>,
) -> impl std::future::Future<Output = ()> + 'a
where
    C: std::future::Future<Output = ()> + 'a,
    O: std::future::Future<Output = ()> + 'a,
{
    std::future::poll_fn(move |cx| {
        if invocation.as_mut().poll(cx).is_ready()
            || causal
                .as_mut()
                .is_some_and(|owner| owner.as_mut().poll(cx).is_ready())
        {
            std::task::Poll::Ready(())
        } else {
            std::task::Poll::Pending
        }
    })
}

/// One caller signal and absolute timer, borrowed across cancellable boundaries.
pub(crate) struct ExecutionWindow<'a, C> {
    pub cancel: std::pin::Pin<&'a mut C>,
    pub timer: Option<std::pin::Pin<&'a mut tokio::time::Sleep>>,
}

impl<C: std::future::Future<Output = ()>> ExecutionWindow<'_, C> {
    pub async fn run<T>(
        &mut self,
        work: impl std::future::Future<Output = crate::Result<T>>,
    ) -> crate::Result<T> {
        let Some(timer) = self.timer.as_mut() else {
            return tokio::select! {
                biased;
                _ = self.cancel.as_mut() => Err(crate::Error::Cancelled),
                result = work => result,
            };
        };
        let deadline = timer.deadline();
        tokio::select! {
            biased;
            _ = self.cancel.as_mut() => Err(crate::Error::Cancelled),
            _ = timer.as_mut() => Err(crate::Error::Timeout),
            result = async {
                if tokio::time::Instant::now() >= deadline {
                    return Err(crate::Error::Timeout);
                }
                within(deadline, work).await
            } => result,
        }
    }

    pub async fn check(&mut self) -> crate::Result<()> {
        self.run(std::future::ready(Ok(()))).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn cancellation_is_not_lost_before_subscription() {
        let token = CancellationToken::new();
        token.cancel();
        tokio::time::timeout(std::time::Duration::from_millis(20), token.cancelled())
            .await
            .unwrap();
    }
    #[tokio::test]
    async fn clones_share_cancellation() {
        let token = CancellationToken::new();
        let child = token.clone();
        tokio::spawn(async move {
            child.cancel();
        });
        token.cancelled().await;
        assert!(token.is_cancelled());
    }
}
