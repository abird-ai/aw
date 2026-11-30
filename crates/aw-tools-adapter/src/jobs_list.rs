//! Typed metadata listing through the original finite and Agent Job owners.

use crate::{
    agent_jobs::{AgentJobGet, AgentJobListRequest},
    finite_job_ack::append_finite_provenance,
    job_host::JobHost,
    job_runtime::JobRuntime,
    Error, Result,
};
use aw_agent_core::{ToolContext, ToolOutput};
use aw_tools::{
    execution_ref::JobRef,
    filesystem::job_manager::{Error as JobManagerError, Snapshot},
};
use std::sync::Arc;

/// Original exposed roots, newest first. Cursors remain opaque and bound to
/// their original owner and authority; the configured host ceiling bounds limit.
#[derive(Clone, Copy, Debug, Default)]
pub struct JobsList<'a> {
    pub cursor: Option<&'a str>,
    pub limit: Option<usize>,
}

impl JobsList<'_> {
    pub(crate) fn validate(&self, ceiling: usize) -> Result<()> {
        if self
            .cursor
            .is_some_and(|cursor| cursor.is_empty() || cursor.len() > 512)
        {
            return Err(Error::Denied("invalid jobs_list cursor"));
        }
        if self
            .limit
            .is_some_and(|limit| !(1..=ceiling).contains(&limit))
        {
            return Err(Error::Denied("jobs_list limit exceeds host ceiling"));
        }
        Ok(())
    }
}

/// Both original indexes supply a cursor after each consumed root. A row that
/// does not fit remains ahead of that cursor; unavailable roots still advance.
struct ListOutput {
    rows: Vec<String>,
    bytes: usize,
    after: Option<String>,
    stopped: bool,
    budget: usize,
}

impl ListOutput {
    fn new(budget: usize) -> Self {
        Self {
            rows: Vec::new(),
            bytes: 0,
            after: None,
            stopped: false,
            budget,
        }
    }

    fn consume(
        &mut self,
        row: Result<Option<String>>,
        after: &str,
        more_after: bool,
    ) -> Result<bool> {
        let row = match row {
            Ok(row) => row,
            Err(Error::Limit(_)) => {
                self.stopped = true;
                return Ok(false);
            }
            Err(error) => return Err(error),
        };
        if let Some(row) = row {
            let bytes = self.bytes + usize::from(!self.rows.is_empty()) + row.len();
            let marker = if more_after {
                1 + "more cursor=".len() + after.len()
            } else {
                0
            };
            if bytes + marker > self.budget {
                self.stopped = true;
                return Ok(false);
            }
            self.rows.push(row);
            self.bytes = bytes;
        }
        self.after = Some(after.to_owned());
        Ok(true)
    }

    fn finish(mut self, has_more: bool) -> Result<ToolOutput> {
        if has_more || self.stopped {
            let after = self.after.ok_or(Error::Limit(
                "one jobs_list row cannot fit configured result ceiling",
            ))?;
            let marker = format!("more cursor={after}");
            if self.bytes + usize::from(!self.rows.is_empty()) + marker.len() > self.budget {
                return Err(Error::Limit(
                    "jobs_list continuation cannot fit configured result ceiling",
                ));
            }
            self.rows.push(marker);
        }
        let output = ToolOutput::text(self.rows.join("\n"));
        output.validate_with_limit(self.budget)?;
        Ok(output)
    }
}

fn render_snapshot(reference: &JobRef, snapshot: &Snapshot) -> Result<String> {
    aw_tools::receipt::render_plain(
        aw_tools::receipt::Receipt::JobStatus {
            reference,
            snapshot,
            terminal: None,
            next: None,
        },
        aw_tools::filesystem::job_manager::MAX_COMPACT_JOB_STATUS_BYTES,
    )
    .map_err(|_| Error::Protocol("cannot render typed compact Job status"))
}

fn finite_row(host: &JobHost, snapshot: &Snapshot, budget: usize) -> Result<Option<String>> {
    let projection = (|| {
        let reference = host.job_ref(&snapshot.id, None)?;
        let mut row = render_snapshot(&reference, snapshot)?;
        append_finite_provenance(host, &snapshot.id, budget, &mut row)?;
        Ok(row)
    })();
    match projection {
        Ok(row) => Ok(Some(row)),
        // Retention can retire the original owner between status and provenance.
        // Only known absence consumes that position; unexpected failures stay errors.
        Err(error) => match host.manager().get(&snapshot.id) {
            Err(JobManagerError::NotFound | JobManagerError::NotExposed) => Ok(None),
            Err(_) => Err(Error::Protocol("published finite Job owner is unavailable")),
            Ok(_) => Err(error),
        },
    }
}

impl JobRuntime {
    /// Observe original finite/Agent metadata under independent jobs_list Read
    /// authority. This never reads payload, grants delivery credit or acknowledges it.
    pub async fn list_jobs(&self, ctx: &ToolContext, request: JobsList<'_>) -> Result<ToolOutput> {
        request.validate(self.job_list_limit())?;
        let host = self.host_for(ctx)?;
        self.list_jobs_with_host(ctx, &host, request).await
    }

    pub(crate) async fn list_jobs_with_host(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        request: JobsList<'_>,
    ) -> Result<ToolOutput> {
        request.validate(self.job_list_limit())?;
        let limit = request
            .limit
            .unwrap_or_else(|| self.job_list_limit().min(20));
        let budget = ctx.result_budget(self.result_limit())?;
        let read = self.list_read(ctx, host)?;
        // Retain this original router for the whole observation. Its Store/ACL
        // checks remain authoritative; listing is not an atomic all-owner snapshot.
        if let Some(router) = self.agent_jobs_router()? {
            let authority_fingerprint = host.jobs_list_authority_fingerprint(&ctx.actor)?;
            if let Some(page) = read
                .observe(router.list(
                    ctx,
                    AgentJobListRequest {
                        cursor: request.cursor.map(str::to_owned),
                        limit,
                        authority_fingerprint,
                    },
                ))
                .await?
            {
                let mut projection = ListOutput::new(budget);
                for (index, item) in page.items.iter().enumerate() {
                    let row = if let Some(output) = read
                        .observe(router.get(
                            ctx,
                            AgentJobGet {
                                reference: item.reference.clone(),
                                revision: None,
                                wait_ms: 0,
                            },
                        ))
                        .await?
                    {
                        Ok(Some(output.content))
                    } else {
                        match host.list_job_snapshot(&item.reference) {
                            Ok(Some(snapshot)) => finite_row(host, &snapshot, budget),
                            Ok(None) | Err(Error::Denied(_)) => Ok(None),
                            Err(error) => Err(error),
                        }
                    };
                    if !projection.consume(
                        row,
                        &item.after_cursor,
                        index + 1 < page.items.len() || page.next_cursor.is_some(),
                    )? {
                        break;
                    }
                }
                let output = projection.finish(page.next_cursor.is_some())?;
                read.check()?;
                return Ok(output);
            }
        }

        let page = host.list_jobs_page(&ctx.actor, request.cursor, limit)?;
        let mut projection = ListOutput::new(budget);
        for (index, item) in page.items.iter().enumerate() {
            let row = match item.snapshot.as_ref() {
                Some(snapshot) => finite_row(host, snapshot, budget),
                None => Ok(None),
            };
            if !projection.consume(
                row,
                &item.after_cursor,
                index + 1 < page.items.len() || page.next_cursor.is_some(),
            )? {
                break;
            }
        }
        let output = projection.finish(page.next_cursor.is_some())?;
        read.check()?;
        Ok(output)
    }
}
