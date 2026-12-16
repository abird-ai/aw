//! Typed metadata listing through the original finite and Agent Job owners.

mod agent_tree;
mod finite_children;
mod mixed_roots;
mod routed;
mod turn_page;
mod turn_timeline;
mod turn_tree;

use crate::{
    agent_jobs::{
        AgentChildLifecycle, AgentChildrenPage, AgentJobGet, AgentJobListPage, AgentJobListRequest,
        AgentJobRouter,
    },
    finite_job_ack::append_provenance_value,
    job_host::{FiniteJobProvenance, FiniteProjection, JobHost},
    job_runtime::{AgentListHost, JobListRead, JobRuntime},
    Error, Result,
};
use aw_agent_core::{ToolContext, ToolOutput};
use aw_tools::{
    execution_ref::{ExecutionRef, ExecutionSegment, JobRef},
    filesystem::job_manager::{JobManager, Snapshot},
};
use std::{collections::HashSet, sync::Arc};

/// Page options for mixed roots, direct children or a work tree. Cursors are
/// opaque and scoped to the original traversal, owner and authority.
#[derive(Clone, Copy, Debug, Default)]
pub struct JobsList<'a> {
    pub cursor: Option<&'a str>,
    pub limit: Option<usize>,
}

impl JobsList<'_> {
    pub(crate) fn validate(&self, ceiling: usize) -> Result<()> {
        if self
            .cursor
            .is_some_and(|cursor| cursor.is_empty() || cursor.len() > 512)
        {
            return Err(Error::Denied("invalid jobs_list cursor"));
        }
        if self
            .limit
            .is_some_and(|limit| !(1..=ceiling).contains(&limit))
        {
            return Err(Error::Denied("jobs_list limit exceeds host ceiling"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FiniteTraversal {
    Children,
    Tree,
}

pub(crate) enum ListAnchor<'a> {
    Finite(&'a str, FiniteTraversal),
    Owner(OwnerAnchor),
    TurnTree(OwnerAnchor),
    AgentTree(OwnerAnchor),
    Turns(OwnerAnchor),
}

/// An explicit Agent or Turn resolved against the captured execution owner.
pub(crate) struct OwnerAnchor {
    reference: ExecutionRef,
    turn: Option<u64>,
}

fn turn_number(handle: &str) -> Option<u64> {
    let id = handle.parse::<i64>().ok()?;
    (id > 0 && id.to_string() == handle).then_some(id as u64)
}

impl<'a> ListAnchor<'a> {
    pub(crate) fn turns(reference: &'a str) -> Result<Self> {
        match Self::parse(reference)? {
            Self::Owner(anchor) if anchor.turn.is_none() => Ok(Self::Turns(anchor)),
            _ => Err(Error::Denied("Turn timeline requires an Agent anchor")),
        }
    }

    pub(crate) fn tree(reference: &'a str) -> Result<Self> {
        Self::classify(reference, FiniteTraversal::Tree)
    }

    pub(crate) fn parse(reference: &'a str) -> Result<Self> {
        Self::classify(reference, FiniteTraversal::Children)
    }

    fn classify(reference: &'a str, traversal: FiniteTraversal) -> Result<Self> {
        const INVALID: Error =
            Error::Denied("jobs_list requires an Agent, Turn or finite Job root");
        if matches!(JobRef::parse_parts(reference), Ok((_, None))) {
            return Ok(Self::Finite(reference, traversal));
        }
        let parsed = ExecutionRef::parse(reference).map_err(|_| INVALID)?;
        // Classify syntax here; resolve the actual owner only on the captured host.
        let turn = if reference == "." {
            None
        } else {
            match parsed.resolve(None, None).map_err(|_| INVALID)?.suffix() {
                [] if parsed.is_canonical() || reference.starts_with("a:") => None,
                [ExecutionSegment::Turn(_), ExecutionSegment::Job(_)] => {
                    return Ok(Self::Finite(reference, traversal))
                }
                [ExecutionSegment::Turn(t)] => Some(turn_number(t.as_str()).ok_or(INVALID)?),
                _ => return Err(INVALID),
            }
        };
        let anchor = OwnerAnchor {
            reference: parsed,
            turn,
        };
        Ok(match traversal {
            FiniteTraversal::Children => Self::Owner(anchor),
            FiniteTraversal::Tree if turn.is_some() => Self::TurnTree(anchor),
            FiniteTraversal::Tree => Self::AgentTree(anchor),
        })
    }
}

fn canonical_agent(reference: &str) -> bool {
    ExecutionRef::parse(reference).is_ok_and(|r| {
        r.is_canonical() && r.resolve(None, None).is_ok_and(|r| r.suffix().is_empty())
    })
}

fn turn_job(anchor: &str, reference: &str) -> bool {
    reference
        .strip_prefix(anchor)
        .and_then(|suffix| suffix.strip_prefix('/'))
        .is_some_and(|r| matches!(JobRef::parse_parts(r), Ok((_, None))))
}

fn agent_job(owner: &str, reference: &str) -> bool {
    reference
        .strip_prefix(owner)
        .and_then(|suffix| suffix.strip_prefix("/t:"))
        .and_then(|relative| relative.split_once('/'))
        .is_some_and(|(turn, job)| {
            turn_number(turn).is_some() && matches!(JobRef::parse_parts(job), Ok((_, None)))
        })
}

// Classify every row, even beyond a budget stop. Bare Agent refs need the
// Store's creator-edge proof; they are not descendants by ref spelling.
fn validate_child_page<'a>(
    page: &'a AgentJobListPage,
    anchor: &str,
    is_turn: bool,
    input: Option<&str>,
    limit: usize,
) -> Result<Vec<&'a str>> {
    if page.items.len() > limit {
        return Err(Error::Protocol("child page exceeds requested limit"));
    }
    let mut agents = Vec::new();
    let mut refs = HashSet::new();
    let mut cursors = HashSet::new();
    for item in &page.items {
        let reference = item.reference.as_str();
        let valid = if is_turn {
            turn_job(anchor, reference)
        } else if agent_job(anchor, reference) {
            true
        } else if reference != anchor && canonical_agent(reference) {
            agents.push(reference);
            true
        } else {
            false
        };
        if !valid || !refs.insert(reference) {
            return Err(Error::Protocol("invalid or repeated child ref"));
        }
        let after = item.after_cursor.as_str();
        if after.is_empty()
            || after.len() > 512
            || !after.bytes().all(|b| b.is_ascii_graphic())
            || Some(after) == input
            || !cursors.insert(after)
        {
            return Err(Error::Protocol("invalid or repeated child cursor"));
        }
    }
    if page.next_cursor.as_ref().is_some_and(|next| {
        page.items
            .last()
            .is_none_or(|item| &item.after_cursor != next)
    }) {
        return Err(Error::Protocol("inconsistent child continuation"));
    }
    Ok(agents)
}

enum ListRow {
    Status(String),
    Retired,
    TooLarge,
}

struct ListOutput {
    rows: Vec<String>,
    bytes: usize,
    continuation: Option<(usize, String)>,
    stopped: bool,
    budget: usize,
}

impl ListOutput {
    fn new(budget: usize) -> Self {
        Self {
            rows: Vec::new(),
            bytes: 0,
            continuation: None,
            stopped: false,
            budget,
        }
    }

    fn consume(&mut self, row: ListRow, after: &str) -> bool {
        let separator = usize::from(!self.rows.is_empty());
        match row {
            ListRow::Status(row) if separator + row.len() <= self.budget - self.bytes => {
                self.bytes += separator + row.len();
                self.rows.push(row);
            }
            ListRow::Retired => {}
            _ => {
                self.stopped = true;
                return false;
            }
        }
        // Remember only the latest prefix that could carry a marker. At EOF
        // all rows can fit without one, even with trailing retired positions.
        if self.bytes + usize::from(!self.rows.is_empty()) + "more cursor=".len() + after.len()
            <= self.budget
        {
            self.continuation = Some((self.rows.len(), after.to_owned()));
        }
        true
    }

    fn finish(mut self, has_more: bool) -> Result<ToolOutput> {
        if has_more || self.stopped {
            let (count, after) = self
                .continuation
                .ok_or(Error::Limit("no jobs_list prefix fits with continuation"))?;
            self.rows.truncate(count);
            self.rows.push(format!("more cursor={after}"));
        }
        let output = ToolOutput::text(self.rows.join("\n"));
        output.validate_with_limit(self.budget)?;
        Ok(output)
    }
}

fn agent_status(s: &crate::agent_jobs::AgentChildStatus) -> ListRow {
    let state = match s.lifecycle {
        AgentChildLifecycle::Open => "open",
        AgentChildLifecycle::Closing => "closing",
        AgentChildLifecycle::Closed => "closed",
    };
    ListRow::Status(format!(
        "{} agent {state} rev={}",
        s.canonical_ref, s.revision
    ))
}

fn render_snapshot(reference: &JobRef, snapshot: &Snapshot) -> Result<String> {
    aw_tools::receipt::render_plain(
        aw_tools::receipt::Receipt::JobStatus {
            reference,
            snapshot,
            terminal: None,
            next: None,
        },
        aw_tools::filesystem::job_manager::MAX_COMPACT_JOB_STATUS_BYTES,
    )
    .map_err(|_| Error::Protocol("cannot render typed compact Job status"))
}

fn finite_row(
    host: &JobHost,
    snapshot: &Snapshot,
    budget: usize,
    record: impl FnOnce(FiniteJobProvenance) -> Result<()>,
) -> Result<ListRow> {
    let Some(provenance) = host.list_job_provenance(&snapshot.id)? else {
        return Ok(ListRow::Retired);
    };
    let row = render_finite_row(host, snapshot, &provenance, budget, false);
    record(provenance)?;
    row
}

fn render_finite_row(
    host: &JobHost,
    snapshot: &Snapshot,
    provenance: &FiniteJobProvenance,
    budget: usize,
    qualified: bool,
) -> Result<ListRow> {
    let reference = host.job_ref(&snapshot.id, None)?;
    let mut row = render_snapshot(&reference, snapshot)?;
    if qualified {
        // A flat ref would select the caller's manager, not this one.
        let (turn, _) = provenance
            .canonical_job_ref
            .rsplit_once('/')
            .ok_or(Error::Protocol("invalid finite provenance"))?;
        row = format!("{turn}/{row}");
    }
    match append_provenance_value(provenance, budget, &mut row) {
        Ok(()) => Ok(ListRow::Status(row)),
        Err(Error::Limit(_)) => Ok(ListRow::TooLarge),
        Err(error) => Err(error),
    }
}

enum Child<'a, T> {
    Agent(&'a crate::agent_jobs::AgentChildStatus),
    Finite(&'a T, &'a FiniteJobProvenance),
}

// Both projections consume only rows inspected by the original publication owner.
// Their result and even their sizing errors remain private until final disclosure.
trait ChildRows {
    type Page;
    type Finite;
    const PROJECT_FINITE: FiniteProjection<Self::Finite>;
    fn consume_child(
        &mut self,
        host: &JobHost,
        child: Option<Child<'_, Self::Finite>>,
        after: &str,
    ) -> Result<bool>;
    fn finish_children(self, more: bool) -> Result<Self::Page>;
}

impl ChildRows for ListOutput {
    type Page = ToolOutput;
    type Finite = Snapshot;
    const PROJECT_FINITE: FiniteProjection<Snapshot> = JobManager::get;

    fn consume_child(
        &mut self,
        host: &JobHost,
        child: Option<Child<'_, Self::Finite>>,
        after: &str,
    ) -> Result<bool> {
        let row = match child {
            Some(Child::Agent(agent)) => agent_status(agent),
            Some(Child::Finite(snapshot, provenance)) => {
                render_finite_row(host, snapshot, provenance, self.budget, false)?
            }
            None => ListRow::Retired,
        };
        Ok(self.consume(row, after))
    }
    fn finish_children(self, more: bool) -> Result<Self::Page> {
        self.finish(more)
    }
}

struct OwnerListing<'a> {
    runtime: &'a JobRuntime,
    ctx: &'a ToolContext,
    host: &'a Arc<JobHost>,
    read: JobListRead<'a>,
    router: Arc<dyn AgentJobRouter>,
    router_epoch: u64,
    foreign: Option<String>,
    plan: ChildPagePlan,
}

// A verifier diagnostic is not disclosable until the selected anchor
// has been proved. Cancellation is about the caller, not the target.
fn private_proof(error: Error, unavailable: Error) -> Error {
    match error {
        Error::Cancelled => error,
        _ => unavailable,
    }
}

fn child_unavailable(is_turn: bool) -> Error {
    if is_turn {
        Error::Denied("Turn child anchor unavailable")
    } else {
        Error::Denied("Agent child anchor unavailable")
    }
}

fn private_child_error(is_turn: bool, error: Error) -> Error {
    match error {
        Error::Denied(_) => child_unavailable(is_turn),
        other => other,
    }
}

#[derive(Clone)]
struct ChildPagePlan {
    target: String,
    turn: Option<u64>,
    query: AgentJobListRequest,
    budget: usize,
}

// Keep even projection errors private until the actual anchor, observer and
// publication owners pass. Sync and async callers differ only in scheduling.
struct ChildDraft<P> {
    observer: routed::ListObserver,
    route: Option<AgentListHost>,
    turn: Option<u64>,
    proof: [u8; 32],
    agents: Vec<String>,
    jobs: Vec<FiniteJobProvenance>,
    more: bool,
    output: Result<P>,
}

impl ChildPagePlan {
    fn agents<'a>(
        result: &'a AgentChildrenPage,
        target: &str,
        is_turn: bool,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<Vec<&'a str>> {
        let AgentChildrenPage {
            page,
            statuses,
            lookahead_agent,
            ..
        } = result;
        let mut agents = validate_child_page(page, target, is_turn, cursor, limit)?;
        if statuses.len() != agents.len()
            || statuses
                .iter()
                .zip(&agents)
                .any(|(s, r)| s.canonical_ref != **r || s.revision == 0)
        {
            return Err(Error::Protocol("invalid child Agent statuses"));
        }
        if let Some(extra) = lookahead_agent.as_deref() {
            if is_turn
                || page.next_cursor.is_none()
                || extra == target
                || agents.contains(&extra)
                || !canonical_agent(extra)
            {
                return Err(Error::Protocol("invalid child Agent lookahead"));
            }
            agents.push(extra);
        }
        Ok(agents)
    }

    fn project<P: ChildRows>(
        turn: Option<&str>,
        check: impl Fn() -> Result<()>,
        result: &AgentChildrenPage,
        host: &JobHost,
        route: Option<&AgentListHost>,
        mut output: P,
        jobs: &mut Vec<FiniteJobProvenance>,
    ) -> Result<P> {
        check()?;
        let AgentChildrenPage {
            page,
            statuses,
            lookahead_agent,
            ..
        } = result;
        let extra = result.lookahead_finite.as_deref();
        if page.next_cursor.is_some() != (lookahead_agent.is_some() || extra.is_some())
            || extra.is_some_and(|r| {
                lookahead_agent.is_some() || page.items.iter().any(|i| i.reference == r)
            })
        {
            return Err(Error::Protocol("invalid child lookahead"));
        }
        if turn.zip(extra).is_some_and(|(turn, r)| !turn_job(turn, r)) {
            return Err(Error::Protocol("invalid Turn child lookahead"));
        }
        // validate_child_page has already classified every ref. A replacement
        // manager cannot turn a retained child into an empty page or marker.
        for item in &page.items {
            if item.reference.contains("/j:") {
                check()?;
                match route {
                    Some(route) => route.check_publication(&item.reference)?,
                    None => {
                        host.require_list_publication(&item.reference, None)?;
                    }
                }
            }
        }
        if let Some(r) = extra {
            check()?;
            match route {
                Some(route) => route.check_lookahead(r)?,
                None => host.check_list_lookahead(r, None)?,
            }
        }
        let mut statuses = statuses.iter().peekable();
        for item in &page.items {
            check()?;
            let keep_going = if let Some(agent) =
                statuses.next_if(|s| s.canonical_ref == item.reference)
            {
                output.consume_child(host, Some(Child::Agent(agent)), &item.after_cursor)?
            } else {
                match host.list_published_finite(&item.reference, P::PROJECT_FINITE)? {
                    Some((finite, provenance)) => {
                        if provenance.canonical_job_ref != item.reference {
                            return Err(Error::Denied("finite child differs from original Task"));
                        }
                        let row = output.consume_child(
                            host,
                            Some(Child::Finite(&finite, &provenance)),
                            &item.after_cursor,
                        );
                        jobs.push(provenance);
                        row?
                    }
                    _ => output.consume_child(host, None, &item.after_cursor)?,
                }
            };
            if !keep_going {
                break;
            }
        }
        Ok(output)
    }

    fn prepare<P: ChildRows>(
        &self,
        router: &dyn AgentJobRouter,
        ctx: &ToolContext,
        host: &JobHost,
        binding: &aw_agent_core::tool::ToolBindingSnapshot,
        foreign: Option<&str>,
        output: P,
    ) -> Result<ChildDraft<P>> {
        let mut query = self.query.clone();
        let grant = query.authority_fingerprint;
        let observer = if self.turn.is_some() && foreign.is_some() {
            // Preserve the established foreign-Turn cursor domain.
            routed::ListObserver::capture(ctx, binding, grant, b"aw-foreign-turn-observer-v1\0")?
        } else {
            routed::ListObserver::children(ctx, binding, grant)?
        };
        query.authority_fingerprint = observer.grant;
        let route = foreign
            .map(|target| {
                let route = router.foreign_list_host(ctx, target)?;
                if route.binding().canonical_ref() != target {
                    return Err(Error::Denied("foreign child route changed"));
                }
                route.check()?;
                Ok(route)
            })
            .transpose()?;
        let writer = observer.writer();
        let page = match (self.turn, route.as_ref()) {
            (Some(id), Some(route)) => {
                router.foreign_turn_children_page(ctx, route, id, query, writer)?
            }
            (Some(id), None) => router.observed_turn_children_page(ctx, id, query, writer)?,
            (None, route) => router.observed_agent_children_page(ctx, route, query, writer)?,
        };
        let target = route.as_ref().map(AgentListHost::host).transpose()?;
        let mut agents = Vec::new();
        let mut jobs = Vec::new();
        let output = Self::agents(
            &page,
            &self.target,
            self.turn.is_some(),
            self.query.cursor.as_deref(),
            self.query.limit,
        )
        .and_then(|refs| {
            agents.extend(refs.into_iter().map(str::to_owned));
            Self::project(
                self.turn.map(|_| self.target.as_str()),
                || check_scan(ctx),
                &page,
                target.as_deref().unwrap_or(host),
                route.as_ref(),
                output,
                &mut jobs,
            )
        });
        Ok(ChildDraft {
            observer,
            route,
            turn: self.turn,
            proof: page.proof,
            agents,
            jobs,
            more: page.page.next_cursor.is_some(),
            output,
        })
    }
}

impl<P> ChildDraft<P> {
    fn verify(self, router: &dyn AgentJobRouter, ctx: &ToolContext) -> Result<Self> {
        let grant = self.observer.grant;
        let writer = self.observer.writer();
        let route = self.route.as_ref();
        for p in &self.jobs {
            check_scan(ctx)?;
            match route {
                Some(r) => router.foreign_finite_scope(ctx, r, p, grant)?,
                None => {
                    router.finite_children_scope(ctx, p, grant)?;
                }
            }
        }
        if let Some(r) = route {
            router.check_foreign_list_host(ctx, r)?;
        }
        let scope = match (self.turn, route) {
            (Some(id), Some(r)) => router.foreign_turn_children_scope(ctx, r, id, grant, writer)?,
            (Some(id), None) => router.observed_turn_children_scope(ctx, id, grant, writer)?,
            (None, r) => {
                let refs: Vec<_> = self.agents.iter().map(String::as_str).collect();
                router.observed_agent_children_scope(ctx, r, grant, &refs, writer)?
            }
        };
        if scope != self.proof {
            return Err(child_unavailable(self.turn.is_some()));
        }
        Ok(self)
    }
}

impl OwnerListing<'_> {
    fn disclose<P: ChildRows>(&self, draft: ChildDraft<P>) -> Result<P::Page> {
        if let Some(r) = draft.route {
            r.check()?;
        }
        draft.observer.check_current()?;
        if !self
            .runtime
            .list_router_slot()
            .matches(self.router_epoch, &self.router)?
        {
            return Err(Error::Denied("child listing authority changed"));
        }
        self.read.check_current()?;
        draft.output?.finish_children(draft.more)
    }

    fn list_local_turn(&self) -> Result<ToolOutput> {
        let private = |e| private_proof(e, child_unavailable(true));
        self.read.check()?;
        let draft = self
            .plan
            .prepare(
                self.router.as_ref(),
                self.ctx,
                self.host,
                self.read.binding(),
                None,
                ListOutput::new(self.plan.budget),
            )
            .map_err(private)?;
        self.read.check()?;
        self.disclose(
            draft
                .verify(self.router.as_ref(), self.ctx)
                .map_err(private)?,
        )
    }

    async fn list_children<P: ChildRows + Send + 'static>(&self, rows: P) -> Result<P::Page> {
        let is_turn = self.plan.turn.is_some();
        let private = |e| private_proof(e, child_unavailable(is_turn));
        let (plan, target, host, binding) = (
            self.plan.clone(),
            self.foreign.clone(),
            self.host.clone(),
            self.read.binding().clone(),
        );
        let draft = self
            .read
            .observe(on_store_worker(&self.router, self.ctx, move |r, ctx| {
                plan.prepare(r, ctx, &host, &binding, target.as_deref(), rows)
            }))
            .await
            .map_err(private)?;
        if !self
            .runtime
            .list_router_slot()
            .matches(self.router_epoch, &self.router)?
        {
            return Err(child_unavailable(is_turn));
        }
        let draft = self
            .read
            .wait(on_store_worker(&self.router, self.ctx, move |r, ctx| {
                draft.verify(r, ctx)
            }))
            .await
            .map_err(private)?;
        self.disclose(draft)
    }
}

pub(crate) fn check_scan(ctx: &ToolContext) -> Result<()> {
    if ctx.cancellation.is_cancelled()
        || ctx
            .execution_scope
            .as_ref()
            .is_some_and(|s| s.cancellation().is_cancelled())
    {
        return Err(Error::Cancelled);
    }
    Ok(())
}

async fn on_store_worker<T: Send + 'static>(
    router: &Arc<dyn AgentJobRouter>,
    ctx: &ToolContext,
    fetch: impl FnOnce(&dyn AgentJobRouter, &ToolContext) -> Result<T> + Send + 'static,
) -> Result<T> {
    let router = router.clone();
    // Forward cancellation and dropped futures to this read only, never to the caller.
    struct Scan(aw_agent_core::CancellationToken);
    impl Drop for Scan {
        fn drop(&mut self) {
            self.0.cancel();
        }
    }
    let scan = Scan(aw_agent_core::CancellationToken::new());
    let mut ctx = ctx.clone();
    ctx.cancellation = scan.0.clone();
    tokio::runtime::Handle::try_current()
        .map_err(|_| Error::Protocol("Job listing requires an async runtime"))?
        .spawn_blocking(move || {
            check_scan(&ctx)?;
            fetch(router.as_ref(), &ctx)
        })
        .await
        .map_err(|_| Error::Protocol("Job listing worker unavailable"))?
}

impl JobRuntime {
    /// Direct published finite Jobs of one Store-backed Turn of the current
    /// Agent. An authorized inherited Turn has no destination-local children.
    pub fn list_turn_children(
        &self,
        ctx: &ToolContext,
        reference: &str,
        page: JobsList<'_>,
    ) -> Result<ToolOutput> {
        let ListAnchor::Owner(anchor) = ListAnchor::parse(reference)? else {
            return Err(Error::Denied("expected a Turn anchor"));
        };
        if anchor.turn.is_none() {
            return Err(Error::Denied("expected a Turn anchor"));
        }
        let host = self.host_for(ctx)?;
        self.owner_listing(ctx, &host, anchor, page)
            .and_then(|listing| {
                if listing.foreign.is_some() {
                    Err(Error::Denied(
                        "synchronous Turn children require the current Agent",
                    ))
                } else {
                    listing.list_local_turn()
                }
            })
            .map_err(|e| private_child_error(true, e))
    }

    /// Direct delegated Agents and published finite Jobs. A foreign Agent needs
    /// its own live, registered Job host; its tool grants are never borrowed.
    pub async fn list_agent_children(
        &self,
        ctx: &ToolContext,
        reference: &str,
        page: JobsList<'_>,
    ) -> Result<ToolOutput> {
        let ListAnchor::Owner(anchor) = ListAnchor::parse(reference)? else {
            return Err(Error::Denied("expected an Agent anchor"));
        };
        if anchor.turn.is_some() {
            return Err(Error::Denied("expected an Agent anchor"));
        }
        let host = self.host_for(ctx)?;
        self.list_owner_children_with_host(ctx, &host, anchor, page)
            .await
    }

    pub(crate) async fn list_owner_children_with_host(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        anchor: OwnerAnchor,
        request: JobsList<'_>,
    ) -> Result<ToolOutput> {
        let turn = anchor.turn;
        let private = |e| private_child_error(turn.is_some(), e);
        let listing = self
            .owner_listing(ctx, host, anchor, request)
            .map_err(private)?;
        listing
            .list_children(ListOutput::new(listing.plan.budget))
            .await
            .map_err(private)
    }

    fn owner_listing<'a>(
        &'a self,
        ctx: &'a ToolContext,
        host: &'a Arc<JobHost>,
        anchor: OwnerAnchor,
        request: JobsList<'_>,
    ) -> Result<OwnerListing<'a>> {
        request.validate(self.job_list_limit())?;
        let budget = ctx.result_budget(self.result_limit())?;
        let read = self.list_read(ctx, host)?;
        let owner = host.bind_execution_owner(ctx)?;
        let target = anchor
            .reference
            .resolve(Some(&owner), None)
            .map_err(|_| Error::Denied("invalid children anchor"))?;
        let foreign = target.agent_ref() != &owner;
        if foreign && ctx.scope.is_none() {
            return Err(Error::Denied(
                "foreign Agent observation requires a journaled caller",
            ));
        }
        if foreign
            && anchor.turn.is_some()
            && (!anchor.reference.is_canonical()
                || anchor.reference.requested() != target.canonical())
        {
            return Err(Error::Denied(
                "foreign Turn requires its exact canonical ref",
            ));
        }
        let (router_epoch, router) = self.list_router_slot().capture()?;
        let router = router.ok_or(Error::Denied("children require a Store owner"))?;
        let grant = crate::job_host::binding_hash(&ctx.actor, read.binding());
        let query = AgentJobListRequest {
            cursor: request.cursor.map(str::to_owned),
            limit: request
                .limit
                .unwrap_or_else(|| self.job_list_limit().min(20)),
            authority_fingerprint: if foreign {
                host.routed_list_fingerprint(grant, router_epoch)
            } else {
                grant
            },
        };
        Ok(OwnerListing {
            runtime: self,
            ctx,
            host,
            read,
            router,
            router_epoch,
            foreign: foreign.then(|| target.agent_ref().canonical()),
            plan: ChildPagePlan {
                target: target.canonical(),
                turn: anchor.turn,
                query,
                budget,
            },
        })
    }

    /// Observe original finite/Agent metadata under independent jobs_list Read
    /// authority. This never reads payload, grants delivery credit or acknowledges it.
    pub async fn list_jobs(&self, ctx: &ToolContext, request: JobsList<'_>) -> Result<ToolOutput> {
        request.validate(self.job_list_limit())?;
        let host = self.host_for(ctx)?;
        self.list_jobs_with_host(ctx, &host, request).await
    }

    pub(crate) async fn list_jobs_with_host(
        &self,
        ctx: &ToolContext,
        host: &Arc<JobHost>,
        request: JobsList<'_>,
    ) -> Result<ToolOutput> {
        request.validate(self.job_list_limit())?;
        let limit = request
            .limit
            .unwrap_or_else(|| self.job_list_limit().min(20));
        let budget = ctx.result_budget(self.result_limit())?;
        let read = self.list_read(ctx, host)?;
        // Retain this original router for the whole observation. Its Store/ACL
        // checks remain authoritative; listing is not an atomic all-owner snapshot.
        let (epoch, router) = self.list_router_slot().capture()?;
        if let Some(router) = router {
            let authority_fingerprint = crate::job_host::binding_hash(&ctx.actor, read.binding());
            let query = AgentJobListRequest {
                cursor: request.cursor.map(str::to_owned),
                limit,
                authority_fingerprint,
            };
            if router.mixed_root_reader().is_some() {
                return self
                    .list_observed_roots(ctx, host, &read, router, epoch, query, budget)
                    .await;
            }
            if let Some(page) = read.observe(router.list(ctx, query.clone())).await? {
                let mut projection = ListOutput::new(budget);
                for item in &page.items {
                    let row = if canonical_agent(&item.reference) {
                        let status = read
                            .observe(router.get(
                                ctx,
                                AgentJobGet {
                                    reference: item.reference.clone(),
                                    revision: None,
                                    wait_ms: 0,
                                },
                            ))
                            .await?
                            .ok_or(Error::Denied("mixed Agent status unavailable"))?;
                        ListRow::Status(status.content)
                    } else {
                        if item.reference.contains("/j:") {
                            host.check_list_lookahead(&item.reference, None)?;
                        }
                        match host.list_published_job_snapshot(&item.reference)? {
                            Some(snapshot) => finite_row(host, &snapshot, budget, |_| Ok(()))?,
                            None => ListRow::Retired,
                        }
                    };
                    if !projection.consume(row, &item.after_cursor) {
                        break;
                    }
                }
                // A ref-only backend owns its Agent statuses, not a foreign finite
                // manager. Inspect the omitted ref before exposing its continuation.
                let more = page.next_cursor.is_some();
                if let Some(cursor) = page.next_cursor.filter(|_| !projection.stopped) {
                    let next = read
                        .observe(router.list(
                            ctx,
                            AgentJobListRequest {
                                cursor: Some(cursor),
                                limit: 1,
                                ..query
                            },
                        ))
                        .await?
                        .ok_or(Error::Denied("mixed Job page unavailable"))?;
                    let extra = next
                        .items
                        .first()
                        .ok_or(Error::Denied("mixed Job page unavailable"))?;
                    if extra.reference.contains("/j:") {
                        host.check_list_lookahead(&extra.reference, None)?;
                    } else if !canonical_agent(&extra.reference) {
                        host.list_published_job_snapshot(&extra.reference)?;
                    }
                }
                read.check()?;
                if !self.list_router_slot().matches(epoch, &router)? {
                    return Err(Error::Denied("mixed Job page unavailable"));
                }
                return projection.finish(more);
            }
        }

        let page = host.list_jobs_page(&ctx.actor, request.cursor, limit)?;
        let mut projection = ListOutput::new(budget);
        for item in &page.items {
            let row = match item.snapshot.as_ref() {
                Some(snapshot) => finite_row(host, snapshot, budget, |_| Ok(()))?,
                None => ListRow::Retired,
            };
            if !projection.consume(row, &item.after_cursor) {
                break;
            }
        }
        let output = projection.finish(page.next_cursor.is_some())?;
        read.check()?;
        Ok(output)
    }
}

#[cfg(test)]
mod turn_page_tests {
    use super::*;
    use crate::agent_jobs::AgentJobListItem;

    #[test]
    fn validates_direct_refs_and_opaque_progress_before_projection() {
        let turn = "/d:0/i:0/p:0/a:0/t:7";
        let item = |job, after: &str| AgentJobListItem {
            reference: format!("{turn}/j:{job}"),
            after_cursor: after.into(),
        };
        let page = AgentJobListPage {
            items: vec![item("a", "first"), item("b", "last")],
            next_cursor: Some("last".into()),
        };
        validate_child_page(&page, turn, true, Some("input"), 2).unwrap();
        let invalid = |p| {
            assert!(matches!(
                validate_child_page(&p, turn, true, Some("input"), 2),
                Err(Error::Protocol(_))
            ))
        };
        for after in [
            "",
            "input",
            "first",
            "x y",
            "a\nb",
            "b\r",
            "x\t",
            "é",
            "\x7f",
            &"z".repeat(513),
        ] {
            let mut p = page.clone();
            p.items[1].after_cursor = after.into();
            p.next_cursor = None;
            invalid(p);
        }
        for reference in [
            format!("{turn}/j:a"),
            format!("{turn}/j:b/n:1"),
            "t:7/j:b".into(),
            "j:b".into(),
        ] {
            let mut p = page.clone();
            p.items[1].reference = reference;
            invalid(p);
        }
        let mut p = page.clone();
        p.next_cursor = Some("first".into());
        invalid(p);
        let mut p = page.clone();
        p.items.clear();
        invalid(p);
        let mut p = page;
        p.items.push(item("c", "third"));
        p.next_cursor = None;
        invalid(p);
    }
}
