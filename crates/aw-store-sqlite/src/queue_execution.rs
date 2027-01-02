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
    ops::ControlFlow,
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
pub struct QueueRootWait(WaitFor);

enum WaitFor {
    Root(Box<BusyRoot>),
    Budget {
        renews_at: Option<i64>,
        settlement_wake: Option<tokio::sync::watch::Receiver<u64>>,
        limits: Option<tokio::sync::watch::Receiver<crate::chat_budget::Limits>>,
    },
}

struct BusyRoot {
    store: SessionStore,
    session: String,
    identity: InvocationIdentity,
}

impl crate::ChatBudgetBlock {
    // An abandoned Queue permit can expire without a settlement wake.
    pub(crate) fn wake_at_in(&self, c: &Connection, checked_at: i64) -> Result<Option<i64>> {
        if !self.awaiting_settlement {
            return Ok(self.renews_at);
        }
        let expiry: Option<i64> = db(c.query_row(
            "SELECT min(expires_at) FROM temp.live_chat_queue_holds WHERE expires_at>?1",
            [checked_at],
            |r| r.get(0),
        ))?;
        Ok(self.renews_at.into_iter().chain(expiry).min())
    }
}

impl QueueRootWait {
    pub(crate) fn new(store: &SessionStore, session: &str, identity: &InvocationIdentity) -> Self {
        Self(WaitFor::Root(Box::new(BusyRoot {
            store: store.clone(),
            session: session.into(),
            identity: identity.clone(),
        })))
    }

    fn budget(
        store: &SessionStore,
        c: &Connection,
        block: crate::ChatBudgetBlock,
        checked_at: i64,
    ) -> Result<Self> {
        // Policy changes also wake reset-only waits, without rechecking
        // admission on unrelated Store traffic.
        let limits = store
            .inner
            .chat_budgets
            .get()
            .filter(|_| block.adjustable)
            .map(|policy| policy.changes());
        if block.renews_at.is_none() && !block.awaiting_settlement && limits.is_none() {
            return Err(block.reason);
        }
        // Subscribe under the claim writer, before any release can commit.
        Ok(Self(WaitFor::Budget {
            renews_at: block.wake_at_in(c, checked_at)?,
            limits,
            settlement_wake: block
                .awaiting_settlement
                .then(|| store.event_wake_receiver()),
        }))
    }

    /// Relative delay before checking again, not permission to claim. Only
    /// a fresh claim checks all rules and rearms after an unrelated wake.
    pub fn renewal_delay(&self) -> Option<std::time::Duration> {
        let WaitFor::Budget {
            renews_at,
            settlement_wake,
            limits,
        } = &self.0
        else {
            return None;
        };
        let remaining = renews_at.map(|due| due.saturating_sub(now()));
        if settlement_wake
            .as_ref()
            .is_some_and(|w| w.has_changed().unwrap_or(true))
            || limits
                .as_ref()
                .is_some_and(|w| w.has_changed().unwrap_or(true))
        {
            return None;
        }
        let micros = if settlement_wake.is_some() || limits.is_some() {
            remaining.unwrap_or(i64::MAX).min(1_000_000)
        } else {
            remaining?
        };
        (micros > 0).then(|| std::time::Duration::from_micros(micros as u64))
    }

    pub fn blocked(&self) -> Result<bool> {
        let WaitFor::Root(root) = &self.0 else {
            // Retry admission before polling a root: the budget may still
            // block, or Stop may have retired the original wake.
            return Ok(self.renewal_delay().is_some());
        };
        match root.check_blocked() {
            Err(error) if coordination::queue_store_contention(&error) => Ok(true),
            result => result,
        }
    }
}

impl BusyRoot {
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
    store: &SessionStore,
    tx: &Transaction<'_>,
    process: &ProcessIdentity,
    scope: &InvocationScope,
    turn: u64,
    (request, payload_sha256): (&str, &str),
    identity: &InvocationIdentity,
) -> Result<ControlFlow<QueueRootWait, QueueExecutionReservation>> {
    let step = crate::chat_budget::ChatStep {
        session: &scope.session_id,
        branch: &scope.branch_id,
        turn,
        actor: &identity.actor,
        retry: None,
    };
    let checked_at = now();
    if let Some(block) = store.chat_budget_block(tx, step, checked_at)? {
        return QueueRootWait::budget(store, tx, block, checked_at).map(ControlFlow::Break);
    }
    let busy = || ControlFlow::Break(QueueRootWait::new(store, &scope.session_id, identity));
    let physical = key(&session_in(tx, &scope.session_id)?.binding)?;
    let Some(root) = available_root_in(tx, &scope.session_id, physical, identity, false)? else {
        return Ok(busy());
    };
    let Some(lease) = coordination::reserve_queue_root_in(tx, process, &root, request)? else {
        return Ok(busy());
    };
    store.hold_queue_budget_in(tx, &lease, step)?;
    let writer =
        crate::workspace_writer::require_workspace_writer_for_session(tx, &scope.session_id)?;
    Ok(ControlFlow::Continue(QueueExecutionReservation {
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
        self.settle_lease_in(&tx, &process)?;
        self.store.commit_and_wake(tx)
    }

    fn settle_lease_in(&self, tx: &Transaction<'_>, process: &ProcessIdentity) -> Result<()> {
        let lease = &self.reservation.lease;
        coordination::settle_scope_lease_in(tx, process, lease, false)?;
        if self.store.inner.chat_budgets.get().is_some() {
            db(tx.execute(
                "DELETE FROM temp.chat_queue_holds WHERE scope_key=?1 AND generation=?2",
                params![lease.scope_key, lease.generation],
            ))?;
        }
        Ok(())
    }
}

const RUN_ADMITTED: &str = "actor.queue.run_admitted";

/// Advancing the Session's Turn counter would invalidate recovery of a
/// witnessed delivery whose Queue settlement was lost. Actor settlement
/// alone is not enough. Check the preceding Run even on a sibling branch.
pub(crate) fn require_previous_delivery_in(c: &Connection, session: &str) -> Result<()> {
    let mut query = db(c.prepare_cached(
        "SELECT json_extract(payload_json,'$.request_id') FROM commit_log
         WHERE entity_type='run' AND kind=?2 AND entity_id=(
           SELECT id FROM runs WHERE session_id=?1
             AND turn_id=(SELECT next_turn-1 FROM sessions WHERE id=?1))",
    ))?;
    let request: Option<String> = db(query
        .query_row(params![session, RUN_ADMITTED], |r| r.get(0))
        .optional())?;
    if let Some(id) = request {
        if crate::actor_queue::fact_by_id_in(c, session, &id)?
            .is_some_and(|fact| fact.state == crate::QueueState::Accepted)
        {
            return Err(Error::Conflict(
                "finalize the previous Queue delivery before advancing the Session",
            ));
        }
    }
    Ok(())
}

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
            proof.settle_lease_in(tx, process)
        }
        (Some(_), None) => Err(Error::Conflict(
            "queued Input root reservation is no longer current",
        )),
    }
}

#[cfg(test)]
#[path = "queue_execution_tests.rs"]
mod tests;
