//! Foreground prompt cancellation through its original journal-bound transport receipt.
use super::*;
use crate::coordination::ProcessIdentity;
use rusqlite::{OptionalExtension, TransactionBehavior};

const CLAIM: &str = "jobs.foreground.cancel.claim";
const OUTCOME: &str = "jobs.foreground.cancel.outcome";
const UNCERTAIN: Error = Error::Transport(
    "foreground cancellation outcome unavailable; inspect the original operation key",
);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Claim {
    request_id: String,
    branch_id: String,
    turn_id: u64,
    web_request: u64,
    native_run: String,
    writer_epoch: u64,
}

pub(super) fn receipt_in(c: &Connection, locator: &Locator) -> Result<Option<AgentCancelReceipt>> {
    let Some(claim) = outcome_in::<Claim>(c, locator, CLAIM)? else {
        return Ok(None);
    };
    if claim.request_id != locator.request_id
        || claim.branch_id != locator.target_branch
        || claim.turn_id == 0
        || claim.web_request == 0
        || claim.writer_epoch == 0
        || claim.native_run.is_empty()
    {
        return Err(Error::Storage(
            "invalid original foreground cancellation claim",
        ));
    }
    let receipt = match outcome_in::<AgentCancelReceipt>(c, locator, OUTCOME)? {
        Some(value)
            if value.request_id == claim.request_id
                && value.turn_id == claim.turn_id
                && matches!(
                    value.state,
                    ActorControlState::Applied | ActorControlState::Rejected
                ) =>
        {
            value
        }
        Some(_) => return Err(Error::Storage("invalid foreground cancellation outcome")),
        None => AgentCancelReceipt {
            request_id: claim.request_id,
            turn_id: claim.turn_id,
            state: ActorControlState::Unknown,
        },
    };
    Ok(Some(receipt))
}

impl PreparedAgentCancel {
    /// Both the durable claim and signal must prove the *same* original prompt
    /// receipt. Web sequence numbers and Agent Turn numbers are independent.
    fn foreground_run(
        &self,
        c: &Connection,
        process: &ProcessIdentity,
        epoch: u64,
        web_request: u64,
    ) -> Result<String> {
        let op = &self.operation;
        if self.input_guard.is_some()
            || op.origin_session != self.session_id()
            || op.locator.origin_branch != self.branch_id()
        {
            return Err(Error::Denied(
                "foreground cancellation requires its original Agent",
            ));
        }
        self.authorize_control_in(c, epoch)?;
        db(c.query_row(
            "SELECT r.id FROM web_requests w
             JOIN runs r ON r.id=w.native_run_id AND r.session_id=w.session_id AND r.branch_id=w.branch_id
             JOIN branches b ON b.id=r.branch_id AND b.session_id=r.session_id AND b.active_run=r.id
             WHERE w.seq=?1 AND w.actor=?2 AND w.session_id=?3 AND w.branch_id=?4 AND w.state='accepted'
               AND r.turn_id=?5 AND r.produced_from_writer_epoch=?6 AND r.status='running'
               AND w.owner_process_id=?7 AND w.owner_store_generation=?8
               AND r.owner_process_id=?7 AND r.owner_store_generation=?8",
            params![web_request, op.caller.as_str(), self.session_id(), self.branch_id(), self.turn_id,
                epoch, process.process_id, process.store_generation],
            |row| row.get(0),
        ).optional())?.ok_or(Error::Conflict("exact foreground Turn is no longer active"))
    }
}

impl crate::SessionHandle {
    /// Signal the token held with this original foreground prompt receipt. A committed
    /// claim without a final outcome is uncertain and cannot authorize another signal.
    pub fn cancel_foreground_turn(
        &self,
        request: PreparedAgentCancel,
        writer_epoch: u64,
        running: Option<(u64, aw_agent_core::CancellationToken)>,
    ) -> Result<AgentCancelReceipt> {
        let op = &request.operation;
        let store = self.store();
        op.require_store(&store)?;
        if self.session_id() != request.session_id() || self.branch()?.id != request.branch_id() {
            return Err(Error::Denied(
                "foreground cancellation requires the original journal",
            ));
        }
        let mut connection = store.connection()?;
        let process = connection.process.clone();
        let tx = db(connection.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if let Some(receipt) = request.replay_in(&tx).map_err(|error| match error {
            // A concurrent caller can have claimed this key since preflight.
            Error::Conflict(_) => UNCERTAIN,
            other => other,
        })? {
            return Ok(receipt);
        }
        let (web_request, token) = running.ok_or(Error::Conflict("no active foreground Turn"))?;
        let process = process.ok_or(Error::Unavailable(
            "foreground cancellation requires the persistent owner process",
        ))?;
        crate::coordination::require_journal_owner(
            Some(&process),
            aw_agent_core::TurnJournal::owner_incarnation(self),
        )?;
        let writer_fence = |c: &Connection| -> Result<()> {
            crate::coordination::validate_process(c, &process)?;
            crate::workspace_writer::verify_writer_epoch_for_session(
                c,
                request.session_id(),
                writer_epoch,
            )?;
            Ok(())
        };
        writer_fence(&tx)?;
        let native_run = request.foreground_run(&tx, &process, writer_epoch, web_request)?;
        let claim = Claim {
            request_id: request.request_id().to_owned(),
            turn_id: request.turn_id(),
            branch_id: request.branch_id().to_owned(),
            web_request,
            native_run,
            writer_epoch,
        };
        op.record_in(&tx)?;
        record_outcome(
            &tx,
            op,
            CLAIM,
            serde_json::to_value(&claim)
                .map_err(|_| Error::Storage("invalid foreground cancellation claim"))?,
        )?;
        tx.commit().map_err(|_| UNCERTAIN)?;

        let tx = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| UNCERTAIN)?;
        // A retired writer cannot publish an outcome, even a refusal.
        writer_fence(&tx).map_err(|_| UNCERTAIN)?;
        let (state, disclose) =
            match request.foreground_run(&tx, &process, writer_epoch, web_request) {
                Ok(run) if run == claim.native_run => {
                    token.cancel();
                    (ActorControlState::Applied, true)
                }
                Ok(_) | Err(Error::Denied(_) | Error::Conflict(_)) => {
                    let disclose = op.authorize_in(&tx, AgentPermission::View).is_ok();
                    (ActorControlState::Rejected, disclose)
                }
                Err(_) => return Err(UNCERTAIN),
            };
        let receipt = AgentCancelReceipt {
            request_id: claim.request_id,
            turn_id: claim.turn_id,
            state,
        };
        record_outcome(
            &tx,
            op,
            OUTCOME,
            serde_json::to_value(&receipt).map_err(|_| UNCERTAIN)?,
        )
        .and_then(|()| db(tx.commit()))
        .map_err(|_| UNCERTAIN)?;
        if disclose {
            Ok(receipt)
        } else {
            Err(UNCERTAIN)
        }
    }
}
