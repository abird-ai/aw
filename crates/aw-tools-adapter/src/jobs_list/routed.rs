//! Original-host metadata reads for foreign Turn and finite Job anchors.
use super::{check_scan, AgentJobRouter, AgentListHost, JobHost, JobRuntime, JobsList, ListAnchor};
use crate::{job_host::FiniteJobProvenance, Error, Result};
use aw_agent_core::{
    control::PeerToolObservation, tool::ToolBindingSnapshot, ToolContext, ToolOutput,
};
use aw_tools::filesystem::job_manager::Snapshot;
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
        Ok(Self::bind(actor, caller_grant, domain))
    }

    // Trusted direct children keep their original cursor bytes. Controlled
    // dispatch must bind the captured incarnation, even without a writer.
    pub(super) fn children(
        ctx: &ToolContext,
        binding: &ToolBindingSnapshot,
        grant: [u8; 32],
    ) -> Result<Self> {
        match ctx.capture_peer_tool_observation(binding)? {
            None => Ok(Self { actor: None, grant }),
            actor => Ok(Self::bind(actor, grant, b"aw-controlled-children-v1\0")),
        }
    }

    fn bind(actor: Option<PeerToolObservation>, caller_grant: [u8; 32], domain: &[u8]) -> Self {
        let mut hash = Sha256::new();
        hash.update(domain);
        hash.update(caller_grant);
        if let Some(actor) = &actor {
            hash.update(actor.fingerprint());
        }
        Self {
            actor,
            grant: hash.finalize().into(),
        }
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

#[derive(Clone)]
pub(super) struct FiniteListHost {
    pub(super) host: Arc<JobHost>,
    pub(super) route: Option<AgentListHost>,
}

impl FiniteListHost {
    pub(super) fn foreign(
        router: &dyn AgentJobRouter,
        ctx: &ToolContext,
        owner: &str,
    ) -> Result<Self> {
        let route = router.foreign_list_host(ctx, owner)?;
        if route.binding().canonical_ref() != owner {
            return Err(Error::Denied("foreign finite owner changed"));
        }
        let host = route.host()?;
        Ok(Self {
            host,
            route: Some(route),
        })
    }

    pub(super) fn retained(
        &self,
        reference: &str,
    ) -> Result<Option<(Snapshot, FiniteJobProvenance)>> {
        let Some(snapshot) = self.host.list_published_job_snapshot(reference)? else {
            return Ok(None);
        };
        Ok(self
            .host
            .list_job_provenance(&snapshot.id)?
            .map(|p| (snapshot, p)))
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
