mod delegated;

use super::*;
use aw_agent_core::input_history::{RestoredInputs, Source as InputSource};
use aw_agent_core::journal::{AdmittedInputSource, JournalAppend};
use aw_agent_core::{
    AuthorityBoundaryKind, AuthoritySegment, HarnessExecutionPin, InvocationIdentity, JournalEntry,
    JournalFuture, ToolEffect, ToolRecord, ToolStatus, Turn, TurnJournal, TurnStart,
};
use std::{collections::BTreeSet, time::Duration};

type InputUpdate = (usize, InputSource, Option<PrincipalId>);

#[derive(Clone, Copy)]
enum InvocationFunding<'a> {
    Ordinary,
    OpeningRetry,
    Delegated(&'a str),
    Sponsored(
        &'a crate::sponsored_fork::ReservedStart<'a>,
        &'a crate::sponsored_fork::SourceProposal<'a>,
    ),
}

fn require_commit(append: JournalAppend) -> Result<()> {
    match append {
        JournalAppend::Committed => Ok(()),
        JournalAppend::DeferredByBudget(reason) => Err(reason),
    }
}

struct PendingOperation {
    claim: Option<crate::durability::RetryFence>,
    retry_ceilings: crate::RetryCeilings,
    operation: String,
    #[cfg(feature = "pipelines")]
    step: Option<String>,
}

type PendingOperationSlot = Arc<Mutex<Option<Arc<PendingOperation>>>>;

struct TurnAdmissionBindings {
    retry_projection: Option<[u8; 32]>,
    receipt: Option<u64>,
    web_actor: bool,
    has_turn_options: bool,
    queue_execution: Option<Arc<crate::queue_execution::QueueExecutionProof>>,
    event_input: Option<String>,
    retry_binding: Option<Arc<PendingOperation>>,
    pipeline_binding: Option<Arc<PendingOperation>>,
    configured_policy: Option<crate::RetryPolicy>,
    routing_operation: Option<String>,
}

/// A scoped hint to an original operation owner, never an execution grant.
/// Dropping it clears only this exact pending binding, including early errors.
#[must_use = "retain the operation binding until its original Turn admission completes"]
pub struct SessionOperationGuard {
    slot: PendingOperationSlot,
    binding: Arc<PendingOperation>,
}

impl Drop for SessionOperationGuard {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.slot.lock() {
            if slot
                .as_ref()
                .is_some_and(|current| Arc::ptr_eq(current, &self.binding))
            {
                *slot = None;
            }
        }
    }
}

struct OpeningRetry {
    cursor: Arc<Mutex<BranchInfo>>,
    expected: Option<Arc<PendingOperation>>,
}

struct WebInputScope {
    store: SessionStore,
    session: String,
    branch: String,
    receipt: std::cell::Cell<Option<u64>>,
    read_options: bool,
    options_resolved: std::cell::Cell<bool>,
}

tokio::task_local! {
    static WEB_INPUT: WebInputScope;
    static OPENING_RETRY: OpeningRetry;
}

impl SessionStore {
    /// Carry the original web receipt to the first journal begin on its own Store and branch.
    pub async fn run_web_input<F: std::future::Future>(
        &self,
        session: &str,
        branch: &str,
        run_id: u64,
        future: F,
    ) -> F::Output {
        self.run_web_input_with_options(session, branch, run_id, true, future)
            .await
    }

    /// Compatibility entry point for callers passing the original media hint.
    pub async fn run_web_input_with_parts<F: std::future::Future>(
        &self,
        session: &str,
        branch: &str,
        run_id: u64,
        read_parts: bool,
        future: F,
    ) -> F::Output {
        self.run_web_input_with_options(session, branch, run_id, read_parts, future)
            .await
    }

    /// Skip resolution for plain text; journal admission checks the hint against the original Input.
    pub async fn run_web_input_with_options<F: std::future::Future>(
        &self,
        session: &str,
        branch: &str,
        run_id: u64,
        read_options: bool,
        future: F,
    ) -> F::Output {
        WEB_INPUT
            .scope(
                WebInputScope {
                    store: self.clone(),
                    session: session.into(),
                    branch: branch.into(),
                    receipt: std::cell::Cell::new(Some(run_id)),
                    read_options,
                    options_resolved: std::cell::Cell::new(false),
                },
                future,
            )
            .await
    }
}

#[derive(Clone)]
pub struct SessionHandle {
    store: SessionStore,
    actor: PrincipalId,
    session: String,
    cursor: Arc<Mutex<BranchInfo>>,
    owner_incarnation: Option<Arc<str>>,
    sponsor: Option<Arc<crate::sponsored_fork::Funding>>,
    pending_web_receipt: Arc<Mutex<Option<u64>>>,
    pending_event_input: Arc<Mutex<Option<String>>>,
    pending_retry_operation: PendingOperationSlot,
    #[cfg(feature = "pipelines")]
    pending_pipeline_operation: PendingOperationSlot,
    default_retry_policy: crate::RetryPolicy,
    retry_ceilings: crate::RetryCeilings,
    pending_retry_policy: Arc<Mutex<Option<crate::RetryPolicy>>>,
    source_execution: Option<crate::SandboxExecution>,
    #[cfg(feature = "routing")]
    pending_routing_operation: PendingOperationSlot,
}

fn authorize_append_or_shared_request(
    c: &Connection,
    actor: &PrincipalId,
    request: &str,
    session: &str,
    branch: &str,
) -> Result<Option<String>> {
    #[cfg(feature = "multiplayer")]
    if let Some(submission) =
        crate::multiplayer::authorize_shared_request_in(c, actor, request, session, branch)?
    {
        return Ok(Some(submission));
    }
    #[cfg(not(feature = "multiplayer"))]
    let _ = (request, branch);
    match authorize(c, session, actor, true) {
        Ok(()) => Ok(None),
        Err(Error::Denied(_)) => crate::session_participation::authorize_in(
            c,
            actor,
            session,
            crate::SessionParticipationAction::Submit,
        )
        .map(|_| None),
        Err(error) => Err(error),
    }
}

fn authorize_append_or_shared_receipt(
    c: &Connection,
    actor: &PrincipalId,
    receipt: Option<u64>,
    session: &str,
    branch: &str,
    prompt: Option<&str>,
) -> Result<Option<String>> {
    #[cfg(feature = "multiplayer")]
    if let Some(receipt) = receipt {
        if let Some(submission) = crate::multiplayer::authorize_shared_receipt_in(
            c, actor, receipt, session, branch, prompt,
        )? {
            return Ok(Some(submission));
        }
    }
    #[cfg(not(feature = "multiplayer"))]
    let _ = (receipt, branch, prompt);
    match authorize(c, session, actor, true) {
        Ok(()) => Ok(None),
        Err(Error::Denied(_)) => crate::session_participation::authorize_in(
            c,
            actor,
            session,
            crate::SessionParticipationAction::Submit,
        )
        .map(|_| None),
        Err(error) => Err(error),
    }
}

fn authorize_append_or_current_shared_submit(
    c: &Connection,
    actor: &PrincipalId,
    session: &str,
) -> Result<()> {
    match authorize(c, session, actor, true) {
        Ok(()) => Ok(()),
        Err(Error::Denied(_)) => {
            if crate::session_participation::authorize_in(
                c,
                actor,
                session,
                crate::SessionParticipationAction::Submit,
            )
            .is_ok()
            {
                return Ok(());
            }
            #[cfg(feature = "multiplayer")]
            if crate::multiplayer::draft_submit_authorized_in(c, session, actor)? {
                return Ok(());
            }
            Err(Error::Denied(
                "session append or current shared submit authority required",
            ))
        }
        Err(error) => Err(error),
    }
}

fn authorize_append_or_shared_run(
    c: &Connection,
    actor: &PrincipalId,
    run: &str,
    session: &str,
) -> Result<()> {
    #[cfg(feature = "multiplayer")]
    if crate::multiplayer::authorize_shared_run_in(c, actor, run, session)? {
        return Ok(());
    }
    #[cfg(not(feature = "multiplayer"))]
    let _ = run;
    match authorize(c, session, actor, true) {
        Ok(()) => Ok(()),
        Err(Error::Denied(_)) => crate::session_participation::authorize_in(
            c,
            actor,
            session,
            crate::SessionParticipationAction::Submit,
        )
        .map(|_| ()),
        Err(error) => Err(error),
    }
}
fn segment_action_in(
    c: &Connection,
    owner: &PrincipalId,
    session: &str,
    branch: &str,
    identity: &aw_agent_core::InvocationIdentity,
    segment: Option<&AuthoritySegment>,
) -> Result<crate::SessionParticipationAction> {
    if let Some(segment) = segment.filter(|segment| segment.evidence.is_some()) {
        return crate::session_participation::require_segment_in(
            c,
            crate::agent_owner::AgentKey::new(session, branch),
            segment,
            identity,
        );
    }
    if &identity.actor != owner {
        return Err(Error::Denied(
            "shared participant provider/effect requires an AuthoritySegment",
        ));
    }
    Ok(crate::SessionParticipationAction::Submit)
}

/// Exact journal segment at the current effect boundary; the original
/// run_events index bounds this lookup to the active Run.
pub(crate) fn latest_segment_in(c: &Connection, run: &str) -> Result<Option<AuthoritySegment>> {
    let encoded: Option<String> = db(c
        .query_row(
            "SELECT payload FROM run_events WHERE run_id=?1 AND kind='authority_segment_started'
         ORDER BY seq DESC LIMIT 1",
            [run],
            |row| row.get(0),
        )
        .optional())?;
    encoded
        .map(|encoded| match decode::<JournalEntry>(&encoded)? {
            JournalEntry::AuthoritySegmentStarted { segment } => Ok(segment),
            _ => Err(Error::Storage("invalid stored AuthoritySegment")),
        })
        .transpose()
}

fn participant_segment_input_in(
    c: &Connection,
    agent: crate::agent_owner::AgentKey<'_>,
    run: &str,
    turn: u64,
    epoch: u64,
    segment: &AuthoritySegment,
) -> Result<crate::ActorInputAdmission> {
    let (head, revision, prompt_node, encoded): (String, u64, String, String) = db(c.query_row(
        "SELECT produced_from_head,produced_from_revision,prompt_node,identity_json FROM runs WHERE id=?1",
        [run],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    ))?;
    let original = decode(&encoded)?;
    let prompt = node_in(c, agent.session, &prompt_node)?;
    let text = prompt
        .payload
        .get("prompt")
        .and_then(|value| value.as_str())
        .ok_or(Error::Storage("original participant prompt missing"))?;
    let input = crate::actor_admission::participant_dispatch_in(
        c,
        agent.session,
        agent.branch,
        &head,
        revision,
        turn,
        epoch,
        text,
        &original,
    )?;
    require_input_segment(segment, &input)?;
    Ok(input)
}

pub(crate) fn require_onward_segment_in(
    c: &Connection,
    run: &str,
    input: &crate::ActorInputAdmission,
) -> Result<()> {
    // A Settled inbox fact is also legal for a cancelled or failed Run.
    let eligible = db(c.query_row("SELECT EXISTS(SELECT 1 FROM runs r JOIN branches b ON b.id=r.branch_id
        WHERE r.id=?1 AND ((r.status='running' AND b.active_run=r.id AND r.attach_status='pending')
                        OR (r.status='completed' AND r.attach_status='attached'))
          AND NOT EXISTS(SELECT 1 FROM hazards h WHERE h.run_id=r.id AND h.state='needs_inspection')
          AND NOT EXISTS(SELECT 1 FROM invocation_receipts i WHERE i.run_id=r.id AND i.state='unknown'))",
        [run], |r| r.get::<_,bool>(0)))?;
    if !eligible {
        return Err(Error::Denied(
            "parent Run cannot authorize fresh onward spend",
        ));
    }
    let segment = latest_segment_in(c, run)?.ok_or(Error::Denied(
        "parent Input has no journaled authority segment",
    ))?;
    require_input_segment(&segment, input)
}

fn require_input_segment(
    segment: &AuthoritySegment,
    input: &crate::ActorInputAdmission,
) -> Result<()> {
    let admitted = input.participant.as_ref().ok_or(Error::Denied(
        "original participant dispatch evidence missing",
    ))?;
    if segment.boundary != AuthorityBoundaryKind::Input
        || segment.evidence.as_deref() != Some(&admitted.authority_segment_evidence()?)
        || segment.boundary_id != format!("input:{}:{}", input.message_id, input.message_id)
    {
        return Err(Error::Denied(
            "participant segment differs from original dispatch",
        ));
    }
    Ok(())
}

/// Source and issuer checks run outside this snapshot. Both the reservation
/// request and the final SQLite start must match the same original admission.
pub(crate) fn sponsored_attempt_in(
    c: &Connection,
    input: &crate::ActorInputAdmission,
    binding: &crate::sponsored_fork::InputBinding,
    ordinal: u32,
) -> Result<(String, aw_agent_core::ModelInvocationAdmission)> {
    let (session, branch, turn) = (&input.session_id, &input.branch_id, input.turn_id);
    let fact = crate::sponsored_fork::sponsored_dispatch_in(c, session, branch, turn)?;
    if !fact.is_some_and(|f| &f.admission == input && f.sponsorship.as_deref() == Some(binding)) {
        return Err(Error::Denied("sponsorship differs from original dispatch"));
    }
    let run = crate::sponsored_fork::original_run_in(c, input)?;
    if active_run(c, session, branch, turn)?.0 != run {
        return Err(Error::Conflict("sponsored Run is no longer active"));
    }
    workspace_writer::verify_writer_epoch_for_session(c, session, input.writer_epoch)?;
    let segment =
        latest_segment_in(c, &run)?.ok_or(Error::Denied("sponsored Input segment missing"))?;
    let model = crate::sponsored_fork::model_in(c, &run, ordinal)?;
    if participant_segment_input_in(
        c,
        crate::agent_owner::AgentKey::new(session, branch),
        &run,
        turn,
        input.writer_epoch,
        &segment,
    )? != *input
        || model.authority_segment != segment.ordinal
        || model.authority_fingerprint != segment.fingerprint
        || input
            .participant
            .as_ref()
            .is_none_or(|p| p.identity != model.identity)
    {
        return Err(Error::Denied(
            "sponsored attempt differs from original Input segment",
        ));
    }
    context::authorize_model_context_with_source(
        c,
        session,
        &branch_in(c, session, branch)?,
        &model.identity,
        crate::SessionParticipationAction::Submit,
        None,
        context::ModelContextScope::Admitted,
    )?;
    let started = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM invocation_receipts WHERE run_id=?1 AND ordinal=?2)",
        params![run, ordinal],
        |r| r.get::<_, bool>(0),
    ))?;
    if started {
        return Err(Error::Conflict("sponsored model attempt already started"));
    }
    Ok((run, model))
}

// A running child relation pins the selection, not the authority to spend.
pub(crate) fn require_participant_child_attempt_in(
    c: &Connection,
    parent: crate::agent_owner::AgentKey<'_>,
    session: &str,
    turn: u64,
    ordinal: u32,
    identity: &aw_agent_core::InvocationIdentity,
) -> Result<()> {
    if turn != 1 {
        return Err(Error::Denied(
            "one-shot child funding covers only its initial Turn",
        ));
    }
    let branch = crate::agent_owner::delegated_child_branch(c, session, parent)?;
    let (run, epoch, task): (String, u64, String) = db(c
        .query_row(
            "SELECT r.id,r.produced_from_writer_epoch,s.task_sha256
         FROM runs r JOIN branches b ON b.id=r.branch_id AND b.active_run=r.id
         JOIN subagent_sessions s ON s.child_session_id=r.session_id
         WHERE r.session_id=?1 AND r.turn_id=?2 AND r.branch_id=?3 AND r.status='running'",
            params![session, turn, branch],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional())?
    .ok_or(Error::Denied(
        "participant reservation requires an active child Turn",
    ))?;
    workspace_writer::verify_writer_epoch_for_session(c, session, epoch)?;
    let segment = latest_segment_in(c, &run)?
        .ok_or(Error::Denied("participant child Input segment missing"))?;
    let input = participant_segment_input_in(
        c,
        crate::agent_owner::AgentKey::new(session, &branch),
        &run,
        turn,
        epoch,
        &segment,
    )?;
    if input.payload_sha256 != task
        || input
            .participant
            .as_ref()
            .is_none_or(|p| &p.identity != identity)
    {
        return Err(Error::Denied(
            "participant reservation differs from the child task or payer",
        ));
    }
    let encoded: Option<String> = db(c
        .query_row(
            "SELECT payload FROM run_events WHERE run_id=?1 AND kind='model_invocation_admitted'
         AND NOT EXISTS(SELECT 1 FROM invocation_receipts WHERE run_id=?1 AND ordinal=?2)
         ORDER BY seq DESC LIMIT 1",
            params![run, ordinal],
            |row| row.get(0),
        )
        .optional())?;
    if !matches!(encoded.as_deref().map(decode::<JournalEntry>).transpose()?,
        Some(JournalEntry::ModelInvocationAdmitted { admission }) if admission.ordinal == ordinal
            && admission.authority_segment == segment.ordinal && admission.authority_fingerprint == segment.fingerprint
            && &admission.identity == identity)
    {
        return Err(Error::Denied(
            "participant reservation lacks its exact model admission",
        ));
    }
    Ok(())
}

/// Compare the stable identity fields required by the retry journal.
/// A fresh lease or credential version is possible. This is not a grant
/// check or proof of the original prompt, head or route destination.
pub fn same_retry_destination(
    previous: &aw_agent_core::InvocationIdentity,
    current: &aw_agent_core::InvocationIdentity,
) -> bool {
    previous.actor == current.actor
        && previous.account_id == current.account_id
        && previous.account_owner == current.account_owner
        && previous.payer == current.payer
        && previous.credential_custody == current.credential_custody
        && previous.inference_executor == current.inference_executor
        && previous.model == current.model
}

fn require_retry_context_in(
    connection: &Connection,
    operation: &str,
    session: &str,
    branch: &BranchInfo,
    identity: &aw_agent_core::InvocationIdentity,
    prompt: &str,
    tool_turn: Option<u64>,
) -> Result<()> {
    let (original_session, head, previous, payload): (String, String, String, String) =
        db(connection.query_row(
            "SELECT o.session_id,o.origin_head,o.identity_json,n.payload
             FROM llm_operations o JOIN nodes n ON n.id=o.prompt_node WHERE o.id=?1",
            [operation],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ))?;
    let previous: aw_agent_core::InvocationIdentity = decode(&previous)?;
    let payload: serde_json::Value = decode(&payload)?;
    if payload["has_input_media"].as_bool() == Some(true) {
        return Err(Error::Denied(
            "retry requires a new submission with the original Input options",
        ));
    }
    let correct_head = match tool_turn {
        Some(turn) => db(connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM runs WHERE operation_id=?1 AND attempt_no=1
                AND session_id=?2 AND branch_id=?3 AND turn_id=?4 AND final_node=?5)",
            params![operation, session, branch.id, turn, branch.head],
            |row| row.get::<_, bool>(0),
        ))?,
        None => head == branch.head,
    };
    if original_session != session
        || !correct_head
        || !same_retry_destination(&previous, identity)
        || payload.get("prompt").and_then(serde_json::Value::as_str) != Some(prompt)
    {
        return Err(Error::Conflict(
            "retry must retain its original Session, head, destination and prompt",
        ));
    }
    if tool_turn.is_none() {
        crate::durability::require_retry_inputs_in(
            connection,
            session,
            operation,
            Some(&branch.id),
        )?;
    }
    // Match pending_rows' actor scope without loading or consuming new evidence.
    let pending: bool = db(connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM context_pending WHERE session_id=?1 AND branch_id=?2
         AND state='pending' AND actor_user_id=?3)",
        params![
            session,
            branch.id,
            user_for_principal(connection, &identity.actor)?
        ],
        |row| row.get(0),
    ))?;
    if pending {
        return Err(Error::Denied(
            "same-context retry cannot consume pending one-prompt attachments",
        ));
    }
    Ok(())
}

impl SessionHandle {
    pub(crate) fn new(
        store: SessionStore,
        actor: PrincipalId,
        session: String,
        branch: BranchInfo,
        process: Option<&coordination::ProcessIdentity>,
    ) -> Self {
        Self {
            store,
            actor,
            session,
            cursor: Arc::new(Mutex::new(branch)),
            owner_incarnation: process.map(|p| Arc::from(p.process_id.as_str())),
            sponsor: None,
            pending_web_receipt: Arc::new(Mutex::new(None)),
            pending_event_input: Arc::new(Mutex::new(None)),
            pending_retry_operation: Arc::new(Mutex::new(None)),
            #[cfg(feature = "pipelines")]
            pending_pipeline_operation: Arc::new(Mutex::new(None)),
            default_retry_policy: crate::RetryPolicy::default(),
            retry_ceilings: crate::RetryCeilings::default(),
            pending_retry_policy: Arc::new(Mutex::new(None)),
            source_execution: None,
            #[cfg(feature = "routing")]
            pending_routing_operation: Arc::new(Mutex::new(None)),
        }
    }
    pub(crate) fn with_source_execution(mut self, source: Option<crate::SandboxExecution>) -> Self {
        self.source_execution = source;
        self
    }

    // Admission and context projection belong to the loaded history. Factual
    // settlement and historical inspection keep their original recovery paths.
    fn execution_connection(&self) -> Result<StoreConnectionGuard<'_>> {
        let connection = self.store.connection()?;
        coordination::require_journal_owner(connection.process.as_ref(), self.owner_incarnation())?;
        Ok(connection)
    }

    pub fn session_id(&self) -> &str {
        &self.session
    }
    pub fn branch(&self) -> Result<BranchInfo> {
        self.cursor
            .lock()
            .map(|g| g.clone())
            .map_err(|_| Error::Storage("branch cursor lock poisoned"))
    }
    /// Read the idle owner's exact saved projection and its private sources
    /// in a single snapshot. Never activate or change the selected Agent.
    pub fn read_owned_input_history(
        &self,
    ) -> Result<(HistoryState, aw_agent_core::input_history::InputHistory)> {
        let branch = self.branch()?;
        let mut connection = self.execution_connection()?;
        let tx = db(connection.transaction())?;
        let (history, sources) = crate::input_history::read_in(&tx, &self.actor, &branch, None)?;
        Ok((history, sources.into_history()))
    }

    pub fn view(&self) -> Result<SessionView> {
        let b = self.branch()?;
        match &self.source_execution {
            Some(source) => self.store.activate_with_source(source),
            None => self.store.activate(&self.actor, &self.session, &b.id),
        }
        .map(|x| x.0)
    }
    pub fn store(&self) -> SessionStore {
        self.store.clone()
    }
    /// Host-only causal binding from one immutable accepted EventInput to the
    /// next Turn admission. Binding is ephemeral; the EventInput remains durable
    /// until begin_sync atomically records it on the exact run.
    pub fn bind_event_input(&self, delivery_id: impl Into<String>) -> Result<()> {
        let delivery_id = delivery_id.into();
        if delivery_id.len() != 68
            || !delivery_id.starts_with("edi_")
            || !delivery_id[4..]
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(Error::Denied("invalid EventInput delivery identity"));
        }
        let branch = self.branch()?;
        let connection = self.store.connection()?;
        crate::event_input::event_input_scope_for_turn(
            &connection,
            &delivery_id,
            &self.session,
            &branch.id,
        )?;
        let mut slot = self
            .pending_event_input
            .lock()
            .map_err(|_| Error::Storage("EventInput binding poisoned"))?;
        if slot.is_some() {
            return Err(Error::Conflict(
                "an EventInput is already awaiting Turn admission",
            ));
        }
        *slot = Some(delivery_id);
        Ok(())
    }

    pub fn clear_event_input(&self, delivery_id: &str) -> Result<()> {
        let mut slot = self
            .pending_event_input
            .lock()
            .map_err(|_| Error::Storage("EventInput binding poisoned"))?;
        if slot.as_deref() == Some(delivery_id) {
            *slot = None;
        }
        Ok(())
    }

    /// Confine optional model-only evidence to one foreground execution on this
    /// journal. Nested tasks and other Sessions cannot inherit the marker.
    pub async fn record_opening_retry<F: std::future::Future>(
        &self,
        retry: Option<&SessionOperationGuard>,
        future: F,
    ) -> F::Output {
        let scope = OpeningRetry {
            cursor: self.cursor.clone(),
            expected: retry.map(|guard| guard.binding.clone()),
        };
        OPENING_RETRY.scope(scope, future).await
    }

    fn take_retry_binding(&self) -> Result<Option<Arc<PendingOperation>>> {
        let mut slot = self
            .pending_retry_operation
            .lock()
            .map_err(|_| Error::Storage("retry binding unavailable"))?;
        // A clone cannot steal an armed claim, and clearing the slot cannot
        // turn its intended retry into a new, unrelated submission.
        let matches = OPENING_RETRY
            .try_with(|scope| {
                Arc::ptr_eq(&scope.cursor, &self.cursor)
                    && match (&scope.expected, slot.as_ref()) {
                        (Some(expected), Some(current)) => Arc::ptr_eq(expected, current),
                        (None, None) => true,
                        _ => false,
                    }
            })
            .unwrap_or_else(|_| {
                slot.as_ref()
                    .and_then(|b| b.claim.as_ref()?.startup)
                    .is_none()
            });
        if !matches {
            return Err(Error::Denied("opening retry binding changed"));
        }
        Ok(slot.take())
    }

    /// Binding default only; excludes next-admission overrides and frozen operations.
    pub fn retry_policy(&self) -> &crate::RetryPolicy {
        &self.default_retry_policy
    }

    /// Set the trusted default for new operations on this journal binding.
    /// Existing operations (including retries) keep their admitted policy.
    pub fn with_retry_policy(mut self, policy: crate::RetryPolicy) -> Result<Self> {
        policy.validate()?;
        self.default_retry_policy = policy;
        Ok(self)
    }

    /// Additional restrictions on retries, independent of new-operation defaults.
    pub fn retry_ceilings(&self) -> crate::RetryCeilings {
        self.retry_ceilings
    }

    /// Bind current host ceilings without changing an operation's admitted policy.
    pub fn with_retry_ceilings(mut self, ceilings: crate::RetryCeilings) -> Result<Self> {
        ceilings.validate()?;
        self.retry_ceilings = ceilings;
        Ok(self)
    }

    /// Host-only: select retry semantics for the next newly admitted logical operation.
    /// The policy is persisted by begin_sync before any provider call can occur.
    pub fn configure_next_retry(&self, policy: crate::RetryPolicy) -> Result<()> {
        policy.validate()?;
        let mut slot = self
            .pending_retry_policy
            .lock()
            .map_err(|_| Error::Storage("retry policy binding poisoned"))?;
        if slot.is_some() {
            return Err(Error::Conflict(
                "a retry policy is already bound to the next admission",
            ));
        }
        *slot = Some(policy);
        Ok(())
    }
    /// Bind an authorized interactive retry. Autonomous work requires a RetryClaim.
    /// The next journal admission takes this lineage binding
    /// even if admission fails. Only success consumes the durable schedule.
    pub fn bind_retry_operation(&self, operation: impl Into<String>) -> Result<()> {
        self.bind_retry_pending(operation.into(), None).map(|_| ())
    }

    /// Bind retry lineage until this guard drops or the original journal consumes it.
    pub fn bind_retry_operation_scoped(
        &self,
        operation: impl Into<String>,
    ) -> Result<SessionOperationGuard> {
        self.retry_guard(operation.into(), None)
    }

    pub fn bind_claimed_retry(&self, claim: &crate::RetryClaim) -> Result<SessionOperationGuard> {
        let op = claim.operation();
        if self.store.downgrade() != claim.owner
            || self.actor != op.identity.actor
            || self.session != op.session_id
        {
            return Err(Error::Denied("retry claim does not belong to this Session"));
        }
        self.retry_guard(op.id.clone(), Some(claim.fence.clone()))
    }

    fn retry_guard(
        &self,
        operation: String,
        claim: Option<crate::durability::RetryFence>,
    ) -> Result<SessionOperationGuard> {
        let binding = self.bind_retry_pending(operation, claim)?;
        Ok(SessionOperationGuard {
            slot: self.pending_retry_operation.clone(),
            binding,
        })
    }

    fn bind_retry_pending(
        &self,
        operation: String,
        claim: Option<crate::durability::RetryFence>,
    ) -> Result<Arc<PendingOperation>> {
        if operation.is_empty() || operation.len() > 160 {
            return Err(Error::Config("invalid retry operation ID".into()));
        }
        let mut slot = self
            .pending_retry_operation
            .lock()
            .map_err(|_| Error::Storage("retry binding poisoned"))?;
        if slot.is_some() {
            return Err(Error::Conflict(
                "a retry operation is already awaiting admission",
            ));
        }
        // The claimant, binding handle and executing journal can be distinct clones.
        let retry_ceilings = match &claim {
            Some(fence) => self.retry_ceilings.intersect(fence.ceilings),
            None => self.retry_ceilings,
        };
        let binding = Arc::new(PendingOperation {
            claim,
            retry_ceilings,
            operation,
            #[cfg(feature = "pipelines")]
            step: None,
        });
        *slot = Some(binding.clone());
        Ok(binding)
    }
    pub fn clear_retry_operation(&self) -> Result<()> {
        let mut slot = self
            .pending_retry_operation
            .lock()
            .map_err(|_| Error::Storage("retry binding poisoned"))?;
        *slot = None;
        Ok(())
    }

    /// Bind an already admitted pipeline Agent step; its owner rechecks the
    /// receipt, target, input and harness before Prompt and final admission.
    #[cfg(feature = "pipelines")]
    pub fn bind_pipeline_attempt_scoped(
        &self,
        run: &str,
        attempt: &str,
    ) -> Result<SessionOperationGuard> {
        if [run, attempt].iter().any(|value| {
            value.is_empty()
                || value.len() > 160
                || !value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_.:-".contains(&byte))
        }) {
            return Err(Error::Config("invalid pipeline attempt binding".into()));
        }
        let mut slot = self
            .pending_pipeline_operation
            .lock()
            .map_err(|_| Error::Storage("pipeline binding poisoned"))?;
        if slot.is_some() {
            return Err(Error::Conflict(
                "a pipeline step is already awaiting admission",
            ));
        }
        let binding = Arc::new(PendingOperation {
            claim: None,
            retry_ceilings: Default::default(),
            operation: run.to_owned(),
            step: Some(attempt.to_owned()),
        });
        *slot = Some(binding.clone());
        Ok(SessionOperationGuard {
            slot: self.pending_pipeline_operation.clone(),
            binding,
        })
    }
    /// Bind the original selected route; it does not grant or dispatch execution.
    #[cfg(feature = "routing")]
    pub fn bind_routing_operation(&self, operation: impl Into<String>) -> Result<()> {
        self.bind_routing_pending(operation.into()).map(|_| ())
    }

    #[cfg(feature = "routing")]
    pub fn bind_routing_operation_scoped(
        &self,
        operation: impl Into<String>,
    ) -> Result<SessionOperationGuard> {
        let binding = self.bind_routing_pending(operation.into())?;
        Ok(SessionOperationGuard {
            slot: self.pending_routing_operation.clone(),
            binding,
        })
    }

    #[cfg(feature = "routing")]
    fn bind_routing_pending(&self, operation: String) -> Result<Arc<PendingOperation>> {
        if operation.is_empty() || operation.len() > 160 {
            return Err(Error::Config("invalid routing operation ID".into()));
        }
        let mut slot = self
            .pending_routing_operation
            .lock()
            .map_err(|_| Error::Storage("routing binding poisoned"))?;
        if slot.is_some() {
            return Err(Error::Conflict(
                "a routing operation is already awaiting working admission",
            ));
        }
        let binding = Arc::new(PendingOperation {
            claim: None,
            retry_ceilings: Default::default(),
            operation,
            #[cfg(feature = "pipelines")]
            step: None,
        });
        *slot = Some(binding.clone());
        Ok(binding)
    }

    /// Drop the transient hint only; the original route remains inspectable.
    #[cfg(feature = "routing")]
    pub fn clear_routing_operation(&self, operation: &str) -> Result<()> {
        let mut slot = self
            .pending_routing_operation
            .lock()
            .map_err(|_| Error::Storage("routing binding poisoned"))?;
        if slot
            .as_ref()
            .is_some_and(|binding| binding.operation == operation)
        {
            *slot = None;
        }
        Ok(())
    }

    pub(crate) fn auxiliary_owner(&self) -> Result<&PrincipalId> {
        if self.sponsor.is_some() || self.source_execution.is_some() {
            return Err(Error::Denied(
                "live auxiliary admission requires an ordinary private owner",
            ));
        }
        Ok(&self.actor)
    }

    pub(crate) fn actor(&self) -> &PrincipalId {
        &self.actor
    }

    /// Resolve source custody inside routing admission, using only original
    /// owner IDs. A new route may not replace a same-context retry's route.
    #[cfg(feature = "routing")]
    pub(crate) fn routing_source_constraint_in(
        &self,
        connection: &rusqlite::Transaction<'_>,
        prompt: &str,
        branch: &BranchInfo,
    ) -> Result<crate::harness_binding::HarnessConstraint> {
        #[cfg(not(feature = "pipelines"))]
        let _ = prompt;
        if self
            .pending_retry_operation
            .lock()
            .map_err(|_| Error::Storage("retry binding unavailable"))?
            .is_some()
        {
            return Err(Error::Conflict(
                "same-context retry must reuse its original route",
            ));
        }
        if self
            .pending_routing_operation
            .lock()
            .map_err(|_| Error::Storage("routing binding unavailable"))?
            .is_some()
        {
            return Err(Error::Conflict(
                "a route is already awaiting working admission",
            ));
        }
        if branch.active_run.is_some() {
            return crate::harness_binding::source_constraint_in(connection, &self.actor, branch);
        }
        #[cfg(feature = "pipelines")]
        if let Some(pipeline) = self
            .pending_pipeline_operation
            .lock()
            .map_err(|_| Error::Storage("pipeline binding unavailable"))?
            .clone()
        {
            return crate::pipelines::pipeline_harness_constraint_in(
                connection,
                &self.actor,
                &pipeline.operation,
                pipeline
                    .step
                    .as_deref()
                    .ok_or(Error::Storage("pipeline binding lost its original step"))?,
                &self.session,
                &branch.id,
                Some(prompt),
            );
        }
        crate::harness_binding::source_constraint_in(connection, &self.actor, branch)
    }

    /// Host-only causal binding. The durable accepted HTTP receipt already
    /// exists; this merely chooses it for the next begin transaction.
    pub fn bind_web_receipt(&self, receipt: u64) -> Result<()> {
        let mut slot = self
            .pending_web_receipt
            .lock()
            .map_err(|_| Error::Storage("request binding poisoned"))?;
        if slot.is_some() {
            return Err(Error::Conflict(
                "a web receipt is already awaiting native admission",
            ));
        }
        *slot = Some(receipt);
        Ok(())
    }
    /// Drop only this host's ephemeral next-begin hint after preflight rejection
    /// or panic. The durable receipt is retained; no command is replayed.
    pub fn clear_web_receipt(&self, receipt: u64) -> Result<()> {
        let mut slot = self
            .pending_web_receipt
            .lock()
            .map_err(|_| Error::Storage("request binding poisoned"))?;
        if *slot == Some(receipt) {
            *slot = None;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn harness_constraint_in(
        &self,
        connection: &rusqlite::Transaction<'_>,
        identity: &aw_agent_core::InvocationIdentity,
        prompt: &str,
        branch: &BranchInfo,
        retry: Option<&PendingOperation>,
        pipeline: Option<&PendingOperation>,
        routing: Option<&str>,
    ) -> Result<crate::harness_binding::HarnessConstraint> {
        if let Some(run) = branch.active_run.as_deref() {
            authorize_append_or_shared_run(connection, &identity.actor, run, &self.session)?;
            return Err(Error::Conflict(
                "a fresh Prompt cannot borrow an active Turn",
            ));
        }
        let selected = if let Some(retry) = retry {
            // A pending step is for a new operation. Retries inherit Task/Step
            // budgets through the original Run, even on a different branch.
            if pipeline.is_some() {
                return Err(Error::Conflict(
                    "same-context retry cannot claim a new pipeline step",
                ));
            }
            let constraint = crate::harness_binding::retry_constraint_in(
                connection,
                &identity.actor,
                &retry.operation,
                retry.claim.as_ref(),
                self.retry_ceilings.intersect(retry.retry_ceilings),
            )?;
            require_retry_context_in(
                connection,
                &retry.operation,
                &self.session,
                branch,
                identity,
                prompt,
                retry.claim.as_ref().and_then(|f| f.startup?.tool_turn()),
            )?;
            Some(constraint)
        } else if let Some(pipeline) = pipeline {
            #[cfg(feature = "pipelines")]
            {
                Some(crate::pipelines::pipeline_harness_constraint_in(
                    connection,
                    &identity.actor,
                    &pipeline.operation,
                    pipeline
                        .step
                        .as_deref()
                        .ok_or(Error::Storage("pipeline binding lost its original step"))?,
                    &self.session,
                    &branch.id,
                    Some(prompt),
                )?)
            }
            #[cfg(not(feature = "pipelines"))]
            {
                let _ = pipeline;
                return Err(Error::Denied(
                    "pipeline admission is unavailable in this build",
                ));
            }
        } else {
            None
        };
        let selected = if let Some(routing) = routing {
            #[cfg(feature = "routing")]
            {
                if retry.is_some() {
                    return Err(Error::Conflict(
                        "same-context retry must reuse its original route",
                    ));
                }
                let constraint = crate::routing::routing_harness_constraint_in(
                    connection,
                    routing,
                    &self.session,
                    &branch.id,
                    prompt,
                    identity,
                )?;
                if selected
                    .as_ref()
                    .is_some_and(|existing| existing != &constraint)
                {
                    return Err(Error::Conflict(
                        "original operation harness constraints disagree",
                    ));
                }
                Some(constraint)
            }
            #[cfg(not(feature = "routing"))]
            {
                let _ = routing;
                return Err(Error::Denied(
                    "routing admission is unavailable in this build",
                ));
            }
        } else {
            selected
        };
        match selected {
            Some(constraint) => Ok(constraint),
            None => crate::harness_binding::current_constraint_in(
                connection,
                &identity.actor,
                &self.session,
                &branch.id,
            ),
        }
    }

    fn with_web_input<T>(&self, f: impl FnOnce(&WebInputScope) -> T) -> Result<Option<T>> {
        WEB_INPUT
            .try_with(|scope| {
                if scope.store.shares_owner(&self.store)
                    && scope.session == self.session
                    && scope.branch
                        == self
                            .cursor
                            .lock()
                            .map_err(|_| Error::Storage("branch cursor unavailable"))?
                            .id
                {
                    Ok(Some(f(scope)))
                } else {
                    Ok(None)
                }
            })
            .unwrap_or(Ok(None))
    }

    fn take_turn_bindings(&self) -> Result<TurnAdmissionBindings> {
        let pending_receipt = self
            .pending_web_receipt
            .lock()
            .map_err(|_| Error::Storage("request binding unavailable"))?
            .take();
        let (actor_receipt, has_turn_options) = self
            .with_web_input(|scope| {
                let receipt = scope.receipt.take();
                (
                    receipt,
                    receipt.is_some() && scope.read_options && scope.options_resolved.get(),
                )
            })?
            .unwrap_or_default();
        if let (Some(pending), Some(claimed)) = (pending_receipt, actor_receipt) {
            if pending != claimed {
                return Err(Error::Conflict("web receipt differs from Actor driver"));
            }
        }
        let receipt = actor_receipt.or(pending_receipt);
        let event_input = self
            .pending_event_input
            .lock()
            .map_err(|_| Error::Storage("EventInput binding unavailable"))?
            .take();
        let retry_binding = self.take_retry_binding()?;
        #[cfg(feature = "pipelines")]
        let pipeline_binding = self
            .pending_pipeline_operation
            .lock()
            .map_err(|_| Error::Storage("pipeline binding unavailable"))?
            .take();
        #[cfg(not(feature = "pipelines"))]
        let pipeline_binding: Option<Arc<PendingOperation>> = None;
        let configured_policy = self
            .pending_retry_policy
            .lock()
            .map_err(|_| Error::Storage("retry policy binding unavailable"))?
            .take();
        #[cfg(feature = "routing")]
        let routing_operation = self
            .pending_routing_operation
            .lock()
            .map_err(|_| Error::Storage("routing binding unavailable"))?
            .take()
            .map(|binding| binding.operation.clone());
        #[cfg(not(feature = "routing"))]
        let routing_operation: Option<String> = None;
        Ok(TurnAdmissionBindings {
            retry_projection: None,
            receipt,
            web_actor: actor_receipt.is_some(),
            has_turn_options,
            queue_execution: crate::queue_execution::QueueExecutionProof::current(),
            event_input,
            retry_binding,
            pipeline_binding,
            configured_policy,
            routing_operation,
        })
    }

    fn begin_sync(
        &self,
        start: TurnStart,
        harness: Option<aw_agent_core::HarnessExecutionPin>,
        capture: Option<aw_agent_core::PendingContextCapture>,
        projection: Option<aw_agent_core::ContextProjection>,
        input_source: InputSource,
        bindings: TurnAdmissionBindings,
    ) -> Result<AdmittedInputSource> {
        let source =
            crate::sandbox_owner::execution::read(self.source_execution.as_ref(), &self.store)?;
        let TurnAdmissionBindings {
            retry_projection,
            receipt,
            web_actor,
            has_turn_options,
            queue_execution,
            event_input,
            retry_binding,
            pipeline_binding,
            configured_policy,
            routing_operation,
        } = bindings;
        let startup = retry_binding
            .as_ref()
            .and_then(|b| b.claim.as_ref()?.startup);
        let required_projection = startup.map(|proof| proof.digest());
        if required_projection.is_some()
            && (required_projection != retry_projection
                || receipt.is_some()
                || queue_execution.is_some()
                || pipeline_binding.is_some()
                || routing_operation.is_some()
                || source.is_some()
                || self.sponsor.is_some()
                || start.identity.actor != self.actor
                || self.store.inner.mode != crate::StoreMode::OwnerLock)
        {
            return Err(Error::Denied(
                "startup retry projection or execution owner changed",
            ));
        }
        let retry_of = retry_binding
            .as_ref()
            .map(|binding| binding.operation.clone());
        if event_input.is_some()
            && (receipt.is_some() || retry_of.is_some() || pipeline_binding.is_some())
        {
            return Err(Error::Denied(
                "EventInput Turn admission cannot also claim a web receipt or workflow lineage",
            ));
        }
        if start.prompt.trim().is_empty()
            || start.prompt.len() > aw_agent_core::limits::MAX_PROMPT_BYTES
        {
            return Err(Error::Limit("invalid prompt size"));
        }
        let mut cursor = self
            .cursor
            .lock()
            .map_err(|_| Error::Storage("branch cursor unavailable"))?;
        let mut c = self.execution_connection()?;
        let process = &c.process;
        let tx = db(c
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate))?;
        let shared_submission = authorize_append_or_shared_receipt(
            &tx,
            &start.identity.actor,
            receipt,
            &self.session,
            &cursor.id,
            Some(&start.prompt),
        )?;
        let s = session_in(&tx, &self.session)?;
        let b = branch_in(&tx, &self.session, &cursor.id)?;
        let writer =
            crate::workspace_writer::require_workspace_writer_for_session(&tx, &self.session)?;
        let harness_constraint = self.harness_constraint_in(
            &tx,
            &start.identity,
            &start.prompt,
            &b,
            retry_binding.as_deref(),
            pipeline_binding.as_deref(),
            routing_operation.as_deref(),
        )?;
        crate::harness_binding::validate_constraint_in(
            &tx,
            &start.identity.actor,
            &self.session,
            &b.id,
            &harness_constraint,
            harness.as_ref(),
        )?;
        if start.identity.actor != self.actor && receipt.is_none() {
            crate::actor_admission::participant_dispatch_in(
                &tx,
                &self.session,
                &b.id,
                &b.head,
                b.revision,
                start.turn_id,
                writer.writer_epoch,
                &start.prompt,
                &start.identity,
            )?;
        }
        context::authorize_node(&tx, &self.session, &b.head, &start.identity.actor)?;
        // A retained journal handle does not reserve admission for a future Turn.
        let agent = crate::agent_owner::AgentKey::new(&self.session, &b.id);
        crate::agent_owner::require_open_admission(&tx, agent)?;
        let identity_json = json(&start.identity)?;
        #[cfg(feature = "routing")]
        if let Some(operation) = routing_operation.as_deref() {
            // harness_constraint_in checked this exact route, prompt and identity in tx.
            if !crate::routing::mark_route_consumed_in(&tx, operation, &identity_json, now())? {
                return Err(Error::Conflict("routing receipt was already consumed"));
            }
        }
        if let Some(source) = source.as_ref() {
            if receipt.is_some()
                || retry_of.is_some()
                || pipeline_binding.is_some()
                || routing_operation.is_some()
                || shared_submission.is_some()
            {
                return Err(Error::Denied(
                    "native source Turn requires its original direct Actor Input",
                ));
            }
            crate::sandbox_owner::execution::require_future_in(
                &tx,
                &start.identity.actor,
                agent,
                Some(source),
            )?;
            crate::model_agent_pause::require_future_admission(&tx, &self.session, &b.id)?;
            crate::actor_admission::source_dispatch_in(
                &tx,
                &self.session,
                &b.id,
                &b.head,
                b.revision,
                start.turn_id,
                writer.writer_epoch,
                &start.prompt,
                true,
            )?;
        } else {
            crate::resources::project::require_active_agent_project(&tx, agent)?;
        }
        let mut pending = context::authorize_model_context_with_source(
            &tx,
            &self.session,
            &b,
            &start.identity,
            crate::SessionParticipationAction::Submit,
            source.as_ref(),
            context::ModelContextScope::Pending,
        )?;
        if b.revision != cursor.revision
            || b.head != cursor.head
            || b.active_run.is_some()
            || start.turn_id != s.next_turn
        {
            return Err(Error::Conflict(
                "session/branch changed; reload before submitting, no automatic rebase",
            ));
        }
        crate::queue_execution::require_previous_delivery_in(&tx, &self.session)?;
        if start.turn_id > (1u64 << 42) - 1 {
            return Err(Error::Limit("turn ID limit reached"));
        }
        let imported: i64 = db(tx.query_row(
            "SELECT import_review_needed FROM sessions WHERE id=?1",
            [&self.session],
            |r| r.get(0),
        ))?;
        if imported != 0 {
            return Err(Error::Denied(
                "review imported history and explicitly acknowledge before execution",
            ));
        }
        let mut event_causal = event_input
            .as_deref()
            .map(|delivery_id| {
                crate::event_input::event_input_scope_for_turn(
                    &tx,
                    delivery_id,
                    &self.session,
                    &b.id,
                )
            })
            .transpose()?;
        let root = crate::queue_execution::available_root_in(
            &tx,
            &self.session,
            key(&s.binding)?,
            &start.identity,
            process.is_none(),
        )?
        .ok_or(Error::Denied("execution root already has an active Run"))?;
        let queue_execution = queue_execution
            .as_deref()
            .filter(|proof| proof.matches(&self.store, &self.session, &b.id, start.turn_id));
        crate::queue_execution::admit_journal_in(
            &tx,
            process.as_ref(),
            &root,
            &start,
            writer.writer_epoch,
            queue_execution,
        )?;
        let count: i64 = db(tx.query_row(
            "SELECT count(*) FROM nodes WHERE session_id=?1",
            [&self.session],
            |r| r.get(0),
        ))?;
        if count >= MAX_SESSION_NODES as i64 - 1 {
            return Err(Error::Limit(
                "session tree limit reached; export and start another session",
            ));
        }
        if let Some(expected) = capture {
            let current = context::apply::pending_capture(
                &tx,
                &start.identity.actor,
                &self.session,
                &b,
                &pending,
            )?;
            if current != expected {
                return Err(Error::Conflict(
                    "pending context changed; prepare again before submitting",
                ));
            }
        }
        #[cfg(feature = "pipelines")]
        let pipeline = pipeline_binding
            .as_ref()
            .and_then(|p| Some((p.operation.as_str(), p.step.as_deref()?)));
        #[cfg(not(feature = "pipelines"))]
        let pipeline = None;
        if let Some(block) = self.store.chat_budget_block_for(
            &tx,
            crate::chat_budget::ChatStep {
                session: &self.session,
                branch: &b.id,
                turn: start.turn_id,
                actor: &start.identity.actor,
                retry: retry_of.as_deref(),
            },
            now(),
            pipeline,
        )? {
            return Err(block.reason);
        }
        let discarded = match projection {
            Some(projection) => projection.apply(&mut pending)?,
            None => Vec::new(),
        };
        let node = id("n")?;
        let run = id("r")?;
        let txid = crate::durability::tx_id()?;
        let mut payload = serde_json::json!({"turn_id":start.turn_id,"prompt":start.prompt,"identity":start.identity});
        if has_turn_options {
            // v77 readers use this durable marker to refuse text-only retries.
            // Keep that guard effective for all original, non-replayable options.
            payload["has_input_media"] = true.into();
        }
        insert_node(
            &tx,
            &self.session,
            &node,
            Some(&b.head),
            "prompt",
            &start.identity.actor,
            payload,
        )?;
        context::apply::consume_pending(
            &tx,
            &start.identity.actor,
            &self.session,
            &pending,
            &discarded,
            &node,
        )?;
        let (operation, attempt_no, policy) = if let Some(existing) = retry_of {
            let (session,origin_head,identity,policy_json,state):(String,String,String,String,String)=db(tx.query_row("SELECT session_id,origin_head,identity_json,retry_policy_json,state FROM llm_operations WHERE id=?1",[&existing],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))))?;
            // The Tool proof above checked the exact attached final node instead.
            if session != self.session
                || (origin_head != b.head && startup.and_then(|p| p.tool_turn()).is_none())
            {
                return Err(Error::Conflict("same-context retry must target the original pinned head; fork from it or create a new operation"));
            }
            let old_identity: aw_agent_core::InvocationIdentity = decode(&identity)?;
            let prior_causal: Option<(Option<String>, Option<u64>)> = db(tx
                .query_row(
                    "SELECT event_causal_root,event_causal_parent_hop
                     FROM runs
                     WHERE operation_id=?1
                     ORDER BY attempt_no DESC LIMIT 1",
                    [&existing],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional())?;
            if let Some((root, parent_hop)) = prior_causal {
                match (root, parent_hop) {
                    (Some(root), Some(parent_event_hop)) => {
                        event_causal = Some(crate::event_causal::CausalScope {
                            root,
                            parent_event_hop,
                        });
                    }
                    (None, None) => {}
                    _ => {
                        return Err(Error::Storage(
                            "retry run causal root/hop columns are inconsistent",
                        ))
                    }
                }
            }
            if !same_retry_destination(&old_identity, &start.identity)
                || (required_projection.is_some() && old_identity != start.identity)
            {
                return Err(Error::Denied(
                    "same-context retry must keep the original account/model/payer/custody/executor selection",
                ));
            }
            if routing_operation.is_some() {
                return Err(Error::Conflict(
                    "same-context retry reuses its original routing selection; a new route receipt is not allowed",
                ));
            }
            if !matches!(
                state.as_str(),
                "interrupted" | "failed" | "needs_attention" | "retry_scheduled"
            ) {
                return Err(Error::Conflict("operation is not awaiting retry"));
            }
            let policy = decode::<crate::RetryPolicy>(&policy_json)?;
            // harness_constraint_in checked the original authorization or exact
            // claim in this same transaction before the Prompt node was appended.
            let next: u32 = db(tx.query_row(
                "SELECT coalesce(max(attempt_no),0)+1 FROM llm_attempts WHERE operation_id=?1",
                [&existing],
                |r| r.get(0),
            ))?;
            (existing, next, policy)
        } else {
            let operation = id("op")?;
            let policy = configured_policy.unwrap_or_else(|| self.default_retry_policy.clone());
            policy.validate()?;
            let kind = if matches!(policy.mode, crate::RetryMode::Autonomous) {
                "autonomous"
            } else {
                "interactive"
            };
            db(tx.execute("INSERT INTO llm_operations(id,session_id,origin_branch_id,origin_head,origin_revision,prompt_node,actor,identity_json,retry_policy_json,kind,state,created_at,origin_writer_epoch,routing_operation_id) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,'running',?11,?12,?13)",params![operation,self.session,b.id,b.head,b.revision,node,start.identity.actor.as_str(),identity_json,json(&policy)?,kind,now(),writer.writer_epoch,routing_operation]))?;
            (operation, 1, policy)
        };
        if attempt_no > policy.max_attempts.max(1) {
            return Err(Error::Conflict("retry policy exhausted before dispatch"));
        }
        db(tx.execute(
            "INSERT INTO runs(
                 id,session_id,branch_id,turn_id,prompt_node,identity_json,root_key,status,
                 started_at,operation_id,attempt_no,produced_from_head,produced_from_revision,
                 attach_status,produced_from_writer_epoch,owner_process_id,owner_store_generation,
                 event_input_delivery_id,event_causal_root,event_causal_parent_hop,opening_retry_projection,startup_retry
             ) VALUES(
                 ?1,?2,?3,?4,?5,?6,?7,'running',?8,?9,?10,?11,?12,'pending',?13,?14,?15,
                 ?16,?17,?18,?19,?20
             )",
            params![
                run,
                self.session,
                b.id,
                start.turn_id,
                node,
                identity_json,
                root,
                now(),
                operation,
                attempt_no,
                b.head,
                b.revision,
                writer.writer_epoch,
                process.as_ref().map(|p| p.process_id.as_str()),
                process.as_ref().map(|p| p.store_generation),
                event_input.as_deref(),
                event_causal.as_ref().map(|scope| scope.root.as_str()),
                event_causal.as_ref().map(|scope| scope.parent_event_hop),
                retry_projection.as_ref().map(|p|p.as_slice()),
                required_projection.is_some(),
            ],
        ))?;
        let input_source = if attempt_no == 1 {
            crate::input_history::record_in(&tx, &run, 0, &input_source, None)?;
            input_source
        } else {
            crate::input_history::copy_retry_opening_in(&tx, &run)?
        };
        if let Some(proof) = queue_execution {
            proof.record_run_in(&tx, &txid, &run)?;
        }
        crate::harness_binding::record_constraint_in(&tx, &run, &harness_constraint)?;
        #[cfg(feature = "pipelines")]
        if let Some(pipeline) = pipeline_binding.as_deref() {
            crate::pipelines::record_pipeline_run_in(
                &tx,
                &start.identity.actor,
                &pipeline.operation,
                pipeline
                    .step
                    .as_deref()
                    .ok_or(Error::Storage("pipeline binding lost its original step"))?,
                &self.session,
                &b.id,
                &start.prompt,
                &run,
            )?;
        }
        db(tx.execute("INSERT INTO llm_attempts(id,operation_id,attempt_no,run_id,dispatch_state,started_at) VALUES(?1,?2,?3,?4,'admitted',?5)",params![id("att")?,operation,attempt_no,run,now()]))?;
        db(tx.execute(
            "UPDATE llm_operations SET prompt_node=?1,state='running',settled_at=NULL WHERE id=?2",
            params![node, operation],
        ))?;
        db(tx.execute(
            "DELETE FROM retry_schedules WHERE operation_id=?1",
            [&operation],
        ))?;
        db(tx.execute("UPDATE recovery_hints SET state='resolved',resolved_at=?1 WHERE operation_id=?2 AND state='open'",params![now(),operation]))?;
        crate::durability::commit_event(
            &tx,
            &txid,
            "llm.attempt_admitted",
            "llm_operation",
            &operation,
            Some(&start.identity.actor),
            serde_json::json!({"session_id":self.session,"branch_id":b.id,"run_id":run,"attempt_no":attempt_no,"source_head":b.head,"source_revision":b.revision,"source_writer_epoch":writer.writer_epoch}),
        )?;
        if let Some(receipt) = receipt {
            let binding = crate::actor_admission::require_web_dispatch_in(
                &tx,
                receipt,
                web_actor,
                &self.session,
                &b,
                writer.writer_epoch,
                &start,
            )?;
            if has_turn_options != binding.is_some_and(|bound| bound.has_turn_options()) {
                return Err(Error::Denied(
                    "original Actor Input options were not resolved",
                ));
            }
            let changed=db(tx.execute("UPDATE web_requests SET native_run_id=?1,owner_process_id=?2,owner_store_generation=?3 WHERE seq=?4 AND actor=?5 AND session_id=?6 AND branch_id=?7 AND state='accepted' AND native_run_id IS NULL",params![run,process.as_ref().map(|p|p.process_id.as_str()),process.as_ref().map(|p|p.store_generation),receipt,start.identity.actor.as_str(),self.session,b.id]))?;
            if changed != 1 {
                return Err(Error::Conflict(
                    "web receipt no longer matches this actor/session/branch",
                ));
            }
        }
        let changed=db(tx.execute("UPDATE branches SET head=?1,active_run=?2,revision=revision+1 WHERE id=?3 AND head=?4 AND revision=?5 AND active_run IS NULL",params![node,run,b.id,b.head,b.revision]))?;
        if changed != 1 {
            return Err(Error::Conflict(
                "branch changed during admission; no provider call started",
            ));
        }
        if let Some(submission) = shared_submission {
            let at = now();
            let admitted = db(tx.execute(
                "UPDATE shared_draft_submissions
                 SET status='admitted',admitted_node_id=?1,updated_at=?2
                 WHERE submission_id=?3 AND status='sealed'",
                params![node, at, submission],
            ))?;
            if admitted != 1 {
                return Err(Error::Conflict(
                    "shared submission changed before branch admission",
                ));
            }
            db(tx.execute(
                "UPDATE shared_drafts
                 SET state='admitted',updated_at=?1
                 WHERE state='sealed' AND EXISTS(
                   SELECT 1 FROM shared_draft_submissions s
                   WHERE s.submission_id=?2
                     AND s.draft_id=shared_drafts.draft_id
                     AND s.generation=shared_drafts.generation
                 )",
                params![at, submission],
            ))?;
        }
        crate::durability::ref_event(
            &tx,
            &b,
            &node,
            b.revision + 1,
            &start.identity.actor,
            "prompt_admitted",
            Some(&run),
            &txid,
        )?;
        db(tx.execute(
            "UPDATE sessions SET next_turn=next_turn+1,updated_at=?1 WHERE id=?2",
            params![now(), self.session],
        ))?;
        let next = branch_in(&tx, &self.session, &b.id)?;
        crate::agent_owner::changed(&tx, agent)?;
        db(tx.commit())?;
        self.store.signal_event_wake();
        if let Some(proof) = queue_execution {
            proof.committed();
        }
        *cursor = next;
        Ok(input_source.into())
    }
    /// Install the issuer on the original child journal; no alternate Agent or provider loop.
    pub fn with_sponsored_funding(
        mut self,
        sponsor: Arc<crate::sponsored_fork::Funding>,
    ) -> Result<Self> {
        sponsor.require_target(&self)?;
        self.sponsor = Some(sponsor);
        Ok(self)
    }

    pub(crate) fn require_sponsor_target(
        &self,
        store: &SessionStore,
        owner: &PrincipalId,
        input: &crate::ActorInputAdmission,
    ) -> Result<()> {
        if !Arc::ptr_eq(&self.store.inner, &store.inner)
            || &self.actor != owner
            || self.session != input.session_id
            || self.branch()?.id != input.branch_id
            || self.source_execution.is_some()
        {
            return Err(Error::Denied(
                "sponsorship requires exact destination owner journal",
            ));
        }
        Ok(())
    }

    pub(crate) fn start_reserved(
        &self,
        attempt: &crate::sponsored_fork::ReservedStart<'_>,
        proposal: &crate::sponsored_fork::SourceProposal<'_>,
    ) -> Result<()> {
        self.append_bound_sync(
            attempt.input.turn_id,
            JournalEntry::InvocationStarted {
                ordinal: attempt.model.ordinal,
                identity: attempt.model.identity.clone(),
                tool_declarations: attempt.model.tool_declarations,
            },
            InvocationFunding::Sponsored(attempt, proposal),
            None,
        )
        .and_then(require_commit)
    }

    /// Commit provider intent, the original child's shared model budget, and any
    /// claimed continuation in one transaction before calling the provider.
    pub async fn start_delegated_invocation(
        &self,
        root_id: &str,
        turn_id: u64,
        ordinal: u32,
        identity: InvocationIdentity,
        tool_declarations: Option<aw_agent_core::ToolDeclarationEvidence>,
    ) -> Result<()> {
        if self.sponsor.is_some() {
            return Err(Error::Denied(
                "sponsored journal requires its original issuer",
            ));
        }
        let handle = self.clone();
        let root_id = root_id.to_owned();
        tokio::task::spawn_blocking(move || {
            handle
                .append_bound_sync(
                    turn_id,
                    JournalEntry::InvocationStarted {
                        ordinal,
                        identity,
                        tool_declarations,
                    },
                    InvocationFunding::Delegated(&root_id),
                    None,
                )
                .and_then(require_commit)
        })
        .await
        .map_err(|_| Error::Storage("journal worker failed"))?
    }

    fn append_entry(
        &self,
        turn_id: u64,
        entry: JournalEntry,
        retry_projection: Option<[u8; 32]>,
        funding: InvocationFunding<'static>,
    ) -> impl std::future::Future<Output = Result<JournalAppend>> {
        let retry_projection = retry_projection.filter(|_| self.wants_retry_projection());
        let this = self.clone();
        async move {
            tokio::task::spawn_blocking(move || {
                this.append_sync(turn_id, entry, retry_projection, funding)
            })
            .await
            .map_err(|_| Error::Storage("journal worker failed"))?
        }
    }

    fn append_sync(
        &self,
        turn_id: u64,
        entry: JournalEntry,
        retry_projection: Option<[u8; 32]>,
        funding: InvocationFunding<'_>,
    ) -> Result<JournalAppend> {
        if let (
            Some(sponsor),
            JournalEntry::InvocationStarted {
                ordinal,
                identity,
                tool_declarations,
            },
        ) = (&self.sponsor, &entry)
        {
            sponsor.start(self, turn_id, *ordinal, identity, tool_declarations)?;
            return Ok(JournalAppend::Committed);
        }
        self.append_bound_sync(turn_id, entry, funding, retry_projection)
    }

    fn append_bound_sync(
        &self,
        turn_id: u64,
        mut entry: JournalEntry,
        funding: InvocationFunding<'_>,
        retry_projection: Option<[u8; 32]>,
    ) -> Result<JournalAppend> {
        if matches!(&entry, JournalEntry::ToolStarted { source: Some(evidence), .. } if evidence.claim_route.is_some())
        {
            return Err(Error::Denied(
                "claim route evidence belongs to the original source journal",
            ));
        }
        let starts = matches!(
            &entry,
            JournalEntry::AuthoritySegmentStarted { .. }
                | JournalEntry::ModelInvocationAdmitted { .. }
                | JournalEntry::InvocationStarted { .. }
                | JournalEntry::ToolStarted { .. }
                | JournalEntry::ToolRevised { .. }
        );
        // Current authority is needed for new admissions, not terminal
        // receipts for already-started effects. Retain it through commit.
        let source = crate::sandbox_owner::execution::read(
            self.source_execution.as_ref().filter(|_| starts),
            &self.store,
        )?;
        let cursor = self.branch()?;
        let process = self.store.process_identity()?;
        let mut c = self.store.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (run, actor, root) = active_run(&tx, &self.session, &cursor.id, turn_id)?;
        let event_time = now();
        authorize_append_or_shared_run(&tx, &actor, &run, &self.session)?;
        let branch = branch_in(&tx, &self.session, &cursor.id)?;
        let agent = crate::agent_owner::AgentKey::new(&self.session, &branch.id);
        context::authorize_node(&tx, &self.session, &branch.head, &actor)?;
        // AW-P6-10F: no stale original WriterEpoch may START another paid
        // invocation, approve a NEW tool-argument revision or START another
        // Tool/OS effect after writer failover/failback. Check atomically
        // inside the original BEGIN IMMEDIATE against the epoch pinned when
        // this exact run was first admitted. Even if the local node later
        // regains ownership, an epoch-1 run must not inherit epoch-3 rights.
        // Factual InvocationFinished/ToolFinished/Assistant receipts are NOT
        // blocked here: already attempted paid/external work must remain
        // journalable for explicit inspection, never discarded/replayed.
        if starts {
            let (admitted_epoch, revision, required): (u64, Option<String>, Option<[u8; 32]>) =
                db(tx.query_row(
                    "SELECT r.produced_from_writer_epoch,h.revision,
                        CASE WHEN r.startup_retry THEN r.opening_retry_projection END
                 FROM runs r JOIN run_harness h ON h.run_id=r.id WHERE r.id=?1",
                    [&run],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                ))?;
            if required.is_some()
                && matches!(&entry, JournalEntry::InvocationStarted { .. })
                && required != retry_projection
            {
                return Err(Error::Denied(
                    "startup retry changed before provider intent",
                ));
            }
            workspace_writer::verify_writer_epoch_for_session(&tx, &self.session, admitted_epoch)?;
            if source.is_none() {
                crate::resources::project::require_active_agent_project(&tx, agent)?;
            }
            let prior_segment = latest_segment_in(&tx, &run)?;
            let segment = match &entry {
                JournalEntry::AuthoritySegmentStarted { segment } => Some(segment),
                _ => prior_segment.as_ref(),
            };
            let caller = segment
                .and_then(|s| s.evidence.as_ref())
                .map_or(&actor, |e| &e.actor);
            // The final permitted response can still propose a Tool. Stop
            // before any new intent, never before recording a factual result.
            if matches!(
                entry,
                JournalEntry::ToolStarted { .. } | JournalEntry::ToolRevised { .. }
            ) {
                if let Some(block) = self.store.chat_budget_block(
                    &tx,
                    crate::chat_budget::ChatStep {
                        session: &self.session,
                        branch: &branch.id,
                        turn: turn_id,
                        actor: caller,
                        retry: None,
                    },
                    event_time,
                )? {
                    return Err(block.reason);
                }
            }
            // Starting another effect needs current access to the originally
            // admitted candidate, not today's selection. Never gate settlement on it.
            if let Some(revision) = revision {
                let scope = crate::harness::authorize_agent(&tx, caller, agent)?;
                crate::harness::candidate_digest_in(&tx, caller, &scope, &revision)?;
            }
            if let Some(segment) = segment.filter(|segment| segment.evidence.is_some()) {
                let evidence = segment
                    .evidence
                    .as_ref()
                    .expect("checked participant evidence");
                let identity = evidence.identity.as_ref().ok_or(Error::Denied(
                    "participant journal segment lacks exact provider identity",
                ))?;
                let action = crate::session_participation::require_segment_in(
                    &tx, agent, segment, identity,
                )?;
                if !matches!(
                    &entry,
                    JournalEntry::ModelInvocationAdmitted { .. }
                        | JournalEntry::InvocationStarted { .. }
                ) {
                    context::authorize_model_context_with_source(
                        &tx,
                        &self.session,
                        &branch,
                        identity,
                        action,
                        source.as_ref(),
                        context::ModelContextScope::Admitted,
                    )?;
                }
                if matches!(&entry, JournalEntry::AuthoritySegmentStarted { .. })
                    && segment.boundary == AuthorityBoundaryKind::Input
                {
                    participant_segment_input_in(
                        &tx,
                        agent,
                        &run,
                        turn_id,
                        admitted_epoch,
                        segment,
                    )?;
                }
            } else if actor != self.actor {
                return Err(Error::Denied(
                    "participant journal effect requires exact Agent access evidence",
                ));
            }
            if let JournalEntry::AuthoritySegmentStarted { segment } = &entry {
                if segment.boundary != AuthorityBoundaryKind::Input {
                    crate::actor_authority_steer::require_accepted_segment_in(
                        &tx,
                        &self.session,
                        &branch.id,
                        turn_id,
                        admitted_epoch,
                        segment,
                    )?;
                }
            }
            if let Some(source) = source.as_ref() {
                source.require_in(&tx, &actor, &self.session, &branch.id, false)?;
                match &mut entry {
                    JournalEntry::AuthoritySegmentStarted { segment }
                        if segment.boundary != AuthorityBoundaryKind::Input =>
                    {
                        return Err(Error::Denied(
                            "native source Turn does not admit shared/control segments",
                        ));
                    }
                    JournalEntry::ToolStarted {
                        record,
                        source: evidence,
                    } => {
                        if record.authored.is_some() {
                            return Err(Error::Denied(
                                "source-bound authored Tool dispatch is not supported",
                            ));
                        }
                        let route = source.require_tool(
                            &record.call.name,
                            &record.effect,
                            &record.execution_site,
                            evidence.as_ref(),
                        )?;
                        // The immutable record and its route proof commit together,
                        // before any native effect claim or worker can start.
                        if let Some(evidence) = evidence {
                            evidence.claim_route = route;
                        }
                    }
                    JournalEntry::ToolRevised { .. } => {
                        return Err(Error::Denied(
                            "native source argument revision is not enabled",
                        ))
                    }
                    _ => {}
                }
            }
        }
        let encoded = json(&entry)?;
        if encoded.len() > 2 * aw_agent_core::tool::MAX_TRACE_BYTES {
            return Err(Error::Limit("journal entry exceeds bound"));
        }
        let count: i64 = db(tx.query_row(
            "SELECT count(*) FROM run_events WHERE run_id=?1",
            [&run],
            |r| r.get(0),
        ))?;
        if count >= 512 {
            return Err(Error::Limit("journal event limit reached"));
        }
        let mut prior_events = None;
        // Every tool fact is checked against the exact prior Assistant and
        // durable run events. A denial is not a started tool, while an effect
        // result cannot be invented without a matching started intent.
        if matches!(
            &entry,
            JournalEntry::ToolDenied { .. }
                | JournalEntry::ToolRevised { .. }
                | JournalEntry::ToolStarted { .. }
                | JournalEntry::ToolFinished { .. }
        ) || db(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM run_events WHERE run_id=?1 AND kind='tool_started'
               AND json_type(payload,'$.record.authored_call_v1')='object')",
            [&run],
            |row| row.get::<_, bool>(0),
        ))? {
            let prior = prior_run_events_in(
                &tx,
                &run,
                &mut prior_events,
                "cannot load prior tool events",
            )?;
            aw_agent_core::journal::validate_tool_entry(prior, &entry)?;
        }
        match &entry {
            JournalEntry::AuthoritySegmentStarted { segment } => {
                segment.validate()?;
                let prior = prior_run_events_in(
                    &tx,
                    &run,
                    &mut prior_events,
                    "cannot load prior AuthoritySegments",
                )?;
                let pending_provider: u32 = db(tx.query_row(
                    "SELECT COUNT(*) - COUNT(CASE WHEN state='received' THEN 1 END)
                     FROM invocation_receipts WHERE run_id=?1",
                    [&run],
                    |row| row.get(0),
                ))?;
                let mut open_tools = std::collections::BTreeSet::<String>::new();
                for event in prior {
                    match event {
                        JournalEntry::ToolStarted { record, .. } => {
                            open_tools.insert(record.call.id.clone());
                        }
                        JournalEntry::ToolFinished { record } => {
                            open_tools.remove(&record.call.id);
                        }
                        _ => {}
                    }
                }
                if pending_provider != 0 || !open_tools.is_empty() {
                    return Err(Error::Conflict(
                        "AuthoritySegment may advance only at a settled provider/tool boundary",
                    ));
                }
                let mut last = 0u32;
                for existing in prior.iter().filter_map(|entry| match entry {
                    JournalEntry::AuthoritySegmentStarted { segment } => Some(segment),
                    _ => None,
                }) {
                    if existing.boundary_id == segment.boundary_id
                        || existing.fingerprint == segment.fingerprint
                    {
                        return Err(Error::Denied(
                            "AuthoritySegment boundary was already journaled",
                        ));
                    }
                    last = last.max(existing.ordinal);
                }
                if segment.ordinal != last.saturating_add(1) {
                    return Err(Error::Denied(
                        "AuthoritySegment ordinal must advance exactly once",
                    ));
                }
            }
            JournalEntry::ModelInvocationAdmitted { admission } => {
                admission.validate()?;
                let prior = prior_run_events_in(
                    &tx,
                    &run,
                    &mut prior_events,
                    "cannot load prior model admissions",
                )?;
                let latest = prior
                    .iter()
                    .rev()
                    .find_map(|entry| match entry {
                        JournalEntry::AuthoritySegmentStarted { segment } => Some(segment),
                        _ => None,
                    })
                    .ok_or(Error::Denied(
                        "ModelInvocationAdmission requires an AuthoritySegment",
                    ))?;
                if admission.authority_segment != latest.ordinal
                    || admission.authority_fingerprint != latest.fingerprint
                {
                    return Err(Error::Denied(
                        "ModelInvocationAdmission is not bound to current AuthoritySegment",
                    ));
                }
                if let Some(evidence) = latest.evidence.as_ref() {
                    evidence.validate()?;
                    evidence.validate_identity(&admission.identity)?;
                    if evidence.actor != admission.identity.actor {
                        return Err(Error::Denied(
                            "ModelInvocationAdmission actor differs from AuthoritySegment actor",
                        ));
                    }
                    let action = match latest.boundary {
                        AuthorityBoundaryKind::Input => crate::SessionParticipationAction::Submit,
                        AuthorityBoundaryKind::Steer | AuthorityBoundaryKind::Interrupt => {
                            crate::SessionParticipationAction::Control
                        }
                    };
                    context::authorize_model_context_with_source(
                        &tx,
                        &self.session,
                        &branch,
                        &admission.identity,
                        action,
                        source.as_ref(),
                        context::ModelContextScope::Admitted,
                    )?;
                } else {
                    if admission.identity.actor != actor {
                        return Err(Error::Denied(
                            "legacy ModelInvocationAdmission actor differs from active run",
                        ));
                    }
                    context::authorize_model_context_with_source(
                        &tx,
                        &self.session,
                        &branch,
                        &admission.identity,
                        crate::SessionParticipationAction::Submit,
                        source.as_ref(),
                        context::ModelContextScope::Admitted,
                    )?;
                }
                if prior.iter().any(|entry| {
                    matches!(
                        entry,
                        JournalEntry::ModelInvocationAdmitted { admission: old }
                            if old.ordinal == admission.ordinal
                                || old.invocation_id == admission.invocation_id
                    )
                }) {
                    return Err(Error::Denied(
                        "ModelInvocationAdmission identity already used",
                    ));
                }
                let (last_ordinal, pending): (u32, u32) = db(tx.query_row(
                    "SELECT COALESCE(MAX(ordinal),0),
                            COUNT(*) - COUNT(CASE WHEN state='received' THEN 1 END)
                     FROM invocation_receipts WHERE run_id=?1",
                    [&run],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                ))?;
                if pending != 0 || last_ordinal.saturating_add(1) != admission.ordinal {
                    return Err(Error::Denied(
                        "ModelInvocationAdmission overlaps or skips a paid attempt",
                    ));
                }
            }
            JournalEntry::InvocationStarted {
                ordinal,
                identity,
                tool_declarations,
            } => {
                if let Some(evidence) = tool_declarations {
                    evidence.validate()?;
                }
                if *ordinal == 0 || *ordinal > 32 {
                    return Err(Error::Denied("invocation identity/ordinal mismatch"));
                }
                let prior = prior_run_events_in(
                    &tx,
                    &run,
                    &mut prior_events,
                    "cannot load prior invocation admission",
                )?;
                if let Some(segment) = prior.iter().rev().find_map(|event| match event {
                    JournalEntry::AuthoritySegmentStarted { segment } => Some(segment),
                    _ => None,
                }) {
                    let admission = prior
                        .iter()
                        .rev()
                        .find_map(|event| match event {
                            JournalEntry::ModelInvocationAdmitted { admission }
                                if admission.ordinal == *ordinal =>
                            {
                                Some(admission)
                            }
                            _ => None,
                        })
                        .ok_or(Error::Denied(
                            "segmented provider invocation lacks ModelInvocationAdmission",
                        ))?;
                    if &admission.identity != identity
                        || &admission.tool_declarations != tool_declarations
                        || admission.authority_segment != segment.ordinal
                        || admission.authority_fingerprint != segment.fingerprint
                    {
                        return Err(Error::Denied(
                            "provider invocation differs from its current AuthoritySegment admission",
                        ));
                    }
                    if let Some(evidence) = segment.evidence.as_ref() {
                        evidence.validate()?;
                        evidence.validate_identity(identity)?;
                        if evidence.actor != identity.actor {
                            return Err(Error::Denied(
                                "provider invocation actor differs from AuthoritySegment actor",
                            ));
                        }
                        let action = match segment.boundary {
                            AuthorityBoundaryKind::Input => {
                                crate::SessionParticipationAction::Submit
                            }
                            AuthorityBoundaryKind::Steer | AuthorityBoundaryKind::Interrupt => {
                                crate::SessionParticipationAction::Control
                            }
                        };
                        context::authorize_model_context_with_source(
                            &tx,
                            &self.session,
                            &branch,
                            identity,
                            action,
                            source.as_ref(),
                            context::ModelContextScope::Admitted,
                        )?;
                    } else {
                        if identity.actor != actor {
                            return Err(Error::Denied(
                                "legacy provider invocation actor differs from active run",
                            ));
                        }
                        context::authorize_model_context_with_source(
                            &tx,
                            &self.session,
                            &branch,
                            identity,
                            crate::SessionParticipationAction::Submit,
                            source.as_ref(),
                            context::ModelContextScope::Admitted,
                        )?;
                    }
                } else {
                    if identity.actor != actor {
                        return Err(Error::Denied(
                            "unsegmented provider invocation actor differs from active run",
                        ));
                    }
                    context::authorize_model_context_with_source(
                        &tx,
                        &self.session,
                        &branch,
                        identity,
                        crate::SessionParticipationAction::Submit,
                        source.as_ref(),
                        context::ModelContextScope::Admitted,
                    )?;
                }
                if let InvocationFunding::Sponsored(attempt, proposal) = funding {
                    let binding = proposal.bind_in(&tx, attempt.input)?;
                    if &binding != attempt.binding || run != attempt.run {
                        return Err(Error::Denied(
                            "sponsored start differs from issuer reservation",
                        ));
                    }
                    let (_, model) = sponsored_attempt_in(&tx, attempt.input, &binding, *ordinal)?;
                    if &model != attempt.model {
                        return Err(Error::Denied(
                            "sponsored model admission changed after reservation",
                        ));
                    }
                } else if crate::sponsored_fork::sponsored_dispatch_in(
                    &tx,
                    &self.session,
                    &branch.id,
                    turn_id,
                )?
                .is_some()
                {
                    return Err(Error::Denied(
                        "sponsored invocation requires a fresh issuer reservation",
                    ));
                }
                // Replace only this Run's opening hold; later rounds pay again.
                if let Some(block) = self.store.invocation_budget_block(
                    &tx,
                    crate::chat_budget::ChatStep {
                        session: &self.session,
                        branch: &branch.id,
                        turn: turn_id,
                        actor: &identity.actor,
                        retry: None,
                    },
                    event_time,
                    &run,
                )? {
                    // Only the admitted operation can opt into deferral. No new
                    // intent or lease; settlement still checks every prior receipt.
                    if matches!(funding, InvocationFunding::OpeningRetry) && *ordinal > 1 {
                        let policy: String = db(tx.query_row(
                            "SELECT o.retry_policy_json FROM runs r JOIN llm_operations o
                             ON o.id=r.operation_id WHERE r.id=?1",
                            [&run],
                            |row| row.get(0),
                        ))?;
                        let policy: crate::RetryPolicy = decode(&policy)?;
                        if policy.mode == crate::RetryMode::Autonomous {
                            return Ok(JournalAppend::DeferredByBudget(block.reason));
                        }
                    }
                    return Err(block.reason);
                }
                // AW-P6-10H: original paid provider invocations are SERIAL
                // and strictly ordinal. The primary key (run_id,ordinal)
                // already bounds these rows to the immutable max 32 provider
                // attempts per Turn. One indexed aggregate inside the same
                // BEGIN IMMEDIATE checks both previous payment closure and
                // missing/overlapping ordinals, before any execution lease.
                // Only a fully closed original response or trusted adapter
                // BeforeDispatch may precede another paid invocation.
                let (last_ordinal, pending): (u32, u32) = db(tx.query_row(
                    "SELECT COALESCE(MAX(ordinal),0),
                            COUNT(*) - COUNT(CASE WHEN state='received' THEN 1 END)
                     FROM invocation_receipts WHERE run_id=?1",
                    [&run],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                ))?;
                if pending != 0 || last_ordinal.checked_add(1) != Some(*ordinal) {
                    return Err(Error::Denied(
                        "original provider ordinal overlaps, skips, or follows an uncertain charge",
                    ));
                }
                if let InvocationFunding::Delegated(root_id) = funding {
                    let reserved = SessionStore::start_delegation_model_in(
                        &tx,
                        &self.actor,
                        root_id,
                        agent,
                        turn_id,
                        *ordinal,
                        identity,
                    )?;
                    if let Err(expired) = reserved.check_deadline() {
                        // Only the exhausted-root marker was written. Acquire the
                        // execution lease and journal provider intent on fresh starts.
                        db(tx.commit())?;
                        return Err(expired);
                    }
                }
                if let Some(process) = process.as_ref() {
                    coordination::acquire_execution_lease_in(
                        &tx,
                        process,
                        &provider_execution_scope(&run, *ordinal),
                        &run,
                        Duration::from_secs(30 * 60),
                    )?;
                }
                let held = self.store.chat_reservation();
                db(tx.execute(
                    "INSERT INTO invocation_receipts(run_id,ordinal,identity_json,state,reserved_tokens,reserved_usd_micros,retry_projection)
                     VALUES(?1,?2,?3,'started',?4,?5,?6)",
                    params![run,ordinal,json(identity)?,held.tokens,held.usd_micros,retry_projection.as_ref().map(|p|p.as_slice())],
                ))?;
                // A trusted no-dispatch retry may have left the prior ordinal
                // terminal. A NEW original ordinal must mark the attempt as
                // provider_started until its own factual terminal receipt.
                db(tx.execute("UPDATE llm_attempts SET dispatch_state='provider_started' WHERE run_id=?1 AND dispatch_state IN ('admitted','provider_settled')",[&run]))?;
            }
            JournalEntry::InvocationFinished { record } => {
                let mut q = db(tx.prepare(
                    "SELECT payload FROM run_events WHERE run_id=?1 AND kind='invocation_started' ORDER BY seq LIMIT 33",
                ))?;
                let rows = db(q.query_map([&run], |row| row.get::<_, String>(0)))?;
                let mut exact = false;
                for row in rows {
                    if let JournalEntry::InvocationStarted {
                        ordinal,
                        identity,
                        tool_declarations,
                    } = decode::<JournalEntry>(&db(row)?)?
                    {
                        if ordinal == record.ordinal {
                            exact = identity == record.identity
                                && tool_declarations == record.tool_declarations;
                            break;
                        }
                    }
                }
                if !exact {
                    return Err(Error::Storage(
                        "invocation result differs from original declaration intent",
                    ));
                }
                // The original single Agent emits only these factual terminal
                // outcomes. An invented status or contradictory CompletionMeta
                // must not turn a possibly charged attempt into a confirmed
                // response or counterfeit a safe pre-dispatch retry. No new
                // JSONL/SQLite schema or billable effect is created here.
                match (record.outcome.as_str(), record.meta.is_some()) {
                    ("response_received", true)
                    | ("not_dispatched", false)
                    | ("stream_rejected", false)
                    | ("failed_or_cancelled", false) => {}
                    _ => {
                        return Err(Error::Denied(
                            "original provider terminal outcome and metadata conflict",
                        ))
                    }
                }
                // The original trusted adapter is the sole source of a
                // BeforeDispatch proof. Its explicit `not_dispatched` outcome
                // with NO provider metadata is a known NO-CALL terminal, not
                // a potentially charged provider response. `received`
                // here means a definitively closed, non-unknown invocation
                // (either actual response or proven no dispatch); metadata
                // remains NULL for the no-dispatch path. Do not treat an
                // arbitrary missing response as this trusted negative proof.
                let terminal_state = if record.meta.is_some()
                    || (record.meta.is_none() && record.outcome == "not_dispatched")
                {
                    "received"
                } else {
                    "unknown"
                };
                // Unverified response usage, missing metadata and lost responses
                // leave the original hold intact until the owner settles it.
                let no_call = (record.outcome == "not_dispatched").then_some(0_u64);
                let changed = db(tx.execute(
                    "UPDATE invocation_receipts SET metadata_json=?1,state=?2,settled_tokens=?6,settled_usd_micros=?6
                     WHERE run_id=?3 AND ordinal=?4 AND identity_json=?5 AND state='started'",
                    params![record.meta.as_ref().map(json).transpose()?,terminal_state,run,record.ordinal,json(&record.identity)?,no_call],
                ))?;
                if changed != 1 {
                    return Err(Error::Storage("missing/mismatched invocation intent"));
                }
                if let Some(process) = process.as_ref() {
                    coordination::settle_execution_scope_in(
                        &tx,
                        process,
                        &provider_execution_scope(&run, record.ordinal),
                        &run,
                    )?;
                }
                // AW-P6-10G: a terminal InvocationFinished without a verified
                // provider response is still UNKNOWN, not a billing success.
                // Count both in-flight and already-terminal-unknown receipts;
                // otherwise one finished-but-unknown call would incorrectly
                // clear the only evidence of a possibly charged attempt.
                let unknown: i64 = db(tx.query_row(
                    "SELECT count(*) FROM invocation_receipts
                     WHERE run_id=?1 AND state IN ('started','unknown')",
                    [&run],
                    |r| r.get(0),
                ))?;
                db(tx.execute(
                    "UPDATE llm_attempts SET dispatch_state=?1 WHERE run_id=?2",
                    params![
                        if unknown == 0 {
                            "provider_settled"
                        } else {
                            "unknown"
                        },
                        run
                    ],
                ))?;
            }
            JournalEntry::Assistant { message } => {
                if message.role != Role::Assistant || message.provider_context.is_some() {
                    return Err(Error::Denied("invalid durable assistant record"));
                }
            }
            JournalEntry::ToolDenied { .. } | JournalEntry::ToolRevised { .. } => {}
            JournalEntry::ToolStarted { record, .. } => {
                if record.effect != ToolEffect::Read {
                    db(tx.execute("UPDATE runs SET possible_effect=1 WHERE id=?1", [&run]))?;
                    db(tx.execute("INSERT INTO hazards(run_id,session_id,root_key,state,updated_at) VALUES(?1,?2,?3,'running',?4) ON CONFLICT(run_id) DO NOTHING",params![run,self.session,root,now()]))?;
                }
            }
            JournalEntry::ToolFinished { record } => {
                if let Some(output) = &record.output {
                    output.validate()?;
                }
            }
        }
        db(tx.execute(
            "INSERT INTO run_events(run_id,kind,payload,created_at) VALUES(?1,?2,?3,?4)",
            params![run, journal_entry_kind(&entry), encoded, event_time],
        ))?;
        db(tx.commit())?;
        if matches!(&entry, JournalEntry::InvocationFinished { record } if record.outcome == "not_dispatched")
            && self.store.chat_reservation() != crate::ChatSpend::default()
        {
            self.store.signal_event_wake();
        }
        Ok(JournalAppend::Committed)
    }
    fn finish_sync(
        &self,
        turn: Turn,
        failure: Option<aw_agent_core::retry::FailureEvidence>,
        updates: &[InputUpdate],
    ) -> Result<()> {
        let mut cursor = self
            .cursor
            .lock()
            .map_err(|_| Error::Storage("branch cursor unavailable"))?;
        let mut c = self.store.connection()?;
        let run = {
            let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
            let (run, _actor, _root) = active_run(&tx, &self.session, &cursor.id, turn.id)?;
            // Final settlement is allowed after a mid-run membership revocation;
            // it records already-attempted work, not permission for another action.
            // The result/attempt fact commits before the branch attachment CAS so a
            // crash cannot erase a paid provider result.
            persist_finish_in(&tx, &run, turn, false, failure, updates)?;
            crate::agent_owner::changed(
                &tx,
                crate::agent_owner::AgentKey::new(&self.session, &cursor.id),
            )?;
            db(tx.commit())?;
            run
        };
        // The run has settled even if branch attachment subsequently conflicts. Readers on
        // this Store will acquire its connection after the attachment attempt releases it.
        self.store.signal_event_wake();
        phase34_after_result_commit_crash_hook();
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        attach_settled_run(&tx, &run)?;
        let next = branch_in(&tx, &self.session, &cursor.id)?;
        crate::agent_owner::changed(
            &tx,
            crate::agent_owner::AgentKey::new(&self.session, &cursor.id),
        )?;
        db(tx.commit())?;
        *cursor = next;
        Ok(())
    }
    fn validate_admitted_harness_in(
        &self,
        tx: &Connection,
        cursor: &BranchInfo,
        turn_id: u64,
        actor: &PrincipalId,
        harness: Option<&HarnessExecutionPin>,
    ) -> Result<()> {
        let run = cursor
            .active_run
            .as_deref()
            .ok_or(Error::Conflict("no admitted Turn"))?;
        match authorize_append_or_shared_run(tx, actor, run, &self.session) {
            Ok(()) => {}
            Err(Error::Denied(_)) => {
                // Control can inspect the pin; the segment still authorizes execution.
                crate::session_participation::execution_access_in(
                    tx,
                    actor,
                    crate::agent_owner::AgentKey::new(&self.session, &cursor.id),
                    crate::SessionParticipationAction::Control,
                )?;
            }
            Err(error) => return Err(error),
        }
        let epoch: u64 = db(tx
            .query_row(
                "SELECT r.produced_from_writer_epoch FROM runs r
                     JOIN branches b ON b.id=r.branch_id AND b.active_run=r.id
                     WHERE r.id=?1 AND r.session_id=?2 AND r.branch_id=?3
                       AND r.turn_id=?4 AND r.status='running'",
                params![run, self.session, cursor.id, turn_id],
                |row| row.get(0),
            )
            .optional())?
        .ok_or(Error::Conflict("no matching active journal run"))?;
        workspace_writer::verify_writer_epoch_for_session(tx, &self.session, epoch)?;
        let constraint = crate::harness_binding::constraint_from_run_in(tx, run)?;
        crate::harness_binding::validate_constraint_in(
            tx,
            actor,
            &self.session,
            &cursor.id,
            &constraint,
            harness,
        )
        .map(drop)
    }

    fn validate_segment_context<'a>(
        &'a self,
        identity: &'a aw_agent_core::InvocationIdentity,
        segment: Option<&'a AuthoritySegment>,
        admitted: Option<(u64, Option<&'a HarnessExecutionPin>)>,
    ) -> JournalFuture<'a, ()> {
        let this = self.clone();
        let identity = identity.clone();
        let segment = segment.cloned();
        let admitted = admitted.map(|(turn, pin)| (turn, pin.cloned()));
        Box::pin(async move {
            let has_turn_options = this
                .with_web_input(|scope| scope.options_resolved.get())?
                .unwrap_or(false);
            tokio::task::spawn_blocking(move || {
                let source = crate::sandbox_owner::execution::read(
                    this.source_execution.as_ref(),
                    &this.store,
                )?;
                let expected = this.branch()?;
                let mut c = this.execution_connection()?;
                let tx = db(c.transaction())?;
                if has_turn_options {
                    crate::actor_admission::authorize_input_options(
                        &tx,
                        &this.session,
                        &identity.actor,
                    )?;
                }
                if let Some((turn, pin)) = admitted {
                    this.validate_admitted_harness_in(
                        &tx,
                        &expected,
                        turn,
                        &identity.actor,
                        pin.as_ref(),
                    )?;
                }
                let b = branch_in(&tx, &this.session, &expected.id)?;
                if b.head != expected.head || b.revision != expected.revision {
                    return Err(Error::Conflict(
                        "stored context changed; reload before inference",
                    ));
                }
                let action = segment_action_in(
                    &tx,
                    &this.actor,
                    &this.session,
                    &b.id,
                    &identity,
                    segment.as_ref(),
                )?;
                context::authorize_model_context_with_source(
                    &tx,
                    &this.session,
                    &b,
                    &identity,
                    action,
                    source.as_ref(),
                    if b.active_run.is_some() {
                        context::ModelContextScope::Admitted
                    } else {
                        context::ModelContextScope::Pending
                    },
                )?;
                db(tx.commit())
            })
            .await
            .map_err(|_| Error::Storage("segment context gate worker failed"))?
        })
    }

    fn acknowledge_sync(&self, note: String) -> Result<()> {
        if note.trim().is_empty() || note.len() > 4096 {
            return Err(Error::Config("inspection note needs 1..4096 bytes".into()));
        }
        let branch = self.branch()?;
        let mut c = self.store.connection()?;
        let process = &c.process;
        let tx = db(c
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, &self.session, &self.actor, true)?;
        // A generic note is not complete original source-effect proof.
        // Source-bearing Turns have their exact Run reconciliation owner.
        crate::sandbox_owner::require_execution_in(&tx, &self.session)?;
        let n: i64 = db(tx.query_row(
            "SELECT count(*) FROM runs WHERE session_id=?1 AND status='running'",
            [&self.session],
            |r| r.get(0),
        ))?;
        if n > 0 {
            return Err(Error::Conflict("a run is still active; restart/recover its owner before inspection acknowledgement"));
        }
        let inspected = {
            let mut update = db(tx.prepare(
                "UPDATE hazards SET state='settled',note=?1,updated_at=?2
                 WHERE session_id=?3 AND state='needs_inspection' RETURNING run_id",
            ))?;
            let rows = db(update.query_map(params![note, now(), self.session], |row| {
                row.get::<_, String>(0)
            }))?;
            db(rows.collect::<rusqlite::Result<Vec<_>>>())?
        };
        db(tx.execute(
            "UPDATE sessions SET import_review_needed=0 WHERE id=?1",
            [&self.session],
        ))?;
        audit(
            &tx,
            &self.session,
            &self.actor,
            "effects.inspected",
            serde_json::json!({"note":note}),
        )?;
        if !inspected.is_empty()
            && crate::actor_admission::settle_inspected_web_in(
                &tx,
                self,
                &branch,
                process.as_ref(),
                &inspected,
            )?
        {
            return self.store.commit_and_wake(tx);
        }
        db(tx.commit())
    }
}
impl TurnJournal for SessionHandle {
    #[cfg(feature = "prompt-image")]
    fn original_input_parts<'a>(
        &'a self,
        turn_id: u64,
        identity: &'a InvocationIdentity,
        prompt: &'a str,
    ) -> Option<JournalFuture<'a, Vec<aw_agent_core::PromptPart>>> {
        let original = self.original_turn_options(turn_id, identity, prompt)?;
        Some(Box::pin(async move {
            let options = original.await?;
            if options.output_schema().is_some() {
                self.with_web_input(|scope| scope.options_resolved.set(false))?;
                return Err(Error::Denied("original Input requires its answer schema"));
            }
            Ok(options.parts)
        }))
    }

    #[cfg(any(feature = "prompt-image", feature = "structured-output"))]
    fn original_turn_options<'a>(
        &'a self,
        turn_id: u64,
        identity: &'a InvocationIdentity,
        prompt: &'a str,
    ) -> Option<JournalFuture<'a, aw_agent_core::TurnOptions>> {
        let original = self
            .with_web_input(|scope| {
                if scope.read_options {
                    scope
                        .receipt
                        .get()
                        .map(|receipt| (receipt, scope.branch.clone()))
                } else {
                    None
                }
            })
            .map(Option::flatten)
            .transpose()?;
        Some(Box::pin(async move {
            let (receipt, branch) = original?;
            let this = self.clone();
            let start = TurnStart {
                turn_id,
                identity: identity.clone(),
                prompt: prompt.to_owned(),
            };
            let options = tokio::task::spawn_blocking(move || {
                this.store.web_input_options_for_dispatch(
                    &this.actor,
                    &this.session,
                    &branch,
                    receipt,
                    &start,
                )
            })
            .await
            .map_err(|_| Error::Storage("original Input reader failed"))??;
            if !options.is_empty() {
                self.with_web_input(|scope| scope.options_resolved.set(true))?
                    .ok_or(Error::Conflict("original web Input scope changed"))?;
            }
            Ok(options)
        }))
    }

    fn validate_harness<'a>(
        &'a self,
        identity: &'a aw_agent_core::InvocationIdentity,
        prompt: &'a str,
        harness: Option<&'a aw_agent_core::HarnessExecutionPin>,
    ) -> JournalFuture<'a, ()> {
        let this = self.clone();
        let identity = identity.clone();
        let prompt = prompt.to_owned();
        let harness = harness.cloned();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let cursor = this.branch()?;
                let retry = this
                    .pending_retry_operation
                    .lock()
                    .map_err(|_| Error::Storage("retry binding unavailable"))?
                    .clone();
                #[cfg(feature = "pipelines")]
                let pipeline = this
                    .pending_pipeline_operation
                    .lock()
                    .map_err(|_| Error::Storage("pipeline binding unavailable"))?
                    .clone();
                #[cfg(not(feature = "pipelines"))]
                let pipeline: Option<Arc<PendingOperation>> = None;
                #[cfg(feature = "routing")]
                let routing = this
                    .pending_routing_operation
                    .lock()
                    .map_err(|_| Error::Storage("routing binding unavailable"))?
                    .clone();
                #[cfg(not(feature = "routing"))]
                let routing: Option<Arc<PendingOperation>> = None;
                let mut connection = this.execution_connection()?;
                let transaction = db(connection.transaction())?;
                let branch = branch_in(&transaction, &this.session, &cursor.id)?;
                let constraint = this.harness_constraint_in(
                    &transaction,
                    &identity,
                    &prompt,
                    &branch,
                    retry.as_deref(),
                    pipeline.as_deref(),
                    routing.as_ref().map(|binding| binding.operation.as_str()),
                )?;
                crate::harness_binding::validate_constraint_in(
                    &transaction,
                    &identity.actor,
                    &this.session,
                    &branch.id,
                    &constraint,
                    harness.as_ref(),
                )?;
                if matches!(
                    constraint,
                    crate::harness_binding::HarnessConstraint::Exact(_)
                ) {
                    crate::harness_binding::require_open_admission_in(
                        &transaction,
                        &this.session,
                        &branch.id,
                    )?;
                }
                db(transaction.commit())
            })
            .await
            .map_err(|_| Error::Storage("harness context gate worker failed"))?
        })
    }

    fn validate_admitted_harness<'a>(
        &'a self,
        turn_id: u64,
        identity: &'a aw_agent_core::InvocationIdentity,
        _prompt: &'a str,
        harness: Option<&'a aw_agent_core::HarnessExecutionPin>,
    ) -> JournalFuture<'a, ()> {
        let this = self.clone();
        let actor = identity.actor.clone();
        let harness = harness.cloned();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let cursor = this.branch()?;
                let mut connection = this.execution_connection()?;
                let tx = db(connection.transaction())?;
                this.validate_admitted_harness_in(&tx, &cursor, turn_id, &actor, harness.as_ref())?;
                db(tx.commit())
            })
            .await
            .map_err(|_| Error::Storage("admitted harness check worker failed"))?
        })
    }

    fn validate_admitted_context<'a>(
        &'a self,
        turn_id: u64,
        identity: &'a InvocationIdentity,
        _prompt: &'a str,
        harness: Option<&'a HarnessExecutionPin>,
        segment: Option<&'a AuthoritySegment>,
    ) -> JournalFuture<'a, ()> {
        self.validate_segment_context(identity, segment, Some((turn_id, harness)))
    }

    fn begin_with_harness<'a>(
        &'a self,
        start: TurnStart,
        harness: aw_agent_core::HarnessExecutionPin,
    ) -> JournalFuture<'a, ()> {
        self.begin_with_context(start, Some(harness), None)
    }

    fn begin_with_context<'a>(
        &'a self,
        start: TurnStart,
        harness: Option<aw_agent_core::HarnessExecutionPin>,
        capture: Option<aw_agent_core::PendingContextCapture>,
    ) -> JournalFuture<'a, ()> {
        self.begin_with_context_projection(start, harness, capture, None)
    }

    fn begin_with_context_projection<'a>(
        &'a self,
        start: TurnStart,
        harness: Option<aw_agent_core::HarnessExecutionPin>,
        capture: Option<aw_agent_core::PendingContextCapture>,
        projection: Option<aw_agent_core::ContextProjection>,
    ) -> JournalFuture<'a, ()> {
        let admission = self.begin_with_input_source(
            start,
            harness,
            capture,
            projection,
            Default::default(),
            None,
        );
        Box::pin(async move { admission.await.map(drop) })
    }

    fn confirm_settled_tools(&self, turn: u64) -> JournalFuture<'_, bool> {
        let this = self.clone();
        let armed = self.wants_retry_projection();
        Box::pin(async move {
            if !armed {
                return Ok(false);
            }
            tokio::task::spawn_blocking(move || {
                let branch = this.branch()?;
                let mut c = this.execution_connection()?;
                let tx = db(c.transaction())?;
                let (run, actor, _) = active_run(&tx, &this.session, &branch.id, turn)?;
                Ok(actor == this.actor
                    && crate::durability::read_round::evidence(&tx, &run, None)?.is_some())
            })
            .await
            .map_err(|_| Error::Storage("checkpoint worker failed"))?
        })
    }

    fn retry_tool_turn(&self) -> Option<u64> {
        OPENING_RETRY
            .try_with(|scope| {
                if !Arc::ptr_eq(&scope.cursor, &self.cursor) {
                    return None;
                }
                scope
                    .expected
                    .as_ref()?
                    .claim
                    .as_ref()?
                    .startup?
                    .tool_turn()
            })
            .ok()
            .flatten()
    }

    fn wants_retry_projection(&self) -> bool {
        OPENING_RETRY
            .try_with(|scope| Arc::ptr_eq(&scope.cursor, &self.cursor))
            .unwrap_or(false)
    }

    fn begin_with_input_source<'a>(
        &'a self,
        start: TurnStart,
        harness: Option<aw_agent_core::HarnessExecutionPin>,
        capture: Option<aw_agent_core::PendingContextCapture>,
        projection: Option<aw_agent_core::ContextProjection>,
        source: InputSource,
        retry_projection: Option<[u8; 32]>,
    ) -> JournalFuture<'a, AdmittedInputSource> {
        let this = self.clone();
        Box::pin(async move {
            if projection.is_some() && capture.is_none() {
                return Err(Error::Denied(
                    "context projection requires an exact pending context capture",
                ));
            }
            let mut bindings = this.take_turn_bindings()?;
            if this.wants_retry_projection() {
                bindings.retry_projection = retry_projection;
            }
            tokio::task::spawn_blocking(move || {
                this.begin_sync(start, harness, capture, projection, source, bindings)
            })
            .await
            .map_err(|_| Error::Storage("journal worker failed"))?
        })
    }

    fn bind_event_input(&self, delivery_id: &str) -> Result<()> {
        SessionHandle::bind_event_input(self, delivery_id)
    }

    fn clear_event_input(&self, delivery_id: &str) -> Result<()> {
        SessionHandle::clear_event_input(self, delivery_id)
    }

    fn validate_context(&self) -> JournalFuture<'_, ()> {
        let this = self.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let source = crate::sandbox_owner::execution::read(
                    this.source_execution.as_ref(),
                    &this.store,
                )?;
                let c = this.execution_connection()?;
                let expected = this.branch()?;
                let b = branch_in(&c, &this.session, &expected.id)?;
                if b.head != expected.head || b.revision != expected.revision {
                    return Err(Error::Conflict(
                        "stored context changed; reload before inference",
                    ));
                }
                if let Some(source) = source.as_ref() {
                    source.require_in(&c, &this.actor, &this.session, &b.id, false)?;
                }
                authorize_append_or_current_shared_submit(&c, &this.actor, &this.session)?;
                context::authorize_node(&c, &this.session, &b.head, &this.actor)
            })
            .await
            .map_err(|_| Error::Storage("context gate worker failed"))?
        })
    }
    fn validate_context_as<'a>(
        &'a self,
        identity: &'a aw_agent_core::InvocationIdentity,
    ) -> JournalFuture<'a, ()> {
        let this = self.clone();
        let identity = identity.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let source = crate::sandbox_owner::execution::read(
                    this.source_execution.as_ref(),
                    &this.store,
                )?;
                let c = this.execution_connection()?;
                if identity.actor != this.actor {
                    crate::session_participation::authorize_in(
                        &c,
                        &identity.actor,
                        &this.session,
                        crate::SessionParticipationAction::Submit,
                    )?;
                }
                let expected = this.branch()?;
                let b = branch_in(&c, &this.session, &expected.id)?;
                if b.head != expected.head || b.revision != expected.revision {
                    return Err(Error::Conflict(
                        "stored context changed; reload before inference",
                    ));
                }
                context::authorize_model_context_with_source(
                    &c,
                    &this.session,
                    &b,
                    &identity,
                    crate::SessionParticipationAction::Submit,
                    source.as_ref(),
                    context::ModelContextScope::Pending,
                )
                .map(drop)
            })
            .await
            .map_err(|_| Error::Storage("context destination gate worker failed"))?
        })
    }
    fn validate_context_for_segment<'a>(
        &'a self,
        identity: &'a aw_agent_core::InvocationIdentity,
        segment: Option<&'a aw_agent_core::AuthoritySegment>,
    ) -> JournalFuture<'a, ()> {
        self.validate_segment_context(identity, segment, None)
    }

    fn additional_context(&self) -> JournalFuture<'_, Vec<aw_agent_core::ContextBlock>> {
        let this = self.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let source = crate::sandbox_owner::execution::read(
                    this.source_execution.as_ref(),
                    &this.store,
                )?;
                let c = this.execution_connection()?;
                let b = branch_in(&c, &this.session, &this.branch()?.id)?;
                if let Some(source) = source.as_ref() {
                    source.require_in(&c, &this.actor, &this.session, &b.id, false)?;
                }
                context::apply::pending_context(&c, &this.actor, &this.session, &b)
            })
            .await
            .map_err(|_| Error::Storage("attachment worker failed"))?
        })
    }

    fn additional_context_as<'a>(
        &'a self,
        identity: &'a aw_agent_core::InvocationIdentity,
    ) -> JournalFuture<'a, Vec<aw_agent_core::ContextBlock>> {
        let this = self.clone();
        let identity = identity.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let source = crate::sandbox_owner::execution::read(
                    this.source_execution.as_ref(),
                    &this.store,
                )?;
                let mut c = this.execution_connection()?;
                let tx = db(c.transaction())?;
                let b = branch_in(&tx, &this.session, &this.branch()?.id)?;
                let blocks = context::authorize_model_context_with_source(
                    &tx,
                    &this.session,
                    &b,
                    &identity,
                    crate::SessionParticipationAction::Submit,
                    source.as_ref(),
                    context::ModelContextScope::Pending,
                )?;
                db(tx.commit())?;
                Ok(blocks)
            })
            .await
            .map_err(|_| Error::Storage("identity-aware attachment worker failed"))?
        })
    }

    fn additional_context_for_segment<'a>(
        &'a self,
        identity: &'a aw_agent_core::InvocationIdentity,
        segment: Option<&'a aw_agent_core::AuthoritySegment>,
    ) -> JournalFuture<'a, Vec<aw_agent_core::ContextBlock>> {
        Box::pin(async move {
            self.prepare_context_for_segment(identity, segment)
                .await
                .map(|prepared| prepared.blocks)
        })
    }

    fn prepare_context_for_segment<'a>(
        &'a self,
        identity: &'a aw_agent_core::InvocationIdentity,
        segment: Option<&'a aw_agent_core::AuthoritySegment>,
    ) -> JournalFuture<'a, aw_agent_core::PreparedContextBlocks> {
        let this = self.clone();
        let identity = identity.clone();
        let segment = segment.cloned();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let source = crate::sandbox_owner::execution::read(
                    this.source_execution.as_ref(),
                    &this.store,
                )?;
                let expected = this.branch()?;
                let mut c = this.execution_connection()?;
                let tx = db(c.transaction())?;
                let b = branch_in(&tx, &this.session, &expected.id)?;
                if b.head != expected.head || b.revision != expected.revision {
                    return Err(Error::Conflict(
                        "stored context changed; reload before attachment projection",
                    ));
                }
                let action = segment_action_in(
                    &tx,
                    &this.actor,
                    &this.session,
                    &b.id,
                    &identity,
                    segment.as_ref(),
                )?;
                let blocks = context::authorize_model_context_with_source(
                    &tx,
                    &this.session,
                    &b,
                    &identity,
                    action,
                    source.as_ref(),
                    context::ModelContextScope::Pending,
                )?;
                let capture = context::apply::pending_capture(
                    &tx,
                    &identity.actor,
                    &this.session,
                    &b,
                    &blocks,
                )?;
                db(tx.commit())?;
                Ok(aw_agent_core::PreparedContextBlocks {
                    blocks,
                    capture: Some(capture),
                })
            })
            .await
            .map_err(|_| Error::Storage("segment-aware attachment worker failed"))?
        })
    }

    fn requires_output_gate(&self) -> JournalFuture<'_, bool> {
        let this = self.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let c = this.execution_connection()?;
                let b = branch_in(&c, &this.session, &this.branch()?.id)?;
                Ok(!context::dependencies(&c, &b.head)?.is_empty()
                    || !context::apply::pending_context(&c, &this.actor, &this.session, &b)?
                        .is_empty())
            })
            .await
            .map_err(|_| Error::Storage("output gate worker failed"))?
        })
    }

    fn restore_input_sources(&self, history: &HistoryState) -> Result<Option<RestoredInputs>> {
        if history.turns.is_empty() {
            return Ok(Some(RestoredInputs::default()));
        }
        let branch = self.branch()?;
        if branch.active_run.is_some() {
            return Ok(Some(RestoredInputs::default()));
        }
        let read = self.execution_connection().and_then(|mut connection| {
            let tx = db(connection.transaction())?;
            crate::input_history::read_in(&tx, &self.actor, &branch, Some(history))
                .map(|(_, sources)| sources)
        });
        match read {
            // A Session reader need not have Agent View. Missing disclosure
            // authority or a stale projection must not fall back to live labels.
            Err(Error::Denied(_) | Error::Conflict(_)) => Ok(Some(RestoredInputs::default())),
            result => result.map(Some),
        }
    }

    fn owner_incarnation(&self) -> Option<&str> {
        self.owner_incarnation.as_deref()
    }

    fn invocation_scope(&self) -> Result<Option<aw_agent_core::InvocationScope>> {
        Ok(Some(aw_agent_core::InvocationScope {
            session_id: self.session.clone(),
            branch_id: self.branch()?.id,
        }))
    }

    fn begin<'a>(&'a self, start: TurnStart) -> JournalFuture<'a, ()> {
        self.begin_with_context(start, None, None)
    }
    fn append<'a>(&'a self, turn_id: u64, entry: JournalEntry) -> JournalFuture<'a, ()> {
        self.append_invocation_start(turn_id, entry, None)
    }
    fn append_invocation_start<'a>(
        &'a self,
        turn_id: u64,
        entry: JournalEntry,
        retry_projection: Option<[u8; 32]>,
    ) -> JournalFuture<'a, ()> {
        let append = self.append_entry(
            turn_id,
            entry,
            retry_projection,
            InvocationFunding::Ordinary,
        );
        Box::pin(async move { append.await.and_then(require_commit) })
    }
    fn append_opening_retry<'a>(
        &'a self,
        turn_id: u64,
        entry: JournalEntry,
        retry_projection: Option<[u8; 32]>,
    ) -> JournalFuture<'a, JournalAppend> {
        Box::pin(self.append_entry(
            turn_id,
            entry,
            retry_projection,
            InvocationFunding::OpeningRetry,
        ))
    }
    fn append_authored_tool_start<'a>(
        &'a self,
        turn_id: u64,
        intent: aw_agent_core::journal::AuthoredToolIntent<'a>,
    ) -> JournalFuture<'a, ToolRecord> {
        Box::pin(async move {
            let record = intent.to_record()?;
            self.append(
                turn_id,
                JournalEntry::ToolStarted {
                    record: record.clone(),
                    source: Some(intent.source.clone()),
                },
            )
            .await?;
            Ok(record)
        })
    }

    fn finish<'a>(&'a self, turn: Turn) -> JournalFuture<'a, ()> {
        self.finish_with_failure(turn, None)
    }

    fn finish_with_failure<'a>(
        &'a self,
        turn: Turn,
        failure: Option<aw_agent_core::retry::FailureEvidence>,
    ) -> JournalFuture<'a, ()> {
        self.finish_with_input_sources(turn, failure, &[])
    }
    fn finish_with_input_sources<'a>(
        &'a self,
        turn: Turn,
        failure: Option<aw_agent_core::retry::FailureEvidence>,
        updates: &[InputUpdate],
    ) -> JournalFuture<'a, ()> {
        let this = self.clone();
        let updates = updates.to_vec();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || this.finish_sync(turn, failure, &updates))
                .await
                .map_err(|_| Error::Storage("journal worker failed"))?
        })
    }
    fn acknowledge<'a>(&'a self, note: String) -> JournalFuture<'a, ()> {
        let this = self.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || this.acknowledge_sync(note))
                .await
                .map_err(|_| Error::Storage("journal worker failed"))?
        })
    }
}
fn provider_execution_scope(run: &str, ordinal: u32) -> String {
    format!("provider:{run}:invocation:{ordinal}")
}

fn active_run(
    c: &Connection,
    session: &str,
    branch: &str,
    turn: u64,
) -> Result<(String, PrincipalId, String)> {
    let row:Option<(String,String,String)>=db(c.query_row("SELECT r.id,r.identity_json,r.root_key FROM runs r JOIN branches b ON b.id=r.branch_id WHERE r.session_id=?1 AND r.branch_id=?2 AND r.turn_id=?3 AND r.status='running' AND b.active_run=r.id",params![session,branch,turn],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional())?;
    let Some((id, identity, root)) = row else {
        return Err(Error::Conflict("no matching active journal run"));
    };
    let identity: aw_agent_core::InvocationIdentity = decode(&identity)?;
    Ok((id, identity.actor, root))
}
#[cfg(test)]
fn phase34_after_result_commit_crash_hook() {
    let Ok(path) = std::env::var("AW_PHASE34_RESULT_COMMIT_READY") else {
        return;
    };
    let _ = std::fs::write(path, b"result_committed");
    std::thread::sleep(std::time::Duration::from_secs(60));
}
#[cfg(not(test))]
fn phase34_after_result_commit_crash_hook() {}

const RUN_EVENT_PAYLOADS: &str =
    "SELECT payload FROM run_events WHERE run_id=?1 ORDER BY seq LIMIT 513";

fn journal_entry_kind(entry: &JournalEntry) -> &'static str {
    match entry {
        JournalEntry::AuthoritySegmentStarted { .. } => "authority_segment_started",
        JournalEntry::ModelInvocationAdmitted { .. } => "model_invocation_admitted",
        JournalEntry::InvocationStarted { .. } => "invocation_started",
        JournalEntry::InvocationFinished { .. } => "invocation_finished",
        JournalEntry::Assistant { .. } => "assistant",
        JournalEntry::ToolDenied { .. } => "tool_denied",
        JournalEntry::ToolRevised { .. } => "tool_revised",
        JournalEntry::ToolStarted { .. } => "tool_started",
        JournalEntry::ToolFinished { .. } => "tool_finished",
    }
}

/// Original (payload, seq, kind) projection. A mismatched index must not
/// hide a Tool intent, receipt or authority boundary during recovery.
pub(crate) fn sequenced_journal_row(row: &rusqlite::Row<'_>) -> Result<(u64, JournalEntry)> {
    let entry = db(decode_journal_row(row))??;
    let kind = db(row.get_ref(2))?
        .as_str()
        .map_err(|_| Error::Storage("invalid original journal kind"))?;
    if kind != journal_entry_kind(&entry) {
        return Err(Error::Conflict(
            "original Run journal kind differs from payload",
        ));
    }
    Ok((db(row.get(1))?, entry))
}

fn decode_journal_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Result<JournalEntry>> {
    let value = row.get_ref(0)?;
    let payload = value.as_str().map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, value.data_type(), Box::new(error))
    })?;
    Ok(decode(payload))
}

/// Share the original history only within this append transaction. The
/// caller checks the event bound before reading any prior entries.
fn prior_run_events_in<'a>(
    c: &Connection,
    run: &str,
    cache: &'a mut Option<Vec<JournalEntry>>,
    cannot_load: &'static str,
) -> Result<&'a [JournalEntry]> {
    if cache.is_none() {
        let mut query = db(c.prepare_cached(RUN_EVENT_PAYLOADS))?;
        let rows = db(query.query_map([run], decode_journal_row))?;
        *cache = Some(
            rows.map(|row| row.map_err(|_| Error::Storage(cannot_load))?)
                .collect::<Result<_>>()?,
        );
    }
    Ok(cache.as_deref().expect("loaded prior Run events"))
}

/// Read the original receipt projection under the same settlement transaction.
pub(crate) fn original_run_receipts(
    c: &Connection,
    run: &str,
) -> Result<aw_agent_core::journal::OriginalRunReceipts> {
    let mut query = db(c.prepare_cached(RUN_EVENT_PAYLOADS))?;
    let rows = db(query.query_map([run], decode_journal_row))?;
    aw_agent_core::journal::project_run_receipts(rows.map(|row| db(row)?))
}

/// AW-P6-10J: `context_messages` is only a future MODEL-CONTEXT projection.
/// It cannot elevate provider/model/Host trust by adding an unjournaled
/// System message, fabricate Assistant ToolCall authority, or forge a Tool
/// result for a call that never actually produced a factual Tool receipt.
///
/// Keep original typed Hook projections legal: successful/failing/denied
/// Tool-result *text* can differ from the factual ToolOutput content, and
/// streaming `Turn.answer` may differ from the durable Assistant fragments.
/// Thus we check the original roles/call names and complete immutable
/// Assistant proposals, NEVER the optional Hook-visible Tool-result text.
fn validate_original_context_projection(
    c: &Connection,
    session: &str,
    branch: &str,
    turn: &Turn,
    original: &aw_agent_core::journal::OriginalRunReceipts,
) -> Result<()> {
    let Some((user, rest)) = turn.context_messages.split_first() else {
        // Historical empty traces and failed/recovered Turns have no retained
        // provider-bound context, and may still be kept as factual history.
        return Ok(());
    };
    if user.role != Role::User
        || user.id != turn.id * 1024
        || user.content != turn.prompt
        || !user.tool_calls.is_empty()
        || user.tool_call_id.is_some()
        || user.name.is_some()
        || user.provider_context.is_some()
    {
        return Err(Error::Denied(
            "final Turn context must begin with original User prompt",
        ));
    }
    let steer_segments = original
        .authority_segments
        .iter()
        .filter(|segment| segment.boundary != AuthorityBoundaryKind::Input)
        .collect::<Vec<_>>();
    let steer_facts =
        crate::actor_authority_steer::current_for_segments_in(c, session, &steer_segments)?;
    let mut next_steer = 0usize;
    let mut next_assistant = 0usize;
    for message in rest {
        match message.role {
            Role::Assistant => {
                let encoded = json(message)?;
                let found = if turn.outcome == Outcome::Completed {
                    // Complete Agent history cannot silently skip earlier
                    // provider ToolCall/Assistant messages and substitute a
                    // later one. They are emitted in exactly model order.
                    let matched = original
                        .assistants
                        .get(next_assistant)
                        .is_some_and(|actual| json(actual).is_ok_and(|v| v == encoded));
                    if matched {
                        next_assistant += 1;
                    }
                    matched
                } else {
                    // Failed/cancelled execution may stop after the durable
                    // Assistant event but BEFORE its context projection.
                    // Permit only a factual ordered subsequence in that case.
                    let mut matched = false;
                    while let Some(actual) = original.assistants.get(next_assistant) {
                        next_assistant += 1;
                        if json(actual)? == encoded {
                            matched = true;
                            break;
                        }
                    }
                    matched
                };
                if !found {
                    return Err(Error::Denied(
                        "final Turn Assistant/context proposal is not in immutable original journal",
                    ));
                }
            }
            Role::Tool => {
                let Some(id) = message.tool_call_id.as_deref() else {
                    return Err(Error::Denied(
                        "final Turn Tool context lacks original call ID",
                    ));
                };
                let matched = original.tool_records.iter().any(|record| {
                    record.call.id == id
                        && message.name.as_deref() == Some(record.call.name.as_str())
                        && matches!(
                            record.status,
                            ToolStatus::Succeeded | ToolStatus::Failed | ToolStatus::Denied
                        )
                        && record.output.is_some()
                });
                if !matched {
                    return Err(Error::Denied(
                        "final Turn Tool context lacks factual original Tool receipt",
                    ));
                }
            }
            Role::System => {
                return Err(Error::Denied(
                    "final Turn cannot invent System context authority",
                ));
            }
            Role::User => {
                if !message.tool_calls.is_empty()
                    || message.tool_call_id.is_some()
                    || message.name.is_some()
                    || message.provider_context.is_some()
                {
                    return Err(Error::Denied(
                        "same-Turn steering User context contains assistant/tool-only fields",
                    ));
                }
                let segment = steer_segments.get(next_steer).ok_or(Error::Denied(
                    "additional User context lacks immutable AuthoritySegment",
                ))?;
                let fact = steer_facts.get(&segment.boundary_id).ok_or(Error::Denied(
                    "additional User context lacks encrypted steer custody",
                ))?;
                let payload_sha256 =
                    format!("{:x}", sha2::Sha256::digest(message.content.as_bytes()));
                if fact.request.session_id != session
                    || fact.request.branch_id != branch
                    || fact.request.turn_id != turn.id
                    || !matches!(
                        fact.state,
                        crate::AuthoritySteerState::Accepted | crate::AuthoritySteerState::Applied
                    )
                    || fact.payload_sha256 != payload_sha256
                    || !fact.matches_segment(segment)?
                {
                    return Err(Error::Denied(
                        "same-Turn User context differs from steer custody/segment evidence",
                    ));
                }
                next_steer += 1;
            }
        }
    }
    if turn.outcome == Outcome::Completed && next_assistant != original.assistants.len() {
        return Err(Error::Denied(
            "completed Turn context omits original immutable provider Assistant messages",
        ));
    }
    if turn.outcome == Outcome::Completed && next_steer != steer_segments.len() {
        return Err(Error::Denied(
            "completed Turn context omits an admitted same-Turn steering boundary",
        ));
    }
    Ok(())
}

// The segment and encrypted control already matched the final trace. Only a
// singleton applied host Send back to the same Agent can name its editor.
fn native_control_editor_in(
    c: &Connection,
    session: &str,
    branch: &str,
    turn: u64,
    segment: &AuthoritySegment,
) -> Result<Option<PrincipalId>> {
    let kind = match segment.boundary {
        AuthorityBoundaryKind::Steer => "steer",
        AuthorityBoundaryKind::Interrupt => "interrupt",
        AuthorityBoundaryKind::Input => return Ok(None),
    };
    let agent =
        crate::agent_owner::canonical_ref(c, crate::agent_owner::AgentKey::new(session, branch))?;
    let mut query = db(c.prepare_cached(
        "SELECT a.actor,m.request_id,json_extract(m.result_json,'$.sent[0].id')
         FROM audit a JOIN sessions s ON s.id=a.session_id AND s.owner=a.actor
         JOIN agent_input_mutation_replay m ON m.actor_user_id=s.owner_user_id
           AND m.request_id=json_extract(a.data_json,'$.request_id')
           AND m.fingerprint=json_extract(a.data_json,'$.fingerprint')
         WHERE a.session_id=?1 AND a.action='actor.host.operation'
           AND json_extract(a.data_json,'$.version')=1
           AND json_extract(a.data_json,'$.kind')='inputs_send'
           AND json_extract(a.data_json,'$.caller_user')=m.actor_user_id
           AND json_extract(a.data_json,'$.origin_branch')=?2
           AND json_extract(a.data_json,'$.target_session')=?1
           AND json_extract(a.data_json,'$.target_branch')=?2
           AND m.session_id=?1 AND m.branch_id=?2 AND m.operation='send'
           AND m.state='applied' AND m.resulting_inputs_rev>0 AND json_valid(m.result_json)
           AND json_array_length(m.result_json,'$.sent')=1
           AND json_extract(m.result_json,'$.sent[0].creator')=m.actor_user_id
           AND json_extract(m.result_json,'$.sent[0].last_editor')=m.actor_user_id
           AND json_extract(m.result_json,'$.sent[0].intent.turn')=?3
           AND json_extract(m.result_json,'$.sent[0].intent.kind')=?4",
    ))?;
    let mut rows = db(query.query(params![session, branch, turn, kind]))?;
    let mut editor = None;
    while let Some(row) = db(rows.next())? {
        let send: String = db(row.get(1))?;
        let Some(id) = db(row.get::<_, Option<String>>(2))? else {
            continue;
        };
        if is_sha256_id(&id, "q:")
            && crate::agent_input_plan::runtime_request_id(&send, &agent, &id, kind)
                == segment.boundary_id
        {
            if editor.is_some() {
                return Ok(None);
            }
            editor = Some(PrincipalId::new(db(row.get::<_, String>(0))?)?);
        }
    }
    Ok(editor)
}

fn persist_finish_in(
    c: &Connection,
    run: &str,
    mut turn: Turn,
    recovered: bool,
    failure: Option<aw_agent_core::retry::FailureEvidence>,
    updates: &[InputUpdate],
) -> Result<()> {
    super::types::validate_turn(&turn)?;
    let (session,branch,prompt_node,identity,possible,operation,attempt_no,source_head,source_revision):(String,String,String,String,i64,String,u32,String,u64)=db(c.query_row("SELECT session_id,branch_id,prompt_node,identity_json,possible_effect,operation_id,attempt_no,produced_from_head,produced_from_revision FROM runs WHERE id=?1 AND status='running'",[run],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?))))?;
    let who: aw_agent_core::InvocationIdentity = decode(&identity)?;
    let prompt = node_in(c, &session, &prompt_node)?;
    if turn.actor.as_ref() != Some(&who.actor)
        || turn.prompt != prompt.payload["prompt"].as_str().unwrap_or("")
        || turn.model != who.model
        || turn.profile != who.account_id
    {
        return Err(Error::Storage("final turn differs from admitted intent"));
    }
    let original = original_run_receipts(c, run)?;
    turn.validate_authored_tools()?;
    validate_original_context_projection(c, &session, &branch, &turn, &original)?;
    // The Turn is a PRESENTATION/REPLAY PROJECTION, not a writable source of
    // paid usage, provider identity or Tool outcome. Compare complete bounded
    // records to the immutable original started/finished/denied receipts.
    // Recovery uses this same projection, not a separately reimplemented
    // (potentially more permissive) reconstruction algorithm.
    // The top-level completion metadata is not an independent token/usage
    // ledger. When supplied, it MUST agree with one actually journaled
    // provider completion; a hook/presenter cannot invent a higher bill.
    // Absence is allowed for interrupted/recovered Turns and older factual
    // attachments whose receipt lives in the invocation records themselves.
    let metadata_factual = match turn.meta.as_ref() {
        None => true,
        Some(meta) => {
            let serialized = json(meta)?;
            original.invocations.iter().any(|record| {
                record
                    .meta
                    .as_ref()
                    .is_some_and(|actual| json(actual).is_ok_and(|fact| fact == serialized))
            })
        }
    };
    let unknown_provider_completed = turn.outcome == Outcome::Completed
        && original.invocations.iter().any(|record| {
            matches!(
                record.outcome.as_str(),
                "failed_or_cancelled" | "stream_rejected" | "interrupted_unknown"
            )
        });
    if json(&turn.invocations)? != json(&original.invocations)?
        || json(&turn.tool_records)? != json(&original.tool_records)?
        || !metadata_factual
        || unknown_provider_completed
        || (turn.outcome == Outcome::Completed && original.has_unfinished_effect)
    {
        return Err(Error::Denied(
            "final Turn provider/Tool receipts differ from immutable original journal",
        ));
    }
    if !updates.is_empty() {
        let segments = original
            .authority_segments
            .iter()
            .filter(|s| s.boundary != AuthorityBoundaryKind::Input);
        let incorporated = turn
            .context_messages
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(_, message)| message.role == Role::User)
            .zip(segments.clone())
            .map(|((index, _), segment)| (index, segment.evidence.as_ref().map(|e| &e.actor)));
        if !incorporated.eq(updates.iter().map(|(i, _, actor)| (*i, actor.as_ref()))) {
            return Err(Error::Denied(
                "input sources differ from incorporated updates",
            ));
        }
        for ((index, source, actor), segment) in updates.iter().zip(segments) {
            let editor = source.resolve_control_editor(segment, || {
                native_control_editor_in(c, &session, &branch, turn.id, segment)
            })?;
            crate::input_history::record_in(c, run, *index, source, actor.as_ref().or(editor))?;
        }
    }
    // A projected answer-only retry is not permission to trust the Turn's
    // write flag. Match the complete original journal again under the writer.
    let verified_tools = !recovered
        && !turn.needs_reconciliation
        && attempt_no == 1
        && turn.outcome == Outcome::Failed
        && !turn.tool_records.is_empty()
        && failure.is_some_and(|f| f.cause == aw_agent_core::retry::Failure::BeforeDispatch)
        && crate::durability::read_round::evidence(c, run, Some(&turn))?.is_some();
    turn.needs_reconciliation |=
        possible != 0 && !verified_tools && (recovered || turn.outcome != Outcome::Completed);
    let node = id("n")?;
    insert_node(
        c,
        &session,
        &node,
        Some(&prompt_node),
        "turn",
        &who.actor,
        serde_json::to_value(&turn).map_err(|_| Error::Storage("invalid final turn"))?,
    )?;
    let status = if recovered {
        "interrupted"
    } else {
        match turn.outcome {
            Outcome::Completed => "completed",
            Outcome::Failed => "failed",
            Outcome::Cancelled => "cancelled",
            Outcome::Incomplete => "incomplete",
        }
    };
    // This transaction deliberately leaves attach_status=pending and the branch
    // active_run in place. A later short transaction performs only the canonical
    // ref attachment CAS. Startup reconciles any durable pending attachment
    // without another provider call.
    db(c.execute(
        "UPDATE runs SET status=?1,final_node=?2,ended_at=?3 WHERE id=?4 AND status='running' AND attach_status='pending'",
        params![status, node, now(), run],
    ))?;
    // Settle hazards before testing continuation eligibility in this same transaction.
    db(c.execute(
        "UPDATE hazards SET state=?1,updated_at=?2 WHERE run_id=?3",
        params![
            if turn.needs_reconciliation {
                "needs_inspection"
            } else {
                "settled"
            },
            now(),
            run
        ],
    ))?;
    // An earlier InvocationFinished(meta=None) already changed state to
    // 'unknown': it is NOT cured by the absence of an in-flight 'started'
    // row when the final Turn is attached or the owner is crash-recovered.
    let unknown: i64 = db(c.query_row(
        "SELECT count(*) FROM invocation_receipts
         WHERE run_id=?1 AND state IN ('started','unknown')",
        [run],
        |r| r.get(0),
    ))?;
    db(c.execute(
        "UPDATE invocation_receipts SET state='unknown' WHERE run_id=?1 AND state='started'",
        [run],
    ))?;
    let attempt_dispatch = if unknown > 0 {
        "unknown"
    } else {
        "provider_settled"
    };
    db(c.execute(
        "UPDATE llm_attempts SET dispatch_state=?1,outcome=?2,settled_at=?3 WHERE run_id=?4",
        params![attempt_dispatch, status, now(), run],
    ))?;
    let op_state = if recovered || unknown > 0 {
        "interrupted"
    } else if turn.outcome == Outcome::Completed {
        "completed"
    } else {
        "failed"
    };
    db(c.execute(
        "UPDATE llm_operations SET state=?1,settled_at=?2 WHERE id=?3",
        params![op_state, now(), operation],
    ))?;
    // An explicit no-dispatch receipt is the only stock automatic retry
    // boundary. Timing and other temporary errors alone do not establish it.
    let settled_failure = !recovered && unknown == 0 && turn.outcome == Outcome::Failed;
    let refused = settled_failure
        && failure.is_some_and(|f| f.cause == aw_agent_core::retry::Failure::BeforeDispatch)
        && !original.invocations.is_empty()
        && original
            .invocations
            .iter()
            .all(|i| i.outcome == "not_dispatched");
    let has_tools = possible != 0
        || !original.tool_records.is_empty()
        || original.assistants.iter().any(|m| !m.tool_calls.is_empty());
    // The last receipt proves nothing about replaying the opening or the Tool.
    let post_tool_hold = settled_failure
        && has_tools
        && failure.is_none_or(|f| f.cause == aw_agent_core::retry::Failure::BeforeDispatch)
        && original
            .invocations
            .split_last()
            .is_some_and(|(last, prior)| {
                last.outcome == "not_dispatched"
                    && prior.iter().any(|i| i.outcome == "response_received")
            });
    if recovered || unknown > 0 || refused || post_tool_hold {
        let policy_json: String = db(c.query_row(
            "SELECT retry_policy_json FROM llm_operations WHERE id=?1",
            [&operation],
            |r| r.get(0),
        ))?;
        let policy: crate::RetryPolicy = decode(&policy_json)?;
        let has_turn_options = prompt.payload["has_input_media"].as_bool() == Some(true);
        let autonomous = matches!(policy.mode, crate::RetryMode::Autonomous);
        let remaining = attempt_no < policy.max_attempts;
        // Inspection can settle effects, not restore consumed or omitted inputs.
        let empty_projections =
            crate::durability::retry_projections_are_empty_in(c, &session, &operation)?;
        let opening_inputs = original
            .authority_segments
            .iter()
            .all(|s| s.boundary == AuthorityBoundaryKind::Input)
            && empty_projections
            && crate::durability::retry_history_is_local_in(c, &session, &branch)?;
        let at = now();
        let due = if autonomous {
            policy.due_at(at, attempt_no)
        } else {
            at
        };
        let provider_floor = failure.and_then(|e| e.not_before_micros());
        let due = provider_floor.map_or(due, |at| due.max(at));
        // Expiry withholds a retry, never settlement or effect inspection.
        let in_time = policy
            .bounds()
            .deadline_in(c, &operation)?
            .is_none_or(|end| due < end);
        let interactive = !autonomous
            && remaining
            && in_time
            && !has_turn_options
            && opening_inputs
            && !has_tools;
        // A refused continuation is not a fresh opening. Never offer it
        // through an opening-only claim, including after another owner loss.
        let after_tools = attempt_no > 1
            && db(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM runs r JOIN invocation_receipts i ON i.run_id=r.id
             WHERE r.operation_id=?1 AND r.attempt_no=1 AND r.opening_retry_projection IS NULL
             AND i.ordinal IN (2,3) AND i.retry_projection IS NOT NULL)",
                [&operation],
                |r| r.get::<_, bool>(0),
            ))?;
        let saved_tools = post_tool_hold
            && attempt_no == 1
            && opening_inputs
            && autonomous
            && policy.restart == aw_agent_core::retry::Restart::RetryLast
            && !policy.retry_unknown
            && verified_tools;
        let original_step = opening_inputs
            && !after_tools
            && !has_tools
            && original.assistants.is_empty()
            && original.assistant_text.is_empty()
            && turn.answer.is_empty()
            && (refused || original.invocations.len() <= 1);
        // A terminal unknown can hide cancellation, a provider hold or a server
        // wait. Without Turn settlement only an unfinished start is retryable
        // as unknown, not a recorded failure with missing classification.
        let retryable = if recovered {
            unknown == 0
                || original
                    .invocations
                    .iter()
                    .all(|i| i.outcome == "interrupted_unknown")
        } else {
            failure.is_some_and(|e| e.temporary())
        };
        let auto_retry = autonomous
            && (saved_tools || (original_step && (refused || policy.retry_unknown)))
            && remaining
            && !has_turn_options
            && turn.outcome == Outcome::Failed
            && retryable;
        // A clean child Run can still share an interrupted parent's physical root.
        // possible_effect records intent forever, even for an Edit with a
        // verified successful receipt and an independently settled hazard.
        let uncertain_effect = possible != 0 && !verified_tools;
        let inspect = uncertain_effect
            || (auto_retry && context::needs_reconciliation_in(c, &session_in(c, &session)?)?);
        let schedule = auto_retry && in_time && !inspect;
        let kind = if interactive {
            // Interactive text retries find this hint again after inspection.
            "retry_available"
        } else if inspect {
            "effects_unknown"
        } else if schedule {
            "retry_scheduled"
        } else {
            "llm_unknown"
        };
        let severity = if inspect { "blocking" } else { "warning" };
        let message = if uncertain_effect {
            "The process stopped after an external effect may have begun. Inspect and reconcile tool effects."
        } else if inspect {
            "The execution root requires inspection before retrying this operation."
        } else if saved_tools && schedule && possible != 0 {
            "Read and Edit settled. Reauthorize disclosure with agent recover-due --tools-mode rw on this Agent. Neither Tool will run again."
        } else if saved_tools && schedule {
            "Read saved. Reauthorize disclosure with agent recover-due --tools-mode read-only on this Agent. Only the final model request may run."
        } else if post_tool_hold || after_tools {
            "The last model request was not dispatched. No verified continuation after the Tool step. Inspect the original Turn; the opening prompt will not be repeated."
        } else if has_tools {
            "No verified continuation after the Tool step. Inspect the original Turn; the opening prompt will not be repeated."
        } else if has_turn_options {
            "The request was interrupted. Inspect the original receipt. A new attempt requires a new submission with the original Input options."
        } else if !empty_projections {
            "One-prompt context cannot be restored by retry. Inspect the original Turn and submit a new request with the intended attachments."
        } else if !opening_inputs {
            "Retrying the opening prompt would lose a same-Turn Input or inherited history. Inspect the original Turn; no retry is scheduled."
        } else if refused {
            if schedule {
                "No provider dispatch. A new attempt is scheduled under the original policy."
            } else if interactive {
                "No provider dispatch. Confirm before retrying the original request."
            } else {
                "No provider dispatch. No further attempt is scheduled."
            }
        } else if !remaining {
            "The request was interrupted. Usage may have occurred; the retry attempt limit was reached."
        } else if !in_time {
            "Usage may have occurred. No retry fits the original operation's elapsed time limit."
        } else if schedule {
            "Usage may have occurred. The autonomous retry policy has scheduled a new attempt."
        } else if autonomous {
            "Usage may have occurred. No automatic retry is scheduled."
        } else if failure.is_some() {
            "Usage may have occurred. Retrying requires confirmation and may incur another charge."
        } else {
            "The process stopped after an LLM call may have been dispatched. Usage may have occurred; retry creates a new paid attempt."
        };
        let message = match failure {
            Some(evidence) if unknown > 0 && (inspect || has_tools) => {
                format!("{message} {evidence}")
            }
            Some(evidence) if unknown > 0 => format!("{evidence} {message}"),
            _ => message.to_owned(),
        };
        let actions: &[&str] = if inspect {
            &["inspect_effects", "leave_unresolved"]
        } else if interactive {
            &[
                "retry_same_context",
                "retry_from_current_branch",
                "leave_unresolved",
            ]
        } else if schedule {
            &[]
        } else {
            &["leave_unresolved"]
        };
        let hint = id("hint")?;
        let details = serde_json::json!({
            "operation_id": operation, "run_id": run, "attempt_no": attempt_no,
            "provider_dispatch_unknown": unknown > 0, "effects_unknown": uncertain_effect,
            "provider_failure": failure.map(|e| e.cause),
            "provider_not_before": failure.and_then(|e| e.not_before_micros()),
            "origin_head": source_head, "origin_revision": source_revision,
            "prompt": turn.prompt, "actions": actions,
        });
        db(c.execute(
            "INSERT INTO recovery_hints(id,operation_id,session_id,branch_id,kind,severity,message,action_json,state,created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,'open',?9)",
            params![hint, operation, session, branch, kind, severity, message, json(&details)?, now()],
        ))?;
        if schedule {
            db(c.execute("INSERT INTO retry_schedules(operation_id,generation,state,due_at,next_attempt_no,updated_at) VALUES(?1,1,'scheduled',?2,?3,?4) ON CONFLICT(operation_id) DO UPDATE SET generation=generation+1,state='scheduled',due_at=excluded.due_at,next_attempt_no=excluded.next_attempt_no,claimed_by_client=NULL,claim_generation=NULL,updated_at=excluded.updated_at",params![operation,due,attempt_no+1,now()]))?;
            db(c.execute(
                "UPDATE llm_operations SET state='retry_scheduled' WHERE id=?1",
                [&operation],
            ))?;
        } else if interactive && !inspect {
            db(c.execute("INSERT INTO retry_schedules(operation_id,generation,state,next_attempt_no,updated_at,due_at) VALUES(?1,1,'waiting_user',?2,?3,?4) ON CONFLICT(operation_id) DO UPDATE SET generation=generation+1,state='waiting_user',due_at=excluded.due_at,next_attempt_no=excluded.next_attempt_no,claimed_by_client=NULL,claim_generation=NULL,updated_at=excluded.updated_at",params![operation,attempt_no+1,now(),provider_floor]))?;
        }
    } else {
        db(c.execute(
            "DELETE FROM retry_schedules WHERE operation_id=?1",
            [&operation],
        ))?;
    }
    db(c.execute(
        "UPDATE web_requests SET state=?1 WHERE native_run_id=?2 AND state='accepted'",
        params![if recovered { "interrupted" } else { "settled" }, run],
    ))?;
    db(c.execute(
        "UPDATE sessions SET updated_at=?1 WHERE id=?2",
        params![now(), session],
    ))?;
    let txid = crate::durability::tx_id()?;
    let agent_ref =
        crate::agent_owner::canonical_ref(c, crate::agent_owner::AgentKey::new(&session, &branch))?;
    // Once the provider outcome/unknown state is durably represented in the
    // operation ledger, the process-coordination lease no longer owns replay
    // safety. Releasing it here never turns an unknown call into a retry; retry
    // authority remains the explicit/persisted operation policy above.
    coordination::reconcile_provider_run_leases(c, run)?;
    crate::durability::commit_event(
        c,
        &txid,
        "llm.attempt_settled",
        "llm_operation",
        &operation,
        Some(&who.actor),
        serde_json::json!({
            "agent_ref":agent_ref,
            "turn":turn.id,
            "session_id":session,
            "branch_id":branch,
            "run_id":run,
            "attempt_no":attempt_no,
            "outcome":status,
            "dispatch_unknown":unknown>0,
            "attach_status":"pending"
        }),
    )?;
    Ok(())
}

fn attach_settled_run(c: &Connection, run: &str) -> Result<bool> {
    let row: Option<(
        String,
        String,
        String,
        String,
        String,
        u32,
        String,
        u64,
        u64,
        String,
        String,
        u64,
    )> = db(c
        .query_row(
            "SELECT session_id,branch_id,prompt_node,identity_json,operation_id,attempt_no,
                produced_from_head,produced_from_revision,produced_from_writer_epoch,
                final_node,attach_status,turn_id
         FROM runs WHERE id=?1 AND status<>'running'",
            [run],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                    r.get(11)?,
                ))
            },
        )
        .optional())?;
    let Some((
        session,
        branch,
        prompt_node,
        identity,
        operation,
        attempt_no,
        source_head,
        source_revision,
        source_writer_epoch,
        node,
        attach_status,
        turn_id,
    )) = row
    else {
        return Err(Error::Conflict("settled run is unavailable for attachment"));
    };
    if attach_status == "attached" {
        return Ok(true);
    }
    if attach_status != "pending" {
        return Ok(false);
    }
    let who: aw_agent_core::InvocationIdentity = decode(&identity)?;
    let branch_before = branch_in(c, &session, &branch)?;
    let writer_matches =
        crate::workspace_writer::verify_writer_epoch_for_session(c, &session, source_writer_epoch)
            .is_ok();
    let txid = crate::durability::tx_id()?;
    let attached = if writer_matches
        && branch_before.active_run.as_deref() == Some(run)
        && branch_before.head == prompt_node
    {
        let changed=db(c.execute("UPDATE branches SET head=?1,revision=revision+1,active_run=NULL WHERE id=?2 AND active_run=?3 AND head=?4 AND revision=?5",params![node,branch,run,prompt_node,branch_before.revision]))?;
        if changed == 1 {
            let run_changed = db(c.execute(
                "UPDATE runs SET attach_status='attached' WHERE id=?1 AND attach_status='pending'",
                [run],
            ))?;
            if run_changed != 1 {
                return Err(Error::Conflict("run attachment state changed during CAS"));
            }
            crate::durability::ref_event(
                c,
                &branch_before,
                &node,
                branch_before.revision + 1,
                &who.actor,
                "run_settled",
                Some(run),
                &txid,
            )?;
            true
        } else {
            false
        }
    } else {
        false
    };
    if !attached {
        let changed = db(c.execute(
            "UPDATE runs SET attach_status='conflict' WHERE id=?1 AND attach_status='pending'",
            [run],
        ))?;
        if changed != 1 {
            return Ok(false);
        }
        db(c.execute(
            "UPDATE branches SET active_run=NULL WHERE id=?1 AND active_run=?2",
            params![branch, run],
        ))?;
        let hint = id("hint")?;
        db(c.execute("INSERT INTO recovery_hints(id,operation_id,session_id,branch_id,kind,severity,message,action_json,state,created_at) VALUES(?1,?2,?3,?4,'attachment_conflict','warning','A completed model result could not attach because the branch moved. The paid result is preserved; do not regenerate automatically.',?5,'open',?6)",params![hint,operation,session,branch,json(&serde_json::json!({"operation_id":operation,"run_id":run,"result_node":node,"produced_from_head":source_head,"produced_from_revision":source_revision,"produced_from_writer_epoch":source_writer_epoch,"writer_epoch_still_current":writer_matches,"actions":["fork_from_original","compare","summarize","leave_unattached"]}))?,now()]))?;
    }
    if attached {
        crate::agent_job_events::commit_turn_settled_in(c, &session, &branch, turn_id, &who.actor)?;
    }
    crate::durability::commit_event(
        c,
        &txid,
        if attached {
            "llm.result_attached"
        } else {
            "llm.result_attachment_conflict"
        },
        "llm_operation",
        &operation,
        Some(&who.actor),
        serde_json::json!({"session_id":session,"branch_id":branch,"run_id":run,"attempt_no":attempt_no,"result_node":node,"attach_status":if attached{"attached"}else{"conflict"}}),
    )?;
    Ok(attached)
}

pub(crate) fn reserve_web_in(
    tx: &rusqlite::Transaction<'_>,
    process: Option<&crate::coordination::ProcessIdentity>,
    actor: &PrincipalId,
    web: &crate::WebInputRequest<'_>,
    session: &str,
    branch: &str,
) -> Result<(WebReceipt, bool)> {
    let crate::WebInputRequest {
        request_id: request,
        fingerprint,
        view_revision: revision,
    } = *web;
    if request.is_empty()
        || request.len() > 64
        || !request
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    {
        return Err(Error::Config("invalid request ID".into()));
    }
    if fingerprint.len() != 64 || !fingerprint.bytes().all(|x| x.is_ascii_hexdigit()) {
        return Err(Error::Config("invalid request fingerprint".into()));
    }
    let _shared_submission =
        authorize_append_or_shared_request(tx, actor, request, session, branch)?;
    if let Some((digest, receipt)) = web_receipt_row(tx, actor, request)? {
        if digest == fingerprint {
            return Ok((receipt, false));
        }
        return Err(Error::Conflict(
            "request ID already belongs to another exact request",
        ));
    }
    let b = branch_in(tx, session, branch)?;
    if b.active_run.is_some() {
        return Err(Error::Conflict("branch busy"));
    }
    let count: i64 = db(tx.query_row("SELECT count(*) FROM web_requests", [], |r| r.get(0)))?;
    if count >= 100_000 {
        return Err(Error::Limit(
            "durable request limit; archive/rotate the store explicitly",
        ));
    }
    db(tx.execute("INSERT INTO web_requests(actor,request_id,fingerprint,session_id,branch_id,view_revision,state,created_at,owner_process_id,owner_store_generation) VALUES(?1,?2,?3,?4,?5,?6,'accepted',?7,?8,?9)",params![actor.as_str(),request,fingerprint,session,b.id,revision,now(),process.map(|p|p.process_id.as_str()),process.map(|p|p.store_generation)]))?;
    let receipt = WebReceipt {
        run_id: tx.last_insert_rowid() as u64,
        revision,
        state: "accepted".into(),
        session_id: session.into(),
        branch_id: b.id,
        native_run_id: None,
        input_id: None,
        turn_id: None,
        parts: Vec::new(),
        output_schema_sha256: None,
    };
    Ok((receipt, true))
}

fn web_prompt_agent_view(
    tx: &Connection,
    actor: &PrincipalId,
    original: (&str, &str),
) -> Result<()> {
    let agent = crate::agent_owner::AgentKey::new(original.0, original.1);
    crate::agent_owner::authorize_permission(
        tx,
        actor,
        agent,
        crate::agent_owner::AgentPermission::View,
    )?;
    Ok(())
}

fn web_receipt_row(
    connection: &Connection,
    actor: &PrincipalId,
    request: &str,
) -> Result<Option<(String, WebReceipt)>> {
    let row = db(connection
        .query_row(
            "SELECT w.fingerprint,w.seq,w.view_revision,w.state,w.session_id,w.branch_id,w.native_run_id,
                json_extract(f.data_json,'$.admission.request_id'), r.turn_id,
                json_extract(f.data_json,'$.web.parts'),json_extract(f.data_json,'$.web.output_schema_sha256')
             FROM web_requests w LEFT JOIN runs r ON r.id=w.native_run_id
               AND r.session_id=w.session_id AND r.branch_id=w.branch_id
             LEFT JOIN audit f ON f.seq=(
                 SELECT a.seq FROM audit a
                 WHERE a.session_id=w.session_id AND a.actor=w.actor AND a.action=?3
                   AND json_extract(a.data_json,'$.web.run_id')=w.seq
                   AND json_extract(a.data_json,'$.admission.request_id') IN (?4,?5)
                   AND json_extract(a.data_json,'$.admission.branch_id')=w.branch_id
                 ORDER BY a.seq DESC LIMIT 1)
             WHERE w.actor=?1 AND w.request_id=?2",
            params![actor.as_str(), request, crate::actor_admission::ACTION, crate::types::web_input_id(actor,request), crate::types::web_resume_input_id(actor,request)],
            |row| {
                Ok((
                    row.get(0)?,
                    WebReceipt {
                        run_id: row.get(1)?,
                        revision: row.get(2)?,
                        state: row.get(3)?,
                        session_id: row.get(4)?,
                        branch_id: row.get(5)?,
                        native_run_id: row.get(6)?,
                        input_id: row.get(7)?,
                        turn_id: row.get(8)?,
                        parts: Vec::new(),
                        output_schema_sha256: row.get(10)?,
                    },
                    row.get::<_, Option<String>>(9)?,
                ))
            },
        )
        .optional())?;
    row.map(|(digest, mut receipt, parts)| {
        if parts.is_some() || receipt.output_schema_sha256.is_some() {
            crate::actor_admission::authorize_input_options(
                connection,
                &receipt.session_id,
                actor,
            )?;
        }
        if let Some(parts) = parts {
            receipt.parts = decode(&parts)?;
        }
        Ok((digest, receipt))
    })
    .transpose()
}

impl SessionStore {
    /// Run only after exclusive process ownership is acquired. Reconstruction
    /// never calls a model/tool, never guesses a successful result, and preserves
    /// all durable model attempts and possible effect hazards.
    pub(crate) fn recover(&self) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let mut changed_agents = BTreeSet::<(String, String)>::new();
        crate::auxiliary::recover_in(&tx, self.trusted_local_direct())?;
        self.recover_subagent_execution_bindings_after_owner_restart(&tx)?;
        self.recover_subagents_after_owner_restart(&tx)?;
        crate::workflow_history::recover_in(&tx, self.trusted_local_direct())?;
        let runs = {
            let direct = self.trusted_local_direct();
            if direct {
                let unowned: i64 = db(tx.query_row(
                    "SELECT count(*) FROM runs WHERE status='running' AND (owner_process_id IS NULL OR owner_store_generation IS NULL)",
                    [],
                    |r| r.get(0),
                ))?;
                if unowned != 0 {
                    return Err(Error::Conflict(
                        "direct mode found a running pre-v20/unowned run; reopen once in owner mode for authoritative recovery",
                    ));
                }
            }
            let sql = if direct {
                "SELECT r.id,r.session_id,r.branch_id,r.turn_id,r.prompt_node,r.identity_json,r.possible_effect
                 FROM runs r
                 LEFT JOIN local_process_incarnations p ON p.process_id=r.owner_process_id
                 WHERE r.status='running'
                   AND r.owner_process_id IS NOT NULL
                   AND (p.process_id IS NULL OR p.state<>'active'
                        OR p.store_generation<>r.owner_store_generation
                        OR (p.lease_expires_at IS NOT NULL AND p.lease_expires_at<=?1))
                 ORDER BY r.started_at"
            } else {
                "SELECT r.id,r.session_id,r.branch_id,r.turn_id,r.prompt_node,r.identity_json,r.possible_effect
                 FROM runs r
                 LEFT JOIN local_process_incarnations p ON p.process_id=r.owner_process_id
                 WHERE r.status='running'
                   AND (r.owner_process_id IS NULL OR p.process_id IS NULL OR p.state<>'active'
                        OR p.store_generation<>r.owner_store_generation
                        OR (p.lease_expires_at IS NOT NULL AND p.lease_expires_at<=?1))
                 ORDER BY r.started_at"
            };
            let mut q = db(tx.prepare(sql))?;
            let map = |r: &rusqlite::Row<'_>| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, u64>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                ))
            };
            let rows = db(q.query_map([now()], map))?;
            db(rows.collect::<rusqlite::Result<Vec<_>>>())?
        };
        for (run, session, branch, turn_id, prompt_node, identity, possible) in runs {
            let identity: aw_agent_core::InvocationIdentity = decode(&identity)?;
            let prompt = node_in(&tx, &session, &prompt_node)?.payload["prompt"]
                .as_str()
                .ok_or(Error::Storage("missing admitted prompt"))?
                .to_owned();
            let original = original_run_receipts(&tx, &run)?;
            let turn=Turn{id:turn_id,prompt,answer:original.assistant_text,model:identity.model.clone(),profile:identity.account_id.clone(),outcome:Outcome::Failed,
                meta:None,error:Some("owner stopped before final settlement; recorded intent recovered, no action replayed".into()),actor:Some(identity.actor.clone()),tool_records:original.tool_records,
                invocations:original.invocations,context_messages:Vec::new(),needs_reconciliation:possible!=0};
            persist_finish_in(&tx, &run, turn, true, None, &[])?;
            attach_settled_run(&tx, &run)?;
            audit(
                &tx,
                &session,
                &identity.actor,
                "run.recovered",
                serde_json::json!({"run_id":run,"effects_unknown":possible!=0}),
            )?;
            changed_agents.insert((session, branch));
        }
        let pending_attachments = {
            let mut q = db(tx.prepare(
                "SELECT id,session_id,branch_id FROM runs
                 WHERE status<>'running' AND attach_status='pending' ORDER BY ended_at,id",
            ))?;
            let rows = db(q.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            }))?;
            db(rows.collect::<rusqlite::Result<Vec<_>>>())?
        };
        for (run, session, branch) in pending_attachments {
            attach_settled_run(&tx, &run)?;
            changed_agents.insert((session, branch));
        }
        // Phase 40 routing classifiers are paid external effects separate from
        // Chat turns. A dead/fenced owner can only convert a started attempt to
        // an inspectable unknown state; recovery never creates another attempt.
        let routing_at = now();
        let routing_where = if self.trusted_local_direct() {
            "state='started' AND EXISTS(
               SELECT 1 FROM local_process_incarnations p
               WHERE p.process_id=routing_attempts.owner_process_id
                 AND (p.state<>'active' OR p.store_generation<>routing_attempts.owner_store_generation
                      OR (p.lease_expires_at IS NOT NULL AND p.lease_expires_at<=?1)))"
        } else {
            "state='started' AND (
               NOT EXISTS(SELECT 1 FROM local_process_incarnations p WHERE p.process_id=routing_attempts.owner_process_id)
               OR EXISTS(
                 SELECT 1 FROM local_process_incarnations p
                 WHERE p.process_id=routing_attempts.owner_process_id
                   AND (p.state<>'active' OR p.store_generation<>routing_attempts.owner_store_generation
                        OR (p.lease_expires_at IS NOT NULL AND p.lease_expires_at<=?1))))"
        };
        db(tx.execute(
            &format!(
                "UPDATE routing_attempts
                 SET state='unknown_external_effect',
                     error='owning process stopped after routing classifier intent; usage may be unknown; no replay',
                     settled_at=?1
                 WHERE {routing_where}"
            ),
            [routing_at],
        ))?;
        db(tx.execute(
            "UPDATE routing_operations
             SET state='unknown_external_effect',
                 error='routing classifier owner stopped after dispatch intent; usage may be unknown; no replay',
                 updated_at=?1
             WHERE state='classifier_started' AND EXISTS(
               SELECT 1 FROM routing_attempts a
               WHERE a.operation_id=routing_operations.id AND a.state='unknown_external_effect')",
            [routing_at],
        ))?;

        if self.trusted_local_direct() {
            let unowned_context: i64 = db(tx.query_row(
                "SELECT count(*) FROM context_operations WHERE state='started' AND (owner_process_id IS NULL OR owner_store_generation IS NULL)",
                [],
                |r| r.get(0),
            ))?;
            let unowned_web: i64 = db(tx.query_row(
                "SELECT count(*) FROM web_requests WHERE state='accepted' AND (owner_process_id IS NULL OR owner_store_generation IS NULL)",
                [],
                |r| r.get(0),
            ))?;
            if unowned_context != 0 || unowned_web != 0 {
                return Err(Error::Conflict(
                    "direct mode found unowned in-progress context/web state; reopen once in owner mode for authoritative recovery",
                ));
            }
            let at = now();
            db(tx.execute(
                "UPDATE context_operations
                 SET state='interrupted',error='owning local process stopped; usage may be unknown; no replay',settled_at=?1
                 WHERE state='started' AND EXISTS(
                   SELECT 1 FROM local_process_incarnations p
                   WHERE p.process_id=context_operations.owner_process_id
                     AND (p.state<>'active' OR p.store_generation<>context_operations.owner_store_generation
                          OR (p.lease_expires_at IS NOT NULL AND p.lease_expires_at<=?1)))",
                [at],
            ))?;
        } else {
            let at = now();
            db(tx.execute(
                "UPDATE context_operations
                 SET state='interrupted',error='owning local process stopped; usage may be unknown; no replay',settled_at=?1
                 WHERE state='started' AND (
                   owner_process_id IS NULL OR EXISTS(
                     SELECT 1 FROM local_process_incarnations p
                     WHERE p.process_id=context_operations.owner_process_id
                       AND (p.state<>'active' OR p.store_generation<>context_operations.owner_store_generation
                            OR (p.lease_expires_at IS NOT NULL AND p.lease_expires_at<=?1))))",
                [at],
            ))?;
        }
        // A stopped browser can release its undelivered Actor Input. Already-dispatching
        // Inputs keep their original inspection boundary and all native Run evidence.
        let interrupted = {
            let mut update = db(tx.prepare(
                "UPDATE web_requests SET state='interrupted' WHERE state='accepted' AND (
                   (?1=0 AND owner_process_id IS NULL) OR EXISTS(
                     SELECT 1 FROM local_process_incarnations p
                     WHERE p.process_id=web_requests.owner_process_id
                       AND (p.state<>'active' OR p.store_generation<>web_requests.owner_store_generation
                            OR (p.lease_expires_at IS NOT NULL AND p.lease_expires_at<=?2))))
                 RETURNING seq, actor,session_id,request_id,native_run_id",
            ))?;
            let rows = db(
                update.query_map(params![self.trusted_local_direct(), now()], |row| {
                    Ok((
                        row.get::<_, u64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, Option<String>>(4)?,
                    ))
                }),
            )?;
            db(rows.collect::<rusqlite::Result<Vec<_>>>())?
        };
        for (receipt, actor, session, request, run) in interrupted {
            if run.is_none() {
                let actor = PrincipalId::new(actor)?;
                crate::actor_admission::retire_unstarted_web_in(
                    &tx, receipt, &actor, &session, &request, true,
                )?;
            }
        }
        for (session, branch) in &changed_agents {
            let agent = crate::agent_owner::AgentKey::new(session, branch);
            if crate::agent_owner::lifecycle(&tx, agent)?.0 != "closed" {
                crate::agent_owner::changed(&tx, agent)?;
            }
        }
        db(tx.commit())?;
        Ok(())
    }
    /// Durable browser deduplication. The request actor/target is supplied by the
    /// authenticated host. Acceptance is not a completed model response.
    pub fn reserve_web(
        &self,
        actor: &PrincipalId,
        request: &str,
        fingerprint: &str,
        session: &str,
        branch: &str,
        revision: u64,
    ) -> Result<WebReceipt> {
        let web = crate::WebInputRequest {
            request_id: request,
            fingerprint,
            view_revision: revision,
        };
        self.reserve_web_prompt(actor, &web, session, branch, None)
            .map(|(receipt, _)| receipt)
    }

    /// Direct prompts only. The flag is true only for a newly accepted request.
    pub fn reserve_web_prompt(
        &self,
        actor: &PrincipalId,
        web: &crate::WebInputRequest<'_>,
        session: &str,
        branch: &str,
        retry: Option<&str>,
    ) -> Result<(WebReceipt, bool)> {
        let mut c = self.connection()?;
        let process = &c.process;
        let tx = db(c
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (receipt, new) = reserve_web_in(&tx, process.as_ref(), actor, web, session, branch)?;
        // Actor Inputs check their own exact Turn. Here a denial rolls back
        // only a fresh receipt, after authorization and exact deduplication.
        if new && self.inner.chat_budgets.get().is_some() {
            let turn = session_record_in(&tx, session)?.next_turn;
            let at = now();
            let check = |branch: &str| {
                let step = crate::chat_budget::ChatStep {
                    session,
                    branch,
                    turn,
                    actor,
                    retry,
                };
                match self.chat_budget_block(&tx, step, at)? {
                    Some(block) => Err(block.reason),
                    None => Ok(()),
                }
            };
            if let Some(operation) = retry {
                // Never probe another actor's or Session's retry ancestry.
                authorize(&tx, session, actor, true)?;
                let origin: String = db(tx
                    .query_row(
                        "SELECT origin_branch_id FROM llm_operations
                         WHERE id=?1 AND session_id=?2 AND actor=?3",
                        params![operation, session, actor.as_str()],
                        |row| row.get(0),
                    )
                    .optional())?
                .ok_or(Error::Denied(
                    "retry operation unavailable or not permitted",
                ))?;
                let latest =
                    crate::durability::require_retry_admission_in(&tx, actor, session, operation)?;
                // ChatStep includes the origin; authorization also checks the latest Agent.
                if latest != origin && latest != receipt.branch_id {
                    check(&latest)?;
                }
            }
            check(&receipt.branch_id)?;
        }
        db(tx.commit())?;
        Ok((receipt, new))
    }
    pub fn settle_web(&self, actor: &PrincipalId, run_id: u64) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let unstarted: Option<(String, String)> = db(tx
            .query_row(
                "SELECT session_id,request_id FROM web_requests WHERE actor=?1 AND seq=?2
             AND state='accepted' AND native_run_id IS NULL",
                params![actor.as_str(), run_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional())?;
        if let Some((session, request)) = unstarted {
            let linked = crate::actor_admission::retire_unstarted_web_in(
                &tx, run_id, actor, &session, &request, false,
            )?;
            db(tx.execute(
                "UPDATE web_requests SET state=?2 WHERE seq=?1",
                params![run_id, if linked { "interrupted" } else { "settled" }],
            ))?;
        }
        db(tx.commit())
    }
    pub fn lookup_web(
        &self,
        actor: &PrincipalId,
        request: &str,
        fingerprint: &str,
    ) -> Result<Option<WebReceipt>> {
        self.authorized_web_receipt(actor, request, Some(fingerprint))
    }

    /// Recover only a receipt on the exact Agent with current View. Unlike
    /// result observation this never decodes the linked Turn.
    pub fn lookup_web_for_agent(
        &self,
        actor: &PrincipalId,
        request: &str,
        fingerprint: &str,
        reference: &str,
    ) -> Result<Option<WebReceipt>> {
        self.read_agent_snapshot(|tx| {
            let receipt = Self::authorized_web_receipt_in(tx, actor, request, Some(fingerprint))?;
            if let Some(receipt) = &receipt {
                let (session, branch, _) = crate::agent_owner::view_for_ref(tx, actor, reference)?;
                if (session.as_str(), branch.as_str())
                    != (receipt.session_id.as_str(), receipt.branch_id.as_str())
                {
                    return Err(Error::Conflict("original prompt target changed"));
                }
            }
            Ok(receipt)
        })
    }

    /// Observe the caller's original receipt without submitting or disclosing prompt content.
    pub fn web_receipt(&self, actor: &PrincipalId, request: &str) -> Result<Option<WebReceipt>> {
        self.authorized_web_receipt(actor, request, None)
    }

    /// Original upload under the same actor and current private audience as its receipt.
    /// Reading settled content has no dependency on a live Agent or provider.
    pub fn web_attachment(
        &self,
        actor: &PrincipalId,
        request_id: &str,
        part_index: usize,
    ) -> Result<(WebPartDescriptor, Vec<u8>)> {
        use sha2::{Digest, Sha256};
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let (_, receipt) = web_receipt_row(&tx, actor, request_id)?
            .ok_or(Error::Denied("original attachment unavailable"))?;
        // Descriptor presence proves a web Actor Input and checks its private disclosure
        // in web_receipt_row. Text and missing positions expose no content here.
        let descriptor = receipt
            .parts
            .into_iter()
            .nth(part_index)
            .ok_or(Error::Denied("original attachment unavailable"))?;
        let WebPartDescriptor::Media { bytes, sha256, .. } = &descriptor else {
            return Err(Error::Denied("original attachment unavailable"));
        };
        let content: Vec<u8> = db(tx.query_row(
            "SELECT content FROM web_input_parts WHERE receipt=?1 AND position=?2 AND length(content)=?3",
            params![receipt.run_id, part_index, bytes],
            |row| row.get(0),
        ).optional())?.ok_or(Error::Storage("missing or incomplete original attachment"))?;
        db(tx.commit())?;
        drop(c);
        if format!("{:x}", Sha256::digest(&content)) != *sha256 {
            return Err(Error::Storage("original attachment digest differs"));
        }
        Ok((descriptor, content))
    }

    /// Original, completed native tool call on an owned web Actor Turn.
    /// The executed source comes from the durable start, independently of tool output.
    pub fn web_host_tool_call(
        &self,
        actor: &PrincipalId,
        request: &str,
        call_id: &str,
    ) -> Result<Option<(WebReceipt, ToolRecord)>> {
        Ok(self
            .read_web_host_tool(actor, request, call_id, false)?
            .and_then(|(receipt, record, _)| {
                (record.status != ToolStatus::Running).then_some((receipt, record))
            }))
    }

    /// Authenticate the original Actor Input before disclosing a pending native action.
    pub fn private_web_actor_receipt(
        &self,
        actor: &PrincipalId,
        request: &str,
    ) -> Result<WebReceipt> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        Self::owned_web_actor_receipt_in(&tx, actor, request, true)?
            .ok_or(Error::Denied("original private Actor Input unavailable"))
    }

    /// The admitted start is observable while the native tool is still running.
    /// For an interrupted call, the final Turn records the cause after settlement.
    pub fn web_host_tool_progress(
        &self,
        actor: &PrincipalId,
        request: &str,
        call_id: &str,
    ) -> Result<Option<(WebReceipt, ToolRecord, Option<String>)>> {
        self.read_web_host_tool(actor, request, call_id, true)
    }

    fn read_web_host_tool(
        &self,
        actor: &PrincipalId,
        request: &str,
        call_id: &str,
        private: bool,
    ) -> Result<Option<(WebReceipt, ToolRecord, Option<String>)>> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let Some(receipt) = Self::owned_web_actor_receipt_in(&tx, actor, request, private)? else {
            return Ok(None);
        };
        let run = receipt
            .native_run_id
            .as_deref()
            .ok_or(Error::Storage("original Run missing"))?;
        // The Run bounds the scan to at most 512 journal entries. Only decode the selected call.
        let mut query = db(tx.prepare(
            "SELECT payload FROM run_events WHERE run_id=?1
               AND kind IN ('tool_started','tool_finished')
               AND COALESCE(json_extract(payload,'$.record.call.id'),
                            json_extract(payload,'$.record.authored_call_v1.call.id'))=?2
             ORDER BY seq LIMIT 3",
        ))?;
        let mut rows = db(query.query(params![run, call_id]))?;
        let Some(start) = db(rows.next())? else {
            return Ok(None);
        };
        let JournalEntry::ToolStarted {
            record: start,
            source: Some(source),
        } = decode(&db(start.get::<_, String>(0))?)?
        else {
            return Ok(None);
        };
        if !source.is_trusted_host() || source.claim_route.is_some() || start.authored.is_some() {
            return Ok(None);
        }
        let Some(end) = db(rows.next())? else {
            return Ok(Some((receipt, start, None)));
        };
        let JournalEntry::ToolFinished { record } = decode(&db(end.get::<_, String>(0))?)? else {
            return Ok(None);
        };
        if record.call != start.call
            || record.effect != start.effect
            || record.execution_site != start.execution_site
            || record.authored.is_some()
            || db(rows.next())?.is_some()
        {
            return Ok(None);
        }
        let turn_error = if record.status == ToolStatus::Interrupted {
            db(tx
                .query_row(
                    "SELECT json_extract(n.payload,'$.error') FROM runs r
                 JOIN nodes n ON n.id=r.final_node AND n.session_id=r.session_id
                 WHERE r.id=?1 AND r.session_id=?2 AND r.branch_id=?3 AND n.kind='turn'
                   AND json_extract(n.payload,'$.id')=?4",
                    params![run, receipt.session_id, receipt.branch_id, receipt.turn_id],
                    |row| row.get::<_, Option<String>>(0),
                )
                .optional())?
            .flatten()
        } else {
            None
        };
        Ok(Some((receipt, record, turn_error)))
    }

    fn owned_web_actor_receipt_in(
        connection: &rusqlite::Connection,
        actor: &PrincipalId,
        request: &str,
        private: bool,
    ) -> Result<Option<WebReceipt>> {
        let Some((_, receipt)) = web_receipt_row(connection, actor, request)? else {
            return Ok(None);
        };
        if private {
            crate::actor_admission::authorize_input_options(
                connection,
                &receipt.session_id,
                actor,
            )?;
        } else {
            context::authorize_tree(connection, &receipt.session_id, actor)?;
        }
        if session_imported_in(connection, &receipt.session_id)?
            || !principal_is_session_owner(connection, &receipt.session_id, actor)?
        {
            return Err(Error::Denied("an owned native Session is required"));
        }
        Ok((receipt.input_id.is_some()
            && receipt.turn_id.is_some()
            && receipt.native_run_id.is_some())
        .then_some(receipt))
    }

    fn authorized_web_receipt(
        &self,
        actor: &PrincipalId,
        request: &str,
        fingerprint: Option<&str>,
    ) -> Result<Option<WebReceipt>> {
        let c = self.connection()?;
        Self::authorized_web_receipt_in(&c, actor, request, fingerprint)
    }

    pub(crate) fn authorized_web_receipt_in(
        c: &Connection,
        actor: &PrincipalId,
        request: &str,
        fingerprint: Option<&str>,
    ) -> Result<Option<WebReceipt>> {
        let Some((digest, receipt)) = web_receipt_row(c, actor, request)? else {
            return Ok(None);
        };
        context::authorize_tree(c, &receipt.session_id, actor)?;
        if fingerprint.is_some_and(|expected| digest != expected) {
            return Err(Error::Conflict("request ID collision"));
        }
        Ok(Some(receipt))
    }
    /// Read the exact settled result linked to an authenticated transport receipt.
    /// Current session access is rechecked. This never activates a branch, loads
    /// a provider, or reconstructs a result from a similarly worded later prompt.
    pub fn web_result(
        &self,
        actor: &PrincipalId,
        request: &str,
        fingerprint: &str,
    ) -> Result<Option<(WebReceipt, Option<Turn>)>> {
        self.read_web_result(actor, request, fingerprint, |_, _| Ok(()))
            .map(|result| result.map(|((), receipt, turn)| (receipt, turn)))
    }

    /// Recover a durable prompt's canonical locator without changing its
    /// fingerprint or substituting the active Agent. Check View on the exact
    /// original branch in the same snapshot that selects its linked result.
    pub fn web_saved_prompt_result(
        &self,
        actor: &PrincipalId,
        request: &str,
        fingerprint: &str,
        original: (&str, &str),
    ) -> Result<Option<(String, WebReceipt, Option<Turn>)>> {
        self.read_web_result(actor, request, fingerprint, |tx, receipt| {
            if original != (receipt.session_id.as_str(), receipt.branch_id.as_str()) {
                return Err(Error::Conflict("original prompt target changed"));
            }
            web_prompt_agent_view(tx, actor, original)?;
            let agent = crate::agent_owner::AgentKey::new(original.0, original.1);
            crate::agent_owner::canonical_ref(tx, agent)
        })
    }

    /// Revalidate disclosed context and exact branch View for an already
    /// resolved prompt observer. Does not select a receipt or decode a Turn.
    pub fn require_saved_prompt_view(
        &self,
        actor: &PrincipalId,
        original: (&str, &str),
    ) -> Result<()> {
        self.read_agent_snapshot(|tx| {
            context::authorize_tree(tx, original.0, actor)?;
            web_prompt_agent_view(tx, actor, original)
        })
    }

    fn read_web_result<T>(
        &self,
        actor: &PrincipalId,
        request: &str,
        fingerprint: &str,
        project: impl FnOnce(&Connection, &WebReceipt) -> Result<T>,
    ) -> Result<Option<(T, WebReceipt, Option<Turn>)>> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let Some((digest, receipt)) = web_receipt_row(&tx, actor, request)? else {
            return Ok(None);
        };
        context::authorize_tree(&tx, &receipt.session_id, actor)?;
        if digest != fingerprint {
            return Err(Error::Conflict("request ID collision"));
        }
        let projection = project(&tx, &receipt)?;
        let text = web_final_turn_json(&tx, &receipt)?;
        drop(tx);
        drop(connection);
        let turn = text
            .as_deref()
            .map(|json| decode_web_turn(json, &receipt))
            .transpose()?;
        Ok(Some((projection, receipt, turn)))
    }

    /// Read receipt, pinned answer contract, and its exact final Turn from one snapshot.
    #[cfg(feature = "structured-output")]
    pub fn web_receipt_with_result(
        &self,
        actor: &PrincipalId,
        request: &str,
    ) -> Result<Option<(WebReceipt, Option<crate::WebStructuredResult>)>> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let Some((_, receipt)) = web_receipt_row(&tx, actor, request)? else {
            return Ok(None);
        };
        context::authorize_tree(&tx, &receipt.session_id, actor)?;
        let Some(pin) = receipt.output_schema_sha256.as_deref() else {
            return Ok(Some((receipt, None)));
        };
        let Some(text) = web_final_turn_json(&tx, &receipt)? else {
            return Ok(Some((receipt, None)));
        };
        let json =
            crate::input_media::read_schema_json(&tx, actor, &receipt.session_id, receipt.run_id)?;
        drop(tx);
        drop(connection);
        let turn = decode_web_turn(&text, &receipt)?;
        let schema = crate::input_media::compile_pinned_schema(&json, pin)?;
        let result = crate::WebStructuredResult {
            structured_answer: schema.answer(&turn),
            usage: aw_agent_core::conversation::usage_for(std::slice::from_ref(&turn), actor),
        };
        Ok(Some((receipt, Some(result))))
    }
}

fn web_final_turn_json(c: &Connection, receipt: &WebReceipt) -> Result<Option<String>> {
    let Some(run) = &receipt.native_run_id else {
        return Ok(None);
    };
    db(c.query_row(
        "SELECT n.payload FROM runs r JOIN nodes n ON n.id=r.final_node AND n.session_id=r.session_id
         WHERE r.id=?1 AND r.session_id=?2 AND r.branch_id=?3 AND n.kind='turn'",
        params![run, &receipt.session_id, &receipt.branch_id], |r| r.get(0),
    ).optional())
}

fn decode_web_turn(json: &str, receipt: &WebReceipt) -> Result<Turn> {
    let turn: Turn = decode(json)?;
    if Some(turn.id) != receipt.turn_id {
        return Err(Error::Storage(
            "final Turn differs from its original receipt",
        ));
    }
    super::types::validate_turn(&turn)?;
    Ok(turn)
}

#[cfg(test)]
mod phase40_retry_destination_tests {
    use super::*;
    use aw_agent_core::{AccountOwner, BillingOwner, CredentialCustody};

    fn identity(
        account: &str,
        model: &str,
        grant_revision: u64,
    ) -> aw_agent_core::InvocationIdentity {
        let actor = PrincipalId::new("unix:1000").unwrap();
        aw_agent_core::InvocationIdentity {
            actor: actor.clone(),
            account_id: account.into(),
            account_owner: AccountOwner::User(actor.clone()),
            payer: BillingOwner::User(actor),
            credential_custody: CredentialCustody::UserDevice("local".into()),
            credential_version: None,
            inference_executor: "local".into(),
            model: model.into(),
            grant_revision,
        }
    }

    #[test]
    fn same_context_retry_allows_fresh_lease_revision_but_never_reroutes() {
        let original = identity("fast", "fast-model", 1);
        let fresh_lease = identity("fast", "fast-model", 99);
        assert!(same_retry_destination(&original, &fresh_lease));
        assert!(!same_retry_destination(
            &original,
            &identity("deep", "fast-model", 99)
        ));
        assert!(!same_retry_destination(
            &original,
            &identity("fast", "deep-model", 99)
        ));
    }

    #[cfg(feature = "pipelines")]
    #[tokio::test]
    async fn retry_rejects_new_pipeline_lineage_with_matching_prompt_and_harness() -> Result<()> {
        use crate::harness_binding::tests::{create, turn_start};
        use aw_pipeline::{PipelineDefinition, PipelineStep};

        let store = SessionStore::in_memory()?;
        let actor = PrincipalId::new("internal:fixture:pipeline-retry")?;
        let (session, branch, _) = create(&store, &actor, Path::new("/fixture"));
        let start = turn_start(&actor);
        let pipeline = store.pipeline_define(
            &actor,
            PipelineDefinition {
                name: "retry".into(),
                description: String::new(),
                limits: Default::default(),
                steps: vec![PipelineStep::Agent {
                    id: "work".into(),
                    role: "main".into(),
                }],
            },
        )?;
        let bind_step = |handle: &SessionHandle, request: &str| {
            let branch = handle.branch()?.id;
            let run = store.pipeline_admit_manual(
                &actor,
                &pipeline.pipeline_id,
                None,
                None,
                request,
                &start.prompt,
                Some(&session.id),
                Some(&branch),
            )?;
            let directive = store.pipeline_next(&actor, &run.id)?;
            let PipelineDirective::Agent { attempt, input, .. } = directive else {
                panic!("expected Agent step")
            };
            store.pipeline_note_agent_target(
                &actor,
                &run.id,
                &attempt.id,
                &session.id,
                &branch,
                &input,
            )?;
            handle.bind_pipeline_attempt_scoped(&run.id, &attempt.id)
        };

        let (_, original) = store.activate(&actor, &session.id, &branch.id)?;
        let _first = bind_step(&original, "first")?;
        original.begin(start.clone()).await?;
        store.recover()?;
        let op = store
            .interactive_retry_for_turn(&actor, &session.id, start.turn_id)?
            .expect("retry offer");
        store.authorize_retry(&actor, &op.id)?;
        let fork = store.fork(&actor, &session.id, "retry", &op.origin_head)?;
        let (view, handle) = store.activate(&actor, &session.id, &fork.id)?;
        let _other = bind_step(&handle, "other")?;
        let retry = TurnStart {
            turn_id: view.session.next_turn,
            ..start
        };
        let validate = || handle.validate_harness(&retry.identity, &retry.prompt, None);
        validate().await?;
        let _mixed = handle.bind_retry_operation_scoped(&op.id)?;
        assert!(matches!(validate().await, Err(Error::Conflict(_))));
        assert!(matches!(
            handle.begin(retry.clone()).await,
            Err(Error::Conflict(_))
        ));
        assert_eq!(store.durable_operation(&actor, &op.id)?.attempts, 1);

        // Failed admission took both hints, not the durable retry authorization.
        let _retry = handle.bind_retry_operation_scoped(&op.id)?;
        validate().await?;
        handle.begin(retry).await?;
        assert_eq!(store.durable_operation(&actor, &op.id)?.attempts, 2);
        Ok(())
    }

    #[tokio::test]
    async fn scoped_retry_binding_survives_claim_and_cleans_failed_preflight() {
        let identity = identity("fast", "fast-model", 1);
        let store = SessionStore::in_memory().unwrap();
        let (session, branch) = store
            .create(
                &identity.actor,
                "scoped retry",
                SessionBinding {
                    working_directory: "/fixture".into(),
                    tool_root: "/fixture".into(),
                    system_prompt: String::new(),
                    profile_hint: "fast".into(),
                    model_hint: "fast-model".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let handle = SessionHandle::new(store, identity.actor.clone(), session.id, branch, None);
        let stale = handle.bind_retry_operation_scoped("op_same").unwrap();
        let admitted = handle.take_turn_bindings().unwrap();
        let current = handle.bind_retry_operation_scoped("op_same").unwrap();
        drop(stale);
        assert!(handle.bind_retry_operation_scoped("op_other").is_err());
        assert_eq!(
            admitted.retry_binding.as_ref().unwrap().operation,
            "op_same"
        );
        drop(current);

        let rejected: Result<()> = async {
            let _binding = handle.bind_retry_operation_scoped("op_missing")?;
            handle
                .validate_harness(&identity, "next prompt", None)
                .await
        }
        .await;
        assert!(rejected.is_err());
        handle
            .validate_harness(&identity, "next prompt", None)
            .await
            .unwrap();
    }
}
