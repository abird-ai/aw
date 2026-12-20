//! Graph Nodes share the original finite Job's publication and authority.
use super::{
    check_scan, on_store_worker,
    routed::{ForeignRead, ListObserver},
    turn_number, FiniteTraversal, JobsList, ListAnchor, ListOutput, ListRow,
};
use crate::{
    agent_jobs::AgentJobRouter,
    job_host::{FiniteJobProvenance, JobHost},
    job_runtime::{AgentListHost, JobRuntime},
    Error, Result,
};
use aw_agent_core::{ToolContext, ToolOutput};
use aw_tools::{
    execution_ref::{ExecutionRef, ExecutionSegment, JobRef},
    filesystem::job_manager::{Error as JobError, FiniteJobKind},
};
use std::sync::Arc;

const UNAVAILABLE: Error = Error::Denied("finite child anchor unavailable");

fn private_anchor(error: Error) -> Error {
    match error {
        Error::Denied(_) => UNAVAILABLE,
        other => other,
    }
}

// Graph membership is immutable at publication. Equal-position refs compare
// as decimal strings (1, 10, 11, 2, ...), not as numeric coordinates.
pub(super) fn next_coordinate(mut after: u32, total: u32) -> Option<u32> {
    if total == 0 {
        return None;
    }
    if after == 0 {
        return Some(1);
    }
    if after <= total / 10 {
        return Some(after * 10);
    }
    while after % 10 == 9 || after == total {
        after /= 10;
    }
    (after != 0).then_some(after + 1)
}

pub(super) fn node_count(host: &JobHost, id: &str, width: usize) -> Result<u32> {
    match host.manager().finite_kind(id).map_err(|err| match err {
        JobError::NotFound | JobError::NotExposed => UNAVAILABLE,
        _ => Error::Protocol("invalid finite Job kind"),
    })? {
        FiniteJobKind::Graph => {
            u32::try_from(width).map_err(|_| Error::Protocol("invalid Graph size"))
        }
        FiniteJobKind::Process => Ok(0),
    }
}

pub(super) fn node_row(
    host: &JobHost,
    id: &str,
    coordinate: u32,
    turn_prefix: Option<&str>,
) -> Result<ListRow> {
    let row = crate::finite_job_get::render_node_status(host, id, coordinate as usize)?;
    Ok(ListRow::Status(match turn_prefix {
        Some(turn) => format!("{turn}/{row}"),
        None => row,
    }))
}

/// One original manager publication in a multi-owner tree window. Expansion
/// shares the page's row and byte budgets; its caller owns the cursor domain.
pub(super) struct TreeJob<'a> {
    pub host: &'a JobHost,
    pub provenance: &'a FiniteJobProvenance,
    pub snapshot: &'a aw_tools::filesystem::job_manager::Snapshot,
    pub foreign: bool,
}

impl TreeJob<'_> {
    pub(super) fn project(
        &self,
        ctx: &ToolContext,
        out: &mut ListOutput,
        limit: usize,
        after: Option<u32>,
        token: impl Fn(Option<u32>) -> Result<String>,
    ) -> Result<bool> {
        if out.rows.len() == limit {
            return Ok(false);
        }
        let total = node_count(self.host, &self.snapshot.id, self.snapshot.total)?;
        if after.is_some_and(|n| n > total) {
            return Err(Error::Denied("invalid tree Node coordinate"));
        }
        let mut next = next_coordinate(after.unwrap_or(0), total);
        if after.is_some() && next.is_none() {
            return Err(Error::Denied("invalid tree Node coordinate"));
        }
        if after.is_none() {
            let row = super::render_finite_row(
                self.host,
                self.snapshot,
                self.provenance,
                out.budget,
                false,
            )?;
            if !out.consume(row, &token(next.map(|_| 0))?) {
                return Ok(false);
            }
        }
        let prefix = if self.foreign {
            Some(
                self.provenance
                    .canonical_job_ref
                    .rsplit_once('/')
                    .ok_or(UNAVAILABLE)?
                    .0,
            )
        } else {
            None
        };
        while let Some(n) = next {
            check_scan(ctx)?;
            if out.rows.len() == limit {
                return Ok(false);
            }
            next = next_coordinate(n, total);
            let row = node_row(self.host, &self.snapshot.id, n, prefix)?;
            if !out.consume(row, &token(next.map(|_| n))?) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// The selected manager Job, never a Store-returned scan position.
struct FiniteRoot {
    host: Arc<JobHost>,
    provenance: FiniteJobProvenance,
    id: String,
    total: usize,
}

impl FiniteRoot {
    fn lookup(host: Arc<JobHost>, reference: &str) -> Result<Self> {
        let snapshot = host.list_job_snapshot(reference)?.ok_or(UNAVAILABLE)?;
        let provenance = host.list_job_provenance(&snapshot.id)?.ok_or(UNAVAILABLE)?;
        Ok(Self {
            host,
            provenance,
            id: snapshot.id,
            total: snapshot.total,
        })
    }

    fn check_live(&self) -> Result<()> {
        self.host
            .list_job_snapshot(&self.provenance.canonical_job_ref)?
            .ok_or(UNAVAILABLE)?;
        Ok(())
    }
}

struct NodePage {
    traversal: FiniteTraversal,
    cursor: Option<String>,
    limit: usize,
    budget: usize,
}

impl NodePage {
    fn new(
        runtime: &JobRuntime,
        ctx: &ToolContext,
        page: JobsList<'_>,
        traversal: FiniteTraversal,
    ) -> Result<Self> {
        Ok(Self {
            traversal,
            cursor: page.cursor.map(str::to_owned),
            limit: page
                .limit
                .unwrap_or_else(|| runtime.job_list_limit().min(20)),
            budget: ctx.result_budget(runtime.result_limit())?,
        })
    }

    fn project(
        &self,
        ctx: &ToolContext,
        root: &FiniteRoot,
        grant: &[u8; 32],
        publication: Option<[u8; 32]>,
        foreign: bool,
    ) -> Result<ToolOutput> {
        let host = &root.host;
        let canonical = &root.provenance.canonical_job_ref;
        let cursors =
            host.finite_list_cursors(self.traversal, &root.id, canonical, grant, publication)?;
        let turn_prefix = if foreign {
            Some(canonical.rsplit_once('/').ok_or(UNAVAILABLE)?.0)
        } else {
            None
        };
        let total = node_count(host, &root.id, root.total)?;
        let after = self
            .cursor
            .as_deref()
            .map(|c| cursors.decode_index(c))
            .transpose()?;
        if after.is_some_and(|n| n == 0 || n > total) {
            return Err(Error::Denied("invalid graph node cursor"));
        }
        let mut next = next_coordinate(after.unwrap_or(0), total);
        let mut projection = ListOutput::new(self.budget);
        for _ in 0..self.limit {
            check_scan(ctx)?;
            let Some(n) = next else { break };
            next = next_coordinate(n, total);
            let row = node_row(host, &root.id, n, turn_prefix)?;
            if !projection.consume(row, &cursors.encode_index(n)) {
                break;
            }
        }
        projection.finish(next.is_some())
    }
}

struct SelectedFinite {
    root: FiniteRoot,
    route: Option<AgentListHost>,
    observer: ListObserver,
}

impl SelectedFinite {
    fn scope(
        &self,
        router: Option<&dyn AgentJobRouter>,
        ctx: &ToolContext,
    ) -> Result<Option<[u8; 32]>> {
        let writer = self.observer.writer();
        match (router, &self.route) {
            (Some(r), Some(route)) => r
                .foreign_finite_children_scope(
                    ctx,
                    route,
                    &self.root.provenance,
                    self.observer.grant,
                    writer,
                )
                .map(Some),
            (Some(r), None) => r
                .finite_list_scope(ctx, &self.root.provenance, self.observer.grant, writer)
                .map(Some),
            (None, None) if writer.is_none() => Ok(None),
            _ => Err(UNAVAILABLE),
        }
    }

    fn check_current(&self) -> Result<()> {
        if let Some(route) = &self.route {
            route.check()?;
        }
        self.root.check_live()?;
        self.observer.check_current()
    }
}

impl JobRuntime {
    /// List direct Nodes of a local exposed Graph. An exposed Process has no children.
    /// For an exact Job on another live Agent, use `list_finite_children_routed`.
    /// Uses jobs_list Read only; no producer grants, output, or delivery credit.
    pub fn list_finite_children(
        &self,
        ctx: &ToolContext,
        reference: &str,
        page: JobsList<'_>,
    ) -> Result<ToolOutput> {
        let host = self.host_for(ctx)?;
        self.list_finite_children_with_host(ctx, &host, reference, page)
    }

    fn list_finite_children_with_host(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        reference: &str,
        page: JobsList<'_>,
    ) -> Result<ToolOutput> {
        if !matches!(ListAnchor::parse(reference)?, ListAnchor::Finite(_, _)) {
            return Err(Error::Denied("expected a finite Job anchor"));
        }
        page.validate(self.job_list_limit())?;
        let read = self.list_read(ctx, host)?;
        let nodes = NodePage::new(self, ctx, page, FiniteTraversal::Children)?;
        let private = |e| super::private_proof(e, UNAVAILABLE);
        let grant = crate::job_host::binding_hash(&ctx.actor, read.binding());
        let observer = ListObserver::children(ctx, read.binding(), grant).map_err(private)?;
        let root = FiniteRoot::lookup(host.clone(), reference).map_err(private)?;
        let (epoch, router) = self.list_router_slot().capture_finite()?;
        let grant = observer.grant;
        let proof = || {
            read.check()?;
            match &router {
                Some(r) => r
                    .finite_list_scope(ctx, &root.provenance, grant, observer.writer())
                    .map(Some)
                    .map_err(private),
                None if observer.writer().is_none() => Ok(None),
                None => Err(UNAVAILABLE),
            }
        };
        let publication = proof()?;
        let output = nodes.project(ctx, &root, &grant, publication, false);
        let refreshed = proof()?;
        let same_router = self.list_router_slot().capture()?.0 == epoch;
        if !same_router || refreshed != publication {
            return Err(Error::Denied("finite child listing authority changed"));
        }
        root.check_live().map_err(private)?;
        observer.check_current().map_err(private_anchor)?;
        read.check_current()?;
        output.map_err(private_anchor)
    }

    /// List direct Nodes of a local Job or an exact canonical Job on another live Agent.
    pub async fn list_finite_children_routed(
        &self,
        ctx: &ToolContext,
        reference: &str,
        page: JobsList<'_>,
    ) -> Result<ToolOutput> {
        let host = self.host_for(ctx)?;
        self.list_finite_with_host(ctx, &host, reference, page, FiniteTraversal::Children)
            .await
    }

    /// Traverse one finite work tree, excluding the root. Graph Nodes are leaves;
    /// a verified Process has no descendants. A tree cursor is not a children cursor.
    pub async fn list_finite_tree(
        &self,
        ctx: &ToolContext,
        reference: &str,
        page: JobsList<'_>,
    ) -> Result<ToolOutput> {
        let host = self.host_for(ctx)?;
        self.list_finite_with_host(ctx, &host, reference, page, FiniteTraversal::Tree)
            .await
    }

    pub(crate) async fn list_finite_with_host(
        &self,
        ctx: &ToolContext,
        caller: &Arc<JobHost>,
        reference: &str,
        page: JobsList<'_>,
        traversal: FiniteTraversal,
    ) -> Result<ToolOutput> {
        page.validate(self.job_list_limit())?;
        if !matches!(ListAnchor::parse(reference)?, ListAnchor::Finite(_, _)) {
            return Err(Error::Denied("expected a finite Job anchor"));
        }
        if reference
            .rsplit('/')
            .next()
            .and_then(|segment| segment.strip_prefix("j:"))
            .is_some_and(aw_control::SourceJobRef::is_source_handle)
        {
            let read = self.list_read(ctx, caller).map_err(private_anchor)?;
            let (epoch, router) = self.list_router_slot().capture()?;
            let router = router.ok_or(UNAVAILABLE)?;
            let proof = || {
                let reference = reference.to_owned();
                on_store_worker(&router, ctx, move |r, ctx| {
                    r.source_leaf_version(ctx, &reference)
                })
            };
            let first = read.observe(proof()).await.map_err(private_anchor)?;
            let result = if page.cursor.is_some() {
                Err(Error::Denied("a source leaf has no continuation"))
            } else {
                ListOutput::new(ctx.result_budget(self.result_limit())?).finish(false)
            };
            let current = read.wait(proof()).await.map_err(private_anchor)?;
            if current != first || self.list_router_slot().capture()?.0 != epoch {
                return Err(UNAVAILABLE);
            }
            read.check_current().map_err(private_anchor)?;
            return result;
        }
        let target = if JobRef::parse_parts(reference).is_ok() {
            None
        } else {
            let origin = caller.bind_execution_owner(ctx)?;
            let parsed = ExecutionRef::parse(reference).map_err(|_| UNAVAILABLE)?;
            let resolved = parsed
                .resolve(Some(&origin), None)
                .map_err(|_| UNAVAILABLE)?;
            if resolved.agent_ref() == &origin {
                None
            } else {
                let [ExecutionSegment::Turn(t), ExecutionSegment::Job(_)] = resolved.suffix()
                else {
                    return Err(UNAVAILABLE);
                };
                if !parsed.is_canonical()
                    || resolved.canonical() != reference
                    || turn_number(t.as_str()).is_none()
                    || ctx.scope.is_none()
                {
                    return Err(UNAVAILABLE);
                }
                Some(resolved.agent_ref().canonical())
            }
        };
        if target.is_none() && traversal == FiniteTraversal::Children {
            return self.list_finite_children_with_host(ctx, caller, reference, page);
        }
        let read = self.list_read(ctx, caller).map_err(private_anchor)?;
        let nodes = NodePage::new(self, ctx, page, traversal)?;
        let slot = self.list_router_slot();
        let (epoch, router) = if target.is_some() {
            slot.capture()?
        } else {
            slot.capture_finite()?
        };
        let binding = read.binding().clone();
        let caller_grant = caller
            .routed_list_fingerprint(crate::job_host::binding_hash(&ctx.actor, &binding), epoch);
        let caller = caller.clone();
        let requested = reference.to_owned();
        let proof_error = |e| super::private_proof(e, UNAVAILABLE);
        let prepare = move |router: Option<&dyn AgentJobRouter>, ctx: &ToolContext| {
            let (host, observer, route) = if let Some(target) = target {
                let live = ForeignRead::capture(
                    router.ok_or(UNAVAILABLE)?,
                    ctx,
                    &target,
                    &binding,
                    caller_grant,
                    b"aw-foreign-finite-observer-v1\0",
                )
                .map_err(proof_error)?;
                (live.host, live.observer, Some(live.route))
            } else {
                let observer = ListObserver::capture(
                    ctx,
                    &binding,
                    caller_grant,
                    b"aw-local-finite-tree-observer-v1\0",
                )?;
                (caller, observer, None)
            };
            let root = FiniteRoot::lookup(host, &requested).map_err(proof_error)?;
            if let Some(route) = &route {
                if root.provenance.canonical_job_ref != requested
                    || !route.is_published(&requested).map_err(proof_error)?
                {
                    return Err(UNAVAILABLE);
                }
            } else {
                // A replacement router must not adopt another registration's publication.
                root.host
                    .check_finite_origin(
                        &root.id,
                        &root.provenance.canonical_job_ref,
                        router.map(|_| epoch),
                    )
                    .map_err(proof_error)?;
            }
            let anchor = Arc::new(SelectedFinite {
                root,
                route,
                observer,
            });
            let first = anchor.scope(router, ctx).map_err(proof_error)?;
            check_scan(ctx)?;
            let output = nodes.project(
                ctx,
                &anchor.root,
                &anchor.observer.grant,
                first,
                anchor.route.is_some(),
            );
            Ok((anchor, first, output))
        };
        let (anchor, first, output) = match &router {
            Some(r) => {
                read.observe(on_store_worker(r, ctx, move |r, ctx| prepare(Some(r), ctx)))
                    .await
            }
            None => read.observe(async { prepare(None, ctx) }).await,
        }
        .map_err(private_anchor)?;
        if self.list_router_slot().capture()?.0 != epoch {
            return Err(UNAVAILABLE);
        }
        // The last availability callback precedes the final Store proof,
        // including an empty tree, a continuation or an informative error.
        if let Some(router) = &router {
            let captured = anchor.clone();
            let current = read
                .wait(on_store_worker(router, ctx, move |r, ctx| {
                    if let Some(route) = &captured.route {
                        r.check_foreign_list_host(ctx, route).map_err(proof_error)?;
                    }
                    captured.scope(Some(r), ctx).map_err(proof_error)
                }))
                .await
                .map_err(private_anchor)?;
            if first != current {
                return Err(UNAVAILABLE);
            }
        }
        // Namespace contention is retryable on qualified children; never expose a
        // diagnostic from a failed Store/route verifier.
        anchor.check_current().map_err(|e| match traversal {
            FiniteTraversal::Children => private_anchor(e),
            FiniteTraversal::Tree => proof_error(e),
        })?;
        if self.list_router_slot().capture()?.0 != epoch {
            return Err(UNAVAILABLE);
        }
        read.check_current().map_err(private_anchor)?;
        output.map_err(private_anchor)
    }
}
