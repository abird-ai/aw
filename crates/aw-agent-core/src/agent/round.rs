//! Trusted restrictions within a Prompt's declaration ceiling. No execution grants.
use super::*;
use crate::tool::{NativeToolDeclarations, NativeToolInspectionHost, NativeToolVisibilityState};

/// Borrowed model round, not a provider attempt. Budgets are fixed at entry.
#[derive(Clone, Copy, Debug)]
pub struct Round<'a> {
    pub identity: &'a InvocationIdentity,
    pub turn_id: u64,
    /// One-based within the Turn, including rounds with a denied batch.
    pub number: u32,
    pub remaining_calls: u32,
    /// Eligible declarations in `narrow`; the exact frozen offer in `check`.
    pub declarations: &'a [ToolSpec],
}

#[derive(Clone, Copy, Debug)]
pub enum Proposal<'a> {
    /// A complete answer that has passed output validation, not a preview.
    Final,
    /// The entire original group or, after an authorized revision, the effective group.
    Calls(&'a CallBatch),
}

/// Synchronous, effect-free host decisions against the same starting facts.
/// A veto stops the Turn; it cannot retract provisional output already delivered.
pub trait RoundPolicy: Send + Sync {
    fn narrow(&self, round: Round<'_>, visible: NativeToolVisibility<'_>) -> Result<()>;
    fn check(&self, round: Round<'_>, proposal: Proposal<'_>) -> Result<()>;
}

fn guarded(decide: impl FnOnce() -> Result<()>) -> Result<()> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(decide))
        .map_err(|_| Error::Denied("host round policy panicked"))?
}

impl Round<'_> {
    pub(super) fn check(self, policy: &dyn RoundPolicy, proposal: Proposal<'_>) -> Result<()> {
        guarded(|| policy.check(self, proposal))
    }
}

impl Agent {
    // Read the portable counters before begin_model, not after any attempt or denial.
    pub(super) fn next_round<'a>(
        &self,
        machine: &TurnMachine,
        identity: &'a InvocationIdentity,
        declarations: &'a [ToolSpec],
    ) -> Round<'a> {
        Round {
            identity,
            turn_id: machine.turn_id(),
            number: machine.rounds() + 1,
            remaining_calls: self.tool_policy.max_tool_calls - machine.calls_used(),
            declarations,
        }
    }
}

/// Move hidden schemas aside for this round only. The Prompt's scope is a
/// ceiling, not a grant; recheck live authority before every subsequent offer.
pub(super) struct RoundTools {
    scope: ToolVisibilityScope,
    grants: Vec<tool::CapturedToolGrant>,
    hidden: Vec<ToolSpec>,
    offered: u32,
}

impl RoundTools {
    pub(super) fn new(agent: &Agent, actor: &PrincipalId, specs: &[ToolSpec]) -> Result<Self> {
        Ok(Self {
            scope: agent
                .binding_authority
                .authorize_tool_visibility(&names(specs))?,
            grants: agent.capture_tool_grants(actor, specs)?,
            hidden: Vec::new(),
            offered: u32::MAX,
        })
    }

    /// Installation is scoped to the original Prompt, not the subset visible
    /// in its first round. A later round may expose an initially hidden Tool.
    pub(super) fn installation<'a>(
        &self,
        specs: &'a [ToolSpec],
    ) -> std::borrow::Cow<'a, [ToolSpec]> {
        if self.hidden.is_empty() {
            return std::borrow::Cow::Borrowed(specs);
        }
        let mut tools = specs.to_vec();
        tools.extend_from_slice(&self.hidden);
        tools.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        std::borrow::Cow::Owned(tools)
    }

    pub(super) fn revalidate(&self, agent: &Agent, actor: &PrincipalId, name: &str) -> Result<()> {
        let grant = self
            .grants
            .iter()
            .find(|grant| grant.binding().name == name)
            .ok_or(Error::Denied("Tool outside the original Prompt offer"))?;
        grant.with_revalidated_binding(&agent.binding_authority, actor, || Ok(()))
    }

    /// True if the ordered offer changed and needs new declaration evidence.
    pub(super) fn narrow(
        &mut self,
        agent: &Agent,
        policy: &dyn RoundPolicy,
        machine: &TurnMachine,
        identity: &InvocationIdentity,
        specs: &mut Vec<ToolSpec>,
        gate: Option<&dyn crate::control::AgentStepGate>,
    ) -> Result<bool> {
        if !self.hidden.is_empty() {
            specs.append(&mut self.hidden);
            specs.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        }
        self.hidden.extend(specs.extract_if(.., |spec| {
            !agent
                .tools
                .allows_bound(&identity.actor, &agent.tool_policy, &spec.name, gate)
        }));
        let visibility = NativeToolVisibilityState::default();
        let host = NativeToolInspectionHost {
            registry: &agent.tools,
            authority: &agent.binding_authority,
            actor: &identity.actor,
            policy: &agent.tool_policy,
            declarations: NativeToolDeclarations::Prompt {
                selected: agent.turn_toolset(),
                visibility: Some(&visibility),
            },
            gate,
        };
        let visible = host.scoped_visibility(&self.scope)?;
        if !self.hidden.is_empty() {
            // A recovered grant cannot widen this snapshot during the callback.
            visible.restrict_visible(&names(specs))?;
        }
        let round = agent.next_round(machine, identity, specs);
        guarded(|| policy.narrow(round, visible))?;
        let mask = visibility.mask();
        if mask != u32::MAX {
            self.hidden.extend(
                specs.extract_if(.., |spec| !visibility.contains(&agent.tools, &spec.name)),
            );
        }
        Ok(std::mem::replace(&mut self.offered, mask) != mask)
    }
}

fn names(specs: &[ToolSpec]) -> Vec<&str> {
    specs.iter().map(|spec| spec.name.as_str()).collect()
}
