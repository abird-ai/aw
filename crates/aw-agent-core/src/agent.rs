//! One headless execution path for CLI/web/embedded clients. No HTTP, TTY,
//! filesystem or subprocess implementation is in this crate.
use crate::{
    conversation::InvocationRecord, retry::RetryPolicy, tool::kernel_effect as portable_effect, *,
};
use aw_agent_kernel::{
    capability::Effect as PortableEffect,
    hook_contract::Stage as HookStage,
    turn::{Event as PortableEvent, Limits as PortableLimits, ProposedCall, TurnMachine, WaveKind},
};
use futures_util::{stream::FuturesUnordered, StreamExt};

mod authored_read;
mod native_write;
mod round;
mod tool_checkpoint;
pub use authored_read::{NativeReadPort, PreparedNativeRead};
pub use native_write::{NativeAgentState, NativeStateOwner, NativeStateWriter, NativeToolCall};
pub use round::{Proposal, Round, RoundPolicy};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::{borrow::Cow, future::Future, pin::Pin, sync::Arc, time::Duration};
use tokio::{sync::broadcast, time::Instant};

/// Immutable host-verified structural owner for one live Agent execution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentExecutionBinding {
    canonical_ref: String,
    session_id: String,
    branch_id: String,
}

impl AgentExecutionBinding {
    /// The host derives the reference from its authoritative Session store, or
    /// from its own private live Session when binding a verified memory-only Agent.
    /// This validates transport shape; authorization stays with the host.
    pub fn from_trusted_host(
        canonical_ref: impl Into<String>,
        session_id: impl Into<String>,
        branch_id: impl Into<String>,
    ) -> Result<Self> {
        let canonical_ref = canonical_ref.into();
        let session_id = session_id.into();
        let branch_id = branch_id.into();
        let valid_component = |value: &str| {
            !value.is_empty()
                && value.len() <= 256
                && value.is_ascii()
                && !value.chars().any(char::is_control)
        };
        if canonical_ref.len() > 1024
            || !canonical_ref.starts_with("/d:")
            || !canonical_ref.is_ascii()
            || canonical_ref.chars().any(char::is_control)
            || !valid_component(&session_id)
            || !valid_component(&branch_id)
        {
            return Err(Error::Denied("invalid Agent execution binding"));
        }
        Ok(Self {
            canonical_ref,
            session_id,
            branch_id,
        })
    }

    fn matches_scope(&self, scope: &crate::InvocationScope) -> bool {
        self.session_id == scope.session_id && self.branch_id == scope.branch_id
    }

    pub fn canonical_ref(&self) -> &str {
        &self.canonical_ref
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn branch_id(&self) -> &str {
        &self.branch_id
    }
}

#[derive(Clone, Debug)]
pub struct AgentOptions {
    pub system_prompt: String,
    pub profile: String,
    pub model: String,
    pub request_timeout: Duration,
    pub hook_timeout: Duration,
    pub max_output_bytes: usize,
    pub retry: RetryPolicy,
}
impl AgentOptions {
    pub fn new(profile: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            system_prompt: String::new(),
            profile: profile.into(),
            model: model.into(),
            request_timeout: Duration::from_secs(600),
            hook_timeout: Duration::from_secs(15),
            max_output_bytes: crate::limits::MAX_OUTPUT_BYTES,
            retry: RetryPolicy::default(),
        }
    }
    pub(crate) fn validate(&self) -> Result<()> {
        for value in [&self.profile, &self.model] {
            if value.trim().is_empty() || value.len() > 256 || value.chars().any(char::is_control) {
                return Err(Error::Config(
                    "profile/model must be printable identifiers of 1..256 bytes".into(),
                ));
            }
        }
        if self.request_timeout.is_zero()
            || self.request_timeout > Duration::from_secs(86400)
            || self.hook_timeout.is_zero()
            || self.hook_timeout > Duration::from_secs(60)
        {
            return Err(Error::Config(
                "request/hook timeout is outside supported bounds".into(),
            ));
        }
        if self.max_output_bytes == 0 || self.max_output_bytes > crate::limits::MAX_OUTPUT_BYTES {
            return Err(Error::Config("output limit must be 1..524288 bytes".into()));
        }
        self.retry.validate()?;
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    Started {
        turn_id: u64,
        profile: String,
        model: String,
    },
    Delta {
        turn_id: u64,
        text: String,
    },
    ToolStarted {
        turn_id: u64,
        record: ToolRecord,
    },
    ToolFinished {
        turn_id: u64,
        record: ToolRecord,
    },
    InvocationFinished {
        turn_id: u64,
        record: InvocationRecord,
    },
    Finished {
        turn: Turn,
    },
    Rejected {
        message: String,
    },
}
pub struct AgentBuilder {
    provider: Arc<dyn Provider>,
    options: AgentOptions,
    hooks: Vec<Arc<dyn Hook>>,
    context_program: Option<Arc<dyn ContextProgram>>,
    tools: Vec<(Arc<dyn Tool>, Option<ComponentVersion>)>,
    tool_policy: ToolPolicy,
    binding_authority: crate::tool::ToolBindingAuthority,
    scope_lifecycles: Vec<Arc<dyn crate::InvocationScopeLifecycle>>,
    tool_policy_lifecycles: Vec<Arc<dyn crate::ToolPolicyLifecycle>>,
    round_policy: Option<Arc<dyn RoundPolicy>>,
    revision_policy: Option<Arc<dyn crate::tool::ToolRevisionPolicy>>,
    account: Option<(AccountDescriptor, PrincipalId, String)>,
    delegated_default: bool,
    selected_parent: Option<(ProviderSelection, Option<PrincipalId>)>,
}
impl AgentBuilder {
    /// Fix one trusted native pending-context program for this Agent lifetime.
    /// Construction validates scope without evaluating project or creating authority.
    pub fn context_program(self, program: impl ContextProgram + 'static) -> Self {
        self.shared_context_program(Arc::new(program))
    }
    pub fn shared_context_program(mut self, program: Arc<dyn ContextProgram>) -> Self {
        self.context_program = Some(program);
        self
    }
    pub fn hook(self, hook: impl Hook + 'static) -> Self {
        self.shared_hook(Arc::new(hook))
    }
    pub fn shared_hook(mut self, hook: Arc<dyn Hook>) -> Self {
        self.hooks.push(hook);
        self
    }
    pub fn tool(self, tool: impl Tool + 'static) -> Self {
        self.shared_tool(Arc::new(tool))
    }
    pub fn shared_tool(mut self, tool: Arc<dyn Tool>) -> Self {
        self.tools.push((tool, None));
        self
    }
    /// Pin a native Tool implementation for checked Toolset dependencies. Like
    /// `shared_tool`, registration alone grants no actor permission.
    pub fn versioned_tool(mut self, tool: Arc<dyn Tool>, version: ComponentVersion) -> Self {
        self.tools.push((tool, Some(version)));
        self
    }
    pub fn tool_policy(mut self, policy: ToolPolicy) -> Self {
        self.tool_policy = policy;
        self
    }
    /// Current host-owned policy for composition by trusted adapters. This is a
    /// snapshot only; callers must return the updated policy through tool_policy().
    pub fn tool_policy_snapshot(&self) -> ToolPolicy {
        self.tool_policy.clone()
    }
    /// Read-only live tool authority for host services registered by this builder.
    pub fn tool_binding_authority(&self) -> crate::tool::ToolBindingAuthority {
        self.binding_authority.clone()
    }
    /// Register a host-owned live-runtime scope listener. The listener cannot
    /// create a scope; it only observes/refuses authenticated journal scope
    /// replacement at `load_history`.
    pub fn scope_lifecycle(mut self, lifecycle: Arc<dyn crate::InvocationScopeLifecycle>) -> Self {
        self.scope_lifecycles.push(lifecycle);
        self
    }
    /// Register a host-owned listener for bounded tool resource-policy changes.
    /// This is independent of Session scope replacement and cannot add grants.
    pub fn tool_policy_lifecycle(mut self, lifecycle: Arc<dyn crate::ToolPolicyLifecycle>) -> Self {
        self.tool_policy_lifecycles.push(lifecycle);
        self
    }
    /// Install one trusted, shrink-only policy for model rounds and whole proposals.
    pub fn round_policy(mut self, policy: Arc<dyn RoundPolicy>) -> Self {
        self.round_policy = Some(policy);
        self
    }
    /// Explicit trusted host authorization, never inferred from an external
    /// hook, model selection or project document. Default is *no revisions*.
    pub fn tool_revision_policy(
        mut self,
        policy: Arc<dyn crate::tool::ToolRevisionPolicy>,
    ) -> Self {
        self.revision_policy = Some(policy);
        self
    }
    /// Explicit host-owned account for the shorthand `prompt` path. Hosts with
    /// multiple users should select a lease per submission with `Generate::using`.
    pub fn account(
        mut self,
        account: AccountDescriptor,
        actor: PrincipalId,
        executor: impl Into<String>,
    ) -> Self {
        self.account = Some((account, actor, executor.into()));
        self.delegated_default = false;
        self.selected_parent = None;
        self
    }
    /// Explicit personal-device default. Registration still checks declared
    /// adapter/account/executor binding; ordinary account() is unchanged.
    pub fn delegated_account(
        mut self,
        account: AccountDescriptor,
        actor: PrincipalId,
        executor: impl Into<String>,
    ) -> Self {
        self.account = Some((account, actor, executor.into()));
        self.delegated_default = true;
        self.selected_parent = None;
        self
    }
    pub fn build(self) -> Result<Agent> {
        self.options.validate()?;
        self.tool_policy.validate()?;
        crate::extension::validate_hooks(&self.hooks)?;
        let mut tools = ToolRegistry::default();
        for (tool, version) in self.tools {
            tools.register_with_name(tool, ToolSource::trusted_host(), version)?;
        }
        crate::extension::validate_tool_scopes(&self.hooks, &self.binding_authority, &tools)?;
        if let Some(program) = &self.context_program {
            crate::context_program::validate_tool_scope(
                program.as_ref(),
                &self.binding_authority,
                &tools,
            )?;
        }
        let (provider, pool, default_account, actor) = if let Some((selected, resource_owner)) =
            self.selected_parent
        {
            selected.revalidate()?;
            if self.options.profile != selected.identity().account_id
                || self.options.model != selected.identity().model
            {
                return Err(Error::Config(
                    "child Agent options must match the exact selected parent account/model".into(),
                ));
            }
            let shorthand = resource_owner.is_none();
            let actor = resource_owner.unwrap_or_else(|| selected.identity().actor.clone());
            (
                selected.provider_arc(),
                selected.pool(),
                shorthand.then_some(DefaultAccount::Selected(selected)),
                actor,
            )
        } else {
            let (descriptor, actor, executor) = match self.account {
                Some(a) => a,
                None => {
                    let actor = PrincipalId::new("local")?;
                    (
                        AccountDescriptor::personal(
                            self.options.profile.clone(),
                            actor.clone(),
                            "local",
                            [self.options.model.clone()],
                        ),
                        actor,
                        "local".into(),
                    )
                }
            };
            let pool = ProviderAccounts::new(executor)?;
            if self.delegated_default {
                pool.register_delegated(descriptor.clone(), self.provider.clone())?;
            } else {
                pool.register(descriptor.clone(), self.provider.clone())?;
            }
            let selected = pool.select(&actor, &descriptor.id, &self.options.model)?;
            let extend_revision = (!self.delegated_default
                && matches!(descriptor.owner, AccountOwner::User(_)))
            .then_some(selected.identity().grant_revision);
            (
                self.provider.clone(),
                pool,
                Some(DefaultAccount::Configured {
                    account: descriptor,
                    extend_revision,
                }),
                actor,
            )
        };
        let binding_authority = self.binding_authority.clone();
        binding_authority.publish(&tools, &self.tool_policy)?;
        Ok(Agent {
            executor: None,
            residence: resident::Slot::Idle,
            compaction: Default::default(),
            conversation: Arc::new(Conversation::new(self.options.system_prompt.clone())?),
            provider,
            options: self.options,
            hooks: self.hooks,
            context_program: self.context_program,
            tools,
            tool_policy: self.tool_policy,
            binding_authority,
            scope_lifecycles: self.scope_lifecycles,
            tool_policy_lifecycles: self.tool_policy_lifecycles,
            round_policy: self.round_policy,
            revision_policy: self.revision_policy,
            default_pool: pool,
            default_account,
            default_actor: actor,
            events: None,
            needs_reconciliation: false,
            journal: None,
            execution_binding: None,
            execution_scope: None,
            frozen_harness: None,
            persistence_fault: false,
            last_portable_trace: Vec::new(),
        })
    }
}
/// Source-pinned immutable revision evidence: the caller cannot alter any
/// original Assistant proposal, declared effect or host-approved destination.
#[derive(Clone, Copy)]
struct RevisionEvidence<'a> {
    original: &'a ToolCall,
    revised: &'a ToolCall,
    spec: &'a ToolSpec,
    source: &'a ToolSource,
    effect: &'a ToolEffect,
}

struct ProviderProjection {
    messages: Vec<Message>,
    specs: Vec<ToolSpec>,
    round_tools: Option<round::RoundTools>,
    tool_declarations: ToolDeclarationEvidence,
    // Retained locally after admission; later segments never select pending rows.
    initial_context: Vec<ContextBlock>,
    context_capture: Option<PendingContextCapture>,
    context_projection: Option<ContextProjection>,
}

/// Current access for one Prompt projection or one admitted round and its Tools.
struct TurnAccess<'a> {
    agent: &'a Agent,
    identity: &'a InvocationIdentity,
    input: &'a str,
    turn_id: u64,
    admitted: bool,
    gate: Option<&'a dyn crate::control::AgentStepGate>,
    segment: Option<&'a AuthoritySegment>,
    capture: Option<PendingContextCapture>,
    round_tools: Option<&'a round::RoundTools>,
}

/// Borrow the original grants through transport setup, never across Turns.
pub(crate) struct ToolDisclosure<'a> {
    access: &'a TurnAccess<'a>,
    scope: Option<&'a InvocationScope>,
    specs: &'a [ToolSpec],
    grants: Option<&'a [tool::CapturedToolGrant]>,
}

impl ToolDisclosure<'_> {
    pub(crate) fn revalidate(&self) -> Result<()> {
        let access = self.access;
        let agent = access.agent;
        let segment = match access.gate {
            Some(gate) => gate.authority_segment(access.turn_id)?,
            None => None,
        };
        if segment.as_ref() != access.segment || agent.journal_scope()?.as_ref() != self.scope {
            return Err(Error::Denied("Tool disclosure authority changed"));
        }
        for spec in self.specs {
            access.check_tool(&spec.name, None)?;
        }
        if let Some(grants) = self.grants {
            agent.check_tool_grants(&access.identity.actor, self.specs, grants)?;
        }
        Ok(())
    }
}

impl TurnAccess<'_> {
    fn retry_disclosure<'a>(
        &'a self,
        scope: Option<&'a InvocationScope>,
        grants: Option<&'a [tool::CapturedToolGrant]>,
        specs: &'a [ToolSpec],
        records: &[ToolRecord],
    ) -> Result<ToolDisclosure<'a>> {
        let grants = grants.ok_or(Error::Denied("missing original Tool grants for retry"))?;
        // A parent declaration does not cover an authored child's result.
        if records.iter().any(|record| {
            record.authored.is_some() || !specs.iter().any(|spec| spec.name == record.call.name)
        }) {
            return Err(Error::Denied("Tool result lacks retry disclosure evidence"));
        }
        let disclosure = ToolDisclosure {
            access: self,
            scope,
            specs,
            grants: Some(grants),
        };
        disclosure.revalidate()?;
        Ok(disclosure)
    }

    fn context_check(&self) -> ContextCheck<'_> {
        if self.admitted {
            ContextCheck::Admitted {
                turn_id: self.turn_id,
                identity: self.identity,
                prompt: self.input,
                harness: self.agent.harness_execution_pin(),
                segment: self.segment,
            }
        } else {
            ContextCheck::Segment(self.identity, self.segment)
        }
    }

    async fn check(&self, reader: &mut SelectionReader) -> Result<()> {
        if let Some(journal) = &self.agent.journal {
            reader.revalidate()?;
            if !self.admitted {
                journal
                    .validate_context(ContextCheck::Proposed {
                        identity: self.identity,
                        prompt: self.input,
                        harness: self.agent.harness_execution_pin(),
                    })
                    .await?;
            }
            journal.validate_context(self.context_check()).await?;
            if let Some(expected) = self.capture {
                // Authorizing today's pending set alone misses a withdrawn attachment.
                let current = journal
                    .prepare_context(ContextRead::Segment(self.identity, self.segment))
                    .await?;
                if current.capture != Some(expected) {
                    return Err(Error::Conflict(
                        "pending context changed; prepare again before submitting",
                    ));
                }
            }
        }
        reader.revalidate()
    }

    fn check_revision(&self, revision: Option<RevisionEvidence<'_>>) -> Result<()> {
        if let Some(revision) = revision {
            self.agent
                .revalidate_tool_revision(revision, self.identity, self.gate)?;
        }
        Ok(())
    }

    fn check_tool(&self, name: &str, revision: Option<RevisionEvidence<'_>>) -> Result<()> {
        self.check_revision(revision)?;
        if !self.agent.tools.allows_bound(
            &self.identity.actor,
            &self.agent.tool_policy,
            name,
            self.gate,
        ) {
            return Err(Error::Denied("tool grant revoked before disclosure"));
        }
        if let Some(tools) = self.round_tools {
            tools.revalidate(self.agent, &self.identity.actor, name)?;
        }
        Ok(())
    }

    async fn dispatch(
        &self,
        reader: &mut SelectionReader,
        declarations: Option<crate::tool::NativeToolDeclarations<'_>>,
        event: HookEvent,
        revision: Option<RevisionEvidence<'_>>,
    ) -> Result<HookEvent> {
        crate::hooks::dispatch_chain(
            self.agent.turn_hooks(),
            HookContext::new(self.turn_id, self.identity),
            event,
            self.agent.options.hook_timeout,
            self.gate.and_then(|gate| gate.hook_continuation_port()),
            declarations.map(|declarations| crate::tool::NativeToolInspectionHost {
                registry: &self.agent.tools,
                authority: &self.agent.binding_authority,
                actor: &self.identity.actor,
                policy: &self.agent.tool_policy,
                declarations,
                gate: self.gate,
            }),
            TurnHookDelivery {
                access: self,
                reader,
                revision,
            },
        )
        .await
    }

    /// Receipts are already settled. Only their model-visible projection can change.
    async fn project_result(
        &self,
        reader: &mut SelectionReader,
        specs: &[ToolSpec],
        call: &ToolCall,
        output: ToolOutput,
        revision: Option<RevisionEvidence<'_>>,
        budget: usize,
    ) -> Result<ToolOutput> {
        let public = if self.agent.turn_hooks().is_empty() {
            output
        } else {
            let visible = self
                .dispatch(
                    reader,
                    Some(crate::tool::NativeToolDeclarations::Invocation(specs)),
                    HookEvent::ToolResult {
                        call: call.clone(),
                        receipt: output.clone(),
                        visible: output,
                    },
                    revision,
                )
                .await?
                .visible_result()?;
            if !visible.fits_budget(budget) {
                return Err(Error::Limit(
                    "tool hook projection exceeded per-call context budget",
                ));
            }
            visible
        };
        self.check(reader).await?;
        self.check_tool(&call.name, revision)?;
        Ok(public)
    }
}

struct TurnHookDelivery<'a> {
    access: &'a TurnAccess<'a>,
    reader: &'a mut SelectionReader,
    revision: Option<RevisionEvidence<'a>>,
}

impl crate::hooks::HookAdmission for TurnHookDelivery<'_> {
    async fn deliver(
        &mut self,
        hook: &dyn Hook,
        ctx: HookContext<'_>,
        event: &HookEvent,
    ) -> Result<HookFlow<HookEvent>> {
        self.access.check(self.reader).await?;
        if let HookEvent::ToolCall { call, .. } | HookEvent::ToolResult { call, .. } = event {
            self.access.check_tool(&call.name, self.revision)?;
        }
        hook.on_hook(ctx, event.clone()).await
    }
}

#[derive(Clone)]
enum DefaultAccount {
    Configured {
        account: AccountDescriptor,
        extend_revision: Option<u64>,
    },
    Selected(ProviderSelection),
}

pub struct Agent {
    executor: Option<Arc<dyn resident::SessionExecutor>>,
    residence: resident::Slot,
    pub(crate) compaction: crate::compaction::live::Live,
    conversation: Arc<Conversation>,
    provider: Arc<dyn Provider>,
    options: AgentOptions,
    hooks: Vec<Arc<dyn Hook>>,
    context_program: Option<Arc<dyn ContextProgram>>,
    tools: ToolRegistry,
    tool_policy: ToolPolicy,
    binding_authority: crate::tool::ToolBindingAuthority,
    scope_lifecycles: Vec<Arc<dyn crate::InvocationScopeLifecycle>>,
    tool_policy_lifecycles: Vec<Arc<dyn crate::ToolPolicyLifecycle>>,
    round_policy: Option<Arc<dyn RoundPolicy>>,
    revision_policy: Option<Arc<dyn crate::tool::ToolRevisionPolicy>>,
    default_pool: ProviderAccounts,
    default_account: Option<DefaultAccount>,
    default_actor: PrincipalId,
    events: Option<broadcast::Sender<AgentEvent>>,
    needs_reconciliation: bool,
    journal: Option<Arc<dyn TurnJournal>>,
    execution_binding: Option<AgentExecutionBinding>,
    execution_scope: Option<crate::ExecutionOwnershipScope>,
    frozen_harness: Option<crate::harness::FrozenHarness>,
    persistence_fault: bool,
    // Ephemeral, data-free transition evidence from the common portable
    // kernel. Never persisted as authority, and no credentials are included.
    last_portable_trace: Vec<PortableEvent>,
}
impl Agent {
    /// Configure subsequent Turns. Never copy a live lease into another Agent.
    pub fn set_session_executor(&mut self, executor: Option<Arc<dyn resident::SessionExecutor>>) {
        self.residence = resident::Slot::Idle;
        self.executor = executor;
    }

    pub fn session_executor(&self) -> Option<Arc<dyn resident::SessionExecutor>> {
        self.executor.clone()
    }

    pub fn residence_lost(&self) -> bool {
        self.residence.lost()
    }

    pub(crate) fn worker_tool(&self, spec: &ToolSpec) -> Result<resident::WorkerTool> {
        let registration = self
            .tools
            .get(&spec.name)
            .ok_or(Error::Denied("unregistered resident Tool"))?;
        if !matches!(spec.effect, ToolEffect::Read | ToolEffect::Control)
            || !registration.source.is_trusted_host()
            || !matches!(
                registration.native_dispatch()?,
                tool::NativeDispatch::Ordinary
            )
            || self.tools.claim_route_of(&spec.name).is_some()
        {
            return Err(Error::Unavailable(
                "unsupported Session worker Tool dispatch",
            ));
        }
        let binding = registration
            .tool
            .worker_binding()
            .ok_or_else(|| Error::Config(format!("{} has no Session worker factory", spec.name)))?;
        Ok(resident::WorkerTool {
            spec: spec.clone(),
            ceiling: self
                .tools
                .result_ceiling_of(&spec.name)
                .ok_or(Error::Denied("missing resident Tool ceiling"))?,
            implementation: binding.implementation,
            config: binding.config,
        })
    }

    pub fn builder(provider: Arc<dyn Provider>, options: AgentOptions) -> AgentBuilder {
        AgentBuilder {
            provider,
            options,
            hooks: Vec::new(),
            context_program: None,
            tools: Vec::new(),
            tool_policy: ToolPolicy::default(),
            binding_authority: crate::tool::ToolBindingAuthority::default(),
            scope_lifecycles: Vec::new(),
            tool_policy_lifecycles: Vec::new(),
            round_policy: None,
            revision_policy: None,
            account: None,
            delegated_default: false,
            selected_parent: None,
        }
    }

    /// Build a child Agent around the exact already-authorized parent
    /// provider/account/model selection. The child shares the registry so
    /// revocation remains live, but starts with isolated conversation state and
    /// no tools/hooks unless the embedding host explicitly adds them.
    pub fn builder_from_selection(
        selection: ProviderSelection,
        options: AgentOptions,
    ) -> AgentBuilder {
        let mut builder = Self::builder(selection.provider_arc(), options);
        builder.selected_parent = Some((selection, None));
        builder
    }

    /// Bind the Agent to a resource owner without configuring a default payer.
    /// Shares the selection's registry. Shorthand prompts cannot charge it.
    pub fn builder_for_explicit_selection(
        owner: PrincipalId,
        selection: ProviderSelection,
        options: AgentOptions,
    ) -> AgentBuilder {
        let mut builder = Self::builder(selection.provider_arc(), options);
        builder.selected_parent = Some((selection, Some(owner)));
        builder
    }
    /// Tool-free side/title execution retains this Agent's context validator.
    /// Fixed Prompt preparation remains in auxiliary_messages; selected Prompt
    /// Hooks run once under the executor's original durable auxiliary admission.
    pub fn auxiliary_executor(&self) -> Result<crate::AuxiliaryExecutor> {
        if self.persistence_fault {
            return Err(Error::Storage(
                "journal failed; reload/recover the session before continuing",
            ));
        }
        if self.needs_reconciliation {
            return Err(Error::Denied(
                "interrupted tool effects require explicit host inspection/acknowledgement",
            ));
        }
        let executor = match &self.frozen_harness {
            Some(harness) => {
                if self.journal.is_none() {
                    return Err(Error::Denied(
                        "harness auxiliary execution requires the original Agent journal",
                    ));
                }
                crate::AuxiliaryExecutor::from_harness(
                    harness,
                    self.execution_binding.as_ref().ok_or(Error::Denied(
                        "harness auxiliary execution requires the original Agent execution binding",
                    ))?,
                    self.hooks.len(),
                    self.options.hook_timeout,
                )?
            }
            None => crate::AuxiliaryExecutor::new(self.hooks.clone(), self.options.hook_timeout)?,
        };
        Ok(executor.with_agent_context(self.journal.clone(), self.execution_scope.as_ref()))
    }

    /// Capture the current public history and effective provider for a tool-free
    /// question alongside the next Turn. Unused handles retain no history.
    pub fn live_auxiliary_context(
        &self,
        selected: &ProviderSelection,
    ) -> Result<crate::LiveAuxiliaryContext> {
        let scope = self.journal_scope()?.ok_or(Error::Unavailable(
            "live side context requires the original scoped Turn journal",
        ))?;
        let selected = match &self.frozen_harness {
            Some(harness) => {
                harness.validate_selection(selected)?;
                harness.selection.clone()
            }
            None => selected.clone(),
        };
        selected.revalidate()?;
        Ok(crate::LiveAuxiliaryContext::new(
            Arc::downgrade(&self.conversation),
            scope,
            self.next_turn_id(),
            selected,
            self.auxiliary_executor()?,
        ))
    }

    pub fn summary_executor(&self) -> Result<crate::SummaryExecutor> {
        let executor = match &self.frozen_harness {
            Some(harness) => crate::SummaryExecutor::from_harness(
                harness,
                self.execution_binding.as_ref().ok_or(Error::Denied(
                    "harness summary requires the original Agent execution binding",
                ))?,
                self.options.hook_timeout,
            ),
            None => crate::SummaryExecutor::new(self.hooks.clone(), self.options.hook_timeout),
        }?;
        Ok(executor.with_owner(self.execution_scope.as_ref()))
    }
    #[cfg(feature = "routing")]
    pub fn routing_executor(&self) -> Result<crate::RoutingExecutor> {
        let executor = match &self.frozen_harness {
            Some(harness) => crate::RoutingExecutor::from_harness(
                harness,
                self.execution_binding.as_ref().ok_or(Error::Denied(
                    "harness routing requires the original Agent execution binding",
                ))?,
                self.options.hook_timeout,
            ),
            None => crate::RoutingExecutor::new(self.hooks.clone(), self.options.hook_timeout),
        }?;
        Ok(executor.with_owner(self.execution_scope.as_ref()))
    }
    pub fn turns(&self) -> &[Turn] {
        self.conversation.turns()
    }

    /// Private attribution matching the active in-memory history only.
    pub fn input_history(&self) -> &crate::input_history::InputHistory {
        &self.conversation.inputs
    }

    /// Recover private labels on inherited Turns of an authorized live fork.
    /// Neither a matching prompt nor a Session ID alone establishes lineage.
    pub fn inherit_input_sources(&mut self, previous: &Agent) {
        // A durable journal already selected the exact nodes. Never overlay
        // its result (including an empty one) with a sibling's live labels.
        if !self.input_history().journaled
            && !previous.input_history().journaled
            && self.actor() == previous.actor()
            && self.journal_owner_incarnation().is_some()
            && self.journal_owner_incarnation() == previous.journal_owner_incarnation()
            && self
                .execution_binding()
                .zip(previous.execution_binding())
                .is_some_and(|(a, b)| a.session_id() == b.session_id())
        {
            let inputs = previous
                .input_history()
                .inherited(previous.turns(), self.turns());
            Arc::make_mut(&mut self.conversation).inputs = inputs;
        }
    }

    pub fn options(&self) -> &AgentOptions {
        &self.options
    }

    pub fn execution_binding(&self) -> Option<&AgentExecutionBinding> {
        self.execution_binding.as_ref()
    }

    pub fn execution_scope(&self) -> Option<&crate::ExecutionOwnershipScope> {
        self.execution_scope.as_ref()
    }

    pub fn harness_execution_pin(&self) -> Option<&crate::HarnessExecutionPin> {
        self.frozen_harness
            .as_ref()
            .map(|harness| harness.pin.as_ref())
    }

    /// Retain managed selections and native custody across installation.
    /// Hosts release this opaque lifetime guard after leaving admission locks so
    /// final native cleanup cannot reenter a locked owner. It grants no access to
    /// the retained components and changes no execution or retirement policy.
    pub fn retain_harness_hook_custody(&self) -> Option<impl Send + Sync + 'static> {
        self.frozen_harness.as_ref().map(|harness| {
            (
                harness.effective_hooks.clone(),
                harness._hook_custody.clone(),
                harness.context.clone(),
                harness.loop_strategy.clone(),
                harness.toolset.clone(),
                harness.selection.clone(),
                harness._route_custody.clone(),
            )
        })
    }

    /// Revalidate and retain the installed Route of an adopted native harness.
    /// Selecting another authorized model requires explicit native activation;
    /// the original account registry and provider handle remain authoritative.
    pub fn frozen_provider_selection(&self) -> Result<Option<ProviderSelection>> {
        self.frozen_harness
            .as_ref()
            .map(|harness| {
                harness.selection.revalidate()?;
                Ok(harness.selection.clone())
            })
            .transpose()
    }

    /// Prepare adoption or restoration of the existing native tools, hooks and route.
    /// The host supplies the exact current binding pin when restoring a fresh Agent.
    /// No registry, grant, history or durable binding changes during preparation.
    /// Pass fixed dependencies as `custody`; stage independently owned Hook
    /// dependencies with [`crate::FrozenHarnessInstallation::with_hooks`].
    ///
    /// Instructions and model/tool/output ceilings are installed together.
    /// Hosted execution also requires the original Envelope to enforce the
    /// requested child/depth ceilings. Direct execution supports zero children
    /// and depth, with no registered Control or Unknown tool effects.
    pub fn prepare_frozen_harness<T: Send + Sync + 'static>(
        &mut self,
        pin: crate::HarnessExecutionPin,
        system_prompt: String,
        limits: aw_agent_kernel::envelope::Budget,
        custody: T,
    ) -> Result<crate::FrozenHarnessInstallation<'_>> {
        self.prepare_frozen_harness_with_hooks(
            pin,
            system_prompt,
            limits,
            Vec::new(),
            Arc::new(custody),
        )
    }

    /// Stage exact native adoption with an ordered harness Hook segment.
    ///
    /// Fixed host hooks run first and remain installed. Selected hooks run
    /// afterward through the original Turn dispatcher, with its validation,
    /// cancellation and continuation gates. Summary, routing and side/title Step
    /// executors capture this chain with its exact Agent scope. Side/title also
    /// dispatch the selected Prompt suffix after auxiliary admission. Fixed
    /// Prompt preparation keeps its host hooks.
    /// The trusted host resolves exact hooks and commits their matching durable
    /// binding before installing this guard. Custody is retained only for its
    /// lifetime; it is never downcast or invoked and conveys no authority.
    pub fn prepare_frozen_harness_with_hooks(
        &mut self,
        pin: crate::HarnessExecutionPin,
        system_prompt: String,
        limits: aw_agent_kernel::envelope::Budget,
        ordered_hooks: Vec<Arc<dyn Hook>>,
        custody: Arc<dyn Send + Sync>,
    ) -> Result<crate::FrozenHarnessInstallation<'_>> {
        self.require_unfrozen_harness()?;
        pin.validate()?;
        self.validate_frozen_harness_preparation(&system_prompt, limits)?;
        let effective_hooks = self.prepare_harness_hook_chain(ordered_hooks)?;
        let selection = self.default_selection()?;
        Ok(crate::FrozenHarnessInstallation {
            agent: self,
            harness: crate::harness::FrozenHarness {
                pin: Arc::new(pin),
                selection,
                limits,
                effective_hooks,
                context: None,
                loop_strategy: None,
                toolset: None,
                allowed_tool_mask: u32::MAX,
                _route_custody: None,
                custody: custody.clone(),
                _hook_custody: custody,
            },
            system_prompt,
        })
    }

    /// Prepare an instructions/limits update over the same installed native closure.
    /// The original provider selection and component custody are retained exactly.
    ///
    /// The trusted host must check the component closure and commit the expected
    /// binding through its original admission owner before installing this guard.
    /// Preparation changes no Agent state, and a rejected CAS can drop it safely.
    pub fn prepare_frozen_harness_replacement(
        &mut self,
        expected: &crate::HarnessExecutionPin,
        next: crate::HarnessExecutionPin,
        system_prompt: String,
        limits: aw_agent_kernel::envelope::Budget,
    ) -> Result<crate::FrozenHarnessInstallation<'_>> {
        expected.validate()?;
        next.validate()?;
        self.validate_frozen_harness_preparation(&system_prompt, limits)?;
        let current = self.frozen_harness.as_ref().ok_or(Error::Conflict(
            "native harness replacement requires an installed harness",
        ))?;
        if current.pin.as_ref() != expected {
            return Err(Error::Conflict(
                "installed native harness differs from expected binding",
            ));
        }
        let next_revision = expected
            .binding_revision
            .checked_add(1)
            .ok_or(Error::Limit("harness binding revision exhausted"))?;
        if next.binding_revision != next_revision {
            return Err(Error::Conflict(
                "native harness replacement must advance binding revision once",
            ));
        }
        current.selection.revalidate()?;
        let harness = crate::harness::FrozenHarness {
            pin: Arc::new(next),
            selection: current.selection.clone(),
            limits,
            effective_hooks: current.effective_hooks.clone(),
            context: current.context.clone(),
            loop_strategy: current.loop_strategy.clone(),
            toolset: current.toolset.clone(),
            allowed_tool_mask: current.allowed_tool_mask,
            _route_custody: current._route_custody.clone(),
            custody: current.custody.clone(),
            _hook_custody: current._hook_custody.clone(),
        };
        Ok(crate::FrozenHarnessInstallation {
            agent: self,
            harness,
            system_prompt,
        })
    }

    /// Stage replacement of the selected Hook segment together with the exact
    /// next binding, instructions and limits. Fixed host hooks and original
    /// provider/tool custody remain retained. Rejected preparation or a dropped
    /// guard leaves the complete installed chain unchanged.
    pub fn prepare_frozen_harness_replacement_with_hooks(
        &mut self,
        expected: &crate::HarnessExecutionPin,
        next: crate::HarnessExecutionPin,
        system_prompt: String,
        limits: aw_agent_kernel::envelope::Budget,
        ordered_hooks: Vec<Arc<dyn Hook>>,
        hook_custody: Arc<dyn Send + Sync>,
    ) -> Result<crate::FrozenHarnessInstallation<'_>> {
        self.prepare_frozen_harness_replacement(expected, next, system_prompt, limits)?
            .with_hooks(ordered_hooks, hook_custody)
    }

    pub(crate) fn prepare_harness_hook_chain(
        &self,
        ordered_hooks: Vec<Arc<dyn Hook>>,
    ) -> Result<Vec<Arc<dyn Hook>>> {
        let count = self.hooks.len().saturating_add(ordered_hooks.len());
        if count > crate::limits::MAX_AGENT_HOOKS {
            return Err(Error::Limit("too many hooks"));
        }
        let mut effective = Vec::with_capacity(count);
        effective.extend(self.hooks.iter().cloned());
        effective.extend(ordered_hooks);
        crate::extension::validate_hooks(&effective)?;
        crate::extension::validate_tool_scopes(&effective, &self.binding_authority, &self.tools)?;
        Ok(effective)
    }

    // Immutable for the lifetime of the Turn's exclusive Agent borrow; changed
    // only through the original staged native installation.
    fn turn_hooks(&self) -> &[Arc<dyn Hook>] {
        self.frozen_harness.as_ref().map_or_else(
            || self.hooks.as_slice(),
            |harness| harness.effective_hooks.as_slice(),
        )
    }

    fn turn_toolset(&self) -> Option<&ToolSelection> {
        self.frozen_harness
            .as_ref()
            .and_then(|harness| harness.toolset.as_ref())
            .map(|toolset| toolset.selection.as_ref())
    }

    fn turn_tool_mask(&self) -> u32 {
        self.frozen_harness
            .as_ref()
            .map_or(u32::MAX, |harness| harness.allowed_tool_mask)
    }

    pub(crate) fn tool_allowlist_mask(&self, names: Option<&[String]>) -> Result<u32> {
        crate::tool::NativeToolVisibilityState::allowed_mask(&self.tools, names)
    }

    pub(crate) fn validate_toolset(&self, selection: &ToolSelection) -> Result<()> {
        selection.validate_for(&self.binding_authority, &self.tools)
    }

    pub(crate) fn validate_context_program(&self, program: &dyn ContextProgram) -> Result<()> {
        crate::context_program::validate_tool_scope(program, &self.binding_authority, &self.tools)
    }

    fn turn_context_program(&self) -> Option<&Arc<dyn ContextProgram>> {
        self.frozen_harness
            .as_ref()
            .and_then(|harness| harness.context.as_ref())
            .map(|context| &context.program)
            .or(self.context_program.as_ref())
    }

    fn validate_frozen_harness_preparation(
        &self,
        system_prompt: &str,
        limits: aw_agent_kernel::envelope::Budget,
    ) -> Result<()> {
        if !self.compaction.empty() {
            return Err(Error::Denied(
                "live compaction is not part of this frozen harness pin",
            ));
        }
        if self.journal.is_none() {
            return Err(Error::Denied(
                "native harness installation requires its original Turn journal",
            ));
        }
        if self.needs_reconciliation() {
            return Err(Error::Denied(
                "Agent needs factual inspection before harness installation",
            ));
        }
        if !limits.valid() || limits.max_output_bytes > crate::limits::MAX_OUTPUT_BYTES {
            return Err(Error::Config("unsupported frozen harness limits".into()));
        }
        Conversation::validate_system(system_prompt)?;
        self.options.validate()?;
        self.tool_policy.validate()?;
        if let Some(program) = self.turn_context_program() {
            self.validate_context_program(program.as_ref())?;
        }
        Ok(())
    }

    pub(crate) fn install_frozen_harness(
        &mut self,
        harness: crate::harness::FrozenHarness,
        system_prompt: String,
    ) {
        self.options.system_prompt = system_prompt.clone();
        self.options.model = harness.selection.identity().model.clone();
        Arc::make_mut(&mut self.conversation).install_system(system_prompt);
        self.options.max_output_bytes = harness.limits.max_output_bytes;
        self.tool_policy.max_model_rounds = harness.limits.max_model_rounds;
        self.tool_policy.max_tool_calls = harness.limits.max_tool_calls;
        if let Some(selected) = &harness.loop_strategy {
            let unchanged = self
                .frozen_harness
                .as_ref()
                .and_then(|current| current.loop_strategy.as_ref())
                .is_some_and(|current| Arc::ptr_eq(&current.strategy, &selected.strategy));
            if !unchanged {
                self.apply_tool_parallelism(selected.strategy.parallelism());
            }
        }
        // Release the previous custody only after every field and the exact pin
        // describe the installed execution; no retirement runs mid-installation.
        drop(self.frozen_harness.replace(harness));
    }

    fn require_unfrozen_harness(&self) -> Result<()> {
        if self.frozen_harness.is_some() {
            Err(Error::Conflict(
                "frozen harness composition cannot be changed in place",
            ))
        } else {
            Ok(())
        }
    }

    fn validate_frozen_execution(
        &self,
        selected: &ProviderSelection,
        gate: Option<&dyn crate::control::AgentStepGate>,
    ) -> Result<()> {
        let Some(harness) = &self.frozen_harness else {
            return Ok(());
        };
        harness.validate_selection(selected)?;
        if let Some(gate) = gate {
            gate.validate_harness_budget(harness.limits)
        } else if harness.limits.max_children != 0
            || harness.limits.max_depth != 0
            || self.tools.tools.keys().any(|name| {
                matches!(
                    self.tools.effect_of(name),
                    Some(ToolEffect::Control | ToolEffect::Unknown) | None
                )
            })
        {
            Err(Error::Denied(
                "frozen harness child/depth limits require the original Actor Envelope",
            ))
        } else {
            Ok(())
        }
    }

    /// Allocate a fresh Agent execution identity while preserving only the
    /// embedding host's provider/tool and fixed Hook/Context configuration. Conversation, journal,
    /// Session binding, causal execution scope, reconciliation state and
    /// provider-private continuation and managed Hook/Context/Strategy/Toolset/Route custody are not carried across.
    /// The current model, ToolPolicy resource snapshot and shared runtime lifecycles
    /// remain host configuration; no selected component identity or harness evidence is inherited.
    pub fn fresh_execution_identity(&self) -> Result<Self> {
        if self
            .tools
            .tools
            .values()
            .any(|entry| entry.tool.agent_private())
        {
            return Err(Error::Denied("private Tool requires a fresh Agent binding"));
        }
        self.options.validate()?;
        self.tool_policy.validate()?;
        crate::extension::validate_hooks(&self.hooks)?;
        crate::extension::validate_tool_scopes(&self.hooks, &self.binding_authority, &self.tools)?;
        if let Some(program) = &self.context_program {
            self.validate_context_program(program.as_ref())?;
        }
        Ok(Self {
            executor: self.executor.clone(),
            residence: resident::Slot::Idle,
            compaction: Default::default(),
            conversation: Arc::new(Conversation::new(self.options.system_prompt.clone())?),
            provider: self.provider.clone(),
            options: self.options.clone(),
            hooks: self.hooks.clone(),
            context_program: self.context_program.clone(),
            tools: self.tools.clone(),
            tool_policy: self.tool_policy.clone(),
            binding_authority: self.binding_authority.clone(),
            scope_lifecycles: self.scope_lifecycles.clone(),
            tool_policy_lifecycles: self.tool_policy_lifecycles.clone(),
            round_policy: self.round_policy.clone(),
            revision_policy: self.revision_policy.clone(),
            default_pool: self.default_pool.clone(),
            default_account: self.default_account.clone(),
            default_actor: self.default_actor.clone(),
            events: self.events.clone(),
            needs_reconciliation: false,
            journal: None,
            execution_binding: None,
            execution_scope: None,
            frozen_harness: None,
            persistence_fault: false,
            last_portable_trace: Vec::new(),
        })
    }

    /// Bind one temporary causal execution scope to the current work. This is
    /// intentionally independent from the Agent's immutable Session identity.
    pub fn bind_execution_scope(&mut self, scope: crate::ExecutionOwnershipScope) -> Result<()> {
        match &self.execution_scope {
            None => {
                self.execution_scope = Some(scope);
                Ok(())
            }
            Some(current) if current.same_instance(&scope) => Ok(()),
            Some(_) => Err(Error::Conflict(
                "Agent already carries another live execution ownership scope",
            )),
        }
    }

    pub fn clear_execution_scope(&mut self) {
        self.execution_scope = None;
    }

    /// Bind this Agent once to one authoritative Session-derived identity.
    /// Repeating the exact binding is idempotent; retargeting is forbidden.
    pub fn bind_execution_owner(&mut self, binding: AgentExecutionBinding) -> Result<()> {
        if let Some(scope) = self.journal_scope()? {
            if !binding.matches_scope(&scope) {
                return Err(Error::Conflict(
                    "Agent execution binding does not match its journal Session/branch",
                ));
            }
        }
        match &self.execution_binding {
            None => {
                self.execution_binding = Some(binding);
                Ok(())
            }
            Some(current) if current == &binding => Ok(()),
            Some(_) => Err(Error::Conflict(
                "live Agent execution identity cannot be rebound",
            )),
        }
    }
    /// User-authorized safe-provider-attempt ceiling. Unlike retrying an
    /// uncertain HTTP error, BeforeDispatch explicitly attests no vendor
    /// bytes were emitted. The same exact account/model is revalidated.
    pub fn set_pre_dispatch_retries(&mut self, retries: u8) -> Result<()> {
        self.set_pre_dispatch_policy(RetryPolicy {
            pre_dispatch_retries: retries,
            ..self.options.retry
        })
    }
    pub fn set_pre_dispatch_policy(&mut self, policy: RetryPolicy) -> Result<()> {
        self.require_unfrozen_harness()?;
        self.options.retry = policy.validate()?;
        Ok(())
    }
    /// Atomically replace the host-owned tool scheduling ceilings. No tool
    /// permission is created by this setting. Every registered runtime first
    /// validates the complete snapshot; publication happens only if all accept.
    pub fn set_tool_parallelism(&mut self, next: crate::ToolParallelism) -> Result<()> {
        self.require_unfrozen_harness()?;
        self.validate_tool_parallelism(next)?;
        self.apply_tool_parallelism(next);
        Ok(())
    }

    pub(crate) fn validate_tool_parallelism(&self, next: crate::ToolParallelism) -> Result<()> {
        let next = next.validate()?;
        for lifecycle in &self.tool_policy_lifecycles {
            lifecycle.validate_parallelism(next)?;
        }
        Ok(())
    }

    fn apply_tool_parallelism(&mut self, next: crate::ToolParallelism) {
        self.tool_policy.set_parallelism(next);
        for lifecycle in &self.tool_policy_lifecycles {
            lifecycle.apply_parallelism(next);
        }
    }

    /// Explicit host resource ceiling. 16 by default; no read permission is
    /// created by this setting, even at the maximum supported 128.
    pub fn set_max_parallel_reads(&mut self, value: usize) -> Result<()> {
        let mut next = self.tool_policy.parallelism();
        next.max_parallel_reads = value;
        self.set_tool_parallelism(next)
    }
    /// The host permits concurrent TRUSTED Bash only when explicitly enabled.
    /// The model must additionally mark each command parallel=true; this does
    /// not change Process/Unknown journal and reconciliation semantics.
    pub fn set_parallel_bash(&mut self, enabled: bool, limit: usize) -> Result<()> {
        let mut next = self.tool_policy.parallelism();
        next.allow_parallel_shell = enabled;
        next.max_parallel_shell = limit;
        self.set_tool_parallelism(next)
    }
    /// The most recent actual hosted turn's portable transition decisions.
    /// For std/embedded parity inspection only; not a persisted replay plan.
    pub fn portable_trace(&self) -> &[PortableEvent] {
        &self.last_portable_trace
    }
    pub fn actor(&self) -> &PrincipalId {
        &self.default_actor
    }
    /// Trusted embedding host only: registration is not exposed as a browser API.
    pub fn register_provider_account(
        &self,
        account: AccountDescriptor,
        provider: Arc<dyn Provider>,
    ) -> Result<()> {
        self.require_unfrozen_harness()?;
        self.default_pool.register(account, provider)
    }
    pub fn provider_accounts(&self) -> ProviderAccounts {
        self.default_pool.clone()
    }
    pub fn tool_specs(&self) -> Vec<ToolSpec> {
        self.tools.visible_selected(
            &self.default_actor,
            &self.tool_policy,
            self.turn_toolset(),
            self.turn_tool_mask(),
        )
    }
    /// Registration contract only. A current grant is still required for every dispatch.
    pub fn requires_native_approval(&self, name: &str) -> bool {
        self.tools
            .get(name)
            .is_some_and(|tool| tool.requires_native_approval)
    }
    /// Host-only registration preflight. This includes ungranted tools so an
    /// external adapter can reject collisions/capacity *before* publishing any
    /// part of a discovered source batch. It never confers a grant.
    pub fn registered_tool_names(&self) -> Vec<String> {
        self.tools.tools.keys().cloned().collect()
    }
    /// Exact current registry/source/effect snapshot for host-owned Job planning.
    /// This creates no new grant: the tool must already be visible to `actor`
    /// under the current ToolPolicy.
    pub fn tool_binding_authority(&self) -> crate::tool::ToolBindingAuthority {
        self.binding_authority.clone()
    }

    pub fn permitted_tool_binding(
        &self,
        actor: &PrincipalId,
        name: &str,
    ) -> Result<crate::tool::ToolBindingSnapshot> {
        self.binding_authority.permitted_binding(actor, name)
    }

    pub fn revalidate_tool_binding(
        &self,
        actor: &PrincipalId,
        binding: &crate::tool::ToolBindingSnapshot,
    ) -> Result<()> {
        self.binding_authority.revalidate(actor, binding)
    }
    /// Host-only hook metadata. Remote manifest names do not authorize
    /// gates; approval is a separate host decision before registration.
    pub fn registered_hook_names(&self) -> Vec<String> {
        self.turn_hooks()
            .iter()
            .map(|hook| hook.name().to_owned())
            .collect()
    }
    /// Attach a trusted-host selected hook to the existing Agent. The same
    /// ordered, bounded hook gates apply to CLI full and JSONL minimal.
    pub fn register_host_hook(&mut self, hook: Arc<dyn Hook>) -> Result<()> {
        self.install_source_batch(vec![hook], Vec::new(), Vec::new())
    }

    /// Trusted embedding-host registration of one additional tool for this
    /// Agent's already-authenticated default actor. This never changes provider
    /// accounts, filesystem roots, or another actor's grants.
    pub fn register_host_tool(&mut self, tool: Arc<dyn Tool>) -> Result<()> {
        self.require_unfrozen_harness()?;
        // Register once and grant the exact validated cached name; do not
        // re-read a potentially stateful third-party Tool::spec implementation.
        let mut tools = self.tools.clone();
        let name = tools.register_with_name(tool, ToolSource::trusted_host(), None)?;
        let effect = tools
            .effect_of(&name)
            .ok_or(Error::Denied("registered trusted host tool effect missing"))?;
        let mut policy = self.tool_policy.clone();
        policy.permit_host(self.default_actor.clone(), &name, effect)?;
        self.publish_tool_update(Some(tools), policy)
    }
    /// Register a third-party tool without granting it to anyone. Its source
    /// epoch is host-minted; neither an MCP schema nor a plugin may claim
    /// ordinary trusted-host tool authority.
    pub fn register_source_tool(
        &mut self,
        tool: Arc<dyn Tool>,
        source: crate::tool::ToolSource,
    ) -> Result<()> {
        self.install_source_batch(Vec::new(), vec![(tool, source)], Vec::new())
    }

    /// Install host-selected hooks and external tools on this Agent. Registrations
    /// are inert unless independently granted by exact Actor, name and source.
    /// Publish once, after every hook, registration and grant has validated.
    pub fn install_source_batch(
        &mut self,
        hooks: Vec<Arc<dyn Hook>>,
        registrations: Vec<(Arc<dyn Tool>, ToolSource)>,
        grants: Vec<(PrincipalId, String, ToolSource)>,
    ) -> Result<()> {
        self.install_source_entries(hooks, registrations, grants, std::iter::empty())
    }

    pub(crate) fn install_source_entries(
        &mut self,
        hooks: Vec<Arc<dyn Hook>>,
        registrations: Vec<(Arc<dyn Tool>, ToolSource)>,
        grants: Vec<(PrincipalId, String, ToolSource)>,
        entries: impl ExactSizeIterator<Item = Arc<crate::tool::RegisteredTool>>,
    ) -> Result<()> {
        let update_tools = !registrations.is_empty() || !grants.is_empty() || entries.len() != 0;
        if hooks.is_empty() && !update_tools {
            return Ok(());
        }
        self.require_unfrozen_harness()?;
        let hooks = if hooks.is_empty() {
            None
        } else {
            let mut next = self.hooks.clone();
            next.extend(hooks);
            crate::extension::validate_hooks(&next)?;
            crate::extension::validate_tool_scopes(&next, &self.binding_authority, &self.tools)?;
            Some(next)
        };
        if update_tools {
            let mut tools = self.tools.clone();
            let mut policy = self.tool_policy.clone();
            for entry in entries {
                tools.bind_entry(entry)?;
            }
            for (tool, source) in registrations {
                if source.kind == aw_agent_kernel::capability::SourceKind::Host {
                    return Err(Error::Denied(
                        "external registrations cannot impersonate a Host tool source",
                    ));
                }
                tools.register_from(tool, source)?;
            }
            for (actor, name, source) in grants {
                policy.permit_registered_source(&tools, actor, &name, &source)?;
            }
            self.publish_tool_update(Some(tools), policy)?;
        }
        if let Some(hooks) = hooks {
            self.hooks = hooks;
        }
        Ok(())
    }

    /// Grant the exact currently registered external tool source/effect.
    /// Host tools use the same predicate via trusted-host registration.
    pub fn permit_registered_source_tool(
        &mut self,
        actor: PrincipalId,
        name: &str,
        expected_source: &crate::tool::ToolSource,
    ) -> Result<()> {
        let mut policy = self.tool_policy.clone();
        policy.permit_registered_source(&self.tools, actor, name, expected_source)?;
        self.publish_tool_update(None, policy)
    }

    // Do not install registrations or mint grants on the Agent until its
    // live binding reader accepts them.
    fn publish_tool_update(
        &mut self,
        tools: Option<ToolRegistry>,
        policy: ToolPolicy,
    ) -> Result<()> {
        self.binding_authority
            .publish(tools.as_ref().unwrap_or(&self.tools), &policy)?;
        if let Some(tools) = tools {
            self.tools = tools;
        }
        self.tool_policy = policy;
        Ok(())
    }

    /// Trusted-host counterpart to external-source regrant. This does not
    /// register or replace a tool; it only restores the exact already-registered
    /// Host source/effect for an actor and publishes a fresh grant generation.
    pub fn permit_registered_host_tool(&mut self, actor: PrincipalId, name: &str) -> Result<()> {
        let source = self
            .tools
            .source_of(name)
            .ok_or(Error::Denied("tool not registered"))?;
        if source != &crate::tool::ToolSource::trusted_host() {
            return Err(Error::Denied("registered tool is not a trusted Host tool"));
        }
        let effect = self
            .tools
            .effect_of(name)
            .ok_or(Error::Denied("tool effect missing"))?;
        let mut policy = self.tool_policy.clone();
        policy.permit_host(actor, name, effect)?;
        self.publish_tool_update(None, policy)
    }

    /// Trusted-host capability that deliberately has no model ToolSpec, such
    /// as live Process stdin. It uses the same exact source/effect/site grant
    /// table and publication generation without registering a callable tool.
    pub fn permit_host_capability(
        &mut self,
        actor: PrincipalId,
        name: &str,
        effect: &crate::ToolEffect,
    ) -> Result<()> {
        let mut policy = self.tool_policy.clone();
        policy.permit_host(actor, name, effect)?;
        self.publish_tool_update(None, policy)
    }

    /// Revoke a non-model trusted-host capability while leaving the provider
    /// catalog unchanged.
    pub fn revoke_host_capability(&mut self, actor: &PrincipalId, name: &str) -> Result<()> {
        self.tool_policy
            .revoke_source(actor, name, &crate::tool::ToolSource::trusted_host());
        self.binding_authority
            .publish(&self.tools, &self.tool_policy)
    }

    /// Revoke a set of already-registered grants as one host-policy update.
    /// All grants are removed before publishing the read-only binding snapshot,
    /// so rollback cannot expose a partially revoked authority view.
    pub fn revoke_registered_source_tools<I, S>(
        &mut self,
        actor: &PrincipalId,
        names: I,
        source: &crate::tool::ToolSource,
    ) -> Result<()>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for name in names {
            self.tool_policy.revoke_source(actor, name.as_ref(), source);
        }
        self.binding_authority
            .publish(&self.tools, &self.tool_policy)
    }

    /// One-tool specialization of the atomic host-policy revocation path.
    /// In-flight effects still obey the existing journal's unknown-effect fencing.
    pub fn revoke_registered_source_tool(
        &mut self,
        actor: &PrincipalId,
        name: &str,
        source: &crate::tool::ToolSource,
    ) -> Result<()> {
        self.revoke_registered_source_tools(actor, [name], source)
    }

    pub fn tool_parallelism(&self) -> crate::ToolParallelism {
        self.tool_policy.parallelism()
    }

    pub fn tool_execution_site(&self) -> &str {
        &self.tool_policy.execution_site
    }
    /// Revalidate the installed harness route or select the configured default account and model.
    pub fn default_selection(&self) -> Result<ProviderSelection> {
        if let Some(selection) = self.frozen_provider_selection()? {
            Ok(selection)
        } else {
            let account = self.default_account.as_ref().ok_or(Error::Denied(
                "Agent requires an explicit provider selection",
            ))?;
            match account {
                DefaultAccount::Configured { account, .. } => {
                    self.default_pool
                        .select(&self.default_actor, &account.id, &self.options.model)
                }
                DefaultAccount::Selected(original) => original.select_model(&self.options.model),
            }
        }
    }

    /// Prepare a new single-user Session with an already-authorized personal
    /// account from this Agent's registry. No account or tool grant is published.
    pub fn with_initial_personal_selection(&self, selected: &ProviderSelection) -> Result<Self> {
        self.require_unfrozen_harness()?;
        if self.default_account.is_none()
            || self.execution_binding.is_some()
            || self.execution_scope.is_some()
            || self.journal.is_some()
            || self.next_turn_id() != 1
            || self.needs_reconciliation()
            || !self.context_blocks().is_empty()
        {
            return Err(Error::Denied(
                "initial selection requires a fresh unbound Agent with a default account",
            ));
        }
        let identity = selected.identity();
        let current = self
            .default_pool
            .select_exact(&self.default_actor, identity)?;
        if !current.same_account_registration(selected)
            || !matches!(&identity.account_owner, AccountOwner::User(owner) if owner == &self.default_actor)
            || !matches!(&identity.payer, BillingOwner::User(payer) if payer == &self.default_actor)
        {
            return Err(Error::Denied(
                "initial selection requires the original personal account registration",
            ));
        }
        let mut next = self.fresh_execution_identity()?;
        next.provider = current.provider_arc();
        next.default_account = Some(DefaultAccount::Selected(current));
        next.options.profile.clone_from(&identity.account_id);
        next.options.model.clone_from(&identity.model);
        next.options.validate()?;
        Ok(next)
    }

    /// Whether shorthand prompts have a configured account; not a live grant.
    pub fn has_default_account(&self) -> bool {
        self.default_account.is_some()
    }

    pub fn default_identity(&self) -> Result<InvocationIdentity> {
        Ok(self.default_selection()?.identity().clone())
    }
    /// Memory-only reset. Persistent owners must create/switch a stored branch
    /// through their store and then load_history; reset never deletes history.
    pub fn reset(&mut self) -> Result<()> {
        if self.journal.is_some() {
            return Err(Error::Denied(
                "use the persistent session controller to create a new conversation",
            ));
        }
        self.compaction.clear()?;
        self.residence.retire();
        Arc::make_mut(&mut self.conversation).clear();
        self.last_portable_trace.clear();
        Ok(())
    }
    /// Next local Turn ID; observing it does not reserve admission.
    pub fn next_turn_id(&self) -> u64 {
        self.conversation.next_turn_id()
    }

    /// Compare a private projection against accepted context, never a
    /// pending Turn, failed attachment or an uncommitted prompt hook.
    pub fn accepted_context_digest(&self) -> Result<[u8; 32]> {
        if self.needs_reconciliation() {
            return Err(Error::Conflict("unsettled Agent history"));
        }
        Message::public_digest(&self.conversation.public_messages()?)
    }

    /// Compare a plain opening before a retry fork, using only already loaded
    /// history. Failed Turns are not provider context. The host still checks
    /// the original Input, pending context, authority and eligibility to retry.
    pub fn opening_retry_projection(
        &self,
        selected: &ProviderSelection,
        prompt: &str,
    ) -> Result<[u8; 32]> {
        let messages = self.conversation.projected_prompt(prompt, 0, None)?;
        validate_messages(&messages)?;
        self.retry_projection_for_messages(selected, &messages)
    }

    fn require_retry_history(
        &self,
        selected: &ProviderSelection,
        messages: &[Message],
        files: &[ToolSpec],
    ) -> Result<()> {
        // Never consult a live compaction menu, Hook or Context program here.
        if self.needs_reconciliation()
            || self.execution_scope.is_some()
            || self.frozen_harness.is_some()
            || !self.compaction.empty()
            || !self.turn_hooks().is_empty()
            || self.round_policy.is_some()
            || self.turn_context_program().is_some()
            || !self.context_blocks().is_empty()
        {
            return Err(Error::Unavailable(
                "retry requires a plain model-only Agent",
            ));
        }

        // Plain openings stay tool-free. A file checkpoint may include
        // completed traces under the same actor and live file declarations.
        let invalid = || Error::Unavailable("retry requires public, complete local history");
        let plain = |m: &Message, role| {
            m.role == role
                && m.tool_calls.is_empty()
                && m.tool_call_id.is_none()
                && m.name.is_none()
                && m.provider_context.is_none()
        };
        let mut rest = messages;
        if !self.options.system_prompt.is_empty() {
            let (system, tail) = rest.split_first().ok_or_else(invalid)?;
            if !plain(system, Role::System) {
                return Err(invalid());
            }
            rest = tail;
        }
        for completed in self
            .turns()
            .iter()
            .filter(|t| t.outcome == Outcome::Completed)
        {
            let (pair, tail) = rest
                .split_at_checked(completed.context_messages.len().max(2))
                .ok_or_else(invalid)?;
            let [user, trace @ .., assistant] = pair else {
                return Err(invalid());
            };
            if !plain(user, Role::User)
                || !plain(assistant, Role::Assistant)
                || (!trace.is_empty()
                    && (completed.actor.as_ref() != Some(self.actor())
                        || Self::file_rounds(trace, &completed.tool_records, files, false)
                            .is_none()))
            {
                return Err(invalid());
            }
            rest = tail;
        }
        if !matches!(rest, [last] if plain(last,Role::User)) {
            return Err(invalid());
        }
        let identity = selected.identity();
        if &identity.actor != self.actor() || !selected.same_selection(&self.default_selection()?) {
            return Err(Error::Denied("retry requires the live default selection"));
        }
        Ok(())
    }

    fn retry_projection_for_messages(
        &self,
        selected: &ProviderSelection,
        messages: &[Message],
    ) -> Result<[u8; 32]> {
        self.require_retry_history(selected, messages, &[])?;
        if !self.tools.tools.is_empty() {
            return Err(Error::Unavailable("opening retry requires no Tools"));
        }
        let identity = selected.identity();
        let request = selected
            .provider()
            .retry_projection(
                crate::RetryKind::Opening,
                &crate::ModelRequest::new(&identity.model, messages, &[]),
            )
            .ok_or(Error::Unavailable("provider cannot project this retry"))?;
        selected.revalidate()?;

        // Bind the full identity (including credential version and grant
        // revision), not the local Turn/message IDs that change across forks.
        let mut digest = Sha256::new();
        digest.update(b"aw-opening-retry-projection-v1\0");
        digest.update(request);
        serde_json::to_writer(&mut digest, identity)
            .map_err(|_| Error::Protocol("cannot encode retry identity"))?;
        Ok(digest.finalize().into())
    }

    pub fn history_state(&self) -> HistoryState {
        self.conversation.history_state(self.needs_reconciliation())
    }
    pub fn context_blocks(&self) -> &[crate::ContextBlock] {
        self.conversation.context_blocks()
    }

    /// Build authorized public conversation context with fixed host hooks,
    /// without admitting a Turn or inheriting its selected harness hooks.
    /// Trusted hosts use this with the independently journaled, tool-free
    /// AuxiliaryExecutor for side questions/generated metadata. A native captured
    /// executor applies its selected Prompt suffix only after that admission.
    /// Use run_auxiliary to include this preparation in the caller's deadline.
    pub async fn auxiliary_messages(
        &self,
        selected: &ProviderSelection,
        prompt: &str,
    ) -> Result<Vec<Message>> {
        let owner = self
            .execution_scope()
            .map(ExecutionOwnershipScope::cancellation);
        let cancel = async {
            match owner {
                Some(token) => token.cancelled().await,
                None => std::future::pending().await,
            }
        };
        tokio::pin!(cancel);
        self.auxiliary_executor()?
            .idle_messages(
                &self.conversation,
                selected,
                prompt,
                &mut crate::cancellation::ExecutionWindow {
                    cancel,
                    timer: None,
                },
            )
            .await
    }

    pub(crate) fn auxiliary_conversation(&self) -> &Conversation {
        &self.conversation
    }

    /// Non-authorizing native identity for a private provider projection.
    pub fn journal_binding(&self) -> Option<crate::provider::JournalBinding> {
        self.journal
            .as_ref()
            .map(crate::provider::JournalBinding::new)
    }

    pub fn is_journaled(&self) -> bool {
        self.journal.is_some()
    }
    /// Storage owner captured by the attached journal, not the current host default.
    pub fn journal_owner_incarnation(&self) -> Option<&str> {
        self.journal.as_ref()?.owner_incarnation()
    }
    /// Source of truth for an already authenticated Session/branch binding.
    /// No new Session grant can be constructed from an Actor's display name.
    pub fn journal_scope(&self) -> Result<Option<crate::InvocationScope>> {
        self.journal
            .as_ref()
            .map_or(Ok(None), |journal| journal.invocation_scope())
    }

    /// Trusted-host causal binding; never model-callable and never a grant.
    pub fn bind_event_input(&self, delivery_id: &str) -> Result<()> {
        self.journal
            .as_ref()
            .ok_or(Error::Denied("EventInput binding requires a journal"))?
            .bind_event_input(delivery_id)
    }

    pub fn clear_event_input(&self, delivery_id: &str) -> Result<()> {
        self.journal
            .as_ref()
            .ok_or(Error::Denied("EventInput binding requires a journal"))?
            .clear_event_input(delivery_id)
    }

    /// A pending argument revision remains bound to the exact tool source,
    /// effect and independently approved host policy even after awaited
    /// hooks/journal steps. A recorded revision is not a reusable grant.
    fn revalidate_tool_revision(
        &self,
        evidence: RevisionEvidence<'_>,
        identity: &InvocationIdentity,
        gate: Option<&dyn crate::control::AgentStepGate>,
    ) -> Result<()> {
        let RevisionEvidence {
            original,
            revised,
            spec,
            source: expected_source,
            effect: expected_effect,
        } = evidence;
        let current = self
            .tools
            .source_of(&original.name)
            .ok_or(Error::Denied("tool source disappeared during revision"))?;
        if current != expected_source
            || &spec.effect != expected_effect
            || !self
                .tools
                .allows_bound(&identity.actor, &self.tool_policy, &original.name, gate)
        {
            return Err(Error::Denied("tool revision source/effect/grant revoked"));
        }
        let policy = self
            .revision_policy
            .as_ref()
            .ok_or(Error::Denied("tool revision has no host approval policy"))?;
        crate::tool::check_revision_policy(
            policy.as_ref(),
            original,
            revised,
            spec,
            expected_source,
            identity,
        )?;
        Ok(())
    }

    /// Data-only list of exact capabilities currently callable under the host policy.
    /// It is NOT a grant: the owning parent Envelope must independently
    /// approve each exact source/effect before child binding, and ToolPolicy
    /// must revalidate at each actual effect dispatch.
    pub fn requested_tool_envelope_grants(
        &self,
    ) -> Result<Vec<aw_agent_kernel::envelope::ExactGrant>> {
        self.tools
            .visible(&self.default_actor, &self.tool_policy)
            .into_iter()
            .map(|spec| {
                let source = self
                    .tools
                    .source_of(&spec.name)
                    .ok_or(Error::Denied("visible child tool has no trusted source"))?;
                Ok(aw_agent_kernel::envelope::ExactGrant {
                    name: spec.name,
                    kind: source.kind,
                    source: source.id.clone(),
                    source_epoch: source.epoch,
                    effect: portable_effect(&spec.effect),
                })
            })
            .collect()
    }

    /// An Actor Envelope is a *ceiling* on the already explicit ToolPolicy,
    /// never a new tool grant. Check source kind/id/epoch, exact effect and
    /// execution site for every currently callable registered capability before a
    /// queued Turn can begin. Ordinary Agent calls retain their host policy.
    pub fn validate_runtime_envelope(
        &self,
        envelope: &aw_agent_kernel::envelope::Envelope,
    ) -> Result<()> {
        let budget = envelope.budget();
        if budget.max_model_rounds < self.tool_policy.max_model_rounds
            || budget.max_tool_calls < self.tool_policy.max_tool_calls
            || budget.max_output_bytes < self.options.max_output_bytes
            || envelope.actor() != self.default_actor.as_str()
            || envelope.site() != self.tool_policy.execution_site
        {
            return Err(Error::Denied(
                "Actor Envelope cannot cover Agent execution limits/identity",
            ));
        }
        for spec in self.tools.visible(&self.default_actor, &self.tool_policy) {
            let source = self
                .tools
                .source_of(&spec.name)
                .ok_or(Error::Denied("visible tool has no pinned source"))?;
            if !crate::tool::envelope_permits_tool(envelope, &spec.name, source, &spec.effect) {
                return Err(Error::Denied(
                    "Actor Envelope lacks exact visible tool grant",
                ));
            }
        }
        Ok(())
    }

    /// Trusted host supplies an already-authorized projection and journal. This
    /// never restores credentials, tool grants or provider instances from disk.
    pub fn load_history(
        &mut self,
        state: HistoryState,
        journal: Option<Arc<dyn TurnJournal>>,
    ) -> Result<()> {
        let needs_reconciliation = state.needs_reconciliation;
        let previous_scope = self.journal_scope()?;
        let next_scope = journal
            .as_ref()
            .map_or(Ok(None), |journal| journal.invocation_scope())?;
        if self.frozen_harness.is_some()
            && (journal.is_none()
                || previous_scope != next_scope
                || self.journal_owner_incarnation()
                    != journal.as_ref().and_then(|j| j.owner_incarnation()))
        {
            return Err(Error::Conflict(
                "history replacement cannot retarget a frozen harness",
            ));
        }
        if let Some(binding) = &self.execution_binding {
            if next_scope
                .as_ref()
                .is_none_or(|scope| !binding.matches_scope(scope))
            {
                return Err(Error::Conflict(
                    "history replacement cannot retarget a bound Agent identity",
                ));
            }
        }
        let mut restored = Conversation::restore(
            self.options.system_prompt.clone(),
            Cow::Owned(state),
            journal.as_deref(),
        )?;
        let replaced = previous_scope != next_scope
            || self.journal_owner_incarnation()
                != journal.as_ref().and_then(|j| j.owner_incarnation())
            || match (&self.journal, &journal) {
                // JSONL can return another handle to the same owner after a
                // checkpoint. A private window always pins the exact object.
                (Some(a), Some(b)) => {
                    !Arc::ptr_eq(a, b)
                        && (self.compaction.has_window()
                            || previous_scope.is_none()
                            || self.journal_owner_incarnation().is_none())
                }
                _ => true,
            };
        if replaced {
            self.compaction.can_clear()?;
        }
        if previous_scope != next_scope {
            for lifecycle in &self.scope_lifecycles {
                lifecycle.replace_scope(previous_scope.as_ref(), next_scope.as_ref())?;
            }
        }
        if replaced {
            self.compaction.clear()?;
        } else if !restored.inputs.journaled
            && !self.input_history().journaled
            && next_scope.is_some()
            && self.journal_owner_incarnation().is_some()
        {
            restored.inputs = self
                .input_history()
                .inherited(self.turns(), restored.turns());
        }
        if matches!(self.residence, resident::Slot::Ready(_))
            && (replaced || needs_reconciliation || !self.conversation.same_history(&restored))
        {
            self.residence.retire();
        }
        self.conversation = Arc::new(restored);
        self.last_portable_trace.clear();
        self.needs_reconciliation = needs_reconciliation;
        self.journal = journal;
        self.persistence_fault = false;
        Ok(())
    }
    pub async fn acknowledge_reconciliation(&mut self, note: impl Into<String>) -> Result<()> {
        if self.persistence_fault {
            return Err(Error::Storage(
                "restart/reload the owner after a journal failure before acknowledgement",
            ));
        }
        let note = note.into();
        if note.trim().is_empty() || note.len() > 4096 {
            return Err(Error::Config(
                "inspection acknowledgement needs 1..4096 bytes".into(),
            ));
        }
        if let Some(j) = &self.journal {
            j.acknowledge(note).await?;
        }
        self.needs_reconciliation = false;
        Ok(())
    }
    pub fn needs_reconciliation(&self) -> bool {
        self.needs_reconciliation || self.persistence_fault
    }
    /// Trusted host must actually inspect the workspace/effects before this explicit acknowledgement.
    pub fn acknowledge_interrupted_tools(&mut self) -> Result<()> {
        if self.journal.is_some() {
            return Err(Error::Denied(
                "persistent acknowledgement must be journaled; use acknowledge_reconciliation",
            ));
        }
        self.needs_reconciliation = false;
        Ok(())
    }
    pub fn retryable_prompt(&self) -> Option<&str> {
        if self.needs_reconciliation() || self.residence_lost() {
            None
        } else {
            self.conversation.retryable_prompt()
        }
    }
    /// A local host may replace a runtime profile only at a settled boundary.
    /// This is not authority to edit accounts or move a frozen harness.
    pub fn check_profile_change(&self) -> Result<()> {
        self.require_unfrozen_harness()?;
        if self.needs_reconciliation() {
            return Err(Error::Denied(
                "resolve outstanding effects before changing profiles",
            ));
        }
        self.compaction.can_clear()
    }

    pub fn set_model(&mut self, model: impl Into<String>) -> Result<()> {
        self.require_unfrozen_harness()?;
        self.compaction.can_clear()?;
        let mut options = self.options.clone();
        options.model = model.into();
        options.validate()?;
        // Only for this configured single-user default. Explicit per-user leases
        // cannot alter each other's allowed-model set or retained preferences.
        let account = self
            .default_account
            .as_mut()
            .ok_or(Error::Denied("Agent has no default account to reconfigure"))?;
        match account {
            DefaultAccount::Selected(original) => {
                *original = original.select_model(&options.model)?
            }
            DefaultAccount::Configured {
                account,
                extend_revision,
            } => {
                let current = self.default_pool.select(
                    &self.default_actor,
                    &account.id,
                    &self.options.model,
                )?;
                let revision = current.identity().grant_revision;
                if *extend_revision == Some(revision)
                    && !account.allowed_models.contains(&options.model)
                {
                    *extend_revision = Some(self.default_pool.extend_local_model(
                        account,
                        revision,
                        self.provider.clone(),
                        options.model.clone(),
                    )?);
                } else {
                    // A replacement may grant the model, but it is not ours to rewrite.
                    current.select_model(&options.model)?;
                }
            }
        }
        self.options = options;
        Ok(())
    }
    pub fn subscribe(&mut self) -> broadcast::Receiver<AgentEvent> {
        self.events
            .get_or_insert_with(|| broadcast::channel(128).0)
            .subscribe()
    }
    pub async fn prompt<C, F>(
        &mut self,
        prompt: impl Into<String>,
        cancel: C,
        on_event: F,
    ) -> Result<Turn>
    where
        C: Future<Output = ()> + Send,
        F: FnMut(&AgentEvent) -> Result<()> + Send,
    {
        let selected = self.default_selection()?;
        Box::pin(self.generate_inner(
            &selected,
            (prompt.into(), Default::default()),
            cancel,
            (on_event, true),
            None,
            &TurnOptions::default(),
        ))
        .await
        .map(Generation::into_turn)
    }

    /// Submit ordered content. The observer receives lifecycle events, not previews.
    /// Check `Generation::answer` for an accepted final round.
    pub async fn generate<C, F>(
        &mut self,
        request: Generate<'_>,
        cancel: C,
        observe: F,
    ) -> Result<Generation>
    where
        C: Future<Output = ()> + Send,
        F: FnMut(&AgentEvent) + Send,
    {
        self.submit(None, request, cancel, observe).await
    }

    /// Trusted submission path. The host establishes the authenticated user's ACL
    /// and explicitly selects that user's lease. Source labels stay out of settings.
    pub async fn generate_from<C, F>(
        &mut self,
        source: crate::input_history::Source,
        request: Generate<'_>,
        cancel: C,
        observe: F,
    ) -> Result<Generation>
    where
        C: Future<Output = ()> + Send,
        F: FnMut(&AgentEvent) + Send,
    {
        self.submit(Some(source), request, cancel, observe).await
    }

    async fn submit<C, F>(
        &mut self,
        source: Option<crate::input_history::Source>,
        mut request: Generate<'_>,
        cancel: C,
        mut observe: F,
    ) -> Result<Generation>
    where
        C: Future<Output = ()> + Send,
        F: FnMut(&AgentEvent) + Send,
    {
        let default;
        let selected = match request.selected {
            Some(selected) => selected,
            None if source.is_some() => {
                return Err(Error::Denied(
                    "trusted submission requires an explicit provider selection",
                ));
            }
            None => {
                default = self.default_selection()?;
                &default
            }
        };
        let mut delivery = request.delivery.take();
        let (prompt, options) = request.prepare()?;
        let deliver = delivery.is_some();
        let callback = |event: &AgentEvent| {
            if !matches!(event, AgentEvent::Delta { .. }) {
                observe(event);
            }
            match delivery.as_mut() {
                Some(send) => send(event),
                None => Ok(()),
            }
        };
        // Pin the large Turn future once at the host boundary.
        Box::pin(self.generate_inner(
            selected,
            (prompt, source.unwrap_or_default()),
            cancel,
            (callback, deliver),
            None,
            &options,
        ))
        .await
    }

    /// One Actor admission adapter over the SAME Agent turn loop. The optional
    /// trusted host step gate only interrupts or parks at existing safe phases;
    /// it cannot change tool grants, inject unjournaled context or run models.
    pub(crate) async fn prompt_with_step_gate<C, F>(
        &mut self,
        selected: Option<&ProviderSelection>,
        input: (impl Into<String>, crate::input_history::Source),
        cancel: C,
        on_event: F,
        gate: &dyn crate::control::AgentStepGate,
    ) -> Result<Turn>
    where
        C: Future<Output = ()> + Send,
        F: FnMut(&AgentEvent) -> Result<()> + Send,
    {
        let default;
        let selected = match selected {
            Some(selected) => {
                selected.revalidate()?;
                selected
            }
            None => {
                default = self.default_selection()?;
                &default
            }
        };
        Box::pin(self.generate_inner(
            selected,
            (input.0.into(), input.1),
            cancel,
            (on_event, true),
            Some(gate),
            &TurnOptions::default(),
        ))
        .await
        .map(Generation::into_turn)
    }

    fn declaration_evidence(
        selected: &ProviderSelection,
        tool_checks: accounts::TurnToolChecks,
        specs: &[ToolSpec],
    ) -> Result<ToolDeclarationEvidence> {
        let tool_declarations = ToolDeclarationEvidence::from_specs(specs)?;
        if !specs.is_empty() && !selected.supports_turn_tools(tool_checks.model_allows)? {
            return Err(Error::Protocol(
                "selected provider does not support configured tool protocol",
            ));
        }
        Ok(tool_declarations)
    }

    async fn prepare_provider_projection(
        &self,
        selected: &ProviderSelection,
        tool_checks: accounts::TurnToolChecks,
        input: &str,
        current_turn: Option<(&[Message], &[ContextBlock])>,
        machine: &TurnMachine,
        step_gate: Option<&dyn crate::control::AgentStepGate>,
    ) -> Result<ProviderProjection> {
        let turn_id = machine.turn_id();
        if self.persistence_fault {
            return Err(Error::Storage(
                "journal failed; reload/recover the session before continuing",
            ));
        }
        if self.needs_reconciliation {
            return Err(Error::Denied(
                "interrupted tool effects require explicit host inspection/acknowledgement",
            ));
        }
        let identity = selected.identity();
        let authority_segment = match step_gate {
            Some(gate) => gate.authority_segment(turn_id)?,
            None => None,
        };
        let mut reader = selected.reader()?;
        let mut access = TurnAccess {
            agent: self,
            identity,
            input,
            turn_id,
            admitted: current_turn.is_some(),
            gate: step_gate,
            segment: authority_segment.as_ref(),
            capture: None,
            round_tools: None,
        };
        access.check(&mut reader).await?;

        if let Some(toolset) = self.turn_toolset() {
            self.validate_toolset(toolset)?;
        }
        let mut prepared_context = match (&self.journal, current_turn) {
            (Some(journal), None) => {
                journal
                    .prepare_context(ContextRead::Segment(identity, authority_segment.as_ref()))
                    .await?
            }
            _ => PreparedContextBlocks::default(),
        };
        access.capture = prepared_context.capture;

        let (skip, outline) = self.project_compaction(selected)?;
        let mut messages = match current_turn {
            Some(_) => self.conversation.projected_messages(skip, outline)?,
            None => self.conversation.projected_prompt(input, skip, outline)?,
        };
        self.conversation
            .check_retained_budget(input, self.options.max_output_bytes)?;
        // Admission gates run once, not on later authority segments or retries.
        let mut prompt = input.to_owned();
        if current_turn.is_none() && !self.turn_hooks().is_empty() {
            access
                .dispatch(&mut reader, None, HookEvent::Turn, None)
                .await?;
            let HookEvent::Input { input: checked } = access
                .dispatch(&mut reader, None, HookEvent::Input { input: prompt }, None)
                .await?
            else {
                return Err(Error::Protocol("hook returned the wrong Input stage"));
            };
            prompt = checked;
        }
        // Select pending attachments only before original admission. Later segments
        // reuse that exact selection under current authority, without rerunning the program.
        let visibility = crate::tool::NativeToolVisibilityState::new(self.turn_tool_mask());
        let context_projection = if current_turn.is_none() {
            if let Some(program) = self.turn_context_program() {
                if prepared_context.capture.is_none() {
                    return Err(Error::Denied(
                        "context program requires captured owner context",
                    ));
                }
                if prepared_context.blocks.len() > 8 {
                    return Err(Error::Limit("at most eight pending context attachments"));
                }
                let mut bytes = 0usize;
                for block in &prepared_context.blocks {
                    block.validate(0)?;
                    bytes = bytes
                        .checked_add(block.text.len())
                        .ok_or(Error::Limit("pending context size overflow"))?;
                }
                if bytes > limits::MAX_CONTEXT_BYTES {
                    return Err(Error::Limit("pending context exceeds byte limit"));
                }
                access.check(&mut reader).await?;
                let projection = crate::context_program::project(
                    program.as_ref(),
                    ContextInput::new(input, identity, &prepared_context.blocks),
                    Some(crate::tool::NativeToolInspectionHost {
                        registry: &self.tools,
                        authority: &self.binding_authority,
                        actor: &identity.actor,
                        policy: &self.tool_policy,
                        declarations: crate::tool::NativeToolDeclarations::Prompt {
                            selected: self.turn_toolset(),
                            visibility: Some(&visibility),
                        },
                        gate: step_gate,
                    }),
                )
                .await?;
                // Original admission owns discard effects; this only projects input.
                let _ = projection.apply(&mut prepared_context.blocks)?;
                Some(projection)
            } else {
                None
            }
        } else {
            None
        };
        if let Some((current_turn, admitted_context)) = current_turn {
            for block in admitted_context {
                block.validate(0)?;
                messages.push(block.message(2 + messages.len() as u64));
            }
            messages.extend(current_turn.iter().cloned());
            Conversation::check_message_budget(&messages)?;
        } else if !prepared_context.blocks.is_empty() {
            let current = messages
                .pop()
                .ok_or(Error::Protocol("missing user prompt"))?;
            for block in &prepared_context.blocks {
                block.validate(0)?;
                messages.push(block.message(2 + messages.len() as u64));
            }
            messages.push(current);
            Conversation::check_message_budget(&messages)?;
        }

        for message in &mut messages {
            message.provider_context = None;
        }
        messages = access
            .dispatch(
                &mut reader,
                Some(crate::tool::NativeToolDeclarations::Prompt {
                    selected: self.turn_toolset(),
                    visibility: Some(&visibility),
                }),
                HookEvent::Prompt {
                    input: prompt,
                    messages,
                },
                None,
            )
            .await?
            .prompt()?;
        validate_messages(&messages)?;

        if let Some(toolset) = self.turn_toolset() {
            self.validate_toolset(toolset)?;
        }
        let mut specs = self
            .tools
            .visible_selected(
                &identity.actor,
                &self.tool_policy,
                self.turn_toolset(),
                visibility.mask(),
            )
            .into_iter()
            .filter(|spec| {
                self.tools
                    .allows_bound(&identity.actor, &self.tool_policy, &spec.name, step_gate)
            })
            .collect::<Vec<_>>();
        let round_tools = if let Some(policy) = self.round_policy.as_deref() {
            let mut tools = round::RoundTools::new(self, &identity.actor, &specs)?;
            tools.narrow(self, policy, machine, identity, &mut specs, step_gate)?;
            Some(tools)
        } else {
            None
        };
        let tool_declarations = Self::declaration_evidence(selected, tool_checks, &specs)?;
        tool_checks.check_input(&messages, &specs)?;
        reader.revalidate()?;
        if let Some(journal) = &self.journal {
            journal.validate_context(access.context_check()).await?;
        }
        Ok(ProviderProjection {
            messages,
            specs,
            round_tools,
            tool_declarations,
            initial_context: prepared_context.blocks,
            context_capture: prepared_context.capture,
            context_projection,
        })
    }

    fn capture_tool_grants(
        &self,
        actor: &PrincipalId,
        specs: &[ToolSpec],
    ) -> Result<Vec<tool::CapturedToolGrant>> {
        specs
            .iter()
            .map(|spec| {
                let grant =
                    tool::CapturedToolGrant::capture(&self.binding_authority, actor, &spec.name)?;
                grant.require_registration(&self.tools)?;
                Ok(grant)
            })
            .collect()
    }

    // Registration pins the schema. Rebuilt offers must still declare the
    // same registrations in order, under their original authority generation.
    fn check_tool_grants(
        &self,
        actor: &PrincipalId,
        specs: &[ToolSpec],
        grants: &[tool::CapturedToolGrant],
    ) -> Result<()> {
        if specs.len() != grants.len() {
            return Err(Error::Denied("captured Tool declarations changed"));
        }
        for (spec, grant) in specs.iter().zip(grants) {
            if spec.name != grant.binding().name || spec.effect != grant.binding().effect {
                return Err(Error::Denied("captured Tool declarations changed"));
            }
            grant.require_registration(&self.tools)?;
            grant.with_revalidated_binding(&self.binding_authority, actor, || Ok(()))?;
        }
        Ok(())
    }

    async fn generate_inner<C, F>(
        &mut self,
        selected: &ProviderSelection,
        (prompt, source): (String, crate::input_history::Source),
        cancel: C,
        (mut on_event, deliver): (F, bool),
        step_gate: Option<&dyn crate::control::AgentStepGate>,
        options: &crate::TurnOptions,
    ) -> Result<Generation>
    where
        C: Future<Output = ()> + Send,
        F: FnMut(&AgentEvent) -> Result<()> + Send,
    {
        self.validate_frozen_execution(selected, step_gate)?;
        // Frozen execution uses the original registry reader, even if a caller
        // supplies matching metadata from a different ProviderAccounts instance.
        let mut active_selection = self
            .frozen_harness
            .as_ref()
            .map_or_else(|| selected.clone(), |harness| harness.selection.clone());
        if self.journal.is_some() && !options.is_empty() {
            return Err(Error::Unavailable(
                "journaled Turns require original durable options",
            ));
        }
        let id = self.conversation.next_turn_id();
        #[cfg(any(feature = "prompt-image", feature = "structured-output"))]
        let original = match self.journal.as_ref().and_then(|journal| {
            journal.original_turn_options(id, active_selection.identity(), &prompt)
        }) {
            Some(load) => {
                active_selection.revalidate()?;
                Some(load.await?)
            }
            None => None,
        };
        #[cfg(any(feature = "prompt-image", feature = "structured-output"))]
        let options = original.as_ref().unwrap_or(options);
        // Also check journal-supplied options. No existing text host, Actor,
        // private replay window or delegated executor can retain mixed output.
        if !options.output.is_text()
            && (deliver
                || step_gate.is_some()
                || self.journal.is_some()
                || self.execution_binding.is_some()
                || self.execution_scope.is_some()
                || self.frozen_harness.is_some()
                || !self.compaction.empty()
                || active_selection.provider().delegated_binding().is_some())
        {
            return Err(Error::Unavailable(
                "media output requires an in-memory destination",
            ));
        }
        if options.generation.is_some() && (self.journal.is_some() || self.frozen_harness.is_some())
        {
            return Err(Error::Unavailable(
                "generation overrides require a live, unfrozen Turn",
            ));
        }
        #[cfg(feature = "prompt-image")]
        let (prompt, normalized) = if original.is_some() {
            if options.image.is_some()
                || (!options.parts.is_empty() && !options.matches_prompt_text(&prompt))
            {
                return Err(Error::Conflict(
                    "media differ from the admitted Actor Input",
                ));
            }
            (prompt, Cow::Borrowed(options))
        } else {
            options.prepare_input(prompt)?
        };
        #[cfg(feature = "prompt-image")]
        let options = normalized.as_ref();
        // Reject unsupported contracts before projection can run a host hook.
        if let Some(executor) = &self.executor {
            executor.check_binding(self.execution_binding())?;
            self.residence.check()?;
            if !options.is_empty()
                || self.round_policy.is_some()
                || self.revision_policy.is_some()
                || !self.turn_hooks().is_empty()
                || self.turn_context_program().is_some()
                || self
                    .journal
                    .as_ref()
                    .is_some_and(|j| j.retry_tool_turn().is_some())
            {
                return Err(Error::Unavailable(
                    "Session worker does not support this Turn contract",
                ));
            }
        }
        let mut tool_checks = active_selection.preflight_turn_options(options)?;
        let mut identity = active_selection.identity().clone();
        let mut selection_reader = active_selection.reader()?;
        let mut sink_reader = active_selection.reader()?;
        let deadline = Instant::now() + self.options.request_timeout;
        // The original causal owner also controls native/embedded execution.
        // Keep the caller's cancellation and the bound owner independent.
        let causal = self
            .execution_scope
            .as_ref()
            .map(crate::ExecutionOwnershipScope::cancellation);
        let owner_cancel = causal.as_ref().map(CancellationToken::cancelled);
        tokio::pin!(cancel, owner_cancel);
        let cancel = crate::cancellation::cancelled_with(
            cancel.as_mut(),
            owner_cancel.as_mut().as_pin_mut(),
        );
        tokio::pin!(cancel);
        // The same turn machine is driven by std Agent and no_std+alloc
        // embedding hosts. Native async transport/journals are only host ports.
        let mut machine = portable_step(TurnMachine::new(
            id,
            portable_step(PortableLimits::new(
                self.tool_policy.max_model_rounds,
                self.tool_policy.max_tool_calls,
            ))?,
        ))?;
        // Pin once in the Turn future; deadline wrappers move only a reference.
        let prepare = self.prepare_provider_projection(
            &active_selection,
            tool_checks,
            &prompt,
            None,
            &machine,
            step_gate,
        );
        let ProviderProjection {
            mut messages,
            mut specs,
            mut round_tools,
            mut tool_declarations,
            initial_context,
            context_capture,
            context_projection,
        } = match controlled(std::pin::pin!(prepare), cancel.as_mut(), deadline).await {
            Ok(v) => v,
            Err(e) => {
                let _ = notify(
                    &self.events,
                    &mut on_event,
                    AgentEvent::Rejected {
                        message: e.to_string(),
                    },
                );
                return Err(e);
            }
        };
        let guarded = match &self.journal {
            Some(j) => j.requires_output_gate().await?,
            None => false,
        };
        // Bind the exact offer before journal admission or a paid request.
        // Move the lease into this future: dropping an unfinished Turn cannot
        // leave a live capability channel available to a later invocation.
        let mut residence = if let Some(executor) = &self.executor {
            let retained = self.residence.take()?;
            let fresh = retained.is_none();
            let mut worker = if let Some(worker) = retained {
                self.check_tool_grants(&identity.actor, &specs, worker.grants())?;
                worker
            } else {
                let grants = self.capture_tool_grants(&identity.actor, &specs)?;
                resident::Residence::new(executor.as_ref(), grants)
            };
            let prepared = controlled(
                worker.prepare(self, &prompt, &specs, fresh, &self.tool_policy),
                cancel.as_mut(),
                deadline,
            )
            .await;
            if let Err(error) = prepared {
                if !fresh {
                    self.residence.settle(worker, false);
                }
                return Err(error);
            }
            Some(worker)
        } else {
            None
        };
        let stopped = residence.as_deref().map(resident::Residence::stopped);
        let worker_cancel = stopped.as_ref().map(CancellationToken::cancelled);
        tokio::pin!(worker_cancel);
        let cancel = crate::cancellation::cancelled_with(
            cancel.as_mut(),
            worker_cancel.as_mut().as_pin_mut(),
        );
        tokio::pin!(cancel);
        let capture = self
            .journal
            .as_ref()
            .is_some_and(|j| j.wants_retry_projection())
            && options.is_empty()
            && !guarded
            && initial_context.is_empty()
            && context_projection.is_none();
        let project_tools = capture && Self::checkpoint_tools(&specs);
        // Missing retry evidence only disables post-Tool redispatch.
        let retry_grants = if residence.is_none()
            && !specs.is_empty()
            && (project_tools || self.options.retry.pre_dispatch_retries != 0)
        {
            self.capture_tool_grants(&identity.actor, &specs).ok()
        } else {
            None
        };
        // Keep the Agent fenced if admission, paid work or settlement is
        // abandoned. Only a rejected admission or a settled Turn clears it.
        if residence.is_some() {
            self.residence = resident::Slot::Fenced;
        }
        let prior = self
            .journal
            .as_ref()
            .and_then(|j| j.retry_tool_turn())
            .map(|id| self.failed_tool_turn(id))
            .transpose()?;
        if let Some(prior) = prior {
            if !project_tools || retry_grants.is_none() || prior.prompt != prompt {
                return Err(Error::Denied("Tool retry lacks live disclosure authority"));
            }
            Self::append_tool_results(&mut messages, prior)?;
            tool_checks.check_input(&messages, &specs)?;
        }
        // Progress already disclosed by the original attempt counts against
        // the same output limit, even though it is not emitted a second time.
        let answer_limit = self
            .options
            .max_output_bytes
            .saturating_sub(prior.map_or(0, |t| t.answer.len()));
        let emit_deltas = deliver || self.events.is_some();
        let mut original_callback = on_event;
        let mut held = Vec::<AgentEvent>::new();
        let sender = if guarded { None } else { self.events.clone() };
        let mut on_event = |event: &AgentEvent| -> Result<()> {
            if !guarded || matches!(event, AgentEvent::Started { .. }) {
                return original_callback(event);
            }
            if let AgentEvent::Delta { turn_id, text } = event {
                if let Some(AgentEvent::Delta {
                    turn_id: last,
                    text: previous,
                }) = held.last_mut()
                {
                    if last == turn_id {
                        previous.push_str(text);
                        return Ok(());
                    }
                }
            }
            if held.len() >= 1024 {
                return Err(Error::Limit("protected output event buffer exceeded"));
            }
            held.push(event.clone());
            Ok(())
        };
        let (source, project_retry) = if let Some(journal) = &self.journal {
            // An empty pending set can still have an admission capture.
            let project_retry = capture && specs.is_empty();
            let retry_projection = if let Some(prior) = prior {
                Some(self.tool_projection(&active_selection, &messages, &specs, prior)?)
            } else if project_retry {
                self.retry_projection_for_messages(&active_selection, &messages)
                    .ok()
            } else {
                None
            };
            let start = TurnStart {
                turn_id: id,
                prompt: prompt.clone(),
                identity: identity.clone(),
            };
            let admission = TurnAdmission::from(start)
                .with_source(source)
                .with_harness(self.harness_execution_pin().cloned())
                .with_retry_projection(retry_projection)
                .with_context(context_capture, context_projection)?;
            match journal.begin(admission).await {
                Ok(admitted) => (admitted.0, project_retry),
                Err(e) => {
                    if !stopped
                        .as_ref()
                        .is_some_and(CancellationToken::is_cancelled)
                    {
                        self.residence = resident::Slot::Idle;
                    }
                    self.persistence_fault = matches!(e, Error::Storage(_));
                    return Err(e);
                }
            }
        } else {
            (source, false)
        };
        let mut turn = Turn {
            id,
            prompt: prompt.clone(),
            answer: String::new(),
            model: identity.model.clone(),
            profile: identity.account_id.clone(),
            outcome: Outcome::Failed,
            meta: None,
            error: None,
            actor: Some(identity.actor.clone()),
            tool_records: Vec::new(),
            invocations: Vec::new(),
            context_messages: vec![Message::text(id * 1024, Role::User, &prompt)],
            needs_reconciliation: false,
        };
        let mut final_content = generation::Content::default();
        let mut portable_trace = Vec::<PortableEvent>::new();
        let mut provider_attempt_ordinal = 0u32;
        let mut journaled_authority_segment: Option<crate::AuthoritySegment> = None;
        let mut sources = Vec::new();
        let mut note_input =
            |index, gate: &dyn crate::control::AgentStepGate, segment: &crate::AuthoritySegment| {
                let source = gate.input_source(id, segment).for_update(segment);
                let actor = segment.evidence.as_ref().map(|e| e.actor.clone());
                sources.push((index, source, actor));
            };
        let execution = async {
            notify(
                &self.events,
                &mut on_event,
                AgentEvent::Started {
                    turn_id: id,
                    profile: identity.account_id.clone(),
                    model: identity.model.clone(),
                },
            )?;
            'model_rounds: for round in 0..self.tool_policy.max_model_rounds {
                if let Some(worker) = &mut residence {
                    controlled(worker.model(), cancel.as_mut(), deadline).await?;
                }
                let mut refresh_offer = round > 0;
                if let Some(gate) = step_gate {
                    // Prior effects have already been factually receipted.
                    // Cancelled here means a settled interrupted Turn, never
                    // replay or a fabricated tool result.
                    controlled(
                        gate.checkpoint(id, round + 1, crate::control::AgentGatePoint::BeforeModel),
                        cancel.as_mut(),
                        deadline,
                    )
                    .await?;
                    if let Some(update) = gate.take_authority_update(
                        id,
                        round + 1,
                        crate::control::AgentGatePoint::BeforeModel,
                    )? {
                        if prior.is_some() {
                            return Err(Error::Denied("cannot steer a saved Tool projection"));
                        }
                        update.segment.validate()?;
                        if update.input.is_empty()
                            || update.input.len() > crate::limits::MAX_PROMPT_BYTES
                        {
                            return Err(Error::Denied(
                                "same-Turn authority-update input is invalid",
                            ));
                        }
                        refresh_offer |= self.round_policy.is_some();
                        note_input(turn.context_messages.len(), gate, &update.segment);
                        let message = Message::text(
                            id * 1024 + turn.context_messages.len() as u64,
                            Role::User,
                            update.input,
                        );
                        turn.context_messages.push(message.clone());
                        messages.push(message);
                    }
                    if let Some(segment) = gate.authority_segment(id)? {
                        segment.validate()?;
                        if let Some(evidence) = segment.evidence.as_ref() {
                            evidence.validate()?;
                            match evidence.identity.as_ref() {
                                Some(expected) if expected != &identity => {
                                    if !options.is_empty() {
                                        return Err(Error::Denied(
                                            "Turn options require the admitted provider identity",
                                        ));
                                    }
                                    self.require_unfrozen_harness()?;
                                    let next = self.default_pool.select(
                                        &expected.actor,
                                        &expected.account_id,
                                        &expected.model,
                                    )?;
                                    next.revalidate()?;
                                    if next.identity() != expected {
                                        return Err(Error::Denied(
                                            "AuthoritySegment provider identity is no longer current",
                                        ));
                                    }
                                    evidence.validate_identity(next.identity())?;
                                    active_selection = next;
                                    identity = expected.clone();
                                    selection_reader = active_selection.reader()?;
                                    sink_reader = active_selection.reader()?;

                                    let projection_input = turn
                                        .context_messages
                                        .iter()
                                        .rev()
                                        .find(|message| message.role == Role::User)
                                        .map(|message| message.content.clone())
                                        .unwrap_or_else(|| prompt.clone());
                                    tool_checks = active_selection.preflight_turn_options(options)?;
                                    let rebuilt = self
                                        .prepare_provider_projection(
                                            &active_selection,
                                            tool_checks,
                                            &projection_input,
                                            Some((&turn.context_messages, &initial_context)),
                                            &machine,
                                            step_gate,
                                        )
                                        .await?;
                                    messages = rebuilt.messages;
                                    specs = rebuilt.specs;
                                    round_tools = rebuilt.round_tools;
                                    tool_declarations = rebuilt.tool_declarations;
                                    refresh_offer = false;
                                }
                                Some(_) => evidence.validate_identity(&identity)?,
                                None if evidence.actor != identity.actor => {
                                    return Err(Error::Denied(
                                        "cross-participant AuthoritySegment lacks exact provider identity",
                                    ));
                                }
                                None => evidence.validate_identity(&identity)?,
                            }
                        }
                        if journaled_authority_segment.as_ref() != Some(&segment) {
                            if let Some(journal) = &self.journal {
                                journal
                                    .append(
                                        id,
                                        JournalEntry::AuthoritySegmentStarted {
                                            segment: segment.clone(),
                                        },
                                    )
                                    .await?;
                            }
                            journaled_authority_segment = Some(segment);
                        }
                    }
                }
                if let (Some(tools), Some(policy)) = (&mut round_tools, self.round_policy.as_deref()) {
                    // Admission prepared round one. Steering or a revoked grant can
                    // invalidate that offer before the first model checkpoint.
                    refresh_offer = refresh_offer || specs.iter().any(|spec| {
                        !self.tools.allows_bound(
                            &identity.actor, &self.tool_policy, &spec.name, step_gate,
                        )
                    });
                    if refresh_offer
                        && tools.narrow(self, policy, &machine, &identity, &mut specs, step_gate)?
                    {
                        tool_declarations =
                            Self::declaration_evidence(&active_selection, tool_checks, &specs)?;
                    }
                }
                if refresh_offer {
                    // Even a denied proposal adds a call and result to history.
                    tool_checks.check_input(&messages, &specs)?;
                }
                let current_round = self.round_policy.as_deref().map(|policy| {
                    (policy, self.next_round(&machine, &identity, &specs))
                });
                portable_trace.push(portable_step(machine.begin_model())?);
                debug_assert_eq!(machine.rounds(), round + 1);
                selection_reader.revalidate()?;
                validate_messages(&messages)?;
                #[cfg(feature = "prompt-image")]
                if options.has_input_parts() {
                    options.projected_user_message(id, &messages)?;
                }
                // A model ROUND has one context, but can have more than one
                // distinct journaled PROVIDER attempt only when an adapter
                // positively attests no request was ever dispatched. Generic
                // Transport/HTTP/Timeout/stream errors are never replayed.
                let mut invocation_context = crate::InvocationContext {
                    purpose: Default::default(),
                    scope: match &self.journal {
                        Some(j) => j.invocation_scope()?,
                        None => None,
                    },
                    turn_id: id,
                    ordinal: 0,
                    identity: identity.clone(),
                };
                let access = TurnAccess {
                    agent: self,
                    identity: &identity,
                    input: &prompt,
                    turn_id: id,
                    admitted: true,
                    gate: step_gate,
                    segment: journaled_authority_segment.as_ref(),
                    capture: None,
                    round_tools: round_tools.as_ref(),
                };
                let round_start = turn.answer.len();
                let mut extra_used = 0u8;
                let mut opening_refusal = None;
                let (mut reply, content) = loop {
                    if provider_attempt_ordinal >= crate::MAX_PROVIDER_ATTEMPTS_PER_TURN {
                        return Err(Error::Limit(
                            "bounded provider-attempt limit reached; no hidden retry",
                        ));
                    }
                    provider_attempt_ordinal += 1;
                    invocation_context.ordinal = provider_attempt_ordinal;
                    let resident_grants = residence.as_deref().map(resident::Residence::grants);
                    let grants = resident_grants.or(retry_grants.as_deref());
                    let tool_disclosure = if let Some(prior) = prior {
                        Some(access.retry_disclosure(
                            invocation_context.scope.as_ref(), grants, &specs, &prior.tool_records,
                        )?)
                    } else if extra_used != 0 && !turn.tool_records.is_empty() {
                        Some(access.retry_disclosure(
                            invocation_context.scope.as_ref(),
                            grants,
                            &specs,
                            &turn.tool_records,
                        )?)
                    } else if resident_grants.is_some() || (round_tools.is_some() && !specs.is_empty()) {
                        Some(ToolDisclosure {
                            access: &access,
                            scope: invocation_context.scope.as_ref(),
                            specs: &specs,
                            grants: resident_grants,
                        })
                    } else {
                        None
                    };
                    selection_reader.revalidate()?;
                    if let Some(j) = &self.journal {
                        if let Some(segment) = journaled_authority_segment.as_ref() {
                            let identity_bytes = serde_json::to_vec(&identity).map_err(|_| {
                                Error::Protocol("cannot encode provider admission identity")
                            })?;
                            let mut hash = Sha256::new();
                            hash.update(b"aw-model-invocation-admission-v2\0");
                            hash.update(id.to_be_bytes());
                            hash.update(invocation_context.ordinal.to_be_bytes());
                            hash.update(segment.ordinal.to_be_bytes());
                            hash.update(segment.fingerprint);
                            hash.update((identity_bytes.len() as u64).to_be_bytes());
                            hash.update(identity_bytes);
                            hash.update(tool_declarations.version.to_be_bytes());
                            hash.update(tool_declarations.count.to_be_bytes());
                            hash.update(tool_declarations.sha256);
                            let admission = crate::ModelInvocationAdmission {
                                ordinal: invocation_context.ordinal,
                                invocation_id: format!("mi_{:x}", hash.finalize()),
                                authority_segment: segment.ordinal,
                                authority_fingerprint: segment.fingerprint,
                                identity: identity.clone(),
                                tool_declarations: Some(tool_declarations),
                            };
                            admission.validate()?;
                            j.append(
                                id,
                                JournalEntry::ModelInvocationAdmitted { admission },
                            )
                            .await?;
                        }
                        // Recompute after the checkpoint and for every pre-dispatch
                        // attempt. Never carry an opening proof across a steer.
                        let projection = if let Some(prior) = prior {
                            Some(self.tool_projection(&active_selection, &messages, &specs, prior)?)
                        } else if project_tools && round != 0
                            && access.retry_disclosure(invocation_context.scope.as_ref(),
                                grants, &specs, &turn.tool_records).is_ok() {
                            self.tool_projection(&active_selection, &messages, &specs, &turn).ok()
                        } else if project_retry && turn.context_messages.len() == 1 {
                            self.retry_projection_for_messages(&active_selection, &messages)
                                .ok()
                        } else {
                            None
                        };
                        let mut start = InvocationStart::new(
                            invocation_context.ordinal,
                            identity.clone(),
                            Some(tool_declarations),
                        )?.with_retry_projection(projection);
                        let refusal = opening_refusal.take();
                        if refusal.is_some() {
                            let prior = turn.invocations.last().ok_or(Error::Protocol(
                                "opening retry lacks its settled refusal",
                            ))?;
                            start = start.after_opening_refusal(prior)?;
                        }
                        if let JournalAppend::DeferredByBudget(block) = j.start_invocation(id, start).await? {
                            let Some(refusal) = refusal else {
                                return Err(block);
                            };
                            // Settle the actual refusal; show both reasons.
                            turn.error = Some(format!("{refusal}; {block}"));
                            return Err(refusal);
                        }
                    }
                    let remaining = answer_limit.saturating_sub(turn.answer.len());
                    let mut sink = |text: &str| -> Result<()> {
                        sink_reader.revalidate()?;
                        turn.answer.push_str(text);
                        if emit_deltas {
                            notify(
                                &sender,
                                &mut on_event,
                                AgentEvent::Delta { turn_id: id, text: text.into() },
                            )?;
                        }
                        Ok(())
                    };
                    let mut output = ModelOutput::for_agent(&mut sink, options.output, remaining);
                    let generated = controlled(
                        async {
                            access.check(&mut selection_reader).await?;
                            let window = self.compaction_window(&active_selection)?;
                            if let Some(disclosure) = &tool_disclosure {
                                disclosure.revalidate()?;
                            }
                            let call = crate::ModelCall::admitted(
                                crate::provider::AdmittedInvocation {
                                    context: &invocation_context,
                                    selected: &active_selection,
                                    agent: self,
                                    window,
                                    tool_disclosure: tool_disclosure.as_ref(),
                                },
                                &messages,
                                &specs,
                                options,
                            );
                            active_selection.provider().invoke(call, &mut output).await
                        },
                        cancel.as_mut(),
                        deadline,
                    )
                    .await;
                    let (content, sink_fault) = output.finish();
                    let undisbursed = matches!(generated, Err(Error::BeforeDispatch(_)))
                        && content.is_empty()
                        && sink_fault.is_none();
                    let record = InvocationRecord {
                        ordinal: invocation_context.ordinal,
                        identity: identity.clone(),
                        tool_declarations: Some(tool_declarations),
                        meta: generated.as_ref().ok().map(crate::ModelReply::meta),
                        outcome: if sink_fault.is_some() {
                            "stream_rejected"
                        } else if undisbursed {
                            "not_dispatched"
                        } else if generated.is_ok() {
                            "response_received"
                        } else {
                            "failed_or_cancelled"
                        }
                        .into(),
                        usage_verified: false,
                    };
                    turn.invocations.push(record.clone());
                    if let Some(j) = &self.journal {
                        j.append(
                            id,
                            JournalEntry::InvocationFinished {
                                record: record.clone(),
                            },
                        )
                        .await?;
                    }
                    let _ = notify(
                        &sender,
                        &mut on_event,
                        AgentEvent::InvocationFinished {
                            turn_id: id,
                            record,
                        },
                    );
                    if let Some(error) = sink_fault {
                        return Err(error);
                    }
                    selection_reader.revalidate()?;
                    if let Err(ref error) = generated {
                        if prior.is_none() && self.options.retry.allow(
                            error,
                            !content.is_empty(),
                            extra_used,
                            provider_attempt_ordinal,
                        ) {
                            // The previous durable attempt has been fully
                            // settled above; a fresh unique ordinal makes any
                            // opted-in safe retry auditable, with no tool
                            // replay, different account/model or silent cost.
                            extra_used += 1;
                            let ms = crate::retry::backoff_ms(
                                self.options.retry.initial_delay_ms.into(), 60_000, extra_used.into(),
                            );
                            if ms != 0 {
                                controlled(async {
                                    tokio::time::sleep(Duration::from_millis(ms)).await;
                                    Ok(())
                                }, cancel.as_mut(), deadline).await?;
                            }
                            if Instant::now() >= deadline {
                                return Err(Error::Timeout);
                            }
                            if undisbursed
                                && round == 0
                                && turn.context_messages.len() == 1
                                && options.is_empty()
                            {
                                opening_refusal = generated.err();
                            }
                            continue;
                        }
                    }
                    break (generated?, content);
                };
                turn.meta = Some(reply.meta());
                let mut assistant = Message::text(
                    id * 1024 + turn.context_messages.len() as u64,
                    Role::Assistant,
                    &turn.answer[round_start..],
                );
                assistant.tool_calls = reply.tool_calls().to_vec();
                assistant.provider_context = reply.provider_context.take();
                if let Some(j) = &self.journal {
                    let mut recorded = assistant.clone();
                    recorded.provider_context = None;
                    j.append(id, JournalEntry::Assistant { message: recorded })
                        .await?;
                }
                if let Some(worker) = &mut residence {
                    controlled(worker.reply(&assistant, reply.meta()), cancel.as_mut(), deadline).await?;
                }
                if !matches!(reply.finish(), crate::Finish::Calls(_)) {
                    let complete = matches!(reply.finish(), crate::Finish::Answer);
                    #[cfg(feature = "structured-output")]
                    if let Some(schema) = &options.output_schema {
                        // Tool-round progress is outside the final JSON value.
                        turn.answer.clone_from(&assistant.content);
                        if complete {
                            if let Err(error) = schema.parse_answer(&turn.answer) {
                                turn.context_messages.push(assistant);
                                return Err(error);
                            }
                        }
                    }
                    turn.context_messages.push(assistant);
                    let accepted = complete && content.satisfies(options.output);
                    if accepted {
                        if let Some((policy, entry)) = current_round {
                            entry.check(policy, Proposal::Final)?;
                        }
                        turn.outcome = Outcome::Completed;
                    } else {
                        turn.outcome = Outcome::Incomplete;
                        turn.error = Some(match reply.finish() {
                            crate::Finish::Refused if options.output_schema().is_some() => {
                                "provider refused the requested structured answer"
                            }
                            crate::Finish::Refused => "provider refused the requested answer",
                            crate::Finish::Incomplete => "provider returned an incomplete response",
                            _ => "provider did not complete the requested answer",
                        }.into());
                    }
                    if options.output.is_text() {
                        portable_trace.push(portable_step(machine.complete_text(
                            complete, !content.is_empty(),
                        ))?);
                    } else {
                        portable_step(machine.complete_content(accepted))?;
                    }
                    if accepted {
                        final_content = content;
                    }
                    return Ok::<(), Error>(());
                }
                if content.has_media() {
                    return Err(Error::Protocol("media in a tool round cannot be replayed"));
                }
                if prior.is_some() {
                    return Err(Error::Denied("saved Tool round permits an answer only; no Tool was run"));
                }
                let original = match reply.finish() {
                    crate::Finish::Calls(calls) => calls,
                    _ => return Err(Error::Protocol("expected a complete tool proposal")),
                };
                let calls = original.as_slice();
                let proposals = calls
                    .iter()
                    .map(|call| ProposedCall {
                        id: &call.id,
                        name: &call.name,
                    })
                    .collect::<Vec<_>>();
                let proposed_event = machine
                    .propose_batch(&proposals, true)
                    .map_err(|error| match error {
                        aw_agent_kernel::turn::Error::Exhausted => Error::Limit(
                            "tool-call budget exhausted; no calls from this round executed",
                        ),
                        aw_agent_kernel::turn::Error::DuplicateCall => {
                            Error::Protocol("duplicate tool-call ID; no replay")
                        }
                        aw_agent_kernel::turn::Error::InvalidCall => Error::Protocol(
                            "incomplete or invalid tool proposal; no calls executed",
                        ),
                        _ => Error::Protocol("portable tool batch admission rejected"),
                    })?;
                portable_trace.push(proposed_event);
                // Preflight the ENTIRE batch before any effect. Reject the
                // complete batch if one proposal is not permitted, malformed
                // or vetoed. Every original ID gets its own *no-effect*
                // denial record, so the model sees correctly paired errors
                // without a partial mutation or fabricated ToolStarted.
                let mut batch = Vec::new();
                let mut denied = std::collections::BTreeMap::<String, &'static str>::new();
                let mut revisions =
                    std::collections::BTreeMap::<String, (ToolCall, ToolSource, ToolEffect)>::new();
                // A mixed undeclared batch cannot expose any proposal to Tool
                // callbacks or Hooks. The original denial path receipts every ID.
                let all_declared = calls
                    .iter()
                    .all(|call| specs.iter().any(|spec| spec.name == call.name));
                let worker_accepted = if let Some(worker) = &mut residence {
                    controlled(worker.preflight(&calls[0]), cancel.as_mut(), deadline).await?
                } else {
                    true
                };
                let mut veto = match current_round {
                    Some((policy, entry)) if all_declared => {
                        entry.check(policy, Proposal::Calls(original)).err()
                    }
                    _ => None,
                };
                for call in calls {
                    if veto.is_some() {
                        break;
                    }
                    if !all_declared {
                        if !specs.iter().any(|spec| spec.name == call.name) {
                            denied.insert(call.id.clone(), "Tool was not declared for this provider invocation");
                        }
                        continue;
                    }
                    if !self.tools.allows_bound(
                        &identity.actor,
                        &self.tool_policy,
                        &call.name,
                        step_gate,
                    ) {
                        denied.insert(call.id.clone(), "not granted or source unavailable");
                        continue;
                    }
                    let registered = self.tools.get(&call.name).ok_or(Error::Protocol(
                        "registered tool disappeared before preflight",
                    ))?;
                    let tool = &registered.tool;
                    let spec = &registered.spec;
                    if !worker_accepted {
                        // The guest reports the failing IDs in model order below.
                        continue;
                    }
                    if residence.is_none() && tool.validate(&call.arguments).is_err() {
                        denied.insert(call.id.clone(), INVALID_ARGUMENTS);
                        continue;
                    }
                    let approval = controlled(
                        access.dispatch(
                            &mut selection_reader,
                            Some(crate::tool::NativeToolDeclarations::Invocation(&specs)),
                            HookEvent::ToolCall { call: call.clone(), spec: spec.clone() },
                            None,
                        ),
                        cancel.as_mut(),
                        deadline,
                    )
                    .await;
                    let approved = match approval {
                        Ok(event) => match event.tool_call() {
                            Ok(call) => call,
                            Err(_) => {
                                denied.insert(call.id.clone(), "invalid hook proposal");
                                continue;
                            }
                        },
                        Err(Error::Cancelled) => return Err(Error::Cancelled),
                        Err(Error::Storage(_)) => {
                            return Err(Error::Storage(
                                "tool hook failed after a durable storage operation",
                            ))
                        }
                        Err(_) => {
                            denied.insert(call.id.clone(), "tool pre-effect hook denied");
                            continue;
                        }
                    };
                    approved.validate_envelope()?;
                    if approved.arguments != call.arguments {
                        let source = self
                            .tools
                            .source_of(&call.name)
                            .ok_or(Error::Denied("source disappeared before revision"))?;
                        let permitted = self.revision_policy.as_ref().is_some_and(|policy| {
                            crate::tool::check_revision_policy(
                                policy.as_ref(),
                                call,
                                &approved,
                                spec,
                                source,
                                &identity,
                            )
                            .is_ok()
                        });
                        if !permitted {
                            denied
                                .insert(call.id.clone(), "host did not approve argument revision");
                            continue;
                        }
                        revisions.insert(
                            call.id.clone(),
                            (call.clone(), source.clone(), spec.effect.clone()),
                        );
                    }
                    if (residence.is_none() && tool.validate(&approved.arguments).is_err())
                        || !self.tools.allows_bound(
                            &identity.actor,
                            &self.tool_policy,
                            &approved.name,
                            step_gate,
                        )
                    {
                        denied.insert(call.id.clone(), "grant/schema changed during tool hook");
                        continue;
                    }
                    let dispatch = registered.native_dispatch()?;
                    if let tool::NativeDispatch::Authored(scope) = &dispatch {
                        if scope.validate_for(&self.binding_authority, &self.tools, &approved.name).is_err()
                            || self.journal.is_none()
                            || self.turn_hooks().iter().any(|hook| hook.wants_stage(HookStage::Tool))
                        {
                            denied.insert(call.id.clone(), "authored Read scope or journal/hook boundary unavailable");
                            continue;
                        }
                    }
                    batch.push((approved, tool, spec, dispatch));
                }
                // Only a fully authorized revision needs a second whole-group
                // decision. Unchanged proposals borrow the provider batch above.
                if denied.is_empty() && !revisions.is_empty() {
                    if let Some((policy, entry)) = current_round {
                        let effective = batch
                            .iter()
                            .map(|(call, ..)| call.clone())
                            .collect::<Vec<_>>();
                        veto = crate::CallBatch::try_from(effective)
                            .and_then(|group| entry.check(policy, Proposal::Calls(&group)))
                            .err();
                    }
                }
                if !worker_accepted || veto.is_some() || !denied.is_empty() {
                    portable_trace.push(portable_step(machine.reject_batch())?);
                    // Assistant is an ORIGINAL immutable provider proposal.
                    // A denial cannot rewrite or delete its tool-call IDs.
                    messages.push(assistant.clone());
                    turn.context_messages.push(assistant);
                    for call in calls {
                        let reason = denied.get(&call.id).copied();
                        let mut output = denied_output(reason.unwrap_or("entire batch rejected before any effect"));
                        if let Some(worker) = &mut residence {
                            let reported = controlled(worker.denial(call), cancel.as_mut(), deadline).await?;
                            // The worker only owns argument validation. Never copy
                            // an arbitrary denial message into durable history.
                            if reported != output {
                                let invalid = denied_output(INVALID_ARGUMENTS);
                                if !all_declared || reason.is_some() || reported != invalid {
                                    return Err(Error::Protocol("resident Tool denial mismatch"));
                                }
                                output = invalid;
                            }
                        }
                        let record = ToolRecord {
                            authored: None,
                            call: call.clone(),
                            effect: self
                                .tools
                                .effect_of(&call.name)
                                .cloned()
                                .unwrap_or(ToolEffect::Unknown),
                            execution_site: self.tool_policy.execution_site.clone(),
                            status: ToolStatus::Denied,
                            output: Some(output.clone()),
                        };
                        if let Some(j) = &self.journal {
                            controlled(
                                j.append(
                                    id,
                                    JournalEntry::ToolDenied {
                                        record: record.clone(),
                                    },
                                ),
                                cancel.as_mut(),
                                deadline,
                            )
                            .await?;
                        }
                        if let Some(worker) = &mut residence {
                            controlled(worker.receipted(), cancel.as_mut(), deadline).await?;
                        }
                        portable_trace.push(portable_step(machine.denial_recorded(&call.id))?);
                        turn.tool_records.push(record.clone());
                        let _ = notify(
                            &sender,
                            &mut on_event,
                            AgentEvent::ToolFinished {
                                turn_id: id,
                                record,
                            },
                        );
                        let message = tool_result_message(
                            id * 1024 + turn.context_messages.len() as u64,
                            call,
                            &output,
                        );
                        turn.context_messages.push(message.clone());
                        messages.push(message);
                    }
                    if let Some(error) = veto {
                        return Err(error);
                    }
                    continue;
                }
                if let Some(gate) = step_gate {
                    // This is the last safe point before any ToolRevised or
                    // ToolStarted intent. A same-Turn steer may supersede the
                    // provider's complete old proposal without executing it.
                    controlled(
                        gate.checkpoint(
                            id,
                            round + 1,
                            crate::control::AgentGatePoint::BeforeToolBatch,
                        ),
                        cancel.as_mut(),
                        deadline,
                    )
                    .await?;
                    if let Some(update) = gate.take_authority_update(
                        id,
                        round + 1,
                        crate::control::AgentGatePoint::BeforeToolBatch,
                    )? {
                        update.segment.validate()?;
                        let current = gate
                            .authority_segment(id)?
                            .ok_or(Error::Conflict(
                                "same-Turn authority update lost its current AuthoritySegment",
                            ))?;
                        if current != update.segment {
                            return Err(Error::Conflict(
                                "same-Turn authority-update segment changed before journal admission",
                            ));
                        }
                        if journaled_authority_segment.as_ref() != Some(&current) {
                            if let Some(journal) = &self.journal {
                                journal
                                    .append(
                                        id,
                                        JournalEntry::AuthoritySegmentStarted {
                                            segment: current.clone(),
                                        },
                                    )
                                    .await?;
                            }
                            journaled_authority_segment = Some(current);
                        }

                        portable_trace.push(portable_step(machine.reject_batch())?);
                        messages.push(assistant.clone());
                        turn.context_messages.push(assistant.clone());
                        for call in calls {
                            let output = ToolOutput::error(ToolRecord::SUPERSEDED);
                            let record = ToolRecord {
                                authored: None,
                                call: call.clone(),
                                effect: self
                                    .tools
                                    .effect_of(&call.name)
                                    .cloned()
                                    .unwrap_or(ToolEffect::Unknown),
                                execution_site: self.tool_policy.execution_site.clone(),
                                status: ToolStatus::Denied,
                                output: Some(output.clone()),
                            };
                            if let Some(journal) = &self.journal {
                                controlled(
                                    journal.append(
                                        id,
                                        JournalEntry::ToolDenied {
                                            record: record.clone(),
                                        },
                                    ),
                                    cancel.as_mut(),
                                    deadline,
                                )
                                .await?;
                            }
                            portable_trace
                                .push(portable_step(machine.denial_recorded(&call.id))?);
                            turn.tool_records.push(record.clone());
                            let _ = notify(
                                &sender,
                                &mut on_event,
                                AgentEvent::ToolFinished {
                                    turn_id: id,
                                    record,
                                },
                            );
                            let result = tool_result_message(
                                id * 1024 + turn.context_messages.len() as u64,
                                call,
                                &output,
                            );
                            turn.context_messages.push(result.clone());
                            messages.push(result);
                        }
                        note_input(turn.context_messages.len(), gate, &update.segment);
                        let steering = Message::text(
                            id * 1024 + turn.context_messages.len() as u64,
                            Role::User,
                            update.input,
                        );
                        turn.context_messages.push(steering.clone());
                        messages.push(steering);
                        continue;
                    }
                }
                // All revisions are authorized by an independent trusted
                // host policy, and their exact original + revised proposals,
                // source epoch and effect commit BEFORE tool batch admission.
                // The provider-visible Assistant retains its original call.
                for (effective, _, spec, _) in &batch {
                    if let Some((original, source, effect)) = revisions.get(&effective.id) {
                        selection_reader.revalidate()?;
                        self.revalidate_tool_revision(
                            RevisionEvidence {
                                original,
                                revised: effective,
                                spec,
                                source,
                                effect,
                            },
                            &identity,
                            step_gate,
                        )?;
                        if let Some(j) = &self.journal {
                            controlled(
                                j.append(
                                    id,
                                    JournalEntry::ToolRevised {
                                        original: original.clone(),
                                        revised: effective.clone(),
                                        source_id: source.id.clone(),
                                        source_kind: format!("{:?}", source.kind).to_lowercase(),
                                        source_epoch: source.epoch,
                                        effect: effect.clone(),
                                    },
                                ),
                                cancel.as_mut(),
                                deadline,
                            )
                            .await?;
                        }
                    }
                }
                let proposed_bytes = assistant.context_bytes();
                // Reserve actual bounded capacity, rather than assuming every
                // result will fill its absolute 128KiB output allowance.
                // For large model-selected batches, apportion the available
                // model and trace context evenly. Each result is subsequently
                // truncated explicitly before it is journaled and disclosed.
                let context_used = messages
                    .iter()
                    .map(Message::context_bytes)
                    .sum::<usize>()
                    .saturating_add(proposed_bytes);
                let trace_used = turn
                    .context_messages
                    .iter()
                    .map(Message::context_bytes)
                    .sum::<usize>()
                    .saturating_add(proposed_bytes);
                let fair_tool_output_bytes = per_tool_result_fair_share(
                    limits::MAX_CONTEXT_BYTES.saturating_sub(context_used),
                    tool::MAX_TRACE_BYTES.saturating_sub(trace_used),
                    batch.len(),
                )?;
                portable_trace.push(portable_step(machine.admit_batch())?);
                messages.push(assistant.clone());
                turn.context_messages.push(assistant);
                // Consecutive host-classified exact Read effects can run in
                // bounded waves. Write/Process/Unknown are hard barriers.
                // No tokio::spawn: cancellation drops every in-flight future.
                let mut cursor = 0;
                while cursor < batch.len() {
                    // A steering/interrupt boundary may arrive while the previous
                    // effect was running. Never drop that effect: only after its
                    // factual receipt is journaled may the authenticated boundary
                    // supersede the still-unstarted suffix of this provider batch.
                    if cursor > 0 {
                        if let Some(gate) = step_gate {
                            controlled(
                                gate.checkpoint(
                                    id,
                                    round + 1,
                                    crate::control::AgentGatePoint::BeforeToolBatch,
                                ),
                                cancel.as_mut(),
                                deadline,
                            )
                            .await?;
                            if let Some(update) = gate.take_authority_update(
                                id,
                                round + 1,
                                crate::control::AgentGatePoint::BeforeToolBatch,
                            )? {
                                update.segment.validate()?;
                                let current = gate
                                    .authority_segment(id)?
                                    .ok_or(Error::Conflict(
                                        "same-Turn authority update lost its current AuthoritySegment",
                                    ))?;
                                if current != update.segment {
                                    return Err(Error::Conflict(
                                        "same-Turn authority-update segment changed before suffix denial",
                                    ));
                                }
                                if journaled_authority_segment.as_ref() != Some(&current) {
                                    if let Some(journal) = &self.journal {
                                        journal
                                            .append(
                                                id,
                                                JournalEntry::AuthoritySegmentStarted {
                                                    segment: current.clone(),
                                                },
                                            )
                                            .await?;
                                    }
                                    journaled_authority_segment = Some(current);
                                }

                                portable_trace
                                    .push(portable_step(machine.reject_remaining())?);
                                let reason = match update.segment.boundary {
                                    crate::AuthorityBoundaryKind::Steer => "steer",
                                    crate::AuthorityBoundaryKind::Interrupt => "interrupt",
                                    crate::AuthorityBoundaryKind::Input => {
                                        return Err(Error::Protocol(
                                            "Input segment cannot supersede an active tool suffix",
                                        ))
                                    }
                                };
                                for (call, _, spec, _) in &batch[cursor..] {
                                    let output = ToolOutput::error(format!(
                                        "ERROR: denied before execution (superseded by authenticated same-Turn {reason})"
                                    ));
                                    let record = ToolRecord {
                                        authored: None,
                                        call: call.clone(),
                                        effect: spec.effect.clone(),
                                        execution_site: self.tool_policy.execution_site.clone(),
                                        status: ToolStatus::Denied,
                                        output: Some(output.clone()),
                                    };
                                    if let Some(journal) = &self.journal {
                                        controlled(
                                            journal.append(
                                                id,
                                                JournalEntry::ToolDenied {
                                                    record: record.clone(),
                                                },
                                            ),
                                            cancel.as_mut(),
                                            deadline,
                                        )
                                        .await?;
                                    }
                                    portable_trace.push(portable_step(
                                        machine.denial_recorded(&call.id),
                                    )?);
                                    turn.tool_records.push(record.clone());
                                    let _ = notify(
                                        &sender,
                                        &mut on_event,
                                        AgentEvent::ToolFinished {
                                            turn_id: id,
                                            record,
                                        },
                                    );
                                    let result = tool_result_message(
                                        id * 1024 + turn.context_messages.len() as u64,
                                        call,
                                        &output,
                                    );
                                    turn.context_messages.push(result.clone());
                                    messages.push(result);
                                }
                                note_input(turn.context_messages.len(), gate, &update.segment);
                                let steering = Message::text(
                                    id * 1024 + turn.context_messages.len() as u64,
                                    Role::User,
                                    update.input,
                                );
                                turn.context_messages.push(steering.clone());
                                messages.push(steering);
                                continue 'model_rounds;
                            }
                        }
                    }

                    // Model parallel:true must be explicit on each safe read.
                    // A sequential model choice becomes a wave barrier, but
                    // retains its actual Read effect for journal/reconciliation.
                    let effects = batch[cursor..]
                        .iter()
                        .map(|(call, _, spec, dispatch)| {
                            if matches!(dispatch, tool::NativeDispatch::Ordinary) && spec.effect == ToolEffect::Read
                                && call.arguments.get("parallel").and_then(|v| v.as_bool())
                                    == Some(true)
                            {
                                PortableEffect::Read
                            } else {
                                PortableEffect::Unknown
                            }
                        });
                    let read_size = aw_agent_kernel::turn::read_wave_len_iter(
                        effects,
                        if residence.is_some() { 1 } else { self.tool_policy.max_parallel_reads },
                    );
                    // Only an explicitly granted trusted Bash and the user's
                    // opt-in can honor the model's parallel=true preference.
                    // Adjacent commands marked false/omitted are barriers.
                    let bash_size=if self.tool_policy.allow_parallel_bash {
                        let pending=&batch[cursor..];
                        let mut count=0usize;
                        for (call,tool,spec,dispatch) in pending.iter()
                            .take(self.tool_policy.max_parallel_bash){
                            let candidate=matches!(dispatch, tool::NativeDispatch::Ordinary)
                                && spec.effect==ToolEffect::Process
                                &&matches!(call.name.as_str(),
                                    "bash"|"pwsh"|"powershell")
                                &&call.arguments.get("parallel")
                                    .and_then(|v|v.as_bool())==Some(true)
                                &&self.tools.source_of(&call.name).is_some_and(
                                    |source|*source==ToolSource::trusted_host()
                                );
                            if !candidate || pending[..count].iter().any(
                                |(earlier,_,_,_)|earlier.name!=call.name
                                    ||!crate::tool::guarded_parallel_hint(
                                        tool.as_ref(),
                                        &earlier.arguments,&call.arguments
                                    )
                            ){
                                break;
                            }
                            count+=1;
                        }
                        count
                    }else{0};
                    let wave = if read_size >= 2 {
                        Some((WaveKind::Read, read_size))
                    } else if bash_size >= 2 {
                        Some((WaveKind::Bash, bash_size))
                    } else {
                        None
                    };
                    if let Some((wave_kind, wave_size)) = wave {
                        portable_trace
                            .push(portable_step(machine.begin_wave(wave_kind, wave_size))?);
                        let wave_start = turn.tool_records.len();
                        let wave = &batch[cursor..cursor + wave_size];

                        // Durable per-tool intent records are appended strictly
                        // in model proposal order before any wave effect starts.
                        // If admission fails, close only acknowledged intents:
                        // an append rejected by storage is not known committed.
                        let mut acknowledged = 0;
                        let launch = async {
                            for (call, _, spec, _) in wave {
                                selection_reader.revalidate()?;
                                let index = turn.tool_records.len();
                                let record = ToolRecord {
                                    authored: None,
                                    call: call.clone(),
                                    effect: spec.effect.clone(),
                                    execution_site: self.tool_policy.execution_site.clone(),
                                    status: ToolStatus::Running,
                                    output: None,
                                };
                                portable_trace.push(portable_step(machine.prepare_wave_intent(
                                    &call.id,
                                    portable_effect(&spec.effect),
                                ))?);
                                if let Some(j) = &self.journal {
                                    controlled(
                                        j.append(
                                            id,
                                            JournalEntry::ToolStarted {
                                                record: record.clone(),
                                                source: Some(crate::ToolSourceEvidence::from_source(
                                                    self.tools.source_of(&call.name).ok_or(
                                                        Error::Denied("Tool source missing before immutable intent"),
                                                    )?,
                                                )),
                                            },
                                        ),
                                        cancel.as_mut(),
                                        deadline,
                                    )
                                    .await?;
                                }
                                turn.tool_records.push(record);
                                acknowledged += 1;
                                portable_trace.push(portable_step(machine.wave_intent_recorded())?);
                                notify(
                                    &sender,
                                    &mut on_event,
                                    AgentEvent::ToolStarted {
                                        turn_id: id,
                                        record: turn.tool_records[index].clone(),
                                    },
                                )?;
                            }
                            // Both the source lease and exact current registry
                            // grants are checked after all intents were flushed.
                            access.check(&mut selection_reader).await?;
                            for (call, _, spec, _) in wave {
                                if let Some((original, source, effect)) = revisions.get(&call.id) {
                                    self.revalidate_tool_revision(
                                        RevisionEvidence {
                                            original,
                                            revised: call,
                                            spec,
                                            source,
                                            effect,
                                        },
                                        &identity,
                                        step_gate,
                                    )?;
                                }
                            }
                            let authorized = wave.iter().all(|(call, _, _, _)| {
                                self.tools.allows_bound(
                                    &identity.actor,
                                    &self.tool_policy,
                                    &call.name,
                                    step_gate,
                                )
                            });
                            portable_step(machine.start_wave(authorized))
                        }
                        .await;
                        match launch {
                            Ok(event) => portable_trace.push(event),
                            Err(error) => {
                                let closed = close_interrupted_reads(
                                    self.journal.as_ref(),
                                    &mut turn,
                                    wave_start,
                                    acknowledged,
                                )
                                .await?;
                                for record in closed {
                                    let _ = notify(
                                        &sender,
                                        &mut on_event,
                                        AgentEvent::ToolFinished {
                                            turn_id: id,
                                            record,
                                        },
                                    );
                                }
                                return Err(error);
                            }
                        }

                        let jobs = FuturesUnordered::new();
                        for (ordinal, (call, tool, spec, _)) in wave.iter().enumerate() {
                            let result_ceiling = self
                                .tools
                                .result_ceiling_of(&call.name)
                                .ok_or(Error::Denied("tool result ceiling missing at dispatch"))?;
                            let result_budget =
                                per_tool_result_budget(fair_tool_output_bytes, result_ceiling)?;
                            let token = CancellationToken::new();
                            let guard = CancelOnDrop(token.clone());
                            let access = &access;
                            let registry = &self.tools;
                            let policy = &self.tool_policy;
                            let identity = access.identity;
                            let selection = &active_selection;
                            let scope = invocation_context.scope.clone();
                            let execution_owner = self.execution_binding.clone();
                            let execution_scope = self.execution_scope.clone();
                            let revision = revisions.get(&call.id).map(|(original, source, effect)| RevisionEvidence {
                                original, revised: call, spec, source, effect,
                            });
                            jobs.push(async move {
                                // Each callback owns its lifetime, not the whole wave.
                                let _guard = guard;
                                let mut tool_reader = selection.reader()?;
                                // No async task may rely just on the gate above:
                                // each tool rechecks actor, site and source at
                                // its actual dispatch, after journal flush.
                                access.check(&mut tool_reader).await?;
                                access.check_tool(&call.name, revision)?;
                                let output = crate::cancellation::timeout_at(
                                    deadline.min(Instant::now() + policy.timeout),
                                    tool.execute(
                                        ToolContext {
                                            actor: identity.actor.clone(),
                                            turn_id: id,
                                            call_id: call.id.clone(),
                                            source: registry
                                                .source_of(&call.name)
                                                .ok_or(Error::Denied("tool source missing at dispatch"))?
                                                .clone(),
                                            effect: registry
                                                .effect_of(&call.name)
                                                .ok_or(Error::Denied("tool effect missing at dispatch"))?
                                                .clone(),
                                            execution_site: policy.execution_site.clone(),
                                            cancellation: token,
                                            result_budget_bytes: result_budget,
                                            identity: identity.clone(),
                                            scope,
                                            execution_owner,
                                            execution_scope,
                                            live_step_gate: step_gate.map(|gate| gate.shared_gate()).transpose()?,
                                        },
                                        &call.arguments,
                                    ),
                                )
                                .await
                                .map_err(|_| Error::Timeout)??;
                                output.validate_with_limit(result_ceiling)?;
                                Ok::<_, Error>((
                                    ordinal,
                                    output.bounded(result_budget)?,
                                ))
                            });
                        }
                        // FuturesUnordered polls concurrently without detached
                        // workers. On failure, timeout or cancellation, dropping
                        // this controlled future cancels all remaining reads.
                        let wave_output = controlled(
                            async move {
                                let mut ready = vec![None::<ToolOutput>; wave_size];
                                let mut jobs = jobs;
                                while let Some(result) = jobs.next().await {
                                    let (ordinal, output) = result?;
                                    ready[ordinal] = Some(output);
                                }
                                Ok(ready)
                            },
                            cancel.as_mut(),
                            deadline,
                        )
                        .await;
                        let wave_output = match wave_output {
                            Ok(outputs) => {
                                // Revocation during an in-flight read cannot
                                // leak stale content into the next model round.
                                let check = async {
                                    access.check(&mut selection_reader).await?;
                                    for (call, _, spec, _) in wave {
                                        if let Some((original, source, effect)) =
                                            revisions.get(&call.id)
                                        {
                                            self.revalidate_tool_revision(
                                                RevisionEvidence {
                                                    original,
                                                    revised: call,
                                                    spec,
                                                    source,
                                                    effect,
                                                },
                                                &identity,
                                                step_gate,
                                            )?;
                                        }
                                    }
                                    if wave.iter().any(|(call, _, _, _)| {
                                        !self.tools.allows_bound(
                                            &identity.actor,
                                            &self.tool_policy,
                                            &call.name,
                                            step_gate,
                                        )
                                    }) {
                                        return Err(Error::Denied(
                                            "read wave source revoked during execution",
                                        ));
                                    }
                                    Ok::<(), Error>(())
                                }
                                .await;
                                check.map(|()| outputs)
                            }
                            failed => failed,
                        };
                        let outputs = match wave_output {
                            Ok(outputs) => outputs,
                            Err(error) => {
                                // An entire failed wave is interrupted, with
                                // every acknowledged intent closed in order.
                                // The model sees NONE of its partial results.
                                let closed = close_interrupted_reads(
                                    self.journal.as_ref(),
                                    &mut turn,
                                    wave_start,
                                    wave_size,
                                )
                                .await?;
                                for record in closed {
                                    let _ = notify(
                                        &sender,
                                        &mut on_event,
                                        AgentEvent::ToolFinished {
                                            turn_id: id,
                                            record,
                                        },
                                    );
                                }
                                return Err(error);
                            }
                        };
                        portable_trace.push(portable_step(machine.settle_wave())?);
                        // First seal every factual effect result in the durable
                        // journal in original order. A later hook veto or grant
                        // revocation cannot erase receipts for completed reads.
                        for (ordinal, output) in outputs.iter().enumerate() {
                            let output = output
                                .as_ref()
                                .ok_or(Error::Protocol("missing completed read wave result"))?;
                            let index = wave_start + ordinal;
                            turn.tool_records[index].status = if output.is_error {
                                ToolStatus::Failed
                            } else {
                                ToolStatus::Succeeded
                            };
                            turn.tool_records[index].output = Some(output.clone());
                            if let Some(j) = &self.journal {
                                controlled(
                                    j.append(
                                        id,
                                        JournalEntry::ToolFinished {
                                            record: turn.tool_records[index].clone(),
                                        },
                                    ),
                                    cancel.as_mut(),
                                    deadline,
                                )
                                .await?;
                            }
                            portable_trace.push(portable_step(machine.wave_receipt_recorded())?);
                        }
                        // Only after all receipts are persisted may ordered
                        // post-tool hooks and model-visible outputs be exposed.
                        // Revocation by a hook or connection invalidation blocks
                        // publication, but never deletes truthful past receipts.
                        for (ordinal, output) in outputs.into_iter().enumerate() {
                            let output = output
                                .ok_or(Error::Protocol("missing completed read wave result"))?;
                            let (call, _, spec, _) = &wave[ordinal];
                            let result_ceiling = self
                                .tools
                                .result_ceiling_of(&call.name)
                                .ok_or(Error::Denied("tool result ceiling missing before publication"))?;
                            let result_budget =
                                per_tool_result_budget(fair_tool_output_bytes, result_ceiling)?;
                            let revision = revisions.get(&call.id).map(|(original, source, effect)| RevisionEvidence {
                                original, revised: call, spec, source, effect,
                            });
                            if let Some(revision) = revision {
                                self.revalidate_tool_revision(revision, &identity, step_gate)?;
                            }
                            let index = wave_start + ordinal;
                            let _ = notify(
                                &sender,
                                &mut on_event,
                                AgentEvent::ToolFinished {
                                    turn_id: id,
                                    record: turn.tool_records[index].clone(),
                                },
                            );
                            let public = controlled(
                                access.project_result(&mut selection_reader, &specs, call, output, revision, result_budget),
                                cancel.as_mut(), deadline,
                            ).await?;
                            let message = tool_result_message(
                                id * 1024 + turn.context_messages.len() as u64,
                                call,
                                &public,
                            );
                            turn.context_messages.push(message.clone());
                            messages.push(message);
                        }
                        cursor += wave_size;
                        continue;
                    }
                    // Barrier or singleton path preserves the original
                    // exact journal/tool events and portable E2 trace.
                    let (call, tool, spec, dispatch) = batch[cursor].clone();
                    let result_ceiling = self
                        .tools
                        .result_ceiling_of(&call.name)
                        .ok_or(Error::Denied("tool result ceiling missing at dispatch"))?;
                    let result_budget =
                        per_tool_result_budget(fair_tool_output_bytes, result_ceiling)?;
                    cursor += 1;
                    selection_reader.revalidate()?; // account revocation also stops further paid/tool work
                    let index = turn.tool_records.len();
                    let record = ToolRecord {
                        authored: None,
                        call: call.clone(),
                        effect: spec.effect.clone(),
                        execution_site: self.tool_policy.execution_site.clone(),
                        status: ToolStatus::Running,
                        output: None,
                    };
                    let revision = revisions.get(&call.id).map(|(original, source, effect)| RevisionEvidence {
                        original, revised: &call, spec, source, effect,
                    });
                    let reviewed = if let tool::NativeDispatch::Reviewed(approval) = dispatch {
                        let grant = controlled(
                            access.approve_native_call(approval, &mut selection_reader, &invocation_context, &call, revision),
                            cancel.as_mut(), deadline,
                        ).await?;
                        Some((approval, grant))
                    } else {
                        None
                    };
                    // Tool intent cannot be executed or skipped out of order.
                    portable_trace.push(portable_step(
                        machine.prepare_tool(&call.id, portable_effect(&spec.effect)),
                    )?);
                    if let Some(j) = &self.journal {
                        j.append(
                            id,
                            JournalEntry::ToolStarted {
                                record: record.clone(),
                                source: Some(crate::ToolSourceEvidence::from_source(
                                    self.tools.source_of(&call.name).ok_or(
                                        Error::Denied("Tool source missing before immutable intent"),
                                    )?,
                                )),
                            },
                        )
                        .await?;
                    }
                    // An unacknowledged intent is not a factual Tool record.
                    // An ambiguous journal failure still fences recovery:
                    // the immutable journal and final projection must agree.
                    turn.tool_records.push(record);
                    portable_trace.push(portable_step(machine.intent_recorded())?);
                    notify(
                        &sender,
                        &mut on_event,
                        AgentEvent::ToolStarted {
                            turn_id: id,
                            record: turn.tool_records[index].clone(),
                        },
                    )?;
                    let token = CancellationToken::new();
                    let guard = CancelOnDrop(token.clone());
                    let tool_deadline = deadline.min(Instant::now() + self.tool_policy.timeout);
                    let mut result_budget = result_budget;
                    let entry = async |reader: &mut SelectionReader| {
                            // An acknowledged intent is not a grant to enter Tool code.
                            access.check(reader).await?;
                            access.check_tool(&call.name, revision)?;
                            if let Some((_, grant)) = &reviewed {
                                self.binding_authority.revalidate(&identity.actor, grant.binding())?;
                            }
                            portable_trace.push(portable_step(machine.start_effect(true))?);
                            Ok::<ToolContext, Error>(ToolContext {
                                    actor: identity.actor.clone(),
                                    turn_id: id,
                                    call_id: call.id.clone(),
                                    source: self
                                        .tools
                                        .source_of(&call.name)
                                        .ok_or(Error::Denied("tool source missing at dispatch"))?
                                        .clone(),
                                    effect: self
                                        .tools
                                        .effect_of(&call.name)
                                        .ok_or(Error::Denied("tool effect missing at dispatch"))?
                                        .clone(),
                                    execution_site: self.tool_policy.execution_site.clone(),
                                    cancellation: token,
                                    result_budget_bytes: result_budget,
                                    identity: identity.clone(),
                                    scope: invocation_context.scope.clone(),
                                    execution_owner: self.execution_binding.clone(),
                                    execution_scope: self.execution_scope.clone(),
                                    live_step_gate: step_gate.map(|gate| gate.shared_gate()).transpose()?,
                                })
                    };
                    let output = if let tool::NativeDispatch::Authored(scope) = &dispatch {
                        match controlled(entry(&mut selection_reader), cancel.as_mut(), tool_deadline).await {
                            Ok(context) => {
                                let mut read = NativeReadPort::new(
                                    &access, scope, &call, context.clone(), &mut selection_reader,
                                    &mut machine,
                                    &mut portable_trace, &mut turn.tool_records, &sender, &mut on_event,
                                    tool_deadline, result_budget,
                                )?;
                                let output = controlled(
                                    tool.execute_with_read(context, &call.arguments, &mut read),
                                    cancel.as_mut(), tool_deadline,
                                ).await;
                                // Callback authority ends before draining a durable child receipt.
                                guard.0.cancel();
                                let (output, budget) = read.finish(output).await?;
                                result_budget = budget;
                                output
                            }
                            Err(error) => Err(error),
                        }
                    } else {
                        controlled(async {
                            let context = entry(&mut selection_reader).await?;
                            if let Some(worker) = &mut residence {
                                worker.execute(&self.binding_authority, tool.as_ref(), context, &call).await
                            } else if reviewed.is_some() || (context.effect == ToolEffect::Write
                                && self.frozen_harness.as_ref().is_none_or(|h| h.toolset.is_some())
                                && self.journal.is_some() && context.source.is_trusted_host()
                                && self.tools.claim_route_of(&call.name).is_none())
                            {
                                let port = NativeToolCall {
                                    context, access: &access, reader: &mut selection_reader,
                                    call: &call, revision, deadline: tool_deadline,
                                    approved: reviewed.as_ref().map(|(_, grant)| (tool.as_ref(), grant)),
                                };
                                if let Some((approval, _)) = &reviewed {
                                    approval.execute_approved(port, &call.arguments).await
                                } else {
                                    tool.execute_write(port, &call.arguments).await
                                }
                            } else {
                                tool.execute(context, &call.arguments).await
                            }
                        }, cancel.as_mut(), tool_deadline).await
                    };
                    drop(guard);
                    match output {
                        Ok(output) => {
                            output.validate_with_limit(result_ceiling)?;
                            let output = output.bounded(result_budget)?;
                            portable_trace.push(portable_step(machine.settle_effect())?);
                            turn.tool_records[index].status = if output.is_error {
                                ToolStatus::Failed
                            } else {
                                ToolStatus::Succeeded
                            };
                            turn.tool_records[index].output = Some(output.clone());
                            if let Some(j) = &self.journal {
                                j.append(
                                    id,
                                    JournalEntry::ToolFinished {
                                        record: turn.tool_records[index].clone(),
                                    },
                                )
                                .await?;
                            }
                            portable_trace.push(portable_step(machine.receipt_recorded())?);
                            if let Some(worker) = &mut residence {
                                controlled(worker.receipted(), cancel.as_mut(), deadline).await?;
                            }
                            let _ = notify(
                                &sender,
                                &mut on_event,
                                AgentEvent::ToolFinished {
                                    turn_id: id,
                                    record: turn.tool_records[index].clone(),
                                },
                            );
                            let public = controlled(
                                access.project_result(&mut selection_reader, &specs, &call, output, revision, result_budget),
                                cancel.as_mut(), deadline,
                            ).await?;
                            let message = tool_result_message(
                                id * 1024 + turn.context_messages.len() as u64,
                                &call,
                                &public,
                            );
                            turn.context_messages.push(message.clone());
                            messages.push(message);
                        }
                        Err(e) => {
                            turn.tool_records[index].status = ToolStatus::Interrupted;
                            if let Some(j) = &self.journal {
                                j.append(
                                    id,
                                    JournalEntry::ToolFinished {
                                        record: turn.tool_records[index].clone(),
                                    },
                                )
                                .await?;
                            }
                            let _ = notify(
                                &sender,
                                &mut on_event,
                                AgentEvent::ToolFinished {
                                    turn_id: id,
                                    record: turn.tool_records[index].clone(),
                                },
                            );
                            return Err(e);
                        }
                    }
                }
                if turn
                    .context_messages
                    .iter()
                    .map(Message::context_bytes)
                    .sum::<usize>()
                    > tool::MAX_TRACE_BYTES
                {
                    return Err(Error::Limit("tool trace budget reached"));
                }
                if !turn.answer.is_empty() {
                    if turn.answer.len() + 2 > answer_limit {
                        return Err(Error::Limit("response text limit reached"));
                    }
                    turn.answer.push_str("\n\n");
                    if emit_deltas {
                        notify(
                            &sender,
                            &mut on_event,
                            AgentEvent::Delta {
                                turn_id: id,
                                text: "\n\n".into(),
                            },
                        )?;
                    }
                }
            }
            Err(Error::Limit(
                "model/tool loop limit reached; no automatic continuation",
            ))
        }
        .await;
        let execution = match (execution, &mut residence) {
            (Ok(()), Some(worker)) => {
                controlled(worker.finish(&turn), cancel.as_mut(), deadline).await
            }
            (result, _) => result,
        };
        let residence_lost = stopped
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled);
        // Never reinterpret a lost generation as a retryable provider timeout.
        let execution = match execution {
            Err(error)
                if residence_lost
                    && !matches!(error, Error::Storage(_) | Error::StorageDetail(_)) =>
            {
                Err(Error::Unavailable(
                    "Session worker lost; no automatic replay",
                ))
            }
            other => other,
        };
        let failure = execution
            .as_ref()
            .err()
            .map(crate::retry::FailureEvidence::from_error);
        if let Err(e) = execution {
            portable_trace.push(machine.fail());
            self.persistence_fault |= matches!(e, Error::Storage(_));
            turn.outcome = if matches!(e, Error::Cancelled) {
                Outcome::Cancelled
            } else {
                Outcome::Failed
            };
            turn.error.get_or_insert_with(|| e.to_string());
        }
        // Failed tool traces are retained but not silently replayed as complete
        // context. Even cancellation after a tool may have external side effects.
        for record in &mut turn.tool_records {
            if record.status == ToolStatus::Running {
                record.status = ToolStatus::Interrupted;
            }
        }
        turn.needs_reconciliation =
            turn.outcome != Outcome::Completed && machine.needs_reconciliation_if_failed();
        if turn.needs_reconciliation
            && project_tools
            && failure.is_some_and(|e| e.cause == crate::retry::Failure::BeforeDispatch)
            && self
                .tool_projection(&active_selection, &messages, &specs, &turn)
                .is_ok()
        {
            // The conservative kernel flag records every write intent. Only
            // the journal can prove this exact write actually finished.
            if let Some(journal) = &self.journal {
                if journal.confirm_settled_tools(id).await.unwrap_or(false) {
                    turn.needs_reconciliation = false;
                }
            }
        }
        self.last_portable_trace = portable_trace;
        self.needs_reconciliation |= turn.needs_reconciliation;
        for message in &mut turn.context_messages {
            message.provider_context = None;
        }
        if let Some(j) = &self.journal {
            if let Err(e) = j
                .finish(TurnSettlement::new(turn.clone(), failure, &sources))
                .await
            {
                self.persistence_fault = true;
                self.needs_reconciliation = true;
                return Err(e);
            }
        }
        if guarded {
            if let Some(j) = &self.journal {
                if let Err(e) = j.validate_context(ContextCheck::Owner).await {
                    self.persistence_fault = true;
                    return Err(e);
                }
            }
            for event in held {
                let _ = notify(&self.events, &mut original_callback, event);
            }
        }
        let conversation = Arc::make_mut(&mut self.conversation);
        let turn = conversation.record(turn)?;
        conversation.inputs.record(id, 0, source, None);
        for (index, source, actor) in sources {
            conversation.inputs.record(id, index, source, actor);
        }
        // Never replace the paid Turn with a projection failure. An
        // unconfirmed private window cannot be used by the next request.
        if turn.outcome == Outcome::Completed && !self.compaction.empty() {
            if let (Ok(Some(window)), Some(last)) = (
                self.compaction_window(&active_selection),
                turn.invocations.last(),
            ) {
                if let Ok(digest) = self.accepted_context_digest() {
                    window.committed(crate::compaction::live::CommittedTurn {
                        turn_id: turn.id,
                        ordinal: last.ordinal,
                        digest,
                    });
                }
            }
        }
        let finished = AgentEvent::Finished { turn };
        if let Some(sender) = &self.events {
            let _ = sender.send(finished.clone());
        }
        let _ = original_callback(&finished);
        let AgentEvent::Finished { turn } = finished else {
            unreachable!()
        };
        if let Some(worker) = residence {
            self.residence.settle(worker, turn.can_advance_queue());
        }
        Ok(Generation::new(turn, final_content))
    }
}
const INVALID_ARGUMENTS: &str = "invalid proposed tool arguments";

fn denied_output(reason: &str) -> ToolOutput {
    ToolOutput::error(format!("ERROR: denied before execution ({reason})"))
}

/// Mark and journal every *acknowledged* read intent interrupted, in model
/// order. Called for failure before wave launch and cancellation/tool failure.
/// Never synthesize an effect result or retry an old read.
async fn close_interrupted_reads(
    journal: Option<&Arc<dyn TurnJournal>>,
    turn: &mut Turn,
    from: usize,
    count: usize,
) -> Result<Vec<ToolRecord>> {
    let mut records = Vec::with_capacity(count);
    for record in &mut turn.tool_records[from..from + count] {
        record.status = ToolStatus::Interrupted;
        record.output = None;
        let item = record.clone();
        if let Some(j) = journal {
            j.append(
                turn.id,
                JournalEntry::ToolFinished {
                    record: item.clone(),
                },
            )
            .await?;
        }
        records.push(item);
    }
    Ok(records)
}

/// Portable sequencing failures retain the native Agent error domain; they
/// never turn a denied effect into a silently successful host operation.
fn portable_step<T>(result: std::result::Result<T, aw_agent_kernel::turn::Error>) -> Result<T> {
    result.map_err(|error| match error {
        aw_agent_kernel::turn::Error::Exhausted => {
            Error::Limit("model/tool loop limit reached; no automatic continuation")
        }
        aw_agent_kernel::turn::Error::Capacity => {
            Error::Limit("portable Agent turn state capacity exceeded")
        }
        aw_agent_kernel::turn::Error::Denied => {
            Error::Denied("portable tool grant was revoked before execution")
        }
        _ => Error::Protocol("invalid portable Agent transition"),
    })
}
/// Explicitly bound one actual result to its fair share of this model batch.
/// The persisted receipt and model-visible projection both mark truncation.
const TOOL_RESULT_OVERHEAD_BYTES: usize = 512;

fn per_tool_result_fair_share(
    context_remaining: usize,
    trace_remaining: usize,
    calls: usize,
) -> Result<usize> {
    if calls == 0 {
        return Err(Error::Protocol(
            "tool result budget requires a nonempty batch",
        ));
    }
    let per_call_capacity = context_remaining.min(trace_remaining) / calls;
    let budget = per_call_capacity
        .saturating_sub(TOOL_RESULT_OVERHEAD_BYTES)
        .min(tool::MAX_AGENT_TOOL_RESULT_BYTES);
    if budget < tool::MIN_TOOL_RESULT_BYTES {
        return Err(Error::Limit(
            "insufficient context budget for factual tool receipts; no tools executed",
        ));
    }
    Ok(budget)
}

fn per_tool_result_budget(fair_share: usize, registered_ceiling: usize) -> Result<usize> {
    if !(tool::MIN_TOOL_RESULT_BYTES..=tool::MAX_AGENT_TOOL_RESULT_BYTES)
        .contains(&registered_ceiling)
    {
        return Err(Error::Protocol("registered tool result ceiling is invalid"));
    }
    let budget = fair_share.min(registered_ceiling);
    if budget < tool::MIN_TOOL_RESULT_BYTES {
        return Err(Error::Limit(
            "insufficient context budget for factual tool receipts; no tools executed",
        ));
    }
    Ok(budget)
}

fn tool_result_message(id: u64, call: &ToolCall, output: &ToolOutput) -> Message {
    let mut message = Message::text(id, Role::Tool, output.model_content());
    message.tool_call_id = Some(call.id.clone());
    message.name = Some(call.name.clone());
    message
}

struct CancelOnDrop(CancellationToken);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}
async fn controlled<T, F, C>(future: F, mut cancel: Pin<&mut C>, deadline: Instant) -> Result<T>
where
    F: Future<Output = Result<T>> + Send,
    C: Future<Output = ()> + Send,
{
    tokio::select! {biased; _=cancel.as_mut()=>Err(Error::Cancelled), result=crate::cancellation::timeout_at(deadline, future)=>result.map_err(|_|Error::Timeout)?}
}
fn notify<F>(
    sender: &Option<broadcast::Sender<AgentEvent>>,
    callback: &mut F,
    event: AgentEvent,
) -> Result<()>
where
    F: FnMut(&AgentEvent) -> Result<()>,
{
    if let Some(sender) = sender {
        let _ = sender.send(event.clone());
    }
    callback(&event)
}

#[cfg(test)]
mod output_projection_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct OneToolProvider {
        name: &'static str,
        calls: AtomicUsize,
    }
    impl Provider for OneToolProvider {
        fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
            intent.text(true)
        }

        fn invoke<'a>(&'a self, _: ModelCall<'a>, out: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async move {
                let call = self.calls.fetch_add(1, Ordering::SeqCst);
                if call == 0 {
                    ModelReply::calls(
                        vec![ToolCall {
                            id: "budget-call".into(),
                            name: self.name.into(),
                            arguments: serde_json::json!({}),
                        }],
                        crate::Usage {
                            input_tokens: Some(1),
                            output_tokens: Some(1),
                        },
                    )
                } else {
                    out.text("done")?;
                    Ok(ModelReply::answer(crate::Usage {
                        input_tokens: Some(1),
                        output_tokens: Some(1),
                    }))
                }
            })
        }
    }

    struct BudgetProbeTool {
        name: &'static str,
        ceiling: usize,
        payload_bytes: usize,
        observed_budget: Arc<AtomicUsize>,
    }
    impl Tool for BudgetProbeTool {
        fn spec(&self) -> ToolSpec {
            ToolSpec {
                name: self.name.into(),
                description: "result-budget fixture".into(),
                parameters: serde_json::json!({"type":"object","additionalProperties":false}),
                effect: ToolEffect::Read,
            }
        }
        fn result_ceiling_bytes(&self) -> usize {
            self.ceiling
        }
        fn validate(&self, arguments: &serde_json::Value) -> Result<()> {
            if arguments
                .as_object()
                .is_some_and(|object| object.is_empty())
            {
                Ok(())
            } else {
                Err(Error::Denied("expected empty arguments"))
            }
        }
        fn execute<'a>(&'a self, ctx: ToolContext, _: &'a serde_json::Value) -> ToolFuture<'a> {
            Box::pin(async move {
                self.observed_budget
                    .store(ctx.result_budget_bytes, Ordering::SeqCst);
                Ok(ToolOutput::text(
                    "x".repeat(self.payload_bytes.min(ctx.result_budget_bytes)),
                ))
            })
        }
    }
    struct PassThroughHook;
    impl crate::Hook for PassThroughHook {
        fn name(&self) -> &str {
            "budget-pass-through"
        }
    }

    async fn run_budget_probe(name: &'static str, ceiling: usize) -> (Turn, usize) {
        let observed_budget = Arc::new(AtomicUsize::new(0));
        let provider = Arc::new(OneToolProvider {
            name,
            calls: AtomicUsize::new(0),
        });
        let mut agent = Agent::builder(provider, AgentOptions::new("fixture", "model"))
            .hook(PassThroughHook)
            .build()
            .unwrap();
        agent
            .register_host_tool(Arc::new(BudgetProbeTool {
                name,
                ceiling,
                payload_bytes: 192 * 1024,
                observed_budget: observed_budget.clone(),
            }))
            .unwrap();
        let turn = agent
            .prompt("run", std::future::pending::<()>(), |_| Ok(()))
            .await
            .unwrap();
        (turn, observed_budget.load(Ordering::SeqCst))
    }

    #[tokio::test]
    async fn extended_tool_result_ceiling_is_per_tool_not_global() {
        let (ordinary, ordinary_budget) =
            run_budget_probe("ordinary_result", tool::MAX_TOOL_RESULT_BYTES).await;
        assert_eq!(ordinary_budget, tool::MAX_TOOL_RESULT_BYTES);
        assert_eq!(
            ordinary.tool_records[0]
                .output
                .as_ref()
                .unwrap()
                .content
                .len(),
            tool::MAX_TOOL_RESULT_BYTES
        );

        let (extended, extended_budget) =
            run_budget_probe("extended_result", tool::MAX_AGENT_TOOL_RESULT_BYTES).await;
        assert_eq!(extended_budget, tool::MAX_AGENT_TOOL_RESULT_BYTES);
        assert_eq!(
            extended.tool_records[0]
                .output
                .as_ref()
                .unwrap()
                .content
                .len(),
            192 * 1024
        );
        assert!(
            extended.tool_records[0]
                .output
                .as_ref()
                .unwrap()
                .content
                .len()
                > tool::MAX_TOOL_RESULT_BYTES
        );
    }

    struct ParallelPolicyProvider;
    impl Provider for ParallelPolicyProvider {
        fn invoke<'a>(&'a self, _: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            Box::pin(async { Err(Error::Protocol("provider unused")) })
        }
    }

    struct RejectParallelism {
        validations: std::sync::atomic::AtomicUsize,
        applies: std::sync::atomic::AtomicUsize,
    }
    impl ToolPolicyLifecycle for RejectParallelism {
        fn validate_parallelism(&self, _: ToolParallelism) -> Result<()> {
            self.validations
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Err(Error::Conflict("fixture rejects parallel policy"))
        }
        fn apply_parallelism(&self, _: ToolParallelism) {
            self.applies
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[test]
    fn parallel_policy_setters_remain_bounded_host_configuration_after_build() {
        let mut agent = Agent::builder(
            std::sync::Arc::new(ParallelPolicyProvider),
            AgentOptions::new("fixture", "model"),
        )
        .build()
        .unwrap();
        let initial = agent.tool_policy.parallelism();
        agent
            .set_max_parallel_reads(initial.max_parallel_reads + 1)
            .unwrap();
        agent
            .set_parallel_bash(true, initial.max_parallel_shell.saturating_add(1).min(128))
            .unwrap();
        assert_eq!(
            agent.tool_policy.max_parallel_reads,
            initial.max_parallel_reads + 1
        );
        assert!(agent.tool_policy.allow_parallel_bash);
        assert!(agent.set_max_parallel_reads(129).is_err());
        assert!(agent.set_parallel_bash(true, 129).is_err());
    }

    #[test]
    fn host_parallel_setters_preserve_bounded_widen_and_narrow_sdk_contract() {
        let mut agent = Agent::builder(
            std::sync::Arc::new(ParallelPolicyProvider),
            AgentOptions::new("fixture", "model"),
        )
        .build()
        .unwrap();
        agent.set_max_parallel_reads(64).unwrap();
        agent.set_parallel_bash(true, 48).unwrap();
        assert_eq!(agent.tool_policy.max_parallel_reads, 64);
        assert!(agent.tool_policy.allow_parallel_bash);
        assert_eq!(agent.tool_policy.max_parallel_bash, 48);
        agent.set_max_parallel_reads(2).unwrap();
        agent.set_parallel_bash(false, 3).unwrap();
        assert_eq!(agent.tool_policy.max_parallel_reads, 2);
        assert!(!agent.tool_policy.allow_parallel_bash);
        assert_eq!(agent.tool_policy.max_parallel_bash, 3);
        assert!(agent.set_max_parallel_reads(129).is_err());
        assert!(agent.set_parallel_bash(true, 129).is_err());
    }

    #[test]
    fn rejected_parallel_policy_update_is_transactional() {
        let lifecycle = std::sync::Arc::new(RejectParallelism {
            validations: std::sync::atomic::AtomicUsize::new(0),
            applies: std::sync::atomic::AtomicUsize::new(0),
        });
        let mut agent = Agent::builder(
            std::sync::Arc::new(ParallelPolicyProvider),
            AgentOptions::new("fixture", "model"),
        )
        .tool_policy_lifecycle(lifecycle.clone())
        .build()
        .unwrap();
        let before = agent.tool_policy.parallelism();
        assert!(agent.set_max_parallel_reads(1).is_err());
        assert_eq!(agent.tool_policy.parallelism(), before);
        assert_eq!(
            lifecycle
                .validations
                .load(std::sync::atomic::Ordering::SeqCst),
            1
        );
        assert_eq!(
            lifecycle.applies.load(std::sync::atomic::Ordering::SeqCst),
            0
        );
    }

    #[test]
    fn execution_binding_is_one_time_and_idempotent() {
        let mut agent = Agent::builder(
            std::sync::Arc::new(ParallelPolicyProvider),
            AgentOptions::new("fixture", "model"),
        )
        .build()
        .unwrap();
        let first =
            AgentExecutionBinding::from_trusted_host("/d:0/i:0/p:0/a:0", "session-a", "main")
                .unwrap();
        agent.bind_execution_owner(first.clone()).unwrap();
        agent.bind_execution_owner(first).unwrap();
        assert_eq!(
            agent.execution_binding().unwrap().canonical_ref(),
            "/d:0/i:0/p:0/a:0"
        );

        let other =
            AgentExecutionBinding::from_trusted_host("/d:0/i:0/p:0/a:2", "session-b", "main")
                .unwrap();
        assert!(matches!(
            agent.bind_execution_owner(other),
            Err(Error::Conflict(_))
        ));
    }

    #[test]
    fn execution_binding_rejects_noncanonical_transport_shape() {
        assert!(AgentExecutionBinding::from_trusted_host("a:0", "session-a", "main").is_err());
        assert!(AgentExecutionBinding::from_trusted_host("/d:0/i:0/p:0/a:0", "", "main").is_err());
    }

    #[test]
    fn tool_result_budget_reserves_a_factual_receipt_before_effect_admission() {
        let exact = TOOL_RESULT_OVERHEAD_BYTES + tool::MIN_TOOL_RESULT_BYTES;
        assert_eq!(
            per_tool_result_fair_share(exact, exact, 1).unwrap(),
            tool::MIN_TOOL_RESULT_BYTES
        );
        assert!(per_tool_result_fair_share(exact - 1, exact - 1, 1).is_err());
        assert_eq!(
            per_tool_result_fair_share(usize::MAX, usize::MAX, 1).unwrap(),
            tool::MAX_AGENT_TOOL_RESULT_BYTES
        );
        assert!(per_tool_result_fair_share(exact, exact, 0).is_err());
        assert_eq!(
            per_tool_result_budget(
                tool::MAX_AGENT_TOOL_RESULT_BYTES,
                tool::MAX_TOOL_RESULT_BYTES,
            )
            .unwrap(),
            tool::MAX_TOOL_RESULT_BYTES
        );
        assert_eq!(
            per_tool_result_budget(
                tool::MAX_AGENT_TOOL_RESULT_BYTES,
                tool::MAX_AGENT_TOOL_RESULT_BYTES,
            )
            .unwrap(),
            tool::MAX_AGENT_TOOL_RESULT_BYTES
        );
        assert!(per_tool_result_budget(
            tool::MAX_AGENT_TOOL_RESULT_BYTES,
            tool::MAX_AGENT_TOOL_RESULT_BYTES + 1,
        )
        .is_err());
    }

    #[test]
    fn structured_json_is_never_cut_mid_token_when_budget_allows_marker() {
        let data = serde_json::json!({"entries":["a".repeat(400)],"truncated":false}).to_string();
        let bounded = ToolOutput::text(data).bounded(160).unwrap();
        assert!(bounded.truncated);
        let parsed: serde_json::Value = serde_json::from_str(&bounded.content).unwrap();
        assert_eq!(parsed["truncated"], true);
        assert_eq!(parsed["incomplete_reason"], "output_budget");
        let error = ToolOutput::error(format!("  {{\"note\":\"{}\"}}", "x".repeat(120)));
        assert!(error.content.len() < 160 && error.model_content().len() > 160);
        let projected = error.bounded(160).unwrap();
        assert!(projected.is_error && projected.truncated);
        assert!(projected.model_content().len() <= 160);
        assert!(ToolOutput::bounded_text(r#"{"more":"does not fit"}"#, 10).is_err());
    }
    #[test]
    fn model_receives_parseable_json_when_tool_signals_truncation() {
        let call = ToolCall {
            id: "one".into(),
            name: "ls".into(),
            arguments: serde_json::json!({"path":"."}),
        };
        let output = ToolOutput {
            content: r#"{"entries":[{"path":"a"}],"truncated":true}"#.into(),
            is_error: false,
            truncated: true,
        };
        let message = tool_result_message(7, &call, &output);
        let parsed: serde_json::Value = serde_json::from_str(&message.content).unwrap();
        assert_eq!(parsed["truncated"], true);
        assert_eq!(parsed["entries"][0]["path"], "a");
    }

    #[test]
    fn structured_error_result_remains_json_and_visible_as_error() {
        let call = ToolCall {
            id: "call1".into(),
            name: "tool".into(),
            arguments: serde_json::json!({}),
        };
        let output = ToolOutput {
            content: r#"{"message":"denied"}"#.into(),
            is_error: true,
            truncated: false,
        };
        let message = tool_result_message(3, &call, &output);
        let json: serde_json::Value = serde_json::from_str(&message.content).unwrap();
        assert_eq!(json["is_error"], true);
        assert_eq!(json["result"]["message"], "denied");
    }
    #[test]
    fn ordinary_text_truncates_at_unicode_boundary() {
        let marker = "\n[output truncated]";
        let budget = 7 + marker.len();
        let text = "snow 雪 works and more text";
        let bounded = ToolOutput::text(text).bounded(budget).unwrap();
        assert!(bounded.truncated);
        assert_eq!(bounded.content, "snow ");
        assert_eq!(bounded.model_content(), format!("snow {marker}"));
        assert_eq!(bounded.clone().bounded(budget).unwrap(), bounded);
        let literal = format!("literal{marker}");
        let complete = ToolOutput::bounded_text(&literal, literal.len()).unwrap();
        assert!(!complete.truncated);
        assert_eq!(complete.model_content(), literal);
        assert!(ToolOutput::bounded_text(text, marker.len() - 1).is_err());
    }
}

#[cfg(test)]
mod native_context_tests {
    use super::*;
    use std::sync::atomic::Ordering;

    struct Program;
    impl ContextProgram for Program {
        fn project<'a>(&'a self, _: ContextInput<'a>) -> ContextFuture<'a> {
            panic!("native preparation must not invoke Context")
        }
    }

    struct InertProvider;
    impl Provider for InertProvider {
        fn invoke<'a>(&'a self, _: ModelCall<'a>, _: &'a mut ModelOutput<'_>) -> ModelFuture<'a> {
            panic!("native preparation must not invoke the provider")
        }
    }

    struct Journal;
    impl TurnJournal for Journal {
        fn begin(&self, _: TurnAdmission) -> JournalFuture<'_, AdmittedInputSource> {
            panic!("native preparation must not admit a Turn")
        }
        fn start_invocation(&self, _: u64, _: InvocationStart) -> JournalFuture<'_, JournalAppend> {
            panic!("native preparation must not start an invocation")
        }
        fn append<'a>(&'a self, _: u64, _: JournalEntry) -> JournalFuture<'a, ()> {
            panic!("native preparation must not append journal evidence")
        }
        fn finish<'a>(&'a self, _: TurnSettlement<'a>) -> JournalFuture<'a, ()> {
            panic!("native preparation must not finish a Turn")
        }
        fn acknowledge<'a>(&'a self, _: String) -> JournalFuture<'a, ()> {
            panic!("native preparation must not acknowledge effects")
        }
    }

    fn pin(revision: u64) -> HarnessExecutionPin {
        HarnessExecutionPin {
            revision: format!("native:{revision}"),
            digest: "a".repeat(64),
            binding_revision: revision,
        }
    }

    #[test]
    fn explicit_selection_does_not_install_a_default_payer() {
        let owner = PrincipalId::new("alice").unwrap();
        let payer = PrincipalId::new("bob").unwrap();
        let pool = ProviderAccounts::new("local").unwrap();
        pool.register(
            AccountDescriptor::personal("main", payer.clone(), "local", ["model".into()]),
            Arc::new(InertProvider),
        )
        .unwrap();
        let selected = pool.select(&payer, "main", "model").unwrap();
        let mut agent = Agent::builder_for_explicit_selection(
            owner.clone(),
            selected.clone(),
            AgentOptions::new("main", "model"),
        )
        .build()
        .unwrap();
        assert_eq!(agent.actor(), &owner);
        assert!(!agent.has_default_account());
        assert!(agent.default_identity().is_err());
        assert!(agent.set_model("other").is_err());
        assert!(agent
            .provider_accounts()
            .select_exact(&payer, selected.identity())
            .is_ok());
        pool.revoke("main").unwrap();
        assert!(agent
            .provider_accounts()
            .select_exact(&payer, selected.identity())
            .is_err());
    }

    #[test]
    fn native_route_is_staged_retained_and_uses_exact_installed_default() {
        let actor = PrincipalId::new("alice").unwrap();
        let descriptor = AccountDescriptor::personal(
            "main",
            actor.clone(),
            "local",
            ["model".into(), "next".into(), " ".into()],
        );
        let provider: Arc<dyn Provider> = Arc::new(InertProvider);
        let mut agent = Agent::builder(provider.clone(), AgentOptions::new("fixture", "model"))
            .account(descriptor.clone(), actor.clone(), "local")
            .build()
            .unwrap();
        agent.journal = Some(Arc::new(Journal));
        let pool = agent.provider_accounts();
        let original = pool.select(&actor, "main", "model").unwrap();
        let next = pool.select(&actor, "main", "next").unwrap();
        let limits = aw_agent_kernel::envelope::Budget {
            max_model_rounds: 1,
            max_tool_calls: 0,
            max_children: 0,
            max_depth: 0,
            max_output_bytes: 1024,
        };
        let foreign_pool = ProviderAccounts::new("local").unwrap();
        foreign_pool.register(descriptor, provider).unwrap();
        let foreign = foreign_pool.select(&actor, "main", "next").unwrap();
        assert_eq!(foreign.identity(), next.identity());
        assert!(agent
            .prepare_frozen_harness(pin(1), "one".into(), limits, ())
            .unwrap()
            .with_route(foreign.clone(), Arc::new(()))
            .is_err());
        let invalid_model = pool.select(&actor, "main", " ").unwrap();
        assert!(agent
            .prepare_frozen_harness(pin(1), "one".into(), limits, ())
            .unwrap()
            .with_route(invalid_model, Arc::new(()))
            .is_err());
        let custody = Arc::new(());
        let custody_weak = Arc::downgrade(&custody);
        drop(
            agent
                .prepare_frozen_harness(pin(1), "one".into(), limits, ())
                .unwrap()
                .with_route(next.clone(), custody.clone())
                .unwrap(),
        );
        assert!(agent.harness_execution_pin().is_none());
        assert_eq!(agent.options().model, "model");
        assert_eq!(agent.default_identity().unwrap(), *original.identity());
        agent
            .prepare_frozen_harness(pin(1), "one".into(), limits, ())
            .unwrap()
            .with_route(next.clone(), custody.clone())
            .unwrap()
            .install();
        drop(custody);
        assert_eq!(agent.options().model, "next");
        assert_eq!(agent.default_identity().unwrap(), *next.identity());
        assert!(agent
            .default_selection()
            .unwrap()
            .same_account_registration(&next));
        agent.validate_frozen_execution(&next, None).unwrap();
        assert!(agent.validate_frozen_execution(&original, None).is_err());
        assert!(agent.validate_frozen_execution(&foreign, None).is_err());
        assert!(agent.set_model("next").is_err());
        assert!(agent.set_model("ungranted").is_err());
        assert!(pool.select(&actor, "main", "ungranted").is_err());

        agent
            .prepare_frozen_harness_replacement(&pin(1), pin(2), "two".into(), limits)
            .unwrap()
            .install();
        assert_eq!(agent.default_identity().unwrap(), *next.identity());
        let retiring = agent.retain_harness_hook_custody().unwrap();
        let binding =
            AgentExecutionBinding::from_trusted_host("/d:fixture/a:agent", "session", "branch")
                .unwrap();
        let capture = crate::harness::HarnessExecutionCapture::new(
            agent.frozen_harness.as_ref().unwrap(),
            &binding,
        );
        let fresh = agent.fresh_execution_identity().unwrap();
        assert!(fresh.harness_execution_pin().is_none());
        assert_eq!(fresh.options().model, "next");
        assert_eq!(fresh.default_identity().unwrap(), *next.identity());
        agent
            .prepare_frozen_harness_replacement(&pin(2), pin(3), "three".into(), limits)
            .unwrap()
            .with_route(original.clone(), Arc::new(()))
            .unwrap()
            .install();
        assert_eq!(agent.default_identity().unwrap(), *original.identity());
        assert_eq!(agent.options().model, "model");
        assert!(custody_weak.upgrade().is_some());
        drop(retiring);
        assert!(custody_weak.upgrade().is_some());
        drop(capture);
        assert!(custody_weak.upgrade().is_none());
        pool.revoke("main").unwrap();
        assert!(agent.default_identity().is_err());
        assert!(agent.default_selection().is_err());
        assert!(agent.frozen_provider_selection().is_err());
    }

    #[test]
    fn native_context_selection_is_staged_retained_and_released_with_exact_scope() {
        struct ScopedProgram {
            scope: Option<ToolSelection>,
            foreign: ToolSelection,
            invalid: Arc<std::sync::atomic::AtomicBool>,
        }
        impl ContextProgram for ScopedProgram {
            fn tool_scope(&self) -> Option<&ToolSelection> {
                if self.invalid.load(Ordering::SeqCst) {
                    Some(&self.foreign)
                } else {
                    self.scope.as_ref()
                }
            }
            fn project<'a>(&'a self, _: ContextInput<'a>) -> ContextFuture<'a> {
                panic!("native preparation must not evaluate Context");
            }
        }
        let foreign = crate::tool::ToolBindingAuthority::default();
        foreign
            .publish(&ToolRegistry::default(), &ToolPolicy::default())
            .unwrap();
        let foreign_scope = foreign.select_tools(&[]).unwrap();
        let fixed_invalid = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let fixed: Arc<dyn ContextProgram> = Arc::new(ScopedProgram {
            scope: None,
            foreign: foreign_scope.clone(),
            invalid: fixed_invalid.clone(),
        });
        let mut agent = Agent::builder(
            Arc::new(InertProvider),
            AgentOptions::new("fixture", "model"),
        )
        .shared_context_program(fixed.clone())
        .build()
        .unwrap();
        agent.journal = Some(Arc::new(Journal));
        let limits = aw_agent_kernel::envelope::Budget {
            max_model_rounds: 1,
            max_tool_calls: 0,
            max_children: 0,
            max_depth: 0,
            max_output_bytes: 1024,
        };
        let selected_invalid = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let selected: Arc<dyn ContextProgram> = Arc::new(ScopedProgram {
            scope: Some(agent.tool_binding_authority().select_tools(&[]).unwrap()),
            foreign: foreign_scope,
            invalid: selected_invalid.clone(),
        });
        assert!(Agent::builder(
            Arc::new(InertProvider),
            AgentOptions::new("fixture", "model"),
        )
        .shared_context_program(selected.clone())
        .build()
        .is_err());
        selected_invalid.store(true, Ordering::SeqCst);
        assert!(agent
            .prepare_frozen_harness(pin(1), "one".into(), limits, ())
            .unwrap()
            .with_context_program(selected.clone(), Arc::new(()))
            .is_err());
        assert!(agent.harness_execution_pin().is_none());
        selected_invalid.store(false, Ordering::SeqCst);
        let selected_weak = Arc::downgrade(&selected);
        let custody = Arc::new(());
        let custody_weak = Arc::downgrade(&custody);

        // A rejected adoption leaves both the fixed program and pin untouched.
        drop(
            agent
                .prepare_frozen_harness(pin(1), "one".into(), limits, ())
                .unwrap()
                .with_context_program(selected.clone(), custody.clone())
                .unwrap(),
        );
        assert!(agent.harness_execution_pin().is_none());
        assert!(Arc::ptr_eq(agent.turn_context_program().unwrap(), &fixed));
        agent
            .prepare_frozen_harness(pin(1), "one".into(), limits, ())
            .unwrap()
            .with_context_program(selected.clone(), custody.clone())
            .unwrap()
            .install();
        assert!(Arc::ptr_eq(
            agent.turn_context_program().unwrap(),
            &selected
        ));
        drop(selected);
        drop(custody);

        // Retained scope must still validate before any replacement is staged.
        selected_invalid.store(true, Ordering::SeqCst);
        assert!(agent
            .prepare_frozen_harness_replacement(&pin(1), pin(2), "two".into(), limits)
            .is_err());
        assert_eq!(agent.harness_execution_pin(), Some(&pin(1)));
        selected_invalid.store(false, Ordering::SeqCst);

        // Instructions-only replacement retains the exact selected allocation.
        agent
            .prepare_frozen_harness_replacement(&pin(1), pin(2), "two".into(), limits)
            .unwrap()
            .install();
        assert!(Arc::ptr_eq(
            agent.turn_context_program().unwrap(),
            &selected_weak.upgrade().unwrap()
        ));
        let retiring = agent.retain_harness_hook_custody().unwrap();
        let binding =
            AgentExecutionBinding::from_trusted_host("/d:fixture/a:agent", "session", "branch")
                .unwrap();
        let capture = crate::harness::HarnessExecutionCapture::new(
            agent.frozen_harness.as_ref().unwrap(),
            &binding,
        );
        assert_eq!(capture.scope.pin(), &pin(2));

        let next: Arc<dyn ContextProgram> = Arc::new(Program);
        drop(
            agent
                .prepare_frozen_harness_replacement(&pin(2), pin(3), "three".into(), limits)
                .unwrap()
                .with_context_program(next.clone(), Arc::new(()))
                .unwrap(),
        );
        assert_eq!(agent.harness_execution_pin(), Some(&pin(2)));
        assert!(Arc::ptr_eq(
            agent.turn_context_program().unwrap(),
            &selected_weak.upgrade().unwrap()
        ));
        agent
            .prepare_frozen_harness_replacement(&pin(2), pin(3), "three".into(), limits)
            .unwrap()
            .with_context_program(next.clone(), Arc::new(()))
            .unwrap()
            .install();
        assert!(Arc::ptr_eq(agent.turn_context_program().unwrap(), &next));
        assert!(selected_weak.upgrade().is_some());
        assert!(custody_weak.upgrade().is_some());
        drop(retiring);
        assert!(selected_weak.upgrade().is_some());
        assert!(custody_weak.upgrade().is_some());
        drop(capture);
        assert!(selected_weak.upgrade().is_none());
        assert!(custody_weak.upgrade().is_none());

        fixed_invalid.store(true, Ordering::SeqCst);
        assert!(agent.fresh_execution_identity().is_err());
        fixed_invalid.store(false, Ordering::SeqCst);
        let fresh = agent.fresh_execution_identity().unwrap();
        assert!(fresh.harness_execution_pin().is_none());
        assert!(Arc::ptr_eq(fresh.turn_context_program().unwrap(), &fixed));
    }
}
