use super::*;
use crate::harness_binding::HarnessConstraint;
use aw_agent_core::{
    HarnessExecutionScope, InvocationContext, InvocationIdentity, InvocationPurpose, JournalFuture,
    RoutingInput, RoutingJournal, RoutingResult,
};
use aw_routing::{
    strategy_json_with_digest, target as strategy_target, validate_strategy, RoutingMode,
    RoutingStrategyDefinition,
};
use rusqlite::{OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use std::time::Duration;

const MAX_ROUTING_STRATEGIES: i64 = 1024;
const MAX_ROUTING_REVISIONS: i64 = 4096;
const MAX_ROUTING_OPERATIONS: i64 = 100_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutingStrategyRevisionInfo {
    pub strategy_id: String,
    pub revision_id: String,
    pub revision_no: u64,
    pub name: String,
    pub owner_user_id: String,
    pub definition_sha256: String,
    pub definition: RoutingStrategyDefinition,
    pub created_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoutingBindingScope {
    User,
    Session,
}
impl RoutingBindingScope {
    fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Session => "session",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutingBindingInfo {
    pub id: String,
    pub strategy_id: String,
    pub revision_id: String,
    pub scope: RoutingBindingScope,
    pub scope_user_id: Option<String>,
    pub scope_session_id: Option<String>,
    pub role: String,
    pub revision: u64,
    pub status: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoutingSelectionSource {
    Fixed,
    Affinity,
    Classifier,
}
impl RoutingSelectionSource {
    fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Affinity => "affinity",
            Self::Classifier => "classifier",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutingOperationInfo {
    pub id: String,
    pub strategy_id: String,
    pub revision_id: String,
    pub actor_user_id: String,
    pub session_id: String,
    pub branch_id: String,
    pub branch_head: String,
    pub branch_revision: u64,
    pub role: String,
    pub lineage: String,
    pub mode: RoutingMode,
    pub selection_source: RoutingSelectionSource,
    pub input_sha256: String,
    pub candidate_ids_sha256: String,
    pub state: String,
    pub selected_target_id: Option<String>,
    pub working_identity: Option<InvocationIdentity>,
    pub consumed_at: Option<i64>,
    pub error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutingAttemptInfo {
    pub id: String,
    pub operation_id: String,
    pub attempt_no: u32,
    pub classifier_identity: InvocationIdentity,
    pub state: String,
    pub metadata: Option<aw_agent_core::CompletionMeta>,
    pub selected_target_id: Option<String>,
    pub error: Option<String>,
    pub owner_process_id: String,
    pub owner_store_generation: u64,
    pub started_at: i64,
    pub settled_at: Option<i64>,
}

/// Actual classifier admission, distinct from its source harness provenance.
/// `harness: None` records explicit fixed-host Hook execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoutingHarnessAdmission {
    pub attempt_id: String,
    pub harness: Option<HarnessBinding>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutingAffinityInfo {
    pub actor_user_id: String,
    pub session_id: String,
    pub branch_id: String,
    pub role: String,
    pub lineage: String,
    pub strategy_revision_id: String,
    pub target_id: String,
    pub established_operation_id: String,
    pub revision: u64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutingResolution {
    pub strategy: RoutingStrategyRevisionInfo,
    pub binding: Option<RoutingBindingInfo>,
}

fn routing_error<T>(value: aw_routing::Result<T>) -> Result<T> {
    value.map_err(|error| match error {
        aw_routing::RoutingError::EvidenceLimit => {
            Error::Limit("routing evidence exceeds configured bound")
        }
        aw_routing::RoutingError::UnknownCandidate => {
            Error::Denied("routing target is not a configured candidate")
        }
        aw_routing::RoutingError::Strategy(_) | aw_routing::RoutingError::InvalidProposal => {
            Error::Config(error.to_string())
        }
    })
}

fn mode_str(mode: RoutingMode) -> &'static str {
    match mode {
        RoutingMode::Fixed => "fixed",
        RoutingMode::RouteOnce => "route_once",
        RoutingMode::RouteEachPrompt => "route_each_prompt",
    }
}
fn mode_from(raw: &str) -> Result<RoutingMode> {
    match raw {
        "fixed" => Ok(RoutingMode::Fixed),
        "route_once" => Ok(RoutingMode::RouteOnce),
        "route_each_prompt" => Ok(RoutingMode::RouteEachPrompt),
        _ => Err(Error::Storage("invalid routing mode")),
    }
}
fn source_from(raw: &str) -> Result<RoutingSelectionSource> {
    match raw {
        "fixed" => Ok(RoutingSelectionSource::Fixed),
        "affinity" => Ok(RoutingSelectionSource::Affinity),
        "classifier" => Ok(RoutingSelectionSource::Classifier),
        _ => Err(Error::Storage("invalid routing selection source")),
    }
}
fn scope_from(raw: &str) -> Result<RoutingBindingScope> {
    match raw {
        "user" => Ok(RoutingBindingScope::User),
        "session" => Ok(RoutingBindingScope::Session),
        _ => Err(Error::Storage("invalid routing binding scope")),
    }
}
fn bounded_label(value: &str, max: usize, what: &'static str) -> Result<()> {
    if value.is_empty()
        || value.len() > max
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-@".contains(&b))
    {
        return Err(Error::Config(what.into()));
    }
    Ok(())
}
fn digest(value: &str) -> Result<()> {
    if value.len() != 64 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Config(
            "routing digest must be canonical SHA-256 hex".into(),
        ));
    }
    Ok(())
}

fn decode_strategy(row: &rusqlite::Row<'_>) -> Result<RoutingStrategyRevisionInfo> {
    // The list's left join must not silently omit a strategy with no revision.
    let revision_id = db(row.get::<_, Option<String>>(1))?.ok_or(Error::Denied(
        "routing strategy unavailable or not permitted",
    ))?;
    let body = db(row.get_ref(6))?
        .as_str()
        .map_err(|_| Error::Storage("invalid routing strategy definition"))?;
    let definition = decode(body)?;
    routing_error(validate_strategy(&definition))?;
    Ok(RoutingStrategyRevisionInfo {
        strategy_id: db(row.get(0))?,
        revision_id,
        revision_no: db(row.get(2))?,
        name: db(row.get(3))?,
        owner_user_id: db(row.get(4))?,
        definition_sha256: db(row.get(5))?,
        definition,
        created_at: db(row.get(7))?,
    })
}

fn strategy_row(
    c: &Connection,
    strategy_id: &str,
    revision: Option<&str>,
) -> Result<RoutingStrategyRevisionInfo> {
    let mut query = db(c.prepare_cached(
        "SELECT s.id,r.revision_id,r.revision_no,s.name,s.owner_user_id,
                r.definition_sha256,r.definition_json,r.created_at
         FROM routing_strategies s JOIN routing_strategy_revisions r ON r.strategy_id=s.id
         WHERE s.id=?1 AND s.status='active'
           AND (?2 IS NULL OR r.revision_id=?2 OR CAST(r.revision_no AS TEXT)=?2)
         ORDER BY r.revision_no DESC LIMIT 1",
    ))?;
    let mut rows = db(query.query(params![strategy_id, revision]))?;
    let row = db(rows.next())?.ok_or(Error::Denied(
        "routing strategy unavailable or not permitted",
    ))?;
    decode_strategy(row)
}

pub(crate) fn routing_target_destination_fingerprint(
    c: &Connection,
    revision_id: &str,
    target_id: &str,
) -> Result<String> {
    let strategy = strategy_revision_row(c, revision_id)?;
    let target = routing_error(strategy_target(&strategy.definition, target_id))?;
    Ok(target.destination_fingerprint.clone())
}

pub(crate) fn strategy_revision_row(
    c: &Connection,
    revision_id: &str,
) -> Result<RoutingStrategyRevisionInfo> {
    let mut query = db(c.prepare_cached(
        "SELECT s.id,r.revision_id,r.revision_no,s.name,s.owner_user_id,
                r.definition_sha256,r.definition_json,r.created_at
         FROM routing_strategies s JOIN routing_strategy_revisions r ON r.strategy_id=s.id
         WHERE r.revision_id=?1 AND s.status='active'",
    ))?;
    let mut rows = db(query.query([revision_id]))?;
    let row = db(rows.next())?.ok_or(Error::Denied("routing strategy revision unavailable"))?;
    decode_strategy(row)
}

fn strategy_row_owned(
    c: &Connection,
    owner_user_id: &str,
    selector: &str,
    revision: Option<&str>,
) -> Result<RoutingStrategyRevisionInfo> {
    let id: Option<String> = db(c
        .query_row(
            "SELECT id FROM routing_strategies WHERE owner_user_id=?1 AND (id=?2 OR name=?2) AND status='active'",
            params![owner_user_id, selector],
            |r| r.get(0),
        )
        .optional())?;
    strategy_row(
        c,
        &id.ok_or(Error::Denied(
            "routing strategy unavailable or not permitted",
        ))?,
        revision,
    )
}

fn decode_binding(row: &rusqlite::Row<'_>) -> Result<RoutingBindingInfo> {
    let scope = db(row.get_ref(3))?
        .as_str()
        .map_err(|_| Error::Storage("invalid routing binding scope"))?;
    Ok(RoutingBindingInfo {
        id: db(row.get(0))?,
        strategy_id: db(row.get(1))?,
        revision_id: db(row.get(2))?,
        scope: scope_from(scope)?,
        scope_user_id: db(row.get(4))?,
        scope_session_id: db(row.get(5))?,
        role: db(row.get(6))?,
        revision: db(row.get(7))?,
        status: db(row.get(8))?,
    })
}

fn write_binding(
    tx: &Transaction<'_>,
    sql: &str,
    params: impl rusqlite::Params,
    conflict: &'static str,
) -> Result<RoutingBindingInfo> {
    let mut query = db(tx.prepare_cached(sql))?;
    let mut rows = db(query.query(params))?;
    let row = db(rows.next())?.ok_or(Error::Conflict(conflict))?;
    decode_binding(row)
}

pub(crate) fn operation_row(c: &Connection, id: &str) -> Result<RoutingOperationInfo> {
    let mut query = db(c.prepare_cached(
        "SELECT strategy_id,revision_id,actor_user_id,session_id,branch_id,branch_head,
                branch_revision,role,lineage,mode,selection_source,input_sha256,
                candidate_ids_sha256,selected_target_id,working_identity_json,consumed_at,
                error,created_at,updated_at,state FROM routing_operations WHERE id=?1",
    ))?;
    let mut rows = db(query.query([id]))?;
    let row = db(rows.next())?.ok_or(Error::Denied("routing operation unavailable"))?;
    Ok(RoutingOperationInfo {
        id: id.into(),
        strategy_id: db(row.get(0))?,
        revision_id: db(row.get(1))?,
        actor_user_id: db(row.get(2))?,
        session_id: db(row.get(3))?,
        branch_id: db(row.get(4))?,
        branch_head: db(row.get(5))?,
        branch_revision: db(row.get(6))?,
        role: db(row.get(7))?,
        lineage: db(row.get(8))?,
        mode: mode_from(&db(row.get::<_, String>(9))?)?,
        selection_source: source_from(&db(row.get::<_, String>(10))?)?,
        input_sha256: db(row.get(11))?,
        candidate_ids_sha256: db(row.get(12))?,
        selected_target_id: db(row.get(13))?,
        working_identity: db(row.get::<_, Option<String>>(14))?
            .as_deref()
            .map(decode)
            .transpose()?,
        consumed_at: db(row.get(15))?,
        error: db(row.get(16))?,
        created_at: db(row.get(17))?,
        updated_at: db(row.get(18))?,
        state: db(row.get(19))?,
    })
}

pub(crate) fn attempt_row(
    c: &Connection,
    operation_id: &str,
) -> Result<Option<RoutingAttemptInfo>> {
    let row: Option<(String,i64,String,String,Option<String>,Option<String>,Option<String>,String,i64,i64,Option<i64>)> = db(c
        .query_row(
            "SELECT id,attempt_no,classifier_identity_json,state,metadata_json,selected_target_id,error,owner_process_id,owner_store_generation,started_at,settled_at
             FROM routing_attempts WHERE operation_id=?1",
            [operation_id],
            |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?,r.get(7)?,r.get(8)?,r.get(9)?,r.get(10)?)),
        )
        .optional())?;
    row.map(
        |(
            id,
            attempt_no,
            identity,
            state,
            metadata,
            target,
            error,
            process,
            generation,
            started,
            settled,
        )| {
            Ok(RoutingAttemptInfo {
                id,
                operation_id: operation_id.into(),
                attempt_no: attempt_no as u32,
                classifier_identity: decode(&identity)?,
                state,
                metadata: metadata.map(|v| decode(&v)).transpose()?,
                selected_target_id: target,
                error,
                owner_process_id: process,
                owner_store_generation: generation as u64,
                started_at: started,
                settled_at: settled,
            })
        },
    )
    .transpose()
}

// Classification paid from a child allocation stays with that allocation.
fn classifier_allocation_in(c: &Connection, op: &RoutingOperationInfo) -> Result<Option<String>> {
    if op.selection_source != RoutingSelectionSource::Classifier {
        return Ok(None);
    }
    let mut query = db(c.prepare_cached(
        "SELECT allocation_id FROM delegation_routing_attempts WHERE routing_operation_id=?1",
    ))?;
    db(query.query_row([&op.id], |row| row.get(0)).optional())
}

fn affinity_row(
    c: &Connection,
    actor_user: &str,
    session: &str,
    branch: &str,
    role: &str,
    lineage: &str,
) -> Result<Option<RoutingAffinityInfo>> {
    let row: Option<(String, String, String, i64, i64, i64)> = db(c
        .query_row(
            "SELECT strategy_revision_id,target_id,established_operation_id,revision,created_at,updated_at
             FROM routing_affinities WHERE actor_user_id=?1 AND session_id=?2 AND branch_id=?3 AND role=?4 AND lineage=?5",
            params![actor_user, session, branch, role, lineage],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional())?;
    Ok(row.map(
        |(strategy_revision_id, target_id, operation, revision, created_at, updated_at)| {
            RoutingAffinityInfo {
                actor_user_id: actor_user.into(),
                session_id: session.into(),
                branch_id: branch.into(),
                role: role.into(),
                lineage: lineage.into(),
                strategy_revision_id,
                target_id,
                established_operation_id: operation,
                revision: revision as u64,
                created_at,
                updated_at,
            }
        },
    ))
}

fn authorize_route_scope(
    c: &Connection,
    actor: &PrincipalId,
    session: &str,
    branch: &str,
) -> Result<(String, BranchInfo)> {
    authorize(c, session, actor, true)?;
    let user = ensure_user_for_principal(c, actor)?;
    let branch = branch_in(c, session, branch)?;
    Ok((user, branch))
}

pub(crate) fn constraint_from_route_in(
    c: &Connection,
    operation: &str,
) -> Result<HarnessConstraint> {
    let row: Option<(Option<String>, Option<String>, Option<String>, Option<u64>)> = db(c
        .query_row(
            "SELECT h.operation_id,h.revision,c.digest,h.binding_revision
             FROM routing_operations o
             LEFT JOIN routing_harness_constraints h ON h.operation_id=o.id
             LEFT JOIN harness_candidates c ON c.revision=h.revision WHERE o.id=?1",
            [operation],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional())?;
    match row {
        Some((None, None, None, None)) => Ok(HarnessConstraint::Legacy),
        Some((Some(_), None, None, Some(0))) => Ok(HarnessConstraint::Unbound),
        Some((Some(_), Some(revision), Some(digest), Some(binding_revision))) => {
            let pin = aw_agent_core::HarnessExecutionPin {
                revision,
                digest,
                binding_revision,
            };
            pin.validate()?;
            Ok(HarnessConstraint::Exact(pin))
        }
        None => Err(Error::Denied("routing operation unavailable")),
        _ => Err(Error::Storage("invalid routing harness constraint")),
    }
}

fn matches_routing_digests(
    evidence: &aw_routing::RoutingEvidence,
    input_sha256: &str,
    candidate_ids_sha256: &str,
) -> aw_routing::Result<bool> {
    let prepared = evidence.prepare()?;
    Ok(prepared.sha256() == input_sha256
        && prepared.candidate_ids_sha256()? == candidate_ids_sha256)
}

fn strategy_for_evidence_in(
    c: &Transaction<'_>,
    revision: &str,
    role: &str,
    lineage: &str,
    prompt: &str,
    input_sha256: &str,
    candidate_ids_sha256: &str,
) -> Result<RoutingStrategyRevisionInfo> {
    if prompt.trim().is_empty() || prompt.len() > aw_routing::MAX_ROUTING_INPUT_BYTES {
        return Err(Error::Limit("routing evidence exceeds configured bound"));
    }
    let strategy = strategy_revision_row(c, revision)?;
    let evidence = aw_routing::RoutingEvidence {
        strategy_revision_id: revision.into(),
        role: role.into(),
        lineage: lineage.into(),
        prompt: prompt.into(),
        candidates: routing_error(aw_routing::candidate_options(&strategy.definition))?,
    };
    if strategy.definition.role != role
        || !routing_error(matches_routing_digests(
            &evidence,
            input_sha256,
            candidate_ids_sha256,
        ))?
    {
        return Err(Error::Denied(
            "routing evidence differs from the original prompt/strategy",
        ));
    }
    Ok(strategy)
}

/// Resolve the original selected route, never a caller-supplied replacement pin.
pub(crate) fn routing_harness_constraint_in(
    c: &Transaction<'_>,
    operation_id: &str,
    session: &str,
    branch: &str,
    prompt: &str,
    identity: &InvocationIdentity,
) -> Result<HarnessConstraint> {
    let actor = &identity.actor;
    let (user, branch) = authorize_route_scope(c, actor, session, branch)?;
    let op = operation_row(c, operation_id)?;
    if op.actor_user_id != user
        || op.session_id != session
        || op.branch_id != branch.id
        || op.branch_head != branch.head
        || op.branch_revision != branch.revision
        || op.state != "selected"
        || op.consumed_at.is_some()
        || classifier_allocation_in(c, &op)?.is_some()
    {
        return Err(Error::Conflict(
            "routing receipt does not match this exact working Chat admission",
        ));
    }
    let strategy = strategy_for_evidence_in(
        c,
        &op.revision_id,
        &op.role,
        &op.lineage,
        prompt,
        &op.input_sha256,
        &op.candidate_ids_sha256,
    )?;
    let target_id = op
        .selected_target_id
        .as_deref()
        .ok_or(Error::Storage("selected routing receipt has no target"))?;
    let target = routing_error(strategy_target(&strategy.definition, target_id))?;
    if target.account_id != identity.account_id || target.model != identity.model {
        return Err(Error::Denied(
            "working provider selection differs from the durable routing receipt",
        ));
    }
    let constraint = constraint_from_route_in(c, operation_id)?;
    crate::harness_binding::authorize_constraint_in(c, actor, session, &branch.id, &constraint)?;
    Ok(constraint)
}

/// One-shot CAS after the working Chat or child allocation checks the
/// original receipt and target identity in this same transaction.
pub(crate) fn mark_route_consumed_in(
    tx: &Transaction<'_>,
    operation_id: &str,
    working_identity_json: &str,
    at: i64,
) -> Result<bool> {
    let changed = db(tx.execute(
        "UPDATE routing_operations
         SET working_identity_json=?1,consumed_at=?2,updated_at=?2
         WHERE id=?3 AND state='selected' AND consumed_at IS NULL",
        params![working_identity_json, at, operation_id],
    ))?;
    Ok(changed == 1)
}

impl SessionHandle {
    fn admit_route(
        &self,
        input: &RoutingInput,
        source: RoutingSelectionSource,
        target_id: Option<&str>,
    ) -> Result<RoutingOperationInfo> {
        let (input_sha256, candidate_ids_sha256) = input.digests()?;
        let branch = self.branch()?;
        let store = self.store();
        let mut c = store.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (user, current) =
            authorize_route_scope(&tx, self.actor(), self.session_id(), &branch.id)?;
        if current.head != branch.head || current.revision != branch.revision {
            return Err(Error::Conflict(
                "routing source cursor changed; reload before admission",
            ));
        }
        let strategy = strategy_for_evidence_in(
            &tx,
            &input.evidence.strategy_revision_id,
            &input.evidence.role,
            &input.evidence.lineage,
            &input.evidence.prompt,
            &input_sha256,
            &candidate_ids_sha256,
        )?;
        let constraint =
            self.routing_source_constraint_in(&tx, &input.evidence.prompt, &current)?;
        let out = routing_admit_in(
            &tx,
            self.actor(),
            &strategy,
            &user,
            &current,
            &input.evidence.role,
            &input.evidence.lineage,
            &input_sha256,
            &candidate_ids_sha256,
            source,
            target_id,
            &constraint,
        )?;
        db(tx.commit())?;
        Ok(out)
    }

    /// Admit a route from this handle's original workflow/Turn owner.
    pub fn routing_admit_resolved(
        &self,
        input: &RoutingInput,
        source: RoutingSelectionSource,
        target_id: &str,
    ) -> Result<RoutingOperationInfo> {
        if source == RoutingSelectionSource::Classifier {
            return Err(Error::Config(
                "resolved routing source cannot be classifier".into(),
            ));
        }
        self.admit_route(input, source, Some(target_id))
    }

    /// Admit a classifier decision while retaining the original source constraint.
    pub fn routing_admit_classifier(&self, input: &RoutingInput) -> Result<RoutingOperationInfo> {
        self.admit_route(input, RoutingSelectionSource::Classifier, None)
    }
}

#[allow(clippy::too_many_arguments)]
fn routing_admit_in(
    c: &Transaction<'_>,
    actor: &PrincipalId,
    strategy: &RoutingStrategyRevisionInfo,
    user: &str,
    branch: &BranchInfo,
    role: &str,
    lineage: &str,
    input_sha256: &str,
    candidate_ids_sha256: &str,
    source: RoutingSelectionSource,
    target_id: Option<&str>,
    constraint: &HarnessConstraint,
) -> Result<RoutingOperationInfo> {
    let session = &branch.session_id;
    if strategy.definition.role != role {
        return Err(Error::Conflict(
            "routing operation role differs from strategy role",
        ));
    }
    match source {
        RoutingSelectionSource::Fixed => {
            if strategy.definition.mode != RoutingMode::Fixed
                || target_id != strategy.definition.fixed_target.as_deref()
            {
                return Err(Error::Conflict(
                    "fixed routing selection differs from strategy",
                ));
            }
        }
        RoutingSelectionSource::Affinity => {
            if strategy.definition.mode != RoutingMode::RouteOnce {
                return Err(Error::Conflict(
                    "affinity is valid only for route-once strategy",
                ));
            }
            let affinity = affinity_row(c, user, session, &branch.id, role, lineage)?.ok_or(
                Error::Conflict("routing affinity disappeared; reselect explicitly"),
            )?;
            if affinity.strategy_revision_id != strategy.revision_id
                || Some(affinity.target_id.as_str()) != target_id
            {
                return Err(Error::Conflict(
                    "routing affinity differs from selected strategy/target",
                ));
            }
        }
        RoutingSelectionSource::Classifier => {
            if !matches!(
                strategy.definition.mode,
                RoutingMode::RouteOnce | RoutingMode::RouteEachPrompt
            ) || target_id.is_some()
            {
                return Err(Error::Conflict(
                    "classifier admission differs from routing strategy",
                ));
            }
        }
    }
    if let Some(target_id) = target_id {
        let _ = routing_error(strategy_target(&strategy.definition, target_id))?;
    }
    let count: i64 = db(c.query_row("SELECT count(*) FROM routing_operations", [], |r| r.get(0)))?;
    if count >= MAX_ROUTING_OPERATIONS {
        return Err(Error::Limit(
            "routing operation limit reached; rotate/archive store explicitly",
        ));
    }
    let id = id("routeop")?;
    let state = if target_id.is_some() {
        "selected"
    } else {
        "admitted"
    };
    let at = now();
    db(c.execute(
        "INSERT INTO routing_operations(id,strategy_id,revision_id,actor_user_id,session_id,branch_id,branch_head,branch_revision,role,lineage,mode,selection_source,input_sha256,candidate_ids_sha256,state,selected_target_id,created_at,updated_at)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?17)",
        params![id,strategy.strategy_id,strategy.revision_id,user,session,branch.id,branch.head,branch.revision,role,lineage,mode_str(strategy.definition.mode),source.as_str(),input_sha256,candidate_ids_sha256,state,target_id,at],
    ))?;
    crate::harness_binding::authorize_constraint_in(c, actor, session, &branch.id, constraint)?;
    match constraint {
        HarnessConstraint::Legacy => {}
        HarnessConstraint::Unbound => {
            db(c.execute(
                "INSERT INTO routing_harness_constraints(operation_id,revision,binding_revision) VALUES(?1,NULL,0)",
                [&id],
            ))?;
        }
        HarnessConstraint::Exact(pin) => {
            pin.validate()?;
            db(c.execute(
                "INSERT INTO routing_harness_constraints(operation_id,revision,binding_revision) VALUES(?1,?2,?3)",
                params![id, pin.revision, pin.binding_revision],
            ))?;
        }
    }
    operation_row(c, &id)
}

impl SessionStore {
    pub fn routing_strategy_define(
        &self,
        actor: &PrincipalId,
        definition: RoutingStrategyDefinition,
    ) -> Result<RoutingStrategyRevisionInfo> {
        let (body, digest) = routing_error(strategy_json_with_digest(&definition))?;
        if definition
            .candidates
            .iter()
            .chain(definition.classifier.iter())
            .any(|target| target.destination_fingerprint.len() != 64)
        {
            return Err(Error::Config(
                "routing strategies must pin each configured destination before persistence".into(),
            ));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = ensure_user_for_principal(&tx, actor)?;
        let existing: Option<(String, Option<String>)> = db(tx
            .query_row(
                "SELECT s.id,r.revision_id FROM routing_strategies s
                 LEFT JOIN routing_strategy_revisions r
                   ON r.strategy_id=s.id AND r.definition_sha256=?3
                 WHERE s.owner_user_id=?1 AND s.name=?2 AND s.status='active'",
                params![user, definition.name, digest],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional())?;
        let (strategy_id, revision_no) = match existing {
            Some((_, Some(revision_id))) => {
                let original = strategy_revision_row(&tx, &revision_id)?;
                db(tx.commit())?;
                return Ok(original);
            }
            Some((strategy_id, None)) => {
                let (count, next): (i64, u64) = db(tx.query_row(
                    "SELECT count(*),coalesce(max(revision_no),0)+1
                     FROM routing_strategy_revisions WHERE strategy_id=?1",
                    [&strategy_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                ))?;
                if count >= MAX_ROUTING_REVISIONS {
                    return Err(Error::Limit("routing strategy revision limit reached"));
                }
                (strategy_id, next)
            }
            None => {
                let count: i64 =
                    db(tx.query_row("SELECT count(*) FROM routing_strategies", [], |r| r.get(0)))?;
                if count >= MAX_ROUTING_STRATEGIES {
                    return Err(Error::Limit("routing strategy limit reached"));
                }
                let id = id("route")?;
                db(tx.execute(
                    "INSERT INTO routing_strategies(id,owner_user_id,name,status,created_at)
                     VALUES(?1,?2,?3,'active',?4)",
                    params![id, user, definition.name, now()],
                ))?;
                (id, 1)
            }
        };
        let revision_id = id("rrev")?;
        let created_at = now();
        db(tx.execute(
            "INSERT INTO routing_strategy_revisions(revision_id,strategy_id,revision_no,definition_sha256,definition_json,created_by_user_id,created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![revision_id, strategy_id, revision_no, digest, body, user, created_at],
        ))?;
        db(tx.commit())?;
        Ok(RoutingStrategyRevisionInfo {
            strategy_id,
            revision_id,
            revision_no,
            name: definition.name.clone(),
            owner_user_id: user,
            definition_sha256: digest,
            definition,
            created_at,
        })
    }

    pub fn routing_strategy(
        &self,
        actor: &PrincipalId,
        selector: &str,
        revision: Option<&str>,
    ) -> Result<RoutingStrategyRevisionInfo> {
        let c = self.connection()?;
        let user = ensure_user_for_principal(&c, actor)?;
        strategy_row_owned(&c, &user, selector, revision)
    }

    pub fn routing_strategies(
        &self,
        actor: &PrincipalId,
    ) -> Result<Vec<RoutingStrategyRevisionInfo>> {
        let c = self.connection()?;
        let user = ensure_user_for_principal(&c, actor)?;
        let mut query = db(c.prepare_cached(
            "SELECT s.id,r.revision_id,r.revision_no,s.name,s.owner_user_id,
                    r.definition_sha256,r.definition_json,r.created_at
             FROM routing_strategies s
             LEFT JOIN routing_strategy_revisions r ON r.strategy_id=s.id
               AND r.revision_no=(SELECT max(revision_no) FROM routing_strategy_revisions
                                  WHERE strategy_id=s.id)
             WHERE s.owner_user_id=?1 AND s.status='active'
             ORDER BY s.name,s.id LIMIT ?2",
        ))?;
        let mut rows = db(query.query(params![user, MAX_ROUTING_STRATEGIES]))?;
        let mut strategies = Vec::new();
        while let Some(row) = db(rows.next())? {
            strategies.push(decode_strategy(row)?);
        }
        Ok(strategies)
    }

    pub fn routing_bind(
        &self,
        actor: &PrincipalId,
        selector: &str,
        revision: Option<&str>,
        scope: RoutingBindingScope,
        scope_id: &str,
        role: &str,
    ) -> Result<RoutingBindingInfo> {
        bounded_label(role, 64, "invalid routing role")?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = ensure_user_for_principal(&tx, actor)?;
        let strategy = strategy_row_owned(&tx, &user, selector, revision)?;
        if strategy.definition.role != role {
            return Err(Error::Conflict(
                "routing binding role differs from strategy role",
            ));
        }
        let (scope_user, scope_session) = match scope {
            RoutingBindingScope::User => {
                if scope_id != "self" && scope_id != user {
                    return Err(Error::Denied(
                        "Phase 40 user routing bindings are owner-self only",
                    ));
                }
                (Some(user.as_str()), None)
            }
            RoutingBindingScope::Session => {
                let session = session_in(&tx, scope_id)?;
                if !principal_is_session_owner(&tx, &session.id, actor)? {
                    return Err(Error::Denied(
                        "Session owner required to bind routing strategy",
                    ));
                }
                (None, Some(session.id))
            }
        };
        let out = write_binding(
            &tx,
            "INSERT INTO routing_bindings(id,strategy_id,revision_id,scope_kind,scope_user_id,scope_session_id,
                                          role,revision,status,created_by_user_id,created_at,updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,1,'active',?8,?9,?9)
             ON CONFLICT(scope_user_id,role) WHERE scope_kind='user' AND status='active' DO NOTHING
             ON CONFLICT(scope_session_id,role) WHERE scope_kind='session' AND status='active' DO NOTHING
             RETURNING id,strategy_id,revision_id,scope_kind,scope_user_id,scope_session_id,role,revision,status",
            params![
                id("rbind")?,
                strategy.strategy_id,
                strategy.revision_id,
                scope.as_str(),
                scope_user,
                scope_session,
                role,
                user,
                now()
            ],
            "an active routing binding already owns this scope/role",
        )?;
        db(tx.commit())?;
        Ok(out)
    }

    pub fn routing_bindings(&self, actor: &PrincipalId) -> Result<Vec<RoutingBindingInfo>> {
        let c = self.connection()?;
        let user = ensure_user_for_principal(&c, actor)?;
        let mut query = db(c.prepare_cached(
            "SELECT id,strategy_id,revision_id,scope_kind,scope_user_id,scope_session_id,role,revision,status
             FROM routing_bindings WHERE created_by_user_id=?1 ORDER BY created_at,id LIMIT 4096",
        ))?;
        let mut rows = db(query.query([user]))?;
        let mut bindings = Vec::new();
        while let Some(row) = db(rows.next())? {
            bindings.push(decode_binding(row)?);
        }
        Ok(bindings)
    }

    pub fn routing_binding_set(
        &self,
        actor: &PrincipalId,
        binding_id: &str,
        expected_revision: u64,
        enabled: bool,
        revision_id: Option<&str>,
    ) -> Result<RoutingBindingInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = ensure_user_for_principal(&tx, actor)?;
        let (revision, is_creator, strategy_id, role): (u64, bool, String, String) = db(tx
            .query_row(
                "SELECT revision,created_by_user_id=?2,strategy_id,role FROM routing_bindings WHERE id=?1",
                params![binding_id, user],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional())?
        .ok_or(Error::Denied("routing binding unavailable"))?;
        if !is_creator || revision != expected_revision {
            return Err(Error::Conflict("routing binding revision/owner changed"));
        }
        let next_revision = if let Some(revision_id) = revision_id {
            let strategy = strategy_row_owned(&tx, &user, &strategy_id, Some(revision_id))?;
            if strategy.definition.role != role {
                return Err(Error::Conflict(
                    "replacement routing revision has another role",
                ));
            }
            Some(strategy.revision_id)
        } else {
            None
        };
        let out = write_binding(
            &tx,
            "UPDATE routing_bindings SET revision_id=coalesce(?1,revision_id),status=?2,revision=revision+1,updated_at=?3
             WHERE id=?4 AND revision=?5 AND created_by_user_id=?6
             RETURNING id,strategy_id,revision_id,scope_kind,scope_user_id,scope_session_id,role,revision,status",
            params![
                next_revision,
                if enabled { "active" } else { "disabled" },
                now(),
                binding_id,
                expected_revision,
                user
            ],
            "routing binding CAS lost",
        )?;
        db(tx.commit())?;
        Ok(out)
    }

    pub fn routing_resolve(
        &self,
        actor: &PrincipalId,
        explicit_selector: Option<&str>,
        explicit_revision: Option<&str>,
        session: &str,
        branch: &str,
        role: &str,
    ) -> Result<Option<RoutingResolution>> {
        bounded_label(role, 64, "invalid routing role")?;
        let c = self.connection()?;
        let (user, _) = authorize_route_scope(&c, actor, session, branch)?;
        if let Some(selector) = explicit_selector {
            let strategy = strategy_row_owned(&c, &user, selector, explicit_revision)?;
            if strategy.definition.role != role {
                return Err(Error::Conflict(
                    "selected routing strategy has another role",
                ));
            }
            return Ok(Some(RoutingResolution {
                strategy,
                binding: None,
            }));
        }
        if explicit_revision.is_some() {
            return Err(Error::Config(
                "--route-revision requires an explicit route strategy".into(),
            ));
        }
        // Each partial unique index yields at most one row. COALESCE skips
        // the user lookup on a Session hit; rowid stays inside this statement.
        let mut query = db(c.prepare_cached(
            "SELECT id,strategy_id,revision_id,scope_kind,scope_user_id,scope_session_id,role,revision,status
             FROM routing_bindings WHERE rowid=coalesce(
               (SELECT rowid FROM routing_bindings
                WHERE scope_kind='session' AND scope_session_id=?1 AND role=?3 AND status='active'),
               (SELECT rowid FROM routing_bindings
                WHERE scope_kind='user' AND scope_user_id=?2 AND role=?3 AND status='active')
             )",
        ))?;
        let mut rows = db(query.query(params![session, user, role]))?;
        let Some(row) = db(rows.next())? else {
            return Ok(None);
        };
        let binding = decode_binding(row)?;
        let strategy = strategy_row(&c, &binding.strategy_id, Some(&binding.revision_id))?;
        if strategy.definition.role != role {
            return Err(Error::Storage("routing binding/strategy role mismatch"));
        }
        Ok(Some(RoutingResolution {
            strategy,
            binding: Some(binding),
        }))
    }

    pub fn routing_affinity(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
        role: &str,
        lineage: &str,
    ) -> Result<Option<RoutingAffinityInfo>> {
        bounded_label(role, 64, "invalid routing role")?;
        bounded_label(lineage, 128, "invalid routing lineage")?;
        let c = self.connection()?;
        let (user, branch) = authorize_route_scope(&c, actor, session, branch)?;
        affinity_row(&c, &user, session, &branch.id, role, lineage)
    }

    pub fn routing_affinity_clear(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
        role: &str,
        lineage: &str,
        expected_revision: u64,
    ) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (user, branch) = authorize_route_scope(&tx, actor, session, branch)?;
        let changed = db(tx.execute(
            "DELETE FROM routing_affinities WHERE actor_user_id=?1 AND session_id=?2 AND branch_id=?3 AND role=?4 AND lineage=?5 AND revision=?6",
            params![user,session,branch.id,role,lineage,expected_revision],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict("routing affinity CAS lost"));
        }
        db(tx.commit())?;
        Ok(())
    }

    fn routing_admit(
        &self,
        actor: &PrincipalId,
        strategy_revision_id: &str,
        session: &str,
        branch: &str,
        role: &str,
        lineage: &str,
        input_sha256: &str,
        candidate_ids_sha256: &str,
        source: RoutingSelectionSource,
        target_id: Option<&str>,
    ) -> Result<RoutingOperationInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (user, branch) = authorize_route_scope(&tx, actor, session, branch)?;
        let constraint = crate::harness_binding::source_constraint_in(&tx, actor, &branch)?;
        bounded_label(role, 64, "invalid routing role")?;
        bounded_label(lineage, 128, "invalid routing lineage")?;
        digest(input_sha256)?;
        digest(candidate_ids_sha256)?;
        let strategy = strategy_revision_row(&tx, strategy_revision_id)?;
        let out = routing_admit_in(
            &tx,
            actor,
            &strategy,
            &user,
            &branch,
            role,
            lineage,
            input_sha256,
            candidate_ids_sha256,
            source,
            target_id,
            &constraint,
        )?;
        db(tx.commit())?;
        Ok(out)
    }

    pub fn routing_admit_resolved(
        &self,
        actor: &PrincipalId,
        strategy_revision_id: &str,
        session: &str,
        branch: &str,
        role: &str,
        lineage: &str,
        input_sha256: &str,
        candidate_ids_sha256: &str,
        source: RoutingSelectionSource,
        target_id: &str,
    ) -> Result<RoutingOperationInfo> {
        if source == RoutingSelectionSource::Classifier {
            return Err(Error::Config(
                "resolved routing source cannot be classifier".into(),
            ));
        }
        self.routing_admit(
            actor,
            strategy_revision_id,
            session,
            branch,
            role,
            lineage,
            input_sha256,
            candidate_ids_sha256,
            source,
            Some(target_id),
        )
    }

    pub fn routing_admit_classifier(
        &self,
        actor: &PrincipalId,
        strategy_revision_id: &str,
        session: &str,
        branch: &str,
        role: &str,
        lineage: &str,
        input_sha256: &str,
        candidate_ids_sha256: &str,
    ) -> Result<RoutingOperationInfo> {
        self.routing_admit(
            actor,
            strategy_revision_id,
            session,
            branch,
            role,
            lineage,
            input_sha256,
            candidate_ids_sha256,
            RoutingSelectionSource::Classifier,
            None,
        )
    }

    /// Settle only a classifier operation that never crossed the provider-intent
    /// boundary. Once an attempt exists/started, recovery/settlement owns it and
    /// this method deliberately does nothing.
    pub fn routing_settle_unstarted(
        &self,
        actor: &PrincipalId,
        operation_id: &str,
        cancelled: bool,
        reason: &str,
    ) -> Result<bool> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = ensure_user_for_principal(&tx, actor)?;
        let op = operation_row(&tx, operation_id)?;
        if op.actor_user_id != user || op.selection_source != RoutingSelectionSource::Classifier {
            return Err(Error::Denied("routing operation unavailable"));
        }
        // Recording the terminal pre-dispatch state is allowed after a
        // permission revocation: it grants no new effect and prevents stale
        // admitted work from looking runnable. Actor ownership was checked above.
        let mut reason = reason.replace('\0', "");
        reason.truncate(1024);
        if reason.is_empty() {
            reason = if cancelled {
                "routing cancelled before classifier dispatch"
            } else {
                "routing failed before classifier dispatch"
            }
            .into();
        }
        let changed = db(tx.execute(
            "UPDATE routing_operations SET state=?1,error=?2,updated_at=?3
             WHERE id=?4 AND state='admitted'
               AND NOT EXISTS(SELECT 1 FROM routing_attempts a WHERE a.operation_id=routing_operations.id)",
            params![if cancelled { "cancelled" } else { "failed" },reason,now(),operation_id],
        ))?;
        db(tx.commit())?;
        Ok(changed == 1)
    }

    pub fn routing_consume_for_delegation(
        &self,
        actor: &PrincipalId,
        operation_id: &str,
        allocation_id: &str,
        identity: &InvocationIdentity,
    ) -> Result<crate::subagents::DelegationChildAllocationInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let op = operation_row(&tx, operation_id)?;
        crate::subagents::delegation_route_in(&tx, actor, None, allocation_id, &op)?;
        if identity.actor != *actor || op.state != "selected" {
            return Err(Error::Denied(
                "selected routing operation cannot be consumed by this child allocation",
            ));
        }
        let target_id = op.selected_target_id.as_deref().ok_or(Error::Storage(
            "selected child routing operation has no target",
        ))?;
        let strategy = strategy_revision_row(&tx, &op.revision_id)?;
        let target = routing_error(strategy_target(&strategy.definition, target_id))?;
        if target.account_id != identity.account_id || target.model != identity.model {
            return Err(Error::Denied(
                "child routing working identity differs from the selected target",
            ));
        }
        let at = now();
        let encoded = json(identity)?;
        if !mark_route_consumed_in(&tx, operation_id, &encoded, at)? {
            return Err(Error::Conflict(
                "child routing operation was consumed concurrently",
            ));
        }
        let allocation_changed = db(tx.execute(
            "UPDATE delegation_child_allocations
             SET routing_operation_id=?1,routing_target_id=?2,routing_selection_source=?3,
                 selected_identity_json=?4,routing_bound_at=?5
             WHERE id=?6 AND state='reserved' AND routing_operation_id IS NULL
               AND selected_identity_json IS NULL",
            params![
                operation_id,
                target_id,
                op.selection_source.as_str(),
                encoded,
                at,
                allocation_id
            ],
        ))?;
        if allocation_changed != 1 {
            return Err(Error::Conflict(
                "child allocation routing selection was consumed concurrently",
            ));
        }
        let txid = durability::tx_id()?;
        durability::commit_event(
            &tx,
            &txid,
            "delegation.route_consumed",
            "delegation_child_allocation",
            allocation_id,
            Some(actor),
            serde_json::json!({
                "routing_operation_id": operation_id,
                "routing_target_id": target_id,
                "selection_source": op.selection_source.as_str(),
                "account_id": identity.account_id,
                "model": identity.model,
            }),
        )?;
        db(tx.commit())?;
        crate::subagents::delegation_allocation_row(&c, allocation_id)
    }

    pub fn routing_operation(
        &self,
        actor: &PrincipalId,
        operation_id: &str,
    ) -> Result<RoutingOperationInfo> {
        let c = self.connection()?;
        let user = ensure_user_for_principal(&c, actor)?;
        let op = operation_row(&c, operation_id)?;
        if op.actor_user_id != user {
            return Err(Error::Denied("routing operation unavailable"));
        }
        authorize(&c, &op.session_id, actor, false)?;
        Ok(op)
    }

    pub fn routing_attempt(
        &self,
        actor: &PrincipalId,
        operation_id: &str,
    ) -> Result<Option<RoutingAttemptInfo>> {
        let _ = self.routing_operation(actor, operation_id)?;
        let c = self.connection()?;
        attempt_row(&c, operation_id)
    }

    /// Read private native admission evidence through its original owners.
    /// No fact means historical/uncaptured admission, never inferred execution.
    pub fn routing_harness_admission(
        &self,
        actor: &PrincipalId,
        operation_id: &str,
    ) -> Result<Option<RoutingHarnessAdmission>> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let user = user_for_principal(&tx, actor)?
            .ok_or(Error::Denied("routing operation unavailable"))?;
        let op = operation_row(&tx, operation_id)?;
        if op.actor_user_id != user {
            return Err(Error::Denied("routing operation unavailable"));
        }
        authorize(&tx, &op.session_id, actor, false)?;
        let (store, payload) = {
            let mut query = db(tx.prepare_cached(
                "SELECT store_id,payload_json FROM commit_log
                 WHERE entity_type='routing_operation' AND entity_id=?1
                   AND kind='routing.classifier_started' LIMIT 2",
            ))?;
            let mut rows = db(query.query([operation_id]))?;
            let Some(row) = db(rows.next())? else {
                return Ok(None);
            };
            let store: String = db(row.get(0))?;
            let payload: String = db(row.get(1))?;
            if db(rows.next())?.is_some() {
                return Err(Error::Storage("duplicate routing native admission fact"));
            }
            (store, payload)
        };
        if store != crate::store_scope::StoreId::load(&tx)?.as_str() {
            return Err(Error::Conflict(
                "routing admission belongs to another Store",
            ));
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct AdmissionFact {
            schema: u32,
            sync_scope: String,
            operation_id: String,
            attempt_id: String,
            session_id: String,
            branch_id: String,
            agent_ref: Option<String>,
            native_harness: Option<aw_agent_core::HarnessExecutionPin>,
        }
        let payload: serde_json::Value = decode(&payload)?;
        if payload.get("native_harness").is_none() {
            return Err(Error::Storage(
                "routing admission lacks execution selection",
            ));
        }
        let fact: AdmissionFact = serde_json::from_value(payload)
            .map_err(|_| Error::Storage("invalid routing native admission fact"))?;
        let attempt = attempt_row(&tx, operation_id)?
            .ok_or(Error::Storage("routing admission has no original attempt"))?;
        if fact.schema != 1
            || fact.sync_scope != "local"
            || fact.operation_id != op.id
            || fact.attempt_id != attempt.id
            || fact.session_id != op.session_id
            || fact.branch_id != op.branch_id
        {
            return Err(Error::Storage(
                "routing admission differs from original attempt",
            ));
        }
        let harness = match fact.native_harness {
            Some(pin) => {
                let constraint = constraint_from_route_in(&tx, operation_id)?;
                let binding = crate::harness_binding::validate_constraint_in(
                    &tx,
                    actor,
                    &op.session_id,
                    &op.branch_id,
                    &constraint,
                    Some(&pin),
                )?
                .ok_or(Error::Storage(
                    "routing native admission has no exact binding",
                ))?;
                if fact.agent_ref.as_deref() != Some(binding.agent_ref.as_str()) {
                    return Err(Error::Storage("routing admission Agent identity changed"));
                }
                Some(binding)
            }
            None if fact.agent_ref.is_none() => None,
            None => return Err(Error::Storage("fixed routing admission has a native Agent")),
        };
        db(tx.commit())?;
        Ok(Some(RoutingHarnessAdmission {
            attempt_id: fact.attempt_id,
            harness,
        }))
    }

    pub fn routing_classifier_journal(
        &self,
        actor: PrincipalId,
        operation_id: &str,
    ) -> Result<RoutingJournalHandle> {
        let op = self.routing_operation(&actor, operation_id)?;
        if op.selection_source != RoutingSelectionSource::Classifier || op.state != "admitted" {
            return Err(Error::Conflict(
                "routing operation is not awaiting a classifier attempt",
            ));
        }
        Ok(RoutingJournalHandle {
            store: self.clone(),
            actor,
            operation_id: operation_id.into(),
        })
    }

    pub fn routing_affinity_establish(
        &self,
        actor: &PrincipalId,
        operation_id: &str,
        expected_revision: Option<u64>,
    ) -> Result<RoutingAffinityInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let user = ensure_user_for_principal(&tx, actor)?;
        let op = operation_row(&tx, operation_id)?;
        if op.actor_user_id != user
            || op.mode != RoutingMode::RouteOnce
            || op.selection_source != RoutingSelectionSource::Classifier
            || op.state != "selected"
            || op.consumed_at.is_some()
        {
            return Err(Error::Conflict(
                "routing operation cannot establish route-once affinity",
            ));
        }
        authorize(&tx, &op.session_id, actor, true)?;
        if let Some(allocation) = classifier_allocation_in(&tx, &op)? {
            crate::subagents::delegation_route_in(&tx, actor, None, &allocation, &op)?;
        } else {
            let branch = branch_in(&tx, &op.session_id, &op.branch_id)?;
            if branch.head != op.branch_head || branch.revision != op.branch_revision {
                db(tx.execute(
                    "UPDATE routing_operations SET state='conflict',error='branch moved before route-once affinity CAS',updated_at=?1 WHERE id=?2 AND state='selected'",
                    params![now(),operation_id],
                ))?;
                db(tx.commit())?;
                return Err(Error::Conflict(
                    "branch moved before routing affinity could attach",
                ));
            }
        }
        let target = op
            .selected_target_id
            .as_deref()
            .ok_or(Error::Storage("selected routing operation has no target"))?;
        let strategy = strategy_revision_row(&tx, &op.revision_id)?;
        let _ = routing_error(strategy_target(&strategy.definition, target))?;
        let current = affinity_row(
            &tx,
            &user,
            &op.session_id,
            &op.branch_id,
            &op.role,
            &op.lineage,
        )?;
        let at = now();
        match (current, expected_revision) {
            (None, None) => {
                db(tx.execute(
                    "INSERT INTO routing_affinities(actor_user_id,session_id,branch_id,role,lineage,strategy_revision_id,target_id,established_operation_id,revision,created_at,updated_at)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,1,?9,?9)",
                    params![user,op.session_id,op.branch_id,op.role,op.lineage,op.revision_id,target,operation_id,at],
                ))?;
            }
            (Some(current), Some(expected)) if current.revision == expected => {
                let changed = db(tx.execute(
                    "UPDATE routing_affinities SET strategy_revision_id=?1,target_id=?2,established_operation_id=?3,revision=revision+1,updated_at=?4
                     WHERE actor_user_id=?5 AND session_id=?6 AND branch_id=?7 AND role=?8 AND lineage=?9 AND revision=?10",
                    params![op.revision_id,target,operation_id,at,user,op.session_id,op.branch_id,op.role,op.lineage,expected],
                ))?;
                if changed != 1 {
                    return Err(Error::Conflict("routing affinity CAS lost"));
                }
            }
            _ => {
                db(tx.execute(
                    "UPDATE routing_operations SET state='conflict',error='route-once affinity CAS lost; paid classifier result preserved',updated_at=?1 WHERE id=?2 AND state='selected'",
                    params![at,operation_id],
                ))?;
                db(tx.commit())?;
                return Err(Error::Conflict(
                    "routing affinity changed concurrently; paid selection is preserved but not attached",
                ));
            }
        }
        let out = affinity_row(
            &tx,
            &user,
            &op.session_id,
            &op.branch_id,
            &op.role,
            &op.lineage,
        )?
        .ok_or(Error::Storage("routing affinity commit disappeared"))?;
        db(tx.commit())?;
        Ok(out)
    }
}

#[derive(Clone)]
pub struct RoutingJournalHandle {
    store: SessionStore,
    actor: PrincipalId,
    operation_id: String,
}

struct DelegatedRoutingJournal<'a> {
    inner: &'a RoutingJournalHandle,
    root_id: &'a str,
    allocation_id: &'a str,
    classifier_identity: &'a InvocationIdentity,
}

impl RoutingJournal for DelegatedRoutingJournal<'_> {
    fn authorize<'a>(
        &'a self,
        input: &'a RoutingInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, ()> {
        self.authorize_with_harness(input, identity, None)
    }

    fn authorize_with_harness<'a>(
        &'a self,
        input: &'a RoutingInput,
        identity: &'a InvocationIdentity,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            if identity != self.classifier_identity {
                return Err(Error::Denied(
                    "delegation routing classifier identity changed",
                ));
            }
            let mut c = self.inner.store.connection()?;
            let tx = db(c.transaction())?;
            let op = self.inner.authorize_in(
                &tx,
                input,
                identity,
                &["admitted", "classifier_started"],
                harness,
            )?;
            crate::subagents::delegation_route_in(
                &tx,
                &self.inner.actor,
                Some(self.root_id),
                self.allocation_id,
                &op,
            )?;
            db(tx.commit())
        })
    }

    fn begin<'a>(
        &'a self,
        input: &'a RoutingInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, InvocationContext> {
        self.begin_with_harness(input, identity, None)
    }

    fn begin_with_harness<'a>(
        &'a self,
        input: &'a RoutingInput,
        identity: &'a InvocationIdentity,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> JournalFuture<'a, InvocationContext> {
        Box::pin(async move {
            if identity != self.classifier_identity {
                return Err(Error::Denied(
                    "delegation routing classifier identity changed before dispatch",
                ));
            }
            self.inner.store.reserve_delegation_routing_attempt(
                &self.inner.actor,
                self.root_id,
                self.allocation_id,
                &self.inner.operation_id,
                identity,
            )?;
            match self
                .inner
                .begin_with_harness(input, identity, harness)
                .await
            {
                Ok(context) => Ok(context),
                Err(error) => {
                    let _ = self.inner.store.mark_delegation_routing_attempt_unknown(
                        &self.inner.actor,
                        self.allocation_id,
                        "ordinary routing intent failed after delegation budget reservation",
                    );
                    Err(error)
                }
            }
        })
    }

    fn finish<'a>(&'a self, result: &'a RoutingResult) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            self.inner.finish(result).await?;
            self.inner.store.finish_delegation_routing_attempt(
                &self.inner.actor,
                self.allocation_id,
                self.classifier_identity,
                result,
            )
        })
    }
}

impl RoutingJournalHandle {
    /// Charge this classifier to one child. Reserve before provider intent;
    /// record the ordinary result before accounting, even after authority loss.
    pub fn for_delegation<'a>(
        &'a self,
        root_id: &'a str,
        allocation_id: &'a str,
        classifier_identity: &'a InvocationIdentity,
    ) -> impl RoutingJournal + 'a {
        DelegatedRoutingJournal {
            inner: self,
            root_id,
            allocation_id,
            classifier_identity,
        }
    }

    fn authorize_in(
        &self,
        c: &Transaction<'_>,
        input: &RoutingInput,
        identity: &InvocationIdentity,
        states: &[&str],
        harness: Option<&HarnessExecutionScope>,
    ) -> Result<RoutingOperationInfo> {
        let user = ensure_user_for_principal(c, &self.actor)?;
        let op = operation_row(c, &self.operation_id)?;
        if op.actor_user_id != user
            || identity.actor != self.actor
            || !states.contains(&op.state.as_str())
            || op.revision_id != input.evidence.strategy_revision_id
            || op.role != input.evidence.role
            || op.lineage != input.evidence.lineage
            || !matches_routing_digests(&input.evidence, &op.input_sha256, &op.candidate_ids_sha256)
                .map_err(|_| Error::Protocol("cannot digest routing evidence"))?
        {
            return Err(Error::Denied("routing operation/input authority mismatch"));
        }
        authorize(c, &op.session_id, &self.actor, true)?;
        let branch = branch_in(c, &op.session_id, &op.branch_id)?;
        if branch.head != op.branch_head || branch.revision != op.branch_revision {
            return Err(Error::Conflict(
                "routing source branch changed; working prompt must be re-admitted",
            ));
        }
        let strategy = strategy_for_evidence_in(
            c,
            &op.revision_id,
            &op.role,
            &op.lineage,
            &input.evidence.prompt,
            &op.input_sha256,
            &op.candidate_ids_sha256,
        )?;
        let constraint = constraint_from_route_in(c, &op.id)?;
        if let Some(harness) = harness {
            let binding = harness.binding();
            if binding.session_id() != op.session_id
                || binding.branch_id() != op.branch_id
                || binding.canonical_ref()
                    != crate::agent_owner::canonical_ref(
                        c,
                        crate::agent_owner::AgentKey::new(&op.session_id, &op.branch_id),
                    )?
            {
                return Err(Error::Denied(
                    "native routing harness belongs to a different Agent",
                ));
            }
            crate::harness_binding::validate_constraint_in(
                c,
                &self.actor,
                &op.session_id,
                &op.branch_id,
                &constraint,
                Some(harness.pin()),
            )?;
        } else {
            // Fixed host Hooks retain source provenance without claiming that
            // the source Agent's selected native chain executes here.
            crate::harness_binding::authorize_constraint_in(
                c,
                &self.actor,
                &op.session_id,
                &op.branch_id,
                &constraint,
            )?;
        }
        let classifier = strategy
            .definition
            .classifier
            .as_ref()
            .ok_or(Error::Storage(
                "classified routing strategy lost classifier",
            ))?;
        if classifier.account_id != identity.account_id || classifier.model != identity.model {
            return Err(Error::Denied(
                "routing classifier identity differs from strategy",
            ));
        }
        if op.state == "classifier_started" {
            let attempt = attempt_row(c, &op.id)?.ok_or(Error::Storage(
                "classifier-started operation has no attempt",
            ))?;
            if attempt.classifier_identity != *identity {
                return Err(Error::Denied("routing attempt identity changed"));
            }
        }
        Ok(op)
    }
}

impl RoutingJournal for RoutingJournalHandle {
    fn authorize<'a>(
        &'a self,
        input: &'a RoutingInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, ()> {
        self.authorize_with_harness(input, identity, None)
    }

    fn authorize_with_harness<'a>(
        &'a self,
        input: &'a RoutingInput,
        identity: &'a InvocationIdentity,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            let mut c = self.store.connection()?;
            let tx = db(c.transaction())?;
            self.authorize_in(
                &tx,
                input,
                identity,
                &["admitted", "classifier_started"],
                harness,
            )?;
            db(tx.commit())
        })
    }

    fn begin<'a>(
        &'a self,
        input: &'a RoutingInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, InvocationContext> {
        self.begin_with_harness(input, identity, None)
    }

    fn begin_with_harness<'a>(
        &'a self,
        input: &'a RoutingInput,
        identity: &'a InvocationIdentity,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> JournalFuture<'a, InvocationContext> {
        Box::pin(async move {
            let process = self.store.process_identity()?.ok_or(Error::Denied(
                "paid routing classifier requires durable process ownership",
            ))?;
            let mut c = self.store.connection()?;
            let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
            let op = self.authorize_in(&tx, input, identity, &["admitted"], harness)?;
            let attempt = id("routeatt")?;
            let scope = format!("routing:{}", op.id);
            coordination::acquire_execution_lease_in(
                &tx,
                &process,
                &scope,
                &attempt,
                Duration::from_secs(30 * 60),
            )?;
            db(tx.execute(
                "INSERT INTO routing_attempts(id,operation_id,attempt_no,classifier_identity_json,state,owner_process_id,owner_store_generation,started_at)
                 VALUES(?1,?2,1,?3,'started',?4,?5,?6)",
                params![attempt,op.id,json(identity)?,process.process_id,process.store_generation,now()],
            ))?;
            let changed = db(tx.execute(
                "UPDATE routing_operations SET state='classifier_started',updated_at=?1 WHERE id=?2 AND state='admitted'",
                params![now(),op.id],
            ))?;
            if changed != 1 {
                return Err(Error::Conflict("routing classifier admission CAS lost"));
            }
            // Source provenance predates managed auxiliary Hooks. Record actual
            // native selection explicitly; an absent historical fact stays unknown.
            let txid = durability::tx_id()?;
            durability::commit_event(
                &tx,
                &txid,
                "routing.classifier_started",
                "routing_operation",
                &op.id,
                Some(&self.actor),
                serde_json::json!({
                    "schema": 1,
                    "sync_scope": "local",
                    "operation_id": op.id,
                    "attempt_id": attempt,
                    "session_id": op.session_id,
                    "branch_id": op.branch_id,
                    "agent_ref": harness.map(|scope| scope.binding().canonical_ref()),
                    "native_harness": harness.map(HarnessExecutionScope::pin),
                }),
            )?;
            db(tx.commit())?;
            Ok(InvocationContext {
                purpose: InvocationPurpose::Routing {
                    operation_id: op.id,
                    input_sha256: op.input_sha256,
                    strategy_revision_id: op.revision_id,
                    candidate_ids_sha256: op.candidate_ids_sha256,
                },
                scope: Some(aw_agent_core::InvocationScope {
                    session_id: op.session_id,
                    branch_id: op.branch_id,
                }),
                turn_id: 0,
                ordinal: 1,
                identity: identity.clone(),
            })
        })
    }

    fn finish<'a>(&'a self, result: &'a RoutingResult) -> JournalFuture<'a, ()> {
        Box::pin(async move {
            let process = self.store.process_identity()?.ok_or(Error::Denied(
                "routing settlement requires durable process ownership",
            ))?;
            let mut c = self.store.connection()?;
            let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
            let op = operation_row(&tx, &self.operation_id)?;
            let user = ensure_user_for_principal(&tx, &self.actor)?;
            if op.actor_user_id != user || op.state != "classifier_started" {
                return Err(Error::Conflict(
                    "routing operation is not awaiting classifier settlement",
                ));
            }
            let attempt = attempt_row(&tx, &op.id)?.ok_or(Error::Storage(
                "routing attempt disappeared before settlement",
            ))?;
            if attempt.state != "started"
                || attempt.owner_process_id != process.process_id
                || attempt.owner_store_generation != process.store_generation
            {
                return Err(Error::Conflict("routing attempt process ownership changed"));
            }
            let (attempt_state, operation_state, target) = match result.outcome {
                Outcome::Completed => {
                    let target = result
                        .proposal
                        .as_ref()
                        .ok_or(Error::Protocol("completed routing result has no proposal"))?
                        .candidate_id
                        .clone();
                    let strategy = strategy_revision_row(&tx, &op.revision_id)?;
                    let _ = routing_error(strategy_target(&strategy.definition, &target))?;
                    ("completed", "selected", Some(target))
                }
                Outcome::Cancelled => ("cancelled", "cancelled", None),
                Outcome::Failed | Outcome::Incomplete => ("failed", "failed", None),
            };
            let at = now();
            db(tx.execute(
                "UPDATE routing_attempts SET state=?1,metadata_json=?2,selected_target_id=?3,error=?4,settled_at=?5
                 WHERE id=?6 AND state='started'",
                params![attempt_state,result.meta.as_ref().map(json).transpose()?,target,result.error,at,attempt.id],
            ))?;
            db(tx.execute(
                "UPDATE routing_operations SET state=?1,selected_target_id=?2,error=?3,updated_at=?4
                 WHERE id=?5 AND state='classifier_started'",
                params![operation_state,target,result.error,at,op.id],
            ))?;
            coordination::settle_execution_scope_in(
                &tx,
                &process,
                &format!("routing:{}", op.id),
                &attempt.id,
            )?;
            db(tx.commit())?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aw_agent_core::{
        AccountOwner, BillingOwner, CredentialCustody, InvocationIdentity, PrincipalId,
        TurnJournal, TurnStart,
    };
    use aw_routing::{RoutingStrategyDefinition, RoutingTargetRef};
    use std::{path::PathBuf, sync::Arc};

    fn binding() -> SessionBinding {
        SessionBinding {
            working_directory: PathBuf::from("/fixture"),
            tool_root: PathBuf::from("/fixture"),
            system_prompt: String::new(),
            profile_hint: "main".into(),
            model_hint: "work".into(),
            destination_fingerprint: "0".repeat(64),
        }
    }
    fn target(id: &str, account: &str, model: &str) -> RoutingTargetRef {
        RoutingTargetRef {
            id: id.into(),
            account_id: account.into(),
            model: model.into(),
            destination_fingerprint: "a".repeat(64),
            description: id.into(),
        }
    }
    fn worker_strategy(mode: RoutingMode) -> RoutingStrategyDefinition {
        let mut value = strategy(mode);
        value.name = "worker-route".into();
        value.role = "worker".into();
        value
    }

    fn strategy(mode: RoutingMode) -> RoutingStrategyDefinition {
        let mut value = RoutingStrategyDefinition {
            name: "main-route".into(),
            role: "main".into(),
            mode,
            fixed_target: None,
            classifier: Some(target("judge", "router", "judge-model")),
            candidates: vec![
                target("fast", "fast", "fast-model"),
                target("deep", "deep", "deep-model"),
            ],
        };
        if mode == RoutingMode::Fixed {
            value.classifier = None;
            value.fixed_target = Some("fast".into());
        }
        value
    }
    fn sha(c: char) -> String {
        std::iter::repeat_n(c, 64).collect()
    }

    fn input(strategy: &RoutingStrategyRevisionInfo, prompt: &str) -> RoutingInput {
        RoutingInput {
            evidence: aw_routing::RoutingEvidence {
                strategy_revision_id: strategy.revision_id.clone(),
                role: strategy.definition.role.clone(),
                lineage: "main".into(),
                prompt: prompt.into(),
                candidates: aw_routing::candidate_options(&strategy.definition).unwrap(),
            },
            timeout_seconds: 30,
        }
    }

    fn identity(actor: &PrincipalId, account: &str, model: &str) -> InvocationIdentity {
        InvocationIdentity {
            actor: actor.clone(),
            account_id: account.into(),
            account_owner: AccountOwner::User(actor.clone()),
            payer: BillingOwner::User(actor.clone()),
            credential_custody: CredentialCustody::UserDevice("local".into()),
            credential_version: None,
            inference_executor: "local".into(),
            model: model.into(),
            grant_revision: 1,
        }
    }

    #[tokio::test]
    async fn delegation_root_pins_worker_revision_and_exact_classifier_attempt() {
        let temp = crate::harness_binding::tests::PrivateTemp::new();
        let store = SessionStore::open(&temp.0).unwrap();
        let actor = PrincipalId::new("internal:fixture:worker-route").unwrap();
        let (session, branch, _) = crate::harness_binding::tests::create(&store, &actor, &temp.0);
        let (_, handle) = store.activate(&actor, &session.id, &branch.id).unwrap();
        handle
            .begin(TurnStart {
                turn_id: 1,
                prompt: "delegate".into(),
                identity: identity(&actor, "main", "work"),
            })
            .await
            .unwrap();
        let worker = store
            .routing_strategy_define(&actor, worker_strategy(RoutingMode::RouteOnce))
            .unwrap();
        let main = store
            .routing_strategy_define(&actor, strategy(RoutingMode::Fixed))
            .unwrap();
        let limits = DelegationLimits {
            max_children_created: 4,
            max_active_children: 2,
            max_model_attempts: 8,
            max_depth: 2,
            deadline_seconds: 3600,
        };
        assert!(store
            .reserve_delegation_child(
                &actor,
                &session.id,
                &branch.id,
                1,
                limits,
                Some(&main.revision_id),
                1,
            )
            .is_err());
        let (root, allocation) = store
            .reserve_delegation_child(
                &actor,
                &session.id,
                &branch.id,
                1,
                limits,
                Some(&worker.revision_id),
                1,
            )
            .unwrap();
        assert_eq!(root.children_created, 1);
        assert_eq!(
            root.child_routing_revision_id.as_deref(),
            Some(worker.revision_id.as_str())
        );
        assert!(store
            .reserve_delegation_child(&actor, &session.id, &branch.id, 1, limits, None, 1,)
            .is_err());
        assert_eq!(
            store
                .delegation_root(&actor, &root.id)
                .unwrap()
                .children_created,
            1,
        );
        let request = input(&worker, "delegate");
        let admit = || {
            store
                .routing_admit_classifier(
                    &actor,
                    &worker.revision_id,
                    &session.id,
                    &branch.id,
                    "worker",
                    &request.evidence.lineage,
                    &request.digest().unwrap(),
                    &request.candidate_ids_digest().unwrap(),
                )
                .unwrap()
        };
        let route = admit();
        let judge = identity(&actor, "router", "judge-model");
        let reserve = |id: &str| {
            store.reserve_delegation_routing_attempt(&actor, &root.id, &allocation.id, id, &judge)
        };
        reserve(&route.id).unwrap();
        assert!(reserve(&admit().id).is_err());

        let journal = store
            .routing_classifier_journal(actor.clone(), &route.id)
            .unwrap();
        let delegated = journal.for_delegation(&root.id, &allocation.id, &judge);
        delegated.begin(&request, &judge).await.unwrap();
        delegated.authorize(&request, &judge).await.unwrap();
        let result = RoutingResult {
            outcome: Outcome::Completed,
            proposal: Some(aw_routing::RoutingProposal {
                candidate_id: "fast".into(),
            }),
            meta: None,
            error: None,
        };
        let settle =
            || store.finish_delegation_routing_attempt(&actor, &allocation.id, &judge, &result);
        let target = identity(&actor, "fast", "fast-model");
        let consume =
            || store.routing_consume_for_delegation(&actor, &route.id, &allocation.id, &target);
        assert!(settle().is_err());
        journal.finish(&result).await.unwrap();
        let publish = || store.routing_affinity_establish(&actor, &route.id, None);
        assert!(publish().is_err());
        assert!(consume().is_err());
        settle().unwrap();
        assert!(routing_harness_constraint_in(
            &store.connection().unwrap().transaction().unwrap(),
            &route.id,
            &session.id,
            &branch.id,
            "delegate",
            &target,
        )
        .is_err());
        publish().unwrap();
        consume().unwrap();
    }

    #[test]
    fn fixed_worker_route_consumes_once_into_child_allocation_and_selected_identity() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("unix:1000").unwrap();
        let root_identity = identity(&actor, "main", "work");
        let (session, branch) = store.create(&actor, "parent", binding()).unwrap();
        let (_, handle) = store.activate(&actor, &session.id, &branch.id).unwrap();
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(handle.begin(TurnStart {
                turn_id: 1,
                prompt: "delegate".into(),
                identity: root_identity,
            }))
            .unwrap();
        let strategy = store
            .routing_strategy_define(&actor, worker_strategy(RoutingMode::Fixed))
            .unwrap();
        let limits = DelegationLimits {
            max_children_created: 4,
            max_active_children: 2,
            max_model_attempts: 8,
            max_depth: 2,
            deadline_seconds: 3600,
        };
        let (root, allocation) = store
            .reserve_delegation_child(
                &actor,
                &session.id,
                &branch.id,
                1,
                limits,
                Some(&strategy.revision_id),
                1,
            )
            .unwrap();
        assert_eq!(
            root.child_routing_revision_id.as_deref(),
            Some(strategy.revision_id.as_str())
        );
        let route = store
            .routing_admit_resolved(
                &actor,
                &strategy.revision_id,
                &session.id,
                &branch.id,
                "worker",
                "subagents",
                &sha('a'),
                &sha('b'),
                RoutingSelectionSource::Fixed,
                "fast",
            )
            .unwrap();
        let worker = identity(&actor, "fast", "fast-model");
        let selected = store
            .routing_consume_for_delegation(&actor, &route.id, &allocation.id, &worker)
            .unwrap();
        assert_eq!(
            selected.routing_operation_id.as_deref(),
            Some(route.id.as_str())
        );
        assert_eq!(selected.routing_target_id.as_deref(), Some("fast"));
        assert_eq!(selected.routing_selection_source.as_deref(), Some("fixed"));
        assert_eq!(selected.selected_identity.as_ref(), Some(&worker));
        assert!(store
            .routing_consume_for_delegation(&actor, &route.id, &allocation.id, &worker)
            .is_err());

        let (relation, child, _) = store
            .create_subagent_session(
                &actor,
                &session.id,
                &branch.id,
                1,
                "routed child",
                &sha('c'),
                &worker,
                &root.id,
                &allocation.id,
                1,
                "off",
                None,
                SubagentMode::Foreground,
            )
            .unwrap();
        assert_eq!(relation.identity.account_id, "fast");
        assert_eq!(relation.identity.model, "fast-model");
        assert_eq!(child.binding.profile_hint, "fast");
        assert_eq!(child.binding.model_hint, "fast-model");
        assert_eq!(child.binding.destination_fingerprint, "a".repeat(64));
        let consumed = store.routing_operation(&actor, &route.id).unwrap();
        assert_eq!(consumed.working_identity.as_ref(), Some(&worker));
        assert!(consumed.consumed_at.is_some());
    }

    #[tokio::test]
    async fn working_route_receipt_is_consumed_once_and_linked_to_llm_operation() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("unix:1000").unwrap();
        let (session, branch) = store.create(&actor, "route receipt", binding()).unwrap();
        let strategy = store
            .routing_strategy_define(&actor, strategy(RoutingMode::Fixed))
            .unwrap();
        let input = input(&strategy, "hello");
        let route = store
            .routing_admit_resolved(
                &actor,
                &strategy.revision_id,
                &session.id,
                &branch.id,
                "main",
                "main",
                &input.digest().unwrap(),
                &input.candidate_ids_digest().unwrap(),
                RoutingSelectionSource::Fixed,
                "fast",
            )
            .unwrap();
        let (_, handle) = store.activate(&actor, &session.id, &branch.id).unwrap();
        let begin = |identity| {
            handle.bind_routing_operation(route.id.clone()).unwrap();
            handle.begin(TurnStart {
                turn_id: 1,
                prompt: "hello".into(),
                identity,
            })
        };
        assert!(matches!(
            begin(identity(&actor, "deep", "deep-model")).await,
            Err(Error::Denied(_))
        ));
        let working = identity(&actor, "fast", "fast-model");
        begin(working.clone()).await.unwrap();

        let consumed = store.routing_operation(&actor, &route.id).unwrap();
        assert!(consumed.consumed_at.is_some());
        assert_eq!(consumed.working_identity, Some(working.clone()));
        let mut c = store.connection().unwrap();
        let linked: String = c
            .query_row(
                "SELECT routing_operation_id FROM llm_operations WHERE routing_operation_id=?1",
                [&route.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(linked, route.id);
        let tx = c.transaction().unwrap();
        assert!(!mark_route_consumed_in(&tx, &linked, &json(&working).unwrap(), now()).unwrap());
    }

    #[tokio::test]
    async fn selected_route_receipt_blocks_harness_activation_until_original_consumption() {
        use crate::harness_binding::tests::{completed, create, definition, PrivateTemp};
        use crate::{HarnessActivationCommit, HarnessActivationStart};
        use aw_agent_core::HarnessExecutionPin;

        let temp = PrivateTemp::new();
        let actor = PrincipalId::new("internal:fixture:route-activation").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch, reference) = create(&store, &actor, &temp.0);
        let original = store
            .host_harness_prepare(&actor, &reference, "route-original", definition())
            .unwrap();
        let binding = store
            .host_harness_bind_native(
                &actor,
                &reference,
                &reference,
                original.revision.as_str(),
                &original.digest,
            )
            .unwrap();
        let pin = HarnessExecutionPin {
            revision: binding.revision.clone(),
            digest: binding.digest.clone(),
            binding_revision: binding.binding_revision,
        };
        let mut changed = definition();
        let original_route = changed.route.clone();
        changed.route.revision = "exact-v2".into();
        changed
            .components
            .iter_mut()
            .find(|binding| binding.component == original_route)
            .unwrap()
            .component = changed.route.clone();
        let candidate = store
            .host_harness_prepare(&actor, &reference, "route-successor", changed)
            .unwrap();
        let request = aw_control::ActivateHarnessRequest {
            agent_ref: aw_control::AgentRef::new(reference.clone()).unwrap(),
            revision: candidate.revision.clone(),
            expected_binding: binding.binding_revision.into(),
            boundary: aw_control::HarnessActivationBoundary::NextTurn,
        };
        let HarnessActivationStart::Prepared(staged) = store
            .host_harness_activate_prepare(&actor, &reference, "staged-route-change", &request)
            .unwrap()
        else {
            panic!("first preparation must not replay");
        };

        let fixed = store
            .routing_strategy_define(&actor, strategy(RoutingMode::Fixed))
            .unwrap();
        let input = input(&fixed, "consume the original route first");
        let (view, handle) = store.activate(&actor, &session.id, &branch.id).unwrap();
        let route = handle
            .routing_admit_resolved(&input, RoutingSelectionSource::Fixed, "fast")
            .unwrap();
        assert_eq!(route.state, "selected");
        assert!(route.consumed_at.is_none());
        assert!(store.routing_attempt(&actor, &route.id).unwrap().is_none());
        assert!(matches!(
            staged.commit(),
            Err(Error::Conflict(
                "harness activation requires original workflow and retry custody to settle"
            ))
        ));
        assert!(matches!(
            store
                .host_harness_activate_prepare(&actor, &reference, "fresh-route-change", &request,),
            Err(Error::Conflict(
                "harness activation requires original workflow and retry custody to settle"
            ))
        ));
        assert_eq!(
            store
                .host_harness_binding(&actor, &reference, &reference)
                .unwrap(),
            Some(binding)
        );
        for key in ["staged-route-change", "fresh-route-change"] {
            assert!(store
                .host_operation_get(&actor, &reference, key)
                .unwrap()
                .is_none());
        }

        let guard = handle
            .bind_routing_operation_scoped(route.id.clone())
            .unwrap();
        let start = TurnStart {
            turn_id: view.session.next_turn,
            prompt: input.evidence.prompt,
            identity: identity(&actor, "fast", "fast-model"),
        };
        handle.begin_with_harness(start.clone(), pin).await.unwrap();
        handle.finish(completed(&start)).await.unwrap();
        drop(guard);
        let consumed = store.routing_operation(&actor, &route.id).unwrap();
        assert!(consumed.consumed_at.is_some());
        assert_eq!(consumed.working_identity.as_ref(), Some(&start.identity));

        let HarnessActivationStart::Prepared(ready) = store
            .host_harness_activate_prepare(&actor, &reference, "settled-route-change", &request)
            .unwrap()
        else {
            panic!("settled original receipt permits fresh preparation");
        };
        let HarnessActivationCommit::Applied(receipt) = ready.commit().unwrap() else {
            panic!("first route change must apply");
        };
        assert_eq!(receipt.binding.revision, candidate.revision);
        assert_eq!(receipt.binding.binding_revision.get(), 2);
        assert_eq!(
            store
                .routing_operation(&actor, &route.id)
                .unwrap()
                .consumed_at,
            consumed.consumed_at
        );
    }

    #[test]
    fn route_once_affinity_is_per_user_branch_lineage_and_cas() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("unix:1000").unwrap();
        let (session, branch) = store.create(&actor, "route", binding()).unwrap();
        let strategy = store
            .routing_strategy_define(&actor, strategy(RoutingMode::RouteOnce))
            .unwrap();
        let op = store
            .routing_admit_classifier(
                &actor,
                &strategy.revision_id,
                &session.id,
                &branch.id,
                "main",
                "main",
                &sha('a'),
                &sha('b'),
            )
            .unwrap();
        {
            let c = store.connection().unwrap();
            c.execute(
                "UPDATE routing_operations SET state='selected',selected_target_id='deep' WHERE id=?1",
                [&op.id],
            )
            .unwrap();
        }
        let affinity = store
            .routing_affinity_establish(&actor, &op.id, None)
            .unwrap();
        assert_eq!(affinity.target_id, "deep");
        assert_eq!(affinity.revision, 1);
        assert!(store
            .routing_affinity_establish(&actor, &op.id, None)
            .is_err());
        let fork = store
            .fork(&actor, &session.id, "fork", &branch.head)
            .unwrap();
        assert!(store
            .routing_affinity(&actor, &session.id, &fork.id, "main", "main")
            .unwrap()
            .is_none());
    }

    #[test]
    fn strategy_list_returns_latest_owned_revisions_in_name_order() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("unix:1000").unwrap();
        let worker = store
            .routing_strategy_define(&actor, worker_strategy(RoutingMode::Fixed))
            .unwrap();
        let original = store
            .routing_strategy_define(&actor, strategy(RoutingMode::Fixed))
            .unwrap();
        let latest = store
            .routing_strategy_define(&actor, strategy(RoutingMode::RouteOnce))
            .unwrap();
        assert_eq!(latest.revision_no, 2);
        assert_eq!(
            store
                .routing_strategy_define(&actor, original.definition.clone())
                .unwrap(),
            original
        );

        let other = PrincipalId::new("unix:1001").unwrap();
        assert!(store.routing_strategies(&other).unwrap().is_empty());
        assert_eq!(store.routing_strategies(&actor).unwrap(), [latest, worker]);
        assert_eq!(
            store
                .routing_strategy(&actor, &original.name, Some("1"))
                .unwrap(),
            original
        );
    }

    #[test]
    fn session_binding_precedes_user_binding_until_disabled() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("unix:1000").unwrap();
        let (session, branch) = store.create(&actor, "route", binding()).unwrap();
        let first = store
            .routing_strategy_define(&actor, strategy(RoutingMode::Fixed))
            .unwrap();
        let user_binding = store
            .routing_bind(
                &actor,
                &first.strategy_id,
                Some(&first.revision_id),
                RoutingBindingScope::User,
                "self",
                "main",
            )
            .unwrap();
        let mut other = strategy(RoutingMode::Fixed);
        other.name = "session-route".into();
        other.fixed_target = Some("deep".into());
        let second = store.routing_strategy_define(&actor, other).unwrap();
        let bind_session = || {
            store.routing_bind(
                &actor,
                &second.strategy_id,
                Some(&second.revision_id),
                RoutingBindingScope::Session,
                &session.id,
                "main",
            )
        };
        let session_binding = bind_session().unwrap();
        assert!(matches!(bind_session(), Err(Error::Conflict(_))));
        let resolve = || {
            store
                .routing_resolve(&actor, None, None, &session.id, &branch.id, "main")
                .unwrap()
                .unwrap()
        };
        assert_eq!(resolve().strategy, second);
        let set = |caller, revision, enabled| {
            store.routing_binding_set(caller, &session_binding.id, revision, enabled, None)
        };
        let disabled = set(&actor, session_binding.revision, false).unwrap();
        assert_eq!(disabled.revision, session_binding.revision + 1);
        assert_eq!(disabled.revision_id, second.revision_id);
        let other = PrincipalId::new("unix:1001").unwrap();
        assert!(matches!(
            set(&actor, session_binding.revision, true),
            Err(Error::Conflict(_))
        ));
        assert!(matches!(
            set(&other, disabled.revision, true),
            Err(Error::Conflict(_))
        ));
        let latest = store
            .routing_strategy_define(&actor, strategy(RoutingMode::RouteOnce))
            .unwrap();
        let fallback = resolve();
        assert_eq!(fallback.strategy, first);
        assert_eq!(fallback.binding.as_ref(), Some(&user_binding));

        let listed = store.routing_bindings(&actor).unwrap();
        assert_eq!(listed.len(), 2);
        assert!(listed.contains(&disabled) && listed.contains(&user_binding));
        assert!(store.routing_bindings(&other).unwrap().is_empty());

        let updated = store
            .routing_binding_set(
                &actor,
                &user_binding.id,
                user_binding.revision,
                true,
                Some("2"),
            )
            .unwrap();
        assert_eq!(updated.revision_id, latest.revision_id);
        assert_eq!(resolve().strategy, latest);
    }

    #[test]
    fn pre_dispatch_cancel_settles_only_unstarted_classifier_operation() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("unix:1000").unwrap();
        let (session, branch) = store.create(&actor, "route cancel", binding()).unwrap();
        let strategy = store
            .routing_strategy_define(&actor, strategy(RoutingMode::RouteEachPrompt))
            .unwrap();
        let op = store
            .routing_admit_classifier(
                &actor,
                &strategy.revision_id,
                &session.id,
                &branch.id,
                "main",
                "main",
                &sha('a'),
                &sha('b'),
            )
            .unwrap();
        assert!(store
            .routing_settle_unstarted(&actor, &op.id, true, "cancelled before dispatch")
            .unwrap());
        assert_eq!(
            store.routing_operation(&actor, &op.id).unwrap().state,
            "cancelled"
        );
        assert!(store.routing_attempt(&actor, &op.id).unwrap().is_none());
        assert!(!store
            .routing_settle_unstarted(&actor, &op.id, false, "must not rewrite")
            .unwrap());
    }

    #[test]
    fn abandoned_classifier_attempt_recovers_unknown_without_replay() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("unix:1000").unwrap();
        let (session, branch) = store.create(&actor, "route recovery", binding()).unwrap();
        let strategy = store
            .routing_strategy_define(&actor, strategy(RoutingMode::RouteEachPrompt))
            .unwrap();
        let op = store
            .routing_admit_classifier(
                &actor,
                &strategy.revision_id,
                &session.id,
                &branch.id,
                "main",
                "main",
                &sha('a'),
                &sha('b'),
            )
            .unwrap();
        let identity = InvocationIdentity {
            actor: actor.clone(),
            account_id: "router".into(),
            account_owner: aw_agent_core::AccountOwner::User(actor.clone()),
            payer: aw_agent_core::BillingOwner::User(actor.clone()),
            credential_custody: aw_agent_core::CredentialCustody::UserDevice("local".into()),
            credential_version: None,
            inference_executor: "local".into(),
            model: "judge-model".into(),
            grant_revision: 1,
        };
        {
            let c = store.connection().unwrap();
            c.execute(
                "INSERT INTO local_process_incarnations(
                    process_id,store_id,store_generation,process_nonce,process_kind,os_pid,state,
                    started_at,last_seen_at,lease_expires_at,stopped_at)
                 SELECT 'dead-router',value,1,'dead-router-nonce','owner_lock',1,'stopped',1,1,NULL,2
                 FROM store_meta WHERE key='store_id'",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO routing_attempts(
                    id,operation_id,attempt_no,classifier_identity_json,state,owner_process_id,owner_store_generation,started_at)
                 VALUES('routeatt_dead',?1,1,?2,'started','dead-router',1,1)",
                params![op.id, json(&identity).unwrap()],
            )
            .unwrap();
            c.execute(
                "UPDATE routing_operations SET state='classifier_started' WHERE id=?1",
                [&op.id],
            )
            .unwrap();
        }

        store.recover().unwrap();

        let recovered = store.routing_operation(&actor, &op.id).unwrap();
        let attempt = store.routing_attempt(&actor, &op.id).unwrap().unwrap();
        assert_eq!(recovered.state, "unknown_external_effect");
        assert_eq!(attempt.state, "unknown_external_effect");
        assert!(attempt.error.unwrap().contains("no replay"));
        assert_eq!(
            store
                .connection()
                .unwrap()
                .query_row(
                    "SELECT count(*) FROM routing_attempts WHERE operation_id=?1",
                    [&op.id],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap(),
            1
        );
    }

    #[test]
    fn fixed_route_records_selection_without_classifier_attempt() {
        let store = SessionStore::in_memory().unwrap();
        let actor = PrincipalId::new("unix:1000").unwrap();
        let (session, branch) = store.create(&actor, "route", binding()).unwrap();
        let strategy = store
            .routing_strategy_define(&actor, strategy(RoutingMode::Fixed))
            .unwrap();
        let op = store
            .routing_admit_resolved(
                &actor,
                &strategy.revision_id,
                &session.id,
                &branch.id,
                "main",
                "main",
                &sha('a'),
                &sha('b'),
                RoutingSelectionSource::Fixed,
                "fast",
            )
            .unwrap();
        assert_eq!(op.state, "selected");
        assert!(store.routing_attempt(&actor, &op.id).unwrap().is_none());
    }
    struct NativeRoutingHook {
        name: &'static str,
        order: Arc<std::sync::Mutex<Vec<(&'static str, aw_agent_core::DecisionPhase)>>>,
        revoke: Option<(SessionStore, PrincipalId, Arc<std::sync::atomic::AtomicU8>)>,
    }

    impl aw_agent_core::Hook for NativeRoutingHook {
        fn name(&self) -> &str {
            self.name
        }

        fn wants_stage(&self, stage: aw_agent_core::HookStage) -> bool {
            stage == aw_agent_core::HookStage::Step
        }

        fn on_hook<'a>(
            &'a self,
            _: aw_agent_core::HookContext<'a>,
            event: aw_agent_core::HookEvent,
        ) -> aw_agent_core::HookFuture<'a> {
            Box::pin(async move {
                if let aw_agent_core::HookEvent::Step {
                    kind: aw_agent_core::DecisionKind::Routing,
                    phase,
                    ..
                } = &event
                {
                    self.order.lock().unwrap().push((self.name, *phase));
                    if let Some((store, actor, revoke)) = &self.revoke {
                        let expected = match phase {
                            aw_agent_core::DecisionPhase::Before => 1,
                            aw_agent_core::DecisionPhase::After => 2,
                        };
                        if revoke.load(std::sync::atomic::Ordering::SeqCst) == expected {
                            tokio::task::yield_now().await;
                            let c = store.connection()?;
                            let user = crate::user_for_principal(&c, actor)?.unwrap();
                            db(c.execute(
                                "UPDATE domain_memberships SET status='revoked' WHERE user_id=?1",
                                [&user],
                            ))?;
                        }
                    }
                }
                Ok(aw_agent_core::HookFlow::Next(Some(event)))
            })
        }
    }

    struct NativeRoutingProvider {
        invocations: Arc<std::sync::Mutex<Vec<InvocationContext>>>,
    }

    impl aw_agent_core::Provider for NativeRoutingProvider {
        fn stream<'a>(
            &'a self,
            _: &'a [aw_agent_core::Message],
            _: &'a str,
            _: &'a mut aw_agent_core::DeltaSink<'_>,
        ) -> aw_agent_core::CompletionFuture<'a> {
            Box::pin(async {
                Err(Error::Protocol(
                    "routing fixture requires original invocation",
                ))
            })
        }

        fn invoke<'a>(
            &'a self,
            invocation: &'a InvocationContext,
            _: &'a [aw_agent_core::Message],
            model: &'a str,
            tools: &'a [aw_agent_core::ToolSpec],
            sink: &'a mut aw_agent_core::DeltaSink<'_>,
        ) -> aw_agent_core::ModelFuture<'a> {
            Box::pin(async move {
                assert!(tools.is_empty());
                assert_eq!(model, "judge-model");
                self.invocations.lock().unwrap().push(invocation.clone());
                sink(r#"{"candidate_id":"fast"}"#)?;
                Ok(aw_agent_core::ModelReply {
                    meta: aw_agent_core::CompletionMeta {
                        finish_reason: "stop".into(),
                        usage: aw_agent_core::Usage {
                            input_tokens: Some(7),
                            output_tokens: Some(5),
                        },
                    },
                    tool_calls: vec![],
                    provider_context: None,
                })
            })
        }
    }

    #[tokio::test]
    async fn harness_routing_constraints_retain_source_and_working_identity() {
        use crate::harness_binding::{
            constraint_from_run_in,
            tests::{completed, create, definition, turn_start, PrivateTemp},
        };
        use aw_agent_core::{
            AccountDescriptor, Agent, AgentOptions, DecisionPhase, HarnessExecutionPin, Outcome,
            RoutingExecutor,
        };
        use std::sync::atomic::{AtomicU8, Ordering};

        let temp = PrivateTemp::new();
        let actor = PrincipalId::new("internal:fixture:routing-harness").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch, reference) = create(&store, &actor, &temp.0);
        let mut native_definition = definition();
        let selected_hook = aw_control::ComponentRef {
            role: aw_control::ComponentRole::Hook,
            owner: "fixture.routing".into(),
            id: "selected".into(),
            revision: "r1".into(),
            contract_version: 1,
        };
        native_definition.definition_schema = 2;
        native_definition.hooks = Some(vec![selected_hook.clone()]);
        native_definition
            .components
            .push(aw_control::ComponentBinding {
                component: selected_hook,
                dependencies: vec![],
            });
        let first = store
            .host_harness_prepare(&actor, &reference, "first", native_definition.clone())
            .unwrap();
        let pin = HarnessExecutionPin {
            revision: first.revision.as_str().into(),
            digest: first.digest,
            binding_revision: 1,
        };
        store
            .host_harness_bind_native(&actor, &reference, &reference, &pin.revision, &pin.digest)
            .unwrap();
        let first_run = {
            let (_, handle) = store.activate(&actor, &session.id, &branch.id).unwrap();
            let start = turn_start(&actor);
            handle
                .begin_with_harness(start.clone(), pin.clone())
                .await
                .unwrap();
            handle.finish(completed(&start)).await.unwrap();
            store
                .connection()
                .unwrap()
                .query_row(
                    "SELECT id FROM runs WHERE session_id=?1 AND turn_id=1",
                    [&session.id],
                    |row| row.get::<_, String>(0),
                )
                .unwrap()
        };
        let mut fixed_definition = strategy(RoutingMode::Fixed);
        fixed_definition.name = "fixed-route".into();
        let fixed = store
            .routing_strategy_define(&actor, fixed_definition)
            .unwrap();
        let classifier = store
            .routing_strategy_define(&actor, strategy(RoutingMode::RouteEachPrompt))
            .unwrap();
        let (legacy_session, legacy_branch, _) = create(&store, &actor, &temp.0);
        let historical = {
            let (_, handle) = store
                .activate(&actor, &legacy_session.id, &legacy_branch.id)
                .unwrap();
            handle
                .routing_admit_resolved(
                    &input(&fixed, "historical"),
                    RoutingSelectionSource::Fixed,
                    "fast",
                )
                .unwrap()
        };
        {
            let c = store.connection().unwrap();
            // Reconstruct schema65 with existing native run and routing receipt,
            // removing later indexes and projection storage before migration.
            crate::remove_post_v66_fixture_objects(&c);
            c.execute_batch(
                "DROP TABLE routing_harness_constraints;
                 UPDATE store_meta SET value='65' WHERE key='schema_epoch';
                 UPDATE schema_meta SET schema_epoch=65,activation_epoch=65,migration_phase='ready' WHERE singleton=1;
                 UPDATE migration_lease SET holder_client_id=NULL,current_epoch=65,target_epoch=NULL,lease_expires_at=NULL WHERE singleton=1;
                 PRAGMA user_version=65;"
            ).unwrap();
        }
        drop(store);
        let store = SessionStore::open(&temp.0).unwrap();
        {
            let c = store.connection().unwrap();
            assert_eq!(
                c.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                    .unwrap(),
                crate::LATEST_SCHEMA_VERSION
            );
            assert_eq!(
                constraint_from_run_in(&c, &first_run).unwrap(),
                HarnessConstraint::Exact(pin.clone())
            );
            assert_eq!(
                constraint_from_route_in(&c, &historical.id).unwrap(),
                HarnessConstraint::Legacy
            );
        }
        let mut future_definition = native_definition.clone();
        future_definition.name = "future".into();
        future_definition.hooks.as_mut().unwrap()[0].revision = "r2".into();
        future_definition
            .components
            .last_mut()
            .unwrap()
            .component
            .revision = "r2".into();
        let future = store
            .host_harness_prepare(&actor, &reference, "future", future_definition)
            .unwrap();
        let future_pin = HarnessExecutionPin {
            revision: future.revision.as_str().into(),
            digest: future.digest,
            binding_revision: 2,
        };
        let (view, handle) = store.activate(&actor, &session.id, &branch.id).unwrap();
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let invocations = Arc::new(std::sync::Mutex::new(Vec::new()));
        let provider = Arc::new(NativeRoutingProvider {
            invocations: invocations.clone(),
        });
        let revoke = Arc::new(AtomicU8::new(0));
        let mut native_agent = Agent::builder(provider, AgentOptions::new("router", "judge-model"))
            .account(
                AccountDescriptor::personal(
                    "router",
                    actor.clone(),
                    "local",
                    ["judge-model".into()],
                ),
                actor.clone(),
                "local",
            )
            .hook(NativeRoutingHook {
                name: "host",
                order: order.clone(),
                revoke: Some((store.clone(), actor.clone(), revoke.clone())),
            })
            .build()
            .unwrap();
        native_agent
            .load_history(view.history.clone(), Some(Arc::new(handle.clone())))
            .unwrap();
        native_agent
            .bind_execution_owner(store.agent_execution_binding(&actor, &reference).unwrap())
            .unwrap();
        native_agent
            .prepare_frozen_harness_with_hooks(
                pin.clone(),
                String::new(),
                native_definition.limits.try_into().unwrap(),
                vec![Arc::new(NativeRoutingHook {
                    name: "r1",
                    order: order.clone(),
                    revoke: None,
                })],
                Arc::new(()),
            )
            .unwrap()
            .install();
        let original_executor = native_agent.routing_executor().unwrap();
        let selected = native_agent.frozen_provider_selection().unwrap().unwrap();
        let prompt = "template[original working prompt]";
        let classifier_input = input(&classifier, prompt);
        let route = handle.routing_admit_classifier(&classifier_input).unwrap();
        let journal = store
            .routing_classifier_journal(actor.clone(), &route.id)
            .unwrap();
        let classifier_identity = identity(&actor, "router", "judge-model");
        let working = identity(&actor, "fast", "fast-model");
        let (unbound_session, unbound_branch, _) = create(&store, &actor, &temp.0);
        let (_, unbound) = store
            .activate(&actor, &unbound_session.id, &unbound_branch.id)
            .unwrap();
        let raw_input = input(&classifier, "explicit fixed executor");
        let raw_route = unbound.routing_admit_classifier(&raw_input).unwrap();
        let raw_journal = store
            .routing_classifier_journal(actor.clone(), &raw_route.id)
            .unwrap();
        let unbound_input = input(&fixed, "explicit unbound");
        let unbound_route = unbound
            .routing_admit_resolved(&unbound_input, RoutingSelectionSource::Fixed, "fast")
            .unwrap();

        #[cfg(feature = "pipelines")]
        let pipeline = {
            use aw_pipeline::{PipelineDefinition, PipelineLimits, PipelineStep};
            let definition = store
                .pipeline_define(
                    &actor,
                    PipelineDefinition {
                        name: "routing-source".into(),
                        description: String::new(),
                        limits: PipelineLimits::default(),
                        steps: vec![PipelineStep::Agent {
                            id: "work".into(),
                            role: "main".into(),
                        }],
                    },
                )
                .unwrap();
            store
                .pipeline_admit_manual(
                    &actor,
                    &definition.pipeline_id,
                    None,
                    None,
                    "routing-source",
                    "raw pipeline prompt",
                    Some(&session.id),
                    Some(&branch.id),
                )
                .unwrap()
        };
        assert!(matches!(
            store.host_harness_activate_prepare(
                &actor,
                &reference,
                "routing-must-settle-first",
                &aw_control::ActivateHarnessRequest {
                    agent_ref: aw_control::AgentRef::new(reference.clone()).unwrap(),
                    revision: future.revision.clone(),
                    expected_binding: aw_control::DecimalU64::new(1),
                    boundary: aw_control::HarnessActivationBoundary::NextTurn,
                },
            ),
            Err(Error::Conflict(_))
        ));
        {
            let c = store.connection().unwrap();
            // Fixture-only future-default mutation; no activation API is introduced.
            for (session, branch) in [
                (&session.id, &branch.id),
                (&unbound_session.id, &unbound_branch.id),
            ] {
                c.execute("UPDATE agent_state_current SET desired_harness_revision=?1,harness_binding_rev=2,rev=rev+1 WHERE session_id=?2 AND branch_id=?3",
                    params![future_pin.revision, session, branch]).unwrap();
            }
            assert_eq!(
                constraint_from_route_in(&c, &route.id).unwrap(),
                HarnessConstraint::Exact(pin.clone())
            );
            assert_eq!(
                constraint_from_route_in(&c, &unbound_route.id).unwrap(),
                HarnessConstraint::Unbound
            );
            assert!(c.execute("UPDATE routing_harness_constraints SET binding_revision=9 WHERE operation_id=?1", [&route.id]).is_err());
            assert!(c
                .execute(
                    "DELETE FROM routing_harness_constraints WHERE operation_id=?1",
                    [&unbound_route.id]
                )
                .is_err());
        }
        native_agent
            .prepare_frozen_harness_replacement_with_hooks(
                &pin,
                future_pin.clone(),
                String::new(),
                native_definition.limits.try_into().unwrap(),
                vec![Arc::new(NativeRoutingHook {
                    name: "r2",
                    order: order.clone(),
                    revoke: None,
                })],
                Arc::new(()),
            )
            .unwrap()
            .install();
        let current_executor = native_agent.routing_executor().unwrap();
        assert!(current_executor
            .execute(
                &selected,
                &classifier_input,
                &journal,
                std::future::pending(),
            )
            .await
            .is_err());
        assert!(
            order.lock().unwrap().is_empty(),
            "mismatched native scope rejects before any Hook"
        );
        assert!(invocations.lock().unwrap().is_empty());
        assert!(store.routing_attempt(&actor, &route.id).unwrap().is_none());

        #[cfg(feature = "pipelines")]
        {
            let attempt = match store.pipeline_next(&actor, &pipeline.id).unwrap() {
                crate::PipelineDirective::Agent { attempt, .. } => attempt,
                other => panic!("unexpected {other:?}"),
            };
            let effective = "template[raw pipeline prompt]";
            store
                .pipeline_note_agent_target(
                    &actor,
                    &pipeline.id,
                    &attempt.id,
                    &session.id,
                    &branch.id,
                    effective,
                )
                .unwrap();
            let guard = handle
                .bind_pipeline_attempt_scoped(&pipeline.id, &attempt.id)
                .unwrap();
            assert!(handle
                .routing_admit_resolved(
                    &input(&fixed, "raw pipeline prompt"),
                    RoutingSelectionSource::Fixed,
                    "fast"
                )
                .is_err());
            let route = handle
                .routing_admit_resolved(
                    &input(&fixed, effective),
                    RoutingSelectionSource::Fixed,
                    "fast",
                )
                .unwrap();
            assert_eq!(
                constraint_from_route_in(&store.connection().unwrap(), &route.id).unwrap(),
                HarnessConstraint::Exact(pin.clone())
            );
            drop(guard);
        }

        let mut other_actor = classifier_identity.clone();
        other_actor.actor = PrincipalId::new("internal:fixture:other-router").unwrap();
        assert!(journal
            .authorize(&classifier_input, &other_actor)
            .await
            .is_err());
        let mut changed_input = classifier_input.clone();
        changed_input.evidence.prompt = "substituted".into();
        assert!(journal
            .authorize(&changed_input, &classifier_identity)
            .await
            .is_err());
        journal
            .authorize(&classifier_input, &classifier_identity)
            .await
            .unwrap();
        let user = crate::user_for_principal(&store.connection().unwrap(), &actor)
            .unwrap()
            .unwrap();
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE domain_memberships SET status='revoked' WHERE user_id=?1",
                [&user],
            )
            .unwrap();
        assert!(journal
            .begin(&classifier_input, &classifier_identity)
            .await
            .is_err());
        assert!(store.routing_attempt(&actor, &route.id).unwrap().is_none());
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE domain_memberships SET status='active' WHERE user_id=?1",
                [&user],
            )
            .unwrap();
        let classified = original_executor
            .execute(
                &selected,
                &classifier_input,
                &journal,
                std::future::pending(),
            )
            .await
            .unwrap();
        assert_eq!(classified.outcome, Outcome::Completed);
        assert_eq!(classified.proposal.as_ref().unwrap().candidate_id, "fast");
        assert_eq!(
            *order.lock().unwrap(),
            vec![
                ("host", DecisionPhase::Before),
                ("r1", DecisionPhase::Before),
                ("host", DecisionPhase::After),
                ("r1", DecisionPhase::After),
            ]
        );
        assert_eq!(invocations.lock().unwrap()[0].identity, classifier_identity);
        assert!(matches!(
            &invocations.lock().unwrap()[0].purpose,
            InvocationPurpose::Routing { operation_id, .. } if operation_id == &route.id
        ));
        let attempt = store.routing_attempt(&actor, &route.id).unwrap().unwrap();
        let admitted = store
            .routing_harness_admission(&actor, &route.id)
            .unwrap()
            .unwrap();
        assert_eq!(admitted.attempt_id, attempt.id);
        let admitted_binding = admitted.harness.as_ref().unwrap();
        assert_eq!(admitted_binding.agent_ref, reference);
        assert_eq!(admitted_binding.revision, pin.revision);
        assert_eq!(admitted_binding.digest, pin.digest);
        assert_eq!(admitted_binding.binding_revision, pin.binding_revision);
        assert!(store
            .routing_harness_admission(&actor, &historical.id)
            .unwrap()
            .is_none());
        assert!(store
            .commit_events_after(&actor, 0, 512)
            .unwrap()
            .iter()
            .all(|event| event.kind != "routing.classifier_started"));

        assert!(
            original_executor
                .execute(&selected, &raw_input, &raw_journal, std::future::pending(),)
                .await
                .is_err(),
            "scoped execution cannot borrow another original Agent's operation"
        );
        assert_eq!(order.lock().unwrap().len(), 4);
        assert_eq!(invocations.lock().unwrap().len(), 1);
        assert!(store
            .routing_attempt(&actor, &raw_route.id)
            .unwrap()
            .is_none());

        // A deliberately independent fixed executor remains compatible. The
        // original event records honest absence of native execution proof.
        let raw = RoutingExecutor::new(Vec::new(), Duration::from_secs(1)).unwrap();
        assert_eq!(
            raw.execute(&selected, &raw_input, &raw_journal, std::future::pending(),)
                .await
                .unwrap()
                .outcome,
            Outcome::Completed
        );
        let raw_fact = store
            .routing_harness_admission(&actor, &raw_route.id)
            .unwrap()
            .unwrap();
        assert_eq!(
            raw_fact.attempt_id,
            store
                .routing_attempt(&actor, &raw_route.id)
                .unwrap()
                .unwrap()
                .id
        );
        assert!(raw_fact.harness.is_none());
        assert!(store
            .commit_events_after(&actor, 0, 512)
            .unwrap()
            .iter()
            .all(|event| event.kind != "routing.classifier_started"));

        let denied_input = input(&classifier, "native current authority");
        let denied_route = handle.routing_admit_classifier(&denied_input).unwrap();
        let denied_journal = store
            .routing_classifier_journal(actor.clone(), &denied_route.id)
            .unwrap();
        order.lock().unwrap().clear();
        revoke.store(1, Ordering::SeqCst);
        assert!(current_executor
            .execute(
                &selected,
                &denied_input,
                &denied_journal,
                std::future::pending(),
            )
            .await
            .is_err());
        assert_eq!(*order.lock().unwrap(), [("host", DecisionPhase::Before)]);
        assert_eq!(invocations.lock().unwrap().len(), 2);
        assert!(store
            .routing_attempt(&actor, &denied_route.id)
            .unwrap()
            .is_none());
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE domain_memberships SET status='active' WHERE user_id=?1",
                [&user],
            )
            .unwrap();
        order.lock().unwrap().clear();
        revoke.store(2, Ordering::SeqCst);
        let withheld = current_executor
            .execute(
                &selected,
                &denied_input,
                &denied_journal,
                std::future::pending(),
            )
            .await
            .unwrap();
        assert_eq!(
            *order.lock().unwrap(),
            [
                ("host", DecisionPhase::Before),
                ("r2", DecisionPhase::Before),
                ("host", DecisionPhase::After)
            ]
        );
        assert_eq!(withheld.outcome, Outcome::Failed);
        assert!(withheld.proposal.is_none());
        assert_eq!(withheld.meta.as_ref().unwrap().usage.input_tokens, Some(7));
        assert_eq!(withheld.meta.as_ref().unwrap().usage.output_tokens, Some(5));
        assert!(
            store
                .routing_harness_admission(&actor, &denied_route.id)
                .is_err(),
            "current source authority gates private admission disclosure"
        );
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE domain_memberships SET status='active' WHERE user_id=?1",
                [&user],
            )
            .unwrap();
        revoke.store(0, Ordering::SeqCst);
        let paid = store
            .routing_attempt(&actor, &denied_route.id)
            .unwrap()
            .unwrap();
        assert_eq!(paid.state, "failed");
        assert_eq!(paid.metadata, withheld.meta);
        assert!(paid.selected_target_id.is_none());
        let paid_admission = store
            .routing_harness_admission(&actor, &denied_route.id)
            .unwrap()
            .unwrap();
        assert_eq!(paid_admission.attempt_id, paid.id);
        assert_eq!(
            paid_admission.harness.unwrap().revision,
            future_pin.revision
        );
        assert!(current_executor
            .execute(
                &selected,
                &denied_input,
                &denied_journal,
                std::future::pending(),
            )
            .await
            .is_err());
        assert_eq!(
            invocations.lock().unwrap().len(),
            3,
            "failed release does not dispatch again"
        );

        let guard = handle
            .bind_routing_operation_scoped(route.id.clone())
            .unwrap();
        assert!(handle
            .validate_harness(&working, prompt, None)
            .await
            .is_err());
        assert!(handle
            .validate_harness(&working, prompt, Some(&future_pin))
            .await
            .is_err());
        assert!(handle
            .validate_harness(&working, "substituted", Some(&pin))
            .await
            .is_err());
        handle
            .validate_harness(&working, prompt, Some(&pin))
            .await
            .unwrap();
        let start = TurnStart {
            turn_id: view.session.next_turn,
            prompt: prompt.into(),
            identity: working.clone(),
        };
        handle
            .begin_with_harness(start.clone(), pin.clone())
            .await
            .unwrap();
        let mut failed = completed(&start);
        failed.outcome = Outcome::Failed;
        failed.answer.clear();
        failed.error = Some("fixture stopped before provider dispatch".into());
        handle.finish(failed).await.unwrap();
        drop(guard);
        let operation: String = store
            .connection()
            .unwrap()
            .query_row(
                "SELECT operation_id FROM runs WHERE session_id=?1 AND turn_id=?2",
                params![session.id, start.turn_id],
                |row| row.get(0),
            )
            .unwrap();
        let original = store.authorize_retry(&actor, &operation).unwrap();
        assert_eq!(
            original.routing_operation_id.as_deref(),
            Some(route.id.as_str())
        );
        let fork = store
            .fork(
                &actor,
                &session.id,
                "retained-route-retry",
                &original.origin_head,
            )
            .unwrap();
        let (retry_view, retry) = store.activate(&actor, &session.id, &fork.id).unwrap();
        let retry_guard = retry
            .bind_retry_operation_scoped(operation.clone())
            .unwrap();
        assert!(retry.routing_admit_classifier(&classifier_input).is_err());
        retry
            .validate_harness(&working, prompt, Some(&pin))
            .await
            .unwrap();
        let retry_start = TurnStart {
            turn_id: retry_view.session.next_turn,
            ..start.clone()
        };
        retry
            .begin_with_harness(retry_start.clone(), pin.clone())
            .await
            .unwrap();
        retry.finish(completed(&retry_start)).await.unwrap();
        drop(retry_guard);
        {
            let c = store.connection().unwrap();
            let mut statement = c
                .prepare("SELECT id FROM runs WHERE operation_id=?1 ORDER BY attempt_no")
                .unwrap();
            let runs = statement
                .query_map([&operation], |row| row.get::<_, String>(0))
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap();
            assert_eq!(runs.len(), 2);
            for run in runs {
                assert_eq!(
                    constraint_from_run_in(&c, &run).unwrap(),
                    HarnessConstraint::Exact(pin.clone())
                );
            }
        }
        let guard = unbound
            .bind_routing_operation_scoped(unbound_route.id.clone())
            .unwrap();
        unbound
            .validate_harness(&working, &unbound_input.evidence.prompt, None)
            .await
            .unwrap();
        assert!(unbound
            .validate_harness(&working, &unbound_input.evidence.prompt, Some(&future_pin))
            .await
            .is_err());
        let unbound_start = TurnStart {
            turn_id: 1,
            prompt: unbound_input.evidence.prompt.clone(),
            identity: working,
        };
        unbound.begin(unbound_start.clone()).await.unwrap();
        unbound.finish(completed(&unbound_start)).await.unwrap();
        drop(guard);
        let reader = &other_actor.actor;
        store
            .grant(&actor, &session.id, reader, Some(false))
            .unwrap();
        assert!(store.tree(reader, &session.id).is_ok());
        assert!(store.routing_harness_admission(reader, &route.id).is_err());
        assert!(store
            .commit_events_after(reader, 0, 512)
            .unwrap()
            .iter()
            .all(|event| event.kind != "routing.classifier_started"));
        store.grant(&actor, &session.id, reader, None).unwrap();
        drop((journal, raw_journal, denied_journal, handle, unbound, retry));
        drop((native_agent, original_executor, current_executor));
        drop(store);
        let reopened = SessionStore::open(&temp.0).unwrap();
        let c = reopened.connection().unwrap();
        assert_eq!(
            constraint_from_route_in(&c, &historical.id).unwrap(),
            HarnessConstraint::Legacy
        );
        assert_eq!(
            constraint_from_route_in(&c, &unbound_route.id).unwrap(),
            HarnessConstraint::Unbound
        );
        assert_eq!(
            constraint_from_route_in(&c, &route.id).unwrap(),
            HarnessConstraint::Exact(pin)
        );
        let consumed = operation_row(&c, &route.id).unwrap();
        assert!(consumed.consumed_at.is_some());
        assert_eq!(
            attempt_row(&c, &route.id).unwrap().unwrap().state,
            "completed"
        );
        drop(c);
        assert_eq!(
            reopened
                .routing_harness_admission(&actor, &route.id)
                .unwrap(),
            Some(admitted)
        );
        assert_eq!(
            invocations.lock().unwrap().len(),
            3,
            "inspection/restart never replays paid work"
        );
    }
}
