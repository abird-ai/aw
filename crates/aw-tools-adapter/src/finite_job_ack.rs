//! Typed finite Through-ACK and Finish through the original Job owner.

use crate::{
    finite_job_read::stream_for, job_host::JobHost, job_runtime::JobRuntime, Error, Result,
};
use aw_agent_core::{ToolContext, ToolEffect, ToolOutput};
use aw_tools::filesystem::job_manager::{Error as JobError, FiniteJobKind};
use serde_json::json;
use std::sync::Arc;

pub use aw_tools::filesystem::job_manager::OutputStream;

/// Acknowledge only the contiguous prefix already delivered to this owner.
/// This operation never performs Finish or acknowledges an aggregate Graph result.
#[derive(Clone, Copy, Debug)]
pub struct FiniteJobAckThrough<'a> {
    pub reference: &'a str,
    pub view: Option<OutputStream>,
    pub through: u64,
}
impl<'a> FiniteJobAckThrough<'a> {
    pub fn new(reference: &'a str, through: u64) -> Self {
        Self {
            reference,
            view: None,
            through,
        }
    }
}

/// Explicitly release unread retained output for this Job's original owner.
/// An omitted view covers all streams of the selected node, or this Job's
/// nodes when the reference is a root. Independent child Jobs are excluded.
#[derive(Clone, Copy, Debug)]
pub struct FiniteJobFinish<'a> {
    pub reference: &'a str,
    pub view: Option<OutputStream>,
}
impl<'a> FiniteJobFinish<'a> {
    pub fn new(reference: &'a str) -> Self {
        Self {
            reference,
            view: None,
        }
    }
}

impl JobRuntime {
    /// Commit under an admitted Control ToolContext or explicit trusted host
    /// Control operation. The original jobs_ack peer grant remains independent.
    /// Errors after ACK commitment report that fact; never retry automatically.
    pub fn ack_finite_through(
        &self,
        ctx: &ToolContext,
        request: FiniteJobAckThrough<'_>,
    ) -> Result<ToolOutput> {
        if ctx.effect != ToolEffect::Control {
            return Err(Error::Denied(
                "Job ACK requires an admitted Control operation",
            ));
        }
        let host = self.host_for(ctx)?;
        self.ack_finite_through_with_host(ctx, &host, request)
    }

    pub(crate) fn ack_finite_through_with_host(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        request: FiniteJobAckThrough<'_>,
    ) -> Result<ToolOutput> {
        let FiniteJobAckThrough {
            reference,
            view,
            through,
        } = request;
        if reference.is_empty() || reference.len() > 2048 || reference.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid execution ref"));
        }
        let budget = ctx.result_budget(self.result_limit())?;
        let (id, node) = host.resolve_job_ref(reference)?;
        let reference = host.job_ref(&id, node)?;
        let kind = host
            .manager()
            .finite_kind(&id)
            .map_err(|_| Error::Denied("Job kind is unavailable"))?;
        if kind == FiniteJobKind::Graph && node.is_none() {
            return Err(Error::Denied(
                "Graph root result is synthesized; ACK exact node output offsets",
            ));
        }
        let view = match view {
            None => None,
            Some(OutputStream::Result) => Some("result"),
            Some(OutputStream::Stdout) => Some("stdout"),
            Some(OutputStream::Stderr) => Some("stderr"),
        };
        let (coordinate, stream) = stream_for(host.manager(), &id, kind, node, view)?;
        let owner = host
            .manager()
            .job_output_owner(&id)
            .map_err(|_| Error::Denied("Job output owner is unavailable"))?;
        let ack = self.with_finite_ack_commit(ctx, host, &id, || {
            host.manager()
                .acknowledge_delivered_output(&id, coordinate, stream, owner, through)
                .map_err(|error| match error {
                    JobError::OutputAckCommitted(_) => Error::Transport(
                        "Job ACK committed; output cleanup failed; inspect before retry",
                    ),
                    JobError::ReplayUnknown => Error::Conflict(
                        "Job effect is unknown; reconcile before acknowledging output",
                    ),
                    JobError::Busy => Error::Conflict("Job transition is in progress"),
                    _ => Error::Denied(
                        "Job ACK exceeds the contiguous delivered prefix for this owner",
                    ),
                })
        })?;
        // Commitment is factual even if projection cannot fit the caller's
        // current result budget or the host loses access to its provenance.
        (|| {
            let mut content = aw_tools::receipt::render_plain(
                aw_tools::receipt::Receipt::Ack {
                    reference: &reference,
                    mode: aw_tools::receipt::AckMode::Through(through),
                    changed: ack.changed,
                    released: ack.released,
                },
                budget,
            )
            .map_err(|_| Error::Protocol("cannot render typed Job ACK receipt"))?;
            append_finite_provenance(host, &id, budget, &mut content)?;
            let output = ToolOutput::text(content);
            output.validate_with_limit(budget)?;
            Ok(output)
        })()
        .map_err(|_: Error| {
            Error::Transport("Job ACK committed; receipt unavailable; inspect before retry")
        })
    }

    /// Finish known-terminal output under the original admitted Control context.
    /// Unlike Through-ACK, this explicitly discards unread output and needs no
    /// delivery proof. The independent jobs_ack grant and every owner lease are
    /// still required. Committed or uncertain errors must be inspected.
    pub fn finish_finite(
        &self,
        ctx: &ToolContext,
        request: FiniteJobFinish<'_>,
    ) -> Result<ToolOutput> {
        if ctx.effect != ToolEffect::Control {
            return Err(Error::Denied(
                "Job Finish requires an admitted Control operation",
            ));
        }
        let host = self.host_for(ctx)?;
        self.finish_finite_with_host(ctx, &host, request)
    }

    pub(crate) fn finish_finite_with_host(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        request: FiniteJobFinish<'_>,
    ) -> Result<ToolOutput> {
        let FiniteJobFinish { reference, view } = request;
        if reference.is_empty() || reference.len() > 2048 || reference.chars().any(char::is_control)
        {
            return Err(Error::Denied("invalid execution ref"));
        }
        let budget = ctx.result_budget(self.result_limit())?;
        let (id, node) = host.resolve_job_ref(reference)?;
        let reference = host.job_ref(&id, node)?;
        let kind = host
            .manager()
            .finite_kind(&id)
            .map_err(|_| Error::Denied("Job kind is unavailable"))?;
        if kind == FiniteJobKind::Graph && node.is_none() && view.is_some() {
            return Err(Error::Denied(
                "Graph root has no ACKable aggregate stream; omit view to finish owned node outputs",
            ));
        }
        let owner = host
            .manager()
            .job_output_owner(&id)
            .map_err(|_| Error::Denied("Job output owner is unavailable"))?;
        let ack = self.with_finite_ack_commit(ctx, host, &id, || {
            host.manager()
                .finish_output_for_owner(&id, node, view, owner)
                .map_err(|error| match error {
                    JobError::OutputAckCommitted(_) => Error::Transport(
                        "Job Finish committed; output cleanup failed; inspect before retry",
                    ),
                    JobError::ReplayUnknown => {
                        Error::Conflict("Job effect is unknown; reconcile before finishing output")
                    }
                    JobError::Busy => Error::Conflict(
                        "Job output is not yet terminal or a transition is in progress",
                    ),
                    _ => Error::Denied("Job output cannot be finished under the current owner"),
                })
        })?;
        // All logical ACKs precede cleanup and projection in the original owner.
        (|| {
            let mut content = aw_tools::receipt::render_plain(
                aw_tools::receipt::Receipt::Ack {
                    reference: &reference,
                    mode: aw_tools::receipt::AckMode::Finish,
                    changed: ack.changed,
                    released: ack.released,
                },
                budget,
            )
            .map_err(|_| Error::Protocol("cannot render typed Job Finish receipt"))?;
            append_finite_provenance(host, &id, budget, &mut content)?;
            let output = ToolOutput::text(content);
            output.validate_with_limit(budget)?;
            Ok(output)
        })()
        .map_err(|_: Error| {
            Error::Transport("Job Finish committed; receipt unavailable; inspect before retry")
        })
    }
}

pub(crate) fn append_provenance_value(
    provenance: &crate::job_host::FiniteJobProvenance,
    budget: usize,
    content: &mut String,
) -> Result<()> {
    let encoded = serde_json::to_string(&json!({
        "job":provenance.canonical_job_ref,
        "agent":provenance.original_agent_ref,
        "turn":provenance.original_turn,
        "actor":provenance.initiating_actor,
    }))
    .map_err(|_| Error::Protocol("cannot encode finite Job provenance"))?;
    let suffix = format!(" provenance={encoded}");
    if content.len().saturating_add(suffix.len()) > budget {
        return Err(Error::Limit(
            "finite Job receipt cannot fit canonical provenance",
        ));
    }
    content.push_str(&suffix);
    Ok(())
}

pub(crate) fn append_finite_provenance(
    host: &crate::job_host::JobHost,
    id: &str,
    budget: usize,
    content: &mut String,
) -> Result<()> {
    let provenance = host.finite_job_provenance(id)?;
    append_provenance_value(&provenance, budget, content)
}
