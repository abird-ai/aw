//! Render the draft on the original caller host. Only the final Store proof
//! followed by local host fences can release bytes, EOF or a no-fit error.
use super::{
    check_scan, on_store_worker, private_proof, routed::ListObserver, JobHost, JobRuntime,
    JobsList, ListAnchor, ListOutput, ListRow, OwnerAnchor,
};
use crate::{agent_jobs::TurnListDraft, Error, Result};
use aw_agent_core::{ToolContext, ToolOutput};
use aw_tools::jobs_list::TurnPageDecision;
use std::sync::Arc;

const UNAVAILABLE: Error = Error::Denied("Turn timeline page unavailable");
fn private(e: Error) -> Error {
    private_proof(e, UNAVAILABLE)
}

fn measure(
    ctx: &ToolContext,
    draft: &dyn TurnListDraft,
    more: bool,
    limit: usize,
    budget: usize,
) -> Result<(ListOutput, TurnPageDecision)> {
    let mut output = ListOutput::new(budget);
    let len = draft.row_count();
    if len > limit || (more && len != limit) {
        return Err(UNAVAILABLE);
    }
    for i in 0..len {
        check_scan(ctx)?;
        let (row, after) = draft.row(i)?;
        if !output.consume(ListRow::Status(row), after) {
            let returned = output.continuation.as_ref().map_or(0, |(n, _)| *n);
            return Ok((
                output,
                TurnPageDecision::RowLimit {
                    returned,
                    examined: i + 1,
                },
            ));
        }
    }
    let returned = output.continuation.as_ref().map_or(0, |(n, _)| *n);
    let decision = if more && returned < len {
        TurnPageDecision::MarkerLimit { returned }
    } else {
        TurnPageDecision::Full
    };
    Ok((output, decision))
}

impl JobRuntime {
    /// List an Agent's Turn timeline without reading answers or activating the target.
    pub async fn list_agent_turns(
        &self,
        ctx: &ToolContext,
        reference: &str,
        page: JobsList<'_>,
    ) -> Result<ToolOutput> {
        let ListAnchor::Turns(anchor) = ListAnchor::turns(reference)? else {
            return Err(UNAVAILABLE);
        };
        let host = self.host_for(ctx)?;
        self.list_agent_turns_with_host(ctx, &host, anchor, page)
            .await
    }

    pub(crate) async fn list_agent_turns_with_host(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        anchor: OwnerAnchor,
        page: JobsList<'_>,
    ) -> Result<ToolOutput> {
        if ctx.scope.is_none() {
            return Err(UNAVAILABLE);
        }
        let listing = self
            .owner_listing(ctx, host, anchor, page)
            .map_err(private)?;
        let binding = listing.read.binding().clone();
        let epoch = listing.router_epoch;
        let caller_grant = host
            .routed_list_fingerprint(crate::job_host::binding_hash(&ctx.actor, &binding), epoch);
        let target = listing.foreign;
        let mut query = listing.plan.query;
        let budget = listing.plan.budget;
        let (observer, route, draft, output, decision, more) = listing
            .read
            .observe(on_store_worker(&listing.router, ctx, move |router, ctx| {
                let observer = ListObserver::capture(
                    ctx,
                    &binding,
                    caller_grant,
                    b"aw-turn-timeline-observer-v1\0",
                )?;
                query.authority_fingerprint = observer.grant;
                let route = target
                    .map(|target| {
                        let h = router.foreign_list_host(ctx, &target)?;
                        if h.binding().canonical_ref() != target {
                            return Err(UNAVAILABLE);
                        }
                        h.check()?;
                        Ok(h)
                    })
                    .transpose()?;
                let limit = query.limit;
                let draft =
                    router.prepare_turn_list(ctx, route.as_ref(), query, observer.writer())?;
                let more = draft.has_more();
                let (output, decision) = measure(ctx, draft.as_ref(), more, limit, budget)?;
                Ok((observer, route, draft, output, decision, more))
            }))
            .await
            .map_err(private)?;
        if !self.list_router_slot().matches(epoch, &listing.router)? {
            return Err(UNAVAILABLE);
        }
        let captured = route.clone();
        listing
            .read
            .wait(on_store_worker(&listing.router, ctx, move |router, ctx| {
                if let Some(h) = captured.as_ref() {
                    router.check_foreign_list_host(ctx, h)?;
                }
                draft.finish(ctx, decision)
            }))
            .await
            .map_err(private)?;
        if let Some(h) = route {
            h.check().map_err(private)?;
        }
        observer.check_current().map_err(private)?;
        if !self.list_router_slot().matches(epoch, &listing.router)? {
            return Err(UNAVAILABLE);
        }
        listing.read.check_current().map_err(private)?;
        output.finish(more)
    }
}
