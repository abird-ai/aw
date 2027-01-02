//! Durable host key for the original finite owner's cancellation. A committed
//! locator without a final observation is uncertain and can never redispatch.
use super::finite::{self, FiniteFence, Handoff};
use super::*;
use aw_control::{CancelReceipt, CancellableJobRef, ControlState, FiniteRef};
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
    fence: FiniteFence,
}

pub(super) fn receipt_in(
    c: &Connection,
    caller: &PrincipalId,
    origin_session: &str,
    locator: &Locator,
) -> Result<CancelReceipt> {
    finite::authorize_receipt(c, caller, origin_session, locator)?;
    let target = CancellableJobRef::Finite(finite::target(locator, caller)?.clone());
    let Some(receipt) = outcome_in::<CancelReceipt>(c, locator, OUTCOME)? else {
        return Ok(CancelReceipt {
            request_id: locator.request_id.clone(),
            target,
            state: ControlState::Unknown,
        });
    };
    if receipt.target != target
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
        if reference.is_node() || origin != reference.agent_ref() {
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
            HostOperationKind::FiniteCancel(Box::new(FiniteOrigin {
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
        self.finite_cancel_claim_with_authority(
            caller,
            origin,
            key,
            reference,
            expected_revision,
            writer_epoch,
            exposure_generation,
            None,
        )
    }

    /// For deferred control, require the exact authority captured before the
    /// callback. An existing operation is for host inspection, not delegation.
    #[allow(clippy::too_many_arguments)]
    pub fn finite_cancel_claim_with_authority(
        &self,
        caller: &PrincipalId,
        origin: &str,
        key: &str,
        reference: &FiniteRef,
        expected_revision: Option<u64>,
        writer_epoch: u64,
        exposure_generation: &str,
        admitted: Option<FiniteControlAuthority>,
    ) -> Result<FiniteCancelClaim> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let operation =
            self.finite_cancel_operation(&tx, caller, origin, key, reference, expected_revision)?;
        if operation.exists_in(&tx)? {
            if admitted.is_some() {
                return Err(Error::Conflict(
                    "prior invocation; inspect the original operation",
                ));
            }
            return receipt_in(&tx, caller, &operation.origin_session, &operation.locator)
                .map(FiniteCancelClaim::Replay);
        }
        let fence =
            FiniteFence::claim_in(&tx, &operation, writer_epoch, exposure_generation, admitted)?;
        db(tx.commit())?;
        Ok(FiniteCancelClaim::Fresh(PreparedFiniteCancel {
            operation,
            fence,
        }))
    }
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
        let (state, visibility_error) = match self.fence.handoff(&tx, op, apply)? {
            Handoff::Accepted(true) => (ControlState::Applied, None),
            Handoff::Accepted(false) => (ControlState::Rejected, None),
            Handoff::Refused(error) => (ControlState::Rejected, error),
        };
        let receipt = CancelReceipt {
            target: CancellableJobRef::Finite(finite::target(&op.locator, &op.caller)?.clone()),
            request_id: op.locator.request_id.clone(),
            state,
        };
        record_outcome(
            &tx,
            op,
            OUTCOME,
            serde_json::to_value(&receipt).map_err(|_| RECEIPT_UNAVAILABLE)?,
        )
        .and_then(|()| db(tx.commit()))
        .map_err(|_| RECEIPT_UNAVAILABLE)?;
        visibility_error.map_or(Ok(receipt), Err)
    }
}
