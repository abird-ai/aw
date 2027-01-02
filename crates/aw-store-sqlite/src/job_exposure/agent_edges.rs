//! Direct Agent edges require original local Session publication AND delegation admission.

use super::{
    check_cancelled, db, root_ref, AgentBindingInfo, ChildKey, ChildRange, ChildRow, Error,
    PrincipalId, Result, StorePos,
};
use crate::{agent_owner, SessionParticipationAction};
use aw_agent_core::CancellationToken;
use aw_tools::filesystem::job_manager::MAX_JOB_LIST_PAGE;
use rusqlite::{params, Transaction};
use std::cmp::Reverse;
use std::collections::BTreeSet;

// A Session admits at most MAX_SESSION_NODES local Turn starts, one delegation
// root per exact Agent/Turn, 32 creations per root, plus (for descendants) the
// original shared root. Never trust an oversized legacy/imported relation set
// enough to return a partial page. The parent index does not order publication.
pub(super) const MAX_RELATIONS: usize = (crate::MAX_SESSION_NODES + 1) * 32;

// Use a LEFT join for each proof: even an ineligible relation consumes one
// scan slot. No sort/spool of the child set, and the hard cap is on actual
// relation probes, not the number of *matching* or authorized rows.
macro_rules! edge_query {
    ($index:literal, $tail:literal) => { concat!(
        "SELECT e.position, e.canonical_ref, d.child_session_id, a.branch_id, p.seq
         FROM subagent_sessions d ", $index, "
         LEFT JOIN commit_log c ON c.seq=(SELECT seq FROM commit_log
             WHERE entity_type='session' AND entity_id=d.child_session_id ORDER BY seq LIMIT 1)
           AND c.kind='session.created' AND c.seq<=?4
           AND c.store_id=(SELECT value FROM store_meta WHERE key='store_id')
           AND json_extract(c.payload_json,'$.session_id')=d.child_session_id
         LEFT JOIN commit_log p ON p.seq=(SELECT seq FROM commit_log
             WHERE entity_type='subagent' AND entity_id=d.id ORDER BY seq LIMIT 1)
           AND p.kind='subagent.admitted' AND p.store_id=c.store_id AND p.seq>c.seq AND p.seq<=?5
           AND json_extract(p.payload_json,'$.parent_session_id')=d.parent_session_id
           AND json_extract(p.payload_json,'$.parent_branch_id')=d.parent_branch_id
           AND json_extract(p.payload_json,'$.parent_turn_id')=d.parent_turn_id
           AND json_extract(p.payload_json,'$.child_session_id')=d.child_session_id
         LEFT JOIN job_exposure_current e ON p.seq IS NOT NULL AND e.position=c.seq
           AND e.kind='agent' AND e.generation='' AND e.state='published' AND e.writer_epoch IS NULL
           AND e.session_id=d.child_session_id AND e.branch_id=json_extract(c.payload_json,'$.branch_id')
           AND NOT EXISTS(SELECT 1 FROM commit_log
               WHERE entity_type='branch' AND entity_id=e.branch_id AND seq<c.seq)
         LEFT JOIN agent_state_current a ON a.session_id=e.session_id AND a.branch_id=e.branch_id
           AND a.parent_agent_ref=?3 AND a.domain_handle=e.domain_handle
           AND a.identity_handle=e.identity_handle AND a.project_handle=e.project_handle
           AND e.canonical_ref=('/d:' || a.domain_handle || '/i:' || a.identity_handle ||
               '/p:' || a.project_handle || '/a:' || a.agent_handle)
         WHERE d.parent_session_id=?1 AND d.parent_branch_id=?2 ", $tail)
    };
}

const RELATIONS: &str = edge_query!(
    "INDEXED BY subagent_sessions_parent",
    "ORDER BY d.created_at DESC LIMIT ?6"
);
const EXACT: &str = edge_query!(
    "",
    "AND d.child_session_id=(SELECT session_id FROM job_exposure_current
    WHERE kind='agent' AND generation='' AND canonical_ref=?6) AND e.canonical_ref=?6"
);

fn visible_generation(
    tx: &Transaction<'_>,
    viewer: &PrincipalId,
    row: &rusqlite::Row<'_>,
) -> Result<Option<[u8; 32]>> {
    // Non-null only if publication, admission, exposure AND owner all matched.
    let Some(branch) = db(row.get::<_, Option<String>>(3))? else {
        return Ok(None);
    };
    let session: String = db(row.get(2))?;
    match agent_owner::authorize_access(
        tx,
        viewer,
        agent_owner::AgentKey::new(&session, &branch),
        SessionParticipationAction::View,
    ) {
        Ok(access) => Ok(Some(access.access_generation)),
        // A per-target authority dependency/manifest bound means View could
        // not be established. Exposing that failure would distinguish this
        // private child from an absent one. Do not mask pager or Store errors.
        Err(Error::Denied(_) | Error::Limit(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

fn scan_checkpoint(
    rows: usize,
    cancel: &CancellationToken,
    causal: Option<&CancellationToken>,
) -> Result<()> {
    if rows.is_multiple_of(32) {
        check_cancelled(cancel, causal)?;
    }
    Ok(())
}

/// Caller already reauthorized the exact anchor in this transaction. Wall
/// time only hints which candidates to probe first. Original Session creation
/// orders them; the separate admission position must be <= the snapshot head.
#[allow(clippy::too_many_arguments)]
pub(super) fn direct_agent_children(
    tx: &Transaction<'_>,
    viewer: &PrincipalId,
    parent: &AgentBindingInfo,
    through: StorePos,
    range: &ChildRange,
    limit: usize,
    cancel: &CancellationToken,
    causal: Option<&CancellationToken>,
    remaining: &mut usize,
) -> Result<Vec<ChildRow>> {
    if !(1..=MAX_JOB_LIST_PAGE + 1).contains(&limit) || range.ceiling > through.get() {
        return Err(Error::Denied("invalid direct Agent page range"));
    }
    check_cancelled(cancel, causal)?;
    if range.ceiling == 0 {
        return Ok(Vec::new()); // publication positions are positive
    }
    let budget = (*remaining).min(MAX_RELATIONS);
    let mut query = db(tx.prepare_cached(RELATIONS))?;
    let mut rows = db(query.query(params![
        parent.session_id,
        parent.branch_id,
        root_ref(parent),
        range.ceiling,
        through.get(),
        budget + 1
    ]))?;
    let mut top = BTreeSet::new();
    let mut scanned = 0;
    while let Some(row) = db(rows.next())? {
        scanned += 1;
        scan_checkpoint(scanned, cancel, causal)?;
        if scanned > budget {
            return Err(Error::Limit("unsupported Agent children page"));
        }
        let Some(position) = db(row.get::<_, Option<u64>>(0))? else {
            continue;
        };
        // At the boundary, seek strictly past the last reference even
        // if its View has since been withdrawn.
        let reference: String = db(row.get(1))?;
        if position == range.ceiling && reference <= range.reference {
            continue;
        }
        let candidate = (Reverse(position), reference, db(row.get::<_, u64>(4))?);
        if top.len() == limit && top.last().is_some_and(|worst| candidate >= *worst) {
            continue;
        }
        if visible_generation(tx, viewer, row)?.is_some() {
            top.insert(candidate);
            if top.len() > limit {
                top.pop_last();
            }
        }
    }
    *remaining -= scanned;
    let items = top
        .into_iter()
        .map(|(Reverse(position), canonical_ref, identity)| ChildRow {
            canonical_ref,
            key: ChildKey { position, identity },
        })
        .collect();
    check_cancelled(cancel, causal)?;
    Ok(items)
}

pub(super) struct ProvenEdge {
    pub session: String,
    pub branch: String,
    pub creation: u64,
    pub admission: u64,
    pub view: [u8; 32],
}

/// One original admission and creation at the cut; current direct edge and View.
pub(super) fn exact_edge(
    tx: &Transaction<'_>,
    viewer: &PrincipalId,
    parent: &AgentBindingInfo,
    child_ref: &str,
    through: StorePos,
) -> Result<Option<ProvenEdge>> {
    if child_ref.len() > aw_tools::execution_ref::MAX_REF_BYTES {
        return Ok(None);
    }
    let mut query = db(tx.prepare_cached(EXACT))?;
    let mut rows = db(query.query(params![
        parent.session_id,
        parent.branch_id,
        root_ref(parent),
        through.get(),
        through.get(),
        child_ref
    ]))?;
    let Some(row) = db(rows.next())? else {
        return Ok(None);
    };
    let Some(view) = visible_generation(tx, viewer, row)? else {
        return Ok(None);
    };
    Ok(Some(ProvenEdge {
        session: db(row.get(2))?,
        branch: db(row.get(3))?,
        creation: db(row.get(0))?,
        admission: db(row.get(4))?,
        view,
    }))
}

/// Point proof for final disclosure; never enumerates the parent or returns status.
pub(super) fn direct_agent_child_generation(
    tx: &Transaction<'_>,
    viewer: &PrincipalId,
    parent: &AgentBindingInfo,
    child_ref: &str,
) -> Result<[u8; 32]> {
    exact_edge(
        tx,
        viewer,
        parent,
        child_ref,
        StorePos::new(i64::MAX as u64),
    )?
    .map(|edge| edge.view)
    .ok_or(Error::Denied("direct Agent child is unavailable"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AgentPermissions, DelegationLimits, SessionBinding, SessionStore, SubagentMode};
    use aw_agent_core::{
        AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity, TurnJournal, TurnStart,
    };
    use aw_store_api::SessionBackend;

    #[tokio::test]
    async fn delegated_creation_proves_original_branch_and_current_view() {
        let store = SessionStore::in_memory().unwrap();
        let owner = PrincipalId::new("internal:fixture:agent-edge-owner").unwrap();
        let viewer = PrincipalId::new("internal:fixture:agent-edge-viewer").unwrap();
        let (s, b) = store
            .create(
                &owner,
                "parent",
                SessionBinding {
                    working_directory: "/fixture".into(),
                    tool_root: "/fixture".into(),
                    system_prompt: String::new(),
                    profile_hint: "fixture".into(),
                    model_hint: "m".into(),
                    destination_fingerprint: "0".repeat(64),
                },
            )
            .unwrap();
        let parent = store.agent_binding(&owner, &s.id, &b.id).unwrap();
        let group = store
            .create_principal_group(
                &owner,
                Some(&parent.domain_handle),
                "edge viewers",
                std::slice::from_ref(&viewer),
            )
            .unwrap();
        let parent_ref = root_ref(&parent);
        let share = |reference: &str, grant| {
            let rev = store.agent_get(&owner, reference).unwrap().rev;
            store
                .agent_access_set_ref(&owner, reference, &group.reference, grant, rev)
                .unwrap();
        };
        share(&parent_ref, Some(AgentPermissions::VIEW_ONLY));
        let identity = InvocationIdentity {
            actor: owner.clone(),
            account_id: "fixture".into(),
            account_owner: AccountOwner::User(owner.clone()),
            payer: BillingOwner::User(owner.clone()),
            credential_custody: CredentialCustody::UserDevice("fixture".into()),
            credential_version: None,
            inference_executor: "local".into(),
            model: "m".into(),
            grant_revision: 1,
        };
        let (_, handle) = store.activate(&owner, &s.id, &b.id).unwrap();
        handle
            .begin(
                TurnStart {
                    turn_id: 1,
                    prompt: "delegate".into(),
                    identity: identity.clone(),
                }
                .into(),
            )
            .await
            .unwrap();
        let create = |title| {
            let (root, allocation) = store
                .reserve_delegation_child(
                    &owner,
                    &s.id,
                    &b.id,
                    1,
                    DelegationLimits {
                        max_children_created: 2,
                        max_active_children: 1,
                        max_model_attempts: 2,
                        max_depth: 1,
                        deadline_seconds: 60,
                    },
                    None,
                    1,
                )
                .unwrap();
            let (_, child, branch) = store
                .create_subagent_session(
                    &owner,
                    &s.id,
                    &b.id,
                    1,
                    title,
                    &"0".repeat(64),
                    &identity,
                    &root.id,
                    &allocation.id,
                    1,
                    "off",
                    None,
                    SubagentMode::Foreground,
                )
                .unwrap();
            let binding = store.agent_binding(&owner, &child.id, &branch.id).unwrap();
            let canonical_ref = root_ref(&binding);
            let position = store.agent_job_exposure_position(&owner, &binding).unwrap();
            let mut conn = store.connection().unwrap();
            let tx = conn.transaction().unwrap();
            let edge = exact_edge(
                &tx,
                &owner,
                &parent,
                &canonical_ref,
                StorePos::tail(&tx).unwrap(),
            )
            .unwrap()
            .unwrap();
            ChildRow {
                canonical_ref,
                key: ChildKey {
                    position,
                    identity: edge.admission,
                },
            }
        };
        let first = create("first");
        let second = create("second");
        share(&first.canonical_ref, Some(AgentPermissions::VIEW_ONLY));
        {
            let mut c = store.connection().unwrap();
            let tx = c.transaction().unwrap();
            let head = StorePos::tail(&tx).unwrap();
            let live = CancellationToken::new();
            let stopped = CancellationToken::new();
            stopped.cancel();
            for (cancel, causal) in [(&stopped, None), (&live, Some(&stopped))] {
                assert!(matches!(
                    direct_agent_children(
                        &tx,
                        &owner,
                        &parent,
                        head,
                        &ChildRange::through(head.get()),
                        1,
                        cancel,
                        causal,
                        &mut { MAX_RELATIONS }
                    ),
                    Err(Error::Cancelled)
                ));
            }
            let rows = |who, through, ceiling, limit| {
                direct_agent_children(
                    &tx,
                    who,
                    &parent,
                    through,
                    &ChildRange::through(ceiling),
                    limit,
                    &live,
                    None,
                    &mut { MAX_RELATIONS },
                )
                .unwrap()
            };
            assert_eq!(
                rows(&owner, head, head.get(), 2),
                [second.clone(), first.clone()]
            );
            let mut range = second.key.seek(&tx, false).unwrap();
            let at = |range: &ChildRange| {
                direct_agent_children(&tx, &owner, &parent, head, range, 1, &live, None, &mut {
                    MAX_RELATIONS
                })
                .unwrap()
            };
            assert_eq!(range.reference, second.canonical_ref);
            assert_eq!(at(&range), std::slice::from_ref(&first));
            range.reference.pop();
            assert_eq!(at(&range), std::slice::from_ref(&second));
            // Even a backwards clock cannot keep a newer publication out of top-K.
            tx.execute(
                "UPDATE subagent_sessions SET created_at=0 WHERE child_session_id=(
                SELECT session_id FROM job_exposure_current WHERE position=?1)",
                [second.key.position],
            )
            .unwrap();
            let only_first = std::slice::from_ref(&first);
            assert_eq!(
                rows(&owner, head, head.get(), 1),
                std::slice::from_ref(&second)
            );
            assert_eq!(rows(&owner, head, first.key.position, 1), only_first);
            // Even a hidden or too-new relation consumes page-wide scan budget.
            let mut remaining = 3;
            let mut bounded = || {
                direct_agent_children(
                    &tx,
                    &viewer,
                    &parent,
                    head,
                    &ChildRange::through(first.key.position),
                    1,
                    &live,
                    None,
                    &mut remaining,
                )
            };
            assert_eq!(bounded().unwrap(), only_first);
            assert!(matches!(bounded(), Err(Error::Limit(_))));
            // Publication alone does not prove membership before admission.
            assert!(rows(
                &owner,
                StorePos::new(first.key.position),
                first.key.position,
                1
            )
            .is_empty());
            assert_eq!(rows(&viewer, head, head.get(), 2), only_first);
            let proof = |r: &str| direct_agent_child_generation(&tx, &viewer, &parent, r);
            assert!(proof(&first.canonical_ref).is_ok());
            assert_eq!(
                proof(&second.canonical_ref).unwrap_err().to_string(),
                proof("missing").unwrap_err().to_string()
            );
            // A late/misbound relation does not match its original admission.
            tx.execute(
                "UPDATE subagent_sessions SET parent_turn_id=2 WHERE child_session_id=(
                SELECT session_id FROM job_exposure_current WHERE position=?1)",
                [second.key.position],
            )
            .unwrap();
            assert_eq!(rows(&owner, head, head.get(), 2), only_first);
            // A projection referencing the wrong creation sequence is not evidence.
            tx.execute(
                "UPDATE job_exposure_current SET position=?1 WHERE canonical_ref=?2",
                params![head.get() + 1, first.canonical_ref],
            )
            .unwrap();
            assert!(proof(&first.canonical_ref).is_err());
            assert!(rows(&viewer, head, head.get(), 2).is_empty());
        }
        share(&first.canonical_ref, None);
        let mut c = store.connection().unwrap();
        let tx = c.transaction().unwrap();
        assert!(
            direct_agent_child_generation(&tx, &viewer, &parent, &first.canonical_ref).is_err()
        );
        tx.execute(
            "UPDATE store_meta SET value='different-store' WHERE key='store_id'",
            [],
        )
        .unwrap();
        assert!(direct_agent_child_generation(&tx, &owner, &parent, &first.canonical_ref).is_err());
    }

    #[test]
    fn cancellation_between_scan_checkpoints_stops_the_next_batch() {
        for stop_causal in [false, true] {
            let request = CancellationToken::new();
            let causal = CancellationToken::new();
            scan_checkpoint(32, &request, Some(&causal)).unwrap();
            if stop_causal {
                causal.cancel()
            } else {
                request.cancel()
            }
            let result =
                (33..=64).try_for_each(|row| scan_checkpoint(row, &request, Some(&causal)));
            assert!(matches!(result, Err(Error::Cancelled)));
        }
    }

    #[test]
    fn edge_queries_use_parent_range_and_entity_point_probes() {
        let store = SessionStore::in_memory().unwrap();
        let c = store.connection().unwrap();
        for (sql, args, required) in [
            (
                RELATIONS,
                vec!["s", "b", "ref", "10", "20", "10"],
                "subagent_sessions_parent",
            ),
            (
                EXACT,
                vec!["s", "b", "ref", "10", "20", "child"],
                "(child_session_id=?)",
            ),
        ] {
            let mut q = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let plan = q
                .query_map(rusqlite::params_from_iter(args), |r| r.get::<_, String>(3))
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
                .join("\n");
            assert!(
                plan.contains(required)
                    && plan.matches("commit_log_by_entity").count() >= 3
                    && plan.contains("job_exposure_current_position"),
                "{plan}"
            );
            assert!(
                !plan.contains("SCAN ") && !plan.contains("TEMP B-TREE"),
                "{plan}"
            );
        }
    }
}
