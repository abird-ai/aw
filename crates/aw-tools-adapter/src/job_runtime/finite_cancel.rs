use super::*;
use crate::job_host::{FiniteCancelIntent, FiniteJobProvenance};
use aw_agent_core::{control::AgentSessionController, PrincipalId, ToolEffect, ToolSource};
use aw_control::FiniteRef;

const UNAVAILABLE: Error = Error::Denied("finite Job cancellation is unavailable");

/// The original publisher's exact jobs_cancel binding, held for one host call.
pub struct FiniteCancelGrant<'a> {
    route: &'a AgentListHost,
    runtime: Arc<JobRuntime>,
    actor: &'a PrincipalId,
    binding: ToolBindingSnapshot,
}

impl AgentListHost {
    pub fn finite_cancel_grant<'a>(
        &'a self,
        authority: &ToolBindingAuthority,
        actor: &'a PrincipalId,
        site: &str,
    ) -> Result<FiniteCancelGrant<'a>> {
        self.require_original_tools(authority)?;
        self.check()?;
        let runtime = self.runtime()?;
        let binding = authority.permitted_binding(actor, "jobs_cancel")?;
        if binding.source != ToolSource::trusted_host()
            || binding.effect != ToolEffect::Control
            || binding.claim_route.is_some()
            || binding.execution_site != site
        {
            return Err(UNAVAILABLE);
        }
        Ok(FiniteCancelGrant {
            route: self,
            runtime,
            actor,
            binding,
        })
    }
}

impl FiniteCancelGrant<'_> {
    /// Authenticate the immutable publication before entering the original Actor
    /// and ToolPolicy fences. The caller records the operation at its Store and
    /// applies the native intent only while its writer and Control ACL are current.
    pub fn cancel<T>(
        self,
        reference: &FiniteRef,
        controller: &AgentSessionController,
        verify: impl FnOnce(&FiniteJobProvenance) -> Result<()>,
        record: impl FnOnce(FiniteCancelIntent<'_>) -> Result<T>,
    ) -> Result<T> {
        if reference.is_node() {
            return Err(UNAVAILABLE);
        }
        let target = reference.as_str();
        let (_, id) = target.rsplit_once("/j:").ok_or(UNAVAILABLE)?;
        let host = self.route.host()?;
        let provenance = host.finite_job_provenance(id).map_err(|_| UNAVAILABLE)?;
        if provenance.canonical_job_ref != target
            || provenance.initiating_actor != self.actor.as_str()
        {
            return Err(UNAVAILABLE);
        }
        verify(&provenance)?;

        self.runtime
            .authority
            .with_revalidated_binding(self.actor, &self.binding, || {
                controller.with_bound_tool_commit(
                    self.actor,
                    self.route.binding(),
                    &self.binding,
                    || self.with_intent(&host, target, id, record),
                )
            })
    }

    fn with_intent<T>(
        &self,
        host: &JobHost,
        target: &str,
        id: &str,
        record: impl FnOnce(FiniteCancelIntent<'_>) -> Result<T>,
    ) -> Result<T> {
        let router = self.route.router.upgrade().ok_or(UNAVAILABLE)?;
        let _registration = self.route.registration.try_current()?;
        let state = self.runtime.try_state()?;
        self.route.check_namespace(&state)?;
        let _router = self
            .runtime
            .agent_jobs
            .try_registration_guard(self.route.epoch, &router)?;
        if !host.is_list_publication(self.route.binding(), self.route.epoch, target)? {
            return Err(UNAVAILABLE);
        }
        host.with_cancel_intent(id, state.runners.get(id), record)
    }
}
