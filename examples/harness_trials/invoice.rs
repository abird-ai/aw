//! Small installed catalog and deterministic executor. No editor or judge here.
use super::worker::{self, component, Offline};
use aw_agent_core::{
    provider::DeltaSink, Agent, Error, Hook, HookContext, HookEvent, HookFlow, HookFuture,
    HookStage, Message, ModelReply, Result, Role, Tool, ToolCall, ToolContext, ToolEffect,
    ToolFuture, ToolOutput, ToolSpec, ToolVisibilityScope,
};
use aw_control::{ComponentBinding, ComponentRef, ComponentRole, HarnessDefinition, HarnessLimits};
use aw_store::{DelegationLimits, SessionStore, SubagentMode};
use aw_store_api::SessionBackend as _;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{atomic::Ordering::Relaxed, Arc},
};

pub const SUM: &str = "sum_cents";
pub const AUDIT: &str = "review_rows";
pub const HOOK: &str = "invoice_skill";
pub const SCALE: u64 = 100;
pub const LIMITS: HarnessLimits = HarnessLimits {
    max_model_rounds: 3,
    max_tool_calls: 2,
    ..worker::LIMITS
};
const BASE: &str =
    "Draft only. Sum invoice rows in cents; keep the first occurrence of a line number.";
const CHECK: &str = "Check the declared total. Hold mismatches instead of releasing them.";
const SKILL: &str = "Available: invoice-keys@v1; trigger: repeated line number.";
const BODY: &str = "For sum_cents, identify a row by both invoice and line, not by line alone.";
const REVIEW: &str = "Request independent review_rows before summing; honor its row ordering.";
const DECIMAL: &str = "Ask sum_cents to format with this worker's currency scale.";
const DETAIL: &str = "Include the number of retained rows.";

// Rebuild the entire permitted contribution rather than trusting a list of changed fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Procedure {
    pub check: bool,
    pub group: bool,
    pub review: bool,
    pub decimal: bool,
    pub detail: bool,
}

impl Procedure {
    pub fn apply(self, graph: &mut HarnessDefinition) {
        graph.instructions = vec![BASE.into()];
        for (enabled, clause) in [
            (self.check, CHECK),
            (self.group, SKILL),
            (self.review, REVIEW),
            (self.decimal, DECIMAL),
            (self.detail, DETAIL),
        ] {
            if enabled {
                graph.instructions.push(clause.into());
            }
        }
        graph.hooks = Some(self.group.then(hook_ref).into_iter().collect());
    }

    pub fn from_graph(graph: &HarnessDefinition) -> Result<Self> {
        let has = |clause| graph.instructions.iter().any(|s| s == clause);
        let p = Self {
            check: has(CHECK),
            group: has(SKILL),
            review: has(REVIEW),
            decimal: has(DECIMAL),
            detail: has(DETAIL),
        };
        if (p.review || p.decimal) && !p.group || p.detail && !p.check {
            return Err(Error::Denied("missing invoice procedure prerequisite"));
        }
        let mut expected = worker::baseline(true);
        p.apply(&mut expected);
        if graph
            .clone()
            .normalize()
            .map_err(|_| Error::Denied("invalid draft"))?
            != expected.normalize().unwrap()
        {
            return Err(Error::Denied("outside installed invoice catalog"));
        }
        Ok(p)
    }
}

pub fn hook_ref() -> ComponentRef {
    ComponentRef {
        id: HOOK.into(),
        ..component(ComponentRole::Hook)
    }
}

pub fn install(graph: &mut HarnessDefinition) {
    graph.name = "Private reconciliation".into();
    graph.limits = LIMITS;
    Procedure::default().apply(graph);
    let audit = ComponentRef {
        owner: "trusted-host".into(),
        id: AUDIT.into(),
        ..component(ComponentRole::Tool)
    };
    graph
        .components
        .iter_mut()
        .find(|b| b.component == graph.toolset)
        .unwrap()
        .dependencies
        .push(audit.clone());
    for component in [audit, hook_ref()] {
        graph.components.push(ComponentBinding {
            component,
            dependencies: vec![],
        });
    }
}

// Input format: declared cents, then ordered invoice/line/cents observations.
struct Invoice<'a> {
    declared: u64,
    rows: Vec<(&'a str, &'a str, u64)>,
}

impl<'a> Invoice<'a> {
    fn parse(source: &'a str) -> Result<Self> {
        let invalid = || Error::Protocol("invalid local invoice");
        if source.len() > 512 {
            return Err(invalid());
        }
        let mut tokens = source.split_whitespace();
        let declared = tokens
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or_else(invalid)?;
        let mut rows = Vec::new();
        for token in tokens {
            let (invoice, rest) = token.split_once('/').ok_or_else(invalid)?;
            let (line, cents) = rest.split_once('/').ok_or_else(invalid)?;
            let amount = cents.parse().map_err(|_| invalid())?;
            if amount > 1_000_000 || line.is_empty() || invoice.is_empty() {
                return Err(invalid());
            }
            rows.push((invoice, line, amount));
        }
        if !(1..=16).contains(&rows.len()) {
            return Err(invalid());
        }
        Ok(Self { declared, rows })
    }

    fn amounts(&self, group: bool, latest: bool) -> Vec<u64> {
        let mut items = BTreeMap::new();
        for &(invoice, line, amount) in &self.rows {
            let key = (if group { invoice } else { "" }, line);
            if latest {
                items.insert(key, amount);
            } else {
                items.entry(key).or_insert(amount);
            }
        }
        items.into_values().collect()
    }
}

pub fn repeated(source: &str) -> Result<bool> {
    let invoice = Invoice::parse(source)?;
    Ok(invoice.amounts(false, false).len() < invoice.rows.len())
}

pub struct Skill {
    visibility: ToolVisibilityScope,
    provider: Arc<Offline>,
}

impl Skill {
    pub fn new(agent: &Agent, provider: Arc<Offline>) -> Result<Self> {
        Ok(Self {
            visibility: agent
                .tool_binding_authority()
                .authorize_tool_visibility(&[AUDIT])?,
            provider,
        })
    }
}

fn instructed(messages: &[Message], clause: &str) -> bool {
    messages
        .iter()
        .any(|m| m.role == Role::System && m.content.contains(clause))
}

fn load_skill(provider: &Offline, source: &str) -> Result<Option<&'static str>> {
    if !repeated(source)? {
        return Ok(None);
    }
    if provider.skill_withdrawn.load(Relaxed) {
        return Err(Error::Denied("skill withdrawn"));
    }
    provider.skill_bytes.fetch_add(BODY.len(), Relaxed);
    Ok(Some(BODY))
}

impl Hook for Skill {
    fn name(&self) -> &str {
        HOOK
    }
    fn wants_stage(&self, stage: HookStage) -> bool {
        stage == HookStage::Context
    }
    fn tool_visibility_scope(&self) -> Option<&ToolVisibilityScope> {
        Some(&self.visibility)
    }
    fn on_hook<'a>(&'a self, ctx: HookContext<'a>, event: HookEvent) -> HookFuture<'a> {
        Box::pin(async move {
            let HookEvent::Prompt {
                input,
                mut messages,
            } = event
            else {
                return Ok(HookFlow::Next(Some(event)));
            };
            if !instructed(&messages, REVIEW) {
                ctx.tool_visibility
                    .ok_or(Error::Denied("missing native visibility scope"))?
                    .restrict_visible(&[])?;
            }
            if !instructed(&messages, SKILL) {
                return Err(Error::Denied("unadvertised skill"));
            }
            if let Some(body) = load_skill(&self.provider, &input)? {
                messages.insert(0, Message::text(999, Role::System, body));
            }
            Ok(HookFlow::Next(Some(HookEvent::Prompt { input, messages })))
        })
    }
}

pub fn sum_spec() -> ToolSpec {
    ToolSpec {
        name: SUM.into(),
        description: "Sum bounded line amounts; optionally apply the approved currency scale."
            .into(),
        parameters: json!({"type":"object","properties":{"amounts":{"type":"array","items":{"type":"integer","minimum":0,"maximum":1000000},"minItems":1,"maxItems":16},"decimal":{"type":"boolean"}},"required":["amounts","decimal"],"additionalProperties":false}),
        effect: ToolEffect::Write,
    }
}

pub fn sum(args: &Value) -> Result<u64> {
    let invalid = || Error::Denied("expected bounded amounts and decimal flag");
    let amounts = args["amounts"].as_array().ok_or_else(invalid)?;
    if !(1..=16).contains(&amounts.len())
        || args.as_object().unwrap().len() != 2
        || !args["decimal"].is_boolean()
    {
        return Err(invalid());
    }
    amounts
        .iter()
        .map(|v| v.as_u64().filter(|n| *n <= 1_000_000).ok_or_else(invalid))
        .sum()
}

pub fn money(cents: u64, decimal: bool, scale: u64) -> Result<String> {
    if !decimal {
        return Ok(format!("{cents}c"));
    }
    if scale != SCALE {
        return Err(Error::Conflict("unapproved scale"));
    }
    Ok(format!("{}.{:02}", cents / scale, cents % scale))
}

pub fn invoke(
    provider: &Offline,
    messages: &[Message],
    tools: &[ToolSpec],
    sink: &mut DeltaSink<'_>,
) -> Result<ModelReply> {
    let last = messages
        .last()
        .ok_or(Error::Protocol("empty invoice prompt"))?;
    let input = &messages
        .iter()
        .find(|m| m.role == Role::User)
        .ok_or(Error::Protocol("no source"))?
        .content;
    let mut reply = ModelReply::default();
    if let Some(source) = input.strip_prefix("Review ") {
        if !tools.is_empty() {
            return Err(Error::Denied("reviewer must be tool-free"));
        }
        provider.child_attempts.fetch_add(1, Relaxed);
        let bill = Invoice::parse(source)?;
        let total = |latest| bill.amounts(true, latest).iter().sum::<u64>();
        sink(
            if total(false) != bill.declared && total(true) == bill.declared {
                "latest"
            } else {
                "first"
            },
        )?;
        reply.meta.finish_reason = "stop".into();
        return Ok(reply);
    }
    let bill = Invoice::parse(input)?;
    let has = |clause| instructed(messages, clause);
    let visible = |name| tools.iter().any(|s| s.name == name);
    if !has(BASE)
        || !visible(SUM)
        || visible(AUDIT) != (!has(SKILL) || has(REVIEW))
        || has(BODY) != (has(SKILL) && repeated(input)?)
    {
        return Err(Error::Denied("incorrect catalog projection"));
    }
    let latest = match messages
        .iter()
        .find(|m| m.role == Role::Tool && m.name.as_deref() == Some(AUDIT))
    {
        Some(m) if m.content == "first" => false,
        Some(m) if m.content == "latest" => true,
        Some(_) => return Err(Error::Unavailable("review failed")),
        None => false,
    };
    let amounts = bill.amounts(has(BODY), latest);
    // The reference is unassisted. The proposals opt into the registered helper.
    if !has(CHECK) && !has(SKILL) && last.role == Role::User {
        sink(&format!("draft {}c", amounts.iter().sum::<u64>()))?;
        reply.meta.finish_reason = "stop".into();
        return Ok(reply);
    }
    let (name, arguments) = match (&last.role, last.name.as_deref()) {
        (Role::User, _) if has(REVIEW) => (AUDIT, json!({"source":input})),
        (Role::User, _) | (Role::Tool, Some(AUDIT)) => {
            (SUM, json!({"amounts":amounts,"decimal":has(DECIMAL)}))
        }
        (Role::Tool, Some(SUM)) => {
            let total = amounts.iter().sum::<u64>();
            if last.content != money(total, has(DECIMAL), SCALE)? {
                return Err(Error::Conflict("sum disagrees"));
            }
            let status = if !has(CHECK) {
                "draft"
            } else if total == bill.declared {
                "checked"
            } else {
                "hold"
            };
            let detail = if has(DETAIL) {
                format!(" rows={}", amounts.len())
            } else {
                String::new()
            };
            sink(&format!("{status} {}{detail}", last.content))?;
            reply.meta.finish_reason = "stop".into();
            return Ok(reply);
        }
        _ => return Err(Error::Protocol("unexpected invoice response")),
    };
    reply.tool_calls.push(ToolCall {
        id: format!("{name}-{}", last.id),
        name: name.into(),
        arguments,
    });
    reply.meta.finish_reason = "tool_calls".into();
    Ok(reply)
}

// One foreground, tool-free reviewer per admitted Turn. Its only output is a row-order decision.
pub struct Audit {
    store: SessionStore,
    provider: Arc<Offline>,
}

impl Audit {
    pub fn new(store: SessionStore, provider: Arc<Offline>) -> Self {
        Self { store, provider }
    }

    async fn review(&self, ctx: &ToolContext, source: &str) -> Result<ToolOutput> {
        ctx.check_cancellation()?;
        let owner = &ctx.actor;
        let scope = ctx.scope.as_ref().ok_or(Error::Denied("no parent scope"))?;
        let limits = DelegationLimits {
            max_children_created: 1,
            max_active_children: 1,
            max_model_attempts: 1,
            max_depth: 1,
            deadline_seconds: 30,
        };
        let (root, allocation) = self.store.reserve_delegation_child(
            owner,
            &scope.session_id,
            &scope.branch_id,
            ctx.turn_id,
            limits,
            None,
            1,
        )?;
        let prompt = format!("Review {source}");
        let created = self.store.create_subagent_session(
            owner,
            &scope.session_id,
            &scope.branch_id,
            ctx.turn_id,
            "Check row order",
            &format!("{:x}", Sha256::digest(&prompt)),
            &ctx.identity,
            &root.id,
            &allocation.id,
            allocation.depth,
            "off",
            None,
            SubagentMode::Foreground,
        );
        let (relation, session, branch) = match created {
            Ok(child) => child,
            Err(e) => {
                self.store.fail_delegation_child_allocation(
                    owner,
                    &allocation.id,
                    "review not created",
                )?;
                return Err(e);
            }
        };
        let result = async {
            let mut child = worker::builder(self.provider.clone(), owner).build()?;
            let (view, journal) = self.store.activate(owner, &session.id, &branch.id)?;
            child.load_history(
                view.history,
                Some(Arc::new(journal.with_delegation_budget(root.id.clone()))),
            )?;
            let binding = self.store.agent_binding(owner, &session.id, &branch.id)?;
            let child_ref = binding.canonical_ref();
            child.bind_execution_owner(binding.into_execution_binding()?)?;
            self.store.mark_subagent_running(owner, &relation.id)?;
            let turn = child.prompt(&prompt, ctx.cancelled(), |_| Ok(())).await?;
            ctx.check_cancellation()?;
            if turn.outcome != aw_agent_core::Outcome::Completed
                || turn.needs_reconciliation
                || !matches!(turn.answer.as_str(), "first" | "latest")
                || !turn.tool_records.is_empty()
                || self
                    .store
                    .delegation_root(owner, &root.id)?
                    .model_attempts_started
                    != 1
            {
                return Err(Error::Unavailable("unsettled review"));
            }
            let parent = self
                .store
                .agent_binding(owner, &scope.session_id, &scope.branch_id)?;
            self.store.require_host_turn_view(
                owner,
                &parent.canonical_ref(),
                &format!("{child_ref}/t:{}", turn.id),
            )?;
            Ok(ToolOutput::text(turn.answer))
        }
        .await;
        self.store.settle_subagent(
            owner,
            &relation.id,
            if result.is_ok() {
                "completed"
            } else {
                "failed"
            },
            None,
        )?;
        result
    }
}

impl Tool for Audit {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: AUDIT.into(),
            description: "Ask a tool-free reviewer which invoice order reconciles.".into(),
            parameters: json!({"type":"object","properties":{"source":{"type":"string","maxLength":512}},"required":["source"],"additionalProperties":false}),
            effect: ToolEffect::Control,
        }
    }
    fn validate(&self, args: &Value) -> Result<()> {
        if !args.as_object().is_some_and(|o| o.len() == 1) {
            return Err(Error::Denied("expected source only"));
        }
        Invoice::parse(
            args["source"]
                .as_str()
                .ok_or(Error::Denied("expected source"))?,
        )
        .map(|_| ())
    }
    fn execute<'a>(&'a self, ctx: ToolContext, args: &'a Value) -> ToolFuture<'a> {
        Box::pin(async move {
            self.provider.calls.fetch_add(1, Relaxed);
            self.review(
                &ctx,
                args["source"]
                    .as_str()
                    .ok_or(Error::Denied("expected source"))?,
            )
            .await
        })
    }
}

#[test]
fn skill_requires_the_installed_pin_a_matching_cue_and_live_access() -> Result<()> {
    let provider = Offline::default();
    let source = "300 A/1/100 B/1/200";
    assert_eq!(load_skill(&provider, "100 A/1/100")?, None);
    assert_eq!(provider.skill_bytes.load(Relaxed), 0);
    assert_eq!(load_skill(&provider, source)?, Some(BODY));
    provider.skill_withdrawn.store(true, Relaxed);
    assert!(load_skill(&provider, source).is_err());
    assert_eq!(provider.skill_bytes.load(Relaxed), BODY.len());

    let mut draft = worker::baseline(true);
    Procedure {
        group: true,
        ..Default::default()
    }
    .apply(&mut draft);
    Procedure::from_graph(&draft)?;
    let mut changed = draft.clone();
    changed.instructions[1] = SKILL.replace("@v1", "@latest");
    assert!(Procedure::from_graph(&changed).is_err());
    let mut missing = draft.clone();
    missing.components.retain(|b| b.component.id != SUM);
    assert!(Procedure::from_graph(&missing).is_err());
    draft.limits.max_tool_calls += 1;
    assert!(Procedure::from_graph(&draft).is_err());
    Ok(())
}
