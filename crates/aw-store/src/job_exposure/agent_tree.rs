//! Pre-order work under one Agent. The cut fixes membership, never View.

use super::{
    agent_edges::{direct_agent_children, exact_edge, MAX_RELATIONS},
    agent_page::{child_status, ChildrenAuthority},
    check_cancelled, db, exact_view_binding, root_ref,
    turn_page::finite_publications,
    AgentBindingInfo, AgentExecutionBinding, CancellationToken, Digest, Error, JobExposureListItem,
    JobListRequest, JobRootPager, PrincipalId, Result, SessionStore, Sha256, StorePos,
};
use aw_tools::{
    execution_ref::MAX_REF_BYTES,
    filesystem::job_manager::MAX_JOB_LIST_PAGE,
    jobs_list::{AgentTreeItem, AgentTreePage, MAX_AGENT_TREE_DEPTH},
};
use rusqlite::{params, OptionalExtension, Transaction};
use std::collections::{BTreeMap, BTreeSet};

// Ordinary pages: logical candidate visits, not physical reads: one per probed relation
// (even if hidden) or raw finite project entry per frame. Count, capacity check
// and ranking take at most three index passes per finite slice, plus bounded
// point proofs. Each range can probe one extra entry to detect exhaustion.
const MAX_CANDIDATES: usize = 65_536;
const UNAVAILABLE: Error = Error::Denied("Agent tree path unavailable");
const WORK_LIMIT: Error = Error::Limit("Agent tree page exceeds scan bound");
const DOMAIN: &[u8] = b"aw-agent-tree-v1\0";

struct Gate {
    binding: AgentBindingInfo,
    reference: String,
    creation: u64,
    chain: [u8; 32],
}

impl Gate {
    fn root(binding: AgentBindingInfo, scope: [u8; 32]) -> Self {
        Self {
            reference: root_ref(&binding),
            binding,
            creation: 0,
            chain: scope,
        }
    }

    fn child(
        &self,
        tx: &Transaction<'_>,
        viewer: &PrincipalId,
        reference: &str,
        through: StorePos,
    ) -> Result<Option<Self>> {
        let Some(edge) = exact_edge(tx, viewer, &self.binding, reference, through)? else {
            return Ok(None);
        };
        let binding = crate::agent_binding_unchecked(tx, &edge.session, &edge.branch)?;
        if binding.branch_id != edge.branch
            || root_ref(&binding) != reference
            || edge.creation <= self.creation
            || reference == self.reference
        {
            return Err(UNAVAILABLE);
        }
        let mut hash = Sha256::new();
        hash.update(b"aw-agent-tree-edge-v1\0");
        hash.update(self.chain);
        hash.update((reference.len() as u64).to_be_bytes());
        hash.update(reference.as_bytes());
        hash.update(edge.creation.to_be_bytes());
        hash.update(edge.admission.to_be_bytes());
        hash.update(edge.view);
        Ok(Some(Self {
            binding,
            reference: reference.to_owned(),
            creation: edge.creation,
            chain: hash.finalize().into(),
        }))
    }
}

fn page_proof(scope: &[u8; 32]) -> Sha256 {
    let mut hash = Sha256::new();
    hash.update(b"aw-agent-tree-page-v1\0");
    hash.update(scope);
    hash
}

type Sibling = (JobExposureListItem, bool);

struct Frame {
    gate: Gate,
    ceiling: u64,
    siblings: Option<std::vec::IntoIter<Sibling>>,
}

impl Frame {
    fn new(gate: Gate, through: StorePos) -> Self {
        Self {
            gate,
            ceiling: through.get(),
            siblings: None,
        }
    }
}

// With one output + one lookahead we may pop the whole resumed stack (root
// plus up to MAX_AGENT_TREE_DEPTH gates) and descend once after the first row.
// Give every one of these frames its full supported direct/finite range, so a
// still-valid cursor can progress at limit=1 even with a full post-cut slice.
const MIN_PAGE_FRAMES: usize = MAX_AGENT_TREE_DEPTH + 2;

struct ScanBudget {
    minimum_frames: Option<usize>,
    remaining: usize,
}

impl ScanBudget {
    fn new(limit: usize) -> Self {
        Self {
            minimum_frames: (limit == 1).then_some(MIN_PAGE_FRAMES),
            remaining: MAX_CANDIDATES,
        }
    }

    fn start_frame(&mut self) -> Result<&mut usize> {
        if let Some(left) = &mut self.minimum_frames {
            *left = left.checked_sub(1).ok_or(WORK_LIMIT)?;
            self.remaining = MAX_RELATIONS; // this frame only; finite owner separately caps MAX_EXPOSURES
        }
        Ok(&mut self.remaining)
    }
}

struct Walk<'a, 'db> {
    pager: &'a JobRootPager,
    tx: &'a Transaction<'db>,
    viewer: &'a PrincipalId,
    cancel: &'a CancellationToken,
    through: StorePos,
    budget: ScanBudget,
    project_sizes: BTreeMap<(String, String, String), usize>,
}

impl Walk<'_, '_> {
    // finite_publications has its own per-project capacity guard. Charge each
    // frame for that indexed slice, measuring it once per project/transaction.
    fn charge_finite_slice(&mut self, owner: &AgentBindingInfo) -> Result<()> {
        if self.budget.minimum_frames.is_some() {
            return Ok(()); // no extra count pass; rely on finite_publications' hard per-frame cap
        }
        let key = (
            owner.domain_handle.clone(),
            owner.identity_handle.clone(),
            owner.project_handle.clone(),
        );
        let size = match self.project_sizes.entry(key) {
            std::collections::btree_map::Entry::Occupied(e) => *e.get(),
            std::collections::btree_map::Entry::Vacant(e) => {
                let bound = self.budget.remaining.min(super::super::MAX_EXPOSURES);
                let mut q = db(self.tx.prepare_cached(
                    "SELECT count(*) FROM (
                    SELECT 1 FROM job_exposure_current INDEXED BY job_exposure_finite_page
                    WHERE kind='finite' AND domain_handle=?1 AND identity_handle=?2
                      AND project_handle=?3 AND generation=?4 AND state='published' LIMIT ?5)",
                ))?;
                let size = db(q.query_row(
                    params![
                        owner.domain_handle,
                        owner.identity_handle,
                        owner.project_handle,
                        self.pager.generation(),
                        bound + 1
                    ],
                    |r| r.get(0),
                ))?;
                if size > bound {
                    return Err(WORK_LIMIT);
                }
                *e.insert(size)
            }
        };
        self.budget.remaining = self.budget.remaining.checked_sub(size).ok_or(WORK_LIMIT)?;
        Ok(())
    }

    fn siblings(&mut self, parent: &Gate, ceiling: u64, take: usize) -> Result<Vec<Sibling>> {
        if ceiling == 0 {
            return Ok(Vec::new());
        }
        let agents = direct_agent_children(
            self.tx,
            self.viewer,
            &parent.binding,
            self.through,
            ceiling,
            take,
            self.cancel,
            None,
            self.budget.start_frame()?,
        )?;
        self.charge_finite_slice(&parent.binding)?;
        let finite = finite_publications(
            self.tx,
            &parent.binding,
            self.pager.generation(),
            None,
            ceiling,
            take,
            || check_cancelled(self.cancel, None),
        )?;
        let mut rows: Vec<_> = agents
            .into_iter()
            .map(|r| (r, true))
            .chain(finite.into_iter().map(|r| (r, false)))
            .collect();
        // A Session creation and a finite publication cannot share a commit seq.
        rows.sort_unstable_by_key(|(row, _)| std::cmp::Reverse(row.position));
        rows.truncate(take);
        Ok(rows)
    }

    // Return an exact finite replay expectation only if *all* its gates survived.
    // Lower ancestor frames are lazy: if resumed descent fills the page, their
    // siblings are never enumerated. Otherwise they start strictly after the edge.
    fn resume(
        &self,
        stack: &mut Vec<Frame>,
        ancestors: Vec<u64>,
        position: u64,
        agent: bool,
        inclusive: bool,
    ) -> Result<Option<u64>> {
        if ancestors.len() + usize::from(agent) > MAX_AGENT_TREE_DEPTH || (inclusive && agent) {
            return Err(Error::Denied("invalid Agent tree frontier"));
        }
        for pos in ancestors.into_iter().chain(agent.then_some(position)) {
            check_cancelled(self.cancel, None)?;
            let parent = stack.last_mut().expect("tree root frame");
            parent.ceiling = pos - 1; // codec checks 0 < pos <= through
            let reference: Option<String> = db(self.tx.query_row(
                "SELECT canonical_ref FROM job_exposure_current WHERE position=?1 AND kind='agent'
                    AND generation='' AND state='published'", [pos], |r| r.get(0)).optional())?;
            let Some(reference) = reference else {
                return Ok(None);
            };
            let Some(child) = parent
                .gate
                .child(self.tx, self.viewer, &reference, self.through)?
            else {
                return Ok(None);
            };
            if child.creation != pos {
                return Err(UNAVAILABLE);
            }
            stack.push(Frame::new(child, self.through));
        }
        if !agent {
            stack.last_mut().expect("tree root frame").ceiling =
                if inclusive { position } else { position - 1 };
        }
        Ok(inclusive.then_some(position))
    }

    fn page(
        &mut self,
        root: Gate,
        limit: usize,
        frontier: Option<(Vec<u64>, u64, bool)>,
        inclusive: bool,
    ) -> Result<AgentTreePage> {
        let scope = root.chain;
        let mut proof = page_proof(&scope);
        let mut stack = vec![Frame::new(root, self.through)];
        let mut expected = match frontier {
            Some((ancestors, pos, agent)) => {
                self.resume(&mut stack, ancestors, pos, agent, inclusive)?
            }
            None => None,
        };
        let mut replayed = false;
        let take = limit + 1;
        let mut items = Vec::with_capacity(take);
        while let Some(parent) = stack.last_mut() {
            check_cancelled(self.cancel, None)?;
            if parent.siblings.is_none() {
                // Every sibling itself contributes a row; this one batch suffices
                // even if none of their subtrees contributes another row.
                let batch = self.siblings(&parent.gate, parent.ceiling, take - items.len())?;
                parent.siblings = Some(batch.into_iter());
            }
            let next = parent.siblings.as_mut().unwrap().next();
            if let Some(pos) = expected.take() {
                if !next
                    .as_ref()
                    .is_some_and(|(row, agent)| !agent && row.position == pos)
                {
                    return Err(Error::Denied("Agent tree resume publication unavailable"));
                }
                replayed = true;
            }
            let Some((row, agent)) = next else {
                stack.pop();
                continue;
            };
            let child = if agent {
                let child = parent
                    .gate
                    .child(self.tx, self.viewer, &row.canonical_ref, self.through)?
                    .ok_or(UNAVAILABLE)?;
                if child.creation != row.position {
                    return Err(UNAVAILABLE);
                }
                Some(child)
            } else {
                None
            };
            proof.update(child.as_ref().unwrap_or(&parent.gate).chain);
            let ancestors: Vec<_> = stack.iter().skip(1).map(|f| f.gate.creation).collect();
            let mut path: Vec<_> = stack
                .iter()
                .skip(1)
                .map(|f| f.gate.reference.clone())
                .collect();
            let status = if agent {
                if path.len() >= MAX_AGENT_TREE_DEPTH {
                    return Err(Error::Limit("Agent tree depth exceeds bound"));
                }
                path.push(row.canonical_ref.clone());
                Some(child_status(self.tx, self.viewer, &row.canonical_ref)?.0)
            } else {
                None
            };
            items.push(AgentTreeItem {
                reference: row.canonical_ref,
                after_cursor: self.pager.encode_agent_tree(
                    &scope,
                    self.through,
                    &ancestors,
                    row.position,
                    agent,
                )?,
                path,
                status,
            });
            if items.len() == take {
                break;
            }
            if let Some(child) = child {
                stack.push(Frame::new(child, self.through));
            }
        }
        let lookahead = (items.len() == take).then(|| items.pop().unwrap());
        Ok(AgentTreePage {
            items,
            lookahead,
            replayed,
            proof: proof.finalize().into(),
        })
    }
}

impl JobRootPager {
    /// Enumerate Store publications only. The original finite host independently
    /// gates status/Node expansion (and inclusive replay inside a Graph).
    #[allow(clippy::too_many_arguments)]
    pub fn agent_tree_page(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        foreign: Option<(&AgentExecutionBinding, [u8; 32], u64)>,
        request: JobListRequest,
        caller_writer: Option<u64>,
        inclusive: bool,
        cancel: &CancellationToken,
    ) -> Result<AgentTreePage> {
        check_cancelled(cancel, None)?;
        if !(1..=MAX_JOB_LIST_PAGE).contains(&request.limit)
            || (inclusive && request.cursor.is_none())
        {
            return Err(Error::Denied("invalid Agent tree request"));
        }
        let mut connection = store.connection()?;
        check_cancelled(cancel, None)?;
        let tx = db(connection.transaction())?;
        let (binding, hash) = self.children_authority_anchor(
            &tx,
            viewer,
            ChildrenAuthority {
                caller,
                foreign,
                caller_writer,
            },
            request.authority_fingerprint,
            DOMAIN,
            cancel,
        )?;
        let scope = hash.finalize().into();
        let (through, frontier) = if let Some(cursor) = &request.cursor {
            let (through, ancestors, pos, agent) = self.decode_agent_tree(&scope, cursor)?;
            (through, Some((ancestors, pos, agent)))
        } else {
            (StorePos::tail(&tx)?, None)
        };
        let mut walk = Walk {
            pager: self,
            tx: &tx,
            viewer,
            cancel,
            through,
            budget: ScanBudget::new(request.limit),
            project_sizes: BTreeMap::new(),
        };
        let page = walk.page(
            Gate::root(binding, scope),
            request.limit,
            frontier,
            inclusive,
        )?;
        db(tx.commit())?;
        check_cancelled(cancel, None)?;
        Ok(page)
    }

    /// Re-prove all ordered paths, including lookahead, against one current
    /// Store snapshot. Reuse common prefixes only within this transaction.
    #[allow(clippy::too_many_arguments)]
    pub fn agent_tree_scope(
        &self,
        store: &SessionStore,
        viewer: &PrincipalId,
        caller: &AgentExecutionBinding,
        foreign: Option<(&AgentExecutionBinding, [u8; 32], u64)>,
        grant: [u8; 32],
        caller_writer: Option<u64>,
        paths: &[Vec<String>],
        extra_writers: &[(&AgentExecutionBinding, u64)],
        cancel: &CancellationToken,
    ) -> Result<[u8; 32]> {
        check_cancelled(cancel, None)?;
        if extra_writers.len() > MAX_JOB_LIST_PAGE + 1
            || paths.len() > MAX_JOB_LIST_PAGE + 1
            || paths.iter().any(|p| {
                p.len() > MAX_AGENT_TREE_DEPTH || p.iter().any(|r| r.len() > MAX_REF_BYTES)
            })
        {
            return Err(Error::Limit("invalid Agent tree proof size"));
        }
        let mut connection = store.connection()?;
        check_cancelled(cancel, None)?;
        let tx = db(connection.transaction())?;
        let (binding, hash) = self.children_authority_anchor(
            &tx,
            viewer,
            ChildrenAuthority {
                caller,
                foreign,
                caller_writer,
            },
            grant,
            DOMAIN,
            cancel,
        )?;
        let scope = hash.finalize().into();
        let mut proof = page_proof(&scope);
        let mut stack = vec![Gate::root(binding, scope)];
        for path in paths {
            check_cancelled(cancel, None)?;
            let common = stack
                .iter()
                .skip(1)
                .zip(path)
                .take_while(|(g, r)| g.reference == r.as_str())
                .count();
            stack.truncate(1 + common);
            for reference in &path[common..] {
                check_cancelled(cancel, None)?;
                let child = stack
                    .last()
                    .unwrap()
                    .child(&tx, viewer, reference, StorePos::new(i64::MAX as u64))?
                    .ok_or(UNAVAILABLE)?;
                stack.push(child);
            }
            proof.update(stack.last().unwrap().chain);
        }
        if !extra_writers.is_empty() {
            // Only exact members of the proven paths (or the selected root).
            // These late host fences do not change the page commitment.
            let allowed: BTreeSet<&str> = std::iter::once(stack[0].reference.as_str())
                .chain(paths.iter().flatten().map(String::as_str))
                .collect();
            for &(owner, epoch) in extra_writers {
                check_cancelled(cancel, None)?;
                if !allowed.contains(owner.canonical_ref()) {
                    return Err(UNAVAILABLE);
                }
                exact_view_binding(&tx, viewer, owner)?;
                check_cancelled(cancel, None)?;
                crate::workspace_writer::verify_writer_epoch_for_session(
                    &tx,
                    owner.session_id(),
                    epoch,
                )?;
            }
        }
        db(tx.commit())?;
        check_cancelled(cancel, None)?;
        Ok(proof.finalize().into())
    }
}

#[cfg(test)]
#[test]
fn finite_project_slice_is_charged_per_scan_not_per_match() {
    use crate::SessionBinding;
    use aw_store_api::SessionBackend;
    let store = SessionStore::in_memory().unwrap();
    let viewer = PrincipalId::new("internal:fixture:agent-tree-budget").unwrap();
    let (s, b) = store
        .create(
            &viewer,
            "root",
            SessionBinding {
                working_directory: "/tmp".into(),
                tool_root: "/tmp".into(),
                system_prompt: String::new(),
                profile_hint: "fixture".into(),
                model_hint: "model".into(),
                destination_fingerprint: "0".repeat(64),
            },
        )
        .unwrap();
    let binding = store.agent_binding(&viewer, &s.id, &b.id).unwrap();
    let job = format!("{}/t:1/j:finite", root_ref(&binding));
    let pager = JobRootPager::new("budget".into()).unwrap();
    store
        .finite_job_exposure_reserve(&viewer, &binding, pager.generation(), &job, 8)
        .unwrap();
    store
        .finite_job_exposure_publish(&viewer, &binding, pager.generation(), &job)
        .unwrap();
    let mut conn = store.connection().unwrap();
    let tx = conn.transaction().unwrap();
    let cancel = CancellationToken::new();
    let through = StorePos::tail(&tx).unwrap();
    let mut walk = Walk {
        pager: &pager,
        tx: &tx,
        viewer: &viewer,
        cancel: &cancel,
        through,
        budget: ScanBudget {
            remaining: 1,
            ..ScanBudget::new(2)
        },
        project_sizes: BTreeMap::new(),
    };
    let root = Gate::root(binding, [0; 32]);
    assert!(walk.siblings(&root, 1, 1).unwrap().is_empty()); // outside ceiling
    assert!(matches!(
        walk.siblings(&root, through.get(), 1),
        Err(Error::Limit(_))
    ));
    walk.project_sizes.clear(); // same refusal with cold accounting cache
    assert!(matches!(
        walk.siblings(&root, through.get(), 1),
        Err(Error::Limit(_))
    ));
    walk.budget = ScanBudget::new(1);
    for _ in 0..MIN_PAGE_FRAMES {
        assert_eq!(walk.siblings(&root, through.get(), 1).unwrap().len(), 1);
    }
    assert!(walk.project_sizes.is_empty()); // never needs the extra count pass
    assert!(matches!(
        walk.siblings(&root, through.get(), 1),
        Err(Error::Limit(_))
    ));
}

#[cfg(test)]
#[test]
fn minimum_page_supports_full_relation_sets_on_every_unwind_and_descent() {
    let mut minimum = ScanBudget::new(1);
    for _ in 0..(1 + MAX_AGENT_TREE_DEPTH + 1) {
        let relations = minimum.start_frame().unwrap();
        assert_eq!(*relations, MAX_RELATIONS);
        *relations -= MAX_RELATIONS;
    }
    assert!(matches!(minimum.start_frame(), Err(Error::Limit(_))));
    for limit in [2, MAX_JOB_LIST_PAGE] {
        let mut ordinary = ScanBudget::new(limit);
        assert_eq!(*ordinary.start_frame().unwrap(), MAX_CANDIDATES);
        *ordinary.start_frame().unwrap() -= MAX_CANDIDATES;
        assert_eq!(*ordinary.start_frame().unwrap(), 0);
    }
}
