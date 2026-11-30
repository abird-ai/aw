//! Agent work trees. The Store proves every path at one cut; only a finite
//! publication's original host can supply its status and immutable Graph width.
use super::{
    canonical_agent, check_scan, finite_children::TreeJob, on_store_worker, routed::ListObserver,
    turn_number, AgentJobRouter, AgentListHost, ChildPagePlan, FiniteJobProvenance, JobHost,
    JobRuntime, JobsList, ListAnchor, ListOutput, ListRow, OwnerAnchor,
};
use crate::{
    exposure::{AgentTreeCursors, TurnTreeFrontier},
    Error, Result,
};
use aw_agent_core::{ToolContext, ToolOutput};
use aw_tools::{
    execution_ref::JobRef,
    filesystem::job_manager::Snapshot,
    jobs_list::{AgentTreePage, MAX_AGENT_TREE_DEPTH},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
};

const UNAVAILABLE: Error = Error::Denied("Agent tree anchor unavailable");

fn unproven(e: Error) -> Error {
    super::private_tree_proof(e, UNAVAILABLE)
}

fn private(e: Error) -> Error {
    if matches!(e, Error::Denied(_)) {
        UNAVAILABLE
    } else {
        e
    }
}

// Check even unrendered rows. Store point proofs authorize *edges*, not
// arbitrary output strings returned alongside a valid path.
fn paths(
    plan: &ChildPagePlan,
    page: &AgentTreePage,
    frontier: Option<&TurnTreeFrontier>,
) -> Result<Vec<Vec<String>>> {
    let mut paths = Vec::new();
    let mut refs = HashSet::new();
    let mut seals = HashSet::new();
    if page.items.len() > plan.query.limit
        || page.lookahead.is_some() && page.items.len() != plan.query.limit
        || page.replayed
            && (frontier.is_none_or(|f| f.node.is_none())
                || page.items.first().is_none_or(|i| i.status.is_some()))
    {
        return Err(UNAVAILABLE);
    }
    for (i, item) in page.items.iter().chain(&page.lookahead).enumerate() {
        let mut seen = HashSet::from([plan.target.as_str()]);
        if item.path.len() > MAX_AGENT_TREE_DEPTH
            || item
                .path
                .iter()
                .any(|r| !canonical_agent(r) || !seen.insert(r))
            || !refs.insert(&item.reference)
            || item.after_cursor.is_empty()
            || item.after_cursor.len() > 160
            || !item.after_cursor.bytes().all(|b| b.is_ascii_graphic())
            || !seals.insert(&item.after_cursor)
            || !(page.replayed && i == 0) && frontier.is_some_and(|f| f.inner == item.after_cursor)
        {
            return Err(UNAVAILABLE);
        }
        let owner = item.path.last().unwrap_or(&plan.target);
        let valid = match &item.status {
            Some(s) => {
                !item.path.is_empty()
                    && s.revision != 0
                    && s.canonical_ref == *owner
                    && item.reference == *owner
            }
            None => item
                .reference
                .strip_prefix(owner.as_str())
                .and_then(|s| s.strip_prefix("/t:"))
                .and_then(|s| s.split_once('/'))
                .is_some_and(|(t, j)| {
                    turn_number(t).is_some() && JobRef::parse(j).is_ok_and(|r| r.node().is_none())
                }),
        };
        if !valid {
            return Err(UNAVAILABLE);
        }
        paths.push(item.path.clone());
    }
    Ok(paths)
}

#[derive(Clone)]
struct TreeHost {
    host: Arc<JobHost>,
    route: Option<AgentListHost>,
}

impl TreeHost {
    fn foreign(router: &dyn AgentJobRouter, ctx: &ToolContext, owner: &str) -> Result<Self> {
        let route = router.foreign_list_host(ctx, owner).map_err(unproven)?;
        if route.binding().canonical_ref() != owner {
            return Err(UNAVAILABLE);
        }
        let host = route.host().map_err(unproven)?;
        Ok(Self {
            host,
            route: Some(route),
        })
    }

    fn retained(&self, reference: &str) -> Result<Option<(Snapshot, FiniteJobProvenance)>> {
        let Some(snapshot) = self.host.list_published_job_snapshot(reference)? else {
            return Ok(None);
        };
        Ok(self
            .host
            .list_job_provenance(&snapshot.id)?
            .map(|p| (snapshot, p)))
    }

    fn proof(
        &self,
        router: &dyn AgentJobRouter,
        ctx: &ToolContext,
        observer: &ListObserver,
        p: &FiniteJobProvenance,
    ) -> Result<[u8; 32]> {
        match &self.route {
            Some(r) => {
                router.foreign_finite_children_scope(ctx, r, p, observer.grant, observer.writer())
            }
            None => router.finite_list_scope(ctx, p, observer.grant, observer.writer()),
        }
        .map_err(unproven)
    }

    // A new registration of the same runtime cannot resume inside this Graph.
    fn witness(&self, reference: &str) -> String {
        match &self.route {
            None => reference.to_owned(),
            Some(route) => format!("{}:{reference}", URL_SAFE_NO_PAD.encode(route.id())),
        }
    }
}

struct Publication {
    owner: TreeHost,
    provenance: FiniteJobProvenance,
    proof: [u8; 32],
}

struct Window {
    observer: ListObserver,
    epoch: u64,
    root: TreeHost,
    hosts: BTreeMap<String, TreeHost>,
    facts: Vec<Publication>,
}

impl Window {
    fn project(
        &mut self,
        ctx: &ToolContext,
        router: &dyn AgentJobRouter,
        plan: &ChildPagePlan,
        page: &AgentTreePage,
        cursors: &AgentTreeCursors,
        frontier: Option<&TurnTreeFrontier>,
    ) -> Result<ToolOutput> {
        let mut out = ListOutput::new(plan.budget);
        for (i, item) in page.items.iter().chain(&page.lookahead).enumerate() {
            check_scan(ctx)?;
            let extra = i == page.items.len();
            if let Some(s) = &item.status {
                if extra || out.rows.len() == plan.query.limit {
                    return out.finish(true);
                }
                if !out.consume(
                    super::agent_status(s),
                    &cursors.encode(&item.after_cursor, None, &item.reference)?,
                ) {
                    return out.finish(true);
                }
                continue;
            }
            let name = item.path.last().unwrap_or(&plan.target);
            let owner = match self.hosts.get(name) {
                Some(h) => h.clone(),
                None => {
                    let h = TreeHost::foreign(router, ctx, name)?;
                    self.hosts.insert(name.clone(), h.clone());
                    h
                }
            };
            let reference = &item.reference;
            let witness = owner.witness(reference);
            if !page.replayed
                && frontier
                    .is_some_and(|f| f.node.is_some() && cursors.check_root(f, &witness).is_ok())
            {
                // A pruned subtree cannot return the queued Graph as new work,
                // even if its Store position was sealed again with another IV.
                return Err(UNAVAILABLE);
            }
            let after = if i == 0 && page.replayed {
                let f = frontier.ok_or(UNAVAILABLE)?;
                cursors.check_root(f, &witness)?;
                f.node
            } else {
                None
            };
            let token = |node| cursors.encode(&item.after_cursor, node, &witness);
            let published = match &owner.route {
                Some(route) => route.is_published(reference),
                None => owner.host.is_list_publication(
                    ctx.execution_owner.as_ref().ok_or(UNAVAILABLE)?,
                    self.epoch,
                    reference,
                ),
            }
            .map_err(unproven)?;
            if !published {
                return Err(Error::Conflict(
                    "finite Job publication pending; retry page",
                ));
            }
            if let Some((snapshot, p)) = owner.retained(reference)? {
                if p.original_agent_ref != *name || p.canonical_job_ref != *reference {
                    return Err(UNAVAILABLE);
                }
                let proof = owner.proof(router, ctx, &self.observer, &p)?;
                self.facts.push(Publication {
                    owner: owner.clone(),
                    provenance: p,
                    proof,
                });
                if extra {
                    return out.finish(true);
                }
                let job = TreeJob {
                    host: &owner.host,
                    provenance: &self.facts.last().expect("live publication").provenance,
                    snapshot: &snapshot,
                    foreign: owner.route.is_some(),
                };
                if !job.project(ctx, &mut out, plan.query.limit, after, token)? {
                    return out.finish(true);
                }
            } else if extra {
                // Retired lookahead still has an original publication to advance over.
                return out.finish(true);
            } else {
                out.consume(ListRow::Retired, &token(None)?);
            }
        }
        out.finish(false)
    }

    fn check_registrations_and_facts(
        &self,
        ctx: &ToolContext,
        router: &dyn AgentJobRouter,
        hosts: &[AgentListHost],
    ) -> Result<()> {
        for h in hosts {
            check_scan(ctx)?;
            router.check_foreign_list_host(ctx, h).map_err(unproven)?;
        }
        for fact in &self.facts {
            check_scan(ctx)?;
            if fact
                .owner
                .proof(router, ctx, &self.observer, &fact.provenance)?
                != fact.proof
            {
                return Err(UNAVAILABLE);
            }
        }
        Ok(())
    }

    // Callback-free after the final Store transaction.
    fn check_live(&self, ctx: &ToolContext) -> Result<()> {
        for fact in &self.facts {
            check_scan(ctx)?;
            let host = &fact.owner.host;
            let snapshot = host
                .list_job_snapshot(&fact.provenance.canonical_job_ref)?
                .ok_or(UNAVAILABLE)?;
            if host.list_job_provenance(&snapshot.id)?.as_ref() != Some(&fact.provenance) {
                return Err(UNAVAILABLE);
            }
        }
        for h in self.hosts.values().filter_map(|h| h.route.as_ref()) {
            h.check()?;
        }
        self.observer.check_current()
    }
}

impl JobRuntime {
    /// Traverse visible delegated Agents and finite work at one Store cut.
    /// Trees exclude their root and never enumerate Turns or read payload.
    pub async fn list_agent_tree(
        &self,
        ctx: &ToolContext,
        reference: &str,
        page: JobsList<'_>,
    ) -> Result<ToolOutput> {
        let ListAnchor::AgentTree(anchor) = ListAnchor::tree(reference)? else {
            return Err(Error::Denied("expected an Agent anchor"));
        };
        let host = self.host_for(ctx)?;
        self.list_agent_tree_with_host(ctx, &host, anchor, page)
            .await
    }

    pub(crate) async fn list_agent_tree_with_host(
        &self,
        ctx: &ToolContext,
        caller: &Arc<JobHost>,
        anchor: OwnerAnchor,
        page: JobsList<'_>,
    ) -> Result<ToolOutput> {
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
        let caller = TreeHost {
            host: caller.clone(),
            route: None,
        };
        let foreign = listing.foreign;
        let mut plan = listing.plan;
        let (live, proof, paths, output) = listing
            .read
            .observe(on_store_worker(&listing.router, ctx, move |router, ctx| {
                let observer = ListObserver::capture(
                    ctx,
                    &binding,
                    caller_grant,
                    b"aw-agent-tree-observer-v1\0",
                )?;
                let local = ctx
                    .execution_owner
                    .as_ref()
                    .ok_or(UNAVAILABLE)?
                    .canonical_ref();
                let root = match foreign {
                    Some(target) => TreeHost::foreign(router, ctx, &target)?,
                    None => caller.clone(),
                };
                let cursors = root.host.agent_tree_cursors(&plan.target, &observer.grant);
                let frontier = plan
                    .query
                    .cursor
                    .as_deref()
                    .map(|c| cursors.decode(c))
                    .transpose()?;
                plan.query.cursor = frontier.as_ref().map(|f| f.inner.clone());
                plan.query.authority_fingerprint = observer.grant;
                let result = router
                    .agent_tree_page(
                        ctx,
                        root.route.as_ref(),
                        plan.query.clone(),
                        observer.writer(),
                        frontier.as_ref().is_some_and(|f| f.node.is_some()),
                    )
                    .map_err(unproven)?;
                let paths = paths(&plan, &result, frontier.as_ref())?;
                let mut live = Window {
                    observer,
                    epoch,
                    hosts: BTreeMap::from([
                        (local.to_owned(), caller),
                        (plan.target.clone(), root.clone()),
                    ]),
                    root,
                    facts: Vec::new(),
                };
                let output = live.project(ctx, router, &plan, &result, &cursors, frontier.as_ref());
                Ok((live, result.proof, paths, output))
            }))
            .await
            .map_err(private)?;
        if !self.list_router_slot().matches(epoch, &listing.router)? {
            return Err(UNAVAILABLE);
        }
        let live = listing
            .read
            .wait(on_store_worker(&listing.router, ctx, move |router, ctx| {
                let hosts: Vec<_> = live
                    .hosts
                    .values()
                    .filter_map(|h| h.route.clone())
                    .collect();
                live.check_registrations_and_facts(ctx, router, &hosts)?;
                // The selected foreign root is already fenced by its own registration.
                let descendants: Vec<_> = hosts
                    .into_iter()
                    .filter(|h| live.root.route.as_ref().is_none_or(|r| h.id() != r.id()))
                    .collect();
                if router
                    .agent_tree_scope(
                        ctx,
                        live.root.route.as_ref(),
                        live.observer.grant,
                        live.observer.writer(),
                        &paths,
                        &descendants,
                    )
                    .map_err(unproven)?
                    != proof
                {
                    return Err(UNAVAILABLE);
                }
                Ok(live)
            }))
            .await
            .map_err(private)?;
        live.check_live(ctx).map_err(unproven)?;
        if !self.list_router_slot().matches(epoch, &listing.router)? {
            return Err(UNAVAILABLE);
        }
        listing.read.check_current().map_err(private)?;
        output.map_err(private)
    }
}
