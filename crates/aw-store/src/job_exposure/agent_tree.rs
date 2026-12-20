//! Pre-order work under one Agent. The cut fixes membership, never View.

use super::{
    agent_edges::{direct_agent_children, exact_edge, MAX_RELATIONS},
    agent_page::{child_status, ChildrenAuthority},
    check_cancelled, db, exact_view_binding, merge_children, root_ref,
    turn_page::finite_publications,
    AgentBindingInfo, AgentExecutionBinding, CancellationToken, ChildKey, ChildRange, ChildRow,
    Digest, Error, JobListRequest, JobRootPager, PrincipalId, Result, SessionStore, Sha256,
    StorePos,
};
use aw_tools::{
    execution_ref::MAX_REF_BYTES,
    filesystem::job_manager::MAX_JOB_LIST_PAGE,
    jobs_list::{AgentTreeItem, AgentTreePage, MAX_AGENT_TREE_DEPTH},
};
use rusqlite::{params, Transaction};
use std::collections::{BTreeMap, BTreeSet};

// Ordinary pages: logical candidate visits, not physical reads: one per probed relation
// (even if hidden) or raw finite project entry per frame. Count, capacity check
// and ranking take at most three index passes per finite slice, plus bounded
// point proofs. Each range can probe one extra entry to detect exhaustion.
const MAX_CANDIDATES: usize = 65_536;
const UNAVAILABLE: Error = Error::Denied("Agent tree path unavailable");
const WORK_LIMIT: Error = Error::Limit("Agent tree page exceeds scan bound");
const DOMAIN: &[u8] = b"aw-agent-tree-v2\0";

struct Gate {
    binding: AgentBindingInfo,
    reference: String,
    creation: u64,
    admission: u64,
    chain: [u8; 32],
}

impl Gate {
    fn root(binding: AgentBindingInfo, scope: [u8; 32]) -> Self {
        Self {
            reference: root_ref(&binding),
            binding,
            creation: 0,
            admission: 0,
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
            admission: edge.admission,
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

struct Frame {
    gate: Gate,
    range: ChildRange,
    siblings: Option<std::vec::IntoIter<ChildRow>>,
}

impl Frame {
    fn new(gate: Gate, through: StorePos) -> Self {
        Self {
            gate,
            range: ChildRange::through(through.get()),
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

    fn siblings(
        &mut self,
        parent: &Gate,
        range: &ChildRange,
        take: usize,
    ) -> Result<Vec<ChildRow>> {
        if range.ceiling == 0 {
            return Ok(Vec::new());
        }
        let agents = direct_agent_children(
            self.tx,
            self.viewer,
            &parent.binding,
            self.through,
            range,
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
            range,
            take,
            || check_cancelled(self.cancel, None),
        )?;
        Ok(merge_children(agents, finite, take))
    }

    // Return an exact finite replay expectation only if *all* its gates survived.
    // Lower ancestor frames are lazy: if resumed descent fills the page, their
    // siblings are never enumerated. Otherwise they start strictly after the edge.
    fn resume(
        &self,
        stack: &mut Vec<Frame>,
        ancestors: Vec<u64>,
        key: ChildKey,
        inclusive: bool,
    ) -> Result<Option<ChildKey>> {
        if ancestors.len() + usize::from(key.is_agent()) > MAX_AGENT_TREE_DEPTH
            || (inclusive && key.is_agent())
        {
            return Err(Error::Denied("invalid Agent tree frontier"));
        }
        for admission in ancestors
            .into_iter()
            .chain(key.is_agent().then_some(key.identity))
        {
            check_cancelled(self.cancel, None)?;
            let parent = stack.last_mut().expect("tree root frame");
            // Keep the exact sibling seek even if this gate is now hidden.
            parent.range = ChildRange::after_agent(self.tx, admission)?;
            if admission == key.identity && parent.range.ceiling != key.position {
                return Err(UNAVAILABLE);
            }
            let Some(child) =
                parent
                    .gate
                    .child(self.tx, self.viewer, &parent.range.reference, self.through)?
            else {
                return Ok(None);
            };
            if child.creation != parent.range.ceiling || child.admission != admission {
                return Err(UNAVAILABLE);
            }
            stack.push(Frame::new(child, self.through));
        }
        if !key.is_agent() {
            stack.last_mut().expect("tree root frame").range = key.seek(self.tx, inclusive)?;
        }
        Ok(inclusive.then_some(key))
    }

    fn page(
        &mut self,
        root: Gate,
        limit: usize,
        frontier: Option<(Vec<u64>, ChildKey)>,
        inclusive: bool,
    ) -> Result<AgentTreePage> {
        let scope = root.chain;
        let mut proof = page_proof(&scope);
        let mut stack = vec![Frame::new(root, self.through)];
        let mut expected = match frontier {
            Some((ancestors, key)) => self.resume(&mut stack, ancestors, key, inclusive)?,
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
                let batch = self.siblings(&parent.gate, &parent.range, take - items.len())?;
                parent.siblings = Some(batch.into_iter());
            }
            let next = parent.siblings.as_mut().unwrap().next();
            if let Some(key) = expected.take() {
                if !next
                    .as_ref()
                    .is_some_and(|row| row.key == key && parent.range.matches(row))
                {
                    return Err(Error::Denied("Agent tree resume publication unavailable"));
                }
                replayed = true;
            }
            let Some(row) = next else {
                stack.pop();
                continue;
            };
            let agent = row.key.is_agent();
            let child = if agent {
                let child = parent
                    .gate
                    .child(self.tx, self.viewer, &row.canonical_ref, self.through)?
                    .ok_or(UNAVAILABLE)?;
                if child.creation != row.key.position || child.admission != row.key.identity {
                    return Err(UNAVAILABLE);
                }
                Some(child)
            } else {
                None
            };
            proof.update(child.as_ref().unwrap_or(&parent.gate).chain);
            let ancestors: Vec<_> = stack.iter().skip(1).map(|f| f.gate.admission).collect();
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
                    row.key,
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
            let (through, ancestors, key) = self.decode_agent_tree(&scope, cursor)?;
            (through, Some((ancestors, key)))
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
    // Probe both sides of the real publication at the same position,
    // without changing the log or manufacturing tied commits.
    let finite = |range: &ChildRange| {
        finite_publications(&tx, &binding, pager.generation(), None, range, 1, || Ok(())).unwrap()
    };
    let row = finite(&ChildRange::through(through.get())).pop().unwrap();
    let mut range = row.key.seek(&tx, false).unwrap();
    assert_eq!(range.reference, job);
    assert!(finite(&range).is_empty());
    range.inclusive = true;
    assert_eq!(finite(&range), std::slice::from_ref(&row));
    range.inclusive = false;
    range.reference.pop();
    assert_eq!(finite(&range), [row]);
    range.reference = format!("{job}z");
    assert!(finite(&range).is_empty());
    let root = Gate::root(binding, [0; 32]);
    assert!(walk
        .siblings(&root, &ChildRange::through(1), 1)
        .unwrap()
        .is_empty()); // outside ceiling
    assert!(matches!(
        walk.siblings(&root, &ChildRange::through(through.get()), 1),
        Err(Error::Limit(_))
    ));
    walk.project_sizes.clear(); // same refusal with cold accounting cache
    assert!(matches!(
        walk.siblings(&root, &ChildRange::through(through.get()), 1),
        Err(Error::Limit(_))
    ));
    walk.budget = ScanBudget::new(1);
    for _ in 0..MIN_PAGE_FRAMES {
        assert_eq!(
            walk.siblings(&root, &ChildRange::through(through.get()), 1)
                .unwrap()
                .len(),
            1
        );
    }
    assert!(walk.project_sizes.is_empty()); // never needs the extra count pass
    assert!(matches!(
        walk.siblings(&root, &ChildRange::through(through.get()), 1),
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
