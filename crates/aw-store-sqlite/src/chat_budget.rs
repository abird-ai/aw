//! Atomic admission at InvocationStarted. Starts debit the attempt allowance;
//! the original invocation receipt holds bounded spend until settlement.
use crate::{db, store_scope::StoreScope, Error, PrincipalId, Result, SessionStore};
use aw_agent_core::budget::{ChatBudget, ChatLimit, ChatScope, Period};
use rusqlite::{params, Connection, OptionalExtension};
use std::sync::Arc;
use tokio::sync::watch;

/// Independent units, never estimates. None means no evidence for that unit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChatSpend {
    pub tokens: Option<u64>,
    pub usd_micros: Option<u64>,
}

impl ChatSpend {
    fn amount(self, limit: ChatLimit) -> Result<u64> {
        match limit {
            ChatLimit::Attempts(_) => Some(1),
            ChatLimit::Tokens(_) => self.tokens,
            ChatLimit::UsdMicros(_) => self.usd_micros,
        }
        .ok_or(Error::Denied(
            "hard chat budget requires a trusted executor bound for every attempt",
        ))
    }

    fn validate(self) -> Result<()> {
        if [self.tokens, self.usd_micros]
            .into_iter()
            .flatten()
            .any(|n| n > i64::MAX as u64)
        {
            return Err(Error::Limit("chat spend exceeds accounting range"));
        }
        Ok(())
    }
}

pub(crate) struct Limits {
    rules: Arc<[ChatBudget]>,
    adjustable: bool,
}

pub(crate) struct ChatBudgetPolicy {
    limits: watch::Sender<Limits>,
    maximum: ChatSpend,
}

impl ChatBudgetPolicy {
    /// On owner loss or restore the ceilings stand, but can no longer change.
    pub(crate) fn freeze(&self) {
        self.limits
            .send_if_modified(|limits| std::mem::take(&mut limits.adjustable));
    }

    pub(crate) fn changes(&self) -> watch::Receiver<Limits> {
        let mut wake = self.limits.subscribe();
        // The owner can drop between evaluating the rule and subscribing.
        if !wake.borrow().adjustable {
            wake.mark_changed();
        }
        wake
    }
}

/// Private capability retained by the trusted execution owner, not the Agent.
/// Settlement records authoritative costs, not permission to retry or spend.
pub struct ChatBudgetOwner {
    store: crate::WeakSessionStore,
    scope: StoreScope,
}

impl Drop for ChatBudgetOwner {
    fn drop(&mut self) {
        if let Some(store) = self.store.upgrade() {
            if let Some(policy) = store.inner.chat_budgets.get() {
                policy.freeze();
            }
        }
    }
}

pub(crate) fn require_owner_scope(c: &Connection, scope: &StoreScope) -> Result<()> {
    if StoreScope::load(c)? != *scope {
        return Err(Error::Conflict("chat budget owner no longer current"));
    }
    Ok(())
}

/// Owner-only totals, in the unit of `limit`. No second usage ledger.
#[derive(Debug)]
pub struct ChatBalance {
    pub scope: ChatScope,
    pub limit: ChatLimit,
    pub period: Period,
    pub default: bool,
    pub spent: u64,
    pub held: u64,
    /// Absent if some original dispatches lack a bound or a settlement.
    pub available: Option<u64>,
    pub renews_at: Option<i64>,
}

/// Installing owner's full report, including shared usage. Not a client view.
#[derive(Debug, Default)]
pub struct ChatBudgetStatus {
    pub balances: Vec<ChatBalance>,
    pub block: Option<ChatBudgetBlock>,
}

/// Private next-Turn projection. Renewals are UTC Unix microseconds, not a
/// promise of admission. Only the effective denial can describe a shared cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatBudgetView {
    Balance {
        scope: ChatScope,
        limit: ChatLimit,
        period: Period,
        used: u64,
        reserved: u64,
        /// None if accounting evidence is incomplete.
        remaining: Option<u64>,
        renews_at: Option<i64>,
    },
    Blocked {
        reason: &'static str,
        renews_at: Option<i64>,
    },
}

enum Report<'a> {
    Owner(&'a StoreScope, &'a mut Vec<ChatBalance>),
    Private(&'a mut Vec<ChatBudgetView>),
}

impl ChatBudgetOwner {
    fn store(&self) -> Result<SessionStore> {
        self.store
            .upgrade()
            .ok_or(Error::Conflict("chat budget owner closed"))
    }

    /// Owner-private policy snapshot. Retain this exact Arc as the revision
    /// for `update_limits`; edit a separate copy of the rules.
    pub fn rules(&self) -> Result<Arc<[ChatBudget]>> {
        let store = self.store()?;
        let writer = store.connection()?;
        require_owner_scope(&writer, &self.scope)?;
        let rules = store.chat_budget_policy()?.limits.borrow().rules.clone();
        Ok(rules)
    }

    /// Atomically replace amounts in installation order for this open Store.
    /// Pass the exact snapshot from `rules` or a prior successful update.
    /// Existing starts and holds stand; subsequent admissions recheck all caps.
    pub fn update_limits(
        &self,
        expected: &Arc<[ChatBudget]>,
        rules: &[ChatBudget],
    ) -> Result<Arc<[ChatBudget]>> {
        ChatBudget::validate_all(rules)?;
        let store = self.store()?;
        // Same writer as admission and restore. Arc identity fences even a
        // change back to identical amounts, without a durable policy revision.
        let writer = store.connection()?;
        require_owner_scope(&writer, &self.scope)?;
        let limits = &store.chat_budget_policy()?.limits;
        let current = limits.borrow().rules.clone();
        if !Arc::ptr_eq(&current, expected) {
            return Err(Error::Conflict("stale chat budget policy"));
        }
        if current.as_ref() == rules {
            return Ok(current);
        }
        // Build only permitted changes, then require an exact full match.
        let mut next = current;
        for (rule, proposed) in Arc::make_mut(&mut next).iter_mut().zip(rules) {
            if rule.limit.same_unit(proposed.limit) {
                rule.limit = proposed.limit;
            }
        }
        if next.as_ref() != rules {
            return Err(Error::Denied("only chat budget amounts can change"));
        }
        limits.send_modify(|value| value.rules = next.clone());
        Ok(next)
    }

    /// Observe the next ordinary Turn, including shared balances. Do not
    /// forward shared usage to a participant merely because they may submit.
    pub fn status(&self, handle: &crate::SessionHandle) -> Result<ChatBudgetStatus> {
        let store = self.store()?;
        if !store.shares_owner(&handle.store()) {
            return Err(Error::Denied("chat budget belongs to a different owner"));
        }
        let mut balances = Vec::new();
        let block = handle.next_budget(Some(Report::Owner(&self.scope, &mut balances)))?;
        Ok(ChatBudgetStatus { balances, block })
    }

    fn credit_hold<'a>(
        &'a self,
        handle: &'a crate::SessionHandle,
        hint: &'a crate::RecoveryHint,
        selection: &'a aw_agent_core::ProviderSelection,
    ) -> Result<(SessionStore, crate::durability::CreditHold<'a>)> {
        let store = self.store()?;
        if !store.shares_owner(&handle.store())
            || hint.session_id != handle.session_id()
            || selection.identity().actor != *handle.actor()
        {
            return Err(Error::Denied("provider observation is for another owner"));
        }
        Ok((
            store,
            crate::durability::CreditHold {
                scope: &self.scope,
                handle,
                hint,
                selection,
                branch: handle.branch()?,
            },
        ))
    }

    /// Read-only preflight for monitoring one credit hold. Check the saved
    /// destination and unknown invocation without projecting the prompt. Neither
    /// account-read authority nor a retry permit; rearm checks under the writer.
    pub fn check_provider_credit_hold(
        &self,
        handle: &crate::SessionHandle,
        hint: &crate::RecoveryHint,
        selection: &aw_agent_core::ProviderSelection,
        destination: &str,
    ) -> Result<()> {
        let (store, hold) = self.credit_hold(handle, hint, selection)?;
        store.read_agent_snapshot(|tx| {
            let (policy, attempts, floor) = hold.require_in(tx, Some(destination))?;
            let due = policy.due_at(crate::now(), attempts).max(floor);
            policy.require_retry_in(
                tx,
                &hint.operation_id,
                attempts,
                handle.retry_ceilings(),
                due,
            )
        })
    }

    /// Trusted host attestation after an authorized read-only funding check
    /// for this exact selection. Both receipt times are Unix microseconds;
    /// the depleted baseline must not predate the hold.
    /// Neither settles unknown spend nor grants authority to dispatch.
    pub fn provider_replenished(
        &self,
        handle: &crate::SessionHandle,
        hint: &crate::RecoveryHint,
        selection: &aw_agent_core::ProviderSelection,
        depleted_at: i64,
        observed_at: i64,
    ) -> Result<crate::DurableOperation> {
        let (store, hold) = self.credit_hold(handle, hint, selection)?;
        let funding = crate::durability::Funding {
            hold,
            depleted_at,
            observed_at,
        };
        store.rearm_retry(
            handle.actor(),
            &hint.operation_id,
            crate::now(),
            Some(funding),
        )
    }

    /// Settle a terminal invocation against its original dispatch period. Exact
    /// duplicates are inert. Missing amounts leave their reservations in place.
    pub fn settle(&self, session: &str, turn: u64, ordinal: u32, actual: ChatSpend) -> Result<()> {
        actual.validate()?;
        if actual == ChatSpend::default() {
            return Err(Error::Denied(
                "chat settlement requires an authoritative amount",
            ));
        }
        let store = self.store()?;
        let mut c = store.connection()?;
        let tx = db(c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate))?;
        require_owner_scope(&tx, &self.scope)?;
        let changed = db(tx.execute(
            "UPDATE invocation_receipts SET settled_tokens=coalesce(settled_tokens,?4),
                settled_usd_micros=coalesce(settled_usd_micros,?5)
             WHERE run_id=(SELECT id FROM runs WHERE session_id=?1 AND turn_id=?2)
               AND ordinal=?3 AND state<>'started'
               AND ((?4 IS NOT NULL AND settled_tokens IS NULL) OR (?5 IS NOT NULL AND settled_usd_micros IS NULL))
               AND (?4 IS NULL OR (reserved_tokens IS NOT NULL AND (settled_tokens IS NULL OR settled_tokens=?4)))
               AND (?5 IS NULL OR (reserved_usd_micros IS NOT NULL AND (settled_usd_micros IS NULL OR settled_usd_micros=?5)))",
            params![session, turn, ordinal, actual.tokens, actual.usd_micros],
        ))?;
        if changed == 1 {
            return store.commit_and_wake(tx);
        }
        // Duplicate receipts must not wake parked drivers. Only the no-write
        // path needs a second lookup, under the same writer.
        let duplicate: bool = db(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM invocation_receipts i JOIN runs r ON r.id=i.run_id
             WHERE r.session_id=?1 AND r.turn_id=?2 AND i.ordinal=?3 AND i.state<>'started'
               AND (?4 IS NULL OR (i.reserved_tokens IS NOT NULL AND i.settled_tokens=?4))
               AND (?5 IS NULL OR (i.reserved_usd_micros IS NOT NULL AND i.settled_usd_micros=?5)))",
            params![session, turn, ordinal, actual.tokens, actual.usd_micros],
            |row| row.get(0),
        ))?;
        if !duplicate {
            return Err(Error::Conflict(
                "missing, active or conflicting chat reservation",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ChatStep<'a> {
    pub session: &'a str,
    pub branch: &'a str,
    pub turn: u64,
    pub actor: &'a PrincipalId,
    pub retry: Option<&'a str>,
}

/// A current denial, not a reservation or a promise of future admission.
#[derive(Debug)]
pub struct ChatBudgetBlock {
    pub reason: Error,
    /// Recheck when a reservation settles, even without a scheduled reset.
    pub awaiting_settlement: bool,
    pub(crate) adjustable: bool,
    /// Latest applicable reset, in UTC Unix microseconds. None if any
    /// exhausted ceiling requires a policy change.
    pub renews_at: Option<i64>,
}

impl crate::SessionHandle {
    /// Check the next ordinary Turn in the current branch. No private usage
    /// counts or other principals' identifiers leave the budget owner.
    pub fn next_chat_budget_block(&self) -> Result<Option<ChatBudgetBlock>> {
        self.next_budget(None)
    }

    /// Inspect the next ordinary Turn without reserving it. Only the private
    /// owner sees balances, and only for this Session and Agent when all
    /// debits are their own. A single effective block, if any, comes last.
    pub fn chat_budget_status(&self) -> Result<Vec<ChatBudgetView>> {
        let mut rows = Vec::new();
        if let Some(block) = self.next_budget(Some(Report::Private(&mut rows)))? {
            let Error::Limit(reason) = block.reason else {
                return Err(block.reason);
            };
            rows.push(ChatBudgetView::Blocked {
                reason,
                renews_at: block.renews_at,
            });
        }
        Ok(rows)
    }

    fn next_budget(&self, report: Option<Report<'_>>) -> Result<Option<ChatBudgetBlock>> {
        let store = self.store();
        if store.inner.chat_budgets.get().is_none() {
            return Ok(None);
        }
        let branch = self.branch()?;
        let agent = crate::agent_owner::AgentKey::new(self.session_id(), &branch.id);
        store.read_agent_snapshot(|tx| store.next_budget_in(tx, self.actor(), agent, report))
    }
}

impl SessionStore {
    pub(crate) fn next_chat_budget_block_in(
        &self,
        tx: &Connection,
        actor: &PrincipalId,
        agent: crate::agent_owner::AgentKey<'_>,
    ) -> Result<Option<ChatBudgetBlock>> {
        if self.inner.chat_budgets.get().is_none() {
            return Ok(None);
        }
        self.next_budget_in(tx, actor, agent, None)
    }

    fn next_budget_in(
        &self,
        tx: &Connection,
        actor: &PrincipalId,
        agent: crate::agent_owner::AgentKey<'_>,
        mut report: Option<Report<'_>>,
    ) -> Result<Option<ChatBudgetBlock>> {
        let session = agent.session;
        crate::authorize(tx, session, actor, true)?;
        for permission in [crate::AgentPermission::View, crate::AgentPermission::Submit] {
            crate::agent_owner::authorize_permission(tx, actor, agent, permission)?;
        }
        let info = crate::session_in(tx, session)?;
        match &report {
            Some(Report::Owner(scope, _)) => require_owner_scope(tx, scope)?,
            // View + Submit alone only authorize the existing denial.
            Some(Report::Private(_))
                if info.owner != *actor || !private_audience(tx, session, actor)? =>
            {
                report = None;
            }
            _ => (),
        }
        self.evaluate_budget(
            tx,
            ChatStep {
                session,
                branch: agent.branch,
                turn: info.next_turn,
                actor,
                retry: None,
            },
            crate::now(),
            None,
            None,
            report,
        )
    }

    fn chat_budget_policy(&self) -> Result<&ChatBudgetPolicy> {
        self.inner
            .chat_budgets
            .get()
            .ok_or(Error::Conflict("chat budgets not installed"))
    }

    /// Install once before sharing the Store. A new owner must supply the
    /// policy again; usage lives in the original journal, not in this handle.
    pub fn install_chat_budgets(&self, rules: &[ChatBudget]) -> Result<()> {
        if rules.is_empty() {
            return Ok(());
        }
        self.install_bounded_chat_budgets(rules, ChatSpend::default())
            .map(drop)
    }

    /// Bind a configured runtime to its owner's policy. Empty configuration
    /// adds no limit and cannot clear a policy already installed by the host.
    pub fn ensure_chat_budgets(&self, rules: &[ChatBudget]) -> Result<()> {
        if rules.is_empty() {
            return Ok(());
        }
        if self.inner.chat_budgets.get().is_none() {
            match self.install_chat_budgets(rules) {
                Err(Error::Conflict(_)) => (), // Another installer may have won.
                result => return result,
            }
        }
        if self.chat_budget_policy()?.limits.borrow().rules.as_ref() == rules {
            Ok(())
        } else {
            Err(Error::Conflict(
                "execution owner has different chat budgets",
            ))
        }
    }

    /// The executor must enforce this maximum across *every* possible chat
    /// invocation, including hidden provider work and delegated calls. Do not
    /// use a user preference, average, price estimate or output cap as proof.
    /// Unsupported side calls fail closed under monetary or token ceilings.
    pub fn install_bounded_chat_budgets(
        &self,
        rules: &[ChatBudget],
        maximum: ChatSpend,
    ) -> Result<ChatBudgetOwner> {
        ChatBudget::validate_all(rules)?;
        maximum.validate()?;
        for rule in rules {
            maximum.amount(rule.limit)?;
        }
        if self.trusted_local_direct() {
            return Err(Error::Denied(
                "chat budgets require a single execution owner",
            ));
        }
        let writer = self.connection()?;
        let scope = StoreScope::load(&writer)?;
        // Budgeted execution has just one owner connection. These bindings
        // cannot outlive it, renew a lease, or authorize delivery on reopen.
        db(writer.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS chat_queue_holds (
                 scope_key TEXT PRIMARY KEY, generation INTEGER NOT NULL,
                 process_id TEXT NOT NULL, store_generation INTEGER NOT NULL,
                 session_id TEXT NOT NULL, branch_id TEXT NOT NULL,
                 turn_id INTEGER NOT NULL, actor TEXT NOT NULL
             ) WITHOUT ROWID;
             CREATE TEMP VIEW IF NOT EXISTS live_chat_queue_holds AS
             SELECT q.*,min(l.expires_at,coalesce(p.lease_expires_at,l.expires_at)) AS expires_at
             FROM chat_queue_holds q
             JOIN main.local_coordination_leases l ON l.scope_kind='write'
               AND l.scope_key=q.scope_key AND l.generation=q.generation
               AND l.holder_process_id=q.process_id AND l.store_generation=q.store_generation
             JOIN main.local_process_incarnations p ON p.process_id=q.process_id
               AND p.store_generation=q.store_generation
             WHERE l.state='active' AND p.state='active';",
        ))?;
        let (limits, _) = watch::channel(Limits {
            rules: Arc::from(rules),
            adjustable: true,
        });
        self.inner
            .chat_budgets
            .set(ChatBudgetPolicy { limits, maximum })
            .map_err(|_| Error::Conflict("chat budgets already installed"))?;
        Ok(ChatBudgetOwner {
            store: self.downgrade(),
            scope,
        })
    }

    pub(crate) fn hold_queue_budget_in(
        &self,
        c: &Connection,
        lease: &crate::LocalCoordinationLease,
        step: ChatStep<'_>,
    ) -> Result<()> {
        if self.inner.chat_budgets.get().is_some() {
            db(c.execute(
                "INSERT OR REPLACE INTO temp.chat_queue_holds
                 (scope_key,generation,process_id,store_generation,session_id,branch_id,turn_id,actor)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![lease.scope_key, lease.generation, lease.holder_process_id, lease.store_generation,
                        step.session, step.branch, step.turn, step.actor.as_str()],
            ))?;
        }
        Ok(())
    }

    pub(crate) fn chat_reservation(&self) -> ChatSpend {
        self.inner
            .chat_budgets
            .get()
            .map_or_else(ChatSpend::default, |p| p.maximum)
    }

    pub(crate) fn require_unmetered_model_allowed(&self) -> Result<()> {
        let Some(policy) = self.inner.chat_budgets.get() else {
            return Ok(());
        };
        if policy
            .limits
            .borrow()
            .rules
            .iter()
            .any(|r| !matches!(r.limit, ChatLimit::Attempts(_)))
        {
            return Err(Error::Denied(
                "hard chat budget cannot bound this auxiliary model call",
            ));
        }
        Ok(())
    }

    pub(crate) fn chat_budget_block(
        &self,
        c: &Connection,
        step: ChatStep<'_>,
        at: i64,
    ) -> Result<Option<ChatBudgetBlock>> {
        self.chat_budget_block_for(c, step, at, None)
    }

    /// Before native Run admission the original pipeline binding is still
    /// pending. Afterwards the immutable Run link covers retries and children.
    pub(crate) fn chat_budget_block_for(
        &self,
        c: &Connection,
        step: ChatStep<'_>,
        at: i64,
        pipeline: Option<(&str, &str)>,
    ) -> Result<Option<ChatBudgetBlock>> {
        self.evaluate_budget(c, step, at, pipeline, None, None)
    }

    /// Only the journal may exchange this Run's provisional slot for intent.
    pub(crate) fn invocation_budget_block(
        &self,
        c: &Connection,
        step: ChatStep<'_>,
        at: i64,
        run: &str,
    ) -> Result<Option<ChatBudgetBlock>> {
        self.evaluate_budget(c, step, at, None, Some(run), None)
    }

    fn evaluate_budget(
        &self,
        c: &Connection,
        step: ChatStep<'_>,
        at: i64,
        pipeline: Option<(&str, &str)>,
        replacing: Option<&str>,
        mut report: Option<Report<'_>>,
    ) -> Result<Option<ChatBudgetBlock>> {
        let Some(policy) = self.inner.chat_budgets.get() else {
            return Ok(None);
        };
        let (rules, adjustable) = {
            let limits = policy.limits.borrow();
            (limits.rules.clone(), limits.adjustable)
        };
        let (workspace, organization, project, has_queue_holds): (String, String, String, bool) =
            db(c.query_row(
                "SELECT s.workspace_id,w.domain_id,s.project_key,
                        EXISTS(SELECT 1 FROM temp.live_chat_queue_holds WHERE expires_at>?2)
                 FROM sessions s JOIN workspaces w ON w.workspace_id=s.workspace_id WHERE s.id=?1",
                params![step.session, at],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            ))?;
        // A stable user can submit as a legacy principal, a linked identity
        // or the canonical principal. Revocation must not erase past starts.
        let user_rule =
            |r: &ChatBudget| matches!(r.scope, ChatScope::User | ChatScope::UserWorkspace);
        let mut aliases = Vec::new();
        let stable = if rules.iter().any(user_rule) {
            crate::user_binding_for_principal(c, step.actor)?
                .map(|(user, _)| -> Result<_> {
                    if rules.iter().any(|r| user_rule(r) && r.id.is_some()) {
                        let mut query = db(c.prepare_cached(
                            "SELECT external_key FROM user_identities WHERE user_id=?1",
                        ))?;
                        let keys = db(query.query_map([&user], |r| r.get::<_, String>(0)))?;
                        for key in keys {
                            aliases.push(db(key)?);
                        }
                    }
                    crate::stable_user_principal(&user)
                })
                .transpose()?
        } else {
            None
        };
        let actor = stable.as_ref().unwrap_or(step.actor).as_str();
        // Use the original intent time. Do not admit starts in a rolled-back
        // period that would disappear as soon as the clock caught up.
        let latest: Option<i64> = if rules.iter().any(|r| r.period != Period::Total) {
            db(c.query_row(
                "SELECT max(created_at) FROM run_events WHERE kind='invocation_started'",
                [],
                |r| r.get(0),
            ))?
        } else {
            None
        };
        // A verified overrun invalidates that executor maximum, including
        // after renewal. Preserve the actual; a new owner must correct the bound.
        let overruns: ChatSpend = if policy.maximum != ChatSpend::default() {
            db(c.query_row("SELECT
                (SELECT max(settled_tokens) FROM invocation_receipts WHERE settled_tokens>reserved_tokens),
                (SELECT max(settled_usd_micros) FROM invocation_receipts WHERE settled_usd_micros>reserved_usd_micros)",
                [], |r| Ok(ChatSpend { tokens: r.get(0)?, usd_micros: r.get(1)? })))?
        } else {
            ChatSpend::default()
        };
        let mut blocked: Option<ChatBudgetBlock> = None;
        let mut check = |rule: &ChatBudget, id: &str, turn: u64| -> Result<()> {
            if !rule.applies(&rules, &workspace, |selector| {
                selector == id
                    || (rule.scope == ChatScope::Project
                        && std::path::Path::new(selector) == std::path::Path::new(id))
                    || (user_rule(rule) && aliases.iter().any(|alias| alias == selector))
            }) {
                return Ok(());
            }
            let (start, end) = rule.period.window(at)?;
            let maximum = policy.maximum.amount(rule.limit)?;
            let limit = rule.limit.amount();
            let impossible = limit == 0 || maximum > limit;
            let exceeded = match rule.limit {
                ChatLimit::Tokens(_) => overruns.tokens,
                ChatLimit::UsdMicros(_) => overruns.usd_micros,
                ChatLimit::Attempts(_) => None,
            }
            .is_some_and(|actual| actual > maximum);
            let rollback = end.is_some_and(|boundary| latest.is_some_and(|t| t >= boundary));
            // Even an undersized lifetime cap may be hiding a missing
            // reservation, which no amount change can repair.
            let lifetime_spend = end.is_none() && !matches!(rule.limit, ChatLimit::Attempts(_));
            // Match the resolved member, not the selector: an unqualified
            // rule can also bind a delegating Agent or ancestor Session.
            // A rolled-back window isn't current; the Store-wide timestamp
            // may only appear on the effective block.
            let private = !rollback
                && matches!(report, Some(Report::Private(_)))
                && match rule.scope {
                    ChatScope::Session => id == step.session,
                    ChatScope::Agent => id == step.branch,
                    _ => false,
                };
            let reporting = private || matches!(report, Some(Report::Owner(..)));
            let usage = if (exceeded || rollback || (impossible && !lifetime_spend)) && !reporting {
                Usage::default()
            } else {
                usage(
                    c,
                    rule,
                    id,
                    &workspace,
                    turn,
                    Window {
                        start,
                        checked_at: at,
                        has_queue_holds,
                        maximum,
                        replacing,
                        report: reporting,
                        private: private.then_some(step),
                    },
                )?
            };
            let available = (!usage.unknown)
                .then(|| limit.saturating_sub(usage.spent).saturating_sub(usage.held));
            let renews_at = if impossible || exceeded {
                None
            } else if rollback {
                latest
            } else {
                end
            };
            match &mut report {
                Some(Report::Owner(_, rows)) => rows.push(ChatBalance {
                    scope: rule.scope,
                    limit: rule.limit,
                    period: rule.period,
                    default: rule.default,
                    spent: usage.spent,
                    held: usage.held,
                    available,
                    renews_at: end,
                }),
                Some(Report::Private(rows)) if private && !usage.mixed => {
                    rows.push(ChatBudgetView::Balance {
                        scope: rule.scope,
                        limit: rule.limit,
                        period: rule.period,
                        used: usage.spent,
                        reserved: usage.held,
                        remaining: available,
                        renews_at,
                    });
                }
                _ => (),
            }
            if !impossible
                && !exceeded
                && !rollback
                && !usage.unknown
                && usage.spent.saturating_add(usage.held) <= limit - maximum
            {
                return Ok(());
            }
            let awaiting_settlement = !impossible
                && !exceeded
                && !rollback
                && !usage.unknown
                && usage.held > 0
                && usage
                    .spent
                    .saturating_add(if adjustable { 0 } else { usage.terminal_held })
                    <= limit - maximum;
            let adjustable = adjustable && !exceeded && (end.is_some() || !usage.unknown);
            // Recheck all rules when this blocker clears. Wait for a mandatory
            // reset before watching holds; a total *hold* isn't a permanent stop.
            if let Some(prior) = &blocked {
                let priority = |settles: bool, reset: Option<i64>, adjustable: bool| {
                    (!settles, reset.unwrap_or(i64::MAX), !adjustable)
                };
                if priority(prior.awaiting_settlement, prior.renews_at, prior.adjustable)
                    >= priority(awaiting_settlement, renews_at, adjustable)
                {
                    return Ok(());
                }
            }
            let reason = if exceeded {
                Error::Limit("chat settlement exceeded the trusted executor bound")
            } else if rollback {
                Error::Limit("chat budget clock moved behind a recorded period")
            } else {
                match rule.limit {
                    ChatLimit::Attempts(_) => exhausted_error(rule.scope),
                    _ if maximum > limit => {
                        Error::Limit("one chat request exceeds the entire budget")
                    }
                    ChatLimit::Tokens(_) => Error::Limit("chat token budget exhausted or reserved"),
                    ChatLimit::UsdMicros(_) => {
                        Error::Limit("chat USD budget exhausted or reserved")
                    }
                }
            };
            blocked = Some(ChatBudgetBlock {
                reason,
                renews_at,
                awaiting_settlement,
                adjustable,
            });
            Ok(())
        };
        for rule in rules.iter() {
            let id = match rule.scope {
                ChatScope::Store => "",
                ChatScope::Organization => &organization,
                ChatScope::Workspace => &workspace,
                ChatScope::Project => &project,
                ChatScope::User | ChatScope::UserWorkspace => actor,
                ChatScope::Agent
                | ChatScope::Session
                | ChatScope::Turn
                | ChatScope::Task
                | ChatScope::Step => continue,
            };
            check(rule, id, step.turn)?;
        }
        if !rules.iter().any(|r| {
            matches!(
                r.scope,
                ChatScope::Session
                    | ChatScope::Project
                    | ChatScope::Agent
                    | ChatScope::Turn
                    | ChatScope::Task
                    | ChatScope::Step
            )
        }) {
            return Ok(blocked);
        }
        let tracks_tasks = rules
            .iter()
            .any(|r| matches!(r.scope, ChatScope::Task | ChatScope::Step));
        let tracks_operations = tracks_tasks || rules.iter().any(|r| r.scope == ChatScope::Agent);
        let tracks_projects = rules.iter().any(|r| r.scope == ChatScope::Project);
        let mut ancestor_projects = Vec::new();
        let mut parent = None;
        for depth in 0..=crate::DelegationLimits::MAX_DEPTH {
            let (session, branch, turn) = parent.as_ref().map_or(
                (step.session, step.branch, step.turn),
                |(s, b, t): &(String, String, u64)| (s.as_str(), b.as_str(), *t),
            );
            let retry = if depth == 0 { step.retry } else { None };
            // A managed worktree can have a different directory. It draws
            // from its own project and every delegating project's ceiling.
            if depth != 0 && tracks_projects {
                let ancestor: String = db(c.query_row(
                    "SELECT project_key FROM sessions WHERE id=?1",
                    [session],
                    |r| r.get(0),
                ))?;
                if ancestor != project && !ancestor_projects.contains(&ancestor) {
                    for rule in rules.iter().filter(|r| r.scope == ChatScope::Project) {
                        check(rule, &ancestor, turn)?;
                    }
                    ancestor_projects.push(ancestor);
                }
            }
            let next: Option<(String, String, u64)> = db(c
                .query_row(
                    "SELECT parent_session_id,parent_branch_id,parent_turn_id
                     FROM subagent_sessions WHERE child_session_id=?1",
                    [session],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional())?;
            // A retry can carry delegation even without an Agent rule. Before
            // Run admission its operation comes from the retry binding.
            let operation: Option<(String, String)> = if tracks_operations || next.is_some() {
                db(c.query_row(
                    "SELECT id,origin_branch_id FROM llm_operations
                         WHERE session_id=?1 AND id=coalesce(?2,(SELECT operation_id FROM runs
                             WHERE session_id=?1 AND branch_id=?3 AND turn_id=?4))",
                    params![session, retry, branch, turn],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional())?
            } else {
                None
            };
            let origin = operation
                .as_ref()
                .map(|(_, b)| b.as_str())
                .filter(|b| *b != branch);
            if tracks_tasks {
                let current = if depth == 0 { pipeline } else { None };
                let linked = match &operation {
                    Some((id, _)) => pipeline_link(c, session, id)?,
                    None => None,
                };
                if current.is_some() && linked.is_some() {
                    return Err(Error::Conflict(
                        "chat operation already has a pipeline link",
                    ));
                }
                if let Some((task, step)) =
                    current.or_else(|| linked.as_ref().map(|(t, s)| (t.as_str(), s.as_str())))
                {
                    for rule in rules.iter() {
                        match rule.scope {
                            ChatScope::Task => check(rule, task, turn)?,
                            ChatScope::Step => check(rule, step, turn)?,
                            _ => (),
                        }
                    }
                }
            }
            for rule in rules.iter() {
                match rule.scope {
                    ChatScope::Session | ChatScope::Turn => check(rule, session, turn)?,
                    ChatScope::Agent => {
                        check(rule, branch, turn)?;
                        if let Some(id) = origin {
                            check(rule, id, turn)?;
                        }
                    }
                    _ => (),
                }
            }
            let Some((parent_session, parent_branch, _)) = &next else {
                return Ok(blocked);
            };
            // History-only siblings share the Session, not the delegation.
            let delegated = crate::agent_owner::delegated_child_branch(
                c,
                session,
                crate::agent_owner::AgentKey::new(parent_session, parent_branch),
            )?;
            if branch != delegated && origin != Some(delegated.as_str()) {
                return Ok(blocked);
            }
            parent = next;
        }
        Err(Error::Denied(
            "chat budget ancestry exceeds delegation depth",
        ))
    }
}

fn private_audience(c: &Connection, session: &str, actor: &PrincipalId) -> Result<bool> {
    let Some(user) = crate::user_for_principal(c, actor)? else {
        return Ok(false);
    };
    match crate::history_owner::source::require_private_audience(c, session, &user)
        .and_then(|_| crate::context::authorize_tree(c, session, actor))
    {
        Ok(()) => Ok(true),
        Err(Error::Denied(_)) => Ok(false),
        Err(error) => Err(error),
    }
}

// Native Run links are unique, but retries share an operation.
fn pipeline_link(
    c: &Connection,
    session: &str,
    operation: &str,
) -> Result<Option<(String, String)>> {
    let mut query = db(c.prepare_cached(
        "SELECT a.run_id,a.id FROM runs r
         JOIN pipeline_step_attempts a ON a.native_run_id=r.id
         WHERE r.session_id=?1 AND r.operation_id=?2 LIMIT 2",
    ))?;
    let mut rows = db(query.query(params![session, operation]))?;
    let Some(row) = db(rows.next())? else {
        return Ok(None);
    };
    let link = (db(row.get(0))?, db(row.get(1))?);
    if db(rows.next())?.is_some() {
        return Err(Error::Storage(
            "ambiguous pipeline links for chat operation",
        ));
    }
    Ok(Some(link))
}

#[derive(Default)]
struct Usage {
    spent: u64,
    held: u64,
    // Only the trusted settlement owner can release these holds.
    terminal_held: u64,
    unknown: bool,
    mixed: bool,
}

struct Window<'a> {
    start: i64,
    checked_at: i64,
    has_queue_holds: bool,
    maximum: u64,
    replacing: Option<&'a str>,
    report: bool,
    private: Option<ChatStep<'a>>,
}

fn usage(
    c: &Connection,
    rule: &ChatBudget,
    id: &str,
    workspace: &str,
    turn: u64,
    window: Window<'_>,
) -> Result<Usage> {
    // Include later starts on clock rollback. Count attempts up to the cap;
    // spend must also detect missing reservations. SQL predicates are constant.
    // Seed all direct Runs (including every branch for a Session or project).
    // At each delegation follow only the exact child Agent or its retries.
    // UNION keeps a Run reached both directly and by delegation a single debit.
    macro_rules! with_descendants {
        ($root:expr) => {
            concat!(
                "r.id IN (WITH RECURSIVE tree(id,session_id,branch_id,turn_id) AS (
                    SELECT root.id,root.session_id,root.branch_id,root.turn_id FROM runs root WHERE ",
                $root,
                " UNION
                    SELECT child.id,child.session_id,child.branch_id,child.turn_id FROM tree
                    JOIN subagent_sessions a ON a.parent_session_id=tree.session_id
                        AND a.parent_branch_id=tree.branch_id AND a.parent_turn_id=tree.turn_id
                    JOIN runs child ON child.session_id=a.child_session_id
                    LEFT JOIN llm_operations o ON o.id=child.operation_id AND o.session_id=child.session_id
                    WHERE EXISTS (
                        SELECT 1 FROM agent_state_current p JOIN agent_state_current d
                          ON d.parent_agent_ref=('/d:' || p.domain_handle || '/i:' || p.identity_handle ||
                                                 '/p:' || p.project_handle || '/a:' || p.agent_handle)
                        WHERE p.session_id=a.parent_session_id AND p.branch_id=a.parent_branch_id
                          AND d.session_id=child.session_id AND d.branch_id IN (child.branch_id,o.origin_branch_id)
                    )
                ) SELECT id FROM tree)"
            )
        };
    }
    // Keep the Task and Step lookups indexed; retries share the original operation.
    macro_rules! pipeline_runs {
        ($selector:literal) => {
            with_descendants!(concat!(
                "(root.session_id,root.operation_id) IN (
                    SELECT original.session_id,original.operation_id FROM pipeline_step_attempts a
                    JOIN main.runs original ON original.id=a.native_run_id WHERE ",
                $selector,
                "=?1)"
            ))
        };
    }
    let predicate = match rule.scope {
        ChatScope::Store => "1",
        ChatScope::Organization => "r.session_id IN (SELECT s.id FROM sessions s JOIN workspaces w ON w.workspace_id=s.workspace_id WHERE w.domain_id=?1)",
        ChatScope::User | ChatScope::UserWorkspace => "CASE WHEN e.seq IS NULL THEN json_extract(r.identity_json,'$.actor')
            ELSE json_extract(e.payload,'$.identity.actor') END IN (
            SELECT ?1 UNION ALL SELECT external_key FROM user_identities
            WHERE substr(?1,1,5)='user:' AND user_id=substr(?1,6)
        ) AND (?6=0 OR r.session_id IN (SELECT id FROM sessions WHERE workspace_id=?2))",
        ChatScope::Workspace => "r.session_id IN (SELECT id FROM sessions WHERE workspace_id=?1)",
        ChatScope::Project => with_descendants!(
            "root.session_id IN (SELECT id FROM sessions WHERE project_key=?1)"
        ),
        ChatScope::Session => with_descendants!("root.session_id=?1"),
        ChatScope::Agent => with_descendants!(
            "root.session_id=(SELECT session_id FROM branches WHERE id=?1)
             AND (root.branch_id=?1 OR EXISTS (SELECT 1 FROM llm_operations o
                 WHERE o.id=root.operation_id AND o.session_id=root.session_id AND o.origin_branch_id=?1))"
        ),
        ChatScope::Task => pipeline_runs!("a.run_id"),
        ChatScope::Step => pipeline_runs!("a.id"),
        ChatScope::Turn => with_descendants!("root.session_id=?1 AND root.turn_id=?3"),
    };
    let narrow = rule.scope == ChatScope::UserWorkspace;
    // Keep indexed Run lookups when no live Queue hold needs the union.
    // Only pending usage sees the holds; completed ancestors still link children.
    let queue = if window.has_queue_holds {
        "WITH runs AS NOT MATERIALIZED (
            SELECT id,session_id,branch_id,turn_id,operation_id,identity_json,status FROM main.runs
            UNION ALL
            SELECT scope_key,session_id,branch_id,turn_id,NULL,json_object('actor',actor),'running'
              FROM temp.live_chat_queue_holds WHERE expires_at>?8
         ) "
    } else {
        ""
    };
    // The current audience cannot vouch for historical actors, sibling
    // branches, retry forks or delegated Runs. Mark the exact accounting
    // rows, including live permits, instead of subtracting hidden debits.
    let (mixed_count, mixed_row) = if window.private.is_some() {
        let other = "r.session_id IS NOT ?9 OR r.branch_id IS NOT ?10
            OR json_extract(r.identity_json,'$.actor') IS NOT ?11
            OR (e.seq IS NOT NULL AND json_extract(e.payload,'$.identity.actor') IS NOT ?11)";
        (format!(",coalesce(max({other}),0)"), format!(",{other}"))
    } else {
        Default::default()
    };
    let pending = format!(
        "{queue}SELECT count(*){mixed_count} FROM runs r
         LEFT JOIN run_events e ON e.run_id=r.id AND e.kind='invocation_started'
         WHERE r.status='running' AND e.seq IS NULL AND r.id IS NOT ?7 AND {predicate}"
    );
    // Only constants enter SQL. For monetary and token ceilings a missing
    // reservation in this period is unknown, never a zero-cost request.
    let amounts = match rule.limit {
        ChatLimit::Attempts(_) => None,
        ChatLimit::Tokens(_) => Some("i.settled_tokens,i.reserved_tokens"),
        ChatLimit::UsdMicros(_) => Some("i.settled_usd_micros,i.reserved_usd_micros"),
    };
    let filter = format!("WHERE e.kind='invocation_started' AND e.created_at>=?4 AND {predicate}");
    let sql = match amounts {
        None if window.private.is_some() => format!("SELECT count(*){mixed_count} FROM runs r JOIN run_events e ON e.run_id=r.id {filter}"),
        None => format!("SELECT count(*) FROM (SELECT 1 FROM runs r JOIN run_events e ON e.run_id=r.id {filter} LIMIT ?5)"),
        Some(columns) => format!("SELECT {columns},i.state<>'started'{mixed_row} FROM runs r JOIN run_events e ON e.run_id=r.id
            LEFT JOIN invocation_receipts i ON i.run_id=r.id AND i.ordinal=json_extract(e.payload,'$.ordinal') {filter}"),
    };
    let mut statement = db(c.prepare_cached(&sql))?;
    let limit = rule.limit.amount();
    let stop = if window.report { -1 } else { limit as i64 };
    let args = params![
        id,
        workspace,
        turn,
        window.start,
        stop,
        narrow,
        window.replacing,
        window.checked_at,
        window.private.map(|step| step.session),
        window.private.map(|step| step.branch),
        window.private.map(|step| step.actor.as_str())
    ];
    let count = |r: &rusqlite::Row<'_>| -> rusqlite::Result<(u64, bool)> {
        Ok((r.get(0)?, window.private.is_some() && r.get(1)?))
    };
    let mut pending = db(c.prepare_cached(&pending))?;
    let pending_args = &args[..pending.parameter_count()];
    let (provisional, mixed) = db(pending.query_row(pending_args, count))?;
    let args = &args[..statement.parameter_count()];
    let mut usage = Usage {
        held: provisional
            .checked_mul(window.maximum)
            .ok_or(Error::Limit("chat spend exceeds accounting range"))?,
        mixed,
        ..Usage::default()
    };
    if amounts.is_none() {
        let (spent, mixed) = db(statement.query_row(args, count))?;
        usage.spent = spent;
        usage.mixed |= mixed;
        return Ok(usage);
    }
    let mut rows = db(statement.query(args))?;
    while let Some(row) = db(rows.next())? {
        usage.mixed |= window.private.is_some() && db(row.get(3))?;
        let (total, debit) = if let Some(settled) = db(row.get::<_, Option<u64>>(0))? {
            (&mut usage.spent, settled)
        } else if let Some(hold) = db(row.get::<_, Option<u64>>(1))? {
            if db(row.get::<_, bool>(2))? {
                usage.terminal_held = usage.terminal_held.saturating_add(hold);
            }
            (&mut usage.held, hold)
        } else {
            usage.unknown = true;
            if !window.report {
                break;
            }
            continue;
        };
        *total = total
            .checked_add(debit)
            .ok_or(Error::Limit("chat spend exceeds accounting range"))?;
    }
    Ok(usage)
}

fn exhausted_error(scope: ChatScope) -> Error {
    Error::Limit(match scope {
        ChatScope::Store => "Store chat attempt budget exhausted",
        ChatScope::Organization => "Organization chat attempt budget exhausted",
        ChatScope::User => "User chat attempt budget exhausted",
        ChatScope::UserWorkspace => "User in Workspace chat attempt budget exhausted",
        ChatScope::Workspace => "Workspace chat attempt budget exhausted",
        ChatScope::Project => "Project chat attempt budget exhausted",
        ChatScope::Session => "Session chat attempt budget exhausted",
        ChatScope::Agent => "Agent chat attempt budget exhausted",
        ChatScope::Task => "Task chat attempt budget exhausted",
        ChatScope::Step => "Step chat attempt budget exhausted",
        ChatScope::Turn => "Turn chat attempt budget exhausted",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_binding::tests::{create, turn_start};
    use aw_agent_core::{InvocationStart, TurnJournal};
    use ChatBudgetView::{Balance, Blocked};

    fn rule(scope: ChatScope, limit: ChatLimit) -> ChatBudget {
        ChatBudget {
            scope,
            id: None,
            workspace: None,
            default: false,
            limit,
            period: Period::Total,
        }
    }

    fn intent(actor: &PrincipalId) -> InvocationStart {
        InvocationStart::new(1, turn_start(actor).identity, None).unwrap()
    }

    #[tokio::test]
    async fn private_status_tracks_holds_starts_and_live_limits() -> Result<()> {
        let store = SessionStore::in_memory()?;
        let actor = PrincipalId::new("local")?;
        let (session, branch, _) = create(&store, &actor, &std::env::temp_dir());
        let (_, handle) = store.activate(&actor, &session.id, &branch.id)?;
        assert!(handle.chat_budget_status()?.is_empty());
        let base = ChatBudget {
            default: true,
            ..rule(ChatScope::Session, ChatLimit::Attempts(10))
        };
        let mut rules = [
            ChatBudget {
                id: Some(session.id.clone()),
                limit: ChatLimit::Attempts(2),
                ..base.clone()
            },
            base,
            ChatBudget {
                id: Some(branch.id),
                period: Period::Daily,
                ..rule(ChatScope::Agent, ChatLimit::Tokens(100))
            },
            rule(ChatScope::Store, ChatLimit::Attempts(1)),
        ];
        let maximum = ChatSpend {
            tokens: Some(20),
            usd_micros: None,
        };
        let owner = store.install_bounded_chat_budgets(&rules, maximum)?;
        handle.begin(turn_start(&actor).into()).await?;
        let pending = handle.chat_budget_status()?;
        let [session, agent, block] = pending.as_slice() else {
            panic!("unexpected private status: {pending:?}");
        };
        assert_eq!(
            serde_json::to_value(session).unwrap(),
            serde_json::json!({
                "kind": "balance", "scope": "session", "limit": {"attempts": 2},
                "period": "total", "used": 0, "reserved": 1, "remaining": 1, "renews_at": null
            })
        );
        assert!(matches!(
            agent,
            Balance {
                scope: ChatScope::Agent,
                reserved: 20,
                remaining: Some(80),
                renews_at: Some(_),
                ..
            }
        ));
        assert_eq!(
            serde_json::to_value(block).unwrap(),
            serde_json::json!({
                "kind": "blocked", "reason": "Store chat attempt budget exhausted", "renews_at": null
            })
        );
        handle
            .start_invocation(1, intent(&actor))
            .await?
            .require_commit()?;
        rules[2].limit = ChatLimit::Tokens(19);
        rules[3].limit = ChatLimit::Attempts(5);
        owner.update_limits(&owner.rules()?, &rules)?;
        let status = handle.chat_budget_status()?;
        let [session, agent, block] = status.as_slice() else {
            panic!("unexpected private status: {status:?}");
        };
        assert!(matches!(
            session,
            Balance {
                used: 1,
                reserved: 0,
                ..
            }
        ));
        // Even a new day cannot accommodate the trusted maximum.
        assert!(matches!(
            agent,
            Balance {
                limit: ChatLimit::Tokens(19),
                renews_at: None,
                ..
            }
        ));
        assert_eq!(
            *block,
            Blocked {
                reason: "one chat request exceeds the entire budget",
                renews_at: None,
            }
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_shared_audience_or_sibling_debit_never_grants_totals() -> Result<()> {
        let store = SessionStore::in_memory()?;
        let actor = PrincipalId::new("local")?;
        let (session, branch, _) = create(&store, &actor, &std::env::temp_dir());
        let sibling = store.fork(&actor, &session.id, "other", &session.root_node)?;
        let (_, main) = store.activate(&actor, &session.id, &branch.id)?;
        let (_, other) = store.activate(&actor, &session.id, &sibling.id)?;
        let rules = [
            rule(ChatScope::Session, ChatLimit::Attempts(1)),
            rule(ChatScope::Agent, ChatLimit::Attempts(3)),
        ];
        let owner = store.install_bounded_chat_budgets(&rules, ChatSpend::default())?;
        main.begin(turn_start(&actor).into()).await?;
        let block = Blocked {
            reason: "Session chat attempt budget exhausted",
            renews_at: None,
        };
        let visible = [
            Balance {
                scope: ChatScope::Agent,
                limit: ChatLimit::Attempts(3),
                period: Period::Total,
                used: 0,
                reserved: 0,
                remaining: Some(3),
                renews_at: None,
            },
            block,
        ];
        assert_eq!(other.chat_budget_status()?, visible);
        main.start_invocation(1, intent(&actor))
            .await?
            .require_commit()?;
        assert_eq!(other.chat_budget_status()?, visible);
        assert_eq!(owner.status(&other)?.balances[0].spent, 1);
        let reader = PrincipalId::new("reader")?;
        store.grant(&actor, &session.id, &reader, Some(false))?;
        assert_eq!(main.chat_budget_status()?, [block]);
        assert_eq!(owner.status(&main)?.balances.len(), 2);
        Ok(())
    }

    #[tokio::test]
    async fn a_private_audience_does_not_prove_the_invocation_actor() -> Result<()> {
        let store = SessionStore::in_memory()?;
        let actor = PrincipalId::new("local")?;
        let (session, branch, _) = create(&store, &actor, &std::env::temp_dir());
        let alias = crate::stable_user_principal(&store.current_user(&actor)?.user_id)?;
        let (_, original) = store.activate(&actor, &session.id, &branch.id)?;
        let (_, linked) = store.activate(&alias, &session.id, &branch.id)?;
        let owner = store.install_bounded_chat_budgets(
            &[rule(ChatScope::Agent, ChatLimit::UsdMicros(100))],
            ChatSpend {
                tokens: None,
                usd_micros: Some(30),
            },
        )?;
        assert_eq!(original.chat_budget_status()?.len(), 1);
        linked.begin(turn_start(&alias).into()).await?;
        assert!(original.chat_budget_status()?.is_empty());
        linked
            .start_invocation(1, intent(&alias))
            .await?
            .require_commit()?;
        assert!(original.chat_budget_status()?.is_empty());
        assert_eq!(owner.status(&original)?.balances[0].held, 30);
        Ok(())
    }
}
