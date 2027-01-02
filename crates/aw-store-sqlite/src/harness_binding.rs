//! Native adoption and constraints retained by the original operation owners.
use crate::{
    actor_queue, agent_owner, audit, db, harness, host_operation, turn_observation,
    workspace_writer, AgentPermission, SessionStore,
};
use aw_agent_core::{
    Agent, Error, FrozenHarnessInstallation, HarnessExecutionPin, HarnessExecutionScope,
    PrincipalId, Result,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HarnessBinding {
    pub agent_ref: String,
    pub revision: String,
    pub digest: String,
    pub binding_revision: u64,
}

impl HarnessBinding {
    fn from_pin(agent_ref: String, pin: HarnessExecutionPin) -> Self {
        Self {
            agent_ref,
            revision: pin.revision,
            digest: pin.digest,
            binding_revision: pin.binding_revision,
        }
    }
}

impl TryFrom<HarnessBinding> for aw_control::HarnessBinding {
    type Error = Error;
    fn try_from(binding: HarnessBinding) -> Result<Self> {
        let projection = Self {
            agent_ref: aw_control::AgentRef::new(binding.agent_ref)
                .map_err(|_| Error::Storage("invalid stored harness Agent"))?,
            revision: aw_control::HarnessRevisionRef::new(binding.revision)
                .map_err(|_| Error::Storage("invalid stored harness revision"))?,
            digest: binding.digest,
            binding_revision: binding.binding_revision.into(),
        };
        projection
            .validate()
            .map_err(|_| Error::Storage("invalid stored harness binding"))?;
        Ok(projection)
    }
}

// At most one dispatch per Session. Missing after drop or restart.
pub(crate) struct LiveInput {
    pub request: String,
    pub segment: aw_agent_core::AuthoritySegment,
}
pub(crate) type LiveInputs = std::collections::BTreeMap<String, LiveInput>;

/// Retain only while driving the original verified Input. Drop withdraws the
/// live witness; it neither settles nor replays the durable dispatch.
#[must_use]
pub struct HarnessInputDispatch {
    store: SessionStore,
    session: String,
}

impl Drop for HarnessInputDispatch {
    fn drop(&mut self) {
        if let Ok(mut live) = self.store.inner.harness_inputs.lock() {
            live.remove(&self.session);
        }
    }
}

impl SessionStore {
    fn live_harness_inputs(&self) -> Result<std::sync::MutexGuard<'_, LiveInputs>> {
        self.inner
            .harness_inputs
            .lock()
            .map_err(|_| Error::Storage("live harness Input lock poisoned"))
    }

    /// Scoped counterpart to the original local owner's Accepted → Dispatching
    /// transition. A second runner cannot issue a witness from an old receipt.
    pub fn dispatch_harness_input(
        &self,
        owner: &PrincipalId,
        input: &crate::ActorInputAdmission,
        segment: aw_agent_core::AuthoritySegment,
    ) -> Result<HarnessInputDispatch> {
        use crate::InputAdmissionState::{Accepted, Dispatching};
        segment.validate()?;
        if !input.request_id.starts_with("qi_")
            || input.participant.is_some()
            || segment.evidence.is_some()
            || segment.ordinal != 1
            || segment.boundary != aw_agent_core::AuthorityBoundaryKind::Input
            || segment.boundary_id != format!("input:{}:{}", input.message_id, input.message_id)
        {
            return Err(Error::Conflict(
                "harness dispatch requires its original queued Input segment",
            ));
        }
        let mut live = self.live_harness_inputs()?;
        if live.contains_key(&input.session_id) {
            return Err(Error::Conflict("harness Input already dispatching"));
        }
        self.actor_input_transition(owner, input, Accepted, Dispatching)?;
        live.insert(
            input.session_id.clone(),
            LiveInput {
                request: input.request_id.clone(),
                segment,
            },
        );
        Ok(HarnessInputDispatch {
            store: self.clone(),
            session: input.session_id.clone(),
        })
    }
}

/// Original publication is recovered before any native preparation.
pub enum HarnessActivationStart {
    Replay(aw_control::HarnessActivationReceipt),
    Prepared(PreparedHarnessActivation),
}

/// A concurrent replay is factual recovery and must never install old handles.
pub enum HarnessActivationCommit {
    Applied(aw_control::HarnessActivationReceipt),
    Replayed(aw_control::HarnessActivationReceipt),
}

/// Store-bound preflight. Final publication repeats all mutable owner checks.
/// No executable handles or authority serialize through this capability.
pub struct PreparedHarnessActivation {
    store: SessionStore,
    caller: PrincipalId,
    origin_ref: Box<str>,
    operation_key: Box<str>,
    child: Option<Box<ChildActivation>>,
    request: aw_control::ActivateHarnessRequest,
    expected: HarnessExecutionPin,
    next: HarnessExecutionPin,
    fence: ActivationFence,
    overlap_checked: bool,
}

struct ChildActivation {
    creation_key: aw_control::OperationKey,
    actor: PrincipalId,
}

impl PreparedHarnessActivation {
    fn creation_key(&self) -> Option<&aw_control::OperationKey> {
        self.child.as_ref().map(|child| &child.creation_key)
    }

    pub fn agent_ref(&self) -> &str {
        self.request.agent_ref.as_str()
    }

    /// Reauthorize a queued preflight before native installation. A replay is
    /// factual; a fresh publication must still belong to the original epochs.
    pub fn resume(
        self,
        store: &SessionStore,
        caller: &PrincipalId,
        origin_ref: &str,
    ) -> Result<HarnessActivationStart> {
        if !store.shares_owner(&self.store)
            || caller != &self.caller
            || origin_ref != self.origin_ref.as_ref()
        {
            return Err(Error::Denied(
                "native activation belongs to another host context",
            ));
        }
        self.resume_original(store)
    }

    /// Hand off a parent-issued preflight only to the selected child's original
    /// stable runtime principal. Reauthorize publication with the issuing principal.
    pub fn resume_on_driver(
        self,
        store: &SessionStore,
        actor: &PrincipalId,
        agent_ref: &str,
    ) -> Result<HarnessActivationStart> {
        self.require_driver(store, actor, agent_ref)?;
        self.resume_original(store)
    }

    /// Guard native resolution before disclosing any candidate to a driver.
    pub fn require_driver(
        &self,
        store: &SessionStore,
        actor: &PrincipalId,
        agent_ref: &str,
    ) -> Result<()> {
        let (principal, origin) = match &self.child {
            Some(child) => (&child.actor, self.agent_ref()),
            None => (&self.caller, self.origin_ref.as_ref()),
        };
        if !store.shares_owner(&self.store) || actor != principal || agent_ref != origin {
            return Err(Error::Denied("activation belongs to another driver"));
        }
        Ok(())
    }

    fn resume_original(self, store: &SessionStore) -> Result<HarnessActivationStart> {
        let start = store.harness_activate_prepare(
            &self.caller,
            &self.origin_ref,
            &self.operation_key,
            &self.request,
            self.creation_key(),
        )?;
        if let HarnessActivationStart::Prepared(fresh) = &start {
            self.require_current(&fresh.fence, &fresh.expected, &fresh.next)?;
        }
        Ok(start)
    }

    fn require_current(
        &self,
        fence: &ActivationFence,
        expected: &HarnessExecutionPin,
        next: &HarnessExecutionPin,
    ) -> Result<()> {
        if fence != &self.fence || expected != &self.expected || next != &self.next {
            return Err(Error::Conflict(
                "native activation preparation became stale",
            ));
        }
        Ok(())
    }

    pub fn expected_pin(&self) -> &HarnessExecutionPin {
        &self.expected
    }

    pub fn next_pin(&self) -> &HarnessExecutionPin {
        &self.next
    }

    pub fn commit(self) -> Result<HarnessActivationCommit> {
        let mut overlap_checked = self.overlap_checked;
        loop {
            // The dispatch cannot withdraw between its check and the binding CAS.
            let live = self.store.live_harness_inputs()?;
            let mut connection = self.store.connection()?;
            let transaction = db(connection
                .conn
                .transaction_with_behavior(TransactionBehavior::Immediate))?;
            let operation = host_operation::HostHarnessActivationOperation::prepare(
                &transaction,
                &self.caller,
                &self.origin_ref,
                &self.operation_key,
                &self.request,
                self.creation_key(),
            )?;
            if let Some(receipt) = operation.replay_in(&transaction)? {
                db(transaction.commit())?;
                return Ok(HarnessActivationCommit::Replayed(receipt));
            }
            let ActivationState {
                scope,
                expected,
                next,
                fence,
                overlap,
            } = activation_state_in(
                &transaction,
                connection.process.as_ref(),
                &live,
                &self.caller,
                &self.request,
            )?;
            self.require_current(&fence, &expected, &next)?;
            if let Some(pair) = overlap.filter(|_| !overlap_checked) {
                // Work entered after idle preflight. Read immutable payloads off-lock,
                // then recheck the original replay, authority and custody before CAS.
                drop(transaction);
                drop(connection);
                drop(live);
                harness::require_stateless_overlap(&self.store, pair)?;
                overlap_checked = true;
                continue;
            }
            let changed = db(transaction.execute(
                "UPDATE agent_state_current
                 SET desired_harness_revision=?1,harness_binding_rev=?2
                 WHERE session_id=?3 AND branch_id=?4
                   AND desired_harness_revision=?5 AND harness_binding_rev=?6",
                params![
                    next.revision,
                    next.binding_revision,
                    scope.session,
                    scope.branch,
                    expected.revision,
                    expected.binding_revision
                ],
            ))?;
            if changed != 1 {
                return Err(Error::Conflict("harness binding changed concurrently"));
            }
            agent_owner::changed(
                &transaction,
                agent_owner::AgentKey::new(&scope.session, &scope.branch),
            )?;
            let receipt = operation.record_in(&transaction, &next)?;
            db(transaction.commit())?;
            self.store.signal_event_wake();
            return Ok(HarnessActivationCommit::Applied(receipt));
        }
    }
}

// Both values come from owners already checked in the publication transaction.
#[derive(PartialEq, Eq)]
struct ActivationFence {
    store_generation: Option<u64>,
    writer_epoch: u64,
}

struct ActivationState {
    scope: harness::Scope,
    expected: HarnessExecutionPin,
    next: HarnessExecutionPin,
    fence: ActivationFence,
    overlap: Option<[harness::Candidate; 2]>,
}

fn activation_state_in(
    connection: &Connection,
    process: Option<&crate::coordination::ProcessIdentity>,
    live: &LiveInputs,
    caller: &PrincipalId,
    request: &aw_control::ActivateHarnessRequest,
) -> Result<ActivationState> {
    let scope = harness::authorize_origin(connection, caller, request.agent_ref.as_str(), false)?;
    let agent = agent_owner::AgentKey::new(&scope.session, &scope.branch);
    agent_owner::authorize_permission(connection, caller, agent, AgentPermission::Manage)?;
    let writer =
        workspace_writer::require_workspace_writer_for_session(connection, &scope.session)?;
    if agent_owner::lifecycle(connection, agent)?.0 != "open" {
        return Err(Error::Denied("harness activation requires an open Agent"));
    }
    let Some((revision, generation)) =
        selected_revision_in(connection, &scope.session, &scope.branch)?
    else {
        return Err(Error::Conflict(
            "native activation requires an already adopted harness",
        ));
    };
    let before = harness::candidate_in(connection, caller, &scope, &revision)?;
    let expected = before.execution_pin(generation)?;
    if expected.binding_revision != request.expected_binding.get() {
        return Err(Error::Conflict("harness expected binding changed"));
    }
    if expected.binding_revision >= i64::MAX as u64 {
        return Err(Error::Limit("harness binding revision exhausted"));
    }
    let after = harness::candidate_in(connection, caller, &scope, request.revision.as_str())?;
    let next = after.execution_pin(generation + 1)?;
    let running = overlapping_operation_in(
        connection,
        agent,
        process,
        writer.writer_epoch,
        &expected,
        live.get(&scope.session),
    )?;
    let overlaps = require_activation_quiescence_in(
        connection,
        &scope.session,
        &scope.branch,
        &expected,
        running.as_deref(),
    )?;
    Ok(ActivationState {
        scope,
        expected,
        next,
        fence: ActivationFence {
            store_generation: process.map(|p| p.store_generation),
            writer_epoch: writer.writer_epoch,
        },
        overlap: overlaps.then_some([before, after]),
    })
}

// Only the replaced generation's first ordinary attempt can cross publication.
// Its Run pin remains immutable; no subsequent attempt inherits the exemption.
fn overlapping_operation_in(
    connection: &Connection,
    agent: agent_owner::AgentKey<'_>,
    process: Option<&crate::coordination::ProcessIdentity>,
    writer_epoch: u64,
    replacing: &HarnessExecutionPin,
    live: Option<&LiveInput>,
) -> Result<Option<String>> {
    let branch = crate::branch_in(connection, agent.session, agent.branch)?;
    let Some(run) = branch.active_run else {
        actor_queue::require_queue_boundary_in(connection, agent.session, None)?;
        return Ok(None);
    };
    let process = process.ok_or(Error::Conflict(
        "active Turn requires its original Store Process",
    ))?;
    crate::coordination::validate_process(connection, process)?;
    let operation = db(connection
        .query_row(
            "SELECT o.id FROM runs r JOIN run_harness h ON h.run_id=r.id
         JOIN llm_operations o ON o.id=r.operation_id
         JOIN llm_attempts a ON a.run_id=r.id AND a.operation_id=o.id
         WHERE r.id=?1 AND r.session_id=?2 AND r.branch_id=?3 AND r.prompt_node=?4
           AND r.status='running' AND r.attach_status='pending' AND r.attempt_no=1
           AND r.owner_process_id=?5 AND r.owner_store_generation=?6
           AND r.produced_from_writer_epoch=?7 AND r.event_input_delivery_id IS NULL
           AND h.revision=?8 AND h.binding_revision=?9
           AND o.state='running' AND o.kind='interactive' AND o.routing_operation_id IS NULL
           AND a.dispatch_state IN ('admitted','provider_started','provider_settled')",
            params![
                run,
                agent.session,
                agent.branch,
                branch.head,
                process.process_id,
                process.store_generation,
                writer_epoch,
                replacing.revision,
                replacing.binding_revision
            ],
            |row| row.get(0),
        )
        .optional())?
    .ok_or(Error::Conflict(
        "active Turn cannot span this harness activation",
    ))?;
    actor_queue::require_queue_boundary_in(
        connection,
        agent.session,
        live.map(|input| (run.as_str(), process, input)),
    )?;
    Ok(Some(operation))
}

// Summary and side/title calls keep their own admission boundaries.
fn require_tool_free_boundary_in(
    connection: &Connection,
    session: &str,
    branch: &str,
    replacing: Option<&HarnessExecutionPin>,
) -> Result<bool> {
    let auxiliary =
        crate::auxiliary::require_change_boundary_in(connection, session, branch, replacing)?;
    let summary = crate::context::operations::require_change_boundary_in(
        connection,
        agent_owner::AgentKey::new(session, branch),
        replacing,
    )?;
    Ok(auxiliary || summary)
}

fn require_activation_quiescence_in(
    connection: &Connection,
    session: &str,
    branch: &str,
    replacing: &HarnessExecutionPin,
    running: Option<&str>,
) -> Result<bool> {
    let overlaps = require_tool_free_boundary_in(connection, session, branch, Some(replacing))?;
    // Original outstanding work owns its own selection. Historical budgets and
    // retained settled worktrees do not imply a running native implementation.
    // Unlike stoppable autonomous waits, expired interactive offers cannot be cleared.
    let outstanding: bool = db(connection.query_row(
        &format!("SELECT
         EXISTS(SELECT 1 FROM pipeline_runs
           WHERE session_id=?1 AND branch_id=?2
             AND state IN ('admitted','running_external','waiting_approval'))
         OR EXISTS(SELECT 1 FROM pipeline_harness_constraints h JOIN pipeline_runs r ON r.id=h.pipeline_run_id
           WHERE h.session_id=?1 AND h.branch_id=?2
             AND r.state IN ('admitted','running_external','waiting_approval'))
         OR EXISTS(SELECT 1 FROM pipeline_step_attempts
           WHERE kind='agent' AND state='started'
             AND agent_session_id=?1 AND agent_branch_id=?2)
         OR EXISTS(SELECT 1 FROM routing_operations o
           WHERE session_id=?1 AND branch_id=?2
             AND (state IN ('admitted','classifier_started','unknown_external_effect')
               OR (state='selected' AND consumed_at IS NULL)
               OR EXISTS(SELECT 1 FROM routing_attempts a
                 WHERE a.operation_id=o.id AND a.state IN ('started','unknown_external_effect'))))
         OR EXISTS(SELECT 1 FROM planner_operations
           WHERE parent_session_id=?1 AND parent_branch_id=?2
             AND state IN ('admitted','started','planned','running','unknown'))
         OR EXISTS(SELECT 1 FROM review_operations
           WHERE parent_session_id=?1 AND parent_branch_id=?2
             AND state IN ('admitted','started','unknown'))
         OR EXISTS(SELECT 1 FROM planner_task_runs WHERE child_session_id=?1 AND state='running')
         OR EXISTS(SELECT 1 FROM delegation_child_allocations a JOIN delegation_roots r ON r.id=a.root_id
           WHERE ((a.parent_session_id=?1 AND a.parent_branch_id=?2) OR a.child_session_id=?1
             OR (r.root_session_id=?1 AND r.root_branch_id=?2))
             AND a.state IN ('reserved','bound','running'))
         OR EXISTS(SELECT 1 FROM delegation_model_attempts a JOIN delegation_roots r ON r.id=a.root_id
           WHERE (a.child_session_id=?1 OR (r.root_session_id=?1 AND r.root_branch_id=?2))
             AND a.state IN ('started','unknown'))
         OR EXISTS(SELECT 1 FROM delegation_routing_attempts a JOIN delegation_roots r ON r.id=a.root_id
           WHERE r.root_session_id=?1 AND r.root_branch_id=?2 AND a.state IN ('started','unknown'))
         OR EXISTS(SELECT 1 FROM subagent_sessions
           WHERE ((parent_session_id=?1 AND parent_branch_id=?2) OR child_session_id=?1)
             AND state IN ('admitted','running'))
         OR EXISTS(SELECT 1 FROM subagent_execution_bindings
           WHERE ((parent_session_id=?1 AND parent_branch_id=?2) OR child_session_id=?1)
             AND state IN ('planned','ready','cleanup_planned','unknown'))
         OR EXISTS(SELECT 1 FROM retry_schedules s JOIN llm_operations o ON o.id=s.operation_id
           WHERE o.session_id=?1 AND (o.origin_branch_id=?2
             OR EXISTS(SELECT 1 FROM runs r WHERE r.operation_id=o.id AND r.session_id=?1 AND r.branch_id=?2)
             OR EXISTS(SELECT 1 FROM branches b WHERE b.session_id=?1 AND b.id=?2 AND b.head=o.origin_head))
             AND (s.state IN ('scheduled','claimed','blocked')
               OR (s.state='waiting_user' AND coalesce(?4 < {},1))))
         OR EXISTS(SELECT 1 FROM llm_operations o
           WHERE o.session_id=?1 AND (o.origin_branch_id=?2
             OR EXISTS(SELECT 1 FROM runs r WHERE r.operation_id=o.id AND r.session_id=?1 AND r.branch_id=?2)
             OR EXISTS(SELECT 1 FROM branches b WHERE b.session_id=?1 AND b.id=?2 AND b.head=o.origin_head))
             AND o.state IN ('running','needs_attention','retry_scheduled')
             AND o.id IS NOT ?3)", crate::durability::RETRY_DEADLINE),
        params![session, branch, running, crate::now()], |row| row.get(0),
    ))?;
    if outstanding {
        return Err(Error::Conflict(
            "harness activation requires original workflow and retry custody to settle",
        ));
    }
    Ok(overlaps || running.is_some())
}

fn selected_revision_in(
    connection: &Connection,
    session: &str,
    branch: &str,
) -> Result<Option<(String, u64)>> {
    let (revision, generation): (Option<String>, u64) = db(connection.query_row(
        "SELECT desired_harness_revision,harness_binding_rev FROM agent_state_current
         WHERE session_id=?1 AND branch_id=?2",
        params![session, branch],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ))?;
    stored_selection(revision, generation)
}

fn stored_selection(revision: Option<String>, generation: u64) -> Result<Option<(String, u64)>> {
    match revision {
        None if generation == 0 => Ok(None),
        Some(revision) if generation > 0 => Ok(Some((revision, generation))),
        _ => Err(Error::Storage("invalid stored harness binding")),
    }
}

fn resolve_pin_in(
    connection: &Connection,
    caller: &PrincipalId,
    scope: &harness::Scope,
    (revision, binding_revision): (String, u64),
) -> Result<HarnessExecutionPin> {
    let digest = harness::candidate_digest_in(connection, caller, scope, &revision)?;
    let pin = HarnessExecutionPin {
        revision,
        digest,
        binding_revision,
    };
    pin.validate()?;
    Ok(pin)
}

fn current_pin_in(
    connection: &Connection,
    caller: &PrincipalId,
    scope: &harness::Scope,
) -> Result<Option<HarnessExecutionPin>> {
    selected_revision_in(connection, &scope.session, &scope.branch)?
        .map(|selected| resolve_pin_in(connection, caller, scope, selected))
        .transpose()
}

fn turn_selection_in(
    connection: &Connection,
    authority: &turn_observation::ReadAuthority,
    turn_id: u64,
) -> Result<Option<(String, u64)>> {
    // Both callers have already found this local Turn in the same transaction.
    let (revision, generation) = db(connection
        .query_row(
            "SELECT h.revision,h.binding_revision FROM runs r
             JOIN run_harness h ON h.run_id=r.id
             WHERE r.session_id=?1 AND r.branch_id=?2 AND r.turn_id=?3",
            params![authority.session, authority.branch, turn_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional())?
    .ok_or(Error::Storage("missing admitted harness constraint"))?;
    stored_selection(revision, generation)
}

fn binding_read_scope(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    target_ref: &str,
) -> Result<harness::Scope> {
    if origin_ref != target_ref {
        harness::authorize_origin(connection, caller, origin_ref, false)?;
    }
    harness::authorize_origin(connection, caller, target_ref, false)
}

/// Called after the original Agent/Turn disclosure check, in the same transaction.
/// A private candidate may be inaccessible to a caller who can still view the job.
pub(crate) fn job_harness_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    agent_ref: &str,
    authority: &turn_observation::ReadAuthority,
    turn_id: Option<u64>,
    missing_turn: bool,
) -> Result<(aw_control::HarnessSelection, Option<[u8; 32]>)> {
    let read = || {
        let scope = binding_read_scope(connection, caller, origin_ref, agent_ref)?;
        let selection = match turn_id {
            Some(_) if missing_turn => None,
            Some(turn) => turn_selection_in(connection, authority, turn)?,
            None => selected_revision_in(connection, &scope.session, &scope.branch)?,
        };
        let Some((revision, binding_revision)) = selection else {
            return Ok((aw_control::HarnessSelection::Unbound, None));
        };
        let (candidate, source) =
            harness::candidate_with_authority_in(connection, caller, &scope, &revision)?;
        let pin = candidate.execution_pin(binding_revision)?;
        let binding = HarnessBinding::from_pin(agent_ref.to_owned(), pin).try_into()?;
        Ok((
            aw_control::HarnessSelection::Bound(binding),
            Some(source.access_generation),
        ))
    };
    match read() {
        Err(Error::Denied(_)) => Ok((aw_control::HarnessSelection::Unavailable, None)),
        result => result,
    }
}

/// Check the originally disclosed candidate, not the Agent's newer selection.
pub(crate) fn require_job_harness_view_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    agent_ref: &str,
    selection: &aw_control::HarnessSelection,
) -> Result<()> {
    if let aw_control::HarnessSelection::Bound(binding) = selection {
        let scope = binding_read_scope(connection, caller, origin_ref, agent_ref)?;
        require_candidate_digest_in(
            connection,
            caller,
            &scope,
            binding.revision.as_str(),
            &binding.digest,
        )?;
    }
    Ok(())
}

/// The original operation owner records an explicit selection, even when unbound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HarnessConstraint {
    Unbound,
    Exact(HarnessExecutionPin),
}

pub(crate) fn current_constraint_in(
    connection: &Connection,
    caller: &PrincipalId,
    session: &str,
    branch: &str,
) -> Result<HarnessConstraint> {
    let Some(selected) = selected_revision_in(connection, session, branch)? else {
        return Ok(HarnessConstraint::Unbound);
    };
    let scope = harness::authorize_agent(
        connection,
        caller,
        agent_owner::AgentKey::new(session, branch),
    )?;
    resolve_pin_in(connection, caller, &scope, selected).map(HarnessConstraint::Exact)
}

pub(crate) fn constraint_from_run_in(
    connection: &Connection,
    run: &str,
) -> Result<HarnessConstraint> {
    let (revision, digest, binding_revision) = db(connection
        .query_row(
            "SELECT h.revision,c.digest,h.binding_revision
             FROM runs r LEFT JOIN run_harness h ON h.run_id=r.id
             LEFT JOIN harness_candidates c ON c.revision=h.revision
             WHERE r.id=?1",
            [run],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional())?
    .ok_or(Error::Denied("original admitted run is unavailable"))?;
    HarnessConstraint::from_stored(revision, digest, binding_revision)
}

/// Access to a retained source candidate, without claiming native execution of
/// its instructions or limits. Operation owners establish the source identity.
pub(crate) fn authorize_constraint_in(
    connection: &Connection,
    caller: &PrincipalId,
    session: &str,
    branch: &str,
    constraint: &HarnessConstraint,
) -> Result<Option<HarnessBinding>> {
    let HarnessConstraint::Exact(expected) = constraint else {
        return Ok(None);
    };
    expected.validate()?;
    let reference =
        agent_owner::canonical_ref(connection, agent_owner::AgentKey::new(session, branch))?;
    let scope = harness::authorize_origin(connection, caller, &reference, false)?;
    let digest = require_candidate_digest_in(
        connection,
        caller,
        &scope,
        &expected.revision,
        &expected.digest,
    )?;
    Ok(Some(HarnessBinding {
        agent_ref: reference,
        revision: expected.revision.clone(),
        digest,
        binding_revision: expected.binding_revision,
    }))
}

fn require_candidate_digest_in(
    connection: &Connection,
    caller: &PrincipalId,
    scope: &harness::Scope,
    revision: &str,
    expected: &str,
) -> Result<String> {
    let digest = harness::candidate_digest_in(connection, caller, scope, revision)?;
    if digest != expected {
        return Err(Error::Storage(
            "admitted harness digest differs from candidate",
        ));
    }
    Ok(digest)
}

/// A paid decision keeps an active source Turn's provenance. A new ordinary
/// decision uses the current default; workflow-bound decisions resolve their
/// original receipt separately before calling the common admission owner.
#[cfg(feature = "routing")]
pub(crate) fn source_constraint_in(
    connection: &rusqlite::Transaction<'_>,
    caller: &PrincipalId,
    source: &crate::BranchInfo,
) -> Result<HarnessConstraint> {
    let session = &source.session_id;
    crate::authorize(connection, session, caller, true)?;
    crate::context::authorize_node(connection, session, &source.head, caller)?;
    let constraint = if let Some(run) = source.active_run.as_deref() {
        let owned: bool = db(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM runs
             WHERE id=?1 AND session_id=?2 AND branch_id=?3 AND status='running')",
            params![run, session, source.id],
            |row| row.get(0),
        ))?;
        if !owned {
            return Err(Error::Storage("source Turn does not belong to its Agent"));
        }
        constraint_from_run_in(connection, run)?
    } else {
        current_constraint_in(connection, caller, session, &source.id)?
    };
    authorize_constraint_in(connection, caller, session, &source.id, &constraint)?;
    Ok(constraint)
}

/// Exact working execution additionally requires the real native preparation.
pub(crate) fn validate_constraint_in(
    connection: &Connection,
    caller: &PrincipalId,
    session: &str,
    branch: &str,
    constraint: &HarnessConstraint,
    prepared: Option<&HarnessExecutionPin>,
) -> Result<Option<HarnessBinding>> {
    let binding = authorize_constraint_in(connection, caller, session, branch, constraint)?;
    constraint.require_prepared(prepared)?;
    Ok(binding)
}

impl HarnessConstraint {
    pub(crate) fn from_stored(
        revision: Option<String>,
        digest: Option<String>,
        binding_revision: Option<u64>,
    ) -> Result<Self> {
        match (revision, digest, binding_revision) {
            (None, None, Some(0)) => Ok(Self::Unbound),
            (Some(revision), Some(digest), Some(binding_revision)) => {
                let pin = HarnessExecutionPin {
                    revision,
                    digest,
                    binding_revision,
                };
                pin.validate()
                    .map_err(|_| Error::Storage("invalid stored harness pin"))?;
                Ok(Self::Exact(pin))
            }
            _ => Err(Error::Storage("missing or invalid harness constraint")),
        }
    }

    pub(crate) fn stored_parts(&self) -> Result<(Option<&str>, u64)> {
        match self {
            Self::Unbound => Ok((None, 0)),
            Self::Exact(pin) => {
                pin.validate()?;
                Ok((Some(pin.revision.as_str()), pin.binding_revision))
            }
        }
    }

    pub(crate) fn require_prepared(&self, prepared: Option<&HarnessExecutionPin>) -> Result<()> {
        match self {
            Self::Unbound if prepared.is_none() => Ok(()),
            Self::Unbound => Err(Error::Conflict("operation has no exact harness selection")),
            Self::Exact(expected) => {
                let prepared = prepared.ok_or(Error::Denied(
                    "selected harness requires its exact native preparation",
                ))?;
                prepared.validate()?;
                if prepared != expected {
                    return Err(Error::Conflict(
                        "prepared harness differs from operation constraint",
                    ));
                }
                Ok(())
            }
        }
    }
}

pub(crate) fn require_open_admission_in(
    connection: &Connection,
    session: &str,
    branch: &str,
) -> Result<()> {
    let (lifecycle, admission) =
        agent_owner::lifecycle(connection, agent_owner::AgentKey::new(session, branch))?;
    if lifecycle != "open" || admission != "open" {
        return Err(Error::Denied("harness Agent is not open for admission"));
    }
    Ok(())
}

/// Authorize the original target and candidate. Only a journaled admission can pin an older selection.
pub(crate) fn require_native_scope_in(
    connection: &Connection,
    caller: &PrincipalId,
    target: agent_owner::AgentKey<'_>,
    native: &HarnessExecutionScope,
    admitted: Option<&HarnessExecutionPin>,
) -> Result<()> {
    use agent_owner::AgentKey;
    let binding = native.binding();
    if AgentKey::new(binding.session_id(), binding.branch_id()) != target {
        return Err(Error::Denied("native harness belongs to a different Agent"));
    }
    let scope = harness::authorize_origin(connection, caller, binding.canonical_ref(), false)?;
    if AgentKey::new(&scope.session, &scope.branch) != target {
        return Err(Error::Denied(
            "native harness canonical Agent differs from target",
        ));
    }
    require_open_admission_in(connection, target.session, target.branch)?;
    if let Some(pin) = admitted {
        if pin != native.pin() {
            return Err(Error::Conflict(
                "prepared harness differs from original admission",
            ));
        }
        require_candidate_digest_in(connection, caller, &scope, &pin.revision, &pin.digest)?;
    } else if current_pin_in(connection, caller, &scope)?.as_ref() != Some(native.pin()) {
        return Err(Error::Conflict(
            "prepared harness differs from current selection",
        ));
    }
    Ok(())
}

pub(crate) fn retry_constraint_in(
    connection: &Connection,
    caller: &PrincipalId,
    operation: &str,
    claim: Option<&crate::durability::RetryFence>,
    ceilings: crate::RetryCeilings,
) -> Result<HarnessConstraint> {
    let row: Option<(String, String, String, String, String)> = db(connection
        .query_row(
            "SELECT session_id,origin_head,actor,state,retry_policy_json
         FROM llm_operations WHERE id=?1",
            [operation],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .optional())?;
    let (session, head, actor, state, policy) = row.ok_or(Error::Denied(
        "retry operation is unavailable or not permitted",
    ))?;
    crate::authorize(connection, &session, caller, true)?;
    crate::durability::require_retry_actor(caller, &actor)?;
    crate::durability::require_retry_admission_in(connection, caller, &session, operation)?;
    crate::context::authorize_node(connection, &session, &head, caller)?;
    if !matches!(
        state.as_str(),
        "interrupted" | "failed" | "needs_attention" | "retry_scheduled"
    ) {
        return Err(Error::Conflict("operation is not awaiting retry"));
    }
    let policy: crate::RetryPolicy = crate::decode(&policy)?;
    let attempts: u32 = db(connection.query_row(
        "SELECT count(*) FROM llm_attempts WHERE operation_id=?1",
        [operation],
        |row| row.get(0),
    ))?;
    let at = crate::now();
    policy.require_retry_in(connection, operation, attempts, ceilings, at)?;
    if let Some(projection) = claim.and_then(|f| f.startup) {
        crate::durability::require_startup_in(
            connection, operation, &policy, ceilings, projection,
        )?;
    }
    let authorized: bool = match (&policy.mode, claim) {
        // Recovery can offer an interactive retry. Only authorize_retry
        // records the original actor's confirmation for this exact attempt.
        (crate::RetryMode::Interactive, None) => db(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM retry_schedules s JOIN commit_log c
             ON c.entity_type='llm_operation' AND c.entity_id=s.operation_id
             WHERE s.operation_id=?1 AND s.state='waiting_user' AND s.next_attempt_no=?2
             AND c.kind='llm.retry_authorized' AND c.actor=?3
             AND c.store_id=(SELECT value FROM store_meta WHERE key='store_id')
             AND json_extract(c.payload_json,'$.next_attempt')=s.next_attempt_no)",
            params![operation, attempts + 1, caller.as_str()],
            |row| row.get(0),
        ))?,
        (crate::RetryMode::Autonomous, Some(fence))
            if fence.next == attempts + 1
                && (fence.startup.and_then(|proof| proof.tool_turn()).is_some()
                    || policy.permits_claim_in(connection, operation)?) =>
        {
            db(connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM retry_schedules WHERE operation_id=?1
             AND state='claimed' AND claimed_by_client=?2 AND claim_generation=?3
             AND generation=?3 AND next_attempt_no=?4 AND due_at<=?5)",
                params![operation, fence.client, fence.generation, fence.next, at],
                |row| row.get(0),
            ))?
        }
        _ => false,
    };
    if !authorized {
        return Err(Error::Denied(
            "retry requires the original authorization or current due claim",
        ));
    }
    let run: String = db(connection
        .query_row(
            "SELECT id FROM runs WHERE operation_id=?1 ORDER BY attempt_no LIMIT 1",
            [operation],
            |row| row.get(0),
        )
        .optional())?
    .ok_or(Error::Storage(
        "retry operation has no original admitted run",
    ))?;
    constraint_from_run_in(connection, &run)
}

pub(crate) fn record_constraint_in(
    connection: &Connection,
    run: &str,
    constraint: &HarnessConstraint,
) -> Result<()> {
    let (revision, binding_revision) = constraint.stored_parts()?;
    db(connection.execute(
        "INSERT INTO run_harness(run_id,revision,binding_revision) VALUES(?1,?2,?3)",
        params![run, revision, binding_revision],
    ))?;
    Ok(())
}

fn require_workflow_quiescence_in(
    connection: &Connection,
    session: &str,
    branch: &str,
) -> Result<()> {
    require_tool_free_boundary_in(connection, session, branch, None)?;
    // These original owner tables exist independently of compiled adapters.
    // Pending work without an exact target does not own every Agent.
    let outstanding: bool = db(connection.query_row(
        "SELECT
         EXISTS(SELECT 1 FROM pipeline_runs
           WHERE session_id=?1 AND branch_id=?2
             AND state IN ('admitted','running_external','waiting_approval'))
         OR EXISTS(SELECT 1 FROM pipeline_harness_constraints h JOIN pipeline_runs r ON r.id=h.pipeline_run_id
           WHERE h.session_id=?1 AND h.branch_id=?2
             AND r.state IN ('admitted','running_external','waiting_approval'))
         OR EXISTS(SELECT 1 FROM pipeline_step_attempts
           WHERE kind='agent' AND state='started'
             AND agent_session_id=?1 AND agent_branch_id=?2)
         OR EXISTS(SELECT 1 FROM routing_operations o
           WHERE session_id=?1 AND branch_id=?2
             AND (state IN ('admitted','classifier_started','unknown_external_effect')
               OR (state='selected' AND consumed_at IS NULL)
               OR EXISTS(SELECT 1 FROM routing_attempts a
                 WHERE a.operation_id=o.id AND a.state IN ('started','unknown_external_effect'))))
         OR EXISTS(SELECT 1 FROM planner_operations
           WHERE parent_session_id=?1 AND parent_branch_id=?2
             AND state IN ('admitted','started','planned','running','unknown'))
         OR EXISTS(SELECT 1 FROM review_operations
           WHERE parent_session_id=?1 AND parent_branch_id=?2
             AND state IN ('admitted','started','unknown'))
         OR EXISTS(SELECT 1 FROM planner_task_runs
           WHERE child_session_id=?1 AND state='running')
         OR EXISTS(SELECT 1 FROM delegation_roots
           WHERE root_session_id=?1 AND root_branch_id=?2 AND state='active')
         OR EXISTS(SELECT 1 FROM delegation_child_allocations
           WHERE ((parent_session_id=?1 AND parent_branch_id=?2) OR child_session_id=?1)
             AND state IN ('reserved','bound','running'))
         OR EXISTS(SELECT 1 FROM delegation_model_attempts
           WHERE child_session_id=?1 AND state IN ('started','unknown'))
         OR EXISTS(SELECT 1 FROM subagent_sessions
           WHERE ((parent_session_id=?1 AND parent_branch_id=?2) OR child_session_id=?1)
             AND state IN ('admitted','running'))
         OR EXISTS(SELECT 1 FROM subagent_execution_bindings
           WHERE ((parent_session_id=?1 AND parent_branch_id=?2) OR child_session_id=?1)
             AND state<>'removed')",
        params![session, branch],
        |row| row.get(0),
    ))?;
    if outstanding {
        return Err(Error::Conflict(
            "initial harness adoption requires original workflow and delegation custody to settle",
        ));
    }
    Ok(())
}

fn require_native_target(caller: &PrincipalId, agent_ref: &str, agent: &Agent) -> Result<()> {
    let execution = agent.execution_binding().ok_or(Error::Conflict(
        "native harness requires an Agent execution owner",
    ))?;
    if execution.canonical_ref() != agent_ref || agent.actor() != caller {
        return Err(Error::Conflict(
            "native harness target or caller differs from the Agent execution owner",
        ));
    }
    let scope = agent.journal_scope()?.ok_or(Error::Denied(
        "native harness requires its original journal",
    ))?;
    if scope.session_id != execution.session_id() || scope.branch_id != execution.branch_id() {
        return Err(Error::Conflict(
            "native harness journal differs from the Agent execution owner",
        ));
    }
    Ok(())
}

pub(crate) fn created_harness_child_in(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    creation_key: &aw_control::OperationKey,
) -> Result<aw_control::AgentRef> {
    let child = host_operation::created_child_in(connection, caller, origin_ref, creation_key)?;
    let scope = harness::authorize_origin(connection, caller, child.as_str(), false)?;
    agent_owner::authorize_permission(
        connection,
        caller,
        agent_owner::AgentKey::new(&scope.session, &scope.branch),
        AgentPermission::Manage,
    )?;
    current_pin_in(connection, caller, &scope)?
        .ok_or(Error::Conflict("child has no adopted harness"))?;
    Ok(child)
}

fn native_binding_scope(
    connection: &Connection,
    caller: &PrincipalId,
    origin_ref: &str,
    target_ref: &str,
) -> Result<harness::Scope> {
    let scope = binding_read_scope(connection, caller, origin_ref, target_ref)?;
    agent_owner::authorize_permission(
        connection,
        caller,
        agent_owner::AgentKey::new(&scope.session, &scope.branch),
        AgentPermission::Manage,
    )?;
    workspace_writer::require_workspace_writer_for_session(connection, &scope.session)?;
    Ok(scope)
}

impl SessionStore {
    /// Recheck an explicit local catch-up, not a publication or key replay.
    pub fn host_harness_check_install(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        selected: &HarnessBinding,
    ) -> Result<()> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let scope = native_binding_scope(&tx, caller, origin_ref, &selected.agent_ref)?;
        let agent = agent_owner::AgentKey::new(&scope.session, &scope.branch);
        if agent_owner::lifecycle(&tx, agent)?.0 != "open" {
            return Err(Error::Conflict(
                "harness installation requires an open Agent",
            ));
        }
        if !current_pin_in(&tx, caller, &scope)?.is_some_and(|pin| {
            pin.revision == selected.revision
                && pin.digest == selected.digest
                && pin.binding_revision == selected.binding_revision
        }) {
            return Err(Error::Conflict(
                "selected harness changed before installation",
            ));
        }
        actor_queue::require_structural_quiescence_in(&tx, &scope.session, &scope.branch)?;
        db(tx.commit())
    }

    /// Select a private child with a visible adopted binding under current Manage.
    pub fn created_harness_child(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        creation_key: &aw_control::OperationKey,
    ) -> Result<aw_control::AgentRef> {
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let child = created_harness_child_in(&transaction, caller, origin_ref, creation_key)?;
        db(transaction.commit())?;
        Ok(child)
    }

    /// Stage a keyed selection for the next eligible Turn. An ordinary Turn
    /// admitted on this Process can finish on its pin. Declared State on either
    /// side requires admitted work to drain. Replay never changes the selection.
    pub fn host_harness_activate_prepare(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        operation_key: &str,
        request: &aw_control::ActivateHarnessRequest,
    ) -> Result<HarnessActivationStart> {
        self.harness_activate_prepare(caller, origin_ref, operation_key, request, None)
    }

    /// Keep the selected private creation in custody through the binding CAS.
    pub fn child_harness_activate_prepare(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        creation_key: &aw_control::OperationKey,
        operation_key: &aw_control::OperationKey,
        request: &aw_control::ActivateHarnessRequest,
    ) -> Result<HarnessActivationStart> {
        self.harness_activate_prepare(
            caller,
            origin_ref,
            operation_key.as_str(),
            request,
            Some(creation_key),
        )
    }

    fn harness_activate_prepare(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        operation_key: &str,
        request: &aw_control::ActivateHarnessRequest,
        creation_key: Option<&aw_control::OperationKey>,
    ) -> Result<HarnessActivationStart> {
        let live = self.live_harness_inputs()?;
        let mut connection = self.connection()?;
        let transaction = db(connection.conn.transaction())?;
        let operation = host_operation::HostHarnessActivationOperation::prepare(
            &transaction,
            caller,
            origin_ref,
            operation_key,
            request,
            creation_key,
        )?;
        if let Some(receipt) = operation.replay_in(&transaction)? {
            db(transaction.commit())?;
            return Ok(HarnessActivationStart::Replay(receipt));
        }
        let ActivationState {
            expected,
            next,
            fence,
            overlap,
            scope,
        } = activation_state_in(
            &transaction,
            connection.process.as_ref(),
            &live,
            caller,
            request,
        )?;
        db(transaction.commit())?;
        drop(connection);
        drop(live);
        let overlap_checked = overlap.is_some();
        if let Some(pair) = overlap {
            harness::require_stateless_overlap(self, pair)?;
        }
        let child = match creation_key {
            Some(key) => Some(Box::new(ChildActivation {
                creation_key: key.clone(),
                actor: crate::stable_user_principal(&scope.user)?,
            })),
            None => None,
        };
        Ok(HarnessActivationStart::Prepared(
            PreparedHarnessActivation {
                store: self.clone(),
                caller: caller.clone(),
                origin_ref: origin_ref.into(),
                operation_key: operation_key.into(),
                child,
                request: request.clone(),
                expected,
                next,
                fence,
                overlap_checked,
            },
        ))
    }

    /// Trusted Store-only adoption. When installing on a native receiver, use
    /// [`Self::host_harness_bind_installation`] to fence the receiver at commit.
    pub fn host_harness_bind_native(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        target_ref: &str,
        revision: &str,
        digest: &str,
    ) -> Result<HarnessBinding> {
        self.bind_native(caller, origin_ref, target_ref, revision, digest, None)
    }

    /// Commit the receiver's exact prepared selection on its original Process.
    /// A fresh receiver can restore a stateless binding, not reconstruct State.
    pub fn host_harness_bind_installation(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        target_ref: &str,
        installation: &FrozenHarnessInstallation<'_>,
    ) -> Result<HarnessBinding> {
        require_native_target(caller, target_ref, installation.receiver())?;
        let pin = installation.pin();
        self.bind_native(
            caller,
            origin_ref,
            target_ref,
            &pin.revision,
            &pin.digest,
            Some(installation),
        )
    }

    fn bind_native(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        target_ref: &str,
        revision: &str,
        digest: &str,
        installation: Option<&FrozenHarnessInstallation<'_>>,
    ) -> Result<HarnessBinding> {
        let initial = HarnessExecutionPin {
            revision: revision.to_owned(),
            digest: digest.to_owned(),
            binding_revision: 1,
        };
        initial.validate()?;
        let incarnation = installation.map(|i| i.receiver().journal_owner_incarnation());
        let mut connection = self.connection()?;
        if let Some(owner) = incarnation {
            crate::coordination::require_journal_owner(connection.process.as_ref(), owner)?;
        }
        let transaction = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let scope = native_binding_scope(&transaction, caller, origin_ref, target_ref)?;
        let agent = agent_owner::AgentKey::new(&scope.session, &scope.branch);
        let candidate = harness::candidate_in(&transaction, caller, &scope, revision)?;
        if digest != candidate.digest {
            return Err(Error::Conflict(
                "native preparation differs from candidate digest",
            ));
        }
        let existing = current_pin_in(&transaction, caller, &scope)?;
        if installation.is_some_and(|i| {
            i.pin().binding_revision != existing.as_ref().map_or(1, |p| p.binding_revision)
        }) {
            return Err(Error::Conflict(
                "harness binding changed during native restoration",
            ));
        }
        if let Some(existing) = existing {
            if existing.revision != revision || existing.digest != digest {
                return Err(Error::Conflict(
                    "Agent adopted a different harness; restore requires its current exact selection",
                ));
            }
            db(transaction.commit())?;
            drop(connection);
            if candidate.declares_state(self)? {
                return Err(Error::Unavailable(
                    "native State recovery is required before restoring this harness",
                ));
            }
            return Ok(HarnessBinding::from_pin(target_ref.to_owned(), existing));
        }
        let (lifecycle, _) = agent_owner::lifecycle(&transaction, agent)?;
        if lifecycle != "open" {
            return Err(Error::Denied(
                "initial harness adoption requires an open Agent",
            ));
        }
        actor_queue::require_structural_quiescence_in(&transaction, &scope.session, &scope.branch)?;
        require_workflow_quiescence_in(&transaction, &scope.session, &scope.branch)?;
        let ran: bool = db(transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM runs WHERE session_id=?1 AND branch_id=?2)",
            params![scope.session, scope.branch],
            |row| row.get(0),
        ))?;
        if ran {
            return Err(Error::Conflict(
                "initial harness adoption requires an Agent without admitted Turns",
            ));
        }
        let changed = db(transaction.execute(
            "UPDATE agent_state_current
             SET desired_harness_revision=?1,harness_binding_rev=1
             WHERE session_id=?2 AND branch_id=?3
               AND desired_harness_revision IS NULL AND harness_binding_rev=0",
            params![revision, scope.session, scope.branch],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict(
                "initial harness binding changed concurrently",
            ));
        }
        agent_owner::changed(&transaction, agent)?;
        audit(
            &transaction,
            &scope.session,
            caller,
            "harness.bound",
            serde_json::json!({
                "branch_id": scope.branch,
                "revision": revision,
                "digest": digest,
                "binding_revision": 1,
            }),
        )?;
        db(transaction.commit())?;
        self.signal_event_wake();
        Ok(HarnessBinding::from_pin(target_ref.to_owned(), initial))
    }

    /// Check the original Agent and scoped journal before native preparation.
    pub fn require_native_receiver(
        &self,
        caller: &PrincipalId,
        target_ref: &str,
        agent: &Agent,
    ) -> Result<()> {
        require_native_target(caller, target_ref, agent)?;
        self.require_native_journal(agent)
    }

    /// Preflight an actual native receiver, not just its portable selection.
    pub fn require_native_journal(&self, agent: &Agent) -> Result<()> {
        crate::coordination::require_journal_owner(
            self.process_identity()?.as_ref(),
            agent.journal_owner_incarnation(),
        )
    }

    /// Check the current selection before advertising a receiver. This read-only
    /// snapshot does not replace the checks at Queue claim and Turn admission.
    pub fn check_current_harness(
        &self,
        caller: &PrincipalId,
        session: &str,
        branch: &str,
        installed: Option<&HarnessExecutionPin>,
    ) -> Result<()> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        agent_owner::authorize_permission(
            &tx,
            caller,
            agent_owner::AgentKey::new(session, branch),
            AgentPermission::View,
        )?;
        current_constraint_in(&tx, caller, session, branch)?
            .require_prepared(installed)
            .map_err(|_| Error::Unavailable("receiver lacks the current harness composition"))?;
        db(tx.commit())
    }

    /// Current private selection, with no executable-readiness assertion.
    pub fn host_harness_binding(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        target_ref: &str,
    ) -> Result<Option<HarnessBinding>> {
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let scope = binding_read_scope(&transaction, caller, origin_ref, target_ref)?;
        let result = current_pin_in(&transaction, caller, &scope)?
            .map(|pin| HarnessBinding::from_pin(target_ref.to_owned(), pin));
        db(transaction.commit())?;
        Ok(result)
    }

    /// Exact identity captured with original admission. None is honest absence,
    /// never a reconstructed or current-default historical association.
    pub fn host_harness_for_turn(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        turn_ref: &str,
    ) -> Result<Option<HarnessBinding>> {
        let (target_ref, turn_id) = host_operation::canonical_target(turn_ref, true)?;
        let turn_id = turn_id.ok_or(Error::Protocol("Turn reference is required"))?;
        let mut connection = self.connection()?;
        let transaction = db(connection.transaction())?;
        let authority =
            turn_observation::authorize_read_in(&transaction, caller, origin_ref, &target_ref)?;
        let scope = binding_read_scope(&transaction, caller, origin_ref, &target_ref)?;
        if turn_observation::metadata_in(&transaction, caller, &authority, turn_id)?.is_none() {
            db(transaction.commit())?;
            return Ok(None);
        }
        let stored = turn_selection_in(&transaction, &authority, turn_id)?;
        let result = stored
            .map(|selected| resolve_pin_in(&transaction, caller, &scope, selected))
            .transpose()?
            .map(|pin| HarnessBinding::from_pin(target_ref, pin));
        db(transaction.commit())?;
        Ok(result)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use aw_agent_core::{
        AccountOwner, BillingOwner, ContextCheck, CredentialCustody, InvocationIdentity, Outcome,
        TurnAdmission, TurnJournal, TurnRecord as Turn, TurnStart,
    };
    use aw_control::{
        ComponentBinding, ComponentRef, ComponentRole, HarnessDefinition, HarnessLimits,
    };
    use std::{
        collections::BTreeMap,
        path::{Path, PathBuf},
    };

    #[tokio::test]
    async fn child_activation_keeps_parent_receipt_and_original_worker() {
        let temp = PrivateTemp::new();
        let store = SessionStore::open(&temp.0).unwrap();
        let caller = PrincipalId::new("local").unwrap();
        let (session, _, parent) = create(&store, &caller, &temp.0);
        let user = store.known_user(&caller).unwrap().user_id;
        let actor = crate::stable_user_principal(&user).unwrap();
        let rev = store
            .host_harness_prepare(&caller, &parent, "prepare", definition())
            .unwrap()
            .revision;
        let creation_key = "create".parse().unwrap();
        let activation_key = "activate".parse().unwrap();
        let child = store
            .host_agent_create(
                &caller,
                &parent,
                "create",
                &crate::AgentCreateContext {
                    current_project_ref: store.agent_get(&caller, &parent).unwrap().project_ref,
                    current_agent_ref: Some(parent.clone()),
                    binding: session.binding,
                    auto_sandbox_ref: None,
                    request_id: None,
                    execution_site: "local".into(),
                },
                crate::AgentCreateRequest {
                    harness_revision: Some(rev.clone()),
                    ..Default::default()
                },
            )
            .unwrap()
            .canonical_ref;
        let request =
            aw_control::ActivateHarnessRequest::next_turn(child.parse().unwrap(), rev, 1.into());
        let prepare = || match store
            .child_harness_activate_prepare(
                &caller,
                &parent,
                &creation_key,
                &activation_key,
                &request,
            )
            .unwrap()
        {
            HarnessActivationStart::Prepared(activation) => activation,
            _ => panic!("unexpected replay"),
        };
        let staged = prepare();
        assert_ne!(caller, actor);
        assert!(staged.require_driver(&store, &caller, &child).is_err());
        assert!(staged.require_driver(&store, &actor, &parent).is_err());
        staged.require_driver(&store, &actor, &child).unwrap();

        // Revoke after the worker received its preflight, before the binding CAS.
        let membership = |status: &str| {
            store
                .connection()
                .unwrap()
                .execute(
                    "UPDATE domain_memberships SET status=?1 WHERE user_id=?2",
                    params![status, user],
                )
                .unwrap();
        };
        let observer = crate::ObservationCaller::with_selection(
            &caller,
            Some(crate::ChildObservation::Agent(&creation_key)),
        );
        let read = |target: &str, after: Option<&str>| {
            store.observation_read(
                crate::SnapshotContent::Full,
                observer,
                &parent,
                target,
                after,
            )
        };
        assert!(matches!(read(&parent, None), Err(Error::Denied(_))));
        let crate::ObservationOutcome::Snapshot {
            cursor,
            value:
                crate::ObservationValue::Agent {
                    selected_harness: aw_control::HarnessSelection::Bound(selected),
                    ..
                },
        } = read(&child, None).unwrap()
        else {
            panic!("missing selected child binding")
        };
        assert_eq!(selected.binding_revision.get(), 1);

        // Keep Agent View while withdrawing access to the private binding during a wait.
        let (comparison, _) = tokio::join!(
            biased;
            store.observation_watch(
                crate::SnapshotContent::Full, observer, &parent, &child, &cursor, 1000,
            ),
            async {
                membership("revoked");
                store.signal_event_wake();
            }
        );
        assert_eq!(comparison.unwrap(), crate::ObservationOutcome::Stale);
        assert!(matches!(
            read(&child, None).unwrap(),
            crate::ObservationOutcome::Snapshot {
                value: crate::ObservationValue::Agent {
                    selected_harness: aw_control::HarnessSelection::Unavailable,
                    ..
                },
                ..
            }
        ));
        assert!(matches!(staged.commit(), Err(Error::Denied(_))));
        membership("active");
        assert!(store
            .host_operation_get(&caller, &parent, "activate")
            .unwrap()
            .is_none());
        let HarnessActivationCommit::Applied(receipt) = prepare().commit().unwrap() else {
            panic!("expected publication")
        };
        assert_eq!(receipt.binding.binding_revision.get(), 2);
        assert_eq!(
            store
                .host_operation_get(&caller, &parent, "activate")
                .unwrap(),
            Some(crate::HostOperationReceipt::HarnessActivate(receipt))
        );
        assert!(store
            .host_operation_get(&actor, &child, "activate")
            .unwrap()
            .is_none());
    }

    fn pin(binding: &HarnessBinding) -> HarnessExecutionPin {
        HarnessExecutionPin {
            revision: binding.revision.clone(),
            digest: binding.digest.clone(),
            binding_revision: binding.binding_revision,
        }
    }

    pub(crate) struct PrivateTemp(pub(crate) PathBuf);
    impl PrivateTemp {
        pub(crate) fn new() -> Self {
            let path = std::env::temp_dir().join(crate::id("aw-harness-binding").unwrap());
            aw_platform::ensure_private_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for PrivateTemp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn create(
        store: &SessionStore,
        actor: &PrincipalId,
        root: &Path,
    ) -> (crate::SessionInfo, crate::BranchInfo, String) {
        let (session, branch) = store
            .create(
                actor,
                "harness admission",
                crate::SessionBinding {
                    working_directory: root.to_owned(),
                    tool_root: root.to_owned(),
                    system_prompt: "legacy instructions".into(),
                    profile_hint: "fixture".into(),
                    model_hint: "model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let reference = agent_owner::canonical_ref(
            &store.connection().unwrap(),
            agent_owner::AgentKey::new(&session.id, &branch.id),
        )
        .unwrap();
        (session, branch, reference)
    }

    pub(crate) fn definition() -> HarnessDefinition {
        let components = [
            ComponentRole::Context,
            ComponentRole::Strategy,
            ComponentRole::Route,
            ComponentRole::Toolset,
        ]
        .map(|role| ComponentBinding {
            component: ComponentRef {
                role,
                owner: "fixture.native".into(),
                id: "default".into(),
                revision: "exact-v1".into(),
                contract_version: 1,
            },
            dependencies: vec![],
        });
        HarnessDefinition {
            definition_schema: 1,
            tools: None,
            hooks: None,
            name: "native adoption".into(),
            instructions: vec!["private native instructions".into()],
            context: components[0].component.clone(),
            strategy: components[1].component.clone(),
            route: components[2].component.clone(),
            toolset: components[3].component.clone(),
            limits: HarnessLimits {
                max_model_rounds: 2,
                max_tool_calls: 1,
                max_children: 0,
                max_depth: 0,
                max_output_bytes: 1024,
            },
            settings: BTreeMap::new(),
            components: components.into_iter().collect(),
        }
    }

    pub(crate) fn turn_start(actor: &PrincipalId) -> TurnStart {
        TurnStart {
            turn_id: 1,
            prompt: "original admission".into(),
            identity: InvocationIdentity {
                actor: actor.clone(),
                account_id: "fixture-account".into(),
                account_owner: AccountOwner::User(actor.clone()),
                payer: BillingOwner::User(actor.clone()),
                credential_custody: CredentialCustody::UserDevice("fixture-local".into()),
                credential_version: None,
                inference_executor: "fixture-local".into(),
                model: "model".into(),
                grant_revision: 1,
            },
        }
    }

    pub(crate) fn completed(start: &TurnStart) -> Turn {
        Turn {
            id: start.turn_id,
            prompt: start.prompt.clone(),
            answer: "settled fixture".into(),
            model: start.identity.model.clone(),
            profile: start.identity.account_id.clone(),
            outcome: Outcome::Completed,
            meta: None,
            error: None,
            actor: Some(start.identity.actor.clone()),
            tool_records: vec![],
            invocations: vec![],
            context_messages: vec![],
            needs_reconciliation: false,
        }
    }

    // Single-branch corruption fixtures: retain provenance without normal admission.
    pub(crate) fn insert_run_without_harness(
        c: &Connection,
        run: &str,
        turn: u64,
        root: &str,
        status: &str,
    ) -> usize {
        let operation = format!("op_{run}");
        let created = c
            .execute(
                "INSERT INTO llm_operations(id,session_id,origin_branch_id,origin_head,origin_revision,
                     prompt_node,actor,identity_json,retry_policy_json,kind,state,created_at)
                 SELECT ?1,s.id,b.id,b.head,b.revision,b.head,s.owner,'{}','{}','interactive',?2,0
                 FROM sessions s JOIN branches b ON b.session_id=s.id",
                params![operation, status],
            )
            .unwrap();
        assert_eq!(created, 1);
        c.execute(
            "INSERT INTO runs(id,session_id,branch_id,turn_id,prompt_node,identity_json,root_key,
                 status,possible_effect,started_at,operation_id,produced_from_head,produced_from_revision)
             SELECT ?1,session_id,origin_branch_id,?2,prompt_node,identity_json,?3,
                    state,state='running',0,id,origin_head,origin_revision
             FROM llm_operations WHERE id=?4",
            params![run, turn, root, operation],
        )
        .unwrap()
    }

    #[test]
    fn missing_run_harness_is_not_an_unbound_turn() {
        let temp = PrivateTemp::new();
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("internal:fixture:missing-harness").unwrap();
        let (_, _, reference) = create(&store, &owner, &temp.0);
        let c = store.connection().unwrap();
        assert_eq!(
            insert_run_without_harness(&c, "missing-harness", 1, "fixture", "completed"),
            1
        );
        let authority =
            turn_observation::authorize_read_in(&c, &owner, &reference, &reference).unwrap();
        assert!(matches!(
            constraint_from_run_in(&c, "missing-harness"),
            Err(Error::Storage(_))
        ));
        assert!(matches!(
            turn_selection_in(&c, &authority, 1),
            Err(Error::Storage(_))
        ));
    }

    #[tokio::test]
    async fn initial_native_binding_pins_original_admission_and_survives_reopen() {
        let temp = PrivateTemp::new();
        let owner = PrincipalId::new("internal:fixture:harness-binding-owner").unwrap();
        let collaborator =
            PrincipalId::new("internal:fixture:harness-binding-collaborator").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch, reference) = create(&store, &owner, &temp.0);
        let candidate = store
            .host_harness_prepare(&owner, &reference, "candidate", definition())
            .unwrap();

        drop(store);
        let store = SessionStore::open(&temp.0).unwrap();
        assert!(store
            .host_harness_binding(&owner, &reference, &reference)
            .unwrap()
            .is_none());
        assert!(store
            .host_harness_for_turn(&owner, &reference, &format!("{reference}/t:1"),)
            .unwrap()
            .is_none());
        let (_, handle) = store.activate(&owner, &session.id, &branch.id).unwrap();
        let start = turn_start(&owner);
        let pin = HarnessExecutionPin {
            revision: candidate.revision.as_str().to_owned(),
            digest: candidate.digest.clone(),
            binding_revision: 1,
        };
        assert!(handle
            .validate_context(ContextCheck::Proposed {
                identity: &start.identity,
                prompt: &start.prompt,
                harness: Some(&pin)
            })
            .await
            .is_err());
        assert!(handle
            .begin(TurnAdmission::from(start.clone()).with_harness(Some(pin.clone())))
            .await
            .is_err());

        // Existing workflow intent fences adoption even without a Turn or
        // a compiled pipeline adapter. Both exact target forms use their owner.
        {
            let connection = store.connection().unwrap();
            let user = crate::user_for_principal(&connection, &owner)
                .unwrap()
                .unwrap();
            connection
                .execute(
                    "INSERT INTO pipelines(id,owner_user_id,name,status,created_at)
                 VALUES('fixture-pipeline',?1,'fixture-pipeline','active',0)",
                    [&user],
                )
                .unwrap();
            connection.execute(
                "INSERT INTO pipeline_revisions(
                    revision_id,pipeline_id,revision_no,definition_sha256,definition_json,created_by_user_id,created_at
                 ) VALUES('fixture-pipeline-revision','fixture-pipeline',1,?1,'{}',?2,0)",
                params!["0".repeat(64),user],
            ).unwrap();
            connection.execute(
                "INSERT INTO pipeline_runs(
                    id,pipeline_id,revision_id,actor_user_id,session_id,branch_id,request_id,
                    request_fingerprint,state,run_revision,next_step_index,input_utf8,current_utf8,
                    deadline_at,created_at,updated_at
                 ) VALUES('fixture-pipeline-run','fixture-pipeline','fixture-pipeline-revision',
                    ?1,?2,?3,'fixture-request',?4,'admitted',1,0,X'61',X'61',9223372036854775807,0,0)",
                params![user,session.id,branch.id,"0".repeat(64)],
            ).unwrap();
        }
        assert!(store
            .host_harness_bind_native(&owner, &reference, &reference, &pin.revision, &pin.digest,)
            .is_err());
        {
            let connection = store.connection().unwrap();
            connection.execute(
                "UPDATE pipeline_runs SET session_id=NULL,branch_id=NULL WHERE id='fixture-pipeline-run'", [],
            ).unwrap();
            connection.execute(
                "INSERT INTO pipeline_step_attempts(
                    id,run_id,step_index,step_id,kind,state,input_sha256,receipt_json,started_at,
                    agent_session_id,agent_branch_id,agent_prompt_sha256
                 ) VALUES('fixture-pipeline-attempt','fixture-pipeline-run',0,'agent','agent','started',?1,?2,0,?3,?4,?1)",
                params!["0".repeat(64),serde_json::json!({
                    "intent":"agent","session_id":session.id,"branch_id":branch.id,
                }).to_string(),session.id,branch.id],
            ).unwrap();
        }
        assert!(store
            .host_harness_bind_native(&owner, &reference, &reference, &pin.revision, &pin.digest,)
            .is_err());
        {
            let connection = store.connection().unwrap();
            connection.execute_batch(
                "UPDATE pipeline_step_attempts SET state='failed',settled_at=0 WHERE id='fixture-pipeline-attempt';
                 UPDATE pipeline_runs SET state='failed' WHERE id='fixture-pipeline-run';"
            ).unwrap();
        }

        let baseline = match store
            .observation_read(
                crate::SnapshotContent::Full,
                &owner,
                &reference,
                &reference,
                None,
            )
            .unwrap()
        {
            crate::ObservationOutcome::Snapshot {
                cursor,
                value:
                    crate::ObservationValue::Agent {
                        selected_harness: aw_control::HarnessSelection::Unbound,
                        ..
                    },
                ..
            } => cursor,
            other => panic!("expected unbound baseline, got {other:?}"),
        };
        let (_, stock) = store.select_local_agent(&owner, &reference, None).unwrap();
        let binding = store
            .host_harness_bind_native(&owner, &reference, &reference, &pin.revision, &pin.digest)
            .unwrap();
        assert!(store.activate_local_agent(&owner, &stock).is_err());
        assert!(store.select_local_agent(&owner, &reference, None).is_err());
        assert!(matches!(
            store.observation_read(crate::SnapshotContent::Full,&owner, &reference, &reference, Some(&baseline)).unwrap(),
            crate::ObservationOutcome::Snapshot { value: crate::ObservationValue::Agent { selected_harness: aw_control::HarnessSelection::Bound(ref selected), .. }, .. }
                if selected.revision == candidate.revision && selected.binding_revision.get() == 1
        ));
        assert_eq!(binding.binding_revision, 1);
        let agent_revision = store.agent_get(&owner, &reference).unwrap().rev;
        assert_eq!(
            store
                .host_harness_bind_native(
                    &owner,
                    &reference,
                    &reference,
                    &pin.revision,
                    &pin.digest,
                )
                .unwrap(),
            binding
        );
        assert_eq!(
            store.agent_get(&owner, &reference).unwrap().rev,
            agent_revision
        );
        let mut changed = definition();
        changed.name = "other candidate".into();
        let other = store
            .host_harness_prepare(&owner, &reference, "other", changed)
            .unwrap();
        assert!(store
            .host_harness_bind_native(
                &owner,
                &reference,
                &reference,
                other.revision.as_str(),
                &other.digest,
            )
            .is_err());
        assert!(handle
            .validate_context(ContextCheck::Proposed {
                identity: &start.identity,
                prompt: &start.prompt,
                harness: None
            })
            .await
            .is_err());
        assert!(handle.begin(start.clone().into()).await.is_err());
        let mut wrong = pin.clone();
        wrong.digest = "0".repeat(64);
        assert!(handle
            .validate_context(ContextCheck::Proposed {
                identity: &start.identity,
                prompt: &start.prompt,
                harness: Some(&wrong)
            })
            .await
            .is_err());
        assert!(handle
            .begin(TurnAdmission::from(start.clone()).with_harness(Some(wrong)))
            .await
            .is_err());
        {
            let connection = store.connection().unwrap();
            assert_eq!(
                connection
                    .query_row("SELECT count(*) FROM runs", [], |row| row.get::<_, u64>(0),)
                    .unwrap(),
                0
            );
            assert_eq!(
                crate::branch_in(&connection, &session.id, &branch.id)
                    .unwrap()
                    .head,
                branch.head
            );
        }

        store
            .agent_admission(
                &owner,
                &reference,
                crate::AgentAdmission::Held,
                Some(agent_revision),
            )
            .unwrap();
        assert!(handle
            .validate_context(ContextCheck::Proposed {
                identity: &start.identity,
                prompt: &start.prompt,
                harness: Some(&pin)
            })
            .await
            .is_err());
        assert!(handle
            .begin(TurnAdmission::from(start.clone()).with_harness(Some(pin.clone())))
            .await
            .is_err());
        let held = store.agent_get(&owner, &reference).unwrap().rev;
        store
            .agent_admission(&owner, &reference, crate::AgentAdmission::Open, Some(held))
            .unwrap();

        // A different admitted actor cannot consume the owner's private binding.
        let group = store
            .create_principal_group(
                &owner,
                None,
                "harness binding collaborators",
                std::slice::from_ref(&collaborator),
            )
            .unwrap();
        let current = store.agent_get(&owner, &reference).unwrap().rev;
        store
            .agent_access_set_ref(
                &owner,
                &reference,
                &group.reference,
                Some(crate::AgentPermissions::ALL),
                current,
            )
            .unwrap();
        {
            let connection = store.connection().unwrap();
            let user = crate::user_for_principal(&connection, &collaborator)
                .unwrap()
                .unwrap();
            let domain: String = connection.query_row(
                "SELECT domain_handle FROM agent_state_current WHERE session_id=?1 AND branch_id=?2",
                params![session.id, branch.id], |row| row.get(0),
            ).unwrap();
            connection.execute(
                "INSERT OR IGNORE INTO domain_memberships(domain_id,user_id,role,status,policy_revision,joined_at)
                 VALUES(?1,?2,'member','active',1,?3)",
                params![domain,user,crate::now()],
            ).unwrap();
        }
        store.agent_get(&collaborator, &reference).unwrap();
        assert!(store
            .host_harness_binding(&collaborator, &reference, &reference)
            .is_err());
        assert!(matches!(
            store
                .observation_read(
                    crate::SnapshotContent::Full,
                    &collaborator,
                    &reference,
                    &reference,
                    None
                )
                .unwrap(),
            crate::ObservationOutcome::Snapshot {
                value: crate::ObservationValue::Agent {
                    selected_harness: aw_control::HarnessSelection::Unavailable,
                    ..
                },
                ..
            }
        ));
        let collaborator_start = turn_start(&collaborator);
        assert!(handle
            .validate_context(ContextCheck::Proposed {
                identity: &collaborator_start.identity,
                prompt: &collaborator_start.prompt,
                harness: Some(&pin)
            })
            .await
            .is_err());
        assert!(handle
            .begin(TurnAdmission::from(collaborator_start).with_harness(Some(pin.clone())))
            .await
            .is_err());

        handle
            .validate_context(ContextCheck::Proposed {
                identity: &start.identity,
                prompt: &start.prompt,
                harness: Some(&pin),
            })
            .await
            .unwrap();
        // Current authority is checked again after successful preflight.
        {
            let connection = store.connection().unwrap();
            let user = crate::user_for_principal(&connection, &owner)
                .unwrap()
                .unwrap();
            connection
                .execute(
                    "UPDATE domain_memberships SET status='revoked' WHERE user_id=?1",
                    [user],
                )
                .unwrap();
        }
        assert!(store
            .host_harness_for_turn(&owner, &reference, &format!("{reference}/t:1"))
            .is_err());
        assert!(handle
            .begin(TurnAdmission::from(start.clone()).with_harness(Some(pin.clone())))
            .await
            .is_err());
        {
            let connection = store.connection().unwrap();
            let user = crate::user_for_principal(&connection, &owner)
                .unwrap()
                .unwrap();
            connection
                .execute(
                    "UPDATE domain_memberships SET status='active' WHERE user_id=?1",
                    [user],
                )
                .unwrap();
        }
        handle
            .begin(TurnAdmission::from(start.clone()).with_harness(Some(pin.clone())))
            .await
            .unwrap();
        let turn_ref = format!("{reference}/t:1");
        assert!(matches!(
            store.observation_read(crate::SnapshotContent::Full,&owner, &reference, &turn_ref, None).unwrap(),
            crate::ObservationOutcome::Snapshot { value: crate::ObservationValue::Turn { admitted_harness: aw_control::HarnessSelection::Bound(ref admitted), .. }, .. }
                if admitted.revision == candidate.revision && admitted.binding_revision.get() == 1
        ));
        assert_eq!(
            store
                .host_harness_for_turn(&owner, &reference, &turn_ref)
                .unwrap(),
            Some(binding.clone())
        );
        assert!(handle
            .begin(TurnAdmission::from(start.clone()).with_harness(Some(pin.clone())))
            .await
            .is_err());
        handle.finish(completed(&start).into()).await.unwrap();
        {
            let connection = store.connection().unwrap();
            assert_eq!(
                connection
                    .query_row("SELECT count(*) FROM run_harness", [], |row| row
                        .get::<_, u64>(0),)
                    .unwrap(),
                1
            );
            assert!(connection
                .execute("UPDATE run_harness SET binding_revision=2", [],)
                .is_err());
            let operation: String = connection
                .query_row(
                    "SELECT operation_id FROM runs WHERE session_id=?1 AND branch_id=?2",
                    params![session.id, branch.id],
                    |row| row.get(0),
                )
                .unwrap();
            let run: String = connection
                .query_row(
                    "SELECT id FROM runs WHERE operation_id=?1 ORDER BY attempt_no LIMIT 1",
                    [&operation],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(
                constraint_from_run_in(&connection, &run).unwrap(),
                HarnessConstraint::Exact(pin.clone()),
            );
        }

        let (unbound_session, unbound_branch, unbound_ref) = create(&store, &owner, &temp.0);
        let (_, unbound) = store
            .activate(&owner, &unbound_session.id, &unbound_branch.id)
            .unwrap();
        let unbound_start = turn_start(&owner);
        unbound
            .validate_context(ContextCheck::Proposed {
                identity: &unbound_start.identity,
                prompt: &unbound_start.prompt,
                harness: None,
            })
            .await
            .unwrap();
        unbound.begin(unbound_start.clone().into()).await.unwrap();
        unbound
            .finish(completed(&unbound_start).into())
            .await
            .unwrap();
        assert!(store
            .host_harness_for_turn(&owner, &reference, &format!("{unbound_ref}/t:1"),)
            .unwrap()
            .is_none());
        assert!(store
            .host_harness_bind_native(&owner, &reference, &unbound_ref, &pin.revision, &pin.digest,)
            .is_err());

        drop(unbound);
        drop(handle);
        drop(store);
        let reopened = SessionStore::open(&temp.0).unwrap();
        assert_eq!(
            reopened
                .host_harness_binding(&owner, &reference, &reference)
                .unwrap(),
            Some(binding.clone())
        );
        assert_eq!(
            reopened
                .host_harness_for_turn(&owner, &reference, &turn_ref)
                .unwrap(),
            Some(binding.clone())
        );
        assert_eq!(
            reopened
                .host_harness_bind_native(
                    &owner,
                    &reference,
                    &reference,
                    &pin.revision,
                    &pin.digest,
                )
                .unwrap(),
            binding
        );
        let (_, restored) = reopened.activate(&owner, &session.id, &branch.id).unwrap();
        assert!(restored
            .validate_context(ContextCheck::Proposed {
                identity: &start.identity,
                prompt: &start.prompt,
                harness: None
            })
            .await
            .is_err());
        restored
            .validate_context(ContextCheck::Proposed {
                identity: &start.identity,
                prompt: &start.prompt,
                harness: Some(&pin),
            })
            .await
            .unwrap();
    }
    #[tokio::test]
    async fn retry_retains_original_harness_across_defaults_forks_and_current_revocation() {
        let temp = PrivateTemp::new();
        let owner = PrincipalId::new("internal:fixture:harness-retry-owner").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch, reference) = create(&store, &owner, &temp.0);
        let candidate = store
            .host_harness_prepare(&owner, &reference, "original", definition())
            .unwrap();
        let binding = store
            .host_harness_bind_native(
                &owner,
                &reference,
                &reference,
                candidate.revision.as_str(),
                &candidate.digest,
            )
            .unwrap();
        let pin = pin(&binding);
        let mut revised = definition();
        revised.name = "future default".into();
        let future = store
            .host_harness_prepare(&owner, &reference, "future", revised)
            .unwrap();
        let future_pin = HarnessExecutionPin {
            revision: future.revision.as_str().to_owned(),
            digest: future.digest,
            binding_revision: 2,
        };
        let (_, handle) = store.activate(&owner, &session.id, &branch.id).unwrap();
        let start = turn_start(&owner);
        handle
            .begin(TurnAdmission::from(start.clone()).with_harness(Some(pin.clone())))
            .await
            .unwrap();
        let request = aw_control::ActivateHarnessRequest {
            agent_ref: aw_control::AgentRef::new(reference.clone()).unwrap(),
            revision: future.revision.clone(),
            expected_binding: 1.into(),
            boundary: aw_control::HarnessActivationBoundary::NextTurn,
        };
        let HarnessActivationStart::Prepared(activation) = store
            .host_harness_activate_prepare(&owner, &reference, "next-turn", &request)
            .unwrap()
        else {
            panic!("expected fresh activation")
        };
        activation.commit().unwrap();
        assert!(matches!(
            handle
                .validate_context(ContextCheck::Proposed {
                    identity: &start.identity,
                    prompt: "fresh prompt",
                    harness: Some(&pin)
                })
                .await,
            Err(Error::Conflict(_))
        ));
        let admitted = |turn, pin| {
            handle.validate_context(ContextCheck::Admitted {
                turn_id: turn,
                identity: &start.identity,
                prompt: &start.prompt,
                harness: Some(pin),
                segment: None,
            })
        };
        admitted(start.turn_id, &pin).await.unwrap();
        assert!(admitted(start.turn_id + 1, &pin).await.is_err());
        assert!(admitted(start.turn_id, &future_pin).await.is_err());
        let mut failed = completed(&start);
        failed.outcome = Outcome::Failed;
        failed.answer.clear();
        failed.error = Some("fixture stopped before provider dispatch".into());
        handle.finish(failed.into()).await.unwrap();
        let operation: String = store
            .connection()
            .unwrap()
            .query_row(
                "SELECT operation_id FROM runs WHERE session_id=?1 AND turn_id=1",
                [&session.id],
                |row| row.get(0),
            )
            .unwrap();
        let original = store.authorize_retry(&owner, &operation).unwrap();
        let fork = store
            .fork(
                &owner,
                &session.id,
                "same-context-retry",
                &original.origin_head,
            )
            .unwrap();
        {
            let connection = store.connection().unwrap();
            let fork_ref = agent_owner::canonical_ref(
                &connection,
                agent_owner::AgentKey::new(&session.id, &fork.id),
            )
            .unwrap();
            // A first retry has no destination run yet. Its original head still
            // owns eligible fork admission, even with an adopted target default.
            connection.execute(
                "UPDATE agent_state_current SET desired_harness_revision=?1,harness_binding_rev=1
                 WHERE session_id=?2 AND branch_id=?3",
                params![pin.revision,session.id,fork.id],
            ).unwrap();
            drop(connection);
            let request = aw_control::ActivateHarnessRequest {
                agent_ref: aw_control::AgentRef::new(fork_ref).unwrap(),
                revision: future.revision.clone(),
                expected_binding: 1.into(),
                boundary: aw_control::HarnessActivationBoundary::NextTurn,
            };
            assert!(matches!(
                store.host_harness_activate_prepare(
                    &owner,
                    &reference,
                    "pending-fork-retry",
                    &request
                ),
                Err(Error::Conflict(
                    "harness activation requires original workflow and retry custody to settle"
                ))
            ));
            // Restore the deliberately unbound default for the original retry
            // propagation scenario below; no activation was published.
            let connection = store.connection().unwrap();
            connection.execute(
                "UPDATE agent_state_current SET desired_harness_revision=NULL,harness_binding_rev=0
                 WHERE session_id=?1 AND branch_id=?2",
                params![session.id,fork.id],
            ).unwrap();
        }
        let (view, retry) = store.activate(&owner, &session.id, &fork.id).unwrap();
        let mut retry_start = start.clone();
        retry_start.turn_id = view.session.next_turn;
        let guard = retry
            .bind_retry_operation_scoped(operation.clone())
            .unwrap();
        assert!(retry
            .validate_context(ContextCheck::Proposed {
                identity: &retry_start.identity,
                prompt: &retry_start.prompt,
                harness: None
            })
            .await
            .is_err());
        assert!(retry
            .validate_context(ContextCheck::Proposed {
                identity: &retry_start.identity,
                prompt: &retry_start.prompt,
                harness: Some(&future_pin)
            })
            .await
            .is_err());
        assert!(retry
            .validate_context(ContextCheck::Proposed {
                identity: &retry_start.identity,
                prompt: "different input",
                harness: Some(&pin)
            })
            .await
            .is_err());
        let mut wrong_destination = retry_start.identity.clone();
        wrong_destination.model = "different-model".into();
        assert!(retry
            .validate_context(ContextCheck::Proposed {
                identity: &wrong_destination,
                prompt: &retry_start.prompt,
                harness: Some(&pin)
            })
            .await
            .is_err());
        retry
            .validate_context(ContextCheck::Proposed {
                identity: &retry_start.identity,
                prompt: &retry_start.prompt,
                harness: Some(&pin),
            })
            .await
            .unwrap();
        // Passing preflight does not cache permission for final admission.
        let user = crate::user_for_principal(&store.connection().unwrap(), &owner)
            .unwrap()
            .unwrap();
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE domain_memberships SET status='revoked' WHERE user_id=?1",
                [&user],
            )
            .unwrap();
        assert!(retry
            .begin(TurnAdmission::from(retry_start.clone()).with_harness(Some(pin.clone())))
            .await
            .is_err());
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE domain_memberships SET status='active' WHERE user_id=?1",
                [&user],
            )
            .unwrap();
        drop(guard);
        let guard = retry
            .bind_retry_operation_scoped(operation.clone())
            .unwrap();
        retry
            .begin(TurnAdmission::from(retry_start.clone()).with_harness(Some(pin.clone())))
            .await
            .unwrap();
        retry.finish(completed(&retry_start).into()).await.unwrap();
        drop(guard);
        {
            let connection = store.connection().unwrap();
            let mut statement = connection
                .prepare("SELECT id FROM runs WHERE operation_id=?1 ORDER BY attempt_no")
                .unwrap();
            let runs = statement
                .query_map([&operation], |row| row.get::<_, String>(0))
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap();
            assert_eq!(runs.len(), 2);
            for run in runs {
                assert_eq!(
                    constraint_from_run_in(&connection, &run).unwrap(),
                    HarnessConstraint::Exact(pin.clone()),
                );
            }
            assert_eq!(
                current_constraint_in(&connection, &owner, &session.id, &fork.id).unwrap(),
                HarnessConstraint::Unbound,
            );
        }
        // An ordinary new operation remains governed by its Agent default.
        assert!(retry
            .validate_context(ContextCheck::Proposed {
                identity: &retry_start.identity,
                prompt: &retry_start.prompt,
                harness: Some(&pin)
            })
            .await
            .is_err());
        let (unbound_session, unbound_branch, _) = create(&store, &owner, &temp.0);
        let (_, unbound) = store
            .activate(&owner, &unbound_session.id, &unbound_branch.id)
            .unwrap();
        let unbound_start = turn_start(&owner);
        unbound.begin(unbound_start.clone().into()).await.unwrap();
        unbound
            .finish(completed(&unbound_start).into())
            .await
            .unwrap();
        let connection = store.connection().unwrap();
        let run: String = connection
            .query_row(
                "SELECT id FROM runs WHERE session_id=?1",
                [&unbound_session.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            constraint_from_run_in(&connection, &run).unwrap(),
            HarnessConstraint::Unbound
        );
        assert!(connection
            .execute("DELETE FROM run_harness WHERE run_id=?1", [&run])
            .is_err());
    }

    fn stateful_definition() -> HarnessDefinition {
        let mut graph = definition();
        let state = ComponentRef {
            role: ComponentRole::State,
            ..graph.context.clone()
        };
        graph.components[0].dependencies.push(state.clone());
        graph.components.push(ComponentBinding {
            component: state,
            dependencies: vec![],
        });
        graph
    }

    pub(crate) fn assert_state_overlap_refused(
        store: &SessionStore,
        owner: &PrincipalId,
        request: &aw_control::ActivateHarnessRequest,
    ) {
        let target = request.agent_ref.as_str();
        let candidate = store
            .host_harness_prepare(owner, target, "stateful", stateful_definition())
            .unwrap();
        let request = aw_control::ActivateHarnessRequest {
            revision: candidate.revision,
            ..request.clone()
        };
        assert!(matches!(
            store.host_harness_activate_prepare(owner, target, "state-overlap", &request),
            Err(Error::Conflict(
                "declared State requires admitted harness work to settle"
            ))
        ));
    }

    #[tokio::test]
    async fn declared_state_requires_admitted_writers_to_drain() {
        let temp = PrivateTemp::new();
        let owner = PrincipalId::new("internal:fixture:state-owner").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch, reference) = create(&store, &owner, &temp.0);
        let plain = store
            .host_harness_prepare(&owner, &reference, "plain", definition())
            .unwrap();
        let stateful = store
            .host_harness_prepare(&owner, &reference, "stateful", stateful_definition())
            .unwrap();
        let binding = store
            .host_harness_bind_native(
                &owner,
                &reference,
                &reference,
                plain.revision.as_str(),
                &plain.digest,
            )
            .unwrap();
        let (_, journal) = store.activate(&owner, &session.id, &branch.id).unwrap();
        let mut installed = pin(&binding);
        for (key, next) in [
            ("enter-state", &stateful),
            ("same-state", &stateful),
            ("leave-state", &plain),
        ] {
            let request = aw_control::ActivateHarnessRequest {
                agent_ref: aw_control::AgentRef::new(reference.clone()).unwrap(),
                revision: next.revision.clone(),
                expected_binding: installed.binding_revision.into(),
                boundary: aw_control::HarnessActivationBoundary::NextTurn,
            };
            let prepare = || store.host_harness_activate_prepare(&owner, &reference, key, &request);
            let HarnessActivationStart::Prepared(change) = prepare().unwrap() else {
                panic!("unexpected replay")
            };
            let mut start = turn_start(&owner);
            start.turn_id = installed.binding_revision;
            journal
                .begin(TurnAdmission::from(start.clone()).with_harness(Some(installed.clone())))
                .await
                .unwrap();
            assert!(matches!(
                change.commit(),
                Err(Error::Conflict(
                    "declared State requires admitted harness work to settle"
                ))
            ));
            assert!(matches!(
                prepare(),
                Err(Error::Conflict(
                    "declared State requires admitted harness work to settle"
                ))
            ));
            assert!(store
                .host_operation_get(&owner, &reference, key)
                .unwrap()
                .is_none());
            journal.finish(completed(&start).into()).await.unwrap();
            let HarnessActivationStart::Prepared(change) = prepare().unwrap() else {
                panic!("unexpected replay")
            };
            installed = change.next_pin().clone();
            assert!(matches!(
                change.commit().unwrap(),
                HarnessActivationCommit::Applied(_)
            ));
        }
    }

    #[tokio::test]
    async fn native_activation_rechecks_custody_and_replays_original_selection() {
        let temp = PrivateTemp::new();
        let owner = PrincipalId::new("internal:fixture:harness-activation-owner").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch, reference) = create(&store, &owner, &temp.0);
        let original = store
            .host_harness_prepare(&owner, &reference, "activation-original", definition())
            .unwrap();
        let original_binding = store
            .host_harness_bind_native(
                &owner,
                &reference,
                &reference,
                original.revision.as_str(),
                &original.digest,
            )
            .unwrap();
        let mut revised = definition();
        revised.instructions = vec!["next eligible Turn instructions".into()];
        let candidate = store
            .host_harness_prepare(&owner, &reference, "activation-successor", revised)
            .unwrap();
        let request = aw_control::ActivateHarnessRequest {
            agent_ref: aw_control::AgentRef::new(reference.clone()).unwrap(),
            revision: candidate.revision.clone(),
            expected_binding: 1.into(),
            boundary: aw_control::HarnessActivationBoundary::NextTurn,
        };
        let prepare = |key: &str, request: &aw_control::ActivateHarnessRequest| match store
            .host_harness_activate_prepare(&owner, &reference, key, request)
            .unwrap()
        {
            HarnessActivationStart::Prepared(capability) => capability,
            HarnessActivationStart::Replay(_) => panic!("expected a fresh activation preflight"),
        };
        let first = prepare("selection-r2", &request);
        let (_, handle) = store.activate(&owner, &session.id, &branch.id).unwrap();
        let start = turn_start(&owner);
        handle
            .begin(TurnAdmission::from(start.clone()).with_harness(Some(pin(&original_binding))))
            .await
            .unwrap();
        let revoked = prepare("selection-r2", &request);
        let concurrent = prepare("selection-r2", &request);
        let competing = prepare("competing-selection", &request);
        assert_eq!(first.expected_pin(), &pin(&original_binding));
        assert_eq!(first.next_pin().binding_revision, 2);
        let user = crate::user_for_principal(&store.connection().unwrap(), &owner)
            .unwrap()
            .unwrap();
        let set_membership = |status: &str| {
            store
                .connection()
                .unwrap()
                .execute(
                    "UPDATE domain_memberships SET status=?1 WHERE user_id=?2",
                    params![status, user],
                )
                .unwrap();
        };
        set_membership("revoked");
        assert!(revoked.commit().is_err());
        set_membership("active");
        assert_eq!(
            store
                .host_harness_binding(&owner, &reference, &reference)
                .unwrap(),
            Some(original_binding.clone()),
        );
        assert!(store
            .host_operation_get(&owner, &reference, "selection-r2")
            .unwrap()
            .is_none());

        let invoke = |ordinal| {
            aw_agent_core::InvocationStart::new(ordinal, start.identity.clone(), None).unwrap()
        };
        handle
            .start_invocation(start.turn_id, invoke(1))
            .await
            .unwrap()
            .require_commit()
            .unwrap();
        let HarnessActivationCommit::Applied(receipt) = first.commit().unwrap() else {
            panic!("first publication must apply");
        };
        assert_eq!(receipt.binding.binding_revision.get(), 2);
        assert_eq!(receipt.binding.revision, candidate.revision);
        set_membership("revoked");
        let record = aw_agent_core::InvocationRecord {
            ordinal: 1,
            identity: start.identity.clone(),
            tool_declarations: None,
            outcome: "response_received".into(),
            meta: Some(aw_agent_core::CompletionMeta::default()),
            usage_verified: false,
        };
        handle
            .append(
                start.turn_id,
                aw_agent_core::JournalEntry::InvocationFinished {
                    record: record.clone(),
                },
            )
            .await
            .unwrap();
        assert!(
            matches!(
                handle.start_invocation(start.turn_id, invoke(2)).await,
                Err(Error::Denied(_))
            ),
            "a retained Run pin is not current candidate authority"
        );
        set_membership("active");
        let HarnessActivationCommit::Replayed(replayed) = concurrent.commit().unwrap() else {
            panic!("same-key concurrent commit must recover the original publication");
        };
        assert_eq!(replayed, receipt);
        assert!(competing.commit().is_err());
        assert!(store
            .host_operation_get(&owner, &reference, "competing-selection")
            .unwrap()
            .is_none());

        let rollback = aw_control::ActivateHarnessRequest {
            revision: original.revision.clone(),
            expected_binding: 2.into(),
            ..request.clone()
        };
        assert!(matches!(
            store.host_harness_activate_prepare(&owner, &reference, "rollback", &rollback),
            Err(Error::Conflict(
                "active Turn cannot span this harness activation"
            ))
        ));
        let mut turn = completed(&start);
        turn.invocations.push(record);
        handle.finish(turn.into()).await.unwrap();
        let HarnessActivationCommit::Applied(rolled_back) =
            prepare("rollback", &rollback).commit().unwrap()
        else {
            panic!("rollback is a new publication");
        };
        assert_eq!(rolled_back.binding.binding_revision.get(), 3);
        assert_eq!(rolled_back.binding.revision, original.revision);
        let HarnessActivationStart::Replay(old_receipt) = store
            .host_harness_activate_prepare(&owner, &reference, "selection-r2", &request)
            .unwrap()
        else {
            panic!("historical key must recover its original receipt");
        };
        assert_eq!(old_receipt, receipt);
        assert_eq!(
            store
                .host_operation_get(&owner, &reference, "selection-r2")
                .unwrap(),
            Some(crate::HostOperationReceipt::HarnessActivate(receipt)),
        );
        assert_eq!(
            store
                .host_harness_binding(&owner, &reference, &reference)
                .unwrap()
                .unwrap()
                .binding_revision,
            3
        );
        assert!(store
            .host_harness_activate_prepare(&owner, &reference, "selection-r2", &rollback)
            .is_err());
        // Restore returns the actual current generation, including an A -> B -> A
        // sequence, so the native host can reject a stale staged pin.
        let restored = store
            .host_harness_bind_native(
                &owner,
                &reference,
                &reference,
                original.revision.as_str(),
                &original.digest,
            )
            .unwrap();
        assert_eq!(restored.binding_revision, 3);
        assert_ne!(pin(&restored), pin(&original_binding));
        let same_candidate = aw_control::ActivateHarnessRequest {
            expected_binding: 3.into(),
            ..rollback
        };
        // The same binding survives restore and writer failback, but an
        // uncommitted native preparation cannot publish under either new epoch.
        let snapshot = temp.0.join("before-activation.sqlite3");
        store.backup(&snapshot).unwrap();
        let stage = || prepare("select-again", &same_candidate);
        let before_restore = stage();
        let queued = stage();
        let recover = stage();
        store.restore_backup(&snapshot).unwrap();
        assert!(matches!(before_restore.commit(), Err(Error::Conflict(_))));
        assert!(matches!(
            queued.resume(&store, &owner, &reference),
            Err(Error::Conflict(_))
        ));
        let before_failback = stage();
        store.connection().unwrap().execute(
            "UPDATE workspace_writer_state SET writer_epoch=writer_epoch+2 WHERE workspace_id=?1",
            [&session.workspace_id],
        ).unwrap();
        assert!(matches!(before_failback.commit(), Err(Error::Conflict(_))));
        let HarnessActivationCommit::Applied(selected_again) = stage().commit().unwrap() else {
            panic!("a new semantic key records an explicit selection event");
        };
        assert_eq!(selected_again.binding.binding_revision.get(), 4);
        assert!(
            matches!(recover.commit().unwrap(), HarnessActivationCommit::Replayed(r) if r == selected_again)
        );
        let connection = store.connection().unwrap();
        let run: String = connection
            .query_row(
                "SELECT id FROM runs WHERE session_id=?1 AND turn_id=1",
                [&session.id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            constraint_from_run_in(&connection, &run).unwrap(),
            HarnessConstraint::Exact(pin(&original_binding))
        );
    }
}
