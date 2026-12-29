//! Exact encrypted Followup published by a caller's original staged Send.
use super::{authorized_target_ref, inputs, origin_locator_in, HostOperation, HostOperationKind};
use crate::{
    actor_queue, agent_input_plan, db, ActorQueueFact, ActorQueueView, AgentInputIntent,
    AgentInputMutationState, AgentPermission, QueueState, SessionStore,
};
use aw_agent_core::{Error, PrincipalId, Result};
use rusqlite::Connection;

/// A staged Send and its original encrypted Queue entry in the recipient’s mailbox.
pub struct PublishedFollowup {
    operation: HostOperation,
    original: ActorQueueFact,
    queue: ActorQueueView,
    execution: Option<(crate::TurnStatus, crate::TurnAttachment)>,
    after: Option<u64>,
    generation: u64,
    access: [u8; 32],
    requires_manage: bool,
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
        if self.requires_manage {
            op.authorize_in(connection, AgentPermission::Manage)?;
        }
        Ok(())
    }

    pub(crate) fn require_original(&self, pending: &ActorQueueFact) -> Result<()> {
        if pending != &self.original {
            return Err(Error::Conflict("original published Followup was edited"));
        }
        Ok(())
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
        let (receipt, result) = inputs::receipt_and_result_in(&tx, &agent_ref, &locator)?;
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
        let requires_manage = creator != locator.caller_user;
        let intent: AgentInputIntent = serde_json::from_value(item["intent"].clone())
            .map_err(|_| Error::Storage("invalid staged Send intent"))?;
        let AgentInputIntent::Followup { after } = intent else {
            return Ok(None);
        };
        let queue_id =
            agent_input_plan::runtime_request_id(&locator.request_id, &agent_ref, id, "followup");
        let actor_queue::QueueCustody {
            original,
            current: latest,
            ..
        } = actor_queue::custody_in(
            &tx,
            &locator.target_session,
            &locator.target_branch,
            &queue_id,
        )?;
        if original.request.sender != agent_input_plan::sender_token(&locator.caller_user) {
            return Err(Error::Storage(
                "original Followup sender differs from staged Send",
            ));
        }
        let mut queue = ActorQueueView::from(&latest);
        let mut execution = None;
        queue.turn_id = None;
        if matches!(latest.state, QueueState::Accepted | QueueState::Settled)
            && original.request == latest.request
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
            original,
            queue,
            execution,
            after,
            access,
            generation,
            requires_manage,
        }))
    }
}
