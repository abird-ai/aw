//! Exact encrypted Followup custody. Replaying a Send never selects an edit.
use super::{
    authorized_target_ref, inputs, locator_in, origin_locator_in, HostOperation, HostOperationKind,
    Locator,
};
use crate::{
    actor_queue, agent_input_plan, agent_owner, db, ActorQueueFact, ActorQueueView,
    AgentInputIntent, AgentInputMutationState, AgentPermission, BranchInfo, QueueState,
    SessionStore,
};
use aw_agent_core::{Agent, Error, InvocationIdentity, PrincipalId, Result, TurnJournal};
use rusqlite::Connection;

enum Selection {
    Original { requires_manage: bool },
    Pending { branch: BranchInfo, turn: u64 },
}

/// A staged Send and the exact encrypted Queue fact authorized for claim.
/// The public view can be newer than the claimable fact of a keyed Send.
pub struct PublishedFollowup {
    operation: HostOperation,
    selection: Selection,
    expected: ActorQueueFact,
    queue: ActorQueueView,
    execution: Option<(crate::TurnStatus, crate::TurnAttachment)>,
    after: Option<u64>,
    generation: u64,
    access: [u8; 32],
}

impl PublishedFollowup {
    pub fn agent_ref(&self) -> &str {
        &self.operation.agent_ref
    }

    /// The Turn is present only when this exact Queue Input acquired its native Run.
    pub fn queue(&self) -> &ActorQueueView {
        &self.queue
    }

    /// Independent of custody. A settled delivery may have failed or been
    /// cancelled; a retained answer may still conflict with the active branch.
    pub fn execution(&self) -> Option<(crate::TurnStatus, crate::TurnAttachment)> {
        self.execution
    }

    pub fn after(&self) -> Option<u64> {
        self.after
    }

    /// True only for an explicit selection of this exact current revision.
    /// A lookup by the original Send key never confirms replacement text.
    pub fn revision_selected(&self) -> bool {
        matches!(self.selection, Selection::Pending { .. })
    }

    pub(crate) fn require_receiver(
        &self,
        store: &SessionStore,
        connection: &Connection,
        owner: &PrincipalId,
        session: &str,
        branch: &str,
        generation: u64,
    ) -> Result<()> {
        let op = &self.operation;
        op.require_store(store)?;
        if session != op.locator.target_session
            || branch != op.locator.target_branch
            || generation != self.generation
            || !crate::principal_is_session_owner(connection, session, owner)?
            || !op.exists_in(connection)?
            || op.authorize_generation_in(connection, AgentPermission::Submit)? != self.access
        {
            return Err(Error::Denied(
                "published Followup receiver or authority changed",
            ));
        }
        match &self.selection {
            Selection::Original {
                requires_manage: true,
            } => {
                op.authorize_in(connection, AgentPermission::Manage)?;
            }
            Selection::Original { .. } => {}
            Selection::Pending { branch, turn } => {
                if owner != &op.caller {
                    return Err(Error::Denied(
                        "pending Followup requires its original owner",
                    ));
                }
                op.require_revision_in(connection)?;
                let next = pending_turn_in(connection, owner, branch)?;
                if self.after.is_some() {
                    op.authorize_in(connection, AgentPermission::Manage)?;
                    crate::context::authorize_tree(connection, session, owner)?;
                    crate::history_owner::source::require_private_audience(
                        connection,
                        session,
                        &crate::session_owner_user(connection, session)?,
                    )?;
                }
                let (current, send) = actor_queue::pending_followup_in(
                    connection,
                    agent_owner::AgentKey::new(&branch.session_id, &branch.id),
                    &self.queue.request_id,
                    self.queue.revision,
                    self.after.map(|_| owner),
                )?;
                if send != op.locator.request_id || current != self.expected || next != *turn {
                    return Err(Error::Conflict("pending Followup or next Turn changed"));
                }
            }
        }
        Ok(())
    }

    // The mailbox must select the exact fact captured by this authorization,
    // not just the same ID, priority or even identical plaintext.
    pub(crate) fn require_original(&self, pending: &ActorQueueFact) -> Result<()> {
        if pending != &self.expected {
            return Err(Error::Conflict("selected published Followup changed"));
        }
        Ok(())
    }

    /// Inside the claim transaction, after ordinary mailbox selection and before reservation.
    pub(crate) fn require_driver_in(
        &self,
        connection: &Connection,
        agent: &Agent,
        identity: &InvocationIdentity,
        source: Option<&crate::SandboxExecution>,
    ) -> Result<()> {
        let Selection::Pending { branch, .. } = &self.selection else {
            return Ok(());
        };
        if source.is_some()
            || agent.execution_scope().is_some()
            || agent.journal_owner_incarnation().is_none()
            || agent.needs_reconciliation()
            || agent.tool_execution_site() != self.expected.request.recipient_site
            || !agent.execution_binding().is_some_and(|binding| {
                binding.session_id() == branch.session_id
                    && binding.branch_id() == branch.id
                    && binding.canonical_ref() == self.agent_ref()
            })
            || identity.actor != self.operation.caller
            || agent.default_identity()? != *identity
        {
            return Err(Error::Denied(
                "pending Followup requires its current local Agent and model",
            ));
        }
        crate::context::authorize_model_context(connection, &branch.session_id, branch, identity)
    }
}

struct Publication {
    original: ActorQueueFact,
    current: ActorQueueFact,
    after: Option<u64>,
    requires_manage: bool,
}

fn publication_in(
    connection: &Connection,
    agent_ref: &str,
    locator: &Locator,
) -> Result<Option<Publication>> {
    let (receipt, result) = inputs::receipt_and_result_in(connection, agent_ref, locator)?;
    let [id] = receipt.input_ids.as_slice() else {
        return Ok(None);
    };
    if receipt.state != AgentInputMutationState::Applied {
        return Ok(None);
    }
    let item = &result["sent"][0];
    let creator = item["creator"]
        .as_str()
        .ok_or(Error::Storage("staged Send lacks original creator"))?;
    let intent: AgentInputIntent = serde_json::from_value(item["intent"].clone())
        .map_err(|_| Error::Storage("invalid staged Send intent"))?;
    let AgentInputIntent::Followup { after } = intent else {
        return Ok(None);
    };
    let queue_id =
        agent_input_plan::runtime_request_id(&locator.request_id, agent_ref, id, "followup");
    let actor_queue::QueueCustody {
        original, current, ..
    } = actor_queue::custody_in(
        connection,
        &locator.target_session,
        &locator.target_branch,
        &queue_id,
    )?;
    if original.request.sender != agent_input_plan::sender_token(&locator.caller_user) {
        return Err(Error::Storage(
            "original Followup sender differs from staged Send",
        ));
    }
    Ok(Some(Publication {
        original,
        current,
        after,
        requires_manage: creator != locator.caller_user,
    }))
}

// Used both at explicit selection and under the Queue claim's writer lock.
fn pending_turn_in(
    connection: &Connection,
    actor: &PrincipalId,
    branch: &BranchInfo,
) -> Result<u64> {
    let session = crate::session_in(connection, &branch.session_id)?;
    let live = crate::branch_in(connection, &session.id, &branch.id)?;
    if session.owner != *actor
        || live.id != branch.id
        || live.head != branch.head
        || live.revision != branch.revision
        || live.active_run.is_some()
        || crate::context::needs_reconciliation_in(connection, &session)?
    {
        return Err(Error::Conflict(
            "pending Followup requires the current idle branch",
        ));
    }
    let agent = agent_owner::AgentKey::new(&session.id, &branch.id);
    crate::resources::project::require_active_agent_project(connection, agent)?;
    Ok(session.next_turn)
}

impl crate::SessionHandle {
    /// Authorize exactly the displayed pending revision for one foreground claim.
    /// Neither opens the encrypted text nor advances or wakes the mailbox.
    pub fn pending_followup_revision(
        &self,
        id: &str,
        revision: u64,
    ) -> Result<crate::PublishedFollowup> {
        self.select_followup(id, revision, false)
            .map(|(item, _)| item)
    }

    /// Select a private browser publication and its own original web Turn.
    /// Explicit execution still requires that Turn's exact account and grants.
    pub fn web_followup_revision(
        &self,
        id: &str,
        revision: u64,
    ) -> Result<(crate::WebReceipt, PublishedFollowup)> {
        let (item, receipt) = self.select_followup(id, revision, true)?;
        Ok((
            receipt.ok_or(Error::Conflict("browser receipt unavailable"))?,
            item,
        ))
    }

    fn select_followup(
        &self,
        id: &str,
        revision: u64,
        browser: bool,
    ) -> Result<(PublishedFollowup, Option<crate::WebReceipt>)> {
        if revision == 0 || !crate::is_sha256_id(id, "hi_") {
            return Err(Error::Denied(
                "expected a published Followup ID and revision",
            ));
        }
        let store = self.store();
        let branch = self.branch()?;
        let agent = agent_owner::AgentKey::new(self.session_id(), &branch.id);
        let caller = self.actor();
        let mut connection = store.connection()?;
        crate::coordination::require_journal_owner(
            connection.process.as_ref(),
            self.owner_incarnation(),
        )?;
        let generation = connection
            .process
            .as_ref()
            .ok_or(Error::Denied(
                "pending Followup requires persistent Queue custody",
            ))?
            .store_generation;
        let tx = db(connection.transaction())?;
        actor_queue::require_metadata_owner_in(&tx, caller, agent.session)?;
        agent_owner::authorize_permission(&tx, caller, agent, AgentPermission::View)?;
        let receipt = if browser {
            self.require_web_editor_in(&tx, &branch)?;
            let original = actor_queue::web::registered_in(&tx, caller, agent, id)?;
            let receipt =
                SessionStore::authorized_web_receipt_in(&tx, caller, &original.request, None)?
                    .filter(|r| {
                        r.turn_id == Some(original.after)
                            && r.session_id == agent.session
                            && r.branch_id == agent.branch
                            && r.input_id.is_some()
                    })
                    .ok_or(Error::Conflict("original browser receipt changed"))?;
            Some(receipt)
        } else {
            None
        };
        let (expected, send) =
            actor_queue::pending_followup_in(&tx, agent, id, revision, browser.then_some(caller))?;
        let locator = locator_in(&tx, agent.session, &send)?
            .filter(|l| {
                l.kind == HostOperationKind::InputsSend
                    && l.origin_branch == agent.branch
                    && l.target_session == agent.session
                    && l.target_branch == agent.branch
            })
            .ok_or(Error::Denied("no self-sent Followup on this Agent"))?;
        let operation = HostOperation {
            store: store.clone(),
            caller: caller.clone(),
            origin_session: agent.session.to_owned(),
            agent_ref: agent_owner::canonical_ref(&tx, agent)?,
            expected_rev: Some(agent_owner::revision(&tx, agent)?),
            paired: None,
            locator,
        };
        let access = operation.authorize_generation_in(&tx, AgentPermission::Submit)?;
        let turn = pending_turn_in(&tx, caller, &branch)?;
        crate::workspace_writer::verify_writer_epoch_for_session(
            &tx,
            agent.session,
            expected.request.writer_epoch,
        )?;
        agent_owner::require_future_admission(&tx, agent)?;
        crate::model_agent_pause::require_future_admission(&tx, agent.session, agent.branch)?;
        db(tx.commit())?;
        Ok((
            PublishedFollowup {
                operation,
                selection: Selection::Pending { branch, turn },
                queue: ActorQueueView::from(&expected),
                expected,
                execution: None,
                after: receipt.as_ref().and_then(|r| r.turn_id),
                access,
                generation,
            },
            receipt,
        ))
    }
}

impl SessionStore {
    /// Resolve the original caller, origin and singleton Send to its own Queue publication.
    /// This read neither opens the encrypted text nor wakes the recipient.
    pub fn published_followup(
        &self,
        caller: &PrincipalId,
        origin: &str,
        key: &str,
    ) -> Result<Option<PublishedFollowup>> {
        let mut connection = self.connection()?;
        let generation = connection.process.as_ref().map(|p| p.store_generation);
        let tx = db(connection.transaction())?;
        let Some((origin_session, locator)) = origin_locator_in(&tx, caller, origin, key)?
            .filter(|(_, l)| l.kind == HostOperationKind::InputsSend)
        else {
            return Ok(None);
        };
        let agent_ref = authorized_target_ref(&tx, caller, &locator)?;
        let Some(Publication {
            original,
            current: latest,
            after,
            requires_manage,
            ..
        }) = publication_in(&tx, &agent_ref, &locator)?
        else {
            return Ok(None);
        };
        let mut queue = ActorQueueView::from(&latest);
        let mut execution = None;
        queue.turn_id = None;
        // A move advances Pending without changing the request or ciphertext.
        // Only 1 Pending → 2 Claimed → 3 Accepted → 4 Settled belongs to this key.
        if matches!(
            (latest.state, latest.revision),
            (QueueState::Accepted, 3) | (QueueState::Settled, 4)
        ) && original.request == latest.request
            && original.payload_ref == latest.payload_ref
            && original.payload_sha256 == latest.payload_sha256
        {
            if let Some(turn) = latest.witnessed_turn_in(&tx)? {
                let authority =
                    crate::turn_observation::authorize_read_in(&tx, caller, origin, &agent_ref)?;
                if let Some(run) =
                    crate::turn_observation::metadata_in(&tx, caller, &authority, turn)?
                {
                    queue.turn_id = Some(turn);
                    execution = Some((run.status, run.attachment));
                }
            }
        }
        let operation = HostOperation {
            store: self.clone(),
            caller: caller.clone(),
            origin_session,
            agent_ref,
            expected_rev: None,
            paired: None,
            locator,
        };
        let access = operation.authorize_generation_in(&tx, AgentPermission::View)?;
        let generation = generation.ok_or(Error::Denied(
            "published Followup requires persistent Queue custody",
        ))?;
        db(tx.commit())?;
        Ok(Some(PublishedFollowup {
            operation,
            selection: Selection::Original { requires_manage },
            expected: original,
            queue,
            execution,
            after,
            access,
            generation,
        }))
    }
}
