//! Pre-order traversal of one proven Turn. The Store owns the publication cut;
//! the finite host owns immutable Graph membership and per-Node status.
use super::{
    check_scan,
    finite_children::TreeJob,
    on_store_worker,
    routed::{ForeignRead, ListObserver},
    turn_job, validate_child_page, AgentChildrenPage, AgentJobRouter, AgentListHost, ChildPagePlan,
    FiniteJobProvenance, JobHost, JobRuntime, JobsList, ListAnchor, ListOutput, ListRow,
    OwnerAnchor,
};
use crate::{
    exposure::{TurnTreeCursors, TurnTreeFrontier},
    Error, Result,
};
use aw_agent_core::{ToolContext, ToolOutput};
use aw_tools::filesystem::job_manager::Snapshot;
use std::sync::Arc;

const UNAVAILABLE: Error = Error::Denied("Turn tree anchor unavailable");

fn private(e: Error) -> Error {
    match e {
        Error::Denied(_) => UNAVAILABLE,
        other => other,
    }
}

// Without a successful original proof, even a verifier/limit diagnostic
// can distinguish an empty Turn from one containing a Job. Never treat it as EOF.
fn unproven(error: Error) -> Error {
    super::private_tree_proof(error, UNAVAILABLE)
}

struct TurnRead {
    host: Arc<JobHost>,
    route: Option<AgentListHost>,
    observer: ListObserver,
    epoch: u64,
    turn: u64,
}

impl TurnRead {
    fn finite_proof(
        &self,
        router: &dyn AgentJobRouter,
        ctx: &ToolContext,
        p: &FiniteJobProvenance,
    ) -> Result<[u8; 32]> {
        match &self.route {
            Some(route) => router.foreign_finite_children_scope(
                ctx,
                route,
                p,
                self.observer.grant,
                self.observer.writer(),
            ),
            None => router.finite_list_scope(ctx, p, self.observer.grant, self.observer.writer()),
        }
    }

    fn current(&self, router: &dyn AgentJobRouter, ctx: &ToolContext) -> Result<[u8; 32]> {
        router.turn_tree_scope(
            ctx,
            self.route.as_ref(),
            self.turn,
            self.observer.grant,
            self.observer.writer(),
        )
    }
}

struct Publication {
    provenance: FiniteJobProvenance,
    proof: [u8; 32],
}

/// At most one Store page plus one unrendered lookahead. Retirement is a
/// navigable publication, not an empty Graph or a reason to restart the scan.
struct Window<'a> {
    read: &'a TurnRead,
    router: &'a dyn AgentJobRouter,
    ctx: &'a ToolContext,
    facts: &'a mut Vec<Publication>,
}

impl Window<'_> {
    fn lookup(&mut self, reference: &str) -> Result<Option<Snapshot>> {
        check_scan(self.ctx)?;
        let live = self.read;
        let published = match &live.route {
            Some(route) => route.is_published(reference)?,
            None => live.host.is_list_publication(
                self.ctx.execution_owner.as_ref().ok_or(UNAVAILABLE)?,
                live.epoch,
                reference,
            )?,
        };
        if !published {
            return Err(Error::Conflict(
                "finite Job publication pending; retry page",
            ));
        }
        let Some(snapshot) = live.host.list_published_job_snapshot(reference)? else {
            return Ok(None);
        };
        let Some(provenance) = live.host.list_job_provenance(&snapshot.id)? else {
            return Ok(None);
        };
        if provenance.canonical_job_ref != reference || provenance.original_turn != live.turn {
            return Err(UNAVAILABLE);
        }
        let proof = live
            .finite_proof(self.router, self.ctx, &provenance)
            .map_err(unproven)?;
        self.facts.push(Publication { provenance, proof });
        Ok(Some(snapshot))
    }

    fn project(
        &mut self,
        plan: &ChildPagePlan,
        result: &AgentChildrenPage,
        cursors: &TurnTreeCursors,
        frontier: Option<&TurnTreeFrontier>,
    ) -> Result<ToolOutput> {
        let page = &result.page;
        let inside = frontier.and_then(|f| f.node);
        // An inclusive Store replay may reissue its original opaque position.
        let input = if inside.is_none() {
            frontier.map(|f| f.inner.as_str())
        } else {
            None
        };
        validate_child_page(page, &plan.target, true, input, plan.query.limit)?;
        let lookahead = result.lookahead_finite.as_deref();
        if !result.statuses.is_empty()
            || result.lookahead_agent.is_some()
            || page.next_cursor.is_some() != lookahead.is_some()
            || inside.is_some()
                && page.items.iter().skip(1).any(|item| {
                    Some(item.after_cursor.as_str()) == frontier.map(|f| f.inner.as_str())
                })
            || lookahead.is_some_and(|r| {
                !turn_job(&plan.target, r) || page.items.iter().any(|i| i.reference == r)
            })
        {
            return Err(Error::Protocol("invalid Turn tree window"));
        }
        if let Some(f) = frontier.filter(|f| f.node.is_some()) {
            cursors.check_root(f, &page.items.first().ok_or(UNAVAILABLE)?.reference)?;
        }
        let mut out = ListOutput::new(plan.budget);
        for (i, item) in page.items.iter().enumerate() {
            let reference = &item.reference;
            let token = |node| cursors.encode(&item.after_cursor, node, reference);
            let Some(snapshot) = self.lookup(reference)? else {
                // If the cursor was in this Graph, drop its remaining Nodes.
                out.consume(ListRow::Retired, &token(None)?);
                continue;
            };
            let job = TreeJob {
                host: &self.read.host,
                snapshot: &snapshot,
                provenance: &self.facts.last().expect("live publication").provenance,
                foreign: self.read.route.is_some(),
            };
            if !job.project(
                self.ctx,
                &mut out,
                plan.query.limit,
                if i == 0 { inside } else { None },
                token,
            )? {
                return out.finish(true);
            }
        }
        if let Some(reference) = lookahead {
            self.lookup(reference)?;
        }
        out.finish(lookahead.is_some())
    }
}

impl JobRuntime {
    /// List finite Jobs of an exact Turn in publication order, visiting Graph
    /// Nodes before the next Job. A proven inherited Turn has no runtime tree.
    pub async fn list_turn_tree(
        &self,
        ctx: &ToolContext,
        reference: &str,
        page: JobsList<'_>,
    ) -> Result<ToolOutput> {
        let ListAnchor::TurnTree(anchor) = ListAnchor::tree(reference)? else {
            return Err(Error::Denied("expected a Turn anchor"));
        };
        let host = self.host_for(ctx)?;
        self.list_turn_tree_with_host(ctx, &host, anchor, page)
            .await
    }

    pub(crate) async fn list_turn_tree_with_host(
        &self,
        ctx: &ToolContext,
        caller: &Arc<JobHost>,
        anchor: OwnerAnchor,
        page: JobsList<'_>,
    ) -> Result<ToolOutput> {
        let turn = anchor.turn.ok_or(Error::Denied("expected a Turn anchor"))?;
        if ctx.scope.is_none() {
            return Err(UNAVAILABLE);
        }
        let listing = self
            .owner_listing(ctx, caller, anchor, page)
            .map_err(private)?;
        let binding = listing.read.binding().clone();
        let epoch = listing.router_epoch;
        let caller_grant = caller
            .routed_list_fingerprint(crate::job_host::binding_hash(&ctx.actor, &binding), epoch);
        let host = caller.clone();
        let mut plan = listing.plan;
        let foreign = listing.foreign;
        let (live, proof, facts, output) = listing
            .read
            .observe(on_store_worker(&listing.router, ctx, move |router, ctx| {
                let (host, route, observer) = if let Some(target) = foreign {
                    let read = ForeignRead::capture(
                        router,
                        ctx,
                        &target,
                        &binding,
                        caller_grant,
                        b"aw-foreign-turn-tree-v1\0",
                    )
                    .map_err(unproven)?;
                    (read.host, Some(read.route), read.observer)
                } else {
                    (
                        host,
                        None,
                        ListObserver::capture(
                            ctx,
                            &binding,
                            caller_grant,
                            b"aw-local-turn-tree-v1\0",
                        )?,
                    )
                };
                let cursors = host.turn_tree_cursors(&plan.target, &observer.grant);
                let frontier = plan
                    .query
                    .cursor
                    .as_deref()
                    .map(|c| cursors.decode(c))
                    .transpose()?;
                plan.query.cursor = frontier.as_ref().map(|f| f.inner.clone());
                plan.query.authority_fingerprint = observer.grant;
                let inclusive = frontier.as_ref().is_some_and(|f| f.node.is_some());
                let result = router
                    .turn_tree_page(
                        ctx,
                        route.as_ref(),
                        turn,
                        plan.query.clone(),
                        observer.writer(),
                        inclusive,
                    )
                    .map_err(unproven)?;
                let live = Arc::new(TurnRead {
                    host,
                    route,
                    observer,
                    epoch,
                    turn,
                });
                let mut facts = Vec::new();
                let output = Window {
                    read: &live,
                    router,
                    ctx,
                    facts: &mut facts,
                }
                .project(&plan, &result, &cursors, frontier.as_ref());
                Ok((live, result.proof, facts, output))
            }))
            .await
            .map_err(private)?;

        if !self.list_router_slot().matches(epoch, &listing.router)? {
            return Err(UNAVAILABLE);
        }
        let captured = live.clone();
        let (facts, finite) = listing
            .read
            .wait(on_store_worker(&listing.router, ctx, move |router, ctx| {
                // Registration callbacks and informative finite failures precede
                // the original Turn's last disclosure check, never the reverse.
                let finite = (|| {
                    if let Some(route) = &captured.route {
                        router
                            .check_foreign_list_host(ctx, route)
                            .map_err(unproven)?;
                    }
                    for fact in &facts {
                        check_scan(ctx)?;
                        if captured
                            .finite_proof(router, ctx, &fact.provenance)
                            .map_err(unproven)?
                            != fact.proof
                        {
                            return Err(UNAVAILABLE);
                        }
                    }
                    Ok(())
                })();
                if captured.current(router, ctx).map_err(unproven)? != proof {
                    return Err(UNAVAILABLE);
                }
                Ok((facts, finite))
            }))
            .await
            .map_err(private)?;
        for fact in facts {
            check_scan(ctx)?;
            let snapshot = live
                .host
                .list_job_snapshot(&fact.provenance.canonical_job_ref)
                .map_err(private)?
                .ok_or(UNAVAILABLE)?;
            if live
                .host
                .list_job_provenance(&snapshot.id)
                .map_err(private)?
                .as_ref()
                != Some(&fact.provenance)
            {
                return Err(UNAVAILABLE);
            }
        }
        if let Some(route) = &live.route {
            route.check().map_err(private)?;
        }
        live.observer.check_current().map_err(private)?;
        if !self.list_router_slot().matches(epoch, &listing.router)? {
            return Err(UNAVAILABLE);
        }
        listing.read.check_current().map_err(private)?;
        finite.map_err(private)?;
        output.map_err(private)
    }
}
