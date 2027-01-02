//! Shared operation identity; outcomes remain in the original Input receipts.

use super::{canonical_target, operation_request_id, HostOperation, HostOperationKind, Locator};
use crate::{
    agent_input_plan, agent_owner, user_for_principal, AgentInputMutationOperation,
    AgentInputMutationReceipt, AgentPermission, Error, PrincipalId, Result, SessionStore,
};
use rusqlite::Connection;

fn kind(operation: AgentInputMutationOperation) -> HostOperationKind {
    match operation {
        AgentInputMutationOperation::Add => HostOperationKind::InputsAdd,
        AgentInputMutationOperation::Edit => HostOperationKind::InputsEdit,
        AgentInputMutationOperation::Delete => HostOperationKind::InputsDelete,
        AgentInputMutationOperation::Send => HostOperationKind::InputsSend,
    }
}

pub(super) fn receipt_in(
    connection: &Connection,
    agent_ref: &str,
    locator: &Locator,
) -> Result<AgentInputMutationReceipt> {
    receipt_and_result_in(connection, agent_ref, locator).map(|(receipt, _)| receipt)
}

pub(super) fn receipt_and_result_in(
    connection: &Connection,
    agent_ref: &str,
    locator: &Locator,
) -> Result<(AgentInputMutationReceipt, serde_json::Value)> {
    let operation = match locator.kind {
        HostOperationKind::InputsAdd => AgentInputMutationOperation::Add,
        HostOperationKind::InputsEdit => AgentInputMutationOperation::Edit,
        HostOperationKind::InputsDelete => AgentInputMutationOperation::Delete,
        HostOperationKind::InputsSend => AgentInputMutationOperation::Send,
        _ => return Err(Error::Storage("host locator is not an Input mutation")),
    };
    agent_input_plan::host_mutation_receipt_in(
        connection,
        &locator.caller_user,
        &locator.request_id,
        agent_ref,
        operation,
        &locator.fingerprint,
        &locator.target_session,
        &locator.target_branch,
    )
}

pub(crate) struct HostInputOperation(HostOperation);

impl HostInputOperation {
    fn self_operation_in(
        c: &Connection,
        actor: &PrincipalId,
        agent: agent_owner::AgentKey<'_>,
        reference: &str,
        key: &str,
        kind: HostOperationKind,
    ) -> Result<Locator> {
        let denied = || Error::Denied("expected the owner's original self-sent Input");
        let (_, locator) = super::origin_locator_in(c, actor, reference, key)?
            .filter(|(session, l)| {
                session == agent.session
                    && l.origin_branch == agent.branch
                    && l.target_session == agent.session
                    && l.target_branch == agent.branch
                    && l.kind == kind
            })
            .ok_or_else(denied)?;
        let original: String = crate::db(c.query_row(
            "SELECT actor FROM audit WHERE session_id=?1 AND action=?2
                 AND json_extract(data_json,'$.request_id')=?3",
            rusqlite::params![agent.session, super::ACTION, locator.request_id],
            |row| row.get(0),
        ))?;
        if original != actor.as_str() {
            return Err(denied());
        }
        Ok(locator)
    }

    // Native commands name both operations. A standalone SDK Send may
    // publish one item from a larger Add, with no corresponding Add key.
    fn self_send_in(
        c: &Connection,
        actor: &PrincipalId,
        agent: agent_owner::AgentKey<'_>,
        add_key: Option<&str>,
        send_key: &str,
        intent: &crate::AgentInputIntent,
    ) -> Result<AgentInputMutationReceipt> {
        let reference = agent_owner::canonical_ref(c, agent)?;
        let locate =
            |key: &str, kind| Self::self_operation_in(c, actor, agent, &reference, key, kind);
        let send = locate(send_key, HostOperationKind::InputsSend)?;
        let (sent, result) = receipt_and_result_in(c, &reference, &send)?;
        let item = &result["sent"][0];
        if sent.state != crate::AgentInputMutationState::Applied || sent.input_ids.len() != 1 {
            return Err(Error::Conflict("expected one published Input"));
        }
        if item["creator"] != send.caller_user
            || item["last_editor"] != send.caller_user
            || item["intent"] != serde_json::json!(intent)
        {
            return Err(Error::Denied(
                "expected the owner's original self-sent Input",
            ));
        }
        if let Some(key) = add_key {
            let add = locate(key, HostOperationKind::InputsAdd)?;
            let added = receipt_in(c, &reference, &add)?;
            if added.input_ids != sent.input_ids
                || added.resulting_revision >= sent.resulting_revision
            {
                return Err(Error::Denied("Input Add and Send do not match"));
            }
        }
        Ok(sent)
    }

    /// Resolve only the original self-Send. Observation must not construct a
    /// PublishedFollowup or refresh the revision authorized for execution.
    pub(crate) fn self_followup_id_in(
        c: &Connection,
        actor: &PrincipalId,
        agent: agent_owner::AgentKey<'_>,
        add_key: Option<&str>,
        send_key: &str,
    ) -> Result<String> {
        let sent = Self::self_send_in(
            c,
            actor,
            agent,
            add_key,
            send_key,
            &crate::AgentInputIntent::Followup { after: None },
        )?;
        Ok(agent_input_plan::runtime_request_id(
            &sent.request_id,
            &sent.agent_ref,
            &sent.input_ids[0],
            "followup",
        ))
    }

    /// The owner must have added, last edited and published this single
    /// control from this Agent to itself. Never trust a caller-built receipt.
    pub(crate) fn self_control_in(
        c: &Connection,
        actor: &PrincipalId,
        agent: agent_owner::AgentKey<'_>,
        add_key: &str,
        send_key: &str,
        intent: &crate::AgentInputIntent,
    ) -> Result<(u64, String)> {
        Self::self_send_in(c, actor, agent, Some(add_key), send_key, intent)?
            .control_request(intent)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn prepare(
        store: &SessionStore,
        connection: &Connection,
        caller: &PrincipalId,
        origin_ref: &str,
        agent_ref: &str,
        key: &str,
        operation: AgentInputMutationOperation,
        fingerprint: String,
    ) -> Result<Self> {
        canonical_target(origin_ref, false)?;
        canonical_target(agent_ref, false)?;
        let (origin_session, origin_branch) = agent_owner::key_for_ref(connection, origin_ref)?;
        let (target_session, target_branch) = agent_owner::key_for_ref(connection, agent_ref)?;
        let caller_user = user_for_principal(connection, caller)?
            .ok_or(Error::Denied("host operation caller is unavailable"))?;
        let request_id = operation_request_id(&caller_user, &origin_session, &origin_branch, key)?;
        let value = Self(HostOperation {
            store: store.clone(),
            caller: caller.clone(),
            origin_session,
            agent_ref: agent_ref.to_owned(),
            expected_rev: None,
            paired: None,
            locator: Locator {
                version: 1,
                caller_user,
                origin_branch,
                request_id,
                fingerprint,
                kind: kind(operation),
                target_session,
                target_branch,
                creation: None,
            },
        });
        value.authorize_in(store, caller, connection)?;
        Ok(value)
    }

    pub(crate) fn request_id(&self) -> &str {
        &self.0.locator.request_id
    }

    pub(crate) fn fingerprint(&self) -> &str {
        &self.0.locator.fingerprint
    }

    pub(crate) fn authorize_in(
        &self,
        store: &SessionStore,
        caller: &PrincipalId,
        connection: &Connection,
    ) -> Result<()> {
        self.0.require_store(store)?;
        if user_for_principal(connection, caller)?.as_deref()
            != Some(self.0.locator.caller_user.as_str())
        {
            return Err(Error::Denied(
                "Input mutation caller differs from its preparation",
            ));
        }
        self.0.authorize_in(connection, AgentPermission::View)
    }

    /// Reuse the common cross-method locator; never adopt an unscoped receipt.
    pub(crate) fn check_in(
        &self,
        store: &SessionStore,
        caller: &PrincipalId,
        connection: &Connection,
    ) -> Result<()> {
        self.authorize_in(store, caller, connection)?;
        if self.0.exists_in(connection)? {
            receipt_in(connection, &self.0.agent_ref, &self.0.locator)?;
        } else if agent_input_plan::has_mutation_receipt_in(
            connection,
            &self.0.locator.caller_user,
            self.request_id(),
        )? {
            return Err(Error::Conflict(
                "Input request identity has unscoped original custody",
            ));
        }
        Ok(())
    }

    /// Commit alongside the original mutation's first durable custody.
    pub(crate) fn record_in(
        &self,
        store: &SessionStore,
        caller: &PrincipalId,
        connection: &Connection,
    ) -> Result<()> {
        self.authorize_in(store, caller, connection)?;
        if self.0.exists_in(connection)? {
            return Err(Error::Conflict(
                "host operation already has original custody",
            ));
        }
        self.0.record_in(connection)
    }

    pub(crate) fn receipt_in(
        &self,
        store: &SessionStore,
        caller: &PrincipalId,
        connection: &Connection,
    ) -> Result<AgentInputMutationReceipt> {
        self.authorize_in(store, caller, connection)?;
        self.require_recorded_in(connection)?;
        receipt_in(connection, &self.0.agent_ref, &self.0.locator)
    }

    /// Match original custody only. This does not authorize a read or a new Send.
    pub(crate) fn require_recorded_in(&self, connection: &Connection) -> Result<()> {
        if !self.0.exists_in(connection)? {
            return Err(Error::Storage(
                "Input mutation lost its original host locator",
            ));
        }
        Ok(())
    }
}
