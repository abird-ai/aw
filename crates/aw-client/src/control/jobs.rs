//! Pull-based Jobs observation and Turn history on an attached connection.

use super::StdioClient;
use crate::{Error, Result};
use aw_control::{
    AgentTurns, GetJobRequest, JobSnapshot, JobTarget, JobVersion, ListTurnsRequest,
    MAX_JOB_WAIT_MS,
};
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

/// A bounded sequence of pages from one Agent's Turn history.
#[must_use = "the owner is not contacted until next() is polled"]
pub struct TurnHistoryPages<'a, R, W> {
    client: &'a mut StdioClient<R, W>,
    next_request: Option<ListTurnsRequest>,
    remaining: u8,
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> StdioClient<R, W> {
    /// Pull up to `max_pages` through [`Self::jobs_list_turns`]. Each page uses
    /// the requested limit. A zero budget performs no I/O.
    ///
    /// Save each processed page's `next_cursor` with its application results.
    /// To resume, select the same timeline and set `request.cursor` to the
    /// saved continuation. A page with `next_cursor == None` completes the listing.
    pub fn turn_history_pages(
        &mut self,
        request: ListTurnsRequest,
        max_pages: u8,
    ) -> TurnHistoryPages<'_, R, W> {
        TurnHistoryPages {
            client: self,
            next_request: (max_pages > 0).then_some(request),
            remaining: max_pages,
        }
    }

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

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> TurnHistoryPages<'_, R, W> {
    /// Fetch one page. Reaching the end of the listing, exhausting the page
    /// budget or returning an error makes subsequent calls yield `Ok(None)`.
    /// Dropping an in-flight exchange closes the connection and ends this pager.
    pub async fn next(&mut self) -> Result<Option<AgentTurns>> {
        let Some(request) = self.next_request.take() else {
            return Ok(None);
        };
        let page = self.client.jobs_list_turns(request).await?;
        self.remaining -= 1;
        if self.remaining > 0 {
            self.next_request = page.next_cursor.as_ref().map(|cursor| {
                let mut next = ListTurnsRequest::new(page.agent.clone(), page.limit);
                next.cursor = Some(cursor.clone());
                next
            });
        }
        Ok(Some(page))
    }
}
