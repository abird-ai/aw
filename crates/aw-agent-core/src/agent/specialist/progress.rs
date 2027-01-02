//! Lossy host observation, independent of child delivery and settlement.
use super::*;

/// Join to `Turn::delegations()[slot]` on this exact Agent and root Turn.
/// No task content, answer, operation key, account or child Tool arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelegationProgress {
    pub root_turn: u64,
    pub slot: usize,
    pub parent: Option<usize>,
    pub call_id: String,
    pub child_turn: Option<u64>,
    pub stage: DelegationStage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelegationStage {
    Started,
    /// Entry, not proof of a physical send.
    Invoking {
        ordinal: u32,
    },
    /// Child settlement, not acceptance of its projection by the parent.
    Settled(Outcome),
    /// Queue acceptance only.
    Submitted,
    /// Inspect original custody; never replay on the strength of this signal.
    Unconfirmed,
}

impl Agent {
    /// Trusted host only. A slow reader can lag; consult the returned Turn for
    /// evidence. A fresh execution identity has no inherited subscribers.
    pub fn subscribe_delegations(&mut self) -> broadcast::Receiver<DelegationProgress> {
        self.delegation_events
            .get_or_insert_with(|| broadcast::channel(128).0)
            .subscribe()
    }
}

impl Family {
    pub(super) fn publish(&self, slot: usize, stage: DelegationStage) {
        if let Some(tx) = &self.progress {
            let receipt = &self.receipts[slot];
            let _ = tx.send(DelegationProgress {
                root_turn: self.root_turn,
                slot,
                parent: receipt.parent,
                call_id: receipt.call_id.clone(),
                child_turn: receipt.child_turn,
                stage,
            });
        }
    }
}

pub(super) struct Progress<'a> {
    ledger: &'a Ledger,
    pub(super) slot: usize,
}

impl Prepared {
    pub(super) fn start<'a>(
        &self,
        ledger: &'a Ledger,
        ctx: &ToolContext,
        parent: Option<&Lineage>,
        submission: Option<SubmissionRef>,
    ) -> Progress<'a> {
        let mut tree = lock(ledger);
        let slot = tree.receipts.len();
        tree.receipts.push(Delegation {
            parent: parent.map(|p| p.slot),
            call_id: ctx.call_id.clone(),
            worker: self.placement.as_ref().map(|lane| lane.binding.clone()),
            child_turn: None,
            submission,
            specialist: self.name.clone(),
            outcome: None,
            invocations: Vec::new(),
            unsettled: None,
        });
        tree.publish(slot, DelegationStage::Started);
        Progress { ledger, slot }
    }
}

impl Drop for Progress<'_> {
    fn drop(&mut self) {
        let tree = lock(self.ledger);
        let receipt = &tree.receipts[self.slot];
        let stage = match receipt.outcome {
            Some(outcome) => DelegationStage::Settled(outcome),
            None if receipt.submission.as_ref().is_some_and(|s| s.confirmed) => {
                DelegationStage::Submitted
            }
            None => DelegationStage::Unconfirmed,
        };
        tree.publish(self.slot, stage);
    }
}
