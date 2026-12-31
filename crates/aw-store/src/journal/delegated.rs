//! A child Turn uses its original Session journal and charges its delegation root.
use super::{InvocationFunding, JournalEntry, Result, SessionHandle, TurnJournal};

impl SessionHandle {
    /// Bind the budget on the original journal so every admission, disclosure,
    /// retry and authored intent retains the same owner and authority checks.
    pub fn with_delegation_budget(mut self, root_id: String) -> impl TurnJournal {
        self.delegation_root = Some(root_id.into());
        self
    }

    pub(super) fn finish_delegated_invocation(
        &self,
        root: &str,
        turn_id: u64,
        record: &aw_agent_core::InvocationRecord,
    ) -> Result<()> {
        // Preserve the paid result first, even if accounting subsequently fails.
        self.append_bound_sync(
            turn_id,
            JournalEntry::InvocationFinished {
                record: record.clone(),
            },
            InvocationFunding::Ordinary,
            None,
        )?
        .require_commit()?;
        self.store.finish_delegation_model_attempt(
            &self.actor,
            root,
            self.session_id(),
            turn_id,
            record,
        )
    }
}
