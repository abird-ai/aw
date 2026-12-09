//! Tool-free auxiliary inference for side questions and generated metadata.
use crate::{
    validate_messages, CompletionMeta, Error, Extension, HarnessExecutionScope, HookContext,
    InvocationContext, InvocationIdentity, InvocationPurpose, JournalFuture, Message, Outcome,
    ProviderSelection, Result, Role, TurnJournal,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    future::Future,
    sync::{Arc, Weak},
    time::Duration,
};

pub const MAX_AUXILIARY_OUTPUT: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuxiliaryKind {
    Side,
    Title,
}

impl AuxiliaryKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Side => "side",
            Self::Title => "title",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuxiliaryInput {
    pub kind: AuxiliaryKind,
    pub messages: Vec<Message>,
    pub max_output_bytes: usize,
    pub timeout: Duration,
}

/// Tool-free request over the Agent's authorized public context. The deadline
/// covers fixed Prompt preparation and the original journaled side/title attempt.
#[derive(Clone, Copy, Debug)]
pub struct AuxiliaryPrompt<'a> {
    pub kind: AuxiliaryKind,
    pub prompt: &'a str,
    pub max_output_bytes: usize,
    pub timeout: Duration,
}

fn validate_limits(max_output_bytes: usize, timeout: Duration) -> Result<()> {
    if max_output_bytes == 0 || max_output_bytes > MAX_AUXILIARY_OUTPUT {
        return Err(Error::Limit(
            "auxiliary output limit must be 1..65536 bytes",
        ));
    }
    if timeout.is_zero() || timeout > Duration::from_secs(600) {
        return Err(Error::Limit("auxiliary timeout must be 1..600 seconds"));
    }
    Ok(())
}

impl AuxiliaryInput {
    pub fn validate(&self) -> Result<()> {
        validate_messages(&self.messages)?;
        validate_limits(self.max_output_bytes, self.timeout)
    }

    /// Exact admitted input anchor, before any selected Prompt projection.
    /// This is not a digest of the provider's post-Hook request bytes.
    pub fn digest(&self) -> Result<String> {
        let public = self
            .messages
            .iter()
            .map(|message| {
                (
                    message.role,
                    message.content.as_str(),
                    &message.tool_calls,
                    message.tool_call_id.as_deref(),
                    message.name.as_deref(),
                )
            })
            .collect::<Vec<_>>();
        let bytes = serde_json::to_vec(&(
            self.kind,
            public,
            self.max_output_bytes,
            self.timeout.as_millis(),
        ))
        .map_err(|_| Error::Protocol("cannot encode auxiliary input"))?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }
}

#[derive(Clone, Debug)]
pub struct AuxiliaryResult {
    pub operation_id: String,
    pub kind: AuxiliaryKind,
    pub outcome: Outcome,
    pub text: String,
    pub meta: Option<CompletionMeta>,
    pub error: Option<String>,
}

pub trait AuxiliaryJournal: Send + Sync {
    /// A live source must match the admitted foreground prompt. Implementors
    /// retain the same source fence in their atomic begin and revalidation.
    fn authorize_foreground<'a>(
        &'a self,
        _scope: &'a crate::InvocationScope,
        _turn: u64,
        _prompt: &'a str,
        _identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, ()> {
        Box::pin(async {
            Err(Error::Denied(
                "auxiliary journal has no active foreground source",
            ))
        })
    }

    /// Only an independent owner's explicit Prompt reservation may project its
    /// prepared input. A side/title purpose or an Agent binding is not that grant.
    fn admits_independent_prompt(&self) -> bool {
        false
    }
    fn authorize<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, ()>;
    fn begin<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        identity: &'a InvocationIdentity,
    ) -> JournalFuture<'a, InvocationContext>;
    /// Managed selection requires the original target and admission owner.
    fn authorize_with_harness<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        identity: &'a InvocationIdentity,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> JournalFuture<'a, ()> {
        match harness {
            None => self.authorize(input, identity),
            Some(_) => Box::pin(async {
                Err(Error::Denied(
                    "auxiliary journal does not support harness admission",
                ))
            }),
        }
    }
    /// The original intent retains custody before selected Prompt or Step Hooks.
    /// Admission does not prove a Hook or provider was invoked.
    fn begin_with_harness<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        identity: &'a InvocationIdentity,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> JournalFuture<'a, InvocationContext> {
        match harness {
            None => self.begin(input, identity),
            Some(_) => Box::pin(async {
                Err(Error::Denied(
                    "auxiliary journal does not support harness admission",
                ))
            }),
        }
    }
    /// Recheck current authority for existing work. Return the kind only if
    /// the owner matches this exact invocation to its open admission. Legacy
    /// journals retain their checks and disclose no kind. Never a Tool grant.
    fn revalidate_started<'a>(
        &'a self,
        input: &'a AuxiliaryInput,
        invocation: &'a InvocationContext,
        harness: Option<&'a HarnessExecutionScope>,
    ) -> JournalFuture<'a, Option<AuxiliaryKind>> {
        Box::pin(async move {
            self.authorize_with_harness(input, &invocation.identity, harness)
                .await?;
            Ok(None)
        })
    }
    /// Independent owner-projected State. Only consulted after begin for an
    /// explicitly reserved Prompt; delivery still passes the per-Hook fence.
    fn released_prompt_state<'a>(
        &'a self,
        _input: &AuxiliaryInput,
        _invocation: &InvocationContext,
    ) -> Result<Option<&'a str>> {
        Ok(None)
    }

    fn finish<'a>(&'a self, result: &'a AuxiliaryResult) -> JournalFuture<'a, ()>;
}

/// Which events an independent auxiliary owner admits to its native Hook chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuxiliaryHookStages {
    Steps,
    PromptAndSteps,
}

/// Default execution has no Hooks or inherited Agent context.
#[derive(Clone)]
pub struct AuxiliaryExecutor {
    extensions: Vec<Arc<dyn Extension>>,
    // Only the native suffix projects the admitted input; fixed Prompt Hooks
    // belong to context preparation. Steps use the full chain.
    selected_prompt_start: usize,
    hook_timeout: Duration,
    harness: Option<crate::harness::HarnessExecutionCapture>,
    context_journal: Option<Arc<dyn TurnJournal>>,
    owner_cancel: Option<crate::CancellationToken>,
}

#[derive(Clone, Copy)]
struct Foreground<'a> {
    journal: &'a dyn AuxiliaryJournal,
    scope: &'a crate::InvocationScope,
    turn: u64,
    prompt: &'a str,
}

#[derive(Clone, Copy)]
enum History<'a> {
    Idle(&'a crate::Conversation),
    Live(&'a Weak<crate::Conversation>),
}

impl History<'_> {
    fn messages_for(self, prompt: &str) -> Result<Vec<Message>> {
        match self {
            Self::Idle(history) => history.messages_for(prompt),
            Self::Live(history) => history
                .upgrade()
                .ok_or(Error::Conflict("foreground conversation changed"))?
                .messages_for(prompt),
        }
    }
}

enum Input<'a> {
    Prepared(&'a AuxiliaryInput),
    Prompt(History<'a>, AuxiliaryPrompt<'a>, Option<Foreground<'a>>),
}

/// A live view of the Agent's committed public conversation. The foreground
/// driver can mutate or replace history while an unused handle is retained.
pub struct LiveAuxiliaryContext {
    history: Weak<crate::Conversation>,
    scope: crate::InvocationScope,
    turn: u64,
    selected: ProviderSelection,
    executor: AuxiliaryExecutor,
}

impl LiveAuxiliaryContext {
    pub(crate) fn new(
        history: Weak<crate::Conversation>,
        scope: crate::InvocationScope,
        turn: u64,
        selected: ProviderSelection,
        executor: AuxiliaryExecutor,
    ) -> Self {
        Self {
            history,
            scope,
            turn,
            selected,
            executor,
        }
    }

    pub fn identity(&self) -> &InvocationIdentity {
        self.selected.identity()
    }

    pub fn revalidate(&self) -> Result<()> {
        if self
            .executor
            .owner_cancel
            .as_ref()
            .is_some_and(crate::CancellationToken::is_cancelled)
        {
            return Err(Error::Cancelled);
        }
        self.selected.revalidate()
    }

    /// Use an independently journaled attempt alongside the original Turn.
    /// The trusted caller supplies its admitted foreground text.
    pub async fn run(
        &self,
        foreground_prompt: &str,
        prompt: AuxiliaryPrompt<'_>,
        journal: &dyn AuxiliaryJournal,
        cancel: impl Future<Output = ()> + Send,
    ) -> Result<AuxiliaryResult> {
        self.revalidate()?;
        let foreground = Foreground {
            journal,
            scope: &self.scope,
            turn: self.turn,
            prompt: foreground_prompt,
        };
        self.executor
            .run(
                &self.selected,
                Input::Prompt(History::Live(&self.history), prompt, Some(foreground)),
                journal,
                cancel,
            )
            .await
    }
}

impl crate::Agent {
    /// Project fixed public context and run one admitted auxiliary attempt.
    /// Preparation is cancellable and has neither a durable intent nor selected Hook authority.
    pub async fn run_auxiliary(
        &self,
        selected: &ProviderSelection,
        prompt: AuxiliaryPrompt<'_>,
        journal: &dyn AuxiliaryJournal,
        cancel: impl Future<Output = ()> + Send,
    ) -> Result<AuxiliaryResult> {
        self.auxiliary_executor()?
            .run(
                selected,
                Input::Prompt(History::Idle(self.auxiliary_conversation()), prompt, None),
                journal,
                cancel,
            )
            .await
    }
}

impl Default for AuxiliaryExecutor {
    fn default() -> Self {
        Self {
            extensions: Vec::new(),
            selected_prompt_start: 0,
            hook_timeout: Duration::from_secs(15),
            harness: None,
            context_journal: None,
            owner_cancel: None,
        }
    }
}

impl AuxiliaryExecutor {
    pub fn new(extensions: Vec<Arc<dyn Extension>>, hook_timeout: Duration) -> Result<Self> {
        crate::extension::validate_extensions(&extensions)?;
        if hook_timeout.is_zero() || hook_timeout > Duration::from_secs(60) {
            return Err(Error::Limit("invalid auxiliary hook configuration"));
        }
        Ok(Self {
            selected_prompt_start: extensions.len(),
            extensions,
            hook_timeout,
            harness: None,
            context_journal: None,
            owner_cancel: None,
        })
    }

    pub(crate) fn from_harness(
        harness: &crate::harness::FrozenHarness,
        binding: &crate::AgentExecutionBinding,
        fixed_hook_count: usize,
        hook_timeout: Duration,
    ) -> Result<Self> {
        if fixed_hook_count > harness.effective_extensions.len() {
            return Err(Error::Storage("frozen auxiliary Hook prefix is incomplete"));
        }
        let mut executor = Self::new(harness.effective_extensions.clone(), hook_timeout)?;
        executor.selected_prompt_start = fixed_hook_count;
        executor.harness = Some(crate::harness::HarnessExecutionCapture::new(
            harness, binding,
        ));
        Ok(executor)
    }

    pub(crate) fn with_agent_context(
        mut self,
        journal: Option<Arc<dyn TurnJournal>>,
        owner: Option<&crate::ExecutionOwnershipScope>,
    ) -> Self {
        self.context_journal = journal;
        self.owner_cancel = owner.map(crate::ExecutionOwnershipScope::cancellation);
        self
    }

    async fn validate_context(
        &self,
        identity: &InvocationIdentity,
        foreground: Option<Foreground<'_>>,
    ) -> Result<()> {
        if let Some(foreground) = foreground {
            let journal = self.context_journal.as_ref().ok_or(Error::Denied(
                "live side context requires the original Turn journal",
            ))?;
            let pin = self.harness.as_ref().map(|h| h.scope.pin());
            journal
                .validate_admitted_context(foreground.turn, identity, foreground.prompt, pin, None)
                .await?;
        } else if let Some(journal) = &self.context_journal {
            journal.validate_context_as(identity).await?;
        }
        Ok(())
    }

    pub(crate) async fn idle_messages<C: Future<Output = ()> + Send>(
        &self,
        history: &crate::Conversation,
        selected: &ProviderSelection,
        prompt: &str,
        window: &mut crate::cancellation::ExecutionWindow<'_, C>,
    ) -> Result<Vec<Message>> {
        self.project_messages(History::Idle(history), selected, prompt, None, window)
            .await
    }

    async fn project_messages<C: Future<Output = ()> + Send>(
        &self,
        history: History<'_>,
        selected: &ProviderSelection,
        prompt: &str,
        foreground: Option<Foreground<'_>>,
        window: &mut crate::cancellation::ExecutionWindow<'_, C>,
    ) -> Result<Vec<Message>> {
        let identity = selected.identity();
        let mut delivery = crate::hooks::ProviderDelivery {
            window,
            authorize: || async {
                self.validate_context(identity, foreground).await?;
                if let Some(f) = foreground {
                    f.journal
                        .authorize_foreground(f.scope, f.turn, f.prompt, identity)
                        .await?;
                }
                Ok(None)
            },
            reader: selected.reader()?,
        };
        delivery.reader.revalidate()?;
        delivery.revalidate().await?;
        let mut messages = history.messages_for(prompt)?;
        let current = messages
            .pop()
            .ok_or(Error::Protocol("missing auxiliary user prompt"))?;
        if let Some(foreground) = foreground {
            messages.push(Message::text(current.id, Role::User, foreground.prompt));
            messages.push(Message {
                id: current.id + 1,
                ..current
            });
            crate::Conversation::check_message_budget(&messages)?;
        } else {
            if let Some(journal) = &self.context_journal {
                for block in delivery
                    .window
                    .run(async { journal.additional_context().await })
                    .await?
                {
                    block.validate(0)?;
                    messages.push(block.message(2 + messages.len() as u64));
                }
            }
            messages.push(current);
        }
        for message in &mut messages {
            message.provider_context = None;
        }
        let messages = crate::hooks::dispatch_checked(
            &self.extensions[..self.selected_prompt_start],
            HookContext::new(0, identity),
            crate::extension::HookEvent::Prompt {
                input: prompt.to_owned(),
                messages,
            },
            self.hook_timeout,
            &mut delivery,
        )
        .await?
        .prompt()?;
        validate_messages(&messages)?;
        delivery.revalidate().await?;
        delivery.window.check().await?;
        Ok(messages)
    }

    async fn authorize(
        &self,
        input: &AuxiliaryInput,
        identity: &InvocationIdentity,
        journal: &dyn AuxiliaryJournal,
        started: Option<&InvocationContext>,
        foreground: Option<Foreground<'_>>,
    ) -> Result<Option<AuxiliaryKind>> {
        self.validate_context(identity, foreground).await?;
        let harness = self.harness.as_ref().map(|h| &h.scope);
        let kind = match started {
            Some(invocation) => {
                let kind = journal
                    .revalidate_started(input, invocation, harness)
                    .await?;
                if kind.is_some_and(|kind| kind != input.kind) {
                    return Err(Error::Denied(
                        "auxiliary admission kind differs from original input",
                    ));
                }
                kind
            }
            None => {
                journal
                    .authorize_with_harness(input, identity, harness)
                    .await?;
                None
            }
        };
        Ok(kind)
    }

    /// Execute one admitted auxiliary attempt. A captured nonempty native Prompt
    /// suffix requires entirely public context ending in the original User
    /// message; its content is passed verbatim, never inferred from history.
    /// The original input/digest remain immutable at every journal fence. Prompt
    /// output is invocation-local provider context, not archived by that digest.
    /// A complete reply requires current journal authority even without Hooks.
    /// Cancellation during finish withholds delivery, not the settled attempt.
    pub async fn execute<C>(
        &self,
        selected: &ProviderSelection,
        input: &AuxiliaryInput,
        journal: &dyn AuxiliaryJournal,
        cancel: C,
    ) -> Result<AuxiliaryResult>
    where
        C: Future<Output = ()> + Send,
    {
        self.run(selected, Input::Prepared(input), journal, cancel)
            .await
    }

    async fn run(
        &self,
        selected: &ProviderSelection,
        source: Input<'_>,
        journal: &dyn AuxiliaryJournal,
        cancel: impl Future<Output = ()> + Send,
    ) -> Result<AuxiliaryResult> {
        self.run_with_hooks(
            selected,
            source,
            journal,
            cancel,
            &self.extensions,
            self.selected_prompt_start,
        )
        .await
    }

    /// A trusted host borrows its exact admitted Hook slice. No Agent context,
    /// fixed prefix, parent journal, or per-attempt handle copies. Prompt delivery
    /// additionally requires the journal to confirm the started purpose.
    pub async fn execute_with_trusted_hooks(
        hooks: &[Arc<dyn Extension>],
        stages: AuxiliaryHookStages,
        selected: &ProviderSelection,
        input: &AuxiliaryInput,
        journal: &dyn AuxiliaryJournal,
        cancel: impl Future<Output = ()> + Send,
    ) -> Result<AuxiliaryResult> {
        if stages == AuxiliaryHookStages::PromptAndSteps && !journal.admits_independent_prompt() {
            return Err(Error::Denied(
                "auxiliary journal has no independent Prompt reservation",
            ));
        }
        crate::extension::validate_extensions(hooks)?;
        let fixed = match stages {
            AuxiliaryHookStages::Steps => hooks.len(),
            AuxiliaryHookStages::PromptAndSteps => 0,
        };
        Self::default()
            .run_with_hooks(
                selected,
                Input::Prepared(input),
                journal,
                cancel,
                hooks,
                fixed,
            )
            .await
    }

    async fn run_with_hooks(
        &self,
        selected: &ProviderSelection,
        source: Input<'_>,
        journal: &dyn AuxiliaryJournal,
        cancel: impl Future<Output = ()> + Send,
        hooks: &[Arc<dyn Extension>],
        fixed: usize,
    ) -> Result<AuxiliaryResult> {
        let (bytes, timeout, foreground) = match &source {
            Input::Prepared(input) => (input.max_output_bytes, input.timeout, None),
            Input::Prompt(_, request, foreground) => {
                (request.max_output_bytes, request.timeout, *foreground)
            }
        };
        validate_limits(bytes, timeout)?;
        let deadline = tokio::time::Instant::now() + timeout;
        let owner_cancel = self
            .owner_cancel
            .as_ref()
            .map(crate::CancellationToken::cancelled);
        tokio::pin!(cancel, owner_cancel);
        let cancel = crate::cancellation::cancelled_with(
            cancel.as_mut(),
            owner_cancel.as_mut().as_pin_mut(),
        );
        let timer = tokio::time::sleep_until(deadline);
        tokio::pin!(cancel, timer);
        let mut window = crate::cancellation::ExecutionWindow {
            cancel,
            timer: Some(timer),
        };
        let projected;
        let input = match source {
            Input::Prepared(input) => input,
            Input::Prompt(history, request, _) => {
                projected = AuxiliaryInput {
                    kind: request.kind,
                    messages: self
                        .project_messages(
                            history,
                            selected,
                            request.prompt,
                            foreground,
                            &mut window,
                        )
                        .await?,
                    max_output_bytes: bytes,
                    timeout,
                };
                &projected
            }
        };
        validate_messages(&input.messages)?;
        let digest = input.digest()?;
        let harness = self.harness.as_ref().map(|h| &h.scope);
        let context = HookContext::new(0, selected.identity());
        let kind = match input.kind {
            AuxiliaryKind::Side => crate::extension::DecisionKind::Side,
            AuxiliaryKind::Title => crate::extension::DecisionKind::Title,
        };
        let mut selection_reader = selected.reader()?;
        let mut sink_reader = selected.reader()?;
        selection_reader.revalidate()?;
        let prepare = async {
            self.authorize(input, selected.identity(), journal, None, foreground)
                .await?;
            selection_reader.revalidate()?;
            self.authorize(input, selected.identity(), journal, None, foreground)
                .await?;
            Ok::<(), Error>(())
        };
        window.run(prepare).await?;
        window.check().await?;
        // Once begin() is entered, never race/destroy that future: it may be
        // committing provider-dispatch intent. Cancellation applies only after
        // begin has returned a durable invocation context.
        let invocation = journal
            .begin_with_harness(input, selected.identity(), harness)
            .await?;
        let mut delivery = crate::hooks::ProviderDelivery {
            window: &mut window,
            authorize: || async {
                let kind = self
                    .authorize(
                        input,
                        &invocation.identity,
                        journal,
                        Some(&invocation),
                        foreground,
                    )
                    .await?;
                if harness.is_none() && fixed < hooks.len() && kind.is_none() {
                    return Err(Error::Denied(
                        "independent Prompt requires an exact started auxiliary purpose",
                    ));
                }
                Ok(kind)
            },
            reader: selection_reader,
        };
        let mut text = String::new();
        let mut sink_fault = None;
        let reply = {
            let mut sink = |fragment: &str| -> Result<()> {
                if sink_fault.is_some() {
                    return Err(Error::Protocol("auxiliary stream already rejected"));
                }
                let accepted = sink_reader.revalidate().and_then(|()| {
                    if text.len().saturating_add(fragment.len()) > input.max_output_bytes {
                        return Err(Error::Limit(
                            "auxiliary output exceeded its complete-candidate budget",
                        ));
                    }
                    Ok(())
                });
                if let Err(error) = accepted {
                    sink_fault = Some(error);
                    return Err(Error::Protocol("auxiliary stream callback rejected"));
                }
                text.push_str(fragment);
                Ok(())
            };
            async {
                delivery.window.check().await?;
                delivery.reader.revalidate()?;
                match &invocation.purpose {
                    InvocationPurpose::Auxiliary {
                        input_sha256,
                        auxiliary_kind,
                        ..
                    } if input_sha256 == &digest
                        && auxiliary_kind == input.kind.label()
                        && &invocation.identity == selected.identity()
                        && invocation.ordinal > 0 => {}
                    _ => {
                        return Err(Error::Protocol(
                            "journal supplied a mismatched auxiliary invocation",
                        ))
                    }
                }
                if let Some(harness) = harness {
                    let binding = harness.binding();
                    if invocation.turn_id != 0
                        || invocation.ordinal != 1
                        || !invocation.scope.as_ref().is_some_and(|scope| {
                            scope.session_id == binding.session_id()
                                && scope.branch_id == binding.branch_id()
                        })
                    {
                        return Err(Error::Denied(
                            "auxiliary invocation differs from captured Agent",
                        ));
                    }
                }
                let prompt_hooks = &hooks[fixed..];
                let projected_messages = if prompt_hooks.is_empty() {
                    None
                } else {
                    if input
                        .messages
                        .iter()
                        .any(|message| message.provider_context.is_some())
                    {
                        return Err(Error::Denied(
                            "selected auxiliary Prompt requires public context",
                        ));
                    }
                    let prompt = input
                        .messages
                        .last()
                        .filter(|message| message.role == Role::User)
                        .ok_or(Error::Protocol(
                            "selected auxiliary Prompt requires a final User message",
                        ))?;
                    let mut prompt_context = context;
                    if harness.is_none() {
                        prompt_context.released_state_text =
                            journal.released_prompt_state(input, &invocation)?;
                    }
                    let messages = crate::hooks::dispatch_checked(
                        prompt_hooks,
                        prompt_context,
                        crate::extension::HookEvent::Prompt {
                            input: prompt.content.clone(),
                            messages: input.messages.clone(),
                        },
                        self.hook_timeout,
                        &mut delivery,
                    )
                    .await?
                    .prompt()?;
                    validate_messages(&messages)?;
                    Some(messages)
                };
                delivery
                    .decision_step(
                        hooks,
                        context,
                        self.hook_timeout,
                        kind,
                        crate::DecisionPhase::Before,
                        || Ok(digest),
                    )
                    .await?;
                delivery
                    .window
                    .run(async {
                        selected
                            .provider()
                            .invoke(
                                &invocation,
                                projected_messages.as_deref().unwrap_or(&input.messages),
                                &selected.identity().model,
                                &[],
                                &mut sink,
                            )
                            .await
                    })
                    .await
            }
            .await
        };

        let rejected_meta = reply.as_ref().ok().map(|reply| reply.meta.clone());
        let mut result = if let Some(error) = sink_fault {
            AuxiliaryResult {
                operation_id: operation_id(&invocation)?,
                kind: input.kind,
                outcome: Outcome::Failed,
                text: String::new(),
                meta: rejected_meta,
                error: Some(error.to_string()),
            }
        } else {
            match reply {
                Ok(reply)
                    if reply.meta.complete()
                        && reply.tool_calls.is_empty()
                        && !text.trim().is_empty() =>
                {
                    AuxiliaryResult {
                        operation_id: operation_id(&invocation)?,
                        kind: input.kind,
                        outcome: Outcome::Completed,
                        text,
                        meta: Some(reply.meta),
                        error: None,
                    }
                }
                Ok(reply) => AuxiliaryResult {
                    operation_id: operation_id(&invocation)?,
                    kind: input.kind,
                    outcome: Outcome::Incomplete,
                    text: String::new(),
                    meta: Some(reply.meta),
                    error: Some(
                        "auxiliary inference did not finish as a nonempty tool-free answer".into(),
                    ),
                },
                Err(error) => AuxiliaryResult {
                    operation_id: operation_id(&invocation)?,
                    kind: input.kind,
                    outcome: if matches!(error, Error::Cancelled) {
                        Outcome::Cancelled
                    } else {
                        Outcome::Failed
                    },
                    text: String::new(),
                    meta: None,
                    error: Some(error.to_string()),
                },
            }
        };
        if result.outcome == Outcome::Completed {
            let gate = async {
                input.validate()?;
                delivery
                    .decision_step(
                        hooks,
                        context,
                        self.hook_timeout,
                        kind,
                        crate::DecisionPhase::After,
                        || Ok(result.text.clone()),
                    )
                    .await
            }
            .await;
            if let Err(error) = gate {
                result.text.clear();
                result.outcome = if matches!(error, Error::Cancelled) {
                    Outcome::Cancelled
                } else {
                    Outcome::Failed
                };
                result.error = Some(error.to_string());
            }
        }
        // Settlement is deliberately not raced with UI cancellation.
        journal.finish(&result).await?;
        if result.outcome == Outcome::Completed {
            if foreground.is_some() {
                delivery
                    .window
                    .run(self.validate_context(selected.identity(), foreground))
                    .await?;
                delivery.reader.revalidate()?;
            }
            delivery.window.check().await?;
        }
        Ok(result)
    }
}

fn operation_id(invocation: &InvocationContext) -> Result<String> {
    match &invocation.purpose {
        InvocationPurpose::Auxiliary { operation_id, .. } => Ok(operation_id.clone()),
        _ => Err(Error::Protocol("auxiliary invocation has wrong purpose")),
    }
}
