//! Typed preparations, not grants or committed receipts. No additional log.
use crate::{admission::key, BranchInfo, SessionView, StoreKind};
use aw_agent_core::{Error, HistoryState, InvocationScope, OrderedMessages, Result, ToolStatus};

/// A private fork from a specific committed tip. Use a fresh random 128-bit
/// operation key, retained with the original request. Native destination
/// uniqueness rejects reuse, even when the source subsequently advances.
#[derive(Clone)]
pub struct Fork {
    source: InvocationScope,
    head: String,
    revision: u64,
    next: u64,
    compacted: u64,
    title: String,
    key: u128,
}
impl Fork {
    pub fn new(view: &SessionView, title: &str, operation: u128) -> Result<Self> {
        crate::transition::validate_title(title)?;
        let b = &view.branch;
        key(&b.session_id)?;
        key(&b.id)?;
        key(&b.head)?;
        if operation == 0 || view.session.id != b.session_id {
            return Err(Error::Denied("invalid fork identity"));
        }
        let request = Self {
            source: InvocationScope {
                session_id: b.session_id.clone(),
                branch_id: b.id.clone(),
            },
            head: b.head.clone(),
            revision: b.revision,
            next: view.history.next_turn_id,
            compacted: view.history.compacted_through,
            title: title.into(),
            key: operation,
        };
        request.check(b, &view.history)?;
        Ok(request)
    }
    pub fn source(&self) -> &InvocationScope {
        &self.source
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    /// A locator for inspection after an uncertain commit, not proof of success.
    pub fn destination(&self, backend: StoreKind) -> Result<InvocationScope> {
        let key = self.key;
        let (session_id, branch_id) = match backend {
            StoreKind::Sqlite => (format!("s_{key:032x}"), format!("b_{key:032x}")),
            StoreKind::Jsonl => (format!("js_{key:032x}"), "main".into()),
            StoreKind::Postgres => (format!("{key:032x}"), "main".into()),
            _ => return Err(Error::Unavailable("unsupported fork owner")),
        };
        Ok(InvocationScope {
            session_id,
            branch_id,
        })
    }
    /// Supply the current authorized projection under the same write fence.
    pub fn check(&self, branch: &BranchInfo, history: &HistoryState) -> Result<()> {
        if branch.session_id != self.source.session_id
            || branch.id != self.source.branch_id
            || branch.head != self.head
            || branch.revision != self.revision
            || history.next_turn_id != self.next
            || history.compacted_through != self.compacted
            || branch.active_run.is_some()
            || history.needs_reconciliation
        {
            return Err(Error::Conflict(
                "fork requires the original idle committed head",
            ));
        }
        for turn in &history.turns {
            if turn.needs_reconciliation
                || turn
                    .tool_records
                    .iter()
                    .any(|r| matches!(r.status, ToolStatus::Running | ToolStatus::Interrupted))
            {
                return Err(Error::Conflict("unresolved Turn in fork source"));
            }
            if !turn.context_messages.is_empty() {
                OrderedMessages::new(&turn.context_messages)?;
            }
        }
        Ok(())
    }
}
