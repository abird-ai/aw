//! Keyed receipt for one exact output consumer's acknowledgement. The original
//! manager owns delivery credit, release and physical cleanup. A locator alone
//! cannot prove a watermark moved and cannot authorize a second dispatch.
use super::finite::{self, FiniteFence, Handoff, MutationOutcome};
use super::*;
use aw_control::{
    job_contracts::payload::{AckNodeRequest, AckReceipt},
    OperationKey, OperationReceipt,
};
use aw_tools::filesystem::job_manager::OutputAck;
use rusqlite::{Transaction, TransactionBehavior};

const OUTCOME: &str = "jobs.finite.ack.outcome";
const UNAVAILABLE: Error =
    Error::Transport("original output ACK outcome unavailable; inspect the operation key");
type Receipt = OperationReceipt<AckReceipt>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AckFact {
    changed: bool,
    released: bool,
}

fn project(
    locator: &Locator,
    key: &OperationKey,
    outcome: Option<MutationOutcome<AckFact>>,
) -> Result<Receipt> {
    let HostOperationKind::FiniteAck(ack) = &locator.kind else {
        return Err(Error::Storage("expected original finite ACK locator"));
    };
    finite::project(&ack.owner.target, key, outcome, |fact| {
        Ok(AckReceipt {
            operation_key: key.clone(),
            target: ack.owner.target.clone(),
            boundary: ack.boundary,
            changed: fact.changed,
            released: fact.released,
        })
    })
}

pub(super) fn receipt_in(
    c: &Connection,
    caller: &PrincipalId,
    session: &str,
    locator: &Locator,
    key: &OperationKey,
) -> Result<Receipt> {
    finite::authorize_receipt(c, caller, session, locator)?;
    project(locator, key, finite::mutation_outcome(c, locator, OUTCOME)?)
}

pub enum FiniteAckClaim {
    Replay(Receipt),
    Fresh(PreparedFiniteAck),
}

pub struct PreparedFiniteAck {
    operation: HostOperation,
    key: OperationKey,
    fence: FiniteFence,
}

impl SessionStore {
    fn finite_ack_operation(
        &self,
        tx: &Transaction<'_>,
        caller: &PrincipalId,
        origin: &str,
        key: &OperationKey,
        request: &AckNodeRequest,
    ) -> Result<HostOperation> {
        request
            .params()
            .map_err(|_| Error::Protocol("finite ACK requires an exact Node"))?;
        if request.node.agent_ref() != origin {
            return Err(Error::Denied("finite ACK requires its original Agent"));
        }
        let boundary = serde_json::to_string(&request.boundary)
            .map_err(|_| Error::Protocol("invalid finite ACK boundary"))?;
        HostOperation::prepare(
            self,
            tx,
            caller,
            origin,
            origin.to_owned(),
            request.node.as_str(),
            key.as_str(),
            &boundary,
            None,
            HostOperationKind::FiniteAck(Box::new(FiniteAckOrigin {
                owner: FiniteOrigin {
                    target: request.node.clone(),
                    actor: caller.clone(),
                },
                boundary: request.boundary,
            })),
        )
    }

    pub fn finite_ack_replay(
        &self,
        caller: &PrincipalId,
        origin: &str,
        key: &OperationKey,
        request: &AckNodeRequest,
    ) -> Result<Option<Receipt>> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let op = self.finite_ack_operation(&tx, caller, origin, key, request)?;
        if op.exists_in(&tx)? {
            return receipt_in(&tx, caller, &op.origin_session, &op.locator, key).map(Some);
        }
        Ok(None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn finite_ack_claim(
        &self,
        caller: &PrincipalId,
        origin: &str,
        key: &OperationKey,
        request: &AckNodeRequest,
        writer_epoch: u64,
        exposure_generation: &str,
        authority: FiniteControlAuthority,
    ) -> Result<FiniteAckClaim> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let operation = self.finite_ack_operation(&tx, caller, origin, key, request)?;
        if operation.exists_in(&tx)? {
            return receipt_in(
                &tx,
                caller,
                &operation.origin_session,
                &operation.locator,
                key,
            )
            .map(FiniteAckClaim::Replay);
        }
        let fence = FiniteFence::claim_in(
            &tx,
            &operation,
            writer_epoch,
            exposure_generation,
            Some(authority),
        )?;
        db(tx.commit())?;
        Ok(FiniteAckClaim::Fresh(PreparedFiniteAck {
            operation,
            key: key.clone(),
            fence,
        }))
    }
}

impl PreparedFiniteAck {
    /// Apply at most once through the native consumer owner. The original manager
    /// also returns factual logical ACK flags if later storage cleanup failed.
    pub fn apply(self, apply: impl FnOnce([u8; 32]) -> Result<OutputAck>) -> Result<Receipt> {
        let op = &self.operation;
        let mut connection = op.store.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let handoff = self
            .fence
            .handoff(&tx, op, || apply(self.fence.output_consumer(op)))?;
        let (outcome, withheld) = match handoff {
            Handoff::Accepted(ack) => (
                MutationOutcome::Applied(AckFact {
                    changed: ack.changed,
                    released: ack.released,
                }),
                None,
            ),
            Handoff::Refused(error) => (MutationOutcome::Failed, error),
        };
        finite::record_mutation(&tx, op, OUTCOME, &outcome)
            .and_then(|()| db(tx.commit()))
            .map_err(|_| UNAVAILABLE)?;
        if let Some(error) = withheld {
            return Err(error);
        }
        project(&op.locator, &self.key, Some(outcome))
    }
}
