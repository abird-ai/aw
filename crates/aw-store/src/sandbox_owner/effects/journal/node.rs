//! Original foreground native Graph node custody. Outer ToolStarted owns
//! constructor intent; each actual sealed node owns its individual source
//! claim and original JobManager terminal commit. No second Job journal.
use super::*;
use aw_agent_core::{tool::ToolClaimRoute, ToolSource};
use aw_tools::{
    filesystem::{
        access::Action,
        batch::{Graph, NodeTool},
        job::{Job, Transition},
        job_manager::{NodeExecutionBinding, RunningNode},
        schema::Tool,
        status::Primary,
    },
    task_fence::TaskIdentity,
    OperationId,
};

pub(super) fn original_graph(observed: &Observation) -> Result<(Graph, Option<OperationId>)> {
    let marker = observed
        .source
        .claim_route
        .filter(|marker| marker.is_source_graph())
        .ok_or(Error::Denied(
            "original Graph source constructor unavailable",
        ))?;
    if observed.record.call.name != "batch"
        || observed.record.effect != ToolEffect::Control
        || observed.record.execution_site != "local"
        || !observed.source.is_trusted_host()
    {
        return Err(Error::Denied(
            "original Graph source constructor unavailable",
        ));
    }
    let graph = Graph::compile_with(
        &observed.record.call.arguments,
        |name| OperationId::from_model_name(name).and_then(NodeTool::from_operation),
        |tool, _| {
            tool.native()
                .is_some_and(|tool| tool != Tool::Remove && tool.graph_eligible())
                || (marker == ToolClaimRoute::ProcessGraphSourceV1 && tool.is_shell())
        },
    )
    .map_err(|_| Error::Denied("original fixed source Graph is invalid"))?;
    let process = graph_process(&graph)?;
    Ok((graph, process))
}

fn graph_process(graph: &Graph) -> Result<Option<OperationId>> {
    let mut process = None;
    for step in graph.steps() {
        if step.tool.is_shell() {
            let operation = step.tool.operation();
            if process.is_some_and(|old| old != operation) {
                return Err(Error::Denied("original Graph has multiple shell routes"));
            }
            process = Some(operation);
        }
    }
    Ok(process)
}

pub(super) fn effect_route(tool: NodeTool) -> (ToolEffect, ToolClaimRoute) {
    if tool.is_shell() {
        (ToolEffect::Process, ToolClaimRoute::ProcessSourceV1)
    } else if tool
        .native()
        .is_some_and(|tool| tool.action() == Action::Read)
    {
        (ToolEffect::Read, ToolClaimRoute::NativeSourceV1)
    } else {
        (ToolEffect::Write, ToolClaimRoute::NativeSourceV1)
    }
}

fn original_task(c: &Connection, observed: &Observation) -> Result<TaskIdentity> {
    let (session, branch) = agent_owner::key_for_ref(c, &observed.intent.agent_ref)?;
    Ok(TaskIdentity {
        actor: observed.intent.actor.as_str().into(),
        source_kind: observed.source.kind.clone(),
        source_id: observed.source.id.clone(),
        source_epoch: observed.source.epoch,
        execution_site: observed.record.execution_site.clone(),
        session,
        branch,
        turn_id: observed.intent.turn_id,
        call_id: observed.intent.call_id.clone(),
        effect: aw_tools::ToolEffect::Control,
    })
}

fn require_binding(
    graph: &Graph,
    task: &TaskIdentity,
    binding: &NodeExecutionBinding,
) -> Result<()> {
    if binding.coordinate == 0
        || binding.coordinate > graph.steps().len()
        || binding.running_sequence < 3
        || binding.plan_identity == [0; 32]
        || binding.graph_hash != graph.fingerprint()
        || Job::task_run_binding(task, &binding.job_id, binding.graph_hash)
            != Ok(binding.run_binding)
    {
        return Err(Error::Conflict(
            "Graph node differs from original sealed Job",
        ));
    }
    Ok(())
}

fn intent_for(observed: &Observation, binding: &NodeExecutionBinding) -> Intent {
    let mut intent = observed.intent.clone();
    intent.node = Some(binding.clone());
    intent
}

fn key(observed: &Observation, coordinate: usize) -> String {
    format!("{}:{coordinate}", observed.intent.effect_id())
}

fn same_job(a: &NodeExecutionBinding, b: &NodeExecutionBinding) -> bool {
    a.job_id == b.job_id && a.run_binding == b.run_binding && a.graph_hash == b.graph_hash
}

/// All nodes in one original constructor belong to the same actual Job,
/// even across separate source claim/settlement transactions.
fn require_sibling_job(
    c: &Connection,
    observed: &Observation,
    node: &NodeExecutionBinding,
) -> Result<()> {
    let prefix = format!("{}:*", observed.intent.effect_id());
    let existing: Option<String> = db(c
        .query_row(
            "SELECT entity_id FROM commit_log WHERE entity_type='source_effect' AND kind=?1
         AND entity_id GLOB ?2 LIMIT 1",
            params![CLAIMED, prefix],
            |row| row.get(0),
        )
        .optional())?;
    if let Some(existing) = existing {
        let claim = claim_in(c, &existing)?
            .ok_or(Error::Conflict("original Graph source claim unavailable"))?;
        let other = claim
            .intent
            .node
            .as_ref()
            .ok_or(Error::Conflict("original Graph node identity missing"))?;
        if claim.intent != intent_for(observed, other) || !same_job(other, node) {
            return Err(Error::Conflict(
                "Graph source claims belong to different Jobs",
            ));
        }
    }
    Ok(())
}

pub(in crate::sandbox_owner::effects) fn admit_in(
    tx: &Transaction<'_>,
    request: &SandboxEffectRequest,
    node: &RunningNode,
    binding: &ToolBindingSnapshot,
    constructor: &ToolBindingSnapshot,
    driver: &DriverKey,
    admitted: Option<&Intent>,
) -> Result<Intent> {
    let task = node.task();
    let observed = observe(tx, &request.agent_ref, task.turn_id, &task.call_id)?;
    let (graph, _) = original_graph(&observed)?;
    let expected_task = original_task(tx, &observed)?;
    if !observed.active
        || observed.terminal.is_some()
        || observed.intent.actor != request.actor
        || task != &expected_task
        || constructor.name != "batch"
        || constructor.effect != ToolEffect::Control
        || constructor.source != ToolSource::trusted_host()
        || constructor.execution_site != "local"
        || constructor.claim_route != observed.source.claim_route
        || !constructor
            .claim_route
            .zip(binding.claim_route)
            .is_some_and(|(constructor, peer)| constructor.permits_graph_peer(peer))
        || binding.source != ToolSource::trusted_host()
        || binding.execution_site != "local"
    {
        return Err(Error::Denied(
            "Graph node requires its original constructor and peer authority",
        ));
    }
    require_binding(&graph, task, node.binding())?;
    let plan = node.plan();
    let step = &graph.steps()[node.binding().coordinate - 1];
    let (effect, marker) = effect_route(step.tool);
    if (marker == ToolClaimRoute::NativeSourceV1
        && driver != &DriverKey::builtin("native-filesystem")?)
        || (marker == ToolClaimRoute::ProcessSourceV1
            && driver == &DriverKey::builtin("native-filesystem")?)
    {
        return Err(Error::Denied(
            "Graph node differs from registered source driver route",
        ));
    }
    if plan.coordinate() != node.binding().coordinate
        || plan.replay_identity() != node.binding().plan_identity
        || plan.tool() != step.tool
        || plan.arguments() != &step.arguments
        || binding.name != step.tool.name()
        || binding.effect != effect
        || binding.claim_route != Some(marker)
        || (effect == ToolEffect::Read
            && request
                .sources
                .iter()
                .any(|source| source.access == SourceAccess::ReadWrite))
    {
        return Err(Error::Denied(
            "Graph node differs from original plan or effect",
        ));
    }
    let (session, _) = agent_owner::key_for_ref(tx, &request.agent_ref)?;
    crate::workspace_writer::verify_writer_epoch_for_session(tx, &session, observed.writer_epoch)?;
    if claim_in(tx, &observed.intent.effect_id())?.is_some() {
        return Err(Error::Conflict(
            "Graph constructor cannot own a direct source claim",
        ));
    }
    require_sibling_job(tx, &observed, node.binding())?;
    if effect == ToolEffect::Process {
        for (index, step) in graph.steps().iter().enumerate() {
            if step.tool.is_shell() {
                if let Some(claim) = claim_in(tx, &key(&observed, index + 1))? {
                    if claim.driver != *driver {
                        return Err(Error::Conflict("original Graph Process driver changed"));
                    }
                }
            }
        }
    }
    let intent = intent_for(&observed, node.binding());
    require_launchable_intent(tx, &intent, admitted)?;
    if admitted.is_some() && require_claim(tx, &intent)?.driver != *driver {
        return Err(Error::Conflict("original Graph node driver changed"));
    }
    Ok(intent)
}

fn node_claim(
    c: &Connection,
    observed: &Observation,
    graph: &Graph,
    task: &TaskIdentity,
    effect_id: &str,
) -> Result<Option<Claim>> {
    let Some(claim) = claim_in(c, effect_id)? else {
        return Ok(None);
    };
    let node = claim
        .intent
        .node
        .as_ref()
        .ok_or(Error::Conflict("original Graph node identity missing"))?;
    // claim_in matched the full key, including this coordinate.
    require_binding(graph, task, node)?;
    if claim.intent != intent_for(observed, node)
        || claim.store_generation != StoreScope::load(c)?.restore_generation()
    {
        return Err(Error::Conflict(
            "Graph source claim differs from original node",
        ));
    }
    let (effect, marker) = effect_route(graph.steps()[node.coordinate - 1].tool);
    let native_driver = DriverKey::builtin("native-filesystem")?;
    if (marker == ToolClaimRoute::NativeSourceV1 && claim.driver != native_driver)
        || (marker == ToolClaimRoute::ProcessSourceV1 && claim.driver == native_driver)
        || (effect == ToolEffect::Read
            && claim
                .sources
                .iter()
                .any(|source| source.access == SourceAccess::ReadWrite))
    {
        return Err(Error::Conflict(
            "Graph node claim differs from original effect/driver route",
        ));
    }
    claim.driver.validate()?;
    Ok(Some(claim))
}

pub(super) fn recovery_claim_in(
    c: &Connection,
    observed: &Observation,
    coordinate: usize,
) -> Result<(Claim, SandboxGraphNodeRecovery)> {
    let (graph, _) = original_graph(observed)?;
    let task = original_task(c, observed)?;
    let claim = node_claim(c, observed, &graph, &task, &key(observed, coordinate))?
        .ok_or(Error::Conflict("original Graph node has no source custody"))?;
    let binding = claim
        .intent
        .node
        .as_ref()
        .ok_or(Error::Conflict("original Graph node identity missing"))?;
    require_sibling_job(c, observed, binding)?;
    let step = &graph.steps()[coordinate - 1];
    let node = SandboxGraphNodeRecovery {
        binding: binding.clone(),
        tool: step.tool,
        arguments: step.arguments.clone(),
    };
    Ok((claim, node))
}

fn require_outcome_status(outcome: SandboxEffectOutcome, primary: Primary) -> Result<()> {
    match (outcome, primary) {
        (SandboxEffectOutcome::Settled, Primary::Skip)
        | (SandboxEffectOutcome::NotStarted, Primary::Ok | Primary::Unchanged | Primary::Mixed)
        | (SandboxEffectOutcome::Unknown, _) => Err(Error::Conflict(
            "Graph terminal contradicts original physical proof",
        )),
        _ => Ok(()),
    }
}

pub(super) fn released(
    c: &Connection,
    observed: &Observation,
    claim: &Claim,
) -> Result<Option<SandboxEffectOutcome>> {
    released_with(c, claim, || Ok(terminal_in(c, observed)?.0))
}

fn released_with(
    c: &Connection,
    claim: &Claim,
    outer_terminal: impl FnOnce() -> Result<SandboxToolTerminalRef>,
) -> Result<Option<SandboxEffectOutcome>> {
    let effect_id = claim.intent.effect_id();
    let Some(release) = fact_in::<Release>(c, &effect_id, RELEASED)? else {
        return Ok(None);
    };
    let node = claim
        .intent
        .node
        .as_ref()
        .ok_or(Error::Conflict("original Graph node identity missing"))?;
    if release.outcome == SandboxEffectOutcome::Unknown {
        return Err(Error::Conflict("invalid Graph source release"));
    }
    let terminal = if let Some(transition) = release.node_transition {
        let status = node.settlement(transition).ok_or(Error::Conflict(
            "source release differs from original node transition",
        ))?;
        require_outcome_status(release.outcome, status.primary)?;
        SandboxToolTerminalRef::GraphNode(transition)
    } else {
        // Recovery may close source custody after original outer logical
        // closure, never invent a missing node terminal transition.
        outer_terminal()?
    };
    if release != Release::new(terminal, release.outcome)
        || fact_in::<SandboxEffectOutcome>(c, &effect_id, QUIESCENT)? != Some(release.outcome)
    {
        return Err(Error::Conflict(
            "Graph source release differs from original proof",
        ));
    }
    Ok(Some(release.outcome))
}

fn scan(
    c: &Connection,
    observed: &Observation,
    graph: &Graph,
    mut visit: impl FnMut(&Claim) -> Result<()>,
) -> Result<(usize, usize)> {
    let task = original_task(c, observed)?;
    let mut first: Option<NodeExecutionBinding> = None;
    let mut process_driver = None;
    let mut claimed = 0;
    // Each distinct key must resolve to one canonical in-Graph claim.
    // Only coordinates absent from the entire inventory count as no-start.
    visit_custody_ids(c, &observed.intent.effect_id(), |id| {
        let claim = node_claim(c, observed, graph, &task, id)?.ok_or(Error::Conflict(
            "Graph source custody lacks its original claim",
        ))?;
        let node = claim.intent.node.as_ref().expect("validated node");
        if first.as_ref().is_some_and(|old| !same_job(old, node)) {
            return Err(Error::Conflict("Graph contains multiple original Jobs"));
        }
        let shell = graph.steps()[node.coordinate - 1].tool.is_shell();
        if shell
            && process_driver
                .as_ref()
                .is_some_and(|driver| driver != &claim.driver)
        {
            return Err(Error::Conflict(
                "Graph contains multiple original Process drivers",
            ));
        }
        visit(&claim)?;
        if first.is_none() {
            first = claim.intent.node;
        }
        if shell {
            process_driver = Some(claim.driver);
        }
        claimed += 1;
        Ok(())
    })?;
    Ok((claimed, graph.steps().len() - claimed))
}

pub(super) fn require_graph_releases(
    c: &Connection,
    observed: &Observation,
    graph: &Graph,
    interrupted: &mut Option<InterruptedTurn>,
    verify: impl Fn(&Claim) -> Result<()>,
) -> Result<(usize, usize)> {
    if observed.active {
        return Err(Error::Denied("Graph Run is still active"));
    }
    let (outer_terminal, terminal) = terminal_in_with(c, observed, true, interrupted)?;
    let counts = scan(c, observed, graph, |claim| {
        verify(claim)?;
        if released_with(c, claim, || Ok(outer_terminal.clone()))?.is_none() {
            return Err(Error::Conflict(
                "original Graph node has no positive source release",
            ));
        }
        Ok(())
    })?;
    if counts.0 == 0 && terminal.status == ToolStatus::Succeeded {
        return Err(Error::Conflict("unclaimed Graph cannot have succeeded"));
    }
    Ok(counts)
}

pub(super) fn require_startup_claims(
    c: &Connection,
    observed: &Observation,
    key: AgentKey<'_>,
) -> Result<()> {
    let (graph, _) = original_graph(observed)?;
    let (claimed, _) = scan(c, observed, &graph, |claim| {
        require_current_sandbox_in(c, key, claim)
    })?;
    if claimed == 0 {
        return Err(Error::Conflict("original Graph source custody missing"));
    }
    Ok(())
}

fn require_release_boundary(
    tx: &Transaction<'_>,
    observed: &Observation,
    claim: &Claim,
) -> Result<()> {
    if released(tx, observed, claim)?.is_some() {
        return Err(Error::Conflict("original Graph node already released"));
    }
    let (session, branch) = agent_owner::key_for_ref(tx, &observed.intent.agent_ref)?;
    require_current_sandbox_in(tx, AgentKey::new(&session, &branch), claim)?;
    let sandbox = crate::sandbox_owner::snapshot_with_sources(tx, &claim.sandbox_ref)?;
    claim.verify_complete_in(tx, &sandbox)
}

fn append_node_release(
    tx: &Transaction<'_>,
    actor: &PrincipalId,
    intent: &Intent,
    terminal: SandboxToolTerminalRef,
    outcome: SandboxEffectOutcome,
) -> Result<()> {
    if outcome == SandboxEffectOutcome::Unknown
        || fact_in::<SandboxEffectOutcome>(tx, &intent.effect_id(), QUIESCENT)? != Some(outcome)
    {
        return Err(Error::Conflict(
            "Graph source release lacks exact physical proof",
        ));
    }
    append_fact(
        tx,
        &intent.effect_id(),
        RELEASED,
        actor,
        &Release::new(terminal, outcome),
    )
}

fn release_node_in(
    store: &SessionStore,
    tx: &Transaction<'_>,
    actor: &PrincipalId,
    observed: &Observation,
    claim: &Claim,
    terminal: SandboxToolTerminalRef,
    outcome: SandboxEffectOutcome,
) -> Result<bool> {
    require_release_boundary(tx, observed, claim)?;
    let sources = recovery_sources_in(store, tx, claim)?;
    let lease = reclaim_in(store, tx, actor, claim.intent.clone(), claim, &sources)?;
    append_node_release(tx, actor, &claim.intent, terminal, outcome)?;
    lease.settle_sources_in(tx, outcome)
}

/// Same source release owner for an offline inspector's already-held
/// lease. Reobserve the exact original claim/closed constructor; never
/// invent the missing JobManager terminal transition. A fresh positive
/// proof records only physical settlement of the original effect.
pub(super) fn release_recovered_in(
    tx: &Transaction<'_>,
    intent: &Intent,
    actor: &PrincipalId,
    outcome: SandboxEffectOutcome,
) -> Result<()> {
    let coordinate = intent
        .node
        .as_ref()
        .ok_or(Error::Conflict("original Graph node identity missing"))?
        .coordinate;
    let observed = observe(tx, &intent.agent_ref, intent.turn_id, &intent.call_id)?;
    let (claim, _) = recovery_claim_in(tx, &observed, coordinate)?;
    if observed.active || claim.intent != *intent {
        return Err(Error::Denied(
            "Graph recovery differs from closed original node",
        ));
    }
    let terminal = terminal_in(tx, &observed)?.0;
    require_release_boundary(tx, &observed, &claim)?;
    match fact_in::<SandboxEffectOutcome>(tx, &intent.effect_id(), QUIESCENT)? {
        Some(recorded) if recorded == outcome && outcome != SandboxEffectOutcome::Unknown => {}
        None if outcome == SandboxEffectOutcome::Settled => {
            record_quiescence_in(tx, intent, actor, outcome)?;
        }
        _ => {
            return Err(Error::Conflict(
                "Graph recovery lacks matching physical settlement",
            ))
        }
    }
    append_node_release(tx, actor, intent, terminal, outcome)
}

impl SessionStore {
    /// Original JobManager settlement callback, BEFORE its local terminal
    /// projection. Commit the exact node release and physical revision once.
    /// No authority is granted here; no missing proof is inferred.
    pub fn sandbox_settle_recorded_graph_node(
        &self,
        actor: &PrincipalId,
        agent_ref: &str,
        running: &RunningNode,
        transition: Transition,
    ) -> Result<()> {
        if self.inner.mode != crate::StoreMode::OwnerLock {
            return Err(Error::Denied(
                "Graph source settlement requires exclusive Store",
            ));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate))?;
        let observed = observe(
            &tx,
            agent_ref,
            running.task().turn_id,
            &running.task().call_id,
        )?;
        let (graph, _) = original_graph(&observed)?;
        let task = original_task(&tx, &observed)?;
        let binding = running.binding();
        if !observed.active || &observed.intent.actor != actor || &task != running.task() {
            return Err(Error::Denied(
                "Graph node settlement differs from original active constructor",
            ));
        }
        require_binding(&graph, &task, binding)?;
        let status = binding.settlement(transition).ok_or(Error::Conflict(
            "Graph terminal transition differs from original Running node",
        ))?;
        let effect_id = key(&observed, binding.coordinate);
        let Some(claim) = node_claim(&tx, &observed, &graph, &task, &effect_id)? else {
            require_no_custody(&tx, &effect_id)?;
            if !matches!(
                status.primary,
                Primary::Fail | Primary::Unknown | Primary::Skip
            ) {
                return Err(Error::Conflict(
                    "unclaimed Graph node cannot have succeeded",
                ));
            }
            return Ok(());
        };
        if claim.intent != intent_for(&observed, binding) {
            return Err(Error::Conflict(
                "Graph source settlement belongs to another node",
            ));
        }
        let Some(outcome) =
            fact_in::<SandboxEffectOutcome>(&tx, &claim.intent.effect_id(), QUIESCENT)?
        else {
            if status.primary != Primary::Unknown {
                return Err(Error::Conflict(
                    "Graph node source effect remains unresolved",
                ));
            }
            return Ok(());
        };
        require_outcome_status(outcome, status.primary)?;
        let changed = release_node_in(
            self,
            &tx,
            actor,
            &observed,
            &claim,
            SandboxToolTerminalRef::GraphNode(transition),
            outcome,
        )?;
        self.commit_sandbox(tx, changed)
    }
}
