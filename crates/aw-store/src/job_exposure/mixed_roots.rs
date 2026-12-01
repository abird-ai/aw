//! A private mixed-root window. Resume order stays in the v2 cursor; this
//! short-lived plan retains only the bounded evidence needed to release a page.
use super::super::SelectedRoot;
use super::*;
use aw_tools::jobs_list::MixedRoot;
use rusqlite::Transaction;
use std::collections::BTreeMap;

const UNAVAILABLE: Error = Error::Denied("mixed Job page unavailable");

pub(super) struct RootWindow {
    pub(super) scope: [u8; 32],
    pub(super) through: StorePos,
    pub(super) rows: Vec<SelectedRoot>,
}

/// Private metadata for one release decision, not a cursor or a Jobs grant.
pub struct PreparedRootPage {
    window: RootWindow,
    after: Vec<String>,
    request: JobListRequest,
    pager: [u8; 32],
    caller_view: [u8; 32],
    writer: Option<u64>,
}

impl PreparedRootPage {
    pub fn row(&self, index: usize) -> Option<MixedRoot<'_>> {
        let r = self.window.rows.get(index)?;
        Some(MixedRoot {
            reference: &r.item.canonical_ref,
            after_cursor: self.after.get(index).map(String::as_str),
            producer: r.producer.as_deref(),
        })
    }
}

impl JobRootPager {
    pub(super) fn root_window(
        &self,
        tx: &Transaction<'_>,
        viewer: &PrincipalId,
        binding: &AgentBindingInfo,
        request: &JobListRequest,
        fixed: Option<StorePos>,
        cancel: Option<&CancellationToken>,
    ) -> Result<RootWindow> {
        if !(1..=aw_tools::filesystem::job_manager::MAX_JOB_LIST_PAGE).contains(&request.limit)
            || request.authority_fingerprint == [0; 32]
        {
            return Err(Error::Denied("invalid mixed Job-list request"));
        }
        let scope = self
            .caller_scope(
                b"aw-mixed-root-page-v2\0",
                &StoreScope::load(tx)?,
                viewer,
                binding,
                request.authority_fingerprint,
            )
            .finalize()
            .into();
        let (through, before) = match request.cursor.as_deref() {
            Some(c) => {
                let (h, b) = self.decode(c, &scope)?;
                (h, Some(b))
            }
            None => (
                match fixed {
                    Some(h) => h,
                    None => StorePos::tail(tx)?,
                },
                None,
            ),
        };
        let range = RootRange {
            before,
            published_through: fixed.or(before.map(|_| through)),
            cancel,
        };
        let rows = mixed_projection_page(
            tx,
            viewer,
            binding,
            self.generation(),
            range,
            request.limit + 1,
        )?;
        Ok(RootWindow {
            scope,
            through,
            rows,
        })
    }

    pub fn prepare_root_page(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        request: JobListRequest,
        writer: Option<u64>,
        cancel: &CancellationToken,
    ) -> Result<PreparedRootPage> {
        check_cancelled(cancel, None)?;
        let mut c = store.connection()?;
        let tx = db(c.transaction())?;
        let (binding, caller_view) = exact_view_binding(&tx, viewer, caller)?;
        if let Some(w) = writer {
            crate::workspace_writer::verify_writer_epoch_for_session(&tx, caller.session_id(), w)?;
        }
        let window = self.root_window(&tx, viewer, &binding, &request, None, Some(cancel))?;
        db(tx.commit())?;
        drop(c);
        let count = request.limit.min(window.rows.len());
        self.reserve_seals(count)?;
        let after = window
            .rows
            .iter()
            .take(count)
            .map(|r| self.encode(&window.scope, window.through, r.item.position))
            .collect::<Result<_>>()?;
        Ok(PreparedRootPage {
            window,
            after,
            request,
            pager: self.instance,
            caller_view,
            writer,
        })
    }

    /// Recheck the examined prefix (including lookahead or an oversized row)
    /// and any EOF it relies on. No manager or registration callback in this transaction.
    #[allow(clippy::too_many_arguments)]
    pub fn finish_root_page(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        plan: PreparedRootPage,
        examined: usize,
        writers: &[(&AgentExecutionBinding, u64)],
        cancel: &CancellationToken,
    ) -> Result<()> {
        if (examined == 0 && !plan.window.rows.is_empty())
            || examined > plan.window.rows.len()
            || writers.len() > examined
        {
            return Err(UNAVAILABLE);
        }
        check_cancelled(cancel, None)?;
        let mut c = store.connection()?;
        let tx = db(c.transaction())?;
        let (binding, view) = exact_view_binding(&tx, viewer, caller)?;
        if self.instance != plan.pager || view != plan.caller_view {
            return Err(UNAVAILABLE);
        }
        if let Some(w) = plan.writer {
            crate::workspace_writer::verify_writer_epoch_for_session(&tx, caller.session_id(), w)?;
        }
        let now = self.root_window(
            &tx,
            viewer,
            &binding,
            &plan.request,
            Some(plan.window.through),
            Some(cancel),
        )?;
        if now.scope != plan.window.scope
            || now.rows.get(..examined) != Some(&plan.window.rows[..examined])
            || examined == plan.window.rows.len() && now.rows.len() != examined
        {
            return Err(UNAVAILABLE);
        }
        let mut owners = BTreeMap::new();
        owners.insert(caller.canonical_ref(), binding);
        for &(host, w) in writers {
            check_cancelled(cancel, None)?;
            let (b, _) = exact_view_binding(&tx, viewer, host)?;
            crate::workspace_writer::verify_writer_epoch_for_session(&tx, host.session_id(), w)?;
            if owners.insert(host.canonical_ref(), b).is_some() {
                return Err(UNAVAILABLE);
            }
        }
        for (i, r) in now.rows.iter().take(examined).enumerate() {
            check_cancelled(cancel, None)?;
            if let Some(actor) = &r.producer {
                let (parent, _) = r.item.canonical_ref.rsplit_once("/t:").ok_or(UNAVAILABLE)?;
                let owner = owners.get(parent).ok_or(UNAVAILABLE)?;
                let (publication, at) = original_publication(
                    &tx,
                    actor,
                    owner,
                    self.generation(),
                    &r.item.canonical_ref,
                )?;
                if publication.position != r.item.position || at > now.through.get() {
                    return Err(UNAVAILABLE);
                }
            } else {
                let key = crate::agent_owner::AgentKey::new(&r.session, &r.branch);
                if crate::agent_owner::canonical_ref(&tx, key)? != r.item.canonical_ref {
                    return Err(UNAVAILABLE);
                }
                if i == plan.after.len() {
                    continue;
                }
                // Full Agent status includes Session metadata and, while open,
                // owner-only queue/control counts. A bare Agent lookahead needs only View.
                crate::context::authorize_tree(&tx, &r.session, viewer)?;
                if crate::agent_owner::lifecycle(&tx, key)?.0 == "open"
                    && !crate::principal_is_session_owner(&tx, &r.session, viewer)?
                {
                    return Err(UNAVAILABLE);
                }
            }
        }
        db(tx.commit())?;
        check_cancelled(cancel, None)
    }
}
