//! Object-safe, transport-independent generation boundary.
#[cfg(feature = "prompt-image")]
mod input;
pub mod target;
#[cfg(feature = "prompt-image")]
pub use input::PromptPart;

use crate::{tool::ToolSpec, Error, Message, Result};
use serde::{Deserialize, Serialize};
use std::{future::Future, pin::Pin};

mod call;
mod reply;
pub use call::{InputDescriptor, ModelCall, ModelIntent, ModelRequest, RequestSupport, RetryKind};
pub use reply::{CallBatch, Finish, ModelReply};

/// An opaque provider-owned value. Only adapters define conversions;
/// the receiving provider must check the concrete type before admission.
#[derive(Clone)]
pub struct GenerationSettings(std::sync::Arc<dyn std::any::Any + Send + Sync>);

impl GenerationSettings {
    pub fn new<T: Send + Sync + 'static>(value: T) -> Self {
        Self(std::sync::Arc::new(value))
    }
}

impl core::fmt::Debug for GenerationSettings {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("GenerationSettings(..)")
    }
}

/// Caller-owned options for a single admitted Turn. Auxiliary calls and later Turns
/// keep their own independent input and output contracts.
#[derive(Debug, Default, Clone)]
pub struct TurnOptions {
    /// Requested final content. Ordinary providers and hosts support text only.
    pub output: crate::OutputSpec,
    /// Provider-owned generation settings. Never journaled or forwarded as wire JSON.
    pub generation: Option<GenerationSettings>,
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
        self.generation = Some(GenerationSettings::new(settings));
        self
    }

    pub fn generation<T: 'static>(&self) -> Result<Option<&T>> {
        self.generation
            .as_ref()
            .map(|settings| {
                settings.0.downcast_ref().ok_or(Error::Unavailable(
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
        self.output.validate()?;
        if !self.output.is_text() && self.output_schema().is_some() {
            return Err(Error::Unavailable("structured output requires text only"));
        }
        #[cfg(feature = "prompt-image")]
        self.check_parts("")?;
        Ok(())
    }

    pub(crate) fn is_live(&self) -> bool {
        #[cfg(feature = "realtime")]
        return self
            .generation::<crate::realtime::Timeline>()
            .is_ok_and(|v| v.is_some());
        #[cfg(not(feature = "realtime"))]
        false
    }

    pub fn is_empty(&self) -> bool {
        self.output.is_text()
            && self.generation.is_none()
            && !self.has_input_parts()
            && self.output_schema().is_none()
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
    pub(crate) exchange: Option<(
        &'a crate::agent::exchange::Cursor<'a>,
        Option<&'a crate::journal::ExchangeBinding>,
    )>,
    #[cfg(feature = "realtime")]
    pub(crate) timeline: Option<&'a crate::realtime::Timeline>,
    pub(crate) tool_disclosure: Option<&'a crate::agent::ToolDisclosure<'a>>,
}

impl<'a> AdmittedInvocation<'a> {
    /// Recheck after asynchronous setup and before sending the request.
    pub fn revalidate(&self) -> Result<()> {
        self.selected.revalidate()?;
        self.agent.check_ancestry()?;
        #[cfg(feature = "realtime")]
        if let Some(timeline) = self.timeline {
            timeline.check(self.selected)?;
        }
        self.agent.compaction_window(self.selected)?;
        if let Some(binding) = &self.agent.request_journal {
            binding.check(self.context)?;
        }
        // A menu grant does not transfer a window if the same journal
        // changes branches during intent recording or transport setup.
        if self.window.is_some()
            && (self.context.scope.is_none() || self.agent.journal_scope()? != self.context.scope)
        {
            return Err(Error::Denied("private window journal scope changed"));
        }
        if let Some((cursor, binding)) = self.exchange {
            cursor.validate_dispatch(self.agent, self.context, binding)?;
        }
        if let Some(disclosure) = self.tool_disclosure {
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

/// Object-safe, transport-independent finite generation. A dropped future
/// does not prove that the vendor stopped computing or billing.
pub trait Provider: Send + Sync {
    /// Local only. No prompt disclosure, credentials, network or inference.
    fn preflight(&self, intent: ModelIntent<'_>) -> Result<RequestSupport> {
        intent.text(false)
    }

    /// Offline only. An explicit commitment to preserve synchronized
    /// tracks and the exact part mapping supplied at invocation.
    #[cfg(feature = "realtime")]
    fn preflight_capture(
        &self,
        _model: &str,
        _tracks: &[crate::realtime::Track],
        _output: crate::OutputSpec,
    ) -> Result<()> {
        Err(Error::Unavailable(
            "provider does not accept timed captures",
        ))
    }

    /// One dispatch, with the original authority and a bounded content writer.
    fn invoke<'a>(
        &'a self,
        call: ModelCall<'a>,
        out: &'a mut crate::ModelOutput<'_>,
    ) -> ModelFuture<'a>;

    /// Exact credential-free request commitment. No I/O or retention.
    /// Preserve the distinct eligibility of opening and Tool retries.
    fn retry_projection(&self, _kind: RetryKind, _request: &ModelRequest<'_>) -> Option<[u8; 32]> {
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
        let support = self.preflight(ModelIntent::new(model, &TurnOptions::default()))?;
        let allowed = support.supports_tools();
        if !allowed || support.facts().is_some() {
            return Ok(allowed);
        }
        before_metadata()?;
        self.model_allows_tool_history(model)
    }

    /// Recorded exclusion only. Retaining past calls does not require
    /// protocol support for new declarations or guarantee replay.
    pub fn model_allows_tool_history(&self, model: &str) -> Result<bool> {
        Ok(self
            .recorded_inference(model)?
            .is_none_or(|facts| facts.supports_tools != Some(false)))
    }
}
