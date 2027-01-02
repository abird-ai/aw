//! A live owner can lose a worker without losing the Store process.
use super::*;
use std::{future::Future, sync::OnceLock};

tokio::task_local! {
    static WORKER_TURN: Arc<WorkerTurn>;
}

/// Owner-local witness, never a worker-supplied Run identifier or a launch grant.
#[must_use = "keep the original ticket in the supervisor until the worker call settles"]
pub struct WorkerTurn {
    journal: SessionHandle,
    branch: BranchInfo,
    writer_epoch: u64,
    turn: u64,
    input: Option<ActorInputAdmission>,
    // Cursor lock serializes publication with loss, even for a detached blocking begin.
    // Empty = awaiting begin; initialized None = fenced before admission.
    admitted: OnceLock<Option<AdmittedRun>>,
}

struct AdmittedRun {
    id: String,
    prompt_node: String,
    prompt_hash: String,
    identity: String,
    receipt: Option<u64>,
}

impl SessionHandle {
    /// Issue before dispatch. Pass the exact Actor Input, or None for direct generation.
    /// Only the original journal's scoped begin can fill this ticket.
    pub fn worker_turn(
        &self,
        turn: u64,
        input: Option<&ActorInputAdmission>,
    ) -> Result<Arc<WorkerTurn>> {
        if self.store.inner.mode != StoreMode::OwnerLock {
            return Err(Error::Denied(
                "worker recovery requires the exclusive Store owner",
            ));
        }
        if let Some(input) = input {
            input.validate()?;
        }
        let branch = self.branch()?;
        let c = self.execution_connection()?;
        let writer = workspace_writer::require_workspace_writer_for_session(&c, &self.session)?;
        if turn == 0
            || branch.active_run.is_some()
            || input.is_some_and(|i| {
                i.session_id != self.session
                    || i.branch_id != branch.id
                    || i.branch_head != branch.head
                    || i.branch_revision != branch.revision
                    || i.writer_epoch != writer.writer_epoch
                    || i.turn_id != turn
            })
        {
            return Err(Error::Conflict(
                "worker Turn differs from the original Input or branch",
            ));
        }
        Ok(Arc::new(WorkerTurn {
            journal: self.clone(),
            branch,
            writer_epoch: writer.writer_epoch,
            turn,
            input: input.cloned(),
            admitted: OnceLock::new(),
        }))
    }
}

impl WorkerTurn {
    /// Poll the original TurnJournal::begin here, inside its normal Queue/web scopes.
    /// Spawned tasks do not inherit this scope. Retain the ticket outside the driver.
    pub async fn scope<F: Future>(self: &Arc<Self>, future: F) -> F::Output {
        WORKER_TURN.scope(self.clone(), future).await
    }

    pub(super) fn current(handle: &SessionHandle, turn: u64) -> Result<Option<Arc<Self>>> {
        WORKER_TURN
            .try_with(|worker| {
                if !Arc::ptr_eq(&handle.cursor, &worker.journal.cursor)
                    || worker.turn != turn
                    || worker.admitted.get().is_some()
                {
                    return Err(Error::Conflict("stale or already used worker Turn"));
                }
                Ok(Some(worker.clone()))
            })
            .unwrap_or(Ok(None))
    }

    // Called with the same cursor locked through COMMIT and ticket publication.
    pub(super) fn commit_begin(
        &self,
        tx: rusqlite::Transaction<'_>,
        branch: &BranchInfo,
        epoch: u64,
        start: &TurnStart,
        identity: String,
        id: String,
        prompt_node: String,
        receipt: Option<u64>,
    ) -> Result<()> {
        if self.admitted.get().is_some()
            || self.writer_epoch != epoch
            || self.branch.id != branch.id
            || self.branch.head != branch.head
            || self.branch.revision != branch.revision
        {
            return Err(Error::Conflict("worker admission was fenced or changed"));
        }
        let prompt_hash = crate::actor_queue::hash_payload(start.prompt.as_bytes());
        if let Some(input) = &self.input {
            let fact = SessionStore::actor_input_fact_in(
                &tx,
                &self.journal.actor,
                &self.journal.session,
                &input.request_id,
            )?;
            if fact.state != InputAdmissionState::Dispatching
                || fact.admission != *input
                || input.payload_sha256 != prompt_hash
                || fact.web.as_ref().map(|w| w.run_id) != receipt
                || input
                    .participant
                    .as_ref()
                    .is_some_and(|p| p.identity != start.identity)
            {
                return Err(Error::Conflict("worker lacks its original Input dispatch"));
            }
        } else if crate::actor_admission::one_unsettled_in(
            &tx,
            &self.journal.session,
            Some(&branch.id),
        )?
        .is_some()
        {
            return Err(Error::Conflict("worker omitted the original Actor Input"));
        }
        let run = AdmittedRun {
            id,
            prompt_node,
            prompt_hash,
            identity,
            receipt,
        };
        db(tx.commit())?;
        self.admitted
            .set(Some(run))
            .map_err(|_| Error::Storage("worker admission ticket already published"))
    }

    /// Only after the supervisor fences this generation and drains factual writes.
    /// Disarm only this Run's next retry, even if normal finish committed first.
    /// None permanently closes an unadmitted ticket. Never settles Actor/Queue custody
    /// or acknowledges physical effects. Repeated calls return the original status.
    pub fn settle_after_loss(&self) -> Result<Option<TurnStatus>> {
        let journal = &self.journal;
        let mut cursor = journal
            .cursor
            .lock()
            .map_err(|_| Error::Storage("branch cursor unavailable"))?;
        let Some(run) = self.admitted.get_or_init(|| None) else {
            return Ok(None);
        };
        let mut c = journal.execution_connection()?;
        let process = c
            .process
            .as_ref()
            .ok_or(Error::Denied("missing Store owner"))?;
        let tx = db(c
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate))?;
        coordination::validate_process(&tx, process)?;
        workspace_writer::verify_writer_epoch_for_session(
            &tx,
            &journal.session,
            self.writer_epoch,
        )?;
        let (status, pending, possible, prompt): (String, bool, bool, String) = db(tx.query_row(
            "SELECT r.status,r.attach_status='pending',r.possible_effect,json_extract(p.payload,'$.prompt')
             FROM runs r JOIN nodes p ON p.id=r.prompt_node AND p.session_id=r.session_id
             WHERE r.id=?1 AND r.session_id=?2 AND r.branch_id=?3 AND r.turn_id=?4
               AND r.owner_process_id=?5 AND r.owner_store_generation=?6
               AND r.produced_from_writer_epoch=?7 AND r.produced_from_head=?8 AND r.produced_from_revision=?9
               AND r.prompt_node=?10 AND r.identity_json=?11 AND p.kind='prompt' AND p.parent_id=?8
               AND json_extract(p.payload,'$.turn_id')=?4
               AND (?12 IS NULL OR EXISTS(SELECT 1 FROM web_requests w WHERE w.seq=?12
                    AND w.native_run_id=r.id AND w.session_id=r.session_id AND w.branch_id=r.branch_id
                    AND w.owner_process_id=?5 AND w.owner_store_generation=?6))",
            params![run.id, journal.session, self.branch.id, self.turn, process.process_id,
                process.store_generation, self.writer_epoch, self.branch.head, self.branch.revision,
                run.prompt_node, run.identity, run.receipt],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).optional())?.ok_or(Error::Conflict("worker Run identity changed"))?;
        if crate::actor_queue::hash_payload(prompt.as_bytes()) != run.prompt_hash {
            return Err(Error::Conflict("worker Run prompt changed"));
        }
        let status = TurnStatus::parse(&status)?;
        // The normal finish can win the race with lease loss. Disarm its
        // exact wait (even a claimed one) before releasing the writer fence.
        let key = crate::agent_owner::AgentKey::new(&journal.session, &self.branch.id);
        let disarmed = status == TurnStatus::Failed
            && crate::durability::cancel_worker_retry_in(&tx, &run.id)?;
        if !pending && status != TurnStatus::Running {
            if disarmed {
                crate::agent_owner::changed(&tx, key)?;
                journal.store.commit_and_wake(tx)?;
            }
            return Ok(Some(status));
        }
        if let Some(input) = &self.input {
            let fact = SessionStore::actor_input_fact_in(
                &tx,
                &journal.actor,
                &journal.session,
                &input.request_id,
            )?;
            if fact.admission != *input
                || fact.web.as_ref().map(|w| w.run_id) != run.receipt
                || (status == TurnStatus::Running
                    && !matches!(
                        fact.state,
                        InputAdmissionState::Dispatching | InputAdmissionState::Unknown
                    ))
            {
                return Err(Error::Conflict(
                    "worker Run lost its original Input custody",
                ));
            }
        }
        let status = if status == TurnStatus::Running {
            if !pending || active_run(&tx, key.session, key.branch, self.turn)?.0 != run.id {
                return Err(Error::Conflict("worker no longer owns the active Run"));
            }
            interrupt_run_in(
                &tx,
                &run.id,
                key.session,
                self.turn,
                &run.prompt_node,
                &run.identity,
                possible,
                Recovery::WorkerLoss,
            )?;
            TurnStatus::Interrupted
        } else {
            // A committed result wins even if the worker never saw its ACK.
            attach_settled_run(&tx, &run.id)?;
            status
        };
        crate::agent_owner::changed(&tx, key)?;
        let next = branch_in(&tx, key.session, key.branch)?;
        journal.store.commit_and_wake(tx)?;
        *cursor = next;
        Ok(Some(status))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_binding::tests::{completed, create, turn_start, PrivateTemp};

    #[tokio::test]
    async fn lost_worker_interrupts_only_its_admitted_run_without_retry() -> Result<()> {
        use InputAdmissionState::{Accepted, Dispatching, Prepared};

        let state = PrivateTemp::new();
        let other = PrivateTemp::new();
        let store = SessionStore::open(&state.0)?;
        let actor = PrincipalId::new("local")?;
        let (session, branch, reference) = create(&store, &actor, &state.0);
        let (peer, sibling, peer_ref) = create(&store, &actor, &other.0);
        let (_, a) = store.activate(&actor, &session.id, &branch.id)?;
        let (_, b) = store.activate(&actor, &peer.id, &sibling.id)?;
        let start = turn_start(&actor);
        let input = ActorInputAdmission {
            request_id: "worker-input".into(),
            session_id: session.id.clone(),
            branch_id: branch.id.clone(),
            branch_head: branch.head,
            branch_revision: branch.revision,
            writer_epoch: store
                .workspace_writer(&actor, None, &session.workspace_id)?
                .writer_epoch,
            turn_id: start.turn_id,
            sender: "actor:1:1:1".into(),
            target: "actor:1:2:1".into(),
            message_id: 1,
            payload_sha256: crate::actor_queue::hash_payload(start.prompt.as_bytes()),
            priority: 0,
            participant: None,
        };
        store.actor_input_prepare(&actor, input.clone())?;
        store.actor_input_transition(&actor, &input, Prepared, Accepted)?;
        store.actor_input_transition(&actor, &input, Accepted, Dispatching)?;
        a.configure_next_retry(RetryPolicy {
            mode: RetryMode::Autonomous,
            retry_unknown: true,
            ..Default::default()
        })?;
        let missed = a.worker_turn(1, Some(&input))?;
        let lost = a.worker_turn(1, Some(&input))?;
        let live = b.worker_turn(1, None)?;
        lost.scope(a.begin(start.clone().into())).await?;
        live.scope(b.begin(start.clone().into())).await?;
        a.start_invocation(1, InvocationStart::new(1, start.identity.clone(), None)?)
            .await?
            .require_commit()?;

        // Identical Session, Turn and Input are not evidence of this ticket's begin.
        assert_eq!(missed.settle_after_loss()?, None);
        assert_eq!(
            store.active_turn_for_branch(&actor, &session.id, &branch.id)?,
            Some(1)
        );
        assert_eq!(lost.settle_after_loss()?, Some(TurnStatus::Interrupted));
        let view = store
            .agent_turn_get(&actor, &reference, &format!("{reference}/t:1"))?
            .unwrap();
        assert_eq!(view.status, TurnStatus::Interrupted);
        assert_eq!(view.attachment, TurnAttachment::Attached);
        assert!(view.provider_dispatch_unknown);
        assert!(a.pending_retries(1)?.is_empty());
        let fact = store.actor_input_fact(&actor, &session.id, &input.request_id)?;
        assert_eq!(fact.state, Dispatching);
        assert_eq!(
            store.active_turn_for_branch(&actor, &peer.id, &sibling.id)?,
            Some(1)
        );

        // Lose the other worker between result COMMIT and attachment. Do not replace its result.
        let run = b.branch()?.active_run.unwrap();
        {
            let mut c = store.connection()?;
            let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
            persist_finish_in(&tx, &run, completed(&start), None, None, &[])?;
            db(tx.commit())?;
        }
        assert_eq!(live.settle_after_loss()?, Some(TurnStatus::Completed));
        let view = store
            .agent_turn_get(&actor, &peer_ref, &format!("{peer_ref}/t:1"))?
            .unwrap();
        assert_eq!(view.attachment, TurnAttachment::Attached);
        assert_eq!(view.result.unwrap().answer, completed(&start).answer);
        Ok(())
    }
}
