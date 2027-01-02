//! Explicit placement of one fresh model-only specialist. No listener
//! fallback, second workspace claim or transfer of a live parent lease.
use super::*;
use crate::resident::{EffectPort, SessionExecutor, WorkerImage, WorkerTool};
use std::sync::Weak;

pub(super) const BRIDGE: &str = "aw.specialist.submit.v1";
const INVALID: Error = Error::Denied("specialist placement unavailable");

pub(super) struct Placement {
    parent: Weak<dyn SessionExecutor>,
    issuer: crate::tool::WeakToolBindingAuthority,
    pub(super) binding: AgentExecutionBinding,
    worker: Mutex<Option<Arc<dyn SessionExecutor>>>,
    check: Box<dyn Fn() -> Result<()> + Send + Sync>,
}

impl Placement {
    pub(super) fn authorize(&self) -> Result<()> {
        catch_unwind(AssertUnwindSafe(|| (self.check)())).map_err(|_| INVALID)?
    }
    fn check(&self, agent: &Agent) -> Result<()> {
        let actual = agent.session_executor().ok_or(INVALID)?;
        if !self.issuer.belongs_to(&agent.binding_authority)
            || !self
                .parent
                .upgrade()
                .is_some_and(|p| Arc::ptr_eq(&p, &actual))
            || agent.journal.is_some()
            || agent.execution_scope.is_some()
            || agent.frozen_harness.is_some()
            || agent.tool_execution_site() != "local"
            || agent.lineage.is_some()
            || agent.needs_reconciliation()
            || agent.persistence_fault
            || !agent.compaction.empty()
        {
            return Err(INVALID);
        }
        actual.check_binding(agent.execution_binding())?;
        self.authorize()
    }
    pub(super) fn bind(&self, parent: &Agent, child: &mut Agent) -> Result<()> {
        self.check(parent)?;
        let executor = self
            .worker
            .lock()
            .map_err(|_| INVALID)?
            .take()
            .ok_or(INVALID)?;
        executor.check_binding(Some(&self.binding))?;
        child.bind_execution_owner(self.binding.clone())?;
        child.set_session_executor(Some(executor));
        Ok(())
    }
}

impl Specialist {
    pub(super) fn placed(&self) -> bool {
        self.placement.is_some()
            || matches!(&self.target, Target::Catalog(items) if items.values().any(|member| member.placement.is_some()))
    }
    pub(super) fn check_parent(&self, agent: &Agent) -> Result<()> {
        if let Target::Catalog(items) = &self.target {
            return items.values().try_for_each(|s| s.check_parent(agent));
        }
        match &self.placement {
            None => agent.direct_specialist_owner(),
            Some(place) => {
                place.check(agent)?;
                if place.worker.lock().map_err(|_| INVALID)?.is_none() {
                    return Err(INVALID);
                }
                Ok(())
            }
        }
    }

    /// Trusted placement owner only. Bind one distinct prepared Session
    /// before registration. The check must be short and nonblocking.
    pub fn in_worker(
        mut self,
        parent: &Agent,
        binding: AgentExecutionBinding,
        executor: Arc<dyn SessionExecutor>,
        check: impl Fn() -> Result<()> + Send + Sync + 'static,
    ) -> Result<Self> {
        let Target::Fresh(recipe) = &self.target else {
            return Err(INVALID);
        };
        let original = parent.session_executor().ok_or(INVALID)?;
        let owner = parent.execution_binding().ok_or(INVALID)?;
        if self.placement.is_some()
            || !recipe.template.tools.tools.is_empty()
            || !recipe.template.hooks.is_empty()
            || recipe.template.release.is_some()
            || recipe.template.round_policy.is_some()
            || recipe.template.revision_policy.is_some()
            || owner.session_id() == binding.session_id()
            || owner.canonical_ref() == binding.canonical_ref()
            || Arc::ptr_eq(&original, &executor)
            || original.resource_domain() != executor.resource_domain()
        {
            return Err(INVALID);
        }
        self.check(&parent.default_selection()?)?;
        executor.check_binding(Some(&binding))?;
        self.placement = Some(Arc::new(Placement {
            parent: Arc::downgrade(&original),
            issuer: parent.binding_authority.downgrade(),
            binding,
            worker: Mutex::new(Some(executor)),
            check: Box::new(check),
        }));
        self.check_parent(parent)?;
        Ok(self)
    }
}

/// Opt in a worker image to the ordinary owner effect port for specialists.
/// No child identity, access, credentials or projection travels to this Tool.
pub struct WithSpecialists<I>(pub I);
impl<I: WorkerImage> WorkerImage for WithSpecialists<I> {
    fn tool(&self, definition: &WorkerTool, port: Arc<dyn EffectPort>) -> Result<Arc<dyn Tool>> {
        if definition.implementation != BRIDGE {
            return self.0.tool(definition, port);
        }
        if definition.mcp_source.is_some()
            || definition.spec.effect != ToolEffect::Process
            || !definition.config.is_null()
        {
            return Err(INVALID);
        }
        Ok(Arc::new(Submit {
            spec: definition.spec.clone(),
            port,
        }))
    }
}
struct Submit {
    spec: ToolSpec,
    port: Arc<dyn EffectPort>,
}
impl Tool for Submit {
    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }
    fn validate(&self, args: &Value) -> Result<()> {
        // The owner validates the original and effective schema and binds the
        // mapper. This bridge can only request that already prepared call.
        if args.is_object() {
            Ok(())
        } else {
            Err(ARGUMENTS)
        }
    }
    fn execute<'a>(&'a self, ctx: ToolContext, arguments: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            ctx.check_cancellation()?;
            self.validate(arguments)?;
            if !self
                .port
                .request(&ctx.call_id, &Value::Null)
                .await?
                .is_null()
            {
                return Err(INVALID);
            }
            Ok(ToolOutput::text("received"))
        })
    }
}
