//! Bridge between the render-only Jobs draft and the Store's consumed proof.
use super::{
    AgentExecutionBinding, AgentJobListRequest, AgentListHost, Error, Outcome, Result, Router,
    ToolContext,
};
use aw_store::{PreparedTurnTimeline, TurnPageDecision, TurnStatus, TurnTimelineStatus};
use aw_tools_adapter::agent_jobs::TurnListDraft;
use std::fmt::Write;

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
