//! Exact private fork: one owner transaction, no exported State connection.
use super::*;
use aw_store_api::{workflow::Fork, OpenedBranch, SessionFork, StoreKind};

impl SessionFork for SessionStore {
    fn fork_at(&self, actor: &PrincipalId, request: &Fork) -> Result<OpenedBranch> {
        let source = request.source();
        let dest = request.destination(StoreKind::Sqlite)?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let view = read_startup_view_in(
            &tx,
            actor,
            &source.session_id,
            &source.branch_id,
            None,
            None,
        )?;
        request.check(&view.branch, &view.history)?;
        workspace_writer::require_workspace_writer_for_session(&tx, &source.session_id)?;
        let reference =
            agent_binding_in(&tx, actor, &source.session_id, &source.branch_id)?.canonical_ref();
        // Reuse the exact-history constructor: Derive, current audience,
        // disclosure ceilings and a new private Agent with no live obligations.
        let (session, branch) = history_owner::create_agent_from_history_ref_with_ids_in(
            &tx,
            actor,
            &reference,
            request.title(),
            &view.session.binding,
            history_owner::AgentHistoryForkAccess::Private,
            resources::SessionCandidateIds {
                session: dest.session_id,
                branch: dest.branch_id,
                root: id("n")?,
            },
        )?;
        let view = read_startup_view_in(&tx, actor, &session.id, &branch.id, None, None)?;
        db(tx.commit())?;
        let handle = SessionHandle::new(
            self.clone(),
            actor.clone(),
            session.id,
            branch,
            c.process.as_ref(),
        );
        OpenedBranch::new(view, Arc::new(handle))
    }
}
