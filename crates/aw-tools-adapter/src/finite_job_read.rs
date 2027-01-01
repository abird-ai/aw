//! Typed finite Job reads through the original runtime and output owner.

use crate::{
    job_host::JobHost,
    job_runtime::{JobReadGrant, JobRuntime},
    Error, Result,
};
use aw_agent_core::{ToolContext, ToolOutput};
use aw_control::{ReadStreamRequest, StreamEncoding, StreamPage, StreamReadPage};
use aw_tools::{
    budget::SerializedResultBytes,
    filesystem::job_manager::{OutputPage, Snapshot, StagedOutputRange},
};
use std::{sync::Arc, time::Duration};

pub use aw_tools::filesystem::job_manager::{
    FiniteJobRead, JobReadEncoding, OutputPosition, OutputStream,
};
use aw_tools::filesystem::job_manager::{GraphResult, ReadTarget, ShellNodeDefault};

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
            .map_err(|_| Error::Limit("finite stream page exceeds host limit"))?;
        let manager = host.manager();
        let view = output_stream(request.view);
        let target =
            match manager.resolve_read_parts(id, node, Some(view), ShellNodeDefault::Result) {
                Ok(ReadTarget::Stream(target)) => target,
                Ok(ReadTarget::Graph(_)) => {
                    return Err(Error::Protocol("Graph stream read requires an exact Node"))
                }
                Err(aw_tools::filesystem::job_manager::Error::InvalidOutput) => {
                    return Err(Error::Protocol("invalid finite Job stream"))
                }
                Err(_) => return Err(UNAVAILABLE),
            };
        let (coordinate, stream) = (target.coordinate(), target.stream());
        let owner = manager.job_output_owner(id).map_err(|_| UNAVAILABLE)?;
        let (raw, range) = target
            .stage_range(owner, OutputPosition::Absolute(request.offset.get()), limit)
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
        let grant = self.read_grant(ctx, &host)?;
        self.read_finite_with_host(ctx, &host, grant, request).await
    }

    // Preserve both the host and the grant captured before Agent-history routing.
    pub(crate) async fn read_finite_with_host(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        grant: JobReadGrant<'_>,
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
        crate::jobs_tools::job_reference(reference)?;
        let profile = self.job_profile();
        let limit = profile
            .resolve_read_page(limit)
            .map_err(|_| Error::Denied("invalid jobs_read raw page size"))?;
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
        let read = grant.into_finite(&id)?;
        let manager = host.manager();
        let target = manager
            .resolve_read_parts(&id, node, view, ShellNodeDefault::Result)
            .map_err(|_| Error::Denied("Job output view is unavailable"))?;
        match target {
            ReadTarget::Graph(graph) => {
                let OutputPosition::Absolute(offset) = position else {
                    return Err(Error::Denied(
                        "Graph aggregate result needs an absolute offset",
                    ));
                };
                wait_for_read(ctx, wait_ms, crate::wait::Wait::GraphResult, graph.wait()).await?;
                read.check()?;
                let content =
                    graph_result_page(manager, &graph, offset, limit.get(), encoding, budget)?;
                let output = ToolOutput::text(content);
                output.validate_with_limit(budget.get())?;
                read.check()?;
                Ok(output)
            }
            ReadTarget::Stream(stream) => {
                if let OutputPosition::Absolute(offset) = position {
                    wait_for_read(
                        ctx,
                        wait_ms,
                        crate::wait::Wait::Output,
                        stream.wait_for(offset),
                    )
                    .await?;
                }
                read.check()?;
                let owner = manager
                    .job_output_owner(&id)
                    .map_err(|_| Error::Denied("Job output owner is unavailable"))?;
                let delivery = stream
                    .stage(owner, position, limit)
                    .map_err(|_| Error::Denied("Job output view is unavailable"))?
                    .render(encoding, budget)
                    .map_err(Error::Limit)?;
                read.check()?;
                delivery.commit().map(ToolOutput::text).map_err(|_| {
                    Error::Denied("Job output owner cannot record this delivered prefix")
                })
            }
        }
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
    node: Option<usize>,
    view: Option<OutputStream>,
) -> Result<(usize, OutputStream)> {
    let ReadTarget::Stream(target) = manager
        .resolve_read_parts(id, node, view, ShellNodeDefault::Result)
        .map_err(|_| Error::Denied("Job output view is unavailable"))?
    else {
        return Err(Error::Denied(
            "Graph root result is synthesized; ACK exact node output offsets",
        ));
    };
    Ok((target.coordinate(), target.stream()))
}

fn graph_result_page(
    manager: &aw_tools::filesystem::job_manager::JobManager,
    graph: &GraphResult<'_>,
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
    let rendered = graph
        .render(render_limit)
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
        source: aw_tools::filesystem::job_manager::OutputSource::Materialized,
        observed_bytes: bytes.len() as u64,
        retained_bytes: bytes.len() as u64,
    };
    Ok(page.render(encoding, budget).map_err(Error::Limit)?.0)
}

/// The watch is only an invalidation hint. Register before comparing and
/// reread the original owner on timeout or loss of the notification source.
pub(crate) async fn conditional_snapshot(
    host: &JobHost,
    id: &str,
    node: Option<usize>,
    observed: Option<u64>,
    wait_ms: u64,
    ctx: &ToolContext,
) -> Result<Snapshot> {
    const UNAVAILABLE: Error = Error::Denied("Job is not exposed or missing");
    let manager = host.manager();
    ctx.check_cancellation()?;
    if wait_ms == 0 {
        return manager.get(id).map_err(|_| UNAVAILABLE);
    }
    let deadline = tokio::time::sleep(Duration::from_millis(wait_ms));
    tokio::pin!(deadline);
    let mut changes = manager.subscribe_changes(id).map_err(|_| UNAVAILABLE)?;
    loop {
        ctx.check_cancellation()?;
        let ready = manager
            .poll_snapshot(id, node, observed)
            .map_err(|error| match error {
                aw_tools::filesystem::job_manager::Error::InvalidPlans => {
                    Error::Denied("Job node is unavailable")
                }
                _ => UNAVAILABLE,
            })?;
        if let Some(snapshot) = ready {
            return Ok(snapshot);
        }
        tokio::select! {
            biased;
            _ = ctx.cancelled() => return Err(Error::Cancelled),
            _ = &mut deadline => break,
            changed = changes.changed() => {
                if changed.is_err() {
                    break;
                }
            }
        }
    }
    manager.get(id).map_err(|_| UNAVAILABLE)
}

async fn wait_for_read(
    ctx: &ToolContext,
    wait_ms: u64,
    kind: crate::wait::Wait,
    wait: impl std::future::Future<
        Output = std::result::Result<(), aw_tools::filesystem::job_manager::Error>,
    >,
) -> Result<()> {
    ctx.check_cancellation()?;
    if wait_ms == 0 {
        return Ok(());
    }
    kind.during(ctx, async {
        use aw_tools::filesystem::job_manager::Error as JobError;
        tokio::select! {
            biased;
            _ = ctx.cancelled() => Err(Error::Cancelled),
            result = wait => result.map_err(|e| match e {
                JobError::ReplayUnknown => Error::Conflict(
                    "Job journal outcome unknown; reconcile before waiting for output",
                ),
                _ => Error::Denied("Job output view is unavailable"),
            }),
            _ = tokio::time::sleep(Duration::from_millis(wait_ms)) => Ok(()),
        }
    })
    .await
}
