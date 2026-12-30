//! Object-safe, transport-independent generation boundary.
#[cfg(feature = "prompt-image")]
mod input;
pub mod target;
#[cfg(feature = "prompt-image")]
pub use input::PromptPart;

use crate::{
    tool::{ToolCall, ToolSpec},
    CompletionMeta, Error, Message, Result,
};
use serde::{Deserialize, Serialize};
use std::{future::Future, pin::Pin};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ModelReply {
    pub meta: CompletionMeta,
    pub tool_calls: Vec<ToolCall>,
    #[serde(skip)]
    pub provider_context: Option<String>,
}
impl core::fmt::Debug for ModelReply {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ModelReply")
            .field("meta", &self.meta)
            .field("tool_calls", &self.tool_calls)
            .finish_non_exhaustive()
    }
}

/// Caller-owned options for a single admitted Turn. Auxiliary calls and later Turns
/// keep their own independent input and output contracts.
#[derive(Debug, Default, Clone)]
pub struct TurnOptions {
    /// Provider-owned generation settings. Never journaled or forwarded as wire JSON.
    pub generation: Option<std::sync::Arc<dyn std::any::Any + Send + Sync>>,
    #[cfg(feature = "structured-output")]
    pub output_schema: Option<crate::OutputSchema>,
    #[cfg(feature = "prompt-image")]
    pub image: Option<aw_tools::media::PromptImage>,
    /// Explicit parts in caller order. A nonempty ordinary prompt precedes them.
    /// Use either these parts or the legacy single PNG field.
    #[cfg(feature = "prompt-image")]
    pub parts: Vec<PromptPart>,
}

impl TurnOptions {
    pub fn with_generation<T: Send + Sync + 'static>(mut self, settings: T) -> Self {
        self.generation = Some(std::sync::Arc::new(settings));
        self
    }

    pub fn generation<T: 'static>(&self) -> Result<Option<&T>> {
        self.generation
            .as_deref()
            .map(|settings| {
                settings.downcast_ref().ok_or(Error::Unavailable(
                    "generation settings do not match the selected provider",
                ))
            })
            .transpose()
    }

    pub fn output_schema(&self) -> Option<&serde_json::Value> {
        #[cfg(feature = "structured-output")]
        return self.output_schema.as_ref().map(crate::OutputSchema::schema);
        #[cfg(not(feature = "structured-output"))]
        None
    }

    pub fn has_image(&self) -> bool {
        #[cfg(feature = "prompt-image")]
        {
            self.image.is_some()
                || self
                    .media()
                    .any(|media| media.mime_type().starts_with("image/"))
        }
        #[cfg(not(feature = "prompt-image"))]
        {
            false
        }
    }

    pub fn has_input_parts(&self) -> bool {
        #[cfg(feature = "prompt-image")]
        return self.image.is_some() || !self.parts.is_empty();
        #[cfg(not(feature = "prompt-image"))]
        false
    }

    /// Check local input budgets before admitting or encoding a caller's parts.
    pub fn validate_input_parts(&self) -> Result<()> {
        #[cfg(feature = "prompt-image")]
        self.check_parts("")?;
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.generation.is_none() && !self.has_input_parts() && self.output_schema().is_none()
    }
}

/// Secret-free, per-model-round identity supplied by the actual journaled loop.
/// Session-scoped delegation refuses calls made through unscoped legacy helpers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvocationScope {
    pub session_id: String,
    pub branch_id: String,
}
/// Synchronous host lifecycle hook for replacing the authenticated invocation
/// scope. Implementations may refuse a replacement while old-scope external
/// work is still settling. This is a coordination hook, never an authority
/// source and never a place to synthesize a Session from model input.
pub trait InvocationScopeLifecycle: Send + Sync {
    fn replace_scope(
        &self,
        previous: Option<&InvocationScope>,
        next: Option<&InvocationScope>,
    ) -> Result<()>;
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvocationContext {
    #[serde(default)]
    pub purpose: crate::InvocationPurpose,
    pub scope: Option<InvocationScope>,
    pub turn_id: u64,
    pub ordinal: u32,
    pub identity: crate::InvocationIdentity,
}
/// A trusted adapter declares a specific nonlocal account/executor binding.
/// This is a host contract, not cryptographic attestation of arbitrary Rust code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelegatedBinding {
    pub account_id: String,
    pub executor_id: String,
}

pub type ModelFuture<'a> = Pin<Box<dyn Future<Output = Result<ModelReply>> + Send + 'a>>;

pub type DeltaSink<'a> = dyn FnMut(&str) -> Result<()> + Send + 'a;
pub type CompletionFuture<'a> = Pin<Box<dyn Future<Output = Result<CompletionMeta>> + Send + 'a>>;

/// Native journal identity, not a journal handle or durable authority.
pub struct JournalBinding(std::sync::Weak<dyn crate::TurnJournal>);

impl JournalBinding {
    pub(crate) fn new(journal: &std::sync::Arc<dyn crate::TurnJournal>) -> Self {
        Self(std::sync::Arc::downgrade(journal))
    }

    pub fn same_journal(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

/// Borrowed evidence from the running Agent. A serialized InvocationContext
/// alone cannot authorize retrieval of a native private continuation.
pub struct AdmittedInvocation<'a> {
    pub(crate) context: &'a InvocationContext,
    pub(crate) selected: &'a crate::ProviderSelection,
    pub(crate) agent: &'a crate::Agent,
    pub(crate) window: Option<&'a dyn crate::compaction::live::Window>,
    pub(crate) retry_disclosure: Option<&'a crate::agent::RetryDisclosure<'a>>,
}

impl<'a> AdmittedInvocation<'a> {
    /// Recheck after asynchronous setup and before sending the request.
    pub fn revalidate(&self) -> Result<()> {
        self.selected.revalidate()?;
        self.agent.compaction_window(self.selected)?;
        // A menu grant does not transfer a window if the same journal
        // changes branches during intent recording or transport setup.
        if self.window.is_some()
            && (self.context.scope.is_none() || self.agent.journal_scope()? != self.context.scope)
        {
            return Err(Error::Denied("private window journal scope changed"));
        }
        if let Some(disclosure) = self.retry_disclosure {
            disclosure.revalidate()?;
        }
        Ok(())
    }

    pub fn compaction_window(&self) -> Option<&'a dyn crate::compaction::live::Window> {
        self.window
    }

    pub fn context(&self) -> &'a InvocationContext {
        self.context
    }

    pub fn matches(
        &self,
        selection: &crate::ProviderSelection,
        binding: &JournalBinding,
        owner: Option<&str>,
    ) -> bool {
        self.selected.same_selection(selection)
            && self.agent.journal_owner_incarnation() == owner
            && self
                .agent
                .journal_binding()
                .is_some_and(|b| binding.same_journal(&b))
    }
}

/// Additional restrictions on projected tool input, never a tool grant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolInputLimit {
    #[default]
    Unrestricted,
    HistoryOnly,
    NoTools,
}

impl ToolInputLimit {
    pub fn accepts(self, messages: &[Message], tools: &[ToolSpec]) -> bool {
        match self {
            Self::Unrestricted => true,
            Self::HistoryOnly => tools.is_empty(),
            Self::NoTools => {
                tools.is_empty()
                    && !messages
                        .iter()
                        .any(|m| m.role == crate::Role::Tool || !m.tool_calls.is_empty())
            }
        }
    }
}

/// Presence check only. The adapter still verifies each continuation's binding.
pub fn missing_tool_continuation(messages: &[Message], tools: &[ToolSpec]) -> bool {
    (!tools.is_empty() || messages.iter().any(|m| !m.tool_calls.is_empty()))
        && messages
            .iter()
            .any(|m| m.role == crate::Role::Assistant && m.provider_context.is_none())
}

/// A provider emits visible text only and returns explicit completion metadata.
/// Implementations must observe callback errors, bound parsing/output buffering,
/// and be cancellation-safe when their future is dropped. Dropping does not
/// guarantee that a remote vendor stops computing or billing.
pub trait Provider: Send + Sync {
    /// Effect-free commitment to the exact credential-free stock request for
    /// `model` and `messages`: no tools, private window or Turn options
    /// ([`TurnOptions::is_empty`]). Bind the destination and effective request
    /// settings, not local message IDs. Never resolve credentials, perform I/O,
    /// invoke inference or retain request bodies. Return `None` unless the
    /// adapter can reproduce that exact projection without effects.
    fn retry_projection(&self, _model: &str, _messages: &[crate::Message]) -> Option<[u8; 32]> {
        None
    }

    /// Effect-free commitment to the exact stock POST for a Tool round, under
    /// the same no-I/O and no-retention contract as [`Provider::retry_projection`].
    /// Supply the original visible messages and ordered declarations, never a
    /// transcript stripped of private state. The caller must exclude windows and
    /// nonempty Turn options (including media), and bind typed Tool effects and
    /// grants separately. Return `None` for any uncertain continuation.
    fn round_retry_projection(
        &self,
        _model: &str,
        _messages: &[crate::Message],
        _tools: &[crate::ToolSpec],
    ) -> Option<[u8; 32]> {
        None
    }

    /// Prepare a private, Session-owned window offline, never an effect.
    fn open_compaction(
        self: std::sync::Arc<Self>,
        _config: &(dyn std::any::Any + Send + Sync),
        _source: crate::compaction::live::WindowSource,
    ) -> Result<Box<dyn crate::compaction::live::Window>> {
        Err(Error::Unavailable(
            "provider does not support this compaction method",
        ))
    }

    /// Explicit, local metadata read for one configured model. Never probe,
    /// invoke, load a model or create a continuation here. `None` means the
    /// optional facts are not supported, not that usage or elapsed time is zero.
    fn recorded_inference(&self, _model: &str) -> Result<Option<target::ModelFacts>> {
        Ok(None)
    }

    fn delegated_binding(&self) -> Option<DelegatedBinding> {
        None
    }
    /// Default preserves existing local providers. Delegated transports require
    /// this identity-aware path, not stream() with inferred/global user settings.
    fn invoke<'a>(
        &'a self,
        _context: &'a InvocationContext,
        messages: &'a [Message],
        model: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        self.stream_tools(messages, model, tools, sink)
    }

    /// Providers must explicitly opt into model-specific generation controls.
    fn validate_model_options(&self, _model: &str, options: &TurnOptions) -> Result<()> {
        if options.generation.is_some() {
            return Err(Error::Unavailable(
                "provider does not support generation overrides",
            ));
        }
        self.validate_turn_options(options)
    }

    /// Validate generation-bearing options and optionally return this Turn's
    /// effective model facts. Returned facts replace recorded_inference for
    /// media and tool checks and must include all local and selected limits.
    fn validate_model_request(
        &self,
        model: &str,
        options: &TurnOptions,
    ) -> Result<Option<target::ModelFacts>> {
        self.validate_model_options(model, options)?;
        Ok(None)
    }

    /// Additional input limits for the validated request. Local only;
    /// the adapter does not receive messages or the Actor's tools here.
    fn request_tool_limit(
        &self,
        _options: &TurnOptions,
        _facts: &target::ModelFacts,
    ) -> ToolInputLimit {
        ToolInputLimit::Unrestricted
    }

    /// Preflight without credentials, network or inference.
    fn validate_turn_options(&self, options: &TurnOptions) -> Result<()> {
        if options.is_empty() {
            Ok(())
        } else {
            Err(Error::Unavailable(
                "selected provider does not support the requested Turn options",
            ))
        }
    }

    fn invoke_with_options<'a>(
        &'a self,
        context: &'a InvocationContext,
        messages: &'a [Message],
        model: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
        options: &'a TurnOptions,
    ) -> ModelFuture<'a> {
        if !options.is_empty() {
            return Box::pin(async {
                Err(Error::Unavailable(
                    "provider cannot dispatch these Turn options",
                ))
            });
        }
        self.invoke(context, messages, model, tools, sink)
    }

    /// Original Agent dispatch only. Adapters without native private state
    /// retain their existing invocation path, including remote transports.
    fn invoke_admitted<'a>(
        &'a self,
        invocation: AdmittedInvocation<'a>,
        messages: &'a [Message],
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
        options: &'a TurnOptions,
    ) -> ModelFuture<'a> {
        let context = invocation.context();
        self.invoke_with_options(
            context,
            messages,
            &context.identity.model,
            tools,
            sink,
            options,
        )
    }

    /// Opt-in protocol capability, not a claim that every configured model supports tools.
    fn supports_tools(&self) -> bool {
        false
    }
    fn stream_tools<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        tools: &'a [ToolSpec],
        sink: &'a mut DeltaSink<'_>,
    ) -> ModelFuture<'a> {
        Box::pin(async move {
            if !tools.is_empty() {
                return Err(Error::Protocol(
                    "provider does not implement the tool-call protocol",
                ));
            }
            Ok(ModelReply {
                meta: self.stream(messages, model, sink).await?,
                tool_calls: Vec::new(),
                provider_context: None,
            })
        })
    }

    fn stream<'a>(
        &'a self,
        messages: &'a [Message],
        model: &'a str,
        sink: &'a mut DeltaSink<'_>,
    ) -> CompletionFuture<'a>;
}

impl dyn Provider + '_ {
    /// A protocol implementation is necessary, but an explicit model refusal
    /// still wins. Unknown keeps the protocol's existing behavior.
    pub fn model_supports_tools(&self, model: &str) -> Result<bool> {
        self.model_supports_tools_checked(model, || Ok(()))
    }

    pub(crate) fn model_supports_tools_checked(
        &self,
        model: &str,
        before_metadata: impl FnOnce() -> Result<()>,
    ) -> Result<bool> {
        if !self.supports_tools() {
            return Ok(false);
        }
        before_metadata()?;
        self.model_allows_tool_history(model)
    }

    /// Recorded exclusion only. Retaining past calls does not require
    /// protocol support for new declarations or guarantee replay.
    pub fn model_allows_tool_history(&self, model: &str) -> Result<bool> {
        Ok(!self
            .recorded_inference(model)?
            .is_some_and(|facts| facts.supports_tools == Some(false)))
    }
}
