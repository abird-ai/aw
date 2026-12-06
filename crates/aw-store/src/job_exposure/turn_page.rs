//! Original Turn -> published finite Job edges. No target/lifecycle reads.

use super::{
    agent_page::ChildrenAuthority, check_cancelled, db, exact_view_binding, original_publication,
    AgentBindingInfo, AgentExecutionBinding, CancellationToken, Digest, Error, JobExposureListItem,
    JobListPage, JobListRequest, JobRootPager, PrincipalId, Result, SessionStore, StoreScope,
};
use aw_control::{
    job_contracts::payload::{ListChildrenRequest, MAX_CHILDREN},
    TurnRef,
};
use aw_tools::{filesystem::job_manager::MAX_JOB_LIST_PAGE, jobs_list::AgentChildrenPage};
use rusqlite::{params, Transaction};

/// Attached origin and live target registration for a direct Turn listing. Both Agent
/// Views and the Turn's current history disclosure are proved in the Store.
#[derive(Clone, Copy)]
pub struct HostTurnListing<'a> {
    pub origin_ref: &'a str,
    pub target: &'a AgentExecutionBinding,
    pub route: [u8; 32],
    pub writer_epoch: u64,
}

impl HostTurnListing<'_> {
    fn turn_id(self, turn: &TurnRef) -> Result<u64> {
        if self.target.canonical_ref() != turn.agent_ref() || self.route == [0; 32] {
            return Err(Error::Denied("Turn child anchor unavailable"));
        }
        Ok(turn.turn_id())
    }
}

enum TurnListing<'a> {
    Host(HostTurnListing<'a>),
    Children(&'a AgentExecutionBinding, Option<u64>),
    RoutedChildren(ChildrenAuthority<'a>),
    Tree(ChildrenAuthority<'a>),
}

struct TurnAnchor {
    binding: AgentBindingInfo,
    local: bool,
    scope: [u8; 32],
}

impl JobRootPager {
    fn turn_anchor(
        &self,
        tx: &Transaction<'_>,
        viewer: &PrincipalId,
        owner: &AgentExecutionBinding,
        turn_id: u64,
        grant: [u8; 32],
        cancel: &CancellationToken,
    ) -> Result<TurnAnchor> {
        if turn_id == 0 || grant == [0; 32] {
            return Err(Error::Denied("invalid Turn children anchor"));
        }
        let (binding, access_generation) = exact_view_binding(tx, viewer, owner)?;
        let (local, disclosure_generation) = crate::history_owner::turn_children_origin(
            tx,
            viewer,
            crate::agent_owner::AgentKey::new(&binding.session_id, &binding.branch_id),
            turn_id,
            &|| check_cancelled(cancel, None),
        )?;
        let mut hash = self.caller_scope(
            b"aw-turn-children-v1\0",
            &StoreScope::load(tx)?,
            viewer,
            &binding,
            grant,
        );
        hash.update(access_generation);
        hash.update(disclosure_generation);
        hash.update(turn_id.to_be_bytes());
        hash.update([u8::from(local)]);
        Ok(TurnAnchor {
            binding,
            local,
            scope: hash.finalize().into(),
        })
    }

    fn listing_anchor(
        &self,
        tx: &Transaction<'_>,
        viewer: &PrincipalId,
        listing: TurnListing<'_>,
        turn: u64,
        grant: [u8; 32],
        cancel: &CancellationToken,
    ) -> Result<TurnAnchor> {
        let (binding, mut hash) = match listing {
            TurnListing::Children(owner, writer) => {
                let mut anchor = self.turn_anchor(tx, viewer, owner, turn, grant, cancel)?;
                if let Some(epoch) = writer {
                    crate::workspace_writer::verify_writer_epoch_for_session(
                        tx,
                        owner.session_id(),
                        epoch,
                    )?;
                    let mut hash = super::Sha256::new();
                    hash.update(b"aw-admitted-turn-children-v1\0");
                    hash.update(anchor.scope);
                    hash.update(epoch.to_be_bytes());
                    anchor.scope = hash.finalize().into();
                }
                return Ok(anchor);
            }
            TurnListing::RoutedChildren(a) => self.children_authority_anchor(
                tx,
                viewer,
                a,
                grant,
                b"aw-routed-turn-children-v1\0",
                cancel,
            )?,
            TurnListing::Tree(a) => {
                self.children_authority_anchor(tx, viewer, a, grant, b"aw-turn-tree-v1\0", cancel)?
            }
            TurnListing::Host(host) => {
                let authority = crate::turn_observation::authorize_read_in(
                    tx,
                    viewer,
                    host.origin_ref,
                    host.target.canonical_ref(),
                )?;
                if authority.session != host.target.session_id()
                    || authority.branch != host.target.branch_id()
                {
                    return Err(Error::Denied("Turn child anchor unavailable"));
                }
                crate::workspace_writer::verify_writer_epoch_for_session(
                    tx,
                    &authority.session,
                    host.writer_epoch,
                )?;
                let binding =
                    crate::agent_binding_unchecked(tx, &authority.session, &authority.branch)?;
                let mut hash = self.caller_scope(
                    b"aw-host-turn-children-v1\0",
                    &StoreScope::load(tx)?,
                    viewer,
                    &binding,
                    host.route,
                );
                hash.update(self.instance);
                hash.update((host.origin_ref.len() as u64).to_be_bytes());
                hash.update(host.origin_ref.as_bytes());
                hash.update(authority.origin.access_generation);
                hash.update(authority.target.access_generation);
                hash.update(host.writer_epoch.to_be_bytes());
                (binding, hash)
            }
        };
        let (local, disclosure) = crate::history_owner::turn_children_origin(
            tx,
            viewer,
            crate::agent_owner::AgentKey::new(&binding.session_id, &binding.branch_id),
            turn,
            &|| check_cancelled(cancel, None),
        )?;
        check_cancelled(cancel, None)?;
        hash.update(turn.to_be_bytes());
        hash.update([u8::from(local)]);
        hash.update(disclosure);
        Ok(TurnAnchor {
            binding,
            local,
            scope: hash.finalize().into(),
        })
    }

    /// Read the bounded publication slice under the attached caller's current
    /// access to its origin and the target. Project live membership before release.
    pub fn host_turn_children_page(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        host: HostTurnListing<'_>,
        request: &ListChildrenRequest,
        cancel: &CancellationToken,
    ) -> Result<AgentChildrenPage> {
        request
            .params()
            .map_err(|_| Error::Denied("invalid Turn children request"))?;
        let turn = host.turn_id(&request.turn)?;
        self.turn_listing_page(
            store,
            viewer,
            TurnListing::Host(host),
            turn,
            JobListRequest {
                limit: usize::from(request.limit),
                cursor: request.cursor.clone(),
                authority_fingerprint: host.route,
            },
            false,
            cancel,
        )
    }

    /// Authorize an exact Turn before probing its finite manager. Recheck this
    /// proof together with the original publication before releasing the result.
    pub fn host_turn_children_scope(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        host: HostTurnListing<'_>,
        turn: &TurnRef,
        cancel: &CancellationToken,
    ) -> Result<[u8; 32]> {
        self.turn_listing_scope(
            store,
            viewer,
            TurnListing::Host(host),
            host.turn_id(turn)?,
            host.route,
            cancel,
        )
    }

    /// Recheck the page proof and each live manager's original publication in
    /// one read snapshot, including the disclosure scope of empty pages.
    #[allow(clippy::too_many_arguments)]
    pub fn verify_host_turn_children<'a>(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        host: HostTurnListing<'_>,
        turn: &TurnRef,
        proof: [u8; 32],
        jobs: impl IntoIterator<Item = (&'a str, &'a str)>,
        cancel: &CancellationToken,
    ) -> Result<()> {
        check_cancelled(cancel, None)?;
        let id = host.turn_id(turn)?;
        let mut connection = store.connection()?;
        check_cancelled(cancel, None)?;
        let tx = db(connection.transaction())?;
        let anchor =
            self.listing_anchor(&tx, viewer, TurnListing::Host(host), id, host.route, cancel)?;
        if anchor.scope != proof {
            return Err(Error::Denied("Turn child listing authority changed"));
        }
        let prefix = format!("{}/j:", turn.as_str());
        for (index, (reference, producer)) in jobs.into_iter().enumerate() {
            check_cancelled(cancel, None)?;
            if !anchor.local || index >= MAX_CHILDREN || !reference.starts_with(&prefix) {
                return Err(Error::Denied("unexpected Turn child publication"));
            }
            original_publication(&tx, producer, &anchor.binding, self.generation(), reference)?;
        }
        db(tx.commit())?;
        check_cancelled(cancel, None)
    }

    /// Recheck the routed Turn disclosure, independent of finite child membership.
    #[allow(clippy::too_many_arguments)]
    pub fn routed_turn_children_scope(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        target: &AgentExecutionBinding,
        route: [u8; 32],
        target_writer: u64,
        turn: u64,
        grant: [u8; 32],
        caller_writer: Option<u64>,
        cancel: &CancellationToken,
    ) -> Result<[u8; 32]> {
        self.turn_listing_scope(
            store,
            viewer,
            TurnListing::RoutedChildren(ChildrenAuthority {
                caller,
                foreign: Some((target, route, target_writer)),
                caller_writer,
            }),
            turn,
            grant,
            cancel,
        )
    }

    /// Revalidate the selected Turn tree, including an inherited or empty root set.
    #[allow(clippy::too_many_arguments)]
    pub fn turn_tree_scope(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        foreign: Option<(&AgentExecutionBinding, [u8; 32], u64)>,
        turn: u64,
        grant: [u8; 32],
        caller_writer: Option<u64>,
        cancel: &CancellationToken,
    ) -> Result<[u8; 32]> {
        self.turn_listing_scope(
            store,
            viewer,
            TurnListing::Tree(ChildrenAuthority {
                caller,
                foreign,
                caller_writer,
            }),
            turn,
            grant,
            cancel,
        )
    }

    fn turn_listing_scope(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        listing: TurnListing<'_>,
        turn: u64,
        grant: [u8; 32],
        cancel: &CancellationToken,
    ) -> Result<[u8; 32]> {
        check_cancelled(cancel, None)?;
        let mut connection = store.connection()?;
        check_cancelled(cancel, None)?;
        let tx = db(connection.transaction())?;
        let anchor = self.listing_anchor(&tx, viewer, listing, turn, grant, cancel)?;
        db(tx.commit())?;
        check_cancelled(cancel, None)?;
        Ok(anchor.scope)
    }

    /// Only an original execution has finite children. The extra proven row, if
    /// present, goes to the host for its lookahead check, never to the output list.
    #[allow(clippy::too_many_arguments)]
    pub fn routed_turn_children_page(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        target: &AgentExecutionBinding,
        route: [u8; 32],
        target_writer: u64,
        turn: u64,
        request: JobListRequest,
        caller_writer: Option<u64>,
        cancel: &CancellationToken,
    ) -> Result<AgentChildrenPage> {
        self.turn_listing_page(
            store,
            viewer,
            TurnListing::RoutedChildren(ChildrenAuthority {
                caller,
                foreign: Some((target, route, target_writer)),
                caller_writer,
            }),
            turn,
            request,
            false,
            cancel,
        )
    }

    /// The host can revisit a cursor's exact publication to resume within its Graph,
    /// or skip the publication once that subtree is consumed.
    #[allow(clippy::too_many_arguments)]
    pub fn turn_tree_page(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        foreign: Option<(&AgentExecutionBinding, [u8; 32], u64)>,
        turn: u64,
        request: JobListRequest,
        caller_writer: Option<u64>,
        inclusive: bool,
        cancel: &CancellationToken,
    ) -> Result<AgentChildrenPage> {
        self.turn_listing_page(
            store,
            viewer,
            TurnListing::Tree(ChildrenAuthority {
                caller,
                foreign,
                caller_writer,
            }),
            turn,
            request,
            inclusive,
            cancel,
        )
    }

    /// Revalidate a page proof, including one for an empty/inherited Turn.
    /// Deliberately independent of child membership or unrelated Store activity.
    pub fn turn_children_scope(
        &self,
        store: &SessionStore,
        actor: &PrincipalId,
        owner: &AgentExecutionBinding,
        turn_id: u64,
        grant: [u8; 32],
    ) -> Result<[u8; 32]> {
        self.observed_turn_children_scope(
            store,
            actor,
            owner,
            turn_id,
            grant,
            None,
            &CancellationToken::new(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn observed_turn_children_scope(
        &self,
        store: &SessionStore,
        actor: &PrincipalId,
        owner: &AgentExecutionBinding,
        turn_id: u64,
        grant: [u8; 32],
        caller_writer: Option<u64>,
        cancel: &CancellationToken,
    ) -> Result<[u8; 32]> {
        self.turn_listing_scope(
            store,
            actor,
            TurnListing::Children(owner, caller_writer),
            turn_id,
            grant,
            cancel,
        )
    }

    pub fn turn_children_page(
        &self,
        store: &SessionStore,
        actor: &PrincipalId,
        owner: &AgentExecutionBinding,
        turn_id: u64,
        request: JobListRequest,
    ) -> Result<(JobListPage, [u8; 32])> {
        self.observed_turn_children_page(
            store,
            actor,
            owner,
            turn_id,
            request,
            None,
            &CancellationToken::new(),
        )
        .map(|p| (p.page, p.proof))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn observed_turn_children_page(
        &self,
        store: &SessionStore,
        actor: &PrincipalId,
        owner: &AgentExecutionBinding,
        turn_id: u64,
        request: JobListRequest,
        caller_writer: Option<u64>,
        cancel: &CancellationToken,
    ) -> Result<AgentChildrenPage> {
        self.turn_listing_page(
            store,
            actor,
            TurnListing::Children(owner, caller_writer),
            turn_id,
            request,
            false,
            cancel,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn turn_listing_page(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        listing: TurnListing<'_>,
        turn: u64,
        request: JobListRequest,
        inclusive: bool,
        cancel: &CancellationToken,
    ) -> Result<AgentChildrenPage> {
        let checkpoint = || check_cancelled(cancel, None);
        checkpoint()?;
        if !(1..=MAX_JOB_LIST_PAGE).contains(&request.limit) {
            return Err(Error::Denied("invalid Turn children page limit"));
        }
        if inclusive && request.cursor.is_none() {
            return Err(Error::Denied("inclusive Turn resume requires a cursor"));
        }
        let mut connection = store.connection()?;
        checkpoint()?;
        let tx = db(connection.transaction())?;
        let anchor = self.listing_anchor(
            &tx,
            viewer,
            listing,
            turn,
            request.authority_fingerprint,
            cancel,
        )?;
        let (page, lookahead_finite) = if !anchor.local {
            // Inherited Turns have no edges here, so they can never mint a cursor.
            if request.cursor.is_some() {
                return Err(Error::Denied("invalid or stale Turn children cursor"));
            }
            db(tx.commit())?;
            (
                JobListPage {
                    items: Vec::new(),
                    next_cursor: None,
                },
                None,
            )
        } else {
            let cursor = request.cursor.as_deref();
            let (through, ceiling) = match (inclusive, cursor) {
                (true, Some(cursor)) => self.decode(cursor, &anchor.scope)?,
                _ => self.child_range(&tx, cursor, &anchor.scope)?,
            };
            let rows = finite_publications(
                &tx,
                &anchor.binding,
                self.generation(),
                Some(turn),
                ceiling,
                request.limit + 1,
                checkpoint,
            )?;
            if inclusive && rows.first().map(|row| row.position) != Some(ceiling) {
                return Err(Error::Denied("Turn tree resume publication unavailable"));
            }
            db(tx.commit())?;
            checkpoint()?;
            let next = rows.get(request.limit).map(|row| row.canonical_ref.clone());
            (
                self.seal_page(&anchor.scope, through, rows, request.limit)?,
                next,
            )
        };
        checkpoint()?;
        Ok(AgentChildrenPage {
            page,
            lookahead_finite,
            statuses: Vec::new(),
            lookahead_agent: None,
            proof: anchor.scope,
        })
    }
}

// Check the raw slice before *any* closure probes; corrupt projections may
// violate the normal reservation cap. OFFSET visits at most MAX_EXPOSURES+1
// index entries even if every released reservation was marked published.
const OVERSIZED_SLICE_SQL: &str =
    "SELECT EXISTS(SELECT 1 FROM job_exposure_current INDEXED BY job_exposure_finite_page
    WHERE kind='finite' AND domain_handle=?1 AND identity_handle=?2 AND project_handle=?3
      AND generation=?4 AND state='published' LIMIT 1 OFFSET ?5)";

// The ref PK includes unlimited released reservations. Instead, seek the finite
// page index's published slice for this project/generation: at most MAX_EXPOSURES
// (8,192) entries, even across all Turns. Filter the Turn ref range there before
// the CROSS JOIN commit probes. Position is the reservation: position < ceiling
// is necessary, not sufficient; the first closure must be a publication <= ceiling.
// Without a publication-order index each page revisits that bounded slice and
// ranks eligible publications with a limit+1 top-K, not a whole-index sort.
const FINITE_PAGE_SQL: &str = "SELECT e.canonical_ref,r.actor,p.seq
    FROM job_exposure_current e INDEXED BY job_exposure_finite_page
    CROSS JOIN commit_log r ON r.seq=e.position
    CROSS JOIN commit_log p ON p.seq=(
        SELECT c.seq FROM commit_log c
        WHERE c.entity_type=r.entity_type AND c.entity_id=r.entity_id AND c.seq>r.seq
        ORDER BY c.seq LIMIT 1)
    WHERE e.kind='finite' AND e.domain_handle=?1 AND e.identity_handle=?2 AND e.project_handle=?3
      AND e.generation=?4 AND e.state='published' AND e.position<?9
      AND e.canonical_ref>=?5 AND e.canonical_ref<?6 AND e.session_id=?7 AND e.branch_id=?8
      AND r.kind='job.exposure.reserved' AND r.entity_type='job_exposure'
      AND p.kind='job.exposure.published' AND p.seq<=?9
    ORDER BY p.seq DESC LIMIT ?10";

pub(super) fn finite_publications(
    tx: &Transaction<'_>,
    binding: &AgentBindingInfo,
    generation: &str,
    turn_id: Option<u64>,
    ceiling: u64,
    limit: usize,
    checkpoint: impl Fn() -> Result<()>,
) -> Result<Vec<JobExposureListItem>> {
    checkpoint()?;
    let mut slice = db(tx.prepare_cached(OVERSIZED_SLICE_SQL))?;
    let oversized: bool = db(slice.query_row(
        params![
            binding.domain_handle,
            binding.identity_handle,
            binding.project_handle,
            generation,
            super::super::MAX_EXPOSURES
        ],
        |row| row.get(0),
    ))?;
    if oversized {
        return Err(Error::Limit("finite publication slice exceeds capacity"));
    }
    // ';' is the immediate successor of ':' under BINARY collation.
    let agent_ref = super::root_ref(binding);
    let prefix = match turn_id {
        Some(id) => format!("{agent_ref}/t:{id}/j"),
        None => format!("{agent_ref}/t"),
    };
    let lower = format!("{prefix}:");
    let upper = format!("{prefix};");
    checkpoint()?;
    let mut query = db(tx.prepare_cached(FINITE_PAGE_SQL))?;
    let candidates = db(query.query_map(
        params![
            binding.domain_handle,
            binding.identity_handle,
            binding.project_handle,
            generation,
            lower,
            upper,
            binding.session_id,
            binding.branch_id,
            ceiling,
            limit
        ],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, u64>(2)?,
            ))
        },
    ))?;
    let mut rows = Vec::with_capacity(limit);
    for row in candidates {
        checkpoint()?;
        let (reference, producer, published_at) = db(row)?;
        // A prefix locates candidates; it is not proof. Check direct canonical
        // shape, both immutable payloads' original parent, owner, actor and
        // generation, their hashed entity key and reservation/closure linkage.
        let (_, verified_at) =
            original_publication(tx, &producer, binding, generation, &reference)?;
        if verified_at != published_at {
            return Err(Error::Denied("finite child publication mismatch"));
        }
        rows.push(JobExposureListItem {
            canonical_ref: reference,
            position: verified_at,
        });
    }
    checkpoint()?;
    Ok(rows)
}

#[cfg(test)]
#[test]
fn turn_children_page_plan_uses_bounded_published_slice_and_commit_probes() {
    let store = SessionStore::in_memory().unwrap();
    let connection = store.connection().unwrap();
    let mut explain = connection
        .prepare(&format!("EXPLAIN QUERY PLAN {FINITE_PAGE_SQL}"))
        .unwrap();
    let plan = explain
        .query_map(
            params![
                "d",
                "i",
                "p",
                "gen",
                "/a/t:1/j:",
                "/a/t:1/j;",
                "s",
                "b",
                10,
                2
            ],
            |r| r.get::<_, String>(3),
        )
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap()
        .join("\n");
    assert!(
        plan.contains(concat!(
            "job_exposure_finite_page (domain_handle=? AND identity_handle=? ",
            "AND project_handle=? AND generation=? AND state=? AND position<?)"
        )),
        "{plan}"
    );
    assert!(plan.contains("commit_log_by_entity"), "{plan}");
    assert!(!plan.contains("SCAN "), "{plan}");
}
