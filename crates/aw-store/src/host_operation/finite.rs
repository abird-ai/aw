//! A finite mutation has one keyed claim. Prove its exact original publication
//! and keep the current writer, Store ACL and disclosure fenced across handoff.
use super::*;
use aw_control::{
    AgentRef, Disposition, FiniteRef, OperationKey, OperationReceipt, OperationRef, TurnRef,
};
use rusqlite::{Transaction, TransactionBehavior};

pub(super) fn target<'a>(locator: &'a Locator, caller: &PrincipalId) -> Result<&'a FiniteRef> {
    let origin = match &locator.kind {
        HostOperationKind::FiniteCancel(origin) if !origin.target.is_node() => origin.as_ref(),
        HostOperationKind::FiniteSend(send) => &send.owner,
        HostOperationKind::FiniteAck(ack) if ack.owner.target.is_node() => &ack.owner,
        _ => return Err(Error::Storage("invalid finite operation target")),
    };
    if &origin.actor != caller {
        return Err(Error::Denied(
            "finite operation requires its original caller",
        ));
    }
    Ok(&origin.target)
}

pub(super) fn authorize_receipt(
    c: &Connection,
    caller: &PrincipalId,
    origin_session: &str,
    locator: &Locator,
) -> Result<[u8; 32]> {
    if locator.target_session != origin_session || locator.target_branch != locator.origin_branch {
        return Err(Error::Storage(
            "finite operation escaped its original Agent",
        ));
    }
    let owner = agent_owner::AgentKey::new(&locator.target_session, &locator.target_branch);
    turn_disclosure(c, caller, owner, target(locator, caller)?)
}

fn turn_disclosure(
    c: &Connection,
    caller: &PrincipalId,
    owner: agent_owner::AgentKey<'_>,
    reference: &FiniteRef,
) -> Result<[u8; 32]> {
    let turn = TurnRef::new(reference.parent_turn_ref())
        .map_err(|_| Error::Storage("invalid stored finite Job parent"))?;
    if turn.agent_ref() != agent_owner::canonical_ref(c, owner)? {
        return Err(Error::Storage("finite Job parent differs from its locator"));
    }
    let (local, generation) =
        crate::history_owner::turn_children_origin(c, caller, owner, turn.turn_id(), &|| Ok(()))?;
    if !local {
        return Err(Error::Denied("finite operation requires its original Turn"));
    }
    Ok(generation)
}

/// Captured View and Control of one exact finite target in the original Store.
#[derive(PartialEq, Eq)]
pub struct FiniteControlAuthority {
    caller: PrincipalId,
    reference: FiniteRef,
    scope: StoreScope,
    control: [u8; 32],
    disclosure: [u8; 32],
}

pub type FiniteSendAuthority = FiniteControlAuthority;

impl SessionStore {
    pub fn finite_send_authority(
        &self,
        caller: &PrincipalId,
        origin: &str,
        reference: &FiniteRef,
    ) -> Result<FiniteSendAuthority> {
        self.finite_control_authority(caller, origin, reference)
    }

    fn finite_control_authority(
        &self,
        caller: &PrincipalId,
        origin: &str,
        reference: &FiniteRef,
    ) -> Result<FiniteControlAuthority> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let (session, branch) = finite_owner(&tx, origin, reference)?;
        FiniteControlAuthority::capture(
            &tx,
            caller,
            agent_owner::AgentKey::new(&session, &branch),
            reference,
        )
    }

    pub fn finite_output_authority(
        &self,
        caller: &PrincipalId,
        origin: &str,
        node: &FiniteRef,
    ) -> Result<FiniteControlAuthority> {
        if !node.is_node() {
            return Err(Error::Protocol(
                "consumer output requires an exact finite Node",
            ));
        }
        self.finite_control_authority(caller, origin, node)
    }

    /// Final delivery of one fitted page under current Store authority. The native
    /// owner retains the bytes and delivery watermark; this callback cannot re-enter SQLite.
    #[allow(clippy::too_many_arguments)]
    pub fn with_finite_output_consumer<T>(
        &self,
        caller: &PrincipalId,
        origin: &str,
        node: &FiniteRef,
        epoch: u64,
        generation: &str,
        authority: FiniteControlAuthority,
        deliver: impl FnOnce([u8; 32]) -> Result<T>,
    ) -> Result<T> {
        if !node.is_node() {
            return Err(Error::Protocol(
                "consumer output requires an exact finite Node",
            ));
        }
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (session, branch) = finite_owner(&tx, origin, node)?;
        let owner = agent_owner::AgentKey::new(&session, &branch);
        let current = FiniteControlAuthority::capture(&tx, caller, owner, node)?;
        if current != authority {
            return Err(Error::Denied("original finite delivery authority changed"));
        }
        crate::workspace_writer::verify_writer_epoch_for_session(&tx, &session, epoch)?;
        verify_publication(&tx, caller, owner, node, epoch, generation)?;
        let user =
            user_for_principal(&tx, caller)?.ok_or(Error::Denied("finite consumer unavailable"))?;
        deliver(consumer_scope(
            &current.scope,
            caller,
            &user,
            &session,
            &branch,
        ))
    }
}

fn finite_owner(c: &Connection, origin: &str, reference: &FiniteRef) -> Result<(String, String)> {
    if origin != reference.agent_ref() {
        return Err(Error::Denied(
            "finite operation requires its original Agent",
        ));
    }
    agent_owner::key_for_ref(c, origin)
}

impl FiniteControlAuthority {
    fn capture(
        c: &Connection,
        caller: &PrincipalId,
        owner: agent_owner::AgentKey<'_>,
        reference: &FiniteRef,
    ) -> Result<Self> {
        Ok(Self {
            caller: caller.clone(),
            reference: reference.clone(),
            scope: StoreScope::load(c)?,
            control: agent_owner::authorize_permission(c, caller, owner, AgentPermission::Control)?
                .access_generation,
            disclosure: turn_disclosure(c, caller, owner, reference)?,
        })
    }
}

pub(super) fn outcome_in<T: serde::de::DeserializeOwned>(
    c: &Connection,
    locator: &Locator,
    action: &str,
) -> Result<Option<T>> {
    let mut query = db(c.prepare_cached(
        "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2
            AND json_extract(data_json,'$.request_id')=?3 ORDER BY seq LIMIT 2",
    ))?;
    let mut rows = db(query.query(params![locator.target_session, action, locator.request_id]))?;
    let Some(row) = db(rows.next())? else {
        return Ok(None);
    };
    let value = crate::decode(&db(row.get::<_, String>(0))?)?;
    if db(rows.next())?.is_some() {
        return Err(Error::Storage("duplicate finite operation outcome"));
    }
    Ok(Some(value))
}

pub(super) fn record_outcome(
    c: &Connection,
    op: &HostOperation,
    action: &str,
    outcome: serde_json::Value,
) -> Result<()> {
    audit_with_security_metadata(
        c,
        &op.locator.target_session,
        &op.caller,
        action,
        outcome,
        Some(serde_json::json!({"request_id": op.locator.request_id})),
    )
}

pub(super) struct FiniteFence {
    writer_epoch: u64,
    generation: String,
    scope: StoreScope,
    control_generation: [u8; 32],
    prior_disclosure: Option<[u8; 32]>,
}

pub(super) enum Handoff<T> {
    Accepted(T),
    Refused(Option<Error>), // withhold even the refusal if current View was lost
}

impl FiniteFence {
    pub(super) fn claim_in(
        tx: &Transaction<'_>,
        op: &HostOperation,
        epoch: u64,
        generation: &str,
        admitted: Option<FiniteControlAuthority>,
    ) -> Result<Self> {
        let disclosure = authorize_receipt(tx, &op.caller, &op.origin_session, &op.locator)?;
        crate::workspace_writer::verify_writer_epoch_for_session(
            tx,
            &op.locator.target_session,
            epoch,
        )?;
        let control_generation = Self::control_generation(tx, op, epoch, generation)?;
        let scope = StoreScope::load(tx)?;
        if let Some(prior) = &admitted {
            if prior.caller != op.caller
                || &prior.reference != target(&op.locator, &op.caller)?
                || prior.scope != scope
                || prior.control != control_generation
                || prior.disclosure != disclosure
            {
                return Err(Error::Denied("original finite operation authority changed"));
            }
        }
        op.record_in(tx)?;
        Ok(Self {
            writer_epoch: epoch,
            generation: generation.to_owned(),
            scope,
            control_generation,
            prior_disclosure: admitted.map(|prior| prior.disclosure),
        })
    }

    fn control_generation(
        tx: &Transaction<'_>,
        op: &HostOperation,
        epoch: u64,
        generation: &str,
    ) -> Result<[u8; 32]> {
        let locator = &op.locator;
        let owner = agent_owner::AgentKey::new(&locator.target_session, &locator.target_branch);
        let access =
            agent_owner::authorize_permission(tx, &op.caller, owner, AgentPermission::Control)?;
        verify_publication(
            tx,
            &op.caller,
            owner,
            target(locator, &op.caller)?,
            epoch,
            generation,
        )?;
        Ok(access.access_generation)
    }

    pub(super) fn output_consumer(&self, op: &HostOperation) -> [u8; 32] {
        consumer_scope(
            &self.scope,
            &op.caller,
            &op.locator.caller_user,
            &op.origin_session,
            &op.locator.origin_branch,
        )
    }

    /// A retired writer cannot append a new outcome. The prior locator survives.
    pub(super) fn check_custody(&self, tx: &Transaction<'_>, op: &HostOperation) -> Result<()> {
        if self.scope != StoreScope::load(tx)? || !op.exists_in(tx)? {
            return Err(Error::Conflict(
                "original finite operation claim is unavailable",
            ));
        }
        crate::workspace_writer::verify_writer_epoch_for_session(
            tx,
            &op.locator.target_session,
            self.writer_epoch,
        )?;
        if user_for_principal(tx, &op.caller)?.as_deref() != Some(&op.locator.caller_user) {
            return Err(Error::Denied("original finite operation caller changed"));
        }
        Ok(())
    }

    /// Enter only the synchronous original-owner effect under this IMMEDIATE
    /// transaction. Post-dispatch uncertainty must be returned as Transport.
    pub(super) fn handoff<T>(
        &self,
        tx: &Transaction<'_>,
        op: &HostOperation,
        apply: impl FnOnce() -> Result<T>,
    ) -> Result<Handoff<T>> {
        self.check_custody(tx, op)?;
        match authorize_receipt(tx, &op.caller, &op.origin_session, &op.locator) {
            Ok(current) if self.prior_disclosure.is_some_and(|prior| prior != current) => {
                return Ok(Handoff::Refused(None))
            }
            Ok(_) => (),
            Err(error @ (Error::Denied(_) | Error::Conflict(_))) => {
                return Ok(Handoff::Refused(Some(error)))
            }
            Err(error) => return Err(error),
        }
        let result = Self::control_generation(tx, op, self.writer_epoch, &self.generation)
            .and_then(|generation| {
                if generation != self.control_generation {
                    return Err(Error::Denied("original finite operation authority changed"));
                }
                apply()
            });
        match result {
            Ok(value) => Ok(Handoff::Accepted(value)),
            Err(
                Error::Denied(_) | Error::Conflict(_) | Error::BeforeDispatch(_) | Error::Cancelled,
            ) => Ok(Handoff::Refused(None)),
            Err(error) => Err(error),
        }
    }
}

fn verify_publication(
    tx: &Transaction<'_>,
    caller: &PrincipalId,
    owner: agent_owner::AgentKey<'_>,
    reference: &FiniteRef,
    epoch: u64,
    generation: &str,
) -> Result<()> {
    let binding = crate::agent_binding_unchecked(tx, owner.session, owner.branch)?;
    let (publication, _) = crate::job_exposure::original_publication(
        tx,
        caller.as_str(),
        &binding,
        generation,
        reference.root_ref(),
    )?;
    if publication.writer_epoch != epoch {
        return Err(Error::Conflict("original finite Job writer changed"));
    }
    Ok(())
}

// Transport, request, operation key, Node and grant generation do not identify
// the consumer. The original manager binds this scope to its own Job binding.
fn consumer_scope(
    scope: &StoreScope,
    caller: &PrincipalId,
    user: &str,
    session: &str,
    branch: &str,
) -> [u8; 32] {
    digest_parts(
        b"aw-portable-output-consumer-v1\0",
        &[
            scope.id().as_str().as_bytes(),
            &scope.restore_generation().to_be_bytes(),
            caller.as_str().as_bytes(),
            user.as_bytes(),
            session.as_bytes(),
            branch.as_bytes(),
        ],
    )
    .into()
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum MutationOutcome<T> {
    Failed,
    Applied(T),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredOutcome<T> {
    request_id: String,
    outcome: MutationOutcome<T>,
}

pub(super) fn mutation_outcome<T: serde::de::DeserializeOwned>(
    c: &Connection,
    locator: &Locator,
    action: &str,
) -> Result<Option<MutationOutcome<T>>> {
    let row = outcome_in::<StoredOutcome<T>>(c, locator, action)?;
    if row
        .as_ref()
        .is_some_and(|row| row.request_id != locator.request_id)
    {
        return Err(Error::Storage("finite outcome differs from its locator"));
    }
    Ok(row.map(|r| r.outcome))
}

pub(super) fn project<T, V>(
    target: &FiniteRef,
    key: &OperationKey,
    outcome: Option<MutationOutcome<T>>,
    value: impl FnOnce(T) -> Result<V>,
) -> Result<OperationReceipt<V>> {
    let (disposition, value) = match outcome {
        None => (Disposition::Unknown, None),
        Some(MutationOutcome::Failed) => (Disposition::Failed, None),
        Some(MutationOutcome::Applied(fact)) => (Disposition::Applied, Some(value(fact)?)),
    };
    Ok(OperationReceipt {
        operation_ref: OperationRef {
            origin_agent_ref: AgentRef::new(target.agent_ref())
                .map_err(|_| Error::Storage("invalid original finite Agent"))?,
            operation_key: key.clone(),
        },
        disposition,
        value,
        execution_ref: None,
        observation: None,
    })
}

pub(super) fn record_mutation<T: Serialize>(
    tx: &Transaction<'_>,
    op: &HostOperation,
    action: &str,
    outcome: &MutationOutcome<T>,
) -> Result<()> {
    record_outcome(
        tx,
        op,
        action,
        serde_json::json!({"request_id":op.locator.request_id,"outcome":outcome}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Send receipts written before ACK shared the same keyed fact envelope.
    #[test]
    fn published_process_input_outcomes_keep_their_storage_format() {
        for outcome in [
            serde_json::json!({"applied": 41}),
            serde_json::json!("failed"),
        ] {
            let row = serde_json::json!({"request_id":"ho_original", "outcome":outcome});
            let stored: StoredOutcome<u64> = serde_json::from_value(row).unwrap();
            assert_eq!(stored.request_id, "ho_original");
            assert_eq!(serde_json::to_value(stored.outcome).unwrap(), outcome);
        }
    }
}
