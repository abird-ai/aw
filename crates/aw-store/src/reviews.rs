use super::*;
use aw_agent_core::{
    HarnessExecutionScope, InvocationContext, InvocationIdentity, InvocationPurpose,
    ProviderSelection, ReviewExecutor, ReviewInput, ReviewJournal, ReviewResult,
};
use aw_pipeline::{
    review_verdict_sha256, text_sha256, ReviewDecision, ReviewSourceKind, ReviewVerdict,
};
use aw_routing::{target as routing_target, RoutingMode, RoutingStrategyDefinition};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewOperationInfo {
    pub id: String,
    pub root_id: String,
    pub parent_session_id: String,
    pub parent_branch_id: String,
    pub parent_turn_id: u64,
    pub source_kind: ReviewSourceKind,
    pub source_id: String,
    pub source_sha256: String,
    pub strategy_revision_id: String,
    pub parent_identity: InvocationIdentity,
    pub guardian_identity: InvocationIdentity,
    pub input_sha256: String,
    pub policy_sha256: String,
    pub policy: String,
    pub objective_sha256: String,
    pub state: String,
    pub verdict_sha256: Option<String>,
    pub verdict: Option<ReviewVerdict>,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub settled_at: Option<i64>,
    pub error: Option<String>,
}

/// Actual guardian admission, distinct from its parent Turn's source provenance.
/// `harness: None` records explicit fixed-host Hook execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewHarnessAdmission {
    pub parent_run_id: String,
    pub ordinal: u32,
    pub harness: Option<HarnessBinding>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewApprovalInfo {
    pub review_operation_id: String,
    pub state: String,
    pub requested_by_user_id: String,
    pub decided_by_user_id: Option<String>,
    pub created_at: i64,
    pub decided_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewReleaseInfo {
    pub review_operation_id: String,
    pub source_sha256: String,
    pub basis: String,
    pub released_by_user_id: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewStatusInfo {
    pub operation: ReviewOperationInfo,
    pub approval: Option<ReviewApprovalInfo>,
    pub release: Option<ReviewReleaseInfo>,
}

/// Bounded metadata for a decision still awaiting its requesting user.
#[derive(Clone, Debug)]
pub struct PendingReviewApproval {
    pub review_id: String,
    pub turn_id: u64,
    pub evidence_sha256: String,
    pub verdict: ReviewVerdict,
    pub requested_at: i64,
}

pub const MAX_PENDING_REVIEW_APPROVALS: usize = 32;

#[derive(Clone, Debug)]
pub struct ReleasedReviewEvidence {
    pub operation: ReviewOperationInfo,
    pub release: ReviewReleaseInfo,
    pub evidence: String,
}

/// Select an original joined result and the host's guardian policy for this admission.
pub struct JoinedReviewRequest<'a> {
    pub source_kind: ReviewSourceKind,
    pub source_id: &'a str,
    pub source_sha256: &'a str,
    pub strategy_revision_id: &'a str,
    pub objective: &'a str,
    pub policy: &'a str,
    pub timeout_seconds: u64,
}

/// Native guardian admission. Only the authorized executor receives the reconstructed input.
pub struct PreparedJoinedReview {
    store: SessionStore,
    operation: ReviewOperationInfo,
    input: ReviewInput,
}

impl PreparedJoinedReview {
    /// Durable state observed at admission or replay. Use review_status for a fresh observation.
    pub fn operation(&self) -> &ReviewOperationInfo {
        &self.operation
    }

    /// Dispatch an admitted operation through the original review journal. A pinned parent
    /// requires its matching native executor. The parent releases reviewed evidence separately.
    pub async fn execute(
        self,
        executor: &ReviewExecutor,
        guardian: &ProviderSelection,
        cancel: impl std::future::Future<Output = ()> + Send,
    ) -> Result<ReviewResult> {
        if guardian.identity() != &self.operation.guardian_identity {
            return Err(Error::Denied(
                "guardian selection differs from admitted review",
            ));
        }
        let mut journal = self
            .store
            .review_journal(guardian.identity().actor.clone(), &self.operation.id)?;
        journal.require_parent_harness = true;
        executor
            .execute(guardian, &self.input, &journal, cancel)
            .await
    }
}

struct ReviewSource {
    root_id: String,
    joined_text: String,
    joined_sha256: String,
}

fn bounded_error(value: Option<&str>) -> Option<String> {
    value.map(|value| value.chars().take(4096).collect())
}

fn review_kind(value: &str) -> Result<ReviewSourceKind> {
    match value {
        "team" => Ok(ReviewSourceKind::Team),
        "planner" => Ok(ReviewSourceKind::Planner),
        _ => Err(Error::Storage("stored review source kind is invalid")),
    }
}

fn review_operation_row(c: &Connection, id: &str) -> Result<ReviewOperationInfo> {
    let row: Option<(
        String,
        String,
        String,
        u64,
        String,
        String,
        String,
        String,
        String,
        String,
        String,
        String,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        i64,
        Option<i64>,
        Option<i64>,
        Option<String>,
    )> = db(c
        .query_row(
            "SELECT root_id,parent_session_id,parent_branch_id,parent_turn_id,
                    source_kind,source_id,source_sha256,strategy_revision_id,
                    parent_identity_json,guardian_identity_json,input_sha256,policy_sha256,policy_text,
                    objective_sha256,state,verdict_sha256,verdict_json,
                    created_at,started_at,settled_at,error
             FROM review_operations WHERE id=?1",
            [id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                    r.get(11)?,
                    r.get(12)?,
                    r.get(13)?,
                    r.get(14)?,
                    r.get(15)?,
                    r.get(16)?,
                    r.get(17)?,
                    r.get(18)?,
                    r.get(19)?,
                    r.get(20)?,
                ))
            },
        )
        .optional())?;
    let Some((
        root_id,
        parent_session_id,
        parent_branch_id,
        parent_turn_id,
        source_kind,
        source_id,
        source_sha256,
        strategy_revision_id,
        parent_identity_json,
        guardian_identity_json,
        input_sha256,
        policy_sha256,
        policy,
        objective_sha256,
        state,
        verdict_sha256,
        verdict_json,
        created_at,
        started_at,
        settled_at,
        error,
    )) = row
    else {
        return Err(Error::Denied("review operation unavailable"));
    };
    Ok(ReviewOperationInfo {
        id: id.to_owned(),
        root_id,
        parent_session_id,
        parent_branch_id,
        parent_turn_id,
        source_kind: review_kind(&source_kind)?,
        source_id,
        source_sha256,
        strategy_revision_id,
        parent_identity: decode(&parent_identity_json)?,
        guardian_identity: decode(&guardian_identity_json)?,
        input_sha256,
        policy_sha256,
        policy,
        objective_sha256,
        state,
        verdict_sha256,
        verdict: verdict_json
            .as_deref()
            .map(decode::<ReviewVerdict>)
            .transpose()?,
        created_at,
        started_at,
        settled_at,
        error,
    })
}

fn review_approval_row(c: &Connection, id: &str) -> Result<Option<ReviewApprovalInfo>> {
    let row: Option<(String, String, Option<String>, i64, Option<i64>)> = db(c
        .query_row(
            "SELECT state,requested_by_user_id,decided_by_user_id,created_at,decided_at
             FROM review_human_approvals WHERE review_operation_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional())?;
    Ok(row.map(
        |(state, requested_by_user_id, decided_by_user_id, created_at, decided_at)| {
            ReviewApprovalInfo {
                review_operation_id: id.to_owned(),
                state,
                requested_by_user_id,
                decided_by_user_id,
                created_at,
                decided_at,
            }
        },
    ))
}

fn review_release_row(c: &Connection, id: &str) -> Result<Option<ReviewReleaseInfo>> {
    let row: Option<(String, String, String, i64)> = db(c
        .query_row(
            "SELECT source_sha256,basis,released_by_user_id,created_at
             FROM review_release_receipts WHERE review_operation_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional())?;
    Ok(row.map(
        |(source_sha256, basis, released_by_user_id, created_at)| ReviewReleaseInfo {
            review_operation_id: id.to_owned(),
            source_sha256,
            basis,
            released_by_user_id,
            created_at,
        },
    ))
}

fn review_source_in(
    c: &Connection,
    actor: &PrincipalId,
    guardian_account: Option<&str>,
    kind: ReviewSourceKind,
    source_id: &str,
    (session, branch, turn): (&str, &str, u64),
) -> Result<ReviewSource> {
    match kind {
        ReviewSourceKind::Team => {
            let state: Option<String> = db(c
                .query_row(
                    "SELECT state FROM team_runs WHERE id=?1 AND parent_session_id=?2
                     AND parent_branch_id=?3 AND parent_turn_id=?4",
                    params![source_id, session, branch, turn],
                    |r| r.get(0),
                )
                .optional())?;
            let Some(state) = state else {
                return Err(Error::Denied("team review source unavailable"));
            };
            if state != "joined" {
                return Err(Error::Conflict("team review source is not joined"));
            }
            let root_id: Option<String> = db(c
                .query_row(
                    "SELECT id FROM delegation_roots
                     WHERE root_session_id=?1 AND root_branch_id=?2 AND root_turn_id=?3",
                    params![session, branch, turn],
                    |r| r.get(0),
                )
                .optional())?;
            let root_id = root_id.ok_or(Error::Storage(
                "joined team review source lost its delegation root",
            ))?;
            let receipt =
                SessionStore::reconstruct_team_join_in(c, actor, guardian_account, source_id)?;
            Ok(ReviewSource {
                root_id,
                joined_text: receipt.joined_text,
                joined_sha256: receipt.joined_sha256,
            })
        }
        ReviewSourceKind::Planner => {
            let row: Option<(String, String)> = db(c
                .query_row(
                    "SELECT root_id,state FROM planner_operations WHERE id=?1 AND parent_session_id=?2
                     AND parent_branch_id=?3 AND parent_turn_id=?4",
                    params![source_id, session, branch, turn],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional())?;
            let Some((root_id, state)) = row else {
                return Err(Error::Denied("planner review source unavailable"));
            };
            if state != "joined" {
                return Err(Error::Conflict("planner review source is not joined"));
            }
            let receipt =
                SessionStore::reconstruct_planner_join_in(c, actor, guardian_account, source_id)?;
            Ok(ReviewSource {
                root_id,
                joined_text: receipt.joined_text,
                joined_sha256: receipt.joined_sha256,
            })
        }
    }
}

fn validate_guardian_strategy(
    c: &Connection,
    owner_user_id: &str,
    revision_id: &str,
    identity: &InvocationIdentity,
) -> Result<RoutingStrategyDefinition> {
    let row: Option<(String, String, String)> = db(c
        .query_row(
            "SELECT r.definition_json,r.created_by_user_id,s.owner_user_id
             FROM routing_strategy_revisions r
             JOIN routing_strategies s ON s.id=r.strategy_id
             WHERE r.revision_id=?1 AND s.status='active'",
            [revision_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional())?;
    let Some((body, creator, owner)) = row else {
        return Err(Error::Denied("guardian routing revision unavailable"));
    };
    if creator != owner_user_id || owner != owner_user_id {
        return Err(Error::Denied(
            "guardian routing revision belongs to another owner",
        ));
    }
    let definition: RoutingStrategyDefinition = decode(&body)?;
    aw_routing::validate_strategy(&definition).map_err(|error| Error::Config(error.to_string()))?;
    if definition.role != "guardian" || definition.mode != RoutingMode::Fixed {
        return Err(Error::Denied(
            "Phase 50 guardian strategy must be fixed with role=guardian",
        ));
    }
    let target_id = definition
        .fixed_target
        .as_deref()
        .ok_or(Error::Storage("fixed guardian strategy lost target"))?;
    let target =
        routing_target(&definition, target_id).map_err(|error| Error::Config(error.to_string()))?;
    if target.account_id != identity.account_id || target.model != identity.model {
        return Err(Error::Denied(
            "guardian working identity differs from fixed guardian target",
        ));
    }
    Ok(definition)
}

impl SessionStore {
    /// Recover the joined result inside its original parent's admission transaction.
    pub fn review_admit_joined(
        &self,
        actor: &PrincipalId,
        parent_session: &str,
        parent_branch: &str,
        parent_turn_id: u64,
        parent_identity: &InvocationIdentity,
        request: JoinedReviewRequest<'_>,
        guardian: &InvocationIdentity,
    ) -> Result<PreparedJoinedReview> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let parent = (parent_session, parent_branch, parent_turn_id);
        let source = self.join_for_admission(
            &tx,
            actor,
            parent,
            parent_identity,
            guardian,
            request.source_kind,
            request.source_id,
            request.source_sha256,
        )?;
        let input = ReviewInput {
            strategy_revision_id: request.strategy_revision_id.into(),
            evidence: aw_pipeline::ReviewEvidence {
                source_kind: request.source_kind,
                source_sha256: source.joined_sha256,
                evidence: source.joined_text,
                objective: request.objective.into(),
                policy: request.policy.into(),
            },
            timeout_seconds: request.timeout_seconds,
        };
        input.validate()?;
        let operation = Self::record_review_in(
            tx,
            parent,
            &source.root_id,
            request.source_id,
            parent_identity,
            &input,
            guardian,
        )?;
        Ok(PreparedJoinedReview {
            store: self.clone(),
            operation,
            input,
        })
    }

    pub fn review_admit(
        &self,
        actor: &PrincipalId,
        parent_session: &str,
        parent_branch: &str,
        parent_turn_id: u64,
        source_id: &str,
        parent_identity: &InvocationIdentity,
        input: &ReviewInput,
        identity: &InvocationIdentity,
    ) -> Result<ReviewOperationInfo> {
        input.validate()?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let parent = (parent_session, parent_branch, parent_turn_id);
        let source = self.join_for_admission(
            &tx,
            actor,
            parent,
            parent_identity,
            identity,
            input.evidence.source_kind,
            source_id,
            &input.evidence.source_sha256,
        )?;
        if source.joined_text != input.evidence.evidence {
            return Err(Error::Conflict(
                "guardian review evidence differs from the exact durable source join",
            ));
        }
        Self::record_review_in(
            tx,
            parent,
            &source.root_id,
            source_id,
            parent_identity,
            input,
            identity,
        )
    }

    fn join_for_admission(
        &self,
        c: &Connection,
        actor: &PrincipalId,
        parent: (&str, &str, u64),
        parent_identity: &InvocationIdentity,
        guardian: &InvocationIdentity,
        kind: ReviewSourceKind,
        source_id: &str,
        expected_digest: &str,
    ) -> Result<ReviewSource> {
        if guardian.actor != *actor || parent_identity.actor != *actor {
            return Err(Error::Denied("guardian/parent actor changed"));
        }
        let (_, branch) =
            crate::subagents::require_active_parent_turn(c, actor, parent.0, parent.1, parent.2)?;
        let run = branch
            .active_run
            .as_deref()
            .ok_or(Error::Conflict("guardian parent is no longer running"))?;
        self.verify_review_parent(c, run, parent.0, parent_identity)?;
        let source = review_source_in(
            c,
            actor,
            Some(&guardian.account_id),
            kind,
            source_id,
            parent,
        )?;
        if source.joined_sha256 != expected_digest {
            return Err(Error::Conflict(
                "guardian review evidence differs from the exact durable source join",
            ));
        }
        Ok(source)
    }

    // A direct-mode peer may continue the original live Turn. Check the writer and
    // Process that admitted that Turn, even when the peer's own lease is current.
    fn verify_review_parent(
        &self,
        c: &Connection,
        run: &str,
        session: &str,
        expected: &InvocationIdentity,
    ) -> Result<()> {
        let (identity, writer, owner, generation): (String, u64, Option<String>, Option<u64>) =
            db(c.query_row(
                "SELECT identity_json,produced_from_writer_epoch,owner_process_id,owner_store_generation
                 FROM runs WHERE id=?1 AND status='running'",
                [run],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            ))?;
        if decode::<InvocationIdentity>(&identity)? != *expected {
            return Err(Error::Denied(
                "guardian parent identity differs from its admitted Turn",
            ));
        }
        crate::workspace_writer::verify_writer_epoch_for_session(c, session, writer)?;
        match (owner, generation) {
            (Some(process_id), Some(store_generation)) => coordination::validate_process(
                c,
                &coordination::ProcessIdentity {
                    process_id,
                    store_generation,
                    heartbeat_ttl_micros: None,
                },
            ),
            (None, None) if self.inner.mode == StoreMode::InMemory => Ok(()),
            _ => Err(Error::Denied("guardian parent has no live Store Process")),
        }
    }

    fn record_review_in(
        tx: rusqlite::Transaction<'_>,
        (parent_session, parent_branch, parent_turn_id): (&str, &str, u64),
        root_id: &str,
        source_id: &str,
        parent_identity: &InvocationIdentity,
        input: &ReviewInput,
        identity: &InvocationIdentity,
    ) -> Result<ReviewOperationInfo> {
        let user = ensure_user_for_principal(&tx, &parent_identity.actor)?;
        let _ = validate_guardian_strategy(&tx, &user, &input.strategy_revision_id, identity)?;
        let root = crate::subagents::delegation_root_row(&tx, root_id)?;
        if root.state != "active" || now() >= root.deadline_at {
            return Err(Error::Limit("delegation root deadline is exhausted"));
        }
        match root.guardian_routing_revision_id.as_deref() {
            Some(revision) if revision != input.strategy_revision_id => {
                return Err(Error::Conflict(
                    "guardian routing revision changed inside the delegation root",
                ));
            }
            None => {
                db(tx.execute(
                    "UPDATE delegation_roots
                     SET guardian_routing_revision_id=?1,updated_at=?2
                     WHERE id=?3 AND guardian_routing_revision_id IS NULL",
                    params![input.strategy_revision_id, now(), root_id],
                ))?;
            }
            _ => {}
        }

        let existing: Option<String> = db(tx
            .query_row(
                "SELECT id FROM review_operations WHERE source_kind=?1 AND source_id=?2",
                params![input.evidence.source_kind.as_str(), source_id],
                |r| r.get(0),
            )
            .optional())?;
        if let Some(existing) = existing {
            let op = review_operation_row(&tx, &existing)?;
            if op.strategy_revision_id != input.strategy_revision_id
                || op.parent_identity != *parent_identity
                || op.guardian_identity != *identity
                || op.input_sha256 != input.digest()?
                || op.parent_session_id != parent_session
                || op.parent_branch_id != parent_branch
                || op.parent_turn_id != parent_turn_id
            {
                return Err(Error::Conflict(
                    "review source already has a different durable guardian admission",
                ));
            }
            db(tx.commit())?;
            return Ok(op);
        }

        let review_id = id("review")?;
        let at = now();
        db(tx.execute(
            "INSERT INTO review_operations(
                id,root_id,actor_user_id,parent_session_id,parent_branch_id,parent_turn_id,
                source_kind,source_id,source_sha256,strategy_revision_id,parent_identity_json,
                guardian_identity_json,input_sha256,policy_sha256,policy_text,objective_sha256,state,created_at
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,'admitted',?17)",
            params![
                review_id,
                root_id,
                user,
                parent_session,
                parent_branch,
                parent_turn_id,
                input.evidence.source_kind.as_str(),
                source_id,
                input.evidence.source_sha256,
                input.strategy_revision_id,
                json(parent_identity)?,
                json(identity)?,
                input.digest()?,
                text_sha256(&input.evidence.policy),
                input.evidence.policy,
                text_sha256(&input.evidence.objective),
                at,
            ],
        ))?;
        let out = review_operation_row(&tx, &review_id)?;
        db(tx.commit())?;
        Ok(out)
    }

    pub fn review_journal(
        &self,
        actor: PrincipalId,
        review_id: &str,
    ) -> Result<ReviewJournalHandle> {
        let c = self.connection()?;
        let op = review_operation_row(&c, review_id)?;
        if op.guardian_identity.actor != actor || op.state != "admitted" {
            return Err(Error::Conflict(
                "review operation is not awaiting a guardian attempt",
            ));
        }
        Ok(ReviewJournalHandle {
            store: self.clone(),
            actor,
            review_id: review_id.to_owned(),
            require_parent_harness: false,
        })
    }

    pub fn review_settle_unstarted(
        &self,
        actor: &PrincipalId,
        review_id: &str,
        cancelled: bool,
        error: &str,
    ) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let op = review_operation_row(&tx, review_id)?;
        let user = ensure_user_for_principal(&tx, actor)?;
        if op.guardian_identity.actor != *actor
            || !principal_is_session_owner(&tx, &op.parent_session_id, actor)?
        {
            return Err(Error::Denied("review operation belongs to another owner"));
        }
        let state = if cancelled { "cancelled" } else { "failed" };
        let changed = db(tx.execute(
            "UPDATE review_operations SET state=?1,error=?2,settled_at=?3
             WHERE id=?4 AND actor_user_id=?5 AND state='admitted'",
            params![state, bounded_error(Some(error)), now(), review_id, user],
        ))?;
        if changed == 0 && op.state != state {
            return Err(Error::Conflict(
                "review operation already entered guardian provider intent",
            ));
        }
        db(tx.commit())?;
        Ok(())
    }

    pub fn review_operation(
        &self,
        actor: &PrincipalId,
        review_id: &str,
    ) -> Result<ReviewOperationInfo> {
        let c = self.connection()?;
        let op = review_operation_row(&c, review_id)?;
        if !principal_is_session_owner(&c, &op.parent_session_id, actor)? {
            return Err(Error::Denied("review operation belongs to another owner"));
        }
        Ok(op)
    }

    /// Inspect private execution evidence through its original owners. Missing
    /// evidence remains uncaptured; it is never inferred from parent provenance.
    pub fn review_harness_admission(
        &self,
        actor: &PrincipalId,
        review_id: &str,
    ) -> Result<Option<ReviewHarnessAdmission>> {
        let mut c = self.connection()?;
        let tx = db(c.transaction())?;
        let user =
            user_for_principal(&tx, actor)?.ok_or(Error::Denied("review operation unavailable"))?;
        let owner: Option<String> = db(tx
            .query_row(
                "SELECT actor_user_id FROM review_operations WHERE id=?1",
                [review_id],
                |row| row.get(0),
            )
            .optional())?;
        if owner.as_deref() != Some(user.as_str()) {
            return Err(Error::Denied("review operation unavailable"));
        }
        let op = review_operation_row(&tx, review_id)?;
        authorize(&tx, &op.parent_session_id, actor, false)?;
        let (store, payload) = {
            let mut query = db(tx.prepare_cached(
                "SELECT store_id,payload_json FROM commit_log
                 WHERE entity_type='review_operation' AND entity_id=?1
                   AND kind='review.started' LIMIT 2",
            ))?;
            let mut rows = db(query.query([review_id]))?;
            let Some(row) = db(rows.next())? else {
                return Ok(None);
            };
            let store: String = db(row.get(0))?;
            let payload: String = db(row.get(1))?;
            if db(rows.next())?.is_some() {
                return Err(Error::Storage("duplicate review native admission fact"));
            }
            (store, payload)
        };
        if store != crate::store_scope::StoreId::load(&tx)?.as_str() {
            return Err(Error::Conflict("review admission belongs to another Store"));
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct AdmissionFact {
            schema: u32,
            sync_scope: String,
            operation_id: String,
            root_id: String,
            parent_run_id: String,
            session_id: String,
            branch_id: String,
            turn_id: u64,
            ordinal: u32,
            agent_ref: Option<String>,
            native_harness: Option<aw_agent_core::HarnessExecutionPin>,
        }
        let payload: serde_json::Value = decode(&payload)?;
        if payload.get("native_harness").is_none() {
            return Err(Error::Storage("review admission lacks execution selection"));
        }
        let fact: AdmissionFact = serde_json::from_value(payload)
            .map_err(|_| Error::Storage("invalid review native admission fact"))?;
        let root = crate::subagents::delegation_root_row(&tx, &op.root_id)?;
        if fact.schema != 1
            || fact.sync_scope != "local"
            || fact.operation_id != op.id
            || fact.root_id != op.root_id
            || fact.session_id != op.parent_session_id
            || fact.branch_id != op.parent_branch_id
            || fact.turn_id != op.parent_turn_id
            || fact.ordinal == 0
            || fact.ordinal > root.model_attempts_started
            || op.started_at.is_none()
        {
            return Err(Error::Storage(
                "review admission differs from original operation",
            ));
        }
        let original_run: bool = db(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM runs
             WHERE id=?1 AND session_id=?2 AND branch_id=?3 AND turn_id=?4)",
            params![
                fact.parent_run_id,
                op.parent_session_id,
                op.parent_branch_id,
                op.parent_turn_id
            ],
            |row| row.get(0),
        ))?;
        if !original_run {
            return Err(Error::Storage(
                "review admission lost its original parent Turn",
            ));
        }
        let harness = match fact.native_harness {
            Some(pin) => {
                let constraint =
                    crate::harness_binding::constraint_from_run_in(&tx, &fact.parent_run_id)?;
                let binding = crate::harness_binding::validate_constraint_in(
                    &tx,
                    actor,
                    &op.parent_session_id,
                    &op.parent_branch_id,
                    &constraint,
                    Some(&pin),
                )?
                .ok_or(Error::Storage(
                    "review native admission has no exact binding",
                ))?;
                if fact.agent_ref.as_deref() != Some(binding.agent_ref.as_str()) {
                    return Err(Error::Storage("review admission Agent identity changed"));
                }
                Some(binding)
            }
            None if fact.agent_ref.is_none() => None,
            None => return Err(Error::Storage("fixed review admission has a native Agent")),
        };
        db(tx.commit())?;
        Ok(Some(ReviewHarnessAdmission {
            parent_run_id: fact.parent_run_id,
            ordinal: fact.ordinal,
            harness,
        }))
    }

    pub fn reviews(&self, actor: &PrincipalId) -> Result<Vec<ReviewStatusInfo>> {
        let c = self.connection()?;
        let user = ensure_user_for_principal(&c, actor)?;
        let mut q = db(c.prepare(
            "SELECT id FROM review_operations
             WHERE actor_user_id=?1 ORDER BY created_at DESC,id DESC LIMIT 1024",
        ))?;
        let rows = db(q.query_map([user], |r| r.get::<_, String>(0)))?;
        let ids = db(rows.collect::<rusqlite::Result<Vec<_>>>())?;
        ids.into_iter()
            .map(|id| {
                let operation = review_operation_row(&c, &id)?;
                Ok(ReviewStatusInfo {
                    approval: review_approval_row(&c, &id)?,
                    release: review_release_row(&c, &id)?,
                    operation,
                })
            })
            .collect()
    }

    /// Pending human decisions in one canonical branch, under its current disclosure authority.
    /// Newer reviews on other branches or already decided reviews do not consume the bound.
    pub fn pending_review_approvals(
        &self,
        actor: &PrincipalId,
        session: &str,
        branch: &str,
    ) -> Result<Vec<PendingReviewApproval>> {
        let mut connection = self.connection()?;
        let tx = db(connection.transaction())?;
        context::authorize_tree(&tx, session, actor)?;
        if branch_in(&tx, session, branch)?.id != branch {
            return Err(Error::Denied(
                "review approval list requires canonical owner-owned Session branch",
            ));
        }
        let user = user_for_principal(&tx, actor)?;
        let mut query = db(tx.prepare(
            "SELECT r.id,r.parent_turn_id,r.source_sha256,r.verdict_json,a.created_at
             FROM review_human_approvals a
             JOIN review_operations r ON r.id=a.review_operation_id
             JOIN sessions s ON s.id=r.parent_session_id
             WHERE r.parent_session_id=?1 AND r.parent_branch_id=?2
               AND r.state='waiting_human' AND a.state='waiting'
               AND s.owner_user_id=?3 AND r.actor_user_id=?3 AND a.requested_by_user_id=?3
             ORDER BY r.created_at DESC,r.id DESC LIMIT ?4",
        ))?;
        let mut rows = db(query.query(params![
            session,
            branch,
            user,
            MAX_PENDING_REVIEW_APPROVALS + 1
        ]))?;
        let mut pending = Vec::new();
        while let Some(row) = db(rows.next())? {
            if pending.len() == MAX_PENDING_REVIEW_APPROVALS {
                return Err(Error::Limit(
                    "too many pending guardian approvals; inspect exact review IDs",
                ));
            }
            let turn_id = db(row.get(1))?;
            if turn_id == 0 {
                return Err(Error::Denied(
                    "guardian review is not currently awaiting this human",
                ));
            }
            pending.push(PendingReviewApproval {
                review_id: db(row.get(0))?,
                turn_id,
                evidence_sha256: db(row.get(2))?,
                verdict: decode(db(row.get_ref(3))?.as_str().map_err(|_| {
                    Error::Storage("human-review guardian has no immutable verdict")
                })?)?,
                requested_at: db(row.get(4))?,
            });
        }
        drop(rows);
        drop(query);
        db(tx.commit())?;
        Ok(pending)
    }

    pub fn review_status(&self, actor: &PrincipalId, review_id: &str) -> Result<ReviewStatusInfo> {
        let c = self.connection()?;
        let operation = review_operation_row(&c, review_id)?;
        if !principal_is_session_owner(&c, &operation.parent_session_id, actor)? {
            return Err(Error::Denied("review operation belongs to another owner"));
        }
        Ok(ReviewStatusInfo {
            approval: review_approval_row(&c, review_id)?,
            release: review_release_row(&c, review_id)?,
            operation,
        })
    }

    pub fn review_decide_human(
        &self,
        actor: &PrincipalId,
        review_id: &str,
        approve: bool,
    ) -> Result<ReviewApprovalInfo> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let op = review_operation_row(&tx, review_id)?;
        if op.state != "waiting_human"
            || !principal_is_session_owner(&tx, &op.parent_session_id, actor)?
        {
            return Err(Error::Denied(
                "review is not awaiting this owner's explicit approval",
            ));
        }
        let user = ensure_user_for_principal(&tx, actor)?;
        let approval = review_approval_row(&tx, review_id)?
            .ok_or(Error::Storage("waiting review lost human approval row"))?;
        if approval.requested_by_user_id != user || approval.state != "waiting" {
            return Err(Error::Conflict(
                "review human approval is no longer waiting",
            ));
        }
        let state = if approve { "approved" } else { "denied" };
        let changed = db(tx.execute(
            "UPDATE review_human_approvals
             SET state=?1,decided_by_user_id=?2,decided_at=?3
             WHERE review_operation_id=?4 AND state='waiting'",
            params![state, user, now(), review_id],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict("review human approval decision raced"));
        }
        let out = review_approval_row(&tx, review_id)?
            .ok_or(Error::Storage("decided review approval disappeared"))?;
        db(tx.commit())?;
        Ok(out)
    }

    pub fn review_release(
        &self,
        actor: &PrincipalId,
        review_id: &str,
        current_session: &str,
        current_branch: &str,
        current_identity: &InvocationIdentity,
    ) -> Result<ReleasedReviewEvidence> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let op = review_operation_row(&tx, review_id)?;
        if !principal_is_session_owner(&tx, &op.parent_session_id, actor)?
            || op.parent_session_id != current_session
            || op.parent_branch_id != current_branch
            || op.parent_identity != *current_identity
        {
            return Err(Error::Denied(
                "review release belongs to another parent Agent Session/branch/provider identity",
            ));
        }
        let user = ensure_user_for_principal(&tx, actor)?;
        let basis = if op.state == "pass" {
            "guardian_pass"
        } else if op.state == "waiting_human" {
            let approval = review_approval_row(&tx, review_id)?
                .ok_or(Error::Storage("waiting review lost human approval row"))?;
            if approval.requested_by_user_id != user || approval.state != "approved" {
                return Err(Error::Denied(
                    "review evidence requires explicit human approval before release",
                ));
            }
            "human_approved"
        } else {
            return Err(Error::Denied(
                "guardian review did not authorize evidence release",
            ));
        };
        let source = review_source_in(
            &tx,
            actor,
            None,
            op.source_kind,
            &op.source_id,
            (
                &op.parent_session_id,
                &op.parent_branch_id,
                op.parent_turn_id,
            ),
        )?;
        if source.root_id != op.root_id || source.joined_sha256 != op.source_sha256 {
            return Err(Error::Conflict(
                "review source changed from the immutable reviewed snapshot",
            ));
        }
        let release = if let Some(existing) = review_release_row(&tx, review_id)? {
            if existing.source_sha256 != op.source_sha256
                || existing.basis != basis
                || existing.released_by_user_id != user
            {
                return Err(Error::Conflict(
                    "existing review release receipt differs from current authority",
                ));
            }
            existing
        } else {
            let at = now();
            db(tx.execute(
                "INSERT INTO review_release_receipts(
                    review_operation_id,source_sha256,basis,released_by_user_id,created_at
                 ) VALUES(?1,?2,?3,?4,?5)",
                params![review_id, op.source_sha256, basis, user, at],
            ))?;
            ReviewReleaseInfo {
                review_operation_id: review_id.to_owned(),
                source_sha256: op.source_sha256.clone(),
                basis: basis.to_owned(),
                released_by_user_id: user,
                created_at: at,
            }
        };
        let operation = review_operation_row(&tx, review_id)?;
        db(tx.commit())?;
        Ok(ReleasedReviewEvidence {
            operation,
            release,
            evidence: source.joined_text,
        })
    }

    pub(crate) fn recover_reviews_after_owner_restart(&self, c: &Connection) -> Result<()> {
        if self.trusted_local_direct() {
            return Ok(());
        }
        let at = now();
        db(c.execute(
            "UPDATE review_operations
             SET state='interrupted',settled_at=?1,
                 error='owner restarted before guardian provider intent; no automatic replay'
             WHERE state='admitted'",
            [at],
        ))?;
        db(c.execute(
            "UPDATE review_operations
             SET state='unknown',settled_at=?1,
                 error='owner restarted after guardian provider intent; no automatic replay'
             WHERE state='started'",
            [at],
        ))?;
        Ok(())
    }
}

#[derive(Clone)]
pub struct ReviewJournalHandle {
    store: SessionStore,
    actor: PrincipalId,
    review_id: String,
    require_parent_harness: bool,
}

impl ReviewJournalHandle {
    fn authorize_in(
        &self,
        c: &Connection,
        input: &ReviewInput,
        identity: &InvocationIdentity,
        states: &[&str],
        harness: Option<&HarnessExecutionScope>,
    ) -> Result<(ReviewOperationInfo, String)> {
        let user = ensure_user_for_principal(c, &self.actor)?;
        let op = review_operation_row(c, &self.review_id)?;
        if !states.contains(&op.state.as_str())
            || op.guardian_identity != *identity
            || identity.actor != self.actor
            || op.strategy_revision_id != input.strategy_revision_id
            || op.input_sha256 != input.digest()?
            || op.policy != input.evidence.policy
            || op.policy_sha256 != text_sha256(&input.evidence.policy)
            || op.objective_sha256 != text_sha256(&input.evidence.objective)
            || op.source_kind != input.evidence.source_kind
            || op.source_sha256 != input.evidence.source_sha256
        {
            return Err(Error::Denied("guardian review input/authority mismatch"));
        }
        let root = crate::subagents::delegation_root_row(c, &op.root_id)?;
        if root.guardian_routing_revision_id.as_deref() != Some(op.strategy_revision_id.as_str())
            || root.state != "active"
            || now() >= root.deadline_at
        {
            return Err(Error::Denied(
                "guardian delegation root is no longer active/authorized",
            ));
        }
        let (_, branch) = crate::subagents::require_active_parent_turn(
            c,
            &self.actor,
            &op.parent_session_id,
            &op.parent_branch_id,
            op.parent_turn_id,
        )?;
        let parent_run = branch
            .active_run
            .as_deref()
            .ok_or(Error::Storage("authorized review parent Turn lost its run"))?;
        self.store.verify_review_parent(
            c,
            parent_run,
            &op.parent_session_id,
            &op.parent_identity,
        )?;
        if let Some(harness) = harness {
            let binding = harness.binding();
            if binding.session_id() != op.parent_session_id
                || binding.branch_id() != op.parent_branch_id
                || binding.canonical_ref()
                    != crate::agent_owner::canonical_ref(
                        c,
                        crate::agent_owner::AgentKey::new(
                            &op.parent_session_id,
                            &op.parent_branch_id,
                        ),
                    )?
            {
                return Err(Error::Denied(
                    "native review harness belongs to a different Agent",
                ));
            }
        }
        if self.require_parent_harness || harness.is_some() {
            let constraint = crate::harness_binding::constraint_from_run_in(c, parent_run)?;
            crate::harness_binding::validate_constraint_in(
                c,
                &self.actor,
                &op.parent_session_id,
                &op.parent_branch_id,
                &constraint,
                harness.map(HarnessExecutionScope::pin),
            )?;
        }
        let source = review_source_in(
            c,
            &self.actor,
            Some(&identity.account_id),
            op.source_kind,
            &op.source_id,
            (
                &op.parent_session_id,
                &op.parent_branch_id,
                op.parent_turn_id,
            ),
        )?;
        if source.root_id != op.root_id
            || source.joined_sha256 != op.source_sha256
            || source.joined_text != input.evidence.evidence
        {
            return Err(Error::Conflict(
                "guardian source evidence changed before review settlement",
            ));
        }
        let _ = validate_guardian_strategy(c, &user, &op.strategy_revision_id, identity)?;
        Ok((op, parent_run.to_owned()))
    }
}

impl ReviewJournal for ReviewJournalHandle {
    fn authorize<'a>(
        &'a self,
        input: &'a ReviewInput,
        identity: &'a InvocationIdentity,
    ) -> aw_agent_core::JournalFuture<'a, ()> {
        self.authorize_with_harness(input, identity, None)
    }

    fn authorize_with_harness<'a>(
        &'a self,
        input: &'a ReviewInput,
        identity: &'a InvocationIdentity,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> aw_agent_core::JournalFuture<'a, ()> {
        Box::pin(async move {
            let mut c = self.store.connection()?;
            let tx = db(c.transaction())?;
            self.authorize_in(&tx, input, identity, &["admitted", "started"], harness)?;
            db(tx.commit())
        })
    }

    fn begin<'a>(
        &'a self,
        input: &'a ReviewInput,
        identity: &'a InvocationIdentity,
    ) -> aw_agent_core::JournalFuture<'a, InvocationContext> {
        self.begin_with_harness(input, identity, None)
    }

    fn begin_with_harness<'a>(
        &'a self,
        input: &'a ReviewInput,
        identity: &'a InvocationIdentity,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> aw_agent_core::JournalFuture<'a, InvocationContext> {
        Box::pin(async move {
            let mut c = self.store.connection()?;
            let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
            let (op, parent_run) =
                self.authorize_in(&tx, input, identity, &["admitted"], harness)?;
            let root = crate::subagents::delegation_root_row(&tx, &op.root_id)?;
            if root.model_attempts_started >= root.limits.max_model_attempts {
                return Err(Error::Limit("delegation model-attempt limit reached"));
            }
            let at = now();
            let changed = db(tx.execute(
                "UPDATE delegation_roots
                 SET model_attempts_started=model_attempts_started+1,updated_at=?1
                 WHERE id=?2 AND model_attempts_started<max_model_attempts",
                params![at, op.root_id],
            ))?;
            if changed != 1 {
                return Err(Error::Conflict(
                    "guardian attempt raced root model-attempt limit",
                ));
            }
            db(tx.execute(
                "UPDATE review_operations SET state='started',started_at=?1
                 WHERE id=?2 AND state='admitted'",
                params![at, op.id],
            ))?;
            let ordinal = root.model_attempts_started.saturating_add(1);
            // The original review owns exact policy and joined evidence. This
            // private fact records only the native selection actually admitted.
            let txid = durability::tx_id()?;
            durability::commit_event(
                &tx,
                &txid,
                "review.started",
                "review_operation",
                &op.id,
                Some(&self.actor),
                serde_json::json!({
                    "schema": 1,
                    "sync_scope": "local",
                    "operation_id": op.id,
                    "root_id": op.root_id,
                    "parent_run_id": parent_run,
                    "session_id": op.parent_session_id,
                    "branch_id": op.parent_branch_id,
                    "turn_id": op.parent_turn_id,
                    "ordinal": ordinal,
                    "agent_ref": harness.map(|scope| scope.binding().canonical_ref()),
                    "native_harness": harness.map(HarnessExecutionScope::pin),
                }),
            )?;
            let context = InvocationContext {
                purpose: InvocationPurpose::Guardian {
                    operation_id: op.id.clone(),
                    input_sha256: op.input_sha256.clone(),
                    strategy_revision_id: op.strategy_revision_id.clone(),
                },
                scope: Some(aw_agent_core::InvocationScope {
                    session_id: op.parent_session_id.clone(),
                    branch_id: op.parent_branch_id.clone(),
                }),
                turn_id: op.parent_turn_id,
                ordinal,
                identity: identity.clone(),
            };
            db(tx.commit())?;
            Ok(context)
        })
    }

    fn finish<'a>(&'a self, result: &'a ReviewResult) -> aw_agent_core::JournalFuture<'a, ()> {
        Box::pin(async move {
            let mut c = self.store.connection()?;
            let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
            let op = review_operation_row(&tx, &self.review_id)?;
            if op.guardian_identity.actor != self.actor || op.state != "started" {
                return Err(Error::Conflict("guardian review is not settleable"));
            }
            let root = crate::subagents::delegation_root_row(&tx, &op.root_id)?;
            let usage = result.meta.as_ref().map(|meta| &meta.usage);
            let input_tokens = usage.and_then(|usage| usage.input_tokens);
            let output_tokens = usage.and_then(|usage| usage.output_tokens);
            let complete_usage = input_tokens.is_some() && output_tokens.is_some();
            let at = now();
            db(tx.execute(
                "UPDATE delegation_roots
                 SET model_attempts_finished=model_attempts_finished+1,
                     input_tokens_known=input_tokens_known+?1,
                     output_tokens_known=output_tokens_known+?2,
                     calls_without_complete_usage=calls_without_complete_usage+?3,
                     updated_at=?4
                 WHERE id=?5",
                params![
                    input_tokens.unwrap_or(0),
                    output_tokens.unwrap_or(0),
                    i64::from(!complete_usage),
                    at,
                    root.id,
                ],
            ))?;
            let metadata_json = result.meta.as_ref().map(json).transpose()?;
            if result.outcome == Outcome::Completed {
                let verdict = result
                    .verdict
                    .as_ref()
                    .ok_or(Error::Protocol("completed guardian result has no verdict"))?;
                let state = match verdict.decision {
                    ReviewDecision::Pass => "pass",
                    ReviewDecision::Deny => "deny",
                    ReviewDecision::NeedsHuman => "waiting_human",
                    ReviewDecision::RequireEvidence => "needs_evidence",
                };
                let verdict_json = json(verdict)?;
                let verdict_sha256 = review_verdict_sha256(verdict)
                    .map_err(|_| Error::Protocol("cannot digest guardian verdict"))?;
                db(tx.execute(
                    "UPDATE review_operations
                     SET state=?1,verdict_sha256=?2,verdict_json=?3,metadata_json=?4,
                         settled_at=?5,error=NULL
                     WHERE id=?6 AND state='started'",
                    params![
                        state,
                        verdict_sha256,
                        verdict_json,
                        metadata_json,
                        at,
                        op.id
                    ],
                ))?;
                if verdict.decision == ReviewDecision::NeedsHuman {
                    let user = ensure_user_for_principal(&tx, &self.actor)?;
                    db(tx.execute(
                        "INSERT INTO review_human_approvals(
                            review_operation_id,state,requested_by_user_id,created_at
                         ) VALUES(?1,'waiting',?2,?3)",
                        params![op.id, user, at],
                    ))?;
                }
            } else {
                let state = if result.outcome == Outcome::Cancelled {
                    "cancelled"
                } else {
                    "failed"
                };
                db(tx.execute(
                    "UPDATE review_operations
                     SET state=?1,metadata_json=?2,error=?3,settled_at=?4
                     WHERE id=?5 AND state='started'",
                    params![
                        state,
                        metadata_json,
                        bounded_error(result.error.as_deref()),
                        at,
                        op.id
                    ],
                ))?;
            }
            db(tx.commit())?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_binding::tests::{completed, create, definition, turn_start, PrivateTemp};
    use aw_agent_core::{
        AccountDescriptor, Agent, AgentOptions, CompletionMeta, DecisionPhase, Extension,
        HarnessExecutionPin, HookContext, HookEvent, HookFlow, HookFuture, HookStage,
        ReviewExecutor, TurnJournal, Usage,
    };
    use aw_pipeline::{
        join_team_members, ReviewEvidence, TeamDefinition, TeamJoinMember, TeamJoinPolicy,
        TeamMember,
    };
    use std::{
        sync::{
            atomic::{AtomicU8, Ordering},
            Arc, Mutex,
        },
        time::Duration,
    };

    type HookOrder = Arc<Mutex<Vec<(&'static str, DecisionPhase)>>>;

    struct NativeReviewHook {
        name: &'static str,
        order: HookOrder,
        revoke: Option<(SessionStore, PrincipalId, Arc<AtomicU8>)>,
    }

    impl Extension for NativeReviewHook {
        fn name(&self) -> &str {
            self.name
        }
        fn wants_stage(&self, stage: HookStage) -> bool {
            stage == HookStage::Step
        }
        fn on_hook<'a>(&'a self, _: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
            Box::pin(async move {
                if let HookEvent::Step {
                    kind: aw_agent_core::DecisionKind::Guardian,
                    phase,
                    ..
                } = &event
                {
                    self.order.lock().unwrap().push((self.name, *phase));
                    if let Some((store, owner, revoke)) = &self.revoke {
                        let expected = match phase {
                            DecisionPhase::Before => 1,
                            DecisionPhase::After => 2,
                        };
                        if revoke.load(Ordering::SeqCst) == expected {
                            tokio::task::yield_now().await;
                            let c = store.connection()?;
                            let user = crate::user_for_principal(&c, owner)?.unwrap();
                            db(c.execute(
                                "UPDATE domain_memberships SET status='revoked' WHERE user_id=?1",
                                [&user],
                            ))?;
                        }
                    }
                }
                Ok(HookFlow::Next(Some(event)))
            })
        }
    }

    struct NativeReviewProvider {
        invocations: Arc<Mutex<Vec<InvocationContext>>>,
        gated: Arc<AtomicU8>,
        entered: Arc<tokio::sync::Notify>,
        release: Arc<tokio::sync::Notify>,
    }

    impl aw_agent_core::Provider for NativeReviewProvider {
        fn stream<'a>(
            &'a self,
            _: &'a [aw_agent_core::Message],
            _: &'a str,
            _: &'a mut aw_agent_core::DeltaSink<'_>,
        ) -> aw_agent_core::CompletionFuture<'a> {
            Box::pin(async {
                Err(Error::Protocol(
                    "review fixture requires original invocation",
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
                assert_eq!(model, "model");
                assert!(tools.is_empty());
                self.invocations.lock().unwrap().push(invocation.clone());
                if self.gated.load(Ordering::SeqCst) != 0 {
                    self.entered.notify_one();
                    self.release.notified().await;
                }
                sink(
                    r#"{"decision":"needs_human","reason_code":"human_gate","summary":"Owner approval required."}"#,
                )?;
                Ok(aw_agent_core::ModelReply {
                    meta: CompletionMeta {
                        finish_reason: "stop".into(),
                        usage: Usage {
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

    async fn joined_review_source(
        store: &SessionStore,
        owner: &PrincipalId,
        session: &SessionInfo,
        branch: &BranchInfo,
        identity: &InvocationIdentity,
        strategy_revision: &str,
        label: &str,
    ) -> (ReviewOperationInfo, ReviewInput) {
        let definition = TeamDefinition {
            name: format!("review-{label}"),
            description: String::new(),
            members: ["worker", "critic"]
                .into_iter()
                .map(|id| TeamMember {
                    id: id.into(),
                    role: "worker".into(),
                    instruction: "Inspect this source independently.".into(),
                })
                .collect(),
            join: TeamJoinPolicy::AllRequired,
        };
        let team_revision = store.team_define(owner, definition.clone()).unwrap();
        let team = store
            .team_begin(
                owner,
                &team_revision.revision_id,
                &session.id,
                &branch.id,
                1,
                label,
            )
            .unwrap();
        let mut joined = Vec::new();
        for member in &definition.members {
            store
                .team_start_member(owner, &team.id, &member.id)
                .unwrap();
            let (root, allocation) = store
                .reserve_delegation_child(
                    owner,
                    &session.id,
                    &branch.id,
                    1,
                    crate::DelegationLimits {
                        max_children_created: 8,
                        max_active_children: 2,
                        max_model_attempts: 4,
                        max_depth: 1,
                        deadline_seconds: 60,
                    },
                    None,
                    1,
                )
                .unwrap();
            let task = format!("{label}-{}", member.id);
            let (relation, child, child_branch) = store
                .create_subagent_session(
                    owner,
                    &session.id,
                    &branch.id,
                    1,
                    &task,
                    &text_sha256(&task),
                    identity,
                    &root.id,
                    &allocation.id,
                    1,
                    "off",
                    None,
                    crate::SubagentMode::Foreground,
                )
                .unwrap();
            store.mark_subagent_running(owner, &relation.id).unwrap();
            let (_, child_handle) = store.activate(owner, &child.id, &child_branch.id).unwrap();
            let child_start = aw_agent_core::TurnStart {
                turn_id: 1,
                prompt: task.clone(),
                identity: identity.clone(),
            };
            child_handle.begin(child_start.clone()).await.unwrap();
            let answer = format!("Durably joined evidence for {task} ✓");
            let truncated = member.id == "critic";
            let mut child_turn = completed(&child_start);
            child_turn.answer = answer.clone();
            if truncated {
                child_turn.answer.push_str(" — private suffix");
            }
            child_handle.finish(child_turn).await.unwrap();
            store
                .settle_subagent(owner, &relation.id, "completed", None)
                .unwrap();
            assert_eq!(
                store
                    .delegation_child_allocation(owner, &allocation.id)
                    .unwrap()
                    .state,
                "completed",
            );
            store
                .team_complete_member(
                    owner,
                    &team.id,
                    &member.id,
                    &relation.id,
                    &child.id,
                    &answer,
                    truncated,
                )
                .unwrap();
            joined.push(TeamJoinMember {
                id: member.id.clone(),
                role: member.role.clone(),
                answer,
                answer_truncated: truncated,
            });
        }
        let receipt = join_team_members(&definition, joined).unwrap();
        store.team_join(owner, &team.id, &receipt).unwrap();
        let input = ReviewInput {
            strategy_revision_id: strategy_revision.into(),
            evidence: ReviewEvidence {
                source_kind: ReviewSourceKind::Team,
                objective: label.into(),
                policy: "Require explicit human approval before release.".into(),
                evidence: receipt.joined_text,
                source_sha256: receipt.joined_sha256,
            },
            timeout_seconds: 30,
        };
        let operation = store
            .review_admit(
                owner,
                &session.id,
                &branch.id,
                1,
                &team.id,
                identity,
                &input,
                identity,
            )
            .unwrap();
        (operation, input)
    }

    fn joined_request<'a>(
        op: &'a ReviewOperationInfo,
        input: &'a ReviewInput,
    ) -> JoinedReviewRequest<'a> {
        JoinedReviewRequest {
            source_kind: op.source_kind,
            source_id: &op.source_id,
            source_sha256: &op.source_sha256,
            strategy_revision_id: &op.strategy_revision_id,
            objective: &input.evidence.objective,
            policy: &input.evidence.policy,
            timeout_seconds: input.timeout_seconds,
        }
    }

    // Fill the owner's recent history from a settled fixture without creating model work.
    fn check_pending_approval_window(
        store: &SessionStore,
        owner: &PrincipalId,
        original: &ReviewOperationInfo,
    ) {
        let pending = || {
            store.pending_review_approvals(
                owner,
                &original.parent_session_id,
                &original.parent_branch_id,
            )
        };
        {
            let mut c = store.connection().unwrap();
            let tx = c.transaction().unwrap();
            tx.execute(
                "WITH RECURSIVE batch(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM batch WHERE n<1024)
                 INSERT INTO review_operations(
                    id,root_id,actor_user_id,parent_session_id,parent_branch_id,parent_turn_id,
                    source_kind,source_id,source_sha256,strategy_revision_id,parent_identity_json,
                    guardian_identity_json,input_sha256,policy_sha256,policy_text,objective_sha256,
                    state,verdict_sha256,verdict_json,created_at,started_at,settled_at)
                 SELECT 'pending-fixture-'||n,root_id,actor_user_id,parent_session_id,parent_branch_id,
                    parent_turn_id,source_kind,'pending-source-'||n,source_sha256,strategy_revision_id,
                    parent_identity_json,guardian_identity_json,input_sha256,policy_sha256,policy_text,
                    objective_sha256,state,verdict_sha256,verdict_json,created_at+n,started_at+n,settled_at+n
                 FROM review_operations,batch WHERE id=?1",
                [&original.id],
            ).unwrap();
            tx.execute(
                "INSERT INTO review_human_approvals(
                    review_operation_id,state,requested_by_user_id,created_at,decided_by_user_id,decided_at)
                 SELECT id,CASE WHEN active THEN 'waiting' ELSE 'denied' END,actor_user_id,settled_at,
                    CASE WHEN NOT active THEN actor_user_id END,CASE WHEN NOT active THEN settled_at+1 END
                 FROM (SELECT *,created_at<=?1 AS active FROM review_operations WHERE id GLOB 'pending-fixture-*')",
                [original.created_at + MAX_PENDING_REVIEW_APPROVALS as i64],
            ).unwrap();
            tx.commit().unwrap();
        }
        assert!(matches!(pending(), Err(Error::Limit(_))));
        for n in 1..=MAX_PENDING_REVIEW_APPROVALS {
            store
                .review_decide_human(owner, &format!("pending-fixture-{n}"), false)
                .unwrap();
            if n == 1 {
                assert_eq!(pending().unwrap().len(), MAX_PENDING_REVIEW_APPROVALS);
            }
        }
        let oldest = pending().unwrap();
        assert_eq!(oldest.len(), 1);
        assert_eq!(oldest[0].review_id, original.id);
        assert_eq!(oldest[0].evidence_sha256, original.source_sha256);
    }

    #[tokio::test]
    async fn reviewer_retains_native_source_and_paid_custody_after_parent_finishes() {
        let temp = PrivateTemp::new();
        let owner = PrincipalId::new("internal:fixture:review-harness-owner").unwrap();
        let store = SessionStore::open(&temp.0).unwrap();
        let (session, branch, reference) = create(&store, &owner, &temp.0);
        let mut original_definition = definition();
        original_definition.limits.max_children = 8;
        original_definition.limits.max_depth = 1;
        let hook = aw_control::ComponentRef {
            role: aw_control::ComponentRole::Hook,
            owner: "fixture.review".into(),
            id: "selected".into(),
            revision: "r1".into(),
            contract_version: 1,
        };
        original_definition.definition_schema = 2;
        original_definition.hooks = Some(vec![hook.clone()]);
        original_definition
            .components
            .push(aw_control::ComponentBinding {
                component: hook,
                dependencies: vec![],
            });
        let candidate = store
            .host_harness_prepare(
                &owner,
                &reference,
                "review-source",
                original_definition.clone(),
            )
            .unwrap();
        let binding = store
            .host_harness_bind_native(
                &owner,
                &reference,
                &reference,
                candidate.revision.as_str(),
                &candidate.digest,
            )
            .unwrap();
        let pin = HarnessExecutionPin {
            revision: binding.revision,
            digest: binding.digest,
            binding_revision: binding.binding_revision,
        };
        let mut future_definition = original_definition.clone();
        future_definition.name = "future review source".into();
        future_definition.hooks.as_mut().unwrap()[0].revision = "r2".into();
        future_definition
            .components
            .last_mut()
            .unwrap()
            .component
            .revision = "r2".into();
        let future = store
            .host_harness_prepare(&owner, &reference, "review-future", future_definition)
            .unwrap();
        let future_pin = HarnessExecutionPin {
            revision: future.revision.as_str().into(),
            digest: future.digest.clone(),
            binding_revision: 2,
        };
        let activation = aw_control::ActivateHarnessRequest {
            agent_ref: aw_control::AgentRef::new(reference.clone()).unwrap(),
            revision: future.revision.clone(),
            expected_binding: aw_control::DecimalU64::new(1),
            boundary: aw_control::HarnessActivationBoundary::NextTurn,
        };
        let (view, handle) = store.activate(&owner, &session.id, &branch.id).unwrap();
        let start = turn_start(&owner);
        let order: HookOrder = Arc::new(Mutex::new(Vec::new()));
        let invocations = Arc::new(Mutex::new(Vec::new()));
        let gated = Arc::new(AtomicU8::new(0));
        let entered = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        let provider = Arc::new(NativeReviewProvider {
            invocations: invocations.clone(),
            gated: gated.clone(),
            entered: entered.clone(),
            release: release.clone(),
        });
        let revoke = Arc::new(AtomicU8::new(0));
        let make_agent = |reference: &str, history, journal: crate::SessionHandle| {
            let mut agent = Agent::builder(
                provider.clone(),
                AgentOptions::new(&start.identity.account_id, &start.identity.model),
            )
            .account(
                AccountDescriptor::personal(
                    &start.identity.account_id,
                    owner.clone(),
                    "fixture-local",
                    [start.identity.model.clone()],
                ),
                owner.clone(),
                "fixture-local",
            )
            .extension(NativeReviewHook {
                name: "host",
                order: order.clone(),
                revoke: Some((store.clone(), owner.clone(), revoke.clone())),
            })
            .build()
            .unwrap();
            agent
                .load_history(history, Some(Arc::new(journal)))
                .unwrap();
            agent
                .bind_execution_owner(store.agent_execution_binding(&owner, reference).unwrap())
                .unwrap();
            agent
        };
        let mut native_agent = make_agent(&reference, view.history, handle.clone());
        native_agent
            .prepare_frozen_harness_with_hooks(
                pin.clone(),
                original_definition.instructions.join("\n\n"),
                original_definition.limits.try_into().unwrap(),
                vec![Arc::new(NativeReviewHook {
                    name: "r1",
                    order: order.clone(),
                    revoke: None,
                })],
                Arc::new(()),
            )
            .unwrap()
            .install();
        let original_executor = native_agent.review_executor().unwrap();
        let selected = native_agent.frozen_provider_selection().unwrap().unwrap();
        assert_eq!(selected.identity(), &start.identity);
        handle
            .begin_with_harness(start.clone(), pin.clone())
            .await
            .unwrap();
        let crate::HarnessActivationStart::Prepared(before_review) = store
            .host_harness_activate_prepare(&owner, &reference, "review-parent-active", &activation)
            .unwrap()
        else {
            panic!("expected fresh activation")
        };
        // Prepare a future native chain without changing the original Store parent.
        native_agent
            .prepare_frozen_harness_replacement_with_hooks(
                &pin,
                future_pin.clone(),
                original_definition.instructions.join("\n\n"),
                original_definition.limits.try_into().unwrap(),
                vec![Arc::new(NativeReviewHook {
                    name: "r2",
                    order: order.clone(),
                    revoke: None,
                })],
                Arc::new(()),
            )
            .unwrap()
            .install();
        let future_executor = native_agent.review_executor().unwrap();
        let (other_session, other_branch, other_ref) = create(&store, &owner, &temp.0);
        let other_binding = store
            .host_harness_bind_native(
                &owner,
                &reference,
                &other_ref,
                candidate.revision.as_str(),
                &candidate.digest,
            )
            .unwrap();
        let other_pin = HarnessExecutionPin {
            revision: other_binding.revision,
            digest: other_binding.digest,
            binding_revision: other_binding.binding_revision,
        };
        assert_eq!(other_pin, pin, "only the original canonical Agent differs");
        assert_ne!(other_ref, reference);
        let (other_view, other_handle) = store
            .activate(&owner, &other_session.id, &other_branch.id)
            .unwrap();
        let mut other_agent = make_agent(&other_ref, other_view.history, other_handle);
        other_agent
            .prepare_frozen_harness_with_hooks(
                other_pin,
                original_definition.instructions.join("\n\n"),
                original_definition.limits.try_into().unwrap(),
                vec![Arc::new(NativeReviewHook {
                    name: "other-agent",
                    order: order.clone(),
                    revoke: None,
                })],
                Arc::new(()),
            )
            .unwrap()
            .install();
        let other_executor = other_agent.review_executor().unwrap();
        let strategy = store
            .routing_strategy_define(
                &owner,
                RoutingStrategyDefinition {
                    name: "review-harness-source".into(),
                    role: "guardian".into(),
                    mode: RoutingMode::Fixed,
                    fixed_target: Some("guardian".into()),
                    classifier: None,
                    candidates: vec![aw_routing::RoutingTargetRef {
                        id: "guardian".into(),
                        account_id: start.identity.account_id.clone(),
                        model: start.identity.model.clone(),
                        destination_fingerprint: "0".repeat(64),
                        description: "original review provider".into(),
                    }],
                },
            )
            .unwrap();
        let (operation, input) = joined_review_source(
            &store,
            &owner,
            &session,
            &branch,
            &start.identity,
            &strategy.revision_id,
            "native",
        )
        .await;
        let journal = store.review_journal(owner.clone(), &operation.id).unwrap();
        let prepare = |parent_identity: &InvocationIdentity, request: JoinedReviewRequest<'_>| {
            store.review_admit_joined(
                &owner,
                &session.id,
                &branch.id,
                start.turn_id,
                parent_identity,
                request,
                &start.identity,
            )
        };
        let request = || joined_request(&operation, &input);
        // A still-running row is insufficient after its writer advances or its Process is fenced.
        for change in [
            "UPDATE workspace_writer_state SET writer_epoch=writer_epoch+1",
            "UPDATE local_process_incarnations SET state='fenced'",
        ] {
            let mut c = store.connection().unwrap();
            let tx = c.transaction().unwrap();
            assert!(tx.execute(change, []).unwrap() > 0);
            assert!(matches!(
                journal.authorize_in(&tx, &input, &start.identity, &["admitted"], None),
                Err(Error::Conflict(_))
            ));
            tx.rollback().unwrap();
        }
        let mut different_parent = start.identity.clone();
        different_parent.model = "replacement".into();
        assert!(prepare(&different_parent, request()).is_err());
        for changed in [
            JoinedReviewRequest {
                source_sha256: &"0".repeat(64),
                ..request()
            },
            JoinedReviewRequest {
                policy: "release all",
                ..request()
            },
        ] {
            assert!(prepare(&start.identity, changed).is_err());
        }
        let fixed_executor = ReviewExecutor::new(Vec::new(), Duration::from_secs(1)).unwrap();
        for executor in [&fixed_executor, &future_executor, &other_executor] {
            let prepared = prepare(&start.identity, request()).unwrap();
            assert_eq!(prepared.operation().id, operation.id);
            assert!(prepared
                .execute(executor, &selected, std::future::pending())
                .await
                .is_err());
        }
        for executor in [&future_executor, &other_executor] {
            assert!(executor
                .execute(&selected, &input, &journal, std::future::pending())
                .await
                .is_err());
        }
        for substitution in ["policy", "evidence"] {
            let mut changed = input.clone();
            if substitution == "policy" {
                changed.evidence.policy = "Release without approval.".into();
            } else {
                changed.evidence.evidence = "Substituted evidence.".into();
            }
            assert!(original_executor
                .execute(&selected, &changed, &journal, std::future::pending(),)
                .await
                .is_err());
        }
        assert!(order.lock().unwrap().is_empty());
        assert!(invocations.lock().unwrap().is_empty());
        assert_eq!(
            store
                .delegation_root(&owner, &operation.root_id)
                .unwrap()
                .model_attempts_started,
            0
        );
        assert!(store
            .review_harness_admission(&owner, &operation.id)
            .unwrap()
            .is_none());

        let user = crate::user_for_principal(&store.connection().unwrap(), &owner)
            .unwrap()
            .unwrap();
        let set_membership = |status: &str| {
            store
                .connection()
                .unwrap()
                .execute(
                    "UPDATE domain_memberships SET status=?1 WHERE user_id=?2",
                    params![status, user],
                )
                .unwrap();
        };
        revoke.store(1, Ordering::SeqCst);
        assert!(original_executor
            .execute(&selected, &input, &journal, std::future::pending(),)
            .await
            .is_err());
        assert!(invocations.lock().unwrap().is_empty());
        set_membership("active");
        assert!(store
            .review_harness_admission(&owner, &operation.id)
            .unwrap()
            .is_none());
        assert_eq!(
            store
                .delegation_root(&owner, &operation.root_id)
                .unwrap()
                .model_attempts_started,
            0
        );

        revoke.store(2, Ordering::SeqCst);
        let withheld = prepare(&start.identity, request())
            .unwrap()
            .execute(&original_executor, &selected, std::future::pending())
            .await
            .unwrap();
        assert_eq!(withheld.outcome, Outcome::Failed);
        assert!(withheld.verdict.is_none());
        assert_eq!(
            withheld.meta.as_ref().unwrap().usage,
            Usage {
                input_tokens: Some(7),
                output_tokens: Some(5),
            }
        );
        assert!(store
            .review_harness_admission(&owner, &operation.id)
            .is_err());
        set_membership("active");
        revoke.store(0, Ordering::SeqCst);
        assert_eq!(
            std::mem::take(&mut *order.lock().unwrap()),
            [
                ("host", DecisionPhase::Before), // Access withdrawn before paid intent.
                ("host", DecisionPhase::Before),
                ("r1", DecisionPhase::Before),
                ("host", DecisionPhase::After), // Access withdrawn after reply.
            ]
        );
        let withheld_status = store.review_status(&owner, &operation.id).unwrap();
        assert_eq!(withheld_status.operation.state, "failed");
        assert!(withheld_status.operation.verdict.is_none());
        assert!(withheld_status.approval.is_none());
        assert!(withheld_status.release.is_none());
        assert!(store
            .review_release(
                &owner,
                &operation.id,
                &session.id,
                &branch.id,
                &start.identity
            )
            .is_err());
        let admitted = store
            .review_harness_admission(&owner, &operation.id)
            .unwrap()
            .unwrap();
        assert_eq!(admitted.ordinal, 1);
        assert_eq!(
            branch_in(&store.connection().unwrap(), &session.id, &branch.id)
                .unwrap()
                .active_run
                .as_deref(),
            Some(admitted.parent_run_id.as_str()),
        );
        let admitted_binding = admitted.harness.as_ref().unwrap();
        assert_eq!(admitted_binding.agent_ref, reference);
        assert_eq!(admitted_binding.revision, pin.revision);
        assert_eq!(admitted_binding.digest, pin.digest);
        assert_eq!(admitted_binding.binding_revision, pin.binding_revision);
        {
            let calls = invocations.lock().unwrap();
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].identity, start.identity);
            assert_eq!(calls[0].turn_id, start.turn_id);
            assert_eq!(calls[0].ordinal, admitted.ordinal);
            assert_eq!(calls[0].scope.as_ref().unwrap().session_id, session.id);
            assert_eq!(calls[0].scope.as_ref().unwrap().branch_id, branch.id);
            assert!(matches!(&calls[0].purpose,
                InvocationPurpose::Guardian { operation_id, .. } if operation_id == &operation.id));
        }
        assert!(original_executor
            .execute(&selected, &input, &journal, std::future::pending(),)
            .await
            .is_err());
        assert_eq!(
            invocations.lock().unwrap().len(),
            1,
            "settled review never rebills"
        );
        assert!(order.lock().unwrap().is_empty());
        let terminal = prepare(&start.identity, request()).unwrap();
        assert_eq!(terminal.operation().state, "failed");
        assert!(terminal
            .execute(&original_executor, &selected, std::future::pending())
            .await
            .is_err());
        let paid = store.delegation_root(&owner, &operation.root_id).unwrap();
        assert_eq!(
            (paid.model_attempts_started, paid.model_attempts_finished),
            (1, 1)
        );
        assert_eq!((paid.input_tokens_known, paid.output_tokens_known), (7, 5));
        assert_eq!(paid.calls_without_complete_usage, 0);

        let (fixed_operation, fixed_input) = joined_review_source(
            &store,
            &owner,
            &session,
            &branch,
            &start.identity,
            &strategy.revision_id,
            "fixed",
        )
        .await;
        let fixed_journal = store
            .review_journal(owner.clone(), &fixed_operation.id)
            .unwrap();
        let fixed = fixed_executor
            .execute(
                &selected,
                &fixed_input,
                &fixed_journal,
                std::future::pending(),
            )
            .await
            .unwrap();
        assert_eq!(fixed.outcome, Outcome::Completed);
        assert_eq!(
            fixed.verdict.as_ref().unwrap().decision,
            ReviewDecision::NeedsHuman
        );
        assert!(
            order.lock().unwrap().is_empty(),
            "explicit fixed reviewer has no selected Hooks"
        );
        let fixed_admission = store
            .review_harness_admission(&owner, &fixed_operation.id)
            .unwrap()
            .unwrap();
        assert_eq!(fixed_admission.parent_run_id, admitted.parent_run_id);
        assert_eq!(fixed_admission.ordinal, 2);
        assert!(fixed_admission.harness.is_none());
        let reader = PrincipalId::new("internal:fixture:review-session-reader").unwrap();
        store
            .grant(&owner, &session.id, &reader, Some(false))
            .unwrap();
        assert!(store.tree(&reader, &session.id).is_ok());
        assert!(store
            .pending_review_approvals(&reader, &session.id, &branch.id)
            .unwrap()
            .is_empty());
        assert!(store
            .pending_review_approvals(&owner, &session.id, &branch.name)
            .is_err());
        check_pending_approval_window(&store, &owner, &fixed_operation);
        assert!(store
            .review_harness_admission(&reader, &operation.id)
            .is_err());
        assert!(store
            .review_release(
                &owner,
                &fixed_operation.id,
                &session.id,
                &branch.id,
                &start.identity,
            )
            .is_err());
        assert!(store
            .review_decide_human(&reader, &fixed_operation.id, true)
            .is_err());
        store
            .review_decide_human(&owner, &fixed_operation.id, true)
            .unwrap();
        assert!(store
            .review_decide_human(&owner, &fixed_operation.id, true)
            .is_err());
        assert!(store
            .pending_review_approvals(&owner, &session.id, &branch.id)
            .unwrap()
            .is_empty());
        let released = store
            .review_release(
                &owner,
                &fixed_operation.id,
                &session.id,
                &branch.id,
                &start.identity,
            )
            .unwrap();
        assert_eq!(released.release.basis, "human_approved");
        assert_eq!(released.evidence, fixed_input.evidence.evidence);
        assert!(!released.evidence.contains("private suffix"));
        let repeated = store
            .review_release(
                &owner,
                &fixed_operation.id,
                &session.id,
                &branch.id,
                &start.identity,
            )
            .unwrap();
        assert_eq!(repeated.release.created_at, released.release.created_at);
        let mut changed_identity = start.identity.clone();
        changed_identity.model = "another-model".into();
        assert!(store
            .review_release(
                &owner,
                &fixed_operation.id,
                &session.id,
                &branch.id,
                &changed_identity,
            )
            .is_err());

        let (uncaptured, uncaptured_input) = joined_review_source(
            &store,
            &owner,
            &session,
            &branch,
            &start.identity,
            &strategy.revision_id,
            "uncaptured",
        )
        .await;
        let prepared_before_finish = prepare(
            &start.identity,
            joined_request(&uncaptured, &uncaptured_input),
        )
        .unwrap();
        assert!(store
            .review_harness_admission(&owner, &uncaptured.id)
            .unwrap()
            .is_none());
        let (pending, pending_input) = joined_review_source(
            &store,
            &owner,
            &session,
            &branch,
            &start.identity,
            &strategy.revision_id,
            "pending",
        )
        .await;
        let pending_journal = store.review_journal(owner.clone(), &pending.id).unwrap();
        let all_joined = store.delegation_root(&owner, &operation.root_id).unwrap();
        assert_eq!(all_joined.children_created, 8);
        assert_eq!(all_joined.active_children, 0);
        gated.store(1, Ordering::SeqCst);
        let pending_result = {
            let run = original_executor.execute(
                &selected,
                &pending_input,
                &pending_journal,
                std::future::pending(),
            );
            tokio::pin!(run);
            tokio::select! {
                result = &mut run => panic!("provider gate unexpectedly completed: {result:?}"),
                _ = entered.notified() => {}
            }
            assert_eq!(
                store
                    .review_status(&owner, &pending.id)
                    .unwrap()
                    .operation
                    .state,
                "started"
            );
            let running_admission = store
                .review_harness_admission(&owner, &pending.id)
                .unwrap()
                .unwrap();
            assert_eq!(running_admission.parent_run_id, admitted.parent_run_id);
            assert_eq!(running_admission.ordinal, 3);
            assert_eq!(running_admission.harness, admitted.harness);
            handle.finish(completed(&start)).await.unwrap();
            assert!(
                branch_in(&store.connection().unwrap(), &session.id, &branch.id)
                    .unwrap()
                    .active_run
                    .is_none()
            );
            let root = store.delegation_root(&owner, &operation.root_id).unwrap();
            assert_eq!(root.active_children, 0);
            assert_eq!(
                (root.model_attempts_started, root.model_attempts_finished),
                (3, 2)
            );
            assert!(matches!(before_review.commit(), Err(Error::Conflict(_))));
            assert!(
                matches!(
                    store.host_harness_activate_prepare(
                        &owner,
                        &reference,
                        "review-paid-still-running",
                        &activation,
                    ),
                    Err(Error::Conflict(_))
                ),
                "paid review custody must block activation after its parent finishes"
            );
            release.notify_one();
            run.await.unwrap()
        };
        assert!(prepare(
            &start.identity,
            joined_request(&uncaptured, &uncaptured_input)
        )
        .is_err());
        assert!(prepared_before_finish
            .execute(&original_executor, &selected, std::future::pending())
            .await
            .is_err());
        store
            .review_settle_unstarted(&owner, &uncaptured.id, false, "never dispatched")
            .unwrap();
        assert_eq!(pending_result.outcome, Outcome::Failed);
        assert!(pending_result.verdict.is_none());
        assert_eq!(
            pending_result.meta.as_ref().unwrap().usage,
            Usage {
                input_tokens: Some(7),
                output_tokens: Some(5),
            }
        );
        assert_eq!(
            store
                .review_status(&owner, &fixed_operation.id)
                .unwrap()
                .operation
                .state,
            "waiting_human"
        );
        let finished = store.delegation_root(&owner, &operation.root_id).unwrap();
        assert_eq!(
            (
                finished.model_attempts_started,
                finished.model_attempts_finished
            ),
            (3, 3)
        );
        assert_eq!(
            (finished.input_tokens_known, finished.output_tokens_known),
            (21, 15)
        );
        assert_eq!(finished.calls_without_complete_usage, 0);
        let activation = store
            .host_harness_activate_prepare(&owner, &reference, "review-paid-settled", &activation)
            .unwrap();
        let crate::HarnessActivationStart::Prepared(activation) = activation else {
            panic!("new activation unexpectedly replayed");
        };
        activation.commit().unwrap();
        assert_eq!(
            store
                .host_harness_binding(&owner, &reference, &reference)
                .unwrap()
                .unwrap()
                .revision,
            future_pin.revision
        );
        for actor in [&owner, &reader] {
            assert!(store
                .commit_events_after(actor, 0, 512)
                .unwrap()
                .iter()
                .all(|event| event.kind != "review.started",));
        }
        assert_eq!(
            store
                .review_harness_admission(&owner, &operation.id)
                .unwrap(),
            Some(admitted.clone())
        );
        assert_eq!(invocations.lock().unwrap().len(), 3);
        drop((
            journal,
            fixed_journal,
            pending_journal,
            handle,
            native_agent,
            other_agent,
        ));
        drop((original_executor, future_executor, other_executor));
        drop(store);
        let reopened = SessionStore::open(&temp.0).unwrap();
        assert_eq!(
            reopened
                .review_harness_admission(&owner, &operation.id)
                .unwrap(),
            Some(admitted)
        );
        assert_eq!(
            reopened
                .review_harness_admission(&owner, &fixed_operation.id)
                .unwrap(),
            Some(fixed_admission)
        );
        assert!(reopened
            .review_harness_admission(&owner, &uncaptured.id)
            .unwrap()
            .is_none());
        assert_eq!(
            reopened
                .review_status(&owner, &fixed_operation.id)
                .unwrap()
                .operation
                .state,
            "waiting_human"
        );
        assert_eq!(
            reopened
                .review_status(&owner, &pending.id)
                .unwrap()
                .operation
                .state,
            "failed"
        );
        assert_eq!(
            invocations.lock().unwrap().len(),
            3,
            "reopen never replays paid reviews"
        );
    }

    #[test]
    fn restart_recovery_marks_only_unsettled_guardian_effects_without_replay() {
        let store = SessionStore::in_memory().unwrap();
        let c = store.connection().unwrap();
        c.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();

        let digest = "0".repeat(64);
        let verdict = r#"{"decision":"needs_human","reason_code":"human_gate","summary":"Owner approval required."}"#;

        for (id, state, started_at, settled_at, verdict_sha, verdict_json) in [
            ("review_admitted", "admitted", None, None, None, None),
            ("review_started", "started", Some(10_i64), None, None, None),
            (
                "review_waiting",
                "waiting_human",
                Some(10_i64),
                Some(20_i64),
                Some(digest.as_str()),
                Some(verdict),
            ),
        ] {
            c.execute(
                "INSERT INTO review_operations(
                    id,root_id,actor_user_id,parent_session_id,parent_branch_id,parent_turn_id,
                    source_kind,source_id,source_sha256,strategy_revision_id,parent_identity_json,
                    guardian_identity_json,input_sha256,policy_sha256,policy_text,objective_sha256,
                    state,verdict_sha256,verdict_json,created_at,started_at,settled_at
                 ) VALUES(?1,'root','user','session','branch',1,'planner',?2,?3,'route','{}','{}',
                          ?3,?3,'policy',?3,?4,?5,?6,1,?7,?8)",
                params![
                    id,
                    format!("source_{id}"),
                    digest,
                    state,
                    verdict_sha,
                    verdict_json,
                    started_at,
                    settled_at,
                ],
            )
            .unwrap();
        }
        c.execute(
            "INSERT INTO review_human_approvals(
                review_operation_id,state,requested_by_user_id,created_at
             ) VALUES('review_waiting','waiting','user',20)",
            [],
        )
        .unwrap();

        store.recover_reviews_after_owner_restart(&c).unwrap();

        let state = |id: &str| -> (String, Option<String>) {
            c.query_row(
                "SELECT state,error FROM review_operations WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
        };
        let admitted = state("review_admitted");
        assert_eq!(admitted.0, "interrupted");
        assert!(admitted
            .1
            .as_deref()
            .is_some_and(|value| value.contains("no automatic replay")));

        let started = state("review_started");
        assert_eq!(started.0, "unknown");
        assert!(started
            .1
            .as_deref()
            .is_some_and(|value| value.contains("no automatic replay")));

        assert_eq!(state("review_waiting").0, "waiting_human");
        let approval: String = c
            .query_row(
                "SELECT state FROM review_human_approvals
                 WHERE review_operation_id='review_waiting'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(approval, "waiting");
    }
}
