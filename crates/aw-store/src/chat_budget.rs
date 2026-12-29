//! Chat-attempt admission under the same SQLite writer as InvocationStarted.
//! The immutable starts are the debits, including interrupted attempts.
use crate::{db, Error, PrincipalId, Result, SessionStore};
use aw_agent_core::budget::{ChatBudget, ChatScope};
use rusqlite::{params, Connection, OptionalExtension};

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
    /// Latest applicable reset, in UTC Unix microseconds. None if any
    /// exhausted ceiling requires a policy change.
    pub renews_at: Option<i64>,
}

impl crate::SessionHandle {
    /// Check the next ordinary Turn in the current branch. No private usage
    /// counts or other principals' identifiers leave the budget owner.
    pub fn next_chat_budget_block(&self) -> Result<Option<ChatBudgetBlock>> {
        let store = self.store();
        if store.inner.chat_budgets.get().is_none() {
            return Ok(None);
        }
        let branch = self.branch()?;
        let session = self.session_id();
        let actor = self.actor();
        store.read_agent_snapshot(|tx| {
            crate::authorize(tx, session, actor, true)?;
            let agent = crate::agent_owner::AgentKey::new(session, &branch.id);
            for permission in [crate::AgentPermission::View, crate::AgentPermission::Submit] {
                crate::agent_owner::authorize_permission(tx, actor, agent, permission)?;
            }
            let turn = crate::session_in(tx, session)?.next_turn;
            store.chat_budget_block(
                tx,
                ChatStep {
                    session,
                    branch: &branch.id,
                    turn,
                    actor,
                    retry: None,
                },
                crate::now(),
            )
        })
    }
}

impl SessionStore {
    /// Install once before sharing the Store. A new owner must supply the
    /// policy again; usage lives in the original journal, not in this handle.
    pub fn install_chat_budgets(&self, rules: &[ChatBudget]) -> Result<()> {
        if rules.is_empty() {
            return Ok(());
        }
        ChatBudget::validate_all(rules)?;
        if self.trusted_local_direct() {
            return Err(Error::Denied(
                "chat budgets require a single execution owner",
            ));
        }
        let _writer = self.connection()?;
        self.inner
            .chat_budgets
            .set(rules.into())
            .map_err(|_| Error::Conflict("chat budgets already installed"))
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
        let Some(rules) = self.inner.chat_budgets.get() else {
            return Ok(None);
        };
        let (workspace, organization, project): (String, String, String) = db(c.query_row(
            "SELECT s.workspace_id,w.domain_id,json_extract(s.binding_json,'$.working_directory')
             FROM sessions s JOIN workspaces w ON w.workspace_id=s.workspace_id WHERE s.id=?1",
            [step.session],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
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
        let mut blocked = None;
        let mut check = |rule: &ChatBudget, id: &str, turn: u64| -> Result<()> {
            if !rule.applies(rules, &workspace, |selector| {
                selector == id || (user_rule(rule) && aliases.iter().any(|alias| alias == selector))
            }) {
                return Ok(());
            }
            let (start, end) = rule.period.window(at)?;
            if rule.attempts != 0 && !exhausted(c, rule, id, &workspace, turn, start)? {
                return Ok(());
            }
            let renews_at = if rule.attempts == 0 { None } else { end };
            // The last applicable renewal wins. A total or zero cap never
            // wakes on a timer just because a different rule rolls over.
            if blocked.as_ref().is_none_or(|prior: &ChatBudgetBlock| {
                prior.renews_at.is_some() && (renews_at.is_none() || renews_at > prior.renews_at)
            }) {
                blocked = Some(ChatBudgetBlock {
                    reason: exhausted_error(rule.scope),
                    renews_at,
                });
            }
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
        let mut parent = None;
        for depth in 0..=crate::DelegationLimits::MAX_DEPTH {
            let (session, branch, turn) = parent.as_ref().map_or(
                (step.session, step.branch, step.turn),
                |(s, b, t): &(String, String, u64)| (s.as_str(), b.as_str(), *t),
            );
            let retry = if depth == 0 { step.retry } else { None };
            if tracks_tasks {
                let current = if depth == 0 { pipeline } else { None };
                let linked: Option<(String, String)> = if current.is_some() {
                    None
                } else {
                    db(c.query_row(
                        "SELECT a.run_id,a.id FROM pipeline_step_attempts a
                         JOIN runs r ON r.id=a.native_run_id
                         WHERE r.operation_id=coalesce(?1,
                           (SELECT operation_id FROM runs WHERE session_id=?2 AND turn_id=?3))",
                        params![retry, session, turn],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional())?
                };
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
            // A retry fork and its delegated descendants consume both the
            // executing and original Agent allowance. Still just one event.
            let origin: Option<String> = if rules.iter().any(|r| r.scope == ChatScope::Agent) {
                db(c.query_row(
                    "SELECT o.origin_branch_id FROM llm_operations o WHERE o.session_id=?1 AND o.id=coalesce(?2,
                     (SELECT operation_id FROM runs WHERE session_id=?1 AND turn_id=?3)) AND o.origin_branch_id<>?4",
                    params![session,retry,turn,branch], |r| r.get(0)).optional())?
            } else {
                None
            };
            for rule in rules.iter() {
                match rule.scope {
                    ChatScope::Session | ChatScope::Turn => check(rule, session, turn)?,
                    ChatScope::Agent => {
                        check(rule, branch, turn)?;
                        if let Some(id) = origin.as_deref() {
                            check(rule, id, turn)?;
                        }
                    }
                    _ => (),
                }
            }
            parent = db(c.query_row(
                "SELECT parent_session_id,parent_branch_id,parent_turn_id FROM subagent_sessions WHERE child_session_id=?1",
                [session],|r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional())?;
            if parent.is_none() {
                return Ok(blocked);
            }
        }
        Err(Error::Denied(
            "chat budget ancestry exceeds delegation depth",
        ))
    }
}

fn exhausted(
    c: &Connection,
    rule: &ChatBudget,
    id: &str,
    workspace: &str,
    turn: u64,
    start: i64,
) -> Result<bool> {
    // Include later starts on clock rollback. Stop at the cap rather than
    // summing the entire history. Only constant predicates enter the SQL.
    let predicate = match rule.scope {
        ChatScope::Store => "1",
        ChatScope::Organization => "r.session_id IN (SELECT s.id FROM sessions s JOIN workspaces w ON w.workspace_id=s.workspace_id WHERE w.domain_id=?1)",
        ChatScope::User | ChatScope::UserWorkspace => "json_extract(e.payload,'$.identity.actor') IN (
            SELECT ?1 UNION ALL SELECT external_key FROM user_identities
            WHERE substr(?1,1,5)='user:' AND user_id=substr(?1,6)
        ) AND (?6=0 OR r.session_id IN (SELECT id FROM sessions WHERE workspace_id=?2))",
        ChatScope::Workspace => "r.session_id IN (SELECT id FROM sessions WHERE workspace_id=?1)",
        ChatScope::Project => "r.session_id IN (SELECT id FROM sessions WHERE json_extract(binding_json,'$.working_directory')=?1)",
        ChatScope::Session => "r.session_id IN (WITH RECURSIVE tree(id) AS (
            VALUES(?1) UNION SELECT child_session_id FROM subagent_sessions JOIN tree ON parent_session_id=tree.id
        ) SELECT id FROM tree)",
        ChatScope::Agent => "(r.branch_id=?1 OR r.operation_id IN (SELECT id FROM llm_operations WHERE origin_branch_id=?1)
            OR r.session_id IN (WITH RECURSIVE tree(id) AS (
            SELECT a.child_session_id FROM subagent_sessions a
            LEFT JOIN runs parent ON parent.session_id=a.parent_session_id AND parent.turn_id=a.parent_turn_id
            LEFT JOIN llm_operations o ON o.id=parent.operation_id
            WHERE a.parent_branch_id=?1 OR o.origin_branch_id=?1
            UNION SELECT child_session_id FROM subagent_sessions JOIN tree ON parent_session_id=tree.id
        ) SELECT id FROM tree))",
        ChatScope::Task | ChatScope::Step => "(r.id IN (WITH RECURSIVE
            roots(operation_id) AS (
                SELECT original.operation_id FROM pipeline_step_attempts a
                JOIN runs original ON original.id=a.native_run_id
                WHERE CASE WHEN ?6 THEN a.run_id ELSE a.id END=?1
            ), tree(id,session_id,turn_id) AS (
                SELECT id,session_id,turn_id FROM runs WHERE operation_id IN roots
                UNION SELECT child.id,child.session_id,child.turn_id FROM tree
                    JOIN subagent_sessions a ON a.parent_session_id=tree.session_id AND a.parent_turn_id=tree.turn_id
                    JOIN runs child ON child.session_id=a.child_session_id
            ) SELECT id FROM tree))",
        ChatScope::Turn => "((r.session_id=?1 AND r.turn_id=?3) OR r.session_id IN (WITH RECURSIVE tree(id) AS (
            SELECT child_session_id FROM subagent_sessions WHERE parent_session_id=?1 AND parent_turn_id=?3
            UNION SELECT child_session_id FROM subagent_sessions JOIN tree ON parent_session_id=tree.id
        ) SELECT id FROM tree))",
    };
    let sql = format!(
        "SELECT EXISTS(SELECT 1 FROM runs r JOIN run_events e ON e.run_id=r.id
         WHERE e.kind='invocation_started' AND e.created_at>=?4 AND {predicate} LIMIT 1 OFFSET ?5)"
    );
    let mut statement = db(c.prepare_cached(&sql))?;
    let limit = rule.attempts - 1;
    match rule.scope {
        ChatScope::Task | ChatScope::Step | ChatScope::User | ChatScope::UserWorkspace => {
            let narrow = matches!(rule.scope, ChatScope::Task | ChatScope::UserWorkspace);
            db(
                statement.query_row(params![id, workspace, turn, start, limit, narrow], |r| {
                    r.get(0)
                }),
            )
        }
        _ => db(statement.query_row(params![id, workspace, turn, start, limit], |r| r.get(0))),
    }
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
