//! Link source custody to one original direct ToolStarted/ToolFinished pair.
//! The journal owns the effect; the commit log records only custody/release.
use super::{SandboxEffectOutcome, SandboxEffectPlan, SandboxEffectRequest};
use crate::{
    agent_owner::{self, AgentKey, AgentPermission},
    db, durability,
    journal::sequenced_journal_row,
    label,
    store_scope::StoreScope,
    EffectiveSourceBinding, Error, Result, SessionStore, VersionedSourceBinding,
};
use aw_agent_core::{
    journal::same_tool_intent, tool::ToolBindingSnapshot, DriverKey, InvocationIdentity,
    JournalEntry, NamedSourceAccess, Outcome, PrincipalId, SourceAccess, SourceSetLimit,
    ToolEffect, ToolRecord, ToolSourceEvidence, ToolStatus, TurnRecord as Turn,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::borrow::Cow;

pub(crate) const EFFECT_PREFIX: &str = "source-tool:";
const ENTITY: &str = "source_effect";
const CLAIMED: &str = "source.effect.claimed";
const RELEASED: &str = "source.effect.released";
const QUIESCENT: &str = "source.effect.quiescent";

/// Original journal identity, not a capability or a new attempt ID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Intent {
    pub(super) agent_ref: String,
    pub(super) turn_id: u64,
    pub(super) call_id: String,
    pub(super) run_id: String,
    pub(super) started_seq: u64,
    pub(super) actor: PrincipalId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) node: Option<aw_tools::filesystem::job_manager::NodeExecutionBinding>,
}

impl Intent {
    pub(super) fn effect_id(&self) -> String {
        match &self.node {
            Some(node) => format!("{EFFECT_PREFIX}{}:{}", self.started_seq, node.coordinate),
            None => format!("{EFFECT_PREFIX}{}", self.started_seq),
        }
    }
}

struct Observation {
    intent: Intent,
    record: ToolRecord,
    source: ToolSourceEvidence,
    terminal: Option<(u64, ToolRecord)>,
    active: bool,
    writer_epoch: u64,
}

fn require_start(
    record: &ToolRecord,
    source: Option<ToolSourceEvidence>,
) -> Result<ToolSourceEvidence> {
    let source = source.ok_or(Error::Conflict(
        "original ToolStarted lacks exact source provenance",
    ))?;
    label(&record.call.id, 128)?;
    record.call.validate_envelope()?;
    source.validate()?;
    if record.authored.is_some()
        || record.status != ToolStatus::Running
        || record.output.is_some()
        || !(matches!(
            record.effect,
            ToolEffect::Read | ToolEffect::Write | ToolEffect::Process
        ) || (record.effect == ToolEffect::Control
            && record.call.name == "batch"
            && source
                .claim_route
                .is_some_and(aw_agent_core::tool::ToolClaimRoute::is_source_graph)))
    {
        return Err(Error::Conflict("invalid original source effect intent"));
    }
    Ok(source)
}

fn require_finish(
    started_seq: u64,
    started: &ToolRecord,
    seq: u64,
    finished: &ToolRecord,
) -> Result<()> {
    if seq <= started_seq
        || !same_tool_intent(started, finished)
        || matches!(finished.status, ToolStatus::Running | ToolStatus::Denied)
    {
        return Err(Error::Conflict(
            "original ToolFinished does not match its unique intent",
        ));
    }
    Ok(())
}

fn observe(c: &Connection, agent_ref: &str, turn_id: u64, call_id: &str) -> Result<Observation> {
    label(agent_ref, 2048)?;
    label(call_id, 128)?;
    if turn_id == 0 {
        return Err(Error::Config(
            "source effect requires an original Turn".into(),
        ));
    }
    let (session, branch) = agent_owner::key_for_ref(c, agent_ref)?;
    let (run_id, identity, active, writer_epoch): (String, String, bool, u64) = db(c
        .query_row(
            "SELECT r.id,r.identity_json,r.status='running' AND b.active_run IS r.id,
                    r.produced_from_writer_epoch
         FROM runs r JOIN branches b ON b.session_id=r.session_id AND b.id=r.branch_id
         WHERE r.session_id=?1 AND r.branch_id=?2 AND r.turn_id=?3",
            params![session, branch, turn_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional())?
    .ok_or(Error::Denied("original source effect Turn unavailable"))?;
    let mut query = db(c.prepare_cached(
        "SELECT payload,seq,kind FROM run_events
         WHERE run_id=?1 AND kind IN ('tool_started','tool_finished','tool_denied')
           AND json_extract(payload,'$.record.call.id')=?2 ORDER BY seq LIMIT 3",
    ))?;
    let mut rows = db(query.query(params![run_id, call_id]))?;
    let start = db(rows.next())?.ok_or(Error::Conflict("original ToolStarted is missing"))?;
    let (started_seq, JournalEntry::ToolStarted { record, source }) = sequenced_journal_row(start)?
    else {
        return Err(Error::Conflict("original ToolStarted is missing"));
    };
    if record.call.id != call_id {
        return Err(Error::Conflict("invalid original source effect intent"));
    }
    let source = require_start(&record, source)?;
    let terminal = if let Some(row) = db(rows.next())? {
        let (seq, JournalEntry::ToolFinished { record: finished }) = sequenced_journal_row(row)?
        else {
            return Err(Error::Conflict(
                "original source effect journal is ambiguous",
            ));
        };
        require_finish(started_seq, &record, seq, &finished)?;
        if db(rows.next())?.is_some() {
            return Err(Error::Conflict(
                "original ToolFinished does not match its unique intent",
            ));
        }
        Some((seq, finished))
    } else {
        None
    };
    // The original authority segment at start, not the current Agent ACL.
    // The original owner Input has no participant evidence. Only its
    // exact historical Actor dispatch may corroborate the Run identity.
    let segment: Option<String> = db(c
        .query_row(
            "SELECT payload FROM run_events WHERE run_id=?1 AND seq<?2
           AND kind='authority_segment_started' ORDER BY seq DESC LIMIT 1",
            params![run_id, started_seq],
            |row| row.get(0),
        )
        .optional())?;
    let actor = if let Some(segment) = segment {
        let JournalEntry::AuthoritySegmentStarted { segment } = crate::decode(&segment)? else {
            return Err(Error::Storage("invalid original AuthoritySegment"));
        };
        segment.validate()?;
        match segment.evidence {
            Some(evidence) => evidence.actor,
            None if segment.ordinal == 1
                && segment.boundary == aw_agent_core::AuthorityBoundaryKind::Input =>
            {
                let (head, revision, prompt_node): (String, u64, String) = db(c.query_row(
                    "SELECT produced_from_head,produced_from_revision,prompt_node FROM runs WHERE id=?1",
                    [&run_id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                ))?;
                let prompt = crate::node_in(c, &session, &prompt_node)?;
                let actor = crate::decode::<InvocationIdentity>(&identity)?.actor;
                let input = crate::actor_admission::source_dispatch_in(
                    c,
                    &session,
                    &branch,
                    &head,
                    revision,
                    turn_id,
                    writer_epoch,
                    prompt.payload["prompt"]
                        .as_str()
                        .ok_or(Error::Storage("source Run prompt unavailable"))?,
                    false,
                )?;
                if prompt.actor != actor
                    || segment.boundary_id
                        != format!("input:{}:{}", input.message_id, input.message_id)
                {
                    return Err(Error::Denied(
                        "source Run differs from its original owner Input segment",
                    ));
                }
                actor
            }
            None => {
                return Err(Error::Denied(
                    "original authority segment actor unavailable",
                ))
            }
        }
    } else {
        crate::decode::<InvocationIdentity>(&identity)?.actor
    };
    Ok(Observation {
        intent: Intent {
            agent_ref: agent_ref.to_owned(),
            turn_id,
            call_id: call_id.to_owned(),
            run_id,
            started_seq,
            actor,
            node: None,
        },
        record,
        source,
        terminal,
        active,
        writer_epoch,
    })
}

pub(super) fn admit_in(
    tx: &Transaction<'_>,
    request: &SandboxEffectRequest,
    turn_id: u64,
    call: &aw_agent_core::ToolCall,
    binding: &ToolBindingSnapshot,
    admitted: Option<&Intent>,
) -> Result<Intent> {
    let observed = observe(tx, &request.agent_ref, turn_id, &call.id)?;
    if !observed.active
        || observed.record.effect == ToolEffect::Control
        || observed.terminal.is_some()
        || observed.intent.actor != request.actor
        || &observed.record.call != call
        || observed.record.call.name != binding.name
        || observed.record.effect != binding.effect
        || observed.record.execution_site != binding.execution_site
        || !observed.source.matches_source(&binding.source)
        || observed
            .source
            .claim_route
            .is_some_and(|route| Some(route) != binding.claim_route)
        || (binding.effect == ToolEffect::Read
            && request
                .sources
                .iter()
                .any(|source| source.access == SourceAccess::ReadWrite))
    {
        return Err(Error::Denied(
            "source effect differs from its active original tool intent",
        ));
    }
    let (session, _) = agent_owner::key_for_ref(tx, &request.agent_ref)?;
    crate::workspace_writer::verify_writer_epoch_for_session(tx, &session, observed.writer_epoch)?;
    require_launchable_intent(tx, &observed.intent, admitted)?;
    Ok(observed.intent)
}

fn require_launchable_intent(
    tx: &Transaction<'_>,
    intent: &Intent,
    admitted: Option<&Intent>,
) -> Result<()> {
    if let Some(admitted) = admitted {
        if admitted != intent {
            return Err(Error::Conflict("original admitted tool intent changed"));
        }
        require_claim(tx, admitted)?;
        if fact_in::<Release>(tx, &admitted.effect_id(), RELEASED)?.is_some()
            || fact_in::<SandboxEffectOutcome>(tx, &admitted.effect_id(), QUIESCENT)?.is_some()
        {
            return Err(Error::Conflict(
                "original source effect is no longer launchable",
            ));
        }
    } else if claim_in(tx, &intent.effect_id())?.is_some() {
        return Err(Error::Conflict(
            "original source effect was already claimed; never relaunch",
        ));
    }
    Ok(())
}

/// One immutable custody link. Retain the named modes and digest of the
/// complete versioned bindings, not a second copy of source state or ToolRecord.
/// The original barrier prevents participating structural mutation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Claim {
    intent: Intent,
    sandbox_ref: String,
    store_generation: u64,
    driver: DriverKey,
    sources: Vec<NamedSourceAccess>,
    bindings_digest: [u8; 32],
    // Older claims predate the protected-source disclosure contract.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    disclosure_manifest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vault_projection: Option<crate::VaultProcessProjectionClaim>,
}

fn bindings_digest<'a>(
    sources: impl Iterator<Item = (&'a VersionedSourceBinding, SourceAccess)>,
) -> Result<[u8; 32]> {
    let mut hash = Sha256::new();
    hash.update(b"aw-source-effect-bindings-v1\0");
    for source in sources {
        let encoded = crate::json(&source)?;
        hash.update((encoded.len() as u64).to_be_bytes());
        hash.update(encoded.as_bytes());
    }
    Ok(hash.finalize().into())
}

fn fact_in<T: serde::de::DeserializeOwned>(
    c: &Connection,
    effect_id: &str,
    kind: &str,
) -> Result<Option<T>> {
    let mut query = db(c.prepare_cached(
        "SELECT store_id,payload_json FROM commit_log
         WHERE entity_type='source_effect' AND entity_id=?1 AND kind=?2 LIMIT 2",
    ))?;
    let mut rows = db(query.query(params![effect_id, kind]))?;
    let Some(row) = db(rows.next())? else {
        return Ok(None);
    };
    if db(row.get::<_, String>(0))? != StoreScope::load(c)?.id().as_str() {
        return Err(Error::Conflict("source effect belongs to another Store"));
    }
    let encoded = db(row.get_ref(1))?
        .as_str()
        .map_err(|_| Error::Storage("invalid source effect custody fact"))?;
    #[derive(Deserialize)]
    struct Payload<T> {
        sync_scope: String,
        fact: T,
    }
    let payload: Payload<T> = crate::decode(encoded)?;
    if db(rows.next())?.is_some() {
        return Err(Error::Storage("duplicate source effect custody fact"));
    }
    if payload.sync_scope != "local" {
        return Err(Error::Storage("source effect custody must be local"));
    }
    Ok(Some(payload.fact))
}

fn claim_in(c: &Connection, effect_id: &str) -> Result<Option<Claim>> {
    let claim: Option<Claim> = fact_in(c, effect_id, CLAIMED)?;
    if let Some(claim) = &claim {
        if claim.intent.effect_id() != effect_id {
            return Err(Error::Storage("source effect custody identity changed"));
        }
    }
    Ok(claim)
}

// The original start sequence owns its exact key and every node key.
// Include standalone facts and leases: neither can be ignored as no-start.
fn visit_custody_ids(
    c: &Connection,
    base: &str,
    mut visit: impl FnMut(&str) -> Result<()>,
) -> Result<()> {
    let mut query = db(c.prepare_cached(
        "SELECT entity_id FROM commit_log WHERE entity_type='source_effect' AND entity_id=?1
         UNION
         SELECT entity_id FROM commit_log WHERE entity_type='source_effect'
           AND entity_id>=(?1||':') AND entity_id<(?1||';')
         UNION
         SELECT run_id FROM local_coordination_leases
         WHERE scope_kind='execution' AND scope_key GLOB 'source-mutation:*'
           AND (run_id=?1 OR (run_id>=(?1||':') AND run_id<(?1||';')))",
    ))?;
    let mut rows = db(query.query([base]))?;
    while let Some(row) = db(rows.next())? {
        let id = db(row.get_ref(0))?
            .as_str()
            .map_err(|_| Error::Storage("invalid source custody identity"))?;
        visit(id)?;
    }
    Ok(())
}

fn require_no_custody(c: &Connection, effect_id: &str) -> Result<()> {
    visit_custody_ids(c, effect_id, |_| {
        Err(Error::Conflict(
            "unclaimed intent has contradictory source custody",
        ))
    })
}

fn append_fact(
    tx: &Transaction<'_>,
    effect_id: &str,
    kind: &str,
    actor: &PrincipalId,
    fact: &impl Serialize,
) -> Result<()> {
    durability::commit_event(
        tx,
        &durability::tx_id()?,
        kind,
        ENTITY,
        effect_id,
        Some(actor),
        serde_json::json!({"sync_scope":"local","fact":fact}),
    )
}

pub(super) fn claim_effect_in(
    tx: &Transaction<'_>,
    intent: &Intent,
    plan: &SandboxEffectPlan,
    scope: &StoreScope,
    vault_projection: Option<crate::VaultProcessProjectionClaim>,
) -> Result<()> {
    if plan.effect_id != intent.effect_id()
        || plan.grant.agent_ref != intent.agent_ref
        || plan.grant.actor != intent.actor
        || claim_in(tx, &plan.effect_id)?.is_some()
    {
        return Err(Error::Conflict("original source effect custody changed"));
    }
    let mut claim = Claim {
        intent: intent.clone(),
        sandbox_ref: plan.grant.sandbox_ref.clone(),
        store_generation: scope.restore_generation(),
        driver: plan.driver.driver.clone(),
        sources: plan
            .grant
            .sources
            .iter()
            .map(|source| NamedSourceAccess {
                name: source.binding.binding.name.clone(),
                access: source.access,
            })
            .collect(),
        bindings_digest: bindings_digest(
            plan.grant.sources.iter().map(|s| (&s.binding, s.access)),
        )?,
        disclosure_manifest: None,
        vault_projection,
    };
    // Before any source/Process effect or its result can be exposed, seal
    // the actual complete source custody's conservative disclosure ceiling.
    // A claim is potential exposure, not a claim of successful execution.
    let (session, _) = agent_owner::key_for_ref(tx, &intent.agent_ref)?;
    let digest = crate::context::digest(&claim)?;
    let mut facts = vec![format!(
        "source-claim:{}:{}:{digest}",
        intent.run_id, plan.effect_id
    )];
    if let Some(projection) = vault_projection {
        let digest = crate::context::digest(&projection)?;
        facts.push(format!(
            "vault-claim:{}:{}:{digest}",
            intent.run_id, plan.effect_id
        ));
    }
    claim.disclosure_manifest = Some(crate::history_owner::source::record_claim(
        tx,
        &session,
        &intent.actor,
        facts,
    )?);
    append_fact(tx, &plan.effect_id, CLAIMED, &intent.actor, &claim)
}

// Two seeks on commit_log_by_entity for ToolStarted e: the direct key and
// its ':' node range. Keep distinct claim rows, even for duplicate keys.
macro_rules! source_claim_rows {
    () => {
        "(SELECT seq FROM commit_log
          WHERE entity_type='source_effect' AND kind='source.effect.claimed'
            AND entity_id='source-tool:'||e.seq
          UNION ALL
          SELECT seq FROM commit_log
          WHERE entity_type='source_effect' AND kind='source.effect.claimed'
            AND entity_id>='source-tool:'||e.seq||':' AND entity_id<'source-tool:'||e.seq||';')"
    };
}

/// A terminal Run does not release direct Tool or Graph node custody.
pub(crate) fn require_released_in(c: &Connection, agent: AgentKey<'_>) -> Result<()> {
    let pending: bool = db(c.query_row(
        concat!(
            "SELECT EXISTS(
               SELECT 1 FROM runs r JOIN run_events e ON e.run_id=r.id AND e.kind='tool_started'
               JOIN commit_log claim ON claim.seq IN ",
            source_claim_rows!(),
            " WHERE r.session_id=?1 AND r.branch_id=?2
                AND NOT EXISTS(SELECT 1 FROM commit_log release
                  WHERE release.entity_type=claim.entity_type AND release.entity_id=claim.entity_id
                    AND release.kind=?3)
             )"
        ),
        params![agent.session, agent.branch, RELEASED],
        |row| row.get(0),
    ))?;
    if pending {
        return Err(Error::Conflict(
            "Agent source effects require original release",
        ));
    }
    Ok(())
}

/// Original claim manifests on this exact history ancestry. The original
/// Run prompt is the causal boundary even before ToolFinished/Turn exists.
pub(crate) fn history_disclosure_manifests(c: &Connection, head: &str) -> Result<Vec<String>> {
    const MAX: usize = 16_384;
    let mut query = db(c.prepare_cached(concat!(
        "WITH RECURSIVE ancestry(id,parent_id) AS (
            SELECT id,parent_id FROM nodes WHERE id=?1
            UNION ALL
            SELECT n.id,n.parent_id FROM nodes n JOIN ancestry a ON a.parent_id=n.id
         )
         SELECT e.run_id,e.seq,c.entity_id,c.payload_json
         FROM ancestry a JOIN runs r ON r.prompt_node=a.id
         CROSS JOIN run_events e ON e.run_id=r.id AND e.kind='tool_started'
         JOIN commit_log c ON c.seq IN ",
        source_claim_rows!(),
        " ORDER BY e.seq,c.entity_id LIMIT ?2"
    )))?;
    let mut rows = db(query.query(params![head, MAX + 1]))?;
    let mut manifests = Vec::new();
    let mut count = 0;
    let mut seen = std::collections::BTreeSet::new();
    #[derive(Deserialize)]
    struct Payload {
        sync_scope: String,
        fact: Claim,
    }
    while let Some(row) = db(rows.next())? {
        count += 1;
        if count > MAX {
            return Err(Error::Limit("source history disclosure bound exceeded"));
        }
        let run: String = db(row.get(0))?;
        let seq: u64 = db(row.get(1))?;
        let effect: String = db(row.get(2))?;
        let payload: Payload = crate::decode(&db(row.get::<_, String>(3))?)?;
        if payload.sync_scope != "local"
            || payload.fact.intent.run_id != run
            || payload.fact.intent.started_seq != seq
            || payload.fact.intent.effect_id() != effect
            || !seen.insert(effect)
        {
            return Err(Error::Conflict(
                "source disclosure differs from original custody",
            ));
        }
        if let Some(manifest) = payload.fact.disclosure_manifest {
            manifests.push(manifest);
        }
    }
    Ok(manifests)
}

fn original_claim_in(c: &Connection, intent: &Intent) -> Result<Option<Claim>> {
    let Some(claim) = claim_in(c, &intent.effect_id())? else {
        return Ok(None);
    };
    if claim.intent != *intent
        || claim.store_generation != StoreScope::load(c)?.restore_generation()
    {
        return Err(Error::Conflict("source effect custody boundary changed"));
    }
    Ok(Some(claim))
}

fn require_claim(c: &Connection, intent: &Intent) -> Result<Claim> {
    original_claim_in(c, intent)?.ok_or(Error::Conflict("original tool has no source custody"))
}

/// The existing journal owns both forms of logical closure. An interrupted
/// Turn is not a fabricated ToolFinished or a known physical outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SandboxToolTerminalRef {
    ToolFinished(u64),
    InterruptedTurn(String),
    /// Original JobManager terminal transition, committed by its persist
    /// callback as part of the node source release, not a fake ToolFinished.
    GraphNode(aw_tools::filesystem::job::Transition),
}

// Transaction-local projection shared only by open intents in one Run.
struct InterruptedTurn {
    run_id: String,
    node_id: String,
    turn_id: u64,
    needs_reconciliation: bool,
    records: Vec<ToolRecord>,
}

fn interrupted_turn_in(c: &Connection, run_id: &str) -> Result<InterruptedTurn> {
    // A missing ToolFinished can only be closed by the original Run owner.
    // Require its settled, immutable Turn and exact Interrupted projection.
    // Never interpret a missing active branch pointer alone as closure.
    let (session, prompt, node_id): (String, String, String) = db(c
        .query_row(
            "SELECT r.session_id,r.prompt_node,r.final_node FROM runs r
         JOIN branches b ON b.session_id=r.session_id AND b.id=r.branch_id
         WHERE r.id=?1 AND r.status IN ('failed','cancelled','incomplete','interrupted')
           AND r.ended_at IS NOT NULL AND r.final_node IS NOT NULL
           AND r.attach_status IN ('attached','conflict') AND b.active_run IS NOT r.id",
            [run_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional())?
    .ok_or(Error::Conflict(
        "original tool has no settled journal boundary",
    ))?;
    let node = crate::node_in(c, &session, &node_id)?;
    if node.kind != "turn" || node.parent_id.as_deref() != Some(prompt.as_str()) {
        return Err(Error::Storage("original settled Run Turn identity changed"));
    }
    let turn: Turn = serde_json::from_value(node.payload)
        .map_err(|_| Error::Storage("invalid original settled Run Turn"))?;
    if turn.outcome == Outcome::Completed {
        return Err(Error::Conflict("original Turn was not interrupted"));
    }
    Ok(InterruptedTurn {
        run_id: run_id.to_owned(),
        node_id,
        turn_id: turn.id,
        needs_reconciliation: turn.needs_reconciliation,
        records: turn.tool_records,
    })
}

fn terminal_in<'a>(
    c: &Connection,
    observed: &'a Observation,
) -> Result<(SandboxToolTerminalRef, Cow<'a, ToolRecord>)> {
    terminal_in_with(c, observed, true, &mut None)
}

fn terminal_in_with<'a>(
    c: &Connection,
    observed: &'a Observation,
    require_reconciliation: bool,
    interrupted: &mut Option<InterruptedTurn>,
) -> Result<(SandboxToolTerminalRef, Cow<'a, ToolRecord>)> {
    if let Some((seq, record)) = &observed.terminal {
        return Ok((
            SandboxToolTerminalRef::ToolFinished(*seq),
            Cow::Borrowed(record),
        ));
    }
    let turn = match interrupted {
        Some(turn) => turn,
        None => interrupted.insert(interrupted_turn_in(c, &observed.intent.run_id)?),
    };
    if turn.run_id != observed.intent.run_id
        || turn.turn_id != observed.intent.turn_id
        || (require_reconciliation && !turn.needs_reconciliation)
    {
        return Err(Error::Conflict(
            "original Turn did not preserve interrupted effect",
        ));
    }
    let mut matches = turn
        .records
        .iter()
        .enumerate()
        .filter(|(_, record)| record.call.id == observed.intent.call_id);
    let (index, record) = matches.next().ok_or(Error::Conflict(
        "original Turn lacks interrupted tool intent",
    ))?;
    if !same_tool_intent(&observed.record, record)
        || record.status != ToolStatus::Interrupted
        || record.output.is_some()
        || matches.next().is_some()
    {
        return Err(Error::Conflict(
            "original Turn differs from interrupted tool intent",
        ));
    }
    Ok((
        SandboxToolTerminalRef::InterruptedTurn(turn.node_id.clone()),
        Cow::Owned(turn.records.swap_remove(index)),
    ))
}

/// Retain only the original closure identity, never a second tool result.
/// Existing numeric ToolFinished release receipts keep their exact encoding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Release {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    terminal_seq: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    interrupted_turn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    node_transition: Option<aw_tools::filesystem::job::Transition>,
    outcome: SandboxEffectOutcome,
}

impl Release {
    fn new(terminal: SandboxToolTerminalRef, outcome: SandboxEffectOutcome) -> Self {
        let (terminal_seq, interrupted_turn, node_transition) = match terminal {
            SandboxToolTerminalRef::ToolFinished(seq) => (Some(seq), None, None),
            SandboxToolTerminalRef::InterruptedTurn(node) => (None, Some(node), None),
            SandboxToolTerminalRef::GraphNode(transition) => (None, None, Some(transition)),
        };
        Self {
            terminal_seq,
            interrupted_turn,
            node_transition,
            outcome,
        }
    }
}

/// Positive physical settlement, separate from the logical ToolFinished.
/// No copy of ProcessTerminal, tool output or mutable operation state.
pub(super) fn record_quiescence_in(
    tx: &Transaction<'_>,
    intent: &Intent,
    actor: &PrincipalId,
    outcome: SandboxEffectOutcome,
) -> Result<()> {
    require_claim(tx, intent)?;
    if outcome == SandboxEffectOutcome::Unknown
        || fact_in::<SandboxEffectOutcome>(tx, &intent.effect_id(), QUIESCENT)?.is_some()
        || fact_in::<Release>(tx, &intent.effect_id(), RELEASED)?.is_some()
    {
        return Err(Error::Conflict(
            "source effect already settled or not proven quiescent",
        ));
    }
    append_fact(tx, &intent.effect_id(), QUIESCENT, actor, &outcome)
}

// An independent inspection can release directly, but cannot contradict
// an existing worker outcome or a successful original tool.
fn matches_direct_outcome(
    c: &Connection,
    effect_id: &str,
    outcome: SandboxEffectOutcome,
    record: &ToolRecord,
) -> Result<bool> {
    Ok(outcome != SandboxEffectOutcome::Unknown
        && !(outcome == SandboxEffectOutcome::NotStarted && record.status == ToolStatus::Succeeded)
        && fact_in::<SandboxEffectOutcome>(c, effect_id, QUIESCENT)?
            .is_none_or(|prior| prior == outcome))
}

pub(super) fn release_in(
    tx: &Transaction<'_>,
    intent: &Intent,
    actor: &PrincipalId,
    outcome: SandboxEffectOutcome,
    recovery: bool,
) -> Result<()> {
    if intent.node.is_some() {
        if recovery {
            return node::release_recovered_in(tx, intent, actor, outcome);
        }
        return Err(Error::Denied(
            "Graph source effect requires its original node closure",
        ));
    }
    require_claim(tx, intent)?;
    let observed = observe(tx, &intent.agent_ref, intent.turn_id, &intent.call_id)?;
    if observed.intent != *intent {
        return Err(Error::Conflict("original source effect intent changed"));
    }
    let (terminal, record) = terminal_in(tx, &observed)?;
    let effect_id = intent.effect_id();
    if !matches_direct_outcome(tx, &effect_id, outcome, &record)?
        || fact_in::<Release>(tx, &effect_id, RELEASED)?.is_some()
    {
        return Err(Error::Conflict(
            "invalid or already settled source custody release",
        ));
    }
    append_fact(
        tx,
        &effect_id,
        RELEASED,
        actor,
        &Release::new(terminal, outcome),
    )
}

/// Exact original native Graph coordinate. The outer ToolRecords remain
/// the constructor's immutable history, never fabricated peer receipts.
#[derive(Clone, Debug)]
pub struct SandboxGraphNodeRecovery {
    pub binding: aw_tools::filesystem::job_manager::NodeExecutionBinding,
    pub tool: aw_tools::filesystem::batch::NodeTool,
    pub arguments: serde_json::Value,
}

impl SandboxGraphNodeRecovery {
    pub fn effect(&self) -> ToolEffect {
        node::effect_route(self.tool).0
    }
}

/// Read-only recovery input. The original journal is authoritative for
/// intent/terminal; a terminal ToolRecord alone is not physical quiescence.
/// For Graph recovery, original/terminal are the actual outer constructor
/// records, and node identifies the original physical effect.
pub struct SandboxToolRecovery {
    pub effect_id: String,
    pub agent_ref: String,
    pub sandbox_ref: String,
    pub actor: PrincipalId,
    pub driver: DriverKey,
    pub started_seq: u64,
    pub terminal_ref: SandboxToolTerminalRef,
    pub original: ToolRecord,
    pub terminal: ToolRecord,
    pub source: ToolSourceEvidence,
    pub sources: Vec<EffectiveSourceBinding>,
    pub node: Option<SandboxGraphNodeRecovery>,
}

impl SandboxToolRecovery {
    pub fn effect(&self) -> ToolEffect {
        self.node.as_ref().map_or_else(
            || self.original.effect.clone(),
            SandboxGraphNodeRecovery::effect,
        )
    }

    pub fn tool_name(&self) -> &str {
        self.node
            .as_ref()
            .map_or(self.original.call.name.as_str(), |node| node.tool.name())
    }
}

/// Trusted recovery consumer's exact original effect scope. A
/// driver-specific consumer cannot accidentally replay another driver's
/// release or use its recorded quiescence as this driver's proof.
pub struct SandboxToolRecoverySelection<'a> {
    pub driver: &'a DriverKey,
    pub sandbox_ref: Option<&'a str>,
    pub effects: &'a [ToolEffect],
    pub source: &'a aw_agent_core::ToolSource,
    pub execution_site: Option<&'a str>,
}

enum EffectRecovery<'a, I> {
    Inspect(Option<SandboxToolRecoverySelection<'a>>, I),
    GraphNode,
    Process {
        driver: &'a DriverKey,
        sandbox: &'a str,
        process_id: &'a str,
    },
}

type Recorded<'a> = EffectRecovery<'a, fn(&SandboxToolRecovery) -> Result<SandboxEffectOutcome>>;

fn authorize_recovery_in<I>(
    tx: &Transaction<'_>,
    manager: &PrincipalId,
    agent_ref: &str,
    turn_id: u64,
    call_id: &str,
    coordinate: Option<usize>,
    mode: &EffectRecovery<'_, I>,
) -> Result<(Observation, Claim, Option<SandboxGraphNodeRecovery>)> {
    let (session, branch) = agent_owner::key_for_ref(tx, agent_ref)?;
    let key = AgentKey::new(&session, &branch);
    agent_owner::authorize_permission(tx, manager, key, AgentPermission::View)?;
    let observed = observe(tx, agent_ref, turn_id, call_id)?;
    let (claim, node) = match coordinate {
        Some(coordinate) => {
            let (claim, node) = node::recovery_claim_in(tx, &observed, coordinate)?;
            (claim, Some(node))
        }
        None => {
            if observed.record.effect == ToolEffect::Control {
                return Err(Error::Denied(
                    "Graph source recovery requires exact node coordinate",
                ));
            }
            (require_claim(tx, &observed.intent)?, None)
        }
    };
    if let EffectRecovery::Process {
        driver,
        sandbox,
        process_id,
    } = mode
    {
        let (closed, current) = run_recovery::authorize_closed_run_in(
            tx, manager, key, agent_ref, turn_id, process_id,
        )?;
        if closed.run != observed.intent.run_id || closed.original.actor != observed.intent.actor {
            return Err(Error::Denied("Process differs from original owner Run"));
        }
        crate::actor_admission::writer_guard(tx, manager, &closed.original.input, false)?;
        // The Graph decoder already requires the marked Process constructor
        // for a shell node. Direct calls need the same check as Run recovery.
        let process = match &node {
            Some(node) => node.effect() == ToolEffect::Process,
            None => matches!(
                run_recovery::IntentRoute::from_observed(&observed)?,
                run_recovery::IntentRoute::Process(_)
            ),
        };
        if !process
            || !observed.source.is_trusted_host()
            || observed.record.execution_site != "local"
            || &claim.driver != *driver
            || claim.sandbox_ref != *sandbox
        {
            return Err(Error::Denied(
                "recorded Process differs from original source route",
            ));
        }
        claim.verify_complete_in(tx, &current)?;
    } else {
        let project = super::super::parse_sandbox_ref(&claim.sandbox_ref)?.project;
        super::super::authorize_project(tx, manager, &project, true)?;
        require_current_sandbox_in(tx, key, &claim)?;
    }
    Ok((observed, claim, node))
}

/// Prove independence from a closed Run without recovering its effect.
/// Require the full current layout, not a best guess from a lease name.
pub(crate) fn independent_effect_mutation_in(
    c: &Connection,
    id: &str,
    holder: &str,
    driver: &DriverKey,
) -> Result<Option<crate::SourceMutationSet>> {
    let Some(claim) = claim_in(c, id)? else {
        return Ok(None);
    };
    let intent = &claim.intent;
    if claim.store_generation != StoreScope::load(c)?.restore_generation()
        || fact_in::<Release>(c, id, RELEASED)?.is_some()
    {
        return Ok(None);
    }
    let (session, branch) = agent_owner::key_for_ref(c, &intent.agent_ref)?;
    let key = AgentKey::new(&session, &branch);
    let closed = closed_direct_run_in(c, key, intent.turn_id)?;
    if closed.run != intent.run_id
        || closed.original.process_id != holder
        || closed.original.actor != intent.actor
    {
        return Ok(None);
    }
    require_current_sandbox_in(c, key, &claim)?;
    let observed = observe(c, &intent.agent_ref, intent.turn_id, &intent.call_id)?;
    if let Some(node) = &intent.node {
        if node::recovery_claim_in(c, &observed, node.coordinate)?.0 != claim {
            return Ok(None);
        }
    } else if observed.record.effect == ToolEffect::Control || observed.intent != *intent {
        return Ok(None);
    }
    terminal_in(c, &observed)?;
    let bindings = super::super::source_bindings::versioned_bindings_in(c, &claim.sandbox_ref)?;
    if bindings.len() != claim.sources.len() || bindings.iter().any(|b| &b.binding.driver == driver)
    {
        return Ok(None);
    }
    let sources = claim.effective_sources(bindings)?;
    crate::SourceMutationSet::from_effective(&sources).map(Some)
}

fn require_current_sandbox_in(tx: &Connection, key: AgentKey<'_>, claim: &Claim) -> Result<()> {
    let current: Option<String> = db(tx.query_row(
        "SELECT sandbox_id FROM agent_state_current WHERE session_id=?1 AND branch_id=?2",
        params![key.session, key.branch],
        |row| row.get(0),
    ))?;
    if current.as_deref() != Some(&claim.sandbox_ref) {
        return Err(Error::Conflict("source effect Sandbox identity changed"));
    }
    Ok(())
}

struct ClosedRun {
    run: String,
    root_key: String,
    possible: bool,
    original: DirectRun,
}

/// Shared logical boundary for source reconciliation and attribution.
/// Neither an absent active pointer nor a stopped Store owner proves exit.
fn closed_direct_run_in(c: &Connection, key: AgentKey<'_>, turn: u64) -> Result<ClosedRun> {
    let (session, branch) = (key.session, key.branch);
    let row: Option<(String, String, String, bool)> = db(c.query_row(
        "SELECT r.id,r.final_node,r.root_key,r.possible_effect FROM runs r
         JOIN local_process_incarnations p ON p.process_id=r.owner_process_id
         WHERE r.session_id=?1 AND r.branch_id=?2 AND r.turn_id=?3
           AND r.status IN ('completed','failed','cancelled','incomplete','interrupted')
           AND r.ended_at IS NOT NULL AND r.final_node IS NOT NULL AND r.attach_status='attached'
           AND p.state IN ('stopped','fenced')
           AND NOT EXISTS(SELECT 1 FROM branches b WHERE b.session_id=?1 AND b.active_run IS NOT NULL)
           AND NOT EXISTS(SELECT 1 FROM runs live WHERE live.session_id=?1 AND live.status='running')",
        params![session, branch, turn],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    ).optional())?;
    let (run, final_node, root_key, possible) = row.ok_or(Error::Denied(
        "source recovery requires original attached Run of a previous quiescent Store owner",
    ))?;
    let original = direct_run_in(c, session, branch, &run, turn)?;
    let node = crate::node_in(c, session, &final_node)?;
    if node.kind != "turn"
        || node.parent_id.as_deref() != Some(original.prompt_node.as_str())
        || node.actor != original.actor
        || node.payload["id"].as_u64() != Some(turn)
        || crate::key(&crate::session_in(c, session)?.binding)? != root_key
    {
        return Err(Error::Conflict("settled source Run identity changed"));
    }
    Ok(ClosedRun {
        run,
        root_key,
        possible,
        original,
    })
}

struct DirectRun {
    active: bool,
    actor: PrincipalId,
    input: crate::ActorInputAdmission,
    process_id: String,
    prompt_node: String,
}

/// Corroborate the original direct owner Run from immutable Input and
/// owner-incarnation provenance. This is neither fresh execution
/// authority nor evidence of physical quiescence.
fn direct_run_in(
    c: &Connection,
    session: &str,
    branch: &str,
    run: &str,
    turn: u64,
) -> Result<DirectRun> {
    let scope = StoreScope::load(c)?;
    let row: Option<(String, u64, u64, String, String, String, bool)> = db(c
        .query_row(
            "SELECT r.produced_from_head,r.produced_from_revision,
                r.produced_from_writer_epoch,r.prompt_node,r.identity_json,r.owner_process_id,
                r.status='running' AND b.active_run IS r.id
         FROM runs r
         JOIN branches b ON b.session_id=r.session_id AND b.id=r.branch_id
         JOIN local_process_incarnations p ON p.process_id=r.owner_process_id
         JOIN llm_operations o ON o.id=r.operation_id
         WHERE r.id=?1 AND r.session_id=?2 AND r.branch_id=?3 AND r.turn_id=?4
           AND r.attempt_no=1
           AND r.owner_store_generation=?5 AND p.store_generation=?5
           AND p.store_id=?6 AND p.process_kind='owner_lock'
           AND o.routing_operation_id IS NULL
           AND NOT EXISTS(SELECT 1 FROM web_requests w WHERE w.native_run_id=r.id)",
            params![
                run,
                session,
                branch,
                turn,
                scope.restore_generation(),
                scope.id().as_str()
            ],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            },
        )
        .optional())?;
    let (head, rev, epoch, prompt_node, identity, process_id, active) = row.ok_or(
        Error::Denied("Run lacks exact direct original owner admission"),
    )?;
    let identity: InvocationIdentity = crate::decode(&identity)?;
    let prompt = crate::node_in(c, session, &prompt_node)?;
    if prompt.kind != "prompt"
        || prompt.parent_id.as_deref() != Some(head.as_str())
        || prompt.actor != identity.actor
        || prompt.payload["turn_id"].as_u64() != Some(turn)
        || !crate::principal_is_session_owner(c, session, &identity.actor)?
    {
        return Err(Error::Denied("Run differs from its original owner Input"));
    }
    let input = crate::actor_admission::source_dispatch_in(
        c,
        session,
        branch,
        &head,
        rev,
        turn,
        epoch,
        prompt.payload["prompt"]
            .as_str()
            .ok_or(Error::Storage("source Run prompt unavailable"))?,
        false,
    )?;
    if input.sender != input.target {
        return Err(Error::Denied("Run is not a direct owner Input"));
    }
    // A crash before the first segment is valid; any recorded segment
    // must still be the original owner Input, never participant/control.
    let mut query = db(c.prepare_cached(
        "SELECT payload FROM run_events WHERE run_id=?1
           AND kind='authority_segment_started' ORDER BY seq LIMIT 2",
    ))?;
    let mut rows = db(query.query([run]))?;
    if let Some(row) = db(rows.next())? {
        let JournalEntry::AuthoritySegmentStarted { segment } =
            crate::decode(&db(row.get::<_, String>(0))?)?
        else {
            return Err(Error::Storage("invalid original AuthoritySegment"));
        };
        segment.validate()?;
        if segment.ordinal != 1
            || segment.evidence.is_some()
            || segment.boundary != aw_agent_core::AuthorityBoundaryKind::Input
            || segment.boundary_id != format!("input:{}:{}", input.message_id, input.message_id)
            || db(rows.next())?.is_some()
        {
            return Err(Error::Denied("Run has another authority segment"));
        }
    }
    Ok(DirectRun {
        active,
        actor: identity.actor,
        input,
        process_id,
        prompt_node,
    })
}

/// Exclusive restart without a claim: exact pre-tool Run or an original
/// fixed source route whose durable intent proves the claim-before-effect gate.
fn require_unclaimed_run_in(
    c: &Connection,
    session: &str,
    branch: &str,
    run: &str,
    turn: u64,
) -> Result<()> {
    let (possible, hazard): (bool, bool) = db(c.query_row(
        "SELECT r.possible_effect,
           EXISTS(SELECT 1 FROM hazards h WHERE h.run_id=r.id AND h.state<>'settled')
         FROM runs r WHERE r.id=?1",
        [run],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ))?;
    let original = direct_run_in(c, session, branch, run, turn)?;
    let reference = agent_owner::canonical_ref(c, AgentKey::new(session, branch))?;
    let summary = run_recovery::inspect_source_intents(
        c,
        run,
        &reference,
        &original,
        run_recovery::RecoveryScope::DirectSources,
        |observed, route| run_recovery::require_unclaimed_no_start(c, observed, route),
    )?;
    if summary.possible_effect != possible || (!summary.possible_effect && hazard) {
        return Err(Error::Conflict(
            "original unclaimed Run hazard differs from its intents",
        ));
    }
    if summary.count != 0 {
        let (_, _, sandbox, _, _) = super::super::agent_project_and_layout(c, session, branch)?;
        let sandbox = super::super::snapshot_with_sources(
            c,
            &sandbox.ok_or(Error::Denied("original source Run has no Sandbox"))?,
        )?;
        summary.require_layout(&sandbox)?;
    }
    Ok(())
}

pub(super) mod node;
mod run_recovery;
pub use run_recovery::{NativeTurnReconciliation, SourceTurnReconciliation};

/// Exclusive owner restart may expose source-bearing metadata for
/// original journal recovery. Each unresolved Run must have its own
/// original source custody, or prove the exact direct pre-tool/claim-gated Input.
/// This is not new admission or physical proof, and does not require
/// an installed SourceDriver.
pub(crate) fn require_owner_recovery_in(
    c: &Connection,
    session: &str,
    branch: &str,
    active_run: Option<&str>,
) -> Result<()> {
    if let Some(run) = active_run {
        let exact: bool = db(c.query_row(
            "SELECT EXISTS(SELECT 1 FROM runs WHERE id=?1 AND session_id=?2 AND branch_id=?3)",
            params![run, session, branch],
            |row| row.get(0),
        ))?;
        if !exact {
            return Err(Error::Conflict(
                "source-bearing Agent active Run identity changed",
            ));
        }
    }
    let mut runs = db(c.prepare_cached(
        "SELECT r.id,r.branch_id,r.turn_id FROM runs r
         JOIN branches b ON b.session_id=r.session_id AND b.id=r.branch_id
         WHERE r.session_id=?1 AND (r.status='running' OR b.active_run IS r.id
           OR EXISTS(SELECT 1 FROM hazards h WHERE h.run_id=r.id AND h.state<>'settled'))",
    ))?;
    let mut rows = db(runs.query([session]))?;
    while let Some(row) = db(rows.next())? {
        let run: String = db(row.get(0))?;
        let branch: String = db(row.get(1))?;
        let turn: u64 = db(row.get(2))?;
        let key = AgentKey::new(session, &branch);
        let bound: bool = db(c.query_row(
            "SELECT EXISTS(SELECT 1 FROM agent_state_current a
             WHERE a.session_id=?1 AND a.branch_id=?2 AND a.admission IN ('held','open')
               AND EXISTS(SELECT 1 FROM sandbox_source_bindings_current s WHERE s.sandbox_id=a.sandbox_id))",
            params![session, branch], |row| row.get(0),
        ))?;
        if !bound {
            return Err(Error::Denied(
                "unresolved Run has no exact source-bearing Agent",
            ));
        }
        let reference = agent_owner::canonical_ref(c, key)?;
        let mut starts = db(c.prepare_cached(concat!(
            "SELECT e.seq,json_extract(e.payload,'$.record.call.id') FROM run_events e
             WHERE e.run_id=?1 AND e.kind='tool_started' AND EXISTS ",
            source_claim_rows!(),
            " ORDER BY e.seq LIMIT 513"
        )))?;
        let mut starts = db(starts.query([&run]))?;
        let mut count = 0;
        while let Some(start) = db(starts.next())? {
            count += 1;
            if count > 512 {
                return Err(Error::Limit("original source effect journal exceeds bound"));
            }
            let seq: u64 = db(start.get(0))?;
            let call: String = db(start.get(1))?;
            let observed = observe(c, &reference, turn, &call)?;
            if observed.intent.run_id != run || observed.intent.started_seq != seq {
                return Err(Error::Conflict("source effect startup intent changed"));
            }
            if observed.record.effect == ToolEffect::Control {
                node::require_startup_claims(c, &observed, key)?;
            } else {
                let claim = require_claim(c, &observed.intent)?;
                require_current_sandbox_in(c, key, &claim)?;
            }
        }
        if count == 0 {
            require_unclaimed_run_in(c, session, &branch, &run, turn)?;
        }
    }
    Ok(())
}

fn recovery_sources_in(
    store: &SessionStore,
    tx: &Transaction<'_>,
    claim: &Claim,
) -> Result<Vec<EffectiveSourceBinding>> {
    // Recovery does not create a new effect; a subsequently lowered
    // host bound must not prevent inspecting the original admitted set.
    SourceSetLimit::default().admit(claim.sources.len())?;
    if claim.sources.is_empty()
        || claim
            .sources
            .windows(2)
            .any(|p| p[0].name.as_str() >= p[1].name.as_str())
    {
        return Err(Error::Storage("invalid original source effect selection"));
    }
    let names = claim
        .sources
        .iter()
        .map(|source| source.name.clone())
        .collect::<Vec<_>>();
    let bindings = super::super::source_bindings::select_in(
        tx,
        &claim.sandbox_ref,
        Some(&names),
        SourceSetLimit::default(),
        &store.inner.source_drivers.reader()?,
    )?;
    claim.effective_sources(bindings)
}

impl Claim {
    fn verify_complete_in(&self, c: &Connection, sandbox: &crate::SandboxSnapshot) -> Result<()> {
        if self.sandbox_ref != sandbox.canonical_ref || self.sources.len() != sandbox.sources.len()
        {
            return Err(Error::Conflict("source set differs from original Sandbox"));
        }
        self.verify_bindings(&super::super::source_bindings::versioned_bindings_in(
            c,
            &sandbox.canonical_ref,
        )?)
    }

    fn verify_bindings(&self, bindings: &[VersionedSourceBinding]) -> Result<()> {
        let pairs = bindings.iter().zip(&self.sources);
        if bindings.len() != self.sources.len()
            || bindings.is_empty()
            || pairs.clone().any(|(b, mode)| {
                b.binding.name != mode.name || !b.binding.access.permits(mode.access)
            })
            || bindings_digest(pairs.map(|(b, mode)| (b, mode.access)))? != self.bindings_digest
        {
            return Err(Error::Conflict(
                "original source effect binding set changed",
            ));
        }
        self.driver.validate()
    }

    fn effective_sources(
        &self,
        bindings: Vec<VersionedSourceBinding>,
    ) -> Result<Vec<EffectiveSourceBinding>> {
        self.verify_bindings(&bindings)?;
        Ok(bindings
            .into_iter()
            .zip(&self.sources)
            .map(|(binding, mode)| EffectiveSourceBinding {
                binding,
                access: mode.access,
            })
            .collect())
    }
}

fn released_in(
    c: &Connection,
    intent: &Intent,
    terminal: &SandboxToolTerminalRef,
    record: &ToolRecord,
) -> Result<Option<SandboxEffectOutcome>> {
    let effect_id = intent.effect_id();
    let Some(release) = fact_in::<Release>(c, &effect_id, RELEASED)? else {
        return Ok(None);
    };
    if release != Release::new(terminal.clone(), release.outcome)
        || !matches_direct_outcome(c, &effect_id, release.outcome, record)?
    {
        return Err(Error::Storage(
            "source custody release differs from original terminal or outcome",
        ));
    }
    Ok(Some(release.outcome))
}

fn reclaim_in(
    store: &SessionStore,
    tx: &Transaction<'_>,
    actor: &PrincipalId,
    intent: Intent,
    claim: &Claim,
    sources: &[EffectiveSourceBinding],
) -> Result<super::SandboxEffectLease> {
    let effect_id = intent.effect_id();
    let set = crate::SourceMutationSet::from_effective(sources)?;
    let barrier = store.recover_source_mutation_barrier_in(tx, &set, &effect_id)?;
    Ok(super::SandboxEffectLease {
        barrier,
        actor: actor.clone(),
        sandbox: claim.sandbox_ref.clone(),
        effect_id,
        intent: Some(intent),
        write_capable: sources
            .iter()
            .any(|source| source.access == SourceAccess::ReadWrite),
    })
}

impl SessionStore {
    /// Original ToolResult callback, after the original journal commit.
    /// Trusted host only: no source disclosure or new grant. If a tool did
    /// not use source custody or never recorded positive physical settlement,
    /// do not infer it from its output. Current revocation does not erase
    /// an already attempted effect. Recovery reuses the exact saved proof.
    pub fn sandbox_settle_recorded_tool_source_effect(
        &self,
        actor: &PrincipalId,
        agent_ref: &str,
        turn_id: u64,
        call_id: &str,
    ) -> Result<Option<SandboxEffectOutcome>> {
        if self.inner.mode != crate::StoreMode::OwnerLock {
            return Err(Error::Denied(
                "source effect settlement requires the exclusive Store owner",
            ));
        }
        let mut connection = self.connection()?;
        let tx =
            db(connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate))?;
        let observed = observe(&tx, agent_ref, turn_id, call_id)?;
        if &observed.intent.actor != actor {
            return Err(Error::Denied("original source effect actor differs"));
        }
        if observed.record.effect == ToolEffect::Control {
            return Err(Error::Denied(
                "Graph source effects settle at their exact nodes",
            ));
        }
        let Some(claim) = original_claim_in(&tx, &observed.intent)? else {
            return Ok(None);
        };
        let (terminal_ref, record) = terminal_in(&tx, &observed)?;
        if let Some(outcome) = released_in(&tx, &observed.intent, &terminal_ref, &record)? {
            return Ok(Some(outcome));
        }
        let Some(outcome) =
            fact_in::<SandboxEffectOutcome>(&tx, &observed.intent.effect_id(), QUIESCENT)?
        else {
            return Ok(None);
        };
        if outcome == SandboxEffectOutcome::Unknown {
            return Err(Error::Storage("invalid source quiescence fact"));
        }
        let (session, branch) = agent_owner::key_for_ref(&tx, agent_ref)?;
        require_current_sandbox_in(&tx, AgentKey::new(&session, &branch), &claim)?;
        let sources = recovery_sources_in(self, &tx, &claim)?;
        let lease = reclaim_in(self, &tx, actor, observed.intent, &claim, &sources)?;
        let changed = lease.settle_in(&tx, outcome, false)?;
        self.commit_sandbox(tx, changed)?;
        Ok(Some(outcome))
    }

    /// Recover only original journal-linked source custody. The trusted
    /// inspector independently authorizes source disclosure and proves
    /// factual quiescence/no-start for the original effect. Never launch,
    /// replan or mint a terminal receipt here. If ToolFinished is absent,
    /// only the original settled Run's exact Interrupted Turn may close
    /// the logical side; physical proof is still required. The proof must
    /// establish permanent quiescence of the original effect, not a
    /// transient empty process scan. Broader Run hazards are not changed.
    pub fn sandbox_recover_tool_source_effect(
        &self,
        manager: &PrincipalId,
        agent_ref: &str,
        turn_id: u64,
        call_id: &str,
        inspect: impl FnOnce(&SandboxToolRecovery) -> Result<SandboxEffectOutcome>,
    ) -> Result<SandboxEffectOutcome> {
        self.recover_tool_source_effect_in(
            manager,
            agent_ref,
            turn_id,
            call_id,
            None,
            EffectRecovery::Inspect(None, inspect),
        )
    }

    pub fn sandbox_recover_tool_source_effect_exact(
        &self,
        manager: &PrincipalId,
        agent_ref: &str,
        turn_id: u64,
        call_id: &str,
        selection: SandboxToolRecoverySelection<'_>,
        inspect: impl FnOnce(&SandboxToolRecovery) -> Result<SandboxEffectOutcome>,
    ) -> Result<SandboxEffectOutcome> {
        self.recover_tool_source_effect_in(
            manager,
            agent_ref,
            turn_id,
            call_id,
            None,
            EffectRecovery::Inspect(Some(selection), inspect),
        )
    }

    /// Recover one exact claimed native Graph node. No outer constructor
    /// replay, missing-node terminal synthesis or broader Run disposition.
    /// A fresh inspection can prove settlement, not that a claimed node
    /// never started. Previously recorded no-start remains replayable.
    pub fn sandbox_recover_graph_node_exact(
        &self,
        manager: &PrincipalId,
        agent_ref: &str,
        turn_id: u64,
        call_id: &str,
        coordinate: usize,
        selection: SandboxToolRecoverySelection<'_>,
        inspect: impl FnOnce(&SandboxToolRecovery) -> Result<SandboxEffectOutcome>,
    ) -> Result<SandboxEffectOutcome> {
        self.recover_tool_source_effect_in(
            manager,
            agent_ref,
            turn_id,
            call_id,
            Some(coordinate),
            EffectRecovery::Inspect(Some(selection), inspect),
        )
    }

    /// Replay release or consume an existing positive Graph node proof;
    /// missing proof is a refusal, not an invitation to probe or relaunch.
    pub fn sandbox_recover_recorded_graph_node(
        &self,
        manager: &PrincipalId,
        agent_ref: &str,
        turn_id: u64,
        call_id: &str,
        coordinate: usize,
    ) -> Result<SandboxEffectOutcome> {
        self.recover_tool_source_effect_in(
            manager,
            agent_ref,
            turn_id,
            call_id,
            Some(coordinate),
            Recorded::GraphNode,
        )
    }

    /// Release one fixed foreground Process from a prior exclusive owner
    /// using only its recorded proof, or read its exact release. For a Graph,
    /// name the constructor call and one-based node. No inspection, launch,
    /// or Run disposition. The durable driver key is a selector, not a grant.
    pub fn sandbox_recover_recorded_process(
        &self,
        manager: &PrincipalId,
        agent_ref: &str,
        turn_id: u64,
        call_id: &str,
        coordinate: Option<usize>,
        sandbox: &str,
        driver: &DriverKey,
    ) -> Result<SandboxEffectOutcome> {
        let process = self
            .process_identity()?
            .ok_or(Error::Denied("missing current Store owner"))?;
        self.recover_tool_source_effect_in(
            manager,
            agent_ref,
            turn_id,
            call_id,
            coordinate,
            Recorded::Process {
                driver,
                sandbox,
                process_id: &process.process_id,
            },
        )
    }

    fn recover_tool_source_effect_in(
        &self,
        manager: &PrincipalId,
        agent_ref: &str,
        turn_id: u64,
        call_id: &str,
        coordinate: Option<usize>,
        mode: EffectRecovery<'_, impl FnOnce(&SandboxToolRecovery) -> Result<SandboxEffectOutcome>>,
    ) -> Result<SandboxEffectOutcome> {
        if self.inner.mode != crate::StoreMode::OwnerLock {
            return Err(Error::Denied(
                "source effect recovery requires the exclusive Store owner",
            ));
        }
        let (lease, recovery, inspect) = {
            let mut connection = self.connection()?;
            let tx =
                db(connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate))?;
            let (observed, claim, node) = authorize_recovery_in(
                &tx, manager, agent_ref, turn_id, call_id, coordinate, &mode,
            )?;
            if let EffectRecovery::Inspect(Some(selection), _) = &mode {
                let effect = node.as_ref().map_or_else(
                    || observed.record.effect.clone(),
                    SandboxGraphNodeRecovery::effect,
                );
                if &claim.driver != selection.driver
                    || selection
                        .sandbox_ref
                        .is_some_and(|reference| reference != claim.sandbox_ref)
                    || !selection.effects.contains(&effect)
                    || !observed.source.matches_source(selection.source)
                    || selection
                        .execution_site
                        .is_some_and(|site| site != observed.record.execution_site)
                {
                    return Err(Error::Denied(
                        "source effect recovery differs from original driver, Sandbox or tool route",
                    ));
                }
            }
            if node.is_some() {
                if let Some(outcome) = node::released(&tx, &observed, &claim)? {
                    return Ok(outcome);
                }
                if observed.active {
                    return Err(Error::Denied(
                        "Graph source recovery requires closed original Run",
                    ));
                }
                if !matches!(mode, EffectRecovery::Process { .. }) {
                    let sandbox =
                        crate::sandbox_owner::snapshot_with_sources(&tx, &claim.sandbox_ref)?;
                    claim.verify_complete_in(&tx, &sandbox)?;
                }
            }
            let (terminal_ref, terminal) = terminal_in(&tx, &observed)?;
            if node.is_none() {
                if let Some(outcome) = released_in(&tx, &observed.intent, &terminal_ref, &terminal)?
                {
                    return Ok(outcome);
                }
            }
            let recorded =
                fact_in::<SandboxEffectOutcome>(&tx, &claim.intent.effect_id(), QUIESCENT)?;
            let reclaim = || -> Result<_> {
                let sources = recovery_sources_in(self, &tx, &claim)?;
                let lease = reclaim_in(self, &tx, manager, claim.intent.clone(), &claim, &sources)?;
                Ok((lease, sources))
            };
            if let Some(outcome) = recorded {
                if outcome == SandboxEffectOutcome::Unknown {
                    return Err(Error::Storage("invalid source quiescence fact"));
                }
                let (lease, _) = reclaim()?;
                let changed = lease.settle_in(&tx, outcome, true)?;
                self.commit_sandbox(tx, changed)?;
                return Ok(outcome);
            }
            let EffectRecovery::Inspect(_, inspect) = mode else {
                return Err(Error::Conflict(
                    "original source effect requires independent physical recovery",
                ));
            };
            let (lease, sources) = reclaim()?;
            let intent = claim.intent;
            let terminal = terminal.into_owned();
            let recovery = SandboxToolRecovery {
                effect_id: intent.effect_id(),
                agent_ref: intent.agent_ref,
                sandbox_ref: claim.sandbox_ref,
                actor: intent.actor,
                driver: claim.driver,
                started_seq: intent.started_seq,
                terminal_ref,
                original: observed.record,
                terminal,
                source: observed.source,
                sources,
                node,
            };
            db(tx.commit())?;
            (lease, recovery, inspect)
        };
        match inspect(&recovery) {
            Ok(outcome) => {
                lease.settle_recovered(outcome)?;
                Ok(outcome)
            }
            Err(error) => {
                lease.settle(SandboxEffectOutcome::Unknown)?;
                Err(error)
            }
        }
    }
}
