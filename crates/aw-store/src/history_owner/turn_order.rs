//! Fresh complete coverage and authenticated-cut membership reconstruction.
use super::turn_fact::{FactSource as Layer, SettledFact};
use super::*;
use crate::store_scope::StoreId;
use crate::{host_operation, store_scope::StorePos, turn_observation};
use aw_agent_core::CancellationToken;
use turn_children::{authorize_prefix, inherited_prefix, prefix_generation};

const MAX_TURNS: usize = 256;
const MAX_SESSION_RUNS: usize = 1024;
const MAX_NODES: usize = 4096;
const MAX_EVENTS: usize = 8192;
const UNAVAILABLE: Error = Error::Denied("Turn timeline order unavailable");

const SESSION_RUNS: &str =
    "SELECT turn_id,branch_id,final_node FROM runs WHERE session_id=?1 ORDER BY turn_id LIMIT ?2";
const AGENT_EVENTS: &str = "SELECT kind,seq,store_id=(SELECT value FROM store_meta WHERE key='store_id')
                 AND json_extract(payload_json,'$.session_id')=?2 AND json_extract(payload_json,'$.branch_id')=?3
                 AND json_extract(payload_json,'$.history_content_digest')=?4
             FROM commit_log WHERE entity_type='agent' AND entity_id=?1 AND seq<=?5 ORDER BY seq LIMIT ?6";
const OP_EVENTS: &str = "SELECT seq,tx_id,kind='llm.attempt_admitted' AND
               store_id=(SELECT value FROM store_meta WHERE key='store_id')
               AND json_extract(payload_json,'$.session_id')=?2 AND json_extract(payload_json,'$.branch_id')=?3
               AND json_extract(payload_json,'$.run_id')=?4 AND json_type(payload_json,'$.attempt_no')='integer'
               AND json_extract(payload_json,'$.attempt_no')=?5
               AND json_extract(payload_json,'$.source_head')=?8 AND json_extract(payload_json,'$.source_revision')=?9
               AND json_extract(payload_json,'$.source_writer_epoch')=?10
             FROM commit_log WHERE entity_type='llm_operation' AND entity_id=?1 AND seq<=?6 ORDER BY seq LIMIT ?7";
const BRANCH_EVENTS: &str = "SELECT seq,kind='branch.advanced' AND
            json_extract(payload_json,'$.cause_type')='prompt_admitted',json_extract(payload_json,'$.cause_id')
            FROM commit_log WHERE entity_type='branch' AND entity_id=?1 AND seq<=?2 ORDER BY seq LIMIT ?3";

/// Local executions have an original run status. Inherited coordinates
/// describe immutable history only, not the source's live execution state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnTimelineStatus {
    Local(crate::TurnStatus),
    Inherited(aw_agent_core::Outcome),
}

struct BranchCut {
    created: u64,
    fork: bool,
    boundary: String,
    head: String,
    root: String,
    active: Option<String>,
}

const BRANCH_CUT: &str = "SELECT e.position, c.kind='branch.created', json_extract(c.payload_json,'$.head'),
                    b.head,s.root_node,b.active_run
             FROM job_exposure_current e JOIN commit_log c ON c.seq=e.position
             JOIN branches b ON b.id=e.branch_id AND b.session_id=e.session_id JOIN sessions s ON s.id=e.session_id
             WHERE e.kind='agent' AND e.generation='' AND e.canonical_ref=?1 AND e.state='published'
               AND e.session_id=?2 AND e.branch_id=?3 AND c.seq<=?4
               AND c.store_id=(SELECT value FROM store_meta WHERE key='store_id')
               AND json_extract(c.payload_json,'$.session_id')=?2 AND (
                 (c.kind='session.created' AND c.entity_type='session' AND c.entity_id=?2
                  AND json_extract(c.payload_json,'$.branch_id')=?3 AND json_extract(c.payload_json,'$.head')=s.root_node) OR
                 (c.kind='branch.created' AND c.entity_type='branch' AND c.entity_id=?3 AND EXISTS (
                    SELECT 1 FROM commit_log h WHERE h.seq=(SELECT seq FROM commit_log WHERE entity_type='branch'
                    AND entity_id=?3 AND seq<c.seq ORDER BY seq DESC LIMIT 1) AND h.tx_id=c.tx_id AND h.store_id=c.store_id
                    AND h.kind='branch.advanced' AND h.seq=(SELECT min(seq) FROM commit_log WHERE entity_type='branch' AND entity_id=?3)
                    AND json_extract(h.payload_json,'$.old_revision')=0 AND json_extract(h.payload_json,'$.new_revision')=0
                    AND json_extract(h.payload_json,'$.old_head')=json_extract(c.payload_json,'$.head')
                    AND json_extract(h.payload_json,'$.cause_type')='branch_created'
                    AND json_extract(h.payload_json,'$.new_head')=json_extract(c.payload_json,'$.head'))))";

struct Member {
    session: String,
    result: Option<String>,
    layer: Layer,
    published: u64,
}

pub(crate) struct TurnFields {
    pub(crate) status: TurnTimelineStatus,
    pub(crate) fact: Option<CommittedTurnFact>,
    pub(crate) attribution: Option<[u8; 32]>,
}

pub(crate) struct OrderedTurn<'read> {
    // Projection cannot substitute a later connection or a different viewer.
    snapshot: &'read Connection,
    viewer: &'read PrincipalId,
    pub(crate) admission: u64,
    pub(crate) turn: u64,
    pub(crate) reference: String,
    member: Member,
    branch: String,
    run: String,
}

impl OrderedTurn<'_> {
    /// Selected rows only, in the same transaction as order and disclosure.
    pub(crate) fn fields_in(&self, store: &StoreId, bind_attribution: bool) -> Result<TurnFields> {
        let c = self.snapshot;
        let m = &self.member;
        let status = if m.layer == Layer::Local {
            let raw: String = db(c.query_row(
                "SELECT status FROM runs WHERE id=?1",
                [&self.run],
                |r| r.get(0),
            ))?;
            TurnTimelineStatus::Local(crate::TurnStatus::parse(&raw)?)
        } else {
            // HistoryGrant covers the immutable outcome, not attachment,
            // recovery or provider dispatch metadata of the original run.
            // Require the journal's JSON string, not Serde's alternate enum map.
            let raw: String = db(c.query_row(
                "SELECT substr(payload -> '$.outcome',1,64) FROM nodes
                WHERE session_id=?1 AND id=?2 AND kind='turn' AND json_type(payload,'$.outcome')='text'",
                params![m.session, m.result],
                |r| r.get(0),
            ))?;
            TurnTimelineStatus::Inherited(crate::decode(&raw)?)
        };
        let fact = m
            .result
            .as_deref()
            .map(|node| {
                SettledFact {
                    original: agent_owner::AgentKey::new(&m.session, &self.branch),
                    node,
                    turn: self.turn,
                    source: m.layer,
                }
                .project_in(
                    c,
                    self.viewer,
                    store,
                    &self.reference,
                    bind_attribution,
                )
            })
            .transpose()?;
        let attribution = fact.as_ref().and_then(|p| p.attribution);
        Ok(TurnFields {
            status,
            fact: fact.map(|p| p.fact),
            attribution,
        })
    }
}

pub(crate) struct VerifiedOrder<'read> {
    pub(crate) through: StorePos,
    pub(crate) rows: Vec<OrderedTurn<'read>>,
    pub(crate) proof: [u8; 32],
}

#[derive(Clone, Copy)]
pub(crate) enum TimelineCut {
    FreshOrder,
    FirstPage,
    // Only a cut opened by the pager, never a caller-provided Store position.
    Resume { through: StorePos, proof: [u8; 32] },
}

struct Coverage<'a> {
    c: &'a Connection,
    actor: &'a PrincipalId,
    dest: agent_owner::AgentKey<'a>,
    cut: StorePos,
    now: StorePos,
    witness: Option<Sha256>,
    check: &'a dyn Fn() -> Result<()>,
    nodes_left: usize,
    events_left: usize,
    members: BTreeMap<u64, Member>,
}

impl Coverage<'_> {
    fn insert(&mut self, turn: u64, member: Member) -> Result<()> {
        if turn == 0
            || self.members.len() == MAX_TURNS
            || self.members.insert(turn, member).is_some()
        {
            return Err(UNAVAILABLE);
        }
        Ok(())
    }

    /// Bound the raw Session index range even when most runs belong to siblings.
    fn own_runs(&mut self, created: u64) -> Result<()> {
        let mut q = db(self.c.prepare(SESSION_RUNS))?;
        let mut rows = db(q.query(params![self.dest.session, MAX_SESSION_RUNS + 1]))?;
        let mut count = 0;
        while let Some(r) = db(rows.next())? {
            (self.check)()?;
            count += 1;
            if count > MAX_SESSION_RUNS {
                return Err(UNAVAILABLE);
            }
            if db(r.get::<_, String>(1))? == self.dest.branch {
                self.insert(
                    db(r.get(0))?,
                    Member {
                        session: self.dest.session.into(),
                        result: db(r.get(2))?,
                        layer: Layer::Local,
                        published: created,
                    },
                )?;
            }
        }
        Ok(())
    }

    fn branch(&mut self, agent_ref: &str) -> Result<u64> {
        // The exposure selects the immutable creation row. A repair publication
        // cannot be adopted as an original fork boundary.
        let BranchCut {
            created,
            fork,
            boundary,
            mut head,
            root,
            active,
        } = db(self.c.query_row(
            BRANCH_CUT,
            params![
                agent_ref,
                self.dest.session,
                self.dest.branch,
                self.cut.get()
            ],
            |r| {
                Ok(BranchCut {
                    created: r.get(0)?,
                    fork: r.get(1)?,
                    boundary: r.get(2)?,
                    head: r.get(3)?,
                    root: r.get(4)?,
                    active: r.get(5)?,
                })
            },
        ))?;
        self.own_runs(created)?;
        let mut inside = false;
        let initial_head = head.clone();
        let mut q = db(self.c.prepare_cached(
            "SELECT kind,parent_id,CASE kind WHEN 'turn' THEN json_extract(payload,'$.id')
             WHEN 'prompt' THEN json_extract(payload,'$.turn_id') END FROM nodes WHERE session_id=?1 AND id=?2",
        ))?;
        loop {
            (self.check)()?;
            self.nodes_left = self.nodes_left.checked_sub(1).ok_or(UNAVAILABLE)?;
            inside |= boundary == head;
            let (kind, parent, turn): (String, Option<String>, Option<u64>) = db(q
                .query_row(params![self.dest.session, head], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                }))?;
            if kind == "turn" {
                let turn = turn.ok_or(UNAVAILABLE)?;
                if let Some(own) = self.members.get(&turn) {
                    if own.layer != Layer::Local || own.result.as_ref() != Some(&head) {
                        return Err(UNAVAILABLE);
                    }
                } else if fork && inside {
                    self.insert(
                        turn,
                        Member {
                            session: self.dest.session.into(),
                            result: Some(head),
                            layer: Layer::Legacy,
                            published: created,
                        },
                    )?;
                } else {
                    return Err(UNAVAILABLE);
                }
            } else if kind == "prompt" {
                let exact: bool = db(self.c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM runs WHERE session_id=?1
                    AND turn_id=?2 AND prompt_node=?3)",
                    params![self.dest.session, turn, head],
                    |r| r.get(0),
                ))?;
                if !exact {
                    return Err(UNAVAILABLE);
                }
            } else if kind == "root" {
                if root != head || parent.is_some() || !inside {
                    return Err(UNAVAILABLE);
                }
                break;
            }
            head = parent.ok_or(UNAVAILABLE)?;
        }
        if let Some(active) = active {
            // finish_sync commits the final node before attachment. A still-held
            // original prompt is valid in that window; admission() below also
            // matches its exact final node, prompt, attempt and journal events.
            let exact: bool = db(self.c.query_row(
                "SELECT EXISTS(SELECT 1 FROM runs WHERE id=?1 AND session_id=?2
                AND branch_id=?3 AND prompt_node=?4 AND (
                    (status='running' AND final_node IS NULL) OR
                    (status IN ('completed','failed','incomplete','interrupted','cancelled')
                     AND final_node IS NOT NULL AND attach_status='pending')))",
                params![active, self.dest.session, self.dest.branch, initial_head],
                |r| r.get(0),
            ))?;
            if !exact {
                return Err(UNAVAILABLE);
            }
        }
        Ok(created)
    }

    fn sealed(&mut self, agent_ref: &str, created: u64) -> Result<()> {
        let prefix = inherited_prefix(self.c, self.dest, self.check)?;
        // Verify attachment even for an empty prefix. A missing pointer must
        // not turn a published prefix into an apparently complete local list.
        let mut q = db(self.c.prepare(AGENT_EVENTS))?;
        let mut rows = db(q.query(params![
            agent_ref,
            self.dest.session,
            self.dest.branch,
            prefix.as_ref().map(|p| &p.base.content_digest),
            self.now.get(),
            self.events_left + 1
        ]))?;
        let mut published = None;
        while let Some(r) = db(rows.next())? {
            (self.check)()?;
            self.events_left = self.events_left.checked_sub(1).ok_or(UNAVAILABLE)?;
            if db(r.get::<_, String>(0))? == "agent.history_inherited"
                && (db(r.get::<_, Option<bool>>(2))? != Some(true)
                    || published.replace(db(r.get::<_, u64>(1))?).is_some())
            {
                return Err(UNAVAILABLE);
            }
        }
        let Some(prefix) = prefix else { return Ok(()) };
        let published = published.filter(|seq| *seq > created).ok_or(UNAVAILABLE)?;
        let at_cut = published <= self.cut.get();
        let grant = authorize_prefix(self.c, self.actor, self.dest, &prefix, self.check)?;
        if let Some(hash) = self.witness.as_mut().filter(|_| at_cut) {
            hash.update([1]);
            hash.update(published.to_be_bytes());
            hash.update(prefix_generation(self.c, &prefix, grant)?);
        }
        for span in inherited_span_chain_checked(self.c, &prefix.base.id, self.check)? {
            (self.check)()?;
            let session: String = db(self.c.query_row(
                "SELECT backing_session_id FROM history_spans WHERE span_id=?1",
                [&span],
                |r| r.get(0),
            ))?;
            let directory = verified_span_directory(self.c, &span, self.nodes_left)?;
            self.nodes_left -= directory.len();
            for (_, node, _) in directory {
                (self.check)()?;
                let turn:Option<u64> = db(self.c.query_row("SELECT CASE WHEN kind='turn' THEN
                    coalesce(json_extract(payload,'$.id'),0) END FROM nodes WHERE session_id=?1 AND id=?2",
                    params![session,node],|r|r.get(0)))?;
                if let Some(turn) = turn {
                    if turn >= prefix.base.next_turn {
                        return Err(UNAVAILABLE);
                    }
                    self.insert(
                        turn,
                        Member {
                            session: session.clone(),
                            result: Some(node),
                            layer: Layer::Sealed,
                            published,
                        },
                    )?;
                }
            }
        }
        Ok(())
    }
}

struct AdmittedRun {
    branch: String,
    run: String,
    operation: String,
    attempt: u64,
    prompt: String,
    parent: String,
    revision: u64,
    epoch: u64,
}

struct Admission {
    run: String,
    position: u64,
    branch_event: u64,
    branch: String,
    prompt: String,
}

impl<'read> Coverage<'read> {
    fn admission(&mut self, turn: u64, m: &Member) -> Result<Admission> {
        // Index by the backing Session and Turn, then match both immutable
        // nodes and the original attempt. Never infer execution from a span.
        let AdmittedRun { branch,run,operation,attempt,prompt,parent,revision,epoch } = db(self.c.query_row(
            "SELECT r.branch_id,r.id,r.operation_id,r.attempt_no,r.prompt_node,r.produced_from_head,r.produced_from_revision,r.produced_from_writer_epoch FROM runs r
             JOIN branches b ON b.session_id=r.session_id AND b.id=r.branch_id
             JOIN llm_attempts a ON a.run_id=r.id AND a.operation_id=r.operation_id AND a.attempt_no=r.attempt_no
             JOIN llm_operations o ON o.id=a.operation_id AND o.session_id=r.session_id
             JOIN nodes p ON p.id=r.prompt_node AND p.session_id=r.session_id AND p.kind='prompt'
               AND json_type(p.payload,'$.turn_id')='integer' AND json_extract(p.payload,'$.turn_id')=r.turn_id
               AND p.parent_id=r.produced_from_head
             LEFT JOIN nodes n ON n.id=r.final_node AND n.session_id=r.session_id AND n.parent_id=p.id
             WHERE r.session_id=?1 AND r.turn_id=?2 AND r.final_node IS ?3 AND (
                (r.status='running' AND r.final_node IS NULL AND b.active_run=r.id AND b.head=p.id)
                OR (r.status<>'running' AND n.kind='turn' AND json_type(n.payload,'$.id')='integer'
                    AND json_extract(n.payload,'$.id')=r.turn_id))",
            params![m.session,turn,m.result],|r|Ok(AdmittedRun {
                branch:r.get(0)?,run:r.get(1)?,operation:r.get(2)?,attempt:r.get(3)?,prompt:r.get(4)?,
                parent:r.get(5)?,revision:r.get(6)?,epoch:r.get(7)?,
            }),
        ))?;
        let original = agent_owner::AgentKey::new(&m.session, &branch);
        if (original == self.dest) != (m.layer == Layer::Local) {
            return Err(UNAVAILABLE);
        }
        // Scan a bounded *raw* operation range: SQL LIMIT after a selective
        // JSON predicate would bound only matches, not evidence examined.
        let mut q = db(self.c.prepare_cached(OP_EVENTS))?;
        let mut rows = db(q.query(params![
            operation,
            m.session,
            branch,
            run,
            attempt,
            self.now.get(),
            self.events_left + 1,
            parent,
            revision,
            epoch
        ]))?;
        let mut matched = None;
        while let Some(r) = db(rows.next())? {
            (self.check)()?;
            self.events_left = self.events_left.checked_sub(1).ok_or(UNAVAILABLE)?;
            if db(r.get::<_, Option<bool>>(2))? == Some(true)
                && matched
                    .replace((db(r.get::<_, u64>(0))?, db(r.get::<_, String>(1))?))
                    .is_some()
            {
                return Err(UNAVAILABLE);
            }
        }
        let (position, txid) = matched.ok_or(UNAVAILABLE)?;
        if (m.layer == Layer::Local && position <= m.published)
            || (m.layer != Layer::Local && position >= m.published)
        {
            return Err(UNAVAILABLE);
        }
        let branch_event:u64 = db(self.c.query_row(
            "SELECT h.seq FROM commit_log h WHERE h.seq=(SELECT seq FROM commit_log WHERE entity_type='branch'
               AND entity_id=?1 AND seq>?2 AND seq<=?3 ORDER BY seq LIMIT 1)
               AND h.tx_id=?4 AND h.kind='branch.advanced' AND h.store_id=(SELECT value FROM store_meta WHERE key='store_id')
               AND json_extract(h.payload_json,'$.cause_type')='prompt_admitted'
               AND json_extract(h.payload_json,'$.cause_id')=?5 AND json_extract(h.payload_json,'$.new_head')=?6
               AND json_extract(h.payload_json,'$.old_head')=?7 AND json_extract(h.payload_json,'$.old_revision')=?8
               AND json_extract(h.payload_json,'$.writer_epoch')=?9",
            params![branch,position,self.now.get(),txid,run,prompt,parent,revision,epoch], |r|r.get(0)))?;
        if m.layer != Layer::Local && branch_event >= m.published {
            return Err(UNAVAILABLE);
        }
        Ok(Admission {
            run,
            position,
            branch_event,
            branch,
            prompt,
        })
    }

    fn disclose(
        &mut self,
        m: &Member,
        original: agent_owner::AgentKey<'_>,
        node: &str,
        at_cut: bool,
    ) -> Result<()> {
        if m.layer != Layer::Sealed {
            if m.layer == Layer::Legacy {
                let view = agent_owner::authorize_permission(
                    self.c,
                    self.actor,
                    original,
                    agent_owner::AgentPermission::View,
                )?;
                if let Some(hash) = self.witness.as_mut().filter(|_| at_cut) {
                    hash.update(view.access_generation);
                }
            }

            context::authorize_node(self.c, &m.session, node, self.actor)?;
            if let Some(hash) = self.witness.as_mut().filter(|_| at_cut) {
                hash.update(context::observation_generation(
                    self.c,
                    self.actor,
                    &m.session,
                    Some(node),
                )?);
            }
        }
        Ok(())
    }

    fn admission_hints(&mut self) -> Result<BTreeMap<u64, String>> {
        let mut hints = BTreeMap::new();
        let mut q = db(self.c.prepare_cached(BRANCH_EVENTS))?;
        let mut rows = db(q.query(params![
            self.dest.branch,
            self.now.get(),
            self.events_left + 1
        ]))?;
        while let Some(r) = db(rows.next())? {
            (self.check)()?;
            self.events_left = self.events_left.checked_sub(1).ok_or(UNAVAILABLE)?;
            if db(r.get::<_, Option<bool>>(1))? == Some(true) {
                if hints.len() == MAX_TURNS {
                    return Err(UNAVAILABLE);
                }
                hints.insert(db(r.get(0))?, db(r.get(2))?);
            }
        }
        Ok(hints)
    }

    fn order(mut self, agent_ref: &str) -> Result<VerifiedOrder<'read>> {
        let created = self.branch(agent_ref)?;
        let mut hints = self.admission_hints()?;
        self.sealed(agent_ref, created)?;
        let mut rows = Vec::with_capacity(self.members.len());
        for (turn, m) in std::mem::take(&mut self.members) {
            (self.check)()?;
            let proof = self.admission(turn, &m)?;
            if m.layer == Layer::Local
                && hints.remove(&proof.branch_event).as_ref() != Some(&proof.run)
            {
                return Err(UNAVAILABLE);
            }
            // Neither a current ref nor its original admission proves that it
            // was in this destination at H. Its publication and both native
            // journal witnesses must also have existed by that cut.
            let at_cut = [m.published, proof.position, proof.branch_event]
                .into_iter()
                .all(|pos| pos <= self.cut.get());
            if let Some(hash) = self.witness.as_mut().filter(|_| at_cut) {
                hash.update([
                    2,
                    match m.layer {
                        Layer::Local => 0,
                        Layer::Legacy => 1,
                        Layer::Sealed => 2,
                    },
                ]);
            }
            self.disclose(
                &m,
                agent_owner::AgentKey::new(&m.session, &proof.branch),
                m.result.as_ref().unwrap_or(&proof.prompt),
                at_cut,
            )?;
            if !at_cut {
                continue;
            }
            if let Some(hash) = &mut self.witness {
                for n in [turn, m.published, proof.position, proof.branch_event] {
                    hash.update(n.to_be_bytes());
                }
                for part in [m.session.as_str(), &proof.run] {
                    hash.update((part.len() as u64).to_be_bytes());
                    hash.update(part.as_bytes());
                }
                // A local prompt can settle between pages. Its execution ID, not
                // mutable status or result attachment, is the timeline identity.
                if m.layer != Layer::Local {
                    let node = m.result.as_deref().ok_or(UNAVAILABLE)?;
                    hash.update((node.len() as u64).to_be_bytes());
                    hash.update(node.as_bytes());
                }
            }
            rows.push(OrderedTurn {
                snapshot: self.c,
                viewer: self.actor,
                turn,
                admission: proof.position,
                reference: format!("{agent_ref}/t:{turn}"),
                member: m,
                branch: proof.branch,
                run: proof.run,
            });
        }
        if !hints.is_empty() {
            return Err(UNAVAILABLE);
        }
        rows.sort_unstable_by(|a, b| {
            b.admission
                .cmp(&a.admission)
                .then_with(|| a.reference.cmp(&b.reference))
        });
        Ok(VerifiedOrder {
            through: self.cut,
            rows,
            proof: self.witness.map(|h| h.finalize().into()).unwrap_or([0; 32]),
        })
    }
}

pub(super) fn order_in(
    tx: &rusqlite::Transaction<'_>,
    caller: &PrincipalId,
    origin_ref: &str,
    agent_ref: &str,
    check: &dyn Fn() -> Result<()>,
) -> Result<Vec<String>> {
    let auth = turn_observation::authorize_read_in(tx, caller, origin_ref, agent_ref)?;
    let dest = agent_owner::AgentKey::new(&auth.session, &auth.branch);
    Ok(
        timeline_in(tx, caller, dest, agent_ref, TimelineCut::FreshOrder, check)?
            .rows
            .into_iter()
            .map(|row| row.reference)
            .collect(),
    )
}

/// Requires exact caller and destination Views in this transaction. Resumes
/// must reconstruct the complete commitment opened by the pager.
pub(crate) fn timeline_in<'read>(
    tx: &'read rusqlite::Transaction<'_>,
    caller: &'read PrincipalId,
    dest: agent_owner::AgentKey<'read>,
    agent_ref: &str,
    mode: TimelineCut,
    check: &'read dyn Fn() -> Result<()>,
) -> Result<VerifiedOrder<'read>> {
    let now = StorePos::tail(tx)?;
    check()?;
    let cut = match mode {
        TimelineCut::Resume { through, .. } if through <= now => through,
        TimelineCut::Resume { .. } => return Err(UNAVAILABLE),
        _ => now,
    };
    let verified = Coverage {
        c: tx,
        actor: caller,
        dest,
        cut,
        now,
        check,
        witness: (!matches!(mode, TimelineCut::FreshOrder)).then(|| {
            let mut h = Sha256::new();
            h.update(b"aw-turn-order-members-v1\0");
            h
        }),
        nodes_left: MAX_NODES,
        events_left: MAX_EVENTS,
        members: BTreeMap::new(),
    }
    .order(agent_ref)?;
    if matches!(mode, TimelineCut::Resume { proof, .. } if proof != verified.proof) {
        return Err(UNAVAILABLE);
    }
    Ok(verified)
}

impl SessionStore {
    /// All destination Turn refs, newest original admission first, at one fresh
    /// read cut. Trusted native Store read, not a Jobs grant or continuation.
    /// Returns no partial result for unsupported, over-budget or hidden history.
    pub fn turn_timeline_order(
        &self,
        caller: &PrincipalId,
        origin_ref: &str,
        agent_ref: &str,
        cancel: &CancellationToken,
    ) -> Result<Vec<String>> {
        host_operation::canonical_target(origin_ref, false)?;
        host_operation::canonical_target(agent_ref, false)?;
        let check = || {
            if cancel.is_cancelled() {
                Err(Error::Cancelled)
            } else {
                Ok(())
            }
        };
        check()?;
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let ordered = order_in(&tx, caller, origin_ref, agent_ref, &check);
        check()?;
        let ordered = ordered.map_err(|e| {
            if matches!(e, Error::Cancelled) {
                e
            } else {
                UNAVAILABLE
            }
        })?;
        db(tx.commit())?;
        check()?;
        Ok(ordered)
    }
}

#[cfg(test)]
#[test]
fn turn_order_raw_ranges_seek_existing_indexes_without_a_sort() {
    let store = SessionStore::in_memory().unwrap();
    let c = store.connection().unwrap();
    for (sql, index) in [
        (SESSION_RUNS, "SEARCH runs USING INDEX"),
        (AGENT_EVENTS, "commit_log_by_entity"),
        (OP_EVENTS, "commit_log_by_entity"),
        (BRANCH_EVENTS, "commit_log_by_entity"),
    ] {
        let mut q = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let args = vec![0; q.parameter_count()];
        let plan = q
            .query_map(rusqlite::params_from_iter(args), |r| r.get::<_, String>(3))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap()
            .join("\n");
        assert!(
            plan.contains(index) && !plan.contains("SCAN ") && !plan.contains("TEMP B-TREE"),
            "{plan}"
        );
    }
}
