//! Project only examined roots, including the one that justifies stopping.
use super::*;
use crate::agent_jobs::MixedRootDraft;
use std::collections::BTreeMap;

const UNAVAILABLE: Error = Error::Denied("mixed Job page unavailable");

struct Projection {
    draft: Box<dyn MixedRootDraft>,
    hosts: Vec<AgentListHost>,
    examined: usize,
    live: Vec<(Arc<JobHost>, String)>,
    output: Result<ToolOutput>,
}

impl Projection {
    fn measure(
        router: &dyn AgentJobRouter,
        ctx: &ToolContext,
        local: &Arc<JobHost>,
        draft: Box<dyn MixedRootDraft>,
        limit: usize,
        budget: usize,
    ) -> Result<Self> {
        let caller = ctx.execution_owner.as_ref().ok_or(UNAVAILABLE)?;
        local.bind_execution_owner(ctx)?;
        let mut hosts = BTreeMap::from([(
            caller.canonical_ref(),
            routed::FiniteListHost {
                host: local.clone(),
                route: None,
            },
        )]);
        let mut live = Vec::new();
        let mut examined = 0;
        let output = (|| {
            let mut out = ListOutput::new(budget);
            while let Some(item) = draft.row(examined) {
                check_scan(ctx)?;
                let i = examined;
                if i > limit || item.after_cursor.is_none() != (i == limit) {
                    return Err(UNAVAILABLE);
                }
                examined += 1;
                let reference = item.reference;
                let row = if let Some(actor) = item.producer {
                    let (parent, _) = reference.rsplit_once("/t:").ok_or(UNAVAILABLE)?;
                    let foreign = parent != caller.canonical_ref();
                    let owner = match hosts.entry(parent) {
                        std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                        std::collections::btree_map::Entry::Vacant(e) => {
                            e.insert(routed::FiniteListHost::foreign(router, ctx, parent)?)
                        }
                    };
                    match &owner.route {
                        Some(route) => route.check_lookahead(reference)?,
                        None => owner.host.check_list_lookahead(reference, None)?,
                    }
                    if item.after_cursor.is_none() {
                        return out.finish(true);
                    }
                    if let Some((snapshot, p)) = owner.retained(reference)? {
                        if p.canonical_job_ref != reference
                            || p.original_agent_ref != parent
                            || p.initiating_actor != actor
                        {
                            return Err(UNAVAILABLE);
                        }
                        let row = render_finite_row(&owner.host, &snapshot, &p, budget, foreign)?;
                        live.push((owner.host.clone(), snapshot.id));
                        row
                    } else {
                        ListRow::Retired
                    }
                } else {
                    if !canonical_agent(reference) {
                        return Err(UNAVAILABLE);
                    }
                    if item.after_cursor.is_none() {
                        return out.finish(true);
                    }
                    ListRow::Status(draft.agent_status(ctx, i)?)
                };
                if !out.consume(row, item.after_cursor.ok_or(UNAVAILABLE)?) {
                    return out.finish(true);
                }
            }
            out.finish(false)
        })();
        // Only budget and proven pending-publication outcomes are disclosable
        // after finish. Failed routes and private projection errors never are.
        let output = match output {
            Err(
                Error::Limit("no jobs_list prefix fits with continuation")
                | Error::Conflict(
                    "finite Job publication pending; retry page"
                    | "published finite Job is not yet exposed; retry page",
                ),
            )
            | Ok(_) => output,
            Err(e) => return Err(private_proof(e, UNAVAILABLE)),
        };
        let hosts = hosts.into_values().filter_map(|h| h.route).collect();
        Ok(Self {
            draft,
            hosts,
            live,
            examined,
            output,
        })
    }
}

impl JobRuntime {
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn list_observed_roots(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        read: &JobListRead<'_>,
        router: Arc<dyn AgentJobRouter>,
        epoch: u64,
        query: AgentJobListRequest,
        budget: usize,
    ) -> Result<ToolOutput> {
        let private = |e| private_proof(e, UNAVAILABLE);
        let binding = read.binding().clone();
        let local = host.clone();
        let (observer, projection) = read
            .observe(on_store_worker(&router, ctx, move |r, ctx| {
                // The publication cut freezes membership. Live authority is recaptured on
                // every call; no host, writer or Agent status lives inside it.
                let observer = ctx.capture_peer_tool_observation(&binding)?;
                let writer = observer.as_ref().and_then(|o| o.writer_epoch());
                let limit = query.limit;
                let draft = r
                    .mixed_root_reader()
                    .ok_or(UNAVAILABLE)?
                    .prepare(ctx, query, writer)?;
                Ok((
                    observer,
                    Projection::measure(r, ctx, &local, draft, limit, budget)?,
                ))
            }))
            .await
            .map_err(private)?;
        if !self.list_router_slot().matches(epoch, &router)? {
            return Err(UNAVAILABLE);
        }
        let Projection {
            draft,
            hosts,
            live,
            examined,
            output,
        } = projection;
        let hosts = read
            .wait(on_store_worker(&router, ctx, move |r, ctx| {
                for h in &hosts {
                    check_scan(ctx)?;
                    r.check_foreign_list_host(ctx, h)?;
                }
                draft.finish(ctx, examined, &hosts)?;
                Ok(hosts)
            }))
            .await
            .map_err(private)?;
        for (host, id) in live {
            host.manager().check_exposed(&id).map_err(|_| UNAVAILABLE)?;
        }
        for h in hosts {
            h.check().map_err(private)?;
        }
        if let Some(observer) = observer {
            observer.check_current().map_err(private)?;
        }
        if !self.list_router_slot().matches(epoch, &router)? {
            return Err(UNAVAILABLE);
        }
        read.check_current().map_err(private)?;
        output
    }
}
