//! Stateless reference and metadata Store pages. No host registration or tool authority
//! is minted here. Reauthorize the snapshot before using a row elsewhere.
use super::{
    agent_page::ChildrenAuthority, check_cancelled, db, root_ref, AgentExecutionBinding,
    CancellationToken, Digest, Error, JobListItem, JobListPage, JobListRequest, JobRootPager,
    PrincipalId, Result, SessionStore, StorePos, NONCE_LEN,
};
use crate::{
    agent_owner::{self, AgentKey},
    history_owner::turn_order::{timeline_in, OrderedTurn, TimelineCut, TurnFields},
    store_scope::StoreId,
    CommittedTurnFact, TurnTimelineStatus,
};
use aw_tools::filesystem::job_manager::MAX_JOB_LIST_PAGE;

const UNAVAILABLE: Error = Error::Denied("Turn timeline page unavailable");
#[path = "turn_disclosure.rs"]
mod disclosure;
pub use disclosure::{PreparedTurnTimeline, TurnPageDecision};

const METADATA_DOMAIN: &[u8] = b"aw-turn-timeline-snapshot-v1\0";
const FRAME: usize = 3 * size_of::<u64>() + 32;
const RAW: usize = NONCE_LEN + FRAME + ring::aead::MAX_TAG_LEN;

/// Snapshot metadata, never a grant to observe or control a live source.
#[derive(Debug, PartialEq, Eq)]
pub struct TurnTimelineItem {
    pub reference: String,
    pub after_cursor: String,
    pub status: TurnTimelineStatus,
    /// Public revision of the destination Agent, including for inherited rows.
    pub rev: u64,
    /// Absent for a running local Turn. Provenance may be redacted separately.
    pub fact: Option<CommittedTurnFact>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TurnTimelinePage {
    pub items: Vec<TurnTimelineItem>,
    pub next_cursor: Option<String>,
}

// Private capture for final reauthorization, never exported as cursor data.
struct PageWindow {
    scope: [u8; 32],
    through: StorePos,
    proof: [u8; 32],
    start: usize,
    next: Option<(u64, u64)>,
    request: JobListRequest,
}

struct ProjectedPage<T> {
    window: PageWindow,
    items: Vec<(JobListItem, T)>,
    next_cursor: Option<String>,
}

struct Frontier {
    through: StorePos,
    admission: u64,
    turn: u64,
    proof: [u8; 32],
}

impl Frontier {
    fn frame(&self) -> [u8; FRAME] {
        let mut frame = [0; FRAME];
        frame[..8].copy_from_slice(&self.through.get().to_be_bytes());
        frame[8..16].copy_from_slice(&self.admission.to_be_bytes());
        frame[16..24].copy_from_slice(&self.turn.to_be_bytes());
        frame[24..].copy_from_slice(&self.proof);
        frame
    }

    fn parse(frame: [u8; FRAME]) -> Result<Self> {
        let word = |s: &[u8]| u64::from_be_bytes(s.try_into().unwrap());
        let through = word(&frame[..8]);
        let admission = word(&frame[8..16]);
        let turn = word(&frame[16..24]);
        if through > i64::MAX as u64
            || !(1..=through).contains(&admission)
            || !(1..=i64::MAX as u64).contains(&turn)
        {
            return Err(UNAVAILABLE);
        }
        Ok(Self {
            through: StorePos::new(through),
            admission,
            turn,
            proof: frame[24..].try_into().unwrap(),
        })
    }
}

impl JobRootPager {
    /// Reference-only, exclusive resume at the authenticated publication cut.
    /// The host supplies its observer and route fingerprints. The Store binds
    /// those values and verifies both Views and any supplied writer epochs.
    #[allow(clippy::too_many_arguments)]
    pub fn turn_timeline_page(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        foreign: Option<(&AgentExecutionBinding, [u8; 32], u64)>,
        request: JobListRequest,
        caller_writer: Option<u64>,
        cancel: &CancellationToken,
    ) -> Result<JobListPage> {
        self.reference_page(
            store,
            viewer,
            ChildrenAuthority {
                caller,
                foreign,
                caller_writer,
            },
            request,
            cancel,
            None,
        )
    }

    /// Reference page for a routed child published privately by this caller at this parent.
    /// Recheck the original creation key in the same snapshot as membership and disclosure.
    #[allow(clippy::too_many_arguments)]
    pub fn private_child_turn_timeline_page(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        child: (&AgentExecutionBinding, [u8; 32], u64),
        creation_key: &aw_control::OperationKey,
        request: JobListRequest,
        caller_writer: u64,
        cancel: &CancellationToken,
    ) -> Result<JobListPage> {
        self.reference_page(
            store,
            viewer,
            ChildrenAuthority {
                caller,
                foreign: Some(child),
                caller_writer: Some(caller_writer),
            },
            request,
            cancel,
            Some(creation_key),
        )
    }

    fn reference_page(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        authority: ChildrenAuthority<'_>,
        request: JobListRequest,
        cancel: &CancellationToken,
        creation_key: Option<&aw_control::OperationKey>,
    ) -> Result<JobListPage> {
        let page = self.project_turn_page(
            store,
            viewer,
            authority,
            request,
            cancel,
            b"aw-turn-timeline-page-v1\0",
            creation_key,
            |_, _| Ok(|_: &OrderedTurn| Ok(())),
        )?;
        Ok(JobListPage {
            items: page.items.into_iter().map(|(item, ())| item).collect(),
            next_cursor: page.next_cursor,
        })
    }

    /// Current authorized fields for members at the original membership cut.
    /// This cursor domain is separate from the reference-only projection.
    #[allow(clippy::too_many_arguments)]
    pub fn turn_timeline_snapshot(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        foreign: Option<(&AgentExecutionBinding, [u8; 32], u64)>,
        request: JobListRequest,
        caller_writer: Option<u64>,
        cancel: &CancellationToken,
    ) -> Result<TurnTimelinePage> {
        Ok(self
            .capture_metadata(
                store,
                viewer,
                caller,
                foreign,
                request,
                caller_writer,
                cancel,
                false,
            )?
            .into_snapshot())
    }

    /// Capture a private render plan. Only the final Store check can approve
    /// the examined prefix, continuation, EOF or byte-limit diagnostic.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_turn_timeline(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        foreign: Option<(&AgentExecutionBinding, [u8; 32], u64)>,
        request: JobListRequest,
        caller_writer: Option<u64>,
        cancel: &CancellationToken,
    ) -> Result<PreparedTurnTimeline> {
        self.capture_metadata(
            store,
            viewer,
            caller,
            foreign,
            request,
            caller_writer,
            cancel,
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn capture_metadata(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        foreign: Option<(&AgentExecutionBinding, [u8; 32], u64)>,
        request: JobListRequest,
        caller_writer: Option<u64>,
        cancel: &CancellationToken,
        bind_origin: bool,
    ) -> Result<PreparedTurnTimeline> {
        let page = self.project_turn_page(
            store,
            viewer,
            ChildrenAuthority {
                caller,
                foreign,
                caller_writer,
            },
            request,
            cancel,
            METADATA_DOMAIN,
            None,
            |tx, dest| {
                let rev = agent_owner::revision(tx, dest)?;
                let store_id = StoreId::load(tx)?;
                Ok(move |row: &OrderedTurn| Ok((rev, row.fields_in(&store_id, bind_origin)?)))
            },
        )?;
        Ok(PreparedTurnTimeline::from_projection(page))
    }

    #[allow(clippy::too_many_arguments)]
    fn project_turn_page<F, T>(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        authority: ChildrenAuthority<'_>,
        request: JobListRequest,
        cancel: &CancellationToken,
        domain: &[u8],
        creation_key: Option<&aw_control::OperationKey>,
        prepare: impl FnOnce(&rusqlite::Connection, AgentKey<'_>) -> Result<F>,
    ) -> Result<ProjectedPage<T>>
    where
        F: Fn(&OrderedTurn) -> Result<T>,
    {
        let check = || check_cancelled(cancel, None);
        check()?;
        if !(1..=MAX_JOB_LIST_PAGE).contains(&request.limit) {
            return Err(UNAVAILABLE);
        }
        let mut conn = store.connection()?;
        let tx = db(conn.transaction())?;
        let verified = (|| {
            let origin_ref = authority.caller.canonical_ref();
            let (binding, mut scope) = self.children_authority_anchor(
                &tx,
                viewer,
                authority,
                request.authority_fingerprint,
                domain,
                cancel,
            )?;
            let dest_ref = root_ref(&binding);
            if let Some(key) = creation_key {
                let child = crate::host_operation::created_child_in(&tx, viewer, origin_ref, key)?;
                if child.as_str() != dest_ref {
                    return Err(UNAVAILABLE);
                }
                scope.update(b"private-child-creation\0");
                scope.update(key.as_str().as_bytes());
            }
            let scope: [u8; 32] = scope.finalize().into();
            let previous = request
                .cursor
                .as_ref()
                .map(|token| {
                    Frontier::parse(
                        self.open_frame::<RAW, FRAME>(token, &scope)
                            .ok_or(UNAVAILABLE)?,
                    )
                })
                .transpose()?;
            let mode = previous
                .as_ref()
                .map_or(TimelineCut::FirstPage, |f| TimelineCut::Resume {
                    through: f.through,
                    proof: f.proof,
                });
            let dest = AgentKey::new(&binding.session_id, &binding.branch_id);
            let order = timeline_in(&tx, viewer, dest, &dest_ref, mode, &check)?;
            let start = match previous {
                None => 0,
                Some(f) => {
                    1 + order
                        .rows
                        .iter()
                        .position(|r| r.admission == f.admission && r.turn == f.turn)
                        .ok_or(UNAVAILABLE)?
                }
            };
            let window = PageWindow {
                scope,
                through: order.through,
                proof: order.proof,
                start,
                next: order
                    .rows
                    .get(start + request.limit)
                    .map(|row| (row.admission, row.turn)),
                request,
            };
            let project = prepare(&tx, dest)?;
            let mut rows = Vec::new();
            for row in order
                .rows
                .into_iter()
                .skip(start)
                .take(window.request.limit)
            {
                check()?;
                let fields = project(&row)?;
                let frontier = Frontier {
                    through: order.through,
                    admission: row.admission,
                    turn: row.turn,
                    proof: order.proof,
                };
                rows.push((row.reference, frontier, fields));
            }
            Ok((rows, window))
        })();
        check()?;
        let (rows, window) = verified.map_err(|error| {
            if matches!(error, Error::Cancelled) {
                error
            } else {
                UNAVAILABLE
            }
        })?;
        db(tx.commit())?;
        check()?;
        self.reserve_seals(rows.len())?;
        let mut items = Vec::with_capacity(rows.len());
        for (reference, frontier, fields) in rows {
            check()?;
            items.push((
                JobListItem {
                    reference,
                    after_cursor: self.seal_frame::<RAW>(&window.scope, &frontier.frame())?,
                },
                fields,
            ));
        }
        let next_cursor = items
            .last()
            .filter(|_| window.next.is_some())
            .map(|(i, _)| i.after_cursor.clone());
        check()?;
        Ok(ProjectedPage {
            items,
            next_cursor,
            window,
        })
    }
}
