//! Turn listing through the Store’s original history owner and fixed-cut pager.
use super::{
    AgentExecutionBinding, AgentJobListRequest, AgentListHost, Error, Outcome, Result, Router,
    ToolContext,
};
use aw_store::{PreparedTurnTimeline, TurnPageDecision, TurnStatus, TurnTimelineStatus};
use aw_tools_adapter::agent_jobs::TurnListDraft;
use std::fmt::Write;

const UNAVAILABLE: Error = Error::Denied("Turn timeline unavailable");

pub(super) fn bound_owner(
    router: &Router,
    store: &aw_store::SessionStore,
    context: aw_host::service::CallContext<'_>,
) -> Result<(super::LiveOwner, AgentExecutionBinding, [u8; 32])> {
    let caller = context.caller();
    let origin = context.current_agent_ref();
    if !router.supports_host_finite_jobs(store, caller) {
        return Err(UNAVAILABLE);
    }
    let live = router.live_owner(origin)?;
    if live.owner.bound_peer_scope().0 != caller
        || !live.owner.supports_list_tools(&live.wake_authority)
    {
        return Err(UNAVAILABLE);
    }
    let binding = router.service_binding(origin, &live.owner)?;
    live.owner.verify_rpc_state()?;
    let registration = live.registration_id()?;
    Ok((live, binding, registration))
}

/// Exact references fit in the bounded Control page. Its single Store read
/// therefore authorizes the whole result, including the continuation or EOF.
pub(super) fn list_bound(
    router: &Router,
    store: &aw_store::SessionStore,
    context: aw_host::service::CallContext<'_>,
    request: &aw_control::ListTurnsRequest,
    stop: &aw_agent_core::CancellationToken,
) -> Result<aw_control::AgentTurns> {
    if stop.is_cancelled() {
        return Err(Error::Cancelled);
    }
    request.params().map_err(|_| UNAVAILABLE)?;
    if request.agent.as_str() != context.current_agent_ref() {
        return Err(UNAVAILABLE);
    }
    let (live, binding, registration) =
        bound_owner(router, store, context).map_err(|_| UNAVAILABLE)?;
    let page = router
        .root_pages
        .turn_timeline_page(
            store,
            context.caller(),
            &binding,
            None,
            AgentJobListRequest {
                limit: usize::from(request.limit),
                cursor: request.cursor.clone(),
                authority_fingerprint: registration,
            },
            Some(live.owner.bound_peer_scope().4),
            stop,
        )
        .map_err(|e| {
            if matches!(e, Error::Cancelled) {
                e
            } else {
                UNAVAILABLE
            }
        })?;
    let turns = page
        .items
        .into_iter()
        .map(|item| aw_control::TurnRef::new(item.reference).map_err(|_| UNAVAILABLE))
        .collect::<Result<Vec<_>>>()?;
    // Replacement may race the Store read, even with the identical Service.
    live.registration_id().map_err(|_| UNAVAILABLE)?;
    if stop.is_cancelled() {
        return Err(Error::Cancelled);
    }
    Ok(aw_control::AgentTurns {
        agent: request.agent.clone(),
        after: request.cursor.clone(),
        limit: request.limit,
        turns,
        next_cursor: page.next_cursor,
    })
}

struct Draft {
    router: Router,
    target: Option<AgentListHost>,
    caller_writer: Option<u64>,
    request: AgentJobListRequest,
    plan: PreparedTurnTimeline,
}

type Route<'a> = Option<(&'a AgentExecutionBinding, [u8; 32], u64)>;
fn authority<'a>(
    router: &Router,
    ctx: &'a ToolContext,
    target: Option<&'a AgentListHost>,
) -> Result<(&'a AgentExecutionBinding, Route<'a>)> {
    if ctx.scope.is_none() {
        return Err(Error::Denied("Turn timeline requires a journaled caller"));
    }
    let caller = router.children_owner(ctx)?;
    let route = target
        .map(|h| {
            router
                .verify_foreign_writer(ctx, h)
                .map(|w| (h.binding(), h.id(), w))
        })
        .transpose()?;
    Ok((caller, route))
}

pub(super) fn prepare(
    router: &Router,
    ctx: &ToolContext,
    target: Option<&AgentListHost>,
    request: AgentJobListRequest,
    caller_writer: Option<u64>,
) -> Result<Box<dyn TurnListDraft>> {
    let (caller, foreign) = authority(router, ctx, target)?;
    let plan = router.root_pages.prepare_turn_timeline(
        &router.store,
        &ctx.actor,
        caller,
        foreign,
        request.clone(),
        caller_writer,
        &ctx.cancellation,
    )?;
    Ok(Box::new(Draft {
        router: router.clone(),
        target: target.cloned(),
        request,
        plan,
        caller_writer,
    }))
}

impl TurnListDraft for Draft {
    fn row_count(&self) -> usize {
        self.plan.preview().items.len()
    }
    fn has_more(&self) -> bool {
        self.plan.preview().next_cursor.is_some()
    }
    fn row(&self, index: usize) -> Result<(String, &str)> {
        let item = self
            .plan
            .preview()
            .items
            .get(index)
            .ok_or(Error::Protocol("invalid Turn timeline row index"))?;
        use TurnTimelineStatus::{Inherited, Local};
        let state = match item.status {
            Local(TurnStatus::Running) => "running",
            Local(TurnStatus::Interrupted) => "interrupted",
            Local(TurnStatus::Completed) | Inherited(Outcome::Completed) => "completed",
            Local(TurnStatus::Failed) | Inherited(Outcome::Failed) => "failed",
            Local(TurnStatus::Incomplete) | Inherited(Outcome::Incomplete) => "incomplete",
            Local(TurnStatus::Cancelled) | Inherited(Outcome::Cancelled) => "cancelled",
        };
        let mut line = format!("{} turn {state} rev={}", item.reference, item.rev);
        if let Some(fact) = &item.fact {
            write!(
                line,
                " history_fact_id={} inherited={}",
                fact.history_fact_id, fact.inherited
            )
            .expect("String write");
            if let Some(origin) = &fact.provenance {
                write!(
                    line,
                    " provenance={}",
                    serde_json::to_string(origin)
                        .map_err(|_| Error::Protocol("cannot encode Turn attribution"))?
                )
                .expect("String write");
            }
        }
        Ok((line, &item.after_cursor))
    }

    fn finish(self: Box<Self>, ctx: &ToolContext, decision: TurnPageDecision) -> Result<()> {
        let Self {
            router,
            target,
            request,
            plan,
            caller_writer,
        } = *self;
        // All registration/Service callbacks precede this last Store read.
        let (caller, foreign) = authority(&router, ctx, target.as_ref())?;
        let no_fit = matches!(
            decision,
            TurnPageDecision::RowLimit { returned: 0, .. }
                | TurnPageDecision::MarkerLimit { returned: 0 }
        );
        match router.root_pages.finish_turn_timeline(
            &router.store,
            &ctx.actor,
            caller,
            foreign,
            &request,
            caller_writer,
            plan,
            decision,
            &ctx.cancellation,
        ) {
            Ok(_) if !no_fit => Ok(()),
            Err(Error::Limit("no jobs_list prefix fits with continuation")) if no_fit => Ok(()),
            Err(e) => Err(e),
            Ok(_) => Err(Error::Protocol("inconsistent Turn timeline prefix")),
        }
    }
}
