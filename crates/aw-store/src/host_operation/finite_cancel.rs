//! Durable host key for the original finite owner's cancellation. A committed
//! locator without a final observation is uncertain and can never redispatch.
use super::*;
use aw_control::{CancelReceipt, CancellableJobRef, ControlState, FiniteRef, TurnRef};
use rusqlite::{Transaction, TransactionBehavior};

const OUTCOME: &str = "jobs.finite.cancel.outcome";
const RECEIPT_UNAVAILABLE: Error =
    Error::Transport("finite cancellation result unavailable; inspect the original operation key");

// Short-lived native handoff, consumed immediately without another allocation.
#[allow(clippy::large_enum_variant)]
pub enum FiniteCancelClaim {
    Replay(CancelReceipt),
    Fresh(PreparedFiniteCancel),
}

/// Single-use authority to enter the live owner's synchronous cancellation commit.
pub struct PreparedFiniteCancel {
    operation: HostOperation,
    writer_epoch: u64,
    generation: String,
    scope: StoreScope,
    control_generation: [u8; 32],
}

fn target<'a>(locator: &'a Locator, caller: &PrincipalId) -> Result<&'a FiniteRef> {
    match &locator.kind {
        HostOperationKind::FiniteCancel(origin)
            if &origin.actor == caller && !origin.target.is_node() =>
        {
            Ok(&origin.target)
        }
        _ => Err(Error::Denied("finite cancellation target unavailable")),
    }
}

fn authorize_turn(c: &Connection, caller: &PrincipalId, locator: &Locator) -> Result<()> {
    let reference = target(locator, caller)?;
    let turn = TurnRef::new(reference.parent_turn_ref())
        .map_err(|_| Error::Storage("invalid stored finite Job parent"))?;
    let owner = agent_owner::AgentKey::new(&locator.target_session, &locator.target_branch);
    let agent = agent_owner::canonical_ref(c, owner)?;
    if turn.agent_ref() != agent {
        return Err(Error::Storage(
            "finite cancellation target differs from its locator",
        ));
    }
    if !crate::history_owner::turn_children_origin(c, caller, owner, turn.turn_id(), &|| Ok(()))?.0
    {
        return Err(Error::Denied(
            "finite cancellation requires its original Turn",
        ));
    }
    Ok(())
}

pub(super) fn receipt_in(
    c: &Connection,
    caller: &PrincipalId,
    origin_session: &str,
    locator: &Locator,
) -> Result<CancelReceipt> {
    if locator.target_session != origin_session || locator.target_branch != locator.origin_branch {
        return Err(Error::Storage(
            "finite cancellation escaped its original Agent",
        ));
    }
    authorize_turn(c, caller, locator)?;
    let mut query = db(c.prepare_cached(
        "SELECT data_json FROM audit WHERE session_id=?1 AND action=?2
            AND json_extract(data_json,'$.request_id')=?3 ORDER BY seq LIMIT 2",
    ))?;
    let mut rows = db(query.query(params![locator.target_session, OUTCOME, locator.request_id]))?;
    let target = CancellableJobRef::Finite(target(locator, caller)?.clone());
    let Some(row) = db(rows.next())? else {
        return Ok(CancelReceipt {
            request_id: locator.request_id.clone(),
            target,
            state: ControlState::Unknown,
        });
    };
    let receipt: CancelReceipt = crate::decode(&db(row.get::<_, String>(0))?)?;
    if db(rows.next())?.is_some()
        || receipt.target != target
        || receipt.request_id != locator.request_id
        || !matches!(
            receipt.state,
            ControlState::Applied | ControlState::Rejected
        )
    {
        return Err(Error::Storage(
            "invalid original finite cancellation outcome",
        ));
    }
    Ok(receipt)
}

impl SessionStore {
    fn finite_cancel_operation(
        &self,
        tx: &Transaction<'_>,
        caller: &PrincipalId,
        origin: &str,
        key: &str,
        reference: &FiniteRef,
        expected_revision: Option<u64>,
    ) -> Result<HostOperation> {
        if expected_revision == Some(0) {
            return Err(Error::Protocol("finite Job revision must be positive"));
        }
        let turn = TurnRef::new(reference.parent_turn_ref())
            .map_err(|_| Error::Protocol("invalid finite Job parent"))?;
        if reference.is_node() || origin != turn.agent_ref() {
            return Err(Error::Denied(
                "finite cancellation requires the original Agent and Job root",
            ));
        }
        HostOperation::prepare(
            self,
            tx,
            caller,
            origin,
            origin.to_owned(),
            reference.as_str(),
            key,
            "",
            expected_revision,
            HostOperationKind::FiniteCancel(Box::new(FiniteCancelOrigin {
                target: reference.clone(),
                actor: caller.clone(),
            })),
        )
    }

    /// Read the original keyed outcome before looking up a live manager. Even
    /// an unresolved claim is a factual receipt and cannot authorize redelivery.
    pub fn finite_cancel_replay(
        &self,
        caller: &PrincipalId,
        origin: &str,
        key: &str,
        reference: &FiniteRef,
        expected_revision: Option<u64>,
    ) -> Result<Option<CancelReceipt>> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let operation =
            self.finite_cancel_operation(&tx, caller, origin, key, reference, expected_revision)?;
        if operation.exists_in(&tx)? {
            return receipt_in(&tx, caller, &operation.origin_session, &operation.locator)
                .map(Some);
        }
        Ok(None)
    }

    /// Called by the bound native owner after it has fenced its exact Tool
    /// authority, Actor envelope, live registration and manager. A claim is
    /// durable before the physical owner can receive a cancellation request.
    #[allow(clippy::too_many_arguments)]
    pub fn finite_cancel_claim(
        &self,
        caller: &PrincipalId,
        origin: &str,
        key: &str,
        reference: &FiniteRef,
        expected_revision: Option<u64>,
        writer_epoch: u64,
        exposure_generation: &str,
    ) -> Result<FiniteCancelClaim> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let operation =
            self.finite_cancel_operation(&tx, caller, origin, key, reference, expected_revision)?;
        if operation.exists_in(&tx)? {
            return receipt_in(&tx, caller, &operation.origin_session, &operation.locator)
                .map(FiniteCancelClaim::Replay);
        }
        authorize_turn(&tx, caller, &operation.locator)?;
        crate::workspace_writer::verify_writer_epoch_for_session(
            &tx,
            &operation.locator.target_session,
            writer_epoch,
        )?;
        let control_generation =
            authorize_effect(&tx, &operation, writer_epoch, exposure_generation)?;
        let scope = StoreScope::load(&tx)?;
        operation.record_in(&tx)?;
        db(tx.commit())?;
        Ok(FiniteCancelClaim::Fresh(PreparedFiniteCancel {
            operation,
            writer_epoch,
            scope,
            generation: exposure_generation.to_owned(),
            control_generation,
        }))
    }
}

fn authorize_effect(
    tx: &Transaction<'_>,
    op: &HostOperation,
    writer_epoch: u64,
    generation: &str,
) -> Result<[u8; 32]> {
    let locator = &op.locator;
    let owner = agent_owner::AgentKey::new(&locator.target_session, &locator.target_branch);
    let access =
        agent_owner::authorize_permission(tx, &op.caller, owner, AgentPermission::Control)?;
    let binding = crate::agent_binding_unchecked(tx, owner.session, owner.branch)?;
    let (publication, _) = crate::job_exposure::original_publication(
        tx,
        op.caller.as_str(),
        &binding,
        generation,
        target(locator, &op.caller)?.as_str(),
    )?;
    if publication.writer_epoch != writer_epoch {
        return Err(Error::Conflict("original finite Job writer changed"));
    }
    Ok(access.access_generation)
}

impl PreparedFiniteCancel {
    /// Hold current Store authority and the writer through the original
    /// owner's synchronous effect. The callback must not re-enter the Store.
    /// Report known pre-effect refusals as Denied, Conflict, BeforeDispatch or
    /// Cancelled; post-effect uncertainty must be Transport. A crash or failed
    /// final write leaves the prior claim durably unknown.
    pub fn apply(self, apply: impl FnOnce() -> Result<bool>) -> Result<CancelReceipt> {
        let op = &self.operation;
        let mut connection = op.store.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if self.scope != StoreScope::load(&tx)? || !op.exists_in(&tx)? {
            return Err(Error::Conflict(
                "original finite cancellation claim is unavailable",
            ));
        }
        // A retired writer must not append even a refusal. Its earlier claim
        // suffices to prevent redispatch at a later writer.
        crate::workspace_writer::verify_writer_epoch_for_session(
            &tx,
            &op.locator.target_session,
            self.writer_epoch,
        )?;
        if user_for_principal(&tx, &op.caller)?.as_deref() != Some(&op.locator.caller_user) {
            return Err(Error::Denied("original finite cancellation caller changed"));
        }
        let visibility_error = match authorize_turn(&tx, &op.caller, &op.locator) {
            Ok(()) => None,
            Err(error @ (Error::Denied(_) | Error::Conflict(_))) => Some(error),
            Err(error) => return Err(error),
        };
        let result = if visibility_error.is_some() {
            Ok(false)
        } else {
            authorize_effect(&tx, op, self.writer_epoch, &self.generation).and_then(|generation| {
                if generation != self.control_generation {
                    return Err(Error::Denied(
                        "original finite cancellation authority changed",
                    ));
                }
                apply()
            })
        };
        let state = match result {
            Ok(true) => ControlState::Applied,
            Ok(false)
            | Err(
                Error::Denied(_) | Error::Conflict(_) | Error::BeforeDispatch(_) | Error::Cancelled,
            ) => ControlState::Rejected,
            Err(error) => return Err(error),
        };
        let receipt = CancelReceipt {
            target: CancellableJobRef::Finite(target(&op.locator, &op.caller)?.clone()),
            request_id: op.locator.request_id.clone(),
            state,
        };
        audit_with_security_metadata(
            &tx,
            &op.locator.target_session,
            &op.caller,
            OUTCOME,
            serde_json::to_value(&receipt).map_err(|_| RECEIPT_UNAVAILABLE)?,
            Some(serde_json::json!({"request_id": receipt.request_id})),
        )
        .and_then(|()| db(tx.commit()))
        .map_err(|_| RECEIPT_UNAVAILABLE)?;
        visibility_error.map_or(Ok(receipt), Err)
    }
}
