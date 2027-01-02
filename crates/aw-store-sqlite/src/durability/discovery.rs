//! One owner snapshot of restart candidates. Never a claim or a live request proof.
use super::*;
use crate::{agent_owner::AgentKey, store_scope::StoreScope};

/// Exact metadata to recheck after releasing the discovery owner.
pub struct PendingStartupRetry {
    pub store_id: String,
    pub store_generation: u64,
    pub session_id: String,
    pub branch_id: String,
    pub reference: aw_control::AgentRef,
    pub head: String,
    pub actor: PrincipalId,
    pub access_generation: [u8; 32],
    pub turn: u64,
}

impl SessionStore {
    /// Up to 32 private opening waits in deadline order, including future waits.
    /// The host must reopen each exact target and recompute its live projection.
    pub fn pending_startup_retries(&self, actor: &PrincipalId) -> Result<Vec<PendingStartupRetry>> {
        if self.inner.mode != StoreMode::OwnerLock {
            return Err(Error::Denied("startup retry requires the exclusive owner"));
        }
        let mut conn = self.coordination_connection()?;
        let tx = db(conn.transaction())?;
        coordination::validate_ordinary_access(&tx)?;
        let scope = StoreScope::load(&tx)?;
        if scope.restore_generation() != 1 {
            return Err(Error::Denied("startup retry requires the original Store"));
        }
        let Some(user) = user_for_principal(&tx, actor)? else {
            return Ok(Vec::new());
        };
        let mut pending = Vec::new();
        {
            let mut query = db(tx.prepare(
                "SELECT r.session_id,r.branch_id,r.turn_id,b.head,o.id,r.attempt_no,s.due_at,
                        o.retry_policy_json,r.opening_retry_projection
                 FROM retry_schedules s JOIN llm_operations o ON o.id=s.operation_id
                 JOIN runs r ON r.operation_id=o.id AND r.session_id=o.session_id
                            AND r.attempt_no=s.next_attempt_no-1
                 JOIN branches b ON b.session_id=r.session_id AND b.id=r.branch_id
                 JOIN agent_state_current a ON a.session_id=r.session_id AND a.branch_id=r.branch_id
                 JOIN sessions x ON x.id=r.session_id
                 JOIN session_execution_targets t ON t.session_id=x.id AND t.target_kind='local'
                 WHERE o.actor=?1 AND x.owner_user_id=?2 AND o.kind='autonomous'
                   AND o.state='retry_scheduled' AND o.routing_operation_id IS NULL
                   AND NOT EXISTS(SELECT 1 FROM routing_bindings WHERE status='active'
                       AND role='main' AND scope_kind='session' AND scope_session_id=x.id)
                   AND NOT EXISTS(SELECT 1 FROM routing_bindings WHERE status='active'
                       AND role='main' AND scope_kind='user' AND scope_user_id=?2)
                   AND s.state IN ('scheduled','claimed') AND s.due_at IS NOT NULL
                   AND r.status='failed' AND r.attach_status='attached' AND r.final_node=b.head
                   AND r.opening_retry_projection IS NOT NULL AND b.active_run IS NULL
                   AND a.parent_agent_ref IS NULL AND a.desired_harness_revision IS NULL
                   AND x.import_review_needed=0 AND NOT EXISTS(
                       SELECT 1 FROM hazards h WHERE h.root_key=x.root_key AND h.state<>'settled')
                 ORDER BY s.due_at,s.operation_id",
            ))?;
            let mut rows = db(query.query(params![actor.as_str(), user]))?;
            // Apply the cap after disclosure and eligibility, not before a held Agent.
            while pending.len() < 32 {
                let Some(row) = db(rows.next())? else { break };
                match candidate_in(&tx, &scope, actor, &user, row) {
                    Ok(Some(pin)) => pending.push(pin),
                    Ok(None) | Err(Error::Denied(_) | Error::Conflict(_) | Error::Limit(_)) => (),
                    Err(error) => return Err(error),
                }
            }
        }
        db(tx.commit())?;
        Ok(pending)
    }
}

fn candidate_in(
    tx: &Connection,
    scope: &StoreScope,
    actor: &PrincipalId,
    user: &str,
    row: &rusqlite::Row<'_>,
) -> Result<Option<PendingStartupRetry>> {
    let session: String = db(row.get(0))?;
    let branch: String = db(row.get(1))?;
    let turn = db(row.get(2))?;
    let key = AgentKey::new(&session, &branch);
    let reference = agent_owner::canonical_ref(tx, key)?;
    let (view_session, view_branch, access) = agent_owner::view_for_ref(tx, actor, &reference)?;
    if view_session != session
        || view_branch != branch
        || !access.owner
        || session_archived_in(tx, &session, user)?
        || turn_observation::metadata_for_view_in(tx, actor, key, turn)?.is_none()
    {
        return Ok(None);
    }
    resources::project::require_active_agent_project(tx, key)?;
    let operation: String = db(row.get(4))?;
    let attempts = db(row.get(5))?;
    let due: i64 = db(row.get(6))?;
    let policy: RetryPolicy = decode(&db(row.get::<_, String>(7))?)?;
    let limits = RetryCeilings::default();
    policy.require_retry_in(tx, &operation, attempts, limits, due.max(now()))?;
    // Compare historical evidence across the entire chain. This digest never
    // leaves the snapshot or substitutes for the adapter's proof at startup.
    let recorded = StartupProof::Opening(db(row.get(8))?);
    require_startup_in(tx, &operation, &policy, limits, recorded)?;
    if !policy.permits_claim_in(tx, &operation)?
        || require_retry_admission_in(tx, actor, &session, &operation)? != branch
        || require_retry_inputs_in(tx, &session, &operation, None)? != attempts
    {
        return Ok(None);
    }
    actor_queue::require_queue_boundary_in(tx, &session, None)?;
    Ok(Some(PendingStartupRetry {
        store_id: scope.id().as_str().to_owned(),
        store_generation: scope.restore_generation(),
        session_id: session,
        branch_id: branch,
        reference: aw_control::AgentRef::new(reference)
            .map_err(|_| Error::Storage("invalid retry Agent"))?,
        head: db(row.get(3))?,
        actor: actor.clone(),
        access_generation: access.access_generation,
        turn,
    }))
}
