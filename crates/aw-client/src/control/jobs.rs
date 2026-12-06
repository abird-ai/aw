//! Pull-based, bounded observation of one exact target on an attached connection.

use super::StdioClient;
use crate::{Error, Result};
use aw_control::{GetJobRequest, JobSnapshot, JobTarget, JobVersion, MAX_JOB_WAIT_MS};
use tokio::io::{AsyncRead, AsyncWrite};

/// Borrows the connection; no background task, subscription or execution handle.
#[must_use = "the owner is not contacted until next() is polled"]
pub struct JobWindow<'a, R, W> {
    client: &'a mut StdioClient<R, W>,
    target: JobTarget,
    after: Option<JobVersion>,
    remaining: u8,
    wait_ms: u32,
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> StdioClient<R, W> {
    /// Read once, then watch for changes to that snapshot on explicit `next()` calls.
    /// `max_calls` includes the initial read; zero requests no I/O. `wait_ms` is a
    /// per-watch server wait, not an end-to-end transport deadline. Zero compares
    /// immediately. Dropping the window between calls only releases the borrow.
    ///
    /// ```no_run
    /// use aw_client::{contracts::{JobSnapshot, TurnRef}, StdioClient};
    /// use tokio::io::{AsyncRead, AsyncWrite};
    ///
    /// async fn inspect<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    ///     client: &mut StdioClient<R, W>, turn: TurnRef,
    /// ) -> aw_client::Result<()> {
    ///     let mut window = client.watch_job(turn, 4, 250)?;
    ///     while let Some(outcome) = window.next().await? {
    ///         match outcome {
    ///             JobSnapshot::Snapshot { value, .. } => println!("{value:?}"),
    ///             JobSnapshot::Unchanged { .. } => continue,
    ///             JobSnapshot::Stale => break, // decide whether to start a new window
    ///         }
    ///     }
    ///     Ok(())
    /// }
    /// ```
    pub fn watch_job(
        &mut self,
        target: impl Into<JobTarget>,
        max_calls: u8,
        wait_ms: u32,
    ) -> Result<JobWindow<'_, R, W>> {
        if wait_ms > MAX_JOB_WAIT_MS {
            return Err(Error::Protocol("job wait exceeds protocol limit"));
        }
        Ok(JobWindow {
            client: self,
            target: target.into(),
            after: None,
            remaining: max_calls,
            wait_ms,
        })
    }
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> JobWindow<'_, R, W> {
    /// At most one original read or watch. Returns `None` when the call budget
    /// is spent or after a stale cursor or error. `Unchanged` also spends a call.
    /// Changes may coalesce. No implicit rebaseline, retry or Turn cancellation.
    /// Dropping an in-flight exchange closes the underlying ordered connection.
    pub async fn next(&mut self) -> Result<Option<JobSnapshot>> {
        // End the window even if the in-flight future is dropped, not just on Err.
        let remaining = std::mem::take(&mut self.remaining);
        if remaining == 0 {
            return Ok(None);
        }
        let target = self.target.clone();
        let after = self.after.take();
        let wait_ms = if after.is_some() { self.wait_ms } else { 0 };
        let outcome = self
            .client
            .jobs_get(GetJobRequest {
                target,
                after,
                wait_ms,
            })
            .await?;
        if let JobSnapshot::Snapshot { version, .. } | JobSnapshot::Unchanged { version } = &outcome
        {
            self.after = Some(version.clone());
            self.remaining = remaining - 1;
        }
        Ok(Some(outcome))
    }
}
