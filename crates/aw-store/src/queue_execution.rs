//! Handoff from an original Queue claim to the journal's root-exclusive Run.
//! Both claims use the caller's immediate transaction. A process-scoped Write
//! lease only covers the gap before the Run and can never certify an effect.
use super::{
    coordination::{self, ProcessIdentity},
    db, key, now, session_in, LocalCoordinationLease, SessionStore,
};
use aw_agent_core::{Error, InvocationIdentity, InvocationScope, Result, TurnStart};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::{
    future::Future,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

tokio::task_local! {
    static ORIGINAL: Arc<QueueExecutionProof>;
}

// Only a live Run is a scheduling condition. A hazard without its original
// live Run, or an interrupted owner, stays under the existing recovery policy.
pub(crate) fn available_root_in(
    tx: &Transaction<'_>,
    session: &str,
    physical: String,
    identity: &InvocationIdentity,
    in_memory: bool,
) -> Result<Option<String>> {
    let root = crate::subagents::model_only_child_run_key(tx, session, &physical, identity)?
        .unwrap_or(physical);
    let active: Option<(String, bool)> = db(tx
        .query_row(
            "SELECT r.id, (?3 AND r.owner_process_id IS NULL) OR EXISTS(
             SELECT 1 FROM local_process_incarnations p
             WHERE p.process_id=r.owner_process_id AND p.store_generation=r.owner_store_generation
             AND p.state='active' AND (p.lease_expires_at IS NULL OR p.lease_expires_at>?2))
         FROM runs r WHERE r.root_key=?1 AND r.status='running'",
            params![&root, now(), in_memory],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional())?;
    let inspection: bool = db(tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM hazards WHERE root_key=?1 AND state<>'settled'
         AND (state='needs_inspection' OR run_id IS NOT ?2))",
        params![&root, active.as_ref().map(|(id, _)| id)],
        |r| r.get(0),
    ))?;
    if inspection || active.as_ref().is_some_and(|(_, live)| !live) {
        return Err(Error::Denied(
            "execution root requires inspection; resume the affected session",
        ));
    }
    Ok(active.is_none().then_some(root))
}

/// Read-only readiness hint for a receiver whose original Input is still pending.
/// Only the next verified Queue claim can acquire its execution root.
pub struct QueueRootWait {
    store: SessionStore,
    session: String,
    identity: Box<InvocationIdentity>,
    not_before: Option<i64>,
}

impl QueueRootWait {
    pub(crate) fn new(store: &SessionStore, session: &str, identity: &InvocationIdentity) -> Self {
        Self {
            store: store.clone(),
            session: session.into(),
            identity: Box::new(identity.clone()),
            not_before: None,
        }
    }

    pub(crate) fn until_renewal(mut self, due: i64) -> Self {
        self.not_before = Some(due);
        self
    }

    /// Relative hint only. Always recheck the original absolute UTC threshold
    /// and let a new claim transaction check every applicable rule.
    pub fn renewal_delay(&self) -> Option<std::time::Duration> {
        let micros = self.not_before?.saturating_sub(now());
        (micros > 0).then(|| std::time::Duration::from_micros(micros as u64))
    }

    pub fn blocked(&self) -> Result<bool> {
        if self.renewal_delay().is_some() {
            return Ok(true);
        }
        match self.check_blocked() {
            Err(error) if coordination::queue_store_contention(&error) => Ok(true),
            result => result,
        }
    }

    fn check_blocked(&self) -> Result<bool> {
        let process = self.store.coordinated_process()?;
        let mut conn = self.store.coordination_connection()?;
        let tx = db(conn.transaction())?;
        coordination::validate_ordinary_access(&tx)?;
        if coordination::peer_holds_ordinary_access_in(&tx, &process)? {
            return Ok(true);
        }
        let physical: String = db(tx.query_row(
            "SELECT root_key FROM sessions WHERE id=?1",
            [&self.session],
            |row| row.get(0),
        ))?;
        match available_root_in(&tx, &self.session, physical, &self.identity, false)? {
            Some(root) => Ok(coordination::active_queue_lease_in(&tx, &root)?.is_some()),
            None => Ok(true),
        }
    }
}

pub(crate) struct QueueExecutionReservation {
    scope: InvocationScope,
    turn: u64,
    writer_epoch: u64,
    payload_sha256: String,
    identity: InvocationIdentity,
    lease: LocalCoordinationLease,
}

pub(crate) fn reserve_in(
    tx: &Transaction<'_>,
    process: &ProcessIdentity,
    scope: &InvocationScope,
    turn: u64,
    request: &str,
    payload_sha256: &str,
    identity: &InvocationIdentity,
) -> Result<Option<QueueExecutionReservation>> {
    let physical = key(&session_in(tx, &scope.session_id)?.binding)?;
    let Some(root) = available_root_in(tx, &scope.session_id, physical, identity, false)? else {
        return Ok(None);
    };
    let Some(lease) = coordination::reserve_queue_root_in(tx, process, &root, request)? else {
        return Ok(None);
    };
    let writer =
        crate::workspace_writer::require_workspace_writer_for_session(tx, &scope.session_id)?;
    Ok(Some(QueueExecutionReservation {
        scope: scope.clone(),
        turn,
        writer_epoch: writer.writer_epoch,
        payload_sha256: payload_sha256.into(),
        identity: identity.clone(),
        lease,
    }))
}

impl QueueExecutionReservation {
    // Materialize the RAII guard only after the claim transaction commits.
    pub(crate) fn permit(self, store: &SessionStore) -> QueueExecutionPermit {
        QueueExecutionPermit(Arc::new(QueueExecutionProof {
            reservation: self,
            store: store.clone(),
            consumed: AtomicBool::new(false),
        }))
    }
}

pub(crate) struct QueueExecutionProof {
    reservation: QueueExecutionReservation,
    store: SessionStore,
    consumed: AtomicBool,
}

/// An original bound Queue Input's temporary root reservation. Consumed
/// atomically by its journal; dropping before admission releases only this claim.
#[must_use]
pub struct QueueExecutionPermit(Arc<QueueExecutionProof>);

impl QueueExecutionPermit {
    pub async fn run<F: Future>(self, future: F) -> F::Output {
        ORIGINAL.scope(self.0.clone(), future).await
    }
}

impl Drop for QueueExecutionPermit {
    fn drop(&mut self) {
        if !self.0.consumed.load(Ordering::Acquire) {
            let _ = self.0.release_unused();
        }
    }
}

impl QueueExecutionProof {
    pub(crate) fn current() -> Option<Arc<Self>> {
        ORIGINAL.try_with(Arc::clone).ok()
    }

    pub(crate) fn matches(
        &self,
        store: &SessionStore,
        session: &str,
        branch: &str,
        turn: u64,
    ) -> bool {
        self.store.shares_owner(store)
            && self.reservation.scope.session_id == session
            && self.reservation.scope.branch_id == branch
            && self.reservation.turn == turn
    }

    /// Only a permit consumed by this Run's admission transaction can record its Input.
    pub(crate) fn record_run_in(&self, tx: &Transaction<'_>, txid: &str, run: &str) -> Result<()> {
        let request = self
            .reservation
            .lease
            .run_id
            .as_deref()
            .ok_or(Error::Storage(
                "queued Input reservation lost its request ID",
            ))?;
        crate::durability::commit_event(
            tx,
            txid,
            RUN_ADMITTED,
            "run",
            run,
            Some(&self.reservation.identity.actor),
            serde_json::json!({"sync_scope":"local","request_id":request}),
        )
    }

    pub(crate) fn committed(&self) {
        self.consumed.store(true, Ordering::Release);
    }

    fn release_unused(&self) -> Result<()> {
        let process = self.store.coordinated_process()?;
        let mut conn = self.store.coordination_connection()?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        coordination::settle_scope_lease_in(&tx, &process, &self.reservation.lease, false)?;
        db(tx.commit())
    }
}

const RUN_ADMITTED: &str = "actor.queue.run_admitted";

/// None for legacy or unreserved Runs. A different witnessed Input never matches.
pub(crate) fn run_matches_input_in(
    connection: &Connection,
    session: &str,
    branch: &str,
    turn: u64,
    request: &str,
) -> Result<Option<bool>> {
    db(connection
        .query_row(
            "SELECT count(*)=1 AND count(*) FILTER (
             WHERE c.store_id=(SELECT value FROM store_meta WHERE key='store_id')
               AND json_extract(c.payload_json,'$.request_id')=?4
               AND json_extract(c.payload_json,'$.sync_scope')='local')=1
         FROM runs r JOIN commit_log c ON c.entity_type='run' AND c.entity_id=r.id
         WHERE r.session_id=?1 AND r.branch_id=?2 AND r.turn_id=?3 AND c.kind=?5
         GROUP BY r.id",
            params![session, branch, turn, request, RUN_ADMITTED],
            |row| row.get(0),
        )
        .optional())
}

pub(crate) fn admit_journal_in(
    tx: &Transaction<'_>,
    process: Option<&ProcessIdentity>,
    root: &str,
    start: &TurnStart,
    writer_epoch: u64,
    original: Option<&QueueExecutionProof>,
) -> Result<()> {
    let active = coordination::active_queue_lease_in(tx, root)?;
    match (original, active) {
        (None, None) => Ok(()),
        (None, Some(_)) => Err(Error::Conflict(
            "execution root is reserved by a queued Input",
        )),
        (Some(proof), Some(active)) => {
            let lease = &proof.reservation.lease;
            if *lease != active
                || proof.reservation.writer_epoch != writer_epoch
                || proof.reservation.identity != start.identity
                || proof.reservation.payload_sha256
                    != format!("{:x}", Sha256::digest(start.prompt.as_bytes()))
            {
                return Err(Error::Denied(
                    "queued Input root reservation differs from original admission",
                ));
            }
            let process = process.ok_or(Error::Denied(
                "queued Input requires its original Store process",
            ))?;
            coordination::settle_scope_lease_in(tx, process, lease, false)
        }
        (Some(_), None) => Err(Error::Conflict(
            "queued Input root reservation is no longer current",
        )),
    }
}

#[cfg(test)]
#[path = "queue_execution_tests.rs"]
mod tests;
