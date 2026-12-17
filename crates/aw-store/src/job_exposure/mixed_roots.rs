//! A private mixed-root window. Resume order stays in the cursor; this
//! short-lived plan retains only the bounded evidence needed to release a page.
use super::super::{mixed_projection_page, SelectedRoot};
use super::*;
use aw_tools::{execution_ref::MAX_HANDLE_BYTES, jobs_list::MixedRoot};
use rusqlite::Transaction;
use std::collections::BTreeMap;

const UNAVAILABLE: Error = Error::Denied("mixed Job page unavailable");

// The authenticated Project supplies the prefix through "/a:". Fixed
// padding hides the row kind and handle lengths. A Turn is a positive u64;
// retain its decimal width too so leading zeroes cannot change the sort key.
const AGENT_END: usize = POSITIONS_LEN + MAX_HANDLE_BYTES;
const JOB_END: usize = AGENT_END + MAX_HANDLE_BYTES;
const FRAME: usize = JOB_END + 1 + size_of::<u64>();
const RAW: usize = NONCE_LEN + FRAME + ring::aead::MAX_TAG_LEN;

fn handle(bytes: &[u8]) -> Result<&str> {
    let value = std::str::from_utf8(bytes)
        .map_err(|_| UNAVAILABLE)?
        .trim_end_matches('\0');
    if value.is_empty() || value.contains('\0') {
        return Err(UNAVAILABLE);
    }
    Ok(value)
}

struct RootWindow {
    prefix: String,
    scope: [u8; 32],
    through: StorePos,
    rows: Vec<SelectedRoot>,
}

/// Private metadata for one release decision, not a cursor or a Jobs grant.
pub struct PreparedRootPage {
    window: RootWindow,
    after: Vec<String>,
    request: JobListRequest,
    pager: [u8; 32],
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
    fn root_cursors(&self, window: &RootWindow, limit: usize) -> Result<Vec<String>> {
        let count = limit.min(window.rows.len());
        self.reserve_seals(count)?;
        window
            .rows
            .iter()
            .take(count)
            .map(|row| {
                let suffix = row
                    .item
                    .canonical_ref
                    .strip_prefix(&window.prefix)
                    .ok_or(UNAVAILABLE)?;
                let mut frame = [0; FRAME];
                frame[..8].copy_from_slice(&window.through.get().to_be_bytes());
                frame[8..16].copy_from_slice(&row.item.position.to_be_bytes());
                let agent = if let Some((agent, tail)) = suffix.split_once("/t:") {
                    let (turn, job) = tail.split_once("/j:").ok_or(UNAVAILABLE)?;
                    let number = turn.parse::<u64>().map_err(|_| UNAVAILABLE)?;
                    frame[JOB_END] = u8::try_from(turn.len()).map_err(|_| UNAVAILABLE)?;
                    frame[JOB_END + 1..].copy_from_slice(&number.to_be_bytes());
                    frame[AGENT_END..JOB_END]
                        .get_mut(..job.len())
                        .ok_or(UNAVAILABLE)?
                        .copy_from_slice(job.as_bytes());
                    agent
                } else {
                    suffix
                };
                frame[POSITIONS_LEN..AGENT_END]
                    .get_mut(..agent.len())
                    .ok_or(UNAVAILABLE)?
                    .copy_from_slice(agent.as_bytes());
                self.seal_frame::<RAW>(&window.scope, &frame)
            })
            .collect()
    }

    fn root_window(
        &self,
        tx: &Transaction<'_>,
        viewer: &PrincipalId,
        caller: (&AgentBindingInfo, [u8; 32], Option<u64>),
        request: &JobListRequest,
        fixed: Option<StorePos>,
        cancel: &CancellationToken,
    ) -> Result<RootWindow> {
        if !(1..=aw_tools::filesystem::job_manager::MAX_JOB_LIST_PAGE).contains(&request.limit)
            || request.authority_fingerprint == [0; 32]
        {
            return Err(Error::Denied("invalid mixed Job-list request"));
        }
        let (binding, view, writer) = caller;
        let mut hash = self.caller_scope(
            b"aw-mixed-root-page-v4\0",
            &StoreScope::load(tx)?,
            viewer,
            binding,
            request.authority_fingerprint,
        );
        hash.update(view);
        hash.update([u8::from(writer.is_some())]);
        if let Some(epoch) = writer {
            crate::workspace_writer::verify_writer_epoch_for_session(
                tx,
                &binding.session_id,
                epoch,
            )?;
            hash.update(epoch.to_be_bytes());
        }
        let scope = hash.finalize().into();
        let prefix = super::super::agent_ref(
            &binding.domain_handle,
            &binding.identity_handle,
            &binding.project_handle,
            "",
        );
        let (through, before) = match request.cursor.as_deref() {
            Some(c) => {
                let frame = self
                    .open_frame::<RAW, FRAME>(c, &scope)
                    .ok_or(UNAVAILABLE)?;
                let (through, position) = decode_positions(&frame[..POSITIONS_LEN])?;
                let agent = handle(&frame[POSITIONS_LEN..AGENT_END])?;
                let width = usize::from(frame[JOB_END]);
                let reference = if width == 0 {
                    format!("{prefix}{agent}")
                } else {
                    let job = handle(&frame[AGENT_END..JOB_END])?;
                    let turn = u64::from_be_bytes(frame[JOB_END + 1..].try_into().unwrap());
                    format!("{prefix}{agent}/t:{turn:0width$}/j:{job}")
                };
                (through, Some((position, reference)))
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
            before: before
                .as_ref()
                .map(|(position, reference)| (*position, Some(reference.as_str()))),
            published_through: Some(through),
            cancel: Some(cancel),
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
            prefix,
            scope,
            through,
            rows,
        })
    }

    /// Select a bounded draft at the original publication cut. Keep its rows
    /// and cursors private until `finish_root_page` succeeds.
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
        let window = self.root_window(
            &tx,
            viewer,
            (&binding, caller_view, writer),
            &request,
            None,
            cancel,
        )?;
        db(tx.commit())?;
        drop(c);
        let after = self.root_cursors(&window, request.limit)?;
        Ok(PreparedRootPage {
            window,
            after,
            request,
            pager: self.instance,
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
        if self.instance != plan.pager {
            return Err(UNAVAILABLE);
        }
        let now = self.root_window(
            &tx,
            viewer,
            (&binding, view, plan.writer),
            &plan.request,
            Some(plan.window.through),
            cancel,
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
                let (_, at) = original_publication(
                    &tx,
                    actor,
                    owner,
                    self.generation(),
                    &r.item.canonical_ref,
                )?;
                if at != r.item.position || at > now.through.get() {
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
