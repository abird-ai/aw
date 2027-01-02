//! A direct, same-account specialist. Construction snapshots configuration;
//! the original Agent dispatcher supplies the only executable entry point.
mod background;
mod catalog;
mod progress;
pub use catalog::Agents;
pub use progress::{DelegationProgress, DelegationStage};
mod placement;
use super::*;
use crate::tool::{CapturedToolGrant, ToolBindingAuthority};
use background::Background;
pub use background::{AcceptedInput, BackgroundInput, SubmissionRef};
use placement::Placement;
pub use placement::WithSpecialists;
use serde_json::{json, Value};
use std::{
    any::Any,
    collections::BTreeMap,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::Mutex,
};

const MAX_DEPTH: usize = 4;
const UNAVAILABLE: Error = Error::Denied("specialist requires the original direct local authority");
const ARGUMENTS: Error = Error::Protocol("invalid specialist arguments");

/// Host-only factual evidence, never part of a model result or durable Turn.
/// Parent indexes address this same root Turn's delegation slice.
#[derive(Debug)]
pub struct Delegation {
    pub parent: Option<usize>,
    pub call_id: String,
    /// Exact in-memory worker Session, never a grant or a replay ticket.
    pub worker: Option<AgentExecutionBinding>,
    /// Local to this invocation. Use the root Turn and slot for correlation.
    pub child_turn: Option<u64>,
    /// An independently owned submission, not an execution outcome.
    pub submission: Option<SubmissionRef>,
    pub specialist: String,
    /// None if the child was abandoned or could not settle.
    pub outcome: Option<Outcome>,
    pub invocations: Vec<InvocationRecord>,
    /// Entered the provider but lost the future before a receipt. Dispatch
    /// and usage are unknown; this is never permission to retry.
    pub unsettled: Option<crate::InvocationContext>,
}

// This is an additional aggregate ceiling; every child also passes its own
// ordinary TurnMachine limits. No capacity returns on timeout or refusal.
#[derive(Default, Clone, Copy)]
struct Budget {
    attempts: u32,
    calls: u32,
}
impl Budget {
    fn of(agent: &Agent) -> Self {
        Self {
            attempts: agent
                .tool_policy
                .max_model_rounds
                .saturating_mul(1 + u32::from(agent.options.retry.pre_dispatch_retries))
                .min(crate::MAX_PROVIDER_ATTEMPTS_PER_TURN),
            calls: agent.tool_policy.max_tool_calls,
        }
    }
    // Specialist Process calls are serial barriers. A subtree can spend
    // only the unreserved part of the remaining counters, never the
    // headroom protected by any ancestor's narrower policy.
    fn reserve(self, parent: Option<&Lineage>, child: &Agent) -> Self {
        let prior = parent.map(|node| node.reserve).unwrap_or_default();
        let bound = Self::of(child);
        Self {
            attempts: prior
                .attempts
                .max(self.attempts.saturating_sub(bound.attempts)),
            calls: prior.calls.max(self.calls.saturating_sub(bound.calls)),
        }
    }
}
pub(super) struct Family {
    root_turn: u64,
    progress: Option<broadcast::Sender<DelegationProgress>>,
    remaining: Budget,
    receipts: Vec<Delegation>,
}
pub(super) type Ledger = Arc<Mutex<Family>>;
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
impl Family {
    pub(super) fn open(
        agent: &Agent,
        selection: &ProviderSelection,
        managed: bool,
    ) -> Result<Option<Ledger>> {
        agent.check_ancestry()?;
        if agent.tools.specialists == 0 {
            return Ok(agent.lineage.as_ref().map(|p| p.ledger.clone()));
        }
        let mut any = false;
        for registered in agent.tools.tools.values() {
            if let Some(s) = downcast(registered.tool.as_ref()) {
                if !agent.tools.allows(
                    &selection.identity().actor,
                    &agent.tool_policy,
                    &registered.spec.name,
                ) {
                    continue;
                }
                if !registered.source.is_trusted_host() || managed {
                    return Err(UNAVAILABLE);
                }
                s.check_parent(agent)?;
                s.check(selection)?;
                any = true;
            }
        }
        if let Some(parent) = &agent.lineage {
            return Ok(Some(parent.ledger.clone()));
        }
        Ok(any.then(|| {
            Arc::new(Mutex::new(Self {
                root_turn: agent.conversation.next_turn_id(),
                progress: agent.delegation_events.clone(),
                remaining: Budget::of(agent),
                receipts: Vec::new(),
            }))
        }))
    }
    pub(super) fn attempt(ledger: &Ledger, node: Option<&Lineage>) -> Result<()> {
        let mut family = lock(ledger);
        if family.remaining.attempts <= node.map_or(0, |n| n.reserve.attempts) {
            return Err(Error::Limit("specialist tree attempt budget exhausted"));
        }
        family.remaining.attempts -= 1;
        Ok(())
    }
    pub(super) fn group(ledger: &Ledger, node: Option<&Lineage>, count: usize) -> Result<()> {
        let mut family = lock(ledger);
        let available = family
            .remaining
            .calls
            .saturating_sub(node.map_or(0, |n| n.reserve.calls));
        if count > available as usize {
            return Err(Error::Limit("specialist tree call budget exhausted"));
        }
        family.remaining.calls -= count as u32;
        Ok(())
    }
    pub(super) fn finish(ledger: Option<Ledger>, root: bool) -> Vec<Delegation> {
        if let (true, Some(ledger)) = (root, ledger) {
            std::mem::take(&mut lock(&ledger).receipts)
        } else {
            Vec::new()
        }
    }
}
pub(super) struct Lineage {
    parent: Option<Arc<Lineage>>,
    ledger: Ledger,
    slot: usize,
    reserve: Budget,
    recipe: Arc<Recipe>,
    placement: Option<Arc<Placement>>,
    authority: ToolBindingAuthority,
    grant: CapturedToolGrant,
    cancellation: CancellationToken,
    depth: usize,
}
impl Lineage {
    fn check(&self) -> Result<()> {
        let mut current = Some(self);
        while let Some(node) = current {
            if node.cancellation.is_cancelled() {
                return Err(Error::Cancelled);
            }
            if let Some(place) = &node.placement {
                place.authorize()?;
            }
            node.recipe.check_grants()?;
            node.grant
                .with_revalidated_binding(&node.authority, node.grant.actor(), || Ok(()))?;
            current = node.parent.as_deref();
        }
        Ok(())
    }
    pub(super) fn entered(&self, context: &crate::InvocationContext) {
        let mut family = lock(&self.ledger);
        let receipt = &mut family.receipts[self.slot];
        receipt.child_turn = Some(context.turn_id);
        receipt.unsettled = Some(context.clone());
        family.publish(
            self.slot,
            DelegationStage::Invoking {
                ordinal: context.ordinal,
            },
        );
    }
    pub(super) fn record(&self, record: &InvocationRecord) {
        let mut family = lock(&self.ledger);
        let receipt = &mut family.receipts[self.slot];
        receipt.unsettled = None;
        receipt.invocations.push(record.clone());
    }
}
type Mapper = dyn Fn(&Value) -> Result<Input> + Send + Sync;
type Projection = dyn Fn(&crate::Turn) -> Result<ToolOutput> + Send + Sync;
struct Recipe {
    // A prepared subtree moves its Agent into the one-use reservation.
    // Never manufacture fresh identities from private child registrations.
    template: Option<Agent>,
    authority: ToolBindingAuthority,
    selection: ProviderSelection,
    grants: Vec<CapturedToolGrant>,
}
impl Recipe {
    fn fresh(&self) -> Result<Agent> {
        self.template
            .as_ref()
            .ok_or(UNAVAILABLE)?
            .fresh_execution_identity()
    }
    fn check_grants(&self) -> Result<()> {
        for grant in &self.grants {
            grant.with_revalidated_binding(
                &self.authority,
                &self.selection.identity().actor,
                || Ok(()),
            )?;
        }
        Ok(())
    }
}
#[derive(Clone)]
enum Target {
    Fresh(Arc<Recipe>),
    Background(Arc<Background>),
    Catalog(Arc<BTreeMap<String, Specialist>>),
}

/// An immutable Process capability. Registering or listing it grants nothing.
#[derive(Clone)]
pub struct Specialist {
    spec: ToolSpec,
    target: Target,
    placements: Vec<Arc<Placement>>,
    input: Option<Arc<Mapper>>,
    #[cfg(feature = "structured-output")]
    arguments: Option<OutputSchema>,
    #[cfg(feature = "structured-output")]
    schema: Option<OutputSchema>,
    project: Option<Arc<Projection>>,
}

impl Agent {
    pub(crate) fn check_ancestry(&self) -> Result<()> {
        if let Some(lineage) = &self.lineage {
            lineage.check()?
        }
        Ok(())
    }
    /// Recheck after transport setup, including placement and descendant
    /// authority. A consumed one-shot can still have a result in history.
    pub(super) fn check_specialist_disclosure(&self, name: &str) -> Result<()> {
        if let Some(s) = self.tools.get(name).and_then(|r| downcast(r.tool.as_ref())) {
            s.check_disclosure()?;
        }
        Ok(())
    }
    fn require_specialist_owner(&self) -> Result<()> {
        if self.is_journaled()
            || self.execution_scope.is_some()
            || self.frozen_harness.is_some()
            || !self.compaction.empty()
            || self.tool_execution_site() != "local"
            || self.needs_reconciliation()
            || self.persistence_fault
        {
            return Err(UNAVAILABLE);
        }
        Ok(())
    }
    fn direct_specialist_owner(&self) -> Result<()> {
        if self.executor.is_some() || self.execution_binding.is_some() {
            return Err(UNAVAILABLE);
        }
        self.require_specialist_owner()
    }
    /// Make a reusable local definition without inheriting a live Session,
    /// subscriber, transcript or private continuation. Each call gets a fresh Turn.
    pub fn as_tool(&self, name: &str, description: &str) -> Result<Specialist> {
        self.direct_specialist_owner()?;
        if self.tools.tools.values().any(|t| {
            !t.source.is_trusted_host()
                || (downcast(t.tool.as_ref()).is_none()
                    && !(t.spec.effect == ToolEffect::Read
                        && t.tool.reusable_read()
                        && t.tool.native_approval().is_none()
                        && t.tool.claim_route().is_none()
                        && t.tool.read_component().is_none()))
        }) {
            return Err(Error::Unavailable(
                "specialist requires shareable local definitions",
            ));
        }
        let mut recipe = self.specialist_recipe()?;
        let mut template = self.fresh_execution_identity()?;
        template.events = None;
        recipe.template = Some(template);
        Specialist::task(name, description, Target::Fresh(Arc::new(recipe)))
    }

    fn specialist_recipe(&self) -> Result<Recipe> {
        if self.lineage.is_some()
            || self.context_program.is_some()
            || !self.context_blocks().is_empty()
            || !self.scope_lifecycles.is_empty()
            || !self.tool_policy_lifecycles.is_empty()
        {
            return Err(UNAVAILABLE);
        }
        let selection = self.default_selection()?;
        selection.revalidate()?;
        if selection.provider().delegated_binding().is_some() {
            return Err(UNAVAILABLE);
        }
        let grants = self.capture_tool_grants(&selection.identity().actor, &self.tool_specs())?;
        Ok(Recipe {
            template: None,
            authority: self.binding_authority.clone(),
            grants,
            selection,
        })
    }
}

fn downcast(tool: &dyn Tool) -> Option<&Specialist> {
    (tool as &dyn Any).downcast_ref()
}
fn plain_task(args: &Value, fields: usize) -> Result<&str> {
    let obj = args
        .as_object()
        .filter(|a| a.len() == fields)
        .ok_or(ARGUMENTS)?;
    obj.get("task")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty() && s.len() <= crate::limits::MAX_PROMPT_BYTES)
        .ok_or(ARGUMENTS)
}
impl Specialist {
    fn task(name: &str, description: &str, target: Target) -> Result<Self> {
        Self::new(
            name,
            description,
            target,
            json!({
                "type":"object","properties":{"task":{"type":"string","minLength":1}},
                "required":["task"],"additionalProperties":false
            }),
        )
    }
    fn new(name: &str, description: &str, target: Target, parameters: Value) -> Result<Self> {
        if name.is_empty()
            || name.len() > 64
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
            || description.trim().is_empty()
            || description.len() > 8192
            || matches!(name, "bash" | "pwsh" | "powershell")
        {
            return Err(Error::Config(
                "invalid specialist name or public description".into(),
            ));
        }
        Ok(Self {
            spec: ToolSpec {
                name: name.into(),
                description: description.into(),
                parameters,
                effect: ToolEffect::Process,
            },
            target,
            placements: Vec::new(),
            input: None,
            #[cfg(feature = "structured-output")]
            arguments: None,
            project: None,
            #[cfg(feature = "structured-output")]
            schema: None,
        })
    }
    fn check_disclosure(&self) -> Result<()> {
        for place in &self.placements {
            place.authorize()?;
        }
        match &self.target {
            Target::Fresh(recipe) => recipe.check_grants(),
            Target::Background(_) => Ok(()),
            Target::Catalog(agents) => agents.values().try_for_each(Self::check_disclosure),
        }
    }
    fn check(&self, selected: &ProviderSelection) -> Result<()> {
        match &self.target {
            Target::Fresh(recipe) => {
                if !selected.same_selection(&recipe.selection) {
                    return Err(UNAVAILABLE);
                }
                recipe.check_grants()?;
                // Reject an unsupported child contract before spending the
                // parent's first attempt, and again at batch preflight. Never
                // run a child hook or manufacture a prompt to check an offer.
                #[cfg(feature = "structured-output")]
                if let Some(schema) = &self.schema {
                    let checks = selected.preflight_turn_options(&TurnOptions {
                        output_schema: Some(schema.clone()),
                        ..Default::default()
                    })?;
                    // Dynamic filters can withhold every Tool. Only the child
                    // drive knows its actual declarations and history then.
                    if !recipe.grants.is_empty()
                        && recipe.template.as_ref().is_none_or(|child| {
                            child.turn_hooks().is_empty() && child.round_policy.is_none()
                        })
                    {
                        checks.require_declarations(selected)?;
                    }
                    return Ok(());
                }
                recipe.selection.revalidate()
            }
            Target::Background(send) => send.check(selected),
            Target::Catalog(agents) => agents.values().try_for_each(|s| s.check(selected)),
        }
    }
    fn resolve<'a>(&'a self, args: &Value) -> Result<(&'a Self, String)> {
        let (specialist, input) = match &self.target {
            Target::Catalog(items) => {
                let name = args.get("agent").and_then(Value::as_str).ok_or(ARGUMENTS)?;
                let member = items.get(name).ok_or(ARGUMENTS)?;
                (member, Input::follow_up(plain_task(args, 2)?))
            }
            Target::Fresh(_) | Target::Background(_) => {
                let input = match &self.input {
                    None => Input::follow_up(plain_task(args, 1)?),
                    Some(map) => catch_unwind(AssertUnwindSafe(|| map(args)))
                        .map_err(|_| ARGUMENTS)?
                        .map_err(|_| ARGUMENTS)?,
                };
                (self, input)
            }
        };
        let (intent, text) = input.into_text()?;
        if !matches!(intent, Intent::Followup { after: None })
            || text.trim().is_empty()
            || text.len() > crate::limits::MAX_PROMPT_BYTES
        {
            return Err(ARGUMENTS);
        }
        Ok((specialist, text))
    }
    #[cfg(feature = "typed")]
    pub fn input<A: serde::de::DeserializeOwned + schemars::JsonSchema + 'static>(
        self,
        map: impl Fn(A) -> Result<Input> + Send + Sync + 'static,
    ) -> Result<Self> {
        self.input_with_schema(OutputSchema::of::<A>()?, map)
    }
    #[cfg(feature = "structured-output")]
    pub fn input_with_schema<A: serde::de::DeserializeOwned + 'static>(
        mut self,
        schema: TypedSchema<A>,
        map: impl Fn(A) -> Result<Input> + Send + Sync + 'static,
    ) -> Result<Self> {
        if self.input.is_some()
            || !self.placements.is_empty()
            || !matches!(self.target, Target::Fresh(_))
        {
            return Err(Error::Conflict("specialist input already fixed"));
        }
        self.spec.parameters = schema.schema().clone();
        self.arguments = Some((*schema).clone());
        self.input = Some(Arc::new(move |args| {
            if !schema.accepts(args) {
                return Err(ARGUMENTS);
            }
            map(A::deserialize(args).map_err(|_| ARGUMENTS)?)
        }));
        Ok(self)
    }
    #[cfg(feature = "structured-output")]
    pub fn schema<T: serde::de::DeserializeOwned>(
        self,
        schema: &TypedSchema<T>,
    ) -> SpecialistAnswer<T> {
        SpecialistAnswer {
            specialist: self,
            schema: (**schema).clone().typed(),
        }
    }
}

#[cfg(feature = "structured-output")]
pub struct SpecialistAnswer<T> {
    specialist: Specialist,
    schema: TypedSchema<T>,
}
#[cfg(feature = "structured-output")]
impl<T: serde::de::DeserializeOwned + 'static> SpecialistAnswer<T> {
    pub fn project(
        self,
        project: impl Fn(&T) -> ToolOutput + Send + Sync + 'static,
    ) -> Result<Specialist> {
        let Self {
            mut specialist,
            schema,
        } = self;
        if specialist.project.is_some() || !matches!(specialist.target, Target::Fresh(_)) {
            return Err(Error::Conflict("specialist output already fixed"));
        }
        specialist.schema = Some((*schema).clone());
        specialist.project = Some(Arc::new(move |turn| match schema.decode(turn)? {
            Some(StructuredAnswer::Validated(answer)) => Ok(project(&answer)),
            _ => Err(Error::Protocol("specialist did not release a typed answer")),
        }));
        Ok(specialist)
    }
}

impl Tool for Specialist {
    fn agent_private(&self) -> bool {
        self.placed() || matches!(self.target, Target::Background(_))
    }
    fn worker_binding(&self) -> Option<resident::WorkerBinding> {
        self.placed().then(|| resident::WorkerBinding {
            implementation: placement::BRIDGE.into(),
            config: Value::Null,
        })
    }
    fn worker_preflight(&self, arguments: &Value) -> Result<()> {
        self.validate(arguments)
    }
    fn spec(&self) -> ToolSpec {
        self.spec.clone()
    }
    fn validate(&self, args: &Value) -> Result<()> {
        #[cfg(feature = "structured-output")]
        if let Some(schema) = &self.arguments {
            return if schema.accepts(args) {
                Ok(())
            } else {
                Err(ARGUMENTS)
            };
        }
        match &self.target {
            Target::Catalog(items) => {
                if !args
                    .get("agent")
                    .and_then(Value::as_str)
                    .is_some_and(|name| items.contains_key(name))
                {
                    return Err(ARGUMENTS);
                }
                plain_task(args, 2).map(drop)
            }
            Target::Fresh(_) | Target::Background(_) => plain_task(args, 1).map(drop),
        }
    }
    fn execute<'a>(&'a self, _: ToolContext, _: &'a Value) -> ToolFuture<'a> {
        Box::pin(async { Err(UNAVAILABLE) })
    }
}

/// Pin the effective input and exact grant before any member of the
/// provider batch starts. A synthetic ToolContext cannot enter this path.
pub(crate) struct Prepared {
    // Validation and lane selection are done. Do not copy the declaration,
    // argument schema, mapper or every unused placement into each call.
    name: String,
    target: Target,
    #[cfg(feature = "structured-output")]
    schema: Option<OutputSchema>,
    project: Option<Arc<Projection>>,
    placement: Option<Arc<Placement>>,
    task: String,
    grant: CapturedToolGrant,
}
impl Prepared {
    pub(super) fn occupies(&self, binding: &AgentExecutionBinding) -> bool {
        self.placement
            .as_ref()
            .is_some_and(|p| p.binding.conflicts_with(binding))
    }
    pub(super) fn bind(
        agent: &Agent,
        selected: &ProviderSelection,
        call: &ToolCall,
        tool: &dyn Tool,
        grants: Option<&[CapturedToolGrant]>,
        available: impl Fn(&AgentExecutionBinding) -> bool,
    ) -> Result<Option<Arc<Self>>> {
        let Some(specialist) = downcast(tool) else {
            return Ok(None);
        };
        if agent.lineage.as_ref().is_some_and(|l| l.depth >= MAX_DEPTH) {
            return Err(Error::Limit("delegation depth reached"));
        }
        let grant = grants
            .and_then(|offers| offers.iter().find(|g| g.binding().name == call.name))
            .ok_or(UNAVAILABLE)?
            .clone();
        grant.with_revalidated_binding(
            &agent.binding_authority,
            &selected.identity().actor,
            || Ok(()),
        )?;
        grant.require_registration(&agent.tools)?;
        if grant.binding().effect != ToolEffect::Process
            || !grant.binding().source.is_trusted_host()
        {
            return Err(UNAVAILABLE);
        }
        let (member, task) = specialist.resolve(&call.arguments)?;
        member.check(selected)?;
        let placement = member.next_placement(agent, available)?;
        Ok(Some(Arc::new(Self {
            name: member.spec.name.clone(),
            target: member.target.clone(),
            #[cfg(feature = "structured-output")]
            schema: member.schema.clone(),
            project: member.project.clone(),
            placement,
            task,
            grant,
        })))
    }
    pub(super) fn invoke<'a>(
        &'a self,
        agent: &'a Agent,
        ctx: ToolContext,
        ledger: &'a Ledger,
    ) -> ToolFuture<'a> {
        Box::pin(async move {
            ctx.check_cancellation()?;
            agent.check_ancestry()?;
            self.grant
                .with_revalidated_binding(&agent.binding_authority, &ctx.actor, || Ok(()))?;
            if let Target::Background(send) = &self.target {
                return send.invoke(self, agent, ctx, ledger).await;
            }
            let Target::Fresh(recipe) = &self.target else {
                return Err(UNAVAILABLE);
            };
            recipe.selection.revalidate()?;
            recipe.check_grants()?;
            let parent = agent.lineage.clone();
            if lock(ledger).remaining.attempts <= parent.as_ref().map_or(0, |p| p.reserve.attempts)
            {
                return Err(Error::Limit("specialist tree attempt budget exhausted"));
            }
            let mut child = match &self.placement {
                Some(place) => place.claim(agent, recipe)?,
                None => recipe.fresh()?,
            };
            let reserve = lock(ledger).remaining.reserve(parent.as_deref(), &child);
            let progress = self.start(ledger, &ctx, parent.as_deref(), None);
            let slot = progress.slot;
            child.lineage = Some(Arc::new(Lineage {
                depth: parent.as_ref().map_or(1, |p| p.depth + 1),
                parent,
                ledger: ledger.clone(),
                slot,
                reserve,
                recipe: recipe.clone(),
                placement: self.placement.clone(),
                authority: agent.binding_authority.clone(),
                grant: self.grant.clone(),
                cancellation: ctx.cancellation.clone(),
            }));
            let source = input_history::Source::new(input_history::Origin::Agent);
            let request = Generate::text(self.task.as_str()).using(&recipe.selection);
            #[cfg(feature = "structured-output")]
            let request = match &self.schema {
                Some(schema) => request.schema(schema),
                None => request,
            };
            let turn = child
                .generate_from(source, request)
                .cancel_when(ctx.cancelled())
                .await?;
            {
                let mut tree = lock(ledger);
                let receipt = &mut tree.receipts[slot];
                receipt.outcome = Some(turn.record().outcome);
                receipt.child_turn = Some(turn.record().id);
            }
            if self.placement.is_some() {
                child.retire_session_worker().await?;
            }
            child.check_ancestry()?;
            recipe.selection.revalidate()?;
            if turn.record().needs_reconciliation || turn.record().outcome != Outcome::Completed {
                return Err(Error::Denied(
                    "specialist did not complete; inspect original delegation",
                ));
            }
            let result = catch_unwind(AssertUnwindSafe(|| match &self.project {
                Some(project) => project(&turn),
                None => turn
                    .answer()
                    .and_then(|answer| answer.text())
                    .map(ToolOutput::text)
                    .ok_or(Error::Protocol("missing specialist text")),
            }));
            let output = match result {
                Ok(Ok(output)) if output.require_exact(ctx.result_budget_bytes).is_ok() => output,
                _ => ToolOutput::error("specialist completed; result unavailable, do not repeat"),
            };
            child.check_ancestry()?;
            recipe.selection.revalidate()?;
            output.require_exact(ctx.result_budget_bytes)?;
            Ok(output)
        })
    }
}
