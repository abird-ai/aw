//! Typed finite Job reads through the original runtime and output owner.

use crate::{job_host::JobHost, job_runtime::JobRuntime, Error, Result};
use aw_agent_core::{ToolContext, ToolOutput};
use aw_tools::{
    budget::SerializedResultBytes,
    filesystem::job_manager::{FiniteJobKind, OutputPage, Snapshot},
};
use base64::Engine as _;
use std::{sync::Arc, time::Duration};

pub use aw_tools::filesystem::job_manager::{OutputPosition, OutputStream};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobReadEncoding {
    Text,
    Base64,
}
impl JobReadEncoding {
    fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Base64 => "base64",
        }
    }
}

/// One retained finite result or stream. Raw page and serialized result
/// budgets remain independent; the original ToolContext supplies the latter.
#[derive(Clone, Copy, Debug)]
pub struct FiniteJobRead<'a> {
    pub reference: &'a str,
    /// None selects the Job's natural result; Graph roots expose Result only.
    pub view: Option<OutputStream>,
    pub position: OutputPosition,
    /// Raw bytes, bounded by the original runtime's Job profile.
    pub limit: Option<usize>,
    pub encoding: JobReadEncoding,
    pub wait_ms: u64,
}
impl<'a> FiniteJobRead<'a> {
    pub fn new(reference: &'a str) -> Self {
        Self {
            reference,
            view: None,
            position: OutputPosition::Absolute(0),
            limit: None,
            encoding: JobReadEncoding::Text,
            wait_ms: 0,
        }
    }
}

impl JobRuntime {
    /// Read under the original admitted ToolContext or explicit trusted host
    /// operation. This checks peer authority; it does not admit an outer Tool.
    ///
    /// A successful return records the bounded raw prefix delivered to this
    /// caller. It never ACKs or claims those bytes reached a later model reply.
    pub async fn read_finite(
        &self,
        ctx: &ToolContext,
        request: FiniteJobRead<'_>,
    ) -> Result<ToolOutput> {
        let host = self.host_for(ctx)?;
        self.read_finite_with_host(ctx, &host, request).await
    }

    // The model adapter captures this host before awaiting Agent-history routing.
    pub(crate) async fn read_finite_with_host(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        request: FiniteJobRead<'_>,
    ) -> Result<ToolOutput> {
        let FiniteJobRead {
            reference,
            view,
            position,
            limit,
            encoding,
            wait_ms,
        } = request;
        if reference.is_empty() || reference.len() > 2048 || reference.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid execution ref"));
        }
        let profile = self.job_profile();
        let limit = profile
            .resolve_read_page(limit)
            .map_err(|_| Error::Denied("invalid jobs_read raw page size"))?
            .get();
        if wait_ms > profile.read_wait_max_ms {
            return Err(Error::Denied(
                "jobs_read wait_ms exceeds configured Job wait ceiling",
            ));
        }
        if wait_ms != 0 && matches!(position, OutputPosition::Tail(_)) {
            return Err(Error::Denied(
                "negative-offset jobs_read is an immediate tail snapshot",
            ));
        }
        let budget = SerializedResultBytes::new(
            ctx.extended_result_budget(aw_agent_core::tool::MAX_AGENT_TOOL_RESULT_BYTES)?,
        )
        .expect("validated ToolContext result budget is non-zero");
        let (id, node) = host.resolve_job_ref(reference)?;
        let read = self.payload_read(ctx, host, &id)?;
        let kind = host
            .manager()
            .finite_kind(&id)
            .map_err(|_| Error::Denied("Job kind is unavailable"))?;
        let view = match view {
            None => None,
            Some(OutputStream::Result) => Some("result"),
            Some(OutputStream::Stdout) => Some("stdout"),
            Some(OutputStream::Stderr) => Some("stderr"),
        };
        let encoding = encoding.as_str();
        let mut delivered = None;
        let content = if kind == FiniteJobKind::Graph && node.is_none() {
            let OutputPosition::Absolute(offset) = position else {
                return Err(Error::Denied(
                    "Graph aggregate result needs an absolute offset",
                ));
            };
            if view.is_some_and(|view| view != "result") {
                return Err(Error::Denied(
                    "Graph root exposes only the result view; use n:<coordinate> for streams",
                ));
            }
            if wait_ms != 0 {
                let _ =
                    conditional_snapshot(host, &id, None, None, wait_ms, &ctx.cancellation).await?;
            }
            read.check()?;
            graph_result_page(host.manager(), &id, offset, limit, encoding, budget)?
        } else {
            let (coordinate, stream) = stream_for(host.manager(), &id, kind, node, view)?;
            if let OutputPosition::Absolute(offset) = position {
                wait_for_output(
                    host,
                    &id,
                    coordinate,
                    stream,
                    offset,
                    wait_ms,
                    &ctx.cancellation,
                )
                .await?;
            }
            read.check()?;
            let owner = host
                .manager()
                .job_output_owner(&id)
                .map_err(|_| Error::Denied("Job output owner is unavailable"))?;
            let page = host
                .manager()
                .output_page_for_owner_at(&id, coordinate, stream, owner, position, limit)
                .map_err(|_| Error::Denied("Job output view is unavailable"))?;
            let (rendered, credited) = render_output_page(&page, page.offset, encoding, budget)?;
            delivered = Some((coordinate, stream, owner, page.offset, credited));
            rendered
        };
        let output = ToolOutput::text(content);
        output.validate_with_limit(budget.get())?;
        read.check()?;
        if let Some((coordinate, stream, owner, start, count)) = delivered {
            host.manager()
                .record_delivered_output(&id, coordinate, stream, owner, start, count)
                .map_err(|_| {
                    Error::Denied("Job output owner cannot record this delivered prefix")
                })?;
        }
        Ok(output)
    }
}

pub(crate) fn render_output_page(
    page: &OutputPage,
    offset: u64,
    encoding: &str,
    budget: SerializedResultBytes,
) -> Result<(String, usize)> {
    let budget = budget.get();
    let render = |bytes: &[u8]| -> Result<String> {
        let next = offset
            .checked_add(bytes.len() as u64)
            .ok_or(Error::Limit("Job output continuation offset overflow"))?;
        let has_more = next < page.retained_bytes;
        let mut content = if encoding == "base64" {
            base64::engine::general_purpose::STANDARD.encode(bytes)
        } else {
            String::from_utf8_lossy(bytes).into_owned()
        };
        let mut metadata = Vec::new();
        if has_more {
            metadata.push(format!("more offset={next}"));
        }
        if page.truncated {
            metadata.push(format!(
                "truncated retained={} total={}",
                page.retained_bytes, page.total_bytes
            ));
        }
        if !metadata.is_empty() {
            if !content.is_empty() && !content.ends_with('\n') {
                content.push('\n');
            }
            content.push_str(&metadata.join("\n"));
        }
        Ok(content)
    };

    if page.bytes.is_empty() {
        let rendered = render(&[])?;
        return (rendered.len() <= budget)
            .then_some((rendered, 0))
            .ok_or(Error::Limit(
                "Job output metadata exceeds configured result ceiling",
            ));
    }
    let mut low = 0usize;
    let mut high = page.bytes.len();
    let mut best = None;
    while low <= high {
        let mid = low + (high - low) / 2;
        let rendered = render(&page.bytes[..mid])?;
        if rendered.len() <= budget {
            best = Some((mid, rendered));
            low = mid.saturating_add(1);
        } else if mid == 0 {
            break;
        } else {
            high = mid - 1;
        }
    }
    let (kept, rendered) = best.ok_or(Error::Limit(
        "Job output metadata exceeds configured result ceiling",
    ))?;
    if kept == 0 {
        return Err(Error::Limit(
            "one Job output byte cannot fit configured result ceiling",
        ));
    }
    Ok((rendered, kept))
}

pub(crate) fn stream_for(
    manager: &aw_tools::filesystem::job_manager::JobManager,
    id: &str,
    kind: FiniteJobKind,
    node: Option<usize>,
    view: Option<&str>,
) -> Result<(usize, OutputStream)> {
    let coordinate = node.unwrap_or(1);
    let plans = manager
        .plans(id)
        .map_err(|_| Error::Denied("Job plan is unavailable"))?;
    let plan = plans
        .get(coordinate.saturating_sub(1))
        .ok_or(Error::Denied("Job node is out of range"))?;
    let shell = plan.tool().is_shell();

    let stream = match view {
        Some("result") => OutputStream::Result,
        Some("stdout") if shell => OutputStream::Stdout,
        Some("stderr") if shell => OutputStream::Stderr,
        Some("stdout" | "stderr") => {
            return Err(Error::Denied(
                "native Job nodes expose only the result view",
            ))
        }
        Some(_) => return Err(Error::Denied("invalid Job view")),
        None if node.is_some() => OutputStream::Result,
        None if kind == FiniteJobKind::Process => OutputStream::Stdout,
        None => OutputStream::Result,
    };
    Ok((coordinate, stream))
}

fn graph_result_page(
    manager: &aw_tools::filesystem::job_manager::JobManager,
    id: &str,
    offset: u64,
    limit: usize,
    encoding: &str,
    budget: SerializedResultBytes,
) -> Result<String> {
    let (_, spool_limit) = manager
        .spool_usage()
        .map_err(|_| Error::Protocol("Job spool quota unavailable"))?;
    let render_limit = usize::try_from(spool_limit)
        .unwrap_or(usize::MAX)
        .min(16 * 1024 * 1024);
    let rendered = manager
        .render_graph_result(id, render_limit)
        .map_err(|error| match error {
            aw_tools::filesystem::job_manager::Error::Busy => {
                Error::Conflict("Graph result is not terminal")
            }
            aw_tools::filesystem::job_manager::Error::ReplayUnknown => Error::Conflict(
                "Graph result journal outcome unknown; reconcile before reading aggregate output",
            ),
            _ => Error::Protocol("Graph result projection failed"),
        })?
        .ok_or(Error::Limit(
            "Graph result is too large for aggregate view; read node refs",
        ))?;
    let bytes = rendered.as_bytes();
    let start = usize::try_from(offset)
        .ok()
        .filter(|offset| *offset <= bytes.len())
        .ok_or(Error::Denied("jobs_read offset is past Graph result"))?;
    let end = start.saturating_add(limit).min(bytes.len());
    let page = OutputPage {
        offset: 0,
        bytes: bytes[start..end].to_vec(),
        next_offset: (end < bytes.len()).then_some(end as u64),
        writer_finished: true,
        truncated: false,
        total_bytes: bytes.len() as u64,
        retained_bytes: bytes.len() as u64,
    };
    Ok(render_output_page(&page, offset, encoding, budget)?.0)
}

/// Finite Job waits are settle-or-deadline, never revision-triggered.
/// Subscribe before reading; the watch generation is an invalidation
/// signal only. The JobManager remains the source of truth.
pub(crate) async fn conditional_snapshot(
    host: &crate::job_host::JobHost,
    id: &str,
    node: Option<usize>,
    _observed: Option<u64>,
    wait_ms: u64,
    cancellation: &aw_agent_core::CancellationToken,
) -> Result<Snapshot> {
    let manager = host.manager();
    if wait_ms == 0 {
        return manager
            .get(id)
            .map_err(|_| Error::Denied("Job is not exposed or missing"));
    }
    let mut changes = manager
        .subscribe_changes(id)
        .map_err(|_| Error::Denied("Job is not exposed or missing"))?;
    let deadline = tokio::time::Instant::now() + Duration::from_millis(wait_ms);
    loop {
        let _ = *changes.borrow_and_update();
        let snapshot = manager
            .get(id)
            .map_err(|_| Error::Denied("Job is not exposed or missing"))?;
        let settled = if let Some(node) = node {
            match manager.node_state(id, node) {
                Ok(aw_tools::filesystem::job::NodeState::Terminal { .. }) => true,
                Ok(_) => false,
                Err(_) => return Err(Error::Denied("Job node is unavailable")),
            }
        } else {
            snapshot.lifecycle == aw_tools::filesystem::job::Lifecycle::Terminal
        };
        // A journal-unknown Job cannot publish trustworthy new lifecycle
        // transitions until its original host reconciles the journal.
        // End observation promptly, without claiming execution terminality.
        if settled || snapshot.journal_unknown || tokio::time::Instant::now() >= deadline {
            return Ok(snapshot);
        }
        tokio::select! {
            changed = changes.changed() => {
                if changed.is_err() {
                    return Err(Error::Protocol("Job notification source closed"));
                }
            }
            _ = tokio::time::sleep_until(deadline) => {
                return manager.get(id).map_err(|_| Error::Denied(
                    "Job is not exposed or missing"
                ));
            }
            _ = cancellation.cancelled() => return Err(Error::Cancelled),
        }
    }
}

/// Byte-aware finite-stream observation. A revision alone never completes
/// this wait. Subscribe before inspecting retained bytes so publication
/// between the check and await is observed without polling.
async fn wait_for_output(
    host: &crate::job_host::JobHost,
    id: &str,
    coordinate: usize,
    stream: OutputStream,
    offset: u64,
    wait_ms: u64,
    cancellation: &aw_agent_core::CancellationToken,
) -> Result<()> {
    if wait_ms == 0 {
        return Ok(());
    }
    let manager = host.manager();
    let mut changes = manager
        .subscribe_changes(id)
        .map_err(|_| Error::Denied("Job is not exposed or missing"))?;
    let deadline = tokio::time::Instant::now() + Duration::from_millis(wait_ms);
    loop {
        let _ = *changes.borrow_and_update();
        match manager.output_summary(id, coordinate, stream) {
            Ok((summary, finished)) => {
                if summary.retained_bytes > offset || finished || summary.truncated {
                    return Ok(());
                }
            }
            Err(aw_tools::filesystem::job_manager::Error::OutputMissing) => {
                // The Process node may not have attached its spool yet.
            }
            Err(aw_tools::filesystem::job_manager::Error::OutputReleased) => {
                return Ok(());
            }
            Err(_) => return Err(Error::Denied("Job output view is unavailable")),
        }
        // A Graph node may settle skipped/failed without ever attaching
        // an output stream. Do not keep its reader waiting for siblings.
        match manager.node_state(id, coordinate) {
            Ok(aw_tools::filesystem::job::NodeState::Terminal { .. }) => return Ok(()),
            Ok(_) => {}
            Err(_) => return Err(Error::Denied("Job node is unavailable")),
        }
        let snapshot = manager
            .get(id)
            .map_err(|_| Error::Denied("Job is not exposed or missing"))?;
        // When no requested bytes are ready, do not wait until the caller
        // deadline on a journal-fenced stream; do not fabricate EOF.
        if snapshot.journal_unknown {
            return Err(Error::Conflict(
                "Job journal outcome unknown; reconcile before waiting for output",
            ));
        }
        if snapshot.lifecycle == aw_tools::filesystem::job::Lifecycle::Terminal
            || tokio::time::Instant::now() >= deadline
        {
            return Ok(());
        }
        tokio::select! {
            changed = changes.changed() => {
                if changed.is_err() {
                    return Err(Error::Protocol("Job output notification source closed"));
                }
            }
            _ = tokio::time::sleep_until(deadline) => return Ok(()),
            _ = cancellation.cancelled() => return Err(Error::Cancelled),
        }
    }
}
