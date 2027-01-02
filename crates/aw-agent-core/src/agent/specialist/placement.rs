//! Explicit placement of fresh specialist trees. No listener
//! fallback, second workspace claim or transfer of a live parent lease.
use super::*;
use crate::resident::{EffectPort, SessionExecutor, WorkerImage, WorkerTool};
use std::sync::Weak;

pub(super) const BRIDGE: &str = "aw.specialist.submit.v1";
const INVALID: Error = Error::Denied("specialist placement unavailable");

enum Reservation {
    Lane(Arc<dyn SessionExecutor>),
    Tree(Box<Agent>),
}

type Supply = dyn Fn() -> Result<(AgentExecutionBinding, Arc<dyn SessionExecutor>)> + Send + Sync;

pub(super) struct Placement {
    parent: Weak<dyn SessionExecutor>,
    issuer: crate::tool::WeakToolBindingAuthority,
    pub(super) binding: AgentExecutionBinding,
    reservation: Mutex<Option<Reservation>>,
    children: Vec<Arc<Placement>>,
    check: Arc<dyn Fn() -> Result<()> + Send + Sync>,
    supply: Option<Box<Supply>>,
}

impl Placement {
    pub(super) fn authorize(&self) -> Result<()> {
        catch_unwind(AssertUnwindSafe(|| (self.check)())).map_err(|_| INVALID)??;
        self.children.iter().try_for_each(|child| child.authorize())
    }
    // A spent branch retains disclosure checks, not its unused worker slots.
    fn release_children(&self) {
        for child in &self.children {
            let unused = lock(&child.reservation).take();
            if unused.is_some() {
                child.release_children();
            }
        }
    }
    // Repeated Session IDs or aliases on one path would wait on an ancestor.
    // Siblings may use independent groups, never another ancestor's lane.
    fn check_path(&self, ancestor: &AgentExecutionBinding, depth: usize) -> Result<()> {
        if depth > MAX_DEPTH || self.binding.conflicts_with(ancestor) {
            return Err(INVALID);
        }
        self.children
            .iter()
            .try_for_each(|child| child.check_path(ancestor, depth + 1))
    }
    fn check(&self, agent: &Agent) -> Result<()> {
        let actual = agent.session_executor().ok_or(INVALID)?;
        if !self.issuer.belongs_to(&agent.binding_authority)
            || !self
                .parent
                .upgrade()
                .is_some_and(|p| Arc::ptr_eq(&p, &actual))
            || agent.lineage.as_ref().is_some_and(|node| {
                node.placement
                    .as_ref()
                    .is_none_or(|p| Some(&p.binding) != agent.execution_binding())
            })
        {
            return Err(INVALID);
        }
        agent.require_specialist_owner()?;
        actual.check_binding(agent.execution_binding())?;
        self.authorize()
    }
    fn validate_lane(&self, parent: &Agent, executor: &Arc<dyn SessionExecutor>) -> Result<()> {
        let original = parent.session_executor().ok_or(INVALID)?;
        if Arc::ptr_eq(&original, executor)
            || original.resource_domain() != executor.resource_domain()
        {
            return Err(INVALID);
        }
        executor.check_binding(Some(&self.binding))?;
        self.check_path(parent.execution_binding().ok_or(INVALID)?, 1)?;
        self.check(parent)
    }
    fn replenish(&self, parent: &Agent, supply: &Supply) -> Result<Arc<Self>> {
        // Only a trusted, nonblocking identity reservation. Never call the
        // supplier at disclosure, during retry, or under a reservation lock.
        let (binding, executor) = catch_unwind(AssertUnwindSafe(supply)).map_err(|_| INVALID)??;
        if self.binding.conflicts_with(&binding) {
            return Err(INVALID);
        }
        let place = Arc::new(Self {
            parent: self.parent.clone(),
            issuer: self.issuer.clone(),
            binding,
            reservation: Mutex::new(Some(Reservation::Lane(executor.clone()))),
            children: Vec::new(),
            check: self.check.clone(),
            supply: None,
        });
        place.validate_lane(parent, &executor)?;
        Ok(place)
    }
    pub(super) fn claim(&self, parent: &Agent, recipe: &Recipe) -> Result<Agent> {
        self.check(parent)?;
        let slot = self
            .reservation
            .lock()
            .map_err(|_| INVALID)?
            .take()
            .ok_or(INVALID)?;
        let child = match slot {
            Reservation::Lane(executor) => {
                let mut child = recipe.fresh()?;
                child.bind_execution_owner(self.binding.clone())?;
                child.set_session_executor(Some(executor));
                child
            }
            Reservation::Tree(child) => *child,
        };
        child
            .session_executor()
            .ok_or(INVALID)?
            .check_binding(Some(&self.binding))?;
        Ok(child)
    }
}

impl Drop for Lineage {
    fn drop(&mut self) {
        if let Some(place) = &self.placement {
            place.release_children();
        }
    }
}

impl Agent {
    fn check_worker_definition(&self) -> Result<()> {
        if !self.hooks.is_empty()
            || self.release.is_some()
            || self.round_policy.is_some()
            || self.revision_policy.is_some()
        {
            return Err(INVALID);
        }
        Ok(())
    }

    /// Consume an unused, independently granted worker Agent as a one-shot
    /// specialist. Only other explicitly placed specialists may be installed.
    /// The host must verify the group, parent and child grant before entry.
    pub fn into_worker_tool(
        mut self,
        parent: &Agent,
        name: &str,
        description: &str,
        check: impl Fn() -> Result<()> + Send + Sync + 'static,
    ) -> Result<Specialist> {
        self.require_specialist_owner()?;
        self.check_worker_definition()?;
        if self.next_turn_id() != 1
            || !self.turns().is_empty()
            || !matches!(self.residence, resident::Slot::Idle)
            || self.tools.specialists == 0
        {
            return Err(INVALID);
        }
        let recipe = self.specialist_recipe()?;
        let mut children = Vec::new();
        for registration in self.tools.tools.values() {
            let member = downcast(registration.tool.as_ref()).ok_or(INVALID)?;
            if !registration.source.is_trusted_host() || !member.placed() {
                return Err(INVALID);
            }
            member.check(&recipe.selection)?;
            member.check_parent(&self)?;
            member.collect_placements(&mut children);
        }
        // Nested plans must prove the full path before disclosure.
        if children.iter().any(|child| child.supply.is_some()) {
            return Err(INVALID);
        }
        let binding = self.execution_binding().ok_or(INVALID)?.clone();
        self.events = None;
        self.delegation_events = None;
        let offer = Specialist::task(name, description, Target::Fresh(Arc::new(recipe)))?;
        offer.reserve(
            parent,
            binding,
            Reservation::Tree(Box::new(self)),
            children,
            check,
            None,
        )
    }
}

impl Specialist {
    fn collect_placements(&self, children: &mut Vec<Arc<Placement>>) {
        if let Target::Catalog(items) = &self.target {
            for member in items.values() {
                member.collect_placements(children);
            }
        } else {
            children.extend(self.placements.iter().cloned());
        }
    }

    pub(super) fn placed(&self) -> bool {
        !self.placements.is_empty()
            || matches!(&self.target, Target::Catalog(items) if items.values().any(|member| !member.placements.is_empty()))
    }
    pub(super) fn check_parent(&self, agent: &Agent) -> Result<()> {
        if let Target::Catalog(items) = &self.target {
            return items.values().try_for_each(|s| s.check_parent(agent));
        }
        if self.placements.is_empty() {
            return agent.direct_specialist_owner();
        }
        for place in &self.placements {
            place.check(agent)?;
            if place.supply.is_some() || place.reservation.lock().map_err(|_| INVALID)?.is_some() {
                return Ok(());
            }
        }
        Err(INVALID)
    }

    // Pin before accepting the batch. A concurrent consumer may exhaust this
    // exact reservation, but cannot redirect an accepted call to the next one.
    pub(super) fn next_placement(
        &self,
        agent: &Agent,
        available: impl Fn(&AgentExecutionBinding) -> bool,
    ) -> Result<Option<Arc<Placement>>> {
        if self.placements.is_empty() {
            agent.direct_specialist_owner()?;
            return Ok(None);
        }
        for place in &self.placements {
            place.check(agent)?;
            if place.reservation.lock().map_err(|_| INVALID)?.is_some() && available(&place.binding)
            {
                return Ok(Some(place.clone()));
            }
            if let Some(supply) = &place.supply {
                let next = place.replenish(agent, supply.as_ref())?;
                if !available(&next.binding) {
                    return Err(INVALID);
                }
                return Ok(Some(next));
            }
        }
        Err(INVALID)
    }

    /// Install one model-only worker and its trusted, nonblocking supplier
    /// together. Each extra lane must represent a fresh private Session under
    /// the same placement grant. Never launch workers or perform I/O here.
    pub fn in_workers(
        self,
        parent: &Agent,
        first: AgentExecutionBinding,
        executor: Arc<dyn SessionExecutor>,
        check: impl Fn() -> Result<()> + Send + Sync + 'static,
        supply: impl Fn() -> Result<(AgentExecutionBinding, Arc<dyn SessionExecutor>)>
            + Send
            + Sync
            + 'static,
    ) -> Result<Self> {
        if !self.placements.is_empty() {
            return Err(INVALID);
        }
        self.reserve(
            parent,
            first,
            Reservation::Lane(executor),
            Vec::new(),
            check,
            Some(Box::new(supply)),
        )
    }

    /// Append a distinct prepared Session before registration. Calls consume
    /// reservations in order, with no fallback on denial or worker failure.
    /// The trusted owner's check must be short and nonblocking.
    pub fn in_worker(
        self,
        parent: &Agent,
        binding: AgentExecutionBinding,
        executor: Arc<dyn SessionExecutor>,
        check: impl Fn() -> Result<()> + Send + Sync + 'static,
    ) -> Result<Self> {
        self.reserve(
            parent,
            binding,
            Reservation::Lane(executor),
            Vec::new(),
            check,
            None,
        )
    }

    fn reserve(
        mut self,
        parent: &Agent,
        binding: AgentExecutionBinding,
        slot: Reservation,
        children: Vec<Arc<Placement>>,
        check: impl Fn() -> Result<()> + Send + Sync + 'static,
        supply: Option<Box<Supply>>,
    ) -> Result<Self> {
        let executor = match &slot {
            Reservation::Lane(executor) => {
                let Target::Fresh(recipe) = &self.target else {
                    return Err(INVALID);
                };
                let template = recipe.template.as_ref().ok_or(INVALID)?;
                template.check_worker_definition()?;
                if !template.tools.tools.is_empty() {
                    return Err(INVALID);
                }
                executor.clone()
            }
            Reservation::Tree(child) => child.session_executor().ok_or(INVALID)?,
        };
        let original = parent.session_executor().ok_or(INVALID)?;
        if self.placements.len() >= crate::tool::MAX_TOOL_CALLS_PER_ROUND
            || self
                .placements
                .iter()
                .any(|p| p.supply.is_some() || p.binding.conflicts_with(&binding))
        {
            return Err(INVALID);
        }
        self.check(&parent.default_selection()?)?;
        let place = Arc::new(Placement {
            parent: Arc::downgrade(&original),
            issuer: parent.binding_authority.downgrade(),
            binding,
            reservation: Mutex::new(Some(slot)),
            children,
            check: Arc::new(check),
            supply,
        });
        place.validate_lane(parent, &executor)?;
        if !self.placements.is_empty() {
            self.check_parent(parent)?;
        }
        self.placements.push(place);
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
