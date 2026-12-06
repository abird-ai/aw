//! Process stdin handoff and its later OS reply share one durable host key.
//! A locator alone is uncertain. Input bytes live only with the Process owner.
use super::finite::{self, FiniteFence, Handoff};
use super::*;
use aw_control::{
    AgentRef, Disposition, FiniteRef, OperationKey, OperationReceipt, OperationRef, ProcessInput,
    SendReceipt,
};
use rusqlite::{Transaction, TransactionBehavior};

const OUTCOME: &str = "jobs.finite.send.outcome";
const OUTCOME_UNAVAILABLE: Error =
    Error::Transport("original Process input outcome unavailable; inspect the operation key");

type Receipt = OperationReceipt<SendReceipt>;

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum InputOutcome {
    Failed,
    Applied(u64),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredOutcome {
    request_id: String,
    outcome: InputOutcome,
}

fn project(
    locator: &Locator,
    key: &OperationKey,
    outcome: Option<InputOutcome>,
) -> Result<Receipt> {
    let HostOperationKind::FiniteSend(send) = &locator.kind else {
        return Err(Error::Storage("expected original finite input locator"));
    };
    let origin_agent_ref = AgentRef::new(send.owner.target.agent_ref())
        .map_err(|_| Error::Storage("invalid original input Agent"))?;
    let (disposition, value) = match outcome {
        None => (Disposition::Unknown, None),
        Some(InputOutcome::Failed) => (Disposition::Failed, None),
        Some(InputOutcome::Applied(0)) => {
            return Err(Error::Storage("invalid original Process input revision"))
        }
        Some(InputOutcome::Applied(revision)) => (
            Disposition::Applied,
            Some(SendReceipt::ProcessInput {
                operation_key: key.clone(),
                target: send.owner.target.clone(),
                input: send.input,
                revision: revision.into(),
            }),
        ),
    };
    Ok(OperationReceipt {
        operation_ref: OperationRef {
            origin_agent_ref,
            operation_key: key.clone(),
        },
        disposition,
        value,
        execution_ref: None,
        observation: None,
    })
}

pub(super) fn receipt_in(
    c: &Connection,
    caller: &PrincipalId,
    origin_session: &str,
    locator: &Locator,
    key: &OperationKey,
) -> Result<Receipt> {
    finite::authorize_receipt(c, caller, origin_session, locator)?;
    let row = finite::outcome_in::<StoredOutcome>(c, locator, OUTCOME)?;
    if row
        .as_ref()
        .is_some_and(|r| r.request_id != locator.request_id)
    {
        return Err(Error::Storage(
            "Process input outcome differs from its locator",
        ));
    }
    project(locator, key, row.map(|r| r.outcome))
}

pub enum FiniteSendClaim {
    Replay(Receipt),
    Fresh(PreparedFiniteSend),
}

pub struct PreparedFiniteSend {
    // This ownership moves through asynchronous completion after the enqueue fence.
    pending: PendingFiniteSend,
}

pub enum FiniteSendEnqueue<T> {
    Finished(Receipt),
    Enqueued {
        completion: T,
        outcome: PendingFiniteSend,
    },
}

pub struct PendingFiniteSend {
    operation: HostOperation,
    fence: FiniteFence,
    key: OperationKey,
}

impl SessionStore {
    #[allow(clippy::too_many_arguments)]
    fn finite_send_operation(
        &self,
        tx: &Transaction<'_>,
        caller: &PrincipalId,
        origin: &str,
        key: &OperationKey,
        reference: &FiniteRef,
        input: &ProcessInput,
        expected_revision: Option<u64>,
    ) -> Result<HostOperation> {
        if expected_revision == Some(0) {
            return Err(Error::Protocol("finite Job revision must be positive"));
        }
        if reference.agent_ref() != origin {
            return Err(Error::Denied("Process input requires its original Agent"));
        }
        let text = match input {
            ProcessInput::Text { text } if text.len() <= aw_control::MAX_TEXT_BYTES => {
                text.as_str()
            }
            ProcessInput::Text { .. } => return Err(Error::Limit("Process input exceeds 64KiB")),
            ProcessInput::Eof {} => "",
        };
        HostOperation::prepare(
            self,
            tx,
            caller,
            origin,
            origin.to_owned(),
            reference.as_str(),
            key.as_str(),
            text,
            expected_revision,
            HostOperationKind::FiniteSend(Box::new(FiniteSendOrigin {
                owner: FiniteOrigin {
                    target: reference.clone(),
                    actor: caller.clone(),
                },
                input: input.kind(),
            })),
        )
    }

    /// Exact replay before resolving any live stdin channel.
    pub fn finite_send_replay(
        &self,
        caller: &PrincipalId,
        origin: &str,
        key: &OperationKey,
        reference: &FiniteRef,
        input: &ProcessInput,
        expected_revision: Option<u64>,
    ) -> Result<Option<Receipt>> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        let op = self.finite_send_operation(
            &tx,
            caller,
            origin,
            key,
            reference,
            input,
            expected_revision,
        )?;
        if op.exists_in(&tx)? {
            return receipt_in(&tx, caller, &op.origin_session, &op.locator, key).map(Some);
        }
        Ok(None)
    }

    /// Only a fresh durable claim can reach the prepared native stdin reservation.
    #[allow(clippy::too_many_arguments)]
    pub fn finite_send_claim(
        &self,
        caller: &PrincipalId,
        origin: &str,
        key: &OperationKey,
        reference: &FiniteRef,
        input: &ProcessInput,
        expected_revision: Option<u64>,
        writer_epoch: u64,
        exposure_generation: &str,
        before_wait: FiniteSendAuthority,
    ) -> Result<FiniteSendClaim> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let operation = self.finite_send_operation(
            &tx,
            caller,
            origin,
            key,
            reference,
            input,
            expected_revision,
        )?;
        if operation.exists_in(&tx)? {
            return receipt_in(
                &tx,
                caller,
                &operation.origin_session,
                &operation.locator,
                key,
            )
            .map(FiniteSendClaim::Replay);
        }
        let fence = FiniteFence::claim_in(
            &tx,
            &operation,
            writer_epoch,
            exposure_generation,
            Some(before_wait),
        )?;
        db(tx.commit())?;
        Ok(FiniteSendClaim::Fresh(PreparedFiniteSend {
            pending: PendingFiniteSend {
                operation,
                fence,
                key: key.clone(),
            },
        }))
    }
}

impl PreparedFiniteSend {
    /// Hand the bytes/EOF to the original queue synchronously under all fences.
    /// Never wait for OS input while holding the Store or native authority locks.
    pub fn enqueue<T>(self, enqueue: impl FnOnce() -> Result<T>) -> Result<FiniteSendEnqueue<T>> {
        let pending = self.pending;
        let op = &pending.operation;
        let completion = {
            let mut connection = op.store.connection()?;
            let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
            match pending.fence.handoff(&tx, op, enqueue)? {
                Handoff::Accepted(completion) => completion,
                Handoff::Refused(withheld) => {
                    let outcome = InputOutcome::Failed;
                    write_outcome(&tx, op, outcome)?;
                    db(tx.commit()).map_err(|_| OUTCOME_UNAVAILABLE)?;
                    if let Some(error) = withheld {
                        return Err(error);
                    }
                    return project(&op.locator, &pending.key, Some(outcome))
                        .map(FiniteSendEnqueue::Finished);
                }
            }
            // Accepted handoff made no SQLite changes in this transaction. Releasing
            // it leaves the committed claim intact while the owner awaits the OS.
        };
        Ok(FiniteSendEnqueue::Enqueued {
            completion,
            outcome: pending,
        })
    }
}

fn write_outcome(tx: &Transaction<'_>, op: &HostOperation, outcome: InputOutcome) -> Result<()> {
    finite::record_outcome(
        tx,
        op,
        OUTCOME,
        serde_json::json!({"request_id": op.locator.request_id, "outcome": outcome}),
    )
    .map_err(|_| OUTCOME_UNAVAILABLE)
}

impl PendingFiniteSend {
    /// Persist an OS-confirmed original reply even if Control or View has since
    /// been withdrawn. Receipt release still requires the current original Turn View.
    /// An absent reply can follow a partial write and leaves the original claim unknown.
    pub fn finish(self, applied_revision: Option<u64>) -> Result<Receipt> {
        let op = &self.operation;
        let mut connection = op.store.connection()?;
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        self.fence.check_custody(&tx, op)?;
        if applied_revision == Some(0) {
            return Err(OUTCOME_UNAVAILABLE);
        }
        let outcome = applied_revision.map(InputOutcome::Applied);
        if let Some(observed) = outcome {
            write_outcome(&tx, op, observed)?;
        }
        let disclosure =
            finite::authorize_receipt(&tx, &op.caller, &op.origin_session, &op.locator);
        db(tx.commit()).map_err(|_| OUTCOME_UNAVAILABLE)?;
        disclosure?;
        project(&op.locator, &self.key, outcome)
    }
}
