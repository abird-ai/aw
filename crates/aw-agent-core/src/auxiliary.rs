//! Tool-free auxiliary inference for side questions and generated metadata.
use crate::{
    validate_messages, CompletionMeta, Error, Extension, HarnessExecutionScope, HookContext,
    InvocationContext, InvocationIdentity, InvocationPurpose, JournalFuture, Message, Outcome,
    ProviderSelection, Result, Role, TurnJournal,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{future::Future, sync::Arc, time::Duration};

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

impl AuxiliaryInput {
    pub fn validate(&self) -> Result<()> {
        validate_messages(&self.messages)?;
        if self.max_output_bytes == 0 || self.max_output_bytes > MAX_AUXILIARY_OUTPUT {
            return Err(Error::Limit(
                "auxiliary output limit must be 1..65536 bytes",
            ));
        }
        if self.timeout.is_zero() || self.timeout > Duration::from_secs(600) {
            return Err(Error::Limit("auxiliary timeout must be 1..600 seconds"));
        }
        Ok(())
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
    fn finish<'a>(&'a self, result: &'a AuxiliaryResult) -> JournalFuture<'a, ()>;
}

/// Default execution has no Hooks or inherited Agent context.
#[derive(Clone)]
pub struct AuxiliaryExecutor {
    extensions: Vec<Arc<dyn Extension>>,
    // Fixed Prompt Hooks already ran in Agent::auxiliary_messages. Only this
    // captured native suffix projects the admitted input; Steps use the full chain.
    selected_prompt_start: usize,
    hook_timeout: Duration,
    harness: Option<crate::harness::HarnessExecutionCapture>,
    context_journal: Option<Arc<dyn TurnJournal>>,
    owner_cancel: Option<crate::CancellationToken>,
}

struct AdmittedDelivery<'a> {
    executor: &'a AuxiliaryExecutor,
    input: &'a AuxiliaryInput,
    invocation: &'a InvocationContext,
    journal: &'a dyn AuxiliaryJournal,
    reader: crate::SelectionReader,
}

impl AdmittedDelivery<'_> {
    async fn revalidate(&mut self) -> Result<Option<AuxiliaryKind>> {
        let kind = self
            .executor
            .authorize(
                self.input,
                &self.invocation.identity,
                self.journal,
                Some(self.invocation),
            )
            .await?;
        self.reader.revalidate()?;
        Ok(kind)
    }
}

impl crate::hooks::HookAdmission for &mut AdmittedDelivery<'_> {
    async fn context<'a>(
        &mut self,
        mut ctx: HookContext<'a>,
        stage: crate::HookStage,
    ) -> Result<HookContext<'a>> {
        let kind = self.revalidate().await?;
        if stage == crate::HookStage::Prompt {
            ctx.auxiliary_kind = kind;
        }
        Ok(ctx)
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

    fn check_owner(&self) -> Result<()> {
        if self
            .owner_cancel
            .as_ref()
            .is_some_and(crate::CancellationToken::is_cancelled)
        {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }

    async fn authorize(
        &self,
        input: &AuxiliaryInput,
        identity: &InvocationIdentity,
        journal: &dyn AuxiliaryJournal,
        started: Option<&InvocationContext>,
    ) -> Result<Option<AuxiliaryKind>> {
        if let Some(source) = &self.context_journal {
            source.validate_context_as(identity).await?;
        }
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
        // A synchronous Hook or journal callback may cancel while the reply
        // branch is running, before the outer select can poll the signal again.
        self.check_owner()?;
        Ok(kind)
    }

    /// Execute one admitted auxiliary attempt. A captured nonempty native Prompt
    /// suffix requires entirely public context ending in the original User
    /// message; its content is passed verbatim, never inferred from history.
    /// The original input/digest remain immutable at every journal fence. Prompt
    /// output is invocation-local provider context, not archived by that digest.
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
        input.validate()?;
        let digest = input.digest()?;
        let harness = self.harness.as_ref().map(|h| &h.scope);
        let configured =
            harness.is_some() || self.context_journal.is_some() || !self.extensions.is_empty();
        let context = HookContext::new(0, selected.identity());
        let kind = match input.kind {
            AuxiliaryKind::Side => crate::extension::DecisionKind::Side,
            AuxiliaryKind::Title => crate::extension::DecisionKind::Title,
        };
        let mut selection_reader = selected.reader()?;
        let mut sink_reader = selected.reader()?;
        selection_reader.revalidate()?;
        let deadline = tokio::time::Instant::now() + input.timeout;
        let owner_cancel = self
            .owner_cancel
            .as_ref()
            .map(crate::CancellationToken::cancelled);
        tokio::pin!(cancel, owner_cancel);
        let cancel = crate::cancellation::cancelled_with(
            cancel.as_mut(),
            owner_cancel.as_mut().as_pin_mut(),
        );
        tokio::pin!(cancel);
        let prepare = async {
            self.authorize(input, selected.identity(), journal, None)
                .await?;
            selection_reader.revalidate()?;
            self.authorize(input, selected.identity(), journal, None)
                .await?;
            Ok::<(), Error>(())
        };
        tokio::select! {
            biased;
            _ = &mut cancel => return Err(Error::Cancelled),
            _ = tokio::time::sleep_until(deadline) => return Err(Error::Timeout),
            result = prepare => result?,
        }
        // Once begin() is entered, never race/destroy that future: it may be
        // committing provider-dispatch intent. Cancellation applies only after
        // begin has returned a durable invocation context.
        let invocation = journal
            .begin_with_harness(input, selected.identity(), harness)
            .await?;
        let mut delivery = AdmittedDelivery {
            executor: self,
            input,
            invocation: &invocation,
            journal,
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
            tokio::select! {
                biased;
                _ = &mut cancel => Err(Error::Cancelled),
                _ = tokio::time::sleep_until(deadline) => Err(Error::Timeout),
                reply = async {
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
                        if invocation.turn_id != 0 || invocation.ordinal != 1
                            || !invocation.scope.as_ref().is_some_and(|scope|
                                scope.session_id == binding.session_id() && scope.branch_id == binding.branch_id())
                        {
                            return Err(Error::Denied("auxiliary invocation differs from captured Agent"));
                        }
                    }
                    let prompt_hooks = &self.extensions[self.selected_prompt_start..];
                    let projected_messages = if prompt_hooks.is_empty() {
                        None
                    } else {
                        if input.messages.iter().any(|message| message.provider_context.is_some()) {
                            return Err(Error::Denied(
                                "selected auxiliary Prompt requires public context",
                            ));
                        }
                        let prompt = input.messages.last()
                            .filter(|message| message.role == Role::User)
                            .ok_or(Error::Protocol(
                                "selected auxiliary Prompt requires a final User message",
                            ))?;
                        let messages = crate::hooks::dispatch_admitted(
                            prompt_hooks,
                            context,
                            crate::extension::HookEvent::Prompt {
                                input: prompt.content.clone(),
                                messages: input.messages.clone(),
                            },
                            self.hook_timeout,
                            &mut delivery,
                        ).await?.prompt()?;
                        validate_messages(&messages)?;
                        Some(messages)
                    };
                    if configured {
                        crate::hooks::dispatch_admitted(
                            &self.extensions,
                            context,
                            crate::extension::HookEvent::Step {
                                kind,
                                phase: crate::extension::DecisionPhase::Before,
                                evidence: digest.clone(),
                            },
                            self.hook_timeout,
                            &mut delivery,
                        ).await?;
                    }
                    delivery.revalidate().await?;
                    selected.provider().invoke(
                        &invocation,
                        projected_messages.as_deref().unwrap_or(&input.messages),
                        &selected.identity().model,
                        &[],
                        &mut sink,
                    ).await
                } => reply,
            }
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
            let gate = if configured {
                let validate = async {
                    delivery.reader.revalidate()?;
                    input.validate()?;
                    crate::hooks::dispatch_admitted(
                        &self.extensions,
                        context,
                        crate::extension::HookEvent::Step {
                            kind,
                            phase: crate::extension::DecisionPhase::After,
                            evidence: result.text.clone(),
                        },
                        self.hook_timeout,
                        &mut delivery,
                    )
                    .await?;
                    delivery.revalidate().await?;
                    Ok::<(), Error>(())
                };
                tokio::select! {
                    biased;
                    _ = &mut cancel => Err(Error::Cancelled),
                    _ = tokio::time::sleep_until(deadline) => Err(Error::Timeout),
                    result = validate => result,
                }
            } else {
                self.check_owner()
                    .and_then(|()| delivery.reader.revalidate())
                    .and_then(|()| input.validate())
            };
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
        Ok(result)
    }
}

fn operation_id(invocation: &InvocationContext) -> Result<String> {
    match &invocation.purpose {
        InvocationPurpose::Auxiliary { operation_id, .. } => Ok(operation_id.clone()),
        _ => Err(Error::Protocol("auxiliary invocation has wrong purpose")),
    }
}
