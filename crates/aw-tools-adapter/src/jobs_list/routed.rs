//! Original-host metadata reads for foreign Turn and finite Job anchors.
use super::{
    check_scan, on_store_worker, AgentJobRouter, AgentListHost, JobHost, JobRuntime, JobsList,
    ListAnchor, OwnerListing,
};
use crate::{Error, Result};
use aw_agent_core::{
    control::PeerToolObservation, tool::ToolBindingSnapshot, ToolContext, ToolOutput,
};
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// Exact caller evidence, retained across both Store reads.
pub(super) struct ListObserver {
    actor: Option<PeerToolObservation>,
    pub(super) grant: [u8; 32],
}

impl ListObserver {
    pub(super) fn capture(
        ctx: &ToolContext,
        binding: &ToolBindingSnapshot,
        caller_grant: [u8; 32],
        domain: &[u8],
    ) -> Result<Self> {
        let actor = ctx.capture_peer_tool_observation(binding)?;
        let mut hash = Sha256::new();
        hash.update(domain);
        hash.update(caller_grant);
        if let Some(actor) = &actor {
            hash.update(actor.fingerprint());
        }
        Ok(Self {
            actor,
            grant: hash.finalize().into(),
        })
    }

    pub(super) fn writer(&self) -> Option<u64> {
        self.actor
            .as_ref()
            .and_then(PeerToolObservation::writer_epoch)
    }

    pub(super) fn check_current(&self) -> Result<()> {
        self.actor
            .as_ref()
            .map_or(Ok(()), PeerToolObservation::check_current)
    }
}

/// Route and observer are metadata evidence, never a target ToolContext or grant.
pub(super) struct ForeignRead {
    pub(super) route: AgentListHost,
    pub(super) host: Arc<JobHost>,
    pub(super) observer: ListObserver,
}

impl ForeignRead {
    pub(super) fn capture(
        router: &dyn AgentJobRouter,
        ctx: &ToolContext,
        target: &str,
        binding: &ToolBindingSnapshot,
        caller_grant: [u8; 32],
        domain: &[u8],
    ) -> Result<Self> {
        let observer = ListObserver::capture(ctx, binding, caller_grant, domain)?;
        check_scan(ctx)?;
        let route = router.foreign_list_host(ctx, target)?;
        if route.binding().canonical_ref() != target {
            return Err(Error::Denied("foreign child route changed"));
        }
        check_scan(ctx)?;
        let host = route.host()?;
        Ok(Self {
            route,
            host,
            observer,
        })
    }

    pub(super) fn check_current(
        &self,
        router: &dyn AgentJobRouter,
        ctx: &ToolContext,
    ) -> Result<()> {
        router.check_foreign_list_host(ctx, &self.route)?;
        self.route.check()?;
        self.observer.check_current()
    }
}

impl JobRuntime {
    /// A local Turn, or an exact canonical Turn on another visible registered Agent.
    /// The original history owner proves execution or inherited membership.
    pub async fn list_turn_children_routed(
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
        self.list_owner_children_with_host(ctx, &host, anchor, page)
            .await
    }
}

impl OwnerListing<'_> {
    pub(super) async fn list_foreign_turn(&self, target: String, turn: u64) -> Result<ToolOutput> {
        let binding = self.read.binding().clone();
        let mut plan = self.plan.clone();
        let (live, proof, output) = self
            .read
            .observe(on_store_worker(
                &self.router,
                self.ctx,
                move |router, ctx| {
                    let live = Arc::new(ForeignRead::capture(
                        router,
                        ctx,
                        &target,
                        &binding,
                        plan.query.authority_fingerprint,
                        b"aw-foreign-turn-observer-v1\0",
                    )?);
                    plan.query.authority_fingerprint = live.observer.grant;
                    let result = router.foreign_turn_children_page(
                        ctx,
                        &live.route,
                        turn,
                        plan.query.clone(),
                        live.observer.writer(),
                    )?;
                    // Even projection errors (e.g. an oversized singleton) can disclose
                    // membership. Hold them until both the Turn and observer pass again.
                    let output = plan
                        .project(ctx, &result, &live.host, Some(&live.route), |p| {
                            check_scan(ctx)?;
                            router.foreign_finite_scope(ctx, &live.route, p, live.observer.grant)
                        })
                        .and_then(|(output, _)| output.finish(result.page.next_cursor.is_some()));
                    Ok((live, result.proof, output))
                },
            ))
            .await?;
        if !self
            .runtime
            .list_router_slot()
            .matches(self.router_epoch, &self.router)?
        {
            return Err(Error::Denied("Turn child listing authority changed"));
        }
        let captured = live.clone();
        let current = self
            .read
            .wait(on_store_worker(
                &self.router,
                self.ctx,
                move |router, ctx| {
                    router.foreign_turn_children_scope(
                        ctx,
                        &captured.route,
                        turn,
                        captured.observer.grant,
                        captured.observer.writer(),
                    )
                },
            ))
            .await?;
        if current != proof {
            return Err(Error::Denied("Turn child listing authority changed"));
        }
        live.check_current(self.router.as_ref(), self.ctx)?;
        if !self
            .runtime
            .list_router_slot()
            .matches(self.router_epoch, &self.router)?
        {
            return Err(Error::Denied("Turn child listing authority changed"));
        }
        self.read.check_current()?;
        output
    }
}
