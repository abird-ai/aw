//! Logical reconciliation of one original source Run, including foreground Graphs.
//! Physical recovery stays with each existing source-effect owner. No
//! provider receipt, immutable Turn, source release or grant is rewritten.
use super::*;
use crate::{
    actor_admission::InputAdmissionState,
    sandbox_owner::{self, SandboxLifecycle, SandboxSnapshot},
    secret_store::SecretStore,
    QueueState, StoreMode,
};
use aw_agent_core::tool::ToolClaimRoute;
use aw_tools::{
    filesystem::{access::Action, batch::Graph, schema::Tool},
    OperationId,
};
use std::collections::BTreeMap;

const NATIVE_NOTE: &str =
    "Original native source releases or claim-gated no-start verified; original Run retained, no replay";
const PROCESS_NOTE: &str =
    "Original Process source releases or claim-gated no-start verified; original Run retained, no replay";
const MIXED_NOTE: &str =
    "Original native and Process source releases or claim-gated no-start verified; original Run retained, no replay";

/// Data-only result of reconciliation, not a new execution receipt.
/// Inspected Input/queue custody is not a successful Turn or provider proof.
#[derive(Debug, Serialize)]
pub struct SourceTurnReconciliation {
    pub turn: u64,
    pub source_effects: usize,
    pub unclaimed_no_start: usize,
    pub hazard_cleared: bool,
    pub input: InputAdmissionState,
    pub queue: Option<QueueState>,
    pub changed: bool,
}

/// Compatibility name for the original native-only entry point.
pub type NativeTurnReconciliation = SourceTurnReconciliation;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RecoveryScope {
    NativeOnly,
    DirectSources,
}

pub(super) enum IntentRoute {
    Native,
    Process(OperationId),
    Graph {
        marker: ToolClaimRoute,
        process: Option<OperationId>,
        graph: Graph,
    },
}

impl IntentRoute {
    pub(super) fn from_observed(observed: &Observation) -> Result<Self> {
        let record = &observed.record;
        if record.call.name == "batch" && record.effect == ToolEffect::Control {
            if let Some(marker) = observed
                .source
                .claim_route
                .filter(|marker| marker.is_source_graph())
            {
                let (graph, process) = super::node::original_graph(observed)?;
                return Ok(Self::Graph {
                    marker,
                    process,
                    graph,
                });
            }
        }
        if let Some(tool) = Tool::from_name(&record.call.name) {
            let effect = if tool.action() == Action::Read {
                ToolEffect::Read
            } else {
                ToolEffect::Write
            };
            if tool != Tool::Remove
                && record.effect == effect
                && matches!(
                    observed.source.claim_route,
                    None | Some(ToolClaimRoute::NativeSourceV1)
                )
            {
                return Ok(Self::Native);
            }
        } else if let Some(
            operation @ (OperationId::Bash | OperationId::Pwsh | OperationId::Powershell),
        ) = OperationId::from_model_name(&record.call.name)
        {
            // Only the original fixed foreground Process constructor,
            // never a legacy shell, generic Job/Graph, or extension.
            if record.effect == ToolEffect::Process
                && observed.source.claim_route == Some(ToolClaimRoute::ProcessSourceV1)
            {
                return Ok(Self::Process(operation));
            }
        }
        Err(Error::Denied("Run contains an unsupported source intent"))
    }

    fn marker(&self) -> ToolClaimRoute {
        match *self {
            Self::Native => ToolClaimRoute::NativeSourceV1,
            Self::Process(_) => ToolClaimRoute::ProcessSourceV1,
            Self::Graph { marker, .. } => marker,
        }
    }
}

#[derive(Default)]
pub(super) struct IntentSummary {
    pub count: usize,
    pub possible_effect: bool,
    native: bool,
    legacy_native: bool,
    graph: Option<ToolClaimRoute>,
    process: Option<OperationId>,
}

impl IntentSummary {
    fn observe_route(
        &mut self,
        route: &IntentRoute,
        observed: &Observation,
        scope: RecoveryScope,
    ) -> Result<()> {
        match *route {
            IntentRoute::Native => {
                self.native = true;
                self.legacy_native |=
                    observed.source.claim_route != Some(ToolClaimRoute::NativeSourceV1);
            }
            IntentRoute::Graph {
                marker, process, ..
            } => {
                // Scope follows the sealed constructor, not the nodes that
                // happened to run. A Process Graph can contain only reads.
                if (scope == RecoveryScope::NativeOnly
                    && marker != ToolClaimRoute::NativeGraphSourceV1)
                    || self.graph.is_some_and(|old| old != marker)
                    || process.is_some_and(|new| self.process.is_some_and(|old| old != new))
                {
                    return Err(Error::Denied(
                        "Run differs from its original fixed Graph route",
                    ));
                }
                // The qualified Graph host still uses its original Git layout.
                self.native = true;
                self.graph = Some(marker);
                if process.is_some() {
                    self.process = process;
                }
            }
            IntentRoute::Process(operation) => {
                if scope == RecoveryScope::NativeOnly
                    || self.process.is_some_and(|old| old != operation)
                {
                    return Err(Error::Denied(
                        "Run differs from its original fixed source route",
                    ));
                }
                self.process = Some(operation);
            }
        }
        if self.graph == Some(ToolClaimRoute::NativeGraphSourceV1) && self.process.is_some() {
            return Err(Error::Denied(
                "original source route cannot mix native Graph and Process",
            ));
        }
        if (self.graph.is_some() || self.process.is_some()) && self.legacy_native {
            return Err(Error::Denied(
                "mixed source Run contains an unmarked native intent",
            ));
        }
        Ok(())
    }

    pub(super) fn require_layout(&self, sandbox: &SandboxSnapshot) -> Result<()> {
        if self.native || self.process.is_none() {
            // Preserve original native and pre-tool Git restriction,
            // including mixed direct native/Process runs.
            require_git_layout(sandbox)
        } else if sandbox.sources.is_empty() {
            Err(Error::Denied(
                "Process Run recovery requires its original source layout",
            ))
        } else {
            Ok(())
        }
    }

    fn note(&self) -> &'static str {
        if self.graph.is_some() {
            return "Original Graph node source releases or claim-gated no-start verified; original Run retained, no replay";
        }
        match (self.native, self.process.is_some()) {
            (true, true) => MIXED_NOTE,
            (false, true) => PROCESS_NOTE,
            _ => NATIVE_NOTE,
        }
    }
}

/// Only the original durable, fixed executor contract proves that this
/// intent could not enter its worker or OS launch without its claim.
/// Generic trusted-host identity or absent custody is insufficient.
pub(super) fn require_unclaimed_no_start(
    c: &Connection,
    observed: &Observation,
    route: &IntentRoute,
) -> Result<()> {
    if observed.source.claim_route != Some(route.marker())
        || observed
            .terminal
            .as_ref()
            .is_some_and(|(_, record)| record.status == ToolStatus::Succeeded)
    {
        return Err(Error::Conflict(
            "unclaimed intent lacks positive original no-start evidence",
        ));
    }
    require_no_custody(c, &observed.intent.effect_id())
}

pub(super) fn require_git_layout(sandbox: &SandboxSnapshot) -> Result<()> {
    let git = DriverKey::builtin("git")?;
    if sandbox.sources.is_empty() || sandbox.sources.iter().any(|source| source.driver != git) {
        return Err(Error::Denied(
            "native Run recovery requires its original Git source layout",
        ));
    }
    Ok(())
}

/// The same transaction has already proved the direct owner Input and
/// excluded every other authority segment. Pair original journal rows once,
/// retaining only open intents and the IDs needed to reject duplicates.
pub(super) fn inspect_source_intents(
    c: &Connection,
    run: &str,
    agent: &str,
    original: &DirectRun,
    scope: RecoveryScope,
    mut inspect: impl FnMut(&Observation, &IntentRoute) -> Result<()>,
) -> Result<IntentSummary> {
    label(agent, 2048)?;
    let mut query = db(c.prepare_cached(
        "SELECT payload,seq,kind FROM run_events WHERE run_id=?1 ORDER BY seq LIMIT 513",
    ))?;
    let mut rows = db(query.query([run]))?;
    let mut calls = BTreeMap::<String, Option<Box<Observation>>>::new();
    let mut summary = IntentSummary::default();
    let mut visit = |observed: &Observation| {
        let route = IntentRoute::from_observed(observed)?;
        summary.observe_route(&route, observed, scope)?;
        summary.count += 1;
        summary.possible_effect |= observed.record.effect != ToolEffect::Read;
        inspect(observed, &route)
    };
    let mut count = 0;
    while let Some(row) = db(rows.next())? {
        count += 1;
        if count > 512 {
            return Err(Error::Limit("original Run journal exceeds bound"));
        }
        let (seq, entry) = sequenced_journal_row(row)?;
        match entry {
            JournalEntry::ToolStarted { record, source } => {
                let source = require_start(&record, source)?;
                if record.execution_site != "local" || !source.is_trusted_host() {
                    return Err(Error::Denied("source intent differs from original Run"));
                }
                let intent = Intent {
                    agent_ref: agent.to_owned(),
                    turn_id: original.input.turn_id,
                    call_id: record.call.id.clone(),
                    run_id: run.to_owned(),
                    started_seq: seq,
                    actor: original.actor.clone(),
                    node: None,
                };
                let observed = Observation {
                    intent,
                    record,
                    source,
                    terminal: None,
                    active: original.active,
                    writer_epoch: original.input.writer_epoch,
                };
                let id = observed.intent.call_id.clone();
                if calls.insert(id, Some(Box::new(observed))).is_some() {
                    return Err(Error::Conflict("ambiguous original tool intent"));
                }
            }
            JournalEntry::ToolFinished { record } => {
                let mut observed = calls
                    .get_mut(&record.call.id)
                    .and_then(Option::take)
                    .ok_or(Error::Conflict(
                        "original ToolFinished has no matching intent",
                    ))?;
                require_finish(observed.intent.started_seq, &observed.record, seq, &record)?;
                observed.terminal = Some((seq, record));
                visit(&observed)?;
            }
            JournalEntry::ToolDenied { record } => {
                aw_agent_core::journal::validate_denial(&record)?;
                if calls.insert(record.call.id, None).is_some() {
                    return Err(Error::Conflict("ambiguous original tool denial"));
                }
            }
            JournalEntry::ToolRevised { .. } => {
                return Err(Error::Denied(
                    "source Run recovery does not admit revised tool intents",
                ))
            }
            _ => {}
        }
    }
    for observed in calls.into_values().flatten() {
        visit(&observed)?;
    }
    Ok(summary)
}

/// Require each original effect's positive release or exact gated no-start.
/// Neither case manufactures physical settlement, or changes old history.
fn require_releases(
    c: &Transaction<'_>,
    run: &str,
    agent: &str,
    sandbox: &SandboxSnapshot,
    original: &DirectRun,
    scope: RecoveryScope,
) -> Result<(IntentSummary, usize, usize)> {
    let native = DriverKey::builtin("native-filesystem")?;
    // The original complete versioned binding digest is sufficient for
    // logical recovery: do not require a current driver or physical probe.
    let bindings =
        sandbox_owner::source_bindings::versioned_bindings_in(c, &sandbox.canonical_ref)?;
    // Direct tools and every claimed node share this transaction's layout.
    let verify = |claim: &Claim| {
        if claim.sandbox_ref != sandbox.canonical_ref
            || claim.sources.len() != sandbox.sources.len()
        {
            return Err(Error::Denied(
                "Run effect differs from original complete source custody",
            ));
        }
        claim.verify_bindings(&bindings)
    };
    let mut no_start = 0;
    let mut effects = 0;
    let mut interrupted = None;
    let summary = inspect_source_intents(c, run, agent, original, scope, |observed, route| {
        if let IntentRoute::Graph { graph, .. } = route {
            let (claimed, unclaimed) =
                super::node::require_graph_releases(c, observed, graph, &mut interrupted, verify)?;
            effects += claimed;
            no_start += unclaimed;
            return Ok(());
        }
        if observed.active {
            return Err(Error::Denied("source Run is still active"));
        }
        let Some(claim) = original_claim_in(c, &observed.intent)? else {
            require_unclaimed_no_start(c, observed, route)?;
            terminal_in_with(
                c,
                observed,
                observed.record.effect != ToolEffect::Read,
                &mut interrupted,
            )?;
            no_start += 1;
            return Ok(());
        };
        if matches!(route, IntentRoute::Native) && claim.driver != native {
            return Err(Error::Denied("native Run effect driver changed"));
        }
        verify(&claim)?;
        let (terminal, record) = terminal_in_with(c, observed, true, &mut interrupted)?;
        if released_in(c, &observed.intent, &terminal, &record)?.is_none() {
            return Err(Error::Conflict(
                "original effect has no positive source release",
            ));
        }
        effects += 1;
        Ok(())
    })?;
    summary.require_layout(sandbox)?;
    Ok((summary, effects, no_start))
}

/// Shared admission for offline effect release and whole-Run disposition.
/// Neither the prior owner's exit nor this check proves worker quiescence.
pub(super) fn authorize_closed_run_in(
    tx: &Transaction<'_>,
    manager: &PrincipalId,
    key: AgentKey<'_>,
    agent_ref: &str,
    turn: u64,
    process_id: &str,
) -> Result<(ClosedRun, SandboxSnapshot)> {
    if agent_owner::canonical_ref(tx, key)? != agent_ref {
        return Err(Error::Denied(
            "source recovery requires exact canonical Agent",
        ));
    }
    agent_owner::authorize_permission(tx, manager, key, AgentPermission::Manage)?;
    let (project, layout, sandbox, _, lifecycle) =
        sandbox_owner::agent_project_and_layout(tx, key.session, key.branch)?;
    sandbox_owner::authorize_project(tx, manager, &project, true)?;
    let sandbox = sandbox_owner::snapshot_with_sources(
        tx,
        &sandbox.ok_or(Error::Denied("source recovery requires bound Sandbox"))?,
    )?;
    // Close holds admission and waits for these original effects and
    // Input receipts. Recovery must not require reopening the Agent.
    if !matches!(lifecycle.as_str(), "open" | "closing")
        || sandbox.lifecycle != SandboxLifecycle::Open
        || sandbox.project_ref != project.canonical()
        || sandbox.layout_digest != layout.digest
        || sandbox.tool_root.to_str() != Some(layout.tool_root.as_str())
        || sandbox.working_directory.to_str() != Some(layout.working_directory.as_str())
    {
        return Err(Error::Denied(
            "source recovery differs from original Agent layout",
        ));
    }

    let closed = closed_direct_run_in(tx, key, turn)?;
    if closed.original.process_id == process_id {
        return Err(Error::Denied(
            "source recovery requires original attached Run of a previous quiescent Store owner",
        ));
    }
    Ok((closed, sandbox))
}

impl SessionStore {
    /// Reconcile a terminal, attached native Run from a previous exclusive
    /// owner. Direct tools and native Graph nodes each need a positive
    /// release or exact claim-gated no-start. Never admit Process routes.
    /// Recheck owner/writer and Agent/Project authority in the transaction.
    /// Preserve provider uncertainty, independent hazards and history.
    pub fn reconcile_native_turn(
        &self,
        manager: &PrincipalId,
        agent_ref: &str,
        turn: u64,
    ) -> Result<NativeTurnReconciliation> {
        self.reconcile_source_turn_in(manager, agent_ref, turn, RecoveryScope::NativeOnly)
    }

    /// Original source Run, including fixed foreground Process and Graph routes.
    /// Require all original positive releases (including claimed no-spawn)
    /// or exact claim-gated unclaimed no-start; no physical inspection,
    /// new Process launch, or reinterpretation of the immutable Turn.
    pub fn reconcile_source_turn(
        &self,
        manager: &PrincipalId,
        agent_ref: &str,
        turn: u64,
    ) -> Result<SourceTurnReconciliation> {
        self.reconcile_source_turn_in(manager, agent_ref, turn, RecoveryScope::DirectSources)
    }

    fn reconcile_source_turn_in(
        &self,
        manager: &PrincipalId,
        agent_ref: &str,
        turn: u64,
        scope: RecoveryScope,
    ) -> Result<SourceTurnReconciliation> {
        label(agent_ref, 2048)?;
        if turn == 0 || self.inner.mode != StoreMode::OwnerLock {
            return Err(Error::Denied(
                "source Turn recovery requires exact Turn and exclusive Store owner",
            ));
        }
        let process = self
            .process_identity()?
            .ok_or(Error::Denied("missing current Store owner"))?;
        let (result, payload) = {
            let mut c = self.connection()?;
            let tx = db(c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate))?;
            let (session, branch) = agent_owner::key_for_ref(&tx, agent_ref)?;
            let key = AgentKey::new(&session, &branch);
            let (closed, sandbox) =
                authorize_closed_run_in(&tx, manager, key, agent_ref, turn, &process.process_id)?;
            let ClosedRun {
                run,
                root_key,
                possible,
                original,
            } = closed;
            let (summary, source_effects, unclaimed_no_start) =
                require_releases(&tx, &run, agent_ref, &sandbox, &original, scope)?;
            let effectful = summary.possible_effect;
            let note = summary.note();
            if effectful != possible {
                return Err(Error::Conflict(
                    "original Run mutation intent differs from its hazard",
                ));
            }
            // Never clear another Run's hazard, import review or provider
            // attempt. The immutable source releases prove this one only.
            let hazard: Option<(String, String, String)> = db(tx
                .query_row(
                    "SELECT session_id,root_key,state FROM hazards WHERE run_id=?1",
                    [&run],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional())?;
            let hazard_cleared = match hazard {
                None if !effectful => false,
                Some((s, root, state)) if effectful && s == session && root == root_key => {
                    match state.as_str() {
                        "settled" => false,
                        "needs_inspection" => {
                            db(tx.execute(
                                "UPDATE hazards SET state='settled',note=?1,updated_at=?2
                             WHERE run_id=?3 AND state='needs_inspection'",
                                params![note, crate::now(), run],
                            ))?;
                            crate::audit(
                                &tx,
                                &session,
                                manager,
                                "effects.inspected",
                                serde_json::json!({"run_id":run,"note":note}),
                            )?;
                            true
                        }
                        _ => return Err(Error::Conflict("original Run hazard not terminal")),
                    }
                }
                _ => return Err(Error::Conflict("original Run hazard identity differs")),
            };
            let (input, input_changed) =
                crate::actor_admission::inspect_recovered_in(&tx, manager, &original.input, note)?;
            let (queue, queue_changed) = crate::actor_queue::retire_recovered_in(
                &tx,
                manager,
                &original.input,
                &original.process_id,
                process.store_generation,
                input,
                note,
            )?;
            let changed = hazard_cleared || input_changed || queue_changed;
            if changed {
                agent_owner::changed(&tx, key)?;
            }
            let result = SourceTurnReconciliation {
                turn,
                source_effects,
                unclaimed_no_start,
                hazard_cleared,
                input,
                queue: queue.as_ref().map(|fact| fact.state),
                changed,
            };
            if changed {
                self.commit_and_wake(tx)?;
            } else {
                db(tx.commit())?;
            }
            (result, queue.map(|fact| fact.payload_ref))
        };
        // The original immutable terminal queue fact precedes private
        // payload retirement. Exact replay can finish a missed unlink.
        if let Some(payload) = payload {
            self.existing_local_secret_store()?.delete(&payload)?;
        }
        Ok(result)
    }
}
