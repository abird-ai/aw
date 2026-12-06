//! Typed finite Job reads through the original runtime and output owner.

use crate::{job_host::JobHost, job_runtime::JobRuntime, Error, Result};
use aw_agent_core::{ToolContext, ToolOutput};
use aw_control::{ReadStreamRequest, StreamEncoding, StreamPage, StreamReadPage};
use aw_tools::{
    budget::SerializedResultBytes,
    filesystem::job_manager::{FiniteJobKind, OutputPage, Snapshot, StagedOutputRange},
};
use std::{sync::Arc, time::Duration};

pub use aw_tools::filesystem::job_manager::{JobReadEncoding, OutputPosition, OutputStream};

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

impl crate::job_runtime::AgentListHost {
    /// Pin the payload Tool grant independently of Job listing and status.
    pub fn finite_stream_grant(
        &self,
        authority: &aw_agent_core::tool::ToolBindingAuthority,
        actor: &aw_agent_core::PrincipalId,
    ) -> Result<aw_agent_core::tool::ToolBindingSnapshot> {
        self.require_original_tools(authority)?;
        self.check()?;
        let grant = authority.permitted_binding(actor, "jobs_read")?;
        if grant.effect != aw_agent_core::ToolEffect::Read
            || grant.source != aw_agent_core::ToolSource::trusted_host()
        {
            return Err(Error::Denied("finite Job payload grant is unavailable"));
        }
        Ok(grant)
    }

    /// Read an absolute range without enrolling or crediting an output consumer.
    /// The trusted host supplies its authenticated actor/site and checks their
    /// live Actor grant, writer and Store publication in both calls to `verify`.
    pub fn read_finite_stream(
        &self,
        authority: &aw_agent_core::tool::ToolBindingAuthority,
        actor: &aw_agent_core::PrincipalId,
        site: &str,
        request: &aw_control::ReadStreamRequest,
        verify: impl Fn(&crate::job_host::FiniteJobProvenance) -> Result<()>,
    ) -> Result<StreamPage> {
        self.read_finite_page(
            authority,
            actor,
            site,
            request,
            StreamEncoding::Text,
            verify,
        )?
        .into_text()
        .map_err(|_| Error::Protocol("expected finite text page"))
    }

    /// Inspect the same retained raw range in the requested representation.
    pub fn read_finite_page(
        &self,
        authority: &aw_agent_core::tool::ToolBindingAuthority,
        actor: &aw_agent_core::PrincipalId,
        site: &str,
        request: &ReadStreamRequest,
        encoding: StreamEncoding,
        verify: impl Fn(&crate::job_host::FiniteJobProvenance) -> Result<()>,
    ) -> Result<StreamReadPage> {
        const UNAVAILABLE: Error = Error::Denied("finite Job is unavailable");
        let private = |error| match error {
            Error::Cancelled => error,
            _ => UNAVAILABLE,
        };
        let grant = self
            .finite_stream_grant(authority, actor)
            .map_err(private)?;
        if grant.execution_site != site {
            return Err(UNAVAILABLE);
        }
        request
            .params_with_encoding(encoding)
            .map_err(|_| Error::Limit("invalid finite stream page size"))?;
        let host = self.host().map_err(private)?;
        let target = request.target.as_str();
        let root = request.target.root_ref();
        let (id, node) = host.resolve_job_ref(target).map_err(private)?;
        let provenance = host.finite_job_provenance(&id).map_err(private)?;
        if provenance.canonical_job_ref != root || provenance.initiating_actor != actor.as_str() {
            return Err(UNAVAILABLE);
        }
        let check = || {
            self.check_publication(root)?;
            if !host.payload_authorized(actor, &id) {
                return Err(UNAVAILABLE);
            }
            // Tool availability can call host code. Recheck the Store and Actor
            // only after those calls, then verify the original registration.
            authority.revalidate(actor, &grant)?;
            verify(&provenance)?;
            self.check()
        };
        check().map_err(private)?;
        // Keep both bytes and resource-specific failures private until the final
        // check. An invalid raw page must never earn delivery or ACK credit.
        let page = self
            .project_stream(&host, &id, node, request, encoding)
            .map(|(page, _)| page);
        check().map_err(private)?;
        page
    }

    /// Stage a bounded page from the original retained stream. This reads
    /// no delivery watermark and gives neither the modeled owner nor a consumer credit.
    pub(crate) fn project_stream(
        &self,
        host: &JobHost,
        id: &str,
        node: Option<usize>,
        request: &ReadStreamRequest,
        encoding: StreamEncoding,
    ) -> Result<(StreamReadPage, StagedOutputRange)> {
        const UNAVAILABLE: Error = Error::Denied("finite Job is unavailable");
        let limit = self
            .runtime()
            .map_err(|_| UNAVAILABLE)?
            .job_profile()
            .resolve_read_page(Some(usize::from(request.limit)))
            .map_err(|_| Error::Limit("finite stream page exceeds host limit"))?
            .get();
        let manager = host.manager();
        let kind = manager.finite_kind(id).map_err(|_| UNAVAILABLE)?;
        if node.is_none() && kind != FiniteJobKind::Process {
            return Err(Error::Protocol("Graph stream read requires an exact Node"));
        }
        let view = output_stream(request.view);
        let plans = manager.shared_plans(id).map_err(|_| UNAVAILABLE)?;
        let (coordinate, stream) =
            select_stream(&plans, kind, node, Some(view)).map_err(Error::Protocol)?;
        let owner = manager.job_output_owner(id).map_err(|_| UNAVAILABLE)?;
        let (raw, range) = manager
            .stage_output_page_for_owner(
                id,
                coordinate,
                stream,
                owner,
                OutputPosition::Absolute(request.offset.get()),
                limit,
            )
            .map_err(|error| {
                // InvalidOutput also covers a missing owner. Disclose a bad
                // offset only if this owner still holds the selected stream.
                if error == aw_tools::filesystem::job_manager::Error::InvalidOutput
                    && manager
                        .output_owner_state(id, coordinate, stream, owner)
                        .is_ok_and(|state| !state.released)
                {
                    Error::Protocol("finite stream offset is outside the retained range")
                } else {
                    UNAVAILABLE
                }
            })?;
        let bytes = crate::job_payloads::binary_stream_page(
            request.target.clone(),
            stream,
            request.limit,
            raw,
        )
        .map_err(Error::Protocol)?;
        let page = match encoding {
            StreamEncoding::Text => StreamReadPage::Text(
                bytes
                    .into_text()
                    .map_err(|_| Error::Protocol("finite text range requires complete UTF-8"))?,
            ),
            StreamEncoding::Base64 => StreamReadPage::Binary(bytes),
        };
        page.validate_for(request, encoding)
            .map_err(|_| Error::Protocol("invalid original finite stream page"))?;
        Ok((page, range))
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
        let mut delivered = None;
        let content = if kind == FiniteJobKind::Graph && node.is_none() {
            let OutputPosition::Absolute(offset) = position else {
                return Err(Error::Denied(
                    "Graph aggregate result needs an absolute offset",
                ));
            };
            if view.is_some_and(|view| view != OutputStream::Result) {
                return Err(Error::Denied(
                    "Graph root exposes only the result view; use n:<coordinate> for streams",
                ));
            }
            if wait_ms != 0 {
                let _ = conditional_snapshot(host, &id, None, None, wait_ms, ctx).await?;
            }
            read.check()?;
            graph_result_page(host.manager(), &id, offset, limit, encoding, budget)?
        } else {
            let (coordinate, stream) = stream_for(host.manager(), &id, kind, node, view)?;
            if let OutputPosition::Absolute(offset) = position {
                wait_for_output(host, &id, coordinate, stream, offset, wait_ms, ctx).await?;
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
            let (rendered, credited) = page.render(encoding, budget).map_err(Error::Limit)?;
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

pub(crate) fn output_stream(stream: aw_control::Stream) -> OutputStream {
    match stream {
        aw_control::Stream::Stdout => OutputStream::Stdout,
        aw_control::Stream::Stderr => OutputStream::Stderr,
        aw_control::Stream::Result => OutputStream::Result,
    }
}

pub(crate) fn stream_for(
    manager: &aw_tools::filesystem::job_manager::JobManager,
    id: &str,
    kind: FiniteJobKind,
    node: Option<usize>,
    view: Option<OutputStream>,
) -> Result<(usize, OutputStream)> {
    let plans = manager
        .shared_plans(id)
        .map_err(|_| Error::Denied("Job plan is unavailable"))?;
    select_stream(&plans, kind, node, view).map_err(Error::Denied)
}

fn select_stream(
    plans: &[aw_tools::filesystem::job_manager::NodePlan],
    kind: FiniteJobKind,
    node: Option<usize>,
    view: Option<OutputStream>,
) -> std::result::Result<(usize, OutputStream), &'static str> {
    let coordinate = node.unwrap_or(1);
    let plan = plans
        .get(coordinate.saturating_sub(1))
        .ok_or("Job node is out of range")?;
    let stream = match view {
        Some(OutputStream::Stdout | OutputStream::Stderr) if !plan.tool().is_shell() => {
            return Err("native Job nodes expose only the result view");
        }
        Some(stream) => stream,
        None if node.is_none() && kind == FiniteJobKind::Process => OutputStream::Stdout,
        None => OutputStream::Result,
    };
    Ok((coordinate, stream))
}

fn graph_result_page(
    manager: &aw_tools::filesystem::job_manager::JobManager,
    id: &str,
    offset: u64,
    limit: usize,
    encoding: JobReadEncoding,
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
        offset,
        bytes: bytes[start..end].to_vec(),
        next_offset: (end < bytes.len()).then_some(end as u64),
        writer_finished: true,
        truncated: false,
        total_bytes: bytes.len() as u64,
        retained_bytes: bytes.len() as u64,
    };
    Ok(page.render(encoding, budget).map_err(Error::Limit)?.0)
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
    ctx: &ToolContext,
) -> Result<Snapshot> {
    let manager = host.manager();
    ctx.check_cancellation()?;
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
        ctx.check_cancellation()?;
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
            biased;
            _ = ctx.cancelled() => return Err(Error::Cancelled),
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
    ctx: &ToolContext,
) -> Result<()> {
    ctx.check_cancellation()?;
    if wait_ms == 0 {
        return Ok(());
    }
    let manager = host.manager();
    let mut changes = manager
        .subscribe_changes(id)
        .map_err(|_| Error::Denied("Job is not exposed or missing"))?;
    let deadline = tokio::time::Instant::now() + Duration::from_millis(wait_ms);
    loop {
        ctx.check_cancellation()?;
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
            biased;
            _ = ctx.cancelled() => return Err(Error::Cancelled),
            changed = changes.changed() => {
                if changed.is_err() {
                    return Err(Error::Protocol("Job output notification source closed"));
                }
            }
            _ = tokio::time::sleep_until(deadline) => return Ok(()),
        }
    }
}
