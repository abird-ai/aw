//! Authorized source selection, immutable artifacts and additive/compacted
//! projection. There is no model call in preparation, inspection or application.
pub(crate) mod apply;
pub(crate) mod materialized;
pub(crate) mod operations;
mod types;
use super::*;
use aw_agent_core::{ContextBlock, ContextBlockKind, EvidenceRef};
pub use materialized::{MaterializedContextProjection, MaterializedContextRequest};
pub use operations::ContextJournal;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
pub use types::*;

pub const MAX_SOURCES: usize = 16;
pub const MAX_DEPENDENCIES: usize = 512;
pub const MAX_PLANS: i64 = 4096;
pub(crate) fn digest(value: &impl serde::Serialize) -> Result<String> {
    let mut hash = Sha256::new();
    serde_json::to_writer(&mut hash, value).map_err(json_encode_error)?;
    Ok(format!("{:x}", hash.finalize()))
}
pub(crate) fn request_id(value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 128
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    {
        return Err(Error::Config(
            "request ID must be 1..128 portable characters".into(),
        ));
    }
    Ok(())
}
pub(crate) fn authority(c: &Connection) -> Result<String> {
    db(c.query_row(
        "SELECT value FROM context_meta WHERE key='authority'",
        [],
        |r| r.get(0),
    ))
}
pub(crate) fn dependencies(c: &Connection, node: &str) -> Result<Vec<(String, String)>> {
    let mut q=db(c.prepare("SELECT source_session,source_node FROM node_dependencies WHERE node_id=?1 ORDER BY source_session,source_node LIMIT 513"))?;
    let rows = db(q.query_map([node], |r| Ok((r.get(0)?, r.get(1)?))))?;
    let out = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
    if out.len() > MAX_DEPENDENCIES {
        return Err(Error::Limit("derived context dependency bound exceeded"));
    }
    Ok(out)
}
/// Conservative transitive dependency gate. Descendant answers retain these
/// constraints even when a checkpoint hides the imported block from projection.
pub(crate) fn authorize_node(
    c: &Connection,
    session: &str,
    node: &str,
    actor: &PrincipalId,
) -> Result<()> {
    authorize(c, session, actor, false)?;
    let exists: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM nodes WHERE session_id=?1 AND id=?2)",
        params![session, node],
        |r| r.get(0),
    ))?;
    if !exists {
        return Err(Error::Denied("source unavailable or not permitted"));
    }
    for (s, n) in dependencies(c, node)? {
        authorize(c, &s, actor, false)?;
        let exists: bool = db(c.query_row(
            "SELECT EXISTS(SELECT 1 FROM nodes WHERE session_id=?1 AND id=?2)",
            params![s, n],
            |r| r.get(0),
        ))?;
        if !exists {
            return Err(Error::Denied("derived context source unavailable"));
        }
    }
    check_derivations(c, node)?;
    let private: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM context_private_sessions WHERE session_id=?1)",
        [session],
        |r| r.get(0),
    ))?;
    if private && !principal_is_session_owner(c, session, actor)? {
        return Err(Error::Denied(
            "externally imported context is owner-private",
        ));
    }
    Ok(())
}
/// Fingerprint original disclosure generations after authorize_node succeeds.
/// Node identity is excluded so ordinary prompt -> result progression stays live.
pub(crate) fn observation_generation(
    c: &Connection,
    observer: &PrincipalId,
    session: &str,
    node: Option<&str>,
) -> Result<[u8; 32]> {
    let mut sessions = BTreeSet::from([session.to_owned()]);
    let mut requesters = BTreeMap::new();
    let mut nonowner_derivations = BTreeSet::new();
    if let Some(node) = node {
        for (source, _) in dependencies(c, node)? {
            sessions.insert(source);
        }
        // Original derivation gates may authorize a requester other than the
        // observer. Reusing a cursor must not cross that user's security epoch.
        for derivation in derivations(c, node)? {
            if !principal_is_session_owner(c, &derivation.session, &derivation.requester)? {
                nonowner_derivations.insert(derivation.session.clone());
            }
            sessions.insert(derivation.session);
            let user = user_for_principal(c, &derivation.requester)?;
            let generation = user
                .map(|user| -> Result<_> {
                    let epoch: u64 = db(c.query_row(
                        "SELECT security_epoch FROM users WHERE user_id=?1",
                        [&user],
                        |row| row.get(0),
                    ))?;
                    Ok((user, epoch))
                })
                .transpose()?;
            requesters.insert(derivation.requester.as_str().to_owned(), generation);
        }
    }
    let mut hash = Sha256::new();
    hash.update(b"aw-observation-disclosure-v1\0");
    let requesters = json(&requesters)?;
    hash.update((requesters.len() as u64).to_be_bytes());
    hash.update(requesters.as_bytes());
    for source in sessions {
        // Legacy source membership has no generation column. Its original
        // immutable audit supplies one; ordinary Turn audits do not invalidate it.
        // Owners do not depend on these grants. Avoid scanning ordinary
        // owner-only Turn history for irrelevant legacy authority changes.
        let release: u64 = if nonowner_derivations.contains(&source)
            || !principal_is_session_owner(c, &source, observer)?
        {
            db(c.query_row(
                "SELECT COALESCE(MAX(seq),0) FROM audit
                 WHERE session_id=?1 AND action IN (
                    'membership.changed','context.source_release',
                    'draft.audience.changed','draft.mode.changed'
                 )",
                [&source],
                |row| row.get(0),
            ))?
        } else {
            0
        };
        let audience: Option<u64> = db(c
            .query_row(
                "SELECT audience_epoch FROM session_participation_state WHERE session_id=?1",
                [&source],
                |row| row.get(0),
            )
            .optional())?;
        let private: bool = db(c.query_row(
            "SELECT EXISTS(SELECT 1 FROM context_private_sessions WHERE session_id=?1)",
            [&source],
            |row| row.get(0),
        ))?;
        let ceiling = crate::history_owner::source::session_ceiling(c, &source)?;
        hash.update((source.len() as u64).to_be_bytes());
        hash.update(source.as_bytes());
        hash.update(release.to_be_bytes());
        hash.update(audience.unwrap_or(0).to_be_bytes());
        hash.update([u8::from(private)]);
        if let Some(ceiling) = ceiling {
            hash.update([1]);
            hash.update((ceiling.len() as u64).to_be_bytes());
            hash.update(ceiling.as_bytes());
        } else {
            hash.update([0]);
        }
    }
    Ok(hash.finalize().into())
}

pub(crate) fn authorize_tree(c: &Connection, session: &str, actor: &PrincipalId) -> Result<()> {
    authorized_session_record(c, session, actor).map(drop)
}

pub(super) fn authorized_session_record(
    c: &Connection,
    session: &str,
    actor: &PrincipalId,
) -> Result<SessionRecord> {
    authorize(c, session, actor, false)?;
    let mut q=db(c.prepare("SELECT id FROM nodes WHERE session_id=?1 AND id IN (SELECT node_id FROM node_dependencies) LIMIT 10001"))?;
    let ids = db(db(q.query_map([session], |r| r.get::<_, String>(0)))?
        .collect::<rusqlite::Result<Vec<_>>>())?;
    if ids.len() > MAX_SESSION_NODES {
        return Err(Error::Limit("derived tree exceeds view bound"));
    }
    for n in ids {
        authorize_node(c, session, &n, actor)?;
    }
    let record = session_record_in(c, session)?;
    authorize_node(c, session, &record.root_node, actor)?;
    Ok(record)
}

pub(crate) fn audience(c: &Connection, session: &str) -> Result<BTreeSet<PrincipalId>> {
    let owner = stable_user_principal(&session_owner_user(c, session)?)?;
    let mut out = BTreeSet::from([owner]);
    let mut q = db(c.prepare(
        "SELECT principal,principal_user_id FROM members WHERE session_id=?1 LIMIT 1025",
    ))?;
    for row in db(q.query_map([session], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
    }))? {
        let (principal, user) = db(row)?;
        out.insert(match user {
            Some(user) => stable_user_principal(&user)?,
            None => PrincipalId::new(principal)?,
        });
    }
    let mut participants = db(c.prepare(
        "SELECT user_id FROM session_participation_grants
         WHERE session_id=?1 AND status='active' AND can_view=1
         ORDER BY user_id LIMIT 1025",
    ))?;
    for row in db(participants.query_map([session], |r| r.get::<_, String>(0)))? {
        out.insert(stable_user_principal(&db(row)?)?);
    }
    if out.len() > 1025 {
        return Err(Error::Limit("audience too large"));
    }
    Ok(out)
}
pub(crate) fn check_sources(
    c: &Connection,
    actor: &PrincipalId,
    refs: &[EvidenceRef],
) -> Result<()> {
    let auth = authority(c)?;
    for s in refs {
        if s.authority != auth {
            return Err(Error::Denied(
                "cross-authority summary use is not supported",
            ));
        }
        authorize_node(c, &s.session_id, &s.node_id, actor)?;
        if digest(&node_in(c, &s.session_id, &s.node_id)?)? != s.sha256 {
            return Err(Error::Storage("immutable evidence digest mismatch"));
        }
    }
    Ok(())
}
fn plan_manifest(c: &Connection, plan_id: &str) -> Result<Option<String>> {
    db(c.query_row(
        "SELECT manifest_digest FROM context_plan_disclosure WHERE plan_id=?1",
        [plan_id],
        |row| row.get(0),
    )
    .optional())
}

fn artifact_manifest(c: &Connection, artifact_id: &str) -> Result<Option<String>> {
    // The original FK, not a caller-supplied or imported JSON plan ID.
    db(c.query_row(
        "SELECT d.manifest_digest FROM context_artifacts a
         JOIN context_plan_disclosure d ON d.plan_id=a.plan_id
         WHERE a.id=?1",
        [artifact_id],
        |row| row.get(0),
    )
    .optional())
}

fn require_summary_dispatch(c: &Connection, plan: &ContextPlan) -> Result<()> {
    if plan_manifest(c, &plan.id)?.is_some() {
        return Err(Error::Denied(
            "protected context plan permits manual artifacts only",
        ));
    }
    crate::history_owner::source::require_context_dispatch(c, &plan.target.session_id)
}

fn require_private_transfer(c: &Connection, actor: &PrincipalId, session: &str) -> Result<()> {
    let user =
        user_for_principal(c, actor)?.ok_or(Error::Denied("context transfer actor unavailable"))?;
    crate::history_owner::source::require_private_audience(c, session, &user)
}

pub(crate) fn disclosure(
    c: &Connection,
    refs: &[EvidenceRef],
    viewers: &BTreeSet<PrincipalId>,
    manifest: Option<&str>,
) -> Result<()> {
    // A previously ordinary plan/artifact may become protected later.
    // Never acquire authority by recomputing a missing immutable link.
    if manifest.is_none() {
        for session in refs
            .iter()
            .map(|r| r.session_id.as_str())
            .collect::<BTreeSet<_>>()
        {
            if crate::history_owner::source::session_ceiling(c, session)?.is_some() {
                return Err(Error::Denied(
                    "protected context requires original disclosure provenance",
                ));
            }
        }
    }
    for viewer in viewers {
        check_sources(c, viewer, refs)?;
        if let Some(manifest) = manifest {
            crate::history_owner::source::validate_context_manifest(c, viewer, manifest)?;
        }
    }
    Ok(())
}
pub(crate) fn target(
    c: &Connection,
    actor: &PrincipalId,
    t: &TargetHead,
    require_unchanged: bool,
) -> Result<BranchInfo> {
    authorize(c, &t.session_id, actor, true)?;
    authorize_node(c, &t.session_id, &t.head, actor)?;
    let b = branch_in(c, &t.session_id, &t.branch_id)?;
    if require_unchanged && (b.head != t.head || b.revision != t.revision || b.active_run.is_some())
    {
        return Err(Error::Conflict(
            "target moved or busy; candidate retained; choose a target explicitly",
        ));
    }
    Ok(b)
}
pub(crate) fn charge_json(
    remaining: &mut usize,
    value: &impl serde::Serialize,
    refusal: &'static str,
) -> Result<()> {
    *remaining -= aw_agent_core::limits::json_size_within(value, *remaining)
        .map_err(json_encode_error)?
        .ok_or(Error::Limit(refusal))?;
    Ok(())
}

pub(crate) fn path(c: &Connection, session: &str, head: &str) -> Result<Vec<Node>> {
    let mut out = Vec::new();
    let mut id = Some(head.to_owned());
    let mut remaining = MAX_EXPORT_BYTES;
    while let Some(n) = id {
        if out.len() >= MAX_SESSION_NODES {
            return Err(Error::Limit("ancestry too deep"));
        }
        let node = node_in(c, session, &n)?;
        charge_json(
            &mut remaining,
            &node.payload,
            "source path too large; select a narrower scope",
        )?;
        id = node.parent_id.clone();
        out.push(node);
    }
    out.reverse();
    Ok(out)
}
pub(crate) fn artifact_in(c: &Connection, id: &str) -> Result<SummaryArtifact> {
    let body: Option<String> = db(c
        .query_row(
            "SELECT body FROM context_artifacts WHERE id=?1",
            [id],
            |r| r.get(0),
        )
        .optional())?;
    decode(&body.ok_or(Error::Denied("summary unavailable or not permitted"))?)
}
pub(crate) fn artifact_refs(c: &Connection, id: &str) -> Result<Vec<EvidenceRef>> {
    let a = authority(c)?;
    let mut q=db(c.prepare("SELECT session_id,node_id,digest FROM context_artifact_sources WHERE artifact_id=?1 ORDER BY session_id,node_id LIMIT 513"))?;
    let values = db(db(q.query_map([id], |r| {
        Ok(EvidenceRef {
            authority: a.clone(),
            session_id: r.get(0)?,
            node_id: r.get(1)?,
            sha256: r.get(2)?,
        })
    }))?
    .collect::<rusqlite::Result<Vec<_>>>())?;
    if values.len() > MAX_DEPENDENCIES {
        return Err(Error::Limit("artifact dependency limit"));
    }
    Ok(values)
}
pub(crate) fn artifact_owner_principal(
    c: &Connection,
    artifact_id: &str,
    historical_owner: &PrincipalId,
) -> Result<PrincipalId> {
    let owner_user: Option<String> = db(c
        .query_row(
            "SELECT owner_user_id FROM context_artifacts WHERE id=?1",
            [artifact_id],
            |r| r.get(0),
        )
        .optional())?
    .ok_or(Error::Denied("summary unavailable or not permitted"))?;
    owner_user
        .as_deref()
        .map(stable_user_principal)
        .transpose()
        .map(|stable| stable.unwrap_or_else(|| historical_owner.clone()))
}

pub(crate) fn artifact_owned_by(
    c: &Connection,
    artifact_id: &str,
    historical_owner: &PrincipalId,
    actor: &PrincipalId,
) -> Result<bool> {
    let owner = artifact_owner_principal(c, artifact_id, historical_owner)?;
    same_user(c, &owner, actor)
}

pub(crate) fn check_artifact(
    c: &Connection,
    actor: &PrincipalId,
    id: &str,
    require_owner: bool,
) -> Result<SummaryArtifact> {
    let a = artifact_in(c, id)?;
    if require_owner && !artifact_owned_by(c, id, &a.owner, actor)? {
        return Err(Error::Denied(
            "summary candidate is private to its requester",
        ));
    }
    let refs = artifact_refs(c, id)?;
    let manifest = artifact_manifest(c, id)?;
    crate::history_owner::source::validate_inherited_context_pins(
        c,
        actor,
        &a.plan.sources,
        &refs,
        &a.plan.target.session_id,
        manifest.as_deref(),
    )?;
    disclosure(
        c,
        &refs,
        &BTreeSet::from([actor.clone()]),
        manifest.as_deref(),
    )?;
    let owner = artifact_owner_principal(c, id, &a.owner)?;
    source_use(
        c,
        &owner,
        &refs,
        a.identity.as_ref().map(|i| i.account_id.as_str()),
    )?;
    if !a.imported_unverified {
        check_release_versions(c, &owner, &a.plan.release_versions)?;
    }
    if operations::text_hash(&a.text) != a.text_sha256 {
        return Err(Error::Storage("summary content digest mismatch"));
    }
    Ok(a)
}
/// Return semantic nodes in active order. Compaction retains a suffix of this
/// sequence, not a lossy guess at raw ancestry or an isolated replacement string.
pub(crate) fn projected(c: &Connection, session: &str, head: &str) -> Result<Vec<Node>> {
    project_path(path(c, session, head)?)
}

fn project_path(nodes: Vec<Node>) -> Result<Vec<Node>> {
    let mut out = Vec::<Node>::new();
    for n in nodes {
        match n.kind.as_str() {
            "turn" | "context_import" => out.push(n),
            "checkpoint" => {
                out.clear();
                out.push(n);
            }
            "context_compaction" => {
                let payload = ContextNode::deserialize(&n.payload)
                    .map_err(|_| Error::Storage("bad compaction record"))?;
                let suffix = if let Some(keep) = &payload.keep_from {
                    let i = out
                        .iter()
                        .position(|x| &x.id == keep)
                        .ok_or(Error::Storage("compaction kept boundary absent"))?;
                    out.split_off(i)
                } else {
                    Vec::new()
                };
                out.clear();
                out.push(n);
                out.extend(suffix);
            }
            "root" | "prompt" => {}
            _ => return Err(Error::Storage("unknown context node kind")),
        }
    }
    Ok(out)
}
fn block(c: &Connection, n: Node, before_turn: usize) -> Result<ContextBlock> {
    let data: ContextNode =
        serde_json::from_value(n.payload).map_err(|_| Error::Storage("bad context node"))?;
    let artifact = artifact_in(c, &data.artifact_id)?;
    Ok(ContextBlock {
        before_turn,
        node_id: n.id,
        artifact_id: artifact.id,
        kind: if n.kind == "context_compaction" {
            ContextBlockKind::Compaction
        } else {
            ContextBlockKind::Import
        },
        text: artifact.text,
        sources: artifact.plan.dependencies,
    })
}
pub(crate) fn history_from_projected_nodes(
    c: &Connection,
    s: &SessionInfo,
    nodes: Vec<Node>,
    next_turn: u64,
) -> Result<HistoryState> {
    let mut turns = Vec::new();
    let mut summary = None;
    let mut context_blocks = Vec::new();
    for n in nodes {
        match n.kind.as_str() {
            "turn" => turns.push(
                serde_json::from_value(n.payload).map_err(|_| Error::Storage("invalid turn"))?,
            ),
            "checkpoint" => {
                summary = Some(
                    n.payload["summary"]
                        .as_str()
                        .ok_or(Error::Storage("invalid checkpoint"))?
                        .to_owned(),
                )
            }
            _ => context_blocks.push(block(c, n, turns.len())?),
        }
    }
    Ok(HistoryState {
        version: 2,
        turns,
        context_blocks,
        next_turn_id: next_turn,
        summary,
        compacted_through: 0,
        summary_provenance_sha256: None,
        needs_reconciliation: needs_reconciliation_in(c, s)?,
    })
}

pub(crate) fn needs_reconciliation_in(c: &Connection, s: &SessionInfo) -> Result<bool> {
    review_required(c, s, Some(&s.id))
}

/// Observation only. A provably live Run is work to wait for, not a
/// recovery request. Never use this weaker predicate for admission.
pub(crate) fn delivery_needs_inspection_in(c: &Connection, s: &SessionInfo) -> Result<bool> {
    review_required(c, s, None)
}

fn review_required(c: &Connection, s: &SessionInfo, fenced_session: Option<&str>) -> Result<bool> {
    let physical_root = key(&s.binding)?;
    // A child's recursive delegation can require inspection on its own Run
    // root even after its parent settles or the relation is interrupted.
    let review: bool = db(c.query_row(
        "SELECT import_review_needed OR EXISTS(
            SELECT 1 FROM hazards WHERE root_key=?2 AND state='needs_inspection'
         ) FROM sessions WHERE id=?1",
        params![
            s.id,
            crate::subagents::model_only_child_root(&s.id, &physical_root)
        ],
        |r| r.get(0),
    ))?;
    let hazard: bool = if crate::subagents::model_only_child_can_ignore_parent_hazard(
        c,
        &s.id,
        &physical_root,
    )? {
        false
    } else {
        // A live sibling holds the root until settlement. Loading its peer must
        // not latch that temporary wait as interrupted work on the new Agent.
        db(c.query_row(
                "SELECT EXISTS(
                   SELECT 1 FROM hazards h
                   WHERE h.root_key=?1 AND h.state<>'settled'
                     AND (h.session_id=?2 OR h.state<>'running' OR NOT EXISTS(
                       SELECT 1 FROM runs r JOIN local_process_incarnations p
                         ON p.process_id=r.owner_process_id AND p.store_generation=r.owner_store_generation
                       WHERE r.id=h.run_id AND r.session_id=h.session_id AND r.root_key=h.root_key
                         AND r.status='running' AND p.state='active'
                         AND (p.lease_expires_at IS NULL OR p.lease_expires_at>?3)
                     ))
                 )",
                params![physical_root, fenced_session, now()],
                |r| r.get(0),
            ))?
    };
    Ok(hazard || review)
}

pub(crate) fn projected_history(
    c: &Connection,
    s: &SessionInfo,
    b: &BranchInfo,
) -> Result<HistoryState> {
    history_from_projected_nodes(c, s, projected(c, &s.id, &b.head)?, s.next_turn)
}

fn evidence(c: &Connection, source: EvidenceRef, n: Node) -> Result<Evidence> {
    let session = session_in(c, &source.session_id)?;
    let content = match n.kind.as_str() {
        "turn" => {
            let t: aw_agent_core::TurnRecord = serde_json::from_value(n.payload)
                .map_err(|_| Error::Storage("invalid source turn"))?;
            serde_json::json!({"prompt":t.prompt,"answer":t.answer,"outcome":t.outcome,"error":t.error,
                "tool_records":t.tool_records,"model":t.model,"imported_unverified":session.imported,
                "one_prompt_context":prompt_evidence(c,n.parent_id.as_deref().unwrap_or(""))?})
        }
        "checkpoint" => {
            serde_json::json!({"human_authored_unverified_checkpoint":n.payload["summary"]})
        }
        "context_import" | "context_compaction" => {
            let p: ContextNode = serde_json::from_value(n.payload)
                .map_err(|_| Error::Storage("invalid source import"))?;
            let a = artifact_in(c, &p.artifact_id)?;
            serde_json::json!({"derived_summary":a.text,"artifact_id":a.id,"method":a.method,
                "inherited_sources":a.plan.dependencies,"imported_unverified":a.imported_unverified})
        }
        _ => return Err(Error::Storage("unknown source node")),
    };
    Ok(Evidence {
        source,
        kind: n.kind,
        actor: n.actor,
        execution_context: session
            .binding
            .working_directory
            .to_string_lossy()
            .into_owned(),
        content,
    })
}

fn refs_for(
    c: &Connection,
    authority: &str,
    selected: &[(EvidenceRef, Node)],
) -> Result<Vec<EvidenceRef>> {
    let mut refs = BTreeMap::new();
    for (source, _) in selected {
        refs.insert(
            (source.session_id.clone(), source.node_id.clone()),
            Some(source.sha256.clone()),
        );
        for key in dependencies(c, &source.node_id)? {
            refs.entry(key).or_insert(None);
        }
    }
    if refs.len() > MAX_DEPENDENCIES {
        return Err(Error::Limit("source dependency fan-out too large"));
    }
    refs.into_iter()
        .map(|((session_id, node_id), selected_digest)| {
            let sha256 = match selected_digest {
                Some(digest) => digest,
                None => digest(&node_in(c, &session_id, &node_id)?)?,
            };
            Ok(EvidenceRef {
                authority: authority.into(),
                session_id,
                node_id,
                sha256,
            })
        })
        .collect()
}
impl SessionStore {
    /// Authorized planning is local and has no inference side effect. It pins
    /// exact nodes and refuses oversized evidence rather than truncating it.
    pub fn context_prepare(
        &self,
        actor: &PrincipalId,
        request: PrepareContext,
    ) -> Result<ContextPlan> {
        if request.sources.len() > MAX_SOURCES
            || request.focus.len() > 4096
            || !(1024..=aw_agent_core::context::MAX_SUMMARY_INPUT)
                .contains(&request.max_input_bytes)
        {
            return Err(Error::Limit("context source/input limit"));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        target(&tx, actor, &request.target, true)?;
        let actor_user = ensure_user_for_principal(&tx, actor)?;
        let total: i64 = db(tx.query_row(
            "SELECT count(*) FROM context_plans WHERE actor_user_id=?1",
            [&actor_user],
            |r| r.get(0),
        ))?;
        if total >= MAX_PLANS {
            return Err(Error::Limit("summary plan retention bound reached"));
        }
        let target_path = path(&tx, &request.target.session_id, &request.target.head)?;
        let mut selected = Vec::<(String, Node)>::new();
        let mut sources = Vec::new();
        let mut keep_from = None;
        match request.kind {
            PlanKind::Compact { keep_recent_turns } => {
                if !request.sources.is_empty() || keep_recent_turns > 256 {
                    return Err(Error::Config(
                        "compaction uses its active target prefix, not arbitrary sources".into(),
                    ));
                }
                let mut projection = project_path(target_path)?;
                let positions: Vec<_> = projection
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| n.kind == "turn")
                    .map(|(i, _)| i)
                    .collect();
                let cut = if keep_recent_turns == 0 {
                    projection.len()
                } else if positions.len() <= keep_recent_turns {
                    0
                } else {
                    positions[positions.len() - keep_recent_turns]
                };
                keep_from = projection.get(cut).map(|n| n.id.clone());
                projection.truncate(cut);
                selected.extend(
                    projection
                        .into_iter()
                        .map(|n| (request.target.session_id.clone(), n)),
                );
            }
            PlanKind::MaterializedFacts => {
                return Err(Error::Denied(
                    "materialized-fact context must use explicit project_materialized_context; it is not a summary plan",
                ));
            }
            PlanKind::Import => {
                if request.sources.is_empty() {
                    return Err(Error::Config("select at least one source".into()));
                }
                let mut remaining = MAX_EXPORT_BYTES;
                let mut select = |session: String, node: Node| -> Result<()> {
                    charge_json(
                        &mut remaining,
                        &node.payload,
                        "combined source scan exceeds bound; select narrower ranges",
                    )?;
                    selected.push((session, node));
                    Ok(())
                };
                for input in request.sources {
                    authorize(&tx, &input.session_id, actor, false)?;
                    let b = branch_in(&tx, &input.session_id, &input.branch)?;
                    if input.selection.is_inherited() {
                        if input.head.is_some() || input.branch != b.id || b.active_run.is_some() {
                            return Err(Error::Denied("inherited context requires an exact settled Agent branch and no local head override"));
                        }
                        // The local tail is not selected; resolve and authorize
                        // the immutable inherited base and its backing facts.
                        let inherited = crate::history_owner::source::select_inherited_context(
                            &tx,
                            actor,
                            crate::agent_owner::AgentKey::new(&input.session_id, &b.id),
                            &input.selection,
                            &request.target.session_id,
                        )?;
                        for (session, node) in inherited.nodes {
                            select(session, node)?;
                        }
                        sources.push(PinnedSource {
                            session_id: input.session_id,
                            branch_id: b.id,
                            branch_name: b.name,
                            head: b.head,
                            revision: b.revision,
                            selection: input.selection,
                            common_ancestor: None,
                            inherited_history: Some(inherited.pin),
                        });
                        continue;
                    }
                    let mut p = path(&tx, &input.session_id, &b.head)?;
                    if let Some(head) = input.head {
                        let at = p
                            .iter()
                            .position(|n| n.id == head)
                            .ok_or(Error::Denied("source snapshot not in this branch"))?;
                        p.truncate(at + 1);
                    } else if p.last().is_some_and(|n| n.kind == "prompt") {
                        p.pop();
                    }
                    let head = p
                        .last()
                        .ok_or(Error::Denied("source unavailable"))?
                        .id
                        .clone();
                    if p.last().is_some_and(|n| n.kind == "prompt") {
                        return Err(Error::Conflict(
                            "source boundary must be committed and settled",
                        ));
                    }
                    authorize_node(&tx, &input.session_id, &head, actor)?;
                    let common = if input.session_id == request.target.session_id {
                        let target_ids: BTreeSet<_> =
                            target_path.iter().map(|n| n.id.as_str()).collect();
                        p.iter()
                            .rev()
                            .find(|n| target_ids.contains(n.id.as_str()))
                            .map(|n| n.id.clone())
                    } else {
                        None
                    };
                    let start = match &input.selection {
                        Selection::Standalone => {
                            // Use the active projection, not pre-checkpoint history.
                            p = project_path(p)?;
                            0
                        }
                        Selection::Inherited | Selection::InheritedTurns { .. } => {
                            unreachable!("handled inherited selection")
                        }
                        Selection::Divergent => {
                            let common = common.as_ref().ok_or(Error::Config(
                                "different sessions need standalone or explicit range".into(),
                            ))?;
                            p.iter()
                                .position(|n| &n.id == common)
                                .ok_or(Error::Storage("missing common ancestor"))?
                                + 1
                        }
                        Selection::Range { start_exclusive } => {
                            let i = p
                                .iter()
                                .position(|n| &n.id == start_exclusive)
                                .ok_or(Error::Config("range start is not an ancestor".into()))?;
                            if p[i].kind == "prompt" {
                                return Err(Error::Config(
                                    "range cannot split a tool/turn span".into(),
                                ));
                            }
                            i + 1
                        }
                    };
                    for node in p.into_iter().skip(start) {
                        select(input.session_id.clone(), node)?;
                    }
                    sources.push(PinnedSource {
                        session_id: input.session_id,
                        branch_id: b.id,
                        branch_name: b.name,
                        head,
                        revision: b.revision,
                        selection: input.selection,
                        common_ancestor: common,
                        inherited_history: None,
                    });
                }
            }
        }
        let authority = authority(&tx)?;
        let mut used = BTreeSet::new();
        let mut selected_once = Vec::new();
        let mut duplicate_nodes_omitted = 0;
        for (s, n) in selected {
            if matches!(n.kind.as_str(), "root" | "prompt") {
                continue;
            }
            if !used.insert((s.clone(), n.id.clone())) {
                duplicate_nodes_omitted += 1;
                continue;
            }
            authorize_node(&tx, &s, &n.id, actor)?;
            let source = EvidenceRef {
                authority: authority.clone(),
                session_id: s,
                node_id: n.id.clone(),
                sha256: digest(&n)?,
            };
            selected_once.push((source, n));
        }
        if selected_once.is_empty() {
            return Err(Error::Config(
                "no selected divergent/prefix evidence; use plain navigation".into(),
            ));
        }
        let dependencies = refs_for(&tx, &authority, &selected_once)?;
        check_sources(&tx, actor, &dependencies)?;
        source_use(&tx, actor, &dependencies, None)?;
        // Exact local provenance, never an inferred provider release.
        let manifest = crate::history_owner::source::context_manifest(
            &tx,
            actor,
            &dependencies,
            &request.target.session_id,
            &sources,
        )?;
        if manifest.is_some() && !matches!(request.kind, PlanKind::Import) {
            return Err(Error::Denied(
                "protected context currently permits private manual import only",
            ));
        }
        disclosure(
            &tx,
            &dependencies,
            &audience(&tx, &request.target.session_id)?,
            manifest.as_deref(),
        )?;
        let mut ev = Vec::with_capacity(selected_once.len());
        let mut remaining = request.max_input_bytes;
        for (source, node) in selected_once {
            let entry = evidence(&tx, source, node)?;
            charge_json(
                &mut remaining,
                &entry,
                "selected evidence exceeds summary budget; nothing omitted silently",
            )?;
            ev.push(entry);
        }
        let release_versions = release_versions(&tx, actor, &dependencies)?;
        let plan = ContextPlan {
            version: 1,
            id: id("cp")?,
            actor: actor.clone(),
            target: request.target,
            kind: request.kind,
            sources,
            evidence: ev,
            dependencies,
            release_versions,
            duplicate_nodes_omitted,
            keep_from,
            focus: request.focus,
            max_output_bytes: request.max_output_bytes,
            timeout_seconds: request.timeout_seconds,
            created_at: now(),
        };
        let messages = plan.input()?.messages()?;
        if messages
            .iter()
            .map(aw_agent_core::Message::context_bytes)
            .sum::<usize>()
            > request.max_input_bytes
        {
            return Err(Error::Limit(
                "selected evidence exceeds summary input budget; nothing omitted silently",
            ));
        }
        let digest = aw_agent_core::summary_message_digest(&messages)?;
        db(tx.execute("INSERT INTO context_plans(id,actor,target_session,body,digest,created_at,actor_user_id) VALUES(?1,?2,?3,?4,?5,?6,?7)",params![plan.id,actor.as_str(),plan.target.session_id,json(&plan)?,digest,now(),actor_user]))?;
        if let Some(manifest) = manifest {
            db(tx.execute(
                "INSERT INTO context_plan_disclosure(plan_id,manifest_digest) VALUES(?1,?2)",
                params![plan.id, manifest],
            ))?;
        }
        db(tx.commit())?;
        Ok(plan)
    }
    pub fn context_plan(&self, actor: &PrincipalId, id: &str) -> Result<ContextPlan> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let plan = plan_in(&tx, actor, id)?;
        db(tx.commit())?;
        Ok(plan)
    }
    pub fn context_artifact(&self, actor: &PrincipalId, id: &str) -> Result<SummaryArtifact> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let artifact = check_artifact(&tx, actor, id, true)?;
        db(tx.commit())?;
        Ok(artifact)
    }
    pub fn context_target(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<TargetHead> {
        let c = self.connection()?;
        authorize(&c, session, actor, true)?;
        let b = branch_in(&c, session, branch)?;
        authorize_node(&c, session, &b.head, actor)?;
        Ok(TargetHead::from(&b))
    }
}
pub(crate) fn plan_in(c: &Connection, actor: &PrincipalId, id: &str) -> Result<ContextPlan> {
    let actor_user = user_for_principal(c, actor)?;
    let body: Option<String> = db(c
        .query_row(
            "SELECT body FROM context_plans WHERE id=?1 AND actor_user_id=?2",
            params![id, actor_user],
            |r| r.get(0),
        )
        .optional())?;
    let plan: ContextPlan =
        decode(&body.ok_or(Error::Denied("summary plan unavailable or not permitted"))?)?;
    check_sources(c, actor, &plan.dependencies)?;
    source_use(c, actor, &plan.dependencies, None)?;
    check_release_versions(c, actor, &plan.release_versions)?;
    target(c, actor, &plan.target, false)?;
    let manifest = plan_manifest(c, id)?;
    crate::history_owner::source::validate_inherited_context_pins(
        c,
        actor,
        &plan.sources,
        &plan.dependencies,
        &plan.target.session_id,
        manifest.as_deref(),
    )?;
    if manifest.is_some() {
        require_private_transfer(c, actor, &plan.target.session_id)?;
    }
    disclosure(
        c,
        &plan.dependencies,
        &audience(c, &plan.target.session_id)?,
        manifest.as_deref(),
    )?;
    Ok(plan)
}

/// A newly granted viewer must already be entitled to every dependency. This
/// is conservative whole-session disclosure, not automatic declassification.
pub(crate) fn authorize_dependencies_for_grant(
    c: &Connection,
    session: &str,
    member: &PrincipalId,
) -> Result<()> {
    crate::history_owner::source::require_session_reader(c, session, member)?;
    let private: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM context_private_sessions WHERE session_id=?1)",
        [session],
        |r| r.get(0),
    ))?;
    if private && !principal_is_session_owner(c, session, member)? {
        return Err(Error::Denied("external context remains owner-private"));
    }
    let mut q=db(c.prepare("SELECT DISTINCT d.source_session,d.source_node FROM node_dependencies d JOIN nodes n ON n.id=d.node_id WHERE n.session_id=?1 LIMIT 513"))?;
    let rows = db(db(q.query_map([session], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    }))?
    .collect::<rusqlite::Result<Vec<_>>>())?;
    if rows.len() > MAX_DEPENDENCIES {
        return Err(Error::Limit("session dependency grant limit"));
    }
    for (s, n) in rows {
        if s != session {
            authorize_node(c, &s, &n, member)?;
        }
    }
    Ok(())
}

/// Additional owner permission for cross-owner source use. A session read grant
/// is not an inference-destination grant. Account labels refer to trusted current
/// registrations; they are not proof of a remotely attested physical endpoint.
pub(crate) fn source_use(
    c: &Connection,
    actor: &PrincipalId,
    refs: &[EvidenceRef],
    account: Option<&str>,
) -> Result<()> {
    let mut sessions = BTreeSet::new();
    for s in refs {
        sessions.insert(s.session_id.clone());
    }
    for session in sessions {
        authorize(c, &session, actor, false)?;
        if principal_is_session_owner(c, &session, actor)? {
            continue;
        }
        let actor_user = user_for_principal(c, actor)?;
        let grants:Option<String>=db(c.query_row("SELECT accounts_json FROM context_source_grants WHERE session_id=?1 AND ((principal_user_id IS NULL AND principal=?2) OR (?3 IS NOT NULL AND principal_user_id=?3))",params![session,actor.as_str(),actor_user],|r|r.get(0)).optional())?;
        let allowed: Vec<String> =
            decode(&grants.ok_or(Error::Denied("source owner has not granted context use"))?)?;
        if allowed.is_empty() || account.is_some_and(|id| !allowed.iter().any(|v| v == id)) {
            return Err(Error::Denied(
                "summary account is outside the source owner's explicit release",
            ));
        }
    }
    Ok(())
}
struct DerivationAuthority {
    session: String,
    requester: PrincipalId,
    grant: String,
}

fn derivations(c: &Connection, node: &str) -> Result<Vec<DerivationAuthority>> {
    let mut q=db(c.prepare("SELECT source_session,requester,grant_id,requester_user_id FROM context_derivations WHERE node_id=?1 LIMIT 513"))?;
    let rows = db(db(q.query_map([node], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, Option<String>>(3)?,
        ))
    }))?
    .collect::<rusqlite::Result<Vec<_>>>())?;
    if rows.len() > MAX_DEPENDENCIES {
        return Err(Error::Limit("derivation authority bound"));
    }
    rows.into_iter()
        .map(|(session, requester, grant, requester_user_id)| {
            Ok(DerivationAuthority {
                session,
                requester: requester_user_id
                    .as_deref()
                    .map(stable_user_principal)
                    .transpose()?
                    .unwrap_or(PrincipalId::new(requester)?),
                grant,
            })
        })
        .collect()
}

fn check_derivations(c: &Connection, node: &str) -> Result<()> {
    for DerivationAuthority {
        session,
        requester,
        grant,
    } in derivations(c, node)?
    {
        authorize(c, &session, &requester, false)?;
        if !principal_is_session_owner(c, &session, &requester)? {
            let actor_user = user_for_principal(c, &requester)?;
            let active:bool=db(c.query_row("SELECT EXISTS(SELECT 1 FROM context_source_grants WHERE session_id=?1 AND ((principal_user_id IS NULL AND principal=?2) OR (?4 IS NOT NULL AND principal_user_id=?4)) AND grant_id=?3 AND json_array_length(accounts_json)>0)",params![session,requester.as_str(),grant,actor_user],|r|r.get(0)))?;
            if !active {
                return Err(Error::Denied("derived content release was revoked"));
            }
        }
    }
    Ok(())
}
impl SessionStore {
    /// Owner-only source sharing; this does not permit appending to the source,
    /// borrow a provider key, or create a public/team-wide release.
    pub fn context_grant_read(
        &self,
        owner: &PrincipalId,
        session: &str,
        reader: &PrincipalId,
        allow: bool,
        accounts: Vec<String>,
    ) -> Result<()> {
        if accounts.len() > 16 || (!allow && !accounts.is_empty()) {
            return Err(Error::Config("invalid source-account release".into()));
        }
        for account in &accounts {
            PrincipalId::new(account.clone())?;
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        if !principal_is_session_owner(&tx, session, owner)? || same_user(&tx, reader, owner)? {
            return Err(Error::Denied(
                "only the source owner can grant another reader",
            ));
        }
        if allow {
            authorize_dependencies_for_grant(&tx, session, reader)?;
            let reader_user = ensure_user_for_principal(&tx, reader)?;
            db(tx.execute("INSERT INTO members(session_id,principal,can_append,principal_user_id) VALUES(?1,?2,0,?3) ON CONFLICT(session_id,principal) DO UPDATE SET can_append=0,principal_user_id=excluded.principal_user_id",params![session,reader.as_str(),reader_user]))?;
        } else {
            let reader_user = user_for_principal(&tx, reader)?;
            db(tx.execute(
                "DELETE FROM members WHERE session_id=?1 AND (principal=?2 OR (?3 IS NOT NULL AND principal_user_id=?3))",
                params![session, reader.as_str(), reader_user],
            ))?;
        }
        let reader_user = user_for_principal(&tx, reader)?;
        db(tx.execute(
            "DELETE FROM context_source_grants WHERE session_id=?1 AND (principal=?2 OR (?3 IS NOT NULL AND principal_user_id=?3))",
            params![session, reader.as_str(), reader_user],
        ))?;
        if allow && !accounts.is_empty() {
            let reader_user = ensure_user_for_principal(&tx, reader)?;
            db(tx.execute("INSERT INTO context_source_grants(session_id,principal,accounts_json,grant_id,principal_user_id) VALUES(?1,?2,?3,?4,?5)",params![session,reader.as_str(),json(&accounts)?,id("release")?,reader_user]))?;
        }
        audit(
            &tx,
            session,
            owner,
            "context.source_release",
            serde_json::json!({"reader":reader,"read":allow,"summary_accounts":accounts}),
        )?;
        db(tx.commit())?;
        Ok(())
    }
}

fn release_versions(
    c: &Connection,
    actor: &PrincipalId,
    refs: &[EvidenceRef],
) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for s in refs {
        if !principal_is_session_owner(c, &s.session_id, actor)? {
            let actor_user = user_for_principal(c, actor)?;
            let id: String = db(c.query_row(
                "SELECT grant_id FROM context_source_grants WHERE session_id=?1 AND ((principal_user_id IS NULL AND principal=?2) OR (?3 IS NOT NULL AND principal_user_id=?3))",
                params![s.session_id, actor.as_str(), actor_user],
                |r| r.get(0),
            ))?;
            out.insert(s.session_id.clone(), id);
        }
    }
    Ok(out)
}
fn check_release_versions(
    c: &Connection,
    actor: &PrincipalId,
    versions: &BTreeMap<String, String>,
) -> Result<()> {
    for (session, expected) in versions {
        let actor_user = user_for_principal(c, actor)?;
        let valid:bool=db(c.query_row("SELECT EXISTS(SELECT 1 FROM context_source_grants WHERE session_id=?1 AND ((principal_user_id IS NULL AND principal=?2) OR (?4 IS NOT NULL AND principal_user_id=?4)) AND grant_id=?3)",params![session,actor.as_str(),expected,actor_user],|r|r.get(0)))?;
        if !valid {
            return Err(Error::Denied(
                "source release changed; derived context withheld",
            ));
        }
    }
    Ok(())
}

fn prompt_membership(c: &Connection, prompt: &str) -> Result<Vec<String>> {
    let mut q=db(c.prepare("SELECT artifact_id FROM context_prompt_attachments WHERE prompt_node=?1 ORDER BY artifact_id LIMIT 9"))?;
    let out =
        db(db(q.query_map([prompt], |r| r.get::<_, String>(0)))?
            .collect::<rusqlite::Result<Vec<_>>>())?;
    if out.len() > 8 {
        return Err(Error::Limit("prompt context attachment bound"));
    }
    Ok(out)
}

/// Exact per-occurrence content bounds. None preserves original full-artifact
/// representation; present bounds contain at least one strict UTF-8 prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PromptContextProjection {
    pub artifact_ids: Vec<String>,
    pub prefix_bytes: Option<Vec<Option<usize>>>,
}

impl PromptContextProjection {
    pub(crate) fn validate_shape(&self) -> Result<()> {
        if self.artifact_ids.len() > 8 {
            return Err(Error::Limit("prompt context projection bound"));
        }
        if self
            .artifact_ids
            .iter()
            .any(|id| id.is_empty() || id.len() > 128)
        {
            return Err(Error::Protocol("invalid prompt context artifact identity"));
        }
        if let Some(prefixes) = &self.prefix_bytes {
            if prefixes.len() != self.artifact_ids.len() || prefixes.iter().all(Option::is_none) {
                return Err(Error::Protocol("noncanonical prompt context prefix bounds"));
            }
            for bytes in prefixes.iter().flatten() {
                aw_agent_core::ContextPrefix::new(*bytes)?;
            }
        }
        Ok(())
    }

    pub(crate) fn text_at<'a>(&self, index: usize, text: &'a str) -> Result<&'a str> {
        self.validate_shape()?;
        if index >= self.artifact_ids.len() {
            return Err(Error::Protocol("prompt context occurrence unavailable"));
        }
        match self
            .prefix_bytes
            .as_ref()
            .and_then(|prefixes| prefixes[index])
        {
            Some(bytes) => {
                if bytes >= text.len() {
                    return Err(Error::Protocol(
                        "prompt context bound must be a strict prefix",
                    ));
                }
                aw_agent_core::ContextPrefix::new(bytes)?.text(text)
            }
            None => Ok(text),
        }
    }
}

fn validate_prompt_projection(
    c: &Connection,
    prompt: &str,
    projection: &PromptContextProjection,
) -> Result<()> {
    projection.validate_shape()?;
    let is_prompt: bool = db(c.query_row(
        "SELECT EXISTS(SELECT 1 FROM nodes WHERE id=?1 AND kind='prompt')",
        [prompt],
        |r| r.get(0),
    ))?;
    if !is_prompt {
        return Err(Error::Protocol(
            "context projection requires an original prompt",
        ));
    }
    let membership: BTreeSet<_> = prompt_membership(c, prompt)?.into_iter().collect();
    if projection
        .artifact_ids
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        != membership
    {
        return Err(Error::Conflict(
            "prompt context projection differs from attachment membership",
        ));
    }
    if projection.prefix_bytes.is_some() {
        for (index, id) in projection.artifact_ids.iter().enumerate() {
            let artifact = artifact_in(c, id)?;
            projection.text_at(index, &artifact.text)?;
        }
    }
    Ok(())
}

/// Exact admitted order/content, including repeated artifacts and explicit empty.
/// Legacy absence carries no projection evidence; membership owns provenance.
pub(crate) fn prompt_projection(
    c: &Connection,
    prompt: &str,
) -> Result<Option<PromptContextProjection>> {
    let body: Option<(String, Option<String>)> = db(c
        .query_row(
            "SELECT artifact_ids_json,prefix_bytes_json FROM context_prompt_projections WHERE prompt_node=?1",
            [prompt],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional())?;
    body.map(|(artifacts, prefixes)| {
        let projection = PromptContextProjection {
            artifact_ids: decode(&artifacts)?,
            prefix_bytes: prefixes.map(|body| decode(&body)).transpose()?,
        };
        validate_prompt_projection(c, prompt, &projection)?;
        Ok(projection)
    })
    .transpose()
}

/// Original admission/import transaction only; never replaces an existing fact.
pub(crate) fn record_prompt_projection(
    c: &Connection,
    prompt: &str,
    projection: &PromptContextProjection,
) -> Result<()> {
    validate_prompt_projection(c, prompt, projection)?;
    db(c.execute(
        "INSERT OR IGNORE INTO context_prompt_projections(prompt_node,artifact_ids_json,prefix_bytes_json) VALUES(?1,?2,?3)",
        params![prompt, json(&projection.artifact_ids)?, projection.prefix_bytes.as_ref().map(json).transpose()?],
    ))?;
    if prompt_projection(c, prompt)?.as_ref() != Some(projection) {
        return Err(Error::Conflict("prompt context projection is immutable"));
    }
    Ok(())
}

pub(crate) fn prompt_artifacts(c: &Connection, prompt: &str) -> Result<Vec<String>> {
    match prompt_projection(c, prompt)? {
        Some(projection) => Ok(projection.artifact_ids),
        None => prompt_membership(c, prompt),
    }
}
fn prompt_evidence(c: &Connection, prompt: &str) -> Result<Vec<serde_json::Value>> {
    let projection = match prompt_projection(c, prompt)? {
        Some(projection) => projection,
        None => PromptContextProjection {
            artifact_ids: prompt_membership(c, prompt)?,
            prefix_bytes: None,
        },
    };
    projection.artifact_ids.iter().enumerate().map(|(index, id)| {
        let artifact = artifact_in(c, id)?;
        let text = projection.text_at(index, &artifact.text)?;
        let mut evidence = serde_json::json!({"artifact_id":id,"text":text,"sources":artifact.plan.dependencies,"unverified":artifact.imported_unverified});
        if let Some(bytes) = projection.prefix_bytes.as_ref().and_then(|prefixes| prefixes[index]) {
            evidence["prefix_bytes"] = serde_json::json!(bytes);
        }
        Ok(evidence)
    }).collect()
}

/// A read grant is not permission to send derived facts to an arbitrary model.
/// Check the selected current account for all inherited and one-shot sources.
/// The host still owns concrete endpoint/credential registration; IDs are not
/// cryptographic attestation of its configured physical destination.
pub(crate) fn authorize_model_context(
    c: &Connection,
    session: &str,
    branch: &BranchInfo,
    identity: &aw_agent_core::InvocationIdentity,
) -> Result<()> {
    authorize_model_context_for_participation(
        c,
        session,
        branch,
        identity,
        crate::SessionParticipationAction::Submit,
    )
}

pub(crate) fn authorize_model_context_for_participation(
    c: &Connection,
    session: &str,
    branch: &BranchInfo,
    identity: &aw_agent_core::InvocationIdentity,
    action: crate::SessionParticipationAction,
) -> Result<()> {
    authorize_model_context_with_source(
        c,
        session,
        branch,
        identity,
        action,
        None,
        ModelContextScope::Pending,
    )
    .map(drop)
}

#[derive(Clone, Copy)]
pub(crate) enum ModelContextScope {
    Pending,
    Admitted,
}

/// Return the pending blocks covered by this authorization. Admitted work
/// uses its original prompt, never newly pending attachments.
pub(crate) fn authorize_model_context_with_source(
    c: &Connection,
    session: &str,
    branch: &BranchInfo,
    identity: &aw_agent_core::InvocationIdentity,
    action: crate::SessionParticipationAction,
    source: Option<&crate::sandbox_owner::execution::SandboxExecutionGuard<'_>>,
    scope: ModelContextScope,
) -> Result<Vec<ContextBlock>> {
    match authorize(c, session, &identity.actor, true) {
        Ok(()) => {}
        Err(Error::Denied(_)) => {
            match crate::session_participation::authorize_in(c, &identity.actor, session, action) {
                Ok(_) => {
                    return authorize_model_context_after_append_authorized(
                        c, session, branch, identity, source, scope,
                    );
                }
                Err(Error::Denied(_)) => {}
                Err(error) => return Err(error),
            }
            #[cfg(feature = "multiplayer")]
            if action == crate::SessionParticipationAction::Submit
                && crate::multiplayer::draft_submit_authorized_in(c, session, &identity.actor)?
            {
                return authorize_model_context_after_append_authorized(
                    c, session, branch, identity, source, scope,
                );
            }
            return Err(Error::Denied(match action {
                crate::SessionParticipationAction::Submit => {
                    "model context requires legacy append or explicit Submit authority"
                }
                crate::SessionParticipationAction::Control => {
                    "model context requires legacy append or explicit Control authority"
                }
                _ => "model context requires an executable Session participation authority",
            }));
        }
        Err(error) => return Err(error),
    }
    authorize_model_context_after_append_authorized(c, session, branch, identity, source, scope)
}

fn authorize_model_context_after_append_authorized(
    c: &Connection,
    session: &str,
    branch: &BranchInfo,
    identity: &aw_agent_core::InvocationIdentity,
    source: Option<&crate::sandbox_owner::execution::SandboxExecutionGuard<'_>>,
    scope: ModelContextScope,
) -> Result<Vec<ContextBlock>> {
    match source {
        Some(source) => source.require_in(c, &identity.actor, session, &branch.id, false)?,
        None => crate::sandbox_owner::require_execution_in(c, session)?,
    }
    crate::history_owner::source::require_context_dispatch(c, session)?;
    authorize_node(c, session, &branch.head, &identity.actor)?;
    materialized::authorize_projected_for_model(c, &identity.actor, session, branch)?;
    let mut refs = node_dependency_refs(c, &branch.head)?;
    let pending = match scope {
        ModelContextScope::Pending => {
            let pending = apply::pending_context(c, &identity.actor, session, branch)?;
            for block in &pending {
                refs.extend(artifact_refs(c, &block.artifact_id)?);
            }
            pending
        }
        ModelContextScope::Admitted => {
            // Only the original active prompt owns this exact selected closure.
            // Unadmitted attachments keep their original target and pending gates.
            let active: bool = db(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM runs WHERE id=?1 AND session_id=?2
                 AND branch_id=?3 AND prompt_node=?4 AND status='running')",
                params![branch.active_run, session, branch.id, branch.head],
                |row| row.get(0),
            ))?;
            if !active {
                return Err(Error::Conflict(
                    "admitted context requires its active original prompt",
                ));
            }
            Vec::new()
        }
    };
    if refs.len() > MAX_DEPENDENCIES * 2 {
        return Err(Error::Limit("model source closure exceeded"));
    }
    authorize_model_sources(c, &identity.actor, &refs, &identity.account_id)?;
    Ok(pending)
}
fn node_dependency_refs(c: &Connection, node: &str) -> Result<Vec<EvidenceRef>> {
    let mut refs = Vec::new();
    let authority = authority(c)?;
    for (session_id, node_id) in dependencies(c, node)? {
        let n = node_in(c, &session_id, &node_id)?;
        refs.push(EvidenceRef {
            authority: authority.clone(),
            session_id,
            node_id,
            sha256: digest(&n)?,
        });
    }
    Ok(refs)
}

fn authorize_model_sources(
    c: &Connection,
    actor: &PrincipalId,
    refs: &[EvidenceRef],
    account: &str,
) -> Result<()> {
    check_sources(c, actor, refs)?;
    source_use(c, actor, refs, Some(account))?;
    ensure_reviewed_sources(c, refs)
}

pub(crate) fn ensure_reviewed_sources(c: &Connection, refs: &[EvidenceRef]) -> Result<()> {
    for s in refs {
        let review: bool = db(c.query_row(
            "SELECT import_review_needed<>0 FROM sessions WHERE id=?1",
            [&s.session_id],
            |r| r.get(0),
        ))?;
        if review {
            return Err(Error::Denied(
                "review imported source before generating or reusing model context",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod phase30_artifact_owner_regressions {
    use super::*;

    #[test]
    fn stable_artifact_owner_projection_beats_same_historical_principal_text() {
        let store = SessionStore::in_memory().unwrap();
        let local = PrincipalId::new("unix:1000").unwrap();
        let local_user = store.current_user(&local).unwrap();
        let c = store.connection().unwrap();
        c.execute(
            "INSERT INTO users(user_id,realm_id,status,display_json,security_epoch,created_at) VALUES('usr_remote_fixture','remote','active','{}',1,999)",
            [],
        )
        .unwrap();
        c.execute(
            "INSERT INTO context_artifacts(id,owner,plan_id,operation_id,body,created_at,owner_user_id) VALUES('ca_owner_collision','unix:1000',NULL,NULL,'{}',1,'usr_remote_fixture')",
            [],
        )
        .unwrap();
        assert_ne!(local_user.user_id, "usr_remote_fixture");
        assert_eq!(
            artifact_owner_principal(&c, "ca_owner_collision", &local)
                .unwrap()
                .as_str(),
            "user:usr_remote_fixture"
        );
        assert!(!artifact_owned_by(&c, "ca_owner_collision", &local, &local).unwrap());
        assert!(artifact_owned_by(&c, "ca_missing", &local, &local).is_err());
    }
}
