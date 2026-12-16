//! Downward limits only. Never inherit an Actor, a port or a release.
use super::{Error, ProcessInvocation, Result};
use aw_agent_core::CancellationToken;
use aw_control::process_extension::MAX_CALLBACK_DEPTH;
use std::{
    future::{poll_fn, Future},
    sync::{
        atomic::{AtomicU16, Ordering},
        Arc,
    },
    task::Poll,
};
use tokio::time::Instant;

tokio::task_local! {
    static ACTIVE: Arc<Frame>;
}

pub(super) struct Frame {
    parent: Option<Arc<Self>>,
    cancel: CancellationToken,
    deadline: Instant,
    remaining: AtomicU16,
    pub(super) depth: u8,
}

impl Frame {
    pub(super) fn enter(ctx: &mut ProcessInvocation<'_>) -> Result<Arc<Self>> {
        let parent = ACTIVE.try_with(Arc::clone).ok();
        let mut depth = 0;
        if let Some(outer) = &parent {
            depth = outer.depth + 1;
            if depth > MAX_CALLBACK_DEPTH {
                return Err(Error::Limit("nested callback depth exhausted"));
            }
            ctx.deadline = ctx.deadline.min(outer.deadline);
            let available = outer.available()?;
            if ctx.nested_calls > 0 && available == 0 {
                return Err(Error::Limit("nested callback calls exhausted"));
            }
            ctx.nested_calls = ctx.nested_calls.min(available);
        }
        Ok(Arc::new(Self {
            parent,
            cancel: ctx.cancellation.clone(),
            deadline: ctx.deadline,
            remaining: AtomicU16::new(ctx.nested_calls),
            depth,
        }))
    }

    pub(super) fn available(&self) -> Result<u16> {
        let now = Instant::now();
        let mut available = u16::MAX;
        let mut next = Some(self);
        while let Some(frame) = next {
            if frame.cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if now >= frame.deadline {
                return Err(Error::Timeout);
            }
            available = available.min(frame.remaining.load(Ordering::Relaxed));
            next = frame.parent.as_deref();
        }
        Ok(available)
    }

    pub(super) fn check_live() -> Result<()> {
        ACTIVE.with(|frame| frame.available().map(|_| ()))
    }

    pub(super) fn charge() -> Result<()> {
        ACTIVE.with(|frame| {
            if frame.available()? == 0 {
                return Err(Error::Limit("nested callback calls exhausted"));
            }
            // An ancestor may be polled by one task only; no yield between
            // checking and charging the whole path.
            let mut next = Some(frame.as_ref());
            while let Some(frame) = next {
                frame.remaining.fetch_sub(1, Ordering::Relaxed);
                next = frame.parent.as_deref();
            }
            Ok(())
        })
    }

    pub(super) async fn run<T>(
        self: &Arc<Self>,
        work: impl Future<Output = Result<T>>,
    ) -> Result<T> {
        let work = ACTIVE.scope(self.clone(), work);
        tokio::pin!(work);
        poll_fn(|cx| {
            // A retained future cannot resume under a different parent or
            // detach from the original cancellation and deadline.
            let original = ACTIVE
                .try_with(|live| {
                    self.parent
                        .as_ref()
                        .is_some_and(|parent| Arc::ptr_eq(parent, live))
                })
                .unwrap_or(self.parent.is_none());
            if !original {
                return Poll::Ready(Err(Error::Denied("callback parent expired")));
            }
            // timeout_at polls work first. Do not resume a suspended host
            // call or transport exchange when its scope has already expired.
            self.available()?;
            work.as_mut().poll(cx)
        })
        .await
    }
}
