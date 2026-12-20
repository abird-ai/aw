//! Original Store and Service bridge for durable mixed-root listings.
use super::*;
use aw_tools::jobs_list::MixedRoot;
use aw_tools_adapter::agent_jobs::{MixedRootDraft, MixedRootReader};

struct Draft {
    router: Router,
    plan: aw_store::PreparedRootPage,
}

impl MixedRootReader for Router {
    fn prepare(
        &self,
        ctx: &ToolContext,
        request: AgentJobListRequest,
        writer: Option<u64>,
    ) -> Result<Box<dyn MixedRootDraft>> {
        let caller = self.execution_owner(ctx)?;
        let plan = self.root_pages.prepare_root_page(
            &self.store,
            &ctx.actor,
            caller,
            request,
            writer,
            &ctx.cancellation,
        )?;
        Ok(Box::new(Draft {
            router: self.clone(),
            plan,
        }))
    }
}

impl MixedRootDraft for Draft {
    fn row(&self, i: usize) -> Option<MixedRoot<'_>> {
        self.plan.row(i)
    }

    fn agent_status(&self, ctx: &ToolContext, index: usize) -> Result<String> {
        let row = self
            .row(index)
            .filter(|r| r.producer.is_none() && r.after_cursor.is_some())
            .ok_or(Error::Denied("invalid Agent status row"))?;
        let target = self
            .router
            .resolve(ctx, row.reference)?
            .filter(
                |target| matches!(target, Target::Agent { canonical, .. } if canonical == row.reference),
            )
            .ok_or(Error::Denied("mixed Agent status unavailable"))?;
        self.router.snapshot(ctx, &target).map(|(_, row, _)| row)
    }

    fn finish(
        self: Box<Self>,
        ctx: &ToolContext,
        examined: usize,
        hosts: &[AgentListHost],
    ) -> Result<()> {
        let Self { router, plan } = *self;
        let caller = router.execution_owner(ctx)?;
        let mut writers = Vec::with_capacity(hosts.len());
        for h in hosts {
            if ctx.cancellation.is_cancelled() {
                return Err(Error::Cancelled);
            }
            writers.push((h.binding(), router.verify_foreign_writer(ctx, h)?));
        }
        router.root_pages.finish_root_page(
            &router.store,
            &ctx.actor,
            caller,
            plan,
            examined,
            &writers,
            &ctx.cancellation,
        )
    }
}
