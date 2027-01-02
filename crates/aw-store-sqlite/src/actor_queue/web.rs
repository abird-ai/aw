//! Private browser controls over the same ordered mailbox. A Turn number
//! alone is not a web receipt, and attribution is not editing authority.
use super::*;
use crate::{agent_owner::AgentKey, AgentAdmission, BranchInfo, ChatBudgetBlock, PendingRetry};
use rusqlite::Connection;

#[derive(Serialize)]
pub struct WebFollowup {
    pub id: String,
    pub revision: u64,
    pub after: u64,
    /// The original web request ended without a settled receipt.
    pub interrupted: bool,
    pub next: bool,
}

/// Outstanding custody at its current revision, not a pending selection or
/// evidence that the delivery is eligible for reconciliation.
#[derive(Serialize)]
pub struct WebDelivery {
    pub id: String,
    pub revision: u64,
    pub after: u64,
    pub accepted: bool,
    /// Only an admitted, visible Run; never the claim's reserved number.
    pub turn: Option<u64>,
    /// Proven pre-Run custody. Only explicit recovery opens and verifies the text.
    pub draft_available: bool,
}

pub(crate) struct Registration {
    pub request: String,
    pub after: u64,
    settled: bool,
    receipt: u64,
}

fn registration_in(
    c: &Connection,
    actor: &PrincipalId,
    agent: AgentKey<'_>,
    id: &str,
) -> Result<Option<Registration>> {
    let mut query = db(c.prepare_cached(
        "SELECT w.request_id,r.turn_id,w.state='settled',w.seq FROM self_followups f
         JOIN web_requests w ON w.seq=f.web_receipt
         JOIN runs r ON r.id=w.native_run_id AND r.session_id=w.session_id AND r.branch_id=w.branch_id
         JOIN agent_input_mutation_replay m ON m.actor_user_id=f.actor_user_id AND m.request_id=f.send_id
         WHERE f.queue_id=?1 AND w.actor=?2 AND w.session_id=?3 AND w.branch_id=?4
           AND w.state IN ('settled','interrupted') AND m.session_id=w.session_id AND m.branch_id=w.branch_id
           AND m.operation='send' AND m.state='applied' AND json_array_length(m.result_json,'$.sent')=1
           AND json_extract(m.result_json,'$.sent[0].intent.kind')='followup'
           AND json_extract(m.result_json,'$.sent[0].intent.after')=r.turn_id",
    ))?;
    db(query
        .query_row(
            params![id, actor.as_str(), agent.session, agent.branch],
            |row| {
                Ok(Registration {
                    request: row.get(0)?,
                    after: row.get(1)?,
                    settled: row.get(2)?,
                    receipt: row.get(3)?,
                })
            },
        )
        .optional())
}

pub(crate) fn registered_in(
    c: &Connection,
    actor: &PrincipalId,
    agent: AgentKey<'_>,
    id: &str,
) -> Result<Registration> {
    registration_in(c, actor, agent, id)?
        .ok_or(Error::Conflict("private browser follow-up changed"))
}

// A local composer Send deliberately has no browser editor registration.
// Bind custody to the original settled prompt instead, never to a bare Turn.
pub(super) fn composer_in(
    c: &Connection,
    actor: &PrincipalId,
    agent: AgentKey<'_>,
    id: &str,
    request: &str,
) -> Result<Registration> {
    db(c.query_row(
        "SELECT w.seq,r.turn_id FROM web_requests w
         JOIN runs r ON r.id=w.native_run_id AND r.session_id=w.session_id AND r.branch_id=w.branch_id
         WHERE w.actor=?1 AND w.session_id=?2 AND w.branch_id=?3 AND w.request_id=?4 AND w.state='settled'
           AND EXISTS(SELECT 1 FROM self_followups WHERE queue_id=?5 AND web_receipt IS NULL)",
        params![actor.as_str(),agent.session,agent.branch,request,id],
        |row| Ok(Registration {request:request.into(), after:row.get(1)?, settled:true, receipt:row.get(0)?}),
    ).optional())?.ok_or(Error::Conflict("local follow-up predecessor changed"))
}

// Grant revisions are pool-local. Even equal ordinals after a restart
// require a new local registration, not an implicit mailbox handoff.
fn original_process_in(
    c: &Connection,
    process: &crate::coordination::ProcessIdentity,
    binding: &crate::WebInputBinding,
) -> Result<bool> {
    db(c.query_row(
        "SELECT r.owner_process_id=?2 FROM web_requests w JOIN runs r ON r.id=w.native_run_id
         WHERE w.seq=?1 AND w.owner_process_id=r.owner_process_id
           AND w.owner_store_generation=r.owner_store_generation AND r.owner_store_generation=?3
           AND r.identity_json=?4 AND (SELECT value FROM store_meta WHERE key='restore_generation')='1'",
        params![binding.run_id,process.process_id,process.store_generation,crate::json(&binding.identity)?],
        |row|row.get(0),
    ).optional())?.ok_or(Error::Denied("original web owner or provider changed"))
}

impl crate::SessionHandle {
    /// Return the original binding and whether its account pool is from this
    /// Process. Neither a matching grant number nor this read authorizes a claim.
    pub fn web_followup_predecessor(
        &self,
        receipt: &crate::WebReceipt,
    ) -> Result<(Box<crate::WebInputBinding>, bool)> {
        let branch = self.branch()?;
        if receipt.session_id != self.session_id() || receipt.branch_id != branch.id {
            return Err(Error::Conflict("original Agent is not active"));
        }
        let id = receipt
            .input_id
            .as_deref()
            .ok_or(Error::Denied("original web Actor Input unavailable"))?;
        let store = self.store();
        let mut conn = store.connection()?;
        let process = conn
            .process
            .as_ref()
            .ok_or(Error::Denied("browser Queue needs a durable owner"))?;
        crate::coordination::require_journal_owner(Some(process), self.owner_incarnation())?;
        let tx = db(conn.conn.transaction())?;
        let fact = SessionStore::actor_input_fact_in(&tx, self.actor(), self.session_id(), id)?;
        let binding = fact
            .web
            .ok_or(Error::Denied("original web Input binding unavailable"))?;
        if binding.run_id != receipt.run_id
            || Some(fact.admission.turn_id) != receipt.turn_id
            || fact.admission.session_id != receipt.session_id
            || fact.admission.branch_id != receipt.branch_id
        {
            return Err(Error::Denied("original web Turn binding changed"));
        }
        if fact.state != crate::InputAdmissionState::Settled {
            return Err(Error::Conflict("original Actor Input is not settled"));
        }
        let same_process = original_process_in(&tx, process, &binding)?;
        Ok((binding, same_process))
    }
}

impl Registration {
    pub(super) fn settled_binding_in(
        &self,
        c: &Connection,
        process: &crate::coordination::ProcessIdentity,
        actor: &PrincipalId,
        agent: AgentKey<'_>,
        epoch: u64,
    ) -> Result<(Box<crate::WebInputBinding>, bool)> {
        let fact = actor_admission::web_input_fact_in(c, agent.session, self.receipt)?
            .ok_or(Error::Denied("original web Input unavailable"))?;
        let binding = fact
            .web
            .ok_or(Error::Denied("original web Input binding unavailable"))?;
        if !self.settled
            || fact.state != crate::InputAdmissionState::Settled
            || binding.identity.actor != *actor
            || (fact.admission.request_id != crate::types::web_input_id(actor, &self.request)
                && fact.admission.request_id
                    != crate::types::web_resume_input_id(actor, &self.request))
            || fact.admission.session_id != agent.session
            || fact.admission.branch_id != agent.branch
            || fact.admission.turn_id != self.after
            || fact.admission.writer_epoch != epoch
            || binding.run_id != self.receipt
        {
            return Err(Error::Denied(
                "original web Input or provider selection changed",
            ));
        }
        let same_process = original_process_in(c, process, &binding)?;
        Ok((binding, same_process))
    }
}

/// A generic mailbox drain must honor the same destination as explicit Run.
/// Unreserved claims cannot bind a selection to the eventual invocation.
pub(super) fn require_selection_in(
    c: &Connection,
    selected: &ActorQueueFact,
    identity: Option<&InvocationIdentity>,
    process: &crate::coordination::ProcessIdentity,
    input: QueueDriverInput<'_>,
) -> Result<()> {
    let req = &selected.request;
    let registered: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM self_followups WHERE queue_id=?1 AND web_receipt IS NOT NULL)",
        [&req.request_id],
        |row| row.get(0),
    ))?;
    if !registered {
        return Ok(());
    }
    let identity = identity.ok_or(Error::Denied(
        "browser Queue requires a bound model selection",
    ))?;
    let agent = AgentKey::new(&req.session_id, &req.branch_id);
    let registration = registered_in(c, &identity.actor, agent, &req.request_id)?;
    let (binding, same_process) =
        registration.settled_binding_in(c, process, &identity.actor, agent, req.writer_epoch)?;
    let authorized = if same_process {
        binding.identity == *identity
    } else {
        matches!(input, QueueDriverInput::Followup(send) if send.after() == Some(registration.after)
            && (send.revision_selected() || binding.identity == *identity))
            && binding.matches_local_registration(identity)
    };
    if !authorized {
        return Err(Error::Denied("original web provider grant changed"));
    }
    crate::context::authorize_tree(c, agent.session, &identity.actor)?;
    crate::history_owner::source::require_private_audience(
        c,
        agent.session,
        &crate::session_owner_user(c, agent.session)?,
    )
}

// Walk back from current custody to the last Pending fact. Even a move
// with identical ciphertext supersedes the selection. At most three facts
// follow Pending: claim, acceptance and retirement.
fn delivery_in(c: &Connection, session: &str, id: &str, selected: u64) -> Result<(u64, bool)> {
    use QueueState::{Accepted, Claimed, Deleted, Inspected, Pending, Settled};

    let changed = || Error::Conflict("selected browser follow-up changed");
    let mut query = db(c.prepare_cached(
        "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2
           AND json_extract(data_json,'$.request.request_id')=?3 ORDER BY seq DESC LIMIT 4",
    ))?;
    let mut rows = db(query.query(params![session, ACTION, id]))?;
    let mut earlier = || {
        let row = db(rows.next())?.ok_or_else(changed)?;
        decode_exact_fact(row, 0, session, id)
    };
    let mut fact = earlier()?;
    let current = fact.revision;
    let mut accepted = false;
    while fact.state != Pending {
        let prior = earlier()?;
        let valid = match (prior.state, fact.state) {
            (Pending, Deleted) => fact.claim.is_none(),
            (Pending, Claimed) => fact
                .claim
                .as_ref()
                .is_some_and(|claim| claim.writer_epoch == fact.request.writer_epoch),
            (Claimed, Accepted | Inspected) | (Accepted, Settled | Inspected) => {
                prior.claim == fact.claim
            }
            _ => false,
        };
        if !valid
            || prior.revision.checked_add(1) != Some(fact.revision)
            || prior.request != fact.request
            || prior.payload_ref != fact.payload_ref
            || prior.payload_sha256 != fact.payload_sha256
        {
            return Err(changed());
        }
        accepted |= fact.state == Accepted;
        fact = prior;
    }
    if selected == 0 || fact.revision != selected || fact.claim.is_some() {
        return Err(changed());
    }
    Ok((current, accepted))
}

fn visible_turn_in(
    c: &Connection,
    actor: &PrincipalId,
    fact: &ActorQueueFact,
    accepted: bool,
) -> Result<Option<u64>> {
    if !accepted {
        return Ok(None);
    }
    let Some(turn) = fact.witnessed_turn_in(c)? else {
        return Ok(None);
    };
    let run =
        crate::turn_observation::metadata_for_view_in(c, actor, fact.request.recipient(), turn)?;
    Ok(run.map(|_| turn))
}

struct WebEditor<'a> {
    actor: &'a PrincipalId,
    branch: &'a BranchInfo,
    process: &'a crate::coordination::ProcessIdentity,
    epoch: u64,
}

impl WebEditor<'_> {
    fn require_unstarted_in(
        &self,
        c: &Connection,
        original: &Registration,
        fact: &ActorQueueFact,
    ) -> Result<()> {
        original.settled_binding_in(
            c,
            self.process,
            self.actor,
            fact.request.recipient(),
            self.epoch,
        )?;
        require_recovery_boundary_in(
            c,
            self.process,
            self.actor,
            self.branch,
            fact,
            self.epoch,
            LostDelivery::Unstarted,
        )?;
        actor_admission::unstarted_queue_in(c, self.actor, fact).map(|_| ())
    }

    fn outstanding_in(
        &self,
        store: &SessionStore,
        c: &Connection,
        fact: &ActorQueueFact,
        original: &Registration,
    ) -> Result<Option<WebDelivery>> {
        let req = &fact.request;
        if fact.claim.as_ref().map(|claim| claim.writer_epoch) != Some(self.epoch) {
            return Ok(None);
        }
        let id = &req.request_id;
        let after = Some(original.after);
        let current = match self_followup_in(c, req.recipient(), id, fact.revision, after) {
            Ok((current, _)) => current,
            // A separate execution owner must not hide unrelated pending items.
            Err(Error::Denied(_)) => return Ok(None),
            Err(error) => return Err(error),
        };
        let accepted = current.state == QueueState::Accepted;
        let turn = visible_turn_in(c, self.actor, &current, accepted)?;
        let draft_available = turn.is_none()
            && self.require_unstarted_in(c, original, &current).is_ok()
            && store
                .existing_local_secret_store()
                .and_then(|vault| vault.exists(&current.payload_ref))
                .unwrap_or(false);
        Ok(Some(WebDelivery {
            id: current.request.request_id,
            revision: current.revision,
            after: original.after,
            accepted,
            turn,
            draft_available,
        }))
    }
}

fn read_text(store: &SessionStore, fact: &ActorQueueFact) -> Result<String> {
    let vault = store.existing_local_secret_store()?;
    let bytes = vault.get(&fact.payload_ref)?;
    Ok(editor_text(&bytes, fact)?.to_owned())
}

impl crate::SessionHandle {
    pub(crate) fn require_web_editor_in(
        &self,
        c: &Connection,
        expected: &BranchInfo,
    ) -> Result<u64> {
        let session = self.session_id();
        if self.store().inner.mode != crate::StoreMode::OwnerLock || session != expected.session_id
        {
            return Err(Error::Denied("browser Queue requires its exclusive owner"));
        }
        let branch = crate::idle_agent_branch_in(c, self.actor(), session, &expected.id)?;
        if branch.head != expected.head || branch.revision != expected.revision {
            return Err(Error::Conflict("browser Queue branch changed"));
        }
        crate::context::authorize_tree(c, session, self.actor())?;
        crate::history_owner::source::require_private_audience(
            c,
            session,
            &crate::session_owner_user(c, session)?,
        )?;
        let epoch =
            workspace_writer::require_workspace_writer_for_session(c, session)?.writer_epoch;
        self.require_input_manager_in(c, AgentKey::new(session, &expected.id), epoch)?;
        Ok(epoch)
    }

    fn read_web_queue<T>(
        &self,
        read: impl FnOnce(&SessionStore, &Connection, AgentKey<'_>, WebEditor<'_>) -> Result<T>,
    ) -> Result<T> {
        let store = self.store();
        let branch = self.branch()?;
        let mut conn = store.connection()?;
        let process = conn
            .process
            .as_ref()
            .ok_or(Error::Denied("browser Queue needs a durable owner"))?;
        crate::coordination::require_journal_owner(Some(process), self.owner_incarnation())?;
        let tx = db(conn.conn.transaction())?;
        let editor = WebEditor {
            actor: self.actor(),
            branch: &branch,
            process,
            epoch: self.require_web_editor_in(&tx, &branch)?,
        };
        read(
            &store,
            &tx,
            AgentKey::new(self.session_id(), &branch.id),
            editor,
        )
    }

    /// Next ordinary Turn's budget block and visible retry waits, without claims.
    pub fn web_queue_status(&self) -> Result<(Option<ChatBudgetBlock>, Vec<PendingRetry>)> {
        self.read_web_queue(|store, c, agent, _| {
            let budget = store.next_chat_budget_block_in(c, self.actor(), agent)?;
            let retries = SessionStore::pending_retries_in(
                c,
                self.actor(),
                agent,
                self.retry_ceilings(),
                16,
                false,
            )?;
            Ok((budget, retries))
        })
    }

    /// List only registered private browser Sends, in mailbox order. The
    /// ordinary claim still decides eligibility across all senders and sites.
    /// Return the admission CAS pin and first visible outstanding delivery
    /// separately from pending items, all from the same editor snapshot.
    pub fn web_followup_queue(
        &self,
    ) -> Result<(Vec<WebFollowup>, AgentAdmission, u64, Option<WebDelivery>)> {
        self.read_web_queue(|store, c, agent, editor| {
            let (lifecycle, state) = crate::agent_owner::lifecycle(c, agent)?;
            let admission = AgentAdmission::parse(&state)?;
            let revision = crate::agent_owner::revision(c, agent)?;
            let open = lifecycle == "open" && admission == AgentAdmission::Open;
            let mut order = MailboxOrder::default();
            order.scan_in(c, agent.session, |order, fact| {
                let occupies_slot = fact.occupies_slot(agent.branch, "local");
                order.record_for_selection(fact, occupies_slot);
            })?;
            let mut items = Vec::new();
            let mut delivery = None;
            for fact in order.ordered() {
                // Accepted blocks the whole Session, including other Agents and sites.
                let request = &fact.request;
                if request.recipient() != agent
                    || request.recipient_site != "local"
                    || request.writer_epoch != editor.epoch
                {
                    continue;
                }
                let id = &request.request_id;
                let Some(original) = registration_in(c, self.actor(), agent, id)? else {
                    continue;
                };
                match fact.state {
                    QueueState::Pending => items.push(WebFollowup {
                        id: id.clone(),
                        interrupted: !original.settled,
                        next: open && original.settled && items.is_empty(),
                        revision: fact.revision,
                        after: original.after,
                    }),
                    QueueState::Claimed | QueueState::Accepted if delivery.is_none() => {
                        delivery = editor.outstanding_in(store, c, fact, &original)?;
                    }
                    _ => {}
                }
            }
            // A private list can omit other senders. Use the actual claim order.
            if let Some(first) = items.first_mut().filter(|item| item.next) {
                let turn = idle_turn(c, agent.session, agent.branch)?;
                first.next = match order.next_pending(turn, None) {
                    Ok(Some(head)) => head.request.request_id == first.id,
                    Ok(None) | Err(Error::Conflict(_)) => false,
                    Err(error) => return Err(error),
                };
            }
            Ok((items, admission, revision, delivery))
        })
    }

    /// Notify observers of changed admission without claiming or draining the Queue.
    pub fn set_web_admission(&self, state: AgentAdmission, agent_revision: u64) -> Result<()> {
        let store = self.store();
        let branch = self.branch()?;
        let mut conn = store.connection()?;
        crate::coordination::require_journal_owner(
            conn.process.as_ref(),
            self.owner_incarnation(),
        )?;
        let tx = db(conn.transaction_with_behavior(TransactionBehavior::Immediate))?;
        self.require_web_editor_in(&tx, &branch)?;
        let agent = AgentKey::new(self.session_id(), &branch.id);
        let next = state.set_in(&tx, self.actor(), agent, agent_revision)?;
        if next != agent_revision {
            store.commit_and_wake(tx)
        } else {
            db(tx.commit())
        }
    }

    /// Inspect the selected pending revision without opening or claiming it.
    /// A reserved Turn number alone is not evidence of journal admission.
    pub fn inspect_web_followup(&self, id: &str, revision: u64) -> Result<ActorQueueView> {
        self.read_web_queue(|_, c, agent, editor| {
            let actor = self.actor();
            let original = registered_in(c, actor, agent, id)?;
            let (current, accepted) = delivery_in(c, agent.session, id, revision)?;
            let (fact, _) = self_followup_in(c, agent, id, current, Some(original.after))?;
            if fact.request.writer_epoch != editor.epoch {
                return Err(Error::Conflict("follow-up writer changed"));
            }
            let mut queue = ActorQueueView::from(&fact);
            queue.note = None;
            queue.turn_id = visible_turn_in(c, actor, &fact, accepted)?;
            Ok(queue)
        })
    }

    /// Copy an unstarted local composer delivery, retaining both original
    /// receipts for a lost reply. No browser registration or native edit grant.
    pub fn copy_composer_delivery(&self, id: &str, revision: u64, request: &str) -> Result<String> {
        self.copy_delivery(id, revision, Some(request))
    }

    /// Require explicit copy confirmation at the client before retirement.
    pub fn retire_composer_delivery(&self, id: &str, revision: u64, request: &str) -> Result<()> {
        self.retire_unstarted_followup(id, revision, DeliveryProof::Composer(request), |_, _| ())
    }

    /// Close the original witnessed delivery without starting another Turn.
    pub fn reconcile_composer_delivery(
        &self,
        id: &str,
        revision: u64,
        request: &str,
    ) -> Result<crate::InputExecution> {
        self.reconcile_followup(id, revision, DeliveryProof::Composer(request))
    }

    /// Close only a proven missed settlement at the current Accepted revision.
    /// The web receipt belongs to the predecessor, not the queued Run.
    pub fn reconcile_web_followup(&self, id: &str, revision: u64) -> Result<crate::InputExecution> {
        self.reconcile_followup(id, revision, DeliveryProof::Web)
    }

    /// Copy a proven unstarted delivery as literal draft text. A lost reply
    /// leaves both receipts and the encrypted original intact.
    pub fn recover_web_followup(&self, id: &str, revision: u64) -> Result<String> {
        self.copy_delivery(id, revision, None)
    }

    fn copy_delivery(&self, id: &str, revision: u64, request: Option<&str>) -> Result<String> {
        self.read_web_queue(|store, c, agent, editor| {
            let original = match request {
                Some(key) => composer_in(c, self.actor(), agent, id, key)?,
                None => registered_in(c, self.actor(), agent, id)?,
            };
            let (fact, _) = self_followup_in(c, agent, id, revision, Some(original.after))?;
            editor.require_unstarted_in(c, &original, &fact)?;
            read_text(store, &fact)
        })
    }

    /// Only after the user confirms keeping a copy. Reprove pre-Run custody
    /// and inspect the exact delivery without admitting its successor.
    pub fn retire_web_followup(&self, id: &str, revision: u64) -> Result<()> {
        self.retire_unstarted_followup(id, revision, DeliveryProof::Web, |_, _| ())
    }

    /// Explicit owner preview, not a claim or a transfer out of custody.
    pub fn web_followup_text(&self, id: &str, revision: u64) -> Result<String> {
        self.read_web_queue(|store, c, agent, editor| {
            let (fact, _) = pending_followup_in(c, agent, id, revision, Some(self.actor()))?;
            if fact.request.writer_epoch != editor.epoch {
                return Err(Error::Conflict("pending Input writer changed"));
            }
            read_text(store, &fact)
        })
    }

    pub fn edit_web_followup(&self, id: &str, revision: u64, text: &str) -> Result<()> {
        self.edit_followup(id, revision, Editor::Web, text)
    }

    pub fn move_web_followup(
        &self,
        id: &str,
        revision: u64,
        anchor: &str,
        anchor_revision: u64,
        before: bool,
    ) -> Result<()> {
        self.move_followup(id, revision, Editor::Web, anchor, anchor_revision, before)
    }

    pub fn discard_web_followup(&self, id: &str, revision: u64) -> Result<()> {
        self.discard_followup(PendingOp::Editor(id), revision, Editor::Web)
    }
}
