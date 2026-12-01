use super::*;
use crate::{
    PreparedTurnTimeline,
    TurnPageDecision::{self, *},
    TurnTimelinePage,
};

fn private(r: Result<TurnTimelinePage>) {
    assert!(
        matches!(r, Err(Error::Denied("Turn timeline page unavailable"))),
        "{r:?}"
    );
}
fn budget(r: Result<TurnTimelinePage>) {
    assert!(
        matches!(
            r,
            Err(Error::Limit("no jobs_list prefix fits with continuation"))
        ),
        "{r:?}"
    );
}

#[tokio::test]
async fn final_turn_page_binds_exact_window_rewinds_and_empty_cut() {
    let store = SessionStore::in_memory().unwrap();
    let owner = PrincipalId::new("local").unwrap();
    let (s, b) = store.create(&owner, "window", binding()).unwrap();
    let caller = exec(&store, &b);
    let pager = JobRootPager::new("finish".into()).unwrap();
    let cancel = CancellationToken::new();
    let prepare = |q: &JobListRequest| {
        pager
            .prepare_turn_timeline(&store, &owner, &caller, None, q.clone(), Some(1), &cancel)
            .unwrap()
    };
    let finish = |q: &JobListRequest, plan, decision| {
        pager.finish_turn_timeline(
            &store,
            &owner,
            &caller,
            None,
            q,
            Some(1),
            plan,
            decision,
            &cancel,
        )
    };
    let q = request(None, 3);
    let empty = prepare(&q);
    let (_, j) = store.activate(&owner, &s.id, &b.id).unwrap();
    for t in 1..=4 {
        start_turn(&j, &owner, t).await;
        finish_turn(&j, &owner, t).await;
    }
    let out = finish(&q, empty, Full).unwrap();
    assert!(
        out.items.is_empty() && out.next_cursor.is_none(),
        "new admissions cannot create old lookahead"
    );

    let plan = prepare(&q);
    let cursor = plan.preview().items[0].after_cursor.clone();
    store.create(&owner, "unrelated", binding()).unwrap();
    let page = finish(&q, plan, MarkerLimit { returned: 1 }).unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.next_cursor.as_ref(), Some(&cursor));
    let after = request(Some(&cursor), 3);
    let rest = finish(&after, prepare(&after), Full).unwrap();
    assert_eq!(
        rest.items
            .iter()
            .map(|r| r.reference.clone())
            .collect::<Vec<_>>(),
        [3, 2, 1].map(|t| format!("{}/t:{t}", caller.canonical_ref()))
    );
    assert!(rest.next_cursor.is_none());
    for bad in [
        MarkerLimit { returned: 1 },
        RowLimit {
            returned: 1,
            examined: 1,
        },
        RowLimit {
            returned: 1,
            examined: 4,
        },
        RowLimit {
            returned: 0,
            examined: 0,
        },
    ] {
        private(finish(&after, prepare(&after), bad));
    }
    budget(finish(&q, prepare(&q), MarkerLimit { returned: 0 }));
    budget(finish(
        &q,
        prepare(&q),
        RowLimit {
            returned: 0,
            examined: 1,
        },
    ));
    let clipped = finish(
        &after,
        prepare(&after),
        RowLimit {
            returned: 1,
            examined: 2,
        },
    )
    .unwrap();
    assert_eq!(
        clipped.next_cursor.as_ref(),
        Some(&clipped.items[0].after_cursor)
    );

    // Scope, input position and page size cannot be transplanted.
    private(finish(&after, prepare(&q), Full));
    private(finish(&request(None, 1), prepare(&q), Full));
    private(finish(
        &JobListRequest {
            authority_fingerprint: [9; 32],
            ..q.clone()
        },
        prepare(&q),
        Full,
    ));
    let other = JobRootPager::new("finish".into()).unwrap();
    private(other.finish_turn_timeline(
        &store,
        &owner,
        &caller,
        None,
        &q,
        Some(1),
        prepare(&q),
        Full,
        &cancel,
    ));
    let first = prepare(&q);
    let nofit = prepare(&q);
    start_turn(&j, &owner, 5).await; // same old members but the output rev changed
    private(finish(&q, first, Full));
    private(finish(
        &q,
        nofit,
        RowLimit {
            returned: 0,
            examined: 1,
        },
    ));
    let current = prepare(&q);
    finish_turn(&j, &owner, 5).await;
    private(finish(&q, current, Full));
    let stale = prepare(&q);
    store
        .connection()
        .unwrap()
        .execute(
            "UPDATE store_meta SET value='2' WHERE key='restore_generation'",
            [],
        )
        .unwrap();
    private(finish(&q, stale, Full));
    let cancelled = prepare(&q);
    cancel.cancel();
    assert!(matches!(finish(&q, cancelled, Full), Err(Error::Cancelled)));
}

struct Sealed {
    store: SessionStore,
    owner: PrincipalId,
    viewer: PrincipalId,
    source: crate::BranchInfo,
    group: crate::PrincipalGroupInfo,
    caller: AgentExecutionBinding,
    dest: AgentExecutionBinding,
    pager: JobRootPager,
    cancel: CancellationToken,
}

impl Sealed {
    async fn new() -> Self {
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("local").unwrap();
        let viewer = PrincipalId::new("viewer").unwrap();
        let group = store
            .create_principal_group(&owner, None, "readers", std::slice::from_ref(&viewer))
            .unwrap();
        let (s, source) = store.create(&owner, "source", binding()).unwrap();
        let (_, j) = store.activate(&owner, &s.id, &source.id).unwrap();
        for t in 1..=3 {
            start_turn(&j, &owner, t).await;
            finish_turn(&j, &owner, t).await;
        }
        let (_, b) = store
            .create_agent_from_agent_history(
                &owner,
                &s.id,
                &source.id,
                "sealed",
                binding(),
                AgentHistoryForkAccess::Custom(vec![crate::AgentCreateAccessGrant {
                    principal: group.reference.clone(),
                    permissions: crate::AgentPermissions::VIEW_ONLY,
                }]),
            )
            .unwrap();
        let (_, cb) = store.create(&viewer, "caller", binding()).unwrap();
        let caller = exec(&store, &cb);
        let dest = exec(&store, &b);
        Self {
            store,
            owner,
            viewer,
            source,
            group,
            caller,
            dest,
            pager: JobRootPager::new("foreign".into()).unwrap(),
            cancel: CancellationToken::new(),
        }
    }
    fn prepare(&self, q: &JobListRequest) -> PreparedTurnTimeline {
        self.pager
            .prepare_turn_timeline(
                &self.store,
                &self.viewer,
                &self.caller,
                Some((&self.dest, [3; 32], 1)),
                q.clone(),
                Some(1),
                &self.cancel,
            )
            .unwrap()
    }
    fn finish(
        &self,
        q: &JobListRequest,
        plan: PreparedTurnTimeline,
        decision: TurnPageDecision,
    ) -> Result<TurnTimelinePage> {
        self.pager.finish_turn_timeline(
            &self.store,
            &self.viewer,
            &self.caller,
            Some((&self.dest, [3; 32], 1)),
            q,
            Some(1),
            plan,
            decision,
            &self.cancel,
        )
    }
    fn source_view(&self, allow: bool) {
        let s = &self.source.session_id;
        let b = &self.source.id;
        let rev = self.store.agent_public_revision(&self.owner, s, b).unwrap();
        self.store
            .set_agent_collaboration_access(
                &self.owner,
                s,
                b,
                &self.viewer,
                crate::SessionParticipationPermissions {
                    view: allow,
                    ..Default::default()
                },
                rev,
            )
            .unwrap();
    }
    fn source_node(&self, allow: bool) {
        self.store
            .grant(
                &self.owner,
                &self.source.session_id,
                &self.viewer,
                allow.then_some(false),
            )
            .unwrap();
    }
}

#[tokio::test]
async fn final_turn_page_cannot_reuse_equal_provenance_after_source_regrant() {
    let f = Sealed::new().await;
    let q = request(None, 2);
    let redacted = f.prepare(&q);
    assert!(redacted.preview().items[0]
        .fact
        .as_ref()
        .unwrap()
        .provenance
        .is_none());
    f.source_view(true); // View alone does not release actor or time
    assert!(f.finish(&q, redacted, Full).is_ok());
    let redacted = f.prepare(&q);
    f.source_node(true);
    private(f.finish(
        &q,
        redacted,
        RowLimit {
            returned: 0,
            examined: 1,
        },
    ));
    let withdrawn = f.prepare(&q);
    let stale = f.prepare(&q);
    let stale_limit = f.prepare(&q);
    let facts: Vec<_> = stale
        .preview()
        .items
        .iter()
        .map(|r| (r.rev, r.fact.clone()))
        .collect();
    assert!(facts
        .iter()
        .all(|(_, f)| f.as_ref().unwrap().provenance.is_some()));
    f.source_node(false);
    private(f.finish(&q, withdrawn, Full));
    f.source_node(true);
    let fresh = f.prepare(&q);
    assert_eq!(
        fresh
            .preview()
            .items
            .iter()
            .map(|r| (r.rev, r.fact.clone()))
            .collect::<Vec<_>>(),
        facts
    );
    private(f.finish(&q, stale, Full));
    private(f.finish(&q, stale_limit, MarkerLimit { returned: 0 }));
    assert!(f.finish(&q, fresh, Full).is_ok());
    let stale_view = f.prepare(&q);
    f.source_view(false);
    f.source_view(true);
    private(f.finish(
        &q,
        stale_view,
        RowLimit {
            returned: 1,
            examined: 2,
        },
    ));
    let fresh = f.prepare(&q);
    assert!(f.finish(&q, fresh, Full).is_ok());
    private(f.pager.finish_turn_timeline(
        &f.store,
        &f.viewer,
        &f.caller,
        Some((&f.dest, [4; 32], 1)),
        &q,
        Some(1),
        f.prepare(&q),
        Full,
        &f.cancel,
    ));
    private(f.pager.finish_turn_timeline(
        &f.store,
        &f.viewer,
        &f.dest,
        None,
        &q,
        Some(1),
        f.prepare(&q),
        Full,
        &f.cancel,
    ));
}

#[tokio::test]
async fn final_turn_page_checks_only_the_measured_fields_and_real_lookahead() {
    let f = Sealed::new().await;
    let q = request(None, 2);
    f.source_view(true);
    f.source_node(true);
    let full = f.prepare(&q);
    let rewind = f.prepare(&q);
    let nofit = f.prepare(&q);
    let stopped = f.prepare(&q);
    // Row 1 is only the natural lookahead. Cannot approve a natural marker,
    // even a limit diagnostic, if that concrete typed row is unprojectable.
    let corrupt = |t| {
        f.store.connection().unwrap().execute_batch(&format!("CREATE TEMP VIEW nodes AS SELECT seq,id,session_id,parent_id,kind,created_at,actor,
        CASE WHEN kind='turn' AND json_extract(payload,'$.id')={t} THEN json_remove(payload,'$.outcome') ELSE payload END AS payload FROM main.nodes")).unwrap()
    };
    let restore = || {
        f.store
            .connection()
            .unwrap()
            .execute_batch("DROP VIEW temp.nodes")
            .unwrap()
    };
    corrupt(1);
    private(f.finish(&q, full, Full));
    private(f.finish(&q, rewind, MarkerLimit { returned: 1 }));
    private(f.finish(&q, nofit, MarkerLimit { returned: 0 }));
    let expected = stopped.preview().items[0].after_cursor.clone();
    let ok = f
        .finish(
            &q,
            stopped,
            RowLimit {
                returned: 1,
                examined: 2,
            },
        )
        .unwrap();
    assert_eq!(ok.next_cursor, Some(expected));
    restore();

    // Row 2 was measured but not returned. A renderer cannot rewind past
    // changed attribution, or publish a limit inferred from the stale bytes.
    let rewind = f.prepare(&q);
    let nofit = f.prepare(&q);
    let before = f.prepare(&q);
    f.store.connection().unwrap().execute_batch("CREATE TEMP VIEW nodes AS SELECT seq,id,session_id,parent_id,kind,actor,
        CASE WHEN kind='turn' AND json_extract(payload,'$.id')=2 THEN created_at+1 ELSE created_at END AS created_at,payload FROM main.nodes").unwrap();
    private(f.finish(
        &q,
        rewind,
        RowLimit {
            returned: 1,
            examined: 2,
        },
    ));
    private(f.finish(
        &q,
        nofit,
        RowLimit {
            returned: 0,
            examined: 2,
        },
    ));
    budget(f.finish(
        &q,
        before,
        RowLimit {
            returned: 0,
            examined: 1,
        },
    ));
    restore();
}

#[tokio::test]
async fn final_turn_page_rechecks_empty_resumed_eof_and_denies_regranted_membership() {
    let f = Sealed::new().await;
    let q = request(None, 3);
    // Neither capture nor final lookahead may read unattributed payload,
    // actor or creation time. Only original ordinal/outcome are available.
    f.store
        .connection()
        .unwrap()
        .execute_batch(
            "CREATE TEMP VIEW nodes AS SELECT seq,id,session_id,parent_id,kind,
        json('not-json') AS actor,json('not-json') AS created_at,
        json_object('id',json_extract(payload,'$.id'),'outcome',json_extract(payload,'$.outcome'),
        'turn_id',json_extract(payload,'$.turn_id')) AS payload FROM main.nodes",
        )
        .unwrap();
    let one = request(None, 1);
    assert!(f
        .finish(&one, f.prepare(&one), Full)
        .unwrap()
        .next_cursor
        .is_some());
    let end = f.finish(&q, f.prepare(&q), Full).unwrap();
    assert!(end.next_cursor.is_none());
    let eof = request(Some(&end.items[2].after_cursor), 2);
    let empty = f.prepare(&eof);
    assert!(empty.preview().items.is_empty());
    let during = f.prepare(&eof);
    let limit = f.prepare(&one);
    f.store
        .connection()
        .unwrap()
        .execute_batch("DROP VIEW temp.nodes")
        .unwrap();
    let edit = |rev, members: &[PrincipalId]| {
        f.store
            .edit_principal_group(
                &f.owner,
                Some(&f.group.domain_handle),
                &f.group.principal_handle,
                None,
                Some(members),
                rev,
            )
            .unwrap()
            .rev
    };
    let removed = edit(f.group.rev, &[]);
    private(f.finish(&eof, during, Full));
    private(f.finish(&one, limit, MarkerLimit { returned: 0 }));
    edit(removed, std::slice::from_ref(&f.viewer));
    private(f.finish(&eof, empty, Full));
    assert!(f.finish(&one, f.prepare(&one), Full).is_ok());
}
