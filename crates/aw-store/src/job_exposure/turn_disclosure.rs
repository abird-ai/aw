//! Final Store read for a trusted renderer. No server-side plan table, new
//! seal, tool grant or host callback. An unchecked draft is never a response.
use super::{
    agent_owner, check_cancelled, db, root_ref, timeline_in, AgentExecutionBinding, AgentKey,
    CancellationToken, ChildrenAuthority, Digest, Error, JobListRequest, JobRootPager, PageWindow,
    PrincipalId, ProjectedPage, Result, SessionStore, StoreId, TimelineCut, TurnFields,
    TurnTimelineItem, TurnTimelinePage, METADATA_DOMAIN, UNAVAILABLE,
};

/// Borrow rows to measure a response; do not release them until both Store
/// and host checks pass. The private plan is neither serializable nor a grant.
pub struct PreparedTurnTimeline {
    page: TurnTimelinePage,
    origins: Vec<Option<[u8; 32]>>,
    window: PageWindow,
}

impl PreparedTurnTimeline {
    pub(super) fn from_projection(projected: ProjectedPage<(u64, TurnFields)>) -> Self {
        let (items, origins) = projected
            .items
            .into_iter()
            .map(|(item, (rev, fields))| {
                (
                    TurnTimelineItem {
                        reference: item.reference,
                        after_cursor: item.after_cursor,
                        rev,
                        status: fields.status,
                        fact: fields.fact,
                    },
                    fields.attribution,
                )
            })
            .unzip();
        Self {
            page: TurnTimelinePage {
                items,
                next_cursor: projected.next_cursor,
            },
            origins,
            window: projected.window,
        }
    }

    pub(super) fn into_snapshot(self) -> TurnTimelinePage {
        self.page
    }

    pub fn preview(&self) -> &TurnTimelinePage {
        &self.page
    }
}

pub use aw_tools::jobs_list::TurnPageDecision;

fn counts(decision: TurnPageDecision, len: usize, more: bool) -> Result<(usize, usize)> {
    match decision {
        TurnPageDecision::Full => Ok((len, len)),
        TurnPageDecision::RowLimit { returned, examined }
            if returned < examined && examined <= len =>
        {
            Ok((returned, examined))
        }
        TurnPageDecision::MarkerLimit { returned } if more && returned < len => Ok((returned, len)),
        _ => Err(UNAVAILABLE),
    }
}

impl JobRootPager {
    /// Final Store snapshot for a page or budget refusal. The trusted host
    /// supplies the still-current caller/registration evidence and the exact
    /// request it is answering; it must finish its callback-free local fences.
    #[allow(clippy::too_many_arguments)]
    pub fn finish_turn_timeline(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        foreign: Option<(&AgentExecutionBinding, [u8; 32], u64)>,
        request: &JobListRequest,
        caller_writer: Option<u64>,
        plan: PreparedTurnTimeline,
        decision: TurnPageDecision,
        cancel: &CancellationToken,
    ) -> Result<TurnTimelinePage> {
        let check = || check_cancelled(cancel, None);
        check()?;
        let PreparedTurnTimeline {
            mut page,
            origins,
            window,
        } = plan;
        if request != &window.request {
            return Err(UNAVAILABLE);
        }
        let len = page.items.len();
        let (returned, examined) = counts(decision, len, window.next.is_some())?;
        let mut conn = store.connection()?;
        let tx = db(conn.transaction())?;
        let verified = (|| {
            let (binding, scope) = self.children_authority_anchor(
                &tx,
                viewer,
                ChildrenAuthority {
                    caller,
                    foreign,
                    caller_writer,
                },
                request.authority_fingerprint,
                METADATA_DOMAIN,
                cancel,
            )?;
            if <[u8; 32]>::from(scope.finalize()) != window.scope {
                return Err(UNAVAILABLE);
            }
            let dest = AgentKey::new(&binding.session_id, &binding.branch_id);
            let order = timeline_in(
                &tx,
                viewer,
                dest,
                &root_ref(&binding),
                TimelineCut::Resume {
                    through: window.through,
                    proof: window.proof,
                },
                &check,
            )?;
            // The exact request, original start index and complete cut
            // commitment avoid re-seeking from today's branch head.
            let pending = order.rows.get(window.start..).ok_or(UNAVAILABLE)?;
            if pending.len().min(request.limit) != len || origins.len() != len {
                return Err(UNAVAILABLE);
            }
            let rev = agent_owner::revision(&tx, dest)?;
            let id = StoreId::load(&tx)?;
            for ((row, old), origin) in pending.iter().zip(&page.items).zip(origins).take(examined)
            {
                check()?;
                if row.reference != old.reference || rev != old.rev {
                    return Err(UNAVAILABLE);
                }
                let fields = row.fields_in(&id, true)?;
                if fields.attribution != origin
                    || fields.status != old.status
                    || fields.fact != old.fact
                {
                    return Err(UNAVAILABLE);
                }
            }
            if !matches!(decision, TurnPageDecision::RowLimit { .. }) {
                // At the natural boundary, validate the concrete lookahead,
                // never its old fields or a guessed "more" flag. An earlier
                // render stop already checked the omitted boundary row above.
                let next = pending.get(len);
                if next.map(|r| (r.admission, r.turn)) != window.next {
                    return Err(UNAVAILABLE);
                }
                if let Some(row) = next {
                    check()?;
                    row.fields_in(&id, false)?;
                }
            }
            Ok(())
        })();
        check()?;
        verified.map_err(|e| {
            if matches!(e, Error::Cancelled) {
                e
            } else {
                UNAVAILABLE
            }
        })?;
        db(tx.commit())?;
        check()?;
        if returned == 0 && len != 0 {
            return Err(Error::Limit("no jobs_list prefix fits with continuation"));
        }
        if returned < len {
            page.items.truncate(returned);
            // Only the last emitted, reauthorized row may be consumed.
            page.next_cursor = page.items.last().map(|r| r.after_cursor.clone());
        }
        Ok(page)
    }
}
