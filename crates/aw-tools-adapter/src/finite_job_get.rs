//! Typed finite Job status through the original runtime and Job owner.

use crate::{
    finite_job_ack::append_finite_provenance,
    finite_job_read::conditional_snapshot,
    job_host::JobHost,
    job_runtime::{JobPayloadRead, JobRuntime},
    Error, Result,
};
use aw_agent_core::{ToolContext, ToolOutput};
use aw_tools::filesystem::{
    job::{Lifecycle, NodeState},
    job_manager::{FiniteJobKind, JobManager, Snapshot, MAX_COMPACT_JOB_STATUS_BYTES},
};
use std::sync::Arc;

/// One finite Job or node observation. Status does not grant payload access.
#[derive(Clone, Copy, Debug)]
pub struct FiniteJobGet<'a> {
    pub reference: &'a str,
    /// Compatibility input only: finite waits end on settlement or deadline,
    /// not on a revision change or the arrival of output.
    pub revision: Option<u64>,
    pub wait_ms: u64,
    /// Combined raw stdout/stderr bytes. None uses the host default; zero
    /// requests metadata only. Status tails never confer delivery credit.
    pub tail: Option<usize>,
}

impl<'a> FiniteJobGet<'a> {
    pub fn new(reference: &'a str) -> Self {
        Self {
            reference,
            revision: None,
            wait_ms: 0,
            tail: None,
        }
    }
}

impl JobRuntime {
    /// Observe under the original admitted context or explicit trusted host
    /// operation. Requires the independent exact jobs_get Read grant; optional
    /// Process tails also require jobs_read and the original producer proof.
    /// This neither admits an outer Tool nor acknowledges retained output.
    pub async fn get_finite(
        &self,
        ctx: &ToolContext,
        request: FiniteJobGet<'_>,
    ) -> Result<ToolOutput> {
        let host = self.host_for(ctx)?;
        self.get_finite_with_host(ctx, &host, request).await
    }

    // Preserve the host captured before the model adapter awaits Agent routing.
    pub(crate) async fn get_finite_with_host(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        request: FiniteJobGet<'_>,
    ) -> Result<ToolOutput> {
        let FiniteJobGet {
            reference,
            revision,
            wait_ms,
            tail,
        } = request;
        if reference.is_empty() || reference.len() > 2048 || reference.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid execution ref"));
        }
        if revision == Some(0) {
            return Err(Error::Denied("invalid Job revision"));
        }
        let profile = self.job_profile();
        if wait_ms > profile.get_wait_max_ms {
            return Err(Error::Denied(
                "jobs_get wait_ms exceeds configured Job wait ceiling",
            ));
        }
        if tail.is_some_and(|tail| tail > profile.get_tail_max) {
            return Err(Error::Denied(
                "jobs_get tail exceeds configured combined-byte ceiling",
            ));
        }
        let budget = ctx.result_budget(self.result_limit())?;
        let status = self.status_read(ctx, host)?;
        let (id, node) = host.resolve_job_ref(reference)?;
        let kind = host
            .manager()
            .finite_kind(&id)
            .map_err(|_| Error::Denied("Job kind unavailable"))?;
        // Capture both exact grants before waiting. A later regrant must not
        // reopen this observation, including its optional payload projection.
        let tail = StatusTail::prepare(self, ctx, host, &id, node, kind, tail)?;
        status.check_current()?;
        let causal_cancelled = async {
            if let Some(scope) = &ctx.execution_scope {
                scope.cancellation().cancelled().await;
            } else {
                std::future::pending::<()>().await;
            }
        };
        let snapshot = tokio::select! {
            biased;
            _ = ctx.cancellation.cancelled() => return Err(Error::Cancelled),
            _ = causal_cancelled => return Err(Error::Cancelled),
            snapshot = conditional_snapshot(host, &id, node, revision, wait_ms, &ctx.cancellation) => snapshot?,
        };
        status.check()?;
        let mut content = render_status(host, &id, node, &snapshot)?;
        append_finite_provenance(host, &id, budget, &mut content)?;
        // Keep optional bytes local until status and tail share the original
        // Actor's final authority check. Producer proof remains preflight.
        let metadata_len = content.len();
        let payload = tail.append(host, &id, budget, &mut content)?;
        match status.check_delivery(payload) {
            Err(Error::Denied(_)) if payload.is_some() && !tail.is_explicit() => {
                content.truncate(metadata_len);
                content.push_str("\ntail=denied");
                // A default tail may be omitted, but mandatory status authority
                // and its original namespace must still be current.
                status.check_delivery(None)?;
            }
            result => result?,
        }
        let output = ToolOutput::text(content);
        output.validate_with_limit(budget)?;
        Ok(output)
    }
}

fn render_status(
    host: &JobHost,
    id: &str,
    node: Option<usize>,
    snapshot: &Snapshot,
) -> Result<String> {
    let reference = host.job_ref(id, node)?;
    if let Some(node) = node {
        let plans = host
            .manager()
            .plans(id)
            .map_err(|_| Error::Denied("Job plan is unavailable"))?;
        let tool = plans
            .get(node.saturating_sub(1))
            .ok_or(Error::Denied("Job node is unavailable"))?
            .tool()
            .name();
        let state = host
            .manager()
            .node_state(id, node)
            .map_err(|_| Error::Denied("Job node is unavailable"))?;
        aw_tools::receipt::render_plain(
            aw_tools::receipt::Receipt::NodeStatus {
                reference: &reference,
                tool,
                revision: snapshot.sequence,
                state,
                journal_unknown: snapshot.journal_unknown,
                terminal: if matches!(state, NodeState::Terminal { .. }) {
                    host.manager()
                        .process_terminal(id, node)
                        .map_err(|_| Error::Protocol("Job Process terminal facts unavailable"))?
                } else {
                    None
                },
            },
            MAX_COMPACT_JOB_STATUS_BYTES,
        )
        .map_err(|_| Error::Protocol("cannot render typed compact node status"))
    } else {
        aw_tools::receipt::render_plain(
            aw_tools::receipt::Receipt::JobStatus {
                reference: &reference,
                snapshot,
                terminal: if snapshot.lifecycle == Lifecycle::Terminal && snapshot.total == 1 {
                    host.manager()
                        .process_terminal(id, 1)
                        .map_err(|_| Error::Protocol("Job Process terminal facts unavailable"))?
                } else {
                    None
                },
                next: None,
            },
            MAX_COMPACT_JOB_STATUS_BYTES,
        )
        .map_err(|_| Error::Protocol("cannot render typed compact Job status"))
    }
}

/// A Graph root projects status, never a concatenation of node logs.
fn process_tail_coordinate(
    manager: &JobManager,
    id: &str,
    node: Option<usize>,
    kind: FiniteJobKind,
) -> Result<Option<usize>> {
    if kind == FiniteJobKind::Process && node.is_none() {
        return Ok(Some(1));
    }
    if let Some(node) = node {
        let plans = manager
            .plans(id)
            .map_err(|_| Error::Denied("Job plan unavailable"))?;
        if plans
            .get(node.saturating_sub(1))
            .is_some_and(|plan| plan.tool().is_shell())
        {
            return Ok(Some(node));
        }
    }
    Ok(None)
}

enum StatusTail<'a> {
    None,
    Denied,
    Read {
        read: JobPayloadRead<'a>,
        coordinate: usize,
        limit: usize,
        explicit: bool,
    },
}

impl<'a> StatusTail<'a> {
    fn prepare(
        runtime: &'a JobRuntime,
        ctx: &'a ToolContext,
        host: &Arc<JobHost>,
        id: &str,
        node: Option<usize>,
        kind: FiniteJobKind,
        requested: Option<usize>,
    ) -> Result<Self> {
        let limit = requested.unwrap_or(runtime.job_profile().get_tail_default);
        if limit == 0 {
            return Ok(Self::None);
        }
        let Some(coordinate) = process_tail_coordinate(host.manager(), id, node, kind)? else {
            return if requested.is_some() {
                Err(Error::Denied(
                    "tail is supported only by Process Job streams",
                ))
            } else {
                Ok(Self::None)
            };
        };
        match runtime.payload_read(ctx, host, id) {
            Ok(read) => Ok(Self::Read {
                read,
                coordinate,
                limit,
                explicit: requested.is_some(),
            }),
            Err(Error::Denied(_)) if requested.is_none() => Ok(Self::Denied),
            Err(Error::Denied(_)) => {
                Err(Error::Denied("Job output tail is not currently authorized"))
            }
            Err(error) => Err(error),
        }
    }

    fn is_explicit(&self) -> bool {
        matches!(self, Self::Read { explicit: true, .. })
    }

    fn append(
        &self,
        host: &JobHost,
        id: &str,
        budget: usize,
        content: &mut String,
    ) -> Result<Option<&JobPayloadRead<'a>>> {
        let Self::Read {
            read,
            coordinate,
            limit,
            explicit,
        } = self
        else {
            if matches!(self, Self::Denied) {
                content.push_str("\ntail=denied");
            }
            return Ok(None);
        };
        if !tail_authorized(read, *explicit)? {
            content.push_str("\ntail=denied");
            return Ok(None);
        }
        // Lossy UTF-8 can expand threefold. Reserve status and markers first.
        let capacity = budget.saturating_sub(content.len().saturating_add(128)) / 3;
        let take = (*limit).min(capacity);
        if take == 0 {
            content.push_str("\ntail=budget");
            return Ok(Some(read));
        }
        let owner = host
            .manager()
            .job_output_owner(id)
            .map_err(|_| Error::Denied("Job output owner unavailable"))?;
        let output = host
            .manager()
            .process_tail_for_owner(id, *coordinate, owner, take);
        // Keep bytes local until the original Actor/producer grant recheck.
        let mut projected = String::new();
        match output {
            Ok((stdout, stderr)) => {
                for (stream, page) in [("stdout", stdout), ("stderr", stderr)] {
                    if let Some(page) = page {
                        let end = page.offset + page.bytes.len() as u64;
                        projected.push_str(&format!(
                            "\n{stream} [{}..{}]{}:\n",
                            page.offset,
                            end,
                            if page.writer_finished { " eof" } else { "" }
                        ));
                        projected.push_str(&String::from_utf8_lossy(&page.bytes));
                    }
                }
            }
            Err(aw_tools::filesystem::job_manager::Error::OutputReleased) => {
                projected.push_str("\ntail=released");
            }
            Err(aw_tools::filesystem::job_manager::Error::OutputMissing) => {
                projected.push_str("\ntail=unavailable");
            }
            Err(_) => return Err(Error::Denied("Job output tail unavailable")),
        }
        if take < *limit {
            projected.push_str("\ntail=capped");
        }
        if !tail_authorized(read, *explicit)? {
            content.push_str("\ntail=denied");
            return Ok(None);
        }
        if content.len().saturating_add(projected.len()) > budget {
            return Err(Error::Limit("Job status and tail exceed result budget"));
        }
        content.push_str(&projected);
        Ok(Some(read))
    }
}

fn tail_authorized(read: &JobPayloadRead<'_>, explicit: bool) -> Result<bool> {
    match read.check() {
        Ok(()) => Ok(true),
        Err(Error::Denied(_)) if !explicit => Ok(false),
        Err(Error::Denied(_)) => Err(Error::Denied("Job output tail revoked before delivery")),
        Err(error) => Err(error),
    }
}
