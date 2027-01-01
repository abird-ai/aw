use super::*;
use crate::store_scope::{StoreId, StorePos};
use aw_agent_core::retry::{Backoff, Restart};

mod discovery;
pub(crate) mod tool_checkpoint;
use aw_agent_core::TurnJournal;
use serde::{Deserialize, Serialize};

// Semantic commit-log envelope version. This is intentionally independent of
// SQLite PRAGMA user_version and the coordination schema epoch.
const COMMIT_EVENT_SCHEMA_VERSION: i64 = 4;

// Exclusive Unix microseconds. SQLite's integer cast saturates on overflow
// and preserves NULL for operations without an elapsed limit.
pub(crate) const RETRY_DEADLINE: &str =
    "CAST(o.created_at + 1000 * json_extract(o.retry_policy_json,'$.max_elapsed_ms') AS INTEGER)";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RetryMode {
    #[default]
    Interactive,
    Autonomous,
}

/// Additional host restrictions on retry admission, never permission to retry.
/// Omitted fields leave the original operation's policy in force.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RetryCeilings {
    /// Total attempts, including the original.
    pub max_attempts: Option<u32>,
    /// Exclusive window from original operation creation, including time offline.
    pub max_elapsed_ms: Option<u64>,
    /// Only `Some(false)` restricts admission. It does not offer an interactive retry.
    pub autonomous: Option<bool>,
    pub restart: Option<Restart>,
}

impl RetryCeilings {
    pub(crate) fn validate(self) -> Result<()> {
        if self.max_attempts.is_some_and(|n| !(1..=16).contains(&n)) {
            return Err(Error::Config("retry max_attempts must be 1..16".into()));
        }
        if self
            .max_elapsed_ms
            .is_some_and(|ms| ms == 0 || ms > i64::MAX as u64 / 1_000)
        {
            return Err(Error::Config("invalid retry max_elapsed_ms".into()));
        }
        Ok(())
    }

    pub(crate) fn intersect(self, other: Self) -> Self {
        fn tighter<T: Ord>(a: Option<T>, b: Option<T>) -> Option<T> {
            a.into_iter().chain(b).min()
        }
        Self {
            max_attempts: tighter(self.max_attempts, other.max_attempts),
            max_elapsed_ms: tighter(self.max_elapsed_ms, other.max_elapsed_ms),
            autonomous: tighter(self.autonomous, other.autonomous),
            restart: tighter(self.restart, other.restart),
        }
    }

    pub(crate) fn deadline_in(self, c: &Connection, operation: &str) -> Result<Option<i64>> {
        let Some(ms) = self.max_elapsed_ms else {
            return Ok(None);
        };
        // Same saturation as RETRY_DEADLINE, including a previously unbounded operation.
        db(c.query_row(
            "SELECT CAST(created_at + 1000 * ?2 AS INTEGER) FROM llm_operations WHERE id=?1",
            params![operation, ms],
            |row| row.get(0).map(Some),
        ))
    }

    fn require_in(
        self,
        c: &Connection,
        operation: &str,
        mode: &RetryMode,
        attempts: u32,
        at: i64,
    ) -> Result<()> {
        if self.autonomous == Some(false) && *mode == RetryMode::Autonomous {
            return Err(Error::Denied("autonomous retry disabled by current policy"));
        }
        if self.max_attempts.is_some_and(|max| attempts >= max) {
            return Err(Error::Limit("retry attempt limit reached"));
        }
        if self.deadline_in(c, operation)?.is_some_and(|end| at >= end) {
            return Err(Error::Limit("retry elapsed time limit reached"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RetryPolicy {
    #[serde(default)]
    pub mode: RetryMode,
    /// Frozen restart preference; never sufficient for dispatch.
    pub restart: Restart,
    pub max_attempts: u32,
    /// Retry admission window from original operation creation, not a Run timeout.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_elapsed_ms: Option<u64>,
    pub retry_unknown: bool,
    pub initial_backoff_ms: u64,
    pub max_backoff_ms: u64,
    /// Interval after the first capped delay. Without it, repeat the cap
    /// until the attempt limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub periodic_ms: Option<u64>,
}
impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            mode: RetryMode::Interactive,
            restart: Restart::Ask,
            max_attempts: 16,
            max_elapsed_ms: None,
            retry_unknown: false,
            initial_backoff_ms: 1_000,
            max_backoff_ms: 60_000,
            periodic_ms: None,
        }
    }
}
impl RetryPolicy {
    fn backoff(&self) -> Backoff {
        Backoff {
            initial_ms: self.initial_backoff_ms,
            maximum_ms: self.max_backoff_ms,
            periodic_ms: self.periodic_ms,
        }
    }

    pub(crate) fn due_at(&self, at: i64, attempts: u32) -> i64 {
        let delay = self
            .backoff()
            .delay_ms(attempts, 0)
            .unwrap_or(self.max_backoff_ms);
        at.saturating_add(i64::try_from(delay.saturating_mul(1000)).unwrap_or(i64::MAX))
    }

    pub(crate) fn bounds(&self) -> RetryCeilings {
        RetryCeilings {
            max_attempts: Some(self.max_attempts),
            max_elapsed_ms: self.max_elapsed_ms,
            autonomous: None,
            restart: None,
        }
    }

    pub(crate) fn require_retry_in(
        &self,
        c: &Connection,
        operation: &str,
        attempts: u32,
        ceilings: RetryCeilings,
        at: i64,
    ) -> Result<()> {
        self.validate()?;
        // Confirmation does not waive a server floor. Check both when
        // authorizing and at admission, even across a clock adjustment.
        if self.mode == RetryMode::Interactive
            && db(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM retry_schedules WHERE operation_id=?1
                AND state='waiting_user' AND next_attempt_no=?2 AND due_at>?3)",
                params![operation, attempts + 1, at],
                |row| row.get::<_, bool>(0),
            ))?
        {
            return Err(Error::Denied("retry must wait for the provider reset"));
        }
        self.bounds()
            .intersect(ceilings)
            .require_in(c, operation, &self.mode, attempts, at)
    }

    /// Recheck all original attempts when the policy does not permit
    /// uncertain dispatch. Never trust a due timestamp as dispatch evidence.
    pub(crate) fn permits_claim_in(&self, c: &Connection, operation: &str) -> Result<bool> {
        if self.mode != RetryMode::Autonomous {
            return Ok(false);
        }
        if self.retry_unknown {
            return Ok(true);
        }
        db(c.query_row(
            "SELECT count(*)>0 AND count(*)=count(CASE WHEN r.status='failed' AND r.possible_effect=0
                AND a.dispatch_state='provider_settled' AND a.outcome='failed'
                AND i.state='received' AND i.metadata_json IS NULL
                AND EXISTS(SELECT 1 FROM run_events e WHERE e.run_id=r.id AND e.kind='invocation_finished'
                    AND json_extract(e.payload,'$.record.ordinal')=i.ordinal
                    AND json_extract(e.payload,'$.record.outcome')='not_dispatched') THEN 1 END)
             FROM runs r LEFT JOIN llm_attempts a ON a.run_id=r.id AND a.operation_id=r.operation_id
             LEFT JOIN invocation_receipts i ON i.run_id=r.id WHERE r.operation_id=?1",
            [operation], |row| row.get(0),
        ))
    }

    pub fn validate(&self) -> Result<()> {
        self.bounds().validate()?;
        // Immediate retries are attempt-limited and never enter a periodic phase.
        if self.initial_backoff_ms != 0 || self.periodic_ms.is_some() {
            self.backoff().validate()?;
        } else if self.max_backoff_ms > Backoff::MAX_DELAY_MS {
            return Err(Error::Config("invalid retry backoff bounds".into()));
        }
        if matches!(self.mode, RetryMode::Interactive)
            && self.max_attempts > 1
            && self.retry_unknown
        {
            return Err(Error::Config(
                "interactive retries require explicit user confirmation".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryHint {
    pub id: String,
    pub operation_id: String,
    pub session_id: String,
    pub branch_id: String,
    pub kind: String,
    pub severity: String,
    pub message: String,
    pub actions: serde_json::Value,
    pub created_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DurableOperation {
    pub id: String,
    pub session_id: String,
    pub branch_id: String,
    pub origin_head: String,
    pub origin_revision: u64,
    pub prompt: String,
    pub identity: aw_agent_core::InvocationIdentity,
    pub routing_operation_id: Option<String>,
    pub retry_policy: RetryPolicy,
    pub state: String,
    pub attempts: u32,
    pub unknown_attempts: u32,
    pub next_retry_at: Option<i64>,
}

/// Metadata only. An outstanding claim is not evidence of execution.
#[derive(Debug, PartialEq, Eq)]
pub struct PendingRetry {
    pub turn: u64,
    pub next_attempt: u32,
    /// Total attempts including the original, after applying live ceilings.
    pub max_attempts: u32,
    /// Latest attached Turn on this branch. Not a claim or permission to run.
    pub at_head: bool,
    pub claimed: bool,
    /// Absolute Unix microseconds, including a provider's lower bound.
    pub due_at: i64,
    /// Exclusive Unix microseconds. Expired waits remain inspectable and stoppable.
    pub deadline_at: Option<i64>,
    /// A live veto, exhausted attempt ceiling or due time outside the current window.
    pub policy_blocked: bool,
    pub unknown_attempts: u32,
}

impl PendingRetry {
    pub fn is_expired(&self) -> bool {
        self.deadline_at.is_some_and(|end| now() >= end)
    }
}

enum RetryStop<'a> {
    Native(Option<&'a str>),
    Web(&'a SessionHandle, &'a BranchInfo),
}

struct ScheduledAttempt {
    operation: String,
    attempts: u32,
    due: i64,
}

// A worker ticket proves the exact Run under the original writer lock. A
// participant may have paid for it, so the journal owner is not its selector.
pub(crate) fn cancel_worker_retry_in(c: &Connection, run: &str) -> Result<bool> {
    let operation: Option<String> = db(c
        .query_row(
            "SELECT o.id FROM runs r
         JOIN llm_operations o ON o.id=r.operation_id AND o.session_id=r.session_id
         JOIN retry_schedules s ON s.operation_id=o.id AND s.next_attempt_no=r.attempt_no+1
         WHERE r.id=?1 AND r.status='failed' AND o.state='retry_scheduled'
           AND s.state IN ('scheduled','claimed')",
            [run],
            |row| row.get(0),
        )
        .optional())?;
    let Some(operation) = operation else {
        return Ok(false);
    };
    cancel_schedule_in(c, &operation)?;
    Ok(true)
}

// Caller selected the pending attempt in the same write transaction.
fn cancel_schedule_in(c: &Connection, operation: &str) -> Result<()> {
    if db(c.execute(
        "UPDATE retry_schedules SET state='cancelled',generation=generation+1,
        claimed_by_client=NULL,claim_generation=NULL,updated_at=?2
        WHERE operation_id=?1 AND generation<9223372036854775807",
        params![operation, now()],
    ))? != 1
    {
        return Err(Error::Limit("retry generation exhausted"));
    }
    db(c.execute(
        "UPDATE llm_operations SET state='interrupted' WHERE id=?1",
        [operation],
    ))?;
    db(c.execute(
        "UPDATE recovery_hints SET state='dismissed',resolved_at=?2
        WHERE operation_id=?1 AND kind='retry_scheduled' AND state='open'",
        params![operation, now()],
    ))?;
    Ok(())
}

// The same Turn can be inspected or stopped until the next attempt is admitted.
fn scheduled_attempt_in(
    c: &Connection,
    actor: &PrincipalId,
    key: crate::agent_owner::AgentKey<'_>,
    turn: u64,
) -> Result<ScheduledAttempt> {
    crate::agent_owner::authorize_permission(c, actor, key, AgentPermission::View)?;
    crate::turn_observation::metadata_for_view_in(c, actor, key, turn)?
        .ok_or(Error::Conflict("original Turn unavailable"))?;
    db(c.query_row(
        "SELECT o.id,r.attempt_no,s.due_at FROM runs r
         JOIN llm_operations o ON o.id=r.operation_id AND o.session_id=r.session_id
         JOIN retry_schedules s ON s.operation_id=o.id AND s.next_attempt_no=r.attempt_no+1
         WHERE r.session_id=?1 AND r.turn_id=?2 AND o.actor=?3 AND r.branch_id=?4
           AND o.state='retry_scheduled' AND s.state IN ('scheduled','claimed')",
        params![key.session, turn, actor.as_str(), key.branch],
        |r| {
            Ok(ScheduledAttempt {
                operation: r.get(0)?,
                attempts: r.get(1)?,
                due: r.get(2)?,
            })
        },
    )
    .optional())?
    .ok_or(Error::Conflict(
        "Turn has no pending autonomous retry for this actor",
    ))
}

impl SessionHandle {
    /// Earliest outstanding autonomous retries for this actor and branch, blocked last.
    /// Never acquire a claim or read private prompt text to display status.
    pub fn pending_retries(&self, limit: usize) -> Result<Vec<PendingRetry>> {
        self.read_pending_retries(limit, false)
    }

    /// Owner-only notice for the failed head. Never expose hint action payloads
    /// here: they can contain the original prompt and execution identifiers.
    pub fn head_recovery_notice(&self) -> Result<Option<String>> {
        let branch = self.branch()?;
        let key = crate::agent_owner::AgentKey::new(self.session_id(), &branch.id);
        let actor = self.actor();
        self.store().read_agent_snapshot(|tx| {
            crate::agent_owner::authorize_permission(tx, actor, key, AgentPermission::View)?;
            db(tx.query_row(
                "SELECT h.message FROM branches b
                 JOIN runs r ON r.session_id=b.session_id AND r.branch_id=b.id AND r.final_node=b.head
                 JOIN llm_operations o ON o.id=r.operation_id AND o.session_id=b.session_id
                 JOIN recovery_hints h ON h.operation_id=o.id AND h.session_id=b.session_id AND h.branch_id=b.id
                 WHERE b.session_id=?1 AND b.id=?2 AND o.actor=?3 AND r.attach_status='attached'
                   AND h.state='open' AND h.kind IN ('effects_unknown','llm_unknown')
                   AND json_extract(h.action_json,'$.run_id')=r.id
                 ORDER BY h.created_at DESC LIMIT 1",
                params![key.session, key.branch, actor.as_str()],
                |row| row.get(0),
            ).optional())
        })
    }

    /// Only an attached opening at this Agent's current head may restart.
    pub fn pending_head_retry(&self) -> Result<Option<PendingRetry>> {
        Ok(self.read_pending_retries(1, true)?.pop())
    }

    fn read_pending_retries(&self, limit: usize, head_only: bool) -> Result<Vec<PendingRetry>> {
        if !(1..=128).contains(&limit) {
            return Err(Error::Limit("expected 1..128 pending retries"));
        }
        let branch = self.branch()?;
        let key = crate::agent_owner::AgentKey::new(self.session_id(), &branch.id);
        self.store().read_agent_snapshot(|tx| {
            SessionStore::pending_retries_in(
                tx,
                self.actor(),
                key,
                self.retry_ceilings(),
                limit,
                head_only,
            )
        })
    }
}

impl SessionStore {
    pub(crate) fn pending_retries_in(
        tx: &Connection,
        actor: &PrincipalId,
        key: crate::agent_owner::AgentKey<'_>,
        limits: RetryCeilings,
        limit: usize,
        head_only: bool,
    ) -> Result<Vec<PendingRetry>> {
        crate::agent_owner::authorize_permission(tx, actor, key, AgentPermission::View)?;
        let mut q = db(tx.prepare(&format!(
            "SELECT r.turn_id,s.next_attempt_no,s.state='claimed',s.due_at,
             (SELECT count(*) FROM llm_attempts a WHERE a.operation_id=o.id AND a.dispatch_state='unknown'),
             CASE WHEN ?6 IS NULL THEN {RETRY_DEADLINE}
                  ELSE min(coalesce({RETRY_DEADLINE},9223372036854775807),
                           CAST(o.created_at + 1000 * ?6 AS INTEGER)) END AS deadline_at,
             (?7 OR s.next_attempt_no > ?8) AS restricted,
             min(?8, json_extract(o.retry_policy_json,'$.max_attempts')),
             (r.attach_status='attached' AND r.final_node IS NOT NULL AND r.final_node=b.head) AS at_head
             FROM retry_schedules s JOIN llm_operations o ON o.id=s.operation_id
             JOIN runs r ON r.operation_id=o.id AND r.attempt_no=s.next_attempt_no-1
             JOIN branches b ON b.session_id=r.session_id AND b.id=r.branch_id
             WHERE r.session_id=?1 AND r.branch_id=?2 AND o.session_id=?1 AND o.actor=?3
               AND o.state='retry_scheduled' AND s.state IN ('scheduled','claimed')
               AND (NOT ?9 OR at_head)
             ORDER BY restricted OR coalesce(deadline_at<=max(?5,s.due_at),0),
                      s.due_at,s.operation_id LIMIT ?4",
        )))?;
        let rows = db(q.query_map(
            params![
                key.session,
                key.branch,
                actor.as_str(),
                limit,
                now(),
                limits.max_elapsed_ms,
                limits.autonomous == Some(false),
                limits.max_attempts.unwrap_or(16),
                head_only
            ],
            |r| {
                let due_at = r.get(3)?;
                let deadline_at: Option<i64> = r.get(5)?;
                Ok(PendingRetry {
                    turn: r.get(0)?,
                    next_attempt: r.get(1)?,
                    max_attempts: r.get(7)?,
                    at_head: r.get(8)?,
                    claimed: r.get(2)?,
                    due_at,
                    unknown_attempts: r.get(4)?,
                    deadline_at,
                    policy_blocked: r.get::<_, bool>(6)?
                        || deadline_at.is_some_and(|end| end <= due_at),
                })
            },
        ))?;
        let mut pending = Vec::new();
        for row in rows {
            let retry = db(row)?;
            if turn_observation::metadata_for_view_in(tx, actor, key, retry.turn)?.is_some() {
                pending.push(retry);
            }
        }
        Ok(pending)
    }
}

struct StartupCheck {
    at: i64,
    ready: bool,
}

impl SessionHandle {
    /// Preview an offer under this binding's current ceilings, not authority to retry.
    pub fn interactive_retry_for_turn(&self, turn: u64) -> Result<Option<DurableOperation>> {
        self.store().interactive_retry_for_turn_with_ceilings(
            self.actor(),
            self.session_id(),
            turn,
            self.retry_ceilings(),
        )
    }

    /// Record explicit confirmation for this Session under the current ceilings.
    pub fn authorize_retry(&self, operation: &str) -> Result<DurableOperation> {
        self.store().authorize_retry_with_ceilings(
            self.actor(),
            operation,
            Some(self.session_id()),
            self.retry_ceilings(),
        )
    }

    /// Acquire only this Turn's due retry. An unrelated Session's overdue
    /// or blocked retry must not consume this owner's wake.
    pub fn claim_pending_retry(
        &self,
        turn: u64,
        client_id: &str,
        at: i64,
    ) -> Result<Option<RetryClaim>> {
        self.claim_opening(turn, client_id, at, None)
    }

    /// One startup check in Unix microseconds, not a reservation. A known
    /// budget reset can postpone it, never shorten backoff or extend consent.
    /// Discard the wake on user activity; the eventual claim checks again.
    pub fn startup_retry_at(&self, turn: u64, projection: [u8; 32]) -> Result<i64> {
        Ok(self
            .startup_check(turn, StartupProof::Opening(projection), false)?
            .at)
    }

    /// Check a new owner's explicit consent to disclose the saved Tool results.
    pub fn tool_retry_at(&self, turn: u64, digest: [u8; 32]) -> Result<i64> {
        Ok(self
            .startup_check(turn, StartupProof::Tools { turn, digest }, false)?
            .at)
    }

    /// Wait for this exact opening without acquiring a claim. A budget hold needs
    /// a reset, permit expiry or retry deadline; otherwise return the block.
    /// Dropping the future disarms only this wake. Rebind and claim afresh on success.
    pub async fn wait_startup_retry(&self, turn: u64, projection: [u8; 32]) -> Result<()> {
        let store = self.store();
        // Subscribe before the first snapshot. Stop and settlement share a wake;
        // limit edits and loss of the installing owner use the policy watch.
        let mut events = store.event_wake_receiver();
        let mut limits = store
            .inner
            .chat_budgets
            .get()
            .map(|policy| policy.changes());
        loop {
            let check = self.startup_check(turn, StartupProof::Opening(projection), true)?;
            if check.ready {
                return Ok(());
            }
            let micros = check.at.saturating_sub(now()).max(0) as u64;
            let changed = async {
                match &mut limits {
                    Some(wake) => wake.changed().await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_micros(micros)) => (),
                Ok(()) = events.changed() => (),
                Ok(()) = changed => (),
            }
        }
    }

    fn startup_check(
        &self,
        turn: u64,
        projection: StartupProof,
        watch: bool,
    ) -> Result<StartupCheck> {
        let store = self.store();
        if store.inner.mode != StoreMode::OwnerLock {
            return Err(Error::Denied("startup retry requires the exclusive owner"));
        }
        let branch = self.branch()?;
        let actor = self.actor();
        let limits = self.retry_ceilings();
        // Exclusive owner: validate access without writing an ordinary access lease.
        let mut conn = store.coordination_connection()?;
        let tx = db(conn.transaction())?;
        coordination::validate_ordinary_access(&tx)?;
        let key = crate::agent_owner::AgentKey::new(self.session_id(), &branch.id);
        let ScheduledAttempt {
            operation,
            attempts,
            due,
        } = scheduled_attempt_in(&tx, actor, key, turn)?;
        let checked_at = now();
        let (policy, block) =
            store.review_retry_in(&tx, actor, &operation, limits, Some(projection))?;
        let ready = block.is_none() && due <= checked_at;
        let (admit_at, at) = match block {
            None => (due, due),
            Some(block) if watch && (block.adjustable || block.awaiting_settlement) => {
                // A change may beat the reset. The deadline is a final recheck,
                // not an admission time. Never park indefinitely on a silent owner.
                let ceilings = policy.bounds().intersect(limits);
                let end = ceilings.deadline_in(&tx, &operation)?;
                let reset = block.wake_at_in(&tx, checked_at)?;
                let wake = reset.into_iter().chain(end).min().ok_or(block.reason)?;
                (due, due.max(wake))
            }
            Some(block) => {
                let at = due.max(block.renews_at.ok_or(block.reason)?);
                (at, at)
            }
        };
        policy.require_retry_in(&tx, &operation, attempts, limits, admit_at.max(now()))?;
        db(tx.commit())?;
        Ok(StartupCheck { at, ready })
    }

    /// One explicit owner startup check, not a timer or a Store-open callback.
    /// `projection` must come from the selected, tool-free Agent and adapter.
    pub fn claim_startup_retry(
        &self,
        turn: u64,
        projection: [u8; 32],
    ) -> Result<Option<RetryClaim>> {
        self.claim_opening(
            turn,
            "native-startup",
            now(),
            Some(StartupProof::Opening(projection)),
        )
    }

    /// Bind one answer-only retry to this failed Turn, not an opening fork.
    /// The owner must reauthorize disclosure and project with live native grants.
    pub fn claim_tool_retry(&self, turn: u64, digest: [u8; 32]) -> Result<Option<RetryClaim>> {
        self.claim_opening(
            turn,
            "native-tools",
            now(),
            Some(StartupProof::Tools { turn, digest }),
        )
    }

    fn claim_opening(
        &self,
        turn: u64,
        client_id: &str,
        at: i64,
        startup: Option<StartupProof>,
    ) -> Result<Option<RetryClaim>> {
        let branch = self.branch()?;
        self.store().claim_retry(
            self.actor(),
            client_id,
            at,
            Some((
                crate::agent_owner::AgentKey::new(self.session_id(), &branch.id),
                turn,
            )),
            self.retry_ceilings(),
            startup,
        )
    }

    /// Stop only a wait originating on this branch, not a sibling's Turn.
    pub fn stop_pending_retry(&self, turn: u64) -> Result<()> {
        self.store().stop_retry(
            self.actor(),
            self.session_id(),
            turn,
            RetryStop::Native(Some(&self.branch()?.id)),
        )
    }

    /// Disarm one retry wait on the private browser's current idle Agent.
    pub fn stop_web_retry(&self, turn: u64) -> Result<()> {
        let branch = self.branch()?;
        self.store().stop_retry(
            self.actor(),
            self.session_id(),
            turn,
            RetryStop::Web(self, &branch),
        )
    }
}

/// A live, Store-bound claim. A serialized operation alone cannot authorize retry.
pub struct RetryClaim {
    pub(crate) operation: DurableOperation,
    pub(crate) owner: WeakSessionStore,
    pub(crate) fence: RetryFence,
}

pub(crate) struct CreditHold<'a> {
    pub scope: &'a crate::store_scope::StoreScope,
    pub handle: &'a SessionHandle,
    pub hint: &'a RecoveryHint,
    pub selection: &'a aw_agent_core::ProviderSelection,
    pub branch: BranchInfo,
}

impl CreditHold<'_> {
    // Use the same predicate for monitoring and scheduling. A monitor
    // also pins the external adapter before accepting either reading.
    pub(crate) fn require_in(
        &self,
        tx: &Connection,
        destination: Option<&str>,
    ) -> Result<(RetryPolicy, u32, i64)> {
        let handle = self.handle;
        let selection = self.selection;
        let hint = self.hint;
        let branch = &self.branch;
        let session = handle.session_id();
        selection.revalidate()?;
        crate::chat_budget::require_owner_scope(tx, self.scope)?;
        authorize(tx, session, handle.actor(), true)?;
        if self.scope.restore_generation() != 1 || hint.branch_id != branch.id {
            return Err(Error::Denied(
                "funding requires the original private branch",
            ));
        }
        let sql = "SELECT o.retry_policy_json,r.attempt_no,o.origin_writer_epoch,
                         json_extract(h.action_json,'$.provider_not_before')
                  FROM recovery_hints h
                  JOIN llm_operations o ON o.id=h.operation_id AND o.session_id=h.session_id
                  JOIN sessions s ON s.id=h.session_id
                  JOIN runs r ON r.operation_id=o.id AND r.id=json_extract(h.action_json,'$.run_id')
                  JOIN invocation_receipts i ON i.run_id=r.id AND i.state='unknown'
                  JOIN branches b ON b.session_id=s.id AND b.id=r.branch_id
                 WHERE h.id=?1 AND h.operation_id=?2 AND h.session_id=?3 AND h.branch_id=?4
                   AND h.created_at=?5 AND h.state='open' AND h.kind='llm_unknown'
                   AND json_extract(h.action_json,'$.provider_failure')='credit_exhausted'
                   AND (?6 IS NULL OR json_extract(s.binding_json,'$.destination_fingerprint')=?6)
                   AND o.identity_json=?7 AND r.identity_json=o.identity_json
                   AND i.identity_json=o.identity_json AND o.routing_operation_id IS NULL
                   AND s.owner=?10
                   AND r.session_id=s.id AND r.branch_id=h.branch_id AND r.final_node=b.head
                   AND b.head=?8 AND b.revision=?9 AND b.active_run IS NULL
                   AND r.status='failed' AND r.attach_status='attached'
                   AND r.owner_store_generation=1 AND r.produced_from_writer_epoch=o.origin_writer_epoch
                   AND NOT EXISTS(SELECT 1 FROM subagent_sessions WHERE child_session_id=s.id)
                   AND NOT EXISTS(SELECT 1 FROM retry_schedules WHERE operation_id=o.id)";
        let identity = crate::json(selection.identity())?;
        let args = params![
            hint.id,
            hint.operation_id,
            hint.session_id,
            hint.branch_id,
            hint.created_at,
            destination,
            identity,
            branch.head,
            branch.revision,
            handle.actor().as_str(),
        ];
        let (policy, attempts, epoch, floor): (String, u32, u64, Option<i64>) = db(tx
            .query_row(sql, args, |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .optional())?
        .ok_or(Error::Conflict("no matching provider credit hold"))?;
        let policy: crate::RetryPolicy = crate::decode(&policy)?;
        let limits = handle.retry_ceilings();
        if policy.mode != crate::RetryMode::Autonomous
            || !policy.retry_unknown
            || policy.restart != Restart::RetryLast
            || limits.restart.is_some_and(|v| v < Restart::RetryLast)
        {
            return Err(Error::Denied("no autonomous funding restart consent"));
        }
        crate::durability::require_retry_admission_in(
            tx,
            handle.actor(),
            handle.session_id(),
            &hint.operation_id,
        )?;
        crate::workspace_writer::verify_writer_epoch_for_session(tx, session, epoch)?;
        crate::history_owner::source::require_private_audience(
            tx,
            session,
            &crate::session_owner_user(tx, session)?,
        )?;
        context::authorize_tree(tx, session, handle.actor())?;
        Ok((policy, attempts, floor.unwrap_or_default()))
    }
}

pub(crate) struct Funding<'a> {
    pub hold: CreditHold<'a>,
    pub depleted_at: i64,
    pub observed_at: i64,
}

impl Funding<'_> {
    fn require_in(&self, tx: &Connection, operation: &str, attempts: u32) -> Result<i64> {
        let at = now();
        let hint = self.hold.hint;
        if hint.operation_id != operation
            || hint.created_at > self.depleted_at
            || self.depleted_at >= self.observed_at
            || self.observed_at > at
            || self.observed_at < at.saturating_sub(60_000_000)
        {
            return Err(Error::Conflict("stale or mismatched funding observation"));
        }
        let (_, original, floor) = self.hold.require_in(tx, None)?;
        if attempts != original {
            return Err(Error::Conflict(
                "credit hold is no longer the latest attempt",
            ));
        }
        Ok(floor)
    }
}

#[derive(Clone)]
pub(crate) struct RetryFence {
    pub client: String,
    pub generation: i64,
    pub next: u32,
    pub ceilings: RetryCeilings,
    pub startup: Option<StartupProof>,
}

#[derive(Clone, Copy)]
pub(crate) enum StartupProof {
    Opening([u8; 32]),
    Tools { turn: u64, digest: [u8; 32] },
}

impl StartupProof {
    pub(crate) fn digest(self) -> [u8; 32] {
        match self {
            Self::Opening(digest) | Self::Tools { digest, .. } => digest,
        }
    }

    pub(crate) fn tool_turn(self) -> Option<u64> {
        match self {
            Self::Tools { turn, .. } => Some(turn),
            Self::Opening(_) => None,
        }
    }
}

// permits_claim_in separately proves positive non-dispatch for every attempt.
// A later explicit retry may change the projection; it cannot replace attempt one.
pub(crate) fn require_startup_in(
    c: &Connection,
    operation: &str,
    policy: &RetryPolicy,
    limits: RetryCeilings,
    proof: StartupProof,
) -> Result<()> {
    if policy.mode != RetryMode::Autonomous
        || policy.retry_unknown
        || policy.restart != Restart::RetryLast
        || limits.restart.is_some_and(|r| r < Restart::RetryLast)
    {
        return Err(Error::Denied("operation has no automatic restart consent"));
    }
    let projection = match proof {
        StartupProof::Tools { turn, digest } => {
            if tool_checkpoint::require_in(c, operation, &digest)? != turn {
                return Err(Error::Conflict("Tool checkpoint Turn changed"));
            }
            return Ok(());
        }
        StartupProof::Opening(digest) => digest,
    };
    let (session, epoch, exact):(String,u64,bool)=db(c.query_row(
        "SELECT o.session_id,o.origin_writer_epoch,
                o.routing_operation_id IS NULL AND (SELECT value FROM store_meta WHERE key='restore_generation')='1'
                AND NOT EXISTS(SELECT 1 FROM subagent_sessions WHERE child_session_id=o.session_id)
                AND (SELECT latest.final_node=b.head AND b.active_run IS NULL
                       FROM runs latest JOIN branches b ON b.session_id=latest.session_id AND b.id=latest.branch_id
                      WHERE latest.operation_id=o.id ORDER BY latest.attempt_no DESC LIMIT 1)
                AND count(i.ordinal)>0 AND min(r.attempt_no)=1
                AND count(*)=count(CASE WHEN r.attach_status='attached' AND r.identity_json=o.identity_json
                    AND i.identity_json=o.identity_json AND r.produced_from_writer_epoch=o.origin_writer_epoch
                    AND r.produced_from_head=o.origin_head AND r.opening_retry_projection=?2
                    AND i.retry_projection=?2 THEN 1 END)
         FROM llm_operations o JOIN runs r ON r.operation_id=o.id
         LEFT JOIN invocation_receipts i ON i.run_id=r.id WHERE o.id=?1 GROUP BY o.id",
        params![operation,projection.as_slice()], |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))))?;
    if !exact {
        return Err(Error::Denied(
            "startup retry requires the original provider request and authority",
        ));
    }
    crate::workspace_writer::verify_writer_epoch_for_session(c, &session, epoch)?;
    crate::history_owner::source::require_private_audience(
        c,
        &session,
        &crate::session_owner_user(c, &session)?,
    )
}

impl RetryClaim {
    /// Require the same effect-free projection again after a branch switch.
    pub fn startup_projection(&self) -> Option<[u8; 32]> {
        self.fence.startup.map(StartupProof::digest)
    }

    /// A positive result forbids an opening fork or new Tool execution.
    pub fn tool_turn(&self) -> Option<u64> {
        self.fence.startup.and_then(StartupProof::tool_turn)
    }

    pub fn operation(&self) -> &DurableOperation {
        &self.operation
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommitEvent {
    pub seq: u64,
    pub event_id: String,
    pub kind: String,
    pub entity_type: String,
    pub entity_id: String,
    pub actor: Option<String>,
    pub payload: serde_json::Value,
    pub created_at: i64,
}

/// One bounded source-sequence page from the local semantic event stream.
///
/// `through_seq` is the last source sequence examined, not merely the last
/// event disclosed to `actor`. This distinction is required because local-only
/// or unauthorized events may be skipped without stalling a subscriber behind
/// the same invisible rows forever.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommitEventPage {
    pub after_seq: u64,
    pub through_seq: u64,
    pub events: Vec<CommitEvent>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticSyncBatch {
    pub source_store_id: String,
    pub after_seq: u64,
    pub through_seq: u64,
    pub events: Vec<CommitEvent>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticSyncApply {
    pub federation_id: String,
    pub source_store_id: String,
    pub through_seq: u64,
    pub imported: usize,
    pub reused: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticMaterializationPolicy {
    pub id: String,
    pub federation_id: String,
    pub local_domain_id: String,
    pub source_store_id: String,
    pub event_kind: String,
    pub entity_type: String,
    pub entity_id: String,
    pub status: String,
    pub revision: u64,
    pub created_by_user_id: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub revoked_at: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticMaterializationPolicyResult {
    pub policy: SemanticMaterializationPolicy,
    pub reused: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticMaterializedFact {
    pub id: String,
    pub local_domain_id: String,
    pub federation_id: String,
    pub source_store_id: String,
    pub source_seq: u64,
    pub source_event_id: String,
    pub source_event_sha256: String,
    pub source_kind: String,
    pub source_entity_type: String,
    pub source_entity_id: String,
    pub source_actor: Option<String>,
    pub source_payload: serde_json::Value,
    pub source_created_at: i64,
    pub policy_id: String,
    pub policy_revision: u64,
    pub materialized_by_user_id: String,
    pub materialized_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticMaterializeResult {
    pub fact: SemanticMaterializedFact,
    pub reused: bool,
}

pub(crate) fn semantic_event_hash(event: &CommitEvent) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(json(event)?.as_bytes())))
}

pub(crate) fn semantic_materialization_policy_row(
    c: &Connection,
    policy_id: &str,
) -> Result<SemanticMaterializationPolicy> {
    let row = db(c
        .query_row(
            "SELECT policy_id,federation_id,local_domain_id,source_store_id,event_kind,entity_type,entity_id,status,revision,created_by_user_id,created_at,updated_at,revoked_at FROM semantic_materialization_policies WHERE policy_id=?1",
            [policy_id],
            |r| {
                Ok(SemanticMaterializationPolicy {
                    id: r.get(0)?,
                    federation_id: r.get(1)?,
                    local_domain_id: r.get(2)?,
                    source_store_id: r.get(3)?,
                    event_kind: r.get(4)?,
                    entity_type: r.get(5)?,
                    entity_id: r.get(6)?,
                    status: r.get(7)?,
                    revision: r.get(8)?,
                    created_by_user_id: r.get(9)?,
                    created_at: r.get(10)?,
                    updated_at: r.get(11)?,
                    revoked_at: r.get(12)?,
                })
            },
        )
        .optional())?
        .ok_or(Error::Denied("semantic materialization policy unavailable"))?;
    Ok(row)
}

pub(crate) fn semantic_materialized_fact_row(
    c: &Connection,
    materialization_id: &str,
) -> Result<SemanticMaterializedFact> {
    let row = db(c
        .query_row(
            "SELECT materialization_id,local_domain_id,federation_id,source_store_id,source_seq,source_event_id,source_event_sha256,source_kind,source_entity_type,source_entity_id,source_actor,source_payload_json,source_created_at,policy_id,policy_revision,materialized_by_user_id,materialized_at FROM semantic_materialized_facts WHERE materialization_id=?1",
            [materialization_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, u64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, Option<String>>(10)?,
                    r.get::<_, String>(11)?,
                    r.get::<_, i64>(12)?,
                    r.get::<_, String>(13)?,
                    r.get::<_, u64>(14)?,
                    r.get::<_, String>(15)?,
                    r.get::<_, i64>(16)?,
                ))
            },
        )
        .optional())?
        .ok_or(Error::Denied("semantic materialized fact unavailable"))?;
    Ok(SemanticMaterializedFact {
        id: row.0,
        local_domain_id: row.1,
        federation_id: row.2,
        source_store_id: row.3,
        source_seq: row.4,
        source_event_id: row.5,
        source_event_sha256: row.6,
        source_kind: row.7,
        source_entity_type: row.8,
        source_entity_id: row.9,
        source_actor: row.10,
        source_payload: decode(&row.11)?,
        source_created_at: row.12,
        policy_id: row.13,
        policy_revision: row.14,
        materialized_by_user_id: row.15,
        materialized_at: row.16,
    })
}

pub(crate) fn semantic_materialization_authority(
    c: &Connection,
    actor: &PrincipalId,
    federation_id: &str,
    require_admin: bool,
    require_active: bool,
) -> Result<(String, String)> {
    let federation: Option<(String, String, String)> = db(c
        .query_row(
            "SELECT local_domain_id,status,permissions_json FROM domain_federations WHERE federation_id=?1",
            [federation_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional())?;
    let Some((domain_id, federation_status, permissions_json)) = federation else {
        return Err(Error::Denied(
            "semantic materialization federation unavailable",
        ));
    };
    let domain_status: String = db(c.query_row(
        "SELECT status FROM domains WHERE domain_id=?1",
        [&domain_id],
        |r| r.get(0),
    ))?;
    if require_active && (federation_status != "active" || domain_status != "active") {
        return Err(Error::Denied(
            "semantic materialization requires an active Domain federation",
        ));
    }
    if require_active {
        let permissions: serde_json::Value = decode(&permissions_json)?;
        let accepts_inbound_sync = permissions
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item.as_str() == Some("sync.write")));
        if !accepts_inbound_sync {
            return Err(Error::Denied(
                "semantic materialization federation does not permit inbound sync evidence",
            ));
        }
    }
    let user = user_for_principal(c, actor)?.ok_or(Error::Denied(
        "semantic materialization requires current Domain membership",
    ))?;
    let role: Option<String> = db(c
        .query_row(
            "SELECT role FROM domain_memberships WHERE domain_id=?1 AND user_id=?2 AND status='active'",
            params![domain_id, user],
            |r| r.get(0),
        )
        .optional())?;
    let Some(role) = role else {
        return Err(Error::Denied(
            "semantic materialization requires current Domain membership",
        ));
    };
    if require_admin && !matches!(role.as_str(), "owner" | "admin") {
        return Err(Error::Denied(
            "semantic materialization requires Domain owner/admin authority",
        ));
    }
    Ok((domain_id, user))
}

pub(crate) fn request_digest(
    domain: &[u8],
    value: &impl Serialize,
) -> Result<sha2::digest::Output<Sha256>> {
    let mut hash = Sha256::new();
    hash.update(domain);
    serde_json::to_writer(&mut hash, value)
        .map_err(|_| Error::Storage("cannot encode request identity"))?;
    Ok(hash.finalize())
}

/// Indexed commit-log identity. Keep the operation's durable prefix and
/// hash domain; the target and other request semantics belong in the fact.
pub(crate) fn request_event_id(
    prefix: &str,
    domain: &[u8],
    user: &str,
    request_id: &str,
) -> Result<String> {
    let digest = request_digest(domain, &(user, request_id))?;
    Ok(format!("{prefix}:{digest:x}"))
}

pub(crate) fn tx_id() -> Result<String> {
    id("tx")
}
pub(crate) fn commit_event(
    c: &Connection,
    tx: &str,
    kind: &str,
    entity_type: &str,
    entity_id: &str,
    actor: Option<&PrincipalId>,
    payload: serde_json::Value,
) -> Result<()> {
    commit_event_position(c, tx, kind, entity_type, entity_id, actor, payload).map(|_| ())
}

pub(crate) fn commit_event_position(
    c: &Connection,
    tx: &str,
    kind: &str,
    entity_type: &str,
    entity_id: &str,
    actor: Option<&PrincipalId>,
    payload: serde_json::Value,
) -> Result<StorePos> {
    let event = id("ev")?;
    commit_event_position_with_id(c, &event, tx, kind, entity_type, entity_id, actor, payload)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn commit_event_position_with_id(
    c: &Connection,
    event: &str,
    tx: &str,
    kind: &str,
    entity_type: &str,
    entity_id: &str,
    actor: Option<&PrincipalId>,
    payload: serde_json::Value,
) -> Result<StorePos> {
    if event.is_empty()
        || event.len() > 160
        || !event.is_ascii()
        || event.chars().any(char::is_control)
    {
        return Err(Error::Storage("invalid immutable commit Event identity"));
    }
    if c.is_autocommit() && crate::event_projection::is_event_payload(&payload) {
        return Err(Error::Storage(
            "DL-200 Event commit requires an existing Store transaction",
        ));
    }
    let store = StoreId::load(c)?;
    db(c.execute("INSERT INTO commit_log(event_id,store_id,tx_id,kind,entity_type,entity_id,actor,schema_version,payload_json,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![event,store.as_str(),tx,kind,entity_type,entity_id,actor.map(PrincipalId::as_str),COMMIT_EVENT_SCHEMA_VERSION,json(&payload)?,now()]))?;
    let position = StorePos::from_insert_rowid(c.last_insert_rowid())?;
    crate::job_exposure::project_commit_event(c, kind, entity_type, entity_id, &payload, position)?;
    crate::event_projection::project_commit_event(
        c,
        event,
        COMMIT_EVENT_SCHEMA_VERSION,
        &payload,
        position,
    )?;
    Ok(position)
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn ref_event(
    c: &Connection,
    branch: &BranchInfo,
    new_head: &str,
    new_revision: u64,
    actor: &PrincipalId,
    cause_type: &str,
    cause_id: Option<&str>,
    txid: &str,
) -> Result<()> {
    let event = id("ref")?;
    let writer = crate::workspace_writer::workspace_writer_for_session(c, &branch.session_id)?;
    db(c.execute("INSERT INTO branch_ref_events(event_id,branch_id,old_head,old_revision,new_head,new_revision,actor,cause_type,cause_id,committed_at,writer_node_id,writer_epoch) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",params![event,branch.id,branch.head,branch.revision,new_head,new_revision,actor.as_str(),cause_type,cause_id,now(),writer.writer_node_id,writer.writer_epoch]))?;
    commit_event(
        c,
        txid,
        "branch.advanced",
        "branch",
        &branch.id,
        Some(actor),
        serde_json::json!({"old_head":branch.head,"old_revision":branch.revision,"new_head":new_head,"new_revision":new_revision,"cause_type":cause_type,"cause_id":cause_id,"writer_node_id":writer.writer_node_id,"writer_epoch":writer.writer_epoch}),
    )
}

pub(crate) fn require_retry_actor(caller: &PrincipalId, original: &str) -> Result<()> {
    if caller.as_str() != original {
        return Err(Error::Denied("retry must retain its original actor"));
    }
    Ok(())
}

/// A retry fork is not a way to evade a hold or grant withdrawal on
/// either the original Agent or the latest attempt's Agent.
pub(crate) fn require_retry_admission_in(
    c: &Connection,
    actor: &PrincipalId,
    session: &str,
    operation: &str,
) -> Result<String> {
    let (origin, latest): (String, String) = db(c.query_row(
        "SELECT o.origin_branch_id,r.branch_id FROM llm_operations o
         JOIN runs r ON r.operation_id=o.id AND r.session_id=o.session_id
         WHERE o.id=?1 AND o.session_id=?2 ORDER BY r.attempt_no DESC LIMIT 1",
        params![operation, session],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ))?;
    let require = |branch: &str| -> Result<()> {
        let key = crate::agent_owner::AgentKey::new(session, branch);
        crate::agent_owner::authorize_permission(c, actor, key, AgentPermission::Submit)?;
        crate::agent_owner::require_open_admission(c, key)?;
        crate::model_agent_pause::require_future_admission(c, session, branch)
    };
    require(&origin)?;
    if origin != latest {
        require(&latest)?;
    }
    crate::queue_execution::require_previous_delivery_in(c, session)?;
    Ok(latest)
}

fn retryable_operation_in(
    tx: &Connection,
    actor: &PrincipalId,
    operation: &str,
) -> Result<(String, String, RetryPolicy, String)> {
    let (session, original, state, policy, has_turn_options): (String, String, String, String, bool) = db(tx.query_row(
        "SELECT o.session_id,o.actor,o.state,o.retry_policy_json,coalesce(json_extract(n.payload,'$.has_input_media'),0)
         FROM llm_operations o JOIN nodes n ON n.id=o.prompt_node WHERE o.id=?1",
        [operation],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    ))?;
    authorize(tx, &session, actor, true)?;
    if has_turn_options {
        return Err(Error::Denied(
            "retry requires a new submission with the original Input options",
        ));
    }
    let policy: RetryPolicy = decode(&policy)?;
    Ok((session, state, policy, original))
}

// The operation's prompt pointer advances on retry. Require an explicit empty
// projection on each Run's own prompt, not an empty pending set after consumption.
pub(crate) fn retry_projections_are_empty_in(
    c: &Connection,
    session: &str,
    operation: &str,
) -> Result<bool> {
    let mut query = db(c.prepare_cached(
        "SELECT count(*)>0 AND max(a.attempt_no)=count(*) AND count(p.prompt_node)=count(*)
         FROM llm_attempts a
         LEFT JOIN runs r ON r.id=a.run_id AND r.operation_id=a.operation_id
           AND r.attempt_no=a.attempt_no AND r.session_id=?1
         LEFT JOIN context_prompt_projections p ON p.prompt_node=r.prompt_node
           AND json_array_length(p.artifact_ids_json)=0 AND p.prefix_bytes_json IS NULL
           AND NOT EXISTS(SELECT 1 FROM context_prompt_attachments t WHERE t.prompt_node=r.prompt_node)
         WHERE a.operation_id=?2",
    ))?;
    db(query.query_row(params![session, operation], |row| row.get(0)))
}

fn require_empty_retry_projections_in(
    c: &Connection,
    session: &str,
    operation: &str,
) -> Result<()> {
    if !retry_projections_are_empty_in(c, session, operation)? {
        return Err(Error::Denied(
            "retry cannot restore one-prompt context; submit a new request with the intended attachments",
        ));
    }
    Ok(())
}

// A head-only fork copies no inherited prefix. A local audience seal
// covers the same nodes, but its parent (if any) is inherited. Check the
// publication too: losing a pointer cannot make a prefix local.
pub(crate) fn retry_history_is_local_in(
    c: &Connection,
    session: &str,
    branch: &str,
) -> Result<bool> {
    let agent = crate::agent_owner::AgentKey::new(session, branch);
    let reference = crate::agent_owner::canonical_ref(c, agent)?;
    let mut query = db(c.prepare_cached(
        "SELECT NOT EXISTS(SELECT 1 FROM commit_log WHERE entity_type='agent'
             AND entity_id=?3 AND kind='agent.history_inherited')
         AND ((a.history_base_id IS NULL AND a.history_grant_id IS NULL) OR EXISTS(
             SELECT 1 FROM history_bases b JOIN history_spans s ON s.span_id=b.local_span_id
             WHERE b.base_id=a.history_base_id AND b.parent_base_id IS NULL
               AND s.backing_session_id=a.session_id AND s.backing_branch_id=a.branch_id))
         FROM agent_state_current a WHERE a.session_id=?1 AND a.branch_id=?2",
    ))?;
    db(query.query_row(params![session, branch, reference], |row| row.get(0)))
}

// Recovery can leave context_messages empty. The immutable segment, not
// mailbox acceptance, a recovery hint or private attribution, witnesses the
// extra Input. Return the verified attempt count across all retry forks.
pub(crate) fn require_retry_inputs_in(
    c: &Connection,
    session: &str,
    operation: &str,
    target: Option<&str>,
) -> Result<u32> {
    let mut query = db(c.prepare_cached(
        "SELECT r.branch_id, a.attempt_no, r.attach_status='attached'
            AND r.produced_from_head IS o.origin_head
            AND r.operation_id IS o.id AND r.session_id=o.session_id AND r.attempt_no=a.attempt_no
            AND (a.attempt_no<>1 OR r.branch_id=o.origin_branch_id)
            AND NOT EXISTS(SELECT 1 FROM run_events e WHERE e.run_id=r.id
                AND e.kind='authority_segment_started'
                AND json_extract(e.payload,'$.segment.boundary') IS NOT 'input'),
            r.possible_effect=0 AND NOT EXISTS(
                SELECT 1 FROM run_events e WHERE e.run_id=r.id AND (
                    e.kind IN ('tool_started','tool_revised','tool_denied','tool_finished')
                    OR (e.kind='assistant' AND json_array_length(e.payload,'$.message.tool_calls')>0)))
         FROM llm_operations o JOIN llm_attempts a ON a.operation_id=o.id
         JOIN runs r ON r.id=a.run_id WHERE o.session_id=?1 AND o.id=?2 ORDER BY a.attempt_no",
    ))?;
    let mut rows = db(query.query(params![session, operation]))?;
    let mut next = 1;
    while let Some(row) = db(rows.next())? {
        let branch: String = db(row.get(0))?;
        // Inspection can retire a hazard, never turn the opening prompt
        // into the model checkpoint after a proposed or executed Tool.
        if !db(row.get::<_, bool>(3))? {
            return Err(Error::Denied(
                "cannot repeat a Tool Turn from its opening prompt",
            ));
        }
        if db(row.get::<_, u32>(1))? != next
            || !db(row.get::<_, bool>(2))?
            || !retry_history_is_local_in(c, session, &branch)?
        {
            return Err(Error::Denied(
                "retry cannot restore the exact original Input and history",
            ));
        }
        next += 1;
    }
    if next == 1 {
        return Err(Error::Denied("retry has no original Run"));
    }
    require_empty_retry_projections_in(c, session, operation)?;
    if let Some(branch) = target {
        if !retry_history_is_local_in(c, session, branch)? {
            return Err(Error::Denied(
                "retry branch has different inherited history",
            ));
        }
    }
    Ok(next - 1)
}

impl SessionHandle {
    /// Check the current view and the operation before making a head-only
    /// fork, including for previously scheduled attempts. Not authorization.
    pub fn require_retry_fork_context(&self, operation: &str) -> Result<()> {
        let branch = self.branch()?;
        self.store().read_agent_snapshot(|tx| {
            let (_, _, policy, original) = retryable_operation_in(tx, self.actor(), operation)?;
            require_retry_actor(self.actor(), &original)?;
            crate::queue_execution::require_previous_delivery_in(tx, self.session_id())?;
            let attempts =
                require_retry_inputs_in(tx, self.session_id(), operation, Some(&branch.id))?;
            policy.require_retry_in(tx, operation, attempts, self.retry_ceilings(), now())
        })
    }
}

fn check_interactive_retry(
    caller: &PrincipalId,
    original: &str,
    policy: &RetryPolicy,
    state: &str,
) -> Result<()> {
    require_retry_actor(caller, original)?;
    if policy.mode != RetryMode::Interactive {
        return Err(Error::Denied(
            "autonomous retry authority belongs to its persisted policy",
        ));
    }
    if !matches!(state, "interrupted" | "failed" | "needs_attention") {
        return Err(Error::Conflict(
            "operation is not awaiting an interactive retry",
        ));
    }
    Ok(())
}

impl SessionStore {
    pub fn store_id(&self) -> Result<String> {
        let c = self.connection()?;
        db(c.query_row(
            "SELECT value FROM store_meta WHERE key='store_id'",
            [],
            |r| r.get(0),
        ))
    }
    pub fn commit_event_page_after(
        &self,
        actor: &PrincipalId,
        after: u64,
        limit: usize,
    ) -> Result<CommitEventPage> {
        if limit == 0 || limit > 512 {
            return Err(Error::Limit(
                "commit event page must scan 1..512 source events",
            ));
        }
        let c = self.connection()?;
        let mut q=db(c.prepare("SELECT seq,event_id,kind,entity_type,entity_id,actor,payload_json,created_at FROM commit_log WHERE seq>?1 ORDER BY seq LIMIT ?2"))?;
        let rows = db(q.query_map(params![after, limit as i64], |r| {
            Ok((
                r.get::<_, u64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, i64>(7)?,
            ))
        }))?;
        let mut events = Vec::new();
        let mut through_seq = after;
        for row in rows {
            let (seq, event_id, kind, entity_type, entity_id, event_actor, payload, created_at) =
                db(row)?;
            through_seq = seq;
            // Events are filtered through their current authoritative scope.
            // Local-only presentation events are never semantic-sync payloads.
            // Session events use Session ACLs; Domain/Workspace/Fleet control-plane
            // events require current Domain membership. Unknown scopes fail closed.
            let p: serde_json::Value = decode(&payload)?;
            let local_only =
                p.get("sync_scope").and_then(serde_json::Value::as_str) == Some("local");
            let permitted = if local_only {
                false
            } else if let Some(session) = p.get("session_id").and_then(serde_json::Value::as_str) {
                authorize(&c, session, actor, false).is_ok()
            } else if let Some(domain) = p.get("domain_id").and_then(serde_json::Value::as_str) {
                if let Some(user) = user_for_principal(&c, actor)? {
                    db(c.query_row("SELECT EXISTS(SELECT 1 FROM domain_memberships WHERE domain_id=?1 AND user_id=?2 AND status='active')",params![domain,user],|r|r.get::<_,bool>(0)))?
                } else {
                    false
                }
            } else {
                false
            };
            if !permitted {
                continue;
            }
            events.push(CommitEvent {
                seq,
                event_id,
                kind,
                entity_type,
                entity_id,
                actor: event_actor,
                payload: p,
                created_at,
            });
        }
        Ok(CommitEventPage {
            after_seq: after,
            through_seq,
            events,
        })
    }

    /// Compatibility convenience for callers that only need disclosed events.
    /// Cursor-based consumers should use `commit_event_page_after` so they can
    /// advance across filtered source events without rescanning them.
    pub fn commit_events_after(
        &self,
        actor: &PrincipalId,
        after: u64,
        limit: usize,
    ) -> Result<Vec<CommitEvent>> {
        Ok(self.commit_event_page_after(actor, after, limit)?.events)
    }

    pub fn semantic_sync_export(
        &self,
        actor: &PrincipalId,
        lease_id: &str,
        peer_node_id: &str,
        after_seq: u64,
        limit: usize,
    ) -> Result<SemanticSyncBatch> {
        let lease = self.validate_federation_lease(lease_id, peer_node_id, "sync.read")?;
        let _ = self.domain_federation(actor, &lease.federation_id)?;
        let page = self.commit_event_page_after(actor, after_seq, limit)?;
        Ok(SemanticSyncBatch {
            source_store_id: self.store_id()?,
            after_seq,
            through_seq: page.through_seq,
            events: page.events,
        })
    }

    pub fn semantic_sync_apply(
        &self,
        lease_id: &str,
        peer_node_id: &str,
        batch: &SemanticSyncBatch,
    ) -> Result<SemanticSyncApply> {
        if batch.events.len() > 512 {
            return Err(Error::Limit("semantic sync batch exceeds 512 events"));
        }
        let lease = self.validate_federation_lease(lease_id, peer_node_id, "sync.write")?;
        let local_store = self.store_id()?;
        if batch.source_store_id == local_store {
            return Err(Error::Denied(
                "semantic sync cannot import this store's own commit stream",
            ));
        }
        if batch.through_seq < batch.after_seq {
            return Err(Error::Protocol(
                "semantic sync through_seq must not move backwards",
            ));
        }
        if batch.through_seq == batch.after_seq && !batch.events.is_empty() {
            return Err(Error::Protocol(
                "semantic sync events require cursor advancement",
            ));
        }
        let mut previous = batch.after_seq;
        for event in &batch.events {
            if event.seq <= previous || event.seq > batch.through_seq {
                return Err(Error::Protocol(
                    "semantic sync event sequence must be strictly increasing within the scanned cursor range",
                ));
            }
            if event.event_id.trim().is_empty()
                || event.kind.trim().is_empty()
                || event.entity_type.trim().is_empty()
                || event.entity_id.trim().is_empty()
            {
                return Err(Error::Protocol(
                    "semantic sync event identity fields must be nonempty",
                ));
            }
            if json(event)?.len() > 256 * 1024 {
                return Err(Error::Limit("semantic sync event exceeds 256 KiB"));
            }
            previous = event.seq;
        }

        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let current: Option<u64> = db(tx
            .query_row(
                "SELECT last_source_seq FROM semantic_sync_cursors WHERE federation_id=?1 AND source_store_id=?2",
                params![lease.federation_id, batch.source_store_id],
                |r| r.get(0),
            )
            .optional())?;
        let current = current.unwrap_or(0);

        if batch.through_seq <= current {
            for event in &batch.events {
                let stored: Option<(String, String)> = db(tx
                    .query_row(
                        "SELECT source_event_id,event_sha256 FROM semantic_sync_inbox WHERE federation_id=?1 AND source_store_id=?2 AND source_seq=?3",
                        params![lease.federation_id, batch.source_store_id, event.seq],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional())?;
                let expected = semantic_event_hash(event)?;
                if stored.as_ref() != Some(&(event.event_id.clone(), expected)) {
                    return Err(Error::Conflict(
                        "semantic sync retry differs from already imported source facts",
                    ));
                }
            }
            return Ok(SemanticSyncApply {
                federation_id: lease.federation_id,
                source_store_id: batch.source_store_id.clone(),
                through_seq: current,
                imported: 0,
                reused: true,
            });
        }

        if batch.after_seq != current {
            return Err(Error::Conflict(
                "semantic sync cursor changed; request a batch from the current cursor",
            ));
        }

        let imported_at = now();
        for event in &batch.events {
            let hash = semantic_event_hash(event)?;
            let conflicting: Option<u64> = db(tx
                .query_row(
                    "SELECT source_seq FROM semantic_sync_inbox WHERE federation_id=?1 AND source_store_id=?2 AND source_event_id=?3",
                    params![lease.federation_id, batch.source_store_id, event.event_id],
                    |r| r.get(0),
                )
                .optional())?;
            if conflicting.is_some_and(|seq| seq != event.seq) {
                return Err(Error::Conflict(
                    "semantic sync source event ID was rebound to another sequence",
                ));
            }
            db(tx.execute(
                "INSERT INTO semantic_sync_inbox(federation_id,source_store_id,source_seq,source_event_id,event_sha256,kind,entity_type,entity_id,actor,payload_json,source_created_at,imported_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                params![
                    lease.federation_id,
                    batch.source_store_id,
                    event.seq,
                    event.event_id,
                    hash,
                    event.kind,
                    event.entity_type,
                    event.entity_id,
                    event.actor,
                    json(&event.payload)?,
                    event.created_at,
                    imported_at
                ],
            ))?;
        }
        let last_event_id = batch.events.last().map(|event| event.event_id.as_str());
        db(tx.execute(
            "INSERT INTO semantic_sync_cursors(federation_id,source_store_id,last_source_seq,last_event_id,updated_at) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(federation_id,source_store_id) DO UPDATE SET last_source_seq=excluded.last_source_seq,last_event_id=excluded.last_event_id,updated_at=excluded.updated_at",
            params![
                lease.federation_id,
                batch.source_store_id,
                batch.through_seq,
                last_event_id,
                imported_at
            ],
        ))?;
        let txid = tx_id()?;
        commit_event(
            &tx,
            &txid,
            "semantic_sync.applied",
            "semantic_sync_cursor",
            &format!("{}:{}", lease.federation_id, batch.source_store_id),
            None,
            serde_json::json!({
                "federation_id":lease.federation_id,
                "source_store_id":batch.source_store_id,
                "through_seq":batch.through_seq,
                "imported":batch.events.len()
            }),
        )?;
        db(tx.commit())?;
        Ok(SemanticSyncApply {
            federation_id: lease.federation_id,
            source_store_id: batch.source_store_id.clone(),
            through_seq: batch.through_seq,
            imported: batch.events.len(),
            reused: false,
        })
    }

    pub fn semantic_sync_inbox(
        &self,
        actor: &PrincipalId,
        federation_id: &str,
        source_store_id: &str,
        after_seq: u64,
        limit: usize,
    ) -> Result<Vec<CommitEvent>> {
        if limit == 0 || limit > 512 {
            return Err(Error::Limit("semantic sync inbox batch must be 1..512"));
        }
        let _ = self.domain_federation(actor, federation_id)?;
        let c = self.connection()?;
        let mut q = db(c.prepare(
            "SELECT source_seq,source_event_id,kind,entity_type,entity_id,actor,payload_json,source_created_at FROM semantic_sync_inbox WHERE federation_id=?1 AND source_store_id=?2 AND source_seq>?3 ORDER BY source_seq LIMIT ?4",
        ))?;
        let rows = db(q.query_map(
            params![federation_id, source_store_id, after_seq, limit as i64],
            |r| {
                Ok((
                    r.get::<_, u64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, i64>(7)?,
                ))
            },
        ))?;
        let mut out = Vec::new();
        for row in rows {
            let (seq, event_id, kind, entity_type, entity_id, event_actor, payload, created_at) =
                db(row)?;
            out.push(CommitEvent {
                seq,
                event_id,
                kind,
                entity_type,
                entity_id,
                actor: event_actor,
                payload: decode(&payload)?,
                created_at,
            });
        }
        Ok(out)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_semantic_materialization_policy(
        &self,
        actor: &PrincipalId,
        federation_id: &str,
        source_store_id: &str,
        event_kind: &str,
        entity_type: &str,
        entity_id: &str,
    ) -> Result<SemanticMaterializationPolicyResult> {
        for value in [
            federation_id,
            source_store_id,
            event_kind,
            entity_type,
            entity_id,
        ] {
            label(value, 256)?;
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (domain_id, user) =
            semantic_materialization_authority(&tx, actor, federation_id, true, true)?;
        authority::require_domain_authority_write(&tx, &domain_id)?;
        let evidence_exists: bool = db(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM semantic_sync_inbox WHERE federation_id=?1 AND source_store_id=?2 AND kind=?3 AND entity_type=?4 AND entity_id=?5)",
            params![federation_id, source_store_id, event_kind, entity_type, entity_id],
            |r| r.get(0),
        ))?;
        if !evidence_exists {
            return Err(Error::Denied(
                "semantic materialization policy must select already imported evidence",
            ));
        }
        let existing: Option<String> = db(tx
            .query_row(
                "SELECT policy_id FROM semantic_materialization_policies WHERE federation_id=?1 AND source_store_id=?2 AND event_kind=?3 AND entity_type=?4 AND entity_id=?5 AND status='active'",
                params![federation_id, source_store_id, event_kind, entity_type, entity_id],
                |r| r.get(0),
            )
            .optional())?;
        if let Some(policy_id) = existing {
            drop(tx);
            return Ok(SemanticMaterializationPolicyResult {
                policy: semantic_materialization_policy_row(&c, &policy_id)?,
                reused: true,
            });
        }
        let policy_id = id("smp")?;
        let created = now();
        db(tx.execute(
            "INSERT INTO semantic_materialization_policies(policy_id,federation_id,local_domain_id,source_store_id,event_kind,entity_type,entity_id,status,revision,created_by_user_id,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,'active',1,?8,?9,?9)",
            params![policy_id, federation_id, domain_id, source_store_id, event_kind, entity_type, entity_id, user, created],
        ))?;
        let txid = tx_id()?;
        commit_event(
            &tx,
            &txid,
            "semantic_materialization.policy_created",
            "semantic_materialization_policy",
            &policy_id,
            Some(actor),
            serde_json::json!({
                "domain_id":domain_id,
                "federation_id":federation_id,
                "source_store_id":source_store_id,
                "event_kind":event_kind,
                "entity_type":entity_type,
                "entity_id":entity_id,
                "policy_revision":1
            }),
        )?;
        db(tx.commit())?;
        Ok(SemanticMaterializationPolicyResult {
            policy: semantic_materialization_policy_row(&c, &policy_id)?,
            reused: false,
        })
    }

    pub fn semantic_materialization_policies(
        &self,
        actor: &PrincipalId,
        federation_id: &str,
    ) -> Result<Vec<SemanticMaterializationPolicy>> {
        let c = self.connection()?;
        let _ = semantic_materialization_authority(&c, actor, federation_id, false, false)?;
        let mut q = db(c.prepare(
            "SELECT policy_id FROM semantic_materialization_policies WHERE federation_id=?1 ORDER BY created_at,policy_id LIMIT 512",
        ))?;
        let ids = db(db(q.query_map([federation_id], |r| r.get::<_, String>(0)))?
            .collect::<rusqlite::Result<Vec<_>>>())?;
        ids.iter()
            .map(|policy_id| semantic_materialization_policy_row(&c, policy_id))
            .collect()
    }

    pub fn revoke_semantic_materialization_policy(
        &self,
        actor: &PrincipalId,
        policy_id: &str,
    ) -> Result<SemanticMaterializationPolicy> {
        label(policy_id, 128)?;
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let policy = semantic_materialization_policy_row(&tx, policy_id)?;
        let (domain_id, _) =
            semantic_materialization_authority(&tx, actor, &policy.federation_id, true, false)?;
        authority::require_domain_authority_write(&tx, &domain_id)?;
        if policy.status == "active" {
            let revoked = now();
            db(tx.execute(
                "UPDATE semantic_materialization_policies SET status='revoked',revision=revision+1,updated_at=?1,revoked_at=?1 WHERE policy_id=?2 AND status='active'",
                params![revoked, policy_id],
            ))?;
            let txid = tx_id()?;
            commit_event(
                &tx,
                &txid,
                "semantic_materialization.policy_revoked",
                "semantic_materialization_policy",
                policy_id,
                Some(actor),
                serde_json::json!({
                    "domain_id":domain_id,
                    "federation_id":policy.federation_id,
                    "previous_revision":policy.revision,
                    "new_revision":policy.revision.saturating_add(1)
                }),
            )?;
        }
        db(tx.commit())?;
        semantic_materialization_policy_row(&c, policy_id)
    }

    pub fn materialize_semantic_fact(
        &self,
        actor: &PrincipalId,
        policy_id: &str,
        source_seq: u64,
    ) -> Result<SemanticMaterializeResult> {
        if source_seq == 0 {
            return Err(Error::Config(
                "semantic materialization source sequence must be positive".into(),
            ));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let policy = semantic_materialization_policy_row(&tx, policy_id)?;
        let (domain_id, user) =
            semantic_materialization_authority(&tx, actor, &policy.federation_id, true, true)?;
        authority::require_domain_authority_write(&tx, &domain_id)?;
        if policy.status != "active" {
            return Err(Error::Denied(
                "semantic materialization policy is not active",
            ));
        }
        let inbox: Option<(String, String, String, String, String, Option<String>, String, i64)> =
            db(tx
                .query_row(
                    "SELECT source_event_id,event_sha256,kind,entity_type,entity_id,actor,payload_json,source_created_at FROM semantic_sync_inbox WHERE federation_id=?1 AND source_store_id=?2 AND source_seq=?3",
                    params![policy.federation_id, policy.source_store_id, source_seq],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)),
                )
                .optional())?;
        let Some((
            source_event_id,
            source_event_sha256,
            source_kind,
            source_entity_type,
            source_entity_id,
            source_actor,
            source_payload_json,
            source_created_at,
        )) = inbox
        else {
            return Err(Error::Denied(
                "semantic materialization source event is not present in the immutable inbox",
            ));
        };
        if source_kind != policy.event_kind
            || source_entity_type != policy.entity_type
            || source_entity_id != policy.entity_id
        {
            return Err(Error::Denied(
                "semantic materialization policy does not select this source event",
            ));
        }
        let source_payload: serde_json::Value = decode(&source_payload_json)?;
        let source_event = CommitEvent {
            seq: source_seq,
            event_id: source_event_id.clone(),
            kind: source_kind.clone(),
            entity_type: source_entity_type.clone(),
            entity_id: source_entity_id.clone(),
            actor: source_actor.clone(),
            payload: source_payload.clone(),
            created_at: source_created_at,
        };
        if semantic_event_hash(&source_event)? != source_event_sha256 {
            return Err(Error::Storage(
                "semantic materialization source hash no longer matches immutable evidence",
            ));
        }
        let existing: Option<String> = db(tx
            .query_row(
                "SELECT materialization_id FROM semantic_materialized_facts WHERE federation_id=?1 AND source_store_id=?2 AND source_seq=?3",
                params![policy.federation_id, policy.source_store_id, source_seq],
                |r| r.get(0),
            )
            .optional())?;
        if let Some(materialization_id) = existing {
            let existing = semantic_materialized_fact_row(&tx, &materialization_id)?;
            if existing.source_event_id != source_event_id
                || existing.source_event_sha256 != source_event_sha256
            {
                return Err(Error::Conflict(
                    "semantic materialization source identity conflicts with an existing local fact",
                ));
            }
            drop(tx);
            return Ok(SemanticMaterializeResult {
                fact: semantic_materialized_fact_row(&c, &materialization_id)?,
                reused: true,
            });
        }
        let materialization_id = id("smf")?;
        let materialized_at = now();
        db(tx.execute(
            "INSERT INTO semantic_materialized_facts(materialization_id,local_domain_id,federation_id,source_store_id,source_seq,source_event_id,source_event_sha256,source_kind,source_entity_type,source_entity_id,source_actor,source_payload_json,source_created_at,policy_id,policy_revision,materialized_by_user_id,materialized_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
            params![materialization_id, domain_id, policy.federation_id, policy.source_store_id, source_seq, source_event_id, source_event_sha256, source_kind, source_entity_type, source_entity_id, source_actor, source_payload_json, source_created_at, policy.id, policy.revision, user, materialized_at],
        ))?;
        let txid = tx_id()?;
        commit_event(
            &tx,
            &txid,
            "semantic_materialization.fact_created",
            "semantic_materialized_fact",
            &materialization_id,
            Some(actor),
            serde_json::json!({
                "domain_id":domain_id,
                "federation_id":policy.federation_id,
                "source_store_id":policy.source_store_id,
                "source_seq":source_seq,
                "source_event_id":source_event_id,
                "source_event_sha256":source_event_sha256,
                "source_kind":source_kind,
                "source_entity_type":source_entity_type,
                "source_entity_id":source_entity_id,
                "policy_id":policy.id,
                "policy_revision":policy.revision
            }),
        )?;
        db(tx.commit())?;
        Ok(SemanticMaterializeResult {
            fact: semantic_materialized_fact_row(&c, &materialization_id)?,
            reused: false,
        })
    }

    pub fn semantic_materialized_facts(
        &self,
        actor: &PrincipalId,
        federation_id: &str,
        source_store_id: &str,
        after_seq: u64,
        limit: usize,
    ) -> Result<Vec<SemanticMaterializedFact>> {
        if limit == 0 || limit > 512 {
            return Err(Error::Limit(
                "semantic materialized fact batch must be 1..512",
            ));
        }
        let c = self.connection()?;
        let _ = semantic_materialization_authority(&c, actor, federation_id, false, false)?;
        let mut q = db(c.prepare(
            "SELECT materialization_id FROM semantic_materialized_facts WHERE federation_id=?1 AND source_store_id=?2 AND source_seq>?3 ORDER BY source_seq LIMIT ?4",
        ))?;
        let ids = db(db(q.query_map(
            params![federation_id, source_store_id, after_seq, limit as i64],
            |r| r.get::<_, String>(0),
        ))?
        .collect::<rusqlite::Result<Vec<_>>>())?;
        ids.iter()
            .map(|materialization_id| semantic_materialized_fact_row(&c, materialization_id))
            .collect()
    }

    pub fn recovery_hints(
        &self,
        actor: &PrincipalId,
        session: Option<&str>,
    ) -> Result<Vec<RecoveryHint>> {
        let c = self.connection()?;
        let sql = if session.is_some() {
            "SELECT id,operation_id,session_id,branch_id,kind,severity,message,action_json,created_at FROM recovery_hints WHERE state='open' AND session_id=?1 ORDER BY created_at,id LIMIT 128"
        } else {
            "SELECT id,operation_id,session_id,branch_id,kind,severity,message,action_json,created_at FROM recovery_hints WHERE state='open' ORDER BY created_at,id LIMIT 128"
        };
        let mut q = db(c.prepare(sql))?;
        let map = |r: &rusqlite::Row<'_>| {
            rusqlite::Result::Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, i64>(8)?,
            ))
        };
        let rows = if let Some(s) = session {
            db(q.query_map([s], map))?.collect::<rusqlite::Result<Vec<_>>>()
        } else {
            db(q.query_map([], map))?.collect::<rusqlite::Result<Vec<_>>>()
        };
        let mut out = Vec::new();
        for row in db(rows)? {
            let (
                id,
                operation_id,
                session_id,
                branch_id,
                kind,
                severity,
                message,
                action,
                created_at,
            ) = row;
            if authorize(&c, &session_id, actor, false).is_err() {
                continue;
            }
            out.push(RecoveryHint {
                id,
                operation_id,
                session_id,
                branch_id,
                kind,
                severity,
                message,
                actions: decode(&action)?,
                created_at,
            });
        }
        Ok(out)
    }

    fn preflight_interactive_retry_in(
        &self,
        tx: &Connection,
        actor: &PrincipalId,
        session: &str,
        operation: &str,
    ) -> Result<()> {
        let branch = require_retry_admission_in(tx, actor, session, operation)?;
        require_retry_inputs_in(tx, session, operation, None)?;
        let info = session_in(tx, session)?;
        if context::needs_reconciliation_in(tx, &info)? {
            return Err(Error::Denied("inspect unresolved effects before retrying"));
        }
        if self.inner.chat_budgets.get().is_none() {
            return Ok(());
        }
        // Before the fork, check the latest Agent plus the operation's origin and pipeline.
        if let Some(block) = self.chat_budget_block(
            tx,
            crate::chat_budget::ChatStep {
                session,
                branch: &branch,
                turn: info.next_turn,
                actor,
                retry: Some(operation),
            },
            now(),
        )? {
            return Err(block.reason);
        }
        Ok(())
    }

    /// Preview one Turn's interactive offer, not authority to retry.
    /// A hintless Turn may fall back to a fresh submission only if that
    /// would not silently discard an update or inherited context.
    pub fn interactive_retry_for_turn(
        &self,
        actor: &PrincipalId,
        session: &str,
        turn: u64,
    ) -> Result<Option<DurableOperation>> {
        self.interactive_retry_for_turn_with_ceilings(
            actor,
            session,
            turn,
            RetryCeilings::default(),
        )
    }

    fn interactive_retry_for_turn_with_ceilings(
        &self,
        actor: &PrincipalId,
        session: &str,
        turn: u64,
        ceilings: RetryCeilings,
    ) -> Result<Option<DurableOperation>> {
        self.read_agent_snapshot(|tx| {
            authorize(tx, session, actor, false)?;
            // Turn IDs are Session-wide. Only this attempt's Run counts;
            // a concurrent attachment conflict must veto its retry offer.
            let hint: Option<(String, Option<bool>)> = db(tx
                .query_row(
                    "SELECT r.operation_id,min(h.kind='retry_available' AND h.state='open')
                 FROM runs r LEFT JOIN recovery_hints h ON h.session_id=r.session_id
                   AND h.operation_id=r.operation_id AND json_extract(h.action_json,'$.run_id')=r.id
                 WHERE r.session_id=?1 AND r.turn_id=?2 GROUP BY r.operation_id",
                    params![session, turn],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional())?;
            let Some((id, offered)) = hint else {
                // An inherited Turn has no Run in the destination Session.
                let inherited: bool = db(tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM audit WHERE session_id=?1
                     AND action='agent.history_inherited')",
                    [session],
                    |row| row.get(0),
                ))?;
                if inherited {
                    return Err(Error::Denied("retry requires the original Turn's Run"));
                }
                return Ok(None);
            };
            let Some(offered) = offered else {
                let attempts = require_retry_inputs_in(tx, session, &id, None)?;
                // Ok(None) permits a fresh submission. Never use it to evade a live limit.
                if ceilings != RetryCeilings::default() {
                    let op = Self::durable_operation_in(tx, actor, &id)?;
                    ceilings.require_in(tx, &id, &op.retry_policy.mode, attempts, now())?;
                }
                return Ok(None);
            };
            let op = Self::durable_operation_in(tx, actor, &id)?;
            check_interactive_retry(
                actor,
                op.identity.actor.as_str(),
                &op.retry_policy,
                &op.state,
            )?;
            op.retry_policy
                .require_retry_in(tx, &id, op.attempts, ceilings, now())?;
            if !offered {
                return Err(Error::Denied("Turn does not offer an interactive retry"));
            }
            self.preflight_interactive_retry_in(tx, actor, session, &id)?;
            Ok(Some(op))
        })
    }

    pub fn durable_operation(
        &self,
        actor: &PrincipalId,
        operation: &str,
    ) -> Result<DurableOperation> {
        let c = self.connection()?;
        Self::durable_operation_in(&c, actor, operation)
    }

    fn durable_operation_in(
        c: &Connection,
        actor: &PrincipalId,
        operation: &str,
    ) -> Result<DurableOperation> {
        let row=db(c.query_row("SELECT o.session_id,o.origin_branch_id,o.origin_head,o.origin_revision,n.payload,o.identity_json,o.routing_operation_id,o.retry_policy_json,o.state,(SELECT count(*) FROM llm_attempts a WHERE a.operation_id=o.id),(SELECT count(*) FROM llm_attempts a WHERE a.operation_id=o.id AND a.dispatch_state='unknown'),(SELECT due_at FROM retry_schedules rs WHERE rs.operation_id=o.id AND rs.state='scheduled') FROM llm_operations o JOIN nodes n ON n.id=o.prompt_node WHERE o.id=?1",[operation],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,u64>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?,r.get::<_,Option<String>>(6)?,r.get::<_,String>(7)?,r.get::<_,String>(8)?,r.get::<_,u32>(9)?,r.get::<_,u32>(10)?,r.get::<_,Option<i64>>(11)?))).optional())?.ok_or(Error::Denied("operation unavailable or not permitted"))?;
        authorize(c, &row.0, actor, false)?;
        let payload: serde_json::Value = decode(&row.4)?;
        Ok(DurableOperation {
            id: operation.into(),
            session_id: row.0,
            branch_id: row.1,
            origin_head: row.2,
            origin_revision: row.3,
            prompt: payload
                .get("prompt")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_owned(),
            identity: decode(&row.5)?,
            routing_operation_id: row.6,
            retry_policy: decode(&row.7)?,
            state: row.8,
            attempts: row.9,
            unknown_attempts: row.10,
            next_retry_at: row.11,
        })
    }
    /// Record the original actor's explicit confirmation for the next attempt.
    /// The trusted host must confirm before binding: recovery can also create
    /// a waiting_user schedule. Neither operation dispatches a provider.
    pub fn authorize_retry(
        &self,
        actor: &PrincipalId,
        operation: &str,
    ) -> Result<DurableOperation> {
        self.authorize_retry_with_ceilings(actor, operation, None, RetryCeilings::default())
    }

    fn authorize_retry_with_ceilings(
        &self,
        actor: &PrincipalId,
        operation: &str,
        expected_session: Option<&str>,
        ceilings: RetryCeilings,
    ) -> Result<DurableOperation> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (session, state, policy, original) = retryable_operation_in(&tx, actor, operation)?;
        if expected_session.is_some_and(|expected| expected != session) {
            return Err(Error::Denied(
                "retry operation belongs to a different Session",
            ));
        }
        check_interactive_retry(actor, &original, &policy, &state)?;
        let attempts: u32 = db(tx.query_row(
            "SELECT count(*) FROM llm_attempts WHERE operation_id=?1",
            [operation],
            |r| r.get(0),
        ))?;
        policy.require_retry_in(&tx, operation, attempts, ceilings, now())?;
        self.preflight_interactive_retry_in(&tx, actor, &session, operation)?;
        // A server wait can rule out the offer even before the window closes.
        if policy.max_elapsed_ms.is_some() || ceilings.max_elapsed_ms.is_some() {
            let withheld: bool = db(tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM recovery_hints WHERE session_id=?1 AND operation_id=?2
                 AND kind<>'retry_available' AND state='open')",
                params![session, operation],
                |row| row.get(0),
            ))?;
            if withheld {
                return Err(Error::Denied("operation has no interactive retry offer"));
            }
        }
        let next = attempts + 1;
        db(tx.execute("INSERT INTO retry_schedules(operation_id,generation,state,next_attempt_no,updated_at) VALUES(?1,1,'waiting_user',?2,?3) ON CONFLICT(operation_id) DO UPDATE SET generation=generation+1,state='waiting_user',next_attempt_no=excluded.next_attempt_no,claimed_by_client=NULL,claim_generation=NULL,updated_at=excluded.updated_at",params![operation,next,now()]))?;
        let txid = tx_id()?;
        commit_event(
            &tx,
            &txid,
            "llm.retry_authorized",
            "llm_operation",
            operation,
            Some(actor),
            serde_json::json!({"session_id":session,"next_attempt":next}),
        )?;
        db(tx.commit())?;
        drop(c);
        self.durable_operation(actor, operation)
    }
    pub fn schedule_autonomous_retry(
        &self,
        actor: &PrincipalId,
        operation: &str,
        now_micros: i64,
    ) -> Result<DurableOperation> {
        self.rearm_retry(actor, operation, now_micros, None)
    }

    pub(crate) fn rearm_retry(
        &self,
        actor: &PrincipalId,
        operation: &str,
        now_micros: i64,
        funding: Option<Funding<'_>>,
    ) -> Result<DurableOperation> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let (session, state, p, original) = retryable_operation_in(&tx, actor, operation)?;
        require_retry_actor(actor, &original)?;
        p.validate()?;
        if !matches!(p.mode, RetryMode::Autonomous) {
            return Err(Error::Denied(
                "interactive operation requires user-confirmed retry",
            ));
        }
        if !p.retry_unknown
            || !matches!(state.as_str(), "interrupted" | "failed" | "needs_attention")
        {
            return Err(Error::Conflict(
                "autonomous retry policy does not permit this outcome",
            ));
        }
        let attempts: u32 = db(tx.query_row(
            "SELECT count(*) FROM llm_attempts WHERE operation_id=?1",
            [operation],
            |r| r.get(0),
        ))?;
        if attempts >= p.max_attempts {
            return Err(Error::Conflict("autonomous retry policy exhausted"));
        }
        if context::needs_reconciliation_in(&tx, &session_in(&tx, &session)?)? {
            return Err(Error::Denied(
                "inspect unresolved effects before scheduling an autonomous retry",
            ));
        }
        let mut floor = 0;
        let mut limits = RetryCeilings::default();
        if let Some(observation) = &funding {
            limits = observation.hold.handle.retry_ceilings();
            floor = observation.require_in(&tx, operation, attempts)?;
        } else {
            // Explicit rescheduling is for the existing post-inspection path.
            // Do not turn a live credit/credential/Stop hold, an attachment
            // conflict or a cancelled schedule into a fresh autonomous retry.
            // An older effects hint cannot restore a terminal failure's lost classification.
            let inspected: bool = db(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM runs r JOIN recovery_hints h ON h.operation_id=r.operation_id
              AND json_extract(h.action_json,'$.run_id')=r.id
             WHERE r.operation_id=?1 AND r.attempt_no=?2 AND r.status='interrupted'
               AND r.attach_status='attached' AND h.kind='effects_unknown'
               AND NOT EXISTS(SELECT 1 FROM run_events e WHERE e.run_id=r.id AND e.kind='invocation_finished'
                   AND json_extract(e.payload,'$.record.outcome') IN ('failed_or_cancelled','stream_rejected'))
               AND NOT EXISTS(SELECT 1 FROM retry_schedules WHERE operation_id=?1))",
            params![operation,attempts], |r| r.get(0)))?;
            if !inspected {
                return Err(Error::Conflict(
                    "no interrupted autonomous attempt awaits post-inspection scheduling",
                ));
            }
        }
        require_retry_inputs_in(&tx, &session, operation, None)?;
        let at = if p.max_elapsed_ms.is_some() {
            now_micros.max(now())
        } else {
            now_micros
        };
        let due = p.due_at(at, attempts).max(floor);
        p.require_retry_in(&tx, operation, attempts, limits, due)?;
        if let Some(observation) = funding {
            observation.hold.selection.revalidate()?;
            db(tx.execute("UPDATE recovery_hints SET state='resolved',resolved_at=?2 WHERE id=?1 AND state='open'",
                params![observation.hold.hint.id, now()]))?;
        }
        db(tx.execute("INSERT INTO retry_schedules(operation_id,generation,state,due_at,next_attempt_no,updated_at) VALUES(?1,1,'scheduled',?2,?3,?4) ON CONFLICT(operation_id) DO UPDATE SET generation=generation+1,state='scheduled',due_at=excluded.due_at,next_attempt_no=excluded.next_attempt_no,claimed_by_client=NULL,claim_generation=NULL,updated_at=excluded.updated_at",params![operation,due,attempts+1,now()]))?;
        db(tx.execute(
            "UPDATE llm_operations SET state='retry_scheduled' WHERE id=?1",
            [operation],
        ))?;
        let hint = id("hint")?;
        db(tx.execute("INSERT INTO recovery_hints(id,operation_id,session_id,branch_id,kind,severity,message,action_json,state,created_at) SELECT ?1,id,session_id,origin_branch_id,'retry_scheduled','info','Autonomous retry is durably scheduled; no provider call has been repeated yet.',json_object('operation_id',id,'due_at',?2),'open',?3 FROM llm_operations WHERE id=?4",params![hint,due,now(),operation]))?;
        let txid = tx_id()?;
        commit_event(
            &tx,
            &txid,
            "llm.retry_scheduled",
            "llm_operation",
            operation,
            Some(actor),
            serde_json::json!({"session_id":session,"due_at":due,"next_attempt":attempts+1}),
        )?;
        db(tx.commit())?;
        drop(c);
        self.signal_event_wake();
        self.durable_operation(actor, operation)
    }
    /// Disarm a pending retry of this exact Turn, including a claim whose
    /// admission has not committed. Never cancel a later attempt or erase usage.
    pub fn stop_autonomous_retry(
        &self,
        actor: &PrincipalId,
        session: &str,
        turn: u64,
    ) -> Result<()> {
        self.stop_retry(actor, session, turn, RetryStop::Native(None))
    }

    fn stop_retry(
        &self,
        actor: &PrincipalId,
        session: &str,
        turn: u64,
        target: RetryStop<'_>,
    ) -> Result<()> {
        let mut connection = self.connection()?;
        let tx = db(connection
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate))?;
        authorize(&tx, session, actor, true)?;
        let expected = match target {
            RetryStop::Web(editor, branch) => {
                crate::coordination::require_journal_owner(
                    connection.process.as_ref(),
                    editor.owner_incarnation(),
                )?;
                editor.require_web_editor_in(&tx, branch)?;
                Some(branch.id.as_str())
            }
            RetryStop::Native(expected) => {
                crate::workspace_writer::require_workspace_writer_for_session(&tx, session)?;
                expected
            }
        };
        // Session-wide Stop has no pinned branch. Resolve the original Run,
        // then check Agent and Turn visibility before looking up any schedule.
        let run_branch;
        let branch = match expected {
            Some(branch) => branch,
            None => {
                run_branch = db(tx
                    .query_row(
                        "SELECT branch_id FROM runs WHERE session_id=?1 AND turn_id=?2",
                        params![session, turn],
                        |row| row.get::<_, String>(0),
                    )
                    .optional())?
                .ok_or(Error::Conflict("original Turn unavailable"))?;
                &run_branch
            }
        };
        let key = crate::agent_owner::AgentKey::new(session, branch);
        let ScheduledAttempt { operation, .. } = scheduled_attempt_in(&tx, actor, key, turn)?;
        cancel_schedule_in(&tx, &operation)?;
        crate::agent_owner::changed(&tx, key)?;
        self.commit_and_wake(tx)
    }

    /// Claim the earliest eligible due retry across Sessions. A blocked
    /// Session retains its place; if none can run, return the first block.
    /// Claiming is not provider dispatch; the caller must bind the returned
    /// operation to the next admitted run before making any model call.
    pub fn claim_due_autonomous_retry(
        &self,
        actor: &PrincipalId,
        client_id: &str,
        at: i64,
    ) -> Result<Option<RetryClaim>> {
        self.claim_retry(actor, client_id, at, None, RetryCeilings::default(), None)
    }

    // Shared by the read-only wake calculation and the actual claim writer.
    fn review_retry_in(
        &self,
        tx: &Connection,
        actor: &PrincipalId,
        operation: &str,
        ceilings: RetryCeilings,
        startup: Option<StartupProof>,
    ) -> Result<(RetryPolicy, Option<ChatBudgetBlock>)> {
        let (session, _, policy, original) = retryable_operation_in(tx, actor, operation)?;
        require_retry_actor(actor, &original)?;
        policy.validate()?;
        if let Some(proof) = startup {
            require_startup_in(tx, operation, &policy, ceilings, proof)?;
        }
        crate::workspace_writer::require_workspace_writer_for_session(tx, &session)?;
        let branch = require_retry_admission_in(tx, actor, &session, operation)?;
        if startup.and_then(StartupProof::tool_turn).is_none() {
            if !policy.permits_claim_in(tx, operation)? {
                return Err(Error::Denied("operation has no autonomous retry authority"));
            }
            require_retry_inputs_in(tx, &session, operation, None)?;
        }
        let info = session_in(tx, &session)?;
        if context::needs_reconciliation_in(tx, &info)? {
            return Err(Error::Denied(
                "inspect unresolved effects before claiming an autonomous retry",
            ));
        }
        let block = self.chat_budget_block(
            tx,
            crate::chat_budget::ChatStep {
                session: &session,
                branch: &branch,
                turn: info.next_turn,
                actor,
                retry: Some(operation),
            },
            now(),
        )?;
        Ok((policy, block))
    }

    fn claim_retry(
        &self,
        actor: &PrincipalId,
        client_id: &str,
        at: i64,
        target: Option<(crate::agent_owner::AgentKey<'_>, u64)>,
        ceilings: RetryCeilings,
        startup: Option<StartupProof>,
    ) -> Result<Option<RetryClaim>> {
        if client_id.is_empty() || client_id.len() > 128 {
            return Err(Error::Config("invalid retry client ID".into()));
        }
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        // A Run consumes its schedule atomically with attempt admission. Only
        // an exact, still-unconsumed claim from before exclusive acquisition
        // can be replaced. Never infer abandonment from a clock, PID or name.
        let (operation, prior_generation, expected, policy) = {
            let mut query = db(tx.prepare(&format!(
                "SELECT s.operation_id,s.generation,s.next_attempt_no,o.session_id
             FROM retry_schedules s
             JOIN llm_operations o ON o.id=s.operation_id
             JOIN runs r ON r.operation_id=o.id AND r.attempt_no=s.next_attempt_no-1
             WHERE s.due_at<=?1 AND o.actor=?2 AND o.state='retry_scheduled'
               AND coalesce(?7 < {RETRY_DEADLINE},1)
               AND r.attach_status='attached' AND r.status IN ('interrupted','failed')
               AND (?4 IS NULL OR (r.session_id=?4 AND r.branch_id=?5 AND r.turn_id=?6))
               AND (s.state='scheduled' OR (
                 s.state='claimed' AND s.claim_generation=s.generation AND ?3>0
                 AND (SELECT value FROM store_meta WHERE key='restore_generation')='1'
                 AND (SELECT c.seq<=?3 AND c.actor=o.actor
                       AND c.store_id=(SELECT value FROM store_meta WHERE key='store_id')
                       AND json_extract(c.payload_json,'$.client_id')=s.claimed_by_client
                       AND json_extract(c.payload_json,'$.generation')=s.generation
                      FROM commit_log c WHERE c.entity_type='llm_operation'
                       AND c.entity_id=o.id AND c.kind='llm.retry_claimed'
                      ORDER BY c.seq DESC LIMIT 1)))
             ORDER BY s.due_at,s.operation_id"
            )))?;
            let mut rows = db(query.query(params![
                at,
                actor.as_str(),
                self.inner.previous_owner_tail.get(),
                target.map(|(k, _)| k.session),
                target.map(|(k, _)| k.branch),
                target.map(|(_, t)| t),
                at.max(now()),
            ]))?;
            // Inspect only the first due candidate per Session. Don't mutate
            // a blocked claim, or let a later attempt jump past it.
            let mut blocked = BTreeSet::new();
            let mut first_block = None;
            loop {
                let Some(row) = db(rows.next())? else {
                    return first_block.map_or(Ok(None), Err);
                };
                if startup.is_some() && self.inner.mode != StoreMode::OwnerLock {
                    return Err(Error::Denied("startup retry requires the exclusive owner"));
                }
                let session = db(row.get_ref(3))?
                    .as_str()
                    .map_err(|_| Error::Storage("invalid retry Session"))?;
                if blocked.contains(session) {
                    continue;
                }
                let operation: String = db(row.get(0))?;
                let reason = match self.review_retry_in(&tx, actor, &operation, ceilings, startup) {
                    Ok((policy, None)) => {
                        break (
                            operation,
                            db(row.get::<_, i64>(1))?,
                            db(row.get::<_, u32>(2))?,
                            policy,
                        )
                    }
                    Ok((_, Some(block))) => block.reason,
                    Err(error @ (Error::Denied(_) | Error::Conflict(_))) => error,
                    Err(error) => return Err(error),
                };
                if target.is_some() {
                    return Err(reason);
                }
                first_block.get_or_insert(reason);
                blocked.insert(session.to_owned());
            }
        };
        let generation = prior_generation
            .checked_add(1)
            .ok_or(Error::Limit("retry generation exhausted"))?;
        let changed = db(tx.execute(
            "UPDATE retry_schedules SET state='claimed',claimed_by_client=?1,
             generation=?2,claim_generation=?2,updated_at=?3
             WHERE operation_id=?4 AND generation=?5 AND next_attempt_no=?6
               AND state IN ('scheduled','claimed')",
            params![
                client_id,
                generation,
                now(),
                operation,
                prior_generation,
                expected
            ],
        ))?;
        if changed != 1 {
            return Ok(None);
        }
        // Read in the claim transaction. A failed projection must not strand the claim.
        let operation = Self::durable_operation_in(&tx, actor, &operation)?;
        let next = operation
            .attempts
            .checked_add(1)
            .filter(|next| *next == expected && *next <= policy.max_attempts)
            .ok_or(Error::Conflict(
                "autonomous retry attempt changed or exhausted",
            ))?;
        policy.bounds().intersect(ceilings).require_in(
            &tx,
            &operation.id,
            &policy.mode,
            operation.attempts,
            at.max(now()),
        )?;
        let txid = tx_id()?;
        commit_event(
            &tx,
            &txid,
            "llm.retry_claimed",
            "llm_operation",
            &operation.id,
            Some(actor),
            serde_json::json!({"session_id":operation.session_id,"client_id":client_id,"generation":generation}),
        )?;
        db(tx.commit())?;
        Ok(Some(RetryClaim {
            operation,
            owner: self.downgrade(),
            fence: RetryFence {
                client: client_id.to_owned(),
                generation,
                next,
                ceilings,
                startup,
            },
        }))
    }
    /// Release just this acquisition. Advancing generation fences a late
    /// admission even when the next claimant uses the same client ID.
    pub fn abandon_retry_claim(&self, actor: &PrincipalId, claim: &RetryClaim) -> Result<()> {
        let mut c = self.connection()?;
        let tx = db(c.transaction_with_behavior(TransactionBehavior::Immediate))?;
        let op = claim.operation();
        if self.downgrade() != claim.owner || actor != &op.identity.actor {
            return Err(Error::Denied("retry requires its original Store and actor"));
        }
        authorize(&tx, &op.session_id, actor, true)?;
        let fence = &claim.fence;
        let changed = db(tx.execute(
            "UPDATE retry_schedules SET state='scheduled',generation=generation+1,
             claimed_by_client=NULL,claim_generation=NULL,updated_at=?1
             WHERE operation_id=?2 AND state='claimed' AND claimed_by_client=?3
             AND generation=?4 AND claim_generation=?4 AND next_attempt_no=?5
             AND generation<9223372036854775807",
            params![now(), op.id, fence.client, fence.generation, fence.next],
        ))?;
        if changed != 1 {
            return Err(Error::Conflict(
                "retry claim is no longer owned by this client",
            ));
        }
        db(tx.commit())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durable_retries_repeat_the_cap_or_switch_to_periodic_waits() {
        let mut policy = RetryPolicy {
            initial_backoff_ms: 2,
            max_backoff_ms: 5,
            max_attempts: 6,
            ..Default::default()
        };
        for (period, waits) in [(None, [2, 4, 5, 5, 5]), (Some(30), [2, 4, 5, 30, 30])] {
            policy.periodic_ms = period;
            policy.validate().unwrap();
            for (failed, ms) in (1..policy.max_attempts).zip(waits) {
                assert_eq!(policy.due_at(17, failed), 17 + ms * 1_000);
            }
        }
        policy.periodic_ms = Some(4);
        assert!(policy.validate().is_err());
        policy.periodic_ms = None;
        policy.initial_backoff_ms = 0;
        policy.validate().unwrap();
        assert_eq!(policy.due_at(17, 5), 17);
    }
}
