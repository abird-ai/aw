//! Owner-private, bounded, read-only review of a quarantined Store
//! and its verified complete composite archive.
//! No operator/MCP/Web/Agent callable activation; no stored consent, new
//! authority, model/provider/Tool invocation, Queue claim or implicit replay.
#![cfg(target_os = "linux")]
#![allow(dead_code)] // request writers are private; only owner inspection is public

use crate::{actor_admission, actor_control, actor_queue, db, QueueState};
use aw_agent_core::{
    journal::same_tool_intent, Error, JournalEntry, Result, ToolRecord, ToolSourceEvidence,
    ToolStatus,
};
use rusqlite::{Connection, OpenFlags};
use std::{collections::BTreeMap, path::Path};

const MAX_REVIEW_SESSIONS: usize = 8_192;
const MAX_REVIEW_EVENTS: usize = 32_768;
const REVIEW_KIND: &str = "store.cold_quarantine_review_requested";
// A COMMIT error or any failed acknowledgment afterward may conceal a durable
// immutable request. Preserve uncertainty; inspect, never automatically retry.
const REVIEW_AUDIT_OUTCOME_UNKNOWN: &str =
    "cold quarantine review audit outcome unknown after commit; inspect original immutable receipt; never automatically retry or execute";

// Missing or contradictory original output leaves the effect unresolved.
// The Agent derives Succeeded/Failed from is_error; retain legacy facts that
// disagree for inspection. Interrupted stays uncertain with any output.
// Share this rule across T's counts and W7's exact immutable identities.
pub(crate) fn original_tool_receipt_needs_inspection(record: &ToolRecord) -> bool {
    match record.status {
        ToolStatus::Interrupted => true,
        ToolStatus::Succeeded => record.output.as_ref().is_none_or(|output| output.is_error),
        ToolStatus::Failed => record.output.as_ref().is_none_or(|output| !output.is_error),
        ToolStatus::Running | ToolStatus::Denied => false,
    }
}

// Keep the factual start/finish multiplicities and historical mismatch
// precedence. A matched 1/1 receipt may still leave the effect unresolved.
pub(crate) fn original_tool_obligations(
    started: usize,
    finished: usize,
    unresolved_receipt: bool,
) -> (usize, usize) {
    if started > finished {
        (started - finished, 0)
    } else if finished > started || started > 1 || finished > 1 {
        (0, finished.abs_diff(started).max(1))
    } else if unresolved_receipt {
        (1, 0)
    } else {
        (0, 0)
    }
}

/// Only bounded non-secret counts. This does not reveal account IDs, original
/// external tool command arguments, plaintext ToolOutput, queued Input bodies,
/// billing identities, ciphertext or provider credentials to any caller.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub struct ColdQuarantineInspection {
    pub generation: u64,
    pub sessions: usize,
    pub unfinished_runs: usize,
    pub uncertain_provider_receipts: usize,
    pub possibly_paid_attempts: usize,
    pub unresolved_effect_hazards: usize,
    pub hazardous_execution_leases: usize,
    pub incomplete_tool_intents: usize,
    pub mismatched_tool_receipts: usize,
    pub queued_pending: usize,
    pub queued_claimed: usize,
    pub queued_accepted: usize,
    pub actor_input_needs_inspection: usize,
    pub actor_control_needs_inspection: usize,
    pub open_recovery_hints: usize,
    pub retry_schedules_requiring_owner: usize,
    /// Data-only classification. This NEVER means permission to activate.
    pub outstanding_review: bool,
    /// Always false. Zero observed obligations do not authorize activation.
    pub activation_authorized: bool,
}

fn counted(c: &Connection, sql: &str) -> Result<usize> {
    let value: i64 = db(c.query_row(sql, [], |row| row.get(0)))?;
    let count = usize::try_from(value)
        .map_err(|_| Error::Limit("quarantine inspection returned invalid negative count"))?;
    if count > MAX_REVIEW_EVENTS {
        return Err(Error::Limit(
            "cold quarantine inspection exceeds 32768 evidence rows",
        ));
    }
    Ok(count)
}

/// Original P/Q/R/S verification and file anchors wrap ONE pinned SQLite
/// snapshot of the original v33 evidence, shared with W7/W8 and checked again
/// before returning. Does not call `SessionStore::open`, `Agent`, `TurnMachine`,
/// `actor_queue_claim_next` or any original external provider/Tool executor.
pub(crate) fn inspect_quarantined_cold_restore(
    complete_archive: &Path,
    restored_state: &Path,
) -> Result<ColdQuarantineInspection> {
    inspect_quarantined_cold_restore_impl(complete_archive, restored_state, || Ok(()))
}

#[cfg(test)]
pub(crate) fn inspect_quarantined_cold_restore_with_hook<F: FnOnce() -> Result<()>>(
    complete_archive: &Path,
    restored_state: &Path,
    after_inspection: F,
) -> Result<ColdQuarantineInspection> {
    inspect_quarantined_cold_restore_impl(complete_archive, restored_state, after_inspection)
}

fn inspect_quarantined_cold_restore_impl<F: FnOnce() -> Result<()>>(
    complete_archive: &Path,
    restored_state: &Path,
    after_inspection: F,
) -> Result<ColdQuarantineInspection> {
    crate::cold_effect_reconciliation::with_verified_cold_snapshot(
        complete_archive,
        restored_state,
        |_, _, report, _, _| Ok(report),
        after_inspection,
    )
}

// Only unresolved identities survive a Run. In particular, a large archive
// cannot make us retain every Tool's arguments until the end of inspection.
#[derive(Default)]
pub(crate) struct OriginalTools {
    pub(crate) incomplete: usize,
    pub(crate) mismatched: usize,
    pub(crate) effects: Vec<crate::cold_effect_reconciliation::OriginalToolEffectIdentity>,
}

struct Call {
    starts: usize,
    finishes: usize,
    source: Option<ToolSourceEvidence>,
    record: ToolRecord,
    unresolved: bool,
    interrupted_child: bool,
}

impl OriginalTools {
    fn finish_run(&mut self, run_id: &str, calls: BTreeMap<String, Call>) {
        use crate::cold_effect_reconciliation::{EvidenceClass, OriginalToolEffectIdentity};
        for (call_id, call) in calls {
            let (missing, mismatch) =
                original_tool_obligations(call.starts, call.finishes, call.unresolved);
            let kind = if missing != 0 {
                EvidenceClass::ToolIntent
            } else if mismatch != 0 {
                EvidenceClass::ToolReceiptMismatch
            } else {
                continue;
            };
            self.incomplete += missing;
            self.mismatched += mismatch;
            self.effects.push(OriginalToolEffectIdentity {
                kind,
                run_id: run_id.to_owned(),
                call_id,
                starts: call.starts,
                finishes: call.finishes,
                original_source: call.source,
                original_site: call.record.execution_site,
            });
        }
    }
}

#[derive(Default)]
struct RunTools {
    calls: BTreeMap<String, Call>,
    child: Option<String>,
}

impl RunTools {
    fn observe(&mut self, event: JournalEntry) -> Result<()> {
        let (mut record, started, source) = match event {
            JournalEntry::ToolStarted { record, source } => {
                aw_agent_core::journal::validate_running(&record, source.as_ref())?;
                (record, true, source)
            }
            JournalEntry::ToolFinished { record } => {
                if matches!(record.status, ToolStatus::Running | ToolStatus::Denied) {
                    return Err(Error::Denied(
                        "cold ToolFinished does not terminally settle its effect",
                    ));
                }
                record.call.validate_envelope()?;
                if let Some(output) = &record.output {
                    output.validate()?;
                }
                (record, false, None)
            }
            _ => return Err(Error::Denied("original Tool receipt kind/payload mismatch")),
        };
        if record.execution_site.is_empty() {
            return Err(Error::Denied("cold Tool journal lacks original site"));
        }
        // An unclosed child at EOF is still an inspection obligation.
        if self
            .child
            .take()
            .is_some_and(|id| started || record.call.id != id)
        {
            return Err(Error::Denied("cold authored Read receipt out of order"));
        }
        if let Some(origin) = &record.authored {
            let parent = self
                .calls
                .get_mut(&origin.parent_call_id)
                .filter(|p| {
                    p.starts == 1
                        && p.finishes == 0
                        && p.record.authored.is_none()
                        && p.record.execution_site == record.execution_site
                        && p.source.as_ref().is_some_and(|s| s.claim_route.is_none())
                })
                .ok_or(Error::Denied(
                    "cold authored Read lacks its open original parent",
                ))?;
            if record.status == ToolStatus::Interrupted {
                parent.interrupted_child = true;
            }
            if started {
                if parent.interrupted_child
                    || self
                        .calls
                        .values()
                        .filter(|p| p.starts > p.finishes)
                        .count()
                        != 1
                {
                    return Err(Error::Denied(
                        "cold authored Read requires one uninterrupted parent",
                    ));
                }
                self.child = Some(record.call.id.clone());
            }
        }
        let unresolved = original_tool_receipt_needs_inspection(&record);
        record.output = None;
        use std::collections::btree_map::Entry;
        let count = self.calls.len();
        match self.calls.entry(record.call.id.clone()) {
            Entry::Vacant(slot) => {
                if count >= aw_agent_kernel::turn::MAX_CALLS as usize {
                    return Err(Error::Limit("cold Run exceeds Tool call capacity"));
                }
                // An orphan receipt remains a mismatch, never an invented start.
                slot.insert(Call {
                    starts: usize::from(started),
                    finishes: usize::from(!started),
                    source,
                    record,
                    unresolved,
                    interrupted_child: false,
                });
            }
            Entry::Occupied(mut slot) => {
                let fact = slot.get_mut();
                if !same_tool_intent(&fact.record, &record) {
                    return Err(Error::Denied(
                        "cold Tool journal changed original effect identity",
                    ));
                }
                if started {
                    if fact.finishes != 0 || fact.source != source {
                        return Err(Error::Denied(
                            "cold Tool intent reordered or changed source",
                        ));
                    }
                    fact.starts += 1;
                } else {
                    fact.finishes += 1;
                    fact.unresolved |= unresolved;
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn original_tools(c: &Connection) -> Result<OriginalTools> {
    // events_by_run yields the original prefix per Run and stable (Run, call)
    // review order. A false kind index must not hide a start or a receipt.
    let mut query = db(c.prepare(
        "SELECT payload,seq,kind,run_id FROM run_events
         WHERE kind IN ('tool_started','tool_finished')
            OR json_extract(payload,'$.type') IN ('tool_started','tool_finished')
         ORDER BY run_id,seq LIMIT ?1",
    ))?;
    // seq is global. Only for an authored start, check the immediate
    // successor via events_by_run, including entries outside the Tool scan.
    let mut successor = db(
        c.prepare("SELECT kind FROM run_events WHERE run_id=?1 AND seq>?2 ORDER BY seq LIMIT 1")
    )?;
    let mut rows = db(query.query([MAX_REVIEW_EVENTS + 1]))?;
    let mut tools = OriginalTools::default();
    let mut current = String::new();
    let mut run = RunTools::default();
    let mut seen = 0;
    while let Some(row) = db(rows.next())? {
        seen += 1;
        if seen > MAX_REVIEW_EVENTS {
            return Err(Error::Limit(
                "original Tool evidence exceeds bounded quarantine review",
            ));
        }
        let id = db(row.get_ref(3))?
            .as_str()
            .map_err(|_| Error::Denied("invalid cold Tool Run"))?;
        if id.is_empty() {
            return Err(Error::Denied("cold Tool journal lacks original Run"));
        }
        if current != id {
            tools.finish_run(&current, std::mem::take(&mut run).calls);
            id.clone_into(&mut current);
        }
        let (seq, entry) = crate::journal::sequenced_journal_row(row)?;
        run.observe(entry)?;
        if run.child.is_some() {
            let mut next = db(successor.query((id, seq)))?;
            if let Some(row) = db(next.next())? {
                if !matches!(db(row.get_ref(0))?.as_str(), Ok("tool_finished")) {
                    return Err(Error::Denied("cold authored Read receipt out of order"));
                }
            }
        }
    }
    tools.finish_run(&current, run.calls);
    Ok(tools)
}

/// W6: the very same original T risk rules, reusable inside ONE pinned
/// original SQLite read transaction with its per-effect identity inventory.
/// Caller must independently verify original P/Q/R/S and BOTH quarantines.
pub(crate) fn inspect_original_cold_risks_on_connection(
    c: &Connection,
    generation: u64,
    tools: &OriginalTools,
) -> Result<ColdQuarantineInspection> {
    let mut result = ColdQuarantineInspection {
        generation,
        sessions: 0,
        unfinished_runs: counted(c, "SELECT count(*) FROM runs WHERE status='running'")?,
        uncertain_provider_receipts: counted(
            c,
            "SELECT count(*) FROM invocation_receipts WHERE state IN ('started','unknown')",
        )?,
        possibly_paid_attempts: counted(
            c,
            "SELECT count(*) FROM llm_attempts WHERE dispatch_state IN ('unknown','provider_started')",
        )?,
        unresolved_effect_hazards: counted(
            c,
            "SELECT count(*) FROM hazards WHERE state IN ('running','needs_inspection')",
        )?,
        hazardous_execution_leases: counted(
            c,
            "SELECT count(*) FROM local_coordination_leases
             WHERE scope_kind='execution' AND state='hazard'",
        )?,
        incomplete_tool_intents: tools.incomplete,
        mismatched_tool_receipts: tools.mismatched,
        queued_pending: 0,
        queued_claimed: 0,
        queued_accepted: 0,
        actor_input_needs_inspection: 0,
        actor_control_needs_inspection: 0,
        open_recovery_hints: counted(
            c, "SELECT count(*) FROM recovery_hints WHERE state='open'",
        )?,
        retry_schedules_requiring_owner: counted(
            c,
            "SELECT count(*) FROM retry_schedules
             WHERE state IN ('waiting_user','scheduled','claimed','blocked')",
        )?,
        outstanding_review: true,
        activation_authorized: false,
    };

    let sessions = {
        let mut query = db(c.prepare("SELECT id FROM sessions ORDER BY id LIMIT 8193"))?;
        let rows = db(query.query_map([], |row| row.get::<_, String>(0)))?;
        db(rows.collect::<rusqlite::Result<Vec<_>>>())?
    };
    if sessions.len() > MAX_REVIEW_SESSIONS {
        return Err(Error::Limit(
            "cold restore has too many Sessions for bounded review",
        ));
    }
    result.sessions = sessions.len();
    let mut inspected_events = 0usize;
    for session in sessions {
        let mut queue = BTreeMap::new();
        for fact in actor_queue::events(c, &session)? {
            queue.insert(fact.request.request_id.clone(), fact);
            inspected_events += 1;
        }
        for fact in queue.into_values() {
            match fact.state {
                QueueState::Pending => result.queued_pending += 1,
                QueueState::Claimed => result.queued_claimed += 1,
                QueueState::Accepted => result.queued_accepted += 1,
                QueueState::Settled | QueueState::Deleted | QueueState::Inspected => {}
            }
        }
        let mut inputs = BTreeMap::new();
        for fact in actor_admission::events(c, &session)? {
            inputs.insert(fact.admission.request_id.clone(), fact);
            inspected_events += 1;
        }
        result.actor_input_needs_inspection += inputs
            .into_values()
            .filter(|fact| fact.state.needs_inspection())
            .count();
        let mut controls = BTreeMap::new();
        for fact in actor_control::events(c, &session)? {
            controls.insert(fact.admission.request_id.clone(), fact);
            inspected_events += 1;
        }
        result.actor_control_needs_inspection += controls
            .into_values()
            .filter(|fact| fact.state.needs_inspection())
            .count();
        if inspected_events > MAX_REVIEW_EVENTS {
            return Err(Error::Limit(
                "cold restore original Actor event history exceeds review budget",
            ));
        }
    }

    let risky = [
        result.unfinished_runs,
        result.uncertain_provider_receipts,
        result.possibly_paid_attempts,
        result.unresolved_effect_hazards,
        result.hazardous_execution_leases,
        result.incomplete_tool_intents,
        result.mismatched_tool_receipts,
        result.queued_pending,
        result.queued_claimed,
        result.queued_accepted,
        result.actor_input_needs_inspection,
        result.actor_control_needs_inspection,
        result.open_recovery_hints,
        result.retry_schedules_requiring_owner,
    ];
    result.outstanding_review = risky.into_iter().any(|count| count != 0);
    // Even an empty snapshot with zero hazards is NOT an activating grant.
    result.activation_authorized = false;
    Ok(result)
}

/// AW-P6-10T: a trusted original owner can record a non-activating review
/// request for a later, separately authenticated human authorization protocol.
/// This is NOT approval, replay consent, a process/actor grant or a runnable
/// restoration operation. No model, MCP, extension, web or RPC surface calls it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColdReviewIntent {
    KeepQuarantined,
    RequestSeparateActivationReview,
}
impl ColdReviewIntent {
    fn label(self) -> &'static str {
        match self {
            Self::KeepQuarantined => "keep_quarantined",
            Self::RequestSeparateActivationReview => "request_separate_activation_review",
        }
    }
}

/// Original T Session-owner predicate shared by W8's narrowly scoped audit.
/// It is an ownership check only; never evidence of independent live-human
/// presence, global clone uniqueness or a fresh Process/WriterEpoch grant.
pub(crate) fn require_original_cold_owner_of_all_sessions(
    c: &Connection,
    operator: &aw_agent_core::PrincipalId,
) -> Result<()> {
    let sessions = {
        let mut stmt = db(c.prepare("SELECT id FROM sessions ORDER BY id LIMIT 8193"))?;
        let identities = db(stmt.query_map([], |row| row.get::<_, String>(0)))?;
        db(identities.collect::<rusqlite::Result<Vec<_>>>())?
    };
    if sessions.is_empty() || sessions.len() > MAX_REVIEW_SESSIONS {
        return Err(Error::Denied(
            "review requires one bounded ORIGINAL Session owner identity",
        ));
    }
    for session in &sessions {
        if !crate::principal_is_session_owner(c, session, operator)? {
            return Err(Error::Denied(
                "quarantine review requires the authentic original owner of EVERY copied Session",
            ));
        }
    }
    Ok(())
}

pub(crate) fn record_quarantine_review_request(
    complete_archive: &Path,
    restored_state: &Path,
    operator: &aw_agent_core::PrincipalId,
    request_id: &str,
    decision: ColdReviewIntent,
) -> Result<ColdQuarantineInspection> {
    record_quarantine_review_request_impl(
        complete_archive,
        restored_state,
        operator,
        request_id,
        decision,
        |_| Ok(()),
        |_| Ok(()),
    )
}

#[cfg(test)]
pub(crate) fn record_quarantine_review_request_with_hooks<
    F: FnOnce(&Path) -> Result<()>,
    G: FnOnce(&Path) -> Result<()>,
>(
    complete_archive: &Path,
    restored_state: &Path,
    operator: &aw_agent_core::PrincipalId,
    request_id: &str,
    decision: ColdReviewIntent,
    before_transaction: F,
    after_commit: G,
) -> Result<ColdQuarantineInspection> {
    record_quarantine_review_request_impl(
        complete_archive,
        restored_state,
        operator,
        request_id,
        decision,
        before_transaction,
        after_commit,
    )
}

fn record_quarantine_review_request_impl<
    F: FnOnce(&Path) -> Result<()>,
    G: FnOnce(&Path) -> Result<()>,
>(
    complete_archive: &Path,
    restored_state: &Path,
    operator: &aw_agent_core::PrincipalId,
    request_id: &str,
    decision: ColdReviewIntent,
    before_transaction: F,
    after_commit: G,
) -> Result<ColdQuarantineInspection> {
    if request_id.is_empty()
        || request_id.len() > 128
        || !request_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
    {
        return Err(Error::Denied(
            "quarantine review needs one exact bounded request identity",
        ));
    }
    let (store_id, inspection) = crate::cold_effect_reconciliation::with_verified_cold_snapshot(
        complete_archive,
        restored_state,
        |_, _, report, store_id, _| Ok((store_id.to_owned(), report)),
        || Ok(()),
    )?;
    before_transaction(restored_state)?;
    let anchors =
        crate::cold_effect_reconciliation::ColdFilesystemAnchors::capture(restored_state)?;
    let database = restored_state.join("sessions.sqlite3");
    let file = aw_platform::open_private_existing(&database, false)?;
    drop(file);
    // This separate ACTUAL original SQLite write is only one immutable owner
    // review REQUEST receipt. It does not open SessionStore/register a process,
    // change a writer/Queue/provider receipt, or remove the quarantine marker.
    let mut c = db(Connection::open_with_flags(
        &database,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ))?;
    let tx = db(c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate))?;
    let (_, fresh) = crate::cold_effect_reconciliation::original_facts_on_connection(
        &tx,
        &store_id,
        inspection.generation,
        || Ok(()),
    )?;
    if fresh != inspection {
        return Err(Error::Denied(
            "quarantine review original risk report changed before audit transaction",
        ));
    }
    require_original_cold_owner_of_all_sessions(&tx, operator)?;
    let prior: i64 = db(tx.query_row(
        "SELECT count(*) FROM local_coordination_events
         WHERE kind='store.cold_quarantine_review_requested' AND store_generation=?1",
        [inspection.generation],
        |row| row.get(0),
    ))?;
    if prior >= 64 {
        return Err(Error::Limit(
            "quarantine review receipts exceed original bounded owner inspection budget",
        ));
    }
    let duplicate: bool = db(tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM local_coordination_events
         WHERE kind='store.cold_quarantine_review_requested'
           AND json_extract(payload_json,'$.request_id')=?1)",
        [request_id],
        |row| row.get(0),
    ))?;
    if duplicate {
        return Err(Error::Conflict(
            "original quarantine review request identity already recorded",
        ));
    }
    // Reuse W8's original custody and dual-denial checks under the write lock.
    anchors.verify(restored_state)?;
    let (actual_id, actual_generation) =
        crate::composite_staging::verify_cold_for_inspection(complete_archive, restored_state)?;
    if actual_id != store_id || actual_generation != inspection.generation {
        return Err(Error::Denied(
            "quarantine review original archive or generation changed",
        ));
    }
    anchors.verify(restored_state)?;
    let payload = serde_json::json!({
        "review_version": 1,
        "request_id": request_id,
        "actor": operator.as_str(),
        "intent": decision.label(),
        "store_generation": inspection.generation,
        "activation_authorized": false,
        "outstanding_review": inspection.outstanding_review,
        "unknown_paid_receipts": inspection.uncertain_provider_receipts,
        "unmatched_tool_intents": inspection.incomplete_tool_intents,
        "claimed_queued_inputs": inspection.queued_claimed,
        "pending_queued_inputs": inspection.queued_pending,
    });
    let encoded = serde_json::to_string(&payload)
        .map_err(|_| Error::Storage("cannot encode private review evidence"))?;
    let event_id = crate::id("coord")?;
    let created_at = crate::now();
    db(tx.execute(
        "INSERT INTO local_coordination_events(
             event_id,store_id,store_generation,process_id,kind,scope_kind,scope_key,
             lease_generation,payload_json,created_at)
         VALUES(?1,?2,?3,NULL,'store.cold_quarantine_review_requested',
                'cold_restore',?4,NULL,?5,?6)",
        rusqlite::params![
            event_id,
            store_id,
            inspection.generation,
            request_id,
            encoded,
            created_at,
        ],
    ))?;
    let event_seq = tx.last_insert_rowid();
    db(tx.commit()).map_err(|_| Error::Storage(REVIEW_AUDIT_OUTCOME_UNKNOWN))?;
    let postcommit = (|| -> Result<()> {
        after_commit(restored_state)?;
        drop(c);
        anchors.verify_after_review_commit(restored_state)?;
        let copy = aw_platform::open_private_existing(&database, false)?;
        copy.sync_all()?;
        aw_platform::sync_parent(&database)?;
        crate::cold_effect_reconciliation::with_verified_cold_snapshot(
            complete_archive,
            restored_state,
            |tx, _, after_report, after_id, after_generation| {
                if after_id != store_id
                    || after_generation != inspection.generation
                    || after_report != inspection
                {
                    return Err(Error::Denied(
                        "quarantine review post-commit original risk report changed",
                    ));
                }
                crate::cold_effect_reconciliation::ColdReviewAuditRow {
                    seq: event_seq,
                    event_id: &event_id,
                    store_id: &store_id,
                    generation: inspection.generation,
                    kind: REVIEW_KIND,
                    scope_key: request_id,
                    payload_json: &encoded,
                    created_at,
                }
                .verify(tx)
            },
            || anchors.verify_after_review_commit(restored_state),
        )
    })();
    postcommit.map_err(|_| Error::Storage(REVIEW_AUDIT_OUTCOME_UNKNOWN))?;
    // Explicit review ONLY: keep BOTH independent denial markers unchanged.
    Ok(inspection)
}

#[cfg(test)]
mod recent_correctness_review_tests {
    use super::*;
    use aw_agent_core::{ToolCall, ToolEffect, ToolRecord, ToolSourceEvidence, ToolStatus};

    fn inspect_original_cold_risks_on_connection(
        c: &Connection,
        generation: u64,
    ) -> Result<ColdQuarantineInspection> {
        super::inspect_original_cold_risks_on_connection(c, generation, &original_tools(c)?)
    }

    fn original_risk_fixture() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE runs(id TEXT,status TEXT);
             CREATE TABLE invocation_receipts(run_id TEXT,state TEXT);
             CREATE TABLE llm_attempts(dispatch_state TEXT);
             CREATE TABLE hazards(state TEXT);
             CREATE TABLE local_coordination_leases(scope_kind TEXT,state TEXT);
             CREATE TABLE recovery_hints(state TEXT);
             CREATE TABLE retry_schedules(state TEXT);
             CREATE TABLE sessions(id TEXT);
             CREATE TABLE audit(session_id TEXT,action TEXT,data_json TEXT,seq INTEGER);
             CREATE TABLE run_events(run_id TEXT,kind TEXT,payload TEXT,seq INTEGER);",
        )
        .unwrap();
        c
    }

    fn sample_running_record() -> ToolRecord {
        ToolRecord {
            authored: None,
            call: ToolCall {
                id: "effectful-original-call".into(),
                name: "bash".into(),
                arguments: serde_json::json!({"command":"synthetic"}),
            },
            effect: ToolEffect::Process,
            execution_site: "site-original".into(),
            status: ToolStatus::Running,
            output: None,
        }
    }

    fn write_facts(c: &Connection, started: JournalEntry, finished: JournalEntry, reverse: bool) {
        let records = if reverse {
            [("tool_finished", finished), ("tool_started", started)]
        } else {
            [("tool_started", started), ("tool_finished", finished)]
        };
        for (seq, (kind, entry)) in records.into_iter().enumerate() {
            c.execute(
                "INSERT INTO run_events VALUES(?1,?2,?3,?4)",
                rusqlite::params![
                    "run-original",
                    kind,
                    serde_json::to_string(&entry).unwrap(),
                    seq as i64
                ],
            )
            .unwrap();
        }
    }

    #[test]
    fn review_accepts_exact_original_tool_pair_without_inventing_hazards() {
        let c = original_risk_fixture();
        let started = sample_running_record();
        let mut finished = started.clone();
        finished.status = ToolStatus::Succeeded;
        finished.output = Some(aw_agent_core::ToolOutput::text("synthetic result"));
        write_facts(
            &c,
            JournalEntry::ToolStarted {
                record: started,
                source: Some(ToolSourceEvidence::trusted_host()),
            },
            JournalEntry::ToolFinished { record: finished },
            false,
        );
        let report = inspect_original_cold_risks_on_connection(&c, 2).unwrap();
        assert_eq!(report.incomplete_tool_intents, 0);
        assert_eq!(report.mismatched_tool_receipts, 0);
        assert!(!report.outstanding_review);
        assert!(!report.activation_authorized);
    }

    #[test]
    fn aw_p6_w8g_missing_terminal_output_preserves_tool_intent() {
        for status in [ToolStatus::Succeeded, ToolStatus::Failed] {
            let c = original_risk_fixture();
            let started = sample_running_record();
            let mut finished = started.clone();
            finished.status = status.clone();
            write_facts(
                &c,
                JournalEntry::ToolStarted {
                    record: started,
                    source: Some(ToolSourceEvidence::trusted_host()),
                },
                JournalEntry::ToolFinished { record: finished },
                false,
            );
            let report = inspect_original_cold_risks_on_connection(&c, 2).unwrap();
            assert_eq!(
                report.incomplete_tool_intents, 1,
                "{status:?}: a status without the original output cannot clear the effect"
            );
            assert_eq!(report.mismatched_tool_receipts, 0);
            assert!(report.outstanding_review && !report.activation_authorized);
        }
    }

    #[test]
    fn aw_p6_w8g_empty_present_output_retains_original_receipt_semantics() {
        for (status, output) in [
            (ToolStatus::Succeeded, aw_agent_core::ToolOutput::text("")),
            (ToolStatus::Failed, aw_agent_core::ToolOutput::error("")),
        ] {
            let c = original_risk_fixture();
            let started = sample_running_record();
            let mut finished = started.clone();
            finished.status = status;
            finished.output = Some(output);
            write_facts(
                &c,
                JournalEntry::ToolStarted {
                    record: started,
                    source: Some(ToolSourceEvidence::trusted_host()),
                },
                JournalEntry::ToolFinished { record: finished },
                false,
            );
            let report = inspect_original_cold_risks_on_connection(&c, 2).unwrap();
            assert_eq!(report.incomplete_tool_intents, 0);
            assert_eq!(report.mismatched_tool_receipts, 0);
            assert!(!report.outstanding_review && !report.activation_authorized);
        }
    }

    #[test]
    fn aw_p6_w8h_contradictory_terminal_output_preserves_tool_intent() {
        for (status, output) in [
            (
                ToolStatus::Succeeded,
                aw_agent_core::ToolOutput::error("synthetic failure"),
            ),
            (
                ToolStatus::Failed,
                aw_agent_core::ToolOutput::text("synthetic success"),
            ),
        ] {
            let c = original_risk_fixture();
            let started = sample_running_record();
            let mut finished = started.clone();
            finished.status = status.clone();
            finished.output = Some(output);
            write_facts(
                &c,
                JournalEntry::ToolStarted {
                    record: started,
                    source: Some(ToolSourceEvidence::trusted_host()),
                },
                JournalEntry::ToolFinished { record: finished },
                false,
            );
            let report = inspect_original_cold_risks_on_connection(&c, 2).unwrap();
            assert_eq!(
                report.incomplete_tool_intents, 1,
                "{status:?}: contradictory original result cannot clear the effect"
            );
            assert_eq!(report.mismatched_tool_receipts, 0);
            assert!(report.outstanding_review && !report.activation_authorized);
        }
    }

    #[test]
    fn review_preserves_interrupted_tool_as_unresolved_original_effect() {
        let c = original_risk_fixture();
        let started = sample_running_record();
        let mut interrupted = started.clone();
        interrupted.status = ToolStatus::Interrupted;
        write_facts(
            &c,
            JournalEntry::ToolStarted {
                record: started,
                source: Some(ToolSourceEvidence::trusted_host()),
            },
            JournalEntry::ToolFinished {
                record: interrupted,
            },
            false,
        );
        let report = inspect_original_cold_risks_on_connection(&c, 2).unwrap();
        assert_eq!(report.incomplete_tool_intents, 1);
        assert_eq!(report.mismatched_tool_receipts, 0);
        assert!(report.outstanding_review);
        assert!(!report.activation_authorized);
    }

    #[test]
    fn review_rejects_forged_tool_event_kind_or_original_source() {
        let c = original_risk_fixture();
        let started = sample_running_record();
        let mut finished = started.clone();
        finished.status = ToolStatus::Succeeded;
        c.execute(
            "INSERT INTO run_events VALUES(?1,?2,?3,1)",
            rusqlite::params![
                "run-original",
                "tool_started",
                serde_json::to_string(&JournalEntry::ToolFinished { record: finished }).unwrap(),
            ],
        )
        .unwrap();
        assert!(inspect_original_cold_risks_on_connection(&c, 2).is_err());
        c.execute("DELETE FROM run_events", []).unwrap();
        c.execute(
            "INSERT INTO run_events VALUES(?1,?2,?3,1)",
            rusqlite::params![
                "run-original",
                "tool_started",
                serde_json::to_string(&JournalEntry::ToolStarted {
                    record: started,
                    source: Some(ToolSourceEvidence {
                        kind: "host".into(),
                        id: "trusted-host".into(),
                        epoch: 0,
                        claim_route: None,
                    }),
                })
                .unwrap(),
            ],
        )
        .unwrap();
        assert!(inspect_original_cold_risks_on_connection(&c, 2).is_err());
    }

    #[test]
    fn authored_receipt_requires_the_same_open_parent_in_the_same_run() {
        let c = original_risk_fixture();
        let parent = sample_running_record();
        let source = ToolSourceEvidence::trusted_host();
        let start = |record| JournalEntry::ToolStarted {
            record,
            source: Some(source.clone()),
        };
        let mut child = parent.clone();
        child.call.id = "nested".into();
        child.call.name = "read".into();
        child.effect = ToolEffect::Read;
        child.authored = Some(Box::new(aw_agent_core::tool::AuthoredToolOrigin {
            parent_call_id: parent.call.id.clone(),
            source: source.clone(),
        }));
        let mut done = child.clone();
        done.status = ToolStatus::Succeeded;
        done.output = Some(aw_agent_core::ToolOutput::text("done"));
        write_facts(
            &c,
            start(child),
            JournalEntry::ToolFinished {
                record: done.clone(),
            },
            false,
        );
        assert!(original_tools(&c).is_err());
        c.execute("UPDATE run_events SET seq=seq+2", []).unwrap();
        c.execute(
            "INSERT INTO run_events VALUES('run-original','tool_started',?1,0)",
            [serde_json::to_string(&start(parent.clone())).unwrap()],
        )
        .unwrap();
        // The child settled. Only the original parent still needs inspection.
        assert_eq!(
            inspect_original_cold_risks_on_connection(&c, 2)
                .unwrap()
                .incomplete_tool_intents,
            1
        );
        let mut sibling = parent;
        sibling.call.id = "other".into();
        c.execute(
            "INSERT INTO run_events VALUES('run-other','tool_started',?1,1)",
            [serde_json::to_string(&start(sibling)).unwrap()],
        )
        .unwrap();
        let facts = original_tools(&c).unwrap();
        assert_eq!(facts.incomplete, 2);
        assert_eq!(facts.effects[0].run_id, "run-original");
        assert_eq!(facts.effects[1].run_id, "run-other");
        c.execute(
            "UPDATE run_events SET run_id='run-original' WHERE seq=1",
            [],
        )
        .unwrap();
        assert!(original_tools(&c).is_err(), "two open parents");
        c.execute("UPDATE run_events SET seq=3 WHERE seq=1", [])
            .unwrap();
        c.execute("UPDATE run_events SET seq=4 WHERE kind='tool_finished'", [])
            .unwrap();
        assert!(original_tools(&c).is_err(), "overtaken child");
        c.execute(
            "UPDATE run_events SET kind='assistant',payload='{\"type\":\"assistant\"}' WHERE seq=3",
            [],
        )
        .unwrap();
        assert!(
            original_tools(&c).is_err(),
            "non-Tool event overtook the child"
        );
        c.execute("UPDATE run_events SET run_id='unrelated' WHERE seq=3", [])
            .unwrap();
        assert!(
            original_tools(&c).is_ok(),
            "global sequence can interleave Runs"
        );
        c.execute("DELETE FROM run_events WHERE seq=3", []).unwrap();
        c.execute("UPDATE run_events SET kind='assistant' WHERE seq=2", [])
            .unwrap();
        assert!(original_tools(&c).is_err(), "concealed child intent");
        c.execute("UPDATE run_events SET kind='tool_started' WHERE seq=2", [])
            .unwrap();
        // An ordinary receipt with the same call, effect and site is not its receipt.
        done.authored = None;
        c.execute(
            "UPDATE run_events SET payload=?1 WHERE kind='tool_finished'",
            [serde_json::to_string(&JournalEntry::ToolFinished { record: done }).unwrap()],
        )
        .unwrap();
        assert!(original_tools(&c).is_err());
    }

    #[test]
    fn review_cannot_clear_original_tool_risk_with_mismatched_same_id_terminal() {
        for case in [
            "wrong_effect",
            "wrong_arguments",
            "wrong_site",
            "not_terminal",
            "reversed",
        ] {
            let c = original_risk_fixture();
            let started = sample_running_record();
            let mut finished = started.clone();
            finished.status = ToolStatus::Succeeded;
            finished.output = Some(aw_agent_core::ToolOutput::text("done"));
            match case {
                "wrong_effect" => finished.effect = ToolEffect::Read,
                "wrong_arguments" => {
                    finished.call.arguments = serde_json::json!({"command":"different"})
                }
                "wrong_site" => finished.execution_site = "other-host".into(),
                "not_terminal" => finished.status = ToolStatus::Running,
                _ => {}
            }
            write_facts(
                &c,
                JournalEntry::ToolStarted {
                    record: started,
                    source: Some(ToolSourceEvidence::trusted_host()),
                },
                JournalEntry::ToolFinished { record: finished },
                case == "reversed",
            );
            let inspected = inspect_original_cold_risks_on_connection(&c, 2);
            assert!(
                inspected.is_err() || inspected.unwrap().outstanding_review,
                "{case}: mismatched same-call original Tool journal must not clear risk"
            );
        }
    }
}
